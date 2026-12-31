use decimal::Decimal;
use dioxus::prelude::*;
use editor::{Command, Editor, Group, TextSide, Viewing, command, commands};
use ldraw::primitive::Quality;
use tools::adding::Rules;
use tools::measure::Lengths;
use tools::{SnapSize, SnapValue};
use viewport::{Layout, ViewCount, Viewpoint};
use web_sys::HtmlCanvasElement;

use super::canvas::{Canvas, Sample};
use crate::app::{use_app, use_viewing};
use crate::controls::{ActionButton, IconButton, Row, Switch};
use crate::inputs::Number;
use crate::overlays::Overlay;
use crate::page;
use crate::popover::Menu;

/// Rows of commands in a menu. Those that switch something stay open and show whether it is on. `plain` is a part of
/// their titles that goes without saying here.
#[component]
pub fn Commands(commands: Vec<Command>, #[props(default)] plain: &'static str) -> Element {
    let title = |command: &Command| capital(&command.title.replacen(plain, "", 1));
    let app = use_app();
    let viewing = app.viewing.read();
    rsx! {
        for command in commands {
            match command.is_on(&viewing) {
                Some(on) => rsx! {
                    Switch { key: "{command.id}", label: title(&command), on, onchange: move |_| app.run(command) }
                },
                None => rsx! {
                    Row {
                        key: "{command.id}",
                        text: title(&command),
                        hint: command.title,
                        note: app.settings.read().keys(&command).first().copied().unwrap_or_default().to_owned(),
                        onclick: move |()| app.choose_command(command),
                    }
                },
            }
        }
    }
}

/// Everything about one view.
#[component]
pub fn ViewMenu(eye: usize) -> Element {
    let mut app = use_app();
    // The commands belong to the view that was used last.
    use_hook(|| {
        app.viewing.write().enter(eye);
    });
    let now = use_viewing(|viewing| Viewpoint::of(&viewing.eye().camera).map(Viewpoint::name));
    rsx! {
        for (viewpoint, name) in Viewpoint::NAMED {
            Row {
                key: "{name}",
                text: name,
                on: now() == Some(name),
                onclick: move |()| {
                    app.dismiss();
                    app.viewing.write().travel(|viewing| viewing.look_from(viewpoint));
                },
            }
        }
        hr {}
        Commands { commands: commands!["fit-view", "lock-direction", "keep-part", "share-position", "share-zoom"].to_vec() }
        hr {}
        Commands { commands: commands!["split-beside", "split-below", "turn-split", "close-view"].to_vec() }
    }
}

/// The icon of an arrangement that one can choose, if it is one.
pub fn arrangement(viewing: &Viewing) -> Option<&'static str> {
    let is = |count| viewing.layout == Layout::even(count);
    match viewing.places.text_side {
        _ if is(ViewCount::One) => Some("view-1"),
        _ if is(ViewCount::Two) => Some("view-2"),
        _ if !is(ViewCount::Four) => None,
        TextSide::Below => Some("view-4"),
        TextSide::Left | TextSide::Right => Some("view-classic"),
    }
}

/// How the views and the text share the page.
#[component]
pub fn LayoutMenu() -> Element {
    let mut app = use_app();
    let now = use_viewing(arrangement);
    let settings = app.settings.read();
    let layouts = [
        ("view-1", command!("one-view"), ""),
        ("view-2", command!("two-views"), ""),
        ("view-4", command!("four-views"), ""),
        ("view-classic", command!("four-views-text-beside"), "as before"),
    ];
    rsx! {
        for (icon, command, note) in layouts {
            Row {
                key: "{icon}",
                icon,
                text: command.title,
                note,
                on: now() == Some(icon),
                onclick: move |()| app.choose_command(command),
            }
        }
        for (at, layout) in settings.layouts.iter().enumerate() {
            div { key: "{layout.name}", class: "row saved",
                button {
                    translate: "no",
                    onclick: move |_| {
                        let layout = app.settings.peek().layouts.get(at).cloned();
                        app.dismiss();
                        if let Some(layout) = layout {
                            app.viewing.write().arrange_like(&layout.viewing);
                        }
                    },
                    "{layout.name}"
                }
                IconButton {
                    icon: "delete",
                    label: "Forget {layout.name}",
                    onclick: move |()| drop(app.settings.write().layouts.remove(at)),
                }
            }
        }
        Row { icon: "save", text: "Save this layout", onclick: move |()| app.choose_command(command!("save-layout")) }
    }
}

/// What the view that was used last shows, with small pictures of the part.
#[component]
pub fn DisplayMenu() -> Element {
    let mut app = use_app();
    let width = use_viewing(|viewing| viewing.line_width);
    let finer = use_viewing(|viewing| viewing.is_finer);
    let quality = use_viewing(|viewing| viewing.quality);
    let unit = use_viewing(|viewing| viewing.unit);
    let grid = USUAL_GRID * unit().per_ldu();
    let display = use_viewing(|viewing| viewing.eye().display.clone());
    let shown = display.read();
    rsx! {
        Modes { title: "Faces", kind: "faces-" }
        Modes { title: "Lines", kind: "lines-" }
        Number {
            label: "Width of the lines",
            note: "pixels",
            value: decimal(width().into()),
            step: Decimal::new(5, 1),
            onchange: move |(value, _): (Decimal, _)| {
                app.viewing.write().line_width = (value.to_f64() as f32).clamp(0.0, Viewing::WIDEST);
            },
        }
        h3 { "Also show" }
        div { class: "two",
            // Only what is on or off: other commands begin like this too, such as the one that shows everything again.
            for (command, on) in commands()
                .filter(|command| command.id.starts_with("show-"))
                .filter_map(|command| Some((command, command.is_on(&app.viewing.read())?)))
            {
                Switch {
                    key: "{command.id}",
                    label: command.title,
                    on,
                    onchange: move |_| app.run(command),
                }
            }
        }
        if finer() {
            Number {
                label: "Edges of a circle",
                note: "8 to 96",
                value: whole(quality().edges()),
                step: whole(Quality::STEP),
                onchange: move |(value, _): (Decimal, _)| {
                    let [least, most] = Quality::RANGE.map(whole);
                    app.viewing.write().quality = Quality::new(value.clamp(least, most).to_f64() as u32);
                },
            }
        }
        if shown.grid {
            Number {
                label: "Distance in the grid",
                note: "{unit().name()} at 1 % to 10 %",
                value: decimal(shown.grid_scale * grid),
                step: Decimal::ONE,
                onchange: move |(value, _)| {
                    let scale = between(value, 0, 1_000) / grid;
                    app.viewing.write().eye_mut().display.grid_scale = scale.max(0.1);
                },
            }
        }
        Row {
            icon: "colour",
            text: "Colours of the views and the text",
            onclick: move |()| {
                let popover = match app.overlays.peek().top() {
                    Some(Overlay::Popover(popover)) => Some(popover.then(Menu::Tones)),
                    _ => None,
                };
                app.show_menu(popover);
            },
        }
    }
}

fn whole(value: u32) -> Decimal {
    Decimal::new(value.into(), 0)
}

/// How far the lines of the grid are apart if nobody changes it, in units of a part.
const USUAL_GRID: f64 = 50.0;

fn between(value: Decimal, least: i32, most: i32) -> f64 {
    value.clamp(least.into(), most.into()).to_f64()
}

/// A number for people, without traces of rounding.
fn decimal(value: f64) -> Decimal {
    Decimal::from_f64(value).round_places(4).stripped()
}

/// How large a small picture is, in pixels of the screen.
const SAMPLE: [u32; 2] = [144, 108];

/// The look that depends on what the part says about its surfaces.
const STANDARD: &str = "faces-real";

/// Ways to draw the part, whose commands begin with `kind`, each with a small picture of it.
#[component]
fn Modes(title: &'static str, kind: &'static str) -> Element {
    let mut app = use_app();
    let canvas = use_context::<Canvas>();
    let modes = move || commands().filter(move |command| command.id.starts_with(kind));
    let mut places = use_signal(|| vec![None::<HtmlCanvasElement>; modes().count()]);
    // Turning the part turns the small pictures too.
    use_effect(move || {
        drop(app.editor.read());
        let viewing = app.viewing.read();
        let places = places.read();
        // How a part is shown doesn't depend on which one it is.
        let mut nothing = Editor::new();
        let samples = places.iter().zip(modes()).filter_map(|(place, mode)| {
            let mut viewing = viewing.clone();
            viewing.eye_mut().display.floor = false;
            nothing.run(&mut viewing, mode.id).ok()?;
            Some(Sample { canvas: place.clone()?, viewing })
        });
        canvas.sample(samples.collect());
    });
    let [width, height] = SAMPLE;
    rsx! {
        h3 { "{title}" }
        div { class: "modes",
            for (at, mode) in modes().enumerate() {
                button {
                    key: "{mode.id}",
                    class: if mode.is_on(&app.viewing.read()) == Some(true) { "on" },
                    aria_pressed: mode.is_on(&app.viewing.read()),
                    onclick: move |_| {
                        app.run(mode);
                        if mode.id == STANDARD && !app.settings.peek().knows_standard {
                            app.say("Surfaces only look right here if the part says 0 BFC CERTIFY");
                            app.settings.write().knows_standard = true;
                        }
                    },
                    canvas {
                        width,
                        height,
                        onmounted: move |event| places.write()[at] = page::mounted(&event),
                    }
                    {mode.title.split_once(": ").map(|(_, name)| capital(name))}
                }
            }
        }
    }
}

fn capital(words: &str) -> String {
    let mut letters = words.chars();
    letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default()
}

/// A part of a menu: what stands above it, how its commands begin that this can be left out, and their ids. An id that
/// ends in `-` stands for all commands that begin with it.
type Section = (&'static str, &'static str, &'static [&'static str]);

/// These sections, if there is a command for everything in them. Or else it doesn't compile.
const fn checked<const N: usize>(sections: [Section; N]) -> [Section; N] {
    let mut section = 0;
    while section < N {
        let (_, _, names) = sections[section];
        let mut at = 0;
        while at < names.len() {
            Command::known(names[at]);
            at += 1;
        }
        section += 1;
    }
    sections
}

/// What the pointer can take, and how a selection grows.
#[component]
pub fn SelectMenu() -> Element {
    const SECTIONS: &[Section] = &checked([
        ("The pointer takes", " can be selected", &["select-kind-", "select-through"]),
        ("", "", &["select-any-kind", "select-no-kind"]),
        (
            "Select",
            "Select ",
            &["select-all", "select-shown", "select-inverse", "select-nothing", "select-isolated", "select-point"],
        ),
        ("What is like the selection", "Select ", &["select-same-", "take-colour"]),
        (
            "What is beside the selection",
            "Select ",
            &["select-touching", "select-connected", "select-alike", "select-only-colour", "select-options"],
        ),
        ("Hide", "", &["hide", "show-selected", "show-only", "show-until", "show-all"]),
    ]);
    rsx! { Sections { group: Group::Select, sections: SECTIONS } }
}

/// Where the handles are, which way they point, and what the arrow keys do.
#[component]
pub fn HandlesMenu() -> Element {
    const SECTIONS: &[Section] = &checked([
        ("", "", &["act-all", "handles-follow", "global-axes", "move-neighbours"]),
        (
            "Move the handles",
            "Handles ",
            &[
                "handles-to-middle",
                "handles-to-origin",
                "handles-to-point",
                "handles-to-edge",
                "handles-to-face",
                "handles-to-subpart",
            ],
        ),
        (
            "Turn the handles",
            "Turn the handles ",
            &["handles-to-axes", "handles-like-", "handles-toward-", "reverse-", "swap-"],
        ),
        ("Arrow keys", "Arrow keys ", &["step-x", "step-y", "step-z", "step-xy", "step-xz", "step-yz", "step-xyz"]),
        ("Subpart", "Selected subpart ", &["subpart-", "unscaled-"]),
        ("View", "", &["look-along-", "turn-around-"]),
        ("With the pointer, without a button", "", &["move-now", "rotate-now", "scale-now"]),
    ]);
    rsx! { Sections { group: Group::Handles, sections: SECTIONS } }
}

#[component]
fn Sections(group: Group, sections: &'static [Section]) -> Element {
    let find = |wanted: &&str| {
        let is_wanted = |id: &str| id == *wanted || (wanted.ends_with('-') && id.starts_with(wanted));
        commands().filter(move |command| command.group == group && is_wanted(command.id)).collect::<Vec<_>>()
    };
    rsx! {
        for (title, plain, wanted) in sections {
            if !title.is_empty() {
                h3 { "{title}" }
            }
            Commands { commands: wanted.iter().flat_map(find).collect::<Vec<_>>(), plain }
        }
    }
}

/// What can be added, and how.
#[component]
pub fn AddMenu() -> Element {
    let mut app = use_app();
    let near = use_viewing(|viewing| (viewing.merge_distance, viewing.rules.apart));
    let (on_screen, in_part) = *near.read();
    let near = [
        ("Merge near points", "pixels on the screen, 0 for none", Decimal::from(i32::from(on_screen.unwrap_or(0)))),
        ("Merge near points in the part", "LDU, 0 for none", in_part),
    ];
    let of_group = || commands().filter(|command| command.group == Group::Add);
    rsx! {
        div { class: "actions",
            for command in of_group() {
                if command.id.starts_with("add-") {
                    ActionButton {
                        key: "{command.id}",
                        icon: command.id.trim_start_matches("add-"),
                        text: addition(command.title),
                        hint: command.title,
                        onclick: move |()| app.choose_command(command),
                    }
                }
            }
        }
        hr {}
        for command in of_group() {
            if !command.id.starts_with("add-") {
                Switch {
                    key: "{command.id}",
                    label: command.title,
                    on: command.is_on(&app.viewing.read()).unwrap_or_default(),
                    onchange: move |_| app.run(command),
                }
            }
        }
        for (at, (label, note, value)) in near.into_iter().enumerate() {
            Number {
                key: "{at}",
                label,
                note,
                value,
                step: if at == 0 { Decimal::ONE } else { Decimal::new(1, 3) },
                onchange: move |(value, _): (Decimal, _)| app.viewing.with_mut(|viewing| {
                    match at {
                        0 => viewing.merge_distance = Some(value.to_f64() as u16).filter(|pixels| *pixels > 0),
                        _ => viewing.rules = Rules { apart: value, ..viewing.rules.clone() }.repaired(),
                    }
                }),
            }
        }
    }
}

/// The name of a thing in the title of the command that adds it.
fn addition(title: &str) -> String {
    let name = title.split_once(' ').map_or(title, |(_, name)| name);
    capital(name.trim_start_matches("a ").trim_end_matches('s'))
}

/// A length in every unit. Changing one changes all.
#[component]
pub fn LengthFields(ldu: Decimal, onchange: EventHandler<Decimal>) -> Element {
    let shown = Lengths::from_ldu(ldu);
    let units = [
        ("LDU", shown.ldu, Lengths::from_ldu as fn(Decimal) -> Lengths),
        ("Millimetres", shown.mm, Lengths::from_mm),
        ("Studs", shown.studs, Lengths::from_studs),
        ("Inches", shown.inches, Lengths::from_inches),
    ];
    rsx! {
        for (label, value, convert) in units {
            Number {
                key: "{label}",
                label,
                value: value.round_places(8).stripped(),
                step: Decimal::ONE,
                onchange: move |(value, _): (Decimal, _)| onchange.call(convert(value.clamp(-MOST_LENGTH, MOST_LENGTH)).ldu),
            }
        }
    }
}

/// Tells how long something is in other units.
#[component]
pub fn UnitsMenu() -> Element {
    let mut length = use_signal(|| Decimal::ZERO);
    rsx! { LengthFields { ldu: length(), onchange: move |ldu| length.set(ldu) } }
}

/// The longest length that can be converted.
const MOST_LENGTH: Decimal = Decimal::new(999_999_999_999, 8);

/// How far the steps of a movement go.
#[component]
pub fn SnapMenu() -> Element {
    let mut app = use_app();
    let snap = use_viewing(|viewing| viewing.snap.clone());
    let shown = snap.read();
    let steps = shown.steps().clone();
    let values = [
        (SnapValue::Shift, "Move", steps.shift),
        (SnapValue::Turn, "Turn °", steps.turn),
        (SnapValue::Scale, "Scale ×", steps.scale),
        (SnapValue::Length, "Scale this length step by step, 0 for none", shown.length.unwrap_or_default()),
    ];
    rsx! {
        for (size, name) in SnapSize::ALL {
            Row {
                key: "{name}",
                text: name,
                note: if size == SnapSize::Plate { "10, 8 LDU".to_owned() } else { format!("{} LDU", shown.steps[size as usize].shift) },
                on: shown.size == size,
                onclick: move |()| app.viewing.write().snap.size = size,
            }
        }
        hr {}
        div { class: "steps",
            for (which, label, value) in values {
                Number {
                    key: "{label}",
                    label,
                    value,
                    step: which.range()[0].max(Decimal::new(1, 2)),
                    onchange: move |(value, _)| app.viewing.write().snap.set(which, value),
                }
            }
        }
        Row {
            icon: "undo",
            text: "Usual steps of this size",
            onclick: move |()| app.viewing.with_mut(|viewing| viewing.snap.reset(viewing.snap.size)),
        }
    }
}
