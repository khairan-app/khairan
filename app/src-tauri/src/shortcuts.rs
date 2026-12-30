//! Raccourcis globaux (réglables) : démarrer/arrêter, aparté (maintenir), demande rapide, marquer ce
//! moment.
//!
//! Sous Wayland, les raccourcis globaux d'une app ne fonctionnent pas (le greffon passe par
//! X11). Les mêmes actions existent donc en ligne de commande, transmises à l'instance déjà
//! lancée (`tauri-plugin-single-instance`) : `khairan-app --toggle`, `--aside` (bascule l'aparté),
//! `--note`, `--mark`, `--capture`, `--show` (`--dictate-here`, macOS and Windows, #1085). L'utilisateur les lie à un raccourci personnalisé du bureau (GNOME :
//! Paramètres › Clavier › Raccourcis personnalisés). L'état des raccourcis globaux et la
//! commande à lier sont notés dans `runtime.app_shortcuts` (lus par `doctor` et l'interface).
//!
//! `--start [--title=<title>] [--project=<id>]` and `--stop` start or stop listening explicitly
//! (no toggle); `steno listen` sends them with `--if-running`, which this module ignores (see
//! `lib.rs`).

use crate::actions::Action;
#[cfg(windows)]
use crate::alt_gr::typed_instead;
use khairan_core::core::Core;
use khairan_core::i18n::tr;
use khairan_core::permissions::AppShortcuts;
use khairan_core::settings::{ShortcutKind, Shortcuts, parse_shortcut};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::AppHandle;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

/// Action demandée en ligne de commande (ou par un raccourci du bureau).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum CliAction {
    /// Démarrer ou arrêter l'écoute.
    Toggle,
    /// Start listening if nothing is being listened to, with an optional title and project.
    Start { title: Option<String>, project_id: Option<i64> },
    /// Stop listening if something is being listened to.
    Stop,
    /// Activer ou désactiver l'aparté.
    Aside,
    /// Panneau de note / demande rapide.
    Note,
    /// "Mark this moment" in the meeting being listened to.
    Mark,
    /// Toggle voice dictation (start / stop, for desktop shortcuts without key release).
    Dictate,
    /// Toggle a dictation whose text goes where the cursor is (« Dicter ici », #1085).
    DictateHere,
    /// Open the main window on a new empty note.
    NewNote,
    /// Open, focus or close the quick capture window (#1179).
    Capture,
    /// Afficher la fenêtre principale.
    Show,
}

/// Première action reconnue dans les arguments (le premier, nom du programme, est ignoré).
/// `--title=<title>` and `--project=<id>` (single arguments) only qualify `--start`; a title is
/// never read as an action or a file.
pub(crate) fn cli_action(args: &[String]) -> Option<CliAction> {
    let action = args.iter().skip(1).find_map(|a| match a.as_str() {
        "--toggle" => Some(CliAction::Toggle),
        "--start" => Some(CliAction::Start { title: None, project_id: None }),
        "--stop" => Some(CliAction::Stop),
        "--aside" => Some(CliAction::Aside),
        "--note" | "--quick-note" => Some(CliAction::Note),
        "--mark" => Some(CliAction::Mark),
        "--dictate" => Some(CliAction::Dictate),
        "--dictate-here" => Some(CliAction::DictateHere),
        "--new-note" => Some(CliAction::NewNote),
        "--capture" => Some(CliAction::Capture),
        "--show" => Some(CliAction::Show),
        _ => None,
    })?;
    Some(match action {
        CliAction::Start { .. } => CliAction::Start { title: title_arg(args), project_id: project_arg(args) },
        other => other,
    })
}

/// The cleaned value of the first `--title=` argument; an invalid one is logged and ignored.
fn title_arg(args: &[String]) -> Option<String> {
    let raw = args.iter().skip(1).find_map(|a| a.strip_prefix("--title="))?;
    match khairan_core::meeting_title_arg(raw) {
        Ok(title) => title,
        Err(err) => {
            tracing::warn!("--title ignored: {err:#}");
            None
        }
    }
}

/// The value of the first `--project=` argument; one that is not an integer is logged and ignored.
fn project_arg(args: &[String]) -> Option<i64> {
    let raw = args.iter().skip(1).find_map(|a| a.strip_prefix("--project="))?;
    match raw.trim().parse() {
        Ok(id) => Some(id),
        Err(_) => {
            tracing::warn!("--project ignored: not an integer");
            None
        }
    }
}

/// Starts listening if nothing is listening, otherwise stops it (menu, shortcut, desktop
/// action). A failure is notified.
pub(crate) fn toggle_listening(app: &AppHandle, core: &Core) {
    let (app, c) = (app.clone(), core.clone());
    tauri::async_runtime::spawn(async move {
        let (action, r) = if c.live_state().meeting.is_some() {
            (Action::Stop, c.stop_meeting().await)
        } else {
            (Action::Start, c.start_meeting(None).await.map(|_| ()))
        };
        crate::actions::finish(&app, action, r);
    });
}

/// `--start`: starts listening, in the given project, only when nothing is being listened to
/// (otherwise nothing happens). A failure (archived or deleted project, no microphone) is notified.
pub(crate) fn start_listening(app: &AppHandle, core: &Core, title: Option<String>, project_id: Option<i64>) {
    let (app, c) = (app.clone(), core.clone());
    tauri::async_runtime::spawn(async move {
        if c.live_state().meeting.is_some() {
            tracing::info!("--start ignored: a meeting is already being listened to");
            return;
        }
        let r = c.start_meeting_in(title, false, project_id).await.map(|_| ());
        crate::actions::finish(&app, Action::Start, r);
    });
}

/// `--stop`: stops listening only when a meeting is live, otherwise nothing happens.
pub(crate) fn stop_listening(app: &AppHandle, core: &Core) {
    let (app, c) = (app.clone(), core.clone());
    tauri::async_runtime::spawn(async move {
        if c.live_state().meeting.is_none() {
            tracing::info!("--stop ignored: nothing is being listened to");
            return;
        }
        crate::actions::finish(&app, Action::Stop, c.stop_meeting().await);
    });
}

/// "Mark this moment" in the meeting being listened to, from a shortcut: a short notification says
/// it was marked (it holds no text of the meeting), or that nothing is being listened to.
pub(crate) fn mark_moment(app: &AppHandle, core: &Core) {
    let lang = core.settings().lang().to_string();
    match core.mark_moment(None) {
        Ok(n) => {
            let at = n.at_clock().map(|c| format!(" ({c})")).unwrap_or_default();
            let body = tr(&lang, "Ajouté aux notes de la réunion.", "Added to the meeting's notes.");
            crate::notify::show(app, &format!("⏱ {}{at}", tr(&lang, "Moment marqué", "Moment marked")), &body, Some("/live"));
        }
        Err(err) => {
            tracing::info!("mark this moment: {err:#}");
            let body = tr(&lang, "Aucune réunion n’est écoutée.", "No meeting is being listened to.");
            crate::notify::show(app, &tr(&lang, "Rien à marquer", "Nothing to mark"), &body, None);
        }
    }
}

/// The action as written to `khairan.log`: what was asked, never the meeting title (it may be
/// the title of a confidential meeting, and the log goes into bug reports).
fn log_label(action: &CliAction) -> String {
    let given = |b: bool| if b { "given" } else { "none" };
    match action {
        CliAction::Start { title, project_id } => {
            format!("Start (title: {}, project: {})", given(title.is_some()), given(project_id.is_some()))
        }
        other => format!("{other:?}"),
    }
}

/// Starts or stops voice dictation (`--dictate`, `--dictate-here`: toggle for Wayland/desktop
/// shortcuts without a key-release event). `which` says where the text of a new one goes. A failure
/// is notified.
pub(crate) fn toggle_dictation(app: &AppHandle, core: &Core, which: Which) {
    let state = core.dictation_state().state;
    if state == "transcribing" {
        return;
    }
    let (app, c) = (app.clone(), core.clone());
    tauri::async_runtime::spawn(async move {
        let r = if state == "recording" {
            *held() = None;
            c.stop_dictation().await
        } else {
            start_dictation(&c, which, false).await
        };
        crate::actions::finish(&app, dictation_action(which), r);
    });
}

async fn start_dictation(core: &Core, which: Which, hold: bool) -> anyhow::Result<()> {
    match which {
        Which::DictateHere => core.start_dictation_here(hold).await,
        _ => core.start_dictation(None, hold).await,
    }
    .map(|_| ())
}

fn dictation_action(which: Which) -> Action {
    if which == Which::DictateHere { Action::DictateHere } else { Action::Dictate }
}

/// Exécute une action demandée en ligne de commande.
pub(crate) fn run_action(app: &AppHandle, core: &Core, action: CliAction) {
    tracing::info!("action en ligne de commande : {}", log_label(&action));
    match action {
        CliAction::Toggle => toggle_listening(app, core),
        CliAction::Start { title, project_id } => start_listening(app, core, title, project_id),
        CliAction::Stop => stop_listening(app, core),
        CliAction::Aside => core.toggle_aside(),
        CliAction::Note => crate::tray::show_panel(app),
        CliAction::Mark => mark_moment(app, core),
        CliAction::Dictate => toggle_dictation(app, core, Which::Dictate),
        CliAction::DictateHere => toggle_dictation(app, core, Which::DictateHere),
        CliAction::NewNote => crate::tray::show_main(app, Some("/notes/new")),
        CliAction::Capture => crate::capture::shortcut(app),
        CliAction::Show => crate::tray::show_main(app, None),
    }
}

/// Ligne de commande de l'app à lier à un raccourci du bureau : l'AppImage elle-même si l'app
/// en vient, sinon l'exécutable courant (entre guillemets s'il contient une espace).
pub(crate) fn app_command() -> String {
    let exe = std::env::var("APPIMAGE")
        .ok()
        .filter(|p| !p.is_empty())
        .or_else(|| std::env::current_exe().ok().map(|p| p.display().to_string()))
        .unwrap_or_else(|| "khairan-app".into());
    quote(&exe)
}

fn quote(path: &str) -> String {
    if path.chars().any(|c| c.is_whitespace() || c == '\'' || c == '"') {
        format!("'{}'", path.replace('\'', r"'\''"))
    } else {
        path.to_string()
    }
}

/// « Ctrl+Alt+Space » → format du greffon (« Control+Alt+Space »).
fn normalize(s: &str) -> String {
    s.split('+')
        .map(|p| match p.trim().to_lowercase().as_str() {
            "ctrl" | "control" | "⌃" => "Control".to_string(),
            "alt" | "option" | "opt" | "⌥" => "Alt".to_string(),
            "cmd" | "command" | "meta" | "super" | "⌘" => "Super".to_string(),
            "shift" | "⇧" => "Shift".to_string(),
            "espace" | "space" => "Space".to_string(),
            other if other.len() == 1 => other.to_uppercase(),
            _ => p.trim().to_string(),
        })
        .collect::<Vec<_>>()
        .join("+")
}

/// One of the global shortcuts (Settings › Audio & transcription).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Which {
    Aside,
    Toggle,
    QuickNote,
    Mark,
    Dictate,
    NewNote,
    Capture,
    DictateHere,
}

impl Which {
    /// The shortcut with this id (`khairan_core::settings::SHORTCUT_IDS`), when the app acts on it.
    pub(crate) fn from_id(id: &str) -> Option<Which> {
        match id {
            "aside" => Some(Which::Aside),
            "toggle" => Some(Which::Toggle),
            "quick_note" => Some(Which::QuickNote),
            "mark" => Some(Which::Mark),
            "dictate" => Some(Which::Dictate),
            "new_note" => Some(Which::NewNote),
            "capture" => Some(Which::Capture),
            "dictate_here" => Some(Which::DictateHere),
            _ => None,
        }
    }

    /// Name of the field in Settings, in the settings language.
    fn label(self, lang: &str) -> String {
        match self {
            Which::Toggle => tr(lang, "Démarrer / arrêter l’écoute", "Start / stop listening"),
            Which::Aside => tr(lang, "Aparté (maintenir)", "Aside (hold)"),
            Which::QuickNote => tr(lang, "Demande rapide", "Quick request"),
            Which::Mark => tr(lang, "Marquer ce moment", "Mark this moment"),
            Which::Dictate => tr(lang, "Dicter une note (maintenir)", "Dictate a note (hold)"),
            Which::NewNote => tr(lang, "Nouvelle note", "New note"),
            Which::Capture => tr(lang, "Capture rapide", "Quick capture"),
            Which::DictateHere => tr(lang, "Dicter ici (maintenir)", "Dictate here (hold)"),
        }
    }
}

/// A shortcut the plugin refused (misspelled, or already taken by another app): which one,
/// and the text typed in Settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Refused {
    which: Which,
    text: String,
}

/// Shortcuts refused by the last [`register`]: the tray drops the hint of a refused toggle
/// shortcut, and a refusal is only notified once.
static REFUSED: Mutex<Vec<Refused>> = Mutex::new(Vec::new());

fn refused() -> std::sync::MutexGuard<'static, Vec<Refused>> {
    REFUSED.lock().unwrap_or_else(|e| e.into_inner())
}

/// The "start / stop listening" shortcut was not refused by the last registration.
pub(crate) fn toggle_registered() -> bool {
    !refused().iter().any(|r| r.which == Which::Toggle)
}

/// The push-to-talk dictation shortcut being held down, if any. Used to ignore OS key
/// auto-repeat on press and to cleanly stop an active hold if shortcuts are re-registered before
/// the key-up arrives (#1083).
static DICTATE_HELD: Mutex<Option<Which>> = Mutex::new(None);

fn held() -> std::sync::MutexGuard<'static, Option<Which>> {
    DICTATE_HELD.lock().unwrap_or_else(|e| e.into_inner())
}

/// `which` goes down: true when it starts a dictation (nothing else is held).
fn press(held: &mut Option<Which>, which: Which) -> bool {
    let free = held.is_none();
    if free {
        *held = Some(which);
    }
    free
}

/// `which` goes up: true when it ends the dictation it started.
fn release(held: &mut Option<Which>, which: Which) -> bool {
    held.take_if(|h| *h == which).is_some()
}

/// Stops any active push-to-talk dictation hold (called before `unregister_all`, which would
/// otherwise drop the upcoming key-release event).
fn release_held_dictation(core: &Core) {
    if held().take().is_some() {
        let c = core.clone();
        tauri::async_runtime::spawn(async move {
            let _ = c.stop_dictation().await;
        });
    }
}

/// The action of a shortcut, from the plugin (a key combination) or from the sidecar (a double
/// press). The aside and dictation follow the key down and up; the others act on the key down.
fn act(app: &AppHandle, core: &Core, which: Which, pressed: bool) {
    match which {
        Which::Aside => core.set_aside(pressed),
        Which::Dictate | Which::DictateHere if pressed => {
            if !press(&mut held(), which) {
                return;
            }
            let (app, c) = (app.clone(), core.clone());
            tauri::async_runtime::spawn(async move {
                let r = start_dictation(&c, which, true).await;
                if r.is_err() {
                    release(&mut held(), which);
                }
                crate::actions::finish(&app, dictation_action(which), r);
            });
        }
        Which::Dictate | Which::DictateHere => {
            if !release(&mut held(), which) {
                return;
            }
            let (app, c) = (app.clone(), core.clone());
            tauri::async_runtime::spawn(async move {
                crate::actions::finish(&app, dictation_action(which), c.stop_dictation().await);
            });
        }
        _ if !pressed => {}
        Which::Toggle => toggle_listening(app, core),
        Which::QuickNote => crate::tray::show_panel(app),
        Which::Mark => mark_moment(app, core),
        Which::NewNote => crate::tray::show_main(app, Some("/notes/new")),
        Which::Capture => crate::capture::shortcut(app),
    }
}

/// A double-press shortcut went down or up in the sidecar (`CoreEvent::Hotkey`): runs the same
/// action as the plugin, on the main thread.
pub(crate) fn on_hotkey(app: &AppHandle, core: &Core, id: &str, pressed: bool) {
    let Some(which) = Which::from_id(id) else { return };
    let (handle, core) = (app.clone(), core.clone());
    if let Err(e) = app.run_on_main_thread(move || act(&handle, &core, which, pressed)) {
        tracing::warn!("hotkey {id} not run: {e}");
    }
}

/// AltGr is Ctrl+Alt on Windows only.
#[cfg(not(windows))]
fn typed_instead(_: &tauri_plugin_global_shortcut::Shortcut) -> bool {
    false
}

/// Whether the last press of a shortcut's keys typed a character with AltGr (`alt_gr.rs`, Windows). The release of
/// these keys is then not the shortcut's either: it would end an aside started by voice.
#[derive(Default)]
struct Typing(AtomicBool);

impl Typing {
    /// The keys, pressed or released, are the shortcut's. `typed` tells whether a press typed a character.
    fn is_shortcut(&self, pressed: bool, typed: impl FnOnce() -> bool) -> bool {
        if pressed {
            self.0.store(typed(), Ordering::SeqCst);
        }
        !self.0.load(Ordering::SeqCst)
    }
}

/// Tries every shortcut the plugin handles with `try_one` and returns those it refused: a value
/// that breaks the rules is refused without being tried, a double press belongs to the sidecar
/// and an empty field is off.
fn try_all(sc: &Shortcuts, mut try_one: impl FnMut(Which, &str) -> Result<(), String>) -> Vec<Refused> {
    let mut out = Vec::new();
    for (which, text) in [
        (Which::Aside, &sc.aside),
        (Which::Toggle, &sc.toggle),
        (Which::QuickNote, &sc.quick_note),
        (Which::Mark, &sc.mark),
        (Which::Dictate, &sc.dictate),
        (Which::NewNote, &sc.new_note),
        (Which::Capture, &sc.capture),
        (Which::DictateHere, &sc.dictate_here),
    ] {
        match parse_shortcut(text) {
            Ok(ShortcutKind::Off) => continue,
            Ok(kind) if kind.on_sidecar() => continue,
            Ok(_) => {}
            Err(_) => {
                tracing::warn!("shortcut {which:?} \"{text}\" refused: not a valid shortcut");
                out.push(Refused { which, text: text.clone() });
                continue;
            }
        }
        if let Err(err) = try_one(which, text) {
            tracing::warn!("shortcut {which:?} \"{text}\" refused: {err}");
            out.push(Refused { which, text: text.clone() });
        }
    }
    out
}

/// Refusals that the user was not told about yet (the previous registration did not have them).
fn newly_refused(previous: &[Refused], current: &[Refused]) -> Vec<Refused> {
    current.iter().filter(|r| !previous.contains(r)).cloned().collect()
}

/// The rule every shortcut follows, as the settings screen words it.
fn rule_text(lang: &str) -> String {
    khairan_core::i18n_messages::localize(lang, khairan_core::settings::ShortcutError::Invalid.message())
}

/// Notification (title, body) naming the refused shortcuts and pointing to Settings. A value the
/// rules refuse (saved by an older version) gets the rule; one the plugin refused (taken by
/// another app) keeps its own explanation.
fn refusal_notice(lang: &str, refused: &[Refused]) -> Option<(String, String)> {
    if refused.is_empty() {
        return None;
    }
    let en = lang == "en";
    let name = |r: &Refused| {
        if en { format!("“{}” ({})", r.which.label(lang), r.text) } else { format!("« {} » ({})", r.which.label(lang), r.text) }
    };
    let list = |group: &[&Refused]| {
        let (last, rest) = group.split_last()?;
        Some(if rest.is_empty() {
            name(last)
        } else {
            let head = rest.iter().map(|r| name(r)).collect::<Vec<_>>().join(", ");
            format!("{head} {} {}", tr(lang, "et", "and"), name(last))
        })
    };
    let (invalid, plugin): (Vec<&Refused>, Vec<&Refused>) = refused.iter().partition(|r| parse_shortcut(&r.text).is_err());
    let mut parts = Vec::new();
    if let Some(names) = list(&plugin) {
        parts.push(if plugin.len() == 1 {
            format!(
                "{names} {}",
                tr(
                    lang,
                    "n’a pas pu être activé : il est déjà pris par une autre app, ou mal écrit. Choisissez-en un autre dans Réglages › Audio & transcription.",
                    "could not be turned on: another app already uses it, or it is misspelled. Pick another one in Settings › Audio & transcription."
                )
            )
        } else {
            format!(
                "{names} {}",
                tr(
                    lang,
                    "n’ont pas pu être activés : ils sont déjà pris par une autre app, ou mal écrits. Choisissez-en d’autres dans Réglages › Audio & transcription.",
                    "could not be turned on: another app already uses them, or they are misspelled. Pick others in Settings › Audio & transcription."
                )
            )
        });
    }
    if let Some(names) = list(&invalid) {
        let colon = if en { ":" } else { " :" };
        let pick = if invalid.len() == 1 {
            tr(lang, "Choisissez-en un autre", "Pick another one")
        } else {
            tr(lang, "Choisissez-en d’autres", "Pick others")
        };
        parts.push(format!(
            "{names}{colon} {}. {pick} {} Audio & transcription.",
            rule_text(lang),
            tr(lang, "dans Réglages ›", "in Settings ›")
        ));
    }
    let title = if refused.len() == 1 {
        tr(lang, "Raccourci indisponible", "Shortcut unavailable")
    } else {
        tr(lang, "Raccourcis indisponibles", "Shortcuts unavailable")
    };
    Some((title, parts.join(" ")))
}

/// Shortcuts of the last registration (`None` before the first one).
static REGISTERED: Mutex<Option<Shortcuts>> = Mutex::new(None);

/// True when `wanted` must be registered: nothing registered yet, or other shortcuts.
fn needs_registration(registered: Option<&Shortcuts>, wanted: &Shortcuts) -> bool {
    registered != Some(wanted)
}

/// Registers the shortcuts of the current settings unless they are already the registered
/// ones, whichever process saved them. Main thread (setup, or `run_on_main_thread`).
pub(crate) fn register_if_changed(app: &AppHandle, core: &Core) {
    let wanted = core.settings().audio.shortcuts;
    let mut registered = REGISTERED.lock().unwrap_or_else(|e| e.into_inner());
    if !needs_registration(registered.as_ref(), &wanted) {
        return;
    }
    register(app, core, &wanted);
    *registered = Some(wanted);
}

/// Registers the global shortcuts. A failure (shortcut already taken or misspelled, no X server)
/// blocks nothing: the actions stay available from the menu and the command line. A refused
/// shortcut is notified once (outside Wayland, where the Settings screen explains the
/// desktop shortcuts instead) and the menu stops advertising it.
fn register(app: &AppHandle, core: &Core, sc: &Shortcuts) {
    // Re-registering drops any in-flight key-release callback: end a held dictation first (#1083).
    release_held_dictation(core);
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();
    let now_refused = try_all(sc, |which, text| {
        let c = core.clone();
        let accel = normalize(text);
        let typing = Typing::default();
        let r = gs.on_shortcut(accel.as_str(), move |app, shortcut, ev| {
            let pressed = ev.state() == ShortcutState::Pressed;
            if typing.is_shortcut(pressed, || typed_instead(shortcut)) {
                act(app, &c, which, pressed);
            }
        });
        r.map_err(|e| e.to_string())
    });
    let wayland = khairan_core::permissions::session_type().as_deref() == Some("wayland");
    if wayland {
        tracing::info!(
            "session Wayland : raccourcis globaux indisponibles ; lier « {} --toggle | --aside | --note | --mark | --dictate | --new-note | --capture » à des raccourcis du bureau",
            app_command()
        );
    }
    let state = AppShortcuts { global: now_refused.is_empty() && !wayland, command: app_command() };
    if let Err(e) = khairan_core::permissions::record_app_shortcuts(core.db(), &state) {
        tracing::warn!("état des raccourcis : {e:#}");
    }
    let (new, toggle_changed) = {
        let mut previous = refused();
        let was_registered = !previous.iter().any(|r| r.which == Which::Toggle);
        let new = newly_refused(&previous, &now_refused);
        *previous = now_refused;
        (new, was_registered != !previous.iter().any(|r| r.which == Which::Toggle))
    };
    if toggle_changed {
        crate::tray::refresh_shortcut(app);
    }
    if !wayland && let Some((title, body)) = refusal_notice(core.settings().lang(), &new) {
        crate::notify::show(app, &title, &body, Some("/settings?section=audio"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Settings saved by any process (this app, `steno settings import`, `steno init`) re-register
    /// the global shortcuts only when they differ from the ones registered, and always the first
    /// time.
    #[test]
    fn registers_only_new_shortcuts() {
        let current = Shortcuts::default();
        assert!(needs_registration(None, &current), "nothing registered yet");
        assert!(!needs_registration(Some(&current), &current.clone()));
        let moved = Shortcuts { toggle: "Ctrl+Alt+L".into(), ..current.clone() };
        assert!(needs_registration(Some(&current), &moved));
        let aside = Shortcuts { aside: "Ctrl+Alt+B".into(), ..current.clone() };
        assert!(needs_registration(Some(&current), &aside));
        let note = Shortcuts { quick_note: "Ctrl+Alt+J".into(), ..current.clone() };
        assert!(needs_registration(Some(&current), &note));
    }

    #[test]
    fn a_character_typed_with_altgr_is_neither_the_press_nor_the_release_of_a_shortcut() {
        let typing = Typing::default();
        let press = |typed: bool| (typing.is_shortcut(true, || typed), typing.is_shortcut(false, || unreachable!("told by the press")));
        assert_eq!(press(false), (true, true));
        assert_eq!(press(true), (false, false));
        assert_eq!(press(false), (true, true), "the next press is another one");
    }

    #[test]
    fn format() {
        assert_eq!(normalize("Ctrl+Alt+Space"), "Control+Alt+Space");
        assert_eq!(normalize("ctrl+alt+s"), "Control+Alt+S");
        assert_eq!(normalize("Cmd+Shift+N"), "Super+Shift+N");
    }

    #[test]
    fn misspelled_shortcut_is_refused_by_the_parser() {
        use tauri_plugin_global_shortcut::Shortcut;
        assert!(normalize("Ctrl+Alt+Espace").parse::<Shortcut>().is_ok());
        assert!(normalize("Ctrl+Alt+Espacee").parse::<Shortcut>().is_err());
    }

    fn settings(toggle: &str, aside: &str, quick_note: &str) -> Shortcuts {
        Shortcuts {
            toggle: toggle.into(),
            aside: aside.into(),
            quick_note: quick_note.into(),
            mark: String::new(),
            dictate: String::new(),
            new_note: String::new(),
            capture: String::new(),
            dictate_here: String::new(),
        }
    }

    #[test]
    fn invalid_shortcut_is_refused_not_registered() {
        for bad in ["S", "Ctrl+Alt+Shift+K"] {
            let mut tried = Vec::new();
            let sc = Shortcuts {
                toggle: bad.into(),
                aside: String::new(),
                quick_note: String::new(),
                mark: String::new(),
                dictate: String::new(),
                new_note: String::new(),
                capture: String::new(),
                dictate_here: String::new(),
            };
            let refused = try_all(&sc, |which, _| {
                tried.push(which);
                Ok(())
            });
            assert_eq!(refused, vec![Refused { which: Which::Toggle, text: bad.into() }], "{bad}");
            assert!(tried.is_empty(), "{bad} is not tried");
        }
    }

    #[test]
    fn sidecar_shortcuts_skip_the_plugin() {
        let sc = Shortcuts {
            toggle: String::new(),
            aside: "Alt+Alt".into(),
            quick_note: String::new(),
            mark: String::new(),
            dictate: String::new(),
            new_note: String::new(),
            capture: String::new(),
            dictate_here: String::new(),
        };
        let refused = try_all(&sc, |_, _| panic!("a double press is not for the plugin"));
        assert!(refused.is_empty());
    }

    /// One push-to-talk at a time: the release of the shortcut that did not start the dictation
    /// does not end it, and a key repeat starts nothing.
    #[test]
    fn a_release_ends_only_the_dictation_of_its_own_shortcut() {
        let mut held = None;
        assert!(press(&mut held, Which::Dictate));
        assert!(!press(&mut held, Which::Dictate), "key repeat");
        assert!(!press(&mut held, Which::DictateHere));
        assert!(!release(&mut held, Which::DictateHere));
        assert!(release(&mut held, Which::Dictate));
        assert!(!release(&mut held, Which::Dictate));
        assert!(press(&mut held, Which::DictateHere));
    }

    #[test]
    fn which_from_id() {
        assert_eq!(Which::from_id("quick_note"), Some(Which::QuickNote));
        assert_eq!(Which::from_id("aside"), Some(Which::Aside));
        assert_eq!(Which::from_id("dictate"), Some(Which::Dictate));
        assert_eq!(Which::from_id("new_note"), Some(Which::NewNote));
        assert_eq!(Which::from_id("capture"), Some(Which::Capture));
        assert_eq!(Which::from_id("dictate_here"), Some(Which::DictateHere));
        assert_eq!(Which::from_id("unknown"), None);
    }

    #[test]
    fn every_refused_shortcut_is_reported_and_empty_ones_are_skipped() {
        let mut tried = Vec::new();
        let refused = try_all(&settings("Cmd+Shift+L", "Ctrl+Alt+Space", " "), |which, text| {
            tried.push(which);
            if text == "Cmd+Shift+L" { Err("already registered".into()) } else { Ok(()) }
        });
        assert_eq!(tried, vec![Which::Aside, Which::Toggle], "an empty field is not registered");
        assert_eq!(refused, vec![Refused { which: Which::Toggle, text: "Cmd+Shift+L".into() }]);
    }

    #[test]
    fn only_new_refusals_are_notified() {
        let toggle = Refused { which: Which::Toggle, text: "Cmd+Shift+L".into() };
        let aside = Refused { which: Which::Aside, text: "Ctrl+Alt+Espacee".into() };
        assert_eq!(newly_refused(&[], std::slice::from_ref(&toggle)), vec![toggle.clone()]);
        assert!(newly_refused(std::slice::from_ref(&toggle), std::slice::from_ref(&toggle)).is_empty(), "told once");
        assert_eq!(newly_refused(std::slice::from_ref(&toggle), &[toggle.clone(), aside.clone()]), vec![aside.clone()]);
        let other_text = Refused { which: Which::Toggle, text: "Cmd+Shift+K".into() };
        assert_eq!(newly_refused(std::slice::from_ref(&toggle), std::slice::from_ref(&other_text)), vec![other_text]);
    }

    #[test]
    fn refusal_notice_names_the_shortcut_and_points_to_settings() {
        assert_eq!(refusal_notice("fr", &[]), None);
        let toggle = Refused { which: Which::Toggle, text: "Cmd+Shift+L".into() };
        let (title, body) = refusal_notice("en", std::slice::from_ref(&toggle)).unwrap();
        assert_eq!(title, "Shortcut unavailable");
        assert_eq!(
            body,
            "“Start / stop listening” (Cmd+Shift+L) could not be turned on: another app already uses it, or it is misspelled. Pick another one in Settings › Audio & transcription."
        );
        let (title, body) = refusal_notice("fr", std::slice::from_ref(&toggle)).unwrap();
        assert_eq!(title, "Raccourci indisponible");
        assert_eq!(
            body,
            "« Démarrer / arrêter l’écoute » (Cmd+Shift+L) n’a pas pu être activé : il est déjà pris par une autre app, ou mal écrit. Choisissez-en un autre dans Réglages › Audio & transcription."
        );
        let both = [toggle, Refused { which: Which::Aside, text: "Ctrl+Alt+Espacee".into() }];
        let (title, body) = refusal_notice("en", &both).unwrap();
        assert_eq!(title, "Shortcuts unavailable");
        assert!(body.starts_with("“Start / stop listening” (Cmd+Shift+L) and “Aside (hold)” (Ctrl+Alt+Espacee) could not"), "{body}");
        let (title, body) = refusal_notice("fr", &both).unwrap();
        assert_eq!(title, "Raccourcis indisponibles");
        assert!(
            body.starts_with("« Démarrer / arrêter l’écoute » (Cmd+Shift+L) et « Aparté (maintenir) » (Ctrl+Alt+Espacee) n’ont pas"),
            "{body}"
        );
    }

    #[test]
    fn desktop_note_action_has_the_settings_name() {
        // #1296: the desktop action that runs `--note` carries the name of the settings field.
        for entry in
            [include_str!("../../../packaging/linux/khairan.desktop"), include_str!("../../../packaging/linux/khairan-deb.desktop")]
        {
            assert!(entry.contains("[Desktop Action Note]\nName=Quick request\nName[fr]=Demande rapide\n"), "the --note action");
        }
    }

    #[test]
    fn desktop_capture_action_is_listed() {
        for entry in
            [include_str!("../../../packaging/linux/khairan.desktop"), include_str!("../../../packaging/linux/khairan-deb.desktop")]
        {
            assert!(entry.contains("\nActions=Toggle;Aside;Note;Capture;\n"), "the list of actions");
            assert!(entry.contains("[Desktop Action Capture]\nName=Quick capture\nName[fr]=Capture rapide\n"), "the action");
            assert!(entry.contains(" --capture\n"), "its command");
        }
    }

    /// Every shortcut of the settings is one the app acts on, and the plugin is given it: a
    /// disabled one (empty) is not.
    #[test]
    fn every_shortcut_is_registered_unless_off() {
        let ids = khairan_core::settings::SHORTCUT_IDS;
        assert!(ids.iter().all(|(id, _)| Which::from_id(id).is_some()));
        let tried = |sc: &Shortcuts| {
            let mut out = Vec::new();
            try_all(sc, |which, _| {
                out.push(which);
                Ok(())
            });
            out
        };
        let defaults = tried(&Shortcuts::default());
        // « Dicter ici » (#1085) is off until the user picks a combination.
        assert_eq!(defaults.len(), ids.len() - 1);
        assert!(defaults.contains(&Which::Capture) && !defaults.contains(&Which::DictateHere));
        let here = Shortcuts { dictate_here: "Ctrl+Alt+H".into(), ..Shortcuts::default() };
        assert!(tried(&here).contains(&Which::DictateHere));
        let off = Shortcuts { capture: String::new(), ..Shortcuts::default() };
        assert!(!tried(&off).contains(&Which::Capture));
    }

    #[test]
    fn a_value_the_rules_refuse_gets_its_own_notice() {
        // The keys as this system names them (#1121).
        let (rule_fr, rule_en) = match std::env::consts::OS {
            "macos" => (
                "Un raccourci doit combiner une ou deux touches comme ⌃ ⌥ ⇧ ⌘ avec une autre touche, ou appuyer deux fois sur une touche comme ⌥ ou ⇧",
                "A shortcut must combine one or two keys such as ⌃ ⌥ ⇧ ⌘ with another key, or press a key such as ⌥ or ⇧ twice",
            ),
            "windows" => (
                "Un raccourci doit combiner une ou deux touches comme Ctrl, Alt, Maj ou Win avec une autre touche, ou appuyer deux fois sur une touche comme Alt ou Maj",
                "A shortcut must combine one or two keys such as Ctrl, Alt, Shift or Win with another key, or press a key such as Alt or Shift twice",
            ),
            _ => (
                "Un raccourci doit combiner une ou deux touches comme Ctrl, Alt, Maj ou Super avec une autre touche, ou appuyer deux fois sur une touche comme Alt ou Maj",
                "A shortcut must combine one or two keys such as Ctrl, Alt, Shift or Super with another key, or press a key such as Alt or Shift twice",
            ),
        };
        let legacy = Refused { which: Which::QuickNote, text: "F5".into() };
        let (title, body) = refusal_notice("en", std::slice::from_ref(&legacy)).unwrap();
        assert_eq!(title, "Shortcut unavailable");
        assert_eq!(body, format!("“Quick request” (F5): {rule_en}. Pick another one in Settings › Audio & transcription."));
        let (_, body) = refusal_notice("fr", std::slice::from_ref(&legacy)).unwrap();
        assert_eq!(body, format!("« Demande rapide » (F5) : {rule_fr}. Choisissez-en un autre dans Réglages › Audio & transcription."));
        assert!(!body.contains("déjà pris"));
        // Mixed with a plugin refusal: both explanations, plural title.
        let taken = Refused { which: Which::Toggle, text: "Cmd+Shift+L".into() };
        let (title, body) = refusal_notice("en", &[taken, legacy]).unwrap();
        assert_eq!(title, "Shortcuts unavailable");
        assert!(body.contains("another app already uses it") && body.contains(rule_en), "{body}");
    }

    #[test]
    fn actions_en_ligne_de_commande() {
        let a = |v: &[&str]| cli_action(&v.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(a(&["khairan-app", "--toggle"]), Some(CliAction::Toggle));
        assert_eq!(a(&["khairan-app", "--autostart", "--aside"]), Some(CliAction::Aside));
        assert_eq!(a(&["khairan-app", "--note"]), Some(CliAction::Note));
        assert_eq!(a(&["khairan-app", "--mark"]), Some(CliAction::Mark));
        assert_eq!(a(&["khairan-app", "--dictate"]), Some(CliAction::Dictate));
        assert_eq!(a(&["khairan-app", "--dictate-here"]), Some(CliAction::DictateHere));
        assert_eq!(a(&["khairan-app", "--new-note"]), Some(CliAction::NewNote));
        assert_eq!(a(&["khairan-app", "--capture"]), Some(CliAction::Capture));
        assert_eq!(a(&["khairan-app", "--show"]), Some(CliAction::Show));
        assert_eq!(a(&["--toggle"]), None, "le nom du programme n'est pas une action");
        assert_eq!(a(&["khairan-app", "--autostart"]), None);
        assert_eq!(a(&[]), None);
    }

    #[test]
    fn start_and_stop_actions() {
        let a = |v: &[&str]| cli_action(&v.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        let start = |title: Option<&str>, project_id: Option<i64>| Some(CliAction::Start { title: title.map(String::from), project_id });
        assert_eq!(a(&["khairan-app", "--start"]), start(None, None));
        assert_eq!(a(&["khairan-app", "--start", "--title=Revue Nova"]), start(Some("Revue Nova"), None));
        assert_eq!(a(&["khairan-app", "--title=Revue Nova", "--start", "--project=7"]), start(Some("Revue Nova"), Some(7)));
        assert_eq!(a(&["khairan-app", "--start", "--title=   ", "--project=sept"]), start(None, None));
        assert_eq!(a(&["khairan-app", "--stop"]), Some(CliAction::Stop));
        assert_eq!(a(&["khairan-app", "--title=Revue Nova", "--project=7"]), None, "a title or project alone is no action");
    }

    #[test]
    fn the_log_never_holds_the_title() {
        let start = CliAction::Start { title: Some("Revue Nova".into()), project_id: Some(7) };
        let label = log_label(&start);
        assert!(!label.contains("Revue Nova"), "{label}");
        assert_eq!(label, "Start (title: given, project: given)");
        assert_eq!(log_label(&CliAction::Start { title: None, project_id: None }), "Start (title: none, project: none)");
        assert_eq!(log_label(&CliAction::Stop), "Stop");
    }

    #[test]
    fn if_running_is_no_action() {
        let a = |v: &[&str]| cli_action(&v.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(a(&["khairan-app", "--if-running", "--stop"]), Some(CliAction::Stop));
        assert_eq!(
            a(&["khairan-app", "--start", "--if-running", "--title=Revue Nova"]),
            Some(CliAction::Start { title: Some("Revue Nova".into()), project_id: None })
        );
        assert_eq!(a(&["khairan-app", "--if-running"]), None);
    }

    #[test]
    fn title_is_never_an_action_or_a_file() {
        let a = |v: &[&str]| cli_action(&v.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(
            a(&["khairan-app", "--start", "--title=--stop"]),
            Some(CliAction::Start { title: Some("--stop".into()), project_id: None })
        );
        // Even when `notes.steno` exists in the working folder.
        let dir = std::env::temp_dir().join(format!("steno-shortcuts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("notes.steno"), b"x").unwrap();
        let args: Vec<String> = ["khairan-app", "--start", "--title=notes.steno"].iter().map(|s| s.to_string()).collect();
        let files = crate::opened::from_args(&args, &dir);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(files.is_empty());
        assert_eq!(cli_action(&args), Some(CliAction::Start { title: Some("notes.steno".into()), project_id: None }));
    }

    #[test]
    fn commande_entre_guillemets() {
        assert_eq!(quote("/usr/bin/khairan-app"), "/usr/bin/khairan-app");
        assert_eq!(quote("/home/a/Mes Apps/Steno.AppImage"), "'/home/a/Mes Apps/Steno.AppImage'");
        assert_eq!(quote("/opt/l'app/steno"), r"'/opt/l'\''app/steno'");
    }
}
