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
