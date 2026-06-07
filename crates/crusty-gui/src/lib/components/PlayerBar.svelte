<script lang="ts">
  import { Backward, Forward, Pause, Play, SpeakerWave } from 'svelte-heros-v2';
  import { player } from '$lib/stores/player.svelte';
  import { formatDuration } from '$lib/format';

  // Local seek slider value while dragging, so the snapshot stream doesn't fight
  // the user's drag. `null` = not dragging → follow the live position.
  let seeking = $state<number | null>(null);

  const position = $derived(seeking ?? player.snapshot.position_secs);
  const duration = $derived(player.snapshot.duration_secs);

  function onSeekInput(e: Event) {
    seeking = Number((e.currentTarget as HTMLInputElement).value);
  }
  function onSeekCommit() {
    if (seeking !== null) {
      player.seekTo(seeking);
      seeking = null;
    }
  }
  function onVolumeInput(e: Event) {
    player.setVolume(Number((e.currentTarget as HTMLInputElement).value));
  }
</script>

<div class="bg-base-200 border-base-300 flex items-center gap-4 border-t px-4 py-3">
  <!-- Now playing -->
  <div class="min-w-0 flex-1" role="status" aria-live="polite" aria-atomic="true">
    {#if player.downloading}
      <div class="text-primary flex items-center gap-2 truncate font-medium">
        <span class="loading loading-spinner loading-xs" aria-hidden="true"></span>
        <span class="truncate" title={player.downloading}>Downloading: {player.downloading}</span>
      </div>
      <div class="text-base-content/60 truncate text-sm">Fetching audio…</div>
    {:else}
      <div class="truncate font-medium" title={player.snapshot.title}>
        {player.snapshot.title || 'Nothing playing'}
      </div>
      <div class="text-base-content/60 truncate text-sm" title={player.snapshot.artist}>
        {player.snapshot.artist || '—'}
      </div>
    {/if}
  </div>

  <!-- Transport -->
  <div class="flex items-center gap-2">
    <button class="btn btn-circle btn-ghost btn-sm" aria-label="Rewind 10 seconds" onclick={() => player.seekRelative(-10)}>
      <Backward class="size-5" />
    </button>
    <button
      class="btn btn-circle btn-primary"
      aria-label={player.isPlaying ? 'Pause' : 'Play'}
      onclick={() => player.togglePause()}
    >
      {#if player.isPlaying}
        <Pause class="size-6" />
      {:else}
        <Play class="size-6" />
      {/if}
    </button>
    <button class="btn btn-circle btn-ghost btn-sm" aria-label="Skip forward 10 seconds" onclick={() => player.seekRelative(10)}>
      <Forward class="size-5" />
    </button>
  </div>

  <!-- Seek + time -->
  <div class="flex flex-[2] items-center gap-2">
    <span class="text-base-content/60 w-10 text-right text-xs tabular-nums">
      {formatDuration(position)}
    </span>
    <input
      type="range"
      class="range range-primary range-xs flex-1"
      min="0"
      max={Math.max(duration, 1)}
      step="0.1"
      value={position}
      disabled={duration <= 0}
      aria-label="Seek"
      oninput={onSeekInput}
      onchange={onSeekCommit}
    />
    <span class="text-base-content/60 w-10 text-xs tabular-nums">
      {formatDuration(duration)}
    </span>
  </div>

  <!-- Volume -->
  <div class="flex w-32 items-center gap-2">
    <SpeakerWave class="text-base-content/60 size-5 shrink-0" />
    <input
      type="range"
      class="range range-xs"
      min="0"
      max="100"
      step="1"
      value={player.snapshot.volume}
      aria-label="Volume"
      oninput={onVolumeInput}
    />
  </div>
</div>
