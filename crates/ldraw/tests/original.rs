//! Compares with what the original program made of the same files.

#![allow(clippy::unwrap_used, clippy::panic, reason = "a test may stop")]

use std::collections::HashMap;
use std::fmt::Write;

use decimal::Tidy;
use ldraw::{Document, Library, Outline, ShapeKind, flatten};

/// All shapes as lines, turned so that corners go around the front the way the part itself says.
fn text(document: &Document, library: &Library) -> String {
    let outline = Outline::new(document);
    let stated: HashMap<_, _> = outline.items.iter().map(|item| (item.line, item.clockwise)).collect();
    let mut text = String::new();
    for placed in flatten(document, None, library).shapes {
        if matches!(placed.shape.kind(), ShapeKind::Distance | ShapeKind::Protractor) {
            continue;
        }
        let turned = matches!((placed.clockwise, stated[&placed.line]), (Some(is), Some(should)) if is != should);
        let shape = if turned { placed.shape.flipped() } else { placed.shape };
        // What comes from other files is calculated, so traces of rounding are removed from it.
        let shape =
            if placed.inside.is_some() { shape.map(|point| point.map(|value| value.tidy(Tidy::Usual))) } else { shape };
        writeln!(text, "{shape}").unwrap();
    }
    text
}

#[test]
#[ignore = "needs oracle/setup"]
fn flattens_like_the_original() {
    let mut library = oracle::library();
    for job in oracle::jobs("flatten") {
        oracle::add_neighbours(&mut library, &job);
        let part = job.part();
        oracle::load(&mut library, &part);
        let mut different = job.differences(&text(&part, &library), 1e-6);
        // The original puts a point into files without content to have something to click on.
        different.retain(|line| !line.starts_with("only theirs: 0 !LPE VERTEX"));
        assert!(different.is_empty(), "{}: {different:#?}", job.name);
    }
}
