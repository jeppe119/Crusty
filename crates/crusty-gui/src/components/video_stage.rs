//! Embedded YouTube video stage. When the player's `video_mode` is on and a
//! track is current, this renders a 16:9 YouTube iframe (with native controls)
//! for that track's `video_id`. The rodio audio engine is paused by
//! `PlayerStore::toggle_video_mode`, so the iframe is the sole audio source.
//!
//! v1 uses the embed's own controls; the app's transport bar is intended to be
//! hidden for video tracks (see PlayerBar). Proxying app controls to the iframe
//! via the YouTube IFrame API is a documented follow-up.

use leptos::prelude::*;
use lucide_leptos::X;

use crate::format::is_valid_video_id;
use crate::stores::use_stores;

/// Build the privacy-friendly embed URL for a YouTube video id. Autoplays so it
/// starts immediately when video mode is toggled on. Returns `None` for an
/// invalid id (same 11-char guard as `yt_thumbnail`) so the caller doesn't mount
/// a broken/404 iframe for flat-playlist tracks with an empty id.
fn embed_url(video_id: &str) -> Option<String> {
    if !is_valid_video_id(video_id) {
        return None;
    }
    let id = video_id.trim();
    Some(format!(
        "https://www.youtube-nocookie.com/embed/{id}?autoplay=1&rel=0&modestbranding=1"
    ))
}

#[component]
pub fn VideoStage() -> impl IntoView {
    let player = use_stores().player;
    let queue = use_stores().queue;

    // If the current track disappears (queue cleared / played past the end),
    // exit video mode — otherwise the transport stays disabled and the only
    // toggle (in the player bar, gated on `current`) vanishes, stranding the UI.
    Effect::new(move |_| {
        if queue.current.with(Option::is_none) && player.video_mode.get() {
            player.video_mode.set(false);
        }
    });

    // Reactive embed src: present only when video mode is on AND a track is
    // current. `None` unmounts the iframe (stopping its playback).
    let src = move || {
        if !player.video_mode.get() {
            return None;
        }
        queue
            .current
            .with(|c| c.as_ref().and_then(|t| embed_url(&t.video_id)))
    };

    view! {
        <Show when=move || src().is_some()>
            <div class="video-stage">
                <div class="video-stage__frame">
                    {move || {
                        src()
                            .map(|url| {
                                view! {
                                    <iframe
                                        class="video-stage__iframe"
                                        src=url
                                        title="Video"
                                        allow="autoplay; encrypted-media; picture-in-picture"
                                        allowfullscreen="true"
                                        referrerpolicy="strict-origin-when-cross-origin"
                                        sandbox="allow-scripts allow-same-origin allow-presentation allow-popups"
                                    ></iframe>
                                }
                            })
                    }}
                </div>
                <button
                    class="btn btn--sm btn--ghost video-stage__close"
                    aria-label="Close video"
                    on:click=move |_| player.video_mode.set(false)
                >
                    <X attr:width="16" attr:height="16" />
                    "Close video"
                </button>
            </div>
        </Show>
    }
}
