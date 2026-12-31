use dioxus::prelude::*;
use editor::{Command, PREFERENCES, Problem, commands, fit};
use ldraw::{FileKey, Layer};

use super::Modal;
use crate::app::{App, soon, use_app};
use crate::controls::{NothingFound, Row};
use crate::overlays::Overlay;
use crate::page;
use crate::words::said;

/// How many files of the library the search shows.
const MOST_FILES: usize = 30;

/// Something the search finds.
#[derive(Clone, PartialEq)]
struct Found {
    goal: Goal,
    icon: &'static str,
    name: String,
    note: String,
    /// What it lacks, if it would do nothing now.
    lacks: Option<Problem>,
}

#[derive(Clone, Debug, PartialEq)]
enum Goal {
    Command(Command),
    Setting(&'static str),
    File(FileKey),
}

/// What has all the words in its names, the best first, and files at the end. Without any words, only commands.
fn find(app: App, words: &str) -> Vec<Found> {
    let (editor, settings) = (app.editor.peek(), app.settings.peek());
    let fitting = |title: &str, formerly: &[&str]| fit(words, &[&[&*said(title), title][..], formerly].concat());
    let commands = commands().filter_map(|command| {
        let found = Found {
            goal: Goal::Command(command),
            icon: command.id,
            name: command.title.to_owned(),
            note: settings.keys(&command).first().copied().unwrap_or_default().to_owned(),
            lacks: command.check(&editor).err(),
        };
        Some((fitting(command.title, command.formerly)?, found))
    });
    if words.trim().is_empty() {
        return commands.map(|(_, found)| found).collect();
    }
    let preferences = PREFERENCES.iter().filter_map(|known| {
        let found = Found {
            goal: Goal::Setting(known.field.id),
            icon: "settings",
            name: known.field.label.to_owned(),
            note: "Setting".into(),
            lacks: None,
        };
        Some((fitting(known.field.label, &[known.formerly])?, found))
    });
    let mut named: Vec<_> = commands.chain(preferences).collect();
    named.sort_by_key(|(fit, _)| *fit);
    let files = editor.library().search(words).into_iter().take(MOST_FILES).map(|(file, title)| Found {
        goal: Goal::File(file.clone()),
        icon: "subpart",
        name: format!("{title}{}", if file.layer == Layer::Unofficial { ", unofficial" } else { "" }),
        note: file.path.rsplit('/').next().unwrap_or_default().to_owned(),
        lacks: None,
    });
    named.into_iter().map(|(_, found)| found).chain(files).collect()
}

/// Finds every command and setting by its new and its old name, and every file by its number and title.
#[component]
pub fn Search() -> Element {
    let app = use_app();
    let mut words = use_signal(String::new);
    let mut chosen = use_signal(|| 0_usize);
    let found = use_memo(move || find(app, &words.read()));
    use_effect(move || {
        chosen.read();
        page::show(".commands .row.on");
    });
    let run = move |found: &Found| {
        if let Some(lacks) = &found.lacks {
            return app.say(lacks.to_string());
        }
        app.dismiss();
        match &found.goal {
            Goal::Command(command) => app.run(*command),
            Goal::Setting(id) => app.show(Overlay::Setting(id)),
            Goal::File(file) => soon(app.open_file(file.clone())),
        }
    };
    let press = move |event: KeyboardEvent| {
        let found = found.read();
        let count = found.len().max(1);
        match event.key() {
            Key::ArrowDown => chosen.set((chosen() + 1) % count),
            Key::ArrowUp => chosen.set((chosen() + count - 1) % count),
            Key::Enter => {
                if let Some(found) = found.get(chosen()) {
                    run(found);
                }
            }
            _ => return,
        }
        event.prevent_default();
    };
    rsx! {
        Modal { class: "box commands", label: "Search", is_fleeting: true,
            input {
                placeholder: "What do you want to do?",
                role: "combobox",
                aria_label: "Search",
                aria_autocomplete: "list",
                aria_expanded: !found.read().is_empty(),
                aria_controls: "found",
                aria_activedescendant: found.read().get(chosen()).map(|_| format!("found-{}", chosen())),
                value: "{words}",
                oninput: move |event| {
                    words.set(event.value());
                    chosen.set(0);
                },
                onkeydown: press,
            }
            if found.read().is_empty() {
                NothingFound {}
            }
            div { class: "list", id: "found", role: "listbox", aria_label: "What was found",
                for (at , found) in found().into_iter().enumerate() {
                    Row {
                        key: "{found.goal:?}",
                        icon: found.icon,
                        text: found.name.clone(),
                        is_name: matches!(found.goal, Goal::File(_)),
                        note: found.note.clone(),
                        on: at == chosen(),
                        id: "found-{at}",
                        role: "option",
                        // The arrows go through them, while the focus stays in the field.
                        tabindex: -1,
                        aria_selected: at == chosen(),
                        aria_disabled: found.lacks.is_some(),
                        onclick: move |()| run(&found),
                    }
                }
            }
        }
    }
}
