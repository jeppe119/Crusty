//! Serializable data-transfer objects sent to the frontend over Tauri's IPC.
//!
//! The core engine types (`PlayerSnapshot`, `AudioEvent`, `PlayerState`) are not
//! `Serialize`, and we want a stable, frontend-friendly wire shape (lowercase
//! state strings, a tagged event enum) decoupled from the Rust internals. These
//! DTOs + their `From` conversions are pure and fully unit-tested.

use crusty_core::{AudioEvent, PlayerSnapshot, PlayerState};
use crusty_yt::MixPlaylist;
use serde::{Deserialize, Serialize};

/// Frontend view of a [`MixPlaylist`] (which is not itself `Serialize`).
/// `Deserialize` so it can round-trip through the library feed disk cache.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MixPlaylistDto {
    pub title: String,
    pub track_count: usize,
    pub url: String,
}

impl From<&MixPlaylist> for MixPlaylistDto {
    fn from(m: &MixPlaylist) -> Self {
        Self {
            title: m.title.clone(),
            track_count: m.track_count,
            url: m.url.clone(),
        }
    }
}

/// Wire form of [`PlayerState`] — a stable lowercase string the frontend matches on.
#[must_use]
pub fn player_state_str(state: PlayerState) -> &'static str {
    match state {
        PlayerState::Stopped => "stopped",
        PlayerState::Playing => "playing",
        PlayerState::Paused => "paused",
        PlayerState::Loading => "loading",
    }
}

/// Frontend view of the engine's playback state. Emitted on the `"snapshot"`
/// event and returned by the `get_snapshot` command.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct SnapshotDto {
    /// One of `"stopped" | "playing" | "paused" | "loading"`.
    pub state: &'static str,
    pub position_secs: f64,
    pub duration_secs: f64,
    /// Volume on a `0..=100` scale.
    pub volume: u32,
    pub title: String,
    pub artist: String,
}

impl From<&PlayerSnapshot> for SnapshotDto {
    fn from(s: &PlayerSnapshot) -> Self {
        Self {
            state: player_state_str(s.state),
            position_secs: s.position_secs,
            duration_secs: s.duration_secs,
            volume: s.volume,
            title: s.title.clone(),
            artist: s.artist.clone(),
        }
    }
}

/// Frontend view of a discrete [`AudioEvent`]. Emitted on the `"audio-event"`
/// event. Serialized as an internally-tagged object, e.g.
/// `{ "kind": "track-ended" }` or `{ "kind": "load-error", "message": "…" }`.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum AudioEventDto {
    TrackEnded,
    LoadError { message: String },
    DeviceUnavailable,
}

impl From<&AudioEvent> for AudioEventDto {
    fn from(e: &AudioEvent) -> Self {
        match e {
            AudioEvent::TrackEnded => AudioEventDto::TrackEnded,
            AudioEvent::LoadError(msg) => AudioEventDto::LoadError {
                message: msg.clone(),
            },
            AudioEvent::DeviceUnavailable => AudioEventDto::DeviceUnavailable,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn player_state_str_covers_all_variants() {
        assert_eq!(player_state_str(PlayerState::Stopped), "stopped");
        assert_eq!(player_state_str(PlayerState::Playing), "playing");
        assert_eq!(player_state_str(PlayerState::Paused), "paused");
        assert_eq!(player_state_str(PlayerState::Loading), "loading");
    }

    #[test]
    fn snapshot_dto_maps_all_fields() {
        let snap = PlayerSnapshot {
            state: PlayerState::Playing,
            position_secs: 12.5,
            duration_secs: 200.0,
            volume: 80,
            title: "Song".to_string(),
            artist: "Artist".to_string(),
        };
        let dto = SnapshotDto::from(&snap);
        assert_eq!(dto.state, "playing");
        assert_eq!(dto.position_secs, 12.5);
        assert_eq!(dto.duration_secs, 200.0);
        assert_eq!(dto.volume, 80);
        assert_eq!(dto.title, "Song");
        assert_eq!(dto.artist, "Artist");
    }

    #[test]
    fn snapshot_dto_default_is_stopped() {
        let dto = SnapshotDto::from(&PlayerSnapshot::default());
        assert_eq!(dto.state, "stopped");
        assert_eq!(dto.position_secs, 0.0);
        assert_eq!(dto.volume, 100);
        assert!(dto.title.is_empty());
        assert!(dto.artist.is_empty());
    }

    #[test]
    fn snapshot_dto_serializes_to_expected_json() {
        let dto = SnapshotDto::from(&PlayerSnapshot {
            state: PlayerState::Paused,
            position_secs: 1.0,
            duration_secs: 2.0,
            volume: 50,
            title: "T".into(),
            artist: "A".into(),
        });
        let v: serde_json::Value = serde_json::to_value(&dto).unwrap();
        assert_eq!(v["state"], "paused");
        assert_eq!(v["position_secs"], 1.0);
        assert_eq!(v["volume"], 50);
        assert_eq!(v["title"], "T");
        assert_eq!(v["artist"], "A");
    }

    #[test]
    fn audio_event_dto_track_ended() {
        let dto = AudioEventDto::from(&AudioEvent::TrackEnded);
        assert_eq!(dto, AudioEventDto::TrackEnded);
        let v = serde_json::to_value(&dto).unwrap();
        assert_eq!(v["kind"], "track-ended");
    }

    #[test]
    fn audio_event_dto_load_error_carries_message() {
        let dto = AudioEventDto::from(&AudioEvent::LoadError("boom".to_string()));
        assert_eq!(
            dto,
            AudioEventDto::LoadError {
                message: "boom".to_string()
            }
        );
        let v = serde_json::to_value(&dto).unwrap();
        assert_eq!(v["kind"], "load-error");
        assert_eq!(v["message"], "boom");
    }

    #[test]
    fn audio_event_dto_device_unavailable() {
        let dto = AudioEventDto::from(&AudioEvent::DeviceUnavailable);
        assert_eq!(dto, AudioEventDto::DeviceUnavailable);
        let v = serde_json::to_value(&dto).unwrap();
        assert_eq!(v["kind"], "device-unavailable");
    }
}
