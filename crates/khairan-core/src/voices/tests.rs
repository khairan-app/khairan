#![cfg(test)]
//! Remembered voices (#1029, D-027). Made-up people and made-up vectors.

use super::by_label;
use crate::Db;
use crate::core::{Core, CoreOptions};
use crate::db::NewSegment;
use crate::model::{Meeting, ProjectSettings};
use khairan_protocol::Voiceprint;
use std::path::PathBuf;

const MODEL: &str = "exemple-voix-1";
const LEA: [f32; 4] = [1.0, 0.0, 0.0, 0.0];
/// Cosine 0.8 with `LEA`: proposed.
const LEA_AGAIN: [f32; 4] = [0.8, 0.6, 0.0, 0.0];
const NADIA: [f32; 4] = [0.0, 0.0, 1.0, 0.0];
const STRANGER: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

fn core() -> Core {
    let core = bare_core();
    let mut s = core.settings();
    s.privacy.remember_voices = true;
    core.save_settings(s).unwrap();
    core
}

/// With the settings as installed.
fn bare_core() -> Core {
    let core = Core::new(Db::open_in_memory().unwrap(), Default::default()).unwrap();
    let mut s = core.settings();
    s.report.auto_summary = false;
    s.privacy.confidential_local_summary = false;
    core.save_settings(s).unwrap();
    core
}

fn voices_dir() -> PathBuf {
    crate::paths::home().join("voices")
}

fn people_file() -> PathBuf {
    voices_dir().join("people.json")
}

fn waiting_file(meeting: &str) -> PathBuf {
    voices_dir().join("waiting").join(format!("{meeting}.json"))
}

/// A call of `day` whose others are already told apart: one sentence of 40 s per label.
fn meeting(core: &Core, day: u32, labels: &[&str]) -> String {
    let id = format!("2026-03-{day:02}-1000-point-cygne");
    core.db()
        .insert_meeting(&Meeting {
            id: id.clone(),
            title: Some("Point Cygne".into()),
            title_source: Some("user".into()),
            started_at: format!("2026-03-{day:02}T10:00:00+01:00"),
            ended_at: Some(format!("2026-03-{day:02}T10:30:00+01:00")),
            status: "done".into(),
            confidential: false,
            agent_provider: None,
            agent_session_id: None,
            correlation: None,
            call_app: None,
            project_id: None,
        })
        .unwrap();
    for (i, label) in labels.iter().enumerate() {
        sentence(core, &id, label, "them", i as f64 * 40.0);
        core.db().upsert_speaker(&id, label, None).unwrap();
    }
    id
}

fn sentence(core: &Core, meeting: &str, label: &str, channel: &str, t0: f64) {
    core.db()
        .insert_segment(&NewSegment {
            meeting_id: meeting.into(),
            ts: "2026-03-12T10:00:00+01:00".into(),
            t0: Some(t0),
            t1: Some(t0 + 40.0),
            channel: channel.into(),
            speaker: label.into(),
            text: "Une phrase inventée.".into(),
            private: false,
            is_echo: false,
        })
        .unwrap();
}

fn print(speaker: &str, seconds: f64, vector: [f32; 4]) -> Voiceprint {
    Voiceprint { speaker: speaker.into(), model: MODEL.into(), seconds, vector: vector.to_vec() }
}

/// The voiceprints of a diarization arrive, one per label, with a minute of speech each.
fn heard(core: &Core, meeting: &str, voices: &[(&str, [f32; 4])]) {
    let voices = voices.iter().map(|(l, v)| (l.to_string(), print(l, 60.0, *v))).collect();
    core.inner.keep_voiceprints(meeting, voices);
}

fn proposed(core: &Core, meeting: &str, label: &str) -> Option<String> {
    core.meeting_voices(meeting).unwrap().into_iter().find(|v| v.label == label).and_then(|v| v.proposed_name)
}

fn can_remember(core: &Core, meeting: &str, label: &str) -> bool {
    core.meeting_voices(meeting).unwrap().iter().any(|v| v.label == label && v.can_remember)
}

/// The names remembered, with the number of meetings of each.
fn people(core: &Core) -> Vec<(String, u32)> {
    core.list_remembered_voices().unwrap().into_iter().map(|p| (p.name, p.meetings)).collect()
}

fn one(name: &str, meetings: u32) -> Vec<(String, u32)> {
    vec![(name.to_string(), meetings)]
}

/// Léa is remembered from the meeting of `day`.
fn remember_lea(core: &Core, day: u32) -> String {
    let m = meeting(core, day, &["Eux-1"]);
    heard(core, &m, &[("Eux-1", LEA)]);
    core.rename_speaker(&m, "Eux-1", "Léa Martin", true).unwrap();
    m
}

fn rewrite_waiting(meeting: &str, told_apart_at: &str) {
    let path = waiting_file(meeting);
    let mut json: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    json["told_apart_at"] = told_apart_at.into();
    std::fs::write(&path, serde_json::to_vec(&json).unwrap()).unwrap();
}

#[test]
fn off_by_default_nothing_is_asked_kept_or_said() {
    let core = bare_core();
    assert!(!core.settings().privacy.remember_voices);
    let m = meeting(&core, 1, &["Eux-1"]);
    assert!(!core.inner.wants_voiceprints(&m));
    heard(&core, &m, &[("Eux-1", LEA)]);
    core.rename_speaker(&m, "Eux-1", "Léa Martin", true).unwrap();
    assert!(core.meeting_voices(&m).unwrap().is_empty());
    assert!(people(&core).is_empty());
    assert!(!voices_dir().exists(), "created only when there is something to write");
}

#[test]
fn a_voice_is_remembered_only_with_the_box() {
    let core = core();
    let m = meeting(&core, 1, &["Eux-1", "Eux-2"]);
    assert!(core.inner.wants_voiceprints(&m));
    heard(&core, &m, &[("Eux-1", LEA), ("Eux-2", NADIA)]);
    assert!(can_remember(&core, &m, "Eux-1"));
    core.rename_speaker(&m, "Eux-1", "  Léa Martin ", true).unwrap();
    core.rename_speaker(&m, "Eux-2", "Nadia Roux", false).unwrap();
    assert_eq!(people(&core), one("Léa Martin", 1));
    let rows = core.meeting_voices(&m).unwrap();
    assert!(rows.iter().any(|v| v.label == "Eux-1" && v.remembered), "{rows:?}");
    assert!(rows.iter().any(|v| v.label == "Eux-2" && !v.remembered && v.can_remember), "{rows:?}");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = |p: PathBuf| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!((mode(voices_dir()), mode(voices_dir().join("waiting"))), (0o700, 0o700));
        assert_eq!((mode(people_file()), mode(waiting_file(&m))), (0o600, 0o600));
    }
}

#[test]
fn a_name_is_proposed_never_applied() {
    let core = core();
    remember_lea(&core, 1);
    let m = meeting(&core, 2, &["Eux-1", "Eux-2"]);
    let mut events = core.subscribe();
    heard(&core, &m, &[("Eux-1", LEA_AGAIN), ("Eux-2", STRANGER)]);
    assert_eq!(proposed(&core, &m, "Eux-1").as_deref(), Some("Léa Martin"));
    assert_eq!(proposed(&core, &m, "Eux-2"), None);
    assert!(core.db().speakers(&m).unwrap().iter().all(|s| s.display_name.is_none()), "nothing is applied");
    let told = std::iter::from_fn(|| events.try_recv().ok()).any(|e| matches!(e, crate::events::CoreEvent::MeetingsChanged));
    assert!(told, "the page of the meeting reads the proposal without a reload");

    // Yes: named like the user would, and the voice gets this meeting.
    core.rename_speaker(&m, "Eux-1", "Léa Martin", false).unwrap();
    assert_eq!(proposed(&core, &m, "Eux-1"), None);
    assert_eq!(people(&core), one("Léa Martin", 2));
}

#[test]
fn a_refused_name_is_not_proposed_again_for_that_voice_of_that_meeting() {
    let core = core();
    remember_lea(&core, 1);
    let m = meeting(&core, 2, &["Eux-1"]);
    heard(&core, &m, &[("Eux-1", LEA_AGAIN)]);
    core.refuse_voice(&m, "Eux-1").unwrap();
    assert_eq!(proposed(&core, &m, "Eux-1"), None);
    // The voices told apart again (the meeting was resumed).
    heard(&core, &m, &[("Eux-1", LEA_AGAIN)]);
    assert_eq!(proposed(&core, &m, "Eux-1"), None);
    // Another meeting still hears of it.
    let other = meeting(&core, 3, &["Eux-1"]);
    heard(&core, &other, &[("Eux-1", LEA)]);
    assert_eq!(proposed(&core, &other, "Eux-1").as_deref(), Some("Léa Martin"));
}

#[test]
fn a_voice_with_too_little_speech_is_neither_remembered_nor_proposed() {
    let core = core();
    let m = meeting(&core, 1, &["Eux-1"]);
    core.inner.keep_voiceprints(&m, vec![("Eux-1".into(), print("S1", 29.9, LEA))]);
    assert!(!can_remember(&core, &m, "Eux-1"));
    core.rename_speaker(&m, "Eux-1", "Léa Martin", true).unwrap();
    assert!(people(&core).is_empty());

    remember_lea(&core, 2);
    let later = meeting(&core, 3, &["Eux-1"]);
    core.inner.keep_voiceprints(&later, vec![("Eux-1".into(), print("S1", 29.9, LEA))]);
    assert_eq!(proposed(&core, &later, "Eux-1"), None);
    core.inner.keep_voiceprints(&later, vec![("Eux-1".into(), print("S1", 30.0, LEA))]);
    assert_eq!(proposed(&core, &later, "Eux-1").as_deref(), Some("Léa Martin"));
}

#[test]
fn a_match_under_the_threshold_or_from_another_model_proposes_nothing() {
    let core = core();
    remember_lea(&core, 1);
    let m = meeting(&core, 2, &["Eux-1"]);
    heard(&core, &m, &[("Eux-1", [0.64, 0.768_375, 0.0, 0.0])]);
    assert_eq!(proposed(&core, &m, "Eux-1"), None);
    heard(&core, &m, &[("Eux-1", [0.66, 0.751_266, 0.0, 0.0])]);
    assert_eq!(proposed(&core, &m, "Eux-1").as_deref(), Some("Léa Martin"));
    let other = Voiceprint { model: "exemple-voix-2".into(), ..print("S1", 60.0, LEA) };
    core.inner.keep_voiceprints(&m, vec![("Eux-1".into(), other)]);
    assert_eq!(proposed(&core, &m, "Eux-1"), None);
}

#[test]
fn two_people_equally_close_propose_nothing() {
    let core = core();
    let first = meeting(&core, 1, &["Eux-1", "Eux-2"]);
    // Both near the voice heard later: cosines 0.80 and 0.77.
    heard(&core, &first, &[("Eux-1", [0.8, 0.6, 0.0, 0.0]), ("Eux-2", [0.77, 0.0, 0.638_044, 0.0])]);
    core.rename_speaker(&first, "Eux-1", "Léa Martin", true).unwrap();
    core.rename_speaker(&first, "Eux-2", "Nadia Roux", true).unwrap();
    let m = meeting(&core, 2, &["Eux-1"]);
    heard(&core, &m, &[("Eux-1", LEA)]);
    assert_eq!(proposed(&core, &m, "Eux-1"), None);
}

#[test]
fn a_person_is_proposed_for_one_voice_of_a_meeting_the_closest() {
    let core = core();
    remember_lea(&core, 1);
    let m = meeting(&core, 2, &["Eux-1", "Eux-2"]);
    heard(&core, &m, &[("Eux-1", LEA_AGAIN), ("Eux-2", LEA)]);
    assert_eq!(proposed(&core, &m, "Eux-1"), None);
    assert_eq!(proposed(&core, &m, "Eux-2").as_deref(), Some("Léa Martin"));
    // Already named on a voice of this meeting: not proposed for another.
    core.rename_speaker(&m, "Eux-2", "lea martin", false).unwrap();
    let third = meeting(&core, 3, &["Eux-1", "Eux-2"]);
    core.rename_speaker(&third, "Eux-2", "Léa Martin", false).unwrap();
    heard(&core, &third, &[("Eux-1", LEA)]);
    assert_eq!(proposed(&core, &third, "Eux-1"), None);
}

#[test]
fn a_homonym_with_another_voice_is_left_out() {
    let core = core();
    remember_lea(&core, 1);
    let m = meeting(&core, 2, &["Eux-1"]);
    heard(&core, &m, &[("Eux-1", STRANGER)]);
    core.rename_speaker(&m, "Eux-1", "lea MARTIN", false).unwrap();
    assert_eq!(people(&core), one("Léa Martin", 1));
    // Close enough (0.5 or more): one more meeting of theirs.
    let near = meeting(&core, 3, &["Eux-1"]);
    heard(&core, &near, &[("Eux-1", [0.51, 0.860_174, 0.0, 0.0])]);
    core.rename_speaker(&near, "Eux-1", "Léa Martin", false).unwrap();
    assert_eq!(people(&core), one("Léa Martin", 2));
}

#[test]
fn a_name_corrected_takes_its_sample_back() {
    let core = core();
    remember_lea(&core, 1);
    let second = remember_lea(&core, 2);
    assert_eq!(people(&core), one("Léa Martin", 2));
    core.rename_speaker(&second, "Eux-1", "Hugo Blanc", false).unwrap();
    assert_eq!(people(&core), one("Léa Martin", 1));
    // The last sample gone, the person goes too.
    core.rename_speaker("2026-03-01-1000-point-cygne", "Eux-1", "", false).unwrap();
    assert!(people(&core).is_empty());
    assert!(!people_file().exists());
}

#[test]
fn a_name_given_before_the_voices_are_told_apart_counts_without_the_box() {
    let core = core();
    remember_lea(&core, 1);
    let m = meeting(&core, 2, &["Eux-1", "Eux-2", "Eux-3"]);
    core.rename_speaker(&m, "Eux-1", "Léa Martin", false).unwrap();
    core.rename_speaker(&m, "Eux-2", "Nadia Roux", false).unwrap();
    // A name a summary proposes is nobody's confirmation.
    core.db().upsert_speaker(&m, "Eux-3", Some("Léa Martin ?")).unwrap();
    heard(&core, &m, &[("Eux-1", LEA_AGAIN), ("Eux-2", NADIA), ("Eux-3", LEA)]);
    assert_eq!(people(&core), one("Léa Martin", 2), "nothing is remembered that was not asked");
    assert_eq!(proposed(&core, &m, "Eux-1"), None, "named already");
}

#[test]
fn a_summarys_proposal_saved_as_it_is_confirms_nothing() {
    let core = core();
    remember_lea(&core, 1);
    let m = meeting(&core, 2, &["Eux-1"]);
    heard(&core, &m, &[("Eux-1", LEA)]);
    core.rename_speaker(&m, "Eux-1", "Léa Martin ?", false).unwrap();
    assert_eq!(people(&core), one("Léa Martin", 1));
}

#[test]
fn neither_me_nor_the_users_own_name_is_remembered() {
    let core = core();
    let mut s = core.settings();
    s.profile.name = "Alex Durand".into();
    core.save_settings(s).unwrap();
    let m = meeting(&core, 1, &["Eux-1", "Eux-2", "Moi"]);
    heard(&core, &m, &[("Eux-1", LEA), ("Eux-2", NADIA), ("Moi", STRANGER)]);
    assert!(!can_remember(&core, &m, "Moi"));
    core.rename_speaker(&m, "Eux-1", "alex durand", true).unwrap();
    core.rename_speaker(&m, "Eux-2", "Moi", true).unwrap();
    core.rename_speaker(&m, "Moi", "Nadia Roux", true).unwrap();
    assert!(people(&core).is_empty());
}

#[test]
fn a_person_is_made_of_their_last_five_meetings() {
    let core = core();
    for day in [3, 4, 5, 6, 7, 1] {
        remember_lea(&core, day);
    }
    assert_eq!(people(&core), one("Léa Martin", 5));
    let list = core.list_remembered_voices().unwrap();
    assert!(list[0].last_meeting.starts_with("2026-03-07"), "{list:?}");
    let text = std::fs::read_to_string(people_file()).unwrap();
    assert!(!text.contains("2026-03-01"), "the oldest meeting is the one left out");
}

#[test]
fn what_waits_for_a_name_goes_after_seven_days() {
    let core = core();
    remember_lea(&core, 1);
    let m = meeting(&core, 2, &["Eux-1"]);
    heard(&core, &m, &[("Eux-1", LEA)]);
    let ago = |hours: i64| jiff::Timestamp::now().checked_sub(jiff::SignedDuration::from_hours(hours)).unwrap().to_string();
    rewrite_waiting(&m, &ago(7 * 24 - 1));
    assert!(can_remember(&core, &m, "Eux-1"));
    rewrite_waiting(&m, &ago(7 * 24 + 1));
    core.rename_speaker(&m, "Eux-1", "Nadia Roux", true).unwrap();
    assert_eq!(people(&core), one("Léa Martin", 1));
    assert!(core.meeting_voices(&m).unwrap().is_empty());
    assert!(!waiting_file(&m).exists(), "deleted when read");

    // And by the maintenance, without anybody reading it.
    heard(&core, &m, &[("Eux-1", LEA)]);
    rewrite_waiting(&m, &ago(8 * 24));
    let failures = crate::maintenance::run_once(&core.inner);
    assert!(failures.is_empty(), "{failures:?}");
    assert!(!waiting_file(&m).exists());
}

/// A voice of Léa remembered from the meeting of day 1, and one waiting in a meeting of day 2.
fn learnt_and_waiting(core: &Core) -> (String, String) {
    let learnt = remember_lea(core, 1);
    let waiting = meeting(core, 2, &["Eux-1"]);
    heard(core, &waiting, &[("Eux-1", NADIA)]);
    (learnt, waiting)
}

fn all_gone(core: &Core, waiting: &str) {
    assert!(people(core).is_empty(), "the samples learnt from it go");
    assert!(!waiting_file(waiting).exists(), "and what waits");
}

fn project(core: &Core, name: &str, confidential: bool) -> i64 {
    let id = core.create_project(name).unwrap().project.id;
    if confidential {
        core.set_project_settings(id, &ProjectSettings { confidential: true, ..Default::default() }).unwrap();
    }
    id
}

#[test]
fn a_meeting_made_confidential_by_its_switch_loses_both() {
    let core = core();
    let (learnt, waiting) = learnt_and_waiting(&core);
    core.set_confidential(&learnt, true).unwrap();
    core.set_confidential(&waiting, true).unwrap();
    all_gone(&core, &waiting);
    // Nothing from it, nor for it, any more.
    assert!(!core.inner.wants_voiceprints(&waiting));
    heard(&core, &waiting, &[("Eux-1", NADIA)]);
    assert!(!waiting_file(&waiting).exists());
    core.rename_speaker(&waiting, "Eux-1", "Nadia Roux", true).unwrap();
    assert!(people(&core).is_empty());
}

#[test]
fn nothing_is_proposed_in_a_confidential_meeting() {
    let core = core();
    remember_lea(&core, 1);
    let m = meeting(&core, 2, &["Eux-1"]);
    core.set_confidential(&m, true).unwrap();
    heard(&core, &m, &[("Eux-1", LEA)]);
    assert!(core.meeting_voices(&m).unwrap().is_empty());
    assert!(!waiting_file(&m).exists());
    assert_eq!(people(&core), one("Léa Martin", 1), "what was learnt elsewhere stays");
}

#[test]
fn a_project_made_confidential_takes_its_meetings_voices() {
    let core = core();
    let (learnt, waiting) = learnt_and_waiting(&core);
    let p = project(&core, "Cygne", false);
    core.set_meeting_project(&learnt, Some(p)).unwrap();
    core.set_meeting_project(&waiting, Some(p)).unwrap();
    core.set_project_settings(p, &ProjectSettings { confidential: true, ..Default::default() }).unwrap();
    all_gone(&core, &waiting);
}

#[test]
fn a_move_into_a_confidential_project_takes_the_voices() {
    let core = core();
    let (learnt, waiting) = learnt_and_waiting(&core);
    let p = project(&core, "Héron", true);
    core.set_meeting_project(&learnt, Some(p)).unwrap();
    core.set_meeting_project(&waiting, Some(p)).unwrap();
    all_gone(&core, &waiting);
}

#[test]
fn an_excluded_title_takes_the_voices() {
    let core = core();
    let (learnt, waiting) = learnt_and_waiting(&core);
    let mut s = core.settings();
    s.privacy.excluded_titles = vec!["entretien".into()];
    core.save_settings(s).unwrap();
    core.rename_meeting(&learnt, "Entretien annuel").unwrap();
    core.rename_meeting(&waiting, "Entretien annuel").unwrap();
    all_gone(&core, &waiting);
}

#[test]
fn what_another_device_withdraws_takes_the_voices() {
    let core = core();
    let (learnt, waiting) = learnt_and_waiting(&core);
    // The sync commits the change in the database, then hands what it withdrew to the core.
    let first = core.db().change_confidentiality(&learnt, true).unwrap();
    let second = core.db().change_confidentiality(&waiting, true).unwrap();
    core.inner.settle(&first);
    core.inner.settle(&second);
    all_gone(&core, &waiting);
}

#[test]
fn the_regular_pass_removes_what_should_not_be_there() {
    let core = core();
    let (learnt, waiting) = learnt_and_waiting(&core);
    // A change nobody told the core about, a meeting that is gone, and a name another device fixed.
    core.db().set_confidential(&waiting, true).unwrap();
    std::fs::copy(waiting_file(&waiting), waiting_file("2026-01-01-0000-inconnue")).unwrap();
    core.db().rename_speaker(&learnt, "Eux-1", "Hugo Blanc").unwrap();
    core.inner.sweep_voices();
    all_gone(&core, &waiting);
    assert!(!waiting_file("2026-01-01-0000-inconnue").exists());
}

#[test]
fn the_trash_keeps_what_waits_unread_and_a_deletion_for_good_removes_it() {
    let core = core();
    let (learnt, waiting) = learnt_and_waiting(&core);
    core.trash_meeting(&waiting).unwrap();
    assert!(core.meeting_voices(&waiting).unwrap().is_empty());
    core.inner.sweep_voices();
    assert!(waiting_file(&waiting).exists());
    core.restore_meeting(&waiting).unwrap();
    assert!(can_remember(&core, &waiting, "Eux-1"));

    core.trash_meeting(&waiting).unwrap();
    core.permanently_delete_meeting(&waiting).unwrap();
    assert!(!waiting_file(&waiting).exists());
    // Deleting a meeting does not forget the person: they are removed from the list (D-027).
    core.trash_meeting(&learnt).unwrap();
    core.permanently_delete_meeting(&learnt).unwrap();
    core.inner.sweep_voices();
    assert_eq!(people(&core), one("Léa Martin", 1));
}

#[test]
fn a_person_is_forgotten_one_by_one_or_all_at_once() {
    let core = core();
    remember_lea(&core, 1);
    let m = meeting(&core, 2, &["Eux-1", "Eux-2"]);
    heard(&core, &m, &[("Eux-1", LEA_AGAIN), ("Eux-2", NADIA)]);
    let id = core.list_remembered_voices().unwrap()[0].id.clone();
    core.forget_voice(&id).unwrap();
    assert!(people(&core).is_empty());
    assert_eq!(proposed(&core, &m, "Eux-1"), None, "nor proposed any more");
    core.rename_speaker(&m, "Eux-2", "Nadia Roux", true).unwrap();
    core.forget_all_voices().unwrap();
    assert!(people(&core).is_empty());
    assert!(!people_file().exists());
}

#[test]
fn delete_all_data_removes_the_folder() {
    let core = core();
    learnt_and_waiting(&core);
    core.delete_all_data().unwrap();
    assert!(!voices_dir().exists());
}

#[test]
fn a_phone_remembers_no_voice() {
    let phone =
        Core::new(Db::open_in_memory().unwrap(), CoreOptions { device: crate::core::DeviceKind::Phone, ..Default::default() }).unwrap();
    let mut s = phone.settings();
    s.privacy.remember_voices = true;
    assert!(phone.save_settings(s).is_err(), "the switch is refused");
    assert!(!phone.settings().privacy.remember_voices);
    let m = meeting(&phone, 1, &["Eux-1"]);
    assert!(!phone.inner.wants_voiceprints(&m));
    assert!(phone.meeting_voices(&m).is_err());
    assert!(phone.refuse_voice(&m, "Eux-1").is_err());
    assert!(phone.list_remembered_voices().is_err());
    assert!(phone.forget_voice("nobody").is_err());
    assert!(phone.forget_all_voices().is_err());
    // Naming still works, and keeps nothing.
    phone.rename_speaker(&m, "Eux-1", "Hugo Blanc", true).unwrap();
    assert!(!voices_dir().exists());
}

#[test]
fn turning_the_switch_off_deletes_what_waits_and_compares_nothing() {
    let core = core();
    let (learnt, waiting) = learnt_and_waiting(&core);
    let mut s = core.settings();
    s.privacy.remember_voices = false;
    core.save_settings(s).unwrap();
    assert!(!waiting_file(&waiting).exists());
    assert_eq!(people(&core), one("Léa Martin", 1), "the list stays");
    assert!(core.meeting_voices(&learnt).unwrap().is_empty());
    let m = meeting(&core, 3, &["Eux-1"]);
    heard(&core, &m, &[("Eux-1", LEA)]);
    assert!(!waiting_file(&m).exists());
    // A name corrected still takes its own back.
    core.rename_speaker(&learnt, "Eux-1", "Hugo Blanc", false).unwrap();
    assert!(people(&core).is_empty());
}

#[test]
fn an_imported_settings_file_never_turns_it_on_nor_names_it() {
    let core = bare_core();
    core.import_settings("[privacy]\nremember_voices = true\n").unwrap();
    assert!(!core.settings().privacy.remember_voices);
    let on = self::core();
    on.import_settings("[privacy]\nremember_voices = false\n").unwrap();
    assert!(on.settings().privacy.remember_voices);
    assert!(!on.export_settings().unwrap().contains("voices"));
}

#[test]
fn an_unreadable_file_is_set_aside() {
    let core = core();
    remember_lea(&core, 1);
    std::fs::write(people_file(), b"{ not json").unwrap();
    assert!(people(&core).is_empty());
    assert!(voices_dir().join("people.json.unreadable").exists());
    remember_lea(&core, 2);
    assert_eq!(people(&core), one("Léa Martin", 1));
    core.forget_all_voices().unwrap();
    assert!(!voices_dir().join("people.json.unreadable").exists());

    let m = meeting(&core, 3, &["Eux-1"]);
    heard(&core, &m, &[("Eux-1", LEA)]);
    std::fs::write(waiting_file(&m), br#"{"version":99,"told_apart_at":"2026-03-03T10:00:00Z","voices":[]}"#).unwrap();
    assert!(core.meeting_voices(&m).unwrap().is_empty());
}

/// The settings list every remembered person: a set-aside copy nobody sees does not stay.
#[test]
fn the_people_file_set_aside_goes_after_seven_days() {
    let core = core();
    remember_lea(&core, 1);
    let days_ago = |path: &std::path::Path, days: u64| {
        let at = std::time::SystemTime::now() - std::time::Duration::from_secs(days * 24 * 3600);
        std::fs::File::options().write(true).open(path).unwrap().set_modified(at).unwrap();
    };
    // Written long ago, unreadable only now: the days count from the moment it is set aside.
    std::fs::write(people_file(), b"not json").unwrap();
    days_ago(&people_file(), 30);
    assert!(core.list_remembered_voices().unwrap().is_empty());
    let aside = voices_dir().join("people.json.unreadable");
    core.inner.sweep_voices();
    assert!(aside.exists());
    days_ago(&aside, 8);
    core.inner.sweep_voices();
    assert!(!aside.exists());
}

#[test]
fn a_voiceprint_belongs_to_a_label_only_when_both_match_one_to_one() {
    let prints = || ["S1", "S2", "S3", "S4"].map(|s| print(s, 60.0, LEA)).to_vec();
    let said = [("S1", "Eux-1"), ("S1", "Eux-1"), ("S2", "Eux-2"), ("S2", "Eux-3"), ("S3", "Eux-4"), ("S4", "Eux-4")];
    let kept: Vec<(String, String)> = by_label(&said, prints()).into_iter().map(|(l, v)| (l, v.speaker)).collect();
    assert_eq!(kept, [("Eux-1".to_string(), "S1".to_string())]);
    // One voice only, everyone stays « Eux ».
    let kept = by_label(&[("S1", "Eux")], vec![print("S1", 60.0, LEA)]);
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].0, "Eux");
}

#[test]
fn nothing_of_a_voice_reaches_what_leaves_the_computer_or_copies_the_data() {
    let core = core();
    let m = remember_lea(&core, 1);
    core.db().save_report(&m, "## Compte rendu\n\nLéa Martin valide.", Some("claude"), None, false).unwrap();
    let vector = {
        let json: serde_json::Value = serde_json::from_slice(&std::fs::read(people_file()).unwrap()).unwrap();
        json["people"][0]["samples"][0]["vector"].as_str().unwrap().to_string()
    };
    let backup = crate::paths::backups_dir().join("copie.db");
    crate::paths::create_private_dir(&crate::paths::backups_dir()).unwrap();
    core.db().backup_to(&backup).unwrap();
    let speakers = crate::prompts::speaker_names(&core.db().speakers(&m).unwrap());
    let segments = core.db().segments(&m, false, false).unwrap();
    // What the sync sends: all a new device of the group is told and given.
    let sent = {
        use crate::db::device_sync::testing::{Device, capture, device};
        use crate::device_sync::exchange::{ANSWER_BYTES, Engine, PAGE_OBJECTS};
        use crate::device_sync::wire::Want;
        let here = Device::of(Db::open(&backup).unwrap(), 1, false);
        capture(&here);
        let page = here.engine.changes(device(2), None, PAGE_OBJECTS).unwrap();
        assert_eq!(page.left, 0);
        let wants: Vec<Want> =
            page.objects.iter().map(|h| Want { k: h.k, u: h.u.clone(), all: true, p: h.f.keys().cloned().collect() }).collect();
        serde_json::to_string(&(page, here.engine.values(&wants, ANSWER_BYTES).unwrap())).unwrap()
    };
    assert!(sent.contains("Léa Martin valide"), "the meeting is sent: {sent}");
    let outputs = [
        // The whole database: what the MCP server answers from.
        ("backup", String::from_utf8_lossy(&std::fs::read(&backup).unwrap()).into_owned()),
        ("sync", sent),
        ("khairan file", String::from_utf8_lossy(&core.export_meeting_file(&m, true, None).unwrap()).into_owned()),
        ("export", core.export_meeting_as(&m, "markdown").unwrap()),
        ("settings export", core.export_settings().unwrap()),
        ("prompt", crate::prompts::format_transcript(&segments, &speakers)),
    ];
    for (name, text) in outputs {
        // The setting's own name is the one place the word may be: it says on or off.
        let text = text.replace("remember_voices", "");
        assert!(!text.contains(&vector), "{name} holds the voiceprint");
        assert!(!text.contains("voices"), "{name} says where voices are");
    }
}

/// A sidecar that notes each command in `log` and tells two voices apart, with their
/// voiceprints when they were asked for.
#[cfg(unix)]
fn sidecar(log: &std::path::Path) -> crate::live::SidecarSpec {
    let script = r#"
prints='"voiceprints":[{"speaker":"S1","model":"exemple-voix-1","seconds":40,"vector":[1,0,0,0]},{"speaker":"S2","model":"exemple-voix-1","seconds":40,"vector":[0,0,1,0]}]'
turns='[{"t0":0,"t1":40,"speaker":"S1"},{"t0":40,"t1":80,"speaker":"S2"}]'
while IFS= read -r line; do
    printf '%s\n' "$line" >> "$1"
    case "$line" in *'"voiceprints":true'*) said=",$prints" ;; *) said="" ;; esac
    case "$line" in
        *'"cmd":"diarize"'*)
            id=$(printf '%s' "$line" | sed 's/.*"meeting_id":"\([^"]*\)".*/\1/')
            printf '{"type":"diarization","meeting_id":"%s","turns":%s%s}\n' "$id" "$turns" "$said" ;;
        *'"cmd":"transcribe_file"'*)
            id=$(printf '%s' "$line" | sed 's/.*"request_id":"\([^"]*\)".*/\1/')
            printf '{"type":"file_segment","request_id":"%s","t0":1,"t1":39,"text":"Une phrase."}\n' "$id"
            printf '{"type":"file_segment","request_id":"%s","t0":41,"t1":79,"text":"Une autre."}\n' "$id"
            printf '{"type":"file_done","request_id":"%s","duration":80,"turns":%s%s}\n' "$id" "$turns" "$said" ;;
        *'"cmd":"shutdown"'*) exit 0 ;;
    esac
done
"#;
    crate::live::SidecarSpec {
        program: "sh".into(),
        args: vec!["-c".into(), script.into(), "fake-sidecar".into(), log.display().to_string()],
    }
}

#[cfg(unix)]
fn listening_core(log: &std::path::Path, on: bool) -> Core {
    let core = Core::new(Db::open_in_memory().unwrap(), CoreOptions { sidecar: Some(sidecar(log)), ..Default::default() }).unwrap();
    let mut s = core.settings();
    s.report.auto_summary = false;
    s.privacy.remember_voices = on;
    core.save_settings(s).unwrap();
    core
}

/// A second of silence, enough to be a readable recording.
#[cfg(unix)]
fn recording(meeting: &str, journal: &str) {
    let dir = crate::paths::cache_dir().join(meeting);
    crate::paths::create_private_dir(&dir).unwrap();
    let mut wav = b"RIFF".to_vec();
    wav.extend(32036u32.to_le_bytes());
    wav.extend(b"WAVEfmt ");
    wav.extend(16u32.to_le_bytes());
    wav.extend([1u16, 1].iter().flat_map(|x| x.to_le_bytes()));
    wav.extend([16000u32, 32000].iter().flat_map(|x| x.to_le_bytes()));
    wav.extend([2u16, 16].iter().flat_map(|x| x.to_le_bytes()));
    wav.extend(b"data");
    wav.extend(32000u32.to_le_bytes());
    wav.resize(wav.len() + 32000, 0);
    std::fs::write(dir.join("them.wav"), &wav).unwrap();
    std::fs::write(dir.join("me.wav"), &wav).unwrap();
    if !journal.is_empty() {
        std::fs::write(dir.join("journal.jsonl"), journal).unwrap();
    }
}

/// Tells the voices of a meeting apart through the sidecar; returns what was asked.
#[cfg(unix)]
async fn diarize(core: &Core, meeting: &str, log: &std::path::Path) -> String {
    crate::live::diarize(&core.inner, meeting, &Default::default()).await.unwrap();
    std::fs::read_to_string(log).unwrap().lines().rfind(|l| l.contains("\"cmd\":\"diarize\"")).unwrap().to_string()
}

#[cfg(unix)]
fn listen(core: &Core) {
    let handle = crate::live::spawn(core.inner.clone(), false);
    *core.inner.live.lock().unwrap() = Some(handle);
}

/// A meeting in `channel` with two sentences, not told apart yet.
#[cfg(unix)]
fn ended(core: &Core, day: u32, in_person: bool) -> String {
    let id = format!("2026-04-{day:02}-1000-point-heron");
    core.db()
        .insert_meeting(&Meeting {
            id: id.clone(),
            title: Some("Point Héron".into()),
            title_source: Some("user".into()),
            started_at: format!("2026-04-{day:02}T10:00:00+02:00"),
            ended_at: Some(format!("2026-04-{day:02}T10:30:00+02:00")),
            status: "done".into(),
            confidential: false,
            agent_provider: None,
            agent_session_id: None,
            correlation: None,
            call_app: in_person.then(|| "room".to_string()),
            project_id: None,
        })
        .unwrap();
    let (channel, label) = if in_person { ("me", "Salle") } else { ("them", "Eux") };
    sentence(core, &id, label, channel, 0.0);
    sentence(core, &id, label, channel, 40.0);
    id
}

#[cfg(unix)]
#[tokio::test]
async fn voiceprints_are_asked_only_with_the_switch_and_never_for_a_confidential_meeting() {
    let dir = tempfile::tempdir().unwrap();
    for (day, on, confidential, asked) in [(1, false, false, false), (2, true, true, false), (3, true, false, true)] {
        let log = dir.path().join(format!("{day}.log"));
        let core = listening_core(&log, on);
        listen(&core);
        let m = ended(&core, day, false);
        if confidential {
            core.set_confidential(&m, true).unwrap();
        }
        recording(&m, "");
        let command = diarize(&core, &m, &log).await;
        assert_eq!(command.contains("\"voiceprints\":true"), asked, "{command}");
        assert_eq!(can_remember(&core, &m, "Eux-1") && can_remember(&core, &m, "Eux-2"), asked);
        assert_eq!(waiting_file(&m).exists(), asked);
        std::fs::remove_dir_all(crate::paths::cache_dir().join(&m)).unwrap();
    }
}

#[cfg(unix)]
#[tokio::test]
async fn a_meeting_in_the_room_with_an_aside_keeps_nothing() {
    let dir = tempfile::tempdir().unwrap();
    for (day, journal, kept) in [(1, "", true), (2, "{\"at\":1.0,\"aside\":true}\n{\"at\":2.0,\"aside\":false}\n", false)] {
        let log = dir.path().join(format!("{day}.log"));
        let core = listening_core(&log, true);
        listen(&core);
        let m = ended(&core, day, true);
        recording(&m, journal);
        let command = diarize(&core, &m, &log).await;
        assert_eq!(command.contains("\"voiceprints\":true"), kept, "{command}");
        assert_eq!(waiting_file(&m).exists(), kept);
        std::fs::remove_dir_all(crate::paths::cache_dir().join(&m)).unwrap();
    }
}

#[cfg(unix)]
#[tokio::test]
async fn an_imported_recording_has_its_voices_wait_unless_confidential() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("reunion.wav");
    std::fs::write(&file, b"RIFF").unwrap();
    for (on, confidential, asked) in [(false, false, false), (true, true, false), (true, false, true)] {
        let log = dir.path().join(format!("{on}-{confidential}.log"));
        let core = listening_core(&log, on);
        let request = crate::recording_import::RecordingImportRequest {
            path: file.display().to_string(),
            confidential,
            title: None,
            started_at: None,
            project_id: None,
            context: None,
        };
        let mut events = core.subscribe();
        core.import_recording(&request).unwrap();
        let meeting = tokio::time::timeout(std::time::Duration::from_secs(20), async {
            loop {
                if let crate::events::CoreEvent::RecordingImport(r) = events.recv().await.unwrap()
                    && r.state != "running"
                {
                    return r.meeting_id.expect("imported");
                }
            }
        })
        .await
        .unwrap();
        let command = std::fs::read_to_string(&log).unwrap();
        assert_eq!(command.contains("\"voiceprints\":true"), asked, "{command}");
        assert_eq!(waiting_file(&meeting).exists(), asked);
        assert_eq!(can_remember(&core, &meeting, "Eux-2"), asked);
    }
}
