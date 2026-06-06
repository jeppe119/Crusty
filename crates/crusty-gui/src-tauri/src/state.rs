//! Tauri-managed application state.
//!
//! Holds the [`AudioEngine`]. The engine owns its `!Send` rodio player on a
//! dedicated thread; the value held here is the `Send + Sync` *handle*, so it is
//! safe to `.manage()` and access from command handlers. Spawned async tasks
//! (snapshot/event emitters, MPRIS) take a cheap [`EngineController`] via
//! [`AudioEngine::controller`] rather than borrowing this state.

use crusty_core::{AudioEngine, EngineController};

/// Application state managed by Tauri (`.manage(AppState::new())`).
pub struct AppState {
    engine: AudioEngine,
}

impl AppState {
    /// Construct with a freshly started audio engine.
    #[must_use]
    pub fn new() -> Self {
        Self {
            engine: AudioEngine::new(),
        }
    }

    /// Borrow the engine handle (for `subscribe`/`subscribe_events` at setup).
    #[must_use]
    pub fn engine(&self) -> &AudioEngine {
        &self.engine
    }

    /// A cheap, cloneable control handle for command handlers + spawned tasks.
    #[must_use]
    pub fn controller(&self) -> EngineController {
        self.engine.controller()
    }
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}
