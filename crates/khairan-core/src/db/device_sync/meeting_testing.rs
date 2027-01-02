#![cfg(test)]
//! What the tests of the finished meetings share.

use super::objects;
use super::testing::*;
use crate::db::shares::{ImportedMeeting, local_text};
use crate::db::{ContinuedAction, Db, NewChapter, NewNote, NewSegment, NewSummary};
use crate::device_sync::exchange::{ANSWER_BYTES, Engine, PAGE_OBJECTS};
use crate::device_sync::state::Kind;
use crate::device_sync::wire::Want;
use crate::model::{CorrelationMode, Meeting, NewAction};
use crate::share::{FORMAT, ImportOptions, ImportOutcome, KIND_MEETING};
use serde_json::{Value, from_value, json};
use std::time::Duration;

/// When the meetings of the tests start and end.
pub(super) const START: &str = "2026-12-01T09:30:00+01:00";
pub(super) const END: &str = "2026-12-01T10:30:00+01:00";

/// A finished meeting called `title`, where `said` was said, a sentence every ten seconds.
pub(crate) fn meeting(db: &Db, title: &str, said: &[&str]) -> String {
    let start = khairan_protocol::parse_rfc3339(START).unwrap();
    let id = db.new_meeting_id(&start, Some(title)).unwrap();
    ignore(
        db.insert_meeting(&Meeting {
            id: id.clone(),
            title: Some(title.into()),
            title_source: Some("user".into()),
            started_at: START.into(),
            ended_at: Some(END.into()),
            status: "done".into(),
            confidential: false,
            agent_provider: None,
            agent_session_id: None,
            correlation: None,
            call_app: Some("teams".into()),
            project_id: None,
        })
        .unwrap(),
    );
    for text in said {
        say(db, &id, text);
    }
    id
}

/// The meeting that `db` listens to, started two minutes ago.
pub(crate) fn live(db: &Db, title: Option<&str>) -> String {
    let start = jiff::Timestamp::now() - jiff::SignedDuration::from_mins(2);
    let start = start.to_zoned_datetime(jiff::tz::TimeZone::UTC);
    let id = db.new_meeting_id(&start, title).unwrap();
    ignore(
        db.insert_meeting(&Meeting {
            id: id.clone(),
            title: title.map(Into::into),
            title_source: title.map(|_| "user".into()),
            started_at: khairan_protocol::iso8601(&start),
            ended_at: None,
            status: "live".into(),
            confidential: false,
            agent_provider: None,
            agent_session_id: None,
            correlation: None,
            call_app: Some("teams".into()),
            project_id: None,
        })
        .unwrap(),
    );
    id
}

/// Imports the file of `meeting` that a colleague wrote at `exported`.
pub(super) fn import_file(db: &Db, exported: &str, meeting: &Value, options: &ImportOptions) -> anyhow::Result<ImportOutcome> {
    let manifest = json!({
        "format": FORMAT, "version": 1, "kind": KIND_MEETING, "exported_at": exported, "sender": "Inès", "transcript": true,
        "meetings": [meeting["share_id"]],
    });
    let imported = ImportedMeeting {
        manifest: &from_value(manifest)?,
        meeting: &from_value(meeting.clone())?,
        options,
        confidential: options.confidential,
        fallback_title: "Réunion importée",
        correlation: CorrelationMode::default(),
    };
    Ok(db.import_shared_meeting(&imported)?.0)
}

/// One more sentence of the meeting `id`: its row.
pub(super) fn say(db: &Db, id: &str, text: &str) -> i64 {
    let spoken = i32::try_from(db.any_segments(id).unwrap().len()).unwrap();
    let at = f64::from(spoken) * 10.0;
    let sentence = NewSegment {
        meeting_id: id.into(),
        ts: format!("2026-12-01T09:{:02}:{:02}+01:00", 30 + spoken / 6, spoken % 6 * 10),
        t0: Some(at),
        t1: Some(at + 4.5),
        channel: "them".into(),
        speaker: "Eux-1".into(),
        text: text.into(),
        private: false,
        is_echo: false,
    };
    db.insert_segment(&sentence).unwrap().id
}

/// The row of the sentence number `seq` that is to be seen.
pub(crate) fn sentence(db: &Db, id: &str, seq: i64) -> i64 {
    db.segments(id, false, false).unwrap().iter().find(|s| s.seq == seq).unwrap_or_else(|| panic!("no sentence {seq}")).id
}

/// The user corrects the sentence number `seq`.
pub(super) fn correct(db: &Db, id: &str, seq: i64, text: &str) {
    ignore(db.edit_segment_text(sentence(db, id, seq), Some(text)).unwrap().unwrap());
}

/// The sentence number `seq` becomes an aside.
pub(super) fn hide(db: &Db, id: &str, seq: i64) {
    run(db, "UPDATE segments SET private=1 WHERE id=?1", &[&sentence(db, id, seq)]);
}

/// The sentences to be seen, as the user reads them: their number and their text.
pub(super) fn transcript(db: &Db, id: &str) -> Vec<String> {
    db.segments(id, false, false).unwrap().iter().map(|s| format!("{} {}", s.seq, s.text)).collect()
}

/// A line of the notepad, typed a minute after the start.
pub(super) fn line(db: &Db, id: &str, text: &str) -> i64 {
    line_at(db, id, text, "2026-12-01T08:31:00Z")
}

/// A line of the notepad, typed at `at`: the computer writes it in its own zone, and orders the lines by it.
pub(super) fn line_at(db: &Db, id: &str, text: &str, at: &str) -> i64 {
    let ts = local_text(at);
    let line = NewNote { meeting_id: id, text, source: "user", kind: "text", at_s: Some(60.25), private: false, ts: Some(&ts) };
    db.insert_note(&line).unwrap().id
}

/// The lines of the notepad, in their order.
pub(super) fn lines(db: &Db, id: &str) -> Vec<String> {
    db.notes(id).unwrap().into_iter().map(|n| n.text).collect()
}

/// The summary job writes the summary of the meeting `id`, with these decisions and actions (`owner:
/// text`), each from the first sentence.
pub(crate) fn summarize(db: &Db, id: &str, markdown: &str, decisions: &[&str], actions: &[&str]) {
    let decisions: Vec<String> = decisions.iter().map(|d| (*d).to_string()).collect();
    let actions: Vec<NewAction> = actions
        .iter()
        .map(|a| {
            let (owner, text) = a.split_once(": ").unwrap();
            NewAction { owner: Some(owner.into()), text: text.into(), due: None }
        })
        .collect();
    write_summary(db, id, markdown, (&decisions, &actions), &[], &opening(db, id));
}

/// The only chapter of the meeting `id`, from its first sentence.
pub(super) fn opening(db: &Db, id: &str) -> Vec<NewChapter> {
    let first = db.segments(id, false, false).unwrap().into_iter().next();
    first.map(|s| NewChapter { segment_id: s.id, title: "Ouverture".into() }).into_iter().collect()
}

/// The same, which also moves the dates of actions of the meetings before that one (`carried_on`). Each point is from the
/// sentence one of the `chapters` starts at, in turn.
pub(super) fn write_summary(
    db: &Db,
    id: &str,
    markdown: &str,
    (decisions, actions): (&[String], &[NewAction]),
    carried_on: &[ContinuedAction],
    chapters: &[NewChapter],
) {
    let in_turn = |points: usize| -> Vec<Vec<i64>> {
        let starts = chapters.iter().map(|chapter| vec![chapter.segment_id]).cycle();
        starts.chain(std::iter::repeat(vec![])).take(points).collect()
    };
    db.save_summary(&NewSummary {
        meeting_id: id,
        scope: &Default::default(),
        markdown,
        provider: Some("claude"),
        model: None,
        decisions,
        actions,
        continued: carried_on,
        replaced: &[],
        chapters,
        suggestions: &[],
        decision_sources: &in_turn(decisions.len()),
        action_sources: &in_turn(actions.len()),
        mentions: &[],
    })
    .unwrap();
}

/// The user listens to the meeting `id` again.
pub(super) fn listen_again(db: &Db, id: &str) {
    db.reopen_meeting(id).unwrap();
    assert_eq!(db.get_meeting(id).unwrap().unwrap().status, "live");
}

/// The actions of the meeting `id` as the user reads them, those done marked with a star.
pub(super) fn actions(db: &Db, id: &str) -> Vec<String> {
    let shown = |a: &crate::model::Action| {
        format!("{}{}: {}", if a.status == "done" { "*" } else { "" }, a.owner.as_deref().unwrap_or_default(), a.text)
    };
    db.actions(id).unwrap().iter().map(shown).collect()
}

/// The row of the action or of the decision of the meeting `id` whose text is `text`.
pub(super) fn action(db: &Db, id: &str, text: &str) -> i64 {
    db.actions(id).unwrap().iter().find(|a| a.text == text).unwrap_or_else(|| panic!("no action « {text} »")).id
}

pub(super) fn decision(db: &Db, id: &str, text: &str) -> i64 {
    db.decisions(id).unwrap().iter().find(|d| d.text == text).unwrap_or_else(|| panic!("no decision « {text} »")).id
}

pub(super) fn decisions(db: &Db, id: &str) -> Vec<String> {
    db.decisions(id).unwrap().into_iter().map(|d| d.text).collect()
}

/// The paths where the object `id` has a value to tell, those that start with `prefix`.
pub(super) fn paths(db: &Db, id: &str, prefix: &str) -> Vec<String> {
    let known = db.with(|c| Ok(objects::by_local(c, Kind::Meeting, id).unwrap())).unwrap();
    let told = known.map(|k| k.state.f).unwrap_or_default().into_iter().filter(|(_, f)| !f.x && !f.p && !f.h.is_none());
    told.map(|(path, _)| path).filter(|path| path.starts_with(prefix)).collect()
}

/// What is given on another device from now on is later.
pub(super) fn later() {
    std::thread::sleep(Duration::from_millis(2));
}

/// What a user does to a meeting.
pub(super) type Act<'a> = &'a dyn Fn(&Db, &str);

/// What users do to one meeting, each on a device that does not know of what the others do: one after the other, in
/// that order, unless it is `reversed`.
pub(super) fn apart<const N: usize>(mut acts: [(&Device, &str, Act<'_>); N], reversed: bool) {
    if reversed {
        acts.reverse();
    }
    for (d, id, act) in acts {
        act(d, id);
        capture(d);
        later();
    }
}

impl Device {
    /// The name of the meeting `id` on every device.
    pub(super) fn name(&self, id: &str) -> String {
        self.uid(Kind::Meeting, id)
    }

    /// Reads from `other` the objects that are `wanted`: the rest is in its next answer.
    pub(super) fn take(&self, other: &Device, wanted: impl Fn(&Want) -> bool) {
        let page = other.engine.changes(self.id, None, PAGE_OBJECTS).unwrap();
        let wants: Vec<_> = self.engine.missing(&page).unwrap().into_iter().filter(wanted).collect();
        self.engine.apply(&other.engine.values(&wants, ANSWER_BYTES).unwrap()).unwrap();
        later();
    }

    /// The same, as if there was nothing else.
    pub(super) fn read_only(&self, other: &Device, wanted: impl Fn(&Want) -> bool) {
        self.take(other, wanted);
        self.engine.finish().unwrap();
    }

    /// The meeting that is `id` on `other`, `None` when it is not here.
    pub(super) fn try_meeting_of(&self, other: &Device, id: &str) -> Option<String> {
        self.local(Kind::Meeting, &other.name(id))
    }

    /// The meeting that is `id` on `other`.
    pub(super) fn meeting_of(&self, other: &Device, id: &str) -> String {
        self.try_meeting_of(other, id).unwrap_or_else(|| panic!("{id} did not come"))
    }
}
