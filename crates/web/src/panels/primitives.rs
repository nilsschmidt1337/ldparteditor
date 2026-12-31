use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;
use std::sync::Arc;

use dioxus::html::input_data::MouseButton;
use dioxus::prelude::*;
use editor::{Cell, Gallery, command};
use ldraw::{Category, Colour, FileKey, Pattern, primitive_categories, reference_name};
use mesh::Vector;
use tools::counted;
use viewport::{Area, Camera, Frame, Renderer, Screen, Shot};
use web_sys::{Element as Node, HtmlCanvasElement};

use crate::app::{App, Same, use_app};
use crate::controls::{Icon, IconButton, NothingFound, Row, SearchField, Slider};
use crate::views::{density, keep_graphics, theme};
use crate::{library, page};

/// What most parts are made of: the name behind the part of a circle, or the whole name, and how people call it.
const COMMON: [(&str, &str); 10] = [
    ("-4edge", "Circle"),
    ("-4disc", "Disc"),
    ("-4cyli", "Cylinder"),
    ("-4ndis", "Cut-out"),
    ("-4ring2", "Ring"),
    ("-4con1", "Cone"),
    ("rect", "Rectangle"),
    ("box5", "Box"),
    ("stud", "Stud"),
    ("stud2", "Open stud"),
];
/// A search shows so many forms.
const MOST: usize = 300;

/// Something with a picture.
#[derive(Clone, PartialEq)]
struct Tile {
    /// The name of the file in the picture, as in a reference.
    name: String,
    /// The word below it.
    label: String,
    title: String,
    /// Whether it is a category, and unfolded.
    unfolded: Option<bool>,
    /// The names of the category and those above it.
    path: Vec<String>,
}

/// The basic forms: the most common ones, or all of them by category.
#[component]
pub fn Primitives() -> Element {
    let app = use_app();
    let mut quarters = use_signal(|| 4_u8);
    let mut is_browsing = use_signal(|| false);
    let library = use_memo(move || Same(Arc::clone(app.editor.read().library())));
    if is_browsing() {
        return rsx! { Browser { library, onclose: move |()| is_browsing.set(false) } };
    }
    let library = library.read();
    // Not every form exists for every part of a circle.
    let tiles = COMMON.iter().filter_map(|(name, label)| {
        let name = if name.starts_with('-') { format!("{}{name}.dat", quarters()) } else { format!("{name}.dat") };
        let (ldraw::Found::Here(file, _) | ldraw::Found::NotLoaded(file)) = library.0.find(&name) else { return None };
        let title = library.0.title(&file).unwrap_or_default().to_owned();
        Some(Tile { title, name, label: (*label).to_owned(), unfolded: None, path: Vec::new() })
    });
    let tiles: Vec<_> = tiles.collect();
    let share = ["1/4", "1/2", "3/4", "Full"][usize::from(quarters() - 1)];
    rsx! {
        div { class: "stacked",
            Slider {
                label: "Part of a circle",
                value: f64::from(quarters()),
                shown: share,
                least: 1.0,
                most: 4.0,
                onchange: move |value: f64| quarters.set(value as u8),
            }
            if tiles.is_empty() {
                p { class: "note", "The forms are there as soon as the library is." }
            }
            Pictures { tiles, onfold: |_| {},
                h3 { "More" }
                Row { icon: "primitive", text: "Make your own size", onclick: move |()| app.run(command!("primitive")) }
                Row { icon: "search", text: "Search all primitives", onclick: move |()| is_browsing.set(true) }
            }
        }
    }
}

/// All forms by category, or those that a search finds.
#[component]
fn Browser(library: Memo<Same<ldraw::Library>>, onclose: EventHandler) -> Element {
    let mut app = use_app();
    let words = use_signal(String::new);
    let mut unfolded = use_signal(BTreeSet::<Vec<String>>::new);
    use_effect(move || {
        words.read();
        unfolded.write().clear();
    });
    // Titles are there from the beginning, so the categories change only when files come or go.
    let known = use_memo(move || library.read().0.files().count());
    let categories = use_memo(move || {
        known();
        Same(Arc::new(primitive_categories(&library.peek().0)))
    });
    let tiles = use_memo(move || {
        let (library, categories) = (library.peek(), categories.read());
        let words = words.read();
        match Pattern::new(&words).filter(|pattern| !pattern.is_empty()) {
            Some(pattern) => found(&library.0, &categories.0, &pattern),
            None => folded(&library.0, &categories.0, &unfolded.read()),
        }
    });
    let zoom = app.settings.read().thumbnail_zoom;
    rsx! {
        div { class: "stacked",
            div { class: "find",
                IconButton { icon: "back", label: "The most common primitives", onclick: move |()| onclose.call(()) }
                SearchField { label: "Search the primitives", hint: "Number or name", words, takes_focus: true }
                IconButton { icon: "minus", label: "Smaller pictures", disabled: zoom <= 3, onclick: move |()| app.settings.write().zoom_thumbnails(-1) }
                IconButton { icon: "plus", label: "Larger pictures", disabled: zoom >= 20, onclick: move |()| app.settings.write().zoom_thumbnails(1) }
            }
            Pictures {
                tiles: tiles(),
                is_zoomed: true,
                onfold: move |path: Vec<String>| {
                    let mut unfolded = unfolded.write();
                    if !unfolded.remove(&path) {
                        unfolded.insert(path);
                    }
                },
                if tiles.read().is_empty() {
                    NothingFound {}
                }
            }
        }
    }
}

fn tile(library: &ldraw::Library, file: &FileKey) -> Tile {
    let name = reference_name(&file.path);
    let label = name.strip_suffix(".dat").unwrap_or(&name).to_owned();
    Tile { name, label, title: library.title(file).unwrap_or_default().to_owned(), unfolded: None, path: Vec::new() }
}

/// The forms that a search finds, without categories.
fn found(library: &ldraw::Library, categories: &[Category], pattern: &Pattern) -> Vec<Tile> {
    let tiles = categories.iter().flat_map(|category| &category.files).map(|file| tile(library, file));
    tiles.filter(|tile| pattern.finds(&format!("{} - {}", tile.name, tile.title))).take(MOST).collect()
}

/// The primitive_categories, and what is in those that are unfolded.
fn folded(library: &ldraw::Library, categories: &[Category], unfolded: &BTreeSet<Vec<String>>) -> Vec<Tile> {
    let mut tiles = Vec::new();
    for category in categories {
        let above = (1..category.path.len()).map(|end| &category.path[..end]);
        let has_more = categories
            .iter()
            .any(|other| other.path.len() > category.path.len() && other.path.starts_with(&category.path));
        if !above.into_iter().all(|path| unfolded.contains(path)) || (category.files.is_empty() && !has_more) {
            continue;
        }
        let is_unfolded = unfolded.contains(&category.path);
        tiles.push(Tile {
            name: if category.picture.is_empty() {
                category.files.first().map(|file| reference_name(&file.path)).unwrap_or_default()
            } else {
                category.picture.clone()
            },
            label: category.path.last().cloned().unwrap_or_else(|| "Everything else".into()),
            title: counted(category.files.len(), "file", "files"),
            unfolded: Some(is_unfolded),
            path: category.path.clone(),
        });
        if is_unfolded {
            tiles.extend(category.files.iter().map(|file| tile(library, file)));
        }
    }
    tiles
}

/// What draws the pictures.
struct Wall {
    app: App,
    gallery: Gallery,
    canvas: Option<HtmlCanvasElement>,
    graphics: Option<(Renderer, Screen)>,
    /// The names in the pictures, by the number that the elements on the page have.
    names: Vec<String>,
    is_waiting: bool,
}

type Shared = Rc<RefCell<Wall>>;

fn redraw(wall: &Shared) {
    if std::mem::replace(&mut wall.borrow_mut().is_waiting, true) {
        return;
    }
    let wall = Rc::clone(wall);
    page::next_frame(move |_| {
        let is_shown = wall.borrow_mut().draw();
        if !is_shown {
            redraw(&wall);
        }
    });
}

impl Wall {
    /// The cells that can be seen, where the page has them.
    fn cells(&self, canvas: &HtmlCanvasElement) -> Vec<Cell> {
        let area = canvas.get_bounding_client_rect();
        let Some(wall) = canvas.parent_element() else { return Vec::new() };
        let cell = |place: Node| {
            let picture = place.get_bounding_client_rect();
            let is_seen = picture.bottom() > area.top() && picture.top() < area.bottom();
            let name = self.names.get(place.get_attribute("data-picture")?.parse::<usize>().ok()?)?.clone();
            let middle = [
                picture.left() + picture.width() / 2.0 - area.left(),
                picture.top() + picture.height() / 2.0 - area.top(),
            ];
            is_seen.then(|| Cell { name, middle, size: picture.width().min(picture.height()) })
        };
        page::all(&wall, "[data-picture]").into_iter().filter_map(cell).collect()
    }

    /// Answers whether everything there is to show is shown.
    fn draw(&mut self) -> bool {
        self.is_waiting = false;
        let Some(canvas) = self.canvas.clone() else { return true };
        let (width, height) = (f64::from(canvas.client_width()), f64::from(canvas.client_height()));
        if width * height <= 0.0 {
            return true;
        }
        let cells = self.cells(&canvas);
        let [across, up] = self.app.settings.peek().thumbnail_turn;
        let frame = |ratio: f64| Frame {
            camera: Camera { scale: ratio, centre: Vector::ZERO, ..Camera::turned(across, up) },
            area: Area { width: width * ratio, height: height * ratio, ..Area::default() },
        };
        let main: Colour = self.app.viewing.peek().main;
        let missing = self.gallery.refresh(&cells, &frame(1.0), &self.app.editor.peek(), main);
        library::load(self.app, missing);
        let ratio = density(self.app);
        let Some((renderer, screen)) = &mut self.graphics else { return true };
        let size = [width * ratio, height * ratio].map(|size| size.round() as u32);
        let mut view = self.gallery.view(frame(ratio), &theme(self.app));
        view.look.density = ratio as f32;
        renderer.show(screen, size, &[Shot { scene: self.gallery.scene(), view: &view }])
    }
}

/// Pictures side by side. All of them are drawn into one canvas behind the page's own elements.
#[component]
fn Pictures(
    tiles: Vec<Tile>,
    #[props(default)] is_zoomed: bool,
    onfold: EventHandler<Vec<String>>,
    children: Element,
) -> Element {
    let mut app = use_app();
    let mut marked = use_signal(|| None::<String>);
    let mut pointed = use_signal(|| None::<String>);
    let mut turned_from = use_signal(|| None::<(f64, f64)>);
    let distance = use_memo(move || app.settings.read().thumbnail_distance());
    let shown = use_memo(move || {
        let editor = app.editor.read();
        (Same(Arc::clone(editor.library())), Same(Arc::clone(editor.palette())), app.viewing.read().main)
    });
    let wall = use_hook(|| {
        let (canvas, graphics, names) = (None, None, Vec::new());
        Rc::new(RefCell::new(Wall { app, gallery: Gallery::default(), canvas, graphics, names, is_waiting: false }))
    });
    // Other tiles have other places, which the page knows by the next frame.
    wall.borrow_mut().names = tiles.iter().map(|tile| tile.name.clone()).collect();
    redraw(&wall);
    let again = use_callback({
        let wall = Rc::clone(&wall);
        move |()| redraw(&wall)
    });
    use_effect(move || {
        drop((shown.read(), app.settings.read()));
        again(());
    });
    let mount = move |event: Event<MountedData>| {
        let Some(canvas) = page::mounted::<HtmlCanvasElement>(&event) else { return };
        wall.borrow_mut().canvas = Some(canvas.clone());
        let wall = Rc::clone(&wall);
        keep_graphics(app, canvas, move |graphics| {
            wall.borrow_mut().graphics = graphics;
            redraw(&wall);
        });
    };
    let mut press = move |name: &str| {
        // The second press on the same form puts it into the part, with the pointer as well as with Enter.
        if marked.peek().as_deref() == Some(name) { put(app, name) } else { marked.set(Some(name.to_owned())) }
    };
    let turn = move |event: PointerEvent| {
        let Some((x, y)) = turned_from() else { return };
        let point = event.client_coordinates();
        turned_from.set(Some((point.x, point.y)));
        app.settings.write().turn_thumbnails(point.x - x, point.y - y);
    };
    // A finger rolls the list instead.
    let can_drag = use_hook(|| page::matches("(any-pointer: fine)"));
    let named = pointed.read().clone().or_else(|| marked.read().clone());
    let named = named.and_then(|name| tiles.iter().find(|tile| tile.name == name));
    let is_file = named.is_some_and(|tile| tile.unfolded.is_none());
    let note = named.map_or_else(
        || if can_drag { "Drag one into the view" } else { "Press one, then Add" }.to_owned(),
        |tile| format!("{} - {}", if is_file { &tile.name } else { &tile.label }, tile.title),
    );
    let can_put = marked.read().is_some() && app.editor.read().part().is_some();
    rsx! {
        div {
            class: "pictures",
            // Or the browser scrolls with this button. Without its `pointerdown` there would be no `mouseup` either, where
            // the page stops the browser from pasting.
            onmousedown: move |event| {
                if event.trigger_button() == Some(MouseButton::Auxiliary) {
                    event.prevent_default();
                }
            },
            onpointerdown: move |event| {
                if event.trigger_button() == Some(MouseButton::Auxiliary) {
                    let point = event.client_coordinates();
                    turned_from.set(Some((point.x, point.y)));
                }
            },
            onpointermove: turn,
            onpointerup: move |_| turned_from.set(None),
            onpointerleave: move |_| turned_from.set(None),
            // The arrows with Shift turn the pictures, 15 degrees at a time.
            onkeydown: move |event| {
                let step = distance() / 12.0;
                let (right, down) = match event.key() {
                    Key::ArrowLeft => (-step, 0.0),
                    Key::ArrowRight => (step, 0.0),
                    Key::ArrowUp => (0.0, -step),
                    Key::ArrowDown => (0.0, step),
                    _ => return,
                };
                if event.modifiers().shift() {
                    event.prevent_default();
                    app.settings.write().turn_thumbnails(right, down);
                }
            },
            onwheel: move |event| {
                let held = event.modifiers();
                if is_zoomed && (held.ctrl() || held.meta()) {
                    event.prevent_default();
                    app.settings.write().zoom_thumbnails(if page::rolled(&event) > 0.0 { 1 } else { -1 });
                }
            },
            onresize: move |_| again(()),
            canvas { aria_hidden: "true", onmounted: mount }
            div { class: "scroll", onscroll: move |_| again(()),
                div {
                    class: "thumbnails",
                    style: if is_zoomed { format!("--cell: {:.0}px", distance() * 20.0 / 22.0) },
                    for (at , tile) in tiles.iter().cloned().enumerate() {
                        button {
                            key: "{tile.path:?}{tile.name}",
                            class: if tile.unfolded.is_none() && *marked.read() == Some(tile.name.clone()) { "on" },
                            title: "{tile.name}: {tile.title}",
                            aria_label: "{tile.label}",
                            aria_expanded: tile.unfolded,
                            onpointerdown: {
                                let tile = tile.clone();
                                move |event| if tile.unfolded.is_none() { app.pick_up(tile.name.clone(), &event) }
                            },
                            onpointerenter: { let name = tile.name.clone(); move |_| pointed.set(Some(name.clone())) },
                            onpointerleave: move |_| pointed.set(None),
                            onclick: {
                                let tile = tile.clone();
                                move |_| if tile.unfolded.is_some() { onfold.call(tile.path.clone()) } else { press(&tile.name) }
                            },
                            i { "data-picture": "{at}" }
                            if let Some(unfolded) = tile.unfolded {
                                Icon { name: if unfolded { "minus" } else { "plus" } }
                            }
                            span { "{tile.label}" }
                        }
                    }
                }
                {children}
            }
        }
        div { class: "below",
            Axes {}
            p { class: "note", role: "status", translate: is_file.then_some("no"), "{note}" }
            if can_put {
                button {
                    class: "push",
                    onclick: move |_| if let Some(name) = marked.peek().clone() { put(app, &name) },
                    "Add"
                }
            }
        }
    }
}

/// Which way the axes point in the pictures.
#[component]
fn Axes() -> Element {
    let [across, up] = use_app().settings.read().thumbnail_turn;
    let frame = Frame { camera: Camera::turned(across, up), area: Area::default() };
    rsx! {
        svg { class: "axes", view_box: "-1 -1 2 2", "aria-hidden": "true",
            for (name , [x , y , _]) in ["x", "y", "z"].into_iter().zip(Vector::AXES.map(|axis| frame.project(axis).0)) {
                line { class: "axis {name}", x2: "{x:.3}", y2: "{y:.3}" }
            }
        }
    }
}

/// Puts a form into the middle of the part.
fn put(mut app: App, name: &str) {
    if app.change(|editor| editor.carry(name, Vector::ZERO)).is_some() {
        app.editor.write().put_down(true);
    }
}
