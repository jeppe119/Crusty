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
