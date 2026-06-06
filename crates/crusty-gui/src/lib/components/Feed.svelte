<script lang="ts">
  import { ArrowPath, ChevronDown, ChevronRight, Plus, PlusCircle } from 'svelte-heros-v2';
  import { auth } from '$lib/stores/auth.svelte';
  import { feed } from '$lib/stores/feed.svelte';
  import { queue } from '$lib/stores/queue.svelte';
  import { formatDuration } from '$lib/format';
  import type { FeedTrack } from '$lib/types';

  // Add an expanded playlist's tracks to the queue.
  function enqueueFeedTrack(t: FeedTrack): void {
    void queue.enqueue({
      id: t.video_id,
      title: t.title,
      duration: t.duration,
      uploader: t.uploader,
      thumbnail: null,
      url: t.url,
    });
  }

  // Add a whole playlist to the queue, then refresh the queue view.
  async function addAll(url: string): Promise<void> {
    await feed.addPlaylistToQueue(url);
    await queue.refresh();
  }
</script>

<section class="flex h-full flex-col gap-3">
  <div class="flex items-center justify-between">
    <h2 class="font-semibold">Your Library</h2>
    <button
      class="btn btn-sm btn-ghost"
      disabled={!auth.isAuthenticated || feed.loading}
      onclick={() => feed.load()}
    >
      {#if feed.loading}
        <span class="loading loading-spinner loading-sm"></span>
      {:else}
        <ArrowPath class="size-4" />
      {/if}
      Refresh
    </button>
  </div>

  {#if !auth.isAuthenticated}
    <p class="text-base-content/60 m-auto text-sm">Select an account to load your library.</p>
  {:else if feed.error}
    <div class="alert alert-error text-sm">{feed.error}</div>
  {:else if feed.sections.length === 0 && !feed.loading}
    <p class="text-base-content/50 m-auto text-sm">No playlists loaded. Hit Refresh.</p>
  {:else}
    <div class="flex-1 overflow-auto">
      {#each feed.sections as section (section.title)}
        <h3 class="text-base-content/70 mt-2 mb-1 text-xs font-semibold uppercase tracking-wide">
          {section.title}
        </h3>
        <ul class="menu bg-base-200 w-full rounded-box p-1">
          {#each section.items as pl (pl.id)}
            <li>
              <!-- Row holds two sibling buttons (expand + add-all); not nested,
                   so it stays valid/accessible. `false` disables menu hover. -->
              <div class="flex items-center gap-1 p-0">
                <button
                  class="flex flex-1 items-center gap-2"
                  aria-expanded={feed.expandedUrl === pl.url}
                  onclick={() => feed.expand(pl.url)}
                >
                  {#if feed.expandedUrl === pl.url}
                    <ChevronDown class="size-4 shrink-0" />
                  {:else}
                    <ChevronRight class="size-4 shrink-0" />
                  {/if}
                  <span class="min-w-0 flex-1 truncate text-left">{pl.title}</span>
                  {#if pl.track_count_estimate > 0}
                    <span class="badge badge-ghost badge-sm">{pl.track_count_estimate}</span>
                  {/if}
                </button>
                <button
                  class="btn btn-xs btn-circle btn-ghost"
                  aria-label="Add whole playlist to queue"
                  onclick={() => addAll(pl.url)}
                >
                  <PlusCircle class="size-4" />
                </button>
              </div>

              {#if feed.expandedUrl === pl.url}
                <ul>
                  {#if feed.expanding}
                    <li class="flex justify-center p-2">
                      <span class="loading loading-spinner loading-sm"></span>
                    </li>
                  {:else}
                    {#each feed.expandedTracks as t (t.video_id)}
                      <li>
                        <div class="flex items-center gap-2">
                          <div class="min-w-0 flex-1">
                            <p class="truncate text-sm">{t.title}</p>
                            <p class="text-base-content/50 truncate text-xs">
                              {t.uploader} · {formatDuration(t.duration)}
                            </p>
                          </div>
                          <button
                            class="btn btn-xs btn-circle btn-ghost"
                            aria-label="Add to queue"
                            onclick={() => enqueueFeedTrack(t)}
                          >
                            <Plus class="size-4" />
                          </button>
                        </div>
                      </li>
                    {/each}
                  {/if}
                </ul>
              {/if}
            </li>
          {/each}
        </ul>
      {/each}
    </div>
  {/if}
</section>
