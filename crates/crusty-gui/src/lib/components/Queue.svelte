<script lang="ts">
  import { Play, QueueList } from 'svelte-heros-v2';
  import { queue } from '$lib/stores/queue.svelte';
  import { formatDuration } from '$lib/format';

  // Keep the queue view in sync when this panel mounts.
  $effect(() => {
    void queue.refresh();
  });
</script>

<section class="flex h-full flex-col gap-3">
  {#if queue.current}
    <div class="bg-primary/10 border-primary/30 flex items-center gap-3 rounded-box border p-3">
      <Play class="text-primary size-5 shrink-0" />
      <div class="min-w-0 flex-1">
        <p class="truncate font-semibold">{queue.current.title}</p>
        <p class="text-base-content/60 truncate text-xs">{queue.current.uploader}</p>
      </div>
      <span class="badge badge-primary badge-sm">Now playing</span>
    </div>
  {/if}

  {#if queue.error}
    <div class="alert alert-error text-sm">{queue.error}</div>
  {/if}

  {#if queue.tracks.length > 0}
    <ul class="menu bg-base-200 w-full flex-1 flex-nowrap overflow-auto rounded-box p-1">
      {#each queue.tracks as t, i (t.video_id + '-' + i)}
        <li>
          <button class="flex items-center gap-3" onclick={() => queue.playAt(i)}>
            <span class="text-base-content/40 w-6 text-right text-xs tabular-nums">{i + 1}</span>
            <div class="min-w-0 flex-1 text-left">
              <p class="truncate font-medium">{t.title}</p>
              <p class="text-base-content/60 truncate text-xs">
                {t.uploader} · {formatDuration(t.duration)}
              </p>
            </div>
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
