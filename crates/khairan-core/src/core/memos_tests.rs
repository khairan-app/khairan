#![cfg(test)]
//! Notes outside meetings (issue #1081) through `Core`: what is refused, what a change leaves
//! alone, the events, the project rules. Invented data only.

use super::Core;
use super::memos::MemoInput;
use crate::Db;
use crate::events::{CoreEvent, MemoChangeKind, MemosChanged};
use crate::model::*;

fn core() -> Core {
    Core::new(Db::open_in_memory().unwrap(), Default::default()).unwrap()
}

fn input(title: &str, body: &str) -> MemoInput {
    MemoInput { title: Some(title.into()), body: Some(body.into()), ..Default::default() }
}

fn project(core: &Core, name: &str, confidential: bool) -> i64 {
    let id = core.db().insert_project(name).unwrap();
    if confidential {
        core.db().with(|c| c.execute("UPDATE projects SET confidential=1 WHERE id=?1", [id])).unwrap();
    }
    id
}

fn set_updated(core: &Core, id: i64, at: &str) {
    core.db().with(|c| c.execute("UPDATE memos SET updated_at=?2 WHERE id=?1", rusqlite::params![id, at])).unwrap();
}

#[test]
fn an_empty_note_is_refused() {
    let core = core();
    for (title, body) in [("", ""), ("  ", "\n\t "), ("\n", "   ")] {
        let err = core.create_memo(input(title, body)).unwrap_err().to_string();
        assert_eq!(err, "la note est vide", "{title:?} {body:?}");
    }
    assert!(core.create_memo(MemoInput::default()).is_err());
    assert!(core.list_memos(&MemoFilter::default()).unwrap().is_empty());
    // A title alone, or a body alone, is a note.
    assert!(core.create_memo(input("Idée Hublot", "")).is_ok());
    assert!(core.create_memo(input("", "Trois écrans")).is_ok());
}

#[test]
fn a_title_of_501_characters_is_refused() {
    let core = core();
    let err = core.create_memo(input(&"é".repeat(501), "")).unwrap_err().to_string();
    assert_eq!(err, "titre de la note trop long (plus de 500 caractères)");
    assert_eq!(crate::i18n_messages::localize("en", &err), "note title too long (over 500 characters)");
    assert!(core.create_memo(input(&"é".repeat(500), "")).is_ok());
    let m = core.create_memo(input("Idée", "x")).unwrap();
    assert!(core.update_memo(m.id, MemoInput { title: Some("é".repeat(501)), ..Default::default() }).is_err());
}

#[test]
fn a_body_over_one_mebibyte_is_refused() {
    let core = core();
    let err = core.create_memo(input("", &"a".repeat(1_048_577))).unwrap_err().to_string();
    assert_eq!(err, "texte de la note trop long (plus de 1048576 octets)");
    assert_eq!(crate::i18n_messages::localize("en", &err), "note text too long (over 1048576 bytes)");
    assert!(core.create_memo(input("", &"a".repeat(1_048_576))).is_ok());
}

#[test]
fn a_title_with_a_line_break_is_cleaned_to_one_line() {
    let core = core();
    let m = core.create_memo(input(" Idée\nHublot\r\n Nova ", "Trois écrans\nDeux salles")).unwrap();
    assert_eq!(m.title, "Idée Hublot Nova");
    assert_eq!(m.body, "Trois écrans\nDeux salles");
    assert_eq!(m.source, "typed");
}

#[test]
fn every_change_emits_steno_memos() {
    let core = core();
    let mut rx = core.subscribe();
    let wire = |rx: &mut tokio::sync::broadcast::Receiver<CoreEvent>| {
        let events: Vec<_> = std::iter::from_fn(|| rx.try_recv().ok()).collect();
        events.iter().filter_map(|e| e.to_wire()).map(|(name, _)| name.to_string()).collect::<Vec<_>>()
    };
    let m = core.create_memo(input("Idée", "x")).unwrap();
    assert_eq!(wire(&mut rx), ["steno://memos"], "create");
    core.update_memo(m.id, input("Idée 2", "y")).unwrap();
    assert_eq!(wire(&mut rx), ["steno://memos"], "update");
    core.set_memo_tags(m.id, &["recrutement".to_string()]).unwrap();
    assert_eq!(wire(&mut rx), ["steno://memos"], "tags");
    // A change that changes nothing tells nobody.
    core.update_memo(m.id, input("Idée 2", "y")).unwrap();
    core.update_memo(m.id, MemoInput::default()).unwrap();
    assert!(wire(&mut rx).is_empty(), "no-op update");
    core.delete_memo(m.id).unwrap();
    assert_eq!(wire(&mut rx), ["steno://memos"], "delete");
    // A refused change tells nobody.
    assert!(core.update_memo(m.id, input("Idée 3", "z")).is_err());
    assert!(wire(&mut rx).is_empty());
}

#[test]
fn project_changes_that_touch_notes_emit_steno_memos() {
    let core = core();
    let mut rx = core.subscribe();
    let wire = |rx: &mut tokio::sync::broadcast::Receiver<CoreEvent>| {
        let events: Vec<_> = std::iter::from_fn(|| rx.try_recv().ok()).collect();
        events.iter().filter_map(|e| e.to_wire()).map(|(name, _)| name.to_string()).collect::<Vec<_>>()
    };
    let hublot = project(&core, "Hublot", false);
    let nova = project(&core, "Nova", false);
    let atlas = project(&core, "Atlas", false);
    let cygne = project(&core, "Cygne", false);
    for p in [hublot, nova, atlas, cygne] {
        core.create_memo(MemoInput { project_id: Some(Some(p)), ..input("Idée", "x") }).unwrap();
    }
    wire(&mut rx);
    // Several notes changed: one bare event, the lists read again.
    let many = [MemosChanged::many()];

    core.set_project_settings(hublot, &ProjectSettings { confidential: true, ..Default::default() }).unwrap();
    assert_eq!(memo_events(&mut rx), many, "made confidential");
    // Saved again, or a project without a note made confidential: no note changed, no event.
    core.set_project_settings(hublot, &ProjectSettings { confidential: true, retention_days: Some(30), ..Default::default() }).unwrap();
    assert_eq!(memo_events(&mut rx), [], "saved again");
    let empty = project(&core, "Vide", false);
    core.set_project_settings(empty, &ProjectSettings { confidential: true, ..Default::default() }).unwrap();
    assert_eq!(memo_events(&mut rx), [], "a project without notes");
    core.merge_projects(nova, atlas).unwrap();
    assert_eq!(memo_events(&mut rx), many, "merged");
    core.delete_project(atlas, false).unwrap();
    assert_eq!(memo_events(&mut rx), many, "deleted");
    let out = core.delete_projects(&[cygne], false).unwrap();
    assert_eq!(out.deleted, [cygne]);
    assert_eq!(memo_events(&mut rx), many, "bulk deleted");
    // The notes are still there, without a project.
    let all = core.list_memos(&MemoFilter::default()).unwrap();
    assert_eq!(all.len(), 4);
    assert_eq!(all.iter().filter(|m| m.project_id.is_none()).count(), 3);
}

#[test]
fn update_leaves_absent_fields_alone() {
    let core = core();
    let p = project(&core, "Hublot", false);
    let m = core.create_memo(MemoInput { project_id: Some(Some(p)), ..input("Idée", "Trois écrans") }).unwrap();
    core.set_memo_tags(m.id, &["recrutement".to_string()]).unwrap();
    let after = core.update_memo(m.id, MemoInput { title: Some("Idée Nova".into()), ..Default::default() }).unwrap();
    assert_eq!((after.title.as_str(), core.memo(m.id).unwrap().body.as_str()), ("Idée Nova", "Trois écrans"));
    assert_eq!(after.project_id, Some(p));
    assert!(!after.confidential);
    assert_eq!(after.tags, ["recrutement"]);
    let after = core.update_memo(m.id, MemoInput { body: Some("Deux écrans".into()), ..Default::default() }).unwrap();
    assert_eq!((after.title.as_str(), core.memo(m.id).unwrap().body.as_str()), ("Idée Nova", "Deux écrans"));
}

#[test]
fn project_null_removes_the_project() {
    let core = core();
    let p = project(&core, "Hublot", false);
    let m = core.create_memo(MemoInput { project_id: Some(Some(p)), ..input("Idée", "x") }).unwrap();
    assert_eq!(m.project_id, Some(p));
    let m = core.update_memo(m.id, MemoInput { project_id: Some(None), ..Default::default() }).unwrap();
    assert_eq!(m.project_id, None);
}

#[test]
fn an_unknown_or_archived_project_is_refused_like_for_a_meeting() {
    let core = core();
    let archived = project(&core, "Ancien", false);
    core.db().set_project_archived(archived, true).unwrap();
    let m = core.create_memo(input("Idée", "x")).unwrap();
    for (project_id, expected) in [(999, "projet introuvable"), (archived, "ce projet est archivé")] {
        let err = core.create_memo(MemoInput { project_id: Some(Some(project_id)), ..input("Autre", "y") }).unwrap_err();
        assert_eq!(err.to_string(), expected, "create {project_id}");
        let err = core.update_memo(m.id, MemoInput { project_id: Some(Some(project_id)), ..Default::default() }).unwrap_err();
        assert_eq!(err.to_string(), expected, "update {project_id}");
    }
    // Nothing was left behind: only the first memo exists, still without a project.
    let all = core.list_memos(&MemoFilter::default()).unwrap();
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].project_id, None);
}

#[test]
fn a_change_refused_half_way_changes_nothing() {
    let core = core();
    let secret = project(&core, "Secret", true);
    let public = project(&core, "Public", false);
    let m = core.create_memo(MemoInput { project_id: Some(Some(secret)), ..input("Idée", "x") }).unwrap();
    assert!(m.confidential);
    // Out of the secret project while staying confidential, together with a new title: all applied.
    let moved = core
        .update_memo(
            m.id,
            MemoInput { title: Some("Autre".into()), project_id: Some(Some(public)), confidential: Some(true), ..Default::default() },
        )
        .unwrap();
    assert_eq!((moved.title.as_str(), moved.project_id, moved.confidential), ("Autre", Some(public), true));
    // Public inside a secret project is refused, and the new title is not kept.
    let m2 = core.create_memo(MemoInput { project_id: Some(Some(secret)), ..input("Idée 2", "x") }).unwrap();
    let err =
        core.update_memo(m2.id, MemoInput { title: Some("Nouveau".into()), confidential: Some(false), ..Default::default() }).unwrap_err();
    assert_eq!(err.to_string(), "le projet de cette note est confidentiel");
    assert_eq!(core.memo(m2.id).unwrap().title, "Idée 2");
}

#[test]
fn a_confidential_memo_moved_into_a_public_project_stays_confidential() {
    let core = core();
    let secret = project(&core, "Secret", true);
    let public = project(&core, "Public", false);
    let m = core.create_memo(MemoInput { project_id: Some(Some(secret)), ..input("Idée", "x") }).unwrap();
    assert!(m.confidential);
    let m = core.update_memo(m.id, MemoInput { project_id: Some(Some(public)), ..Default::default() }).unwrap();
    assert_eq!(m.project_id, Some(public));
    assert!(m.confidential);
    let m = core.update_memo(m.id, MemoInput { project_id: Some(None), ..Default::default() }).unwrap();
    assert!(m.confidential);
    // It becomes public only when the user says so.
    let m = core.update_memo(m.id, MemoInput { confidential: Some(false), ..Default::default() }).unwrap();
    assert!(!m.confidential);
}

#[test]
fn a_memo_filed_in_a_confidential_project_is_confidential() {
    let core = core();
    let secret = project(&core, "Secret", true);
    let m = core.create_memo(MemoInput { project_id: Some(Some(secret)), ..input("Idée", "x") }).unwrap();
    assert!(m.confidential);
    let m = core.create_memo(MemoInput { confidential: Some(true), ..input("Autre", "x") }).unwrap();
    assert!(m.confidential);
}

#[test]
fn a_change_moves_updated_at_and_a_non_change_does_not() {
    let core = core();
    let public = project(&core, "Public", false);
    let m = core.create_memo(input("Idée", "x")).unwrap();
    let old = "2026-01-01T00:00:00Z";
    for (what, change) in [
        ("title", MemoInput { title: Some("Idée 2".into()), ..Default::default() }),
        ("body", MemoInput { body: Some("y".into()), ..Default::default() }),
        ("confidential", MemoInput { confidential: Some(true), ..Default::default() }),
        ("project", MemoInput { project_id: Some(Some(public)), ..Default::default() }),
    ] {
        set_updated(&core, m.id, old);
        let after = core.update_memo(m.id, change).unwrap();
        assert_ne!(after.updated_at, old, "{what}");
    }
    // The same values again change nothing.
    set_updated(&core, m.id, old);
    let same = core.memo(m.id).unwrap();
    let after = core
        .update_memo(
            m.id,
            MemoInput { title: Some(same.title.clone()), body: Some(same.body.clone()), confidential: Some(true), ..Default::default() },
        )
        .unwrap();
    assert_eq!(after.updated_at, old);
    // Tags move it too.
    core.set_memo_tags(m.id, &["recrutement".to_string()]).unwrap();
    assert_ne!(core.memo(m.id).unwrap().updated_at, old);
}

#[test]
fn tags_are_checked_and_a_memo_has_at_most_thirty() {
    let core = core();
    let m = core.create_memo(input("Idée", "x")).unwrap();
    let saved = core.set_memo_tags(m.id, &["Recrutement".into(), "recrutement".into(), " #Budget ".into()]).unwrap();
    assert_eq!(saved, ["Budget", "Recrutement"]);
    let many: Vec<String> = (0..31).map(|i| format!("t{i}")).collect();
    let err = core.set_memo_tags(m.id, &many).unwrap_err().to_string();
    assert_eq!(err, "trop d'étiquettes sur une note (plus de 30)");
    assert!(core.set_memo_tags(m.id, &["é".repeat(41)]).is_err());
    assert!(core.set_memo_tags(999, &[]).is_err());
    assert_eq!(core.memo(m.id).unwrap().tags, ["Budget", "Recrutement"]);
}

#[test]
fn a_meeting_keeps_its_own_too_many_tags_message() {
    let many: Vec<String> = (0..31).map(|i| format!("t{i}")).collect();
    assert_eq!(crate::inbound::tags::checked(&many).unwrap_err().to_string(), "trop d'étiquettes sur une réunion (plus de 30)");
}

#[test]
fn delete_and_unknown_ids() {
    let core = core();
    let m = core.create_memo(input("Idée", "x")).unwrap();
    assert_eq!(core.delete_memo(m.id).unwrap(), MemoDeletion { trashed: true });
    assert_eq!(core.memo(m.id).unwrap_err().to_string(), "note introuvable");
    assert_eq!(core.delete_memo(m.id).unwrap_err().to_string(), "note introuvable");
    assert_eq!(core.update_memo(m.id, input("a", "b")).unwrap_err().to_string(), "note introuvable");
    // A note emptied by the editor is deleted outright: the caller offers no « Undo » (#1169).
    let blank = core.create_memo(input("Brouillon", "")).unwrap();
    core.update_memo(blank.id, input("  ", "\n")).unwrap();
    assert_eq!(core.delete_memo(blank.id).unwrap(), MemoDeletion { trashed: false });
    assert_eq!(core.list_trashed_memos(None, None).unwrap().total, 1);
    assert_eq!(core.restore_memo(blank.id).unwrap_err().to_string(), "note introuvable");
}

/// Moving a note to the trash keeps it for 30 days (backups stay until final deletion);
/// permanently deleting it, emptying the trash, or deleting an emptied blank note outdates the
/// backups so maintenance replaces them within a minute (#1150, #1169, D-018).
#[test]
fn deleting_a_note_outdates_the_backups() {
    let core = core();
    let m = core.create_memo(input("Idée Hublot", "Trois écrans")).unwrap();
    core.update_memo(m.id, input("Idée Hublot", "Quatre écrans")).unwrap();
    assert!(core.db().get_runtime("backups_outdated").unwrap().is_none(), "writing a note leaves the backups");
    assert!(core.delete_memo(m.id + 100).is_err());
    assert!(core.db().get_runtime("backups_outdated").unwrap().is_none(), "an unknown note leaves them");
    core.delete_memo(m.id).unwrap();
    assert!(core.db().get_runtime("backups_outdated").unwrap().is_none(), "moving to trash keeps backups until final removal");
    core.permanently_delete_memo(m.id).unwrap();
    assert!(core.db().get_runtime("backups_outdated").unwrap().is_some(), "permanent deletion marks backups outdated");

    // Emptying the trash also outdates backups.
    core.db().delete_runtime("backups_outdated").unwrap();
    let m2 = core.create_memo(input("Brouillon", "À effacer")).unwrap();
    core.delete_memo(m2.id).unwrap();
    assert_eq!(core.empty_memo_trash().unwrap(), 1);
    assert!(core.db().get_runtime("backups_outdated").unwrap().is_some(), "empty trash marks backups outdated");
}

#[test]
fn list_memos_filters() {
    let core = core();
    let p = project(&core, "Hublot", false);
    core.create_memo(MemoInput { project_id: Some(Some(p)), ..input("Idée Hublot", "Trois écrans") }).unwrap();
    core.create_memo(input("Courses", "Pain")).unwrap();
    let f = |f: MemoFilter| core.list_memos(&f).unwrap().into_iter().map(|m| m.title).collect::<Vec<_>>();
    assert_eq!(f(MemoFilter { project_id: Some(p), ..Default::default() }), ["Idée Hublot"]);
    assert_eq!(f(MemoFilter { no_project: true, ..Default::default() }), ["Courses"]);
    assert_eq!(f(MemoFilter { query: Some("écrans".into()), ..Default::default() }), ["Idée Hublot"]);
}

/// `list_memos` (deprecated, every body) gives 50 notes by default and 200 at most (#1147).
#[test]
fn list_memos_is_limited_by_default() {
    let core = core();
    for n in 0..205 {
        core.create_memo(input(&format!("Note {n}"), "Texte")).unwrap();
    }
    let count = |limit: Option<i64>| core.list_memos(&MemoFilter { limit, ..Default::default() }).unwrap().len();
    assert_eq!(count(None), 50);
    assert_eq!(count(Some(3)), 3);
    assert_eq!(count(Some(0)), 1);
    assert_eq!(count(Some(1000)), 200);
    assert_eq!(core.list_memos(&MemoFilter::default()).unwrap()[0].title, "Note 204", "most recently changed first");
}

#[test]
fn the_search_finds_memos_by_title_and_body() {
    let core = core();
    let nova = project(&core, "Nova", false);
    let secret = project(&core, "Hublot", true);
    let a = core.create_memo(MemoInput { project_id: Some(Some(nova)), ..input("Budget Nova", "Trois écrans") }).unwrap();
    core.set_memo_tags(a.id, &["Idée".to_string()]).unwrap();
    let b = core.create_memo(MemoInput { project_id: Some(Some(secret)), ..input("", "Le budget du hublot") }).unwrap();
    core.create_memo(input("Courses", "Du pain")).unwrap();
    set_updated(&core, a.id, "2026-12-01T10:00:00+01:00");

    let hits = core.db().search("budget", 100).unwrap();
    let memos: Vec<_> = hits.iter().filter(|h| h.kind == "memo").collect();
    assert_eq!(memos.len(), 2, "{hits:?}");
    let by_title = memos.iter().find(|h| h.memo_id == Some(a.id)).unwrap();
    assert_eq!(
        (by_title.meeting_id.as_str(), by_title.title.as_deref(), by_title.ts.clone(), by_title.segment_id),
        ("", Some("Budget Nova"), None, None)
    );
    assert_eq!(by_title.started_at, "2026-12-01T10:00:00+01:00");
    // Confidential memos are the user's own: found. An empty title is `None`.
    let by_body = memos.iter().find(|h| h.memo_id == Some(b.id)).unwrap();
    assert_eq!(by_body.title, None);
    assert!(by_body.snippet.contains("budget"), "{}", by_body.snippet);
    // Diacritics and prefixes, as for the other kinds.
    assert_eq!(core.db().search("ecran", 100).unwrap().iter().filter(|h| h.kind == "memo").count(), 1);

    let in_nova = core.db().search_in("budget", 100, Some(nova)).unwrap();
    assert_eq!(in_nova.iter().filter(|h| h.kind == "memo").map(|h| h.memo_id).collect::<Vec<_>>(), vec![Some(a.id)]);
    let tagged = core.db().search_filtered("budget", 100, None, Some("#idée")).unwrap();
    assert_eq!(tagged.iter().filter(|h| h.kind == "memo").map(|h| h.memo_id).collect::<Vec<_>>(), vec![Some(a.id)]);
    assert!(core.db().search_filtered("budget", 100, None, Some("autre")).unwrap().iter().all(|h| h.kind != "memo"));
    // The limit applies per kind.
    assert_eq!(core.db().search("budget", 1).unwrap().iter().filter(|h| h.kind == "memo").count(), 1);
    // A deleted memo is not found any more.
    core.delete_memo(a.id).unwrap();
    assert_eq!(core.db().search("budget", 100).unwrap().iter().filter(|h| h.kind == "memo").count(), 1);
}

#[test]
fn memos_never_reach_the_agent_or_mcp_searches() {
    let core = core();
    core.create_memo(input("Budget Nova", "Trois écrans pour le budget")).unwrap();
    let p = project(&core, "Hublot", true);
    core.create_memo(MemoInput { project_id: Some(Some(p)), ..input("Budget Hublot", "") }).unwrap();
    let db = core.db();
    assert!(db.search("budget", 50).unwrap().iter().any(|h| h.kind == "memo"));
    assert!(db.search_public("budget", 50).unwrap().iter().all(|h| h.kind != "memo"));
    assert!(db.search_public_in("budget", 50, Some(p)).unwrap().iter().all(|h| h.kind != "memo"));
    assert!(db.search_public_filtered("budget", 50, None, None).unwrap().iter().all(|h| h.kind != "memo"));
    assert!(db.search_relevant("quel budget pour les écrans", 50).unwrap().iter().all(|h| h.kind != "memo"));
    assert!(db.search_relevant_in("quel budget pour les écrans", 50, RequestScope::AllMeetings).unwrap().iter().all(|h| h.kind != "memo"));
}

#[test]
fn fts_syntax_in_the_query_does_not_fail() {
    let core = core();
    let m = core.create_memo(input("Titre hublot Nova", "Le budget Q3-Q4 de nova")).unwrap();
    for q in ["\"budget", "Q3-Q4", "nova*", "titre: hublot", "(nova", "budget \"nova\" -nova*", "- budget", "'budget'"] {
        let hits = core.db().search(q, 100).unwrap_or_else(|e| panic!("{q:?}: {e}"));
        assert!(hits.iter().any(|h| h.memo_id == Some(m.id)), "{q:?} should find the note: {hits:?}");
        assert!(core.db().search_public(q, 100).is_ok(), "{q:?}");
        let listed = core.list_memos(&MemoFilter { query: Some(q.into()), ..Default::default() }).unwrap();
        assert_eq!(listed.len(), 1, "{q:?}");
    }
    // Operators read as plain words: they must be there too, and are never an FTS5 error.
    for q in ["NEAR(budget nova)", "budget OR nova", "budget AND NOT nova"] {
        assert!(core.db().search(q, 100).is_ok(), "{q:?}");
    }
    // Nothing to look for: no hit, no error.
    for q in ["", "\"", "(*)", ":-"] {
        assert!(core.db().search(q, 100).unwrap().is_empty(), "{q:?}");
    }
}

#[test]
fn summaries_page_by_50_by_default_and_200_at_most() {
    let core = core();
    for n in 0..259 {
        core.create_memo(input(&format!("Note {n}"), "x")).unwrap();
    }
    let linked = core.create_memo(input("Suivi", "x\n[Suite](steno:meeting/m1)")).unwrap();
    let page = core.list_memo_summaries(&MemoFilter::default()).unwrap();
    assert_eq!(page.memos.len(), 50);
    assert_eq!(page.total, 260);
    let last = page.memos.last().unwrap();
    assert_eq!(page.next, Some(MemoCursor { updated_at: last.updated_at.clone(), id: last.id, key: None }));
    let wide = core.list_memo_summaries(&MemoFilter { limit: Some(500), ..Default::default() }).unwrap();
    assert_eq!((wide.memos.len(), wide.total), (200, 260));
    assert!(wide.next.is_some());
    // Below 1 reads as 1.
    assert_eq!(core.list_memo_summaries(&MemoFilter { limit: Some(0), ..Default::default() }).unwrap().memos.len(), 1);
    let s = wide.memos.iter().find(|m| m.id == linked.id).unwrap();
    assert_eq!((s.first_line.as_str(), s.excerpt.as_str()), ("x", "Suite"));
    // The last page has no next one.
    let rest = core.list_memo_summaries(&MemoFilter { limit: Some(200), after: wide.next.clone(), ..Default::default() }).unwrap();
    assert_eq!((rest.memos.len(), rest.next), (60, None));
}

#[test]
fn a_ranked_search_puts_the_best_match_first_and_stops_at_200() {
    let core = core();
    let best = core.create_memo(input("Brindille", "brindille, encore brindille")).unwrap();
    let other = core.create_memo(input("Atelier", "une brindille")).unwrap();
    let third = core.create_memo(input("Budget", "rien à voir, puis brindille au bout d'une longue phrase sans rapport")).unwrap();
    set_updated(&core, best.id, "2026-12-01T09:00:00Z");
    set_updated(&core, other.id, "2026-12-02T09:00:00Z");
    set_updated(&core, third.id, "2026-12-03T09:00:00Z");
    let ranked = |f: MemoFilter| core.list_memo_summaries(&MemoFilter { ranked: true, ..f }).unwrap();
    let page = ranked(MemoFilter { query: Some("brindille".into()), ..Default::default() });
    assert_eq!(page.memos.first().map(|m| m.id), Some(best.id), "the oldest is the best match");
    assert_eq!((page.memos.len(), page.total, page.next), (3, 3, None));
    // Not ranked: most recently changed first.
    let recent = core.list_memo_summaries(&MemoFilter { query: Some("brindille".into()), ..Default::default() }).unwrap();
    assert_eq!(recent.memos.iter().map(|m| m.id).collect::<Vec<_>>(), [third.id, other.id, best.id]);

    for n in 0..247 {
        core.create_memo(input(&format!("Copeau {n}"), "brindille")).unwrap();
    }
    let page = ranked(MemoFilter { query: Some("brindille".into()), limit: Some(50), ..Default::default() });
    assert_eq!((page.memos.len(), page.total, page.next), (200, 250, None));
}

/// A ranked search runs one full-text match for its page and its total (#1111): it gives exactly
/// what the page query and the count gave, order, summaries and total, with every filter, broad
/// prefixes, confidential notes and projects included.
#[test]
fn a_ranked_search_gives_the_page_and_total_of_two_queries() {
    let core = core();
    let open = project(&core, "Hublot", false);
    let secret = project(&core, "Cygne", true);
    let words = ["brindille", "nouvelle", "notre", "noyau", "budget", "recette", "nombre", "atelier"];
    for n in 0..300usize {
        let body = format!(
            "Point {n} : {} {} {}\nsuite {}",
            words[n % words.len()],
            words[(n * 3) % words.len()],
            words[(n * 5 + 1) % words.len()],
            words[(n * 7 + 2) % words.len()].repeat(1 + n % 3)
        );
        let project_id = match n % 5 {
            0 => Some(open),
            1 => Some(secret),
            _ => None,
        };
        let title = if n % 4 == 0 { String::new() } else { format!("Note {n}") };
        let memo =
            core.create_memo(MemoInput { project_id: Some(project_id), confidential: Some(n % 7 == 0), ..input(&title, &body) }).unwrap();
        if n % 3 == 0 {
            core.set_memo_tags(memo.id, &["suivi".into()]).unwrap();
        }
        // Equal updated_at for some, so ties are broken by id as well.
        set_updated(&core, memo.id, &format!("2026-12-{:02}T09:00:00Z", 1 + n % 20));
    }
    let filters = [
        MemoFilter::default(),
        MemoFilter { project_id: Some(open), ..Default::default() },
        MemoFilter { no_project: true, ..Default::default() },
        MemoFilter { public_only: true, ..Default::default() },
        MemoFilter { tag: Some("Suivi".into()), ..Default::default() },
        MemoFilter { created_from: Some("2000-01-01T00:00:00Z".into()), ..Default::default() },
    ];
    for q in ["n", "no", "brindille", "point 4", "budget recette", "zzz", "!!"] {
        for f in &filters {
            let f = MemoFilter { query: Some(q.into()), ranked: true, ..f.clone() };
            let page = core.list_memo_summaries(&f).unwrap();
            let expected = core.db().list_memo_summaries(&MemoFilter { limit: Some(200), ..f.clone() }).unwrap();
            assert_eq!(page.memos, expected, "{q} {f:?}");
            assert_eq!(page.total, core.db().count_memos(&f).unwrap(), "{q} {f:?}");
            assert_eq!(page.next, None);
        }
    }
    let broad = core.list_memo_summaries(&MemoFilter { query: Some("n".into()), ranked: true, ..Default::default() }).unwrap();
    assert_eq!((broad.memos.len(), broad.total), (200, 300));
}

#[test]
fn an_invalid_created_from_is_refused() {
    let core = core();
    let err = core.list_memo_summaries(&MemoFilter { created_from: Some("hier".into()), ..Default::default() }).unwrap_err().to_string();
    assert!(err.contains("createdFrom"), "{err}");
    assert_eq!(crate::i18n_messages::localize("en", &err), "invalid argument “createdFrom”: RFC 3339 date expected");
    assert!(core.list_memo_summaries(&MemoFilter { created_from: Some("2026-12-17T00:00:00+01:00".into()), ..Default::default() }).is_ok());
}

/// The `steno://memos` payloads sent since the last call.
fn memo_events(rx: &mut tokio::sync::broadcast::Receiver<CoreEvent>) -> Vec<MemosChanged> {
    std::iter::from_fn(|| rx.try_recv().ok())
        .filter_map(|e| match e {
            CoreEvent::Memos(c) => Some(c),
            _ => None,
        })
        .collect()
}

#[test]
fn each_write_says_what_changed() {
    let core = core();
    let mut rx = core.subscribe();
    let m = core.create_memo(input("Idée Hublot", "Trois écrans")).unwrap();
    let events = memo_events(&mut rx);
    assert_eq!(events.len(), 1, "create: {events:?}");
    assert_eq!((events[0].id, events[0].change), (Some(m.id), MemoChangeKind::Body));
    let created = events[0].memo.clone().unwrap();
    assert_eq!((created.id, created.first_line.as_str()), (m.id, "Trois écrans"));

    let up = core.update_memo(m.id, MemoInput { title: Some("Idée Nova".into()), ..Default::default() }).unwrap();
    let events = memo_events(&mut rx);
    assert_eq!(events, [MemosChanged::one(up.clone(), MemoChangeKind::Meta)], "title only");
    assert_eq!(up.title, "Idée Nova");

    let up = core.update_memo(m.id, MemoInput { body: Some("Deux salles".into()), ..Default::default() }).unwrap();
    assert_eq!(memo_events(&mut rx), [MemosChanged::one(up.clone(), MemoChangeKind::Body)], "body");
    assert_eq!(up.first_line, "Deux salles");

    core.set_memo_tags(m.id, &["Budget".to_string()]).unwrap();
    let events = memo_events(&mut rx);
    assert_eq!(events.len(), 1, "tags: {events:?}");
    assert_eq!(events[0].change, MemoChangeKind::Meta);
    assert_eq!(events[0].memo.as_ref().map(|s| s.tags.clone()), Some(vec!["Budget".to_string()]));

    // The writer's id comes back with its change, in the same second as another writer's (#1125).
    let mine = core.update_memo_as(m.id, MemoInput { body: Some("Trois salles".into()), ..Default::default() }, None, Some(41)).unwrap();
    let theirs = core.update_memo(m.id, MemoInput { body: Some("Deux salles".into()), ..Default::default() }).unwrap();
    assert_eq!(
        memo_events(&mut rx),
        [
            MemosChanged { write_id: Some(41), ..MemosChanged::one(mine, MemoChangeKind::Body) },
            MemosChanged::one(theirs, MemoChangeKind::Body)
        ]
    );
    let wire =
        CoreEvent::Memos(MemosChanged { write_id: Some(41), ..MemosChanged::one(up.clone(), MemoChangeKind::Body) }).to_wire().unwrap().1;
    assert_eq!(wire["write_id"], 41);

    // The editor that creates a note knows its write too (#1155); a creation without one says none.
    let created = core.create_memo_as(MemoInput { body: Some("Une salle".into()), ..Default::default() }, Some(42)).unwrap();
    let events = memo_events(&mut rx);
    assert_eq!(events.len(), 1, "{events:?}");
    assert_eq!((events[0].id, events[0].change, events[0].write_id), (Some(created.id), MemoChangeKind::Body, Some(42)));
    core.create_memo(MemoInput { body: Some("Une autre".into()), ..Default::default() }).unwrap();
    assert_eq!(memo_events(&mut rx).iter().map(|e| e.write_id).collect::<Vec<_>>(), [None]);

    // An update that changes nothing says nothing.
    core.update_memo(m.id, MemoInput { title: Some("Idée Nova".into()), body: Some("Deux salles".into()), ..Default::default() }).unwrap();
    core.update_memo(m.id, MemoInput::default()).unwrap();
    assert!(memo_events(&mut rx).is_empty(), "no-op update");

    core.delete_memo(m.id).unwrap();
    assert_eq!(
        memo_events(&mut rx),
        [MemosChanged { id: Some(m.id), change: MemoChangeKind::Deleted, memo: None, write_id: None, links_changed: false }]
    );
}

#[test]
fn a_save_that_flags_other_notes_also_says_many() {
    let core = core();
    let secret = core.create_memo(MemoInput { confidential: Some(true), ..input("Salaires", "Grille 2027") }).unwrap();
    let b = core.create_memo(input("Plan", "Trois écrans")).unwrap();
    let a = core.create_memo(input("Suivi", &format!("Voir [Plan](steno:note/{})", b.id))).unwrap();
    assert!(!core.memo(a.id).unwrap().confidential);
    let mut rx = core.subscribe();
    let up = core
        .update_memo(b.id, MemoInput { body: Some(format!("Voir [Salaires](steno:note/{})", secret.id)), ..Default::default() })
        .unwrap();
    assert!(up.confidential && core.memo(a.id).unwrap().confidential);
    assert_eq!(
        memo_events(&mut rx),
        [MemosChanged { links_changed: true, ..MemosChanged::one(up, MemoChangeKind::Body) }, MemosChanged::many()]
    );
}

/// `links_changed` says when what a note cites changed (#1094): a « Cité dans » list reads again
/// then, never at a save that only changes the text around the references.
#[test]
fn a_write_says_when_what_the_note_cites_changed() {
    let core = core();
    let target = core.create_memo(input("Plan", "Trois écrans")).unwrap();
    let mut rx = core.subscribe();
    let links_changed =
        |rx: &mut tokio::sync::broadcast::Receiver<CoreEvent>| -> Vec<bool> { memo_events(rx).iter().map(|e| e.links_changed).collect() };
    let cite = format!("[Plan](steno:note/{})", target.id);
    let m = core.create_memo(input("Suivi", &format!("Voir {cite}"))).unwrap();
    assert_eq!(links_changed(&mut rx), [true], "a new note that cites");
    core.create_memo(input("Autre", "Rien")).unwrap();
    assert_eq!(links_changed(&mut rx), [false], "a new note that cites nothing");
    core.update_memo(m.id, MemoInput { body: Some(format!("Revoir {cite} demain")), ..Default::default() }).unwrap();
    assert_eq!(links_changed(&mut rx), [false], "the text around the reference");
    core.update_memo(m.id, MemoInput { title: Some("Suivi 2".into()), ..Default::default() }).unwrap();
    assert_eq!(links_changed(&mut rx), [false], "the title");
    core.update_memo(m.id, MemoInput { body: Some(format!("{cite} et [Cygne](steno:project/7)")), ..Default::default() }).unwrap();
    assert_eq!(links_changed(&mut rx), [true], "a reference added");
    core.update_memo(m.id, MemoInput { body: Some("Plus rien".into()), ..Default::default() }).unwrap();
    assert_eq!(links_changed(&mut rx), [true], "references removed");
    core.set_memo_tags(m.id, &["Budget".to_string()]).unwrap();
    assert_eq!(links_changed(&mut rx), [false], "tags");
}

#[test]
fn a_new_note_that_flags_other_notes_also_says_many() {
    let core = core();
    // A note that cites the id the note after it will get (typed ahead).
    let first = core.create_memo(input("Brouillon", "x")).unwrap().id;
    let next = first + 2;
    let citer = core.create_memo(input("Suivi", &format!("Voir [Plan](steno:note/{next})"))).unwrap();
    assert_eq!(citer.id, first + 1);
    let mut rx = core.subscribe();
    let secret = core.create_memo(MemoInput { confidential: Some(true), ..input("Salaires", "Grille 2027") }).unwrap();
    assert_eq!(secret.id, next);
    assert!(core.memo(citer.id).unwrap().confidential);
    let events = memo_events(&mut rx);
    assert_eq!(events.len(), 2, "{events:?}");
    assert_eq!((events[0].id, events[0].change), (Some(secret.id), MemoChangeKind::Body));
    assert_eq!(events[1], MemosChanged::many());
}

/// A planned meeting never takes an id a note still cites: the citation keeps pointing at nothing,
/// and the note is not flagged by a meeting it never meant. A project created already confidential
/// flags the notes that cited its id ahead (`links::spread`): the lists are told, as for any change
/// to several notes. Nothing is said when no note was flagged.
#[test]
fn a_planned_meeting_avoids_a_cited_id_and_a_confidential_project_says_many() {
    let core = core();
    let mut s = core.settings();
    s.privacy.excluded_titles = vec!["salaires".into()];
    core.save_settings(s).unwrap();
    // The id a planned meeting gets: its local start, then its title.
    let at = "2027-01-04T09:00:00Z";
    let local = at.parse::<jiff::Timestamp>().unwrap().to_zoned_datetime(jiff::tz::TimeZone::system());
    let meeting = format!("{}-salaires-2027", local.strftime("%Y-%m-%d-%H%M"));
    let citer = core.create_memo(input("Suivi", &format!("Voir [la grille](steno:action/{meeting}/1)"))).unwrap();
    let mut rx = core.subscribe();
    let planned = core.plan_meeting("Salaires 2027", at, None).unwrap();
    assert_eq!((planned.id, planned.confidential), (format!("{meeting}-2"), true));
    assert!(!core.memo(citer.id).unwrap().confidential);
    assert!(memo_events(&mut rx).is_empty(), "the cited id was not taken");
    core.plan_meeting("Salaires 2028", "2028-01-04T09:00:00Z", None).unwrap();
    assert!(memo_events(&mut rx).is_empty(), "a confidential meeting no note cites");

    // A project: a note cites the id the next one will get.
    let next = project(&core, "Hublot", false) + 1;
    let citer = core.create_memo(input("Plan", &format!("Voir [Cygne](steno:project/{next})"))).unwrap();
    memo_events(&mut rx);
    let cygne = core.import_project("name = \"Cygne\"\nconfidential = true\n").unwrap().project;
    assert_eq!((cygne.id, cygne.confidential), (next, true));
    assert!(core.memo(citer.id).unwrap().confidential);
    assert_eq!(memo_events(&mut rx), [MemosChanged::many()], "a confidential project that flags a note");
    core.import_project("name = \"Atlas\"\nconfidential = true\n").unwrap();
    assert!(memo_events(&mut rx).is_empty(), "a confidential project no note cites");
}

fn revision(core: &Core, id: i64) -> i64 {
    core.memo(id).unwrap().revision
}

/// Every write that changes a note's title, body, project, confidentiality or tags raises its
/// revision, and a call that writes nothing leaves it (#1152).
#[test]
fn each_kind_of_write_raises_the_revision() {
    let core = core();
    let m = core.create_memo(input("Idée", "Trois écrans")).unwrap();
    assert_eq!(m.revision, 1);
    let hublot = project(&core, "Hublot", false);
    let steps: Vec<(&str, MemoInput)> = vec![
        ("title", MemoInput { title: Some("Idée Nova".into()), ..Default::default() }),
        ("body", MemoInput { body: Some("Deux salles".into()), ..Default::default() }),
        ("project", MemoInput { project_id: Some(Some(hublot)), ..Default::default() }),
        ("out of the project", MemoInput { project_id: Some(None), ..Default::default() }),
        ("confidential", MemoInput { confidential: Some(true), ..Default::default() }),
        ("public", MemoInput { confidential: Some(false), ..Default::default() }),
    ];
    let mut expected = 1;
    for (what, change) in steps {
        let summary = core.update_memo(m.id, change).unwrap();
        expected += 1;
        assert_eq!((summary.revision, revision(&core, m.id)), (expected, expected), "{what}");
    }
    // The same values again: nothing written, the revision stays.
    let same =
        core.update_memo(m.id, MemoInput { title: Some("Idée Nova".into()), body: Some("Deux salles".into()), ..Default::default() });
    assert_eq!(same.unwrap().revision, expected, "same text");
    // Several fields in one call, a confidential project among them: one step.
    let secret = project(&core, "Cygne", true);
    let all =
        MemoInput { title: Some("Plan".into()), body: Some("Une salle".into()), project_id: Some(Some(secret)), ..Default::default() };
    let summary = core.update_memo(m.id, all).unwrap();
    expected += 1;
    assert_eq!((summary.revision, summary.confidential), (expected, true), "one call");
    core.set_memo_tags(m.id, &["Budget".to_string()]).unwrap();
    expected += 1;
    assert_eq!(revision(&core, m.id), expected, "tags");
    // A new note starts at 1, whatever the others'.
    assert_eq!(core.create_memo(input("Autre", "")).unwrap().revision, 1);
}

/// Writes that change notes other than the one written raise their revisions too: a note made
/// confidential by what it cites, a project made confidential, merged or deleted.
#[test]
fn writes_to_other_notes_raise_their_revisions() {
    let core = core();
    let cited = core.create_memo(input("Cité", "x")).unwrap();
    let citer = core.create_memo(input("Suivi", &format!("Voir [la note](steno:note/{})", cited.id))).unwrap();
    // The cited note made confidential: its citer is flagged with it.
    core.update_memo(cited.id, MemoInput { confidential: Some(true), ..Default::default() }).unwrap();
    assert_eq!((revision(&core, cited.id), revision(&core, citer.id)), (2, 2), "spread");

    // A meeting made confidential flags the notes citing it.
    core.db()
        .insert_meeting(&Meeting {
            id: "m-cygne".into(),
            title: Some("Point Cygne".into()),
            title_source: Some("user".into()),
            started_at: "2026-03-12T10:00:00+01:00".into(),
            ended_at: None,
            status: "done".into(),
            confidential: false,
            agent_provider: None,
            agent_session_id: None,
            correlation: None,
            call_app: None,
            project_id: None,
        })
        .unwrap();
    let on_meeting = core.create_memo(input("Compte rendu", "Voir [le point](steno:meeting/m-cygne)")).unwrap();
    core.set_confidential("m-cygne", true).unwrap();
    assert_eq!(revision(&core, on_meeting.id), 2, "meeting made confidential");

    let hublot = project(&core, "Hublot", false);
    let nova = project(&core, "Nova", false);
    let filed = core.create_memo(MemoInput { project_id: Some(Some(hublot)), ..input("Rangée", "x") }).unwrap();
    let other = core.create_memo(MemoInput { project_id: Some(Some(nova)), ..input("Autre", "x") }).unwrap();
    core.set_project_settings(hublot, &ProjectSettings { confidential: true, ..Default::default() }).unwrap();
    assert_eq!(revision(&core, filed.id), 2, "project made confidential");
    // Saved again: no note changed.
    core.set_project_settings(hublot, &ProjectSettings { confidential: true, retention_days: Some(30), ..Default::default() }).unwrap();
    assert_eq!(revision(&core, filed.id), 2, "saved again");
    core.merge_projects(nova, hublot).unwrap();
    assert_eq!((revision(&core, other.id), core.memo(other.id).unwrap().project_id), (2, Some(hublot)), "merged");
    core.delete_project(hublot, false).unwrap();
    assert_eq!((revision(&core, other.id), core.memo(other.id).unwrap().project_id), (3, None), "project deleted");
    assert_eq!(revision(&core, filed.id), 3, "project deleted");
}

/// A change made on an older revision than the note's is refused with `MemoConflict`, translated
/// and recognisable by its code, and changes nothing: neither the note nor its revision, and no
/// event is sent (#1152).
#[tokio::test]
async fn a_change_on_an_older_revision_is_refused_and_changes_nothing() {
    use crate::api::{ApiError, dispatch};
    let core = core();
    let m = core.create_memo(input("Idée", "Trois écrans")).unwrap();
    let mine = MemoInput { body: Some("Ma version".into()), ..Default::default() };
    let up = core.update_memo_as(m.id, mine.clone(), Some(1), Some(7)).unwrap();
    assert_eq!(up.revision, 2);
    let mut rx = core.subscribe();
    let theirs = MemoInput { title: Some("Leur titre".into()), body: Some("Leur version".into()), ..Default::default() };
    let err = core.update_memo_as(m.id, theirs, Some(1), Some(8)).unwrap_err();
    assert!(super::MemoConflict::find(&err), "{err:#}");
    assert_eq!(err.to_string(), "cette note a été modifiée ailleurs");
    assert_eq!(crate::i18n_messages::localize("en", &err.to_string()), "this note was changed elsewhere");
    let stored = core.memo(m.id).unwrap();
    assert_eq!((stored.title.as_str(), stored.body.as_str(), stored.revision), ("Idée", "Ma version", 2));
    assert!(memo_events(&mut rx).is_empty());
    // A project move or a confidential switch on an older revision is refused the same way.
    let hublot = project(&core, "Hublot", false);
    assert!(core.update_memo_as(m.id, MemoInput { project_id: Some(Some(hublot)), ..Default::default() }, Some(1), None).is_err());
    assert_eq!(core.memo(m.id).unwrap().project_id, None);

    // Through the API: the code the interface recognises, next to the message.
    let args = serde_json::json!({ "id": m.id, "body": "Encore", "baseRevision": 1 });
    let err = dispatch(&core, "update_memo", args).await.unwrap_err();
    assert_eq!(err, ApiError::MemoConflict("cette note a été modifiée ailleurs".into()));
    assert_eq!(err.code(), Some("memo_conflict"));
    // On the stored revision, the change goes through.
    let ok = dispatch(&core, "update_memo", serde_json::json!({ "id": m.id, "body": "Encore", "baseRevision": 2 })).await.unwrap();
    assert_eq!(ok["revision"], 3);
    assert_eq!(core.memo(m.id).unwrap().body, "Encore");
}

/// Without a base revision, a change is written whatever the note's revision, as before (the CLI,
/// `steno mcp` tests and older clients); an unknown note is still « note introuvable ».
#[test]
fn without_a_base_revision_a_change_is_written_as_before() {
    let core = core();
    let m = core.create_memo(input("Idée", "Trois écrans")).unwrap();
    core.update_memo(m.id, MemoInput { body: Some("Ailleurs".into()), ..Default::default() }).unwrap();
    let up = core.update_memo(m.id, MemoInput { body: Some("Ici".into()), ..Default::default() }).unwrap();
    assert_eq!(up.revision, 3);
    assert_eq!(core.memo(m.id).unwrap().body, "Ici");
    let err = core.update_memo_as(m.id + 100, MemoInput { body: Some("x".into()), ..Default::default() }, Some(1), None).unwrap_err();
    assert_eq!(err.to_string(), "note introuvable");
}

/// The revision comes with the note everywhere the interface reads it: the note, the lists, a
/// search, and the `steno://memos` of a change.
#[test]
fn the_revision_comes_with_the_note_its_summaries_and_its_events() {
    let core = core();
    let m = core.create_memo(input("Lanternes", "Compter les lanternes")).unwrap();
    let mut rx = core.subscribe();
    let up = core.update_memo(m.id, MemoInput { body: Some("Compter les lanternes du phare".into()), ..Default::default() }).unwrap();
    assert_eq!(up.revision, 2);
    assert_eq!(memo_events(&mut rx)[0].memo.as_ref().map(|s| s.revision), Some(2));
    assert_eq!(core.list_memos(&MemoFilter::default()).unwrap()[0].revision, 2);
    assert_eq!(core.list_memo_summaries(&MemoFilter::default()).unwrap().memos[0].revision, 2);
    let ranked = MemoFilter { query: Some("phare".into()), ranked: true, ..Default::default() };
    let page = core.list_memo_summaries(&ranked).unwrap();
    assert_eq!((page.memos[0].revision, page.total), (2, 1));
    core.set_memo_tags(m.id, &["Phare".to_string()]).unwrap();
    assert_eq!(memo_events(&mut rx)[0].memo.as_ref().map(|s| s.revision), Some(3));
}

/// Pinning, sort orders (`created`, `title` with keyset cursors) and duplicating notes (#1171).
#[test]
fn pin_sort_and_duplicate_memos() {
    let core = core();
    let proj = project(&core, "Phare", false);
    let a = core.create_memo(MemoInput { project_id: Some(Some(proj)), ..input("Zèbre", "Corps Z") }).unwrap();
    let b = core.create_memo(MemoInput { project_id: Some(Some(proj)), ..input("Alpha", "Corps A") }).unwrap();
    let c = core.create_memo(MemoInput { project_id: Some(Some(proj)), ..input("Éclair", "Corps E") }).unwrap();
    core.set_memo_tags(a.id, &["priorité".into()]).unwrap();

    // Explicit created_at / updated_at ordering: created a < b < c, updated b < c < a.
    core.db()
        .with(|conn| {
            conn.execute(
                "UPDATE memos SET created_at=?2, updated_at=?3 WHERE id=?1",
                rusqlite::params![a.id, "2026-12-01T10:00:00Z", "2026-12-03T10:00:00Z"],
            )?;
            conn.execute(
                "UPDATE memos SET created_at=?2, updated_at=?3 WHERE id=?1",
                rusqlite::params![b.id, "2026-12-02T10:00:00Z", "2026-12-01T10:00:00Z"],
            )?;
            conn.execute(
                "UPDATE memos SET created_at=?2, updated_at=?3 WHERE id=?1",
                rusqlite::params![c.id, "2026-12-03T10:00:00Z", "2026-12-02T10:00:00Z"],
            )?;
            Ok(())
        })
        .unwrap();

    // Sort by title (accent-folded alphabetical: Alpha, Éclair, Zèbre) with cursor paging (limit 2 + next).
    let p1 = core.list_memo_summaries(&MemoFilter { sort: Some(MemoSort::Title), limit: Some(2), ..Default::default() }).unwrap();
    assert_eq!(p1.memos.iter().map(|m| m.id).collect::<Vec<_>>(), vec![b.id, c.id]);
    assert!(p1.next.is_some());
    let p2 = core
        .list_memo_summaries(&MemoFilter { sort: Some(MemoSort::Title), limit: Some(2), after: p1.next, ..Default::default() })
        .unwrap();
    assert_eq!(p2.memos.iter().map(|m| m.id).collect::<Vec<_>>(), vec![a.id]);
    assert!(p2.next.is_none());

    // Sort by created (newest first: c, b, a) with cursor paging.
    let c1 = core.list_memo_summaries(&MemoFilter { sort: Some(MemoSort::Created), limit: Some(2), ..Default::default() }).unwrap();
    assert_eq!(c1.memos.iter().map(|m| m.id).collect::<Vec<_>>(), vec![c.id, b.id]);
    let c2 = core
        .list_memo_summaries(&MemoFilter { sort: Some(MemoSort::Created), limit: Some(2), after: c1.next, ..Default::default() })
        .unwrap();
    assert_eq!(c2.memos.iter().map(|m| m.id).collect::<Vec<_>>(), vec![a.id]);

    // Pinning keeps pin order on the first page and never duplicates pinned notes onto later pages.
    core.set_memo_pinned(b.id, true).unwrap();
    core.db().with(|conn| conn.execute("UPDATE memos SET pinned_at='2026-12-10T09:00:00Z' WHERE id=?1", [b.id])).unwrap();
    core.set_memo_pinned(a.id, true).unwrap();
    core.db().with(|conn| conn.execute("UPDATE memos SET pinned_at='2026-12-10T10:00:00Z' WHERE id=?1", [a.id])).unwrap();

    let pinned_page =
        core.list_memo_summaries(&MemoFilter { project_id: Some(proj), pins_first: true, limit: Some(1), ..Default::default() }).unwrap();
    assert_eq!(pinned_page.pinned.iter().map(|m| m.id).collect::<Vec<_>>(), vec![b.id, a.id]);
    assert_eq!(pinned_page.memos.iter().map(|m| m.id).collect::<Vec<_>>(), vec![c.id]);
    assert_eq!(pinned_page.total, 3);
    // Pin is local presentation only: never populated by `public_memo` (`steno mcp`).
    assert!(core.db().public_memo(b.id).unwrap().unwrap().pinned_at.is_none());

    // Duplicate copies body, tags, project, and confidentiality, titled « <title> (copie) », unpinned.
    core.update_memo(a.id, MemoInput { confidential: Some(true), ..Default::default() }).unwrap();
    let dup = core.duplicate_memo(a.id).unwrap();
    assert_ne!(dup.id, a.id);
    assert_eq!(dup.title, "Zèbre (copie)");
    assert_eq!(dup.body, "Corps Z");
    assert_eq!(dup.project_id, Some(proj));
    assert_eq!(dup.tags, vec!["priorité"]);
    assert!(dup.confidential);
    assert!(dup.pinned_at.is_none());
}

/// More than 200 pinned notes (#1171): the first page gives the 200 pinned first apart, and those
/// pinned after them stay in the list itself, so walking every page, in every order, globally and
/// in a project, shows each note exactly once.
#[test]
fn pinned_notes_beyond_the_pinned_page_stay_in_the_list() {
    let core = core();
    let proj = project(&core, "Phare", false);
    let ids: Vec<i64> = (0..206)
        .map(|i| core.create_memo(MemoInput { project_id: Some(Some(proj)), ..input(&format!("Note {i:03}"), "Corps") }).unwrap().id)
        .collect();
    // 203 pinned (in id order, one second apart, the last four sharing the 200th one's instant), 3 not.
    core.db()
        .with(|c| {
            for (n, id) in ids.iter().take(203).enumerate() {
                let at = jiff::Timestamp::from_second(1_790_000_000 + i64::try_from(n.min(199)).unwrap()).unwrap().to_string();
                c.execute("UPDATE memos SET pinned_at=?2 WHERE id=?1", rusqlite::params![id, at])?;
            }
            Ok(())
        })
        .unwrap();
    for (project_id, sort) in
        [(None, MemoSort::Updated), (Some(proj), MemoSort::Updated), (None, MemoSort::Title), (Some(proj), MemoSort::Created)]
    {
        let filter = MemoFilter { project_id, sort: Some(sort), pins_first: true, limit: Some(50), ..Default::default() };
        let mut page = core.list_memo_summaries(&filter).unwrap();
        assert_eq!(page.pinned.iter().map(|m| m.id).collect::<Vec<_>>(), ids[..200], "{sort:?}");
        assert_eq!(page.total, 206);
        let mut seen: Vec<i64> = page.pinned.iter().map(|m| m.id).collect();
        loop {
            seen.extend(page.memos.iter().map(|m| m.id));
            let Some(next) = page.next.clone() else { break };
            page = core.list_memo_summaries(&MemoFilter { after: Some(next), ..filter.clone() }).unwrap();
            assert!(page.pinned.is_empty());
        }
        let mut sorted = seen.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), seen.len(), "a note shown twice ({sort:?})");
        assert_eq!(sorted, ids, "every note shown ({sort:?})");
    }
}

/// 30-day trash (#1169, D-018): a trashed note leaves every normal reader (lists, Today, search,
/// `[[`, tags, backlinks, exports, `steno mcp`), links to it resolve as `Deleted` until restored,
/// restoring returns every attribute intact, confidentiality is preserved, and « Tout supprimer »
/// empties the trash too.
#[test]
fn trash_hides_restores_purges_and_respects_all_readers() {
    use crate::model::{LinkKind, LinkRef, LinkStatus};
    let core = core();
    let proj = project(&core, "Phare", false);
    let target = core.create_memo(MemoInput { project_id: Some(Some(proj)), ..input("Note cible", "Contenu zéphyr unique") }).unwrap();
    core.set_memo_tags(target.id, &["priorité".into()]).unwrap();
    core.set_memo_pinned(target.id, true).unwrap();

    let citer = core.create_memo(input("Note source", &format!("Voir [Note cible](steno:note/{})", target.id))).unwrap();
    let secret = core.create_memo(MemoInput { confidential: Some(true), ..input("Note secrète", "Secret absolu") }).unwrap();

    // Move `target` and `secret` to the trash.
    core.delete_memo(target.id).unwrap();
    core.delete_memo(secret.id).unwrap();

    // Hidden from every active reader.
    let page = core.list_memo_summaries(&MemoFilter { pins_first: true, ..Default::default() }).unwrap();
    assert!(page.pinned.is_empty());
    assert_eq!(page.memos.iter().map(|m| m.id).collect::<Vec<_>>(), vec![citer.id]);
    assert!(core.list_memo_summaries(&MemoFilter { project_id: Some(proj), ..Default::default() }).unwrap().memos.is_empty());
    assert!(
        core.list_memo_summaries(&MemoFilter { created_from: Some("2020-01-01T00:00:00Z".into()), ..Default::default() })
            .unwrap()
            .memos
            .iter()
            .all(|m| m.id != target.id)
    );
    assert!(core.db().search("zéphyr", 10).unwrap().is_empty());
    assert!(core.find_link_targets("Note cible", Some(&[LinkKind::Note]), None, None).unwrap().is_empty());
    assert!(core.db().list_tags(true).unwrap().is_empty());
    assert!(core.export_memo(target.id).is_err());
    assert!(core.db().public_memo(target.id).unwrap().is_none());
    assert!(core.db().public_memo(secret.id).unwrap().is_none());

    // Reference to `target` resolves as Deleted while trashed.
    let resolved = core.resolve_links(&[LinkRef { kind: LinkKind::Note, target: target.id.to_string() }]).unwrap();
    assert_eq!(resolved[0].status, LinkStatus::Deleted);

    // Trash lists both notes and preserves confidentiality.
    let trash = core.list_trashed_memos(None, None).unwrap();
    assert_eq!(trash.total, 2);
    let trashed_secret = trash.memos.iter().find(|m| m.id == secret.id).unwrap();
    assert!(trashed_secret.confidential);
    assert!(trashed_secret.deleted_at.is_some());

    // Trashing `citer` hides it from backlinks once `target` is restored.
    core.delete_memo(citer.id).unwrap();
    let restored = core.restore_memo(target.id).unwrap();
    assert_eq!(restored.title, "Note cible");
    assert_eq!(restored.body, "Contenu zéphyr unique");
    assert_eq!(restored.project_id, Some(proj));
    assert_eq!(restored.tags, vec!["priorité".to_string()]);
    assert!(restored.pinned_at.is_some());
    assert!(!restored.confidential);
    assert_eq!(core.list_backlinks(&LinkRef { kind: LinkKind::Note, target: target.id.to_string() }, None, None).unwrap().total, 0);

    // Restoring `citer` brings back both backlinks and `Found` link resolution.
    core.restore_memo(citer.id).unwrap();
    assert_eq!(core.list_backlinks(&LinkRef { kind: LinkKind::Note, target: target.id.to_string() }, None, None).unwrap().total, 1);
    let resolved = core.resolve_links(&[LinkRef { kind: LinkKind::Note, target: target.id.to_string() }]).unwrap();
    assert_eq!(resolved[0].status, LinkStatus::Found);

    // Restoring `secret` keeps it confidential.
    let restored_secret = core.restore_memo(secret.id).unwrap();
    assert!(restored_secret.confidential);

    // « Tout supprimer » empties the trash too.
    core.delete_memo(secret.id).unwrap();
    assert_eq!(core.list_trashed_memos(None, None).unwrap().total, 1);
    core.delete_all_data().unwrap();
    assert_eq!(core.list_trashed_memos(None, None).unwrap().total, 0);
}
