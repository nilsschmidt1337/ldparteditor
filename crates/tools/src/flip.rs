use std::collections::BTreeMap;

use ldraw::{Change, Edit, LineId, Meaning, Outline, Place, Reference, ShapeKind};
use mesh::{Matrix, Placement};

use crate::files::Flatness;
use crate::settings::settings;
use crate::tool::{Input, Operation, Output, Refusal, Select};

settings! {
    /// Turns what is selected inside out: its fronts become its backs.
    pub struct Flip {}
}

impl Operation for Flip {
    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let mut flatness = Flatness::new(input.library);
        let items = Outline::new(input.document).items;
        let inverting: BTreeMap<LineId, LineId> =
            items.iter().filter_map(|item| Some((item.line, item.inverted?))).collect();
        let mut changes = Vec::new();
        let mut count = 0;
        for line in input.document.lines().filter(|line| input.selection.lines.contains(&line.id())) {
            match (line.meaning().shape(), line.meaning()) {
                (Some(own), _) => {
                    let mut shape = own.flipped();
                    if matches!(shape.kind(), ShapeKind::Line | ShapeKind::Conditional) {
                        shape.points_mut().swap(0, 1);
                    }
                    // A point has no other side.
                    if shape == **own {
                        continue;
                    }
                    changes.push(Change::Replace(line.id(), line.with_drawn(shape)));
                }
                (None, Meaning::Reference(reference)) => {
                    let flat = flatness.axis(&reference.name);
                    changes.push(match (inverting.get(&line.id()), flat) {
                        (Some(inverting), _) => Change::Remove(*inverting),
                        // Seen from the other side a flat file is its mirror image, so nothing else has to say it.
                        (None, Some(axis)) => {
                            let mut columns = reference.placement.matrix.columns();
                            columns[axis] = -columns[axis];
                            let matrix = Matrix::from_columns(columns);
                            let placement = Placement { matrix, ..reference.placement };
                            Change::Replace(line.id(), Reference { placement, ..(**reference).clone() }.to_string())
                        }
                        (None, None) => {
                            let before = input.document.position(line.id()).and_then(|at| at.checked_sub(1));
                            let before = before.and_then(|at| input.document.line_at(at));
                            let place = before.map_or(Place::Start, |before| Place::After(before.id()));
                            Change::Insert(place, vec!["0 BFC INVERTNEXT".into()])
                        }
                    });
                }
                _ => continue,
            }
            count += 1;
        }
        Refusal::unless_selected(count > 0, "what you want to flip")?;
        Ok(Output::new(Edit { changes }, Select::Same).count(count, "flipped line", "flipped lines"))
    }
}
