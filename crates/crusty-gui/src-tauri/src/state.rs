//! Tauri-managed application state.
//!
//! Holds the [`AudioEngine`] handle and the [`PlaybackController`] that owns the
//! playback policy (queue, download manager, persistence, pending state).
//!
//! ## Concurrency
//!
//! The engine's value here is the `Send + Sync` *handle* (the `!Send` rodio
//! player lives on its own thread), so it is safe to `.manage()` and clone a
//! cheap [`EngineController`] from it.
//!
//! The controller lives behind a [`std::sync::Mutex`] (deliberately not Tokio's):
//! its methods are all synchronous and never `.await`, so the guard is held only
//! briefly. Using the std mutex means the compiler rejects any attempt to hold
//! the guard across an `.await`, which statically enforces our locking rule. The
//! three sharers are the transport/orchestrator commands, the download-poll
//! task, and the `TrackEnded` hook in the engine event bridge.

use std::sync::Mutex;

use crusty_core::{AudioEngine, DownloadManager, EngineController, PersistenceService, Queue};
use crusty_yt::BrowserAuth;
use serde::Serialize;
use tauri::{AppHandle, Emitter};

use crate::playback::{CookieConfig, PlaybackController, PlaybackStatus, StatusSink};

/// Event name carrying background-origin [`PlaybackStatus`] messages to the UI.
pub const PLAYBACK_STATUS_EVENT: &str = "playback-status";

/// Emit a Tauri event, logging (not propagating) failures. UI events are
/// advisory, but a failing emit must at least be visible in the log.
pub fn emit_logged<S: Serialize + Clone>(app: &AppHandle, event: &str, payload: S) {
    if let Err(e) = app.emit(event, payload) {
        tracing::warn!("emit `{event}` failed: {e}");
    }
}

/// Concrete controller used in production: the real engine, the real download
/// manager, and a Tauri-event-emitting status sink.
pub type RealController = PlaybackController<EngineController, DownloadManager, AppStatusSink>;

/// Status sink that forwards background-origin messages to the frontend as a
/// `"playback-status"` Tauri event. Emit failures (no listeners yet, window
/// gone) are swallowed — status is advisory, never load-bearing.
#[derive(Clone)]
pub struct AppStatusSink {
    app: AppHandle,
}

impl AppStatusSink {
    #[must_use]
    pub fn new(app: AppHandle) -> Self {
        Self { app }
    }
}

impl StatusSink for AppStatusSink {
    fn emit(&self, status: PlaybackStatus) {
        // (kind, message): the frontend matches on `kind`. "downloading" carries
        // the track title; "download-finished" clears the indicator (no message).
        let (kind, message) = match status {
            PlaybackStatus::Info(m) => ("info", m),
            PlaybackStatus::Error(m) => ("error", m),
            PlaybackStatus::DownloadStarted(title) => ("downloading", title),
            PlaybackStatus::DownloadFinished => ("download-finished", String::new()),
        };
        emit_logged(&self.app, PLAYBACK_STATUS_EVENT, (kind, message));
    }
}

/// Application state managed by Tauri.
pub struct AppState {
    engine: AudioEngine,
    playback: Mutex<RealController>,
}

impl AppState {
    /// Build the full application state.
    ///
    /// Constructs the engine, warms the queue history + download cache from
    /// disk, resolves the current cookie configuration from the selected browser
    /// account, and assembles the [`RealController`]. The `app` handle is needed
    /// up front so the controller's [`AppStatusSink`] can emit events.
    ///
    /// # Errors
    ///
    /// Returns an error string if the persistence layer cannot be initialised
    /// (e.g. the config directory is unavailable).
    pub fn build(app: &AppHandle) -> Result<Self, String> {
        let engine = AudioEngine::new();

        let persistence = PersistenceService::new().map_err(|e| e.to_string())?;

        // Warm queue history from the previous session (best-effort).
        let mut queue = Queue::new();
        if let Ok(history) = persistence.load_history() {
            for track in history {
                queue.add_to_history(track);
            }
            queue.limit_history(crusty_core::persistence::MAX_HISTORY_SIZE);
        }

        // Warm the download cache so already-fetched tracks play instantly.
        let download_cache = persistence.load_download_cache();
        let downloads = DownloadManager::with_cache(download_cache);

        let cookie_config = resolve_cookie_config();

        let controller = PlaybackController::new(
            queue,
            downloads,
            engine.controller(),
            persistence,
            AppStatusSink::new(app.clone()),
            cookie_config,
        );

        Ok(Self {
            engine,
            playback: Mutex::new(controller),
        })
    }

    /// Borrow the engine handle (for `subscribe`/`subscribe_events` at setup).
    #[must_use]
    pub fn engine(&self) -> &AudioEngine {
        &self.engine
    }

    /// A cheap, cloneable control handle for command handlers + spawned tasks.
    #[must_use]
    pub fn controller(&self) -> EngineController {
        self.engine.controller()
    }

    /// Run `f` with exclusive access to the playback controller.
    ///
    /// A poisoned lock is recovered (`into_inner`) rather than propagated: a
    /// panic in one controller call must not wedge every later command. The
    /// recovery is logged so the originating panic isn't silently absorbed.
    pub fn with_playback<R>(&self, f: impl FnOnce(&mut RealController) -> R) -> R {
        let mut guard = self.playback.lock().unwrap_or_else(|e| {
            tracing::warn!("playback controller mutex poisoned; recovering");
            e.into_inner()
        });
        f(&mut guard)
    }

    /// Abort all in-flight downloads. Used on the shutdown path before saving
    /// state so no orphaned `yt-dlp` subprocess lingers.
    pub fn abort_downloads(&self) {
        self.with_playback(|pb| pb.abort_downloads());
    }
}

/// Resolve the yt-dlp cookie configuration from the currently selected browser
/// account, if any. Mirrors the TUI's `cookie_config`. Auth setup failures
/// degrade gracefully to "no cookies" (public content still plays).
fn resolve_cookie_config() -> CookieConfig {
    let auth = BrowserAuth::new().ok()?;
    let account = auth.load_selected_account()?;
    Some(auth.get_cookie_arg(&account))
}
