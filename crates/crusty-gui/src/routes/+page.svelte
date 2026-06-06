<script lang="ts">
  import { MusicalNote, Play } from 'svelte-heros-v2';
  import { formatDuration } from '$lib/format';

  // Phase 3.1 smoke screen: proves the DaisyUI + Tailwind v4 + svelte-heros-v2
  // + Svelte 5 runes stack renders. Real player UI arrives in 3.2/3.3.
  let demoSeconds = $state(125);
</script>

<main class="min-h-screen bg-base-100 text-base-content flex items-center justify-center p-8">
  <div class="card w-96 bg-base-200 shadow-xl">
    <div class="card-body items-center text-center gap-4">
      <MusicalNote class="size-12 text-primary" />
      <h1 class="card-title text-2xl">Crusty</h1>
      <p class="text-base-content/70">Desktop GUI — scaffold online.</p>
      <div class="badge badge-soft badge-primary">{formatDuration(demoSeconds)}</div>
      <div class="card-actions">
        <button class="btn btn-primary gap-2" onclick={() => (demoSeconds += 30)}>
          <Play class="size-5" />
          Tick +30s
        </button>
      </div>
    </div>
  </div>
</main>
