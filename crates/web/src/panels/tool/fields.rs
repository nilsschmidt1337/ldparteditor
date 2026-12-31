use decimal::Decimal;
use dioxus::prelude::*;
use editor::{read_colour, seen_from};
use ldraw::{Colour, Point};
use tools::{Axes, Field, Kind, Meant, SettingValue, Setup, Unit, direction, spherical, typed};

use crate::app::{App, use_app, use_viewing};
use crate::controls::{IconButton, Range, Row, Select, Switch, Tabs};
use crate::inputs::{AXES, Given, Grab, Input, Numbers};
use crate::panels::colours::{Swatches, chip, name};
use crate::panels::tool::fonts::FontField;
use crate::popover::{Menu, MenuButton};

/// A slider has a place for every number up to here.
const SLIDES: u32 = 100;

/// The settings of a tool or a command that count now.
#[component]
pub fn Fields(
    fields: &'static [Field],
    setup: Setup,
    /// Gets the name of a setting and its new value.
    onchange: EventHandler<(&'static str, String)>,
) -> Element {
    // The angle that is shown as a picture is the one that somebody has changed last.
    let mut last = use_signal(|| None::<&'static str>);
    let fields = fields.iter().filter(|field| field.counts(fields, &setup));
    let bends = fields.clone().filter(|field| is_bend(&field.kind)).collect::<Vec<_>>();
    let shown = bends.iter().find(|field| Some(field.id) == last()).or(bends.last()).map(|field| field.id);
    let value = |id: &str| setup.get(id).cloned().unwrap_or_default();
    rsx! {
        if let Some(shown) = shown {
            Hinge { degrees: value(shown).parse::<Decimal>().map_or(0.0, Decimal::to_f64) }
        }
        for field in fields {
            Setting {
                key: "{field.id}",
                field: *field,
                value: value(field.id),
                live: true,
                onchange: move |value| {
                    last.set(Some(field.id));
                    onchange.call((field.id, value));
                },
            }
        }
    }
}

/// Whether it is the angle between two surfaces.
fn is_bend(kind: &Kind) -> bool {
    let straight = Decimal::new(180, 0);
    matches!(kind, Kind::Number { least, most, unit: Unit::Angle } if !least.is_negative() && *most <= straight)
}

/// Two surfaces that meet at an angle.
#[component]
fn Hinge(degrees: f64) -> Element {
    let (sin, cos) = degrees.to_radians().sin_cos();
    let (x, y) = (84.0 + 58.0 * cos, 22.0 + 58.0 * sin * 0.62);
    rsx! {
        svg { class: "hinge", "viewBox": "0 0 208 72", "aria-hidden": "true",
            path { d: "M26 22h58l14 14H40z" }
            path { d: "M84 22 {x:.1} {y:.1}l14 14L98 36z" }
            path { class: "edge", d: "M84 22l14 14" }
        }
    }
}

/// Changes a setting of the tool that is tried.
pub fn set(mut app: App, field: &str, value: String) {
    let mut viewing = app.viewing.peek().clone();
    if app.change(|editor| editor.set(&mut viewing, field, value)).is_some() {
        app.viewing.set(viewing);
    }
}

/// A value that a tool, a command or the settings ask for, with its name.
#[component]
pub fn Setting(
    field: Field,
    value: String,
    /// Whether `onchange` is told about every letter, for something that isn't real yet.
    #[props(default)]
    live: bool,
    onchange: EventHandler<String>,
) -> Element {
    let set = move |value: String| onchange.call(value);
    let give = move |given: Given| set(given.text);
    let Field { label, help, kind, .. } = field;
    match kind {
        Kind::Switch => rsx! {
            Switch { label, help, on: value == "true", onchange: move |on: bool| set(on.to_string()) }
        },
        Kind::Choice(choices)
            if choices.len() > 1 && choices.iter().map(|choice| choice.label.len()).sum::<usize>() <= 24 =>
        {
            rsx! {
                div { class: "field", title: help,
                    label { "{label}" }
                    Tabs {
                        label,
                        names: choices.iter().map(|choice| choice.label.to_owned()).collect::<Vec<_>>(),
                        chosen: choices.iter().position(|choice| choice.id == value),
                        onchoose: move |at: usize| set(choices[at].id.to_owned()),
                    }
                }
            }
        }
        Kind::Choice(choices) | Kind::Suggested(choices) => rsx! {
            Select {
                label,
                help,
                is_open: matches!(kind, Kind::Suggested(_)),
                options: choices.iter().map(|choice| [choice.id.to_owned(), choice.label.to_owned()]).collect::<Vec<_>>(),
                value,
                onchange: set,
            }
        },
        Kind::Number { .. } | Kind::Whole { .. } => rsx! { OneNumber { field, value, live, onchange: set } },
        Kind::Text | Kind::Colours => rsx! {
            div { class: "field", title: help,
                label { "{label}" }
                Input { label, value, live, onchange: give }
            }
        },
        Kind::Font => rsx! { FontField { label, help, value, onchange: set } },
        Kind::Axes => rsx! { SomeAxes { label, help, value, onchange: set } },
        Kind::Colour => rsx! { OneColour { field, value } },
        Kind::Point(meant) => rsx! {
            div { class: "field", title: help,
                div { class: "beside",
                    label { "{label}" }
                    Offers { field }
                }
                Three { label, value: value.clone(), meant, onchange: set }
                if meant == Meant::Direction {
                    Spherical { label, value, onchange: set }
                }
            }
        },
        Kind::Frame => rsx! { Origin { field, value, onchange: set } },
        Kind::View => rsx! {
            div { class: "field", title: help,
                div { class: "beside",
                    label { "{label}" }
                    MenuButton { menu: Menu::Offers(field.id), text: seen_from(&value) }
                }
            }
        },
        Kind::Segment => rsx! {
            div { class: "field", title: help,
                div { class: "beside",
                    label { "{label}" }
                    if value.is_empty() {
                        small { "None" }
                    } else {
                        IconButton { icon: "delete", label: "Take none", onclick: move |()| set(String::new()) }
                    }
                    Offers { field }
                }
                if !value.is_empty() {
                    Three { label, value: value.clone(), onchange: set }
                    Three { label, value, first: 3, onchange: set }
                }
            }
        },
    }
}

/// A number beside its name, with a slider if all that it can be is close together.
#[component]
fn OneNumber(field: Field, value: String, live: bool, onchange: EventHandler<String>) -> Element {
    let grid = use_viewing(|viewing| viewing.snap.steps().shift);
    let step = grid();
    let Field { label, help, kind, .. } = field;
    let give = move |given: Given| onchange.call(given.text);
    let (unit, slides) = match kind {
        Kind::Number { unit: Unit::Angle, .. } => ("°", is_bend(&kind)),
        Kind::Number { unit: Unit::Percent, .. } => ("%", true),
        Kind::Whole { least, most } => ("", most - least <= SLIDES),
        _ => ("", false),
    };
    let slide = move |value: String| typed(&value, &kind, true).into_iter().for_each(|value| onchange.call(value));
    let range = kind.limits().filter(|_| slides).map(|limits| limits.map(Decimal::to_f64));
    rsx! {
        div { class: "field", title: help,
            div { class: "beside",
                Grab { value: value.clone(), kind, step, onchange: give, "{label}" }
                Input { label, value: value.clone(), step, kind, unit, live, onchange: give }
            }
            if let Some([least, most]) = range {
                Range { label, value: value.parse().map_or(0.0, Decimal::to_f64), least, most, onchange: slide }
            }
        }
    }
}

/// Three of the numbers in a value, along the axes.
#[component]
fn Three(
    label: String,
    value: String,
    /// Where they begin.
    #[props(default)]
    first: usize,
    #[props(default = Meant::Place)] meant: Meant,
    onchange: EventHandler<String>,
) -> Element {
    let steps = use_viewing(|viewing| viewing.snap.steps().clone());
    let step = match meant {
        Meant::Factor => steps.read().scale,
        Meant::Direction => Decimal::new(1, 1),
        _ => steps.read().shift,
    };
    let numbers = value.split_whitespace().map(str::to_owned).collect::<Vec<_>>();
    let values = [0, 1, 2].map(|at| numbers.get(first + at).cloned().unwrap_or_default()).to_vec();
    let change = move |(at, given): (usize, Given)| {
        let mut numbers = numbers.clone();
        if let Some(old) = numbers.get_mut(first + at) {
            *old = given.text;
        }
        onchange.call(numbers.join(" "));
    };
    rsx! { Numbers { label, values, step, live: true, onchange: change } }
}

/// A direction as its length, its angle from the z axis and its angle around it.
#[component]
fn Spherical(label: String, value: String, onchange: EventHandler<String>) -> Element {
    let around = Point::read(&value, &Kind::Point(Meant::Direction)).map(spherical).unwrap_or_default();
    let change = move |(at, given): (usize, Given)| {
        let mut around = around;
        if let Some(number) = given.number() {
            around[at] = number;
            onchange.call(direction(around).write());
        }
    };
    rsx! {
        Numbers {
            label: "{label},",
            axes: &["r", "θ", "φ"],
            names: &["length", "angle from Z", "angle around Z"],
            values: around.map(|number| number.to_string()).to_vec(),
            step: Decimal::ONE,
            live: true,
            onchange: change,
        }
    }
}

/// Which axes count.
#[component]
fn SomeAxes(label: String, help: String, value: String, onchange: EventHandler<String>) -> Element {
    let Axes(marked) = Axes::read(&value, &Kind::Axes).unwrap_or(Axes::NONE);
    rsx! {
        div { class: "field", title: help,
            div { class: "beside",
                label { "{label}" }
                div { class: "toggles", role: "group", aria_label: label,
                    for (at, axis) in AXES.iter().copied().enumerate() {
                        button {
                            key: "{axis}",
                            r#type: "button",
                            class: "axis {axis.to_lowercase()}",
                            aria_label: axis,
                            aria_pressed: marked[at],
                            onclick: move |_| {
                                let mut marked = marked;
                                marked[at] = !marked[at];
                                onchange.call(Axes(marked).write());
                            },
                            "{axis}"
                        }
                    }
                }
            }
        }
    }
}

/// Where an origin is, and whose axes count.
#[component]
fn Origin(field: Field, value: String, onchange: EventHandler<String>) -> Element {
    let app = use_app();
    let offers = app.editor.read().offers(&app.viewing.read(), &field);
    rsx! {
        div { class: "field", title: field.help,
            label { "{field.label}" }
            Tabs {
                label: field.label,
                names: offers.iter().map(|offer| offer.from.to_owned()).collect::<Vec<_>>(),
                chosen: offers.iter().position(|offer| offer.value == value),
                onchoose: move |at: usize| onchange.call(offers[at].value.clone()),
            }
            Three { label: field.label, value, onchange }
        }
    }
}

/// What can be put into a field from around: at once if it is one thing, else from a menu.
#[component]
fn Offers(field: Field) -> Element {
    let app = use_app();
    if tried(app, field.id).is_none() {
        return rsx! {};
    }
    let offers = app.editor.read().offers(&app.viewing.read(), &field);
    match &offers[..] {
        [] => rsx! {},
        [offer] if !is_place(&field.kind) => {
            let value = offer.value.clone();
            rsx! {
                IconButton { icon: "take", label: offer.from, onclick: move |()| set(app, field.id, value.clone()) }
            }
        }
        _ => rsx! { MenuButton { menu: Menu::Offers(field.id), icon: "take" } },
    }
}

/// Whether the handles can be put there.
const fn is_place(kind: &Kind) -> bool {
    matches!(kind, Kind::Point(Meant::Place | Meant::PlaceIn { .. }))
}

/// The field with this name of the tool that is tried.
fn tried(app: App, field: &str) -> Option<Field> {
    let editor = app.editor.read();
    editor.part()?.trial()?.tool.fields.iter().find(|other| other.id == field).copied()
}

/// What can be put into a field, and where its place can go.
#[component]
pub fn OffersMenu(field: &'static str) -> Element {
    let app = use_app();
    let Some(field) = tried(app, field) else { return rsx! {} };
    rsx! {
        for offer in app.editor.read().offers(&app.viewing.read(), &field) {
            Row {
                key: "{offer.from}",
                text: offer.from,
                onclick: move |()| {
                    app.dismiss();
                    set(app, field.id, offer.value.clone());
                },
            }
        }
        if is_place(&field.kind) {
            hr {}
            Row {
                text: "Put the handles here",
                onclick: move |()| {
                    app.dismiss();
                    app.change(|editor| {
                        let mut pivot = editor.pivot();
                        pivot.offset = editor.place_in(&field).unwrap_or(pivot.offset);
                        editor.set_pivot(Some(pivot))
                    });
                },
            }
        }
    }
}

#[component]
fn OneColour(field: Field, value: String) -> Element {
    let app = use_app();
    let colour = Colour::parse(&value).unwrap_or(Colour::MAIN);
    let main = use_viewing(|viewing| viewing.main);
    let editor = app.editor.read();
    let palette = editor.palette();
    rsx! {
        div { class: "field", title: field.help,
            div { class: "beside",
                label { "{field.label}" }
                MenuButton { menu: Menu::Colour(field.id), text: name(palette, colour),
                    i { class: "chip", style: chip(palette, colour, main()) }
                }
            }
        }
    }
}

/// The colours a field can have.
#[component]
pub fn ColourMenu(field: &'static str) -> Element {
    let app = use_app();
    let editor = app.editor.read();
    let trial = editor.part().and_then(|part| part.trial());
    let value = trial.and_then(|trial| trial.setup.get(field)).cloned().unwrap_or_default();
    let choose = move |colour: Colour| {
        app.dismiss();
        set(app, field, colour.write());
    };
    rsx! {
        Swatches { chosen: Colour::parse(&value), follows: true, onchoose: choose }
        h3 { "Any other" }
        div { class: "field",
            Input {
                label: "Number of a colour, or 0x2 with red, green and blue",
                value,
                onchange: move |given: Given| set(app, field, read_colour(&given.text).map_or(given.text, |colour| colour.write())),
            }
        }
    }
}
