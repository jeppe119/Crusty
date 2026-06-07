<script lang="ts">
  import { Play, Clock, Trash } from 'svelte-heros-v2';
  import { queue } from '$lib/stores/queue.svelte';
  import { formatDuration } from '$lib/format';

  // Load history when this panel mounts.
  $effect(() => {
    void queue.refreshHistory();
  });
</script>

<section class="flex h-full flex-col gap-3">
  {#if queue.error}
    <div class="alert alert-error text-sm">{queue.error}</div>
  {/if}

  {#if queue.history.length > 0}
    <div class="flex items-center justify-between">
      <span class="text-base-content/60 text-sm">Recently played · {queue.history.length}</span>
      <button class="btn btn-sm btn-ghost" onclick={() => queue.clearHistory()}>
        <Trash class="size-4" /> Clear
      </button>
    </div>

    <ul class="bg-base-200 w-full flex-1 flex-nowrap overflow-auto rounded-box p-1">
      {#each queue.history as t, i (t.video_id + '-' + i)}
        <li class="hover:bg-base-300 rounded-lg">
          <button
            class="flex w-full items-center gap-3 p-2 text-left"
            aria-label={`Play ${t.title}`}
            onclick={() => queue.playFromHistory(i)}
          >
            <Play class="text-base-content/40 size-4 shrink-0" aria-hidden="true" />
            <div class="min-w-0 flex-1">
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
      <Clock class="size-8 opacity-50" />
      <p>No history yet.</p>
    </div>
  {/if}
</section>
