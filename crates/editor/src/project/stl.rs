use std::fmt::Display;

use ldraw::{Author, Document, Kind};
use thiserror::Error;
use tools::counted;

use super::header::header;

/// What came out of an STL file.
#[derive(Clone, Debug)]
pub struct Imported {
    /// The part, with one triangle for each facet. Nothing is scaled or turned.
    pub document: Document,
    /// How many facets there are.
    pub facets: usize,
    /// How many of them can't be read and were left out.
    pub faulty: usize,
}

impl Imported {
    /// What to tell about it.
    pub fn summary(&self) -> String {
        let read = counted(self.facets, "triangle", "triangles");
        if self.faulty == 0 { read } else { format!("{read}, {} more couldn't be read", self.faulty) }
    }
}

/// Why a file can't be taken as an STL file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum WrongStl {
    /// It has no triangle that can be read.
    #[error("There is no surface in this file")]
    Empty,
    /// It holds less than it says itself: it is cut off, or something else.
    #[error("This is no STL file, or it is cut off: only {there} of its {said} triangles are there")]
    CutOff {
        /// How many triangles it says it has.
        said: u32,
        /// How many there could be at most.
        there: usize,
    },
}

/// How many bytes an STL file with numbers has before its first facet, and for each one.
const HEAD: usize = 84;
const FACET: usize = 50;

/// Reads an STL file, as text or as numbers.
pub fn read_stl(bytes: &[u8], name: &str, author: &Author) -> Result<Imported, WrongStl> {
    let mut lines = header(author, Kind::Part, name, "STL-Import");
    lines.extend(["0 BFC CERTIFY CCW", ""].map(str::to_owned));
    let before = lines.len();
    // Some programs also begin files of numbers with "solid", but their count alone has a byte that no text has.
    let start = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes).trim_ascii_start();
    let is_solid = start.get(..5).is_some_and(|word| word.eq_ignore_ascii_case(b"solid"));
    let faulty = if is_solid && !bytes.contains(&0) {
        text(&String::from_utf8_lossy(bytes), &mut lines)
    } else {
        let (facets, faulty) = numbers(bytes)?;
        lines.extend(facets);
        faulty
    };
    let facets = lines.len() - before;
    if facets == 0 {
        return Err(WrongStl::Empty);
    }
    lines.push(String::new());
    Ok(Imported { document: Document::parse(&lines.join("\r\n")), facets, faulty })
}

fn triangle<T: Display>(numbers: impl IntoIterator<Item = T>) -> String {
    numbers.into_iter().fold(String::from("3 16"), |line, number| format!("{line} {number}"))
}

/// Every `endfacet` closes a facet. Its corners are the lines with `vertex` before it.
fn text(text: &str, lines: &mut Vec<String>) -> usize {
    let mut corners: Vec<&str> = Vec::new();
    let mut faulty = 0;
    for line in text.lines() {
        let mut words = line.split_ascii_whitespace();
        match words.next().map(str::to_ascii_lowercase).as_deref() {
            Some("facet") => corners.clear(),
            Some("vertex") => corners.extend(words),
            Some("endfacet") => {
                let is_number = |word: &&str| word.parse::<f64>().is_ok_and(f64::is_finite);
                if corners.len() == 9 && corners.iter().all(is_number) {
                    lines.push(triangle(corners.drain(..)));
                } else {
                    faulty += 1;
                }
            }
            _ => {}
        }
    }
    faulty
}

/// Reads the facets behind the head, each with its direction, three corners and two bytes without a meaning, and counts
/// those that can't be read. Some programs say that there are 0 of them if they don't know the number.
fn numbers(bytes: &[u8]) -> Result<(Vec<String>, usize), WrongStl> {
    let said = bytes.get(HEAD - 4..HEAD).and_then(|count| count.try_into().ok()).map(u32::from_le_bytes);
    let (Some(said), Some(rest)) = (said, bytes.get(HEAD..)) else { return Err(WrongStl::Empty) };
    let (facets, _) = rest.as_chunks::<FACET>();
    let count = if said == 0 { facets.len() } else { said as usize };
    let facets = facets.get(..count).ok_or(WrongStl::CutOff { said, there: facets.len() })?;
    let read = |facet: &[u8; FACET]| {
        let (corners, _) = facet[12..48].as_chunks::<4>();
        let corners: Vec<f32> = corners.iter().map(|number| f32::from_le_bytes(*number)).collect();
        corners.iter().all(|number| number.is_finite()).then(|| triangle(corners))
    };
    let lines: Vec<String> = facets.iter().filter_map(read).collect();
    let faulty = facets.len() - lines.len();
    Ok((lines, faulty))
}
