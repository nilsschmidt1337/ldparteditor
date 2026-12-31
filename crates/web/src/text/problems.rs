use std::collections::BTreeMap;
use std::sync::Arc;

use dioxus::prelude::*;
use editor::{Keys, Span, command};
use ldraw::{Issue, IssueKind, Repair, Severity};
use tools::counted;

use super::looks::level;
use super::show;
use crate::app::{soon, use_app};
use crate::controls::Icon;

/// How many problems of a kind are shown at first, and how many more each time.
const MOST: usize = 100;

/// A longer list of one kind begins closed.
const FEW: usize = 8;

/// What is wrong with the part, with a way to repair it.
#[component]
pub fn Problems(issues: Arc<[Issue]>) -> Element {
    let app = use_app();
    if app.editor.read().part().is_none() {
        return rsx! { p { class: "note", "Open a part to begin." } };
    }
    let mut counts: BTreeMap<Severity, usize> = BTreeMap::new();
    let mut kinds: BTreeMap<(Severity, IssueKind), Vec<Issue>> = BTreeMap::new();
    for issue in issues.iter() {
        *counts.entry(issue.kind.severity()).or_default() += 1;
        kinds.entry((issue.kind.severity(), issue.kind)).or_default().push(issue.clone());
    }
    let count =
        |(severity, count): (&Severity, &usize)| counted(*count, level(*severity), &format!("{}s", level(*severity)));
    let counts = counts.iter().map(count).collect::<Vec<_>>().join(", ");
    rsx! {
        div { class: "text-panel",
            if issues.is_empty() {
                div { class: "row",
                    Icon { name: "ok" }
                    span { "No problems" }
                }
            } else {
                div { class: "row problem-counts",
                    span { role: "status", "{counts}" }
                    button { class: "text-action", title: "Everything that can be repaired without a loss", onclick: move |_| app.run(command!("fix-all")), "Fix all" }
                    button { class: "text-action",
                        title: "The list as text, for other programs",
                        onclick: {
                            let issues = issues.clone();
                            move |_| {
                                let text = app.editor.peek().describe(&issues);
                                app.copy(text);
                            }
                        },
                        "Copy"
                    }
                }
            }
            for ((_, kind), issues) in kinds {
                Kind { key: "{kind:?}", kind, issues }
            }
        }
    }
}

/// All problems of one kind. If there are several, a line above them stands for all.
#[component]
fn Kind(kind: IssueKind, issues: Vec<Issue>) -> Element {
    let app = use_app();
    let mut is_open = use_signal(|| issues.len() <= FEW);
    let mut most = use_signal(|| MOST);
    if let [only] = &issues[..] {
        return rsx! { Problem { issue: only.clone() } };
    }
    let shown = if is_open() { issues.len().min(most()) } else { 0 };
    let rest = issues.len() - shown;
    let lines = issues.clone();
    let inspect = move |_| {
        app.change(|editor| editor.inspect(&lines));
    };
    rsx! {
        div { class: "row problem level-{level(kind.severity())}",
            button { class: "problem-go", aria_expanded: is_open(), onclick: move |_| is_open.toggle(),
                Icon { name: "problem" }
                small { "{issues.len()} ×" }
                span { {kind.words().replace("{}", "…")} }
            }
            button { class: "text-action", title: "Select all lines with it", onclick: inspect, "Select" }
            FixButton { issues: issues.clone() }
        }
        div { class: "problem-group", hidden: !is_open(),
            for issue in issues.iter().take(shown) {
                Problem { key: "{issue.line:?} {issue.detail:?}", issue: issue.clone() }
            }
            if rest > 0 {
                button { class: "row", onclick: move |_| most += MOST, "{rest} more" }
            }
        }
    }
}

#[component]
fn Problem(issue: Issue) -> Element {
    let app = use_app();
    let editor = app.editor.read();
    let Some(part) = editor.part() else { return rsx! {} };
    let document = part.document();
    let position = issue.line.and_then(|line| document.position(line));
    let number = position.map(|position| (position + 1).to_string()).unwrap_or_default();
    // Without a line it is about the beginning.
    let position = position.unwrap_or_default();
    let end = issue.line.and_then(|line| document.line(line)).map_or(0, |line| line.text().len());
    rsx! {
        div { class: "row problem level-{level(issue.kind.severity())}",
            button { class: "problem-go", title: "Go to the line", onclick: move |_| show(app, Span::within(position, 0..end), Keys::Text),
                Icon { name: "problem" }
                small { "{number}" }
                span { "{issue.words(document)}" }
            }
            // A page can't look into the folder of a part by itself.
            if issue.kind == IssueKind::MissingFile {
                button { class: "text-action", title: "If this device has it", onclick: move |_| soon(app.open()), "Choose it" }
            }
            FixButton { issues: vec![issue.clone()] }
        }
    }
}

/// Repairs problems of one kind.
#[component]
fn FixButton(issues: Vec<Issue>) -> Element {
    let app = use_app();
    let Some(repair) = issues.first().map(|issue| issue.kind.repair()) else { return rsx! {} };
    let Some(words) = repair.words() else { return rsx! {} };
    let count = issues.len();
    let label = if count == 1 { words.to_owned() } else { format!("{words}, all {count}") };
    let hint = if matches!(repair, Repair::Loses(_)) { "Something of the part is gone then" } else { "" };
    let fix = move |_| {
        app.change_saying(|count| counted(*count, "problem fixed", "problems fixed"), |editor| editor.fix(&issues));
    };
    rsx! {
        button { class: "text-action", title: hint, onclick: fix, "{label}" }
    }
}
