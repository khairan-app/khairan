//! The meetings of a watch, on the phone. Made-up data only.

use super::super::tests::{ID, head, inbox, say, send};
use super::super::{HEAD, Told};
use super::*;
use crate::context::TextState;
use crate::core::{CoreOptions, DeviceKind};
use crate::db::Db;
use crate::model::{JobKind, MeetingFilter, NOTE_MARK};
use crate::planning::CalendarEvent;
use serde_json::{Value, json};
use std::cell::RefCell;

fn phone() -> Core {
    Core::new(Db::open_in_memory().unwrap(), CoreOptions { device: DeviceKind::Phone, ..Default::default() }).unwrap()
}

/// Takes in what came, and writes `RIFF` where the sound goes. The sounds that were put together.
fn take(core: &Core, inbox: &Inbox) -> (Vec<OnWatch>, Vec<Sound>) {
    let sounds = RefCell::new(vec![]);
    let waiting = core
        .take_in_wrist(inbox, &|sound, to| {
            assert!(sound.stretches.iter().flat_map(|s| &s.pieces).flatten().all(|p| p.is_file()));
            std::fs::write(to.join("me.wav"), b"RIFF")?;
            sounds.borrow_mut().push(sound.clone());
            Ok(())
        })
        .unwrap();
    (waiting, sounds.into_inner())
}

fn waiting(inbox: &Inbox) -> Told {
    say(inbox, &head(0, 1, false))
}

fn of(core: &Core) -> Vec<Meeting> {
    let all = core.db().list_meetings(&MeetingFilter::default()).unwrap();
    all.into_iter().map(|m| m.meeting).collect()
}

fn text_waits(core: &Core, id: &str) -> (bool, bool) {
    let here = core.db().recorded_here(id).unwrap().unwrap();
    assert_eq!(here.text, TextState::Waiting);
    // Claimed, and put back as it was.
    let claimed = core.db().claim_job(&[JobKind::Diarize]).unwrap();
    if let Some(job) = &claimed {
        core.db().restart_job(job, &job.payload, "").unwrap();
    }
    (claimed.is_some(), here.cut_at_s.is_some())
}

#[test]
fn a_meeting_waits_for_its_last_piece_and_is_then_a_recording_like_any_other() {
    let (core, (_dir, inbox)) = (phone(), inbox());
    say(&inbox, &head(1, 0, false));
    let (on, _) = take(&core, &inbox);
    let m = of(&core).remove(0);
    assert_eq!(on, [OnWatch { meeting: m.id.clone(), left_s: 0.0, going_on: true }]);
    assert_eq!((m.status.as_str(), m.started_at.as_str(), m.in_person()), ("ended", "2026-12-25T14:05:03+01:00", true));
    assert_eq!(m.title.as_deref(), Some("Réunion du 25/12 à 14:05"));
    assert_eq!(text_waits(&core, &m.id), (false, false));

    let mut said = head(2, 3, true);
    (said["marks"], said["asides"]) = (json!([30.0, 100.5]), json!([[90.0, 110.0]]));
    say(&inbox, &said);
    send(&inbox, 0);
    send(&inbox, 2);
    let (on, sounds) = take(&core, &inbox);
    assert_eq!(on, [OnWatch { meeting: m.id.clone(), left_s: 60.0, going_on: false }]);
    assert!(sounds.is_empty() && core.db().notes(&m.id).unwrap().is_empty());
    assert_eq!(of(&core)[0].ended_at.as_deref(), Some("2026-12-25T14:08:03+01:00"));

    send(&inbox, 1);
    let (on, sounds) = take(&core, &inbox);
    assert!(on.is_empty());
    let [Sound { stretches, asides }] = &sounds[..] else { panic!("one sound") };
    assert_eq!((stretches.len(), stretches[0].skip, stretches[0].samples, stretches[0].pieces.len()), (1, 2112, Some(2_880_000), 3));
    assert_eq!(asides, &[(90.0, Some(110.0))]);
    assert!(crate::paths::cache_dir().join(&m.id).join("me.wav").is_file());
    let notes = core.db().notes(&m.id).unwrap();
    let notes: Vec<_> = notes.into_iter().map(|n| (n.kind, n.at_s, n.ts, n.private)).collect();
    assert_eq!(
        notes,
        [
            (NOTE_MARK.to_string(), Some(30.0), "2026-12-25T14:05:33+01:00".to_string(), false),
            (NOTE_MARK.to_string(), Some(100.5), "2026-12-25T14:06:43+01:00".to_string(), true),
        ]
    );
    assert_eq!(text_waits(&core, &m.id), (true, false));

    // The watch did not hear the answer, and says it all again.
    assert!(say(&inbox, &said).all && send(&inbox, 1).all);
    assert_eq!(take(&core, &inbox), (vec![], vec![]));
    assert_eq!((of(&core).len(), core.db().notes(&m.id).unwrap().len()), (1, 2));
}

#[test]
fn a_pause_is_the_place_where_two_stretches_meet() {
    let (core, (_dir, inbox)) = (phone(), inbox());
    let mut said = head(1, 3, true);
    said["stretches"] = json!([
        {"day": "2026-12-25T14:00:00+01:00", "piece": 0, "skip": 2112, "samples": 1_600_000},
        {"day": "2026-12-25T15:00:00+01:00", "piece": 2, "skip": 1600, "samples": null},
    ]);
    (said["seconds"], said["marks"], said["why"]) = (130.0.into(), json!([99.0, 101.0]), "killed".into());
    say(&inbox, &said);
    for n in [0, 1, 2] {
        send(&inbox, n);
    }
    let (_, sounds) = take(&core, &inbox);
    let s = &sounds[0].stretches;
    assert_eq!(s.iter().map(|s| (s.pieces.len(), s.skip, s.samples)).collect::<Vec<_>>(), [(2, 2112, Some(1_600_000)), (1, 1600, None)]);
    let m = of(&core).remove(0);
    assert_eq!(m.ended_at.as_deref(), Some("2026-12-25T15:00:30+01:00"));
    let notes = core.db().notes(&m.id).unwrap();
    let times: Vec<_> = notes.into_iter().map(|n| n.ts).collect();
    assert_eq!(times, ["2026-12-25T14:01:39+01:00", "2026-12-25T15:00:01+01:00"]);
    assert_eq!(text_waits(&core, &m.id), (true, true), "the user is told that the watch was stopped there");
}

fn with_key(rev: u64, pieces: u32, over: bool, key: &str) -> Value {
    let mut said = head(rev, pieces, over);
    said["key"] = key.into();
    said
}

#[test]
fn the_meeting_chosen_on_the_watch_is_the_one_that_was_planned() {
    let (core, (_dir, inbox)) = (phone(), inbox());
    let m = core.plan_meeting("Point Cygne", "2026-12-25T14:00:00+01:00", None).unwrap();
    say(&inbox, &with_key(1, 1, false, &format!("meeting:{}", m.id)));
    take(&core, &inbox);
    let all = of(&core);
    assert_eq!((all.len(), all[0].id.as_str(), all[0].status.as_str()), (1, m.id.as_str(), "ended"));
    assert_eq!((all[0].started_at.as_str(), all[0].title.as_deref()), ("2026-12-25T14:05:03+01:00", Some("Point Cygne")));
}

#[test]
fn an_event_of_the_calendar_becomes_its_meeting_and_one_that_is_gone_a_new_one() {
    for (there, title) in [(true, "Atelier Brindille"), (false, "Réunion du 25/12 à 14:05")] {
        let (core, (_dir, inbox)) = (phone(), inbox());
        let event = CalendarEvent {
            id: "e1".into(),
            title: "Atelier Brindille".into(),
            start: "2026-12-25T14:00:00+01:00".into(),
            end: "2026-12-25T15:00:00+01:00".into(),
            ..CalendarEvent::default()
        };
        core.set_phone_calendar("granted", if there { vec![event] } else { vec![] }).unwrap();
        say(&inbox, &with_key(1, 1, false, "event:e1"));
        take(&core, &inbox);
        take(&core, &inbox);
        let all = of(&core);
        assert_eq!((all.len(), all[0].title.as_deref(), all[0].status.as_str()), (1, Some(title), "ended"));
    }
}

#[test]
fn the_phone_and_the_watch_that_record_the_same_meeting_make_two() {
    let (core, (_dir, inbox)) = (phone(), inbox());
    let project = core.create_project("Cygne").unwrap().project;
    let m = core.plan_meeting("Point Cygne", "2026-12-25T14:00:00+01:00", None).unwrap();
    core.set_meeting_project(&m.id, Some(project.id)).unwrap();
    let _ = core.db().activate_planned(&m.id, "2026-12-25T14:01:00+01:00", Some(ROOM), None, false).unwrap();
    say(&inbox, &with_key(1, 1, true, &format!("meeting:{}", m.id)));
    send(&inbox, 0);
    take(&core, &inbox);
    let all = of(&core);
    assert_eq!(all.len(), 2);
    assert_eq!(core.db().get_meeting(&m.id).unwrap().unwrap().status, "live", "untouched");
    let ours = all.iter().find(|o| o.id != m.id).unwrap();
    assert_eq!((ours.title.as_deref(), ours.project_id, ours.status.as_str()), (Some("Point Cygne"), Some(project.id), "ended"));
}

#[test]
fn an_app_stopped_while_it_makes_the_meeting_makes_one() {
    for made_already in [false, true] {
        let (core, (_dir, inbox)) = (phone(), inbox());
        say(&inbox, &head(1, 1, false));
        let id = "2026-12-25-1405-reunion";
        inbox.known(ID, &Known { meeting: Some(id.into()), ..Known::default() }).unwrap();
        if made_already {
            let other = phone();
            let (_dir, other_inbox) = super::super::tests::inbox();
            say(&other_inbox, &head(1, 1, false));
            take(&other, &other_inbox);
            core.db().insert_meeting(&of(&other)[0]).unwrap();
        }
        take(&core, &inbox);
        take(&core, &inbox);
        assert_eq!(of(&core).iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), [id]);
    }
}

#[test]
fn a_meeting_made_confidential_is_told_so_at_the_next_word() {
    let (core, (_dir, inbox)) = (phone(), inbox());
    say(&inbox, &head(1, 1, false));
    take(&core, &inbox);
    assert!(!waiting(&inbox).secret);
    core.set_confidential(&of(&core)[0].id, true).unwrap();
    take(&core, &inbox);
    assert!(waiting(&inbox).secret && send(&inbox, 0).secret);
    // Its sound still becomes a recording of the phone.
    say(&inbox, &head(2, 1, true));
    let (on, sounds) = take(&core, &inbox);
    assert_eq!((on.len(), sounds.len(), of(&core)[0].confidential), (0, 1, true));
}

#[test]
fn what_the_watch_calls_confidential_is_so_from_the_start() {
    let (core, (_dir, inbox)) = (phone(), inbox());
    say(&inbox, &with_key(1, 1, false, "secret:1798203600"));
    take(&core, &inbox);
    assert!(of(&core)[0].confidential && waiting(&inbox).secret);
}

#[test]
fn a_meeting_in_the_trash_waits_and_one_that_is_deleted_is_forgotten() {
    let (core, (_dir, inbox)) = (phone(), inbox());
    say(&inbox, &head(1, 1, true));
    take(&core, &inbox);
    let id = of(&core)[0].id.clone();
    core.trash_meeting(&id).unwrap();
    send(&inbox, 0);
    assert_eq!(take(&core, &inbox), (vec![], vec![]));
    core.restore_meetings(std::slice::from_ref(&id)).unwrap();
    assert_eq!(take(&core, &inbox).1.len(), 1);
    assert_eq!(text_waits(&core, &id), (true, false));

    let (_dir, inbox) = super::super::tests::inbox();
    say(&inbox, &head(1, 2, true));
    take(&core, &inbox);
    let new = of(&core).into_iter().find(|m| m.id != id).unwrap().id;
    core.delete_meeting(&new).unwrap();
    take(&core, &inbox);
    assert!(say(&inbox, &head(1, 2, true)).all, "the watch may erase it");
    assert_eq!(of(&core).len(), 1);
}

#[test]
fn a_watch_stopped_at_once_leaves_no_meeting_that_waits() {
    let (core, (_dir, inbox)) = (phone(), inbox());
    say(&inbox, &head(1, 0, false));
    take(&core, &inbox);
    say(&inbox, &head(2, 0, true));
    assert_eq!(take(&core, &inbox), (vec![], vec![]));
    let m = of(&core).remove(0);
    assert_eq!((m.status.as_str(), core.db().recorded_here(&m.id).unwrap().is_none()), ("done", true));
}

#[test]
fn the_user_may_go_without_what_is_left_on_the_watch() {
    let (core, (_dir, inbox)) = (phone(), inbox());
    say(&inbox, &head(1, 3, true));
    send(&inbox, 0);
    take(&core, &inbox);
    let id = of(&core)[0].id.clone();
    core.go_without_the_watch(&inbox, &id).unwrap();
    let (on, sounds) = take(&core, &inbox);
    assert!(on.is_empty());
    assert_eq!(sounds[0].stretches[0].pieces.iter().map(Option::is_some).collect::<Vec<_>>(), [true, false, false]);
    assert_eq!(text_waits(&core, &id), (true, true));
    assert!(core.go_without_the_watch(&inbox, &id).is_err());
}

#[test]
fn a_sound_that_cannot_be_put_together_is_kept_for_the_next_time() {
    let (core, (_dir, inbox)) = (phone(), inbox());
    say(&inbox, &head(1, 1, true));
    send(&inbox, 0);
    core.take_in_wrist(&inbox, &|_, _| anyhow::bail!("enregistrement de la montre illisible")).unwrap();
    assert!(inbox.dir(ID).join("0.aac").is_file() && inbox.dir(ID).join(HEAD).is_file());
    assert_eq!(text_waits(&core, &of(&core)[0].id), (false, false));
    assert_eq!(take(&core, &inbox).1.len(), 1);
}

#[test]
fn a_note_said_to_the_watch_becomes_a_note_once_its_text_is_written() {
    let (core, (_dir, inbox)) = (phone(), inbox());
    let mut said = head(1, 1, true);
    said["kind"] = "note".into();
    say(&inbox, &said);
    let join = |_: &Sound, to: &Path| Ok(std::fs::write(to.join("me.wav"), b"RIFF")?);
    assert_eq!(core.notes_of_the_watch(&inbox, &join).unwrap(), (vec![], 1));
    send(&inbox, 0);
    assert_eq!(take(&core, &inbox).0, []);
    let (notes, _) = core.notes_of_the_watch(&inbox, &join).unwrap();
    assert!(of(&core).is_empty() && notes[0].file.is_file());
    let id = core.write_note_of_the_watch(&inbox, ID, " Prendre des cartes. ").unwrap();
    assert_eq!(core.memo(id).unwrap().body, "Prendre des cartes.");
    assert!(!notes[0].file.exists());
    // Sent again: the watch did not hear the answer.
    assert!(send(&inbox, 0).all && say(&inbox, &said).all);
    assert_eq!(core.notes_of_the_watch(&inbox, &join).unwrap(), (vec![], 0));
    assert!(core.write_note_of_the_watch(&inbox, ID, "Encore").is_err());
}

#[test]
fn a_watch_is_told_which_of_its_recordings_became_confidential() {
    let (core, (_dir, inbox)) = (phone(), inbox());
    say(&inbox, &head(1, 0, false));
    take(&core, &inbox);
    assert!(inbox.secrets().is_empty());
    core.set_confidential(&of(&core)[0].id, true).unwrap();
    take(&core, &inbox);
    assert_eq!(inbox.secrets(), [ID]);
    assert_eq!(inbox.meetings(), [of(&core)[0].id.clone()]);
}
