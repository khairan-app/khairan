//! Resuming a meeting stopped by mistake: who may be resumed, that the same meeting goes on, and
//! that what its end had queued or started leaves it alone.

use super::*;
use crate::agents::fake::FakeAgent;
use crate::core::{Core, CoreOptions};
use crate::model::JobKind;

fn core() -> Core {
    let core = Core::new(crate::db::Db::open_in_memory().unwrap(), CoreOptions::default()).unwrap();
    let mut s = core.settings();
    s.profile.language = "fr".into();
    core.save_settings(s).unwrap();
    core
}

fn automatic(core: &Core) {
    let mut s = core.settings();
    (s.report.auto_summary, s.report.context_delay_s) = (true, 300);
    core.save_settings(s).unwrap();
}

/// A listened meeting with one sentence ending at `t1` seconds, stopped by the user.
async fn stopped(session: &mut Session, title: &str, t1: f64) -> Meeting {
    let m = session.create_meeting(Some(title.into()), "user", None, None).await.unwrap();
    say(session, "them", Some("S1"), 0.0, t1, "On gèle le périmètre Nova.");
    session.stop_by_user().await.unwrap();
    m
}

fn say(session: &mut Session, channel: &str, speaker: Option<&str>, t0: f64, t1: f64, text: &str) {
    let segment = NewSegment {
        meeting_id: session.meeting.as_ref().unwrap().id.clone(),
        ts: now_iso(),
        t0: Some(t0 + session.t_offset),
        t1: Some(t1 + session.t_offset),
        channel: channel.into(),
        speaker: String::new(),
        text: text.into(),
        private: false,
        is_echo: false,
    };
    let m = session.meeting.clone().unwrap();
    session.t_max = session.t_max.max(t1 + session.t_offset);
    session.save_segment(&m, segment, speaker).unwrap();
}

fn get(core: &Core, id: &str) -> Meeting {
    core.db().get_meeting(id).unwrap().unwrap()
}

fn resumable(core: &Core, id: &str) -> bool {
    core.meeting_context(id).unwrap().resumable_until.is_some()
}

fn queued(core: &Core, kind: JobKind, id: &str) -> bool {
    core.db().has_job(kind, id, &["pending", "running"]).unwrap()
}

fn ended_minutes_ago(core: &Core, id: &str, minutes: i64) {
    let at = jiff::ZonedDateTime::now().checked_sub(jiff::SignedDuration::from_mins(minutes)).unwrap();
    let at = khairan_protocol::iso8601(&at);
    core.db().with(|c| c.execute("UPDATE meetings SET ended_at=?2 WHERE id=?1", rusqlite::params![id, at])).unwrap();
}

#[tokio::test]
async fn only_the_last_stopped_meeting_within_15_minutes() {
    let core = core();
    let mut session = Session::new(core.inner.clone(), false);
    let first = stopped(&mut session, "Revue Nova", 4.0).await;
    assert!(resumable(&core, &first.id));
    ended_minutes_ago(&core, &first.id, 14);
    assert!(resumable(&core, &first.id));
    ended_minutes_ago(&core, &first.id, 16);
    assert!(!resumable(&core, &first.id));
    assert!(session.resume_meeting(&first.id).await.is_err());
    assert_eq!(get(&core, &first.id).status, "done", "left as it was");

    ended_minutes_ago(&core, &first.id, 1);
    let second = session.create_meeting(Some("Point Atlas".into()), "user", None, None).await.unwrap();
    assert!(!resumable(&core, &first.id), "another meeting has started");
    assert!(session.resume_meeting(&first.id).await.is_err(), "not while listening");
    session.stop_by_user().await.unwrap();
    assert!(!resumable(&core, &first.id));
    assert!(session.resume_meeting(&first.id).await.is_err());
    assert!(resumable(&core, &second.id));
}

/// The same meeting goes on: no new entry, its sentences kept, the new ones after them on its
/// timeline, speakers recognised live never taking an earlier label. Once stopped again it can be
/// resumed again.
#[tokio::test]
async fn resuming_continues_the_same_meeting() {
    let core = core();
    let mut session = Session::new(core.inner.clone(), false);
    let m = stopped(&mut session, "Revue Nova", 4.0).await;
    let count = core.db().list_meetings(&Default::default()).unwrap().len();

    let resumed = session.resume_meeting(&m.id).await.unwrap();
    assert_eq!((resumed.id.as_str(), resumed.status.as_str(), resumed.ended_at.as_deref()), (m.id.as_str(), "live", None));
    assert_eq!(resumed.started_at, m.started_at);
    assert_eq!(core.db().list_meetings(&Default::default()).unwrap().len(), count);
    assert_eq!(core.live_state().meeting.map(|x| x.id), Some(m.id.clone()));
    assert!(core.take_stop_prompt().unwrap().is_none(), "the window of the stop is dropped");
    assert!(!resumable(&core, &m.id), "it is live");

    assert!((session.t_max - 4.0).abs() < 1e-6, "the timeline goes on");
    say(&mut session, "them", Some("S1"), 5.0, 7.0, "Et on reprend le budget.");
    let segments = core.db().segments(&m.id, true, true).unwrap();
    assert_eq!(segments.iter().map(|s| s.speaker.as_str()).collect::<Vec<_>>(), ["Eux-1", "Eux-2"]);

    session.stop_by_user().await.unwrap();
    assert_eq!(get(&core, &m.id).status, "done");
    assert!(resumable(&core, &m.id));
}

/// What the end had queued is withdrawn, and queued again over the whole meeting at the next stop.
/// A summary already written stays as an earlier version.
#[tokio::test]
async fn resuming_withdraws_the_queued_processing() {
    let core = core();
    automatic(&core);
    let mut session = Session::new(core.inner.clone(), false);
    let m = stopped(&mut session, "Revue Nova", 4.0).await;
    assert!(queued(&core, JobKind::Report, &m.id));
    core.db().save_report(&m.id, "# Avant", None, None, false).unwrap();
    core.db().enqueue_job(JobKind::Diarize, Some(&m.id), &serde_json::json!({})).unwrap();
    core.db().enqueue_job(JobKind::Correlate, Some(&m.id), &serde_json::json!({})).unwrap();

    session.resume_meeting(&m.id).await.unwrap();
    for kind in [JobKind::Report, JobKind::Diarize, JobKind::Correlate] {
        assert!(!queued(&core, kind, &m.id), "{kind}");
    }
    // Turning confidentiality off while listening again queues nothing either.
    core.set_confidential(&m.id, true).unwrap();
    core.set_confidential(&m.id, false).unwrap();
    assert!(!queued(&core, JobKind::Report, &m.id));
    assert_eq!(core.db().get_report(&m.id).unwrap().unwrap().markdown, "# Avant");
    assert!(core.regenerate_report(&m.id).is_err(), "no summary of a meeting being listened to");

    session.stop_by_user().await.unwrap();
    assert!(queued(&core, JobKind::Report, &m.id));
}

/// A summary being written when the meeting is resumed is not saved, and does not touch the
/// meeting, whether the answer arrives while it is listened to again or after the next stop.
#[tokio::test]
async fn summary_in_flight_is_dropped() {
    for stop_again in [false, true] {
        let core = core();
        let mut agent = FakeAgent::install_deaf(&core);
        let mut session = Session::new(core.inner.clone(), false);
        let m = stopped(&mut session, "Revue Nova", 4.0).await;
        core.report_now(&m.id).unwrap();
        let jobs = tokio::spawn({
            let core = core.clone();
            async move { core.run_pending_jobs().await.unwrap() }
        });
        let run = agent.run().await;
        session.resume_meeting(&m.id).await.unwrap();
        if stop_again {
            session.stop_by_user().await.unwrap();
        }
        run.answer("# Trop tôt");
        tokio::time::timeout(Duration::from_secs(10), jobs).await.unwrap().unwrap();
        assert!(core.db().get_report(&m.id).unwrap().is_none(), "stop again: {stop_again}");
        assert_eq!(get(&core, &m.id).status, if stop_again { "done" } else { "live" });
    }
}

/// A diarization running when the meeting is resumed queues no summary.
#[tokio::test]
async fn diarization_in_flight_queues_nothing() {
    let core = core();
    automatic(&core);
    let mut session = Session::new(core.inner.clone(), false);
    let m = stopped(&mut session, "Revue Nova", 4.0).await;
    core.db().with(|c| c.execute("DELETE FROM jobs", [])).unwrap();
    core.db().enqueue_job(JobKind::Diarize, Some(&m.id), &serde_json::json!({})).unwrap();
    let job = core.db().claim_job(&[JobKind::Diarize]).unwrap().unwrap();
    session.resume_meeting(&m.id).await.unwrap();
    crate::jobs::execute(&core.inner, job).await;
    assert!(!queued(&core, JobKind::Report, &m.id));
    assert_eq!(get(&core, &m.id).status, "live");
}

/// Once the capture runs, a database failure while clearing the resumable meeting or withdrawing
/// the queued processing is not reported as a failed start: the meeting is live, the live state
/// says so, and what was running for it is still stopped.
#[tokio::test]
async fn database_failure_after_the_capture_started() {
    let core = core();
    automatic(&core);
    let mut session = Session::new(core.inner.clone(), false);
    let m = stopped(&mut session, "Revue Nova", 4.0).await;
    assert!(queued(&core, JobKind::Report, &m.id));
    let running = core.inner.post_meeting_work(&m.id);
    core.db()
        .with(|c| {
            c.execute_batch(
                "CREATE TRIGGER full_runtime BEFORE DELETE ON runtime BEGIN SELECT RAISE(ABORT, 'disque plein'); END;
                 CREATE TRIGGER full_jobs BEFORE DELETE ON jobs BEGIN SELECT RAISE(ABORT, 'disque plein'); END;",
            )
        })
        .unwrap();

    let resumed = session.resume_meeting(&m.id).await.unwrap();
    assert_eq!(resumed.status, "live");
    assert!(session.capturing);
    let live = core.live_state();
    assert_eq!((live.state.as_str(), live.meeting.map(|x| x.id)), ("listening", Some(m.id.clone())));
    assert!(running.is_cancelled(), "what ran for the meeting is stopped");
    assert!(!resumable(&core, &m.id), "it is live");
    session.stop_by_user().await.unwrap();

    // A new meeting too.
    let other = session.create_meeting(Some("Point Atlas".into()), "user", None, None).await.unwrap();
    assert!(session.capturing);
    assert_eq!(core.live_state().meeting.map(|x| x.id), Some(other.id));
}

/// A confidential meeting stays so, and "confidential" ticked before listening again applies.
#[tokio::test]
async fn confidentiality_is_kept_or_added() {
    let core = core();
    let mut session = Session::new(core.inner.clone(), false);
    let m = stopped(&mut session, "Revue Nova", 4.0).await;
    session.next_confidential = true;
    assert!(session.resume_meeting(&m.id).await.unwrap().confidential);
    assert!(!session.next_confidential);
    session.stop_by_user().await.unwrap();
    assert!(session.resume_meeting(&m.id).await.unwrap().confidential);
}

/// With the recording gone (retention), the meeting resumes, and the sentences from before are not
/// transcribed again from the silence that replaces them. With the recording there, it is appended
/// to and all of it is transcribed again.
#[tokio::test]
async fn resuming_with_or_without_the_recording() {
    for deleted in [true, false] {
        let core = core();
        let mut session = Session::new(core.inner.clone(), false);
        let m = stopped(&mut session, "Revue Nova", 4.0).await;
        let dir = crate::paths::cache_dir().join(&m.id);
        if deleted {
            let _ = std::fs::remove_dir_all(&dir);
        } else {
            crate::paths::create_private_dir(&dir).unwrap();
            recording::prepare_resume(&dir, 4.0, "en").unwrap();
        }
        session.resume_meeting(&m.id).await.unwrap();
        assert!((recording::recorded_from(&dir) - if deleted { 4.0 } else { 0.0 }).abs() < 1e-6, "deleted: {deleted}");
    }
}

/// The token of what follows a meeting's end is forgotten once the meeting can no longer be
/// resumed and no work holds it; within the window it is kept, and resuming still cancels it.
#[tokio::test]
async fn post_meeting_tokens_are_dropped_after_the_window() {
    let core = core();
    let mut session = Session::new(core.inner.clone(), false);
    let old = stopped(&mut session, "Revue Nova", 4.0).await;
    let gone = stopped(&mut session, "Point Atlas", 4.0).await;
    let recent = stopped(&mut session, "Revue Cygne", 4.0).await;
    let old_work = core.inner.post_meeting_work(&old.id);
    core.inner.post_meeting_work(&gone.id);
    let recent_work = core.inner.post_meeting_work(&recent.id);
    let mut all = vec![old.id.clone(), gone.id.clone(), recent.id.clone()];
    all.sort();
    assert_eq!(core.inner.post_meeting_tokens(), all, "all within the window");

    ended_minutes_ago(&core, &old.id, 16);
    core.db().with(|c| c.execute("DELETE FROM meetings WHERE id=?1", [&gone.id])).unwrap();
    ended_minutes_ago(&core, &recent.id, 14);
    let mut left = vec![old.id.clone(), recent.id.clone()];
    left.sort();
    core.inner.post_meeting_work(&recent.id);
    assert_eq!(core.inner.post_meeting_tokens(), left, "its deletion still stops the work that goes on");
    assert!(!old_work.is_cancelled());
    drop(old_work);
    core.inner.post_meeting_work(&recent.id);
    assert_eq!(core.inner.post_meeting_tokens(), std::slice::from_ref(&recent.id));

    session.resume_meeting(&recent.id).await.unwrap();
    assert!(recent_work.is_cancelled(), "resumed within the window");
    assert!(core.inner.post_meeting_tokens().is_empty());
}

// ---- Who is who after a resume (#1441): the names the user gave stay with their voices.

/// A core keeping recordings a week: the folder is still there after a stop, as it is until the
/// diarization has read it.
fn keeping_recordings() -> Core {
    let core = core();
    let mut s = core.settings();
    s.privacy.audio_retention_days = 7;
    core.save_settings(s).unwrap();
    core
}

/// A voice heard by the diarization between `t0` and `t1`, on the meeting's timeline.
fn turn(speaker: &str, t0: f64, t1: f64) -> Turn {
    Turn { t0, t1, speaker: speaker.into() }
}

fn diarized(core: &Core, id: &str, turns: &[Turn]) {
    post_meeting::label_speakers(&core.inner, &get(core, id), turns, Vec::new()).unwrap();
}

fn name(core: &Core, id: &str, label: &str, name: &str) {
    core.db().rename_speaker(id, label, name).unwrap();
}

/// Each sentence's label, followed by the name the user gave it.
fn who(core: &Core, id: &str) -> Vec<String> {
    let names = crate::prompts::speaker_names(&core.db().speakers(id).unwrap());
    let segments = core.db().segments(id, true, true).unwrap();
    segments.iter().map(|s| names.get(&s.speaker).map_or(s.speaker.clone(), |n| format!("{} {n}", s.speaker))).collect()
}

/// A meeting in the room with two voices, told apart and named, then stopped.
async fn room_with_two_names(core: &Core, session: &mut Session) -> Meeting {
    let m = session.create_meeting(Some("Revue Nova".into()), "user", Some("room".into()), None).await.unwrap();
    say(session, "me", None, 1.0, 4.0, "On garde le plan Hublot.");
    say(session, "me", None, 5.0, 9.0, "Rendez-vous jeudi.");
    session.stop_by_user().await.unwrap();
    diarized(core, &m.id, &[turn("a", 0.0, 4.5), turn("b", 4.6, 10.0)]);
    name(core, &m.id, "Eux-1", "Camille");
    name(core, &m.id, "Eux-2", "Sacha");
    m
}

/// Resumes a meeting whose recording is still there (`sound`) or already deleted.
async fn resume(session: &mut Session, id: &str, sound: bool) {
    let dir = crate::paths::cache_dir().join(id);
    if sound {
        crate::paths::create_private_dir(&dir).unwrap();
        recording::prepare_resume(&dir, session.inner.db.max_segment_end_s(id).unwrap().unwrap(), "en").unwrap();
    } else {
        let _ = std::fs::remove_dir_all(&dir);
    }
    session.resume_meeting(id).await.unwrap();
}

/// The issue's steps: the recording is gone and a third person speaks first. The turn starting a
/// little early does not take the sentence before the resume, which has no sound.
#[tokio::test]
async fn resumed_without_sound_new_voices_take_new_numbers() {
    let core = keeping_recordings();
    let mut session = Session::new(core.inner.clone(), false);
    let m = room_with_two_names(&core, &mut session).await;
    resume(&mut session, &m.id, false).await;
    say(&mut session, "me", None, 1.0, 4.0, "C'est la première fois que je parle.");
    say(&mut session, "me", None, 5.0, 8.0, "On garde le plan.");
    session.stop_by_user().await.unwrap();
    diarized(&core, &m.id, &[turn("a", 8.5, 13.5), turn("b", 13.6, 18.0)]);
    assert_eq!(who(&core, &m.id), ["Eux-1 Camille", "Eux-2 Sacha", "Eux-3", "Eux-4"]);
}

/// One new voice only still gets its number, after the meeting's highest one, that of a named
/// speaker whose sentences were deleted included.
#[tokio::test]
async fn resumed_without_sound_a_single_new_voice_is_numbered() {
    for deleted in [false, true] {
        let core = keeping_recordings();
        let mut session = Session::new(core.inner.clone(), false);
        let m = room_with_two_names(&core, &mut session).await;
        if deleted {
            let last = core.db().segments(&m.id, true, true).unwrap().pop().unwrap();
            core.db().delete_segment(last.id).unwrap();
        }
        resume(&mut session, &m.id, false).await;
        say(&mut session, "me", None, 1.0, 4.0, "C'est la première fois que je parle.");
        session.stop_by_user().await.unwrap();
        diarized(&core, &m.id, &[turn("a", 4.0, 14.0)]);
        assert_eq!(who(&core, &m.id).last().unwrap(), "Eux-3", "deleted: {deleted}");
        // Ids are made from the time: the next round's meeting may get the same one.
        let _ = std::fs::remove_dir_all(crate::paths::cache_dir().join(&m.id));
    }
}

/// With the sound of both parts, one voice covers both and keeps its name, whoever speaks first.
#[tokio::test]
async fn resumed_with_sound_names_stay_with_their_voices() {
    let core = keeping_recordings();
    let mut session = Session::new(core.inner.clone(), false);
    let m = room_with_two_names(&core, &mut session).await;
    resume(&mut session, &m.id, true).await;
    say(&mut session, "me", None, 1.0, 4.0, "C'est la première fois que je parle.");
    say(&mut session, "me", None, 5.0, 8.0, "On garde le plan.");
    session.stop_by_user().await.unwrap();
    let turns = [turn("b", 0.0, 4.5), turn("a", 4.6, 9.0), turn("c", 9.0, 13.5), turn("b", 13.6, 18.0)];
    diarized(&core, &m.id, &turns);
    assert_eq!(who(&core, &m.id), ["Eux-1 Camille", "Eux-2 Sacha", "Eux-3", "Eux-1 Camille"]);
}

/// With the sound of both parts, the voices are numbered again in the order they are now heard: a
/// sentence deleted in between must not give one voice the other's name.
#[tokio::test]
async fn resumed_with_sound_a_deleted_sentence_moves_no_name() {
    let core = keeping_recordings();
    let mut session = Session::new(core.inner.clone(), false);
    let m = session.create_meeting(Some("Revue Nova".into()), "user", Some("room".into()), None).await.unwrap();
    say(&mut session, "me", None, 1.0, 4.0, "On garde le plan Hublot.");
    say(&mut session, "me", None, 5.0, 9.0, "Rendez-vous jeudi.");
    say(&mut session, "me", None, 10.0, 12.0, "Parfait.");
    session.stop_by_user().await.unwrap();
    let turns = [turn("a", 0.0, 4.5), turn("b", 4.6, 9.5), turn("a", 9.6, 12.0)];
    diarized(&core, &m.id, &turns);
    name(&core, &m.id, "Eux-1", "Camille");
    name(&core, &m.id, "Eux-2", "Sacha");
    core.db().delete_segment(core.db().segments(&m.id, true, true).unwrap()[0].id).unwrap();
    resume(&mut session, &m.id, true).await;
    session.stop_by_user().await.unwrap();
    diarized(&core, &m.id, &turns);
    assert_eq!(who(&core, &m.id), ["Eux-2 Sacha", "Eux-1 Camille"]);
}

/// A call whose speakers are recognised live: a first part with `first` (live speaker, sentences),
/// resumed with its sound, then `then`. Each sentence lasts one second, one after the other.
async fn resumed_call(core: &Core, session: &mut Session, first: &[(&str, u32)], named: &[(&str, &str)], then: &[(&str, u32)]) -> Meeting {
    let m = session.create_meeting(Some("Point Atlas".into()), "user", None, None).await.unwrap();
    let speak = |session: &mut Session, part: &[(&str, u32)]| {
        let mut t = 0.0;
        for (speaker, n) in part {
            for _ in 0..*n {
                say(session, "them", Some(speaker), t, t + 1.0, "Oui.");
                t += 1.0;
            }
        }
    };
    speak(session, first);
    session.stop_by_user().await.unwrap();
    for (label, n) in named {
        name(core, &m.id, label, n);
    }
    resume(session, &m.id, true).await;
    speak(session, then);
    session.stop_by_user().await.unwrap();
    m
}

fn count(labels: &[String], label: &str) -> usize {
    labels.iter().filter(|l| *l == label).count()
}

/// Camille, named, says more after the resume, under a shifted label: the one the user named is
/// kept, for both parts.
#[tokio::test]
async fn resumed_call_the_named_label_wins() {
    let core = keeping_recordings();
    let mut session = Session::new(core.inner.clone(), false);
    // Camille is S1 (5 sentences) then S1 again, shifted to Eux-3 (20).
    let m = resumed_call(&core, &mut session, &[("S1", 5), ("S2", 2)], &[("Eux-1", "Camille")], &[("S1", 20)]).await;
    diarized(&core, &m.id, &[turn("a", 0.0, 5.0), turn("b", 5.0, 7.0), turn("a", 7.0, 27.0)]);
    let labels = who(&core, &m.id);
    assert_eq!((count(&labels, "Eux-1 Camille"), count(&labels, "Eux-2")), (25, 2), "{labels:?}");
}

/// A name given to the later label wins over an earlier label without one; without any name, the
/// earlier label wins.
#[tokio::test]
async fn resumed_call_named_then_earlier_then_most_sentences() {
    for named in [true, false] {
        let core = keeping_recordings();
        let mut session = Session::new(core.inner.clone(), false);
        let m = resumed_call(&core, &mut session, &[("S1", 5), ("S2", 2)], &[], &[("S1", 20)]).await;
        if named {
            name(&core, &m.id, "Eux-3", "Camille");
        }
        diarized(&core, &m.id, &[turn("a", 0.0, 5.0), turn("b", 5.0, 7.0), turn("a", 7.0, 27.0)]);
        let expected = if named { "Eux-3 Camille" } else { "Eux-1" };
        let labels = who(&core, &m.id);
        assert_eq!(count(&labels, expected), 25, "named: {named}, {labels:?}");
        let _ = std::fs::remove_dir_all(crate::paths::cache_dir().join(&m.id));
    }
}

/// The diarization hears one voice where two have a name: they are not merged.
#[tokio::test]
async fn resumed_call_two_named_voices_are_never_merged() {
    let core = keeping_recordings();
    let mut session = Session::new(core.inner.clone(), false);
    let names = [("Eux-1", "Camille"), ("Eux-2", "Sacha")];
    let m = resumed_call(&core, &mut session, &[("S1", 5), ("S2", 3)], &names, &[("S3", 2)]).await;
    diarized(&core, &m.id, &[turn("a", 0.0, 8.0), turn("b", 8.0, 10.0)]);
    let labels = who(&core, &m.id);
    assert_eq!((count(&labels, "Eux-1 Camille"), count(&labels, "Eux-2 Sacha")), (5, 3), "{labels:?}");
}

/// Resumed twice, the recording gone each time: every part's voices keep their own numbers.
#[tokio::test]
async fn resumed_twice_without_sound() {
    let core = keeping_recordings();
    let mut session = Session::new(core.inner.clone(), false);
    let m = room_with_two_names(&core, &mut session).await;
    resume(&mut session, &m.id, false).await;
    say(&mut session, "me", None, 1.0, 4.0, "C'est la première fois que je parle.");
    session.stop_by_user().await.unwrap();
    diarized(&core, &m.id, &[turn("a", 9.0, 14.0)]);
    name(&core, &m.id, "Eux-3", "Noor");
    resume(&mut session, &m.id, false).await;
    say(&mut session, "me", None, 1.0, 4.0, "Et moi aussi.");
    session.stop_by_user().await.unwrap();
    diarized(&core, &m.id, &[turn("a", 13.0, 18.0)]);
    assert_eq!(who(&core, &m.id), ["Eux-1 Camille", "Eux-2 Sacha", "Eux-3 Noor", "Eux-4"]);
}

/// Never resumed: two voices are numbered from 1, and a lone voice stays unnumbered. So does a lone
/// new voice after a resume when no earlier voice was numbered.
#[tokio::test]
async fn one_voice_in_all_stays_unnumbered() {
    let core = keeping_recordings();
    let mut session = Session::new(core.inner.clone(), false);
    let m = session.create_meeting(Some("Revue Cygne".into()), "user", Some("room".into()), None).await.unwrap();
    say(&mut session, "me", None, 1.0, 4.0, "Je suis seul.");
    session.stop_by_user().await.unwrap();
    diarized(&core, &m.id, &[turn("a", 0.0, 4.5)]);
    assert_eq!(who(&core, &m.id), ["Salle"]);
    resume(&mut session, &m.id, false).await;
    say(&mut session, "me", None, 1.0, 4.0, "Moi aussi.");
    session.stop_by_user().await.unwrap();
    diarized(&core, &m.id, &[turn("a", 4.0, 9.0)]);
    assert_eq!(who(&core, &m.id), ["Salle", "Salle"]);
}
