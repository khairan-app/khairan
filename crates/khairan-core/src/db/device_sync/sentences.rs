//! The sentences of a meeting: its transcript, what the user changed in it, and the names given to its
//! speakers (`crate::device_sync::transcript` says how two devices' sentences meet).

use super::apply::{LostTranscript, Values};
use super::objects::{self, Counters, Known};
use super::snapshot::{Snapshot, instant, line};
use crate::db::shares::local_text;
use crate::device_sync::state::{FIXES, Side, TRANSCRIPT};
use crate::device_sync::transcript::{Fix, Print, Sentence, from_value, to_value, union};
use crate::device_sync::value::Digest;
use crate::inbound::device_sync::MAX_WORD_CHARS;
use crate::share::{MAX_NAME, MAX_SEGMENT_TEXT};
use anyhow::Result;
use rusqlite::{Connection, params};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Where the names of the speakers are, by their label.
pub(super) const SPEAKERS: &str = "speakers/";

/// A sentence, and what else its row says.
#[derive(Debug, Clone)]
pub(super) struct Row {
    pub id: i64,
    /// With the text it was transcribed with.
    pub sentence: Sentence,
    /// The text the user gave it instead.
    pub corrected: Option<String>,
    /// An aside or an echo: nothing of it is told.
    pub hidden: bool,
}

/// A place in the recording, in whole milliseconds.
pub(super) fn milliseconds(seconds: Option<f64>) -> Option<i64> {
    /// Over thirty years.
    const LAST: f64 = 1e12;
    let ms = (seconds.filter(|s| s.is_finite() && *s >= 0.0)? * 1_000.0).round().min(LAST);
    #[expect(clippy::cast_possible_truncation, reason = "whole, and between 0 and 10^12")]
    Some(ms as i64)
}

/// [`milliseconds`], as the tables write them.
pub(super) fn seconds(ms: Option<i64>) -> Option<f64> {
    ms.map(|ms| ms as f64 / 1_000.0)
}

/// The first `max` characters of `text`.
pub(super) fn cut(text: String, max: usize) -> String {
    if text.len() <= max { text } else { text.chars().take(max).collect() }
}

/// The sentences of the meeting `id`, as devices exchange them, by number.
pub(super) fn rows(t: &Connection, id: &str) -> rusqlite::Result<Vec<Row>> {
    let started: String = t.prepare_cached("SELECT started_at FROM meetings WHERE id=?1")?.query_row([id], |r| r.get(0))?;
    let started = instant(&started);
    let word = |text: String, max: usize| line(Some(text), max).as_str().unwrap_or("?").to_string();
    t.prepare_cached(
        "SELECT id, seq, ts, t0, t1, channel, speaker, coalesce(original_text, text), \
         CASE WHEN original_text IS NOT NULL THEN text END, private <> 0 OR is_echo <> 0 \
         FROM segments WHERE meeting_id=?1 ORDER BY seq, id",
    )?
    .query_map([id], |r| {
        let said = instant(&r.get::<_, String>(2)?);
        Ok(Row {
            id: r.get(0)?,
            sentence: Sentence {
                seq: r.get(1)?,
                ts: said.as_str().or(started.as_str()).unwrap_or_default().to_string(),
                start: milliseconds(r.get(3)?),
                end: milliseconds(r.get(4)?),
                channel: word(r.get(5)?, MAX_WORD_CHARS),
                speaker: word(r.get(6)?, MAX_NAME),
                text: cut(r.get(7)?, MAX_SEGMENT_TEXT),
            },
            corrected: r.get::<_, Option<String>>(8)?.map(|text| cut(text, MAX_SEGMENT_TEXT)),
            hidden: r.get(9)?,
        })
    })?
    .collect()
}

/// The retention is about to delete the sentences of the meetings that `filter` (an SQL condition on
/// `meetings`, with its `params`) selects: it is this computer's, and deletes nothing elsewhere. In the
/// transaction that deletes them.
pub(crate) fn about_to_purge(t: &Connection, filter: &str, params: impl rusqlite::Params) -> Result<()> {
    let Some(mut counters) = Counters::load(t)? else { return Ok(()) };
    let concerned = "kind = 'meeting' AND here = 1 AND state <> '{}' \
                     AND local_id IN (SELECT s.meeting_id FROM segments s JOIN meetings ON meetings.id = s.meeting_id WHERE ";
    let concerned = objects::select(t, &format!("{concerned}{filter})"), params)?;
    if !concerned.is_empty() {
        // Nor do the files this computer has in the online space keep them.
        counters.took_back();
    }
    for mut known in concerned {
        known.state.leave_transcript(known.kind);
        known.save(t, &mut counters, false)?;
    }
    counters.save(t)
}

/// What the user changed in the sentences, by number, with the sentence it was made on.
type Changes = BTreeMap<i64, (Fix, Print)>;

/// What the user changed in the sentences `rows`, and what became of those that were exchanged and are no
/// longer to be seen. Nothing is said of the others: that there is a private one is private.
fn changes(rows: &[Row], known: &Known) -> Changes {
    let mut all = Changes::new();
    let (mut shown, mut hidden) = (HashSet::new(), HashSet::new());
    for r in rows {
        if r.hidden {
            hidden.insert(r.sentence.print());
            continue;
        }
        shown.insert(r.sentence.seq);
        if let Some(text) = &r.corrected {
            all.insert(r.sentence.seq, (Fix::Text(text.clone()), r.sentence.print()));
        }
    }
    for (seq, of) in known.state.m.iter().filter(|(seq, _)| !shown.contains(seq)) {
        // As another device says it, when one does.
        let says = known.state.f.get(&format!("{FIXES}{seq}")).map(|f| &f.h);
        let is = |fix: &Fix| says == Some(&Digest::of(&fix.to_value(of)));
        let is_cut = !is(&Fix::Gone) && (is(&Fix::Cut) || !hidden.contains(&of));
        all.insert(seq, (if is_cut { Fix::Cut } else { Fix::Gone }, of));
    }
    all
}

/// Adds to `s` the sentences of the meeting `id`, and the names of its speakers. The numbers of its
/// sentences, by the ids of their rows.
pub(super) fn read(t: &Connection, id: &str, known: &Known, s: &mut Snapshot) -> rusqlite::Result<HashMap<i64, i64>> {
    let rows = rows(t, id)?;
    for (seq, (fix, of)) in changes(&rows, known) {
        s.set(format!("{FIXES}{seq}"), fix.to_value(of));
    }
    let shown: Vec<Row> = rows.into_iter().filter(|r| !r.hidden).collect();
    // What is written under a lock is not exchanged.
    if !s.locked {
        let mut told = known.state.m.clone();
        for r in &shown {
            told.insert(r.sentence.seq, r.sentence.print());
        }
        s.told = Some(told);
    }
    let ids = shown.iter().map(|r| (r.id, r.sentence.seq)).collect();
    s.set(TRANSCRIPT, to_value(&shown.into_iter().map(|r| r.sentence).collect::<Vec<_>>()));

    let names = t
        .prepare_cached("SELECT label, display_name FROM speakers WHERE meeting_id=?1")?
        .query_map([id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for (label, name) in names {
        if line(Some(label.clone()), MAX_NAME) == label.as_str() {
            s.set(format!("{SPEAKERS}{label}"), line(name, MAX_NAME));
        }
    }
    Ok(ids)
}

/// The ids of the sentences of the meeting `id` that are to be seen, by their number.
pub(super) fn seen(t: &Connection, id: &str) -> rusqlite::Result<HashMap<i64, i64>> {
    t.prepare_cached("SELECT seq, id FROM segments WHERE meeting_id=?1 AND private=0 AND is_echo=0")?
        .query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect()
}

/// Gives the speakers of the meeting `id` the names of `values`.
pub(super) fn write_speakers(t: &Connection, id: &str, values: &Values) -> rusqlite::Result<()> {
    for (label, name) in values.members(SPEAKERS) {
        match name.as_str() {
            Some(name) => t
                .prepare_cached(
                    "INSERT INTO speakers (meeting_id, label, display_name) VALUES (?1, ?2, ?3) \
                     ON CONFLICT(meeting_id, label) DO UPDATE SET display_name=excluded.display_name",
                )?
                .execute([id, label, name])?,
            None => t.prepare_cached("DELETE FROM speakers WHERE meeting_id=?1 AND label=?2")?.execute([id, label])?,
        };
    }
    Ok(())
}

/// Where a sentence received goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    /// The row that holds it, whatever its number was: a hidden one stays so.
    Own(usize),
    /// The row that had its number, for another sentence: what named that one by its number names this one.
    Numbered(usize),
    New,
}

impl Place {
    fn row(self) -> Option<usize> {
        match self {
            Place::Own(i) | Place::Numbered(i) => Some(i),
            Place::New => None,
        }
    }
}

/// Where each sentence of `all` goes among `rows`; `withdrawn`: those that go.
fn places(all: &[Sentence], rows: &[Row], withdrawn: impl Fn(&Sentence) -> bool) -> Vec<Place> {
    let mut places = vec![Place::New; all.len()];
    let mut free = vec![true; rows.len()];
    // The sentences that are to be seen first.
    let (shown, hidden): (Vec<usize>, Vec<usize>) = (0..rows.len()).partition(|&i| !rows[i].hidden);

    let mut numbered: HashMap<i64, Vec<usize>> = HashMap::new();
    for &i in shown.iter().chain(&hidden) {
        numbered.entry(rows[i].sentence.seq).or_default().push(i);
    }
    for (s, place) in all.iter().zip(&mut places) {
        let mut same = numbered.get(&s.seq).into_iter().flatten().filter(|&&i| free[i]);
        if let Some(&i) = same.find(|&&i| rows[i].sentence.is_at_the_same_moment(s)) {
            (free[i], *place) = (false, Place::Own(i));
        }
    }
    // Under another number.
    let mut alike: HashMap<_, Vec<usize>> = HashMap::new();
    for &i in hidden.iter().rev().chain(shown.iter().rev()).filter(|&&i| free[i]) {
        alike.entry(rows[i].sentence.identity()).or_default().push(i);
    }
    // One said when an aside was is that aside, however it was understood.
    let asides: HashMap<_, usize> = hidden
        .iter()
        .map(|&i| (i, &rows[i].sentence))
        .filter(|(_, s)| s.start.is_some())
        .map(|(i, s)| ((&s.ts, s.start, &s.channel), i))
        .collect();
    for (s, place) in all.iter().zip(&mut places).filter(|(_, place)| **place == Place::New) {
        if let Some(i) = alike.get_mut(&s.identity()).and_then(Vec::pop) {
            (free[i], *place) = (false, Place::Own(i));
        } else if let Some(&i) = asides.get(&(&s.ts, s.start, &s.channel)) {
            *place = Place::Own(i);
        }
    }
    for (s, place) in all.iter().zip(&mut places).filter(|(_, place)| **place == Place::New) {
        let mut same = numbered.get(&s.seq).into_iter().flatten().filter(|&&i| free[i] && !rows[i].hidden);
        if let Some(&i) = same.find(|&&i| !withdrawn(&rows[i].sentence) && !s.is_of_another_time(&rows[i].sentence)) {
            (free[i], *place) = (false, Place::Numbered(i));
        }
    }
    places
}

/// A sentence that is to be seen, once the transcript is written.
struct Shown {
    id: i64,
    of: Print,
    /// Its text as it was transcribed, and the one the user gave it.
    said: String,
    corrected: Option<String>,
}

impl Shown {
    /// Its text is `text` from now on, the one it was transcribed with when there is none.
    fn correct(&self, t: &Connection, text: Option<&str>) -> rusqlite::Result<()> {
        let text = text.filter(|text| *text != self.said);
        if text != self.corrected.as_deref() {
            t.prepare_cached("UPDATE segments SET text=?2, original_text=?3 WHERE id=?1")?.execute(params![
                self.id,
                text.unwrap_or(&self.said),
                text.map(|_| &self.said)
            ])?;
        }
        Ok(())
    }
}

/// Writes the transcript of the meeting `id` and what was changed in it, as `values` say. `others`: the
/// transcripts that did not stay; what they alone have is added.
///
/// The rows of the sentences that stay keep their ids: chapters, passages and actions point to them. A
/// sentence hidden here stays hidden, whatever the others say; one corrected stays, whoever deleted it
/// without knowing. What the tables then hold instead of what was received is given to the others.
///
/// Whether a sentence is not what it was.
pub(super) fn write(t: &Connection, known: &mut Known, id: &str, values: &mut Values, others: &[LostTranscript]) -> Result<bool> {
    if known.state.f.get(TRANSCRIPT).is_some_and(|f| f.x) {
        // Deleted by the retention of this computer, for good: what quotes it is not kept either.
        for path in values.paths(|path| known.kind.quotes_the_transcript(path)) {
            values.take(&path);
            if let Some(f) = known.state.f.get_mut(&path) {
                (f.x, f.l, f.v) = (true, None, None);
            }
        }
        return Ok(false);
    }
    if !values.has(TRANSCRIPT) && others.is_empty() && values.members(FIXES).next().is_none() {
        return Ok(false);
    }

    let before = t.total_changes();
    let rows = rows(t, id)?;
    let mut changes = changes(&rows, known);
    for (key, value) in values.members(FIXES) {
        let Ok(seq) = key.parse() else { continue };
        match Fix::from_value(value) {
            Some(change) => {
                changes.insert(seq, change);
            }
            // A correction was taken back. What was hidden or deleted here was not.
            None if changes.get(&seq).is_some_and(|(fix, _)| !fix.withdraws()) => {
                changes.remove(&seq);
            }
            None => {}
        }
    }
    let change_of = |s: &Sentence| changes.get(&s.seq).filter(|(_, of)| *of == s.print()).map(|(fix, _)| fix);
    let withdrawn = |s: &Sentence| change_of(s).is_some_and(Fix::withdraws);
    let left = |all: &[Sentence]| -> Vec<Sentence> { all.iter().filter(|s| !withdrawn(s)).cloned().collect() };

    let received = values.get(TRANSCRIPT).map(from_value);
    let shown = |wanted: &dyn Fn(&Sentence) -> bool| -> Vec<Sentence> {
        rows.iter().filter(|r| !r.hidden && wanted(&r.sentence)).map(|r| r.sentence.clone()).collect()
    };
    let mut all = received.as_ref().map_or_else(|| shown(&|s| !withdrawn(s)), |received| left(received));
    for other in others {
        all = union(all, left(&other.sentences));
    }
    if received.is_some() {
        all = union(all, shown(&|s| matches!(change_of(s), Some(Fix::Text(_)))));
    }
    all.retain(|s| !withdrawn(s));

    let theirs = others.iter().filter(|other| other.side == Side::Theirs).map(|other| &other.sentences).chain(&received);
    let theirs: HashSet<Print> = theirs.flatten().map(Sentence::print).collect();
    let places = places(&all, &rows, withdrawn);

    // What goes, first: its number may be another's now.
    let used: HashSet<usize> = places.iter().filter_map(|place| place.row()).collect();
    for (_, r) in rows.iter().enumerate().filter(|(i, r)| !r.hidden && !used.contains(i)) {
        let (seq, of) = (r.sentence.seq, r.sentence.print());
        let change = change_of(&r.sentence);
        if change == Some(&Fix::Gone) {
            t.prepare_cached("UPDATE segments SET private=1 WHERE id=?1")?.execute([r.id])?;
        } else {
            t.prepare_cached("DELETE FROM segments WHERE id=?1")?.execute([r.id])?;
        }
        if change.is_some() {
            known.state.m.insert(seq, of);
        } else {
            known.state.m.forget(seq, of);
        }
    }
    let mut hidden: HashSet<Print> = rows.iter().filter(|r| r.hidden).map(|r| r.sentence.print()).collect();
    let mut shown: HashMap<i64, Shown> = HashMap::with_capacity(all.len());
    for (s, place) in all.into_iter().zip(places) {
        let of = s.print();
        if theirs.contains(&of) {
            known.state.m.insert(s.seq, of);
        }
        let (row, corrected) = match place {
            Place::Own(i) if rows[i].hidden => {
                // The others understood it otherwise, and are to hear of theirs. Its words stay here.
                let r = &rows[i];
                rewrite(t, r, &s, Some(r.corrected.as_ref().unwrap_or(&r.sentence.text)))?;
                hidden.insert(of);
                continue;
            }
            Place::Own(i) => {
                let r = &rows[i];
                if r.sentence.seq != s.seq {
                    renumbered(known, values, r, s.seq);
                }
                (r.id, rewrite(t, r, &s, r.corrected.as_deref())?)
            }
            Place::Numbered(i) => {
                known.state.m.forget(s.seq, rows[i].sentence.print());
                (rows[i].id, rewrite(t, &rows[i], &s, None)?)
            }
            Place::New => (add(t, id, &s)?, None),
        };
        shown.insert(s.seq, Shown { id: row, of, said: s.text, corrected });
    }

    write_changes(t, known, values, &shown, &hidden)?;
    // What is there now is given again when it is not what was received.
    values.keep_ours(known, TRANSCRIPT);
    Ok(t.total_changes() != before)
}

/// Adds the sentence `s` to the meeting `id`: its row.
fn add(t: &Connection, id: &str, s: &Sentence) -> rusqlite::Result<i64> {
    t.prepare_cached(
        "INSERT INTO segments (meeting_id, seq, ts, t0, t1, channel, speaker, text) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
    )?
    .execute(params![id, s.seq, local_text(&s.ts), seconds(s.start), seconds(s.end), s.channel, s.speaker, s.text])?;
    Ok(t.last_insert_rowid())
}

/// The sentence of the row `r` has the number `seq` now. Its correction is told there; under its former
/// number it stays what it was: the sentence may have that one again.
fn renumbered(known: &mut Known, values: &mut Values, r: &Row, seq: i64) {
    let (was, of) = (r.sentence.seq, r.sentence.print());
    if known.state.m.has(was, of) {
        known.state.m.forget(was, of);
        known.state.m.insert(seq, of);
    }
    let path = format!("{FIXES}{was}");
    if let Some(text) = r.corrected.as_ref().filter(|_| !values.has(&path)) {
        values.insert(path, Fix::Text(text.clone()).to_value(of));
    }
}

/// Writes the sentence `s` to the row `r`, `corrected` being the text the user gave it, if it is still that
/// one. The correction it has then: what the user typed over a sentence stays when it is understood
/// otherwise.
fn rewrite(t: &Connection, r: &Row, s: &Sentence, corrected: Option<&str>) -> rusqlite::Result<Option<String>> {
    let was = &r.sentence;
    let moved = (was.seq, was.start, was.end) != (s.seq, s.start, s.end);
    if moved || (&was.ts, &was.channel, &was.speaker) != (&s.ts, &s.channel, &s.speaker) {
        t.prepare_cached(
            "UPDATE segments SET seq=?2, ts=coalesce(?3, ts), channel=coalesce(?4, channel), speaker=coalesce(?5, speaker), \
             t0=CASE WHEN ?6 THEN ?7 ELSE t0 END, t1=CASE WHEN ?8 THEN ?9 ELSE t1 END WHERE id=?1",
        )?
        .execute(params![
            r.id,
            s.seq,
            (was.ts != s.ts).then(|| local_text(&s.ts)),
            (was.channel != s.channel).then_some(&s.channel),
            (was.speaker != s.speaker).then_some(&s.speaker),
            was.start != s.start,
            seconds(s.start),
            was.end != s.end,
            seconds(s.end),
        ])?;
    }
    let corrected = corrected.filter(|text| *text != s.text);
    if was.text != s.text || corrected != r.corrected.as_deref() {
        t.prepare_cached("UPDATE segments SET text=?2, original_text=?3 WHERE id=?1")?.execute(params![
            r.id,
            corrected.unwrap_or(&s.text),
            corrected.map(|_| &s.text)
        ])?;
    }
    Ok(corrected.map(String::from))
}

/// Writes what `values` say was changed in the sentences `shown`, by number.
fn write_changes(
    t: &Connection,
    known: &mut Known,
    values: &mut Values,
    shown: &HashMap<i64, Shown>,
    hidden: &HashSet<Print>,
) -> rusqlite::Result<()> {
    for path in values.paths(|path| path.starts_with(FIXES)) {
        let Some(seq) = path.strip_prefix(FIXES).and_then(|seq| seq.parse().ok()) else { continue };
        let change = values.get(&path).and_then(Fix::from_value);
        match (change, shown.get(&seq)) {
            (None, Some(s)) => s.correct(t, None)?,
            (Some((Fix::Text(text), of)), Some(s)) if of == s.of => s.correct(t, Some(&text))?,
            // Made on another sentence. What is said of the one that is there goes on being said.
            (Some(_), Some(s)) if s.corrected.is_some() => values.keep_ours(known, &path),
            (Some(_), Some(_)) => {}
            (Some((fix, of)), None) if fix.withdraws() => known.state.m.insert(seq, of),
            // Hidden here: it is said again.
            (Some((_, of)), None) if hidden.contains(&of) => {
                known.state.m.insert(seq, of);
                values.keep_ours(known, &path);
            }
            (Some(_), None) => {}
            (None, None) => values.keep_ours(known, &path),
        }
    }
    Ok(())
}
