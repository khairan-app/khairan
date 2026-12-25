//! What another device tells of its meetings, written here. Made-up data only.

use super::ids::Part;
use super::meeting_testing::*;
use super::testing::*;
use super::{ids, meetings};
use crate::db::{Db, ExtractFilter};
use crate::device_sync::state::Kind;
use crate::model::{CheckStatus, JobKind, ReplacedDecision, ReportRef};
use crate::planning::Participant;
use serde_json::json;
use std::collections::BTreeSet;

/// A meeting with something of everything.
pub(super) fn full(db: &Db) -> String {
    let p = project(db, "Cygne", "Le site du port");
    let id = meeting(db, "Point Cygne", &["Bonjour Camille.", "Hublot est prêt.", "On livre mardi."]);
    ignore(db.attach_meeting(&id, Some(p)).unwrap());
    let guest =
        |name: &str, source: &str| Participant { name: name.into(), email: Some(format!("{name}@exemple.fr")), source: source.into() };
    db.set_participants(&id, &[guest("Camille", "calendar"), guest("Paul", "manual")]).unwrap();
    db.set_meeting_context(&id, "Le contexte", Some("daily")).unwrap();
    db.add_context_file(&id, "plan.md", "md", 4, "Plan", false).unwrap();
    db.add_context_file(&id, "devis.md", "md", 5, "Devis", true).unwrap();
    db.set_meeting_tags(&id, &["Suivi".into(), "Port/Accueil".into()]).unwrap();
    db.rename_speaker(&id, "Eux-1", "Camille").unwrap();
    correct(db, &id, 2, "Hublot est livré.");
    for text in ["Rappeler Camille", "Demander le plan", "Voir les horaires"] {
        line(db, &id, text);
    }
    summarize(
        db,
        &id,
        "# Point\n\nLivrer mardi. Relire. Envoyer le devis.",
        &["Livrer mardi"],
        &["Paul: Relire", "Camille: Envoyer le devis", "Paul: Ranger"],
    );
    let done = action(db, &id, "Envoyer le devis");
    db.set_action_status(done, "done").unwrap();
    db.set_action_check(done, Some((CheckStatus::Done, "Envoyé lundi", Some("https://exemple.fr/devis")))).unwrap();
    db.remove_action(action(db, &id, "Ranger")).unwrap();
    db.create_extract(&id, &[sentence(db, &id, 1), sentence(db, &id, 3)], Some("Accueil")).unwrap();
    id
}

/// What the user reads of the meeting `id`, through the same functions as the interface.
fn read_out(d: &Db, id: &str) -> Vec<String> {
    let m = d.get_meeting(id).unwrap().unwrap_or_else(|| panic!("{id} is not to be seen"));
    let instant = |t: &str| khairan_protocol::parse_rfc3339(t).unwrap().timestamp().to_string();
    let mut out = vec![format!(
        "{:?} {:?} {} {:?} {:?} {}",
        m.title,
        m.title_source,
        instant(&m.started_at),
        m.ended_at.as_deref().map(instant),
        m.call_app,
        m.confidential
    )];
    out.push(format!("project {:?}", m.project_id.map(|p| d.get_project(p).unwrap().unwrap().name)));
    out.extend(transcript(d, id));
    out.extend(
        d.segments(id, false, false).unwrap().iter().map(|s| format!("{} {:?} {:?} {:?}", instant(&s.ts), s.t0, s.t1, s.original_text)),
    );
    out.extend(d.speakers(id).unwrap().iter().map(|s| format!("{} {:?}", s.label, s.display_name)));
    out.extend(d.participants(id).unwrap().iter().map(|p| format!("{} {:?} {}", p.name, p.email, p.source)));
    out.extend(d.notes(id).unwrap().iter().map(|n| format!("{} {:?} {} {} {}", instant(&n.ts), n.at_s, n.kind, n.source, n.text)));
    out.push(format!("{:?}", d.meeting_tags(id).unwrap()));
    // Two documents added in one second come in any order.
    let docs: BTreeSet<String> = d.context_texts(id).unwrap().iter().map(|(name, text, cut)| format!("{name} {text} {cut}")).collect();
    out.extend(docs);
    out.extend(column(d, &format!("SELECT text || ' ' || coalesce(template, '') FROM live_meeting_context WHERE meeting_id='{id}'")));
    out.extend(
        d.get_report(id)
            .unwrap()
            .iter()
            .map(|r| format!("{} {} {:?} {:?} {} {}", r.markdown, instant(&r.generated_at), r.provider, r.model, r.correlated, r.edited)),
    );
    out.extend(d.chapters(id).unwrap().iter().map(|c| format!("{:?} {}", c.t0, c.title)));
    for a in d.actions(id).unwrap() {
        let check = a.check.map(|c| format!("{:?} {} {:?} {} {}", c.status, c.evidence, c.url, instant(&c.checked_at), c.stale));
        out.push(format!("{:?} {} {:?} {} {check:?} {:?}", a.owner, a.text, a.due, a.status, a.source.map(|s| (s.t0, s.t1))));
    }
    out.extend(column(d, &format!("SELECT 'removed ' || text FROM removed_actions WHERE meeting_id='{id}' ORDER BY text")));
    for decision in d.decisions(id).unwrap() {
        out.push(format!("{} {:?} {:?}", decision.text, decision.replaced_by, decision.source.map(|s| (s.t0, s.t1))));
    }
    for e in d.extracts(&ExtractFilter { meeting_id: Some(id), ..Default::default() }).unwrap() {
        out.push(format!("{:?} {:?}", e.title, e.sentences.iter().map(|s| s.text.clone()).collect::<Vec<_>>()));
    }
    out
}

/// Both devices show the meeting `id` of `a` the same, and know the same of everything.
fn same(a: &Device, id: &str, b: &Device) {
    assert_eq!(read_out(a, id), read_out(b, &b.meeting_of(a, id)));
    assert_eq!(a.shown(), b.shown());
    assert_eq!(a.all(), b.all());
}

/// Wherever that is read, and however late.
#[test]
fn an_action_is_removed_since_its_user_removed_it() {
    let (a, b) = pair();
    let id = meeting(&a, "Point", &["Bonjour."]);
    summarize(&a, &id, "# Point", &[], &["Camille: Relire"]);
    sync(&a, &b);
    a.remove_action(action(&a, &id, "Relire")).unwrap();
    run(&a, "UPDATE removed_actions SET removed_at='2026-12-02T10:00:00+01:00'", &[]);
    sync(&a, &b);
    assert_eq!(column(&b, "SELECT unixepoch(removed_at) - unixepoch('2026-12-02T09:00:00Z') FROM removed_actions"), ["0"]);
}

#[test]
fn a_meeting_comes_whole_to_the_other_computer() {
    let a = Device::first(1);
    let id = full(&a);
    let b = Device::joining(2);
    sync(&a, &b);
    let there = b.meeting_of(&a, &id);
    same(&a, &id, &b);
    assert_eq!(read_out(&b, &there).len(), 25);
    let spans = |d: &Db| column(d, "SELECT t0 || ' ' || t1 FROM extracts");
    assert_eq!((spans(&a), spans(&b)), (vec!["0.0 24.5".into()], vec!["0.0 24.5".into()]));
    // Named as a meeting listened to here, and finished: nothing starts.
    let start = khairan_protocol::parse_rfc3339(START).unwrap().timestamp().to_zoned_datetime(jiff::tz::TimeZone::system());
    assert_eq!(there, format!("{}-point-cygne", start.strftime("%Y-%m-%d-%H%M")));
    assert_eq!(b.get_meeting(&there).unwrap().unwrap().status, "done");
    assert_eq!((count(&b, "jobs"), count(&b, "requests"), count(&b, "report_versions")), (0, 0, 1));
    assert!(b.told().iter().any(|done| done.meetings.contains(&there)));
    // Written once: nothing of it is read again, nor told as if it came from here.
    let (from_a, from_b) = (a.seq(), b.seq());
    assert_eq!(dirty(&b), Vec::<String>::new());
    sync(&a, &b);
    assert_eq!((a.seq(), b.seq()), (from_a, from_b));
}

#[test]
fn each_change_goes_both_ways() {
    type Change = (&'static str, fn(&Db, &str));
    let changes: &[Change] = &[
        ("title", |d, id| d.rename_meeting(id, "Point Hublot").unwrap()),
        ("title again", |d, id| d.rename_meeting(id, "Point du port").unwrap()),
        ("out of its project", |d, id| ignore(d.attach_meeting(id, None).unwrap())),
        ("in a project", |d, id| {
            let p = column(d, "SELECT id FROM projects").first().unwrap().parse().unwrap();
            ignore(d.attach_meeting(id, Some(p)).unwrap());
        }),
        ("people", |d, id| {
            d.set_participants(id, &[Participant { name: "Zoé".into(), email: None, source: "manual".into() }]).unwrap();
        }),
        ("nobody", |d, id| d.set_participants(id, &[]).unwrap()),
        ("context", |d, id| d.set_meeting_context(id, "Un autre contexte", None).unwrap()),
        ("no context", |d, id| d.set_meeting_context(id, "", Some("daily")).unwrap()),
        ("a document", |d, id| ignore(d.add_context_file(id, "notes.md", "md", 5, "Notes", false).unwrap())),
        ("a document less", |d, id| {
            let doc = column(d, &format!("SELECT min(id) FROM context_files WHERE meeting_id='{id}'"))[0].parse().unwrap();
            ignore(d.delete_context_file(doc).unwrap());
        }),
        ("tags", |d, id| ignore(d.set_meeting_tags(id, &["Port/Accueil".into(), "Urgent".into()]).unwrap())),
        ("no tag", |d, id| ignore(d.set_meeting_tags(id, &[]).unwrap())),
        ("a speaker", |d, id| d.rename_speaker(id, "Eux-1", "Zoé").unwrap()),
        ("a speaker without a name", |d, id| d.rename_speaker(id, "Eux-1", "").unwrap()),
        ("a correction", |d, id| correct(d, id, 1, "Bonjour à tous.")),
        ("another", |d, id| correct(d, id, 1, "Bonjour tout le monde.")),
        ("no correction", |d, id| ignore(d.edit_segment_text(sentence(d, id, 1), None).unwrap())),
        ("a sentence deleted", |d, id| ignore(d.delete_segment(sentence(d, id, 3)).unwrap())),
        ("an aside", |d, id| hide(d, id, 2)),
        ("a line", |d, id| ignore(line(d, id, "Une ligne de plus"))),
        ("a line changed", |d, id| {
            let first = d.notes(id).unwrap()[0].id;
            d.update_note(first, "Rappeler Camille mardi").unwrap();
        }),
        ("a line deleted", |d, id| {
            let first = d.notes(id).unwrap()[0].id;
            d.delete_note(first).unwrap();
        }),
        ("an action", |d, id| ignore(d.add_action(id, Some("Zoé"), "Commander", Some("lundi")).unwrap())),
        ("an action changed", |d, id| {
            ignore(d.update_action(action(d, id, "Commander"), Some("Commander les écrans"), Some(None), Some(Some("mardi"))).unwrap());
        }),
        ("an action done", |d, id| d.set_action_status(action(d, id, "Commander les écrans"), "done").unwrap()),
        ("an action to do", |d, id| d.set_action_status(action(d, id, "Commander les écrans"), "open").unwrap()),
        ("an action checked", |d, id| {
            ignore(d.set_action_check(action(d, id, "Commander les écrans"), Some((CheckStatus::InProgress, "En cours", None))).unwrap());
        }),
        ("an action removed", |d, id| d.remove_action(action(d, id, "Relire")).unwrap()),
        ("an action back", |d, id| {
            let removed = column(d, &format!("SELECT id FROM removed_actions WHERE meeting_id='{id}' AND text='Relire'"));
            d.restore_action(removed[0].parse().unwrap()).unwrap();
        }),
        ("a decision", |d, id| ignore(d.update_decision(decision(d, id, "Livrer mardi"), "Livrer mercredi").unwrap())),
        ("a summary", |d, id| ignore(d.edit_report(id, "# Point\n\nTout va bien.").unwrap())),
        ("another summary", |d, id| summarize(d, id, "# Encore", &["Livrer jeudi"], &["Paul: Relire", "Zoé: Prévenir"])),
        ("an extract", |d, id| ignore(d.create_extract(id, &[sentence(d, id, 1)], None).unwrap())),
        ("an extract named", |d, _| {
            let last = column(d, "SELECT max(id) FROM extracts")[0].parse().unwrap();
            ignore(d.rename_extract(last, Some("Début")).unwrap());
        }),
        ("an extract deleted", |d, _| {
            let first = column(d, "SELECT min(id) FROM extracts")[0].parse().unwrap();
            ignore(d.delete_extract(first).unwrap());
        }),
        ("a replaced decision", |d, id| {
            let next = meeting(d, "Suite", &["On change."]);
            summarize(d, &next, "# Suite", &["Livrer vendredi"], &[]);
            let old = decision(d, id, "Livrer jeudi");
            d.set_replaced_decisions(&next, &[ReplacedDecision { id: old, by: "Livrer vendredi".into() }]).unwrap();
        }),
    ];
    // Made on the first computer, then on the second.
    for on_first in [true, false] {
        let (a, b) = pair();
        let id = full(&a);
        sync(&a, &b);
        let there = b.meeting_of(&a, &id);
        for (what, change) in changes {
            let before = read_out(&a, &id);
            if on_first {
                change(&a, &id);
            } else {
                change(&b, &there);
            }
            sync(&a, &b);
            assert_ne!(read_out(&a, &id), before, "{what}");
            assert_eq!(read_out(&a, &id), read_out(&b, &there), "{what}");
            assert_eq!(a.shown(), b.shown(), "{what}");
            assert_eq!(a.all(), b.all(), "{what}");
            let (from_a, from_b) = (a.seq(), b.seq());
            sync(&a, &b);
            assert_eq!((a.seq(), b.seq()), (from_a, from_b), "{what}: they go on telling each other");
        }
        assert_eq!((count(&a, "jobs"), count(&b, "jobs")), (0, 0));
        assert_eq!(count(&a, "sync_objects"), count(&b, "sync_objects"));
    }
}

#[test]
fn what_the_sentences_are_named_by_stays() {
    let (a, b) = pair();
    let id = full(&a);
    sync(&a, &b);
    let there = b.meeting_of(&a, &id);
    let rows = |d: &Db, id: &str| column(d, &format!("SELECT id FROM segments WHERE meeting_id='{id}' ORDER BY seq"));
    let before = rows(&b, &there);
    correct(&a, &id, 1, "Bonjour à tous.");
    ignore(a.delete_segment(sentence(&a, &id, 2)).unwrap());
    say(&a, &id, "Une de plus.");
    sync(&a, &b);
    let after = rows(&b, &there);
    assert_eq!((after.len(), &after[..2]), (3, &[before[0].clone(), before[2].clone()][..]));
    same(&a, &id, &b);
}

#[test]
fn a_summary_that_comes_is_one_more_version_and_starts_nothing() {
    let (a, b) = pair();
    let id = full(&a);
    sync(&a, &b);
    let there = b.meeting_of(&a, &id);
    ignore(a.edit_report(&id, "# Relu").unwrap());
    let correlated = ReportRef {
        id: 0,
        kind: "pr".into(),
        reference: "#12".into(),
        title: Some("Accueil".into()),
        url: Some("https://exemple.fr/12".into()),
        verified: true,
        note: None,
    };
    ignore(a.save_correlation(&id, &Default::default(), "# Relu\n\n## Lien", ("claude", None), &[correlated]).unwrap());
    sync(&a, &b);
    same(&a, &id, &b);
    let versions = column(&b, &format!("SELECT markdown FROM report_versions WHERE meeting_id='{there}' ORDER BY version"));
    // The one between was replaced before it was told.
    assert_eq!(versions, ["# Point\n\nLivrer mardi. Relire. Envoyer le devis.", "# Relu\n\n## Lien"]);
    assert_eq!(b.refs(&there).unwrap().len(), 1);
    assert_eq!(count(&b, "jobs"), 0);
    // The same said again (only its links change) is no version.
    run(&a, "UPDATE report_refs SET title='Page d''accueil'", &[]);
    sync(&a, &b);
    assert_eq!((count(&b, "report_versions"), b.refs(&there).unwrap()[0].title.as_deref()), (2, Some("Page d'accueil")));
}

#[test]
fn the_translation_of_a_summary_stays_where_it_was_asked_for() {
    let (a, b) = pair();
    let id = meeting(&a, "Point Cygne", &["Bonjour."]);
    summarize(&a, &id, "# Point", &[], &[]);
    sync(&a, &b);
    let there = b.meeting_of(&a, &id);
    let seq = b.seq();
    run(
        &b,
        "INSERT INTO report_translations (meeting_id, language, markdown, source_hash, agent, created_at) \
         VALUES (?1, 'en', '# Meeting', 'of the first summary', 'claude', '2026-12-01T09:40:00Z')",
        &[&there],
    );
    capture(&b);
    assert_eq!(b.seq(), seq, "the others have nothing to read");
    // Another summary comes: its hash tells that the translation is of an earlier one.
    summarize(&a, &id, "# Point\n\nRelire.", &[], &[]);
    sync(&a, &b);
    same(&a, &id, &b);
    assert_eq!(count(&a, "report_translations"), 0);
    assert_eq!(column(&b, "SELECT markdown || ', ' || source_hash FROM report_translations"), ["# Meeting, of the first summary"]);
}

#[test]
fn a_summary_that_comes_spares_the_one_that_waits_for_its_quota() {
    let (a, b) = pair();
    let id = meeting(&a, "Point Cygne", &["Bonjour."]);
    sync(&a, &b);
    let there = b.meeting_of(&a, &id);
    b.set_meeting_status(&there, "processing").unwrap();
    b.enqueue_job(JobKind::Report, Some(&there), &json!({"quota": {"agent": "claude"}})).unwrap();
    summarize(&a, &id, "# Point", &[], &[]);
    sync(&a, &b);
    assert_eq!(
        (column(&b, "SELECT status FROM jobs"), b.get_meeting(&there).unwrap().unwrap().status),
        (vec!["cancelled".into()], "done".into())
    );
    same(&a, &id, &b);
}

#[test]
fn a_decision_waits_for_the_meeting_that_replaced_it() {
    let (a, b) = pair();
    let old = meeting(&a, "Point Cygne", &["Bonjour."]);
    summarize(&a, &old, "# Point", &["Livrer mardi"], &[]);
    let next = meeting(&a, "Suite", &["On change."]);
    a.set_replaced_decisions(&next, &[ReplacedDecision { id: decision(&a, &old, "Livrer mardi"), by: "Livrer vendredi".into() }]).unwrap();
    // The second one is confidential for now: nothing of it is told, not even that it replaced something.
    a.set_confidential(&next, true).unwrap();
    sync(&a, &b);
    let there = b.meeting_of(&a, &old);
    let replaced = |d: &Db, id: &str| d.decisions(id).unwrap()[0].replaced_by.clone();
    assert_eq!((replaced(&b, &there), b.try_meeting_of(&a, &next)), (None, None));
    a.set_confidential(&next, false).unwrap();
    // The one that names it is read first, and alone; then the other.
    let named = a.name(&next);
    b.read_only(&a, |want| want.u != named);
    assert_eq!(replaced(&b, &there), None);
    b.read_only(&a, |want| want.u == named);
    assert_eq!(replaced(&b, &there).as_deref(), Some("Livrer vendredi"));
    sync(&a, &b);
    same(&a, &old, &b);
}

#[test]
fn a_check_whose_word_is_of_a_later_version_leaves_the_one_that_is_here() {
    let (a, b) = pair();
    let id = meeting(&a, "Point", &["Bonjour."]);
    summarize(&a, &id, "# Point", &[], &["Camille: Relire"]);
    ignore(a.set_action_check(action(&a, &id, "Relire"), Some((CheckStatus::InProgress, "En cours", None))).unwrap());
    sync(&a, &b);
    run(&a, "UPDATE actions SET check_status='blocked', check_evidence='En attente'", &[]);
    sync(&a, &b);
    let checks = |d: &Db| column(d, "SELECT check_status || ' ' || check_evidence FROM actions");
    assert_eq!((checks(&a), checks(&b)), (vec!["blocked En attente".into()], vec!["in_progress En cours".into()]));
}

#[test]
fn a_recording_or_a_file_imported_on_one_is_known_on_the_other() {
    let (a, b) = pair();
    let id = meeting(&a, "Point Cygne", &["Bonjour."]);
    run(
        &a,
        "INSERT INTO meeting_origins (meeting_id, kind, name, external_id, imported_at) VALUES (?1, 'recording', 'point.m4a', 'abc', ?2)",
        &[&id, &END],
    );
    a.meeting_share_id(&id).unwrap();
    let exported = "2026-12-02T10:00:00.250Z";
    run(
        &a,
        "UPDATE meeting_shares SET imported_from='Camille', imported_at=?2, exported_at=?3 WHERE meeting_id=?1",
        &[&id, &END, &exported],
    );
    sync(&a, &b);
    let there = b.meeting_of(&a, &id);
    assert_eq!(
        column(&b, "SELECT meeting_id || kind || name || external_id FROM meeting_origins"),
        [format!("{there}recordingpoint.m4aabc")]
    );
    let share = b.share_row(&a.name(&id)).unwrap().unwrap();
    assert_eq!((share.meeting_id.as_str(), share.imported_from.as_deref()), (there.as_str(), Some("Camille")));
    // The very same file is not a newer one.
    assert!(!share.older_than(exported) && share.older_than("2026-12-02T10:00:01Z"));
    same(&a, &id, &b);
    // The same recording imported on the other under another name: each meeting stays, one of them has it.
    let twice = meeting(&b, "Le même", &["Bonjour."]);
    run(&b, "DELETE FROM meeting_origins", &[]);
    run(
        &b,
        "INSERT INTO meeting_origins (meeting_id, kind, name, external_id, imported_at) VALUES (?1, 'recording', 'point.m4a', 'abc', ?2)",
        &[&twice, &END],
    );
    sync(&a, &b);
    assert_eq!((count(&a, "meetings"), count(&b, "meetings")), (2, 2));
    assert_eq!(a.all(), b.all());
}

#[test]
fn a_planned_meeting_of_a_copied_database_becomes_the_one_that_took_place() {
    let [a, b] = [(); 2].map(|()| Db::open_in_memory().unwrap());
    let id = meeting(&a, "Point Cygne", &["Bonjour.", "On commence."]);
    line(&a, &id, "Rappeler Camille");
    let there = meeting(&b, "Point Cygne", &[]);
    b.meeting_share_id(&there).unwrap();
    run(&b, "UPDATE meetings SET status='planned', started_at='2026-12-01T09:00:00+01:00', ended_at='2026-12-01T23:00:00+01:00'", &[]);
    run(&b, "UPDATE meeting_shares SET share_id=?1", &[&a.meeting_share_id(&id).unwrap()]);
    b.set_meeting_context(&there, "Préparé avant", None).unwrap();
    let (a, b) = (Device::of(a, 1, false), Device::of(b, 2, true));
    sync(&a, &b);
    assert_eq!(b.meeting_of(&a, &id), there);
    assert_eq!(b.get_meeting(&there).unwrap().unwrap().status, "done");
    assert_eq!(transcript(&b, &there), ["1 Bonjour.", "2 On commence."]);
    same(&a, &id, &b);
    assert_eq!(column(&a, "SELECT text FROM meeting_context"), ["Préparé avant"]);
    // When it took place, not when it was to.
    for (d, id) in [(&a, &id), (&b, &there)] {
        let took_place = json!({ "start": "2026-12-01T08:30:00Z", "end": "2026-12-01T09:30:00Z" });
        assert_eq!(value(d, Kind::Meeting, id, "when"), took_place);
    }
}

#[test]
fn lines_and_items_come_in_their_order() {
    let a = Device::first(1);
    let id = meeting(&a, "Point Cygne", &["Bonjour."]);
    let docs = ["ordre-du-jour.md", "plan.md", "devis.md", "horaires.md", "acces.md", "budget.md"];
    for (minute, name) in docs.iter().enumerate() {
        let doc = a.add_context_file(&id, name, "md", 4, "Texte", false).unwrap();
        run(&a, "UPDATE context_files SET added_at=?2 WHERE id=?1", &[&doc, &format!("2026-12-01T08:{:02}:00+01:00", 10 + minute)]);
    }
    let said: Vec<String> = (0..40).map(|i| format!("Ligne {i:02}")).collect();
    for text in &said {
        line(&a, &id, text);
    }
    let tasks: Vec<String> = (0..12).map(|i| format!("Paul: Tâche {i:02}.")).collect();
    let decided: Vec<String> = (0..12).map(|i| format!("Choix {i:02}.")).collect();
    let refs = |all: &[String]| all.iter().map(String::as_str).map(String::from).collect::<Vec<_>>();
    let markdown = [refs(&decided), refs(&tasks)].concat().join("\n");
    summarize(
        &a,
        &id,
        &markdown,
        &decided.iter().map(String::as_str).collect::<Vec<_>>(),
        &tasks.iter().map(String::as_str).collect::<Vec<_>>(),
    );
    let b = Device::joining(2);
    sync(&a, &b);
    let there = b.meeting_of(&a, &id);
    assert_eq!(lines(&b, &there), said);
    assert_eq!((actions(&b, &there), decisions(&b, &there)), (tasks.clone(), decided));
    assert_eq!(column(&b, "SELECT name FROM context_files ORDER BY id"), docs);
    // Those the summary does not name come in the order they were given.
    let typed: Vec<String> = (0..6).map(|i| format!("Noé: Course {i}.")).collect();
    for task in &typed {
        let (owner, text) = task.split_once(": ").unwrap();
        ignore(a.add_action(&id, Some(owner), text, None).unwrap());
        capture(&a);
        later();
    }
    sync(&a, &b);
    assert_eq!(actions(&b, &there), [tasks, typed].concat());
}

#[test]
fn a_meeting_that_comes_before_its_project_goes_there_once_it_is_here() {
    let (a, b) = pair();
    let p = project(&a, "Cygne", "");
    let id = meeting(&a, "Point", &["Bonjour."]);
    ignore(a.attach_meeting(&id, Some(p)).unwrap());
    b.read_only(&a, |want| want.k == Kind::Meeting);
    let there = b.meeting_of(&a, &id);
    let project_of = || b.get_meeting(&there).unwrap().unwrap().project_id;
    assert_eq!((project_of(), count(&b, "projects")), (None, 0));
    // As soon as it comes: the rest of the group may take a while.
    b.take(&a, |want| want.k == Kind::Project);
    assert_eq!(project_of(), Some(b.same(&a, Kind::Project, p)));
    sync(&a, &b);
    assert_eq!(a.all(), b.all());
}

#[test]
fn a_context_taken_back_before_anyone_read_it_leaves_nothing() {
    let (a, b) = pair();
    let id = meeting(&a, "Point", &["Bonjour."]);
    a.set_meeting_context(&id, "Le contexte", Some("daily")).unwrap();
    capture(&a);
    a.set_meeting_context(&id, "", None).unwrap();
    sync(&a, &b);
    assert_eq!((b.meeting_of(&a, &id).is_empty(), count(&b, "meeting_context")), (false, 0));
    // Of one that had come, what is taken back is.
    a.set_meeting_context(&id, "Le contexte", Some("daily")).unwrap();
    sync(&a, &b);
    let context = |d: &Db| column(d, "SELECT text || ' ' || coalesce(template, '?') FROM meeting_context");
    assert_eq!(context(&b), ["Le contexte daily"]);
    a.set_meeting_context(&id, "", None).unwrap();
    sync(&a, &b);
    assert_eq!(context(&b), [" ?"]);
}

#[test]
fn a_line_changed_elsewhere_keeps_the_very_instant_it_was_typed_at() {
    let (a, b) = pair();
    let id = meeting(&a, "Point", &["Bonjour."]);
    // Devices tell it to the second, and its place to the millisecond.
    for (text, ts, at) in [("Un", "2026-12-01T09:31:00.250+01:00", 60.2504), ("Deux", "2026-12-01T09:31:00.750+01:00", 60.7504)] {
        let row = line(&a, &id, text);
        run(&a, "UPDATE notes SET ts=?2, at_s=?3 WHERE id=?1", &[&row, &ts, &at]);
    }
    let written = || column(&a, "SELECT ts || ' ' || at_s FROM notes ORDER BY id");
    let before = written();
    sync(&a, &b);
    let there = b.meeting_of(&a, &id);
    let second = b.notes(&there).unwrap().iter().find(|n| n.text == "Deux").unwrap().id;
    b.update_note(second, "Deux, puis trois").unwrap();
    sync(&a, &b);
    assert_eq!((lines(&a, &id), written()), (vec!["Un".to_string(), "Deux, puis trois".into()], before));
    assert_eq!(a.all(), b.all());
}

#[test]
fn an_item_a_note_names_is_a_link_once_its_meeting_is_here() {
    let (a, b) = pair();
    let id = full(&a);
    let extract = column(&a, "SELECT max(id) FROM extracts")[0].clone();
    let (act, dec) = (action(&a, &id, "Relire"), decision(&a, &id, "Livrer mardi"));
    let body = format!(
        "[La réunion](steno:meeting/{id}) [l'action](steno:action/{id}/{act}) [la décision](steno:decision/{id}/{dec}) \
         [l'extrait](steno:extract/{extract})"
    );
    let n = note(&a, "Suivi", &body);
    // The note comes first.
    b.read_only(&a, |want| want.k == Kind::Note);
    let there = b.same(&a, Kind::Note, n);
    assert_eq!(text_of(&b, there).1.matches("/~").count(), 4);
    sync(&a, &b);
    let m = b.meeting_of(&a, &id);
    let (act, dec) = (action(&b, &m, "Relire"), decision(&b, &m, "Livrer mardi"));
    let extract = column(&b, "SELECT max(id) FROM extracts")[0].clone();
    assert_eq!(
        text_of(&b, there).1,
        format!(
            "[La réunion](steno:meeting/{m}) [l'action](steno:action/{m}/{act}) [la décision](steno:decision/{m}/{dec}) \
             [l'extrait](steno:extract/{extract})"
        )
    );
    assert_eq!(a.all(), b.all());
}

#[test]
fn an_item_a_note_names_is_a_link_once_it_comes_in_a_meeting_that_was_here() {
    let (a, b) = pair();
    let id = meeting(&a, "Point", &["Bonjour."]);
    sync(&a, &b);
    summarize(&a, &id, "# Point", &["Livrer"], &["Camille: Relire"]);
    let extract = a.create_extract(&id, &[sentence(&a, &id, 1)], None).unwrap();
    let (act, dec) = (action(&a, &id, "Relire"), decision(&a, &id, "Livrer"));
    let links = [format!("action/{id}/{act}"), format!("decision/{id}/{dec}"), format!("extract/{extract}")];
    let notes = links.map(|link| note(&a, "Suivi", &format!("[Ceci](steno:{link})")));
    b.read_only(&a, |want| want.k == Kind::Note);
    let there = notes.map(|n| b.same(&a, Kind::Note, n));
    let m = b.meeting_of(&a, &id);
    assert!(there.iter().all(|n| text_of(&b, *n).1.contains("/~")));
    b.read_only(&a, |want| want.k == Kind::Meeting);
    let (act, dec, extract) = (action(&b, &m, "Relire"), decision(&b, &m, "Livrer"), column(&b, "SELECT id FROM extracts")[0].clone());
    let links = [format!("action/{m}/{act}"), format!("decision/{m}/{dec}"), format!("extract/{extract}")];
    assert_eq!(there.map(|n| text_of(&b, n).1), links.map(|link| format!("[Ceci](steno:{link})")));
}

#[test]
fn a_line_names_the_same_things_everywhere() {
    let (a, b) = pair();
    note(&b, "Déjà là", "");
    let n = note(&a, "Plan", "Une ligne");
    let id = meeting(&a, "Point Cygne", &["Bonjour."]);
    line(&a, &id, &format!("Voir [le plan](steno:note/{n})"));
    // The meeting comes first.
    b.read_only(&a, |want| want.k == Kind::Meeting);
    let there = b.meeting_of(&a, &id);
    assert!(lines(&b, &there)[0].contains("steno:note/~"));
    run(&a, "UPDATE sync_state SET seq = seq + 1", &[]);
    sync(&a, &b);
    let plan = b.same(&a, Kind::Note, n);
    assert_eq!(lines(&b, &there), [format!("Voir [le plan](steno:note/{plan})")]);
    assert_eq!(a.all(), b.all());
}

#[test]
fn a_text_may_name_the_very_thing_it_is_in() {
    let (a, b) = pair();
    let n = note(&a, "Plan", "");
    write(&a, n, &format!("Voir [cette note](steno:note/{n})"));
    let id = meeting(&a, "Point Cygne", &["Bonjour."]);
    line(&a, &id, &format!("Voir [cette réunion](steno:meeting/{id})"));
    // Its id is taken there.
    meeting(&b, "Point Cygne", &["Autre chose."]);
    sync(&a, &b);
    let (there, m) = (b.same(&a, Kind::Note, n), b.meeting_of(&a, &id));
    assert_eq!(text_of(&b, there).1, format!("Voir [cette note](steno:note/{there})"));
    assert_eq!(lines(&b, &m), [format!("Voir [cette réunion](steno:meeting/{m})")]);
    assert_ne!(m, id);
    assert_eq!(a.all(), b.all());
}

#[test]
fn a_part_keeps_its_name_on_every_device() {
    let (a, b) = pair();
    let id = full(&a);
    sync(&a, &b);
    let there = b.meeting_of(&a, &id);
    let named = |d: &Device, part: Part, row: i64| {
        let owner = d.name(&d.with(|c| c.query_row("SELECT id FROM meetings LIMIT 1", [], |r| r.get::<_, String>(0))).unwrap());
        d.with(|c| ids::part_uid(c, part, row, &owner, &[])).unwrap()
    };
    // A summary written again keeps the action it still has, done or not, and the group's name for it.
    let (before, here) = (action(&b, &there, "Relire"), named(&a, Part::Action, action(&a, &id, "Relire")));
    summarize(&b, &there, "# Encore", &["Livrer mardi"], &["Paul: Relire", "Zoé: Prévenir"]);
    assert_eq!(action(&b, &there, "Relire"), before);
    sync(&a, &b);
    assert_eq!(named(&a, Part::Action, action(&a, &id, "Relire")), here);
    assert_eq!(named(&b, Part::Action, before), here);
    same(&a, &id, &b);
    assert!(!a.with(|c| meetings::is_busy(c, &id)).unwrap());
}
