use std::collections::{BTreeMap, BTreeSet, HashMap};

use ldraw::{Audience, Change, Edit, Item, LineId, Outline, Place, Point, Shape, ShapeKind};
use mesh::{VertexKey, pair};

use crate::Selection;
use crate::settings::choice;
use crate::sound::rounded_point;
use crate::tool::{Input, Output, Refusal, Select};

/// The number of a point. Points with the same [`VertexKey`] have the same one.
pub(crate) type Corner = usize;
/// The number of a shape. It is never used again for another one.
pub(crate) type ShapeId = usize;

choice! {
    /// What a tool changes that works on shapes of the part itself.
    pub enum Extent {
        Part = "part", "Whole part";
        Selection = "selection", "Selection";
    }
}

impl Extent {
    /// The part's own shapes it means, as far as they are `wanted`.
    pub(crate) fn shapes(self, draft: &Draft, wanted: impl Fn(&Piece) -> bool) -> Vec<ShapeId> {
        let is_meant = |piece: &Piece| piece.is_own() && (self == Self::Part || piece.selected) && wanted(piece);
        draft.pieces().filter(|(_, piece)| is_meant(piece)).map(|(id, _)| id).collect()
    }

    /// The part's own surfaces it means.
    pub(crate) fn faces(self, draft: &Draft) -> Result<Vec<ShapeId>, Refusal> {
        self.needed(self.shapes(draft, Piece::is_face), "surfaces")
    }

    /// The points it means, by x, y and z: also those of selected shapes, whether the part or a file has them.
    pub(crate) fn corners(self, draft: &Draft) -> Result<Vec<Corner>, Refusal> {
        let selected = draft.pieces().filter(|(_, piece)| piece.selected).flat_map(|(_, piece)| piece.corners());
        let corners = match self {
            Self::Part => draft.corners().collect(),
            Self::Selection => draft.sorted(draft.selected_points.iter().chain(selected).copied()),
        };
        self.needed(corners, "points")
    }

    fn needed<T>(self, found: Vec<T>, what: &'static str) -> Result<Vec<T>, Refusal> {
        Refusal::unless_selected(self == Self::Part || !found.is_empty(), what).map(|()| found)
    }
}

/// Where a shape comes from.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    /// This line of the part.
    Line(LineId),
    /// A file that this line uses. Nothing can change it.
    File(LineId),
    /// The tool, which puts it behind this line.
    Tool(LineId),
}

/// A shape while a tool works on its part.
pub(crate) struct Piece {
    /// What it draws, for reading. Only the [`Draft`] changes it.
    pub shape: Shape,
    /// Whether its corners go clockwise around the front, if that is known.
    pub clockwise: Option<bool>,
    corners: [Corner; 4],
    source: Source,
    /// Whether it was selected when the tool began, by itself or with the file it is in.
    selected: bool,
    /// Whether it says something else than its line.
    changed: bool,
    gone: bool,
}

impl Piece {
    /// The numbers of its points.
    pub fn corners(&self) -> &[Corner] {
        &self.corners[..self.shape.points().len()]
    }

    /// The points that belong to the shape itself, without the controls of a conditional line.
    pub fn ends(&self) -> &[Corner] {
        if self.shape.kind() == ShapeKind::Conditional { &self.corners[..2] } else { self.corners() }
    }

    /// The numbers of both ends of its edges, or of the line itself, always the lower one first. Measuring lines have none.
    pub fn edges(&self) -> impl Iterator<Item = [Corner; 2]> + use<> {
        let (corners, count) = (self.corners, self.ends().len());
        let edges = match self.shape.kind() {
            ShapeKind::Triangle | ShapeKind::Quad => count,
            ShapeKind::Line | ShapeKind::Conditional => 1,
            _ => 0,
        };
        (0..edges).map(move |at| pair(corners[at], corners[(at + 1) % count]))
    }

    /// Its shape with some points elsewhere.
    pub fn moved(&self, moves: &BTreeMap<Corner, Point>) -> Shape {
        let mut shape = self.shape.clone();
        for (point, corner) in shape.points_mut().iter_mut().zip(self.corners()) {
            *point = moves.get(corner).copied().unwrap_or(*point);
        }
        shape
    }

    /// Whether it is a surface.
    pub fn is_face(&self) -> bool {
        self.shape.kind().is_face()
    }

    /// Whether the part itself has it, so that it can change.
    pub fn is_own(&self) -> bool {
        !matches!(self.source, Source::File(_))
    }

    /// The line of the part that it stands at.
    const fn place(&self) -> LineId {
        let (Source::Line(line) | Source::File(line) | Source::Tool(line)) = self.source;
        line
    }

    /// The line of the part that says it.
    pub fn line(&self) -> Option<LineId> {
        if let Source::Line(line) = self.source { Some(line) } else { None }
    }
}

/// Two triangles with a common side.
pub(crate) struct Pair {
    pub triangles: [ShapeId; 2],
    /// The outline of both, beginning at the corner that only the first one has.
    pub corners: [Corner; 4],
    /// Where these corners are.
    pub points: [Point; 4],
}

/// What the lines before a line say about it. Only shapes with the same can become one.
type Setting = (Option<usize>, Audience, usize);

/// A part while a tool works on it: all shapes, those of its files too, and which of them use a point. The tool changes
/// shapes and points here, and [`Draft::finish`] tells what that means for the lines of the part.
#[derive(Default)]
pub(crate) struct Draft {
    pieces: Vec<Piece>,
    numbers: BTreeMap<VertexKey, Corner>,
    points: Vec<Point>,
    uses: Vec<BTreeSet<ShapeId>>,
    /// The points that are selected by themselves.
    pub selected_points: Vec<Corner>,
    settings: HashMap<LineId, Setting>,
    /// Lines that give their place to others although no shape of the draft is theirs.
    gone: BTreeSet<LineId>,
    /// Texts that stand in the place of lines, besides new shapes.
    texts: Vec<(LineId, String)>,
    /// How many shapes had to go because no area or length was left of them.
    lost: usize,
}

impl Draft {
    /// The part a tool was given.
    pub fn new(input: &Input<'_>) -> Self {
        let mut draft = Self::default();
        for placed in input.flattened().shapes {
            let selected = input.selection.holds(&placed);
            let source = if placed.inside.is_some() { Source::File } else { Source::Line }(placed.line);
            draft.put(placed.shape, source, selected, placed.clockwise);
        }
        let points = input.selection.points.values();
        draft.selected_points = points.filter_map(|point| draft.corner(*point)).collect();
        let Outline { items, textures, .. } = Outline::new(input.document);
        // Two commands may say the same.
        let first = |picture| textures.iter().position(|other| other == picture);
        let pictures: Vec<_> = textures.iter().map(first).collect();
        let setting = |item: &Item| (item.texture.and_then(|at| pictures[at]), item.audience, item.step);
        draft.settings = items.iter().map(|item| (item.line, setting(item))).collect();
        draft
    }

    fn put(&mut self, shape: Shape, source: Source, selected: bool, clockwise: Option<bool>) -> ShapeId {
        let id = self.pieces.len();
        let corners = self.enter(id, &shape);
        self.pieces.push(Piece { shape, clockwise, corners, source, selected, changed: false, gone: false });
        id
    }

    /// Notes that a shape uses its points.
    fn enter(&mut self, id: ShapeId, shape: &Shape) -> [Corner; 4] {
        let mut corners = [0; 4];
        for (corner, point) in corners.iter_mut().zip(shape.points()) {
            *corner = *self.numbers.entry(VertexKey::new(*point)).or_insert_with(|| {
                self.points.push(*point);
                self.uses.push(BTreeSet::new());
                self.points.len() - 1
            });
            let uses = &mut self.uses[*corner];
            if uses.is_empty() {
                self.points[*corner] = *point;
            }
            uses.insert(id);
        }
        corners
    }

    /// Forgets that a shape uses its points.
    fn leave(&mut self, id: ShapeId) {
        for corner in self.pieces[id].corners().to_vec() {
            self.uses[corner].remove(&id);
        }
    }

    /// A shape, if it still exists.
    pub fn get(&self, id: ShapeId) -> Option<&Piece> {
        self.pieces.get(id).filter(|piece| !piece.gone)
    }

    /// All shapes in the order of the lines, new ones last.
    pub fn pieces(&self) -> impl Iterator<Item = (ShapeId, &Piece)> {
        self.pieces.iter().enumerate().filter(|(_, piece)| !piece.gone)
    }

    /// The number that the next new shape will have.
    pub fn next(&self) -> ShapeId {
        self.pieces.len()
    }

    /// Corners by x, y and z, each once.
    pub fn sorted(&self, corners: impl IntoIterator<Item = Corner>) -> Vec<Corner> {
        let by_key: BTreeMap<_, _> =
            corners.into_iter().map(|corner| (VertexKey::new(self.points[corner]), corner)).collect();
        by_key.into_values().collect()
    }

    /// All points that something uses, by x, y and z.
    pub fn corners(&self) -> impl Iterator<Item = Corner> {
        self.numbers.values().copied().filter(|corner| !self.uses[*corner].is_empty())
    }

    /// The number of a point that something uses.
    pub fn corner(&self, point: Point) -> Option<Corner> {
        self.numbers.get(&VertexKey::new(point)).copied().filter(|corner| !self.uses[*corner].is_empty())
    }

    /// Where a point is.
    pub fn point(&self, corner: Corner) -> Point {
        self.points[corner]
    }

    /// Where all points are, by their numbers.
    pub fn points(&self) -> &[Point] {
        &self.points
    }

    /// The shapes that use a point, each once.
    pub fn at(&self, corner: Corner) -> impl Iterator<Item = (ShapeId, &Piece)> {
        self.uses[corner].iter().map(|id| (*id, &self.pieces[*id]))
    }

    /// The surfaces at a point.
    pub fn faces_at(&self, corner: Corner) -> impl Iterator<Item = (ShapeId, &Piece)> {
        self.at(corner).filter(|(_, piece)| piece.is_face())
    }

    /// The shapes that use both points.
    pub fn between(&self, [a, b]: [Corner; 2]) -> impl Iterator<Item = (ShapeId, &Piece)> {
        // Thousands of shapes may use one of them, but seldom both.
        let (few, many) = if self.uses[a].len() < self.uses[b].len() { (a, b) } else { (b, a) };
        self.at(few).filter(move |(_, piece)| piece.corners().contains(&many))
    }

    /// The surfaces that have both points as corners.
    pub fn faces_between(&self, ends: [Corner; 2]) -> Vec<ShapeId> {
        self.between(ends).filter(|(_, piece)| piece.is_face()).map(|(id, _)| id).collect()
    }

    /// The part's own lines of a kind with both ends there.
    pub fn lines_between(&self, [a, b]: [Corner; 2], kind: ShapeKind) -> Vec<ShapeId> {
        let is_there = |piece: &Piece| {
            piece.shape.kind() == kind && piece.is_own() && piece.edges().any(|edge| edge == pair(a, b))
        };
        self.between([a, b]).filter(|(_, piece)| a != b && is_there(piece)).map(|(id, _)| id).collect()
    }

    /// Whether two shapes can become one: the lines before them say the same about them.
    pub fn are_alike(&self, one: &Piece, other: &Piece) -> bool {
        self.settings.get(&one.place()) == self.settings.get(&other.place())
    }

    /// Two triangles, if they have exactly one side in common.
    pub fn pair(&self, triangles: [ShapeId; 2]) -> Option<Pair> {
        let [one, other] = [self.get(triangles[0])?, self.get(triangles[1])?];
        let alone = |of: &Piece, than: &Piece| {
            let mut alone = (0..3).filter(|at| !than.corners().contains(&of.corners[*at]));
            alone.next().filter(|_| of.corners().len() == 3 && alone.next().is_none())
        };
        let (first, third) = (alone(one, other)?, alone(other, one)?);
        let outline = [(one, first), (one, (first + 1) % 3), (other, third), (one, (first + 2) % 3)];
        let points = outline.map(|(piece, at)| piece.shape.points()[at]);
        Some(Pair { triangles, corners: outline.map(|(piece, at)| piece.corners[at]), points })
    }

    /// Takes a shape of the part itself away. Tells behind which line something else can take its place.
    pub fn remove(&mut self, id: ShapeId) -> Option<LineId> {
        let (Source::Line(line) | Source::Tool(line)) = self.get(id)?.source else { return None };
        self.leave(id);
        self.pieces[id].gone = true;
        Some(line)
    }

    /// Puts other shapes in the place of one.
    pub fn swap(&mut self, id: ShapeId, shapes: impl IntoIterator<Item = Shape>) -> Vec<ShapeId> {
        let clockwise = self.pieces[id].clockwise;
        let Some(line) = self.remove(id) else { return Vec::new() };
        shapes.into_iter().map(|shape| self.put(shape, Source::Tool(line), false, clockwise)).collect()
    }

    /// Puts another text in the place of a shape.
    pub fn swap_for_text(&mut self, id: ShapeId, text: String) {
        let line = self.remove(id);
        self.texts.extend(line.map(|line| (line, text)));
    }

    /// Removes the line of something that couldn't become a shape because both its ends are at one place.
    pub fn remove_point(&mut self, line: LineId) {
        self.gone.insert(line);
        self.lost += 1;
    }

    /// Makes the shapes of files the part's own, in the place of the lines that use them. The part may count its corners
    /// `clockwise` where the file doesn't. Tells how many of the lines had shapes.
    pub fn take_apart(&mut self, files: &HashMap<LineId, Option<bool>>) -> usize {
        let mut apart = BTreeSet::new();
        for id in 0..self.pieces.len() {
            let piece = &mut self.pieces[id];
            let Source::File(line) = piece.source else { continue };
            let Some(clockwise) = files.get(&line) else { continue };
            piece.source = Source::Tool(line);
            if piece.clockwise.zip(*clockwise).is_some_and(|(there, here)| there != here) {
                let flipped = piece.shape.clone().flipped();
                self.change(id, flipped);
            }
            apart.insert(line);
        }
        let count = apart.len();
        self.gone.extend(apart);
        count
    }

    /// Changes a shape. It keeps its line.
    pub fn change(&mut self, id: ShapeId, shape: Shape) {
        if self.get(id).is_some_and(Piece::is_own) && self.pieces[id].shape != shape {
            self.leave(id);
            let corners = self.enter(id, &shape);
            let piece = &mut self.pieces[id];
            (piece.shape, piece.corners, piece.changed) = (shape, corners, true);
        }
    }

    /// Moves points at the same time in all shapes of the part itself, and tells which ones that are.
    pub fn move_corners(&mut self, moves: &BTreeMap<Corner, Point>) -> BTreeSet<ShapeId> {
        let users = moves.keys().flat_map(|corner| self.at(*corner)).filter(|(_, piece)| piece.is_own());
        let users: BTreeSet<_> = users.map(|(id, _)| id).collect();
        for id in &users {
            let piece = &self.pieces[*id];
            self.change(*id, piece.moved(moves));
        }
        users
    }

    /// Rounds points in all shapes of the part itself, and gives where those that something uses are then.
    pub fn round_corners(&mut self, corners: impl IntoIterator<Item = Corner>, places: i32) -> Vec<Point> {
        let round = |corner: Corner| (corner, rounded_point(self.points[corner], places));
        let used = corners.into_iter().filter(|corner| !self.uses[*corner].is_empty());
        let moves: BTreeMap<_, _> = used.map(round).collect();
        self.move_corners(&moves);
        moves.into_values().collect()
    }

    /// Replaces those of the part's own shapes that have become a point or a line, at least at a corner, with what is
    /// [left](Shape::mended) of them. Tells of how many something is.
    pub fn clean(&mut self, ids: impl IntoIterator<Item = ShapeId>) -> usize {
        let mut cleaned = 0;
        for id in ids {
            let Some(piece) = self.get(id).filter(|piece| piece.is_own()) else { continue };
            let is_shared = |point| self.corner(point).is_some_and(|corner| self.faces_at(corner).nth(1).is_some());
            let left = piece.shape.clone().mended(&is_shared);
            match &left[..] {
                [shape] if *shape == piece.shape => continue,
                [shape] => self.change(id, shape.clone()),
                [] => _ = self.remove(id),
                _ => _ = self.swap(id, left.iter().cloned()),
            }
            self.lost += usize::from(left.is_empty());
            cleaned += usize::from(!left.is_empty());
        }
        cleaned
    }

    /// Cleans the whole part.
    pub fn clean_all(&mut self) -> usize {
        self.clean(0..self.pieces.len())
    }

    /// The points around another one if the surfaces there close around it, by x, y and z. There are none around a point
    /// without surfaces.
    pub fn ring(&self, corner: Corner) -> Option<Vec<Corner>> {
        let (mut once, mut twice, mut faces) = (BTreeSet::new(), BTreeSet::new(), 0);
        for (_, face) in self.faces_at(corner) {
            twice.extend(face.corners().iter().filter(|other| !once.insert(**other)));
            faces += 1;
        }
        twice.remove(&corner);
        (twice.len() == faces).then(|| self.sorted(twice))
    }

    /// Selects the lines of these shapes afterwards.
    pub fn selecting(&self, ids: impl IntoIterator<Item = ShapeId>) -> Select {
        let lines = ids.into_iter().filter_map(|id| self.get(id)?.line());
        Select::These(Selection::of_lines(lines))
    }

    /// What has to change in the part, and what is selected afterwards.
    pub fn finish(self, select: Select) -> Output {
        let mut changes = Vec::new();
        let mut gone = self.gone;
        // What stands behind or instead of lines, in the order in which it was made.
        let mut new: BTreeMap<LineId, Vec<String>> = BTreeMap::new();
        for piece in self.pieces {
            match piece.source {
                Source::Line(line) if piece.gone => _ = gone.insert(line),
                Source::Line(line) if piece.changed => changes.push(Change::Replace(line, piece.shape.to_string())),
                Source::Tool(line) if !piece.gone => new.entry(line).or_default().push(piece.shape.to_string()),
                _ => {}
            }
        }
        self.texts.into_iter().for_each(|(line, text)| new.entry(line).or_default().push(text));
        changes.extend(gone.iter().map(|line| match new.remove(line) {
            Some(texts) => Change::Swap(*line, texts),
            None => Change::Remove(*line),
        }));
        changes.extend(new.into_iter().map(|(line, texts)| Change::Insert(Place::After(line), texts)));
        Output { lost: self.lost, ..Output::new(Edit { changes }, select) }
    }
}
