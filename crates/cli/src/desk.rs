use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use editor::{Editor, Home, PartId, Saved, Settings, Shelves, file_content, read_stl, shortcut_target};
use ldraw::{Document, FileKey, Kind, Layer, Palette};
use store::{Packs, Shelf, Store, StoreError};

use crate::disk::{Disk, PACKS, Place, root};
use crate::{Failure, Request};

/// An editor and the files it works with.
pub struct Desk {
    pub editor: Editor,
    pub settings: Settings,
    pub shelves: Shelves<Place>,
    pub project: Option<PathBuf>,
    /// The folders of the libraries.
    libraries: Vec<(Layer, PathBuf)>,
    /// The folder whose files parts can use without a project.
    beside: Option<PathBuf>,
}

impl Desk {
    /// Finds out which files there are.
    pub async fn new(request: &Request<'_>) -> Result<Self, Failure> {
        let settings = read_settings(&request.settings()?)?;
        let mut editor = Editor::new();
        (editor.author, editor.limits, editor.today) = (settings.author.clone(), settings.limits, today);
        editor.picture_limit = settings.picture_limit;
        let place = |name: &str| request.option(name).map(PathBuf::from);
        let library = place("library").or_else(|| std::env::var_os("LDRAWDIR").map(Into::into));
        let libraries = [(Layer::Official, library), (Layer::Unofficial, place("unofficial"))];
        let libraries: Vec<_> = libraries.into_iter().filter_map(|(layer, folder)| Some((layer, folder?))).collect();
        let (shelves, project) = (Shelves::default(), place("project"));
        let mut desk = Self { editor, settings, shelves, project, libraries: libraries.clone(), beside: None };
        for (layer, folder) in libraries {
            let disk = Disk::new(folder);
            let Ok(list) = disk.read(PACKS).await else {
                desk.put(layer, Place::Disk(disk), layer == Layer::Unofficial).await?;
                continue;
            };
            // A folder with packs may have both libraries.
            let list: Vec<Shelf> = serde_json::from_slice(&list).map_err(|_| StoreError::Damaged(PACKS.into()))?;
            for (layer, packs) in Packs::all(disk, list).await? {
                desk.put(layer, Place::Packs(packs), false).await?;
            }
        }
        if let Some(project) = desk.project.clone() {
            desk.put(Layer::Project, Place::Disk(Disk::new(project)), true).await?;
            let parts = desk.shelves.unread(desk.editor.library(), Layer::Project).await;
            desk.editor.update_library(|library| library.complete(parts));
        }
        let colours = desk.shelves.read(&FileKey::new(Layer::Official, "ldconfig.ldr")).await;
        if let Ok(colours) = colours {
            desk.editor.set_palette(Palette::read(&String::from_utf8_lossy(&colours)));
        }
        Ok(desk)
    }

    /// The same for work that makes no sense without the library.
    pub async fn with_library(request: &Request<'_>) -> Result<Self, Failure> {
        let desk = Self::new(request).await?;
        let is_there = desk.libraries.iter().any(|(layer, _)| *layer == Layer::Official);
        if is_there { Ok(desk) } else { Err("Say where the library is: --library PLACE".into()) }
    }

    async fn put(&mut self, layer: Layer, place: Place, is_writable: bool) -> Result<(), StoreError> {
        let news = self.shelves.append(&Shelves::with(layer, place, is_writable).await?);
        self.editor.note_news(&news);
        Ok(())
    }

    /// Opens a part with everything it needs. A shortcut leads to its file, and an STL file becomes a new part.
    pub async fn open(&mut self, path: &Path) -> Result<PartId, Failure> {
        let mut path = path.to_owned();
        if has_ending(&path, "lnk") {
            let target = shortcut_target(&std::fs::read(&path)?).ok_or("The shortcut leads nowhere")?;
            path.set_file_name(target.replace('\\', "/"));
        }
        let home = match self.place_of(&path) {
            Some(home) => home,
            None => {
                let (folder, path) = root(&path)?;
                if self.beside.as_ref() != Some(&folder) {
                    self.put(Layer::Beside, Place::Disk(Disk::flat(&folder)), true).await?;
                    self.beside = Some(folder);
                }
                Home { layer: Layer::Beside, path }
            }
        };
        let content = self.shelves.read(&home.key()).await?;
        let part = if has_ending(&path, "stl") {
            let name = Path::new(home.name()).with_extension("dat").to_string_lossy().into_owned();
            let imported = read_stl(&content, &name, &self.editor.author);
            let imported = imported.map_err(|wrong| format!("{}: {wrong}", path.display()))?;
            let is_beside = home.layer == Layer::Beside;
            let beside = Path::new(&home.path).with_extension("dat").to_string_lossy().into_owned();
            let home = if is_beside { Home { path: beside, ..home } } else { Home::new(home.layer, Kind::Part, &name) };
            self.editor.create(home, imported.document)?
        } else {
            let document = Document::open(&content).ok_or_else(|| format!("{} isn't text", path.display()))?;
            self.editor.open_at(home, document)
        };
        self.load().await;
        Ok(part)
    }

    /// Where a file is in the project or a library, if it is there.
    fn place_of(&self, path: &Path) -> Option<Home> {
        let project = self.project.iter().map(|folder| (Layer::Project, folder, folder.join(path)));
        let project = project.map(|(layer, folder, direct)| {
            (layer, folder, if path.is_relative() && direct.is_file() { direct } else { path.to_owned() })
        });
        let libraries = self.libraries.iter().map(|(layer, folder)| (*layer, folder, path.to_owned()));
        project.chain(libraries).find_map(|(layer, folder, path)| {
            let (folder, path) = (folder.canonicalize().ok()?, path.canonicalize().ok()?);
            let path = path.strip_prefix(folder).ok()?.to_string_lossy().replace('\\', "/");
            Some(Home { layer, path })
        })
    }

    /// Writes what changed, see [`Desk::save`]. Says whether something did, and which files were written.
    pub async fn finish(&mut self, out: Option<&Path>) -> Result<(bool, Vec<String>), Failure> {
        let changed = self.editor.parts().iter().any(|part| part.is_changed());
        Ok((changed, if changed || out.is_some() { self.save(out).await? } else { Vec::new() }))
    }

    /// Gets all files that the shown part needs.
    pub async fn load(&mut self) {
        let Some(document) = self.editor.part().map(|part| part.document().clone()) else { return };
        self.fetch(self.editor.library().wanted_by(&document)).await;
    }

    /// Gets files and all that they need.
    pub async fn fetch(&mut self, wanted: BTreeSet<FileKey>) {
        let loaded = self.shelves.load(self.editor.library(), wanted).await;
        self.editor.update_library(|library| library.complete(loaded));
    }

    /// Writes every changed part to its file, or the shown one to `out`. Gives the paths.
    pub async fn save(&mut self, out: Option<&Path>) -> Result<Vec<String>, Failure> {
        let shown = self.editor.part().map(|part| part.id());
        let mut written = Vec::new();
        if let (Some(out), Some(part)) = (out, self.editor.part()) {
            write(out, &file_content(part.document())).await?;
            written.push(out.display().to_string());
        }
        let changed: Vec<PartId> =
            self.editor.parts().iter().filter(|part| part.is_changed()).map(|part| part.id()).collect();
        for part in changed.into_iter().filter(|part| out.is_none() || Some(*part) != shown) {
            let Some(saving) = self.editor.saving(part) else { continue };
            self.shelves.writable(saving.home.layer).ok_or("Name the folder of the project: --project FOLDER")?;
            if let Saved::Changed(home, _) = self.shelves.save(&saving).await? {
                return Err(format!("There is another {} already", home.path).into());
            }
            self.editor.note_written(&saving);
            written.push(saving.home.path);
        }
        Ok(written)
    }
}

fn has_ending(path: &Path, ending: &str) -> bool {
    path.extension().is_some_and(|known| known.eq_ignore_ascii_case(ending))
}

/// The folder and the name of a file.
fn split(path: &Path) -> Result<(&Path, String), Failure> {
    let folder = path.parent().filter(|parent| !parent.as_os_str().is_empty()).unwrap_or(Path::new("."));
    Ok((folder, path.file_name().ok_or("Name a file")?.to_string_lossy().into_owned()))
}

/// Writes a file anywhere, whole or not at all.
pub async fn write(path: &Path, content: &[u8]) -> Result<(), Failure> {
    let (folder, name) = split(path)?;
    Ok(Disk::new(folder).write(&name, content).await?)
}

/// The stored settings, or the usual ones if there are none.
pub fn read_settings(path: &Path) -> Result<Settings, Failure> {
    match std::fs::read(path) {
        Ok(bytes) => Settings::read(&bytes).ok_or_else(|| format!("{} holds no settings", path.display()).into()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Settings::default()),
        Err(error) => Err(error.into()),
    }
}

/// The date of today in Greenwich, as `2024-12-31`.
fn today() -> String {
    let days = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_secs() / 86_400);
    date(days)
}

/// The date so many days after 1970-01-01. Years begin in March here, so that a leap day is their last.
fn date(days: u64) -> String {
    let days = days + 719_468;
    let (era, day) = (days / 146_097, days % 146_097);
    let year = (day - day / 1_460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let month = (5 * day + 2) / 153;
    let (day, month) = (day - (153 * month + 2) / 5 + 1, (month + 2) % 12 + 1);
    format!("{:04}-{month:02}-{day:02}", year + era * 400 + u64::from(month < 3))
}

#[cfg(test)]
mod tests {
    #[test]
    fn dates_know_leap_years() {
        let dates = [0, 11_016, 11_017, 19_782, 20_088, 20_089].map(super::date);
        assert_eq!(dates, ["1970-01-01", "2000-02-29", "2000-03-01", "2024-02-29", "2024-12-31", "2025-01-01"]);
    }
}
