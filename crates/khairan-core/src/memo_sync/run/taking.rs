//! A folder that this device keeps from now on, whose files another one may have written ([`crate::memo_sync::plan::taking`]).
//! What a file says and its note once was is late: the note stays as it is, and the pass that follows writes the file. What the
//! note never was is the user's own: it goes to the note, or beside it when the note changed too.

use super::{MemoConflict, Pass, disk, is_named_after, rendered_body, stem_of};
use crate::db::device_sync::{Past, Said};
use crate::db::memo_sync::SyncRow;
use crate::inbound::links::without_addresses;
use crate::inbound::tags;
use crate::inbound::text::single_line;
use crate::memo_sync::format::{DiskNote, addresses, parse_file, relabelled};
use crate::memo_sync::plan::instant;
use crate::model::Memo;
use anyhow::{Context, Result};

/// The revision at which a note was synced when its file was taken as it was: it may already say what the note does.
const UNCHECKED: i64 = -1;

/// How many times a note that changes meanwhile is read again.
const MAX_TRIES: usize = 5;

/// Whether the two hold the same tags.
fn same_tags(a: &[String], b: &[String]) -> bool {
    let keys = |list: &[String]| {
        let mut keys: Vec<String> = list.iter().map(|tag| tags::key(tag)).collect();
        keys.sort();
        keys
    };
    keys(a) == keys(b)
}

/// Whether the text of the file `n` is the one the note `memo` has: its file says it with other addresses, and has at its
/// head what an import had put at the top of the text.
fn same_text(n: &DiskNote, memo: &Memo) -> bool {
    without_addresses(&n.body) == without_addresses(rendered_body(&memo.body, &n.extras.join("\n")))
}

impl Pass<'_> {
    /// Whether nobody wrote in the file `n` of the note `memo`: its text (`text`, once read) is the note's, or one that the
    /// note had since the user's devices exchange it.
    pub(super) fn is_late(&self, memo: &Memo, n: &DiskNote, text: &str) -> Result<bool> {
        self.is_known(&self.db().sync_past_of(memo.id)?, memo, n, text)
    }

    fn is_known(&self, past: &Past, memo: &Memo, n: &DiskNote, text: &str) -> Result<bool> {
        Ok(same_text(n, memo) || past.has(Said::Text(&n.body)) || self.db().memo_had_text(memo.id, text)?)
    }

    /// The text of the file `n` of the note `memo`, at `rel`: whoever wrote it has other addresses for the same things.
    fn as_here(&mut self, n: &DiskNote, memo: &Memo, rel: &str) -> Result<String> {
        let (db, base) = (self.db().clone(), self.rows.get(&memo.id).cloned());
        let (text, _) = self.copies.read_back(&db, &relabelled(&n.body, &memo.body), memo, rel, base.as_ref())?;
        Ok(text)
    }

    /// The file `rel` is the one of the note `id`: see the module.
    pub(super) fn meet(&mut self, id: i64, rel: &str) -> Result<()> {
        let mut tries = 1;
        loop {
            match self.meet_now(id, rel) {
                Err(e) if MemoConflict::find(&e) && tries < MAX_TRIES => tries += 1,
                met => return met,
            }
        }
    }

    fn meet_now(&mut self, id: i64, rel: &str) -> Result<()> {
        let (read, n) = self.read_of(rel)?;
        let db = self.db().clone();
        if db.is_memo_secret(id)? {
            // It became confidential meanwhile.
            return self.leave(id, rel, true);
        }
        let trashed = db.trashed_memo(id)?;
        let was_trashed = trashed.is_some();
        let mut memo = trashed.or(db.memo(id)?).context("note introuvable")?;
        let base = self.rows.get(&id).cloned();
        let (past, text) = (db.sync_past_of(id)?, self.as_here(&n, &memo, rel)?);
        let is_late = self.is_known(&past, &memo, &n, &text)?;
        // The file was written from what the note is now, wherever it was: what else it says was changed in it.
        let is_of_now = base.as_ref().is_some_and(|b| b.synced_revision == memo.revision)
            || n.updated.as_deref().and_then(instant).is_some_and(|at| instant(&memo.updated_at) == Some(at));
        if was_trashed {
            if is_late && (self.link.taken || base.as_ref().is_some_and(|row| row.rel_path.as_deref() == Some(rel))) {
                // It was thrown away while another device kept the folder: its file goes to the vault's trash.
                self.put_away(rel, true)?;
                self.rows.entry(id).or_insert_with(|| SyncRow {
                    memo_id: id,
                    link_id: self.link.id,
                    synced_revision: memo.revision,
                    synced_title: memo.title.clone(),
                    ..Default::default()
                });
                return self.without_file(id);
            }
            if !is_late && !is_of_now {
                // The note stays there as the user last had it: what they wrote in its file is a note of its own.
                return self.leave(id, rel, true);
            }
            self.core.restore_memo(id)?;
            self.report.applied += 1;
            memo = db.memo(id)?.context("note introuvable")?;
        }
        let is_beside = !is_late && !is_of_now;
        if is_beside {
            self.keep_beside(&memo, rel, &n, &relabelled(&n.body, &memo.body))?;
        }

        // The name of a file is its note's title, when it has one.
        let stem = single_line(&stem_of(rel), 500);
        let is_untitled = memo.title.trim().is_empty();
        let (says, is_its_own) = match &n.title {
            Some(title) => (title, *title == memo.title),
            None => (&stem, is_named_after(&stem, &memo.title)),
        };
        let title = (is_of_now && !is_its_own && (n.title.is_some() || !is_untitled) && !past.has_name(says)).then(|| says.clone());
        let tags = if !n.has_front_matter || is_beside || same_tags(&n.tags, &memo.tags) || past.has(Said::Tags(&n.tags)) {
            None
        } else if is_of_now {
            Some(n.tags.clone())
        } else {
            let has: Vec<String> = memo.tags.iter().map(|tag| tags::key(tag)).collect();
            Some(memo.tags.iter().chain(n.tags.iter().filter(|tag| !has.contains(&tags::key(tag)))).cloned().collect())
        };
        let body = (!is_late && is_of_now).then_some(text);

        // The row says what the file does, so that the next step names it, places it and writes it as the note is.
        let named = match &title {
            Some(title) => title,
            None if is_its_own || (is_untitled && !past.has_name(&stem)) => &memo.title,
            None => says,
        };
        let mut row = self.row_for(id, rel, &read, &n, base.as_ref(), named);
        row.synced_revision = UNCHECKED;
        row.refs = addresses(body.as_deref().unwrap_or(&memo.body));
        if title.is_some() || body.is_some() || tags.is_some() {
            let (_, write) = db.apply_synced_edit(id, title.as_deref(), body.as_deref(), tags.as_deref(), memo.revision, &row)?;
            self.core.inner.stop_runs(&write.withdrawn);
            self.report.applied += usize::from(write.changed);
        }
        db.upsert_sync_row(&row)?;
        self.rows.insert(id, row);
        Ok(())
    }

    /// The file `rel` is of no note of the link: the note `id` is somewhere else, is confidential or has another file. It goes to
    /// the vault's trash, or for good. A text the user wrote in it is a note of its own, and so is whatever it says when no device
    /// wrote it (`is_ours`), or none may have but this one.
    pub(super) fn leave(&mut self, id: i64, rel: &str, is_ours: bool) -> Result<()> {
        let (_, n) = self.read_of(rel)?;
        let db = self.db().clone();
        let is_public = !db.is_memo_secret(id)?;
        let memo = db.trashed_memo(id)?.or(db.memo(id)?).context("note introuvable")?;
        let text = self.as_here(&n, &memo, rel)?;
        let is_late = db.device_sync_state()?.is_some() && self.is_late(&memo, &n, &text)?;
        if is_public && !(is_late && is_ours) {
            return self.import_all(&[(rel, None)]).pop().map_or(Ok(()), |(_, e)| Err(e));
        }
        if !is_late {
            self.keep_beside(&memo, rel, &n, &relabelled(&n.body, &memo.body))?;
        }
        self.put_away(rel, is_public)
    }

    /// Takes the file `rel` out of the folder: to the vault's trash (`to_trash`), or for good when its note is confidential.
    pub(super) fn put_away(&mut self, rel: &str, to_trash: bool) -> Result<()> {
        disk::remove_file(&self.root, rel, to_trash)?;
        self.report.wrote += 1;
        self.report.removed_secret += usize::from(!to_trash);
        Ok(())
    }

    /// Whether the file `rel`, taken as it was, already says what `text` would: nothing is written then.
    pub(super) fn says_already(&self, row: &SyncRow, rel: &str, text: &str) -> bool {
        if row.synced_revision != UNCHECKED || row.rel_path.as_deref() != Some(rel) {
            return false;
        }
        let (read, _) = disk::read_note_bytes(&self.root, rel);
        let is_as_read = row.disk_sha256.as_deref() == Some(read.sha256.as_str());
        let dates = |n: &DiskNote| [&n.created, &n.updated].map(|at| at.as_deref().and_then(instant));
        read.note.is_ok_and(|its| {
            let ours = parse_file(text.as_bytes());
            is_as_read
                && dates(&its) == dates(&ours)
                && same_tags(&its.tags, &ours.tags)
                && (&its.uid, &its.title, &its.extras, &its.body) == (&ours.uid, &ours.title, &ours.extras, &ours.body)
        })
    }

    /// The file of `row` is as the note `memo` is.
    pub(super) fn found_as_it_is(&mut self, row: &SyncRow, memo: &Memo) -> Result<()> {
        let row = SyncRow {
            note_sha256: row.disk_sha256.clone(),
            synced_revision: memo.revision,
            synced_title: memo.title.clone(),
            refs: addresses(&memo.body),
            ..row.clone()
        };
        self.db().upsert_sync_row(&row)?;
        self.rows.insert(row.memo_id, row);
        Ok(())
    }
}
