use serde::{Deserialize, Serialize};
use smart_default::SmartDefault;
use viewport::FaceMode;

use crate::settings::known;

/// Which edges are shown. The commands `lines-…` choose it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LineStyle {
    /// Conditional lines only where they should be seen from here.
    #[default]
    AsSeen,
    /// All, with every conditional line.
    All,
    /// No conditional lines.
    Edges,
    /// Conditional lines coloured by whether they are, were or never were seen.
    Conditional,
    /// As seen, but black.
    Black,
    /// None.
    Hidden,
}

/// What a view shows, and how.
#[derive(Clone, Debug, SmartDefault, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Display {
    /// How surfaces are shown. The commands `faces-…` choose it. Hidden ones have their borders instead.
    #[serde(deserialize_with = "known")]
    pub faces: FaceMode,
    /// Which edges are shown.
    #[serde(deserialize_with = "known")]
    pub lines: LineStyle,
    /// Whether light falls on the part.
    #[default = true]
    pub lit: bool,
    /// Whether round surfaces look round.
    #[default = true]
    pub smooth: bool,
    /// Whether points are shown.
    pub points: bool,
    /// Whether points behind surfaces are shown and can be selected.
    pub covered_points: bool,
    /// Whether the control points of conditional lines are shown.
    pub control_points: bool,
    /// Whether surfaces of the part have borders.
    pub borders: bool,
    /// Whether surfaces of its subparts have borders too.
    pub inner_borders: bool,
    /// Whether studs have their logo.
    pub logos: bool,
    /// Whether subparts without content are shown as boxes.
    #[default = true]
    pub empty_subparts: bool,
    /// Whether background pictures are shown.
    #[default = true]
    pub pictures: bool,
    /// Whether the part stands on a baseplate.
    #[default = true]
    pub floor: bool,
    /// Whether there is a grid behind the part.
    pub grid: bool,
    /// Whether there are grids in space, through the handles.
    pub space_grid: bool,
    /// How far the lines of the grid are apart, compared with the usual distance.
    #[default = 1.0]
    pub grid_scale: f64,
    /// Whether the origin is marked.
    pub origin: bool,
    /// Whether small axes show the directions.
    pub axes: bool,
    /// Whether they are in the middle and not in the corner.
    pub axes_in_middle: bool,
    /// Whether they have letters.
    #[default = true]
    pub axis_letters: bool,
    /// Whether there are rulers.
    pub rulers: bool,
    /// Whether the view is drawn for glasses in red and cyan.
    pub stereo: bool,
}
