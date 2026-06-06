// Wire types mirroring the Rust DTOs in src-tauri/src/dto.rs. Keep in sync.

export type PlayerState = 'stopped' | 'playing' | 'paused' | 'loading';

export interface Snapshot {
  state: PlayerState;
  position_secs: number;
  duration_secs: number;
  /** 0..=100 */
  volume: number;
  title: string;
  artist: string;
}

export type AudioEvent =
  | { kind: 'track-ended' }
  | { kind: 'load-error'; message: string }
  | { kind: 'device-unavailable' };

export const EMPTY_SNAPSHOT: Snapshot = {
  state: 'stopped',
  position_secs: 0,
  duration_secs: 0,
  volume: 100,
  title: '',
  artist: '',
};

// -- YouTube / queue / auth wire types (mirror crusty-yt + crusty-core) --

/** Search result metadata (crusty_yt::VideoInfo). */
export interface VideoInfo {
  id: string;
  title: string;
  /** Seconds. */
  duration: number;
  uploader: string;
  thumbnail: string | null;
  url: string;
}

/** A queue track (crusty_core::Track). */
export interface Track {
  video_id: string;
  title: string;
  /** Seconds. */
  duration: number;
  uploader: string;
  url: string;
  local_file: string | null;
}

/** The queue as returned by `get_queue` (commands::queue::QueueDto). */
export interface QueueDto {
  tracks: Track[];
  current: Track | null;
}

/** A detected browser account (crusty_yt::BrowserAccount). */
export interface BrowserAccount {
  browser: string;
  profile: string;
  email: string | null;
  display_name: string;
}

/** A playlist entry inside a feed section (crusty_yt::FeedPlaylist). */
export interface FeedPlaylist {
  id: string;
  title: string;
  url: string;
  playlist_type: string;
  track_count_estimate: number;
  thumbnail_url: string | null;
  description: string | null;
}

/** A labelled group of feed playlists (crusty_yt::FeedSection). */
export interface FeedSection {
  title: string;
  kind: string;
  items: FeedPlaylist[];
}

/** A track inside an expanded feed playlist (crusty_yt::FeedTrack). */
export interface FeedTrack {
  video_id: string;
  title: string;
  uploader: string;
  /** Seconds. */
  duration: number;
  url: string;
}
