//! Search panel: query input, music-only toggle, results in a list or thumbnail
//! grid (toggle), each with play-now / add-to-queue actions.

use leptos::prelude::*;
use lucide_leptos::{
    Clock, LayoutGrid, List, ListMusic, ListPlus, Music, Play, Plus, Search as SearchIcon,
};

use crate::format::{format_duration, track_subtitle, yt_thumbnail};
use crate::stores::use_stores;
use crate::types::{Track, VideoInfo};

#[derive(Clone, Copy, PartialEq, Eq)]
enum ViewMode {
    Grid,
    List,
}

#[component]
pub fn Search() -> impl IntoView {
    let queue = use_stores().queue;
    let view_mode = RwSignal::new(ViewMode::Grid);

    // Sync the music-only toggle from the backend on mount.
    Effect::new(move |_| {
        queue.refresh_music_only();
    });

    let on_submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        queue.search();
    };

    view! {
        <section class="panel">
            // Compact search bar: input + button + the music-only toggle on one
            // row, left-aligned and width-constrained (not full-page).
            <form class="field field--compact" on:submit=on_submit>
                <input
                    id="search-input"
                    class="input"
                    type="search"
                    placeholder="Search YouTube…"
                    aria-label="Search query"
                    prop:value=move || queue.query.get()
                    on:input=move |ev| queue.query.set(event_target_value(&ev))
                />
                <button class="btn btn--primary" type="submit" prop:disabled=move || queue.searching.get()>
                    {move || {
                        if queue.searching.get() {
                            view! { <span class="spinner"></span> }.into_any()
                        } else {
                            view! { <SearchIcon attr:width="18" attr:height="18" /> }.into_any()
                        }
                    }}
                    "Search"
                </button>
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

            {move || {
                queue
                    .error
                    .get()
                    .map(|e| view! { <div class="alert alert--error">{e}</div> })
            }}

            {move || {
                let results = queue.results.get();
                if !results.is_empty() {
                    let count = results.len();
                    view! {
                        <div class="row-actions">
                            <span class="muted text-sm">{count} " results"</span>
                            <div class="flex items-center gap-1">
                                <div class="viewtoggle" role="group" aria-label="View mode">
                                    <button
                                        aria-label="Grid view"
                                        aria-pressed=move || (view_mode.get() == ViewMode::Grid).to_string()
                                        on:click=move |_| view_mode.set(ViewMode::Grid)
                                    >
                                        <LayoutGrid attr:width="16" attr:height="16" />
                                    </button>
                                    <button
                                        aria-label="List view"
                                        aria-pressed=move || (view_mode.get() == ViewMode::List).to_string()
                                        on:click=move |_| view_mode.set(ViewMode::List)
                                    >
                                        <List attr:width="16" attr:height="16" />
                                    </button>
                                </div>
                                <button class="btn btn--sm btn--ghost" on:click=move |_| queue.enqueue_all()>
                                    <ListPlus attr:width="16" attr:height="16" />
                                    "Add all"
                                </button>
                            </div>
                        </div>

                        {move || match view_mode.get() {
                            ViewMode::Grid => view! { <ResultsGrid /> }.into_any(),
                            ViewMode::List => view! { <ResultsList /> }.into_any(),
                        }}
                    }
                        .into_any()
                } else if queue.searching.get() {
                    view! { <p class="empty"><span class="spinner"></span></p> }.into_any()
                } else if queue.searched.get() {
                    view! { <p class="empty">"No results found. Try a different search."</p> }
                        .into_any()
                } else {
                    // Nothing searched yet → a "home" view of recommendations.
                    view! { <SearchHome /> }.into_any()
                }
            }}
        </section>
    }
}

#[component]
fn ResultsGrid() -> impl IntoView {
    let queue = use_stores().queue;
    view! {
        <div class="grid">
            <For
                each=move || queue.results.get()
                key=|r| r.id.clone()
                children=move |r| view! { <GridCard video=r /> }
            />
        </div>
    }
}

#[component]
fn GridCard(video: VideoInfo) -> impl IntoView {
    let queue = use_stores().queue;
    let v_play = video.clone();
    let v_add = video.clone();
    let title = video.title.clone();
    let title_attr = video.title.clone();
    let sub = track_subtitle(&video.uploader, video.duration);
    let dur = if video.duration > 0 {
        Some(format_duration(video.duration as f64))
    } else {
        None
    };
    let thumb = video.thumbnail.clone().or_else(|| yt_thumbnail(&video.id));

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
                {dur.map(|d| view! { <span class="grid-card__dur">{d}</span> })}
                <div class="grid-card__actions">
                    <button
                        class="btn btn--icon btn--primary"
                        aria-label="Play now"
                        on:click=move |_| queue.play_now(v_play.clone())
                    >
                        <Play attr:width="18" attr:height="18" />
                    </button>
                    <button
                        class="btn btn--icon btn--ghost"
                        aria-label="Add to queue"
                        on:click=move |_| queue.enqueue(v_add.clone())
                    >
                        <Plus attr:width="18" attr:height="18" />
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

#[component]
fn ResultsList() -> impl IntoView {
    let queue = use_stores().queue;
    view! {
        <ul class="list">
            <For
                each=move || queue.results.get()
                key=|r| r.id.clone()
                children=move |r| {
                    let r_play = r.clone();
                    let r_add = r.clone();
                    let title = r.title.clone();
                    let sub = track_subtitle(&r.uploader, r.duration);
                    let thumb = r.thumbnail.clone().or_else(|| yt_thumbnail(&r.id));
                    view! {
                        <li class="row">
                            {match thumb {
                                Some(src) => view! { <img class="thumb-sm" src=src alt="" /> }.into_any(),
                                None => {
                                    view! {
                                        <div class="thumb-sm" style="display:flex;align-items:center;justify-content:center">
                                            <Music attr:width="18" attr:height="18" />
                                        </div>
                                    }
                                        .into_any()
                                }
                            }}
                            <div class="row__main">
                                <p class="row__title">{title}</p>
                                <p class="row__sub">{sub}</p>
                            </div>
                            <button
                                class="btn btn--icon-sm btn--ghost"
                                aria-label="Play now"
                                on:click=move |_| queue.play_now(r_play.clone())
                            >
                                <Play attr:width="16" attr:height="16" />
                            </button>
                            <button
                                class="btn btn--icon-sm btn--ghost"
                                aria-label="Add to queue"
                                on:click=move |_| queue.enqueue(r_add.clone())
                            >
                                <Plus attr:width="16" attr:height="16" />
                            </button>
                        </li>
                    }
                }
            />
        </ul>
    }
}

/// "Home" view shown before any search: recommendations built from existing
/// local data (recently played + the cached library), so the tab isn't empty.
///
/// (A richer recommendation engine — a local play-count DB + a YT-style mixed
/// feed — is a planned follow-up; this surfaces what we already have today.)
#[component]
fn SearchHome() -> impl IntoView {
    let queue = use_stores().queue;
    let feed = use_stores().feed;

    // Warm the data the home view shows (both are idempotent / cheap).
    Effect::new(move |_| {
        queue.refresh_history();
        feed.init();
    });

    let has_anything = move || {
        !queue.history.with(Vec::is_empty)
            || !feed.sections.with(Vec::is_empty)
            || !feed.mixes.with(Vec::is_empty)
    };

    view! {
        {move || {
            if !has_anything() {
                view! {
                    <p class="empty">"Search for music, or play something to build your home feed."</p>
                }
                    .into_any()
            } else {
                view! {
                    <div style="overflow-y:auto;display:flex;flex-direction:column;gap:1.5rem;padding-bottom:0.5rem">
                        <RecentlyPlayed />
                        <FromLibrary />
                    </div>
                }
                    .into_any()
            }
        }}
    }
}

#[component]
fn RecentlyPlayed() -> impl IntoView {
    let queue = use_stores().queue;
    view! {
        {move || {
            if queue.history.with(Vec::is_empty) {
                ().into_any()
            } else {
                view! {
                    <div class="section">
                        <div class="section__head">
                            <h3 class="section__title">
                                <Clock attr:width="18" attr:height="18" />
                                " Recently played"
                            </h3>
                        </div>
                        <div class="carousel">
                            <For
                                each=move || {
                                    // De-dup by video_id, keep up to 12 newest.
                                    let mut seen = std::collections::HashSet::new();
                                    queue
                                        .history
                                        .get()
                                        .into_iter()
                                        .filter(|t| seen.insert(t.video_id.clone()))
                                        .take(12)
                                        .collect::<Vec<_>>()
                                }
                                key=|t| t.video_id.clone()
                                children=move |t| view! { <TrackCard track=t /> }
                            />
                        </div>
                    </div>
                }
                    .into_any()
            }
        }}
    }
}

/// A cover card for a track: art + title/sub, plays the track on click.
#[component]
fn TrackCard(track: Track) -> impl IntoView {
    let queue = use_stores().queue;
    let video = track.to_video();
    let title = track.title.clone();
    let sub = track_subtitle(&track.uploader, track.duration);
    let thumb = yt_thumbnail(&track.video_id);
    let aria = format!("Play {}", track.title);

    view! {
        <button
            class="cover-card"
            aria-label=aria
            on:click=move |_| queue.play_now(video.clone())
        >
            <div class="cover-card__art">
                {match thumb {
                    Some(src) => view! { <img src=src alt="" /> }.into_any(),
                    None => {
                        view! {
                            <div class="cover-card__placeholder">
                                <Music attr:width="40" attr:height="40" />
                            </div>
                        }
                            .into_any()
                    }
                }}
                <span class="cover-card__play">
                    <Play attr:width="20" attr:height="20" />
                </span>
            </div>
            <p class="cover-card__title">{title}</p>
            <p class="cover-card__sub">{sub}</p>
        </button>
    }
}

/// A "From your library" carousel: the first cached library section's playlists,
/// opening the library detail view on click (jumps to the Library tab is handled
/// by the feed store's open state, which the Library tab reads).
#[component]
fn FromLibrary() -> impl IntoView {
    let feed = use_stores().feed;
    view! {
        {move || {
            let sections = feed.sections.get();
            let Some(section) = sections.into_iter().find(|s| !s.items.is_empty()) else {
                return ().into_any();
            };
            let label = section.title.clone();
            let items = section.items.clone();
            view! {
                <div class="section">
                    <div class="section__head">
                        <h3 class="section__title">
                            <ListMusic attr:width="18" attr:height="18" />
                            " " {label}
                        </h3>
                    </div>
                    <div class="carousel">
                        <For
                            each=move || items.clone()
                            key=|p| p.id.clone()
                            children=move |pl| {
                                let title = pl.title.clone();
                                let url = pl.url.clone();
                                let thumb = pl.thumbnail_url.clone();
                                let aria = format!("Add playlist {} to queue", pl.title);
                                let feed = feed;
                                let queue = use_stores().queue;
                                view! {
                                    <button
                                        class="cover-card"
                                        aria-label=aria
                                        on:click=move |_| {
                                            feed.add_playlist_to_queue(url.clone());
                                            queue.refresh();
                                        }
                                    >
                                        <div class="cover-card__art">
                                            {match thumb {
                                                Some(src) => view! { <img src=src alt="" /> }.into_any(),
                                                None => {
                                                    view! {
                                                        <div class="cover-card__placeholder">
                                                            <ListMusic attr:width="40" attr:height="40" />
                                                        </div>
                                                    }
                                                        .into_any()
                                                }
                                            }}
                                            <span class="cover-card__play">
                                                <Plus attr:width="20" attr:height="20" />
                                            </span>
                                        </div>
                                        <p class="cover-card__title">{title}</p>
                                        <p class="cover-card__sub">"Playlist"</p>
                                    </button>
                                }
                            }
                        />
                    </div>
                </div>
            }
                .into_any()
        }}
    }
}
