//! What the page may ask.

use crate::started::Started;
use khairan_core::api::{self, ApiError};
use khairan_core::core::{Core, DeviceKind};
use khairan_core::settings::Settings;
use khairan_phone::{Allowed, Appearance, PhoneExt};
use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager, Runtime};

/// The commands of the core (`docs/contracts.md` §5) a phone may call: what its screens need, and
/// nothing that needs an agent, a sidecar, a program, an update or a folder of a computer.
pub const ALLOWED: &[&str] = &[
    // Notes
    "list_memo_summaries",
    "get_memo",
    "create_memo",
    "update_memo",
    "delete_memo",
    "restore_memo",
    "list_trashed_memos",
    "permanently_delete_memo",
    "empty_memo_trash",
    "duplicate_memo",
    "set_memo_pinned",
    "set_memo_tags",
    "move_memo",
    "attach_memo_to_meeting",
    "list_memo_versions",
    "get_memo_version",
    "delete_memo_versions",
    "render_memo_copy",
    "list_memo_folders",
    "create_memo_folder",
    "rename_memo_folder",
    "delete_memo_folder",
    "list_memo_files",
    "list_awaited_files",
    "add_memo_file",
    "find_link_targets",
    "resolve_links",
    "resolve_wikilinks",
    "list_tags",
    // The note of the day
    "get_day_note",
    "add_day_note_line",
    "list_day_notes",
    // Meetings
    "list_meetings",
    "get_meeting",
    "get_transcript",
    "edit_segment",
    "delete_segment",
    "rename_speaker",
    "find_people",
    "get_participants",
    "list_chapters",
    "get_extract",
    "rename_meeting",
    "set_meeting_tags",
    "set_meetings_project",
    "plan_meeting",
    "get_meeting_context",
    "get_meeting_audio",
    "set_confidential",
    "export_meeting",
    "trash_meeting",
    "restore_meeting",
    "list_trashed_meetings",
    "permanently_delete_meeting",
    "empty_meeting_trash",
    "upcoming",
    // A meeting recorded by this phone
    "live_state",
    "start_meeting",
    "start_planned",
    "stop_meeting",
    "pause_meeting",
    "resume_meeting",
    "resume_stopped_meeting",
    "retry_transcription",
    "set_aside",
    "set_live_confidential",
    "set_live_language",
    "add_note",
    "update_note",
    "delete_note",
    "restore_note",
    "mark_moment",
    "set_keep_audio",
    // Actions, decisions, search, projects
    "list_actions",
    "set_action_status",
    "update_action",
    "remove_action",
    "restore_action",
    "list_decisions",
    "search",
    "list_projects",
    "create_project",
    // A question put to a computer (`ask_question`) that its user gives up
    "cancel_request",
    // The app
    "get_settings",
    "save_settings",
    "agent_capabilities",
    "log_ui_error",
    // The sync with the user's computers. Never `device_sync_new_code`: a code is shown by a computer. Never
    // `device_sync_spaces` and `device_sync_set_space`: the online space of a phone is not there yet.
    "device_sync_status",
    "device_sync_join",
    "device_sync_set_direct",
    "device_sync_remove_device",
    "device_sync_now",
    "device_sync_waiting",
    "device_sync_held_items",
    "device_sync_answer_deletions",
    "device_sync_leave",
];

/// A failure as the page reads it (`app/ui/src/lib/errors.ts`): the message, in the language of the
/// settings, and the code of the failures it tells apart.
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct CallError {
    pub message: String,
    pub code: Option<&'static str>,
}

impl From<ApiError> for CallError {
    fn from(e: ApiError) -> Self {
        CallError { code: e.code(), message: e.to_string() }
    }
}

impl From<String> for CallError {
    fn from(message: String) -> Self {
        CallError { message, code: None }
    }
}

/// The core, once it is open.
async fn core<R: Runtime>(app: &AppHandle<R>) -> Result<Core, CallError> {
    app.state::<Started>().core().await.map_err(CallError::from)
}

/// Runs a command of the core, if a phone may.
pub async fn call(core: &Core, cmd: &str, args: Value) -> Result<Value, CallError> {
    if !ALLOWED.contains(&cmd) {
        let message = khairan_core::i18n::tr(core.settings().lang(), "indisponible sur un téléphone", "not available on a phone");
        tracing::warn!("refused command: {}", cmd.chars().take(60).collect::<String>().escape_debug());
        return Err(message.into());
    }
    api::dispatch(core, cmd, args).await.map_err(CallError::from)
}

#[tauri::command]
pub async fn core_call<R: Runtime>(app: AppHandle<R>, cmd: String, args: Option<Value>) -> Result<Value, CallError> {
    let done = call(&core(&app).await?, &cmd, args.unwrap_or_else(|| Value::Object(Default::default()))).await;
    // The core has an event for all the rest.
    #[cfg(mobile)]
    if cmd.ends_with("_action") || cmd == "set_action_status" {
        crate::widgets::phone::look_again(&app);
    }
    done
}

/// The system's language, which only the page knows (`navigator.language`).
#[tauri::command]
pub fn system_language(code: String) {
    khairan_core::settings::use_system_language(&code);
}

#[tauri::command]
pub async fn set_appearance<R: Runtime>(app: AppHandle<R>, mode: Appearance) -> Result<(), CallError> {
    app.phone().set_appearance(mode).await.map_err(|e| e.to_string().into())
}

/// The top of the screen is dark whatever the appearance (the first opening, the camera), or no longer is; `buttons`: its bottom too.
#[tauri::command]
pub async fn light_clock<R: Runtime>(app: AppHandle<R>, on: bool, buttons: bool) -> Result<(), CallError> {
    app.phone().light_clock(on, buttons).await.map_err(|e| e.to_string().into())
}

#[tauri::command]
pub async fn share_text<R: Runtime>(app: AppHandle<R>, title: String, text: String) -> Result<(), CallError> {
    app.phone().share_text(&title, &text).await.map_err(|e| e.to_string().into())
}

/// The size of the system's text, 1 as the phone was sold.
#[tauri::command]
pub async fn text_scale<R: Runtime>(app: AppHandle<R>) -> Result<f64, CallError> {
    app.phone().text_scale().await.map_err(|e| e.to_string().into())
}

/// « Reduce Transparency » is on (iPhone): what floats over the page is opaque.
#[tauri::command]
pub async fn less_transparency<R: Runtime>(app: AppHandle<R>) -> Result<bool, CallError> {
    app.phone().less_transparency().await.map_err(|e| e.to_string().into())
}

/// The fold of the screen, and what the system keeps of it.
#[tauri::command]
pub async fn screen_shape<R: Runtime>(app: AppHandle<R>) -> Result<khairan_phone::Shape, CallError> {
    app.phone().screen_shape().await.map_err(|e| e.to_string().into())
}

/// The keyboard again, once the phone is folded or unfolded in the middle of a word (Android).
#[tauri::command]
pub async fn show_keyboard<R: Runtime>(app: AppHandle<R>) -> Result<(), CallError> {
    app.phone().show_keyboard().await.map_err(|e| e.to_string().into())
}

/// Shares `html`, a page the interface wrote for paper, as a PDF.
#[tauri::command]
pub async fn share_pdf<R: Runtime>(app: AppHandle<R>, title: String, html: String) -> Result<(), CallError> {
    app.phone().share_pdf(&title, &html).await.map_err(|e| e.to_string().into())
}

/// Runs `what` off the async threads: a file may be long to copy.
pub(crate) async fn with_core<R: Runtime, T: Send + 'static>(
    app: &AppHandle<R>,
    what: impl FnOnce(&Core) -> anyhow::Result<T> + Send + 'static,
) -> Result<T, CallError> {
    let core = core(app).await?;
    let lang = core.settings().lang();
    let done = tauri::async_runtime::spawn_blocking(move || what(&core)).await.map_err(|e| e.to_string())?;
    done.map_err(|e| said(lang, &e))
}

/// Why the core did not do it, in the language of the page.
fn said(lang: &str, e: &anyhow::Error) -> CallError {
    DeviceKind::Phone.says(lang, &format!("{e:#}")).into()
}

/// Gives the end of the app's log to the system's share sheet: nobody can look into the folders of a phone. The page of an app
/// that could not open asks for it too, without a core.
#[tauri::command]
pub async fn share_log<R: Runtime>(app: AppHandle<R>) -> Result<(), CallError> {
    let copy = tauri::async_runtime::spawn_blocking(khairan_core::logs::copy_to_share).await.map_err(|e| e.to_string())?;
    let copy = copy.map_err(|e| said(Settings::default().lang(), &e))?;
    app.phone().share_file(&copy.to_string_lossy()).await.map_err(|e| e.to_string().into())
}

/// Shows a file attached to a note with the system's viewer, from a private copy the core removes. `false`: a program,
/// a web page or an archive, that nothing opens from here, or a file no app of the phone reads. The user may still
/// save it or send it.
#[tauri::command]
pub async fn open_attached_file<R: Runtime>(app: AppHandle<R>, id: i64) -> Result<bool, CallError> {
    let copy =
        with_core(&app, move |core| if core.memo_file_opens(id)? { core.memo_file_copy_to_open(id).map(Some) } else { Ok(None) }).await?;
    let Some(copy) = copy else { return Ok(false) };
    match app.phone().open_file(&copy.to_string_lossy()).await {
        Err(e) if e.no_app() => Ok(false),
        done => done.map(|()| true).map_err(|e| e.to_string().into()),
    }
}

/// Gives a file attached to a note to the system's share sheet, whatever it is.
#[tauri::command]
pub async fn share_attached_file<R: Runtime>(app: AppHandle<R>, id: i64) -> Result<(), CallError> {
    let copy = with_core(&app, move |core| core.memo_file_copy_to_share(id)).await?;
    app.phone().share_file(&copy.to_string_lossy()).await.map_err(|e| e.to_string().into())
}

/// Android: saves a file attached to a note where the user says. `false`: they changed their mind. The iPhone's share
/// sheet does it.
#[tauri::command]
pub async fn save_attached_file<R: Runtime>(app: AppHandle<R>, id: i64) -> Result<bool, CallError> {
    let copy = with_core(&app, move |core| core.memo_file_copy_to_share(id)).await?;
    app.phone().save_file(&copy.to_string_lossy()).await.map_err(|e| e.to_string().into())
}

/// Something confidential is on screen, or no longer is.
#[tauri::command]
pub async fn hide_in_switcher<R: Runtime>(app: AppHandle<R>, on: bool) -> Result<(), CallError> {
    app.phone().hide_in_switcher(on).await.map_err(|e| e.to_string().into())
}

/// Android: « Verrouiller Khairan ».
#[tauri::command]
pub async fn lock_on<R: Runtime>(app: AppHandle<R>) -> Result<bool, CallError> {
    app.phone().lock_on().await.map_err(|e| e.to_string().into())
}

#[tauri::command]
pub async fn set_lock<R: Runtime>(app: AppHandle<R>, on: bool) -> Result<String, CallError> {
    app.phone().set_lock(on).await.map_err(|e| e.to_string().into())
}

/// The screen stays on while a page asks for it (the first exchange).
#[tauri::command]
pub async fn keep_screen_on<R: Runtime>(app: AppHandle<R>, on: bool) -> Result<(), CallError> {
    app.phone().keep_screen_on(on).await.map_err(|e| e.to_string().into())
}

/// A widget was touched, which the page has not felt: some things of the system only open for a touch.
#[tauri::command]
pub async fn as_touched<R: Runtime>(app: AppHandle<R>) -> Result<(), CallError> {
    app.phone().as_touched().await.map_err(|e| e.to_string().into())
}

/// The recording started, was paused or stopped, a moment was marked: felt without looking.
#[tauri::command]
pub async fn feel<R: Runtime>(app: AppHandle<R>) -> Result<(), CallError> {
    app.phone().feel().await.map_err(|e| e.to_string().into())
}

/// Whether the app may reach the computers of the local network ([`khairan_phone::Phone::local_network`]).
#[tauri::command]
pub async fn local_network<R: Runtime>(app: AppHandle<R>, ask: bool) -> Result<Allowed, CallError> {
    app.phone().local_network(ask).await.map_err(|e| e.to_string().into())
}

/// Whether the app may use the microphone ([`khairan_phone::Phone::microphone`]).
#[tauri::command]
pub async fn microphone<R: Runtime>(app: AppHandle<R>, ask: bool) -> Result<Allowed, CallError> {
    app.phone().microphone(ask).await.map_err(|e| e.to_string().into())
}

/// Whether the app may send notifications ([`khairan_phone::Phone::notifications`]).
#[tauri::command]
pub async fn notifications<R: Runtime>(app: AppHandle<R>, ask: bool) -> Result<Allowed, CallError> {
    app.phone().notifications(ask).await.map_err(|e| e.to_string().into())
}

/// Sent to the page for each QR code the camera of an iPhone sees.
const CODE_SEEN: &str = "phone://code";

/// iPhone: shows the camera behind the page and reads the codes it sees (`phone://code`).
#[tauri::command]
pub async fn start_scan<R: Runtime>(app: AppHandle<R>) -> Result<Allowed, CallError> {
    let to = app.clone();
    let seen = move |text: String| {
        let _ = to.emit(CODE_SEEN, text);
    };
    app.phone().start_scan(seen).await.map_err(|e| e.to_string().into())
}

#[tauri::command]
pub async fn stop_scan<R: Runtime>(app: AppHandle<R>) -> Result<(), CallError> {
    app.phone().stop_scan().await.map_err(|e| e.to_string().into())
}

/// Android: the text of the QR code in a picture of the camera (`crate::code`).
#[tauri::command(async)]
pub fn read_code(width: usize, pixels: String) -> Option<String> {
    crate::code::read(width, &pixels)
}

/// Whether a link may leave the app: a web or mail address, never a file or another app's scheme.
fn may_open(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    ["https://", "http://", "mailto:"].iter().any(|scheme| lower.starts_with(scheme))
}

#[tauri::command]
pub async fn open_url<R: Runtime>(app: AppHandle<R>, url: String) -> Result<(), CallError> {
    if !may_open(&url) {
        return Err(String::from("unsupported address").into());
    }
    app.phone().open_url(&url).await.map_err(|e| e.to_string().into())
}

#[tauri::command]
pub async fn open_app_settings<R: Runtime>(app: AppHandle<R>) -> Result<(), CallError> {
    app.phone().open_settings().await.map_err(|e| e.to_string().into())
}

/// Reads the phone's calendar and hands it to the core: the events stay in memory, on the phone.
/// Answers the state of the permission. `ask`: only on the user's tap.
#[tauri::command]
pub async fn read_calendar<R: Runtime>(app: AppHandle<R>, ask: bool) -> Result<String, CallError> {
    let core = core(&app).await?;
    #[cfg(mobile)]
    return crate::widgets::phone::read_calendar(&app, &core, ask).await.map_err(|e| format!("{e:#}").into());
    #[cfg(not(mobile))]
    Err(format!("{}: no calendar ({ask})", core.settings().lang()).into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn phone_core() -> Core {
        crate::testing::phone()
    }

    #[test]
    fn every_allowed_command_is_one_of_the_core() {
        for cmd in ALLOWED {
            assert!(api::COMMANDS.contains(cmd), "{cmd}");
            assert_eq!(ALLOWED.iter().filter(|c| c == &cmd).count(), 1, "{cmd} is listed twice");
        }
    }

    #[test]
    fn nothing_that_belongs_to_a_computer_is_allowed() {
        // Agents, sidecar, programs, updates, folders of the computer, files written by path.
        let computer = [
            "ask",
            "ask_history",
            "assist_memo",
            "rewrite_memo",
            "regenerate_report",
            "report_now",
            "correlate",
            "check_project_actions",
            "refresh_project_status",
            "prepare_questions",
            "prepare_apply",
            "template_from_example",
            "retry_with_agent",
            "detect_agents",
            "test_agent",
            "list_connectors",
            "add_repo",
            "start_dictation",
            "list_audio_devices",
            "download_local_model",
            "check_update",
            "install_update",
            "restart_app",
            "trash_old_app",
            "link_memo_folder",
            "add_memo_file_path",
            "import_memos",
            "export_settings",
            "import_settings",
            // The calendar files and addresses of a computer (their addresses are secrets).
            "list_calendar_sources",
            "add_calendar_source",
            "remove_calendar_source",
            "pick_calendar_file",
            "install_steno_skill",
            "link_cli",
            "doctor",
        ];
        for cmd in computer {
            assert!(api::COMMANDS.contains(&cmd), "{cmd} is no longer a command: update this list");
            assert!(!ALLOWED.contains(&cmd), "{cmd}");
        }
    }

    #[tokio::test]
    async fn a_command_that_is_not_listed_never_reaches_the_core() {
        let core = phone_core();
        for cmd in ["ask", "install_update", "delete_all_data", "no_such_command"] {
            let refused = call(&core, cmd, serde_json::json!({ "text": "Bonjour" })).await.unwrap_err();
            assert!(refused.message.contains("téléphone") || refused.message.contains("phone"), "{refused:?}");
        }
    }

    #[tokio::test]
    async fn a_note_is_written_and_read_back_through_the_one_command() {
        let core = phone_core();
        let made = call(&core, "create_memo", serde_json::json!({ "title": "Affiche", "body": "Plan" })).await.unwrap();
        let list = call(&core, "list_memo_summaries", serde_json::json!({ "filter": {} })).await.unwrap();
        assert_eq!(list["memos"][0]["title"], "Affiche");
        // A change made on an older revision keeps its code: the page asks which version to keep.
        let stale = serde_json::json!({ "id": made["id"], "body": "x", "baseRevision": 999 });
        assert_eq!(call(&core, "update_memo", stale).await.unwrap_err().code, Some("memo_conflict"));
    }

    #[test]
    fn only_web_and_mail_addresses_leave_the_app() {
        for ok in ["https://example.com", "HTTP://example.com/a", "mailto:camille@example.com"] {
            assert!(may_open(ok), "{ok}");
        }
        for no in ["file:///etc/passwd", "javascript:alert(1)", "tel:112", "intent://x", "khairan://note/1", ""] {
            assert!(!may_open(no), "{no}");
        }
    }
}
