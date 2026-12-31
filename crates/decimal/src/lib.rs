//! Exact decimal numbers for coordinates that people type and read.
//!
//! [`Decimal`] is a fixed-size value: sums, products, quotients and roots are rounded to 32
//! significant digits, halves away from zero. [`Decimal::tidy`] removes the traces of rounding,
//! [`calculate`] works out what somebody types, and [`evaluate`] a formula in a file.

mod formula;
mod number;
mod tidy;
mod trigonometry;

pub use formula::{FormulaError, calculate, evaluate, typed_number};
pub use number::{Decimal, ParseError};
pub use tidy::Tidy;
