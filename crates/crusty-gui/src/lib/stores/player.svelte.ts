// Player store — Svelte 5 runes class holding the latest engine snapshot and
// wrapping the Tauri audio commands. A single shared instance is exported.
//
// The Tauri imports are dynamic + guarded so this module is import-safe in
// non-Tauri contexts (Vitest/jsdom, SSR-disabled prerender of the shell).

import { EMPTY_SNAPSHOT, type AudioEvent, type Snapshot } from '$lib/types';

type UnlistenFn = () => void;

class PlayerStore {
  snapshot = $state<Snapshot>({ ...EMPTY_SNAPSHOT });
  lastError = $state<string | null>(null);
  /**
   * Title of the track currently being downloaded before it can play, or
   * `null` when nothing is downloading. Drives the "Downloading…" indicator so
   * the silent gap while fetching an uncached track is visible to the user.
   */
  downloading = $state<string | null>(null);

  #unlisteners: UnlistenFn[] = [];
  #started = false;

  // -- derived convenience getters --
  get isPlaying(): boolean {
    return this.snapshot.state === 'playing';
  }
  get isPaused(): boolean {
    return this.snapshot.state === 'paused';
  }
  get hasTrack(): boolean {
    return this.snapshot.title.length > 0;
  }
  get progress(): number {
    const d = this.snapshot.duration_secs;
    return d > 0 ? Math.min(1, this.snapshot.position_secs / d) : 0;
  }

  /**
   * Subscribe to backend snapshot + audio events and prime the first snapshot.
   * Idempotent; no-op (and safe) when not running inside Tauri.
   */
  async init(): Promise<void> {
    if (this.#started) return;
    this.#started = true;

    let listen: typeof import('@tauri-apps/api/event').listen;
    let invoke: typeof import('@tauri-apps/api/core').invoke;
    try {
      ({ listen } = await import('@tauri-apps/api/event'));
      ({ invoke } = await import('@tauri-apps/api/core'));
    } catch {
      // Not in a Tauri webview (e.g. unit test) — nothing to wire.
      return;
    }

    const unSnap = await listen<Snapshot>('snapshot', (e) => {
      this.snapshot = e.payload;
    });
    const unEvt = await listen<AudioEvent>('audio-event', (e) => {
      switch (e.payload.kind) {
        case 'load-error':
          this.lastError = e.payload.message;
          break;
        case 'device-unavailable':
          // No snapshot necessarily follows this, so surface it directly.
          this.lastError = 'No audio output device available.';
          break;
        case 'track-ended':
          // State transition is reflected by the snapshot stream (contract D8).
          break;
      }
    });

    // Background-origin status from the orchestrator: `[kind, message]`.
    type StatusKind = 'downloading' | 'download-finished' | 'error' | 'info';
    const unStatus = await listen<[StatusKind, string]>('playback-status', (e) => {
      const [kind, message] = e.payload;
      switch (kind) {
        case 'downloading':
          this.downloading = message;
          break;
        case 'download-finished':
          this.downloading = null;
          break;
        case 'error':
          this.downloading = null;
          this.lastError = message;
          break;
        case 'info':
          // Transient; the snapshot stream reflects the resulting state.
          break;
        default:
          if (import.meta.env.DEV) {
            console.warn('[player] unknown playback-status kind:', kind);
          }
      }
    });
    this.#unlisteners.push(unSnap, unEvt, unStatus);

    // Prime with the current snapshot in case the first emit raced this listen.
    try {
      this.snapshot = await invoke<Snapshot>('get_snapshot');
    } catch {
      /* leave the default snapshot */
    }
  }

  /** Tear down listeners (call on unmount if ever needed). */
  dispose(): void {
    for (const un of this.#unlisteners) un();
    this.#unlisteners = [];
    this.#started = false;
  }

  // -- transport actions (fire-and-forget; state arrives via the snapshot event) --
  togglePause(): void {
    void this.#invoke('toggle_pause');
  }
  stop(): void {
    void this.#invoke('stop');
  }
  seekRelative(secs: number): void {
    void this.#invoke('seek_relative', { secs });
  }
  seekTo(secs: number): void {
    void this.#invoke('seek_to', { secs });
  }
  setVolume(volume: number): void {
    // Optimistically reflect the change for snappy sliders; the snapshot
    // event will confirm/correct shortly after.
    this.snapshot = { ...this.snapshot, volume };
    void this.#invoke('set_volume', { volume });
  }

  async #invoke(cmd: string, args?: Record<string, unknown>): Promise<void> {
    try {
      const { invoke } = await import('@tauri-apps/api/core');
      await invoke(cmd, args);
    } catch (err) {
      // Not in Tauri (jsdom/tests), or the command failed. State changes are
      // surfaced via snapshot/events; log in dev to catch command-name typos.
      if (import.meta.env.DEV) {
        console.error(`[player] invoke '${cmd}' failed:`, err);
      }
    }
  }
}

export const player = new PlayerStore();
