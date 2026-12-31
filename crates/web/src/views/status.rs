use dioxus::prelude::*;
use editor::command;

use super::canvas::Canvas;
use crate::app::{use_app, use_viewing};
use crate::inputs::AXES;

/// Where the pointer is, and what else is worth to know.
#[component]
pub fn Status() -> Element {
    let app = use_app();
    let canvas = use_context::<Canvas>();
    let unit = use_viewing(|viewing| viewing.unit);
    let selected = use_memo(move || app.editor.read().part().and_then(|part| part.selected()));
    let status = use_memo(move || {
        let (editor, viewing) = (app.editor.read(), app.viewing.read());
        let pointer = *canvas.pointer.read();
        let room = *canvas.room.read();
        let under = pointer.and_then(|at| viewing.frame_at(room, at));
        let used = || viewing.frames(room).into_iter().find(|(eye, _)| *eye == viewing.active);
        let frame = under.or_else(used).map(|(_, frame)| frame);
        let inside = under.zip(pointer).map(|((_, frame), [x, y])| [x - frame.area.x, y - frame.area.y]);
        editor::Status::new(&editor, &viewing, selected(), frame.as_ref(), inside.filter(|_| editor.part().is_some()))
    });
    let status = status.read();
    let place = status.place.as_ref();
    rsx! {
        div { class: if place.is_some() { "status" } else { "status idle" },
            span { class: "position",
                for (at, axis) in AXES.iter().enumerate() {
                    i { class: "axis {axis.to_lowercase()}", "{axis}" }
                    b { {place.map_or("–", |place| &place[at])} }
                }
            }
            button { title: "Change the unit", onclick: move |_| app.run(command!("next-unit")), "{unit().name()}" }
            // Only this is news. Whatever else changes with every movement would be read out all the time.
            span { class: "notes", role: "status", for note in &status.notes { span { "{note}" } } }
            if let Some(zoom) = &status.zoom {
                span { class: "zoom", "{zoom}" }
            }
        }
        div { class: "guide",
            if let Some(length) = &status.length {
                b { "{length}" }
            }
            span { role: "status", for sentence in &status.guide { span { "{sentence}" } } }
        }
    }
}
