use std::ops::Range;

use miniz_oxide::deflate::compress_to_vec;

use crate::{StoreError, inflate, is_inside};

/// One file in a ZIP archive.
#[derive(Clone, Debug)]
pub struct Entry<'a> {
    /// Its path.
    pub path: String,
    content: &'a [u8],
    is_deflated: bool,
    size: usize,
}

const END: &[u8] = b"PK\x05\x06";
const FILE: &[u8] = b"PK\x01\x02";
const CONTENT: &[u8] = b"PK\x03\x04";

/// The files in a ZIP archive, which may have so many bytes together. Folders, and paths that lead out of it, are left
/// out.
pub fn entries(archive: &[u8], most: usize) -> Result<Vec<Entry<'_>>, StoreError> {
    let entries = read(archive).ok_or_else(|| StoreError::Damaged("The archive".into()))?;
    let size = entries.iter().try_fold(0_usize, |sum, entry| sum.checked_add(entry.size));
    if size.is_none_or(|size| size > most) {
        return Err(StoreError::Failed("The archive is too large".into()));
    }
    Ok(entries)
}

fn number(bytes: &[u8], at: Range<usize>) -> Option<usize> {
    Some(bytes.get(at)?.iter().rev().fold(0, |sum, byte| sum << 8 | usize::from(*byte)))
}

fn read(archive: &[u8]) -> Option<Vec<Entry<'_>>> {
    // A comment of up to 64 KB may follow the end.
    let last = archive.len().saturating_sub(END.len() + 18 + 0xFFFF);
    let end = last + archive[last..].windows(END.len()).rposition(|bytes| bytes == END)?;
    let comment = number(archive, end + 20..end + 22)?;
    archive.get(end + 22..end + 22 + comment)?;
    let count = number(archive, end + 10..end + 12)?;
    let mut at = number(archive, end + 16..end + 20)?;
    let mut entries = Vec::new();
    for _ in 0..count {
        let head = archive.get(at..)?.strip_prefix(FILE).and_then(|_| archive.get(at..at + 46))?;
        let [name, extra, comment] = [28, 30, 32].map(|from| number(head, from..from + 2));
        let name_end = at + 46 + name?;
        let path = String::from_utf8_lossy(archive.get(at + 46..name_end)?).replace('\\', "/");
        let start = number(head, 42..46)?;
        archive.get(start..)?.strip_prefix(CONTENT)?;
        let start = start + 30 + number(archive, start + 26..start + 28)? + number(archive, start + 28..start + 30)?;
        let content = archive.get(start..start.checked_add(number(head, 20..24)?)?)?;
        if is_inside(&path) {
            let is_deflated = number(head, 10..12)? == 8;
            entries.push(Entry { path, content, is_deflated, size: number(head, 24..28)? });
        }
        at = name_end + extra? + comment?;
    }
    Some(entries)
}

impl Entry<'_> {
    /// How many bytes it has.
    pub const fn size(&self) -> usize {
        self.size
    }

    /// Its bytes.
    pub fn content(&self) -> Result<Vec<u8>, StoreError> {
        let content = if self.is_deflated { inflate(self.content, self.size) } else { Some(self.content.to_owned()) };
        content.filter(|content| content.len() == self.size).ok_or_else(|| StoreError::Damaged(self.path.clone()))
    }
}

/// Makes a ZIP archive. The same files always give the same bytes.
pub fn zip(files: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut archive = Vec::new();
    let mut list = Vec::new();
    for (path, content) in files {
        let packed = compress_to_vec(content, 9);
        let start = archive.len() as u32;
        let mut head = Vec::new();
        // Version 2.0, names in UTF-8, deflated, the first day that can be written.
        [20_u16, 0x800, 8, 0, 0x21].iter().for_each(|value| head.extend(value.to_le_bytes()));
        let sizes = [crc32fast::hash(content), packed.len() as u32, content.len() as u32, path.len() as u32];
        sizes.iter().for_each(|value| head.extend(value.to_le_bytes()));
        archive.extend(CONTENT.iter().chain(&head).chain(path.as_bytes()).chain(&packed));
        list.extend(FILE.iter().chain(&[20, 0]).chain(&head).chain(&[0; 10]).chain(&start.to_le_bytes()));
        list.extend(path.as_bytes());
    }
    let start = archive.len() as u32;
    let count = (files.len() as u16).to_le_bytes();
    archive.extend(&list);
    archive.extend(END.iter().chain(&[0; 4]).chain(&count).chain(&count));
    archive.extend((list.len() as u32).to_le_bytes().iter().chain(&start.to_le_bytes()).chain(&[0; 2]));
    archive
}
