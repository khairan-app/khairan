//! Transcript segments, speakers and notes.

use super::Db;
use super::rows::{SEGMENT_COLS, segment_row};
use crate::model::*;
use crate::now_iso;
use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, Transaction, params};

/// True if the meeting exists (checked before writing a row that refers to it, so that an unknown
/// id gets a readable error instead of SQLite's foreign key failure).
fn meeting_exists(c: &Connection, id: &str) -> rusqlite::Result<bool> {
    c.query_row("SELECT EXISTS (SELECT 1 FROM live_meetings WHERE id=?1)", [id], |r| r.get(0))
}

/// Segment à insérer (le `seq` est attribué par la base).
#[derive(Debug, Clone)]
pub struct NewSegment {
    pub meeting_id: String,
    pub ts: String,
    pub t0: Option<f64>,
    pub t1: Option<f64>,
    pub channel: String,
    pub speaker: String,
    pub text: String,
    pub private: bool,
    pub is_echo: bool,
}

/// A line of the notepad to insert ([`Db::insert_note`]).
#[derive(Debug, Clone, Copy)]
pub(crate) struct NewNote<'a> {
    pub meeting_id: &'a str,
    pub text: &'a str,
    pub source: &'a str,
    /// [`NOTE_TEXT`] or [`NOTE_MARK`].
    pub kind: &'a str,
    pub at_s: Option<f64>,
    pub private: bool,
    /// When it was started; now when `None`.
    pub ts: Option<&'a str>,
}

fn insert(t: &Transaction<'_>, s: &NewSegment) -> rusqlite::Result<Segment> {
    let seq: i64 = t.query_row("SELECT COALESCE(MAX(seq),0)+1 FROM segments WHERE meeting_id=?1", [&s.meeting_id], |r| r.get(0))?;
    t.execute(
        "INSERT INTO segments (meeting_id, seq, ts, t0, t1, channel, speaker, text, private, is_echo) \
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
        params![s.meeting_id, seq, s.ts, s.t0, s.t1, s.channel, s.speaker, s.text, s.private as i64, s.is_echo as i64],
    )?;
    Ok(Segment {
        id: t.last_insert_rowid(),
        meeting_id: s.meeting_id.clone(),
        seq,
        ts: s.ts.clone(),
        t0: s.t0,
        t1: s.t1,
        channel: s.channel.clone(),
        speaker: s.speaker.clone(),
        text: s.text.clone(),
        private: s.private,
        is_echo: s.is_echo,
        request_id: None,
        original_text: None,
    })
}

impl Db {
    // ---------------------------------------------------------------- segments

    /// Time of the meeting's last transcribed sentence, if any.
    pub(crate) fn last_segment_ts(&self, meeting_id: &str) -> Result<Option<String>> {
        self.with(|c| {
            c.query_row("SELECT ts FROM live_segments WHERE meeting_id=?1 ORDER BY seq DESC LIMIT 1", [meeting_id], |r| r.get(0)).optional()
        })
    }

    /// Latest end of the meeting's sentences, in seconds on the recording's timeline, if any.
    pub(crate) fn max_segment_end_s(&self, meeting_id: &str) -> Result<Option<f64>> {
        self.with(|c| c.query_row("SELECT MAX(t1) FROM live_segments WHERE meeting_id=?1", [meeting_id], |r| r.get(0)))
    }

    pub fn insert_segment(&self, s: &NewSegment) -> Result<Segment> {
        self.tx(|t| insert(t, s))
    }

    /// Writes sentences of a meeting, all of them or none; none once it is in the trash.
    pub(crate) fn insert_segments(&self, meeting_id: &str, sentences: &[NewSegment]) -> Result<Vec<Segment>> {
        self.tx(|t| match meeting_exists(t, meeting_id)? {
            true => sentences.iter().map(|s| insert(t, s)).collect(),
            false => Ok(vec![]),
        })
    }

    pub(crate) fn get_segment(&self, id: i64) -> Result<Option<Segment>> {
        self.with(|c| c.query_row(&format!("SELECT {SEGMENT_COLS} FROM live_segments WHERE id=?1"), [id], segment_row).optional())
    }

    pub(crate) fn mark_echo(&self, segment_id: i64) -> Result<()> {
        self.with(|c| c.execute("UPDATE segments SET is_echo=1 WHERE id=?1", [segment_id]))?;
        Ok(())
    }

    pub(crate) fn link_segments_to_request(&self, ids: &[i64], request_id: &str) -> Result<()> {
        self.tx(|t| {
            for id in ids {
                t.execute("UPDATE segments SET request_id=?2 WHERE id=?1", params![id, request_id])?;
            }
            Ok(())
        })
    }

    pub fn segments(&self, meeting_id: &str, include_private: bool, include_echo: bool) -> Result<Vec<Segment>> {
        self.segments_from("live_segments", meeting_id, include_private, include_echo)
    }

    /// Every sentence of a meeting, one of the trash included: the kept audio is encoded without
    /// its asides.
    pub(crate) fn any_segments(&self, meeting_id: &str) -> Result<Vec<Segment>> {
        self.segments_from("segments", meeting_id, true, true)
    }

    fn segments_from(&self, table: &str, meeting_id: &str, include_private: bool, include_echo: bool) -> Result<Vec<Segment>> {
        self.with(|c| {
            let mut sql = format!("SELECT {SEGMENT_COLS} FROM {table} s WHERE meeting_id=?1 ");
            if !include_private {
                sql.push_str("AND private=0 ");
            }
            if !include_echo {
                sql.push_str("AND is_echo=0 ");
            }
            // Ordre chronologique : les deux canaux arrivent avec un décalage (une longue phrase
            // du micro est enregistrée après les réponses courtes de l'appel). Une phrase sans
            // horodatage reste derrière la précédente.
            sql.push_str(&format!(
                "ORDER BY COALESCE(t0, (SELECT p.t0 FROM {table} p WHERE p.meeting_id=s.meeting_id \
                 AND p.seq < s.seq AND p.t0 IS NOT NULL ORDER BY p.seq DESC LIMIT 1), 0), seq"
            ));
            let mut st = c.prepare(&sql)?;
            let rows = st.query_map([meeting_id], segment_row)?;
            rows.collect()
        })
    }

    /// Forgets what was written of the meeting from that second of its recording on.
    pub(crate) fn drop_segments_from(&self, meeting_id: &str, from_s: f64) -> Result<()> {
        self.with(|c| c.execute("DELETE FROM segments WHERE meeting_id=?1 AND t0 >= ?2", params![meeting_id, from_s]))?;
        Ok(())
    }

    /// Supprime une phrase de la transcription ; renvoie l'identifiant de sa réunion.
    pub(crate) fn delete_segment(&self, segment_id: i64) -> Result<Option<String>> {
        self.with(|c| {
            let mid: Option<String> =
                c.query_row("SELECT meeting_id FROM live_segments WHERE id=?1", [segment_id], |r| r.get(0)).optional()?;
            c.execute("DELETE FROM segments WHERE id=?1 AND EXISTS (SELECT 1 FROM live_segments WHERE id=?1)", [segment_id])?;
            Ok(mid)
        })
    }

    /// Replaces the text of a sentence the user did not correct (end-of-meeting re-transcription):
    /// a hand correction is never undone. False when the sentence was left as it was.
    pub(crate) fn set_segment_text(&self, segment_id: i64, text: &str) -> Result<bool> {
        self.with(|c| {
            let n = c.execute("UPDATE segments SET text=?2 WHERE id=?1 AND original_text IS NULL", params![segment_id, text])?;
            Ok(n > 0)
        })
    }

    /// Corrects the text of a sentence by hand (`Some`), or brings back the text it was transcribed
    /// with (`None`). The first correction keeps the transcribed text in `original_text`; a text
    /// equal to it restores the sentence. Its times, speaker, aside and echo marks never change.
    /// `None` for an unknown sentence.
    pub(crate) fn edit_segment_text(&self, segment_id: i64, text: Option<&str>) -> Result<Option<Segment>> {
        self.tx(|t| {
            let sql = format!("SELECT {SEGMENT_COLS} FROM live_segments WHERE id=?1");
            let Some(seg) = t.query_row(&sql, [segment_id], segment_row).optional()? else {
                return Ok(None);
            };
            let original = seg.original_text.as_deref().unwrap_or(&seg.text);
            match text {
                Some(new) if new != original => {
                    t.execute("UPDATE segments SET text=?2, original_text=?3 WHERE id=?1", params![segment_id, new, original])?;
                }
                // Restored, or written back as it was transcribed.
                _ => {
                    t.execute("UPDATE segments SET text=?2, original_text=NULL WHERE id=?1", params![segment_id, original])?;
                }
            }
            t.query_row(&sql, [segment_id], segment_row).optional()
        })
    }

    pub(crate) fn set_segment_speaker(&self, segment_id: i64, speaker: &str) -> Result<()> {
        self.with(|c| c.execute("UPDATE segments SET speaker=?2 WHERE id=?1", params![segment_id, speaker]))?;
        Ok(())
    }

    // ---------------------------------------------------------------- intervenants

    pub(crate) fn upsert_speaker(&self, meeting_id: &str, label: &str, display_name: Option<&str>) -> Result<()> {
        self.with(|c| {
            c.execute(
                "INSERT INTO speakers (meeting_id, label, display_name) VALUES (?1,?2,?3) \
                 ON CONFLICT(meeting_id, label) DO UPDATE SET display_name=COALESCE(excluded.display_name, display_name)",
                params![meeting_id, label, display_name],
            )
        })?;
        Ok(())
    }

    /// # Errors
    ///
    /// Fails with « réunion introuvable » for an unknown meeting.
    pub fn rename_speaker(&self, meeting_id: &str, label: &str, display_name: &str) -> Result<()> {
        let dn = display_name.trim();
        self.try_tx(|t| {
            if !meeting_exists(t, meeting_id)? {
                anyhow::bail!("réunion introuvable");
            }
            t.execute(
                "INSERT INTO speakers (meeting_id, label, display_name) VALUES (?1,?2,?3) \
                 ON CONFLICT(meeting_id, label) DO UPDATE SET display_name=excluded.display_name",
                params![meeting_id, label, if dn.is_empty() { None } else { Some(dn) }],
            )?;
            Ok(())
        })
    }

    pub(crate) fn speakers(&self, meeting_id: &str) -> Result<Vec<Speaker>> {
        self.with(|c| {
            let mut st = c.prepare(
                "SELECT label, display_name FROM live_speakers WHERE meeting_id=?1 \
                 UNION SELECT DISTINCT speaker, NULL FROM live_segments WHERE meeting_id=?1 \
                   AND speaker NOT IN (SELECT label FROM live_speakers WHERE meeting_id=?1) \
                 ORDER BY 1",
            )?;
            let rows = st.query_map([meeting_id], |r| Ok(Speaker { label: r.get(0)?, display_name: r.get(1)? }))?;
            rows.collect()
        })
    }

    /// Tous les noms d'intervenants connus (pour les contrôles du mot d'appel).
    pub(crate) fn all_speaker_names(&self) -> Result<Vec<String>> {
        self.with(|c| {
            let mut st =
                c.prepare("SELECT DISTINCT display_name FROM live_speakers WHERE display_name IS NOT NULL AND display_name <> ''")?;
            let rows = st.query_map([], |r| r.get(0))?;
            rows.collect()
        })
    }

    // ---------------------------------------------------------------- notes

    /// Fails with « réunion introuvable » for an unknown meeting.
    #[cfg(test)]
    pub(crate) fn add_note(&self, meeting_id: &str, text: &str, source: &str) -> Result<Note> {
        self.insert_note(&NewNote { meeting_id, text, source, kind: NOTE_TEXT, at_s: None, private: false, ts: None })
    }

    /// Adds a line of the notepad. Fails with « réunion introuvable » for an unknown meeting.
    pub(crate) fn insert_note(&self, n: &NewNote<'_>) -> Result<Note> {
        let ts = n.ts.map(str::to_string).unwrap_or_else(now_iso);
        let id = self.try_tx(|t| {
            if !meeting_exists(t, n.meeting_id)? {
                anyhow::bail!("réunion introuvable");
            }
            t.execute(
                "INSERT INTO notes (meeting_id, ts, text, source, at_s, kind, private) VALUES (?1,?2,?3,?4,?5,?6,?7)",
                params![n.meeting_id, ts, n.text, n.source, n.at_s, n.kind, n.private],
            )?;
            Ok(t.last_insert_rowid())
        })?;
        Ok(Note {
            id,
            meeting_id: n.meeting_id.into(),
            ts,
            text: n.text.into(),
            source: n.source.into(),
            at_s: n.at_s,
            kind: n.kind.into(),
            private: n.private,
        })
    }

    /// Adds a line to the notepad of a planned meeting right before the line `next` (#1173): an
    /// outline prepared in advance is not typed from top to bottom, and the notepad's order is its
    /// lines' times. The new line takes the time of the line above it; when that leaves no room
    /// (times are stored to the second), it and the lines above move back a second, never forward:
    /// none may end up after the meeting starts. `None`, and nothing written, when the meeting is no
    /// longer planned or `next` is not one of its lines.
    pub(crate) fn insert_note_before(&self, meeting_id: &str, text: &str, next: i64) -> Result<Option<Note>> {
        let id = self.try_tx(|t| {
            let status: Option<String> =
                t.query_row("SELECT status FROM live_meetings WHERE id=?1", [meeting_id], |r| r.get(0)).optional()?;
            let Some(status) = status else { anyhow::bail!("réunion introuvable") };
            if status != "planned" {
                return Ok(None);
            }
            let lines: Vec<(i64, String)> = {
                let mut st = t.prepare("SELECT id, COALESCE(ts, '') FROM live_notes WHERE meeting_id=?1 ORDER BY unixepoch(ts), id")?;
                st.query_map([meeting_id], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?
            };
            let Some(at) = lines.iter().position(|l| l.0 == next) else { return Ok(None) };
            let Some(next_at) = khairan_protocol::parse_rfc3339(&lines[at].1) else { return Ok(None) };
            let instant = |s: &str| khairan_protocol::parse_rfc3339(s).map(|z| z.timestamp());
            let second = jiff::SignedDuration::from_secs(1);
            let above = at.checked_sub(1).and_then(|i| lines.get(i));
            let shared = above.filter(|l| instant(&l.1).is_some_and(|a| a < next_at.timestamp()));
            let ts = match shared {
                Some(l) => l.1.clone(),
                None => khairan_protocol::iso8601(&next_at.checked_sub(second)?),
            };
            t.execute(
                "INSERT INTO notes (meeting_id, ts, text, source, at_s, kind, private) VALUES (?1,?2,?3,'user',NULL,?4,0)",
                params![meeting_id, ts, text, NOTE_TEXT],
            )?;
            let id = t.last_insert_rowid();
            // The lines above, from the nearest one, until one is already in order.
            let mut below = (ts, id);
            for (line, line_ts) in lines[..at].iter().rev() {
                let Some(low) = khairan_protocol::parse_rfc3339(&below.0) else { break };
                if instant(line_ts).is_none_or(|a| (a, *line) < (low.timestamp(), below.1)) {
                    break;
                }
                let moved = if *line < below.1 { below.0.clone() } else { khairan_protocol::iso8601(&low.checked_sub(second)?) };
                t.execute("UPDATE notes SET ts=?2 WHERE id=?1", params![line, moved])?;
                below = (moved, *line);
            }
            Ok(Some(id))
        })?;
        match id {
            Some(id) => Ok(self.notes(meeting_id)?.into_iter().find(|n| n.id == id)),
            None => Ok(None),
        }
    }

    pub fn update_note(&self, id: i64, text: &str) -> Result<()> {
        self.with(|c| {
            c.execute("UPDATE notes SET text=?2 WHERE id=?1 AND EXISTS (SELECT 1 FROM live_notes WHERE id=?1)", params![id, text])
        })?;
        Ok(())
    }

    /// The meeting of a note, `None` for an unknown note.
    pub(crate) fn note_meeting(&self, id: i64) -> Result<Option<String>> {
        self.with(|c| c.query_row("SELECT meeting_id FROM live_notes WHERE id=?1", [id], |r| r.get(0)).optional())
    }

    pub fn delete_note(&self, id: i64) -> Result<()> {
        self.with(|c| c.execute("DELETE FROM notes WHERE id=?1 AND EXISTS (SELECT 1 FROM live_notes WHERE id=?1)", [id]))?;
        Ok(())
    }

    /// Every note of a meeting, those of asides included (the user's own view), in the order they
    /// were started: by the instants of their times, each of which keeps the offset of when it was written.
    pub fn notes(&self, meeting_id: &str) -> Result<Vec<Note>> {
        self.with(|c| {
            let mut st = c.prepare(
                "SELECT id, meeting_id, ts, text, source, at_s, kind, private FROM live_notes WHERE meeting_id=?1 \
                 ORDER BY unixepoch(ts), id",
            )?;
            let rows = st.query_map([meeting_id], |r| {
                Ok(Note {
                    id: r.get(0)?,
                    meeting_id: r.get(1)?,
                    ts: r.get::<_, Option<String>>(2)?.unwrap_or_default(),
                    text: r.get::<_, Option<String>>(3)?.unwrap_or_default(),
                    source: r.get::<_, Option<String>>(4)?.unwrap_or_else(|| "user".into()),
                    at_s: r.get(5)?,
                    kind: r.get(6)?,
                    private: r.get(7)?,
                })
            })?;
            rows.collect()
        })
    }

    /// The notes that may leave the user's own view (summary, exports, shared files, MCP, live
    /// answers): without those typed during an aside, nor empty lines, and with each reference to
    /// something confidential or gone read as « (élément confidentiel) » in `lang`
    /// (`export::hide_confidential_references`).
    pub fn public_notes(&self, meeting_id: &str, lang: &str) -> Result<Vec<Note>> {
        let mut notes: Vec<Note> =
            self.notes(meeting_id)?.into_iter().filter(|n| !n.private && (n.is_mark() || !n.text.trim().is_empty())).collect();
        crate::export::hide_confidential_references(self, &mut notes, lang)?;
        Ok(notes)
    }

    /// Where `now` falls on the transcript's timeline of a meeting being listened to (the base of
    /// `Segment::t0`): from the last sentence saved (its start, plus the time elapsed since it was
    /// said), else from the start of the meeting. Never negative.
    pub(crate) fn timeline_at(&self, meeting_id: &str, now: jiff::Timestamp) -> Result<Option<f64>> {
        let last: Option<(String, Option<f64>, Option<f64>)> = self.with(|c| {
            c.query_row(
                "SELECT ts, t0, t1 FROM live_segments WHERE meeting_id=?1 AND t0 IS NOT NULL ORDER BY t0 DESC, id DESC LIMIT 1",
                [meeting_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
        })?;
        let secs = |from: &str| khairan_protocol::parse_rfc3339(from).map(|d| now.duration_since(d.timestamp()).as_secs_f64());
        if let Some((ts, Some(t0), t1)) = last
            && let Some(elapsed) = secs(&ts)
        {
            // A sentence is saved once said: `now` is at least at its end.
            return Ok(Some((t0 + elapsed.max(0.0)).max(t1.unwrap_or(t0))));
        }
        let Some(m) = self.get_meeting(meeting_id)? else { return Ok(None) };
        Ok(secs(&m.started_at).map(|s| s.max(0.0)))
    }

    /// The sentences said around `at_s` (from `before` seconds earlier to `after` seconds later),
    /// asides and echoes left out: the passage a note or a marked moment relates to.
    pub fn passage_at(&self, meeting_id: &str, at_s: f64, before: f64, after: f64) -> Result<Vec<Segment>> {
        Ok(self
            .segments(meeting_id, false, false)?
            .into_iter()
            .filter(|s| {
                let (a, b) = (s.t0.unwrap_or(f64::MIN), s.t1.or(s.t0).unwrap_or(f64::MIN));
                b >= at_s - before && a <= at_s + after
            })
            .collect())
    }
}
