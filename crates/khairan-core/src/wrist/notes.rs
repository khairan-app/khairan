//! The notes said to a watch: a few seconds of sound, whose text becomes a note of the phone.

use super::{Inbox, Join, SoundKind};
use crate::core::{Core, MemoInput};
use crate::i18n::tr;
use anyhow::{Context, Result};
use std::path::PathBuf;

/// The sound of a note, all here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaidNote {
    pub id: String,
    pub file: PathBuf,
}

fn folder(id: &str) -> PathBuf {
    crate::paths::cache_dir().join(format!("wrist-{id}"))
}

impl Core {
    /// The notes whose sound is all here, put together and waiting for their text. How many there are, those still on their way
    /// included.
    ///
    /// # Errors
    ///
    /// Fails when the disk does.
    pub fn notes_of_the_watch(&self, inbox: &Inbox, join: Join<'_>) -> Result<(Vec<SaidNote>, usize)> {
        let (mut ready, mut all) = (vec![], 0);
        for id in inbox.ids() {
            let kept = inbox.kept(&id);
            let Some(head) = kept.head.as_ref().filter(|h| h.kind == SoundKind::Note && !kept.known.over) else { continue };
            if head.over && head.pieces == 0 {
                inbox.over(&id, &kept.known)?;
                continue;
            }
            all += 1;
            if head.over && kept.missing(head) == 0 {
                let to = folder(&id);
                std::fs::create_dir_all(&to)?;
                join(&head.sound(&kept, &inbox.dir(&id)), &to)?;
                ready.push(SaidNote { id, file: to.join("me.wav") });
            }
        }
        Ok((ready, all))
    }

    /// The text of one of them: it becomes a note, and its sound is erased. The answer: the note.
    ///
    /// # Errors
    ///
    /// Fails when the note cannot be written: its sound stays.
    pub fn write_note_of_the_watch(&self, inbox: &Inbox, id: &str, text: &str) -> Result<i64> {
        let kept = inbox.kept(id);
        anyhow::ensure!(kept.head.is_some() && !kept.known.over, "enregistrement de la montre illisible");
        let body = match text.trim() {
            "" => tr(
                self.inner.settings().lang(),
                "Note dite à la montre : rien n’a été entendu.",
                "Note said to the watch: nothing was heard.",
            ),
            text => text.to_string(),
        };
        let note = self.create_memo(MemoInput { body: Some(body), ..MemoInput::default() })?.id;
        inbox.over(id, &kept.known)?;
        std::fs::remove_dir_all(folder(id)).context("enregistrement de la montre illisible")?;
        Ok(note)
    }
}
