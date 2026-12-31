use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use ldraw::{Document, FileKey, Found, Layer, Library, title};
use miniz_oxide::inflate::decompress_to_vec_with_limit;
use serde::{Deserialize, Serialize};

use crate::StoreError;

/// A library as few small files that never change: an index and blocks, each with some files in it. A page loads the
/// index and then only the blocks that a part needs.
///
/// In the folder of a pack, `index` and the blocks, which are named `0`, `1` and so on, are compressed with Deflate.
/// The index is text: the release, then one line for each file with path, title, block, start, length and the numbers
/// of the files it refers to, divided by tabs.
#[derive(Debug, Default)]
pub struct Pack {
    /// Which release it holds.
    pub release: String,
    files: Vec<PackedFile>,
    positions: HashMap<Arc<str>, u32>,
}

/// A file in a [`Pack`].
#[derive(Clone, Debug)]
pub struct PackedFile {
    /// Its path as spelled in the library.
    pub path: Arc<str>,
    /// Its first line.
    pub title: Arc<str>,
    /// The block it is in.
    pub block: u32,
    start: usize,
    length: usize,
    uses: Box<[u32]>,
}

/// Which packs there are. It is written as JSON beside their folders.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shelf {
    /// Where the files belong.
    pub layer: Layer,
    /// The folder of the pack. Its name changes with what is in it.
    pub folder: String,
    /// Which release it holds.
    pub release: String,
    /// How many blocks it has.
    pub blocks: u32,
}

/// What [`build`] makes: contents that aren't compressed yet.
#[derive(Debug)]
pub struct Built {
    /// The index.
    pub index: Vec<u8>,
    /// The blocks in their order.
    pub blocks: Vec<Vec<u8>>,
}

/// About how large a block is, before it is compressed.
const BLOCK: usize = 96 * 1024;
/// Whatever is unpacked in a page may not be larger, so that a damaged file can't take all memory.
pub const LARGEST: usize = 256 << 20;

/// Undoes Deflate. Nothing if the bytes are damaged or give more than `limit`.
pub fn inflate(bytes: &[u8], limit: usize) -> Option<Vec<u8>> {
    decompress_to_vec_with_limit(bytes, limit).ok()
}

/// Puts files into a pack.
pub fn build(release: &str, mut files: Vec<(String, Vec<u8>)>) -> Built {
    // What every part needs is together at the start: the colours and licences, then the basic forms.
    let place = |path: &str| (path.contains('/'), !path.starts_with("p/"));
    files.sort_by(|(a, _), (b, _)| (place(a), a).cmp(&(place(b), b)));
    let key = |path: &str| FileKey::new(Layer::Official, path);
    let mut library = Library::default();
    let mut positions = HashMap::new();
    for (at, (path, _)) in files.iter().enumerate() {
        library.list(key(path));
        positions.insert(key(path), at);
    }
    let mut index = format!("{}\n", release.replace(['\n', '\t'], " "));
    let mut blocks: Vec<Vec<u8>> = vec![Vec::new()];
    for (path, content) in &files {
        let is_part = path.to_ascii_lowercase().ends_with(".dat");
        let document = if is_part { Document::read(content) } else { Document::default() };
        let mut uses = BTreeSet::<usize>::new();
        for reference in document.references() {
            if let Found::NotLoaded(file) = library.find(&reference.name) {
                uses.extend(positions.get(&file));
            }
        }
        if blocks.last().is_some_and(|block| !block.is_empty() && block.len() + content.len() > BLOCK) {
            blocks.push(Vec::new());
        }
        let number = blocks.len() - 1;
        let block = &mut blocks[number];
        let uses = uses.iter().map(ToString::to_string).collect::<Vec<_>>().join(" ");
        let title = title(&document).replace('\t', " ");
        index.push_str(&format!("{path}\t{title}\t{number}\t{}\t{}\t{uses}\n", block.len(), content.len()));
        block.extend(content);
    }
    Built { index: index.into_bytes(), blocks }
}

impl Pack {
    /// Reads the index, still compressed.
    pub fn read(index: &[u8]) -> Result<Self, StoreError> {
        let damaged = || StoreError::Damaged("The index of the parts library".into());
        let text = inflate(index, LARGEST).and_then(|text| String::from_utf8(text).ok()).ok_or_else(damaged)?;
        let mut lines = text.lines();
        let release = lines.next().ok_or_else(damaged)?.to_owned();
        let files: Vec<PackedFile> = lines.map(PackedFile::read).collect::<Option<_>>().ok_or_else(damaged)?;
        if files.is_empty() || files.iter().flat_map(|file| &file.uses).any(|at| *at as usize >= files.len()) {
            return Err(damaged());
        }
        let positions = files.iter().enumerate().map(|(at, file)| (lowered(&file.path), at as u32)).collect();
        Ok(Self { release, files, positions })
    }

    /// All files.
    pub fn files(&self) -> &[PackedFile] {
        &self.files
    }

    /// The file with a path, in any spelling.
    pub fn file(&self, path: &str) -> Option<&PackedFile> {
        self.files.get(*self.positions.get(&lowered(path))? as usize)
    }

    /// Some files and all that they refer to.
    pub fn with_needed<'a>(&'a self, paths: impl IntoIterator<Item = &'a str>) -> Vec<&'a PackedFile> {
        let mut open: Vec<u32> =
            paths.into_iter().filter_map(|path| self.positions.get(&lowered(path)).copied()).collect();
        let mut found: BTreeSet<u32> = open.iter().copied().collect();
        while let Some(at) = open.pop() {
            open.extend(self.files[at as usize].uses.iter().filter(|used| found.insert(**used)));
        }
        found.into_iter().map(|at| &self.files[at as usize]).collect()
    }

    /// The files that refer to one.
    pub fn users(&self, path: &str) -> impl Iterator<Item = &PackedFile> {
        let at = self.positions.get(&lowered(path)).copied();
        self.files.iter().filter(move |file| at.is_some_and(|at| file.uses.contains(&at)))
    }
}

fn lowered(path: &str) -> Arc<str> {
    path.to_lowercase().into()
}

impl PackedFile {
    fn read(line: &str) -> Option<Self> {
        let mut words = line.split('\t');
        let (path, title) = (words.next()?.into(), words.next()?.into());
        let mut number = || words.next()?.parse::<usize>().ok();
        let (block, start, length) = (number()? as u32, number()?, number()?);
        let uses = words.next()?.split_ascii_whitespace().map(str::parse).collect::<Result<_, _>>().ok()?;
        Some(Self { path, title, block, start, length, uses })
    }

    /// Its content out of its block.
    pub fn cut(&self, block: &[u8]) -> Result<Vec<u8>, StoreError> {
        let content = block.get(self.start..).and_then(|rest| rest.get(..self.length));
        content.map(<[u8]>::to_vec).ok_or_else(|| StoreError::Damaged(self.path.to_string()))
    }
}
