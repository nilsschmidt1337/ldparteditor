use dioxus::prelude::*;
use editor::{Command, command};

use super::canvas::Canvas;
use super::menus::arrangement;
use crate::app::{use_app, use_viewing};
use crate::controls::Icon;
use crate::popover::{Menu, MenuButton};

/// A button that lets the hand do what a command chooses. It isn't chosen as long as something is added.
#[component]
fn Choice(command: Command, icon: &'static str, onpress: EventHandler<(Modifiers, bool)>) -> Element {
    let on = use_viewing(move |viewing| viewing.adding.is_none() && command.is_on(viewing) == Some(true))();
    rsx! {
        button {
            class: if on { "on" },
            title: command.title,
            aria_label: command.title,
            aria_pressed: on,
            onclick: move |event| onpress.call((event.modifiers(), on)),
            Icon { name: icon }
        }
    }
}

/// The tools for the hand.
#[component]
pub fn Dock() -> Element {
    let app = use_app();
    let (is_adding, shift) = use_viewing(|viewing| (viewing.adding.is_some(), viewing.snap.steps().shift))();
    let aims = [
        (command!("aim-points"), "point"),
        (command!("aim-edges"), "line"),
        (command!("aim-faces"), "face"),
        (command!("aim-subparts"), "subpart"),
    ];
    let acts = [(command!("act-move"), "move"), (command!("act-rotate"), "rotate"), (command!("act-scale"), "scale")];
    rsx! {
        div { class: "dock", role: "toolbar", aria_label: "Tools for the hand",
            for (command, icon) in aims {
                Choice {
                    key: "{icon}",
                    command,
                    icon,
                    onpress: move |(keys, _): (Modifiers, _)| {
                        app.run(command);
                        if keys.alt() {
                            let keeps = keys.ctrl() || keys.meta();
                            app.run_at_once(command!("deselect-kind"), &[("keeps_subparts".to_owned(), keeps.to_string())].into());
                        }
                    },
                }
            }
            MenuButton { menu: Menu::Select, icon: "more" }
            i { class: "separator" }
            for (command, icon) in acts {
                // A second press leaves only the selecting.
                Choice { key: "{icon}", command, icon, onpress: move |(_, is_on)| app.run(if is_on { command!("act-select") } else { command }) }
            }
            MenuButton { menu: Menu::Handles, icon: "more" }
            i { class: "separator" }
            MenuButton { menu: Menu::Add, icon: "plus", text: "Add", optional: true, on: is_adding }
            MenuButton { menu: Menu::Snap, icon: "snap", text: "{shift}" }
        }
    }
}

/// How the page is arranged and what the views show.
#[component]
pub fn ViewTools() -> Element {
    let icon = use_viewing(|viewing| {
        let alike = match viewing.eyes.len() {
            1 => "view-1",
            2 => "view-2",
            _ => "view-4",
        };
        arrangement(viewing).unwrap_or(alike)
    });
    // They stand below a ruler as well as the names do.
    let canvas = use_context::<Canvas>();
    let top = use_viewing(move |viewing| {
        let room = *canvas.room.read();
        let corner = viewing.frame_at(room, [room.width - 1.0, 0.0]);
        corner.map_or(0.0, |(eye, _)| viewing.eyes[eye].display.border())
    });
    rsx! {
        div { class: "view-tools", style: "margin-top: {top}px",
            MenuButton { menu: Menu::Layout, icon: icon(), text: "Layout", optional: true }
            MenuButton { menu: Menu::Display, icon: "eye", text: "Display", optional: true }
        }
    }
}
