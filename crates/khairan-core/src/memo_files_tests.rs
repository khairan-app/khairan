#![cfg(test)]
//! Files attached to notes (#1095) through `Core`: where they are stored, the same content stored
//! once, deletion (one attachment, its note, everything), the cleanup, limits, names, the owner
//! check of `steno:file/<id>`, text and search, serving, opening, the archive. Invented data only.

use super::*;
use crate::Db;
use crate::core::MemoInput;
use crate::model::MemoFilter;
use base64::Engine;
use std::time::Instant;

fn core() -> Core {
    Core::new(Db::open_in_memory().unwrap(), Default::default()).unwrap()
}

fn note(core: &Core, title: &str, body: &str) -> i64 {
    core.create_memo(MemoInput { title: Some(title.into()), body: Some(body.into()), ..Default::default() }).unwrap().id
}

fn b64(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

/// A tiny PNG: its signature, then anything.
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR-plan-cygne";

/// The stored files of `files/` (temporary files left out).
fn stored() -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(crate::paths::files_dir())
        .map(|rd| rd.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| stored_name(n)).collect())
        .unwrap_or_default();
    names.sort();
    names
}

#[test]
fn the_same_content_is_stored_once_owner_only() {
    let core = core();
    let a = note(&core, "Atelier Cygne", "");
    let b = note(&core, "Atelier Hublot", "");
    let first = core.add_memo_file(a, "plan.png", &b64(PNG)).unwrap();
    let again = core.add_memo_file(b, "copie du plan.png", &b64(PNG)).unwrap();
    assert_ne!(first.id, again.id);
    assert_eq!((first.memo_id, first.name.as_str(), first.size), (a, "plan.png", i64::try_from(PNG.len()).unwrap()));
    assert_eq!(stored(), [sha256_hex(PNG)], "one file for one content");
    assert_eq!(std::fs::read(crate::paths::files_dir().join(sha256_hex(PNG))).unwrap(), PNG);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&crate::paths::files_dir()), 0o700);
        assert_eq!(mode(&crate::paths::files_dir().join(sha256_hex(PNG))), 0o600);
    }
    assert_eq!(core.list_memo_files(a).unwrap(), std::slice::from_ref(&first));
    assert_eq!(core.list_memo_files(b).unwrap(), [again]);
    assert_eq!(core.memo_files_usage().unwrap(), MemoFilesUsage { files: 1, bytes: PNG.len() as u64 });
    // Another content is another file; no temporary file is left behind.
    core.add_memo_file(a, "notes.txt", &b64(b"Budget du Cygne")).unwrap();
    assert_eq!(stored().len(), 2);
    assert_eq!(std::fs::read_dir(crate::paths::files_dir()).unwrap().count(), 2);
}

#[test]
fn only_images_read_from_their_content_are_inline() {
    let core = core();
    let a = note(&core, "Images", "");
    let gif = b"GIF89a\x01\0\x01\0";
    let jpeg = b"\xFF\xD8\xFF\xE0\0\x10JFIF";
    let webp = b"RIFF\x10\0\0\0WEBPVP8 ";
    for (name, bytes, mime) in [
        ("a.png", PNG, "image/png"),
        ("b.gif", &gif[..], "image/gif"),
        ("c.jpg", &jpeg[..], "image/jpeg"),
        ("d.webp", &webp[..], "image/webp"),
    ] {
        let f = core.add_memo_file(a, name, &b64(bytes)).unwrap();
        assert!(f.inline, "{name}");
        assert_eq!(f.mime, mime);
    }
    // A name is never trusted: an SVG, a page, a "PNG" that is not one are downloads.
    for (name, bytes) in [("logo.svg", &b"<svg onload=alert(1)>"[..]), ("page.html", b"<script>"), ("faux.png", b"<html>")] {
        let f = core.add_memo_file(a, name, &b64(bytes)).unwrap();
        assert!(!f.inline, "{name}");
        let served = core.memo_file_served(f.id).unwrap().unwrap();
        assert_eq!(served.content_type, "application/octet-stream", "{name}");
        assert!(served.disposition.starts_with("attachment; "), "{name}");
    }
    assert_eq!(core.add_memo_file(a, "logo.svg", &b64(b"<svg/>")).unwrap().mime, "image/svg+xml");
}

#[test]
fn served_answers_carry_their_safety_headers() {
    let core = core();
    let a = note(&core, "Plan", "");
    let png = core.add_memo_file(a, "plan « v2 ».png", &b64(PNG)).unwrap();
    let html = core.add_memo_file(a, "page\".html", &b64(b"<script>alert(1)</script>")).unwrap();
    let headers = |id| core.memo_file_served(id).unwrap().unwrap().headers().into_iter().collect::<HashMap<_, _>>();
    let image = headers(png.id);
    assert_eq!(image["content-type"], "image/png");
    assert_eq!(image["content-disposition"], "inline; filename=\"plan _ v2 _.png\"; filename*=UTF-8''plan%20%C2%AB%20v2%20%C2%BB.png");
    assert_eq!(image["content-length"], PNG.len().to_string());
    let page = headers(html.id);
    assert_eq!(page["content-type"], "application/octet-stream");
    assert_eq!(page["content-disposition"], "attachment; filename=\"page_.html\"; filename*=UTF-8''page%22.html");
    for h in [image, page] {
        assert_eq!(h["x-content-type-options"], "nosniff");
        assert_eq!(h["content-security-policy"], "sandbox; default-src 'none'");
        assert_eq!(h["cache-control"], "no-store");
    }
    assert_eq!(core.memo_file_served(png.id).unwrap().unwrap().read(None).unwrap(), PNG);
    assert!(core.memo_file_served(9999).unwrap().is_none());
    // A file gone from the disk is not served (and nothing fails).
    std::fs::remove_file(crate::paths::files_dir().join(sha256_hex(PNG))).unwrap();
    assert!(core.memo_file_served(png.id).unwrap().is_none());
}

/// A photo that says where it was taken, `place` being what it says.
fn photo(place: &str) -> Vec<u8> {
    let said = format!("http://ns.adobe.com/xap/1.0/\0<x exif:GPSLatitude=\"{place}\"/>");
    let length = u16::try_from(said.len() + 2).unwrap().to_be_bytes();
    [&b"\xFF\xD8\xFF\xE1"[..], &length, said.as_bytes(), b"\xFF\xDA\0\x02\x12\x34\xFF\xD9"].concat()
}

#[test]
fn a_photo_is_added_without_the_place_where_it_was_taken() {
    let core = core();
    let a = note(&core, "Balcon du Verger", "");
    let (taken, kept) = (photo("48,51.504N"), photo("          "));
    let added = core.add_memo_file(a, "balcon.jpg", &b64(&taken)).unwrap();
    assert_eq!(core.memo_file_bytes(added.id).unwrap(), kept);
    assert_eq!(added.size, i64::try_from(taken.len()).unwrap());
    // Dropped on the note, or shared from another app: the same content, stored once.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("vue.jpg");
    std::fs::write(&path, &taken).unwrap();
    let dropped = core.add_memo_file_path(a, path.to_str().unwrap()).unwrap();
    assert_eq!(core.memo_file_bytes(dropped.id).unwrap(), kept);
    assert_eq!(stored(), [sha256_hex(&kept)]);
    assert_eq!(std::fs::read(&path).unwrap(), taken, "the user's own file is not touched");
    // What a linked folder holds is the same on both sides.
    let linked = core.store_memo_file_quiet(a, "dossier.jpg", &taken).unwrap();
    assert_eq!(core.memo_file_bytes(linked.id).unwrap(), taken);
}

/// A photo asked for paper, or for a PDF, does not say where it was taken; shown in the note, exported or shared, it is the file
/// the user added.
#[test]
fn a_photo_goes_to_paper_without_what_it_says() {
    let core = core();
    let a = note(&core, "Balcon du Verger", "");
    let photo = b"\xFF\xD8\xFF\xE1\0\x14Exif\0\0GPSLatitude!\xFF\xDA\0\x02\x12\x34\xFF\xD9";
    let taken = core.add_memo_file(a, "balcon.jpg", &b64(photo)).unwrap();
    // A page that carries a photo is a file, not an image of the note.
    let page = core.add_memo_file(a, "balcon.html", &b64(b"<img src=x>")).unwrap();
    let plan = core.add_memo_file(a, "plan.png", &b64(PNG)).unwrap();
    let read = |id, query| core.memo_file_served(id).unwrap().unwrap().read(query).unwrap();
    for query in [Some("paper"), Some("token=abc&paper"), Some("paper&token=abc")] {
        assert_eq!(read(taken.id, query), b"\xFF\xD8\xFF\xDA\0\x02\x12\x34\xFF\xD9", "{query:?}");
        assert_eq!(read(page.id, query), b"<img src=x>");
        assert_eq!(read(plan.id, query), PNG);
    }
    for query in [None, Some(""), Some("token=paper"), Some("papers"), Some("paper=no")] {
        assert_eq!(read(taken.id, query), photo, "{query:?}");
    }
    assert_eq!(core.memo_file_bytes(taken.id).unwrap(), photo, "the stored file is left as it is");
}

#[test]
fn limits_and_names_are_checked_before_anything_is_written() {
    let core = core();
    let a = note(&core, "Limites", "");
    let max = vec![b'x'; MAX_BYTES];
    assert_eq!(core.add_memo_file(a, "max.txt", &b64(&max)).unwrap().size, i64::try_from(MAX_BYTES).unwrap());
    let over = vec![b'x'; MAX_BYTES + 1];
    assert_eq!(core.add_memo_file(a, "trop.bin", &b64(&over)).unwrap_err().to_string(), "« trop.bin » dépasse 20 Mo");
    assert_eq!(core.add_memo_file(a, "x.bin", "pas du base64 !").unwrap_err().to_string(), "contenu du fichier illisible (base64 attendu)");
    assert_eq!(core.add_memo_file(a, "../", &b64(b"x")).unwrap_err().to_string(), "nom de fichier manquant");
    assert_eq!(core.add_memo_file(9999, "x.txt", &b64(b"x")).unwrap_err().to_string(), "note introuvable");
    assert_eq!(core.list_memo_files(9999).unwrap_err().to_string(), "note introuvable");
    // Path parts are dropped: the name never decides where the file goes.
    let f = core.add_memo_file(a, "../../khairan.db", &b64(b"rien")).unwrap();
    assert_eq!(f.name, "khairan.db");
    assert!(crate::paths::db_path().parent().unwrap().join("khairan.db").metadata().is_err(), "nothing written next to the database");
    // An empty file is a file.
    assert_eq!(core.add_memo_file(a, "vide.txt", "").unwrap().size, 0);
    assert_eq!(stored().len(), 3);
}

#[test]
fn a_dropped_file_is_read_from_its_path() {
    let core = core();
    let a = note(&core, "Dépôt", "");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("compte rendu.md");
    std::fs::write(&path, "Décision : Cygne passe en bêta").unwrap();
    let f = core.add_memo_file_path(a, path.to_str().unwrap()).unwrap();
    assert_eq!((f.name.as_str(), f.mime.as_str()), ("compte rendu.md", "text/markdown"));
    let refused = |p: &str| core.add_memo_file_path(a, p).unwrap_err().to_string();
    assert_eq!(refused("compte rendu.md"), "chemin du fichier invalide");
    assert_eq!(refused(""), "chemin du fichier invalide");
    assert_eq!(refused(dir.path().join("absent.md").to_str().unwrap()), "fichier introuvable");
    assert_eq!(refused(dir.path().to_str().unwrap()), "ce n'est pas un fichier");
    let big = dir.path().join("gros.bin");
    File::create(&big).unwrap().set_len(MAX_BYTES as u64 + 1).unwrap();
    assert_eq!(refused(big.to_str().unwrap()), "« gros.bin » dépasse 20 Mo");
    assert_eq!(core.add_memo_file_path(9999, path.to_str().unwrap()).unwrap_err().to_string(), "note introuvable");
}

#[test]
fn deleting_an_attachment_removes_its_file_once_unused() {
    let core = core();
    let a = note(&core, "A", "");
    let b = note(&core, "B", "");
    let one = core.add_memo_file(a, "plan.png", &b64(PNG)).unwrap();
    let two = core.add_memo_file(b, "plan.png", &b64(PNG)).unwrap();
    core.delete_memo_file(one.id).unwrap();
    assert_eq!(stored().len(), 1, "still named by the other note's attachment");
    core.delete_memo_file(two.id).unwrap();
    assert!(stored().is_empty(), "removed at once");
    assert_eq!(core.delete_memo_file(two.id).unwrap_err().to_string(), "pièce jointe introuvable");
    // The deleted text leaves the backups too.
    assert!(core.db().get_runtime("backups_outdated").unwrap().is_some());
}

#[test]
fn deleting_a_note_takes_its_attachments_and_their_files() {
    let core = core();
    let a = note(&core, "A", "");
    let b = note(&core, "B", "");
    core.add_memo_file(a, "plan.png", &b64(PNG)).unwrap();
    core.add_memo_file(a, "budget.txt", &b64(b"budget pistache")).unwrap();
    core.add_memo_file(b, "plan.png", &b64(PNG)).unwrap();

    // Moving a note to the 30-day trash (#1169) hides its attachments from search and normal
    // readers while keeping the files on disk so restoring gives them back intact.
    core.delete_memo(a).unwrap();
    assert!(core.db().search("pistache", 10).unwrap().is_empty());
    assert_eq!(core.list_memo_files(a).unwrap_err().to_string(), "note introuvable");
    assert_eq!(stored().len(), 2, "files stay on disk while in trash");

    core.restore_memo(a).unwrap();
    assert_eq!(core.list_memo_files(a).unwrap().len(), 2);
    assert!(!core.db().search("pistache", 10).unwrap().is_empty());

    // Permanent deletion releases unreferenced files while keeping shared content for note B.
    core.delete_memo(a).unwrap();
    core.permanently_delete_memo(a).unwrap();
    assert_eq!(stored(), [sha256_hex(PNG)], "the shared content stays for note B");
    let rows: i64 = core.db().with(|c| c.query_row("SELECT count(*) FROM memo_files", [], |r| r.get(0))).unwrap();
    assert_eq!(rows, 1);
    assert!(core.db().search("pistache", 10).unwrap().is_empty());

    core.delete_memo(b).unwrap();
    assert_eq!(core.empty_memo_trash().unwrap(), 1);
    assert!(stored().is_empty());
}

/// Duplicating a note copies its attachments (#1171): the copy cites its own rows, which name the
/// same stored files, so its files still resolve, serve and export once the original is deleted
/// for good, and they leave the disk only with the last note naming them.
#[test]
fn a_duplicate_keeps_its_attachments_after_the_original_is_deleted() {
    let core = core();
    let other = note(&core, "Atelier Hublot", "");
    let foreign = core.add_memo_file(other, "devis.txt", &b64(b"devis pistache")).unwrap();
    let a = note(&core, "Atelier Cygne", "");
    let png = core.add_memo_file(a, "plan.png", &b64(PNG)).unwrap();
    let txt = core.add_memo_file(a, "budget.txt", &b64(b"budget noisette")).unwrap();
    let body = format!(
        "Voir ![plan](steno:file/{}) et [le budget](steno:file/{}).\n`[code](steno:file/{})`\n[ailleurs](steno:file/{})",
        png.id, txt.id, png.id, foreign.id
    );
    core.update_memo(a, MemoInput { body: Some(body), ..Default::default() }).unwrap();

    let copy = core.duplicate_memo(a).unwrap();
    let files = core.list_memo_files(copy.id).unwrap();
    assert_eq!(files.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["plan.png", "budget.txt"]);
    assert!(files.iter().all(|f| f.memo_id == copy.id && f.id != png.id && f.id != txt.id));
    let (new_png, new_txt) = (files[0].id, files[1].id);
    // Its references name its own files; code and another note's file are left as they were.
    assert_eq!(
        copy.body,
        format!(
            "Voir ![plan](steno:file/{new_png}) et [le budget](steno:file/{new_txt}).\n`[code](steno:file/{})`\n[ailleurs](steno:file/{})",
            png.id, foreign.id
        )
    );
    assert_eq!(copy.revision, 1);
    assert_eq!(stored().len(), 3, "the copy stores nothing more");
    // Search finds the copy's attachment text too.
    let hits = core.db().search("noisette", 10).unwrap();
    assert!(hits.iter().any(|h| h.memo_id == Some(copy.id)), "{hits:?}");

    // The original deleted for good: the copy's files stay on disk, serve and export.
    core.delete_memo(a).unwrap();
    core.permanently_delete_memo(a).unwrap();
    assert_eq!(stored().len(), 3);
    assert_eq!(core.memo_file_served(new_png).unwrap().unwrap().read(None).unwrap(), PNG);
    let markdown = crate::export::memo_markdown_with_files(core.db(), copy.id, "fr", None).unwrap();
    assert!(markdown.contains("Voir plan et le budget."), "{markdown}");
    assert!(markdown.contains("ailleurs (supprimé)"), "{markdown}");
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("copie.zip");
    core.save_memo_archive(copy.id, &dest).unwrap();
    let mut zip = zip::ZipArchive::new(File::open(&dest).unwrap()).unwrap();
    let mut png = Vec::new();
    zip.by_name("files/plan.png").unwrap().read_to_end(&mut png).unwrap();
    assert_eq!(png, PNG);

    // The copy deleted for good too: its own files leave the disk, the other note's stays.
    core.delete_memo(copy.id).unwrap();
    core.permanently_delete_memo(copy.id).unwrap();
    assert_eq!(stored(), [sha256_hex(b"devis pistache")]);
}

/// Backdates a folder. Windows opens a folder only with `FILE_FLAG_BACKUP_SEMANTICS`, and
/// needs write access to change its time.
fn set_folder_modified(path: &Path, at: SystemTime) {
    #[cfg(windows)]
    let folder = {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
        File::options().write(true).custom_flags(FILE_FLAG_BACKUP_SEMANTICS).open(path).unwrap()
    };
    #[cfg(not(windows))]
    let folder = File::open(path).unwrap();
    folder.set_modified(at).unwrap();
}

#[test]
fn the_cleanup_removes_what_no_row_names_and_old_temporary_files() {
    let core = core();
    let a = note(&core, "A", "");
    core.add_memo_file(a, "plan.png", &b64(PNG)).unwrap();
    let dir = crate::paths::files_dir();
    let orphan = sha256_hex(b"orphelin");
    std::fs::write(dir.join(&orphan), b"orphelin").unwrap();
    let old_temp = dir.join("tmp-ancien");
    let new_temp = dir.join("tmp-en-cours");
    std::fs::write(&old_temp, b"x").unwrap();
    std::fs::write(&new_temp, b"x").unwrap();
    let long_ago = SystemTime::now() - Duration::from_secs(2 * 3600);
    File::options().write(true).open(&old_temp).unwrap().set_modified(long_ago).unwrap();
    std::fs::create_dir(dir.join("dossier")).unwrap();
    // A copy opened two hours ago (a crash before Khairan quit), and one just opened.
    let opened = crate::paths::opened_files_dir();
    std::fs::create_dir_all(opened.join("ancienne")).unwrap();
    std::fs::create_dir_all(opened.join("recente")).unwrap();
    set_folder_modified(&opened.join("ancienne"), long_ago);
    sweep(&core.inner).unwrap();
    assert_eq!(stored(), [sha256_hex(PNG)]);
    assert!(!old_temp.exists());
    assert!(new_temp.exists(), "another process may still be writing it");
    assert!(dir.join("dossier").is_dir(), "a folder is never removed");
    assert!(!opened.join("ancienne").exists());
    assert!(opened.join("recente").exists());
    // A database restored from an older backup: its rows name what is there, the rest goes.
    core.db().with(|c| c.execute("DELETE FROM memo_files", [])).unwrap();
    sweep(&core.inner).unwrap();
    assert!(stored().is_empty());
}

#[test]
fn delete_everything_removes_the_files_and_the_opened_copies() {
    let core = core();
    let a = note(&core, "A", "");
    let f = core.add_memo_file(a, "rapport.pdf", &b64(b"%PDF-1.4 rapport")).unwrap();
    let copy = core.memo_file_copy_to_open(f.id).unwrap();
    assert!(copy.exists());
    core.delete_all_data().unwrap();
    assert!(!crate::paths::files_dir().exists());
    assert!(!copy.exists());
    assert_eq!(core.memo_files_usage().unwrap(), MemoFilesUsage::default());
    assert!(core.db().search("rapport", 10).unwrap().is_empty());
}

#[test]
fn only_documents_and_media_open_from_a_private_copy() {
    let core = core();
    let a = note(&core, "A", "");
    let pdf = core.add_memo_file(a, "devis\u{202E}fdp.pdf", &b64(b"%PDF-1.4")).unwrap();
    let copy = core.memo_file_copy_to_open(pdf.id).unwrap();
    assert_eq!(copy.file_name().unwrap(), "devisfdp.pdf");
    assert_eq!(std::fs::read(&copy).unwrap(), b"%PDF-1.4");
    assert!(copy.starts_with(crate::paths::opened_files_dir()));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(&copy).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(std::fs::metadata(copy.parent().unwrap()).unwrap().permissions().mode() & 0o777, 0o700);
    }
    for name in ["installer.sh", "Lancer.command", "steno.desktop", "setup.exe", "page.html", "facture.pdf.exe", "sans-extension"] {
        let f = core.add_memo_file(a, name, &b64(name.as_bytes())).unwrap();
        assert_eq!(
            core.memo_file_copy_to_open(f.id).unwrap_err().to_string(),
            "ce type de fichier ne s'ouvre pas depuis Khairan : enregistrez-le pour l'ouvrir",
            "{name}"
        );
        // A phone gives it to its share sheet, from a copy of the same kind.
        assert!(!core.memo_file_opens(f.id).unwrap());
        assert_eq!(std::fs::read(core.memo_file_copy_to_share(f.id).unwrap()).unwrap(), name.as_bytes());
    }
    assert!(core.memo_file_opens(pdf.id).unwrap());
    // Removed when this process quits.
    remove_own_opened_copies();
    assert!(!copy.exists());
    assert_eq!(std::fs::read_dir(crate::paths::opened_files_dir()).unwrap().count(), 0);
    // Saving copies the file where the user chose.
    let dir = tempfile::tempdir().unwrap();
    core.save_memo_file(pdf.id, &dir.path().join("devis.pdf")).unwrap();
    assert_eq!(std::fs::read(dir.path().join("devis.pdf")).unwrap(), b"%PDF-1.4");
    assert_eq!(core.save_memo_file(9999, &dir.path().join("x")).unwrap_err().to_string(), "pièce jointe introuvable");
}

#[test]
fn a_note_is_searched_by_the_label_of_its_files_never_by_their_number() {
    let core = core();
    let a = note(&core, "Visite de l’atelier", "Rien");
    let image = core.add_memo_file(a, "croquis.png", &b64(PNG)).unwrap();
    let body = format!("Huit croquis.\n\n![Façade nord](steno:file/{})\n\nRelire avant jeudi", image.id);
    core.update_memo(a, MemoInput { body: Some(body), ..Default::default() }).unwrap();
    let notes = |query: &str| -> Vec<String> {
        core.db().search(query, 50).unwrap().into_iter().filter(|h| h.kind == "memo").map(|h| h.snippet).collect()
    };
    assert_eq!(notes("façade"), ["Huit croquis. Façade nord Relire avant jeudi"]);
    let number = image.id.to_string();
    for none in ["file", "steno", number.as_str()] {
        assert_eq!(notes(none), Vec::<String>::new(), "{none}");
    }
}

#[test]
fn attachment_text_is_searched_apart_from_the_notes() {
    let core = core();
    let a = note(&core, "Réunion fournisseurs", "Rien de particulier");
    let f = core.add_memo_file(a, "devis-cygne.txt", &b64("Le devis mentionne le pistachier".as_bytes())).unwrap();
    // An image has no text, and is never an error.
    core.add_memo_file(a, "plan.png", &b64(PNG)).unwrap();
    let hits = core.db().search("pistachier", 50).unwrap();
    assert_eq!(hits.len(), 1, "{hits:?}");
    let h = &hits[0];
    assert_eq!(
        (h.kind.as_str(), h.memo_id, h.file_id, h.file_name.as_deref()),
        ("memo_file", Some(a), Some(f.id), Some("devis-cygne.txt"))
    );
    assert_eq!(h.title.as_deref(), Some("Réunion fournisseurs"));
    assert!(h.snippet.contains("pistachier"), "{}", h.snippet);
    // Found by its name too.
    assert_eq!(core.db().search("devis cygne", 50).unwrap().iter().filter(|h| h.kind == "memo_file").count(), 1);
    // Never by the notes' own search, which the MCP server's `list_notes` uses too.
    let notes = |public_only| {
        core.list_memo_summaries(&MemoFilter { query: Some("pistachier".into()), public_only, ..Default::default() }).unwrap().memos
    };
    assert!(notes(false).is_empty() && notes(true).is_empty());
    // Filtered by the note's project and tags as the notes are.
    let nova = core.create_project("Nova").unwrap().project.id;
    assert!(core.db().search_filtered("pistachier", 50, Some(nova), None).unwrap().is_empty());
    assert!(core.db().search_filtered("pistachier", 50, None, Some("absent")).unwrap().is_empty());
    core.delete_memo_file(f.id).unwrap();
    assert!(core.db().search("pistachier", 50).unwrap().is_empty());
}

#[test]
fn a_file_reference_resolves_with_its_own_note_only() {
    let core = core();
    let secret = core
        .create_memo(MemoInput {
            title: Some("Plan secret".into()),
            body: Some("x".into()),
            confidential: Some(true),
            ..Default::default()
        })
        .unwrap()
        .id;
    let hidden = core.add_memo_file(secret, "organigramme.png", &b64(PNG)).unwrap();
    let public = note(&core, "Compte rendu", "");
    let own = core.add_memo_file(public, "tableau.csv", &b64(b"a;b")).unwrap();
    let body = format!("Voir ![organigramme](steno:file/{}) et [le tableau](steno:file/{}), ![](steno:file/{0})", hidden.id, own.id);
    core.update_memo(public, MemoInput { body: Some(body), ..Default::default() }).unwrap();
    let md = core.export_memo(public).unwrap();
    assert!(md.contains("Voir organigramme (supprimé) et le tableau,  (supprimé)"), "{md}");
    assert!(!md.contains("steno:file"), "{md}");
    // The confidential note's own export shows its own file.
    core.update_memo(secret, MemoInput { body: Some(format!("![](steno:file/{})", hidden.id)), ..Default::default() }).unwrap();
    assert!(core.export_memo(secret).unwrap().ends_with("\norganigramme.png\n"));
    // Gone: missing as well.
    core.delete_memo_file(own.id).unwrap();
    assert!(core.export_memo(public).unwrap().contains("le tableau (supprimé)"));
}

#[test]
fn the_archive_holds_the_note_and_its_files_with_relative_links() {
    let core = core();
    let a = note(&core, "Atelier: plan/v2", "");
    let plan = core.add_memo_file(a, "plan.png", &b64(PNG)).unwrap();
    let same_name = core.add_memo_file(a, "PLAN.png", &b64(b"\x89PNG\r\n\x1a\nautre")).unwrap();
    let csv = core.add_memo_file(a, "chiffres «T1».csv", &b64(b"a;b")).unwrap();
    let other = note(&core, "Autre", "");
    let foreign = core.add_memo_file(other, "secret.txt", &b64(b"secret")).unwrap();
    let body = format!(
        "![le plan](steno:file/{})\n![](steno:file/{})\n[chiffres](steno:file/{})\n[pas à moi](steno:file/{})",
        plan.id, same_name.id, csv.id, foreign.id
    );
    core.update_memo(a, MemoInput { body: Some(body), ..Default::default() }).unwrap();
    assert_eq!(core.memo_archive_name(a).unwrap(), "Atelier_ plan_v2.zip");
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("export.zip");
    core.save_memo_archive(a, &dest).unwrap();
    let mut zip = zip::ZipArchive::new(File::open(&dest).unwrap()).unwrap();
    let mut names: Vec<String> = (0..zip.len()).map(|i| zip.by_index(i).unwrap().name().unwrap().to_string()).collect();
    names.sort();
    assert_eq!(names, ["Atelier_ plan_v2.md", "files/PLAN (2).png", "files/chiffres «T1».csv", "files/plan.png"]);
    let mut md = String::new();
    zip.by_name("Atelier_ plan_v2.md").unwrap().read_to_string(&mut md).unwrap();
    assert!(md.starts_with("# Atelier: plan/v2\n"), "{md}");
    assert!(md.contains("![le plan](files/plan.png)\n![PLAN.png](files/PLAN%20%282%29.png)\n[chiffres](files/chiffres%20%C2%ABT1%C2%BB.csv)\npas à moi (supprimé)"), "{md}");
    let mut png = Vec::new();
    zip.by_name("files/plan.png").unwrap().read_to_end(&mut png).unwrap();
    assert_eq!(png, PNG);
    assert!(!names.iter().any(|n| n.contains("secret")));
    // No temporary file left next to it.
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    // The Markdown alone keeps the labels as text.
    assert!(core.export_memo(a).unwrap().contains("le plan\nPLAN.png\nchiffres\npas à moi (supprimé)"));
}

#[test]
fn adding_a_file_tells_the_lists() {
    let core = core();
    let a = note(&core, "A", "");
    let mut rx = core.subscribe();
    let f = core.add_memo_file(a, "x.txt", &b64(b"x")).unwrap();
    core.delete_memo_file(f.id).unwrap();
    let mut seen = 0;
    while let Ok(ev) = rx.try_recv() {
        if let crate::events::CoreEvent::Memos(m) = ev {
            assert_eq!((m.id, m.change), (Some(a), MemoChangeKind::Meta));
            seen += 1;
        }
    }
    assert_eq!(seen, 2);
}

/// Performance (#1095): a 20 MB attachment is hashed, its text extracted and written, then read
/// back, without holding the database connection: reads made meanwhile from another thread answer
/// within their budget. Budgets are ten times what a debug build takes locally. (The file is added
/// on the test's own thread: each thread has its own data folder.)
#[test]
fn a_large_file_never_holds_the_connection() {
    use Instant;
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;
    let core = core();
    let a = note(&core, "Relevés du Cygne", "");
    let line = b"mesure 42 lanterne pistache brindille\n";
    let content: Vec<u8> = line.iter().copied().cycle().take(MAX_BYTES).collect();
    let data = b64(&content);
    // Reads the note's attachments until told to stop: the slowest answer.
    let reader = |done: Arc<AtomicBool>| {
        let core = core.clone();
        std::thread::spawn(move || {
            let mut slowest = Duration::ZERO;
            while !done.load(Ordering::Relaxed) {
                let read = Instant::now();
                core.list_memo_files(a).unwrap();
                slowest = slowest.max(read.elapsed());
                std::thread::sleep(Duration::from_millis(5));
            }
            slowest
        })
    };

    let done = Arc::new(AtomicBool::new(false));
    let reads = reader(done.clone());
    let started = Instant::now();
    let file = core.add_memo_file(a, "releves.txt", &data).unwrap();
    let added = started.elapsed();
    done.store(true, Ordering::Relaxed);
    let slowest = reads.join().unwrap();
    assert!(added < Duration::from_secs(60), "adding 20 MB took {added:?}");
    assert!(slowest < Duration::from_secs(2), "a read waited {slowest:?} while 20 MB were added");
    assert_eq!(file.size, i64::try_from(MAX_BYTES).unwrap());

    let served = core.memo_file_served(file.id).unwrap().unwrap();
    let done = Arc::new(AtomicBool::new(false));
    let reads = reader(done.clone());
    let started = Instant::now();
    let read = served.read(None).unwrap();
    let took = started.elapsed();
    done.store(true, Ordering::Relaxed);
    let slowest = reads.join().unwrap();
    assert_eq!(read.len(), MAX_BYTES);
    assert!(took < Duration::from_secs(20), "reading 20 MB took {took:?}");
    assert!(slowest < Duration::from_secs(2), "a read waited {slowest:?} while 20 MB were read");
}

/// Performance (#1095): a search over 1,000 attachments, each with 20 KiB of text, answers within
/// its budget (ten times a local debug build), and finds the one that holds the word. Rows only
/// (their files are not needed to search).
#[test]
fn searching_a_thousand_attachments_stays_fast() {
    let core = core();
    let a = note(&core, "Archives Cygne", "");
    let filler = "relevé de compteur hebdomadaire ".repeat(640);
    let sha = "0".repeat(64);
    for i in 0..1000 {
        let text = if i == 731 { format!("{filler} lanterne-pistache") } else { filler.clone() };
        let name = format!("releve-{i}.txt");
        let new = NewMemoFile { memo_id: a, name: &name, mime: "text/plain", size: 20_480, sha256: &sha, text: &text, truncated: false };
        core.inner.db.insert_memo_file(&new, || Ok(())).unwrap();
    }
    let started = Instant::now();
    let hits = core.inner.db.search("pistache", 50).unwrap();
    let took = started.elapsed();
    assert!(took < Duration::from_secs(3), "searching 1,000 attachments took {took:?}");
    let files: Vec<_> = hits.iter().filter(|h| h.kind == "memo_file").map(|h| h.file_name.clone().unwrap()).collect();
    assert_eq!(files, ["releve-731.txt"]);
    let started = Instant::now();
    let listed = core.list_memo_files(a).unwrap();
    assert_eq!(listed.len(), 1000);
    assert!(started.elapsed() < Duration::from_secs(2), "listing 1,000 attachments took {:?}", started.elapsed());
}

#[test]
fn a_test_that_ends_leaves_the_opened_copies_of_the_others() {
    let (copy, _file) = private_copy("devis.pdf").unwrap();
    std::thread::spawn(|| {
        let (theirs, _file) = private_copy("devis.pdf").unwrap();
        remove_own_opened_copies();
        assert!(!theirs.exists());
    })
    .join()
    .unwrap();
    assert!(copy.exists());
    remove_own_opened_copies();
    assert!(!copy.exists());
}
