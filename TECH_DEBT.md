# Tech Debt

Non-blocking items logged during the `crusty-core` extraction (see
`CRUSTY_CORE_EXTRACTION_PLAN.md`). CRITICAL/HIGH findings were fixed in-phase;
the items below are MEDIUM/LOW and deferred.

## From the Phase F `rust-reviewer` pass (engine + TUI rewire)

- **[MEDIUM] Typed errors instead of `String`** — `crusty-core` engine surfaces
  decode/open failures as `String` (`AudioEvent::LoadError(String)`,
  `decode_from_file -> Result<_, String>`). For a foundational library, a
  `thiserror` enum would let non-TUI consumers (GUI/MPRIS) branch on cause.
  Acceptable for now since these are user-facing messages.
  `crates/crusty-core/src/engine/{handle.rs,snapshot.rs}`.

- **[LOW] Store `PathBuf`, not `String`, for the current file** — the backward-seek
  reload path round-trips `path.to_string_lossy()` → `PathBuf::from`, which would
  corrupt non-UTF-8 paths. Temp download files are ASCII, so not hit in practice.
  `crates/crusty-core/src/engine/handle.rs` (`current_file_path`).

- **[LOW] Seek-while-paused position drift** — recomputing `start_time` from
  `Instant::now()` during a seek while paused ignores the active `pause_time`,
  causing sub-tick drift that self-corrects on resume. Cosmetic.
  `crates/crusty-core/src/engine/handle.rs` (`seek_to`).

- **[LOW] Device-sink leak is per-engine, not per-process** — `std::mem::forget`
  on the device sink is correct/bounded for the app (one engine per process), but
  the unit tests construct ~8 engines, each leaking a sink on machines with a real
  audio device (harmless in headless CI). Consider documenting the "one engine per
  process" caller contract more prominently or guarding tests.
  `crates/crusty-core/src/engine/handle.rs`.

- **[LOW] Headless play gives no feedback** — in headless mode (`player == None`),
  `Play` is silently ignored and `DeviceUnavailable` only fires once at startup.
  Pressing Play later produces no signal. Minor UX.
  `crates/crusty-core/src/engine/handle.rs` (`load_and_play`).

- **[LOW] Optimistic snapshot mutation in the TUI** — `volume_up/down` write
  `self.snapshot.volume` directly (a cache that is wholesale-replaced each frame)
  for responsive repeat-presses; `position_secs` is not optimistically updated, so
  the "+10s" seek status text can differ from the bar for one frame. Works as
  intended; mild smell. `crates/crusty-tui/src/ui/playback.rs`.

## Pre-existing clippy lints (carried over, not introduced by the refactor)

- **[LOW] `% 4 == 0` → `is_multiple_of`** — clippy suggests `.is_multiple_of(4)`.
  Pre-existing animation-frame code; left as-is to keep the refactor scope clean.
  `crates/crusty-tui/src/ui/app.rs` (animation tick).

## From the Phase 3.0 `rust-reviewer` pass (crusty-yt extraction)

All findings MEDIUM/LOW (no CRITICAL/HIGH). The crate is a near-verbatim move of
previously-reviewed code; deferred to avoid changing frozen behavior/data shapes
mid-extraction. See `CRUSTY_GUI_IMPLEMENTATION_PLAN.md` §3.0.

- **[MEDIUM] Inconsistent `sanitize_text` coverage across fetchers** — `feed.rs`
  strips C0/C1 escapes from all yt-dlp-derived strings (terminal-escape injection
  guard for the ratatui renderer), but the sibling fetchers do not:
  `playlist.rs` (`Track`/`MixPlaylist` title/uploader/url) and `extractor.rs`
  (`VideoInfo` title/uploader/thumbnail). Pre-existing (verbatim move), not a
  regression; TUI-only impact (Tauri GUI is escape-immune). Fix: hoist
  `sanitize_text` to a shared `util` mod and apply in all fetchers.
  `crates/crusty-yt/src/{playlist.rs,extractor.rs}`.

- **[MEDIUM] Stringly-typed errors on the shared-lib boundary** — `extractor::search`
  and `playlist::fetch_*` return `Result<_, String>`. Now a library public API;
  `feed::FeedError` (thiserror) is the right pattern. Introduce `ExtractError`/
  `PlaylistError` so non-TUI consumers can branch on cause.
  `crates/crusty-yt/src/{extractor.rs,playlist.rs}`.

- **[MEDIUM] Missing `///` item docs on new public API surface** — several newly
  `pub` items use `//` banners or none (`VideoInfo`, `YouTubeExtractor::{new,search}`,
  `BrowserAccount`, `BrowserAuth` methods, `MixPlaylist`). Convert to rustdoc `///`.
  `crates/crusty-yt/src/{extractor.rs,browser_auth.rs,model.rs}`.

- **[LOW] `set_permissions(0o600)` failure swallowed** — `browser_auth.rs` writes
  `selected_account.json` then tightens perms with `let _ = set_permissions(...)`;
  if the tighten fails the file stays at umask default. Low sensitivity; consider
  `eprintln!`-logging the error. `crates/crusty-yt/src/browser_auth.rs`.

- **[LOW] `for i in 1..10` profile-scan magic bound** — Chrome/Chromium profile
  detection misses "Profile 10+". Extract a named const or scan until first gap.
  `crates/crusty-yt/src/browser_auth.rs`.

- **[LOW] `FeedError::user_message()` redundant with `Display`** — returns
  `self.to_string()`. Keep only as a deliberate stable façade; otherwise drop.
  `crates/crusty-yt/src/feed.rs`.

- **[LOW] `#[allow(dead_code)]` on `group_into_sections` lacks justification** —
  test-only now that `fetch_library_playlists` does its own splitting. Add a
  comment or gate behind `#[cfg(test)]`. `crates/crusty-yt/src/feed.rs`.

- **[LOW] `playlist.rs` synthesised URL skips `is_safe_playlist_id` guard** that
  `feed.rs::parse_entries` applies. yt-dlp-sourced so low risk; align for
  consistency. `crates/crusty-yt/src/playlist.rs`.

- **[LOW] Redundant case-handling** — `title.contains("Mix") || title.contains("mix")`
  → `title.to_lowercase().contains("mix")` (matches `classify` style).
  `crates/crusty-yt/src/playlist.rs`.

- **[LOW] Non-uniform crate-root re-exports** — `playlist::*` fns re-exported at
  crate root but `feed::*` fns are not (reached via `crusty_yt::feed::*`). Tighten
  for a uniform root API. `crates/crusty-yt/src/lib.rs`.

## From the Phase 3.2 reviews (GUI audio bridge — rust-reviewer + frontend-reviewer)

CRITICAL/HIGH fixed in-phase (`$effect` cleanup; transport `aria-label`s; dev-mode
invoke logging; `device-unavailable`→`lastError`). Deferred MEDIUM/LOW below.

- **[MEDIUM] Volume IPC not debounced** — `PlayerBar` `oninput`→`setVolume`→`invoke('set_volume')`
  fires per input event (≈100/s on fast drags). The optimistic `$state` update should
  stay immediate; only the `invoke` should be debounced (~50ms) inside `setVolume`.
  `crates/crusty-gui/src/lib/{components/PlayerBar.svelte,stores/player.svelte.ts}`.

- **[MEDIUM] Seek slider snap-back after commit** — `onSeekCommit` sets `seeking=null`
  before the backend snapshot confirms, so the thumb briefly jumps to the stale
  position. Hold a `pendingSeek` until the next snapshot supersedes it (clear via a
  `$effect` tracking `position_secs` when not dragging). `PlayerBar.svelte`.

- **[MEDIUM] Unvalidated IPC snapshot payload** — `listen<Snapshot>('snapshot')` assigns
  raw JSON to typed `$state` with no runtime shape check; a Rust DTO drift yields a
  partial object + silent `NaN` in derived getters. Add a minimal guard (or Zod
  `safeParse`). `crates/crusty-gui/src/lib/stores/player.svelte.ts`.

- **[MEDIUM] Initial snapshot emit in `setup` is dropped** — `lib.rs` emits the first
  snapshot before the webview's `listen` exists, so it lands in the void; first paint
  is actually guaranteed by `get_snapshot`. Either drop the emit (rely on get_snapshot)
  or add a frontend `ready` event the backend replies to. `crates/crusty-gui/src-tauri/src/lib.rs`.

- **[LOW] Swallowed emit failures (backend)** — snapshot + `audio-event` emits use
  `let _ = ...`; for discrete events (esp. `LoadError`) a failed emit silently loses a
  user-facing error. Add a `debug!` on the event-emit failure path.
  `crates/crusty-gui/src-tauri/src/lib.rs`.

- **[LOW] `lastError` never auto-clears** — once a `load-error`/`device-unavailable`
  sets it, the alert persists across tracks. Clear on next healthy snapshot or add a
  dismiss button. `crates/crusty-gui/src/routes/+page.svelte`.

## From the Phase 3.3a `rust-reviewer` pass (playback orchestrator wiring)

- **[LOW] Silent mutex poison recovery** — `with_playback` recovers a poisoned
  controller lock via `unwrap_or_else(|e| e.into_inner())` (correct for liveness),
  but swallows the fact a panic occurred. Add a log on the recovery branch once
  crusty-gui gains a logging dep (no `tracing` dep today).
  `crates/crusty-gui/src-tauri/src/state.rs` (`with_playback`).

- **[LOW] Redundant `PersistenceService::new()` per cache write** — the download
  poller constructs a fresh `PersistenceService` on every dirty-cache flush instead
  of reusing the controller's instance. Correct (only the poller writes the cache
  file) but wasteful; runs off-thread in `spawn_blocking` so impact is negligible.
  `crates/crusty-gui/src-tauri/src/lib.rs` (`spawn_download_poller`).

- **[LOW] One completion drained per 100ms poll tick** — `poll_downloads` handles a
  single `poll_completion()` result per tick (≤10/s). If several downloads finish in
  one window they drain at 1/tick. Latency-only, not correctness. Consider a
  `while let Some(..)` drain loop if burst-completion latency ever matters.
  `crates/crusty-gui/src-tauri/src/playback.rs` (`poll_downloads`).

- **[LOW] Poller cadence pauses during cache write** — `spawn_blocking(...).await` in
  the poll loop means the 100ms cadence stalls while the cache file is written.
  Harmless for a warm-start hint. `crates/crusty-gui/src-tauri/src/lib.rs`.

## From the Phase 3.3b reviews (command layer: security + rust)

- **[MEDIUM] Unsanitized yt-dlp metadata returned to webview** — `VideoInfo.title`
  /`uploader` come straight from yt-dlp JSON without `sanitize_text` (unlike
  `feed.rs`), and flow to the UI via `search` → `get_queue`. Stored-XSS risk *iff*
  the frontend ever raw-renders them (`{@html}`). Mitigated now by (a) a strict CSP
  in `tauri.conf.json` (`script-src 'self'`) and (b) Svelte text-binding escaping by
  default. Defense-in-depth follow-up: sanitize in `crusty-yt` extractor to match the
  feed path. `crates/crusty-yt/src/extractor.rs` (out of crusty-gui scope).

- **[LOW] Download/feed errors surface raw stderr snippet** — `download.rs` returns
  the first 200 chars of yt-dlp stderr, which can include the cookie *descriptor*
  (e.g. `firefox:/home/<user>/.config/zen/<profile>`) — not cookie values, but a path.
  Mirror `feed.rs`: log full, return a generic message. `crates/crusty-core/src/download.rs`.

- **[LOW] `enqueue` accepts a Track that can never play** — URL is only gated at play
  time (`is_allowed_youtube_url` in the orchestrator + download layer), so a bad-URL
  track sits in the queue and fails silently when reached. Optionally fail-fast in
  `video_to_track`/`enqueue`. `crates/crusty-gui/src-tauri/src/commands/queue.rs`.

- **[LOW] `enqueue`/`enqueue_many` return `()` not `Result`** — inconsistent with the
  rest of the command surface; silent contract change if `enqueue` ever becomes
  fallible. `crates/crusty-gui/src-tauri/src/commands/queue.rs`.

- **[LOW] `run_blocking` surfaces raw `JoinError`** — `"background task failed: {e}"`
  reaches the frontend on panic/cancel. Log server-side, return a generic message.
  `crates/crusty-gui/src-tauri/src/commands/yt.rs`.

- **[LOW] Zen profile `..` edge case** — `is_safe_profile_name` permits `.`, so a
  forged on-disk selection with profile `..` resolves to the config dir (no traversal
  outside the user's own config tree). Negligible; tighten by rejecting `.`/`..`.
  `crates/crusty-yt/src/browser_auth.rs` (out of crusty-gui scope).

## From the Phase 3.3b `frontend-reviewer` pass (UI layer)

HIGH a11y findings (tab ARIA, playlist `aria-expanded`) were fixed in-phase. Remaining:

- **[MEDIUM] Store unit-test gap** — the queue/auth/feed runes stores have no Vitest
  coverage (only `format.ts` is tested). Pure branches worth isolating with a mocked
  `$lib/ipc`: `queue.search()` empty-query guard, `feed.expand()` toggle-collapse,
  `queue.isEmpty`. `crates/crusty-gui/src/lib/stores/*.svelte.ts`.

- **[LOW] Search results use `ul.menu` as a layout container** — rows are
  `li > div`, so DaisyUI's menu hover/active styling targets the wrapper, not an
  interactive child. Cosmetic mismatch; make the row a button or use a plain `ul`.
  `crates/crusty-gui/src/lib/components/Search.svelte`.

- **[LOW] Queue `{#each}` key includes positional index** — `(t.video_id + '-' + i)`
  forces DOM recreation for items after any insert/delete. Needs a server-assigned
  stable `enqueue_id` on `Track` to key correctly when duplicate video_ids are allowed.
  `crates/crusty-gui/src/lib/components/Queue.svelte`.

- **[LOW] CSS-only dropdown has no Escape-to-close / `aria-expanded`** — DaisyUI v5
  `:focus-within` dropdown can't reflect open state imperatively. Documented in the
  component; `aria-haspopup` added. Full fix needs a JS-managed `$state<boolean>` open
  flag. `crates/crusty-gui/src/lib/components/AccountPicker.svelte`.

## From the Phase 3.3c-1 `rust-reviewer` pass (lifecycle persistence)

APPROVE, no CRITICAL/HIGH. Two cheap LOWs fixed in-phase (try_state on close path;
resume-vs-queue independence comment). Remaining:

- **[LOW] Download poller not stopped before/after `abort_all` on close** — the 100ms
  poll task keeps running until process exit and could `ensure_next_tracks_ready ->
  spawn_download` a fresh yt-dlp in the tiny gap before the process dies, partially
  defeating the "no orphaned yt-dlp" intent. Window is tiny; only worth fixing if
  orphaned children are observed. `crates/crusty-gui/src-tauri/src/lib.rs`.

- **[LOW] `save_state` calls `player.snapshot()` under the controller lock** — a
  blocking channel round-trip to the engine thread. Engine is alive at CloseRequested
  so it's bounded, but it is a (brief) blocking call held under the guard.
  `crates/crusty-gui/src-tauri/src/playback.rs` (`save_state`).

## From the Phase 3.3c-2 reviews (queue remove/clear/dedup)

Both reviewers APPROVE (no CRITICAL/HIGH). MEDIUMs fixed in-phase (zero-clone
enqueue_many via fold; stale-notice cleared in store #run; per-track delete aria-label).
Remaining LOWs:

- **[LOW] `enqueue_many` is O(n²)** — `contains_video_id` (O(n) scan) per item. Fine for
  typical playlists; a transient `HashSet<&str>` of seen ids would make it O(n) if huge
  playlists matter. `crates/crusty-gui/src-tauri/src/commands/queue.rs`.
- **[LOW] Queue mount `$effect` re-fires `get_queue` on every tab show** — harmless for a
  desktop app; only matters under rapid tab toggling.
  `crates/crusty-gui/src/lib/components/Queue.svelte`.
- **[LOW] enqueue dedup tests don't assert exact invoke arg shape** (unlike removeAt test).
  TS catches mistyping; consistency nicety. `crates/crusty-gui/src/lib/stores/stores.svelte.test.ts`.

## From the Phase 3.3c-4 reviews (history + playlist-URL)

rust HIGH (play_from_history now-playing/resume desync) + frontend HIGH (tablist roving
tabindex + arrow nav) + cheap MEDIUMs (history item aria-label, badge color variants) fixed
in-phase. Remaining:

- **[MEDIUM] Current-track badge can mislabel on engine↔queue title mismatch** — the badge
  derives only from `player.isPlaying/isPaused`; if the engine is playing a *different*
  track than `queue.current` (e.g. a cache-restore race) it could show "Now playing" for
  the wrong title. Robust fix: compare `player.snapshot.title` to `queue.current?.title`
  and fall back to "Up next" on mismatch. `crates/crusty-gui/src/lib/components/Queue.svelte`.
- **[LOW] Clear history / clear queue are instant + destructive** (no confirm/undo). Add a
  confirm modal or undo-toast. `Queue.svelte` / `History.svelte`.
- **[LOW] `loadPlaylistUrl` notice guard depends on `#run` clearing `error` first** — correct
  today; a comment would prevent a future refactor silently breaking the `if (!this.error)`
  guard. `crates/crusty-gui/src/lib/stores/queue.svelte.ts`.

## From the Phase 3.4 `rust-reviewer` pass (tray + MPRIS + lifecycle)

APPROVE, no CRITICAL/HIGH. MEDIUMs fixed in-phase (Raise marshalled to main thread via
`run_on_main_thread`; unbounded-channel justification comment). Remaining:

- **[LOW] Signal/panic exit skips save** — `save_on_exit` runs on `RunEvent::Exit`, which
  does NOT fire on SIGTERM/SIGKILL or a thread panic, so queue/position/history aren't
  saved on those paths. Pre-existing (the 3.3c-1 CloseRequested handler had the same gap).
  If durability matters later: a SIGTERM handler that calls `app.exit(0)`, or periodic
  state checkpointing. `crates/crusty-gui/src-tauri/src/lib.rs`.

- **[LOW] `libayatana-appindicator` is deprecated** — at runtime the tray logs:
  `libayatana-appindicator-WARNING: libayatana-appindicator is deprecated. Please use
  libayatana-appindicator-glib in newly written code.` The GTK-free successor
  `libayatana-appindicator-glib` (2.0.1-2) IS available on the AUR. Tray works fine today;
  this is a system-dep/link concern, not Crusty code. When/if Tauri's `tray-icon` links
  the `-glib` variant (or via a feature), switch the documented system dep. For now the
  warning is cosmetic. Track for the 3.6 packaging/SETUP pass. (Tauri 2.11.2 + current
  libappindicator link cleanly — see plan §pinned versions.)
