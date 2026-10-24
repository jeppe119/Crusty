//! Library/feed panel: My Mix + saved playlists shown as horizontal carousels
//! of cover cards (XD-inspired). Clicking a card opens a detail view listing the
//! playlist's tracks; album art uses YouTube thumbnails.

use std::time::Duration;

use leptos::prelude::*;
use lucide_leptos::{ArrowLeft, ListMusic, ListPlus, Music, Play, Plus, RefreshCw};

use crate::format::{time_ago, track_subtitle, yt_thumbnail};
use crate::stores::use_stores;
use crate::types::{FeedPlaylist, MixPlaylist};

/// Current UNIX time in seconds (browser clock) for the "last updated" label.
fn now_secs() -> u64 {
    (js_sys::Date::now() / 1000.0) as u64
}

#[component]
pub fn Feed() -> impl IntoView {
    let feed = use_stores().feed;

    view! {
        <section class="panel">
            // Detail view takes over when a playlist is open; otherwise the grid.
            {move || {
                if feed.open.get().is_some() {
                    view! { <PlaylistDetail /> }.into_any()
                } else {
                    view! { <LibraryGrid /> }.into_any()
                }
            }}
        </section>
    }
}

#[component]
fn LibraryGrid() -> impl IntoView {
    let auth = use_stores().auth;
    let feed = use_stores().feed;

    // Load the disk cache once on mount (instant render + background refresh).
    Effect::new(move |_| {
        feed.init();
    });

    // Tick once a minute so "Updated Xm ago" stays honest while the tab is open.
    let now = RwSignal::new(now_secs());
    if let Ok(tick) = set_interval_with_handle(move || now.set(now_secs()), Duration::from_secs(60))
    {
        on_cleanup(move || tick.clear());
    }

    view! {
        // The page title ("Your Library") is already rendered by the top header
        // bar, so we don't repeat it here — just keep the Updated/Refresh controls
        // right-aligned.
        <div class="row-actions">
            <span></span>
            <div class="flex items-center gap-2">
                {move || {
                    let ts = feed.fetched_at.get();
                    (ts > 0)
                        .then(|| {
                            view! {
                                <span class="muted text-xs">
                                    "Updated " {time_ago(ts, now.get())}
                                </span>
                            }
                        })
                }}
                <button
                    class="btn btn--sm btn--ghost"
                    prop:disabled=move || !auth.is_authenticated() || feed.loading.get()
                    on:click=move |_| feed.load()
                >
                    {move || {
                        if feed.loading.get() {
                            view! { <span class="spinner"></span> }.into_any()
                        } else {
                            view! { <RefreshCw attr:width="16" attr:height="16" /> }.into_any()
                        }
                    }}
                    "Refresh"
                </button>
            </div>
        </div>

        {move || {
            feed.notice
                .get()
                .map(|n| view! { <div class="alert alert--info" role="status">{n}</div> })
        }}

        {move || {
            if !auth.is_authenticated() {
                view! { <p class="empty">"Select an account to load your library."</p> }
                    .into_any()
            } else if let Some(e) = feed.error.get() {
                view! { <div class="alert alert--error" role="alert">{e}</div> }.into_any()
            } else if feed.sections.get().is_empty() && feed.mixes.get().is_empty()
                && !feed.loading.get()
            {
                view! { <p class="empty">"No playlists loaded. Hit Refresh."</p> }.into_any()
            } else {
                view! {
                    <div class="library-scroll">
                        <MixCarousel />
                        <SectionCarousels />
                    </div>
                }
                    .into_any()
            }
        }}
    }
}

#[component]
fn MixCarousel() -> impl IntoView {
    let feed = use_stores().feed;

    view! {
        {move || {
            if feed.mixes.get().is_empty() {
                ().into_any()
            } else {
                view! {
                    <div class="section">
                        <div class="section__head">
                            <h3 class="section__title">"My Mix"</h3>
                        </div>
                        <div class="carousel">
                            <For
                                each=move || feed.mixes.get()
                                key=|m| m.url.clone()
                                children=move |m| view! { <MixCard mix=m /> }
                            />
                        </div>
                    </div>
                }
                    .into_any()
            }
        }}
    }
}

#[component]
fn MixCard(mix: MixPlaylist) -> impl IntoView {
    let feed = use_stores().feed;

    let title = mix.title.clone();
    let title_open = mix.title.clone();
    let aria = format!("Open {}", mix.title);
    let url = mix.url.clone();
    let count = mix.track_count;
    let sub = if count > 0 {
        format!("{count} tracks")
    } else {
        "Mix".to_string()
    };

    view! {
        <button
            class="cover-card"
            aria-label=aria
            on:click=move |_| feed.open_playlist(title_open.clone(), url.clone())
        >
            <div class="cover-card__art">
                <div class="cover-card__placeholder">
                    <ListMusic attr:width="40" attr:height="40" />
                </div>
                <span class="cover-card__play">
                    <Play attr:width="20" attr:height="20" />
                </span>
            </div>
            <p class="cover-card__title">{title}</p>
            <p class="cover-card__sub">{sub}</p>
        </button>
    }
}

#[component]
fn SectionCarousels() -> impl IntoView {
    let feed = use_stores().feed;

    view! {
        <For
            each=move || feed.sections.get()
            key=|s| s.title.clone()
            children=move |section| {
                let items = section.items.clone();
                view! {
                    <div class="section">
                        <div class="section__head">
                            <h3 class="section__title">{section.title.clone()}</h3>
                        </div>
                        <div class="carousel">
                            <For
                                each=move || items.clone()
                                key=|p| p.id.clone()
                                children=move |pl| view! { <PlaylistCard playlist=pl /> }
                            />
                        </div>
                    </div>
                }
            }
        />
    }
}

#[component]
fn PlaylistCard(playlist: FeedPlaylist) -> impl IntoView {
    let feed = use_stores().feed;

    let title = playlist.title.clone();
    let title_open = playlist.title.clone();
    let aria = format!("Open playlist {}", playlist.title);
    let url = playlist.url.clone();
    let thumb = playlist.thumbnail_url.clone();
    let count = playlist.track_count_estimate;
    let sub = if count > 0 {
        format!("{count} tracks")
    } else {
        "Playlist".to_string()
    };

    view! {
        <button
            class="cover-card"
            aria-label=aria
            on:click=move |_| feed.open_playlist(title_open.clone(), url.clone())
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
                {(count > 0).then(|| view! { <span class="cover-card__badge">{count}</span> })}
                <span class="cover-card__play">
                    <Play attr:width="20" attr:height="20" />
                </span>
            </div>
            <p class="cover-card__title">{title}</p>
            <p class="cover-card__sub">{sub}</p>
        </button>
    }
}

/// Detail view: the opened playlist's header (back + add-all) and its track list.
#[component]
fn PlaylistDetail() -> impl IntoView {
    let feed = use_stores().feed;
    let queue = use_stores().queue;

    view! {
        <div class="row-actions">
            <button class="btn btn--sm btn--ghost" on:click=move |_| feed.close_playlist()>
                <ArrowLeft attr:width="16" attr:height="16" />
                "Library"
            </button>
            <button
                class="btn btn--sm btn--ghost"
                on:click=move |_| {
                    if let Some(p) = feed.open.get() {
                        feed.add_playlist_to_queue(p.url.clone(), queue);
                    }
                }
            >
                <ListPlus attr:width="16" attr:height="16" />
                "Add all to queue"
            </button>
        </div>

        <h2 class="section__title playlist-detail__title">
            {move || feed.open.get().map(|p| p.title).unwrap_or_default()}
        </h2>

        {move || {
            if feed.opening.get() {
                view! { <div class="empty"><span class="spinner"></span></div> }.into_any()
            } else {
                let tracks = feed.open.get().map(|p| p.tracks).unwrap_or_default();
                if tracks.is_empty() {
                    view! { <p class="empty">"No tracks in this playlist."</p> }.into_any()
                } else {
                    view! {
                        <ul class="list">
                            <For
                                each=move || {
                                    feed.open.get().map(|p| p.tracks).unwrap_or_default()
                                }
                                key=|t| t.video_id.clone()
                                children=move |t| {
                                    let video_play = t.to_video();
                                    let video_add = t.to_video();
                                    let title = t.title.clone();
                                    let sub = track_subtitle(&t.uploader, t.duration);
                                    let thumb = yt_thumbnail(&t.video_id);
                                    view! {
                                        <li class="row">
                                            {match thumb {
                                                Some(src) => {
                                                    view! { <img class="thumb-sm" src=src alt="" /> }
                                                        .into_any()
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
                                            <button
                                                class="btn btn--icon-sm btn--ghost"
                                                aria-label="Play now"
                                                on:click=move |_| queue.play_now(video_play.clone())
                                            >
                                                <Play attr:width="16" attr:height="16" />
                                            </button>
                                            <button
                                                class="btn btn--icon-sm btn--ghost"
                                                aria-label="Add to queue"
                                                on:click=move |_| queue.enqueue(video_add.clone())
                                            >
                                                <Plus attr:width="16" attr:height="16" />
                                            </button>
                                        </li>
                                    }
                                }
                            />
                        </ul>
                    }
                        .into_any()
                }
            }
        }}
    }
}
