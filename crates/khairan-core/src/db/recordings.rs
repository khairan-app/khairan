//! What a recording import (`crate::recording_import`) or a transcript import
//! (`crate::transcript_import`) writes: one new meeting, in one transaction.

use super::Db;
use super::meetings::new_meeting_id;
use super::shares::open_project;
use crate::model::MeetingOrigin;
use anyhow::{Result, bail};
use rusqlite::{OptionalExtension, params};

/// Where an imported meeting comes from, when it is another tool's file (`meeting_origins`).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Origin {
    /// `file` (a transcript file) or `granola` (a Granola export).
    pub kind: String,
    /// The file's name, as shown.
    pub name: String,
    /// The id the file gives the meeting in the tool it comes from, if any.
    pub external_id: Option<String>,
}

/// A transcribed recording, or a transcript file, checked, to save as a meeting
/// ([`Db::insert_imported_recording`]).
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct ImportedRecording {
    pub title: String,
    /// Start of the recording, local time.
    pub started_at: jiff::ZonedDateTime,
    /// Length of the recording in seconds: the meeting ends that long after its start.
    pub duration: f64,
    pub project_id: Option<i64>,
    /// Asked by the user, or the title has an excluded word (the project's own is added here).
    pub confidential: bool,
    /// The settings' correlation mode, as for a meeting listened to.
    pub correlation: crate::model::CorrelationMode,
    /// Context text given at import (empty: none).
    pub context: String,
    /// Sentences in order: start and end (seconds from the start of the file, `None` when the file
    /// gives no time), speaker label (`Moi` for the user, `Eux` or `Eux-N` for the others), text.
    pub sentences: Vec<(Option<f64>, Option<f64>, String, String)>,
    /// Names of the speakers a transcript file names: label (`Eux-N`) and name.
    pub names: Vec<(String, String)>,
    /// Notes of the meeting, one per block, added after it (empty: none).
    pub notes: Vec<String>,
    /// Participants the file names (typed ones, as for a shared meeting).
    pub participants: Vec<String>,
    /// Another tool's file it comes from; `None` for a recording.
    pub origin: Option<Origin>,
}

impl Db {
    /// Creates the meeting of an imported recording or transcript: done, titled by the user, in its
    /// project (which must exist and not be archived), confidential when asked or when that project
    /// is, its sentences on channel `them` (`me` for the user's own, none private, none an echo),
    /// each timed from the start of the recording (at its start when untimed), its speakers and
    /// their names, its notes, its context and its origin. Returns its id, and the notes creating
    /// it confidential made confidential (`links::spread`).
    pub(crate) fn insert_imported_recording(&self, r: &ImportedRecording) -> Result<(String, Vec<i64>)> {
        if r.sentences.is_empty() && r.notes.is_empty() {
            bail!("aucune parole reconnue dans cet enregistrement");
        }
        self.try_tx(|t| {
            let project_confidential = match r.project_id {
                Some(p) => open_project(t, p)?,
                None => false,
            };
            let id = new_meeting_id(t, &r.started_at, Some(&r.title))?;
            if !crate::paths::valid_meeting_id(&id) {
                bail!("identifiant de réunion invalide");
            }
            let confidential = r.confidential || project_confidential;
            let at = |seconds: f64| {
                // Offsets are finite and non-negative (checked by `recording_import::follow`); an
                // absurdly large one saturates rather than failing the whole import.
                let offset = jiff::SignedDuration::try_from_secs_f64(seconds.max(0.0)).unwrap_or(jiff::SignedDuration::MAX);
                khairan_protocol::iso8601(&r.started_at.saturating_add(offset))
            };
            t.execute(
                "INSERT INTO meetings (id, title, title_source, started_at, ended_at, status, confidential, correlation, call_app, project_id) \
                 VALUES (?1,?2,'user',?3,?4,'done',?5,?6,NULL,?7)",
                params![
                    id,
                    r.title,
                    khairan_protocol::iso8601(&r.started_at),
                    at(r.duration),
                    confidential as i64,
                    r.correlation,
                    r.project_id
                ],
            )?;
            {
                let mut insert = t.prepare(
                    "INSERT INTO segments (meeting_id, seq, ts, t0, t1, channel, speaker, text, private, is_echo) \
                     VALUES (?1,?2,?3,?4,?5,?6,?7,?8,0,0)",
                )?;
                for (seq, (t0, t1, speaker, text)) in (1_i64..).zip(&r.sentences) {
                    let channel = if speaker == "Moi" { "me" } else { "them" };
                    insert.execute(params![id, seq, at(t0.unwrap_or(0.0)), t0, t1, channel, speaker, text])?;
                }
            }
            let mut labels: Vec<&str> = r.sentences.iter().map(|s| s.2.as_str()).filter(|l| !matches!(*l, "Eux" | "Moi")).collect();
            labels.sort_unstable();
            labels.dedup();
            for label in labels {
                let name = r.names.iter().find(|(l, _)| l == label).map(|(_, n)| n.as_str());
                t.execute("INSERT OR IGNORE INTO speakers (meeting_id, label, display_name) VALUES (?1,?2,?3)", params![id, label, name])?;
            }
            let now = crate::now_iso();
            for note in r.notes.iter().filter(|n| !n.trim().is_empty()) {
                t.execute(
                    "INSERT INTO notes (meeting_id, ts, text, source, at_s, kind, private) VALUES (?1,?2,?3,'import',NULL,'text',0)",
                    params![id, now, note],
                )?;
            }
            for name in &r.participants {
                t.execute(
                    "INSERT INTO meeting_participants (meeting_id, name, email, source) VALUES (?1,?2,NULL,'manual')",
                    params![id, name],
                )?;
            }
            if let Some(o) = &r.origin {
                t.execute(
                    "INSERT INTO meeting_origins (meeting_id, kind, name, external_id, imported_at) VALUES (?1,?2,?3,?4,?5)",
                    params![id, o.kind, o.name, o.external_id, now],
                )?;
            }
            if !r.context.trim().is_empty() {
                t.execute(
                    "INSERT INTO meeting_context (meeting_id, text, template, updated_at) VALUES (?1,?2,NULL,?3)",
                    params![id, r.context.trim(), now],
                )?;
            }
            // `new_meeting_id` gives no id a note cites, so this flags nothing today; it keeps the
            // rule that every write runs the spread (`links::spread`).
            let flagged =
                if confidential { super::privacy::spread_withdrawing(t, &super::links::Seeds::meeting(&id))? } else { Vec::new() };
            Ok((id, flagged))
        })
    }

    /// The meeting already imported from a file of `kind` that gave this id, if any.
    pub(crate) fn origin_meeting(&self, kind: &str, external_id: &str) -> Result<Option<String>> {
        self.with(|c| {
            c.query_row("SELECT meeting_id FROM meeting_origins WHERE kind=?1 AND external_id=?2", params![kind, external_id], |r| r.get(0))
                .optional()
        })
    }

    /// Where the meeting came from when it was imported from another tool's file.
    pub(crate) fn meeting_origin(&self, meeting_id: &str) -> Result<Option<MeetingOrigin>> {
        self.with(|c| {
            c.query_row("SELECT kind, name, imported_at FROM live_meeting_origins WHERE meeting_id=?1", [meeting_id], |r| {
                Ok(MeetingOrigin { kind: r.get(0)?, name: r.get(1)?, imported_at: r.get(2)? })
            })
            .optional()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn count(db: &Db) -> i64 {
        db.with(|c| c.query_row("SELECT COUNT(*) FROM meetings", [], |r| r.get(0))).unwrap()
    }

    fn recording() -> ImportedRecording {
        ImportedRecording {
            title: "Atelier Hublot".into(),
            started_at: "2026-10-05T14:00:00+02:00[Europe/Paris]".parse().unwrap(),
            duration: 612.5,
            project_id: None,
            confidential: false,
            correlation: crate::model::CorrelationMode::Auto,
            context: String::new(),
            sentences: vec![
                (Some(1.25), Some(4.5), "Eux-1".into(), "On commence par le planning.".into()),
                (Some(5.0), Some(9.5), "Eux-2".into(), "Le lot deux est en retard.".into()),
                (Some(10.0), Some(12.0), "Eux-1".into(), "On décale la recette.".into()),
            ],
            ..Default::default()
        }
    }

    #[test]
    fn a_recording_becomes_a_done_meeting_with_its_speakers() {
        let db = Db::open_in_memory().unwrap();
        let mut r = recording();
        r.context = "  Atelier de planification du lot deux.  ".into();
        let id = db.insert_imported_recording(&r).unwrap().0;
        assert_eq!(id, "2026-10-05-1400-atelier-hublot");
        let m = db.get_meeting(&id).unwrap().unwrap();
        assert_eq!(m.status, "done");
        assert_eq!(m.title.as_deref(), Some("Atelier Hublot"));
        assert!(!m.confidential && !m.in_person());
        assert_eq!(m.started_at, "2026-10-05T14:00:00+02:00");
        assert_eq!(m.ended_at.as_deref(), Some("2026-10-05T14:10:12+02:00"));
        let segs = db.segments(&id, true, true).unwrap();
        assert_eq!(segs.len(), 3);
        assert_eq!(segs[1].ts, "2026-10-05T14:00:05+02:00");
        assert_eq!((segs[1].t0, segs[1].t1), (Some(5.0), Some(9.5)));
        assert_eq!(segs.iter().map(|s| s.speaker.as_str()).collect::<Vec<_>>(), ["Eux-1", "Eux-2", "Eux-1"]);
        assert!(segs.iter().all(|s| s.channel == "them" && !s.private && !s.is_echo));
        assert_eq!(db.meeting_context(&id).unwrap().text, "Atelier de planification du lot deux.");
        // The same recording imported again is another meeting.
        assert_ne!(db.insert_imported_recording(&r).unwrap().0, id);
    }

    #[test]
    fn a_confidential_project_makes_the_meeting_confidential_and_an_archived_one_is_refused() {
        let db = Db::open_in_memory().unwrap();
        let secret = db.insert_project("Fusion Cygne").unwrap();
        db.with(|c| c.execute("UPDATE projects SET confidential=1 WHERE id=?1", [secret])).unwrap();
        let mut r = recording();
        r.project_id = Some(secret);
        let id = db.insert_imported_recording(&r).unwrap().0;
        let m = db.get_meeting(&id).unwrap().unwrap();
        assert!(m.confidential);
        assert_eq!(m.project_id, Some(secret));

        db.with(|c| c.execute("UPDATE projects SET archived=1 WHERE id=?1", [secret])).unwrap();
        let before = count(&db);
        assert!(db.insert_imported_recording(&r).is_err());
        assert_eq!(count(&db), before, "nothing written");
    }

    #[test]
    fn a_transcript_keeps_its_names_notes_untimed_sentences_and_origin() {
        let db = Db::open_in_memory().unwrap();
        let mut r = recording();
        r.sentences = vec![
            (None, None, "Moi".into(), "On commence ?".into()),
            (None, None, "Eux-1".into(), "Oui.".into()),
            (None, None, "Eux".into(), "Allons-y.".into()),
        ];
        r.names = vec![("Eux-1".into(), "Inès Moreau".into())];
        r.notes = vec!["## Décisions\n- On décale la recette.".into(), "  ".into()];
        r.origin = Some(Origin { kind: "file".into(), name: "point.vtt".into(), external_id: Some("made-up-1".into()) });
        r.participants = vec!["Inès Moreau".into(), "Lou".into()];
        let id = db.insert_imported_recording(&r).unwrap().0;
        let segs = db.segments(&id, true, true).unwrap();
        assert_eq!(segs.iter().map(|s| s.channel.as_str()).collect::<Vec<_>>(), ["me", "them", "them"]);
        assert!(segs.iter().all(|s| s.t0.is_none() && s.t1.is_none() && s.ts == "2026-10-05T14:00:00+02:00"));
        let named: Vec<_> = db.speakers(&id).unwrap().into_iter().filter_map(|s| s.display_name.map(|n| (s.label, n))).collect();
        assert_eq!(named, [("Eux-1".to_string(), "Inès Moreau".to_string())]);
        let notes = db.notes(&id).unwrap();
        assert_eq!(notes.len(), 1);
        assert_eq!(
            (notes[0].text.as_str(), notes[0].source.as_str(), notes[0].at_s),
            ("## Décisions\n- On décale la recette.", "import", None)
        );
        let participants: Vec<String> = db
            .with(|c| {
                c.prepare("SELECT name FROM meeting_participants WHERE meeting_id=?1 ORDER BY id")?
                    .query_map([&id], |r| r.get(0))?
                    .collect()
            })
            .unwrap();
        assert_eq!(participants, ["Inès Moreau", "Lou"]);
        assert_eq!(db.origin_meeting("file", "made-up-1").unwrap().as_deref(), Some(id.as_str()));
        assert_eq!(db.origin_meeting("granola", "made-up-1").unwrap(), None);
        let origin = db.meeting_origin(&id).unwrap().unwrap();
        assert_eq!((origin.kind.as_str(), origin.name.as_str()), ("file", "point.vtt"));
        // The same id twice is refused, and deleting the meeting forgets it.
        assert!(db.insert_imported_recording(&r).is_err());
        let _ = db.delete_meeting(&id).unwrap();
        assert_eq!(db.origin_meeting("file", "made-up-1").unwrap(), None);
    }

    /// Importing the same recording again rebuilds the same id: once the meeting is deleted, an id a
    /// note still cites through one of its actions or decisions is not given again, or the
    /// reference would point at the new meeting's action.
    #[test]
    fn a_reimport_never_takes_an_id_a_note_cites_through_an_action_or_a_decision() {
        use crate::db::memos::NewMemo;
        let db = Db::open_in_memory().unwrap();
        let cite = |body: &str| {
            db.insert_memo(&NewMemo { title: "Suivi", body, project_id: None, confidential: false, source: "typed" }).unwrap().id
        };
        let r = recording();
        let first = db.insert_imported_recording(&r).unwrap().0;
        let actions = [crate::model::NewAction { text: "Relancer le fournisseur".into(), ..Default::default() }];
        db.replace_decisions_actions(&first, &["Garder le lot deux".into()], &actions).unwrap();
        let action = db.actions(&first).unwrap()[0].id;
        let decision = db.decisions(&first).unwrap()[0].id;
        let by_action = cite(&format!("Voir [la relance](steno:action/{first}/{action})"));
        let _ = db.delete_meeting(&first).unwrap();
        let second = db.insert_imported_recording(&r).unwrap().0;
        assert_eq!(second, format!("{first}-2"), "cited through an action");

        db.delete_memo(by_action).unwrap();
        let _ = db.delete_meeting(&second).unwrap();
        cite(&format!("Voir [le choix](steno:decision/{first}/{decision})"));
        assert_eq!(db.insert_imported_recording(&r).unwrap().0, format!("{first}-2"), "cited through a decision");

        // A citation of another id that starts the same (`…-hublot-2/…`) leaves this one free.
        let other = Db::open_in_memory().unwrap();
        other
            .insert_memo(&NewMemo {
                title: "Suivi",
                body: &format!("[A](steno:action/{first}-2/1) [B](steno:decision/{first}x/1)"),
                project_id: None,
                confidential: false,
                source: "typed",
            })
            .unwrap();
        assert_eq!(other.insert_imported_recording(&r).unwrap().0, first);
    }

    #[test]
    fn notes_alone_make_a_meeting() {
        let db = Db::open_in_memory().unwrap();
        let mut r = recording();
        r.sentences.clear();
        r.notes = vec!["Notes seules.".into()];
        let id = db.insert_imported_recording(&r).unwrap().0;
        assert!(db.segments(&id, true, true).unwrap().is_empty());
        assert_eq!(db.notes(&id).unwrap().len(), 1);
    }

    #[test]
    fn nothing_is_written_without_sentences() {
        let db = Db::open_in_memory().unwrap();
        let mut r = recording();
        r.sentences.clear();
        assert!(db.insert_imported_recording(&r).is_err());
        assert_eq!(count(&db), 0);
    }
}
