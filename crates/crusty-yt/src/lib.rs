//! `crusty-yt` — framework-agnostic YouTube layer for the Crusty music player.
//!
//! Houses the YouTube data-extraction logic consumed by both the terminal UI
//! (`crusty-tui`) and the desktop GUI (`crusty-gui`):
//!
//! - search + video metadata extraction (yt-dlp subprocess)
//! - browser-cookie based authentication (account detection / selection)
//! - YouTube Music feed scraping (Liked Music, library playlists)
//! - playlist + "My Mix" track fetching
//! - the serde data models tied to the above
//!
//! This crate depends on `crusty-core` (for [`crusty_core::Track`] and config
//! helpers) but must never depend on `ratatui`/`crossterm` (TUI) or `tauri`
//! (GUI). All UI/view state stays in the consuming front-ends.
//!
//! Modules are populated incrementally per `CRUSTY_GUI_IMPLEMENTATION_PLAN.md`
//! (Phase 3.0).

pub mod browser_auth;
pub mod extractor;
pub mod feed;
pub mod model;
pub mod playlist;

pub use browser_auth::{BrowserAccount, BrowserAuth};
pub use extractor::{is_valid_video_id, VideoInfo, YouTubeExtractor};
pub use feed::FeedError;
pub use model::{FeedPlaylist, FeedSection, FeedTrack, MixPlaylist, PlaylistType};
pub use playlist::{fetch_my_mix, fetch_playlist_tracks};

// Convenience re-export so consumers can name `crusty_yt::Track`.
pub use crusty_core::Track;
