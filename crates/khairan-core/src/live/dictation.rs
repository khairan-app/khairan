//! Voice dictation coordinator (#1083): starts, stops and cancels dictations through the
//! audio sidecar, enforces the 400 ms minimum hold and 10-minute auto-stop cap, refuses
//! dictation during in-person meetings, inherits and propagates live-meeting confidentiality,
//! and creates dictated notes (`source = "dictated"`) or delivers text to an open note editor.
//! When that editor closes before the text comes, it hands the dictation over and the core appends
//! the text to the note itself; a transcription that never ends is cancelled after
//! [`TRANSCRIBE_DEADLINE`].
//!
//! « Dicter ici » (#1085) is a dictation whose text goes where the cursor is, in the app in front:
//! the core asks the sidecar to insert it (`insert_text`) and waits for `inserted`. What could not
//! be inserted becomes a dictated note, except in front of a password field. Its text is in no
//! event, no log and no window.

use super::*;
use crate::db::memos::MemoChange;
use crate::events::{DictationStatus, MemosChanged};
use khairan_protocol::{INSERT_TEXT_MAX_BYTES, InsertMode, InsertOutcome};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ActivePhase {
    Recording,
    Transcribing,
    /// The sidecar was asked to insert the text ([`ActiveDictation::inserting`]).
    Inserting,
}

/// Where the text of a dictation goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Destination {
    NewNote,
    /// A note open in an editor.
    Note(i64),
    /// Where the cursor is, in the app in front.
    Cursor,
}

impl Destination {
    fn memo_id(self) -> Option<i64> {
        match self {
            Destination::Note(id) => Some(id),
            Destination::NewNote | Destination::Cursor => None,
        }
    }
}

/// A text the sidecar is inserting, kept until it says how that went.
pub(super) struct Inserting {
    text: String,
    deadline: Instant,
}

pub(super) struct ActiveDictation {
    pub(super) id: String,
    pub(super) destination: Destination,
    pub(super) hold: bool,
    pub(super) meeting_id: Option<String>,
    pub(super) started_at: Instant,
    pub(super) phase: ActivePhase,
    /// The meeting was confidential while the words were said.
    pub(super) confidential_meeting: bool,
    pub(super) inserting: Option<Inserting>,
    /// When the transcription started (the deadline counts from there).
    pub(super) transcribing_since: Option<Instant>,
    /// Its text waits for the first download of the live model, as the sidecar said.
    pub(super) waits_for_model: bool,
    /// The editor of the target note closed (`hand_over_dictation`): the core appends the text to
    /// the note instead of handing it to an editor.
    pub(super) handed_over: bool,
}

/// Text of a finished dictation delivered on `steno://dictation` for the editor of its target
/// note, which may have closed before the event reached it. A `hand_over_dictation` for that id
/// appends it to the note; the next dictation forgets it.
pub(super) struct UndeliveredDictation {
    pub(super) id: String,
    pub(super) memo_id: i64,
    pub(super) text: String,
}

/// How long the core waits for a transcription before cancelling it and reporting an error. It is
/// generous: it covers the transcription of a 10-minute dictation on a slow computer. The user can
/// cancel sooner.
pub(super) const TRANSCRIBE_DEADLINE: Duration = Duration::from_secs(15 * 60);

/// The same for a dictation that waits for the first download of the live model: 490 MB take 16 minutes at 4 Mbit/s, more
/// than an hour at 1 Mbit/s. The sidecar gives up by itself a download that no longer moves.
pub(super) const DOWNLOAD_DEADLINE: Duration = Duration::from_secs(2 * 60 * 60);

/// Error shown when [`TRANSCRIBE_DEADLINE`] passes (translated in `i18n_messages`).
const TRANSCRIBE_TIMED_OUT: &str = "La transcription de la dictée n'a pas abouti à temps : dictée annulée.";

/// How long the sidecar gets to answer `insert_text`, plus one second per thousand characters. It
/// waits up to 2 s for the shortcut's keys to be let go before it types.
const INSERT_DEADLINE: Duration = Duration::from_secs(15);

/// Preview length for the "Dictated note" notification body (characters).
const NOTIFY_PREVIEW_CHARS: usize = 120;

fn dictation_preview(text: &str) -> String {
    crate::inbound::text::single_line(text, NOTIFY_PREVIEW_CHARS)
}

/// Why a dictation for the cursor is in a note, in French and in English; `None` once it was typed. On Windows the text is
/// meant for a window rather than an app, and only a window opened as an administrator refuses it.
pub(super) fn why_kept(outcome: InsertOutcome, windows: bool) -> Option<(&'static str, &'static str)> {
    Some(match outcome {
        InsertOutcome::Done => return None,
        InsertOutcome::Moved if windows => (
            "Vous avez changé de fenêtre avant la fin : le texte est dans une note.",
            "You switched windows before the end: the text is in a note.",
        ),
        InsertOutcome::Moved => (
            "Vous avez changé d’app avant la fin : le texte est dans une note.",
            "You switched apps before the end: the text is in a note.",
        ),
        InsertOutcome::Denied if windows => (
            "Windows empêche Khairan d’écrire dans la fenêtre au premier plan, sans doute ouverte en tant qu’administrateur. Le texte est dans une note.",
            "Windows keeps Khairan from typing into the window in front, probably opened as an administrator. The text is in a note.",
        ),
        InsertOutcome::Denied => (
            "Autorisez Khairan dans Réglages Système › Confidentialité et sécurité › Accessibilité. Le texte est dans une note.",
            "Allow Khairan in System Settings › Privacy & Security › Accessibility. The text is in a note.",
        ),
        InsertOutcome::Partial => {
            ("La saisie s’est interrompue : le texte entier est dans une note.", "Typing stopped halfway: the whole text is in a note.")
        }
        InsertOutcome::Unsupported => (
            "L’insertion n’est pas encore possible sur ce système : le texte est dans une note.",
            "Inserting text is not possible on this system yet: the text is in a note.",
        ),
        InsertOutcome::Failed | InsertOutcome::Protected => {
            ("Le texte n’a pas pu être inséré : il est dans une note.", "The text could not be inserted: it is in a note.")
        }
    })
}

impl Session {
    /// Plays a short sound cue on the configured feedback device (never into the call app).
    pub(super) fn play_cue(&self, sound: &str) -> bool {
        let s = self.inner.settings();
        if s.voice.feedback == "none" || self.sidecar.is_none() {
            return false;
        }
        let device = match (s.voice.feedback.as_str(), &s.voice.feedback_device) {
            (_, Some(d)) => Some(Some(d.clone())),
            ("headset", None) => headset_default(&self.inner.audio_devices.lock().unwrap_or_else(|e| e.into_inner())).map(Some),
            _ => Some(None),
        };
        if let Some(device) = device {
            self.send(SidecarCommand::Play { sound: sound.into(), device });
        }
        true
    }

    fn dictation_confidential_now(&self, meeting_id: Option<&str>, memo_id: Option<i64>) -> bool {
        // Fail closed on read error so a DB error can never expose a confidential note's text.
        let meeting_conf = match meeting_id {
            Some(id) => match self.inner.db.get_meeting(id) {
                Ok(Some(m)) => m.confidential,
                Ok(None) => false,
                Err(e) => {
                    tracing::warn!("cannot read meeting {id} confidentiality for dictation: {e:#}");
                    true
                }
            },
            None => false,
        };
        let memo_conf = match memo_id {
            Some(id) => match self.inner.db.memo(id) {
                Ok(Some(m)) => m.confidential,
                Ok(None) => false,
                Err(e) => {
                    tracing::warn!("cannot read note {id} confidentiality for dictation: {e:#}");
                    true
                }
            },
            None => false,
        };
        meeting_conf || memo_conf
    }

    pub(super) fn start_dictation(&mut self, memo_id: Option<i64>, hold: bool) -> Result<DictationStatus> {
        self.begin_dictation(memo_id.map_or(Destination::NewNote, Destination::Note), hold)
    }

    /// Starts a dictation whose text goes where the cursor is, in the app in front at its end.
    pub(super) fn start_dictation_here(&mut self, hold: bool) -> Result<DictationStatus> {
        self.begin_dictation(Destination::Cursor, hold)
    }

    fn begin_dictation(&mut self, destination: Destination, hold: bool) -> Result<DictationStatus> {
        let memo_id = destination.memo_id();
        if self.meeting.as_ref().is_some_and(Meeting::in_person) {
            bail!("Dictée indisponible pendant une réunion en personne");
        }
        if self.dictation.is_some() {
            bail!("une dictée est déjà en cours");
        }
        if self.sidecar.is_none() {
            bail!("la capture audio n'est pas disponible (sidecar absent)");
        }
        if let Some(mid) = memo_id
            && self.inner.db.memo(mid)?.is_none()
        {
            bail!("note introuvable");
        }

        self.next_dictation_id += 1;
        let id = format!("d-{}", self.next_dictation_id);
        let s = self.inner.settings();
        let language = match &self.meeting {
            Some(m) => crate::report::meeting_language(&self.inner, m)?.unwrap_or_else(|| s.live_language()),
            None => s.live_language(),
        };
        let vocabulary = s.audio.vocabulary.clone();
        let meeting_id = self.meeting.as_ref().map(|m| m.id.clone());
        let confidential_meeting = self.dictation_confidential_now(meeting_id.as_deref(), None);
        let confidential = self.dictation_confidential_now(meeting_id.as_deref(), memo_id);

        let _ = self.play_cue("dictate");
        let insert = destination == Destination::Cursor;
        self.send(SidecarCommand::DictateStart { id: id.clone(), language, vocabulary, insert });

        self.dictation_undelivered = None;
        self.dictation = Some(ActiveDictation {
            id: id.clone(),
            destination,
            hold,
            meeting_id,
            started_at: Instant::now(),
            phase: ActivePhase::Recording,
            confidential_meeting,
            inserting: None,
            transcribing_since: None,
            waits_for_model: self.model_notice.is_some(),
            handed_over: false,
        });
        let status = DictationStatus {
            id: Some(id),
            state: "recording".into(),
            memo_id,
            text: None,
            confidential,
            error: None,
            level: Some(self.levels.me),
        };
        self.inner.set_dictation_state(status.clone());
        Ok(status)
    }

    /// Stops the active dictation (`force`: ignore the 400 ms short-hold guard, e.g. for the
    /// 10-minute auto-stop cap or when a meeting ends mid-dictation).
    pub(super) fn stop_dictation(&mut self, force: bool) -> Result<()> {
        let Some(d) = self.dictation.as_ref() else {
            return Ok(());
        };
        if d.phase != ActivePhase::Recording {
            return Ok(());
        }
        let min_hold = Duration::from_millis(khairan_protocol::DICTATE_MIN_MS);
        if !force && d.hold && d.started_at.elapsed() < min_hold {
            let id = d.id.clone();
            self.dictation = None;
            self.send(SidecarCommand::DictateCancel { id });
            self.inner.set_dictation_state(DictationStatus::default());
            return Ok(());
        }
        let (id, memo_id, meeting_id) = (d.id.clone(), d.destination.memo_id(), d.meeting_id.clone());
        if let Some(active) = self.dictation.as_mut() {
            active.phase = ActivePhase::Transcribing;
            active.transcribing_since = Some(Instant::now());
        }
        self.send(SidecarCommand::DictateStop { id: id.clone() });
        let confidential = self.dictation_confidential_now(meeting_id.as_deref(), memo_id);
        self.inner.set_dictation_state(DictationStatus {
            id: Some(id),
            state: "transcribing".into(),
            memo_id,
            text: None,
            confidential,
            error: None,
            level: None,
        });
        Ok(())
    }

    /// Cancels the active dictation, recording or transcribing: nothing is saved or inserted.
    pub(super) fn cancel_dictation(&mut self) -> Result<()> {
        let Some(d) = self.dictation.take() else {
            return Ok(());
        };
        self.send(SidecarCommand::DictateCancel { id: d.id });
        self.inner.set_dictation_state(DictationStatus::default());
        Ok(())
    }

    /// The editor of the dictation `id`'s target note is closing before the text reached it: the
    /// core appends the text to the note itself. A recording dictation is stopped first (its words
    /// are kept); a text already delivered on `steno://dictation`, which that editor never saw,
    /// is appended now. The editor only calls this when it has not inserted the text, so the text
    /// is written once. Without a target note, the core saves the text anyway: nothing to do.
    pub(super) fn hand_over_dictation(&mut self, id: &str) -> Result<()> {
        if let Some(d) = self.dictation.as_mut().filter(|d| d.id == id) {
            if d.destination.memo_id().is_none() {
                return Ok(());
            }
            d.handed_over = true;
            if d.phase == ActivePhase::Recording {
                self.stop_dictation(true)?;
            }
            return Ok(());
        }
        if self.dictation_undelivered.as_ref().is_some_and(|u| u.id == id)
            && let Some(u) = self.dictation_undelivered.take()
        {
            self.append_handed_over(&u.id, u.memo_id, &u.text);
        }
        Ok(())
    }

    /// Appends the text of a handed-over dictation to its note and tells the user where it went.
    /// Should the note be gone or keep changing, the text becomes a new dictated note instead, so
    /// it is never lost.
    fn append_handed_over(&mut self, id: &str, memo_id: i64, text: &str) {
        let (memo_id, confidential, appended) = match self.inner.append_dictation_to_memo(memo_id, text) {
            Ok(summary) => (summary.id, summary.confidential, true),
            Err(e) => {
                tracing::warn!("dictated text not appended to note {memo_id}, saved as a new note: {e:#}");
                let confidential = self.dictation_confidential_now(None, Some(memo_id));
                match self.inner.insert_dictated_memo(text, None, confidential) {
                    Ok(memo) => (memo.id, memo.confidential, false),
                    Err(e) => {
                        tracing::warn!("dictated text could not be saved: {e:#}");
                        self.inner.set_dictation_state(DictationStatus {
                            id: Some(id.to_string()),
                            state: "error".into(),
                            memo_id: Some(memo_id),
                            text: None,
                            confidential: true,
                            error: Some(format!("{e:#}")),
                            level: None,
                        });
                        return;
                    }
                }
            }
        };
        // No text in the status: an editor of that note reloads it from `steno://memos`.
        self.inner.set_dictation_state(DictationStatus {
            id: Some(id.to_string()),
            state: "done".into(),
            memo_id: Some(memo_id),
            text: None,
            confidential,
            error: None,
            level: None,
        });
        let body = if confidential {
            self.inner.tr("Texte dicté enregistré dans une note confidentielle.", "Dictated text saved in a confidential note.")
        } else {
            dictation_preview(text)
        };
        let title = if appended {
            self.inner.tr("Dictée ajoutée à la note", "Dictation added to the note")
        } else {
            self.inner.tr("Note dictée", "Dictated note")
        };
        self.inner.emit(CoreEvent::Notify { title, body, route: Some(format!("/notes/{memo_id}")) });
    }

    /// Hands off an active recording dictation BEFORE sending `SidecarCommand::Stop` (so the
    /// sidecar finishes collecting and transcribing the dictation rather than dropping it) or
    /// `SidecarCommand::Start` (so a stand-alone dictation releases the microphone first).
    pub(super) fn handoff_dictation_for_stop(&mut self) {
        if self.dictation.as_ref().is_some_and(|d| d.phase == ActivePhase::Recording) {
            let _ = self.stop_dictation(true);
        }
    }

    pub(super) fn check_dictation_cap(&mut self, now: Instant) {
        let cap = Duration::from_secs(khairan_protocol::DICTATE_MAX_SECONDS);
        if self.dictation.as_ref().is_some_and(|d| d.phase == ActivePhase::Recording && now.saturating_duration_since(d.started_at) >= cap)
        {
            tracing::info!("dictation reached the {}-second limit: stopping automatically", khairan_protocol::DICTATE_MAX_SECONDS);
            let _ = self.stop_dictation(true);
        }
        let overdue = self.dictation.as_ref().filter(|d| d.phase == ActivePhase::Transcribing).and_then(|d| {
            let limit = if d.waits_for_model { DOWNLOAD_DEADLINE } else { TRANSCRIBE_DEADLINE };
            d.transcribing_since.filter(|t| now.saturating_duration_since(*t) >= limit).map(|_| (d.id.clone(), limit))
        });
        if let Some((id, limit)) = overdue {
            tracing::warn!("dictation {id} still transcribing after {} s: cancelled", limit.as_secs());
            self.send(SidecarCommand::DictateCancel { id });
            self.on_dictation_error(TRANSCRIBE_TIMED_OUT);
        }
        let unanswered = self.dictation.as_ref().filter(|d| d.inserting.as_ref().is_some_and(|i| now >= i.deadline)).map(|d| d.id.clone());
        if let Some(id) = unanswered {
            tracing::warn!("dictation {id}: no answer to the insertion");
            self.send(SidecarCommand::DictateCancel { id: id.clone() });
            self.on_inserted(&id, InsertOutcome::Failed.as_str());
        }
    }

    pub(super) fn on_dictation_phase(&mut self, id: &str, state: &str) {
        let Some(d) = self.dictation.as_mut() else { return };
        if d.id != id || d.phase == ActivePhase::Inserting {
            return;
        }
        let (memo_id, meeting_id) = (d.destination.memo_id(), d.meeting_id.clone());
        match state {
            "recording" if d.phase != ActivePhase::Recording => {
                d.phase = ActivePhase::Recording;
            }
            "transcribing" if d.phase != ActivePhase::Transcribing => {
                d.phase = ActivePhase::Transcribing;
                d.transcribing_since = Some(Instant::now());
                let confidential = self.dictation_confidential_now(meeting_id.as_deref(), memo_id);
                self.inner.set_dictation_state(DictationStatus {
                    id: Some(id.to_string()),
                    state: "transcribing".into(),
                    memo_id,
                    text: None,
                    confidential,
                    error: None,
                    level: None,
                });
            }
            _ => {}
        }
    }

    pub(super) fn on_dictation_level(&mut self, me: f64) {
        let Some(d) = &self.dictation else { return };
        if d.phase != ActivePhase::Recording {
            return;
        }
        let status = {
            let mut st = self.inner.dictation_state.lock().unwrap_or_else(|e| e.into_inner());
            if st.state != "recording" || st.id.as_deref() != Some(&d.id) {
                return;
            }
            st.level = Some(me);
            st.clone()
        };
        self.inner.emit(CoreEvent::Dictation(status));
    }

    pub(super) fn on_dictation_done(&mut self, id: String, raw_text: String) {
        if !self.dictation.as_ref().is_some_and(|d| d.id == id && d.inserting.is_none()) {
            return;
        }
        let Some(d) = self.dictation.take() else { return };
        let target = d.destination.memo_id();
        let cleaned = crate::inbound::text::clean_dictation(&raw_text, crate::core::MEMO_MAX_BODY_BYTES);
        if cleaned.is_empty() {
            self.inner.set_dictation_state(DictationStatus {
                id: Some(id),
                state: "empty".into(),
                memo_id: target,
                text: None,
                confidential: false,
                error: None,
                level: None,
            });
            if target.is_none() || d.handed_over {
                let body = if d.destination == Destination::Cursor {
                    self.inner.tr("Rien n’a été tapé.", "Nothing was typed.")
                } else {
                    self.inner.tr("Aucune note enregistrée.", "No note saved.")
                };
                self.inner.emit(CoreEvent::Notify { title: self.inner.tr("Rien entendu", "Nothing heard"), body, route: None });
            }
            return;
        }
        self.live_model_is_ready();
        if d.destination == Destination::Cursor {
            self.insert_at_cursor(d, cleaned);
            return;
        }

        // Re-check the meeting's latest project and confidentiality right at save time (#1083).
        let (meeting_project, meeting_conf) = self.meeting_of_dictation(d.meeting_id.as_deref());

        if let Some(target_id) = target {
            let mut is_conf = meeting_conf;
            match self.inner.db.memo(target_id) {
                Ok(Some(memo)) => {
                    is_conf |= memo.confidential;
                    if meeting_conf && !memo.confidential {
                        let change = MemoChange { confidential: Some(true), ..Default::default() };
                        match self.inner.db.update_memo(target_id, &change) {
                            Ok((_, write)) => {
                                self.inner.stop_runs(&write.withdrawn);
                                if write.changed || write.flagged_others {
                                    self.inner.emit(CoreEvent::Memos(MemosChanged::many()));
                                }
                            }
                            Err(e) => tracing::warn!("cannot flag target note {target_id} confidential after dictation: {e:#}"),
                        }
                    }
                    self.record_dictated_memo(d.meeting_id.as_deref(), target_id);
                }
                Ok(None) => {}
                Err(e) => {
                    tracing::warn!("cannot read target note {target_id} after dictation: {e:#}");
                    is_conf = true;
                }
            }
            if d.handed_over {
                self.append_handed_over(&id, target_id, &cleaned);
                return;
            }
            self.dictation_undelivered = Some(UndeliveredDictation { id: id.clone(), memo_id: target_id, text: cleaned.clone() });
            self.inner.set_dictation_state(DictationStatus {
                id: Some(id),
                state: "done".into(),
                memo_id: Some(target_id),
                text: Some(cleaned),
                confidential: is_conf,
                error: None,
                level: None,
            });
            return;
        }

        match self.inner.insert_dictated_memo(&cleaned, meeting_project, meeting_conf) {
            Ok(memo) => {
                self.record_dictated_memo(d.meeting_id.as_deref(), memo.id);
                let confidential = memo.confidential;
                self.inner.set_dictation_state(DictationStatus {
                    id: Some(id),
                    state: "done".into(),
                    memo_id: Some(memo.id),
                    // Never put confidential note text into a standalone dictation status payload.
                    text: (!confidential).then_some(cleaned.clone()),
                    confidential,
                    error: None,
                    level: None,
                });
                let body = if confidential {
                    self.inner.tr("Note confidentielle enregistrée.", "Confidential note saved.")
                } else {
                    dictation_preview(&cleaned)
                };
                self.inner.emit(CoreEvent::Notify {
                    title: self.inner.tr("Note dictée", "Dictated note"),
                    body,
                    route: Some(format!("/notes/{}", memo.id)),
                });
            }
            Err(e) => {
                tracing::warn!("dictated note could not be saved: {e:#}");
                self.inner.set_dictation_state(DictationStatus {
                    id: Some(id),
                    state: "error".into(),
                    memo_id: None,
                    text: None,
                    confidential: meeting_conf,
                    error: Some(format!("{e:#}")),
                    level: None,
                });
            }
        }
    }

    /// A note written while its meeting is listened to is one of the meeting's.
    fn record_dictated_memo(&self, meeting_id: Option<&str>, memo_id: i64) {
        if let Some(mid) = meeting_id
            && self.meeting.as_ref().is_some_and(|m| m.id == mid)
        {
            self.inner.live_dictated_memos.lock().unwrap_or_else(|e| e.into_inner()).entry(mid.into()).or_default().push(memo_id);
        }
    }

    /// The meeting of the dictation, or the one listened to now, is confidential, or was while the
    /// words were said: they stay off the clipboard, which may leave the computer. A meeting that
    /// cannot be read counts as confidential.
    fn clipboard_forbidden(&self, d: &ActiveDictation) -> bool {
        d.confidential_meeting
            || [d.meeting_id.as_deref(), self.meeting.as_ref().map(|m| m.id.as_str())].into_iter().flatten().any(|id| {
                match self.inner.db.get_meeting(id) {
                    Ok(Some(m)) => m.confidential,
                    Ok(None) => true,
                    Err(e) => {
                        tracing::warn!("cannot read meeting {id} before pasting a dictation: {e:#}");
                        true
                    }
                }
            })
    }

    /// Asks the sidecar to put `text` where the cursor is. `d` stays the active dictation until
    /// `inserted`.
    fn insert_at_cursor(&mut self, mut d: ActiveDictation, text: String) {
        if text.len() > INSERT_TEXT_MAX_BYTES {
            self.end_insertion(&d, &text, InsertOutcome::Failed);
            return;
        }
        let mode = match self.inner.settings().audio.dictation_insertion {
            InsertMode::Paste if !self.clipboard_forbidden(&d) => InsertMode::Paste,
            InsertMode::Paste | InsertMode::Type => InsertMode::Type,
        };
        if !self.send(SidecarCommand::InsertText { id: d.id.clone(), text: text.clone(), mode }) {
            self.end_insertion(&d, &text, InsertOutcome::Failed);
            return;
        }
        let deadline = Instant::now() + INSERT_DEADLINE + Duration::from_millis(text.chars().count() as u64);
        d.phase = ActivePhase::Inserting;
        d.inserting = Some(Inserting { text, deadline });
        self.dictation = Some(d);
    }

    /// The sidecar's answer to `insert_text`; an outcome this version does not know is a failure.
    pub(super) fn on_inserted(&mut self, id: &str, outcome: &str) {
        if !self.dictation.as_ref().is_some_and(|d| d.id == id && d.inserting.is_some()) {
            return;
        }
        let Some(mut d) = self.dictation.take() else { return };
        let Some(Inserting { text, .. }) = d.inserting.take() else { return };
        self.end_insertion(&d, &text, InsertOutcome::parse(outcome).unwrap_or(InsertOutcome::Failed));
    }

    fn end_insertion(&mut self, d: &ActiveDictation, text: &str, outcome: InsertOutcome) {
        tracing::info!("dictation {} insertion: {} ({} characters)", d.id, outcome.as_str(), text.chars().count());
        // It may be a password: neither typed nor kept.
        if outcome == InsertOutcome::Protected {
            self.cursor_dictation_done(d, None);
            self.inner.emit(CoreEvent::Notify {
                title: self.inner.tr("Rien n’a été tapé", "Nothing was typed"),
                body: self.inner.tr(
                    "Un champ protégé, comme un mot de passe, était devant : le texte n’est ni tapé ni gardé.",
                    "A protected field, such as a password, was in front: the text is neither typed nor kept.",
                ),
                route: None,
            });
            return;
        }
        let why = why_kept(outcome, cfg!(windows));
        if why.is_none() && !self.inner.settings().audio.dictation_keep_copy {
            self.cursor_dictation_done(d, None);
            return;
        }
        let (project, meeting_conf) = self.meeting_of_dictation(d.meeting_id.as_deref());
        match self.inner.insert_dictated_memo(text, project, meeting_conf || d.confidential_meeting) {
            Ok(memo) => {
                self.record_dictated_memo(d.meeting_id.as_deref(), memo.id);
                self.cursor_dictation_done(d, Some(memo.confidential));
                if let Some((fr, en)) = why {
                    self.inner.emit(CoreEvent::Notify {
                        title: self.inner.tr("Dictée gardée dans une note", "Dictation kept in a note"),
                        body: self.inner.tr(fr, en),
                        route: Some(format!("/notes/{}", memo.id)),
                    });
                }
            }
            Err(e) => {
                tracing::warn!("dictated note could not be saved: {e:#}");
                self.inner.set_dictation_state(DictationStatus {
                    id: Some(d.id.clone()),
                    state: "error".into(),
                    memo_id: None,
                    text: None,
                    confidential: meeting_conf,
                    error: Some(format!("{e:#}")),
                    level: None,
                });
                self.inner.emit(CoreEvent::Notify {
                    title: self.inner.tr("Dictée non gardée", "Dictation not kept"),
                    body: self.inner.tr("La note n’a pas pu être enregistrée.", "The note could not be saved."),
                    route: None,
                });
            }
        }
    }

    /// The state of a finished dictation for the cursor: its phase and nothing of its text.
    fn cursor_dictation_done(&mut self, d: &ActiveDictation, confidential: Option<bool>) {
        self.inner.set_dictation_state(DictationStatus {
            id: Some(d.id.clone()),
            state: "done".into(),
            memo_id: None,
            text: None,
            confidential: confidential.unwrap_or(d.confidential_meeting),
            error: None,
            level: None,
        });
    }

    /// Project and confidentiality of the dictation's meeting, as they are now: a meeting that
    /// cannot be read counts as confidential.
    fn meeting_of_dictation(&self, meeting_id: Option<&str>) -> (Option<i64>, bool) {
        match meeting_id.map(|mid| (mid, self.inner.db.get_meeting(mid))) {
            Some((_, Ok(Some(m)))) => (m.project_id, m.confidential),
            Some((_, Ok(None))) | None => (None, false),
            Some((mid, Err(e))) => {
                tracing::warn!("cannot read meeting {mid} when saving dictation: {e:#}");
                (None, true)
            }
        }
    }

    pub(super) fn on_dictation_error(&mut self, message: &str) {
        // While the text is being inserted, `inserted` (or its deadline) says how it ends.
        if self.dictation.as_ref().is_some_and(|d| d.inserting.is_some()) {
            return;
        }
        let Some(d) = self.dictation.take() else { return };
        let target = d.destination.memo_id();
        self.inner.set_dictation_state(DictationStatus {
            id: Some(d.id),
            state: "error".into(),
            memo_id: target,
            text: None,
            confidential: false,
            error: Some(message.to_string()),
            level: None,
        });
        // No editor shows it (none was involved, or it closed): a notification does.
        if target.is_none() || d.handed_over {
            let route = message.to_lowercase().contains("micro").then(|| "/settings?section=audio".to_string());
            let lang = self.inner.settings().lang();
            let title = if d.destination == Destination::Cursor {
                self.inner.tr("Impossible de dicter", "Could not dictate")
            } else {
                self.inner.tr("Impossible de dicter une note", "Could not dictate a note")
            };
            self.inner.emit(CoreEvent::Notify { title, body: crate::i18n_messages::localize(lang, message), route });
        }
    }

    pub(super) fn on_dictation_sidecar_exit(&mut self) {
        // A text already transcribed is not lost with the sidecar that was inserting it.
        if let Some(id) = self.dictation.as_ref().filter(|d| d.inserting.is_some()).map(|d| d.id.clone()) {
            self.on_inserted(&id, InsertOutcome::Failed.as_str());
            return;
        }
        let Some(d) = self.dictation.take() else { return };
        self.inner.set_dictation_state(DictationStatus {
            id: Some(d.id),
            state: "error".into(),
            memo_id: d.destination.memo_id(),
            text: None,
            confidential: false,
            error: Some("le sidecar audio s'est arrêté".into()),
            level: None,
        });
    }
}
