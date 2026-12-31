//! What stays for the next time in the browser, and settings as files.

use dioxus::prelude::*;
use editor::{OwnColours, Settings};
use serde_json::{Map, Value};
use web_sys::Storage;

use crate::app::{App, soon};
use crate::device;
use crate::{page, words};

/// What the names begin with under which the browser keeps the settings. Each has its own, so that windows never take
/// back what another one chose.
const SETTING: &str = "setting:";
/// The same for what went wrong.
const FAILURES: &str = "failures";
/// So many failures are kept.
const MOST_FAILURES: usize = 100;

fn storage() -> Option<Storage> {
    web_sys::window()?.local_storage().ok()?
}

/// A short text that the browser keeps.
pub fn read_text(name: &str) -> Option<String> {
    storage()?.get_item(name).ok()?
}

/// Lets the browser keep a short text. Says whether it does.
pub fn write_text(name: &str, text: &str) -> bool {
    let is_kept = storage().is_some_and(|storage| storage.set_item(name, text).is_ok());
    if !is_kept {
        tracing::warn!(name, "the browser doesn't keep this");
    }
    is_kept
}

fn stored() -> Map<String, Value> {
    let Some(storage) = storage() else { return Map::new() };
    let names = (0..storage.length().unwrap_or_default()).filter_map(|at| storage.key(at).ok()?);
    let settings = names.filter_map(|name| {
        let value = serde_json::from_str(&read_text(&name)?).ok()?;
        Some((name.strip_prefix(SETTING)?.to_owned(), value))
    });
    settings.collect()
}

/// What was chosen the last time.
pub fn load() -> Settings {
    Settings::from_fields(stored())
}

/// What went wrong the last times.
pub fn load_failures() -> Vec<String> {
    read_text(FAILURES).and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
}

/// Keeps the settings whenever they change, and lets the page look like them.
pub fn use_kept(mut app: App) {
    let mut kept = use_hook(|| CopyValue::new(stored()));
    // Every further change would say the same.
    let mut is_told = use_hook(|| CopyValue::new(false));
    use_hook(|| {
        page::hear("storage", move |event: web_sys::StorageEvent| {
            let name = event.key().and_then(|key| key.strip_prefix(SETTING).map(str::to_owned));
            let value = event.new_value().and_then(|value| serde_json::from_str::<Value>(&value).ok());
            if let Some((name, value)) = name.zip(value) {
                let mut kept = kept;
                kept.write().insert(name.clone(), value.clone());
                follow(app, name, value);
            }
        });
    });
    // Most changes only move a camera, which isn't stored. Then the fields stay the same.
    let fields = use_memo(move || {
        let settings = app.settings.read();
        if app.is_second {
            return settings.fields();
        }
        Settings { viewing: app.viewing.read().clone(), ..settings.clone() }.fields()
    });
    use_effect(move || {
        let (fields, mut kept) = (fields.read(), kept.write());
        let changed = fields.iter().filter(|(name, value)| kept.get(*name) != Some(*value));
        let lost = changed.filter(|(name, value)| !write_text(&format!("{SETTING}{name}"), &value.to_string()));
        if lost.count() > 0 && !is_told.replace(true) {
            app.fail("The browser doesn't keep your settings. They are gone when the page closes");
        }
        kept.clone_from(&fields);
    });
    let told = use_memo(move || {
        let settings = app.settings.read();
        (settings.author.clone(), settings.limits, settings.picture_limit, settings.pasted_is_free)
    });
    use_effect(move || {
        let mut editor = app.editor.write();
        (editor.author, editor.limits, editor.picture_limit, editor.pasted_is_free) = told();
    });
    use_effect(move || {
        let settings = app.settings.read();
        if let Some(root) = page::find::<web_sys::Element>(":root") {
            let theme = tools::SettingValue::write(&settings.appearance);
            // These names and values are always allowed.
            let _ = root.set_attribute("data-theme", &theme);
            let _ = root.set_attribute("style", &format!("--icon: {}rem", f64::from(settings.icon_size) / 16.0));
        }
    });
    let language = use_memo(move || app.settings.read().language.clone());
    use_effect(move || soon(words::use_language(app, language())));
    use_effect(move || {
        let failures = app.failures.read();
        let last = &failures[failures.len().saturating_sub(MOST_FAILURES)..];
        write_text(FAILURES, &serde_json::to_string(last).unwrap_or_default());
    });
}

/// Takes over what was chosen in another window.
fn follow(mut app: App, name: String, value: Value) {
    // Windows have the same settings, but each looks at the parts in its own way.
    if name == "viewing" {
        return;
    }
    let mut fields = app.settings.peek().fields();
    fields.insert(name, value);
    let settings = Settings::from_fields(fields);
    if *app.settings.peek() != settings {
        app.settings.set(settings);
    }
}

/// Gives the settings to the user as a file.
pub fn save_file(app: App) {
    device::download("part-editor-settings.json", app.settings.peek().write().as_bytes());
}

/// Uses other settings, except for what belongs to this device: the last project and files.
fn replace(mut app: App, settings: Settings) {
    let (project, recent) = {
        let own = app.settings.peek();
        (own.project.clone(), own.recent.clone())
    };
    let mut viewing = settings.viewing.clone();
    viewing.follow(&app.editor.peek());
    app.viewing.set(viewing);
    app.settings.set(Settings { project, recent, ..settings });
}

/// Takes settings from a file, also from one of the original program.
pub async fn load_file(app: App) {
    let Some(file) = app.choose(".json,.gz").await else { return };
    let settings = app.settings.peek().updated(&file.content);
    let Some(settings) = settings else {
        return app.fail(format!("There are no settings in {}", file.name));
    };
    replace(app, Settings { is_set_up: true, ..settings });
    app.say(format!("The settings of {} are in use", file.name));
}

/// Gives the own colours to the user as a file.
pub fn save_palette(app: App) {
    device::download("colours.dat", &app.settings.peek().palette.to_file());
}

/// Takes own colours from a file.
pub async fn load_palette(mut app: App) {
    let Some(file) = app.choose(".dat").await else { return };
    let colours = OwnColours::in_file(&file.content);
    match colours.len() {
        0 => return app.fail(format!("There are no colours in {}", file.name)),
        count if count > OwnColours::MOST.into() => {
            app.say(format!("There is room for the first {} of these {count} colours", OwnColours::MOST));
        }
        _ => {}
    }
    app.settings.write().palette = OwnColours::of(colours);
}

/// Gives everything its usual value again, after asking. Parts and projects stay.
pub async fn reset(app: App) {
    let text = "Your name, keys, colours and look are asked for or chosen again. Parts and projects stay.";
    if app.ask("Reset all settings?", text, &["Reset", "Cancel"]).await == Some(0) {
        replace(app, Settings::default());
    }
}
