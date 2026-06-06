//! Audio transport commands invoked from the frontend.
//!
//! Each command grabs the cloneable [`EngineController`](crusty_core::EngineController)
//! from managed state and issues a fire-and-forget engine command. State changes
//! are observed by the frontend via the `"snapshot"` event (see `lib.rs` setup),
//! not via command return values — except `get_snapshot`, which returns the
//! current snapshot for first paint.

use tauri::State;

use crate::dto::SnapshotDto;
use crate::state::AppState;

#[tauri::command]
pub fn toggle_pause(state: State<'_, AppState>) {
    state.controller().toggle_pause();
}

#[tauri::command]
pub fn pause(state: State<'_, AppState>) {
    state.controller().pause();
}

#[tauri::command]
pub fn resume(state: State<'_, AppState>) {
    state.controller().resume();
}

#[tauri::command]
pub fn stop(state: State<'_, AppState>) {
    state.controller().stop();
}

#[tauri::command]
pub fn seek_relative(state: State<'_, AppState>, secs: f64) {
    state.controller().seek_relative(secs);
}

#[tauri::command]
pub fn seek_to(state: State<'_, AppState>, secs: f64) {
    state.controller().seek_to(secs);
}

#[tauri::command]
pub fn set_volume(state: State<'_, AppState>, volume: u32) {
    // The engine clamps internally; cap here too so the IPC contract is explicit.
    state.controller().set_volume(volume.min(100));
}

#[tauri::command]
pub fn get_snapshot(state: State<'_, AppState>) -> SnapshotDto {
    SnapshotDto::from(&state.controller().snapshot())
}
