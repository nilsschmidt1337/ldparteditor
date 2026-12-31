use serde::{Deserialize, Serialize};

/// Red, green and blue from 0 to 1.
pub type Tone = [f32; 3];

/// Finds one of the colours of a theme.
pub type ToneOf = fn(&mut Theme) -> &mut Tone;

/// Finds one of the colours of the text.
pub type InkOf = fn(&mut TextTheme) -> &mut Option<Tone>;

/// Black on a bright background, and nearly white on a dark one.
const INK: [Tone; 2] = [[0.106, 0.11, 0.118], [0.93, 0.93, 0.94]];
/// Red, green and blue for the three directions.
const DIRECTIONS: [[Tone; 3]; 2] = [
    [[0.761, 0.153, 0.106], [0.141, 0.439, 0.29], [0.169, 0.384, 0.69]],
    [[1.0, 0.518, 0.471], [0.475, 0.788, 0.604], [0.525, 0.694, 0.941]],
];
const YELLOW: [Tone; 2] = [[0.98, 0.784, 0.04]; 2];

/// Declares the colours of the views, those together that are seen together. For each one: how it is stored, what people
/// read, and what it is on a bright and on a dark background.
macro_rules! theme {
    ($($group:literal: $($field:ident: $type:ty { $($name:literal $([$at:literal])?),+ } = $usual:expr;)+)+) => {
        /// The colours that belong to the screen and not to the part.
        #[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
        #[serde(default)]
        pub struct Theme {
            $($(#[doc = concat!($($name, ". "),+)] pub $field: $type,)+)+
            /// The text.
            pub text: TextTheme,
        }

        impl Theme {
            /// For a bright background.
            pub const LIGHT: Self = Self { $($($field: $usual[0],)+)+ text: TextTheme::USUAL };
            /// For a dark background.
            pub const DARK: Self = Self { $($($field: $usual[1],)+)+ text: TextTheme::USUAL };
            /// All colours of the views with their names.
            pub const TONES: &[(&str, &[(&str, ToneOf)])] =
                &[$(($group, &[$($(($name, |theme| &mut theme.$field$([$at])?)),+),+])),+];
        }
    };
}

theme! {
    "Around the part":
        background: Tone { "Background" } = [[0.992, 0.992, 0.988], [0.063, 0.067, 0.075]];
        words: Tone { "Numbers and words" } = INK;
        grid: Tone { "Grid" } = INK;
        floor: Tone { "Baseplate" } = INK;
        axes: [Tone; 3] { "X axis"[0], "Y axis"[1], "Z axis"[2] } = DIRECTIONS;
    "Selected and new":
        held: Tone { "Selected" } = YELLOW;
        held_point: Tone { "Selected points" } = YELLOW;
        on_held: Tone { "Edge around what is selected" } = [INK[0]; 2];
        control: Tone { "Control points" } = [[0.85, 0.42, 0.04]; 2];
        band: Tone { "Rectangle that selects" } = YELLOW;
        preview: Tone { "What a tool would do" } = YELLOW;
    "Handles":
        handles: [Tone; 3] { "X handle"[0], "Y handle"[1], "Z handle"[2] } = DIRECTIONS;
        grip: Tone { "Handle that is used" } = YELLOW;
    "Surfaces":
        front: Tone { "Fronts" } = [[0.2, 0.62, 0.36]; 2];
        back: Tone { "Backs" } = [[0.8, 0.22, 0.18]; 2];
        unknown: Tone { "Surfaces without a known front" } = [[0.25, 0.42, 0.8]; 2];
        border: Tone { "Borders of surfaces" } = INK;
    "Lines and points":
        ink: Tone { "Lines on the background" } = INK;
        point: Tone { "Points" } = INK;
        was_seen: Tone { "Conditional lines that were seen" } = [[0.553, 0.22, 1.0]; 2];
        never_seen: Tone { "Conditional lines that were never seen" } = [[1.0, 0.44, 0.1]; 2];
    "Light":
        lights: [Tone; 3] { "From above"[0], "From the side"[1], "Shine"[2] } = [[[1.0; 3]; 3]; 2];
}

/// Declares the colours of the text, each with what people read.
macro_rules! text_theme {
    ($($field:ident $name:literal,)+) => {
        /// Colours of the text that the user chose. The others are those of the page.
        #[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
        #[serde(default)]
        pub struct TextTheme { $(#[doc = concat!($name, ".")] pub $field: Option<Tone>,)+ }

        impl TextTheme {
            const USUAL: Self = Self { $($field: None),+ };
            /// All colours with what people read and how they are stored.
            pub const INKS: &[(&str, &str, InkOf)] =
                &[$(($name, stringify!($field), |text| &mut text.$field)),+];
        }
    };
}

text_theme! {
    background "Background of the text",
    ink "Letters and numbers",
    hidden "Hidden lines",
    held "Behind selected lines",
    current "Behind the line with the cursor",
    marked "Behind marked words",
    remark "Remarks",
    kind "Kind of a line",
    quad "Kind of a quad",
    colour "Colour numbers",
    point "First and third point",
    other_point "Second and fourth point",
    word "Words with a meaning",
    file "Names of files",
    frame "Frame around numbers that belong together",
    hint "Hints",
    warning "Warnings",
    error "Errors",
}

impl Theme {
    /// The colours of what the page writes on the background, and of what is less important there: the words and
    /// something paler, as long as both can be read.
    pub fn told(&self) -> [Tone; 2] {
        /// What people with weak eyes still can read, by the rules of the W3C for pages.
        const READABLE: f64 = 4.5;
        /// How much of its colour what is less important keeps. The rest is background.
        const PALER: f32 = 0.66;
        let is_readable = |tone: &Tone| contrast(*tone, self.background) >= READABLE;
        // One of the last two always can be.
        let inks = [self.words, Self::LIGHT.words, Self::DARK.words, [0.0; 3], [1.0; 3]];
        let ink = inks.into_iter().find(is_readable).unwrap_or(self.words);
        let mixed = |share: f32| {
            let part = |at: usize| ink[at] * share + self.background[at] * (1.0 - share);
            [part(0), part(1), part(2)]
        };
        let mut pale = (0..).map(|step| PALER + 0.05 * step as f32).take_while(|share| *share < 1.0).map(mixed);
        [ink, pale.find(is_readable).unwrap_or(ink)]
    }
}

/// How well two colours can be told apart, from 1 to 21, as the W3C defines it for pages.
fn contrast(a: Tone, b: Tone) -> f64 {
    let light = |tone: Tone| {
        let linear = |part: f32| {
            let part = f64::from(part);
            if part <= 0.040_45 { part / 12.92 } else { ((part + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * linear(tone[0]) + 0.7152 * linear(tone[1]) + 0.0722 * linear(tone[2])
    };
    let (a, b) = (light(a), light(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

impl Default for Theme {
    fn default() -> Self {
        Self::LIGHT
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_told_can_be_read_on_every_background() {
        let steps = || (0..=8).map(|step| step as f32 / 8.0);
        for theme in [Theme::LIGHT, Theme::DARK] {
            assert_eq!(theme.told()[0], theme.words, "the usual colours can be");
            for background in steps().flat_map(|r| steps().flat_map(move |g| steps().map(move |b| [r, g, b]))) {
                let told = Theme { background, ..theme }.told();
                assert!(told.iter().all(|tone| contrast(*tone, background) >= 4.5), "{told:?} on {background:?}");
            }
        }
        assert!((contrast([0.0; 3], [1.0; 3]) - 21.0).abs() < 1e-9);
    }
}
