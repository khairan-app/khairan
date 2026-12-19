//! Granola's CSV export (`docs/contracts.md` §9, "Transcript batches and Granola exports"): the file
//! Granola sends by e-mail from Settings → Profile → « Generate CSV », one note per row. Its columns
//! are not documented: they are found by their header, case and punctuation ignored, and a file
//! without a title and either a transcript or a summary column is refused. Each row becomes a
//! [`Transcript`]: its transcript read as text (`Me:` / `Them:` / names), its notes and summary as the
//! meeting's notes, its attendees as participants. Khairan never reads Granola's own storage, which is
//! encrypted (its key is in the system keychain, for Granola's app only), and never calls its
//! servers: only what the user exported is read.

use anyhow::{Result, bail};

use super::transcript::{self, Format, Transcript};

/// Largest export accepted: years of notes with their transcripts.
pub(crate) const MAX_BYTES: u64 = 256 * 1024 * 1024;

/// Most rows read from one export; more are left out (and said).
pub(crate) const MAX_ROWS: usize = 5_000;

/// Headers of each column Khairan reads, normalized (lowercase, runs of other characters made `_`).
const TITLE: &[&str] = &["title", "note_title", "meeting_title", "name", "meeting"];
const DATE: &[&str] =
    &["created_at", "created", "date", "meeting_date", "start", "start_time", "started_at", "event_start", "calendar_event_start"];
const ID: &[&str] = &["id", "note_id", "document_id", "doc_id", "granola_id", "meeting_id"];
const URL: &[&str] = &["url", "link", "note_url", "granola_url", "share_url", "note_link"];
/// The user's own notes, then Granola's summary: both become the meeting's notes, in this order.
const NOTES: &[&str] = &["my_notes", "notes", "personal_notes", "notes_markdown", "notes_plain", "user_notes"];
const SUMMARY: &[&str] = &["summary", "note_summary", "enhanced_notes", "ai_summary", "ai_notes", "overview", "content"];
const TRANSCRIPT: &[&str] = &["transcript", "full_transcript", "transcript_text", "meeting_transcript"];
const ATTENDEES: &[&str] = &["attendees", "participants", "people", "attendee_names", "attendee_emails", "invitees"];

fn normalize(header: &str) -> String {
    let lower = header.trim().trim_start_matches('\u{feff}').to_lowercase();
    lower.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join("_")
}

/// One row of an export: its number (from 2, the header being row 1) and what it holds, or why it
/// cannot be imported.
#[derive(Debug)]
pub(crate) struct Row {
    pub line: usize,
    pub note: Result<Transcript>,
}

/// The rows of a Granola CSV export, and whether rows were left out past [`MAX_ROWS`].
///
/// # Errors
///
/// Refuses a file that is not CSV, or whose header has no title column or neither a transcript
/// nor a summary (or notes) column.
pub(crate) fn rows(text: &str) -> Result<(Vec<Row>, bool)> {
    let (records, more) = super::csv::records(text, MAX_ROWS + 1)?;
    let Some((header, body)) = records.split_first() else {
        bail!("export Granola non reconnu : fichier vide");
    };
    let header: Vec<String> = header.iter().map(|h| normalize(h)).collect();
    let find = |names: &[&str]| names.iter().find_map(|n| header.iter().position(|h| h == n));
    let all = |names: &[&str]| names.iter().filter_map(|n| header.iter().position(|h| h == n)).collect::<Vec<_>>();
    let (title, transcript, notes, summary) = (find(TITLE), find(TRANSCRIPT), all(NOTES), all(SUMMARY));
    if title.is_none() || (transcript.is_none() && notes.is_empty() && summary.is_empty()) {
        bail!("export Granola non reconnu : colonnes « title » et « transcript » ou « summary » attendues");
    }
    let (date, id, url, attendees) = (find(DATE), find(ID), find(URL), find(ATTENDEES));
    let more = more || body.len() > MAX_ROWS;
    let rows = body
        .iter()
        .take(MAX_ROWS)
        .enumerate()
        .map(|(i, record)| {
            let cell = |c: Option<usize>| c.and_then(|c| record.get(c)).map(|s| s.trim()).filter(|s| !s.is_empty());
            Row { line: i + 2, note: note(cell, title, transcript, &notes, &summary, date, id, url, attendees) }
        })
        .collect();
    Ok((rows, more))
}

#[expect(clippy::too_many_arguments, reason = "one argument per column found in the header")]
fn note<'a>(
    cell: impl Fn(Option<usize>) -> Option<&'a str>,
    title: Option<usize>,
    transcript: Option<usize>,
    notes: &[usize],
    summary: &[usize],
    date: Option<usize>,
    id: Option<usize>,
    url: Option<usize>,
    attendees: Option<usize>,
) -> Result<Transcript> {
    let mut t = match cell(transcript) {
        Some(text) => transcript::parse(Format::Text, &text.replace("\r\n", "\n")).unwrap_or_else(|_| Transcript::empty(Format::Text)),
        None => Transcript::empty(Format::Text),
    };
    t.title = cell(title).map(|s| super::text::single_line(s, 199)).filter(|s| !s.is_empty());
    let blocks: Vec<&str> = notes.iter().chain(summary).filter_map(|c| cell(Some(*c))).collect();
    t.notes = super::text::block(&blocks.join("\n\n"), transcript::MAX_NOTES_CHARS);
    t.started_at = cell(date).and_then(transcript::front_date);
    t.external_id =
        cell(id).or_else(|| cell(url).and_then(|u| u.trim_end_matches('/').rsplit('/').next())).map(|s| super::text::single_line(s, 200));
    // Without an id, the title and the date stand for one: the same note exported again is
    // recognised as long as neither changed.
    if t.external_id.is_none()
        && let (Some(title), Some(date)) = (&t.title, cell(date))
    {
        t.external_id = Some(super::text::single_line(&format!("{title}|{date}"), 200));
    }
    t.granola = true;
    if let Some(people) = cell(attendees) {
        transcript::add_participants(&mut t, people.split([',', ';', '\n']));
    }
    if t.sentences.is_empty() && t.notes.is_empty() {
        bail!("ni transcription ni notes dans cette note");
    }
    Ok(t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_become_notes_with_their_transcript_notes_and_attendees() {
        let csv = "\u{feff}Title,Created At,Note URL,My notes,Summary,Transcript,Attendees\n\
                   Point Cygne,2026-10-05 14:00:00,https://notes.granola.ai/d/made-up-1,Penser au verrou.,\"## Décisions\n- On garde le verrou.\",\"Me: On commence ?  Them: Oui.\",\"Inès Moreau <ines@exemple.test>, Sacha\"\n\
                   Sans rien,2026-10-06,,,,,\n\
                   Notes seules,2026-10-07,,,Résumé court.,,\n";
        let (rows, more) = rows(csv).unwrap();
        assert!(!more);
        assert_eq!(rows.len(), 3);
        let t = rows[0].note.as_ref().unwrap();
        assert_eq!(rows[0].line, 2);
        assert_eq!(t.title.as_deref(), Some("Point Cygne"));
        assert_eq!(t.external_id.as_deref(), Some("made-up-1"));
        assert!(t.granola && t.started_at.is_some());
        assert_eq!(t.notes, "Penser au verrou.\n\n## Décisions\n- On garde le verrou.");
        let said: Vec<_> = t.sentences.iter().map(|s| (s.speaker.as_deref(), s.text.as_str())).collect();
        assert_eq!(said, [(Some("Me"), "On commence ?"), (Some("Them"), "Oui.")]);
        assert_eq!(t.participants, ["Inès Moreau", "Sacha"]);
        assert!(rows[1].note.as_ref().unwrap_err().to_string().contains("ni transcription"));
        let t = rows[2].note.as_ref().unwrap();
        assert!(t.sentences.is_empty());
        assert_eq!(t.external_id.as_deref(), Some("Notes seules|2026-10-07"), "title and date stand for an id");
    }

    #[test]
    fn an_unknown_export_is_refused() {
        for csv in ["", "name,email\nA,a@exemple.test\n", "transcript\nMe: oui\n"] {
            assert!(rows(csv).unwrap_err().to_string().contains("non reconnu"), "{csv}");
        }
        assert!(rows("Title,Transcript\n\"Point").unwrap_err().to_string().contains("guillemet"));
    }

    #[test]
    fn rows_past_the_limit_are_left_out() {
        let csv = format!("title,summary\n{}", "A,b\n".repeat(MAX_ROWS + 1));
        let (rows, more) = rows(&csv).unwrap();
        assert_eq!(rows.len(), MAX_ROWS);
        assert!(more);
    }

    #[test]
    fn headers_are_compared_without_case_or_punctuation() {
        assert_eq!(normalize(" Created At "), "created_at");
        assert_eq!(normalize("\u{feff}Note-URL"), "note_url");
        assert_eq!(normalize("Full transcript"), "full_transcript");
    }
}
