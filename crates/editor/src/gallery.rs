use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use ldraw::{Colour, Definition, FileKey, Found, Palette, SolidDetail};
use mesh::{Bounds, Matrix, Placement, Vector};
use tools::Selection;
use viewport::{Frame, Instance, Scene, View};

use crate::{Editor, Stage, Theme, Viewing};
use painter::{Needs, Painter, Setup, Subject};

/// Small pictures of many files side by side, all seen from the same direction.
#[derive(Default)]
pub struct Gallery {
    painter: Painter,
    /// What all pictures depend on.
    base: Option<(Arc<Palette>, Colour)>,
    pictures: HashMap<FileKey, Picture>,
    scene: Scene,
}

/// Where a picture goes, measured like the [`Frame`].
#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    /// The name of the file as in a reference.
    pub name: String,
    /// The middle.
    pub middle: [f64; 2],
    /// How wide and high it is.
    pub size: f64,
}

/// A file as it was painted once.
struct Picture {
    definition: Arc<Definition>,
    instances: Vec<Instance>,
    centre: Vector,
    radius: f64,
}

/// How much of its place a picture fills however it is turned.
const FILLED: f64 = 0.92;

impl Gallery {
    /// Everything that can be seen.
    pub const fn scene(&self) -> &Scene {
        &self.scene
    }

    /// How the pictures look: the usual way, with nothing around them.
    pub fn view(&self, frame: Frame, theme: &Theme) -> View {
        let mut viewing = Viewing::default();
        viewing.eyes[0].display.floor = false;
        Stage::default().view(frame, 0, &viewing, theme)
    }

    /// Puts pictures into cells. Answers with the files that have to be loaded to show the rest.
    pub fn refresh(&mut self, cells: &[Cell], frame: &Frame, editor: &Editor, main: Colour) -> BTreeSet<FileKey> {
        let base = (Arc::clone(editor.palette()), main);
        if !self.base.as_ref().is_some_and(|(palette, colour)| Arc::ptr_eq(palette, &base.0) && *colour == main) {
            self.pictures.clear();
            self.base = Some(base);
        }
        let mut missing = BTreeSet::new();
        self.scene.instances.clear();
        for cell in cells {
            let (file, definition) = match editor.library().find(&cell.name) {
                Found::Here(file, definition) => (file, definition),
                Found::NotLoaded(file) => {
                    missing.insert(file);
                    continue;
                }
                Found::Missing => continue,
            };
            if !self.pictures.get(&file).is_some_and(|picture| Arc::ptr_eq(&picture.definition, &definition)) {
                match Picture::paint(&mut self.painter, editor, main, &file, definition) {
                    Ok(picture) => drop(self.pictures.insert(file.clone(), picture)),
                    Err(mut others) => {
                        missing.append(&mut others);
                        continue;
                    }
                }
            }
            if let Some(picture) = self.pictures.get(&file) {
                self.scene.instances.extend(picture.placed(cell, frame));
            }
        }
        missing
    }
}

impl Picture {
    fn paint(
        painter: &mut Painter,
        editor: &Editor,
        main: Colour,
        file: &FileKey,
        definition: Arc<Definition>,
    ) -> Result<Self, BTreeSet<FileKey>> {
        let nothing = Selection::default();
        let painting = painter.paint(&Subject {
            document: definition.document(),
            file: Some(file),
            selection: &nothing,
            hidden: &nothing,
            preview: &BTreeSet::new(),
            detail: SolidDetail::Full,
            carry: None,
            setup: &Setup {
                library: Arc::clone(editor.library()),
                palette: Arc::clone(editor.palette()),
                main,
                limit: editor.picture_limit,
                dims: false,
                finer: None,
                needs: Needs::default(),
            },
        });
        if !painting.not_loaded.is_empty() {
            return Err(painting.not_loaded);
        }
        let scene = painting.scene;
        let centre = painting.range.map_or(Vector::ZERO, Bounds::middle);
        let radius = scene.points(&Scene::SHAPES).map(|point| (point - centre).length()).fold(0.0, f64::max).max(1e-6);
        Ok(Self { definition, instances: scene.instances, centre, radius })
    }

    /// The same at the place of a cell.
    fn placed(&self, cell: &Cell, frame: &Frame) -> impl Iterator<Item = Instance> {
        let scale = FILLED * cell.size / (2.0 * self.radius * frame.camera.scale);
        let offset = frame.unproject(cell.middle[0], cell.middle[1]) - self.centre * scale;
        let place = Placement { matrix: Matrix::scale(Vector([scale; 3])), offset }.to::<f32>();
        self.instances.iter().map(move |instance| {
            let mut instance = instance.clone();
            instance.placement = place * instance.placement;
            instance
        })
    }
}
