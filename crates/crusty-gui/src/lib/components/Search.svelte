<script lang="ts">
  import { MagnifyingGlass, Plus, PlusCircle, Play } from 'svelte-heros-v2';
  import { queue } from '$lib/stores/queue.svelte';
  import { formatDuration } from '$lib/format';

  // Sync the music-only toggle from the backend on mount.
  $effect(() => {
    void queue.refreshMusicOnly();
  });

  function onSubmit(e: SubmitEvent): void {
    e.preventDefault();
    void queue.search();
  }
</script>

<section class="flex h-full flex-col gap-3">
  <form class="join w-full" onsubmit={onSubmit}>
    <input
      id="search-input"
      class="input input-bordered join-item w-full"
      type="search"
      placeholder="Search YouTube…"
      bind:value={queue.query}
      aria-label="Search query"
    />
    <button class="btn btn-primary join-item" type="submit" disabled={queue.searching}>
      {#if queue.searching}
        <span class="loading loading-spinner loading-sm"></span>
      {:else}
        <MagnifyingGlass class="size-5" />
      {/if}
      Search
    </button>
  </form>

  <label class="label cursor-pointer justify-start gap-2 self-start py-0">
    <input
      type="checkbox"
      class="toggle toggle-sm toggle-primary"
      checked={queue.musicOnly}
      onchange={(e) => queue.setMusicOnly(e.currentTarget.checked)}
    />
    <span class="label-text text-sm">Music only (skip long videos)</span>
  </label>

  {#if queue.error}
    <div class="alert alert-error text-sm">{queue.error}</div>
  {/if}

  {#if queue.results.length > 0}
    <div class="flex items-center justify-between">
      <span class="text-base-content/60 text-sm">{queue.results.length} results</span>
      <button class="btn btn-sm btn-ghost" onclick={() => queue.enqueueAll()}>
        <PlusCircle class="size-4" /> Add all
      </button>
    </div>

    <ul class="menu bg-base-200 w-full flex-1 flex-nowrap overflow-auto rounded-box p-1">
      {#each queue.results as r (r.id)}
        <li>
          <div class="flex items-center gap-3">
            <div class="min-w-0 flex-1">
              <p class="truncate font-medium">{r.title}</p>
              <p class="text-base-content/60 truncate text-xs">
                {r.uploader} · {formatDuration(r.duration)}
              </p>
            </div>
            <button
              class="btn btn-sm btn-circle btn-ghost"
              aria-label={`Play ${r.title} now`}
              onclick={() => queue.playNow(r)}
            >
              <Play class="size-4" />
            </button>
            <button
              class="btn btn-sm btn-circle btn-ghost"
              aria-label={`Add ${r.title} to queue`}
              onclick={() => queue.enqueue(r)}
            >
              <Plus class="size-4" />
            </button>
          </div>
        </li>
      {/each}
    </ul>
  {:else if !queue.searching}
    <p class="text-base-content/50 m-auto text-sm">
      {#if queue.searched}
        No results found. Try a different search.
      {:else}
        Search for music to add to your queue.
      {/if}
    </p>
  {/if}
</section>
