use std::fs;
use std::path::Path;

use ldraw::Layer;
use serde_json::{Value, json};
use store::{Built, Shelf, Store, build, entries};

use crate::Failure;
use crate::disk::{Disk, PACKS};

/// More than any library has.
const LARGEST: usize = 2 << 30;

/// Makes packs from libraries, each a folder or a ZIP archive as LDraw.org gives them out, and their list.
pub async fn make(out: &Path, sources: &[(Layer, &str)]) -> Result<Value, Failure> {
    let disk = Disk::new(out);
    let mut shelves = Vec::new();
    for (layer, source) in sources {
        let mut files = read(Path::new(source)).await?;
        if files.is_empty() {
            return Err(format!("There are no parts in {source}").into());
        }
        files.sort();
        let release = release(&files);
        let built = build(&release, files);
        let mark = mark(&built);
        let name = serde_json::to_value(layer)?.as_str().unwrap_or_default().to_lowercase();
        let shelf = Shelf {
            layer: *layer,
            folder: format!("{name}-{release}-{mark:016x}"),
            release,
            blocks: built.blocks.len() as u32,
        };
        let names = (0..built.blocks.len()).map(|at| at.to_string()).chain(["index".to_owned()]);
        // The index comes last, so that a pack with an index is whole.
        for (name, content) in names.zip(built.blocks.iter().chain([&built.index])) {
            let packed = miniz_oxide::deflate::compress_to_vec(content, 9);
            disk.write(&format!("{}/{name}", shelf.folder), &packed).await?;
        }
        shelves.push(shelf);
    }
    disk.write(PACKS, &serde_json::to_vec_pretty(&shelves)?).await?;
    Ok(json!({ "packs": shelves }))
}

/// The files of a library, seen from its top folder.
async fn read(source: &Path) -> Result<Vec<(String, Vec<u8>)>, Failure> {
    let mut files = Vec::new();
    if source.is_dir() {
        let disk = Disk::new(source);
        for path in disk.list().await?.into_iter().filter(|path| is_wanted(path)) {
            let content = disk.read(&path).await?;
            files.push((path, content));
        }
        return Ok(files);
    }
    let archive = fs::read(source)?;
    for entry in entries(&archive, LARGEST)? {
        let path = entry.path.strip_prefix("ldraw/").unwrap_or(&entry.path);
        if is_wanted(path) && !path.ends_with('/') {
            files.push((path.to_owned(), entry.content()?));
        }
    }
    Ok(files)
}

/// Parts, basic forms, their pictures, the colours and the licences.
fn is_wanted(path: &str) -> bool {
    let path = path.to_lowercase();
    let is_file = [".dat", ".png"].iter().any(|ending| path.ends_with(ending));
    is_file && (path.starts_with("parts/") || path.starts_with("p/"))
        || ["ldconfig.ldr", "careadme.txt", "calicense.txt", "calicense4.txt", "readme.txt"].contains(&&*path)
}

/// The newest release that a header names, or else the newest date of a change.
fn release(files: &[(String, Vec<u8>)]) -> String {
    let newest = |mark: &str, length: usize| {
        let texts = files.iter().filter(|(path, _)| !path.ends_with(".png")).map(|(_, text)| text);
        let found = texts.flat_map(|text| {
            let text = &text[..text.len().min(4096)];
            let ends = text.windows(mark.len()).enumerate().filter(|(_, part)| *part == mark.as_bytes());
            ends.filter_map(|(at, _)| std::str::from_utf8(text.get(at + mark.len()..at + mark.len() + length)?).ok())
        });
        let is_date = |text: &&str| text.bytes().all(|byte| byte.is_ascii_digit() || byte == b'-');
        found.filter(is_date).max().map(str::to_owned)
    };
    newest(" UPDATE ", 7).or_else(|| newest("!HISTORY ", 10)).unwrap_or_else(|| "undated".into())
}

/// A number that differs if the content does (FNV-1a).
fn mark(built: &Built) -> u64 {
    let bytes = built.blocks.iter().chain([&built.index]).flatten();
    bytes.fold(0xcbf2_9ce4_8422_2325, |sum, byte| (sum ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3))
}
