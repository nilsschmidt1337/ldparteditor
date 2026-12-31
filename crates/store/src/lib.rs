//! Places with files, wherever they are, and libraries that are packed into few files.

mod all;
mod memory;
mod pack;
mod packs;
mod zip;

use std::sync::Arc;

use thiserror::Error;

pub use all::all;
pub use memory::Memory;
pub use pack::{Built, LARGEST, Pack, PackedFile, Shelf, build, inflate};
pub use packs::Packs;
pub use zip::{Entry, entries, zip};

/// A place with files. The page has one for a folder the user picked and one for the browser's own storage; the
/// command line has the disk.
///
/// Paths use `/` and start at the place itself. Nothing outside of it can be reached.
#[allow(async_fn_in_trait, reason = "each program has one thread for this and knows its stores")]
pub trait Store {
    /// All files in it, with folders in front of their names.
    async fn list(&self) -> Result<Vec<String>, StoreError>;

    /// The content of a file.
    async fn read(&self, path: &str) -> Result<Vec<u8>, StoreError>;

    /// Creates or replaces a file, with the folders it is in. Whatever happens, and even if the program dies, the file
    /// has either its old or its new content afterwards. Nobody can, unless a store says how.
    async fn write(&self, path: &str, _content: &[u8]) -> Result<(), StoreError> {
        Err(StoreError::Forbidden(path.to_owned()))
    }

    /// Removes a file. Nobody can, unless a store says how.
    async fn remove(&self, path: &str) -> Result<(), StoreError> {
        Err(StoreError::Forbidden(path.to_owned()))
    }

    /// The title of a file, if it is known without reading it.
    fn title(&self, _path: &str) -> Option<Arc<str>> {
        None
    }
}

/// Defines a [`Store`] that is one of several others: `pub enum Place { Folder(Folder), }`.
#[macro_export]
macro_rules! stores {
    ($(#[$about:meta])* pub enum $name:ident { $($(#[$doc:meta])* $kind:ident($store:ty),)* }) => {
        $(#[$about])*
        pub enum $name { $($(#[$doc])* $kind($store),)* }

        impl $crate::Store for $name {
            async fn list(&self) -> Result<Vec<String>, $crate::StoreError> {
                match self { $(Self::$kind(store) => store.list().await,)* }
            }

            async fn read(&self, path: &str) -> Result<Vec<u8>, $crate::StoreError> {
                match self { $(Self::$kind(store) => store.read(path).await,)* }
            }

            async fn write(&self, path: &str, content: &[u8]) -> Result<(), $crate::StoreError> {
                match self { $(Self::$kind(store) => store.write(path, content).await,)* }
            }

            async fn remove(&self, path: &str) -> Result<(), $crate::StoreError> {
                match self { $(Self::$kind(store) => store.remove(path).await,)* }
            }

            fn title(&self, path: &str) -> Option<std::sync::Arc<str>> {
                match self { $(Self::$kind(store) => store.title(path),)* }
            }
        }
    };
}

/// Why a [`Store`] couldn't do something.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum StoreError {
    /// There is no such file.
    #[error("{0} doesn't exist")]
    Missing(String),
    /// The user or the system doesn't allow it.
    #[error("{0} may not be used")]
    Forbidden(String),
    /// It isn't what its name says.
    #[error("{0} is damaged")]
    Damaged(String),
    /// Something else went wrong; this is what the system says.
    #[error("{0}")]
    Failed(String),
}

/// Whether a path stays inside of a [`Store`].
pub fn is_inside(path: &str) -> bool {
    let is_name = |part: &str| !matches!(part, "" | "." | "..") && !part.contains(['\\', ':', '\0']);
    path.split('/').all(is_name)
}
