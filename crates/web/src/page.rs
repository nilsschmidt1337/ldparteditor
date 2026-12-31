//! What is on the page and what happens to it, as the browser has it.

use dioxus::html::geometry::WheelDelta;
use dioxus::prelude::*;
use dioxus::web::WebEventExt;
use js_sys::Reflect;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::Closure;
use web_sys::{Element as Node, EventTarget, HtmlElement, ScrollIntoViewOptions, ScrollLogicalPosition};

/// Everything that keys go into.
const TEXTS: &str = "input, textarea, select, [contenteditable=true]";

/// The first element that a selector finds.
pub fn find<T: JsCast>(selector: &str) -> Option<T> {
    web_sys::window()?.document()?.query_selector(selector).ok()??.dyn_into().ok()
}

/// All elements in another one that a selector finds.
pub fn all<T: JsCast>(within: &Node, selector: &str) -> Vec<T> {
    let found = within.query_selector_all(selector).ok();
    found.iter().flat_map(|found| (0..found.length()).filter_map(|at| found.item(at)?.dyn_into().ok())).collect()
}

/// Rolls what is around an element until it can be seen, and nothing if it can be already.
pub fn show(selector: &str) {
    if let Some(element) = find::<Node>(selector) {
        let options = ScrollIntoViewOptions::new();
        options.set_block(ScrollLogicalPosition::Nearest);
        options.set_inline(ScrollLogicalPosition::Nearest);
        element.scroll_into_view_with_scroll_into_view_options(&options);
    }
}

/// Where the keys go.
pub fn focused() -> Option<HtmlElement> {
    web_sys::window()?.document()?.active_element()?.dyn_into().ok()
}

/// Whether the focus is on something that a selector matches.
pub fn has_focus(selector: &str) -> bool {
    focused().is_some_and(|element| element.matches(selector).unwrap_or(false))
}

/// Whether keys go into some text.
pub fn is_typing() -> bool {
    has_focus(TEXTS)
}

/// The element that an event is about, or the one around it, that a selector matches.
pub fn around(target: Option<EventTarget>, selector: &str) -> Option<Node> {
    target?.dyn_into::<Node>().ok()?.closest(selector).ok()?
}

/// Whether somebody can write in what an event is about.
pub fn is_text(target: Option<EventTarget>) -> bool {
    around(target, TEXTS).is_some()
}

/// What an event is about.
pub fn target<T: JsCast, D>(event: &Event<D>) -> Option<T>
where
    D: WebEventExt<WebEvent: AsRef<web_sys::Event>>,
{
    event.try_as_web_event()?.as_ref().target()?.dyn_into().ok()
}

/// What somebody chose or typed in a field. The field goes back to `shown`: only what becomes of the value says what is
/// shown from now on, also if nothing does.
pub fn taken(event: &Event<FormData>, shown: &str) -> String {
    let wanted = event.value();
    if let Some(field) = target::<Node, _>(event) {
        // It only fails for things that are no objects.
        let _ = Reflect::set(&field, &"value".into(), &shown.into());
    }
    wanted
}

/// An element that is on the page from now on.
pub fn mounted<T: JsCast>(event: &Event<MountedData>) -> Option<T> {
    event.try_as_web_event()?.dyn_into().ok()
}

/// How many pixels browsers usually give for one notch of a wheel.
const NOTCH: f64 = 100.0;

/// How far a wheel turned to the right and down, in pixels. Some browsers count in lines or pages.
fn turned(event: &WheelEvent) -> [f64; 2] {
    let step = match event.delta() {
        WheelDelta::Pixels(_) => 1.0,
        WheelDelta::Lines(_) => NOTCH / 3.0,
        WheelDelta::Pages(_) => NOTCH,
    };
    let delta = event.delta().strip_units();
    [delta.x, delta.y].map(|delta| delta * step)
}

/// How far a wheel turned down, in pixels.
pub fn rolled(event: &WheelEvent) -> f64 {
    turned(event)[1]
}

/// How many notches a wheel turned towards the user. With Shift, some browsers say that it turned to the side.
pub fn notches(event: &WheelEvent) -> f64 {
    let (name, pixels) = match turned(event) {
        [right, 0.0] if event.modifiers().shift() => ("wheelDeltaX", right),
        [_, down] => ("wheelDeltaY", down),
    };
    // Every browser gives another number of pixels for a notch, but all say 120 here. For fingers it is three times the
    // pixels instead.
    let raw = event.try_as_web_event().and_then(|event| js_sys::Reflect::get(&event, &name.into()).ok()?.as_f64());
    match raw {
        Some(raw) if raw != 0.0 && (raw + 3.0 * pixels).abs() > 1.0 => -raw / 120.0,
        _ => pixels / NOTCH,
    }
}

/// How many times in a row a button was pressed at the same place, with this time.
pub fn presses(event: &MouseEvent) -> i32 {
    event.try_as_web_event().map_or(1, |event| event.detail())
}

/// Lets an element hear a pointer that is pressed on it even outside of it.
pub fn capture(event: &PointerEvent) {
    if let Some(element) = target::<Node, _>(event) {
        // Without it, only moves outside of the element are missed.
        let _ = element.set_pointer_capture(event.pointer_id());
    }
}

/// Lets a pointer that was pressed on an element reach others.
pub fn release(event: &PointerEvent) {
    if let Some(element) = target::<Node, _>(event).filter(|element| element.has_pointer_capture(event.pointer_id())) {
        let _ = element.release_pointer_capture(event.pointer_id());
    }
}

/// Hears something that happens to the whole window, as long as it is there.
pub fn hear<E: JsCast + 'static>(name: &str, act: impl Fn(E) + 'static) {
    if let Some(window) = web_sys::window() {
        hear_at(&window, name, act);
    }
}

/// Hears something that happens to a part of the page, as long as that is there.
pub fn hear_at<E: JsCast + 'static>(target: &EventTarget, name: &str, act: impl Fn(E) + 'static) {
    let act = Closure::<dyn Fn(web_sys::Event)>::new(move |event: web_sys::Event| act(event.unchecked_into()));
    // It only fails for things that are no functions.
    let _ = target.add_event_listener_with_callback(name, act.into_js_value().unchecked_ref());
}

/// Does something right before the browser draws the page the next time. It gets the time in milliseconds.
pub fn next_frame(act: impl FnOnce(f64) + 'static) {
    if let Some(window) = web_sys::window() {
        let _ = window.request_animation_frame(Closure::once_into_js(act).unchecked_ref());
    }
}

/// Does something after so many milliseconds.
pub fn later(milliseconds: f64, act: impl FnOnce() + 'static) {
    if let Some(window) = web_sys::window() {
        let act = Closure::once_into_js(act);
        // Longer times than this are none for a browser.
        let time = milliseconds.clamp(0.0, f64::from(i32::MAX)) as i32;
        let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(act.unchecked_ref(), time);
    }
}

/// How many pixels a `rem` takes: 16, unless somebody has chosen a larger or smaller font in the browser.
pub fn rem() -> f64 {
    let style = || web_sys::window()?.get_computed_style(&find("html")?).ok()?;
    let size =
        style().and_then(|style| style.get_property_value("font-size").ok()?.trim_end_matches("px").parse().ok());
    size.unwrap_or(16.0)
}

/// How wide and high the page is.
pub fn size() -> Option<[f64; 2]> {
    let window = web_sys::window()?;
    Some([window.inner_width().ok()?.as_f64()?, window.inner_height().ok()?.as_f64()?])
}

/// What the address of the page says behind a name, for example `?open=parts/3001.dat`.
pub fn addressed(name: &str) -> Option<String> {
    let words = web_sys::window()?.location().search().ok()?;
    web_sys::UrlSearchParams::new_with_str(&words).ok()?.get(name)
}

/// The answer to a media query, which can change.
pub fn media(query: &str) -> Option<web_sys::MediaQueryList> {
    web_sys::window()?.match_media(query).ok()?
}

/// Whether a media query is true now.
pub fn matches(query: &str) -> bool {
    media(query).is_some_and(|query| query.matches())
}
