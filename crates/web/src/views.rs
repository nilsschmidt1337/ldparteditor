//! The part in 3D: one canvas for all views, and what lies over it.

mod canvas;
mod dock;
mod menus;
mod over;
mod pointer;
mod status;
mod tones;

use dioxus::prelude::*;
use editor::Viewing;
use viewport::{Area, Direction, Layout, Viewpoint};

use crate::app::{use_app, use_viewing};
use crate::controls::Splitter;
use crate::panels::Preview;
use crate::popover::{Menu, Popover};
pub use canvas::{Canvas, density, keep_graphics, theme, theme_in_use};
use dock::{Dock, ViewTools};
pub use menus::{
    AddMenu, Commands, DisplayMenu, HandlesMenu, LayoutMenu, LengthFields, SelectMenu, SnapMenu, UnitsMenu, ViewMenu,
};
use over::Over;
use pointer::Scene;
use status::Status;
pub use tones::{TonesMenu, text_style};

/// The part from one or several sides, and what else lies over it. `is_empty` if there is no part.
#[component]
pub fn Views(is_empty: bool, children: Element) -> Element {
    let app = use_app();
    let themes = use_viewing(|viewing| viewing.themes);
    rsx! {
        section { class: "views", style: tones::style(&themes.read()),
            Scene {}
            if !is_empty {
                Over {}
                Frames {}
                ViewTools {}
                Status {}
                Preview {}
                Dock {}
                if *app.is_blind.read() {
                    p { class: "welcome",
                        "Parts can't be shown, because this browser offers no graphics chip to draw with. Their text and files can be used as always."
                    }
                }
            }
            {children}
        }
    }
}

/// Puts something in this place of the room for all views.
fn style(Area { x, y, width, height }: Area) -> String {
    format!("left: {x}px; top: {y}px; width: {width}px; height: {height}px")
}

/// What the name of a view says.
fn title(viewing: &Viewing, eye: usize) -> &'static str {
    Viewpoint::of(&viewing.eyes[eye].camera).map_or("Free", Viewpoint::name)
}

/// How wide a view has to be to have a name, in pixels.
const LEAST: f64 = 40.0;

/// The names of the views and the lines between them.
#[component]
fn Frames() -> Element {
    let mut app = use_app();
    let canvas = use_context::<Canvas>();
    let room = *canvas.room.read();
    let layout = use_viewing(|viewing| viewing.layout.clone());
    let titles = use_viewing(|viewing| {
        let named = (0..viewing.eyes.len()).map(|eye| (title(viewing, eye), viewing.eyes[eye].display.border()));
        (named.collect::<Vec<_>>(), viewing.active)
    });
    let (titles, active) = titles();
    let layout = layout.read();
    // While a layout changes, one of both may still be from before.
    let mut areas = layout.areas(room);
    areas.sort_unstable_by_key(|(eye, _)| *eye);
    // Where not even one letter has room, a name would only lie over the next one.
    let areas = areas.into_iter().filter(|(_, area)| area.width > LEAST);
    let areas = areas.filter_map(|(eye, area)| Some((eye, area, *titles.get(eye)?)));
    rsx! {
        for (eye, area, (title, border)) in areas {
            button {
                key: "{eye}",
                class: if eye == active && *layout != Layout::One(eye) { "view-name on" } else { "view-name" },
                style: "left: {area.x + border}px; top: {area.y + border}px; max-width: calc({area.width - border}px - 0.875rem)",
                aria_haspopup: "dialog",
                onclick: move |event| {
                    app.show_menu(Popover::beside(Menu::View(eye), &event));
                },
                "{title}"
            }
        }
        for divider in layout.dividers(room) {
            {
                let upright = divider.direction == Direction::Across;
                let whole = if upright { divider.room.width } else { divider.room.height };
                rsx! {
                    i { key: "{divider.split}", class: "view-divider", style: style(divider.strip(1.0)) }
                    Splitter {
                        label: if upright { "Width of the left view" } else { "Height of the upper view" },
                        upright,
                        style: style(divider.strip(16.0)),
                        value: whole * divider.share,
                        onchange: move |size: f64| {
                            app.viewing.with_mut(|viewing| viewing.layout.share(divider.split, size / whole.max(1.0)));
                        },
                    }
                }
            }
        }
    }
}
