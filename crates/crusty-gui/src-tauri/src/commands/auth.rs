//! Browser-account / authentication commands invoked from the frontend.
//!
//! Authentication is cookie-based: the user picks a browser profile, and
//! `yt-dlp` reads that browser's YouTube cookies at fetch time. We never read,
//! store, or transmit cookie *values* — only the account descriptor (browser +
//! profile), which [`BrowserAuth`] validates against an allowlist before it is
//! ever turned into a yt-dlp argument.
//!
//! Selecting an account does two things: it persists the selection (via
//! [`BrowserAuth::save_selected_account`], owner-only file perms) and pushes the
//! resulting cookie configuration into the live
//! [`PlaybackController`](crate::playback::PlaybackController) so subsequent
//! feed/playlist fetches use it without a restart.

use crate::state::AppState;
use crusty_yt::{BrowserAccount, BrowserAuth};

/// List the browser accounts detected on this machine that can be used for
/// YouTube authentication.
#[tauri::command]
pub fn list_accounts() -> Result<Vec<BrowserAccount>, String> {
    let auth = BrowserAuth::new()?;
    Ok(auth.detect_accounts())
}

/// The currently selected account, if any.
#[tauri::command]
pub fn current_account() -> Result<Option<BrowserAccount>, String> {
    let auth = BrowserAuth::new()?;
    Ok(auth.load_selected_account())
}

/// Select `account` for authentication: validate + persist it, then push the
/// derived cookie configuration into the live playback controller.
///
/// The `BrowserAuth` layer re-validates the browser (allowlist) and profile
/// (safe-character check) when both persisting and building the cookie arg, so
/// an invalid descriptor cannot reach yt-dlp.
#[tauri::command]
pub fn select_account(
    state: tauri::State<'_, AppState>,
    account: BrowserAccount,
) -> Result<(), String> {
    let auth = BrowserAuth::new()?;
    auth.save_selected_account(&account)?;
    let cookie = auth.get_cookie_arg(&account);
    state.with_playback(|pb| pb.set_cookie_config(Some(cookie)));
    Ok(())
}

/// Sign out: clear the persisted account selection and drop the controller's
/// cookie configuration so subsequent fetches are unauthenticated.
#[tauri::command]
pub fn sign_out(state: tauri::State<'_, AppState>) -> Result<(), String> {
    let auth = BrowserAuth::new()?;
    auth.clear_selected_account();
    state.with_playback(|pb| pb.set_cookie_config(None));
    Ok(())
}
