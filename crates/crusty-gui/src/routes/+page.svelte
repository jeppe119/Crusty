<script lang="ts">
  import PlayerBar from '$lib/components/PlayerBar.svelte';
  import Search from '$lib/components/Search.svelte';
  import Queue from '$lib/components/Queue.svelte';
  import History from '$lib/components/History.svelte';
  import Feed from '$lib/components/Feed.svelte';
  import AccountPicker from '$lib/components/AccountPicker.svelte';
  import { tick } from 'svelte';
  import { player } from '$lib/stores/player.svelte';
  import { handleKey, SHORTCUTS, type KeyContext } from '$lib/keyboard';

  type Tab = 'search' | 'queue' | 'history' | 'library';
  const TABS: { id: Tab; label: string }[] = [
    { id: 'search', label: 'Search' },
    { id: 'queue', label: 'Queue' },
    { id: 'history', label: 'History' },
    { id: 'library', label: 'Library' },
  ];
  let tab = $state<Tab>('search');

  /** Switch tabs and move focus to the newly-active tab (ARIA roving tabindex). */
  function selectTab(id: Tab, focus = false): void {
    tab = id;
    if (focus) {
      void tick().then(() => document.getElementById(`tab-${id}`)?.focus());
    }
  }

  /** ArrowLeft/Right move focus+selection between tabs, looping (ARIA pattern). */
  function onTablistKeydown(e: KeyboardEvent): void {
    const idx = TABS.findIndex((t) => t.id === tab);
    if (e.key === 'ArrowRight') {
      e.preventDefault();
      selectTab(TABS[(idx + 1) % TABS.length].id, true);
    } else if (e.key === 'ArrowLeft') {
      e.preventDefault();
      selectTab(TABS[(idx - 1 + TABS.length) % TABS.length].id, true);
    }
  }
  let helpOpen = $state(false);
  let helpDialog = $state<HTMLDialogElement | null>(null);
  /** The element to restore focus to when the help dialog closes. */
  let helpReturnFocus: HTMLElement | null = null;

  // Drive the native <dialog> from `helpOpen`: showModal() gives a browser
  // focus-trap + Esc handling; close() fires its `onclose`.
  $effect(() => {
    if (!helpDialog) return;
    if (helpOpen && !helpDialog.open) helpDialog.showModal();
    else if (!helpOpen && helpDialog.open) helpDialog.close();
  });

  function openHelp(): void {
    helpReturnFocus = document.activeElement as HTMLElement | null;
    helpOpen = true;
  }
  function closeHelpAndRestore(): void {
    helpOpen = false;
    helpReturnFocus?.focus();
    helpReturnFocus = null;
  }

  // Wire the engine bridge once the webview is up; tear down on unmount/HMR so
  // a re-created store singleton can cleanly re-register its listeners.
  $effect(() => {
    void player.init();
    return () => player.dispose();
  });

  const keyContext: KeyContext = {
    setTab: (t) => (tab = t),
    focusSearch: () => {
      // Wait for the Search panel to render after the tab switch, then focus.
      void tick().then(() => {
        (document.getElementById('search-input') as HTMLInputElement | null)?.focus();
      });
    },
    toggleHelp: () => {
      if (helpOpen) closeHelpAndRestore();
      else openHelp();
    },
    closeHelp: () => {
      if (!helpOpen) return false;
      closeHelpAndRestore();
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
      onclick={openHelp}
    >
      ?
    </button>
    <AccountPicker />
  </header>

  <!-- tabindex=-1: the tablist isn't a tab stop itself (roving tabindex lives on
       the tab buttons); the handler catches Arrow keys bubbling from them. -->
  <div
    role="tablist"
    tabindex={-1}
    class="tabs tabs-bordered px-4 pt-2"
    onkeydown={onTablistKeydown}
  >
    {#each TABS as t (t.id)}
      <button
        role="tab"
        id="tab-{t.id}"
        aria-selected={tab === t.id}
        aria-controls="panel-{t.id}"
        tabindex={tab === t.id ? 0 : -1}
        class="tab"
        class:tab-active={tab === t.id}
        onclick={() => selectTab(t.id)}>{t.label}</button
      >
    {/each}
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
    {:else if tab === 'history'}
      <div role="tabpanel" tabindex="-1" id="panel-history" aria-labelledby="tab-history" class="h-full">
        <History />
      </div>
    {:else}
      <div role="tabpanel" tabindex="-1" id="panel-library" aria-labelledby="tab-library" class="h-full">
        <Feed />
      </div>
    {/if}
  </main>

  <PlayerBar />
</div>

<!-- Keyboard shortcuts overlay: a native <dialog> for a browser-provided focus
     trap + Esc handling. `helpOpen` drives showModal/close; closing always goes
     through closeHelpAndRestore to return focus to the trigger. -->
<dialog
  class="modal"
  aria-labelledby="shortcuts-heading"
  bind:this={helpDialog}
  onclose={() => {
    if (helpOpen) closeHelpAndRestore();
  }}
>
  <div class="modal-box max-w-sm">
    <h3 id="shortcuts-heading" class="mb-3 text-lg font-bold">Keyboard shortcuts</h3>
    <ul class="flex flex-col gap-1">
      {#each SHORTCUTS as s (s.keys)}
        <li class="flex items-center justify-between gap-4 text-sm">
          <kbd class="kbd kbd-sm">{s.keys}</kbd>
          <span class="text-base-content/70">{s.action}</span>
        </li>
      {/each}
    </ul>
    <div class="modal-action">
      <button class="btn btn-sm" onclick={closeHelpAndRestore}>Close</button>
    </div>
  </div>
  <form method="dialog" class="modal-backdrop">
    <button aria-label="Close shortcuts">close</button>
  </form>
</dialog>
