//! Feed store — the authenticated library feed + playlist expansion. Requires a
//! selected account; the backend reads cookies from the controller, so these
//! commands fail with a message when signed out. Mirrors `feed.svelte.ts`.

use leptos::prelude::*;
use leptos::task::spawn_local;

use super::{flash, QueueStore};
use crate::tauri;
use crate::types::{CachedFeed, FeedSection, FeedTrack, MixPlaylist, Track, VideoInfo};

/// Current UNIX time in seconds (browser clock).
fn now_secs() -> u64 {
    (js_sys::Date::now() / 1000.0) as u64
}

/// The playlist currently opened in the detail view (title + its tracks).
#[derive(Clone, PartialEq)]
pub struct OpenPlaylist {
    pub title: String,
    pub url: String,
    pub tracks: Vec<FeedTrack>,
}

#[derive(Clone, Copy)]
pub struct FeedStore {
    pub sections: RwSignal<Vec<FeedSection>>,
    /// Personal "My Mix" auto-playlists.
    pub mixes: RwSignal<Vec<MixPlaylist>>,
    pub loading: RwSignal<bool>,
    pub error: RwSignal<Option<String>>,
    /// Transient notice after adding a mix/playlist to the queue.
    pub notice: RwSignal<Option<String>>,

    /// The playlist opened in the detail view (None = showing the card grid).
    pub open: RwSignal<Option<OpenPlaylist>>,
    /// True while a playlist's tracks are being fetched for the detail view.
    pub opening: RwSignal<bool>,

    /// UNIX seconds the feed was last fetched (0 = never / not loaded from cache).
    pub fetched_at: RwSignal<u64>,
    /// True once the initial cache load has been attempted (so the card grid can
    /// distinguish "loading from cache" from "genuinely empty").
    pub cache_loaded: RwSignal<bool>,
}

impl FeedStore {
    pub fn new() -> Self {
        Self {
            sections: RwSignal::new(Vec::new()),
            mixes: RwSignal::new(Vec::new()),
            loading: RwSignal::new(false),
            error: RwSignal::new(None),
            notice: RwSignal::new(None),
            open: RwSignal::new(None),
            opening: RwSignal::new(false),
            fetched_at: RwSignal::new(0),
            cache_loaded: RwSignal::new(false),
        }
    }

    /// Load the disk-cached library feed (instant; survives reboots). Called once
    /// on mount before any live fetch so the grid renders immediately. Then, if a
    /// cache exists, kicks off a background refresh; if not, does nothing (the
    /// user can hit Refresh). Idempotent via `cache_loaded`.
    pub fn init(self) {
        if self.cache_loaded.get_untracked() {
            return;
        }
        self.cache_loaded.set(true);
        spawn_local(async move {
            if let Ok(Some(cache)) =
                tauri::invoke_no_args::<Option<CachedFeed>>("load_feed_cache").await
            {
                self.sections.set(cache.sections);
                self.mixes.set(cache.mixes);
                self.fetched_at.set(cache.fetched_at);
                // Refresh in the background so the cache stays warm without
                // blocking the instant render.
                self.load();
            }
        });
    }

    /// Persist the current sections + mixes to the disk cache, stamping the time.
    fn save_cache(self) {
        let sections = self.sections.get_untracked();
        let mixes = self.mixes.get_untracked();
        spawn_local(async move {
            if let Ok(ts) = tauri::invoke::<_, u64>(
                "save_feed_cache",
                &serde_json::json!({ "sections": sections, "mixes": mixes }),
            )
            .await
            {
                self.fetched_at.set(ts);
            }
        });
    }

    /// Open a playlist's detail view: fetch its tracks and show them. Title/url
    /// are shown immediately (with a loading state) so the transition is snappy.
    pub fn open_playlist(self, title: String, url: String) {
        self.opening.set(true);
        self.error.set(None);
        // Show the header immediately with an empty track list.
        self.open.set(Some(OpenPlaylist {
            title: title.clone(),
            url: url.clone(),
            tracks: Vec::new(),
        }));
        spawn_local(async move {
            match tauri::invoke::<_, Vec<FeedTrack>>(
                "get_playlist_tracks",
                &serde_json::json!({ "url": url }),
            )
            .await
            {
                Ok(tracks) => {
                    self.open.set(Some(OpenPlaylist { title, url, tracks }));
                }
                Err(e) => {
                    self.error.set(Some(e));
                    self.open.set(None);
                }
            }
            self.opening.set(false);
        });
    }

    /// Close the detail view and return to the card grid.
    pub fn close_playlist(self) {
        self.open.set(None);
    }

    /// Fetch the authenticated library feed + the personal My Mix playlists.
    /// The feed drives loading/error; mixes are best-effort.
    pub fn load(self) {
        self.loading.set(true);
        self.error.set(None);
        self.notice.set(None);
        spawn_local(async move {
            // Mixes are best-effort: any failure is swallowed (never blanks the
            // library, which is gated on `error`).
            match tauri::invoke_no_args::<Vec<MixPlaylist>>("get_my_mix").await {
                Ok(m) => self.mixes.set(m),
                Err(e) => {
                    leptos::logging::log!("get_my_mix failed: {e}");
                    self.mixes.set(Vec::new());
                }
            }
            let mut ok = false;
            match tauri::invoke_no_args::<Vec<FeedSection>>("get_feed").await {
                Ok(s) => {
                    self.sections.set(s);
                    ok = true;
                }
                Err(e) => self.error.set(Some(e)),
            }
            self.loading.set(false);
            // Persist a fresh successful fetch so it survives reboot. Stamp the
            // time locally too so the indicator updates even before the write
            // round-trips.
            if ok {
                self.fetched_at.set(now_secs());
                self.save_cache();
            }
        });
    }

    /// Resolve a playlist URL into queue tracks and add them all to the queue,
    /// then refresh `queue` so the Queue tab reflects the additions.
    pub fn add_playlist_to_queue(self, url: String, queue: QueueStore) {
        self.error.set(None);
        spawn_local(async move {
            let tracks = match tauri::invoke::<_, Vec<Track>>(
                "get_playlist_as_tracks",
                &serde_json::json!({ "url": url }),
            )
            .await
            {
                Ok(t) => t,
                Err(e) => return self.error.set(Some(e)),
            };
            let videos: Vec<VideoInfo> = tracks.iter().map(Track::to_video).collect();
            if videos.is_empty() {
                return flash(self.notice, "Playlist has no playable tracks".into());
            }
            let total = videos.len();
            match tauri::invoke::<_, usize>(
                "enqueue_many",
                &serde_json::json!({ "videos": videos }),
            )
            .await
            {
                Ok(added) => flash(
                    self.notice,
                    format!("Added {added} of {total} tracks to the queue"),
                ),
                Err(e) => self.error.set(Some(e)),
            }
            queue.refresh();
        });
    }
}

impl Default for FeedStore {
    fn default() -> Self {
        Self::new()
    }
}
