//! Crusty desktop GUI — Tauri v2 backend.
//!
//! Phase 3.1 is an empty runnable shell: it boots a Tauri window that renders the
//! SvelteKit SPA. Audio commands/events (3.2), YouTube search/feed/playlist (3.3),
//! close-to-tray + MPRIS (3.4), and matugen theming (3.5) are layered on later.
//!
//! The app logic lives here in the lib (not `main.rs`) so it stays unit-testable
//! and reusable; `main.rs` is a thin shim that calls [`run`].

/// Build and run the Tauri application.
///
/// # Panics
///
/// Panics if the Tauri runtime fails to initialise (e.g. no display server, or a
/// missing webkit2gtk system dependency). This is the top-level entry point, so a
/// panic here is the correct "cannot start" behaviour.
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_fs::init())
        .run(tauri::generate_context!())
        .expect("error while running the Crusty GUI");
}
