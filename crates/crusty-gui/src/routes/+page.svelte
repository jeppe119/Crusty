<script lang="ts">
  import PlayerBar from '$lib/components/PlayerBar.svelte';
  import Search from '$lib/components/Search.svelte';
  import Queue from '$lib/components/Queue.svelte';
  import Feed from '$lib/components/Feed.svelte';
  import AccountPicker from '$lib/components/AccountPicker.svelte';
  import { player } from '$lib/stores/player.svelte';

  type Tab = 'search' | 'queue' | 'library';
  let tab = $state<Tab>('search');

  // Wire the engine bridge once the webview is up; tear down on unmount/HMR so
  // a re-created store singleton can cleanly re-register its listeners.
  $effect(() => {
    void player.init();
    return () => player.dispose();
  });
</script>

<div class="bg-base-100 text-base-content flex h-screen flex-col">
  <header class="navbar bg-base-200 min-h-12 px-4 shadow-sm">
    <div class="flex-1">
      <span class="text-lg font-bold">Crusty</span>
    </div>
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
