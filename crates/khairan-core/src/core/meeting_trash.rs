//! The meetings' trash (#1258, D-022): a deleted meeting stays [`MEETING_TRASH_DAYS`] in it, where
//! nothing reads it (the `live_*` views, migration 054), before the maintenance pass removes it.

use super::{BulkOutcome, Core, checked_meeting_ids};
use crate::db::{FromTrash, TrashedRun};
use crate::events::CoreEvent;
use crate::model::{JobKind, Meeting, MeetingDeletion, MeetingTrashPage, MeetingsRestoration};
use anyhow::{Context, Result, bail};

/// Days a deleted meeting stays in the trash. Fixed: there is no setting.
pub const MEETING_TRASH_DAYS: i64 = 30;

/// Trashed meetings per page, when not asked, and at most.
const PAGE_DEFAULT: i64 = 50;
const PAGE_MAX: i64 = 200;

impl Core {
    /// Moves a meeting to the trash: invisible everywhere else, its AI work cancelled, its
    /// automatic export removed. A blank planned meeting is deleted at once (`trashed: false`).
    ///
    /// # Errors
    ///
    /// Refused for an unknown or already trashed meeting, and for one being listened to.
    pub fn trash_meeting(&self, id: &str) -> Result<MeetingDeletion> {
        let session = self.inner.db.get_meeting(id)?.map(|m| (m.agent_provider, m.agent_session_id));
        let (trashed, withdrawn) = self.inner.db.trash_meeting(id)?;
        self.inner.settle(&withdrawn);
        if !trashed {
            // As any permanent deletion.
            let (agent, session_id) = session.unwrap_or_default();
            self.forget_deleted_meetings(&[TrashedRun { id: id.to_string(), agent, session_id }]);
        }
        self.inner.emit(CoreEvent::MeetingsChanged);
        Ok(MeetingDeletion { trashed })
    }

    /// Moves these meetings to the trash in one transaction. Those [`Core::preview_delete_meetings`]
    /// leaves out (listened to, planned, unknown) are left out here too. One `MeetingsChanged`.
    ///
    /// # Errors
    ///
    /// Refused, before anything changes, over [`super::MAX_BULK_IDS`] ids or with an id that cannot
    /// be a meeting's.
    pub fn trash_meetings(&self, ids: &[String]) -> Result<BulkOutcome<String>> {
        let mut out = self.preview_delete_meetings(ids)?;
        // The preview accepts the ids already in the trash: deleting them for good is allowed.
        for id in std::mem::take(&mut out.deleted) {
            if self.inner.db.get_meeting(&id)?.is_some() {
                out.deleted.push(id);
            } else {
                out.skipped.push(super::bulk::not_found(id));
            }
        }
        if !out.deleted.is_empty() {
            let withdrawn = self.inner.db.trash_meetings(&out.deleted)?;
            self.inner.settle(&withdrawn);
            self.inner.emit(CoreEvent::MeetingsChanged);
        }
        Ok(out)
    }

    /// The trash, most recently deleted first.
    pub fn list_trashed_meetings(&self, limit: Option<i64>, offset: Option<i64>) -> Result<MeetingTrashPage> {
        let limit = limit.unwrap_or(PAGE_DEFAULT).clamp(1, PAGE_MAX);
        self.inner.db.list_trashed_meetings(limit, offset.unwrap_or(0).max(0))
    }

    /// Takes a meeting out of the trash, with everything it had; a confidential one stays so, and
    /// its automatic export is written again.
    ///
    /// # Errors
    ///
    /// « réunion introuvable » when `id` is not in the trash.
    pub fn restore_meeting(&self, id: &str) -> Result<Meeting> {
        if self.restore_meetings(&[id.to_string()])?.restored.is_empty() {
            bail!("réunion introuvable");
        }
        self.inner.db.get_meeting(id)?.context("réunion introuvable")
    }

    /// [`Core::restore_meeting`] for several, in one transaction and one `MeetingsChanged`.
    ///
    /// # Errors
    ///
    /// As [`Core::trash_meetings`].
    pub fn restore_meetings(&self, ids: &[String]) -> Result<MeetingsRestoration> {
        let ids = checked_meeting_ids(ids)?;
        let (restored, flagged) = self.inner.db.restore_meetings(&ids)?;
        self.inner.notes_flagged(flagged);
        if !restored.is_empty() {
            // One restored into a project made confidential meanwhile loses its voices.
            self.inner.sweep_voices();
            for id in &restored {
                self.export_again(id)?;
            }
            // The text of a meeting written from its recording, if it was not finished.
            self.inner.jobs_notify.notify_one();
            self.inner.emit(CoreEvent::MeetingsChanged);
        }
        let not_found = ids.into_iter().filter(|id| !restored.contains(id)).collect();
        Ok(MeetingsRestoration { restored, not_found })
    }

    /// Queues the automatic export a meeting lost on its way to the trash, when exports are on.
    pub(super) fn export_again(&self, id: &str) -> Result<()> {
        if self.inner.settings().privacy.auto_export_dir.is_some_and(|d| !d.trim().is_empty())
            && self.inner.db.get_meeting(id)?.is_some_and(|m| !m.confidential)
            && self.inner.db.get_report(id)?.is_some()
            && !self.inner.db.has_job(JobKind::Export, id, &["pending", "running"])?
        {
            self.inner.db.enqueue_job(JobKind::Export, Some(id), &serde_json::json!({}))?;
            self.inner.jobs_notify.notify_one();
        }
        Ok(())
    }

    /// Deletes a meeting of the trash for good.
    ///
    /// # Errors
    ///
    /// « réunion introuvable » when `id` is not in the trash.
    pub fn permanently_delete_meeting(&self, id: &str) -> Result<()> {
        if self.delete_from_trash(FromTrash::One(id))? == 0 {
            bail!("réunion introuvable");
        }
        Ok(())
    }

    /// Deletes for good every meeting of the trash; returns how many.
    pub fn empty_meeting_trash(&self) -> Result<usize> {
        self.delete_from_trash(FromTrash::All)
    }

    /// Permanent deletion from the trash, asked or after 30 days: everything a deletion removes,
    /// without any notification.
    fn delete_from_trash(&self, which: FromTrash<'_>) -> Result<usize> {
        let (runs, withdrawn) = self.inner.db.delete_trashed_meetings(which)?;
        if !runs.is_empty() {
            self.inner.settle(&withdrawn);
            self.forget_deleted_meetings(&runs);
            self.inner.emit(CoreEvent::MeetingsChanged);
        }
        Ok(runs.len())
    }
}

impl super::Inner {
    /// Removes the meetings trashed before `before` (RFC 3339) for good: the maintenance pass.
    pub(crate) fn purge_trashed_meetings(&self, before: &str) -> Result<usize> {
        let (runs, withdrawn) = self.db.delete_trashed_meetings(FromTrash::Before(before))?;
        if !runs.is_empty() {
            self.settle(&withdrawn);
            Core::forget_runs(&runs);
            crate::maintenance::backups_outdated(&self.db);
            self.emit(CoreEvent::MeetingsChanged);
            tracing::info!("trash: {} expired meetings permanently deleted", runs.len());
        }
        Ok(runs.len())
    }
}
