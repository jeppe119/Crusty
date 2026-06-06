# Implementation Plan: Crusty Desktop GUI (Phase 3)

> Branch: `feature/crusty-gui`. Supersedes the sketch in `CRUSTY_GUI_PHASE_PLAN.md`.
> **Invariant (non-negotiable):** the `crusty` TUI compiles and all 181 tests stay
> green after **every** sub-phase. No big-bang. Same re-export-shim discipline used
> in `CRUSTY_CORE_EXTRACTION_PLAN.md`.

## Overview

Build `crates/crusty-gui` (Tauri v2 + Svelte 5 + SvelteKit SPA + Tailwind v4) that
consumes the existing `crusty-core` audio engine, MPRIS bridge, and matugen theme.
The hard prerequisite (3.0) is extracting YouTube search/feed/playlist/browser-auth
out of `crusty-tui` into a shared, framework-agnostic `crates/crusty-yt` crate so
both front-ends share one code path. v1 targets **strict TUI parity** (search,
queue, transport controls, now-playing, close-to-tray, matugen theme); everything
else is deferred.

## Architecture after Phase 3

```
crusty/  (workspace)
├── crates/
│   ├── crusty-core/   audio engine, queue, downloads, persistence, mpris  (unchanged + MprisAction::Raise)
│   ├── crusty-yt/     NEW: youtube extractor/auth/feed/playlist + YT DTOs  (deps crusty-core; NO ratatui/tauri)
│   ├── crusty-tui/    ratatui app  → consumes core + crusty-yt (via shims)
│   └── crusty-gui/    NEW: Tauri v2 backend → consumes core + crusty-yt
│       └── ui/        SvelteKit SPA (adapter-static) + Tailwind v4
└── themes/matugen/    unchanged (GUI consumes ~/.config/crusty/theme.css)
```

---

## Decisions to make BEFORE coding

| # | Decision | Recommendation | Rationale |
|---|----------|----------------|-----------|
| D1 | Does `crusty-yt` absorb the `DownloadManager`? | **No.** | `DownloadManager` already lives in `crusty-core` (`lib.rs:25`, exported). `crusty-yt` only does *extraction/metadata/auth*; downloading audio is core. Confirmed. |
| D2 | Which YT DTOs move vs stay? | **Move** `VideoInfo`, `BrowserAccount`, `FeedPlaylist`, `FeedSection`, `PlaylistType`, `FeedTrack`, `MixPlaylist`, `FeedError`. **Stay** in TUI: `FeedState`, `FeedFocus` (runtime UI state: selected indices, focus, loading flags). | The first set are data/serde models tied to YT content; the second set are ratatui view state. `FeedState` will import the moved DTOs from `crusty_yt`. |
| D3 | `cookie_config` representation | **Keep `Option<(bool, String)>`** (optionally add `pub type CookieConfig = (bool, String);` alias in `crusty-yt` for readability). | Zero-churn; every service fn already takes this exact tuple. Alias is cosmetic — flag, don't block. |
| D4 | Where do the `CacheStore<Vec<FeedSection>>` tests go? | **`CacheStore` stays in TUI** (generic infra over `crusty_core::persistence::write_atomic`). The 3 `feed_cache_*` tests **stay in TUI**; the pure feed-logic tests (`classify`, `parse_entries`, `is_auth_error`, `group_into_sections`, merge logic — ~20 tests) **move with `feed.rs`** into `crusty-yt`. | `CacheStore` is a TUI caching concern, not YT logic. Split the test module along that seam. |
| D5 | **Queue/playback orchestration** (`play_next`/`play_previous`/`toggle_pause_or_start`/`play_track_from_cache_or_download` + `pending_play_track` download-completion poll) | **v1: reimplement a slim orchestrator inside `crusty-gui`** (mirrors `crusty-tui/src/ui/playback.rs`). **Record a follow-up** to extract a shared `PlaybackController` (Queue + DownloadManager + EngineController + pending-track glue) into `crusty-core` to kill divergence. | These ~150 lines are *UI policy* today, not in core. Extracting them properly is its own refactor with TUI-parity risk; doing it inside the GUI scaffold first de-risks the GUI, and the follow-up can unify later. **This directly drives MprisAction handling (D6).** |
| D6 | GUI MprisAction routing | Map `PlayPause→toggle_pause_or_start`, `Next→play_next`, `Previous→play_previous`, `Play→play_current_or_first`, `Stop→engine.stop`, `Quit→app.exit`, **`Raise→window.show()+set_focus`** — exactly mirroring TUI `app.rs:540-543`. | Same contract the keyboard uses ⇒ external control == in-app control. Requires the orchestrator from D5 and the **new `MprisAction::Raise`** (3.4). |
| D7 | MPRIS `Raise` | **Add `MprisAction::Raise`** to `crusty-core::mpris` and have `raise()` send it when `can_raise`. | `server.rs:78` `raise()` is currently a no-op; the enum has no `Raise`. Small, additive, keeps TUI (which uses `can_raise=false`) unaffected. |
| D8 | Frontend ↔ backend transport | **Commands** for actions (search/queue/transport); **events** (`app.emit`) for the snapshot stream + audio events. | Idiomatic Tauri; avoids polling. |
| D9 | New config dir | **`~/.config/crusty/`** for GUI-specific state/theme; **never** touch the frozen `~/.config/youtube-music-player/`. But `BrowserAuth` writes `selected_account.json` into the frozen dir (via `APP_NAME`) — **shared between TUI and GUI by design** (single sign-in). | Auth must be shared; everything else GUI-local. |

---

## 3.0 — Extract `crates/crusty-yt` (GATING, highest risk) — ✅ DONE

> **Status: COMPLETE.** 6 steps shipped on `feature/crusty-gui`. crusty-yt holds
> model/extractor/browser_auth/feed/playlist; TUI consumes via glob re-export
> shims. 181 tests preserved (73 tui + 78 core + 30 crusty-yt), green on default
> and `--no-default-features`. Dep tree verified free of ratatui/crossterm/tauri.
> clippy clean (one pre-existing lint logged). rust-reviewer: no CRITICAL/HIGH;
> 9 MEDIUM/LOW logged to `TECH_DEBT.md`. Next: **3.1 scaffold crusty-gui**.

**Goal:** move YouTube extraction/auth/feed/playlist + their data DTOs into a
shared crate, leaving thin re-export shims so `crate::youtube::*` and
`crate::services::{feed,playlist}` paths keep compiling in the TUI. Tests stay green.

### What moves (verified inventory)

| Source (crusty-tui) | Destination (crusty-yt) | Notes |
|---------------------|-------------------------|-------|
| `src/youtube/extractor.rs` → `VideoInfo`, `is_valid_video_id`, `YouTubeExtractor::{new,search}` | `src/extractor.rs` | Pure. Deps: serde, `std::process::Command`, `tokio::task::spawn_blocking`. `search` stays `async`. |
| `src/youtube/browser_auth.rs` → `BrowserAccount`, `BrowserAuth`, `ALLOWED_BROWSERS`, `is_safe_profile_name` | `src/browser_auth.rs` | Change `crate::config::APP_NAME` → `crusty_core::config::APP_NAME`. Keeps writing `selected_account.json` to the frozen dir. |
| `src/services/feed.rs` → `FeedError`, fetch fns, `parse_entries`, `classify`, `sanitize_text`, `is_auth_error`, `is_safe_playlist_id`, `run_yt_dlp` + ~20 pure unit tests | `src/feed.rs` | `FeedError` becomes `pub`. Change `crate::config::is_allowed_youtube_url` → `crusty_core::config::is_allowed_youtube_url`. Imports DTOs from this crate's `model` instead of `crate::ui::state`. **Leave the 3 `feed_cache_*` tests behind** (D4). |
| `src/services/playlist.rs` → `fetch_playlist_tracks`, `fetch_my_mix` | `src/playlist.rs` | Returns `Vec<crusty_core::Track>` / `Vec<MixPlaylist>`. `crate::player::queue::Track` → `crusty_core::Track`; `is_allowed_youtube_url` → core; `extractor` → sibling module. |
| `ui/state.rs` DTOs: `MixPlaylist` (30-34), `PlaylistType` (41-69 incl. `Display`), `FeedPlaylist` (72-85), `FeedSection` (88-104 incl. `CACHE_SCHEMA_VERSION`), `FeedTrack` (107-114) | `src/model.rs` | Promote `pub(crate)` → `pub`. Keep serde derives + field names + `CACHE_SCHEMA_VERSION = 2` byte-identical (cache compat). |

### What STAYS in the TUI

- `ui/state.rs`: `FeedState`, `FeedFocus` (runtime view state) — will `use crusty_yt::{FeedSection, FeedTrack, PlaylistType}`.
- `services/cache_store.rs` (generic `CacheStore<T>`, TUI caching infra) + the 3 `feed_cache_*` tests.
- **All `spawn_blocking`/channel orchestration** in `ui/actions.rs` (`perform_search`, `load_playlist_from_url`, `add_selected_mix_to_queue`, feed fetch dispatch) — these wrap the now-`crusty_yt` sync fns in the TUI's own tasks. UI policy.
- All playback orchestration in `ui/playback.rs` (see D5).

### New crate public API (`crusty-yt`)

```rust
// lib.rs
pub mod extractor;     // VideoInfo, is_valid_video_id, YouTubeExtractor
pub mod browser_auth;  // BrowserAccount, BrowserAuth
pub mod feed;          // FeedError, fetch_*, parse_entries, classify, sanitize_text
pub mod playlist;      // fetch_playlist_tracks, fetch_my_mix
pub mod model;         // PlaylistType, FeedPlaylist, FeedSection, FeedTrack, MixPlaylist

pub type CookieConfig = (bool, String);   // optional readability alias (D3)

pub use extractor::{VideoInfo, YouTubeExtractor, is_valid_video_id};
pub use browser_auth::{BrowserAccount, BrowserAuth};
pub use feed::FeedError;
pub use model::{PlaylistType, FeedPlaylist, FeedSection, FeedTrack, MixPlaylist};
pub use crusty_core::Track;   // convenience re-export
```

`crates/crusty-yt/Cargo.toml`:
```toml
[dependencies]
crusty-core = { path = "../crusty-core" }
serde       = { version = "1.0", features = ["derive"] }
serde_json  = "1.0"
thiserror   = "1.0"
dirs        = "5.0"
tokio       = { version = "1.35", features = ["rt"] }   # spawn_blocking in extractor::search
# NO ratatui, NO crossterm, NO tauri.
```

### Shim strategy (keep TUI paths working)

Replace the TUI files with re-export shims (mirrors `services/download.rs`):

```rust
// crusty-tui/src/youtube/extractor.rs
pub(crate) use crusty_yt::extractor::{VideoInfo, YouTubeExtractor, is_valid_video_id};
// crusty-tui/src/youtube/browser_auth.rs
pub(crate) use crusty_yt::browser_auth::{BrowserAccount, BrowserAuth};
// crusty-tui/src/services/feed.rs
pub(crate) use crusty_yt::feed::*;        // (keep the 3 feed_cache_* CacheStore tests here)
// crusty-tui/src/services/playlist.rs
pub(crate) use crusty_yt::playlist::{fetch_playlist_tracks, fetch_my_mix};
// crusty-tui/src/ui/state.rs  (alongside existing QueueState re-export)
pub(crate) use crusty_yt::{MixPlaylist, PlaylistType, FeedPlaylist, FeedSection, FeedTrack};
```
`crusty-tui/Cargo.toml` gains `crusty-yt = { path = "../crusty-yt" }`.

### Step order (each step ends green)

1. Scaffold empty `crusty-yt` (lib doc only) + add to workspace + add TUI dep (unused). Green.
2. Move `model.rs` DTOs; `ui/state.rs` re-exports them. Green.
3. Move `extractor.rs` + `browser_auth.rs`; shim TUI `youtube/*`. Green.
4. Move `playlist.rs` (+ retarget Track/config). Shim. Green.
5. Move `feed.rs` + its ~20 pure tests; leave `feed_cache_*` in TUI shim. Green.
6. Tighten visibility; `rust-reviewer`; log MEDIUM/LOW to `TECH_DEBT.md`.

### TEST GATE (3.0)

- `cargo test -p crusty-yt` (moved pure tests) pass.
- `cargo test -p crusty` full suite incl. retained `feed_cache_*` — green.
- `crusty-yt` has no ratatui/tauri in the dep tree (grep).
- `cargo test --workspace` + `--no-default-features` green. **181 tests preserved.**
- `cargo clippy --workspace -- -D warnings`.

**Risk: HIGH** (most files touched). Mitigated by the proven shim pattern + per-step greens.

---

## 3.1 — Scaffold `crates/crusty-gui` (Tauri v2 + SvelteKit SPA + Tailwind v4)

**Goal:** runnable empty shell — `cargo tauri dev` opens a window rendering the SPA;
`cargo build --workspace` green; TUI untouched.

### Rust (Tauri) backend

`crates/crusty-gui/Cargo.toml`:
```toml
[package]
name = "crusty-gui"
version = "0.1.0"
edition = "2021"

[lib]
name = "crusty_gui_lib"
crate-type = ["staticlib", "cdylib", "rlib"]

[build-dependencies]
tauri-build = { version = "2" }

[dependencies]
tauri          = { version = "2", features = ["tray-icon"] }
tauri-plugin-fs = "2"
crusty-core    = { path = "../crusty-core", features = ["mpris"] }
crusty-yt      = { path = "../crusty-yt" }
tokio          = { version = "1.35", features = ["rt-multi-thread", "macros", "sync"] }
serde          = { version = "1.0", features = ["derive"] }
serde_json     = "1.0"
```
> Pin exact patch via docs-lookup/Context7 at implementation time; majors are fixed.

Files: `build.rs` (`tauri_build::build()`), `src/lib.rs` (`pub fn run()` builds the
`tauri::Builder`, `.plugin(tauri_plugin_fs::init())`, `.manage(AppState{...})`,
`.invoke_handler(...)`, `.run(...)`), `src/main.rs` (thin), `tauri.conf.json`
(`devUrl=http://localhost:5173`, `frontendDist=../build`, `beforeDevCommand=pnpm dev`,
`beforeBuildCommand=pnpm build`), `capabilities/default.json` (scope `fs:allow-watch`
to `$CONFIG/crusty/theme.css`), `icons/`.

### Frontend (SvelteKit SPA) — `crates/crusty-gui/ui/`

`package.json` (pnpm): adapter-static ^3, @sveltejs/kit ^2, svelte ^5, vite ^6,
tailwindcss ^4, @tailwindcss/vite ^4, @tauri-apps/cli ^2, @tauri-apps/api ^2,
@tauri-apps/plugin-fs ^2.
- `svelte.config.js` → adapter-static `fallback: 'index.html'`.
- `vite.config.js` → `[sveltekit(), tailwindcss()]`; `server:{port:5173,strictPort:true}`; `clearScreen:false`.
- `src/routes/+layout.ts` → `ssr=false; prerender=true`.
- `src/app.css` → `@import "tailwindcss"; @theme { ... }` (tokens in 3.5).
- `src/routes/+page.svelte` placeholder.

### Build/run + system deps

- dev = `cargo tauri dev`; release = `cargo tauri build`. Document `pnpm install` in `ui/`.
- `crates/crusty-gui/SETUP.md`: `webkit2gtk-4.1`, `libayatana-appindicator3` (or `libappindicator3`), `librsvg`, pnpm, Rust, `@tauri-apps/cli`.
- `cargo build --workspace` only compiles the GUI Rust lib (no bundling) → headless CI for core/yt/tui unaffected.

### TEST GATE (3.1)

- `cargo build --workspace` + `cargo test --workspace` green (TUI untouched).
- On webkit machine: `cargo tauri dev` opens window; `pnpm build` emits `ui/build/index.html`.
- CI note: GUI bundling gated to a manual/webkit job.

**Risk: MEDIUM** (toolchain + system deps; no app logic yet).

---

## 3.2 — Audio commands + events bridge

**Wiring:** `AudioEngine` (owns `!Send` rodio thread) in `tauri::State` via `.manage()`;
spawned tasks use `engine.controller()` → `EngineController` (Clone+Send+Sync). Commands
call engine methods. Events from `engine.subscribe()` (watch) + `engine.subscribe_events()`
(broadcast).

- `src/commands/audio.rs`: `#[tauri::command]` toggle_pause/seek_relative/seek_to/set_volume/play/stop/pause/resume/get_snapshot.
- `src/dto.rs`: `SnapshotDto` + pure `From<PlayerSnapshot>` (maps `PlayerState`→string), `AudioEventDto`. Unit-tested.
- In `run()` setup: spawn snapshot-emit task (`rx.changed()` → `app.emit("snapshot", dto)`) + event-emit task (`subscribe_events()` → `app.emit("audio-event", ...)`, `Lagged`→snapshot fallback).
- Frontend `src/lib/stores/player.svelte.ts` (runes): `$state` snapshot, `listen('snapshot'|'audio-event')`, invoke-wrapped actions. `PlayerBar.svelte`.

### TEST GATE (3.2)
Rust unit tests for `SnapshotDto::from` (all states) ≥80% on `dto.rs`; `cargo test --workspace` green; manual volume/seek/pause; TUI green.

**Risk: MEDIUM** (event-loop lifetime / `Lagged`).

---

## 3.3 — `crusty-yt` search / feed / playlist commands + UI + auth

**Wiring:** `YouTubeExtractor::search(q,n).await`; `feed::fetch_*` / `playlist::fetch_*`
(sync → `tauri::async_runtime::spawn_blocking`, mirror TUI `actions.rs`); `BrowserAuth::*`.
Enqueue uses `crusty_core::Queue`; play uses the **orchestrator (D5)**.

- `src/playback.rs` — **reimplemented orchestrator (D5)**: owns `Queue`, `&DownloadManager`,
  `EngineController`, `pending_play_track`. Port of `crusty-tui/src/ui/playback.rs`:
  `play_track_from_cache_or_download` (cache hit→`engine.play`; miss→`downloads.spawn_download`+set pending),
  `play_next/play_previous/play_current_or_first/toggle_pause_or_start`, `ensure_next_tracks_ready`.
  Plus a background task polling `downloads.poll_completion()` → resolve pending → `engine.play(...)`.
- `src/commands/yt.rs`: search/get_feed/expand_playlist/load_playlist_url/get_my_mix/enqueue_tracks/play_track/play_next/play_previous/get_queue.
- `src/commands/auth.rs`: list_accounts/select_account/logout/auth_status.
- Frontend: Search/Queue/Feed/AccountPicker components; queue + auth stores.

### TEST GATE (3.3)
crusty-yt pure tests green; orchestrator unit tests (cache-hit vs spawn decision, lookahead, pending resolution) with `DownloadManager::with_cache` + stub controller; `cargo test --workspace` green; manual search→enqueue→play; **security-reviewer** on auth/cookies (`.arg()` only, 0o600, profile allowlist).

**Risk: HIGH** (orchestration parity — the D5 reimpl is the subtle part).

---

## 3.4 — Close-to-tray + tray menu + MPRIS (`can_raise=true`)

**Wiring:**
- `WindowEvent::CloseRequested { api, .. }` → `window.hide()?; api.prevent_close();`
- `RunEvent::ExitRequested { api, .. }` → `api.prevent_exit()`.
- Tray: `TrayIconBuilder` with a `Menu` ("Show"→`window.show()+set_focus`, "Quit"→`app.exit(0)`). **Always set the menu** (icon invisible otherwise on libappindicator). **Do NOT rely on left-click** (no-op on Linux) — restore via right-click menu.
- MPRIS: `tauri::async_runtime::spawn(serve_mpris(engine.controller(), action_tx, /*can_raise=*/true))`. Route `action_rx` per **D6**; `Raise`→`window.show()+set_focus`.

### ⚠ Required core addition (flag)
`crusty-core::mpris`: add `MprisAction::Raise` (`server.rs:24`); in `raise()` (`server.rs:78`), when `self.can_raise`, `self.act(MprisAction::Raise)`. Additive; TUI (`can_raise=false`) unaffected. Unit test: `raise()` enqueues `Raise` when `can_raise`.

### TEST GATE (3.4)
`cargo test -p crusty-core --features mpris` green incl. new Raise test; **TUI still green**; manual (webkit): close→hides, right-click "Show" restores, "Quit" exits, `playerctl -p crusty play-pause/next/previous` + raise focuses window.

**Risk: MEDIUM** (Linux tray quirks; core change small/additive).

---

## 3.5 — Matugen CSS file-watch + Tailwind v4 `@theme` mapping

**Wiring:** matugen already emits `~/.config/crusty/theme.css` (`--md-sys-color-*`).
Frontend `@tauri-apps/plugin-fs` `watch()` on that path → re-inject `<style>`; Tailwind v4 `@theme` maps tokens.

- `src/app.css`: `@theme { --color-primary: var(--md-sys-color-primary); --color-surface: var(--md-sys-color-surface); ... }` (full set).
- `src/lib/theme.ts`: on mount read+inject `<style id="matugen">`; `watch()` re-read+replace (debounced); fallback to Material-dark defaults if absent.
- `capabilities/default.json`: scope `fs:allow-watch`+read to `$CONFIG/crusty/theme.css`.
- OS light/dark: `matchMedia('(prefers-color-scheme: dark)')`.

### TEST GATE (3.5)
Pure unit test for token-map builder (or snapshot the `@theme` block); manual `matugen image <wp>` while GUI open updates colors live; OS theme toggle follows; `cargo test --workspace` green; TUI untouched.

**Risk: LOW** (frontend + scoped fs permission).

---

## 3.6 — Feature-parity pass + reviews + E2E

- Parity checklist vs TUI: search, enqueue/dequeue, play/pause/seek±10/volume±/next/prev, now-playing (title/artist/progress), resume-on-restart (`try_resume_playback` port), close-to-tray, matugen theme, MPRIS.
- Reviews (parallel): **frontend-reviewer** + **typescript-reviewer** (Svelte/TS), **rust-reviewer** (Tauri backend + orchestrator), **security-reviewer** (auth/cookies/fs scope). Fix CRITICAL+HIGH; log MEDIUM/LOW → `TECH_DEBT.md`.
- E2E (gated, not default CI): `tauri-driver` + WebKitWebDriver smoke. Document webkit dep; mark manual.

### TEST GATE (3.6)
`cargo test --workspace` + `cargo clippy --workspace -- -D warnings` green; `pnpm build` + `cargo tauri build` succeed on webkit machine; TUI 181-test suite green.

---

## v1 Minimal-viable scope (STRICT) vs later

**v1 (must ship):** search · queue add/remove/reorder · play/pause · seek ±10s ·
volume · next/prev · now-playing (title/artist/progress) · resume-on-restart ·
close-to-tray + tray menu · MPRIS (incl. Raise) · matugen theme + OS light/dark ·
shared browser auth (account picker / logout).

**Deferred:** artwork/album metadata (needs `Track` `#[serde(default)]` extension) ·
gapless/crossfade/EQ/visualizer · drag-drop reorder polish · global media-key shortcuts
beyond MPRIS · lyrics · multi-window · auto-update · Windows/macOS bundles (Linux-first) ·
**the D5 shared `PlaybackController` extraction into core** (unifies TUI+GUI orchestration
— do after v1 ships).

---

## Risk table

| Risk | Likelihood | Impact | Mitigation |
|------|------------|--------|------------|
| `crusty-yt` extraction breaks TUI | Med | High | Step-by-step shims (proven in core extraction); `cargo test` green after each move; relocate tests, don't rewrite. |
| Keeping TUI green throughout | Med | High | Shim re-exports preserve every `crate::youtube::*`/`crate::services::*` path; CI gate per sub-phase. |
| `webkit2gtk-4.1` system dep | High (CI) | Med | GUI bundling gated to manual/webkit job; core/yt/tui CI stays headless; document in `SETUP.md`. |
| Linux tray left-click no-op | High | Med | Always set a tray **menu**; restore via right-click "Show"; never depend on left-click. |
| `!Send` rodio in Tauri State | — | — | **Already solved**: engine owns thread; `State` holds `AudioEngine` by-ref, spawned tasks use `EngineController`. Never wrap `OutputStream`. |
| D5 orchestration parity (GUI reimpl) | Med | High | Direct port of `playback.rs`; unit-test cache/spawn/pending decisions; defer shared-controller extraction to post-v1. |
| MPRIS Raise addition regresses TUI | Low | Med | Additive enum variant; TUI uses `can_raise=false`; unit test both paths. |
| Snapshot event flood / `Lagged` | Low | Med | Engine coalesces (`watch`); emit only on `changed()`; handle `broadcast Lagged` with snapshot fallback. |
| Scope creep on UI | Med | Med | Strict v1 checklist above; everything else explicitly deferred. |
| Cache schema drift (`FeedSection`) | Low | Med | Move `CACHE_SCHEMA_VERSION=2` + serde fields byte-identical; keep `feed_cache_*` tests in TUI. |

## Success criteria

- [ ] `crusty-yt` exists; `crusty-core`-only dep (no ratatui/tauri); pure YT tests pass under `cargo test -p crusty-yt`.
- [ ] TUI compiles + **181 tests green** after every sub-phase (relocated tests preserved).
- [ ] GUI: search → enqueue → play/pause/seek/volume/next/prev → now-playing all work.
- [ ] Close-to-tray + right-click restore + Quit; `RunEvent::ExitRequested` prevents stray exit.
- [ ] MPRIS controls + `Raise` focus the window (`MprisAction::Raise` added; core test green).
- [ ] matugen live re-theme + OS light/dark follow.
- [ ] Reviews clean (CRITICAL/HIGH fixed; MEDIUM/LOW in `TECH_DEBT.md`); `clippy -D warnings` green.
- [ ] `pnpm build` + `cargo tauri build` succeed on a webkit2gtk machine.
