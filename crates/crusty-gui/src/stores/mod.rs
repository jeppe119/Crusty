//! Reactive stores, provided once at the app root via Leptos context and read
//! by child components with [`use_stores`].

mod auth;
mod feed;
mod player;
mod queue;
mod settings;

pub use auth::AuthStore;
pub use feed::FeedStore;
pub use player::PlayerStore;
pub use queue::QueueStore;
pub use settings::{logo_src, SettingsStore, LOGOS, THEMES};

use leptos::prelude::*;

/// All app stores, bundled for a single context provide/expect. `Copy` so it can
/// be pulled into any closure or child component cheaply.
#[derive(Clone, Copy)]
pub struct Stores {
    pub player: PlayerStore,
    pub queue: QueueStore,
    pub feed: FeedStore,
    pub auth: AuthStore,
    pub settings: SettingsStore,
}

impl Stores {
    pub fn new() -> Self {
        Self {
            player: PlayerStore::new(),
            queue: QueueStore::new(),
            feed: FeedStore::new(),
            auth: AuthStore::new(),
            settings: SettingsStore::new(),
        }
    }
}

impl Default for Stores {
    fn default() -> Self {
        Self::new()
    }
}

/// Make the stores available to the whole component tree.
pub fn provide_stores() -> Stores {
    let stores = Stores::new();
    provide_context(stores);
    stores
}

/// Read the stores from context. Panics if [`provide_stores`] wasn't called
/// (a programming error — the root always provides them).
pub fn use_stores() -> Stores {
    expect_context::<Stores>()
}
