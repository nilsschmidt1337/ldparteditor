use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use dioxus::prelude::*;
use editor::command;
use ldraw::{FileKey, Kind, Layer, Library, reference_name};

use crate::app::{Same, soon, use_app};
use crate::controls::{Icon, IconButton, NothingFound, SearchField, walk_rows};
use crate::page;

/// How high every line of the tree is, in `rem`.
const HEIGHT: f64 = 1.75;
/// So many lines are there above and below those that can be seen, so that the focus can go on to them.
const SPARE: usize = 12;

/// A group of files that can be unfolded: a library, or one kind of files in it.
type Group = (Layer, Option<Kind>);

/// A line of the tree.
#[derive(Clone, PartialEq)]
enum Entry {
    Project(String),
    Heading(&'static str),
    Group(Group, usize),
    File(FileKey),
    /// A file that the part uses, and how often.
    Used(String, usize),
}

/// The files of the project, those that the part uses, and all of the library.
#[component]
pub fn Parts() -> Element {
    let app = use_app();
    let library = use_memo(move || Same(Arc::clone(app.editor.read().library())));
    let project = use_memo(move || app.editor.read().project.clone());
    let used = use_memo(move || app.editor.read().part().map(|part| part.contents().files.clone()).unwrap_or_default());
    let words = use_signal(String::new);
    let unfolded = use_signal(BTreeSet::<Group>::new);
    let mut seen = use_signal(|| (0.0, 900.0));
    let entries = use_memo(move || {
        let library = library.read();
        let words = words.read();
        if words.trim().is_empty() {
            tree(&library.0, &project.read(), &used.read(), &unfolded.read())
        } else {
            library.0.search(&words).into_iter().map(|(file, _)| Entry::File(file.clone())).collect()
        }
    });
    let entries = entries.read();
    let (top, height) = seen();
    let line = HEIGHT * use_hook(page::rem);
    let first = ((top / line) as usize).saturating_sub(SPARE);
    let count = (height / line) as usize + 2 * SPARE;
    rsx! {
        div { class: "stacked",
            SearchField { label: "Search the parts", hint: "Number or name", words }
            div {
                class: "tree",
                role: "group",
                aria_label: "Files",
                onscroll: move |event| seen.set((event.scroll_top(), f64::from(event.client_height()))),
                onresize: move |event| {
                    if let Ok(size) = event.get_content_box_size() {
                        let top = seen.peek().0;
                        seen.set((top, size.height));
                    }
                },
                onkeydown: walk_rows,
                if entries.is_empty() {
                    NothingFound {}
                }
                div { style: "height: {entries.len() as f64 * HEIGHT}rem",
                    div { style: "transform: translateY({first as f64 * HEIGHT}rem)",
                        // A line belongs to its place: names may be the same.
                        for (at , entry) in entries.iter().enumerate().skip(first).take(count) {
                            Line { key: "{at}", entry: entry.clone(), unfolded }
                        }
                    }
                }
            }
        }
    }
}

fn tree(library: &Library, project: &str, used: &BTreeMap<String, usize>, unfolded: &BTreeSet<Group>) -> Vec<Entry> {
    let mut files: BTreeMap<Group, Vec<&FileKey>> = BTreeMap::new();
    let mut counts: BTreeMap<Layer, usize> = BTreeMap::new();
    for file in library.files().filter(|file| file.path.ends_with(".dat")) {
        // Whatever is in no known folder is shown among the parts.
        let kind = Kind::of_path(&file.path).unwrap_or(Kind::Part);
        files.entry((file.layer, Some(kind))).or_default().push(file);
        *counts.entry(file.layer).or_default() += 1;
    }
    let mut entries = vec![Entry::Project(project.to_owned())];
    let kinds = |layer| Kind::ALL.into_iter().map(move |kind| (layer, Some(kind)));
    let entry = |file: &&FileKey| Entry::File((*file).clone());
    for group in kinds(Layer::Project) {
        entries.extend(files.get(&group).into_iter().flatten().map(entry));
    }
    if !used.is_empty() {
        entries.push(Entry::Heading("Used in this part"));
        entries.extend(used.iter().map(|(name, count)| Entry::Used(name.clone(), *count)));
    }
    entries.push(Entry::Heading("Library"));
    for layer in [Layer::Unofficial, Layer::Official] {
        entries.push(Entry::Group((layer, None), counts.get(&layer).copied().unwrap_or_default()));
        for group in kinds(layer).filter(|_| unfolded.contains(&(layer, None))) {
            let Some(files) = files.get(&group) else { continue };
            entries.push(Entry::Group(group, files.len()));
            if unfolded.contains(&group) {
                entries.extend(files.iter().map(entry));
            }
        }
    }
    entries
}

#[component]
fn Line(entry: Entry, unfolded: Signal<BTreeSet<Group>>) -> Element {
    let app = use_app();
    match entry {
        Entry::Project(name) => rsx! { h3 { translate: "no", "{name}" } },
        Entry::Heading(title) => rsx! { h3 { "{title}" } },
        Entry::Group(group, count) => {
            let (layer, kind) = group;
            let title =
                kind.map_or(if layer == Layer::Official { "Official parts" } else { "Unofficial parts" }, Kind::title);
            let is_open = unfolded.read().contains(&group);
            let mut unfolded = unfolded;
            rsx! {
                button {
                    class: if kind.is_some() { "row inner" } else { "row" },
                    aria_expanded: is_open,
                    onclick: move |_| {
                        let mut unfolded = unfolded.write();
                        if !unfolded.remove(&group) {
                            unfolded.insert(group);
                        }
                    },
                    Icon { name: if kind.is_none() { "folder" } else { "fold" } }
                    span { "{title}" }
                    small { "{count}" }
                }
            }
        }
        Entry::File(file) => rsx! { FileLine { file } },
        Entry::Used(name, count) => {
            let (carried, chosen, added) = (name.clone(), name.clone(), name.clone());
            rsx! {
                div { class: "with-button",
                    button {
                        class: "row",
                        title: "Select it",
                        onpointerdown: move |event| app.pick_up(carried.clone(), &event),
                        onclick: move |_| {
                            app.change(|editor| editor.select_uses(&chosen));
                        },
                        Icon { name: "subpart" }
                        span { translate: "no", "{name}" }
                        if count > 1 {
                            small { "{count}" }
                        }
                    }
                    IconButton {
                        icon: "plus",
                        label: "Add {name} once more",
                        onclick: move |()| app.run_at_once(command!("add-subpart"), &[("file".to_owned(), added.clone())].into()),
                    }
                    IconButton {
                        icon: "open",
                        label: "Open {name}",
                        onclick: move |()| soon(app.open_reference(name.clone())),
                    }
                }
            }
        }
    }
}

/// A file with its title and whether it is open or changed. It can be carried into the view.
#[component]
fn FileLine(file: FileKey) -> Element {
    let app = use_app();
    let editor = app.editor.read();
    let open = editor.parts().iter().find(|part| part.file() == Some(&file));
    let is_shown = open.is_some_and(|open| editor.current() == Some(open.id()));
    let title = open.map_or_else(|| editor.library().title(&file), |open| Some(ldraw::title(open.document())));
    let title = title.unwrap_or_default().to_owned();
    let name =
        open.map_or_else(|| file.path.rsplit('/').next().unwrap_or_default().to_owned(), |open| open.name().to_owned());
    let is_lost = file.layer == Layer::Project && Kind::of_path(&file.path).is_none();
    let state = open
        .filter(|open| open.is_unsaved())
        .map(|open| if open.is_new() { "New, not saved yet" } else { "Not saved yet" });
    let hint = if is_lost {
        format!("{} isn't in a folder where other parts find it", file.path)
    } else {
        format!("{name}: {title}")
    };
    let carried = reference_name(&file.path);
    rsx! {
        button {
            class: if is_shown { "row file open" } else { "row file" },
            title: hint,
            aria_current: is_shown,
            onpointerdown: move |event| app.pick_up(carried.clone(), &event),
            onclick: move |_| soon(app.open_file(file.clone())),
            Icon { name: if is_lost { "problem" } else { "file" } }
            span { translate: "no", "{name}" }
            small { translate: "no", "{title}" }
            if let Some(state) = state {
                i { class: "stud", title: state }
            }
        }
    }
}
