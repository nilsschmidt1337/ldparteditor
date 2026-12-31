use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use ldraw::primitive::Primitive;
use ldraw::{
    Audience, Colour, DEEPEST, Definition, Drawn, FileKey, Found, Item, LineId, Reference, Shape, SolidDetail, flatten,
    is_in_reach,
};
use mesh::{Folds, Placement, Vector, VertexKey};
use tools::Selection;
use viewport::{Instance, Layer, Mark, Model, Occasion, Tag};

use super::Setup;
use super::bodies::bodies;
use super::brush::{Brush, Manner, Tones, border, hold, line, rim};
use super::folds::{fold_of, folds_in};
use super::images::{Images, Print};

/// What a file draws by itself, and the files it uses.
#[derive(Default)]
pub struct Piece {
    models: Vec<Surfaced>,
    children: Vec<Child>,
    /// How many shapes there are with all files inside, in the order of [`ldraw::flatten`].
    pub count: u64,
    /// How many instances a use of it makes at most.
    pub uses: u64,
    /// Whether there is nothing to see in it, although all of its files are there.
    pub is_empty: bool,
    /// Files that have to be loaded for the rest.
    pub missing: BTreeSet<FileKey>,
}

impl Piece {
    /// The most instances for one line of a part. A few small files that use each other often would fill the memory.
    pub const MOST_USES: u64 = 1 << 18;
}

/// Shapes that are seen by the same programs and have the same picture.
struct Surfaced {
    model: Arc<Model>,
    audience: Audience,
    print: Option<Arc<Print>>,
}

struct Child {
    piece: Arc<Piece>,
    reference: Reference,
    item: Item,
    print: Option<Arc<Print>>,
    /// How many shapes come before it.
    first: u64,
}

/// Where a file is used.
#[derive(Clone)]
pub struct Use {
    pub placement: Placement,
    pub main: Colour,
    pub inverted: bool,
    pub clipped: bool,
    pub mark: Mark,
    pub line: LineId,
    pub first: u64,
    pub audience: Audience,
    /// The picture on it, and where that is, seen from the file.
    pub print: Option<Arc<Print>>,
}

impl Use {
    /// The use of a file inside of this one.
    pub fn below(
        &self,
        reference: &Reference,
        inverted: bool,
        clipped: bool,
        audience: Audience,
        print: Option<&Arc<Print>>,
    ) -> Option<Self> {
        let own: Placement = reference.placement.to();
        let placement = Some(self.placement * own).filter(is_in_reach)?;
        let mirrored = reference.placement.matrix.determinant().is_negative();
        // The picture that is nearest to a surface wins.
        let print = print
            .cloned()
            .or_else(|| self.print.clone())
            .map(|print| Arc::new(Print { decal: Arc::clone(&print.decal), placement: print.placement * own }));
        Some(Self {
            placement,
            main: if reference.colour == Colour::MAIN { self.main } else { reference.colour },
            inverted: self.inverted ^ inverted ^ mirrored,
            clipped: self.clipped && clipped,
            audience: common(self.audience, audience)?,
            print,
            ..self.clone()
        })
    }
}

/// The programs that both are for.
fn common(a: Audience, b: Audience) -> Option<Audience> {
    match (a, b) {
        (Audience::Everyone, other) | (other, Audience::Everyone) => Some(other),
        _ => (a == b).then_some(a),
    }
}

pub const fn occasion(audience: Audience) -> Occasion {
    match audience {
        Audience::Everyone => Occasion::Always,
        Audience::WithTextures => Occasion::Real,
        Audience::WithoutTextures => Occasion::Working,
    }
}

/// What isn't one of the shapes of a file has a number that none of them has.
const NO_SHAPE: Tag = Tag(1 << 32);

/// Whether a line is drawn at all. Shapes for programs with pictures are nothing without a picture.
pub fn is_drawn(item: &Item) -> bool {
    item.audience != Audience::WithTextures || item.texture.is_some()
}

/// Collects shapes in one model for each picture and audience.
pub struct Brushes<'a> {
    tones: Tones<'a>,
    folds: &'a Folds,
    borders: Option<Layer>,
    all: Vec<(Audience, Option<Arc<Print>>, Brush<'a>)>,
}

impl<'a> Brushes<'a> {
    pub const fn new(tones: Tones<'a>, folds: &'a Folds, borders: Option<Layer>) -> Self {
        Self { tones, folds, borders, all: Vec::new() }
    }

    pub fn pick(&mut self, audience: Audience, print: Option<&Arc<Print>>) -> &mut Brush<'a> {
        let known = self.all.iter().rposition(|(for_whom, on, _)| *for_whom == audience && on.as_ref() == print);
        let at = known.unwrap_or_else(|| {
            self.all.push((audience, print.cloned(), Brush::new(self.tones, self.folds, self.borders)));
            self.all.len() - 1
        });
        &mut self.all[at].2
    }

    /// Everything that was drawn.
    pub fn done(self) -> impl Iterator<Item = (Audience, Option<Arc<Print>>, Brush<'a>)> {
        self.all.into_iter()
    }
}

/// The files that a part uses, as pieces that never change.
#[derive(Default)]
pub struct Pieces(HashMap<FileKey, Arc<Piece>>);

/// What a file depends on besides its text.
pub struct Maker<'a> {
    pub setup: &'a Setup,
    pub images: &'a mut Images,
    pub pieces: &'a mut Pieces,
}

impl<'a> Maker<'a> {
    fn tones(&self) -> Tones<'a> {
        Tones { palette: &self.setup.palette, is_dim: self.setup.dims }
    }

    /// The piece for the file with this name, or what is missing for it.
    pub fn named(&mut self, name: &str, path: &mut Vec<FileKey>) -> Result<(Arc<Piece>, bool), Option<FileKey>> {
        match self.setup.library.find(name) {
            Found::Here(file, _) if path.contains(&file) || path.len() >= DEEPEST => Err(None),
            Found::Here(file, definition) => {
                if let Some(piece) = self.pieces.0.get(&file) {
                    return Ok((Arc::clone(piece), true));
                }
                path.push(file);
                let (piece, is_whole) = self.make(&definition, path);
                let piece = Arc::new(piece);
                if let Some(file) = path.pop().filter(|_| is_whole) {
                    self.pieces.0.insert(file, Arc::clone(&piece));
                }
                Ok((piece, is_whole))
            }
            Found::NotLoaded(file) => Err(Some(file)),
            Found::Missing => Err(None),
        }
    }

    /// Makes a piece. It is not whole if some file inside of it was left out because of the way to it, and that may
    /// be different elsewhere.
    fn make(&mut self, definition: &Definition, path: &mut Vec<FileKey>) -> (Piece, bool) {
        let (mut piece, is_whole) = match self.finer(definition, path) {
            Some(finer) => (finer, true),
            None => self.as_written(definition, path),
        };
        if self.setup.needs.logos {
            self.logo(path, &mut piece);
        }
        let children = || piece.children.iter().map(|child| &child.piece);
        piece.uses = children().map(|child| child.uses).fold(piece.models.len() as u64, u64::saturating_add);
        piece.is_empty = piece.missing.is_empty()
            && piece.models.iter().all(|surfaced| surfaced.model.is_empty())
            && children().all(|child| child.is_empty);
        (piece, is_whole)
    }

    /// The piece as its file says it.
    fn as_written(&mut self, definition: &Definition, path: &mut Vec<FileKey>) -> (Piece, bool) {
        let (document, outline) = (definition.document(), definition.outline());
        let mut piece = Piece::default();
        let mut is_whole = true;
        let prints = self.images.prints(outline, &self.setup.library, self.setup.limit, &mut piece.missing);
        let meaning = |item: &Item| Some(document.line_at(item.position)?.meaning());
        let mut folds = Folds::default();
        folds.exchange(std::iter::empty(), folds_in(outline.items.iter().filter_map(meaning)));
        let bodies = bodies(document, SolidDetail::Full);
        let mut brushes = Brushes::new(self.tones(), &folds, self.setup.needs.borders.then_some(Layer::InnerBorder));
        for item in outline.items.iter().filter(|item| is_drawn(item)) {
            let print = item.texture.and_then(|at| prints[at].as_ref());
            match meaning(item).and_then(Drawn::of) {
                // Measuring lines only show in the file they are in.
                Some(Drawn::Shape(shape)) if !is_measure(shape.kind()) => {
                    let manner = Manner { clockwise: item.clockwise, clipped: item.clipped, mark: Mark::None };
                    let is_extra = item.audience == Audience::WithTextures;
                    // Shapes that only some programs see have no number of their own.
                    let tag = Tag(piece.count | u64::from(is_extra) << 32);
                    brushes.pick(item.audience, print).shape(shape, manner, tag);
                    piece.count += u64::from(!is_extra);
                }
                Some(Drawn::Solid { .. }) => {
                    let body = bodies.get(&item.line).into_iter().flat_map(|body| body.iter());
                    brushes.pick(item.audience, None).body(body, Mark::None, NO_SHAPE);
                }
                Some(Drawn::Reference(reference)) => match self.named(&reference.name, path) {
                    Ok((child, child_is_whole)) => {
                        is_whole &= child_is_whole;
                        piece.missing.extend(child.missing.iter().cloned());
                        let first = piece.count;
                        piece.count += if item.audience == Audience::WithTextures { 0 } else { child.count };
                        let (reference, print) = (reference.clone(), print.cloned());
                        piece.children.push(Child { piece: child, reference, item: *item, print, first });
                    }
                    Err(missing) => {
                        is_whole &=
                            missing.is_some() || matches!(self.setup.library.find(&reference.name), Found::Missing);
                        piece.missing.extend(missing);
                    }
                },
                _ => {}
            }
        }
        piece.models = brushes
            .done()
            .map(|(audience, print, brush)| Surfaced { model: Arc::new(brush.done().0), audience, print })
            .collect();
        (piece, is_whole)
    }

    /// A round primitive with finer curves, if that is wanted and the file is one. Everything in it stands for the
    /// shape of the file that is nearest, so that whoever takes something gets what the part really has.
    fn finer(&self, definition: &Definition, path: &[FileKey]) -> Option<Piece> {
        let file = path.last()?;
        let name = file.path.strip_prefix("p/").unwrap_or(&file.path);
        let shapes = Primitive::finer(name, definition.document(), self.setup.finer?)?.shapes();
        let written = flatten(definition.document(), Some(file), &self.setup.library);
        let mut folds = Folds::default();
        folds.exchange(std::iter::empty(), shapes.iter().filter_map(fold_of));
        let borders = self.setup.needs.borders.then_some(Layer::InnerBorder);
        let mut brush = Brush::new(self.tones(), &folds, borders);
        let middle = |shape: &Shape| {
            let ends = shape.ends();
            ends.iter().fold(Vector::ZERO, |sum, end| sum + end.real()) * (1.0 / ends.len() as f64)
        };
        let known: Vec<_> = (0..).zip(&written.shapes).map(|(at, placed)| (Tag(at), &placed.shape)).collect();
        let places: Vec<_> = known.iter().map(|(tag, shape)| (*tag, shape.kind().is_face(), middle(shape))).collect();
        let manner = Manner { clockwise: Some(false), clipped: true, mark: Mark::None };
        for shape in &shapes {
            let (is_face, at) = (shape.kind().is_face(), middle(shape));
            let alike = places.iter().filter(|(_, other_is_face, _)| *other_is_face == is_face);
            let nearest = alike.min_by(|a, b| (a.2 - at).length().total_cmp(&(b.2 - at).length()));
            brush.outline(shape, manner, nearest.map_or(NO_SHAPE, |(tag, ..)| *tag));
        }
        known.iter().for_each(|(tag, shape)| brush.dots(shape, *tag));
        let model = Surfaced { model: Arc::new(brush.done().0), audience: Audience::Everyone, print: None };
        Some(Piece { models: vec![model], count: known.len() as u64, missing: written.not_loaded, ..Piece::default() })
    }

    /// Puts the letters on a stud.
    fn logo(&self, path: &[FileKey], piece: &mut Piece) {
        let Some(file) = path.last() else { return };
        let (height, size) = match file.path.rsplit('/').next() {
            Some("stud.dat") => (-4.04, 1.0),
            Some("stud2.dat") => (-0.04, 0.62),
            _ => return,
        };
        match self.setup.library.find("logo.dat") {
            Found::Here(_, definition) => {
                let mut model = Model::default();
                for fold in folds_in(definition.document().lines().map(|line| line.meaning())) {
                    let ends = fold.ends.map(|end| end * size + Vector([0.0, height, 0.0]));
                    model.draw(Layer::Logo, line(ends, Tag::default()));
                }
                let model = Arc::new(model);
                piece.models.push(Surfaced { model, audience: Audience::Everyone, print: None });
            }
            Found::NotLoaded(file) => piece.missing.extend([file]),
            Found::Missing => {}
        }
    }

    /// Adds everything that a use of a file draws.
    pub fn place(&self, piece: &Piece, place: &Use, instances: &mut Vec<Instance>) {
        let tones = self.tones();
        let [main, edge] = tones.of(place.main);
        for Surfaced { model, audience, print } in &piece.models {
            let Some(audience) = common(place.audience, *audience) else { continue };
            if model.is_empty() {
                continue;
            }
            instances.push(Instance {
                placement: place.placement.to(),
                inverted: place.inverted,
                clipped: place.clipped,
                mark: place.mark,
                tag: Some(Tag(place.line.number())),
                first: place.first,
                finish: tones.finish(place.main),
                decal: print.as_ref().or(place.print.as_ref()).map(|on| (Arc::clone(&on.decal), on.placement.to())),
                occasion: occasion(audience),
                ..Instance::plain(Arc::clone(model), main, edge)
            });
        }
        for Child { piece, reference, item, print, first } in &piece.children {
            let Item { inverted, clipped, audience, .. } = *item;
            if let Some(below) = place.below(reference, inverted.is_some(), clipped, audience, print.as_ref()) {
                self.place(piece, &Use { first: place.first + first, ..below }, instances);
            }
        }
    }
}

pub const fn is_measure(kind: ldraw::ShapeKind) -> bool {
    matches!(kind, ldraw::ShapeKind::Distance | ldraw::ShapeKind::Protractor)
}

/// Which shapes behind a reference are selected or hidden by themselves.
#[derive(Clone, Default, PartialEq)]
pub struct Singles {
    held: BTreeSet<u64>,
    hidden: BTreeSet<u64>,
}

impl Singles {
    pub fn of(line: LineId, held: &Selection, hidden: &Selection) -> Self {
        let of = |selection: &Selection| {
            // Most of the time there are none, and there are many lines.
            let range = (!selection.inside.is_empty()).then(|| selection.inside.range((line, 0)..=(line, u32::MAX)));
            range.into_iter().flatten().map(|(_, place)| u64::from(*place)).collect()
        };
        Self { held: of(held), hidden: of(hidden) }
    }

    /// Gives one use of a file a model of its own, if some of its shapes differ from those of the other uses.
    pub fn apply(&self, instance: &mut Instance) {
        if self.held.is_empty() && self.hidden.is_empty() {
            return;
        }
        let first = instance.first;
        let has = |set: &BTreeSet<u64>, tag: Tag| set.contains(&(first + tag.0));
        let old = Arc::clone(&instance.model);
        let mut model = Model { faces: old.faces.clone(), strokes: old.strokes.clone(), ..Model::default() };
        model.faces.retain(|face| !has(&self.hidden, face.tag));
        model.strokes.iter_mut().for_each(|strokes| strokes.retain(|stroke| !has(&self.hidden, stroke.tag)));
        for face in model.faces.iter_mut().filter(|face| has(&self.held, face.tag)) {
            face.mark = Mark::Held;
        }
        for face in old.faces.iter().filter(|face| has(&self.held, face.tag)) {
            border(&mut model, Layer::HeldBorder, face);
        }
        let edges = |model: &Model| [Layer::Edge, Layer::Conditional].map(|layer| model.layer(layer).to_vec()).concat();
        edges(&old).into_iter().filter(|edge| has(&self.held, edge.tag)).for_each(|edge| hold(&mut model, edge));
        // A point belongs to the first shape that has it, which may be hidden while others are not.
        let shown = model.faces.iter().flat_map(|face| face.corners).map(VertexKey::from_floats);
        let ends = edges(&model).into_iter().flat_map(|edge| edge.ends).map(VertexKey::from_floats);
        let shown: HashSet<_> = shown.chain(ends).collect();
        let gone = old.layer(Layer::Point).iter().filter(|dot| has(&self.hidden, dot.tag));
        let back = gone.filter(|dot| shown.contains(&VertexKey::from_floats(dot.ends[0])));
        back.for_each(|dot| model.draw(Layer::Point, *dot));
        instance.model = Arc::new(model);
    }
}

/// Uses that are held have their edges as an outline, and those that would come into being have their surfaces. Without
/// them, what else is there has to show it.
pub fn mark_edges(instances: &mut Vec<Instance>) {
    let has = |what: &dyn Fn(&Model) -> bool| instances.iter().any(|instance| what(&instance.model));
    let (has_faces, has_edges) =
        (has(&|model| !model.faces.is_empty()), has(&|model| !model.layer(Layer::Edge).is_empty()));
    let marked = instances.iter().filter_map(|instance| {
        let mut model = Model::default();
        match instance.mark {
            Mark::Preview if !has_faces => {
                for edges in [Layer::Edge, Layer::Conditional] {
                    instance.model.layer(edges).iter().for_each(|stroke| model.draw(Layer::Preview, *stroke));
                }
            }
            Mark::Held if !has_edges => {
                rim(&instance.model.faces, Tag::default()).for_each(|side| model.draw(Layer::HeldBorder, side));
            }
            _ => return None,
        }
        Some(Instance { model: Arc::new(model), ..instance.clone() })
    });
    let marked: Vec<_> = marked.collect();
    instances.extend(marked);
}
