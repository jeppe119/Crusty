<script lang="ts">
  import { Play, QueueList, Trash } from 'svelte-heros-v2';
  import { queue } from '$lib/stores/queue.svelte';
  import { player } from '$lib/stores/player.svelte';
  import { formatDuration } from '$lib/format';

  // Keep the queue view in sync when this panel mounts.
  $effect(() => {
    void queue.refresh();
  });

  // Is the engine actually on the queue's current track? After a startup
  // restore the queue can have a "current" track the engine hasn't started yet
  // (e.g. its cached file was gone) — so the badge must reflect real playback
  // state, not just "this is the current track", to avoid a misleading
  // "Now playing" while the bar says "Nothing playing".
  const currentLabel = $derived(
    player.isPlaying ? 'Now playing' : player.isPaused ? 'Paused' : 'Up next',
  );
  const currentBadgeClass = $derived(
    player.isPlaying ? 'badge-success' : player.isPaused ? 'badge-warning' : 'badge-ghost',
  );

  let playlistUrl = $state('');
  let loadingPlaylist = $state(false);

  async function onLoadPlaylist(e: SubmitEvent): Promise<void> {
    e.preventDefault();
    if (playlistUrl.trim().length === 0) return;
    loadingPlaylist = true;
    try {
      await queue.loadPlaylistUrl(playlistUrl);
      playlistUrl = '';
    } finally {
      loadingPlaylist = false;
    }
  }
</script>

<section class="flex h-full flex-col gap-3">
  <form class="join w-full" onsubmit={onLoadPlaylist}>
    <input
      class="input input-bordered input-sm join-item w-full"
      type="url"
      placeholder="Add a YouTube/YT Music playlist URL…"
      bind:value={playlistUrl}
      aria-label="Playlist URL"
    />
    <button class="btn btn-sm btn-primary join-item" type="submit" disabled={loadingPlaylist}>
      {#if loadingPlaylist}
        <span class="loading loading-spinner loading-xs"></span>
      {:else}
        Add
      {/if}
    </button>
  </form>

  {#if queue.current}
    <div class="bg-primary/10 border-primary/30 flex items-center gap-3 rounded-box border p-3">
      <Play class="text-primary size-5 shrink-0" />
      <div class="min-w-0 flex-1">
        <p class="truncate font-semibold">{queue.current.title}</p>
        <p class="text-base-content/60 truncate text-xs">{queue.current.uploader}</p>
      </div>
      <span class="badge badge-sm {currentBadgeClass}">{currentLabel}</span>
    </div>
  {/if}

  {#if queue.error}
    <div class="alert alert-error text-sm">{queue.error}</div>
  {/if}
  {#if queue.notice}
    <div class="alert alert-info text-sm">{queue.notice}</div>
  {/if}

  {#if queue.tracks.length > 0}
    <div class="flex items-center justify-between">
      <span class="text-base-content/60 text-sm">Up next · {queue.tracks.length}</span>
      <button class="btn btn-sm btn-ghost" onclick={() => queue.clear()}>
        <Trash class="size-4" /> Clear
      </button>
    </div>

    <ul class="bg-base-200 w-full flex-1 flex-nowrap overflow-auto rounded-box p-1">
      {#each queue.tracks as t, i (t.video_id + '-' + i)}
        <li class="hover:bg-base-300 flex items-center gap-1 rounded-lg">
          <button class="flex flex-1 items-center gap-3 p-2 text-left" onclick={() => queue.playAt(i)}>
            <span class="text-base-content/40 w-6 text-right text-xs tabular-nums">{i + 1}</span>
            <div class="min-w-0 flex-1">
              <p class="truncate font-medium">{t.title}</p>
              <p class="text-base-content/60 truncate text-xs">
                {t.uploader} · {formatDuration(t.duration)}
              </p>
            </div>
          </button>
          <button
            class="btn btn-sm btn-circle btn-ghost mr-1"
            aria-label={`Remove ${t.title} from queue`}
            onclick={() => queue.removeAt(i)}
          >
            <Trash class="size-4" />
          </button>
        </li>
      {/each}
    </ul>
  {:else}
    <div class="text-base-content/50 m-auto flex flex-col items-center gap-2 text-sm">
      <QueueList class="size-8 opacity-50" />
      <p>Your queue is empty.</p>
    </div>
  {/if}
</section>
