//! Auth store — wraps the browser-account commands. Cookie-based auth: the user
//! picks a detected browser profile and yt-dlp reads that browser's YouTube
//! cookies at fetch time. We only handle account *descriptors*, never cookies.
//! Mirrors `auth.svelte.ts`.

use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::tauri;
use crate::types::BrowserAccount;

#[derive(Clone, Copy)]
pub struct AuthStore {
    pub accounts: RwSignal<Vec<BrowserAccount>>,
    pub current: RwSignal<Option<BrowserAccount>>,
    pub loading: RwSignal<bool>,
    pub error: RwSignal<Option<String>>,
    /// Whether the account-picker dropdown is open. Lifted into the store so the
    /// global keyboard handler (`o` to toggle, Esc to close) can drive it.
    pub menu_open: RwSignal<bool>,
    initialized: RwSignal<bool>,
}

impl AuthStore {
    pub fn new() -> Self {
        Self {
            accounts: RwSignal::new(Vec::new()),
            current: RwSignal::new(None),
            loading: RwSignal::new(false),
            error: RwSignal::new(None),
            menu_open: RwSignal::new(false),
            initialized: RwSignal::new(false),
        }
    }

    pub fn is_authenticated(&self) -> bool {
        self.current.with(Option::is_some)
    }

    /// Load detected accounts + the selected one. Idempotent.
    pub fn init(self) {
        if self.initialized.get_untracked() {
            return;
        }
        self.initialized.set(true);
        self.loading.set(true);
        self.error.set(None);
        spawn_local(async move {
            // Fetch sequentially but assign together so the UI never shows a
            // half-loaded contradictory state.
            let current =
                tauri::invoke_no_args::<Option<BrowserAccount>>("current_account").await;
            let accounts = tauri::invoke_no_args::<Vec<BrowserAccount>>("list_accounts").await;
            match (current, accounts) {
                (Ok(c), Ok(a)) => {
                    self.current.set(c);
                    self.accounts.set(a);
                }
                (Err(e), _) | (_, Err(e)) => self.error.set(Some(e)),
            }
            self.loading.set(false);
        });
    }

    /// Select an account: persist it and push its cookies into the backend.
    pub fn select(self, account: BrowserAccount) {
        self.error.set(None);
        spawn_local(async move {
            match tauri::invoke_unit(
                "select_account",
                &serde_json::json!({ "account": account.clone() }),
            )
            .await
            {
                Ok(()) => self.current.set(Some(account)),
                Err(e) => self.error.set(Some(e)),
            }
        });
    }

    /// Sign out: clear the selection and drop the backend cookie config.
    pub fn sign_out(self) {
        self.error.set(None);
        spawn_local(async move {
            match tauri::invoke_unit("sign_out", &serde_json::json!({})).await {
                Ok(()) => self.current.set(None),
                Err(e) => self.error.set(Some(e)),
            }
        });
    }
}

impl Default for AuthStore {
    fn default() -> Self {
        Self::new()
    }
}
