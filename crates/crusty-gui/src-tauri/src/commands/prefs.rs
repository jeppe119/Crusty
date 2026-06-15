//! User preference commands: window decorations (title bar) toggle + theme
//! choice, persisted to `~/.config/<app>/prefs.json` so they survive restarts.
//!
//! Window decorations matter for tiling-WM users who want the app to render
//! without the OS/Tauri title bar. The preference is applied to the main window
//! at startup (see `lib.rs setup`) and live via [`set_decorations`].

use serde::{Deserialize, Serialize};
use tauri::Manager;

const PREFS_FILE: &str = "prefs.json";
const MAIN_WINDOW: &str = "main";

/// Persisted user preferences.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Prefs {
    /// Whether the OS/Tauri window title bar (decorations) is shown.
    #[serde(default = "default_true")]
    pub decorations: bool,
    /// DaisyUI/CSS theme name (or "matugen" for the wallpaper-derived theme).
    #[serde(default = "default_theme")]
    pub theme: String,
    /// In-app sidebar logo choice: "mascot" (the crab) or "c" (the mechanical C).
    #[serde(default = "default_logo")]
    pub logo: String,
}

fn default_true() -> bool {
    true
}
fn default_theme() -> String {
    "matugen".to_string()
}
fn default_logo() -> String {
    "mascot".to_string()
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            decorations: true,
            theme: default_theme(),
            logo: default_logo(),
        }
    }
}

fn prefs_path() -> Option<std::path::PathBuf> {
    Some(
        crusty_core::PersistenceService::new()
            .ok()?
            .config_dir()
            .join(PREFS_FILE),
    )
}

/// Load persisted preferences (defaults if absent/invalid).
#[must_use]
pub fn load_prefs() -> Prefs {
    let Some(path) = prefs_path() else {
        return Prefs::default();
    };
    std::fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_prefs(prefs: &Prefs) -> Result<(), String> {
    let path = prefs_path().ok_or("no config dir")?;
    let json = serde_json::to_string_pretty(prefs).map_err(|e| e.to_string())?;
    crusty_core::persistence::write_atomic(&path, json.as_bytes()).map_err(|e| e.to_string())
}

/// Return the current preferences for the frontend to render the settings UI.
#[tauri::command]
pub fn get_prefs() -> Prefs {
    load_prefs()
}

/// Toggle the main window's title bar (decorations) and persist the choice.
#[tauri::command]
pub fn set_decorations(app: tauri::AppHandle, enabled: bool) -> Result<(), String> {
    if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
        window.set_decorations(enabled).map_err(|e| e.to_string())?;
    }
    let mut prefs = load_prefs();
    prefs.decorations = enabled;
    save_prefs(&prefs)
}

/// Persist the chosen theme name (the frontend applies it via CSS/data-theme).
#[tauri::command]
pub fn set_theme(theme: String) -> Result<(), String> {
    let mut prefs = load_prefs();
    prefs.theme = theme;
    save_prefs(&prefs)
}

/// Persist the chosen in-app logo ("mascot" or "c"). The frontend swaps the
/// sidebar image source.
#[tauri::command]
pub fn set_logo(logo: String) -> Result<(), String> {
    let mut prefs = load_prefs();
    prefs.logo = logo;
    save_prefs(&prefs)
}
