//! The sync between the user's own devices (`docs/contracts.md` §10). Each command may wait for the
//! database or for another device: never on the async runtime's own threads.

use super::{R, er, main_window_only};
use crate::AppState;
use khairan_core::core::Core;
use khairan_core::model::{DeviceSyncCode, DeviceSyncStatus};
use tauri::State;

async fn ask<T: Send + 'static>(
    window: &tauri::WebviewWindow,
    st: &State<'_, AppState>,
    what: impl FnOnce(&Core) -> anyhow::Result<T> + Send + 'static,
) -> R<T> {
    main_window_only(window)?;
    let core = st.core.clone();
    tauri::async_runtime::spawn_blocking(move || what(&core)).await.map_err(|e| e.to_string())?.map_err(er)
}

/// Where the sync is; then `steno://device-sync` follows it.
#[tauri::command]
pub(crate) async fn device_sync_status(window: tauri::WebviewWindow, st: State<'_, AppState>) -> R<DeviceSyncStatus> {
    ask(&window, &st, Core::device_sync_status).await
}

/// Turns the direct way on or off.
#[tauri::command]
pub(crate) async fn device_sync_set_direct(window: tauri::WebviewWindow, st: State<'_, AppState>, on: bool) -> R<DeviceSyncStatus> {
    ask(&window, &st, move |core| core.device_sync_set_direct(on)).await
}

/// A code that links another device, with the addresses chosen.
#[tauri::command]
pub(crate) async fn device_sync_new_code(
    window: tauri::WebviewWindow,
    st: State<'_, AppState>,
    wifi: bool,
    tailscale: bool,
) -> R<DeviceSyncCode> {
    ask(&window, &st, move |core| core.device_sync_new_code(wifi, tailscale)).await
}

/// The code made last is not good any more.
#[tauri::command]
pub(crate) async fn device_sync_cancel_code(window: tauri::WebviewWindow, st: State<'_, AppState>) -> R<()> {
    ask(&window, &st, |core| {
        core.device_sync_cancel_code();
        Ok(())
    })
    .await
}

/// Links this computer to the one that made `code`.
#[tauri::command]
pub(crate) async fn device_sync_join(window: tauri::WebviewWindow, st: State<'_, AppState>, code: String) -> R<DeviceSyncStatus> {
    ask(&window, &st, move |core| core.device_sync_join(&code)).await
}

/// Takes a device out of the group.
#[tauri::command]
pub(crate) async fn device_sync_remove_device(window: tauri::WebviewWindow, st: State<'_, AppState>, id: String) -> R<DeviceSyncStatus> {
    ask(&window, &st, move |core| core.device_sync_remove_device(&id)).await
}

/// Exchanges with every device that can be reached, now.
#[tauri::command]
pub(crate) async fn device_sync_now(window: tauri::WebviewWindow, st: State<'_, AppState>) -> R<()> {
    ask(&window, &st, Core::device_sync_now).await
}

/// The deletions held: done here too, or everything given to the other devices again.
#[tauri::command]
pub(crate) async fn device_sync_answer_deletions(
    window: tauri::WebviewWindow,
    st: State<'_, AppState>,
    delete: bool,
) -> R<DeviceSyncStatus> {
    ask(&window, &st, move |core| core.device_sync_answer_deletions(delete)).await
}

/// Leaves the group.
#[tauri::command]
pub(crate) async fn device_sync_leave(window: tauri::WebviewWindow, st: State<'_, AppState>) -> R<DeviceSyncStatus> {
    ask(&window, &st, Core::device_sync_leave).await
}
