/**
 * Format a duration in seconds as `m:ss` (or `h:mm:ss` past an hour).
 *
 * Mirrors the TUI's track-time display. Pure + framework-agnostic so it can be
 * unit-tested under the jsdom Vitest project without any DOM.
 *
 * Negative or non-finite inputs clamp to `0:00`.
 */
export function formatDuration(totalSeconds: number): string {
  if (!Number.isFinite(totalSeconds) || totalSeconds < 0) {
    return '0:00';
  }

  const secs = Math.floor(totalSeconds);
  const hours = Math.floor(secs / 3600);
  const minutes = Math.floor((secs % 3600) / 60);
  const seconds = secs % 60;

  const ss = seconds.toString().padStart(2, '0');

  if (hours > 0) {
    const mm = minutes.toString().padStart(2, '0');
    return `${hours}:${mm}:${ss}`;
  }

  return `${minutes}:${ss}`;
}
