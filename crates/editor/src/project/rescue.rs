use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap};

use ldraw::Document;
use serde::Serialize;

use super::{Home, Splice, renamed, spliced, splices};
use crate::part::{File, Filing};
use crate::{Editor, Part, PartId, Problem, Step};
use store::{Store, StoreError};

/// Keeps a copy of everything that isn't saved, so that nothing is lost if the program ends at any moment.
///
/// For each changed part there is a file with all of it, and one for each change since then. They are written one after
/// the other, so whatever is there fits together. A saved or closed part has no copy.
#[derive(Debug)]
pub struct Safety {
    session: String,
    kept: HashMap<PartId, Kept>,
}

#[derive(Debug)]
struct Kept {
    part: Unsaved,
    /// Goes up whenever all of the part is written again.
    round: u32,
    /// How many changes were written since then.
    changes: u32,
}

/// A part with something that isn't in a file, now or when a program ended.
#[derive(Clone, Debug)]
pub struct Unsaved {
    /// The project it was open in.
    pub project: String,
    /// Which file it has and what that said. Whoever goes on with the part has to know if others wrote it meanwhile.
    filing: Filing,
    /// The part with all changes.
    pub document: Document,
}

/// After so many changes all of a part is written again.
const MOST_CHANGES: u32 = 400;

impl Safety {
    /// Keeps copies under the name of a session, which no other running program may use.
    pub fn new(session: impl Into<String>) -> Self {
        Self { session: session.into(), kept: HashMap::new() }
    }

    /// Writes whatever changed since the last time. Call it again after it is done if something changed meanwhile.
    pub async fn keep<S: Store>(&mut self, parts: &[(PartId, Unsaved)], store: &S) -> Result<(), StoreError> {
        let gone = self.kept.keys().filter(|id| !parts.iter().any(|(part, _)| part == *id)).copied();
        for id in gone.collect::<Vec<_>>() {
            let Some(Kept { round, changes, .. }) = self.kept.remove(&id) else { continue };
            // The file with all of the part goes first, since the others mean nothing without it.
            for change in 0..=changes {
                store.remove(&self.path(id, round, change)).await?;
            }
        }
        for (id, part) in parts {
            // If something fails, nothing counts as kept, and the next time all of the part is written.
            let kept = match self.kept.remove(id).filter(|kept| kept.part.is_beside(part)) {
                Some(kept) if kept.part.document.is_same(&part.document) => kept,
                Some(Kept { part: before, round, changes }) if changes < MOST_CHANGES => {
                    let splices = json(&splices(&before.document, &part.document))?;
                    store.write(&self.path(*id, round, changes + 1), &splices).await?;
                    Kept { part: part.clone(), round, changes: changes + 1 }
                }
                _ => self.keep_all(*id, part, store).await?,
            };
            self.kept.insert(*id, kept);
        }
        Ok(())
    }

    fn path(&self, id: PartId, round: u32, change: u32) -> String {
        format!("{}/{}-{round}-{change}", self.session, id.0)
    }

    async fn keep_all<S: Store>(&self, id: PartId, part: &Unsaved, store: &S) -> Result<Kept, StoreError> {
        let old = beginning_with(store, &format!("{}/{}-", self.session, id.0)).await?;
        let round = old.iter().filter_map(|path| Some(numbers(path)?[1] + 1)).max().unwrap_or_default();
        let begun = part.filing.begun.text();
        let about = json(&(&part.project, &part.filing.home, &part.filing.file, begun.len()))?;
        let content = [&about, &b"\n"[..], begun.as_bytes(), part.document.text().as_bytes()].concat();
        store.write(&self.path(id, round, 0), &content).await?;
        remove_all(store, old).await?;
        Ok(Kept { part: part.clone(), round, changes: 0 })
    }

    /// All parts that sessions left behind which don't run any more, each with the beginning of the paths of its copy
    /// for [`Safety::discard`]. One whose copy makes no sense comes without content.
    pub async fn rescue<S: Store>(
        store: &S,
        is_running: impl Fn(&str) -> bool,
    ) -> Result<Vec<(String, Option<Unsaved>)>, StoreError> {
        let mut parts: BTreeMap<String, BTreeMap<Reverse<u32>, BTreeMap<u32, String>>> = BTreeMap::new();
        for path in store.list().await? {
            let Some((session, _)) = path.split_once('/').filter(|(session, _)| !is_running(session)) else { continue };
            if let Some([part, round, change]) = numbers(&path) {
                let rounds = parts.entry(format!("{session}/{part}-")).or_default();
                rounds.entry(Reverse(round)).or_default().insert(change, path);
            }
        }
        let mut found = Vec::new();
        for (beginning, rounds) in parts {
            // The latest round that begins with all of the part.
            let mut part = None;
            for changes in rounds.values() {
                part = rescue_round(store, changes).await?;
                if part.is_some() {
                    break;
                }
            }
            found.push((beginning, part));
        }
        Ok(found)
    }

    /// Throws a copy away, see [`Safety::rescue`].
    pub async fn discard<S: Store>(store: &S, beginning: &str) -> Result<(), StoreError> {
        remove_all(store, beginning_with(store, beginning).await?).await
    }
}

impl Unsaved {
    /// Where its file is, or would be.
    pub const fn home(&self) -> &Home {
        &self.filing.home
    }

    /// Whether only what they say may differ.
    fn is_beside(&self, other: &Self) -> bool {
        self.project == other.project && self.filing.is_same(&other.filing)
    }
}

async fn beginning_with<S: Store>(store: &S, beginning: &str) -> Result<Vec<String>, StoreError> {
    let mut paths = store.list().await?;
    paths.retain(|path| path.starts_with(beginning));
    Ok(paths)
}

async fn remove_all<S: Store>(store: &S, paths: Vec<String>) -> Result<(), StoreError> {
    for path in paths {
        store.remove(&path).await?;
    }
    Ok(())
}

fn json(content: &impl Serialize) -> Result<Vec<u8>, StoreError> {
    serde_json::to_vec(content).map_err(|error| StoreError::Failed(error.to_string()))
}

fn numbers(path: &str) -> Option<[u32; 3]> {
    let mut numbers = path.rsplit('/').next()?.split('-').map(str::parse);
    Some([numbers.next()?.ok()?, numbers.next()?.ok()?, numbers.next()?.ok()?])
}

async fn rescue_round<S: Store>(store: &S, changes: &BTreeMap<u32, String>) -> Result<Option<Unsaved>, StoreError> {
    let read = async |change: u32| match changes.get(&change) {
        Some(path) => match store.read(path).await {
            // The browser makes a file before it writes the first content.
            Err(StoreError::Missing(_)) => Ok(None),
            content => content.map(Some),
        },
        None => Ok(None),
    };
    let Some(content) = read(0).await? else { return Ok(None) };
    let Some(end) = content.iter().position(|byte| *byte == b'\n') else { return Ok(None) };
    let about = serde_json::from_slice::<(String, Home, File, usize)>(&content[..end]);
    let Ok((project, home, file, length)) = about else { return Ok(None) };
    let Some((begun, document)) = content[end + 1..].split_at_checked(length) else { return Ok(None) };
    let filing = Filing { home, file, begun: Document::read(begun) };
    let mut document = Document::read(document);
    for change in 1.. {
        let Some(content) = read(change).await? else { break };
        let Ok(splices) = serde_json::from_slice::<Vec<Splice>>(&content) else { break };
        let Ok(applied) = document.apply(&spliced(&document, &splices)) else { break };
        document = applied.document;
    }
    Ok(Some(Unsaved { project, filing, document }))
}

impl Editor {
    /// All parts with something that isn't in a file, for [`Safety::keep`]. What is held counts once it is let go.
    pub fn unsaved(&self) -> Vec<(PartId, Unsaved)> {
        let unsaved = |part: &Part| Unsaved {
            project: self.project.clone(),
            filing: part.filing().clone(),
            document: part.settled().clone(),
        };
        self.changed().map(|part| (part.id(), unsaved(part))).collect()
    }

    /// Opens a part that was left behind as it was, with all changes as one step. If another version of it is open
    /// already, this one becomes a part of its own under a name that nobody uses.
    pub fn bring_back(&mut self, part: Unsaved) -> Result<PartId, Problem> {
        let Unsaved { filing, document, .. } = part;
        if self.find_open(&filing.home.key()).is_none() {
            let id = self.add(filing.home.clone(), false, filing.begun.clone());
            self.get_mut(id)?.file_as(filing);
            self.replace_document(id, &document)?;
            return Ok(id);
        }
        let home = self.free_beside(&filing.home).ok_or(Problem::Nothing("free name"))?;
        let edit = renamed(&document, home.kind(), home.name());
        let id = self.create(home, Document::default())?;
        let document = document.apply(&edit).map_or(document, |applied| applied.document);
        self.edit_part(id, &super::difference(&Document::default(), &document), Step::New)?;
        Ok(id)
    }
}
