//! Crusty desktop GUI — Tauri v2 backend.
//!
//! Phase 3.2: the audio bridge. The [`AudioEngine`](crusty_core::AudioEngine) is
//! managed state; transport commands drive it, and two background tasks push the
//! engine's coalesced snapshots + discrete events to the frontend over Tauri IPC
//! (`"snapshot"` / `"audio-event"`). YouTube search/feed (3.3), close-to-tray +
//! MPRIS (3.4), and matugen theming (3.5) are layered on later.
//!
//! App logic lives in the lib (not `main.rs`) so it stays reusable/testable;
//! `main.rs` is a thin shim calling [`run`].

mod commands;
mod dto;
mod playback;
mod state;

use tauri::{Emitter, Manager};

use crate::dto::{AudioEventDto, SnapshotDto};
use crate::state::AppState;

/// Event name carrying the latest [`SnapshotDto`] to the frontend.
const SNAPSHOT_EVENT: &str = "snapshot";
/// Event name carrying discrete [`AudioEventDto`]s to the frontend.
const AUDIO_EVENT: &str = "audio-event";

/// Build and run the Tauri application.
///
/// # Panics
///
/// Panics if the Tauri runtime fails to initialise (e.g. no display server or a
/// missing webkit2gtk system dependency). This is the top-level entry point, so a
/// panic here is the correct "cannot start" behaviour.
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_fs::init())
        .manage(AppState::new())
        .invoke_handler(tauri::generate_handler![
            commands::audio::toggle_pause,
            commands::audio::pause,
            commands::audio::resume,
            commands::audio::stop,
            commands::audio::seek_relative,
            commands::audio::seek_to,
            commands::audio::set_volume,
            commands::audio::get_snapshot,
        ])
        .setup(|app| {
            spawn_engine_bridges(app.handle());
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running the Crusty GUI");
}

/// Spawn the snapshot-emit and event-emit tasks that forward engine output to
/// the frontend. Both run for the lifetime of the app on Tauri's async runtime.
fn spawn_engine_bridges(app: &tauri::AppHandle) {
    let state = app.state::<AppState>();
    let mut snapshot_rx = state.engine().subscribe();
    let mut event_rx = state.engine().subscribe_events();

    // Snapshot stream: emit the latest coalesced snapshot whenever it changes.
    let snap_app = app.clone();
    tauri::async_runtime::spawn(async move {
        // Emit the initial value so the UI paints immediately.
        let initial = SnapshotDto::from(&*snapshot_rx.borrow_and_update());
        let _ = snap_app.emit(SNAPSHOT_EVENT, initial);

        while snapshot_rx.changed().await.is_ok() {
            let dto = SnapshotDto::from(&*snapshot_rx.borrow_and_update());
            let _ = snap_app.emit(SNAPSHOT_EVENT, dto);
        }
    });

    // Discrete events: forward each one. On `Lagged` (subscriber fell behind),
    // skip the missed events — the snapshot stream already reflects current
    // state, so no correctness is lost.
    let evt_app = app.clone();
    tauri::async_runtime::spawn(async move {
        use tokio::sync::broadcast::error::RecvError;
        loop {
            match event_rx.recv().await {
                Ok(event) => {
                    let _ = evt_app.emit(AUDIO_EVENT, AudioEventDto::from(&event));
                }
                Err(RecvError::Lagged(_)) => continue,
                Err(RecvError::Closed) => break,
            }
        }
    });
}
