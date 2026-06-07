// Queue + search store — Svelte 5 runes class wrapping the queue/search/play
// commands. A single shared instance is exported.

import { invokeCommand, errorMessage, NotInTauriError } from '$lib/ipc';
import type { QueueDto, Track, VideoInfo } from '$lib/types';

class QueueStore {
  // -- search --
  query = $state('');
  results = $state<VideoInfo[]>([]);
  searching = $state(false);
  /** True once a search has completed at least once (drives the empty state). */
  searched = $state(false);

  // -- queue --
  tracks = $state<Track[]>([]);
  current = $state<Track | null>(null);

  // -- shared --
  error = $state<string | null>(null);
  /** Transient informational notice (e.g. "Already in queue"). */
  notice = $state<string | null>(null);

  get isEmpty(): boolean {
    return this.tracks.length === 0 && this.current === null;
  }

  /** Run a YouTube search for the current `query`. Trims/guards empty input. */
  async search(): Promise<void> {
    const q = this.query.trim();
    if (q.length === 0) {
      this.results = [];
      this.searched = false;
      return;
    }
    this.searching = true;
    this.error = null;
    try {
      this.results = await invokeCommand<VideoInfo[]>('search', { query: q });
      this.searched = true;
    } catch (err) {
      if (!(err instanceof NotInTauriError)) this.error = errorMessage(err);
    } finally {
      this.searching = false;
    }
  }

  /** Add a search result to the queue, then refresh the queue view. Surfaces a
   * notice if the track was a duplicate (already queued / playing). */
  async enqueue(video: VideoInfo): Promise<void> {
    this.notice = null;
    let added = true;
    await this.#run(async () => {
      added = await invokeCommand<boolean>('enqueue', { video });
    });
    if (!added) this.notice = 'Already in queue';
    await this.refresh();
  }

  /** Add every current search result to the queue, skipping duplicates. */
  async enqueueAll(): Promise<void> {
    if (this.results.length === 0) return;
    this.notice = null;
    let count = 0;
    await this.#run(async () => {
      count = await invokeCommand<number>('enqueue_many', { videos: this.results });
    });
    const total = this.results.length;
    if (count < total) this.notice = `Added ${count} of ${total} (skipped duplicates)`;
    await this.refresh();
  }

  /** Remove the upcoming queue track at `index`, then refresh. */
  async removeAt(index: number): Promise<void> {
    await this.#run(() => invokeCommand<boolean>('remove_from_queue', { index }));
    await this.refresh();
  }

  /** Clear all upcoming tracks (keeps the current track), then refresh. */
  async clear(): Promise<void> {
    await this.#run(() => invokeCommand<void>('clear_queue'));
    await this.refresh();
  }

  /** Reload the queue + current track from the backend. */
  async refresh(): Promise<void> {
    try {
      const dto = await invokeCommand<QueueDto>('get_queue');
      this.tracks = dto.tracks;
      this.current = dto.current;
    } catch (err) {
      if (!(err instanceof NotInTauriError)) this.error = errorMessage(err);
    }
  }

  /** Smart play/pause: start the queue, reload, or toggle pause. */
  async playOrPause(): Promise<void> {
    await this.#run(() => invokeCommand<void>('play_or_pause'));
    await this.refresh();
  }

  async playNext(): Promise<void> {
    await this.#run(() => invokeCommand<void>('play_next'));
    await this.refresh();
  }

  async playPrevious(): Promise<void> {
    await this.#run(() => invokeCommand<void>('play_previous'));
    await this.refresh();
  }

  /** Play the queued track at `index`, making it the current track. */
  async playAt(index: number): Promise<void> {
    await this.#run(() => invokeCommand<void>('play_track_at', { index }));
    await this.refresh();
  }

  /** Run a fallible command, recording a user-facing error on failure. Clears
   * any stale notice so it can't outlive its originating action. */
  async #run(fn: () => Promise<unknown>): Promise<void> {
    this.error = null;
    this.notice = null;
    try {
      await fn();
    } catch (err) {
      if (!(err instanceof NotInTauriError)) this.error = errorMessage(err);
    }
  }
}

export const queue = new QueueStore();
