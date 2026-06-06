//! Re-export of the shared playlist service from `crusty-yt`.
//!
//! The implementation now lives in `crusty_yt::playlist`. This shim keeps the
//! existing `crate::services::playlist::*` import paths working in the TUI.

pub(crate) use crusty_yt::playlist::*;
