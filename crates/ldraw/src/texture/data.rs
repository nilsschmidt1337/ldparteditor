//! Pictures as text in the file itself: `0 !DATA name`, then `0 !: …` with the bytes in Base64.

use serde::{Deserialize, Serialize};

const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
/// How many letters a line has.
const LINE: usize = 200;
const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
const END: &[u8] = b"\0\0\0\0IEND\xaeB`\x82";

/// How large a picture inside of a file may be.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "u32", into = "u32")]
pub struct DataLimit(u32);

impl DataLimit {
    /// The smallest and the largest limit, in kilobytes.
    pub const RANGE: [u32; 2] = [45, 1_024_000];

    /// The limit in kilobytes.
    pub const fn kilobytes(self) -> u32 {
        self.0
    }

    /// The most bytes a picture may have.
    const fn bytes(self) -> usize {
        self.0 as usize * 1000
    }
}

impl Default for DataLimit {
    fn default() -> Self {
        Self(Self::RANGE[0])
    }
}

impl From<u32> for DataLimit {
    /// The nearest limit that can be set.
    fn from(kilobytes: u32) -> Self {
        Self(kilobytes.clamp(Self::RANGE[0], Self::RANGE[1]))
    }
}

impl From<DataLimit> for u32 {
    fn from(limit: DataLimit) -> Self {
        limit.0
    }
}

/// The lines that put a file into a part, or nothing if it is empty or too large, or if a name like this doesn't
/// fit into a line.
pub fn write_data(name: &str, bytes: &[u8], limit: DataLimit) -> Option<String> {
    if name.contains(char::is_control) || bytes.is_empty() || bytes.len() > limit.bytes() {
        return None;
    }
    let letters: Vec<char> = bytes.chunks(3).flat_map(letters).collect();
    let lines = letters.chunks(LINE).map(|line| format!("0 !: {}\n", line.iter().collect::<String>()));
    Some(format!("0 !DATA {name}\n{}\n", lines.collect::<String>()))
}

/// The four letters for up to three bytes.
fn letters(bytes: &[u8]) -> [char; 4] {
    let number = (0..3).fold(0, |number, at| number << 8 | u32::from(bytes.get(at).copied().unwrap_or(0)));
    std::array::from_fn(|at| {
        let letter = LETTERS[(number >> (18 - 6 * at) & 63) as usize];
        if at > bytes.len() { '=' } else { char::from(letter) }
    })
}

/// The picture in the text of [`Outline::pictures`](crate::Outline::pictures), or nothing if it is too large or no
/// PNG of the simple kind that is allowed there. Whatever comes after its pixels is left out, as anything could be.
pub fn read_data(text: &str, limit: DataLimit) -> Option<Vec<u8>> {
    if text.len() > limit.bytes().div_ceil(3) * 4 {
        return None;
    }
    let bytes = bytes(text)?;
    let length = pixels_end(&bytes)?;
    Some([&bytes[..length], END].concat())
}

fn bytes(text: &str) -> Option<Vec<u8>> {
    let letters = text.trim_end_matches('=');
    let padding = text.len() - letters.len();
    if padding > 2 || (padding > 0 && !text.len().is_multiple_of(4)) || letters.len() % 4 == 1 {
        return None;
    }
    let values = letters.bytes().map(|letter| LETTERS.iter().position(|known| *known == letter));
    let values = values.collect::<Option<Vec<_>>>()?;
    let group = |values: &[usize]| {
        let number = (0..4).fold(0, |number, at| number << 6 | values.get(at).copied().unwrap_or(0));
        [16, 8, 0].map(|shift| (number >> shift) as u8).into_iter().take(values.len() - 1)
    };
    Some(values.chunks(4).flat_map(group).collect())
}

/// Where the pixels of a simple PNG end: without interlacing, and with 8 bits or a table of colours.
fn pixels_end(bytes: &[u8]) -> Option<usize> {
    let mut at = SIGNATURE.len();
    let first = Chunk::read(bytes.strip_prefix(SIGNATURE)?)?;
    let [.., depth, kind, 0, 0, 0] = *first.content else { return None };
    let has_table = kind == 3;
    let fits = if has_table { matches!(depth, 1 | 2 | 4 | 8) } else { depth == 8 && matches!(kind, 0 | 2 | 4 | 6) };
    if first.name != b"IHDR" || first.content.len() != 13 || !fits {
        return None;
    }
    let (mut table, mut end) = (false, None);
    while let Some(chunk) = Chunk::read(&bytes[at..]) {
        match chunk.name {
            b"IDAT" if !has_table || table => end = Some(at + chunk.length()),
            b"IDAT" => return None,
            _ if end.is_some() => break,
            b"PLTE" => table = true,
            _ => {}
        }
        at += chunk.length();
    }
    end
}

/// A piece of a PNG.
struct Chunk<'a> {
    name: &'a [u8],
    content: &'a [u8],
}

impl<'a> Chunk<'a> {
    /// The first one here, if its content is complete and right.
    fn read(bytes: &'a [u8]) -> Option<Self> {
        let (length, rest) = bytes.split_first_chunk()?;
        let (checked, rest) = rest.split_at_checked((u32::from_be_bytes(*length) as usize).checked_add(4)?)?;
        let (name, content) = checked.split_at_checked(4)?;
        let is_right = u32::from_be_bytes(*rest.first_chunk()?) == crc32fast::hash(checked);
        // Nobody reads the other kinds.
        (is_right || !matches!(name, b"IHDR" | b"PLTE" | b"tRNS" | b"IDAT")).then_some(Self { name, content })
    }

    /// With its own length, name and checksum.
    const fn length(&self) -> usize {
        self.content.len() + 12
    }
}
