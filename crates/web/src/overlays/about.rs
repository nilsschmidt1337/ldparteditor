use dioxus::prelude::*;
use editor::{Command, Mouse, Screen, commands};

use super::Dialog;
use crate::app::use_app;
use crate::controls::{Icon, Row};
use crate::device;
use crate::library::known_shelves;
use crate::overlays::Overlay;

/// Where people who make parts find help.
const ELSEWHERE: [(&str, &str); 4] = [
    ("How LDraw files are written", "https://www.ldraw.org/article/218.html"),
    ("What the parts library asks for", "https://www.ldraw.org/article/512.html"),
    ("What belongs into a header", "https://www.ldraw.org/article/398.html"),
    ("Forum of the community", "https://forums.ldraw.org/"),
];

/// A row that opens another page beside this one.
#[component]
fn Link(text: String, to: String) -> Element {
    rsx! {
        a { class: "row", href: to, target: "_blank", rel: "noreferrer",
            Icon { name: "open" }
            span { "{text}" }
        }
    }
}

/// What this program is, who made it and what it is made of.
#[component]
pub fn About() -> Element {
    let app = use_app();
    rsx! {
        Dialog { title: web_sys::window().and_then(|window| window.document()).map(|page| page.title()).unwrap_or_default(),
            div { class: "words",
                p { "Version {env!(\"CARGO_PKG_VERSION\")}. Makes and corrects parts for the LDraw library." }
                p {
                    "It is a rewrite of LDPartEditor by Nils Schmidt, which has the MIT licence. This program has the same licence: everyone may use, change and share it, if they keep the names and the licence. There is no warranty."
                }
                p {
                    "The parts library is by the LDraw community. Each file names its author and its licence, mostly CC BY 4.0. LDraw is a trademark of the Estate of James Jessiman, and LEGO one of the LEGO Group. Neither has to do with this program."
                }
                for pack in known_shelves() {
                    p { key: "{pack.folder}", class: "soft",
                        if pack.layer == ldraw::Layer::Official { "Released parts of " } else { "Unofficial parts of " }
                        "{pack.release}"
                    }
                }
            }
            for (name , title) in [("CAreadme.txt", "Licences of the parts"), ("CAlicense4.txt", "CC BY 4.0"), ("CAlicense.txt", "CC BY 2.0")] {
                Row {
                    key: "{name}",
                    icon: "text",
                    text: title,
                    onclick: move |()| app.show(Overlay::Text(title, name)),
                }
            }
            Link { text: "Licences of the libraries in this program", to: "licences.txt" }
            for (text , to) in ELSEWHERE {
                Link { key: "{to}", text, to }
            }
            Row { icon: "problem", text: "What went wrong", onclick: move |()| app.show(Overlay::Screen(Screen::Messages)) }
        }
    }
}

/// A text of the library.
#[component]
pub fn LibraryText(title: &'static str, name: &'static str) -> Element {
    let app = use_app();
    let text = use_resource(move || async move {
        let shelves = app.places().await;
        match shelves.read(&ldraw::FileKey::new(ldraw::Layer::Official, name)).await {
            Ok(text) => String::from_utf8_lossy(&text).into_owned(),
            Err(error) => error.to_string(),
        }
    });
    rsx! {
        Dialog { title, is_wide: true,
            pre { class: "words", tabindex: "0", {text.read().clone().unwrap_or_default()} }
        }
    }
}

/// What went wrong, the newest first.
#[component]
pub fn Messages() -> Element {
    let mut app = use_app();
    let failures = app.failures.read();
    rsx! {
        Dialog { title: "What went wrong",
            div { class: "words",
                if failures.is_empty() {
                    p { "Nothing until now." }
                }
                for (at , text) in failures.iter().enumerate().rev() {
                    p { key: "{at}", "{text}" }
                }
            }
            if !failures.is_empty() {
                footer {
                    button { class: "push", onclick: move |_| app.failures.write().clear(), "Forget all" }
                }
            }
        }
    }
}

/// A heading, commands, and keys with what they do.
type Cheats = (&'static str, &'static [Command], Vec<(&'static str, &'static str)>);

/// What most people need first.
fn cheats(mouse: Mouse) -> [Cheats; 4] {
    let [turn, pan] = if mouse.swaps_buttons { ["Right drag", "Middle drag"] } else { ["Middle drag", "Right drag"] };
    [
        (
            "Files",
            commands!["new", "open", "save", "save-as", "close", "next-part"],
            vec![("Ctrl K", "Find everything")],
        ),
        ("Changing", commands!["undo", "redo", "copy", "cut", "paste", "delete", "duplicate"], vec![]),
        (
            "In the view",
            &[],
            vec![
                (turn, "Turn"),
                (pan, "Move the view"),
                ("Wheel", "Nearer or farther"),
                ("Click", "Select"),
                ("Ctrl click", "Select more"),
                ("Drag", "Select what is inside"),
                ("Shift drag", "Move what is selected"),
            ],
        ),
        (
            "Selecting",
            commands!["aim-points", "aim-edges", "aim-faces", "aim-subparts", "select-all", "select-nothing"],
            vec![],
        ),
    ]
}

/// The most important keys on one page.
#[component]
pub fn Help() -> Element {
    let app = use_app();
    let settings = app.settings.read();
    let keys_of = |command: &Command| Some((settings.first_keys(command)?, command.title));
    rsx! {
        Dialog { title: "The most important keys", is_wide: true,
            div { class: "two cheats",
                for (title , commands , others) in cheats(app.viewing.read().mouse) {
                    section { key: "{title}",
                        h3 { "{title}" }
                        for (keys , what) in commands.iter().filter_map(keys_of).chain(others.into_iter().map(|(keys, what)| (keys.to_owned(), what))) {
                            div { key: "{what}", class: "row", span { "{what}" } kbd { "{keys}" } }
                        }
                    }
                }
            }
            footer {
                button { class: "push", onclick: move |_| app.show(Overlay::Screen(Screen::Keys)), "All keys" }
                button {
                    class: "push",
                    onclick: move |_| device::print(),
                    "Print or save as PDF"
                }
            }
        }
    }
}
