use std::sync::Arc;

use dioxus::prelude::*;
use editor::KINDS;
use ldraw::{Detail, Header, HeaderField, Issue, LICENCES, categories};

use crate::app::use_app;
use crate::controls::Options;
use crate::page;

/// The words for the licences, in the order of [`LICENCES`].
const LICENCE_NAMES: [&str; 5] = ["CC BY 4.0", "CC BY 2.0 and 4.0", "CC0 1.0", "CCAL 2.0", "Not redistributable"];

/// How a field is filled in, with its label.
const FIELDS: [(HeaderField, &str); 12] = [
    (HeaderField::Title, "Description"),
    (HeaderField::Name, "File name"),
    (HeaderField::Author, "Author"),
    (HeaderField::Kind, "Kind"),
    (HeaderField::Licence, "Licence"),
    (HeaderField::Keywords, "Keywords"),
    (HeaderField::Facing, "Corner direction"),
    (HeaderField::Category, "Category"),
    (HeaderField::Help, "How to use the part"),
    (HeaderField::History, "History"),
    (HeaderField::Preview, "From where it looks best"),
    (HeaderField::CommandLine, "Options for old programs"),
];

/// The values that a field can have, each with its words. Nothing if it can be any text.
fn choices(field: HeaderField) -> Vec<[&'static str; 2]> {
    match field {
        HeaderField::Kind => KINDS.map(|(kind, words)| [kind, words]).to_vec(),
        HeaderField::Licence => LICENCES.into_iter().zip(LICENCE_NAMES).map(|(text, name)| [text, name]).collect(),
        HeaderField::Facing => {
            vec![["CERTIFY CCW", "Counter-clockwise"], ["CERTIFY CW", "Clockwise"], ["NOCERTIFY", "Not certain"]]
        }
        HeaderField::Category => {
            let none = ["", "The first word of the description"];
            std::iter::once(none).chain(categories().map(|name| [name, name])).collect()
        }
        _ => Vec::new(),
    }
}

/// What the first lines tell about the part, as a form.
#[component]
pub fn HeaderForm(issues: Arc<[Issue]>) -> Element {
    let app = use_app();
    let editor = app.editor.read();
    let Some(part) = editor.part() else { return rsx! { p { class: "note", "Open a part to begin." } } };
    let header = Header::read(part.document());
    rsx! {
        div { class: "text-panel",
            fieldset { class: "form", disabled: part.is_read_only(),
                for (field, label) in FIELDS {
                    FieldForm {
                        key: "{label}",
                        field,
                        label,
                        value: header.values(field).collect::<Vec<_>>().join("\n"),
                        problem: {
                            let own = issues.iter().find(|issue| issue.detail == Detail::Field(field));
                            own.map(|issue| issue.words(part.document())).unwrap_or_default()
                        },
                    }
                }
            }
        }
    }
}

#[component]
fn FieldForm(field: HeaderField, label: &'static str, value: String, problem: String) -> Element {
    let app = use_app();
    let shown = value.clone();
    let set = move |text: &str| {
        let values: Vec<String> =
            text.lines().map(str::trim).filter(|line| !line.is_empty()).map(str::to_owned).collect();
        app.change(|editor| editor.set_header(field, &values));
    };
    let change = move |event: FormEvent| set(&page::taken(&event, &shown));
    let choices = choices(field);
    rsx! {
        div { class: "field",
            label {
                "{label}"
                if !problem.is_empty() {
                    em { "{problem}" }
                }
            }
            if choices.is_empty() {
                div { class: "input wide",
                    if field.repeats() {
                        textarea { aria_label: label, rows: value.lines().count().max(1) as i64, value, onchange: change }
                    } else {
                        input { aria_label: label, value, onchange: change }
                    }
                }
            } else {
                Options {
                    label,
                    options: choices.into_iter().map(|choice| choice.map(str::to_owned)).collect::<Vec<_>>(),
                    is_open: field == HeaderField::Licence,
                    value,
                    onchange: move |value: String| set(&value),
                }
            }
        }
    }
}
