//! Queue + search + history store. Wraps the queue/search/play commands; a
//! single instance is provided via Leptos context. Mirrors `queue.svelte.ts`.

use leptos::prelude::*;
use leptos::task::spawn_local;

use super::flash;
use crate::tauri;
use crate::types::{QueueDto, Track, VideoInfo};

#[derive(Clone, Copy)]
pub struct QueueStore {
    // -- search --
    pub query: RwSignal<String>,
    pub results: RwSignal<Vec<VideoInfo>>,
    pub searching: RwSignal<bool>,
    /// True once a search has completed at least once (drives the empty state).
    pub searched: RwSignal<bool>,
    /// Music-only mode: skip tracks longer than the duration threshold.
    pub music_only: RwSignal<bool>,

    // -- queue --
    pub tracks: RwSignal<Vec<Track>>,
    pub current: RwSignal<Option<Track>>,

    // -- history (newest first) --
    pub history: RwSignal<Vec<Track>>,

    // -- shared --
    pub error: RwSignal<Option<String>>,
    /// Transient informational notice (e.g. "Already in queue").
    pub notice: RwSignal<Option<String>>,
}

impl QueueStore {
    pub fn new() -> Self {
        Self {
            query: RwSignal::new(String::new()),
            results: RwSignal::new(Vec::new()),
            searching: RwSignal::new(false),
            searched: RwSignal::new(false),
            music_only: RwSignal::new(false),
            tracks: RwSignal::new(Vec::new()),
            current: RwSignal::new(None),
            history: RwSignal::new(Vec::new()),
            error: RwSignal::new(None),
            notice: RwSignal::new(None),
        }
    }

    /// Run a YouTube search for the current `query`. Trims/guards empty input.
    pub fn search(self) {
        let q = self.query.get_untracked().trim().to_string();
        if q.is_empty() {
            self.results.set(Vec::new());
            self.searched.set(false);
            return;
        }
        self.searching.set(true);
        self.error.set(None);
        spawn_local(async move {
            match tauri::invoke::<_, Vec<VideoInfo>>("search", &serde_json::json!({ "query": q }))
                .await
            {
                Ok(r) => {
                    self.results.set(r);
                    self.searched.set(true);
                }
                Err(e) => self.error.set(Some(e)),
            }
            self.searching.set(false);
        });
    }

    /// Add a search result to the queue, then refresh. Notes duplicates.
    pub fn enqueue(self, video: VideoInfo) {
        self.notice.set(None);
        self.error.set(None);
        spawn_local(async move {
            match tauri::invoke::<_, bool>("enqueue", &serde_json::json!({ "video": video })).await
            {
                Ok(added) => {
                    if !added {
                        flash(self.notice, "Already in queue".into());
                    }
                }
                Err(e) => self.error.set(Some(e)),
            }
            self.refresh_now().await;
        });
    }

    /// Play a search result immediately, clearing the upcoming queue.
    pub fn play_now(self, video: VideoInfo) {
        self.run(
            "play_now",
            serde_json::json!({ "video": video }),
            /*refresh=*/ true,
        );
    }

    /// Load the current music-only mode from the backend.
    pub fn refresh_music_only(self) {
        spawn_local(async move {
            if let Ok(on) = tauri::invoke_no_args::<bool>("get_music_only").await {
                self.music_only.set(on);
            }
        });
    }

    /// Toggle music-only mode.
    pub fn set_music_only(self, on: bool) {
        self.music_only.set(on);
        self.run("set_music_only", serde_json::json!({ "on": on }), false);
    }

    /// Add every current search result to the queue, skipping duplicates.
    pub fn enqueue_all(self) {
        let videos = self.results.get_untracked();
        if videos.is_empty() {
            return;
        }
        let total = videos.len();
        self.notice.set(None);
        self.error.set(None);
        spawn_local(async move {
            match tauri::invoke::<_, usize>(
                "enqueue_many",
                &serde_json::json!({ "videos": videos }),
            )
            .await
            {
                Ok(count) => {
                    if count < total {
                        flash(
                            self.notice,
                            format!("Added {count} of {total} (skipped duplicates)"),
                        );
                    }
                }
                Err(e) => self.error.set(Some(e)),
            }
            self.refresh_now().await;
        });
    }

    /// Remove the upcoming queue track at `index`, then refresh.
    pub fn remove_at(self, index: usize) {
        self.run(
            "remove_from_queue",
            serde_json::json!({ "index": index }),
            true,
        );
    }

    /// Current position of `video_id` among the upcoming tracks, if queued. Lets
    /// rows be keyed by id (stable identity) while the backend stays index-based.
    /// ponytail: O(n) scan per call; fine for a few hundred rows.
    pub fn index_of(self, video_id: &str) -> Option<usize> {
        self.tracks
            .with_untracked(|ts| ts.iter().position(|t| t.video_id == video_id))
    }

    /// Clear all upcoming tracks (keeps the current track), then refresh.
    pub fn clear(self) {
        self.run("clear_queue", serde_json::json!({}), true);
    }

    /// Reload the queue + current track from the backend.
    pub fn refresh(self) {
        spawn_local(async move { self.refresh_now().await });
    }

    async fn refresh_now(self) {
        match tauri::invoke_no_args::<QueueDto>("get_queue").await {
            Ok(dto) => {
                self.tracks.set(dto.tracks);
                self.current.set(dto.current);
            }
            Err(e) => self.error.set(Some(e)),
        }
    }

    /// Reload the played-track history (newest first).
    pub fn refresh_history(self) {
        spawn_local(async move {
            match tauri::invoke_no_args::<Vec<Track>>("get_history").await {
                Ok(h) => self.history.set(h),
                Err(e) => self.error.set(Some(e)),
            }
        });
    }

    /// Re-play a track from history by its newest-first index.
    pub fn play_from_history(self, index: usize) {
        self.run(
            "play_from_history",
            serde_json::json!({ "index": index }),
            true,
        );
    }

    /// Remove a single history entry by its newest-first index, then refresh.
    pub fn remove_from_history(self, index: usize) {
        self.error.set(None);
        self.notice.set(None);
        spawn_local(async move {
            if let Err(e) = tauri::invoke_unit(
                "remove_from_history",
                &serde_json::json!({ "index": index }),
            )
            .await
            {
                self.error.set(Some(e));
            }
            self.refresh_history();
        });
    }

    /// Clear the played-track history.
    pub fn clear_history(self) {
        self.error.set(None);
        self.notice.set(None);
        spawn_local(async move {
            if let Err(e) = tauri::invoke_unit("clear_history", &serde_json::json!({})).await {
                self.error.set(Some(e));
            }
            match tauri::invoke_no_args::<Vec<Track>>("get_history").await {
                Ok(h) => self.history.set(h),
                Err(e) => self.error.set(Some(e)),
            }
        });
    }

    /// Fetch a playlist URL and add its tracks to the queue (skipping dupes).
    pub fn load_playlist_url(self, url: String) {
        let trimmed = url.trim().to_string();
        if trimmed.is_empty() {
            return;
        }
        self.notice.set(None);
        self.error.set(None);
        spawn_local(async move {
            match tauri::invoke::<_, usize>(
                "enqueue_playlist_url",
                &serde_json::json!({ "url": trimmed }),
            )
            .await
            {
                Ok(added) => {
                    let plural = if added == 1 { "" } else { "s" };
                    flash(
                        self.notice,
                        format!("Added {added} track{plural} from playlist"),
                    );
                }
                Err(e) => self.error.set(Some(e)),
            }
            self.refresh_now().await;
        });
    }

    /// Smart play/pause: start the queue, reload, or toggle pause.
    pub fn play_or_pause(self) {
        self.run("play_or_pause", serde_json::json!({}), true);
    }
    pub fn play_next(self) {
        self.run("play_next", serde_json::json!({}), true);
    }
    pub fn play_previous(self) {
        self.run("play_previous", serde_json::json!({}), true);
    }
    /// Play the queued track at `index`, making it the current track.
    pub fn play_at(self, index: usize) {
        self.run("play_track_at", serde_json::json!({ "index": index }), true);
    }

    /// Run a fallible command, recording an error on failure, then optionally
    /// refresh the queue view.
    fn run(self, cmd: &'static str, args: serde_json::Value, refresh: bool) {
        self.error.set(None);
        self.notice.set(None);
        spawn_local(async move {
            if let Err(e) = tauri::invoke_unit(cmd, &args).await {
                self.error.set(Some(e));
            }
            if refresh {
                self.refresh_now().await;
            }
        });
    }
}

impl Default for QueueStore {
    fn default() -> Self {
        Self::new()
    }
}
