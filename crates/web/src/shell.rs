use dioxus::html::input_data::MouseButton;
use dioxus::prelude::*;
use dioxus::web::WebEventExt;
use editor::{Home, NarrowPlace, Part, PartId, Places, TextSide, command};
use ldraw::{Document, Layer};

use crate::app::{App, Shelf, soon, use_app, use_viewing};
use crate::controls::{Icon, IconButton, Splitter, Tabs};
use crate::overlays::Overlay;
use crate::overlays::{Notice, Over};
use crate::panels::{Colours, Parts, Primitives, SelectionPanel, Tools};
use crate::text::TextPlace;
use crate::views::{Canvas, Views};
use crate::welcome::Welcome;
use crate::{device, focus, keyboard, page, safety, settings, window, work};

/// How wide a side can be, in pixels.
const SIDES: [f64; 2] = [180.0, 420.0];
/// How wide and how high the views stay beside the text, in `rem`: enough for their name and their tools.
const LEAST: [f64; 2] = [12.0, 7.5];
/// Where only one side is open at first: there is room for both only without the views, but for more than a single place.
const NARROW: &str = "(40em < width <= 62.5em) and (height > 30em)";

/// The whole page.
#[component]
pub fn Shell() -> Element {
    let app = App::provide();
    // It hears keys first: Escape gives up what the pointer does before anything else.
    Canvas::provide(app);
    use_hook(|| {
        soon(app.start());
        keyboard::listen(app);
        focus::keep();
        close_left_side(app);
    });
    safety::use_safety(app);
    use_live_subfiles(app);
    window::use_link(app);
    work::use_worker(app);
    settings::use_kept(app);
    use_followed_parts(app);
    let places = use_viewing(|viewing| viewing.places)();
    let is_empty = use_memo(move || app.editor.read().part().is_none());
    let is_beside = places.text && places.views && places.text_side != TextSide::Below;
    let mut carried = app.carried;
    let class = [
        ("app", true),
        ("carrying", carried.read().is_some()),
        ("no-left", !places.left),
        ("no-right", !places.right),
        ("no-text", !places.text),
        ("no-views", !places.views),
        ("text-beside", is_beside),
        ("text-first", is_beside && places.text_side == TextSide::Left),
        ("shows-views", places.narrow == NarrowPlace::Views),
        ("shows-left", places.narrow == NarrowPlace::Library),
        ("shows-text", places.narrow == NarrowPlace::Text),
        ("empty", is_empty()),
    ];
    let class = class.iter().filter(|(_, on)| *on).map(|(name, _)| *name).collect::<Vec<_>>().join(" ");
    // The usual widths depend on the width of the page.
    let usual = Places::default();
    let width =
        |name: &str, now: f64, usual: f64| if now == usual { String::new() } else { format!("{name}: {now}px;") };
    let left = width("--l", places.left_width, usual.left_width);
    let right = width("--r", places.right_width, usual.right_width);
    let drop_files = move |event: DragEvent| {
        event.prevent_default();
        let Some(event) = event.try_as_web_event() else { return };
        soon(async move {
            if let Some(files) = app.report(device::dropped(&event).await) {
                app.open_given(&files).await;
            }
        });
    };
    rsx! {
        div {
            style: "{left}{right}",
            onpointerdown: move |event| close_popover(app, &event),
            class,
            ondragover: |event| event.prevent_default(),
            ondrop: drop_files,
            // A view has taken it by now.
            onpointerup: move |_| if carried.peek().is_some() { carried.set(None) },
            onpointercancel: move |_| if carried.peek().is_some() { carried.set(None) },
            Top {}
            aside { class: "side left", LeftSide {} }
            Work { places, is_empty: is_empty() }
            aside { class: "side right", RightSide {} }
            SideDividers { places }
            Narrow { place: places.narrow }
            Over {}
        }
    }
}

/// Lets the views show the part that is worked on, whenever another one is.
fn use_followed_parts(mut app: App) {
    let open = use_memo(move || {
        let editor = app.editor.read();
        (editor.current(), editor.parts().iter().map(Part::id).collect::<Vec<_>>())
    });
    use_effect(move || {
        drop(open.read());
        app.viewing.write().follow(&app.editor.peek());
    });
}

fn close_left_side(mut app: App) {
    if page::matches(NARROW) {
        app.viewing.write().places.left = false;
    }
}

/// Closes the open menu when something else is pressed. Its own button closes it itself.
fn close_popover(app: App, event: &PointerEvent) {
    let has_menu = app.overlays.peek().menu().is_some();
    if has_menu && page::around(page::target(event), ".popover, [aria-haspopup]").is_none() {
        app.dismiss();
    }
}

/// The views and the text, with a line between them.
#[component]
fn Work(places: Places, is_empty: bool) -> Element {
    let mut app = use_app();
    let mut room = use_signal(|| [0.0, 0.0]);
    let is_beside = places.text_side != TextSide::Below;
    let size = room()[usize::from(!is_beside)];
    let share = places.text_share;
    let style = match places.text_side {
        TextSide::Below => "left: 0; right: 0; bottom: calc(var(--t) - 8px)",
        TextSide::Left => "top: 0; bottom: 0; left: calc(var(--t) - 8px)",
        TextSide::Right => "top: 0; bottom: 0; right: calc(var(--t) - 8px)",
    };
    rsx! {
        main {
            class: "work",
            style: "--share: {share * 100.0}%; --least: {LEAST[usize::from(!is_beside)]}rem",
            onresize: move |event| {
                if let Ok(size) = event.get_content_box_size() {
                    room.set([size.width, size.height]);
                }
            },
            if places.views {
                Views { is_empty,
                    if is_empty {
                        Welcome {}
                    }
                    Notice {}
                }
            } else {
                section { class: "views-closed",
                    if is_empty {
                        Welcome {}
                    } else {
                        button { class: "apply", onclick: move |_| app.run(command!("open-views")), "Show the part" }
                    }
                    Notice {}
                }
            }
            TextPlace {}
            if places.text && places.views {
                Splitter {
                    label: "Size of the text",
                    upright: is_beside,
                    style,
                    value: size * share,
                    reversed: places.text_side != TextSide::Left,
                    onchange: move |pixels: f64| {
                        let [least, most] = Places::SHARES;
                        // The views keep some room, see `--t`.
                        let most = most.min(1.0 - page::rem() * LEAST[usize::from(!is_beside)] / size.max(1.0)).max(least);
                        let share = (pixels / size.max(1.0)).clamp(least, most);
                        app.viewing.write().places.text_share = share;
                    },
                }
            }
        }
    }
}

/// The place for the width of a side.
type Width = fn(&mut Places) -> &mut f64;

/// The lines beside the views that change how wide the sides are.
#[component]
fn SideDividers(places: Places) -> Element {
    let mut app = use_app();
    let [least, most] = SIDES;
    let sides: [(_, _, _, Width); 2] = [
        ("left", places.left, "left: calc(var(--l) - 4px)", |places| &mut places.left_width),
        ("right", places.right, "right: calc(var(--r) - 4px)", |places| &mut places.right_width),
    ];
    rsx! {
        for (side, _, place, width) in sides.into_iter().filter(|(_, is_open, ..)| *is_open) {
            Splitter {
                key: "{side}",
                label: "Width of the {side} side",
                upright: true,
                style: "top: 44px; bottom: 8px; {place}",
                value: *width(&mut { places }),
                reversed: side == "right",
                onchange: move |pixels: f64| *width(&mut app.viewing.write().places) = pixels.clamp(least, most),
            }
        }
    }
}

/// Chooses the place below the views where there is only room for one.
#[component]
fn Narrow(place: NarrowPlace) -> Element {
    let mut app = use_app();
    let places = [
        (NarrowPlace::Views, "eye", "Part"),
        (NarrowPlace::Library, "subpart", "Library"),
        (NarrowPlace::Change, "face", "Change"),
        (NarrowPlace::Text, "text", "Text"),
    ];
    rsx! {
        nav { class: "places",
            for (this, icon, name) in places {
                button {
                    class: if this == place { "on" },
                    aria_pressed: this == place,
                    onclick: move |_| app.viewing.write().places.narrow = this,
                    Icon { name: icon }
                    "{name}"
                }
            }
        }
    }
}

/// Puts changed blocks of subfiles into their files at once, if the user wants that.
fn use_live_subfiles(mut app: App) {
    let mut last = use_hook(|| CopyValue::new(None::<Document>));
    use_effect(move || {
        let Some(now) = app.editor.read().part().map(|part| part.document().clone()) else { return };
        let is_new = !last.peek().as_ref().is_some_and(|last| last.is_same(&now));
        if is_new && !app.is_second && app.settings.read().compiles_subfiles {
            last.set(Some(now));
            // Lines that are only half there now are complete the next time.
            let _ = app.editor.write().update_subfiles(false);
        }
    });
}

#[component]
fn Top() -> Element {
    let app = use_app();
    let editor = app.editor.read();
    let is_review = app.review.read().is_some();
    rsx! {
        header { class: "top",
            IconButton { icon: "menu", label: "Menu", onclick: move |()| app.show(Overlay::Menu) }
            span { class: "optional",
                IconButton { icon: "panel-left", label: "Left side", onclick: move |()| app.run(command!("left-side")) }
            }
            OpenParts {}
            if is_review {
                button { class: "push", onclick: move |_| app.run(command!("end-review")), "End the review" }
            }
            button { class: "search-button", onclick: move |_| app.show(Overlay::Search),
                Icon { name: "search" }
                span { "Search" }
                kbd { "Ctrl K" }
            }
            for (command, keys) in [(command!("undo"), "Ctrl+Z"), (command!("redo"), "Ctrl+Y")] {
                IconButton { icon: command.id, label: command.title, keys, disabled: !command.is_ready(&editor), onclick: move |()| app.run(command) }
            }
            span { class: "optional",
                IconButton { icon: "panel-right", label: "Right side", onclick: move |()| app.run(command!("right-side")) }
            }
        }
    }
}

/// Where a part is, for people.
fn whole_path(app: App, home: &Home) -> String {
    match home.layer {
        Layer::Beside => home.path.clone(),
        Layer::Project => format!("{}/{}", app.editor.read().project, home.path),
        Layer::Unofficial => format!("Unofficial parts/{}", home.path),
        Layer::Official => format!("Official parts/{}", home.path),
    }
}

fn position(app: App, id: PartId) -> Option<usize> {
    app.editor.peek().parts().iter().position(|part| part.id() == id)
}

/// Whether the pointer is in the right half of the tab it is over.
fn is_past_middle(event: &PointerEvent) -> Option<bool> {
    let place = page::around(page::target(event), ".open-part")?.get_bounding_client_rect();
    Some(event.client_coordinates().x > place.left() + place.width() / 2.0)
}

/// Lets a wheel that only turns up and down roll the open parts along, because they lie side by side.
fn roll(event: &WheelEvent) {
    if let Some(strip) = page::around(page::target(event), ".open-parts") {
        strip.scroll_by_with_x_and_y(page::rolled(event), 0.0);
    }
}

/// The open parts. Dragging changes their order.
#[component]
fn OpenParts() -> Element {
    let mut app = use_app();
    let mut dragged = use_signal(|| None::<PartId>);
    let editor = app.editor.read();
    let shown = editor.current();
    // The shown one is always in sight, also when it gets another name or place.
    use_effect(move || {
        let editor = app.editor.read();
        if editor.current().is_some() {
            page::show(".open-part.on");
        }
    });
    rsx! {
        div {
            class: "open-parts",
            role: "tablist",
            aria_label: "Open parts",
            onwheel: move |event| roll(&event),
            for (at , part) in editor.parts().iter().enumerate() {
                {
                    let id = part.id();
                    rsx! {
                        div {
                            key: "{id:?}",
                            class: if Some(id) == shown { "open-part on" } else { "open-part" },
                            title: whole_path(app, part.home()),
                            onpointerdown: move |event| {
                                if event.trigger_button() == Some(MouseButton::Primary) && !app.is_second {
                                    page::release(&event);
                                    dragged.set(Some(id));
                                }
                            },
                            onpointermove: move |event| {
                                let is_held = event.held_buttons().contains(MouseButton::Primary);
                                let Some(moved) = dragged().filter(|dragged| is_held && *dragged != id) else { return };
                                let is_left = position(app, moved).is_some_and(|from| from < at);
                                // Before its middle, the two would change places again and again.
                                if is_past_middle(&event) == Some(is_left) {
                                    app.editor.write().move_part(moved, at);
                                }
                            },
                            onpointerup: move |_| dragged.set(None),
                            onauxclick: move |event| {
                                if event.trigger_button() == Some(MouseButton::Auxiliary) {
                                    soon(app.close(id));
                                }
                            },
                            button {
                                role: "tab",
                                translate: "no",
                                aria_selected: Some(id) == shown,
                                onclick: move |_| app.editor.write().show(id),
                                span { "{part.home().label()}" }
                            }
                            if part.is_unsaved() {
                                i { class: "stud", title: "Not saved yet" }
                            }
                            IconButton { icon: "close", label: "Close {part.name()}", onclick: move |()| soon(app.close(id)) }
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn LeftSide() -> Element {
    let mut app = use_app();
    const SHELVES: [(Shelf, &str); 3] =
        [(Shelf::Parts, "Parts"), (Shelf::Primitives, "Primitives"), (Shelf::Colours, "Colours")];
    let shown = *app.shelf.read();
    rsx! {
        Tabs {
            label: "Take from",
            names: SHELVES.map(|(_, name)| name.to_owned()).to_vec(),
            chosen: SHELVES.iter().position(|(shelf, _)| *shelf == shown).unwrap_or_default(),
            onchoose: move |at: usize| app.shelf.set(SHELVES[at].0),
        }
        div { class: "panel", role: "group", aria_label: SHELVES.iter().find(|(shelf, _)| *shelf == shown).map(|(_, name)| *name),
            match shown {
                Shelf::Parts => rsx! { Parts {} },
                Shelf::Primitives => rsx! { Primitives {} },
                Shelf::Colours => rsx! { Colours {} },
            }
        }
    }
}

#[component]
fn RightSide() -> Element {
    let mut app = use_app();
    let tools = use_viewing(|viewing| viewing.places.tools)();
    let choose = move |at| {
        app.viewing.write().places.tools = at == 1;
        if at == 0 {
            app.editor.write().drop_tool();
        }
    };
    rsx! {
        Tabs { label: "Change", names: vec!["Selection".into(), "Tools".into()], chosen: usize::from(tools), onchoose: choose }
        div { class: "panel", role: "group", aria_label: if tools { "Tools" } else { "Selection" },
            if tools {
                Tools {}
            } else {
                SelectionPanel {}
            }
        }
    }
}
