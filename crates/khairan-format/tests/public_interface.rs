//! `khairan-format` as its users see it: the app and the company server. Made-up data only.

#![cfg(test)]

use khairan_format::archive::{self, Writer};
use khairan_format::{
    EXTENSION, Error, ErrorKind, FORMAT, KIND_MEETING, KIND_PROJECT, LEGACY_EXTENSION, Manifest, ProjectTemplate, SharedMeeting,
    SharedProject, VERSION, check, crypt, has_extension, limits, protect, read, read_file, unlock, write, write_each,
};
use std::io::Write as _;
use std::path::Path;

const ID: &str = "8c1f4a52-1f0e-4f6e-9d55-2a4c1b7e9a10";
const PASSWORD: &str = "nova-2026-revue";

fn manifest() -> Manifest {
    Manifest {
        format: FORMAT.into(),
        version: VERSION,
        kind: KIND_MEETING.into(),
        exported_at: "2026-11-24T11:00:00Z".into(),
        app_version: "2.0.0".into(),
        sender: Some("Camille Martin".into()),
        transcript: false,
        meetings: vec![ID.into()],
    }
}

fn meeting() -> SharedMeeting {
    SharedMeeting {
        share_id: ID.into(),
        title: "Revue Nova".into(),
        started_at: "2026-11-24T10:00:00Z".into(),
        ended_at: None,
        call_app: None,
        summary: None,
        refs: vec![],
        decisions: vec![],
        actions: vec![],
        speakers: vec![],
        participants: vec![],
        segments: vec![],
        notes: vec![],
        chapters: vec![],
        tags: vec!["nova".into()],
    }
}

fn file() -> Vec<u8> {
    write(&manifest(), None, &[meeting()]).unwrap()
}

/// A zip holding these entries, as another program would write it.
fn zipped(entries: &[(&str, String)]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, content) in entries {
        zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(content.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

/// A meeting file of `version`, with only the fields the first files had.
fn first_files(version: u32) -> Vec<u8> {
    let manifest =
        format!(r#"{{"format":"steno","version":{version},"kind":"meeting","exported_at":"2026-01-12T09:00:00Z","meetings":["{ID}"]}}"#);
    let meeting = format!(r#"{{"share_id":"{ID}","title":"Point Atlas","started_at":"2026-01-12T08:00:00Z"}}"#);
    zipped(&[("manifest.json", manifest), (&format!("meetings/{ID}.json"), meeting)])
}

fn refusal(bytes: &[u8]) -> ErrorKind {
    let error = read(bytes).unwrap_err();
    assert_eq!(check(bytes).unwrap_err().to_string(), error.to_string());
    error.kind()
}

#[test]
fn what_is_written_is_read_back() {
    let read = read(&file()).unwrap();
    assert_eq!(read.manifest, manifest());
    assert_eq!(read.project, None);
    assert_eq!(read.meetings, vec![meeting()]);
}

#[test]
fn a_file_is_read_from_the_disk_under_both_extensions() {
    assert!(!has_extension(Path::new("revue.zip")));
    for extension in [EXTENSION, LEGACY_EXTENSION] {
        let path = std::env::temp_dir().join(format!("khairan-format-{}.{extension}", std::process::id()));
        std::fs::write(&path, first_files(VERSION)).unwrap();
        let bytes = read_file(&path);
        std::fs::remove_file(&path).unwrap();
        assert!(has_extension(&path));
        let read = read(&bytes.unwrap()).unwrap();
        assert_eq!(read.meetings[0].title, "Point Atlas");
        assert!(read.meetings[0].tags.is_empty());
    }
    let missing = std::env::temp_dir().join("khairan-format-absent.khairan");
    assert_eq!(read_file(&missing).unwrap_err().kind(), ErrorKind::Other);
}

#[test]
fn a_protected_file_opens_with_its_password_only() {
    let protected = protect(&file(), PASSWORD).unwrap();
    assert!(crypt::is_protected(&protected));
    // Read as it is, without `unlock`, it is only not a file Khairan reads.
    assert_eq!(refusal(&protected), ErrorKind::Invalid);
    assert_eq!(unlock(&protected, None).unwrap_err().kind(), ErrorKind::PasswordRequired);
    assert_eq!(unlock(&protected, Some("another-password")).unwrap_err().kind(), ErrorKind::WrongPassword);
    let plain = unlock(&protected, Some(PASSWORD)).unwrap();
    assert_eq!(read(&plain).unwrap().meetings, vec![meeting()]);
    assert_eq!(crypt::check_password("a").unwrap_err().kind(), ErrorKind::Invalid);
}

#[test]
fn a_file_too_large_damaged_or_newer_is_refused_with_its_kind() {
    assert_eq!(refusal(&vec![0; limits::MAX_INPUT_BYTES + 1]), ErrorKind::TooLarge);
    assert_eq!(refusal(b"not a zip"), ErrorKind::Invalid);
    let whole = file();
    assert_eq!(refusal(&whole[..whole.len() / 2]), ErrorKind::Invalid);
    assert_eq!(refusal(&first_files(VERSION + 1)), ErrorKind::Unsupported);
}

#[test]
fn files_travel_together_in_an_archive() {
    let mut writer = Writer::new();
    writer.add("revue.khairan", &file()).unwrap();
    writer.add("point.steno", &first_files(VERSION + 1)).unwrap();
    let bytes = writer.finish().unwrap();
    let entries = archive::open(&bytes, None).unwrap();
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].file.as_ref().unwrap().meetings, vec![meeting()]);
    assert_eq!(entries[1].file.as_ref().unwrap_err().kind(), ErrorKind::Unsupported);
}

#[test]
fn a_file_the_archive_refuses_leaves_nothing_behind() {
    let mut writer = Writer::new();
    let refused = writer.add("revue.khairan", &vec![0; archive::MAX_ARCHIVE_BYTES]).unwrap_err();
    assert_eq!(refused.kind(), ErrorKind::TooLarge);
    // Neither its size nor its name counts.
    assert_eq!(writer.add("revue.khairan", &file()).unwrap(), "revue.khairan");
    assert_eq!(archive::open(&writer.finish().unwrap(), None).unwrap().len(), 1);
}

#[test]
fn too_many_entries_are_too_large_for_a_file_and_for_an_archive() {
    let names: Vec<String> = (0..=2 * limits::MAX_PROJECT_MEETINGS).map(|i| format!("note-{i}.txt")).collect();
    let entries: Vec<(&str, String)> = names.iter().map(|n| (n.as_str(), String::new())).collect();
    assert_eq!(refusal(&zipped(&entries)), ErrorKind::TooLarge);
    let count = archive::MAX_ARCHIVE_ENTRIES + 1;
    let error = archive::open(&zipped(&entries[..count]), None).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::TooLarge);
    assert_eq!(error.to_string(), format!("archive trop complexe ({count} fichiers internes)"));
}

#[test]
fn a_finished_file_over_the_maximum_is_refused_even_without_a_meeting() {
    let manifest = Manifest { kind: KIND_PROJECT.into(), meetings: vec![], ..manifest() };
    let project = SharedProject { share_id: ID.into(), template: ProjectTemplate::default() };
    let written = |max: usize| write_each::<SharedMeeting, Error>(&manifest, Some(&project), std::iter::empty(), max);
    let length = written(limits::MAX_FILE_BYTES).unwrap().len();
    assert_eq!(written(length).unwrap().len(), length);
    for max in [length - 1, 0] {
        assert_eq!(written(max).unwrap_err().kind(), ErrorKind::TooLarge);
    }
}
