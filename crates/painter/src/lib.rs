//! Turns the lines of a part into models that can be drawn.

mod bodies;
mod brush;
mod folds;
mod images;
mod pieces;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use ldraw::primitive::Quality;
use ldraw::{
    Audience, Backdrop, Colour, DataLimit, Document, Drawn, FileKey, Item, Library, Line, LineId, Meaning, Outline,
    Palette, Placed, Point, SolidDetail, flatten,
};
use mesh::{Bounds, Facet, Fold, Folds, Matrix, Placement, Vector, VertexKey, bulges};
use tools::{Carried, Selection};
use viewport::{Decal, Face, Ink, Instance, Layer, Mark, Model, Occasion, Projection, Scene, Side, Tag};

use bodies::{Bodies, Body};

use brush::{Manner, Tones, UNKNOWN, border, dot, line, marked, turned};
use folds::folds_in;
use images::{Images, Print};
use pieces::{Brushes, Maker, Piece, Pieces, Singles, Use, is_drawn, mark_edges, occasion};

/// What is to be drawn of a part.
#[derive(Clone, Copy)]
pub struct Subject<'a> {
    /// The part.
    pub document: &'a Document,
    /// Where it is in the library, so that it doesn't draw itself.
    pub file: Option<&'a FileKey>,
    /// What is selected.
    pub selection: &'a Selection,
    /// What is not shown.
    pub hidden: &'a Selection,
    /// Lines that a tool would add or change.
    pub preview: &'a BTreeSet<LineId>,
    /// How exactly its solid bodies are calculated.
    pub detail: SolidDetail,
    /// The movement, if something only changes its place at the moment.
    pub carry: Option<Carry<'a>>,
    /// What everything depends on.
    pub setup: &'a Setup,
}

/// Lines that only change their place at the moment, so that they are drawn as they were before, but there.
#[derive(Clone, Copy)]
pub struct Carry<'a> {
    /// Which lines that are.
    pub carried: &'a Arc<Carried>,
    /// The part as it was before.
    pub document: &'a Document,
    /// The points that were selected.
    pub points: &'a BTreeMap<VertexKey, Point>,
    /// Where they are now, seen from where they were.
    pub by: Placement,
}

impl Carry<'_> {
    /// Whether this line only changes its place. A picture that stays where it is moves over a file, so that both can't
    /// be drawn as one.
    fn takes(&self, item: &Item) -> bool {
        self.carried.lines.contains(&item.line) && (item.texture.is_none() || !self.carried.files.contains(&item.line))
    }
}

/// What everything that is painted depends on. With another one, all is painted again.
#[derive(Clone)]
pub struct Setup {
    /// The files that parts use.
    pub library: Arc<Library>,
    /// The colours.
    pub palette: Arc<Palette>,
    /// What the main colour looks like.
    pub main: Colour,
    /// How large pictures inside of files may be.
    pub limit: DataLimit,
    /// Whether what comes from other files is dark and can be seen through.
    pub dims: bool,
    /// How finely round primitives are drawn. Nothing if they look as their files say.
    pub finer: Option<Quality>,
    /// What some view shows.
    pub needs: Needs,
}

impl PartialEq for Setup {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.library, &other.library)
            && Arc::ptr_eq(&self.palette, &other.palette)
            && (self.main, self.limit, self.dims, self.finer, self.needs)
                == (other.main, other.limit, other.dims, other.finer, other.needs)
    }
}

/// What costs time and is only made if some view shows it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Needs {
    /// The borders of all surfaces.
    pub borders: bool,
    /// The letters on studs.
    pub logos: bool,
    /// How much surfaces bulge.
    pub bulges: bool,
}

/// Turns parts into scenes. It remembers the pieces, so that a change costs as much as what changed.
///
/// The part itself is cut into chunks of some hundred lines. Every file it uses is one piece, however often it
/// appears.
#[derive(Default)]
pub struct Painter {
    setup: Option<Setup>,
    images: Images,
    pieces: Pieces,
    bodies: Bodies,
    still: Group,
    /// What is carried, as it was when it was grabbed.
    carried: Group,
    /// Which lines that are, and whether nothing is marked that comes along.
    carries: Option<(Arc<Carried>, bool)>,
    bulged: Bulged,
    /// The selected points of the last picture.
    points: Option<Arc<Model>>,
}

/// Lines that give light to each other, in chunks.
#[derive(Default)]
struct Group {
    chunks: Vec<Arc<Chunk>>,
    folds: Folds,
    /// Folds that belong to lines of other groups.
    beside: Vec<Fold>,
}

/// The models that show how much they bulge, by the ones they are made from and the values at their corners.
type Bulged = HashMap<(usize, Vec<[u32; 4]>), [Arc<Model>; 2]>;

/// Lines of the part that are drawn together.
struct Chunk {
    entries: Vec<Entry>,
    /// The points of its shapes.
    points: HashSet<VertexKey>,
    scene: Scene,
    range: Option<Bounds>,
    /// Files that have to be loaded for the rest.
    missing: BTreeSet<FileKey>,
}

/// A line with everything that decides how it looks.
#[derive(Clone)]
struct Entry {
    line: Arc<Line>,
    style: Style,
}

/// How a line looks, apart from what it says itself.
#[derive(Clone, PartialEq)]
struct Style {
    manner: Manner,
    inverted: bool,
    audience: Audience,
    print: Option<Arc<Print>>,
    /// Shapes of its file that differ from the others.
    singles: Singles,
    /// Its surfaces, if it is a solid body.
    body: Option<Surfaces>,
}

/// Surfaces that never change, so that equal means the same ones.
#[derive(Clone)]
struct Surfaces(Body);

impl PartialEq for Surfaces {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

/// What a scene consists of, and what is missing.
#[derive(Clone, Debug, Default)]
pub struct Painting {
    /// What can be drawn.
    pub scene: Scene,
    /// The lowest and the highest place of the part, unless it is empty.
    pub range: Option<Bounds>,
    /// Files that have to be loaded for the rest.
    pub not_loaded: BTreeSet<FileKey>,
}

impl Painter {
    /// The picture of a part.
    pub fn paint(&mut self, subject: &Subject<'_>) -> Painting {
        let setup = subject.setup;
        if self.setup.as_ref() != Some(setup) {
            *self = Self { setup: Some(setup.clone()), images: std::mem::take(&mut self.images), ..Self::default() };
        }
        let mut painting = Painting::default();
        let outline = Outline::new(subject.document);
        let prints = self.images.prints(&outline, &setup.library, setup.limit, &mut painting.not_loaded);
        self.bodies.refresh(subject.document, subject.detail);
        let items = outline.items.iter().filter(|item| is_drawn(item) && !subject.hidden.lines.contains(&item.line));
        let (carried, still): (Vec<_>, Vec<_>) =
            items.partition(|item| subject.carry.is_some_and(|carry| carry.takes(item)));
        let mut maker = Maker { setup, images: &mut self.images, pieces: &mut self.pieces };
        let style = |item: &Item| style(subject, item, &prints, &self.bodies);
        let mut lines = subject.document.lines().enumerate();
        let still = still.iter().filter_map(|item: &&Item| {
            let (_, line) = lines.find(|(position, _)| *position == item.position)?;
            Some((line, style(item)))
        });
        if let Some(Carry { carried: what, document, .. }) = subject.carry {
            // Nothing but its place changes while it is carried, except for the mark of what comes along.
            let key = (Arc::clone(what), subject.preview.is_empty());
            if !self
                .carries
                .as_ref()
                .is_some_and(|(before, is_unmarked)| Arc::ptr_eq(before, what) && *is_unmarked == key.1)
            {
                let entries = carried.iter().filter_map(|item| Some((document.line(item.line)?, style(item))));
                self.carried.paint(&mut maker, subject, entries, Vec::new(), &self.still);
                self.carries = Some(key);
            }
            let beside = carried.iter().filter(|item| what.beside.contains(&item.line));
            let beside = beside.filter_map(|item| Some(subject.document.line_at(item.position)?.meaning()));
            self.still.paint(&mut maker, subject, still, folds_in(beside).collect(), &self.carried);
        } else {
            self.still.paint(&mut maker, subject, still, Vec::new(), &self.carried);
            (self.carried, self.carries) = (Group::default(), None);
        }
        self.still.show(&mut painting, None);
        self.carried.show(&mut painting, subject.carry.map(|carry| carry.by));
        if setup.needs.bulges {
            self.bulged = show_bulges(subject, &mut painting.scene, &std::mem::take(&mut self.bulged));
        }
        for line in subject.document.lines().filter(|line| !subject.hidden.lines.contains(&line.id())) {
            if let Meaning::Backdrop(backdrop) = line.meaning() {
                let picture = self.images.find(&setup.library, &backdrop.path, &mut painting.not_loaded);
                let shown = picture.map(|picture| {
                    let [width, height] = picture.size().map(f64::from);
                    let decal = Decal { picture, gloss: None, projection: Projection::Planar, is_material: false };
                    backdrop_of(backdrop, decal, width / height, line.id(), mark(subject, line.id()))
                });
                painting.scene.instances.extend(shown);
            }
        }
        // While all of them are carried, they are the same ones in another place.
        let held = subject.carry.map_or(&subject.selection.points, |carry| carry.points);
        let points = held_points(held).map(|model| match self.points.take() {
            Some(before) if *before == model => before,
            _ => Arc::new(model),
        });
        self.points.clone_from(&points);
        painting.scene.instances.extend(points.map(|points| Instance {
            placement: subject.carry.map_or(Placement::IDENTITY, |carry| carry.by.to()),
            ..Instance::plain(points, UNKNOWN, UNKNOWN)
        }));
        self.images.clean();
        painting
    }
}

impl Group {
    /// Brings the chunks up to date. A chunk can stay if its lines and the folds around its points are the same, and one
    /// of another group can be taken over then.
    fn paint<'a>(
        &mut self,
        maker: &mut Maker<'_>,
        subject: &Subject<'_>,
        lines: impl Iterator<Item = (&'a Arc<Line>, Style)>,
        beside: Vec<Fold>,
        other: &Self,
    ) {
        let old = std::mem::take(&mut self.chunks);
        let (own, others) = (by_name(&old), by_name(&other.chunks));
        let cuts: Vec<_> = cuts(lines, |id| [&own, &others].map(|chunks| chunks.get(&id).copied())).collect();
        let stays: HashSet<_> = cuts.iter().filter_map(|cut| cut.same[0].map(Arc::as_ptr)).collect();
        let gone = old.iter().filter(|chunk| !stays.contains(&Arc::as_ptr(chunk)));
        let gone = gone.flat_map(|chunk| folds_of(&chunk.entries)).chain(self.beside.iter().copied());
        let come = cuts.iter().filter(|cut| cut.same[0].is_none()).flat_map(|cut| folds_of(cut.entries()));
        let touched = self.folds.exchange(gone, come.chain(beside.iter().copied()));
        self.beside = beside;
        let folds = &self.folds;
        let chunks = cuts.into_iter().map(|cut| {
            let [stays, taken] = cut.same;
            let stays = stays.filter(|chunk| !touched.iter().any(|point| chunk.points.contains(point)));
            let is_lit_alike =
                |chunk: &&Arc<Chunk>| chunk.points.iter().all(|point| folds.is_same_at(&other.folds, point));
            let known = stays.or_else(|| taken.filter(is_lit_alike));
            known.cloned().unwrap_or_else(|| Arc::new(chunk(maker, subject, folds, cut.entries().to_vec())))
        });
        self.chunks = chunks.collect();
    }

    /// Adds everything to a painting, in its own place or somewhere else.
    fn show(&self, painting: &mut Painting, by: Option<Placement>) {
        for chunk in &self.chunks {
            let instances = chunk.scene.instances.iter().cloned();
            painting.scene.instances.extend(instances.map(|instance| match &by {
                Some(by) => carried(instance, by),
                None => instance,
            }));
            let range = match &by {
                Some(by) => chunk.range_at(by),
                None => chunk.range,
            };
            painting.range = painting.range.into_iter().chain(range).reduce(Bounds::joined);
            painting.not_loaded.extend(chunk.missing.iter().cloned());
        }
    }
}

impl Chunk {
    /// The box around it in another place.
    fn range_at(&self, by: &Placement) -> Option<Bounds> {
        let is_diagonal = (0..3).all(|row| (0..3).all(|column| row == column || by.matrix[row][column] == 0.0));
        if is_diagonal {
            self.range.map(|range| range.placed(by))
        } else {
            Bounds::around(self.scene.points(&Scene::SHAPES).map(|point| *by * point))
        }
    }
}

/// The same somewhere else.
fn carried(instance: Instance, by: &Placement) -> Instance {
    // Pictures on shapes of the part stay where they are, and files take theirs along.
    let decal = instance
        .decal
        .map(|(decal, on)| if instance.tag.is_none() { (decal, (on.to() * *by).to()) } else { (decal, on) });
    Instance { placement: (*by * instance.placement.to()).to(), decal, ..instance }
}

/// Chunks by the names of their first lines, which stay when others change.
fn by_name(chunks: &[Arc<Chunk>]) -> HashMap<LineId, &Arc<Chunk>> {
    chunks.iter().filter_map(|chunk| Some((chunk.entries.first()?.line.id(), chunk))).collect()
}

fn folds_of(entries: &[Entry]) -> impl Iterator<Item = Fold> {
    folds_in(entries.iter().map(|entry| entry.line.meaning()))
}

fn mark(subject: &Subject<'_>, line: LineId) -> Mark {
    // What a tool would change is selected most of the time. What becomes of it matters more.
    if subject.preview.contains(&line) {
        Mark::Preview
    } else if subject.selection.lines.contains(&line) {
        Mark::Held
    } else {
        Mark::None
    }
}

/// How a line that is drawn looks now.
fn style(subject: &Subject<'_>, item: &Item, prints: &[Option<Arc<Print>>], bodies: &Bodies) -> Style {
    Style {
        manner: Manner { clockwise: item.clockwise, clipped: item.clipped, mark: mark(subject, item.line) },
        inverted: item.inverted.is_some(),
        audience: item.audience,
        print: item.texture.and_then(|at| prints[at].clone()),
        singles: Singles::of(item.line, subject.selection, subject.hidden),
        body: bodies.by_line.get(&item.line).map(|body| Surfaces(Arc::clone(body))),
    }
}

/// The lines of a chunk that is to be drawn.
struct Cut<'a> {
    /// The chunks that have exactly these lines: of the same group, and of another one.
    same: [Option<&'a Arc<Chunk>>; 2],
    /// The lines, if there is no such chunk.
    new: Vec<Entry>,
}

impl Cut<'_> {
    fn entries(&self) -> &[Entry] {
        self.same.iter().flatten().next().map_or(&self.new, |chunk| &chunk.entries)
    }

    /// Adds a line. As long as the lines are those of a known chunk nothing is copied, as most stay the same.
    fn add(&mut self, at: usize, line: &Arc<Line>, style: Style) {
        let is_same = |entry: &Entry| Arc::ptr_eq(&entry.line, line) && entry.style == style;
        self.narrow(at, |chunk| chunk.entries.get(at).is_some_and(is_same));
        if self.same.iter().all(Option::is_none) {
            self.new.push(Entry { line: Arc::clone(line), style });
        }
    }

    /// Leaves out chunks that turn out to be others. The first lines were still the same.
    fn narrow(&mut self, first: usize, is_same: impl Fn(&Chunk) -> bool) {
        let before = self.same.iter().flatten().next().copied();
        self.same = self.same.map(|chunk| chunk.filter(|chunk| is_same(chunk)));
        if let Some(before) = before.filter(|_| self.same.iter().all(Option::is_none)) {
            self.new = before.entries[..first].to_vec();
        }
    }
}

/// Cuts lines into chunks. Where one begins depends only on the lines themselves, so that a new line changes only the
/// chunk it is in. `known` finds chunks by their first line.
fn cuts<'a, 'b>(
    mut lines: impl Iterator<Item = (&'a Arc<Line>, Style)>,
    known: impl Fn(LineId) -> [Option<&'b Arc<Chunk>>; 2],
) -> impl Iterator<Item = Cut<'b>> {
    let mut next = lines.next();
    std::iter::from_fn(move || {
        let (line, style) = next.take()?;
        let mut cut = Cut { same: known(line.id()), new: Vec::new() };
        cut.add(0, line, style);
        let mut length = 1;
        for (line, style) in lines.by_ref() {
            // About every 500th line, spread evenly over all possible names.
            if line.id().number().wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 55 == 0 {
                next = Some((line, style));
                break;
            }
            cut.add(length, line, style);
            length += 1;
        }
        cut.narrow(length, |chunk| chunk.entries.len() == length);
        Some(cut)
    })
}

fn chunk(maker: &mut Maker<'_>, subject: &Subject<'_>, folds: &Folds, entries: Vec<Entry>) -> Chunk {
    let whole = |line, mark| Use {
        placement: Placement::IDENTITY,
        main: subject.setup.main,
        inverted: false,
        clipped: true,
        mark,
        line,
        first: 0,
        audience: Audience::Everyone,
        print: None,
    };
    let tones = Tones { palette: &subject.setup.palette, is_dim: false };
    let mut brushes = Brushes::new(tones, folds, subject.setup.needs.borders.then_some(Layer::Border));
    let (mut instances, mut missing) = (Vec::new(), BTreeSet::new());
    for Entry { line, style: Style { manner, inverted, audience, print, singles, body } } in &entries {
        let id = line.id();
        let reference = match Drawn::of(line.meaning()) {
            Some(Drawn::Shape(shape)) => {
                brushes.pick(*audience, print.as_ref()).shape(shape, *manner, Tag(id.number()));
                continue;
            }
            Some(Drawn::Solid { .. }) => {
                let body = body.iter().flat_map(|body| body.0.iter());
                brushes.pick(*audience, None).body(body, manner.mark, Tag(id.number()));
                continue;
            }
            Some(Drawn::Reference(reference)) => reference,
            None => continue,
        };
        let piece = match maker.named(&reference.name, &mut subject.file.cloned().into_iter().collect()) {
            Ok((piece, _)) => piece,
            Err(file) => {
                if file.is_none() {
                    // A file that can't be found still has a place where it can be taken.
                    instances.push(empty_box(reference.placement.to(), &whole(id, manner.mark)));
                }
                missing.extend(file);
                continue;
            }
        };
        missing.extend(piece.missing.iter().cloned());
        let whole = whole(id, manner.mark);
        let mut placed = Vec::new();
        let place = whole.below(reference, *inverted, manner.clipped, *audience, print.as_ref());
        let is_too_large = piece.uses > Piece::MOST_USES;
        if is_too_large {
            tracing::warn!(uses = piece.uses, "a file uses others too often to be drawn");
        } else if let Some(place) = place {
            maker.place(&piece, &place, &mut placed);
        }
        if piece.is_empty || is_too_large {
            placed.push(empty_box(reference.placement.to(), &whole));
        }
        placed.iter_mut().for_each(|instance| singles.apply(instance));
        mark_edges(&mut placed);
        instances.append(&mut placed);
    }
    let [main, edge] = tones.of(subject.setup.main);
    let mut points = HashSet::new();
    for (audience, print, brush) in brushes.done() {
        let (model, mut own) = brush.done();
        if points.is_empty() {
            points = own;
        } else {
            points.extend(own.drain());
        }
        instances.push(Instance {
            finish: tones.finish(subject.setup.main),
            decal: print.map(|print| (Arc::clone(&print.decal), print.placement.to())),
            occasion: occasion(audience),
            ..Instance::plain(Arc::new(model), main, edge)
        });
    }
    let scene = Scene { instances };
    let range = Bounds::around(scene.points(&Scene::SHAPES));
    Chunk { entries, points, scene, range, missing }
}

/// Stands for a file in which there is nothing to see, or far too much.
fn empty_box(placement: Placement<f32>, place: &Use) -> Instance {
    let mut model = Model::default();
    // There is a place where it can be taken, even if boxes aren't shown.
    model.draw(Layer::Point, dot(Vector::ZERO, Tag::default()));
    let layer = marked(place.mark).unwrap_or(Layer::Empty);
    let around = Bounds { low: Vector([-1.0; 3]), high: Vector([1.0; 3]) };
    around.edges().for_each(|ends| model.draw(layer, line(ends, Tag::default())));
    let plain = Instance::plain(Arc::new(model), UNKNOWN, UNKNOWN);
    Instance { placement, tag: Some(Tag(place.line.number())), occasion: Occasion::Working, ..plain }
}

/// Bulges depend on the neighbours in other files, so that uses of a file only share a model if theirs are the same.
/// Answers with the models that are used now, for the next time.
fn show_bulges(subject: &Subject<'_>, scene: &mut Scene, before: &Bulged) -> Bulged {
    let mut faces = flatten(subject.document, subject.file, &subject.setup.library).shapes;
    faces.retain(|placed| placed.shape.kind().is_face());
    let facets = faces.iter().map(|Placed { shape, clockwise, .. }| Facet {
        corners: shape.points(),
        is_clockwise: *clockwise == Some(true),
    });
    let facets: Vec<_> = facets.collect();
    let names = faces.iter().map(|placed| (placed.line.number(), placed.inside.map(u64::from)));
    let values = facets.iter().map(|facet| facet.is_clockwise).zip(bulges(&facets));
    let values: HashMap<_, _> = names.zip(values).collect();
    let mut models = Bulged::new();
    for instance in scene.instances.iter_mut().filter(|instance| !instance.model.faces.is_empty()) {
        let bulges = instance.model.faces.iter().map(|face| {
            let place = |tag: Tag| (tag.0, Some(instance.first + face.tag.0));
            let Some((is_clockwise, values)) = values.get(&instance.tag.map_or((face.tag.0, None), place)) else {
                return [0.0; 4];
            };
            // The corners of the model go around the front that its own file says.
            let order = if face.corners[2] == face.corners[3] { [0, 1, 2, 2] } else { [0, 1, 2, 3] };
            let is_known = face.side != Side::Unknown;
            let order = if is_known && *is_clockwise != instance.inverted { turned(order) } else { order };
            order.map(|at: usize| values[at])
        });
        let bulges: Vec<_> = bulges.collect();
        let bits = bulges.iter().map(|values| values.map(f32::to_bits)).collect();
        let [_, model] = models.entry((Arc::as_ptr(&instance.model).addr(), bits)).or_insert_with_key(|key| {
            before.get(key).cloned().unwrap_or_else(|| {
                let mut model = Model::clone(&instance.model);
                model.faces.iter_mut().zip(bulges).for_each(|(face, bulges)| face.bulges = bulges);
                [Arc::clone(&instance.model), Arc::new(model)]
            })
        });
        instance.model = Arc::clone(model);
    }
    models
}

/// A picture behind the part. It is only seen by who looks straight at it, unless it is selected.
fn backdrop_of(backdrop: &Backdrop, decal: Decal, aspect: f64, line_id: LineId, mark: Mark) -> Instance {
    let tag = Tag(line_id.number());
    let corners = [[-1.0, -1.0], [-1.0, 1.0], [1.0, 1.0], [1.0, -1.0]].map(Vector::flat);
    let face = Face {
        corners,
        normals: None,
        bulges: [0.0; 4],
        ink: Ink::Main,
        finish: viewport::Finish::Plain,
        side: Side::Unknown,
        mark,
        tag,
    };
    let mut model = Model { faces: vec![face], ..Model::default() };
    if mark != Mark::None {
        border(&mut model, Layer::Held, &face);
    }
    let place = backdrop.placement();
    let [width, height] = backdrop.scale.map(|scale| scale.to_f64());
    let size = Matrix::scale(Vector([width * aspect, height, 1.0]));
    // The coordinates of a picture begin at its corner.
    let picture = Placement { matrix: Matrix::scale(Vector([0.5, 0.5, 0.0])), offset: Vector([0.5, 0.5, 0.0]) };
    let [_, _, away] = place.matrix.columns();
    Instance {
        placement: Placement { matrix: place.matrix * size, ..place }.to(),
        tag: Some(tag),
        decal: Some((Arc::new(decal), picture)),
        occasion: Occasion::Backdrop((mark == Mark::None).then(|| away.to())),
        // Where the picture is clear, one sees through it.
        ..Instance::plain(Arc::new(model), [0; 4], UNKNOWN)
    }
}

fn held_points(points: &BTreeMap<VertexKey, Point>) -> Option<Model> {
    let mut model = Model::default();
    for point in points.values() {
        model.draw(Layer::HeldPoint, dot(point.drawn(), Tag::default()));
    }
    (!model.is_empty()).then_some(model)
}
