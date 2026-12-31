use std::fs::{self, File};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};

use store::{Packs, Store, StoreError, is_inside};

/// The folders in which a library has its files.
const USUAL: [&str; 6] = ["parts", "p", "s", "8", "48", "textures"];

/// The folder that has all files of a part: the one that it is in, or the one around those that a library has. Also gives
/// the path of the part from there.
pub fn root(part: &Path) -> io::Result<(PathBuf, String)> {
    let part = std::path::absolute(part)?;
    let is_usual = |folder: &&Path| {
        folder.file_name().is_some_and(|name| USUAL.iter().any(|usual| name.eq_ignore_ascii_case(usual)))
    };
    let folder = part.ancestors().skip(1).find(|folder| !is_usual(folder)).unwrap_or(Path::new("/"));
    let path = part.strip_prefix(folder).unwrap_or(&part).to_string_lossy().replace('\\', "/");
    Ok((folder.to_owned(), path))
}

/// A folder on the disk.
pub struct Disk {
    folder: PathBuf,
    /// Whether folders in it belong to it as well.
    is_deep: bool,
}

impl Disk {
    pub fn new(folder: impl Into<PathBuf>) -> Self {
        Self { folder: folder.into(), is_deep: true }
    }

    /// Only the files right in a folder and those that are where a library has them.
    pub fn flat(folder: impl Into<PathBuf>) -> Self {
        Self { folder: folder.into(), is_deep: false }
    }

    fn walk(&self, below: &Path, files: &mut Vec<String>) -> io::Result<()> {
        for entry in fs::read_dir(self.folder.join(below))? {
            let entry = entry?;
            let path = below.join(entry.file_name());
            // A link may lead to a file elsewhere, but not to a folder, which could be one above.
            if entry.file_type()?.is_dir() {
                if self.is_deep || USUAL.iter().any(|name| entry.file_name().eq_ignore_ascii_case(name)) {
                    self.walk(&path, files)?;
                }
            } else if entry.path().is_file() {
                files.push(path.to_string_lossy().replace('\\', "/"));
            }
        }
        Ok(())
    }

    fn inside(&self, path: &str) -> Result<PathBuf, StoreError> {
        if is_inside(path) { Ok(self.folder.join(path)) } else { Err(StoreError::Forbidden(path.to_owned())) }
    }
}

impl Store for Disk {
    async fn list(&self) -> Result<Vec<String>, StoreError> {
        let mut files = Vec::new();
        let folder = self.folder.to_string_lossy();
        self.walk(Path::new(""), &mut files).map_err(|error| failure(&folder, &error))?;
        files.sort_unstable();
        Ok(files)
    }

    async fn read(&self, path: &str) -> Result<Vec<u8>, StoreError> {
        fs::read(self.inside(path)?).map_err(|error| failure(path, &error))
    }

    async fn write(&self, path: &str, content: &[u8]) -> Result<(), StoreError> {
        // A link stays one, and what it leads to is replaced.
        let target = self.inside(path)?;
        let target = fs::canonicalize(&target).unwrap_or(target);
        replace(&target, content).map_err(|error| failure(path, &error))
    }

    async fn remove(&self, path: &str) -> Result<(), StoreError> {
        fs::remove_file(self.inside(path)?).map_err(|error| failure(path, &error))
    }
}

/// Puts all of the content beside the file, waits until it is on the disk, and only then gives it the name.
fn replace(target: &Path, content: &[u8]) -> io::Result<()> {
    let folder = target.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(folder)?;
    let mut name = target.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".{}.new", std::process::id()));
    let beside = target.with_file_name(name);
    let written = (|| {
        let mut file = File::create(&beside)?;
        file.write_all(content)?;
        if let Ok(known) = fs::metadata(target) {
            file.set_permissions(known.permissions())?;
        }
        file.sync_all()?;
        fs::rename(&beside, target)
    })();
    if written.is_err() {
        // What failed before matters more.
        let _ = fs::remove_file(&beside);
    }
    written
}

fn failure(path: &str, error: &io::Error) -> StoreError {
    match error.kind() {
        ErrorKind::NotFound => StoreError::Missing(path.to_owned()),
        ErrorKind::PermissionDenied => StoreError::Forbidden(path.to_owned()),
        _ => StoreError::Failed(format!("{path}: {error}")),
    }
}

/// The name of the list of packs in their folder.
pub const PACKS: &str = "packs.json";

store::stores! {
    /// Where the command line finds files.
    pub enum Place {
        /// A folder with them.
        Disk(Disk),
        /// One with packs.
        Packs(Packs<Disk>),
    }
}
