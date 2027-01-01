//! Updates, windows, diagnosis, permissions and data deletion.

use super::{R, e, er, main_window_only};
use crate::AppState;
use khairan_core::doctor::DoctorItem;
use tauri::{AppHandle, State};

#[tauri::command(async)]
pub(crate) fn get_update_status(st: State<'_, AppState>) -> khairan_core::updates::UpdateStatus {
    st.core.update_status()
}

#[tauri::command]
pub(crate) async fn check_update(st: State<'_, AppState>) -> R<khairan_core::updates::UpdateStatus> {
    st.core.check_update().await.map_err(er)
}

/// Asynchrone : l'installation est lancée sur le moteur de Tauri (une commande synchrone
/// tourne sur le fil principal, sans moteur asynchrone).
#[tauri::command]
pub(crate) async fn install_update(window: tauri::WebviewWindow, st: State<'_, AppState>, prebuilt: Option<bool>) -> R<()> {
    main_window_only(&window)?;
    st.core.install_update(prebuilt.unwrap_or(false)).map_err(er)
}

/// Redémarre l'app (nouvelle version installée par `make install`).
/// Asynchronous: the restart waits for the core to wind down on Tauri's runtime, as "Quit
/// Khairan" does (`crate::restart`); the answer comes back before the app restarts.
#[tauri::command]
pub(crate) async fn restart_app(window: tauri::WebviewWindow, app: AppHandle, st: State<'_, AppState>) -> R<()> {
    main_window_only(&window)?;
    if st.core.db().live_meeting().map_err(er)?.is_some() {
        return Err(e("une réunion est en cours : redémarrez après la réunion"));
    }
    st.core.check_room_for_update().map_err(er)?;
    crate::restart(&app);
    Ok(())
}

/// macOS: Sténo 1.x's app left next to Khairan, to offer to move it to the Trash (`null`: nothing
/// to offer).
#[tauri::command(async)]
pub(crate) fn old_app_status(st: State<'_, AppState>) -> R<Option<khairan_core::old_app::OldApp>> {
    st.core.old_app_status().map_err(er)
}

/// « Plus tard » (until the app restarts) or « Ne plus demander » (`forever`).
#[tauri::command(async)]
pub(crate) fn dismiss_old_app(window: tauri::WebviewWindow, st: State<'_, AppState>, forever: Option<bool>) -> R<()> {
    main_window_only(&window)?;
    st.core.dismiss_old_app(forever.unwrap_or(false)).map_err(er)
}

/// Moves Sténo 1.x's app to the Trash, on the user's click, unless it is running (it is never
/// quit). Once moved, the login item it registered (`Steno.plist`) is removed too: it would start
/// an app that is gone, and Sténo 1.x would no longer be there to write it back.
#[tauri::command(async)]
pub(crate) fn trash_old_app(window: tauri::WebviewWindow, st: State<'_, AppState>) -> R<Option<khairan_core::old_app::OldApp>> {
    main_window_only(&window)?;
    let mut moved = false;
    let left = st
        .core
        .trash_old_app(|path| {
            crate::trash::move_to_trash(path)?;
            moved = true;
            Ok(())
        })
        .map_err(er)?;
    if moved {
        crate::autostart::remove_legacy_entry();
    }
    Ok(left)
}

/// Impression de la fenêtre principale (« Enregistrer au format PDF » dans la fenêtre système).
#[tauri::command]
pub(crate) fn print_window(window: tauri::WebviewWindow) -> R<()> {
    window.print().map_err(e)
}

/// Shows the main window (and the Dock icon) and opens `route` in it. Called by the menu bar
/// panel, which cannot change the app's activation policy on its own.
#[tauri::command]
pub(crate) fn open_main(app: AppHandle, route: Option<String>) {
    crate::tray::show_main(&app, route.as_deref());
}

/// The quick capture window (#1179): `open` (the menu bar panel), `ready` (its page's field can
/// receive keys) and `close` (the focus goes back to the app in front before). Synchronous: it
/// only asks the main thread.
#[tauri::command]
pub(crate) fn capture_window(window: tauri::WebviewWindow, app: AppHandle, action: String) -> R<()> {
    match action.as_str() {
        "open" => crate::capture::open(&app, window.label() == "tray"),
        "ready" if window.label() == crate::capture::LABEL => crate::capture::ready(&app),
        "close" if window.label() == crate::capture::LABEL => crate::capture::close(&app),
        _ => {}
    }
    Ok(())
}

/// The main window saved its open notes after `steno://quitting`: the quit under way goes on
/// (`quit::save_open_notes`). Synchronous: it only wakes the waiting quit.
#[tauri::command]
pub(crate) fn notes_saved(window: tauri::WebviewWindow) -> R<()> {
    main_window_only(&window)?;
    crate::quit::notes_saved();
    Ok(())
}

/// The main window's page has changes the user has not saved (Settings), or no longer does: the
/// window is then kept while hidden (`windows.rs`). Synchronous, so that "on" then "off" apply in
/// the order they were sent.
#[tauri::command]
pub(crate) fn set_unsaved_changes(window: tauri::WebviewWindow, on: bool) -> R<()> {
    main_window_only(&window)?;
    crate::windows::set_unsaved_changes(on);
    Ok(())
}

/// The calendars of this computer (Settings, on Windows and Linux), without their paths or addresses.
#[tauri::command]
pub(crate) async fn list_calendar_sources(
    window: tauri::WebviewWindow,
    st: State<'_, AppState>,
) -> R<Vec<khairan_core::calendar_sources::CalendarSource>> {
    main_window_only(&window)?;
    st.core.calendar_sources().await.map_err(er)
}

#[tauri::command(async)]
pub(crate) fn add_calendar_source(
    window: tauri::WebviewWindow,
    st: State<'_, AppState>,
    source: String,
) -> R<Vec<khairan_core::calendar_sources::CalendarSource>> {
    main_window_only(&window)?;
    st.core.add_calendar_source(&source).map_err(er)
}

#[tauri::command(async)]
pub(crate) fn remove_calendar_source(
    window: tauri::WebviewWindow,
    st: State<'_, AppState>,
    id: String,
) -> R<Vec<khairan_core::calendar_sources::CalendarSource>> {
    main_window_only(&window)?;
    st.core.remove_calendar_source(&id).map_err(er)
}

/// The `.ics` file picked in the system's file dialog (`None` when cancelled).
#[tauri::command]
pub(crate) async fn pick_calendar_file(window: tauri::WebviewWindow, app: AppHandle, st: State<'_, AppState>) -> R<Option<String>> {
    main_window_only(&window)?;
    use tauri_plugin_dialog::DialogExt;
    let (tx, rx) = tokio::sync::oneshot::channel();
    let lang = st.core.settings().lang();
    let title = khairan_core::i18n::tr(lang, "Ajouter un calendrier", "Add a calendar");
    let filter = khairan_core::i18n::tr(lang, "Calendriers", "Calendars");
    app.dialog().file().set_title(title).add_filter(filter, &["ics"]).pick_file(move |f| {
        let _ = tx.send(f);
    });
    let f = rx.await.map_err(e)?;
    Ok(f.and_then(|p| p.into_path().ok()).map(|p| p.display().to_string()))
}

#[tauri::command]
pub(crate) async fn doctor(st: State<'_, AppState>) -> R<Vec<DoctorItem>> {
    Ok(khairan_core::doctor::run(&st.core, false).await)
}

/// Removes files and rewrites the database off the UI thread.
#[tauri::command]
pub(crate) async fn delete_all_data(window: tauri::WebviewWindow, st: State<'_, AppState>) -> R<()> {
    main_window_only(&window)?;
    let core = st.core.clone();
    #[cfg(windows)]
    let mut said = core.subscribe();
    let deleted = tauri::async_runtime::spawn_blocking(move || core.delete_all_data()).await.map_err(|e| e.to_string())?.map_err(er);
    // Asked too when the core answers that a file of its own stays there, and not when it refused.
    #[cfg(windows)]
    if crate::engine_memory::data_is_gone(&mut said)
        && let Err(why) = crate::engine_memory::forget_all(&window).await
    {
        tracing::warn!("the engine of the pages still remembers them: {why}");
        let engine = khairan_core::i18n::tr(
            st.core.settings().lang(),
            "Vos données sont supprimées, sauf ce que Windows garde encore des pages ouvertes (leurs adresses, qui contiennent le titre des réunions, ou d’anciens brouillons). Quittez Khairan, ouvrez-le de nouveau, puis recommencez « Tout supprimer ».",
            "Your data is deleted, except what Windows still keeps of the pages opened (their addresses, which hold the titles of the meetings, or old drafts). Quit Khairan, open it again, then choose “Delete everything” once more.",
        );
        return Err(match deleted {
            Ok(()) => engine,
            Err(file) => format!("{file}. {engine}"),
        });
    }
    deleted
}

/// Off the UI thread: on Linux, reading the sound server state runs `pactl`.
#[tauri::command]
pub(crate) async fn get_permissions(st: State<'_, AppState>) -> R<khairan_core::permissions::Permissions> {
    let core = st.core.clone();
    tauri::async_runtime::spawn_blocking(move || core.permissions()).await.map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub(crate) fn request_permission(window: tauri::WebviewWindow, st: State<'_, AppState>, kind: String) -> R<()> {
    main_window_only(&window)?;
    st.core.request_permission(&kind).map_err(er)
}

#[tauri::command(async)]
pub(crate) fn open_permission_settings(window: tauri::WebviewWindow, st: State<'_, AppState>, kind: String) -> R<()> {
    main_window_only(&window)?;
    st.core.open_permission_settings(&kind).map_err(er)
}

#[tauri::command(async)]
pub(crate) fn complete_onboarding(window: tauri::WebviewWindow, st: State<'_, AppState>) -> R<()> {
    main_window_only(&window)?;
    st.core.complete_onboarding().map_err(er)
}

#[tauri::command]
pub(crate) fn log_ui_error(message: String) {
    khairan_core::core::log_ui_error(&message);
}
