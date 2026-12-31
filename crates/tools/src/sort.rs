use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::ops::Range;

use ldraw::{Change, Colour, Document, Drawn, Edit, LineId};

use crate::Selection;
use crate::settings::{Kind, choice, settings};
use crate::tool::{Input, Operation, Output, Refusal, Select};

choice! {
    /// What decides the order of lines.
    pub enum Order {
        Type = "type", "Line type";
        Colour = "colour", "Colour";
        TypeAndColour = "type-and-colour", "Line type, then colour";
    }
}

choice! {
    /// Which lines are sorted.
    pub enum Lines {
        Everything = "everything", "Whole part";
        /// Those from the first to the last that is selected.
        Selection = "selection", "From the first to the last selected line";
    }
}

settings! {
    /// Puts lines in order.
    pub struct Sort {
        by: Order = Order::Type, "Sort by", Order::KIND, "";
        descending: bool = false, "Largest first", Kind::Switch, "";
        range: Lines = Lines::Everything, "Lines", Lines::KIND, "";
        mixed: bool = false, "Move remarks and commands too", Kind::Switch,
            "Otherwise they stay where they are, and only the lines between them are sorted.";
    }
}

/// Lines that stay together: a command for the next line and that line.
struct Block {
    positions: Range<usize>,
    kind: char,
    /// Nothing comes first, then colours of the palette, then mixed ones.
    colour: Option<(bool, u32)>,
}

impl Block {
    /// Remarks, commands and what can't be read.
    fn is_fixed(&self) -> bool {
        !matches!(self.kind, '1'..='5')
    }
}

fn blocks(document: &Document, range: Range<usize>) -> Vec<Block> {
    let mut blocks: Vec<Block> = Vec::new();
    let mut end = range.end;
    while end > range.start
        && let Some(line) = document.line_at(end - 1)
    {
        let kind = line.text().trim_start().chars().next().unwrap_or('0');
        let colour = match Drawn::of(line.meaning()) {
            Some(Drawn::Shape(shape)) if kind != '0' => Some(shape.colour),
            Some(Drawn::Reference(reference)) if kind != '0' => Some(reference.colour),
            _ => None,
        };
        let colour = colour.map(|colour| match colour {
            Colour::Code(code) => (false, code),
            Colour::Direct([red, green, blue]) => (true, u32::from_be_bytes([0, red, green, blue])),
        });
        let start = if colour.is_some() { document.start_of(end - 1) } else { end - 1 };
        blocks.push(Block { positions: start..end, kind, colour });
        end = start;
    }
    blocks.reverse();
    blocks
}

impl Operation for Sort {
    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let document = input.document;
        let range = match self.range {
            Lines::Everything => 0..document.len(),
            Lines::Selection => {
                let positions = || input.selection.lines.iter().filter_map(|id| document.position(*id));
                let ends = positions().min().zip(positions().max());
                let (first, last) = ends.ok_or_else(|| Refusal::NeedsSelection("lines".into()))?;
                let whole = document.whole(first..=last);
                *whole.start()..whole.end() + 1
            }
        };
        let start = range.start;
        let mut blocks = blocks(document, range);
        for run in blocks.chunk_by_mut(|a, b| self.mixed || !a.is_fixed() && !b.is_fixed()) {
            let key = |block: &Block| match self.by {
                Order::Type => (block.kind, None),
                Order::Colour => ('0', block.colour),
                Order::TypeAndColour => (block.kind, block.colour),
            };
            // Both ways keep the order of equal lines.
            if self.descending {
                run.sort_by_key(|block| Reverse(key(block)));
            } else {
                run.sort_by_key(key);
            }
        }
        let order: Vec<usize> = blocks.into_iter().flat_map(|block| block.positions).collect();
        let (edit, selection) = reorder(document, start, &order, input.selection);
        let count = edit.changes.len();
        Ok(Output::new(edit, Select::These(selection)).count(count, "line moved", "lines moved"))
    }
}

/// The Edit that puts lines in another order, and what is selected afterwards. `order` has the positions of the lines
/// that go to `start`, `start + 1` and so on; they must be the same positions.
pub fn reorder(document: &Document, start: usize, order: &[usize], selection: &Selection) -> (Edit, Selection) {
    let mut places: BTreeMap<LineId, LineId> = BTreeMap::new();
    let mut edit = Edit::default();
    for (to, from) in order.iter().enumerate() {
        let (Some(old), Some(new)) = (document.line_at(start + to), document.line_at(*from)) else { continue };
        places.insert(new.id(), old.id());
        if old.text() != new.text() {
            edit.changes.push(Change::Replace(old.id(), new.text().to_owned()));
        }
    }
    let place = |id: LineId| places.get(&id).copied().unwrap_or(id);
    let selection = Selection {
        lines: selection.lines.iter().map(|id| place(*id)).collect(),
        inside: selection.inside.iter().map(|(id, at)| (place(*id), *at)).collect(),
        points: selection.points.clone(),
    };
    (edit, selection)
}
