# Crusty Feature Extensions Plan
## Video, Podcasts, SQLite, Smart Shuffle, Scrobbling

*Generated: 2026-06-07 | Based on: explore + researcher + planner agents*

---

## Context

This plan extends Crusty (Rust/Tauri v2 desktop music player) with five major feature tracks:
- **Phase 0**: SQLite database (replace flat JSON)
- **Phase 1**: Listen history + weighted shuffle + local mixes
- **Phase 2**: Last.fm + ListenBrainz scrobbling + network mixes
- **Phase 3**: Podcast support (audio + video episodes)
- **Phase 4**: Video playback via `stream://` URI scheme

---

## Research Summary

### Stack (exact versions)
- Rust workspace: `crusty-core`, `crusty-yt`, `crusty-tui`, `crusty-gui`
- Tauri v2 (2.11.2) + SvelteKit + Svelte 5 runes + Tailwind v4 + DaisyUI v5 + Bun
- Audio: rodio 0.22 + yt-dlp subprocess (MP3 download pipeline, working)
- Persistence: flat JSON files — NO database yet
- IPC: Tauri commands + tokio watch/broadcast channels → Tauri events
- Platform: Linux primary (Arch/NixOS), Windows/macOS secondary

### Key Research Findings

#### Video Playback on Linux
- `tauri-plugin-libmpv` and `tauri-plugin-mpv` — **window embedding broken on Linux** (WebKitGTK conflict)
- **Only viable approach**: custom `stream://` URI scheme in Tauri v2 → `<video>` tag → WebKitGTK/GStreamer handles decode natively
- `http-range = "0.1"` for range-request parsing (HTTP 206 partial content)
- YouTube stream URLs cannot go directly in `<video>` (CORS + expiry); must proxy via `stream://`

#### Database
- **`sqlx 0.8`** with `runtime-tokio`, `sqlite`, `chrono`, `migrate` features — fits existing tokio `AppState`
- Use `query()` (runtime-checked), NOT `query!()` — avoids `DATABASE_URL`/`cargo sqlx prepare` CI complexity
- WAL mode + `PRAGMA foreign_keys=ON` + `PRAGMA synchronous=NORMAL`
- `tauri-plugin-sql` skipped — bypasses Rust-side type safety, adds IPC overhead

#### Recommendations (deprecated)
- **Spotify `/recommendations` dead since Nov 2024** — do not use
- Last.fm `track.getSimilar` — free, no auth for reads
- ListenBrainz — open source, collaborative filtering, Weekly Jams/Discovery playlists

#### Crates
```toml
http-range = "0.1"                    # video stream range requests
sqlx = { version = "0.8", features = ["runtime-tokio", "sqlite", "chrono", "migrate"] }
scrobbled = "0.5"                     # Last.fm auth + scrobble
listenbrainz = "0.8"                  # ListenBrainz (sync → spawn_blocking)
reqwest = { version = "0.12", features = ["json", "stream"] }
feed-rs = "2.3"                       # podcast RSS (iTunes extensions, Media RSS)
sha1 = "0.10"                         # Podcast Index API auth
hex = "0.4"
rand = "0.9"
rand_distr = "0.5"                    # WeightedTreeIndex for O(log N) updates
chrono = { version = "0.4", features = ["serde"] }
```

---

## Guiding Decisions

1. **`crusty-db` new crate** — not `crusty-core`, not `src-tauri`. Keeps `crusty-core` free of sqlx/tokio-runtime weight; usable by both `crusty-tui` and `crusty-gui` (constraint: TUI must not break).

2. **`Store` trait in `crusty-core`** — extract `PersistenceService` surface into a trait. `JsonStore` (existing) and `SqliteStore` (new) both implement it. Controller holds `Box<dyn Store>` → backend swap = constructor change, not rewrite.

3. **`query()` not `query!()`** — runtime-checked SQL. Avoids `DATABASE_URL`-at-compile-time + `cargo sqlx prepare` + CI complexity. Integration tests catch SQL errors.

4. **`crusty-podcast` and `crusty-scrobble` new crates** — mirror `crusty-yt` pattern: NO ratatui/crossterm/tauri deps, pure logic only.

5. **TUI stays on `JsonStore` through Phase 0** — zero TUI changes, zero blast radius.

---

## Dependency Graph

```
Phase 0 (SQLite foundation) ──┬──> Phase 1 (history + shuffle)
                              ├──> Phase 2 (scrobbling)      [also needs Phase 1]
                              ├──> Phase 3 (podcasts)        [independent of 1/2]
                              └──> Phase 4 (video)           [independent of 1/2/3]
```

Phases 3 and 4 can be built in parallel with 1/2 once Phase 0 lands.
Phase 2 depends on Phase 1 (needs listen history data).

---

## Phase 0 — SQLite Foundation + JSON Migration
**Goal:** Replace four flat-JSON files with WAL-mode SQLite behind a `Store` trait. App behavior identical to today; only storage backend changes.
**Complexity: L**

### Tasks

1. **Create `crusty-db` crate**
   - Files: `crates/crusty-db/Cargo.toml`, `src/lib.rs`
   - Add `"crates/crusty-db"` to root `Cargo.toml` workspace members
   - Deps: `sqlx 0.8`, `anyhow`, `chrono`, `crusty-core`

2. **Define `Store` trait in `crusty-core`**
   - File: `crates/crusty-core/src/store.rs`, export in `lib.rs`
   - Methods: `load_history`, `save_history`, `load_queue`, `save_queue`, `load_download_cache`, `save_download_cache`, `save_playback_state`, `load_playback_state`, `clear_playback_state`
   - Rename existing `PersistenceService` → `JsonStore`; keep `PersistenceService` as type alias
   - Make `PlaybackController` generic over `Store`

3. **Write base migration**
   - File: `crates/crusty-db/migrations/0001_init.sql`
   - Tables: `tracks`, `listen_history`, `queue`, `download_cache`, `settings (key TEXT PK, value TEXT, updated_at)`
   - Indexes: `listen_history(track_id)`, `listen_history(played_at)`
   - FKs `ON DELETE CASCADE`

4. **Implement `SqlitePool` init**
   - File: `crates/crusty-db/src/pool.rs`
   - `init(db_path) -> Pool<Sqlite>`: WAL mode, `PRAGMA foreign_keys=ON`, `PRAGMA synchronous=NORMAL`, `sqlx::migrate!("./migrations").run(&pool)`
   - Create DB file with `0o600` perms on Unix

5. **Implement `SqliteStore`**
   - File: `crates/crusty-db/src/sqlite_store.rs`
   - `impl Store for SqliteStore` using `sqlx::query()` (runtime-checked)
   - Preserve invariants: history MAX=100, `local_file` stripped on persist, download-cache file-existence filter

6. **One-time JSON→SQLite migration**
   - File: `crates/crusty-db/src/import.rs`
   - `migrate_from_json(config_dir, &pool)`: guard = row-count check; read via `JsonStore`; insert in single transaction; rename `*.json` → `*.json.bak`
   - Idempotent: never runs twice; never deletes originals

7. **Wire pool into `AppState`**
   - File: `crates/crusty-gui/src-tauri/src/state.rs`
   - Add `db: Pool<Sqlite>` field
   - Init pool + run `migrate_from_json` in Tauri `setup` (async context)
   - Pass `SqliteStore` into `PlaybackController::new`

8. **Keep TUI working**
   - TUI stays on `JsonStore` this phase — zero changes to `crusty-tui`

### Schema (0001_init.sql)
```sql
CREATE TABLE IF NOT EXISTS tracks (
    id          TEXT PRIMARY KEY,
    title       TEXT NOT NULL,
    artist      TEXT NOT NULL,
    duration_s  INTEGER,
    thumbnail   TEXT,
    added_at    INTEGER NOT NULL DEFAULT (unixepoch())
);

CREATE TABLE IF NOT EXISTS listen_history (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    track_id    TEXT NOT NULL REFERENCES tracks(id) ON DELETE CASCADE,
    played_at   INTEGER NOT NULL DEFAULT (unixepoch()),
    duration_s  INTEGER,
    source      TEXT DEFAULT 'youtube'
);

CREATE TABLE IF NOT EXISTS queue (
    position    INTEGER PRIMARY KEY,
    track_id    TEXT NOT NULL REFERENCES tracks(id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS download_cache (
    track_id    TEXT PRIMARY KEY REFERENCES tracks(id) ON DELETE CASCADE,
    file_path   TEXT NOT NULL,
    file_size   INTEGER,
    downloaded_at INTEGER NOT NULL DEFAULT (unixepoch()),
    format      TEXT DEFAULT 'mp3'
);

CREATE TABLE IF NOT EXISTS settings (
    key         TEXT PRIMARY KEY,
    value       TEXT NOT NULL,
    updated_at  INTEGER NOT NULL DEFAULT (unixepoch())
);

CREATE INDEX IF NOT EXISTS idx_history_track  ON listen_history(track_id);
CREATE INDEX IF NOT EXISTS idx_history_played ON listen_history(played_at DESC);
```

### Testing Strategy
- Unit: `SqliteStore` round-trips (history limit=100, local_file stripped, queue positions, download-cache file-existence filter)
- Integration: `migrate_from_json` idempotency (run twice → no dupes), backup rename, empty-DB guard, corrupt-JSON tolerated
- Regression: all 40 `playback.rs` tests still pass

### Definition of Done
- [ ] Fresh install creates WAL SQLite DB, no JSON written
- [ ] Existing user's JSON imported once; `.json.bak` files present; re-launch does not re-import
- [ ] History/queue/resume-position behavior identical to pre-change
- [ ] `crusty-tui` builds and runs unchanged
- [ ] All 40 `playback.rs` tests + new store tests green; 80%+ coverage on `crusty-db`

---

## Phase 1 — Listen History + Weighted Shuffle + Local Mixes
**Goal:** Record every play into `listen_history`, compute play-weighting, ship weighted/artist-balanced shuffle + two local mixes ("Shuffle All", "Rediscover"). No external APIs.
**Complexity: L** · **Depends on: Phase 0**

### Tasks

1. **Migration: weighting tables**
   - File: `crates/crusty-db/migrations/0002_shuffle.sql`
   - Tables: `shuffle_weights(item_type, item_id, weight, last_played, play_count, skip_count, PK(item_type,item_id))`, `ratings(item_type, item_id, rating CHECK(-2..2), PK(item_type,item_id))`

2. **History recording hook**
   - File: `crates/crusty-gui/src-tauri/src/playback.rs`
   - On track start: insert `listen_history` row + upsert `shuffle_weights` (`play_count+1`, `last_played=now`)
   - On skip (<50% played): increment `skip_count`
   - Writes via tokio task (non-blocking, mirrors `AppStatusSink` pattern)

3. **Shuffle module**
   - File: `crates/crusty-core/src/shuffle.rs` (pure logic, no UI deps, TUI-usable)
   - Efraimidis-Spirakis weighted-without-replacement: `key = u.powf(1.0/weight)`
   - KeyJ artist-balanced interleave: group by `uploader`, distribute evenly (no two same-artist adjacent)
   - Weight formula: `recency(0.5) + popularity(0.3) + rating(0.2)`
   - Recency: `1.0 - 0.9 * exp(-days_since_played / 30.0)`
   - Deps: `rand 0.9`, `rand_distr 0.5`

4. **Mix queries**
   - File: `crates/crusty-db/src/mixes.rs`
   - "Shuffle All": `ORDER BY -LOG(ABS(RANDOM())/9.2e18)/weight LIMIT 25`
   - "Rediscover": `play_count > 3 AND last_played < now - 90d`

5. **Tauri commands**
   - File: `crates/crusty-gui/src-tauri/src/commands/mixes.rs`
   - Commands: `get_mix(kind)`, `shuffle_all()`, `rate_track(item_id, rating)`
   - Extend `dto.rs` with mix DTOs

6. **Implement MPRIS shuffle**
   - File: `crates/crusty-core/src/mpris/server.rs`
   - Back the existing stub with `shuffle.rs` (closes existing tech debt)

7. **Frontend**
   - Files: `MixBrowser.svelte`, `ShuffleBar.svelte`, `mixes.svelte.ts`
   - Mix cards, shuffle toggle in `PlayerBar`, star/rating control (Svelte 5 runes)

### Definition of Done
- [ ] Every play recorded; weights update on play/skip
- [ ] Shuffle All + Rediscover produce sensible queues
- [ ] MPRIS shuffle works (`playerctl shuffle`)
- [ ] Shuffle module usable from TUI; 80%+ coverage

---

## Phase 2 — Last.fm + ListenBrainz Integration
**Goal:** Scrobble plays, fetch "now playing", Last.fm radio (similar-track auto-enqueue), Weekly Jams, Top Artists Mix.
**Complexity: XL** · **Depends on: Phase 0 + Phase 1**

### Tasks

1. **Settings storage**
   - File: `crates/crusty-db/src/settings.rs`
   - Store Last.fm API key + session key, ListenBrainz token in `settings` table
   - Plaintext + 0o600 DB file perms (matches existing JSON posture)
   - Document tradeoff in `TECH_DEBT.md`

2. **`crusty-scrobble` crate**
   - Files: `crates/crusty-scrobble/Cargo.toml`, `src/lib.rs`
   - No UI deps (constraint: mirror `crusty-yt`)
   - Deps: `scrobbled 0.5.0`, `listenbrainz 0.8.1`, `reqwest 0.12`
   - Architecture: `mpsc::channel(100)` → dedicated tokio task → exponential backoff (3 attempts, 2^n seconds)
   - Now-playing: emit on track start
   - Scrobble threshold: `>50%` played OR `>4 min` played

3. **Similar-tracks radio**
   - File: `crates/crusty-scrobble/src/radio.rs`
   - `reqwest` → Last.fm `track.getSimilar` → top 5 → `crusty-yt` search → auto-enqueue
   - Cache resolutions in SQLite (avoid repeat lookups)

4. **Weekly Jams + Top Artists Mix**
   - File: `crates/crusty-scrobble/src/playlists.rs`
   - Weekly Jams: `GET https://api.listenbrainz.org/1/user/{user}/playlists/createdfor` → JSPF → MBID → MusicBrainz API (1 req/sec rate-limit) → title+artist → `crusty-yt` search → enqueue
   - Top Artists Mix: top 10 artists (last 30d from `listen_history`) → Last.fm similar → YouTube search
   - Cache MBID→YouTube in SQLite

5. **Commands + wiring**
   - File: `crates/crusty-gui/src-tauri/src/commands/scrobble.rs`
   - Add `scrobble_tx: mpsc::Sender<ScrobbleEvent>` to `AppState`
   - Commands: `save_lastfm_session`, `start_radio`, `get_weekly_jams`, `get_top_artists_mix`
   - Hook now-playing/scrobble into play lifecycle from Phase 1 Task 2

6. **Frontend**
   - Files: `ScrobbleSettings.svelte`, `RadioMode.svelte`, `scrobble.svelte.ts`
   - API-key/session entry, scrobble status indicator, radio toggle, Weekly Jams/Top Artists in `MixBrowser`

### Last.fm API (reqwest direct)
```rust
// track.getSimilar — no auth required
GET https://ws.audioscrobbler.com/2.0/
  ?method=track.getSimilar
  &artist={artist}
  &track={track}
  &api_key={key}
  &format=json
  &limit=10
  &autocorrect=1
```

### ListenBrainz Scrobble
```rust
POST https://api.listenbrainz.org/1/submit-listens
Authorization: Token {token}
{
  "listen_type": "single",
  "payload": [{
    "listened_at": {unix_ts},
    "track_metadata": { "artist_name": "...", "track_name": "..." }
  }]
}
```

### Definition of Done
- [ ] Plays scrobble to Last.fm + ListenBrainz with retry; now-playing shown
- [ ] Radio + Weekly Jams + Top Artists Mix enqueue real tracks
- [ ] MBID→YouTube resolutions cached; MusicBrainz ≤1 req/s
- [ ] Secrets stored 0o600, never logged; 80%+ coverage

---

## Phase 3 — Podcast Support
**Goal:** Search/subscribe to podcasts (Podcast Index + RSS), list episodes (audio + video), play with resume.
**Complexity: XL** · **Depends on: Phase 0** (parallelizable with Phases 1/2)

### Tasks

1. **Migration: podcast tables**
   - File: `crates/crusty-db/migrations/0004_podcasts.sql`
   - Tables: `podcast_feeds`, `podcast_episodes`, `podcast_progress`
   - Unique on `feed_url`; index `podcast_episodes(podcast_id)`

2. **`crusty-podcast` crate**
   - Files: `crates/crusty-podcast/Cargo.toml`, `src/lib.rs`
   - No ratatui/crossterm/tauri deps (constraint: mirror `crusty-yt`)
   - Deps: `feed-rs 2.3.1`, `reqwest 0.12`, `sha1 0.10`, `hex 0.4`, `chrono`

3. **RSS parsing**
   - File: `crates/crusty-podcast/src/feed.rs`
   - `feed-rs` parse → episodes
   - Video detection: enclosure MIME `video/mp4|x-m4v|quicktime|webm` → set `is_video = true`
   - Extract: iTunes duration, guid, published_at, episode_type (`full`/`trailer`/`bonus`)

4. **Podcast Index API**
   - File: `crates/crusty-podcast/src/index_api.rs`
   - Auth: SHA-1 of `{api_key}{api_secret}{unix_timestamp}` → `Authorization` header
   - Headers: `X-Auth-Key`, `X-Auth-Date`, `Authorization`
   - Endpoints: search (`/search/byterm`), trending (`/podcasts/trending`), episodes (`/episodes/byfeedurl`)

5. **Subscribe/refresh service**
   - File: `crates/crusty-db/src/podcasts.rs`
   - Upsert feeds/episodes (`ON CONFLICT(guid) DO UPDATE`)
   - `last_fetched` throttle (don't re-fetch within 30 min)
   - Resume: `podcast_progress` upsert, save every 10s during playback

6. **Playback integration**
   - File: `crates/crusty-gui/src-tauri/src/commands/podcast.rs`
   - Audio episodes → existing rodio path (direct URL or yt-dlp download)
   - Video episodes → Phase 4 `stream://` (gate behind feature flag until Phase 4 lands)
   - Commands: `search_podcasts`, `subscribe`, `list_episodes`, `play_episode`, `get_progress`

7. **Frontend**
   - Files: `PodcastBrowser.svelte`, `EpisodeList.svelte`, `EpisodeRow.svelte`, `podcast.svelte.ts`
   - Search, subscriptions grid, episode list with resume bar + played/unplayed indicator

### Schema (0004_podcasts.sql)
```sql
CREATE TABLE IF NOT EXISTS podcast_feeds (
    id          TEXT PRIMARY KEY,
    feed_url    TEXT UNIQUE NOT NULL,
    title       TEXT NOT NULL,
    description TEXT,
    image_url   TEXT,
    last_fetched INTEGER
);

CREATE TABLE IF NOT EXISTS podcast_episodes (
    id              TEXT PRIMARY KEY,
    podcast_id      TEXT NOT NULL REFERENCES podcast_feeds(id) ON DELETE CASCADE,
    guid            TEXT NOT NULL,
    title           TEXT NOT NULL,
    description     TEXT,
    audio_url       TEXT,
    video_url       TEXT,
    duration_secs   INTEGER,
    published_at    INTEGER,
    episode_number  INTEGER,
    season          INTEGER,
    episode_type    TEXT DEFAULT 'full',
    image_url       TEXT,
    is_video        INTEGER NOT NULL DEFAULT 0,
    downloaded_path TEXT,
    UNIQUE(podcast_id, guid)
);

CREATE TABLE IF NOT EXISTS podcast_progress (
    episode_id      TEXT PRIMARY KEY REFERENCES podcast_episodes(id) ON DELETE CASCADE,
    position_secs   INTEGER NOT NULL DEFAULT 0,
    duration_secs   INTEGER,
    completed       INTEGER NOT NULL DEFAULT 0,
    last_played_at  INTEGER NOT NULL DEFAULT (unixepoch()),
    play_count      INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX IF NOT EXISTS idx_episodes_podcast ON podcast_episodes(podcast_id);
CREATE INDEX IF NOT EXISTS idx_episodes_published ON podcast_episodes(published_at DESC);
```

### Definition of Done
- [ ] Search + subscribe + episode listing work; video episodes flagged
- [ ] Audio episodes play and resume to ±2s
- [ ] `crusty-podcast` has zero UI deps; compiles standalone
- [ ] 80%+ coverage

---

## Phase 4 — Video Playback (`stream://` URI scheme)
**Goal:** Play video (YouTube + podcast video episodes) via custom `stream://` URI scheme with HTTP-206 range support, rendered in `<video>` tag. Highest risk — landed last.
**Complexity: XL** · **Depends on: Phase 0** (Phase 3 for video podcast episodes)

### Tasks

0. **Codec spike (time-boxed, do first)**
   - Verify WebKitGTK plays local MP4 via `stream://` on target distros
   - Confirm `gstreamer1.0-libav` requirement (Arch: `gst-libav`; NixOS: `gst_all_1.gst-libav`)
   - Gate: if codecs unavailable → document install requirement before building UI

1. **Register `stream://` protocol**
   - File: `crates/crusty-gui/src-tauri/src/stream.rs`, wire in `lib.rs` builder
   - `register_uri_scheme_protocol("stream", ...)` (sync) or `register_asynchronous_uri_scheme_protocol` (async)
   - Parse `Range` header with `http-range = "0.1"`
   - Serve `~/.cache/crusty/{video_id}.mp4` with HTTP 206 + `Content-Range` + `Accept-Ranges: bytes`
   - Chunk size: 2MB max per response

2. **CSP update**
   - File: `crates/crusty-gui/src-tauri/tauri.conf.json`
   - Add `media-src stream: asset: blob:` to CSP string

3. **yt-dlp video download**
   - File: `crates/crusty-core/src/download.rs`
   - Add video mode: when video requested, download MP4 (`-f bestvideo+bestaudio/best`) to `~/.cache/crusty/{video_id}.mp4`
   - Keep audio-only MP3 path completely untouched (do not break 40 tests)
   - Record in `download_cache` with `format = 'mp4'`

4. **Video session orchestration**
   - File: `crates/crusty-gui/src-tauri/src/commands/video.rs`
   - `play_video(id)`: trigger MP4 download, return `stream://localhost/{id}` URL once ready
   - Progress/status via existing status-sink events

5. **`VideoPlayer.svelte`**
   - File: `crates/crusty-gui/src/lib/components/VideoPlayer.svelte`
   - `<video src="stream://localhost/{id}">` with play/pause/seek/volume, fullscreen toggle
   - Mutual exclusion: pause rodio (audio engine) when video active; resume when video stops
   - Single "active sink" state in `player.svelte.ts`

6. **Wire podcast video episodes**
   - File: `crates/crusty-gui/src-tauri/src/commands/podcast.rs`
   - Remove Phase-3 "video not supported" gate
   - Route video episodes through `play_video`

### `stream://` Protocol Implementation
```rust
// src-tauri/src/stream.rs
use http::{header::*, status::StatusCode};
use http_range::HttpRange;
use std::io::{Read, Seek, SeekFrom};

pub fn register_stream_protocol(builder: tauri::Builder<impl tauri::Runtime>) 
    -> tauri::Builder<impl tauri::Runtime> 
{
    builder.register_asynchronous_uri_scheme_protocol(
        "stream",
        move |_ctx, request, responder| {
            let video_id = request.uri().path().trim_start_matches('/').to_string();
            std::thread::spawn(move || {
                let resp = serve_video(&request, &video_id)
                    .unwrap_or_else(|_| not_found_response());
                responder.respond(resp);
            });
        },
    )
}

fn serve_video(
    request: &http::Request<Vec<u8>>,
    video_id: &str,
) -> Result<http::Response<Vec<u8>>, Box<dyn std::error::Error + Send + Sync>> {
    let path = dirs::cache_dir().unwrap()
        .join("crusty")
        .join(format!("{video_id}.mp4"));

    let mut file = std::fs::File::open(&path)?;
    let len = file.seek(SeekFrom::End(0))?;
    file.seek(SeekFrom::Start(0))?;

    let mut resp = http::Response::builder()
        .header(CONTENT_TYPE, "video/mp4")
        .header(ACCEPT_RANGES, "bytes");

    if let Some(range_hdr) = request.headers().get("range") {
        let ranges = HttpRange::parse(range_hdr.to_str()?, len)?;
        let range = ranges.first().ok_or("no range")?;
        let start = range.start;
        let end = (range.start + range.length - 1)
            .min(start + 2 * 1024 * 1024 - 1)
            .min(len - 1);
        let bytes_to_read = end + 1 - start;

        let mut buf = vec![0u8; bytes_to_read as usize];
        file.seek(SeekFrom::Start(start))?;
        file.read_exact(&mut buf)?;

        Ok(resp
            .status(StatusCode::PARTIAL_CONTENT)
            .header(CONTENT_RANGE, format!("bytes {start}-{end}/{len}"))
            .header(CONTENT_LENGTH, bytes_to_read)
            .body(buf)?)
    } else {
        let mut buf = Vec::with_capacity(len as usize);
        file.read_to_end(&mut buf)?;
        Ok(resp.header(CONTENT_LENGTH, len).body(buf)?)
    }
}
```

### Definition of Done
- [ ] Codec gate passed/documented (incl. `gst-libav` install note)
- [ ] Video plays + seeks via `stream://` with 206 ranges
- [ ] rodio and WebKitGTK audio never overlap (mutual exclusion enforced)
- [ ] MP3/audio path + all 40 `playback.rs` tests unaffected
- [ ] Range-parsing unit tests; 80%+ coverage on `stream.rs`

---

## Cross-Cutting Risks & Mitigations

| Risk | Mitigation |
|------|-----------|
| `query!` macro CI complexity | Use `query()` (runtime-checked); integration tests catch SQL errors |
| async `AppState::build` ripples | Init pool in Tauri `setup` (async); keep `PlaybackController` fully sync behind `Mutex` |
| History writes stall audio | WAL + short transactions; route writes to tokio task (mirror `AppStatusSink` pattern) |
| External API rate limits | SQLite cache for MBID→YouTube + similar-track lookups; token-bucket for MusicBrainz (1 req/s) |
| Secrets at rest | 0o600 DB file, never log values, redact in errors; document in `TECH_DEBT.md` |
| Breaking 40 `playback.rs` tests | `Store` trait keeps JSON code alive; TUI stays on `JsonStore`; all new logic additive |
| Linux video codec availability | Codec spike (Phase 4 Task 0) before any UI work; document `gst-libav` requirement |
| ListenBrainz MBID→YouTube | Multi-hop: MBID → MusicBrainz → title+artist → yt search; cache aggressively |

---

## New Workspace Members

```toml
# Root Cargo.toml — add to members:
members = [
    "crates/crusty-core",
    "crates/crusty-yt",
    "crates/crusty-tui",
    "crates/crusty-gui/src-tauri",
    "crates/crusty-db",        # Phase 0 — NEW
    "crates/crusty-podcast",   # Phase 3 — NEW
    "crates/crusty-scrobble",  # Phase 2 — NEW
]
```

## Crate Dependency Rules (enforce strictly)

| Crate | Allowed deps | Forbidden |
|-------|-------------|-----------|
| `crusty-core` | serde, anyhow, tokio (sync only), rodio, crossbeam | ratatui, tauri, sqlx |
| `crusty-db` | sqlx, crusty-core, anyhow, chrono | ratatui, tauri |
| `crusty-yt` | crusty-core, serde, reqwest, tokio | ratatui, tauri, sqlx |
| `crusty-podcast` | feed-rs, reqwest, sha1, hex, chrono, crusty-core | ratatui, tauri, sqlx |
| `crusty-scrobble` | scrobbled, listenbrainz, reqwest, crusty-core, crusty-yt | ratatui, tauri |
| `crusty-tui` | all above + ratatui, crossterm | tauri |
| `crusty-gui/src-tauri` | all above + tauri | ratatui, crossterm |

---

## Success Criteria (program-level)

- [ ] Each phase merges leaving the app fully working
- [ ] 40 existing `playback.rs` tests green after every phase
- [ ] `crusty-tui` compiles and runs after every phase
- [ ] `crusty-db`, `crusty-podcast`, `crusty-scrobble` have zero UI deps
- [ ] 80%+ coverage on all new crates/modules
- [ ] No new `TECH_DEBT.md` items without documented rationale

---

## Recommended Start

**Phase 0 first.** Before coding the `Store` trait extraction and async `AppState::build`, run the **consensus loop** (planner → architect → critic) on those two changes — they touch the load-bearing concurrency invariants in `state.rs`/`playback.rs`.

Specifically, get architect sign-off on:
1. `PlaybackController<S: Store>` generic bounds vs `Box<dyn Store + Send>` — which fits the existing `Mutex<RealController>` pattern better
2. Whether pool init belongs in `AppState::build` (blocking) or Tauri `setup` (async) given the existing `with_playback` mutex construction order
