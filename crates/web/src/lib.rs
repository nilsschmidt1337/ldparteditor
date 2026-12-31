//! The part editor as a page: its places, what is drawn in them, and the ways to files and background work.
#![cfg(target_arch = "wasm32")]

mod app;
mod controls;
mod device;
mod files;
mod focus;
mod folder;
mod inputs;
mod keyboard;
mod library;
mod overlays;
mod page;
mod panels;
mod popover;
mod projects;
mod review;
mod safety;
mod settings;
mod shell;
mod text;
mod views;
mod welcome;
mod window;
mod words;
mod work;

use wasm_bindgen::JsError;
use wasm_bindgen::prelude::wasm_bindgen;

/// Shows the app in the element `main`.
#[wasm_bindgen]
pub fn start_page() {
    console_error_panic_hook::set_once();
    if cfg!(debug_assertions) {
        let settings = tracing_wasm::WASMLayerConfigBuilder::new().set_max_level(tracing::Level::DEBUG).build();
        tracing_wasm::set_as_global_default_with_config(settings);
    }
    dioxus::web::launch::launch_cfg(shell::Shell, dioxus::web::Config::new());
}

/// Does packed work, in a worker beside the page. Both texts are JSON. `progress` is told how far it is, from 0 to 1.
#[wasm_bindgen]
pub fn do_job(job: &str, progress: &js_sys::Function) -> Result<String, JsError> {
    console_error_panic_hook::set_once();
    Ok(work::do_packed(job, progress)?)
}
