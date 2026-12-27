//! The start of the app: its folders, the core inside, and the core's events sent to the page.

use crate::commands;
use crate::files;
use crate::speech::phone as speech;
use crate::started::{Failure, INTERRUPTED, Started};
use anyhow::Context;
use khairan_core::core::{Core, CoreOptions, DeviceKind};
use khairan_core::db::Db;
use khairan_core::paths;
use khairan_phone::PhoneExt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

/// How long the user may take to answer the iPhone's question on the local network.
const LOCAL_NETWORK_QUESTION: Duration = Duration::from_secs(20);

pub(crate) fn run() {
    let app = tauri::Builder::default()
        // Before the page, which asks as soon as it is there.
        .manage(Started::default())
        .manage(crate::outside::phone::Touched::default())
        .manage(std::sync::Arc::new(crate::takeout::Export::default()))
        .manage(std::sync::Arc::new(crate::intake::Intake::default()))
        .manage(crate::shared::phone::Taking::default())
        .plugin(khairan_phone::init())
        .register_asynchronous_uri_scheme_protocol(files::SCHEME, files::handle)
        .register_asynchronous_uri_scheme_protocol(files::SOUND_SCHEME, files::handle_sound)
        .invoke_handler(tauri::generate_handler![
            commands::core_call,
            commands::system_language,
            commands::set_appearance,
            commands::light_clock,
            commands::text_scale,
            commands::less_transparency,
            commands::screen_shape,
            commands::show_keyboard,
            commands::hide_in_switcher,
            commands::lock_on,
            commands::set_lock,
            commands::share_text,
            commands::share_pdf,
            commands::share_log,
            start_again,
            commands::open_attached_file,
            commands::share_attached_file,
            commands::save_attached_file,
            commands::keep_screen_on,
            commands::feel,
            commands::as_touched,
            commands::local_network,
            commands::microphone,
            commands::notifications,
            crate::outside::phone::take_opened,
            crate::photo::phone::photo_left,
            crate::ground::phone::fetch_files,
            crate::ground::phone::files_any_network,
            crate::shared::phone::take_shared,
            crate::asked::phone::ask_report,
            crate::asked::phone::asked_reports,
            crate::asked::phone::ask_question,
            crate::asked::phone::meeting_seen,
            crate::asked::phone::ask_elsewhere,
            crate::asked::phone::asked_elsewhere,
            crate::reminders::phone::reminders_on,
            crate::reminders::phone::set_reminders,
            crate::recording::recording_room,
            crate::takeout::phone::export_counts,
            crate::takeout::phone::export_write,
            crate::takeout::phone::export_cancel,
            crate::takeout::phone::export_share,
            crate::takeout::phone::export_save,
            crate::intake::phone::import_begin,
            crate::intake::phone::import_add,
            crate::intake::phone::import_slice,
            crate::intake::phone::import_preview,
            crate::intake::phone::import_run,
            crate::intake::phone::import_cancel,
            crate::intake::phone::import_discard,
            crate::wrist::phone::watch,
            crate::wrist::phone::set_watch,
            crate::wrist::phone::agree_to_ai,
            crate::wrist::phone::without_watch,
            commands::start_scan,
            commands::stop_scan,
            commands::read_code,
            commands::open_url,
            commands::open_app_settings,
            commands::read_calendar,
            speech::speech_state,
            speech::speech_fetch,
            speech::speech_cancel,
            speech::speech_any_network,
            speech::text_languages,
            speech::fetch_text_language,
        ])
        .setup(|app| {
            open(app.handle())?;
            Ok(())
        })
        .build(tauri::generate_context!());
    match app {
        Ok(app) => app.run(|_app, event| match event {
            #[cfg(target_os = "ios")]
            tauri::RunEvent::Opened { urls } => crate::outside::phone::open_urls(_app, &urls),
            _ => {}
        }),
        Err(e) => tracing::error!("the app could not start: {e}"),
    }
}

/// Opens the core off the main thread: an older database takes a while to bring up to date, and a system stops an app that
/// does not answer.
fn open(app: &AppHandle) -> std::io::Result<()> {
    let app = app.clone();
    std::thread::Builder::new().name("khairan.start".into()).spawn(move || {
        let opened = match catch_unwind(AssertUnwindSafe(|| open_core(&app))) {
            Ok(opened) => opened.map_err(|e| {
                tracing::error!("startup failed: {e:#}");
                Failure::of(&e)
            }),
            // Already in the log.
            Err(_panic) => Err(Failure { why: INTERRUPTED.into(), for_good: true }),
        };
        app.state::<Started>().over(opened);
    })?;
    Ok(())
}

/// « Réessayer », on the page of an app that could not open: its user made room, or unlocked the phone. Ends once the core is
/// open, or says why it still is not.
#[tauri::command]
async fn start_again(app: AppHandle) -> Result<(), commands::CallError> {
    let started = app.state::<Started>().inner().clone();
    if started.again()
        && let Err(e) = open(&app)
    {
        started.over(Err(Failure::of(&e.into())));
    }
    started.core().await?;
    Ok(())
}

/// Opens the core in the app's own folders. A failure is shown by the page, which has nothing to
/// show without it: nothing may have been started before the last step that can fail, since it is all done again.
fn open_core(app: &AppHandle) -> anyhow::Result<Core> {
    #[cfg(mobile)]
    crate::asked::phone::app_starts();
    let data = app.path().app_data_dir().context("data folder")?;
    use_folders(&data)?;
    let (handle, folder) = (app.clone(), data.clone());
    tauri::async_runtime::spawn(async move {
        if let Err(e) = handle.phone().protect_folder(&folder.to_string_lossy()).await {
            tracing::error!("the data folder keeps the system's own protection: {e}");
        }
    });
    let db = Db::open_on(&paths::db_path(), DeviceKind::Phone).context("ouverture de la base de données")?;
    let recorder = Some(crate::recording::recorder(app, &data));
    let core = Core::new(
        db,
        CoreOptions {
            device: DeviceKind::Phone,
            recorder,
            encoder: Some(crate::recording::encoder(app)),
            ground: Some(crate::ground::ground(app)),
            ..Default::default()
        },
    )
    .context("chargement des réglages")?;
    #[cfg(feature = "demo")]
    crate::demo::fill(&core)?;
    // What an export interrupted by the end of the app left.
    core.discard_takeouts();
    // What an import interrupted by the end of the app left.
    app.state::<std::sync::Arc<crate::intake::Intake>>().discard();
    // Before the sync starts.
    match tauri::async_runtime::block_on(app.phone().this_device()) {
        Ok(this) => core.set_this_device(this.name.as_deref(), this.machine.as_deref()),
        Err(e) => tracing::error!("this phone does not say what it is: {e}"),
    }
    if cfg!(target_os = "ios") {
        core.device_sync_waits_for_an_answer(LOCAL_NETWORK_QUESTION);
    }
    // What was ticked on a widget meanwhile is written before anything else, and before any exchange with a computer.
    crate::widgets::phone::follow(app, &core);
    // What a watch asks for depends on whether the app is on the screen.
    crate::life::follow(app, &core);
    crate::wrist::phone::follow(app, &core, &data);
    let background = core.clone();
    tauri::async_runtime::spawn(async move { background.start_background() });
    forward_events(app.clone(), &core);
    crate::outside::phone::follow(app, &core);
    crate::shared::phone::follow(app);
    crate::reminders::phone::follow(app, &core);
    crate::asked::phone::follow(app, &core);
    speech::start(app, &data);
    Ok(core)
}

/// Where the core keeps its data and its log, also for a look with the app closed.
pub(crate) fn use_folders(data: &std::path::Path) -> anyhow::Result<()> {
    // What the core calls its cache holds the sound of the meetings that have no text yet: in the data, since a system
    // that lacks space empties the caches of the apps. On Android, in the part of it that can hand a file to another app
    // (`file_paths.xml`).
    paths::use_app_folders(data.to_path_buf(), data.join(if cfg!(target_os = "android") { "files/work" } else { "work" }));
    paths::ensure_dirs().context("création des dossiers de données")?;
    init_logs();
    Ok(())
}

/// The log of the app, bounded, next to its data. It never holds what the notes and meetings say. Opened once: a start done
/// again goes on in the same file.
fn init_logs() {
    static OPENED: std::sync::Once = std::sync::Once::new();
    OPENED.call_once(open_logs);
}

fn open_logs() {
    let path = paths::logs_dir().join("khairan.log");
    let _ = paths::rotate_log(&path, paths::LOG_ROTATE_BYTES);
    if let Ok(file) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        let _ = tracing_subscriber::fmt()
            .with_env_filter(tracing_subscriber::EnvFilter::new("info"))
            .with_ansi(false)
            .with_writer(std::sync::Mutex::new(file))
            .try_init();
    }
    khairan_core::logs::write_panics();
    tracing::info!("Khairan {} starts on {}", env!("CARGO_PKG_VERSION"), std::env::consts::OS);
}

fn forward_events(app: AppHandle, core: &Core) {
    let mut events = core.subscribe();
    tauri::async_runtime::spawn(async move {
        let mut page = crate::life::Page::default();
        loop {
            match events.recv().await {
                Ok(event) => {
                    if !page.hears(&event, crate::life::awake(&app)) {
                        continue;
                    }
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
