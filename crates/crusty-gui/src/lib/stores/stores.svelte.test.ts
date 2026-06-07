// Unit tests for the pure (non-IPC) logic branches of the runes stores.
//
// `$lib/ipc` is mocked so no Tauri webview is required; we only assert the
// synchronous decision logic that doesn't depend on a backend response.

import { beforeEach, describe, expect, it, vi } from 'vitest';

// Mock the IPC layer before importing the stores (which import it at top level).
const invokeCommand = vi.fn();
vi.mock('$lib/ipc', () => ({
  invokeCommand: (...args: unknown[]) => invokeCommand(...args),
  errorMessage: (e: unknown) => (e instanceof Error ? e.message : String(e)),
  NotInTauriError: class NotInTauriError extends Error {},
}));

import { queue } from './queue.svelte';
import { feed } from './feed.svelte';
import type { FeedTrack } from '$lib/types';

beforeEach(() => {
  invokeCommand.mockReset();
  // Reset shared singleton state between tests.
  queue.query = '';
  queue.results = [];
  queue.searching = false;
  queue.searched = false;
  queue.tracks = [];
  queue.current = null;
  queue.history = [];
  queue.musicOnly = false;
  queue.error = null;
  queue.notice = null;
  feed.sections = [];
  feed.expandedUrl = null;
  feed.expandedTracks = [];
});

describe('queue.search empty-query guard', () => {
  it('does not invoke the backend for a blank query', async () => {
    queue.query = '   ';
    await queue.search();
    expect(invokeCommand).not.toHaveBeenCalled();
    expect(queue.results).toEqual([]);
    expect(queue.searched).toBe(false);
  });

  it('invokes search and marks searched for a real query', async () => {
    invokeCommand.mockResolvedValueOnce([]);
    queue.query = '  lofi beats ';
    await queue.search();
    expect(invokeCommand).toHaveBeenCalledWith('search', { query: 'lofi beats' });
    expect(queue.searched).toBe(true);
  });
});

describe('queue.enqueue dedup notice', () => {
  const video = {
    id: 'a',
    title: 'A',
    duration: 1,
    uploader: 'u',
    thumbnail: null,
    url: 'https://www.youtube.com/watch?v=a',
  };

  it('sets a notice when the backend reports a duplicate (false)', async () => {
    // first call: enqueue -> false (duplicate); second: get_queue refresh
    invokeCommand.mockResolvedValueOnce(false).mockResolvedValueOnce({ tracks: [], current: null });
    await queue.enqueue(video);
    expect(queue.notice).toBe('Already in queue');
  });

  it('leaves notice null when the track is added (true)', async () => {
    invokeCommand.mockResolvedValueOnce(true).mockResolvedValueOnce({ tracks: [], current: null });
    await queue.enqueue(video);
    expect(queue.notice).toBeNull();
  });
});

describe('queue.removeAt', () => {
  it('invokes remove_from_queue with the index then refreshes', async () => {
    invokeCommand.mockResolvedValueOnce(true).mockResolvedValueOnce({ tracks: [], current: null });
    await queue.removeAt(2);
    expect(invokeCommand).toHaveBeenCalledWith('remove_from_queue', { index: 2 });
    expect(invokeCommand).toHaveBeenCalledWith('get_queue');
  });
});

describe('queue history', () => {
  it('refreshHistory loads from get_history', async () => {
    const t = { video_id: 'h', title: 'H', duration: 1, uploader: 'u', url: 'x', local_file: null };
    invokeCommand.mockResolvedValueOnce([t]);
    await queue.refreshHistory();
    expect(invokeCommand).toHaveBeenCalledWith('get_history');
    expect(queue.history).toEqual([t]);
  });

  it('playFromHistory invokes with the index', async () => {
    invokeCommand.mockResolvedValueOnce(true).mockResolvedValueOnce({ tracks: [], current: null });
    await queue.playFromHistory(3);
    expect(invokeCommand).toHaveBeenCalledWith('play_from_history', { index: 3 });
  });
});

describe('queue.loadPlaylistUrl', () => {
  it('skips blank URLs', async () => {
    await queue.loadPlaylistUrl('   ');
    expect(invokeCommand).not.toHaveBeenCalled();
  });

  it('trims, invokes enqueue_playlist_url, and sets a notice', async () => {
    invokeCommand.mockResolvedValueOnce(5).mockResolvedValueOnce({ tracks: [], current: null });
    await queue.loadPlaylistUrl('  https://music.youtube.com/playlist?list=PL1  ');
    expect(invokeCommand).toHaveBeenCalledWith('enqueue_playlist_url', {
      url: 'https://music.youtube.com/playlist?list=PL1',
    });
    expect(queue.notice).toBe('Added 5 tracks from playlist');
  });
});

describe('queue music-only + play now', () => {
  const video = {
    id: 'a', title: 'A', duration: 1, uploader: 'u', thumbnail: null,
    url: 'https://www.youtube.com/watch?v=a',
  };

  it('setMusicOnly optimistically updates + invokes set_music_only', async () => {
    invokeCommand.mockResolvedValueOnce(undefined);
    await queue.setMusicOnly(true);
    expect(queue.musicOnly).toBe(true);
    expect(invokeCommand).toHaveBeenCalledWith('set_music_only', { on: true });
  });

  it('refreshMusicOnly reads get_music_only', async () => {
    invokeCommand.mockResolvedValueOnce(true);
    await queue.refreshMusicOnly();
    expect(invokeCommand).toHaveBeenCalledWith('get_music_only');
    expect(queue.musicOnly).toBe(true);
  });

  it('playNow invokes play_now with the video then refreshes', async () => {
    invokeCommand.mockResolvedValueOnce(undefined).mockResolvedValueOnce({ tracks: [], current: null });
    await queue.playNow(video);
    expect(invokeCommand).toHaveBeenCalledWith('play_now', { video });
    expect(invokeCommand).toHaveBeenCalledWith('get_queue');
  });
});

describe('queue.isEmpty', () => {
  it('is true with no tracks and no current track', () => {
    expect(queue.isEmpty).toBe(true);
  });

  it('is false when a current track exists', () => {
    queue.current = {
      video_id: 'a',
      title: 'A',
      duration: 1,
      uploader: 'u',
      url: 'https://www.youtube.com/watch?v=a',
      local_file: null,
    };
    expect(queue.isEmpty).toBe(false);
  });
});

describe('feed.expand toggle', () => {
  const track: FeedTrack = {
    video_id: 'v',
    title: 'T',
    uploader: 'u',
    duration: 10,
    url: 'https://www.youtube.com/watch?v=v',
  };

  it('expands a collapsed playlist via the backend', async () => {
    invokeCommand.mockResolvedValueOnce([track]);
    await feed.expand('https://music.youtube.com/playlist?list=PL1');
    expect(invokeCommand).toHaveBeenCalledWith('get_playlist_tracks', {
      url: 'https://music.youtube.com/playlist?list=PL1',
    });
    expect(feed.expandedUrl).toBe('https://music.youtube.com/playlist?list=PL1');
    expect(feed.expandedTracks).toEqual([track]);
  });

  it('collapses without a backend call when re-expanding the open playlist', async () => {
    feed.expandedUrl = 'https://music.youtube.com/playlist?list=PL1';
    feed.expandedTracks = [track];
    await feed.expand('https://music.youtube.com/playlist?list=PL1');
    expect(invokeCommand).not.toHaveBeenCalled();
    expect(feed.expandedUrl).toBeNull();
    expect(feed.expandedTracks).toEqual([]);
  });
});
