//! The inline action bar that lives in the page header, on the same row as the
//! page title and the `?` button. Its contents depend on the active tab:
//! - Search → query input + Search button + music-only toggle
//! - Queue  → playlist-URL input + Add button
//! - History / Library → empty flex spacer (keeps the `?` pinned far-right)
//!
//! Rendering the field here (rather than as the first row of each panel) keeps
//! it compact and on the title row instead of consuming a full-width strip.

use leptos::prelude::*;
use lucide_leptos::{Plus, Search as SearchIcon};

use crate::keyboard::Tab;
use crate::stores::use_stores;

#[component]
pub fn HeaderSearch(tab: Signal<Tab>) -> impl IntoView {
    view! {
        {move || match tab.get() {
            Tab::Search => view! { <SearchField /> }.into_any(),
            Tab::Queue => view! { <QueueUrlField /> }.into_any(),
            // No field on these tabs, but keep an empty flex spacer so the `?`
            // button stays pinned far-right (matching Search/Queue).
            Tab::History | Tab::Library => view! { <div class="header-bar"></div> }.into_any(),
        }}
    }
}

/// Search query input + Search button + the music-only toggle, inline.
#[component]
fn SearchField() -> impl IntoView {
    let queue = use_stores().queue;

    let on_submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        queue.search();
    };

    view! {
        <form class="header-bar" on:submit=on_submit>
            // Input with a clickable search icon inside it (right side). Enter
            // submits too, so the icon is just an optional affordance.
            <div class="search-input">
                <input
                    id="search-input"
                    class="input search-input__field"
                    type="search"
                    placeholder="Search YouTube…"
                    aria-label="Search query"
                    prop:value=move || queue.query.get()
                    on:input=move |ev| queue.query.set(event_target_value(&ev))
                />
                <button
                    class="search-input__icon"
                    type="submit"
                    aria-label="Search"
                    prop:disabled=move || queue.searching.get()
                >
                    {move || {
                        if queue.searching.get() {
                            view! { <span class="spinner"></span> }.into_any()
                        } else {
                            view! { <SearchIcon attr:width="16" attr:height="16" /> }.into_any()
                        }
                    }}
                </button>
            </div>
            <label class="toggle-row toggle-row--inline">
                <input
                    type="checkbox"
                    class="toggle"
                    prop:checked=move || queue.music_only.get()
                    on:change=move |ev| queue.set_music_only(event_target_checked(&ev))
                />
                <span>"Music only (skip long videos)"</span>
            </label>
        </form>
    }
}

/// Playlist-URL input + Add button, inline.
#[component]
fn QueueUrlField() -> impl IntoView {
    let queue = use_stores().queue;
    let playlist_url = RwSignal::new(String::new());

    let on_submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let url = playlist_url.get();
        if url.trim().is_empty() {
            return;
        }
        queue.load_playlist_url(url);
        playlist_url.set(String::new());
    };

    view! {
        <form class="header-bar" on:submit=on_submit>
            // Input with a clickable plus icon inside it (right side); Enter adds.
            <div class="search-input">
                <input
                    class="input search-input__field"
                    type="url"
                    placeholder="Add a YouTube/YT Music playlist URL…"
                    aria-label="Playlist URL"
                    prop:value=move || playlist_url.get()
                    on:input=move |ev| playlist_url.set(event_target_value(&ev))
                />
                <button class="search-input__icon" type="submit" aria-label="Add playlist">
                    <Plus attr:width="16" attr:height="16" />
                </button>
            </div>
        </form>
    }
}
