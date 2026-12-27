//! Notes outside meetings ("memos", issue #1081): typed by the user, filed in a project or not,
//! tagged, confidential or not. Every write goes through here and tells the lists with
//! `steno://memos` ([`MemosChanged`]: which note, what changed, its summary). Nothing here calls
//! an agent.

use super::Core;
use crate::db::memos::{MemoChange, NewMemo};
use crate::events::{CoreEvent, MemoChangeKind, MemosChanged};
use crate::inbound;
use crate::inbound::text::{Max, checked_block, checked_line};
use crate::model::{
    MeetingNoteCursor, MeetingNotesPage, Memo, MemoCursor, MemoDeletion, MemoFilter, MemoPage, MemoSort, MemoSummary, MemoTrashPage,
    MemoVersion, MemoVersionReason, MemoVersionText, MemosDeletion, MemosMove,
};
use anyhow::{Result, anyhow, bail};

/// Days a deleted note stays in the trash before maintenance removes it permanently (#1169, D-018).
pub const MEMO_TRASH_DAYS: i64 = 30;

/// Characters of a memo's title.
const MAX_TITLE_CHARS: usize = 500;
/// Bytes of a memo's body (1 MiB).
pub(crate) const MAX_BODY_BYTES: usize = 1_048_576;
/// Summaries of a page of [`Core::list_memo_summaries`] when `limit` is not given.
const PAGE_DEFAULT: i64 = 50;
/// Most summaries of a page, and of a ranked search (which has no next page).
const PAGE_MAX: i64 = 200;

/// What a memo is made of, as the user gives it. An absent field is left as it is when updating,
/// and is empty / not filed / not confidential when creating.
#[derive(Debug, Clone, Default)]
pub struct MemoInput {
    pub title: Option<String>,
    pub body: Option<String>,
    /// `Some(None)`: no project.
    pub project_id: Option<Option<i64>>,
    pub confidential: Option<bool>,
    /// What the new `body` is, when it is not the user typing (#1168); nothing when creating.
    pub replacing: MemoVersionReason,
}

/// A change made on an older revision of a note than the stored one (`baseRevision`, #1152): another
/// window or client changed it meanwhile, and `update_memo` refuses to write over that change. The
/// interface recognises it by its code ([`MemoConflict::CODE`], `ApiError::MemoConflict`) and asks
/// which version to keep.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemoConflict;

impl MemoConflict {
    /// Stable code of the API error (`docs/contracts.md` §5): never match on the message.
    pub const CODE: &'static str = "memo_conflict";

    /// The refusal behind `err`, if any.
    #[must_use]
    pub fn find(err: &anyhow::Error) -> bool {
        err.chain().any(|cause| cause.downcast_ref::<Self>().is_some())
    }
}

impl std::fmt::Display for MemoConflict {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("cette note a été modifiée ailleurs")
    }
}

impl std::error::Error for MemoConflict {}

/// The refusal of a `createdFrom` that is not an RFC 3339 date, `None` when `filter` has a valid
/// one or none. Checked by [`Core::list_memo_summaries`] and, before it, by the API, which gives it
/// as an invalid argument.
pub(crate) fn invalid_created_from(filter: &MemoFilter) -> Option<&'static str> {
    filter
        .created_from
        .as_deref()
        .is_some_and(|d| khairan_protocol::parse_rfc3339(d).is_none())
        .then_some("argument « createdFrom » invalide : date RFC 3339 attendue")
}

fn checked_title(title: &str) -> Result<String> {
    checked_line("titre de la note", title, MAX_TITLE_CHARS)
}

pub(crate) fn checked_body(body: &str) -> Result<String> {
    checked_block("texte de la note", body, Max::Bytes(MAX_BODY_BYTES))
}

impl super::Inner {
    /// Creates a new note with `source = "dictated"`, emits `steno://memos`, and stops any runs
    /// withdrawn by confidentiality spreading (#1083).
    pub(crate) fn insert_dictated_memo(&self, body: &str, project_id: Option<i64>, confidential: bool) -> Result<Memo> {
        let body = checked_body(body)?;
        if body.trim().is_empty() {
            bail!("la note est vide");
        }
        let inserted = self.db.insert_memo_flagging(&NewMemo { title: "", body: &body, project_id, confidential, source: "dictated" })?;
        self.stop_runs(&inserted.withdrawn);
        let changed = match self.db.memo_summary(inserted.memo.id) {
            Ok(Some(memo)) => MemosChanged { links_changed: inserted.cites, ..MemosChanged::one(memo, MemoChangeKind::Body) },
            Ok(None) => MemosChanged::many(),
            Err(e) => {
                tracing::warn!("cannot read dictated note {} for steno://memos: {e:#}", inserted.memo.id);
                MemosChanged::many()
            }
        };
        self.emit(CoreEvent::Memos(changed));
        if !inserted.withdrawn.memos.is_empty() {
            self.emit(CoreEvent::Memos(MemosChanged::many()));
        }
        Ok(inserted.memo)
    }

    /// Appends dictated `text` as a new paragraph at the end of the note `id` (#1083), when the
    /// editor that started the dictation closed before the text came. Written on the revision just
    /// read, so a change made elsewhere meanwhile is never overwritten: on a conflict the note is
    /// read again and the text appended to that, a few times at most. Emits `steno://memos`.
    ///
    /// # Errors
    ///
    /// Refused for an unknown or trashed note, a body that would exceed 1 MiB, and when the note
    /// keeps changing under the write ([`MemoConflict`]).
    pub(crate) fn append_dictation_to_memo(&self, id: i64, text: &str) -> Result<MemoSummary> {
        for _ in 0..3 {
            let memo = self.db.memo(id)?.ok_or_else(|| anyhow!("note introuvable"))?;
            let body = checked_body(&appended_paragraph(&memo.body, text))?;
            let change = MemoChange { body: Some(&body), base_revision: Some(memo.revision), ..Default::default() };
            let (summary, write) = match self.db.update_memo(id, &change) {
                Ok(done) => done,
                Err(e) if MemoConflict::find(&e) => continue,
                Err(e) => return Err(e),
            };
            self.stop_runs(&write.withdrawn);
            if write.changed {
                let kind = if write.body_changed { MemoChangeKind::Body } else { MemoChangeKind::Meta };
                let links_changed = write.links_changed;
                self.emit(CoreEvent::Memos(MemosChanged { links_changed, ..MemosChanged::one(summary.clone(), kind) }));
            }
            if write.flagged_others {
                self.emit(CoreEvent::Memos(MemosChanged::many()));
            }
            return Ok(summary);
        }
        Err(MemoConflict.into())
    }
}

/// `body` followed by `text` as a new paragraph; the existing text is kept byte for byte.
fn appended_paragraph(body: &str, text: &str) -> String {
    let sep = if body.is_empty() || body.ends_with("\n\n") {
        ""
    } else if body.ends_with('\n') {
        "\n"
    } else {
        "\n\n"
    };
    format!("{body}{sep}{text}")
}

impl Core {
    /// Writes a new note (source `typed`). A note in a confidential project is confidential.
    /// Tells the lists: the note, with [`MemoChangeKind::Body`], then [`MemosChanged::many`] when
    /// its references made other notes confidential.
    ///
    /// # Errors
    ///
    /// Refused when the title and the body are both empty once trimmed (« la note est vide »: a
    /// "New note" left without typing leaves nothing behind), a title of more than 500 characters,
    /// a body of more than 1 MiB, and an unknown or archived project.
    pub fn create_memo(&self, input: MemoInput) -> Result<Memo> {
        self.create_memo_as(input, None)
    }

    /// [`Core::create_memo`], for the writer `write_id` names: the `steno://memos` it emits for the
    /// new note carries it back (`MemosChanged::write_id`), so the editor that created the note
    /// tells that write from another window's.
    ///
    /// # Errors
    ///
    /// Those of [`Core::create_memo`].
    pub fn create_memo_as(&self, input: MemoInput, write_id: Option<i64>) -> Result<Memo> {
        self.create_memo_in(input, None, write_id)
    }

    /// [`Core::create_memo_as`] in the folder `folder` (#1221): the note is filed in the folder's
    /// project (a `project_id` given too must be that one), with its rules.
    ///
    /// # Errors
    ///
    /// Those of [`Core::create_memo`], an unknown folder, and a `project_id` that is not the
    /// folder's (« ce dossier n'est pas dans ce projet »).
    pub fn create_memo_in(&self, input: MemoInput, folder: Option<i64>, write_id: Option<i64>) -> Result<Memo> {
        self.create_memo_once(input, folder, write_id, None)
    }

    /// [`Core::create_memo_in`]; `origin`, what the note is made from, is recorded with it
    /// (`memo_origins`): a share is never two notes (`core/shared.rs`).
    pub(super) fn create_memo_once(
        &self,
        input: MemoInput,
        folder: Option<i64>,
        write_id: Option<i64>,
        origin: Option<&str>,
    ) -> Result<Memo> {
        let project_id = match folder {
            Some(f) => {
                let p = self.inner.db.memo_folder(f)?.ok_or_else(|| anyhow!("dossier introuvable"))?.project_id;
                if input.project_id.is_some_and(|wanted| wanted != p) {
                    bail!("ce dossier n'est pas dans ce projet");
                }
                p
            }
            None => input.project_id.flatten(),
        };
        let title = checked_title(input.title.as_deref().unwrap_or_default())?;
        let body = checked_body(input.body.as_deref().unwrap_or_default())?;
        if title.is_empty() && body.trim().is_empty() {
            bail!("la note est vide");
        }
        let inserted = self.inner.db.insert_memo_once(
            &NewMemo { title: &title, body: &body, project_id, confidential: input.confidential.unwrap_or(false), source: "typed" },
            folder,
            origin,
        )?;
        self.inner.stop_runs(&inserted.withdrawn);
        self.emit_memo(inserted.memo.id, MemoChangeKind::Body, write_id, inserted.cites);
        if !inserted.withdrawn.memos.is_empty() {
            self.inner.emit(CoreEvent::Memos(MemosChanged::many()));
        }
        Ok(inserted.memo)
    }

    /// Tells the lists that the note `id` changed (`steno://memos`), with its summary as stored
    /// now, the writer's `write_id` and whether what it cites changed; that several notes did if
    /// it cannot be read (deleted meanwhile).
    pub(crate) fn emit_memo(&self, id: i64, change: MemoChangeKind, write_id: Option<i64>, links_changed: bool) {
        let changed = match self.inner.db.memo_summary(id) {
            Ok(Some(memo)) => MemosChanged { write_id, links_changed, ..MemosChanged::one(memo, change) },
            Ok(None) => MemosChanged::many(),
            Err(e) => {
                tracing::warn!("cannot read note {id} for steno://memos: {e:#}");
                MemosChanged::many()
            }
        };
        self.inner.emit(CoreEvent::Memos(changed));
    }

    /// Changes a note, all or nothing; a field left out stays as it is. Returns its summary (no
    /// body: the editor has it). Tells the lists only when something changed: the note, with
    /// [`MemoChangeKind::Body`] when its body did and [`MemoChangeKind::Meta`] otherwise, then
    /// [`MemosChanged::many`] when the change made other notes confidential.
    ///
    /// # Errors
    ///
    /// Refused as for [`Core::create_memo`] (a note may be emptied), for an unknown note, and
    /// when a note of a confidential project is made public.
    pub fn update_memo(&self, id: i64, input: MemoInput) -> Result<MemoSummary> {
        self.update_memo_as(id, input, None, None)
    }

    /// [`Core::update_memo`], made on the revision `base_revision` of the note and for the writer
    /// `write_id` names: the `steno://memos` it emits for the note carries `write_id` back
    /// (`MemosChanged::write_id`). With a `base_revision`, a note changed since that revision is
    /// left as it is and the call fails with [`MemoConflict`]; without one, the change is written
    /// whatever the note's revision. A change raises the revision by one.
    ///
    /// # Errors
    ///
    /// Those of [`Core::update_memo`], and [`MemoConflict`].
    pub fn update_memo_as(&self, id: i64, input: MemoInput, base_revision: Option<i64>, write_id: Option<i64>) -> Result<MemoSummary> {
        let title = input.title.as_deref().map(checked_title).transpose()?;
        let body = input.body.as_deref().map(checked_body).transpose()?;
        let change = MemoChange {
            title: title.as_deref(),
            body: body.as_deref(),
            project_id: input.project_id,
            folder_id: None,
            confidential: input.confidential,
            base_revision,
            keep_date: false,
            replacing: input.replacing,
            always_kept: false,
        };
        let (summary, write) = self.inner.db.update_memo(id, &change)?;
        // The runs about the notes it made confidential stop now (their jobs went with the change).
        self.inner.stop_runs(&write.withdrawn);
        if write.changed || write.moved {
            let kind = if write.body_changed { MemoChangeKind::Body } else { MemoChangeKind::Meta };
            let links_changed = write.links_changed;
            self.inner.emit(CoreEvent::Memos(MemosChanged { write_id, links_changed, ..MemosChanged::one(summary.clone(), kind) }));
        }
        if write.flagged_others {
            self.inner.emit(CoreEvent::Memos(MemosChanged::many()));
        }
        Ok(summary)
    }

    /// Moves a note into the folder `folder` (#1221), or to the root of `project` (`None`: « No
    /// project ») when `folder` is `None`. A folder of another project moves the note to that
    /// project, with the project rules (a confidential project makes it confidential; leaving one
    /// never makes it public). A move within its project changes neither its `updated_at` nor its
    /// `revision`. Returns its summary, and tells the lists when it moved.
    ///
    /// # Errors
    ///
    /// An unknown note, folder or project, and an archived project.
    pub fn move_memo(&self, id: i64, folder: Option<i64>, project: Option<i64>) -> Result<MemoSummary> {
        let change = match folder {
            Some(f) => MemoChange { folder_id: Some(Some(f)), ..Default::default() },
            None => MemoChange { project_id: Some(project), folder_id: Some(None), ..Default::default() },
        };
        let (summary, write) = self.inner.db.update_memo(id, &change)?;
        self.inner.stop_runs(&write.withdrawn);
        if write.changed || write.moved {
            self.inner.emit(CoreEvent::Memos(MemosChanged::one(summary.clone(), MemoChangeKind::Meta)));
        }
        if write.flagged_others {
            self.inner.emit(CoreEvent::Memos(MemosChanged::many()));
        }
        Ok(summary)
    }

    /// Moves a note to the 30-day trash (#1169, D-018), cancels its jobs, drops waiting AI
    /// proposals and stops its runs. A blank note (no title, no body text, no attachments, no version: an
    /// empty note left by the editor) is removed at once instead of cluttering the trash, and its
    /// earlier text leaves backups within a minute.
    ///
    /// Returns whether the note went to the trash (`trashed: false` for a blank note removed at
    /// once: there is nothing to restore).
    ///
    /// # Errors
    ///
    /// Refused for an unknown or already-trashed note.
    pub fn delete_memo(&self, id: i64) -> Result<MemoDeletion> {
        let Some((withdrawn, hard_deleted)) = self.inner.db.trash_memo(id)? else { bail!("note introuvable") };
        self.inner.stop_runs(&withdrawn);
        if hard_deleted {
            crate::maintenance::backups_outdated(&self.inner.db);
        }
        self.inner.emit(CoreEvent::Memos(MemosChanged::deleted(id)));
        Ok(MemoDeletion { trashed: !hard_deleted })
    }

    /// [`Core::delete_memo`] for several notes at once (#1242): one transaction, one
    /// `MemosChanged` (several notes) at the end when something was deleted. Each note follows the
    /// rules of a single deletion (blank ones removed outright, confidential ones alike); unknown
    /// and already-trashed ids are left out (`not_found`), never an error.
    ///
    /// # Errors
    ///
    /// Refused, before anything is deleted, over [`super::MAX_BULK_IDS`] ids or with an id that is
    /// not positive.
    pub fn delete_memos(&self, ids: &[i64]) -> Result<MemosDeletion> {
        let ids = super::checked_memo_ids(ids)?;
        let out = self.inner.db.trash_memos(&ids)?;
        self.inner.stop_runs(&out.withdrawn);
        if !out.removed.is_empty() {
            crate::maintenance::backups_outdated(&self.inner.db);
        }
        if !out.trashed.is_empty() || !out.removed.is_empty() {
            self.inner.emit(CoreEvent::Memos(MemosChanged::many()));
        }
        Ok(MemosDeletion { trashed: out.trashed, removed: out.removed, not_found: out.missing })
    }

    /// [`Core::move_memo`] for several notes at once (#1242), to the same place, all or nothing in
    /// one transaction, with one `MemosChanged` (several notes) at the end when one of them moved.
    /// Unknown and trashed ids are left out (`not_found`).
    ///
    /// # Errors
    ///
    /// Refused, nothing moved, over [`super::MAX_BULK_IDS`] ids or with an id that is not positive,
    /// and for an unknown folder or project, or an archived project.
    pub fn move_memos(&self, ids: &[i64], folder: Option<i64>, project: Option<i64>) -> Result<MemosMove> {
        let ids = super::checked_memo_ids(ids)?;
        let change = match folder {
            Some(f) => MemoChange { folder_id: Some(Some(f)), ..Default::default() },
            None => MemoChange { project_id: Some(project), folder_id: Some(None), ..Default::default() },
        };
        let out = self.inner.db.move_memos(&ids, &change)?;
        self.inner.stop_runs(&out.withdrawn);
        if out.changed || out.flagged_others {
            self.inner.emit(CoreEvent::Memos(MemosChanged::many()));
        }
        Ok(MemosMove { moved: out.moved, not_found: out.missing })
    }

    /// Lists trashed notes, most recently deleted first (#1169), capped at 200 per page.
    pub fn list_trashed_memos(&self, limit: Option<i64>, offset: Option<i64>) -> Result<MemoTrashPage> {
        let limit = limit.unwrap_or(PAGE_DEFAULT).clamp(1, PAGE_MAX);
        let offset = offset.unwrap_or(0).max(0);
        let (memos, total) = self.inner.db.list_trashed_memos(limit, offset)?;
        Ok(MemoTrashPage { memos, total })
    }

    /// Restores a trashed note (#1169) with its text, tags, project, confidentiality, links, pin
    /// and attachments intact.
    ///
    /// # Errors
    ///
    /// « note introuvable » when `id` is not in the trash.
    pub fn restore_memo(&self, id: i64) -> Result<Memo> {
        let Some(withdrawn) = self.inner.db.restore_memo(id)? else { bail!("note introuvable") };
        self.inner.stop_runs(&withdrawn);
        self.inner.emit(CoreEvent::Memos(MemosChanged::many()));
        self.memo(id)
    }

    /// Permanently deletes a trashed note, releasing its unreferenced attachment files on disk
    /// and marking backups outdated so they are replaced within a minute (#1169, #1162).
    ///
    /// # Errors
    ///
    /// « note introuvable » when `id` is not in the trash.
    pub fn permanently_delete_memo(&self, id: i64) -> Result<()> {
        let Some(deleted) = self.inner.db.permanently_delete_memo(id)? else { bail!("note introuvable") };
        self.inner.stop_runs(&deleted.withdrawn);
        crate::memo_files::release(&self.inner.db, &deleted.files);
        crate::maintenance::backups_outdated(&self.inner.db);
        self.inner.emit(CoreEvent::Memos(MemosChanged::deleted(id)));
        Ok(())
    }

    /// Permanently deletes every note in the trash, releasing unreferenced attachment files and
    /// marking backups outdated (#1169, #1162). Returns how many notes were removed.
    pub fn empty_memo_trash(&self) -> Result<u64> {
        let (count, files) = self.inner.db.empty_memo_trash()?;
        if count > 0 {
            crate::memo_files::release(&self.inner.db, &files);
            crate::maintenance::backups_outdated(&self.inner.db);
            self.inner.emit(CoreEvent::Memos(MemosChanged::many()));
        }
        Ok(u64::try_from(count).unwrap_or(u64::MAX))
    }

    /// Gives the note exactly these tags, as typed (rules of [`Core::set_meeting_tags`]), and
    /// returns them as saved.
    ///
    /// # Errors
    ///
    /// Refused for an unknown note, a tag of more than 40 characters and more than 30 tags.
    pub fn set_memo_tags(&self, id: i64, tags: &[String]) -> Result<Vec<String>> {
        let tags = inbound::tags::checked_memo(tags)?;
        let saved = self.inner.db.set_memo_tags(id, &tags)?;
        self.emit_memo(id, MemoChangeKind::Meta, None, false);
        Ok(saved)
    }

    /// The notes the filter keeps, most recently changed first: the user's own list, confidential
    /// ones included, each with its body. `limit` of them: 50 by default, between 1 and 200 (#1147:
    /// unlimited before, every body of every note at once).
    ///
    /// Deprecated (`docs/contracts.md`, `list_memos`): no screen reads it since #1111; the lists use
    /// [`Core::list_memo_summaries`] and a note's body comes with [`Core::memo`].
    pub fn list_memos(&self, filter: &MemoFilter) -> Result<Vec<Memo>> {
        let limit = filter.limit.unwrap_or(PAGE_DEFAULT).clamp(1, PAGE_MAX);
        self.inner.db.list_memos(&MemoFilter { limit: Some(limit), ..filter.clone() })
    }

    /// The notes taken in meetings for the « Notes » list (#1297): a page of one row per meeting
    /// whose notepad holds text, those after `after`, `limit` of them (50 by default, between 1 and
    /// 200). Of `filter`, the query, the project, `sort`, the folder and the tag are read. What is
    /// typed during an aside is left out and a confidential meeting gives no text.
    ///
    /// # Errors
    ///
    /// When the database cannot be read.
    pub fn list_meeting_notes(
        &self,
        filter: &MemoFilter,
        after: Option<MeetingNoteCursor>,
        limit: Option<i64>,
    ) -> Result<MeetingNotesPage> {
        let limit = limit.unwrap_or(PAGE_DEFAULT).clamp(1, PAGE_MAX);
        self.inner.db.meeting_notes_page(filter, after.as_ref(), usize::try_from(limit)?)
    }

    /// A page of note summaries (no body), confidential ones included (the user's own list):
    /// most recently changed first, `limit` of them (50 by default, between 1 and 200), with the
    /// `after` of the next page when there is one. A ranked search (`ranked` and `query`) gives
    /// the 200 best matches, best first, and no next page: `limit`, `after` and `offset` are not
    /// used. `total`: how many notes the filter keeps, all pages together.
    ///
    /// # Errors
    ///
    /// « argument « createdFrom » invalide » for a `createdFrom` that is not an RFC 3339 date.
    pub fn list_memo_summaries(&self, filter: &MemoFilter) -> Result<MemoPage> {
        if let Some(refusal) = invalid_created_from(filter) {
            bail!("{refusal}");
        }
        let db = &self.inner.db;
        if filter.ranked && filter.query.is_some() {
            // One full-text match for the page and the total (#1111).
            let (memos, total) = db.ranked_memo_summaries(filter, PAGE_MAX)?;
            return Ok(MemoPage { memos, pinned: Vec::new(), next: None, total });
        }
        let total = db.count_memos(filter)?;
        let limit = filter.limit.unwrap_or(PAGE_DEFAULT).clamp(1, PAGE_MAX);
        let split_pins = filter.pins_first && filter.query.is_none() && !filter.public_only;
        let pinned = if split_pins && filter.after.is_none() && filter.offset.unwrap_or(0) == 0 {
            db.list_pinned_memo_summaries(filter)?
        } else {
            Vec::new()
        };
        // One more than the page: whether a next page exists.
        let mut memos = db.list_memo_summaries(&MemoFilter { limit: Some(limit + 1), ..filter.clone() })?;
        let more = memos.len() > usize::try_from(limit)?;
        memos.truncate(usize::try_from(limit)?);
        let sort = filter.sort.unwrap_or_default();
        let next = match memos.last().filter(|_| more) {
            Some(m) => {
                let key = match sort {
                    MemoSort::Updated => None,
                    MemoSort::Created => Some(m.created_at.clone()),
                    MemoSort::Title => Some(db.memo_title_key(m.id)?),
                };
                Some(MemoCursor { updated_at: m.updated_at.clone(), id: m.id, key })
            }
            None => None,
        };
        Ok(MemoPage { memos, pinned, next, total })
    }

    /// A note.
    ///
    /// # Errors
    ///
    /// « note introuvable » for an unknown id.
    pub fn memo(&self, id: i64) -> Result<Memo> {
        self.inner.db.memo(id)?.ok_or_else(|| anyhow!("note introuvable"))
    }

    /// The Markdown of a note, headings in the interface language (`# <title>`, its project and
    /// tags, then the body as typed).
    ///
    /// # Errors
    ///
    /// « note introuvable » for an unknown id.
    pub fn export_memo(&self, id: i64) -> Result<String> {
        crate::export::memo_markdown(&self.inner.db, id, self.inner.lang())
    }

    /// The body of note `id` for a formatted copy or a print (#1175): `body`, the text on screen,
    /// with its references read as the export reads them (`export::memo_copy_body`). Reads only.
    ///
    /// # Errors
    ///
    /// « note introuvable » for an unknown id, and a body over the note's size limit.
    pub fn render_memo_copy(&self, id: i64, body: &str) -> Result<String> {
        let memo = self.memo(id)?;
        crate::export::memo_copy_body(&self.inner.db, &memo, &checked_body(body)?, self.inner.lang())
    }

    /// Queues an AI rewrite of note `id` on request (#1084): fixes punctuation and obvious
    /// transcription errors without modifying the note until accepted. Confidential notes are
    /// rewritten by the local AI only (D-016); public notes use the `quick` tier (or the local AI
    /// when `quick` is set to `local`).
    pub fn rewrite_memo(&self, id: i64) -> Result<Memo> {
        let memo = self.inner.db.memo(id)?.ok_or_else(|| anyhow!("note introuvable"))?;
        if memo.body.trim().is_empty() {
            bail!("la note est vide");
        }
        let target = crate::rewrite::target(&self.inner, &memo)?;
        let payload = serde_json::json!({ "local": target.local_only });
        let queued = if target.local_only {
            self.inner.db.enqueue_local_memo_rewrite(id, &payload)?
        } else {
            self.inner.db.enqueue_memo_job(crate::model::JobKind::RewriteMemo, id, &payload)?
        };
        if queued.is_some() {
            self.emit_memo(id, MemoChangeKind::Meta, None, false);
            self.inner.jobs_notify.notify_one();
        }
        self.memo(id)
    }

    /// Applies the waiting rewrite proposal of note `id` and removes the proposal. Refuses with
    /// [`MemoConflict`] when `base_revision` is given and differs from the note's revision (#1152).
    pub fn accept_memo_rewrite(&self, id: i64, base_revision: Option<i64>, write_id: Option<i64>) -> Result<Memo> {
        let (summary, write) = self.inner.db.accept_memo_rewrite(id, base_revision)?;
        self.inner.stop_runs(&write.withdrawn);
        if write.changed {
            self.emit_memo(summary.id, MemoChangeKind::Body, write_id, write.links_changed);
        } else {
            self.emit_memo(summary.id, MemoChangeKind::Meta, write_id, false);
        }
        if write.flagged_others {
            self.inner.emit(CoreEvent::Memos(MemosChanged::many()));
        }
        self.memo(id)
    }

    /// Dismisses the waiting rewrite proposal of note `id` and cancels any pending or running
    /// rewrite job for it: a running one is stopped, and what it would still write is dropped.
    pub fn dismiss_memo_rewrite(&self, id: i64) -> Result<Memo> {
        let dismissed = self.inner.db.dismiss_memo_rewrite(id)?;
        self.inner.cancel_job_runs(&dismissed.running);
        if dismissed.changed {
            self.emit_memo(id, MemoChangeKind::Meta, None, false);
        }
        self.memo(id)
    }

    /// The earlier texts of note `id` (#1168), newest first, without their text.
    ///
    /// # Errors
    ///
    /// Refused for an unknown or trashed note.
    pub fn memo_versions(&self, id: i64) -> Result<Vec<MemoVersion>> {
        self.inner.db.memo_versions(id)
    }

    /// The version `version` of note `id`, with its text.
    ///
    /// # Errors
    ///
    /// Refused for an unknown or trashed note and a version it does not have (any more).
    pub fn memo_version(&self, id: i64, version: i64) -> Result<MemoVersionText> {
        self.inner.db.memo_version(id, version)
    }

    /// Deletes the history of note `id`, whose text stays; the backups that hold it are replaced
    /// within a minute (#1162). Returns how many versions it had.
    ///
    /// # Errors
    ///
    /// Refused for an unknown or trashed note.
    pub fn delete_memo_versions(&self, id: i64) -> Result<u64> {
        let n = self.inner.db.delete_memo_versions(id)?;
        if n > 0 {
            crate::maintenance::backups_outdated(&self.inner.db);
        }
        Ok(u64::try_from(n)?)
    }

    /// Queues a ✨ agent assist job on public note `id` (#1101, D-017): edit (fix, clarify,
    /// shorten, expand, translate, structure), suggest verified links, or extract to-do actions.
    /// Always refused for confidential notes or local-AI-only configurations. Replaces any
    /// earlier waiting proposal or pending assist job for `id`.
    pub fn assist_memo(
        &self,
        id: i64,
        action: crate::model::MemoAssistAction,
        selection: Option<String>,
        target_lang: Option<String>,
    ) -> Result<Memo> {
        let memo = self.inner.db.memo(id)?.ok_or_else(|| anyhow!("note introuvable"))?;
        let sel = selection.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty());
        let source = sel.as_deref().unwrap_or(&memo.body);
        if source.trim().is_empty() {
            bail!("la note est vide");
        }
        crate::assist::target(&self.inner, &memo)?;
        // A new request replaces any older waiting proposal or pending assist job, and stops a
        // running one: its answer must never land after, and over, the new one.
        let dismissed = self.inner.db.dismiss_memo_assist(id)?;
        self.inner.cancel_job_runs(&dismissed.running);
        let payload = serde_json::to_value(crate::assist::AssistPayload { action, selection: sel, target_lang })?;
        let queued = self.inner.db.enqueue_memo_job(crate::model::JobKind::AssistMemo, id, &payload)?;
        if queued.is_some() {
            self.emit_memo(id, MemoChangeKind::Meta, None, false);
            self.inner.jobs_notify.notify_one();
        }
        self.memo(id)
    }

    /// Dismisses the waiting ✨ assist proposal of note `id` and cancels any pending or running
    /// `assist_memo` job for it (#1101): a running one is stopped, and what it would still write is
    /// dropped.
    pub fn dismiss_memo_assist(&self, id: i64) -> Result<Memo> {
        let dismissed = self.inner.db.dismiss_memo_assist(id)?;
        self.inner.cancel_job_runs(&dismissed.running);
        if dismissed.changed {
            self.emit_memo(id, MemoChangeKind::Meta, None, false);
        }
        self.memo(id)
    }

    /// Pins or unpins note `id` (#1171). Local presentation only: does not change `updated_at`,
    /// `revision`, exports or `steno mcp`.
    pub fn set_memo_pinned(&self, id: i64, pinned: bool) -> Result<Memo> {
        let changed = self.inner.db.set_memo_pinned(id, pinned)?;
        if changed {
            self.emit_memo(id, MemoChangeKind::Meta, None, false);
        }
        self.memo(id)
    }

    /// Duplicates note `id` (#1171): copies its body, tags, project, folder (#1221),
    /// confidentiality and attachments into a new unpinned note titled « `<title>` (copie) » (or « `<title>` (copy) »
    /// in English). The copy's attachments name the same stored files, and its body cites them by
    /// their new ids: deleting either note leaves the other's files intact.
    ///
    /// # Errors
    ///
    /// Refused for an unknown or trashed note and for a note of an archived project.
    pub fn duplicate_memo(&self, id: i64) -> Result<Memo> {
        let src = self.memo(id)?;
        let suffix = if self.inner.lang() == "en" { " (copy)" } else { " (copie)" };
        let base = if !src.title.trim().is_empty() {
            src.title.trim().to_string()
        } else {
            self.inner.db.memo_summary(id)?.map(|s| s.first_line).unwrap_or_default()
        };
        let copy_title = if base.is_empty() {
            String::new()
        } else {
            let max_base = MAX_TITLE_CHARS.saturating_sub(suffix.chars().count());
            let trimmed: String = base.chars().take(max_base).collect();
            format!("{trimmed}{suffix}")
        };
        let inserted = self.inner.db.duplicate_memo(id, &copy_title, &src.tags)?;
        self.inner.stop_runs(&inserted.withdrawn);
        self.emit_memo(inserted.memo.id, MemoChangeKind::Body, None, inserted.cites);
        if !inserted.withdrawn.memos.is_empty() {
            self.inner.emit(CoreEvent::Memos(MemosChanged::many()));
        }
        self.memo(inserted.memo.id)
    }
}
