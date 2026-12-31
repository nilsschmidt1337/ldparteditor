//! What keys and the clipboard do, wherever the focus is.

use std::cell::RefCell;

use dioxus::prelude::*;
use editor::{Done, Request, TypedColour, command};
use ldraw::Colour;
use tools::{Clip, Unusable};
use web_sys::{ClipboardEvent, Event, HtmlElement, KeyboardEvent as Press, MouseEvent};

use crate::app::App;
use crate::overlays::Overlay;
use crate::page::{self, focused, hear, is_text, is_typing};

/// Hears every key as long as the page is there, wherever the focus is.
pub fn listen(app: App) {
    let typed = RefCell::default();
    hear("keydown", move |event| press(app, &event, &typed));
    // Somebody may work with a text of the page, or be asked something.
    let is_elsewhere =
        move |event: &Event| is_typing() || event.default_prevented() || app.overlays.peek().is_covering();
    let clipboard = |name, act: fn(App, &ClipboardEvent)| {
        hear(name, move |event: ClipboardEvent| {
            if !is_elsewhere(&event) {
                act(app, &event)
            }
        });
    };
    clipboard("paste", paste);
    clipboard("copy", |app, event| copy(app, event, "Ctrl+C"));
    clipboard("cut", |app, event| copy(app, event, "Ctrl+X"));
    hear("focusin", move |_: Event| begin_writing(app));
    // On Linux the middle button pastes what was selected last. That is meant for texts, not for turning a view.
    for name in ["mouseup", "auxclick"] {
        hear(name, |event: MouseEvent| {
            if event.button() == 1 && !is_text(event.target()) {
                event.prevent_default();
            }
        });
    }
}

/// Commands that every place to type in does by itself.
const FOR_TEXTS: [&str; 4] = ["select-all", "copy", "cut", "paste"];

/// The pressed keys as commands name them, for example `Ctrl+Shift+S`: by the sign that is typed, or, if nothing
/// `is_known` by that, by the place of the key. That is how other alphabets, a Mac with Option and keyboards that have
/// digits only with Shift reach the same commands.
pub fn keys_of(event: &Press, is_known: impl Fn(&str) -> bool) -> String {
    let (key, typed) = (event.key(), typed_keys(event));
    let is_letter = key.len() == 1 && key.bytes().all(|byte| byte.is_ascii_alphabetic());
    if is_letter || is_known(&typed) || event.get_modifier_state("AltGraph") {
        return typed;
    }
    let is_foreign = !key.is_ascii() || key == "Dead";
    let placed = placed_keys(event).filter(|keys| is_known(keys) || is_foreign);
    placed.unwrap_or(typed)
}

/// Named by the key in the place where it is on an English keyboard, if that is a letter or a digit.
fn placed_keys(event: &Press) -> Option<String> {
    let code = event.code();
    let key = code.strip_prefix("Key").or_else(|| code.strip_prefix("Digit"))?;
    // Where digits need Shift, it only types them.
    let is_shifted = event.shift_key() && !(code.starts_with("Digit") && event.key() == key);
    Some(held_keys(event, is_shifted) + key)
}

fn held_keys(event: &Press, is_shifted: bool) -> String {
    let held = [(event.ctrl_key() || event.meta_key(), "Ctrl+"), (event.alt_key(), "Alt+"), (is_shifted, "Shift+")];
    held.iter().filter(|(is_held, _)| *is_held).map(|(_, name)| *name).collect()
}

/// Named by what is typed.
fn typed_keys(event: &Press) -> String {
    let key = event.key();
    let control = event.ctrl_key() || event.meta_key();
    // The number block has arrows instead of digits while Shift is held.
    let digit = event.code().strip_prefix("Numpad").and_then(|digit| digit.parse::<u8>().ok());
    let key = match digit.filter(|_| control || event.alt_key() || key.parse::<u8>().is_ok()) {
        Some(digit) => format!("{NUMBER_BLOCK}{digit}"),
        None if key == " " => "Space".to_owned(),
        None if key.chars().count() == 1 => key.to_uppercase(),
        None => key,
    };
    // A sign like + needs Shift on some keyboards and not on others.
    let is_sign = key.chars().count() == 1 && !key.chars().all(char::is_alphanumeric);
    held_keys(event, event.shift_key() && !is_sign) + &key
}

/// Opens the search from everywhere.
const SEARCH: &str = "Ctrl+K";
/// What stands before a key of the number block.
const NUMBER_BLOCK: &str = "Num";

/// Three digits on the number block name the colour of what is added next, Escape forgets them.
fn type_colour(mut app: App, keys: &str, typed: &RefCell<TypedColour>) -> bool {
    if keys == "Escape" {
        return typed.borrow_mut().clear();
    }
    let digit = keys.strip_prefix(NUMBER_BLOCK).and_then(|key| key.parse::<u8>().ok()).filter(|digit| *digit < 10);
    let Some(digit) = digit else { return false };
    let code = typed.borrow_mut().press(char::from(b'0' + digit), app.editor.peek().palette());
    if let Some(code) = code {
        app.editor.write().colour = Colour::Code(code);
        app.say(format!("The next line gets colour {code}"));
    }
    true
}

/// Runs the command that belongs to the pressed keys, if there is one.
fn press(mut app: App, event: &Press, typed: &RefCell<TypedColour>) {
    let (is_covered, has_menu) = {
        let overlays = app.overlays.peek();
        (overlays.is_covering(), overlays.menu().is_some())
    };
    if is_covered || event.default_prevented() {
        return;
    }
    if has_menu && event.key() == "Escape" {
        return app.dismiss();
    }
    let keys = keys_of(event, |keys| keys == SEARCH || app.settings.peek().knows(keys));
    if keys == SEARCH {
        event.prevent_default();
        return app.show(Overlay::Search);
    }
    let field = focused().filter(|_| is_typing());
    if keys == "Escape" && field.is_some() && app.editor.peek().part().is_some_and(|part| part.trial().is_some()) {
        event.prevent_default();
        return app.run(command!("cancel"));
    }
    let is_function =
        keys.trim_start_matches("Shift+").strip_prefix('F').is_some_and(|number| number.parse::<u8>().is_ok());
    if field.is_some() && !(event.ctrl_key() || event.meta_key() || event.alt_key() || is_function) {
        return;
    }
    if keys == "Escape" && app.carried.peek().is_some() {
        app.carried.set(None);
        return app.editor.write().put_down(false);
    }
    if type_colour(app, &keys, typed) {
        return event.prevent_default();
    }
    let command = app.settings.peek().command(&keys, &app.editor.peek());
    if let Some(command) = command {
        if BY_BROWSER.contains(&(keys.as_str(), command.id)) || field.is_some() && FOR_TEXTS.contains(&command.id) {
            return;
        }
        event.prevent_default();
        // What is typed in a field counts only once it is left. The text is no field.
        let is_field = |field: &HtmlElement| !field.is_content_editable();
        if let Some(field) = field.filter(is_field) {
            let _ = field.blur().and_then(|()| field.focus());
        }
        app.run(command);
    }
}

/// Ends adding shapes by hand as soon as somebody goes on in the text.
fn begin_writing(mut app: App) {
    if page::has_focus("[contenteditable=true]") && app.viewing.peek().adding.is_some() {
        app.viewing.write().adding = None;
    }
}

/// Keys for which browsers have events of their own. Only those give the clipboard at once.
const BY_BROWSER: [(&str, &str); 3] = [("Ctrl+C", "copy"), ("Ctrl+X", "cut"), ("Ctrl+V", "paste")];

/// Gives what is selected in the part to other programs.
fn copy(app: App, event: &ClipboardEvent, keys: &str) {
    let command = app.settings.peek().command(keys, &app.editor.peek());
    let done = command.and_then(|command| app.begin(command));
    let Some(Done { request: Some(Request::Copy(text)), .. }) = done else { return };
    let given = event.clipboard_data().map(|data| data.set_data("text/plain", &text));
    if matches!(given, Some(Ok(()))) {
        event.prevent_default();
    }
}

/// Puts what was copied into the part: lines from any program, or else what was copied last here.
fn paste(mut app: App, event: &ClipboardEvent) {
    let text = event.clipboard_data().and_then(|data| data.get_data("text/plain").ok());
    match text.map(|text| Clip::read(&text)) {
        Some(Ok(clip)) => {
            app.change(|editor| editor.paste(&clip, &mut app.viewing.write()));
        }
        Some(Err(wrong @ (Unusable::Line(_) | Unusable::TooLong))) => app.say(wrong.to_string()),
        Some(Err(Unusable::Foreign)) | None => app.run(command!("paste")),
    }
}
