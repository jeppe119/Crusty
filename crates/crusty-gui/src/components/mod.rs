//! UI components for the Crusty frontend.

mod account_picker;
mod feed;
mod header_search;
mod history;
mod marquee;
mod player_bar;
mod queue_panel;
mod search;
mod settings;
mod video_stage;

pub use account_picker::AccountPicker;
pub use feed::Feed;
pub use header_search::HeaderSearch;
pub use history::History;
pub use marquee::Marquee;
pub use player_bar::PlayerBar;
pub use queue_panel::QueuePanel;
pub use search::Search;
pub use settings::Settings;
pub use video_stage::VideoStage;

use leptos::prelude::*;

/// Native confirm dialog. `false` if the webview refuses (never, in Tauri).
pub(crate) fn confirm(message: &str) -> bool {
    window().confirm_with_message(message).unwrap_or(false)
}

/// When `open` flips true→false (Esc, outside click, selection), return focus
/// to the dropdown's trigger so keyboard users aren't dropped on `<body>`.
pub(crate) fn restore_focus_on_close(open: RwSignal<bool>, trigger: NodeRef<leptos::html::Button>) {
    Effect::new(move |was_open: Option<bool>| {
        let is_open = open.get();
        if was_open == Some(true) && !is_open {
            if let Some(button) = trigger.get_untracked() {
                let _ = button.focus();
            }
        }
        is_open
    });
}
