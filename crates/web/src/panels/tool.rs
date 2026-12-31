use dioxus::prelude::*;
use editor::{Command, Editor, Part, Trial};
use tools::{Section, TOOLS, Tool};

use crate::app::{App, soon, use_app};
use crate::controls::{Icon, IconButton, Row};

mod fields;
mod fonts;

use fields::set;
pub use fields::{ColourMenu, Fields, OffersMenu, Setting};

/// All tools, or the one that shows what it would do.
#[component]
pub fn Tools() -> Element {
    let app = use_app();
    // Not a new list whenever a line changes.
    let tried = use_memo(move || app.editor.read().part().and_then(|part| part.trial()).map(|trial| trial.tool.id));
    match tried().and_then(Tool::named) {
        Some(tool) => rsx! { Trying { key: "{tool.id}", tool: tool.id } },
        None => rsx! {
            for section in Section::ALL {
                h3 { "{section.title()}" }
                for tool in TOOLS.iter().filter(|tool| tool.section == section) {
                    Row {
                        key: "{tool.id}",
                        icon: tool.id,
                        text: tool.title,
                        hint: tool.formerly.join(", "),
                        onclick: move |()| app.run(Command::of_tool(tool)),
                    }
                }
            }
        },
    }
}

/// A tool that is tried: its settings, what it would do, and the button that does it.
#[component]
fn Trying(tool: &'static str) -> Element {
    let mut app = use_app();
    let editor = app.editor.read();
    let Some((part, Trial { tool, setup, .. })) = editor.part().and_then(|part| Some((part, part.trial()?))) else {
        return rsx! {};
    };
    // While something new is calculated, the last sentence stays.
    let mut told = use_signal(Default::default);
    // Leaving a field can change it, so what the tool does then isn't known yet when the button is pressed.
    let mut waits = use_signal(|| false);
    use_effect(move || {
        let editor = app.editor.read();
        let Some((part, now)) = editor.part().and_then(|part| Some((part, part.told()?))) else { return };
        if waits() {
            waits.set(false);
            if now.is_ready {
                // The editor is read here.
                soon(async move { apply(app) });
            }
        }
        if now != *told.peek() {
            told.set(now);
            // There is nothing else to look at yet.
            if part.draws_nothing() {
                app.viewing.with_mut(|viewing| viewing.eyes.iter_mut().for_each(|eye| eye.needs_fit = true));
            }
        }
    });
    let is_known = part.told().is_some();
    let told = told.read();
    let title = tool.title;
    rsx! {
        Row { icon: "back", text: "All tools", onclick: move |()| app.editor.write().drop_tool() }
        // Enter in a field applies the tool.
        form {
            onsubmit: move |event| {
                event.prevent_default();
                if app.editor.peek().wanted().is_some() { waits.set(true) } else { apply(app) }
            },
            h3 { class: "title", "{title}" }
            if !tool.about.is_empty() {
                p { class: "note", "{tool.about}" }
            }
            Fields {
                fields: tool.fields,
                setup: setup.clone(),
                onchange: move |(field, value): (&str, String)| {
                    waits.set(false);
                    set(app, field, value);
                },
            }
            div { class: "field",
                p { class: "result", role: "status", "{told.sentence}" }
                if let Some(text) = &told.text {
                    div { class: "taken",
                        code { translate: "no", "{text}" }
                        IconButton {
                            icon: "duplicate",
                            label: "Copy",
                            onclick: {
                                let text = text.clone();
                                move |()| app.copy(text.clone())
                            },
                        }
                    }
                }
                if let Some(file) = &told.file {
                    div { class: "taken",
                        code { translate: "no", "{file.path}" }
                        small { if file.is_official { "Official size" } else { "Not an official size" } }
                        IconButton {
                            icon: "open",
                            label: "Open as a part of its own",
                            onclick: move |()| {
                                app.change(Editor::open_made);
                            },
                        }
                    }
                }
                button { class: "apply", r#type: "submit", disabled: is_known && !told.is_ready, aria_busy: !is_known,
                    span { key: "{told.button}", "{told.button}" }
                    if !is_known {
                        Progress {}
                    }
                }
            }
        }
    }
}

/// Makes what the tool shows real.
fn apply(app: App) {
    let tool = app.editor.peek().part().and_then(Part::trial).map(|trial| trial.tool);
    if let Some(tool) = tool {
        app.change_saying(|_| tool.title.to_owned(), Editor::apply_tool);
    }
}

/// Says over the views that they show something which isn't in the part yet.
#[component]
pub fn Preview() -> Element {
    let mut app = use_app();
    let tool = use_memo(move || app.editor.read().part().and_then(Part::pending).map(|tool| (tool.id, tool.title)));
    let Some((icon, title)) = tool() else { return rsx! {} };
    rsx! {
        div { class: "preview", role: "group", aria_label: "Preview",
            Icon { name: icon }
            span { "Preview of “{title}”" }
            button { class: "apply", onclick: move |_| apply(app), "Apply" }
            IconButton { icon: "close", label: "Leave it out", keys: "Escape", onclick: move |()| app.editor.write().drop_tool() }
        }
    }
}

/// How far the work is.
#[component]
fn Progress() -> Element {
    let done = 100.0 * *use_app().progress.read();
    rsx! {
        i { class: "busy", role: "progressbar", aria_label: "Working", aria_valuenow: "{done:.0}",
            i { style: "width: {done}%" }
        }
    }
}
