import { beforeEach, describe, expect, it, vi } from 'vitest';

// Mock the store singletons the handler dispatches to. `vi.hoisted` lets the
// mock objects exist before the hoisted vi.mock factories reference them.
const { playerMock, queueMock } = vi.hoisted(() => ({
  playerMock: {
    snapshot: { volume: 50 },
    seekRelative: vi.fn(),
    setVolume: vi.fn(),
    togglePause: vi.fn(),
  },
  queueMock: {
    playOrPause: vi.fn(),
    playNext: vi.fn(),
    playPrevious: vi.fn(),
    search: vi.fn(),
  },
}));
vi.mock('$lib/stores/player.svelte', () => ({ player: playerMock }));
vi.mock('$lib/stores/queue.svelte', () => ({ queue: queueMock }));

import { handleKey, type KeyContext, type KeyLike } from './keyboard';

function key(k: string, opts: Partial<KeyLike> = {}): KeyLike {
  return {
    key: k,
    shiftKey: false,
    ctrlKey: false,
    metaKey: false,
    altKey: false,
    target: null,
    ...opts,
  };
}

function makeCtx(): KeyContext & { _help: boolean } {
  const ctx = {
    _help: false,
    setTab: vi.fn(),
    focusSearch: vi.fn(),
    toggleHelp: vi.fn(function (this: { _help: boolean }) {}),
    closeHelp: vi.fn(),
  } as unknown as KeyContext & { _help: boolean };
  return ctx;
}

beforeEach(() => {
  vi.clearAllMocks();
  playerMock.snapshot.volume = 50;
});

describe('handleKey transport', () => {
  it('Space triggers smart play/pause', () => {
    const ctx = makeCtx();
    expect(handleKey(key(' '), ctx)).toBe(true);
    expect(queueMock.playOrPause).toHaveBeenCalledOnce();
  });

  it('n / p trigger next / previous', () => {
    const ctx = makeCtx();
    handleKey(key('n'), ctx);
    handleKey(key('p'), ctx);
    expect(queueMock.playNext).toHaveBeenCalledOnce();
    expect(queueMock.playPrevious).toHaveBeenCalledOnce();
  });

  it('arrows seek ±10s', () => {
    const ctx = makeCtx();
    handleKey(key('ArrowRight'), ctx);
    handleKey(key('ArrowLeft'), ctx);
    expect(playerMock.seekRelative).toHaveBeenNthCalledWith(1, 10);
    expect(playerMock.seekRelative).toHaveBeenNthCalledWith(2, -10);
  });
});

describe('handleKey volume', () => {
  it('ArrowUp/Down adjust by 1, clamped 0..100', () => {
    const ctx = makeCtx();
    handleKey(key('ArrowUp'), ctx);
    expect(playerMock.setVolume).toHaveBeenLastCalledWith(51);
    handleKey(key('ArrowDown'), ctx);
    expect(playerMock.setVolume).toHaveBeenLastCalledWith(49);
  });

  it('Shift makes the step ±5', () => {
    const ctx = makeCtx();
    handleKey(key('ArrowUp', { shiftKey: true }), ctx);
    expect(playerMock.setVolume).toHaveBeenLastCalledWith(55);
  });

  it('clamps at the ceiling', () => {
    playerMock.snapshot.volume = 98;
    const ctx = makeCtx();
    handleKey(key('ArrowUp', { shiftKey: true }), ctx);
    expect(playerMock.setVolume).toHaveBeenLastCalledWith(100);
  });
});

describe('handleKey context actions', () => {
  it('/ switches to search and focuses it', () => {
    const ctx = makeCtx();
    expect(handleKey(key('/'), ctx)).toBe(true);
    expect(ctx.setTab).toHaveBeenCalledWith('search');
    expect(ctx.focusSearch).toHaveBeenCalledOnce();
  });

  it('? toggles help', () => {
    const ctx = makeCtx();
    handleKey(key('?'), ctx);
    expect(ctx.toggleHelp).toHaveBeenCalledOnce();
  });

  it('Escape delegates to closeHelp and reflects its result', () => {
    const ctx = makeCtx();
    (ctx.closeHelp as ReturnType<typeof vi.fn>).mockReturnValue(true);
    expect(handleKey(key('Escape'), ctx)).toBe(true);
    (ctx.closeHelp as ReturnType<typeof vi.fn>).mockReturnValue(false);
    expect(handleKey(key('Escape'), ctx)).toBe(false);
  });
});

describe('handleKey ignores typing', () => {
  it('does nothing when focus is in an input (except Escape)', () => {
    const ctx = makeCtx();
    const input = document.createElement('input');
    expect(handleKey(key(' ', { target: input }), ctx)).toBe(false);
    expect(queueMock.playOrPause).not.toHaveBeenCalled();
  });

  it('returns false for unmapped keys', () => {
    const ctx = makeCtx();
    expect(handleKey(key('z'), ctx)).toBe(false);
  });
});

describe('handleKey interactive-target guard', () => {
  it('does not hijack Space on a focused button', () => {
    const ctx = makeCtx();
    const btn = document.createElement('button');
    expect(handleKey(key(' ', { target: btn }), ctx)).toBe(false);
    expect(queueMock.playOrPause).not.toHaveBeenCalled();
  });

  it('does not hijack Arrows on a role=tab element', () => {
    const ctx = makeCtx();
    const tab = document.createElement('div');
    tab.setAttribute('role', 'tab');
    expect(handleKey(key('ArrowRight', { target: tab }), ctx)).toBe(false);
    expect(playerMock.seekRelative).not.toHaveBeenCalled();
  });

  it('still allows n/p on a focused button (no native conflict)', () => {
    const ctx = makeCtx();
    const btn = document.createElement('button');
    expect(handleKey(key('n', { target: btn }), ctx)).toBe(true);
    expect(queueMock.playNext).toHaveBeenCalledOnce();
  });
});

describe('handleKey modifier guard', () => {
  it('ignores Ctrl/Cmd/Alt combinations', () => {
    const ctx = makeCtx();
    expect(handleKey(key('n', { ctrlKey: true }), ctx)).toBe(false);
    expect(handleKey(key('ArrowRight', { metaKey: true }), ctx)).toBe(false);
    expect(handleKey(key(' ', { altKey: true }), ctx)).toBe(false);
    expect(queueMock.playNext).not.toHaveBeenCalled();
    expect(playerMock.seekRelative).not.toHaveBeenCalled();
  });
});

describe('handleKey Escape in input', () => {
  it('does not preventDefault for Escape inside a text field even if it closed help', () => {
    const ctx = makeCtx();
    (ctx.closeHelp as ReturnType<typeof vi.fn>).mockReturnValue(true);
    const input = document.createElement('input');
    // closeHelp ran, but we let the browser keep native Escape in the field.
    expect(handleKey(key('Escape', { target: input }), ctx)).toBe(false);
    expect(ctx.closeHelp).toHaveBeenCalledOnce();
  });
});
