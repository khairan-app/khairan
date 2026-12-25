//! The sentences of a meeting: its transcript, what the user changed in it, and the names given to its
//! speakers (`crate::device_sync::transcript` says how two devices' sentences meet).

use super::apply::{LostTranscript, Values};
use super::objects::{self, Counters, Known};
use super::snapshot::{Snapshot, instant, line};
use crate::db::shares::local_text;
use crate::device_sync::state::{FIXES, TRANSCRIPT};
use crate::device_sync::transcript::{Fix, Print, Quoted, Sentence, from_value, to_value, union};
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
    /// What names its sentence.
    pub of: Print,
    /// With the text it was transcribed with.
    pub sentence: Sentence,
    /// The text the user gave it instead.
    pub corrected: Option<String>,
    /// An aside or an echo: nothing of it is told.
    pub hidden: bool,
}

impl Row {
    pub(super) fn quoted(&self) -> Quoted {
        Quoted { seq: self.sentence.seq, of: self.of }
    }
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
        let sentence = Sentence {
            seq: r.get(1)?,
            ts: said.as_str().or(started.as_str()).unwrap_or_default().to_string(),
            start: milliseconds(r.get(3)?),
            end: milliseconds(r.get(4)?),
            channel: word(r.get(5)?, MAX_WORD_CHARS),
            speaker: word(r.get(6)?, MAX_NAME),
            text: cut(r.get(7)?, MAX_SEGMENT_TEXT),
        };
        Ok(Row {
            id: r.get(0)?,
            of: sentence.print(),
            sentence,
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
    let concerned = "kind = 'meeting' AND here = 1 AND (state <> '{}' OR own IS NOT NULL) \
                     AND local_id IN (SELECT s.meeting_id FROM segments s JOIN meetings ON meetings.id = s.meeting_id WHERE ";
    let concerned = objects::select(t, &format!("{concerned}{filter})"), params)?;
    if concerned.iter().any(|known| !known.state.is_blank()) {
        // Nor do the files this computer has in the online space keep them.
        counters.took_back();
    }
    for mut known in concerned {
        known.leave_transcript();
        known.save(t, &mut counters, false)?;
    }
    counters.save(t)
}

/// What the user changed in the sentences, by what names them.
type Changes = BTreeMap<Print, Fix>;

/// What the user changed in the sentences `rows`, and what became of those that were exchanged and are no
/// longer to be seen. Nothing is said of the others: that there is a private one is private.
fn changes(rows: &[Row], known: &Known) -> Changes {
    let mut all = Changes::new();
    let (mut shown, mut hidden, mut numbers) = (HashSet::new(), HashSet::new(), HashSet::new());
    for r in rows {
        if r.hidden {
            hidden.insert(r.of);
            continue;
        }
        numbers.extend(r.sentence.number());
        // Of two said at the same moment, the first.
        if shown.insert(r.of)
            && let Some(text) = &r.corrected
        {
            all.insert(r.of, Fix::Text(text.clone()));
        }
    }
    // As a device says it, when one does, whether the sentence was ever here or not.
    let said = [Fix::Gone, Fix::Cut].map(|fix| (Digest::of(&fix.to_value()), fix));
    for (of, f) in known.state.members(FIXES).filter(|(_, f)| !f.x) {
        let fix = said.iter().find(|(h, _)| *h == f.h).map(|(_, fix)| fix.clone());
        if let Some((of, fix)) = Print::parse(of).filter(|of| !shown.contains(of)).zip(fix) {
            all.insert(of, fix);
        }
    }
    for (of, number) in known.state.m.iter().filter(|(of, _)| !shown.contains(of)) {
        if hidden.contains(&of) {
            all.entry(of).or_insert(Fix::Gone);
        } else if number.is_none_or(|number| !numbers.contains(&number)) {
            // Where another one has the number that named it, a file imported again only says it otherwise.
            all.entry(of).or_insert(Fix::Cut);
        }
    }
    all
}

/// Adds to `s` the sentences of the meeting `id`, and the names of its speakers. What names its sentences, by the ids of
/// their rows.
pub(super) fn read(t: &Connection, id: &str, known: &Known, s: &mut Snapshot) -> rusqlite::Result<HashMap<i64, Quoted>> {
    let rows = rows(t, id)?;
    for (of, fix) in changes(&rows, known) {
        s.set(format!("{FIXES}{of}"), fix.to_value());
    }
    let shown: Vec<Row> = rows.into_iter().filter(|r| !r.hidden).collect();
    // What is written under a lock is not exchanged.
    if !s.locked {
        let mut told = known.state.m.clone();
        for r in &shown {
            told.insert(r.of, r.sentence.number());
        }
        s.told = Some(told);
    }
    let quoted = shown.iter().map(|r| (r.id, r.quoted())).collect();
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
    Ok(quoted)
}

/// The ids of the sentences of the meeting `id` that are to be seen, by what names them.
pub(super) fn seen(t: &Connection, id: &str) -> rusqlite::Result<HashMap<Quoted, i64>> {
    Ok(rows(t, id)?.into_iter().filter(|r| !r.hidden).map(|r| (r.quoted(), r.id)).collect())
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

/// The row each sentence of `all` goes to among `rows`, if any; `withdrawn`: those that go. It is the row that holds it,
/// whatever its number was; or else, for one that is named after its number, the row of what was said otherwise there:
/// what quotes that row goes on quoting it.
fn places(all: &[Sentence], rows: &[Row], withdrawn: impl Fn(&Sentence) -> bool) -> Vec<Option<usize>> {
    let mut places = vec![None; all.len()];
    let mut free = vec![true; rows.len()];
    // The sentences that are to be seen first.
    let (shown, hidden): (Vec<usize>, Vec<usize>) = (0..rows.len()).partition(|&i| !rows[i].hidden);

    let mut numbered: HashMap<i64, Vec<usize>> = HashMap::new();
    for &i in shown.iter().chain(&hidden) {
        numbered.entry(rows[i].sentence.seq).or_default().push(i);
    }
    for (s, place) in all.iter().zip(&mut places) {
        let mut same = numbered.get(&s.seq).into_iter().flatten().filter(|&&i| free[i]);
        if let Some(&i) = same.find(|&&i| rows[i].sentence.identity() == s.identity()) {
            (free[i], *place) = (false, Some(i));
        }
    }
    // Under another number.
    let mut alike: HashMap<_, Vec<usize>> = HashMap::new();
    for &i in hidden.iter().rev().chain(shown.iter().rev()).filter(|&&i| free[i]) {
        alike.entry(rows[i].sentence.identity()).or_default().push(i);
    }
    for (s, place) in all.iter().zip(&mut places).filter(|(_, place)| place.is_none()) {
        if let Some(i) = alike.get_mut(&s.identity()).and_then(Vec::pop) {
            (free[i], *place) = (false, Some(i));
        }
    }
    for (s, place) in all.iter().zip(&mut places).filter(|(s, place)| place.is_none() && s.number().is_some()) {
        let mut same = numbered.get(&s.seq).into_iter().flatten().filter(|&&i| free[i] && !rows[i].hidden);
        if let Some(&i) = same.find(|&&i| rows[i].sentence.number().is_some() && !withdrawn(&rows[i].sentence)) {
            (free[i], *place) = (false, Some(i));
        }
    }
    places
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
    for (of, value) in values.members(FIXES) {
        let Some(of) = Print::parse(of) else { continue };
        match Fix::from_value(value) {
            Some(fix) => {
                changes.insert(of, fix);
            }
            // A correction was taken back. What was hidden or deleted here was not.
            None if changes.get(&of).is_some_and(|fix| !fix.withdraws()) => {
                changes.remove(&of);
            }
            None => {}
        }
    }
    let withdrawn = |s: &Sentence| changes.get(&s.print()).is_some_and(Fix::withdraws);
    let left = |all: &[Sentence]| -> Vec<Sentence> { all.iter().filter(|s| !withdrawn(s)).cloned().collect() };

    let received = values.get(TRANSCRIPT).map(from_value);
    let shown = |wanted: &dyn Fn(Option<&Fix>) -> bool| -> Vec<Sentence> {
        rows.iter().filter(|r| !r.hidden && wanted(changes.get(&r.of))).map(|r| r.sentence.clone()).collect()
    };
    let mut all = received.as_ref().map_or_else(|| shown(&|fix| !fix.is_some_and(Fix::withdraws)), |received| left(received));
    for other in others {
        all = union(all, left(&other.sentences));
    }
    if received.is_some() {
        all = union(all, shown(&|fix| matches!(fix, Some(Fix::Text(_)))));
    }

    let places = places(&all, &rows, withdrawn);

    // What goes, first: its number may be another's now.
    let used: HashSet<usize> = places.iter().copied().flatten().collect();
    for (_, r) in rows.iter().enumerate().filter(|(i, r)| !r.hidden && !used.contains(i)) {
        if changes.get(&r.of) == Some(&Fix::Gone) {
            t.prepare_cached("UPDATE segments SET private=1 WHERE id=?1")?.execute([r.id])?;
        } else {
            t.prepare_cached("DELETE FROM segments WHERE id=?1")?.execute([r.id])?;
        }
    }
    let mut shown = HashSet::with_capacity(all.len());
    for (s, row) in all.iter().zip(places).map(|(s, place)| (s, place.map(|i| &rows[i]))) {
        let of = s.print();
        if let Some(r) = row.filter(|r| r.hidden) {
            // The others see it, perhaps understood otherwise: they are to hear of it. Its words stay here.
            rewrite(t, r, s, Some(r.corrected.as_ref().unwrap_or(&r.sentence.text)))?;
            known.state.m.insert(of, s.number());
            continue;
        }
        let same = row.filter(|r| r.sentence.identity() == s.identity());
        let corrected = if shown.insert(of) {
            // Named after its number, it had another name.
            match changes.get(&of).or_else(|| changes.get(&same?.of)) {
                Some(Fix::Text(text)) => Some(text.as_str()),
                _ => None,
            }
        } else {
            same.and_then(|r| r.corrected.as_deref())
        };
        match row {
            Some(r) => rewrite(t, r, s, corrected)?,
            None => add(t, id, s, corrected)?,
        }
    }

    // What is there now is given again when it is not what was received; a correction waits for its sentence.
    values.keep_ours(known, TRANSCRIPT);
    let hidden: HashMap<Print, Option<i64>> = rows.iter().filter(|r| r.hidden).map(|r| (r.of, r.sentence.number())).collect();
    for path in values.paths(|path| path.starts_with(FIXES)) {
        let Some(of) = path.strip_prefix(FIXES).and_then(Print::parse) else { continue };
        if let Some(&number) = hidden.get(&of) {
            // The others know it, and are to hear that it is hidden here.
            known.state.m.insert(of, number);
        } else if !shown.contains(&of) && matches!(values.get(&path).and_then(Fix::from_value), Some(Fix::Text(_))) {
            continue;
        }
        values.keep_ours(known, &path);
    }
    Ok(t.total_changes() != before)
}

/// Adds the sentence `s` to the meeting `id`, `corrected` being the text the user gave it.
fn add(t: &Connection, id: &str, s: &Sentence, corrected: Option<&str>) -> rusqlite::Result<()> {
    let corrected = corrected.filter(|text| *text != s.text);
    t.prepare_cached(
        "INSERT INTO segments (meeting_id, seq, ts, t0, t1, channel, speaker, text, original_text) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
    )?
    .execute(params![
        id,
        s.seq,
        local_text(&s.ts),
        seconds(s.start),
        seconds(s.end),
        s.channel,
        s.speaker,
        corrected.unwrap_or(&s.text),
        corrected.map(|_| &s.text)
    ])?;
    Ok(())
}

/// Writes the sentence `s` to the row `r`, `corrected` being the text the user gave it: that stays when the sentence is
/// understood otherwise.
fn rewrite(t: &Connection, r: &Row, s: &Sentence, corrected: Option<&str>) -> rusqlite::Result<()> {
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
    Ok(())
}
