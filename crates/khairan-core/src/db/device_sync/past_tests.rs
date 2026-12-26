//! What each note was here, by which a file that is late is told from one the user wrote in.

use super::Said;
use super::testing::*;
use crate::db::memo_sync::Stray;
use crate::db::memos::MemoChange;
use crate::device_sync::state::Kind;

fn retitle(d: &Device, note: i64, title: &str) {
    ignore(d.update_memo(note, &MemoChange { title: Some(title), ..Default::default() }).unwrap());
}

/// Whether the note `note` of `d` once said each of `texts`.
fn said(d: &Device, note: i64, texts: &[&str]) -> Vec<bool> {
    let past = d.sync_past_of(note).unwrap();
    texts.iter().map(|text| past.has(Said::Text(text))).collect()
}

#[test]
fn what_a_note_was_is_known_on_every_device_that_had_it() {
    let (a, b) = pair();
    let note = note_in(&a, "Devis", "Trois postes.", None, None);
    a.set_memo_tags(note, &["Chantier".into()]).unwrap();
    sync(&a, &b);
    let there = b.same(&a, Kind::Note, note);
    write(&a, note, "Quatre postes.");
    retitle(&a, note, "Devis : lot 1");
    a.set_memo_tags(note, &[]).unwrap();
    sync(&a, &b);
    write(&b, there, "Cinq postes.");
    sync(&a, &b);
    for (d, note) in [(&a, note), (&b, there)] {
        assert_eq!(said(d, note, &["Trois postes.", "Quatre postes.", "Cinq postes.", "Six postes."]), [true, true, true, false]);
        let past = d.sync_past_of(note).unwrap();
        let titles = ["Devis", "Devis : lot 1", "Trois postes."].map(|title| past.has(Said::Title(title)));
        assert_eq!(titles, [true, true, false], "a text is no title");
        // As its file is called, where some characters are not.
        assert!(past.has(Said::Title(
            crate::memo_sync::format::note_file_name("Devis : lot 1", "", &mut Default::default()).trim_end_matches(".md")
        )));
        let tags = [&["chantier".to_string()][..], &[], &["Autre".to_string()][..]].map(|tags| past.has(Said::Tags(tags)));
        assert_eq!(tags, [true, true, false]);
    }
}

/// The two were one database once, and each user wrote there since: the text of the second is replaced as soon as it reads the
/// other.
#[test]
fn what_a_note_was_before_the_devices_were_linked_is_known_too() {
    let on = |day: u32, text: &'static str| {
        move |db: &crate::db::Db, note: &i64| {
            write(db, *note, text);
            run(db, "UPDATE memos SET updated_at=?1", &[&format!("2026-12-{day:02}T09:00:00+01:00")]);
        }
    };
    let made = |db: &crate::db::Db| note_in(db, "Devis", "Trois postes.", None, None);
    let (a, b, note, _dir) = super::joining_tests::copied(made, on(3, "Quatre postes."), on(2, "Cinq postes."));
    sync(&a, &b);
    assert_eq!(text_of(&b, note).1, "Quatre postes.");
    assert_eq!(said(&b, note, &["Quatre postes.", "Cinq postes."]), [true, true]);
}

#[test]
fn a_text_is_known_by_its_words_whatever_its_links_point_at() {
    let (a, b) = pair();
    let other = note_in(&a, "Cadre", "Une ligne.", None, None);
    let note = note_in(&a, "Devis", &format!("Voir [Cadre](steno:note/{other})."), None, None);
    let imported = note_in(&a, "Notice", "```yaml\nstatus: brouillon\n```\n\nDeux lignes.", None, None);
    sync(&a, &b);
    write(&a, note, "Plus rien.");
    sync(&a, &b);
    assert_eq!(said(&a, note, &["Voir [Cadre](steno:note/987).", "Voir Cadre."]), [true, false]);
    assert_eq!(said(&a, imported, &["Deux lignes."]), [true], "as its file says it");
}

/// Nor is a digest of it: of a short text, that says what it is.
#[test]
fn nothing_is_kept_of_what_was_written_while_it_is_confidential() {
    let (a, b) = pair();
    let note = note_in(&a, "Devis", "Trois postes.", None, None);
    sync(&a, &b);
    lock(&a, note, true);
    write(&a, note, "Douze mille.");
    sync(&a, &b);
    write(&a, note, "Quatre postes.");
    lock(&a, note, false);
    sync(&a, &b);
    assert_eq!(said(&a, note, &["Trois postes.", "Douze mille.", "Quatre postes."]), [true, false, true]);
}

#[test]
fn a_device_that_exchanges_nothing_remembers_nothing() {
    let db = crate::db::Db::open_in_memory().unwrap();
    let note = note_in(&db, "Devis", "Trois postes.", None, None);
    write(&db, note, "Quatre postes.");
    assert!(!db.sync_past_of(note).unwrap().has(Said::Text("Trois postes.")));
    assert_eq!(db.sync_strays(&["6f1c2a3b-4d5e-4f60-8a7b-9c0d1e2f3a4b".into()]).unwrap().len(), 0);
}

#[test]
fn what_is_remembered_of_a_note_is_bounded_and_goes_with_it() {
    const MOST: i64 = 40_000;
    let (a, _) = pair();
    let note = note_in(&a, "devis", "devis", None, None);
    capture(&a);
    let size = || column(&a, "SELECT length(digests) FROM sync_note_past").iter().map(|n| n.parse().unwrap()).collect::<Vec<i64>>();
    assert_eq!(size(), [24], "its title, its text and its tags, each for itself");
    for title in ["cadre", "devis"] {
        retitle(&a, note, title);
        capture(&a);
    }
    assert_eq!(size(), [32], "once each");
    // The oldest first.
    run(&a, "UPDATE sync_note_past SET digests = CAST(digests || zeroblob(?1 - 32) AS BLOB)", &[&MOST]);
    assert_eq!(said(&a, note, &["devis"]), [true]);
    write(&a, note, "Quatre postes.");
    capture(&a);
    assert_eq!((size(), said(&a, note, &["devis", "Quatre postes."])), (vec![MOST], vec![false, true]));
    erase(&a, note);
    capture(&a);
    assert_eq!(size(), Vec::<i64>::new());
}

/// The notes that the files of a folder name, wherever they are.
#[test]
fn a_note_that_is_not_in_the_folder_is_known_dead_or_alive() {
    let (a, b) = pair();
    let notes = ["Devis", "Cadre", "Lots", "Salaires", "Primes"].map(|title| note_in(&a, title, "Une ligne.", None, None));
    let [_, trashed, gone, secret, apart] = notes;
    sync(&a, &b);
    let uids = notes.map(|note| a.uid(Kind::Note, note));
    a.trash_memo(trashed).unwrap();
    erase(&a, gone);
    lock(&a, secret, true);
    capture(&a);
    erase(&a, secret);
    // Neither knew what the other did: the second computer keeps it to itself.
    lock(&b, b.same(&a, Kind::Note, apart), true);
    erase(&a, apart);
    sync(&a, &b);
    assert!(matches!(a.sync_strays(&uids).unwrap().get(&uids[4]), Some(Stray::Gone { was_secret: true, .. })));
    let mut asked = uids[..4].to_vec();
    asked.push("6f1c2a3b-4d5e-4f60-8a7b-9c0d1e2f3a4b".into());
    let found = b.sync_strays(&asked).unwrap();
    let on_b =
        |uid: &str| column(&b, &format!("SELECT id FROM memos WHERE uid='{uid}'")).first().map(|id| Stray::Here(id.parse().unwrap()));
    assert_eq!((found.get(&uids[0]).copied(), found.get(&uids[1]).copied()), (on_b(&uids[0]), on_b(&uids[1])));
    assert!(matches!(found.get(&uids[2]), Some(Stray::Gone { was_secret: false, .. })));
    assert!(matches!(found.get(&uids[3]), Some(Stray::Gone { was_secret: true, .. })));
    assert_eq!(found.len(), 4, "nobody ever heard of the last one");
}
