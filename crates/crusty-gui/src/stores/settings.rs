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

/// In-app sidebar logo choices: (id, label, asset path). An empty path means
/// "no logo" — the brand block is hidden entirely.
pub const LOGOS: &[(&str, &str, &str)] = &[
    ("mascot", "Mascot", "/assets/crusty-logo.png"),
    ("c", "Mechanical C", "/assets/crusty-logo-c.png"),
    ("none", "Hidden", ""),
];

/// Resolve a logo id to its asset path. Returns `None` for the "hidden" choice
/// (or an empty path), so the caller can omit the brand block.
#[must_use]
pub fn logo_src(id: &str) -> Option<&'static str> {
    LOGOS
        .iter()
        .find(|(lid, _, _)| *lid == id)
        .map(|(_, _, src)| *src)
        .filter(|src| !src.is_empty())
}

#[derive(Clone, Copy)]
pub struct SettingsStore {
    pub decorations: RwSignal<bool>,
    pub theme: RwSignal<String>,
    pub logo: RwSignal<String>,
    initialized: RwSignal<bool>,
}

impl SettingsStore {
    pub fn new() -> Self {
        Self {
            decorations: RwSignal::new(true),
            theme: RwSignal::new("matugen".to_string()),
            logo: RwSignal::new("mascot".to_string()),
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
            let prefs = tauri::invoke_no_args::<Prefs>("get_prefs")
                .await
                .unwrap_or_default();
            self.decorations.set(prefs.decorations);
            self.theme.set(prefs.theme.clone());
            self.logo.set(prefs.logo.clone());
            apply_theme(&prefs.theme);
        });
    }

    /// Toggle the OS/Tauri title bar (decorations) and persist.
    pub fn set_decorations(self, enabled: bool) {
        self.decorations.set(enabled);
        spawn_local(async move {
            let _ = tauri::invoke_unit(
                "set_decorations",
                &serde_json::json!({ "enabled": enabled }),
            )
            .await;
        });
    }

    /// Select a theme, apply it to the document, and persist.
    pub fn set_theme(self, theme: String) {
        self.theme.set(theme.clone());
        apply_theme(&theme);
        spawn_local(async move {
            let _ = tauri::invoke_unit("set_theme", &serde_json::json!({ "theme": theme })).await;
        });
    }

    /// Select the in-app sidebar logo and persist.
    pub fn set_logo(self, logo: String) {
        self.logo.set(logo.clone());
        spawn_local(async move {
            let _ = tauri::invoke_unit("set_logo", &serde_json::json!({ "logo": logo })).await;
        });
    }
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
