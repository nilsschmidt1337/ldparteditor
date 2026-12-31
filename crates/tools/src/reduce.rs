use std::collections::{BTreeSet, HashSet};

use ldraw::ShapeKind;
use mesh::Vector;

use crate::draft::{Corner, Draft, Extent, Piece};
use crate::settings::{Kind, settings};
use crate::tool::{Input, Operation, Output, Refusal, Select};
use crate::triangles::split_quads;

/// How many degrees a surface may turn.
const TURN: f64 = 3.0;

settings! {
    /// Leaves out points that the form of a part doesn't need.
    pub struct Reduce {
        keep_colours: bool = false, "Keep patterns", Kind::Switch, "Edges between two colours stay where they are.";
    }
}

/// A point beside this one that it can be moved to without changing the form: both have only the two surfaces between
/// them in common, and all others at the point stay as they face and don't become a line.
fn target(draft: &Draft, corner: Corner, keep_colours: bool) -> Option<Corner> {
    let faces: Vec<_> = draft.faces_at(corner).map(|(_, face)| face).collect();
    let colour = faces.first()?.shape.colour;
    let is_free = |face: &&Piece| {
        let is_triangle = face.shape.kind() == ShapeKind::Triangle;
        is_triangle && face.is_own() && (face.shape.colour == colour || !keep_colours)
    };
    let beside: BTreeSet<_> = faces.iter().flat_map(|face| face.corners()).copied().collect();
    // One of them is the point itself.
    if beside.len() != faces.len() + 1 || !faces.iter().all(is_free) {
        return None;
    }
    let ring = draft.sorted(beside.into_iter().filter(|other| *other != corner));
    let stays = |to: Corner| {
        faces.iter().filter(|face| !face.corners().contains(&to)).all(|face| {
            let [a, b, c] = *face.corners() else { return false };
            let at = |place| [a, b, c].map(|own| draft.point(if own == corner { place } else { own }));
            let facing = |place| Vector::normal(at(place)).unit();
            facing(corner).zip(facing(to)).is_some_and(|(before, after)| before.angle(after) <= TURN)
        })
    };
    ring.iter().copied().find(|to| {
        let beside: HashSet<_> = draft.faces_at(*to).flat_map(|(_, face)| face.corners()).collect();
        draft.faces_between([corner, *to]).len() == 2
            && ring.iter().filter(|other| *other != to && beside.contains(other)).count() == 2
            && stays(*to)
    })
}

impl Operation for Reduce {
    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let mut draft = Draft::new(input);
        let faces = Extent::Part.faces(&draft)?;
        split_quads(&mut draft, faces);
        let mut count = 0;
        loop {
            let before = count;
            for corner in draft.corners().collect::<Vec<_>>() {
                if let Some(to) = target(&draft, corner, self.keep_colours) {
                    let to = draft.point(to);
                    draft.move_corners(&[(corner, to)].into());
                    count += 1;
                }
            }
            if count == before {
                break;
            }
            draft.clean_all();
        }
        Refusal::unless(count > 0, "The form of the part needs all its points")?;
        Ok(draft.finish(Select::Same).count(count, "point left out", "points left out"))
    }
}
