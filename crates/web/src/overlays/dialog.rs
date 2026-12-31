use dioxus::prelude::*;
use web_sys::HtmlDialogElement;

use super::{Notice, Question};
use crate::app::use_app;
use crate::controls::IconButton;
use crate::page;

/// Something over the page. As long as it is there, keys and pointer reach nothing else. Escape closes it, and where
/// nothing has to be decided, also a press beside it. Messages are shown in it, as nothing can lie over it.
#[component]
pub fn Modal(
    class: String,
    label: String,
    role: Option<String>,
    #[props(default)] is_fleeting: bool,
    children: Element,
) -> Element {
    let app = use_app();
    let show = move |event: Event<MountedData>| {
        if let Some(dialog) = page::mounted::<HtmlDialogElement>(&event).filter(|dialog| !dialog.open()) {
            // It only fails for one that isn't on the page.
            let _ = dialog.show_modal();
            // The browser puts the focus on the first control. If that is below what can be seen, the text above it is
            // what counts, so the dialog itself gets the focus.
            if dialog.scroll_top() > 0 {
                dialog.set_tab_index(-1);
                let _ = dialog.focus();
                dialog.set_scroll_top(0);
            }
        }
    };
    let press = move |event: MouseEvent| {
        if is_fleeting && page::target::<HtmlDialogElement, _>(&event).is_some() {
            app.dismiss();
        }
    };
    rsx! {
        dialog {
            class,
            role,
            aria_label: label,
            onmounted: show,
            onclick: press,
            oncancel: move |event| {
                event.prevent_default();
                app.dismiss();
            },
            {children}
            Notice {}
        }
    }
}

/// A box with a heading.
#[component]
pub fn Dialog(title: String, #[props(default)] is_wide: bool, children: Element) -> Element {
    let app = use_app();
    rsx! {
        Modal { class: if is_wide { "box wide" } else { "box" }, label: title.clone(),
            h3 { class: "title", "{title}" }
            {children}
            // The browser puts the focus on the first control, which shall not be this one.
            IconButton { icon: "close", label: "Close", onclick: move |()| app.dismiss() }
        }
    }
}

/// What the user has to decide.
#[component]
pub fn Ask(question: Question) -> Element {
    let app = use_app();
    rsx! {
        Dialog { title: question.title.clone(),
            p { class: "note", "{question.text}" }
            footer {
                for (at , words) in question.answers.iter().copied().enumerate() {
                    button {
                        class: if at == 0 { "apply" } else { "push" },
                        onclick: {
                            let question = question.clone();
                            move |_| {
                                app.dismiss();
                                question.reply.give(at);
                            }
                        },
                        "{words}"
                    }
                }
            }
        }
    }
}
