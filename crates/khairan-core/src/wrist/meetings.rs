//! The meetings a watch recorded: made here, on the phone, from the first word the watch says of them.

use super::{Head, Inbox, Kept, Known, SoundKind};
use crate::core::{Core, Inner};
use crate::events::CoreEvent;
use crate::inbound::wrist::Why;
use crate::model::{Meeting, ROOM};
use anyhow::{Context, Result};
use jiff::{SignedDuration, ZonedDateTime};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

/// A minute: what a whole piece lasts.
const PIECE_S: f64 = 60.0;

/// The sound of a recording, to be put back together.
#[derive(Debug, Clone, PartialEq)]
pub struct Sound {
    pub stretches: Vec<SoundStretch>,
    /// In seconds of the recording.
    pub asides: Vec<(f64, Option<f64>)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SoundStretch {
    /// When the microphone was opened (RFC 3339).
    pub day: String,
    /// Samples to leave out at the beginning.
    pub skip: u32,
    /// Samples it lasts; what its pieces hold, if the watch was stopped before it could say.
    pub samples: Option<u64>,
    /// `None`: a piece that will never come.
    pub pieces: Vec<Option<PathBuf>>,
}

/// A meeting whose sound is not all on the phone.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct OnWatch {
    pub meeting: String,
    /// Seconds still to come of what is recorded.
    pub left_s: f64,
    /// The watch still records.
    pub going_on: bool,
}

/// Puts the sound of a recording in the folder of its meeting, as the phone's own microphone would have.
pub type Join<'a> = &'a dyn Fn(&Sound, &Path) -> Result<()>;

fn seconds(samples: u64) -> f64 {
    #[expect(clippy::cast_precision_loss, reason = "fewer samples than two days hold")]
    let samples = samples as f64;
    samples / 16_000.0
}

impl Head {
    /// When each stretch began: the second of the recording, the time of day.
    fn openings(&self) -> Vec<(f64, ZonedDateTime)> {
        let mut at = 0.0;
        let mut all = vec![];
        for s in &self.stretches {
            // Checked when it came.
            if let Some(day) = khairan_protocol::parse_rfc3339(&s.day) {
                all.push((at, day));
            }
            at += s.samples.map_or(0.0, seconds);
        }
        all
    }

    /// The time of day of the second `t`.
    pub(super) fn clock(&self, t: f64) -> Option<ZonedDateTime> {
        let (at, day) = self.openings().into_iter().take_while(|(at, _)| *at <= t).last()?;
        day.checked_add(SignedDuration::try_from_secs_f64((t - at).max(0.0)).ok()?).ok()
    }

    fn ended_at(&self) -> Option<String> {
        Some(khairan_protocol::iso8601(&self.clock(self.seconds)?))
    }

    pub(super) fn sound(&self, kept: &Kept, dir: &Path) -> Sound {
        let ends = self.stretches.iter().skip(1).map(|s| s.piece).chain([self.pieces]);
        let stretches = self.stretches.iter().zip(ends).map(|(s, end)| SoundStretch {
            day: s.day.clone(),
            skip: s.skip,
            samples: s.samples,
            pieces: (s.piece..end).map(|n| kept.pieces.contains(&n).then(|| dir.join(format!("{n}.aac")))).collect(),
        });
        Sound { stretches: stretches.collect(), asides: self.asides.clone() }
    }

    fn is_aside(&self, t: f64) -> bool {
        self.asides.iter().any(|(from, to)| t >= *from && to.is_none_or(|to| t <= to))
    }
}

impl Core {
    /// Takes in what a watch sent: makes its meetings, and gives the text to write of those whose sound is all here. To be
    /// called when something came and when a meeting changed. The answer: the meetings that wait for their watch.
    ///
    /// # Errors
    ///
    /// Fails when the database cannot be read. One recording that cannot be taken waits for the next time.
    pub fn take_in_wrist(&self, inbox: &Inbox, join: Join<'_>) -> Result<Vec<OnWatch>> {
        static ONE: Mutex<()> = Mutex::new(());
        let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
        inbox.clean(std::time::SystemTime::now());
        let mut waiting = vec![];
        for id in inbox.ids() {
            match take(&self.inner, inbox, &id, join) {
                Ok(on_watch) => waiting.extend(on_watch),
                Err(e) => tracing::error!("a recording of a watch waits: {e:#}"),
            }
        }
        Ok(waiting)
    }

    /// The user no longer waits for what is left on the watch: the text is written from what came.
    ///
    /// # Errors
    ///
    /// Fails for a meeting that waits for no watch.
    pub fn go_without_the_watch(&self, inbox: &Inbox, meeting_id: &str) -> Result<()> {
        let all = inbox.ids().into_iter().map(|id| (inbox.kept(&id).known, id));
        let of = |known: &Known| !known.over && known.meeting.as_deref() == Some(meeting_id);
        let (known, id) = all.into_iter().find(|(known, _)| of(known)).context("cette réunion n'attend rien de votre montre")?;
        Ok(inbox.known(&id, &Known { without: true, ..known })?)
    }
}

fn take(inner: &Inner, inbox: &Inbox, id: &str, join: Join<'_>) -> Result<Option<OnWatch>> {
    let (mut kept, dir) = (inbox.kept(id), inbox.dir(id));
    let Some(head) = kept.head.take().filter(|_| !kept.known.over) else { return Ok(None) };
    if head.kind != SoundKind::Meeting {
        return Ok(None);
    }
    if head.pieces == 0 && head.over {
        if let Some(meeting) = kept.known.meeting.as_ref().filter(|_| kept.known.made) {
            inner.db.nothing_on_the_watch(meeting)?;
            inner.emit(CoreEvent::MeetingsChanged);
        }
        inbox.over(id, &kept.known)?;
        return Ok(None);
    }
    if !kept.known.made {
        make(inner, inbox, id, &head, &mut kept.known)?;
    }
    let meeting = kept.known.meeting.clone().context("enregistrement de la montre illisible")?;
    let Some(m) = inner.db.any_meeting(&meeting)? else {
        // Deleted for good: nobody will hear it.
        inbox.over(id, &kept.known)?;
        return Ok(None);
    };
    if kept.known.secret != m.confidential {
        kept.known.secret = m.confidential;
        inbox.known(id, &kept.known)?;
    }
    if inner.db.get_meeting(&meeting)?.is_none() {
        // In the trash: it goes on if it comes back.
        return Ok(None);
    }
    let ended_at = head.ended_at().context("enregistrement de la montre illisible")?;
    let missing = kept.missing(&head);
    // Before anything else: a meeting without a text to come would go to the other devices as it is.
    if inner.db.waits_for_a_watch(&meeting, &ended_at)? {
        inner.emit(CoreEvent::MeetingsChanged);
    }
    if (head.over && missing == 0) || kept.known.without {
        let to = crate::paths::meeting_subdir(&crate::paths::cache_dir(), &meeting).context("identifiant de réunion invalide")?;
        std::fs::create_dir_all(&to)?;
        join(&head.sound(&kept, &dir), &to)?;
        let marks: Vec<_> =
            head.marks.iter().filter_map(|at| Some((*at, khairan_protocol::iso8601(&head.clock(*at)?), head.is_aside(*at)))).collect();
        let cut = (head.why == Some(Why::Killed) || kept.known.without).then_some(head.seconds);
        inner.db.sound_of_a_watch_is_here(&meeting, &ended_at, &marks, cut)?;
        inbox.over(id, &kept.known)?;
        inner.jobs_notify.notify_one();
        inner.emit(CoreEvent::MeetingsChanged);
        return Ok(None);
    }
    #[expect(clippy::cast_precision_loss, reason = "a few thousand pieces")]
    let here = f64::from(head.pieces) - missing as f64;
    Ok(Some(OnWatch { meeting, left_s: (head.seconds - here * PIECE_S).max(0.0), going_on: !head.over }))
}

/// The meeting the user chose on the watch, or a new one.
fn make(inner: &Inner, inbox: &Inbox, id: &str, head: &Head, known: &mut Known) -> Result<()> {
    let (_, day) = head.openings().into_iter().next().context("enregistrement de la montre illisible")?;
    let started = khairan_protocol::iso8601(&day);
    let asked = match (&known.meeting, &head.key) {
        // An app stopped here made it, or was about to.
        (Some(meeting), _) => inner.db.any_meeting(meeting)?,
        (None, Some(key)) => asked(inner, key, &started)?,
        (None, None) => None,
    };
    let ours = known.meeting.is_some();
    match asked {
        Some(m) if m.status == "planned" => {
            known.meeting = Some(m.id.clone());
            inbox.known(id, known)?;
            inner.settle(&inner.db.planned_was_held(&m.id, &started, ROOM)?);
        }
        Some(_) if ours => {}
        // It is already held, or recorded by the phone: this is another recording of it.
        other => {
            let secret = head.key.as_ref().is_some_and(|k| k.starts_with("secret:"));
            let title = other.as_ref().and_then(|m| m.title.clone());
            let meeting = match &known.meeting {
                Some(chosen) => chosen.clone(),
                None => inner.db.new_meeting_id(&day, title.as_deref())?,
            };
            known.meeting = Some(meeting.clone());
            inbox.known(id, known)?;
            let settings = inner.settings();
            let flagged = inner.db.insert_meeting(&Meeting {
                id: meeting,
                title_source: Some(other.as_ref().and_then(|m| m.title_source.clone()).unwrap_or_else(|| "inferred".into())),
                title: Some(title.unwrap_or_else(|| crate::live::inferred_title(&day, settings.lang()))),
                started_at: started,
                ended_at: head.ended_at(),
                status: "ended".into(),
                confidential: secret || other.as_ref().is_some_and(|m| m.confidential),
                agent_provider: None,
                agent_session_id: None,
                correlation: Some(settings.correlation.mode),
                call_app: Some(ROOM.into()),
                project_id: other.as_ref().and_then(|m| m.project_id),
            })?;
            inner.notes_flagged(flagged);
        }
    }
    known.made = true;
    Ok(inbox.known(id, known)?)
}

/// The meeting of `key`, planned if it was only in the calendar.
fn asked(inner: &Inner, key: &str, started: &str) -> Result<Option<Meeting>> {
    match key.split_once(':') {
        Some(("meeting", id)) => inner.db.get_meeting(id),
        Some(("event", id)) => match inner.db.meeting_for_event(id)? {
            Some(meeting) => inner.db.get_meeting(&meeting),
            None => {
                let there = inner.calendar_cache.lock().unwrap_or_else(PoisonError::into_inner).iter().any(|e| e.id == id);
                if there { crate::planning::plan_meeting(inner, "", started, Some(id)).map(Some) } else { Ok(None) }
            }
        },
        _ => Ok(None),
    }
}

#[cfg(test)]
#[path = "meetings_tests.rs"]
mod tests;
