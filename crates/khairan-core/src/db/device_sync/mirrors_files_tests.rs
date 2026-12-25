//! What a computer makes of the file of a note in a folder that it takes from another one: the note then, and the files there.
//! Made-up data only.

use super::mirrors_tests::*;
use super::testing::*;
use crate::model::MemoSyncState::{Active, PausedElsewhere};
use std::collections::BTreeMap;

/// The tags of « Budget » as its file says them, and its text.
const TAGS: &str = "tags:\n  - \"Port\"\n  - \"Suivi\"\n";
const TEXT: &str = "Trois postes à revoir.";

/// What there is once a computer took the folder.
struct Found {
    /// The title, the tags and the text of each note that is not in the trash. A copy kept beside a note is called after that
    /// note, without its date.
    notes: Vec<String>,
    files: BTreeMap<String, String>,
}

impl Found {
    fn by(c: &Computer, vault: &Vault) -> Self {
        let ids: Vec<i64> = c
            .with(|c| c.prepare("SELECT id FROM memos WHERE deleted_at IS NULL ORDER BY title, id")?.query_map([], |r| r.get(0))?.collect())
            .unwrap();
        let says = |id| {
            let memo = c.memo(id).unwrap().unwrap();
            let title = memo.title.split_once(" (conflit").map_or(memo.title.clone(), |(of, _)| format!("{of}, beside"));
            format!("{title} [{}] {}", memo.tags.join(", "), memo.body)
        };
        let files = vault.holds().into_iter().map(|(name, (text, _))| (name, text)).collect();
        Self { notes: ids.into_iter().map(says).collect(), files }
    }

    fn names(&self) -> Vec<&str> {
        self.files.keys().map(String::as_str).collect()
    }
}

fn tags(c: &Computer, note: i64, tags: &[&str]) {
    c.core.set_memo_tags(note, &tags.iter().map(|tag| (*tag).to_string()).collect::<Vec<_>>()).unwrap();
}

/// What was just done to the notes of `c` was done long after their files were written.
fn long_after(c: &Computer) {
    run(c, "UPDATE memos SET updated_at='2026-12-01T10:00:00+01:00'", &[]);
    capture(c);
}

/// Nothing happened to the note meanwhile.
fn nothing(_: &Computer, _: i64) {}

/// Nor do the devices remember what it was before that.
fn forgotten(c: &Computer, _: i64) {
    run(c, "DELETE FROM sync_note_past", &[]);
}

/// The file as Khairan wrote it.
fn as_written(file: &str) -> String {
    file.to_string()
}

/// `file` where the user wrote `new` in the place of `old`.
fn with(file: &str, old: &str, new: &str) -> String {
    assert_eq!(file.matches(old).count(), 1, "{old:?} in {file}");
    file.replace(old, new)
}

/// The computer `a` keeps the folder where the file of « Budget » is; `b` kept it before, or never did (`kept_before`). `since`
/// is done to the note on `b`, which then takes the folder, where the user called that file `name` and made of it what `typed`
/// says.
fn takes(kept_before: bool, since: impl Fn(&Computer, i64), name: &str, typed: impl Fn(&str) -> String) -> Found {
    let (a, b, [there, here]) = two();
    tags(&a, a.note("Budget"), &["Suivi", "Port"]);
    sync(&a, &b);
    let vault = Vault::new();
    let (la, lb) = (a.links(&vault, there, 1), b.links(&vault, here, 2));
    a.pass(la);
    if kept_before {
        b.pass(lb);
    }
    hear(&a, &b);
    assert_eq!(b.pass(lb), PausedElsewhere);
    since(&b, b.note("Budget"));
    let file = vault.holds()["Budget.md"].0.clone();
    std::fs::remove_file(vault.root.join("Budget.md")).unwrap();
    vault.puts(name, &typed(&file));
    b.core.resume_memo_sync(lb, None, false).unwrap();
    assert_eq!(b.pass(lb), Active);
    // The file of a copy is written by the pass that follows.
    b.pass(lb);
    let found = Found::by(&b, &vault);
    b.pass(lb);
    let after = Found::by(&b, &vault);
    assert_eq!((&after.notes, &after.files), (&found.notes, &found.files), "nothing is left to do");
    found
}

/// The user removed all that is at the head of the file, or one of its tags, or said them otherwise.
#[test]
fn a_note_keeps_its_tags_unless_the_user_changed_them_in_its_file() {
    let headless = takes(true, forgotten, "Budget.md", |_| "Quatre postes.".into());
    assert_eq!((headless.notes, headless.files.len()), (vec!["Budget [Port, Suivi] Quatre postes.".to_string()], 1));
    let said_otherwise = "tags:\n  - suivi\n  - Port\n  - Suivi\n";
    let otherwise = takes(true, nothing, "Budget.md", |file| with(file, TAGS, said_otherwise));
    assert_eq!(otherwise.notes, ["Budget [Port, Suivi] Trois postes à revoir."]);
    assert!(otherwise.files["Budget.md"].contains(said_otherwise), "the file is as the user left it: {:?}", otherwise.files);
    for kept_before in [true, false] {
        let fewer = takes(kept_before, nothing, "Budget.md", |file| with(file, TAGS, "tags:\n  - Suivi\n"));
        assert_eq!(fewer.notes, ["Budget [Suivi] Trois postes à revoir."]);
    }
}

#[test]
fn the_tags_that_a_note_no_longer_has_do_not_come_back_from_its_file() {
    let one_left = |b: &Computer, note| {
        tags(b, note, &["Port"]);
        long_after(b);
    };
    for said in [TAGS, "tags:\n  - Suivi\n  - Port\n"] {
        for kept_before in [true, false] {
            let found = takes(kept_before, one_left, "Budget.md", |file| with(file, TAGS, said));
            assert_eq!(found.notes, ["Budget [Port] Trois postes à revoir."]);
            assert!(found.files["Budget.md"].contains("tags:\n  - \"Port\"\n---"), "{:?}", found.files);
        }
    }
}

/// The note changed too: what its file says of its own is added to it, or kept beside it.
#[test]
fn what_was_added_to_the_file_of_a_note_that_changed_too_is_kept() {
    let rewritten = |b: &Computer, note| {
        write(b, note, "Quatre postes.");
        long_after(b);
    };
    let tagged = |file: &str| with(file, TAGS, "tags:\n  - Port\n  - Relance\n  - Suivi\n");
    for kept_before in [true, false] {
        let found = takes(kept_before, rewritten, "Budget.md", tagged);
        assert_eq!(found.notes, ["Budget [Port, Relance, Suivi] Quatre postes."]);
        let found = takes(kept_before, rewritten, "Budget.md", |file| with(&tagged(file), TEXT, "Cinq postes."));
        assert_eq!(found.notes, ["Budget [Port, Suivi] Quatre postes.", "Budget, beside [Port, Relance, Suivi] Cinq postes."]);
        assert_eq!(found.files.len(), 2, "{:?}", found.files);
    }
}

/// Its history says it, whatever the devices remember of the note.
#[test]
fn a_text_that_is_in_the_history_of_the_note_is_not_kept_twice() {
    let rewritten = |b: &Computer, note| {
        run(b, "UPDATE memos SET created_at='2026-11-02T10:00:00+01:00'", &[]);
        write(b, note, "Quatre postes.");
        long_after(b);
        forgotten(b, note);
    };
    let found = takes(true, rewritten, "Budget.md", as_written);
    assert_eq!(found.notes, ["Budget [Port, Suivi] Quatre postes."]);
    assert!(found.files["Budget.md"].ends_with("Quatre postes."), "{:?}", found.files);
}

/// A number sets a file apart from another of the same name: it says nothing of the note.
#[test]
fn a_file_with_a_number_after_its_name_is_taken_as_it_is() {
    for kept_before in [true, false] {
        let found = takes(kept_before, forgotten, "Budget (2).md", as_written);
        assert_eq!((found.names(), &found.notes), (vec!["Budget (2).md"], &vec![format!("Budget [Port, Suivi] {TEXT}")]));
    }
}

/// Its name is the title of its note, which the user may change there too: the note keeps the one it has when it changed too, or
/// when it had that one before.
#[test]
fn a_file_that_the_user_renamed_renames_its_note_unless_that_one_changed_too() {
    let rewritten = |b: &Computer, note| {
        write(b, note, "Quatre postes.");
        long_after(b);
    };
    // As if at the very moment when the file was written.
    let renamed = |b: &Computer, note| {
        run(b, "UPDATE memos SET title='Cadre' WHERE id=?1", &[&note]);
        capture(b);
    };
    for kept_before in [true, false] {
        let found = takes(kept_before, nothing, "Rappels.md", as_written);
        assert_eq!((found.names(), &found.notes), (vec!["Rappels.md"], &vec![format!("Rappels [Port, Suivi] {TEXT}")]));
        let found = takes(kept_before, rewritten, "Rappels.md", as_written);
        assert_eq!((found.names(), found.notes[0].as_str()), (vec!["Budget.md"], "Budget [Port, Suivi] Quatre postes."));
        let found = takes(kept_before, renamed, "Budget.md", as_written);
        assert_eq!((found.names(), &found.notes), (vec!["Cadre.md"], &vec![format!("Cadre [Port, Suivi] {TEXT}")]));
    }
}

/// The user called its file otherwise, or it still has the name of a title that the note had.
#[test]
fn a_note_without_a_title_has_none_after_that_either() {
    let untitled = |b: &Computer, note| {
        run(b, "UPDATE memos SET title='' WHERE id=?1", &[&note]);
        long_after(b);
    };
    for kept_before in [true, false] {
        let found = takes(kept_before, untitled, "Rappels.md", as_written);
        assert_eq!((found.names(), &found.notes), (vec!["Rappels.md"], &vec![format!(" [Port, Suivi] {TEXT}")]), "{kept_before}");
        let found = takes(kept_before, untitled, "Budget.md", as_written);
        assert_eq!(found.notes, [format!(" [Port, Suivi] {TEXT}")]);
        assert_ne!(found.names(), ["Budget.md"], "a title that it no longer has");
    }
}

/// Written at the head of its file, a title is no name that a device may have made up.
#[test]
fn a_note_without_a_title_takes_the_one_that_the_user_wrote_in_its_file() {
    let untitled = |b: &Computer, note| {
        run(b, "UPDATE memos SET title='' WHERE id=?1", &[&note]);
        capture(b);
    };
    for kept_before in [true, false] {
        let found = takes(kept_before, untitled, "Rappels.md", |file| with(file, TAGS, &format!("title: Relances\n{TAGS}")));
        assert_eq!(found.notes, [format!("Relances [Port, Suivi] {TEXT}")], "{kept_before}");
    }
}

/// Another device wrote no file there: the folder is linked for the first time, or the user said that it is not the one of the
/// other device. What a file of a note in the trash is, is what the user wants of it, but for the one that this device wrote.
#[test]
fn a_note_in_the_trash_comes_back_with_a_file_that_the_user_put_there() {
    for text in [TEXT, "Quatre postes."] {
        for kept_before in [true, false] {
            let (a, b, [there, here]) = two();
            let vault = Vault::new();
            let (la, lb) = (a.links(&vault, there, 1), b.links(&vault, here, 2));
            a.pass(la);
            if kept_before {
                b.pass(lb);
            }
            hear(&a, &b);
            assert_eq!(b.pass(lb), PausedElsewhere);
            if text != TEXT {
                write(&b, b.note("Budget"), text);
                long_after(&b);
            }
            b.core.delete_memo(b.note("Budget")).unwrap();
            // Another program wrote the file again, as it was.
            let file = vault.holds()["Budget.md"].0.clone();
            std::fs::remove_file(vault.root.join("Budget.md")).unwrap();
            vault.puts("Budget.md", &file);
            b.core.resume_memo_sync(lb, None, true).unwrap();
            assert_eq!(b.pass(lb), Active);
            let found = Found::by(&b, &vault);
            if kept_before {
                assert_eq!((found.notes, found.files.len()), (vec![], 0), "it is the one that this device wrote");
            } else {
                assert_eq!((found.names(), &found.notes), (vec!["Budget.md"], &vec![format!("Budget [] {text}")]));
            }
        }
    }
}

/// A computer that keeps its folder, the two of a group being in step: its link, and the text of the file of « Budget », which
/// is beside the one of « Cadre ».
fn keeping(vault: &Vault) -> (Computer, i64, String) {
    let (a, b, [there, _]) = two();
    note_in(&a, "Cadre", "Une ligne.", Some(there), None);
    let link = a.links(vault, there, 1);
    a.pass(link);
    sync(&a, &b);
    assert_eq!(a.pass(link), Active);
    let file = vault.holds()["Budget.md"].0.clone();
    (a, link, file)
}

/// Another program wrote the file again as it was, with one tag more, while the note changed.
#[test]
fn a_text_that_the_note_had_is_no_conflict_in_a_folder_that_is_kept() {
    let vault = Vault::new();
    let (a, link, file) = keeping(&vault);
    write(&a, a.note("Budget"), "Quatre postes.");
    std::thread::sleep(std::time::Duration::from_millis(20));
    vault.puts("Budget.md", &with(&file, "\n---\n", "\ntags:\n  - Relance\n---\n"));
    a.pass(link);
    let found = Found::by(&a, &vault);
    assert_eq!(found.notes, ["Budget [Relance] Quatre postes.", "Cadre [] Une ligne."]);
    assert_eq!(found.names(), ["Budget.md", "Cadre.md"]);
    assert!(found.files["Budget.md"].ends_with("Quatre postes."), "{:?}", found.files);
}

/// Only in a folder that it just took would its file be written again: another device may have moved it.
#[test]
fn a_file_deleted_from_a_folder_that_is_kept_sends_its_note_to_the_trash() {
    let vault = Vault::new();
    let (a, link, _) = keeping(&vault);
    std::fs::remove_file(vault.root.join("Budget.md")).unwrap();
    a.pass(link);
    let found = Found::by(&a, &vault);
    assert_eq!((&found.notes, found.names()), (&vec!["Cadre [] Une ligne.".to_string()], vec!["Cadre.md"]));
}

/// What its first step does counts as the rest: the lists of notes follow, and the user is told of what went or was kept twice.
#[test]
fn all_that_a_pass_did_in_a_folder_just_taken_is_told() {
    let (a, b, [there, here]) = two();
    for title in ["Cadre", "Salaires"] {
        note_in(&a, title, "Une ligne.", Some(there), None);
    }
    sync(&a, &b);
    let vault = Vault::new();
    let (la, lb) = (a.links(&vault, there, 1), b.links(&vault, here, 2));
    a.pass(la);
    hear(&a, &b);
    assert_eq!(b.pass(lb), PausedElsewhere);
    let types = |name: &str| vault.puts(name, &with(&vault.holds()[name].0, "Une ligne.", "Deux lignes."));
    // Typed in the file alone, in both, in the file of a note that is confidential by now, then in a new one.
    vault.puts("Budget.md", &with(&vault.holds()["Budget.md"].0, TEXT, "Quatre postes."));
    write(&b, b.note("Cadre"), "Trois lignes.");
    run(&b, "UPDATE memos SET updated_at='2026-12-01T10:00:00+01:00' WHERE title='Cadre'", &[]);
    capture(&b);
    lock(&b, b.note("Salaires"), true);
    types("Cadre.md");
    vault.puts("Idée.md", "Une piste.");
    b.core.resume_memo_sync(lb, None, false).unwrap();
    let report = b.core.reconcile_link(lb, &crate::memo_sync::plan::Scope::All).unwrap();
    assert_eq!((report.state, report.imported, report.conflicts.len(), report.removed_secret), (Active, 1, 1, 1));
    let found = Found::by(&b, &vault);
    let notes = [
        "Budget [] Quatre postes.",
        "Cadre [] Trois lignes.",
        "Cadre, beside [] Deux lignes.",
        "Idée [] Une piste.",
        "Salaires [] Une ligne.",
    ];
    assert_eq!(found.notes, notes);
    assert_eq!(report.applied, 1);
}

/// The first computer writes there: nothing of what it is doing is touched.
#[test]
fn what_a_write_left_in_a_folder_is_taken_away_only_by_the_one_that_keeps_it() {
    let (a, b, [there, here]) = two();
    let vault = Vault::new();
    let (la, lb) = (a.links(&vault, there, 1), b.links(&vault, here, 2));
    a.pass(la);
    hear(&a, &b);
    vault.puts(".Budget.md.khairan-tmp", "En cours");
    assert_eq!(b.pass(lb), PausedElsewhere);
    assert_eq!(vault.files().len(), 2);
    b.core.resume_memo_sync(lb, None, false).unwrap();
    assert_eq!(b.pass(lb), Active);
    assert_eq!(vault.files(), ["Budget.md"]);
}

/// Where the notes of `b` are, once it takes a folder where the user put the file of « Plan », a note of another folder that it
/// links, after `meanwhile` there.
fn with_a_file_of_another_folder(meanwhile: impl Fn(&Computer, i64, &Vault)) -> Vec<String> {
    let (a, b, [there, here]) = two();
    let garden = b.core.create_project("Verger").unwrap().project.id;
    note_in(&b, "Plan", "Une ligne.", Some(garden), None);
    let (vault, other) = (Vault::new(), Vault::new());
    let (la, lb, beside) = (a.links(&vault, there, 1), b.links(&vault, here, 2), b.links(&other, garden, 2));
    a.pass(la);
    assert_eq!(b.pass(beside), Active);
    hear(&a, &b);
    assert_eq!(b.pass(lb), PausedElsewhere);
    vault.puts("Plan.md", &other.holds()["Plan.md"].0);
    std::fs::remove_file(other.root.join("Plan.md")).unwrap();
    meanwhile(&b, beside, &other);
    b.core.resume_memo_sync(lb, None, false).unwrap();
    assert_eq!(b.pass(lb), Active);
    b.notes()
}

#[test]
fn a_file_taken_from_another_folder_moves_its_note_when_it_is_known_to_have_left_it() {
    assert_eq!(with_a_file_of_another_folder(|_, _, _| {}), ["Cygne/Budget", "Cygne/Plan"]);
    // Its drive is not there, or another device keeps it, which may have called its file otherwise.
    let gone = |_: &Computer, _, other: &Vault| std::fs::remove_dir_all(&other.root).unwrap();
    assert_eq!(with_a_file_of_another_folder(gone), ["Cygne/Budget", "Verger/Plan"]);
    let left = |b: &Computer, link: i64, _: &Vault| run(b, "UPDATE memo_sync_links SET state='paused_elsewhere' WHERE id=?1", &[&link]);
    assert_eq!(with_a_file_of_another_folder(left), ["Cygne/Budget", "Verger/Plan"]);
}

/// Another device may have written the files until the first pass is over, and none after that: one that names a note of another
/// folder is then a copy that the user made.
#[test]
fn a_file_copied_in_a_folder_that_was_taken_long_ago_is_a_new_note() {
    let (a, b, vault, [_, lb]) = super::claims_tests::taken();
    let garden = b.core.create_project("Verger").unwrap().project.id;
    let plan = note_in(&b, "Plan", "Une ligne.", Some(garden), None);
    capture(&b);
    let uid = b.uid(crate::device_sync::state::Kind::Note, plan);
    vault.puts("Plan.md", &format!("---\nkhairan_id: {uid}\n---\nUne ligne."));
    run(&b, "UPDATE memo_sync_links SET state='syncing' WHERE id=?1", &[&lb]);
    assert_eq!((b.pass(lb), vault.files()), (Active, vec!["Budget.md".to_string(), "Plan.md".to_string()]));
    assert_eq!(b.notes(), ["Cygne/Budget", "Cygne/Plan", "Verger/Plan"]);
    drop(a);
}

/// Whose the files are is asked once, when the folder is linked: a file of nobody's says nothing after that.
#[test]
fn a_folder_that_was_this_computer_s_from_the_start_stays_so() {
    let vault = Vault::new();
    let (a, link, file) = keeping(&vault);
    // The other computer keeps a folder of a project that did not come yet.
    let theirs = r#"[{"of":"7b0e1f52-6c3d-4a8e-9f10-2d3c4b5a6978","since":"2026-07-01T08:00:00Z"}]"#;
    run(&a, "UPDATE sync_devices SET mirrors=?1 WHERE id<>(SELECT device FROM sync_state)", &[&theirs]);
    let uid = a.uid(crate::device_sync::state::Kind::Note, a.note("Budget"));
    vault.puts("Copie.md", &with(&file, &uid, "2f6c1b0a-5d4e-4c3b-8a29-1807f6e5d4c3"));
    run(&a, "UPDATE memo_sync_links SET state='syncing'", &[]);
    assert_eq!(a.pass(link), Active);
    assert_eq!(a.notes(), ["Cygne/Budget", "Cygne/Cadre", "Cygne/Copie"]);
}
