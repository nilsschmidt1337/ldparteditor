//! For tests: the official library, and what the original program made of the same files.
//!
//! `oracle/setup` fetches both, `oracle/record` runs the jobs in `jobs.tsv` through the original. Tests that need
//! them are marked `#[ignore = "needs oracle/setup"]`.

#![allow(clippy::panic, reason = "only tests use it, and they may stop")]

pub mod selection;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use decimal::Decimal;
use ldraw::{Document, FileKey, Layer, Library, Palette, Point, flatten};

/// One thing the original did.
#[derive(Clone, Debug)]
pub struct Job {
    /// The name of its result.
    pub name: String,
    /// The file it worked on.
    pub input: PathBuf,
    /// The tool.
    pub tool: String,
    /// The settings that differ from the usual ones, by name. `view` and `handle` are among them.
    pub settings: BTreeMap<String, String>,
    /// The numbers of the selected lines, from 1. Without them everything is selected.
    pub lines: Option<BTreeSet<usize>>,
    /// Single selected shapes of files: the number of the line, and the place of the shape behind it, from 0.
    pub inside: BTreeSet<(usize, u32)>,
    /// The points that are selected as well.
    pub points: Vec<Point>,
    /// What the result is.
    pub shows: Shows,
}

/// What a result is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shows {
    /// The text of the part.
    Part,
    /// The text of the part without the lines that aren't shown.
    Shown,
    /// What is selected, but for solid bodies.
    Selection,
    /// Which solid bodies are selected. The original keeps them apart.
    Bodies,
    /// Where the handles are.
    Handle,
}

impl Job {
    /// The part it worked on.
    pub fn part(&self) -> Document {
        read(&self.input)
    }

    /// What came out.
    pub fn result(&self) -> String {
        let path = reference().join("results").join(&self.name);
        fs::read_to_string(&path).unwrap_or_else(|_| panic!("run oracle/record: {} is missing", self.name))
    }
}

impl Job {
    /// How our result differs from the original's, apart from what `fixes.tsv` lists. Lines may be in any order.
    /// Numbers may differ by `tolerance`, and it makes no difference from which end an edge or from which corner a
    /// surface is written. The fix `fronts` allows surfaces to face the other way, and `diagonals` allows the original
    /// to draw a diagonal across a flat rectangle of ours, or to divide it there, and also the other way round.
    /// `corners` allows surfaces to differ in one corner.
    pub fn differences(&self, ours: &str, tolerance: f64) -> Vec<String> {
        let has = |fix| self.fixes().any(|own| own == fix);
        let fixes = Allowed { fronts: has("fronts"), diagonals: has("diagonals"), corners: has("corners") };
        self.unexpected(differences(ours, &self.result(), tolerance, fixes))
    }

    /// Leaves out the differences that `fixes.tsv` lists. The fix `hidden` allows the original to have conditional lines
    /// that never show.
    pub fn unexpected(&self, mut found: Vec<String>) -> Vec<String> {
        let is_hidden = |difference: &String| {
            let line = difference.strip_prefix("only theirs: ").map(Document::parse);
            line.is_some_and(|line| line.lines().filter_map(|line| line.meaning().shape()).any(|it| it.is_never_seen()))
        };
        found.retain(|difference| {
            self.fixes().all(|fix| fix != difference && !(fix == "hidden" && is_hidden(difference)))
        });
        found
    }

    fn fixes(&self) -> impl Iterator<Item = &'static str> {
        let fixes = include_str!("../fixes.tsv").lines().map(|line| line.split('\t'));
        fixes.filter_map(|mut words| if words.next()? == self.name { words.next() } else { None })
    }
}

fn reference() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../.reference")
}

fn read(path: &Path) -> Document {
    Document::read(&fs::read(path).unwrap_or_else(|error| panic!("run oracle/setup: {}: {error}", path.display())))
}

/// The numbers of lines that `7` or `3-9` stand for; none for anything else.
fn numbers(range: &str) -> std::ops::RangeInclusive<usize> {
    let (first, last) = range.split_once('-').unwrap_or((range, range));
    let number = |text: &str| text.parse().ok();
    number(first).unwrap_or(1)..=number(last).unwrap_or(0)
}

/// The lines and the single shapes of files that something like `3,7-9,12#4` means.
pub fn marked(what: &str) -> (BTreeSet<usize>, BTreeSet<(usize, u32)>) {
    let inside = what.split(',').filter_map(|word| word.split_once('#'));
    let inside = inside.filter_map(|(line, place)| Some((line.parse().ok()?, place.parse().ok()?)));
    (what.split(',').flat_map(numbers).collect(), inside.collect())
}

/// The jobs of a tool.
pub fn jobs(tool: &str) -> Vec<Job> {
    let line = |line: &str| {
        let mut words = line.split('\t');
        let (name, file) = (words.next()?.to_owned(), words.next()?);
        let input = match file.split_once('/') {
            Some(("library", file)) => reference().join("library").join(file),
            Some(("samples", _)) => Path::new(env!("CARGO_MANIFEST_DIR")).join(file),
            _ => reference().join("original/test").join(file),
        };
        let tool = words.next()?.to_owned();
        let settings = words.filter_map(|word| word.split_once('=')).map(|(a, b)| (a.into(), b.into()));
        let mut settings: BTreeMap<String, String> = settings.collect();
        let selected = settings.remove("select").filter(|what| what != "all");
        let (lines, inside) = selected.map(|what| marked(&what)).unzip();
        let points = settings.remove("points").unwrap_or_default();
        let points = points.split(';').filter_map(|point| {
            let mut numbers = point.split_whitespace().filter_map(|number| number.parse().ok());
            Some(Point::new(numbers.next()?, numbers.next()?, numbers.next()?))
        });
        let points = points.collect();
        let shows = match settings.remove("result").as_deref() {
            None => Shows::Part,
            Some("shown") => Shows::Shown,
            Some("selection") => Shows::Selection,
            Some("bodies") => Shows::Bodies,
            Some("handle") => Shows::Handle,
            Some(other) => panic!("{name}: result={other}"),
        };
        Some(Job { name, input, tool, settings, lines, inside: inside.unwrap_or_default(), points, shows })
    };
    let all = include_str!("../jobs.tsv").lines().filter(|line| !line.starts_with('#')).filter_map(line);
    all.filter(|job| job.tool == tool).collect()
}

/// The official library, without the contents of its files.
pub fn library() -> Library {
    let root = reference().join("library");
    let mut library = Library::default();
    let mut folders = vec![root.join("parts"), root.join("p")];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(&folder).unwrap_or_else(|_| panic!("run oracle/setup")).flatten() {
            let path = entry.path();
            if path.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|extension| extension == "dat") {
                let name = path.strip_prefix(&root).unwrap_or(&path).to_string_lossy();
                library.list(FileKey::new(Layer::Official, &name));
            }
        }
    }
    library
}

/// Adds the files in the folder of a sample, which it may refer to.
pub fn add_neighbours(library: &mut Library, job: &Job) {
    library.clear(Layer::Beside);
    if job.input.starts_with(reference().join("library")) {
        return;
    }
    for entry in job.input.parent().and_then(|folder| fs::read_dir(folder).ok()).into_iter().flatten().flatten() {
        let path = entry.path();
        if let (Some("dat"), Some(name)) = (path.extension().and_then(|e| e.to_str()), path.file_name()) {
            library.insert(FileKey::new(Layer::Beside, &name.to_string_lossy()), read(&path));
        }
    }
}

/// Loads the contents of all files that a part needs.
pub fn load(library: &mut Library, document: &Document) {
    loop {
        let wanted = flatten(document, None, library).not_loaded;
        if wanted.is_empty() {
            return;
        }
        for file in wanted {
            let content = read(&reference().join("library").join(&*file.path));
            library.insert(file, content);
        }
    }
}

/// The official colour table.
pub fn palette() -> Palette {
    Palette::read(&read(&reference().join("library/LDConfig.ldr")).text())
}

/// The fixes that allow whole kinds of differences, as [`Job::differences`] explains them.
#[derive(Clone, Copy)]
struct Allowed {
    fronts: bool,
    diagonals: bool,
    corners: bool,
}

/// Lines that only one of the two texts has. Empty lines don't count.
fn differences(ours: &str, theirs: &str, tolerance: f64, fixes: Allowed) -> Vec<String> {
    let words = |text| -> Vec<Words> {
        let lines = str::lines(text).filter(|line| !line.trim().is_empty());
        lines.map(|line| Words::new(line, fixes.fronts)).collect()
    };
    let (mut ours, mut theirs) = (words(ours), words(theirs));
    ours.sort_by(Words::order);
    theirs.sort_by(Words::order);
    let mut only_ours = Vec::new();
    let mut from = 0;
    for line in &ours {
        // Lines that may be equal lie close together, but tiny differences can change their order a little.
        while theirs.get(from).is_some_and(|other| other.taken || other.first() < line.first() - 2.0 * tolerance) {
            from += 1;
        }
        let near = theirs[from..].iter_mut().take_while(|other| other.first() <= line.first() + 2.0 * tolerance);
        match near.into_iter().find(|other| !other.taken && other.equals(line, tolerance)) {
            Some(other) => other.taken = true,
            None => only_ours.push(line),
        }
    }
    let mut only_theirs: Vec<_> = theirs.iter().filter(|line| !line.taken).collect();
    if fixes.diagonals {
        let is = |line: &Words, kind| line.head.first() == Some(&kind);
        let is_across = |line: &Words, quad: &Words| is(quad, "4") && quad.has_corners(line, tolerance);
        only_ours.retain(|line| only_theirs.iter().filter(|half| is(half, "3") && is_across(half, line)).count() != 2);
        only_theirs.retain(|line| {
            let in_ours = (is(line, "3") || is(line, "5")) && ours.iter().any(|quad| is_across(line, quad));
            // Of one with a corner that goes straight on, ours is a single triangle.
            let halves = only_ours.iter().filter(|half| is(half, "3") && is_across(half, line));
            let covered = halves.map(|half| half.area()).reduce(|sum, half| sum + half);
            !in_ours && covered.is_none_or(|covered| (covered - line.area()).length() > 1e-3)
        });
        only_ours.retain(|line| !is(line, "3") || !theirs.iter().any(|quad| !quad.taken && is_across(line, quad)));
    }
    if fixes.corners {
        let has_other =
            |line: &Words, others: &[&Words]| others.iter().any(|other| line.differs_in_a_corner(other, tolerance));
        let (all_ours, all_theirs) = (only_ours.clone(), only_theirs.clone());
        only_ours.retain(|line| !has_other(line, &all_theirs));
        only_theirs.retain(|line| !has_other(line, &all_ours));
    }
    let only_ours = only_ours.iter().map(|line| format!("only ours:   {}", line.text));
    only_ours.chain(only_theirs.iter().map(|line| format!("only theirs: {}", line.text))).collect()
}

struct Words<'a> {
    text: &'a str,
    head: Vec<&'a str>,
    numbers: Vec<f64>,
    taken: bool,
}

impl<'a> Words<'a> {
    /// Splits a line into what must be the same and its coordinates. With `either_side` surfaces don't say which side
    /// is their front.
    fn new(text: &'a str, either_side: bool) -> Self {
        // The original writes these again in its own way.
        let normal = if text == "0 BFC CERTIFY INVERTNEXT" { "0 BFC INVERTNEXT" } else { text };
        let words: Vec<&str> = normal.split_whitespace().collect();
        let start = match words.first() {
            Some(&"1" | &"2" | &"3" | &"4" | &"5") => 2,
            _ if normal.starts_with("0 !LPE VERTEX ") => 3,
            // These have a colour, too.
            _ if matches!(words[..], ["0", "!LPE", "DISTANCE" | "PROTRACTOR", ..]) => 4,
            _ => words.len(),
        };
        let end = if words.first() == Some(&"1") { 14.min(words.len()) } else { words.len() };
        let mut head = words[..start.min(end)].to_vec();
        head.extend(&words[end..]);
        let numbers = words[start.min(end)..end].iter();
        let mut numbers: Vec<_> =
            numbers.map(|word| word.parse::<Decimal>().map_or(f64::NAN, Decimal::to_f64)).collect();
        if let (Some(&"2" | &"5"), [_, _, _, _, _, _, ..]) = (words.first(), &numbers[..]) {
            let order = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| a.total_cmp(b)).find(|order| order.is_ne());
            let (points, _) = numbers.as_chunks_mut::<3>();
            points.chunks_mut(2).filter(|pair| pair.len() == 2).for_each(|pair| {
                pair.sort_by(|a, b| order(a, b).unwrap_or(std::cmp::Ordering::Equal));
            });
        }
        if let Some(&"3" | &"4") = words.first() {
            let (points, _) = numbers.as_chunks_mut::<3>();
            // Close numbers count as equal, or a tiny difference would make another corner the lowest one.
            let order = |a: &[f64; 3], b: &[f64; 3]| {
                let unequal = a.iter().zip(b).find(|(a, b)| (*a - *b).abs() > 1e-6);
                unequal.map_or(std::cmp::Ordering::Equal, |(a, b)| a.total_cmp(b))
            };
            let lowest = (0..points.len()).min_by(|a, b| order(&points[*a], &points[*b])).unwrap_or(0);
            points.rotate_left(lowest);
            if let [_, next, .., last] = points
                && either_side
                && order(last, next).is_lt()
            {
                points[1..].reverse();
            }
        }
        Self { text, head, numbers, taken: false }
    }

    fn first(&self) -> f64 {
        self.numbers.first().copied().unwrap_or(0.0)
    }

    fn order(&self, other: &Self) -> std::cmp::Ordering {
        self.first().total_cmp(&other.first())
    }

    /// Whether all points of another line are corners of this one.
    fn has_corners(&self, other: &Self, tolerance: f64) -> bool {
        let is_near = |a: &[f64; 3], b: &[f64; 3]| a.iter().zip(b).all(|(a, b)| (a - b).abs() <= tolerance);
        let corners = self.numbers.as_chunks::<3>().0;
        other.numbers.as_chunks::<3>().0.iter().all(|point| corners.iter().any(|corner| is_near(corner, point)))
    }

    /// Whether two surfaces have all corners but one in common.
    fn differs_in_a_corner(&self, other: &Self, tolerance: f64) -> bool {
        let count = |line: &Self| line.numbers.len() / 3;
        let [ours, theirs] = [self, other].map(|line| line.numbers.as_chunks::<3>().0);
        let is_near = |a: &[f64; 3], b: &[f64; 3]| a.iter().zip(b).all(|(a, b)| (a - b).abs() <= tolerance);
        let common = ours.iter().filter(|a| theirs.iter().any(|b| is_near(a, b))).count();
        self.head == other.head && matches!(self.head.first(), Some(&"3" | &"4")) && common + 1 == count(self)
    }

    /// The area of a surface as the length of the way that its front points. Bent halves have the one of their whole.
    fn area(&self) -> mesh::Vector {
        let corners: Vec<_> = self.numbers.as_chunks::<3>().0.iter().map(|point| mesh::Vector(*point)).collect();
        let around = corners.windows(2).map(|side| (side[0] - corners[0]).cross(side[1] - corners[0]));
        around.fold(mesh::Vector::ZERO, |sum, part| sum + part) * 0.5
    }

    fn equals(&self, other: &Self, tolerance: f64) -> bool {
        self.head == other.head
            && self.numbers.len() == other.numbers.len()
            && self.numbers.iter().zip(&other.numbers).all(|(a, b)| (a - b).abs() <= tolerance)
    }
}
