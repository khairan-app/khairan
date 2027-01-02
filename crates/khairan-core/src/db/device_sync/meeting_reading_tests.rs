//! What a device tells of its meetings, and what it never does. Made-up data only.

use super::capture::Captured;
use super::meeting_apply_tests::full;
use super::meeting_testing::*;
use super::objects::{self, Known};
use super::testing::*;
use crate::db::{Db, NewSegment};
use crate::device_sync::stamp::{DeviceId, Stamp};
use crate::device_sync::state::Kind;
use crate::device_sync::wire::Want;
use crate::model::{CheckStatus, JobKind, ReportRef};
use crate::planning::Participant;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::time::Duration;

fn known(db: &Db, id: &str) -> Option<Known> {
    db.with(|c| Ok(objects::by_local(c, Kind::Meeting, id).unwrap())).unwrap().filter(|k| !k.state.is_blank())
}

fn told(db: &Db, id: &str, path: &str) -> Value {
    value(db, Kind::Meeting, id, path)
}

/// The paths where the meeting `id` has something to tell, `~` for the name of a part.
fn shape(db: &Db, id: &str) -> BTreeSet<String> {
    let named = |path: &str| path.split('/').map(|s| if s.len() == 36 { "~" } else { s }).collect::<Vec<_>>().join("/");
    paths(db, id, "").iter().map(|p| named(p)).collect()
}

/// The path that starts with `prefix`, of the only part there.
fn only(db: &Db, id: &str, prefix: &str) -> String {
    let all: Vec<String> = paths(db, id, prefix).into_iter().filter(|p| p.matches('/').count() == 1).collect();
    let [path] = &all[..] else { panic!("{all:?}") };
    path.clone()
}

/// How many things `write` gives to tell again.
fn news(db: &Db, write: impl FnOnce(&Db)) -> i64 {
    capture(db);
    let before = &texts(db, "SELECT seq FROM sync_state")[0];
    write(db);
    capture(db);
    texts(db, &format!("SELECT count(*) FROM sync_objects WHERE seq > {before}"))[0].parse().unwrap()
}

/// Everything the device keeps for the others, as text.
fn kept(db: &Db) -> String {
    [column(db, "SELECT state FROM sync_objects"), column(db, "SELECT uid FROM sync_items")].concat().join("\n")
}

/// What names the sentence number `seq` of the meeting `id`.
fn of(db: &Db, id: &str, seq: i64) -> String {
    let sentence = sentences_of(db).into_iter().find(|(meeting, r)| meeting == id && r.sentence.seq == seq);
    sentence.unwrap().1.of.to_string()
}

#[test]
fn a_finished_meeting_is_told_whole() {
    let db = synced(1);
    let p = db.insert_project("Cygne").unwrap();
    let id = meeting(&db, "Point Cygne", &["Bonjour Camille.", "Hublot est prêt."]);
    ignore(db.attach_meeting(&id, Some(p)).unwrap());
    db.set_participants(&id, &[Participant { name: "Camille".into(), email: Some("camille@exemple.fr".into()), source: "manual".into() }])
        .unwrap();
    db.set_meeting_context(&id, "Le contexte", Some("daily")).unwrap();
    db.add_context_file(&id, "plan.md", "md", 4, "Plan", false).unwrap();
    db.set_meeting_tags(&id, &["Suivi".into()]).unwrap();
    db.rename_speaker(&id, "Eux-1", "Camille").unwrap();
    correct(&db, &id, 2, "Hublot est livré.");
    line(&db, &id, "Rappeler Camille");
    summarize(&db, &id, "# Point", &["Livrer mardi"], &["Camille: Envoyer le devis", "Paul: Relire"]);
    db.create_extract(&id, &[sentence(&db, &id, 1)], Some("Accueil")).unwrap();
    db.set_action_status(action(&db, &id, "Envoyer le devis"), "done").unwrap();
    db.remove_action(action(&db, &id, "Relire")).unwrap();
    capture(&db);

    let expected = "actions/~ actions/~/from actions/~/status app chapters context decisions/~ decisions/~/from docs/~ extracts/~ \
                    lines/~ people project removed/~ speakers/Eux-1 summary tags/suivi template title transcript when";
    let correction = format!("fixes/{}", of(&db, &id, 2));
    assert_eq!(shape(&db, &id), expected.split_whitespace().chain([&*correction]).map(String::from).collect());
    assert_eq!(told(&db, &id, "when"), json!({"start": "2026-12-01T08:30:00Z", "end": "2026-12-01T09:30:00Z"}));
    assert_eq!(told(&db, &id, "title"), json!({"text": "Point Cygne", "source": "user"}));
    assert_eq!(told(&db, &id, "app"), json!("teams"));
    assert_eq!(told(&db, &id, "project"), json!(texts(&db, "SELECT share_id FROM project_shares")[0]));
    assert_eq!(told(&db, &id, "people"), json!([{"name": "Camille", "email": "camille@exemple.fr", "source": "manual"}]));
    assert_eq!((told(&db, &id, "context"), told(&db, &id, "template")), (json!("Le contexte"), json!("daily")));
    assert_eq!((told(&db, &id, "tags/suivi"), told(&db, &id, "speakers/Eux-1")), (json!("Suivi"), json!("Camille")));
    let doc = told(&db, &id, &only(&db, &id, "docs/"));
    assert_eq!((&doc["name"], &doc["text"]), (&json!("plan.md"), &json!("Plan")));
    let said = |seq: i64, ts: &str, start: i64, text: &str| json!({"seq": seq, "ts": ts, "start": start, "end": start + 4_500, "channel": "them", "speaker": "Eux-1", "text": text});
    // The text it was transcribed with; the user's is aside.
    assert_eq!(
        told(&db, &id, "transcript"),
        json!([said(1, "2026-12-01T08:30:00Z", 0, "Bonjour Camille."), said(2, "2026-12-01T08:30:10Z", 10_000, "Hublot est prêt.")])
    );
    assert_eq!(told(&db, &id, &correction), json!({"text": "Hublot est livré."}));
    assert_eq!(
        told(&db, &id, &only(&db, &id, "lines/")),
        json!({"ts": "2026-12-01T08:31:00Z", "at": 60_250, "kind": "text", "source": "user", "text": "Rappeler Camille"})
    );
    let summary = told(&db, &id, "summary");
    assert_eq!((&summary["markdown"], &summary["provider"]), (&json!("# Point"), &json!("claude")));
    assert!(summary["generated"].as_str().unwrap().ends_with('Z') && summary.get("correlated").is_none());
    assert_eq!(told(&db, &id, "chapters"), json!([{"seq": 1, "of": of(&db, &id, 1), "title": "Ouverture"}]));
    let the_first = json!([{"seq": 1, "of": of(&db, &id, 1)}]);
    let it = only(&db, &id, "removed/").replace("removed/", "actions/");
    assert_eq!(told(&db, &id, &format!("{it}/from")), the_first);
    assert_eq!(told(&db, &id, &it), Value::Null);
    let removed = told(&db, &id, &only(&db, &id, "removed/"));
    assert_eq!((&removed["text"], &removed["owner"]), (&json!("Relire"), &json!("Paul")));
    assert!(removed["removed"].is_string());
    let listed = only(&db, &id, "actions/");
    assert_eq!(told(&db, &id, &listed), json!({"text": "Envoyer le devis", "owner": "Camille", "source": "summary"}));
    assert_eq!(
        (told(&db, &id, &format!("{listed}/status")), told(&db, &id, &format!("{listed}/from"))),
        (json!("done"), the_first.clone())
    );
    let decided = only(&db, &id, "decisions/");
    assert_eq!(told(&db, &id, &decided)["text"], json!("Livrer mardi"));
    assert_eq!(told(&db, &id, &format!("{decided}/replaced")), Value::Null);
    let extract = told(&db, &id, &only(&db, &id, "extracts/"));
    assert_eq!((&extract["title"], &extract["from"]), (&json!("Accueil"), &the_first));
}

#[test]
fn every_value_told_is_one_another_device_accepts() {
    let db = synced(1);
    let id = meeting(&db, "  Point \n Cygne ", &["Bonjour.", ""]);
    // What other versions, or an import, may have left.
    run(&db, "UPDATE segments SET t0=-3, t1=NULL, speaker='', channel='' WHERE meeting_id=?1 AND seq=1", &[&id]);
    run(&db, "UPDATE segments SET t0=1e300, text=?2 WHERE meeting_id=?1 AND seq=2", &[&id, &"é".repeat(30_000)]);
    run(&db, "INSERT INTO speakers (meeting_id, label, display_name) VALUES (?1, 'Eux\n1', 'x'), (?1, 'Eux-1', ' ')", &[&id]);
    run(&db, "INSERT INTO notes (meeting_id, ts, text, source, kind, at_s) VALUES (?1, 'hier', 'Sans heure', NULL, 'text', -1)", &[&id]);
    db.set_participants(&id, &[Participant { name: " ".into(), email: Some("".into()), source: "manual".into() }]).unwrap();
    db.save_report(&id, "# Point", Some("claude\n"), Some(""), true).unwrap();
    for (url, title) in [("javascript:alert(1)", "a"), ("https://exemple.fr/a b", "b")] {
        run(&db, "INSERT INTO report_refs (meeting_id, kind, ref, title, url) VALUES (?1, 'pr', '#1', ?2, ?3)", &[&id, &title, &url]);
    }
    run(&db, "INSERT INTO actions (meeting_id, text, due, status) VALUES (?1, NULL, ' ', 'later')", &[&id]);
    capture(&db);
    let page = db.sync_changes(device(2), None, 100).unwrap();
    let told_of = page.objects.iter().find(|h| h.k == Kind::Meeting).unwrap();
    let want = Want { k: Kind::Meeting, u: told_of.u.clone(), all: true, p: told_of.f.keys().cloned().collect() };
    assert!(want.p.len() > 6, "{want:?}");
    let sent = db.sync_values(std::slice::from_ref(&want), usize::MAX).unwrap();
    assert_eq!(sent[0].f.len(), want.p.len());
    assert_eq!(crate::inbound::device_sync::objects(&sent), sent);
    assert_eq!(told(&db, &id, "title")["text"], "Point Cygne");
}

#[test]
fn a_meeting_is_told_once_nothing_of_it_is_being_done() {
    let quota = json!({"quota": {"agent": "claude"}});
    let none = json!({});
    let cases = [
        ("planned", None, false),
        ("live", None, false),
        ("ended", Some((JobKind::Report, "pending", &none)), false),
        ("processing", Some((JobKind::Report, "running", &none)), false),
        ("processing", Some((JobKind::Diarize, "pending", &none)), false),
        // Its summary waits for the agent's quota, for days maybe.
        ("processing", Some((JobKind::Report, "pending", &quota)), true),
        ("processing", Some((JobKind::Report, "running", &quota)), false),
        // An older version left it so when no summary was asked for (D-003).
        ("ended", None, true),
        ("ended", Some((JobKind::Report, "cancelled", &none)), true),
        ("done", None, true),
        ("done", Some((JobKind::Correlate, "running", &none)), true),
        ("error", Some((JobKind::Report, "failed", &none)), true),
    ];
    for (status, job, is_told) in cases {
        let db = synced(1);
        let id = meeting(&db, "Point Cygne", &["Bonjour."]);
        db.set_meeting_status(&id, status).unwrap();
        if let Some((kind, state, payload)) = job {
            let job = db.enqueue_job(kind, Some(&id), payload).unwrap();
            run(&db, "UPDATE jobs SET status=?2 WHERE id=?1", &[&job, &state]);
        }
        // Not read again and again meanwhile: nothing is left to do.
        assert!(!db.capture_changes(Duration::from_secs(60)).unwrap().unwrap().left);
        assert_eq!(known(&db, &id).is_some(), is_told, "{status} {job:?}");
        let waits = !is_told && status != "planned";
        assert_eq!(dirty(&db), if waits { vec![format!("meeting {id}")] } else { vec![] }, "{status} {job:?}");
        if waits {
            db.set_meeting_status(&id, "done").unwrap();
            capture(&db);
            assert!(known(&db, &id).is_some(), "{status} {job:?}");
        }
    }
}

#[test]
fn a_blank_meeting_is_told_once_there_is_something_in_it() {
    let db = synced(1);
    let id = meeting(&db, "Point", &[]);
    run(&db, "UPDATE meetings SET title_source='calendar'", &[]);
    line(&db, &id, " ");
    capture(&db);
    assert!(known(&db, &id).is_none(), "neither a title found in the calendar nor a line not typed yet");
    line(&db, &id, "Rappeler Camille");
    capture(&db);
    assert_eq!(paths(&db, &id, "lines/").len(), 1);
    // A moment marked says something without a word.
    let marked = line(&db, &id, "");
    run(&db, "UPDATE notes SET kind='mark' WHERE id=?1", &[&marked]);
    capture(&db);
    assert_eq!(paths(&db, &id, "lines/").len(), 2);
    // The title the user typed is something.
    let named = meeting(&db, "Appel du port", &[]);
    capture(&db);
    assert!(known(&db, &named).is_some());
    // Of one that was told, everything is, even once it is empty.
    assert_eq!(news(&db, |db| run(db, "DELETE FROM notes", &[])), 1);
}

#[test]
fn a_private_sentence_or_line_leaves_no_trace() {
    let db = synced(1);
    let id = meeting(&db, "Point", &["Bonjour.", "Un aparté.", "Un écho.", "Au revoir."]);
    db.create_extract(&id, &[sentence(&db, &id, 2)], Some("Sur les primes")).unwrap();
    hide(&db, &id, 2);
    db.mark_echo(sentence(&db, &id, 3)).unwrap();
    // Corrected before: what the user wrote in it is as private.
    run(&db, "UPDATE segments SET text='Le salaire', original_text='Un aparté.' WHERE seq=2", &[]);
    let private = line(&db, &id, "Une ligne privée");
    run(&db, "UPDATE notes SET private=1 WHERE id=?1", &[&private]);
    let secret = note(&db, "Paie", "Rien");
    lock(&db, secret, true);
    line(&db, &id, &format!("Voir [Paie](steno:note/{secret})"));
    // What comes from a private sentence says nothing of it.
    summarize(&db, &id, "# Point", &["Livrer"], &["Camille: Relire"]);
    let aside: i64 = texts(&db, "SELECT id FROM segments WHERE seq=2")[0].parse().unwrap();
    run(&db, "UPDATE decision_sources SET segment_id=?1", &[&aside]);
    run(&db, "UPDATE chapters SET segment_id=?1", &[&aside]);
    capture(&db);
    let said: Vec<Value> = told(&db, &id, "transcript").as_array().unwrap().iter().map(|s| s["text"].clone()).collect();
    assert_eq!(said, ["Bonjour.", "Au revoir."]);
    let of_the_aside = ["lines/", "fixes/", "chapters", "extracts/"].map(|prefix| paths(&db, &id, prefix));
    assert_eq!(of_the_aside.concat(), Vec::<String>::new());
    assert_eq!(told(&db, &id, &format!("{}/from", only(&db, &id, "decisions/"))), Value::Null);
    let kept = kept(&db);
    for text in ["Un aparté.", "Un écho.", "Le salaire", "Une ligne privée", "Paie", "Sur les primes"] {
        assert!(!kept.contains(text), "{text}");
    }
    assert_eq!([1, 2, 3, 4].map(|seq| kept.contains(&of(&db, &id, seq))), [true, false, false, true]);
    // Written again with it hidden: nothing new to say, not even that there is one.
    assert_eq!(news(&db, |db| run(db, "UPDATE segments SET text='Le montant' WHERE seq=2", &[])), 0);
}

#[test]
fn a_sentence_told_then_hidden_or_deleted_is_told_as_such() {
    let db = synced(1);
    let id = meeting(&db, "Point", &["Bonjour.", "Le salaire.", "Un écho.", "Au revoir.", "Merci."]);
    correct(&db, &id, 2, "La paie.");
    correct(&db, &id, 5, "Merci à tous.");
    capture(&db);
    let [salary, echo, bye, thanks] = [2, 3, 4, 5].map(|seq| format!("fixes/{}", of(&db, &id, seq)));
    let corrected: BTreeSet<String> = paths(&db, &id, "fixes/").into_iter().collect();
    assert_eq!(corrected, [salary.clone(), thanks.clone()].into());
    assert_eq!(
        news(&db, |db| {
            hide(db, &id, 2);
            db.mark_echo(sentence(db, &id, 3)).unwrap();
            db.delete_segment(sentence(db, &id, 4)).unwrap();
        }),
        1
    );
    let numbers: Vec<Value> = told(&db, &id, "transcript").as_array().unwrap().iter().map(|s| s["seq"].clone()).collect();
    assert_eq!(numbers, [1, 5]);
    let [gone, cut] = ["gone", "cut"].map(|what| json!({what: true}));
    assert_eq!([&salary, &echo, &bye].map(|path| told(&db, &id, path)), [gone.clone(), gone, cut]);
    assert_eq!(told(&db, &id, &thanks), json!({"text": "Merci à tous."}));
    // Said once: the sentence deleted since, nothing more is known of it here.
    assert_eq!(news(&db, |db| run(db, "UPDATE segments SET text='x' WHERE seq=2", &[])), 0);
    assert_eq!(news(&db, |db| run(db, "DELETE FROM segments WHERE seq=2", &[])), 0);
    // The transcript was written again: each sentence says what it is now.
    assert_eq!(news(&db, |db| run(db, "UPDATE segments SET text='Reprise.', original_text=NULL WHERE seq=5", &[])), 1);
    assert_eq!(told(&db, &id, &thanks), Value::Null);
}

#[test]
fn a_meeting_listened_to_again_keeps_what_it_said_until_it_is_over() {
    let db = synced(1);
    let id = meeting(&db, "Point", &["Bonjour."]);
    capture(&db);
    let before = known(&db, &id).unwrap();
    db.reopen_meeting(&id).unwrap();
    for i in 0..5 {
        say(&db, &id, &format!("Phrase {i}"));
        assert_eq!(db.capture_changes(Duration::ZERO).unwrap(), Some(Captured::default()));
    }
    assert_eq!(known(&db, &id).unwrap().state, before.state);
    assert_eq!(dirty(&db), [format!("meeting {id}")]);
    db.end_meeting(&id, "2026-12-01T10:45:00+01:00").unwrap();
    assert_eq!(news(&db, |_| ()), 0);
    assert_eq!(told(&db, &id, "transcript").as_array().unwrap().len(), 6);
    assert_eq!(told(&db, &id, "when")["end"], "2026-12-01T09:45:00Z");
}

#[test]
fn what_came_from_a_withdrawn_note_is_not_told() {
    let db = synced(1);
    let id = meeting(&db, "Point", &["Bonjour."]);
    summarize(&db, &id, "# Point", &[], &["Camille: Relire"]);
    let markdown = format!("# Point\n\nLe point.\n\n## {}\n\nVu dans une note.\n", crate::correlate::SECTION);
    let quoted = ReportRef {
        id: 0,
        kind: "note".into(),
        reference: "1".into(),
        title: Some("Paie".into()),
        url: Some("https://exemple.fr/1".into()),
        verified: true,
        note: None,
    };
    let scope = crate::core::RunScope { notes_rev: Some(0), ..Default::default() };
    db.save_correlation(&id, &scope, &markdown, ("claude", None), &[quoted]).unwrap();
    run(&db, "UPDATE actions SET check_status='done', check_evidence='Vu', checked_at='2026-12-02T10:00:00+01:00', check_notes_rev=0", &[]);
    capture(&db);
    let action = only(&db, &id, "actions/");
    let summary = told(&db, &id, "summary");
    assert!(summary["markdown"].as_str().unwrap().contains("Vu dans une note") && summary["refs"].as_array().unwrap().len() == 1);
    assert_eq!(told(&db, &id, &format!("{action}/check"))["evidence"], "Vu");
    // The note is withdrawn: what the agent read of it goes everywhere.
    let read = note(&db, "Paie", "Un montant");
    capture(&db);
    assert_eq!(news(&db, |db| lock(db, read, true)), 2);
    let summary = told(&db, &id, "summary");
    assert_eq!(
        (summary["markdown"].as_str().unwrap().trim(), summary.get("refs"), summary.get("correlated")),
        ("# Point\n\nLe point.", None, None)
    );
    assert_eq!(told(&db, &id, &format!("{action}/check")), Value::Null);
}

#[test]
fn a_decision_replaced_in_a_confidential_meeting_still_stands_elsewhere() {
    let db = synced(1);
    let first = meeting(&db, "Point", &["Bonjour."]);
    summarize(&db, &first, "# Point", &["Livrer mardi"], &[]);
    let later = meeting(&db, "Suite", &["Bonjour."]);
    let old = decision(&db, &first, "Livrer mardi");
    db.set_replaced_decisions(&later, &[crate::model::ReplacedDecision { id: old, by: "Livrer jeudi".into() }]).unwrap();
    capture(&db);
    let path = format!("{}/replaced", only(&db, &first, "decisions/"));
    let replaced = told(&db, &first, &path);
    assert_eq!((&replaced["by"], &replaced["in"]), (&json!("Livrer jeudi"), &json!(known(&db, &later).unwrap().uid)));
    assert!(replaced["at"].is_string());
    assert_eq!(news(&db, |db| db.set_confidential(&later, true).unwrap()), 2);
    assert_eq!(told(&db, &first, &path), Value::Null);
}

#[test]
fn a_lock_tells_itself_and_what_it_deletes_only() {
    let db = synced(1);
    let id = meeting(&db, "Point", &["Bonjour.", "Hublot."]);
    summarize(&db, &id, "# Point", &["Livrer"], &[]);
    db.create_extract(&id, &[sentence(&db, &id, 1)], Some("Accueil")).unwrap();
    capture(&db);
    let before = known(&db, &id).unwrap();
    assert_eq!(news(&db, |db| db.set_confidential(&id, true).unwrap()), 1);
    let locked = known(&db, &id).unwrap();
    let changed: Vec<&str> = locked
        .state
        .f
        .iter()
        .filter(|(p, f)| before.state.f.get(*p).is_none_or(|b| b.s != f.s))
        .map(|(p, _)| &p[..8.min(p.len())])
        .collect();
    assert_eq!(changed, ["chapters", "extracts", "secret"]);
    // Typed under it: the user of this device alone makes it public.
    let told_before = locked.state.m.clone();
    say(&db, &id, "Le salaire.");
    hide(&db, &id, 2);
    assert_eq!(news(&db, |db| correct(db, &id, 1, "Bonsoir.")), 0);
    let typed = known(&db, &id).unwrap();
    assert!(typed.state.has_private());
    assert_eq!(typed.state.m, told_before, "a sentence said under the lock is not told");
    assert!(!kept(&db).contains(&of(&db, &id, 3)));
    assert_eq!(news(&db, |db| db.set_confidential(&id, false).unwrap()), 1);
    let open = known(&db, &id).unwrap();
    assert!(!open.state.has_private() && open.state.m != told_before);
    // A meeting confidential from the start is not mentioned.
    let secret = meeting(&db, "Paie", &["Un montant."]);
    db.set_confidential(&secret, true).unwrap();
    capture(&db);
    assert!(known(&db, &secret).is_none());
}

#[test]
fn a_transcript_deleted_by_the_retention_is_no_change() {
    let db = synced(1);
    let id = meeting(&db, "Point", &["Bonjour.", "Hublot."]);
    correct(&db, &id, 1, "Bonsoir.");
    summarize(&db, &id, "# Point", &["Livrer"], &["Camille: Relire"]);
    db.create_extract(&id, &[sentence(&db, &id, 1)], Some("Accueil")).unwrap();
    line(&db, &id, "Une ligne");
    capture(&db);
    let (before, second) = (known(&db, &id).unwrap(), of(&db, &id, 2));
    assert!(kept(&db).contains(&second));
    assert_eq!(news(&db, |db| ignore(db.purge_transcripts_before("2027-01-01T00:00:00+01:00").unwrap())), 0);
    let after = known(&db, &id).unwrap();
    assert!(after.state.m.is_empty() && !kept(&db).contains(&second));
    let apart: Vec<&str> = after.state.f.iter().filter(|(_, f)| f.x).map(|(p, _)| p.split('/').next().unwrap()).collect();
    assert_eq!(apart, ["actions", "chapters", "decisions", "extracts", "fixes", "transcript"]);
    for (path, f) in &before.state.f {
        assert_eq!((f.s, &f.h), (after.state.f[path].s, &after.state.f[path].h), "{path}");
    }
    // What the user does next is told as ever.
    assert_eq!(news(&db, |db| db.set_action_status(action(db, &id, "Relire"), "done").unwrap()), 1);
}

#[test]
fn what_was_there_before_the_sync_keeps_the_instant_it_was_given() {
    let db = Db::open_in_memory().unwrap();
    let id = meeting(&db, "Point", &["Bonjour."]);
    line(&db, &id, "Une ligne");
    summarize(&db, &id, "# Point", &["Livrer"], &["Camille: Relire", "Camille: Envoyer"]);
    let guessed = meeting(&db, "Appel", &["Oui."]);
    summarize(&db, &guessed, "# Appel", &["Rappeler"], &["Camille: Relire", "Camille: Envoyer"]);
    ignore(db.edit_report(&guessed, "# Appel, relu").unwrap());
    ignore(db.update_decision(decision(&db, &guessed, "Rappeler"), "Rappeler jeudi").unwrap());
    ignore(db.update_action(action(&db, &guessed, "Relire"), None, Some(Some("Noé")), None).unwrap());
    ignore(db.update_action(action(&db, &guessed, "Envoyer"), None, None, Some(Some("vendredi"))).unwrap());
    ignore(db.add_action(&guessed, None, "Réserver", None).unwrap());
    run(&db, "UPDATE reports SET generated_at='2026-12-01T10:32:00+01:00'", &[]);
    run(&db, "UPDATE decisions SET created_at='2026-12-01T10:32:00+01:00'", &[]);
    db.set_action_status(action(&db, &id, "Relire"), "done").unwrap();
    ignore(db.update_action(action(&db, &id, "Envoyer"), Some("Envoyer le devis"), None, None).unwrap());
    let guest = |source: &str| [Participant { name: "Camille".into(), email: None, source: source.into() }];
    db.set_participants(&id, &guest("manual")).unwrap();
    db.set_meeting_context(&id, "Le contexte", None).unwrap();
    run(&db, "UPDATE meeting_context SET updated_at='2026-12-01T07:05:00Z'", &[]);
    db.set_participants(&guessed, &guest("calendar")).unwrap();
    run(&db, "UPDATE meetings SET title_source='calendar' WHERE id=?1", &[&guessed]);
    turn_on(&db, 1);
    capture(&db);
    let at = |at: &str, rank| Stamp::before(khairan_protocol::parse_rfc3339(at).unwrap().timestamp().as_millisecond(), rank);
    let state = known(&db, &id).unwrap().state;
    let s = |path: &str| state.f[path].s;
    let written = |rank| at("2026-12-01T10:32:00+01:00", rank);
    let of_the_text = |path: &str, s: Stamp| s.of_text(&state.f[path].h);
    assert_eq!((s("transcript"), s("when"), s("title")), (of_the_text("transcript", at(END, 0)), at(END, 0), at(END, 2)));
    assert_eq!((s("people"), s("context")), (at(END, 1), of_the_text("context", at("2026-12-01T07:05:00Z", 0))));
    let typed = only(&db, &id, "lines/");
    assert_eq!(s(&typed), of_the_text(&typed, at("2026-12-01T09:31:00+01:00", 0)));
    assert_eq!((s("summary"), s("chapters")), (written(0), written(0)));
    // Whatever the user corrected, there or elsewhere, counts more than what only the agent wrote.
    assert_eq!(s(&only(&db, &id, "decisions/")), written(0).typed_by_nobody());
    let of_actions = |part: &str| {
        let mut all: Vec<Stamp> =
            paths(&db, &id, "actions/").iter().filter(|p| p[8..].find('/').map_or("", |at| &p[8 + at..]) == part).map(|p| s(p)).collect();
        all.sort();
        all
    };
    assert_eq!(of_actions(""), [written(0).typed_by_nobody(), written(1)]);
    assert_eq!((of_actions("/status"), of_actions("/from")), (vec![written(0)], vec![written(0), written(0)]));
    // So does what they wrote themselves: a summary, a decision, the text, the owner or the date of an action.
    let mut theirs = ["summary", "actions/", "decisions/"].map(|prefix| paths(&db, &guessed, prefix)).concat();
    theirs.retain(|path| path.matches('/').count() < 2);
    let guessed = known(&db, &guessed).unwrap().state;
    assert_eq!((guessed.f["title"].s, guessed.f["people"].s), (at(END, 1), at(END, 0)));
    assert_eq!(theirs.iter().map(|path| guessed.f[path].s).collect::<Vec<_>>(), [written(1); 5]);
    assert!(state.f.values().all(|f| f.s.device == DeviceId::BEFORE));
}

#[test]
fn a_line_has_its_own_name_whatever_its_id_was_before() {
    let db = synced(1);
    let id = meeting(&db, "Point", &[]);
    let first = line(&db, &id, "Une ligne");
    capture(&db);
    let old = only(&db, &id, "lines/");
    db.delete_note(first).unwrap();
    assert_eq!(line_at(&db, &id, "Plus tard", "2026-12-01T08:35:00Z"), first, "SQLite gives the id again");
    capture(&db);
    assert_ne!(only(&db, &id, "lines/"), old);
    db.delete_note(first).unwrap();
    assert_eq!(line(&db, &id, "Une autre"), first);
    let twin = line(&db, &id, "À la même seconde");
    capture(&db);
    let now = paths(&db, &id, "lines/");
    assert_eq!(now.len(), 2);
    // The same second, the same meeting: the first name again, as another device would give it.
    assert!(now.contains(&old) && twin != first);
    db.update_note(first, "Une autre ligne").unwrap();
    capture(&db);
    assert_eq!(paths(&db, &id, "lines/"), now);
}

#[test]
fn two_copies_of_a_database_tell_the_same_meetings_the_same() {
    let dir = std::env::temp_dir().join(format!("khairan-sync-meetings-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir(&dir).unwrap();
    let a = Db::open(&dir.join("a.db")).unwrap();
    let id = meeting(&a, "Point", &["Bonjour.", "Bonjour.", "Hublot."]);
    correct(&a, &id, 3, "Hublot est prêt.");
    line(&a, &id, "Une ligne");
    line(&a, &id, "Une ligne");
    summarize(&a, &id, "# Point", &["Livrer", "Livrer"], &["Camille: Relire", "Camille: Relire"]);
    a.add_context_file(&id, "plan.md", "md", 4, "Plan", false).unwrap();
    a.create_extract(&id, &[sentence(&a, &id, 1)], None).unwrap();
    let corrected = meeting(&a, "Suite", &["Bonjour."]);
    summarize(&a, &corrected, "# Suite", &["Livrer"], &["Camille: Relire", "Camille: Envoyer"]);
    a.backup_to(&dir.join("b.db")).unwrap();
    let b = Db::open(&dir.join("b.db")).unwrap();
    // Corrected on one of them only, before they are linked.
    ignore(b.update_action(action(&b, &corrected, "Relire"), Some("Tout relire"), None, None).unwrap());
    ignore(b.update_action(action(&b, &corrected, "Envoyer"), None, Some(Some("Noé")), None).unwrap());
    ignore(b.update_decision(decision(&b, &corrected, "Livrer"), "Livrer mardi").unwrap());
    turn_on(&a, 1);
    turn_on(&b, 2);
    capture(&a);
    capture(&b);
    let (mine, theirs) = (known(&a, &id).unwrap(), known(&b, &id).unwrap());
    assert_eq!((&mine.uid, &mine.state), (&theirs.uid, &theirs.state));
    assert_eq!(paths(&a, &id, "lines/").len(), 2);
    assert_eq!(paths(&a, &id, "actions/").len(), 4);
    for (prefix, n) in [("actions/", 4), ("decisions/", 2)] {
        let [mine, theirs] = [&a, &b].map(|d| paths(d, &corrected, prefix));
        assert_eq!((mine.len(), &mine), (n, &theirs));
    }
    drop((a, b));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_passage_that_points_at_no_sentence_any_more_is_told_with_those_it_shows() {
    let db = synced(1);
    let id = meeting(&db, "Point", &["Bonjour.", "Hublot est prêt.", "Au revoir."]);
    db.create_extract(&id, &[sentence(&db, &id, 2)], None).unwrap();
    // The sentences were cut a little otherwise since.
    run(&db, "DELETE FROM extract_segments", &[]);
    run(&db, "UPDATE extracts SET t0 = t0 + 0.5, t1 = t1 - 0.5", &[]);
    capture(&db);
    assert_eq!(told(&db, &id, &only(&db, &id, "extracts/"))["from"], json!([{"seq": 2, "of": of(&db, &id, 2)}]));
}

#[test]
fn every_write_of_a_meeting_marks_it_once() {
    let db = synced(1);
    let id = meeting(&db, "Point", &["Bonjour.", "Hublot."]);
    let mine = format!("meeting {id}");
    let marks = |what: &str, write: &dyn Fn(&Db)| {
        forget_dirty(&db);
        write(&db);
        let marked: Vec<String> = dirty(&db).into_iter().filter(|m| m.starts_with("meeting")).collect();
        assert_eq!(marked, [mine.as_str()], "{what}");
    };
    marks("a sentence", &|db| ignore(say(db, &id, "Au revoir.")));
    marks("a correction", &|db| correct(db, &id, 1, "Bonsoir."));
    marks("an aside", &|db| hide(db, &id, 2));
    marks("an echo", &|db| db.mark_echo(sentence(db, &id, 3)).unwrap());
    marks("a line", &|db| ignore(line(db, &id, "Une ligne")));
    marks("a speaker", &|db| db.rename_speaker(&id, "Eux-1", "Camille").unwrap());
    marks("a summary", &|db| summarize(db, &id, "# Point", &["Livrer"], &["Camille: Relire"]));
    marks("a summary by hand", &|db| ignore(db.edit_report(&id, "# Point\n\nCorrigé").unwrap()));
    let item = action(&db, &id, "Relire");
    marks("a tick", &|db| db.set_action_status(item, "done").unwrap());
    marks("an action", &|db| ignore(db.update_action(item, Some("Tout relire"), None, None).unwrap()));
    marks("a check", &|db| ignore(db.set_action_check(item, Some((CheckStatus::Done, "Vu", None))).unwrap()));
    marks("an action removed", &|db| db.remove_action(item).unwrap());
    marks("an action put back", &|db| db.restore_action(item).unwrap());
    marks("a decision", &|db| ignore(db.update_decision(decision(db, &id, "Livrer"), "Livrer mardi").unwrap()));
    marks("a passage", &|db| ignore(db.create_extract(&id, &[sentence(db, &id, 1)], None).unwrap()));
    marks("its title", &|db| {
        ignore(db.rename_extract(texts(db, "SELECT id FROM extracts")[0].parse().unwrap(), Some("Accueil")).unwrap());
    });
    marks("the people", &|db| {
        db.set_participants(&id, &[Participant { name: "Camille".into(), email: None, source: "manual".into() }]).unwrap();
    });
    marks("the context", &|db| db.set_meeting_context(&id, "Le contexte", None).unwrap());
    marks("a document", &|db| ignore(db.add_context_file(&id, "plan.md", "md", 4, "Plan", false).unwrap()));
    marks("a tag", &|db| ignore(db.set_meeting_tags(&id, &["Suivi".into()]).unwrap()));
    marks("a title", &|db| db.rename_meeting(&id, "Point Cygne").unwrap());
    marks("a source", &|db| run(db, "DELETE FROM decision_sources", &[]));
    // The first note ever withdrawn, then another.
    for _ in 0..2 {
        let read = note(&db, "Paie", "Un montant");
        run(&db, "UPDATE reports SET correlation_notes_rev=?1", &[&db.notes_rev().unwrap()]);
        marks("a note its summary quotes", &|db| ignore(db.trash_memo(read).unwrap()));
    }
    marks("the trash", &|db| ignore(db.trash_meeting(&id).unwrap()));
    marks("out of it", &|db| ignore(db.restore_meetings(std::slice::from_ref(&id)).unwrap()));
    marks("the lock", &|db| db.set_confidential(&id, true).unwrap());

    // What stays on this device marks nothing.
    forget_dirty(&db);
    db.add_draft(&id, "mail", None, "Bonjour").unwrap();
    db.with(|c| c.execute("UPDATE meetings SET agent_session_id='s', agent_provider='claude', correlation='off'", [])).unwrap();
    db.enqueue_job(JobKind::Report, Some(&id), &json!({})).unwrap();
    run(&db, "UPDATE meeting_context SET event_id='e', event_series='s'", &[]);
    assert_eq!(dirty(&db), Vec::<String>::new());
    // Nor does the name it is given.
    ignore(db.meeting_share_id(&id).unwrap());
    assert_eq!(dirty(&db), Vec::<String>::new());
}

/// The tables of a meeting, and for each the columns that stay on this computer. A new one is told to the user's other
/// devices (what `meetings.rs` reads, what `tracking.rs` follows, `docs/contracts.md` §10), or is said here.
const TOLD: [(&str, &[&str]); 17] = [
    ("actions", &["kept_at"]),
    ("chapters", &[]),
    ("context_files", &[]),
    ("decisions", &[]),
    ("extracts", &["t0", "t1", "share_id"]),
    ("meeting_context", &["updated_at", "event_id", "event_series", "event_title"]),
    ("meeting_origins", &[]),
    ("meeting_participants", &[]),
    ("meeting_shares", &["share_id"]),
    ("meeting_tags", &[]),
    ("meetings", &["agent_provider", "agent_session_id", "correlation", "language"]),
    ("notes", &["point_state", "point_by", "point_at_s", "carried_to"]),
    ("removed_actions", &["kept_at"]),
    ("report_refs", &[]),
    ("reports", &["version"]),
    ("segments", &["request_id", "merged_from"]),
    ("speakers", &[]),
];

/// Those that name a row of one of them: the sentences an action, a decision or a passage comes from.
const NAMING: [&str; 3] = ["action_sources", "decision_sources", "extract_segments"];

/// The same, that stay.
const NAMING_HERE: [&str; 2] = ["action_mention_segments", "extract_suggestion_segments"];

/// Those that stay whole.
const NOT_TOLD: [&str; 10] = [
    "action_mentions",
    "drafts",
    "extract_suggestions",
    "jobs",
    "meeting_audio",
    "meeting_merges",
    "report_translations",
    "report_versions",
    "requests",
    "segment_translations",
];

#[test]
fn everything_there_is_of_a_meeting_marks_it_or_is_known_to_stay() {
    let db = synced(1);
    let id = full(&db);
    ignore(db.meeting_share_id(&id).unwrap());
    for sql in [
        "INSERT INTO report_refs (meeting_id, kind, ref, title) SELECT id, 'pr', '#1', 'Page d''accueil' FROM meetings",
        "INSERT INTO meeting_origins (meeting_id, kind, name, imported_at) SELECT id, 'recording', 'point.m4a', ended_at FROM meetings",
    ] {
        run(&db, sql, &[]);
    }
    let mut tables = tables_of(&db, "meeting_id");
    tables.insert("meetings".into());
    assert_eq!(tables, TOLD.iter().map(|(table, _)| *table).chain(NOT_TOLD).map(String::from).collect());
    let naming = column(
        &db,
        &format!(
            "SELECT DISTINCT t.name FROM sqlite_schema t JOIN pragma_foreign_key_list(t.name) f \
             WHERE t.type='table' AND t.name NOT IN ('{0}') AND f.\"table\" IN ('{0}') AND f.\"table\" <> 'meetings' ORDER BY 1",
            tables.iter().map(String::as_str).collect::<Vec<_>>().join("','")
        ),
    );
    let mut known = [&NAMING[..], &NAMING_HERE].concat();
    known.sort_unstable();
    assert_eq!(naming, known);
    // A meeting that is made is told with what names it, or with the import that is written in it.
    let made: Vec<&str> = TOLD.iter().map(|(table, _)| *table).filter(|table| !["meetings", "meeting_shares"].contains(table)).collect();
    let mut wrong = columns_marked_wrong(&db, Kind::Meeting, &id, "meeting_id", &TOLD);
    wrong.extend(rows_not_marked(&db, Kind::Meeting, &id, &[&made[..], &NAMING].concat()));
    assert_eq!(wrong, Vec::<String>::new());
}

/// The language a phone writes a meeting in is its own business: a device of 2.0.0 is told the same meeting.
#[test]
fn the_language_the_text_is_written_in_stays_on_this_device() {
    let db = synced(1);
    let id = meeting(&db, "Point", &["Bonjour."]);
    capture(&db);
    let told_of = |db: &Db| {
        let page = db.sync_changes(device(2), None, 100).unwrap();
        let wants: Vec<Want> =
            page.objects.iter().map(|o| Want { k: o.k, u: o.u.clone(), all: true, p: o.f.keys().cloned().collect() }).collect();
        serde_json::to_string(&(page.objects.clone(), db.sync_values(&wants, 1_000_000).unwrap())).unwrap()
    };
    let before = told_of(&db);
    db.set_meeting_language(&id, Some("de")).unwrap();
    assert_eq!(dirty(&db), Vec::<String>::new());
    assert_eq!(told_of(&db), before);
}

/// What a meeting says of an action, and « leave it open » or « keep it », stay on this computer (#1664): only the
/// action ticked is told, as before, so a device of an earlier version is told nothing it does not know.
#[test]
fn what_a_meeting_says_of_an_action_stays_on_this_device() {
    let db = synced(1);
    let id = full(&db);
    let action = db.actions(&id).unwrap()[0].id;
    let later = meeting(&db, "Suite", &["C'est fait."]);
    capture(&db);
    run(&db, "INSERT INTO action_mentions (action_id, meeting_id, done) SELECT id, ?1, 1 FROM actions LIMIT 1", &[&later]);
    run(&db, "INSERT INTO action_mention_segments (mention_id, segment_id) SELECT 1, id FROM segments WHERE meeting_id=?1", &[&later]);
    assert!(db.keep_action(action).unwrap() && db.leave_action_open(action).unwrap());
    assert_eq!(dirty(&db), Vec::<String>::new());
    db.set_action_status(action, "done").unwrap();
    assert_eq!(dirty(&db), [format!("meeting {id}")]);
}

#[test]
fn a_deleted_meeting_is_told_and_its_id_may_be_given_again() {
    let db = synced(1);
    let id = meeting(&db, "Point", &["Bonjour."]);
    capture(&db);
    let uid = known(&db, &id).unwrap().uid;
    assert_eq!(news(&db, |db| ignore(db.delete_meeting(&id).unwrap())), 1);
    let gone = db.with(|c| Ok(objects::by_uid(c, Kind::Meeting, &uid).unwrap())).unwrap().unwrap();
    assert!(gone.state.is_dead() && !gone.here);
    assert_eq!(meeting(&db, "Point", &["Bonjour."]), id);
    capture(&db);
    assert_ne!(known(&db, &id).unwrap().uid, uid);
}

#[test]
fn an_import_is_told_so_that_the_same_file_finds_the_meeting() {
    let db = synced(1);
    let id = meeting(&db, "Point", &["Bonjour."]);
    ignore(db.meeting_share_id(&id).unwrap());
    run(
        &db,
        "UPDATE meeting_shares SET imported_from='Camille', imported_at='2026-12-02T10:00:00+01:00', exported_at='2026-12-01T18:00:00.250Z'",
        &[],
    );
    run(
        &db,
        "INSERT INTO meeting_origins (meeting_id, kind, name, external_id, imported_at) VALUES (?1, 'file', 'point.m4a', 'abc', '2026-12-02T10:00:00+01:00')",
        &[&id],
    );
    capture(&db);
    assert_eq!(told(&db, &id, "import"), json!({"from": "Camille", "at": "2026-12-02T09:00:00Z", "exported": "2026-12-01T18:00:00Z"}));
    assert_eq!(told(&db, &id, "origin"), json!({"kind": "file", "name": "point.m4a", "id": "abc", "at": "2026-12-02T09:00:00Z"}));
}

#[test]
fn a_sentence_of_a_live_meeting_only_marks_it() {
    let db = synced(1);
    let id = meeting(&db, "Point", &["Bonjour."]);
    db.set_meeting_status(&id, "live").unwrap();
    for _ in 0..20 {
        let sentence = NewSegment {
            meeting_id: id.clone(),
            ts: START.into(),
            t0: None,
            t1: None,
            channel: "me".into(),
            speaker: "Moi".into(),
            text: "Oui.".into(),
            private: false,
            is_echo: false,
        };
        ignore(db.insert_segment(&sentence).unwrap());
    }
    assert_eq!(dirty(&db), [format!("meeting {id}")]);
    assert_eq!(count(&db, "sync_objects") + count(&db, "sync_items"), 0);
}
