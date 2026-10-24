//! YouTube commands invoked from the frontend: search, the authenticated feed,
//! and playlist expansion.
//!
//! `yt-dlp` is a blocking subprocess. [`YouTubeExtractor::search`] already wraps
//! its work in `spawn_blocking` internally, so the search command simply awaits
//! it. The feed/playlist functions in `crusty-yt` are synchronous, so those
//! commands wrap them in [`tauri::async_runtime::spawn_blocking`] to keep the
//! async runtime responsive.
//!
//! Feed/playlist fetches need the selected account's cookies; those are read
//! from the [`PlaybackController`](crate::playback::PlaybackController) (set via
//! the auth commands) so there is a single source of truth.

use crate::dto::MixPlaylistDto;
use crate::state::AppState;
use crusty_core::Track;
use crusty_yt::{
    feed, fetch_my_mix, fetch_playlist_tracks, FeedSection, FeedTrack, VideoInfo, YouTubeExtractor,
};

/// Maximum number of search results to request from yt-dlp.
const SEARCH_MAX_RESULTS: usize = 20;

/// Search YouTube for `query`, returning lightweight metadata (no stream URLs
/// are resolved here — that happens lazily at play time).
#[tauri::command]
pub async fn search(query: String) -> Result<Vec<VideoInfo>, String> {
    YouTubeExtractor::new()
        .search(&query, SEARCH_MAX_RESULTS)
        .await
}

/// Fetch the authenticated library feed (Liked Music + saved playlists/mixes).
///
/// Requires a selected account; returns an error string if none is configured
/// or cookies have expired.
#[tauri::command]
pub async fn get_feed(state: tauri::State<'_, AppState>) -> Result<Vec<FeedSection>, String> {
    let cookies = state.with_playback(|pb| pb.cookie_config());
    run_blocking(move || feed::fetch_all_parallel(cookies).map_err(|e| e.user_message())).await
}

/// Expand a feed playlist into its tracks.
#[tauri::command]
pub async fn get_playlist_tracks(
    state: tauri::State<'_, AppState>,
    url: String,
) -> Result<Vec<FeedTrack>, String> {
    let cookies = state.with_playback(|pb| pb.cookie_config());
    run_blocking(move || {
        feed::fetch_tracks_for_playlist(cookies, &url).map_err(|e| e.user_message())
    })
    .await
}

/// Expand a generic playlist URL into queue [`Track`]s (used for the "play
/// whole playlist" action).
#[tauri::command]
pub async fn get_playlist_as_tracks(
    state: tauri::State<'_, AppState>,
    url: String,
) -> Result<Vec<Track>, String> {
    let cookies = state.with_playback(|pb| pb.cookie_config());
    run_blocking(move || fetch_playlist_tracks(&url, cookies)).await
}

/// Fetch the user's personal "My Mix" playlists (YouTube Music auto-mixes).
/// Requires a selected account.
#[tauri::command]
pub async fn get_my_mix(state: tauri::State<'_, AppState>) -> Result<Vec<MixPlaylistDto>, String> {
    let cookies = state.with_playback(|pb| pb.cookie_config());
    let mixes = run_blocking(move || fetch_my_mix(cookies)).await?;
    Ok(mixes.iter().map(MixPlaylistDto::from).collect())
}

/// Fetch a playlist URL and add its tracks to the queue (skipping duplicates).
/// Returns the number of tracks actually added. The yt-dlp fetch runs on the
/// blocking pool OUTSIDE the controller lock; only the enqueue is held briefly.
#[tauri::command]
pub async fn enqueue_playlist_url(
    state: tauri::State<'_, AppState>,
    url: String,
) -> Result<usize, String> {
    let cookies = state.with_playback(|pb| pb.cookie_config());
    let tracks = run_blocking(move || fetch_playlist_tracks(&url, cookies)).await?;
    Ok(state.with_playback(|pb| pb.enqueue_tracks(tracks)))
}

/// Run a blocking closure on the runtime's blocking pool and flatten the join
/// error into the command's `Result<T, String>`. The raw `JoinError` (panic
/// payload text) is logged, not shown to the user.
async fn run_blocking<T, F>(f: F) -> Result<T, String>
where
    F: FnOnce() -> Result<T, String> + Send + 'static,
    T: Send + 'static,
{
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| {
        tracing::error!("background task failed: {e}");
        "Background task failed; see the log for details".to_string()
    })?
}
