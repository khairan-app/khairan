//! Notes outside meetings (`memos`, issue #1081): the user's own notes, main window only, except
//! the two writes of the quick capture window (#1179).

use super::{CodedError, R, coded, e, er, main_or_capture_window, main_window_only};
use crate::AppState;
use khairan_core::core::{MemoInput, NoteTemplate, NoteTemplateText};
use khairan_core::model::{
    AwaitedFile, BacklinkPage, DayNote, DayNoteAround, DayNotePage, LinkKind, LinkRef, LinkTarget, Memo, MemoAssistAction, MemoCursor,
    MemoDeletion, MemoFile, MemoFilesUsage, MemoFilter, MemoFolder, MemoFolderTree, MemoPage, MemoSummary, MemoSyncDeletions, MemoSyncLink,
    MemoSyncPreview, MemoTrashPage, MemoVersion, MemoVersionReason, MemoVersionText, MemosDeletion, MemosMove, NoteBoxFilter,
    NoteBoxesPage, ResolvedLink,
};
use tauri::{AppHandle, State};

#[tauri::command(async)]
pub(crate) fn list_memos(window: tauri::WebviewWindow, st: State<'_, AppState>, filter: Option<MemoFilter>) -> R<Vec<Memo>> {
    main_window_only(&window)?;
    st.core.list_memos(&filter.unwrap_or_default()).map_err(er)
}

#[tauri::command(async)]
pub(crate) fn list_memo_summaries(window: tauri::WebviewWindow, st: State<'_, AppState>, filter: Option<MemoFilter>) -> R<MemoPage> {
    main_window_only(&window)?;
    st.core.list_memo_summaries(&filter.unwrap_or_default()).map_err(er)
}

#[tauri::command(async)]
pub(crate) fn get_memo(window: tauri::WebviewWindow, st: State<'_, AppState>, id: i64) -> R<Memo> {
    main_window_only(&window)?;
    st.core.memo(id).map_err(er)
}

#[tauri::command(async)]
pub(crate) fn get_day_note(window: tauri::WebviewWindow, st: State<'_, AppState>) -> R<Option<DayNote>> {
    main_window_only(&window)?;
    st.core.day_note().map_err(er)
}

#[tauri::command(async)]
pub(crate) fn add_day_note_line(window: tauri::WebviewWindow, st: State<'_, AppState>, text: String, write_id: Option<i64>) -> R<DayNote> {
    main_or_capture_window(&window)?;
    st.core.add_day_note_line(&text, write_id).map_err(er)
}

#[tauri::command(async)]
pub(crate) fn list_day_notes(
    window: tauri::WebviewWindow,
    st: State<'_, AppState>,
    filter: Option<MemoFilter>,
    before: Option<String>,
    limit: Option<i64>,
) -> R<DayNotePage> {
    main_window_only(&window)?;
    st.core.list_day_notes(&filter.unwrap_or_default(), before.as_deref(), limit).map_err(er)
}

#[tauri::command(async)]
pub(crate) fn get_day_note_around(window: tauri::WebviewWindow, st: State<'_, AppState>, id: i64) -> R<Option<DayNoteAround>> {
    main_window_only(&window)?;
    st.core.day_note_around(id).map_err(er)
}

#[tauri::command(async)]
pub(crate) fn export_memo(window: tauri::WebviewWindow, st: State<'_, AppState>, id: i64) -> R<String> {
    main_window_only(&window)?;
    st.core.export_memo(id).map_err(er)
}

#[tauri::command(async)]
pub(crate) fn render_memo_copy(window: tauri::WebviewWindow, st: State<'_, AppState>, id: i64, body: String) -> R<String> {
    main_window_only(&window)?;
    st.core.render_memo_copy(id, &body).map_err(er)
}

/// `folder_id` (#1221): the folder to create the note in, whose project it takes.
#[tauri::command(async)]
#[expect(clippy::too_many_arguments, reason = "one parameter per argument of the command (docs/contracts.md §5)")]
pub(crate) fn create_memo(
    window: tauri::WebviewWindow,
    st: State<'_, AppState>,
    title: Option<String>,
    body: Option<String>,
    project_id: Option<i64>,
    folder_id: Option<i64>,
    confidential: Option<bool>,
    write_id: Option<i64>,
) -> R<Memo> {
    main_or_capture_window(&window)?;
    let input = MemoInput { title, body, project_id: project_id.map(Some), confidential, ..Default::default() };
    st.core.create_memo_in(input, folder_id, write_id).map_err(er)
}

/// A field left out stays as it is; returns the note's summary (no body). Tauri reads an absent
/// `projectId` and a `null` one alike (`None`), so taking the note out of its project is
/// `clearProject: true` (the interface sends it together with `projectId: null`, which is what
/// the HTTP dispatcher reads). A change made on an older revision than the note's
/// (`base_revision`) fails with the code `memo_conflict`.
#[tauri::command(async)]
#[expect(clippy::too_many_arguments, reason = "one parameter per argument of the command (docs/contracts.md §5)")]
pub(crate) fn update_memo(
    window: tauri::WebviewWindow,
    st: State<'_, AppState>,
    id: i64,
    title: Option<String>,
    body: Option<String>,
    project_id: Option<i64>,
    clear_project: Option<bool>,
    confidential: Option<bool>,
    base_revision: Option<i64>,
    write_id: Option<i64>,
    replacing: Option<MemoVersionReason>,
) -> Result<MemoSummary, CodedError> {
    main_window_only(&window)?;
    let project_id = project_patch(project_id, clear_project);
    let input = MemoInput { title, body, project_id, confidential, replacing: replacing.unwrap_or_default() };
    st.core.update_memo_as(id, input, base_revision, write_id).map_err(coded)
}

/// The checkboxes written in notes, by note (#1324).
#[tauri::command(async)]
pub(crate) fn list_note_boxes(st: State<'_, AppState>, filter: Option<NoteBoxFilter>) -> R<NoteBoxesPage> {
    st.core.list_note_boxes(&filter.unwrap_or_default()).map_err(er)
}

/// Ticks or unticks a box of a note: `memo_conflict` when it is no longer there.
#[tauri::command(async)]
#[expect(clippy::too_many_arguments, reason = "one parameter per argument of the command (docs/contracts.md §5)")]
pub(crate) fn tick_note_box(
    window: tauri::WebviewWindow,
    st: State<'_, AppState>,
    id: i64,
    revision: i64,
    line: u32,
    text: String,
    done: bool,
    write_id: Option<i64>,
) -> Result<MemoSummary, CodedError> {
    main_window_only(&window)?;
    st.core.tick_note_box(id, revision, line, &text, done, write_id).map_err(coded)
}

#[tauri::command(async)]
pub(crate) fn delete_memo(window: tauri::WebviewWindow, st: State<'_, AppState>, id: i64) -> R<MemoDeletion> {
    main_window_only(&window)?;
    st.core.delete_memo(id).map_err(er)
}

/// Several notes to the 30-day trash at once, in one transaction (#1242): up to 1,000 notes, off
/// the main thread.
#[tauri::command]
pub(crate) async fn delete_memos(window: tauri::WebviewWindow, st: State<'_, AppState>, ids: Vec<i64>) -> R<MemosDeletion> {
    main_window_only(&window)?;
    let core = st.core.clone();
    tauri::async_runtime::spawn_blocking(move || core.delete_memos(&ids)).await.map_err(|e| e.to_string())?.map_err(er)
}

/// Lists trashed notes, most recently deleted first (#1169).
#[tauri::command(async)]
pub(crate) fn list_trashed_memos(
    window: tauri::WebviewWindow,
    st: State<'_, AppState>,
    limit: Option<i64>,
    offset: Option<i64>,
) -> R<MemoTrashPage> {
    main_window_only(&window)?;
    st.core.list_trashed_memos(limit, offset).map_err(er)
}

/// Restores a note from the 30-day trash (#1169).
#[tauri::command(async)]
pub(crate) fn restore_memo(window: tauri::WebviewWindow, st: State<'_, AppState>, id: i64) -> R<Memo> {
    main_window_only(&window)?;
    st.core.restore_memo(id).map_err(er)
}

/// Permanently removes a trashed note and releases its unreferenced attachment files (#1169).
#[tauri::command]
pub(crate) async fn permanently_delete_memo(window: tauri::WebviewWindow, st: State<'_, AppState>, id: i64) -> R<()> {
    main_window_only(&window)?;
    let core = st.core.clone();
    tauri::async_runtime::spawn_blocking(move || core.permanently_delete_memo(id)).await.map_err(|e| e.to_string())?.map_err(er)
}

/// Permanently removes every note in the trash (#1169).
#[tauri::command]
pub(crate) async fn empty_memo_trash(window: tauri::WebviewWindow, st: State<'_, AppState>) -> R<u64> {
    main_window_only(&window)?;
    let core = st.core.clone();
    tauri::async_runtime::spawn_blocking(move || core.empty_memo_trash()).await.map_err(|e| e.to_string())?.map_err(er)
}

/// Gives the note exactly these tags; returns them as saved.
#[tauri::command(async)]
pub(crate) fn set_memo_tags(window: tauri::WebviewWindow, st: State<'_, AppState>, id: i64, tags: Vec<String>) -> R<Vec<String>> {
    main_window_only(&window)?;
    st.core.set_memo_tags(id, &tags).map_err(er)
}

/// Pins or unpins a note (#1171). Local presentation only.
#[tauri::command(async)]
pub(crate) fn set_memo_pinned(window: tauri::WebviewWindow, st: State<'_, AppState>, id: i64, pinned: bool) -> R<Memo> {
    main_window_only(&window)?;
    st.core.set_memo_pinned(id, pinned).map_err(er)
}

/// Duplicates a note (#1171): body, tags, project and confidentiality, unpinned.
#[tauri::command(async)]
pub(crate) fn duplicate_memo(window: tauri::WebviewWindow, st: State<'_, AppState>, id: i64) -> R<Memo> {
    main_window_only(&window)?;
    st.core.duplicate_memo(id).map_err(er)
}

/// The note templates (#1172), without their texts.
#[tauri::command(async)]
pub(crate) fn list_note_templates(st: State<'_, AppState>) -> R<Vec<NoteTemplate>> {
    st.core.note_templates().map_err(er)
}

#[tauri::command(async)]
pub(crate) fn get_note_template(st: State<'_, AppState>, id: i64) -> R<NoteTemplateText> {
    st.core.note_template(id).map_err(er)
}

#[tauri::command(async)]
pub(crate) fn save_note_template(
    window: tauri::WebviewWindow,
    st: State<'_, AppState>,
    memo_id: i64,
    name: String,
    replace: Option<bool>,
) -> R<NoteTemplate> {
    main_window_only(&window)?;
    st.core.save_note_template(memo_id, &name, replace.unwrap_or(false)).map_err(er)
}

#[tauri::command(async)]
pub(crate) fn rename_note_template(window: tauri::WebviewWindow, st: State<'_, AppState>, id: i64, name: String) -> R<NoteTemplate> {
    main_window_only(&window)?;
    st.core.rename_note_template(id, &name).map_err(er)
}

#[tauri::command(async)]
pub(crate) fn delete_note_template(window: tauri::WebviewWindow, st: State<'_, AppState>, id: i64) -> R<()> {
    main_window_only(&window)?;
    st.core.delete_note_template(id).map_err(er)
}

/// Moves a note into a folder (#1221), or to the root of `project_id` (none: « No project ») when
/// `folder_id` is absent.
#[tauri::command(async)]
pub(crate) fn move_memo(
    window: tauri::WebviewWindow,
    st: State<'_, AppState>,
    id: i64,
    folder_id: Option<i64>,
    project_id: Option<i64>,
) -> R<MemoSummary> {
    main_window_only(&window)?;
    st.core.move_memo(id, folder_id, project_id).map_err(er)
}

/// Several notes moved to the same folder or project root at once, all or nothing (#1242): up to
/// 1,000 notes, off the main thread.
#[tauri::command]
pub(crate) async fn move_memos(
    window: tauri::WebviewWindow,
    st: State<'_, AppState>,
    ids: Vec<i64>,
    folder_id: Option<i64>,
    project_id: Option<i64>,
) -> R<MemosMove> {
    main_window_only(&window)?;
    let core = st.core.clone();
    tauri::async_runtime::spawn_blocking(move || core.move_memos(&ids, folder_id, project_id)).await.map_err(|e| e.to_string())?.map_err(er)
}

/// Every note folder with its counts, and the counts of each project's root (#1221).
#[tauri::command(async)]
pub(crate) fn list_memo_folders(window: tauri::WebviewWindow, st: State<'_, AppState>) -> R<MemoFolderTree> {
    main_window_only(&window)?;
    st.core.memo_folder_tree().map_err(er)
}

/// Creates a note folder under `parent_id`, or at the root of `project_id` (none: « No project »).
#[tauri::command(async)]
pub(crate) fn create_memo_folder(
    window: tauri::WebviewWindow,
    st: State<'_, AppState>,
    name: String,
    parent_id: Option<i64>,
    project_id: Option<i64>,
) -> R<MemoFolder> {
    main_window_only(&window)?;
    st.core.create_memo_folder(&name, parent_id, project_id).map_err(er)
}

/// Renames a note folder.
#[tauri::command(async)]
pub(crate) fn rename_memo_folder(window: tauri::WebviewWindow, st: State<'_, AppState>, id: i64, name: String) -> R<MemoFolder> {
    main_window_only(&window)?;
    st.core.rename_memo_folder(id, &name).map_err(er)
}

/// Moves a note folder, its sub-folders and its notes (thousands of them: blocking work).
#[tauri::command]
pub(crate) async fn move_memo_folder(
    window: tauri::WebviewWindow,
    st: State<'_, AppState>,
    id: i64,
    parent_id: Option<i64>,
    project_id: Option<i64>,
    position: Option<i64>,
) -> R<MemoFolder> {
    main_window_only(&window)?;
    let core = st.core.clone();
    tauri::async_runtime::spawn_blocking(move || core.move_memo_folder(id, parent_id, project_id, position))
        .await
        .map_err(|e| e.to_string())?
        .map_err(er)
}

/// Deletes a note folder and its sub-folders; their notes go to the 30-day trash.
#[tauri::command]
pub(crate) async fn delete_memo_folder(window: tauri::WebviewWindow, st: State<'_, AppState>, id: i64) -> R<u64> {
    main_window_only(&window)?;
    let core = st.core.clone();
    tauri::async_runtime::spawn_blocking(move || core.delete_memo_folder(id)).await.map_err(|e| e.to_string())?.map_err(er)
}

/// What a folder on disk holds before it is linked (#1245): names and sizes only (blocking walk).
#[tauri::command]
pub(crate) async fn inspect_memo_sync_folder(window: tauri::WebviewWindow, st: State<'_, AppState>, dir: String) -> R<MemoSyncPreview> {
    main_window_only(&window)?;
    let core = st.core.clone();
    tauri::async_runtime::spawn_blocking(move || core.inspect_memo_sync_folder(&dir)).await.map_err(|e| e.to_string())?.map_err(er)
}

/// Links a folder on disk to a project root or a note folder (#1245); the first pass runs in the
/// background.
#[tauri::command]
pub(crate) async fn link_memo_folder(
    window: tauri::WebviewWindow,
    st: State<'_, AppState>,
    dir: String,
    project_id: Option<i64>,
    folder_id: Option<i64>,
) -> R<MemoSyncLink> {
    main_window_only(&window)?;
    let core = st.core.clone();
    tauri::async_runtime::spawn_blocking(move || core.link_memo_folder(&dir, project_id, folder_id))
        .await
        .map_err(|e| e.to_string())?
        .map_err(er)
}

/// Drops a link with a folder on disk (#1245); notes and files stay.
#[tauri::command(async)]
pub(crate) fn unlink_memo_folder(window: tauri::WebviewWindow, st: State<'_, AppState>, id: i64) -> R<()> {
    main_window_only(&window)?;
    st.core.unlink_memo_folder(id).map_err(er)
}

/// Every link with a folder on disk (#1245).
#[tauri::command]
pub(crate) async fn list_memo_sync_links(window: tauri::WebviewWindow, st: State<'_, AppState>) -> R<Vec<MemoSyncLink>> {
    main_window_only(&window)?;
    let core = st.core.clone();
    tauri::async_runtime::spawn_blocking(move || core.list_memo_sync_links()).await.map_err(|e| e.to_string())?.map_err(er)
}

/// Resumes a paused link with a folder on disk and runs a pass of it (#1245).
#[tauri::command]
pub(crate) async fn resume_memo_sync(
    window: tauri::WebviewWindow,
    st: State<'_, AppState>,
    id: i64,
    deletions: Option<MemoSyncDeletions>,
    apart: Option<bool>,
) -> R<MemoSyncLink> {
    main_window_only(&window)?;
    let core = st.core.clone();
    let resume = move || core.resume_memo_sync(id, deletions, apart.unwrap_or(false));
    tauri::async_runtime::spawn_blocking(resume).await.map_err(|e| e.to_string())?.map_err(er)
}

/// Writes the new name of renamed notes in the wikilinks that still hold the old one, or leaves them (#1279).
#[tauri::command]
pub(crate) async fn update_renamed_wikilinks(
    window: tauri::WebviewWindow,
    st: State<'_, AppState>,
    id: i64,
    update: bool,
) -> R<MemoSyncLink> {
    main_window_only(&window)?;
    let core = st.core.clone();
    tauri::async_runtime::spawn_blocking(move || core.update_renamed_wikilinks(id, update)).await.map_err(|e| e.to_string())?.map_err(er)
}

/// Queues an AI rewrite of a note on request (#1084).
#[tauri::command(async)]
pub(crate) fn rewrite_memo(window: tauri::WebviewWindow, st: State<'_, AppState>, id: i64) -> R<Memo> {
    main_window_only(&window)?;
    st.core.rewrite_memo(id).map_err(er)
}

/// Applies the waiting AI rewrite proposal of a note (#1084), checking `base_revision` (#1152).
#[tauri::command(async)]
pub(crate) fn accept_memo_rewrite(
    window: tauri::WebviewWindow,
    st: State<'_, AppState>,
    id: i64,
    base_revision: Option<i64>,
    write_id: Option<i64>,
) -> Result<Memo, CodedError> {
    main_window_only(&window)?;
    st.core.accept_memo_rewrite(id, base_revision, write_id).map_err(coded)
}

/// Dismisses the waiting AI rewrite proposal and cancels any pending rewrite job (#1084).
#[tauri::command(async)]
pub(crate) fn dismiss_memo_rewrite(window: tauri::WebviewWindow, st: State<'_, AppState>, id: i64) -> R<Memo> {
    main_window_only(&window)?;
    st.core.dismiss_memo_rewrite(id).map_err(er)
}

/// The earlier texts of a note (#1168), newest first, without their text.
#[tauri::command(async)]
pub(crate) fn list_memo_versions(window: tauri::WebviewWindow, st: State<'_, AppState>, id: i64) -> R<Vec<MemoVersion>> {
    main_window_only(&window)?;
    st.core.memo_versions(id).map_err(er)
}

/// A version of a note, with its text (#1168).
#[tauri::command(async)]
pub(crate) fn get_memo_version(window: tauri::WebviewWindow, st: State<'_, AppState>, id: i64, version_id: i64) -> R<MemoVersionText> {
    main_window_only(&window)?;
    st.core.memo_version(id, version_id).map_err(er)
}

/// Deletes the history of a note, whose text stays (#1168).
#[tauri::command(async)]
pub(crate) fn delete_memo_versions(window: tauri::WebviewWindow, st: State<'_, AppState>, id: i64) -> R<u64> {
    main_window_only(&window)?;
    st.core.delete_memo_versions(id).map_err(er)
}

/// Queues a remote agent edit, link suggestion or action extraction on a public note (#1101).
#[tauri::command(async)]
pub(crate) fn assist_memo(
    window: tauri::WebviewWindow,
    st: State<'_, AppState>,
    id: i64,
    action: MemoAssistAction,
    selection: Option<String>,
    target_lang: Option<String>,
) -> R<Memo> {
    main_window_only(&window)?;
    st.core.assist_memo(id, action, selection, target_lang).map_err(er)
}

/// Dismisses the waiting agent assist proposal and cancels any pending assist job (#1101).
#[tauri::command(async)]
pub(crate) fn dismiss_memo_assist(window: tauri::WebviewWindow, st: State<'_, AppState>, id: i64) -> R<Memo> {
    main_window_only(&window)?;
    st.core.dismiss_memo_assist(id).map_err(er)
}

/// The files attached to a note (#1095), in the order they were added.
#[tauri::command(async)]
pub(crate) fn list_memo_files(window: tauri::WebviewWindow, st: State<'_, AppState>, memo_id: i64) -> R<Vec<MemoFile>> {
    main_window_only(&window)?;
    st.core.list_memo_files(memo_id).map_err(er)
}

/// The files attached to a note on another of the user's devices, not here yet.
#[tauri::command(async)]
pub(crate) fn list_awaited_files(window: tauri::WebviewWindow, st: State<'_, AppState>, memo_id: i64) -> R<Vec<AwaitedFile>> {
    main_window_only(&window)?;
    st.core.list_awaited_files(memo_id).map_err(er)
}

/// Attaches a file sent by the interface (content in base64, 20 MB at most); decoded, hashed,
/// stored and its text extracted off the main thread.
#[tauri::command]
pub(crate) async fn add_memo_file(
    window: tauri::WebviewWindow,
    st: State<'_, AppState>,
    memo_id: i64,
    name: String,
    data_base64: String,
) -> R<MemoFile> {
    main_window_only(&window)?;
    let core = st.core.clone();
    tauri::async_runtime::spawn_blocking(move || core.add_memo_file(memo_id, &name, &data_base64))
        .await
        .map_err(|e| e.to_string())?
        .map_err(er)
}

/// Attaches the file at `path` (a file dropped on the note: Tauri gives its path), read by the core
/// off the main thread.
#[tauri::command]
pub(crate) async fn add_memo_file_path(window: tauri::WebviewWindow, st: State<'_, AppState>, memo_id: i64, path: String) -> R<MemoFile> {
    main_window_only(&window)?;
    let core = st.core.clone();
    tauri::async_runtime::spawn_blocking(move || core.add_memo_file_path(memo_id, &path)).await.map_err(|e| e.to_string())?.map_err(er)
}

#[tauri::command]
pub(crate) async fn delete_memo_file(window: tauri::WebviewWindow, st: State<'_, AppState>, id: i64) -> R<()> {
    main_window_only(&window)?;
    let core = st.core.clone();
    tauri::async_runtime::spawn_blocking(move || core.delete_memo_file(id)).await.map_err(|e| e.to_string())?.map_err(er)
}

/// The "Save as…" window, named after the attachment, then a copy written by the core: where it
/// was written, or null if cancelled. The path is chosen by the user in that window, never given by
/// the interface.
#[tauri::command]
pub(crate) async fn save_memo_file(window: tauri::WebviewWindow, app: AppHandle, st: State<'_, AppState>, id: i64) -> R<Option<String>> {
    main_window_only(&window)?;
    let name = st.core.memo_file(id).map_err(er)?.name;
    let title = khairan_core::i18n::tr(st.core.settings().lang(), "Enregistrer la pièce jointe", "Save the attachment");
    let Some(path) = save_dialog(&app, title, &name).await? else { return Ok(None) };
    let (core, target) = (st.core.clone(), path.clone());
    tauri::async_runtime::spawn_blocking(move || core.save_memo_file(id, &target)).await.map_err(|e| e.to_string())?.map_err(er)?;
    Ok(Some(path.display().to_string()))
}

/// Opens an attachment in the system's default app: the core writes a temporary copy (private
/// folder, cleaned name, documents and media only), opened here from Rust (the interface's opener
/// only opens web links). The copies are removed when Khairan quits.
#[tauri::command]
pub(crate) async fn open_memo_file(window: tauri::WebviewWindow, app: AppHandle, st: State<'_, AppState>, id: i64) -> R<()> {
    main_window_only(&window)?;
    use tauri_plugin_opener::OpenerExt;
    let core = st.core.clone();
    let copy =
        tauri::async_runtime::spawn_blocking(move || core.memo_file_copy_to_open(id)).await.map_err(|e| e.to_string())?.map_err(er)?;
    app.opener().open_path(copy.display().to_string(), None::<&str>).map_err(e)
}

/// The "Save as…" window, then the note and its attachments written by the core as a `.zip`
/// (`<title>.md` and `files/<name>`): where it was written, or null if cancelled.
#[tauri::command]
pub(crate) async fn save_memo_archive(window: tauri::WebviewWindow, app: AppHandle, st: State<'_, AppState>, id: i64) -> R<Option<String>> {
    main_window_only(&window)?;
    let name = st.core.memo_archive_name(id).map_err(er)?;
    let title =
        khairan_core::i18n::tr(st.core.settings().lang(), "Exporter la note et ses pièces jointes", "Export the note and its attachments");
    let Some(path) = save_dialog(&app, title, &name).await? else { return Ok(None) };
    let (core, target) = (st.core.clone(), path.clone());
    tauri::async_runtime::spawn_blocking(move || core.save_memo_archive(id, &target)).await.map_err(|e| e.to_string())?.map_err(er)?;
    Ok(Some(path.display().to_string()))
}

/// Space the attached files take on disk, read off the main thread.
#[tauri::command]
pub(crate) async fn memo_files_usage(window: tauri::WebviewWindow, st: State<'_, AppState>) -> R<MemoFilesUsage> {
    main_window_only(&window)?;
    let core = st.core.clone();
    tauri::async_runtime::spawn_blocking(move || core.memo_files_usage()).await.map_err(|e| e.to_string())?.map_err(er)
}

/// A "Save as…" window titled `title`, proposing `name` in the Downloads folder: the path chosen,
/// `None` if cancelled.
async fn save_dialog(app: &AppHandle, title: String, name: &str) -> R<Option<std::path::PathBuf>> {
    use tauri_plugin_dialog::DialogExt;
    let (tx, rx) = tokio::sync::oneshot::channel();
    let mut dialog = app.dialog().file().set_title(title).set_file_name(name);
    if let Some(dl) = dirs::download_dir().filter(|d| d.is_dir()) {
        dialog = dialog.set_directory(dl);
    }
    dialog.save_file(move |f| {
        let _ = tx.send(f);
    });
    Ok(rx.await.map_err(e)?.and_then(|p| p.into_path().ok()))
}

/// What a note can cite whose title matches `query` (the `[[` and `@` autocomplete).
#[tauri::command(async)]
pub(crate) fn find_link_targets(
    window: tauri::WebviewWindow,
    st: State<'_, AppState>,
    query: String,
    kinds: Option<Vec<LinkKind>>,
    project_id: Option<i64>,
    limit: Option<usize>,
    memo_id: Option<i64>,
) -> R<Vec<LinkTarget>> {
    main_window_only(&window)?;
    st.core.find_link_targets_for(memo_id, &query, kinds.as_deref(), project_id, limit).map_err(er)
}

/// What each chip shows of the references it is given, in the same order.
#[tauri::command(async)]
pub(crate) fn resolve_links(window: tauri::WebviewWindow, st: State<'_, AppState>, links: Vec<LinkRef>) -> R<Vec<ResolvedLink>> {
    main_window_only(&window)?;
    st.core.resolve_links(&links).map_err(er)
}

/// The note each `[[Name]]` of the note `memo_id` means in its linked folder, in the same order
/// (`null`: it stays text).
#[tauri::command(async)]
pub(crate) fn resolve_wikilinks(
    window: tauri::WebviewWindow,
    st: State<'_, AppState>,
    memo_id: i64,
    names: Vec<String>,
) -> R<Vec<Option<ResolvedLink>>> {
    main_window_only(&window)?;
    st.core.resolve_wikilinks(memo_id, &names).map_err(er)
}

/// The notes that cite `target` (« Cité dans », #1094): a page of them, most recently changed
/// first. Main window only: confidential notes are listed (by title).
#[tauri::command(async)]
pub(crate) fn list_backlinks(
    window: tauri::WebviewWindow,
    st: State<'_, AppState>,
    kind: LinkKind,
    target: String,
    limit: Option<i64>,
    cursor: Option<MemoCursor>,
) -> R<BacklinkPage> {
    main_window_only(&window)?;
    st.core.list_backlinks(&LinkRef { kind, target }, limit, cursor.as_ref()).map_err(er)
}

/// The folder (`folder: true`) or file/archive (`.md`, `.markdown`, `.txt`, `.zip`) picked in the
/// system's dialog for note import (#1096); `None` when cancelled.
#[tauri::command]
pub(crate) async fn pick_memo_import(
    window: tauri::WebviewWindow,
    app: AppHandle,
    st: State<'_, AppState>,
    folder: Option<bool>,
) -> R<Option<String>> {
    main_window_only(&window)?;
    use tauri_plugin_dialog::DialogExt;
    let (tx, rx) = tokio::sync::oneshot::channel();
    let lang = st.core.settings().lang();
    let dialog = app.dialog().file();
    if folder.unwrap_or(false) {
        let title = khairan_core::i18n::tr(lang, "Importer un dossier de notes", "Import a folder of notes");
        dialog.set_title(title).pick_folder(move |f| {
            let _ = tx.send(f);
        });
    } else {
        let title = khairan_core::i18n::tr(lang, "Importer des notes", "Import notes");
        let filter = khairan_core::i18n::tr(lang, "Notes (Markdown, texte, archive zip)", "Notes (Markdown, text, zip archive)");
        dialog.set_title(title).add_filter(filter, &["md", "markdown", "txt", "zip"]).pick_file(move |f| {
            let _ = tx.send(f);
        });
    }
    let f = rx.await.map_err(e)?;
    Ok(f.and_then(|p| p.into_path().ok()).map(|p| p.display().to_string()))
}

/// The folder picked in the system's dialog to keep in sync with notes (#1245); `None` when
/// cancelled.
#[tauri::command]
pub(crate) async fn pick_memo_sync_folder(window: tauri::WebviewWindow, app: AppHandle, st: State<'_, AppState>) -> R<Option<String>> {
    main_window_only(&window)?;
    use tauri_plugin_dialog::DialogExt;
    let (tx, rx) = tokio::sync::oneshot::channel();
    let title = khairan_core::i18n::tr(st.core.settings().lang(), "Synchroniser avec un dossier", "Sync with a folder");
    app.dialog().file().set_title(title).pick_folder(move |f| {
        let _ = tx.send(f);
    });
    let f = rx.await.map_err(e)?;
    Ok(f.and_then(|p| p.into_path().ok()).map(|p| p.display().to_string()))
}

/// Previews notes from a file, folder or `.zip` archive without writing anything (#1096).
#[tauri::command]
pub(crate) async fn inspect_memo_import(
    window: tauri::WebviewWindow,
    st: State<'_, AppState>,
    path: String,
) -> R<khairan_core::memo_import::MemoImportPreview> {
    main_window_only(&window)?;
    let core = st.core.clone();
    tauri::async_runtime::spawn_blocking(move || core.inspect_memo_import(&path)).await.map_err(e)?.map_err(er)
}

/// Imports the chosen notes from a file, folder or `.zip` archive (#1096).
#[tauri::command]
pub(crate) async fn import_memos(
    window: tauri::WebviewWindow,
    st: State<'_, AppState>,
    path: String,
    keys: Option<Vec<String>>,
    project_id: Option<i64>,
    folder_id: Option<i64>,
    confidential: Option<bool>,
) -> R<khairan_core::memo_import::MemoImportOutcome> {
    main_window_only(&window)?;
    let request = khairan_core::memo_import::MemoImportRequest {
        path,
        keys: keys.unwrap_or_default(),
        project_id,
        folder_id,
        confidential: confidential.unwrap_or(false),
    };
    let core = st.core.clone();
    tauri::async_runtime::spawn_blocking(move || core.import_memos(&request)).await.map_err(e)?.map_err(er)
}

/// `Some(Some(p))`: file in `p`; `Some(None)`: no project; `None`: leave it. `clearProject` wins
/// over a `projectId`, as in the HTTP dispatcher.
fn project_patch(project_id: Option<i64>, clear_project: Option<bool>) -> Option<Option<i64>> {
    if clear_project == Some(true) { Some(None) } else { project_id.map(Some) }
}

#[cfg(test)]
mod tests {
    use super::project_patch;

    #[test]
    fn project_patch_tells_leave_file_and_clear_apart() {
        assert_eq!(project_patch(None, None), None);
        assert_eq!(project_patch(None, Some(false)), None);
        assert_eq!(project_patch(Some(3), None), Some(Some(3)));
        assert_eq!(project_patch(Some(3), Some(false)), Some(Some(3)));
        assert_eq!(project_patch(None, Some(true)), Some(None));
        assert_eq!(project_patch(Some(3), Some(true)), Some(None));
    }
}
