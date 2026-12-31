use ldraw::{Change, Colour, Drawn, Edit, LineId, ShapeKind};

use crate::settings::{Kind, Start, settings};
use crate::tool::{Input, Operation, Output, Refusal};

settings! {
    /// Gives what is selected a colour.
    pub struct Recolour {
        colour: Colour = Colour::MAIN, "Colour", Kind::Colour, "", start Start::Colour;
    }
}

settings! {
    /// Gives every selected line a colour of its own, to tell them apart.
    pub struct RandomColours {
        variation: u32 = 1, "Variation", Kind::Whole { least: 1, most: 1_000_000 }, "Other numbers give other colours.";
    }
}

settings! {
    /// Gives the whole part the colours in which other parts use it.
    pub struct RemoveColours {}
}

/// Gives lines the colours that `choose` gives them, by their place in the part and what they are.
fn recoloured(input: &Input<'_>, is_chosen: impl Fn(LineId) -> bool, choose: impl Fn(usize, bool) -> Colour) -> Edit {
    input
        .document
        .lines()
        .enumerate()
        .filter(|(_, line)| is_chosen(line.id()))
        .filter_map(|(at, line)| {
            let kind = line.meaning().shape().map(|shape| shape.kind());
            let is_edge = matches!(kind, Some(ShapeKind::Line | ShapeKind::Conditional | ShapeKind::Distance));
            Some(Change::Replace(line.id(), line.with_colour(choose(at, is_edge))?))
        })
        .collect()
}

fn told(input: &Input<'_>, edit: Edit) -> Output {
    Output::changing(input, edit, "coloured line", "coloured lines")
}

fn of_selection(input: &Input<'_>, choose: impl Fn(usize, bool) -> Colour) -> Result<Output, Refusal> {
    let mut selected = input.selection.lines.iter().filter_map(|line| input.document.line(*line));
    let has_colour = selected.any(|line| Drawn::of(line.meaning()).is_some());
    Refusal::unless_selected(has_colour, "what you want to colour")?;
    Ok(told(input, recoloured(input, |line| input.selection.lines.contains(&line), choose)))
}

impl Operation for Recolour {
    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        of_selection(input, |_, _| self.colour)
    }
}

impl Operation for RandomColours {
    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        of_selection(input, |at, _| {
            // The steps of SplitMix64: neighbouring numbers give colours that have nothing in common.
            let mut mixed = (at as u64 ^ u64::from(self.variation) << 32).wrapping_mul(0x9E37_79B9_7F4A_7C15);
            mixed = (mixed ^ mixed >> 30).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            mixed = (mixed ^ mixed >> 27).wrapping_mul(0x94D0_49BB_1331_11EB);
            let [red, green, blue, ..] = (mixed ^ mixed >> 31).to_le_bytes();
            Colour::Direct([red, green, blue])
        })
    }
}

impl Operation for RemoveColours {
    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let edit = recoloured(input, |_| true, |_, is_edge| if is_edge { Colour::EDGE } else { Colour::MAIN });
        Ok(told(input, edit))
    }
}
