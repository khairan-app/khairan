//! App de bureau Khairan (Tauri 2) : barre de menu, fenêtre principale, notifications,
//! raccourcis globaux. Toute la logique est dans `khairan-core`.
//!
//! `unsafe` is denied (workspace lint), except in the few reviewed functions that call AppKit or Windows, each
//! with its safety proof (`#[expect(unsafe_code)]`): `island::native`, `notify`, `app_icon`, `title_bar`, `alt_gr`, `page_ended`,
//! `engine_memory`, `downloads_panel`.

mod actions;
#[cfg(windows)]
mod alt_gr;
mod app_icon;
mod audio_stream;
mod autostart;
mod capture;
mod commands;
#[cfg(target_os = "macos")]
mod correction;
#[cfg(windows)]
mod downloads_panel;
#[cfg(any(windows, test))]
mod engine_memory;
mod file_stream;
mod island;
mod notify;
mod off_main;
mod opened;
#[cfg(any(windows, test))]
mod page_ended;
mod quit;
mod screens;
mod shortcuts;
#[cfg(any(windows, test))]
mod title_bar;
mod trash;
mod tray;
#[cfg(test)]
mod window_capabilities;
mod window_commands;
mod windows;

use anyhow::Context;
use khairan_core::core::Core;
use khairan_core::core::CoreOptions;
use khairan_core::db::Db;
use khairan_core::events::CoreEvent;
use khairan_core::i18n::tr;
use khairan_core::live::SidecarSpec;
use khairan_core::settings::Settings;
use tauri::{Emitter, Manager, WindowEvent};

#[derive(Debug)]
pub struct AppState {
    pub core: Core,
}

/// Sidecar audio : `KHAIRAN_SIDECAR` (développement, ex. « steno replay fichier.jsonl »),
/// sinon `khairan-audio` à côté de l'exécutable (Contents/MacOS dans Khairan.app, même dossier que
/// `khairan-app` sous Linux), sinon `khairan-audio` dans le PATH.
fn sidecar_spec() -> SidecarSpec {
    if let Some(cmd) = khairan_core::paths::env_var("SIDECAR") {
        let parts: Vec<String> = cmd.split_whitespace().map(String::from).collect();
        if let Some((p, a)) = parts.split_first() {
            return SidecarSpec { program: p.clone(), args: a.to_vec() };
        }
    }
    let beside = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join(khairan_core::paths::exe_name("khairan-audio"))));
    let program = sidecar_program(beside, || khairan_core::paths::resolve_program("khairan-audio").is_ok());
    SidecarSpec { program, args: vec![] }
}

/// The program beside the app, else the one of the PATH, in development. There is neither when an antivirus took it away: the one
/// beside the app then, which Khairan looks for again until it is back.
fn sidecar_program(beside: Option<std::path::PathBuf>, on_path: impl FnOnce() -> bool) -> String {
    match beside {
        Some(p) if p.exists() || !on_path() => p.display().to_string(),
        _ => "khairan-audio".into(),
    }
}

fn init_logs() {
    // Avant toute création de dossier : reprise des données de l'ancien nom (« Scribe »).
    let _ = khairan_core::paths::migrate_legacy();
    let dir = khairan_core::paths::logs_dir();
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("khairan.log");
    // Bounded log: above the limit, the previous run's file becomes `khairan.log.1`.
    let rotated = khairan_core::paths::rotate_log(&path, khairan_core::paths::LOG_ROTATE_BYTES);
    let file = std::fs::OpenOptions::new().create(true).append(true).open(&path);
    let filter = tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into());
    match file {
        Ok(f) => {
            let _ = tracing_subscriber::fmt().with_env_filter(filter).with_ansi(false).with_writer(std::sync::Mutex::new(f)).try_init();
        }
        Err(_) => {
            let _ = tracing_subscriber::fmt().with_env_filter(filter).try_init();
        }
    }
    match rotated {
        Ok(true) => tracing::info!("previous log moved to khairan.log.1 (over {} bytes)", khairan_core::paths::LOG_ROTATE_BYTES),
        Ok(false) => {}
        Err(e) => tracing::warn!("log rotation failed: {e}"),
    }
}

/// Feedback sound played by the app when the sidecar did not play it. Nothing when set to "none".
fn play_feedback(core: &Core) {
    if !feedback_enabled(&core.settings().voice.feedback) {
        return;
    }
    #[cfg(target_os = "macos")]
    {
        // « headset » : le son système sort par la sortie par défaut, c'est-à-dire le casque
        // pendant un appel ; il n'est jamais injecté dans l'audio de Teams.
        let afplay = khairan_core::paths::resolve_program("afplay").map_err(std::io::Error::other);
        match afplay.and_then(|p| khairan_core::paths::command(p).args(["-v", "0.4", "/System/Library/Sounds/Tink.aiff"]).spawn()) {
            // Reap `afplay` off the event loop so no zombie process is left behind.
            Ok(mut child) => {
                std::thread::spawn(move || {
                    let _ = child.wait();
                });
            }
            Err(e) => tracing::warn!("feedback sound: {e}"),
        }
    }
    #[cfg(target_os = "linux")]
    {
        // Thème sonore freedesktop : libcanberra d'abord (suit le thème du bureau), sinon paplay.
        const SOUND: &str = "/usr/share/sounds/freedesktop/stereo/message.oga";
        let candidates: [(&str, &[&str]); 2] =
            [("canberra-gtk-play", &["-i", "message", "-d", "Khairan"]), ("paplay", &["--volume=26000", SOUND])];
        for (prog, args) in candidates {
            if prog == "paplay" && !std::path::Path::new(SOUND).exists() {
                continue;
            }
            if let Ok(path) = khairan_core::paths::resolve_program(prog)
                && let Ok(mut child) = khairan_core::paths::command(path)
                    .args(args)
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .spawn()
            {
                std::thread::spawn(move || {
                    let _ = child.wait();
                });
                return;
            }
        }
    }
    // Windows: no system sound yet (issue #968); the sidecar plays the feedback sound when it can.
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    tracing::debug!("feedback sound: not played by the app on this system");
}

/// Whether the feedback sound is enabled for this `voice.feedback` setting.
fn feedback_enabled(mode: &str) -> bool {
    mode != "none"
}

/// The core is shut down exactly once, whatever the exit path (menu "Quit", ⌘Q, Dock → Quit,
/// logout, restart after an update).
static CORE_STOPPED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Longest time given to the core to end the current meeting and stop the sidecar before
/// exiting.
const QUIT_GRACE: std::time::Duration = std::time::Duration::from_millis(600);

/// Same, when the user confirmed quitting during a meeting: the sidecar gets up to 5 s to
/// hand over its last sentences, then the meeting gets its real end and the sidecar stops.
const QUIT_MEETING_GRACE: std::time::Duration = std::time::Duration::from_secs(8);

/// Grace period of "Quit Khairan", depending on whether a meeting is live.
fn quit_grace(meeting_live: bool) -> std::time::Duration {
    if meeting_live { QUIT_MEETING_GRACE } else { QUIT_GRACE }
}

/// Shuts the core down unless it already is, without waiting (exit handler on the main
/// thread). Returns `true` on the first call.
pub fn shutdown_core(app: &tauri::AppHandle) -> bool {
    if CORE_STOPPED.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return false;
    }
    if let Some(st) = app.try_state::<AppState>() {
        st.core.shutdown();
    }
    true
}

/// "Quit Khairan": shuts the core down, then exits once its background work is over, or after
/// `QUIT_GRACE` at the latest (`QUIT_MEETING_GRACE` during a meeting). The menus go through
/// `quit::request_quit`, which asks first during a meeting.
pub fn quit(app: &tauri::AppHandle) {
    let grace = quit_grace(quit::meeting_live(app));
    wind_down_and(app, grace, |a| {
        // Windows: a verified update waiting for the app to quit installs now, silently.
        launch_staged_update(a, false);
        a.exit(0);
    });
}

/// "Restart" after an update: same wind-down as "Quit Khairan" (refused during a meeting, so
/// `QUIT_GRACE`), then restarts. `request_restart` from the async runtime goes through
/// `ExitRequested` / `Exit`, unlike `AppHandle::restart` on the main thread, which restarts at
/// once and would leave the agent runs of this process behind.
/// Windows: when a verified update is staged, its installer replaces the app and starts the new
/// version itself (`/R`), so the app only exits.
pub fn restart(app: &tauri::AppHandle) {
    wind_down_and(app, QUIT_GRACE, |a| {
        if launch_staged_update(a, true) {
            a.exit(0);
        } else {
            a.request_restart();
        }
    });
}

/// Starts the update installer the core staged (Windows only), once the core has wound down.
fn launch_staged_update(app: &tauri::AppHandle, relaunch: bool) -> bool {
    app.try_state::<AppState>().is_some_and(|st| st.core.launch_staged_update(relaunch))
}

/// Shuts the core down, then, on the async runtime, waits up to `grace` for it to wind down
/// and ends the app with `end`. Does nothing when the core is already stopping (another quit or
/// restart is under way).
fn wind_down_and(app: &tauri::AppHandle, grace: std::time::Duration, end: impl FnOnce(&tauri::AppHandle) + Send + 'static) {
    // Signalled here, before anything else can see the core as stopped: an exit event arriving
    // before the task below runs must find the live session already told to stop.
    if !shutdown_core(app) {
        return;
    }
    let a = app.clone();
    tauri::async_runtime::spawn(async move {
        let core = a.try_state::<AppState>().map(|st| st.core.clone());
        // The notes being typed are saved while the core winds down (#1124): it still takes
        // writes until the app exits.
        let notes = {
            let a = a.clone();
            tauri::async_runtime::spawn(async move { quit::save_open_notes(&a).await })
        };
        wind_down_then(core, grace, || ()).await;
        let _ = notes.await;
        end(&a);
    });
}

/// Waits up to `grace` for the core to wind down (the jobs still running at the deadline are
/// stopped, killing their agents' process groups), then calls `end`.
async fn wind_down_then<T>(core: Option<Core>, grace: std::time::Duration, end: impl FnOnce() -> T) -> T {
    if let Some(core) = core {
        // `shutdown` may already have run; calling it again is harmless, the wait is what matters.
        if !core.shutdown_and_wait(grace).await {
            tracing::warn!("background work still running after {grace:?}");
        }
    }
    end()
}

/// The menu's "Latest answers" follows `recent_requests`: a request that finished, and any
/// change to meetings (made confidential, deleted, "Delete all data"), which can hide some.
/// Making the live meeting confidential goes through `set_confidential`, which emits
/// `MeetingsChanged` too.
fn needs_answers_refresh(ev: &CoreEvent) -> bool {
    match ev {
        CoreEvent::Request(r) => matches!(r.status.as_str(), "done" | "error" | "cancelled"),
        CoreEvent::MeetingsChanged => true,
        _ => false,
    }
}

/// Settings saved by any process: this app's windows, `steno settings import`, `steno init`,
/// or `steno serve` (the core reloads them, `reload_settings_if_changed`). Language or shortcut:
/// native menu labels; the island may be turned on or off; then shortcuts, theme and launch at
/// login (once at start instead, `autostart::apply_at_start`).
fn settings_changed(app: &tauri::AppHandle, core: &Core) {
    tray::relabel(app);
    island::refresh(app, &core.live_state());
    let (a, c) = (app.clone(), core.clone());
    let _ = app.run_on_main_thread(move || {
        apply_native_settings(&a, &c);
        autostart::apply(&a, c.settings().profile.launch_at_login);
    });
}

/// Applies the current settings to what the system holds for the app: the global shortcuts
/// (when they changed), the windows' theme and the app icon. Main thread. Never starts or stops
/// listening.
fn apply_native_settings(app: &tauri::AppHandle, core: &Core) {
    shortcuts::register_if_changed(app, core);
    let profile = core.settings().profile;
    apply_theme(app, &profile.theme);
    #[cfg(windows)]
    title_bar::follow(app, &profile.color_theme);
    app_icon::apply(app, profile.app_icon_shown());
}

/// The one window an event goes to, `None` for every window. `steno://memos` carries a note's
/// summary (confidential ones included), `steno://memo-sync` a linked folder's path and
/// `steno://device-sync` the names and addresses of the user's devices: only the main window, the
/// one allowed their commands (`window_commands`), receives them.
fn event_window(name: &str) -> Option<&'static str> {
    matches!(name, "steno://memos" | "steno://memo-sync" | "steno://device-sync").then_some("main")
}

/// Relaie les événements du cœur vers la WebView, les notifications et l'icône.
fn forward_events(app: tauri::AppHandle, core: Core, mut rx: tokio::sync::broadcast::Receiver<CoreEvent>) {
    tauri::async_runtime::spawn(async move {
        loop {
            let ev = match rx.recv().await {
                Ok(ev) => ev,
                // Missed events may include a settings change.
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                    settings_changed(&app, &core);
                    continue;
                }
                Err(_) => break,
            };
            match &ev {
                CoreEvent::Live(st) => {
                    tray::refresh(&app, st);
                    island::refresh(&app, st);
                }
                CoreEvent::Dictation(st) => {
                    island::refresh_dictation(&app, &core.live_state(), st);
                }
                CoreEvent::Notify { title, body, route } => notify::show(&app, title, body, route.as_deref()),
                CoreEvent::CallEndNotify { notice, title, body } => notify::show_call_end(&app, *notice, title, body),
                #[cfg(any(target_os = "macos", windows))]
                CoreEvent::DataDeleted => notify::take_back(&app),
                // A stop from the menu bar, the island, a shortcut or the voice too: the main
                // window comes forward and takes the request, when it starts if it is new.
                CoreEvent::StopPrompt => {
                    let handle = app.clone();
                    let _ = app.run_on_main_thread(move || tray::show_main(&handle, None));
                }
                _ if needs_answers_refresh(&ev) => tray::refresh_answers(&app),
                // Le sidecar joue le signal sur la sortie choisie ; sinon, repli sur le son système.
                CoreEvent::CommandDetected { played: false } => play_feedback(&core),
                CoreEvent::SettingsChanged(_) => settings_changed(&app, &core),
                CoreEvent::Hotkey { id, pressed } => shortcuts::on_hotkey(&app, &core, id, *pressed),
                _ => {}
            }
            if let Some((name, mut payload)) = ev.to_wire() {
                if name == "steno://live" {
                    payload["pending_requests"] = core.db().count_active_requests().unwrap_or(0).into();
                }
                if name == "steno://dictation" {
                    let _ = app.emit_to("main", name, payload.clone());
                    // Non-main windows (island, menu bar) never receive dictated text.
                    payload["text"] = serde_json::Value::Null;
                    for label in ["island", "tray"] {
                        let _ = app.emit_to(label, name, payload.clone());
                    }
                } else {
                    let _ = match event_window(name) {
                        Some(window) => app.emit_to(window, name, payload),
                        None => app.emit(name, payload),
                    };
                }
            }
        }
    });
}

/// Argument passé par l'agent de lancement à l'ouverture de session.
const AUTOSTART_ARG: &str = "--autostart";

/// Exit code of the app when it could not start.
const STARTUP_FAILURE_EXIT_CODE: i32 = 1;

/// Given with a desktop action (`steno listen` passes it with `--start` / `--stop`): the action is
/// only for an app already running. A second instance hands it over as usual; a launch that would
/// become the app exits with `EXIT_NOT_RUNNING` instead, having opened nothing.
const IF_RUNNING_ARG: &str = "--if-running";

/// Exit code of a launch with `--if-running` that found no running app to hand its action to.
const EXIT_NOT_RUNNING: i32 = 3;

/// Whether this launch only meant to reach an app already running (`--if-running`); the first
/// argument, the program name, is ignored.
fn only_if_running(args: &[String]) -> bool {
    args.iter().skip(1).any(|a| a == IF_RUNNING_ARG)
}

/// Longest error text shown in the startup error dialog, in bytes (the log keeps all of it).
const STARTUP_ERROR_MAX: usize = 1500;

/// Managed once startup has failed: a second launch or a click on the app icon then shows
/// nothing more than the error dialog already open.
struct StartupFailed;

/// Text of the startup error dialog: what failed and why (`error`, the whole cause chain), and
/// where the log is.
fn startup_error_message(lang: &str, error: &str, logs_dir: &std::path::Path) -> String {
    let error = &error[..error.floor_char_boundary(STARTUP_ERROR_MAX)];
    let log = logs_dir.join("khairan.log");
    let log = log.display();
    tr(
        lang,
        &format!(
            "Khairan n'a pas pu démarrer.\n\n{error}\n\nSi le disque est plein, libérez de l'espace puis relancez Khairan. \
             Si vous êtes revenu à une version plus ancienne, réinstallez la plus récente.\n\nDétails dans le journal : {log}"
        ),
        &format!(
            "Khairan could not start.\n\n{error}\n\nIf the disk is full, free some space and start Khairan again. \
             If you went back to an older version, install the latest one again.\n\nDetails in the log: {log}"
        ),
    )
}

/// Language of the startup error dialog: the saved setting when the database can still be
/// read (it may only be too new, or need a migration that failed), otherwise the system
/// language.
fn startup_lang() -> &'static str {
    Db::open_read_only(&khairan_core::paths::db_path()).and_then(|db| Settings::load(&db)).unwrap_or_default().lang()
}

/// Startup failed: logs the whole cause, shows it in a native dialog, then exits with
/// `STARTUP_FAILURE_EXIT_CODE` once the dialog is closed. Without this, an app that lives in
/// the menu bar (no Dock icon on macOS) and is often started at login would just vanish.
fn startup_failed(app: &tauri::AppHandle, error: &anyhow::Error) {
    use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
    tracing::error!("startup failed: {error:#}");
    eprintln!("Khairan: startup failed: {error:#}");
    app.manage(StartupFailed);
    let lang = startup_lang();
    let cause = khairan_core::i18n_messages::localize(lang, &format!("{error:#}"));
    let text = startup_error_message(lang, &cause, &khairan_core::paths::logs_dir());
    // An accessory app has no Dock icon and its dialog may stay behind other windows.
    #[cfg(target_os = "macos")]
    let _ = app.set_activation_policy(tauri::ActivationPolicy::Regular);
    let handle = app.clone();
    // Not `blocking_show`: setup runs on the main thread, which must keep running the dialog.
    app.dialog()
        .message(text)
        .title("Khairan")
        .kind(MessageDialogKind::Error)
        .buttons(MessageDialogButtons::Ok)
        .show(move |_| handle.exit(STARTUP_FAILURE_EXIT_CODE));
}

/// A desktop action that launched the app (`khairan-app --toggle`) waits up to
/// `COLD_START_POLLS` × `COLD_START_POLL` for the live session.
const COLD_START_POLLS: u32 = 300;
const COLD_START_POLL: std::time::Duration = std::time::Duration::from_millis(100);

/// Starts the core and the menu bar icon (Tauri `setup`, on the main thread).
fn setup(app: &mut tauri::App) -> anyhow::Result<()> {
    // The single-instance plugin is set up before this: reaching here means no app was running
    // to take the action. With `--if-running`, leave before opening the database, the settings,
    // the tray, autostart or any window, and without starting to listen (only its log line is written).
    if only_if_running(&std::env::args().collect::<Vec<_>>()) {
        tracing::info!("--if-running: no running app to hand the action to, exiting");
        app.cleanup_before_exit();
        std::process::exit(EXIT_NOT_RUNNING);
    }
    #[cfg(target_os = "macos")]
    app.set_activation_policy(tauri::ActivationPolicy::Accessory);
    khairan_core::paths::ensure_dirs().context("création des dossiers de données")?;
    // Asks the login shell for its PATH now, off the main thread, rather than at the first
    // program lookup (see `khairan_core::paths::effective_path`).
    std::thread::spawn(|| tracing::info!("PATH: {} directories", std::env::split_paths(&khairan_core::paths::effective_path()).count()));
    let db = Db::open_default().context("ouverture de la base de données")?;
    let core = Core::new(db, CoreOptions { hook_exe: std::env::current_exe().ok(), sidecar: Some(sidecar_spec()), ..Default::default() })
        .context("chargement des réglages")?;
    // L'assistant s'ouvre tant qu'il n'a pas été terminé ou passé (`complete_onboarding`),
    // même si l'app a été relancée entre-temps.
    let first_run = !core.onboarded().context("lecture de l'état de l'assistant de démarrage")?;
    tray::remember_onboarded(!first_run);
    commands::init(&core);
    app.manage(AppState { core: core.clone() });
    // Before it starts: it may have something to say at once.
    let events = core.subscribe();
    let c = core.clone();
    tauri::async_runtime::spawn(async move { c.start_background() });
    #[cfg(target_os = "macos")]
    tauri::async_runtime::spawn(async {
        match khairan_core::agents::skill::replace_copied_cli().await {
            Ok(Some(was)) => tracing::info!("~/.local/bin/khairan was a copy of version {was}: it is now a link to the app's own"),
            Ok(None) => {}
            Err(e) => tracing::warn!("~/.local/bin/khairan is an older copy of the app's own, and could not be replaced: {e:#}"),
        }
    });
    notify::init(app.handle());
    forward_events(app.handle().clone(), core.clone(), events);
    let tray = tray::setup(app.handle());
    #[cfg(target_os = "macos")]
    let tray = tray.context("création de l'icône de la barre des menus");
    #[cfg(not(target_os = "macos"))]
    let tray = tray.context("création de l'icône de la zone de notification");
    tray?;
    island::setup(app.handle());
    windows::start_sweeping(app.handle());
    // ⌘Q asks first during a meeting, like the menu bar menu's "Quit Khairan".
    #[cfg(target_os = "macos")]
    if let Err(e) = quit::take_over_app_menu_quit(app.handle()) {
        tracing::warn!("app menu Quit item: {e}");
    }
    apply_native_settings(app.handle(), &core);
    autostart::apply_at_start(app.handle(), &core, first_run);
    if first_run {
        tray::show_main(app.handle(), None);
    }
    let args: Vec<String> = std::env::args().collect();
    let action = shortcuts::cli_action(&args);
    if !first_run && !args.iter().any(|a| a == AUTOSTART_ARG) && action.is_none() {
        // Lancement manuel : on montre la fenêtre. À l'ouverture de session, l'app
        // reste discrète dans la barre d'état.
        tray::show_main(app.handle(), None);
    }
    // Launched to open `.steno` files (Linux: `khairan-app <file>`, from the desktop entry).
    let cwd = std::env::current_dir().unwrap_or_default();
    opened::receive(app.handle(), opened::from_args(&args, &cwd));
    // Premier lancement par un raccourci du bureau (`khairan-app --toggle`…) : l'action
    // demandée est faite aussi.
    if let Some(action) = action {
        let (handle, c) = (app.handle().clone(), core.clone());
        tauri::async_runtime::spawn(async move {
            // The live session starts in the background (`start_background`): wait for it, for a
            // while. Past that, the action runs anyway and a failure is notified.
            for _ in 0..COLD_START_POLLS {
                if c.live_session_started() {
                    break;
                }
                tokio::time::sleep(COLD_START_POLL).await;
            }
            shortcuts::run_action(&handle, &c, action);
        });
    }
    Ok(())
}

/// Starts the app.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    init_logs();
    khairan_core::logs::write_panics();
    #[cfg(target_os = "macos")]
    correction::turn_off();
    // Before the plugin below, which ends this program at once when it sees another Khairan.
    #[cfg(windows)]
    let answered = notify::answered_for_another();
    let built = tauri::Builder::default()
        // Second lancement : ses arguments arrivent ici (`--toggle`, `--aside`, `--note`,
        // `--show`, ou rien : on montre la fenêtre). Il se termine ensuite tout seul.
        .plugin(tauri_plugin_single_instance::init(|app, args, cwd| {
            if app.try_state::<StartupFailed>().is_some() {
                return;
            }
            // `.steno` files given to the second launch (double-click on Linux): passed on to
            // the main window, which asks before importing anything.
            let files = opened::from_args(&args, std::path::Path::new(&cwd));
            let has_files = !files.is_empty();
            opened::receive(app, files);
            match (shortcuts::cli_action(&args), app.try_state::<AppState>()) {
                (Some(action), Some(st)) => shortcuts::run_action(app, &st.core, action),
                _ if has_files => {}
                // Encore en démarrage (cœur pas prêt) ou sans action : on montre la fenêtre.
                _ => tray::show_main(app, None),
            }
        }))
        // Files received from the OS wait here until the interface takes them, also when they
        // arrive before `setup` (macOS sends the files of a launch early).
        .manage(opened::OpenedFiles::default())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_autostart::init(tauri_plugin_autostart::MacosLauncher::LaunchAgent, Some(vec![AUTOSTART_ARG])))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        // Kept meeting audio, for the main window's player (D-004).
        .register_asynchronous_uri_scheme_protocol(audio_stream::SCHEME, audio_stream::handle)
        .register_asynchronous_uri_scheme_protocol(file_stream::SCHEME, file_stream::handle)
        .setup(move |app| {
            // The plugin did not see the other one.
            #[cfg(windows)]
            if answered {
                app.cleanup_before_exit();
                std::process::exit(0);
            }
            if let Err(e) = setup(app) {
                startup_failed(app.handle(), &e);
            }
            Ok(())
        })
        .on_menu_event(|app, ev| {
            if ev.id() == quit::APP_MENU_QUIT {
                quit::request_quit(app);
            }
        })
        // Before the listener below, which relies on it.
        .on_window_event(|win, ev| {
            if let WindowEvent::Focused(got) = ev {
                windows::keyboard(win.label(), *got);
            }
            #[cfg(windows)]
            title_bar::on_window_event(win, ev);
        })
        .on_window_event(|win, ev| match ev {
            WindowEvent::CloseRequested { api, .. } => {
                // Fermer la fenêtre ne quitte pas l'app : elle vit dans la barre de menu.
                api.prevent_close();
                if win.label() == "main" {
                    tray::hide_main(win.app_handle());
                } else if win.label() == capture::LABEL {
                    capture::close(win.app_handle());
                } else {
                    let _ = win.hide();
                }
            }
            WindowEvent::Focused(false) if win.label() == "tray" => windows::hide_when_left(win.app_handle(), "tray"),
            // Stays open (something may be copied from the app behind), which is then the app to
            // return to.
            WindowEvent::Focused(false) if win.label() == capture::LABEL => capture::lost_focus(win.app_handle()),
            // The island hides while the main window is in the foreground.
            WindowEvent::Focused(focused) if win.label() == "main" => {
                island::main_focused(win.app_handle(), *focused);
                if *focused {
                    windows::focused(win.app_handle(), "main");
                }
            }
            WindowEvent::Focused(true) => windows::focused(win.app_handle(), win.label()),
            _ => {}
        })
        // Which window may call which command: `window_commands.rs`, checked before any command runs.
        .invoke_handler(window_commands::guarded(tauri::generate_handler![
            commands::live_state,
            commands::start_meeting,
            commands::stop_meeting,
            commands::dismiss_call_end_notice,
            commands::take_stop_prompt,
            commands::resume_stopped_meeting,
            commands::retry_transcription,
            commands::set_aside,
            commands::set_live_confidential,
            commands::set_live_language,
            commands::dictation_state,
            commands::start_dictation,
            commands::stop_dictation,
            commands::cancel_dictation,
            commands::hand_over_dictation,
            commands::ask,
            commands::ask_history,
            commands::cancel_request,
            commands::recent_requests,
            commands::list_meetings,
            commands::list_meeting_notes,
            commands::get_meeting,
            commands::get_transcript,
            commands::get_report_version,
            commands::edit_report,
            commands::restore_report_version,
            commands::rename_meeting,
            commands::set_meeting_tags,
            commands::list_memos,
            commands::list_memo_summaries,
            commands::get_memo,
            commands::export_memo,
            commands::render_memo_copy,
            commands::create_memo,
            commands::update_memo,
            commands::delete_memo,
            commands::delete_memos,
            commands::list_trashed_memos,
            commands::restore_memo,
            commands::permanently_delete_memo,
            commands::empty_memo_trash,
            commands::set_memo_tags,
            commands::set_memo_pinned,
            commands::duplicate_memo,
            commands::get_day_note,
            commands::add_day_note_line,
            commands::list_day_notes,
            commands::get_day_note_around,
            commands::list_note_templates,
            commands::get_note_template,
            commands::save_note_template,
            commands::rename_note_template,
            commands::delete_note_template,
            commands::attach_memo_to_meeting,
            commands::move_memo,
            commands::move_memos,
            commands::list_memo_folders,
            commands::create_memo_folder,
            commands::rename_memo_folder,
            commands::move_memo_folder,
            commands::delete_memo_folder,
            commands::inspect_memo_sync_folder,
            commands::link_memo_folder,
            commands::unlink_memo_folder,
            commands::list_memo_sync_links,
            commands::resume_memo_sync,
            commands::update_renamed_wikilinks,
            commands::device_sync_status,
            commands::device_sync_set_direct,
            commands::device_sync_spaces,
            commands::device_sync_set_space,
            commands::device_sync_new_code,
            commands::device_sync_cancel_code,
            commands::device_sync_join,
            commands::device_sync_remove_device,
            commands::device_sync_now,
            commands::device_sync_waiting,
            commands::device_sync_held_items,
            commands::device_sync_answer_deletions,
            commands::device_sync_leave,
            commands::rewrite_memo,
            commands::accept_memo_rewrite,
            commands::dismiss_memo_rewrite,
            commands::list_memo_versions,
            commands::get_memo_version,
            commands::delete_memo_versions,
            commands::assist_memo,
            commands::dismiss_memo_assist,
            commands::pick_memo_import,
            commands::pick_memo_sync_folder,
            commands::inspect_memo_import,
            commands::import_memos,
            commands::find_link_targets,
            commands::list_memo_files,
            commands::list_awaited_files,
            commands::add_memo_file,
            commands::add_memo_file_path,
            commands::delete_memo_file,
            commands::save_memo_file,
            commands::open_memo_file,
            commands::save_memo_archive,
            commands::memo_files_usage,
            commands::resolve_links,
            commands::resolve_wikilinks,
            commands::list_backlinks,
            commands::tag_meetings,
            commands::list_tags,
            commands::get_person,
            commands::find_people,
            commands::merge_people,
            commands::separate_person,
            commands::set_confidential,
            commands::get_meeting_audio,
            commands::set_keep_audio,
            commands::delete_meeting,
            commands::preview_delete_meetings,
            commands::delete_meetings,
            commands::trash_meeting,
            commands::trash_meetings,
            commands::list_trashed_meetings,
            commands::restore_meeting,
            commands::restore_meetings,
            commands::permanently_delete_meeting,
            commands::empty_meeting_trash,
            commands::rename_speaker,
            commands::meeting_voices,
            commands::refuse_voice,
            commands::list_remembered_voices,
            commands::forget_voice,
            commands::forget_all_voices,
            commands::add_note,
            commands::mark_moment,
            commands::list_extracts,
            commands::get_extract,
            commands::create_extract,
            commands::rename_extract,
            commands::delete_extract,
            commands::export_extract,
            commands::save_extract,
            commands::export_extract_file,
            commands::save_extract_file,
            commands::save_extract_audio,
            commands::list_chapters,
            commands::list_extract_suggestions,
            commands::keep_extract_suggestion,
            commands::dismiss_extract_suggestion,
            commands::update_note,
            commands::restore_note,
            commands::set_point_state,
            commands::carry_points,
            commands::undo_carry_points,
            commands::delete_note,
            commands::regenerate_report,
            commands::get_meeting_context,
            commands::set_meeting_context,
            commands::add_context_file,
            commands::delete_context_file,
            commands::list_report_templates,
            commands::template_from_example,
            commands::steno_skill_status,
            commands::install_steno_skill,
            commands::link_cli,
            commands::report_now,
            commands::retry_with_agent,
            commands::get_update_status,
            commands::upcoming,
            commands::plan_meeting,
            commands::start_planned,
            commands::get_participants,
            commands::set_participants,
            commands::prepare_questions,
            commands::prepare_apply,
            commands::list_projects,
            commands::get_project,
            commands::create_project,
            commands::update_project,
            commands::set_project_archived,
            commands::delete_project,
            commands::preview_delete_projects,
            commands::delete_projects,
            commands::add_project_file,
            commands::delete_project_file,
            commands::list_project_reports,
            commands::set_meeting_project,
            commands::suggest_projects,
            commands::set_meetings_project,
            commands::dismiss_project_suggestion,
            commands::suggest_project,
            commands::set_project_settings,
            commands::export_project,
            commands::import_project,
            commands::preview_project_file,
            commands::export_project_file,
            commands::save_project_file,
            commands::import_project_file,
            commands::export_project_markdown,
            commands::merge_projects,
            commands::agent_capabilities,
            commands::local_model_status,
            commands::download_local_model,
            commands::delete_local_model,
            commands::check_project_actions,
            commands::dismiss_action_check,
            commands::leave_action_open,
            commands::keep_action,
            commands::refresh_project_status,
            commands::apply_context_proposal,
            commands::dismiss_context_proposal,
            commands::restore_decision,
            commands::project_brief,
            commands::meeting_brief,
            commands::link_calendar_series,
            commands::unlink_calendar_series,
            commands::check_update,
            commands::install_update,
            commands::restart_app,
            commands::old_app_status,
            commands::dismiss_old_app,
            commands::trash_old_app,
            commands::correlate,
            commands::export_meeting,
            commands::transcript_translation_plan,
            commands::translate_transcript,
            commands::transcript_translation,
            commands::cancel_transcript_translation,
            commands::delete_transcript_translation,
            commands::translate_report,
            commands::report_translation,
            commands::cancel_report_translation,
            commands::delete_report_translation,
            commands::export_meeting_file,
            commands::inspect_meeting_file,
            commands::import_meeting_file,
            commands::merge_meeting_file,
            commands::save_meeting_file,
            commands::open_meeting_file,
            commands::preview_share_selection,
            commands::export_selection_archive,
            commands::save_selection_archive,
            commands::inspect_archive,
            commands::import_archive,
            commands::take_opened_files,
            commands::pick_recording,
            commands::list_calendar_sources,
            commands::add_calendar_source,
            commands::remove_calendar_source,
            commands::pick_calendar_file,
            commands::inspect_recording,
            commands::import_recording,
            commands::pick_transcript,
            commands::inspect_transcript,
            commands::import_transcript,
            commands::pick_transcript_batch,
            commands::inspect_transcript_batch,
            commands::import_transcript_batch,
            commands::cancel_recording_import,
            commands::recording_import,
            commands::search,
            commands::list_actions,
            commands::set_action_status,
            commands::list_note_boxes,
            commands::tick_note_box,
            commands::update_action,
            commands::update_decision,
            commands::remove_action,
            commands::restore_action,
            commands::list_decisions,
            commands::get_settings,
            commands::save_settings,
            commands::export_settings,
            commands::import_settings,
            commands::detect_agents,
            commands::list_audio_devices,
            commands::list_models,
            commands::test_agent,
            commands::list_connectors,
            commands::refresh_connectors,
            commands::update_connector,
            commands::list_repos,
            commands::add_repo,
            commands::update_repo,
            commands::remove_repo,
            commands::pick_folder,
            commands::check_wake_word,
            commands::generate_variants,
            commands::check_variants,
            commands::wake_detect,
            commands::wake_test_record,
            commands::doctor,
            commands::delete_all_data,
            commands::log_ui_error,
            commands::get_permissions,
            commands::request_permission,
            commands::open_permission_settings,
            commands::complete_onboarding,
            commands::delete_segment,
            commands::edit_segment,
            commands::set_mic_muted,
            commands::save_export,
            commands::print_window,
            commands::set_unsaved_changes,
            commands::notes_saved,
            commands::open_main,
            commands::capture_window,
            commands::pause_meeting,
            commands::resume_meeting,
        ]))
        .build(tauri::generate_context!());
    let app = match built {
        Ok(app) => app,
        Err(e) => {
            // No runtime, so no dialog either: what failed is usually the windowing system itself.
            tracing::error!("startup failed: {e}");
            eprintln!("Khairan: startup failed: {e}");
            std::process::exit(STARTUP_FAILURE_EXIT_CODE);
        }
    };
    app.run(|app, ev| match ev {
        tauri::RunEvent::ExitRequested { api, code, .. } => {
            // `code == None`: the last window was destroyed. No open window does not mean
            // quit: the app lives in the menu bar. `Some(_)`: `exit` or `restart`.
            if code.is_none() {
                api.prevent_exit();
            } else {
                shutdown_core(app);
            }
        }
        // Dock → Quit, logout or Mac restart: AppKit terminates the app without going through
        // `ExitRequested` (tao does not implement `applicationShouldTerminate:`), so nothing
        // can ask first (⌘Q does: `quit::take_over_app_menu_quit`). Still end the current
        // meeting and stop the sidecar within `QUIT_GRACE`; a meeting left live is closed at
        // its last sentence at the next start.
        tauri::RunEvent::Exit => {
            // Kept out of a match guard: shutting the core down is a side effect.
            let stopping = shutdown_core(app);
            if stopping {
                std::thread::sleep(QUIT_GRACE);
            }
        }
        // Clic sur l'icône dans le Finder, le Launchpad ou Spotlight alors que l'app tourne
        // déjà (dans la barre de menu) : macOS envoie « reopen », pas un second lancement.
        #[cfg(target_os = "macos")]
        tauri::RunEvent::Reopen { .. } if app.try_state::<StartupFailed>().is_none() => tray::show_main(app, None),
        // A `.steno` file double-clicked in the Finder, or "Open with Khairan": macOS sends its
        // `file://` URL, at launch as well as while the app runs.
        #[cfg(target_os = "macos")]
        tauri::RunEvent::Opened { urls } if app.try_state::<StartupFailed>().is_none() => {
            let cwd = std::env::current_dir().unwrap_or_default();
            opened::receive(app, opened::steno_paths(urls.iter().map(tauri::Url::as_str), &cwd));
        }
        _ => {}
    });
}

/// Apparence de toutes les fenêtres : `light`, `dark`, ou `auto` (suit macOS). Le thème
/// natif de la fenêtre pilote aussi `prefers-color-scheme` dans la vue web.
fn apply_theme(app: &tauri::AppHandle, theme: &str) {
    app.set_theme(native_theme(theme));
}

/// Native theme of a `profile.theme` setting (`None`: follow the system).
fn native_theme(theme: &str) -> Option<tauri::Theme> {
    match theme {
        "light" => Some(tauri::Theme::Light),
        "dark" => Some(tauri::Theme::Dark),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    /// A `Core` opens the folders of whoever runs it. For cargo that is the repository's `.dev-home`
    /// (`.cargo/config.toml`), never the data folder of the app installed on this computer.
    #[test]
    fn tests_keep_away_from_the_data_folder_of_the_installed_app() {
        let home = std::env::var_os("KHAIRAN_HOME").filter(|home| !home.is_empty());
        let home = home.expect("run by cargo, or with KHAIRAN_HOME set to a test folder");
        assert_eq!(khairan_core::paths::logs_dir(), std::path::Path::new(&home).join("logs"));
    }

    /// Taken away by an antivirus, it may be put back while Khairan runs: it is looked for where it was.
    #[test]
    fn the_program_that_listens_is_the_one_beside_the_app_even_when_it_is_gone() {
        let there = std::env::current_exe().unwrap();
        let gone = there.with_file_name("khairan-audio-taken-away");
        let program = |beside: &std::path::Path, on_path: bool| super::sidecar_program(Some(beside.into()), || on_path);
        assert_eq!(program(&there, true), there.display().to_string());
        assert_eq!(program(&gone, false), gone.display().to_string());
        assert_eq!(program(&gone, true), "khairan-audio", "only in development");
    }

    #[test]
    fn if_running_is_seen_anywhere_after_the_program_name() {
        let args = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(super::only_if_running(&args(&["khairan-app", "--start", "--if-running", "--title=Revue Nova"])));
        assert!(super::only_if_running(&args(&["khairan-app", "--if-running", "--stop"])));
        assert!(!super::only_if_running(&args(&["khairan-app", "--start", "--title=--if-running"])));
        assert!(!super::only_if_running(&args(&["--if-running", "--toggle"])));
        assert!(!super::only_if_running(&args(&["khairan-app"])));
        assert_eq!(super::EXIT_NOT_RUNNING, 3);
    }

    /// `light` and `dark` force the windows' theme; anything else follows the system.
    #[test]
    fn theme_setting_to_native_theme() {
        assert_eq!(super::native_theme("light"), Some(tauri::Theme::Light));
        assert_eq!(super::native_theme("dark"), Some(tauri::Theme::Dark));
        assert_eq!(super::native_theme("auto"), None);
        assert_eq!(super::native_theme(""), None);
    }

    /// L'app expose exactement les commandes du contrat (même liste que `steno serve`).
    #[test]
    fn commandes_tauri_conformes_au_contrat() {
        let src = include_str!("lib.rs");
        let start = src.find("generate_handler![").unwrap();
        let end = start + src[start..].find(']').unwrap();
        let mut registered: Vec<&str> =
            src[start..end].split("commands::").skip(1).map(|s| s.trim().trim_end_matches(',').trim()).collect();
        registered.sort();
        let mut contract: Vec<&str> = khairan_core::api::COMMANDS.to_vec();
        contract.sort();
        assert_eq!(registered, contract);
    }

    /// A command without `async` runs on the main thread: while it waits for the database (the
    /// daily backup, a write from the CLI), every window, the menu and the shortcuts freeze.
    /// Every command that calls the core is `async` (or `#[tauri::command(async)]`), except the
    /// few that must run on the main thread, listed here with their reason.
    #[test]
    fn core_commands_run_off_the_main_thread() {
        const MAIN_THREAD: &[&str] = &[
            // Only a send on the live session's channel, and the order matters: holding the
            // aside button sends on then off back to back, which the async runtime could swap.
            "set_aside",
            "set_mic_muted",
        ];
        let sources = [
            include_str!("commands/device_sync.rs"),
            include_str!("commands/extracts.rs"),
            include_str!("commands/live.rs"),
            include_str!("commands/meetings.rs"),
            include_str!("commands/memos.rs"),
            include_str!("commands/projects.rs"),
            include_str!("commands/settings.rs"),
            include_str!("commands/system.rs"),
        ];
        let mut found = Vec::new();
        let mut on_main_thread = Vec::new();
        for src in sources {
            for item in src.split("#[tauri::command").skip(1) {
                let (attr, rest) = item.split_once(']').unwrap();
                let fn_at = rest.find("fn ").unwrap();
                let name = rest[fn_at + 3..].split(['(', '<']).next().unwrap().trim();
                let is_async = attr.contains("async") || rest[..fn_at].contains("async");
                // The body, braces matched from the first one after the signature.
                let open = fn_at + rest[fn_at..].find('{').unwrap();
                let mut depth = 0;
                let close = rest[open..]
                    .char_indices()
                    .find_map(|(i, c)| {
                        depth += match c {
                            '{' => 1,
                            '}' => -1,
                            _ => 0,
                        };
                        (depth == 0).then_some(open + i)
                    })
                    .unwrap();
                found.push(name);
                if !is_async && rest[open..close].contains("st.core") {
                    on_main_thread.push(name);
                }
            }
        }
        // Every module is scanned: the commands found are the commands registered.
        let mut registered: Vec<&str> = khairan_core::api::COMMANDS.to_vec();
        registered.sort();
        found.sort();
        assert_eq!(found, registered);
        on_main_thread.sort();
        assert_eq!(on_main_thread, MAIN_THREAD, "commands calling the core on the main thread");
    }

    /// The same for what runs on the main thread outside the commands: the menu bar menu and the
    /// window events. A core call that reads or writes the database is inside a closure handed to
    /// another thread.
    #[test]
    fn menu_and_window_handlers_leave_the_database_to_other_threads() {
        /// Core calls that use the database connection, and our functions that make them.
        const DATABASE: &[&str] = &[
            ".db()",
            ".live_state(",
            ".onboarded(",
            ".recent_requests(",
            ".pause_meeting(",
            ".set_live_confidential(",
            "meeting_live(",
            "crate::quit(",
            "resync(",
        ];
        const OTHER_THREAD: &[&str] = &["off_main::queue(", "spawn_blocking(", "async_runtime::spawn("];
        /// Index just after the bracket closing the one `text` starts with.
        fn after_closing(text: &str, open: char, close: char) -> usize {
            let mut depth = 0;
            for (i, c) in text.char_indices() {
                depth += if c == open { 1 } else { 0 } - if c == close { 1 } else { 0 };
                if depth == 0 {
                    return i + 1;
                }
            }
            panic!("unbalanced {open}{close}");
        }
        let tray = include_str!("tray.rs");
        let quit = include_str!("quit.rs");
        let island = include_str!("island.rs");
        for (src, function) in [
            (tray, "fn menu_event("),
            (tray, "fn show_main_now("),
            (tray, "fn hide_main("),
            (tray, "fn show_panel_now("),
            (tray, "fn refresh_shortcut("),
            (island, "fn main_focused("),
            (quit, "fn request_quit("),
        ] {
            let at = src.find(function).unwrap_or_else(|| panic!("{function} not found"));
            let open = at + src[at..].find('{').unwrap();
            let mut body = src[open..open + after_closing(&src[open..], '{', '}')].to_owned();
            for call in OTHER_THREAD {
                while let Some(start) = body.find(call) {
                    let paren = start + call.len() - 1;
                    body.replace_range(start..paren + after_closing(&body[paren..], '(', ')'), "");
                }
            }
            let found: Vec<_> = DATABASE.iter().filter(|c| body.contains(**c)).collect();
            assert!(found.is_empty(), "{function} runs on the main thread and calls {found:?}");
        }
    }

    /// The startup error dialog says what failed, in the settings' language, and where the log is.
    #[test]
    fn startup_error_message_has_cause_and_log() {
        let logs = std::path::Path::new("/tmp/steno-home/logs");
        let error = "opening the database: the database was written by a newer version of Khairan";
        // The log's path as the system writes it (`logs\khairan.log` on Windows).
        let log = logs.join("khairan.log").display().to_string();
        let fr = super::startup_error_message("fr", error, logs);
        assert!(fr.starts_with("Khairan n'a pas pu démarrer."), "{fr}");
        assert!(fr.contains(error) && fr.contains(&format!("Détails dans le journal : {log}")), "{fr}");
        let en = super::startup_error_message("en", error, logs);
        assert!(en.starts_with("Khairan could not start."), "{en}");
        assert!(en.contains(error) && en.contains(&format!("Details in the log: {log}")), "{en}");
        // A very long cause is cut at a character boundary.
        let long = "é".repeat(super::STARTUP_ERROR_MAX);
        assert!(super::startup_error_message("en", &long, logs).len() < 2 * super::STARTUP_ERROR_MAX);
    }

    /// The menu's latest answers are rebuilt when a request ends and when meetings change
    /// (made confidential, deleted, all data deleted), not on every event.
    #[test]
    fn answers_refresh_on_finished_request_and_meetings_change() {
        use khairan_core::events::CoreEvent;
        let request = |status: &str| {
            CoreEvent::Request(khairan_core::model::Request {
                id: "r1".into(),
                meeting_id: Some("m1".into()),
                created_at: "2026-11-30T10:00:00+01:00".into(),
                origin: "voice".into(),
                intent: "ask".into(),
                query: "What did we promise on pricing?".into(),
                context_seconds: None,
                tier: "fast".into(),
                status: status.into(),
                started_at: None,
                finished_at: None,
                error: None,
                summary: None,
                answer_md: None,
                tools_used: vec![],
                project_id: None,
                asked_about: None,
            })
        };
        assert!(super::needs_answers_refresh(&CoreEvent::MeetingsChanged));
        for status in ["done", "error", "cancelled"] {
            assert!(super::needs_answers_refresh(&request(status)), "{status}");
        }
        assert!(!super::needs_answers_refresh(&request("running")));
        assert!(!super::needs_answers_refresh(&CoreEvent::CommandDetected { played: true }));
    }

    /// `steno://memos` carries a note's summary, `steno://device-sync` where the user's devices are:
    /// only the main window, the one window allowed their commands (`window_commands`), receives them.
    /// The other events go to every window.
    #[test]
    fn note_and_device_events_go_to_the_main_window_only() {
        for (event, command) in
            [("steno://memos", "list_memos"), ("steno://memo-sync", "list_memo_sync_links"), ("steno://device-sync", "device_sync_status")]
        {
            assert_eq!(super::event_window(event), Some("main"));
            assert!(!crate::window_commands::allowed("tray", command) && !crate::window_commands::allowed("island", command));
        }
        for name in ["steno://live", "steno://segment", "steno://meetings", "steno://settings"] {
            assert_eq!(super::event_window(name), None, "{name}");
        }
    }

    /// Confirmed during a meeting, quitting waits longer than the 5 s the core gives the sidecar
    /// to hand over its last sentences (`Session::end_meeting`); otherwise it stays short.
    #[test]
    fn quit_waits_longer_during_a_meeting() {
        assert_eq!(super::quit_grace(false), super::QUIT_GRACE);
        assert_eq!(super::quit_grace(true), super::QUIT_MEETING_GRACE);
        assert!(super::QUIT_MEETING_GRACE > std::time::Duration::from_secs(5));
        assert!(super::QUIT_GRACE < super::QUIT_MEETING_GRACE);
    }

    /// "Quit Khairan" and "Restart" end the app only once the core has wound down: shut down (no
    /// job starts any more), its work over or stopped at the deadline. Without a core (startup
    /// failed), they end it at once.
    #[test]
    fn app_ends_only_once_the_core_wound_down() {
        use khairan_core::model::JobKind;
        use tauri::async_runtime::block_on;
        let core = super::Core::new(super::Db::open_in_memory().unwrap(), Default::default()).unwrap();
        core.db().enqueue_job(JobKind::Export, Some("m1"), &serde_json::json!({})).unwrap();
        let ended = block_on(super::wind_down_then(Some(core.clone()), super::QUIT_GRACE, || "ended"));
        assert_eq!(ended, "ended");
        assert_eq!(block_on(core.run_pending_jobs()).unwrap(), 0, "the core was shut down first");
        assert_eq!(block_on(super::wind_down_then(None, super::QUIT_GRACE, || "ended")), "ended");
    }

    /// Set to "none", the feedback sound is never played by the app.
    #[test]
    fn feedback_sound_disabled() {
        assert!(!super::feedback_enabled("none"));
        assert!(super::feedback_enabled("headset"));
        assert!(super::feedback_enabled("system"));
    }
}
