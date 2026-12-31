use std::collections::{BTreeMap, BTreeSet};
use std::ops::RangeInclusive;

use ldraw::{Author, Change, Colour, Document, Drawn, Edit, Item, Kind, LineId, Meaning, Outline, Place, Reference};
use mesh::Placement;

use super::header::header;
use crate::Problem;

/// A piece of a part as a file of its own.
#[derive(Clone, Debug)]
pub struct Extracted {
    /// The new file.
    pub document: Document,
    /// Puts a reference to it in the place of the piece.
    pub edit: Edit,
}

/// Puts some lines of a part into a file of their own, together with the remarks before and between them. Everything
/// looks the same afterwards, in the part and in the file. Fails if none of the lines exist, or if the lines before
/// them say different things about them that can't go into one file.
pub fn extract(
    part: &Document,
    lines: &BTreeSet<LineId>,
    author: &Author,
    kind: Kind,
    name: &str,
) -> Result<Extracted, Problem> {
    let outline = Outline::new(part);
    let is_chosen = |item: &&Item| lines.contains(&item.line);
    let chosen: BTreeMap<usize, &Item> =
        outline.items.iter().filter(is_chosen).map(|item| (part.start_of(item.position), item)).collect();
    let (Some((first, head)), Some((_, tail))) = (chosen.first_key_value(), chosen.last_key_value()) else {
        return Err(Problem::NothingSelected);
    };
    let is_whole = |block: &RangeInclusive<usize>| {
        outline.items.iter().filter(|item| block.contains(&item.position)).all(|item| lines.contains(&item.line))
    };
    let (whole, cut): (Vec<_>, Vec<_>) = part.picture_blocks().into_iter().partition(is_whole);
    let around =
        |item: &Item| cut.iter().position(|block| block.contains(&item.position)).map(|at| (at, item.audience));
    if chosen.values().any(|item| around(item) != around(head)) {
        return Err(Problem::PartlyPictured);
    }

    let meaning = |at: usize| part.line_at(at).map_or(&Meaning::Blank, |line| line.meaning());
    let draws = |at: &usize| Drawn::of(meaning(*at)).is_some();
    let is_note = |at: &usize| match meaning(*at) {
        Meaning::Blank => true,
        Meaning::Comment => part
            .line_at(*at)
            .is_some_and(|line| line.text().split_ascii_whitespace().nth(1).is_some_and(|word| word.starts_with("//"))),
        _ => false,
    };
    let start = (0..*first).rev().take_while(is_note).last().unwrap_or(*first);
    let mut taken: BTreeSet<usize> = (start..*first).collect();
    for (from, item) in &chosen {
        taken.extend((*from..=item.position).filter(|at| *at == item.position || meaning(*at).is_for_next()));
        // Remarks behind a line are about it, and commands for solid bodies are about those before them.
        let behind = (item.position + 1..tail.position).take_while(|next| !draws(next));
        taken.extend(behind.filter(|at| matches!(meaning(*at), Meaning::Blank | Meaning::Comment | Meaning::Solid(_))));
    }
    whole.iter().for_each(|block| {
        taken.extend(block.clone().filter(|at| matches!(meaning(*at), Meaning::Texture(_))));
    });
    // The remarks and the block may begin before the first line itself.
    let start = taken.first().copied().unwrap_or(start);

    let mut text = header(author, kind, name, "");
    let certified = |is_clockwise| if is_clockwise { "0 BFC CERTIFY CW" } else { "0 BFC CERTIFY CCW" };
    text.push(head.clockwise.map_or("0 BFC NOCERTIFY", certified).into());
    text.push(String::new());
    let mut facing = (head.clockwise, true);
    for at in taken.iter().skip_while(|at| part.is_blank(**at)) {
        let Some(line) = part.line_at(*at) else { continue };
        // The part keeps what it says about fronts and backs, as other lines need it too, so the file says it itself.
        if let Some(item) = chosen.get(at)
            && let Some(is_clockwise) = item.clockwise
        {
            if facing.0 != Some(is_clockwise) {
                text.push(if is_clockwise { "0 BFC CW" } else { "0 BFC CCW" }.into());
            }
            if facing.1 != item.clipped {
                text.push(if item.clipped { "0 BFC CLIP" } else { "0 BFC NOCLIP" }.into());
            }
            facing = (Some(is_clockwise), item.clipped);
        }
        text.push(line.resolved().into_owned());
    }
    text.push(String::new());

    let reference =
        Reference { colour: Colour::MAIN, placement: Placement::IDENTITY, name: format!("{}{name}", kind.prefix()) };
    let mut edit: Edit =
        taken.iter().filter_map(|at| part.line_at(*at)).map(|line| Change::Remove(line.id())).collect();
    let before =
        start.checked_sub(1).and_then(|at| part.line_at(at)).map_or(Place::Start, |line| Place::After(line.id()));
    edit.changes.push(Change::Insert(before, vec![reference.to_string()]));
    Ok(Extracted { document: Document::parse(&text.join("\r\n")), edit })
}
