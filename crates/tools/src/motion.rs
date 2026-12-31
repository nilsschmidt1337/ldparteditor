use std::fmt;

use decimal::Decimal;
use ldraw::Point;
use mesh::{Matrix, Placement};

use crate::{Axes, turn};

/// A movement in whole steps, seen from the handles.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Motion {
    /// Moves so far along each axis.
    Move(Point),
    /// Moves so far across the picture; these are coordinates of the part.
    Pan(Point),
    /// Turns by degrees around some axes, first x and last z.
    Turn(Axes, Decimal),
    /// Turns by degrees around a direction, seen against it counter-clockwise.
    Roll(Point, Decimal),
    /// Makes everything so many times as large along some axes.
    Scale(Axes, Decimal),
}

impl Motion {
    /// Whether nothing moves.
    pub fn is_nothing(&self) -> bool {
        match self {
            Self::Move(by) | Self::Pan(by) => *by == Point::ZERO,
            Self::Turn(_, degrees) | Self::Roll(_, degrees) => degrees.is_zero(),
            Self::Scale(_, factor) => *factor == Decimal::ONE,
        }
    }

    /// The same as a placement, if the handles are here.
    pub fn placement(&self, pivot: &Placement<Decimal>) -> Placement<Decimal> {
        let axes = pivot.matrix.columns();
        let matrix = match self {
            _ if self.is_nothing() => Matrix::IDENTITY,
            Self::Move(by) => return Placement::at(pivot.matrix * *by),
            Self::Pan(by) => return Placement::at(*by),
            Self::Turn(around, degrees) => {
                around.each().fold(Matrix::IDENTITY, |turned, axis| turned * rotation(axes[axis], *degrees))
            }
            Self::Roll(around, degrees) => rotation(*around, *degrees),
            Self::Scale(along, factor) => {
                // The part along each axis grows, and nothing else changes: not even by rounding.
                let across = pivot.matrix.inverse().map_or(axes, |inverse| inverse.0);
                along.each().fold(Matrix::IDENTITY, |scaled, axis| {
                    let growing = axes[axis] * (*factor - Decimal::ONE);
                    let rows = [0, 1, 2].map(|row| scaled[row] + across[axis] * growing[row]);
                    Matrix(rows)
                })
            }
        };
        Placement { matrix, offset: Point::ZERO }.around(pivot.offset)
    }
}

impl fmt::Display for Motion {
    /// What people read next to the pointer.
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Move(by) => {
                let moved = "XYZ".chars().zip(by.0).filter(|(_, value)| !value.is_zero());
                let words =
                    moved.map(|(axis, value)| format!("{axis} {}{value}", if value.is_negative() { "" } else { "+" }));
                out.write_str(&words.collect::<Vec<_>>().join("  "))
            }
            Self::Pan(by) => write!(out, "{}", by.length().round_places(4)),
            Self::Turn(_, degrees) | Self::Roll(_, degrees) => write!(out, "{degrees}°"),
            Self::Scale(_, factor) => write!(out, "{}%", (*factor * Decimal::new(100, 0)).round_places(2)),
        }
    }
}

/// Turns by degrees around a direction of length 1. Quarter turns around the axes of the part are exact.
fn rotation(around: Point, degrees: Decimal) -> Matrix<Decimal> {
    let (sin, cos) = turn(degrees);
    Matrix::turning(around, sin, cos)
}
