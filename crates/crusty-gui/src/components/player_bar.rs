//! Bottom transport bar: now-playing, transport controls, seek, volume.

use leptos::prelude::*;
use lucide_leptos::{Music, Pause, Play, SkipBack, SkipForward, Video, Volume2};

use super::Marquee;
use crate::format::{format_duration, yt_thumbnail};
use crate::stores::use_stores;

#[component]
pub fn PlayerBar() -> impl IntoView {
    let player = use_stores().player;
    let queue = use_stores().queue;

    // Local seek value while dragging, so the snapshot stream doesn't fight the
    // user's drag. `None` = not dragging → follow the live position.
    let seeking = RwSignal::new(Option::<f64>::None);

    let position = Signal::derive(move || {
        seeking
            .get()
            .unwrap_or_else(|| player.snapshot.with(|s| s.position_secs))
    });
    // Prefer the engine's reported duration; if it's still unknown (0), fall back
    // to the current queue track's metadata duration so the bar isn't dead.
    let duration = Signal::derive(move || {
        let d = player.snapshot.with(|s| s.duration_secs);
        if d > 0.0 {
            d
        } else {
            queue
                .current
                .with(|c| c.as_ref().map(|t| t.duration as f64))
                .unwrap_or(0.0)
        }
    });

    let on_seek_input = move |ev: leptos::ev::Event| {
        if let Ok(v) = event_target_value(&ev).parse::<f64>() {
            seeking.set(Some(v));
        }
    };
    let on_seek_commit = move |_| {
        if let Some(v) = seeking.get() {
            player.seek_to(v);
            seeking.set(None);
        }
    };
    // Live engine update on every drag tick (cheap, no disk I/O).
    let on_volume_input = move |ev: leptos::ev::Event| {
        if let Ok(v) = event_target_value(&ev).parse::<u32>() {
            player.set_volume(v);
        }
    };
    // Persist once on drag end, so volume survives any exit path without
    // fsyncing per tick.
    let on_volume_change = move |ev: leptos::ev::Event| {
        if let Ok(v) = event_target_value(&ev).parse::<u32>() {
            player.persist_volume(v);
        }
    };

    // Cover art for the now-playing track, derived from the current queue
    // track's video id (the snapshot itself carries no id).
    let art = move || {
        queue
            .current
            .with(|c| c.as_ref().and_then(|t| yt_thumbnail(&t.video_id)))
    };

    // Title/artist as reactive strings for the marquee (which scrolls only when
    // the text overflows). Mirrors the inline fallback logic.
    let now_title = Signal::derive(move || {
        let t = player.snapshot.with(|s| s.title.clone());
        if t.is_empty() {
            "Nothing playing".to_string()
        } else {
            t
        }
    });
    let now_artist = Signal::derive(move || {
        let a = player.snapshot.with(|s| s.artist.trim().to_string());
        if !a.is_empty() && !a.eq_ignore_ascii_case("unknown") {
            return a;
        }
        let from_queue = queue.current.with(|c| {
            c.as_ref()
                .map(|t| t.uploader.trim().to_string())
                .filter(|u| !u.is_empty() && !u.eq_ignore_ascii_case("unknown"))
        });
        from_queue.unwrap_or_else(|| "—".to_string())
    });

    view! {
        <div class="player" class:player--video=move || player.video_mode.get()>
            // Album art
            {move || match art() {
                Some(src) => view! { <img class="player__art" src=src alt="" /> }.into_any(),
                None => {
                    view! {
                        <div class="player__art" style="display:flex;align-items:center;justify-content:center">
                            <Music attr:width="20" attr:height="20" />
                        </div>
                    }
                        .into_any()
                }
            }}

            // Now playing / downloading
            <div class="player__now" role="status" aria-live="polite">
                {move || {
                    if let Some(title) = player.downloading.get() {
                        let title_attr = title.clone();
                        view! {
                            <div class="player__now-text">
                                <div class="player__downloading">
                                    <span class="spinner" aria-hidden="true"></span>
                                    <span class="label" title=title_attr>
                                        "Downloading: " {title}
                                    </span>
                                </div>
                                <div class="row__sub">"Fetching audio…"</div>
                            </div>
                        }
                            .into_any()
                    } else {
                        view! {
                            <div class="player__now-text">
                                <Marquee text=now_title class="row__title" />
                                <Marquee text=now_artist class="row__sub" />
                            </div>
                        }
                            .into_any()
                    }
                }}
            </div>

            // Transport (disabled while the video embed is the active player —
            // its own controls handle playback; avoids resuming rodio audio).
            <div class="player__transport">
                <button
                    class="btn btn--icon-sm btn--ghost"
                    aria-label="Previous track"
                    prop:disabled=move || player.video_mode.get()
                    on:click=move |_| queue.play_previous()
                >
                    <SkipBack attr:width="18" attr:height="18" />
                </button>
                <button
                    class="btn btn--icon btn--primary"
                    aria-label=move || if player.is_playing() { "Pause" } else { "Play" }
                    prop:disabled=move || player.video_mode.get()
                    on:click=move |_| queue.play_or_pause()
                >
                    {move || {
                        if player.is_playing() {
                            view! { <Pause attr:width="20" attr:height="20" /> }.into_any()
                        } else {
                            view! { <Play attr:width="20" attr:height="20" /> }.into_any()
                        }
                    }}
                </button>
                <button
                    class="btn btn--icon-sm btn--ghost"
                    aria-label="Next track"
                    prop:disabled=move || player.video_mode.get()
                    on:click=move |_| queue.play_next()
                >
                    <SkipForward attr:width="18" attr:height="18" />
                </button>
            </div>

            // Seek + time
            <div class="player__seek">
                <span class="player__time player__time--left">
                    {move || format_duration(position.get())}
                </span>
                <input
                    type="range"
                    min="0"
                    max=move || duration.get().max(1.0).to_string()
                    step="0.1"
                    prop:value=move || position.get()
                    prop:disabled=move || duration.get() <= 0.0 || player.video_mode.get()
                    aria-label="Seek"
                    on:input=on_seek_input
                    on:change=on_seek_commit
                />
                <span class="player__time player__time--right">
                    {move || format_duration(duration.get())}
                </span>
            </div>

            // Video-mode toggle (shows the current track as an embedded YouTube
            // video; pauses the audio engine). Only meaningful with a track.
            <Show when=move || queue.current.with(Option::is_some)>
                <button
                    class="btn btn--icon-sm btn--ghost"
                    class:btn--active=move || player.video_mode.get()
                    aria-label="Toggle video"
                    aria-pressed=move || player.video_mode.get().to_string()
                    on:click=move |_| player.toggle_video_mode()
                >
                    <Video attr:width="18" attr:height="18" />
                </button>
            </Show>

            // Volume. Disabled in video mode — the embedded player has its own
            // volume control (the audio engine is paused), so this slider would
            // do nothing.
            <div
                class="player__volume"
                class:player__volume--disabled=move || player.video_mode.get()
                title=move || {
                    if player.video_mode.get() {
                        "Use the video's own volume control"
                    } else {
                        "Volume"
                    }
                }
            >
                <Volume2 attr:width="18" attr:height="18" />
                <input
                    type="range"
                    class="range--volume"
                    min="0"
                    max="100"
                    step="1"
                    prop:value=move || player.snapshot.with(|s| s.volume)
                    prop:disabled=move || player.video_mode.get()
                    aria-label="Volume"
                    on:input=on_volume_input
                    on:change=on_volume_change
                />
            </div>
        </div>
    }
}
