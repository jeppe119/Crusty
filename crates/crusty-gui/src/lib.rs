//! Crusty Leptos frontend library.
//!
//! Compiled to WASM and served by Trunk; hosted inside the Tauri 2 window whose
//! Rust backend lives in `src-tauri/`. The UI is split into small components,
//! reactive stores (provided via context), and pure logic modules (format,
//! keyboard, theme) that are unit-tested.

mod app;
mod format;
mod keyboard;
mod stores;
mod tauri;
mod theme;
mod types;

pub mod components;

pub use app::App;
