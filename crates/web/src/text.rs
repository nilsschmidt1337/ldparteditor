mod finder;
mod header;
mod lines;
mod looks;
mod problems;

use dioxus::prelude::*;
use editor::{Command, Keys, Show, Span, Tab, Writing, command};
use tools::counted;

use crate::app::{App, SAVE_A_COPY, use_app, use_viewing};
use crate::controls::{IconButton, Tabs};
use crate::page;
use crate::views::text_style;
use finder::Finder;
use header::HeaderForm;
use lines::Writer;
use problems::Problems;

const TABS: [(Tab, &str); 3] = [(Tab::Text, "Text"), (Tab::Header, "Header"), (Tab::Problems, "Problems")];

/// What is written in the part: its lines, its header and what is wrong.
#[component]
pub fn TextPlace() -> Element {
    let mut app = use_app();
    let writer = use_context_provider(|| Writer::new(app));
    let issues = use_memo(move || app.editor.read().issues());
    let writing = use_viewing(|viewing| viewing.writing.clone());
    let size = use_viewing(|viewing| viewing.places.text_size);
    let main = use_viewing(|viewing| viewing.main);
    use_effect(move || {
        // Both change how the lines look.
        size.read();
        main.read();
        writer.follow(&app.editor.read(), &issues.read());
        let Writing { show, reveal, .. } = writing.read().clone();
        let is_asked = show.is_some() || reveal.is_some();
        if let Some(show) = show {
            writer.show(show);
        }
        if let Some(line) = reveal {
            writer.reveal(line);
        }
        if is_asked {
            app.viewing.with_mut(|viewing| (viewing.writing.show, viewing.writing.reveal) = (None, None));
        }
    });
    let mount = move |event: Event<MountedData>| {
        if let Some(parent) = page::mounted(&event) {
            writer.mount(&parent);
            writer.follow(&app.editor.peek(), &issues.peek());
        }
    };
    let choose = move |at: usize| {
        app.viewing.with_mut(|viewing| (viewing.writing.tab, viewing.places.text) = (TABS[at].0, true));
    };
    let is_read_only = use_memo(move || app.editor.read().part().is_some_and(|part| part.is_read_only()));
    let themes = use_viewing(|viewing| viewing.themes);
    let tab = writing.read().tab;
    let count = issues.read().len();
    rsx! {
        section { class: "text",
            div { class: "tabs-line",
                Tabs {
                    label: "What is written",
                    names: TABS.map(|(_, name)| name.to_owned()).to_vec(),
                    counts: vec![0, 0, count],
                    chosen: TABS.iter().position(|(other, _)| *other == tab),
                    onchoose: choose,
                }
                if is_read_only() {
                    span { class: "read-only",
                        "Read only"
                        button { class: "push", onclick: move |_| app.run(SAVE_A_COPY.0), {SAVE_A_COPY.1} }
                    }
                }
                if tab == Tab::Text {
                    Place {}
                    div { class: "tabs", role: "toolbar", aria_label: "For the text",
                        for (command, name) in BUTTONS {
                            button { key: "{name}", title: command.title, onclick: move |_| app.run(command), "{name}" }
                        }
                    }
                }
                IconButton { icon: "panel-bottom", label: "Show or hide the text", onclick: move |()| app.run(command!("text-panel")) }
            }
            if let Some(search) = writing.read().search.filter(|_| tab == Tab::Text) {
                Finder { key: "{search}" }
            }
            div {
                class: "lines",
                hidden: tab != Tab::Text,
                translate: "no",
                style: "--size: {1.0 + f64::from(size()) / 2.0}; {text_style(&themes.read())}",
                onmounted: mount,
                // A file that somebody carries from the left side goes above the line it is let go on.
                onpointerup: move |event| {
                    if let Some(name) = app.carried.take() {
                        writer.put_file(&name, event.client_coordinates());
                    }
                },
                onpaste: move |_| {
                    if app.settings.peek().pasted_text_is_free && app.viewing.peek().handling.takes_neighbours {
                        app.viewing.write().handling.takes_neighbours = false;
                    }
                },
            }
            match tab {
                Tab::Text => rsx! {},
                Tab::Header => rsx! { HeaderForm { issues: issues() } },
                Tab::Problems => rsx! { Problems { issues: issues() } },
            }
        }
    }
}

/// Selects some text and shows it. Commands for lines work on its lines then.
fn show(mut app: App, span: Span, keys: Keys) {
    app.change(|editor| editor.put_cursor(span.lines(), span.end.column));
    app.viewing.with_mut(|viewing| {
        viewing.writing.tab = Tab::Text;
        viewing.writing.show = Some(Show::new(span, keys));
    });
}

/// The commands beside the text and what is on their buttons.
const BUTTONS: [(Command, &str); 3] =
    [(command!("round"), "Round"), (command!("sort"), "Sort"), (command!("find"), "Replace")];

/// Where the cursor is, and what else to know while typing.
#[component]
fn Place() -> Element {
    let app: App = use_app();
    let writer: Writer = use_context();
    let note = use_memo(move || {
        let editor = app.editor.read();
        let part = editor.part()?;
        match part.tied_points().len() {
            0 => None,
            count => Some(format!("Same point in {}", counted(count, "line", "lines"))),
        }
    });
    let (line, column) = (writer.cursor)();
    rsx! {
        span { class: "place soft",
            b { role: "status", {note()} }
            "{line + 1} : {column + 1}"
        }
    }
}
