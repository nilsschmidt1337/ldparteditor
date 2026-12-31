use std::collections::BTreeSet;
use std::ops::RangeInclusive;

use ldraw::{Change, Edit, Found, Inlining, LineId, Meaning, inline, restore};
use tools::{Select, counted};

use super::Action::{Do, Page};
use super::{Command, Group, Request, always, has_part, has_selection, needs};
use crate::{Editor, Keys, Mark, Part, Places, Problem, Show, Span, Step, Tab, Viewing};

table! {
    Text;
    "find" "Find and replace" ["Find/Replace"] ["Ctrl+F"] has_part, does!(find);
    "header" "Header" ["LDraw Header"] [] in View always, does!(|_, viewing| show(viewing, Tab::Header));
    "problems" "Problems" ["Toggle Part Error List"] [] in View always,
        does!(|_, viewing| show(viewing, Tab::Problems));
    "fix-lines" "Fix these lines" ["Quick Fix"] ["Alt+F"] has_marked, does!(fix_lines);
    "fix-all" "Fix all problems" ["Quick Fix"] [] in Edit can_write, does!(fix_all);
    "toggle-comment" "Comment out, or back" ["Toggle Comment"] ["Ctrl+/"] has_marked,
        does!(|editor, viewing| toggle(editor, viewing, "0 //"));
    "toggle-texture" "Only with pictures, or always" ["Toggle TEXMAP"] [] has_marked,
        does!(|editor, viewing| toggle(editor, viewing, "0 !:"));
    "move-up" "Move lines up" ["Move Line Up"] ["Alt+ArrowUp"] has_marked,
        does!(|editor, viewing| move_lines(editor, viewing, true));
    "move-down" "Move lines down" ["Move Line Down"] ["Alt+ArrowDown"] has_marked,
        does!(|editor, viewing| move_lines(editor, viewing, false));
    "inline" "Put in the content of the file" ["Inline Selection"] ["Alt+I"] has_marked,
        does!(|editor, _| put_in(editor, Inlining::WithRemarks));
    "inline-plain" "Put in the content without remarks" ["Inline Selection (without comments)"] [] has_marked,
        does!(|editor, _| put_in(editor, Inlining::Plain));
    "inline-deep" "Put in the content down to the last file" ["Inline Selection Recursively"] [] has_marked,
        does!(|editor, _| put_in(editor, Inlining::Deep));
    "inline-linked" "Put in the content for now" ["Inline Selection (Linked)"] [] has_marked,
        does!(|editor, _| put_in(editor, Inlining::Linked));
    "restore" "Take the content out again" ["Revert Linked Inlining"] [] has_marked,
        does!(|editor, _| {
            change(editor, "Nothing here was put in for now", |_, part, lines| restore(part.document(), lines))
        });
    "round-lines" "Round these lines" ["Round Selection", "Round"] ["Alt+C"] has_marked,
        does!(|editor, viewing| super::now::now(editor, viewing, "round", &[]));
    "show-lines" "Show these lines again" ["Show"] ["Alt+S"] has_marked, does!(|editor, _| editor.show_selected());
    "insert-history" "Add a history line" ["Insert a history entry"] ["Ctrl+H"] can_write,
        does!(|editor, viewing| insert(editor, viewing, &editor.history_line()));
    "insert-keywords" "Add keywords" ["Insert a keywords entry"] ["Ctrl+Alt+K"] can_write,
        does!(|editor, viewing| insert(editor, viewing, "0 !KEYWORDS "));
    "insert-reference" "Add a subpart by name" ["Insert a subfile reference"] ["Ctrl+R"] can_write,
        does!(|editor, viewing| insert(editor, viewing, "1 16 0 0 0 1 0 0 0 1 0 0 0 1 "));
    "insert-mirrored" "Add a mirrored subpart by name" ["Insert a subfile reference mirrored on X"] ["Ctrl+Shift+R"]
        can_write, does!(|editor, viewing| insert(editor, viewing, "1 16 0 0 0 -1 0 0 0 1 0 0 0 1 "));
    "embed-picture" "Put a picture into the text" ["Import PNG-Image as !DATA"] [] in Edit can_write,
        Page(&Request::EmbedPicture);
    "save-embedded-pictures" "Save the pictures in these lines" ["Export !DATA as PNG-Image"] [] in File has_part,
        does!(|editor, _| Ok(Request::SavePictures(editor.embedded_pictures()?)));
    "insert-line" "Write a line" ["Add a comment or a header entry"] ["0"] in Edit can_write,
        does!(|editor, viewing| insert(editor, viewing, ""));
    "insert-at-cursor" "Add at the text cursor" ["Insert Objects Behind The Cursor Position (Text Editor)"] ["I"]
        in Edit always, does!(insert_at_cursor);
    "tie-point" "Change this point in all lines" ["Single Vertex Modification", "SyncEdit"] ["Alt+Shift+R"]
        can_write, does!(tie);
    "untie-point" "Change points in one line only" ["End SyncEdit"] ["Escape"] ties_point, does!(untie);
    "larger-text" "Larger text" ["Increase text size"] ["Ctrl++", "Ctrl+="] always,
        does!(|_, viewing| resize(viewing, viewing.places.text_size + 1));
    "smaller-text" "Smaller text" ["Decrease text size"] ["Ctrl+-"] always,
        does!(|_, viewing| resize(viewing, viewing.places.text_size.saturating_sub(1)));
    "show-in-text" "Show in the text" ["Show Selection in Text Editor"] [] in Select has_selection,
        does!(show_selected);
    "join-lines" "Put the lines together" ["Join Selection (Text Editor)"] [] in Edit
        |editor| can_write(editor).and_then(|()| has_selection(editor)), does!(join);
    "reopen" "Open the closed part again" [] [] in File |editor| if editor.can_reopen() { Ok(()) } else { Err(Problem::Nothing("closed part")) }, does!(|editor, _| editor.reopen());
}

fn ties_point(editor: &Editor) -> Result<(), Problem> {
    needs(editor, Part::ties_point, Problem::Nothing("point that changes in several lines"))
}

fn can_write(editor: &Editor) -> Result<(), Problem> {
    needs(editor, |part| !part.is_read_only(), Problem::ReadOnly)
}

fn has_marked(editor: &Editor) -> Result<(), Problem> {
    can_write(editor)?;
    needs(editor, |part| !part.marked.is_empty(), Problem::Nothing("line with the cursor"))
}

fn find(_: &mut Editor, viewing: &mut Viewing) -> Result<(), Problem> {
    viewing.writing.search = Some(viewing.writing.search.map_or(0, |search| search.wrapping_add(1)));
    show(viewing, Tab::Text)
}

fn insert_at_cursor(editor: &mut Editor, _: &mut Viewing) -> Result<&'static str, Problem> {
    editor.inserts_at_cursor = !editor.inserts_at_cursor;
    let at_cursor = "New lines go below the text cursor";
    Ok(if editor.inserts_at_cursor { at_cursor } else { "New lines go to the end" })
}

fn untie(editor: &mut Editor, _: &mut Viewing) -> Result<String, Problem> {
    editor.untie_point();
    Ok("Points change in one line only".into())
}

fn tie(editor: &mut Editor, viewing: &mut Viewing) -> Result<String, Problem> {
    if ties_point(editor).is_ok() {
        return untie(editor, viewing);
    }
    let count = editor.tie_point(None)?;
    Ok(format!("{} together now", counted(count, "line changes", "lines change")))
}

fn resize(viewing: &mut Viewing, size: u8) -> Result<(), Problem> {
    viewing.places.text_size = size.min(Places::LARGEST_TEXT);
    Ok(())
}

fn show_selected(editor: &mut Editor, viewing: &mut Viewing) -> Result<(), Problem> {
    viewing.writing.show = Some(Show::line(editor.next_selected()?));
    show(viewing, Tab::Text)
}

/// Opens the place of the text with this in it.
pub(crate) fn show(viewing: &mut Viewing, tab: Tab) -> Result<(), Problem> {
    viewing.places.text = true;
    viewing.writing.tab = tab;
    Ok(())
}

fn insert(editor: &mut Editor, viewing: &mut Viewing, line: &str) -> Result<(), Problem> {
    viewing.writing.show = Some(Show::new(editor.insert_text(line)?, Keys::Suggestions));
    show(viewing, Tab::Text)
}

fn fix_lines(editor: &mut Editor, _: &mut Viewing) -> Result<String, Problem> {
    Ok(match editor.fix_marked()? {
        0 => "Nothing here can be fixed".to_owned(),
        count => fixed(count),
    })
}

fn fixed(count: usize) -> String {
    counted(count, "problem fixed", "problems fixed")
}

fn fix_all(editor: &mut Editor, _: &mut Viewing) -> Result<String, Problem> {
    let count = editor.fix_all()?;
    Ok(match (count, editor.issues().len()) {
        (0, 0) => "No problems".to_owned(),
        (count, 0) => format!("{}, none left", fixed(count)),
        (count, left) => format!("{}, {left} left for you", fixed(count)),
    })
}

/// Shows the lines that commands work on as the ones that are selected in the text.
fn show_marked(viewing: &mut Viewing, part: &Part) {
    let position = |line: &LineId| part.document().position(*line);
    let marked: BTreeSet<usize> = part.marked.iter().filter_map(position).collect();
    let marked: Vec<usize> = marked.into_iter().collect();
    let cursor = part.cursor.as_ref().and_then(|(line, _)| position(line));
    let mut blocks: Vec<&[usize]> = marked.chunk_by(|a, b| a + 1 == *b).collect();
    blocks.sort_by_key(|block| cursor.is_some_and(|at| block.contains(&at)));
    let span = |block: &[usize]| {
        let (first, last) = (block[0], block[block.len() - 1]);
        let end = part.document().line_at(last).map_or(0, |line| line.text().len());
        let start = if first == last { end } else { 0 };
        Span { start: Mark { line: first, column: start }, end: Mark { line: last, column: end } }
    };
    if !blocks.is_empty() {
        viewing.writing.show = Some(Show { spans: blocks.into_iter().map(span).collect(), keys: Keys::Text });
    }
}

/// Takes these words from the beginning of lines, or puts them there.
fn toggle(editor: &mut Editor, viewing: &mut Viewing, words: &str) -> Result<(), Problem> {
    let part = editor.shown()?;
    let changed = |line: &LineId| {
        let line = part.document().line(*line)?;
        let text = line.text().strip_prefix(words).map(|text| text.strip_prefix(' ').unwrap_or(text));
        Some(Change::Replace(line.id(), text.map_or_else(|| format!("{words} {}", line.text()), str::to_owned)))
    };
    let edit: Edit = part.marked.iter().filter_map(changed).collect();
    editor.edit(&edit, Select::Same, Step::New)?;
    show_marked(viewing, editor.shown()?);
    Ok(())
}

/// Moves every marked line past the one beside it, or leaves it where the part begins or ends. Lines that belong
/// together stay together.
fn move_lines(editor: &mut Editor, viewing: &mut Viewing, up: bool) -> Result<(), Problem> {
    let part = editor.shown()?;
    let document = part.document();
    let marked: BTreeSet<usize> = part.marked.iter().filter_map(|line| document.position(*line)).collect();
    let (Some(first), Some(last)) = (marked.first(), marked.last()) else { return Ok(()) };
    let whole = |at: usize| document.whole(at..=at);
    let (first, last) = (*whole(*first).start(), *whole(*last).end());
    let start = first.checked_sub(1).map_or(first, |before| *whole(before).start());
    let end = document.line_at(last + 1).map_or(last, |_| *whole(last + 1).end());
    let next = |group: &RangeInclusive<usize>| (*group.end() < end).then(|| whole(group.end() + 1));
    let groups = std::iter::successors(Some(whole(start)), next);
    let mut groups: Vec<_> = groups.map(|group| (marked.range(group.clone()).next().is_some(), group)).collect();
    let pairs = 0..groups.len() - 1;
    let pairs: Vec<usize> = if up { pairs.collect() } else { pairs.rev().collect() };
    for pair in pairs {
        let [(before, _), (after, _)] = [&groups[pair], &groups[pair + 1]];
        if before != after && *after == up {
            groups.swap(pair, pair + 1);
        }
    }
    let order: Vec<usize> = groups.iter().flat_map(|(_, group)| group.clone()).collect();
    if order.is_sorted() {
        return Ok(());
    }
    let cursor = part.cursor.and_then(|(line, _)| document.position(line));
    let moved = groups.iter().flat_map(|(is_marked, group)| group.clone().map(|_| *is_marked));
    let moved: Vec<usize> = (start..).zip(moved).filter_map(|(at, is_marked)| is_marked.then_some(at)).collect();
    editor.arrange(start, &order)?;
    let part = editor.part_mut()?;
    let line = |at: usize| part.document().line_at(at).map(|line| line.id());
    let cursor = cursor.and_then(|cursor| order.iter().position(|at| *at == cursor)).and_then(|at| line(start + at));
    (part.marked, part.cursor) = (moved.into_iter().filter_map(line).collect(), cursor.map(|line| (line, 0)));
    show_marked(viewing, part);
    Ok(())
}

/// Changes the lines that commands work on, or says why nothing does.
fn change(
    editor: &mut Editor,
    otherwise: &'static str,
    make: impl Fn(&Editor, &Part, &BTreeSet<LineId>) -> Edit,
) -> Result<Option<&'static str>, Problem> {
    let part = editor.shown()?;
    let edit = make(editor, part, &part.marked.iter().copied().collect());
    if edit.is_empty() {
        return Ok(Some(otherwise));
    }
    editor.edit(&edit, Select::Same, Step::New).map(|()| None)
}

fn put_in(editor: &mut Editor, how: Inlining) -> Result<Option<&'static str>, Problem> {
    let message = change(editor, "Put the text cursor on a line with a file first", |editor, part, lines| {
        inline(part.document(), part.file(), editor.library(), lines, how)
    })?;
    let part = editor.shown()?;
    let mut lines = part.marked().iter().filter_map(|line| part.document().line(*line));
    let named =
        lines.find_map(|line| if let Meaning::Reference(file) = line.meaning() { Some(&file.name) } else { None });
    match (message, named) {
        (Some(_), Some(name)) => Err(match editor.library().find(name) {
            Found::Missing => Problem::NoFile(name.clone()),
            Found::NotLoaded(_) => Problem::NotLoaded(name.clone()),
            Found::Here(..) => Problem::UsesItself(name.clone()),
        }),
        (message, _) => Ok(message),
    }
}

/// Puts all selected lines below the first one.
fn join(editor: &mut Editor, viewing: &mut Viewing) -> Result<(), Problem> {
    let part = editor.shown()?;
    let document = part.document();
    let selected = part.selection().lines.iter().filter_map(|line| document.position(*line));
    let together: BTreeSet<usize> = selected.flat_map(|at| document.start_of(at)..=at).collect();
    let (Some(first), Some(last)) = (together.first().copied(), together.last().copied()) else {
        return Err(Problem::NothingSelected);
    };
    let others = (first..=last).filter(|at| !together.contains(at));
    let order: Vec<usize> = together.iter().copied().chain(others).collect();
    editor.arrange(first, &order)?;
    viewing.writing.show = Some(Show::line(first));
    show(viewing, Tab::Text)
}
