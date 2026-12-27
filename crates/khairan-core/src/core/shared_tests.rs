//! What another app shares with a phone (#1459), made into a note.

use super::{Core, CoreOptions, Share};
use crate::db::Db;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

fn core() -> Core {
    Core::new(Db::open_in_memory().unwrap(), CoreOptions::default()).unwrap()
}

const PNG: &[u8] = b"\x89PNG\r\n\x1a\nmade-up";

/// A folder as a phone leaves it: `share.json` and each file in a folder of its own. `json` is the content of
/// `share.json` without its braces and its items.
fn share(dir: &TempDir, id: &str, json: serde_json::Value, files: &[(&str, &[u8])]) -> PathBuf {
    let folder = dir.path().join(id);
    let mut items = Vec::new();
    for (number, (name, bytes)) in files.iter().enumerate() {
        std::fs::create_dir_all(folder.join(number.to_string())).unwrap();
        std::fs::write(folder.join(number.to_string()).join(name), bytes).unwrap();
        items.push(serde_json::json!({ "name": name, "file": format!("{number}/{name}") }));
    }
    std::fs::create_dir_all(&folder).unwrap();
    let mut whole = json;
    if whole.get("items").is_none() {
        whole["items"] = items.into();
    }
    std::fs::write(folder.join("share.json"), whole.to_string()).unwrap();
    folder
}

fn take(core: &Core, folder: &Path) -> (Option<i64>, Share) {
    let mut read = core.read_share(folder).unwrap();
    let note = core.take_share(folder, &mut read).unwrap();
    (note, read)
}

fn why(share: &Share) -> Vec<(&str, &str)> {
    share.refused.iter().map(|f| (f.name.as_str(), f.why.as_str())).collect()
}

#[test]
fn a_text_is_the_body_of_a_note_without_a_title() {
    let (core, dir) = (core(), TempDir::new().unwrap());
    let folder = share(&dir, "1-a", serde_json::json!({ "text": "Acheter des bulbes\nEt du terreau" }), &[]);
    let (note, read) = take(&core, &folder);
    let memo = core.memo(note.unwrap()).unwrap();
    assert_eq!((memo.title.as_str(), memo.body.as_str()), ("", "Acheter des bulbes\nEt du terreau"));
    assert_eq!((memo.project_id, memo.confidential), (None, false));
    assert!(read.refused.is_empty());
}

#[test]
fn a_page_gives_its_title_a_link_and_what_was_selected() {
    let (core, dir) = (core(), TempDir::new().unwrap());
    for (n, (json, body)) in [
        // An iPhone gives the address apart.
        (
            serde_json::json!({ "title": "Le potager", "url": "https://www.example.org/potager" }),
            "[example.org](https://www.example.org/potager)",
        ),
        // Android's browsers put it in the text, after what was selected.
        (
            serde_json::json!({ "title": "Le potager", "text": "\"Semer en mars\"\n https://example.org/p_(1)" }),
            "[example.org](https://example.org/p_%281%29)\n\nSemer en mars",
        ),
        (serde_json::json!({ "title": "Le potager", "text": "https://example.org/a" }), "[example.org](https://example.org/a)"),
    ]
    .into_iter()
    .enumerate()
    {
        let (note, _) = take(&core, &share(&dir, &format!("{n}-page"), json, &[]));
        let memo = core.memo(note.unwrap()).unwrap();
        assert_eq!((memo.title.as_str(), memo.body.as_str()), ("Le potager", body));
    }
}

#[test]
fn an_address_is_a_link_only_over_the_web() {
    let (core, dir) = (core(), TempDir::new().unwrap());
    for (n, address) in
        ["file:///data/khairan.db", "content://app.khairan.mobile.fileprovider/x", "javascript://a/%0Aalert(1)"].into_iter().enumerate()
    {
        let (note, _) = take(&core, &share(&dir, &format!("{n}-x"), serde_json::json!({ "url": address }), &[]));
        let body = core.memo(note.unwrap()).unwrap().body;
        assert_eq!(body, address, "kept as it was said, never a link");
    }
}

#[test]
fn images_are_one_note_in_their_order_and_another_file_names_it() {
    let (core, dir) = (core(), TempDir::new().unwrap());
    let folder = share(&dir, "1-img", serde_json::json!({}), &[("IMG_1.png", PNG), ("IMG_2 [b].png", b"\x89PNG\r\n\x1a\ntwo")]);
    let (note, _) = take(&core, &folder);
    let id = note.unwrap();
    let files = core.list_memo_files(id).unwrap();
    assert_eq!(files.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["IMG_1.png", "IMG_2 [b].png"]);
    let memo = core.memo(id).unwrap();
    assert_eq!(memo.body, format!("![IMG_1.png](steno:file/{})\n![IMG_2 \\[b\\].png](steno:file/{})", files[0].id, files[1].id));
    assert_eq!(memo.title, "IMG_1", "as a new note that a picture is added to");

    let folder = share(&dir, "2-pdf", serde_json::json!({}), &[("Plan du jardin.pdf", b"made-up")]);
    let (note, _) = take(&core, &folder);
    let memo = core.memo(note.unwrap()).unwrap();
    assert_eq!(memo.title, "Plan du jardin");
    assert!(memo.body.starts_with("[Plan du jardin.pdf](steno:file/"), "{}", memo.body);
}

#[test]
fn several_things_are_one_note() {
    let (core, dir) = (core(), TempDir::new().unwrap());
    let folder = share(&dir, "1-mix", serde_json::json!({ "text": "Vu au marché" }), &[("a.png", PNG)]);
    let (note, _) = take(&core, &folder);
    let body = core.memo(note.unwrap()).unwrap().body;
    assert!(body.starts_with("Vu au marché\n\n![a.png](steno:file/"), "{body}");
}

#[test]
fn what_cannot_be_kept_is_said_and_the_rest_is_kept() {
    let (core, dir) = (core(), TempDir::new().unwrap());
    let folder = share(&dir, "1-big", serde_json::json!({ "text": "Gardé" }), &[("grand.bin", b"x")]);
    std::fs::File::options().write(true).open(folder.join("0/grand.bin")).unwrap().set_len(20 * 1024 * 1024 + 1).unwrap();
    let (note, read) = take(&core, &folder);
    assert_eq!(core.memo(note.unwrap()).unwrap().body, "Gardé");
    assert_eq!(why(&read), [("grand.bin", "« grand.bin » dépasse 20 Mo")]);

    // What the phone itself could not copy.
    let json = serde_json::json!({ "items": [
        { "name": "film.mov", "error": "too_big" },
        { "name": "secret", "error": "unreadable" },
        { "name": "photo.jpg", "error": "no_room" },
    ], "more": 2 });
    let (note, read) = take(&core, &share(&dir, "2-none", json, &[]));
    assert_eq!(note, None, "nothing to keep: no empty note");
    assert_eq!(
        why(&read),
        [
            ("film.mov", "« film.mov » dépasse 20 Mo"),
            ("secret", "« secret » ne peut pas être lu"),
            ("photo.jpg", "il n'y a plus de place pour « photo.jpg »"),
            ("", "20 éléments au plus à la fois : le reste n'a pas été gardé"),
        ]
    );
}

#[test]
fn a_share_holds_twenty_things_and_a_mebibyte_of_text() {
    let (core, dir) = (core(), TempDir::new().unwrap());
    let names: Vec<String> = (0..23).map(|n| format!("{n}.bin")).collect();
    let files: Vec<(&str, &[u8])> = names.iter().map(|n| (n.as_str(), n.as_bytes())).collect();
    let (note, read) = take(&core, &share(&dir, "1-many", serde_json::json!({}), &files));
    assert_eq!(core.list_memo_files(note.unwrap()).unwrap().len(), 20);
    assert_eq!(why(&read), [("", "20 éléments au plus à la fois : le reste n'a pas été gardé")]);

    let long = "é".repeat(600_000);
    let (note, read) = take(&core, &share(&dir, "2-long", serde_json::json!({ "text": long, "title": "t".repeat(900) }), &[]));
    let memo = core.memo(note.unwrap()).unwrap();
    assert!(memo.body.len() <= 1024 * 1024 && memo.title.chars().count() <= 500);
    assert_eq!(why(&read), [("", "le texte est trop long : la fin n'a pas été gardée")]);
}

#[test]
fn a_name_never_reaches_outside_the_folder_of_the_share() {
    let (core, dir) = (core(), TempDir::new().unwrap());
    std::fs::write(dir.path().join("dehors.txt"), "à ne pas lire").unwrap();
    let json = serde_json::json!({ "items": [
        { "name": "a", "file": "../dehors.txt" },
        { "name": "b", "file": "0/../../dehors.txt" },
        { "name": "c", "file": dir.path().join("dehors.txt") },
        { "name": "d", "file": "0/lien" },
    ] });
    let folder = share(&dir, "1-out", json, &[]);
    std::fs::create_dir_all(folder.join("0")).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(dir.path().join("dehors.txt"), folder.join("0/lien")).unwrap();
    let (note, read) = take(&core, &folder);
    assert_eq!(note, None);
    assert_eq!(read.refused.len(), 4);
}

#[test]
fn a_share_is_never_a_note_twice() {
    let (core, dir) = (core(), TempDir::new().unwrap());
    let folder = share(&dir, "1-twice", serde_json::json!({ "text": "Une fois" }), &[("a.png", PNG), ("b.pdf", b"made-up")]);
    let (first, _) = take(&core, &folder);
    let id = first.unwrap();
    let whole = core.memo(id).unwrap().body;
    // The app ended before the folder was deleted.
    let (again, _) = take(&core, &folder);
    assert_eq!(again, first);
    assert_eq!(core.list_memo_files(id).unwrap().len(), 2);
    assert_eq!(core.memo(id).unwrap().body, whole);
    // Thrown away meanwhile: it does not come back.
    core.delete_memo(id).unwrap();
    assert_eq!(take(&core, &folder).0, None);
    assert!(core.list_memo_summaries(&Default::default()).unwrap().memos.is_empty());
}

#[test]
fn a_note_cut_short_before_its_files_gets_them_at_the_next_turn() {
    let (core, dir) = (core(), TempDir::new().unwrap());
    let folder = share(&dir, "1-cut", serde_json::json!({ "text": "Avec photos" }), &[("a.png", PNG), ("b.png", PNG)]);
    // As far as the app went before it ended: the note, and one of the two files.
    let read = core.read_share(&folder).unwrap();
    let id = core.begin_share(&folder, &read).unwrap().unwrap().0;
    core.add_memo_file_path(id, folder.join("0/a.png").to_str().unwrap()).unwrap();
    let (again, _) = take(&core, &folder);
    assert_eq!(again, Some(id));
    let files = core.list_memo_files(id).unwrap();
    assert_eq!(files.len(), 2);
    let body = core.memo(id).unwrap().body;
    for f in files {
        assert_eq!(body.matches(&format!("(steno:file/{})", f.id)).count(), 1, "{body}");
    }
}

#[test]
fn files_of_notes_alone_are_for_the_import() {
    let (core, dir) = (core(), TempDir::new().unwrap());
    let txt: (&str, &[u8]) = ("Liste.TXT", b"a");
    let md: (&str, &[u8]) = ("b.markdown", b"b");
    let zip: (&str, &[u8]) = ("c.zip", b"c");
    let read = |id: &str, json, files: &[(&str, &[u8])]| core.read_share(&share(&dir, id, json, files)).unwrap();
    assert!(read("1", serde_json::json!({ "title": "Sujet" }), &[txt, md, zip]).is_for_import());
    assert!(!read("2", serde_json::json!({}), &[txt, ("a.png", PNG)]).is_for_import());
    assert!(!read("3", serde_json::json!({ "text": "Un mot" }), &[txt]).is_for_import());
    assert!(!read("4", serde_json::json!({ "text": "Un mot" }), &[]).is_for_import());
}

#[test]
fn a_share_that_is_not_one_is_refused() {
    let (core, dir) = (core(), TempDir::new().unwrap());
    assert!(core.read_share(dir.path()).is_err());
    std::fs::write(dir.path().join("share.json"), "{").unwrap();
    assert!(core.read_share(dir.path()).is_err());
}
