# Crusty GUI — Setup

The desktop GUI is a [Tauri v2](https://tauri.app) app: a Rust backend
(`src-tauri/`) wrapping the shared `crusty-core` + `crusty-yt` crates, with a
SvelteKit SPA frontend (this directory).

## Stack

- **Toolchain:** [Bun](https://bun.sh) (install + scripts + Tauri CLI)
- **Frontend:** SvelteKit (adapter-static SPA) · Svelte 5 (runes) · Tailwind v4 ·
  DaisyUI v5 · [svelte-heros-v2](https://www.npmjs.com/package/svelte-heros-v2) icons
- **Tests:** Vitest (jsdom for logic; browser mode via `vitest-browser-svelte` +
  Playwright added later for components)
- **Backend:** Tauri v2 (`tray-icon`), `tauri-plugin-fs`

## System dependencies (Linux)

Tauri needs WebKitGTK + an app-indicator (tray) library + SVG rendering.

| Need | Debian / Ubuntu | Arch / CachyOS |
|------|-----------------|----------------|
| WebView | `libwebkit2gtk-4.1-dev` | `webkit2gtk-4.1` |
| Tray (SNI) | `libayatana-appindicator3-dev` | **`libayatana-appindicator`** (note: **no `3` suffix** on Arch — it still provides `libayatana-appindicator3.so` + the `ayatana-appindicator3-0.1` pkg-config Tauri links against) |
| SVG | `librsvg2-dev` | `librsvg` |
| Build | `build-essential curl wget file` | `base-devel` |

> The legacy `libappindicator` (Arch) / `libappindicator3-dev` (Debian) also works
> as a fallback, but `libayatana-appindicator` is preferred for Tauri v2.

Also install **Bun** and a stable **Rust** toolchain. The Tauri CLI is provided as
a Bun devDependency (`@tauri-apps/cli`) — no global install required.

## Install

```bash
# from crates/crusty-gui/
bun install
```

## Develop

```bash
# from crates/crusty-gui/  — opens a native window; hot-reloads the SPA
bun run tauri dev
```

## Build (release bundle)

```bash
# from crates/crusty-gui/  — produces a packaged app under src-tauri/target/
bun run tauri build
```

## Tests

```bash
bun run test     # Vitest (jsdom) — pure logic + (later) component tests
bun run check    # svelte-check type check
```

The frontend-only build (no native bundling) is just `bun run build`, which emits
the static SPA into `build/` (consumed by Tauri's `frontendDist`).

## CI notes

- `cargo build --workspace` compiles the GUI Rust lib **without** bundling, so the
  core/yt/tui test pipeline stays headless.
- Full `bun run tauri build` (native bundle) and browser-mode Vitest require the
  WebKitGTK system deps above — gate these behind a manual / desktop CI job.
