//! The notes said to a watch: a few seconds of sound, whose text becomes a note of the phone.

use super::{Head, Inbox, Join, Known, SoundKind};
use crate::core::{Core, MemoInput};
use crate::i18n::tr;
use anyhow::{Context, Result};
use std::path::PathBuf;

/// A few words said to a watch, whose sound is all here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Said {
    pub id: String,
    pub file: PathBuf,
    /// The language they are written in (ISO 639-1).
    pub language: String,
}

fn folder(id: &str) -> PathBuf {
    crate::paths::cache_dir().join(format!("wrist-{id}"))
}

/// The sounds of this `kind` that are all here, put together and waiting for their text, in the `language` of each. How many
/// there are, those still on their way included.
pub(super) fn said(
    inbox: &Inbox,
    kind: SoundKind,
    language: impl Fn(&Head) -> Result<String>,
    join: Join<'_>,
) -> Result<(Vec<Said>, usize)> {
    let (mut ready, mut all) = (vec![], 0);
    for (id, kept) in inbox.under_way() {
        let Some(head) = kept.head.as_ref().filter(|h| h.kind == kind) else { continue };
        if head.over && head.pieces == 0 {
            inbox.over(&id, &kept.known)?;
            continue;
        }
        all += 1;
        if kept.is_whole(head) {
            let to = folder(&id);
            std::fs::create_dir_all(&to)?;
            join(&head.sound(&kept, &inbox.dir(&id)), &to)?;
            ready.push(Said { id, file: to.join("me.wav"), language: language(head)? });
        }
    }
    Ok((ready, all))
}

/// The text of the sound `id` is written, or nobody wants it: it is erased.
pub(super) fn is_over(inbox: &Inbox, id: &str, known: &Known) -> Result<()> {
    inbox.over(id, known)?;
    match std::fs::remove_dir_all(folder(id)) {
        // It was not put together, or the system took it back.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        erased => erased.context("enregistrement de la montre illisible"),
    }
}

impl Core {
    /// The notes whose sound is all here, put together and waiting for their text. How many there are, those still on their way
    /// included.
    ///
    /// # Errors
    ///
    /// Fails when the disk does.
    pub fn notes_of_the_watch(&self, inbox: &Inbox, join: Join<'_>) -> Result<(Vec<Said>, usize)> {
        said(inbox, SoundKind::Note, |_| Ok(self.inner.settings().live_language()), join)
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
        is_over(inbox, id, &kept.known)?;
        Ok(note)
    }
}
