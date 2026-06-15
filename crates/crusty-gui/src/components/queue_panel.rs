//! Queue panel: playlist-URL loader, current-track banner, up-next list.

use leptos::prelude::*;
use lucide_leptos::{LayoutGrid, List, ListMusic, Music, Pause, Play, SkipBack, SkipForward, Trash2};

use super::Marquee;
use crate::format::{track_subtitle, yt_thumbnail};
use crate::stores::use_stores;

#[derive(Clone, Copy, PartialEq, Eq)]
enum ViewMode {
    List,
    Grid,
}

#[component]
pub fn QueuePanel() -> impl IntoView {
    let queue = use_stores().queue;
    let player = use_stores().player;

    // Keep the queue view in sync when this panel mounts.
    Effect::new(move |_| {
        queue.refresh();
    });

    // Eyebrow reflects real playback state, not just "this is the current track".
    let current_eyebrow = move || {
        if player.is_playing() {
            "Now playing"
        } else if player.is_paused() {
            "Paused"
        } else {
            "Up next"
        }
    };

    // Now-playing title/artist as reactive strings for the hero marquee.
    let hero_title = Signal::derive(move || {
        queue
            .current
            .with(|c| c.as_ref().map(|t| t.title.clone()).unwrap_or_default())
    });
    let hero_artist = Signal::derive(move || {
        queue.current.with(|c| {
            c.as_ref()
                .map(|t| track_subtitle(&t.uploader, t.duration))
                .unwrap_or_default()
        })
    });

    let view_mode = RwSignal::new(ViewMode::List);
    let playlist_url = RwSignal::new(String::new());

    let on_load_playlist = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let url = playlist_url.get();
        if url.trim().is_empty() {
            return;
        }
        queue.load_playlist_url(url);
        playlist_url.set(String::new());
    };

    view! {
        <section class="panel">
            <form class="field field--compact" on:submit=on_load_playlist>
                <input
                    class="input"
                    type="url"
                    placeholder="Add a YouTube/YT Music playlist URL…"
                    aria-label="Playlist URL"
                    prop:value=move || playlist_url.get()
                    on:input=move |ev| playlist_url.set(event_target_value(&ev))
                />
                <button class="btn btn--primary btn--sm" type="submit">
                    "Add"
                </button>
            </form>

            // Expanded "now playing" hero with inline transport.
            {move || {
                queue
                    .current
                    .get()
                    .map(|c| {
                        let thumb = yt_thumbnail(&c.video_id);
                        view! {
                            <div class="now-hero">
                                {match thumb {
                                    Some(src) => {
                                        view! { <img class="now-hero__art" src=src alt="" /> }
                                            .into_any()
                                    }
                                    None => {
                                        view! {
                                            <div class="now-hero__art now-hero__art--ph">
                                                <Music attr:width="32" attr:height="32" />
                                            </div>
                                        }
                                            .into_any()
                                    }
                                }}
                                <div class="now-hero__main">
                                    <p class="now-hero__eyebrow">{current_eyebrow}</p>
                                    <Marquee text=hero_title class="now-hero__title" />
                                    <Marquee text=hero_artist class="now-hero__sub" />
                                </div>
                                <div class="now-hero__transport">
                                    <button
                                        class="btn btn--icon-sm btn--ghost"
                                        aria-label="Previous track"
                                        on:click=move |_| queue.play_previous()
                                    >
                                        <SkipBack attr:width="18" attr:height="18" />
                                    </button>
                                    <button
                                        class="btn btn--icon btn--primary"
                                        aria-label=move || {
                                            if player.is_playing() { "Pause" } else { "Play" }
                                        }
                                        on:click=move |_| queue.play_or_pause()
                                    >
                                        {move || {
                                            if player.is_playing() {
                                                view! { <Pause attr:width="20" attr:height="20" /> }
                                                    .into_any()
                                            } else {
                                                view! { <Play attr:width="20" attr:height="20" /> }
                                                    .into_any()
                                            }
                                        }}
                                    </button>
                                    <button
                                        class="btn btn--icon-sm btn--ghost"
                                        aria-label="Next track"
                                        on:click=move |_| queue.play_next()
                                    >
                                        <SkipForward attr:width="18" attr:height="18" />
                                    </button>
                                </div>
                            </div>
                        }
                    })
            }}

            {move || {
                queue.error.get().map(|e| view! { <div class="alert alert--error">{e}</div> })
            }}
            {move || {
                queue.notice.get().map(|n| view! { <div class="alert alert--info">{n}</div> })
            }}

            // Empty placeholder (reactive, cheap). Hidden once tracks exist.
            <Show when=move || queue.tracks.with(Vec::is_empty)>
                <div class="empty">
                    <ListMusic attr:width="34" attr:height="34" />
                    <p>"Your queue is empty."</p>
                </div>
            </Show>

            // Header (reactive count) + the keyed list. The `<For>` lives OUTSIDE
            // any block that reads `tracks`, so its keyed diff actually applies
            // (no parent re-render wiping the subtree on every change).
            <Show when=move || !queue.tracks.with(Vec::is_empty)>
                <div class="row-actions">
                    <span class="muted text-sm">
                        "Up next · " {move || queue.tracks.with(Vec::len)}
                    </span>
                    <div class="flex items-center gap-1">
                        <div class="viewtoggle" role="group" aria-label="View mode">
                            <button
                                aria-label="List view"
                                aria-pressed=move || { (view_mode.get() == ViewMode::List).to_string() }
                                on:click=move |_| view_mode.set(ViewMode::List)
                            >
                                <List attr:width="16" attr:height="16" />
                            </button>
                            <button
                                aria-label="Grid view"
                                aria-pressed=move || { (view_mode.get() == ViewMode::Grid).to_string() }
                                on:click=move |_| view_mode.set(ViewMode::Grid)
                            >
                                <LayoutGrid attr:width="16" attr:height="16" />
                            </button>
                        </div>
                        <button class="btn btn--sm btn--ghost" on:click=move |_| queue.clear()>
                            <Trash2 attr:width="16" attr:height="16" />
                            "Clear"
                        </button>
                    </div>
                </div>
            </Show>

            // Grid view (shown only in grid mode).
            <div
                class="grid"
                class:list--hidden=move || {
                    view_mode.get() != ViewMode::Grid || queue.tracks.with(Vec::is_empty)
                }
            >
                <For
                    each=move || { queue.tracks.get().into_iter().enumerate().collect::<Vec<_>>() }
                    key=move |(i, t)| format!("g-{}-{i}", t.video_id)
                    children=move |(i, t)| {
                        let title = t.title.clone();
                        let title_attr = t.title.clone();
                        let sub = track_subtitle(&t.uploader, t.duration);
                        let thumb = yt_thumbnail(&t.video_id);
                        view! {
                            <div class="grid-card">
                                <div class="grid-card__art">
                                    {match thumb {
                                        Some(src) => view! { <img src=src alt="" /> }.into_any(),
                                        None => {
                                            view! {
                                                <div class="grid-card__placeholder">
                                                    <Music attr:width="32" attr:height="32" />
                                                </div>
                                            }
                                                .into_any()
                                        }
                                    }}
                                    <div class="grid-card__actions">
                                        <button
                                            class="btn btn--icon btn--primary"
                                            aria-label="Play"
                                            on:click=move |_| queue.play_at(i)
                                        >
                                            <Play attr:width="18" attr:height="18" />
                                        </button>
                                        <button
                                            class="btn btn--icon btn--ghost"
                                            aria-label="Remove from queue"
                                            on:click=move |_| queue.remove_at(i)
                                        >
                                            <Trash2 attr:width="18" attr:height="18" />
                                        </button>
                                    </div>
                                </div>
                                <p class="grid-card__title" title=title_attr>
                                    {title}
                                </p>
                                <p class="grid-card__sub">{sub}</p>
                            </div>
                        }
                    }
                />
            </div>

            <ul
                class="list"
                class:list--hidden=move || {
                    view_mode.get() != ViewMode::List || queue.tracks.with(Vec::is_empty)
                }
            >
                <For
                    each=move || { queue.tracks.get().into_iter().enumerate().collect::<Vec<_>>() }
                    key=move |(i, t)| format!("{}-{i}", t.video_id)
                    children=move |(i, t)| {
                        let title = t.title.clone();
                        let sub = track_subtitle(&t.uploader, t.duration);
                        let thumb = yt_thumbnail(&t.video_id);
                        view! {
                            <li class="row">
                                <button class="row__click" on:click=move |_| queue.play_at(i)>
                                    <span class="row__index">{i + 1}</span>
                                    {match thumb {
                                        Some(src) => {
                                            view! { <img class="thumb-sm" src=src alt="" /> }.into_any()
                                        }
                                        None => {
                                            view! {
                                                <div class="thumb-sm" style="display:flex;align-items:center;justify-content:center">
                                                    <Music attr:width="16" attr:height="16" />
                                                </div>
                                            }
                                                .into_any()
                                        }
                                    }}
                                    <div class="row__main">
                                        <p class="row__title">{title}</p>
                                        <p class="row__sub">{sub}</p>
                                    </div>
                                </button>
                                <button
                                    class="btn btn--icon-sm btn--ghost"
                                    aria-label="Remove from queue"
                                    on:click=move |_| queue.remove_at(i)
                                >
                                    <Trash2 attr:width="16" attr:height="16" />
                                </button>
                            </li>
                        }
                    }
                />
            </ul>
        </section>
    }
}
