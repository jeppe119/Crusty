//! Matugen → CSS-variable runtime theme bridge.
//!
//! matugen writes `~/.config/crusty/theme.css` (a `:root { --md-sys-color-*: … }`
//! block derived from the wallpaper). We read it, sanitize it, inject the tokens
//! into a `<style id="matugen">` element, and re-inject on change. `styles/main.css`
//! maps those tokens onto its `--bg/--primary/...` slots via `var(--md-sys-color-*,
//! <fallback>)`, so when the file is absent the static fallbacks apply and nothing
//! breaks.
//!
//! [`build_matugen_style`] is a pure, unit-tested sanitizer: it extracts ONLY
//! `--md-sys-color-*` declarations with safe values, discarding everything else.
//! Defense-in-depth — the file lives in the user's own config dir, but we never
//! inject arbitrary CSS read off disk.

use leptos::task::spawn_local;

use crate::tauri;

/// The id of the injected style element holding the matugen tokens.
const MATUGEN_STYLE_ID: &str = "matugen";
/// matugen's output path, relative to `~/.config`.
const THEME_REL_PATH: &str = "crusty/theme.css";
/// Its directory. Watched instead of the file so a theme.css that first appears
/// after launch (first matugen run) is still picked up live.
/// ponytail: any write in the dir (queue.json, volume.json…) also triggers a
/// re-read of the few-KB theme.css; filter on the event path if that ever matters.
const THEME_DIR_REL_PATH: &str = "crusty";
/// Defensive read cap; a real theme.css is a few KB.
const MAX_THEME_BYTES: usize = 256 * 1024;

/// Whether a CSS value is a safe color shape for an `--md-sys-color-*` token.
/// Accepts hex, `rgb()/rgba()/hsl()/hsla()`, and bare keywords; rejects anything
/// with `;{}`, urls, or expressions.
fn is_safe_value(value: &str) -> bool {
    let v = value.trim();
    if v.is_empty() || v.len() > 64 {
        return false;
    }
    if let Some(hex) = v.strip_prefix('#') {
        return matches!(hex.len(), 3 | 4 | 6 | 8) && hex.chars().all(|c| c.is_ascii_hexdigit());
    }
    if let Some(rest) = v
        .strip_prefix("rgb(")
        .or_else(|| v.strip_prefix("rgba("))
        .or_else(|| v.strip_prefix("hsl("))
        .or_else(|| v.strip_prefix("hsla("))
    {
        let Some(inner) = rest.strip_suffix(')') else {
            return false;
        };
        return inner
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '.' | ',' | '%' | ' ' | '/'));
    }
    // Bare keyword (e.g. "transparent", "white").
    v.chars().all(|c| c.is_ascii_alphabetic())
}

/// Extract sanitized `--md-sys-color-*` declarations from raw theme.css and wrap
/// them in a `:root { … }` block. Returns an empty string when there are no
/// valid tokens (the caller then leaves the static fallbacks in place).
///
/// Pure: no DOM, no IO.
#[must_use]
pub fn build_matugen_style(css_text: &str) -> String {
    const PREFIX: &str = "--md-sys-color-";
    let mut decls: Vec<String> = Vec::new();
    // Split into individual declarations on `;`. A chunk may carry leading
    // selector text (`:root {`) or a trailing close brace from the wrapper.
    for raw in css_text.split(';') {
        // Locate the property by its `--md-sys-color-` prefix (NOT the first `:`,
        // which would match the `:root` selector's colon).
        let Some(start) = raw.find(PREFIX) else {
            continue;
        };
        let decl = &raw[start..];
        let Some((prop, value)) = decl.split_once(':') else {
            continue;
        };
        let prop = prop.trim();
        let valid_prop = prop[2..]
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-');
        if !valid_prop {
            continue;
        }
        // The value may carry a trailing `}` from the wrapper's close brace.
        let value = value.trim().trim_end_matches('}').trim();
        if is_safe_value(value) {
            decls.push(format!("  {prop}: {value};"));
        }
    }
    if decls.is_empty() {
        return String::new();
    }
    format!(":root {{\n{}\n}}", decls.join("\n"))
}

/// Inject (or replace) the `<style id="matugen">` element's body. An empty body
/// removes the element so the static fallbacks take over.
fn apply_matugen_style(body: &str) {
    let document = leptos::prelude::document();
    let existing = document.get_element_by_id(MATUGEN_STYLE_ID);
    if body.is_empty() {
        if let Some(el) = existing {
            el.remove();
        }
        return;
    }
    let el = match existing {
        Some(el) => el,
        None => {
            let Ok(el) = document.create_element("style") else {
                return;
            };
            let _ = el.set_attribute("id", MATUGEN_STYLE_ID);
            if let Some(head) = document.head() {
                let _ = head.append_child(&el);
            }
            el
        }
    };
    el.set_text_content(Some(body));
}

/// The wallpaper named in theme.css's `Source image:` header line (file name
/// only), so the UI can show which wallpaper the current palette came from.
#[must_use]
pub fn source_image(css: &str) -> Option<&str> {
    css.lines()
        .find_map(|l| l.split("Source image:").nth(1))
        .map(|rest| rest.trim().trim_end_matches("*/").trim())
        .and_then(|path| path.rsplit('/').next())
        .filter(|name| !name.is_empty())
}

/// Read `theme.css` once (if present, within the size cap), sanitize, and apply.
/// Returns a one-line human status for the Settings "Reload theme" action.
pub async fn reload() -> String {
    if !tauri::config_exists(THEME_REL_PATH).await {
        apply_matugen_style("");
        return "No ~/.config/crusty/theme.css — register the template (see SETUP.md)".into();
    }
    match tauri::read_config_text(THEME_REL_PATH).await {
        Ok(css) if css.len() <= MAX_THEME_BYTES => {
            apply_matugen_style(&build_matugen_style(&css));
            match source_image(&css) {
                Some(name) => format!("Theme from {name}"),
                None => "Theme applied".into(),
            }
        }
        Ok(_) => {
            leptos::logging::log!("matugen theme.css too large, ignoring");
            "theme.css too large, ignored".into()
        }
        Err(e) => {
            leptos::logging::log!("matugen theme reload failed: {e}");
            format!("Theme reload failed: {e}")
        }
    }
}

/// Initialize the matugen theme bridge: read once, then watch the file and
/// re-inject on change. Best-effort and import-safe — outside Tauri (or when the
/// plugin/file is unavailable) it degrades to the static `main.css` fallbacks.
///
/// Returns a watch handle that stops the file watch when dropped; callers stash
/// it for the app lifetime. `None` when there's nothing to watch.
pub async fn init_theme() -> Option<tauri::Unlisten> {
    if !tauri::is_tauri() {
        return None;
    }
    reload().await;
    match tauri::watch_config(THEME_DIR_REL_PATH, || {
        spawn_local(async {
            reload().await;
        })
    })
    .await
    {
        Ok(handle) => Some(handle),
        Err(e) => {
            // The config dir is created by the backend's persistence layer, so
            // this only fails if the fs plugin itself is unavailable; the
            // initial reload already applied the static fallbacks.
            leptos::logging::log!("matugen theme watch unavailable: {e}");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_valid_tokens() {
        let css = ":root { --md-sys-color-primary: #db7741; --md-sys-color-surface: #16151c; }";
        let out = build_matugen_style(css);
        assert!(out.contains("--md-sys-color-primary: #db7741;"));
        assert!(out.contains("--md-sys-color-surface: #16151c;"));
        assert!(out.starts_with(":root {"));
    }

    #[test]
    fn source_image_reads_header_file_name() {
        let css = "/* Generated by matugen — DO NOT EDIT.\n * Source image: /home/me/walls/sea.jpg\n *\n */\n:root {}";
        assert_eq!(source_image(css), Some("sea.jpg"));
        assert_eq!(source_image(":root { --md-sys-color-primary: #fff; }"), None);
    }

    #[test]
    fn empty_when_no_tokens() {
        assert_eq!(build_matugen_style(""), "");
        assert_eq!(build_matugen_style("body { color: red; }"), "");
    }

    #[test]
    fn drops_non_matugen_properties() {
        let css = "--md-sys-color-primary: #fff; color: red; --other: blue;";
        let out = build_matugen_style(css);
        assert!(out.contains("--md-sys-color-primary"));
        assert!(!out.contains("--other"));
        assert!(!out.contains("color: red"));
    }

    #[test]
    fn rejects_unsafe_values() {
        // url() / expressions / brace escapes are rejected.
        let css = "--md-sys-color-primary: url(evil.png); --md-sys-color-accent: #abc;";
        let out = build_matugen_style(css);
        assert!(!out.contains("url"));
        assert!(out.contains("--md-sys-color-accent: #abc;"));
    }

    #[test]
    fn accepts_rgb_and_keywords() {
        let css = "--md-sys-color-a: rgb(1, 2, 3); --md-sys-color-b: rgba(1,2,3,0.5); --md-sys-color-c: transparent;";
        let out = build_matugen_style(css);
        assert!(out.contains("--md-sys-color-a: rgb(1, 2, 3);"));
        assert!(out.contains("--md-sys-color-b: rgba(1,2,3,0.5);"));
        assert!(out.contains("--md-sys-color-c: transparent;"));
    }

    #[test]
    fn rejects_value_with_braces() {
        let css = "--md-sys-color-x: #fff } body{color:red";
        let out = build_matugen_style(css);
        // The "#fff }" value is rejected (contains a brace → not a clean hex).
        assert_eq!(out, "");
    }
}
