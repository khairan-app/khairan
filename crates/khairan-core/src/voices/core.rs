//! What the rest of the core calls: the commands, and the moments a meeting's voices are kept,
//! withdrawn or swept.

use super::{MIN_SECONDS, SAME_PERSON, add_sample, confirmed, person, propose, sounds_like, unit};
use crate::core::{Core, Inner};
use crate::db::Withdrawn;
use crate::events::CoreEvent;
use crate::inbound::voices_file::{Person, Sample, Waiting, WaitingVoice};
use crate::model::{Meeting, MeetingVoice, RememberedVoice, Speaker};
use crate::text::normalize;
use anyhow::Result;
use khairan_protocol::Voiceprint;
use std::collections::{BTreeSet, HashSet};

/// The names the user gave the speakers of a meeting, as compared, by label.
fn named(speakers: &[Speaker], own: &str) -> Vec<(String, String)> {
    speakers.iter().filter_map(|s| Some((s.label.clone(), confirmed(s.display_name.as_deref()?, own)?))).collect()
}

fn sample(meeting: &Meeting, voice: &WaitingVoice) -> Sample {
    Sample {
        meeting: meeting.id.clone(),
        label: voice.label.clone(),
        date: meeting.started_at.clone(),
        model: voice.model.clone(),
        vector: voice.vector.clone(),
    }
}

impl Inner {
    fn remembers_voices(&self) -> bool {
        self.settings().privacy.remember_voices
    }

    fn own_name(&self) -> String {
        normalize(&self.settings().profile.name)
    }

    /// The meeting whose voices may be kept, compared or said: the switch is on, and it is there
    /// (not in the trash) and not confidential.
    fn voice_meeting(&self, meeting_id: &str) -> Option<Meeting> {
        if !self.remembers_voices() {
            return None;
        }
        match self.db.get_meeting(meeting_id) {
            Ok(m) => m.filter(|m| !m.confidential),
            Err(e) => {
                tracing::warn!("remembered voices: meeting {meeting_id} unreadable: {e:#}");
                None
            }
        }
    }

    /// Whether a diarization of this meeting is asked for voiceprints. A meeting held in the room
    /// is read on the microphone, asides included: with one aside, nothing is kept from it.
    pub(crate) fn wants_voiceprints(&self, meeting_id: &str) -> bool {
        self.voice_meeting(meeting_id).is_some_and(|m| !m.in_person() || !self.has_asides(meeting_id))
    }

    fn has_asides(&self, meeting_id: &str) -> bool {
        let journal = crate::paths::meeting_subdir(&crate::paths::cache_dir(), meeting_id)
            .is_some_and(|dir| !crate::live::aside_spans(&dir).is_empty());
        journal
            || match self.db.segments(meeting_id, true, true) {
                Ok(segments) => segments.iter().any(|s| s.private),
                // In doubt, nothing is kept.
                Err(e) => {
                    tracing::warn!("remembered voices: sentences of meeting {meeting_id} unreadable: {e:#}");
                    true
                }
            }
    }

    /// The voices of a meeting were told apart: those with enough speech wait for a name, are
    /// compared once with the remembered people, and add to the voice of those already named.
    pub(crate) fn keep_voiceprints(&self, meeting_id: &str, voices: Vec<(String, Voiceprint)>) {
        if let Err(e) = self.try_keep_voiceprints(meeting_id, voices) {
            tracing::warn!("remembered voices: meeting {meeting_id} not kept: {e:#}");
        }
    }

    fn try_keep_voiceprints(&self, meeting_id: &str, voices: Vec<(String, Voiceprint)>) -> Result<()> {
        // Checked under the lock: a meeting made confidential meanwhile waits for it to forget.
        let store = self.voices.open();
        let Some(meeting) = self.voice_meeting(meeting_id).filter(|_| self.wants_voiceprints(meeting_id)) else {
            // Nothing to write, and nothing left of an earlier diarization.
            return store.set_waiting(meeting_id, None);
        };
        let speakers = self.db.speakers(meeting_id)?;
        let own = self.own_name();
        let named = named(&speakers, &own);
        let before = store.waiting(meeting_id);
        let mut waiting: Vec<WaitingVoice> = voices
            .into_iter()
            .filter(|(label, v)| v.seconds >= MIN_SECONDS && label != "Moi")
            .filter_map(|(label, v)| {
                let refused =
                    before.iter().flat_map(|w| &w.voices).find(|w| w.label == label).map(|w| w.refused.clone()).unwrap_or_default();
                Some(WaitingVoice { vector: unit(&v.vector)?, label, model: v.model, seconds: v.seconds, proposal: None, refused })
            })
            .collect();
        let mut people = store.people()?;
        let labels: HashSet<String> = speakers
            .iter()
            .filter(|s| s.display_name.as_deref().is_some_and(|n| !n.trim().ends_with('?')))
            .map(|s| s.label.clone())
            .collect();
        let taken: HashSet<String> = named.iter().map(|(_, key)| key.clone()).collect();
        propose(&people, &mut waiting, &labels, &taken);
        let mut learnt = false;
        for (label, key) in &named {
            if let Some(voice) = waiting.iter().find(|v| &v.label == label)
                && let Some(p) = person(&mut people, key)
                && sounds_like(p, voice).is_some_and(|c| c >= SAME_PERSON)
            {
                add_sample(p, sample(&meeting, voice));
                learnt = true;
            }
        }
        let proposed = waiting.iter().any(|v| v.proposal.is_some());
        store.set_waiting(meeting_id, Some(Waiting { told_apart_at: jiff::Timestamp::now().to_string(), voices: waiting }))?;
        if learnt {
            store.set_people(people)?;
        }
        drop(store);
        if proposed {
            // The page of the meeting, if open, reads its speakers and sentences again.
            self.emit(CoreEvent::Transcript { meeting_id: meeting_id.into() });
            self.emit(CoreEvent::MeetingsChanged);
        }
        Ok(())
    }

    /// A speaker was named by hand: a name other than the sample's takes it back, and the voice
    /// that waits under this label is remembered when asked (`remember`), or added to the person
    /// of this name when it sounds like them.
    fn voice_named(&self, meeting_id: &str, label: &str, name: &str, remember: bool) -> Result<()> {
        let store = self.voices.open();
        let mut people = store.people()?;
        let typed = normalize(name);
        let mut changed = false;
        for p in &mut people {
            if normalize(&p.name) != typed {
                let before = p.samples.len();
                p.samples.retain(|s| s.meeting != meeting_id || s.label != label);
                changed |= p.samples.len() != before;
            }
        }
        if let Some(key) = confirmed(name, &self.own_name()).filter(|_| label != "Moi")
            && let Some(meeting) = self.voice_meeting(meeting_id)
            && let Some(voice) = store.waiting(meeting_id).and_then(|w| w.voices.into_iter().find(|v| v.label == label))
            && voice.seconds >= MIN_SECONDS
        {
            match person(&mut people, &key) {
                Some(p) if remember || sounds_like(p, &voice).is_some_and(|c| c >= SAME_PERSON) => {
                    p.name = name.trim().to_string();
                    add_sample(p, sample(&meeting, &voice));
                    changed = true;
                }
                None if remember => {
                    people.push(Person {
                        id: uuid::Uuid::new_v4().to_string(),
                        name: name.trim().to_string(),
                        samples: vec![sample(&meeting, &voice)],
                    });
                    changed = true;
                }
                _ => {}
            }
        }
        if changed {
            store.set_people(people)?;
        }
        Ok(())
    }

    /// What a committed change took away: a meeting made confidential loses what waits and what
    /// was learnt from it, one deleted for good what waits.
    pub(crate) fn forget_withdrawn_voices(&self, w: &Withdrawn) {
        if w.confidential.is_empty() && w.deleted.is_empty() {
            return;
        }
        let store = self.voices.open();
        let forget = || -> Result<()> {
            for id in w.confidential.iter().chain(&w.deleted) {
                store.set_waiting(id, None)?;
            }
            if !w.confidential.is_empty() {
                let mut people = store.people()?;
                let before: usize = people.iter().map(|p| p.samples.len()).sum();
                people.iter_mut().for_each(|p| p.samples.retain(|s| !w.confidential.contains(&s.meeting)));
                if people.iter().map(|p| p.samples.len()).sum::<usize>() != before {
                    store.set_people(people)?;
                }
            }
            Ok(())
        };
        if let Err(e) = forget() {
            tracing::warn!("remembered voices: not all forgotten, the next pass tries again: {e:#}");
        }
    }

    /// Removes whatever should not be there (too old, of an unknown or confidential meeting, under
    /// a name corrected elsewhere): at start, with the maintenance, and after a restoration.
    pub(crate) fn sweep_voices(&self) {
        if let Err(e) = self.try_sweep_voices() {
            tracing::warn!("remembered voices not swept: {e:#}");
        }
    }

    fn try_sweep_voices(&self) -> Result<()> {
        let store = self.voices.open();
        store.tidy();
        if self.remembers_voices() {
            for id in store.waiting_ids() {
                match self.db.any_meeting(&id)? {
                    // Read for its age alone: past its days, it goes.
                    Some(m) if !m.confidential => drop(store.waiting(&id)),
                    _ => store.set_waiting(&id, None)?,
                }
            }
        } else {
            store.drop_all_waiting()?;
        }
        let own = self.own_name();
        let mut people = store.people()?;
        let mut removed = false;
        for p in &mut people {
            let key = normalize(&p.name);
            let mut kept = Vec::with_capacity(p.samples.len());
            for s in std::mem::take(&mut p.samples) {
                let secret = self.db.any_meeting(&s.meeting)?.is_some_and(|m| m.confidential);
                let renamed = named(&self.db.speakers(&s.meeting)?, &own).iter().any(|(label, n)| *label == s.label && *n != key);
                if secret || renamed {
                    removed = true;
                } else {
                    kept.push(s);
                }
            }
            p.samples = kept;
        }
        if removed {
            store.set_people(people)?;
        }
        Ok(())
    }

    /// The switch turned off: what waits for a name goes at once.
    pub(crate) fn drop_waiting_voices(&self) {
        if let Err(e) = self.voices.open().drop_all_waiting() {
            tracing::warn!("remembered voices: what waits for a name not deleted: {e:#}");
        }
    }

    /// « Delete everything ».
    pub(crate) fn erase_voices(&self) -> Result<()> {
        self.voices.open().erase()
    }
}

impl Core {
    /// What is known of the voices of a meeting's speakers: nothing with the switch off, in a
    /// confidential meeting or in the trash.
    ///
    /// # Errors
    ///
    /// Fails when the speakers or the remembered people cannot be read.
    pub fn meeting_voices(&self, meeting_id: &str) -> Result<Vec<MeetingVoice>> {
        self.inner.device.require_voices()?;
        let store = self.inner.voices.open();
        if self.inner.voice_meeting(meeting_id).is_none() {
            return Ok(Vec::new());
        }
        let speakers = self.inner.db.speakers(meeting_id)?;
        let named = named(&speakers, &self.inner.own_name());
        let people = store.people()?;
        let voices = store.waiting(meeting_id).map(|w| w.voices).unwrap_or_default();
        let taken: HashSet<&str> = named.iter().map(|(_, key)| key.as_str()).collect();
        let labels: BTreeSet<&str> = speakers.iter().map(|s| s.label.as_str()).chain(voices.iter().map(|v| v.label.as_str())).collect();
        let row = |label: &str| {
            let voice = voices.iter().find(|v| v.label == label);
            let name = speakers.iter().find(|s| s.label == label).and_then(|s| s.display_name.as_deref());
            let open = name.is_none_or(|n| n.trim().is_empty() || n.trim().ends_with('?'));
            MeetingVoice {
                label: label.to_string(),
                can_remember: voice.is_some(),
                remembered: named.iter().any(|(l, key)| l == label && people.iter().any(|p| normalize(&p.name) == *key)),
                proposed_name: voice
                    .filter(|_| open)
                    .and_then(|v| v.proposal.as_ref())
                    .and_then(|id| people.iter().find(|p| &p.id == id))
                    .filter(|p| !taken.contains(normalize(&p.name).as_str()))
                    .map(|p| p.name.clone()),
            }
        };
        Ok(labels.into_iter().map(row).filter(|v| v.can_remember || v.remembered).collect())
    }

    /// « No » to a proposed name: not proposed again for this voice of this meeting.
    ///
    /// # Errors
    ///
    /// Fails when the refusal cannot be written.
    pub fn refuse_voice(&self, meeting_id: &str, label: &str) -> Result<()> {
        self.inner.device.require_voices()?;
        let store = self.inner.voices.open();
        let Some(mut waiting) = store.waiting(meeting_id) else { return Ok(()) };
        if let Some(voice) = waiting.voices.iter_mut().find(|v| v.label == label)
            && let Some(refused) = voice.proposal.take()
        {
            voice.refused.push(refused);
            store.set_waiting(meeting_id, Some(waiting))?;
        }
        Ok(())
    }

    /// The people remembered, by name.
    ///
    /// # Errors
    ///
    /// Fails when their file cannot be read right now.
    pub fn list_remembered_voices(&self) -> Result<Vec<RememberedVoice>> {
        self.inner.device.require_voices()?;
        let people = self.inner.voices.open().people()?;
        let mut list: Vec<RememberedVoice> = people
            .into_iter()
            .map(|p| {
                let at = |date: &&String| date.parse::<jiff::Timestamp>().unwrap_or(jiff::Timestamp::MIN);
                let last_meeting = p.samples.iter().map(|s| &s.date).max_by_key(at).cloned().unwrap_or_default();
                let meetings: HashSet<&str> = p.samples.iter().map(|s| s.meeting.as_str()).collect();
                let meetings = u32::try_from(meetings.len()).unwrap_or(u32::MAX);
                RememberedVoice { id: p.id.clone(), name: p.name.clone(), last_meeting, meetings }
            })
            .collect();
        list.sort_by_cached_key(|p| normalize(&p.name));
        Ok(list)
    }

    /// Forgets one remembered person.
    ///
    /// # Errors
    ///
    /// Fails when the file cannot be written.
    pub fn forget_voice(&self, id: &str) -> Result<()> {
        self.inner.device.require_voices()?;
        let store = self.inner.voices.open();
        let mut people = store.people()?;
        people.retain(|p| p.id != id);
        store.set_people(people)
    }

    /// Forgets every remembered person.
    ///
    /// # Errors
    ///
    /// Fails when the file cannot be removed.
    pub fn forget_all_voices(&self) -> Result<()> {
        self.inner.device.require_voices()?;
        self.inner.voices.open().forget_people()
    }

    /// Names a speaker by hand (empty: back to its label). `remember_voice` is the box « Se souvenir
    /// de sa voix sur cet ordinateur ».
    ///
    /// # Errors
    ///
    /// Fails for an unknown meeting. The name is saved even when the voice cannot be: that is only
    /// logged.
    pub fn rename_speaker(&self, meeting_id: &str, label: &str, name: &str, remember_voice: bool) -> Result<()> {
        self.inner.db.rename_speaker(meeting_id, label, name)?;
        if let Err(e) = self.inner.voice_named(meeting_id, label, name, remember_voice) {
            tracing::warn!("remembered voices: a speaker of meeting {meeting_id} not taken into account: {e:#}");
        }
        Ok(())
    }
}
