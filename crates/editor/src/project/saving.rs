use ldraw::{Document, Layer};

use super::Home;
use crate::PartId;
use store::{Store, StoreError};

/// A part as a file: UTF-8, every line with `\r\n` at its end, and no more than was written behind the last one.
pub fn file_content(document: &Document) -> Vec<u8> {
    let mut lines: Vec<&str> = document.lines().map(|line| line.text()).collect();
    if lines.last().is_some_and(|line| line.trim_ascii().is_empty()) && lines.len() > 1 {
        lines.pop();
    }
    lines.iter().flat_map(|line| line.bytes().chain(*b"\r\n")).collect()
}

/// Writing a part into its file, prepared by [`Editor::saving`](crate::Editor::saving).
#[derive(Clone, Debug)]
pub struct Saving {
    /// The part.
    pub part: PartId,
    /// Where it goes.
    pub home: Home,
    /// What is written.
    pub document: Document,
    /// Its file until now if that is in the same layer, and what it said the last time somebody looked.
    pub(crate) known: Option<(Home, Document)>,
    /// What other programs wrote and may be replaced.
    pub(crate) replaced: Vec<Document>,
}

/// What came of a [`Saving`].
#[derive(Clone, Debug)]
pub enum Saved {
    /// The file has the part now.
    Written,
    /// Another program has written this file. It says this, and nothing was changed.
    Changed(Home, Document),
}

impl Saving {
    /// Writes the file, unless another program has changed it. If the part had another name, the old file goes only
    /// after the new one is there.
    pub async fn run<S: Store>(&self, to: &S) -> Result<Saved, StoreError> {
        let content = file_content(&self.document);
        let mut is_written = false;
        for home in std::iter::once(&self.home).chain(self.old()) {
            match to.read(&home.path).await {
                Ok(there) if there == content => is_written |= *home == self.home,
                Ok(there) => {
                    let there = Document::read(&there);
                    if !self.may_replace(home, &there) {
                        return Ok(Saved::Changed(home.clone(), there));
                    }
                }
                Err(StoreError::Missing(_)) => {}
                Err(error) => return Err(error),
            }
        }
        if !is_written {
            to.write(&self.home.path, &content).await?;
        }
        match self.old() {
            Some(old) => match to.remove(&old.path).await {
                Ok(()) | Err(StoreError::Missing(_)) => Ok(Saved::Written),
                Err(error) => Err(error),
            },
            None => Ok(Saved::Written),
        }
    }

    /// Where the part was before in the same layer, if it got another name since.
    pub fn old(&self) -> Option<&Home> {
        self.known.as_ref().map(|(home, _)| home).filter(|home| **home != self.home)
    }

    /// Whether the user still has to say in which folder the file goes.
    pub fn needs_place(&self) -> bool {
        self.home.layer == Layer::Beside && !self.is_own(&self.home)
    }

    /// Whether a file is the one of the part. Any other one only has the name that the part got.
    pub fn is_own(&self, home: &Home) -> bool {
        self.known.as_ref().is_some_and(|(known, _)| known == home)
    }

    /// Whether what a file says is known, whatever its lines end with.
    pub fn may_replace(&self, home: &Home, there: &Document) -> bool {
        let own = self.known.iter().filter(|(known, _)| known == home).map(|(_, document)| document);
        own.chain(&self.replaced).any(|known| file_content(known) == file_content(there))
    }

    /// The same, but what another program wrote is replaced.
    #[must_use]
    pub fn anyway(mut self, there: impl IntoIterator<Item = Document>) -> Self {
        self.replaced.extend(there);
        self
    }
}
