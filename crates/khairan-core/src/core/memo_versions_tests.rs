#![cfg(test)]
//! The history of a note (#1168) through `Core`: when a text is kept, trimming, restoring,
//! deleting. Invented data only.

use super::Core;
use super::memos::{MemoConflict, MemoInput};
use crate::Db;
use crate::db::memo_versions::{MAX_VERSIONS, VERSION_DAYS};
use crate::model::MemoFilter;
use crate::model::MemoVersionReason::{self, Ai, Conflict, Edit, Restore};

fn core() -> Core {
    Core::new(Db::open_in_memory().unwrap(), Default::default()).unwrap()
}

fn note(core: &Core, body: &str) -> i64 {
    core.create_memo(MemoInput { title: Some("Atelier".into()), body: Some(body.into()), ..Default::default() }).unwrap().id
}

fn write_as(core: &Core, id: i64, body: &str, replacing: MemoVersionReason) {
    core.update_memo(id, MemoInput { body: Some(body.into()), replacing, ..Default::default() }).unwrap();
}

fn write(core: &Core, id: i64, body: &str) {
    write_as(core, id, body, Edit);
}

/// As if `secs` more had gone by since the note was created and its versions were kept.
fn later(core: &Core, id: i64, secs: i64) {
    let back = |col: &str| format!("{col} = strftime('%Y-%m-%dT%H:%M:%SZ', unixepoch({col}) - ?2, 'unixepoch')");
    core.db()
        .with(|c| {
            c.execute(&format!("UPDATE memos SET {} WHERE id=?1", back("created_at")), [id, secs])?;
            c.execute(&format!("UPDATE memo_versions SET {} WHERE memo_id=?1", back("saved_at")), [id, secs])
        })
        .unwrap();
}

/// The texts kept, newest first, with why.
fn kept(core: &Core, id: i64) -> Vec<(String, MemoVersionReason)> {
    core.memo_versions(id).unwrap().iter().map(|v| (core.memo_version(id, v.id).unwrap().body, v.reason)).collect()
}

fn texts(core: &Core, id: i64) -> Vec<String> {
    kept(core, id).into_iter().map(|(t, _)| t).collect()
}

#[test]
fn typing_keeps_one_version_every_ten_minutes() {
    let core = core();
    let id = note(&core, "L");
    // A note being written for the first time has nothing worth going back to yet.
    write(&core, id, "Les lanternes");
    write(&core, id, "Les lanternes du quai");
    assert!(kept(&core, id).is_empty());
    later(&core, id, 601);
    let before = core.memo(id).unwrap().updated_at;
    write(&core, id, "Les lanternes du quai nord");
    write(&core, id, "Les lanternes du quai nord, à midi");
    assert_eq!(kept(&core, id), [("Les lanternes du quai".to_string(), Edit)]);
    let v = &core.memo_versions(id).unwrap()[0];
    assert_eq!((v.chars, &v.written_at), (21, &before));
    // A minute short of the threshold, not a second: the real clock goes on meanwhile.
    later(&core, id, 540);
    write(&core, id, "Les lanternes du quai nord, à midi pile");
    assert_eq!(kept(&core, id).len(), 1);
    later(&core, id, 60);
    write(&core, id, "Les lanternes du quai sud");
    assert_eq!(texts(&core, id), ["Les lanternes du quai nord, à midi pile", "Les lanternes du quai"]);
}

#[test]
fn a_block_dropped_by_one_save_is_kept_at_once_but_once_a_minute() {
    let core = core();
    let long = "Une phrase de l'atelier. ".repeat(40);
    let id = note(&core, &format!("Début. {long}Fin."));
    write(&core, id, "Début. Fin.");
    assert_eq!(texts(&core, id), [format!("Début. {long}Fin.")]);
    // Again within the minute: left to the undo.
    write(&core, id, &format!("Début. {long}Autre fin."));
    write(&core, id, "Début.");
    assert_eq!(kept(&core, id).len(), 1);
    write(&core, id, &format!("Début. {long}Troisième fin."));
    later(&core, id, 61);
    write(&core, id, "Vide");
    assert_eq!(texts(&core, id)[0], format!("Début. {long}Troisième fin."));

    // Half of a short note is a block too; a few words of a long one are not.
    let id = note(&core, &"Un mot. ".repeat(20));
    write(&core, id, "Un mot. ");
    assert_eq!(kept(&core, id).len(), 1);
    let id = note(&core, &long);
    write(&core, id, &long[..long.len() - 100]);
    assert!(kept(&core, id).is_empty());
}

#[test]
fn a_text_replaced_by_the_ai_a_restore_or_a_conflict_is_always_kept() {
    let core = core();
    let id = note(&core, "un");
    write_as(&core, id, "deux", Ai);
    write_as(&core, id, "trois", Restore);
    write_as(&core, id, "quatre", Conflict);
    assert_eq!(kept(&core, id), [("trois".into(), Conflict), ("deux".into(), Restore), ("un".into(), Ai)]);
    // The proposal accepted by the core itself (`accept_memo_rewrite`) goes through the same path.
    core.db()
        .with(|c| {
            c.execute(
                "INSERT INTO memo_rewrites (memo_id, body, base_revision, agent, created_at) \
                 SELECT id, 'cinq', revision, 'local', updated_at FROM memos WHERE id=?1",
                [id],
            )
        })
        .unwrap();
    core.accept_memo_rewrite(id, None, None).unwrap();
    assert_eq!(kept(&core, id)[0], ("quatre".into(), Ai));
}

#[test]
fn blank_unchanged_and_already_kept_texts_are_not_versions() {
    let core = core();
    let id = note(&core, " \n");
    write_as(&core, id, "un", Ai);
    assert!(kept(&core, id).is_empty(), "a blank text");
    write_as(&core, id, "un", Ai);
    assert!(kept(&core, id).is_empty(), "the same text");
    core.update_memo(id, MemoInput { title: Some("Quai".into()), replacing: Ai, ..Default::default() }).unwrap();
    assert!(kept(&core, id).is_empty(), "the title only");
    write_as(&core, id, "deux", Ai);
    write_as(&core, id, "un", Restore);
    write_as(&core, id, "deux", Restore);
    write_as(&core, id, "un", Restore);
    assert_eq!(texts(&core, id), ["deux", "un", "deux", "un"]);
    // Read, left and read again without a change between: the newest one is not repeated.
    core.db().with(|c| c.execute("UPDATE memo_bodies SET body='deux'", [])).unwrap();
    write_as(&core, id, "trois", Ai);
    assert_eq!(kept(&core, id).len(), 4);
}

#[test]
fn a_refused_save_keeps_no_version() {
    let core = core();
    let id = note(&core, "un");
    let input = MemoInput { body: Some("deux".into()), replacing: Ai, ..Default::default() };
    assert!(MemoConflict::find(&core.update_memo_as(id, input, Some(99), None).unwrap_err()));
    assert!(kept(&core, id).is_empty());
}

#[test]
fn versions_are_trimmed_by_number_then_by_age() {
    let core = core();
    let id = note(&core, "texte 0");
    let other = note(&core, "autre 0");
    write_as(&core, other, "autre 1", Ai);
    for i in 1..=MAX_VERSIONS + 5 {
        write_as(&core, id, &format!("texte {i}"), Ai);
    }
    let left = texts(&core, id);
    assert_eq!(left.len(), usize::try_from(MAX_VERSIONS).unwrap());
    assert_eq!((left[0].as_str(), left.last().unwrap().as_str()), (&*format!("texte {}", MAX_VERSIONS + 4), "texte 5"));
    assert_eq!(kept(&core, other).len(), 1, "another note's are left");

    later(&core, id, VERSION_DAYS * 86_400 + 60);
    write_as(&core, id, "neuf", Ai);
    assert_eq!(texts(&core, id), [format!("texte {}", MAX_VERSIONS + 5)]);

    // A note nobody opens again: the daily maintenance.
    later(&core, other, VERSION_DAYS * 86_400 - 60);
    assert_eq!(core.db().purge_expired_memo_versions().unwrap(), 0);
    later(&core, other, 120);
    assert_eq!(core.db().purge_expired_memo_versions().unwrap(), 1);
    assert_eq!(kept(&core, id).len(), 1);
}

#[test]
fn versions_follow_their_note_to_the_trash_and_go_with_it() {
    let core = core();
    let count = |core: &Core| core.db().with(|c| c.query_row("SELECT COUNT(*) FROM memo_versions", [], |r| r.get::<_, i64>(0))).unwrap();
    let id = note(&core, "un");
    write_as(&core, id, "deux", Ai);
    let v = core.memo_versions(id).unwrap()[0].id;
    core.delete_memo(id).unwrap();
    assert_eq!(core.memo_versions(id).unwrap_err().to_string(), "note introuvable");
    assert_eq!(core.memo_version(id, v).unwrap_err().to_string(), "note introuvable");
    assert_eq!(core.delete_memo_versions(id).unwrap_err().to_string(), "note introuvable");
    core.restore_memo(id).unwrap();
    assert_eq!(texts(&core, id), ["un"]);
    core.delete_memo(id).unwrap();
    core.permanently_delete_memo(id).unwrap();
    assert_eq!(count(&core), 0);

    let id = note(&core, "un");
    write_as(&core, id, "deux", Ai);
    core.db().delete_all().unwrap();
    assert_eq!(count(&core), 0);
    assert!(core.memo_versions(id).is_err());
}

/// Emptied by mistake: a note with earlier texts is not blank, alone or in a selection.
#[test]
fn an_emptied_note_with_a_history_goes_to_the_trash() {
    let core = core();
    let emptied = || {
        let id = core.create_memo(MemoInput { body: Some("Le seul texte".into()), ..Default::default() }).unwrap().id;
        write_as(&core, id, "", Restore);
        id
    };
    let (a, b) = (emptied(), emptied());
    assert!(core.delete_memo(a).unwrap().trashed);
    assert_eq!(core.delete_memos(&[b]).unwrap().trashed, [b]);
    core.restore_memo(a).unwrap();
    assert_eq!(texts(&core, a), ["Le seul texte"]);
    // Its history deleted, it is blank again.
    assert_eq!(core.delete_memo_versions(a).unwrap(), 1);
    assert!(!core.delete_memo(a).unwrap().trashed);
}

#[test]
fn deleting_the_history_leaves_the_text_and_replaces_the_backups() {
    let core = core();
    let id = note(&core, "un");
    let outdated = || core.db().get_runtime("backups_outdated").unwrap().is_some();
    assert_eq!(core.delete_memo_versions(id).unwrap(), 0);
    assert!(!outdated());
    write_as(&core, id, "deux", Ai);
    assert_eq!(core.delete_memo_versions(id).unwrap(), 1);
    assert!(kept(&core, id).is_empty());
    assert_eq!(core.memo(id).unwrap().body, "deux");
    assert!(outdated());
}

/// A version belongs to its note only: nor the search, nor a copy, nor an export has it.
#[test]
fn versions_are_not_searched_copied_nor_exported() {
    let core = core();
    let id = note(&core, "Le caméléon turquoise");
    write_as(&core, id, "Rien", Ai);
    let v = core.memo_versions(id).unwrap()[0].id;
    assert!(core.db().search("caméléon", 10).unwrap().is_empty());
    let listed = core.list_memos(&MemoFilter { query: Some("caméléon".into()), ..Default::default() }).unwrap();
    assert!(listed.is_empty());
    let copy = core.duplicate_memo(id).unwrap().id;
    assert!(kept(&core, copy).is_empty());
    assert_eq!(core.memo_version(copy, v).unwrap_err().to_string(), "version introuvable");
    assert!(!core.export_memo(id).unwrap().contains("caméléon"));
}

/// A large text comes back byte for byte, and takes less room than it does as a note.
#[test]
fn a_large_text_is_kept_whole_and_compressed() {
    let core = core();
    let text = (0..20_000).map(|i| format!("- [ ] Étape {i} de l'atelier 🏮\n")).collect::<String>();
    let id = note(&core, &text);
    write_as(&core, id, "Court", Ai);
    let v = core.memo_versions(id).unwrap()[0].clone();
    assert_eq!(v.chars, i64::try_from(text.chars().count()).unwrap());
    assert_eq!(core.memo_version(id, v.id).unwrap().body, text);
    let size: i64 = core.db().with(|c| c.query_row("SELECT length(body) FROM memo_versions", [], |r| r.get(0))).unwrap();
    assert!(size * 4 < i64::try_from(text.len()).unwrap(), "{size} bytes for {}", text.len());
}

/// A version may cite what turned confidential since: restoring it makes the note confidential, as
/// typing the reference would, and a confidential note keeps a history like any other.
#[test]
fn restoring_a_reference_to_confidential_content_makes_the_note_confidential() {
    let core = core();
    let secret = note(&core, "Grille");
    let cites = format!("Voir [Grille](steno:note/{secret})");
    let id = note(&core, &cites);
    write_as(&core, id, "Rien à voir", Ai);
    core.update_memo(secret, MemoInput { confidential: Some(true), ..Default::default() }).unwrap();
    assert!(!core.memo(id).unwrap().confidential);
    write_as(&core, id, &cites, Restore);
    assert!(core.memo(id).unwrap().confidential);
    write_as(&core, id, "Autre chose", Ai);
    assert_eq!(texts(&core, id), [cites.as_str(), "Rien à voir", cites.as_str()]);
}
