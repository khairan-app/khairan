use super::*;

fn core() -> Core {
    Core::new(crate::Db::open_in_memory().unwrap(), Default::default()).unwrap()
}

fn fixture(name: &str) -> String {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/granola").join(name).canonicalize().unwrap().display().to_string()
}

fn request(path: &str) -> TranscriptBatchRequest {
    TranscriptBatchRequest { path: path.into(), ..Default::default() }
}

fn participants(core: &Core, id: &str) -> Vec<String> {
    core.db()
        .with(|c| {
            c.prepare("SELECT name FROM meeting_participants WHERE meeting_id=?1 ORDER BY id")?.query_map([id], |r| r.get(0))?.collect()
        })
        .unwrap()
}

#[test]
fn a_granola_csv_lists_its_notes_and_imports_them_once() {
    let core = core();
    let path = fixture("notes-export.csv");
    let p = core.inspect_transcript_batch(&path).unwrap();
    assert_eq!((p.source.as_str(), p.name.as_str(), p.truncated), ("granola_csv", "notes-export.csv", false));
    let keys: Vec<_> = p.items.iter().map(|i| i.key.as_str()).collect();
    assert_eq!(keys, ["row-2", "row-3", "row-4"]);
    let cygne = &p.items[0];
    assert_eq!((cygne.title.as_str(), cygne.sentences, cygne.notes, cygne.participants, cygne.granola), ("Point Cygne", 3, true, 2, true));
    assert!(cygne.started_at.as_deref().is_some_and(|s| s.starts_with("2026-10-05T14:00:00")));
    assert_eq!((p.items[1].sentences, p.items[1].notes), (0, true), "a summary alone makes a meeting");
    assert!(p.items[2].error.as_deref().is_some_and(|e| e.contains("ni transcription ni notes")));

    let done = core.import_transcript_batch(&request(&path)).unwrap();
    assert_eq!((done.created.len(), done.existing), (2, 0));
    assert_eq!(done.failed.len(), 1);
    assert_eq!((done.failed[0].key.as_str(), done.failed[0].title.as_str()), ("row-4", "Note Granola 3"));
    let m = core.db().meeting_detail(&done.created[0]).unwrap().unwrap();
    assert_eq!(m.meeting.title.as_deref(), Some("Point Cygne"));
    assert_eq!(m.origin.as_ref().map(|o| (o.kind.as_str(), o.name.as_str())), Some(("granola", "notes-export.csv")));
    let segs = core.db().segments(&done.created[0], true, true).unwrap();
    let labels: Vec<_> = segs.iter().map(|s| s.speaker.as_str()).collect();
    assert_eq!(labels, ["Moi", "Eux", "Moi"]);
    assert_eq!(participants(&core, &done.created[0]), ["Inès Moreau", "Sacha Lefèvre"]);

    // Imported again: recognised by the note's id, nothing new.
    let again = core.import_transcript_batch(&request(&path)).unwrap();
    assert_eq!((again.created.len(), again.existing, again.failed.len()), (0, 2, 1));
    let p = core.inspect_transcript_batch(&path).unwrap();
    assert_eq!(p.items[0].existing.as_deref(), Some(done.created[0].as_str()));
}

#[test]
fn a_folder_imports_its_transcripts_in_sub_folders_but_not_hidden_ones() {
    let core = core();
    let path = fixture("markdown");
    let p = core.inspect_transcript_batch(&path).unwrap();
    assert_eq!(p.source, "folder");
    let keys: Vec<_> = p.items.iter().map(|i| i.key.as_str()).collect();
    assert_eq!(keys, ["2026-10/atelier-recette.md", "point-equipe-hublot.md", "vide.txt"]);
    let recette = &p.items[0];
    assert_eq!((recette.title.as_str(), recette.sentences, recette.granola), ("Atelier recette", 2, false));
    let standup = &p.items[1];
    assert_eq!(
        (standup.title.as_str(), standup.sentences, standup.notes, standup.participants, standup.granola),
        ("Point d'équipe Hublot", 3, true, 2, true)
    );
    assert!(p.items[2].error.is_some(), "an empty file is listed with its error");

    // Only the chosen ones, in the chosen project.
    let project = core.db().insert_project("Hublot").unwrap();
    let only = TranscriptBatchRequest { keys: vec!["point-equipe-hublot.md".into()], project_id: Some(project), ..request(&path) };
    let done = core.import_transcript_batch(&only).unwrap();
    assert_eq!((done.created.len(), done.existing, done.failed.len()), (1, 0, 0));
    let m = core.db().meeting_detail(&done.created[0]).unwrap().unwrap();
    assert_eq!(m.meeting.project_id, Some(project));
    assert_eq!(m.origin.map(|o| o.kind), Some("granola".into()));
    assert_eq!(participants(&core, &done.created[0]), ["Inès Moreau", "Lou Martin"]);
    let all = core.import_transcript_batch(&request(&path)).unwrap();
    assert_eq!((all.created.len(), all.existing, all.failed.len()), (1, 1, 1));
}

#[test]
fn what_is_neither_a_folder_nor_a_granola_export_is_refused() {
    let core = core();
    let other = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/transcripts/atelier-hublot.md").canonicalize().unwrap();
    for path in ["", "relatif/dossier", other.to_str().unwrap(), "/nulle/part/export.csv"] {
        assert!(core.inspect_transcript_batch(path).is_err(), "{path}");
    }
    let dir = crate::paths::home().join("batch");
    std::fs::create_dir_all(&dir).unwrap();
    let csv = dir.join("contacts.csv");
    std::fs::write(&csv, "Nom,Courriel\nInès,ines@exemple.test\n").unwrap();
    let e = core.inspect_transcript_batch(csv.to_str().unwrap()).unwrap_err();
    assert!(e.to_string().contains("export Granola non reconnu"), "{e}");
    // An archived project is refused before anything is read.
    let project = core.db().insert_project("Archives").unwrap();
    core.db().with(|c| c.execute("UPDATE projects SET archived=1 WHERE id=?1", [project])).unwrap();
    let r = TranscriptBatchRequest { project_id: Some(project), ..request(&fixture("markdown")) };
    assert!(core.import_transcript_batch(&r).is_err());
    assert!(core.db().list_meetings(&Default::default()).unwrap().is_empty());
}

#[test]
fn a_deep_or_large_folder_is_bounded() {
    let root = crate::paths::home().join("deep");
    let mut dir = root.clone();
    for level in 0..=MAX_DEPTH + 1 {
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(format!("niveau-{level}.txt")), "Bonjour.").unwrap();
        dir = dir.join("sous");
    }
    let (files, truncated) = transcript_files(&root);
    assert_eq!(files.len(), MAX_DEPTH + 1, "{files:?}");
    assert!(!truncated);
}
