#![cfg(test)]
//! The checkboxes of notes in « Décisions & actions » (#1324). Invented data only.

use super::Core;
use super::memos::{MemoConflict, MemoInput};
use crate::Db;
use crate::events::CoreEvent;
use crate::model::*;

fn core() -> Core {
    Core::new(Db::open_in_memory().unwrap(), Default::default()).unwrap()
}

fn note(core: &Core, title: &str, body: &str) -> i64 {
    core.create_memo(MemoInput { title: Some(title.into()), body: Some(body.into()), ..Default::default() }).unwrap().id
}

fn body(core: &Core, id: i64) -> String {
    core.memo(id).unwrap().body
}

/// The note's `updated_at`, set by hand: two notes of a test are written within the same second.
fn changed_at(core: &Core, id: i64, at: &str) {
    core.db().with(|c| c.execute("UPDATE memos SET updated_at=?2 WHERE id=?1", rusqlite::params![id, at])).unwrap();
}

fn page(core: &Core, filter: NoteBoxFilter) -> NoteBoxesPage {
    core.list_note_boxes(&filter).unwrap()
}

fn open() -> NoteBoxFilter {
    NoteBoxFilter { status: Some(NoteBoxStatus::Open), ..Default::default() }
}

fn texts(n: &NoteBoxes) -> Vec<&str> {
    n.boxes.iter().map(|b| b.text.as_str()).collect()
}

#[test]
fn boxes_are_gathered_by_note_in_text_order_as_plain_text_the_latest_note_first() {
    let core = core();
    let a = note(&core, "Semaine", "- [ ] Appeler le **client**\n- [x] Réserver la [salle](https://example.org)\n- [ ] \n- [ ] **  **\n");
    let b = note(&core, "", "Courses\n> - [ ] Acheter des piles\n```\n- [ ] dans le code\n```\n");
    note(&core, "Sans case", "- juste une liste\n");
    changed_at(&core, a, "2026-12-14T09:00:00+01:00");
    changed_at(&core, b, "2026-12-15T09:00:00+01:00");

    let all = page(&core, NoteBoxFilter::default());
    assert_eq!(all.notes.iter().map(|n| n.id).collect::<Vec<_>>(), [b, a]);
    assert_eq!((all.next, all.confidential_left_out), (None, false));
    assert_eq!(all.notes[0].first_line, "Courses");
    assert_eq!(texts(&all.notes[0]), ["Acheter des piles"]);
    assert_eq!(all.notes[0].boxes[0].line, 2);
    let n = &all.notes[1];
    assert_eq!(n.title, "Semaine");
    assert_eq!(texts(n), ["Appeler le client", "Réserver la salle"]);
    assert_eq!(n.boxes.iter().map(|b| (b.line, b.done)).collect::<Vec<_>>(), [(1, false), (2, true)]);
    assert_eq!(n.boxes[0].find, "Appeler le **client**");
    assert_eq!(n.more, 0);

    assert_eq!(texts(&page(&core, open()).notes[1]), ["Appeler le client"]);
    let done = page(&core, NoteBoxFilter { status: Some(NoteBoxStatus::Done), ..Default::default() });
    assert_eq!(done.notes.len(), 1);
    assert_eq!(texts(&done.notes[0]), ["Réserver la salle"]);
}

#[test]
fn the_boxes_read_are_those_of_the_shared_cases() {
    #[derive(serde::Deserialize)]
    struct Case {
        name: String,
        body: String,
        lines: Vec<u32>,
    }
    // Shared with the editor (`app/ui/src/lib/__tests__/note-boxes.test.ts`).
    let cases: Vec<Case> = serde_json::from_str(include_str!("../../../../fixtures/notes/task-boxes.json")).unwrap();
    let core = core();
    for case in cases {
        let id = note(&core, &case.name, &case.body);
        let found = page(&core, NoteBoxFilter::default()).notes.into_iter().find(|n| n.id == id);
        let lines: Vec<u32> = found.map(|n| n.boxes.iter().map(|b| b.line).collect()).unwrap_or_default();
        assert_eq!(lines, case.lines, "{}", case.name);
    }
}

#[test]
fn a_note_shows_twenty_boxes_and_counts_the_others() {
    let core = core();
    let body: String = (1..=25).map(|n| format!("- [ ] case {n}\n")).collect();
    note(&core, "Longue", &body);
    let n = &page(&core, open()).notes[0];
    assert_eq!((n.boxes.len(), n.more), (20, 5));
    assert_eq!(n.boxes[19].text, "case 20");
}

#[test]
fn notes_come_in_pages() {
    let core = core();
    let ids: Vec<i64> = (1..=5).map(|n| note(&core, &format!("Note {n}"), "- [ ] case\n")).collect();
    for (n, id) in ids.iter().enumerate() {
        changed_at(&core, *id, &format!("2026-12-1{n}T09:00:00+01:00"));
    }
    // A note in the middle that holds no open box does not count in the page.
    core.update_memo(ids[2], MemoInput { body: Some("- [x] faite\n".into()), ..Default::default() }).unwrap();
    changed_at(&core, ids[2], "2026-12-12T09:00:00+01:00");

    let first = page(&core, NoteBoxFilter { limit: Some(2), ..open() });
    assert_eq!(first.notes.iter().map(|n| n.id).collect::<Vec<_>>(), [ids[4], ids[3]]);
    let second = page(&core, NoteBoxFilter { limit: Some(2), after: first.next, ..open() });
    assert_eq!(second.notes.iter().map(|n| n.id).collect::<Vec<_>>(), [ids[1], ids[0]]);
    assert_eq!(second.next, None);
}

#[test]
fn confidential_and_trashed_notes_are_left_out_and_a_project_filters() {
    let core = core();
    let project = core.create_project("Cygne").unwrap().project.id;
    let secret_project = core.create_project("Hublot").unwrap().project.id;
    let in_project = core
        .create_memo(MemoInput { body: Some("- [ ] dans le projet\n".into()), project_id: Some(Some(project)), ..Default::default() })
        .unwrap()
        .id;
    let trashed = note(&core, "Jetée", "- [ ] jetée\n");
    core.delete_memo(trashed).unwrap();
    assert!(!page(&core, open()).confidential_left_out);

    // A confidential note without a box, or with a done one only, leaves nothing out.
    let secret = core
        .create_memo(MemoInput { body: Some("- [x] secret fait\n".into()), confidential: Some(true), ..Default::default() })
        .unwrap()
        .id;
    let p = page(&core, open());
    assert_eq!(p.notes.iter().map(|n| n.id).collect::<Vec<_>>(), [in_project]);
    assert!(!p.confidential_left_out);
    assert!(page(&core, NoteBoxFilter::default()).confidential_left_out);
    core.update_memo(secret, MemoInput { body: Some("- [ ] secret\n".into()), ..Default::default() }).unwrap();
    assert!(page(&core, open()).confidential_left_out);
    assert!(!serde_json::to_string(&page(&core, open())).unwrap().contains("secret\""));
    core.delete_memo(secret).unwrap();

    // The project's flag alone is enough (the note's own flag is a second lock).
    core.create_memo(MemoInput { body: Some("- [ ] plan\n".into()), project_id: Some(Some(secret_project)), ..Default::default() })
        .unwrap();
    core.db().with(|c| c.execute("UPDATE projects SET confidential=1 WHERE id=?1", [secret_project])).unwrap();
    let p = page(&core, open());
    assert_eq!(p.notes.len(), 1);
    assert!(p.confidential_left_out);
    let of = |id| page(&core, NoteBoxFilter { project_id: Some(id), ..open() });
    assert_eq!((of(project).notes.len(), of(project).confidential_left_out), (1, false));
    assert_eq!((of(secret_project).notes.len(), of(secret_project).confidential_left_out), (0, true));
}

#[test]
fn an_item_that_cites_an_existing_action_is_left_out() {
    let core = core();
    core.db()
        .with(|c| {
            c.execute_batch(
                "INSERT INTO meetings (id, title, started_at, status) VALUES ('m1', 'Point budget', '2026-12-14T09:00:00+01:00', 'done');
             INSERT INTO actions (meeting_id, text) VALUES ('m1', 'Prévenir l''équipe');",
            )
        })
        .unwrap();
    let action = core.db().actions("m1").unwrap()[0].id;
    note(
        &core,
        "Suivi",
        &format!(
            "- [ ] [Prévenir](steno:action/m1/{action})\n- [ ] Relire puis [Prévenir](steno:action/m1/{action})\n- [ ] [Disparue](steno:action/m1/999)\n"
        ),
    );
    assert_eq!(texts(&page(&core, open()).notes[0]), ["Relire puis Prévenir", "Disparue"]);
}

#[test]
fn ticking_a_box_changes_its_mark_only_as_any_edit_of_the_note() {
    let core = core();
    let before = "Titre\n\n> 1. [ ] a [ ] b\n- [ ] autre\n";
    let id = note(&core, "", before);
    let revision = core.memo(id).unwrap().revision;
    let mut events = core.subscribe();
    let done = core.tick_note_box(id, revision, 3, "a [ ] b", true, Some(7)).unwrap();
    assert_eq!(body(&core, id), "Titre\n\n> 1. [x] a [ ] b\n- [ ] autre\n");
    assert_eq!(done.revision, revision + 1);
    let told = std::iter::from_fn(|| events.try_recv().ok())
        .any(|e| matches!(e, CoreEvent::Memos(c) if c.id == Some(id) && c.write_id == Some(7)));
    assert!(told);
    // The text it replaced is kept as for any edit.
    core.tick_note_box(id, done.revision, 3, "a [ ] b", false, None).unwrap();
    assert_eq!(body(&core, id), before);
}

#[test]
fn a_box_that_is_no_longer_there_changes_nothing() {
    let core = core();
    let id = note(&core, "", "- [ ] a\n- [ ] b\n```\n- [ ] c\n```\n");
    let revision = core.memo(id).unwrap().revision;
    let refused = |line, text: &str, revision| {
        let err = core.tick_note_box(id, revision, line, text, true, None).unwrap_err();
        assert!(MemoConflict::find(&err), "{err}");
    };
    refused(1, "b", revision);
    refused(4, "c", revision);
    refused(99, "a", revision);
    // Changed since the list was read, even elsewhere in the note.
    refused(1, "a", revision - 1);
    assert_eq!(body(&core, id), "- [ ] a\n- [ ] b\n```\n- [ ] c\n```\n");
    core.delete_memo(id).unwrap();
    assert!(core.tick_note_box(id, revision, 1, "a", true, None).is_err());
}

#[test]
fn a_save_made_before_a_tick_is_refused_so_neither_is_lost() {
    let core = core();
    let id = note(&core, "", "- [ ] a\n");
    let revision = core.memo(id).unwrap().revision;
    core.tick_note_box(id, revision, 1, "a", true, None).unwrap();
    // The editor saves what was typed on the revision it had read: it is asked what to keep.
    let typed = MemoInput { body: Some("- [ ] a\ntapé\n".into()), ..Default::default() };
    let err = core.update_memo_as(id, typed, Some(revision), None).unwrap_err();
    assert!(MemoConflict::find(&err));
    assert_eq!(body(&core, id), "- [x] a\n");
}
