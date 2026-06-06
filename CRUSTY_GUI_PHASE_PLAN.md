# Crusty GUI — Phase 3 working notes

> Context-capture for the `feature/crusty-gui` branch so work survives `/compact`.
> Branch: `feature/crusty-gui` (off `feature/crusty-core`).

## Where we are (done, on `feature/crusty-core`, merged-forward into this branch)

- **Cargo workspace**: `crates/crusty-core` (framework-agnostic) + `crates/crusty-tui`
  (the `crusty` binary, ratatui TUI).
- **`crusty-core::AudioEngine`**: thread-backed, `Send+Sync` handle. Commands in via
  crossbeam; state out via `tokio::sync::watch<PlayerSnapshot>`; one-shot events via
  `tokio::sync::broadcast<AudioEvent>` {TrackEnded, LoadError, DeviceUnavailable}.
  - `PlayerSnapshot { state: PlayerState{Stopped,Playing,Paused,Loading}, position_secs: f64,
    duration_secs: f64, volume: u32, title: String, artist: String }`
  - Methods: `play(path,title,artist,duration)`, pause/resume/toggle_pause/stop,
    seek_to/seek_relative/set_volume, snapshot/subscribe/subscribe_events, shutdown.
  - **`EngineController`** = `Clone+Send+Sync` view (cmd_tx + snapshot_rx); get via
    `AudioEngine::controller()`. Use THIS for Tauri `State` + MPRIS, not `AudioEngine`
    (which owns the thread JoinHandle and isn't Clone).
- **MPRIS done** (`crusty_core::mpris`, `mpris` cargo feature):
  `serve_mpris(controller, action_tx, can_raise)` registers `org.mpris.MediaPlayer2.crusty`.
  `MprisAction{PlayPause,Play,Stop,Next,Previous,Quit}` routes queue/host actions.
  For the GUI: spawn with `can_raise=true` and handle Raise → window.show().
  Verified live with playerctl. REUSE AS-IS — do not reimplement.
- **Matugen theming done** (`themes/matugen/`): `crusty-gui.css` template →
  `~/.config/crusty/theme.css` (CSS `--md-sys-color-*`), `crusty-quickshell.json` +
  `quickshell/Colors.qml`. GUI consumes the CSS (Tailwind v4 `@theme` + file-watch reload).
- **181 tests green**; builds with/without `mpris`. ARCHITECTURE.md is current.

## The prerequisite blocker for the GUI (MUST resolve first)

YouTube **search / feed / playlist / browser-auth** logic lives in `crusty-tui`, NOT core:
- `crates/crusty-tui/src/youtube/{mod.rs, extractor.rs, browser_auth.rs}`
- `crates/crusty-tui/src/services/{feed.rs, playlist.rs}`
The GUI cannot search or play YouTube content without these. Plan must extract a
**`crates/crusty-yt`** crate (depends on `crusty-core` for `Track`; NO ratatui/tauri),
consumed by both TUI and GUI, BEFORE building GUI search UI. Keep TUI green throughout
(same shim pattern used in the core extraction).

## Verified facts for the GUI build (from research, 2025/2026)

- **STACK LOCKED (see CRUSTY_GUI_IMPLEMENTATION_PLAN.md D10–D14):** **Bun** toolchain +
  **Tauri v2** + **Svelte 5 (runes)** + **SvelteKit** `@sveltejs/adapter-static`
  (SPA: `fallback:'index.html'`, **`ssr=false` ONLY — NOT `prerender=true`**, which
  breaks the Tauri SPA build) + **Tailwind v4 + DaisyUI v5** (CSS-first, no
  `tailwind.config.js`) + **svelte-heros-v2** (runes-native Heroicons) +
  **Vitest + @testing-library/svelte + jsdom** (REQUIRES `resolve.conditions=['browser']`
  in test mode). `tauri.conf.json`: `devUrl="http://localhost:5173"`,
  `frontendDist="../build"`, `beforeDevCommand="bun run dev"`, `beforeBuildCommand="bun run build"`.
- **Matugen→DaisyUI bridge:** `var(--md-sys-color-*)` CANNOT go in the build-time
  `@plugin "daisyui/theme" {}` block; bridge at runtime in `[data-theme="crusty"] {
  --color-primary: var(--md-sys-color-primary); … }`. Static fallbacks in the `@plugin` block.
- **Close-to-tray**: `on_window_event` → `WindowEvent::CloseRequested { api, .. }` =>
  `window.hide(); api.prevent_close();`  + `RunEvent::ExitRequested` => `api.prevent_exit()`.
  ⚠ **Linux tray LEFT-click does NOT fire** (libappindicator). Restore the window via a
  tray **right-click context-menu** item ("Show"/"Quit"). Tray icon may be invisible
  without a menu → ALWAYS set a menu. Needs `tauri = { features=["tray-icon"] }`.
  Tray appears in Waybar's `tray` (SNI) module. System dep: `libayatana-appindicator3` / `libappindicator3`.
- **rodio `OutputStream` is `!Send`** → already solved: it lives on the engine thread;
  put `AudioEngine` in Tauri managed `State` (by-ref in commands), use `EngineController`
  for spawned tasks. Do NOT wrap OutputStream in State.
- **MPRIS in Tauri**: `tokio::spawn(serve_mpris(engine.controller(), tx, true))` on Tauri's
  tokio runtime; `mpris-server` `Server<T>` works (handle is Send+Sync). Same as the TUI.
- **Matugen CSS reload in Tauri**: frontend `watch()` from `@tauri-apps/plugin-fs` on
  `~/.config/crusty/theme.css` → re-inject `<style id="matugen">` (the `--md-sys-color-*`
  block); DaisyUI vars re-resolve via the runtime `[data-theme]` bridge. No Rust watcher needed.
- **System dep**: `webkit2gtk-4.1`, `libayatana-appindicator3`, `librsvg`.
  Frontend toolchain: **Bun** (matches the user's Discord/Stoat clients).

## Decisions already made

- GUI on its own branch: `feature/crusty-gui` (this branch). ✅ created.
- MPRIS: reuse Phase-1 bridge, `can_raise=true` for GUI.
- Matugen output: GUI CSS → `~/.config/crusty/theme.css` (NEW dir, separate from the
  frozen `~/.config/youtube-music-player/` state dir).
- Toolchain: Bun. Tailwind v4 + DaisyUI v5. Svelte 5 runes. svelte-heros-v2. Vitest.

## Phase 3 sub-phases (to be detailed by planner)

- 3.0 Extract `crusty-yt` (search/extractor/feed/playlist/browser_auth) — gating. TUI stays green.
- 3.1 Scaffold `crates/crusty-gui` (Tauri v2 backend + SvelteKit SPA + Tailwind v4).
- 3.2 Wire `AudioEngine` via `#[tauri::command]`s + `app.emit` from subscribe()/subscribe_events().
- 3.3 Wire `crusty-yt` search/feed/playlist commands.
- 3.4 Close-to-tray + tray menu (right-click restore) + spawn MPRIS (can_raise=true).
- 3.5 Matugen CSS file-watch + Tailwind `@theme` mapping; live re-theme.
- 3.6 Feature parity pass with the TUI; tests/E2E gates.

## Test/quality gates (per repo rules)

- `cargo test` workspace-wide green after every sub-phase (TUI must keep passing).
- `crusty-core` stays free of ratatui/crossterm/tauri; `crusty-yt` free of ratatui/tauri.
- `bun run build` (adapter-static emits SPA) + `bun run test` (Vitest); `bun run tauri build` on a webkit2gtk machine.
- Reviewers: typescript-reviewer/frontend-reviewer (Svelte), rust-reviewer (Tauri backend),
  security-reviewer (auth/cookies). Log MEDIUM/LOW to TECH_DEBT.md.

## Key files

- Plan history: `CRUSTY_CORE_EXTRACTION_PLAN.md`
- Architecture + engine/MPRIS/theming contract: `ARCHITECTURE.md`
- Theming: `themes/matugen/README.md`
- Tech debt: `TECH_DEBT.md`
