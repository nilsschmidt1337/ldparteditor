use decimal::Decimal;
use dioxus::prelude::*;
use editor::{Editor, Measured, NarrowPlace, Part, Problem, command, kind_name};
use ldraw::{Backdrop, Colour, Drawn, LineId, Meaning, Point, Reference, Shape, ShapeKind};
use mesh::Placement;
use tools::measure;

use crate::app::{App, Shelf, use_app, use_viewing};
use crate::controls::{ActionButton, Icon, IconButton, Row, Switch};
use crate::inputs::{AXES, Given, Input, Number, Numbers};
use crate::panels::colours::{chip, name};
use crate::views::{Canvas, LengthFields};

/// These numbers as they are written.
fn written<const N: usize>(numbers: [Decimal; N]) -> Vec<String> {
    numbers.map(|number| number.to_string()).to_vec()
}

/// What is selected, with everything that can be typed about it. Without a selection, what the part is made of.
#[component]
pub fn SelectionPanel() -> Element {
    let app = use_app();
    let editor = app.editor.read();
    let measuring = use_viewing(|viewing| viewing.measuring);
    let Some(part) = editor.part() else { return rsx! { p { class: "note", "Open a part to begin." } } };
    if measuring().is_some() {
        return rsx! { Measuring { measured: editor.measured(&app.viewing.peek()) } };
    }
    if part.selection().is_empty() {
        return rsx! { Overview {} };
    }
    if part.selection().is_one_point() {
        return rsx! { OnePoint {} Neighbours {} AlsoSelect {} };
    }
    let only = part.selection().single().and_then(|id| part.document().line(id));
    let Some(line) = only else {
        return rsx! {
            h3 { {part.selected()} }
            if part.selection().points.is_empty() {
                ColourRow { colours: colours(part) }
            }
            Centre {}
            Neighbours {}
            Actions {}
            AlsoSelect {}
        };
    };
    let (id, position) = (line.id(), part.document().position(line.id()).unwrap_or_default() + 1);
    let kind = kind_name(line.meaning());
    let details = match line.meaning() {
        Meaning::Shape(shape) => rsx! {
            ColourRow { colours: colours(part) }
            Corners { line: id, shape: (**shape).clone() }
            Neighbours {}
            Actions {}
        },
        Meaning::Reference(reference) => rsx! {
            ColourRow { colours: colours(part) }
            PlaceOf { line: id, reference: (**reference).clone() }
            Actions {}
        },
        Meaning::Backdrop(picture) => rsx! { Picture { picture: (**picture).clone() } },
        _ => rsx! {},
    };
    rsx! {
        // Every line has fields of its own, so that nothing that was typed for one stands at another.
        for id in [id] {
            div { key: "{id.number()}", class: "plain",
                div { class: "heading",
                    h3 { "{kind}, line {position}" }
                    IconButton { icon: "previous", label: "Previous line", onclick: move |()| app.run(command!("select-previous")) }
                    IconButton { icon: "next", label: "Next line", onclick: move |()| app.run(command!("select-next")) }
                }
                {details.clone()}
                p { class: "source", translate: "no", "{line.text()}" }
                if !matches!(line.meaning(), Meaning::Backdrop(_)) {
                    AlsoSelect {}
                }
            }
        }
    }
}

/// What the part is made of and how large it is.
#[component]
fn Overview() -> Element {
    let app = use_app();
    let canvas = use_context::<Canvas>();
    let kinds = use_memo(move || {
        app.editor.read().part().map(|part| part.contents().kinds().collect::<Vec<_>>()).unwrap_or_default()
    });
    let size = use_memo(move || canvas.size());
    let hidden = use_memo(move || app.editor.read().part().map_or(0, |part| part.hidden().len()));
    let studs = |size: f64, whole: f64, word: &str| {
        let number = Decimal::from_f64(size / whole).round_places(2).stripped();
        if number == Decimal::ONE { format!("1 {word}") } else { format!("{number} {word}s") }
    };
    let kinds = kinds.read();
    rsx! {
        h3 { "This part" }
        div { class: "shares",
            for (at, (name, number)) in kinds.iter().enumerate() {
                i { key: "{name}", class: "o{at}", style: "flex: {number}" }
            }
        }
        for (at, (name, number)) in kinds.iter().copied().enumerate() {
            Row {
                key: "{name}",
                text: "{name}s",
                note: "{number}",
                hint: "Select them",
                onclick: move |()| {
                    app.change(|editor| editor.select_kind(name));
                },
                i { class: "dot o{at}" }
            }
        }
        if hidden() > 0 {
            Row { icon: "eye", text: "Show what is hidden", note: "{hidden}", onclick: move |()| app.run(command!("show-all")) }
        }
        if let Some([width, height, depth]) = size() {
            h3 { "Size" }
            for (name, size, note) in [
                ("Width", width, studs(width, 20.0, "stud")),
                ("Height", height, studs(height, 8.0, "plate")),
                ("Depth", depth, studs(depth, 20.0, "stud")),
            ] {
                div { key: "{name}", class: "row",
                    span { "{name}" }
                    small { "{note}" }
                    b { class: "number", {Decimal::from_f64(size).round_places(3).stripped().to_string()} }
                }
            }
        }
    }
}

/// The colours of what is selected.
fn colours(part: &Part) -> Vec<Colour> {
    let lines = part.selection().lines.iter().filter_map(|id| part.document().line(*id));
    let colours = lines.filter_map(|line| Drawn::of(line.meaning()).map(Drawn::colour));
    let mut found = Vec::new();
    for colour in colours {
        if !found.contains(&colour) {
            found.push(colour);
        }
    }
    found
}

fn show_colours(mut app: App) {
    app.shelf.set(Shelf::Colours);
    app.viewing.with_mut(|viewing| (viewing.places.left, viewing.places.narrow) = (true, NarrowPlace::Library));
}

/// Which colour the selection has.
#[component]
fn ColourRow(colours: Vec<Colour>) -> Element {
    let app = use_app();
    let editor = app.editor.read();
    let main = use_viewing(|viewing| viewing.main);
    let &[colour, ref others @ ..] = &colours[..] else { return rsx! {} };
    if !others.is_empty() {
        return rsx! { Row { text: "Several colours", hint: "Show all colours", onclick: move |()| show_colours(app) } };
    }
    let palette = editor.palette();
    let note = if let Colour::Code(code) = colour { code.to_string() } else { String::new() };
    rsx! {
        Row { text: name(palette, colour), note, hint: "Show all colours", onclick: move |()| show_colours(app),
            i { class: "chip", style: chip(palette, colour, main()) }
        }
    }
}

/// The points of a shape, and how long or wide it is if it measures something.
#[component]
fn Corners(line: LineId, shape: Shape) -> Element {
    let app = use_app();
    let step = use_viewing(|viewing| viewing.snap.steps().shift);
    let mut locked = use_signal(|| false);
    let angle = measure::angle(&shape).map(|angle| Decimal::from_f64(angle).round_places(4));
    let length =
        measure::length(&shape).filter(|_| matches!(shape.kind(), ShapeKind::Distance | ShapeKind::Protractor));
    let place = move |at: usize, axis: usize, given: Given| {
        let Some(value) = given.number() else { return };
        app.change(|editor| {
            let mut point = corner(editor, line, at)?;
            point[axis] = value;
            editor.set_point(&app.viewing.peek(), line, at, point, given.step)
        });
    };
    rsx! {
        div { class: "field",
            div { class: "coordinates",
                i {}
                for axis in AXES {
                    span { class: "axis {axis.to_lowercase()}", "{axis}" }
                }
                for (at, point) in shape.points().iter().enumerate() {
                    small { "{at + 1}" }
                    for (axis, value) in point.0.into_iter().enumerate() {
                        Input {
                            key: "{at}-{axis}",
                            label: format!("{} of point {}", AXES[axis], at + 1),
                            value: value.to_string(),
                            step: step(),
                            onchange: move |given| place(at, axis, given),
                        }
                    }
                }
            }
        }
        if let Some(length) = length {
            Number {
                label: "Length",
                note: format!("{} mm", measure::Lengths::from_ldu(length).mm.round_places(3).stripped()),
                value: length.round_places(8).stripped(),
                step: step(),
                onchange: move |(value, step)| {
                    app.change(|editor| editor.set_length(&app.viewing.peek(), line, value, step));
                },
            }
        }
        if let Some(angle) = angle {
            Number {
                label: "Angle",
                note: "°",
                value: angle.stripped(),
                step: Decimal::ONE,
                onchange: move |(value, step)| {
                    app.change(|editor| editor.set_angle(&app.viewing.peek(), line, value, locked(), step));
                },
            }
            Switch { label: "Keep the other angle", on: locked(), onchange: move |on| locked.set(on) }
        }
    }
}

/// A point of a shape as it is now.
fn corner(editor: &Editor, line: LineId, at: usize) -> Result<Point, Problem> {
    let line = editor.part().and_then(|part| part.document().line(line));
    match line.map(|line| line.meaning()) {
        Some(Meaning::Shape(shape)) => shape.points().get(at).copied().ok_or(Problem::NothingSelected),
        _ => Err(Problem::NothingSelected),
    }
}

/// Where a subpart is and how it is turned and stretched.
#[component]
fn PlaceOf(line: LineId, reference: Reference) -> Element {
    let app = use_app();
    let placement = reference.placement;
    let change = move |given: Given, change: &dyn Fn(&mut Placement<Decimal>, Decimal)| {
        let (mut placement, Some(value)) = (placement, given.number()) else { return };
        change(&mut placement, value);
        app.change(|editor| editor.set_placement(line, &placement, given.step));
    };
    rsx! {
        div { class: "row", Icon { name: "subpart" } span { translate: "no", "{reference.name}" } }
        div { class: "field",
            Numbers {
                label: "Position",
                is_labelled: true,
                values: written(placement.offset.0),
                onchange: move |(at, given): (usize, Given)| change(given, &|placement, value| placement.offset[at] = value),
            }
            Numbers {
                label: "Matrix",
                is_labelled: true,
                axes: &[],
                values: placement.matrix.0.map(|row| written(row.0)).concat(),
                step: Decimal::new(1, 1),
                onchange: move |(at, given): (usize, Given)| {
                    change(given, &|placement, value| placement.matrix.0[at / 3][at % 3] = value);
                },
            }
        }
    }
}

/// The one point that is selected. Typing moves it in every line that uses it.
#[component]
fn OnePoint() -> Element {
    let app = use_app();
    // Which point should go where another one is already.
    let mut taken = use_signal(|| None::<[Point; 2]>);
    let point = use_memo(move || app.editor.read().middle());
    let mut move_to = move |to: Point| {
        if app.editor.peek().point_at(to).is_some() {
            taken.set(Some([*point.peek(), to]));
        } else {
            taken.set(None);
            app.change(|editor| editor.move_point(to));
        }
    };
    let mut join = move |to: Point| {
        taken.set(None);
        app.change(|editor| editor.join_point(to));
    };
    let copied = app.editor.read().clip().point();
    rsx! {
        h3 { "Point" }
        div { class: "field",
            Numbers {
                label: "",
                values: written(point.read().0),
                onchange: move |(axis, given): (usize, Given)| {
                    let mut to = *point.peek();
                    to[axis] = given.number().unwrap_or(to[axis]);
                    move_to(to);
                },
            }
        }
        if let Some([_, to]) = taken().filter(|[from, _]| *from == point()) {
            div { class: "field",
                p { class: "result", "There is another point already." }
                button { class: "apply", onclick: move |_| join(to), "Join both points" }
            }
        }
        div { class: "actions",
            ActionButton { icon: "round", text: "Round", onclick: move |()| app.run(command!("round")) }
            ActionButton { icon: "duplicate", text: "Copy", onclick: move |()| app.run(command!("copy")) }
            ActionButton {
                icon: "point",
                text: "Paste",
                hint: "Put it where the copied point is",
                disabled: copied.is_none(),
                onclick: move |()| copied.into_iter().for_each(&mut move_to),
            }
            ActionButton { icon: "delete", text: "Delete", onclick: move |()| app.run(command!("delete")) }
        }
    }
}

/// The middle of what is selected. Typing moves everything there.
#[component]
fn Centre() -> Element {
    let app = use_app();
    let middle = use_memo(move || app.editor.read().middle());
    rsx! {
        div { class: "field",
            Numbers {
                label: "Centre",
                is_labelled: true,
                values: written(middle.read().0.map(|value| value.round_places(6).stripped())),
                onchange: move |(axis, given): (usize, Given)| {
                    let Some(value) = given.number() else { return };
                    let mut by = Point::ZERO;
                    by[axis] = value - middle.peek()[axis];
                    app.change(|editor| editor.transform(&Placement::at(by), &app.viewing.peek()));
                },
            }
        }
    }
}

#[component]
fn Neighbours() -> Element {
    let mut app = use_app();
    rsx! {
        Switch {
            label: command!("move-neighbours").title,
            on: app.viewing.read().handling.takes_neighbours,
            onchange: move |on| app.viewing.write().handling.takes_neighbours = on,
        }
    }
}

/// What is done most often with a selection.
#[component]
fn Actions() -> Element {
    let app = use_app();
    let actions = [
        (command!("duplicate"), "Duplicate"),
        (command!("flip"), "Flip"),
        (command!("hide"), "Hide"),
        (command!("delete"), "Delete"),
    ];
    rsx! {
        div { class: "actions",
            for (command, text) in actions {
                ActionButton { key: "{text}", icon: command.id, text, onclick: move |()| app.run(command) }
            }
        }
    }
}

/// Ways to select more.
#[component]
fn AlsoSelect() -> Element {
    let app = use_app();
    let ways = [
        (command!("select-touching"), "merge", "Touching"),
        (command!("select-same-plane"), "slanted-matrix", "Same plane"),
        (command!("select-same-colour"), "colour", "Same colour"),
        (command!("select-same-kind"), "duplicate", "Same kind"),
        (command!("select-inverse"), "swap-axes", "Everything else"),
    ];
    rsx! {
        h3 { "Also select" }
        for (command, icon, text) in ways {
            Row { key: "{icon}", icon, text, onclick: move |()| app.run(command) }
        }
    }
}

/// A picture to draw over.
#[component]
fn Picture(picture: Backdrop) -> Element {
    let app = use_app();
    let count = app.editor.read().pictures().count();
    let change = move |given: Given, change: &dyn Fn(&mut Backdrop, Decimal)| {
        let Some(value) = given.number() else { return };
        app.change(|editor| editor.change_picture(given.step, |picture| change(picture, value)));
    };
    rsx! {
        div { class: "field",
            label { "File" }
            Input {
                label: "File of the picture",
                value: picture.path.clone(),
                onchange: move |given: Given| {
                    app.change(|editor| editor.change_picture(given.step, |picture| picture.path.clone_from(&given.text)));
                },
            }
            Numbers {
                label: "Position",
                is_labelled: true,
                values: written(picture.origin.0),
                onchange: move |(at, given): (usize, _)| change(given, &|picture, value| picture.origin[at] = value),
            }
            Numbers {
                label: "Turned around",
                is_labelled: true,
                axes: &["Y", "X", "Z"],
                values: written(picture.angles.0),
                step: Decimal::ONE,
                onchange: move |(at, given): (usize, _)| change(given, &|picture, value| picture.angles[at] = value),
            }
            Numbers {
                label: "Half of the size",
                is_labelled: true,
                axes: &AXES[..2],
                values: written(picture.scale),
                step: Decimal::ONE,
                onchange: move |(at, given): (usize, _)| change(given, &|picture, value| picture.scale[at] = value),
            }
        }
        Row { icon: "open", text: "Choose its file", onclick: move |()| app.run(command!("choose-picture")) }
        Row { icon: "eye", text: "Look straight at it", onclick: move |()| app.run(command!("face-picture")) }
        Row { icon: "distance", text: "Set its size by a length", onclick: move |()| app.run(command!("measure-picture")) }
        if count > 1 {
            Row { icon: "picture", text: "Next picture", onclick: move |()| app.run(command!("next-picture")) }
        }
        Row { icon: "delete", text: "Delete", onclick: move |()| app.run(command!("delete")) }
    }
}

/// Asks how long the line really is that was drawn or selected on a picture.
#[component]
fn Measuring(measured: Option<Measured>) -> Element {
    let mut app = use_app();
    let mut length = use_signal(|| None::<Decimal>);
    let mut leave = move || {
        length.set(None);
        app.viewing.write().measuring = None;
    };
    let Some(measured) = measured else {
        return rsx! {
            h3 { "Size of the picture" }
            p { class: "note", "Draw or select a line on the picture whose real length you know." }
            Row { icon: "back", text: "Cancel", onclick: move |()| leave() }
        };
    };
    let [from, to] = measured.ends;
    let now = length().unwrap_or_else(|| (to - from).length().round_places(4));
    rsx! {
        h3 { "Real length of this line" }
        LengthFields { ldu: now, onchange: move |ldu| length.set(Some(ldu)) }
        div { class: "field",
            button {
                class: "apply",
                onclick: move |_| {
                    app.change(|editor| editor.calibrate(measured, now));
                    leave();
                },
                "Set the size of the picture"
            }
        }
        Row {
            icon: "back",
            text: "Cancel",
            onclick: move |()| {
                app.change(|editor| editor.select_line(measured.picture));
                leave();
            },
        }
    }
}
