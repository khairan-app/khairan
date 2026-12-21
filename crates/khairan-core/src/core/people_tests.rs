#![cfg(test)]
//! A page per participant (issue #1035): a person's meetings across projects, their open actions
//! and the decisions of those meetings, from calendar guests, named speakers and action owners;
//! two spellings merged by hand and separated again; nothing for an unnamed speaker label or a
//! planned meeting. Invented data only.

use super::Core;
use crate::Db;
use crate::model::*;
use crate::planning::Participant;

fn core() -> Core {
    Core::new(Db::open_in_memory().unwrap(), Default::default()).unwrap()
}

fn meeting(id: &str, day: u32, status: &str, confidential: bool, project_id: Option<i64>) -> Meeting {
    Meeting {
        id: id.into(),
        title: Some(format!("Réunion {id}")),
        title_source: Some("user".into()),
        started_at: format!("2026-11-{day:02}T10:00:00+01:00"),
        ended_at: None,
        status: status.into(),
        confidential,
        agent_provider: None,
        agent_session_id: None,
        correlation: None,
        call_app: None,
        project_id,
    }
}

fn guest(name: &str) -> Participant {
    Participant { name: name.into(), email: None, source: "calendar".into() }
}

fn owned(owner: &str, text: &str, due: Option<&str>) -> NewAction {
    NewAction { owner: Some(owner.into()), text: text.into(), due: due.map(Into::into) }
}

fn segment(meeting_id: &str, speaker: &str) -> crate::db::NewSegment {
    crate::db::NewSegment {
        meeting_id: meeting_id.into(),
        ts: "2026-11-02T10:00:01+01:00".into(),
        t0: Some(1.0),
        t1: Some(2.0),
        channel: "them".into(),
        speaker: speaker.into(),
        text: "Bonjour.".into(),
        private: false,
        is_echo: false,
    }
}

/// Léa Martin in four meetings of two projects and none: a calendar guest of « nova » (project
/// Nova), a named speaker of « cygne » (project Cygne), the owner of actions in « paie »
/// (confidential, no project) under another spelling, and a guest of a planned meeting.
fn world() -> Core {
    let core = core();
    let db = core.db();
    let nova = db.insert_project("Nova").unwrap();
    let cygne = db.insert_project("Cygne").unwrap();
    db.insert_meeting(&meeting("nova", 2, "done", false, Some(nova))).unwrap();
    db.insert_meeting(&meeting("cygne", 9, "done", false, Some(cygne))).unwrap();
    db.insert_meeting(&meeting("paie", 16, "done", true, None)).unwrap();
    db.insert_meeting(&meeting("plan", 30, "planned", false, None)).unwrap();
    db.set_participants("nova", &[guest("Léa Martin"), guest("Paul Durand")]).unwrap();
    db.set_participants("plan", &[guest("Léa Martin"), guest("Zoé Prévu")]).unwrap();
    db.replace_decisions_actions("nova", &["Garder le serveur Brindille".into()], &[owned("Paul Durand", "Relire le devis", None)])
        .unwrap();
    // Cygne: « Eux-1 » named Léa Martin; « Eux-2 », never named, owns an action.
    db.insert_segment(&segment("cygne", "Eux-1")).unwrap();
    db.insert_segment(&segment("cygne", "Eux-2")).unwrap();
    db.rename_speaker("cygne", "Eux-1", "Léa Martin").unwrap();
    db.replace_decisions_actions(
        "cygne",
        &["Livrer le module Cygne en janvier".into()],
        &[owned("Eux-1", "Écrire la note Cygne", Some("2026-12-20")), owned("Eux-2", "Rappeler le fournisseur", None)],
    )
    .unwrap();
    db.replace_decisions_actions(
        "paie",
        &["Décaler la paie de décembre".into()],
        &[owned("LEA MARTIN", "Envoyer le tableau", Some("2026-11-20")), owned("Moi", "Prévenir l'équipe", None)],
    )
    .unwrap();
    core
}

fn ids(p: &Person) -> Vec<&str> {
    p.meetings.iter().map(|m| m.meeting.id.as_str()).collect()
}

#[test]
fn a_person_page_gathers_their_meetings_across_projects() {
    let core = world();
    let p = core.person("Léa Martin").unwrap().unwrap();
    assert_eq!((p.key.as_str(), p.name.as_str()), ("lea martin", "Léa Martin"));
    // Most recent first, the confidential one included, the planned one left out.
    assert_eq!(ids(&p), ["paie", "cygne", "nova"]);
    let roles: Vec<Vec<String>> = p.meetings.iter().map(|m| m.roles.clone()).collect();
    assert_eq!(roles, [vec!["owner"], vec!["speaker", "owner"], vec!["guest"]]);
    assert!(p.meetings[0].meeting.confidential);
    // Their open actions, the late one first (the due date of « paie » is long past).
    let actions: Vec<&str> = p.open_actions.iter().map(|a| a.text.as_str()).collect();
    assert_eq!(actions, ["Envoyer le tableau", "Écrire la note Cygne"]);
    assert_eq!(p.open_actions[1].owner_display_name.as_deref(), Some("Léa Martin"));
    // The decisions of their meetings, most recent first.
    let decisions: Vec<&str> = p.decisions.iter().map(|d| d.text.as_str()).collect();
    assert_eq!(decisions, ["Décaler la paie de décembre", "Livrer le module Cygne en janvier", "Garder le serveur Brindille"]);
    // One spelling: « LEA MARTIN » has the same key.
    assert_eq!(p.spellings, [PersonSpelling { name: "Léa Martin".into(), key: "lea martin".into(), merged: false }]);

    // Found by any form of the name, or by its key.
    assert_eq!(core.person("  lea   MARTIN ").unwrap().unwrap().key, "lea martin");
    // A done action leaves the list.
    core.db().set_action_status(p.open_actions[0].id, "done").unwrap();
    assert_eq!(core.person("lea martin").unwrap().unwrap().open_actions.len(), 1);

    // Unnamed speaker labels, « Moi », a planned meeting's only guest, and nobody: no page.
    for nobody in ["Eux-2", "Moi", "Zoé Prévu", "Inconnu", "", "   "] {
        assert!(core.person(nobody).unwrap().is_none(), "{nobody}");
    }
    assert!(core.person(&"x".repeat(201)).is_err());
}

#[test]
fn a_meeting_links_its_people_and_the_search_finds_them() {
    let core = world();
    let people = |id: &str| core.meeting_detail(id).unwrap().unwrap().people;
    let lea = PersonRef { key: "lea martin".into(), name: "Léa Martin".into() };
    let paul = PersonRef { key: "paul durand".into(), name: "Paul Durand".into() };
    assert_eq!(people("nova"), [lea.clone(), paul.clone()]);
    assert_eq!(people("cygne"), std::slice::from_ref(&lea));
    assert_eq!(people("paie"), std::slice::from_ref(&lea));
    assert!(people("plan").is_empty());
    // The database's own detail (what `steno mcp` reads) has none.
    assert!(core.db().meeting_detail("nova").unwrap().unwrap().people.is_empty());

    let found = core.find_people("lea").unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!((found[0].key.as_str(), found[0].meetings, found[0].last_met.as_str()), ("lea martin", 3, "2026-11-16T10:00:00+01:00"));
    let names = |q: &str| core.find_people(q).unwrap().into_iter().map(|p| p.name).collect::<Vec<_>>();
    // Most recently met first.
    assert_eq!(names("r"), ["Léa Martin", "Paul Durand"]);
    assert_eq!(names("DUR"), ["Paul Durand"]);
    assert!(names("").is_empty());
    assert!(names("Zoé").is_empty(), "a planned meeting's guest");
}

#[test]
fn two_spellings_are_merged_by_hand_and_separated_again() {
    let core = world();
    let db = core.db();
    db.insert_meeting(&meeting("brin", 23, "done", false, None)).unwrap();
    db.set_participants("brin", &[guest("L. Martin"), guest("Paul D.")]).unwrap();
    assert_eq!(ids(&core.person("L. Martin").unwrap().unwrap()), ["brin"]);

    let mut rx = core.subscribe();
    let p = core.merge_people("lea martin", "L. Martin").unwrap();
    let events: Vec<_> = std::iter::from_fn(|| rx.try_recv().ok()).filter_map(|e| e.to_wire().map(|(name, _)| name)).collect();
    assert!(events.contains(&"steno://meetings"), "{events:?}");
    assert_eq!((p.key.as_str(), p.name.as_str()), ("lea martin", "Léa Martin"));
    assert_eq!(ids(&p), ["brin", "paie", "cygne", "nova"]);
    assert_eq!(
        p.spellings,
        [
            PersonSpelling { name: "Léa Martin".into(), key: "lea martin".into(), merged: false },
            PersonSpelling { name: "L. Martin".into(), key: "l martin".into(), merged: true },
        ]
    );
    // The merged spelling opens the same page; the search and the meeting give the person.
    assert_eq!(core.person("l martin").unwrap().unwrap().key, "lea martin");
    let found = core.find_people("l. mart").unwrap();
    assert_eq!((found.len(), found[0].key.as_str(), found[0].meetings), (1, "lea martin", 4));
    assert_eq!(core.meeting_detail("brin").unwrap().unwrap().people[0].name, "Léa Martin");

    // Refused: the same person twice, someone no meeting holds.
    assert_eq!(core.merge_people("L. Martin", "Léa Martin").unwrap_err().to_string(), "c'est déjà la même personne");
    assert_eq!(core.merge_people("lea martin", "Inconnu").unwrap_err().to_string(), "personne introuvable");
    assert_eq!(core.merge_people("Eux-2", "lea martin").unwrap_err().to_string(), "personne introuvable");

    // Merging the whole person into another carries the spellings merged into it.
    core.merge_people("Paul D.", "Paul Durand").unwrap();
    let paul = core.merge_people("Paul D.", "Léa Martin").unwrap();
    assert_eq!(paul.key, "paul d");
    let keys: Vec<&str> = paul.spellings.iter().map(|s| s.key.as_str()).collect();
    assert_eq!(keys, ["paul d", "l martin", "lea martin", "paul durand"]);
    // Shown under the spelling of its own key.
    assert_eq!(paul.name, "Paul D.");

    // Separated: each is its own person again.
    assert!(core.separate_person("Léa Martin").unwrap());
    assert!(!core.separate_person("Léa Martin").unwrap(), "no longer merged");
    assert!(!core.separate_person("paul d").unwrap(), "a person's own key is never merged");
    let lea = core.person("lea martin").unwrap().unwrap();
    assert_eq!((lea.key.as_str(), ids(&lea)), ("lea martin", vec!["paie", "cygne", "nova"]));
    assert_eq!(core.person("l martin").unwrap().unwrap().key, "paul d", "« L. Martin » stays where it was merged");

    // « Delete everything » forgets the merges.
    core.delete_all_data().unwrap();
    assert!(db.person_merges().unwrap().is_empty());
}

#[test]
fn a_name_seen_most_often_names_the_person() {
    let core = core();
    let db = core.db();
    for (id, day, name) in [("a", 2, "Sacha Roy"), ("b", 3, "SACHA ROY"), ("c", 4, "SACHA ROY")] {
        db.insert_meeting(&meeting(id, day, "done", false, None)).unwrap();
        db.set_participants(id, &[guest(name)]).unwrap();
    }
    assert_eq!(core.person("sacha roy").unwrap().unwrap().name, "SACHA ROY");
    // Seen once more under the first form, most recently: the tie goes to the most recent one.
    db.insert_meeting(&meeting("d", 5, "done", false, None)).unwrap();
    db.set_participants("d", &[guest("Sacha Roy")]).unwrap();
    assert_eq!(core.person("sacha roy").unwrap().unwrap().name, "Sacha Roy");
}

/// The `@` menu keeps the people it read until the database changes (#1116): a name added, a
/// spelling merged, or a write by another process (another connection) shows at the next key.
#[test]
fn the_people_menu_follows_every_change() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("khairan.db");
    let core = Core::new(Db::open(&path).unwrap(), Default::default()).unwrap();
    let people = |q: &str| -> Vec<(String, String)> {
        core.find_link_targets(q, Some(&[LinkKind::Person]), None, None).unwrap().into_iter().map(|t| (t.target, t.title)).collect()
    };
    core.db().insert_meeting(&meeting("m1", 2, "done", false, None)).unwrap();
    core.set_participants("m1", &[guest("Léa Martin"), guest("Lea Martinn")]).unwrap();
    assert_eq!(people("martin").len(), 2);
    // Read from the cache: the same answer.
    assert_eq!(people("martin").len(), 2);

    // Merged by hand: one person.
    core.merge_people("lea martin", "lea martinn").unwrap();
    assert_eq!(people("martin"), [("lea martin".to_string(), "Léa Martin".to_string())]);

    // Another process adds a meeting with a new guest.
    let other = Db::open(&path).unwrap();
    other.insert_meeting(&meeting("m2", 3, "done", false, None)).unwrap();
    other.set_participants("m2", &[guest("Hugo Roux")]).unwrap();
    assert_eq!(people("roux"), [("hugo roux".to_string(), "Hugo Roux".to_string())]);
}

/// The people as the `@` menu and the person chips read them, compared field by field.
fn snapshot(index: &super::people::PeopleIndex) -> Vec<(String, String, Option<String>, Vec<String>)> {
    index
        .menu
        .iter()
        .map(|p| {
            let mut spellings = p.spellings.clone();
            spellings.sort();
            (p.root.clone(), p.name.clone(), p.date.clone(), spellings)
        })
        .collect()
}

/// The people are read again only when a write may change them (#1147): a note saved, a sentence
/// of a speaker who owns no action, a meeting renamed reuse them; a guest, a speaker named, a
/// sentence of a label that owns an action, a merge, a meeting deleted or started read them again.
/// After every write, what is kept is what a fresh read gives.
#[test]
fn the_people_are_read_again_only_when_names_may_change() {
    use std::sync::Arc;
    let core = world();
    let db = core.db();
    db.insert_meeting(&meeting("atelier", 20, "done", false, None)).unwrap();
    db.replace_decisions_actions("atelier", &[], &[owned("Voix B", "Chiffrer le lot", None)]).unwrap();
    db.insert_meeting(&meeting("prevu", 28, "planned", false, None)).unwrap();
    db.set_participants("prevu", &[guest("Inès Garnier")]).unwrap();
    let fresh = || {
        *core.inner.menu_people.lock().unwrap() = None;
        snapshot(&core.people_index().unwrap())
    };
    let check = |step: &str, reread: bool, write: &dyn Fn()| {
        let before = core.people_index().unwrap();
        write();
        let after = core.people_index().unwrap();
        assert_eq!(!Arc::ptr_eq(&before, &after), reread, "{step}: read again");
        assert_eq!(snapshot(&after), fresh(), "{step}: what is kept is what a fresh read gives");
    };
    check("a note saved", false, &|| {
        let memo =
            core.create_memo(super::MemoInput { body: Some("[Léa](steno:person/lea-martin)".into()), ..Default::default() }).unwrap();
        core.update_memo(memo.id, super::MemoInput { body: Some("[Léa](steno:person/lea-martin) encore".into()), ..Default::default() })
            .unwrap();
    });
    check("a sentence of a label that owns no action", false, &|| {
        db.insert_segment(&segment("atelier", "Eux-1")).unwrap();
    });
    check("a meeting renamed", false, &|| core.rename_meeting("atelier", "Atelier chiffrage").unwrap());
    // « Voix B » owns an action and has said nothing: a name of its own until it speaks as a label
    // of the meeting.
    assert!(core.people_index().unwrap().locate("voix b").is_some());
    check("a sentence of a label that owns an action", true, &|| {
        db.insert_segment(&segment("atelier", "Voix B")).unwrap();
    });
    assert!(core.people_index().unwrap().locate("voix b").is_none());
    check("a speaker named", true, &|| db.rename_speaker("atelier", "Voix B", "Hugo Roux").unwrap());
    assert_eq!(core.people_index().unwrap().locate("Hugo Roux").map(|p| p.name.clone()).as_deref(), Some("Hugo Roux"));
    check("a guest added", true, &|| {
        core.set_participants("atelier", &[guest("Sacha Roy")]).unwrap();
    });
    check("two spellings merged", true, &|| {
        core.merge_people("lea martin", "sacha roy").unwrap();
    });
    assert_eq!(core.people_index().unwrap().locate("Sacha Roy").map(|p| p.root.clone()).as_deref(), Some("lea martin"));
    check("a planned meeting started", true, &|| {
        let _ = db.activate_planned("prevu", "2026-11-28T10:00:00+01:00", None, None, false).unwrap();
    });
    assert!(core.people_index().unwrap().locate("ines garnier").is_some());
    check("a meeting deleted", true, &|| core.delete_meeting("atelier").unwrap());
    assert!(core.people_index().unwrap().locate("hugo roux").is_none());
}
