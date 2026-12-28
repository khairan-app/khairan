use super::*;
use crate::Db;
use crate::core::{Core, CoreOptions};
use crate::events::CoreEvent;
use crate::model::LinkKind;
use std::io::Write;
use tempfile::TempDir;

/// Minimal valid 1×1 PNG (67 bytes), recognised as `image/png` by `memo_files`.
const TINY_PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00,
    0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53, 0xDE, 0x00, 0x00, 0x00, 0x0C, 0x49, 0x44, 0x41, 0x54, 0x08, 0xD7, 0x63,
    0xF8, 0xCF, 0xC0, 0x00, 0x00, 0x03, 0x01, 0x01, 0x00, 0x18, 0xDD, 0x8D, 0xB0, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE,
    0x42, 0x60, 0x82,
];

fn write_file(root: &Path, rel: &str, bytes: &[u8]) {
    let full = root.join(rel);
    if let Some(parent) = full.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(full, bytes).unwrap();
}

fn core_in_memory() -> Core {
    Core::new(Db::open_in_memory().unwrap(), CoreOptions::default()).unwrap()
}

#[test]
fn obsidian_vault_imports_front_matter_links_attachments_and_preserves_dates() {
    let core = core_in_memory();
    let dir = TempDir::new().unwrap();
    let root = dir.path();

    // Hidden Obsidian metadata & trash must be skipped.
    write_file(root, ".obsidian/workspace.md", b"# Hidden config");
    write_file(root, ".trash/deleted.md", b"# Deleted note");

    // Attachments (one in vault attachments folder, one next to a note).
    write_file(root, "attachments/diagram.png", TINY_PNG);
    write_file(root, "sub/spec.pdf", b"%PDF-1.4\nhello");

    // Note A: full front matter + unknown key containing triple backticks + wikilinks + embeds.
    write_file(
        root,
        "Plan.md",
        b"---\n\
          title: \"Plan Q3\"\n\
          created: 2026-04-01T09:15:00+02:00\n\
          updated: 2026-04-05T18:30:00+02:00\n\
          tags:\n\
            - #roadmap\n\
            - \"Equipe Produit\"\n\
          status: active\n\
          snippet: \"contains ``` triple backticks\"\n\
          ---\n\
          Voir [[Architecture|l'archi]] et [[sub/Detail#Budget]] et [[Introuvable]].\n\
          Schema : ![[diagram.png]]\n\
          Code ignore : `[[Architecture]]`\n\
          ```\n\
          [[Architecture]]\n\
          ```\n",
    );

    // Note B: inline tags, `date` field, Markdown relative link to Note C and attachment.
    write_file(
        root,
        "Architecture.md",
        b"---\n\
          date: 2026-03-20\n\
          tags: [tech, #roadmap]\n\
          ---\n\
          # Architecture cible\n\
          Lire [le detail](sub/Detail.md) et [la spec](sub/spec.pdf).\n",
    );

    // Note C: Apple Notes style leading H1, no front matter.
    write_file(root, "sub/Detail.md", b"# Detail budgetaire\nRetour vers [[Plan]].\n");

    let path = root.to_str().unwrap().to_owned();
    let preview = core.inspect_memo_import(&path).unwrap();
    assert_eq!(preview.source, "folder");
    assert_eq!(preview.items.len(), 3);
    assert_eq!(preview.new_count, 3);
    assert_eq!(preview.existing_count, 0);
    assert_eq!(preview.error_count, 0);
    assert_eq!(preview.links_converted, 4); // Plan->Arch, Plan->Detail, Arch->Detail, Detail->Plan
    assert_eq!(preview.unresolved_links, 1); // [[Introuvable]]
    assert_eq!(preview.attachments, 2); // diagram.png + spec.pdf

    let mut rx = core.subscribe();
    let outcome = core.import_memos(&MemoImportRequest { path: path.clone(), ..Default::default() }).unwrap();
    assert_eq!(outcome.created.len(), 3);
    assert_eq!(outcome.existing, 0);
    assert_eq!(outcome.attachments, 2);
    assert_eq!(outcome.links_converted, 4);
    assert!(outcome.failed.is_empty());

    // Exactly one MemosChanged::many() event emitted for the whole batch.
    let mut memo_events = 0;
    while let Ok(ev) = rx.try_recv() {
        if matches!(ev, CoreEvent::Memos(_)) {
            memo_events += 1;
        }
    }
    assert_eq!(memo_events, 1);

    let memos: HashMap<String, crate::model::Memo> =
        outcome.created.iter().map(|&id| core.memo(id).unwrap()).map(|m| (m.title.clone(), m)).collect();

    let plan = &memos["Plan Q3"];
    let arch = &memos["Architecture cible"];
    let detail = &memos["Detail budgetaire"];

    assert_eq!(plan.source, "imported");
    assert_eq!(plan.created_at, "2026-04-01T09:15:00+02:00");
    assert_eq!(plan.updated_at, "2026-04-05T18:30:00+02:00", "updated_at preserved across pass-2 rewrite");
    assert_eq!(plan.tags, vec!["Equipe Produit", "roadmap"]);

    // Unknown front matter fenced with 4 backticks because content contained ```.
    assert!(plan.body.starts_with("````yaml\nstatus: active\nsnippet: \"contains ``` triple backticks\"\n````\n\n"), "{}", plan.body);
    assert!(plan.body.contains(&format!("[l'archi](steno:note/{})", arch.id)));
    assert!(plan.body.contains(&format!("[sub/Detail#Budget](steno:note/{})", detail.id)));
    assert!(plan.body.contains("et Introuvable."), "unresolved wikilink became plain text: {}", plan.body);
    assert!(plan.body.contains("`[[Architecture]]`"), "inline code left untouched");

    // Inline PNG embedded with `!`.
    let plan_files = core.list_memo_files(plan.id).unwrap();
    assert_eq!(plan_files.len(), 1);
    assert!(plan_files[0].inline);
    assert!(plan.body.contains(&format!("![diagram.png](steno:file/{})", plan_files[0].id)));

    // PDF linked without `!` and H1 stripped from Architecture body.
    let arch_files = core.list_memo_files(arch.id).unwrap();
    assert_eq!(arch_files.len(), 1);
    assert!(!arch_files[0].inline);
    assert!(!arch.body.contains("# Architecture cible"));
    assert!(arch.body.contains(&format!("[le detail](steno:note/{})", detail.id)));
    assert!(arch.body.contains(&format!("[la spec](steno:file/{})", arch_files[0].id)));

    // Backlinks indexed in SQLite (`memo_links`).
    let plan_refs = references(&plan.body);
    assert!(plan_refs.iter().any(|r| r.link.kind == LinkKind::Note && r.link.target == arch.id.to_string()));
    assert!(khairan_protocol::parse_rfc3339(&arch.created_at).is_some(), "date-only front matter normalized to RFC 3339");
}

#[test]
fn an_imported_photo_comes_without_the_place_where_it_was_taken() {
    let photo = |place: &str| {
        let said = format!("<x exif:GPSLatitude=\"{place}\"/>");
        let length = u16::try_from(said.len() + 2).unwrap().to_be_bytes();
        [&b"\xFF\xD8\xFF\xE1"[..], &length, said.as_bytes(), b"\xFF\xDA\0\x02\x12\x34\xFF\xD9"].concat()
    };
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "Balcon.md", b"Vue : ![[balcon.jpg]]");
    write_file(dir.path(), "balcon.jpg", &photo("48,51.504N"));
    let core = core_in_memory();
    let path = dir.path().to_string_lossy().into_owned();
    let outcome = core.import_memos(&MemoImportRequest { path, ..Default::default() }).unwrap();
    let files = core.list_memo_files(outcome.created[0]).unwrap();
    assert_eq!(files.len(), 1);
    assert_eq!(core.memo_file_bytes(files[0].id).unwrap(), photo("          "));
}

#[test]
fn decodes_utf8_bom_utf16_le_be_and_windows_1252_text_files() {
    let core = core_in_memory();
    let dir = TempDir::new().unwrap();
    let root = dir.path();

    // UTF-8 with BOM.
    let mut utf8_bom = vec![0xEF, 0xBB, 0xBF];
    utf8_bom.extend_from_slice("Résumé été\r\nLigne 2".as_bytes());
    write_file(root, "utf8.txt", &utf8_bom);

    // UTF-16 LE with BOM.
    let mut utf16_le = vec![0xFF, 0xFE];
    for u in "Café UTF-16 LE".encode_utf16() {
        utf16_le.extend_from_slice(&u.to_le_bytes());
    }
    write_file(root, "le.txt", &utf16_le);

    // UTF-16 BE with BOM.
    let mut utf16_be = vec![0xFE, 0xFF];
    for u in "Café UTF-16 BE".encode_utf16() {
        utf16_be.extend_from_slice(&u.to_be_bytes());
    }
    write_file(root, "be.txt", &utf16_be);

    // Windows-1252: "Caf\xE9 \x97 10 \x80" -> "Café — 10 €"
    write_file(root, "win.txt", b"Caf\xE9 \x97 10 \x80");

    let outcome = core.import_memos(&MemoImportRequest { path: root.to_str().unwrap().into(), ..Default::default() }).unwrap();
    assert_eq!(outcome.created.len(), 4);
    let by_title: HashMap<String, String> = outcome.created.iter().map(|&id| core.memo(id).unwrap()).map(|m| (m.title, m.body)).collect();
    assert_eq!(by_title["utf8"], "Résumé été\nLigne 2");
    assert_eq!(by_title["le"], "Café UTF-16 LE");
    assert_eq!(by_title["be"], "Café UTF-16 BE");
    assert_eq!(by_title["win"], "Café — 10 €");
}

#[test]
fn zip_archive_imports_notes_and_attachments_and_skips_macos_junk_and_traversal() {
    let core = core_in_memory();
    let dir = TempDir::new().unwrap();
    let zip_path = dir.path().join("vault.zip");

    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut w = ::zip::ZipWriter::new(&mut buf);
        let opts = ::zip::write::SimpleFileOptions::default().compression_method(::zip::CompressionMethod::Deflated);
        w.start_file("Notes/Accueil.md", opts).unwrap();
        w.write_all(b"# Accueil\nLien [[Guide]] et image ![](img.png)\n").unwrap();
        w.start_file("Notes/Guide.md", opts).unwrap();
        w.write_all(b"# Guide\nContenu du guide.\n").unwrap();
        w.start_file("Notes/img.png", opts).unwrap();
        w.write_all(TINY_PNG).unwrap();
        // Junk & traversal entries that must be ignored.
        w.start_file("__MACOSX/Notes/._Accueil.md", opts).unwrap();
        w.write_all(b"junk").unwrap();
        w.start_file(".hidden.md", opts).unwrap();
        w.write_all(b"hidden").unwrap();
        w.start_file("../escape.md", opts).unwrap();
        w.write_all(b"escape").unwrap();
        w.finish().unwrap();
    }
    std::fs::write(&zip_path, buf.into_inner()).unwrap();

    let path = zip_path.to_str().unwrap().to_owned();
    let preview = core.inspect_memo_import(&path).unwrap();
    assert_eq!(preview.source, "zip");
    assert_eq!(preview.items.len(), 2);
    assert_eq!(preview.links_converted, 1);
    assert_eq!(preview.attachments, 1);

    let outcome = core.import_memos(&MemoImportRequest { path, ..Default::default() }).unwrap();
    assert_eq!(outcome.created.len(), 2);
    assert_eq!(outcome.links_converted, 1);
    assert_eq!(outcome.attachments, 1);
}

#[test]
fn reimport_skips_unchanged_files_and_creates_new_note_when_file_changed() {
    let core = core_in_memory();
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    write_file(root, "A.md", b"# Note A\nVersion 1");
    write_file(root, "B.md", b"# Note B\nStable");

    let path = root.to_str().unwrap().to_owned();
    let first = core.import_memos(&MemoImportRequest { path: path.clone(), ..Default::default() }).unwrap();
    assert_eq!(first.created.len(), 2);
    let b_id = first.created[1];

    // Second inspect sees both as existing.
    let preview2 = core.inspect_memo_import(&path).unwrap();
    assert_eq!(preview2.new_count, 0);
    assert_eq!(preview2.existing_count, 2);
    let second = core.import_memos(&MemoImportRequest { path: path.clone(), ..Default::default() }).unwrap();
    assert!(second.created.is_empty());
    assert_eq!(second.existing, 2);

    // Modify A.md to link to [[B]] -> imported as a NEW note, original A untouched, link to existing B resolved!
    write_file(root, "A.md", b"# Note A\nVersion 2 avec [[B]]");
    let third = core.import_memos(&MemoImportRequest { path, ..Default::default() }).unwrap();
    assert_eq!(third.created.len(), 1);
    assert_eq!(third.existing, 1);
    assert_eq!(third.links_converted, 1);

    let orig_a = core.memo(first.created[0]).unwrap();
    let new_a = core.memo(third.created[0]).unwrap();
    assert_eq!(orig_a.body, "Version 1");
    assert_eq!(new_a.body, format!("Version 2 avec [B](steno:note/{b_id})"));
}

/// A note in the trash (#1169) no longer counts as imported: importing its file again makes a new
/// note, links of the import go to that live note, and restoring the trashed one gives it back as
/// it was, next to the new one.
#[test]
fn reimport_of_a_trashed_note_imports_it_again() {
    let core = core_in_memory();
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    write_file(root, "A.md", b"# Note A\nVersion 1");
    write_file(root, "B.md", b"# Note B\nStable");
    let path = root.to_str().unwrap().to_owned();
    let first = core.import_memos(&MemoImportRequest { path: path.clone(), ..Default::default() }).unwrap();
    let (a_id, old_b) = (first.created[0], first.created[1]);
    core.delete_memo(old_b).unwrap();

    let preview = core.inspect_memo_import(&path).unwrap();
    assert_eq!((preview.new_count, preview.existing_count), (1, 1));
    let again = core.import_memos(&MemoImportRequest { path: path.clone(), ..Default::default() }).unwrap();
    assert_eq!((again.created.len(), again.existing), (1, 1));
    let new_b = again.created[0];
    assert_ne!(new_b, old_b);
    assert_eq!(core.memo(new_b).unwrap().body, "Stable");

    // A changed file linking to B links to the live B, not the trashed one.
    write_file(root, "A.md", b"# Note A\nVersion 2 avec [[B]]");
    let third = core.import_memos(&MemoImportRequest { path: path.clone(), ..Default::default() }).unwrap();
    assert_eq!(third.created.len(), 1);
    assert_eq!(core.memo(third.created[0]).unwrap().body, format!("Version 2 avec [B](steno:note/{new_b})"));
    assert_eq!(core.memo(a_id).unwrap().body, "Version 1");

    // Restoring the trashed B gives it back intact; a later import still creates nothing.
    core.restore_memo(old_b).unwrap();
    assert_eq!(core.memo(old_b).unwrap().body, "Stable");
    let fourth = core.import_memos(&MemoImportRequest { path, ..Default::default() }).unwrap();
    assert!(fourth.created.is_empty());
    assert_eq!(fourth.existing, 2);
}

#[test]
fn neutralizes_forged_steno_links_and_blocks_traversal_and_symlinks() {
    let core = core_in_memory();
    let dir = TempDir::new().unwrap();
    let outside = TempDir::new().unwrap();
    write_file(outside.path(), "secret.png", TINY_PNG);
    write_file(outside.path(), "secret.md", b"# Secret outside");

    let root = dir.path();
    write_file(
        root,
        "Crafted.md",
        b"# Note\n\
          Forged note [secret](steno:note/1) and file ![img](steno:file/1) and meeting [m](steno:meeting/2026-01-01-1000-x).\n\
          Nested [[inner](steno:note/2)](steno:note/1).\n\
          Traversal ![](../../secret.png) and [abs](/etc/hosts).\n\
          Symlinked pic ![](link.png).\n",
    );

    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(outside.path().join("secret.md"), root.join("sym.md")).unwrap();
        std::os::unix::fs::symlink(outside.path().join("secret.png"), root.join("link.png")).unwrap();
    }

    let path = root.to_str().unwrap().to_owned();
    let preview = core.inspect_memo_import(&path).unwrap();
    assert_eq!(preview.items.len(), 1, "symlinked .md must be skipped");
    assert_eq!(preview.attachments, 0, "symlinked .png and traversal must not resolve");

    let outcome = core.import_memos(&MemoImportRequest { path, ..Default::default() }).unwrap();
    assert_eq!(outcome.created.len(), 1);
    assert_eq!(outcome.attachments, 0);

    let memo = core.memo(outcome.created[0]).unwrap();
    assert!(references(&memo.body).is_empty(), "no live steno: reference allowed: {}", memo.body);
    assert!(file_references(&memo.body).is_empty(), "no live steno:file/ reference allowed: {}", memo.body);
    assert!(memo.body.contains("Forged note secret and file img and meeting m."));
}

#[test]
fn reports_invalid_files_in_preview_and_respects_project_and_confidentiality() {
    let core = core_in_memory();
    let dir = TempDir::new().unwrap();
    let root = dir.path();

    let long_title = format!("---\ntitle: {}\n---\nCorps", "a".repeat(501));
    write_file(root, "too_long_title.md", long_title.as_bytes());

    let many_tags = format!("---\ntags: [{}]\n---\nCorps", (1..=31).map(|i| format!("t{i}")).collect::<Vec<_>>().join(", "));
    write_file(root, "too_many_tags.md", many_tags.as_bytes());

    let huge_body = "x".repeat(MAX_BODY_BYTES + 10);
    write_file(root, "huge.txt", huge_body.as_bytes());

    write_file(root, "valid.md", b"# Valide\nTexte correct.");

    let path = root.to_str().unwrap().to_owned();
    let preview = core.inspect_memo_import(&path).unwrap();
    assert_eq!(preview.new_count, 1);
    assert_eq!(preview.error_count, 3);
    assert!(preview.items.iter().find(|i| i.key == "too_long_title.md").unwrap().error.is_some());
    assert!(preview.items.iter().find(|i| i.key == "too_many_tags.md").unwrap().error.is_some());
    assert!(preview.items.iter().find(|i| i.key == "huge.txt").unwrap().error.is_some());

    // Unknown project fails before writing anything.
    assert!(core.import_memos(&MemoImportRequest { path: path.clone(), project_id: Some(9999), ..Default::default() }).is_err());
    assert_eq!(core.list_memo_summaries(&Default::default()).unwrap().total, 0);

    let project_id = core.create_project("Atelier").unwrap().project.id;
    core.set_project_settings(project_id, &crate::model::ProjectSettings { confidential: true, ..Default::default() }).unwrap();
    let outcome =
        core.import_memos(&MemoImportRequest { path, project_id: Some(project_id), confidential: false, ..Default::default() }).unwrap();
    assert_eq!(outcome.created.len(), 1);
    assert_eq!(outcome.failed.len(), 3);

    let memo = core.memo(outcome.created[0]).unwrap();
    assert_eq!(memo.project_id, Some(project_id));
    assert!(memo.confidential, "inherits confidentiality from confidential project");
}

#[test]
fn single_markdown_file_import_works_and_never_reads_sibling_files() {
    let core = core_in_memory();
    let dir = TempDir::new().unwrap();
    write_file(dir.path(), "note.md", b"# Seule\nImage ![](sibling.png)\n");
    write_file(dir.path(), "sibling.png", TINY_PNG);

    let path = dir.path().join("note.md").to_str().unwrap().to_owned();
    let preview = core.inspect_memo_import(&path).unwrap();
    assert_eq!(preview.source, "file");
    assert_eq!(preview.items.len(), 1);
    assert_eq!(preview.attachments, 0, "single file import stays confined to that file");

    let outcome = core.import_memos(&MemoImportRequest { path, ..Default::default() }).unwrap();
    assert_eq!(outcome.created.len(), 1);
    assert_eq!(outcome.attachments, 0);
}

/// A file born after its last change (a copy or an extraction on Linux and Windows keeps the
/// modification time) gives a note created at the earlier date, never after its last change.
#[test]
fn file_dates_never_create_a_note_after_its_last_change() {
    let ts = |s: &str| khairan_protocol::parse_rfc3339(s).unwrap().timestamp();
    let instant = |s: &Option<String>| ts(s.as_deref().unwrap());
    let (born, changed) = (ts("2026-11-20T10:00:00Z"), ts("2026-03-01T08:00:00Z"));
    let (created, updated) = file_dates(Some(born), Some(changed));
    assert_eq!((instant(&created), instant(&updated)), (changed, changed));
    let (created, updated) = file_dates(Some(changed), Some(born));
    assert_eq!((instant(&created), instant(&updated)), (changed, born));
    let (created, updated) = file_dates(None, Some(changed));
    assert_eq!((instant(&created), instant(&updated)), (changed, changed));
    assert_eq!(file_dates(None, None), (None, None));

    // Through the parser, without front matter.
    let (c, u) = file_dates(Some(born), Some(changed));
    let note = parse_note_bytes("A.md", b"Texte", c, u).unwrap();
    assert!(ts(&note.created_at) <= ts(&note.updated_at), "{} > {}", note.created_at, note.updated_at);

    // A creation date from the front matter wins over an earlier file date; a file date gives way
    // to an earlier front-matter change date.
    let note = parse_note_bytes(
        "B.md",
        b"---\ncreated: 2026-05-01T09:00:00Z\n---\nTexte",
        Some("2026-01-01T00:00:00Z".into()),
        Some("2026-02-01T00:00:00Z".into()),
    )
    .unwrap();
    assert_eq!((ts(&note.created_at), ts(&note.updated_at)), (ts("2026-05-01T09:00:00Z"), ts("2026-05-01T09:00:00Z")));
    let note = parse_note_bytes(
        "C.md",
        b"---\nupdated: 2026-02-01T09:00:00Z\n---\nTexte",
        Some("2026-06-01T00:00:00Z".into()),
        Some("2026-06-01T00:00:00Z".into()),
    )
    .unwrap();
    assert_eq!((ts(&note.created_at), ts(&note.updated_at)), (ts("2026-02-01T09:00:00Z"), ts("2026-02-01T09:00:00Z")));
}

/// A folder import reads at most a total number of bytes, notes and attachments together, as an
/// archive does: past it, each file is refused with a clear message (in both languages).
#[test]
fn a_folder_import_reads_within_a_total_budget() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    write_file(root, "a.md", &[b'a'; 40]);
    write_file(root, "b.md", &[b'b'; 40]);
    write_file(root, "c.md", &[b'c'; 40]);
    write_file(root, "plan.png", TINY_PNG);
    let path = root.to_str().unwrap();

    let loaded = load_source_within(path, 100).unwrap();
    let errors: Vec<Option<String>> = loaded.notes.iter().map(|n| n.parsed.as_ref().err().map(|e| e.to_string())).collect();
    assert_eq!(errors, [None, None, Some(FOLDER_TOO_LARGE.to_string())]);
    assert_eq!(loaded.folder_budget, 20);
    // Attachments come out of what is left.
    let mut left = loaded.folder_budget;
    let err = read_attachment_bytes(&loaded, &mut None, &mut left, "plan.png").unwrap_err();
    assert_eq!(err.to_string(), FOLDER_TOO_LARGE);
    let mut left = 1000;
    assert_eq!(read_attachment_bytes(&loaded, &mut None, &mut left, "plan.png").unwrap(), TINY_PNG);
    assert_eq!(left, 1000 - TINY_PNG.len() as u64);
    assert_eq!(crate::i18n_messages::localize("en", FOLDER_TOO_LARGE), "the folder exceeds 512 MB in total");

    // The real budget is the archives' one.
    assert_eq!(MAX_FOLDER_TOTAL_BYTES, ZIP_LIMITS.max_total_unzipped);
    assert_eq!(load_source(path).unwrap().notes.iter().filter(|n| n.parsed.is_ok()).count(), 3);
}

/// A loaded source holds no note text: a vault of thousands of notes would not fit in memory
/// (#1002). Each note is read again when it is used, so what is imported is what the file then says.
#[test]
fn a_loaded_source_holds_no_note_text() {
    let core = core_in_memory();
    let dir = TempDir::new().unwrap();
    write_file(dir.path(), "a.md", b"# A\n\nAs first read.");
    write_file(dir.path(), "b.md", b"# B\n\nSee [[a]], as first read.");
    let loaded = load_source(dir.path().to_str().unwrap()).unwrap();
    write_file(dir.path(), "a.md", b"# A\n\nAs read for the import.");
    write_file(dir.path(), "b.md", b"# B\n\nSee [[a]], as read for the import.");

    let request = MemoImportRequest::default();
    let mut untold = |_| {};
    let mut run = ImportRun::new(None, None, &request, &mut untold, &NEVER_GIVEN_UP);
    core.import_source(&loaded, &mut run).unwrap();
    let ids = core.end_import(run).created;

    let bodies: Vec<String> = ids.iter().map(|id| core.db().memo(*id).unwrap().unwrap().body).collect();
    assert_eq!(bodies, ["As read for the import.".to_string(), format!("See [a](steno:note/{}), as read for the import.", ids[0])]);
}

/// Each note goes into the folder matching its path in the import (#1221), created under the
/// chosen project, or reused when one with the same name (case aside) is already there; a note at
/// the root of the import goes to the project's root. A zip's paths work the same way.
#[test]
fn imported_notes_keep_their_folders() {
    let core = core_in_memory();
    let cygne = core.create_project("Cygne").unwrap().project.id;
    let existing = core.create_memo_folder("lectures", None, Some(cygne)).unwrap().id;
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    write_file(root, "Accueil.md", b"# Accueil\nBienvenue.\n");
    write_file(root, "Lectures/Dune.md", b"# Dune\nPlanete desert.\n");
    write_file(root, "Lectures/Romans/Fondation.md", b"# Fondation\nPsychohistoire.\n");
    write_file(root, "Projets/Atelier/Plan.md", b"# Plan\nTrois etapes.\n");
    let path = root.to_str().unwrap().to_owned();
    let outcome = core.import_memos(&MemoImportRequest { path, project_id: Some(cygne), ..Default::default() }).unwrap();
    assert_eq!(outcome.created.len(), 4);
    let tree = core.memo_folder_tree().unwrap();
    let paths = core.db().memo_folder_paths().unwrap();
    let mut names: Vec<&str> = paths.values().map(|(_, p)| p.as_str()).collect();
    names.sort_unstable();
    assert_eq!(names, ["Projets", "Projets/Atelier", "lectures", "lectures/Romans"]);
    assert!(tree.folders.iter().all(|f| f.project_id == Some(cygne)));
    let folder_of = |title: &str| {
        let m = core.list_memos(&crate::model::MemoFilter { query: Some(title.into()), ..Default::default() }).unwrap().remove(0);
        assert_eq!(m.project_id, Some(cygne));
        m.folder_id.map(|f| paths[&f].1.clone())
    };
    assert_eq!(folder_of("Accueil"), None);
    assert_eq!(folder_of("Dune").as_deref(), Some("lectures"));
    assert_eq!(folder_of("Fondation").as_deref(), Some("lectures/Romans"));
    assert_eq!(folder_of("Plan").as_deref(), Some("Projets/Atelier"));
    assert_eq!(tree.folders.iter().find(|f| f.id == existing).map(|f| (f.notes, f.total)), Some((1, 2)));

    // A zip into « No project »: its top folder too.
    let zip_path = dir.path().join("export.zip");
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut w = ::zip::ZipWriter::new(&mut buf);
        let opts = ::zip::write::SimpleFileOptions::default();
        w.start_file("Export/Idees/Velo.md", opts).unwrap();
        w.write_all(b"# Velo\nRoue libre.\n").unwrap();
        w.finish().unwrap();
    }
    std::fs::write(&zip_path, buf.into_inner()).unwrap();
    let outcome = core.import_memos(&MemoImportRequest { path: zip_path.to_str().unwrap().into(), ..Default::default() }).unwrap();
    let velo = core.memo(outcome.created[0]).unwrap();
    assert_eq!(velo.project_id, None);
    assert_eq!(core.db().memo_folder_paths().unwrap()[&velo.folder_id.unwrap()], (None, "Export/Idees".to_string()));
}

/// A folder as the destination (#1243): the notes go into it and its project (no `project_id`
/// needed), the import's sub-folders are recreated below it (an existing one reused, case aside),
/// and a note at the top of the import goes into the folder itself.
#[test]
fn notes_go_into_the_chosen_folder_and_their_folders_below_it() {
    let core = core_in_memory();
    let cygne = core.create_project("Cygne").unwrap().project.id;
    let archives = core.create_memo_folder("Archives", None, Some(cygne)).unwrap().id;
    let annee = core.create_memo_folder("2026", Some(archives), None).unwrap().id;
    let existing = core.create_memo_folder("lectures", Some(annee), None).unwrap().id;
    // A same-named folder at the project's root is left alone.
    let at_root = core.create_memo_folder("Lectures", None, Some(cygne)).unwrap().id;
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    write_file(root, "Accueil.md", b"# Accueil\nBienvenue.\n");
    write_file(root, "Lectures/Dune.md", b"# Dune\nPlanete desert.\n");
    write_file(root, "Lectures/Romans/Fondation.md", b"# Fondation\nPsychohistoire.\n");
    write_file(root, "Projets/Plan.md", b"# Plan\nTrois etapes.\n");
    let path = root.to_str().unwrap().to_owned();
    let outcome = core.import_memos(&MemoImportRequest { path, folder_id: Some(annee), ..Default::default() }).unwrap();
    assert_eq!(outcome.created.len(), 4);
    assert!(outcome.failed.is_empty(), "{:?}", outcome.failed);
    let paths = core.db().memo_folder_paths().unwrap();
    let folder_of = |title: &str| {
        let m = core.list_memos(&crate::model::MemoFilter { query: Some(title.into()), ..Default::default() }).unwrap().remove(0);
        assert_eq!(m.project_id, Some(cygne), "{title}");
        m.folder_id.map(|f| paths[&f].1.clone())
    };
    assert_eq!(folder_of("Accueil").as_deref(), Some("Archives/2026"));
    assert_eq!(folder_of("Dune").as_deref(), Some("Archives/2026/lectures"));
    assert_eq!(folder_of("Fondation").as_deref(), Some("Archives/2026/lectures/Romans"));
    assert_eq!(folder_of("Plan").as_deref(), Some("Archives/2026/Projets"));
    let tree = core.memo_folder_tree().unwrap();
    let counts = |id: i64| tree.folders.iter().find(|f| f.id == id).map(|f| (f.notes, f.total));
    assert_eq!(counts(existing), Some((1, 2)));
    assert_eq!(counts(at_root), Some((0, 0)));
    assert_eq!(counts(annee), Some((1, 4)));
    assert!(tree.folders.iter().all(|f| f.project_id == Some(cygne)));

    // The same project given with the folder is fine; a folder out of any project works too.
    let loose = core.create_memo_folder("Vrac", None, None).unwrap().id;
    write_file(root, "Encore.md", b"# Encore\nUne autre.\n");
    let single = root.join("Encore.md").to_str().unwrap().to_owned();
    let outcome =
        core.import_memos(&MemoImportRequest { path: single, project_id: Some(cygne), folder_id: Some(annee), ..Default::default() });
    assert_eq!(outcome.unwrap().created.len(), 1);
    write_file(root, "Hors.md", b"# Hors\nSans projet.\n");
    let hors = root.join("Hors.md").to_str().unwrap().to_owned();
    let outcome = core.import_memos(&MemoImportRequest { path: hors, folder_id: Some(loose), ..Default::default() }).unwrap();
    let memo = core.memo(outcome.created[0]).unwrap();
    assert_eq!((memo.project_id, memo.folder_id), (None, Some(loose)));
}

/// A folder of another project than the one given, or an unknown folder, is refused before
/// anything is written (as `create_memo`), in both languages.
#[test]
fn a_folder_of_another_project_or_an_unknown_folder_is_refused() {
    let core = core_in_memory();
    let cygne = core.create_project("Cygne").unwrap().project.id;
    let hublot = core.create_project("Hublot").unwrap().project.id;
    let suivi = core.create_memo_folder("Suivi", None, Some(cygne)).unwrap().id;
    let loose = core.create_memo_folder("Vrac", None, None).unwrap().id;
    let dir = TempDir::new().unwrap();
    write_file(dir.path(), "Sous/Note.md", b"# Note\nTexte.\n");
    let path = dir.path().to_str().unwrap().to_owned();
    let folders_before = core.memo_folder_tree().unwrap().folders.len();
    for (project_id, folder_id, message) in [
        (Some(hublot), suivi, "ce dossier n'est pas dans ce projet"),
        (Some(cygne), loose, "ce dossier n'est pas dans ce projet"),
        (None, 9999, "dossier introuvable"),
    ] {
        let err = core
            .import_memos(&MemoImportRequest { path: path.clone(), project_id, folder_id: Some(folder_id), ..Default::default() })
            .unwrap_err();
        assert_eq!(err.to_string(), message);
        assert_ne!(crate::i18n_messages::localize("en", message), message, "{message} has an English translation");
    }
    assert_eq!(core.list_memo_summaries(&Default::default()).unwrap().total, 0);
    assert_eq!(core.memo_folder_tree().unwrap().folders.len(), folders_before);

    // A folder of an archived project is refused too.
    core.set_project_archived(cygne, true).unwrap();
    let err = core.import_memos(&MemoImportRequest { path, folder_id: Some(suivi), ..Default::default() }).unwrap_err();
    assert_eq!(err.to_string(), "ce projet est archivé");
    assert_eq!(core.list_memo_summaries(&Default::default()).unwrap().total, 0);
}

/// A folder of a confidential project makes the imported notes confidential, as its project does.
#[test]
fn notes_imported_into_a_folder_of_a_confidential_project_are_confidential() {
    let core = core_in_memory();
    let secret = core.create_project("Phare").unwrap().project.id;
    core.set_project_settings(secret, &crate::model::ProjectSettings { confidential: true, ..Default::default() }).unwrap();
    let dossier = core.create_memo_folder("Dossier", None, Some(secret)).unwrap().id;
    let dir = TempDir::new().unwrap();
    write_file(dir.path(), "Haut.md", b"# Haut\nTexte.\n");
    write_file(dir.path(), "Bas/Profond.md", b"# Profond\nTexte.\n");
    let path = dir.path().to_str().unwrap().to_owned();
    let outcome = core.import_memos(&MemoImportRequest { path, folder_id: Some(dossier), ..Default::default() }).unwrap();
    assert_eq!(outcome.created.len(), 2);
    for id in outcome.created {
        let memo = core.memo(id).unwrap();
        assert_eq!(memo.project_id, Some(secret));
        assert!(memo.confidential, "{} inherits the project's confidentiality", memo.title);
    }
}

/// Below a deep folder, the import's sub-folders stop at the deepest level allowed: deeper notes
/// go into the last folder made, and a folder already at that level takes them all.
#[test]
fn an_import_below_a_deep_folder_stops_at_the_deepest_level() {
    use crate::db::memo_folders::MAX_FOLDER_DEPTH;
    let core = core_in_memory();
    let mut chain = vec![core.create_memo_folder("N1", None, None).unwrap().id];
    for level in 2..=MAX_FOLDER_DEPTH {
        chain.push(core.create_memo_folder(&format!("N{level}"), chain.last().copied(), None).unwrap().id);
    }
    let dir = TempDir::new().unwrap();
    write_file(dir.path(), "A/B/C/Profond.md", b"# Profond\nTexte.\n");
    let path = dir.path().to_str().unwrap().to_owned();

    // One level left below N23: `A` is made there, `B/C` are not.
    let n23 = chain[MAX_FOLDER_DEPTH - 2];
    let outcome = core.import_memos(&MemoImportRequest { path: path.clone(), folder_id: Some(n23), ..Default::default() }).unwrap();
    let memo = core.memo(outcome.created[0]).unwrap();
    let paths = core.db().memo_folder_paths().unwrap();
    let (_, p) = &paths[&memo.folder_id.unwrap()];
    assert!(p.ends_with("/N23/A"), "{p}");

    // At N24, nothing more is made.
    let n24 = chain[MAX_FOLDER_DEPTH - 1];
    write_file(dir.path(), "A/B/C/Profond.md", b"# Profond\nAutre texte.\n");
    let before = core.memo_folder_tree().unwrap().folders.len();
    let outcome = core.import_memos(&MemoImportRequest { path, folder_id: Some(n24), ..Default::default() }).unwrap();
    assert_eq!(core.memo(outcome.created[0]).unwrap().folder_id, Some(n24));
    assert_eq!(core.memo_folder_tree().unwrap().folders.len(), before);
}

#[test]
fn what_an_import_put_at_the_top_of_a_text_is_told_from_the_text() {
    let lines = |text: &str| text.lines().map(String::from).collect::<Vec<_>>();
    for unknown in [lines("aliases: [x]\nstatus: brouillon"), lines("code: |\n  ```\n  un\n  ````")] {
        let fenced = fence_unknown_front_matter(&unknown).unwrap();
        assert_eq!(without_fenced_front_matter(&format!("{fenced}\n\nTexte\n\nSuite\n")), "Texte\n\nSuite\n");
        assert_eq!(without_fenced_front_matter(&fenced), "");
    }
    for own in [
        "",
        "Texte\n",
        "```yaml\njamais fermé",
        "```json\n{}\n```\nTexte",
        "```\nun\n```\nTexte",
        "``yaml\nun\n``\nTexte",
        "Texte\n```yaml\nun\n```\n",
    ] {
        assert_eq!(without_fenced_front_matter(own), own);
    }
}
