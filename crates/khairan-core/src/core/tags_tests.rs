#![cfg(test)]
//! Tags on meetings (issue #1034): typed on a meeting or on several at once, a filter of the
//! meetings list and of the search, counted for the suggestions, kept by a confidential meeting
//! for the user only, and deleted with the meeting. Invented data only.

use super::Core;
use crate::Db;
use crate::model::*;

fn core() -> Core {
    Core::new(Db::open_in_memory().unwrap(), Default::default()).unwrap()
}

fn meeting(id: &str, title: &str, confidential: bool) -> Meeting {
    Meeting {
        id: id.into(),
        title: Some(title.into()),
        title_source: Some("user".into()),
        started_at: format!("2026-11-{}T10:00:00+01:00", &id[id.len() - 2..]),
        ended_at: None,
        status: "done".into(),
        confidential,
        agent_provider: None,
        agent_session_id: None,
        correlation: None,
        call_app: None,
        project_id: None,
    }
}

fn tags(list: &[&str]) -> Vec<String> {
    list.iter().map(|t| t.to_string()).collect()
}

/// Ids of the meetings `list_meetings` gives with the tag filter `tag`.
fn listed(core: &Core, tag: &str) -> Vec<String> {
    let f = MeetingFilter { tag: Some(tag.into()), ..Default::default() };
    core.db().list_meetings(&f).unwrap().into_iter().map(|m| m.meeting.id).collect()
}

/// Three meetings: Nova (« Recrutement », « à relire »), Cygne (« incident »), and a confidential
/// one (« recrutement »), each with a summary saying « Brindille ».
fn three() -> Core {
    let core = core();
    for (id, title, confidential) in
        [("nova-21", "Entretien Nova", false), ("cygne-22", "Daily Cygne", false), ("paie-23", "Point paie", true)]
    {
        core.db().insert_meeting(&meeting(id, title, confidential)).unwrap();
        core.db().save_report(id, &format!("# {title}\n\nBrindille"), None, None, false).unwrap();
    }
    core.set_meeting_tags("nova-21", &tags(&["Recrutement", "à relire"])).unwrap();
    core.set_meeting_tags("cygne-22", &tags(&["incident"])).unwrap();
    core.set_meeting_tags("paie-23", &tags(&["recrutement"])).unwrap();
    core
}

#[test]
fn typed_tags_are_cleaned_and_one_tag_reads_the_same_everywhere() {
    let core = core();
    core.db().insert_meeting(&meeting("nova-21", "Entretien Nova", false)).unwrap();
    core.db().insert_meeting(&meeting("cygne-22", "Daily Cygne", false)).unwrap();
    let mut rx = core.subscribe();
    let saved = core.set_meeting_tags("nova-21", &tags(&["  Recrutement ", "#à   relire", "recrutement", ""])).unwrap();
    assert_eq!(saved, ["à relire", "Recrutement"]);
    let events: Vec<_> = std::iter::from_fn(|| rx.try_recv().ok()).filter_map(|e| e.to_wire().map(|(name, _)| name)).collect();
    assert!(events.contains(&"steno://meetings"), "{events:?}");
    // Typed in another case on another meeting: the spelling already used.
    assert_eq!(core.set_meeting_tags("cygne-22", &tags(&["RECRUTEMENT", "Incident"])).unwrap(), ["Incident", "Recrutement"]);
    assert_eq!(core.db().meeting_detail("cygne-22").unwrap().unwrap().tags, ["Incident", "Recrutement"]);
    // Replaced, not added to.
    assert_eq!(core.set_meeting_tags("cygne-22", &tags(&["incident"])).unwrap(), ["incident"]);
    assert!(core.set_meeting_tags("cygne-22", &[]).unwrap().is_empty());
    assert!(core.db().meeting_detail("cygne-22").unwrap().unwrap().tags.is_empty());

    // Refused, nothing changed.
    let err = core.set_meeting_tags("nova-21", &["x".repeat(41)]).unwrap_err().to_string();
    assert_eq!(err, "étiquette trop longue (plus de 40 caractères)");
    let many: Vec<String> = (0..31).map(|i| format!("t{i}")).collect();
    assert_eq!(core.set_meeting_tags("nova-21", &many).unwrap_err().to_string(), "trop d'étiquettes sur une réunion (plus de 30)");
    assert_eq!(core.set_meeting_tags("inconnue-01", &tags(&["x"])).unwrap_err().to_string(), "réunion introuvable");
    assert_eq!(core.db().meeting_tags("nova-21").unwrap(), ["à relire", "Recrutement"]);
}

#[test]
fn several_meetings_at_once() {
    let core = three();
    let ids = tags(&["nova-21", "cygne-22", "absente-09"]);
    // Added where missing (whatever its case), removed where present; an unknown id is left out.
    assert_eq!(core.tag_meetings(&ids, &tags(&["À relire", "Revue Q4"]), &tags(&["INCIDENT"])).unwrap(), 2);
    assert_eq!(core.db().meeting_tags("nova-21").unwrap(), ["à relire", "Recrutement", "Revue Q4"]);
    assert_eq!(core.db().meeting_tags("cygne-22").unwrap(), ["à relire", "Revue Q4"]);
    // Nothing to change: nothing changed.
    assert_eq!(core.tag_meetings(&ids, &tags(&["revue q4"]), &tags(&["absente"])).unwrap(), 0);
    // A tag both added and removed is removed.
    assert_eq!(core.tag_meetings(&tags(&["cygne-22"]), &tags(&["Revue Q4"]), &tags(&["revue q4"])).unwrap(), 1);
    assert_eq!(core.db().meeting_tags("cygne-22").unwrap(), ["à relire"]);

    // A meeting would go past 30 tags: refused as a whole, nothing changed.
    let filler: Vec<String> = (0..28).map(|i| format!("lot {i}")).collect();
    core.set_meeting_tags("nova-21", &[tags(&["Recrutement", "à relire"]), filler].concat()).unwrap();
    let err = core.tag_meetings(&tags(&["cygne-22", "nova-21"]), &tags(&["budget"]), &[]).unwrap_err().to_string();
    assert_eq!(err, "trop d'étiquettes sur une réunion (plus de 30)");
    assert_eq!(core.db().meeting_tags("cygne-22").unwrap(), ["à relire"], "rolled back");
    assert!(core.tag_meetings(&tags(&["../nova"]), &tags(&["x"]), &[]).is_err());
}

#[test]
fn a_tag_filters_the_list_and_the_search() {
    let core = three();
    let db = core.db();
    assert_eq!(listed(&core, "recrutement"), ["paie-23", "nova-21"], "the user's own list has the confidential one");
    assert_eq!(listed(&core, " #À RELIRE "), ["nova-21"]);
    assert!(listed(&core, "inconnue").is_empty());
    assert_eq!(listed(&core, "  ").len(), 3, "an empty filter filters nothing");
    let all = db.list_meetings(&MeetingFilter::default()).unwrap();
    let nova = all.iter().find(|m| m.meeting.id == "nova-21").unwrap();
    assert_eq!(nova.tags, ["à relire", "Recrutement"]);
    let json = serde_json::to_value(&all).unwrap();
    assert!(
        json.as_array()
            .unwrap()
            .iter()
            .all(|m| m["id"] == "nova-21" || m["id"] == "paie-23" || m["tags"] == serde_json::json!(["incident"]))
    );
    // With a query and other filters.
    let f = MeetingFilter { query: Some("Brindille".into()), tag: Some("incident".into()), ..Default::default() };
    assert_eq!(db.list_meetings(&f).unwrap().iter().map(|m| m.meeting.id.as_str()).collect::<Vec<_>>(), ["cygne-22"]);

    let ids = |hits: Vec<SearchHit>| {
        let mut v: Vec<String> = hits.into_iter().map(|h| h.meeting_id).collect();
        v.sort();
        v.dedup();
        v
    };
    assert_eq!(ids(db.search_filtered("Brindille", 100, None, Some("Recrutement")).unwrap()), ["nova-21", "paie-23"]);
    assert_eq!(ids(db.search_filtered("Brindille", 100, None, None).unwrap()).len(), 3);
    assert_eq!(ids(db.search_filtered("Brindille", 100, None, Some("")).unwrap()).len(), 3);
    // What the agent and steno mcp read: never the confidential meeting, whatever its tags.
    assert_eq!(ids(db.search_public_filtered("Brindille", 100, None, Some("recrutement")).unwrap()), ["nova-21"]);
    let p = core.create_project("Nova").unwrap().project.id;
    core.set_meeting_project("nova-21", Some(p)).unwrap();
    assert!(db.search_filtered("Brindille", 100, Some(p), Some("incident")).unwrap().is_empty());
}

#[test]
fn tags_are_counted_for_the_suggestions_and_deleted_with_their_meeting() {
    let core = three();
    let count = |all: bool| core.db().list_tags(all).unwrap().into_iter().map(|t| (t.tag, t.meetings)).collect::<Vec<_>>();
    assert_eq!(count(true), [("à relire".to_string(), 1), ("incident".into(), 1), ("Recrutement".into(), 2)]);
    // Without the confidential meetings: their tags are not counted, and one only they have is left out.
    core.set_meeting_tags("paie-23", &tags(&["recrutement", "salaires"])).unwrap();
    assert!(count(true).iter().any(|(t, _)| t == "salaires"));
    assert_eq!(count(false), [("à relire".to_string(), 1), ("incident".into(), 1), ("Recrutement".into(), 1)]);

    core.delete_meeting("nova-21").unwrap();
    assert_eq!(count(true), [("incident".to_string(), 1), ("Recrutement".into(), 1), ("salaires".into(), 1)]);
    let rows = |c: &Core| c.db().with(|c| c.query_row("SELECT COUNT(*) FROM meeting_tags", [], |r| r.get::<_, i64>(0))).unwrap();
    assert_eq!(rows(&core), 3);
    core.delete_all_data().unwrap();
    assert_eq!(rows(&core), 0);
}

/// A confidential meeting keeps its tags (the user's own lists show them), and making it
/// confidential or not changes nothing to them.
#[test]
fn a_confidential_meeting_keeps_its_tags_locally() {
    let core = three();
    core.set_confidential("nova-21", true).unwrap();
    assert_eq!(core.db().meeting_tags("nova-21").unwrap(), ["à relire", "Recrutement"]);
    assert_eq!(listed(&core, "à relire"), ["nova-21"]);
    assert!(core.db().search_public_filtered("Brindille", 100, None, Some("à relire")).unwrap().is_empty());
    assert!(core.export_meeting_file("nova-21", true, None).is_err(), "never in a .steno file");
    core.set_confidential("nova-21", false).unwrap();
    assert_eq!(core.db().meeting_tags("nova-21").unwrap(), ["à relire", "Recrutement"]);
}

fn memo(db: &Db, title: &str, confidential: bool) -> i64 {
    db.insert_memo(&crate::db::memos::NewMemo { title, body: "", project_id: None, confidential, source: "typed" }).unwrap().id
}

#[test]
fn a_tag_reads_the_same_on_meetings_and_memos() {
    let core = core();
    let db = core.db();
    db.insert_meeting(&meeting("nova-21", "Entretien Nova", false)).unwrap();
    db.insert_meeting(&meeting("cygne-22", "Daily Cygne", false)).unwrap();
    db.set_meeting_tags("nova-21", &tags(&["Budget"])).unwrap();
    let m = memo(db, "Idée", false);
    assert_eq!(db.set_memo_tags(m, &tags(&["budget"])).unwrap(), tags(&["Budget"]));
    assert_eq!(db.memo(m).unwrap().unwrap().tags, tags(&["Budget"]));

    // A tag first used on a memo gives its spelling to a meeting.
    let m2 = memo(db, "Autre", false);
    db.set_memo_tags(m2, &tags(&["À Relire"])).unwrap();
    assert_eq!(db.set_meeting_tags("cygne-22", &tags(&["à relire"])).unwrap(), tags(&["À Relire"]));
}

#[test]
fn a_confidential_meeting_or_note_gives_its_spelling_to_nothing() {
    let core = core();
    let db = core.db();
    db.insert_meeting(&meeting("rh-1", "Entretien annuel", true)).unwrap();
    db.insert_meeting(&meeting("nova-2", "Point Nova", false)).unwrap();
    db.set_meeting_tags("rh-1", &tags(&["SALAIRES"])).unwrap();
    let paie = memo(db, "Paie", true);
    db.set_memo_tags(paie, &tags(&["Primes 2027"])).unwrap();
    // A public meeting and a public note keep their own spelling.
    assert_eq!(db.set_meeting_tags("nova-2", &tags(&["salaires", "primes 2027"])).unwrap(), tags(&["primes 2027", "salaires"]));
    let public = memo(db, "Idée", false);
    assert_eq!(db.set_memo_tags(public, &tags(&["Salaires"])).unwrap(), tags(&["salaires"]));
    // The confidential ones keep theirs, and a new confidential note takes the public one.
    assert_eq!(db.memo(paie).unwrap().unwrap().tags, tags(&["Primes 2027"]));
    let other = memo(db, "Autre", true);
    assert_eq!(db.set_memo_tags(other, &tags(&["PRIMES 2027"])).unwrap(), tags(&["primes 2027"]));
}

#[test]
fn tags_are_counted_for_meetings_and_memos() {
    let core = core();
    let db = core.db();
    db.insert_meeting(&meeting("nova-21", "Entretien Nova", false)).unwrap();
    db.set_meeting_tags("nova-21", &tags(&["Budget"])).unwrap();
    let m = memo(db, "Idée", false);
    db.set_memo_tags(m, &tags(&["budget"])).unwrap();
    let secret = memo(db, "Paie", true);
    db.set_memo_tags(secret, &tags(&["salaires"])).unwrap();

    let all = db.list_tags(true).unwrap();
    let budget = all.iter().find(|t| t.tag == "Budget").unwrap();
    assert_eq!((budget.meetings, budget.memos), (1, 1));
    assert!(all.iter().any(|t| t.tag == "salaires" && t.meetings == 0 && t.memos == 1));
    let public = db.list_tags(false).unwrap();
    assert!(public.iter().all(|t| t.tag != "salaires"));
    assert_eq!(public.len(), 1);
}

#[test]
fn memos_are_listed_by_tag_and_lose_their_tags_with_them() {
    let core = core();
    let db = core.db();
    let a = memo(db, "Idée", false);
    let b = memo(db, "Autre", false);
    db.set_memo_tags(a, &tags(&["Budget", "idée"])).unwrap();
    db.set_memo_tags(b, &tags(&["Autre"])).unwrap();
    for q in ["budget", "#BUDGET", " #Budget "] {
        let f = MemoFilter { tag: Some(q.into()), ..Default::default() };
        assert_eq!(db.list_memos(&f).unwrap().into_iter().map(|m| m.id).collect::<Vec<_>>(), [a], "{q}");
    }
    assert_eq!(db.list_memos(&MemoFilter { tag: Some("#".into()), ..Default::default() }).unwrap().len(), 2);
    assert_eq!(db.list_memos(&Default::default()).unwrap().iter().find(|m| m.id == a).unwrap().tags, tags(&["Budget", "idée"]));

    assert!(db.set_memo_tags(a + 100, &tags(&["x"])).unwrap_err().to_string().contains("note introuvable"));
    let many: Vec<String> = (0..31).map(|i| format!("t{i}")).collect();
    assert!(db.set_memo_tags(a, &many).is_err());
    assert_eq!(db.memo(a).unwrap().unwrap().tags.len(), 2);

    assert!(db.delete_memo(a).unwrap().is_some());
    let left: i64 = db.with(|c| c.query_row("SELECT COUNT(*) FROM memo_tags WHERE memo_id=?1", [a], |r| r.get(0))).unwrap();
    assert_eq!(left, 0);
}
