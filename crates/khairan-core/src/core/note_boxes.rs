//! The checkboxes written in notes, listed in « Décisions & actions » and ticked from there
//! (#1324). Ticking one is an ordinary change of its note.

use super::Core;
use super::memos::{MemoConflict, MemoInput};
use crate::db::note_boxes::ticked;
use crate::model::{MemoSummary, NoteBoxFilter, NoteBoxesPage};
use anyhow::Result;

impl Core {
    /// A page of the notes that hold checkboxes, most recently changed first. Confidential notes
    /// and notes in the trash are left out.
    ///
    /// # Errors
    ///
    /// The database cannot be read.
    pub fn list_note_boxes(&self, filter: &NoteBoxFilter) -> Result<NoteBoxesPage> {
        self.inner.db.list_note_boxes(filter)
    }

    /// Ticks or unticks the box of line `line` of the note `id`, read at `revision` with the words
    /// `text`, as [`Core::update_memo_as`] changes a note.
    ///
    /// # Errors
    ///
    /// [`MemoConflict`] when the note changed since `revision` or that box is not there, and then
    /// nothing is written; an unknown or trashed note.
    pub fn tick_note_box(&self, id: i64, revision: i64, line: u32, text: &str, done: bool, write_id: Option<i64>) -> Result<MemoSummary> {
        let memo = self.memo(id)?;
        if memo.revision != revision {
            return Err(MemoConflict.into());
        }
        let body = ticked(&memo.body, line, text, done).ok_or(MemoConflict)?;
        self.update_memo_as(id, MemoInput { body: Some(body), ..Default::default() }, Some(revision), write_id)
    }
}
