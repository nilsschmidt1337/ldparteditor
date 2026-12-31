use std::ops::Range;

use ldraw::{Change, Document, Edit};
use serde::{Deserialize, Serialize};

/// Lines that say something else than before: `start..end` were replaced by `texts`. Several of them belong to the
/// same document before, so none moves another. This is how a change goes to a file or to another window.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Splice {
    start: usize,
    end: usize,
    texts: Vec<String>,
}

/// What turns one document into another, line by line.
pub fn splices(before: &Document, after: &Document) -> Vec<Splice> {
    let text = |document: &Document, at: usize| document.line_at(at).map(|line| line.text().to_owned());
    let same = |old: usize, new: usize| text(before, old) == text(after, new);
    let splice = |(mut old, mut new): (Range<usize>, Range<usize>)| {
        // Documents that were read one by one share no lines, even if they say the same.
        while !old.is_empty() && !new.is_empty() && same(old.start, new.start) {
            (old.start, new.start) = (old.start + 1, new.start + 1);
        }
        while !old.is_empty() && !new.is_empty() && same(old.end - 1, new.end - 1) {
            (old.end, new.end) = (old.end - 1, new.end - 1);
        }
        let is_changed = !old.is_empty() || !new.is_empty();
        is_changed.then(|| Splice {
            start: old.start,
            end: old.end,
            texts: new.filter_map(|at| text(after, at)).collect(),
        })
    };
    after.changed_ranges(before).into_iter().filter_map(splice).collect()
}

/// Splices as an edit of the document they were made for. Those that can't belong to it are left out.
pub fn spliced(before: &Document, splices: &[Splice]) -> Edit {
    let fitting = splices.iter().filter(|splice| splice.start <= splice.end && splice.end <= before.len());
    let changes = fitting.flat_map(|splice| -> Vec<Change> {
        let texts: Vec<&str> = splice.texts.iter().map(String::as_str).collect();
        before.splice(splice.start..splice.end, &texts).changes
    });
    changes.collect()
}

/// The edit that lets a document say what another one says.
pub fn difference(before: &Document, after: &Document) -> Edit {
    spliced(before, &splices(before, after))
}
