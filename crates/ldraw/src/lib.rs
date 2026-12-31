//! The LDraw file language: what the lines of a part mean, how they are changed, and what they refer to.

mod check;
mod colour;
mod document;
mod facts;
mod flatten;
mod header;
mod inline;
mod issue;
mod library;
mod linked;
mod meaning;
mod mend;
mod outline;
mod parse;
mod positions;
pub mod primitive;
mod repair;
mod solid;
mod table;
mod texture;
mod words;

pub use check::{Author, Checks, Limits, Quad, STRAIGHT, Subject};
pub use colour::{Colour, Finish, Grain, Paint, Palette, Rgb};
pub use document::{Applied, Change, Difference, Document, Edit, Line, LineId, Outdated, Place};
pub use flatten::{DEEPEST, Flattened, Placed, flatten, flatten_lines};
pub use header::{Header, HeaderField, LICENCES, categories};
pub use inline::{Inlining, inline};
pub use issue::{Detail, Issue, IssueKind, Repair, Severity};
pub use library::{
    Category, Content, Definition, FileKey, Found, Kind, Layer, Library, Pattern, primitive_categories, reference_name,
    title,
};
pub use linked::{Spread, restore, spread};
pub use meaning::{
    Backdrop, Constant, Facing, Fault, Meaning, Point, REACH, Reference, Shape, ShapeKind, is_in_reach, with_all_axes,
};
pub use mend::is_line;
pub use outline::{Audience, Drawn, Item, Outline};
pub use parse::is_flat;
pub use repair::fix;
pub use solid::{
    Compiled, Detail as SolidDetail, Form, Operation as SolidOperation, Origin, Setting as SolidSetting, Solid,
    compile, swept,
};
pub use texture::{
    DataLimit, FoundPicture, Method, Picture, Pictures, Projection, TextureLine, read_data, textured, write_data,
};
pub use words::calculated;
