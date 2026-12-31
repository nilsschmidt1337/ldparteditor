use dioxus::prelude::*;
use editor::{Screen, command};

use crate::app::use_app;
use crate::controls::Row;
use crate::overlays::Overlay;
use crate::overlays::{Choose, RecentFiles};

/// So many of the last files are offered.
const FEW: usize = 5;

/// What to begin with while no part is open: the questions for the first time, a new part, and what was open before.
#[component]
pub fn Welcome() -> Element {
    let mut app = use_app();
    let settings = app.settings.read();
    let is_named = !settings.author.name.trim().is_empty();
    rsx! {
        div { class: "welcome",
            if settings.is_set_up {
                h3 { class: "title", "Begin with a part" }
            } else {
                h3 { class: "title", "Who makes the parts?" }
                p { class: "note", "It goes into the header of every new part, and nowhere else." }
                for id in ["name", "user", "licence"] {
                    Choose { key: "{id}", id }
                }
                p { class: "note", role: "status",
                    if is_named { "The settings have the folders and everything else." } else { "Your real name is missing. The parts library needs it." }
                }
                footer {
                    button {
                        class: "apply",
                        disabled: !is_named,
                        onclick: move |_| app.settings.write().is_set_up = true,
                        "Start"
                    }
                    button { class: "push", onclick: move |_| app.settings.write().is_set_up = true, "Later" }
                }
            }
            Row { icon: "new", text: "New part", onclick: move |()| app.run(command!("new")) }
            Row { icon: "open", text: "Open a file", onclick: move |()| app.run(command!("open")) }
            Row { icon: "import", text: "Settings of LDPartEditor", onclick: move |()| app.run(command!("load-settings")) }
            if settings.recent_files().next().is_some() {
                h3 { "Open again" }
            }
            RecentFiles { most: FEW }
            if !settings.recent.is_empty() {
                Row { icon: "recent", text: "All projects and files", onclick: move |()| app.show(Overlay::Screen(Screen::Recent)) }
            }
        }
    }
}
