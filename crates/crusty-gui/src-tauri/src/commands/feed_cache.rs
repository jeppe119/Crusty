//! Library-feed disk cache.
//!
//! The authenticated library feed (saved playlists + My Mix) is relatively
//! expensive to fetch (several `yt-dlp` calls). We cache the last successful
//! result to `~/.config/<app>/feed_cache.json` so the library renders instantly
//! on launch and survives reboots; a background refresh then updates it.
//!
//! The cache stores the same DTO shapes the `get_feed`/`get_my_mix` commands
//! return, plus a `fetched_at` UNIX timestamp the UI shows as "last updated".

use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::dto::MixPlaylistDto;
use crusty_yt::FeedSection;

/// Cache filename within the config dir.
const CACHE_FILE: &str = "feed_cache.json";
/// Reject a pathologically large cache file rather than load it.
const MAX_CACHE_BYTES: u64 = 4 * 1024 * 1024;

/// The cached library feed plus the time it was fetched.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CachedFeed {
    /// UNIX seconds when this feed was fetched.
    pub fetched_at: u64,
    pub sections: Vec<FeedSection>,
    pub mixes: Vec<MixPlaylistDto>,
}

/// Current UNIX time in seconds (0 if the clock is before the epoch).
fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Load the cached library feed, if present and well-formed. Returns `None` on
/// any error (missing file, too large, parse failure) — the caller then shows an
/// empty library until the live fetch completes.
#[tauri::command]
pub fn load_feed_cache() -> Option<CachedFeed> {
    let path = crusty_core::PersistenceService::new().ok()?.config_dir().join(CACHE_FILE);
    let meta = std::fs::metadata(&path).ok()?;
    if meta.len() > MAX_CACHE_BYTES {
        return None;
    }
    let contents = std::fs::read_to_string(&path).ok()?;
    serde_json::from_str::<CachedFeed>(&contents).ok()
}

/// Persist the library feed to the cache with the current timestamp. Best-effort:
/// errors are returned for logging but never block the UI.
#[tauri::command]
pub fn save_feed_cache(
    sections: Vec<FeedSection>,
    mixes: Vec<MixPlaylistDto>,
) -> Result<u64, String> {
    let fetched_at = now_secs();
    let cache = CachedFeed {
        fetched_at,
        sections,
        mixes,
    };
    let path = crusty_core::PersistenceService::new()
        .map_err(|e| e.to_string())?
        .config_dir()
        .join(CACHE_FILE);
    let json = serde_json::to_string(&cache).map_err(|e| e.to_string())?;
    crusty_core::persistence::write_atomic(&path, json.as_bytes()).map_err(|e| e.to_string())?;
    Ok(fetched_at)
}
