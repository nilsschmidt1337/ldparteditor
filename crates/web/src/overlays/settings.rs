use dioxus::prelude::*;
use editor::{Command, PREFERENCES, Preference, Screen, Section, commands};

use super::Dialog;
use crate::app::{App, use_app};
use crate::controls::Row;
use crate::overlays::Overlay;
use crate::panels::Setting;
use crate::views::Commands;

/// What else has to do with settings, by heading.
const MORE: [(&str, &[Command]); 2] = [
    (
        "Where files are",
        commands![
            "open-project",
            "new-project",
            "rename-project",
            "project-folder",
            "official-folder",
            "unofficial-folder",
            "usual-libraries",
            "keep-library",
            "choose-colours",
            "usual-colours",
        ],
    ),
    ("All settings", commands!["keys", "save-settings", "load-settings", "reset-settings"]),
];

/// One preference that can be changed. It counts at once.
#[component]
pub fn Choose(id: &'static str) -> Element {
    let mut app: App = use_app();
    let Ok(preference) = Preference::named(id) else { return rsx! {} };
    let value = preference.read(&app.settings.read());
    rsx! {
        Setting {
            field: preference.field,
            value,
            onchange: move |value: String| {
                let result = preference.write(&mut app.settings.write(), &value);
                if let Err(wrong) = result {
                    app.say(wrong.to_string());
                }
            },
        }
        if !preference.field.help.is_empty() {
            p { class: "note soft", "{preference.field.help}" }
        }
    }
}

/// All settings.
#[component]
pub fn AllSettings() -> Element {
    let app = use_app();
    let project = app.editor.read().project.clone();
    rsx! {
        Dialog { title: "Settings", is_wide: true,
            div { class: "two",
                for section in Section::ALL {
                    section { key: "{section.title()}",
                        h3 { "{section.title()}" }
                        for preference in PREFERENCES.iter().filter(|preference| preference.section == section) {
                            Choose { key: "{preference.field.id}", id: preference.field.id }
                        }
                    }
                }
                section {
                    h3 { "Moving the view" }
                    Commands { commands: commands!["new-controls"].to_vec() }
                    p { class: "note soft",
                        "They keep a part upright while it turns, zoom to the pointer, keep the place when you choose a side, and show the way there. Without them, the mouse moves the view as in the original."
                    }
                    Commands { commands: commands!["swap-mouse-buttons", "invert-wheel", "scroll-at-borders"].to_vec() }
                }
                for (title , items) in MORE {
                    section { key: "{title}",
                        h3 { "{title}" }
                        if title == "Where files are" {
                            p { class: "note", "This is the project {project}." }
                        }
                        for command in items.iter().copied() {
                            Row {
                                key: "{command.id}",
                                icon: command.id,
                                text: command.title,
                                onclick: move |()| app.choose_command(command),
                            }
                        }
                    }
                }
            }
        }
    }
}

/// One setting alone, as the search finds it.
#[component]
pub fn OneSetting(id: &'static str) -> Element {
    let app = use_app();
    rsx! {
        Dialog { title: "Setting",
            Choose { id }
            footer {
                button {
                    class: "push",
                    onclick: move |_| app.show(Overlay::Screen(Screen::Settings)),
                    "All settings"
                }
            }
        }
    }
}
