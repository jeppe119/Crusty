//! Queue + playback-orchestration commands invoked from the frontend.
//!
//! These drive the [`PlaybackController`](crate::playback::PlaybackController)
//! held in [`AppState`]. Each call runs a short synchronous closure under the
//! controller's `std::sync::Mutex` via [`AppState::with_playback`] — the guard
//! is always dropped before the `async fn` yields, so nothing is held across an
//! `.await`.
//!
//! ## Why `async`
//!
//! Any command whose code path can reach `DownloadManager::spawn_download`
//! (every `play_*` here, since a cache miss spawns a download) is declared
//! `async`. The spawn itself is non-blocking, but declaring these `async` keeps
//! the IPC contract uniform and lets Tauri schedule them off the main thread.

use serde::Serialize;

use crate::state::AppState;
use crusty_core::Track;
use crusty_yt::VideoInfo;

/// The queue as shown in the UI: the upcoming tracks plus the current one.
#[derive(Debug, Clone, Serialize)]
pub struct QueueDto {
    /// Tracks waiting to play, in order.
    pub tracks: Vec<Track>,
    /// The track currently playing/selected, if any.
    pub current: Option<Track>,
}

/// Convert a search result into a queue [`Track`]. Mirrors the TUI's mapping;
/// `local_file` starts `None` (filled in once downloaded).
fn video_to_track(v: VideoInfo) -> Track {
    Track::new(v.id, v.title, v.duration, v.uploader, v.url)
}

/// Add a search result to the end of the queue.
#[tauri::command]
pub fn enqueue(state: tauri::State<'_, AppState>, video: VideoInfo) {
    let track = video_to_track(video);
    state.with_playback(|pb| pb.enqueue(track));
}

/// Add many search results to the queue, preserving order.
#[tauri::command]
pub fn enqueue_many(state: tauri::State<'_, AppState>, videos: Vec<VideoInfo>) {
    state.with_playback(|pb| {
        for v in videos {
            pb.enqueue(video_to_track(v));
        }
    });
}

/// Return the current queue + current track for rendering.
#[tauri::command]
pub fn get_queue(state: tauri::State<'_, AppState>) -> QueueDto {
    state.with_playback(|pb| QueueDto {
        tracks: pb.queue_list(),
        current: pb.current_track(),
    })
}

/// Start playback (smart play/pause): begin the queue if nothing is current,
/// reload a stopped track, otherwise toggle pause.
#[tauri::command]
pub async fn play_or_pause(state: tauri::State<'_, AppState>) -> Result<(), String> {
    state.with_playback(crate::state::RealController::toggle_pause_or_start)
}

/// Advance to the next track.
#[tauri::command]
pub async fn play_next(state: tauri::State<'_, AppState>) -> Result<(), String> {
    state.with_playback(crate::state::RealController::play_next)
}

/// Go back to the previous track.
#[tauri::command]
pub async fn play_previous(state: tauri::State<'_, AppState>) -> Result<(), String> {
    state.with_playback(crate::state::RealController::play_previous)
}

/// Play the queued track at `index`, making it current (drops everything up to
/// and including it).
#[tauri::command]
pub async fn play_track_at(
    state: tauri::State<'_, AppState>,
    index: usize,
) -> Result<(), String> {
    state.with_playback(|pb| pb.play_track_at_index(index))
}
