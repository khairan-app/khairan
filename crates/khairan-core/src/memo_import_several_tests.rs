use super::*;
use crate::Db;
use crate::core::{Core, CoreOptions};
use std::io::Write;
use std::sync::atomic::AtomicBool;
use tempfile::TempDir;

/// Minimal valid 1×1 PNG.
const PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00,
    0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53, 0xDE, 0x00, 0x00, 0x00, 0x0C, 0x49, 0x44, 0x41, 0x54, 0x08, 0xD7, 0x63,
    0xF8, 0xCF, 0xC0, 0x00, 0x00, 0x03, 0x01, 0x01, 0x00, 0x18, 0xDD, 0x8D, 0xB0, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE,
    0x42, 0x60, 0x82,
];

fn core() -> Core {
    Core::new(Db::open_in_memory().unwrap(), CoreOptions::default()).unwrap()
}

/// `bytes` at `<dir>/<sub>/<name>`: two files of the same name, each in its own folder.
fn file(dir: &TempDir, sub: &str, name: &str, bytes: &[u8]) -> PathBuf {
    let folder = dir.path().join(sub);
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

fn archive(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut w = ::zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = ::zip::write::SimpleFileOptions::default();
    for (name, data) in entries {
        w.start_file(*name, options).unwrap();
        w.write_all(data).unwrap();
    }
    w.finish().unwrap().into_inner()
}

fn import(core: &Core, paths: &[PathBuf]) -> MemoImportOutcome {
    core.import_memo_files(paths, &MemoImportRequest::default(), &mut |_| {}, &AtomicBool::new(false)).unwrap()
}

#[test]
fn several_files_are_one_preview_and_one_import_and_given_again_create_nothing() {
    let (core, dir) = (core(), TempDir::new().unwrap());
    let zip = archive(&[("Note.md", b"# Jardin\n![](img.png)\n"), ("img.png", PNG)]);
    let paths = vec![
        file(&dir, "0", "liste.txt", b"Pommes"),
        file(&dir, "1", "liste.txt", b"Poires"),
        file(&dir, "2", "export.zip", &zip),
        file(&dir, "3", "lettre.docx", b"PK not read here"),
        file(&dir, "4", "vide.txt", b""),
    ];

    let preview = core.inspect_memo_files(&paths).unwrap();
    assert_eq!((preview.new_count, preview.existing_count, preview.error_count, preview.attachments), (3, 0, 2, 1), "{preview:?}");
    let refused: Vec<&str> = preview.items.iter().filter(|i| i.error.is_some()).map(|i| i.key.as_str()).collect();
    assert_eq!(refused, ["vide.txt", "lettre.docx"]);

    let outcome = import(&core, &paths);
    assert_eq!((outcome.created.len(), outcome.existing, outcome.attachments, outcome.failed.len()), (3, 0, 1, 2), "{outcome:?}");

    let reversed: Vec<PathBuf> = paths.iter().rev().cloned().collect();
    let preview = core.inspect_memo_files(&reversed).unwrap();
    assert_eq!((preview.new_count, preview.existing_count), (0, 3));
    let again = import(&core, &reversed);
    assert_eq!((again.created.len(), again.existing), (0, 3));
}

#[test]
fn the_same_file_chosen_twice_is_announced_once() {
    let (core, dir) = (core(), TempDir::new().unwrap());
    let paths = vec![file(&dir, "0", "a.txt", b"Pareil"), file(&dir, "1", "a.txt", b"Pareil")];
    let preview = core.inspect_memo_files(&paths).unwrap();
    assert_eq!((preview.new_count, preview.existing_count), (1, 1));
    assert_eq!(import(&core, &paths).created.len(), 1);
}

#[test]
fn a_picture_given_beside_a_note_that_shows_it_goes_with_it() {
    let (core, dir) = (core(), TempDir::new().unwrap());
    let paths = vec![file(&dir, "0", "Note.md", b"![](photo.png)"), file(&dir, "1", "photo.png", PNG)];
    let preview = core.inspect_memo_files(&paths).unwrap();
    assert_eq!((preview.new_count, preview.error_count, preview.attachments), (1, 0, 1), "{preview:?}");
    assert_eq!(import(&core, &paths).attachments, 1);
}

#[test]
fn an_archive_that_cannot_be_read_is_listed_and_the_rest_comes_in() {
    let (core, dir) = (core(), TempDir::new().unwrap());
    let big = file(&dir, "0", "trop-grande.zip", b"");
    std::fs::File::options().write(true).open(&big).unwrap().set_len(MAX_ZIP_FILE_BYTES + 1).unwrap();
    let paths = vec![big, file(&dir, "1", "abime.zip", b"not an archive"), file(&dir, "2", "a.txt", b"Bien")];
    let preview = core.inspect_memo_files(&paths).unwrap();
    assert_eq!((preview.new_count, preview.error_count), (1, 2), "{preview:?}");
    let outcome = import(&core, &paths);
    assert_eq!((outcome.created.len(), outcome.failed.len()), (1, 2));
}

#[test]
fn an_import_given_up_keeps_whole_notes_and_doing_it_again_brings_the_rest() {
    let (core, dir) = (core(), TempDir::new().unwrap());
    let zip = archive(&[("a.md", b"# A\n![](img.png)\n"), ("b.md", b"# B\n![](img.png)\n"), ("img.png", PNG)]);
    let paths = vec![file(&dir, "0", "export.zip", &zip)];
    let cancel = AtomicBool::new(false);
    let mut told = Vec::new();
    let outcome = core
        .import_memo_files(
            &paths,
            &MemoImportRequest::default(),
            &mut |done| {
                told.push(done);
                cancel.store(true, Ordering::SeqCst);
            },
            &cancel,
        )
        .unwrap();
    assert_eq!((outcome.created.len(), told), (1, vec![1]));
    assert!(core.memo(outcome.created[0]).unwrap().body.contains("steno:file/"), "the one that is in has its picture");

    let again = import(&core, &paths);
    assert_eq!((again.created.len(), again.existing), (1, 1));
}

/// The system ended the app between a note and its pictures.
#[test]
fn a_note_left_without_its_picture_gets_it_at_the_next_import() {
    let (core, dir) = (core(), TempDir::new().unwrap());
    let text: &[u8] = b"Voir [l'autre](b.md)\n![](img.png)\n";
    let zip = archive(&[("a.md", text), ("b.md", b"# B\n"), ("img.png", PNG)]);
    let paths = vec![file(&dir, "0", "export.zip", &zip)];
    let (id, _) = core
        .inner
        .db
        .insert_imported_memo(&ImportedMemo {
            title: "a",
            body: "Voir [l'autre](b.md)\n![](img.png)\n",
            project_id: None,
            confidential: false,
            created_at: "2026-01-01T10:00:00+01:00",
            updated_at: "2026-01-01T10:00:00+01:00",
            tags: &[],
            source_path: "a.md",
            content_sha256: &sha256_hex(text),
            folder_id: None,
        })
        .unwrap();

    let outcome = import(&core, &paths);
    assert_eq!((outcome.created.len(), outcome.existing), (1, 1));
    let body = core.memo(id).unwrap().body;
    assert!(body.contains("steno:file/") && body.contains("steno:note/"), "{body}");
    import(&core, &paths);
    assert_eq!(core.list_memo_files(id).unwrap().len(), 1, "attached once");
}

#[test]
fn an_empty_file_brings_no_note_but_a_title_alone_is_one() {
    let (core, dir) = (core(), TempDir::new().unwrap());
    let zip = archive(&[("blanc.md", b" \n\n"), ("Courses.md", b"---\ntitle: \"Courses\"\n---\n")]);
    let paths = vec![file(&dir, "0", "blanc.txt", b"  \n"), file(&dir, "1", "carnet.zip", &zip)];
    let preview = core.inspect_memo_files(&paths).unwrap();
    assert_eq!((preview.new_count, preview.error_count), (1, 2), "{preview:?}");
    let outcome = import(&core, &paths);
    assert_eq!((outcome.created.len(), outcome.failed.len()), (1, 2), "{outcome:?}");
    assert_eq!(core.memo(outcome.created[0]).unwrap().title, "Courses");
    assert!(outcome.failed.iter().all(|f| f.error.contains("vide") || f.error.contains("empty")), "{:?}", outcome.failed);
}
