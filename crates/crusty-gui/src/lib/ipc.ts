// Typed Tauri command invocation helper for data-returning commands.
//
// Unlike the player store's fire-and-forget transport calls, search/feed/auth
// commands return values and can fail meaningfully (no account, expired
// cookies, network). This helper preserves the error so callers can surface it,
// while still being import-safe outside a Tauri webview (Vitest/SSR).

/** Error thrown when a command is invoked outside a Tauri webview. */
export class NotInTauriError extends Error {
  constructor() {
    super('Not running inside a Tauri webview');
    this.name = 'NotInTauriError';
  }
}

/**
 * Invoke a Tauri command and return its deserialized result.
 *
 * @throws NotInTauriError when not running inside Tauri.
 * @throws the backend error string when the command returns `Err`.
 */
export async function invokeCommand<T>(
  cmd: string,
  args?: Record<string, unknown>,
): Promise<T> {
  let invoke: typeof import('@tauri-apps/api/core').invoke;
  try {
    ({ invoke } = await import('@tauri-apps/api/core'));
  } catch {
    throw new NotInTauriError();
  }
  return invoke<T>(cmd, args);
}

/** Normalize an unknown thrown value into a display string. */
export function errorMessage(err: unknown): string {
  if (err instanceof Error) return err.message;
  if (typeof err === 'string') return err;
  return 'Something went wrong';
}
