//! Puts lines in order.
#![allow(clippy::unwrap_used, reason = "a test may stop")]

use ldraw::{Document, Library, Palette, Place};
use tools::{Fonts, Input, Refusal, Selection, Tool};

/// Sorts lines, of which some are selected. Gives the text and the texts of what is selected afterwards.
fn sorted(text: &str, selected: &[usize], setup: &[(&str, &str)]) -> Result<(String, Vec<String>), Refusal> {
    let document = Document::parse(text);
    let selection = Selection::of_lines(selected.iter().map(|at| document.line_at(*at).unwrap().id()));
    let input = Input {
        document: &document,
        file: None,
        library: &Library::default(),
        palette: &Palette::default(),
        selection: &selection,
        hidden: &Selection::default(),
        place: Place::End,
        fonts: &Fonts::default(),
        progress: &|_| {},
    };
    let setup = setup.iter().map(|(id, value)| ((*id).to_owned(), (*value).to_owned())).collect();
    let output = Tool::named("sort").unwrap().run(&input, &setup)?;
    let after = document.apply(&output.edit).unwrap().document;
    let tools::Select::These(selection) = output.select else { unreachable!() };
    let selected = selection.lines.iter().map(|id| after.line(*id).unwrap().text().to_owned()).collect();
    Ok((after.text().replace('\r', ""), selected))
}

const E: &str = "2 24 0 0 0 1 0 0";
const T4: &str = "3 4 0 0 0 1 0 0 0 1 0";
const T16: &str = "3 16 0 0 0 1 0 0 0 1 0";
const DIRECT: &str = "3 0x2000001 0 0 0 1 0 0 0 1 0";
const R: &str = "1 16 0 0 0 1 0 0 0 1 0 0 0 1 a.dat";
const TURN: &str = "0 BFC INVERTNEXT";

/// proves: GEA-177 GEA-178 TXT-102 TXT-103 TXT-104 TXT-105
#[test]
fn sorts_lines() {
    let text = [T16, E, TURN, R, "0 // here", T4, DIRECT, "", T4, T16, E].join("\n");
    let sort = |setup: &[(&str, &str)]| sorted(&text, &[0, 9], setup).unwrap();
    // Remarks stay, and what turns a reference inside out stays with it.
    let by_type = [TURN, R, E, T16, "0 // here", T4, DIRECT, "", E, T4, T16].join("\n");
    assert_eq!(sort(&[]), (by_type, vec![T16.to_owned(), T16.to_owned()]));
    assert_eq!(
        sort(&[("by", "colour"), ("descending", "true")]).0,
        [E, T16, TURN, R, "0 // here", DIRECT, T4, "", E, T16, T4].join("\n")
    );
    assert_eq!(
        sort(&[("by", "type-and-colour"), ("mixed", "true")]).0,
        ["0 // here", "", TURN, R, E, E, T4, T4, T16, T16, DIRECT].join("\n")
    );
    // With a command as the last line, which stopped the original program.
    let last = sorted(
        &[E, T4, "0 BFC CW"].join("\n"),
        &[],
        &[("by", "type-and-colour"), ("mixed", "true"), ("descending", "true")],
    );
    assert_eq!(last.unwrap().0, [T4, E, "0 BFC CW"].join("\n"));
    // Nothing outside of the selected lines moves.
    let some = sorted(&[T16, E, T4, E, R].join("\n"), &[2, 3], &[("range", "selection")]).unwrap();
    assert_eq!(some.0, [T16, E, E, T4, R].join("\n"));
    // But what is only for the first of them goes with it.
    let turned =
        sorted(&[TURN, R, E, R].join("\n"), &[1, 2], &[("range", "selection"), ("descending", "true")]).unwrap();
    assert_eq!(turned.0, [E, TURN, R, R].join("\n"));
    assert!(matches!(sorted(&text, &[], &[("range", "selection")]), Err(Refusal::NeedsSelection(_))));
}

/// Not even the last line of the range is parted from what it is for.
///
/// proves: GEA-178
#[test]
fn what_is_for_the_line_behind_the_range_goes_with_it() {
    let text = [T16, TURN, "", R, E].join("\n");
    let some = sorted(&text, &[0, 1], &[("range", "selection"), ("mixed", "true")]).unwrap();
    assert_eq!(some.0, [TURN, "", R, T16, E].join("\n"));
}
