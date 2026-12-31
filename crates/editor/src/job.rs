use std::sync::Arc;

use ldraw::{Document, FileKey, Library, Palette, Place};
use serde::{Deserialize, Serialize};
use tools::{Fonts, Input, Output, Refusal, Selection, Setup, Tool};

use crate::PartId;

/// Which work it is: every change of a part or a setting makes other work.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Work {
    pub(crate) part: PartId,
    pub(crate) version: u64,
}

impl Work {
    /// The result of work that broke off; `why` is a sentence without its full stop.
    pub fn failed(self, why: &'static str) -> JobResult {
        JobResult { work: self, output: Err(Refusal::Impossible(why.into())) }
    }
}

/// Work for a tool, with everything it needs. It can be done right here or sent to another program: both it and its
/// result can be written and read with `serde`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Job {
    pub(crate) work: Work,
    pub(crate) tool: &'static Tool,
    pub(crate) setup: Setup,
    pub(crate) document: Document,
    pub(crate) selection: Selection,
    pub(crate) hidden: Selection,
    pub(crate) file: Option<FileKey>,
    /// The files that the part uses, and which primitives exist.
    pub(crate) library: Arc<Library>,
    pub(crate) palette: Arc<Palette>,
    pub(crate) place: Place,
    /// The fonts that the settings name.
    pub(crate) fonts: Fonts,
}

/// What came out of a [`Job`].
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct JobResult {
    pub(crate) work: Work,
    pub(crate) output: Result<Output, Refusal>,
}

impl Job {
    /// Does the work here and now.
    pub fn run(&self, progress: &dyn Fn(f32)) -> JobResult {
        let input = Input {
            document: &self.document,
            file: self.file.as_ref(),
            library: &self.library,
            palette: &self.palette,
            selection: &self.selection,
            hidden: &self.hidden,
            place: self.place,
            fonts: &self.fonts,
            progress,
        };
        JobResult { work: self.work, output: self.tool.run(&input, &self.setup) }
    }
}
