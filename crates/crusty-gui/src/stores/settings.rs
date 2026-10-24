//! Settings store — window decorations (title bar) + theme choice, persisted by
//! the backend (`prefs.json`). Loaded once on mount; changes apply live.

use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::tauri;
use crate::types::Prefs;

/// Built-in theme choices. "matugen" follows the wallpaper-derived palette (the
/// runtime bridge in `theme.rs`); the others are static `data-theme` variants.
pub const THEMES: &[(&str, &str)] = &[
    ("matugen", "Matugen (wallpaper)"),
    ("crusty-c", "Crusty C"),
    ("crusty-v", "Crusty V"),
];

#[derive(Clone, Copy)]
pub struct SettingsStore {
    pub decorations: RwSignal<bool>,
    pub theme: RwSignal<String>,
    /// Whether the Settings dropdown is open. Lifted here so the global Esc
    /// handler can close it (same pattern as `AuthStore::menu_open`).
    pub menu_open: RwSignal<bool>,
    initialized: RwSignal<bool>,
}

impl SettingsStore {
    pub fn new() -> Self {
        Self {
            decorations: RwSignal::new(true),
            theme: RwSignal::new("matugen".to_string()),
            menu_open: RwSignal::new(false),
            initialized: RwSignal::new(false),
        }
    }

    /// Load persisted prefs once and apply the theme to the document. Idempotent.
    pub fn init(self) {
        if self.initialized.get_untracked() {
            return;
        }
        self.initialized.set(true);
        spawn_local(async move {
            let prefs = match tauri::invoke_no_args::<Prefs>("get_prefs").await {
                Ok(p) => p,
                Err(e) => {
                    leptos::logging::error!("[settings] get_prefs failed: {e}");
                    Prefs::default()
                }
            };
            self.decorations.set(prefs.decorations);
            self.theme.set(prefs.theme.clone());
            apply_theme(&prefs.theme);
        });
    }

    /// Toggle the OS/Tauri title bar (decorations) and persist.
    pub fn set_decorations(self, enabled: bool) {
        self.decorations.set(enabled);
        persist("set_decorations", serde_json::json!({ "enabled": enabled }));
    }

    /// Select a theme, apply it to the document, and persist.
    pub fn set_theme(self, theme: String) {
        self.theme.set(theme.clone());
        apply_theme(&theme);
        persist("set_theme", serde_json::json!({ "theme": theme }));
    }
}

/// Fire a persistence command; the signal was already updated optimistically,
/// so a failure only needs to be visible in the console.
fn persist(cmd: &'static str, args: serde_json::Value) {
    spawn_local(async move {
        if let Err(e) = tauri::invoke_unit(cmd, &args).await {
            leptos::logging::error!("[settings] invoke '{cmd}' failed: {e}");
        }
    });
}

impl Default for SettingsStore {
    fn default() -> Self {
        Self::new()
    }
}

/// Set `data-theme` on the document root so the CSS theme variants apply. The
/// matugen runtime bridge keys off `[data-theme="crusty"]`, so "matugen" maps to
/// that; static variants use their own name.
fn apply_theme(theme: &str) {
    let doc = leptos::prelude::document();
    if let Some(root) = doc.document_element() {
        let value = if theme == "matugen" { "crusty" } else { theme };
        let _ = root.set_attribute("data-theme", value);
    }
}
