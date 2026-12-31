use dioxus::prelude::*;
use editor::{Keys, Part, PartId, Query, Span};
use ldraw::Document;

use super::lines::Writer;
use super::show;
use crate::app::{App, use_app};
use crate::controls::IconButton;

/// Finds text and puts other text in its place.
#[component]
pub fn Finder() -> Element {
    let mut app = use_app();
    let writer: Writer = use_context();
    let mut query = use_signal(|| {
        let Span { start, end } = writer.selection();
        let editor = app.editor.peek();
        let line =
            editor.part().and_then(|part| part.document().line_at(start.line)).filter(|_| start.line == end.line);
        let text = line.and_then(|line| line.text().get(start.column..end.column)).unwrap_or_default();
        Query { find: text.to_owned(), ..Query::default() }
    });
    // The part with the lines that the search stays in. In another part they mean nothing.
    let mut chosen = use_signal(|| None::<PartId>);
    let is_within = move || chosen().is_some_and(|part| app.editor.read().current() == Some(part));
    let asked = move || {
        let mut query = query();
        query.within = query.within.filter(|_| is_within());
        query
    };
    let count = use_memo(move || {
        let editor = app.editor.read();
        editor.part().map_or(0, |part| asked().count(part.document()))
    });
    let go = move |backward: bool| next(app, &Query { backward, ..asked() }, writer.selection());
    let replace = move |goes_on: bool| {
        let query = asked();
        let from = writer.selection();
        match app.change(|editor| editor.replace(&query, from)) {
            Some(Some(new)) if goes_on => next(app, &query, new),
            Some(Some(new)) => show(app, new, Keys::Stay),
            Some(None) => next(app, &query, from),
            None => {}
        }
    };
    let replace_all = move |_| {
        let query = asked();
        app.change_saying(|count| format!("{count} replaced"), |editor| editor.replace_all(&query));
    };
    let mut close = move || {
        app.viewing.write().writing.search = None;
        writer.focus();
    };
    let found = match count() {
        _ if query.read().find.is_empty() => String::new(),
        0 => "Nothing found".into(),
        count => format!("{count} found"),
    };
    let is_empty = count() == 0;
    rsx! {
        div { class: "finder", role: "search", onkeydown: move |event| if event.key() == Key::Escape { event.prevent_default(); close() },
            label { class: "input",
                input {
                    r#type: "text",
                    aria_label: "Find",
                    placeholder: "Find",
                    value: "{query.read().find}",
                    onmounted: move |event| async move { drop(event.set_focus(true).await) },
                    oninput: move |event| {
                        query.write().find = event.value();
                        let start = writer.selection().start;
                        next(app, &asked(), Span { start, end: start });
                    },
                    onkeydown: move |event| if event.key() == Key::Enter { go(event.modifiers().shift()) },
                }
                small { class: "soft", role: "status", "{found}" }
            }
            label { class: "input",
                input {
                    r#type: "text",
                    aria_label: "Replace with",
                    placeholder: "Replace with",
                    oninput: move |event| query.write().replacement = event.value(),
                    onkeydown: move |event| if event.key() == Key::Enter { replace(true) },
                }
            }
            div { class: "tabs",
                button { class: if query.read().exact_case { "on" }, aria_pressed: query.read().exact_case, title: "Capital and small letters are different",
                    onclick: move |_| query.write().exact_case ^= true, "Aa" }
                button { class: if is_within() { "on" }, aria_pressed: is_within(), title: "Only in the lines that are selected now",
                    onclick: move |_| {
                        let editor = app.editor.peek();
                        let part = editor.part().filter(|_| !is_within());
                        let lines = |part: &Part| {
                            let lines = part.document().lines().enumerate();
                            let own = writer.selection().lines();
                            lines.filter(|(at, _)| own.contains(at)).map(|(_, line)| line.id()).collect()
                        };
                        query.write().within = part.map(lines);
                        chosen.set(part.map(Part::id));
                    }, "In selection" }
                button { disabled: is_empty, title: "Shift+Enter", onclick: move |_| go(true), "Previous" }
                button { disabled: is_empty, title: "Enter", onclick: move |_| go(false), "Next" }
                button { disabled: is_empty, onclick: move |_| replace(false), "Replace" }
                button { disabled: is_empty, title: "Enter in \"Replace with\"", onclick: move |_| replace(true), "Replace and next" }
                button { disabled: is_empty, onclick: replace_all, "Replace all" }
            }
            IconButton { icon: "close", label: "Close the search", keys: "Escape", onclick: move |()| close() }
        }
    }
}

/// Goes to the next match, and from the last one to the first.
fn next(app: App, query: &Query, from: Span) {
    let find =
        |document: &Document| query.next(document, from).or_else(|| query.next(document, query.restart(document)));
    let found = app.editor.peek().part().and_then(|part| find(part.document()));
    if let Some(found) = found {
        show(app, found, Keys::Stay);
    }
}
