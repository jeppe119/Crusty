//! Re-export of the shared YouTube Music feed service from `crusty-yt`.
//!
//! The implementation now lives in `crusty_yt::feed`. This shim keeps the
//! existing `crate::services::feed::*` import paths working in the TUI.
//!
//! The `CacheStore<Vec<FeedSection>>` integration tests stay here because
//! `CacheStore` is TUI-local caching infrastructure, not YouTube logic.

pub(crate) use crusty_yt::feed::*;

// ---------------------------------------------------------------------------
// CacheStore integration tests (TUI-local; FeedSection persistence via CacheStore)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use crusty_yt::{FeedPlaylist, FeedSection, PlaylistType};

    /// Build a minimal FeedSection for testing cache round-trips.
    fn make_section(title: &str, kind: PlaylistType, n_items: usize) -> FeedSection {
        FeedSection {
            title: title.to_string(),
            kind,
            items: (0..n_items)
                .map(|i| FeedPlaylist {
                    id: format!("{title}-{i}"),
                    title: format!("Item {i}"),
                    url: format!("https://music.youtube.com/playlist?list={title}-{i}"),
                    playlist_type: kind,
                    track_count_estimate: 5,
                    thumbnail_url: None,
                    description: None,
                })
                .collect(),
        }
    }

    #[test]
    fn feed_cache_round_trip() {
        use crate::services::cache_store::CacheStore;
        use std::time::Duration;
        use tempfile::TempDir;

        let tmp = TempDir::new().unwrap();
        let store: CacheStore<Vec<FeedSection>> = CacheStore::new(
            tmp.path().join("feed_cache.json"),
            Duration::from_secs(3600),
            2, // current schema version
        );

        let sections = vec![
            make_section("Saved Mixes", PlaylistType::Mix, 2),
            make_section("My Playlists", PlaylistType::LibrarySaved, 1),
        ];

        store.save(&sections).unwrap();
        let loaded = store.load().unwrap().unwrap();

        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded[0].title, "Saved Mixes");
        assert_eq!(loaded[0].items.len(), 2);
        assert_eq!(loaded[1].title, "My Playlists");
    }

    #[test]
    fn feed_cache_expires_after_ttl() {
        use crate::services::cache_store::CacheStore;
        use std::time::Duration;
        use tempfile::TempDir;

        let tmp = TempDir::new().unwrap();
        // TTL of 0 — always expired
        let store: CacheStore<Vec<FeedSection>> = CacheStore::new(
            tmp.path().join("feed_cache.json"),
            Duration::from_secs(0),
            1,
        );

        store
            .save(&vec![make_section("My Mixes", PlaylistType::Mix, 1)])
            .unwrap();

        // Should be a miss immediately
        assert!(store.load().unwrap().is_none());
    }

    #[test]
    fn feed_cache_schema_version_mismatch_is_miss() {
        use crate::services::cache_store::CacheStore;
        use std::time::Duration;
        use tempfile::TempDir;

        let tmp = TempDir::new().unwrap();

        // Save with current schema version
        let store_v2: CacheStore<Vec<FeedSection>> = CacheStore::new(
            tmp.path().join("feed_cache.json"),
            Duration::from_secs(3600),
            2,
        );
        store_v2
            .save(&vec![make_section("Saved Mixes", PlaylistType::Mix, 1)])
            .unwrap();

        // Load with a future schema version — should be a miss
        let store_v3: CacheStore<Vec<FeedSection>> = CacheStore::new(
            tmp.path().join("feed_cache.json"),
            Duration::from_secs(3600),
            3,
        );
        assert!(store_v3.load().unwrap().is_none());
    }
}
