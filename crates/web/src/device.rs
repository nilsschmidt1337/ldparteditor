use std::fmt;

use js_sys::{Array, Reflect, Uint8Array};
use store::StoreError;
use wasm_bindgen::prelude::*;
use web_sys::{FileSystemDirectoryHandle, FileSystemFileHandle, FileSystemHandle};

/// The date of today, as `2024-12-31`.
pub fn today() -> String {
    let now = js_sys::Date::new_0();
    format!("{:04}-{:02}-{:02}", now.get_full_year(), now.get_month() + 1, now.get_date())
}

#[wasm_bindgen(module = "/js/device.js")]
extern "C" {
    pub fn beside(file: &str) -> String;
    /// A colour of the styles as it is seen now: red, green and blue.
    #[wasm_bindgen(js_name = seenColour)]
    pub fn seen_colour(name: &str) -> Vec<u8>;
    #[wasm_bindgen(catch)]
    pub async fn files(folder: &FileSystemDirectoryHandle) -> Result<Vec<String>, Failed>;
    #[wasm_bindgen(catch)]
    pub async fn folders(folder: &FileSystemDirectoryHandle) -> Result<Vec<String>, Failed>;
    #[wasm_bindgen(catch, js_name = folderIn)]
    pub async fn folder_in(
        folder: &FileSystemDirectoryHandle,
        path: &str,
        create: bool,
    ) -> Result<FileSystemDirectoryHandle, Failed>;
    #[wasm_bindgen(catch)]
    pub async fn own(path: &str, create: bool) -> Result<FileSystemDirectoryHandle, Failed>;
    #[wasm_bindgen(catch, js_name = readIn)]
    pub async fn read_in(folder: &FileSystemDirectoryHandle, path: &str) -> Result<Vec<u8>, Failed>;
    #[wasm_bindgen(catch, js_name = writeIn)]
    pub async fn write_in(folder: &FileSystemDirectoryHandle, path: &str, content: Uint8Array) -> Result<(), Failed>;
    #[wasm_bindgen(catch, js_name = removeIn)]
    pub async fn remove_in(folder: &FileSystemDirectoryHandle, path: &str) -> Result<(), Failed>;
    #[wasm_bindgen(catch)]
    pub async fn read(file: &FileSystemFileHandle) -> Result<Vec<u8>, Failed>;
    #[wasm_bindgen(catch)]
    pub async fn write(file: &FileSystemFileHandle, content: Uint8Array) -> Result<(), Failed>;
    #[wasm_bindgen(catch, js_name = pathIn)]
    pub async fn path_in(folder: &FileSystemDirectoryHandle, file: &FileSystemHandle)
    -> Result<Option<String>, Failed>;
    #[wasm_bindgen(catch, js_name = isSame)]
    pub async fn is_same(one: &FileSystemHandle, other: &FileSystemHandle) -> Result<bool, Failed>;
    #[wasm_bindgen(catch)]
    pub async fn watch(folder: Option<&FileSystemDirectoryHandle>) -> Result<(), Failed>;
    #[wasm_bindgen(js_name = isAllowed)]
    pub async fn is_allowed(handle: &FileSystemHandle, ask: bool) -> bool;
    #[wasm_bindgen(js_name = canPickFolders)]
    pub fn can_pick_folders() -> bool;
    #[wasm_bindgen(catch)]
    pub async fn pick(endings: &str, many: bool) -> Result<JsValue, Failed>;
    #[wasm_bindgen(catch)]
    pub async fn dropped(event: &JsValue) -> Result<JsValue, Failed>;
    #[wasm_bindgen(catch, js_name = pickFolder)]
    pub async fn pick_folder() -> Result<Option<FileSystemDirectoryHandle>, Failed>;
    #[wasm_bindgen(catch, js_name = pickNew)]
    pub async fn pick_new(
        name: &str,
        beside: Option<&FileSystemFileHandle>,
    ) -> Result<Option<FileSystemFileHandle>, Failed>;
    pub fn download(name: &str, content: &[u8]);
    pub async fn remember(name: &str, handle: &FileSystemHandle);
    pub async fn forget(name: &str);
    #[wasm_bindgen(js_name = remembered)]
    pub async fn remembered_file(name: &str) -> Option<FileSystemFileHandle>;
    #[wasm_bindgen(js_name = remembered)]
    pub async fn remembered_folder(name: &str) -> Option<FileSystemDirectoryHandle>;
    #[wasm_bindgen(js_name = allRemembered)]
    pub async fn all_remembered(beginning: &str) -> Vec<String>;
    #[wasm_bindgen(catch)]
    pub async fn fetched(path: &str, stays: bool) -> Result<Vec<u8>, Failed>;
    #[wasm_bindgen(catch)]
    pub async fn keep(path: &str) -> Result<(), Failed>;
    #[wasm_bindgen(catch)]
    pub async fn unkeep(path: &str) -> Result<(), Failed>;
    #[wasm_bindgen(catch, js_name = keepOnly)]
    pub async fn keep_only(beginnings: Vec<String>) -> Result<(), Failed>;
    pub fn persist();
    #[wasm_bindgen(js_name = openWindow)]
    pub async fn open_window(address: &str, name: &str) -> bool;
    pub async fn print();
    #[wasm_bindgen(catch)]
    pub async fn hold(name: &str) -> Result<(), Failed>;
    #[wasm_bindgen(catch)]
    pub async fn held() -> Result<Vec<String>, Failed>;
    #[wasm_bindgen(js_name = takeOpened)]
    pub fn take_opened();
}

/// What the browser says went wrong.
#[derive(Debug)]
pub struct Failed(pub StoreError);

impl From<JsValue> for Failed {
    fn from(error: JsValue) -> Self {
        let text = |name: &str| Reflect::get(&error, &name.into()).ok().and_then(|value| value.as_string());
        let message = text("message").unwrap_or_else(|| "The browser gave no reason".into());
        Self(match (text("name").as_deref(), text("file")) {
            (Some("AbortError" | "NotAllowedError" | "NoModificationAllowedError" | "SecurityError"), Some(file)) => {
                StoreError::Forbidden(file)
            }
            (Some("NotFoundError" | "TypeMismatchError"), Some(file)) => StoreError::Missing(file),
            (Some("NetworkError"), _) => {
                StoreError::Failed("It isn't on this device yet, and there is no connection".into())
            }
            (Some("QuotaExceededError"), _) => StoreError::Failed("There is no space left on this device".into()),
            _ => StoreError::Failed(message),
        })
    }
}

impl fmt::Display for Failed {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(out)
    }
}

impl From<Failed> for StoreError {
    fn from(error: Failed) -> Self {
        error.0
    }
}

/// The folders among what `dropped` gives.
pub fn folders_in(files: &JsValue) -> Vec<FileSystemDirectoryHandle> {
    let items = files.dyn_ref::<Array>().into_iter().flat_map(Array::iter);
    items.filter_map(|item| item.dyn_into().ok()).collect()
}

/// A file that somebody chose.
#[derive(Clone, Debug)]
pub struct Chosen {
    pub name: String,
    pub content: Vec<u8>,
    /// Where it can be written, if the browser allows that.
    pub handle: Option<FileSystemFileHandle>,
}

impl Chosen {
    /// Reads what `pick` and its like give. Nothing if the user changed their mind.
    pub fn read(files: &JsValue) -> Vec<Self> {
        let file = |file: JsValue| {
            let file: Array = file.dyn_into().ok()?;
            let handle = file.get(2);
            Some(Self {
                name: file.get(0).as_string()?,
                content: Uint8Array::new(&file.get(1)).to_vec(),
                handle: (!handle.is_undefined()).then(|| handle.unchecked_into()),
            })
        };
        files.dyn_ref::<Array>().into_iter().flat_map(Array::iter).filter_map(file).collect()
    }
}
