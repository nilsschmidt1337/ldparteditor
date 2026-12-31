use crate::{Bounds, Scalar, Vector};

/// Finds which of many things are near something, without a look at all of them. More things can be added at any time.
///
/// It keeps trees of boxes, each more than twice as large as the next one, and joins them as new things arrive.
#[derive(Default)]
pub struct Near<T> {
    trees: Vec<Vec<Node<T>>>,
}

/// A thing in the middle of a part of a tree: half of the others are before it, half of them behind it.
struct Node<T> {
    thing: T,
    own: Bounds,
    /// Around the whole part of the tree that this one is in the middle of.
    all: Bounds,
}

impl Near<usize> {
    /// Knows some shapes by their numbers from 0. Each is given by its points.
    pub fn of<S: Scalar>(shapes: impl IntoIterator<Item: AsRef<[Vector<S>]>>) -> Self {
        let mut near = Self::default();
        let real = |shape: &[Vector<S>]| shape.iter().map(|point| point.real()).collect::<Vec<_>>();
        near.extend(shapes.into_iter().enumerate().map(|(number, shape)| (real(shape.as_ref()), number)));
        near
    }
}

impl<T> Near<T> {
    /// Adds things with the points that span them.
    pub fn extend<P: IntoIterator<Item = Vector>>(&mut self, things: impl IntoIterator<Item = (P, T)>) {
        let node = |(points, thing): (P, T)| {
            let own = Bounds::around(points)?;
            Some(Node { thing, own, all: own })
        };
        let mut tree: Vec<_> = things.into_iter().filter_map(node).collect();
        while let Some(last) = self.trees.pop_if(|last| last.len() <= 2 * tree.len()) {
            tree.extend(last);
        }
        arrange(&mut tree);
        self.trees.push(tree);
    }

    /// Shows all things whose box is not farther away than `reach`, the likely nearest ones first. `visit` answers how
    /// far the search still has to reach.
    pub fn search(&self, to: Vector, reach: f64, visit: impl FnMut(&T) -> f64) {
        let distance =
            |Bounds { low, high }: Bounds| (low - to).zip(to - high, |below, above| below.max(above).max(0.0)).length();
        self.walk(&distance, reach, visit);
    }

    /// All things whose box is at most `reach` away along every axis from the box around some points, in their order.
    pub fn beside<S: Scalar>(&self, points: &[Vector<S>], reach: f64) -> Vec<T>
    where
        T: Copy + Ord,
    {
        let around = Bounds::around(points.iter().map(|point| point.real())).unwrap_or(Bounds::NOTHING).widened(reach);
        let mut found = Vec::new();
        self.walk(&|bounds| if bounds.touches(around) { 0.0 } else { f64::INFINITY }, 0.0, |thing| {
            found.push(*thing);
            0.0
        });
        found.sort_unstable();
        found
    }

    fn walk(&self, distance: &impl Fn(Bounds) -> f64, mut reach: f64, mut visit: impl FnMut(&T) -> f64) {
        self.trees.iter().for_each(|tree| walk(tree, distance, &mut reach, &mut visit));
    }

    /// The nearest thing that is less than `reach` away. `measure` tells how far away a thing is, at most a millionth
    /// less than its box, and what decides between things in the same distance; nothing for one that doesn't count.
    pub fn nearest<K: PartialOrd + Copy>(
        &self,
        to: Vector,
        reach: f64,
        measure: impl Fn(&T) -> Option<(f64, K)>,
    ) -> Option<K> {
        let mut best: Option<(f64, K)> = None;
        self.search(to, reach, |thing| {
            let found = measure(thing).filter(|found| found.0 < reach && best.is_none_or(|best| *found < best));
            best = found.or(best);
            best.map_or(reach, |(distance, _)| distance * (1.0 + 1e-6) + 1e-6)
        });
        best.map(|(_, thing)| thing)
    }
}

/// Sorts things into a tree.
fn arrange<T>(nodes: &mut [Node<T>]) {
    let Some(all) = nodes.iter().map(|node| node.own).reduce(Bounds::joined) else { return };
    let size = all.size();
    let axis = (0..3).max_by(|a, b| size[*a].total_cmp(&size[*b])).unwrap_or(0);
    let place = |node: &Node<T>| node.own.low[axis] + node.own.high[axis];
    let middle = nodes.len() / 2;
    nodes.select_nth_unstable_by(middle, |a, b| place(a).total_cmp(&place(b)));
    let (before, rest) = nodes.split_at_mut(middle);
    if let [node, behind @ ..] = rest {
        node.all = all;
        arrange(before);
        arrange(behind);
    }
}

/// Goes to everything in a part of a tree that isn't farther away than `reach`, the nearer half first.
fn walk<T>(nodes: &[Node<T>], distance: &impl Fn(Bounds) -> f64, reach: &mut f64, visit: &mut impl FnMut(&T) -> f64) {
    let (before, rest) = nodes.split_at(nodes.len() / 2);
    let [node, behind @ ..] = rest else { return };
    if distance(node.all) > *reach {
        return;
    }
    if distance(node.own) <= *reach {
        *reach = visit(&node.thing);
    }
    let nearest = |half: &[Node<T>]| half.get(half.len() / 2).map_or(f64::INFINITY, |node| distance(node.all));
    let halves = if nearest(behind) < nearest(before) { [behind, before] } else { [before, behind] };
    halves.into_iter().for_each(|half| walk(half, distance, reach, visit));
}
