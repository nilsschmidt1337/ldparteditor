//! Looking at a part of somebody else that waits for its release.

use std::collections::BTreeSet;

use dioxus::prelude::{ReadableExt, WritableExt};
use editor::{Home, Part, PartId, Viewing};
use ldraw::{Document, FileKey, Found, Kind, Layer, reference_name};
use store::{all, is_inside};
use tools::counted;

use crate::app::App;
use crate::device;
use crate::projects::memory;

/// What is looked at, and what comes back after it.
#[derive(Clone, Debug)]
pub struct Review {
    /// The project from before.
    project: String,
    /// How the user looked at parts.
    viewing: Viewing,
    /// The files of somebody else.
    files: BTreeSet<FileKey>,
}

/// Where the relay to LDraw.org is, seen from the page. Whoever serves the page may have none.
const RELAY: &str = "relay";
/// No part needs more files.
const MOST_FILES: usize = 2000;

/// The first of some paths that is at LDraw.org, or else in the unofficial library of the page.
async fn fetch(app: App, paths: impl IntoIterator<Item = String>) -> Option<(Home, Vec<u8>)> {
    let shelves = app.places().await;
    for path in paths.into_iter().filter(|path| is_inside(path)) {
        let content = match device::fetched(&format!("{RELAY}/{path}"), false).await {
            Ok(content) => Ok(content),
            Err(_) => shelves.read(&FileKey::new(Layer::Unofficial, &path)).await,
        };
        if let Ok(content) = content {
            return Some((Home { layer: Layer::Project, path }, content));
        }
    }
    None
}

impl App {
    /// Takes a part with everything it needs that isn't released, and shows it alone.
    pub async fn review(mut self, name: String, is_kept: bool) {
        self.say(format!("Looking for {name}"));
        let Some(main) = fetch(self, Kind::ALL.map(|kind| kind.path(&name))).await else {
            return self.fail(format!(
                "{name} isn't among the parts that wait for their release, or LDraw.org can't be reached"
            ));
        };
        let mut files = self.with_needed(main).await;
        let open: Vec<PartId> = self.editor.peek().parts().iter().map(Part::id).collect();
        if !self.settle(&open).await {
            return;
        }
        self.editor.with_mut(|editor| open.into_iter().for_each(|part| editor.close(part)));
        // A review of a part in a review ends the first one.
        let before = self.review.peek().clone().unwrap_or_else(|| Review {
            project: self.editor.peek().project.clone(),
            viewing: self.viewing.peek().clone(),
            files: BTreeSet::new(),
        });
        let project = format!("Review of {}", name.trim_end_matches(".dat"));
        if is_kept {
            self.use_project(&project).await;
        } else {
            self.show_project(&project, memory()).await;
        }
        if self.editor.peek().project != project {
            return;
        }
        self.review.set(Some(Review { files: files.iter().map(|(home, _)| home.key()).collect(), ..before }));
        let mut written = self.write_files(&files, "The project").await;
        if matches!(written, Ok(false)) {
            // It is looked at as it was left the last time.
            let shelves = self.places().await;
            for (home, content) in &mut files {
                *content = shelves.read(&home.key()).await.unwrap_or(std::mem::take(content));
            }
            written = self.write_files(&files, "The project").await;
        }
        if self.report_as("The files can't be kept", written).is_none() {
            return;
        }
        let others = files.len() - 1;
        for (home, content) in files {
            self.editor.write().open_at(home, Document::read(&content));
        }
        let views = self.settings.peek().review_views;
        self.viewing.with_mut(|viewing| {
            *viewing = viewing.for_review(views);
            viewing.follow(&self.editor.peek());
        });
        self.say(format!("{name} with {}", counted(others, "other file", "other files")));
    }

    /// A part and all files that it needs and that aren't released. The part itself comes last.
    async fn with_needed(self, main: (Home, Vec<u8>)) -> Vec<(Home, Vec<u8>)> {
        let general = |name: &str| name.to_lowercase().replace('\\', "/");
        let mut asked = BTreeSet::from([general(&reference_name(&main.0.path))]);
        let mut files = vec![main];
        let mut read = 0;
        while read < files.len() {
            let documents: Vec<Document> = files[read..].iter().map(|(_, content)| Document::read(content)).collect();
            read = files.len();
            let library = self.editor.peek().library().clone();
            let is_released = |name: &str| match library.find(name) {
                Found::Here(file, _) | Found::NotLoaded(file) => file.layer == Layer::Official,
                Found::Missing => false,
            };
            let names = documents.iter().flat_map(Document::references).map(|reference| general(&reference.name));
            let new: Vec<String> = names.filter(|name| !is_released(name) && asked.insert(name.clone())).collect();
            let new = new.iter().take(MOST_FILES - read);
            let found =
                all(new.map(async |name| fetch(self, ["parts", "p"].map(|folder| format!("{folder}/{name}"))).await));
            files.extend(found.await.into_iter().flatten());
        }
        files.reverse();
        files
    }

    /// Whether a part is one that somebody else made.
    pub fn is_reviewed(self, part: PartId) -> bool {
        let (review, editor) = (self.review.peek(), self.editor.peek());
        let file = editor.get(part).map(|part| part.home().key());
        review.as_ref().zip(file).is_some_and(|(review, file)| review.files.contains(&file))
    }

    /// Closes the files of the review without a question. Own parts stay open, and have no file any more in the project
    /// that comes next. Gives the project from before, if there was a review.
    pub fn leave_review(mut self) -> Option<String> {
        let (reviewed, own): (Vec<_>, Vec<_>) = {
            let editor = self.editor.peek();
            let in_project = editor.parts().iter().filter(|part| part.home().layer == Layer::Project).map(Part::id);
            in_project.partition(|part| self.is_reviewed(*part))
        };
        let Review { project, viewing, .. } = self.review.take()?;
        self.editor.with_mut(|editor| {
            reviewed.into_iter().for_each(|part| editor.close(part));
            own.into_iter().for_each(|part| editor.note_gone(part));
        });
        self.viewing.set(viewing);
        Some(project)
    }

    /// Goes back to the project from before the review.
    pub async fn end_review(self) {
        let Some(project) = self.leave_review() else { return self.say("There is no review") };
        self.use_project(&project).await;
        if self.editor.peek().project == project {
            self.say(format!("Back in the project {project}"));
        }
    }
}
