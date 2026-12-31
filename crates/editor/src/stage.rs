mod look;

use std::collections::BTreeSet;
use std::sync::Arc;

use decimal::Decimal;
use ldraw::{FileKey, SolidDetail};
use mesh::{Bounds, Placement, Vector};
use tools::Axes;
use viewport::{Area, Camera, FaceMode, Frame, Layer, Look, Scene};

use crate::part::Drag;
use crate::{Editor, Handle, Part, PartId, Viewing};
use painter::{Needs, Painter, Setup, Subject};

/// The pictures of a part, and what is where in them.
#[derive(Default)]
pub struct Stage {
    painter: Painter,
    /// The part that is seen.
    pub(crate) part: Option<PartId>,
    scene: Scene,
    range: Option<Bounds>,
    /// Where the handles are.
    pivot: Placement<Decimal>,
    /// The axes on which something follows the pointer without a pressed button.
    guides: Axes,
    /// Whether the main colour is so yellow that something yellow can't be seen on it.
    is_yellow: bool,
    /// From where conditional lines were seen.
    seen_from: Vec<Vector<f32>>,
}

impl Stage {
    /// Brings the pictures of the part that is worked on up to date for everything that some view shows. Answers with
    /// the files that have to be loaded to show the rest.
    pub fn refresh(&mut self, editor: &Editor, viewing: &Viewing) -> BTreeSet<FileKey> {
        match editor.part() {
            Some(part) => self.refresh_part(editor, part, viewing),
            None => {
                *self = Self::default();
                BTreeSet::new()
            }
        }
    }

    /// The same for one of the open parts.
    pub fn refresh_part(&mut self, editor: &Editor, part: &Part, viewing: &Viewing) -> BTreeSet<FileKey> {
        let nothing = BTreeSet::new();
        // Views that show no part yet will show the one that is worked on.
        let eyes = || viewing.eyes.iter().filter(|eye| eye.part.is_none_or(|shown| shown == part.id()));
        let shows = |what: &dyn Fn(&crate::Display) -> bool| eyes().any(|eye| what(&eye.display));
        let setup = Setup {
            library: Arc::clone(editor.library()),
            palette: Arc::clone(editor.palette()),
            main: viewing.main,
            limit: editor.picture_limit,
            dims: viewing.sees_through,
            finer: viewing.is_finer.then_some(viewing.quality),
            needs: Needs {
                borders: shows(&|display| display.borders || display.faces == FaceMode::Hidden),
                logos: shows(&|display| display.logos),
                bulges: shows(&|display| display.faces == FaceMode::Bulges),
            },
        };
        let painting = self.painter.paint(&Subject {
            document: part.shown(),
            file: part.file(),
            selection: part.selection(),
            hidden: part.hidden(),
            preview: part.preview().unwrap_or(&nothing),
            detail: if part.drag.is_some() { SolidDetail::Draft } else { SolidDetail::Full },
            carry: part.drag.as_ref().filter(|_| part.answer().is_none()).and_then(Drag::carries),
            setup: &setup,
        });
        (self.part, self.scene, self.range) = (Some(part.id()), painting.scene, painting.range);
        self.pivot = editor.pivot_of(part);
        self.guides = part.drag.as_ref().and_then(|drag| drag.instant).map_or(Axes::NONE, Handle::axes);
        let [red, green, blue, _] = editor.palette().surface(viewing.main).unwrap_or_default();
        self.is_yellow = red > 200 && green > 150 && blue < 130;
        painting.not_loaded
    }

    /// Remembers from where the part was looked at, for views that tell which conditional lines were seen so far. Call
    /// it for the views of the part before they are drawn.
    pub fn look_around(&mut self, viewing: &Viewing, cameras: impl Iterator<Item = Camera>) {
        /// The square of the smallest distance between two directions: about two degrees.
        const NEAR: f32 = 0.001;
        if !Self::has_memory(viewing) {
            self.seen_from.clear();
            return;
        }
        for camera in cameras {
            let direction: Vector<f32> = camera.orientation[2].to();
            let distance = |other: &Vector<f32>| (*other - direction).dot(*other - direction);
            if self.seen_from.iter().all(|other| distance(other) > NEAR) {
                if self.seen_from.len() == Look::MEMORY {
                    // The one that differs least from the one before it is missed least.
                    let gap = |at: &usize| 1.0 - self.seen_from[*at].dot(self.seen_from[*at - 1]);
                    let least = (1..Look::MEMORY).min_by(|a, b| gap(a).total_cmp(&gap(b)));
                    least.map(|at| self.seen_from.remove(at));
                }
                self.seen_from.push(direction);
            }
        }
    }

    /// Everything that can be seen.
    pub const fn scene(&self) -> &Scene {
        &self.scene
    }

    /// How wide, high and deep it all is. Nothing if there is nothing.
    pub fn size(&self) -> Option<[f64; 3]> {
        self.range.map(|range| range.size().0)
    }

    /// Whether all of it is inside of a picture.
    pub(crate) fn is_within(&self, frame: &Frame) -> bool {
        let inner = Area { x: 0.0, y: 0.0, ..frame.area };
        self.range.is_none_or(|range| {
            range.edges().flatten().map(|corner| frame.place(corner)).all(|[x, y]| inner.contains(x, y))
        })
    }

    /// The camera that shows the whole part in a picture of this size, looking in the same direction as another one.
    /// The part keeps clear of what covers the picture.
    pub fn fitting(&self, camera: Camera, [width, height]: [f64; 2], covers: &[Area]) -> Camera {
        /// How much of the picture the part may take.
        const FILLED: f64 = 0.72;
        /// How far it stays away from what covers the picture, in pixels.
        const GAP: f64 = 8.0;
        // What can't be seen has points at least. Without anything else, a part is as large as its helpers.
        let seen = [&[Layer::Edge, Layer::Conditional, Layer::Point][..], &[Layer::Distance, Layer::Angle]]
            .into_iter()
            .find_map(|layers| Bounds::around(self.scene.points(layers).map(|point| camera.orientation * point)));
        let Some(seen) = seen else { return camera };
        let [across, along, _] = seen.size().map(|size| size.max(1.0)).0;
        let middle = [width / 2.0, height / 2.0];
        let inner = Area {
            x: middle[0] * (1.0 - FILLED),
            y: middle[1] * (1.0 - FILLED),
            width: width * FILLED,
            height: height * FILLED,
        };
        let free = covers.iter().fold(inner, |free, cover| free.beside(cover, GAP));
        // Where hardly anything is free, it is better to see the part behind something.
        let free = if free.width.min(free.height) < GAP { inner } else { free };
        let [x, y] = free.middle();
        let scale = (free.width / across).min(free.height / along);
        let fitted = Camera { centre: camera.orientation.transposed() * seen.middle(), scale, ..camera };
        fitted.panned(x - middle[0], y - middle[1])
    }
}
