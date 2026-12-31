use dioxus::prelude::*;
use editor::{Command, command, commands};

use super::Modal;
use crate::app::use_app;
use crate::controls::{Icon, walk_rows};

/// What can be done with files, and with the program itself.
const ITEMS: [&[Command]; 2] = [
    commands!["new", "open", "recent", "save", "export", "review", "import"],
    commands!["theme", "settings", "keys", "help", "about"],
];

/// The menu at the top left. Arrows go through it.
#[component]
pub fn Menu() -> Element {
    let app = use_app();
    let is_review = app.review.read().is_some();
    let editor = app.editor.read();
    let settings = app.settings.read();
    // A review ends where it began.
    let now = |item: &Command| if is_review && *item == command!("review") { command!("end-review") } else { *item };
    rsx! {
        Modal { class: "popover menu", label: "Menu", role: "menu", is_fleeting: true,
            for (at , items) in ITEMS.into_iter().enumerate() {
                if at > 0 {
                    hr {}
                }
                for item in items.iter().map(now) {
                    button {
                        key: "{item.id}",
                        class: "row",
                        role: "menuitem",
                        disabled: !item.is_ready(&editor),
                        onkeydown: walk_rows,
                        onclick: move |_| app.choose_command(item),
                        Icon { name: item.id }
                        span { "{item.title}" }
                        kbd { {settings.first_keys(&item)} }
                    }
                }
            }
        }
    }
}
