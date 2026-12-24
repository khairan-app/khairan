//! What came out of a meeting: its summary, its actions and decisions, the chapters of its transcript and
//! the passages kept of it.

use super::apply::{Values, Work};
use super::ids::{self, Part};
use super::objects::Known;
use super::sentences::{cut, seen};
use super::snapshot::{Snapshot, flag, instant, line, object, text};
use super::waits;
use crate::db::corrections::{remove_action, restore_action};
use crate::db::extracts::RANGE_SLACK_S;
use crate::db::item_sources::{SourceTable, replace_item_sources};
use crate::db::privacy::notes_rev;
use crate::db::reports::{StoredReport, store_report};
use crate::db::shares::local_text;
use crate::db::{MAX_EXTRACT_SENTENCES, MAX_EXTRACT_TITLE};
use crate::device_sync::state::{ACTIONS, CHAPTERS, CHECK, DECISIONS, EXTRACTS, FROM, Kind, REPLACED, SUMMARY};
use crate::inbound::device_sync::MAX_WORD_CHARS;
use crate::inbound::url::checked_url;
use crate::model::CheckStatus;
use crate::share::{
    LINK_SCHEMES, MAX_CHAPTER_TITLE, MAX_CHAPTERS, MAX_ITEM_TEXT, MAX_NAME, MAX_NOTE, MAX_REF_KEY, MAX_REF_TITLE, MAX_REFS,
    MAX_SUMMARY_BYTES, MAX_URL,
};
use rusqlite::{Connection, OptionalExtension, Row, Transaction, params};
use serde_json::Value;
use std::collections::{BTreeSet, HashMap};

/// Where the actions the user removed are.
pub(super) const REMOVED: &str = "removed/";
/// What follows the path of an action for its box.
const STATUS: &str = "/status";

/// A text of `max` characters at most, none when it is empty.
fn cut_text(s: Option<String>, max: usize) -> Value {
    s.map_or(Value::Null, |s| text(cut(s, max)))
}

/// An https link, none for any other.
fn link(url: Option<String>) -> Value {
    url.and_then(|url| checked_url(&url, MAX_URL, LINK_SCHEMES)).map_or(Value::Null, Value::String)
}

fn moment(at: Option<String>) -> Value {
    at.map_or(Value::Null, |at| instant(&at))
}

/// Numbers of sentences, in order.
fn numbers(seqs: impl IntoIterator<Item = i64>, max: usize) -> Value {
    let seqs: BTreeSet<i64> = seqs.into_iter().collect();
    if seqs.is_empty() { Value::Null } else { seqs.into_iter().take(max).collect() }
}

/// Adds to `s` what came out of the meeting `known`, whose row is `id`. `seqs`: the numbers of its
/// sentences, by their ids; what comes from others is not told.
pub(super) fn read(t: &Connection, id: &str, known: &Known, seqs: &HashMap<i64, i64>, s: &mut Snapshot) -> rusqlite::Result<()> {
    let uid = known.uid.as_str();
    let rev = notes_rev(t)?;
    let written = read_summary(t, id, rev, s)?;
    read_actions(t, id, uid, rev, seqs, &written, s)?;
    read_decisions(t, id, uid, seqs, s)?;

    let chapters = t
        .prepare_cached("SELECT segment_id, title FROM chapters WHERE meeting_id=?1 ORDER BY id")?
        .query_map([id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut chapters: Vec<(i64, Value)> = chapters
        .into_iter()
        .filter_map(|(sentence, title)| Some((*seqs.get(&sentence)?, line(Some(title), MAX_CHAPTER_TITLE))))
        .filter(|(_, title)| !title.is_null())
        .collect();
    chapters.sort_by_key(|(seq, _)| *seq);
    chapters.truncate(MAX_CHAPTERS);
    if !chapters.is_empty() {
        let chapters = chapters.into_iter().map(|(seq, title)| object([("seq", seq.into()), ("title", title)])).collect();
        s.set_at(CHAPTERS, chapters, &written);
    }
    read_extracts(t, id, known, seqs, s)
}

/// The summary, without what a note since withdrawn gave it. When it was written.
fn read_summary(t: &Connection, id: &str, rev: i64, s: &mut Snapshot) -> rusqlite::Result<String> {
    type Report = (String, String, Option<String>, Option<String>, bool, bool, Option<i64>);
    let report: Option<Report> = t
        .prepare_cached(
            "SELECT coalesce(markdown, ''), coalesce(generated_at, ''), provider, model, coalesce(correlated, 0) <> 0, edited <> 0, \
             correlation_notes_rev FROM reports WHERE meeting_id=?1",
        )?
        .query_row([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)))
        .optional()?;
    let Some((markdown, generated, provider, model, correlated, edited, correlation_rev)) = report else { return Ok(String::new()) };
    let stale = correlation_rev.is_some_and(|r| r != rev);
    let refs = read_refs(t, id)?;
    // As it was written, or as it is told once a note was withdrawn.
    let say = |mut markdown: String, correlated: bool, refs: Vec<Value>| {
        if markdown.len() > MAX_SUMMARY_BYTES {
            markdown.truncate(markdown.floor_char_boundary(MAX_SUMMARY_BYTES));
        }
        if markdown.trim().is_empty() {
            return Value::Null;
        }
        object([
            ("markdown", Value::String(markdown)),
            ("generated", instant(&generated)),
            ("provider", line(provider.clone(), MAX_NAME)),
            ("model", line(model.clone(), MAX_NAME)),
            ("correlated", flag(correlated)),
            ("edited", flag(edited)),
            ("refs", if refs.is_empty() { Value::Null } else { Value::Array(refs) }),
        ])
    };
    let value = if stale {
        let left = crate::report::remove_section(&markdown, crate::correlate::SECTION);
        s.is_left_of(SUMMARY, &say(markdown, correlated, refs));
        say(left, false, Vec::new())
    } else {
        say(markdown, correlated, refs)
    };
    if !value.is_null() {
        s.set_at(SUMMARY, value, &generated);
        s.rank(SUMMARY, u16::from(edited));
    }
    Ok(generated)
}

fn read_refs(t: &Connection, id: &str) -> rusqlite::Result<Vec<Value>> {
    t.prepare_cached("SELECT kind, ref, title, url, verified, note, merged_from FROM report_refs WHERE meeting_id=?1 ORDER BY id")?
        .query_map([id], |r| {
            Ok(object([
                ("kind", cut_text(r.get(0)?, MAX_REF_KEY)),
                ("ref", cut_text(r.get(1)?, MAX_REF_KEY)),
                ("title", cut_text(r.get(2)?, MAX_REF_TITLE)),
                ("url", link(r.get(3)?)),
                ("verified", r.get::<_, Option<bool>>(4)?.map_or(Value::Null, Value::Bool)),
                ("note", cut_text(r.get(5)?, MAX_NOTE)),
                ("merged", line(r.get(6)?, MAX_NAME)),
            ]))
        })?
        .take(MAX_REFS)
        .collect()
}

/// The columns an action has whether the user removed it or not, in the order [`Action::of`] reads them.
const ACTION_COLUMNS: &str = "id, owner, text, due, source, due_restated <> 0, summary_text, summary_owner, owner_edited <> 0, \
                              due_edited_at, merged_from, coalesce(status, '') = 'done'";

struct Action {
    id: i64,
    /// What names it: its owner and its text, as the summary wrote them.
    seed: [String; 2],
    members: [(&'static str, Value); 10],
    done: bool,
    /// The user typed it, or changed it.
    by_hand: bool,
}

impl Action {
    fn of(r: &Row<'_>) -> rusqlite::Result<Action> {
        let (owner, said): (Option<String>, String) = (r.get(1)?, r.get::<_, Option<String>>(2)?.unwrap_or_default());
        let (source, edited): (String, Option<String>) = (r.get(4)?, r.get(9)?);
        let (summary_text, summary_owner): (Option<String>, Option<String>) = (r.get(6)?, r.get(7)?);
        let owner_edited: bool = r.get(8)?;
        Ok(Action {
            id: r.get(0)?,
            seed: [summary_owner.clone().or(owner.clone()).unwrap_or_default(), summary_text.clone().unwrap_or(said.clone())],
            done: r.get(11)?,
            by_hand: source == "user" || summary_text.is_some() || owner_edited || edited.is_some(),
            members: [
                ("text", Value::String(cut(said, MAX_ITEM_TEXT))),
                ("owner", cut_text(owner, MAX_NAME)),
                ("due", cut_text(r.get(3)?, MAX_NAME)),
                ("source", line(Some(source), MAX_WORD_CHARS)),
                ("restated", flag(r.get(5)?)),
                ("summary_text", cut_text(summary_text, MAX_ITEM_TEXT)),
                ("summary_owner", cut_text(summary_owner, MAX_NAME)),
                ("owner_edited", flag(owner_edited)),
                ("due_edited", moment(edited)),
                ("merged", line(r.get(10)?, MAX_NAME)),
            ],
        })
    }

    /// Adds to `s` what it has at `<group><name>`, given with the summary `written` then, or by hand; and,
    /// under its own name whichever the group, whether it is done and the sentences it comes from.
    fn tell(self, s: &mut Snapshot, path: String, own: &str, from: Value, written: &str) {
        set_by_hand(s, path, object(self.members), written, self.by_hand);
        s.set_at(format!("{own}{STATUS}"), if self.done { "done".into() } else { Value::Null }, written);
        s.set_at(format!("{own}{FROM}"), from, written);
    }
}

fn read_actions(
    t: &Connection,
    id: &str,
    uid: &str,
    rev: i64,
    seqs: &HashMap<i64, i64>,
    written: &str,
    s: &mut Snapshot,
) -> rusqlite::Result<()> {
    let sql = "SELECT x.action_id, x.segment_id FROM action_sources x JOIN actions a ON a.id = x.action_id WHERE a.meeting_id=?1";
    let mut sources = sources(t, sql, id, seqs)?;
    let listed = t
        .prepare_cached(&format!(
            "SELECT {ACTION_COLUMNS}, check_status, check_evidence, check_url, checked_at, check_notes_rev FROM actions \
             WHERE meeting_id=?1 ORDER BY id"
        ))?
        .query_map([id], |r| {
            // What it says may come from a note withdrawn since.
            let stale = r.get::<_, Option<i64>>(16)?.is_some_and(|r| r != rev);
            let checked: Option<String> = r.get(15)?;
            let check = match r.get::<_, Option<String>>(12)?.filter(|_| !stale) {
                Some(status) => object([
                    ("status", line(Some(status), MAX_WORD_CHARS)),
                    ("evidence", cut_text(r.get(13)?, MAX_NOTE)),
                    ("url", link(r.get(14)?)),
                    ("at", moment(checked.clone())),
                ]),
                None => Value::Null,
            };
            Ok((Action::of(r)?, check, checked.unwrap_or_default()))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for (action, check, checked) in listed {
        let name = ids::part_uid(t, Part::Action, action.id, uid, &[&action.seed[0], &action.seed[1]])?;
        let (own, from) = (format!("{ACTIONS}{name}"), numbers(sources.remove(&action.id).unwrap_or_default(), usize::MAX));
        s.set_at(format!("{own}{CHECK}"), check, &checked);
        action.tell(s, own.clone(), &own, from, written);
    }

    let removed = t
        .prepare_cached(&format!("SELECT {ACTION_COLUMNS}, segments, removed_at FROM removed_actions WHERE meeting_id=?1 ORDER BY id"))?
        .query_map([id], |r| Ok((Action::of(r)?, r.get::<_, String>(12)?, r.get::<_, String>(13)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for (action, sentences, removed) in removed {
        let name = ids::part_uid(t, Part::Action, action.id, uid, &[&action.seed[0], &action.seed[1]])?;
        let sentences: Vec<i64> = serde_json::from_str(&sentences).unwrap_or_default();
        let from = numbers(sentences.iter().filter_map(|id| seqs.get(id).copied()), usize::MAX);
        let (path, own) = (format!("{REMOVED}{name}"), format!("{ACTIONS}{name}"));
        action.tell(s, path.clone(), &own, from, written);
        if let Some(Value::Object(members)) = s.values.get_mut(&path) {
            members.insert("removed".into(), instant(&removed));
        }
    }
    Ok(())
}

/// The sentences each item comes from, by its id: `sql` selects the ids of both for a meeting.
fn sources(t: &Connection, sql: &str, id: &str, seqs: &HashMap<i64, i64>) -> rusqlite::Result<HashMap<i64, Vec<i64>>> {
    let mut all: HashMap<i64, Vec<i64>> = HashMap::new();
    let mut st = t.prepare_cached(sql)?;
    for row in st.query_map([id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))? {
        let (item, sentence) = row?;
        if let Some(seq) = seqs.get(&sentence) {
            all.entry(item).or_default().push(*seq);
        }
    }
    Ok(all)
}

fn read_decisions(t: &Connection, id: &str, uid: &str, seqs: &HashMap<i64, i64>, s: &mut Snapshot) -> rusqlite::Result<()> {
    let sql = "SELECT x.decision_id, x.segment_id FROM decision_sources x JOIN decisions d ON d.id = x.decision_id WHERE d.meeting_id=?1";
    let mut sources = sources(t, sql, id, seqs)?;
    type Decision = (i64, String, String, Option<String>, Option<String>, Option<String>, Option<String>, Option<String>);
    let decisions: Vec<Decision> = t
        .prepare_cached(
            // Replaced in a confidential meeting, it still stands: nothing of that meeting is told.
            "SELECT d.id, coalesce(d.text, ''), coalesce(d.created_at, ''), d.summary_text, d.merged_from, \
             (SELECT m.id FROM meetings m WHERE m.id = d.replaced_in AND m.confidential = 0), d.replaced_by, d.replaced_at \
             FROM decisions d WHERE d.meeting_id=?1 ORDER BY d.id",
        )?
        .query_map([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (row, said, created, summary_text, merged, replaced_in, replaced_by, replaced_at) in decisions {
        let name = ids::part_uid(t, Part::Decision, row, uid, &["", summary_text.as_deref().unwrap_or(&said)])?;
        let path = format!("{DECISIONS}{name}");
        if let Some(by) = replaced_in {
            let replaced = object([
                ("in", ids::uid_of(t, Kind::Meeting, &by)?.map_or(Value::Null, Value::String)),
                ("by", cut_text(replaced_by, MAX_ITEM_TEXT)),
                ("at", moment(replaced_at.clone())),
            ]);
            s.set_at(format!("{path}{REPLACED}"), replaced, replaced_at.as_deref().unwrap_or(&created));
        }
        let by_hand = summary_text.is_some();
        let value = object([
            ("text", Value::String(cut(said, MAX_ITEM_TEXT))),
            ("created", instant(&created)),
            ("summary_text", cut_text(summary_text, MAX_ITEM_TEXT)),
            ("merged", line(merged, MAX_NAME)),
        ]);
        s.set_at(format!("{path}{FROM}"), numbers(sources.remove(&row).unwrap_or_default(), usize::MAX), &created);
        set_by_hand(s, path, value, &created, by_hand);
    }
    Ok(())
}

/// Adds to `s` an action or a decision that a summary wrote at `written`. Nothing says when a user corrected one: what
/// only an agent wrote is as old as the meeting, for the summary of another computer, a later one maybe, not to undo what
/// was done `by_hand`.
fn set_by_hand(s: &mut Snapshot, path: String, value: Value, written: &str, by_hand: bool) {
    s.rank(path.as_str(), u16::from(by_hand));
    if by_hand {
        s.set_at(path, value, written);
    } else {
        s.set(path, value);
    }
}

/// The numbers of the sentences that a passage from `t0` to `t1` shows, as `db::extracts` finds them.
fn said_between(t: &Connection, id: &str, t0: f64, t1: f64) -> rusqlite::Result<Vec<i64>> {
    t.prepare_cached(
        "SELECT seq FROM segments WHERE meeting_id=?1 AND private=0 AND is_echo=0 AND t0 >= ?2 AND coalesce(t1, t0) <= ?3 ORDER BY seq",
    )?
    .query_map(params![id, t0 - RANGE_SLACK_S, t1 + RANGE_SLACK_S], |r| r.get(0))?
    .collect()
}

fn read_extracts(t: &Connection, id: &str, known: &Known, seqs: &HashMap<i64, i64>, s: &mut Snapshot) -> rusqlite::Result<()> {
    let sql = "SELECT x.extract_id, x.segment_id FROM extract_segments x JOIN extracts e ON e.id = x.extract_id WHERE e.meeting_id=?1";
    let mut sentences = sources(t, sql, id, seqs)?;
    type Extract = (i64, Option<String>, String, String, Option<f64>, Option<f64>);
    let extracts: Vec<Extract> = t
        .prepare_cached(
            // The time range of one that points at no sentence any more: it shows those that are there now.
            "SELECT id, title, created_at, updated_at, CASE WHEN NOT EXISTS (SELECT 1 FROM extract_segments x WHERE x.extract_id = e.id) \
             THEN t0 END, t1 FROM extracts e WHERE meeting_id=?1 ORDER BY id",
        )?
        .query_map([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (row, title, created, updated, t0, t1) in extracts {
        let name = ids::part_uid(t, Part::Extract, row, &known.uid, &[&created, title.as_deref().unwrap_or_default()])?;
        let path = format!("{EXTRACTS}{name}");
        let quoted = match (t0, t1) {
            (Some(t0), Some(t1)) => said_between(t, id, t0, t1)?,
            _ => sentences.remove(&row).unwrap_or_default(),
        };
        let seqs = numbers(quoted, MAX_EXTRACT_SENTENCES);
        if seqs.is_null() && known.state.f.get(&path).is_none_or(|f| f.h.is_none()) {
            // Its sentences went, or were hidden, before it was told: it is not.
            s.apart.insert(path);
        } else {
            let value = object([("title", line(title, MAX_EXTRACT_TITLE)), ("seqs", seqs), ("created", instant(&created))]);
            s.set_at(path, value, &updated);
        }
    }
    Ok(())
}

/// Writes what `values` say came out of the meeting `known`, whose row is `id` and whose transcript is
/// written, but the passages kept of it ([`write_extracts`]).
pub(super) fn write(w: &mut Work<'_>, known: &mut Known, id: &str, values: &mut Values) -> rusqlite::Result<()> {
    let t = w.t;
    let rev = notes_rev(t)?;
    if let Some(summary) = values.get(SUMMARY) {
        write_summary(t, id, summary, rev)?;
    }
    let of_sentences = values.has(CHAPTERS) || !values.paths(|path| path.ends_with(FROM)).is_empty();
    let seen = if of_sentences { seen(t, id)? } else { HashMap::new() };
    if let Some(chapters) = values.get(CHAPTERS) {
        write_chapters(t, id, chapters, &seen)?;
    }
    for uid in named(t, known, id, values, &[ACTIONS, REMOVED])? {
        write_action(w, known, id, values, &uid, &seen, rev)?;
    }
    for uid in named(t, known, id, values, &[DECISIONS])? {
        write_decision(w, known, id, values, &uid, &seen)?;
    }
    Ok(())
}

fn word<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(Value::as_str)
}

fn is_set(value: &Value, key: &str) -> bool {
    value.get(key).and_then(Value::as_bool).unwrap_or(false)
}

/// An instant of `value`, as the tables write it.
fn time(value: &Value, key: &str) -> Option<String> {
    word(value, key).map(local_text)
}

/// The rows of the sentences whose numbers are in `seqs`, but those that are not here.
fn rows(seqs: Option<&Value>, seen: &HashMap<i64, i64>) -> Vec<i64> {
    let seqs = seqs.and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_i64);
    seqs.filter_map(|seq| seen.get(&seq).copied()).collect()
}

/// The names of what `values` say something of in `groups`: in the order of the summary for what is not
/// here yet, then the one it was given in.
fn named(t: &Connection, known: &Known, id: &str, values: &Values, groups: &[&str]) -> rusqlite::Result<Vec<String>> {
    let mut all: HashMap<String, (usize, u64)> = HashMap::new();
    let markdown: String = t
        .prepare_cached("SELECT coalesce(markdown, '') FROM reports WHERE meeting_id=?1")?
        .query_row([id], |r| r.get(0))
        .optional()?
        .unwrap_or_default();
    for group in groups {
        for (key, value) in values.members(group) {
            let uid = key.split('/').next().unwrap_or(key);
            let place = all.entry(uid.to_string()).or_insert((usize::MAX, u64::MAX));
            if let Some(said) = word(value, "summary_text").or_else(|| word(value, "text")).filter(|said| !said.is_empty()) {
                let given = known.state.f.get(&format!("{group}{key}")).map_or(u64::MAX, |f| f.s.clock);
                *place = (markdown.find(said).unwrap_or(usize::MAX), given);
            }
        }
    }
    let mut all: Vec<_> = all.into_iter().map(|(uid, (place, given))| (place, given, uid)).collect();
    all.sort_unstable();
    Ok(all.into_iter().map(|(.., uid)| uid).collect())
}

/// Writes a summary as one more version, the one it replaces staying among them. Nothing is queued.
fn write_summary(t: &Transaction<'_>, id: &str, summary: &Value, rev: i64) -> rusqlite::Result<()> {
    let mut now = Snapshot::default();
    read_summary(t, id, rev, &mut now)?;
    let now = now.values.remove(SUMMARY).unwrap_or_default();
    let without_refs = |v: &Value| {
        let mut v = v.clone();
        v.as_object_mut().map(|members| members.remove("refs"));
        v
    };
    if summary.is_null() {
        t.prepare_cached("DELETE FROM reports WHERE meeting_id=?1")?.execute([id])?;
    } else if without_refs(&now) != without_refs(summary) {
        let correlated = is_set(summary, "correlated");
        let stored = StoredReport {
            markdown: word(summary, "markdown").unwrap_or_default(),
            generated_at: &time(summary, "generated").unwrap_or_default(),
            provider: word(summary, "provider"),
            model: word(summary, "model"),
            correlated,
            edited: is_set(summary, "edited"),
            // A note withdrawn here from now on makes it stale, as it does the ones written here.
            correlation_notes_rev: correlated.then_some(rev),
        };
        store_report(t, id, &stored)?;
    }
    if now.get("refs") != summary.get("refs") || summary.is_null() {
        t.prepare_cached("DELETE FROM report_refs WHERE meeting_id=?1")?.execute([id])?;
        for r in summary.get("refs").and_then(Value::as_array).into_iter().flatten() {
            t.prepare_cached(
                "INSERT INTO report_refs (meeting_id, kind, ref, title, url, verified, note, merged_from) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            )?
            .execute(params![
                id,
                word(r, "kind"),
                word(r, "ref"),
                word(r, "title"),
                word(r, "url"),
                r.get("verified").and_then(Value::as_bool),
                word(r, "note"),
                word(r, "merged"),
            ])?;
        }
    }
    Ok(())
}

fn write_chapters(t: &Connection, id: &str, chapters: &Value, seen: &HashMap<i64, i64>) -> rusqlite::Result<()> {
    t.prepare_cached("DELETE FROM chapters WHERE meeting_id=?1")?.execute([id])?;
    for chapter in chapters.as_array().into_iter().flatten() {
        let sentence = chapter.get("seq").and_then(Value::as_i64).and_then(|seq| seen.get(&seq));
        if let (Some(sentence), Some(title)) = (sentence, word(chapter, "title")) {
            t.prepare_cached("INSERT INTO chapters (meeting_id, segment_id, title) VALUES (?1, ?2, ?3)")?
                .execute(params![id, sentence, title])?;
        }
    }
    Ok(())
}

/// The row of an action.
#[derive(Clone, Copy)]
struct Here {
    id: i64,
    /// The user removed it.
    removed: bool,
    /// They typed it, or changed it.
    by_hand: bool,
}

/// Whether the user typed an action, or changed it.
const BY_HAND: &str = "source = 'user' OR summary_text IS NOT NULL OR owner_edited <> 0 OR due_edited_at IS NOT NULL";

/// The row of the action of the meeting `id` named `uid`.
fn action_here(t: &Connection, id: &str, uid: &str) -> rusqlite::Result<Option<Here>> {
    let Some(row) = ids::part_local(t, Part::Action, uid)? else { return Ok(None) };
    t.prepare_cached(&format!(
        "SELECT id, 0, {BY_HAND} FROM actions WHERE id=?1 AND meeting_id=?2 \
         UNION ALL SELECT id, 1, {BY_HAND} FROM removed_actions WHERE id=?1 AND meeting_id=?2"
    ))?
    .query_row(params![row, id], |r| Ok(Here { id: r.get(0)?, removed: r.get(1)?, by_hand: r.get(2)? }))
    .optional()
}

/// Whether the action, or the decision, at `path` is known to be no longer anywhere.
fn is_over(known: &Known, path: &str) -> bool {
    known.state.f.get(path).is_some_and(|f| f.h.is_none())
}

/// Writes what `values` say of the action named `uid`: in the list, among those the user removed, or
/// nowhere. Changed on one device after it was removed on another, neither knowing, it is in the list.
fn write_action(
    w: &mut Work<'_>,
    known: &mut Known,
    id: &str,
    values: &mut Values,
    uid: &str,
    seen: &HashMap<i64, i64>,
    rev: i64,
) -> rusqlite::Result<()> {
    let t = w.t;
    let (own, aside) = (format!("{ACTIONS}{uid}"), format!("{REMOVED}{uid}"));
    let [status, from, check] = [STATUS, FROM, CHECK].map(|part| format!("{own}{part}"));
    let here = action_here(t, id, uid)?;
    let says = |path: &str, here: bool| values.get(path).map_or(here, |value| !value.is_null());
    let listed = says(&own, here.is_some_and(|row| !row.removed));
    let removed = says(&aside, here.is_some_and(|row| row.removed));
    if !listed && !removed {
        match here {
            // A summary written again elsewhere left it out, without knowing what the user made of it here.
            Some(Here { by_hand: true, removed: false, .. }) => {
                for path in [&own, &status, &from, &check] {
                    values.keep_ours(known, path);
                }
            }
            Some(Here { id: row, removed, .. }) => {
                let table = if removed { "removed_actions" } else { "actions" };
                t.prepare_cached(&format!("DELETE FROM {table} WHERE id=?1"))?.execute([row])?;
            }
            None => {}
        }
        if is_over(known, &own) {
            for path in [&status, &from, &check] {
                values.keep_ours(known, path);
            }
        }
        return Ok(());
    }

    let value = values.get(if listed { &own } else { &aside }).filter(|value| !value.is_null()).cloned();
    let row = match (here, &value) {
        (Some(row), _) => row.id,
        (None, None) => return Ok(()),
        (None, Some(_)) => {
            t.prepare_cached("INSERT INTO actions (id, meeting_id, text) VALUES (?1, ?2, '')")?
                .execute(params![ids::part_it_had(t, Part::Action, uid)?, id])?;
            let row = t.last_insert_rowid();
            ids::name_part(t, Part::Action, row, &known.uid, uid)?;
            w.has_come(Part::Action, uid);
            row
        }
    };
    let was_removed = here.is_some_and(|row| row.removed);
    if listed && was_removed {
        restore_action(t, row)?;
    } else if !listed && !was_removed {
        remove_action(t, row, &crate::now_iso())?;
    }
    let table = if listed { "actions" } else { "removed_actions" };
    if let Some(a) = &value {
        t.prepare_cached(&format!(
            "UPDATE {table} SET text=?2, owner=?3, due=?4, source=coalesce(?5, 'summary'), due_restated=?6, summary_text=?7, \
             summary_owner=?8, owner_edited=?9, due_edited_at=?10, merged_from=?11 WHERE id=?1"
        ))?
        .execute(params![
            row,
            word(a, "text").unwrap_or_default(),
            word(a, "owner"),
            word(a, "due"),
            word(a, "source"),
            is_set(a, "restated"),
            word(a, "summary_text"),
            word(a, "summary_owner"),
            is_set(a, "owner_edited"),
            time(a, "due_edited"),
            word(a, "merged"),
        ])?;
        if let Some(at) = time(a, "removed").filter(|_| !listed) {
            t.prepare_cached("UPDATE removed_actions SET removed_at=?2 WHERE id=?1")?.execute(params![row, at])?;
        }
    }
    if let Some(status) = values.get(&status) {
        // Another word is a later version's: to do, for this one.
        let sql = if status == "done" {
            format!("UPDATE {table} SET status='done' WHERE id=?1")
        } else {
            format!("UPDATE {table} SET status='open' WHERE id=?1 AND status='done'")
        };
        t.prepare_cached(&sql)?.execute([row])?;
    }
    if let Some(from) = values.get(&from) {
        let sentences = rows(Some(from), seen);
        if listed {
            replace_item_sources(t, id, SourceTable::Actions, row, &sentences)?;
        } else {
            let sentences = Value::from(sentences).to_string();
            t.prepare_cached("UPDATE removed_actions SET segments=?2 WHERE id=?1")?.execute(params![row, sentences])?;
        }
    }
    if !listed {
        // Nobody checks it any more.
        values.keep_ours(known, &check);
    } else {
        if let Some(check) = values.get(&check) {
            write_check(t, row, check, rev)?;
        }
        if removed {
            values.keep_ours(known, &aside);
        }
    }
    Ok(())
}

/// What an agent's check says of the action `row`; one whose word is a later version's is not written.
fn write_check(t: &Connection, row: i64, check: &Value, rev: i64) -> rusqlite::Result<()> {
    let status = word(check, "status").and_then(CheckStatus::parse);
    if status.is_some() || check.is_null() {
        t.prepare_cached(
            "UPDATE actions SET check_status=?2, check_evidence=?3, check_url=?4, checked_at=?5, check_notes_rev=?6 WHERE id=?1",
        )?
        .execute(params![row, status, word(check, "evidence"), word(check, "url"), time(check, "at"), status.map(|_| rev)])?;
    }
    Ok(())
}

/// Writes what `values` say of the decision named `uid`.
fn write_decision(
    w: &mut Work<'_>,
    known: &mut Known,
    id: &str,
    values: &mut Values,
    uid: &str,
    seen: &HashMap<i64, i64>,
) -> rusqlite::Result<()> {
    let t = w.t;
    let own = format!("{DECISIONS}{uid}");
    let [from, replaced] = [FROM, REPLACED].map(|part| format!("{own}{part}"));
    let here: Option<(i64, bool)> = match ids::part_local(t, Part::Decision, uid)? {
        Some(row) => t
            .prepare_cached("SELECT id, summary_text IS NOT NULL FROM decisions WHERE id=?1 AND meeting_id=?2")?
            .query_row(params![row, id], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?,
        None => None,
    };
    let row = match (here, values.get(&own)) {
        // As an action: left out by a summary that did not know it was corrected.
        (Some((_, true)), Some(Value::Null)) => {
            [&own, &from, &replaced].iter().for_each(|path| values.keep_ours(known, path));
            return Ok(());
        }
        (Some((row, _)), Some(Value::Null)) => {
            t.prepare_cached("DELETE FROM decisions WHERE id=?1")?.execute([row])?;
            [&from, &replaced].iter().for_each(|path| values.keep_ours(known, path));
            return Ok(());
        }
        (Some((row, _)), _) => row,
        (None, None | Some(Value::Null)) => {
            if is_over(known, &own) {
                [&from, &replaced].iter().for_each(|path| values.keep_ours(known, path));
            }
            return Ok(());
        }
        (None, Some(_)) => {
            t.prepare_cached("INSERT INTO decisions (id, meeting_id, text) VALUES (?1, ?2, '')")?
                .execute(params![ids::part_it_had(t, Part::Decision, uid)?, id])?;
            let row = t.last_insert_rowid();
            ids::name_part(t, Part::Decision, row, &known.uid, uid)?;
            w.has_come(Part::Decision, uid);
            row
        }
    };
    if let Some(d) = values.get(&own) {
        t.prepare_cached("UPDATE decisions SET text=?2, created_at=?3, summary_text=?4, merged_from=?5 WHERE id=?1")?.execute(params![
            row,
            word(d, "text").unwrap_or_default(),
            time(d, "created"),
            word(d, "summary_text"),
            word(d, "merged"),
        ])?;
    }
    if let Some(replaced) = values.get(&replaced) {
        let by = match word(replaced, "in") {
            Some(meeting) => {
                let by = ids::local_of(t, Kind::Meeting, meeting)?;
                if by.is_none() {
                    waits::add(t, Kind::Meeting.as_str(), meeting, known)?;
                }
                by
            }
            None => None,
        };
        let replaced = by.is_some().then_some(replaced);
        t.prepare_cached(
            // Replaced in a meeting confidential here, which the others are not told: it stays so here.
            "UPDATE decisions SET replaced_in=?2, replaced_by=?3, replaced_at=?4 WHERE id=?1 AND (?2 IS NOT NULL OR replaced_in IS NULL \
             OR NOT EXISTS (SELECT 1 FROM meetings m WHERE m.id = replaced_in AND m.confidential <> 0))",
        )?
        .execute(params![row, by, replaced.and_then(|r| word(r, "by")), replaced.and_then(|r| time(r, "at"))])?;
    }
    if let Some(from) = values.get(&from) {
        replace_item_sources(t, id, SourceTable::Decisions, row, &rows(Some(from), seen))?;
    }
    Ok(())
}

/// Writes the passages of `values`, once the meeting `known`, whose row is `id`, is public: a
/// confidential one has none. One whose sentences are not here waits for them, but one that has none any
/// more: hidden or deleted since, they left it empty.
pub(super) fn write_extracts(w: &mut Work<'_>, known: &Known, id: &str, values: &Values) -> rusqlite::Result<()> {
    let t = w.t;
    if values.members(EXTRACTS).next().is_none() {
        return Ok(());
    }
    let seen = seen(t, id)?;
    let mut new = Vec::new();
    for (uid, extract) in values.members(EXTRACTS) {
        let here: Option<i64> = match ids::part_local(t, Part::Extract, uid)? {
            Some(row) => t
                .prepare_cached("SELECT id FROM extracts WHERE id=?1 AND meeting_id=?2")?
                .query_row(params![row, id], |r| r.get(0))
                .optional()?,
            None => None,
        };
        let sentences = rows(extract.get("seqs"), &seen);
        match here {
            Some(row) if extract.is_null() => {
                t.prepare_cached("DELETE FROM extracts WHERE id=?1")?.execute([row])?;
            }
            None if extract.is_null() => {}
            Some(_) | None if sentences.is_empty() && extract.get("seqs").is_some() => {}
            Some(row) => write_extract(t, row, extract, &sentences)?,
            None => new.push((word(extract, "created"), uid, extract, sentences)),
        }
    }
    new.sort_unstable_by_key(|(created, uid, ..)| (*created, *uid));
    for (_, uid, extract, sentences) in new {
        let now = crate::now_iso();
        t.prepare_cached("INSERT INTO extracts (id, meeting_id, created_at, updated_at) VALUES (?1, ?2, ?3, ?3)")?.execute(params![
            ids::part_it_had(t, Part::Extract, uid)?,
            id,
            now
        ])?;
        let row = t.last_insert_rowid();
        ids::name_part(t, Part::Extract, row, &known.uid, uid)?;
        w.has_come(Part::Extract, uid);
        write_extract(t, row, extract, &sentences)?;
    }
    Ok(())
}

fn write_extract(t: &Connection, row: i64, extract: &Value, sentences: &[i64]) -> rusqlite::Result<()> {
    t.prepare_cached("DELETE FROM extract_segments WHERE extract_id=?1")?.execute([row])?;
    for sentence in sentences {
        t.prepare_cached("INSERT OR IGNORE INTO extract_segments (extract_id, segment_id) VALUES (?1, ?2)")?.execute([row, *sentence])?;
    }
    t.prepare_cached(
        "UPDATE extracts SET title=?2, created_at=coalesce(?3, created_at), updated_at=?4, \
         (t0, t1) = (SELECT min(s.t0), max(coalesce(s.t1, s.t0)) FROM extract_segments x JOIN segments s ON s.id = x.segment_id \
                     WHERE x.extract_id = ?1) WHERE id=?1",
    )?
    .execute(params![row, word(extract, "title"), time(extract, "created"), crate::now_iso()])?;
    Ok(())
}
