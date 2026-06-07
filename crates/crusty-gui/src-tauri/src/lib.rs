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
/// How often the download poller checks for completed downloads.
const POLL_INTERVAL_MS: u64 = 100;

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
        .invoke_handler(tauri::generate_handler![
            commands::audio::toggle_pause,
            commands::audio::pause,
            commands::audio::resume,
            commands::audio::stop,
            commands::audio::seek_relative,
            commands::audio::seek_to,
            commands::audio::set_volume,
            commands::audio::get_snapshot,
            commands::queue::enqueue,
            commands::queue::enqueue_many,
            commands::queue::remove_from_queue,
            commands::queue::clear_queue,
            commands::queue::get_queue,
            commands::queue::get_history,
            commands::queue::clear_history,
            commands::queue::play_from_history,
            commands::queue::get_music_only,
            commands::queue::set_music_only,
            commands::queue::play_now,
            commands::queue::play_or_pause,
            commands::queue::play_next,
            commands::queue::play_previous,
            commands::queue::play_track_at,
            commands::yt::search,
            commands::yt::get_feed,
            commands::yt::get_playlist_tracks,
            commands::yt::get_playlist_as_tracks,
            commands::yt::enqueue_playlist_url,
            commands::yt::get_my_mix,
            commands::auth::list_accounts,
            commands::auth::current_account,
            commands::auth::select_account,
            commands::auth::sign_out,
        ])
        .setup(|app| {
            // Build state inside setup() — the controller's status sink needs an
            // AppHandle. Manage it BEFORE spawning any task that resolves
            // `app.state::<AppState>()`.
            let state = AppState::build(app.handle()).map_err(|e| -> Box<dyn std::error::Error> {
                format!("failed to build app state: {e}").into()
            })?;
            app.manage(state);

            spawn_engine_bridges(app.handle());
            spawn_download_poller(app.handle());

            // Clean up stale temp files from previous runs (best-effort).
            crusty_core::DownloadManager::cleanup_old_downloads();

            // Restore the previous session: queue first (sets current track),
            // then resume playback position/volume (reads the saved track), so
            // ordering mirrors the TUI. queue.json and playback_state.json are
            // independent artifacts — the resumed track and the queue's current
            // track may differ; that is intentional TUI parity, not a bug. Both
            // best-effort under one lock pass.
            app.state::<AppState>().with_playback(|pb| {
                let restored = pb.load_queue_from_disk();
                if restored > 0 {
                    pb.emit_info(format!("Restored {restored} tracks from last session"));
                }
                pb.try_resume_playback();
            });

            Ok(())
        })
        .on_window_event(handle_window_event)
        .run(tauri::generate_context!())
        .expect("error while running the Crusty GUI");
}

/// Persist the session when the main window is closing.
///
/// On `CloseRequested` we abort in-flight downloads (so no orphaned `yt-dlp`
/// lingers) and save queue + history + playback state. Saving is synchronous and
/// runs under the controller lock, but completes in milliseconds (small JSON
/// writes), which is acceptable on the close path. Errors are logged, not fatal —
/// a failed save must never block the window from closing.
fn handle_window_event(window: &tauri::Window, event: &tauri::WindowEvent) {
    if !matches!(event, tauri::WindowEvent::CloseRequested { .. }) {
        return;
    }
    // try_state (not state) — never panic on the close path if, somehow, state
    // isn't managed yet. We do NOT call api.prevent_close, so the window closes
    // normally once this synchronous save returns.
    let Some(state) = window.try_state::<AppState>() else {
        return;
    };
    state.abort_downloads();
    let errors = state.with_playback(|pb| pb.save_state());
    for e in errors {
        eprintln!("[crusty] failed to save on close: {e}");
    }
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

    // Discrete events: forward each one to the UI, and additionally drive the
    // orchestrator on `TrackEnded` (auto-advance). On `Lagged` (subscriber fell
    // behind), skip the missed events — the snapshot stream already reflects
    // current state, so no correctness is lost.
    let evt_app = app.clone();
    tauri::async_runtime::spawn(async move {
        use crusty_core::AudioEvent;
        use tokio::sync::broadcast::error::RecvError;
        loop {
            match event_rx.recv().await {
                Ok(event) => {
                    let _ = evt_app.emit(AUDIO_EVENT, AudioEventDto::from(&event));
                    if matches!(event, AudioEvent::TrackEnded) {
                        evt_app
                            .state::<AppState>()
                            .with_playback(|pb| pb.on_track_ended());
                    }
                }
                Err(RecvError::Lagged(_)) => continue,
                Err(RecvError::Closed) => break,
            }
        }
    });
}

/// Spawn the download-completion poller.
///
/// Every [`POLL_INTERVAL_MS`] it asks the controller to route any finished
/// download (play the pending track / surface a failure / re-spawn a retry) and
/// to hand back a cache snapshot if the cache changed. The snapshot is written
/// to disk **outside** the controller lock so no file I/O happens while held.
fn spawn_download_poller(app: &tauri::AppHandle) {
    let poll_app = app.clone();
    tauri::async_runtime::spawn(async move {
        let interval = std::time::Duration::from_millis(POLL_INTERVAL_MS);
        loop {
            tokio::time::sleep(interval).await;

            let snapshot = poll_app.state::<AppState>().with_playback(|pb| {
                pb.poll_downloads();
                pb.take_dirty_cache_snapshot()
            });

            // Persist outside the lock (best-effort; cache is a warm-start hint).
            if let Some(cache) = snapshot {
                let _ = tauri::async_runtime::spawn_blocking(move || {
                    if let Ok(svc) = crusty_core::PersistenceService::new() {
                        let _ = svc.save_download_cache(&cache);
                    }
                })
                .await;
            }
        }
    });
}
