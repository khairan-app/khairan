//! Répartiteur générique de l'API de l'app (docs/contracts.md §5) : nom de commande + arguments
//! JSON (camelCase, comme Tauri) → résultat JSON. Utilisé par `steno serve` (backend HTTP des
//! tests e2e et du développement sans Tauri). L'app Tauri expose les mêmes commandes, typées.

use crate::core::{Core, MemoInput};
use crate::model::{
    ActionFilter, LinkKind, LinkRef, MeetingFilter, MemoAssistAction, MemoCursor, MemoFilter, Repo, RequestScope, TestAgentResult,
    WakeDetect, WakeText,
};
use crate::settings::Settings;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

/// Commandes du contrat (l'ordre suit docs/contracts.md §5).
pub const COMMANDS: &[&str] = &[
    "live_state",
    "start_meeting",
    "stop_meeting",
    "dismiss_call_end_notice",
    "take_stop_prompt",
    "resume_stopped_meeting",
    "retry_transcription",
    "set_aside",
    "set_live_confidential",
    "set_live_language",
    "dictation_state",
    "start_dictation",
    "stop_dictation",
    "cancel_dictation",
    "hand_over_dictation",
    "ask",
    "ask_history",
    "cancel_request",
    "recent_requests",
    "list_meetings",
    "get_meeting",
    "get_transcript",
    "get_report_version",
    "edit_report",
    "restore_report_version",
    "rename_meeting",
    "set_meeting_tags",
    "tag_meetings",
    "list_tags",
    "list_memos",
    "list_memo_summaries",
    "get_memo",
    "export_memo",
    "render_memo_copy",
    "create_memo",
    "update_memo",
    "delete_memo",
    "delete_memos",
    "list_trashed_memos",
    "restore_memo",
    "permanently_delete_memo",
    "empty_memo_trash",
    "set_memo_tags",
    "set_memo_pinned",
    "duplicate_memo",
    "get_day_note",
    "add_day_note_line",
    "list_day_notes",
    "list_meeting_notes",
    "get_day_note_around",
    "list_note_templates",
    "get_note_template",
    "save_note_template",
    "rename_note_template",
    "delete_note_template",
    "attach_memo_to_meeting",
    "move_memo",
    "move_memos",
    "list_memo_folders",
    "create_memo_folder",
    "rename_memo_folder",
    "move_memo_folder",
    "delete_memo_folder",
    "inspect_memo_sync_folder",
    "link_memo_folder",
    "unlink_memo_folder",
    "list_memo_sync_links",
    "resume_memo_sync",
    "update_renamed_wikilinks",
    "device_sync_status",
    "device_sync_set_direct",
    "device_sync_spaces",
    "device_sync_set_space",
    "device_sync_new_code",
    "device_sync_cancel_code",
    "device_sync_join",
    "device_sync_remove_device",
    "device_sync_now",
    "device_sync_waiting",
    "device_sync_held_items",
    "device_sync_answer_deletions",
    "device_sync_leave",
    "rewrite_memo",
    "accept_memo_rewrite",
    "dismiss_memo_rewrite",
    "list_memo_versions",
    "get_memo_version",
    "delete_memo_versions",
    "assist_memo",
    "dismiss_memo_assist",
    "list_memo_files",
    "list_awaited_files",
    "add_memo_file",
    "add_memo_file_path",
    "delete_memo_file",
    "save_memo_file",
    "open_memo_file",
    "save_memo_archive",
    "memo_files_usage",
    "find_link_targets",
    "resolve_links",
    "resolve_wikilinks",
    "list_backlinks",
    "get_person",
    "find_people",
    "merge_people",
    "separate_person",
    "set_confidential",
    "get_meeting_audio",
    "set_keep_audio",
    "delete_meeting",
    "preview_delete_meetings",
    "delete_meetings",
    "trash_meeting",
    "trash_meetings",
    "list_trashed_meetings",
    "restore_meeting",
    "restore_meetings",
    "permanently_delete_meeting",
    "empty_meeting_trash",
    "rename_speaker",
    "meeting_voices",
    "refuse_voice",
    "list_remembered_voices",
    "forget_voice",
    "forget_all_voices",
    "add_note",
    "update_note",
    "delete_note",
    "restore_note",
    "set_point_state",
    "carry_points",
    "undo_carry_points",
    "mark_moment",
    "list_extracts",
    "get_extract",
    "create_extract",
    "rename_extract",
    "delete_extract",
    "export_extract",
    "save_extract",
    "export_extract_file",
    "save_extract_file",
    "save_extract_audio",
    "list_chapters",
    "list_extract_suggestions",
    "keep_extract_suggestion",
    "dismiss_extract_suggestion",
    "regenerate_report",
    "correlate",
    "export_meeting",
    "export_meeting_file",
    "translate_report",
    "transcript_translation_plan",
    "translate_transcript",
    "cancel_transcript_translation",
    "transcript_translation",
    "delete_transcript_translation",
    "report_translation",
    "cancel_report_translation",
    "delete_report_translation",
    "inspect_meeting_file",
    "import_meeting_file",
    "merge_meeting_file",
    "save_meeting_file",
    "open_meeting_file",
    "take_opened_files",
    "pick_recording",
    "inspect_recording",
    "import_recording",
    "cancel_recording_import",
    "recording_import",
    "pick_transcript",
    "inspect_transcript",
    "import_transcript",
    "pick_transcript_batch",
    "inspect_transcript_batch",
    "import_transcript_batch",
    "pick_memo_import",
    "pick_memo_sync_folder",
    "inspect_memo_import",
    "import_memos",
    "preview_share_selection",
    "export_selection_archive",
    "save_selection_archive",
    "inspect_archive",
    "import_archive",
    "search",
    "list_actions",
    "set_action_status",
    "list_note_boxes",
    "tick_note_box",
    "update_action",
    "update_decision",
    "remove_action",
    "restore_action",
    "list_decisions",
    "get_settings",
    "save_settings",
    "export_settings",
    "import_settings",
    "detect_agents",
    "list_audio_devices",
    "list_models",
    "test_agent",
    "list_connectors",
    "refresh_connectors",
    "update_connector",
    "list_repos",
    "add_repo",
    "update_repo",
    "remove_repo",
    "pick_folder",
    "check_wake_word",
    "generate_variants",
    "check_variants",
    "wake_detect",
    "wake_test_record",
    "doctor",
    "delete_all_data",
    "log_ui_error",
    "get_permissions",
    "request_permission",
    "open_permission_settings",
    "complete_onboarding",
    "delete_segment",
    "edit_segment",
    "set_mic_muted",
    "save_export",
    "print_window",
    "open_main",
    "capture_window",
    "set_unsaved_changes",
    "notes_saved",
    "pause_meeting",
    "resume_meeting",
    "get_meeting_context",
    "set_meeting_context",
    "add_context_file",
    "delete_context_file",
    "list_report_templates",
    "template_from_example",
    "steno_skill_status",
    "install_steno_skill",
    "link_cli",
    "report_now",
    "retry_with_agent",
    "get_update_status",
    "check_update",
    "install_update",
    "restart_app",
    "old_app_status",
    "dismiss_old_app",
    "trash_old_app",
    "upcoming",
    "plan_meeting",
    "start_planned",
    "get_participants",
    "set_participants",
    "prepare_questions",
    "prepare_apply",
    "list_projects",
    "get_project",
    "create_project",
    "update_project",
    "set_project_archived",
    "delete_project",
    "preview_delete_projects",
    "delete_projects",
    "add_project_file",
    "delete_project_file",
    "list_project_reports",
    "set_meeting_project",
    "suggest_projects",
    "set_meetings_project",
    "dismiss_project_suggestion",
    "suggest_project",
    "set_project_settings",
    "export_project",
    "import_project",
    "preview_project_file",
    "export_project_file",
    "save_project_file",
    "import_project_file",
    "check_project_actions",
    "dismiss_action_check",
    "leave_action_open",
    "keep_action",
    "refresh_project_status",
    "apply_context_proposal",
    "dismiss_context_proposal",
    "restore_decision",
    "project_brief",
    "list_calendar_sources",
    "add_calendar_source",
    "remove_calendar_source",
    "pick_calendar_file",
    "meeting_brief",
    "link_calendar_series",
    "unlink_calendar_series",
    "export_project_markdown",
    "merge_projects",
    "agent_capabilities",
    "local_model_status",
    "download_local_model",
    "delete_local_model",
];

/// Failure of [`dispatch`]. The message is in the language of the settings; the variant tells
/// the HTTP backend which status to answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApiError {
    /// `command` is not part of the API.
    UnknownCommand { command: String, message: String },
    /// An argument is missing or invalid.
    InvalidArgument(String),
    /// The command ran and failed.
    Failed(String),
    /// The command needs an agent feature the settings leave unavailable (the local model is
    /// the main engine: it only writes summaries).
    Unavailable(String),
    /// The `.steno` file is protected by a password and none was given: the interface asks for
    /// it ([`ApiError::code`]: `password_required`).
    PasswordRequired(String),
    /// `update_memo` made on an older revision than the note's: nothing was written, the interface
    /// asks which version to keep ([`ApiError::code`]: `memo_conflict`).
    MemoConflict(String),
    /// `device_sync_set_space` given the folder of devices this computer is not linked to: the
    /// interface asks for the code of one of them ([`ApiError::code`]: `space_of_others`).
    SpaceOfOthers(String),
}

impl ApiError {
    fn message(&self) -> &str {
        match self {
            ApiError::UnknownCommand { message, .. }
            | ApiError::InvalidArgument(message)
            | ApiError::Failed(message)
            | ApiError::Unavailable(message)
            | ApiError::PasswordRequired(message)
            | ApiError::MemoConflict(message)
            | ApiError::SpaceOfOthers(message) => message,
        }
    }

    /// Stable code of the failures the interface tells apart (the message is for people, never
    /// matched): `password_required` ([`crate::share::PasswordRequired::CODE`]), `memo_conflict`
    /// ([`crate::core::MemoConflict::CODE`]) and `space_of_others` ([`crate::core::SpaceOfOthers::CODE`]).
    #[must_use]
    pub fn code(&self) -> Option<&'static str> {
        match self {
            ApiError::PasswordRequired(_) => Some(crate::share::PasswordRequired::CODE),
            ApiError::MemoConflict(_) => Some(crate::core::MemoConflict::CODE),
            ApiError::SpaceOfOthers(_) => Some(crate::core::SpaceOfOthers::CODE),
            _ => None,
        }
    }

    /// In the language of the settings and the words of the device.
    fn said_by(self, core: &Core) -> ApiError {
        let settings = core.settings();
        let tr = |m: &str| core.inner.device.says(settings.lang(), m);
        match self {
            ApiError::UnknownCommand { command, message } => ApiError::UnknownCommand { message: tr(&message), command },
            ApiError::InvalidArgument(m) => ApiError::InvalidArgument(tr(&m)),
            ApiError::Failed(m) => ApiError::Failed(tr(&m)),
            ApiError::Unavailable(m) => ApiError::Unavailable(tr(&m)),
            ApiError::PasswordRequired(m) => ApiError::PasswordRequired(tr(&m)),
            ApiError::MemoConflict(m) => ApiError::MemoConflict(tr(&m)),
            ApiError::SpaceOfOthers(m) => ApiError::SpaceOfOthers(tr(&m)),
        }
    }
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.message())
    }
}

impl std::error::Error for ApiError {}

impl From<String> for ApiError {
    fn from(message: String) -> Self {
        ApiError::Failed(message)
    }
}

impl From<&str> for ApiError {
    fn from(message: &str) -> Self {
        ApiError::Failed(message.into())
    }
}

struct Args(Value);

impl Args {
    fn get<T: DeserializeOwned>(&self, k: &str) -> Result<T, ApiError> {
        let v = self.0.get(k).cloned().unwrap_or(Value::Null);
        serde_json::from_value(v).map_err(|e| ApiError::InvalidArgument(format!("argument « {k} » invalide : {e}")))
    }
    fn opt<T: DeserializeOwned>(&self, k: &str) -> Result<Option<T>, ApiError> {
        match self.0.get(k) {
            None | Some(Value::Null) => Ok(None),
            Some(v) => serde_json::from_value(v.clone())
                .map(Some)
                .map_err(|e| ApiError::InvalidArgument(format!("argument « {k} » invalide : {e}"))),
        }
    }
    /// The fields of a note: `projectId` absent leaves the project as it is, `null` takes the note
    /// out of its project.
    fn memo_input(&self) -> Result<MemoInput, ApiError> {
        // `clearProject: true` says "no project" where a client cannot send `null` apart from
        // an absent `projectId` (the Tauri app).
        let project_id = if self.opt::<bool>("clearProject")?.unwrap_or(false) {
            Some(None)
        } else {
            match self.0.get("projectId") {
                None => None,
                Some(_) => Some(self.opt::<i64>("projectId")?),
            }
        };
        Ok(MemoInput {
            title: self.opt("title")?,
            body: self.opt("body")?,
            project_id,
            confidential: self.opt("confidential")?,
            replacing: self.opt("replacing")?.unwrap_or_default(),
        })
    }
    fn s(&self, k: &str) -> Result<String, ApiError> {
        self.get::<String>(k)
    }
    /// The ids of a bulk action (deletion, sharing): a list read with a bound
    /// (`inbound::list::bounded`: at most `MAX_BULK_IDS` and one more items kept), then refused by
    /// `check` over its limit or with an invalid id, as an invalid argument.
    fn ids<T: DeserializeOwned>(&self, k: &str, check: impl Fn(&[T]) -> anyhow::Result<Vec<T>>) -> Result<Vec<T>, ApiError> {
        let invalid = |m: String| ApiError::InvalidArgument(format!("argument « {k} » invalide : {m}"));
        let v = self.0.get(k).unwrap_or(&Value::Null);
        let items: Vec<T> = crate::inbound::list::bounded(v, crate::core::MAX_BULK_IDS).map_err(|e| invalid(e.to_string()))?;
        check(&items).map_err(|e| invalid(e.to_string()))
    }

    /// [`Args::ids`] for an optional list: `None` when `k` is absent or `null`.
    fn opt_ids<T: DeserializeOwned>(&self, k: &str, check: impl Fn(&[T]) -> anyhow::Result<Vec<T>>) -> Result<Option<Vec<T>>, ApiError> {
        match self.0.get(k) {
            None | Some(Value::Null) => Ok(None),
            Some(_) => self.ids(k, check).map(Some),
        }
    }

    /// The items a share of several takes: `meetingIds` or `projectIds`, exactly one of them, each
    /// list bounded and checked as it is read.
    fn selection(&self) -> Result<crate::share::archive::Selection, ApiError> {
        use crate::share::archive::Selection;
        let meetings = self.opt_ids("meetingIds", crate::core::checked_archive_meeting_ids)?;
        let projects = self.opt_ids("projectIds", crate::core::checked_archive_project_ids)?;
        match (meetings, projects) {
            (Some(ids), None) => Ok(Selection::Meetings(ids)),
            (None, Some(ids)) => Ok(Selection::Projects(ids)),
            _ => Err(ApiError::InvalidArgument("précisez meetingIds ou projectIds, l'un des deux".into())),
        }
    }

    /// The optional password `k`, taken out of the arguments: the copy returned is the only one
    /// left in them, and it is wiped once dropped ([`crate::share::Password`]).
    fn password(&mut self, k: &str) -> Result<Option<crate::share::Password>, ApiError> {
        match self.0.get_mut(k).map(Value::take) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(s)) => Ok(Some(crate::share::Password::new(s))),
            Some(_) => Err(ApiError::InvalidArgument(format!("argument « {k} » invalide : texte attendu"))),
        }
    }
}

fn ok<T: serde::Serialize>(v: T) -> Result<Value, ApiError> {
    serde_json::to_value(v).map_err(|e| ApiError::Failed(e.to_string()))
}

fn e(err: anyhow::Error) -> ApiError {
    if crate::core::LocalOnly::find(&err) {
        return ApiError::Unavailable(format!("{err:#}"));
    }
    if crate::share::PasswordRequired::find(&err) {
        return ApiError::PasswordRequired(format!("{err:#}"));
    }
    if crate::core::MemoConflict::find(&err) {
        return ApiError::MemoConflict(format!("{err:#}"));
    }
    if crate::core::SpaceOfOthers::find(&err) {
        return ApiError::SpaceOfOthers(format!("{err:#}"));
    }
    ApiError::Failed(format!("{err:#}"))
}

/// Runs blocking work (document parsing, child processes, directory removal) on the blocking
/// pool, off the async workers that serve the other requests.
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Result<T, ApiError> {
    tokio::task::spawn_blocking(f).await.map_err(|err| ApiError::Failed(err.to_string()))
}

/// Exécute une commande. Erreur = message dans la langue des réglages.
///
/// # Errors
///
/// [`ApiError::UnknownCommand`] for a command outside [`COMMANDS`],
/// [`ApiError::InvalidArgument`] for a missing or invalid argument, [`ApiError::Unavailable`]
/// for an agent feature the local model does not offer, [`ApiError::PasswordRequired`] for a
/// protected `.steno` file read without a password, [`ApiError::MemoConflict`] for a note changed
/// since the revision `update_memo` was made on, [`ApiError::Failed`] when the command itself
/// fails.
pub async fn dispatch(core: &Core, cmd: &str, args: Value) -> Result<Value, ApiError> {
    run(core, cmd, args).await.map_err(|err| err.said_by(core))
}

async fn run(core: &Core, cmd: &str, args: Value) -> Result<Value, ApiError> {
    let mut a = Args(if args.is_null() { json!({}) } else { args });
    let db = core.db();
    match cmd {
        "live_state" => ok(core.live_state()),
        "start_meeting" => {
            ok(core.start_meeting_in(a.opt("title")?, a.opt("inPerson")?.unwrap_or(false), a.opt("projectId")?).await.map_err(e)?)
        }
        "stop_meeting" => ok(core.stop_meeting().await.map_err(e)?),
        "dismiss_call_end_notice" => ok(core.dismiss_call_end_notice().await.map_err(e)?),
        "take_stop_prompt" => ok(core.take_stop_prompt().map_err(e)?),
        "retry_transcription" => ok(core.retry_transcription(&a.s("id")?).map_err(e)?),
        "resume_stopped_meeting" => ok(core.resume_stopped_meeting(&a.s("id")?).await.map_err(e)?),
        "set_aside" => {
            core.set_aside(a.get("on")?);
            ok(())
        }
        "set_live_confidential" => ok(core.set_live_confidential(a.get("on")?).map_err(e)?),
        "set_live_language" => ok(core.set_live_language(a.opt::<String>("language")?.as_deref()).map_err(e)?),
        "dictation_state" => ok(core.dictation_state()),
        "start_dictation" => ok(core.start_dictation(a.opt("memoId")?, a.opt("hold")?.unwrap_or(false)).await.map_err(e)?),
        "stop_dictation" => ok(core.stop_dictation().await.map_err(e)?),
        "cancel_dictation" => ok(core.cancel_dictation().await.map_err(e)?),
        "hand_over_dictation" => ok(core.hand_over_dictation(&a.s("id")?).await.map_err(e)?),
        "ask" => ok(core.ask(&a.s("query")?, a.opt::<String>("meetingId")?.as_deref(), "text").map_err(e)?),
        "ask_history" => ok(core.ask_history_in(&a.s("query")?, "text", RequestScope::asked(a.opt("projectId")?)).map_err(e)?),
        "cancel_request" => ok(core.cancel_request(&a.s("id")?).map_err(e)?),
        "recent_requests" => ok(core
            .recent_requests_page(
                a.opt::<i64>("limit")?.unwrap_or(5).clamp(1, 200),
                a.opt("projectId")?,
                a.opt::<String>("before")?.as_deref(),
            )
            .map_err(e)?),
        "list_meetings" => ok(db.list_meetings(&a.opt::<MeetingFilter>("filter")?.unwrap_or_default()).map_err(e)?),
        "get_meeting" => ok(core.meeting_detail(&a.s("id")?).map_err(e)?.ok_or("réunion introuvable")?),
        "get_transcript" => ok(db.segments(&a.s("id")?, a.opt("includePrivate")?.unwrap_or(false), true).map_err(e)?),
        "get_report_version" => ok(db.get_report_version(&a.s("id")?, a.get("version")?).map_err(e)?.ok_or("version introuvable")?),
        "edit_report" => ok(core.edit_report(&a.s("id")?, &a.s("markdown")?).map_err(e)?),
        "restore_report_version" => ok(core.restore_report_version(&a.s("id")?, a.get("version")?).map_err(e)?),
        "rename_meeting" => ok(core.rename_meeting(&a.s("id")?, &a.s("title")?).map_err(e)?),
        "set_meeting_tags" => ok(core.set_meeting_tags(&a.s("id")?, &a.get::<Vec<String>>("tags")?).map_err(e)?),
        "tag_meetings" => {
            let ids = a.ids("ids", crate::core::checked_meeting_ids)?;
            let (add, remove) = (a.opt::<Vec<String>>("add")?.unwrap_or_default(), a.opt::<Vec<String>>("remove")?.unwrap_or_default());
            ok(core.tag_meetings(&ids, &add, &remove).map_err(e)?)
        }
        "list_tags" => ok(db.list_tags(true).map_err(e)?),
        "list_memos" => ok(core.list_memos(&a.opt::<MemoFilter>("filter")?.unwrap_or_default()).map_err(e)?),
        "list_memo_summaries" => {
            let filter = a.opt::<MemoFilter>("filter")?.unwrap_or_default();
            if let Some(refusal) = crate::core::invalid_created_from(&filter) {
                return Err(ApiError::InvalidArgument(refusal.into()));
            }
            ok(core.list_memo_summaries(&filter).map_err(e)?)
        }
        "get_memo" => ok(core.memo(a.get("id")?).map_err(e)?),
        "export_memo" => ok(core.export_memo(a.get("id")?).map_err(e)?),
        "render_memo_copy" => ok(core.render_memo_copy(a.get("id")?, &a.get::<String>("body")?).map_err(e)?),
        "create_memo" => ok(core.create_memo_in(a.memo_input()?, a.opt("folderId")?, a.opt("writeId")?).map_err(e)?),
        "update_memo" => ok(core.update_memo_as(a.get("id")?, a.memo_input()?, a.opt("baseRevision")?, a.opt("writeId")?).map_err(e)?),
        "delete_memo" => ok(core.delete_memo(a.get("id")?).map_err(e)?),
        // Several notes (#1242): ids bounded and checked as they are read, one transaction.
        "delete_memos" => {
            let (c, ids) = (core.clone(), a.ids("ids", crate::core::checked_memo_ids)?);
            ok(blocking(move || c.delete_memos(&ids)).await?.map_err(e)?)
        }
        "list_trashed_memos" => ok(core.list_trashed_memos(a.opt("limit")?, a.opt("offset")?).map_err(e)?),
        "restore_memo" => ok(core.restore_memo(a.get("id")?).map_err(e)?),
        "permanently_delete_memo" => {
            let (c, id) = (core.clone(), a.get("id")?);
            ok(blocking(move || c.permanently_delete_memo(id)).await?.map_err(e)?)
        }
        "empty_memo_trash" => {
            let c = core.clone();
            ok(blocking(move || c.empty_memo_trash()).await?.map_err(e)?)
        }
        "set_memo_tags" => ok(core.set_memo_tags(a.get("id")?, &a.get::<Vec<String>>("tags")?).map_err(e)?),
        "set_memo_pinned" => ok(core.set_memo_pinned(a.get("id")?, a.get("pinned")?).map_err(e)?),
        "get_day_note" => ok(core.day_note().map_err(e)?),
        "add_day_note_line" => ok(core.add_day_note_line(&a.s("text")?, a.opt("writeId")?).map_err(e)?),
        "list_day_notes" => {
            let filter = a.opt::<MemoFilter>("filter")?.unwrap_or_default();
            let before = a.opt::<String>("before")?;
            ok(core.list_day_notes(&filter, before.as_deref(), a.opt("limit")?).map_err(e)?)
        }
        "list_meeting_notes" => {
            let filter = a.opt::<MemoFilter>("filter")?.unwrap_or_default();
            ok(core.list_meeting_notes(&filter, a.opt("after")?, a.opt("limit")?).map_err(e)?)
        }
        "get_day_note_around" => ok(core.day_note_around(a.get("id")?).map_err(e)?),
        "duplicate_memo" => ok(core.duplicate_memo(a.get("id")?).map_err(e)?),
        "list_note_templates" => ok(core.note_templates().map_err(e)?),
        "get_note_template" => ok(core.note_template(a.get("id")?).map_err(e)?),
        "save_note_template" => {
            ok(core.save_note_template(a.get("memoId")?, &a.get::<String>("name")?, a.opt("replace")?.unwrap_or(false)).map_err(e)?)
        }
        "rename_note_template" => ok(core.rename_note_template(a.get("id")?, &a.get::<String>("name")?).map_err(e)?),
        "delete_note_template" => ok(core.delete_note_template(a.get("id")?).map_err(e)?),
        "move_memo" => ok(core.move_memo(a.get("id")?, a.opt("folderId")?, a.opt("projectId")?).map_err(e)?),
        "move_memos" => {
            let (c, ids, folder, project) =
                (core.clone(), a.ids("ids", crate::core::checked_memo_ids)?, a.opt("folderId")?, a.opt("projectId")?);
            ok(blocking(move || c.move_memos(&ids, folder, project)).await?.map_err(e)?)
        }
        "list_memo_folders" => ok(core.memo_folder_tree().map_err(e)?),
        "create_memo_folder" => ok(core.create_memo_folder(&a.s("name")?, a.opt("parentId")?, a.opt("projectId")?).map_err(e)?),
        "rename_memo_folder" => ok(core.rename_memo_folder(a.get("id")?, &a.s("name")?).map_err(e)?),
        "move_memo_folder" => {
            // A folder of thousands of notes moved to another project: blocking work.
            let (c, id, parent, project, position) =
                (core.clone(), a.get("id")?, a.opt("parentId")?, a.opt("projectId")?, a.opt("position")?);
            ok(blocking(move || c.move_memo_folder(id, parent, project, position)).await?.map_err(e)?)
        }
        "delete_memo_folder" => {
            let (c, id) = (core.clone(), a.get("id")?);
            ok(blocking(move || c.delete_memo_folder(id)).await?.map_err(e)?)
        }
        "inspect_memo_sync_folder" => {
            // Walks the folder (names and sizes): blocking work.
            let (c, dir) = (core.clone(), a.s("dir")?);
            ok(blocking(move || c.inspect_memo_sync_folder(&dir)).await?.map_err(e)?)
        }
        "link_memo_folder" => {
            let (c, dir, project, folder) = (core.clone(), a.s("dir")?, a.opt("projectId")?, a.opt("folderId")?);
            ok(blocking(move || c.link_memo_folder(&dir, project, folder)).await?.map_err(e)?)
        }
        "unlink_memo_folder" => ok(core.unlink_memo_folder(a.get("id")?).map_err(e)?),
        "list_memo_sync_links" => {
            let c = core.clone();
            ok(blocking(move || c.list_memo_sync_links()).await?.map_err(e)?)
        }
        "resume_memo_sync" => {
            // Runs a pass of the folder: blocking work.
            let (c, id, deletions, apart) = (core.clone(), a.get("id")?, a.opt("deletions")?, a.opt("apart")?.unwrap_or(false));
            ok(blocking(move || c.resume_memo_sync(id, deletions, apart)).await?.map_err(e)?)
        }
        "update_renamed_wikilinks" => {
            // Changes every note that holds one: blocking work.
            let (c, id, update) = (core.clone(), a.get("id")?, a.get("update")?);
            ok(blocking(move || c.update_renamed_wikilinks(id, update)).await?.map_err(e)?)
        }
        "device_sync_status" => {
            let c = core.clone();
            ok(blocking(move || c.device_sync_status()).await?.map_err(e)?)
        }
        "device_sync_set_direct" => {
            let (c, on) = (core.clone(), a.get("on")?);
            ok(blocking(move || c.device_sync_set_direct(on)).await?.map_err(e)?)
        }
        "device_sync_spaces" => {
            let c = core.clone();
            ok(blocking(move || c.device_sync_spaces()).await?)
        }
        "device_sync_set_space" => {
            // An online drive may take long to answer.
            let (c, dir): (_, Option<String>) = (core.clone(), a.opt("dir")?);
            ok(blocking(move || c.device_sync_set_space(dir.as_deref())).await?.map_err(e)?)
        }
        "device_sync_new_code" => {
            let (c, wifi, tailscale) = (core.clone(), a.get("wifi")?, a.get("tailscale")?);
            ok(blocking(move || c.device_sync_new_code(wifi, tailscale)).await?.map_err(e)?)
        }
        "device_sync_cancel_code" => {
            let c = core.clone();
            ok(blocking(move || c.device_sync_cancel_code()).await?)
        }
        "device_sync_join" => {
            // Waits for the other computer.
            let (c, code, dir): (_, String, Option<String>) = (core.clone(), a.get("code")?, a.opt("dir")?);
            ok(blocking(move || c.device_sync_join(&code, dir.as_deref())).await?.map_err(e)?)
        }
        "device_sync_remove_device" => {
            let (c, id): (_, String) = (core.clone(), a.get("id")?);
            ok(blocking(move || c.device_sync_remove_device(&id)).await?.map_err(e)?)
        }
        "device_sync_now" => {
            let c = core.clone();
            ok(blocking(move || c.device_sync_now()).await?.map_err(e)?)
        }
        "device_sync_waiting" => {
            let c = core.clone();
            ok(blocking(move || c.device_sync_waiting()).await?.map_err(e)?)
        }
        "device_sync_held_items" => {
            let c = core.clone();
            ok(blocking(move || c.device_sync_held_items()).await?.map_err(e)?)
        }
        "device_sync_answer_deletions" => {
            let (c, delete) = (core.clone(), a.get("delete")?);
            ok(blocking(move || c.device_sync_answer_deletions(delete)).await?.map_err(e)?)
        }
        "device_sync_leave" => {
            // Tells the other devices first.
            let c = core.clone();
            ok(blocking(move || c.device_sync_leave()).await?.map_err(e)?)
        }
        "rewrite_memo" => ok(core.rewrite_memo(a.get("id")?).map_err(e)?),
        "accept_memo_rewrite" => ok(core.accept_memo_rewrite(a.get("id")?, a.opt("baseRevision")?, a.opt("writeId")?).map_err(e)?),
        "dismiss_memo_rewrite" => ok(core.dismiss_memo_rewrite(a.get("id")?).map_err(e)?),
        "list_memo_versions" => ok(core.memo_versions(a.get("id")?).map_err(e)?),
        "get_memo_version" => ok(core.memo_version(a.get("id")?, a.get("versionId")?).map_err(e)?),
        "delete_memo_versions" => ok(core.delete_memo_versions(a.get("id")?).map_err(e)?),
        "assist_memo" => ok(core
            .assist_memo(a.get("id")?, a.get::<MemoAssistAction>("action")?, a.opt("selection")?, a.opt("targetLang")?)
            .map_err(e)?),
        "dismiss_memo_assist" => ok(core.dismiss_memo_assist(a.get("id")?).map_err(e)?),
        "list_memo_files" => ok(core.list_memo_files(a.get("memoId")?).map_err(e)?),
        "list_awaited_files" => ok(core.list_awaited_files(a.get("memoId")?).map_err(e)?),
        "add_memo_file" => {
            // Decoding, hashing, extracting the text and writing the file take a while: off the runtime.
            let (c, memo_id, name, data) = (core.clone(), a.get("memoId")?, a.s("name")?, a.s("dataBase64")?);
            ok(blocking(move || c.add_memo_file(memo_id, &name, &data)).await?.map_err(e)?)
        }
        "delete_memo_file" => {
            let (c, id) = (core.clone(), a.get("id")?);
            ok(blocking(move || c.delete_memo_file(id)).await?.map_err(e)?)
        }
        "memo_files_usage" => {
            let c = core.clone();
            ok(blocking(move || c.memo_files_usage()).await?.map_err(e)?)
        }
        "find_link_targets" => {
            let kinds = a.opt::<Vec<LinkKind>>("kinds")?;
            let found =
                core.find_link_targets_for(a.opt("memoId")?, &a.s("query")?, kinds.as_deref(), a.opt("projectId")?, a.opt("limit")?);
            ok(found.map_err(e)?)
        }
        "resolve_links" => {
            // At most 500 are resolved, and one more is read for `resolve_links` to refuse the list.
            let v = a.0.get("links").unwrap_or(&Value::Null);
            let links: Vec<LinkRef> = crate::inbound::list::bounded(v, 500)
                .map_err(|m: serde_json::Error| ApiError::InvalidArgument(format!("argument « links » invalide : {m}")))?;
            ok(core.resolve_links(&links).map_err(e)?)
        }
        "resolve_wikilinks" => {
            let v = a.0.get("names").unwrap_or(&Value::Null);
            let names: Vec<String> = crate::inbound::list::bounded(v, 500)
                .map_err(|m: serde_json::Error| ApiError::InvalidArgument(format!("argument « names » invalide : {m}")))?;
            ok(core.resolve_wikilinks(a.get("memoId")?, &names).map_err(e)?)
        }
        "list_backlinks" => {
            let link = LinkRef { kind: a.get("kind")?, target: a.s("target")? };
            ok(core.list_backlinks(&link, a.opt("limit")?, a.opt::<MemoCursor>("cursor")?.as_ref()).map_err(e)?)
        }
        "get_person" => ok(core.person(&a.s("key")?).map_err(e)?),
        "find_people" => ok(core.find_people(&a.s("query")?).map_err(e)?),
        "merge_people" => ok(core.merge_people(&a.s("key")?, &a.s("other")?).map_err(e)?),
        "separate_person" => ok(core.separate_person(&a.s("key")?).map_err(e)?),
        "set_confidential" => ok(core.set_confidential(&a.s("id")?, a.get("on")?).map_err(e)?),
        "get_meeting_audio" => ok(core.meeting_audio(&a.s("id")?).map_err(e)?),
        "set_keep_audio" => ok(core.set_keep_audio(&a.s("id")?, a.get("on")?).map_err(e)?),
        // Removing folders is blocking work: what another program holds there is waited for. Bulk deletion: ids bounded and checked
        // as they are read.
        "delete_meeting" => {
            let (c, id) = (core.clone(), a.s("id")?);
            ok(blocking(move || c.delete_meeting(&id)).await?.map_err(e)?)
        }
        "preview_delete_meetings" => {
            let (c, ids) = (core.clone(), a.ids("ids", crate::core::checked_meeting_ids)?);
            ok(blocking(move || c.preview_delete_meetings(&ids)).await?.map_err(e)?)
        }
        "delete_meetings" => {
            let (c, ids) = (core.clone(), a.ids("ids", crate::core::checked_meeting_ids)?);
            ok(blocking(move || c.delete_meetings(&ids)).await?.map_err(e)?)
        }
        // The meetings' trash (#1258). Cancelling runs and removing folders is blocking work.
        "trash_meeting" => {
            let (c, id) = (core.clone(), a.s("id")?);
            ok(blocking(move || c.trash_meeting(&id)).await?.map_err(e)?)
        }
        "trash_meetings" => {
            let (c, ids) = (core.clone(), a.ids("ids", crate::core::checked_meeting_ids)?);
            ok(blocking(move || c.trash_meetings(&ids)).await?.map_err(e)?)
        }
        "list_trashed_meetings" => ok(core.list_trashed_meetings(a.opt("limit")?, a.opt("offset")?).map_err(e)?),
        "restore_meeting" => ok(core.restore_meeting(&a.s("id")?).map_err(e)?),
        "restore_meetings" => {
            let (c, ids) = (core.clone(), a.ids("ids", crate::core::checked_meeting_ids)?);
            ok(blocking(move || c.restore_meetings(&ids)).await?.map_err(e)?)
        }
        "permanently_delete_meeting" => {
            let (c, id) = (core.clone(), a.s("id")?);
            ok(blocking(move || c.permanently_delete_meeting(&id)).await?.map_err(e)?)
        }
        "empty_meeting_trash" => {
            let c = core.clone();
            ok(blocking(move || c.empty_meeting_trash()).await?.map_err(e)?)
        }
        "rename_speaker" => {
            let remember = a.opt("rememberVoice")?.unwrap_or(false);
            ok(core.rename_speaker(&a.s("meetingId")?, &a.s("label")?, &a.s("displayName")?, remember).map_err(e)?)
        }
        "meeting_voices" => ok(core.meeting_voices(&a.s("meetingId")?).map_err(e)?),
        "refuse_voice" => ok(core.refuse_voice(&a.s("meetingId")?, &a.s("label")?).map_err(e)?),
        "list_remembered_voices" => ok(core.list_remembered_voices().map_err(e)?),
        "forget_voice" => ok(core.forget_voice(&a.s("id")?).map_err(e)?),
        "forget_all_voices" => ok(core.forget_all_voices().map_err(e)?),
        "add_note" => {
            let (meeting_id, text) = (a.s("meetingId")?, a.s("text")?);
            ok(match a.opt::<i64>("before")? {
                Some(next) => core.add_note_before(&meeting_id, &text, next),
                None => core.add_note(&meeting_id, &text),
            }
            .map_err(e)?)
        }
        "attach_memo_to_meeting" => ok(core.attach_memo_to_meeting(a.get("id")?, &a.s("meetingId")?).map_err(e)?),
        "update_note" => ok(core.update_note(a.get("id")?, &a.s("text")?).map_err(e)?),
        "delete_note" => ok(core.delete_note(a.get("id")?).map_err(e)?),
        "restore_note" => ok(core
            .restore_note(&crate::model::RestoredNote {
                meeting_id: a.s("meetingId")?,
                text: a.s("text")?,
                ts: a.s("ts")?,
                at_s: a.opt("atS")?,
                kind: a.s("kind")?,
                private: a.get("private")?,
                source: a.s("source")?,
            })
            .map_err(e)?),
        "set_point_state" => ok(core.set_point_state(a.get("noteId")?, &a.s("state")?).map_err(e)?),
        "carry_points" => ok(core.carry_points(&a.s("meetingId")?, &a.s("targetId")?).map_err(e)?),
        "undo_carry_points" => {
            let carried: Vec<crate::model::CarriedPoint> =
                crate::inbound::list::bounded(a.0.get("carried").unwrap_or(&Value::Null), 500)
                    .map_err(|err| ApiError::InvalidArgument(format!("argument « carried » invalide : {err}")))?;
            if carried.iter().map(|c| c.detail_ids.len()).sum::<usize>() > 5_000 {
                return Err(ApiError::InvalidArgument("argument « carried » invalide : trop de lignes".into()));
            }
            ok(core.undo_carry_points(&carried).map_err(e)?)
        }
        "mark_moment" => ok(core.mark_moment(a.opt::<String>("meetingId")?.as_deref()).map_err(e)?),
        "list_extracts" => ok(core.list_extracts(a.opt::<String>("meetingId")?.as_deref(), a.opt("projectId")?).map_err(e)?),
        "get_extract" => ok(core.get_extract(a.get("id")?).map_err(e)?),
        "create_extract" => {
            let ids: Vec<i64> = match a.0.get("segmentIds") {
                None | Some(Value::Null) => vec![],
                Some(v) => crate::inbound::list::bounded(v, crate::db::MAX_EXTRACT_SENTENCES)
                    .map_err(|err| ApiError::InvalidArgument(format!("argument « segmentIds » invalide : {err}")))?,
            };
            let title: Option<String> = a.opt("title")?;
            ok(core.create_extract(&a.s("meetingId")?, &ids, a.opt("noteId")?, title.as_deref()).map_err(e)?)
        }
        "rename_extract" => ok(core.rename_extract(a.get("id")?, &a.opt::<String>("title")?.unwrap_or_default()).map_err(e)?),
        "delete_extract" => ok(core.delete_extract(a.get("id")?).map_err(e)?),
        "list_chapters" => ok(core.list_chapters(&a.s("meetingId")?).map_err(e)?),
        "list_extract_suggestions" => ok(core.list_extract_suggestions(&a.s("meetingId")?).map_err(e)?),
        "keep_extract_suggestion" => {
            let title: Option<String> = a.opt("title")?;
            ok(core.keep_extract_suggestion(a.get("id")?, title.as_deref()).map_err(e)?)
        }
        "dismiss_extract_suggestion" => ok(core.dismiss_extract_suggestion(a.get("id")?).map_err(e)?),
        "export_extract" => {
            let format: Option<String> = a.opt("format")?;
            ok(core.export_extract(a.get("id")?, format.as_deref().unwrap_or("txt")).map_err(e)?)
        }
        "export_extract_file" => {
            let (c, id, pw) = (core.clone(), a.get::<i64>("id")?, a.password("password")?);
            let export = move || c.export_extract_file(id, pw.as_ref().map(|p| p.as_str()));
            ok(blocking(move || export().map(|b| crate::share::encode_base64(&b))).await?.map_err(e)?)
        }
        "regenerate_report" => ok(core.regenerate_report(&a.s("id")?).map_err(e)?),
        "get_meeting_context" => ok(core.meeting_context(&a.s("id")?).map_err(e)?),
        "set_meeting_context" => {
            let template: Option<String> = a.opt("template")?;
            ok(core.set_meeting_context(&a.s("id")?, &a.s("text")?, template.as_deref()).map_err(e)?)
        }
        "add_context_file" => {
            let (c, id, name, data) = (core.clone(), a.s("id")?, a.s("name")?, a.s("data")?);
            ok(blocking(move || c.add_context_file(&id, &name, &data)).await?.map_err(e)?)
        }
        "delete_context_file" => ok(core.delete_context_file(a.get("fileId")?).map_err(e)?),
        "list_report_templates" => ok(core.report_templates()),
        "steno_skill_status" => ok(core.steno_skill_status().await),
        "install_steno_skill" => ok(core.install_steno_skill().await.map_err(e)?),
        "link_cli" => ok(core.link_cli().await.map_err(e)?),
        "template_from_example" => ok(core.template_from_example(&a.s("example")?).await.map_err(e)?),
        "report_now" => ok(core.report_now(&a.s("id")?).map_err(e)?),
        "retry_with_agent" => ok(core.retry_with_agent(&a.s("id")?, &a.s("agent")?).await.map_err(e)?),
        "get_update_status" => ok(core.update_status()),
        "upcoming" => {
            let days: Option<i64> = a.opt("days")?;
            ok(core.upcoming(days.unwrap_or(7)).await.map_err(e)?)
        }
        "plan_meeting" => {
            let event_id: Option<String> = a.opt("eventId")?;
            ok(core.plan_meeting(&a.s("title")?, &a.s("scheduledAt")?, event_id.as_deref()).map_err(e)?)
        }
        "start_planned" => {
            let in_person: Option<bool> = a.opt("inPerson")?;
            ok(core.start_planned(&a.s("id")?, in_person.unwrap_or(false)).await.map_err(e)?)
        }
        "get_participants" => ok(core.participants(&a.s("id")?).map_err(e)?),
        "set_participants" => {
            let list: Vec<crate::planning::Participant> = a.get("participants")?;
            ok(core.set_participants(&a.s("id")?, &list).map_err(e)?)
        }
        "prepare_questions" => ok(core.prepare_questions(&a.s("id")?).await.map_err(e)?),
        "prepare_apply" => {
            let answers: Vec<crate::planning::PrepAnswer> = a.get("answers")?;
            ok(core.prepare_apply(&a.s("id")?, &answers).await.map_err(e)?)
        }
        "check_update" => ok(core.check_update().await.map_err(e)?),
        "install_update" => ok(core.install_update(a.opt::<bool>("prebuilt")?.unwrap_or(false)).map_err(e)?),
        // Redémarrage : propre à l'app Tauri.
        "restart_app" => Ok(Value::Null),
        "old_app_status" => {
            let c = core.clone();
            ok(blocking(move || c.old_app_status()).await?.map_err(e)?)
        }
        "dismiss_old_app" => ok(core.dismiss_old_app(a.opt::<bool>("forever")?.unwrap_or(false)).map_err(e)?),
        // Moving to the Trash needs the app (NSFileManager): `khairan serve` refuses it.
        "trash_old_app" => {
            let c = core.clone();
            let refusal = core.inner.tr("seulement depuis l’app Khairan", "only from the Khairan app");
            ok(blocking(move || c.trash_old_app(|_| Err(anyhow::anyhow!(refusal)))).await?.map_err(e)?)
        }
        "correlate" => ok(core.correlate(&a.s("id")?).map_err(e)?),
        "export_meeting" => {
            let format: Option<String> = a.opt("format")?;
            let language: Option<String> = a.opt("language")?;
            ok(core.export_meeting_in(&a.s("id")?, format.as_deref().unwrap_or("markdown"), language.as_deref()).map_err(e)?)
        }
        "translate_report" => ok(core.translate_report(&a.s("meetingId")?, &a.s("language")?).map_err(e)?),
        "transcript_translation_plan" => ok(core.transcript_translation_plan(&a.s("meetingId")?, &a.s("language")?).map_err(e)?),
        "translate_transcript" => ok(core.translate_transcript(&a.s("meetingId")?, &a.s("language")?).map_err(e)?),
        "cancel_transcript_translation" => ok(core.cancel_transcript_translation(&a.s("meetingId")?).map_err(e)?),
        "transcript_translation" => ok(core.transcript_translation(&a.s("meetingId")?, &a.s("language")?).map_err(e)?),
        "delete_transcript_translation" => ok(core.delete_transcript_translation(&a.s("meetingId")?, &a.s("language")?).map_err(e)?),
        "report_translation" => ok(core.report_translation(&a.s("meetingId")?, &a.s("language")?).map_err(e)?),
        "cancel_report_translation" => ok(core.cancel_report_translation(&a.s("meetingId")?).map_err(e)?),
        "delete_report_translation" => ok(core.delete_report_translation(&a.s("meetingId")?, &a.s("language")?).map_err(e)?),
        // `.steno` files travel in base64; zipping, encrypting and reading them is blocking work.
        // A password is never logged, and is wiped once used (`share::Password`).
        "export_meeting_file" => {
            let (c, id, transcript, pw) = (core.clone(), a.s("id")?, a.opt("transcript")?.unwrap_or(false), a.password("password")?);
            let export = move || c.export_meeting_file(&id, transcript, pw.as_ref().map(|p| p.as_str()));
            ok(blocking(move || export().map(|b| crate::share::encode_base64(&b))).await?.map_err(e)?)
        }
        "inspect_meeting_file" => {
            let (c, data, pw) = (core.clone(), a.s("data")?, a.password("password")?);
            let inspect = move |b: Vec<u8>| c.inspect_meeting_file(&b, pw.as_ref().map(|p| p.as_str()));
            ok(blocking(move || crate::share::decode_base64(&data).and_then(inspect)).await?.map_err(e)?)
        }
        "import_meeting_file" => {
            let options = crate::share::ImportOptions {
                project_id: a.opt("projectId")?,
                confidential: a.opt("confidential")?.unwrap_or(false),
                update: a.opt("update")?.unwrap_or(false),
            };
            let (c, data, pw) = (core.clone(), a.s("data")?, a.password("password")?);
            let import = move |b: Vec<u8>| c.import_meeting_file(&b, pw.as_ref().map(|p| p.as_str()), &options);
            ok(blocking(move || crate::share::decode_base64(&data).and_then(import)).await?.map_err(e)?)
        }
        "merge_meeting_file" => {
            let (c, data, pw, target) = (core.clone(), a.s("data")?, a.password("password")?, a.s("meetingId")?);
            let merge = move |b: Vec<u8>| c.merge_meeting_file(&b, pw.as_ref().map(|p| p.as_str()), &target);
            ok(blocking(move || crate::share::decode_base64(&data).and_then(merge)).await?.map_err(e)?)
        }
        "open_meeting_file" => {
            let (c, path, pw) = (core.clone(), std::path::PathBuf::from(a.s("path")?), a.password("password")?);
            ok(blocking(move || c.open_meeting_file(&path, pw.as_ref().map(|p| p.as_str()))).await?.map_err(e)?)
        }
        // Files the OS asks the app to open: none outside the app.
        "take_opened_files" => ok(Vec::<String>::new()),
        // No file picker outside the app: the interface offers to type the path.
        "pick_recording" => ok(Value::Null),
        // No file dialog outside the app: the interface then has the path typed.
        "pick_calendar_file" => ok(Value::Null),
        "list_calendar_sources" => ok(core.calendar_sources().await.map_err(e)?),
        "add_calendar_source" => ok(core.add_calendar_source(&a.s("source")?).map_err(e)?),
        "remove_calendar_source" => ok(core.remove_calendar_source(&a.s("id")?).map_err(e)?),
        "inspect_recording" => {
            let (c, path) = (core.clone(), a.s("path")?);
            ok(blocking(move || c.inspect_recording(&path)).await?.map_err(e)?)
        }
        "import_recording" => {
            let request = crate::recording_import::RecordingImportRequest {
                path: a.s("path")?,
                title: a.opt("title")?,
                started_at: a.opt("startedAt")?,
                project_id: a.opt("projectId")?,
                confidential: a.opt("confidential")?.unwrap_or(false),
                context: a.opt("context")?,
            };
            ok(core.import_recording(&request).map_err(e)?)
        }
        "cancel_recording_import" => {
            core.cancel_recording_import(&a.s("id")?);
            ok(Value::Null)
        }
        "recording_import" => ok(core.recording_import()),
        "pick_transcript" => ok(Value::Null),
        "inspect_transcript" => {
            let (c, path) = (core.clone(), a.s("path")?);
            ok(blocking(move || c.inspect_transcript(&path)).await?.map_err(e)?)
        }
        "import_transcript" => {
            let request = crate::transcript_import::TranscriptImportRequest {
                path: a.s("path")?,
                title: a.opt("title")?,
                started_at: a.opt("startedAt")?,
                project_id: a.opt("projectId")?,
                confidential: a.opt("confidential")?.unwrap_or(false),
                context: a.opt("context")?,
            };
            let c = core.clone();
            ok(blocking(move || c.import_transcript(&request)).await?.map_err(e)?)
        }
        "pick_transcript_batch" => ok(Value::Null),
        "inspect_transcript_batch" => {
            let (c, path) = (core.clone(), a.s("path")?);
            ok(blocking(move || c.inspect_transcript_batch(&path)).await?.map_err(e)?)
        }
        "import_transcript_batch" => {
            let request = crate::transcript_batch::TranscriptBatchRequest {
                path: a.s("path")?,
                keys: a.opt("keys")?.unwrap_or_default(),
                project_id: a.opt("projectId")?,
                confidential: a.opt("confidential")?.unwrap_or(false),
            };
            let c = core.clone();
            ok(blocking(move || c.import_transcript_batch(&request)).await?.map_err(e)?)
        }
        "pick_memo_import" => ok(Value::Null),
        "pick_memo_sync_folder" => ok(Value::Null),
        "inspect_memo_import" => {
            let (c, path) = (core.clone(), a.s("path")?);
            ok(blocking(move || c.inspect_memo_import(&path)).await?.map_err(e)?)
        }
        "import_memos" => {
            let request = crate::memo_import::MemoImportRequest {
                path: a.s("path")?,
                keys: a.opt("keys")?.unwrap_or_default(),
                project_id: a.opt("projectId")?,
                folder_id: a.opt("folderId")?,
                confidential: a.opt("confidential")?.unwrap_or(false),
            };
            let c = core.clone();
            ok(blocking(move || c.import_memos(&request)).await?.map_err(e)?)
        }
        // Several meetings or projects shared at once: a `.zip` of `.steno` files, in base64 (the
        // same rules as one file: blocking work, a password wiped once used).
        "preview_share_selection" => {
            let (c, selection) = (core.clone(), a.selection()?);
            ok(blocking(move || c.preview_share_selection(&selection)).await?.map_err(e)?)
        }
        "export_selection_archive" => {
            let (c, selection, transcript, pw) =
                (core.clone(), a.selection()?, a.opt("transcript")?.unwrap_or(false), a.password("password")?);
            let export = move || c.export_selection_archive(&selection, transcript, pw.as_ref().map(|p| p.as_str()));
            ok(blocking(move || export().map(crate::share::archive::SelectionArchive::encoded)).await?.map_err(e)?)
        }
        "inspect_archive" => {
            let (c, data, pw) = (core.clone(), a.s("data")?, a.password("password")?);
            let inspect = move |b: Vec<u8>| c.inspect_archive(&b, pw.as_ref().map(|p| p.as_str()));
            ok(blocking(move || crate::share::archive::decode_base64(&data).and_then(inspect)).await?.map_err(e)?)
        }
        "import_archive" => {
            let options = crate::share::ImportOptions {
                project_id: a.opt("projectId")?,
                confidential: a.opt("confidential")?.unwrap_or(false),
                update: a.opt("update")?.unwrap_or(false),
            };
            let (c, data, pw) = (core.clone(), a.s("data")?, a.password("password")?);
            let import = move |b: Vec<u8>| c.import_archive(&b, pw.as_ref().map(|p| p.as_str()), &options);
            ok(blocking(move || crate::share::archive::decode_base64(&data).and_then(import)).await?.map_err(e)?)
        }
        // Save dialog, printing and showing the main window: app only (the web UI downloads
        // the file, calls `window.print()` or navigates by itself). An extract's audio is never
        // sent through the API (D-004): only the app's "Save as…" window writes it.
        // Attachments: a dropped file's path, the "Save as…" window and the system's default app
        // are the app's; the web UI uploads with `add_memo_file` and downloads from
        // `/api/files/<id>`.
        "add_memo_file_path" | "save_memo_file" | "open_memo_file" | "save_memo_archive" => ok(Value::Null),
        "save_export"
        | "save_meeting_file"
        | "save_selection_archive"
        | "save_extract"
        | "save_extract_file"
        | "save_extract_audio"
        | "print_window"
        | "open_main"
        | "capture_window"
        | "set_unsaved_changes"
        | "notes_saved" => ok(Value::Null),
        "search" => ok(db.search_filtered(&a.s("query")?, 100, a.opt("projectId")?, a.opt::<String>("tag")?.as_deref()).map_err(e)?),
        "list_actions" => ok(core.list_actions(&a.opt::<ActionFilter>("filter")?.unwrap_or_default()).map_err(e)?),
        "set_action_status" => {
            let st = a.s("status")?;
            if st != "open" && st != "done" {
                return Err(ApiError::InvalidArgument("statut inconnu".into()));
            }
            ok(db.set_action_status(a.get("id")?, &st).map_err(e)?)
        }
        // The checkboxes written in notes (#1324).
        "list_note_boxes" => ok(core.list_note_boxes(&a.opt("filter")?.unwrap_or_default()).map_err(e)?),
        "tick_note_box" => {
            let (id, revision, line, text): (i64, i64, u32, String) = (a.get("id")?, a.get("revision")?, a.get("line")?, a.get("text")?);
            ok(core.tick_note_box(id, revision, line, &text, a.get("done")?, a.opt("writeId")?).map_err(e)?)
        }
        "update_action" => {
            let (text, owner, due): (Option<String>, Option<String>, Option<String>) = (a.opt("text")?, a.opt("owner")?, a.opt("due")?);
            ok(core.update_action(a.get("id")?, text.as_deref(), owner.as_deref(), due.as_deref()).map_err(e)?)
        }
        "update_decision" => ok(core.update_decision(a.get("id")?, &a.s("text")?).map_err(e)?),
        "remove_action" => ok(core.remove_action(a.get("id")?).map_err(e)?),
        "restore_action" => ok(core.restore_action(a.get("id")?).map_err(e)?),
        "list_decisions" => ok(db.list_decisions(a.opt::<String>("since")?.as_deref(), a.opt("projectId")?).map_err(e)?),
        "list_projects" => ok(core.list_projects(a.opt("includeArchived")?.unwrap_or(false)).map_err(e)?),
        "get_project" => ok(core.project_detail(a.get("id")?).map_err(e)?),
        "create_project" => ok(core.create_project(&a.s("name")?).map_err(e)?),
        "update_project" => {
            let template: Option<String> = a.opt("template")?;
            let language: Option<String> = a.opt("language")?;
            let context: Option<String> = a.opt("context")?;
            ok(core.update_project(a.get("id")?, &a.s("name")?, context.as_deref(), template.as_deref(), language.as_deref()).map_err(e)?)
        }
        "set_project_archived" => ok(core.set_project_archived(a.get("id")?, a.get("on")?).map_err(e)?),
        "delete_project" => {
            let (c, id) = (core.clone(), a.get("id")?);
            let (with, trash) = (a.opt("deleteMeetings")?.unwrap_or(false), a.opt("trashMeetings")?.unwrap_or(false));
            ok(blocking(move || c.delete_project_with(id, with, trash)).await?.map_err(e)?)
        }
        "preview_delete_projects" => {
            let (c, ids, with) = (core.clone(), a.ids("ids", crate::core::checked_project_ids)?, a.opt("deleteMeetings")?.unwrap_or(false));
            ok(blocking(move || c.preview_delete_projects(&ids, with)).await?.map_err(e)?)
        }
        "delete_projects" => {
            let (c, ids, with) = (core.clone(), a.ids("ids", crate::core::checked_project_ids)?, a.opt("deleteMeetings")?.unwrap_or(false));
            let trash = a.opt("trashMeetings")?.unwrap_or(false);
            ok(blocking(move || c.delete_projects_with(&ids, with, trash)).await?.map_err(e)?)
        }
        "add_project_file" => {
            let (c, id, name, data) = (core.clone(), a.get::<i64>("id")?, a.s("name")?, a.s("data")?);
            ok(blocking(move || c.add_project_file(id, &name, &data)).await?.map_err(e)?)
        }
        "delete_project_file" => ok(core.delete_project_file(a.get("fileId")?).map_err(e)?),
        "list_project_reports" => ok(core.project_reports(a.get("id")?).map_err(e)?),
        "set_meeting_project" => ok(core.set_meeting_project(&a.s("meetingId")?, a.opt("projectId")?).map_err(e)?),
        "suggest_projects" => ok(core.suggest_projects().map_err(e)?),
        "set_meetings_project" => {
            let ids: Vec<String> = a.get("meetingIds")?;
            ok(core.set_meetings_project(&ids, a.opt("projectId")?).map_err(e)?)
        }
        "set_project_settings" => {
            let s: crate::model::ProjectSettings = a.get("settings")?;
            ok(core.set_project_settings(a.get("id")?, &s).map_err(e)?)
        }
        "export_project" => ok(core.export_project(a.get("id")?).map_err(e)?),
        "import_project" => ok(core.import_project(&a.s("toml")?).map_err(e)?),
        // A project as a `.steno` file: the same rules as a meeting's (base64, blocking work, a
        // password wiped once used); its file is opened with `inspect_meeting_file` /
        // `open_meeting_file`, whatever its kind.
        "preview_project_file" => ok(core.preview_project_file(a.get("id")?).map_err(e)?),
        "export_project_file" => {
            let (c, id, transcript, pw) =
                (core.clone(), a.get::<i64>("id")?, a.opt("transcript")?.unwrap_or(false), a.password("password")?);
            let export = move || c.export_project_file(id, transcript, pw.as_ref().map(|p| p.as_str()));
            ok(blocking(move || export().map(crate::share::ProjectFileExport::encoded)).await?.map_err(e)?)
        }
        // The save window: app only (the web UI downloads the file).
        "save_project_file" => ok(Value::Null),
        "import_project_file" => {
            let options = crate::share::ProjectImportOptions {
                target: a.opt("projectId")?.map_or(crate::share::ProjectTarget::New, crate::share::ProjectTarget::Existing),
                confidential: a.opt("confidential")?.unwrap_or(false),
                update: a.opt("update")?.unwrap_or(false),
            };
            let (c, data, pw) = (core.clone(), a.s("data")?, a.password("password")?);
            let import = move |b: Vec<u8>| c.import_project_file(&b, pw.as_ref().map(|p| p.as_str()), &options);
            ok(blocking(move || crate::share::decode_base64(&data).and_then(import)).await?.map_err(e)?)
        }
        "check_project_actions" => ok(core.check_project_actions(a.get("id")?).map_err(e)?),
        "dismiss_action_check" => ok(core.dismiss_action_check(a.get("id")?).map_err(e)?),
        "leave_action_open" => ok(core.leave_action_open(a.get("id")?).map_err(e)?),
        "keep_action" => ok(core.keep_action(a.get("id")?).map_err(e)?),
        "refresh_project_status" => ok(core.refresh_project_status(a.get("id")?).map_err(e)?),
        "apply_context_proposal" => ok(core.apply_context_proposal(a.get("id")?, a.opt::<String>("proposal")?.as_deref()).map_err(e)?),
        "dismiss_context_proposal" => ok(core.dismiss_context_proposal(a.get("id")?).map_err(e)?),
        "restore_decision" => ok(core.restore_decision(a.get("id")?).map_err(e)?),
        "merge_projects" => ok(core.merge_projects(a.get("from")?, a.get("into")?).map_err(e)?),
        "export_project_markdown" => ok(core.export_project_markdown(a.get("id")?).map_err(e)?),
        "link_calendar_series" => ok(core.link_calendar_series(&a.s("meetingId")?, a.get("link")?).map_err(e)?),
        "unlink_calendar_series" => ok(core.unlink_calendar_series(&a.s("series")?).map_err(e)?),
        "meeting_brief" => {
            ok(core.meeting_brief(a.opt::<String>("meetingId")?.as_deref(), a.opt::<String>("eventId")?.as_deref()).map_err(e)?)
        }
        "project_brief" => ok(core.project_brief(a.get("id")?, a.opt::<String>("meetingId")?.as_deref()).map_err(e)?),
        "suggest_project" => {
            let (title, meeting_id): (Option<String>, Option<String>) = (a.opt("title")?, a.opt("meetingId")?);
            ok(core.suggest_project(title.as_deref(), meeting_id.as_deref()).map_err(e)?)
        }
        "dismiss_project_suggestion" => ok(core.dismiss_project_suggestion(&a.s("key")?).map_err(e)?),
        "get_settings" => ok(core.settings()),
        "save_settings" => ok(core.save_settings(a.get::<Settings>("settings")?).map_err(e)?),
        "export_settings" => ok(core.export_settings().map_err(e)?),
        "import_settings" => ok(core.import_settings(&a.s("toml")?).map_err(e)?),
        "detect_agents" => ok(core.detect_agents().await),
        "list_audio_devices" => ok(core.audio_devices()),
        "list_models" => ok(core.list_models(&a.s("provider")?).await.map_err(e)?),
        "test_agent" => {
            let (passed, message, duration_ms) =
                core.test_agent_with(&a.s("provider")?, a.opt("model")?, a.opt("effort")?).await.map_err(e)?;
            ok(TestAgentResult { ok: passed, message, duration_ms })
        }
        "list_connectors" => ok(core.list_connectors().map_err(e)?),
        "refresh_connectors" => ok(core.refresh_connectors().await.map_err(e)?),
        "update_connector" => ok(db.update_connector(a.get("id")?, a.get("useLive")?, a.get("useCorrelation")?).map_err(e)?),
        "list_repos" => ok(db.list_repos().map_err(e)?),
        "add_repo" => {
            let path = a.s("path")?;
            let p = std::path::Path::new(&path);
            if !p.is_dir() {
                return Err(ApiError::InvalidArgument(format!("dossier introuvable : {path}")));
            }
            let abs = crate::paths::real_path(p).map_err(|x| x.to_string())?;
            let path = abs.display().to_string();
            // An explicit label renames a folder already listed; without one, its label stays (#479).
            let repo = match a.opt::<String>("label")?.filter(|l| !l.trim().is_empty()) {
                Some(label) => db.add_repo(&path, &label),
                None => db.add_repo_keeping_label(&path, &abs.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()),
            };
            ok(repo.map_err(e)?)
        }
        "update_repo" => ok(db.update_repo(&a.get::<Repo>("repo")?).map_err(e)?),
        "remove_repo" => ok(db.remove_repo(a.get("id")?).map_err(e)?),
        // Pas de sélecteur de dossier hors de l'app : l'interface propose la saisie du chemin.
        "pick_folder" => ok(Value::Null),
        "check_wake_word" => ok(core.check_wake_word(&a.s("word")?, a.opt("strict")?.unwrap_or(false)).map_err(e)?),
        "generate_variants" => ok(core.generate_variants(&a.s("word")?)),
        "check_variants" => ok(core.check_variants(&a.s("word")?, &a.get::<Vec<String>>("variants")?)),
        "wake_detect" => ok(WakeDetect::new(core.wake_detect(&a.s("text")?).map(|d| (d.intent, d.query)))),
        "wake_test_record" => {
            let text = core.wake_test_record(a.opt("seconds")?.unwrap_or(5)).await.map_err(e)?;
            ok(WakeText { text })
        }
        "doctor" => ok(crate::doctor::run(core, false).await),
        "delete_all_data" => {
            let c = core.clone();
            ok(blocking(move || c.delete_all_data()).await?.map_err(e)?)
        }
        "get_permissions" => {
            let c = core.clone();
            ok(blocking(move || c.permissions()).await?)
        }
        "request_permission" => ok(core.request_permission(&a.get::<String>("kind")?).map_err(e)?),
        "open_permission_settings" => ok(core.open_permission_settings(&a.get::<String>("kind")?).map_err(e)?),
        "complete_onboarding" => ok(core.complete_onboarding().map_err(e)?),
        "pause_meeting" => ok(core.pause_meeting(true).map_err(e)?),
        "resume_meeting" => ok(core.pause_meeting(false).map_err(e)?),
        "set_mic_muted" => {
            core.set_mic_muted(a.get("on")?);
            ok(())
        }
        "delete_segment" => ok(core.delete_segment(a.get::<i64>("id")?).map_err(e)?),
        "edit_segment" => ok(core.edit_segment(a.get::<i64>("id")?, a.opt::<String>("text")?.as_deref()).map_err(e)?),
        "agent_capabilities" => ok(core.agent_capabilities()),
        "local_model_status" => {
            let c = core.clone();
            ok(blocking(move || c.local_model_status()).await?)
        }
        "download_local_model" => ok(core.download_local_model(&a.s("id")?).map_err(e)?),
        "delete_local_model" => ok(core.delete_local_model(&a.s("id")?).map_err(e)?),
        "log_ui_error" => {
            crate::core::log_ui_error(&a.s("message").unwrap_or_default());
            ok(())
        }
        other => Err(ApiError::UnknownCommand { command: other.into(), message: format!("commande inconnue : {other}") }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Commands the contract test checks by name without running them: they touch the system, the
    /// user's agents or the network, which a test suite must not need (#198).
    const NOT_RUN_BY_TESTS: &[&str] = &[
        "delete_all_data",
        "start_meeting",
        "stop_meeting",
        "wake_test_record",
        "detect_agents",
        "doctor",
        "refresh_connectors",
        "test_agent",
        "list_models",
        // Download (network) or delete a model file.
        "download_local_model",
        "delete_local_model",
        // Écrivent dans la configuration des agents de l'utilisateur.
        "install_steno_skill",
        "steno_skill_status",
        // Writes ~/.local/bin/khairan.
        "link_cli",
        // Write the calendars of Settings (calendars.txt on Windows, calendars-added.txt on Linux).
        "add_calendar_source",
        "remove_calendar_source",
        // Asks GitHub for the latest release (curl, up to 20 s offline).
        "check_update",
        // Read, link, write or move files of a folder on disk.
        "inspect_memo_sync_folder",
        "link_memo_folder",
        "unlink_memo_folder",
        "resume_memo_sync",
        "update_renamed_wikilinks",
        "device_sync_set_direct",
        // Looks at the user's own folders.
        "device_sync_spaces",
        "device_sync_set_space",
        "device_sync_new_code",
        "device_sync_join",
        "device_sync_remove_device",
        "device_sync_now",
        "device_sync_waiting",
        "device_sync_held_items",
        "device_sync_answer_deletions",
        "device_sync_leave",
    ];

    /// Every command the contract test skips is still a command: a renamed one is not silently
    /// run, or left out, by mistake.
    #[test]
    fn commands_not_run_by_tests_exist() {
        for c in NOT_RUN_BY_TESTS {
            assert!(COMMANDS.contains(c), "{c} is not a command");
        }
    }

    /// Command names of the "Commands" table of docs/contracts.md §5: the backticked name in
    /// the first cell of each row, from `### Commands` to the next heading.
    fn contract_commands(contract: &str) -> Vec<&str> {
        contract
            .lines()
            .skip_while(|l| l.trim() != "### Commands")
            .skip(1)
            .take_while(|l| !l.starts_with('#'))
            .filter_map(|l| l.strip_prefix("| `"))
            .filter_map(|l| l.split_once('`').map(|(name, _)| name))
            .collect()
    }

    /// The §5 table lists exactly the dispatcher's commands (#178): a row lost in a merge, or
    /// left behind for a renamed or removed command, fails. A name quoted elsewhere in the
    /// contract does not count.
    #[test]
    fn contract_table_lists_exactly_the_commands() {
        let table = contract_commands(include_str!("../../../docs/contracts.md"));
        let mut listed = table.clone();
        listed.sort_unstable();
        let before = listed.len();
        listed.dedup();
        assert_eq!(listed.len(), before, "a command has two rows in docs/contracts.md §5: {table:?}");
        let mut known = COMMANDS.to_vec();
        known.sort_unstable();
        let missing: Vec<_> = known.iter().filter(|c| !listed.contains(c)).collect();
        let stale: Vec<_> = listed.iter().filter(|c| !known.contains(c)).collect();
        assert!(
            missing.is_empty() && stale.is_empty(),
            "docs/contracts.md §5 — missing rows: {missing:?}; rows for unknown commands: {stale:?}"
        );
    }

    #[test]
    fn contract_commands_reads_only_the_table() {
        let doc = "## 5\n`quoted_elsewhere`\n### Commands\n\n| Command | Arguments | Returns |\n|---|---|---|\n| `first` | — | `null` |\n| `second` | `id` | `Meeting` |\n\n### Events\n| `event_row` | — | — |\n";
        assert_eq!(contract_commands(doc), ["first", "second"]);
    }

    #[tokio::test]
    async fn toutes_les_commandes_du_contrat_sont_connues() {
        let core = Core::new(crate::Db::open_in_memory().unwrap(), Default::default()).unwrap();
        // The contract lists each command (`contract_table_lists_exactly_the_commands`); the
        // dispatcher must know each of them.
        for c in COMMANDS {
            // Arguments vides : erreur d'argument possible, mais jamais « commande inconnue ».
            if NOT_RUN_BY_TESTS.contains(c) {
                continue;
            }
            if let Err(m) = dispatch(&core, c, json!({})).await {
                assert!(!matches!(m, ApiError::UnknownCommand { .. }), "{c} : {m}");
                let m = m.to_string();
                assert!(!m.contains("commande inconnue") && !m.contains("unknown command"), "{c} : {m}");
            }
        }
        let unknown = dispatch(&core, "nope", json!({})).await.unwrap_err();
        assert!(matches!(&unknown, ApiError::UnknownCommand { command, .. } if command == "nope"), "{unknown}");
        let unknown = unknown.to_string();
        assert!(unknown.contains("inconnue") || unknown.contains("unknown command"), "{unknown}");
        let s = dispatch(&core, "get_settings", Value::Null).await.unwrap();
        assert_eq!(s["voice"]["wake_word"], "Khairan");
        let d = dispatch(&core, "wake_detect", json!({"text": "Khairan, arrête l'écoute"})).await.unwrap();
        assert_eq!(d["intent"], "stop");
    }

    /// The two reference commands answer with the model's field names, and an unknown kind or a
    /// list of 501 references is refused.
    #[tokio::test]
    async fn link_commands_answer_with_the_wire_shape_and_refuse_bad_input() {
        let core = Core::new(crate::Db::open_in_memory().unwrap(), Default::default()).unwrap();
        core.db()
            .insert_meeting(&crate::model::Meeting {
                id: "20260312-1000-budget".into(),
                title: Some("Point budget Cygne".into()),
                title_source: Some("user".into()),
                started_at: "2026-03-12T10:00:00+01:00".into(),
                ended_at: None,
                status: "done".into(),
                confidential: false,
                agent_provider: None,
                agent_session_id: None,
                correlation: None,
                call_app: None,
                project_id: None,
            })
            .unwrap();
        let found = dispatch(&core, "find_link_targets", json!({ "query": "budget cyg", "kinds": ["meeting"], "limit": 5 })).await.unwrap();
        assert_eq!(found[0]["kind"], "meeting");
        assert_eq!(found[0]["title"], "Point budget Cygne");
        assert_eq!(found[0]["project_id"], Value::Null);
        assert_eq!(found[0]["confidential"], false);

        let links = json!([
            { "kind": "meeting", "target": "20260312-1000-budget" },
            { "kind": "action", "target": "20260312-1000-budget/7" },
            { "kind": "meeting", "target": "20260101-0900-absent" },
        ]);
        let resolved = dispatch(&core, "resolve_links", json!({ "links": links })).await.unwrap();
        let status: Vec<&str> = resolved.as_array().unwrap().iter().map(|r| r["status"].as_str().unwrap()).collect();
        assert_eq!(status, ["found", "not_in_report", "deleted"]);
        assert_eq!(resolved[0]["meeting_id"], "20260312-1000-budget");

        let err = dispatch(&core, "find_link_targets", json!({ "query": "x", "kinds": ["planet"] })).await.unwrap_err();
        assert!(err.to_string().contains("argument « kinds » invalide"), "{err}");
        let many: Vec<Value> = (0..501).map(|i| json!({ "kind": "note", "target": i.to_string() })).collect();
        let err = dispatch(&core, "resolve_links", json!({ "links": many })).await.unwrap_err();
        assert!(err.to_string().contains("trop de références à la fois"), "{err}");
        let ok: Vec<Value> = (0..500).map(|i| json!({ "kind": "note", "target": (i + 1).to_string() })).collect();
        assert_eq!(dispatch(&core, "resolve_links", json!({ "links": ok })).await.unwrap().as_array().map(Vec::len), Some(500));
    }

    /// `list_backlinks` pages with the `next` it gave as `cursor`, and refuses an invalid target.
    #[tokio::test]
    async fn list_backlinks_pages_with_its_cursor() {
        let core = Core::new(crate::Db::open_in_memory().unwrap(), Default::default()).unwrap();
        let plan = dispatch(&core, "create_memo", json!({ "title": "Plan", "body": "Trois écrans" })).await.unwrap();
        for i in 0..3 {
            let body = format!("Voir [Plan](steno:note/{})", plan["id"]);
            dispatch(&core, "create_memo", json!({ "title": format!("Suivi {i}"), "body": body })).await.unwrap();
        }
        let target = plan["id"].to_string();
        let first = dispatch(&core, "list_backlinks", json!({ "kind": "note", "target": target, "limit": 2 })).await.unwrap();
        assert_eq!((first["total"].clone(), first["backlinks"].as_array().map(Vec::len)), (json!(3), Some(2)));
        assert_eq!(
            (first["backlinks"][0]["title"].clone(), first["backlinks"][0]["snippet"].clone()),
            (json!("Suivi 2"), json!("Voir Plan"))
        );
        let next = first["next"].clone();
        let rest =
            dispatch(&core, "list_backlinks", json!({ "kind": "note", "target": target, "limit": 2, "cursor": next })).await.unwrap();
        assert_eq!(rest["backlinks"][0]["title"], "Suivi 0");
        assert_eq!(rest["next"], Value::Null);
        let err = dispatch(&core, "list_backlinks", json!({ "kind": "note", "target": "x" })).await.unwrap_err();
        assert!(err.to_string().contains("référence invalide"), "{err}");
    }

    /// A note's `projectId`: absent leaves the project, `null` takes the note out of it.
    #[tokio::test]
    async fn a_memo_project_is_left_alone_when_absent_and_removed_when_null() {
        let core = Core::new(crate::Db::open_in_memory().unwrap(), Default::default()).unwrap();
        let project = core.db().insert_project("Hublot").unwrap();
        let m = dispatch(&core, "create_memo", json!({ "title": "Idée", "projectId": project })).await.unwrap();
        assert_eq!(m["project_id"], project);
        let m = dispatch(&core, "update_memo", json!({ "id": m["id"], "body": "Trois écrans" })).await.unwrap();
        assert_eq!((m["project_id"].clone(), m["first_line"].clone()), (json!(project), json!("Trois écrans")));
        let m = dispatch(&core, "update_memo", json!({ "id": m["id"], "projectId": null })).await.unwrap();
        assert_eq!(m["project_id"], Value::Null);
        let listed = dispatch(&core, "list_memos", json!({ "filter": { "noProject": true } })).await.unwrap();
        assert_eq!(listed.as_array().map(Vec::len), Some(1));
    }

    /// `create_memo` takes an optional `writeId`, given back in the `steno://memos` of the new note
    /// (#1155), as `update_memo` does.
    #[tokio::test]
    async fn create_memo_gives_its_write_id_back() {
        let core = Core::new(crate::Db::open_in_memory().unwrap(), Default::default()).unwrap();
        let mut rx = core.subscribe();
        let write_id = |rx: &mut tokio::sync::broadcast::Receiver<crate::events::CoreEvent>| {
            let mut ids = Vec::new();
            while let Ok(ev) = rx.try_recv() {
                if let Some(("steno://memos", wire)) = ev.to_wire() {
                    ids.push(wire["write_id"].clone());
                }
            }
            ids
        };
        dispatch(&core, "create_memo", json!({ "title": "Idée", "writeId": 7 })).await.unwrap();
        assert_eq!(write_id(&mut rx), [json!(7)]);
        dispatch(&core, "create_memo", json!({ "title": "Idée" })).await.unwrap();
        assert_eq!(write_id(&mut rx), [Value::Null]);
    }

    /// `update_memo` answers with the note's summary: its first line, never its body.
    #[tokio::test]
    async fn update_memo_returns_a_summary_without_body() {
        let core = Core::new(crate::Db::open_in_memory().unwrap(), Default::default()).unwrap();
        let m = dispatch(&core, "create_memo", json!({ "title": "Idée", "body": "Trois écrans" })).await.unwrap();
        let up = dispatch(&core, "update_memo", json!({ "id": m["id"], "body": "Deux salles\nUn tableau" })).await.unwrap();
        assert!(up.get("body").is_none(), "{up}");
        assert_eq!((up["first_line"].clone(), up["excerpt"].clone()), (json!("Deux salles"), json!("Un tableau")));
        assert_eq!((up["id"].clone(), up["title"].clone()), (m["id"].clone(), json!("Idée")));
    }

    /// `list_memo_summaries` pages summaries: no body on the wire.
    #[tokio::test]
    async fn list_memo_summaries_sends_pages_without_bodies() {
        let core = Core::new(crate::Db::open_in_memory().unwrap(), Default::default()).unwrap();
        for title in ["Idée", "Budget"] {
            dispatch(&core, "create_memo", json!({ "title": title, "body": "Trois écrans" })).await.unwrap();
        }
        let page = dispatch(&core, "list_memo_summaries", json!({ "filter": { "limit": 1 } })).await.unwrap();
        let keys: Vec<&str> = page.as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(keys, ["memos", "next", "total"]);
        assert_eq!(page["total"], 2);
        assert!(page["memos"][0].get("body").is_none(), "{page}");
        assert_eq!(page["memos"][0]["first_line"], "Trois écrans");
        let next = dispatch(&core, "list_memo_summaries", json!({ "filter": { "limit": 1, "after": page["next"] } })).await.unwrap();
        assert_ne!(next["memos"][0]["id"], page["memos"][0]["id"]);
        assert_eq!(next["next"], Value::Null);
        assert_eq!(dispatch(&core, "list_memo_summaries", json!({})).await.unwrap()["total"], 2);
    }

    /// `clearProject: true` takes a note out of its project like `projectId: null`; `false` leaves it.
    #[tokio::test]
    async fn clear_project_removes_a_memo_project() {
        let core = Core::new(crate::Db::open_in_memory().unwrap(), Default::default()).unwrap();
        let project = core.db().insert_project("Hublot").unwrap();
        let m = dispatch(&core, "create_memo", json!({ "title": "Idée", "projectId": project })).await.unwrap();
        let m = dispatch(&core, "update_memo", json!({ "id": m["id"], "clearProject": false })).await.unwrap();
        assert_eq!(m["project_id"], project);
        let m = dispatch(&core, "update_memo", json!({ "id": m["id"], "clearProject": true })).await.unwrap();
        assert_eq!(m["project_id"], Value::Null);
    }

    /// Saving settings notifies every window (`steno://settings`): the menu bar panel and the
    /// native menu follow the language, wake word and shortcuts.
    #[tokio::test]
    async fn saving_settings_broadcasts_steno_settings() {
        let core = Core::new(crate::Db::open_in_memory().unwrap(), Default::default()).unwrap();
        let mut rx = core.subscribe();
        let mut s = core.settings();
        s.voice.wake_word = "Greffier".into();
        dispatch(&core, "save_settings", json!({ "settings": s })).await.unwrap();
        loop {
            let ev = rx.try_recv().expect("steno://settings event expected");
            if let Some(("steno://settings", payload)) = ev.to_wire() {
                assert_eq!(payload["voice"]["wake_word"], "Greffier");
                break;
            }
        }
    }

    /// `add_repo` on a folder already listed returns the same entry with the label the user gave
    /// it, not the folder name again (issue #479); a label passed explicitly still renames it.
    #[tokio::test]
    async fn adding_a_listed_folder_keeps_its_label() {
        let core = Core::new(crate::Db::open_in_memory().unwrap(), Default::default()).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let web = dir.path().join("web");
        std::fs::create_dir(&web).unwrap();
        let path = web.display().to_string();
        let mut first = dispatch(&core, "add_repo", json!({ "path": path })).await.unwrap();
        assert_eq!(first["label"], "web");
        assert!(!first["path"].as_str().unwrap().contains('?'), "the path is shown, and given to the agent: {}", first["path"]);
        first["label"] = "Mon front".into();
        dispatch(&core, "update_repo", json!({ "repo": first })).await.unwrap();
        for args in [json!({ "path": path }), json!({ "path": path, "label": "  " })] {
            let again = dispatch(&core, "add_repo", args).await.unwrap();
            assert_eq!((&again["id"], &again["label"]), (&first["id"], &json!("Mon front")));
        }
        let renamed = dispatch(&core, "add_repo", json!({ "path": path, "label": "Portail" })).await.unwrap();
        assert_eq!((&renamed["id"], &renamed["label"]), (&first["id"], &json!("Portail")));
        assert_eq!(dispatch(&core, "list_repos", Value::Null).await.unwrap().as_array().map(Vec::len), Some(1));
    }

    /// With the local AI as the main engine, every agent feature is refused by the core itself,
    /// with a typed error (`Unavailable`, HTTP 409) in the interface language; notes and the
    /// summaries' own commands still work.
    #[tokio::test]
    async fn agent_features_are_refused_with_the_local_ai_alone() {
        let core = Core::new(crate::Db::open_in_memory().unwrap(), Default::default()).unwrap();
        let mut s = core.settings();
        s.agent.provider = "local".into();
        s.profile.language = "en".into();
        core.save_settings(s).unwrap();
        let caps = dispatch(&core, "agent_capabilities", Value::Null).await.unwrap();
        assert_eq!((caps["local_only"].as_bool(), caps["agent_features"].as_bool()), (Some(true), Some(false)));
        for (cmd, args) in [
            ("ask", json!({ "query": "où en est APP-12 ?" })),
            ("ask", json!({ "query": "vérifie que la MR est fusionnée" })),
            ("ask_history", json!({ "query": "qu'a-t-on décidé ?" })),
            ("ask_history", json!({ "query": "qu'a-t-on décidé ?", "projectId": 1 })),
            ("correlate", json!({ "id": "m1" })),
            ("check_project_actions", json!({ "id": 1 })),
            ("refresh_project_status", json!({ "id": 1 })),
            ("prepare_questions", json!({ "id": "m1" })),
            ("prepare_apply", json!({ "id": "m1", "answers": [] })),
            ("template_from_example", json!({ "example": "x".repeat(60) })),
        ] {
            let err = dispatch(&core, cmd, args).await.unwrap_err();
            assert!(matches!(&err, ApiError::Unavailable(m) if m.starts_with("unavailable with the local AI")), "{cmd}: {err:?}");
        }
        // Not an agent feature: stopping, cancelling, reading.
        assert!(dispatch(&core, "ask", json!({ "query": "annule" })).await.is_ok());
        assert!(dispatch(&core, "local_model_status", Value::Null).await.is_ok());
        // A cloud agent for questions and searches: nothing is refused any more.
        let mut s = core.settings();
        s.agent.tiers.quick.agent = "codex".into();
        s.agent.tiers.search.agent = "codex".into();
        core.save_settings(s).unwrap();
        let caps = dispatch(&core, "agent_capabilities", Value::Null).await.unwrap();
        assert_eq!((caps["local_only"].as_bool(), caps["local_summary"].as_bool()), (Some(false), Some(true)));
        assert!(dispatch(&core, "ask", json!({ "query": "où en est APP-12 ?" })).await.is_ok());
    }

    /// Several notes trashed or moved through the API (#1242): `ids`, `folderId` and `projectId`
    /// read in camelCase, the outcome in the wire shape.
    #[tokio::test]
    async fn several_notes_are_trashed_and_moved_in_one_call() {
        let core = Core::new(crate::Db::open_in_memory().unwrap(), Default::default()).unwrap();
        let note = |title: &str| {
            let input = MemoInput { title: Some(title.into()), body: Some("x".into()), ..Default::default() };
            core.create_memo(input).unwrap().id
        };
        let (a, b, c) = (note("Plan"), note("Détail"), note("Ailleurs"));
        let p = core.create_project("Cygne").unwrap().project.id;
        let moved = dispatch(&core, "move_memos", json!({ "ids": [a, b, 999], "projectId": p })).await.unwrap();
        assert_eq!(moved, json!({ "moved": [a, b], "not_found": [999] }));
        assert_eq!(core.memo(b).unwrap().project_id, Some(p));
        let out = dispatch(&core, "delete_memos", json!({ "ids": [b, a, 999] })).await.unwrap();
        assert_eq!(out, json!({ "trashed": [b, a], "removed": [], "not_found": [999] }));
        assert!(core.memo(a).is_err() && core.memo(c).is_ok());
    }

    fn meeting(id: &str, status: &str) -> crate::model::Meeting {
        crate::model::Meeting {
            id: id.into(),
            title: Some(format!("Revue {id}")),
            title_source: Some("user".into()),
            started_at: "2026-11-24T10:00:00+01:00".into(),
            ended_at: None,
            status: status.into(),
            confidential: false,
            agent_provider: None,
            agent_session_id: None,
            correlation: None,
            call_app: None,
            project_id: None,
        }
    }

    /// Bulk deletion through the API: the ids are bounded and checked as they are read (an invalid
    /// argument, nothing deleted), the preview deletes nothing, `deleteMeetings` is read.
    #[tokio::test]
    async fn bulk_deletion_reads_bounded_ids() {
        let core = Core::new(crate::Db::open_in_memory().unwrap(), Default::default()).unwrap();
        for (id, status) in [("m1", "done"), ("m2", "done"), ("live", "live")] {
            core.db().insert_meeting(&meeting(id, status)).unwrap();
        }
        let too_many: Vec<String> = (0..=crate::core::MAX_BULK_IDS).map(|i| format!("m{i}")).collect();
        for (cmd, args) in [
            ("delete_meetings", json!({ "ids": too_many })),
            ("delete_meetings", json!({ "ids": ["m1", "../m2"] })),
            ("delete_meetings", json!({ "ids": "m1" })),
            ("delete_meetings", json!({ "ids": ["m1", 2] })),
            ("preview_delete_meetings", json!({ "ids": ["m1", ""] })),
            ("tag_meetings", json!({ "ids": ["m1", "../m2"], "add": ["Revue"] })),
            ("tag_meetings", json!({ "ids": too_many, "add": ["Revue"] })),
            ("delete_projects", json!({ "ids": [1, 0] })),
            ("delete_projects", json!({ "ids": ["1"] })),
            ("trash_meetings", json!({ "ids": ["m1", "../m2"] })),
            ("restore_meetings", json!({ "ids": "m1" })),
            ("delete_memos", json!({ "ids": [1, 0] })),
            ("delete_memos", json!({ "ids": "1" })),
            ("delete_memos", json!({ "ids": (1..=crate::core::MAX_BULK_IDS + 1).collect::<Vec<_>>() })),
            ("move_memos", json!({ "ids": [1, -2], "projectId": 1 })),
            ("move_memos", json!({ "folderId": 1 })),
            ("list_memo_summaries", json!({ "filter": { "createdFrom": "hier" } })),
        ] {
            let err = dispatch(&core, cmd, args.clone()).await.unwrap_err();
            assert!(matches!(err, ApiError::InvalidArgument(_)), "{cmd} {args}: {err:?}");
        }
        let err = dispatch(&core, "delete_meetings", json!({ "ids": ["m1", "../m2"] })).await.unwrap_err().to_string();
        assert_eq!(err, "argument « ids » invalide : identifiant invalide dans ids : « ../m2 »");
        assert!(core.db().get_meeting("m1").unwrap().is_some(), "nothing deleted");
        let err =
            dispatch(&core, "list_memo_summaries", json!({ "filter": { "createdFrom": "2026-12-16" } })).await.unwrap_err().to_string();
        assert_eq!(err, "argument « createdFrom » invalide : date RFC 3339 attendue");

        let asked = json!({ "ids": ["m1", "live", "m2", "gone"] });
        let preview = dispatch(&core, "preview_delete_meetings", asked.clone()).await.unwrap();
        assert_eq!(preview["deleted"], json!(["m1", "m2"]));
        assert_eq!(
            preview["skipped"],
            json!([
                { "id": "live", "title": "Revue live", "reason": "live" },
                { "id": "gone", "title": null, "reason": "not_found" },
            ])
        );
        assert!(core.db().get_meeting("m1").unwrap().is_some(), "the preview deletes nothing");
        assert_eq!(dispatch(&core, "delete_meetings", asked).await.unwrap(), preview);
        assert!(core.db().get_meeting("m1").unwrap().is_none() && core.db().get_meeting("live").unwrap().is_some());

        let p = core.create_project("Nova").unwrap().project.id;
        core.set_meeting_project("live", Some(p)).unwrap();
        let with = json!({ "ids": [p], "deleteMeetings": true });
        let preview = dispatch(&core, "preview_delete_projects", with.clone()).await.unwrap();
        assert_eq!(preview, json!({ "deleted": [], "skipped": [{ "id": p, "title": "Nova", "reason": "live" }], "meetings": 0 }));
        assert_eq!(dispatch(&core, "delete_projects", with).await.unwrap(), preview);
        let out = dispatch(&core, "delete_projects", json!({ "ids": [p] })).await.unwrap();
        assert_eq!(out, json!({ "deleted": [p], "skipped": [], "meetings": 1 }), "detached by default");
        assert_eq!(core.db().get_meeting("live").unwrap().unwrap().project_id, None);
    }

    /// What another program holds in the folder of a meeting is waited for, three seconds at most: not on a thread of the runtime,
    /// where the other requests would wait too. Each thread of a test has folders of its own, so that those of this one stay.
    #[tokio::test]
    async fn no_folder_is_removed_on_a_thread_of_the_runtime() {
        let core = Core::new(crate::Db::open_in_memory().unwrap(), Default::default()).unwrap();
        let run = crate::paths::runs_dir().join("m1");
        std::fs::create_dir_all(&run).unwrap();
        for command in ["delete_meeting", "delete_meetings", "delete_project", "delete_projects", "delete_all_data"] {
            let p = core.create_project("Nova").unwrap().project.id;
            core.db().insert_meeting(&crate::model::Meeting { project_id: Some(p), ..meeting("m1", "done") }).unwrap();
            let args = match command {
                "delete_meeting" => json!({ "id": "m1" }),
                "delete_meetings" => json!({ "ids": ["m1"] }),
                "delete_project" => json!({ "id": p, "deleteMeetings": true }),
                "delete_projects" => json!({ "ids": [p], "deleteMeetings": true }),
                _ => Value::Null,
            };
            dispatch(&core, command, args).await.unwrap();
            assert!(core.db().get_meeting("m1").unwrap().is_none(), "{command}");
            assert!(run.exists(), "{command}");
        }
    }

    /// The arguments `types.ts` types as `ShareSelection` are not serialized by a core type, so
    /// the samples of `tests/api_samples.rs` are checked here by having the core read them.
    #[tokio::test]
    async fn the_share_selection_samples_are_accepted() {
        let core = Core::new(crate::Db::open_in_memory().unwrap(), Default::default()).unwrap();
        let samples: Value = serde_json::from_str(include_str!("../../../fixtures/api/samples.json")).unwrap();
        let selections = samples["ShareSelection"].as_array().unwrap();
        assert_eq!(selections.len(), 2, "meetings and projects");
        for args in selections {
            let share = dispatch(&core, "preview_share_selection", args.clone()).await.unwrap();
            assert_eq!(share["left_out"].as_array().map(Vec::len), Some(1), "{args}: the ids were read");
        }
    }

    #[tokio::test]
    async fn errors_are_typed_and_localized() {
        let core = Core::new(crate::Db::open_in_memory().unwrap(), Default::default()).unwrap();
        let mut s = core.settings();
        s.profile.language = "en".into();
        core.save_settings(s).unwrap();
        let err = dispatch(&core, "get_meeting", json!({ "id": 42 })).await.unwrap_err();
        assert!(matches!(&err, ApiError::InvalidArgument(m) if m.starts_with("invalid argument “id”")), "{err}");
        let err = dispatch(&core, "set_action_status", json!({ "id": 1, "status": "maybe" })).await.unwrap_err();
        assert!(matches!(err, ApiError::InvalidArgument(_)), "{err}");
        let err = dispatch(&core, "get_meeting", json!({ "id": "absent" })).await.unwrap_err();
        assert_eq!(err, ApiError::Failed("meeting not found".into()));
        // A person no meeting holds: no page, not an error (#1035); a name too long is refused.
        assert_eq!(dispatch(&core, "get_person", json!({ "key": "Léa Martin" })).await.unwrap(), Value::Null);
        assert_eq!(dispatch(&core, "find_people", json!({ "query": "lea" })).await.unwrap(), json!([]));
        let err = dispatch(&core, "get_person", json!({ "key": "x".repeat(201) })).await.unwrap_err();
        assert_eq!(err, ApiError::Failed("name too long (over 200 characters)".into()));
        let err = dispatch(&core, "nope", Value::Null).await.unwrap_err();
        assert_eq!(err, ApiError::UnknownCommand { command: "nope".into(), message: "unknown command: nope".into() });
    }

    /// An unknown id gets a translated "not found", not SQLite's text, and an empty title or note
    /// is refused (#205).
    #[tokio::test]
    async fn unknown_ids_and_empty_texts_are_refused_in_the_interface_language() {
        let core = Core::new(crate::Db::open_in_memory().unwrap(), Default::default()).unwrap();
        let mut s = core.settings();
        s.profile.language = "en".into();
        core.save_settings(s).unwrap();
        let failed = |m: &str| ApiError::Failed(m.into());
        for (cmd, args, expected) in [
            ("add_note", json!({ "meetingId": "absent", "text": "Relire le devis" }), "meeting not found"),
            ("rename_speaker", json!({ "meetingId": "absent", "label": "Eux-1", "displayName": "Lena" }), "meeting not found"),
            ("rename_meeting", json!({ "id": "absent", "title": "Point Nova" }), "meeting not found"),
            ("merge_people", json!({ "key": "Léa Martin", "other": "L. Martin" }), "person not found"),
            ("get_memo", json!({ "id": 999 }), "note not found"),
            ("update_memo", json!({ "id": 999, "title": "Idée" }), "note not found"),
            ("delete_memo", json!({ "id": 999 }), "note not found"),
            ("set_memo_tags", json!({ "id": 999, "tags": ["budget"] }), "note not found"),
            ("create_memo", json!({ "title": " ", "body": "" }), "the note is empty"),
            ("update_connector", json!({ "id": 999, "useLive": true, "useCorrelation": true }), "connector not found"),
            (
                "update_repo",
                json!({ "repo": { "id": 999, "label": "nova", "path": "/tmp/nova", "use_live": true, "use_correlation": true, "exclude_globs": "" } }),
                "repository not found",
            ),
        ] {
            assert_eq!(dispatch(&core, cmd, args).await.unwrap_err(), failed(expected), "{cmd}");
        }

        let mut m = crate::model::Meeting {
            id: "m".into(),
            title: Some("Point Nova".into()),
            title_source: Some("call_window".into()),
            started_at: "2026-11-30T10:00:00+01:00".into(),
            ended_at: None,
            status: "done".into(),
            confidential: false,
            agent_provider: None,
            agent_session_id: None,
            correlation: None,
            call_app: None,
            project_id: None,
        };
        core.db().insert_meeting(&m).unwrap();
        let err = dispatch(&core, "rename_meeting", json!({ "id": "m", "title": "  " })).await.unwrap_err();
        assert_eq!(err, failed("the title is empty"));
        let err = dispatch(&core, "add_note", json!({ "meetingId": "m", "text": " " })).await.unwrap_err();
        assert_eq!(err, failed("the note is empty"));
        m = core.db().get_meeting("m").unwrap().unwrap();
        assert_eq!((m.title.as_deref(), m.title_source.as_deref()), (Some("Point Nova"), Some("call_window")), "unchanged");

        let nova = core.db().add_repo("/tmp/nova", "nova").unwrap();
        let cygne = core.db().add_repo("/tmp/cygne", "cygne").unwrap();
        let taken = json!({ "repo": { "id": cygne.id, "label": "cygne", "path": nova.path, "use_live": true, "use_correlation": true, "exclude_globs": "" } });
        let err = dispatch(&core, "update_repo", taken).await.unwrap_err();
        assert_eq!(err, failed("this folder is already in the repository list"));
        let renamed = json!({ "repo": { "id": cygne.id, "label": "Cygne", "path": cygne.path, "use_live": false, "use_correlation": true, "exclude_globs": "" } });
        assert_eq!(dispatch(&core, "update_repo", renamed).await.unwrap()["label"], "Cygne");
    }
}
