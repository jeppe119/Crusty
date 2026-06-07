// Global keyboard shortcuts, mapping the TUI keymap onto the GUI's store
// actions. Pure dispatch logic (testable): `handleKey` takes a minimal event
// shape + a context and returns whether it handled the key (so the caller can
// `preventDefault`). Wiring lives in `+page.svelte`.

import { player } from '$lib/stores/player.svelte';
import { queue } from '$lib/stores/queue.svelte';

/** Volume step sizes (percent). Shift = coarse, matching the TUI. */
const VOLUME_STEP = 1;
const VOLUME_STEP_BIG = 5;
/** Seek step (seconds), matching the player bar + TUI ±10s. */
const SEEK_STEP = 10;

/** Side-effects the handler needs from the page (tab switch, search focus, help). */
export interface KeyContext {
  /** Switch to a tab. */
  setTab: (tab: 'search' | 'queue' | 'history' | 'library') => void;
  /** Focus the search input (after switching to the Search tab). */
  focusSearch: () => void;
  /** Toggle the help overlay. */
  toggleHelp: () => void;
  /** Close the help overlay if open; returns true if it was open. */
  closeHelp: () => boolean;
}

/** Minimal subset of KeyboardEvent we rely on (keeps the unit tests trivial). */
export interface KeyLike {
  key: string;
  shiftKey: boolean;
  ctrlKey: boolean;
  metaKey: boolean;
  altKey: boolean;
  /** The element the event targets — used to skip shortcuts while typing. */
  target: EventTarget | null;
}

/** True if the event originates from a text-entry element (don't hijack typing). */
function isEditable(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  const tag = target.tagName;
  return (
    tag === 'INPUT' ||
    tag === 'TEXTAREA' ||
    tag === 'SELECT' ||
    target.isContentEditable
  );
}

/**
 * True if the target is any interactive element where Space/Arrow keys already
 * have a browser-native or ARIA meaning (button activation, tab navigation).
 * We must NOT hijack those keys there, or we'd break tab switching, button
 * presses, and the ARIA Tabs arrow pattern.
 */
function isInteractiveTarget(target: EventTarget | null): boolean {
  if (isEditable(target)) return true;
  if (!(target instanceof HTMLElement)) return false;
  if (target.tagName === 'BUTTON' || target.tagName === 'A') return true;
  const role = target.getAttribute('role');
  return (
    role !== null &&
    ['button', 'link', 'tab', 'menuitem', 'option', 'combobox'].includes(role)
  );
}

function adjustVolume(delta: number): void {
  const next = Math.max(0, Math.min(100, player.snapshot.volume + delta));
  player.setVolume(next);
}

/**
 * Dispatch a global shortcut. Returns `true` if the key was handled (caller
 * should `preventDefault`). No-op (returns `false`) for unmapped keys or while
 * the user is typing — except `Escape`, which is always allowed through so it
 * can dismiss overlays.
 */
export function handleKey(e: KeyLike, ctx: KeyContext): boolean {
  // Escape works everywhere, but inside a text field let the browser keep its
  // native Escape (clear/blur) — only consume it when it actually closed help.
  if (e.key === 'Escape') {
    const closed = ctx.closeHelp();
    if (closed && isEditable(e.target)) return false;
    return closed;
  }

  // Never claim OS/browser modifier combinations (Ctrl/Cmd/Alt + key).
  if (e.ctrlKey || e.metaKey || e.altKey) return false;

  // Space and Arrows have native button/ARIA-tab semantics on interactive
  // elements — don't hijack them there. Character keys (n/p) only conflict with
  // typing, so they use the narrower text-input guard below.
  const needsInteractiveGuard = e.key === ' ' || e.key.startsWith('Arrow');
  if (needsInteractiveGuard && isInteractiveTarget(e.target)) return false;
  if (!needsInteractiveGuard && isEditable(e.target)) return false;

  switch (e.key) {
    case ' ': // Space — smart play/pause
      void queue.playOrPause();
      return true;
    case 'n':
      void queue.playNext();
      return true;
    case 'p':
      void queue.playPrevious();
      return true;
    case 'ArrowRight':
      player.seekRelative(SEEK_STEP);
      return true;
    case 'ArrowLeft':
      player.seekRelative(-SEEK_STEP);
      return true;
    case 'ArrowUp':
      adjustVolume(e.shiftKey ? VOLUME_STEP_BIG : VOLUME_STEP);
      return true;
    case 'ArrowDown':
      adjustVolume(e.shiftKey ? -VOLUME_STEP_BIG : -VOLUME_STEP);
      return true;
    case '/':
      ctx.setTab('search');
      ctx.focusSearch();
      return true;
    case '?':
      ctx.toggleHelp();
      return true;
    default:
      return false;
  }
}

/** The keybindings, for rendering a help overlay. */
export const SHORTCUTS: { keys: string; action: string }[] = [
  { keys: 'Space', action: 'Play / pause' },
  { keys: 'n', action: 'Next track' },
  { keys: 'p', action: 'Previous track' },
  { keys: '← / →', action: 'Seek ±10s' },
  { keys: '↑ / ↓', action: 'Volume ±1% (Shift: ±5%)' },
  { keys: '/', action: 'Search' },
  { keys: '?', action: 'Toggle this help' },
  { keys: 'Esc', action: 'Close help' },
];
