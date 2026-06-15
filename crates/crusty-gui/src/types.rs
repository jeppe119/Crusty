//! Wire types mirroring the Rust DTOs in `src-tauri/src/dto.rs` and the
//! `crusty-yt` / `crusty-core` models. Keep in sync with the backend.
//!
//! These deserialize the IPC payloads the backend emits/returns. Field names
//! match the backend's serde output exactly (snake_case — the backend DTOs use
//! the default rename, NOT camelCase).

use serde::{Deserialize, Serialize};

/// Engine playback state. Lowercase string on the wire (`dto::player_state_str`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum PlayerState {
    #[default]
    Stopped,
    Playing,
    Paused,
    Loading,
}

/// The engine's playback snapshot (mirrors `dto::SnapshotDto`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub state: PlayerState,
    pub position_secs: f64,
    pub duration_secs: f64,
    /// 0..=100.
    pub volume: u32,
    pub title: String,
    pub artist: String,
}

impl Default for Snapshot {
    fn default() -> Self {
        Self {
            state: PlayerState::Stopped,
            position_secs: 0.0,
            duration_secs: 0.0,
            volume: 100,
            title: String::new(),
            artist: String::new(),
        }
    }
}

impl Snapshot {
    #[must_use]
    pub fn is_playing(&self) -> bool {
        self.state == PlayerState::Playing
    }
    #[must_use]
    pub fn is_paused(&self) -> bool {
        self.state == PlayerState::Paused
    }
}

/// A discrete audio event (mirrors `dto::AudioEventDto`, internally tagged
/// `kind` with kebab-case variants).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum AudioEvent {
    TrackEnded,
    LoadError { message: String },
    DeviceUnavailable,
}

/// Background-origin playback status from the orchestrator. Emitted on the
/// `"playback-status"` event as a `[kind, message]` tuple.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlaybackStatus(pub String, pub String);

// -- YouTube / queue / auth wire types (mirror crusty-yt + crusty-core) --

/// Search result metadata (`crusty_yt::VideoInfo`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VideoInfo {
    pub id: String,
    pub title: String,
    /// Seconds.
    pub duration: u64,
    pub uploader: String,
    pub thumbnail: Option<String>,
    pub url: String,
}

/// A queue track (`crusty_core::Track`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub video_id: String,
    pub title: String,
    /// Seconds.
    pub duration: u64,
    pub uploader: String,
    pub url: String,
    pub local_file: Option<String>,
}

impl Track {
    /// Build the `VideoInfo` shape the enqueue commands expect from a track.
    #[must_use]
    pub fn to_video(&self) -> VideoInfo {
        VideoInfo {
            id: self.video_id.clone(),
            title: self.title.clone(),
            duration: self.duration,
            uploader: self.uploader.clone(),
            thumbnail: None,
            url: self.url.clone(),
        }
    }
}

/// The queue as returned by `get_queue` (`commands::queue::QueueDto`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct QueueDto {
    pub tracks: Vec<Track>,
    pub current: Option<Track>,
}

/// A detected browser account (`crusty_yt::BrowserAccount`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BrowserAccount {
    pub browser: String,
    pub profile: String,
    pub email: Option<String>,
    pub display_name: String,
}

/// A playlist entry inside a feed section (`crusty_yt::FeedPlaylist`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FeedPlaylist {
    pub id: String,
    pub title: String,
    pub url: String,
    pub playlist_type: String,
    pub track_count_estimate: usize,
    pub thumbnail_url: Option<String>,
    pub description: Option<String>,
}

/// A labelled group of feed playlists (`crusty_yt::FeedSection`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FeedSection {
    pub title: String,
    pub kind: String,
    pub items: Vec<FeedPlaylist>,
}

/// A personal "My Mix" auto-playlist (mirrors `dto::MixPlaylistDto`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MixPlaylist {
    pub title: String,
    pub track_count: usize,
    pub url: String,
}

/// User preferences (mirrors `commands::prefs::Prefs`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Prefs {
    pub decorations: bool,
    pub theme: String,
    #[serde(default = "default_logo")]
    pub logo: String,
}

fn default_logo() -> String {
    "mascot".to_string()
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            decorations: true,
            theme: "matugen".to_string(),
            logo: default_logo(),
        }
    }
}

/// The cached library feed (mirrors `commands::feed_cache::CachedFeed`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CachedFeed {
    /// UNIX seconds when the feed was last fetched.
    pub fetched_at: u64,
    pub sections: Vec<FeedSection>,
    pub mixes: Vec<MixPlaylist>,
}

/// A track inside an opened feed playlist (`crusty_yt::FeedTrack`), shown in the
/// library playlist detail view.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FeedTrack {
    pub video_id: String,
    pub title: String,
    pub uploader: String,
    /// Seconds.
    pub duration: u64,
    pub url: String,
}

impl FeedTrack {
    /// Build the `VideoInfo` shape the enqueue commands expect.
    #[must_use]
    pub fn to_video(&self) -> VideoInfo {
        VideoInfo {
            id: self.video_id.clone(),
            title: self.title.clone(),
            duration: self.duration,
            uploader: self.uploader.clone(),
            thumbnail: None,
            url: self.url.clone(),
        }
    }
}
