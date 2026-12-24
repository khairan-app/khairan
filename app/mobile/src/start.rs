//! The start of the app: its folders, the core inside, and the core's events sent to the page.

use crate::commands::{self, Started};
use crate::files;
use anyhow::Context;
use khairan_core::core::{Core, CoreOptions, DeviceKind};
use khairan_core::db::Db;
use khairan_core::paths;
use khairan_phone::PhoneExt;
use tauri::{AppHandle, Emitter, Manager};

pub(crate) fn run() {
    let app = tauri::Builder::default()
        .plugin(khairan_phone::init())
        .register_asynchronous_uri_scheme_protocol(files::SCHEME, files::handle)
        .invoke_handler(tauri::generate_handler![
            commands::core_call,
            commands::system_language,
            commands::set_appearance,
            commands::text_scale,
            commands::share_text,
            commands::share_pdf,
            commands::leave_app,
            commands::open_attached_file,
            commands::open_url,
            commands::open_app_settings,
            commands::read_calendar,
        ])
        .setup(|app| {
            let started = open_core(app.handle());
            if let Err(e) = &started {
                tracing::error!("startup failed: {e:#}");
            }
            app.manage(Started(started.map_err(|e| format!("{e:#}"))));
            Ok(())
        })
        .build(tauri::generate_context!());
    match app {
        Ok(app) => app.run(|_, _| {}),
        Err(e) => tracing::error!("the app could not start: {e}"),
    }
}

/// Opens the core in the app's own folders. A failure is shown by the page, which has nothing to
/// show without it.
fn open_core(app: &AppHandle) -> anyhow::Result<Core> {
    let data = app.path().app_data_dir().context("data folder")?;
    let cache = app.path().app_cache_dir().context("cache folder")?;
    paths::use_app_folders(data.clone(), cache);
    paths::ensure_dirs().context("création des dossiers de données")?;
    init_logs();
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(e) = handle.phone().protect_folder(&data.to_string_lossy()).await {
            tracing::error!("the data folder keeps the system's own protection: {e}");
        }
    });
    let db = Db::open_default().context("ouverture de la base de données")?;
    let core = Core::new(db, CoreOptions { device: DeviceKind::Phone, ..Default::default() }).context("chargement des réglages")?;
    #[cfg(feature = "demo")]
    crate::demo::fill(&core)?;
    let background = core.clone();
    tauri::async_runtime::spawn(async move { background.start_background() });
    forward_events(app.clone(), &core);
    Ok(core)
}

/// The log of the app, bounded, next to its data. It never holds what the notes and meetings say.
fn init_logs() {
    let path = paths::logs_dir().join("khairan.log");
    let _ = paths::rotate_log(&path, paths::LOG_ROTATE_BYTES);
    if let Ok(file) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        let _ = tracing_subscriber::fmt()
            .with_env_filter(tracing_subscriber::EnvFilter::new("info"))
            .with_ansi(false)
            .with_writer(std::sync::Mutex::new(file))
            .try_init();
    }
}

fn forward_events(app: AppHandle, core: &Core) {
    let mut events = core.subscribe();
    tauri::async_runtime::spawn(async move {
        loop {
            match events.recv().await {
                Ok(event) => {
                    if let Some((name, payload)) = event.to_wire() {
                        let _ = app.emit(name, payload);
                    }
                }
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
            }
        }
    });
}
