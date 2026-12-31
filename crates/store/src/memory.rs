use std::cell::RefCell;
use std::collections::BTreeMap;

use crate::{Store, StoreError};

/// Files that are gone when the program ends: for tests, and for browsers that don't keep anything.
#[derive(Debug, Default)]
pub struct Memory {
    files: RefCell<BTreeMap<String, Vec<u8>>>,
}

impl<P: Into<String>, C: Into<Vec<u8>>> FromIterator<(P, C)> for Memory {
    fn from_iter<I: IntoIterator<Item = (P, C)>>(files: I) -> Self {
        let files = files.into_iter().map(|(path, content)| (path.into(), content.into()));
        Self { files: RefCell::new(files.collect()) }
    }
}

impl Store for Memory {
    async fn list(&self) -> Result<Vec<String>, StoreError> {
        Ok(self.files.borrow().keys().cloned().collect())
    }

    async fn read(&self, path: &str) -> Result<Vec<u8>, StoreError> {
        self.files.borrow().get(path).cloned().ok_or_else(|| StoreError::Missing(path.to_owned()))
    }

    async fn write(&self, path: &str, content: &[u8]) -> Result<(), StoreError> {
        self.files.borrow_mut().insert(path.to_owned(), content.to_owned());
        Ok(())
    }

    async fn remove(&self, path: &str) -> Result<(), StoreError> {
        let removed = self.files.borrow_mut().remove(path);
        removed.map(drop).ok_or_else(|| StoreError::Missing(path.to_owned()))
    }
}
