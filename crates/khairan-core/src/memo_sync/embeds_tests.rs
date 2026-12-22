#![cfg(test)]
//! Images and files embedded by the notes of a linked folder (#1277): which file an embed means, when
//! it is read, and what stays untouched. Made-up notes of the project « Cygne ».

use super::disk::probe;
use super::plan::Scope;
use crate::Db;
use crate::core::{Core, MemoInput};
use crate::model::*;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

struct Vault {
    core: Core,
    link: i64,
    _dir: tempfile::TempDir,
    root: PathBuf,
}

/// A PNG as far as its first bytes tell, told apart by `n`.
fn png(n: u8) -> Vec<u8> {
    [b"\x89PNG\r\n\x1a\n".as_slice(), &[n; 40]].concat()
}

/// Project « Cygne » linked to a vault holding `files`, synced once.
fn vault(files: &[(&str, &[u8])]) -> Vault {
    let core = Core::new(Db::open_in_memory().unwrap(), Default::default()).unwrap();
    let project = core.create_project("Cygne").unwrap().project.id;
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap().join("Coffre");
    std::fs::create_dir_all(&root).unwrap();
    let link = core.db().insert_sync_link(&root.to_string_lossy(), Some(project), None).unwrap();
    let v = Vault { core, link, _dir: dir, root };
    for (rel, bytes) in files {
        v.put(rel, bytes);
    }
    v.pass();
    v
}

impl Vault {
    /// Writes a file, as another tool did a minute ago (it has settled).
    fn put(&self, rel: &str, bytes: &[u8]) {
        let p = self.root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, bytes).unwrap();
        self.date(rel, 60);
    }

    fn date(&self, rel: &str, seconds_ago: u64) {
        let f = std::fs::File::options().write(true).open(self.root.join(rel)).unwrap();
        f.set_modified(SystemTime::now() - Duration::from_secs(seconds_ago)).unwrap();
    }

    fn pass(&self) -> super::run::PassReport {
        self.core.reconcile_link(self.link, &Scope::All).unwrap()
    }

    /// The note of the file `rel`.
    fn id(&self, rel: &str) -> i64 {
        let paths = self.core.db().synced_paths(self.link).unwrap();
        paths.iter().find(|(_, p)| p == rel).unwrap_or_else(|| panic!("{rel}: {paths:?}")).0
    }

    fn files(&self, note: i64) -> Vec<MemoFile> {
        self.core.list_memo_files(note).unwrap()
    }

    /// The attachments of the note of `rel`: name, paths that embed it.
    fn attached(&self, rel: &str) -> Vec<(String, Vec<String>)> {
        self.files(self.id(rel)).into_iter().map(|f| (f.name, f.embeds)).collect()
    }

    fn content(&self, file: i64) -> Vec<u8> {
        let sha = self.core.db().stored_memo_file(file).unwrap().unwrap().sha256;
        std::fs::read(crate::paths::files_dir().join(sha)).unwrap()
    }

    fn errors(&self) -> Vec<(String, String)> {
        let link = self.core.db().sync_link(self.link).unwrap().unwrap();
        link.file_errors.into_iter().map(|e| (e.path, e.error)).collect()
    }

    fn write(&self, note: i64, body: &str) {
        self.core.update_memo(note, MemoInput { body: Some(body.into()), ..Default::default() }).unwrap();
    }
}

fn one(name: &str, embeds: &[&str]) -> Vec<(String, Vec<String>)> {
    vec![(name.to_string(), embeds.iter().map(ToString::to_string).collect())]
}

#[test]
fn embedded_files_become_attachments_and_the_text_stays_as_typed() {
    let text = "Vue : ![[plan.png|300]]\n\n![Le plan](Images/plan.png)\n\n![[devis.txt]]\n";
    let v = vault(&[("Visite.md", text.as_bytes()), ("Images/plan.png", &png(1)), ("devis.txt", b"Douze stands"), ("autre.png", &png(2))]);
    let id = v.id("Visite.md");
    let files = v.files(id);
    let got: Vec<_> = files.iter().map(|f| (f.name.as_str(), f.mime.as_str(), f.inline, f.embeds.clone())).collect();
    assert_eq!(
        got,
        [
            ("plan.png", "image/png", true, vec!["Images/plan.png".to_string(), "plan.png".into()]),
            ("devis.txt", "text/plain", false, vec!["devis.txt".into()]),
        ]
    );
    assert_eq!(v.content(files[0].id), png(1));
    assert_eq!(v.core.db().memo(id).unwrap().unwrap().body, text);
    assert!(std::fs::read_to_string(v.root.join("Visite.md")).unwrap().ends_with(text));
    assert_eq!(std::fs::read(v.root.join("Images/plan.png")).unwrap(), png(1));
    assert_eq!(v.errors(), []);
}

#[test]
fn an_embed_means_the_nearest_file_or_the_only_one_of_its_name() {
    let v = vault(&[
        ("Lot/Près.md", b"![[plan.png]]"),
        ("Lot/Racine.md", b"![](Images/vue.png)"),
        ("Lot/Parent.md", b"![](../Images/vue.png)"),
        ("Lot/Nom.md", b"![[SEULE.PNG]]"),
        ("Lot/Double.md", b"![[double.png]]"),
        ("Lot/plan.png", &png(1)),
        ("plan.png", &png(2)),
        ("Images/vue.png", &png(3)),
        ("Archives/seule.png", &png(4)),
        ("A/double.png", &png(5)),
        ("B/double.png", &png(6)),
    ]);
    // A pass reads a few files, the next ones the others.
    v.pass();
    assert_eq!(v.content(v.files(v.id("Lot/Près.md"))[0].id), png(1));
    assert_eq!(v.content(v.files(v.id("Lot/Racine.md"))[0].id), png(3));
    assert_eq!(v.content(v.files(v.id("Lot/Parent.md"))[0].id), png(3));
    assert_eq!(v.attached("Lot/Nom.md"), one("seule.png", &["SEULE.PNG"]));
    assert_eq!(v.attached("Lot/Double.md"), []);
}

#[test]
fn nothing_outside_the_folder_is_read() {
    let v = vault(&[("Note.md", b"x")]);
    let outside = v.root.parent().unwrap().join("dehors.png");
    std::fs::write(&outside, png(1)).unwrap();
    std::fs::create_dir_all(v.root.join(".git")).unwrap();
    std::fs::write(v.root.join(".git/cache.png"), png(2)).unwrap();
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&outside, v.root.join("lien.png")).unwrap();
        std::os::unix::fs::symlink(v.root.parent().unwrap(), v.root.join("Parent")).unwrap();
    }
    let body = format!(
        "![](../dehors.png) ![]({}) ![[lien.png]] ![[Parent/dehors.png]] ![[.git/cache.png]] ![[cache.png]] ![[dehors.png]]",
        outside.display()
    );
    v.put("Note.md", body.as_bytes());
    v.pass();
    assert_eq!(v.attached("Note.md"), []);
    // Even asked for by its path.
    #[cfg(unix)]
    for rel in ["lien.png", "Parent/dehors.png", "../dehors.png"] {
        assert!(super::disk::read_embedded(&v.root, rel, 1_000).is_err(), "{rel}");
    }
}

#[test]
fn an_image_that_comes_after_its_note_is_taken_by_the_poll() {
    let v = vault(&[("Note.md", b"![[plan.png]]")]);
    assert_eq!(v.attached("Note.md"), []);
    assert_eq!(v.core.poll_memo_sync_now(), 0);
    v.put("Images/plan.png", &png(1));
    // Still being written: a later poll.
    v.date("Images/plan.png", 0);
    assert_eq!(v.core.poll_memo_sync_now(), 0);
    v.date("Images/plan.png", 60);
    assert_eq!(v.core.poll_memo_sync_now(), 1);
    assert_eq!(v.attached("Note.md"), one("plan.png", &["plan.png"]));
    assert_eq!(v.core.poll_memo_sync_now(), 0);
}

#[test]
fn a_file_that_did_not_change_is_not_read_again() {
    let v = vault(&[("Note.md", b"![[plan.png]]"), ("Autre.md", b"![](plan.png)"), ("plan.png", &png(1))]);
    let before = v.files(v.id("Note.md"));
    let reads = probe::reads(&v.root);
    v.pass();
    assert_eq!(v.core.poll_memo_sync_now(), 0);
    assert_eq!(probe::reads(&v.root), reads);
    // Touched: read once for its two notes, the same attachment.
    v.date("plan.png", 30);
    let report = v.pass();
    assert_eq!((probe::reads(&v.root), report.attached), (reads + 1, 0));
    assert_eq!(v.files(v.id("Note.md")), before);
    v.pass();
    assert_eq!(probe::reads(&v.root), reads + 1);
}

#[test]
fn an_image_changed_on_disk_replaces_its_attachment() {
    let v = vault(&[("Note.md", b"![[plan.png]] ![](plan.png)"), ("plan.png", &png(1))]);
    let id = v.id("Note.md");
    let old = v.files(id)[0].id;
    let stored = crate::paths::files_dir().join(crate::memo_import::sha256_hex(&png(1)));
    assert!(stored.is_file());
    v.put("plan.png", &png(2));
    assert_eq!(v.core.poll_memo_sync_now(), 1);
    let files = v.files(id);
    assert_eq!((files.len(), v.content(files[0].id)), (1, png(2)));
    assert_ne!(files[0].id, old);
    assert!(!stored.exists());
}

#[test]
fn an_attachment_the_user_added_or_cites_is_not_removed_when_the_image_changes() {
    let v = vault(&[("Note.md", b"x"), ("Citée.md", b"![[plan.png]]"), ("plan.png", &png(1))]);
    // Added by hand, with the same content: the embed means it, no second copy.
    let note = v.id("Note.md");
    let mine = v.core.store_memo_file_quiet(note, "mon plan.png", &png(1)).unwrap().id;
    v.write(note, "![[plan.png]]");
    v.pass();
    assert_eq!(v.attached("Note.md"), one("mon plan.png", &["plan.png"]));
    // Made by the sync, but the text cites it too.
    let cited = v.id("Citée.md");
    let made = v.files(cited)[0].id;
    v.write(cited, &format!("![[plan.png]] [plan](steno:file/{made})"));
    v.pass();

    v.put("plan.png", &png(2));
    v.pass();
    for (id, kept) in [(note, mine), (cited, made)] {
        let files = v.files(id);
        assert_eq!((files.len(), files[0].id, files[0].embeds.len()), (2, kept, 0));
        assert_eq!((v.content(files[1].id), files[1].embeds.len()), (png(2), 1));
    }
}

#[test]
fn a_file_removed_on_either_side_is_not_removed_on_the_other() {
    let v = vault(&[("Note.md", b"![[plan.png]]"), ("Autre.md", b"![[vue.png]]"), ("plan.png", &png(1)), ("vue.png", &png(2))]);
    // Gone from the disk: the attachment stays.
    std::fs::remove_file(v.root.join("plan.png")).unwrap();
    v.pass();
    assert_eq!(v.attached("Note.md"), one("plan.png", &["plan.png"]));
    // Deleted in Khairan: the file stays, and is not taken again until it changes.
    v.core.delete_memo_file(v.files(v.id("Autre.md"))[0].id).unwrap();
    v.pass();
    assert_eq!(v.core.poll_memo_sync_now(), 0);
    assert_eq!(v.attached("Autre.md"), []);
    assert_eq!(std::fs::read(v.root.join("vue.png")).unwrap(), png(2));
    v.put("vue.png", &png(3));
    v.pass();
    assert_eq!(v.attached("Autre.md"), one("vue.png", &["vue.png"]));
}

#[test]
fn a_file_too_large_is_refused_and_told_until_it_fits() {
    let v = vault(&[("Note.md", b"![[film.png]]")]);
    let big = std::fs::File::create(v.root.join("film.png")).unwrap();
    big.set_len(crate::memo_files::MAX_BYTES as u64 + 1).unwrap();
    v.date("film.png", 60);
    let reads = probe::reads(&v.root);
    for _ in 0..2 {
        v.pass();
        assert_eq!(v.errors(), [("film.png".to_string(), "« film.png » dépasse 20 Mo".to_string())]);
    }
    assert_eq!(v.core.poll_memo_sync_now(), 0);
    assert_eq!((v.attached("Note.md"), probe::reads(&v.root)), (vec![], reads));
    // A pass about another note still tells it.
    v.core.reconcile_link(v.link, &Scope::Notes(vec![v.id("Note.md")])).unwrap();
    assert_eq!(v.errors().len(), 1);
    v.put("film.png", &png(1));
    assert_eq!(v.core.poll_memo_sync_now(), 1);
    assert_eq!((v.attached("Note.md"), v.errors()), (one("film.png", &["film.png"]), vec![]));
}

#[test]
fn nothing_is_read_for_a_confidential_note() {
    let v = vault(&[("Note.md", b"x"), ("plan.png", &png(1))]);
    let id = v.id("Note.md");
    v.core.update_memo(id, MemoInput { body: Some("![[plan.png]]".into()), confidential: Some(true), ..Default::default() }).unwrap();
    v.pass();
    assert_eq!(v.files(id), []);
    assert!(v.root.join("plan.png").is_file());
}

#[test]
fn many_images_are_taken_over_several_passes() {
    let names: Vec<String> = (0..8).map(|n| format!("plan {n}.png")).collect();
    let body: String = names.iter().map(|n| format!("![[{n}]]\n")).collect();
    let v = vault(&[("Note.md", body.as_bytes())]);
    for (n, name) in names.iter().enumerate() {
        v.put(name, &png(u8::try_from(n).unwrap()));
    }
    // Three files a pass in the tests.
    let counts: Vec<usize> = (0..4)
        .map(|_| {
            v.core.poll_memo_sync_now();
            v.files(v.id("Note.md")).len()
        })
        .collect();
    assert_eq!(counts, [3, 6, 8, 8]);
}

#[test]
fn an_embed_typed_in_khairan_gets_its_image_and_one_removed_leaves_it() {
    let v = vault(&[("Note.md", b"x"), ("plan.png", &png(1))]);
    let id = v.id("Note.md");
    let pass = || v.core.reconcile_link(v.link, &Scope::Notes(vec![id])).unwrap();
    v.write(id, "![[plan.png]]");
    let report = pass();
    assert!(report.attached == 1 && report.changed_notes());
    let first = v.files(id)[0].id;
    v.write(id, "rien");
    pass();
    assert_eq!(v.attached("Note.md"), one("plan.png", &[]));
    v.write(id, "![](plan.png)");
    pass();
    assert_eq!((v.attached("Note.md"), v.files(id)[0].id), (one("plan.png", &["plan.png"]), first));
}

#[test]
fn a_copy_of_the_note_shows_the_same_images() {
    let v = vault(&[("Note.md", b"![[plan.png]] ![](./plan.png)"), ("plan.png", &png(1))]);
    let id = v.id("Note.md");
    let copy = v.core.duplicate_memo(id).unwrap().id;
    let (from, to) = (v.files(id), v.files(copy));
    assert_eq!((to.len(), &to[0].embeds), (1, &from[0].embeds));
    assert_eq!((to[0].embeds.len(), to[0].id == from[0].id), (2, false));
    // Its own file is written, then the image read for it: still one attachment.
    v.pass();
    assert_eq!(v.files(copy), to);
}

#[test]
fn notes_written_before_the_index_are_indexed_at_the_next_opening() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("khairan.db");
    let db = Db::open(&path).unwrap();
    let core = Core::new(db.clone(), Default::default()).unwrap();
    let id = core.create_memo(MemoInput { body: Some("![[plan.png]] ![](vue.png)".into()), ..Default::default() }).unwrap().id;
    let count =
        |db: &Db| -> i64 { db.with(|c| c.query_row("SELECT COUNT(*) FROM memo_embeds WHERE memo_id=?1", [id], |r| r.get(0))).unwrap() };
    assert_eq!(count(&db), 2);
    db.with(|c| c.execute("DELETE FROM memo_embeds", [])).unwrap();
    db.with(|c| c.execute("DELETE FROM runtime WHERE key='memo_embeds_indexed'", [])).unwrap();
    drop((core, db));
    assert_eq!(count(&Db::open(&path).unwrap()), 2);
}
