//! What the user has chosen for good.

mod appearance;
mod keys;
mod original;
mod palette;
mod preference;
mod thumbnails;

use std::collections::BTreeMap;

use ldraw::{Author, DataLimit, Limits};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};
use smart_default::SmartDefault;
use tools::WrongSetting;

use crate::{Home, Request, Viewing, check_name};

pub use appearance::Appearance;
pub use keys::KeyInUse;
pub use palette::OwnColours;
pub(crate) use preference::whole;
pub use preference::{PREFERENCES, Preference, Section};

/// What the user has chosen and what is still there the next time. Whatever a stored version doesn't know gets its
/// usual value. [`PREFERENCES`] lists everything in it that can be set by its name.
#[derive(Clone, Debug, SmartDefault, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// The keys of commands by their id, where they differ from the usual ones.
    pub keys: BTreeMap<String, Vec<String>>,
    /// How the user looks at parts and works on them.
    #[serde(deserialize_with = "repaired")]
    pub viewing: Viewing,
    /// Arrangements of the page that have a name.
    pub layouts: Vec<SavedLayout>,
    /// Whether the user was told what the look of the LDraw standard needs.
    pub knows_standard: bool,
    /// Who makes the parts.
    pub author: Author,
    /// How much a quad may be bent.
    pub limits: Limits,
    /// How large pictures in the text of a part may be.
    pub picture_limit: DataLimit,
    /// Whether the first questions were answered.
    pub is_set_up: bool,
    /// The language of all texts.
    #[default("en".into())]
    pub language: String,
    /// Light, dark or something else.
    pub appearance: Appearance,
    /// How large pictures on buttons are, in points of the screen.
    #[default = 16]
    pub icon_size: u8,
    /// How many points of a drawing there are for each of the screen.
    #[default = 1.0]
    pub sharpness: f64,
    /// After how many minutes changed parts are saved by themselves. Never if it is 0.
    pub autosave: u8,
    /// Whether pasted shapes in a view are free of the points they touch.
    #[default = true]
    pub pasted_is_free: bool,
    /// The same for pasted text.
    #[default = true]
    pub pasted_text_is_free: bool,
    /// Whether changed blocks of subfiles go to their files at once.
    pub compiles_subfiles: bool,
    /// Whether the files of a review are kept.
    #[default = true]
    pub keeps_reviews: bool,
    /// How many views a review opens.
    #[default = 4]
    pub review_views: u8,
    /// The own colours.
    pub palette: OwnColours,
    /// How large the pictures of the basic forms are: 3 to 20.
    #[default = 7]
    pub thumbnail_zoom: u8,
    /// How far these pictures are turned: to the side and up, in degrees.
    #[default([30.0, 25.0])]
    pub thumbnail_turn: [f64; 2],
    /// The project that was open last.
    #[default(FIRST_PROJECT.into())]
    pub project: String,
    /// What was open last, the newest first.
    pub recent: Vec<Recent>,
}

/// Something that was open.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Recent {
    /// A project.
    Project(String),
    /// A file, seen from a project.
    File(String, Home),
}

/// The project that is there from the beginning.
const FIRST_PROJECT: &str = "My parts";
/// How much of what was open is kept.
const MOST_RECENT: usize = 21;

/// An arrangement of the page that was kept.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedLayout {
    /// What it is called.
    pub name: String,
    /// The views and places. The rest of it isn't used.
    #[serde(deserialize_with = "repaired")]
    pub viewing: Viewing,
}

/// Reads a name, or takes what is usual if this version doesn't know it, so that all the rest is still there.
pub(crate) fn known<'de, D: Deserializer<'de>, T: Deserialize<'de> + Default>(from: D) -> Result<T, D::Error> {
    Ok(T::deserialize(from).unwrap_or_default())
}

fn repaired<'de, D: Deserializer<'de>>(from: D) -> Result<Viewing, D::Error> {
    Viewing::deserialize(from).map(Viewing::repaired)
}

impl Settings {
    /// Keeps an arrangement under the first name that is free.
    pub fn save_layout(&mut self, viewing: &Viewing) {
        let is_free = |name: &String| self.layouts.iter().all(|layout| layout.name != *name);
        let name = (1..).map(|number| format!("My layout {number}")).find(is_free).unwrap_or_default();
        self.layouts.push(SavedLayout { name, viewing: viewing.clone() });
    }

    /// Reads stored settings, or a file from the original program. Nothing if it is neither. Whatever doesn't fit in
    /// stored ones gets its usual value.
    pub fn read(bytes: &[u8]) -> Option<Self> {
        Self::default().updated(bytes)
    }

    /// The same, but whatever isn't in the file stays as it is in these.
    pub fn updated(&self, bytes: &[u8]) -> Option<Self> {
        let own = serde_json::from_slice(bytes).ok().and_then(|stored| self.known(stored));
        let mut settings = own.or_else(|| original::read(bytes))?;
        settings.repair();
        Some(settings)
    }

    /// These with those that are known here in their place. Nothing if none is.
    fn known(&self, stored: Map<String, Value>) -> Option<Self> {
        let mut fields = self.fields();
        let mut settings = None;
        for (name, value) in stored {
            let Some(field) = fields.get_mut(&name) else { continue };
            let usual = std::mem::replace(field, value);
            match Self::deserialize(&fields) {
                Ok(read) => settings = Some(read),
                Err(error) => {
                    tracing::debug!(%error, name, "a stored setting doesn't fit");
                    fields.insert(name, usual);
                }
            }
        }
        settings
    }

    /// Every setting by its name, so that each can be stored on its own.
    pub fn fields(&self) -> Map<String, Value> {
        match serde_json::to_value(self) {
            Ok(Value::Object(fields)) => fields,
            _ => Map::new(),
        }
    }

    /// Settings that were stored one by one. Whatever is missing or doesn't fit gets its usual value.
    pub fn from_fields(stored: Map<String, Value>) -> Self {
        let mut settings = Self::default().known(stored).unwrap_or_default();
        settings.repair();
        settings
    }

    /// All settings as a file.
    pub fn write(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    /// Puts what can't be right back to what is usual.
    fn repair(&mut self) {
        let usual = Self::default();
        for preference in PREFERENCES {
            if preference.write(self, &preference.read(self)).is_err() {
                // The usual value always fits.
                let _ = preference.write(self, &preference.read(&usual));
            }
        }
        if check_name(&self.project).is_err() {
            self.project = usual.project;
        }
        self.palette.0.truncate(OwnColours::MOST.into());
        self.thumbnail_zoom = self.thumbnail_zoom.clamp(3, 20);
        self.recent.truncate(MOST_RECENT);
        self.repair_keys();
    }

    /// Does what a command asked for, if it only has to do with settings. Says whether it was that.
    pub fn answer(&mut self, request: &Request) -> Result<bool, WrongSetting> {
        match request {
            Request::Set(name, value) => Preference::named(name)?.write(self, value)?,
            Request::ResizePalette(size) => self.palette.resize(usize::from(*size)),
            Request::ResetSettings => *self = Self::default(),
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// The files among what was open last, each with its project.
    pub fn recent_files(&self) -> impl Iterator<Item = (&String, &Home)> {
        self.recent.iter().filter_map(|recent| match recent {
            Recent::File(project, home) => Some((project, home)),
            Recent::Project(_) => None,
        })
    }

    /// Lets everything that was open in a project be in it under its new name.
    pub fn rename_project(&mut self, old: &str, new: &str) {
        for recent in &mut self.recent {
            let (Recent::Project(project) | Recent::File(project, _)) = recent;
            if project == old {
                new.clone_into(project);
            }
        }
    }

    /// Notes that something was opened or saved.
    pub fn note_recent(&mut self, recent: Recent) {
        self.recent.retain(|known| *known != recent);
        self.recent.insert(0, recent);
        self.recent.truncate(MOST_RECENT);
    }

    /// Forgets something that isn't there any more.
    pub fn forget_recent(&mut self, recent: &Recent) {
        self.recent.retain(|known| known != recent);
    }
}
