//! Everything that changes a part by itself.
//!
//! A [`Tool`] takes a part, what is selected and its settings, and answers with an [`Edit`](ldraw::Edit). It knows no
//! window, no clock and no chance, so the same input always gives the same result. [`TOOLS`] lists all of them.

pub mod adding;
mod align;
mod broken;
mod carried;
mod clip;
mod colour;
mod convert;
mod crossing;
mod cut_crossing;
mod diagonal;
mod divide;
mod draft;
mod edges;
mod extrude;
mod files;
mod flip;
mod grip;
mod halve;
mod join;
mod junctions;
pub mod measure;
mod motion;
mod overlaps;
mod pattern;
pub mod pivot;
mod primitive;
mod rectangles;
mod reduce;
mod rings;
mod round;
mod selection;
mod settings;
mod slant;
mod slice;
mod smooth;
mod snap;
mod solids;
mod sort;
mod sound;
mod subdivide;
mod sweep;
mod text;
mod tool;
mod transform;
mod triangles;
mod typing;
mod unify;
mod welding;

pub use align::{Align, Side, SnapToGrid, SpaceEvenly, Spacing};
pub use broken::RemoveBroken;
pub use carried::Carried;
pub use clip::{Clip, Unusable};
pub use colour::{RandomColours, Recolour, RemoveColours};
pub use convert::{ConvertLines, LineKind};
pub use crossing::{CrossingEdges, CrossingPoints, Meeting, Reference};
pub use cut_crossing::CutCrossing;
pub use diagonal::TurnDiagonal;
pub use divide::SplitLines;
pub use draft::Extent;
pub use edges::{AddEdges, AngleRange, Open};
pub use extrude::{Extrude, Toward};
pub use flip::Flip;
pub use grip::Grip;
pub use halve::{Front, Half, Halve};
pub use join::{JoinPoints, Target};
pub use junctions::CloseTJunctions;
pub use motion::Motion;
pub use overlaps::{Compared, FindOverlaps};
pub use pattern::Pattern;
pub use primitive::{Coverage, Detail, Look, MakePrimitive, Part, TorusSide, coverage};
pub use rectangles::JoinRectangles;
pub use reduce::Reduce;
pub use rings::{Allowed, Otherwise, RingsAndCones, Slope};
pub use round::Round;
pub use selection::{Growth, Kinds, Reach, Scope, Selecting, Selection, keyed};
pub use settings::{Axes, Choice, Field, Kind, Meant, SettingValue, Settings, Setup, Start, Unit, When, WrongSetting};
pub use slant::Slant;
pub use slice::Slice;
pub use smooth::Smooth;
pub use snap::{Snap, SnapSize, SnapValue, Steps, whole};
pub use solids::{Bodies, CombineSolids};
pub use sort::{Sort, reorder};
pub use sound::mending;
pub use subdivide::{Division, Subdivide};
pub use sweep::Sweep;
pub use text::{Background, Fonts, MakeText, Unreadable};
pub use tool::{Count, Hidden, Input, NewFile, Operation, Output, Refusal, Section, Select, Tool, counted};
pub use transform::{Axis, AxisPair, Move, Rotate, Scale, SetCoordinates, SwapAxes, turn};
pub use triangles::SplitTriangles;
pub use typing::{direction, spherical, stepped, typed};
pub use unify::{JoinClosePoints, Onto};

/// All tools, section by section: their lasting ids, what people read, what they are for and what they were called in the
/// original program.
pub const TOOLS: &[Tool] = &[
    Tool::of::<AddEdges>("add-edges", "Add edges", Section::Edges, &["Edger2"]),
    Tool::of::<SplitLines>("split-lines", "Split lines", Section::Edges, &["Split edges"]),
    Tool::of::<ConvertLines>(
        "convert-lines",
        "Lines to conditional lines",
        Section::Edges,
        &["Line to condline", "Condline to line"],
    ),
    Tool::of::<CrossingEdges>("crossing-edges", "Edges where parts cross", Section::Edges, &["Isecalc"]),
    Tool::of::<CrossingPoints>(
        "crossing-points",
        "Points where lines cross",
        Section::Edges,
        &["Intersection points between lines", "Intersection points with surfaces"],
    ),
    Tool::of::<JoinRectangles>(
        "join-rectangles",
        "Join into rectangles",
        Section::Faces,
        &["Rectifier", "Merge triangles into quad"],
    ),
    Tool::of::<SplitTriangles>(
        "split-triangles",
        "Split into triangles",
        Section::Faces,
        &["Unrectifier", "Split quads"],
    ),
    Tool::of::<TurnDiagonal>("turn-diagonal", "Turn diagonal", Section::Faces, &["Flip/Rotate vertices"]),
    Tool::of::<Subdivide>("subdivide", "Subdivide", Section::Faces, &["Catmull-Clark", "Loop"]),
    Tool::of::<Smooth>("smooth", "Smooth", Section::Faces, &[]),
    Tool::of::<Flip>("flip", "Flip direction", Section::Faces, &["Swap BFC winding"]),
    Tool::of::<Recolour>("colour", "Colour", Section::Faces, &["Colour toolbar", "Direct Colour"]),
    Tool::of::<RandomColours>("random-colours", "Random colours", Section::Faces, &["Random Colours"]),
    Tool::of::<RemoveColours>("remove-colours", "Remove colours", Section::Faces, &["Decolour Part"]),
    Tool::of::<JoinClosePoints>("unify", "Join close points", Section::Clean, &["Unificator"]),
    Tool::of::<JoinPoints>(
        "join-points",
        "Join points",
        Section::Clean,
        &[
            "Merge to average",
            "Merge to last selected",
            "Merge to nearest vertex",
            "Merge to nearest edge",
            "Merge to nearest face",
        ],
    ),
    Tool::of::<CloseTJunctions>("close-t-junctions", "Close T-junctions", Section::Clean, &["T-Junction Finder"]),
    Tool::of::<Reduce>("reduce", "Use fewer triangles", Section::Clean, &["Mesh Reducer"]),
    Tool::of::<RemoveBroken>("remove-broken", "Remove broken shapes", Section::Clean, &["Remove identical vertices"]),
    Tool::of::<Round>("round", "Round numbers", Section::Clean, &["Round Selection"]),
    Tool::of::<Sort>("sort", "Sort lines", Section::Clean, &["Sort", "Sort Content"]),
    Tool::of::<FindOverlaps>(
        "find-overlaps",
        "Find overlapping faces",
        Section::Clean,
        &["Overlapping surfaces finder"],
    ),
    Tool::of::<CutCrossing>("cut-crossing", "Cut where faces cross", Section::Cut, &["Intersector"])
        .about("Cuts the selected surfaces and lines where surfaces that aren't selected go through them."),
    Tool::of::<Slice>("slice", "Cut with a stencil", Section::Cut, &["SlicerPro"]).about(
        "Lays the selected surfaces over all others like a stencil and cuts these along it. The pieces get the colours of the stencil.",
    ),
    Tool::of::<Halve>("halve", "Sort into halves", Section::Cut, &["SymSplitter"]).about(
        "Sorts the whole part under three headings: in front of a plane, between and behind it, so that one half can be made from the other. It mirrors nothing itself.",
    ),
    Tool::of::<CombineSolids>("combine-solids", "Combine solids", Section::Cut, &["CSG", "Inline"]),
    Tool::of::<Extrude>("extrude", "Extrude", Section::Make, &["YTruder"]),
    Tool::of::<Sweep>("sweep", "Sweep along paths", Section::Make, &["PathTruder"]).about(
        "Colour lines for it and select them: the paths 1 and 2, the shape 5, and 4 for how it lies between the paths, from 1 to 2. If it turns into a second shape, that is 13 and its line 12. Lines in 7 mark corners that get an edge.",
    ),
    Tool::of::<Pattern>("pattern", "Pattern from lines", Section::Make, &["Lines2Pattern"]),
    Tool::of::<MakePrimitive>("primitive", "Primitive", Section::Make, &["PrimGen2"]),
    Tool::of::<RingsAndCones>("rings-and-cones", "Rings and cones", Section::Make, &[]),
    Tool::of::<MakeText>("text", "Text as surfaces", Section::Make, &["Txt2Dat"]),
    Tool::of::<Move>("move", "Move by a distance", Section::Place, &["Translate Selection"]),
    Tool::of::<Rotate>("rotate", "Rotate by an angle", Section::Place, &["Rotate Selection"]),
    Tool::of::<Scale>("scale", "Scale by a factor", Section::Place, &["Scale Selection"]),
    Tool::of::<SetCoordinates>("set-coordinates", "Set X, Y, Z", Section::Place, &["Set X/Y/Z"]),
    Tool::of::<SwapAxes>("swap-axes", "Swap axes", Section::Place, &["Swap X/Y/Z"]),
    Tool::of::<Align>(
        "align",
        "Align",
        Section::Place,
        &[
            "Align Left Edges",
            "Align Horizontal Centers",
            "Align Right Edges",
            "Align Top Edges",
            "Align Vertical Centers",
            "Align Bottom Edges",
        ],
    ),
    Tool::of::<SpaceEvenly>(
        "space-evenly",
        "Space evenly",
        Section::Place,
        &[
            "Distribute Left Edges",
            "Distribute Horizontal Centers",
            "Distribute Right Edges",
            "Distribute Horizontally",
            "Distribute Top Edges",
            "Distribute Vertical Centers",
            "Distribute Bottom Edges",
            "Distribute Vertically",
        ],
    ),
    Tool::of::<SnapToGrid>("snap-to-grid", "Snap to grid", Section::Place, &["Snap To Grid"]),
    Tool::of::<Slant>("slanted-matrix", "Slanted matrix", Section::Place, &["SlantingMatrixProjector"]),
];
