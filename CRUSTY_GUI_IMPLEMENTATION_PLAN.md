# Implementation Plan: Crusty Desktop GUI (Phase 3)

> Branch: `feature/crusty-gui`. Supersedes the sketch in `CRUSTY_GUI_PHASE_PLAN.md`.
> **Invariant (non-negotiable):** the `crusty` TUI compiles and all 181 tests stay
> green after **every** sub-phase. No big-bang. Same re-export-shim discipline used
> in `CRUSTY_CORE_EXTRACTION_PLAN.md`.

## Overview

Build `crates/crusty-gui` (Tauri v2 + SvelteKit SPA + Svelte 5 runes + Tailwind v4 +
DaisyUI v5, toolchained with **Bun**, icons via **svelte-heros-v2**, tested with
**Vitest + @testing-library/svelte**) that consumes the existing `crusty-core` audio
engine, MPRIS bridge, and matugen theme. The frontend stack deliberately mirrors the
user's other clients (Discord/Stoat) so components come from DaisyUI rather than being
hand-rolled. Stack details + verified gotchas in the **Frontend Stack Decisions (D10–D14)**.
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
│       └── ui/        Bun · SvelteKit SPA (Svelte 5 runes) · Tailwind v4 + DaisyUI v5
│                      · svelte-heros-v2 icons · Vitest + @testing-library/svelte
└── themes/matugen/    unchanged (GUI bridges ~/.config/crusty/theme.css → DaisyUI vars)
```

---

## Decisions to make BEFORE coding

| # | Decision | Recommendation | Rationale |
|---|----------|----------------|-----------|
| D1 | Does `crusty-yt` absorb the `DownloadManager`? | **No.** | `DownloadManager` already lives in `crusty-core` (`lib.rs:25`, exported). `crusty-yt` only does *extraction/metadata/auth*; downloading audio is core. Confirmed. |
| D2 | Which YT DTOs move vs stay? | **Move** `VideoInfo`, `BrowserAccount`, `FeedPlaylist`, `FeedSection`, `PlaylistType`, `FeedTrack`, `MixPlaylist`, `FeedError`. **Stay** in TUI: `FeedState`, `FeedFocus` (runtime UI state: selected indices, focus, loading flags). | The first set are data/serde models tied to YT content; the second set are ratatui view state. `FeedState` will import the moved DTOs from `crusty_yt`. |
| D3 | `cookie_config` representation | **Keep `Option<(bool, String)>`** (optionally add `pub type CookieConfig = (bool, String);` alias in `crusty-yt` for readability). | Zero-churn; every service fn already takes this exact tuple. Alias is cosmetic — flag, don't block. |
| D4 | Where do the `CacheStore<Vec<FeedSection>>` tests go? | **`CacheStore` stays in TUI** (generic infra over `crusty_core::persistence::write_atomic`). The 3 `feed_cache_*` tests **stay in TUI**; the pure feed-logic tests (`classify`, `parse_entries`, `is_auth_error`, `group_into_sections`, merge logic — ~20 tests) **move with `feed.rs`** into `crusty-yt`. | `CacheStore` is a TUI caching concern, not YT logic. Split the test module along that seam. |
| D5 | **Queue/playback orchestration** (`play_next`/`play_previous`/`toggle_pause_or_start`/`play_track_from_cache_or_download` + `pending_play_track` download-completion poll) | **v1: reimplement a slim orchestrator inside `crusty-gui`** (mirrors `crusty-tui/src/ui/playback.rs`). **Record a follow-up** to extract a shared `PlaybackController` (Queue + DownloadManager + EngineController + pending-track glue) into `crusty-core` to kill divergence. | These ~150 lines are *UI policy* today, not in core. Extracting them properly is its own refactor with TUI-parity risk; doing it inside the GUI scaffold first de-risks the GUI, and the follow-up can unify later. **This directly drives MprisAction handling (D6).** ⚠ Verified during 3.3a planning: `DownloadManager` is **NOT `Clone`** (owns an `mpsc::UnboundedReceiver`) → the orchestrator OWNS it (no clone to the poll task); `subscribe_events()` is on `AudioEngine` not `EngineController`. See §3.3a for the final design. |
| D6 | GUI MprisAction routing | Map `PlayPause→toggle_pause_or_start`, `Next→play_next`, `Previous→play_previous`, `Play→play_current_or_first`, `Stop→engine.stop`, `Quit→app.exit`, **`Raise→window.show()+set_focus`** — exactly mirroring TUI `app.rs:540-543`. | Same contract the keyboard uses ⇒ external control == in-app control. Requires the orchestrator from D5 and the **new `MprisAction::Raise`** (3.4). |
| D7 | MPRIS `Raise` | **Add `MprisAction::Raise`** to `crusty-core::mpris` and have `raise()` send it when `can_raise`. | `server.rs:78` `raise()` is currently a no-op; the enum has no `Raise`. Small, additive, keeps TUI (which uses `can_raise=false`) unaffected. |
| D8 | Frontend ↔ backend transport | **Commands** for actions (search/queue/transport); **events** (`app.emit`) for the snapshot stream + audio events. | Idiomatic Tauri; avoids polling. |
| D9 | New config dir | **`~/.config/crusty/`** for GUI-specific state/theme; **never** touch the frozen `~/.config/youtube-music-player/`. But `BrowserAuth` writes `selected_account.json` into the frozen dir (via `APP_NAME`) — **shared between TUI and GUI by design** (single sign-in). | Auth must be shared; everything else GUI-local. |

### Frontend Stack Decisions (D10–D14) — LOCKED, verified via docs-lookup (2026)

Reuses the user's existing client stack (same as their Discord/Stoat clients) → less
custom component code, fewer bespoke widgets, visual consistency.

| # | Decision | Choice | Rationale / gotcha |
|---|----------|--------|--------------------|
| D10 | Toolchain | **Bun** (runtime + pkg mgr). `bun install`, `bun run dev/build`, `bun run tauri …`. Tauri `before*Command` = `bun run dev`/`bun run build`. | Matches the user's other clients. Bun officially documented in Tauri v2 (Mar 2025). Gotcha (macOS/iOS only, N/A on Linux): Xcode build phase needs absolute `bun` path. |
| D11 | Framework | **SvelteKit (adapter-static SPA) + Svelte 5 runes.** `fallback:'index.html'`; **`ssr=false` ONLY**. | ⚠ **Correction to earlier plan:** do NOT set `prerender=true` — it triggers SSG at build time where Tauri APIs don't exist. `ssr=false` alone gives the SPA. |
| D12 | CSS / components | **Tailwind v4 + DaisyUI v5** + component library. CSS-first: no `tailwind.config.js`; `@plugin "daisyui"` in `app.css`. | DaisyUI v5 targets Tailwind v4. v5 renamed all theme vars `--p`→`--color-primary`, etc. Use DaisyUI components (`btn`, `card`, `range`, `menu`, `list`, `progress`, `modal`, `navbar`) instead of hand-rolling — slashes 3.2/3.3/3.6 component work. |
| D13 | Icons | **svelte-heros-v2 (^3, runes-native, Heroicons v2).** API: `<Icon src={Play} class="size-6" />`. | The originally-named `svelte-hero-icons` is stale (Jul 2024) + compat-mode only. `svelte-heros-v2` is Svelte 5 runes-native, actively maintained (Dec 2025), same `<Icon src=…/>` API. |
| D14 | Tests | **Vitest ^4 two-project setup.** (a) **jsdom** project for pure-logic `.ts`/`.svelte.ts` (theme map, snapshot DTO, store reducers) via `@testing-library/svelte` + its `svelteTesting()` plugin; (b) **browser** project (`vitest-browser-svelte` ^2 + Playwright/chromium) for real component render/interaction tests. | Latest is Vitest **4** (not 3). The Svelte team now defaults `sv add vitest` to **browser mode** — jsdom "doesn't support Svelte 5 runes properly" for *components*, but is fine + lighter for pure rune/logic `.svelte.ts`. `svelteTesting()` auto-adds `resolve.conditions:['browser']` + cleanup (no manual condition hack needed). **3.1 smoke test = jsdom logic test only** (defers Playwright to 3.2/3.6 when real components exist). |

> **Matugen ↔ DaisyUI bridge (affects D12 + §3.5):** `var()` references **cannot** live
> inside the build-time `@plugin "daisyui/theme" {}` block. The matugen
> `--md-sys-color-*` tokens are bridged at **runtime** in a plain CSS rule:
> `[data-theme="crusty"] { --color-primary: var(--md-sys-color-primary); --color-base-100: var(--md-sys-color-surface); … }`.
> The `@plugin` block carries only static fallback colors. This makes live re-theme
> trivial (swap the injected `--md-sys-color-*` block; DaisyUI vars re-resolve).
>
> **Static fallback palette (no matugen on the user's machine).** When matugen is
> unavailable (no `~/.config/crusty/theme.css`, or no wallpaper to derive from), the
> `@plugin "daisyui/theme"` block ships these hard-coded brand colors. When matugen IS
> present we let it generate from the wallpaper and the runtime bridge overrides these.
>
> | Hex | RGB | Suggested DaisyUI role |
> |-----|-----|------------------------|
> | `#ecba91` | (236,186,145) | `--color-base-200` / light surface |
> | `#db7741` | (219,119,65)  | `--color-primary` |
> | `#d4b98f` | (212,185,143) | `--color-base-300` / muted |
> | `#904d29` | (144,77,41)   | `--color-primary-content` / dark accent |
> | `#ff9b48` | (255,155,72)  | `--color-accent` / highlight |
>
> (Role mapping is a starting point — finalize during §3.5 against contrast/readability;
> the warm amber `#db7741`→`#ff9b48` range is the brand spine.)

### Pinned versions (verified live via npm/crates.io, 2026; pin majors, use `^` for patches)

**Local env confirmed:** webkit2gtk-4.1 2.52.4 · librsvg 2.62.3 · libayatana-appindicator
0.5.94 (Arch pkg `libayatana-appindicator`, NOT `…3`; provides `ayatana-appindicator3-0.1`
pkg-config — Tauri links cleanly) · Bun 1.3.14. **No system deps to install.**

Rust (crates.io):
- `tauri` **2.11.2**, `tauri-build` **2.6.2**, `tauri-plugin-fs` **2.5.1**.

Frontend (npm latest; peer-deps cross-checked — all align on Vite 8 / Svelte 5):
- `svelte` 5.56 · `@sveltejs/kit` 2.63 · `@sveltejs/adapter-static` 3.0 ·
  `@sveltejs/vite-plugin-svelte` **7.1** (peer: vite ^8, svelte ^5.46) · `vite` **8.0** ·
  `typescript` **6.0**.
- `tailwindcss` 4.3 · `@tailwindcss/vite` 4.3 (peer vite ^5/6/7/8) · `daisyui` 5.5.
- `svelte-heros-v2` 3.0.
- `vitest` **4.1** · `@testing-library/svelte` 5.3 (peer svelte ^5; provides `svelteTesting()`
  vite plugin) · `@testing-library/jest-dom` 6.9 · `jsdom` 29 · *(browser mode, added later:
  `vitest-browser-svelte` 2.1 (peer vitest ^4) + `@vitest/browser` + `playwright`)*.
- `@tauri-apps/cli` 2.11 · `@tauri-apps/api` 2.11 · `@tauri-apps/plugin-fs` 2.5.

> ⚠ **Deltas from the earlier plan draft:** Vite **8** (not 6), Vitest **4** (not 3),
> TypeScript **6**, vite-plugin-svelte **7**. The Svelte-5 jsdom `mount()` hack is now
> handled by `svelteTesting()` automatically (no manual `resolve.conditions`).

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

## 3.1 — Scaffold `crates/crusty-gui` (Tauri v2 + Bun/SvelteKit SPA + DaisyUI v5) — ✅ DONE

> **Status: COMPLETE.** Layout: frontend at `crates/crusty-gui/`, Rust at
> `crates/crusty-gui/src-tauri/` (workspace member). Rust GUI lib compiles (tauri
> 2.11.2 + tray-icon + libayatana-appindicator + webkit2gtk all link). Frontend
> installed via Bun (exact pinned versions) + builds: adapter-static SPA → `build/`
> with `index.html` fallback, DaisyUI v5 classes compiled, svelte-heros-v2 icons
> render, `ssr=false`-only layout. Gates green: `cargo build --workspace` +
> `cargo test --workspace` (181), `bun run test` (Vitest jsdom, 5), `bun run check`
> (0 errors). `SETUP.md` documents deps incl. the Arch `libayatana-appindicator`
> (no `3`) vs Debian `libayatana-appindicator3` naming. **Note:** svelte-heros-v2 v3
> exports icons as individual components (`import { Play } from 'svelte-heros-v2'` →
> `<Play class="size-5" />`), NOT the `<Icon src=…/>` API. Next: **3.2 audio bridge**.

**Goal:** runnable empty shell — `bun run tauri dev` opens a window rendering the
DaisyUI-styled SPA; `cargo build --workspace` green; `bun run test` green; TUI untouched.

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
tauri-build = "2"          # 2.6.2

[dependencies]
tauri           = { version = "2", features = ["tray-icon"] }   # 2.11.2
tauri-plugin-fs = "2"      # 2.5.1
crusty-core     = { path = "../crusty-core", features = ["mpris"] }
crusty-yt       = { path = "../crusty-yt" }
tokio           = { version = "1.35", features = ["rt-multi-thread", "macros", "sync"] }
serde           = { version = "1.0", features = ["derive"] }
serde_json      = "1.0"
```
> Versions verified live (2026): tauri 2.11.2, tauri-build 2.6.2, tauri-plugin-fs 2.5.1.
> `cargo` resolves the latest 2.x patch; majors fixed.

Files: `build.rs` (`tauri_build::build()`), `src/lib.rs` (`pub fn run()` builds the
`tauri::Builder`, `.plugin(tauri_plugin_fs::init())`, `.manage(AppState{...})`,
`.invoke_handler(...)`, `.run(...)`), `src/main.rs` (thin), `tauri.conf.json`
(`devUrl=http://localhost:5173`, `frontendDist=../build`, **`beforeDevCommand=bun run dev`**,
**`beforeBuildCommand=bun run build`**), `capabilities/default.json` (scope `fs:allow-watch`
to `$CONFIG/crusty/theme.css`), `icons/`.

### Frontend stack (LOCKED — see §Frontend Stack Decisions below) — `crates/crusty-gui/ui/`

**Toolchain: Bun.** **SvelteKit (adapter-static SPA) + Svelte 5 runes + Tailwind v4 +
DaisyUI v5 + svelte-heros-v2 (Heroicons) + Vitest + @testing-library/svelte.**

`package.json` devDeps (install via `bun add -D`; versions from §Pinned versions):
`@sveltejs/kit@^2`, `@sveltejs/adapter-static@^3`, `@sveltejs/vite-plugin-svelte@^7`,
`svelte@^5`, `vite@^8`, `typescript@^6`, `tailwindcss@^4`, `@tailwindcss/vite@^4`,
`daisyui@^5`, `svelte-heros-v2@^3`, `@tauri-apps/cli@^2`, `@tauri-apps/api@^2`,
`@tauri-apps/plugin-fs@^2`, `vitest@^4`, `@testing-library/svelte@^5`,
`@testing-library/jest-dom@^6`, `jsdom@^29`.
`package.json` scripts: `"dev": "vite dev"`, `"build": "vite build"`,
`"test": "vitest run"`, `"tauri": "tauri"`.

- `svelte.config.js` → `adapter-static({ fallback: 'index.html' })` + `vitePreprocess()`.
- `vite.config.ts` → plugins `[sveltekit(), tailwindcss(), svelteTesting()]` (tailwind
  **after** sveltekit; `svelteTesting` from `@testing-library/svelte/vite` auto-adds
  `browser` to `resolve.conditions` + auto-cleanup — no manual condition hack);
  `server:{ port:5173, strictPort:true }`; `clearScreen:false`;
  `test:{ environment:'jsdom', setupFiles:['./vitest-setup.ts'] }`.
- `vitest-setup.ts` → `import '@testing-library/jest-dom/vitest';`.
- `src/routes/+layout.ts` → **`export const ssr = false;` ONLY** (⚠ do **NOT** set
  `prerender = true` — triggers SSG where Tauri APIs are unavailable).
- `src/app.css` → `@import "tailwindcss"; @plugin "daisyui"; @plugin "daisyui/theme" { name:"crusty"; default:true; … }`
  (static fallback colors; matugen `var()` bridge added at runtime in 3.5 — see §3.5).
- `src/routes/+layout.svelte` → set `data-theme="crusty"` on `<html>` (via `app.html` or
  a `$effect`); import `app.css`.
- `src/routes/+page.svelte` → placeholder using a DaisyUI component (e.g. `card`+`btn`) +
  one `svelte-heros-v2` icon (smoke-test the stack).
- `src/lib/format.ts` + `src/lib/format.test.ts` → one tiny pure-logic Vitest test (e.g.
  `formatDuration(secs)`) to prove the **jsdom** runner works without pulling Playwright.
- No `tailwind.config.js` (Tailwind v4 is CSS-first; `@tailwindcss/vite` auto-scans).
- Browser-mode component tests (`vitest-browser-svelte` + Playwright) deferred to 3.2/3.6.

### Build/run + system deps

- dev = `bun run tauri dev` (or `bun tauri dev`); release = `bun run tauri build`.
  Document `bun install` in `ui/`.
- `crates/crusty-gui/SETUP.md`: `webkit2gtk-4.1`, `libayatana-appindicator3`
  (or `libappindicator3`), `librsvg`, **Bun**, Rust, `@tauri-apps/cli` (via Bun devDep).
- `cargo build --workspace` only compiles the GUI Rust lib (no bundling) → headless CI
  for core/yt/tui unaffected.

### TEST GATE (3.1)

- `cargo build --workspace` + `cargo test --workspace` green (TUI untouched).
- `bun run test` (Vitest, jsdom project) green — one pure-logic test (`formatDuration`)
  proves the runner + `svelteTesting()` config work. (No Playwright/browser-mode yet.)
- Local (webkit present): `bun run tauri dev` opens a window rendering a DaisyUI-styled
  page (card+btn) with a `svelte-heros-v2` icon; `bun run build` emits `ui/build/index.html`.
- CI note: GUI Rust lib compiles headless; full `tauri build` bundling + browser-mode
  Vitest gated to a manual/webkit job.

**Risk: MEDIUM** (toolchain + system deps; no app logic yet).

---

## 3.2 — Audio commands + events bridge — ✅ DONE

> **Status: COMPLETE.** Rust: `AppState{engine}` managed; 8 transport commands via
> `controller()`; `dto.rs` (`SnapshotDto`/`AudioEventDto` + `From`, 7 unit tests);
> `setup()` spawns watch→`"snapshot"` + broadcast→`"audio-event"` emit tasks
> (Lagged→skip, Closed→break). Frontend: `types.ts`, runes class store
> `player.svelte.ts` (guarded dynamic Tauri import → import-safe in Vitest), DaisyUI
> `PlayerBar.svelte` (transport/seek/volume + heros icons), wired in `+page`.
> Reviews: rust-reviewer APPROVE (no CRIT/HIGH); frontend-reviewer 2 HIGH fixed
> (`$effect` cleanup; transport aria-labels) + dev invoke-logging + device-unavailable
> handling; 6 MEDIUM/LOW → TECH_DEBT. Gates green: cargo test --workspace **188**,
> bun check 0, Vitest 5, clippy clean. Next: **3.3 YT search/feed/playlist + orchestrator**.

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

## 3.3a — Playback orchestrator (`src-tauri/src/playback.rs`) — HIGHEST RISK, TDD-first — ✅ DONE

> Planned by `planner` + concurrency vetted by `architect` (APPROVE-WITH-CHANGES).
> **Corrects two D5 errors:** (1) `DownloadManager` is **NOT `Clone`** (owns an
> `mpsc::UnboundedReceiver`) → the orchestrator must **own** the single instance, no
> clones to the poll task. (2) `subscribe_events()` is on `AudioEngine`, **not**
> `EngineController` → the TrackEnded auto-advance hook lives in the existing event
> bridge task (holds `state.engine()`), not the controller.

**Mirrors `crusty-tui/src/ui/playback.rs` + the app.rs run-loop poll, verbatim policy.**

### Trait seams (in `playback.rs`; local traits over foreign types → orphan-rule OK)
- `trait Player` — `play(path,title,artist,dur_secs:f64)`, `toggle_pause/stop/seek_to/set_volume`, `snapshot()->PlayerSnapshot`. `impl Player for EngineController`.
- `trait Downloads` — `get_cached_file/is_cached/spawn_download/remove_from_cache/ensure_next_tracks_ready/get_cache_snapshot` (`&self`) + `poll_completion(&mut self)`. `impl Downloads for DownloadManager`.
- `trait StatusSink` — `emit(PlaybackStatus{Info|Error})` for **background-origin** messages (download done/failed, resume, track-ended). Real impl wraps `AppHandle` → emits a new `"playback-status"` event.
- `EngineController` can't be stubbed (private ctor) and real `spawn_download` fires yt-dlp → these seams are **mandatory** for device-free/yt-dlp-free unit tests.

### Controller (generic for zero-cost dispatch)
```
struct PlaybackController<P:Player, D:Downloads, S:StatusSink> {
  queue: Queue, downloads: D /*OWNED*/, player: P, persistence: PersistenceService,
  status: S, cookie_config: Option<(bool,String)>,
  pending_play_track: Option<Track>, currently_downloading: Option<String>,
}
type RealController = PlaybackController<EngineController, DownloadManager, AppStatusSink>;
```
**Status policy:** command-origin failures → method returns `Err(String)` (handler
surfaces to frontend); background-origin → `StatusSink` event. Two non-overlapping channels.

### Methods (the 8 behaviors + helpers)
`play_track_from_cache_or_download(&mut, &Track)`; `play_next/play_previous/play_current_or_first/toggle_pause_or_start/play_track_at_index(&mut)->Result<(),String>` (all **clear pending+currently_downloading FIRST**); `handle_download_completion(&mut, video_id, Result<path,err>)` (Ok-match→play+clear+lookahead; Err-match→status+clear; **both** then RETRY-PENDING: `pending set && !is_cached && currently_downloading.is_none()` → spawn); `poll_downloads(&mut)` (prod I/O wrapper); `try_resume_playback(&mut)`; `on_track_ended(&mut)`; `enqueue/play_track_now/queue_list/set_cookie_config`. Drops the TUI expanded-queue branch (→ `play_track_at_index` command instead).

### Concurrency (architect-approved + 5 changes applied)
- `AppState { engine: AudioEngine, playback: std::sync::Mutex<RealController> }`.
- **`std::sync::Mutex`** (not tokio): all methods sync; the `!Send` guard *compiler-enforces*
  "never await under lock". Poison-tolerant `lock().unwrap_or_else(|e| e.into_inner())`.
- Three entry points share the one lock: (1) transport commands, (2) 100ms poll task, (3) TrackEnded hook in the event bridge.
- **CHANGE 1 — fs write OUT of the lock:** under guard, mutate + `take_dirty_cache_snapshot()->Option<_>`; drop guard; `save_atomic()` after. Dirty-flag-gated so no rewrite when unchanged.
- **CHANGE 2 — async by transitive reachability:** every command that can reach `spawn_download` (`play_*`, `toggle`, `play_track_*`) must be `#[tauri::command] async` (else `tokio::spawn` inside `spawn_download` panics "no reactor"). Pure ones (`pause/resume/stop/seek_*/set_volume/get_snapshot/get_queue/remove_from_queue/enqueue`) stay sync.
- **CHANGE 3 — bridge task on `tauri::async_runtime::spawn`** (not `std::thread`): TrackEnded→play_next→spawn_download needs a tokio context.
- **CHANGE 4 — `.manage()` BEFORE spawning tasks** inside `setup()` (build AppState in setup since StatusSink needs AppHandle; tasks call `state::<AppState>()`).
- **CHANGE 5 — DROP the TUI 100ms post-download sleep** (file is validated complete before `poll_completion` yields the path). Documented fallback: return `FreshPlay`, `sleep(100ms).await` OUTSIDE the lock in the poll task, play via a cloned `EngineController`. This is the sanctioned escape-hatch for any future await-needing op.
- No deadlock/reentrancy: single lock; engine cmds are fire-and-forget (no sync callback); std Mutex non-reentrant and no same-stack re-lock path.

### Unit tests (40, RED-first) — device-free via SpyPlayer + FakeDownloads(in-mem cache) + RecordingStatusSink + real `Queue` + real `PersistenceService::from_dir(tempdir)` + real temp files for the `Path::exists()` check
Cover: cache-hit-vs-spawn (1–5), play_next/prev/current/index + clear-pending-first + limit_history (6–20), toggle branches (15–17), download completion Ok/Err/no-pending (21–25), RETRY-PENDING guard exactly (26–28), cache-snapshot persistence (29–30), resume all paths (31–37), on_track_ended empty/non-empty (38–39), poll_downloads wiring (40).

### Step order (each ends `cargo test --workspace` green + TUI untouched)
1. Traits + empty `PlaybackController` + `impl Player/Downloads`. Compile-only.
2. Test doubles + all 40 RED tests.
3. central play → 1–5 GREEN. 4. nav methods → 6–20. 5. toggle → 15–17. 6. completion+poll → 21–30,40. 7. resume + on_track_ended → 31–39. **All 40 green.**
8. Extend `AppState` + build in `setup()` + `manage()` first. 9. poll task + TrackEnded hook on async runtime + `try_resume_playback` once in setup.

### TEST GATE (3.3a)
40 unit tests green, ≥80% coverage on `playback.rs`; one integration test (real engine + real `DownloadManager::with_cache` + temp file → cache-hit `play_track_now` → `engine.snapshot()` transitions, `#[cfg_attr(ci, ignore)]` if no audio); `cargo test --workspace` green; TUI diff = 0.

**Risk: HIGH** (orchestration parity — the subtle part). Mitigated by the trait-seam test
suite + verbatim policy port + the architect-vetted lock model.

---

## 3.3b — `crusty-yt` search / feed / playlist commands + UI + auth — ✅ DONE (smoke-tested live)

**Wiring:** `YouTubeExtractor::search(q,n).await`; `feed::fetch_*` / `playlist::fetch_*`
(sync → `tauri::async_runtime::spawn_blocking`, mirror TUI `actions.rs`); `BrowserAuth::*`.
Enqueue uses the orchestrator's `enqueue`; play uses the **3.3a orchestrator** commands.

- `src/commands/yt.rs`: search/get_feed/expand_playlist/load_playlist_url/get_my_mix/enqueue_tracks/play_track_now/play_track_at_index/play_next/play_previous/play_pause/get_queue/remove_from_queue.
- `src/commands/auth.rs`: list_accounts/select_account/logout/auth_status (sets orchestrator `cookie_config`).
- Frontend: Search/Queue/Feed/AccountPicker components (DaisyUI); queue + auth stores.

### TEST GATE (3.3b)
crusty-yt pure tests green; `cargo test --workspace` green; manual search→enqueue→play;
**security-reviewer** on auth/cookies (`.arg()` only, 0o600, profile allowlist).

**Risk: MEDIUM** (mostly plumbing once 3.3a lands).

---

## 3.4 — Close-to-tray + tray menu + MPRIS (`can_raise=true`) — ✅ DONE (manual QA pending)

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

## 3.5 — Matugen CSS file-watch → DaisyUI runtime theme bridge

**Wiring:** matugen already emits `~/.config/crusty/theme.css` (`--md-sys-color-*`).
Frontend `@tauri-apps/plugin-fs` `watch()` on that path → re-inject `<style>`. DaisyUI
v5 theme colors are bridged to those tokens at **runtime** (NOT inside the build-time
`@plugin "daisyui/theme"` block — `var()` can't resolve there).

- `src/app.css` (static, build-time): `@plugin "daisyui/theme" { name:"crusty"; default:true;
  color-scheme:dark; --color-primary: <static fallback>; --color-base-100: <fallback>; … }`
  → ships sane Material-dark fallbacks so the app is styled even before matugen runs.
- `src/app.css` (runtime bridge, plain CSS rule): `[data-theme="crusty"] {
  --color-primary: var(--md-sys-color-primary); --color-primary-content: var(--md-sys-color-on-primary);
  --color-base-100: var(--md-sys-color-surface); --color-base-content: var(--md-sys-color-on-surface);
  --color-secondary/accent/neutral/info/success/warning/error + -content: var(--md-sys-color-…); }`
  → DaisyUI components re-resolve automatically whenever the injected `--md-sys-color-*`
  block changes.
- `src/lib/theme.ts`: on mount, read `theme.css` + inject `<style id="matugen">` (the
  `--md-sys-color-*` definitions); `watch()` → re-read + replace the style el (debounced);
  if the file is absent, the static DaisyUI fallbacks in `app.css` cover it (no crash).
  **Pure, unit-testable builder** `buildMatugenStyle(cssText) → sanitized <style> body`
  (strip anything that isn't a `--md-sys-color-*` decl — defense-in-depth on file input).
- `capabilities/default.json`: scope `fs:allow-watch` + read to `$CONFIG/crusty/theme.css` only.
- OS light/dark: `matchMedia('(prefers-color-scheme: dark)')` → toggle `color-scheme`
  / a `crusty-light` vs `crusty-dark` DaisyUI theme variant (matugen can emit both).

### TEST GATE (3.5)
**Vitest** unit tests for `buildMatugenStyle` (maps/sanitizes tokens; handles missing
file → fallback); manual `matugen image <wp>` while GUI open updates DaisyUI colors live;
OS theme toggle follows; `cargo test --workspace` green; TUI untouched.

**Risk: LOW** (frontend + scoped fs permission).

---

## 3.6 — Feature-parity pass + reviews + E2E

- Parity checklist vs TUI: search, enqueue/dequeue, play/pause/seek±10/volume±/next/prev, now-playing (title/artist/progress), resume-on-restart (`try_resume_playback` port), close-to-tray, matugen theme, MPRIS.
- Reviews (parallel): **frontend-reviewer** + **typescript-reviewer** (Svelte 5 runes / TS / DaisyUI usage), **rust-reviewer** (Tauri backend + orchestrator), **security-reviewer** (auth/cookies/fs scope). Fix CRITICAL+HIGH; log MEDIUM/LOW → `TECH_DEBT.md`.
- Vitest suite (unit + component) green; component tests cover the player bar, search, and queue list (DaisyUI-based) rendering + interactions.
- E2E (gated, not default CI): `tauri-driver` + WebKitWebDriver smoke. Document webkit dep; mark manual.

### TEST GATE (3.6)
`cargo test --workspace` + `cargo clippy --workspace -- -D warnings` green; `bun run test`
(Vitest) green; `bun run build` + `bun run tauri build` succeed on webkit machine;
TUI 181-test suite green.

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

## 3.4 live smoke-test feedback — NEXT SESSION START HERE

Validated 3.4 on Hyprland/Wayland: exit-to-tray + restore work; MPRIS/tray functional.
Two follow-ups for next session:
- **[HIGH-UX] Queue management + Library "feel off"** — needs a focused look (exact
  symptoms TBD — re-run and observe: queue reorder/refresh timing? library expand/add
  behavior? badge state? duplicate/ordering?). Start here next session: reproduce, narrow,
  fix. Most of the app is "decent".
- **[MED-UX] Esc should return to the previous state/tab** — currently `Esc` only closes
  the help overlay (`keyboard.ts handleKey`); it does NOT "go back" otherwise. Expected
  (mirrors TUI `Esc → previous_view`): with help closed, `Esc` should return to the last
  tab (track a `previousTab` in `+page.svelte`), and/or blur the search box / clear focus.
  Decide the exact GUI semantics (tabs aren't modal like the TUI's views) then wire it into
  `KeyContext`. Keyboard otherwise solid (seek/volume/search/`/`/`?` all work).
- **[LOW] `libayatana-appindicator` deprecation warning** at tray init — `libayatana-
  appindicator-glib` (AUR 2.0.1-2) is the GTK-free successor. System-dep concern, not
  Crusty code; logged in TECH_DEBT for the 3.6 packaging pass.

## 3.3 live smoke-test feedback (punch list) — captured after first real-window run

Run: `cd crates/crusty-gui && bun run tauri dev` (note: bare `bun tauri dev` fails — must be
`bun run tauri dev`). Validated on Hyprland/Wayland, CachyOS, AMD RX 7600.

**Works end-to-end:** search · enqueue · queue view + click-to-play-at-index · library/feed
(Saved Mixes, My Playlists incl PODS/Saved Private/etc, Liked Music with track counts) ·
account picker (multiple Zen profiles detected) · seek ±10s · volume · auto-advance. Verdict:
"GUI pretty good", "workable".

Backlog (do before/with 3.6 polish):

1. ~~**[HIGH-UX] Download/buffering not visualized.**~~ ✅ DONE (commits bfb1e56/69bac1f/e8da5c1).
   PlaybackStatus gained DownloadStarted/DownloadFinished; orchestrator emits them (incl. the
   abandon-on-navigation case so the spinner never sticks); player store tracks `downloading`;
   PlayerBar shows a spinner + "Downloading: <title>". 9 new orchestrator tests; rust +
   frontend reviews passed.
2. **[MED-UX] Account dropdown clips the window edge.** `dropdown-end` still overflows on the
   right in the Tauri webview. Fix width/positioning (or switch to a JS-positioned popover) so
   it stays inside the window.
3. **[MED] No history view, no playlist management.** Feed is read-only browse+enqueue. The TUI
   exposes history; the GUI doesn't yet. Playlist create/add-to/remove also absent. (History is
   v1-adjacent; playlist *management* may be post-v1 — decide during 3.6.)
4. **[LOW-UX] General visual polish** — spacing/hierarchy on queue + library; the `ul.menu`-as-
   layout LOW from the frontend review (TECH_DEBT) overlaps here.

---

## 3.3c — Full TUI→GUI feature-parity backlog (from two `explore` deep-dives)

Two read-only audits produced this: (1) TUI feature/keymap inventory vs GUI; (2) `crusty-core`/
`crusty-yt` public-API surface. **Key finding: ~95% of parity is GUI wiring over EXISTING public
APIs.** Only a handful of trivial core additions + one `CacheStore` port are net-new Rust.

### Net-new shared-crate code required (small, TDD in core)
| Item | Add to | Size | Needed by |
|------|--------|------|-----------|
| `Queue::clear(&mut self)` | core/queue.rs | ~3 ln | clear-queue |
| `Queue::contains_video_id(&self, &str) -> bool` | core/queue.rs | ~5 ln | enqueue dedup |
| `Queue::move_track(from, to)` | core/queue.rs | ~15 ln | drag-reorder (post-v1) |
| `impl From<FeedTrack> for Track` | yt/model.rs | ~10 ln | feed enqueue (de-dup TS hand-roll) |
| `DownloadManager::active_video_ids() -> Vec<String>` | core/download.rs | ~5 ln | cache-stats titles (optional) |
| Port `CacheStore<T>` (TTL + schema ver) → **pub** | TUI→core | ~150 ln | feed disk cache (M2) |

Everything else below = pure GUI (Tauri command / orchestrator wiring / Svelte). Already-public
APIs confirmed: `Queue::{remove_at,get_history,clear_history,remove_history_at,restore_queue}`,
all `PersistenceService::{save,load}_{queue,history,playback_state}`, `DownloadManager::{abort_all,
cleanup_old_downloads,active_count,cached_count,trigger_hover_download}`, `EngineController::{seek_to,
seek_relative,...}`, `serve_mpris`, `fetch_my_mix`, `is_allowed_youtube_url`, `MAX_TRACK_DURATION_SECS`,
`STARTUP_DOWNLOAD_COUNT`, `FEED_CACHE_TTL_SECS`.

### HIGH — data loss / broken core workflow
- ~~**P1 — Lifecycle persistence (THE BIG ONE).**~~ ✅ DONE (3.3c-1) + LIVE-VALIDATED (queue +
  position + volume restore on reopen; no orphaned yt-dlp). Orchestrator `save_state()`
  (PlaybackState from live snapshot + history + queue, best-effort error collection) +
  `load_queue_from_disk()` (URL-validated restore + startup prefetch) + `abort_downloads()`.
  Wired: `setup()` does cleanup_old_downloads → load_queue → resume; `CloseRequested` hook does
  abort + save. 11 TDD tests, rust-reviewer APPROVE. Covers H1/H2/H3 + M10 + M-prefetch + M-cleanup.
- ~~**P2 — Remove-from-queue.**~~ ✅ DONE (3.3c-2). `remove_from_queue(index)` + `clear_queue`
  commands + per-row delete button + Clear button in `Queue.svelte`. Bundled M-dedup
  (enqueue skips duplicates via new `Queue::contains_video_id`; new `Queue::clear`). Both
  reviewers APPROVE; core additive (TUI untouched). Also covers M-dedup.
- ~~**P3 — Keyboard controls.**~~ ✅ DONE (3.3c-3). `lib/keyboard.ts` pure `handleKey` dispatch +
  `svelte:window` wiring: Space (smart play/pause), n/p, ←→ seek ±10s, ↑↓ volume ±1%
  (Shift ±5%), `/` focus search, `?`/Esc help overlay (native `<dialog>`, focus trap +
  return). Interactive-target + modifier guards (HIGH a11y fix from review). 16 unit
  tests. (List-nav j/k + Enter deferred — clicking covers it; revisit if needed.)
- ~~**P4 — History view.**~~ ✅ DONE (3.3c-4). History tab + `History.svelte` (replay-on-click,
  Clear); orchestrator `history`/`clear_history`/`play_from_history` (sets current — no
  now-playing/resume desync); `get_history`/`clear_history`/`play_from_history` commands.
- ~~**P5 — Load playlist from URL.**~~ ✅ DONE (3.3c-4). Playlist-URL form in `Queue.svelte` →
  `enqueue_playlist_url` (fetch outside lock, dedup-enqueue) → `enqueue_tracks`. Both reviewed
  (rust H1 + frontend HIGH fixed).

### MED — feature completeness
- **M-mix — My Mix / personal mixes panel** — ⏳ `get_my_mix` command + `MixPlaylistDto` DONE
  (3.3c-5); Library UI panel still to surface it.
- **M-feedcache — Feed disk cache (30-min TTL)** — port `CacheStore`; GUI currently re-fetches
  yt-dlp every Library open.
- ~~**M-dedup — Queue dedup**~~ ✅ DONE (3.3c-2).
- ~~**M-musiconly — Music-only >7min filter toggle**~~ ✅ DONE (3.3c-5; Search toggle).
- ~~**M-prefetch — Startup prefetch** current+next 5~~ ✅ DONE (3.3c-1).
- ~~**M-cleanup — `cleanup_old_downloads()` on startup.**~~ ✅ DONE (3.3c-1).
- ~~**M-playnow — "play now"** (clears queue, plays one track)~~ ✅ DONE (3.3c-5; on search results).
- **M-imported — ✓ on already-imported playlists.** ⬜ deferred (frontend Set tracking).
- ~~**M-searchclear**~~ ❌ WON'T DO — intentional GUI divergence (persistent search box keeps
  the query so the user can refine; the TUI cleared it only because its search modal vanished).

### LOW — polish
MPRIS (→ folds into 3.4) · help overlay (`?`) · cache-stats indicator (`active_count`/`cached_count`)
· status auto-clear (5s) · feed detail pane + playlist-type color · hover-download on far jumps ·
AccountPicker keyboard nav · blocking "sign in" CTA when unauthenticated · playback visualizer.

### Suggested execution order
**3.3c-1:** P1 lifecycle persistence (highest impact, fixes the data-loss you hit) →
**3.3c-2:** P2 remove + M-dedup + the trivial core `Queue` additions (one TDD batch) →
**3.3c-3:** P3 keyboard controls → **3.3c-4:** P4 history view + P5 URL load →
**3.3c-5:** MED batch (My Mix, feed cache, music-only, prefetch, cleanup). Then **3.4** (tray+MPRIS),
**3.5** (theming), **3.6** (polish + remaining LOW).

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
| Scope creep on UI | Med | Med | Strict v1 checklist above; DaisyUI components (not hand-rolled) keep surface small; everything else explicitly deferred. |
| Cache schema drift (`FeedSection`) | Low | Med | Move `CACHE_SCHEMA_VERSION=2` + serde fields byte-identical; keep `feed_cache_*` tests in TUI. |
| Svelte 5 + Vitest jsdom `mount()` failure | Low | Low | `svelteTesting()` plugin auto-adds the `browser` resolve condition (D14); 3.1 jsdom logic test proves the runner. Component tests use browser mode (`vitest-browser-svelte`+Playwright) in 3.2/3.6. |
| DaisyUI `var()` won't resolve in `@plugin` block | Med | Med | Verified: bridge `--md-sys-color-*`→DaisyUI vars at runtime in `[data-theme]` rule, NOT the build-time block (D12/§3.5). |
| `prerender=true` breaks Tauri SPA build | Low | Med | Verified: use `ssr=false` only; never `prerender=true` at root layout (D11). |
| svelte-heros-v2 / DaisyUI v5 API drift | Low | Low | Pinned majors; re-verify exact patches via docs-lookup at 3.1 implementation. |

## Success criteria

- [x] **`crusty-yt` exists; `crusty-core`-only dep (no ratatui/tauri); pure YT tests pass under `cargo test -p crusty-yt` (30 tests). — DONE (Phase 3.0)**
- [ ] TUI compiles + **181 tests green** after every sub-phase (relocated tests preserved). _(holds through 3.0)_
- [ ] GUI built with Bun · SvelteKit/Svelte 5 · Tailwind v4 + DaisyUI v5 · svelte-heros-v2; `bun run test` (Vitest) green (unit + component).
- [ ] GUI: search → enqueue → play/pause/seek/volume/next/prev → now-playing all work.
- [ ] Close-to-tray + right-click restore + Quit; `RunEvent::ExitRequested` prevents stray exit.
- [ ] MPRIS controls + `Raise` focus the window (`MprisAction::Raise` added; core test green).
- [ ] matugen live re-theme (DaisyUI runtime bridge) + OS light/dark follow.
- [ ] Reviews clean (CRITICAL/HIGH fixed; MEDIUM/LOW in `TECH_DEBT.md`); `clippy -D warnings` green.
- [ ] `bun run build` + `bun run tauri build` succeed on a webkit2gtk machine.
