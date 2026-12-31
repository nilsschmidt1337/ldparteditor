//! Reads the whole official library. Needs `oracle/setup`.

#![allow(clippy::unwrap_used, clippy::panic, reason = "a test may stop")]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use ldraw::{Author, Checks, Document, FileKey, IssueKind, Layer, Library, Limits, Meaning, Subject};

fn library() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.reference/library")
}

fn files(folder: &Path, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files(&path, found);
        } else if path.extension().is_some_and(|extension| extension == "dat") {
            found.push(path);
        }
    }
}

#[test]
#[ignore = "needs the official library"]
fn every_official_file_is_understood_and_comes_back() {
    let mut all = Vec::new();
    files(&library(), &mut all);
    let (mut lines, mut faulty) = (0, Vec::new());
    let start = Instant::now();
    for path in &all {
        let bytes = fs::read(path).unwrap();
        let document = Document::read(&bytes);
        assert!(document.text().as_bytes() == bytes, "{}", path.display());
        lines += document.len();
        faulty.extend(document.lines().filter_map(|line| match line.meaning() {
            Meaning::Faulty(fault) => Some(format!("{fault:?} {}: {}", path.display(), line.text())),
            _ => None,
        }));
    }
    println!("{} files, {lines} lines, {} faulty, {:?}", all.len(), faulty.len(), start.elapsed());
    println!("{}", faulty.iter().take(30).cloned().collect::<Vec<_>>().join("\n"));
    assert!(all.len() > 30_000);
}

/// How many files of the official library have a header that isn't as it should be. The library is the judge here: a
/// rule that many of its files break is no rule.
#[test]
#[ignore = "needs the official library"]
fn official_headers_follow_the_rules() {
    let mut all = Vec::new();
    files(&library(), &mut all);
    let (palette, author, empty) = (Arc::default(), Author::default(), Arc::new(Library::default()));
    let mut found: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for path in &all {
        let name = path.strip_prefix(library()).unwrap().to_string_lossy().into_owned();
        let whole = Document::read(&fs::read(path).unwrap());
        let is_drawn = |line: &&Arc<ldraw::Line>| matches!(line.meaning(), Meaning::Shape(_) | Meaning::Reference(_));
        let head = whole.lines().take_while(|line| !is_drawn(line)).map(|line| line.text()).collect::<Vec<_>>();
        let document = Document::parse(&head.join("\n"));
        let file = FileKey::new(Layer::Official, &name);
        let limits = Limits::default();
        let subject = Subject {
            document: &document,
            name: "",
            file: Some(&file),
            library: &empty,
            palette: &palette,
            limits,
            author: &author,
        };
        for issue in Checks::default().follow(&subject).iter() {
            if issue.kind >= IssueKind::Missing {
                let line = issue.line.and_then(|line| document.line(line)).map_or("", |line| line.text());
                let words = format!("{:?} {}", issue.kind, issue.words(&document));
                found.entry(words).or_default().push(format!("{name}: {line}"));
            }
        }
    }
    for (kind, files) in &found {
        println!("{:6} {kind}\n       {}", files.len(), files[..files.len().min(12)].join("\n       "));
    }
    assert!(found.values().all(|files| files.len() * 1000 < all.len()));
}
