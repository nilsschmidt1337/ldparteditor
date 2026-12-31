use std::collections::BTreeSet;

use decimal::Decimal;
use ldraw::{Colour, Drawn, Fault, Line, Meaning, Place, Point, Reference, Shape};
use mesh::crossing::sides;
use mesh::{Vector, VertexKey};

use crate::cut_crossing::{Knives, can_cut};
use crate::settings::{Kind, Unit, choice, settings};
use crate::tool::{Count, Hidden, Input, Operation, Output, Refusal};

/// Farther out than anything in a part.
const FAR: Decimal = Decimal::new(100_000_000, 0);

choice! {
    /// The direction from the plane to its front.
    pub enum Front {
        Z = "z", "Z";
        Y = "y", "Y";
        X = "x", "X";
        MinusZ = "-z", "−Z";
        MinusY = "-y", "−Y";
        MinusX = "-x", "−X";
    }
}

impl Front {
    /// The axis, and whether the front is toward its larger numbers.
    const fn axis(self) -> (usize, bool) {
        (2 - self as usize % 3, (self as usize) < 3)
    }
}

choice! {
    /// Where something is, and so what is shown afterwards.
    pub enum Half {
        /// Everywhere.
        All = "all", "Everything";
        /// Across the plane or in it.
        Between = "between", "What is between";
        Front = "front", "What is in front";
        Behind = "behind", "What is behind";
    }
}

settings! {
    /// Sorts the whole part into what is in front of a plane, across it and behind it, so that one half can be made
    /// from the other. Each of the three gets a comment.
    pub struct Halve {
        front: Front = Front::Z, "Front", Front::KIND, "";
        at: Decimal = Decimal::ZERO, "Plane at", Kind::Number { least: Decimal::new(-100_000_000, 0), most: FAR, unit: Unit::Length }, "";
        snap: Decimal = Decimal::ZERO, "Snap points closer than",
            Kind::Number { least: Decimal::ZERO, most: Decimal::new(1000, 0), unit: Unit::Length },
            "They are moved onto the plane. The check allows this difference too.";
        cut: bool = false, "Cut what is across", Kind::Switch, "Subfiles stay whole.";
        colours: bool = false, "Colour the halves", Kind::Switch,
            "In front: 9, lines and subfiles 1. Between: 14, lines 4.";
        check: bool = false, "Check what is between", Kind::Switch,
            "What isn't symmetric gets colour 5, lines 10. The rest gets 14 and 4.";
        show: Half = Half::All, "Show", Half::KIND, "";
    }
}

/// The three parts, what they are called, and the comment before what is there, in the words of the original.
const PARTS: [(Half, &str, &str); 3] = [
    (Half::Front, "in front", "0 !LPE TODO SymSplitter: Section in front of the plane."),
    (Half::Between, "between", "0 !LPE TODO SymSplitter: Section between the plane."),
    (Half::Behind, "behind", "0 !LPE TODO SymSplitter: Section behind the plane."),
];

/// Whether a line is a comment that this tool has written before.
fn is_heading(line: &Line) -> bool {
    PARTS.iter().any(|(.., heading)| line.text().trim() == *heading)
}

/// Studs belong to both halves.
fn is_stud(reference: &Reference) -> bool {
    ["stug", "stud.dat", "stud2.dat"].iter().any(|name| reference.name.to_lowercase().contains(name))
}

/// Whether a line belongs to the head of a file, before anything it draws.
fn is_head(line: &Line) -> bool {
    match line.meaning() {
        Meaning::Blank | Meaning::Comment | Meaning::Step | Meaning::Backdrop(_) | Meaning::Constant(_) => true,
        Meaning::Facing(facing) => facing.certified.is_some(),
        _ => false,
    }
}

impl Halve {
    /// How far in front of the plane a point is.
    fn height(&self, point: Point) -> Decimal {
        let (axis, is_ahead) = self.front.axis();
        let height = point[axis] - self.at;
        if is_ahead { height } else { -height }
    }

    /// Where something with these points is. What only touches the plane is on its own side.
    fn side(&self, points: &[Point]) -> Half {
        let heights = || points.iter().map(|point| self.height(*point));
        match (heights().any(|height| height > Decimal::ZERO), heights().any(|height| height < Decimal::ZERO)) {
            (true, false) => Half::Front,
            (false, true) => Half::Behind,
            _ => Half::Between,
        }
    }

    fn snapped(&self, mut point: Point) -> Point {
        if self.height(point).abs() < self.snap {
            point[self.front.axis().0] = self.at;
        }
        point
    }

    /// Whether the two halves of a shape are mirrored, as far as the heights of its points show it.
    fn is_symmetric(&self, points: &[Point]) -> bool {
        sides(points).all(|ends| {
            let [a, b] = ends.map(|end| self.height(end));
            a.cmp(&Decimal::ZERO) == b.cmp(&Decimal::ZERO) || (a.abs() - b.abs()).abs() <= self.snap
        })
    }

    /// The new colour of something, if it gets one.
    fn colour(&self, side: Half, is_face: bool, is_symmetric: bool) -> Option<Colour> {
        let [of_face, of_line] = match side {
            Half::Front if self.colours => [9, 1],
            Half::Between if self.check && !is_symmetric => [5, 10],
            Half::Between if self.check || self.colours => [14, 4],
            _ => return None,
        };
        Some(Colour::Code(if is_face { of_face } else { of_line }))
    }

    /// The plane as a surface that cuts.
    fn knife(&self) -> Knives {
        let corners = [(FAR, FAR), (FAR, -FAR), (-FAR, -FAR), (-FAR, FAR)].map(|(a, b)| {
            let mut corner = Vector([a, b, self.at]);
            corner.0.swap(self.front.axis().0, 2);
            corner
        });
        Knives::new(vec![corners.to_vec()])
    }

    /// What a shape becomes. Shapes that are only a point are left out.
    fn pieces(&self, shape: &Shape, knife: &Knives) -> Vec<Shape> {
        let shape = shape.clone().map(|point| self.snapped(point));
        let is_between = self.side(shape.ends()) == Half::Between;
        let pieces = if self.cut && is_between { knife.cut(&shape) } else { None };
        let mut pieces = pieces.unwrap_or_else(|| vec![shape]);
        pieces.iter_mut().flat_map(Shape::points_mut).for_each(|point| *point = self.snapped(*point));
        pieces.retain(|piece| {
            let keys: BTreeSet<_> = piece.ends().iter().map(|end| VertexKey::new(*end)).collect();
            keys.len() == piece.ends().len()
        });
        pieces
    }

    /// The lines that a line becomes, each with its side.
    fn sort(&self, line: &Line, knife: &Knives) -> Vec<(Half, String)> {
        match Drawn::of(line.meaning()) {
            Some(Drawn::Shape(shape)) if can_cut(shape.kind()) => {
                let pieces = self.pieces(shape, knife).into_iter().map(|mut piece| {
                    let side = self.side(piece.ends());
                    let colour = self.colour(side, piece.kind().is_face(), self.is_symmetric(piece.ends()));
                    piece.colour = colour.unwrap_or(piece.colour);
                    (side, if piece == *shape { line.text().to_owned() } else { line.with_drawn(piece) })
                });
                pieces.collect()
            }
            Some(Drawn::Reference(reference)) => {
                let side = if is_stud(reference) { Half::Between } else { self.side(&[reference.placement.offset]) };
                let coloured = self
                    .colour(side, side == Half::Between, true)
                    .map(|colour| line.with_drawn(Reference { colour, ..reference.clone() }));
                vec![(side, coloured.unwrap_or_else(|| line.text().to_owned()))]
            }
            _ if matches!(line.meaning(), Meaning::Faulty(Fault::SameEnds)) => vec![],
            _ => vec![(Half::All, line.text().to_owned())],
        }
    }
}

impl Operation for Halve {
    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let head = input.document.lines().take_while(|line| is_head(line) && !is_heading(line)).count();
        let body: Vec<_> = input.document.lines().skip(head).collect();
        Refusal::unless(!body.is_empty(), "The part draws nothing")?;
        let knife = self.knife();
        // Everything with its side, together with the lines before it that only count for the next one.
        let mut sorted: Vec<(Half, Vec<String>)> = Vec::new();
        let mut before: Vec<String> = Vec::new();
        for (at, line) in body.iter().enumerate().filter(|(_, line)| !is_heading(line)) {
            (input.progress)(at as f32 / body.len() as f32);
            if line.meaning().is_for_next() || !before.is_empty() && matches!(line.meaning(), Meaning::Blank) {
                before.push(line.text().to_owned());
                continue;
            }
            let before = std::mem::take(&mut before);
            let own = self.sort(line, &knife).into_iter();
            sorted.extend(own.map(|(side, text)| (side, [&before[..], &[text]].concat())));
        }
        sorted.push((Half::All, before));
        let (mut texts, mut added, mut counts) = (Vec::new(), BTreeSet::new(), Vec::new());
        for (part, words, heading) in PARTS {
            texts.push(heading.to_owned());
            for (side, own) in sorted.iter().filter(|(side, _)| [Half::All, part].contains(side)) {
                if *side == part && ![Half::All, part].contains(&self.show) {
                    added.extend(texts.len()..texts.len() + own.len());
                }
                texts.extend_from_slice(own);
            }
            counts.push(Count::new(sorted.iter().filter(|(side, _)| *side == part).count(), words, words));
        }
        let place = head.checked_sub(1).and_then(|last| input.document.line_at(last));
        let place = place.map_or(Place::Start, |line| Place::After(line.id()));
        let hide = Some(Hidden { added, ..Hidden::default() });
        Ok(Output { hide, counts, ..Output::replacing(body.iter().map(|line| line.id()), place, texts) })
    }
}
