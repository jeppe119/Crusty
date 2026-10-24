//! Root component: sidebar nav + content panels + bottom player bar, wired to
//! the Tauri backend (engine bridge, matugen theme, global keyboard shortcuts).

use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::{provide_meta_context, Title};
use lucide_leptos::{Clock, Disc3, ListMusic, Search as SearchIcon};
use wasm_bindgen::JsCast;

use crate::components::{
    AccountPicker, Feed, HeaderSearch, History, PlayerBar, QueuePanel, Search, Settings, VideoStage,
};
use crate::keyboard::{resolve_key, KeyAction, KeyLike, KeyState, Tab, Target, SHORTCUTS};
use crate::stores::provide_stores;
use crate::theme::init_theme;

#[component]
pub fn App() -> impl IntoView {
    provide_meta_context();
    let stores = provide_stores();

    let tab = RwSignal::new(Tab::Search);
    // The tab active before the most recent switch, for Esc "go back".
    let previous_tab = RwSignal::new(Tab::Search);
    let help_open = RwSignal::new(false);

    // A `Copy` callback so it can be shared by the sidebar, keyboard handler,
    // and focus-search path without cloning a plain closure.
    let select_tab = Callback::new(move |id: Tab| {
        if tab.get_untracked() == id {
            return;
        }
        previous_tab.set(tab.get_untracked());
        tab.set(id);
    });

    // --- Mount-time wiring: engine bridge + matugen theme. ---
    Effect::new(move |_| {
        stores.player.init();
        // The theme watch handle is leaked for the app lifetime (the app root
        // never unmounts in a CSR Tauri window). spawn_local drives the async
        // read+watch setup.
        spawn_local(async move {
            let handle = init_theme().await;
            std::mem::forget(handle);
        });
    });
    // Tear down engine listeners on teardown (HMR / unmount).
    on_cleanup(move || stores.player.dispose());

    // --- Global keyboard shortcuts. ---
    let on_keydown = move |ev: leptos::ev::KeyboardEvent| {
        let like = KeyLike {
            key: ev.key(),
            shift: ev.shift_key(),
            ctrl: ev.ctrl_key(),
            meta: ev.meta_key(),
            alt: ev.alt_key(),
            target: classify_target(&ev),
        };
        let state = KeyState {
            help_open: help_open.get_untracked(),
            detail_open: stores.feed.open.with_untracked(Option::is_some),
            video_active: stores.player.video_mode.get_untracked(),
            can_go_back: previous_tab.get_untracked() != tab.get_untracked(),
            menu_open: stores.auth.menu_open.get_untracked()
                || stores.settings.menu_open.get_untracked(),
        };
        let action = resolve_key(&like, state);
        if action.handled() {
            ev.prevent_default();
        }
        match action {
            KeyAction::None => {}
            KeyAction::PlayOrPause => stores.queue.play_or_pause(),
            KeyAction::Next => stores.queue.play_next(),
            KeyAction::Previous => stores.queue.play_previous(),
            KeyAction::Seek(secs) => stores.player.seek_relative(secs),
            KeyAction::Volume(delta) => {
                let cur = stores.player.snapshot.with_untracked(|s| s.volume) as i32;
                let next = (cur + delta).clamp(0, 100) as u32;
                // Discrete keyboard step: a single commit, so update the engine
                // and persist (no per-tick churn like a slider drag).
                stores.player.set_volume(next);
                stores.player.persist_volume(next);
            }
            KeyAction::FocusSearch => {
                select_tab.run(Tab::Search);
                // Focus after the panel renders.
                request_animation_frame(move || focus_element("search-input"));
            }
            KeyAction::ToggleHelp => help_open.update(|o| *o = !*o),
            KeyAction::CloseHelp => help_open.set(false),
            KeyAction::ClosePlaylistDetail => stores.feed.close_playlist(),
            KeyAction::CloseMenu => {
                stores.auth.menu_open.set(false);
                stores.settings.menu_open.set(false);
            }
            KeyAction::GoBack => {
                // One step back, then nothing to go back to (no ping-pong).
                let back = previous_tab.get_untracked();
                tab.set(back);
                previous_tab.set(back);
            }
        }
    };

    window_event_listener(leptos::ev::keydown, on_keydown);

    // Re-pull authoritative state whenever the window regains focus. WebKitGTK
    // can throttle or suspend the webview while it is unfocused/hidden (tray),
    // so pushed snapshots may be stale or lost by the time the user looks again.
    window_event_listener(leptos::ev::focus, move |_| {
        stores.player.resync();
        stores.queue.refresh();
    });

    view! {
        <Title text="Crusty" />
        <div class="app">
            <Sidebar tab=tab.read_only() select_tab=select_tab />

            <main class="content">
                <div class="content__header">
                    <div class="content__header-titles">
                        <p class="content__eyebrow">{move || section_eyebrow(tab.get())}</p>
                        <h1 class="content__title">{move || tab_title(tab.get())}</h1>
                    </div>
                    // The inline search/URL bar sits on the title row (per tab),
                    // not as a full-width strip below the header.
                    <HeaderSearch tab=tab.into() />
                    <div class="content__header-actions">
                        <button
                            class="btn btn--icon-sm btn--ghost"
                            aria-label="Keyboard shortcuts"
                            on:click=move |_| help_open.set(true)
                        >
                            "?"
                        </button>
                    </div>
                </div>

                {move || {
                    stores
                        .player
                        .last_error
                        .get()
                        .map(|e| {
                            view! {
                                <div class="alert alert--error flex items-center justify-between">
                                    <span class="flex-1">{e}</span>
                                    <button
                                        class="btn btn--icon-sm btn--ghost"
                                        aria-label="Dismiss error"
                                        on:click=move |_| stores.player.clear_error()
                                    >
                                        "×"
                                    </button>
                                </div>
                            }
                        })
                }}

                // Embedded video for the current track (when video mode is on).
                <VideoStage />

                {move || match tab.get() {
                    Tab::Search => view! { <Search /> }.into_any(),
                    Tab::Queue => view! { <QueuePanel /> }.into_any(),
                    Tab::History => view! { <History /> }.into_any(),
                    Tab::Library => view! { <Feed /> }.into_any(),
                }}
            </main>

            <PlayerBar />
        </div>

        <HelpDialog open=help_open />
    }
}

#[component]
fn Sidebar(tab: ReadSignal<Tab>, select_tab: Callback<Tab>) -> impl IntoView {
    let nav_class = move |id: Tab| {
        if tab.get() == id {
            "nav-item nav-item--active"
        } else {
            "nav-item"
        }
    };

    view! {
        <aside class="sidebar">
            <div class="sidebar__group-label">"Library"</div>
            <button class=move || nav_class(Tab::Queue) on:click=move |_| select_tab.run(Tab::Queue)>
                <ListMusic attr:width="18" attr:height="18" />
                "Queue"
            </button>
            <button class=move || nav_class(Tab::History) on:click=move |_| select_tab.run(Tab::History)>
                <Clock attr:width="18" attr:height="18" />
                "History"
            </button>
            <button class=move || nav_class(Tab::Library) on:click=move |_| select_tab.run(Tab::Library)>
                <Disc3 attr:width="18" attr:height="18" />
                "Your Library"
            </button>

            <div class="sidebar__group-label">"Discover"</div>
            <button class=move || nav_class(Tab::Search) on:click=move |_| select_tab.run(Tab::Search)>
                <SearchIcon attr:width="18" attr:height="18" />
                "Search"
            </button>

            <div class="sidebar__spacer"></div>

            // Settings + account pinned to the bottom of the sidebar.
            <div class="sidebar__account">
                <Settings />
                <AccountPicker />
            </div>
        </aside>
    }
}

#[component]
fn HelpDialog(open: RwSignal<bool>) -> impl IntoView {
    // Drive a native <dialog> from `open` for a browser focus-trap + Esc.
    let dialog_ref = NodeRef::<leptos::html::Dialog>::new();
    Effect::new(move |_| {
        let is_open = open.get();
        if let Some(dialog) = dialog_ref.get() {
            let el: &web_sys::HtmlDialogElement = &dialog;
            if is_open && !el.open() {
                let _ = el.show_modal();
            } else if !is_open && el.open() {
                el.close();
            }
        }
    });

    view! {
        <dialog
            class="modal"
            node_ref=dialog_ref
            aria-labelledby="shortcuts-heading"
            on:close=move |_| open.set(false)
        >
            <h3 id="shortcuts-heading" style="margin-top:0">
                "Keyboard shortcuts"
            </h3>
            <div>
                {SHORTCUTS
                    .iter()
                    .map(|(keys, action)| {
                        view! {
                            <div class="shortcut-row">
                                <kbd class="kbd">{*keys}</kbd>
                                <span class="muted">{*action}</span>
                            </div>
                        }
                    })
                    .collect_view()}
            </div>
            <div style="margin-top:1rem;text-align:right">
                <button class="btn btn--sm" on:click=move |_| open.set(false)>
                    "Close"
                </button>
            </div>
        </dialog>
    }
}

// --- DOM helpers ---

/// Classify the keydown target so the dispatcher can avoid hijacking typing or
/// native button/ARIA semantics.
fn classify_target(ev: &leptos::ev::KeyboardEvent) -> Target {
    let Some(el) = ev
        .target()
        .and_then(|t| t.dyn_into::<web_sys::HtmlElement>().ok())
    else {
        return Target::Other;
    };
    let tag = el.tag_name();
    if matches!(tag.as_str(), "INPUT" | "TEXTAREA" | "SELECT") || el.is_content_editable() {
        return Target::Editable;
    }
    if matches!(tag.as_str(), "BUTTON" | "A") {
        return Target::Interactive;
    }
    if let Some(role) = el.get_attribute("role") {
        if matches!(
            role.as_str(),
            "button" | "link" | "tab" | "menuitem" | "option" | "combobox"
        ) {
            return Target::Interactive;
        }
    }
    Target::Other
}

/// Focus an element by id (best-effort).
fn focus_element(id: &str) {
    if let Some(el) = leptos::prelude::document()
        .get_element_by_id(id)
        .and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok())
    {
        let _ = el.focus();
    }
}

/// Section eyebrow text shown above the title (decorative, mirrors the mockup).
fn section_eyebrow(tab: Tab) -> &'static str {
    match tab {
        Tab::Queue | Tab::History | Tab::Library => "Library",
        Tab::Search => "Discover",
    }
}

fn tab_title(tab: Tab) -> &'static str {
    match tab {
        Tab::Search => "Search",
        Tab::Queue => "Queue",
        Tab::History => "History",
        Tab::Library => "Your Library",
    }
}
