use std::collections::VecDeque;

use super::{Face, Plane};
use crate::{Bounds, Vector};

/// How much work is done for two bodies before giving up: some seconds, and less memory than a browser has.
const MOST_WORK: u32 = 1_000_000_000;
/// The work of cutting a surface, which also takes memory, compared to that of finding out on which side it is.
const CUTTING: u32 = 1000;

/// A side of a plane, of a surface, or of a body, whose front is outside and whose back is inside.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Side {
    Front,
    Back,
}

impl Side {
    pub(super) const BOTH: [Self; 2] = [Self::Front, Self::Back];

    fn other(self) -> Self {
        if self == Self::Front { Self::Back } else { Self::Front }
    }
}

/// Something for each side: front, back.
type Sides<S> = [S; 2];

/// Divides surfaces by planes.
pub(super) struct Knife {
    /// Points closer to a plane than this are on it.
    tolerance: f64,
    /// How much work it still does.
    left: u32,
}

impl Knife {
    pub(super) const fn new(tolerance: f64) -> Self {
        Self { tolerance, left: MOST_WORK }
    }

    /// The parts of a surface in front of a plane and behind it, without corners where there is none. A surface on the
    /// plane goes to the side `on`. Nothing if it was used too much.
    fn split(&mut self, corners: Vec<Vector>, plane: Plane, on: Option<Side>) -> Option<Sides<Vec<Vector>>> {
        let side = |corner: &Vector| {
            let height = plane.height(*corner);
            (height.abs() > self.tolerance).then_some(if height > 0.0 { Side::Front } else { Side::Back })
        };
        let own = corners.iter().find_map(side).or(on);
        let is_cut = corners.iter().filter_map(side).any(|other| Some(other) != own);
        let mut parts = [Vec::new(), Vec::new()];
        if !is_cut {
            self.left = self.left.checked_sub(1)?;
            if let Some(own) = own {
                parts[own as usize] = corners;
            }
            return Some(parts);
        }
        for (at, corner) in corners.iter().enumerate() {
            let next = &corners[(at + 1) % corners.len()];
            let (here, there) = (side(corner), side(next));
            for (part, beside) in parts.iter_mut().zip(Side::BOTH) {
                if here != Some(beside.other()) {
                    part.push(*corner);
                }
            }
            if here.is_some_and(|here| there == Some(here.other())) {
                // From the same end for both surfaces at an edge, so that they get exactly the same point.
                let (a, b) = if here == Some(Side::Front) { (*corner, *next) } else { (*next, *corner) };
                let (above, below) = (plane.height(a), plane.height(b));
                let point = a.toward(b, above / (above - below));
                parts.iter_mut().for_each(|part| part.push(point));
            }
        }
        self.left = self.left.checked_sub(CUTTING)?;
        Some(parts)
    }
}

/// A part of space.
#[derive(Clone, Copy)]
enum Space {
    /// All of it is on this side of the body.
    Only(Side),
    /// The node with this number divides it.
    Divided(usize),
}

#[derive(Clone, Copy)]
struct Node {
    plane: Plane,
    sides: Sides<Space>,
}

/// A surface, or a part of one, and its plane.
type Piece = (Vec<Vector>, Plane);

/// Divides space by the planes of a body, over and over, until every part is inside or outside. Nothing if it is too
/// much work.
fn divided(body: Vec<Piece>, knife: &mut Knife) -> Option<Vec<Node>> {
    let mut nodes = Vec::new();
    // What the nodes that come next divide, in their order.
    let mut waiting = VecDeque::from([body]);
    while let Some(faces) = waiting.pop_front() {
        let Some(&(_, plane)) = faces.first() else { break };
        let mut sides = [Vec::new(), Vec::new()];
        for (corners, own) in faces.into_iter().skip(1) {
            for (side, part) in sides.iter_mut().zip(knife.split(corners, plane, None)?) {
                if !part.is_empty() {
                    side.push((part, own));
                }
            }
        }
        let sides = Side::BOTH.map(|side| {
            let faces = std::mem::take(&mut sides[side as usize]);
            if faces.is_empty() {
                return Space::Only(side);
            }
            waiting.push_back(faces);
            Space::Divided(nodes.len() + waiting.len())
        });
        nodes.push(Node { plane, sides });
    }
    Some(nodes)
}

/// The parts of surfaces on one side of a body. What lies on the body counts as there if everything at `sides` is.
/// Nothing if it is too much work.
pub(super) fn part<T: Copy>(
    faces: &[Face<T>],
    region: Side,
    body: &[Face<T>],
    sides: &[Side],
    knife: &mut Knife,
) -> Option<Vec<Face<T>>> {
    let bounds = |faces: &[Face<T>]| {
        let corners = faces.iter().flat_map(|face| &face.corners).copied();
        Bounds::around(corners).map_or(Bounds::NOTHING, |bounds| bounds.widened(knife.tolerance))
    };
    let [around_faces, around_body] = [faces, body].map(bounds);
    let is_apart = |face: &Face<T>, around: Bounds| {
        !Bounds::around(face.corners.iter().copied()).is_some_and(|bounds| bounds.touches(around))
    };
    // Everything out there is outside, even if the body is open.
    let is_beyond = |face: &Face<T>| is_apart(face, around_body);
    // What is around the surfaces tells where they are. If nothing is, they are all inside or all outside.
    let near = body.iter().filter(|face| !is_apart(face, around_faces));
    let near = near.map(|face| Some((clipped(face.corners.clone(), around_faces, knife)?, face.plane)));
    let mut near = near.collect::<Option<Vec<_>>>()?;
    near.retain(|(corners, _)| !corners.is_empty());
    if near.is_empty() && !faces.iter().all(is_beyond) {
        near = body.iter().map(|face| (face.corners.clone(), face.plane)).collect();
    }
    let nodes = divided(near, knife)?;
    let mut found = Vec::new();
    for face in faces {
        if nodes.is_empty() || is_beyond(face) {
            found.extend((region == Side::Front).then(|| face.clone()));
            continue;
        }
        let mut pieces = vec![face.corners.clone()];
        let mut is_whole = true;
        for side in sides {
            let mut waiting: Vec<_> = pieces.drain(..).map(|piece| (piece, Space::Divided(0))).collect();
            while let Some((piece, space)) = waiting.pop() {
                match space {
                    Space::Divided(node) => {
                        let Node { plane, sides } = nodes[node];
                        let is_along = face.plane.normal.dot(plane.normal) > 0.0;
                        let on = if is_along { *side } else { side.other() };
                        let parts = knife.split(piece, plane, Some(on))?.into_iter().zip(sides);
                        waiting.extend(parts.filter(|(part, _)| !part.is_empty()));
                    }
                    Space::Only(own) if own == region => pieces.push(piece),
                    Space::Only(_) => is_whole = false,
                }
            }
        }
        if is_whole {
            pieces = vec![face.corners.clone()];
        }
        found.extend(pieces.into_iter().map(|corners| Face { corners, ..*face }));
    }
    Some(found)
}

/// The part of a surface within bounds.
fn clipped(mut corners: Vec<Vector>, Bounds { low, high }: Bounds, knife: &mut Knife) -> Option<Vec<Vector>> {
    for (axis, direction) in Vector::AXES.into_iter().enumerate() {
        for (normal, distance) in [(direction, high[axis]), (-direction, -low[axis])] {
            [_, corners] = knife.split(corners, Plane { normal, distance }, Some(Side::Back))?;
        }
    }
    Some(corners)
}
