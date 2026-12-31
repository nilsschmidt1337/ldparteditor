//! Geometry of points, lines, triangles and quads in space.
//!
//! [`Vector`], [`Matrix`] and [`Placement`] work with any [`Scalar`]: exact decimals for what people read and
//! write, 64-bit floats for calculating and 32-bit floats for drawing.

mod bounds;
mod bulges;
mod cells;
pub mod crossing;
mod division;
pub mod drawing;
mod folds;
mod groups;
mod key;
mod lines;
mod matrix;
mod near;
mod nearest;
pub mod plane;
mod solid;
mod sweep;
mod vector;

pub use bounds::Bounds;
pub use bulges::{Facet, bulges};
pub use cells::Cells;
pub use division::{Divided, Join, divide};
pub use folds::{Fold, Folds};
pub use groups::{groups, pair};
pub use key::VertexKey;
pub use lines::united;
pub use matrix::{Matrix, Placement};
pub use near::Near;
pub use nearest::{nearest_on_segment, nearest_on_surface, nearest_on_triangle};
pub use solid::{Operation, Reduction, Solid, Triangle};
pub use sweep::{Profile, Segment, Sweep, Swept};
pub use vector::{Scalar, Vector};

/// A point that is known exactly.
type Exact = Vector<decimal::Decimal>;
