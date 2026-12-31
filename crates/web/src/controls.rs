use dioxus::html::geometry::ElementPoint;
use dioxus::prelude::*;
use web_sys::HtmlElement;

use crate::device::beside;
use crate::inputs::{Given, Input};
use crate::page;

/// A picture from `icons.svg`, in the colour of the text.
#[component]
pub fn Icon(name: String) -> Element {
    let icons = beside("icons.svg");
    rsx! {
        svg { class: "icon", "aria-hidden": "true",
            r#use { href: "{icons}#{name}" }
        }
    }
}

/// A button that is only a picture.
#[component]
pub fn IconButton(
    icon: String,
    label: String,
    #[props(default)] keys: String,
    #[props(default)] disabled: bool,
    onclick: EventHandler,
) -> Element {
    let title = if keys.is_empty() { label.clone() } else { format!("{label} ({keys})") };
    rsx! {
        button { class: "icon-button", r#type: "button", aria_label: label, title, disabled, onclick: move |_| onclick.call(()),
            Icon { name: icon }
        }
    }
}

/// A button with a picture and a word below it.
#[component]
pub fn ActionButton(
    icon: String,
    text: String,
    #[props(default)] hint: String,
    #[props(default)] disabled: bool,
    onclick: EventHandler,
) -> Element {
    rsx! {
        button { r#type: "button", title: hint, disabled, onclick: move |_| onclick.call(()),
            Icon { name: icon }
            "{text}"
        }
    }
}

/// Choices side by side. One of them is taken, or none if something else is.
#[component]
pub fn Tabs(
    label: String,
    names: Vec<String>,
    /// How many things wait there, where it matters.
    #[props(default)]
    counts: Vec<usize>,
    chosen: Option<usize>,
    onchoose: EventHandler<usize>,
) -> Element {
    rsx! {
        div { class: "tabs", role: "tablist", aria_label: label,
            for (at, name) in names.into_iter().enumerate() {
                button {
                    role: "tab",
                    r#type: "button",
                    class: if Some(at) == chosen { "on" },
                    aria_selected: Some(at) == chosen,
                    onclick: move |_| onchoose.call(at),
                    "{name}"
                    if let Some(count) = counts.get(at).filter(|count| **count > 0) {
                        sup { "{count}" }
                    }
                }
            }
        }
    }
}

/// A line of a list that can be pressed. A picture can be in it in place of an icon.
#[component]
pub fn Row(
    #[props(default)] icon: String,
    text: String,
    /// Whether the text is a name that somebody gave, which stays the same in every language.
    #[props(default)]
    is_name: bool,
    #[props(default)] note: String,
    #[props(default)] hint: String,
    #[props(default)] on: bool,
    onclick: EventHandler,
    #[props(extends = GlobalAttributes, extends = button)] attributes: Vec<Attribute>,
    children: Element,
) -> Element {
    rsx! {
        button {
            class: if on { "row on" } else { "row" },
            r#type: "button",
            title: hint,
            onclick: move |_| onclick.call(()),
            ..attributes,
            if !icon.is_empty() {
                Icon { name: icon }
            }
            {children}
            span { translate: is_name.then_some("no"), "{text}" }
            if !note.is_empty() {
                small { "{note}" }
            }
        }
    }
}

/// Yes or no.
#[component]
pub fn Switch(label: String, #[props(default)] help: String, on: bool, onchange: EventHandler<bool>) -> Element {
    rsx! {
        button {
            class: "switch",
            r#type: "button",
            role: "switch",
            title: help,
            aria_checked: on,
            onclick: move |_| onchange.call(!on),
            span { "{label}" }
            i {}
        }
    }
}

/// A place on a line between two values, without a name that can be seen.
#[component]
pub fn Range(
    label: String,
    value: f64,
    least: f64,
    most: f64,
    #[props(default = 1.0)] step: f64,
    onchange: EventHandler<String>,
) -> Element {
    // The browser counts steps from the least value, which would never give whole numbers from .01 on. So what it gives
    // can be a little less than that.
    let begin = (least / step).floor() * step;
    rsx! {
        input {
            r#type: "range",
            aria_label: label,
            min: begin,
            max: most,
            step,
            value,
            style: "--p: {100.0 * (value - begin) / (most - begin)}%",
            oninput: move |event| onchange.call(event.value()),
        }
    }
}

/// A value between two others, to be dragged.
#[component]
pub fn Slider(
    label: String,
    value: f64,
    least: f64,
    most: f64,
    #[props(default = 1.0)] step: f64,
    #[props(default)] unit: String,
    /// What is shown in place of the number.
    #[props(default)]
    shown: Option<String>,
    onchange: EventHandler<f64>,
) -> Element {
    let shown = shown.unwrap_or_else(|| format!("{value}{unit}"));
    rsx! {
        div { class: "field",
            label { "{label}" b { "{shown}" } }
            Range { label, value, least, most, step, onchange: move |value: String| value.parse().into_iter().for_each(|value| onchange.call(value)) }
        }
    }
}

/// One of several values, from a list that opens.
#[component]
pub fn Select(
    label: String,
    #[props(default)] help: String,
    options: Vec<[String; 2]>,
    #[props(default)] is_open: bool,
    value: String,
    onchange: EventHandler<String>,
) -> Element {
    rsx! {
        div { class: "field", title: help,
            label { "{label}" }
            Options { label, options, is_open, value, onchange }
        }
    }
}

/// The list of a [`Select`] alone.
#[component]
pub fn Options(
    label: String,
    /// Each value with its words.
    options: Vec<[String; 2]>,
    /// Whether any other text will do as well, which is then typed below.
    #[props(default)]
    is_open: bool,
    value: String,
    onchange: EventHandler<String>,
) -> Element {
    const OWN: &str = "Own text…";
    let mut is_own = use_signal(|| false);
    let is_known = options.iter().any(|[id, _]| *id == value);
    let types = is_open && (is_own() || !is_known);
    let chosen = if types { OWN.to_owned() } else { value.clone() };
    let choose = {
        let (options, chosen) = (options.clone(), chosen.clone());
        move |event: FormEvent| {
            let wanted = page::taken(&event, &chosen);
            let is_choice = !is_open || options.iter().any(|[id, _]| *id == wanted);
            is_own.set(!is_choice);
            if is_choice {
                onchange.call(wanted);
            }
        }
    };
    rsx! {
        div { class: "input wide",
            select { aria_label: "{label}", onchange: choose,
                // A value that nobody would choose today stays among them.
                if !is_known && !is_open {
                    option { value: "{value}", selected: true, "{value}" }
                }
                for [id, name] in options {
                    option { key: "{id}", value: "{id}", selected: id == chosen, "{name}" }
                }
                if is_open {
                    option { value: OWN, selected: types, {OWN} }
                }
            }
        }
        if types {
            Input { label: "{label}, own text", value, onchange: move |given: Given| onchange.call(given.text) }
        }
    }
}

/// How far a divider can be pulled out of its line, and how far it bends towards a pointer that only rests on it.
const PULLS: [f64; 2] = [22.0, 5.0];
/// How far a key moves a divider, in pixels.
const KEY_STEP: f64 = 16.0;

/// A line between two places that can be dragged, or moved with the arrow keys. It bends towards the pointer.
#[component]
pub fn Splitter(
    label: String,
    /// Whether it stands upright, between places side by side.
    #[props(default)]
    upright: bool,
    /// Where it is: the style of its element, which is 16 pixels wide.
    style: String,
    /// The size of the place that it changes, in pixels.
    value: f64,
    /// Whether that place becomes larger to the left or upwards.
    #[props(default)]
    reversed: bool,
    /// Gets the size that is wanted. What is possible is up to the place.
    onchange: EventHandler<f64>,
) -> Element {
    /// Where the pointer was and how large the place was when the drag began.
    #[derive(Clone, Copy)]
    struct Start {
        pointer: f64,
        value: f64,
    }
    let mut start = use_signal(|| None::<Start>);
    // How far along the line the pointer is, and how far the line is pulled to it.
    let mut bend = use_signal(|| None::<[f64; 2]>);
    let direction = if reversed { -1.0 } else { 1.0 };
    let across = move |x: f64, y: f64| if upright { x } else { y };
    let near = move |point: ElementPoint, most: f64| {
        let (along, off) = if upright { (point.y, point.x) } else { (point.x, point.y) };
        [along, ((off - 8.0) * 0.7).clamp(-most, most)]
    };
    let press = move |event: PointerEvent| {
        page::capture(&event);
        let point = event.client_coordinates();
        start.set(Some(Start { pointer: across(point.x, point.y), value }));
    };
    let moved = move |event: PointerEvent| {
        let most = PULLS[usize::from(start().is_none())];
        bend.set(Some(near(event.element_coordinates(), most)));
        if let Some(Start { pointer, value }) = start() {
            let point = event.client_coordinates();
            onchange.call(value + direction * (across(point.x, point.y) - pointer));
        }
    };
    let key = move |event: KeyboardEvent| {
        let step = match event.key() {
            Key::ArrowLeft if upright => -KEY_STEP,
            Key::ArrowRight if upright => KEY_STEP,
            Key::ArrowUp if !upright => -KEY_STEP,
            Key::ArrowDown if !upright => KEY_STEP,
            _ => return,
        };
        event.prevent_default();
        event.stop_propagation();
        onchange.call(value + direction * step);
    };
    let [at, pull] = bend().unwrap_or_default();
    let point = |along: f64, off: f64| {
        let (along, off) = (at + along, off + 8.0);
        if upright { format!("{off:.1} {along:.1}") } else { format!("{along:.1} {off:.1}") }
    };
    let curve = [(-70.0, 0.0), (-28.0, 0.0), (-28.0, pull), (0.0, pull), (28.0, pull), (28.0, 0.0), (70.0, 0.0)];
    let [from, a, b, middle, c, d, to] = curve.map(|(along, off)| point(along, off));
    let path = format!("M{from}C{a} {b} {middle}C{c} {d} {to}");
    let (x, y) = if upright { (6.0 + pull, at - 14.0) } else { (at - 14.0, 6.0 + pull) };
    let (width, height) = if upright { (4, 28) } else { (28, 4) };
    rsx! {
        div {
            class: if start().is_some() { "divider hot" } else { "divider" },
            class: if upright { "upright" },
            style,
            role: "separator",
            tabindex: 0,
            aria_label: label,
            aria_orientation: if upright { "vertical" } else { "horizontal" },
            aria_valuenow: "{value:.0}",
            onpointerdown: press,
            onpointermove: moved,
            onpointerup: move |_| {
                start.set(None);
                bend.set(None);
            },
            onpointercancel: move |_| start.set(None),
            onpointerleave: move |_| {
                if start().is_none() {
                    bend.set(None);
                }
            },
            onkeydown: key,
            if bend().is_some() {
                svg {
                    path { d: path }
                    rect { x, y, width, height, rx: 2 }
                }
            }
        }
    }
}

/// What stands in a list in which nothing was found.
#[component]
pub fn NothingFound() -> Element {
    rsx! { p { class: "note", role: "status", "Nothing found" } }
}

/// A field that finds something in a list.
#[component]
pub fn SearchField(
    #[props(default = "Search".into())] label: String,
    hint: String,
    /// What is typed.
    words: Signal<String>,
    #[props(default)] takes_focus: bool,
) -> Element {
    rsx! {
        div { class: "input wide find",
            Icon { name: "search" }
            input {
                aria_label: label,
                placeholder: hint,
                r#type: "search",
                value: "{words}",
                onmounted: move |event| async move {
                    if takes_focus {
                        drop(event.set_focus(true).await);
                    }
                },
                oninput: move |event| words.set(event.value()),
            }
        }
    }
}

/// Lets the arrows up and down go through the rows of a list.
pub fn walk_rows(event: KeyboardEvent) {
    let (is_up, is_down) = (event.key() == Key::ArrowUp, event.key() == Key::ArrowDown);
    if !is_up && !is_down {
        return;
    }
    event.prevent_default();
    event.stop_propagation();
    let Some(focused) = page::focused().and_then(|focused| focused.closest(".row, .with-button").ok()?) else { return };
    let Some(list) = focused.closest("[role=group], [role=menu]").ok().flatten() else { return };
    let rows: Vec<HtmlElement> = page::all(&list, ".row:not(:disabled)");
    let Some(at) = rows.iter().position(|row| focused.contains(Some(row))) else { return };
    let next = if is_down { rows.get(at + 1) } else { at.checked_sub(1).and_then(|at| rows.get(at)) };
    if let Some(next) = next {
        // It only fails for things that aren't on the page.
        let _ = next.focus();
    }
}
