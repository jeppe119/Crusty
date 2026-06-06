// Auth store — Svelte 5 runes class wrapping the browser-account commands.
// A single shared instance is exported.
//
// Authentication is cookie-based: the user selects a detected browser profile
// and yt-dlp reads that browser's YouTube cookies at fetch time. We only ever
// handle account *descriptors* (browser + profile), never cookie values.

import { invokeCommand, errorMessage, NotInTauriError } from '$lib/ipc';
import type { BrowserAccount } from '$lib/types';

class AuthStore {
  accounts = $state<BrowserAccount[]>([]);
  current = $state<BrowserAccount | null>(null);
  loading = $state(false);
  error = $state<string | null>(null);

  #initialized = false;

  get isAuthenticated(): boolean {
    return this.current !== null;
  }

  /**
   * Load the detected accounts + the currently selected one. Idempotent: a
   * second call is a no-op (matches the player store's `init` guard).
   */
  async init(): Promise<void> {
    if (this.#initialized) return;
    this.#initialized = true;

    this.loading = true;
    this.error = null;
    try {
      // Fetch together so the UI never shows a half-loaded (current set but
      // accounts empty) contradictory state.
      const [current, accounts] = await Promise.all([
        invokeCommand<BrowserAccount | null>('current_account'),
        invokeCommand<BrowserAccount[]>('list_accounts'),
      ]);
      this.current = current;
      this.accounts = accounts;
    } catch (err) {
      if (!(err instanceof NotInTauriError)) this.error = errorMessage(err);
    } finally {
      this.loading = false;
    }
  }

  /** Select an account: persist it and push its cookies into the backend. */
  async select(account: BrowserAccount): Promise<void> {
    await this.#run(async () => {
      await invokeCommand<void>('select_account', { account });
      this.current = account;
    });
  }

  /** Sign out: clear the selection and drop the backend cookie config. */
  async signOut(): Promise<void> {
    await this.#run(async () => {
      await invokeCommand<void>('sign_out');
      this.current = null;
    });
  }

  async #run(fn: () => Promise<void>): Promise<void> {
    this.error = null;
    try {
      await fn();
    } catch (err) {
      if (!(err instanceof NotInTauriError)) this.error = errorMessage(err);
    }
  }
}

export const auth = new AuthStore();
