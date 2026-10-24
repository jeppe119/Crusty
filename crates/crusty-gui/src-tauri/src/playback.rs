//! Playback orchestration for the GUI.
//!
//! A framework-agnostic port of the TUI's playback policy
//! (`crusty-tui/src/ui/playback.rs` + the app.rs download-completion poll). It
//! owns the [`Queue`], the (non-`Clone`) [`DownloadManager`], a
//! [`PersistenceService`], and the pending/downloading state, and drives an
//! injected [`Player`]. Side-effecting dependencies are abstracted behind the
//! [`Player`], [`Downloads`], and [`StatusSink`] traits so the decision logic is
//! unit-testable without a real audio device or `yt-dlp`.
//!
//! Concurrency: a single [`PlaybackController`] lives behind a
//! `std::sync::Mutex` in `AppState`. Three entry points share it — transport
//! commands, the 100ms download-poll task, and the `TrackEnded` hook in the
//! engine event bridge. Every method here is **synchronous** (engine commands
//! are fire-and-forget channel sends; `spawn_download` returns immediately), so
//! the lock is held only briefly and never across an `.await`.

use std::collections::HashMap;

use crusty_core::config::{
    is_allowed_youtube_url, LOOKAHEAD_DOWNLOAD_COUNT, MAX_TRACK_DURATION_SECS,
    STARTUP_DOWNLOAD_COUNT,
};
use crusty_core::persistence::MAX_HISTORY_SIZE;
use crusty_core::{
    DownloadManager, DownloadResult, EngineController, PersistedQueue, PersistenceService,
    PlaybackState, PlayerSnapshot, PlayerState, Queue, Track,
};

/// Cookie configuration passed to yt-dlp: `(use_cookies_from_browser, arg)`.
pub type CookieConfig = Option<(bool, String)>;

// ---------------------------------------------------------------------------
// Trait seams (local traits over foreign types — orphan rule satisfied)
// ---------------------------------------------------------------------------

/// The audio sink the controller drives. Implemented by [`EngineController`];
/// stubbed by a recording spy in tests.
pub trait Player {
    fn play(&self, path: String, title: String, artist: String, duration_secs: f64);
    fn toggle_pause(&self);
    fn stop(&self);
    fn seek_to(&self, secs: f64);
    fn set_volume(&self, volume: u32);
    fn snapshot(&self) -> PlayerSnapshot;
}

/// The download/cache surface the controller uses. Implemented by
/// [`DownloadManager`]; faked by an in-memory double in tests.
pub trait Downloads {
    fn get_cached_file(&self, video_id: &str) -> Option<String>;
    fn is_cached(&self, video_id: &str) -> bool;
    fn spawn_download(&self, track: &Track, cookie: CookieConfig) -> bool;
    fn remove_from_cache(&self, video_id: &str);
    /// Clear a recorded failure so an explicit user play can retry it.
    fn clear_failure(&self, video_id: &str);
    fn ensure_next_tracks_ready(&self, next: &[&Track], cookie: CookieConfig);
    fn get_cache_snapshot(&self) -> HashMap<String, String>;
    fn poll_completion(&mut self) -> Option<DownloadResult>;
    /// Abort all in-flight downloads (shutdown path).
    fn abort_all(&self);
}

/// A background-origin status message (download finished/failed, resume,
/// track-ended). Command-origin failures are returned as `Err(String)` instead.
#[derive(Debug, Clone, PartialEq)]
pub enum PlaybackStatus {
    Info(String),
    Error(String),
    /// The track the user is waiting to hear is downloading; carries its title
    /// so the UI can show a "Downloading…" indicator while audio is fetched.
    DownloadStarted(String),
    /// The pending download finished (and is now playing) or was abandoned —
    /// the UI should clear any "Downloading…" indicator.
    DownloadFinished,
}

/// Sink for background-origin status messages. The real impl emits a Tauri
/// `"playback-status"` event; tests record into a `Vec`.
pub trait StatusSink {
    fn emit(&self, status: PlaybackStatus);
}

// ---------------------------------------------------------------------------
// Real impls
// ---------------------------------------------------------------------------

impl Player for EngineController {
    fn play(&self, path: String, title: String, artist: String, duration_secs: f64) {
        EngineController::play(self, path, title, artist, duration_secs);
    }
    fn toggle_pause(&self) {
        EngineController::toggle_pause(self);
    }
    fn stop(&self) {
        EngineController::stop(self);
    }
    fn seek_to(&self, secs: f64) {
        EngineController::seek_to(self, secs);
    }
    fn set_volume(&self, volume: u32) {
        EngineController::set_volume(self, volume);
    }
    fn snapshot(&self) -> PlayerSnapshot {
        EngineController::snapshot(self)
    }
}

impl Downloads for DownloadManager {
    fn get_cached_file(&self, video_id: &str) -> Option<String> {
        DownloadManager::get_cached_file(self, video_id)
    }
    fn is_cached(&self, video_id: &str) -> bool {
        DownloadManager::is_cached(self, video_id)
    }
    fn spawn_download(&self, track: &Track, cookie: CookieConfig) -> bool {
        DownloadManager::spawn_download(self, track, cookie)
    }
    fn remove_from_cache(&self, video_id: &str) {
        DownloadManager::remove_from_cache(self, video_id);
    }
    fn clear_failure(&self, video_id: &str) {
        DownloadManager::clear_failure(self, video_id);
    }
    fn ensure_next_tracks_ready(&self, next: &[&Track], cookie: CookieConfig) {
        DownloadManager::ensure_next_tracks_ready(self, next, cookie);
    }
    fn get_cache_snapshot(&self) -> HashMap<String, String> {
        DownloadManager::get_cache_snapshot(self)
    }
    fn poll_completion(&mut self) -> Option<DownloadResult> {
        DownloadManager::poll_completion(self)
    }
    fn abort_all(&self) {
        DownloadManager::abort_all(self);
    }
}

// ---------------------------------------------------------------------------
// Controller
// ---------------------------------------------------------------------------

/// Owns the playback policy state and drives the injected dependencies.
pub struct PlaybackController<P: Player, D: Downloads, S: StatusSink> {
    queue: Queue,
    downloads: D,
    player: P,
    persistence: PersistenceService,
    status: S,
    cookie_config: CookieConfig,
    pending_play_track: Option<Track>,
    currently_downloading: Option<String>,
    /// Set when the download cache changed and needs persisting; the caller
    /// drains it (via [`take_dirty_cache_snapshot`]) and writes OUTSIDE the lock.
    cache_dirty: bool,
    /// When true, enqueues skip tracks longer than [`MAX_TRACK_DURATION_SECS`]
    /// (filters out podcasts/long mixes). Mirrors the TUI's music-only mode.
    music_only: bool,
}

impl<P: Player, D: Downloads, S: StatusSink> PlaybackController<P, D, S> {
    /// Construct from injected dependencies.
    pub fn new(
        queue: Queue,
        downloads: D,
        player: P,
        persistence: PersistenceService,
        status: S,
        cookie_config: CookieConfig,
    ) -> Self {
        Self {
            queue,
            downloads,
            player,
            persistence,
            status,
            cookie_config,
            pending_play_track: None,
            currently_downloading: None,
            cache_dirty: false,
            music_only: false,
        }
    }

    pub fn set_cookie_config(&mut self, cookie: CookieConfig) {
        self.cookie_config = cookie;
    }

    /// The current cookie configuration (clone). Used by the YouTube/feed
    /// commands, which need cookies to fetch the authenticated library.
    #[must_use]
    pub fn cookie_config(&self) -> CookieConfig {
        self.cookie_config.clone()
    }

    pub fn queue_list(&self) -> Vec<Track> {
        self.queue.get_queue_list()
    }

    /// The currently-playing/selected track, if any.
    #[must_use]
    pub fn current_track(&self) -> Option<Track> {
        self.queue.get_current().cloned()
    }

    /// Played-track history, newest first (the queue stores it oldest→newest).
    #[must_use]
    pub fn history(&self) -> Vec<Track> {
        let mut h = self.queue.get_history().to_vec();
        h.reverse();
        h
    }

    /// Clear the played-track history.
    pub fn clear_history(&mut self) {
        self.queue.clear_history();
    }

    /// Re-play a track from history (by index into the newest-first list as
    /// returned by [`history`]). Makes it the queue's current track (without
    /// disturbing the upcoming queue) and plays it. Returns `false` if the index
    /// is out of range.
    ///
    /// Making it current keeps the single source of truth consistent:
    /// `current_track()` (used by `get_queue` and `save_state`) matches what is
    /// actually playing. History itself is left untouched.
    pub fn play_from_history(&mut self, index: usize) -> bool {
        let hist = self.history();
        let Some(track) = hist.get(index).cloned() else {
            return false;
        };
        self.clear_pending();
        self.queue
            .restore_queue(self.queue.get_queue_list(), Some(track.clone()));
        self.play_track_from_cache_or_download(&track);
        true
    }

    /// Remove a single played-track from history by its **newest-first** index
    /// (the same indexing `history()` / `play_from_history` use). Returns `false`
    /// if the index is out of range. Translates to the core's oldest-first
    /// storage before removing.
    pub fn remove_from_history(&mut self, index: usize) -> bool {
        let len = self.queue.get_history().len();
        if index >= len {
            return false;
        }
        // newest-first index `i` maps to oldest-first `len - 1 - i`.
        let core_index = len - 1 - index;
        self.queue.remove_history_at(core_index).is_some()
    }

    /// Whether music-only mode is on (skips tracks > [`MAX_TRACK_DURATION_SECS`]).
    #[must_use]
    pub fn music_only(&self) -> bool {
        self.music_only
    }

    /// Toggle music-only mode. Affects subsequent enqueues only.
    pub fn set_music_only(&mut self, on: bool) {
        self.music_only = on;
    }

    /// Add a track to the end of the queue. Returns `true` if added, `false` if
    /// skipped — either a duplicate (same `video_id` already queued/playing) or,
    /// when music-only mode is on, longer than [`MAX_TRACK_DURATION_SECS`].
    pub fn enqueue(&mut self, track: Track) -> bool {
        if self.queue.contains_video_id(&track.video_id) {
            return false;
        }
        if self.music_only && track.duration > MAX_TRACK_DURATION_SECS {
            return false;
        }
        self.queue.add(track);
        true
    }

    /// Enqueue many tracks (e.g. an expanded playlist), skipping duplicates.
    /// Returns the number actually added.
    pub fn enqueue_tracks(&mut self, tracks: Vec<Track>) -> usize {
        tracks
            .into_iter()
            .fold(0usize, |n, t| n + usize::from(self.enqueue(t)))
    }

    /// Remove the queued track at `index` (0-based, upcoming tracks only — does
    /// not affect the current track or history). Returns `true` if a track was
    /// removed, `false` if the index was out of bounds.
    pub fn remove_from_queue(&mut self, index: usize) -> bool {
        self.queue.remove_at(index).is_some()
    }

    /// Remove every upcoming track (leaves the current track + history).
    pub fn clear_queue(&mut self) {
        self.queue.clear();
    }

    /// Drain the dirty-cache flag, returning a snapshot to persist if the cache
    /// changed since the last drain. The caller writes it to disk OUTSIDE the
    /// lock (see `architect` change 1).
    pub fn take_dirty_cache_snapshot(&mut self) -> Option<HashMap<String, String>> {
        if self.cache_dirty {
            self.cache_dirty = false;
            Some(self.downloads.get_cache_snapshot())
        } else {
            None
        }
    }

    /// Clear pending/in-flight play state. Called FIRST by every navigation
    /// method so navigation always works (mirrors the TUI's critical ordering).
    fn clear_pending(&mut self) {
        // If a download the user was waiting on is being abandoned by this
        // navigation, tell the UI to drop the "Downloading…" indicator. Guard on
        // `currently_downloading` — the exact mirror of the DownloadStarted emit
        // condition — so a cache-hit navigation (nothing downloading) is silent.
        // If the post-clear path re-spawns, ordering stays clean: Finished → Started.
        if self.currently_downloading.is_some() {
            self.status.emit(PlaybackStatus::DownloadFinished);
        }
        self.pending_play_track = None;
        self.currently_downloading = None;
    }

    /// CENTRAL play path: play from cache if present, else spawn a download and
    /// mark the track pending. Verbatim policy port of the TUI.
    pub fn play_track_from_cache_or_download(&mut self, track: &Track) {
        if let Some(local_file) = self.downloads.get_cached_file(&track.video_id) {
            if std::path::Path::new(&local_file).exists() {
                self.player.play(
                    local_file,
                    track.title.clone(),
                    track.uploader.clone(),
                    track.duration as f64,
                );
                let next = self.queue.get_queue_slice(0, LOOKAHEAD_DOWNLOAD_COUNT);
                self.downloads
                    .ensure_next_tracks_ready(&next, self.cookie_config.clone());
                return;
            }
            // Cache entry stale (file gone) — drop it and re-download.
            self.downloads.remove_from_cache(&track.video_id);
            self.spawn_pending(track);
        } else if is_allowed_youtube_url(&track.url) {
            self.spawn_pending(track);
        } else {
            self.status
                .emit(PlaybackStatus::Error("Cannot play non-YouTube URL".to_string()));
        }
    }

    /// Mark `track` pending and start its download; record the in-flight title.
    ///
    /// This is a user-initiated play path, so first clear any recorded failure
    /// for the track — a transient earlier failure (startup network blip, since-
    /// fixed cookies) must not permanently block an explicit replay.
    fn spawn_pending(&mut self, track: &Track) {
        self.pending_play_track = Some(track.clone());
        self.downloads.clear_failure(&track.video_id);
        if self
            .downloads
            .spawn_download(track, self.cookie_config.clone())
        {
            self.currently_downloading = Some(track.title.clone());
            self.status
                .emit(PlaybackStatus::DownloadStarted(track.title.clone()));
        }
    }

    pub fn play_next(&mut self) -> Result<(), String> {
        self.clear_pending();
        if let Some(track) = self.queue.next() {
            self.queue.limit_history(MAX_HISTORY_SIZE);
            self.play_track_from_cache_or_download(&track);
            Ok(())
        } else {
            Err("Queue is empty!".to_string())
        }
    }

    pub fn play_previous(&mut self) -> Result<(), String> {
        self.clear_pending();
        if let Some(track) = self.queue.previous() {
            self.queue.limit_history(MAX_HISTORY_SIZE);
            self.play_track_from_cache_or_download(&track);
            Ok(())
        } else {
            Err("No previous track!".to_string())
        }
    }

    pub fn play_current_or_first(&mut self) -> Result<(), String> {
        self.clear_pending();
        let track = if let Some(current) = self.queue.get_current().cloned() {
            current
        } else if let Some(first) = self.queue.start_or_next() {
            first
        } else {
            return Err("Queue is empty!".to_string());
        };
        self.play_track_from_cache_or_download(&track);
        Ok(())
    }

    /// Smart play/pause: start the queue if nothing is current, reload a stopped
    /// current track, else toggle pause. (The TUI's expanded-queue branch is
    /// replaced by the explicit `play_track_at_index` command.)
    pub fn toggle_pause_or_start(&mut self) -> Result<(), String> {
        let has_current = self.queue.get_current().is_some();
        // (Re)start playback when either: nothing is current but the queue has
        // tracks (cold start), or playback is stopped while a current track
        // exists (reload). Otherwise it's a live session → toggle pause.
        let should_start = (!has_current && !self.queue.is_empty())
            || (has_current && self.player.snapshot().state == PlayerState::Stopped);
        if should_start {
            self.play_current_or_first()
        } else {
            self.player.toggle_pause();
            Ok(())
        }
    }

    /// Play the queued track at `index`, making it the current track (removes
    /// everything up to and including it). Replaces the TUI's "play selected".
    pub fn play_track_at_index(&mut self, index: usize) -> Result<(), String> {
        self.clear_pending();
        let list = self.queue.get_queue_list();
        if index >= list.len() {
            return Err("Invalid selection".to_string());
        }
        let track = list[index].clone();
        for _ in 0..=index {
            self.queue.remove_at(0);
        }
        self.queue
            .restore_queue(self.queue.get_queue_list(), Some(track.clone()));
        self.play_track_from_cache_or_download(&track);
        Ok(())
    }

    /// Play `track` immediately, making it the current track and clearing the
    /// upcoming queue (the feed "play now" action — play one thing without
    /// polluting the queue). History is left untouched.
    pub fn play_now(&mut self, track: Track) {
        self.clear_pending();
        self.queue.restore_queue(Vec::new(), Some(track.clone()));
        self.play_track_from_cache_or_download(&track);
    }

    /// Handle a finished download (decision half of the poll loop). Plays the
    /// freshly downloaded file if it's the pending track, surfaces failures,
    /// then runs the RETRY-PENDING re-spawn. Marks the cache dirty.
    pub fn handle_download_completion(
        &mut self,
        video_id: String,
        result: Result<String, String>,
    ) {
        match result {
            Ok(temp_path) => {
                if let Some(track) = self.pending_play_track.clone() {
                    if track.video_id == video_id {
                        self.player.play(
                            temp_path,
                            track.title.clone(),
                            track.uploader.clone(),
                            track.duration as f64,
                        );
                        self.pending_play_track = None;
                        self.currently_downloading = None;
                        self.status.emit(PlaybackStatus::DownloadFinished);
                        let next = self.queue.get_queue_slice(0, LOOKAHEAD_DOWNLOAD_COUNT);
                        self.downloads
                            .ensure_next_tracks_ready(&next, self.cookie_config.clone());
                    }
                }
            }
            Err(e) => {
                if let Some(track) = self.pending_play_track.clone() {
                    if track.video_id == video_id {
                        self.status
                            .emit(PlaybackStatus::Error(format!("Download failed: {e}")));
                        self.pending_play_track = None;
                        self.currently_downloading = None;
                        self.status.emit(PlaybackStatus::DownloadFinished);
                    }
                }
            }
        }

        self.retry_pending();
        self.cache_dirty = true;
    }

    /// If a pending track is still waiting and nothing is downloading, re-spawn
    /// its download. Guard copied verbatim from the TUI run loop.
    fn retry_pending(&mut self) {
        if let Some(pending) = self.pending_play_track.clone() {
            if !self.downloads.is_cached(&pending.video_id)
                && self.currently_downloading.is_none()
                && self
                    .downloads
                    .spawn_download(&pending, self.cookie_config.clone())
            {
                self.currently_downloading = Some(pending.title.clone());
                self.status
                    .emit(PlaybackStatus::DownloadStarted(pending.title.clone()));
            }
        }
    }

    /// Production poll wrapper: drain every completed download and route each.
    /// (`poll_completion` is a non-blocking `try_recv`, so this cannot spin.)
    pub fn poll_downloads(&mut self) {
        while let Some((video_id, result)) = self.downloads.poll_completion() {
            self.handle_download_completion(video_id, result);
        }
    }

    /// Auto-advance on natural track end (driven by the engine event bridge).
    pub fn on_track_ended(&mut self) {
        self.persistence.clear_playback_state();
        if self.queue.is_empty() && self.queue.get_current().is_none() {
            self.player.stop();
            self.status.emit(PlaybackStatus::Info(
                "Playback finished — queue is empty".to_string(),
            ));
        } else {
            self.status
                .emit(PlaybackStatus::Info("Track finished, playing next…".to_string()));
            let _ = self.play_next();
        }
    }

    /// Set the live output volume on the engine. Cheap and lock-safe (no disk
    /// I/O), so it's safe to call on every slider-drag tick. Persistence is a
    /// separate, debounced step — see [`persist_volume`](Self::persist_volume) —
    /// to keep the controller lock held only briefly (no fsync under the lock).
    pub fn set_volume(&self, volume: u32) {
        self.player.set_volume(volume.min(100));
    }

    /// Persist the output volume to disk so the choice survives any exit path —
    /// including close-to-tray followed by a kill/reboot, where the
    /// `RunEvent::Exit` save never runs. (Mirrors the iframe, which persists its
    /// own volume independently.) Called once on slider-drag *end*, not per tick,
    /// so the brief atomic write is infrequent. Best-effort; returns any error.
    pub fn persist_volume(&self, volume: u32) -> Result<(), String> {
        self.persistence
            .save_volume(volume.min(100))
            .map_err(|e| format!("save volume: {e}"))
    }

    /// Restore the persisted output volume on startup. Runs unconditionally and
    /// independently of the resume-track state, so volume survives a track that
    /// ended naturally (which clears `playback_state`). Falls back to the
    /// resume-state volume, then leaves the engine default if neither exists.
    pub fn restore_volume(&self) {
        if let Some(volume) = self
            .persistence
            .load_volume()
            .or_else(|| self.persistence.load_playback_state().map(|s| s.volume))
        {
            self.player.set_volume(volume);
        }
    }

    /// Restore playback from saved state on startup (volume always; track only
    /// if its cached file still exists on disk).
    pub fn try_resume_playback(&mut self) {
        let Some(saved) = self.persistence.load_playback_state() else {
            return;
        };

        // Always restore volume, even if the track can't be resumed.
        self.player.set_volume(saved.volume);

        if saved.video_id.is_empty() {
            return;
        }
        let Some(file_path) = self.downloads.get_cached_file(&saved.video_id) else {
            return;
        };
        if !std::path::Path::new(&file_path).exists() {
            return;
        }

        // PlaybackState does not persist the artist; empty until next track change.
        self.player
            .play(file_path, saved.title.clone(), String::new(), saved.duration);
        if saved.position_secs > 1.0 {
            self.player.seek_to(saved.position_secs);
        }
        self.status.emit(PlaybackStatus::Info(format!(
            "Resumed '{}'",
            saved.title
        )));
        self.persistence.clear_playback_state();
    }

    /// Emit an informational status message (e.g. "Restored N tracks").
    pub fn emit_info(&self, message: String) {
        self.status.emit(PlaybackStatus::Info(message));
    }

    /// Abort all in-flight downloads (called on shutdown before saving state).
    pub fn abort_downloads(&self) {
        self.downloads.abort_all();
    }

    /// Persist the full session to disk: playback state (resume position +
    /// volume), history, and the queue. Mirror of the TUI's quit handler. Called
    /// from the window-close hook. Each write is best-effort; a failure of one
    /// must not skip the others, so errors are returned as a collected list for
    /// the caller to log (outside any lock concern — this is synchronous).
    ///
    /// The live player snapshot supplies the current position/volume.
    pub fn save_state(&self) -> Vec<String> {
        let mut errors = Vec::new();
        let snapshot = self.player.snapshot();

        // Playback state: the current track's resume point if one is playing,
        // otherwise an empty descriptor that still carries the volume.
        let state = match self.queue.get_current() {
            Some(current) => PlaybackState {
                video_id: current.video_id.clone(),
                position_secs: snapshot.position_secs,
                title: current.title.clone(),
                duration: current.duration as f64,
                volume: snapshot.volume,
            },
            None => PlaybackState {
                video_id: String::new(),
                position_secs: 0.0,
                title: String::new(),
                duration: 0.0,
                volume: snapshot.volume,
            },
        };
        if let Err(e) = self.persistence.save_playback_state(&state) {
            errors.push(format!("save playback state: {e}"));
        }

        // Volume is a global preference saved independently of the resume track,
        // so it survives a naturally-ended track (which clears playback_state).
        if let Err(e) = self.persistence.save_volume(snapshot.volume) {
            errors.push(format!("save volume: {e}"));
        }

        if let Err(e) = self.persistence.save_history(self.queue.get_history()) {
            errors.push(format!("save history: {e}"));
        }

        let queue_state = PersistedQueue {
            tracks: self.queue.get_queue_list(),
            current_track: self.queue.get_current().cloned(),
        };
        if let Err(e) = self.persistence.save_queue(&queue_state) {
            errors.push(format!("save queue: {e}"));
        }

        errors
    }

    /// Load and restore the queue saved by a previous session, then prefetch a
    /// small batch (current + the next [`STARTUP_DOWNLOAD_COUNT`]) so the first
    /// play is responsive. URLs are validated before restore (defence against a
    /// tampered/old on-disk file). Mirror of the TUI's `load_queue_async`.
    ///
    /// Returns the number of tracks restored.
    pub fn load_queue_from_disk(&mut self) -> usize {
        let Ok(saved) = self.persistence.load_queue() else {
            return 0;
        };

        let valid_tracks: Vec<Track> = saved
            .tracks
            .into_iter()
            .filter(|t| is_allowed_youtube_url(&t.url))
            .collect();
        let valid_current = saved
            .current_track
            .filter(|t| is_allowed_youtube_url(&t.url));
        let count = valid_tracks.len();
        self.queue.restore_queue(valid_tracks, valid_current);

        self.prefetch_startup_batch();
        count
    }

    /// Spawn downloads for the current track (if any) plus the head of the queue
    /// up to [`STARTUP_DOWNLOAD_COUNT`], so playback after a restore is snappy.
    fn prefetch_startup_batch(&self) {
        if let Some(current) = self.queue.get_current() {
            self.downloads
                .spawn_download(current, self.cookie_config.clone());
        }
        let next = self.queue.get_queue_slice(0, STARTUP_DOWNLOAD_COUNT);
        self.downloads
            .ensure_next_tracks_ready(&next, self.cookie_config.clone());
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::VecDeque;
    use std::fs;
    use tempfile::TempDir;

    // -- test doubles --------------------------------------------------------

    #[derive(Debug, Clone, PartialEq)]
    enum PlayerCall {
        Play {
            path: String,
            title: String,
            artist: String,
            duration: f64,
        },
        TogglePause,
        Stop,
        SeekTo(f64),
        SetVolume(u32),
    }

    struct SpyPlayer {
        calls: RefCell<Vec<PlayerCall>>,
        snapshot: RefCell<PlayerSnapshot>,
    }
    impl SpyPlayer {
        fn new() -> Self {
            Self {
                calls: RefCell::new(Vec::new()),
                snapshot: RefCell::new(PlayerSnapshot::default()),
            }
        }
        fn with_state(state: PlayerState) -> Self {
            let s = Self::new();
            s.snapshot.borrow_mut().state = state;
            s
        }
        /// Set the position + volume reported by `snapshot()` (for save_state tests).
        fn with_position_volume(self, position_secs: f64, volume: u32) -> Self {
            {
                let mut s = self.snapshot.borrow_mut();
                s.position_secs = position_secs;
                s.volume = volume;
            }
            self
        }
        fn calls(&self) -> Vec<PlayerCall> {
            self.calls.borrow().clone()
        }
        fn plays(&self) -> Vec<PlayerCall> {
            self.calls
                .borrow()
                .iter()
                .filter(|c| matches!(c, PlayerCall::Play { .. }))
                .cloned()
                .collect()
        }
    }
    impl Player for SpyPlayer {
        fn play(&self, path: String, title: String, artist: String, duration_secs: f64) {
            self.calls.borrow_mut().push(PlayerCall::Play {
                path,
                title,
                artist,
                duration: duration_secs,
            });
        }
        fn toggle_pause(&self) {
            self.calls.borrow_mut().push(PlayerCall::TogglePause);
        }
        fn stop(&self) {
            self.calls.borrow_mut().push(PlayerCall::Stop);
        }
        fn seek_to(&self, secs: f64) {
            self.calls.borrow_mut().push(PlayerCall::SeekTo(secs));
        }
        fn set_volume(&self, volume: u32) {
            self.calls.borrow_mut().push(PlayerCall::SetVolume(volume));
        }
        fn snapshot(&self) -> PlayerSnapshot {
            self.snapshot.borrow().clone()
        }
    }

    #[derive(Debug, Clone, PartialEq)]
    enum DownloadCall {
        Spawn(String),
        Remove(String),
        ClearFailure(String),
        EnsureNext(Vec<String>),
        AbortAll,
    }

    struct FakeDownloads {
        cache: RefCell<HashMap<String, String>>,
        calls: RefCell<Vec<DownloadCall>>,
        spawn_returns: bool,
        poll_queue: RefCell<VecDeque<DownloadResult>>,
    }
    impl FakeDownloads {
        fn new() -> Self {
            Self {
                cache: RefCell::new(HashMap::new()),
                calls: RefCell::new(Vec::new()),
                spawn_returns: true,
                poll_queue: RefCell::new(VecDeque::new()),
            }
        }
        fn with_cached(self, video_id: &str, path: &str) -> Self {
            self.cache
                .borrow_mut()
                .insert(video_id.to_string(), path.to_string());
            self
        }
        fn spawn_returns(mut self, v: bool) -> Self {
            self.spawn_returns = v;
            self
        }
        fn queue_completion(&self, result: DownloadResult) {
            self.poll_queue.borrow_mut().push_back(result);
        }
        fn calls(&self) -> Vec<DownloadCall> {
            self.calls.borrow().clone()
        }
        fn spawn_count(&self) -> usize {
            self.calls
                .borrow()
                .iter()
                .filter(|c| matches!(c, DownloadCall::Spawn(_)))
                .count()
        }
    }
    impl Downloads for FakeDownloads {
        fn get_cached_file(&self, video_id: &str) -> Option<String> {
            self.cache.borrow().get(video_id).cloned()
        }
        fn is_cached(&self, video_id: &str) -> bool {
            self.cache.borrow().contains_key(video_id)
        }
        fn spawn_download(&self, track: &Track, _cookie: CookieConfig) -> bool {
            self.calls
                .borrow_mut()
                .push(DownloadCall::Spawn(track.video_id.clone()));
            self.spawn_returns
        }
        fn remove_from_cache(&self, video_id: &str) {
            self.cache.borrow_mut().remove(video_id);
            self.calls
                .borrow_mut()
                .push(DownloadCall::Remove(video_id.to_string()));
        }
        fn clear_failure(&self, video_id: &str) {
            self.calls
                .borrow_mut()
                .push(DownloadCall::ClearFailure(video_id.to_string()));
        }
        fn ensure_next_tracks_ready(&self, next: &[&Track], _cookie: CookieConfig) {
            self.calls.borrow_mut().push(DownloadCall::EnsureNext(
                next.iter().map(|t| t.video_id.clone()).collect(),
            ));
        }
        fn get_cache_snapshot(&self) -> HashMap<String, String> {
            self.cache.borrow().clone()
        }
        fn poll_completion(&mut self) -> Option<DownloadResult> {
            self.poll_queue.borrow_mut().pop_front()
        }
        fn abort_all(&self) {
            self.calls.borrow_mut().push(DownloadCall::AbortAll);
        }
    }

    struct RecordingSink {
        msgs: RefCell<Vec<PlaybackStatus>>,
    }
    impl RecordingSink {
        fn new() -> Self {
            Self {
                msgs: RefCell::new(Vec::new()),
            }
        }
        fn errors(&self) -> Vec<String> {
            self.msgs
                .borrow()
                .iter()
                .filter_map(|m| match m {
                    PlaybackStatus::Error(s) => Some(s.clone()),
                    _ => None,
                })
                .collect()
        }
        fn infos(&self) -> Vec<String> {
            self.msgs
                .borrow()
                .iter()
                .filter_map(|m| match m {
                    PlaybackStatus::Info(s) => Some(s.clone()),
                    _ => None,
                })
                .collect()
        }
        fn downloads_started(&self) -> Vec<String> {
            self.msgs
                .borrow()
                .iter()
                .filter_map(|m| match m {
                    PlaybackStatus::DownloadStarted(s) => Some(s.clone()),
                    _ => None,
                })
                .collect()
        }
        fn download_finished_count(&self) -> usize {
            self.msgs
                .borrow()
                .iter()
                .filter(|m| matches!(m, PlaybackStatus::DownloadFinished))
                .count()
        }
    }
    impl StatusSink for RecordingSink {
        fn emit(&self, status: PlaybackStatus) {
            self.msgs.borrow_mut().push(status);
        }
    }

    // -- helpers -------------------------------------------------------------

    type TestController = PlaybackController<SpyPlayer, FakeDownloads, RecordingSink>;

    fn track(id: &str, url: &str) -> Track {
        Track::new(
            id.to_string(),
            format!("Title {id}"),
            180,
            format!("Artist {id}"),
            url.to_string(),
        )
    }
    /// A track with a valid (allowlisted) YouTube URL.
    fn yt_track(id: &str) -> Track {
        track(id, &format!("https://www.youtube.com/watch?v={id}"))
    }

    fn make(
        player: SpyPlayer,
        downloads: FakeDownloads,
        tmp: &TempDir,
    ) -> (TestController, ()) {
        let persistence = PersistenceService::from_dir(tmp.path().to_path_buf());
        let ctrl = PlaybackController::new(
            Queue::new(),
            downloads,
            player,
            persistence,
            RecordingSink::new(),
            Some((true, "chrome".to_string())),
        );
        (ctrl, ())
    }

    // Convenience accessors into private fields (tests are in-module).
    impl TestController {
        fn t_pending(&self) -> Option<String> {
            self.pending_play_track.as_ref().map(|t| t.video_id.clone())
        }
        fn t_downloading(&self) -> Option<String> {
            self.currently_downloading.clone()
        }
    }

    // === play_track_from_cache_or_download =================================

    #[test]
    fn cache_hit_plays_and_ensures_lookahead() {
        let tmp = TempDir::new().unwrap();
        let file = tmp.path().join("a.opus");
        fs::write(&file, b"x").unwrap();
        let dl = FakeDownloads::new().with_cached("a", file.to_str().unwrap());
        let (mut c, _) = make(SpyPlayer::new(), dl, &tmp);

        let t = yt_track("a");
        c.play_track_from_cache_or_download(&t);

        let plays = c.player.plays();
        assert_eq!(plays.len(), 1);
        assert_eq!(
            plays[0],
            PlayerCall::Play {
                path: file.to_str().unwrap().to_string(),
                title: "Title a".into(),
                artist: "Artist a".into(),
                duration: 180.0,
            }
        );
        assert!(c.t_pending().is_none());
        assert!(c.t_downloading().is_none());
        assert!(c
            .downloads
            .calls()
            .iter()
            .any(|x| matches!(x, DownloadCall::EnsureNext(_))));
        assert_eq!(c.downloads.spawn_count(), 0);
    }

    #[test]
    fn cache_entry_but_missing_file_removes_and_spawns() {
        let tmp = TempDir::new().unwrap();
        // Path recorded in cache but file does NOT exist on disk.
        let missing = tmp.path().join("gone.opus");
        let dl = FakeDownloads::new().with_cached("a", missing.to_str().unwrap());
        let (mut c, _) = make(SpyPlayer::new(), dl, &tmp);

        c.play_track_from_cache_or_download(&yt_track("a"));

        assert!(c.player.plays().is_empty());
        assert!(c
            .downloads
            .calls()
            .contains(&DownloadCall::Remove("a".into())));
        assert_eq!(c.t_pending().as_deref(), Some("a"));
        assert_eq!(c.downloads.spawn_count(), 1);
        assert_eq!(c.t_downloading().as_deref(), Some("Title a"));
    }

    #[test]
    fn cache_miss_file_spawn_false_leaves_downloading_none() {
        let tmp = TempDir::new().unwrap();
        let missing = tmp.path().join("gone.opus");
        let dl = FakeDownloads::new()
            .with_cached("a", missing.to_str().unwrap())
            .spawn_returns(false);
        let (mut c, _) = make(SpyPlayer::new(), dl, &tmp);

        c.play_track_from_cache_or_download(&yt_track("a"));

        assert_eq!(c.t_pending().as_deref(), Some("a"));
        assert!(c.t_downloading().is_none());
    }

    #[test]
    fn not_cached_allowed_url_sets_pending_and_spawns() {
        let tmp = TempDir::new().unwrap();
        let (mut c, _) = make(SpyPlayer::new(), FakeDownloads::new(), &tmp);

        c.play_track_from_cache_or_download(&yt_track("a"));

        assert!(c.player.plays().is_empty());
        assert_eq!(c.t_pending().as_deref(), Some("a"));
        assert_eq!(c.downloads.spawn_count(), 1);
        assert_eq!(c.t_downloading().as_deref(), Some("Title a"));
    }

    #[test]
    fn explicit_play_clears_failure_before_spawn() {
        // A user-initiated play must clear any recorded download failure first,
        // so a prior transient failure can't permanently block replay.
        let tmp = TempDir::new().unwrap();
        let (mut c, _) = make(SpyPlayer::new(), FakeDownloads::new(), &tmp);

        c.play_track_from_cache_or_download(&yt_track("a"));

        let calls = c.downloads.calls();
        let clear_pos = calls
            .iter()
            .position(|x| matches!(x, DownloadCall::ClearFailure(v) if v == "a"));
        let spawn_pos = calls
            .iter()
            .position(|x| matches!(x, DownloadCall::Spawn(v) if v == "a"));
        assert!(clear_pos.is_some(), "expected ClearFailure(a)");
        assert!(spawn_pos.is_some(), "expected Spawn(a)");
        // Clearing must happen BEFORE the spawn.
        assert!(clear_pos < spawn_pos);
    }

    #[test]
    fn not_cached_disallowed_url_errors_no_spawn() {
        let tmp = TempDir::new().unwrap();
        let (mut c, _) = make(SpyPlayer::new(), FakeDownloads::new(), &tmp);

        c.play_track_from_cache_or_download(&track("a", "https://evil.example.com/x"));

        assert!(c.player.plays().is_empty());
        assert_eq!(c.downloads.spawn_count(), 0);
        assert!(c.t_pending().is_none());
        assert_eq!(
            c.status.errors(),
            vec!["Cannot play non-YouTube URL".to_string()]
        );
    }

    // === download-progress status ==========================================

    #[test]
    fn spawn_emits_download_started_with_title() {
        let tmp = TempDir::new().unwrap();
        let (mut c, _) = make(SpyPlayer::new(), FakeDownloads::new(), &tmp);

        c.play_track_from_cache_or_download(&yt_track("a"));

        assert_eq!(c.status.downloads_started(), vec!["Title a".to_string()]);
    }

    #[test]
    fn spawn_does_not_emit_download_started_when_spawn_fails() {
        let tmp = TempDir::new().unwrap();
        let dl = FakeDownloads::new().spawn_returns(false);
        let (mut c, _) = make(SpyPlayer::new(), dl, &tmp);

        c.play_track_from_cache_or_download(&yt_track("a"));

        assert!(c.status.downloads_started().is_empty());
    }

    #[test]
    fn cache_hit_emits_no_download_status() {
        let tmp = TempDir::new().unwrap();
        let file = tmp.path().join("a.opus");
        fs::write(&file, b"x").unwrap();
        let dl = FakeDownloads::new().with_cached("a", file.to_str().unwrap());
        let (mut c, _) = make(SpyPlayer::new(), dl, &tmp);

        c.play_track_from_cache_or_download(&yt_track("a"));

        assert!(c.status.downloads_started().is_empty());
        assert_eq!(c.status.download_finished_count(), 0);
    }

    #[test]
    fn completion_of_pending_emits_download_finished() {
        let tmp = TempDir::new().unwrap();
        let (mut c, _) = make(SpyPlayer::new(), FakeDownloads::new(), &tmp);
        c.pending_play_track = Some(yt_track("a"));

        c.handle_download_completion("a".to_string(), Ok("/tmp/a.opus".to_string()));

        assert_eq!(c.status.download_finished_count(), 1);
        assert_eq!(c.player.plays().len(), 1);
    }

    #[test]
    fn failed_download_emits_download_finished_and_error() {
        let tmp = TempDir::new().unwrap();
        let (mut c, _) = make(SpyPlayer::new(), FakeDownloads::new(), &tmp);
        c.pending_play_track = Some(yt_track("a"));

        c.handle_download_completion("a".to_string(), Err("boom".to_string()));

        assert_eq!(c.status.download_finished_count(), 1);
        assert!(c.status.errors().iter().any(|e| e.contains("boom")));
    }

    #[test]
    fn completion_of_non_pending_emits_no_download_finished() {
        let tmp = TempDir::new().unwrap();
        let (mut c, _) = make(SpyPlayer::new(), FakeDownloads::new(), &tmp);
        c.pending_play_track = Some(yt_track("a"));

        // A different track's download lands (lookahead prefetch) — must not
        // clear the indicator for the track the user is still waiting on.
        c.handle_download_completion("other".to_string(), Ok("/tmp/other.opus".to_string()));

        assert_eq!(c.status.download_finished_count(), 0);
    }

    #[test]
    fn clear_pending_during_download_emits_download_finished() {
        // Navigating away while a download is in flight, landing on a cache hit
        // (next path does NOT re-spawn), must still clear the spinner.
        let tmp = TempDir::new().unwrap();
        let file = tmp.path().join("b.opus");
        fs::write(&file, b"x").unwrap();
        let dl = FakeDownloads::new().with_cached("b", file.to_str().unwrap());
        let (mut c, _) = make(SpyPlayer::new(), dl, &tmp);
        c.enqueue(yt_track("b"));
        c.pending_play_track = Some(yt_track("a"));
        c.currently_downloading = Some("Title a".to_string());

        c.play_next().unwrap();

        assert_eq!(c.status.download_finished_count(), 1);
        assert!(c.t_downloading().is_none());
    }

    #[test]
    fn clear_pending_with_nothing_downloading_is_silent() {
        // A cache-hit navigation (no in-flight download) must NOT emit a
        // spurious DownloadFinished.
        let tmp = TempDir::new().unwrap();
        let file = tmp.path().join("b.opus");
        fs::write(&file, b"x").unwrap();
        let dl = FakeDownloads::new().with_cached("b", file.to_str().unwrap());
        let (mut c, _) = make(SpyPlayer::new(), dl, &tmp);
        c.enqueue(yt_track("b"));

        c.play_next().unwrap();

        assert_eq!(c.status.download_finished_count(), 0);
    }

    #[test]
    fn retry_pending_emits_download_started() {
        let tmp = TempDir::new().unwrap();
        let (mut c, _) = make(SpyPlayer::new(), FakeDownloads::new(), &tmp);
        c.pending_play_track = Some(yt_track("a"));
        // currently_downloading is None + not cached -> retry re-spawns.

        c.retry_pending();

        assert_eq!(c.status.downloads_started(), vec!["Title a".to_string()]);
    }

    // === play_next / play_previous =========================================

    #[test]
    fn play_next_clears_pending_first_then_plays() {
        let tmp = TempDir::new().unwrap();
        let file = tmp.path().join("b.opus");
        fs::write(&file, b"x").unwrap();
        let dl = FakeDownloads::new().with_cached("b", file.to_str().unwrap());
        let (mut c, _) = make(SpyPlayer::new(), dl, &tmp);
        c.enqueue(yt_track("b"));
        // Seed stale pending state that must be cleared.
        c.pending_play_track = Some(yt_track("stale"));
        c.currently_downloading = Some("stale".into());

        c.play_next().unwrap();

        // Next track was a cache hit → it plays, and pending stays cleared
        // (proving the clear-first ran; a cache hit never sets pending).
        assert_eq!(c.player.plays().len(), 1);
        assert!(c.t_pending().is_none());
        assert!(c.t_downloading().is_none());
    }

    #[test]
    fn play_next_empty_queue_errors() {
        let tmp = TempDir::new().unwrap();
        let (mut c, _) = make(SpyPlayer::new(), FakeDownloads::new(), &tmp);
        assert_eq!(c.play_next(), Err("Queue is empty!".to_string()));
        assert!(c.player.plays().is_empty());
    }

    #[test]
    fn play_next_limits_history() {
        let tmp = TempDir::new().unwrap();
        let file = tmp.path().join("cur.opus");
        fs::write(&file, b"x").unwrap();
        let dl = FakeDownloads::new().with_cached("cur", file.to_str().unwrap());
        let (mut c, _) = make(SpyPlayer::new(), dl, &tmp);
        // Overfill history beyond MAX_HISTORY_SIZE.
        for i in 0..(MAX_HISTORY_SIZE + 20) {
            c.queue.add_to_history(yt_track(&format!("h{i}")));
        }
        c.enqueue(yt_track("cur"));

        c.play_next().unwrap();

        assert!(c.queue.get_history().len() <= MAX_HISTORY_SIZE);
    }

    #[test]
    fn play_previous_clears_pending_first() {
        let tmp = TempDir::new().unwrap();
        let file = tmp.path().join("p.opus");
        fs::write(&file, b"x").unwrap();
        let dl = FakeDownloads::new().with_cached("p", file.to_str().unwrap());
        let (mut c, _) = make(SpyPlayer::new(), dl, &tmp);
        // Build history so previous() yields something: play two, go back.
        c.queue.add_to_history(yt_track("p"));
        // Make "p" the previous by setting a current then going back.
        c.enqueue(yt_track("cur"));
        let _ = c.queue.start_or_next();
        c.pending_play_track = Some(yt_track("stale"));

        let _ = c.play_previous();
        assert!(c.t_pending().is_none());
    }

    #[test]
    fn play_previous_no_history_errors() {
        let tmp = TempDir::new().unwrap();
        let (mut c, _) = make(SpyPlayer::new(), FakeDownloads::new(), &tmp);
        assert_eq!(c.play_previous(), Err("No previous track!".to_string()));
    }

    // === play_current_or_first =============================================

    #[test]
    fn play_current_or_first_uses_current() {
        let tmp = TempDir::new().unwrap();
        let file = tmp.path().join("cur.opus");
        fs::write(&file, b"x").unwrap();
        let dl = FakeDownloads::new().with_cached("cur", file.to_str().unwrap());
        let (mut c, _) = make(SpyPlayer::new(), dl, &tmp);
        c.enqueue(yt_track("cur"));
        let _ = c.queue.start_or_next(); // make "cur" current

        c.play_current_or_first().unwrap();
        assert_eq!(c.player.plays().len(), 1);
    }

    #[test]
    fn play_current_or_first_starts_first_when_no_current() {
        let tmp = TempDir::new().unwrap();
        let file = tmp.path().join("f.opus");
        fs::write(&file, b"x").unwrap();
        let dl = FakeDownloads::new().with_cached("f", file.to_str().unwrap());
        let (mut c, _) = make(SpyPlayer::new(), dl, &tmp);
        c.enqueue(yt_track("f"));

        c.play_current_or_first().unwrap();
        assert_eq!(c.player.plays().len(), 1);
    }

    #[test]
    fn play_current_or_first_empty_errors() {
        let tmp = TempDir::new().unwrap();
        let (mut c, _) = make(SpyPlayer::new(), FakeDownloads::new(), &tmp);
        assert_eq!(c.play_current_or_first(), Err("Queue is empty!".to_string()));
    }

    #[test]
    fn play_current_or_first_clears_pending() {
        let tmp = TempDir::new().unwrap();
        let file = tmp.path().join("f.opus");
        fs::write(&file, b"x").unwrap();
        let dl = FakeDownloads::new().with_cached("f", file.to_str().unwrap());
        let (mut c, _) = make(SpyPlayer::new(), dl, &tmp);
        c.enqueue(yt_track("f"));
        c.pending_play_track = Some(yt_track("stale"));

        c.play_current_or_first().unwrap();
        assert!(c.t_pending().is_none());
    }

    // === toggle_pause_or_start =============================================

    #[test]
    fn toggle_nothing_current_queue_nonempty_plays_first() {
        let tmp = TempDir::new().unwrap();
        let file = tmp.path().join("f.opus");
        fs::write(&file, b"x").unwrap();
        let dl = FakeDownloads::new().with_cached("f", file.to_str().unwrap());
        let (mut c, _) = make(SpyPlayer::new(), dl, &tmp);
        c.enqueue(yt_track("f"));

        c.toggle_pause_or_start().unwrap();
        assert_eq!(c.player.plays().len(), 1);
        assert!(!c.player.calls().contains(&PlayerCall::TogglePause));
    }

    #[test]
    fn toggle_stopped_with_current_reloads() {
        let tmp = TempDir::new().unwrap();
        let file = tmp.path().join("f.opus");
        fs::write(&file, b"x").unwrap();
        let dl = FakeDownloads::new().with_cached("f", file.to_str().unwrap());
        let (mut c, _) = make(SpyPlayer::with_state(PlayerState::Stopped), dl, &tmp);
        c.enqueue(yt_track("f"));
        let _ = c.queue.start_or_next(); // "f" is current

        c.toggle_pause_or_start().unwrap();
        assert_eq!(c.player.plays().len(), 1);
    }

    #[test]
    fn toggle_playing_toggles_pause() {
        let tmp = TempDir::new().unwrap();
        let file = tmp.path().join("f.opus");
        fs::write(&file, b"x").unwrap();
        let dl = FakeDownloads::new().with_cached("f", file.to_str().unwrap());
        let (mut c, _) = make(SpyPlayer::with_state(PlayerState::Playing), dl, &tmp);
        c.enqueue(yt_track("f"));
        let _ = c.queue.start_or_next();

        c.toggle_pause_or_start().unwrap();
        assert!(c.player.plays().is_empty());
        assert!(c.player.calls().contains(&PlayerCall::TogglePause));
    }

    // === enqueue dedup / remove / clear ====================================

    #[test]
    fn enqueue_adds_new_track_returns_true() {
        let tmp = TempDir::new().unwrap();
        let (mut c, _) = make(SpyPlayer::new(), FakeDownloads::new(), &tmp);
        assert!(c.enqueue(yt_track("a")));
        assert_eq!(c.queue_list().len(), 1);
    }

    #[test]
    fn enqueue_skips_duplicate_returns_false() {
        let tmp = TempDir::new().unwrap();
        let (mut c, _) = make(SpyPlayer::new(), FakeDownloads::new(), &tmp);
        assert!(c.enqueue(yt_track("a")));
        assert!(!c.enqueue(yt_track("a")));
        assert_eq!(c.queue_list().len(), 1);
    }

    #[test]
    fn enqueue_skips_current_track_as_duplicate() {
        let tmp = TempDir::new().unwrap();
        let (mut c, _) = make(SpyPlayer::new(), FakeDownloads::new(), &tmp);
        c.enqueue(yt_track("a"));
        let _ = c.queue.start_or_next(); // "a" becomes current, queue empty
        assert!(!c.enqueue(yt_track("a")));
        assert!(c.queue_list().is_empty());
    }

    /// A YouTube track with an explicit duration (seconds).
    fn yt_track_dur(id: &str, duration: u64) -> Track {
        let mut t = yt_track(id);
        t.duration = duration;
        t
    }

    #[test]
    fn music_only_skips_long_tracks() {
        let tmp = TempDir::new().unwrap();
        let (mut c, _) = make(SpyPlayer::new(), FakeDownloads::new(), &tmp);
        c.set_music_only(true);
        assert!(c.music_only());

        // Over the threshold -> skipped; at/under -> added.
        assert!(!c.enqueue(yt_track_dur("long", MAX_TRACK_DURATION_SECS + 1)));
        assert!(c.enqueue(yt_track_dur("ok", MAX_TRACK_DURATION_SECS)));
        assert_eq!(c.queue_list().len(), 1);
        assert_eq!(c.queue_list()[0].video_id, "ok");
    }

    #[test]
    fn music_only_off_allows_long_tracks() {
        let tmp = TempDir::new().unwrap();
        let (mut c, _) = make(SpyPlayer::new(), FakeDownloads::new(), &tmp);
        assert!(!c.music_only()); // default off
        assert!(c.enqueue(yt_track_dur("long", MAX_TRACK_DURATION_SECS + 9999)));
        assert_eq!(c.queue_list().len(), 1);
    }

    #[test]
    fn play_now_clears_queue_sets_current_and_plays() {
        let tmp = TempDir::new().unwrap();
        let file = tmp.path().join("now.opus");
        fs::write(&file, b"x").unwrap();
        let dl = FakeDownloads::new().with_cached("now", file.to_str().unwrap());
        let (mut c, _) = make(SpyPlayer::new(), dl, &tmp);
        c.enqueue(yt_track("q1"));
        c.enqueue(yt_track("q2"));

        c.play_now(yt_track("now"));

        assert_eq!(c.player.plays().len(), 1);
        assert_eq!(c.current_track().unwrap().video_id, "now");
        assert!(c.queue_list().is_empty());
    }

    #[test]
    fn remove_from_queue_removes_and_returns_true() {
        let tmp = TempDir::new().unwrap();
        let (mut c, _) = make(SpyPlayer::new(), FakeDownloads::new(), &tmp);
        c.enqueue(yt_track("a"));
        c.enqueue(yt_track("b"));
        assert!(c.remove_from_queue(0));
        assert_eq!(c.queue_list().len(), 1);
        assert_eq!(c.queue_list()[0].video_id, "b");
    }

    #[test]
    fn remove_from_queue_out_of_bounds_returns_false() {
        let tmp = TempDir::new().unwrap();
        let (mut c, _) = make(SpyPlayer::new(), FakeDownloads::new(), &tmp);
        c.enqueue(yt_track("a"));
        assert!(!c.remove_from_queue(5));
        assert_eq!(c.queue_list().len(), 1);
    }

    #[test]
    fn clear_queue_empties_upcoming_keeps_current() {
        let tmp = TempDir::new().unwrap();
        let (mut c, _) = make(SpyPlayer::new(), FakeDownloads::new(), &tmp);
        c.enqueue(yt_track("a"));
        c.enqueue(yt_track("b"));
        let _ = c.queue.start_or_next(); // "a" current, "b" queued
        c.clear_queue();
        assert!(c.queue_list().is_empty());
        assert_eq!(c.current_track().unwrap().video_id, "a");
    }

    #[test]
    fn enqueue_tracks_adds_all_and_dedups() {
        let tmp = TempDir::new().unwrap();
        let (mut c, _) = make(SpyPlayer::new(), FakeDownloads::new(), &tmp);
        c.enqueue(yt_track("a"));
        let added = c.enqueue_tracks(vec![yt_track("a"), yt_track("b"), yt_track("c")]);
        assert_eq!(added, 2); // "a" is a duplicate
        assert_eq!(c.queue_list().len(), 3);
    }

    // === history ===========================================================

    #[test]
    fn history_returns_newest_first() {
        let tmp = TempDir::new().unwrap();
        let (mut c, _) = make(SpyPlayer::new(), FakeDownloads::new(), &tmp);
        c.queue.add_to_history(yt_track("old"));
        c.queue.add_to_history(yt_track("new"));
        let h = c.history();
        assert_eq!(h.len(), 2);
        assert_eq!(h[0].video_id, "new");
        assert_eq!(h[1].video_id, "old");
    }

    #[test]
    fn clear_history_empties_it() {
        let tmp = TempDir::new().unwrap();
        let (mut c, _) = make(SpyPlayer::new(), FakeDownloads::new(), &tmp);
        c.queue.add_to_history(yt_track("a"));
        c.clear_history();
        assert!(c.history().is_empty());
    }

    #[test]
    fn remove_from_history_removes_by_newest_first_index() {
        let tmp = TempDir::new().unwrap();
        let (mut c, _) = make(SpyPlayer::new(), FakeDownloads::new(), &tmp);
        // Stored oldest→newest; history() view is newest-first: [new, mid, old].
        c.queue.add_to_history(yt_track("old"));
        c.queue.add_to_history(yt_track("mid"));
        c.queue.add_to_history(yt_track("new"));

        // Remove index 0 (newest) → "new" gone, leaving [mid, old].
        assert!(c.remove_from_history(0));
        let h = c.history();
        assert_eq!(h.len(), 2);
        assert_eq!(h[0].video_id, "mid");
        assert_eq!(h[1].video_id, "old");

        // Remove index 1 (oldest of the remaining) → leaves [mid].
        assert!(c.remove_from_history(1));
        let h = c.history();
        assert_eq!(h.len(), 1);
        assert_eq!(h[0].video_id, "mid");
    }

    #[test]
    fn remove_from_history_out_of_bounds_returns_false() {
        let tmp = TempDir::new().unwrap();
        let (mut c, _) = make(SpyPlayer::new(), FakeDownloads::new(), &tmp);
        c.queue.add_to_history(yt_track("a"));
        assert!(!c.remove_from_history(5));
        assert_eq!(c.history().len(), 1);
    }

    #[test]
    fn play_from_history_plays_and_sets_current_preserving_queue() {
        let tmp = TempDir::new().unwrap();
        let file = tmp.path().join("h.opus");
        fs::write(&file, b"x").unwrap();
        let dl = FakeDownloads::new().with_cached("new", file.to_str().unwrap());
        let (mut c, _) = make(SpyPlayer::new(), dl, &tmp);
        c.enqueue(yt_track("q1")); // upcoming queue must survive a history replay
        c.queue.add_to_history(yt_track("old"));
        c.queue.add_to_history(yt_track("new"));

        assert!(c.play_from_history(0)); // index 0 = newest = "new"

        assert_eq!(c.player.plays().len(), 1);
        // The replayed track is now the queue's current (no now-playing desync).
        assert_eq!(c.current_track().unwrap().video_id, "new");
        // Upcoming queue is untouched.
        assert_eq!(c.queue_list().len(), 1);
        assert_eq!(c.queue_list()[0].video_id, "q1");
    }

    #[test]
    fn play_from_history_out_of_bounds_returns_false() {
        let tmp = TempDir::new().unwrap();
        let (mut c, _) = make(SpyPlayer::new(), FakeDownloads::new(), &tmp);
        assert!(!c.play_from_history(0));
        assert!(c.player.plays().is_empty());
    }

    // === play_track_at_index ===============================================

    #[test]
    fn play_track_at_index_valid_plays_selected() {
        let tmp = TempDir::new().unwrap();
        let file = tmp.path().join("t2.opus");
        fs::write(&file, b"x").unwrap();
        let dl = FakeDownloads::new().with_cached("t2", file.to_str().unwrap());
        let (mut c, _) = make(SpyPlayer::new(), dl, &tmp);
        c.enqueue(yt_track("t0"));
        c.enqueue(yt_track("t1"));
        c.enqueue(yt_track("t2"));

        c.play_track_at_index(2).unwrap();
        let plays = c.player.plays();
        assert_eq!(plays.len(), 1);
        match &plays[0] {
            PlayerCall::Play { title, .. } => assert_eq!(title, "Title t2"),
            _ => panic!(),
        }
    }

    #[test]
    fn play_track_at_index_out_of_bounds_errors() {
        let tmp = TempDir::new().unwrap();
        let (mut c, _) = make(SpyPlayer::new(), FakeDownloads::new(), &tmp);
        c.enqueue(yt_track("t0"));
        assert_eq!(c.play_track_at_index(5), Err("Invalid selection".to_string()));
        assert!(c.player.plays().is_empty());
    }

    #[test]
    fn play_track_at_index_clears_pending() {
        let tmp = TempDir::new().unwrap();
        let file = tmp.path().join("t0.opus");
        fs::write(&file, b"x").unwrap();
        let dl = FakeDownloads::new().with_cached("t0", file.to_str().unwrap());
        let (mut c, _) = make(SpyPlayer::new(), dl, &tmp);
        c.enqueue(yt_track("t0"));
        c.pending_play_track = Some(yt_track("stale"));

        c.play_track_at_index(0).unwrap();
        assert!(c.t_pending().is_none());
    }

    // === handle_download_completion — Ok ===================================

    #[test]
    fn completion_ok_matching_pending_plays_and_clears() {
        let tmp = TempDir::new().unwrap();
        let (mut c, _) = make(SpyPlayer::new(), FakeDownloads::new(), &tmp);
        c.enqueue(yt_track("a"));
        c.pending_play_track = Some(yt_track("a"));
        c.currently_downloading = Some("Title a".into());

        c.handle_download_completion("a".into(), Ok("/tmp/a.opus".into()));

        let plays = c.player.plays();
        assert_eq!(plays.len(), 1);
        match &plays[0] {
            PlayerCall::Play { path, title, .. } => {
                assert_eq!(path, "/tmp/a.opus");
                assert_eq!(title, "Title a");
            }
            _ => panic!(),
        }
        assert!(c.t_pending().is_none());
        assert!(c.t_downloading().is_none());
        assert!(c
            .downloads
            .calls()
            .iter()
            .any(|x| matches!(x, DownloadCall::EnsureNext(_))));
    }

    #[test]
    fn completion_ok_nonmatching_does_not_play() {
        let tmp = TempDir::new().unwrap();
        let (mut c, _) = make(SpyPlayer::new(), FakeDownloads::new(), &tmp);
        c.pending_play_track = Some(yt_track("a"));

        c.handle_download_completion("other".into(), Ok("/tmp/other.opus".into()));
        assert!(c.player.plays().is_empty());
        assert_eq!(c.t_pending().as_deref(), Some("a"));
    }

    #[test]
    fn completion_ok_no_pending_does_not_play() {
        let tmp = TempDir::new().unwrap();
        let (mut c, _) = make(SpyPlayer::new(), FakeDownloads::new(), &tmp);
        c.handle_download_completion("a".into(), Ok("/tmp/a.opus".into()));
        assert!(c.player.plays().is_empty());
    }

    // === handle_download_completion — Err ==================================

    #[test]
    fn completion_err_matching_sets_error_and_clears() {
        let tmp = TempDir::new().unwrap();
        let (mut c, _) = make(SpyPlayer::new(), FakeDownloads::new(), &tmp);
        c.pending_play_track = Some(yt_track("a"));
        c.currently_downloading = Some("Title a".into());

        c.handle_download_completion("a".into(), Err("boom".into()));
        assert!(c.t_pending().is_none());
        assert!(c.t_downloading().is_none());
        assert!(c.status.errors().iter().any(|e| e.contains("boom")));
    }

    #[test]
    fn completion_err_nonmatching_keeps_pending() {
        let tmp = TempDir::new().unwrap();
        let (mut c, _) = make(SpyPlayer::new(), FakeDownloads::new(), &tmp);
        c.pending_play_track = Some(yt_track("a"));

        c.handle_download_completion("other".into(), Err("boom".into()));
        assert_eq!(c.t_pending().as_deref(), Some("a"));
    }

    // === RETRY PENDING =====================================================

    #[test]
    fn retry_pending_respawns_when_not_cached_and_idle() {
        let tmp = TempDir::new().unwrap();
        let (mut c, _) = make(SpyPlayer::new(), FakeDownloads::new(), &tmp);
        // pending "a" still not cached; currently_downloading None after a
        // non-matching completion → retry should re-spawn "a".
        c.pending_play_track = Some(yt_track("a"));
        c.currently_downloading = None;

        c.handle_download_completion("other".into(), Ok("/tmp/other.opus".into()));
        assert!(c
            .downloads
            .calls()
            .contains(&DownloadCall::Spawn("a".into())));
        assert_eq!(c.t_downloading().as_deref(), Some("Title a"));
    }

    #[test]
    fn retry_pending_skipped_when_downloading() {
        let tmp = TempDir::new().unwrap();
        let (mut c, _) = make(SpyPlayer::new(), FakeDownloads::new(), &tmp);
        c.pending_play_track = Some(yt_track("a"));
        c.currently_downloading = Some("Title a".into());

        c.handle_download_completion("other".into(), Err("x".into()));
        assert_eq!(c.downloads.spawn_count(), 0);
    }

    #[test]
    fn retry_pending_skipped_when_cached() {
        let tmp = TempDir::new().unwrap();
        let dl = FakeDownloads::new().with_cached("a", "/tmp/a.opus");
        let (mut c, _) = make(SpyPlayer::new(), dl, &tmp);
        c.pending_play_track = Some(yt_track("a"));
        c.currently_downloading = None;

        c.handle_download_completion("other".into(), Err("x".into()));
        assert_eq!(c.downloads.spawn_count(), 0);
    }

    // === cache persistence =================================================

    #[test]
    fn completion_ok_marks_cache_dirty() {
        let tmp = TempDir::new().unwrap();
        let (mut c, _) = make(SpyPlayer::new(), FakeDownloads::new(), &tmp);
        c.pending_play_track = Some(yt_track("a"));
        c.handle_download_completion("a".into(), Ok("/tmp/a.opus".into()));
        assert!(c.take_dirty_cache_snapshot().is_some());
    }

    #[test]
    fn completion_err_marks_cache_dirty() {
        let tmp = TempDir::new().unwrap();
        let (mut c, _) = make(SpyPlayer::new(), FakeDownloads::new(), &tmp);
        c.pending_play_track = Some(yt_track("a"));
        c.handle_download_completion("a".into(), Err("x".into()));
        assert!(c.take_dirty_cache_snapshot().is_some());
    }

    // === try_resume_playback ===============================================

    fn save_state(p: &PersistenceService, st: crusty_core::PlaybackState) {
        p.save_playback_state(&st).unwrap();
    }
    fn pstate(video_id: &str, pos: f64, vol: u32) -> crusty_core::PlaybackState {
        crusty_core::PlaybackState {
            video_id: video_id.to_string(),
            position_secs: pos,
            title: format!("Title {video_id}"),
            duration: 180.0,
            volume: vol,
        }
    }

    #[test]
    fn resume_always_restores_volume() {
        let tmp = TempDir::new().unwrap();
        let (mut c, _) = make(SpyPlayer::new(), FakeDownloads::new(), &tmp);
        save_state(&c.persistence, pstate("", 0.0, 42));
        c.try_resume_playback();
        assert!(c.player.calls().contains(&PlayerCall::SetVolume(42)));
    }

    #[test]
    fn resume_empty_video_id_no_play() {
        let tmp = TempDir::new().unwrap();
        let (mut c, _) = make(SpyPlayer::new(), FakeDownloads::new(), &tmp);
        save_state(&c.persistence, pstate("", 0.0, 50));
        c.try_resume_playback();
        assert!(c.player.plays().is_empty());
    }

    #[test]
    fn resume_cache_hit_plays_and_seeks() {
        let tmp = TempDir::new().unwrap();
        let file = tmp.path().join("a.opus");
        fs::write(&file, b"x").unwrap();
        let dl = FakeDownloads::new().with_cached("a", file.to_str().unwrap());
        let (mut c, _) = make(SpyPlayer::new(), dl, &tmp);
        save_state(&c.persistence, pstate("a", 30.0, 70));

        c.try_resume_playback();
        assert_eq!(c.player.plays().len(), 1);
        assert!(c.player.calls().contains(&PlayerCall::SeekTo(30.0)));
        assert!(c.status.infos().iter().any(|m| m.contains("Resumed")));
        // saved state cleared
        assert!(c.persistence.load_playback_state().is_none());
    }

    #[test]
    fn resume_low_position_no_seek() {
        let tmp = TempDir::new().unwrap();
        let file = tmp.path().join("a.opus");
        fs::write(&file, b"x").unwrap();
        let dl = FakeDownloads::new().with_cached("a", file.to_str().unwrap());
        let (mut c, _) = make(SpyPlayer::new(), dl, &tmp);
        save_state(&c.persistence, pstate("a", 0.5, 70));

        c.try_resume_playback();
        assert_eq!(c.player.plays().len(), 1);
        assert!(!c
            .player
            .calls()
            .iter()
            .any(|x| matches!(x, PlayerCall::SeekTo(_))));
    }

    #[test]
    fn resume_no_cache_entry_no_play() {
        let tmp = TempDir::new().unwrap();
        let (mut c, _) = make(SpyPlayer::new(), FakeDownloads::new(), &tmp);
        save_state(&c.persistence, pstate("a", 30.0, 70));
        c.try_resume_playback();
        assert!(c.player.plays().is_empty());
    }

    #[test]
    fn resume_cache_entry_missing_file_no_play() {
        let tmp = TempDir::new().unwrap();
        let missing = tmp.path().join("gone.opus");
        let dl = FakeDownloads::new().with_cached("a", missing.to_str().unwrap());
        let (mut c, _) = make(SpyPlayer::new(), dl, &tmp);
        save_state(&c.persistence, pstate("a", 30.0, 70));
        c.try_resume_playback();
        assert!(c.player.plays().is_empty());
    }

    #[test]
    fn resume_no_saved_state_noop() {
        let tmp = TempDir::new().unwrap();
        let (mut c, _) = make(SpyPlayer::new(), FakeDownloads::new(), &tmp);
        c.try_resume_playback();
        assert!(c.player.calls().is_empty());
    }

    // === save_state ========================================================

    #[test]
    fn save_state_with_current_persists_resume_point() {
        let tmp = TempDir::new().unwrap();
        let player = SpyPlayer::new().with_position_volume(42.0, 73);
        let (mut c, _) = make(player, FakeDownloads::new(), &tmp);
        c.enqueue(yt_track("cur"));
        let _ = c.queue.start_or_next(); // "cur" becomes current

        let errs = c.save_state();

        assert!(errs.is_empty(), "errors: {errs:?}");
        let saved = c.persistence.load_playback_state().unwrap();
        assert_eq!(saved.video_id, "cur");
        assert_eq!(saved.position_secs, 42.0);
        assert_eq!(saved.volume, 73);
    }

    #[test]
    fn save_state_no_current_still_persists_volume() {
        let tmp = TempDir::new().unwrap();
        let player = SpyPlayer::new().with_position_volume(0.0, 55);
        let (c, _) = make(player, FakeDownloads::new(), &tmp);

        c.save_state();

        let saved = c.persistence.load_playback_state().unwrap();
        assert!(saved.video_id.is_empty());
        assert_eq!(saved.volume, 55);
    }

    #[test]
    fn set_volume_updates_engine_clamped_without_persisting() {
        let tmp = TempDir::new().unwrap();
        let player = SpyPlayer::new();
        let (c, _) = make(player, FakeDownloads::new(), &tmp);

        // Live engine update only — clamps, but does NOT touch disk (the
        // per-drag-tick path must never fsync under the lock).
        c.set_volume(150); // clamps to 100

        assert!(matches!(
            c.player.calls.borrow().last(),
            Some(PlayerCall::SetVolume(100))
        ));
        assert_eq!(c.persistence.load_volume(), None);
    }

    #[test]
    fn persist_volume_writes_immediately_and_clamps() {
        let tmp = TempDir::new().unwrap();
        let (c, _) = make(SpyPlayer::new(), FakeDownloads::new(), &tmp);

        // No save_state() call — the volume must be persisted by persist_volume
        // alone (the close-to-tray + kill/reboot regression being fixed).
        c.persist_volume(150).unwrap(); // clamps to 100
        assert_eq!(c.persistence.load_volume(), Some(100));

        c.persist_volume(40).unwrap();
        assert_eq!(c.persistence.load_volume(), Some(40));
    }

    #[test]
    fn save_state_persists_queue_and_history() {
        let tmp = TempDir::new().unwrap();
        let (mut c, _) = make(SpyPlayer::new(), FakeDownloads::new(), &tmp);
        c.queue.add_to_history(yt_track("old"));
        c.enqueue(yt_track("q1"));
        c.enqueue(yt_track("q2"));

        c.save_state();

        let pq = c.persistence.load_queue().unwrap();
        assert_eq!(pq.tracks.len(), 2);
        assert_eq!(pq.tracks[0].video_id, "q1");
        let hist = c.persistence.load_history().unwrap();
        assert_eq!(hist.len(), 1);
        assert_eq!(hist[0].video_id, "old");
    }

    #[test]
    fn abort_downloads_calls_through() {
        let tmp = TempDir::new().unwrap();
        let (c, _) = make(SpyPlayer::new(), FakeDownloads::new(), &tmp);
        c.abort_downloads();
        assert!(c.downloads.calls().contains(&DownloadCall::AbortAll));
    }

    // === load_queue_from_disk ==============================================

    #[test]
    fn load_queue_restores_saved_tracks() {
        let tmp = TempDir::new().unwrap();
        let (mut c, _) = make(SpyPlayer::new(), FakeDownloads::new(), &tmp);
        // Seed disk with a saved queue via a separate controller's save.
        c.enqueue(yt_track("a"));
        c.enqueue(yt_track("b"));
        c.save_state();

        let (mut c2, _) = make(SpyPlayer::new(), FakeDownloads::new(), &tmp);
        let n = c2.load_queue_from_disk();

        assert_eq!(n, 2);
        assert_eq!(c2.queue_list().len(), 2);
        assert_eq!(c2.queue_list()[0].video_id, "a");
    }

    #[test]
    fn load_queue_filters_disallowed_urls() {
        let tmp = TempDir::new().unwrap();
        let (c0, _) = make(SpyPlayer::new(), FakeDownloads::new(), &tmp);
        // Persist a queue containing one good and one disallowed URL directly.
        let pq = PersistedQueue {
            tracks: vec![
                yt_track("good"),
                track("evil", "https://evil.example.com/x"),
            ],
            current_track: None,
        };
        c0.persistence.save_queue(&pq).unwrap();

        let (mut c, _) = make(SpyPlayer::new(), FakeDownloads::new(), &tmp);
        let n = c.load_queue_from_disk();

        assert_eq!(n, 1);
        assert_eq!(c.queue_list().len(), 1);
        assert_eq!(c.queue_list()[0].video_id, "good");
    }

    #[test]
    fn load_queue_no_saved_file_is_zero() {
        let tmp = TempDir::new().unwrap();
        let (mut c, _) = make(SpyPlayer::new(), FakeDownloads::new(), &tmp);
        assert_eq!(c.load_queue_from_disk(), 0);
    }

    #[test]
    fn load_queue_prefetches_startup_batch() {
        let tmp = TempDir::new().unwrap();
        let (mut c0, _) = make(SpyPlayer::new(), FakeDownloads::new(), &tmp);
        c0.enqueue(yt_track("a"));
        c0.enqueue(yt_track("b"));
        c0.save_state();

        let (mut c, _) = make(SpyPlayer::new(), FakeDownloads::new(), &tmp);
        c.load_queue_from_disk();

        // No current track after a plain restore -> prefetch goes through
        // ensure_next_tracks_ready with the head of the queue.
        let ensured = c.downloads.calls().into_iter().any(|call| {
            matches!(call, DownloadCall::EnsureNext(ids) if ids.contains(&"a".to_string()))
        });
        assert!(ensured, "expected startup prefetch of queue head");
    }

    // === on_track_ended ====================================================

    #[test]
    fn track_ended_nonempty_advances() {
        let tmp = TempDir::new().unwrap();
        let file = tmp.path().join("n.opus");
        fs::write(&file, b"x").unwrap();
        let dl = FakeDownloads::new().with_cached("n", file.to_str().unwrap());
        let (mut c, _) = make(SpyPlayer::new(), dl, &tmp);
        c.enqueue(yt_track("n"));

        c.on_track_ended();
        assert_eq!(c.player.plays().len(), 1);
    }

    #[test]
    fn track_ended_empty_stops() {
        let tmp = TempDir::new().unwrap();
        let (mut c, _) = make(SpyPlayer::new(), FakeDownloads::new(), &tmp);
        c.on_track_ended();
        assert!(c.player.calls().contains(&PlayerCall::Stop));
        assert!(c.player.plays().is_empty());
    }

    // === poll_downloads wiring =============================================

    #[test]
    fn poll_downloads_routes_completion() {
        let tmp = TempDir::new().unwrap();
        let dl = FakeDownloads::new();
        dl.queue_completion(("a".to_string(), Ok("/tmp/a.opus".to_string())));
        let (mut c, _) = make(SpyPlayer::new(), dl, &tmp);
        c.pending_play_track = Some(yt_track("a"));

        c.poll_downloads();
        assert_eq!(c.player.plays().len(), 1);
    }

    // === integration: real engine + real DownloadManager ===================
    //
    // These exercise the production trait impls (`EngineController` as `Player`,
    // `DownloadManager` as `Downloads`) through the cache-hit path, with no
    // doubles. The decision logic is covered exhaustively above with spies;
    // these prove the *wiring* holds against the real types.
    mod integration {
        use super::*;
        use crusty_core::{AudioEngine, AudioEvent, DownloadManager};
        use std::time::{Duration, Instant};

        /// Build a real `PlaybackController` over a real engine + a real
        /// `DownloadManager` whose cache points `video_id -> path`.
        fn real_controller(
            engine: &AudioEngine,
            tmp: &TempDir,
            video_id: &str,
            path: &str,
        ) -> PlaybackController<EngineController, DownloadManager, RecordingSink> {
            let mut cache = HashMap::new();
            cache.insert(video_id.to_string(), path.to_string());
            PlaybackController::new(
                Queue::new(),
                DownloadManager::with_cache(cache),
                engine.controller(),
                PersistenceService::from_dir(tmp.path().to_path_buf()),
                RecordingSink::new(),
                None,
            )
        }

        /// Write a minimal valid 16-bit PCM mono WAV (one cycle of a sine) so a
        /// real decoder accepts it. Avoids pulling in an audio-encoding dep.
        fn write_tiny_wav(path: &std::path::Path) {
            const SAMPLE_RATE: u32 = 8_000;
            const N: u32 = 800; // 0.1s of audio
            let mut samples = Vec::with_capacity(N as usize);
            for i in 0..N {
                let t = i as f32 / SAMPLE_RATE as f32;
                let v = (t * 440.0 * std::f32::consts::TAU).sin();
                samples.push((v * 16_000.0) as i16);
            }
            let data_len = (samples.len() * 2) as u32;
            let mut buf = Vec::new();
            buf.extend_from_slice(b"RIFF");
            buf.extend_from_slice(&(36 + data_len).to_le_bytes());
            buf.extend_from_slice(b"WAVE");
            buf.extend_from_slice(b"fmt ");
            buf.extend_from_slice(&16u32.to_le_bytes()); // fmt chunk size
            buf.extend_from_slice(&1u16.to_le_bytes()); // PCM
            buf.extend_from_slice(&1u16.to_le_bytes()); // mono
            buf.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
            buf.extend_from_slice(&(SAMPLE_RATE * 2).to_le_bytes()); // byte rate
            buf.extend_from_slice(&2u16.to_le_bytes()); // block align
            buf.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
            buf.extend_from_slice(b"data");
            buf.extend_from_slice(&data_len.to_le_bytes());
            for s in samples {
                buf.extend_from_slice(&s.to_le_bytes());
            }
            fs::write(path, buf).unwrap();
        }

        /// CI-safe: the cache-hit path drives the real `EngineController` without
        /// panicking and clears pending/downloading state. Headless (no audio
        /// device) the engine stays `Stopped`, but it must NOT emit `LoadError`
        /// for a real, decodable file — that would mean the path never reached a
        /// healthy decode. Asserts the orchestrator↔engine↔download-manager wiring
        /// independent of whether a device is present.
        #[test]
        fn cache_hit_drives_real_engine_without_load_error() {
            let tmp = TempDir::new().unwrap();
            let file = tmp.path().join("vid.wav");
            write_tiny_wav(&file);

            let engine = AudioEngine::new();
            let mut events = engine.subscribe_events();
            let mut c = real_controller(&engine, &tmp, "vid", file.to_str().unwrap());

            c.play_track_from_cache_or_download(&yt_track("vid"));

            // Cache hit: no download spawned, nothing left pending.
            assert!(c.pending_play_track.is_none());
            assert!(c.currently_downloading.is_none());

            // Give the engine thread a moment, then assert no LoadError for our
            // decodable file. `DeviceUnavailable` (headless CI) is expected and
            // fine. Drain non-blockingly.
            std::thread::sleep(Duration::from_millis(150));
            while let Ok(ev) = events.try_recv() {
                if let AudioEvent::LoadError(msg) = ev {
                    panic!("real engine reported LoadError for a valid file: {msg}");
                }
            }
        }

        /// Requires a real audio output device — ignored in headless CI. Proves
        /// the cache-hit play is observable end-to-end via the engine snapshot:
        /// the engine reaches `Playing` with the track's title.
        #[test]
        #[cfg_attr(not(feature = "audio-device-tests"), ignore)]
        fn cache_hit_reaches_playing_via_snapshot() {
            let tmp = TempDir::new().unwrap();
            let file = tmp.path().join("vid.wav");
            write_tiny_wav(&file);

            let engine = AudioEngine::new();
            let mut c = real_controller(&engine, &tmp, "vid", file.to_str().unwrap());
            let ctrl = engine.controller();

            c.play_track_from_cache_or_download(&yt_track("vid"));

            // Poll the snapshot until the engine reports Playing (or time out).
            let deadline = Instant::now() + Duration::from_secs(2);
            loop {
                let snap = ctrl.snapshot();
                if snap.state == PlayerState::Playing {
                    assert_eq!(snap.title, "Title vid");
                    return;
                }
                if Instant::now() >= deadline {
                    panic!("engine never reached Playing; last state = {:?}", snap.state);
                }
                std::thread::sleep(Duration::from_millis(25));
            }
        }

        /// Regression for the "no reactor running" panic: `load_queue_from_disk`
        /// prefetches via the REAL `DownloadManager::spawn_download`, which calls
        /// `tokio::spawn` and panics if invoked outside a Tokio runtime. This is a
        /// `#[tokio::test]` (provides a reactor); under a plain `#[test]` it would
        /// panic — which is exactly the startup bug we hit and fixed in `lib.rs`
        /// by running the restore inside `tauri::async_runtime::spawn`.
        #[tokio::test]
        async fn load_queue_from_disk_prefetch_does_not_panic_without_reactor() {
            let tmp = TempDir::new().unwrap();
            let engine = AudioEngine::new();

            // Seed a saved queue on disk (real PersistenceService).
            let persistence = PersistenceService::from_dir(tmp.path().to_path_buf());
            persistence
                .save_queue(&PersistedQueue {
                    tracks: vec![yt_track("a"), yt_track("b")],
                    current_track: None,
                })
                .unwrap();

            // Real DownloadManager (empty cache) -> prefetch will spawn_download.
            let mut c = PlaybackController::new(
                Queue::new(),
                DownloadManager::with_cache(HashMap::new()),
                engine.controller(),
                persistence,
                RecordingSink::new(),
                None,
            );

            let restored = c.load_queue_from_disk();
            assert_eq!(restored, 2); // reached here = no reactor panic
        }
    }
}
