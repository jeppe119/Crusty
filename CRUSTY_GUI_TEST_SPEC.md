# Crusty GUI — Manual QA / Test Spec

Manual acceptance checklist for the Tauri GUI (`crates/crusty-gui`). Run this in a
real window when a phase is "done" — it covers behaviors that unit/integration tests
can't (real audio device, real `yt-dlp`, real webview, lifecycle).

**Run:** `cd crates/crusty-gui && bun run tauri dev` (NOT bare `bun tauri dev`).

**Env validated on:** Hyprland/Wayland, CachyOS, AMD RX 7600.

**Legend:** ☐ untested · ✅ pass · ❌ fail (note + file an issue) · ⏭ N/A

Automated coverage (already green, not repeated here): `cargo test --workspace`
(core 82 · crusty-gui 79 +1 ignored · TUI 73), `bun run check` (0/0),
`bun run test` (37), `bun run build`. The `#[ignore]`d
`cache_hit_reaches_playing_via_snapshot` runs with `--features audio-device-tests`.

---

## 0. Robustness notes (observed, passing)

- **Audio output device hot-swap mid-playback** — switching the system output (e.g.
  headphones → speakers) while a track plays does NOT panic the engine or the GUI; audio
  re-routes to the new device and keeps playing. Verified live on Hyprland/Wayland +
  PipeWire, 2026. (Engine/rodio layer handles device changes gracefully — no GUI-side work
  needed.)

## Known-benign console noise (not bugs)

- **`VM … received NeedDebuggerBreak trap`** printed on quit — a WebKit/webkit2gtk
  webview teardown message under the dev build; harmless, not a crash or Crusty bug.
- **`libayatana-appindicator is deprecated …`** at tray init — cosmetic (see TECH_DEBT;
  `-glib` successor available on AUR).
- **`module.register() is deprecated`** (Node/Vite) during `bun run dev` — upstream tooling.

## 1. Audio bridge + transport (Phase 3.2)

| # | Step | Expected | ☐ |
|---|------|----------|---|
| 1.1 | Launch the app | Window opens; PlayerBar shows "Nothing playing", volume restored from last session | ☐ |
| 1.2 | Search a track, click Add, press Space | Track downloads (spinner) then plays; PlayerBar shows title/artist, progress advances | ☐ |
| 1.3 | Click Pause (or Space) | Playback pauses; progress halts; button toggles to Play | ☐ |
| 1.4 | Drag the seek slider | Position jumps to the dropped point; audio follows | ☐ |
| 1.5 | Click rewind / forward (⏪/⏩) | Seeks −10s / +10s | ☐ |
| 1.6 | Drag the volume slider | Volume changes immediately (optimistic), holds after snapshot | ☐ |
| 1.7 | Let a track play to its end | Auto-advances to next queued track (or stops + "queue empty" if none) | ☐ |
| 1.8 | Trigger a load error (e.g. unplayable) | Error alert appears in the panel | ☐ |

## 2. Search (Phase 3.3b)

| # | Step | Expected | ☐ |
|---|------|----------|---|
| 2.1 | Type a query, Enter / click Search | Spinner, then up to 20 results with title/uploader/duration | ☐ |
| 2.2 | Search a nonsense string | "No results found. Try a different search." | ☐ |
| 2.3 | Click a result's **+** | Added to queue (Queue tab count grows) | ☐ |
| 2.4 | Click a result's **▶ (play now)** | Queue is replaced; that track becomes current and plays | ☐ |
| 2.5 | Click **Add all** | All results enqueued; notice "Added N of M (skipped duplicates)" if any dupes | ☐ |
| 2.6 | Toggle **Music only**, add a >7min video | Long video is NOT added (silently skipped); short ones are | ☐ |
| 2.7 | Refine query after a search | Query text is retained (not auto-cleared) — by design | ☐ |

## 3. Queue (Phase 3.3b / 3.3c-2)

| # | Step | Expected | ☐ |
|---|------|----------|---|
| 3.1 | Open Queue tab | Lists upcoming tracks; current track card shows correct badge | ☐ |
| 3.2 | Badge while playing / paused / stopped | "Now playing" (green) / "Paused" (amber) / "Up next" (ghost) — matches PlayerBar | ☐ |
| 3.3 | Click a queued track | It becomes current and plays (drops items above it) | ☐ |
| 3.4 | Click a row's 🗑 delete | That track is removed; others unaffected | ☐ |
| 3.5 | Click **Clear** | All upcoming tracks removed; current track keeps playing | ☐ |
| 3.6 | Add the same track twice | Second add is skipped; notice "Already in queue" | ☐ |
| 3.7 | Paste a playlist URL in the Add box → Add | Notice "Added N tracks from playlist"; queue grows (dupes skipped) | ☐ |
| 3.8 | Paste a non-YouTube URL | Error surfaced; nothing added | ☐ |

## 4. History (Phase 3.3c-4)

| # | Step | Expected | ☐ |
|---|------|----------|---|
| 4.1 | Play a few tracks, open History tab | Recently played, newest first | ☐ |
| 4.2 | Click a history item | It replays (becomes current); upcoming queue is preserved | ☐ |
| 4.3 | After 4.2, check Queue tab + PlayerBar | Current track == the replayed track (no now-playing desync) | ☐ |
| 4.4 | Click **Clear** in History | History empties; "No history yet." | ☐ |

## 5. Library / Feed (Phase 3.3b) — requires a signed-in account

| # | Step | Expected | ☐ |
|---|------|----------|---|
| 5.1 | Open Library while signed out | "Select an account to load your library." | ☐ |
| 5.2 | Sign in (account picker), open Library, Refresh | Sections render: Saved Mixes / My Playlists / Liked Music with counts | ☐ |
| 5.3 | Expand a playlist (chevron) | Tracks load; chevron flips; `aria-expanded` toggles | ☐ |
| 5.4 | Click a feed track's **+** | Added to queue | ☐ |
| 5.5 | Click a playlist's **⊕ (add all)** | Whole playlist enqueued (dupes skipped) | ☐ |

## 6. Accounts / auth (Phase 3.3b)

| # | Step | Expected | ☐ |
|---|------|----------|---|
| 6.1 | Open account dropdown | Detected browser profiles listed; current has a ✓ | ☐ |
| 6.2 | Dropdown position | Stays inside the window (does NOT clip the right edge) — *known issue, verify* | ☐ |
| 6.3 | Select a different account | Becomes current; feed fetches use its cookies | ☐ |
| 6.4 | Sign out | Selection cleared; Library shows the signed-out CTA | ☐ |

## 7. Keyboard controls + help (Phase 3.3c-3)

| # | Step | Expected | ☐ |
|---|------|----------|---|
| 7.1 | Press **Space** (not in a text box) | Smart play/pause | ☐ |
| 7.2 | **n** / **p** | Next / previous track | ☐ |
| 7.3 | **←** / **→** | Seek −10s / +10s | ☐ |
| 7.4 | **↑** / **↓** (Shift = ×5) | Volume ±1% (±5% with Shift), clamped 0–100 | ☐ |
| 7.5 | **/** | Switches to Search tab and focuses the input | ☐ |
| 7.6 | Type a space **in the search box** | Types a space — does NOT play/pause | ☐ |
| 7.7 | **Space**/arrows while a tab button is focused | Activates the button / moves between tabs — NOT hijacked | ☐ |
| 7.8 | **←**/**→** on the tab strip | Moves focus + selection between tabs (loops) | ☐ |
| 7.9 | **?** or the header **?** button | Shortcuts overlay opens (native dialog, focus trapped) | ☐ |
| 7.10 | **Esc** with overlay open | Overlay closes; focus returns to the trigger | ☐ |
| 7.11 | **Ctrl/Cmd + n** etc. | Ignored by Crusty (OS/browser keeps it) | ☐ |

## 8. Download / buffering feedback (3.3c-1 punch-list #1)

| # | Step | Expected | ☐ |
|---|------|----------|---|
| 8.1 | Skip to an UNcached track | PlayerBar shows spinner + "Downloading: <title>" / "Fetching audio…" | ☐ |
| 8.2 | When the download finishes | Indicator clears; track plays | ☐ |
| 8.3 | Start a download, then skip away before it finishes | Spinner clears (no stuck "Downloading…") | ☐ |

## 9. Lifecycle persistence (Phase 3.3c-1) — **the critical one**

| # | Step | Expected | ☐ |
|---|------|----------|---|
| 9.1 | Queue several tracks, start playback, set a distinctive volume | — | ☐ |
| 9.2 | **Quit** the app (tray → Quit, or `playerctl -p crusty quit`) and relaunch — NOTE: after 3.4 the ✕ button only *hides*; persistence happens on real exit | Queue restored; last track resumes at ~saved position; volume restored | ☐ |
| 9.3 | After Quit, check for orphaned processes (`pgrep yt-dlp`) | None lingering | ☐ |
| 9.4 | Restore where a cached file was deleted between sessions | Badge shows "Up next" (not a false "Now playing"); Space plays it | ☐ |
| 9.5 | History survives a close/reopen | History tab still populated | ☐ |

## 10. Close-to-tray + tray menu + MPRIS (Phase 3.4)

Requires a session bus (`playerctl` available) + a tray host (Waybar/panel).

| # | Step | Expected | ☐ |
|---|------|----------|---|
| 10.1 | Click the window close (✕) button | Window hides; app keeps running (audio continues) | ☐ |
| 10.2 | Find the Crusty tray icon, right-click | Menu with "Show Crusty" / "Quit" | ☐ |
| 10.3 | Click "Show Crusty" | Window reappears, focused (and unminimized) | ☐ |
| 10.4 | Right-click tray → "Quit" | App exits fully; session saved (verify via 9.2 next launch) | ☐ |
| 10.5 | `playerctl -p crusty play-pause` | Toggles playback (== Space) | ☐ |
| 10.6 | `playerctl -p crusty next` / `previous` | Advances / goes back | ☐ |
| 10.7 | `playerctl -p crusty stop` | Stops playback | ☐ |
| 10.8 | With window hidden, `playerctl -p crusty raise` (or media-key) | Window shows + focuses | ☐ |
| 10.9 | After tray Quit, `pgrep yt-dlp` / `pgrep crusty` | None lingering | ☐ |
| 10.10 | Close to tray, then Quit via tray | State saved on exit (queue/position/volume restore next launch) | ☐ |

## 11. Theming (Phase 3.5 — matugen bridge)

Prereq: matugen config from `themes/matugen/` merged into `~/.config/matugen/config.toml`
(template → `~/.config/crusty/theme.css`). See `themes/matugen/README.md`.

| # | Step | Expected | ☐ |
|---|------|----------|---|
| 11.1 | Launch with NO `~/.config/crusty/theme.css` present | App is fully styled with the static Material-dark fallback palette; no crash, no console error | ☐ |
| 11.2 | Launch with `theme.css` already present | Colors derive from the wallpaper palette (DaisyUI primary/surface/etc. reflect matugen tokens), overriding the fallback | ☐ |
| 11.3 | With the GUI open, run `matugen image <some-other-wallpaper>` | Colors update **live** within ~1s (no restart) — primary/surface/accent shift to the new palette | ☐ |
| 11.4 | Run `matugen image` a few times in a row | Each rewrite re-themes; no flicker-to-fallback, no stacking of `<style id="matugen">` elements (inspect: exactly one) | ☐ |
| 11.5 | Toggle OS color scheme (light ↔ dark) while open | `color-scheme` follows the OS (form controls / scrollbars adapt); palette itself stays matugen-derived | ☐ |
| 11.6 | Delete `~/.config/crusty/theme.css` while open, then re-run matugen | After delete the app falls back gracefully (no crash); after the next matugen run colors return | ☐ |
| 11.7 | DevTools → inspect `<head>` | A single `<style id="matugen">` containing only `--md-sys-color-*` declarations inside `:root { … }` (nothing else) | ☐ |

---

## Regression watch (from TECH_DEBT — verify these don't bite)

- Account dropdown clipping the window edge (§6.2) — **open**.
- `lastError` / status messages don't auto-clear — cosmetic.
- Current-track badge could mislabel on an engine↔queue title mismatch (rare race).
- Clear queue / clear history are instant + destructive (no confirm/undo).

## Not yet implemented (don't test)

✓-on-imported-playlist (M-imported) · feed disk cache (M-feedcache).
