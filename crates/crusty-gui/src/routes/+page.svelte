<script lang="ts">
  import { MusicalNote } from 'svelte-heros-v2';
  import PlayerBar from '$lib/components/PlayerBar.svelte';
  import { player } from '$lib/stores/player.svelte';

  // Wire the engine bridge once the webview is up; tear down on unmount/HMR so
  // a re-created store singleton can cleanly re-register its listeners.
  $effect(() => {
    void player.init();
    return () => player.dispose();
  });
</script>

<div class="bg-base-100 text-base-content flex h-screen flex-col">
  <main class="flex flex-1 items-center justify-center overflow-auto p-8">
    <div class="card bg-base-200 w-96 shadow-xl">
      <div class="card-body items-center gap-4 text-center">
        <MusicalNote class="text-primary size-12" />
        <h1 class="card-title text-2xl">Crusty</h1>
        <p class="text-base-content/70">Audio bridge online. Use the player bar below.</p>
        {#if player.lastError}
          <div class="alert alert-error text-sm">{player.lastError}</div>
        {/if}
      </div>
    </div>
  </main>

  <PlayerBar />
</div>
