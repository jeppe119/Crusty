//! Global keyboard shortcuts, mapping the TUI keymap onto GUI actions.
//!
//! Pure dispatch: [`resolve_key`] takes a minimal event shape ([`KeyLike`]) plus
//! a small context ([`KeyState`]) and returns the [`KeyAction`] to perform (or
//! [`KeyAction::None`]). The Leptos `keydown` handler in `app.rs` builds the
//! `KeyLike` from a real `KeyboardEvent`, calls this, then performs the action
//! against the stores + page state. Keeping the decision pure makes it
//! unit-testable with no DOM.

/// Volume step sizes (percent). Shift = coarse, matching the TUI.
pub const VOLUME_STEP: i32 = 1;
pub const VOLUME_STEP_BIG: i32 = 5;
/// Seek step (seconds), matching the player bar + TUI ±10s.
pub const SEEK_STEP: f64 = 10.0;

/// The content panels (mirrors the TUI's views). Lives here (the pure keyboard
/// module) so `app.rs` can share the type for its tab state + routing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Search,
    Queue,
    History,
    Library,
}

/// Where the keydown event originated, so we don't hijack typing or native
/// button/ARIA-tab keys on interactive elements.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// A text-entry element (input/textarea/select/contenteditable).
    Editable,
    /// A non-text interactive element (button/link/tab/menuitem/option/combobox).
    Interactive,
    /// Anything else (the document body, a div, etc.).
    Other,
}

/// Minimal subset of a `KeyboardEvent` the dispatcher relies on.
#[derive(Debug, Clone)]
pub struct KeyLike {
    pub key: String,
    pub shift: bool,
    pub ctrl: bool,
    pub meta: bool,
    pub alt: bool,
    pub target: Target,
}

/// Overlay/navigation state the dispatcher needs to make Escape decisions.
#[derive(Debug, Clone, Copy)]
pub struct KeyState {
    /// The help overlay is currently open.
    pub help_open: bool,
    /// A Library playlist-detail view is open (Esc closes it).
    pub detail_open: bool,
    /// Video mode is active — the embedded YouTube player owns playback, so the
    /// audio transport keys (Space / n / p / seek / volume) are suppressed to
    /// avoid resuming the rodio engine (double audio). Help/search/Esc still work.
    pub video_active: bool,
    /// There is a previous tab to return to (Esc "go back" is meaningful).
    pub can_go_back: bool,
    /// A sidebar dropdown (Settings / Account) is open (Esc closes it first).
    pub menu_open: bool,
}

/// The action the page should perform in response to a key. Intentionally a
/// small set focused on song management + navigation — not a full TUI-parity
/// keymap (that proved awkward against text inputs / native focus in a GUI).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum KeyAction {
    /// No shortcut matched (caller must NOT `preventDefault`).
    None,
    PlayOrPause,
    Next,
    Previous,
    Seek(f64),
    Volume(i32),
    FocusSearch,
    ToggleHelp,
    CloseHelp,
    /// Close the Library playlist-detail view (Esc while it is open).
    ClosePlaylistDetail,
    /// Close whichever sidebar dropdown is open (Esc while one is open).
    CloseMenu,
    GoBack,
}

impl KeyAction {
    /// Whether this action consumed the key (caller should `preventDefault`).
    #[must_use]
    pub fn handled(self) -> bool {
        self != KeyAction::None
    }
}

/// Decide what to do for a key press. See module docs.
#[must_use]
pub fn resolve_key(e: &KeyLike, state: KeyState) -> KeyAction {
    // Escape works everywhere. Inside a text field, let the browser keep its
    // native Escape (clear/blur). Otherwise: close an open dropdown, then help,
    // then the playlist detail, then fall back to "go back" between tabs.
    if e.key == "Escape" {
        if e.target == Target::Editable {
            return KeyAction::None;
        }
        if state.menu_open {
            return KeyAction::CloseMenu;
        }
        if state.help_open {
            return KeyAction::CloseHelp;
        }
        if state.detail_open {
            return KeyAction::ClosePlaylistDetail;
        }
        if state.can_go_back {
            return KeyAction::GoBack;
        }
        return KeyAction::None;
    }

    // Never claim OS/browser modifier combinations.
    if e.ctrl || e.meta || e.alt {
        return KeyAction::None;
    }

    // Space + Arrows have native button/ARIA-tab semantics on interactive
    // elements — don't hijack them there. Character keys (n/p, /, ?) only
    // conflict with typing, so they use the narrower editable guard.
    let needs_interactive_guard = e.key == " " || e.key.starts_with("Arrow");
    if needs_interactive_guard {
        if e.target == Target::Editable || e.target == Target::Interactive {
            return KeyAction::None;
        }
    } else if e.target == Target::Editable {
        return KeyAction::None;
    }

    // While video mode is active the embedded player owns playback; don't let
    // the audio-transport keys reach the rodio engine (would double the audio).
    // Search / help / Escape remain available.
    if state.video_active
        && matches!(
            e.key.as_str(),
            " " | "n" | "p" | "ArrowRight" | "ArrowLeft" | "ArrowUp" | "ArrowDown"
        )
    {
        return KeyAction::None;
    }

    match e.key.as_str() {
        " " => KeyAction::PlayOrPause,
        "n" => KeyAction::Next,
        "p" => KeyAction::Previous,
        "ArrowRight" => KeyAction::Seek(SEEK_STEP),
        "ArrowLeft" => KeyAction::Seek(-SEEK_STEP),
        "ArrowUp" => KeyAction::Volume(if e.shift { VOLUME_STEP_BIG } else { VOLUME_STEP }),
        "ArrowDown" => KeyAction::Volume(if e.shift { -VOLUME_STEP_BIG } else { -VOLUME_STEP }),
        "/" => KeyAction::FocusSearch,
        "?" => KeyAction::ToggleHelp,
        _ => KeyAction::None,
    }
}

/// The keybindings, for rendering the help overlay.
pub const SHORTCUTS: &[(&str, &str)] = &[
    ("Space", "Play / pause"),
    ("n / p", "Next / previous track"),
    ("← / →", "Seek ±10s"),
    ("↑ / ↓", "Volume ±1% (Shift: ±5%)"),
    ("/", "Search"),
    ("?", "Toggle this help"),
    ("Esc", "Close overlay / back to previous view"),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn key(k: &str, target: Target) -> KeyLike {
        KeyLike {
            key: k.to_string(),
            shift: false,
            ctrl: false,
            meta: false,
            alt: false,
            target,
        }
    }

    const NEUTRAL: KeyState = KeyState {
        help_open: false,
        detail_open: false,
        video_active: false,
        can_go_back: true,
        menu_open: false,
    };

    #[test]
    fn space_toggles_play_off_interactive() {
        assert_eq!(resolve_key(&key(" ", Target::Other), NEUTRAL), KeyAction::PlayOrPause);
    }

    #[test]
    fn space_ignored_on_buttons() {
        assert_eq!(resolve_key(&key(" ", Target::Interactive), NEUTRAL), KeyAction::None);
    }

    #[test]
    fn nav_keys() {
        assert_eq!(resolve_key(&key("n", Target::Other), NEUTRAL), KeyAction::Next);
        assert_eq!(resolve_key(&key("p", Target::Other), NEUTRAL), KeyAction::Previous);
    }

    #[test]
    fn nav_keys_ignored_while_typing() {
        assert_eq!(resolve_key(&key("n", Target::Editable), NEUTRAL), KeyAction::None);
    }

    #[test]
    fn seek_arrows() {
        assert_eq!(resolve_key(&key("ArrowRight", Target::Other), NEUTRAL), KeyAction::Seek(10.0));
        assert_eq!(resolve_key(&key("ArrowLeft", Target::Other), NEUTRAL), KeyAction::Seek(-10.0));
    }

    #[test]
    fn volume_arrows_with_shift() {
        let mut up = key("ArrowUp", Target::Other);
        assert_eq!(resolve_key(&up, NEUTRAL), KeyAction::Volume(1));
        up.shift = true;
        assert_eq!(resolve_key(&up, NEUTRAL), KeyAction::Volume(5));
        let mut down = key("ArrowDown", Target::Other);
        down.shift = true;
        assert_eq!(resolve_key(&down, NEUTRAL), KeyAction::Volume(-5));
    }

    #[test]
    fn slash_focuses_search_even_off_editable() {
        assert_eq!(resolve_key(&key("/", Target::Other), NEUTRAL), KeyAction::FocusSearch);
    }

    #[test]
    fn question_toggles_help() {
        assert_eq!(resolve_key(&key("?", Target::Other), NEUTRAL), KeyAction::ToggleHelp);
    }

    #[test]
    fn modifiers_are_ignored() {
        let mut k = key("n", Target::Other);
        k.ctrl = true;
        assert_eq!(resolve_key(&k, NEUTRAL), KeyAction::None);
    }

    #[test]
    fn escape_closes_help_first() {
        let state = KeyState { help_open: true, ..NEUTRAL };
        assert_eq!(resolve_key(&key("Escape", Target::Other), state), KeyAction::CloseHelp);
    }

    #[test]
    fn escape_goes_back_when_no_help() {
        assert_eq!(resolve_key(&key("Escape", Target::Other), NEUTRAL), KeyAction::GoBack);
    }

    #[test]
    fn escape_noop_when_nothing_to_do() {
        let state = KeyState { can_go_back: false, ..NEUTRAL };
        assert_eq!(resolve_key(&key("Escape", Target::Other), state), KeyAction::None);
    }

    #[test]
    fn escape_passthrough_in_text_field() {
        assert_eq!(resolve_key(&key("Escape", Target::Editable), NEUTRAL), KeyAction::None);
    }

    #[test]
    fn unmapped_key_is_none() {
        assert_eq!(resolve_key(&key("x", Target::Other), NEUTRAL), KeyAction::None);
    }

    #[test]
    fn escape_closes_menu_before_anything() {
        let state = KeyState { menu_open: true, help_open: true, ..NEUTRAL };
        assert_eq!(resolve_key(&key("Escape", Target::Other), state), KeyAction::CloseMenu);
        // Even with focus on the trigger button.
        assert_eq!(resolve_key(&key("Escape", Target::Interactive), state), KeyAction::CloseMenu);
    }

    #[test]
    fn escape_closes_detail_before_goback() {
        let state = KeyState { detail_open: true, ..NEUTRAL };
        assert_eq!(
            resolve_key(&key("Escape", Target::Other), state),
            KeyAction::ClosePlaylistDetail
        );
    }

    #[test]
    fn video_active_suppresses_transport_keys() {
        let state = KeyState { video_active: true, ..NEUTRAL };
        // Transport keys are swallowed so the iframe owns playback.
        for k in [" ", "n", "p", "ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown"] {
            assert_eq!(resolve_key(&key(k, Target::Other), state), KeyAction::None, "key {k}");
        }
        // Search + help still work in video mode.
        assert_eq!(resolve_key(&key("/", Target::Other), state), KeyAction::FocusSearch);
        assert_eq!(resolve_key(&key("?", Target::Other), state), KeyAction::ToggleHelp);
    }
}
