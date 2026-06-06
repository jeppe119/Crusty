//! YouTube data models shared between the TUI and GUI front-ends.
//!
//! These are pure serde/data types describing YouTube Music content (feed
//! playlists, sections, tracks, mixes). Runtime/view state (selection indices,
//! focus, loading flags) stays in the consuming front-end, not here.

/// A YouTube "My Mix" auto-generated playlist.
#[derive(Debug, Clone)]
pub struct MixPlaylist {
    pub title: String,
    pub track_count: usize,
    pub url: String,
}

// ---------------------------------------------------------------------------
// Feed browser types
// ---------------------------------------------------------------------------

/// The category of a YouTube Music playlist entry in the feed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum PlaylistType {
    /// Auto-generated "My Mix" playlists (`RDCLAK*`, `RDAMPL*`).
    Mix,
    /// Algorithmically recommended playlists (`OLAK5uy_*`).
    Recommended,
    /// "Listen Again" re-recommendation entries.
    ListenAgain,
    /// User-saved or imported playlists (`PL*`, `VL*`).
    LibrarySaved,
    /// The "Liked Music" auto-playlist (`LM`).
    LibraryLiked,
    /// Unrecognised playlist type.
    Unknown,
}

impl std::fmt::Display for PlaylistType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let label = match self {
            PlaylistType::Mix => "Mix",
            PlaylistType::Recommended => "Recommended",
            PlaylistType::ListenAgain => "Listen Again",
            PlaylistType::LibrarySaved => "Library",
            PlaylistType::LibraryLiked => "Liked",
            PlaylistType::Unknown => "Playlist",
        };
        write!(f, "{label}")
    }
}

/// A single playlist entry in the YouTube Music feed.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct FeedPlaylist {
    /// Playlist ID (e.g. `RDCLAK5uy_…`, `OLAK5uy_…`, `PL…`, `LM`).
    pub id: String,
    pub title: String,
    /// Canonical `music.youtube.com/playlist?list=…` URL.
    pub url: String,
    pub playlist_type: PlaylistType,
    /// Approximate track count; `0` if unknown.
    pub track_count_estimate: usize,
    pub thumbnail_url: Option<String>,
    /// Subtitle, channel name, or description from yt-dlp.
    pub description: Option<String>,
}

/// A labelled group of [`FeedPlaylist`] entries (e.g. "My Mixes").
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct FeedSection {
    /// Human-readable section title shown in the feed browser.
    pub title: String,
    /// The dominant playlist type for this section.
    pub kind: PlaylistType,
    pub items: Vec<FeedPlaylist>,
}

impl FeedSection {
    /// Bump this when `FeedSection` or `FeedPlaylist` gains/loses a field in a
    /// serde-incompatible way. The `CacheStore` uses it to silently discard
    /// stale cache files rather than failing to deserialize.
    /// Bumped to 2: feed/playlists replaces channel/playlists — section titles
    /// and structure changed (added "Saved Mixes", renamed "My Playlists").
    pub const CACHE_SCHEMA_VERSION: u32 = 2;
}

/// A single track inside an expanded feed playlist.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct FeedTrack {
    pub video_id: String,
    pub title: String,
    pub uploader: String,
    pub duration: u64,
    pub url: String,
}
