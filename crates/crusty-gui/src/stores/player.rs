//! Player store — holds the latest engine snapshot and wraps the Tauri audio
//! commands. A single instance is provided via Leptos context.
//!
//! Mirrors the Svelte `player.svelte.ts` store: subscribes to `snapshot`,
//! `audio-event`, and `playback-status`, exposes derived getters, and issues
//! fire-and-forget transport commands (state arrives back via the snapshot
//! stream). All signals are `Copy` so the store can be cloned freely into
//! closures and child components.

use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::tauri;
use crate::types::{AudioEvent, PlaybackStatus, Snapshot};

/// Shared, `Copy` player state + actions. Cloning clones the signal handles
/// (cheap; they all point at the same reactive cells).
#[derive(Clone, Copy)]
pub struct PlayerStore {
    pub snapshot: RwSignal<Snapshot>,
    pub last_error: RwSignal<Option<String>>,
    /// Title of the track currently being fetched before it can play, else `None`.
    pub downloading: RwSignal<Option<String>>,
    /// Video mode: show the current track as an embedded YouTube video instead
    /// of audio-only. While on, the rodio engine is paused and the iframe (with
    /// its native controls) is the player.
    pub video_mode: RwSignal<bool>,
    /// True when entering video mode paused rodio, so leaving it resumes.
    paused_for_video: RwSignal<bool>,
    /// Live unlisten handles, kept alive for the app's lifetime (stored in a
    /// signal so the store stays `Copy`). Dropped on `dispose`.
    unlisteners: StoredValue<Vec<tauri::Unlisten>>,
    started: RwSignal<bool>,
}

impl PlayerStore {
    pub fn new() -> Self {
        Self {
            snapshot: RwSignal::new(Snapshot::default()),
            last_error: RwSignal::new(None),
            downloading: RwSignal::new(None),
            video_mode: RwSignal::new(false),
            paused_for_video: RwSignal::new(false),
            unlisteners: StoredValue::new(Vec::new()),
            started: RwSignal::new(false),
        }
    }

    // -- derived convenience getters --
    pub fn is_playing(&self) -> bool {
        self.snapshot.with(Snapshot::is_playing)
    }
    pub fn is_paused(&self) -> bool {
        self.snapshot.with(Snapshot::is_paused)
    }

    /// Toggle video mode. Turning it on pauses the rodio audio engine (if
    /// playing) so the embedded YouTube player is the only audio source; the
    /// iframe handles its own playback. Turning it off unmounts the iframe and
    /// resumes rodio if (and only if) entering video mode is what paused it.
    pub fn toggle_video_mode(self) {
        let next = !self.video_mode.get_untracked();
        self.video_mode.set(next);
        if next {
            // `play_or_pause` toggles; calling it while playing pauses.
            let playing = self.is_playing();
            self.paused_for_video.set(playing);
            if playing {
                self.fire("play_or_pause", serde_json::json!({}));
            }
        } else if self.paused_for_video.get_untracked() && self.is_paused() {
            self.paused_for_video.set(false);
            self.fire("play_or_pause", serde_json::json!({}));
        }
    }

    /// Pull the current snapshot from the backend (first paint, and resync after
    /// the window regains focus).
    pub fn resync(self) {
        spawn_local(async move {
            if let Ok(snap) = tauri::invoke_no_args::<Snapshot>("get_snapshot").await {
                self.snapshot.set(snap);
            }
        });
    }

    /// Subscribe to backend snapshot + audio events and prime the first
    /// snapshot. Idempotent; no-op outside a Tauri webview.
    pub fn init(self) {
        if self.started.get_untracked() || !tauri::is_tauri() {
            return;
        }
        self.started.set(true);

        let store = self;
        spawn_local(async move {
            // Push each handle into the shared slot AS it's created (not batched
            // at the end) so an interleaved `dispose` always sees — and tears
            // down — every registered listener. `dispose` flips `started` back to
            // false; if that happened mid-setup, bail before adding more so we
            // can't leave a live subscription behind a `started == false` state.
            macro_rules! register {
                ($result:expr) => {
                    if !store.started.get_untracked() {
                        // Disposed mid-init: stop whatever we just made and abort.
                        if let Ok(mut un) = $result {
                            un.stop();
                        }
                        return;
                    }
                    if let Ok(un) = $result {
                        store.unlisteners.update_value(|v| v.push(un));
                    }
                };
            }

            register!(
                tauri::listen::<Snapshot, _>("snapshot", move |s| store.snapshot.set(s)).await
            );
            register!(
                tauri::listen::<AudioEvent, _>("audio-event", move |ev| match ev {
                    AudioEvent::LoadError { message } => store.last_error.set(Some(message)),
                    AudioEvent::DeviceUnavailable => store
                        .last_error
                        .set(Some("No audio output device available.".into())),
                    // State transition is reflected by the snapshot stream.
                    AudioEvent::TrackEnded => {}
                })
                .await
            );
            register!(
                tauri::listen::<PlaybackStatus, _>("playback-status", move |status| {
                    let PlaybackStatus(kind, message) = status;
                    match kind.as_str() {
                        "downloading" => store.downloading.set(Some(message)),
                        "download-finished" => store.downloading.set(None),
                        "error" => {
                            store.downloading.set(None);
                            store.last_error.set(Some(message));
                        }
                        // "info" is transient; snapshot reflects the resulting state.
                        "info" => {}
                        other => leptos::logging::warn!("unknown playback-status kind: {other}"),
                    }
                })
                .await
            );

            // Prime with the current snapshot (the backend emits only on change).
            store.resync();
        });
    }

    /// Tear down listeners (call on unmount/HMR teardown).
    pub fn dispose(self) {
        self.unlisteners.update_value(|v| v.clear());
        self.started.set(false);
    }

    /// Dismiss the current error banner.
    pub fn clear_error(self) {
        self.last_error.set(None);
    }

    // -- transport actions (fire-and-forget) --
    pub fn seek_relative(self, secs: f64) {
        self.fire("seek_relative", serde_json::json!({ "secs": secs }));
    }
    pub fn seek_to(self, secs: f64) {
        self.fire("seek_to", serde_json::json!({ "secs": secs }));
    }
    /// Live volume update for slider drags (`on:input`): updates the engine only
    /// (cheap, no disk I/O), so dragging is snappy and never fsyncs per tick.
    pub fn set_volume(self, volume: u32) {
        // Optimistically reflect for snappy sliders; the snapshot event confirms.
        self.snapshot.update(|s| s.volume = volume);
        self.fire("set_volume", serde_json::json!({ "volume": volume }));
    }

    /// Persist the volume on drag end (`on:change`) so it survives any exit path.
    /// Fired once per drag, not per tick — keeps the atomic write infrequent.
    pub fn persist_volume(self, volume: u32) {
        self.fire("persist_volume", serde_json::json!({ "volume": volume }));
    }

    fn fire(self, cmd: &'static str, args: serde_json::Value) {
        // A new user-initiated transport action clears any stale error banner so
        // a single transient LoadError/DeviceUnavailable can't pin it all session.
        self.last_error.set(None);
        spawn_local(async move {
            if let Err(e) = tauri::invoke_unit(cmd, &args).await {
                leptos::logging::error!("[player] invoke '{cmd}' failed: {e}");
            }
        });
    }
}

impl Default for PlayerStore {
    fn default() -> Self {
        Self::new()
    }
}
