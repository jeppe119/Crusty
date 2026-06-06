//! Re-export of the shared YouTube extractor from `crusty-yt`.
//!
//! The implementation now lives in `crusty_yt::extractor`. This shim keeps the
//! existing `crate::youtube::extractor::*` import paths working in the TUI.

pub(crate) use crusty_yt::extractor::{is_valid_video_id, VideoInfo, YouTubeExtractor};
