# ADR-013: `Store` Trait Abstraction + SQLite Persistence (rusqlite)

**Status:** Approved (consensus loop: Planner → Architect → Critic × 6 iterations)
**Date:** 2026-06-07
**Supersedes:** Original 4-decision draft (sqlx + async build + 9-method trait)

---

## Context

`PlaybackController` hard-depends on the concrete `PersistenceService` (flat JSON). We need a transactional, corruption-resistant persistence backend (SQLite) without destabilising the sync controller or breaking the 40 existing unit tests.

---

## Decisions

### 1. Driver: `rusqlite` (not sqlx)

`rusqlite = { version = "0.32", features = ["bundled"] }` in `crates/crusty-core/Cargo.toml`.

**Why not sqlx:** The `Store` trait is synchronous (controller is sync, runs under `std::sync::Mutex`). sqlx is async-native; bridging it to a sync trait via `block_in_place` under a `std::Mutex` is the sync-over-async antipattern — `block_in_place` panics on current-thread runtimes, and holding the mutex while blocking a tokio worker causes UI freezes on low-core machines. rusqlite is natively synchronous: `Mutex<rusqlite::Connection>` is `Send + Sync`, no bridge, no runtime coupling.

**Bundled feature:** compiles SQLite from vendored source, no system `libsqlite3` dependency. Requires a C toolchain at build time (`cc`/`clang` on Linux/macOS, MSVC Build Tools on Windows).

### 2. `Store` trait — 6-method runtime subset

The trait exposes **only what `PlaybackController` calls at runtime** (verified against `playback.rs:425,441,468,510,514,522,536`):

```rust
// crates/crusty-core/src/persistence.rs

use anyhow::Result;
use crate::model::PersistedQueue;
use crate::Track;

/// Runtime persistence surface used by `PlaybackController`.
///
/// This is the runtime subset only — the 6 methods the controller calls while
/// the app is live. Boot-time reads (`load_history`, `load_download_cache`) and
/// the poller's `save_download_cache` are NOT here.
///
/// Used as `Box<dyn Store + Send + Sync>` in the controller.
pub trait Store {
    fn clear_playback_state(&self);
    fn load_playback_state(&self) -> Option<PlaybackState>;
    fn save_playback_state(&self, state: &PlaybackState) -> Result<()>;
    fn save_history(&self, history: &[Track]) -> Result<()>;
    fn save_queue(&self, state: &PersistedQueue) -> Result<()>;
    fn load_queue(&self) -> Result<PersistedQueue>;
}
```

**Method partition:**

| Method | Where | Why |
|--------|-------|-----|
| `clear_playback_state`, `load_playback_state`, `save_playback_state`, `save_history`, `save_queue`, `load_queue` | **Trait (runtime)** | Called by controller at runtime |
| `load_history`, `load_download_cache` | **Boot-only concrete in `AppState::build`** | Called once at startup, not by controller |
| `save_download_cache` | **Poller-only (JSON, off-trait)** | Called by poller at `lib.rs:191-193` via fresh `PersistenceService::new()` |

`impl Store for PersistenceService` delegates to existing inherent methods (one-line bodies). `PersistenceService` inherent methods are **untouched** — protects `crusty-tui` at `app.rs:23,57,128,232` and the poller at `lib.rs:192`.

### 3. `Box<dyn Store + Send + Sync>` in `PlaybackController`

`PlaybackController<P, D, S>` keeps its 3 generics. Field changes:
- `persistence: PersistenceService` → `persistence: Box<dyn Store + Send + Sync>`
- `PlaybackController::new` parameter at `:156`: same change

**Why not a 4th generic `<P, D, S, St: Store>`:** Would propagate into `RealController`, `TestController`, `make()`, every `with_playback` closure, and command signatures. Box confines the change to one field + one constructor param.

**Why not `Arc<dyn Store>`:** Controller is the sole owner; `SqliteStore` holds `Arc<Pool>` internally if needed — no need to leak `Arc` to the boundary.

### 4. `AppState::build` stays synchronous

`SqliteStore::open()` is a sync rusqlite call. No `block_on` added to `setup`. The original Decision 2 (async build + `tauri::async_runtime::block_on`) is **deleted** — its only justification was sqlx.

```rust
// crates/crusty-gui/src-tauri/src/state.rs

pub fn build(app: &AppHandle) -> Result<Self, String> {
    let dir = config::config_dir().map_err(|e| e.to_string())?;

    // Open concrete SqliteStore FIRST (before boxing)
    let sqlite_store = SqliteStore::open(&dir).map_err(|e| e.to_string())?;

    // Call inherent load_history() on CONCRETE type (not on Box<dyn Store>)
    let history = sqlite_store.load_history().map_err(|e| e.to_string())?;

    // Download cache stays JSON (infallible, no ?)
    let download_cache = PersistenceService::from_dir(dir.clone()).load_download_cache();

    // Box AFTER all inherent calls
    let store: Box<dyn Store + Send + Sync> = Box::new(sqlite_store);

    let mut queue = Queue::new();
    for track in history {
        queue.add_to_history(track);
    }
    queue.limit_history(crusty_core::persistence::MAX_HISTORY_SIZE);

    let downloads = DownloadManager::with_cache(download_cache);
    let cookie_config = resolve_cookie_config();

    let controller = PlaybackController::new(
        queue, downloads, engine.controller(),
        store, AppStatusSink::new(app.clone()), cookie_config,
    );

    Ok(Self { engine: AudioEngine::new(), playback: Mutex::new(controller) })
}
```

### 5. Download cache stays JSON

The download cache (`video_id → file_path`) is a regenerable warm-start hint, existence-filtered on every load. It is not authoritative session state. Moving it to SQLite would require touching the poller's call site and the `crusty-tui` pattern — for no integrity benefit. It stays JSON.

This is **not** split-brain: the two stores own disjoint data (SQLite = session state; JSON = regenerable cache hint).

### 6. Boot failure = hard exit (Phase 1 MVP)

```rust
// In setup() closure:
let state = match AppState::build(&app.handle()) {
    Ok(s) => s,
    Err(e) => {
        eprintln!("FATAL: database init failed: {e}");
        return Err(e.into());
    }
};
app.manage(state);
// spawn_engine_bridges / spawn_download_poller / restore block unchanged
```

No silent JSON fallback (split-brain forbidden). No background-thread slot model (too much blast radius for Phase 1). DB failure = hard exit with logged error. Retry/Reset UX deferred to Phase 1.5.

---

## Alternatives Rejected

| Option | Reason |
|--------|--------|
| sqlx + `block_in_place` bridge | Sync-over-async antipattern; panics on current-thread runtime; worker starvation under `std::Mutex` |
| Async `AppState::build` + `block_on` in setup | Only needed for sqlx; removed with sqlx |
| 4th generic `<P,D,S,St: Store>` | Propagates everywhere; Box confines change to one field |
| `Arc<dyn Store>` | Shared ownership unneeded; share pool inside impl |
| Download cache in SQLite | Poller/TUI blast radius; no integrity benefit for regenerable data |
| Silent JSON fallback on DB failure | Split-brain storage; forbidden by architect mandate |
| Background-thread slot model for recovery | Requires converting all `app.state::<AppState>()` sites + re-sequencing spawns; deferred |

---

## Consequences

- `PlaybackController` keeps 3 generics; `RealController`/`AppState` signatures unchanged
- `crusty-tui` compiles unchanged (uses `PersistenceService` concretely)
- All 40 `playback.rs` unit tests pass with `Box<dyn Store>` (JsonStore)
- `SqliteStore` implements the 6 trait methods + exposes `load_history()` as inherent for boot
- Build requires C toolchain (for `rusqlite` bundled)
- DB failure in Phase 1 = hard exit; Retry/Reset UX is Phase 1.5

---

## Implementation Plan

### Phase 0 — Behavior-Preserving Refactor (JsonStore active)

**Goal:** Controller depends on `Box<dyn Store + Send + Sync>`; active store is `PersistenceService`. Zero behavior change.

**Steps:**

1. Add `Store` trait + `impl Store for PersistenceService` in `crates/crusty-core/src/persistence.rs`
2. `pub use persistence::Store` from `crates/crusty-core/src/lib.rs`
3. Change controller field + constructor (`playback.rs:140,156`): `persistence: PersistenceService` → `persistence: Box<dyn Store + Send + Sync>`
4. Wire JsonStore in `build` (`state.rs`): box `PersistenceService` after boot reads
5. Migrate tests:
   - `save_state` helper (`:1471`): `fn save_state(p: &PersistenceService, …)` → `fn save_state(p: &dyn Store, …)`
   - 6 callers (`:1488, :1497, :1509, :1526, :1541, :1552`): `save_state(&c.persistence, …)` → `save_state(&*c.persistence, …)`
   - Method-call sites (`:1516, :1578, :1592, :1607, :1654`): **no change** (auto-deref through Box)
   - `:1610` (`load_history` read-back): `PersistenceService::from_dir(tmp.path().to_path_buf()).load_history()` (concrete, not through trait)
   - `make()` (`:812-827`) + `real_controller()` (`:1741-1757`): `Box::new(PersistenceService::from_dir(…)) as Box<dyn Store + Send + Sync>`
   - Add `use crusty_core::Store` to test module

**Green-gate:**
```bash
cargo test -p crusty-gui -p crusty-core \
  && cargo build -p crusty-tui \
  && cargo clippy --all -- -D warnings
```

### Phase 1 — SqliteStore + rusqlite

**Goal:** Authoritative session state moves to SQLite. Build stays sync. Boot failure = hard exit.

**Steps:**

1. Add `rusqlite = { version = "0.32", features = ["bundled"] }` to `crates/crusty-core/Cargo.toml`

2. Create `SqliteStore` in `crates/crusty-core/src/sqlite_store.rs`:
   - `pub struct SqliteStore { conn: Mutex<rusqlite::Connection> }`
   - `pub fn open(config_dir: &Path) -> anyhow::Result<Self>`:
     - Open `config_dir.join("crusty.db")` with `rusqlite::Connection::open`
     - Issue pragmas **outside any transaction**: `PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON; PRAGMA synchronous=NORMAL`
     - Run migrations (`CREATE TABLE IF NOT EXISTS` for `playback_state`, `history`, `queue_tracks`, `queue_current`, `migrations`)
     - Run `import_json_if_empty(config_dir, &conn)` (one-time, see below)
   - `pub fn load_history(&self) -> anyhow::Result<Vec<Track>>` — inherent, for boot read
   - `impl Store for SqliteStore`: 6 methods, each acquires `self.conn.lock()`, no `.await`

3. JSON→SQLite import (idempotent):
   - Gate: `SELECT COUNT(*) FROM migrations WHERE name='json_import_v1'` — if row absent, run import
   - Single transaction: read JSON via `PersistenceService::from_dir(config_dir)`, INSERT rows, `INSERT INTO migrations(name) VALUES ('json_import_v1')`, COMMIT
   - Interrupt safety: transaction rolled back on crash → no `migrations` row → re-runs cleanly next boot
   - `PRAGMA journal_mode=WAL` issued BEFORE the transaction (outside it)

4. Rewrite `AppState::build` (see §Decision 4 above)

5. Boot failure handling in `setup()` (see §Decision 6 above)

6. `reset_db_files` utility (for future Retry/Reset UX):

```rust
/// Pure: compute (from, to) rename pairs for session-state files.
/// download_cache.json excluded (regenerable, not session state).
pub fn reset_db_paths(dir: &Path, ts: u64) -> Vec<(PathBuf, PathBuf)> {
    const SESSION_FILES: [&str; 4] = [
        "crusty.db",
        "history.json",
        "queue.json",
        "playback_state.json",
    ];
    SESSION_FILES
        .iter()
        .map(|name| (dir.join(name), dir.join(format!("{name}.bak-{ts}"))))
        .collect()
}

/// Impure: perform the renames. Skips files that don't exist.
pub fn reset_db_files(dir: &Path) -> io::Result<()> {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| io::Error::new(io::ErrorKind::Other, e))?
        .as_secs();

    for (from, to) in reset_db_paths(dir, ts) {
        match fs::rename(&from, &to) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}
```

**Note:** `io::Error::new(io::ErrorKind::Other, e)` may trigger `clippy::io_other_error` lint on recent toolchains. If CI runs `clippy -D warnings`, use `io::Error::other(e)` instead (available since Rust 1.74).

**Green-gate:**
```bash
cargo test -p crusty-gui -p crusty-core \
  && cargo build -p crusty-tui \
  && cargo clippy --all -- -D warnings
```
Plus manual smoke: play → quit → relaunch → queue + position restored via SQLite (not JSON).

---

## Acceptance Criteria

### Phase 0
- [ ] `Store` trait object-safe; `Box<dyn Store + Send + Sync>` compiles
- [ ] `PlaybackController::new` (`:156`) takes `Box<dyn Store + Send + Sync>`
- [ ] `save_state` helper (`:1471`) takes `&dyn Store`; 6 callers use `&*c.persistence`
- [ ] Method-call sites (`:1516, :1578, :1592, :1607, :1654`) unchanged and compile
- [ ] `crusty-tui` builds unchanged; `PersistenceService` inherent methods untouched
- [ ] All existing tests pass; on-disk JSON byte-format unchanged
- [ ] Phase 0 green-gate passes

### Phase 1
- [ ] `AppState::build` is still `fn … -> Result<Self, String>` (sync); no `block_on` added
- [ ] `load_history()` called on concrete `SqliteStore` before boxing (not on `Box<dyn Store>`)
- [ ] `load_download_cache()` has no `?` (infallible)
- [ ] `SystemTimeError` mapped to `io::Error` via `io::Error::new(io::ErrorKind::Other, e)` (or `io::Error::other(e)`)
- [ ] `reset_db_files` match: `Ok(())` arm separate from guarded `Err` arm (no or-pattern)
- [ ] SQLite opens with WAL on healthy DB; app starts normally
- [ ] DB failure = hard exit with logged error (no silent JSON fallback, no split-brain)
- [ ] `spawn_engine_bridges` / `spawn_download_poller` / restore block run only on `Ok` path
- [ ] JSON→SQLite import runs exactly once (gated by `migrations` table row, single transaction)
- [ ] Interrupted import rolls back fully; re-runs cleanly next boot
- [ ] Play → quit → relaunch restores queue + position via SQLite
- [ ] `reset_db_paths` unit test (no FS): 4 pairs, correct `.bak-{ts}` suffix, excludes `download_cache.json`
- [ ] `reset_db_files` integration test: renames existing files, skips missing (NotFound), propagates non-NotFound errors, leaves `download_cache.json` untouched
- [ ] `rusqlite` uses `bundled`; C toolchain documented as build prerequisite
- [ ] `PRAGMA journal_mode=WAL` issued outside any transaction
- [ ] Phase 1 green-gate + manual smoke test pass

---

## Deferred (Phase 1.5)

- In-app Retry / Reset DB recovery flow (button-driven `reset_db_files` + re-init without restart)
- Native OS dialog for friendlier failure messaging
- "Degraded mode" banner/toast

`reset_db_files` is already implemented and tested — the future UX is a thin layer over proven logic.

---

## Schema (Phase 1 migrations)

```sql
-- Issued outside any transaction:
-- PRAGMA journal_mode=WAL;
-- PRAGMA foreign_keys=ON;
-- PRAGMA synchronous=NORMAL;

CREATE TABLE IF NOT EXISTS playback_state (
    id          INTEGER PRIMARY KEY CHECK(id = 1),  -- single row
    video_id    TEXT NOT NULL,
    position_s  REAL NOT NULL DEFAULT 0,
    title       TEXT NOT NULL DEFAULT '',
    duration_s  REAL NOT NULL DEFAULT 0,
    volume      INTEGER NOT NULL DEFAULT 100
);

CREATE TABLE IF NOT EXISTS history (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    video_id    TEXT NOT NULL,
    title       TEXT NOT NULL,
    artist      TEXT NOT NULL,
    duration_s  INTEGER,
    url         TEXT NOT NULL,
    added_at    INTEGER NOT NULL DEFAULT (unixepoch())
);

CREATE TABLE IF NOT EXISTS queue_tracks (
    position    INTEGER NOT NULL,
    video_id    TEXT NOT NULL,
    title       TEXT NOT NULL,
    artist      TEXT NOT NULL,
    duration_s  INTEGER,
    url         TEXT NOT NULL,
    PRIMARY KEY (position)
);

CREATE TABLE IF NOT EXISTS queue_current (
    id          INTEGER PRIMARY KEY CHECK(id = 1),  -- single row
    position    INTEGER  -- NULL = no current track
);

CREATE TABLE IF NOT EXISTS migrations (
    name        TEXT PRIMARY KEY,
    applied_at  INTEGER NOT NULL DEFAULT (unixepoch())
);
```
