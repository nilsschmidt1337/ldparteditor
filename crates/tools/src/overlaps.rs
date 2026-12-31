use ldraw::{Edit, Placed, Point};
use mesh::Vector;
use mesh::crossing::meets;

use crate::crossing::neighbours;
use crate::settings::{choice, settings};
use crate::tool::{Input, Operation, Output, Refusal, Select};
use crate::{Scope, Selection};

choice! {
    /// Which surfaces are compared with each other.
    pub enum Compared {
        Everything = "everything", "All with each other";
        Against = "against", "Selected ones with all";
        Among = "among", "Selected ones with each other";
    }
}

settings! {
    /// Selects surfaces that lie on each other, go through each other or touch without sharing an edge.
    pub struct FindOverlaps {
        compare: Compared = Compared::Everything, "Compare", Compared::KIND, "Those with a common edge never count.";
    }
}

impl Operation for FindOverlaps {
    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let shapes = input.flattened().shapes;
        let is_selected = |placed: &Placed| input.is_in(Scope::Selection, placed);
        let faces = shapes.iter().filter(|placed| placed.shape.kind().is_face());
        let faces: Vec<&Placed> = faces.filter(|face| self.compare != Compared::Among || is_selected(face)).collect();
        let is_enough = self.compare == Compared::Everything || faces.iter().any(|face| is_selected(face));
        Refusal::unless_selected(is_enough, "surfaces")?;
        let points: Vec<&[Point]> = faces.iter().map(|face| face.shape.points()).collect();
        let is_asked = |face: usize| self.compare != Compared::Against || is_selected(faces[face]);
        let seen: Vec<Vec<Vector>> =
            points.iter().map(|face| face.iter().map(|point| point.real()).collect()).collect();
        let pairs = neighbours(&points, input.progress).filter(|(face, other)| is_asked(*face) || is_asked(*other));
        let mut selection = Selection::default();
        for face in pairs.filter(|(face, other)| meets(&seen[*face], &seen[*other])).flat_map(|(a, b)| [a, b]) {
            match faces[face].inside {
                Some(at) => _ = selection.inside.insert((faces[face].line, at)),
                None => _ = selection.lines.insert(faces[face].line),
            }
        }
        let count = selection.len();
        Ok(Output::new(Edit::default(), Select::These(selection)).count(count, "overlapping face", "overlapping faces"))
    }
}
