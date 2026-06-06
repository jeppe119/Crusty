// Feed store — Svelte 5 runes class wrapping the authenticated library feed and
// playlist expansion. A single shared instance is exported.
//
// Requires a selected account (see the auth store); the backend reads cookies
// from the controller, so these commands fail with a message when signed out.

import { invokeCommand, errorMessage, NotInTauriError } from '$lib/ipc';
import type { FeedSection, FeedTrack, Track } from '$lib/types';

class FeedStore {
  sections = $state<FeedSection[]>([]);
  loading = $state(false);
  error = $state<string | null>(null);

  /** Tracks of the currently expanded playlist, keyed by playlist URL. */
  expandedUrl = $state<string | null>(null);
  expandedTracks = $state<FeedTrack[]>([]);
  expanding = $state(false);

  /** Fetch the authenticated library feed (Liked Music + saved playlists). */
  async load(): Promise<void> {
    this.loading = true;
    this.error = null;
    try {
      this.sections = await invokeCommand<FeedSection[]>('get_feed');
    } catch (err) {
      if (!(err instanceof NotInTauriError)) this.error = errorMessage(err);
    } finally {
      this.loading = false;
    }
  }

  /** Expand a playlist into its tracks (toggles closed if already open). */
  async expand(url: string): Promise<void> {
    if (this.expandedUrl === url) {
      this.expandedUrl = null;
      this.expandedTracks = [];
      return;
    }
    this.expanding = true;
    this.error = null;
    try {
      this.expandedTracks = await invokeCommand<FeedTrack[]>('get_playlist_tracks', { url });
      this.expandedUrl = url;
    } catch (err) {
      if (!(err instanceof NotInTauriError)) this.error = errorMessage(err);
    } finally {
      this.expanding = false;
    }
  }

  /**
   * Resolve a playlist URL into queue tracks and add them all to the queue.
   * Returns the number of tracks added.
   */
  async addPlaylistToQueue(url: string): Promise<number> {
    this.error = null;
    try {
      const tracks = await invokeCommand<Track[]>('get_playlist_as_tracks', { url });
      const videos = tracks.map((t) => ({
        id: t.video_id,
        title: t.title,
        duration: t.duration,
        uploader: t.uploader,
        thumbnail: null,
        url: t.url,
      }));
      if (videos.length > 0) {
        await invokeCommand<void>('enqueue_many', { videos });
      }
      return videos.length;
    } catch (err) {
      if (!(err instanceof NotInTauriError)) this.error = errorMessage(err);
      return 0;
    }
  }
}

export const feed = new FeedStore();
