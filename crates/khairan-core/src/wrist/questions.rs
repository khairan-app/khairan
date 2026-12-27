//! The questions put from a watch while the phone records: one of those it proposes, or one said to it, whose text the phone writes.
//! The AI of a linked computer answers them as it does those put on the phone (D-023, point 10), and by the same rules.
//!
//! A question has one name from the wrist to the computer: put twice, by a watch that did not hear the answer or an app stopped in
//! between, it is still one.

use super::notes::{Said, is_over, said};
use super::{Head, Inbox, Join, Known, SoundKind, alone, inbound, read, write};
use crate::core::Core;
use crate::outside::{Asked, Stands, meeting_of};
use crate::report::text_language;
use anyhow::{Context, Result};
use jiff::{Timestamp, ZonedDateTime};
use serde::{Deserialize, Serialize};

const QUESTIONS: &str = "questions.json";
/// Those remembered: more than anybody puts in a day from a wrist.
const KEPT: usize = 40;
/// Those a wrist shows, of the last day.
const SHOWN: usize = 3;
const DAY: i64 = 24 * 3600;

/// A question put from the wrist. What became of it is in the request of the same name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Put {
    id: String,
    meeting: String,
    /// Seconds since 1970.
    at: i64,
    /// Why no computer has it; empty: nothing was heard.
    #[serde(default)]
    lost: Option<String>,
}

/// A question that was said to the watch, and is not written yet.
struct Spoken {
    id: String,
    meeting: String,
    /// When its last word was said.
    at: ZonedDateTime,
    known: Known,
}

/// The meeting that a question is about.
fn about(head: &Head) -> Option<&str> {
    head.key.as_deref().and_then(meeting_of)
}

/// The clock of a watch may be ahead of the one of its phone: nothing is said tomorrow.
fn said_at(head: &Head) -> ZonedDateTime {
    let now = ZonedDateTime::now();
    let at = head.clock(head.seconds).map(|at| at.with_time_zone(now.time_zone().clone()));
    at.filter(|at| *at < now).unwrap_or(now)
}

impl Inbox {
    fn put(&self) -> Vec<Put> {
        read(&self.folder.join(QUESTIONS)).unwrap_or_default()
    }

    /// The last one first.
    fn remember(&self, put: Put) -> std::io::Result<()> {
        let _alone = alone();
        std::fs::create_dir_all(&self.folder)?;
        let mut all = self.put();
        all.retain(|other| other.id != put.id);
        all.insert(0, put);
        all.truncate(KEPT);
        write(&self.folder.join(QUESTIONS), &all)
    }

    /// Whether the question `id` was put from the wrist.
    #[must_use]
    pub fn has_question(&self, id: &str) -> bool {
        self.put().iter().any(|put| put.id == id)
    }

    /// The questions whose sound was not made a text yet.
    fn questions(&self) -> Vec<(String, Head, bool)> {
        let of = |(id, kept): (String, super::Kept)| {
            let whole = kept.head.as_ref().is_some_and(|h| h.pieces > 0 && kept.is_whole(h));
            Some((id, kept.head.filter(|h| h.kind == SoundKind::Question)?, whole))
        };
        self.under_way().into_iter().filter_map(of).collect()
    }

    fn spoken(&self, id: &str) -> Result<Spoken> {
        let kept = self.kept(id);
        let head = kept.head.filter(|h| h.kind == SoundKind::Question);
        let head = head.context("enregistrement de la montre illisible")?;
        let meeting = about(&head).context("enregistrement de la montre illisible")?;
        Ok(Spoken { id: id.into(), meeting: meeting.into(), at: said_at(&head), known: kept.known })
    }
}

impl Core {
    /// The questions said to a watch whose sound is all here, put together and waiting for their text. One about a meeting that is
    /// confidential, or gone, is forgotten: no text of it is written.
    ///
    /// # Errors
    ///
    /// Fails when the disk or the database does.
    pub fn questions_of_the_watch(&self, inbox: &Inbox, join: Join<'_>) -> Result<Vec<Said>> {
        for (id, head, _) in inbox.questions() {
            if !self.is_public(&head)? {
                is_over(inbox, &id, &inbox.kept(&id).known)?;
            }
        }
        // The one of its meeting, which the phone is writing too.
        let language = |head: &Head| {
            let meeting = about(head).map(|meeting| self.inner.db.get_meeting(meeting)).transpose()?.flatten();
            meeting.map_or_else(|| Ok(self.inner.settings().live_language()), |meeting| text_language(&self.inner, &meeting))
        };
        Ok(said(inbox, SoundKind::Question, language, join)?.0)
    }

    fn is_public(&self, head: &Head) -> Result<bool> {
        about(head).map_or(Ok(false), |meeting| self.inner.db.is_public_meeting(meeting))
    }

    /// The text of one of them: it is put to the computer, and its sound is erased.
    ///
    /// # Errors
    ///
    /// Fails when it cannot be kept: its sound stays.
    pub fn put_question_of_the_watch(&self, inbox: &Inbox, id: &str, text: &str) -> Result<()> {
        if text.trim().is_empty() {
            return self.leave_question_of_the_watch(inbox, id, "");
        }
        let said = inbox.spoken(id)?;
        self.put_from_the_wrist(inbox, id, &said.meeting, text, &said.at)?;
        is_over(inbox, id, &said.known)
    }

    /// One of them goes to nobody: the wrist is told `why`, or that nothing was heard when that is empty. Its sound is erased.
    ///
    /// # Errors
    ///
    /// Fails when that cannot be kept: its sound stays.
    pub fn leave_question_of_the_watch(&self, inbox: &Inbox, id: &str, why: &str) -> Result<()> {
        let Spoken { id, meeting, at, known } = inbox.spoken(id)?;
        inbox.remember(Put { id: id.clone(), meeting, at: at.timestamp().as_second(), lost: Some(why.into()) })?;
        is_over(inbox, &id, &known)
    }

    /// Puts the question `text` about the meeting `key` names, under the name `id` that the watch gave it. `false`: no computer
    /// will answer it, and the wrist is told why.
    ///
    /// # Errors
    ///
    /// Fails for something no watch of Khairan says, and when the disk does.
    pub fn ask_from_the_wrist(&self, inbox: &Inbox, id: &str, key: &str, text: &str) -> Result<bool> {
        let meeting = meeting_of(key).filter(|_| inbound::valid_id(id)).context("réunion introuvable")?;
        self.put_from_the_wrist(inbox, id, meeting, text, &ZonedDateTime::now())
    }

    fn put_from_the_wrist(&self, inbox: &Inbox, id: &str, meeting: &str, text: &str, at: &ZonedDateTime) -> Result<bool> {
        let asked = self.ask_a_computer(|db| db.sync_ask_once(id, &khairan_protocol::iso8601(at), meeting, text));
        let lost = asked.as_ref().err().map(|why| self.inner.device.says(self.inner.lang(), &format!("{why:#}")));
        inbox.remember(Put { id: id.into(), meeting: meeting.into(), at: at.timestamp().as_second(), lost })?;
        Ok(asked.is_ok())
    }

    /// The last questions put from the wrist in the day before `now`, the last one first, as the wrist may show them. Nothing is
    /// said of one whose meeting became confidential or went to the trash, nor of one that was given up.
    ///
    /// # Errors
    ///
    /// Fails when the database cannot be read.
    pub fn asked_from_the_wrist(&self, inbox: &Inbox, now: Timestamp) -> Result<Vec<Asked>> {
        let mut all = vec![];
        for (id, head, _) in inbox.questions().into_iter().filter(|(.., whole)| *whole) {
            if self.is_public(&head)? {
                all.push(Asked::new(&id, head.key.unwrap_or_default(), Stands::Writes));
            }
        }
        for put in inbox.put().into_iter().filter(|put| now.as_second() - put.at < DAY) {
            if all.len() >= SHOWN {
                break;
            }
            if all.iter().any(|other| other.id == put.id) || !self.inner.db.is_public_meeting(&put.meeting)? {
                continue;
            }
            let request = self.inner.db.get_request(&put.id)?.map(|r| self.inner.localized_request(r));
            all.extend(match request.filter(|r| r.meeting_id.as_ref() == Some(&put.meeting)) {
                Some(request) => Asked::of(&put.meeting, &request),
                None => put.lost.map(|why| Asked::lost(&put.id, &put.meeting, &why)),
            });
        }
        all.truncate(SHOWN);
        Ok(all)
    }
}

#[cfg(test)]
#[path = "questions_tests.rs"]
mod tests;
