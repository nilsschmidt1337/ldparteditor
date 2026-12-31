use dioxus::prelude::*;
use dioxus::web::WebEventExt;
use editor::{Command, commands};

use super::Dialog;
use crate::app::use_app;
use crate::controls::{IconButton, NothingFound, SearchField};
use crate::keyboard::keys_of;

/// All commands with their keys. Press a command and then its new keys.
#[component]
pub fn Keys() -> Element {
    let mut app = use_app();
    let words = use_signal(String::new);
    let mut waiting = use_signal(|| None::<&'static str>);
    let wanted = words.read().to_lowercase();
    let settings = app.settings.read();
    let is_wanted = |command: &Command| {
        let names = [command.title].into_iter().chain(command.formerly.iter().copied());
        let text = names.chain(settings.keys(command)).collect::<Vec<_>>().join(" ").to_lowercase();
        wanted.split_whitespace().all(|word| text.contains(word))
    };
    let found: Vec<Command> = commands().filter(is_wanted).collect();
    let mut press = move |event: KeyboardEvent, command: Command| {
        if waiting() != Some(command.id) {
            return;
        }
        event.prevent_default();
        event.stop_propagation();
        let Some(event) = event.try_as_web_event() else { return };
        if ["Control", "Shift", "Alt", "Meta"].contains(&event.key().as_str()) {
            return;
        }
        waiting.set(None);
        if event.key() == "Escape" {
            return;
        }
        let keys = keys_of(&event, |_| false);
        let result = app.settings.write().set_keys(&command, vec![keys]);
        if let Err(taken) = result {
            app.say(taken.to_string());
        }
    };
    rsx! {
        Dialog { title: "Keys", is_wide: true,
            SearchField { hint: "What it does, or its keys", words }
            div { class: "list",
                if found.is_empty() {
                    NothingFound {}
                }
                for command in found {
                    div { key: "{command.id}", class: "key-row",
                        button {
                            class: if waiting() == Some(command.id) { "row on" } else { "row" },
                            title: command.formerly.join(", "),
                            onclick: move |_| waiting.set(Some(command.id)),
                            onkeydown: move |event| press(event, command),
                            onblur: move |_| waiting.set(None),
                            span { "{command.title}" }
                            kbd {
                                if waiting() == Some(command.id) {
                                    "Press the new keys"
                                } else {
                                    {settings.keys(&command).join(", ")}
                                }
                            }
                        }
                        IconButton {
                            icon: "undo",
                            label: "Usual keys for {command.title}",
                            disabled: settings.keys(&command) == command.keys,
                            onclick: move |()| app.settings.write().reset_keys(&command),
                        }
                    }
                }
            }
        }
    }
}
