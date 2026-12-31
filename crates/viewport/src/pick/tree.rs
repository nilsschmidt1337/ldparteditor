use mesh::{Bounds, Placement, Vector};

/// Boxes inside boxes around the things of a [`Model`](crate::Model), to find those at a place without looking at all.
#[derive(Debug, Default)]
pub(super) struct Tree {
    nodes: Vec<Node>,
    /// The things, so that every box holds a range of them.
    order: Vec<u32>,
}

/// A box. The first of the two boxes in it comes right after it.
#[derive(Clone, Copy, Debug)]
struct Node {
    bounds: Bounds<f32>,
    content: Content,
}

#[derive(Clone, Copy, Debug)]
enum Content {
    /// Where the second box is.
    Boxes(u32),
    /// A range of things.
    Things(u32, u32),
}

/// How many things a box holds before it is divided.
const FULL: usize = 6;

impl Tree {
    /// Puts things into boxes. Each one is given by its corners. One that is endlessly far away counts as very far away,
    /// so that nobody has to calculate with it.
    pub fn new<'a>(things: impl Iterator<Item = &'a [Vector<f32>]>) -> Self {
        let nothing = Bounds { low: Vector::ZERO, high: Vector::ZERO };
        let near = |corner: Vector<f32>| corner.map(|at| at.clamp(f32::MIN, f32::MAX));
        let bounds = things.map(|corners| Bounds::around(corners.iter().copied().map(near)).unwrap_or(nothing));
        let bounds: Vec<_> = bounds.collect();
        let mut tree = Self { nodes: Vec::with_capacity(bounds.len() / 2), order: (0..bounds.len() as u32).collect() };
        if !bounds.is_empty() {
            tree.divide(&bounds, 0, bounds.len());
        }
        tree
    }

    fn divide(&mut self, all: &[Bounds<f32>], start: usize, end: usize) {
        let things = &mut self.order[start..end];
        let of = |at: &u32| all[*at as usize];
        let bounds = things.iter().map(of).fold(of(&things[0]), Bounds::joined);
        let node = self.nodes.len();
        self.nodes.push(Node { bounds, content: Content::Things(start as u32, end as u32) });
        if end - start <= FULL {
            return;
        }
        let size = bounds.size();
        let axis = if size[0] >= size[1] && size[0] >= size[2] {
            0
        } else if size[1] >= size[2] {
            1
        } else {
            2
        };
        let middle = |at: &u32| of(at).low[axis] + of(at).high[axis];
        let half = things.len() / 2;
        things.select_nth_unstable_by(half, |a, b| middle(a).total_cmp(&middle(b)));
        self.divide(all, start, start + half);
        self.nodes[node].content = Content::Boxes(self.nodes.len() as u32);
        self.divide(all, start + half, end);
    }

    /// All things whose boxes touch this one, after a movement to where it is.
    pub fn near(&self, to: &Placement, around: Bounds) -> Vec<usize> {
        let mut found = Vec::new();
        let mut open = if self.nodes.is_empty() { Vec::new() } else { vec![0] };
        while let Some(node) = open.pop() {
            let Node { bounds, content } = self.nodes[node];
            if !around.touches(bounds.to().placed(to)) {
                continue;
            }
            match content {
                Content::Boxes(second) => open.extend([second as usize, node + 1]),
                Content::Things(start, end) => {
                    found.extend(self.order[start as usize..end as usize].iter().map(|at| *at as usize));
                }
            }
        }
        found
    }
}
