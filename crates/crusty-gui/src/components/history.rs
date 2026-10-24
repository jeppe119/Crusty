//! History panel: recently-played tracks, replay on click.

use leptos::prelude::*;
use lucide_leptos::{Clock, LayoutGrid, List, Music, Play, Trash2};

use super::confirm;
use crate::format::{track_subtitle, yt_thumbnail};
use crate::stores::use_stores;

#[derive(Clone, Copy, PartialEq, Eq)]
enum ViewMode {
    List,
    Grid,
}

#[component]
pub fn History() -> impl IntoView {
    let queue = use_stores().queue;
    let view_mode = RwSignal::new(ViewMode::List);

    // Load history when this panel mounts.
    Effect::new(move |_| {
        queue.refresh_history();
    });

    view! {
        <section class="panel">
            {move || {
                queue.error.get().map(|e| view! { <div class="alert alert--error">{e}</div> })
            }}

            <Show when=move || queue.history.with(Vec::is_empty)>
                <div class="empty">
                    <Clock attr:width="34" attr:height="34" />
                    <p>"No history yet."</p>
                </div>
            </Show>

            <Show when=move || !queue.history.with(Vec::is_empty)>
                <div class="row-actions">
                    <span class="muted text-sm">
                        "Recently played · " {move || queue.history.with(Vec::len)}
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
                        <button
                            class="btn btn--sm btn--ghost"
                            on:click=move |_| {
                                if confirm("Clear your listening history?") {
                                    queue.clear_history();
                                }
                            }
                        >
                            <Trash2 attr:width="16" attr:height="16" />
                            "Clear"
                        </button>
                    </div>
                </div>
            </Show>

            // Rows are keyed by (video id, position): history may legitimately
            // contain the same track more than once, so the id alone isn't unique.
            // Grid view (grid mode only).
            <div
                class="grid"
                class:list--hidden=move || {
                    view_mode.get() != ViewMode::Grid || queue.history.with(Vec::is_empty)
                }
            >
                <For
                    each=move || { queue.history.get().into_iter().enumerate().collect::<Vec<_>>() }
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
                                            aria-label="Play track"
                                            on:click=move |_| queue.play_from_history(i)
                                        >
                                            <Play attr:width="18" attr:height="18" />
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
                    view_mode.get() != ViewMode::List || queue.history.with(Vec::is_empty)
                }
            >
                <For
                    each=move || { queue.history.get().into_iter().enumerate().collect::<Vec<_>>() }
                    key=move |(i, t)| format!("{}-{i}", t.video_id)
                    children=move |(i, t)| {
                        let title = t.title.clone();
                        let sub = track_subtitle(&t.uploader, t.duration);
                        let thumb = yt_thumbnail(&t.video_id);
                        view! {
                            <li class="row">
                                <button
                                    class="row__click"
                                    aria-label="Play track"
                                    on:click=move |_| queue.play_from_history(i)
                                >
                                    {match thumb {
                                        Some(src) => {
                                            view! { <img class="thumb-sm" src=src alt="" /> }.into_any()
                                        }
                                        None => {
                                            view! {
                                                <div class="thumb-sm thumb-sm--ph">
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
                                    aria-label="Remove from history"
                                    on:click=move |_| queue.remove_from_history(i)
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
