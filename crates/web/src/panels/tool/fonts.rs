use dioxus::html::FileData;
use dioxus::prelude::*;
use js_sys::{Array, Function, Promise, Reflect};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::Blob;

use crate::app::use_app;
use crate::controls::{Icon, IconButton};

/// A font of this computer that the browser can read.
#[derive(Clone, PartialEq)]
struct Installed {
    name: String,
    font: JsValue,
}

/// The font of a text: one that is known, one of this computer, or one from a file.
#[component]
pub fn FontField(label: String, help: String, value: String, onchange: EventHandler<String>) -> Element {
    let app = use_app();
    let mut installed = use_signal(Vec::<Installed>::new);
    // Reading a font takes a while, and only the last one that was chosen counts.
    let mut chosen = use_signal(String::new);
    let take = move |name: &str, file: Vec<u8>| {
        let mut app = app;
        let added = app.editor.write().add_font(name, file);
        match added {
            Ok(()) if chosen() == name => onchange.call(name.to_owned()),
            Ok(()) => {}
            Err(problem) => app.say(problem.to_string()),
        }
    };
    let choose = move |event: FormEvent| async move {
        let name = event.value();
        chosen.set(name.clone());
        let font = installed.peek().iter().find(|font| font.name == name).cloned();
        let is_known = app.editor.peek().fonts().names().any(|known| known == name);
        match font.filter(|_| !is_known) {
            Some(Installed { font, .. }) => match content(&font).await {
                Ok(file) => take(&name, file),
                Err(_) => app.say("The browser can't read this font"),
            },
            None => onchange.call(name),
        }
    };
    let ask = move |()| {
        spawn(async move {
            match fonts().await {
                Ok(fonts) => installed.set(fonts),
                Err(_) => app.say("The browser doesn't show the fonts of this computer"),
            }
        });
    };
    let open = move |event: FormEvent| async move {
        let Some(file): Option<FileData> = event.files().into_iter().next() else { return };
        let name = file.name();
        let name = name.rsplit_once('.').map_or(name.as_str(), |(name, _)| name);
        chosen.set(name.to_owned());
        match file.read_bytes().await {
            Ok(bytes) => take(name, bytes.to_vec()),
            Err(_) => app.say("This file can't be read"),
        }
    };
    let mut names: Vec<String> = app.editor.read().fonts().names().map(str::to_owned).collect();
    names.extend(
        installed.read().iter().map(|font| font.name.clone()).filter(|name| !names.contains(name)).collect::<Vec<_>>(),
    );
    names.sort_unstable();
    rsx! {
        div { class: "field", title: help,
            div { class: "beside",
                label { "{label}" }
                if installed.read().is_empty() && picker().is_some() {
                    IconButton { icon: "text", label: "Fonts of this computer", onclick: ask }
                }
                label { class: "icon-button", title: "Open a font file",
                    Icon { name: "open" }
                    input { r#type: "file", accept: ".ttf,.otf,.ttc", aria_label: "Open a font file", onchange: open }
                }
            }
            div { class: "input wide",
                select { translate: "no", aria_label: label, onchange: choose,
                    for name in names {
                        option { value: "{name}", selected: name == value, "{name}" }
                    }
                }
            }
        }
    }
}

/// What a browser may have to list the fonts of the computer.
fn picker() -> Option<Function> {
    let window: JsValue = web_sys::window()?.into();
    Reflect::get(&window, &"queryLocalFonts".into()).ok()?.dyn_into().ok()
}

async fn fonts() -> Result<Vec<Installed>, JsValue> {
    let picker = picker().ok_or(JsValue::NULL)?;
    let found: Array = JsFuture::from(picker.call0(&JsValue::NULL)?.dyn_into::<Promise>()?).await?.dyn_into()?;
    let named = |font: JsValue| {
        let name = Reflect::get(&font, &"fullName".into()).ok()?.as_string()?;
        Some(Installed { name, font })
    };
    Ok(found.iter().filter_map(named).collect())
}

async fn content(font: &JsValue) -> Result<Vec<u8>, JsValue> {
    let blob: Function = Reflect::get(font, &"blob".into())?.dyn_into()?;
    let blob: Blob = JsFuture::from(blob.call0(font)?.dyn_into::<Promise>()?).await?.dyn_into()?;
    Ok(js_sys::Uint8Array::new(&JsFuture::from(blob.array_buffer()).await?).to_vec())
}
