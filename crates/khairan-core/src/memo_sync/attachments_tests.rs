#![cfg(test)]
//! Files attached in Khairan to the notes of a linked folder (#1277): where their copies go, what the
//! notes' files say, and what stays untouched. Made-up notes of the project « Cygne ».

use super::disk::probe;
use super::plan::Scope;
use crate::Db;
use crate::core::{Core, MemoInput};
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

struct Vault {
    core: Core,
    project: i64,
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
    let v = Vault { core, project, link, _dir: dir, root };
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

    fn id(&self, rel: &str) -> i64 {
        let paths = self.core.db().synced_paths(self.link).unwrap();
        paths.iter().find(|(_, p)| p == rel).unwrap_or_else(|| panic!("{rel}: {paths:?}")).0
    }

    fn path(&self, note: i64) -> String {
        self.core.db().synced_paths(self.link).unwrap().into_iter().find(|(id, _)| *id == note).unwrap().1
    }

    /// A note of the project, in `folder`, with an image attached and shown in its text, synced.
    fn note(&self, title: &str, folder: Option<i64>, name: &str, bytes: &[u8]) -> (i64, i64) {
        let input = MemoInput { title: Some(title.into()), project_id: Some(Some(self.project)), ..Default::default() };
        let note = self.core.create_memo(MemoInput { body: Some("Vue.".into()), ..input }).unwrap().id;
        if folder.is_some() {
            self.core.move_memo(note, folder, Some(self.project)).unwrap();
        }
        let file = self.attach(note, name, bytes);
        self.write(note, &format!("Vue : ![Plan](steno:file/{file})"));
        self.pass();
        (note, file)
    }

    fn attach(&self, note: i64, name: &str, bytes: &[u8]) -> i64 {
        self.core.store_memo_file_quiet(note, name, bytes).unwrap().id
    }

    fn write(&self, note: i64, body: &str) {
        self.core.update_memo(note, MemoInput { body: Some(body.into()), ..Default::default() }).unwrap();
    }

    fn body(&self, note: i64) -> String {
        self.core.db().memo(note).unwrap().unwrap().body
    }

    /// The text of the file `rel`, after its front matter.
    fn text(&self, rel: &str) -> String {
        let all = std::fs::read_to_string(self.root.join(rel)).unwrap();
        all.split_once("\n---\n").map_or(all.clone(), |(_, t)| t.to_string())
    }

    /// Changes the text of the file `rel`, as another editor did a minute ago.
    fn edit(&self, rel: &str, from: &str, to: &str) {
        let all = std::fs::read_to_string(self.root.join(rel)).unwrap();
        assert!(all.contains(from), "{all}");
        self.put(rel, all.replace(from, to).as_bytes());
    }

    fn bytes(&self, rel: &str) -> Option<Vec<u8>> {
        std::fs::read(self.root.join(rel)).ok()
    }

    /// The attachments of `note`: id and content.
    fn files(&self, note: i64) -> Vec<(i64, Vec<u8>)> {
        let files = self.core.list_memo_files(note).unwrap();
        files.into_iter().map(|f| (f.id, self.core.memo_file_bytes(f.id).unwrap())).collect()
    }

    fn errors(&self) -> Vec<(String, String)> {
        let link = self.core.db().sync_link(self.link).unwrap().unwrap();
        link.file_errors.into_iter().map(|e| (e.path, e.error)).collect()
    }

    fn copies(&self) -> usize {
        self.core.db().attachment_copies(self.link).unwrap().len()
    }

    /// Nothing is left to do: a pass and a poll read and write nothing.
    fn settled(&self) {
        let reads = probe::reads(&self.root);
        let report = self.pass();
        assert_eq!((report.wrote, report.changed_notes(), self.core.poll_memo_sync_now()), (0, false, 0));
        assert_eq!(probe::reads(&self.root), reads);
    }
}

#[test]
fn an_attached_file_is_copied_and_cited_by_its_path() {
    let v = vault(&[]);
    let (note, file) = v.note("Visite", None, "plan.png", &png(1));
    assert_eq!(v.bytes("attachments/plan.png"), Some(png(1)));
    assert_eq!(v.text("Visite.md"), "Vue : ![Plan](attachments/plan.png)");
    assert_eq!(v.body(note), format!("Vue : ![Plan](steno:file/{file})"));
    assert_eq!(v.errors(), []);
    v.settled();
    // Edited on disk: the note keeps the attachment's address.
    v.edit("Visite.md", "Vue :", "Vue du hall :");
    v.pass();
    assert_eq!(v.body(note), format!("Vue du hall : ![Plan](steno:file/{file})"));
    assert_eq!(v.files(note), [(file, png(1))]);
    v.settled();
}

#[test]
fn the_path_is_seen_from_the_note_and_holds_in_a_markdown_link() {
    let v = vault(&[("Lectures/Dune.md", b"x")]);
    let folder = v.core.db().memo(v.id("Lectures/Dune.md")).unwrap().unwrap().folder_id;
    let (note, file) = v.note("Visite", folder, "Schéma du hall (v2) #1.png", &png(1));
    assert_eq!(v.text("Lectures/Visite.md"), "Vue : ![Plan](../attachments/Schéma%20du%20hall%20%28v2%29%20%231.png)");
    assert_eq!(v.bytes("attachments/Schéma du hall (v2) #1.png"), Some(png(1)));
    // A link, not only an image; the same path written another way still means it.
    v.edit("Lectures/Visite.md", "![Plan](../attachments/Schéma", "[Plan](./../attachments/Sch%C3%A9ma");
    v.pass();
    assert_eq!(v.body(note), format!("Vue : [Plan](steno:file/{file})"));
    v.settled();
}

#[test]
fn copies_go_where_the_vault_keeps_its_images() {
    let v = vault(&[("Note.md", b"![[vue.png]]"), ("Médias/vue.png", &png(9))]);
    let (note, _) = v.note("Visite", None, "plan.png", &png(1));
    assert_eq!(v.text(&v.path(note)), "Vue : ![Plan](Médias/plan.png)");
    // A name the vault embeds keeps meaning the one file it means.
    let (other, _) = v.note("Autre", None, "vue.png", &png(2));
    assert_eq!(v.text(&v.path(other)), "Vue : ![Plan](Médias/vue%20%282%29.png)");
    assert_eq!(v.bytes("Médias/vue.png"), Some(png(9)));
    v.settled();
}

#[test]
fn a_name_taken_is_never_written_over() {
    let v = vault(&[("attachments/plan.png", &png(7)), ("attachments/Logo.png", &png(8))]);
    let (note, _) = v.note("Visite", None, "plan.png", &png(1));
    assert_eq!(v.text("Visite.md"), "Vue : ![Plan](attachments/plan%20%282%29.png)");
    assert_eq!((v.bytes("attachments/plan.png"), v.bytes("attachments/plan (2).png")), (Some(png(7)), Some(png(1))));
    // Two images of the same name in one note, even with the same content.
    let (a, b) = (v.attach(note, "plan.png", &png(2)), v.attach(note, "plan.png", &png(1)));
    v.write(note, &format!("![](steno:file/{a}) ![](steno:file/{b})"));
    v.pass();
    assert_eq!(v.text("Visite.md"), "![](attachments/plan%20%283%29.png) ![](attachments/plan%20%284%29.png)");
    v.settled();
}

#[test]
fn a_file_already_there_is_used_and_never_removed() {
    let v = vault(&[("attachments/plan.png", &png(1))]);
    let (_, file) = v.note("Visite", None, "plan.png", &png(1));
    assert_eq!(v.text("Visite.md"), "Vue : ![Plan](attachments/plan.png)");
    assert_eq!(std::fs::read_dir(v.root.join("attachments")).unwrap().count(), 1);
    // Nor when another note shows it too, whichever is the last to go.
    let (other, second) = v.note("Autre", None, "plan.png", &png(1));
    v.edit("Autre.md", "Vue : ", "Voir : ");
    v.pass();
    assert_eq!((v.text("Autre.md"), v.files(other).len()), ("Voir : ![Plan](attachments/plan.png)".to_string(), 1));
    for file in [file, second] {
        v.core.delete_memo_file(file).unwrap();
        v.pass();
    }
    assert_eq!((v.copies(), v.bytes("attachments/plan.png")), (0, Some(png(1))));
}

#[test]
fn a_copy_changed_on_disk_becomes_the_note_s_image() {
    let v = vault(&[]);
    let (note, first) = v.note("Visite", None, "plan.png", &png(1));
    let file = v.bytes("Visite.md");
    v.put("attachments/plan.png", &png(2));
    assert_eq!(v.core.poll_memo_sync_now(), 1);
    // The image attached in Khairan stays in the note's list.
    let files = v.files(note);
    assert_eq!((files.len(), &files[0], &files[1].1), (2, &(first, png(1)), &png(2)));
    let second = files[1].0;
    assert_eq!(v.body(note), format!("Vue : ![Plan](steno:file/{second})"));
    v.settled();
    assert_eq!(v.bytes("Visite.md"), file);
    // Changed again: the one the sync had made goes.
    v.put("attachments/plan.png", &png(3));
    assert_eq!(v.core.poll_memo_sync_now(), 1);
    let files = v.files(note);
    assert_eq!((files.len(), files[0].0, &files[1].1), (2, first, &png(3)));
    assert_eq!(v.body(note), format!("Vue : ![Plan](steno:file/{})", files[1].0));
    // Touched only: nothing new.
    v.date("attachments/plan.png", 30);
    v.pass();
    assert_eq!(v.files(note), files);
    v.settled();
}

#[test]
fn a_note_being_typed_in_waits_for_its_changed_image() {
    let v = vault(&[]);
    let (note, first) = v.note("Visite", None, "plan.png", &png(1));
    v.put("attachments/plan.png", &png(2));
    let rows = v.core.db().attachment_copies(v.link).unwrap();
    let view = super::disk::walk_for(&v.root, &super::attachments::names(&rows).collect());
    let take = |quiet| v.core.take_copies(v.link, &v.root, &view, &rows, false, quiet).unwrap();
    assert_eq!(take(Duration::from_secs(3600)), 0);
    assert_eq!(v.files(note), [(first, png(1))]);
    // Not forgotten.
    assert_eq!(v.core.poll_memo_sync_now(), 1);
    assert_eq!(v.files(note).len(), 2);
}

#[test]
fn a_copy_too_large_is_refused_and_told_until_it_fits() {
    let v = vault(&[]);
    let (note, first) = v.note("Visite", None, "plan.png", &png(1));
    std::fs::File::create(v.root.join("attachments/plan.png")).unwrap().set_len(crate::memo_files::MAX_BYTES as u64 + 1).unwrap();
    v.date("attachments/plan.png", 60);
    for _ in 0..2 {
        v.pass();
        assert_eq!(v.errors(), [("attachments/plan.png".to_string(), "« plan.png » dépasse 20 Mo".to_string())]);
    }
    assert_eq!(v.core.poll_memo_sync_now(), 0);
    assert_eq!(v.files(note), [(first, png(1))]);
    v.put("attachments/plan.png", &png(2));
    assert_eq!(v.core.poll_memo_sync_now(), 1);
    assert_eq!((v.files(note).len(), v.errors()), (2, vec![]));
}

#[test]
fn a_copy_removed_on_disk_stays_removed_and_the_attachment_stays() {
    let v = vault(&[]);
    let (note, file) = v.note("Visite", None, "plan.png", &png(1));
    std::fs::remove_file(v.root.join("attachments/plan.png")).unwrap();
    v.pass();
    v.write(note, &format!("Encore : ![Plan](steno:file/{file})"));
    v.pass();
    assert_eq!((v.bytes("attachments/plan.png"), v.files(note)), (None, vec![(file, png(1))]));
    assert_eq!(v.errors(), []);
}

#[test]
fn a_note_that_gets_its_file_again_has_its_image_again() {
    let v = vault(&[]);
    let (note, file) = v.note("Visite", None, "plan.png", &png(1));
    v.note("Autre", None, "vue.png", &png(2));
    let removes_both = || ["Visite.md", "attachments/plan.png"].map(|rel| std::fs::remove_file(v.root.join(rel)).unwrap());
    // Its files deleted by the user, who then brings the note back in Khairan.
    removes_both();
    v.pass();
    v.core.restore_memo(note).unwrap();
    v.pass();
    assert_eq!((v.text("Visite.md").as_str(), v.bytes("attachments/plan.png")), ("Vue : ![Plan](attachments/plan.png)", Some(png(1))));
    v.settled();
    // Written in here before the files are seen to be gone.
    removes_both();
    v.write(note, &format!("{} Relu.", v.body(note)));
    v.pass();
    let is_there = ("Vue : ![Plan](attachments/plan.png) Relu.", Some(png(1)));
    assert_eq!((v.text("Visite.md").as_str(), v.bytes("attachments/plan.png")), is_there);
    assert_eq!((v.files(note), v.copies()), (vec![(file, png(1))], 2));
    v.settled();
    // The one that the sync made from the changed file: the next change takes its place, as before.
    let changes = |n: u8| {
        v.put("attachments/plan.png", &png(n));
        assert_eq!(v.core.poll_memo_sync_now(), 1);
        v.files(note).into_iter().map(|(_, bytes)| bytes).collect::<Vec<_>>()
    };
    assert_eq!(changes(3), [png(1), png(3)]);
    removes_both();
    v.write(note, &v.body(note).replace("Relu", "Revu"));
    v.pass();
    assert_eq!(changes(4), [png(1), png(4)]);
}

/// It waits for its copy, as one that never had any.
#[test]
fn an_image_that_cannot_come_back_is_told_and_tried_again() {
    let v = vault(&[]);
    let (note, file) = v.note("Visite", None, "plan.png", &png(1));
    // The folder is not empty without them.
    v.put("Autre.md", b"Une ligne.");
    v.pass();
    std::fs::remove_file(v.root.join("Visite.md")).unwrap();
    std::fs::remove_dir_all(v.root.join("attachments")).unwrap();
    v.put("attachments", b"un fichier, pas un dossier");
    v.write(note, &format!("Encore : ![Plan](steno:file/{file})"));
    v.pass();
    assert_eq!((v.text("Visite.md"), v.errors().len()), (format!("Encore : ![Plan](steno:file/{file})"), 1));
    std::fs::remove_file(v.root.join("attachments")).unwrap();
    v.pass();
    assert_eq!((v.text("Visite.md").as_str(), v.errors()), ("Encore : ![Plan](attachments/plan.png)", vec![]));
    assert_eq!(v.bytes("attachments/plan.png"), Some(png(1)));
    v.settled();
}

#[test]
fn paths_follow_a_note_moved_on_either_side() {
    let v = vault(&[("Lectures/Dune.md", b"x")]);
    let (note, file) = v.note("Visite", None, "plan.png", &png(1));
    let address = format!("Vue : ![Plan](steno:file/{file})");
    // In Khairan.
    let folder = v.core.db().memo(v.id("Lectures/Dune.md")).unwrap().unwrap().folder_id;
    v.core.move_memo(note, folder, Some(v.project)).unwrap();
    v.pass();
    assert_eq!(v.text("Lectures/Visite.md"), "Vue : ![Plan](../attachments/plan.png)");
    v.settled();
    // On disk, by a tool that knows nothing of links, two folders down.
    std::fs::create_dir_all(v.root.join("Lectures/2026")).unwrap();
    std::fs::rename(v.root.join("Lectures/Visite.md"), v.root.join("Lectures/2026/Visite.md")).unwrap();
    v.pass();
    assert_eq!((v.path(note).as_str(), v.body(note)), ("Lectures/2026/Visite.md", address.clone()));
    assert_eq!(v.text("Lectures/2026/Visite.md"), "Vue : ![Plan](../../attachments/plan.png)");
    v.settled();
    // By Obsidian, that writes the new path itself.
    v.edit("Lectures/2026/Visite.md", "../../attachments", "attachments");
    std::fs::rename(v.root.join("Lectures/2026/Visite.md"), v.root.join("Visite.md")).unwrap();
    v.pass();
    assert_eq!((v.text("Visite.md"), v.body(note)), ("Vue : ![Plan](attachments/plan.png)".to_string(), address));
    assert_eq!(v.files(note).len(), 1);
    v.settled();
}

#[test]
fn a_copy_moved_with_its_note_or_alone_stays_the_same_attachment() {
    let v = vault(&[]);
    let (note, file) = v.note("Visite", None, "plan.png", &png(1));
    // The image moved by Obsidian, which updates the link.
    std::fs::create_dir_all(v.root.join("Médias")).unwrap();
    std::fs::rename(v.root.join("attachments/plan.png"), v.root.join("Médias/hall.png")).unwrap();
    v.edit("Visite.md", "attachments/plan.png", "Médias/hall.png");
    v.pass();
    let address = format!("Vue : ![Plan](steno:file/{file})");
    assert_eq!((v.body(note), v.files(note)), (address.clone(), vec![(file, png(1))]));
    v.settled();
    // The whole folder renamed: the path the file holds is right already.
    std::fs::create_dir_all(v.root.join("Projet")).unwrap();
    for name in ["Médias", "Visite.md"] {
        std::fs::rename(v.root.join(name), v.root.join("Projet").join(name)).unwrap();
    }
    v.pass();
    assert_eq!((v.body(note), v.text("Projet/Visite.md")), (address, "Vue : ![Plan](Médias/hall.png)".to_string()));
    v.settled();
}

#[test]
fn a_deleted_attachment_takes_its_copy_to_the_vault_s_trash() {
    let v = vault(&[(".trash/vieux.md", b"x")]);
    let (_, file) = v.note("Visite", None, "plan.png", &png(1));
    let (other, shared) = v.note("Autre", None, "plan.png", &png(1));
    // Two notes, one file.
    assert_eq!(v.text(&v.path(other)), "Vue : ![Plan](attachments/plan.png)");
    v.core.delete_memo_file(file).unwrap();
    v.pass();
    assert_eq!(v.bytes("attachments/plan.png"), Some(png(1)));
    v.core.delete_memo_file(shared).unwrap();
    v.pass();
    assert_eq!((v.bytes("attachments/plan.png"), v.bytes(".trash/plan.png"), v.copies()), (None, Some(png(1)), 0));
}

#[test]
fn a_copy_changed_or_embedded_by_another_note_is_not_removed() {
    let v = vault(&[]);
    let (_, file) = v.note("Visite", None, "plan.png", &png(1));
    v.put("Note.md", b"![[plan.png]]");
    v.pass();
    v.core.delete_memo_file(file).unwrap();
    v.pass();
    assert_eq!((v.bytes("attachments/plan.png"), v.copies()), (Some(png(1)), 0));

    let (_, file) = v.note("Autre", None, "vue.png", &png(2));
    v.core.delete_memo_file(file).unwrap();
    v.put("attachments/vue.png", &png(3));
    v.pass();
    assert_eq!((v.bytes("attachments/vue.png"), v.copies()), (Some(png(3)), 0));
}

#[test]
fn copies_stay_while_their_note_is_in_the_trash() {
    let v = vault(&[]);
    let (note, file) = v.note("Visite", None, "plan.png", &png(1));
    v.core.delete_memo(note).unwrap();
    v.pass();
    assert_eq!((v.bytes("Visite.md"), v.bytes("attachments/plan.png")), (None, Some(png(1))));
    v.core.restore_memo(note).unwrap();
    v.pass();
    assert_eq!(v.text("Visite.md"), "Vue : ![Plan](attachments/plan.png)");
    assert_eq!(v.files(note), [(file, png(1))]);
    v.settled();
    // Deleted for good.
    v.core.delete_memo(note).unwrap();
    v.pass();
    v.core.empty_memo_trash().unwrap();
    v.pass();
    assert_eq!((v.bytes("attachments/plan.png"), v.copies()), (None, 0));
}

#[test]
fn a_note_that_leaves_the_folder_takes_its_copy_away() {
    let v = vault(&[]);
    let (note, _) = v.note("Visite", None, "plan.png", &png(1));
    v.core.move_memo(note, None, None).unwrap();
    v.pass();
    assert_eq!((v.bytes("Visite.md"), v.bytes("attachments/plan.png"), v.copies()), (None, None, 0));
}

#[test]
fn nothing_of_a_confidential_note_stays_in_the_folder() {
    let v = vault(&[(".trash/vieux.md", b"x")]);
    let (note, file) = v.note("Visite", None, "plan.png", &png(1));
    let secret = |note, on| v.core.update_memo(note, MemoInput { confidential: Some(on), ..Default::default() }).unwrap();
    secret(note, true);
    v.pass();
    assert_eq!((v.bytes("Visite.md"), v.bytes("attachments/plan.png"), v.bytes(".trash/plan.png")), (None, None, None));
    // An image added meanwhile is not copied either.
    let more = v.attach(note, "vue.png", &png(2));
    v.write(note, &format!("![](steno:file/{file}) ![](steno:file/{more})"));
    v.pass();
    assert_eq!((v.bytes("attachments/vue.png"), v.copies()), (None, 0));
    secret(note, false);
    v.pass();
    assert_eq!(v.text("Visite.md"), "![](attachments/plan.png) ![](attachments/vue.png)");
    // Changed on disk just before: the change goes to the note, then the file goes.
    v.put("attachments/plan.png", &png(3));
    secret(note, true);
    v.pass();
    assert_eq!((v.bytes("attachments/plan.png"), v.bytes("attachments/vue.png"), v.copies()), (None, None, 0));
    assert!(v.files(note).iter().any(|(_, b)| *b == png(3)));
}

#[test]
fn a_file_a_public_note_uses_stays_when_another_becomes_confidential() {
    let v = vault(&[]);
    let (secret, _) = v.note("Visite", None, "plan.png", &png(1));
    let (public, _) = v.note("Autre", None, "plan.png", &png(1));
    v.core.update_memo(secret, MemoInput { confidential: Some(true), ..Default::default() }).unwrap();
    v.pass();
    assert_eq!((v.bytes("Visite.md"), v.bytes("attachments/plan.png")), (None, Some(png(1))));
    assert_eq!(v.text(&v.path(public)), "Vue : ![Plan](attachments/plan.png)");
    v.settled();
}

/// Two notes with the same image share its copy. The one it was written for loses the image in the very pass that gives the other
/// its own.
#[test]
fn a_copy_that_goes_from_a_note_to_another_is_still_khairan_s() {
    let v = vault(&[]);
    let (_, plan) = v.note("Budget", None, "plan.png", &png(1));
    v.core.delete_memo_file(plan).unwrap();
    let (devis, _) = v.note("Devis", None, "plan.png", &png(1));
    assert_eq!((v.text("Devis.md").as_str(), v.bytes("attachments/plan.png")), ("Vue : ![Plan](attachments/plan.png)", Some(png(1))));
    v.core.update_memo(devis, MemoInput { confidential: Some(true), ..Default::default() }).unwrap();
    v.pass();
    assert_eq!((v.bytes("attachments/plan.png"), v.copies()), (None, 0));
}

/// A pass reads a few images at most, and the others wait for the next ones: nor are they taken out of the folder meanwhile.
#[test]
fn an_image_that_is_still_to_be_read_stays_in_the_folder() {
    let v = vault(&[]);
    let (visite, _) = v.note("Visite", None, "plan.png", &png(9));
    let mut shows = String::new();
    for n in 0..super::embeds::MAX_FILES {
        let name = format!("attachments/a{n}.png");
        v.put(&name, &png(u8::try_from(n).unwrap()));
        shows += &format!("![]({name}) ");
    }
    v.put("Copie.md", format!("{shows}![](attachments/plan.png)").as_bytes());
    v.core.delete_memo(visite).unwrap();
    v.core.permanently_delete_memo(visite).unwrap();
    for left in [1, 0] {
        v.pass();
        assert_eq!(v.bytes("attachments/plan.png"), Some(png(9)), "{left} still to be read");
        assert_eq!(v.files(v.id("Copie.md")).len(), super::embeds::MAX_FILES + 1 - left);
    }
}

#[test]
fn a_folder_linked_again_finds_its_attachments() {
    let mut v = vault(&[]);
    let (note, file) = v.note("Visite", None, "plan.png", &png(1));
    v.core.db().delete_sync_link(v.link).unwrap();
    v.link = v.core.db().insert_sync_link(&v.root.to_string_lossy(), Some(v.project), None).unwrap();
    let report = v.pass();
    assert_eq!(report.conflicts, []);
    assert_eq!((v.body(note), v.files(note)), (format!("Vue : ![Plan](steno:file/{file})"), vec![(file, png(1))]));
    assert_eq!((v.copies(), std::fs::read_dir(v.root.join("attachments")).unwrap().count()), (1, 1));
    v.settled();
}

#[test]
fn files_synced_before_attachments_were_copied_are_written_again() {
    let v = vault(&[]);
    let (note, file) = v.note("Visite", None, "plan.png", &png(1));
    // As an earlier version left it.
    std::fs::remove_dir_all(v.root.join("attachments")).unwrap();
    v.edit("Visite.md", "attachments/plan.png", &format!("steno:file/{file}"));
    v.pass();
    v.core.db().forget_attachment_copy(v.link, note, file).unwrap();
    assert_eq!(v.text("Visite.md"), format!("Vue : ![Plan](steno:file/{file})"));
    v.pass();
    assert_eq!((v.text("Visite.md"), v.bytes("attachments/plan.png")), ("Vue : ![Plan](attachments/plan.png)".into(), Some(png(1))));
    assert_eq!(v.body(note), format!("Vue : ![Plan](steno:file/{file})"));
    v.settled();
}

#[test]
fn an_attachment_that_cannot_be_copied_is_told_and_tried_again() {
    let v = vault(&[("attachments", b"un fichier, pas un dossier")]);
    let (note, file) = v.note("Visite", None, "plan.png", &png(1));
    assert_eq!(v.text("Visite.md"), format!("Vue : ![Plan](steno:file/{file})"));
    let errors = v.errors();
    assert_eq!((errors.len(), errors[0].0.as_str()), (1, "plan.png"));
    std::fs::remove_file(v.root.join("attachments")).unwrap();
    v.pass();
    assert_eq!((v.text("Visite.md"), v.errors()), ("Vue : ![Plan](attachments/plan.png)".into(), vec![]));
    assert_eq!(v.body(note), format!("Vue : ![Plan](steno:file/{file})"));
    v.settled();
}

#[test]
fn a_markdown_attachment_does_not_become_a_note() {
    let v = vault(&[]);
    let (_, file) = v.note("Visite", None, "compte rendu.md", b"# Rien");
    assert_eq!(v.text("Visite.md"), format!("Vue : ![Plan](steno:file/{file})"));
    assert_eq!((v.copies(), v.errors()), (0, vec![]));
    v.settled();
    assert_eq!(v.core.db().synced_paths(v.link).unwrap().len(), 1);
}

#[test]
fn only_the_note_s_own_attachments_are_copied() {
    let v = vault(&[]);
    let (_, file) = v.note("Visite", None, "plan.png", &png(1));
    let (other, _) = v.note("Autre", None, "vue.png", &png(2));
    v.write(other, &format!("![](steno:file/{file}) `![](steno:file/{file})`"));
    v.pass();
    assert_eq!(v.text("Autre.md"), v.body(other));
    // A file of the folder cannot take one either.
    v.edit("Autre.md", " `", " [x](steno:file/999) `");
    v.pass();
    assert_eq!(v.body(other), format!("![](steno:file/{file}) x `![](steno:file/{file})`"));
}

#[test]
fn a_conflict_keeps_the_image_on_both_sides() {
    let v = vault(&[]);
    let (note, file) = v.note("Visite", None, "plan.png", &png(1));
    v.edit("Visite.md", "Vue :", "Vue du fichier :");
    v.write(note, &format!("Vue de Khairan : ![Plan](steno:file/{file})"));
    let report = v.pass();
    let copy = report.conflicts[0].1;
    v.pass();
    assert_eq!(v.text("Visite.md"), "Vue de Khairan : ![Plan](attachments/plan.png)");
    assert_eq!(v.text(&v.path(copy)), "Vue du fichier : ![Plan](attachments/plan.png)");
    assert_eq!(v.files(copy).iter().map(|f| &f.1).collect::<Vec<_>>(), [&png(1)]);
    v.settled();
}

#[test]
fn a_file_moved_to_another_linked_folder_brings_its_image() {
    let mut v = vault(&[]);
    let (note, file) = v.note("Visite", None, "plan.png", &png(1));
    let second = v.core.create_project("Cygne bis").unwrap().project.id;
    let root = v.root.parent().unwrap().join("Second");
    std::fs::create_dir_all(root.join("Notes")).unwrap();
    let link = v.core.db().insert_sync_link(&root.to_string_lossy(), Some(second), None).unwrap();
    v.core.reconcile_link(link, &Scope::All).unwrap();
    std::fs::rename(v.root.join("Visite.md"), root.join("Notes/Visite.md")).unwrap();
    v.core.reconcile_link(link, &Scope::All).unwrap();
    assert_eq!((v.body(note), v.files(note)), (format!("Vue : ![Plan](steno:file/{file})"), vec![(file, png(1))]));
    assert_eq!(std::fs::read(root.join("attachments/plan.png")).unwrap(), png(1));
    // Its copy in the first folder has no reason to stay.
    v.pass();
    assert_eq!((v.bytes("attachments/plan.png"), v.copies()), (None, 0));
    (v.link, v.root) = (link, root);
    assert_eq!(v.text("Notes/Visite.md"), "Vue : ![Plan](../attachments/plan.png)");
    v.settled();
}
