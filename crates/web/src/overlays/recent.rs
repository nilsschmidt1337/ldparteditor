use dioxus::prelude::*;
use editor::{Home, command};
use ldraw::Layer;

use super::Dialog;
use crate::app::{soon, use_app};
use crate::controls::{Icon, Row};

/// The files that were open before.
#[component]
pub fn RecentFiles(#[props(default = usize::MAX)] most: usize) -> Element {
    let app = use_app();
    let settings = app.settings.read();
    let files = settings.recent_files().take(most).map(|(project, home)| (project.clone(), home.clone()));
    rsx! {
        for (project , home) in files.collect::<Vec<(String, Home)>>() {
            button {
                key: "{project} {home:?}",
                class: "row",
                title: "{home.path}",
                onclick: {
                    let (project, home) = (project.clone(), home.clone());
                    move |_| {
                        app.dismiss();
                        soon(app.open_again(project.clone(), home.clone()));
                    }
                },
                Icon { name: "file" }
                span { translate: "no", "{home.label()}" }
                match home.layer {
                    Layer::Beside => rsx! { small { "On this device" } },
                    Layer::Project => rsx! { small { translate: "no", "{project}" } },
                    Layer::Unofficial => rsx! { small { "Unofficial" } },
                    Layer::Official => rsx! { small { "Official" } },
                }
            }
        }
    }
}

/// All projects, and what was open before.
#[component]
pub fn Projects() -> Element {
    let app = use_app();
    let projects = use_resource(move || app.projects());
    let has_files = app.settings.read().recent_files().next().is_some();
    rsx! {
        Dialog { title: "Open again",
            div { class: "list",
                h3 { "Projects" }
                for name in projects.read().clone().unwrap_or_default() {
                    Row {
                        key: "{name}",
                        icon: "folder",
                        text: name.clone(),
                        is_name: true,
                        note: if name == app.editor.read().project { "open" } else { "" },
                        onclick: move |()| {
                            app.dismiss();
                            soon(app.switch_project(name.clone()));
                        },
                    }
                }
                Row { icon: "plus", text: "New project", onclick: move |()| app.choose_command(command!("new-project")) }
                if has_files {
                    h3 { "Files" }
                }
                RecentFiles {}
            }
        }
    }
}
