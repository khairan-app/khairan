//! Names of the files attached to notes (`docs/contracts.md` §9, "Note attachments"): given by
//! the interface (`add_memo_file`) or read from a dropped file's path (`add_memo_file_path`). The
//! name is shown, searched, written into exports and used for the temporary copy a file is opened
//! from: it never decides where Khairan writes (files are stored under their SHA-256), and every
//! name written to disk goes through [`disk_name`].

use anyhow::{Result, bail};

/// Longest name kept, in characters (what file systems allow, in bytes, for one name).
pub(crate) const MAX_CHARS: usize = 255;

/// Longest name written to disk (an export, a temporary copy), in characters, extension included.
const MAX_DISK_CHARS: usize = 120;

/// Extensions a temporary copy may be opened with in the system's default app: documents, images,
/// audio and video. Anything else (programs, scripts, `.app`, `.command`, `.desktop`, `.exe`,
/// `.sh`, archives, web pages and SVG, which run scripts, Office files with macros) is refused:
/// the user saves it and decides.
const OPENABLE: &[&str] = &[
    "pdf", "png", "jpg", "jpeg", "gif", "webp", "heic", "heif", "bmp", "tif", "tiff", "txt", "md", "markdown", "csv", "tsv", "json", "log",
    "yaml", "yml", "rtf", "doc", "docx", "odt", "xls", "xlsx", "ods", "ppt", "pptx", "odp", "key", "pages", "numbers", "mp3", "m4a", "wav",
    "ogg", "oga", "opus", "flac", "aac", "mp4", "m4v", "mov", "webm", "mkv",
];

/// Invisible characters that change how a name reads without being seen: zero-width spaces and
/// joiners, bidirectional marks, embeddings, overrides and isolates (`facture\u{202E}fdp.exe`
/// reads `facture.exe.pdf`), the word joiner and the byte order mark.
fn invisible(c: char) -> bool {
    matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2069}' | '\u{FEFF}')
}

/// The name of an attachment as Khairan keeps it: the last part of what is given (anything up to a
/// `/` or a `\` is a path and is dropped), control and invisible characters removed, runs of white
/// space made one space, both ends trimmed of spaces and dots.
///
/// # Errors
///
/// « nom de fichier manquant » when nothing is left (or only `.` and `..`), « nom de fichier trop
/// long » over [`MAX_CHARS`] characters once cleaned.
pub(crate) fn checked(name: &str) -> Result<String> {
    let last = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let mut out = String::with_capacity(last.len());
    for c in last.chars().filter(|c| !invisible(*c)) {
        if c.is_control() || c.is_whitespace() {
            if !out.ends_with(' ') {
                out.push(' ');
            }
        } else {
            out.push(c);
        }
    }
    let out = out.trim_matches(|c: char| c == ' ' || c == '.');
    if out.is_empty() {
        bail!("nom de fichier manquant");
    }
    if out.chars().count() > MAX_CHARS {
        bail!("nom de fichier trop long ({MAX_CHARS} caractères au plus)");
    }
    Ok(out.to_string())
}

/// The path of a file to attach, given by the app (a file dropped on a note): absolute, an existing
/// regular file once symbolic links are resolved, at most `MAX_BYTES` (20 MB) as the file system
/// reports it (the read is bounded again). Returns the resolved path and the file's name, checked
/// by [`checked`].
///
/// # Errors
///
/// « chemin du fichier invalide », « fichier introuvable », « ce n'est pas un fichier », « « <name> »
/// dépasse 20 Mo », and a name [`checked`] refuses.
pub(crate) fn checked_path(path: &str) -> Result<(std::path::PathBuf, String)> {
    use anyhow::Context;
    let raw = std::path::Path::new(path.trim());
    if path.trim().is_empty() || !raw.is_absolute() {
        bail!("chemin du fichier invalide");
    }
    let resolved = raw.canonicalize().context("fichier introuvable")?;
    let meta = std::fs::metadata(&resolved).context("fichier introuvable")?;
    if !meta.is_file() {
        bail!("ce n'est pas un fichier");
    }
    // The name the user sees: the dropped file's, not its link target's.
    let name = checked(&raw.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default())?;
    let max = crate::memo_files::MAX_BYTES;
    if meta.len() > max as u64 {
        bail!("« {name} » dépasse {} Mo", max / 1024 / 1024);
    }
    Ok((resolved, name))
}

/// The lowercase extension of `name` (after its last dot), empty when it has none.
pub(crate) fn extension(name: &str) -> String {
    match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() && !ext.is_empty() => ext.to_lowercase(),
        _ => String::new(),
    }
}

/// Whether a copy named `name` may be opened in the system's default app ([`OPENABLE`]).
pub(crate) fn openable(name: &str) -> bool {
    OPENABLE.contains(&extension(name).as_str())
}

/// Device names Windows reserves whatever the extension (`NUL.txt` is the null device).
fn reserved_on_windows(stem: &str) -> bool {
    let upper = stem.trim_end_matches([' ', '.']).to_ascii_uppercase();
    matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (upper.len() == 4
            && (upper.starts_with("COM") || upper.starts_with("LPT"))
            && upper.as_bytes()[3].is_ascii_digit()
            && upper.as_bytes()[3] != b'0')
}

/// `name` made safe to write as one file name on any system (an entry of an export archive, a
/// temporary copy): what a file name cannot hold on macOS, Linux or Windows (`/ \ : * ? " < > |`
/// and control characters) becomes `_`, a leading dot (a hidden file) gets a `_` before it, a
/// reserved Windows device name too, the end is trimmed of spaces and dots, and the name is cut to
/// 120 characters keeping its extension. Never empty (`fichier`).
pub(crate) fn disk_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .filter(|c| !invisible(*c))
        .map(|c| if c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') { '_' } else { c })
        .collect();
    let cleaned = cleaned.trim().trim_end_matches(['.', ' ']);
    let mut out = if cleaned.is_empty() { "fichier".to_string() } else { cleaned.to_string() };
    let stem = out.split('.').next().unwrap_or_default();
    if out.starts_with('.') || reserved_on_windows(stem) {
        out.insert(0, '_');
    }
    if out.chars().count() > MAX_DISK_CHARS {
        let ext = extension(&out);
        // An extension longer than a few characters is not kept apart: the cut takes it.
        let keep = if ext.is_empty() || ext.chars().count() > 16 { 0 } else { ext.chars().count() + 1 };
        let stem: String = out.chars().take(MAX_DISK_CHARS - keep).collect();
        let stem = stem.trim_end_matches(['.', ' ']);
        out = if keep > 0 { format!("{stem}.{ext}") } else { stem.to_string() };
    }
    out
}

/// `name` made distinct from the names already in `taken` (compared without case, as macOS and
/// Windows do): `photo.png`, then `photo (2).png`, `photo (3).png`… The name returned is added to
/// `taken`.
pub(crate) fn distinct(name: &str, taken: &mut std::collections::HashSet<String>) -> String {
    let (stem, ext) = match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => (stem, format!(".{ext}")),
        _ => (name, String::new()),
    };
    let mut candidate = name.to_string();
    let mut n = 2;
    while !taken.insert(candidate.to_lowercase()) {
        candidate = format!("{stem} ({n}){ext}");
        n += 1;
    }
    candidate
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_keeps_its_last_part_only_cleaned() {
        assert_eq!(checked("photo.png").unwrap(), "photo.png");
        assert_eq!(checked("/Users/nobody/Desktop/plan v2.pdf").unwrap(), "plan v2.pdf");
        assert_eq!(checked("C:\\Docs\\..\\devis.xlsx").unwrap(), "devis.xlsx");
        assert_eq!(checked("../../khairan.db").unwrap(), "khairan.db");
        assert_eq!(checked("  compte\t rendu\n.txt  ").unwrap(), "compte rendu .txt");
        assert_eq!(checked("...cachée.").unwrap(), "cachée");
        // The right-to-left override that makes `exe` read backwards is dropped.
        assert_eq!(checked("facture\u{202E}fdp.exe").unwrap(), "facturefdp.exe");
        assert_eq!(checked("a\u{200B}b\u{FEFF}.md").unwrap(), "ab.md");
        for empty in ["", "   ", ".", "..", "dossier/", "a/..", "\u{202E}"] {
            assert_eq!(checked(empty).unwrap_err().to_string(), "nom de fichier manquant", "{empty:?}");
        }
        assert!(checked(&"é".repeat(MAX_CHARS)).is_ok());
        assert_eq!(checked(&"é".repeat(MAX_CHARS + 1)).unwrap_err().to_string(), "nom de fichier trop long (255 caractères au plus)");
    }

    #[test]
    fn only_documents_and_media_open_in_the_default_app() {
        for ok in ["a.pdf", "b.PNG", "c.docx", "d.mov", "notes.md", "x.tar.json"] {
            assert!(openable(ok), "{ok}");
        }
        for refused in [
            "run.command",
            "Steno.app",
            "steno.desktop",
            "setup.exe",
            "install.sh",
            "page.html",
            "dessin.svg",
            "macro.xlsm",
            "archive.zip",
            "script.py",
            "facture.pdf.exe",
            "pdf",
            ".pdf",
            "sans-extension",
            "x.scpt",
            "x.jar",
            "x.bat",
            "x.ps1",
            "x.lnk",
        ] {
            assert!(!openable(refused), "{refused}");
        }
    }

    #[test]
    fn a_disk_name_is_safe_on_every_system() {
        assert_eq!(disk_name("photo.png"), "photo.png");
        assert_eq!(disk_name("a/b\\c:d*e?f\"g<h>i|j.txt"), "a_b_c_d_e_f_g_h_i_j.txt");
        assert_eq!(disk_name(".bashrc"), "_.bashrc");
        assert_eq!(disk_name("NUL.txt"), "_NUL.txt");
        assert_eq!(disk_name("com1"), "_com1");
        assert_eq!(disk_name("COM0.txt"), "COM0.txt");
        assert_eq!(disk_name("console.txt"), "console.txt");
        assert_eq!(disk_name("fin. . "), "fin");
        assert_eq!(disk_name(""), "fichier");
        assert_eq!(disk_name("\u{202E}"), "fichier");
        let long = format!("{}.pdf", "x".repeat(300));
        let cut = disk_name(&long);
        assert_eq!(cut.chars().count(), MAX_DISK_CHARS);
        assert!(cut.ends_with("x.pdf"));
    }

    #[test]
    fn names_are_made_distinct_without_case() {
        let mut taken = std::collections::HashSet::new();
        assert_eq!(distinct("photo.png", &mut taken), "photo.png");
        assert_eq!(distinct("Photo.PNG", &mut taken), "Photo (2).PNG");
        assert_eq!(distinct("photo.png", &mut taken), "photo (3).png");
        assert_eq!(distinct("LISEZMOI", &mut taken), "LISEZMOI");
        assert_eq!(distinct("lisezmoi", &mut taken), "lisezmoi (2)");
    }
}
