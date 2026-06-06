<script lang="ts">
  import { UserCircle, ArrowRightOnRectangle, CheckCircle } from 'svelte-heros-v2';
  import { auth } from '$lib/stores/auth.svelte';
  import type { BrowserAccount } from '$lib/types';

  $effect(() => {
    void auth.init();
  });

  function isSelected(a: BrowserAccount): boolean {
    return auth.current?.browser === a.browser && auth.current?.profile === a.profile;
  }

  const label = $derived(auth.current ? auth.current.display_name : 'Sign in');
</script>

<div class="dropdown dropdown-end">
  <!--
    DaisyUI v5 CSS-only dropdown (:focus-within). Trade-off: the trigger can't
    reflect open state via `aria-expanded`, and there's no Escape-to-close (both
    logged in TECH_DEBT). `aria-haspopup` at least announces that it opens a menu.
  -->
  <button
    tabindex="0"
    class="btn btn-sm btn-ghost gap-2"
    aria-label="Account menu"
    aria-haspopup="true"
  >
    <UserCircle class="size-5" />
    <span class="max-w-32 truncate">{label}</span>
  </button>

  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <div
    tabindex="0"
    class="dropdown-content bg-base-200 rounded-box z-10 mt-2 w-72 p-3 shadow-xl"
  >
    <div class="mb-2 flex items-center justify-between">
      <span class="text-sm font-semibold">Account</span>
      {#if auth.isAuthenticated}
        <button class="btn btn-xs btn-ghost" onclick={() => auth.signOut()}>
          <ArrowRightOnRectangle class="size-4" /> Sign out
        </button>
      {/if}
    </div>

    {#if auth.error}
      <div class="alert alert-error mb-2 text-xs">{auth.error}</div>
    {/if}

    {#if auth.loading}
      <div class="flex justify-center p-3">
        <span class="loading loading-spinner"></span>
      </div>
    {:else if auth.accounts.length === 0}
      <p class="text-base-content/60 text-xs">
        No browser accounts detected. Sign in to YouTube in Chrome, Firefox, or Zen, then reopen
        Crusty.
      </p>
    {:else}
      <ul class="menu w-full p-0">
        {#each auth.accounts as a (a.browser + '-' + a.profile)}
          <li>
            <button class="flex items-center gap-3" onclick={() => auth.select(a)}>
              <div class="min-w-0 flex-1 text-left">
                <p class="truncate text-sm font-medium">{a.display_name}</p>
                <p class="text-base-content/60 truncate text-xs capitalize">
                  {a.browser} · {a.profile}
                </p>
              </div>
              {#if isSelected(a)}
                <CheckCircle class="text-success size-5 shrink-0" />
              {/if}
            </button>
          </li>
        {/each}
      </ul>
    {/if}
  </div>
</div>
