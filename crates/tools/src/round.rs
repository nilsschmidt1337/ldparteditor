use decimal::Tidy;
use ldraw::Point;
use mesh::Placement;

use crate::settings::{Axes, Kind, Start, settings};
use crate::sound::{rounded, rounded_point};
use crate::tool::{Input, Operation, Output, Refusal};

const PLACES: Kind = Kind::Whole { least: 0, most: 32 };

settings! {
    /// Rounds the coordinates and matrices of what is selected.
    pub struct Round {
        coordinates: u32 = 3, "Places of coordinates", PLACES, "";
        matrices: u32 = 5, "Places of matrices", PLACES, "How exactly subparts are turned and scaled.";
        axes: Axes = Axes::ALL, "Round", Kind::Axes, "";
        neighbours: bool = false, "Move neighbours too", Kind::Switch, "Shapes that share a point follow with it.",
            start Start::Neighbours;
    }
}

impl Operation for Round {
    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let mut grip = input.grip(self.neighbours, Tidy::Usual)?;
        let point = |point: Point| self.axes.choose(rounded_point(point, self.coordinates as i32), point);
        let edit = grip.changed(false, point, |whole| Placement {
            matrix: whole.placement.matrix.map(|value| rounded(value, self.matrices as i32)),
            offset: point(whole.placement.offset),
        });
        Ok(Output::moving(input, edit, point, "rounded line", "rounded lines"))
    }
}
