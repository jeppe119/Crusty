//! Re-export of the shared browser-auth layer from `crusty-yt`.
//!
//! The implementation now lives in `crusty_yt::browser_auth`. This shim keeps
//! the existing `crate::youtube::browser_auth::*` import paths working in the TUI.

pub(crate) use crusty_yt::browser_auth::{BrowserAccount, BrowserAuth};
