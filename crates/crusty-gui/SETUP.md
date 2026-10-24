# Crusty GUI — Setup

The desktop GUI is a [Tauri v2](https://tauri.app) app: a Rust backend
(`src-tauri/`) wrapping the shared `crusty-core` + `crusty-yt` crates, with a
**Leptos** frontend (this directory) compiled to WebAssembly.

## Stack

- **Toolchain:** [Trunk](https://trunkrs.dev) (WASM bundler) + the Tauri CLI
- **Frontend:** [Leptos 0.8](https://leptos.dev) (CSR/WASM, fine-grained
  reactivity) · [lucide-leptos](https://crates.io/crates/lucide-leptos) icons ·
  hand-written CSS (`styles/main.css`)
- **Tests:** native `cargo test` for pure logic (format, keyboard dispatch,
  matugen theme sanitizer) — no browser runtime needed
- **Backend:** Tauri v2 (`tray-icon`), `tauri-plugin-fs`

The frontend talks to the backend over Tauri IPC via thin `window.__TAURI__`
bindings (`src/tauri.rs`); `tauri.conf.json` sets `withGlobalTauri: true`.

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

## Rust / WASM toolchain

A stable Rust toolchain with the WASM target + Trunk + the Tauri CLI:

```bash
rustup target add wasm32-unknown-unknown
cargo install trunk            # WASM bundler (Tauri's before*Command runs this)
cargo install tauri-cli        # provides `cargo tauri …`
```

`rust-toolchain.toml` pins `stable` + the `wasm32-unknown-unknown` target for
this crate.

## Develop

```bash
# from crates/crusty-gui/  — opens a native window; Trunk hot-reloads the WASM SPA
cargo tauri dev
```

Tauri's `beforeDevCommand` runs `trunk serve` (dev server on `127.0.0.1:1420`,
matching `build.devUrl`); the window loads from there.

## Build (release bundle)

```bash
# from crates/crusty-gui/  — produces a packaged app under src-tauri/target/
cargo tauri build
```

`beforeBuildCommand` runs `trunk build`, which emits the WASM bundle + assets into
`dist/` (consumed by Tauri's `frontendDist: "../dist"`).

## Tests

```bash
# from crates/crusty-gui/  — pure-logic unit tests (native target, no browser)
cargo test

# the WASM build itself is the type/compile gate:
cargo build --target wasm32-unknown-unknown
cargo clippy --target wasm32-unknown-unknown
```

## CI notes

- This crate is **not** a member of the root Cargo workspace (it has its own
  `[workspace]` table), so `cargo build --workspace` from the repo root compiles
  only the headless core/yt/tui/`src-tauri` crates — the WASM/Leptos toolchain
  never pollutes that pipeline.
- The frontend WASM build (`trunk build`) and full native bundling
  (`cargo tauri build`) require the WebKitGTK system deps above — gate these
  behind a manual / desktop CI job.

## Dynamic theming (matugen)

The GUI tracks the active wallpaper palette via [matugen](https://github.com/InioX/matugen).
At runtime `src/theme.rs` reads `~/.config/crusty/theme.css`, sanitizes it (only
`--md-sys-color-*` declarations are accepted), and injects the tokens into a
`<style id="matugen">`. `styles/main.css` maps those onto its `--bg`/`--fg`/`--primary`/…
slots with static fallbacks, so the app works with or without matugen.

To wire it up, matugen must emit that file. A template is vendored at
`config/matugen/templates/crusty/theme.css.tpl`; install it and register the output:

```bash
# 1. Install the template
mkdir -p ~/.config/matugen/templates/crusty
cp config/matugen/templates/crusty/theme.css.tpl ~/.config/matugen/templates/crusty/

# 2. Add to ~/.config/matugen/config.toml:
#   [templates.crusty]
#   input_path  = "~/.config/matugen/templates/crusty/theme.css.tpl"
#   output_path = "~/.config/crusty/theme.css"
#   (no post_hook — crusty-gui watches the file and re-injects live)

# 3. Regenerate against the current wallpaper, e.g.
matugen image <wallpaper> --prefer saturation -m dark
```

### Noctalia instead of a hand-run matugen

[Noctalia](https://github.com/noctalia-dev/noctalia-shell) renders matugen-style user templates
itself on every wallpaper/theme change, so register the same template there and skip matugen:

```bash
mkdir -p ~/.config/noctalia/templates/crusty
cp config/matugen/templates/crusty/theme.css.tpl ~/.config/noctalia/templates/crusty/theme.css
cat >> ~/.config/noctalia/templates.toml <<'TOML'

[theme.templates.user.crusty]
input_path  = "templates/crusty/theme.css"
output_path = "$XDG_CONFIG_HOME/crusty/theme.css"
TOML
```

No `post_hook`: the GUI watches `~/.config/crusty/` and re-injects on write. Every wallpaper or
dark/light change renders the file. Settings → **Regenerate theme** runs
`noctalia msg templates-apply` (re-rendering all your templates from the current palette), then
re-reads theme.css and shows which wallpaper it came from (the template's `Source image:` header).
Without Noctalia the button just re-reads whatever your matugen hook last wrote.

`BaseDirectory.Config` (= `3`) is what resolves the read against `~/.config`; the fs-plugin
scope in `src-tauri/capabilities/default.json` allows `$CONFIG/crusty/theme.css` and watching
`$CONFIG/crusty`. Without a template the static `main.css` fallbacks apply and nothing breaks.
