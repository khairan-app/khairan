//! Recordings the user imports (`docs/contracts.md` §9, "Imported recordings"): an audio or video
//! file picked in the app, dropped on the Meetings window or passed to `steno import`. Only its
//! path, name, size and dates are read here, with the few bytes where it says when it was made
//! ([`super::recording_date`]); its content goes to the audio sidecar, which decodes it.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

/// Extensions accepted, lowercase. The sidecar tells whether it can decode the file
/// (`file_unsupported` otherwise): WebM and Matroska only on Linux, Opus on Linux only with ffmpeg.
pub(crate) const EXTENSIONS: &[&str] =
    &["wav", "wave", "mp3", "m4a", "m4b", "aac", "mp4", "m4v", "mov", "ogg", "oga", "opus", "flac", "aif", "aiff", "caf", "webm", "mkv"];

/// Largest file accepted (a 4-hour video weighs a few gigabytes).
pub(crate) const MAX_BYTES: u64 = 20 * 1024 * 1024 * 1024;

/// A recording accepted for import.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RecordingFile {
    /// Absolute path, symbolic links resolved.
    pub path: PathBuf,
    /// File name, as shown.
    pub name: String,
    pub size: u64,
    /// Lowercase extension.
    pub extension: String,
    /// When the recording started, as the file or its name says; else when the file was created (else
    /// last modified), if the system tells.
    pub started: Option<jiff::Timestamp>,
}

/// Checks the path of a recording to import: absolute, an existing regular file, not empty, at most
/// [`MAX_BYTES`], with an extension of [`EXTENSIONS`].
///
/// # Errors
///
/// Each refusal says why, in French (translated at the boundary).
pub(crate) fn checked(path: &str) -> Result<RecordingFile> {
    let raw = Path::new(path.trim());
    if path.trim().is_empty() || !raw.is_absolute() {
        bail!("chemin de l'enregistrement invalide");
    }
    let path = raw.canonicalize().context("enregistrement introuvable")?;
    let meta = std::fs::metadata(&path).context("enregistrement introuvable")?;
    if !meta.is_file() {
        bail!("ce n'est pas un fichier audio ou vidéo");
    }
    let extension = path.extension().and_then(|e| e.to_str()).map(str::to_lowercase).unwrap_or_default();
    if !EXTENSIONS.contains(&extension.as_str()) {
        bail!("format de fichier non pris en charge");
    }
    if meta.len() == 0 {
        bail!("ce fichier est vide");
    }
    if meta.len() > MAX_BYTES {
        bail!("enregistrement trop volumineux (plus de 20 Go)");
    }
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let said = std::fs::File::open(&path)
        .ok()
        .and_then(|mut f| super::recording_date::started_at(&mut f, &name, &jiff::tz::TimeZone::system(), jiff::Timestamp::now()));
    let started = said.or_else(|| meta.created().or_else(|_| meta.modified()).ok().and_then(|t| jiff::Timestamp::try_from(t).ok()));
    Ok(RecordingFile { path, name, size: meta.len(), extension, started })
}

/// Title a recording gets from its file name: the name without its extension, `_` and runs of
/// spaces made single spaces, on one line and at most 200 characters; "Enregistrement importé"
/// when nothing is left.
pub(crate) fn title_from_name(name: &str) -> String {
    let stem = Path::new(name).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let spaced: String = stem.replace('_', " ");
    let title = super::text::single_line(&spaced, 199);
    if title.is_empty() { "Enregistrement importé".into() } else { title }
}

/// Extensions of the other sounds and videos: Khairan does not import them, but no recording leaves the
/// computer whatever its format.
const OTHER_EXTENSIONS: &[&str] = &[
    "3ga", "3gp", "3g2", "3gpp", "3gpp2", "aax", "ac3", "aifc", "alac", "amr", "ape", "asf", "au", "avi", "awb", "bwf", "divx", "ds2",
    "dss", "dts", "dv", "dvf", "eac3", "f4a", "f4p", "f4v", "flv", "gsm", "m1v", "m2p", "m2t", "m2ts", "m2v", "m4p", "m4r", "mka", "mp1",
    "mp2", "mpa", "mpc", "mpe", "mpeg", "mpg", "msv", "mts", "mxf", "ogv", "ogx", "qcp", "ra", "ram", "rf64", "rm", "rmvb", "snd", "spx",
    "tak", "tta", "vob", "voc", "vox", "w64", "weba", "wma", "wmv", "wv",
];

/// First bytes read to tell what a file is ([`is_recording`]): three packets of an MPEG stream.
pub(crate) const START_BYTES: usize = 400;

/// Whether a file is a sound or a video: by its name, or by its first bytes (`start`, up to
/// [`START_BYTES`]) when the name says something else.
pub(crate) fn is_recording(name: &str, start: &[u8]) -> bool {
    let extension = super::file_name::extension(name);
    if EXTENSIONS.contains(&extension.as_str()) || OTHER_EXTENSIONS.contains(&extension.as_str()) {
        return true;
    }
    let at = |from: usize, bytes: &[u8]| start.get(from..from + bytes.len()) == Some(bytes);
    let container = (at(0, b"RIFF") || at(0, b"RF64")) && [b"WAVE", b"AVI ", b"QLCM"].iter().any(|form| at(8, *form))
        || at(0, b"FORM") && (at(8, b"AIFF") || at(8, b"AIFC"))
        // The two formats of dictation machines.
        || at(1, b"dss") || at(1, b"ds2")
        || [
            &b"OggS"[..],
            b"fLaC",
            b"caff",
            b"ID3",
            b"#!AMR",
            b"#!SILK",
            b"FLV",
            b".snd",
            b".RMF",
            b".ra\xFD",
            b"MAC ",
            b"MPCK",
            b"TTA1",
            b"tBaK",
            b"wvpk",
            b"riff\x2E\x91\xCF\x11",
            b"\x06\x0E\x2B\x34\x02\x05\x01\x01",
            b"\x1A\x45\xDF\xA3",
            b"\x30\x26\xB2\x75",
            b"\0\0\x01\xBA",
            b"\0\0\x01\xB3",
        ]
        .iter()
        .any(|magic| at(0, magic));
    // MP4 and QuickTime.
    let mp4 = at(4, b"ftyp") && !is_boxed_image(start) || [&b"moov"[..], b"mdat", b"wide"].iter().any(|atom| at(4, atom));
    // An MP3 or AAC frame: eleven bits set, then a version and a layer that exist. `FF FE` starts a
    // UTF-16 text.
    let frame = matches!(start, [0xFF, second, ..] if matches!(second, 0xE2..=0xE7 | 0xF0..=0xFD));
    // An MPEG stream: packets of 188 bytes that all start with a `G`, after a date in the files of a
    // camera. Its name, `.ts`, is that of a program too: a text has none of its bytes.
    let every = |first: usize, size: usize| (0..3).all(|i| at(first + i * size, b"G"));
    let stream = every(0, 188) || every(4, 192) || extension == "ts" && at(0, b"G") && start.iter().take(16).any(|&b| b == 0);
    container || mp4 || frame || stream
}

/// Whether `start` is that of an image kept in the container of MP4 (HEIC, AVIF, a raw photo): they have their own brands.
pub(super) fn is_boxed_image(start: &[u8]) -> bool {
    let brands = [&b"heic"[..], b"heix", b"heim", b"heis", b"hevc", b"hevx", b"mif1", b"msf1", b"avif", b"avis", b"crx "];
    start.get(4..8) == Some(b"ftyp") && start.get(8..12).is_some_and(|brand| brands.contains(&brand))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sound_or_a_video_is_known_by_its_name_or_its_first_bytes() {
        for name in ["point.wav", "Point.M4A", "réunion.mp4", "x.webm", "x.wma", "x.avi", "x.AMR", "dictée.DS2", "x.3gpp", "x.gsm"] {
            assert!(is_recording(name, b""), "{name}");
        }
        let mut stream = vec![0xFF; START_BYTES];
        let mut camera = stream.clone();
        for i in 0..3 {
            stream[i * 188] = b'G';
            camera[4 + i * 192] = b'G';
        }
        camera[0] = 0;
        let starts: [&[u8]; 16] = [
            &stream,
            &camera,
            b"RIFF\x24\0\0\0QLCMfmt ",
            b"\x02dss\0\0\0\0",
            b"\x03ds2\0\0\0\0",
            b".snd\0\0\0\x18",
            b"wvpk\0\0",
            b"RIFF\x24\0\0\0WAVEfmt ",
            b"ID3\x04\0\0\0\0",
            b"\xFF\xFB\x90\x64",
            b"\xFF\xF1\x50\x80",
            b"OggS\0\x02",
            b"fLaC\0\0",
            b"\0\0\0\x20ftypM4A \0\0\0\0",
            b"\0\0\0\x14ftypqt  \0\0\0\0",
            b"\x1A\x45\xDF\xA3\x01\0",
        ];
        for start in starts {
            assert!(is_recording("notes.bin", start), "{start:?}");
        }
        assert!(is_recording("film.ts", b"G@\0\x10\0\0\xB0\r"));
        for (name, start) in [
            ("main.ts", &b"Grid.register();\nexport {};\n"[..]),
            ("plan.png", b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR"),
            ("photo.jpg", b"\xFF\xD8\xFF\xE0\0\x10JFIF"),
            ("photo.heic", b"\0\0\0\x18ftypheic\0\0\0\0"),
            ("photo.webp", b"RIFF\x24\0\0\0WEBPVP8 "),
            ("texte.txt", b"\xFF\xFEB\0u\0d\0"),
            ("compte.pdf", b"%PDF-1.7"),
            ("compte.docx", b"PK\x03\x04"),
            ("vide", b""),
        ] {
            assert!(!is_recording(name, start), "{name}");
        }
    }

    #[test]
    fn a_recording_is_checked_before_anything_reads_it() {
        let dir = tempfile::tempdir().unwrap();
        let ok = dir.path().join("Atelier_Hublot.M4A");
        std::fs::write(&ok, b"pas vraiment de l'audio").unwrap();
        let r = checked(ok.to_str().unwrap()).unwrap();
        assert_eq!(r.extension, "m4a");
        assert_eq!(r.name, "Atelier_Hublot.M4A");
        assert_eq!(r.size, 23);
        assert!(r.started.is_some());
        let copy = dir.path().join("2026-01-14 10.02.00.mp3");
        std::fs::write(&copy, b"ID3").unwrap();
        let said = checked(copy.to_str().unwrap()).unwrap().started.unwrap().to_zoned_datetime(jiff::tz::TimeZone::system());
        assert_eq!(said.datetime(), jiff::civil::date(2026, 1, 14).at(10, 2, 0, 0), "not the date of the copy");

        let refused = |p: &str| format!("{:#}", checked(p).unwrap_err());
        assert!(refused("relatif.mp3").contains("invalide"));
        assert!(refused("").contains("invalide"));
        assert!(refused(dir.path().join("absent.mp3").to_str().unwrap()).contains("introuvable"));
        assert!(refused(dir.path().to_str().unwrap()).contains("fichier audio"));
        let text = dir.path().join("notes.txt");
        std::fs::write(&text, b"x").unwrap();
        assert!(refused(text.to_str().unwrap()).contains("non pris en charge"));
        let empty = dir.path().join("vide.wav");
        std::fs::write(&empty, b"").unwrap();
        assert!(refused(empty.to_str().unwrap()).contains("vide"));
    }

    #[test]
    fn the_title_comes_from_the_file_name() {
        assert_eq!(title_from_name("Atelier_Hublot  2026.m4a"), "Atelier Hublot 2026");
        assert_eq!(title_from_name("point.équipe.mp3"), "point.équipe");
        assert_eq!(title_from_name(".mp3"), ".mp3");
        assert_eq!(title_from_name("___.wav"), "Enregistrement importé");
        assert_eq!(title_from_name(&format!("{}.wav", "a".repeat(300))).chars().count(), 200);
    }
}
