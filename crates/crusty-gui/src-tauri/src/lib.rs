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

use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{Manager, RunEvent, WindowEvent};

use crate::dto::{AudioEventDto, SnapshotDto};
use crate::state::{emit_logged, AppState};

/// Event name carrying the latest [`SnapshotDto`] to the frontend.
const SNAPSHOT_EVENT: &str = "snapshot";
/// Event name carrying discrete [`AudioEventDto`]s to the frontend.
const AUDIO_EVENT: &str = "audio-event";
/// How often the download poller checks for completed downloads.
const POLL_INTERVAL_MS: u64 = 100;
/// Label of the main window (from `tauri.conf.json`).
const MAIN_WINDOW: &str = "main";
/// Tray menu item ids.
const TRAY_SHOW: &str = "show";
const TRAY_QUIT: &str = "quit";

/// Build and run the Tauri application.
///
/// # Panics
///
/// Panics if the Tauri runtime fails to initialise (e.g. no display server or a
/// missing webkit2gtk system dependency). This is the top-level entry point, so a
/// panic here is the correct "cannot start" behaviour.
pub fn run() {
    // Same stack as crusty-tui. Debug builds log DEBUG, release INFO, to stderr.
    let _ = tracing_subscriber::fmt()
        .with_max_level(if cfg!(debug_assertions) {
            tracing::Level::DEBUG
        } else {
            tracing::Level::INFO
        })
        .with_writer(std::io::stderr)
        .try_init();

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
            commands::audio::persist_volume,
            commands::audio::get_snapshot,
            commands::queue::enqueue,
            commands::queue::enqueue_many,
            commands::queue::remove_from_queue,
            commands::queue::clear_queue,
            commands::queue::get_queue,
            commands::queue::get_history,
            commands::queue::clear_history,
            commands::queue::remove_from_history,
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
            commands::feed_cache::load_feed_cache,
            commands::feed_cache::save_feed_cache,
            commands::prefs::get_prefs,
            commands::prefs::set_decorations,
            commands::prefs::set_theme,
            commands::prefs::regenerate_theme,
            commands::auth::list_accounts,
            commands::auth::current_account,
            commands::auth::select_account,
            commands::auth::sign_out,
        ])
        .setup(|app| {
            // Build state inside setup() — the controller's status sink needs an
            // AppHandle. Manage it BEFORE spawning any task that resolves
            // `app.state::<AppState>()`.
            let state =
                AppState::build(app.handle()).map_err(|e| -> Box<dyn std::error::Error> {
                    format!("failed to build app state: {e}").into()
                })?;
            app.manage(state);

            // Apply the saved window-decorations preference (tiling-WM users may
            // have disabled the title bar). Best-effort.
            {
                let prefs = commands::prefs::load_prefs();
                if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
                    let _ = window.set_decorations(prefs.decorations);
                }
            }

            spawn_engine_bridges(app.handle());
            spawn_download_poller(app.handle());

            // Clean up stale temp files from previous runs (best-effort).
            crusty_core::DownloadManager::cleanup_old_downloads();

            // Restore the previous session: queue first (sets current track),
            // then resume playback position/volume (reads the saved track), so
            // ordering mirrors the TUI. queue.json and playback_state.json are
            // independent artifacts — the resumed track and the queue's current
            // track may differ; that is intentional TUI parity, not a bug.
            //
            // MUST run on the async runtime: `load_queue_from_disk` prefetches via
            // `spawn_download`, which calls `tokio::spawn` and panics ("no reactor")
            // if invoked from the plain `setup` thread. The `with_playback` body is
            // synchronous (no await under the lock).
            let restore_app = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                restore_app.state::<AppState>().with_playback(|pb| {
                    // Restore the saved volume first, unconditionally — it's a
                    // global preference that must survive even when there's no
                    // resume track (e.g. last track ended naturally).
                    pb.restore_volume();
                    let restored = pb.load_queue_from_disk();
                    if restored > 0 {
                        pb.emit_info(format!("Restored {restored} tracks from last session"));
                    }
                    pb.try_resume_playback();
                });
            });

            setup_tray(app.handle())?;
            spawn_mpris(app.handle());
            spawn_signal_handler(app.handle());

            Ok(())
        })
        .on_window_event(handle_window_event)
        .build(tauri::generate_context!())
        .expect("error while building the Crusty GUI")
        // Persist + clean up on actual exit only (NOT window-close, which now
        // hides to tray). `Exit` is the final, un-preventable event.
        .run(|app, event| {
            if let RunEvent::Exit = event {
                save_on_exit(app);
            }
        });
}

/// Build the system tray: an icon with a right-click menu ("Show" / "Quit").
///
/// On Linux (libappindicator) the icon is invisible without a menu, and
/// left-click is a no-op — so we always attach a menu and restore via it.
fn setup_tray(app: &tauri::AppHandle) -> tauri::Result<()> {
    let show = MenuItem::with_id(app, TRAY_SHOW, "Show Crusty", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, TRAY_QUIT, "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &quit])?;

    let mut builder = TrayIconBuilder::with_id("crusty-tray")
        .tooltip("Crusty")
        .menu(&menu)
        .on_menu_event(|app, event| match event.id.as_ref() {
            TRAY_SHOW => show_main_window(app),
            TRAY_QUIT => app.exit(0),
            _ => {}
        });
    if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon);
    }
    builder.build(app)?;
    Ok(())
}

/// Show + focus the main window (tray "Show" and MPRIS `Raise`).
fn show_main_window(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

/// Spawn the MPRIS D-Bus server + the action router that maps `MprisAction`s
/// onto the orchestrator (so external `playerctl` control == in-app control).
/// Failures (no session bus) are logged and swallowed — the GUI runs unaffected.
fn spawn_mpris(app: &tauri::AppHandle) {
    use crusty_core::mpris::{serve_mpris, MprisAction};

    let controller = app.state::<AppState>().controller();
    // Unbounded is fine: actions are rare, user-initiated control events
    // (play/pause/next/raise) with no backpressure risk.
    let (action_tx, mut action_rx) = tokio::sync::mpsc::unbounded_channel();

    // The D-Bus server (can_raise = true: a GUI can raise its window).
    tauri::async_runtime::spawn(async move {
        if let Err(e) = serve_mpris(controller, action_tx, true).await {
            tracing::warn!("MPRIS unavailable (no session bus?): {e}");
        }
    });

    // The action router: external controls reuse the exact in-app code paths.
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        while let Some(action) = action_rx.recv().await {
            let state = app.state::<AppState>();
            match action {
                MprisAction::PlayPause | MprisAction::Play => {
                    let _ = state.with_playback(|pb| pb.toggle_pause_or_start());
                }
                MprisAction::Next => {
                    let _ = state.with_playback(|pb| pb.play_next());
                }
                MprisAction::Previous => {
                    let _ = state.with_playback(|pb| pb.play_previous());
                }
                MprisAction::Stop => state.controller().stop(),
                MprisAction::Quit => app.exit(0),
                MprisAction::Raise => {
                    // Marshal window ops to the main thread — GTK/Wayland window
                    // calls have thread affinity on Linux. (This task runs on a
                    // tokio thread; the tray "Show" path is already main-thread.)
                    let app_for_closure = app.clone();
                    let _ = app.run_on_main_thread(move || show_main_window(&app_for_closure));
                }
            }
        }
    });
}

/// Close-to-tray: intercept the main window's close button and hide instead of
/// quitting, so playback continues in the background (restore via the tray
/// "Show" item or MPRIS `Raise`). The app exits only via tray "Quit" / MPRIS
/// `Quit`, where state is saved in [`save_on_exit`].
fn handle_window_event(window: &tauri::Window, event: &WindowEvent) {
    if let WindowEvent::CloseRequested { api, .. } = event {
        let _ = window.hide();
        api.prevent_close();
    }
}

/// Save state on SIGTERM/SIGINT (session logout, `kill`, Ctrl-C in dev). Routes
/// through `app.exit` so the normal `RunEvent::Exit` → [`save_on_exit`] path runs.
#[cfg(unix)]
fn spawn_signal_handler(app: &tauri::AppHandle) {
    use tokio::signal::unix::{signal, SignalKind};
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let (Ok(mut term), Ok(mut int)) = (
            signal(SignalKind::terminate()),
            signal(SignalKind::interrupt()),
        ) else {
            tracing::warn!("signal handler unavailable; state saves only on tray Quit");
            return;
        };
        tokio::select! {
            _ = term.recv() => {}
            _ = int.recv() => {}
        }
        tracing::info!("termination signal received, saving state");
        app.exit(0);
    });
}

#[cfg(not(unix))]
fn spawn_signal_handler(_app: &tauri::AppHandle) {}

/// Persist the session + abort downloads on app exit. Mirrors the TUI's quit
/// handler; runs once, synchronously, at `RunEvent::Exit`.
fn save_on_exit(app: &tauri::AppHandle) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    state.abort_downloads();
    let errors = state.with_playback(|pb| pb.save_state());
    for e in errors {
        tracing::error!("failed to save on exit: {e}");
    }
}

/// Spawn the snapshot-emit and event-emit tasks that forward engine output to
/// the frontend. Both run for the lifetime of the app on Tauri's async runtime.
fn spawn_engine_bridges(app: &tauri::AppHandle) {
    let state = app.state::<AppState>();
    let mut snapshot_rx = state.engine().subscribe();
    let mut event_rx = state.engine().subscribe_events();

    // Snapshot stream: emit the latest coalesced snapshot whenever it changes.
    // No initial emit: the webview isn't listening yet at setup time, and the
    // frontend primes itself with `get_snapshot` once its listeners are up.
    let snap_app = app.clone();
    tauri::async_runtime::spawn(async move {
        while snapshot_rx.changed().await.is_ok() {
            let dto = SnapshotDto::from(&*snapshot_rx.borrow_and_update());
            emit_logged(&snap_app, SNAPSHOT_EVENT, dto);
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
                    emit_logged(&evt_app, AUDIO_EVENT, AudioEventDto::from(&event));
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
///
/// The poller is not stopped on exit: `save_on_exit` runs at `RunEvent::Exit`
/// and the process ends right after, so a last 100ms tick is harmless.
fn spawn_download_poller(app: &tauri::AppHandle) {
    let poll_app = app.clone();
    tauri::async_runtime::spawn(async move {
        let interval = std::time::Duration::from_millis(POLL_INTERVAL_MS);
        // One service for the task's lifetime (construction only resolves the
        // config dir). `None` disables cache persistence but never the poll.
        let persistence = match crusty_core::PersistenceService::new() {
            Ok(svc) => Some(std::sync::Arc::new(svc)),
            Err(e) => {
                tracing::error!("download cache persistence disabled: {e}");
                None
            }
        };
        loop {
            tokio::time::sleep(interval).await;

            let snapshot = poll_app.state::<AppState>().with_playback(|pb| {
                pb.poll_downloads();
                pb.take_dirty_cache_snapshot()
            });

            // Persist outside the lock (best-effort; cache is a warm-start hint).
            // Awaited on purpose: sequential writes keep the newest snapshot last.
            if let (Some(cache), Some(svc)) = (snapshot, persistence.clone()) {
                let _ = tauri::async_runtime::spawn_blocking(move || {
                    if let Err(e) = svc.save_download_cache(&cache) {
                        tracing::warn!("download cache save failed: {e}");
                    }
                })
                .await;
            }
        }
    });
}
