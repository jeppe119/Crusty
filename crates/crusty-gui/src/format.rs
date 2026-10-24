//! Pure formatting helpers (no DOM/IO) — unit-tested.

/// Whether a string is a well-formed YouTube video id: exactly 11 chars of
/// `[A-Za-z0-9_-]`. Uses ASCII-only checks (not Unicode `is_alphanumeric`, which
/// would admit letters like `ä` and yield a 404/invalid URL). Trims first.
#[must_use]
pub fn is_valid_video_id(video_id: &str) -> bool {
    let id = video_id.trim();
    id.len() == 11
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Build a YouTube thumbnail URL from a video id.
///
/// YouTube serves deterministic thumbnails per video id, so we can show album
/// art for any track without the backend persisting a thumbnail field. `mqdefault`
/// (320×180) is a good size/quality tradeoff for list rows and small cards; the
/// CSP allows `https://i.ytimg.com`. Returns `None` for an empty/invalid id so the
/// caller can fall back to a placeholder.
#[must_use]
pub fn yt_thumbnail(video_id: &str) -> Option<String> {
    if !is_valid_video_id(video_id) {
        return None;
    }
    let id = video_id.trim();
    Some(format!("https://i.ytimg.com/vi/{id}/mqdefault.jpg"))
}

/// Compose the "uploader · m:ss" subtitle, gracefully omitting parts that are
/// unknown (empty uploader and/or zero duration), so flat-playlist tracks don't
/// render an ugly "Unknown · 0:00".
#[must_use]
pub fn track_subtitle(uploader: &str, duration_secs: u64) -> String {
    let up = uploader.trim();
    let has_up = !up.is_empty() && !up.eq_ignore_ascii_case("unknown");
    let has_dur = duration_secs > 0;
    match (has_up, has_dur) {
        (true, true) => format!("{up} · {}", format_duration(duration_secs as f64)),
        (true, false) => up.to_string(),
        (false, true) => format_duration(duration_secs as f64),
        (false, false) => String::new(),
    }
}

/// Render "how long ago" a UNIX timestamp was, given the current UNIX time, as a
/// compact relative string ("just now", "5m ago", "3h ago", "2d ago"). Used for
/// the library "last updated" indicator.
#[must_use]
pub fn time_ago(fetched_at: u64, now: u64) -> String {
    if fetched_at == 0 {
        return "never".to_string();
    }
    let secs = now.saturating_sub(fetched_at);
    if secs < 45 {
        "just now".to_string()
    } else if secs < 3600 {
        format!("{}m ago", (secs / 60).max(1))
    } else if secs < 86_400 {
        format!("{}h ago", secs / 3600)
    } else {
        format!("{}d ago", secs / 86_400)
    }
}

/// Format a duration in seconds as `m:ss` (or `h:mm:ss` past an hour).
///
/// Mirrors the TUI's track-time display.
#[must_use]
pub fn format_duration(total_seconds: f64) -> String {
    if !total_seconds.is_finite() || total_seconds < 0.0 {
        return "0:00".to_string();
    }
    let secs = total_seconds as u64;
    let hours = secs / 3600;
    let minutes = (secs % 3600) / 60;
    let seconds = secs % 60;

    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

/// Eyebrow for the queue hero. "Now playing"/"Paused" only when the engine's
/// loaded title is the queue's current track; otherwise the engine is on
/// something else (e.g. a resumed track) and the current track is merely next.
#[must_use]
pub fn hero_label(
    playing: bool,
    paused: bool,
    engine_title: &str,
    current_title: Option<&str>,
) -> &'static str {
    let same_track = current_title.is_some_and(|t| t == engine_title);
    match (same_track, playing, paused) {
        (true, true, _) => "Now playing",
        (true, false, true) => "Paused",
        _ => "Up next",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_minutes_seconds() {
        assert_eq!(format_duration(0.0), "0:00");
        assert_eq!(format_duration(5.0), "0:05");
        assert_eq!(format_duration(65.0), "1:05");
        assert_eq!(format_duration(195.0), "3:15");
    }

    #[test]
    fn formats_hours() {
        assert_eq!(format_duration(3661.0), "1:01:01");
        assert_eq!(format_duration(7200.0), "2:00:00");
    }

    #[test]
    fn clamps_negative_and_nonfinite() {
        assert_eq!(format_duration(-1.0), "0:00");
        assert_eq!(format_duration(f64::NAN), "0:00");
        assert_eq!(format_duration(f64::INFINITY), "0:00");
    }

    #[test]
    fn truncates_fractional_seconds() {
        assert_eq!(format_duration(65.9), "1:05");
    }

    #[test]
    fn valid_video_id_accepts_and_rejects() {
        assert!(is_valid_video_id("dQw4w9WgXcQ"));
        assert!(is_valid_video_id("a-b_c1234XY"));
        assert!(!is_valid_video_id("")); // empty
        assert!(!is_valid_video_id("short")); // too short
        assert!(!is_valid_video_id("waytoolongvideoid")); // too long
        assert!(!is_valid_video_id("a b c d e f")); // spaces
        assert!(!is_valid_video_id("dQw4w9Wgxcä")); // non-ASCII
    }

    #[test]
    fn thumbnail_url_for_valid_id() {
        assert_eq!(
            yt_thumbnail("dQw4w9WgXcQ").as_deref(),
            Some("https://i.ytimg.com/vi/dQw4w9WgXcQ/mqdefault.jpg")
        );
    }

    #[test]
    fn thumbnail_none_for_empty_or_unsafe_id() {
        assert_eq!(yt_thumbnail(""), None);
        assert_eq!(yt_thumbnail("../etc"), None);
        assert_eq!(yt_thumbnail("a b"), None);
    }

    #[test]
    fn thumbnail_rejects_wrong_length_and_unicode() {
        // Wrong length (YouTube ids are exactly 11 chars).
        assert_eq!(yt_thumbnail("short"), None);
        assert_eq!(yt_thumbnail("waytoolongvideoid"), None);
        // 11 chars but contains a non-ASCII letter → rejected.
        assert_eq!(yt_thumbnail("dQw4w9Wgxcä"), None);
    }

    #[test]
    fn time_ago_buckets() {
        assert_eq!(time_ago(0, 1000), "never");
        assert_eq!(time_ago(1000, 1010), "just now");
        assert_eq!(time_ago(1000, 1000 + 120), "2m ago");
        assert_eq!(time_ago(1000, 1000 + 7200), "2h ago");
        assert_eq!(time_ago(1000, 1000 + 172_800), "2d ago");
        // future/zero-delta clamps to just now (saturating).
        assert_eq!(time_ago(2000, 1000), "just now");
    }

    #[test]
    fn subtitle_combines_or_omits_parts() {
        assert_eq!(track_subtitle("Artist", 195), "Artist · 3:15");
        assert_eq!(track_subtitle("Artist", 0), "Artist");
        assert_eq!(track_subtitle("", 195), "3:15");
        assert_eq!(track_subtitle("", 0), "");
        // "Unknown" is treated as no-uploader.
        assert_eq!(track_subtitle("Unknown", 0), "");
        assert_eq!(track_subtitle("unknown", 195), "3:15");
    }

    #[test]
    fn hero_label_requires_matching_title() {
        assert_eq!(hero_label(true, false, "A", Some("A")), "Now playing");
        assert_eq!(hero_label(false, true, "A", Some("A")), "Paused");
        // Engine is on a different track: this one is only up next.
        assert_eq!(hero_label(true, false, "A", Some("B")), "Up next");
        assert_eq!(hero_label(false, false, "A", Some("A")), "Up next");
        assert_eq!(hero_label(true, false, "A", None), "Up next");
    }
}
