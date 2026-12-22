#![cfg(test)]
//! Notes written before a planned meeting (#1173): they keep the order the user gave them, become
//! the meeting's first notes when listening starts, say so in the summary's request and the
//! exports, stay with a meeting never listened to, and a note outside meetings can be cited there.
//! Invented data only.

use super::{Core, MemoInput};
use crate::Db;
use crate::agents::fake::FakeAgent;
use crate::db::NewNote;
use crate::events::LiveState;
use crate::model::*;
use std::time::Duration;

const ID: &str = "2026-12-23-1000-comite-cygne";

fn core() -> Core {
    let core = Core::new(Db::open_in_memory().unwrap(), Default::default()).unwrap();
    let mut s = core.settings();
    s.profile.language = "fr".into();
    core.save_settings(s).unwrap();
    core
}

fn iso(offset_s: i64) -> String {
    let t = jiff::Timestamp::now().checked_add(jiff::SignedDuration::from_secs(offset_s)).unwrap();
    khairan_protocol::iso8601(&t.in_tz("Europe/Paris").unwrap())
}

fn plan(core: &Core, id: &str, started_at: &str) {
    let m = Meeting {
        id: id.into(),
        title: Some("Comité Cygne".into()),
        title_source: Some("user".into()),
        started_at: started_at.into(),
        ended_at: None,
        status: "planned".into(),
        confidential: false,
        agent_provider: None,
        agent_session_id: None,
        correlation: None,
        call_app: None,
        project_id: None,
    };
    core.db().insert_meeting(&m).unwrap();
}

/// Listening starts on the planned meeting, as the live session does it.
fn start(core: &Core, started_at: &str) -> Meeting {
    let _ = core.db().activate_planned(ID, started_at, None, None, false).unwrap();
    let m = core.db().get_meeting(ID).unwrap().unwrap();
    *core.inner.live_state.lock().unwrap() = LiveState { state: "listening".into(), meeting: Some(m.clone()), ..Default::default() };
    m
}

fn texts(core: &Core) -> Vec<String> {
    core.db().notes(ID).unwrap().into_iter().map(|n| n.text).collect()
}

/// The prepared notes are the first ones of the meeting, without a time; those typed once listening
/// have theirs, even within the second of the start; one added afterwards is not « avant ».
#[test]
fn prepared_notes_are_the_first_ones_of_the_meeting() {
    let core = core();
    plan(&core, ID, &iso(3600));
    core.add_note(ID, "# Budget").unwrap();
    core.add_note(ID, "- demander le devis à Malo").unwrap();
    assert!(core.db().live_meeting().unwrap().is_none(), "writing notes starts nothing");
    let m = start(&core, &iso(0));
    core.add_note(ID, "Devis promis pour vendredi").unwrap();
    assert_eq!(texts(&core), ["# Budget", "- demander le devis à Malo", "Devis promis pour vendredi"]);
    let before: Vec<bool> = core.db().notes(ID).unwrap().iter().map(|n| n.is_before(&m)).collect();
    assert_eq!(before, [true, true, false]);

    let late =
        NewNote { meeting_id: ID, text: "Relancer Inès", source: "user", kind: NOTE_TEXT, at_s: None, private: false, ts: Some(&iso(60)) };
    assert!(!core.db().insert_note(&late).unwrap().is_before(&m), "added after the meeting");
}

/// A meeting planned at 14:00 and started early or late: what counts is the real start.
#[test]
fn before_means_before_the_real_start_whatever_the_offset() {
    let core = core();
    plan(&core, ID, "2026-12-23T14:00:00+01:00");
    let add = |ts: &str| {
        let n = NewNote { meeting_id: ID, text: "Point", source: "user", kind: NOTE_TEXT, at_s: None, private: false, ts: Some(ts) };
        core.db().insert_note(&n).unwrap()
    };
    // Written at 14:10, not started yet: still before.
    let late = add("2026-12-23T14:10:00+01:00");
    let planned = core.db().get_meeting(ID).unwrap().unwrap();
    assert!(late.is_before(&planned));
    let m = start(&core, "2026-12-23T14:12:00+01:00");
    assert!(late.is_before(&m));
    assert!(add("2026-12-23T13:11:59Z").is_before(&m), "14:11:59 in Paris");
    assert!(!add("2026-12-23T13:12:01Z").is_before(&m), "14:12:01 in Paris");
}

/// An outline is not typed from top to bottom: a line typed between two others stays there, also
/// when all of them were written within the same second, and never moves past the present.
#[test]
fn a_line_typed_between_two_others_stays_there() {
    let core = core();
    plan(&core, ID, &iso(3600));
    let budget = core.add_note(ID, "# Budget").unwrap();
    let team = core.add_note(ID, "# Équipe").unwrap();
    for text in ["- devis", "- prestataire", "- échéance"] {
        core.add_note_before(ID, text, team.id).unwrap();
    }
    core.add_note_before(ID, "Objectif : décider", budget.id).unwrap();
    let plan_line = core.add_note_before(ID, "# Plan", budget.id).unwrap();
    core.add_note_before(ID, "Bonjour à tous", plan_line.id).unwrap();
    core.add_note(ID, "- arrivée de Sacha").unwrap();
    let expected = [
        "Objectif : décider",
        "Bonjour à tous",
        "# Plan",
        "# Budget",
        "- devis",
        "- prestataire",
        "- échéance",
        "# Équipe",
        "- arrivée de Sacha",
    ];
    assert_eq!(texts(&core), expected);
    let m = start(&core, &iso(0));
    assert!(core.db().notes(ID).unwrap().iter().all(|n| n.is_before(&m)), "none was pushed into the meeting");

    // Listening: a line's place is its time.
    let n = core.add_note_before(ID, "Dit en réunion", budget.id).unwrap();
    assert!(n.at_s.is_some());
    assert_eq!(texts(&core).last().unwrap(), "Dit en réunion");
    assert!(core.add_note_before(ID, "  ", budget.id).is_err());
    assert!(core.add_note_before("absente", "x", budget.id).is_err());
}

/// Every place, one after the other, in a random-looking order: the notepad reads back as typed.
#[test]
fn any_order_of_typing_reads_back_as_typed() {
    let core = core();
    plan(&core, ID, &iso(3600));
    let mut lines: Vec<(i64, String)> = vec![];
    let mut seed = 7_usize;
    for i in 0..60 {
        seed = (seed * 31 + 17) % 1009;
        let at = seed % (lines.len() + 1);
        let text = format!("point {i}");
        let n = match lines.get(at) {
            Some((next, _)) => core.add_note_before(ID, &text, *next).unwrap(),
            None => core.add_note(ID, &text).unwrap(),
        };
        lines.insert(at, (n.id, text));
        let expected: Vec<String> = lines.iter().map(|l| l.1.clone()).collect();
        assert_eq!(texts(&core), expected, "after line {i}");
    }
}

/// The summary's request marks the prepared notes and says they are not what was said; without any,
/// nothing changes.
#[tokio::test]
async fn the_summary_knows_what_was_prepared() {
    let core = core();
    let mut agent = FakeAgent::install(&core);
    plan(&core, ID, &iso(3600));
    core.add_note(ID, "- demander le devis à Malo").unwrap();
    start(&core, &iso(0));
    core.add_note(ID, "Devis vendredi").unwrap();
    *core.inner.live_state.lock().unwrap() = LiveState::default();
    core.db().with(|c| c.execute("UPDATE meetings SET status='ended' WHERE id=?1", [ID])).unwrap();
    core.db().enqueue_job(JobKind::Report, Some(ID), &serde_json::json!({})).unwrap();
    let jobs = {
        let core = core.clone();
        tokio::spawn(async move { core.run_pending_jobs().await.unwrap() })
    };
    let run = agent.run().await;
    let p = run.req.prompt.clone();
    assert!(p.contains("- demander le devis à Malo (avant la réunion)\n- Devis vendredi (00:0"), "{p}");
    assert!(p.contains("a été préparée avant") && p.contains("pas abordé"), "{p}");
    run.answer("# Comité\n\n## En bref\nDevis vendredi.\n\n```json\n{\"decisions\": [], \"actions\": []}\n```");
    tokio::time::timeout(Duration::from_secs(10), jobs).await.unwrap().unwrap();

    let m = core.db().get_meeting(ID).unwrap().unwrap();
    let during: Vec<Note> = core.db().public_notes(ID, "fr").unwrap().into_iter().filter(|n| n.at_s.is_some()).collect();
    let p = crate::prompts::report(&m, "23 décembre", "[00:05] Eux : …", &during, &[], &Default::default());
    assert!(!p.contains("avant la réunion"), "{p}");
}

/// The Markdown export says which notes were prepared, in the interface language; a `.steno` file
/// brings them as such to the recipient.
#[test]
fn exports_and_shared_files_keep_the_mark() {
    let core = core();
    plan(&core, ID, &iso(3600));
    core.add_note(ID, "# Budget").unwrap();
    core.add_note(ID, "- demander le devis à Malo").unwrap();
    std::thread::sleep(Duration::from_millis(1100));
    start(&core, &iso(0));
    core.add_note(ID, "Devis vendredi").unwrap();
    *core.inner.live_state.lock().unwrap() = LiveState::default();
    core.db().with(|c| c.execute("UPDATE meetings SET status='done' WHERE id=?1", [ID])).unwrap();
    let md = core.export_meeting_as(ID, "markdown").unwrap();
    assert!(md.contains("### Budget (avant la réunion)\n- demander le devis à Malo (avant la réunion)\n- Devis vendredi (00:0"), "{md}");

    let other = self::core();
    let id = other.import_meeting_file(&core.export_meeting_file(ID, true, None).unwrap(), None, &Default::default()).unwrap().meeting_id;
    let m = other.db().get_meeting(&id).unwrap().unwrap();
    let before: Vec<bool> = other.db().notes(&id).unwrap().iter().map(|n| n.is_before(&m)).collect();
    assert_eq!(before, [true, true, false]);

    let mut s = core.settings();
    s.profile.language = "en".into();
    core.save_settings(s).unwrap();
    assert!(core.export_meeting_as(ID, "markdown").unwrap().contains("(before the meeting)"));
}

/// A planned meeting never listened to keeps its notes, stays in the list and is still found by
/// Search; « À venir » says which planned meetings have notes.
#[tokio::test]
async fn a_missed_meeting_keeps_its_notes() {
    let core = core();
    plan(&core, ID, &iso(-3 * 86_400));
    plan(&core, "vide", &iso(3600));
    plan(&core, "prete", &iso(7200));
    core.add_note(ID, "Demander le devis à Malo").unwrap();
    core.add_note("prete", "Ordre du jour").unwrap();
    let blank = core.add_note("vide", "x").unwrap();
    core.update_note(blank.id, " ").unwrap();
    crate::maintenance::run_once(&core.inner);
    assert_eq!(texts(&core), ["Demander le devis à Malo"]);
    assert_eq!(core.db().get_meeting(ID).unwrap().unwrap().status, "planned");
    assert!(core.db().list_meetings(&MeetingFilter::default()).unwrap().iter().any(|m| m.meeting.id == ID));
    assert!(core.db().search("devis", 20).unwrap().iter().any(|h| h.meeting_id == ID));
    let up = core.upcoming(7).await.unwrap();
    assert_eq!(up.with_notes, [ID, "prete"]);
    assert!(!up.planned.iter().any(|m| m.id == ID), "too old for « À venir »");
}

/// A confidential planned meeting: no AI request but the local AI's, no public search, no file.
#[tokio::test]
async fn a_confidential_meetings_prepared_notes_stay_on_the_computer() {
    let core = core();
    let mut agent = FakeAgent::install(&core);
    plan(&core, ID, &iso(3600));
    core.add_note(ID, "Salaires 2027 : attendre Inès").unwrap();
    core.set_confidential(ID, true).unwrap();
    assert!(core.db().search_public("Salaires", 20).unwrap().is_empty());
    let m = start(&core, &iso(0));
    assert!(m.confidential, "starting never makes it public");
    *core.inner.live_state.lock().unwrap() = LiveState::default();
    core.db().with(|c| c.execute("UPDATE meetings SET status='ended' WHERE id=?1", [ID])).unwrap();
    assert_eq!(crate::report::origin(&core.inner, &m).unwrap().agent, crate::local_model::AGENT_ID);
    core.db().enqueue_job(JobKind::Report, Some(ID), &serde_json::json!({})).unwrap();
    tokio::time::timeout(Duration::from_secs(10), core.run_pending_jobs()).await.unwrap().unwrap();
    assert_eq!(agent.pending(), 0, "nothing reached the cloud agent");
    assert!(core.export_meeting_file(ID, true, None).is_err());
}

/// « Associer à une réunion prévue… »: cited once, on top, neither moved nor copied; a confidential
/// note leaves the computer only as « (élément confidentiel) ».
#[test]
fn a_note_attached_to_a_planned_meeting_is_cited_on_top() {
    let core = core();
    plan(&core, ID, &iso(3600));
    core.add_note(ID, "- demander le devis à Malo").unwrap();
    let memo =
        core.create_memo(MemoInput { title: Some("Chiffres [2027]".into()), body: Some("120 k".into()), ..Default::default() }).unwrap();
    let line = core.attach_memo_to_meeting(memo.id, ID).unwrap();
    let cited = format!("[Chiffres \\[2027\\]](steno:note/{})", memo.id);
    assert_eq!(texts(&core), [cited.as_str(), "- demander le devis à Malo"]);
    assert_eq!(core.attach_memo_to_meeting(memo.id, ID).unwrap().id, line.id, "not cited twice");
    assert_eq!(texts(&core).len(), 2);
    assert_eq!(core.memo(memo.id).unwrap().body, "120 k");

    // Without a title: its first line. On an empty notepad too.
    plan(&core, "vide", &iso(7200));
    let untitled = core.create_memo(MemoInput { body: Some("Idées pour Nova\nsuite".into()), ..Default::default() }).unwrap();
    assert_eq!(core.attach_memo_to_meeting(untitled.id, "vide").unwrap().text, format!("[Idées pour Nova](steno:note/{})", untitled.id));

    let secret =
        core.create_memo(MemoInput { title: Some("Rachat Cygne".into()), confidential: Some(true), ..Default::default() }).unwrap();
    core.attach_memo_to_meeting(secret.id, ID).unwrap();
    assert!(texts(&core)[0].contains("Rachat Cygne"), "the user sees it");
    let public: Vec<String> = core.db().public_notes(ID, "fr").unwrap().into_iter().map(|n| n.text).collect();
    assert_eq!(public[0], "(élément confidentiel)");
    assert!(!core.db().get_meeting(ID).unwrap().unwrap().confidential, "the meeting stays as it was");

    let err = |id, meeting: &str| core.attach_memo_to_meeting(id, meeting).unwrap_err().to_string();
    assert_eq!(err(9_999, ID), "note introuvable");
    assert_eq!(err(memo.id, "absente"), "réunion introuvable");
    start(&core, &iso(0));
    assert_eq!(err(memo.id, ID), "cette réunion n'est pas une réunion prévue");
    core.delete_memo(memo.id).unwrap();
    assert!(core.attach_memo_to_meeting(memo.id, "vide").is_err(), "in the trash");
}
