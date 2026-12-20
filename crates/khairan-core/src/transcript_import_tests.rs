use super::*;
use crate::inbound::transcript::Sentence;

fn core() -> Core {
    Core::new(crate::Db::open_in_memory().unwrap(), Default::default()).unwrap()
}

fn fixture(name: &str) -> String {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/transcripts")
        .join(name)
        .canonicalize()
        .unwrap()
        .display()
        .to_string()
}

fn request(path: &str) -> TranscriptImportRequest {
    TranscriptImportRequest { path: path.into(), started_at: Some("2026-10-05T14:00:00+02:00".into()), ..Default::default() }
}

fn sentence(speaker: Option<&str>) -> Sentence {
    Sentence { t0: None, t1: None, speaker: speaker.map(String::from), text: "Oui.".into() }
}

#[test]
fn speakers_get_labels_in_order_and_the_user_is_me() {
    let s: Vec<Sentence> =
        [Some("Inès"), None, Some("Me"), Some("SACHA"), Some("inès"), Some("Them"), Some("Lou Martin"), Some("Sacha")].map(sentence).into();
    let who = speakers(&s, "  lou martin ");
    assert_eq!(who.labels, ["Eux-1", "Eux", "Moi", "Eux-2", "Eux-1", "Eux", "Moi", "Eux-2"]);
    assert_eq!(who.names, [("Eux-1".to_string(), "Inès".to_string()), ("Eux-2".to_string(), "SACHA".to_string())]);
    // No name in the settings: nobody else is the user.
    assert_eq!(speakers(&[sentence(Some("Lou"))], "").labels, ["Eux-1"]);
}

#[test]
fn markdown_notes_become_blocks_with_their_headings() {
    let notes = "## Points\n\n- Un.\n- Deux.\n\nParagraphe.\n\n# Fin";
    assert_eq!(note_blocks(notes), ["## Points\n- Un.\n- Deux.", "Paragraphe.", "# Fin"]);
    let long = "a".repeat(MAX_NOTE_CHARS + 10);
    assert_eq!(note_blocks(&long)[0].chars().count(), MAX_NOTE_CHARS);
    assert!(note_blocks(" \n\n ").is_empty());
}

#[test]
fn each_format_previews_and_imports_the_same_meeting() {
    let core = core();
    for (name, format, sentences, notes) in [
        ("atelier-hublot.vtt", "vtt", 5, false),
        ("atelier-hublot.srt", "srt", 5, false),
        ("atelier-hublot.txt", "txt", 5, false),
        ("atelier-hublot.md", "md", 3, true),
    ] {
        let path = fixture(name);
        let p = core.inspect_transcript(&path).unwrap();
        assert_eq!((p.format.as_str(), p.sentences, p.notes, p.existing.as_deref()), (format, sentences, notes, None), "{name}");
        assert_eq!(p.speakers[..2], ["Inès Moreau".to_string(), "Sacha Lefèvre".to_string()], "{name}");
        assert_eq!(p.timed, format != "md", "{name}");
        let done = core.import_transcript(&request(&path)).unwrap();
        assert!(done.created);
        let d = core.db().meeting_detail(&done.meeting_id).unwrap().unwrap();
        assert_eq!(d.meeting.status, "done");
        // Written in the computer's time zone: the same instant whatever it is.
        let at: jiff::Timestamp = d.meeting.started_at.parse().unwrap();
        assert_eq!(at, "2026-10-05T12:00:00Z".parse::<jiff::Timestamp>().unwrap(), "{name}");
        let origin = d.origin.unwrap();
        assert_eq!((origin.kind.as_str(), origin.name.as_str()), ("file", name));
        let names: Vec<_> = d.speakers.iter().filter_map(|s| s.display_name.clone()).collect();
        assert!(names.contains(&"Inès Moreau".to_string()) && names.contains(&"Sacha Lefèvre".to_string()), "{name}: {names:?}");
        assert_eq!(d.notes.is_empty(), !notes, "{name}");
        let segs = core.db().segments(&done.meeting_id, true, true).unwrap();
        assert_eq!(segs.len(), sentences);
        assert_eq!(segs[0].text, "Bonjour à tous, on fait le point sur le lot deux du projet Hublot.");
    }
    // The title comes from the file (Markdown) or its name.
    assert_eq!(core.inspect_transcript(&fixture("atelier-hublot.md")).unwrap().title, "Atelier Hublot");
    assert_eq!(core.inspect_transcript(&fixture("atelier-hublot.vtt")).unwrap().title, "atelier-hublot");
}

#[test]
fn a_file_giving_an_id_is_imported_once() {
    let core = core();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("point.md");
    std::fs::write(&path, "---\nid: made-up-42\ntitle: Point Cygne\n---\nNotes.\n").unwrap();
    let path = path.to_str().unwrap();
    let first = core.import_transcript(&request(path)).unwrap();
    assert!(first.created);
    assert_eq!(core.inspect_transcript(path).unwrap().existing.as_deref(), Some(first.meeting_id.as_str()));
    let again = core.import_transcript(&request(path)).unwrap();
    assert_eq!(again, TranscriptImported { meeting_id: first.meeting_id.clone(), created: false });
    assert_eq!(core.db().list_meetings(&Default::default()).unwrap().len(), 1);
}

#[test]
fn confidentiality_project_title_and_context() {
    let core = core();
    let mut s = core.settings();
    s.privacy.excluded_titles = vec!["rh".into()];
    core.save_settings(s).unwrap();
    let mut r = request(&fixture("atelier-hublot.srt"));
    r.title = Some("Entretien RH".into());
    r.context = Some("  Atelier mensuel.  ".into());
    let id = core.import_transcript(&r).unwrap().meeting_id;
    let m = core.db().get_meeting(&id).unwrap().unwrap();
    assert_eq!(m.title.as_deref(), Some("Entretien RH"));
    assert!(m.confidential, "an excluded word in the title");
    assert_eq!(core.db().meeting_context(&id).unwrap().text, "Atelier mensuel.");

    let secret = core.db().insert_project("Fusion Cygne").unwrap();
    core.db().with(|c| c.execute("UPDATE projects SET confidential=1 WHERE id=?1", [secret])).unwrap();
    let mut r = request(&fixture("atelier-hublot.vtt"));
    r.project_id = Some(secret);
    let m = core.db().get_meeting(&core.import_transcript(&r).unwrap().meeting_id).unwrap().unwrap();
    assert!(m.confidential && m.project_id == Some(secret));

    r.project_id = Some(9_999);
    assert!(format!("{:#}", core.import_transcript(&r).unwrap_err()).contains("projet introuvable"));
    r.project_id = None;
    r.started_at = Some("hier".into());
    assert!(core.import_transcript(&r).is_err());
}

#[test]
fn nothing_is_written_for_a_refused_file() {
    let core = core();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("vide.vtt");
    std::fs::write(&path, "WEBVTT\n\n").unwrap();
    let e = core.import_transcript(&request(path.to_str().unwrap())).unwrap_err();
    assert!(e.to_string().contains("aucune phrase"), "{e}");
    assert!(core.db().list_meetings(&Default::default()).unwrap().is_empty());
}
