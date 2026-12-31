use std::collections::BTreeMap;
use std::future::{Future, poll_fn};
use std::pin::Pin;
use std::task::Poll;

use viewport::{Area, Camera, Frame, Picture, Renderer, Screen, Shot, SurfaceTarget, View, between, border};

use dioxus::html::input_data::MouseButton;
use dioxus::prelude::*;
use editor::{Appearance, Display, Eye, Hand, Hint, Stage, Stages, Theme, Viewing};
use futures_channel::oneshot;
use wasm_bindgen::prelude::Closure;
use wasm_bindgen::{Clamped, JsCast, JsValue};
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement, ImageData};

use crate::app::{App, soon};
use crate::{library, page};

/// Where all views are drawn. Every copy is the same canvas.
#[derive(Clone, Copy)]
pub struct Canvas {
    pub app: App,
    /// The room for all views, in pixels of the page.
    pub room: Signal<Area>,
    /// Where the pointer is in that room, if it is there.
    pub pointer: Signal<Option<[f64; 2]>>,
    /// Which pointer was there last.
    pub pointer_id: CopyValue<i32>,
    /// What the hand does that can be seen.
    pub deed: Signal<Doing>,
    /// Which button of the mouse holds something.
    pub button: CopyValue<Option<MouseButton>>,
    /// Whether the key Control is held.
    pub holds_control: CopyValue<bool>,
    /// Where the views look from that are on a journey, as long as they are.
    pub under_way: Signal<BTreeMap<usize, Camera>>,
    /// What a press would select now, and in which view.
    pub hint: Signal<Option<(usize, Hint)>>,
    /// Goes up whenever the pictures of the parts were made again.
    made: Signal<u32>,
    /// What presses and movements of the pointer mean.
    pub hand: CopyValue<Hand>,
    inner: CopyValue<Inner>,
}

/// What the hand does that can be seen.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Doing {
    /// Whether it holds or draws something.
    pub is_busy: bool,
    /// The rectangle around what will be selected.
    pub band: Option<Area>,
    /// How far something was moved, and where the pointer is.
    pub motion: Option<(String, [f64; 2])>,
}

/// What is needed to draw.
#[derive(Default)]
struct Inner {
    graphics: Option<(Renderer, Screen)>,
    stages: Stages,
    /// Whether the scenes have to be made again.
    is_stale: bool,
    /// What was to be shown of the parts when they were made.
    made_for: Vec<Display>,
    /// Whether all files are there that the parts use.
    is_complete: bool,
    /// Whether a frame is asked for already.
    is_waiting: bool,
    /// Where each view looked from in the last picture.
    seen: Vec<Seen>,
    /// When the last picture was made, in milliseconds.
    last: f64,
    /// Small pictures that are wanted as well.
    samples: Vec<Sample>,
    /// Whether they are drawn but not on the page yet, which may need more drawing.
    is_reading: bool,
}

/// What a view showed last.
#[derive(Clone, Copy)]
struct Seen {
    camera: Camera,
    /// The last journey of its camera.
    journey: Option<u32>,
    /// Where the camera came from, and when it left in milliseconds, as long as it is under way.
    way: Option<(Camera, f64)>,
}

/// A small picture of the part that is worked on, seen like the view that was used last.
#[derive(Clone)]
pub struct Sample {
    /// Where it goes.
    pub canvas: HtmlCanvasElement,
    /// How the part looks in it.
    pub viewing: Viewing,
}

/// How often in a row the graphics chip may go away at once before the page gives up.
const MOST_LOSSES: usize = 10;
/// A chip that worked for so many milliseconds hasn't gone away at once.
const WORKED: f64 = 2_000.0;
/// How long a journey of a camera takes, in milliseconds.
const JOURNEY: f64 = 220.0;
/// How fast the picture moves while the pointer rests at a border, in pixels per millisecond.
const DRIFT: f64 = 0.2;
/// The longest time between two pictures that still counts as movement, in milliseconds.
const LONGEST_FRAME: f64 = 50.0;

const DARK: &str = "(prefers-color-scheme: dark)";

/// Which of [`Viewing::themes`] fits the page as it is now.
pub fn theme_in_use(app: App) -> usize {
    let is_dark = match app.settings.peek().appearance {
        Appearance::System => page::matches(DARK),
        Appearance::Light => false,
        Appearance::Dark | Appearance::Dracula => true,
    };
    usize::from(is_dark)
}

/// The colours for the page as it is now.
pub fn theme(app: App) -> Theme {
    app.viewing.peek().themes[theme_in_use(app)]
}

/// How many points of a drawing there are for one of the page.
pub fn density(app: App) -> f64 {
    web_sys::window().map_or(1.0, |window| window.device_pixel_ratio()) * app.settings.peek().sharpness
}

/// Gets the graphics chip ready, and again whenever it went away, for example because the machine slept.
pub fn keep_graphics(mut app: App, element: HtmlCanvasElement, take: impl Fn(Option<(Renderer, Screen)>) + 'static) {
    // The browser gives WebGL back only to pages that want it.
    page::hear_at(&element, "webglcontextlost", |event: web_sys::Event| event.prevent_default());
    // It ends with the canvas.
    spawn(async move {
        let mut losses = 0;
        while losses < MOST_LOSSES {
            let began = js_sys::Date::now();
            let mut returned = webgl_returned(&element);
            match Renderer::for_screen(SurfaceTarget::Canvas(element.clone())).await {
                Ok((renderer, screen, mut lost)) => {
                    take(Some((renderer, screen)));
                    let either = poll_fn(|context| match Pin::new(&mut lost).poll(context) {
                        Poll::Pending => Pin::new(&mut returned).poll(context),
                        ready => ready,
                    });
                    if either.await.is_err() {
                        return;
                    }
                    take(None);
                    losses = if js_sys::Date::now() - began > WORKED { 0 } else { losses + 1 };
                }
                Err(error) => {
                    app.is_blind.set(true);
                    return app.fail(format!("This browser offers no graphics chip to draw with: {error}"));
                }
            }
        }
        app.fail("The graphics chip keeps failing. Reload the page to try again.");
    });
}

/// Answers when the browser gives a canvas the WebGL context back that it took away. Only the canvas tells that; with
/// WebGPU the chip does, see [`Renderer::for_screen`].
fn webgl_returned(element: &HtmlCanvasElement) -> oneshot::Receiver<()> {
    let (tell, told) = oneshot::channel();
    let hear = Closure::once_into_js(move || {
        // Nobody may be waiting for it.
        let _ = tell.send(());
    });
    let once = web_sys::AddEventListenerOptions::new();
    once.set_once(true);
    let _ = element.add_event_listener_with_callback_and_add_event_listener_options(
        "webglcontextrestored",
        hear.unchecked_ref(),
        &once,
    );
    told
}

impl Canvas {
    /// Makes the canvas for the components below this one, and draws it whenever something changes.
    pub fn provide(app: App) -> Self {
        let canvas = use_context_provider(|| Self {
            app,
            room: Signal::new(Area::default()),
            pointer: Signal::new(None),
            pointer_id: CopyValue::default(),
            deed: Signal::new(Doing::default()),
            button: CopyValue::default(),
            holds_control: CopyValue::default(),
            under_way: Signal::default(),
            hint: Signal::new(None),
            made: Signal::new(0),
            hand: CopyValue::default(),
            inner: CopyValue::new(Inner { is_stale: true, ..Inner::default() }),
        });
        let mut hint = canvas.hint;
        use_effect(move || {
            drop(app.editor.read());
            hint.set(None);
        });
        let look = crate::app::use_viewing(|viewing| {
            let eyes = viewing.eyes.iter().map(|eye| (eye.display.clone(), eye.part));
            (viewing.main, eyes.collect::<Vec<_>>())
        });
        use_effect(move || {
            drop((app.editor.read(), look.read()));
            canvas.inner.write_unchecked().is_stale = true;
            canvas.redraw();
        });
        use_effect(move || {
            drop((app.settings.read(), app.viewing.read(), canvas.room.read(), canvas.pointer.read()));
            canvas.redraw();
        });
        use_hook(|| {
            canvas.hear_keys();
            if let Some(dark) = page::media(DARK) {
                page::hear_at(&dark, "change", move |_: web_sys::Event| canvas.redraw());
            }
        });
        canvas
    }

    /// Takes the element on the page, as soon as it is there.
    pub fn mount(&self, event: &Event<MountedData>) {
        let Some(element) = page::mounted(event) else { return };
        let canvas = *self;
        keep_graphics(self.app, element, move |graphics| {
            canvas.inner.write_unchecked().graphics = graphics;
            canvas.redraw();
        });
    }

    /// Draws soon, together with everything else that happens until then.
    pub fn redraw(&self) {
        if std::mem::replace(&mut self.inner.write_unchecked().is_waiting, true) {
            return;
        }
        let canvas = *self;
        page::next_frame(move |now| canvas.draw(now));
    }

    /// Draws these small pictures with the next picture.
    pub fn sample(&self, samples: Vec<Sample>) {
        let mut inner = self.inner.write_unchecked();
        // The last wish for a place counts.
        inner.samples.retain(|before| samples.iter().all(|sample| sample.canvas != before.canvas));
        inner.samples.extend(samples);
        // They may show what no view does.
        inner.is_stale |= inner.samples.iter().any(|sample| !inner.made_for.contains(&sample.viewing.eye().display));
        drop(inner);
        self.redraw();
    }

    /// Uses what is in the views, for example to find what is under the pointer.
    pub fn with_stages<T>(&self, then: impl FnOnce(&Stages) -> T) -> T {
        then(&self.inner.read().stages)
    }

    /// How wide, high and deep the part is that is worked on.
    pub fn size(&self) -> Option<[f64; 3]> {
        self.made.read();
        self.with_stages(|stages| stages.get(self.app.editor.peek().part()?.id())?.size())
    }

    fn draw(&self, now: f64) {
        let mut inner = self.inner.write_unchecked();
        let inner = &mut *inner;
        inner.is_waiting = false;
        let room = *self.room.peek();
        let ratio = density(self.app);
        if room.width * room.height <= 0.0 {
            return;
        }
        if std::mem::take(&mut inner.is_stale) {
            self.refresh(inner);
        }
        if inner.is_complete {
            self.fit(&inner.stages, room);
        }
        let passed = (now - std::mem::replace(&mut inner.last, now)).min(LONGEST_FRAME);
        let is_drifting = self.drift(room, passed);
        let viewing = self.app.viewing.peek();
        let theme = theme(self.app);
        inner.travel(&viewing.eyes, now);
        let (frames, mut under_way) = (viewing.frames(room), self.under_way);
        let away = frames.iter().map(|(eye, _)| (*eye, inner.seen[*eye])).filter(|(_, seen)| seen.way.is_some());
        let away: BTreeMap<_, _> = away.map(|(eye, seen)| (eye, seen.camera)).collect();
        let is_travelling = !away.is_empty();
        if *under_way.peek() != away {
            under_way.set(away);
        }
        let seen =
            |(eye, frame): (usize, Frame)| (eye, scaled(Frame { camera: inner.seen[eye].camera, ..frame }, ratio));
        let frames: Vec<_> = frames.into_iter().map(seen).collect();
        inner.stages.look_around(&viewing, &frames);
        let shown = frames.into_iter().filter_map(|(eye, frame)| inner.stages.show(&viewing, &theme, eye, frame));
        let mut shown: Vec<_> = shown.collect();
        shown.iter_mut().for_each(|shown| shown.view.look.density = ratio as f32);
        let size = [room.width * ratio, room.height * ratio].map(|size| size.round() as u32);
        let Some((renderer, screen)) = &mut inner.graphics else { return };
        let stage = viewing.eye().part.and_then(|part| inner.stages.get(part)).filter(|_| !inner.samples.is_empty());
        if let Some(stage) = stage {
            let (size, places) = sheet(&inner.samples, stage, viewing.eye().camera, &theme, ratio as f32);
            inner.samples.clear();
            let shots: Vec<_> = places.iter().map(|(_, view)| Shot { scene: stage.scene(), view }).collect();
            let picture = renderer.picture(size, &shots);
            let places: Vec<_> = places.into_iter().map(|(canvas, view)| (canvas, view.frame.area)).collect();
            inner.is_reading = true;
            let canvas = *self;
            soon(async move {
                let picture = picture.await;
                canvas.inner.write_unchecked().is_reading = false;
                let Some(picture) = picture else { return };
                if let Err(error) = cut(&picture, &places) {
                    tracing::warn!(?error, "no small pictures");
                }
            });
        }
        let shots: Vec<_> = shown.iter().map(|shown| Shot { scene: shown.stage.scene(), view: &shown.view }).collect();
        let is_shown = renderer.show(screen, size, &shots);
        if is_travelling || is_drifting || inner.is_reading || !is_shown {
            let canvas = *self;
            soon(async move { canvas.redraw() });
        }
    }

    /// Moves the picture of the view that was used last while the pointer rests at one of its borders. Answers whether
    /// it does.
    fn drift(&self, room: Area, passed: f64) -> bool {
        let mut app = self.app;
        let viewing = app.viewing.peek();
        if !viewing.mouse.scrolls_at_borders || self.deed.peek().is_busy {
            return false;
        }
        let eye = viewing.active;
        let frame = viewing.frames(room).into_iter().find_map(|(at, frame)| (at == eye).then_some(frame));
        let direction = frame
            .zip(*self.pointer.peek())
            .and_then(|(Frame { area, .. }, [x, y])| border(area, [x - area.x, y - area.y]));
        let Some(([right, down], Frame { camera, .. })) = direction.zip(frame) else { return false };
        drop(viewing);
        let camera = camera.panned(-right * DRIFT * passed, -down * DRIFT * passed);
        app.viewing.write().look(eye, camera);
        true
    }

    /// Makes the scenes again. Parts are only fitted into their views once all of their files are there.
    fn refresh(&self, inner: &mut Inner) {
        let mut viewing = self.app.viewing.peek().clone();
        viewing.eyes.extend(inner.samples.iter().map(|sample| sample.viewing.eye().clone()));
        inner.made_for = viewing.eyes.iter().map(|eye| eye.display.clone()).collect();
        let missing = inner.stages.refresh(&self.app.editor.peek(), &viewing);
        inner.is_complete = missing.is_empty();
        let mut made = self.made;
        soon(async move { made += 1 });
        library::load(self.app, missing);
    }

    /// Fits the parts into the views that need it.
    fn fit(&self, stages: &Stages, room: Area) {
        let mut app = self.app;
        let fitting = stages.fitting(&app.viewing.peek(), room, &covers());
        if !fitting.is_empty() {
            app.viewing.with_mut(|viewing| {
                fitting.into_iter().for_each(|(eye, camera, area)| viewing.fit(eye, camera, area));
            });
        }
    }
}

impl Inner {
    /// Notes where every view looks from now. A new journey of a camera takes a moment, so that one sees where it went.
    fn travel(&mut self, eyes: &[Eye], now: f64) {
        let before = std::mem::take(&mut self.seen);
        let is_new = |journey: Option<u32>| journey.is_some() && before.iter().all(|seen| seen.journey != journey);
        let next = |(at, Eye { camera, journey, .. }): (usize, &Eye)| {
            let last = before.get(at);
            let way = if is_new(*journey) && !page::matches("(prefers-reduced-motion: reduce)") {
                last.map(|last| (last.camera, now))
            } else {
                last.filter(|last| last.journey == *journey).and_then(|last| last.way)
            };
            let way = way.filter(|(_, start)| now - start < JOURNEY);
            let part = |start: f64| 1.0 - (1.0 - ((now - start) / JOURNEY).clamp(0.0, 1.0)).powi(3);
            let seen = way.map_or(*camera, |(from, start)| between(&from, camera, part(start)));
            Seen { camera: seen, journey: *journey, way }
        };
        self.seen = eyes.iter().enumerate().map(next).collect();
    }
}

/// Where something of the page lies over the views.
fn covers() -> Vec<Area> {
    let Some(views) = page::find::<web_sys::Element>(".views") else { return Vec::new() };
    let room = views.get_bounding_client_rect();
    let area = |over: web_sys::Element| {
        let over = over.get_bounding_client_rect();
        Area { x: over.x() - room.x(), y: over.y() - room.y(), width: over.width(), height: over.height() }
    };
    page::all(&views, ".dock, .view-tools, .view-name").into_iter().map(area).collect()
}

/// The same in pixels of the screen instead of those of the page.
fn scaled(Frame { camera, area }: Frame, ratio: f64) -> Frame {
    Frame {
        camera: Camera { scale: camera.scale * ratio, ..camera },
        area: Area { x: area.x * ratio, y: area.y * ratio, width: area.width * ratio, height: area.height * ratio },
    }
}

/// How many small pictures stand side by side in a [`sheet`].
const COLUMNS: u32 = 4;

/// Small pictures of the same size in one picture: its size, and what goes where.
fn sheet(
    samples: &[Sample],
    stage: &Stage,
    camera: Camera,
    theme: &Theme,
    density: f32,
) -> ([u32; 2], Vec<(HtmlCanvasElement, View)>) {
    let [wide, high] = samples.first().map_or([0; 2], |Sample { canvas, .. }| [canvas.width(), canvas.height()]);
    let place = |(at, Sample { canvas, viewing }): (u32, &Sample)| {
        let [x, y, width, height] = [at % COLUMNS * wide, at / COLUMNS * high, wide, high].map(f64::from);
        let camera = stage.fitting(camera, [width, height], &[]);
        let frame = Frame { camera, area: Area { x, y, width, height } };
        let mut view = stage.view(frame, viewing.active, viewing, theme);
        view.look.density = density;
        (canvas.clone(), view)
    };
    let rows = (samples.len() as u32).div_ceil(COLUMNS);
    ([COLUMNS * wide, rows * high], (0..).zip(samples).map(place).collect())
}

/// Cuts a sheet into the canvases of its small pictures.
fn cut(sheet: &Picture, places: &[(HtmlCanvasElement, Area)]) -> Result<(), JsValue> {
    let pixels: Vec<u8> = sheet.straight().collect();
    let image = ImageData::new_with_u8_clamped_array_and_sh(Clamped(&pixels), sheet.width, sheet.height)?;
    for (canvas, Area { x, y, width, height }) in places {
        let context = canvas.get_context("2d")?.and_then(|context| context.dyn_into::<CanvasRenderingContext2d>().ok());
        let Some(context) = context else { continue };
        let put = CanvasRenderingContext2d::put_image_data_with_dirty_x_and_dirty_y_and_dirty_width_and_dirty_height;
        put(&context, &image, -x, -y, *x, *y, *width, *height)?;
    }
    Ok(())
}
