# Tech Debt

Non-blocking items logged during the `crusty-core` extraction (see
`CRUSTY_CORE_EXTRACTION_PLAN.md`). CRITICAL/HIGH findings were fixed in-phase;
the items below are MEDIUM/LOW and deferred.

## GUI backlog — status after the 2026-10-24 cleanup pass

Every GUI item in the sections below was re-verified against the code on 2026-10-24. **This
section is the current truth**; the per-phase sections underneath are history and may still
list items as open that are closed here. Test counts now: crusty-core 88, crusty_gui_lib 85
(+1 ignored), crusty-yt 30, frontend (`cd crates/crusty-gui && cargo test`) 35.

### NEW — UI desyncs / freezes while the window is unfocused (Hyprland, WebKitGTK 2.54)
Not previously logged. Reported: the GUI stops updating while another window has focus and is
out of sync when focus returns. Root cause not pinned yet (needs a repro with the real window).
Mitigation shipped: the frontend re-pulls `get_snapshot` + `get_queue` on every window `focus`
event (`src/app.rs`), and the backend no longer emits a snapshot before the webview listens.
Triage for the next session, in order:
1. `WEBKIT_DISABLE_DMABUF_RENDERER=1 crusty-gui` — if the freeze disappears it is the WebKitGTK
   DMA-BUF renderer vs. Hyprland frame-callback scheduling (known class of bug); set the var in
   `main.rs` before Tauri starts.
2. Else `WEBKIT_DISABLE_COMPOSITING_MODE=1` (software paint — slow, diagnostic only).
3. Else check Hyprland `misc:vfr`, and whether the window is on an inactive workspace rather than
   merely unfocused — WebKitGTK throttles timers/rAF when the surface is unmapped.
4. If only the *data* is stale on refocus (progress bar jumps) but paint is fine, the snapshot
   evals were queued; consider pausing emits while `window.is_visible()` is false.

### Fixed in this pass
Backend (`crates/crusty-gui/src-tauri`):
- Logging: `tracing` + `tracing-subscriber` (same stack as the TUI); `eprintln!` is gone.
  Mutex-poison recovery, failed emits, save-on-exit / MPRIS failures and `spawn_blocking` join
  errors are logged. `run_blocking` returns a generic message to the UI, not the raw `JoinError`.
- SIGTERM/SIGINT handler (`spawn_signal_handler`) routes through `app.exit(0)` so
  `RunEvent::Exit` → `save_on_exit` runs on logout / `kill` / Ctrl-C.
- Download poller: one `PersistenceService` for its lifetime (was one per flush); cache-save
  errors logged; `poll_downloads` drains every completion per tick (`while let`).
- Initial snapshot emit removed (nobody is listening yet; the frontend primes via `get_snapshot`).
- `enqueue` / `enqueue_many` / `play_now` reject non-YouTube URLs up front (`video_to_track` →
  `Result`, same allow-list as the play path); `enqueue_many` reuses `enqueue_tracks`.

crusty-yt / crusty-core:
- Extractor sanitizes `title`/`uploader` via `feed::sanitize_text`; profile names `.` / `..`
  rejected; dead `as_u64` duration fallback removed; yt-dlp failures surface the last `ERROR:`
  line instead of the first 200 chars of stderr (`yt_dlp_error_line`, +1 test).

Frontend (`crates/crusty-gui/src`):
- Esc closes an open Settings/Account dropdown before anything else (`KeyState.menu_open`,
  `KeyAction::CloseMenu`, +1 test); focus returns to the trigger button on close
  (`components::restore_focus_on_close`). Settings open-state lifted into `SettingsStore`.
- Esc "go back" is one step — no ping-pong between two tabs.
- Turning video off resumes rodio if entering video mode is what paused it (`paused_for_video`).
- Queue hero eyebrow compares the engine title with the current track (`format::hero_label`,
  +1 test) — "Now playing" no longer shows for a track the engine isn't on.
- Queue rows keyed by video id (dedup guarantees uniqueness); indices resolved at click time
  (`QueueStore::index_of`). History keeps positional keys on purpose (duplicates allowed).
- Clear queue / clear history ask for confirmation (native `confirm`).
- Notices auto-dismiss after 5s (`stores::flash`); feed "Add all" reports how many tracks were
  added and refreshes the queue after the enqueue completes; "Updated Xm ago" ticks per minute.
- Settings store logs IPC failures instead of swallowing them.
- Theme watch targets the `~/.config/crusty/` directory, so a theme.css created after launch is
  picked up live; fs capability scope widened to match.
- "Theme doesn't follow wallpaper changes": root cause was that the Crusty template was never
  registered with Noctalia (the shell that renders matugen-style templates on this machine);
  theme.css was a one-off manual matugen run from June. Registered it (`[theme.templates.user.
  crusty]` in `~/.config/noctalia/templates.toml`, documented in SETUP.md) and added Settings →
  **Regenerate theme**: backend `regenerate_theme` runs `noctalia msg templates-apply` and waits
  for theme.css to be rewritten; the frontend then re-reads it and reports the source wallpaper
  (`theme::reload`, `theme::source_image`, +1 test). Falls back to a plain re-read when Noctalia
  isn't installed. Crusty never generates colours itself.
- AccountPicker checkmark is reactive.
- Sidebar logo removed entirely (brand block, logo picker, `set_logo` command, `Prefs.logo`,
  `assets/`): it looked bad and the 280px image overflowed the 232px sidebar. Old `prefs.json`
  files with a `logo` key still load (serde ignores unknown fields).
- Dead CSS removed (`.row--selected`, `.field--compact`); the thrice-duplicated inline thumbnail
  placeholder style → `.thumb-sm--ph`; feed inline styles → `.library-scroll`,
  `.playlist-detail__title`.

### Closed — not a bug / won't fix
- `save_state` snapshot "under the lock": `EngineController::snapshot()` is a `watch::Receiver`
  borrow + clone — no I/O, no round-trip. Nothing to move.
- Poller not stopped on close: `save_on_exit` runs at `RunEvent::Exit` and the process ends right
  after; a final 100ms tick is harmless (documented on `spawn_download_poller`).
- Poller awaits the blocking cache write: deliberate — sequential writes keep the newest snapshot
  last on disk.
- Feed cache TTL: `init()` already background-refreshes on every launch when a cache exists, so
  a TTL would never change behaviour.
- 3.10 named the theme variants `crusty-dark`/`crusty-amber`; they are `crusty-c`/`crusty-v`
  (corrected in place). 3.13 claimed logo clipping was fixed at 96px; it was not (corrected).

### Still open
- Shared `PlaybackController` extraction into crusty-core (touches the TUI; own branch).
- Frontend store tests: the stores are thin IPC wrappers; only the pure helpers (`format`,
  `keyboard`, `theme`) are tested. Add tests when a store grows real logic.
- Remaining inline `style=` attributes in `account_picker.rs`, `settings.rs`, `app.rs`
  (HelpDialog) — cosmetic.
- The `focus` resync does not listen to `visibilitychange`; add it if the tray re-show path
  proves insufficient.
- Root cause of the unfocused freeze (see NEW above).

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

- **[MEDIUM → mostly resolved] Store unit-test gap** — `queue` + `feed` stores now have
  Vitest coverage in `stores.svelte.test.ts` (search guard, dedup notice, removeAt, history,
  loadPlaylistUrl, music-only/play-now, isEmpty, feed.expand toggle, feed.loadMixes,
  feed.addMixToQueue, feed.load orchestration). **Remaining:** the `auth` store
  (`auth.svelte.ts`) still has no coverage. `crates/crusty-gui/src/lib/stores/auth.svelte.ts`.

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

## From the Phase 3.6 `frontend-reviewer` pass (Esc-nav + My Mix panel)

CHANGES REQUESTED → both HIGH fixed in-phase (`tabs-bordered`→`tabs-border` DaisyUI v5
rename in `+page.svelte`; mix-add failure now routes to `feed.notice` not `feed.error` so
it can't blank the library). Both a11y MEDIUMs fixed in-phase (`role="status"`/`role="alert"`
on Feed notices+errors; aria-labels now interpolate the item title). Remaining LOWs:

- **[LOW] Esc "go back" oscillates between two tabs** — `goBack()` → `selectTab(previousTab)`
  records the current tab as the new `previousTab`, so repeated Esc ping-pongs (search⇄queue)
  rather than walking a history stack. Matches the documented "last-visited tab" intent; a
  true back-stack would need an array. `crates/crusty-gui/src/routes/+page.svelte` (`goBack`).

- **[LOW] Esc go-back doesn't move DOM focus to the restored tab** — `selectTab(previousTab)`
  is called with `focus=false`, so after Esc the active tab changes but focus stays put,
  leaving a roving-tabindex inconsistency if a tab button was focused. Minor for a global Esc.
  `crates/crusty-gui/src/routes/+page.svelte`.

- **[LOW] `feed.loading` clears before mixes resolve** — `load()` flips `loading=false` in the
  feed's `finally`, before `await mixesPromise`. If `sections` is empty in that window, the
  "No playlists loaded" empty state can briefly flash before mixes pop in. Documented intent
  ("feed drives the loading state"). `crates/crusty-gui/src/lib/stores/feed.svelte.ts`.

- **[LOW] `feed.notice` never auto-dismisses** — persists until the next `load()`/`addMix`.
  Could fold into the planned status auto-clear (5s). `crates/crusty-gui/src/lib/stores/feed.svelte.ts`.

- **[LOW] Divergent playlist-enqueue paths** — `addMixToQueue` calls `enqueue_playlist_url`
  (one round-trip + count) while `addPlaylistToQueue` uses `get_playlist_as_tracks`+`enqueue_many`.
  Intentional (mix flow wants the count for its notice); noted so it isn't mistaken for drift.
  `crates/crusty-gui/src/lib/stores/feed.svelte.ts`.

## From the Phase 3.5 reviews (matugen theme bridge — frontend + typescript + security)

security-reviewer **PASS** (no CRITICAL/HIGH/MEDIUM — sanitizer sound, fs scope minimal, no
traversal/ReDoS). typescript-reviewer + frontend-reviewer **APPROVE**. Fixed in-phase: the two
frontend MEDIUMs (in-flight `reload()` guarded by a `disposed` flag; overlapping reloads ordered
by a generation counter), the security size-cap LOW (`MAX_THEME_BYTES = 256 KB`), the `.catch()`
on `initTheme()`, and the TS MEDIUM (`initTheme` now has 6 mocked-fs integration tests). Remaining:

- **[LOW] `console.debug` in shipped theme code** — `theme.ts` logs reload/watch failures at
  debug level (intentional: theme is non-essential). Route through a structured logger if/when
  the GUI adopts one. `crates/crusty-gui/src/lib/theme.ts`.

- **[LOW] `buildMatugenStyle` prop-extraction style** — uses `match[0].slice(0, indexOf(':'))`;
  a two-group regex `/(--md-sys-color-[a-z0-9-]+)\s*:\s*([^;{}]+);/gi` would read cleaner. Pure
  cosmetics; behavior is correct + tested. `crates/crusty-gui/src/lib/theme.ts`.

- **[LOW] Sanitizer test gaps** — no cases for slash-alpha `rgb(0 0 0 / 50%)`, space-before-colon,
  duplicate tokens, or uppercase property names (the `i` flag permits them). The regex already
  implies the behavior; cheap to pin. `crates/crusty-gui/src/lib/theme.test.ts`.

- **[LOW] Single-file watch may miss inode-swap rewrites** — `notify`-based `watchImmediate` on
  one file path can miss events if matugen rewrites via rename-replace rather than in-place
  truncate. Not a security issue; affects live-reload reliability. **Verify during the §11.3/11.4
  manual test** — if live updates don't fire, switch to watching the `crusty/` dir (widen scope to
  `$CONFIG/crusty/*`) + filter for `theme.css`. `crates/crusty-gui/src/lib/theme.ts`.

- **[LOW] `player.init()` effect lacks the `cancelled`-flag guard** that the new theme effect uses
  — `init()` is `void`-ed async; if it registers listeners after a fast unmount/HMR `dispose()`,
  they could leak. Port the theme effect's pattern. `crates/crusty-gui/src/routes/+page.svelte`.

## Phase 3.7 — SvelteKit → Leptos frontend migration

The entire GUI frontend was rewritten from SvelteKit/TS/Tailwind/DaisyUI (Bun toolchain)
to **Leptos 0.8 (CSR/WASM)** built with **Trunk**, to honor the "Rust always" goal.
The Tauri Rust backend (`src-tauri/`) is UNCHANGED — same commands, events, DTOs. Layout,
IPC bindings, stores, and pure logic follow the proven `oxide3D` reference patterns.
Icons via `lucide-leptos`; styling is hand-written CSS (`styles/main.css`) bridging the
matugen `--md-sys-color-*` tokens (no Tailwind/DaisyUI in WASM). Visual design follows a
modern dark sidebar-nav music-player look.

> **Superseded:** all TECH_DEBT entries above that reference `.svelte`/`.ts`/`.svelte.ts`
> files or `+page.svelte` / `src/lib/*` describe the now-deleted SvelteKit frontend and no
> longer apply. The equivalent Rust modules are `src/{app,format,keyboard,theme,types,tauri}.rs`,
> `src/stores/*.rs`, and `src/components/*.rs`.

rust-reviewer verdict: **APPROVE** (no CRITICAL/HIGH; full IPC/DTO/event contract verified
against the unchanged backend). Build clean: `cargo build --target wasm32-unknown-unknown`,
`cargo clippy`, 24 unit tests, `trunk build --release` (552 KB WASM). Backend workspace
(`cargo build/test --workspace`) still green (core 84 + gui-tauri 80 + crusty-yt 30 + tui).

Fixed in-phase (the review MEDIUMs): `player.last_error` now cleared on each transport
action + a dismiss button on the banner; `player.init` registers listener handles eagerly
(not batched) + bails if `dispose` interleaves, killing the HMR duplicate-listener/leak race;
the keyed `<For>` lists (Queue, History) were hoisted out of their enclosing reactive blocks
so keyed diffing actually applies (empty-state via `<Show>` + a `.list--hidden` toggle).

Remaining LOW (logged, non-blocking):

- **[LOW] `<For>` keys embed the enumerate index** (`queue_panel.rs`, `history.rs`:
  `key=|(i,t)| format!("{}-{i}", t.video_id)`). Insert/remove rekeys the tail. **Kept
  deliberately:** a queue/history can hold the same `video_id` twice, so the index is needed
  to disambiguate; revisit only if a stable per-row id is introduced.

- **[LOW] `AccountPicker::is_selected` is non-reactive per render** (`account_picker.rs`):
  the checkmark won't live-update if `current` changes while the dropdown stays open.
  Mitigated because selecting closes the menu.

- **[LOW] Search results `<For>` still nested in an outer reactive block** (`search.rs`):
  the list is replaced wholesale on each query anyway, so incremental keying gains little;
  left as-is to avoid over-engineering (only a minor container re-render).

- **[LOW] Intentional event-listener + theme-watch leaks** (`tauri.rs` `closure.forget()`;
  `app.rs` `mem::forget(init_theme handle)`): one-shot for the app lifetime in a CSR window
  that never unmounts. `init()` must never run twice without a completed `dispose()` (noted
  in code). Acceptable.

- **[LOW] `data-wasm-opt="0"`** in `index.html`: Trunk's bundled `wasm-opt` (version_123)
  rejects the bulk-memory ops rustc emits (would need `--enable-bulk-memory`, which Trunk
  can't pass through). Disabled; Cargo `[profile.release]` `opt-level="z"` + `lto` + `strip`
  already shrink the bundle to ~550 KB. Re-enable if a newer wasm-opt ships in Trunk.

## Phase 3.8 — bug fixes + XD-inspired redesign

### Bugs fixed
- **Queue showed "0:00" durations** (`crusty-yt/src/playlist.rs`): yt-dlp emits `duration`
  as a JSON float (`241.0`) in `--flat-playlist` mode, so `json["duration"].as_u64()`
  returned `None` → 0. Now read via `as_f64().round()` with an `as_u64()` fallback.
- **Queue showed "Unknown" uploader**: flat-playlist mode usually omits uploader/channel.
  Now falls back to `playlist_uploader`/`playlist_channel`, else **empty** (the UI hides an
  empty/`"Unknown"` uploader rather than displaying it — `format::track_subtitle`).
- **Current/queued track "can't be played anymore" after restart**
  (`crusty-core/src/download.rs` + `crusty-gui/src-tauri/src/playback.rs`): `spawn_download`
  permanently refuses any `video_id` recorded in `failed_downloads` (anti-hammer guard for
  auto-prefetch). A transient startup failure therefore blocked **explicit** replay forever.
  Added `DownloadManager::clear_failure(video_id)` (additive, TUI-safe) and call it in the
  orchestrator's `spawn_pending` (the user-initiated play path) before re-spawning. New
  orchestrator test `explicit_play_clears_failure_before_spawn` (gui-tauri 80→81).

### Redesign (XD "Music Web App" layout → Leptos, dark + matugen)
Adopted the layout/component language from `~/Downloads/Music Web App- Freebie.xd`
(sidebar groups, cover-card carousels, thumbnailed track rows, rounded player art) while
keeping the **dark, matugen-driven** palette (XD accent `#5e77fb` NOT used — `--primary`
stays matugen/amber). Album art uses **YouTube thumbnails derived from `video_id`**
(`https://i.ytimg.com/vi/{id}/mqdefault.jpg`, CSP already allows `i.ytimg.com`) — **no
backend/`Track` schema change**. Feed playlists use their existing `thumbnail_url`.
- New pure helpers (tested): `format::yt_thumbnail`, `format::track_subtitle`.
- Account picker moved to the **bottom of the sidebar** (opens upward).
- Library/feed is now **horizontal carousels of cover cards** (My Mix + each saved section);
  clicking a card enqueues the whole playlist.
- Search / Queue / History rows gained thumbnails + the graceful subtitle.

### Deferred / notes
- **[FEATURE] Playlist detail / track drill-down.** The card rewrite dropped the inline
  playlist-expand (track listing); clicking a card now enqueues the whole playlist. The
  backend `get_playlist_tracks` command + `FeedTrack` wire type are retained (`#[allow(dead_code)]`)
  for a future dedicated detail view. `crusty-gui/src/components/feed.rs`, `src/types.rs`.
- **[FEATURE] Music-video display.** Planned. The current engine (`crusty-core`) is
  **audio-only** (rodio + a downloaded audio stream); there is no video pipeline. A
  `.video-stage` CSS surface (16:9) exists as a design hook but is not mounted/wired.
  Backend work required before this can ship: (1) decide embed vs. native — either load the
  YouTube embed/IFrame in the Tauri webview (needs CSP `frame-src https://www.youtube.com`
  + an `<iframe>`/webview child and a way to keep it in sync with the audio engine, OR drop
  the local audio engine for video tracks and let the embed own playback), or (2) fetch a
  muxed video stream via yt-dlp and render it in a `<video>` element (heavier; bypasses the
  rodio engine, loses MPRIS/queue integration unless re-plumbed). Recommend the IFrame embed
  for v1 of the feature, gated behind a per-track "watch video" toggle. Not started.

### Phase 3.8 review follow-ups (rust-reviewer: APPROVE, MEDIUM only)
- **[FIXED in-PR] M-1** `format::yt_thumbnail` now uses `is_ascii_alphanumeric` + enforces the
  11-char YouTube id length (was Unicode `is_alphanumeric`, which admitted `ä`-style letters →
  404 thumbnail). New test `thumbnail_rejects_wrong_length_and_unicode`.
- **[LOW] L-1** `playlist.rs` duration `.or_else(|| as_u64())` fallback is effectively dead
  (`as_f64()` already covers integer JSON). Kept as defensive clarity.
- **[LOW] L-2** `stores/feed.rs::add_playlist_to_queue` swallows the `enqueue_many` result
  (`let _ = …`). If resolve succeeds but enqueue fails, no user feedback. Route into notice/error.
- **[LOW] L-3** `playback.rs::retry_pending` deliberately does NOT `clear_failure` (a failed
  pending track is reset to `None` in `handle_download_completion`, so retry never re-spawns a
  freshly-failed track). Asymmetry with `spawn_pending` is intentional — documented here.
- **[LOW] L-4** `feed.rs` library scroll container uses an inline `style=` string; prefer a CSS class.

## Phase 3.9 — library cache + UI polish

- **Library feed disk cache** (`crusty-gui/src-tauri/src/commands/feed_cache.rs`): new
  `save_feed_cache`/`load_feed_cache` commands persist `{fetched_at, sections, mixes}` to
  `~/.config/<app>/feed_cache.json` via `crusty_core::persistence::write_atomic` (no core change;
  `MixPlaylistDto` gained `Deserialize`). The feed store `init()` loads it instantly on mount
  (survives reboot), shows an "Updated Xm ago" indicator next to Refresh (`format::time_ago`,
  tested), then refreshes in the background and re-saves on each successful fetch. 4 MB read cap.
- **Marquee** (`components/marquee.rs`): a text line that scrolls only when it overflows its
  container (measured via `scroll_width` vs `client_width` in an effect; sets `--shift` +
  `marquee--scroll`; respects `prefers-reduced-motion`). Used for the player-bar title/artist and
  the queue now-playing hero.
- **List/grid toggle** added to Queue + History (was Search-only); grid reuses the `.grid-card`
  styling with play/remove (queue) / replay (history) hover actions.
- **Expanded "now playing" hero** atop the Queue: full-width banner with large art, eyebrow
  state label, marquee title/subtitle, and inline prev/play-pause/next transport.

### Notes / follow-ups
- **[LOW] feed cache TTL** — the cache has no expiry; `init()` always background-refreshes when a
  cache exists, so staleness self-heals on launch, but a long-running session won't auto-refresh.
  Add a TTL or periodic refresh if needed.
- **[LOW] `time_ago` is computed once on render** — the "Updated Xm ago" label doesn't tick live;
  it refreshes when the feed reloads or the panel re-renders. Acceptable; add an interval signal
  if live ticking is wanted.

## Phase 3.10 — volume persistence, settings, branding

- **FIX: volume reset to 100% on every launch.** Volume was only saved inside
  `playback_state.json`, which `on_track_ended` / `try_resume_playback` *delete* — so a
  naturally-ended track wiped the saved volume. Volume is now persisted independently as
  `volume.json` (`PersistenceService::save_volume`/`load_volume`, additive + TUI-safe), saved on
  exit in `save_state`, and restored unconditionally on startup via the new
  `PlaybackController::restore_volume()` (falls back to the resume-state volume). 3 core tests.
- **FIX: account dropdown z-index** — the upward menu rendered behind queue rows. The sidebar +
  `.sidebar__account` now establish raised stacking contexts (`z-index` 20/60) with
  `overflow:visible`, and `.dropdown__menu` is `z-index:100`.
- **Settings menu** (sidebar, above the account): `components/settings.rs` + `SettingsStore` +
  backend `prefs.rs` (`get_prefs`/`set_decorations`/`set_theme` → `prefs.json`). Offers a theme
  picker (matugen / crusty-c / crusty-v static `data-theme` variants) and a **Hide title
  bar** toggle (`window.set_decorations` — for tiling-WM users), both persisted and re-applied at
  startup (`lib.rs setup`).
- **Branding:** sidebar now shows the real Crusty mascot (`assets/crusty-logo.png`, 128px, copied
  into `dist/` via a Trunk `copy-dir`); the system-tray + window icon is the same mascot
  (`src-tauri/icons/icon.png`, 256px) replacing the placeholder purple box.

### Notes / follow-ups
- **[LOW] Theme variants are minimal** — `crusty-c`/`crusty-v` only override a few brand
  tokens; flesh out full palettes if more themes are wanted. "matugen" remains the default and
  follows the wallpaper bridge.
- **[LOW] Volume only saved on graceful exit** (tray Quit / MPRIS Quit → `RunEvent::Exit`). A hard
  kill won't persist the last volume. Could debounce-save on volume change if needed.
- **[LOW] `libayatana-appindicator` deprecation warning** at tray init (system dep, not Crusty
  code) — already logged in the 3.4 packaging notes.

## Phase 3.11 — matugen bridge fix, click-outside, branding

- **FIX (critical): matugen palette never applied.** The fs-plugin `BaseDirectory.Config`
  constant was `13` — that is `AppConfig` (`~/.config/<bundle-id>/`), not `Config`. The theme
  bridge therefore looked for `theme.css` in the wrong dir, always missed, and silently fell back
  to the static pink palette. Corrected to `3` (verified against `@tauri-apps/api` 2.11
  `path.d.ts`). The GUI now reads `~/.config/crusty/theme.css` and tracks the wallpaper palette.
- **Matugen template** added so the file actually gets generated: `crusty/theme.css.tpl` +
  `[templates.crusty]` entry in `~/.config/matugen/config.toml` (output `~/.config/crusty/theme.css`,
  no post_hook — crusty-gui watches the file and re-injects live). Emits the 10 `--md-sys-color-*`
  tokens main.css consumes (surface/containers/on-surface/primary/on-primary/tertiary/error).
  NOTE: this template lives in the user's `~/.config/matugen`, not the repo — see follow-up.
- **FIX: dropdowns didn't close on outside click.** Added a `.dropdown__backdrop` (fixed, inset:0,
  z-index 90 < menu's 100) behind the Settings + Account menus; clicking it closes the menu.
- **Branding/layout:** ship full-res trimmed-square mascot (1549², transparent padding removed)
  for both `assets/crusty-logo.png` and `src-tauri/icons/icon.png` so the sidebar logo scales
  without pixelation (user sets size in main.css). `.sidebar__brand` is now a centered column
  (logo on top, name tucked under via negative margins).

### Notes / follow-ups
- **[MED] Matugen template not vendored in-repo.** `crusty/theme.css.tpl` + the config.toml entry
  live in `~/.config/matugen`. For reproducibility, copy the template into the repo (e.g.
  `config/matugen/templates/crusty/theme.css.tpl`) and document the `[templates.crusty]` snippet in
  SETUP.md / README so a fresh machine wires the bridge.
- **[LOW] First-run watch gap.** If `theme.css` doesn't exist at app launch, `watch_config` can't
  attach (can't watch a missing path); live wallpaper changes then won't recolor until the next app
  start. Could watch the parent `crusty/` dir (or retry) for full live behavior. The initial
  `reload()` already applies the file when present, so a restart always works.
- **[LOW] Tray icon is a 1549² PNG.** Heavy for a tray; libappindicator also renders it at the
  panel's icon size (can look small/large depending on the bar). A proper multi-size icon set would
  be cleaner if the tray rendering looks off.

### Phase 3.11 review findings (frontend-reviewer: APPROVED — MEDIUM/LOW only)

- **[MED][a11y] Custom dropdowns lack Esc-to-close / focus trap / focus-restore.** Settings +
  AccountPicker close only via outside-click on `.dropdown__backdrop`; no Escape handler, no focus
  trap, no focus return to trigger. Backdrop is a non-interactive `<div on:click>` with no keyboard
  equiv. Contrast HelpDialog (native `<dialog>`/`show_modal`). Pre-existing pattern, now also in
  Settings. Fix: add keydown(Esc)→close + restore focus to trigger.
- **[MED][css] `.sidebar__logo` 250² + negative brand margins risk overflow/clip** on short window
  heights / narrow sidebar (`.sidebar` overflow:visible). Verify at min window size; prefer
  `width:100%; max-width` over fixed 250px.
- **[LOW] stores/settings.rs apply_theme: redundant Element→Element cast** (`document_element()`
  already returns `Option<Element>`). FIXED this round.
- **[LOW] account_picker.rs `selected` computed once (non-reactive)** — harmless (select closes
  menu), flagged for consistency with settings.rs reactive pattern. Pre-existing.
- **[LOW] IPC errors swallowed in settings store** (`unwrap_or_default`/`let _ =`). Consider
  `leptos::logging::warn!` on Err in dev.
- **[LOW] Backdrop layering invariant**: relies on no `.sidebar` sibling (`.content`, PlayerBar)
  gaining a z-index. A future elevated/sticky PlayerBar with z-index would paint above the sidebar's
  z:20 context and the backdrop would stop catching clicks over it. Document the invariant or render
  the backdrop at the app root.

## Phase 3.12 — keyboard parity with the TUI

Mirrored the TUI keymap onto the GUI (planner: appalling-lavender-caterpillar). Pure dispatcher
(`keyboard.rs::resolve_key`) stays DOM-free + unit-tested; cursor storage in a new `NavStore`;
`app.rs` routes thin actions against live signals.

- **Tab switch (TUI letters):** h→Search, t/T→Queue, H→History, f→Library. F→toggle music-only,
  M→refresh library, o/O→account menu. (TUI `m` mix-expand = unmapped; no GUI analog. `q` quit =
  intentionally omitted on desktop.)
- **List cursor (Search/Queue/History):** j/k move a wrap-around cursor (`wrap_next`/`wrap_prev`,
  pure + tested), Enter activates (Search: Enter=play-now, **Shift+Enter=enqueue** per user),
  d removes (Queue: remove_at; History: remove_from_history), Shift+C clears history (History tab).
  `.row--selected` highlight + `scrollIntoView(block:nearest)` + click-sync (mouse click sets the
  cursor). Cursor clamps on list change, resets-in-range via per-view Effect.
- **Esc ladder:** help → account menu → playlist detail → go-back-tab.
- **Enter guard:** Enter joined the interactive-guard set so a focused row `<button>` keeps native
  activation (no double-fire); keyboard Enter only fires on `Target::Other`.
- **Account dropdown state lifted** into `AuthStore.menu_open` so `o`/Esc drive the same menu.
- **Backend:** new `remove_from_history` command + `PlaybackController::remove_from_history`
  (translates the newest-first UI index to the core's oldest-first storage) + store method; 2 tests.
- Tests: frontend 29→43 (+14 keyboard), backend gui 81→83 (+2 history-remove).

### Follow-ups (Phase 4, deferred)
- **[MED] Library tab keyboard cursor.** `active_list_len(Library)` returns 0 and Enter/d are
  no-ops there; the carousels/detail are mouse-only. Needs a flattened 2D (section×card) cursor +
  detail-track cursor; Enter→open_playlist / play_now, Esc→close already wired.
- **[LOW] Account-menu in-dropdown keyboard nav.** While the menu is open, page cursor keys (j/k/
  Enter/d) are suppressed (so we don't move a hidden cursor); full in-menu j/k/Enter to pick an
  account is deferred.
- **[LOW] Search GRID view has no cursor highlight** — only the list view does (GridCard is a
  separate component without the index). j/k still works (acts on the shared Search cursor) but the
  selected card isn't visually highlighted in grid mode.
- **[LOW] Cursor↔mouse hover desync** — click-sync sets the cursor on click, but hover does not
  (intentional, to avoid noise). Cursor and hovered row can differ; acceptable.

### Phase 3.12 review findings (frontend-reviewer: APPROVED — MEDIUM/LOW only)

Fixed this round:
- **MEDIUM-1 (FIXED): scroll-effect DOM-read ordering.** The scroll effect could `query_selector
  (".row--selected")` before the class-binding effect flushed, scrolling to the previously selected
  row. Now deferred via `request_animation_frame` in `dom::scroll_selected_row_into_view`.
- **MEDIUM-3 (FIXED): nav keys under an open account menu.** `h/t/H/f`, `/`, `M` switched the panel
  while the dropdown floated over it. Those actions now `auth.menu_open.set(false)` first.
- **LOW-3 (FIXED): Queue trash click cursor sync.** The Queue row Trash button now `nav.set` before
  `remove_at`, matching History.

Logged (not fixed):
- **[MED] MEDIUM-2: index-in-key defeats keyed reconciliation.** `<For>` keys embed the row index
  (`"{video_id}-{i}"`) so captured `i` stays correct for highlight + click actions; cost is that a
  delete/insert rebuilds every row after the mutation point instead of moving one node. Acceptable
  at current list sizes. If lists grow, derive the index reactively + key by stable id.
- **[MED] MEDIUM-4: j/k cursor has no assistive-tech exposure.** Cursor is visual-only
  (`.row--selected`); no `aria-selected`/`role="listbox"`/roving tabindex. Two parallel keyboard
  models (j/k cursor vs Tab focus on row buttons). A11y follow-up: add `role="listbox"` +
  `role="option"` + `aria-selected`.
- **[LOW] LOW-1: positional cursor.** Mutating the list above the cursor re-points the same index at
  a different track (clamped in-bounds, not identity-stable). Matches TUI; intended.
- **[LOW] LOW-2: Enter targets the focused element**, which after Tab-focusing a row button can
  differ from the j/k cursor row. Defensible (avoids double-fire); two selection models can diverge.
- **[LOW] LOW-4: Search clamp/scroll effects live in `ResultsList`** (mounted only in List view via
  `match`), so in Grid view the Search cursor isn't clamped on results change. Safe (activate/delete
  bounds-guard with `.get(i)`), but inconsistent with Queue/History panel-level effects.
- **[LOW] LOW-5: Grid + List `<For>` both render** (one CSS-hidden) → j/k cursor invisible in Grid
  while Enter/d still act on it; 2× DOM nodes per track. Pre-existing pattern.

## Phase 3.13 — keybind simplification + embedded video

### Keybinds simplified back to basics
Full TUI-parity (Phase 3.12) proved awkward against text inputs / native focus in a GUI, so it was
reverted to a small song-management set: Space play/pause, n/p next/prev, ←/→ seek, ↑/↓ volume
(+Shift), `/` search, `?` help, Esc (close help → close playlist detail → back-to-previous-tab).
- **Removed:** tab-switch letters, j/k list cursor, Enter/Shift+Enter activate, d delete,
  Shift+C clear, account-menu keys; `NavStore`, `dom.rs` (scroll-into-view), `.row--selected`,
  `wrap_next/prev`. KeyState shrank to {help_open, detail_open, video_active, can_go_back}.
- **Kept:** the backend `remove_from_history` command + the History per-row Trash button (mouse);
  `AuthStore.menu_open` (harmless lifted state).

### Embedded YouTube video (NEW)
v1: embedded player, not a download pipeline (keeps UX snappy on slow links).
- `PlayerStore.video_mode` + `toggle_video_mode()` (pauses rodio via `play_or_pause` if playing, so
  no double audio with the iframe).
- `components/video_stage.rs`: 16:9 `youtube-nocookie.com/embed/{id}?autoplay=1&rel=0&modestbranding=1`
  iframe, shown when video_mode on AND a track is current; re-points reactively as `queue.current`
  changes; Close button. CSP gained `frame-src youtube-nocookie.com youtube.com`.
- PlayerBar: Video toggle button (only with a current track); `.player--video` disables transport+
  seek (CSS) AND `keyboard.rs` suppresses transport keys when `video_active` (belt-and-suspenders —
  CSS pointer-events doesn't stop the global Space handler, so the dispatcher also guards it).
- Native embed controls drive video playback; app transport bar is disabled for video tracks.
- Tests: frontend 30→31 (+video-key-suppression). backend unchanged.

### Video follow-ups (deferred)
- **[MED] Turning video OFF leaves rodio paused** (we paused it on enter). User resumes via the bar.
  Could optionally auto-resume rodio on video-off if it was playing before.
- **[LOW] No app-control→iframe proxying.** App play/pause/seek don't drive the video (YouTube
  IFrame API + postMessage bridge). Native embed controls only, by design for v1.
- **[LOW] Auto-detect video categories** (music-video/podcast) to auto-suggest video mode — needs
  reliable yt-dlp category metadata. Currently a manual per-session toggle.
- **[LOW] video_id interpolation into embed URL** relies on the backend's 11-char id validation
  (is_valid_video_id in crusty-yt). Safe today; if ever fed unvalidated ids, URL-encode.

### Other
- Logo clipping: the "fixed, max-width 96px" claim here was wrong — the shipped CSS was a 280×280
  `.sidebar__logo` with `-2rem` block margins, plus an unlogged logo picker (`set_logo`). The logo
  and picker were removed in the 2026-10-24 cleanup.

### Phase 3.13 review findings (frontend-reviewer: CHANGES REQUESTED → all addressed)

Fixed this round:
- **HIGH (FIXED): video-mode double audio via 3 rodio paths.**
  - Path 1 (global keydown): `KeyState.video_active` + `resolve_key` suppresses Space/n/p/arrows
    when video mode is on (Search/help/Esc still work). [+test]
  - Path 2 (Tab→Enter on transport buttons): added real `prop:disabled=video_mode` to Prev/Play/
    Next (CSS pointer-events alone didn't block keyboard activation).
  - Path 3 (seek slider arrow keys): seek input `prop:disabled` now also includes `video_mode`.
- **MED (FIXED): embed_url didn't validate video_id.** Extracted `format::is_valid_video_id`
  (shared with yt_thumbnail); `embed_url` returns `None` for invalid ids so `<Show>` won't mount a
  404 iframe for flat-playlist tracks. [+test]
- **MED (FIXED): video_mode could get stuck ON when current→None.** Effect in VideoStage resets
  `video_mode=false` when `queue.current` becomes None (transport was left disabled + toggle gone).
- **LOW (FIXED): iframe hardening** — added `referrerpolicy="strict-origin-when-cross-origin"` +
  `sandbox="allow-scripts allow-same-origin allow-presentation allow-popups"`.
- **LOW (FIXED): redundant is_some guard** — `src()` now `and_then` (one evaluation path).

Confirmed-correct by reviewer (no change): iframe mount/unmount + reactive re-point on track change;
toggle pause-only-if-playing logic; CSP frame-src (nocookie required, www.youtube.com justified for
in-frame "Watch on YouTube" navigation); no XSS (Leptos attribute escaping + fixed prefix + CSP).

Still deferred (LOW): turning video OFF leaves rodio paused (user resumes via bar) — could auto-
resume; app-control→iframe proxying (YouTube IFrame API); auto-detect video categories.

## From the volume-persistence + layout round (rust-reviewer pass)

- **HIGH (FIXED): volume fsync inside the controller mutex on a per-drag-tick path.** Original fix
  persisted volume in the `set_volume` command via `with_playback(|pb| pb.set_volume())`, running an
  atomic fsync write under the shared `std::Mutex` on every `on:input` tick — violating the "lock held
  only briefly" invariant and contending with the 100ms download poller / track-end hook / MPRIS.
  Fixed by splitting: `set_volume` (engine-only, cheap, per-tick) vs `persist_volume` (atomic write,
  fired once on slider `on:change` / per keyboard step). Frontend store + player_bar `on:change` +
  app.rs keyboard path updated. [+2 tests: engine-only-no-persist, persist-writes-clamped]
- **MED (RESOLVED by the same fix): unthrottled atomic writes / SSD write amplification.** Persisting
  per `on:input` tick = full temp+fsync+rename many times/sec/drag. Now persists once per drag-end, so
  the churn is gone. (Not a timer debounce — event-driven on `change`, which is simpler and exact.)
- **LOW (deferred): `eprintln!` for save-volume failure** instead of the app's structured logging;
  rare path. `crates/crusty-gui/src-tauri/src/commands/audio.rs`.

### Layout (search/queue compact bar) — no reviewer findings
- Search + Queue field is now `.field--compact` (left-aligned, `max-width: 720px`, wrapping) with the
  music-only toggle inline after the Search button. The page title still lives in `content__header`
  (separate from the panel), so the bar sits *under* the title rather than literally beside it —
  threading panel-specific fields into the shared header was judged not worth the coupling. **LOW:**
  revisit if a true title-row search bar is wanted.
