<script lang="ts">
  import PlayerBar from '$lib/components/PlayerBar.svelte';
  import Search from '$lib/components/Search.svelte';
  import Queue from '$lib/components/Queue.svelte';
  import Feed from '$lib/components/Feed.svelte';
  import AccountPicker from '$lib/components/AccountPicker.svelte';
  import { player } from '$lib/stores/player.svelte';
  import { handleKey, SHORTCUTS, type KeyContext } from '$lib/keyboard';

  type Tab = 'search' | 'queue' | 'library';
  let tab = $state<Tab>('search');
  let helpOpen = $state(false);

  // Wire the engine bridge once the webview is up; tear down on unmount/HMR so
  // a re-created store singleton can cleanly re-register its listeners.
  $effect(() => {
    void player.init();
    return () => player.dispose();
  });

  const keyContext: KeyContext = {
    setTab: (t) => (tab = t),
    focusSearch: () => {
      // The Search panel is now visible; focus its input on the next tick.
      queueMicrotask(() => document.getElementById('search-input')?.focus());
    },
    toggleHelp: () => (helpOpen = !helpOpen),
    closeHelp: () => {
      if (!helpOpen) return false;
      helpOpen = false;
      return true;
    },
  };

  function onKeydown(e: KeyboardEvent) {
    if (handleKey(e, keyContext)) e.preventDefault();
  }
</script>

<svelte:window onkeydown={onKeydown} />

<div class="bg-base-100 text-base-content flex h-screen flex-col">
  <header class="navbar bg-base-200 min-h-12 px-4 shadow-sm">
    <div class="flex-1">
      <span class="text-lg font-bold">Crusty</span>
    </div>
    <button
      class="btn btn-sm btn-ghost btn-circle"
      aria-label="Keyboard shortcuts"
      onclick={() => (helpOpen = true)}
    >
      ?
    </button>
    <AccountPicker />
  </header>

  <div role="tablist" class="tabs tabs-bordered px-4 pt-2">
    <button
      role="tab"
      id="tab-search"
      aria-selected={tab === 'search'}
      aria-controls="panel-search"
      class="tab"
      class:tab-active={tab === 'search'}
      onclick={() => (tab = 'search')}>Search</button
    >
    <button
      role="tab"
      id="tab-queue"
      aria-selected={tab === 'queue'}
      aria-controls="panel-queue"
      class="tab"
      class:tab-active={tab === 'queue'}
      onclick={() => (tab = 'queue')}>Queue</button
    >
    <button
      role="tab"
      id="tab-library"
      aria-selected={tab === 'library'}
      aria-controls="panel-library"
      class="tab"
      class:tab-active={tab === 'library'}
      onclick={() => (tab = 'library')}>Library</button
    >
  </div>

  <main class="min-h-0 flex-1 overflow-hidden p-4">
    {#if player.lastError}
      <div class="alert alert-error mb-3 text-sm">{player.lastError}</div>
    {/if}

    {#if tab === 'search'}
      <div role="tabpanel" tabindex="-1" id="panel-search" aria-labelledby="tab-search" class="h-full">
        <Search />
      </div>
    {:else if tab === 'queue'}
      <div role="tabpanel" tabindex="-1" id="panel-queue" aria-labelledby="tab-queue" class="h-full">
        <Queue />
      </div>
    {:else}
      <div role="tabpanel" tabindex="-1" id="panel-library" aria-labelledby="tab-library" class="h-full">
        <Feed />
      </div>
    {/if}
  </main>

  <PlayerBar />
</div>

{#if helpOpen}
  <!-- Keyboard shortcuts overlay -->
  <div
    class="modal modal-open"
    role="dialog"
    aria-modal="true"
    aria-label="Keyboard shortcuts"
  >
    <div class="modal-box max-w-sm">
      <h3 class="mb-3 text-lg font-bold">Keyboard shortcuts</h3>
      <ul class="flex flex-col gap-1">
        {#each SHORTCUTS as s (s.keys)}
          <li class="flex items-center justify-between gap-4 text-sm">
            <kbd class="kbd kbd-sm">{s.keys}</kbd>
            <span class="text-base-content/70">{s.action}</span>
          </li>
        {/each}
      </ul>
      <div class="modal-action">
        <button class="btn btn-sm" onclick={() => (helpOpen = false)}>Close</button>
      </div>
    </div>
    <button
      class="modal-backdrop"
      aria-label="Close shortcuts"
      onclick={() => (helpOpen = false)}
    ></button>
  </div>
{/if}
