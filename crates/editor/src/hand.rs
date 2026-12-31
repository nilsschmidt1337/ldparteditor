use std::collections::BTreeMap;
use viewport::{Area, Camera, Covering, Frame, Held, Layout, Steering, SteeringKind, steps_of, zoomed_at};

use decimal::Decimal;
use ldraw::LineId;
use mesh::{Placement, Vector};
use tools::{Motion, Selection};

use crate::adding::{Pressed, Touch};
use crate::stages::Shown;
use crate::{Act, Adding, Addition, Combine, Editor, Handle, Handles, PartId, Problem, Stages, Theme, Viewing, Zone};

/// What the pointer does in the views: a state machine from presses, movements and releases to [`Deed`]s. It never
/// changes anything itself, and it doesn't matter where its events come from.
#[derive(Debug, Default)]
pub struct Hand {
    /// Where every pointer is that is pressed.
    pointers: BTreeMap<i32, [f64; 2]>,
    doing: Option<Doing>,
    /// How the views lay when it was pressed, as they have no lasting names. If they lie differently, it is over.
    layout: Option<Layout>,
}

/// What can be seen while the hand works.
pub struct Sight<'a> {
    /// The parts.
    pub editor: &'a Editor,
    /// How the user looks at them.
    pub viewing: &'a Viewing,
    /// What is in the views.
    pub stages: &'a Stages,
    /// The room for all views, in pixels. All places are measured in it.
    pub room: Area,
}

/// A pointer that is pressed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Press {
    /// Tells pointers apart that are pressed at the same time.
    pub pointer: i32,
    /// Where.
    pub at: [f64; 2],
    /// With what.
    pub button: Button,
    /// The keys that were held.
    pub held: Held,
}

/// What a pointer is pressed with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    /// The usual button, or the tip of a pen.
    Left,
    /// The wheel.
    Middle,
    /// The other button.
    Right,
    /// A finger.
    Finger,
}

/// Something that the hand did.
#[derive(Clone, Debug, PartialEq)]
pub enum Deed {
    /// Changed how the user looks at parts.
    View(ViewDeed),
    /// Changed the parts, or what is selected in them.
    Edit(Box<EditDeed>),
    /// Asked for the menu of a view, at this place.
    Menu(usize, [f64; 2]),
    /// Tried something that is not possible, for this reason.
    Fail(Problem),
}

/// Something that the hand did with the views.
#[derive(Clone, Debug, PartialEq)]
pub enum ViewDeed {
    /// Began to work in a view.
    Enter(usize),
    /// Moved the camera of a view.
    Look(usize, Camera),
    /// Sent the camera of a view somewhere else.
    Send(usize, Camera),
    /// Touched a handle.
    Touch(Handle),
    /// Went on with the shape that is added, or ended adding.
    Add(Option<Adding>),
    /// Let go of something after this movement.
    Finish(Motion),
}

/// Something that the hand did with the parts.
#[derive(Clone, Debug, PartialEq)]
pub enum EditDeed {
    /// Works on the part of another view.
    Show(PartId),
    /// Picked something to select it.
    Select(Selection, Combine),
    /// Took hold of what is selected and moved it.
    Take(Placement<Decimal>),
    /// Moved what is held; this is the whole way since it was taken.
    Drag(Placement<Decimal>),
    /// Let go of it.
    Release,
    /// Added these lines.
    Add(Vec<String>),
    /// Put the handles on a point of a surface.
    Place(LineId, Option<u32>, Vector),
    /// Put the handles where the only used file is that is selected.
    PlaceOnSubpart,
}

/// What the pressed pointers are doing.
#[derive(Clone, Debug)]
struct Doing {
    /// In which view it began.
    eye: usize,
    /// Where the first pointer was then, and where one was the last time.
    start: [f64; 2],
    at: [f64; 2],
    what: What,
}

#[derive(Clone, Debug)]
enum What {
    /// Pressed, but not far enough moved to say what for.
    Press(Button),
    /// Moves the camera with a button.
    Steer(Steering, Button),
    /// Draws a rectangle around what will be selected.
    Band,
    /// Holds what is selected by one of its handles, which stay where they were when it began.
    Hold { handles: Box<Handles>, handle: Handle, motion: Option<Motion> },
    /// Moves and scales with two fingers, which were here at first.
    Pinch(Camera, [[f64; 2]; 2]),
}

/// How far a pointer can move and still mean the place where it was pressed, in pixels: one that draws a rectangle, or
/// a finger.
const STILL: f64 = 4.0;
/// How far the right button can move the picture, to the side and up or down together, and still ask for the menu.
const ASKS: f64 = 5.0;

impl ViewDeed {
    /// Does it.
    pub fn apply(self, viewing: &mut Viewing) {
        match self {
            Self::Enter(eye) => drop(viewing.enter(eye)),
            Self::Look(eye, camera) => viewing.look(eye, camera),
            Self::Send(eye, camera) => viewing.travel(|viewing| viewing.look(eye, camera)),
            Self::Touch(handle) => viewing.handling.touched = Some(handle),
            Self::Add(adding) => viewing.adding = adding,
            Self::Finish(motion) => viewing.snap.follow(&motion),
        }
    }
}

impl EditDeed {
    /// Does it.
    pub fn apply(self, editor: &mut Editor, viewing: &Viewing) -> Result<(), Problem> {
        match self {
            Self::Show(part) => editor.show(part),
            Self::Select(picked, combine) => editor.select_by_hand(viewing, picked, combine)?,
            Self::Take(by) => {
                editor.grab(viewing)?;
                editor.drag(&by)?;
            }
            Self::Drag(by) => editor.drag(&by)?,
            Self::Release => editor.release(),
            // A line that shows the size of a picture is what comes next.
            Self::Add(lines) if viewing.measuring.is_some() => editor.add_selected(lines)?,
            Self::Add(lines) => editor.add_lines(lines)?,
            Self::Place(line, inside, at) => editor.set_pivot_on(line, inside, at)?,
            Self::PlaceOnSubpart => editor.set_pivot_on_subpart()?,
        }
        Ok(())
    }
}

impl Sight<'_> {
    fn frame(&self, eye: usize) -> Option<Frame> {
        self.viewing.frames(self.room).into_iter().find_map(|(at, frame)| (at == eye).then_some(frame))
    }

    fn at(&self, at: [f64; 2]) -> Option<Shown<'_>> {
        self.stages.at(self.viewing, self.room, at)
    }

    /// What is seen in the middle of a view that shows only some of its part. Turned around anything nearer or farther
    /// away, that would leave the view.
    fn middle(&self, eye: usize) -> Option<Vector> {
        let frame = self.frame(eye)?;
        let shown = self.stages.show(self.viewing, &Theme::default(), eye, frame)?;
        if shown.stage.is_within(&frame) {
            return None;
        }
        let [x, y] = [frame.area.width / 2.0, frame.area.height / 2.0];
        Some(shown.stage.scene().face_at(&shown.view, x, y, Covering::Every)?.at)
    }

    /// Goes on with the shape that is added, with what is at a place or in a rectangle that begins there.
    fn add<T>(
        &self,
        from: [f64; 2],
        to: Option<[f64; 2]>,
        held: Held,
        next: impl FnOnce(&Adding, &Touch<'_>) -> T,
    ) -> Option<T> {
        let (adding, shown) = (self.viewing.adding.as_ref()?, self.at(from)?);
        // Shapes grow only in the part that is worked on.
        self.editor.part().filter(|part| self.viewing.eyes[shown.eye].part == Some(part.id()))?;
        let points = shown.points(self.editor, self.viewing, zone(&shown, from, to));
        let (editor, viewing, frame) = (self.editor, self.viewing, &shown.view.frame);
        let at = to.is_none().then(|| inside(frame.area, from));
        let surface = at.and_then(|at| shown.surface_at(editor, viewing, at));
        Some(next(adding, &Touch { editor, viewing, frame, points: &points, at, surface: surface.as_ref(), held }))
    }

    /// Selects what is at a place or in a rectangle that begins there. Control keeps what was selected before: a press
    /// changes whether something is selected, and a rectangle only does that with Alt.
    fn select(&self, from: [f64; 2], to: Option<[f64; 2]>, held: Held) -> Option<Deed> {
        let shown = self.at(from)?;
        let picked = shown.pick(self.editor, self.viewing, zone(&shown, from, to))?;
        let combine = match (held.control, to) {
            (false, _) => Combine::Replace,
            (true, Some(_)) if !held.alt => Combine::Add,
            (true, _) => Combine::Toggle,
        };
        Some(Deed::Edit(Box::new(EditDeed::Select(picked, combine))))
    }

    /// What it takes to work in a view.
    fn enter(&self, eye: usize) -> impl Iterator<Item = Deed> + use<> {
        let part = self.viewing.eyes[eye].part.filter(|part| self.editor.current() != Some(*part));
        let enter = (eye != self.viewing.active || part.is_some()).then_some(Deed::View(ViewDeed::Enter(eye)));
        enter.into_iter().chain(part.map(|part| Deed::Edit(Box::new(EditDeed::Show(part)))))
    }

    /// The view at a place, and the handle there.
    fn handle_at(&self, at: [f64; 2]) -> Option<(usize, Handle)> {
        let (eye, frame) = self.viewing.frame_at(self.room, at)?;
        let [x, y] = inside(frame.area, at);
        Some((eye, self.viewing.handles(self.editor, eye, frame)?.at(x, y)?))
    }
}

/// A place of the room, seen from the corner of a view.
fn inside(area: Area, [x, y]: [f64; 2]) -> [f64; 2] {
    [x - area.x, y - area.y]
}

/// A place in a view, or a rectangle that begins there.
fn zone(shown: &Shown<'_>, from: [f64; 2], to: Option<[f64; 2]>) -> Zone {
    let area = shown.view.frame.area;
    let from = inside(area, from);
    to.map_or(Zone::At(from[0], from[1]), |to| Zone::Within([from, inside(area, to)]))
}

impl Hand {
    /// A pointer is pressed.
    pub fn press(&mut self, sight: &Sight<'_>, press: Press) -> Vec<Deed> {
        if self.is_outdated(sight) {
            return self.cancel();
        }
        let Some((eye, frame)) = sight.viewing.frame_at(sight.room, press.at) else { return Vec::new() };
        if sight.editor.instant().is_some() {
            // Only the usual button ends it, and nothing else can begin.
            return if press.button == Button::Left { self.let_go() } else { Vec::new() };
        }
        // Nobody told that it was let go before.
        let lost = if self.pointers.contains_key(&press.pointer) { self.cancel() } else { Vec::new() };
        if matches!(self.what(), Some(What::Hold { .. } | What::Pinch(..))) {
            return lost;
        }
        self.layout = Some(sight.viewing.layout.clone());
        self.pointers.insert(press.pointer, press.at);
        if let [first, second] = self.pointers.values().copied().collect::<Vec<_>>()[..] {
            if press.button == Button::Finger {
                let eye = self.doing.as_ref().map_or(eye, |doing| doing.eye);
                let what = What::Pinch(sight.viewing.eyes[eye].camera, [first, second]);
                self.doing = Some(Doing::new(eye, first, what));
            }
            return lost;
        }
        let mut looks = None;
        let doing = match press.button {
            Button::Middle | Button::Right => {
                let kind = sight.viewing.mouse.steering(press.button == Button::Middle);
                let steering = Self::steer(sight, eye, frame, press.at, kind);
                looks = (steering.camera != frame.camera).then_some(Deed::View(ViewDeed::Look(eye, steering.camera)));
                Some(Doing::new(eye, press.at, What::Steer(steering, press.button)))
            }
            Button::Left => Self::take(sight, eye, press.at, press.held),
            Button::Finger => None,
        };
        self.doing = doing.or_else(|| Some(Doing::new(eye, press.at, What::Press(press.button))));
        lost.into_iter().chain(sight.enter(eye)).chain(looks).collect()
    }

    /// The wheel was turned towards the user by some notches. In the original, it also works while a button moves the
    /// camera.
    pub fn roll(&self, sight: &Sight<'_>, at: [f64; 2], notches: f64) -> Vec<Deed> {
        let mouse = sight.viewing.mouse;
        let steered = match &self.doing {
            Some(Doing { eye, what: What::Steer(..), .. }) if !mouse.is_new => {
                sight.frame(*eye).map(|frame| (*eye, frame))
            }
            _ => None,
        };
        Self::zoom(sight, steered.or_else(|| self.under(sight, at)), |frame| {
            mouse.rolled(frame, inside(frame.area, at), notches)
        })
    }

    /// Two fingers on a touch pad went apart until everything between them was this many times as large.
    pub fn stretch(&self, sight: &Sight<'_>, at: [f64; 2], factor: f64) -> Vec<Deed> {
        Self::zoom(sight, self.under(sight, at), |frame| zoomed_at(frame, steps_of(factor), inside(frame.area, at)))
    }

    /// The view under a pointer that nothing is done with.
    fn under(&self, sight: &Sight<'_>, at: [f64; 2]) -> Option<(usize, Frame)> {
        sight.viewing.frame_at(sight.room, at).filter(|_| !self.is_busy())
    }

    fn zoom(sight: &Sight<'_>, view: Option<(usize, Frame)>, look: impl FnOnce(&Frame) -> Camera) -> Vec<Deed> {
        let Some((eye, frame)) = view else { return Vec::new() };
        sight.enter(eye).chain([Deed::View(ViewDeed::Look(eye, look(&frame)))]).collect()
    }

    /// A pointer moved, pressed or not.
    pub fn moved(&mut self, sight: &Sight<'_>, pointer: i32, at: [f64; 2], held: Held) -> Vec<Deed> {
        if self.is_outdated(sight) {
            return self.cancel();
        }
        if let Some(place) = self.pointers.get_mut(&pointer) {
            *place = at;
        } else if !self.pointers.is_empty() {
            // Something else has begun with the others.
            return Vec::new();
        }
        let mut begins = false;
        if let Some(Doing { eye, start, what: What::Press(button), .. }) = self.doing {
            if (at[0] - start[0]).hypot(at[1] - start[1]) < STILL {
                return Vec::new();
            }
            self.doing = Some(Self::drag(sight, eye, start, button, held));
            begins = true;
        } else if self.doing.is_none() && self.pointers.is_empty() {
            let Some(handle) = sight.editor.instant() else { return Self::touch(sight, at, held) };
            self.layout = Some(sight.viewing.layout.clone());
            self.doing = Self::hold(sight, sight.viewing.active, at, handle);
            begins = true;
        }
        let is_dragging = sight.editor.is_dragging();
        if !begins && !is_dragging && matches!(self.what(), Some(What::Hold { motion: Some(_), .. })) {
            // Nothing could be moved, or Escape put it back.
            self.doing = None;
        }
        let Some(doing) = &mut self.doing else { return Vec::new() };
        let (eye, snap) = (doing.eye, &sight.viewing.snap);
        let Some(Frame { area, camera: now }) = sight.frame(eye) else { return Vec::new() };
        doing.at = at;
        let at = inside(area, at);
        let deed = match &mut doing.what {
            What::Steer(steering, _) => {
                // While something is added, Control only says that nothing is snapped to.
                let is_adding = steering.kind == SteeringKind::Pan && sight.viewing.adding.is_some();
                let held = Held { control: held.control && !is_adding, ..held };
                let camera = steering.camera(now, at, area, held, snap.steps().turn.to_f64());
                Some(Deed::View(ViewDeed::Look(eye, camera)))
            }
            What::Hold { handles, handle, motion } => {
                let handle = sight.editor.instant().unwrap_or(*handle);
                let now = handles.motion(handle, inside(area, doing.start), at, snap);
                let by = now.placement(handles.pivot());
                let deed = if is_dragging { EditDeed::Drag(by) } else { EditDeed::Take(by) };
                let is_other = motion.map_or(!now.is_nothing(), |before| before != now);
                is_other.then(|| {
                    *motion = Some(now);
                    Deed::Edit(Box::new(deed))
                })
            }
            What::Pinch(camera, start) => match self.pointers.values().copied().collect::<Vec<_>>()[..] {
                [first, second] => {
                    let camera = pinched(*camera, area, *start, [first, second]);
                    Some(Deed::View(ViewDeed::Look(eye, camera)))
                }
                _ => None,
            },
            What::Press(_) | What::Band => None,
        };
        deed.into_iter().collect()
    }

    /// What dragging does that began here, with something that also presses.
    fn drag(sight: &Sight<'_>, eye: usize, start: [f64; 2], button: Button, held: Held) -> Doing {
        let finger = sight.frame(eye).filter(|_| button == Button::Finger).map(|frame| {
            let steering = || Self::steer(sight, eye, frame, start, sight.viewing.mouse.turning());
            let turning = || Doing::new(eye, start, What::Steer(steering(), button));
            Self::take(sight, eye, start, held).unwrap_or_else(turning)
        });
        finger.unwrap_or_else(|| Doing::new(eye, start, What::Band))
    }

    /// How a view is moved that is pressed here. With the new controls, it turns around what is seen.
    fn steer(sight: &Sight<'_>, eye: usize, frame: Frame, start: [f64; 2], kind: SteeringKind) -> Steering {
        let turns = kind == SteeringKind::Orbit && !sight.viewing.eyes[eye].is_locked;
        let middle = turns.then(|| sight.middle(eye)).flatten();
        let camera = Camera { centre: middle.unwrap_or(frame.camera.centre), ..frame.camera };
        Steering { camera, start: inside(frame.area, start), kind }
    }

    /// Takes hold of what is selected by the handle here, or anywhere with Shift.
    fn take(sight: &Sight<'_>, eye: usize, start: [f64; 2], held: Held) -> Option<Doing> {
        let joined = |handle: Handle| {
            let before = sight.viewing.handling.touched.filter(|_| held.control);
            before.map_or(handle, |before| handle.joined(before))
        };
        let handle = sight.handle_at(start).map(|(_, handle)| joined(handle));
        let anywhere = || (held.shift && sight.viewing.adding.is_none()).then_some(Handle::Pan);
        Self::hold(sight, eye, start, handle.or_else(anywhere)?)
    }

    fn hold(sight: &Sight<'_>, eye: usize, start: [f64; 2], handle: Handle) -> Option<Doing> {
        let frame = sight.frame(eye)?;
        let handles = Handles::new(sight.editor.pivot(), sight.viewing.act, frame, &sight.viewing.handling);
        Some(Doing::new(eye, start, What::Hold { handles: Box::new(handles), handle, motion: None }))
    }

    /// What a pointer does that isn't pressed: it shows what is added, or touches a handle. With Control held, the
    /// handles that were touched before stay.
    fn touch(sight: &Sight<'_>, at: [f64; 2], held: Held) -> Vec<Deed> {
        if let Some(before) = &sight.viewing.adding {
            let now = sight.add(at, None, held, |adding, touch| adding.hover(touch)).filter(|now| now != before);
            return now.map(|now| Deed::View(ViewDeed::Add(Some(now)))).into_iter().collect();
        }
        let before = sight.viewing.handling.touched;
        let handle = sight.handle_at(at).map(|(_, handle)| match before {
            Some(before) if held.control => handle.joined(before),
            _ => handle,
        });
        let new = handle.filter(|handle| before != Some(*handle));
        new.map(|handle| Deed::View(ViewDeed::Touch(handle))).into_iter().collect()
    }

    /// Leaves what is held where it is.
    fn let_go(&mut self) -> Vec<Deed> {
        let motion = match self.doing.take().map(|doing| doing.what) {
            Some(What::Hold { motion, .. }) => motion,
            _ => None,
        };
        let finish = motion.map(|motion| Deed::View(ViewDeed::Finish(motion)));
        std::iter::once(Deed::Edit(Box::new(EditDeed::Release))).chain(finish).collect()
    }

    fn what(&self) -> Option<&What> {
        self.doing.as_ref().map(|doing| &doing.what)
    }

    /// Whether the views aren't those anymore in which it began.
    fn is_outdated(&self, sight: &Sight<'_>) -> bool {
        self.doing.is_some() && self.layout.as_ref().is_some_and(|layout| *layout != sight.viewing.layout)
    }

    /// A pointer is let go.
    pub fn release(&mut self, sight: &Sight<'_>, pointer: i32, held: Held) -> Vec<Deed> {
        if self.is_outdated(sight) {
            return self.cancel();
        }
        if self.pointers.remove(&pointer).is_none() {
            return Vec::new();
        }
        if matches!(self.what(), Some(What::Hold { .. })) {
            return self.let_go();
        }
        let Some(Doing { eye, start, at, what }) = self.doing.take() else { return Vec::new() };
        match what {
            What::Steer(_, Button::Right) => {
                let adding =
                    sight.viewing.adding.as_ref().filter(|_| sight.viewing.mouse.cancels_adding && !held.control);
                let dropped = adding.map(|adding| Deed::View(ViewDeed::Add(Some(Adding::new(adding.what.clone())))));
                let asks = (at[0] - start[0]).abs() + (at[1] - start[1]).abs() < ASKS;
                dropped.into_iter().chain(asks.then_some(Deed::Menu(eye, at))).collect()
            }
            What::Press(_) if sight.handle_at(start).is_some() => Vec::new(),
            What::Press(Button::Left | Button::Finger) => pick(sight, start, None, held),
            What::Band => pick(sight, start, Some(at), held),
            _ => Vec::new(),
        }
    }

    /// A pointer was pressed twice at the same place: the view turns around what is there from now on, and the handles
    /// go there too, or to the only used file that is selected.
    pub fn press_twice(&self, sight: &Sight<'_>, at: [f64; 2]) -> Vec<Deed> {
        let Some(shown) = sight.at(at) else { return Vec::new() };
        let Shown { eye, view, .. } = &shown;
        let [x, y] = inside(view.frame.area, at);
        let there = view.frame.unproject(x, y);
        let surface = sight.editor.first_surface(there, view.frame.away());
        let body = sight.editor.part().and_then(|part| shown.body_at(part, [x, y]));
        let centre = body.or(surface.map(|(_, _, at)| at)).unwrap_or(there);
        let camera = Camera { centre, ..sight.viewing.eyes[*eye].camera };
        let place = match sight.editor.selected_references().len() {
            1 => Some(EditDeed::PlaceOnSubpart),
            _ if sight.viewing.act == Act::Select => None,
            _ => surface.map(|(line, inside, at)| EditDeed::Place(line, inside, at)),
        };
        let place = place.map(|place| Deed::Edit(Box::new(place)));
        std::iter::once(Deed::View(ViewDeed::Send(*eye, camera))).chain(place).collect()
    }

    /// Lets go of everything, as when the system takes the pointer away.
    pub fn cancel(&mut self) -> Vec<Deed> {
        self.pointers.clear();
        if matches!(self.what(), Some(What::Hold { .. })) {
            return self.let_go();
        }
        self.doing = None;
        Vec::new()
    }

    /// Gives up what was begun with the views: a rectangle selects nothing, and the camera is where it was. Answers
    /// nothing if there is nothing like that.
    pub fn give_up(&mut self) -> Option<Vec<Deed>> {
        let Doing { eye, what, .. } = self.doing.take_if(|doing| !matches!(doing.what, What::Hold { .. }))?;
        self.pointers.clear();
        let camera = match what {
            What::Steer(Steering { camera, .. }, _) | What::Pinch(camera, _) => Some(camera),
            _ => None,
        };
        Some(camera.map(|camera| Deed::View(ViewDeed::Look(eye, camera))).into_iter().collect())
    }

    /// Whether something is pressed.
    pub fn is_pressed(&self) -> bool {
        !self.pointers.is_empty()
    }

    /// How far something was moved, turned or scaled, in words for people, and the place of the pointer.
    pub fn motion(&self) -> Option<(String, [f64; 2])> {
        let Some(Doing { what: What::Hold { motion: Some(motion), .. }, at, .. }) = &self.doing else { return None };
        (!motion.is_nothing()).then(|| (motion.to_string(), *at))
    }

    /// Whether something is held or drawn, so that nothing else may get in its way.
    pub const fn is_busy(&self) -> bool {
        self.doing.is_some()
    }

    /// What a press here would select, as long as the hand does nothing else.
    pub fn aims_at(&self, sight: &Sight<'_>, at: [f64; 2]) -> Option<(usize, Selection)> {
        let is_free = self.pointers.is_empty() && self.doing.is_none() && sight.editor.instant().is_none();
        let shown = sight.at(at).filter(|_| is_free && sight.handle_at(at).is_none())?;
        let zone = zone(&shown, at, None);
        let picked = if sight.viewing.adding.is_some() {
            Selection::of_points(shown.points(sight.editor, sight.viewing, zone))
        } else {
            shown.pick(sight.editor, sight.viewing, zone)?
        };
        (!picked.is_empty()).then_some((shown.eye, picked))
    }

    /// The rectangle around what will be selected.
    pub fn band(&self) -> Option<Area> {
        let Some(Doing { what: What::Band, start, at: end, .. }) = &self.doing else { return None };
        let [x, y] = [0, 1].map(|axis| start[axis].min(end[axis]));
        Some(Area { x, y, width: (start[0] - end[0]).abs(), height: (start[1] - end[1]).abs() })
    }
}

impl Doing {
    const fn new(eye: usize, start: [f64; 2], what: What) -> Self {
        Self { eye, start, at: start, what }
    }
}

/// The camera with which two points stay under two fingers.
fn pinched(camera: Camera, area: Area, start: [[f64; 2]; 2], now: [[f64; 2]; 2]) -> Camera {
    let middle = |[a, b]: [[f64; 2]; 2]| inside(area, [0, 1].map(|axis| f64::midpoint(a[axis], b[axis])));
    let distance = |[a, b]: [[f64; 2]; 2]| (a[0] - b[0]).hypot(a[1] - b[1]).max(1.0);
    let (from, to) = (middle(start), middle(now));
    let steps = steps_of(distance(now) / distance(start));
    zoomed_at(&Frame { camera, area }, steps, from).panned(to[0] - from[0], to[1] - from[1])
}

/// What comes of pressing while something is added. Files are added only once, and one line shows a length.
fn added(Pressed { adding, lines, refusal }: Pressed, is_measuring: bool) -> Vec<Deed> {
    let is_over = (is_measuring || matches!(adding.what, Addition::Subpart(_))) && !lines.is_empty();
    let add = (!lines.is_empty()).then(|| Deed::Edit(Box::new(EditDeed::Add(lines))));
    let next = Deed::View(ViewDeed::Add((!is_over).then_some(adding)));
    add.into_iter().chain([next]).chain(refusal.map(|refusal| Deed::Fail(refusal.into()))).collect()
}

/// What comes of a press or a drawn rectangle: something is added, or something is selected.
fn pick(sight: &Sight<'_>, from: [f64; 2], to: Option<[f64; 2]>, held: Held) -> Vec<Deed> {
    let adds = sight.add(from, to, held, |adding, touch| added(adding.press(touch), sight.viewing.measuring.is_some()));
    adds.unwrap_or_else(|| sight.select(from, to, held).into_iter().collect())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "a test may stop")]
mod tests {
    use ldraw::Document;
    use tools::Axes;
    use viewport::USUAL_SCALE;

    use super::*;
    use crate::Act;

    /// A square of 20 units in the plane of the screen, seen from the front in the left one of two views.
    struct Table {
        editor: Editor,
        viewing: Viewing,
        stages: Stages,
        hand: Hand,
        deeds: Vec<Deed>,
    }

    const ROOM: Area = Area { x: 0.0, y: 0.0, width: 800.0, height: 400.0 };

    impl Table {
        fn new() -> Self {
            let mut editor = Editor::new();
            let document = Document::parse("4 16 -10 -10 0 -10 10 0 10 10 0 10 -10 0");
            editor.open("a.dat", None, document);
            let mut viewing = Viewing::default();
            viewing.follow(&editor);
            for id in ["split-beside", "view-front"] {
                editor.run(&mut viewing, id).unwrap();
            }
            viewing.eyes.iter_mut().for_each(|eye| eye.camera.scale = USUAL_SCALE);
            let mut stages = Stages::default();
            stages.refresh(&editor, &viewing);
            Self { editor, viewing, stages, hand: Hand::default(), deeds: Vec::new() }
        }

        fn act(&mut self, act: impl FnOnce(&mut Hand, &Sight<'_>) -> Vec<Deed>) {
            let Self { editor, viewing, stages, hand, deeds } = self;
            let found = act(hand, &Sight { editor, viewing, stages, room: ROOM });
            for deed in found {
                deeds.push(deed.clone());
                match deed {
                    Deed::View(deed) => deed.apply(viewing),
                    Deed::Edit(deed) => deed.apply(editor, viewing).unwrap(),
                    Deed::Menu(..) | Deed::Fail(_) => {}
                }
            }
            stages.refresh(editor, viewing);
        }

        fn press(&mut self, pointer: i32, button: Button, at: [f64; 2]) {
            self.press_with(pointer, button, at, Held::default());
        }

        fn press_with(&mut self, pointer: i32, button: Button, at: [f64; 2], held: Held) {
            self.act(|hand, sight| hand.press(sight, Press { pointer, at, button, held }));
        }

        fn moved(&mut self, pointer: i32, at: [f64; 2]) {
            self.moved_with(pointer, at, Held::default());
        }

        fn moved_with(&mut self, pointer: i32, at: [f64; 2], held: Held) {
            self.act(|hand, sight| hand.moved(sight, pointer, at, held));
        }

        /// The first corner of the square.
        fn corner(&self) -> String {
            let text = self.editor.part().unwrap().document().lines().next().unwrap().text().to_owned();
            text.split(' ').skip(2).take(3).collect::<Vec<_>>().join(" ")
        }

        /// Selects the square and shows the handles for `act` in its middle.
        fn select(&mut self, act: Act) {
            self.editor.run(&mut self.viewing, "select-all").unwrap();
            self.viewing.act = act;
            self.viewing.snap.steps[1].shift = Decimal::ONE;
        }

        fn release(&mut self, pointer: i32) {
            self.act(|hand, sight| hand.release(sight, pointer, Held::default()));
        }

        fn origin(&self, eye: usize) -> [f64; 2] {
            let (_, frame) = self.viewing.frames(ROOM)[eye];
            let [x, y, _] = frame.project(mesh::Vector::ZERO).0;
            [x, y]
        }
    }

    /// proves: INT-034 RND-047 RND-049 RND-046
    #[test]
    fn the_middle_button_turns_and_the_right_one_moves_or_the_other_way_round() {
        let mut table = Table::new();
        let drag = |table: &mut Table, button| {
            table.press(1, button, [200.0, 200.0]);
            table.moved(1, [230.0, 190.0]);
            table.release(1);
        };
        drag(&mut table, Button::Right);
        assert_eq!(table.origin(0), [230.0, 190.0]);
        assert_eq!(table.origin(1), [200.0, 200.0], "the other view stays");
        let before = table.viewing.eyes[0].camera;
        drag(&mut table, Button::Middle);
        assert_ne!(table.viewing.eyes[0].camera.orientation, before.orientation);
        table.viewing.eyes[0].camera = before;
        table.viewing.mouse.swaps_buttons = true;
        drag(&mut table, Button::Middle);
        assert_eq!(table.origin(0), [260.0, 180.0]);
        table.viewing.eyes[0].is_locked = true;
        let before = table.viewing.eyes[0].camera;
        drag(&mut table, Button::Right);
        assert_eq!(table.viewing.eyes[0].camera, before, "locked");
    }

    /// proves: RND-051
    #[test]
    fn the_wheel_makes_the_view_under_the_pointer_the_current_one() {
        let mut table = Table::new();
        let before = table.viewing.eyes[1].camera.scale;
        assert_eq!(table.viewing.active, 0);
        table.act(|hand, sight| hand.roll(sight, [500.0, 100.0], 1.0));
        assert_eq!(table.viewing.active, 1);
        assert!(table.viewing.eyes[1].camera.scale > before);
        table.act(|hand, sight| hand.stretch(sight, [500.0, 100.0], 1e300));
        let most = table.viewing.eyes[1].camera;
        assert!(most.scale.is_finite());
        table.act(|hand, sight| hand.stretch(sight, [500.0, 100.0], 2.0));
        assert_eq!(table.viewing.eyes[1].camera, most, "two fingers have the same limits");
        table.press(1, Button::Left, [410.0, 10.0]);
        table.moved(1, [490.0, 90.0]);
        table.act(|hand, sight| hand.roll(sight, [500.0, 100.0], 1.0));
        assert_eq!(table.viewing.eyes[1].camera, most, "not while a rectangle is drawn");
    }

    #[test]
    fn a_lost_release_never_leaves_anything_held() {
        let mut table = Table::new();
        table.select(Act::Move);
        table.press(1, Button::Left, [250.0, 201.0]);
        table.moved(1, [270.0, 201.0]);
        assert!(table.editor.is_dragging());
        table.press(1, Button::Middle, [100.0, 100.0]);
        assert!(!table.editor.is_dragging(), "the next press lets go of it");
        table.moved(1, [130.0, 100.0]);
        assert_eq!(table.corner(), "-8 -10 0");
    }

    #[test]
    fn what_was_begun_with_a_view_can_be_given_up() {
        let mut table = Table::new();
        let give_up = |table: &mut Table| table.act(|hand, _| hand.give_up().unwrap_or_default());
        let before = table.viewing.eyes[0].camera;
        for button in [Button::Middle, Button::Right] {
            table.press(1, button, [200.0, 200.0]);
            table.moved(1, [260.0, 230.0]);
            assert_ne!(table.viewing.eyes[0].camera, before);
            give_up(&mut table);
            assert_eq!(table.viewing.eyes[0].camera, before);
            table.moved(1, [290.0, 230.0]);
            table.release(1);
            assert_eq!(table.viewing.eyes[0].camera, before, "it is over");
        }
        table.press(1, Button::Left, [10.0, 10.0]);
        table.moved(1, [390.0, 390.0]);
        assert!(table.hand.band().is_some());
        give_up(&mut table);
        table.release(1);
        assert!(table.editor.part().unwrap().selection().is_empty());
        table.select(Act::Move);
        table.press(1, Button::Left, [250.0, 201.0]);
        table.moved(1, [270.0, 201.0]);
        assert_eq!(table.hand.give_up(), None, "the editor puts back what is held");
    }

    #[test]
    fn what_is_seen_in_the_middle_stays_there_while_a_view_turns_with_the_new_controls() {
        let mut table = Table::new();
        table.viewing.mouse.is_new = true;
        // The square is 30 units behind what the camera is centred on, and only a piece of it is seen.
        table.viewing.eyes[0].camera =
            Camera { centre: Vector([3.0, 4.0, -30.0]), scale: 100.0, ..table.viewing.eyes[0].camera };
        table.press(1, Button::Middle, [100.0, 100.0]);
        table.moved(1, [180.0, 150.0]);
        let place = |table: &Table| table.viewing.frames(ROOM)[0].1.place(Vector([3.0, 4.0, 0.0]));
        assert_eq!(place(&table).map(f64::round), [200.0, 200.0]);
        table.release(1);
        // A part that is seen as a whole turns around the same point as ever.
        let camera = Camera { centre: Vector([3.0, 4.0, -30.0]), ..Camera::FRONT };
        table.viewing.eyes[0].camera = camera;
        table.press(1, Button::Middle, [100.0, 100.0]);
        table.moved(1, [180.0, 150.0]);
        assert_eq!(table.viewing.eyes[0].camera.centre, camera.centre);
    }

    /// proves: INT-039 GEB-064 GEB-065 RND-068
    #[test]
    fn a_handle_moves_along_its_axis_and_with_control_along_those_touched_before() {
        let mut table = Table::new();
        table.select(Act::Move);
        table.moved(1, [250.0, 201.0]);
        assert_eq!(table.viewing.handling.touched, Some(Handle::Move(Axes::only(0))));
        table.press(1, Button::Left, [250.0, 201.0]);
        table.moved(1, [270.0, 230.0]);
        table.moved(1, [301.0, 230.0]);
        assert_eq!(table.corner(), "-5 -10 0");
        assert_eq!(table.hand.motion().unwrap(), ("X +5".to_owned(), [301.0, 230.0]));
        table.release(1);
        table.editor.run(&mut table.viewing, "undo").unwrap();
        assert_eq!(table.corner(), "-10 -10 0", "all of it is one step");
        let control = Held { control: true, ..Held::default() };
        table.moved_with(1, [200.0, 250.0], control);
        table.press_with(1, Button::Left, [200.0, 250.0], control);
        table.moved_with(1, [220.0, 280.0], control);
        table.release(1);
        assert_eq!(table.corner(), "-8 -7 0");
    }

    /// proves: GEB-066
    #[test]
    fn shift_moves_across_the_picture_in_every_mode() {
        let mut table = Table::new();
        table.select(Act::Select);
        let shift = Held { shift: true, ..Held::default() };
        table.press_with(1, Button::Left, [100.0, 100.0], shift);
        table.moved_with(1, [130.0, 105.0], shift);
        assert_eq!(table.corner(), "-7 -10 0");
        assert!(table.editor.put_back());
        table.moved_with(1, [150.0, 105.0], shift);
        assert_eq!(table.corner(), "-10 -10 0", "Escape puts it back for good");
        assert!(!table.hand.is_busy());
    }

    #[test]
    fn a_handle_that_is_pressed_moves_with_the_first_pixel_and_nothing_happens_without_one() {
        let mut table = Table::new();
        table.select(Act::Move);
        table.viewing.snap.steps[1].shift = "0.1".parse().unwrap();
        table.press(1, Button::Left, [250.0, 201.0]);
        table.moved(1, [250.0, 202.0]);
        assert!(!table.editor.is_dragging(), "not along its axis");
        table.moved(1, [251.0, 201.0]);
        assert_eq!(table.corner(), "-9.9 -10 0");
        table.release(1);
        table.press(1, Button::Left, [250.0, 201.0]);
        table.release(1);
        table.editor.run(&mut table.viewing, "undo").unwrap();
        assert_eq!(table.corner(), "-10 -10 0", "the second press changed nothing");
    }

    /// proves: INT-047 INT-050
    #[test]
    fn an_instant_movement_follows_the_pointer_until_the_next_press() {
        let mut table = Table::new();
        table.select(Act::Move);
        table.editor.run(&mut table.viewing, "move-now").unwrap();
        table.moved(1, [30.0, 30.0]);
        table.moved(1, [50.0, 40.0]);
        assert_eq!(table.corner(), "-8 -9 0");
        table.editor.run(&mut table.viewing, "only-x").unwrap();
        table.moved(1, [60.0, 60.0]);
        assert_eq!(table.corner(), "-7 -10 0");
        table.press(1, Button::Left, [60.0, 60.0]);
        table.release(1);
        table.moved(1, [90.0, 60.0]);
        assert_eq!(table.corner(), "-7 -10 0");
        assert!(!table.editor.part().unwrap().selection().is_empty());
    }

    /// proves: GEA-050a GEA-059
    #[test]
    fn adding_goes_from_press_to_press() {
        let mut table = Table::new();
        let click = |table: &mut Table, button, at| {
            table.moved(1, at);
            table.press(1, button, at);
            table.release(1);
        };
        let begun = |table: &Table| table.viewing.adding.as_ref().map(|adding| adding.points.len());
        table.select(Act::Select);
        table.editor.run(&mut table.viewing, "add-line").unwrap();
        assert!(table.editor.part().unwrap().selection().is_empty());
        click(&mut table, Button::Left, [100.0, 100.0]);
        table.moved(1, [251.0, 251.0]);
        assert_eq!(
            table.viewing.adding.as_ref().unwrap().next.unwrap(),
            Vector([5, 5, 0].map(Decimal::from)),
            "it follows the pointer"
        );
        click(&mut table, Button::Left, [250.0, 250.0]);
        let line = table.editor.part().unwrap().document().lines().last().unwrap().text().to_owned();
        assert_eq!(line, "2 24 -10 -10 0 5 5 0");
        assert_eq!(begun(&table), Some(1), "the next line starts at the end of this one");
        click(&mut table, Button::Right, [150.0, 150.0]);
        assert_eq!(begun(&table), Some(1));
        table.viewing.mouse.cancels_adding = true;
        click(&mut table, Button::Right, [150.0, 150.0]);
        assert_eq!(begun(&table), Some(0));
        table.editor.run(&mut table.viewing, "cancel").unwrap();
        assert_eq!(begun(&table), None);
    }

    /// proves: GEA-190
    #[test]
    fn pressing_twice_turns_the_view_around_what_is_there() {
        let mut table = Table::new();
        table.act(|hand, sight| hand.press_twice(sight, [220.0, 240.0]));
        assert_eq!(table.viewing.eyes[0].camera.centre, Vector([2.0, 4.0, 0.0]));
        assert_eq!(table.origin(1), [200.0, 200.0], "the other view stays");
        assert_eq!(table.editor.pivot().offset, ldraw::Point::ZERO);
        table.viewing.act = Act::Move;
        table.act(|hand, sight| hand.press_twice(sight, [230.0, 200.0]));
        assert_eq!(table.editor.pivot().offset, Vector([5, 4, 0].map(Decimal::from)));
    }

    /// proves: RND-087
    #[test]
    fn a_short_press_of_the_right_button_asks_for_the_menu() {
        let mut table = Table::new();
        for (to, asks) in [([502.0, 102.0], true), ([502.0, 103.0], false)] {
            table.deeds.clear();
            table.press(1, Button::Right, [500.0, 100.0]);
            table.moved(1, to);
            table.release(1);
            assert_eq!(table.deeds.last() == Some(&Deed::Menu(1, to)), asks);
        }
    }

    #[test]
    fn two_fingers_move_and_scale_and_one_turns() {
        let mut table = Table::new();
        table.press(1, Button::Finger, [150.0, 200.0]);
        table.press(2, Button::Finger, [250.0, 200.0]);
        table.moved(1, [110.0, 220.0]);
        table.moved(2, [310.0, 220.0]);
        assert_eq!(table.origin(0).map(f64::round), [210.0, 220.0], "the point between the fingers stays there");
        assert!((table.viewing.eyes[0].camera.scale - 2.0 * USUAL_SCALE).abs() < 1e-9);
        table.release(1);
        table.moved(2, [100.0, 100.0]);
        assert_eq!(table.origin(0).map(f64::round), [210.0, 220.0], "a finger that is left doesn't jump");
        table.release(2);
        let before = table.viewing.eyes[0].camera;
        table.press(3, Button::Finger, [150.0, 200.0]);
        table.moved(3, [190.0, 200.0]);
        assert_ne!(table.viewing.eyes[0].camera.orientation, before.orientation);
    }

    #[test]
    fn a_finger_that_comes_later_changes_nothing() {
        let mut table = Table::new();
        table.press(1, Button::Finger, [150.0, 200.0]);
        table.press(2, Button::Finger, [250.0, 200.0]);
        table.press(3, Button::Finger, [200.0, 100.0]);
        let before = table.viewing.eyes[0].camera;
        table.moved(3, [390.0, 100.0]);
        assert_eq!(table.viewing.eyes[0].camera, before, "two fingers move the picture");
        table.act(|hand, _| hand.cancel());
        table.select(Act::Move);
        table.press(1, Button::Finger, [250.0, 200.0]);
        table.moved(1, [270.0, 200.0]);
        table.press(2, Button::Finger, [100.0, 100.0]);
        table.moved(2, [130.0, 100.0]);
        assert_eq!(table.corner(), "-8 -10 0", "one finger holds what is selected");
        table.release(2);
        table.release(1);
        assert!(!table.editor.is_dragging());
        table.editor.run(&mut table.viewing, "undo").unwrap();
        assert_eq!(table.corner(), "-10 -10 0");
    }

    #[test]
    fn what_the_hand_does_ends_with_its_view() {
        for (button, moved) in [(Button::Middle, false), (Button::Middle, true), (Button::Left, true)] {
            let mut table = Table::new();
            table.select(Act::Move);
            table.press(1, button, [650.0, 200.0]);
            if moved {
                table.moved(1, [670.0, 200.0]);
            }
            table.editor.run(&mut table.viewing, "close-view").unwrap();
            table.moved(1, [690.0, 210.0]);
            table.release(1);
            assert!(!table.hand.is_busy() && !table.editor.is_dragging());
        }
    }

    #[test]
    fn a_press_selects_and_a_cancelled_one_does_nothing() {
        let mut table = Table::new();
        table.press(1, Button::Left, [220.0, 220.0]);
        table.release(1);
        assert_eq!(table.editor.part().unwrap().selection().lines.len(), 1);
        table.press(1, Button::Left, [20.0, 20.0]);
        table.act(|hand, _| hand.cancel());
        table.release(1);
        assert_eq!(table.editor.part().unwrap().selection().lines.len(), 1);
        table.press(1, Button::Left, [20.0, 20.0]);
        table.release(1);
        assert!(table.editor.part().unwrap().selection().is_empty());
    }
}
