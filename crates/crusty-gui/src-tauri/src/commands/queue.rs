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
use crusty_core::config::is_allowed_youtube_url;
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
/// `local_file` starts `None` (filled in once downloaded). Rejects URLs the
/// player could never fetch (the same allow-list the play path enforces), so an
/// unplayable item is refused at enqueue time instead of failing at play time.
fn video_to_track(v: VideoInfo) -> Result<Track, String> {
    if !is_allowed_youtube_url(&v.url) {
        return Err(format!("Not a YouTube URL: {}", v.url));
    }
    Ok(Track::new(v.id, v.title, v.duration, v.uploader, v.url))
}

/// Add a search result to the end of the queue. Returns `true` if it was added,
/// `false` if it was a duplicate (already queued / currently playing).
#[tauri::command]
pub fn enqueue(state: tauri::State<'_, AppState>, video: VideoInfo) -> Result<bool, String> {
    let track = video_to_track(video)?;
    Ok(state.with_playback(|pb| pb.enqueue(track)))
}

/// Add many search results to the queue, preserving order and skipping
/// duplicates. Returns the number of tracks actually added.
#[tauri::command]
pub fn enqueue_many(
    state: tauri::State<'_, AppState>,
    videos: Vec<VideoInfo>,
) -> Result<usize, String> {
    let tracks = videos
        .into_iter()
        .map(video_to_track)
        .collect::<Result<Vec<_>, _>>()?;
    Ok(state.with_playback(|pb| pb.enqueue_tracks(tracks)))
}

/// Remove the upcoming queue track at `index`. Returns `true` if a track was
/// removed, `false` if the index was out of bounds.
#[tauri::command]
pub fn remove_from_queue(state: tauri::State<'_, AppState>, index: usize) -> bool {
    state.with_playback(|pb| pb.remove_from_queue(index))
}

/// Remove every upcoming track (keeps the current track + history).
#[tauri::command]
pub fn clear_queue(state: tauri::State<'_, AppState>) {
    state.with_playback(|pb| pb.clear_queue());
}

/// Return the played-track history, newest first.
#[tauri::command]
pub fn get_history(state: tauri::State<'_, AppState>) -> Vec<Track> {
    state.with_playback(|pb| pb.history())
}

/// Clear the played-track history.
#[tauri::command]
pub fn clear_history(state: tauri::State<'_, AppState>) {
    state.with_playback(|pb| pb.clear_history());
}

/// Remove a single history entry by its newest-first index. Returns `true` if a
/// track was removed, `false` if the index was out of bounds.
#[tauri::command]
pub fn remove_from_history(state: tauri::State<'_, AppState>, index: usize) -> bool {
    state.with_playback(|pb| pb.remove_from_history(index))
}

/// Re-play a track from history by its newest-first index. Returns `false` if
/// the index is out of range.
#[tauri::command]
pub async fn play_from_history(
    state: tauri::State<'_, AppState>,
    index: usize,
) -> Result<bool, String> {
    Ok(state.with_playback(|pb| pb.play_from_history(index)))
}

/// Whether music-only mode (skip tracks > the duration threshold) is on.
#[tauri::command]
pub fn get_music_only(state: tauri::State<'_, AppState>) -> bool {
    state.with_playback(|pb| pb.music_only())
}

/// Toggle music-only mode. Affects subsequent enqueues only.
#[tauri::command]
pub fn set_music_only(state: tauri::State<'_, AppState>, on: bool) {
    state.with_playback(|pb| pb.set_music_only(on));
}

/// Play a search result immediately, clearing the upcoming queue ("play now").
#[tauri::command]
pub async fn play_now(state: tauri::State<'_, AppState>, video: VideoInfo) -> Result<(), String> {
    let track = video_to_track(video)?;
    state.with_playback(|pb| pb.play_now(track));
    Ok(())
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
pub async fn play_track_at(state: tauri::State<'_, AppState>, index: usize) -> Result<(), String> {
    state.with_playback(|pb| pb.play_track_at_index(index))
}
