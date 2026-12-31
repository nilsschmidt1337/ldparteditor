use std::collections::BTreeMap;
use std::str::FromStr;

use decimal::Decimal;
use ldraw::{Colour, DataLimit, Point};
use mesh::{Matrix, Placement, Vector};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// The settings of a tool as text, by the id of their [`Field`]. Forms, stored settings and the command line use them;
/// what is missing has its usual value.
pub type Setup = BTreeMap<String, String>;

/// What a number measures.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    /// Nothing, it is a plain number.
    None,
    /// Units of a part.
    Length,
    /// Degrees.
    Angle,
    /// Hundredths.
    Percent,
}

/// One of several possible values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Choice {
    /// Its name in a [`Setup`].
    pub id: &'static str,
    /// What people read.
    pub label: &'static str,
}

/// Which values a setting can have.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// A number between two others.
    Number {
        /// The smallest one.
        least: Decimal,
        /// The largest one.
        most: Decimal,
        /// What it measures.
        unit: Unit,
    },
    /// A whole number between two others.
    Whole {
        /// The smallest one.
        least: u32,
        /// The largest one.
        most: u32,
    },
    /// Yes or no.
    Switch,
    /// One of these.
    Choice(&'static [Choice]),
    /// Any text, mostly one of these.
    Suggested(&'static [Choice]),
    /// Three numbers.
    Point(Meant),
    /// Some of the axes, for example `XZ`.
    Axes,
    /// Where an origin is and where its three axes point to: four points.
    Frame,
    /// From where somebody looks: the directions to the right, down and away, as three points.
    View,
    /// A line between two points, or nothing.
    Segment,
    /// A colour of the palette or a free one.
    Colour,
    /// Any number of colours with white space between them.
    Colours,
    /// Any text.
    Text,
    /// The name of a font, one of [`Fonts::names`](crate::Fonts::names).
    Font,
}

impl Kind {
    /// The smallest and the largest number that a setting can be, if it is one.
    pub fn limits(&self) -> Option<[Decimal; 2]> {
        match *self {
            Self::Number { least, most, .. } => Some([least, most]),
            Self::Whole { least, most } => Some([least, most].map(|limit| Decimal::new(limit.into(), 0))),
            _ => None,
        }
    }

    /// What a value has to be, for people.
    fn wants(&self) -> String {
        const COLOUR: &str = "0x2 and six digits for red, green and blue";
        // The page only offers these, so whoever gets it wrong has typed an id.
        let listed = |choices: &[Choice]| choices.iter().map(|choice| choice.id).collect::<Vec<_>>().join(", ");
        match self {
            Self::Number { least, most, .. } => format!("a number from {} to {}", least.stripped(), most.stripped()),
            Self::Whole { least, most } => format!("a whole number from {least} to {most}"),
            Self::Switch => "true or false".to_owned(),
            Self::Choice(choices) => format!("one of these: {}", listed(choices)),
            Self::Point(_) => "three numbers".to_owned(),
            Self::Axes => "some of X, Y and Z".to_owned(),
            Self::Frame => "a point and three directions that aren't in one plane".to_owned(),
            Self::View => "three directions that aren't in one plane".to_owned(),
            Self::Segment => "two points with three numbers each".to_owned(),
            Self::Colour => format!("the number of a colour, or {COLOUR}"),
            Self::Colours => format!("numbers of colours, or {COLOUR}, with spaces between them"),
            Self::Text | Self::Suggested(_) | Self::Font => "text in one line".to_owned(),
        }
    }
}

/// What three numbers mean.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Meant {
    /// A place in the part.
    Place,
    /// A place whose coordinates count along the axes of the [`Kind::Frame`] with this name. Only those count that the
    /// [`Kind::Axes`] with the other name has.
    PlaceIn {
        /// The name of the frame.
        frame: &'static str,
        /// The name of the axes.
        axes: &'static str,
    },
    /// How far something goes along each axis.
    Distance,
    /// Which way something goes. Its length makes no difference.
    Direction,
    /// How many times as large something becomes along each axis.
    Factor,
}

/// What a setting begins with when somebody opens the tool, if that depends on what they do. Tools don't know it: the
/// program around them fills it in, so that it can be seen and changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Start {
    /// The place and the axes of the handle.
    Handle,
    /// The axes of the view: its right, down and away.
    View,
    /// The grid of the view.
    Grid,
    /// The selected line with this colour.
    Line(u32),
    /// The point that was selected last.
    LastPoint,
    /// Whether neighbours move too.
    Neighbours,
    /// The colour that was used last. Applying the tool makes the one it has now the last one.
    Colour,
}

/// What there is to know about a setting in order to show and change it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Field {
    /// Its name in a [`Setup`].
    pub id: &'static str,
    /// What people read.
    pub label: &'static str,
    /// What it does, if the label can't say it.
    pub help: &'static str,
    /// Which values it can have.
    pub kind: Kind,
    /// When it counts, if not always.
    pub when: Option<When>,
    /// What it begins with, if not with its usual value.
    pub start: Option<Start>,
}

/// What another setting has to be so that one counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct When {
    /// The name of the other one.
    pub field: &'static str,
    /// Some of its values.
    pub values: &'static [&'static str],
    /// Whether it has to be one of them, or must not be.
    pub holds: bool,
}

impl Field {
    /// One that always counts and begins with its usual value.
    pub const fn new(id: &'static str, label: &'static str, help: &'static str, kind: Kind) -> Self {
        Self { id, label, help, kind, when: None, start: None }
    }

    /// What is wrong with a value that it can't have.
    pub fn wrong(&self) -> WrongSetting {
        WrongSetting { id: self.id.to_owned(), why: format!("“{}” has to be {}", self.label, self.kind.wants()) }
    }

    /// Whether it counts with these settings. All `fields` that belong to it are needed, as the one it depends on may not
    /// count itself.
    pub fn counts(&self, fields: &[Self], setup: &Setup) -> bool {
        self.when.is_none_or(|When { field, values, holds }| {
            setup.get(field).is_none_or(|value| values.contains(&value.as_str()) == holds)
                && fields.iter().filter(|other| other.id == field).all(|other| other.counts(fields, setup))
        })
    }
}

/// The settings of a tool or a command. Made by [`settings!`](crate::settings!).
pub trait Settings: Default {
    /// What can be set, in the order in which people see it.
    const FIELDS: &'static [Field];

    /// All values as text.
    fn write(&self) -> Setup;

    /// The settings that a text describes.
    fn read(setup: &Setup) -> Result<Self, WrongSetting>;
}

/// A setting that doesn't exist or can't have this value.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Error)]
#[error("{why}")]
pub struct WrongSetting {
    /// The name that was used.
    pub id: String,
    why: String,
}

impl WrongSetting {
    /// There is no setting with this name.
    pub fn unknown(id: &str) -> Self {
        Self { id: id.to_owned(), why: format!("There is no setting “{id}”") }
    }

    /// A setting with this name, if one of `fields` is it, has a value that it can't have.
    pub fn among(fields: &[Field], id: &str) -> Self {
        fields.iter().find(|field| field.id == id).map_or_else(|| Self::unknown(id), Field::wrong)
    }
}

/// A type that a setting can have.
pub trait SettingValue: Sized {
    /// Its text.
    fn write(&self) -> String;
    /// The value that a text describes, if this kind of setting can have it.
    fn read(text: &str, kind: &Kind) -> Option<Self>;
}

/// How values are written, and how they are read for a kind of setting.
macro_rules! values {
    ($($type:ty: |$value:ident| $write:expr, |$text:pat_param, $kind:pat_param| $read:expr;)*) => {
        $(impl SettingValue for $type {
            fn write(&self) -> String {
                let $value = self;
                $write
            }

            fn read($text: &str, $kind: &Kind) -> Option<Self> {
                $read
            }
        })*
    };
}

values! {
    Decimal: |value| value.stripped().to_string(), |text, kind| {
        let value = decimal::calculate(text).ok()?;
        kind.limits().is_some_and(|[least, most]| (least..=most).contains(&value)).then_some(value)
    };
    bool: |value| value.to_string(), |text, _| text.parse().ok();
    u8: |value| value.to_string(), |text, kind| rough(text, kind);
    u32: |value| value.to_string(), |text, kind| rough(text, kind);
    f64: |value| value.to_string(), |text, kind| rough(text, kind);
    DataLimit: |value| value.kilobytes().to_string(), |text, kind| rough::<u32>(text, kind).map(Self::from);
    // It may become a part of a line, which a break would cut in two.
    String: |value| value.clone(), |text, _| (!text.contains(char::is_control)).then(|| text.to_owned());
    Colour: |value| value.to_string(), |text, _| Self::parse(text);
    Point: |value| value.0.map(|value| value.stripped().to_string()).join(" "), |text, _| {
        points(text).map(|[point]| point)
    };
    Placement<Decimal>: |value| {
        let [x, y, z] = value.matrix.columns();
        [value.offset, x, y, z].map(|point| point.write()).join(" ")
    }, |text, _| {
        let [offset, axes @ ..] = points::<4>(text)?;
        Some(Self { matrix: Matrix::from_columns(axes), offset }).filter(|frame| !frame.matrix.determinant().is_zero())
    };
    Matrix<Decimal>: |value| value.columns().map(|point| point.write()).join(" "), |text, _| {
        points(text).map(Self::from_columns).filter(|matrix| !matrix.determinant().is_zero())
    };
    Option<[Point; 2]>: |value| value.map(|ends| ends.map(|end| end.write()).join(" ")).unwrap_or_default(), |text, _| {
        if text.trim().is_empty() { Some(None) } else { points(text).map(Some) }
    };
    Axes: |value| "XYZ".chars().zip(value.0).filter_map(|(axis, is_on)| is_on.then_some(axis)).collect(), |text, _| {
        let text = text.to_ascii_uppercase();
        text.chars().all(|axis| "XYZ".contains(axis)).then(|| Self(['X', 'Y', 'Z'].map(|axis| text.contains(axis))))
    };
}

/// A number that needs no exactness.
fn rough<T: FromStr>(text: &str, kind: &Kind) -> Option<T> {
    match kind {
        Kind::Choice(choices) if !choices.iter().any(|choice| choice.id == text) => None,
        Kind::Choice(_) => text.parse().ok(),
        _ => Decimal::read(text, kind)?.write().parse().ok(),
    }
}

/// So many points, with white space between all numbers.
fn points<const N: usize>(text: &str) -> Option<[Point; N]> {
    let numbers = text.split_whitespace().map(|word| decimal::calculate(word).ok());
    let numbers = numbers.collect::<Option<Vec<_>>>()?;
    let (points, rest) = numbers.as_chunks::<3>();
    if rest.is_empty() { <[_; N]>::try_from(points).ok().map(|points| points.map(Vector)) } else { None }
}

/// Some of the axes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Axes(pub [bool; 3]);

impl Axes {
    /// None of them.
    pub const NONE: Self = Self([false; 3]);
    /// All three.
    pub const ALL: Self = Self([true; 3]);

    /// A single one, 0 for x, 1 for y and 2 for z.
    pub fn only(axis: usize) -> Self {
        Self([0, 1, 2].map(|other| other == axis))
    }

    /// All but one.
    pub fn without(axis: usize) -> Self {
        Self([0, 1, 2].map(|other| other != axis))
    }

    /// Those that are in one of both.
    pub fn with(self, other: Self) -> Self {
        Self([0, 1, 2].map(|axis| self.0[axis] || other.0[axis]))
    }

    /// Their numbers.
    pub fn each(self) -> impl Iterator<Item = usize> {
        (0..3).filter(move |axis| self.0[*axis])
    }

    /// The first point's coordinate on these axes, the second one's on all others.
    pub fn choose(self, chosen: Point, other: Point) -> Point {
        Vector([0, 1, 2].map(|axis| if self.0[axis] { chosen[axis] } else { other[axis] }))
    }
}

/// Defines settings with their usual values: `name: Type = value, "Label", kind, "help";`. The label documents them too,
/// so only what it can't say needs a comment. Behind the help there may be
/// `when "field" = ["value"]` or `!=` for a setting that doesn't always count, and `start Start::…` for one that begins with
/// something else than its usual value.
#[macro_export]
macro_rules! settings {
    (@holds =) => { true };
    (@holds !=) => { false };
    ($(#[$about:meta])* pub struct $name:ident {
        $($(#[$doc:meta])* $field:ident: $type:ty = $value:expr, $label:literal, $kind:expr, $help:expr
            $(, when $when:literal $is:tt $values:expr)? $(, start $start:expr)?;)*
    }) => {
        $(#[$about])*
        #[derive(Clone, Debug, PartialEq)]
        pub struct $name { $(#[doc = $label] $(#[$doc])* pub $field: $type,)* }

        impl Default for $name {
            fn default() -> Self {
                Self { $($field: $value,)* }
            }
        }

        impl $crate::Settings for $name {
            const FIELDS: &'static [$crate::Field] =
                &[$({
                    #[allow(unused_mut, reason = "most fields need no more")]
                    let mut field = $crate::Field {
                        id: stringify!($field), label: $label, help: $help, kind: $kind, when: None, start: None,
                    };
                    $(field.when = Some($crate::When {
                        field: $when, values: &$values, holds: $crate::settings!(@holds $is),
                    });)?
                    $(field.start = Some($start);)?
                    field
                },)*];

            fn write(&self) -> $crate::Setup {
                [$((stringify!($field).to_owned(), $crate::SettingValue::write(&self.$field)),)*].into()
            }

            fn read(setup: &$crate::Setup) -> Result<Self, $crate::WrongSetting> {
                #[allow(unused_mut, unused_variables, reason = "some have no fields")]
                setup.iter().try_fold(Self::default(), |mut settings, (id, text)| {
                    let read = match id.as_str() {
                        $(stringify!($field) => {
                            $crate::SettingValue::read(text, &$kind).map(|value| settings.$field = value)
                        })*
                        _ => None,
                    };
                    read.map(|()| settings).ok_or_else(|| {
                        $crate::WrongSetting::among(<Self as $crate::Settings>::FIELDS, id)
                    })
                })
            }
        }
    };
}
pub(crate) use settings;

/// Defines a setting that is one of several values: `Value = "id", "Label";`. The label documents them too.
#[macro_export]
macro_rules! choice {
    ($(#[$about:meta])* pub enum $name:ident { $($(#[$doc:meta])* $value:ident = $id:literal, $label:literal;)* }) => {
        $(#[$about])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum $name { $(#[doc = $label] $(#[$doc])* $value,)* }

        impl $name {
            /// All of them.
            pub const ALL: &'static [Self] = &[$(Self::$value,)*];

            /// The kind of a setting with this type.
            pub const KIND: $crate::Kind = $crate::Kind::Choice(
                &[$($crate::Choice { id: $id, label: $label },)*]
            );
        }

        impl $crate::SettingValue for $name {
            fn write(&self) -> String {
                match self { $(Self::$value => $id,)* }.to_owned()
            }

            fn read(text: &str, _: &$crate::Kind) -> Option<Self> {
                match text { $($id => Some(Self::$value),)* _ => None }
            }
        }
    };
}
pub(crate) use choice;
