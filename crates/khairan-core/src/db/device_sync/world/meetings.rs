#![cfg(test)]
//! The meetings of the random games: what their users do to them, and what has to stay of it.

use super::super::meeting_testing::{import_file, meeting, say, write_summary};
use super::super::testing::{Device, column, count, ignore, run, text_of};
use super::super::{notepad, objects, snapshot};
use super::{World, all_of_a_project, name_of, numbers, word, words_of};
use crate::core::RunScope;
use crate::correlate::SECTION;
use crate::db::links::{MEMO_CONFIDENTIAL, cites_confidential};
use crate::db::privacy::FromTrash;
use crate::db::shares::local_text;
use crate::db::{ContinuedAction, Db, NewNote};
use crate::device_sync::memory::Dice;
use crate::device_sync::stamp::DeviceId;
use crate::device_sync::state::{Field, Kind};
use crate::device_sync::value::Digest;
use crate::device_sync::wire::Object;
use crate::model::{CheckStatus, NewAction, ReplacedDecision};
use crate::planning::Participant;
use crate::share::ImportOptions;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

/// What users do to the meetings without a lock; past that, they lock and unlock them.
const ACTS: u64 = 26;
const LOCKS: u64 = 3;

/// Whether the user typed an action, or changed it.
const BY_HAND: &str = "source = 'user' OR summary_text IS NOT NULL OR owner_edited <> 0 OR due_edited_at IS NOT NULL";

/// What an agent says next to the word of an action or a decision, up to a day: another day, and it is the same one.
const NEXT_TO_IT: &str = " pour le client avant la livraison de ";
const DAYS: [&str; 3] = ["lundi", "mardi", "jeudi"];

/// Where the words of a meeting are, but its title and its summary: a table, its column, and when what is there may
/// leave the computer, the meeting being public.
const TEXTS: [(&str, &str, &str); 17] = [
    ("meeting_context", "text", "1"),
    ("context_files", "text", "1"),
    ("segments", "text", "x.private = 0 AND x.is_echo = 0"),
    ("segments", "original_text", "x.private = 0 AND x.is_echo = 0"),
    ("notes", "text", "x.private = 0"),
    ("report_versions", "markdown", "0"),
    ("actions", "text", "1"),
    ("actions", "summary_text", "1"),
    ("actions", "check_evidence", "1"),
    ("removed_actions", "text", "1"),
    ("removed_actions", "summary_text", "1"),
    ("decisions", "text", "1"),
    ("decisions", "summary_text", "1"),
    ("decisions", "replaced_by", "EXISTS (SELECT 1 FROM meetings r WHERE r.id = x.replaced_in AND r.confidential = 0)"),
    ("extracts", "title", "1"),
    ("meeting_participants", "name", "1"),
    ("speakers", "display_name", "1"),
];

/// The words of the meetings of `db`, or of the meeting `id` alone, and whether each may leave the computer.
pub(super) fn words(db: &Db, id: Option<&str>) -> Vec<(String, bool)> {
    words_when(db, id, false)
}

/// The same. `earlier`: so may those of an earlier summary, as they did when it was the last one.
pub(super) fn words_when(db: &Db, id: Option<&str>, earlier: bool) -> Vec<(String, bool)> {
    let mut selects = vec!["SELECT 'meetings', m.title, 1, m.id, m.confidential = 0 FROM meetings m".to_string()];
    // What a summary quotes of the notes says too much once one of them is withdrawn.
    let quotes = format!("instr(x.markdown, '## {SECTION}')");
    let is_fresh = format!("coalesce(x.correlation_notes_rev = {}, 1)", db.notes_rev().unwrap());
    let before = format!("CASE {quotes} WHEN 0 THEN x.markdown ELSE substr(x.markdown, 1, {quotes} - 1) END");
    let after = format!("CASE {quotes} WHEN 0 THEN '' ELSE substr(x.markdown, {quotes}) END");
    let summary = [("reports", before.as_str(), "1"), ("reports", after.as_str(), is_fresh.as_str())];
    let columns = TEXTS
        .map(|(table, column, leaves)| (table, format!("x.{column}"), if earlier && table == "report_versions" { "1" } else { leaves }));
    for (table, text, leaves) in summary.into_iter().chain(columns.iter().map(|(table, text, leaves)| (*table, text.as_str(), *leaves))) {
        selects.push(format!(
            "SELECT '{table}', {text}, {leaves}, m.id, m.confidential = 0 FROM {table} x JOIN meetings m ON m.id = x.meeting_id"
        ));
    }
    let sql = format!(
        "SELECT \"table\", text, leaves AND is_public FROM (SELECT '' AS \"table\", '' AS text, 0 AS leaves, '' AS id, 0 AS is_public \
         UNION ALL {}) WHERE text <> '' AND (?1 IS NULL OR id = ?1)",
        selects.join(" UNION ALL ")
    );
    db.with(|c| {
        let mut all = Vec::new();
        let mut st = c.prepare_cached(&sql)?;
        for row in st.query_map([id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, bool>(2)?)))? {
            let (table, text, leaves) = row?;
            // A line that cites something confidential stays where it is.
            let leaves = leaves && !(table == "notes" && cites_confidential(c, &text)?);
            all.extend(words_of(&text).map(|word| (word, leaves)));
        }
        Ok(all)
    })
    .unwrap()
}

/// The words of the sentences that are not to be seen on `db`: echoes and asides.
pub(super) fn hidden_sentences(db: &Db) -> BTreeSet<String> {
    let hidden = column(db, "SELECT text || ' ' || coalesce(original_text, '') FROM segments WHERE private <> 0 OR is_echo <> 0");
    hidden.iter().flat_map(|text| words_of(text)).collect()
}

/// The words of the actions and the decisions that a user worded or corrected, on `db` or in what is on its way there: a
/// summary written again leaves them. Those an agent wrote may go with it.
pub(super) fn worded_by_hand(dbs: &[Db], on_its_way: &[Object]) -> BTreeSet<String> {
    let by_hand = "SELECT text FROM actions \
                   WHERE source <> 'summary' OR summary_text IS NOT NULL OR owner_edited <> 0 OR due_edited_at IS NOT NULL \
                   UNION ALL SELECT text FROM removed_actions UNION ALL SELECT text FROM decisions WHERE summary_text IS NOT NULL";
    let there = dbs.iter().flat_map(|db| column(db, by_hand));
    let is_by_hand = |v: &Value| {
        ["summary_text", "owner_edited", "due_edited", "removed"].iter().any(|key| v.get(key).is_some())
            || v.get("source").is_some_and(|source| source != "summary")
    };
    let values = on_its_way.iter().filter(|o| o.k == Kind::Meeting).flat_map(|o| o.f.values()).map(|f| &f.v);
    let coming = values.filter(|v| is_by_hand(v)).filter_map(|v| Some(v.get("text")?.as_str()?.to_string()));
    there.chain(coming).flat_map(|text| words_of(&text).collect::<Vec<_>>()).collect()
}

/// The words of the meeting named `uid` that go with it whoever deletes it on another computer: what no other one was
/// ever told of (what was said during an aside, the earlier summaries), and what was there before the computers were
/// linked, unless it was replaced since. None when a line of its notepad never left: it stays for it, in the trash.
pub(super) fn that_go_with(d: &Device, uid: &str) -> BTreeSet<String> {
    let Some(id) = d.local(Kind::Meeting, uid) else { return BTreeSet::new() };
    if d.with(|c| notepad::holds_a_line_back(c, &id)).unwrap() {
        return BTreeSet::new();
    }
    let mut goes: BTreeSet<String> = words(d, Some(&id)).into_iter().map(|(word, _)| word).collect();
    let known = d.with(|c| Ok(objects::by_uid(c, Kind::Meeting, uid).unwrap())).unwrap();
    if let Some(known) = known.filter(|k| !d.is_new() && !k.state.is_blank()) {
        let values = d.with(|c| snapshot::read(c, &id, &known)).unwrap().unwrap().values;
        for (path, value) in &values {
            let was_there = |f: &Field| f.x || (f.s.device == DeviceId::BEFORE && f.h == Digest::of(value));
            if !known.state.f.get(path).is_some_and(was_there) {
                // Whoever deletes the meeting has to have seen it.
                words_of_value(value).iter().for_each(|word| ignore(goes.remove(word)));
            }
        }
    }
    goes
}

/// The words of the texts `value` holds.
pub(crate) fn words_of_value(value: &Value) -> Vec<String> {
    match value {
        Value::String(text) => words_of(text).collect(),
        Value::Array(all) => all.iter().flat_map(words_of_value).collect(),
        Value::Object(all) => all.values().flat_map(words_of_value).collect(),
        _ => Vec::new(),
    }
}

/// When the meeting `id` started. No other one did at that second: that is what it is known by on every computer, named
/// or not.
fn start_of(db: &Db, id: &str) -> String {
    column(db, &format!("SELECT unixepoch(started_at) FROM meetings WHERE id='{id}'")).remove(0)
}

/// `text` is said in the meeting `id`, that many seconds after it started.
fn speak(db: &Db, id: &str, text: &str, at: u32) -> i64 {
    let row = say(db, id, text);
    let start: jiff::Timestamp = "2026-11-01T08:00:00Z".parse().unwrap();
    let ts = local_text(&start.checked_add(jiff::SignedDuration::from_secs(at.into())).unwrap().to_string());
    run(db, "UPDATE segments SET ts=?2, t0=?3, t1=?3 + 4 WHERE id=?1", &[&row, &ts, &f64::from(at)]);
    row
}

/// The meeting number `n` of a colleague, who sent its file: its words are its title's, what was said, typed and summed
/// up, what was decided and what is to be done.
#[derive(Clone)]
struct Sent {
    n: u32,
    day: u64,
    words: [String; 6],
}

impl Sent {
    fn meeting(&self) -> Value {
        let Sent { n, day, words: [title, said, typed, summary, decision, action] } = self;
        let at = |hour| format!("2026-11-{day:02}T{hour:02}:{:02}:{:02}Z", n / 60, n % 60);
        let start: jiff::Timestamp = "2026-11-01T08:00:00Z".parse().unwrap();
        let ts = start.checked_add(jiff::SignedDuration::from_secs((10 * n).into())).unwrap().to_string();
        json!({
            "share_id": format!("{n:08}-0000-4000-8000-000000000001"), "title": format!("Réunion {title}"),
            "started_at": at(8), "ended_at": at(9),
            "summary": { "markdown": summary, "provider": "claude" },
            "decisions": [{ "text": decision }],
            "actions": [{ "owner": "Camille", "text": action, "status": "open" }],
            "segments": [{ "ts": ts, "t0": f64::from(10 * n), "t1": f64::from(10 * n + 4), "speaker": "Camille", "text": said }],
            "notes": [{ "ts": ts, "text": typed }],
            "chapters": [{ "segment": 0, "title": "Ouverture" }],
        })
    }
}

/// What has to stay of the meetings, beyond the texts [`World`] knows of.
#[derive(Default)]
pub(crate) struct Meetings {
    /// The files that were imported, on one computer or more.
    sent: Vec<Sent>,
    /// The words given to one thing (the title of a meeting, the correction of a sentence): one of them stays.
    given: BTreeMap<String, BTreeSet<String>>,
    /// What the things that were removed were called then: that is kept with them, and stays instead of the name another
    /// user gave, when the one who removed them had not seen it.
    removed: BTreeMap<String, BTreeSet<String>>,
    /// The things of which nothing has to stay.
    let_go: BTreeSet<String>,
    /// What the sentences that were heard again are heard as, and what they were first.
    first: BTreeMap<String, String>,
    /// The first and the last moment of what each passage quotes, by its title.
    quoted: BTreeMap<String, (i64, i64)>,
    /// When the meetings started whose transcript the retention of a computer deleted: the others still have it.
    purged: BTreeSet<String>,
    /// The words of the sentences and of the lines that were deleted.
    pub(super) taken_out: BTreeSet<String>,
    /// The sentences that were deleted and that nobody corrected since, as they were first heard: on which computer, and
    /// in which meeting of it.
    cut: BTreeMap<String, (usize, String)>,
}

impl Meetings {
    fn named(&self, what: &str, thing: &str) -> String {
        format!("the {what} of {}", self.first.get(thing).map_or(thing, String::as_str))
    }

    /// The `what` of `thing`, called by its first word, is `text` now.
    fn gave(&mut self, what: &str, thing: &str, text: &str) {
        self.given.entry(self.named(what, thing)).or_default().extend(words_of(text));
    }

    /// Of the words given as the `what` of `thing`, nothing but those that are `left` has to stay.
    fn leaves(&mut self, what: &str, thing: &str, left: impl Fn(&String) -> bool) {
        if let Some(words) = self.given.get_mut(&self.named(what, thing)) {
            words.retain(|word| left(word));
        }
    }

    /// What the files say, imported on a computer or another: once a user changed it, that does not count any more.
    fn files_say(&self) -> impl Iterator<Item = String> {
        self.sent.iter().flat_map(|file| file.words.clone())
    }

    /// The `what` of `thing` is `text` as it is removed: its user does not need that any more.
    fn removed(&mut self, what: &str, thing: &str, text: &str) {
        let words: BTreeSet<String> = words_of(text).collect();
        self.leaves(what, thing, |word| !words.contains(word));
        self.removed.entry(self.named(what, thing)).or_default().extend(words);
    }

    /// Nothing has to stay of what was given as the `what` of `thing`.
    fn took_back(&mut self, what: &str, thing: &str) {
        self.let_go.insert(self.named(what, thing));
    }

    /// What the sentence heard as `heard` was first heard as.
    fn first_heard(&self, heard: &str) -> String {
        self.first.get(heard).map_or(heard, String::as_str).to_string()
    }

    /// The deleted sentences that are to be seen again in their meeting, on the computer where they were deleted.
    pub(crate) fn came_back(&self, dbs: &[Db]) -> Vec<String> {
        let is_shown = |first: &String, at: usize, id: &str| {
            let shown = "SELECT coalesce(original_text, text) FROM segments WHERE private = 0 AND is_echo = 0";
            column(&dbs[at], &format!("{shown} AND meeting_id = '{id}'")).iter().any(|text| self.first_heard(text) == *first)
        };
        let back = self.cut.iter().filter(|(first, (at, id))| is_shown(first, *at, id));
        back.map(|(first, (at, _))| format!("{first} on {at}")).collect()
    }

    /// The sentence `was` is heard as `now`: one of the two stays.
    fn heard(&mut self, was: &str, now: &str) {
        self.gave("hearing", was, was);
        self.gave("hearing", was, now);
        let first = self.first_heard(was);
        self.first.insert(now.into(), first);
    }

    /// A user replaced or deleted what `word` was in, having seen it.
    pub(super) fn gave_up(&mut self, word: &str) {
        for what in ["correction", "hearing", "wording"] {
            self.took_back(what, word);
        }
        let with_it = self.given.iter().filter(|(_, words)| words.contains(word)).map(|(thing, _)| thing.clone());
        self.let_go.extend(with_it.collect::<Vec<_>>());
    }

    /// A database was put back to an older copy: the words that are `left`, and those a user worded ([`worded_by_hand`]).
    pub(super) fn put_back(&mut self, left: &BTreeSet<String>, by_hand: &BTreeSet<String>) {
        let is_lost = |thing: &str, words: &BTreeSet<String>| {
            words.is_disjoint(left) || (thing.starts_with("the wording of ") && words.is_disjoint(by_hand))
        };
        let lost = self.given.iter().filter(|(thing, words)| is_lost(thing, words)).map(|(thing, _)| thing.clone());
        self.let_go.extend(lost.collect::<Vec<_>>());
        self.cut.clear();
    }

    /// The things of which no word is `there`, and one should be.
    pub(crate) fn lost(&self, there: &BTreeSet<String>) -> Vec<String> {
        let is_there = |thing: &str, words: &BTreeSet<String>| {
            words.is_empty() || !words.is_disjoint(there) || self.removed.get(thing).is_some_and(|words| !words.is_disjoint(there))
        };
        let lost = self.given.iter().filter(|(thing, words)| !self.let_go.contains(*thing) && !is_there(thing, words));
        lost.map(|(thing, words)| format!("{thing}: {words:?}")).collect()
    }

    /// Which passages of `d` quote something said at another moment than what they were made of.
    pub(crate) fn quote_another(&self, d: &Db) -> Vec<String> {
        let sql = "SELECT e.title || ' ' || CAST(s.t0 AS INTEGER) FROM extracts e JOIN extract_segments x ON x.extract_id = e.id \
                   JOIN segments s ON s.id = x.segment_id";
        let is_wrong = |row: &String| {
            let (title, at) = row.rsplit_once(' ').unwrap();
            let (from, to) = self.quoted[title];
            !(from..=to).contains(&at.parse().unwrap())
        };
        column(d, sql).into_iter().filter(is_wrong).collect()
    }

    /// The names of the meetings of `d` whose transcript the retention of a computer deleted.
    pub(crate) fn purged(&self, d: &Device) -> BTreeSet<String> {
        let ids = column(d, "SELECT id FROM meetings");
        ids.iter().filter(|id| self.purged.contains(&start_of(d, id))).filter_map(|id| name_of(d, Kind::Meeting, id)).collect()
    }
}

impl World {
    /// The user of the computer `at` does something to a meeting.
    pub(super) fn act_on_a_meeting(&mut self, at: usize, locks: bool) {
        self.does_to_a_meeting(at, |act| act.anything(locks));
    }

    /// The computer `at` stops listening, if it was.
    pub(crate) fn stop_listening(&mut self, at: usize) {
        self.does_to_a_meeting(at, |act| {
            if let Some(id) = act.listened_to() {
                act.stop_listening(&id);
            }
        });
    }

    /// The user of the computer `at` does `what` to a meeting.
    fn does_to_a_meeting(&mut self, at: usize, what: impl FnOnce(&mut Act<'_>)) {
        let before = self.made;
        let Some(kept) = &mut self.meetings else { return };
        let (d, others) = (&self.dbs[at], self.dbs.iter().enumerate().filter(|(other, _)| *other != at).map(|(_, db)| db).collect());
        let mut act = Act {
            d,
            others,
            dice: &mut self.dice,
            made: &mut self.made,
            kept,
            said: String::new(),
            wrote: Vec::new(),
            heard: Vec::new(),
            gone: BTreeSet::new(),
            deleted: Vec::new(),
            imported: Vec::new(),
            cut: None,
        };
        what(&mut act);
        let Act { said, wrote, heard, gone, deleted, imported, cut, .. } = act;
        if said.is_empty() {
            return;
        }
        kept.cut.extend(cut.map(|(sentence, id)| (sentence, (at, id))));
        // The file says it again; and a meeting that comes back does with all it had.
        kept.cut.retain(|sentence, _| deleted.is_empty() && !imported.contains(sentence));
        // It is there because of its user.
        self.private.iter_mut().filter(|(word, _)| imported.contains(word)).for_each(|(_, on)| ignore(on.insert(at)));
        self.say(format!("{at}: {said}"));
        self.took_place(gone, deleted);
        self.look_at_what_is_left_out(at);
        self.written.extend(wrote.into_iter().map(|word| (word, at)));
        self.written.retain(|word, _| !heard.contains(word));
        self.look_at_locks(at, &(before + 1..=self.made).map(word).collect::<Vec<_>>());
        // Another computer may have deleted the meeting: what was added there, and is told to no other one, goes with it.
        self.give_up_with_what_is_deleted(at, |kind| kind == Kind::Meeting);
    }
}

/// Something a user does to a meeting.
struct Act<'a> {
    d: &'a Db,
    /// Those of the other computers.
    others: Vec<&'a Db>,
    dice: &'a mut Dice,
    /// The words made so far.
    made: &'a mut u32,
    kept: &'a mut Meetings,
    /// What was done, for the log.
    said: String,
    /// The words of the new texts, those that are heard otherwise now, and those given up.
    wrote: Vec<String>,
    heard: Vec<String>,
    gone: BTreeSet<String>,
    /// The meetings and the projects deleted for good.
    deleted: Vec<(Kind, String)>,
    /// The words of the file that was imported.
    imported: Vec<String>,
    /// The sentence that was deleted, as it was first heard, and its meeting.
    cut: Option<(String, String)>,
}

impl Act<'_> {
    fn word(&mut self) -> String {
        *self.made += 1;
        word(*self.made)
    }

    fn does(&mut self, what: impl std::fmt::Display, id: &str) {
        let name = name_of(self.d, Kind::Meeting, id).map_or_else(|| id.to_string(), |uid| uid[..8].to_string());
        self.said = format!("{what} (meeting {name})");
    }

    fn one_of(&mut self, all: &[String]) -> Option<String> {
        self.dice.pick(&all.iter().collect::<Vec<_>>()).cloned()
    }

    /// One of the finished meetings that are not in the trash.
    fn finished(&mut self) -> Option<String> {
        self.one_of(&column(self.d, "SELECT id FROM meetings WHERE deleted_at IS NULL AND status = 'done' ORDER BY id"))
    }

    fn listened_to(&self) -> Option<String> {
        column(self.d, "SELECT id FROM meetings WHERE status = 'live'").pop()
    }

    fn a_project(&mut self) -> Option<i64> {
        self.dice.pick(&numbers(self.d, "SELECT id FROM projects ORDER BY id"))
    }

    /// The rows of `table` that the meeting `id` has.
    fn rows(&self, table: &str, id: &str) -> Vec<i64> {
        numbers(self.d, &format!("SELECT id FROM {table} WHERE meeting_id='{id}' ORDER BY id"))
    }

    /// The sentences of the meeting `id` that its user sees.
    fn sentences(&self, id: &str) -> Vec<i64> {
        numbers(self.d, &format!("SELECT id FROM segments WHERE meeting_id='{id}' AND private=0 AND is_echo=0 ORDER BY id"))
    }

    /// `what`, a column or more, of the row `id` of `table`.
    fn cell(&self, table: &str, what: &str, id: i64) -> String {
        column(self.d, &format!("SELECT coalesce({what}, '') FROM {table} WHERE id={id}")).remove(0)
    }

    /// Whether the meeting `id` is not confidential.
    fn is_open(&self, id: &str) -> bool {
        column(self.d, &format!("SELECT confidential FROM meetings WHERE id='{id}'")) == ["0"]
    }

    /// What the action or the decision `id` of `table` is called by: the word the summary, or whoever added it, gave it first.
    fn thing(&self, table: &str, id: i64) -> String {
        words_of(&self.cell(table, "summary_text, text", id)).next().unwrap()
    }

    /// A day of the coming month, for something to be done.
    fn a_date(&mut self) -> String {
        format!("2026-12-{:02}", 1 + self.dice.below(31))
    }

    fn anything(&mut self, locks: bool) {
        let what = self.dice.below(if locks { ACTS + LOCKS } else { ACTS });
        match (what, self.finished()) {
            (0 | 1, _) => self.new_meeting(),
            (2..=5, other) => self.listen(other),
            (6 | 7, Some(id)) => self.on_a_sentence(&id),
            (8 | 9, Some(id)) => self.types_a_line(&id),
            (10, Some(id)) => self.on_a_line(&id),
            (11, Some(id)) => self.on_the_context(&id),
            (12, Some(id)) => self.on_a_document(&id),
            (13, Some(id)) => self.on_the_wording_of_an_action(&id),
            (14, Some(id)) => self.on_the_state_of_an_action(&id),
            (15, _) => self.asks_an_agent(),
            (16, Some(id)) => self.on_a_decision(&id),
            (17 | 18, Some(id)) => self.on_the_summary(&id),
            (19, Some(id)) => self.on_a_passage(&id),
            (20, Some(id)) => self.on_what_it_is_called(&id),
            (21, other) => self.on_the_trash(other),
            (22, Some(id)) => {
                let project = self.a_project().filter(|_| !self.dice.one_in(3));
                self.does(format_args!("to the project {project:?}"), &id);
                // Refused into a project of the archives.
                ignore(self.d.attach_meeting(&id, project));
            }
            (23, _) => match self.dice.below(6) {
                0 | 1 => self.purge(),
                2 => self.delete_a_project(),
                _ => {}
            },
            (24 | 25, _) => self.imports(locks),
            (26.., Some(id)) => {
                let on = self.is_open(&id);
                self.does(if on { "locks" } else { "unlocks" }, &id);
                // Refused in a confidential project.
                ignore(self.d.change_confidentiality(&id, on));
            }
            _ => {}
        }
    }

    fn new_meeting(&mut self) {
        let (d, title, said) = (self.d, self.word(), self.word());
        let (day, n) = (1 + self.dice.below(28), *self.made);
        let at = |hour| local_text(&format!("2026-11-{day:02}T{hour:02}:{:02}:{:02}Z", n / 60, n % 60));
        let id = meeting(d, &format!("Réunion {title}"), &[]);
        run(d, "UPDATE meetings SET started_at=?2, ended_at=?3 WHERE id=?1", &[&id, &at(8), &at(9)]);
        if let Some(p) = self.a_project().filter(|_| self.dice.one_in(2)) {
            ignore(d.attach_meeting(&id, Some(p)));
        }
        speak(d, &id, &said, 10 * n);
        let mut what = format!("{title} new: {said}");
        if self.dice.one_in(3) {
            let aside = self.word();
            let row = speak(d, &id, &aside, 10 * n + 5);
            run(d, "UPDATE segments SET private=1 WHERE id=?1", &[&row]);
            what += &format!(", aside {aside}");
            self.wrote.push(aside);
        }
        self.does(what, &id);
        self.kept.gave("title", &start_of(d, &id), &title);
        self.wrote.push(said);
    }

    /// A file a colleague sent is imported: a new one, or one that was imported before, here or elsewhere.
    fn imports(&mut self, locks: bool) {
        let d = self.d;
        let known = self.dice.pick(&self.kept.sent.iter().collect::<Vec<_>>()).filter(|_| self.dice.one_in(2)).cloned();
        let is_new = known.is_none();
        let file = known.unwrap_or_else(|| Sent { words: [(); 6].map(|()| self.word()), n: *self.made, day: 1 + self.dice.below(28) });
        let options = ImportOptions {
            project_id: self.a_project().filter(|_| self.dice.one_in(3)),
            confidential: locks && self.dice.one_in(4),
            ..Default::default()
        };
        // Refused into a project of the archives.
        let Ok(done) = import_file(d, "2026-11-30T18:00:00Z", &file.meeting(), &options) else { return };
        let id = &done.meeting_id;
        self.does(format_args!("imports {:?} into {:?}, confidential: {}", file.words, options.project_id, options.confidential), id);
        self.imported = file.words.to_vec();
        if is_new {
            let [title, said, typed, summary, ..] = file.words.clone();
            self.kept.gave("title", &start_of(d, id), &title);
            self.wrote.extend([said, typed, summary]);
            self.kept.sent.push(file);
        }
    }

    /// Whether what is written in the meeting `id` from now on has its own age: it was read before.
    fn is_followed(&self, id: &str) -> bool {
        self.d.with(|c| Ok(objects::by_local(c, Kind::Meeting, id).unwrap().is_some_and(|known| !known.state.is_unread()))).unwrap()
    }

    /// The user gives the `what` of `thing`, in the meeting `id`: it is `text`, after they saw that it `was` something else.
    fn gives(&mut self, id: &str, what: &str, thing: &str, was: &str, text: &str) {
        if self.is_followed(id) {
            let seen: BTreeSet<String> = words_of(was).chain(self.kept.files_say()).collect();
            let still_given = self.given_to_someone_else(thing);
            self.kept.leaves(what, thing, |word| !seen.contains(word) || still_given.contains(word));
        }
        self.kept.gave(what, thing, text);
    }

    /// The words of the action `thing` where a user gave it to someone else, or another date: an action is given whole, and
    /// may stay as they had it.
    fn given_to_someone_else(&self, thing: &str) -> BTreeSet<String> {
        let of = |db: &Db, what: &str| {
            column(db, &format!("SELECT {what} FROM actions WHERE coalesce(summary_text, text) || ' ' LIKE '{thing} %'"))
        };
        let by_hand = "iif(owner_edited, coalesce(owner, ''), '') || iif(due_edited_at IS NULL, '', due_edited_at || coalesce(due, ''))";
        let whose = of(self.d, by_hand);
        let elsewhere = self.others.iter().flat_map(|db| of(db, by_hand).into_iter().zip(of(db, "text")));
        elsewhere.filter(|(by_hand, _)| !whose.contains(by_hand)).flat_map(|(_, text)| words_of(&text).collect::<Vec<_>>()).collect()
    }

    /// The user goes on listening, stops, or listens again to `other`, which was over.
    fn listen(&mut self, other: Option<String>) {
        let id = match self.listened_to() {
            Some(id) if self.dice.one_in(3) => return self.stop_listening(&id),
            Some(id) => id,
            None => {
                let Some(id) = other else { return };
                self.d.reopen_meeting(&id).unwrap();
                id
            }
        };
        let word = self.word();
        speak(self.d, &id, &word, 10 * *self.made);
        self.does(format_args!("{word} heard"), &id);
        self.wrote.push(word);
    }

    fn stop_listening(&mut self, id: &str) {
        let d = self.d;
        let start = khairan_protocol::parse_rfc3339(&column(d, &format!("SELECT started_at FROM meetings WHERE id='{id}'"))[0]).unwrap();
        let minutes = i64::try_from(60 + self.dice.below(60)).unwrap();
        d.end_meeting(id, &khairan_protocol::iso8601(&start.checked_add(jiff::SignedDuration::from_mins(minutes)).unwrap())).unwrap();
        let mut what = "listened to".to_string();
        // It is heard once more from the recording, maybe otherwise.
        if let Some(s) = self.dice.pick(&self.sentences(id)).filter(|_| self.dice.one_in(2)) {
            let (was, now) = (self.cell("segments", "text", s), self.word());
            if d.set_segment_text(s, &now).unwrap() {
                what += &format!(", {was} is {now}");
                self.kept.heard(&was, &now);
                self.heard.push(was);
            }
        }
        d.set_ended_meeting_status(id, "done").unwrap();
        self.does(what, id);
    }

    fn on_a_sentence(&mut self, id: &str) {
        let Some(s) = self.dice.pick(&self.sentences(id)) else { return };
        let (d, text, first) = (self.d, self.cell("segments", "text", s), self.cell("segments", "original_text, text", s));
        match self.dice.below(8) {
            0 => {
                self.kept.taken_out.extend([text.clone(), first.clone()]);
                self.gone.extend([text.clone(), first.clone()]);
                // One deleted before the link comes back from whoever still has it, and so does one that was corrected
                // elsewhere without a word: when that was typed is only known once it is read.
                let heard = self.kept.first_heard(&first);
                let sql = format!("SELECT original_text FROM segments WHERE original_text IS NOT NULL AND text<>'{text}'");
                let is_corrected = |db: &&Db| column(db, &sql).iter().any(|other| self.kept.first_heard(other) == heard);
                let comes_back = !self.is_followed(id) || self.others.iter().any(is_corrected);
                self.cut = (!comes_back).then_some((heard, id.to_string()));
                self.does(format_args!("deletes the sentence {first}"), id);
                ignore(d.delete_segment(s).unwrap());
            }
            // Whatever the others make of it.
            1 => {
                self.kept.took_back("correction", &first);
                self.does(format_args!("the sentence {first} is an echo"), id);
                d.mark_echo(s).unwrap();
            }
            2 => {
                self.kept.took_back("correction", &first);
                self.does(format_args!("the sentence {first} is an aside"), id);
                run(d, "UPDATE segments SET private=1 WHERE id=?1", &[&s]);
            }
            3 if text != first => {
                self.kept.took_back("correction", &first);
                self.does(format_args!("the sentence {text} is {first} again"), id);
                ignore(d.edit_segment_text(s, None).unwrap());
            }
            _ => {
                let word = self.word();
                self.gives(id, "correction", &first, &text, &word);
                self.kept.cut.remove(&self.kept.first_heard(&first));
                self.does(format_args!("{word} is the sentence {text} ({first})"), id);
                ignore(d.edit_segment_text(s, Some(&word)).unwrap());
            }
        }
    }

    fn types_a_line(&mut self, id: &str) {
        let (d, word) = (self.d, self.word());
        let cited = match self.dice.below(5) {
            0 => self.dice.pick(&numbers(d, "SELECT id FROM memos ORDER BY id")).map(|n| format!("note/{n}")),
            1 => self.finished().map(|m| format!("meeting/{m}")),
            2 => self.dice.pick(&self.rows("actions", id)).map(|a| format!("action/{id}/{a}")),
            _ => None,
        };
        let text = cited.map_or_else(|| word.clone(), |cited| format!("{word} [voir](steno:{cited})"));
        // A few seconds only, for two lines to be of the same one.
        let ts = local_text(&format!("2026-11-01T08:31:0{}Z", self.dice.below(3)));
        let private = self.dice.one_in(6);
        let line = NewNote { meeting_id: id, text: &text, source: "user", kind: "text", at_s: Some(60.25), private, ts: Some(&ts) };
        ignore(d.insert_note(&line).unwrap());
        self.does(format_args!("{text} typed at {ts}{}", if private { ", private" } else { "" }), id);
        self.wrote.push(word);
    }

    fn on_a_line(&mut self, id: &str) {
        let Some(line) = self.dice.pick(&self.rows("notes", id)) else { return };
        let was = self.cell("notes", "text", line);
        self.gone.extend(words_of(&was));
        if self.dice.one_in(3) {
            self.does(format_args!("deletes the line {was}"), id);
            self.kept.taken_out.extend(words_of(&was));
            self.d.delete_note(line).unwrap();
        } else {
            let word = self.word();
            self.does(format_args!("{word} is the line {was}"), id);
            self.d.update_note(line, &word).unwrap();
            self.wrote.push(word);
        }
    }

    fn on_the_context(&mut self, id: &str) {
        let was = column(self.d, &format!("SELECT text FROM meeting_context WHERE meeting_id='{id}'")).concat();
        self.gone.extend(words_of(&was));
        let word = self.word();
        self.does(format_args!("{word} is the context {was}"), id);
        self.d.set_meeting_context(id, &word, None).unwrap();
        self.wrote.push(word);
    }

    fn on_a_document(&mut self, id: &str) {
        if let Some(doc) = self.dice.pick(&self.rows("context_files", id)).filter(|_| self.dice.one_in(3)) {
            let was = self.cell("context_files", "text", doc);
            self.does(format_args!("deletes the document {was}"), id);
            self.gone.extend(words_of(&was));
            ignore(self.d.delete_context_file(doc).unwrap());
        } else {
            let word = self.word();
            self.does(format_args!("{word} is a new document"), id);
            ignore(self.d.add_context_file(id, &format!("{word}md"), "md", 6, &word, false).unwrap());
            self.wrote.push(word);
        }
    }

    fn on_the_wording_of_an_action(&mut self, id: &str) {
        let d = self.d;
        let Some(a) = self.dice.pick(&self.rows("actions", id)).filter(|_| self.dice.one_in(2)) else {
            let word = self.word();
            self.does(format_args!("{word} is a new action"), id);
            ignore(d.add_action(id, Some("Camille"), &word, None).unwrap());
            return self.kept.gave("wording", &word, &word);
        };
        let (first, was) = (self.thing("actions", a), self.cell("actions", "text", a));
        match self.dice.below(5) {
            0 => {
                let word = self.word();
                // A summary written again keeps it.
                self.kept.gave("wording", &first, &was);
                self.does(format_args!("gives the action {first} to {word}"), id);
                ignore(d.update_action(a, None, Some(Some(&word)), None).unwrap());
            }
            1 => {
                let date = self.a_date();
                *self.made += 1;
                self.kept.gave("wording", &first, &was);
                self.does(format_args!("the action {first} is for {date}"), id);
                if d.update_action(a, None, None, Some(Some(&date))).unwrap() {
                    // Before any meeting: a summary may move it.
                    let set = format!("2026-10-01T{:02}:{:02}:{:02}Z", *self.made / 3600, *self.made / 60 % 60, *self.made % 60);
                    run(d, "UPDATE actions SET due_edited_at=?2 WHERE id=?1", &[&a, &set]);
                }
            }
            _ => {
                let word = self.word();
                self.gives(id, "wording", &first, &was, &word);
                self.does(format_args!("{word} is the action {first}"), id);
                ignore(d.update_action(a, Some(&word), None, None).unwrap());
            }
        }
    }

    fn on_the_state_of_an_action(&mut self, id: &str) {
        let d = self.d;
        if let Some(a) = self.dice.pick(&self.rows("removed_actions", id)).filter(|_| self.dice.one_in(2)) {
            let text = self.cell("removed_actions", "text", a);
            if count(d, &format!("removed_actions WHERE id={a} AND ({BY_HAND})")) == 1 {
                // Another one goes with the next summary that does not say it.
                self.kept.gave("wording", &self.thing("removed_actions", a), &text);
            }
            self.does(format_args!("restores the action {text}"), id);
            return d.restore_action(a).unwrap();
        }
        let Some(a) = self.dice.pick(&self.rows("actions", id)) else { return };
        let text = self.cell("actions", "text", a);
        if self.dice.one_in(3) {
            let first = self.thing("actions", a);
            self.kept.removed("wording", &first, &text);
            if !self.is_followed(id) {
                // It may come back from another computer, as it is there.
                let texts = self.others.iter().flat_map(|db| column(db, "SELECT text FROM actions"));
                let there: BTreeSet<String> = texts.flat_map(|text| words_of(&text).collect::<Vec<_>>()).collect();
                self.kept.leaves("wording", &first, |word| there.contains(word));
            }
            self.does(format_args!("removes the action {text}"), id);
            d.remove_action(a).unwrap();
        } else {
            let status = if self.cell("actions", "status", a) == "done" { "open" } else { "done" };
            self.does(format_args!("the action {text} is {status}"), id);
            d.set_action_status(a, status).unwrap();
        }
    }

    /// What an agent says of an action or of a project: it never reads a confidential one.
    fn asks_an_agent(&mut self) {
        let (d, word) = (self.d, self.word());
        let open = "SELECT a.id FROM actions a JOIN meetings m ON m.id = a.meeting_id \
                    WHERE m.confidential = 0 AND m.deleted_at IS NULL AND m.status = 'done' ORDER BY a.id";
        if let Some(a) = self.dice.pick(&numbers(d, open)).filter(|_| self.dice.one_in(2)) {
            ignore(d.set_action_check(a, Some((CheckStatus::InProgress, &word, None))).unwrap());
            let with_the_notes = self.dice.one_in(2);
            if with_the_notes {
                run(d, "UPDATE actions SET check_notes_rev=?2 WHERE id=?1", &[&a, &d.notes_rev().unwrap()]);
            }
            let (id, text) = (self.cell("actions", "meeting_id", a), self.cell("actions", "text", a));
            self.does(format_args!("{word} is said of the action {text}, with the notes: {with_the_notes}"), &id);
        } else if let Some(p) = self.dice.pick(&numbers(d, "SELECT id FROM projects WHERE confidential = 0 ORDER BY id")) {
            d.save_project_status(p, &word, None).unwrap();
            self.said = format!("{word} is the status of the project {p}");
        }
    }

    fn on_a_decision(&mut self, id: &str) {
        let Some(decision) = self.dice.pick(&self.rows("decisions", id)) else { return };
        let (first, word) = (self.thing("decisions", decision), self.word());
        self.gives(id, "wording", &first, &self.cell("decisions", "text", decision), &word);
        self.does(format_args!("{word} is the decision {first}"), id);
        ignore(self.d.update_decision(decision, &word).unwrap());
    }

    fn on_the_summary(&mut self, id: &str) {
        let (d, word) = (self.d, self.word());
        if self.dice.one_in(3) && d.edit_report(id, &word).unwrap().is_some() {
            self.does(format_args!("{word} is the summary, by hand"), id);
            return self.wrote.push(word);
        }
        *self.made += 2;
        let [decision, action] = [*self.made - 1, *self.made].map(super::word);
        let decisions: Vec<String> = self.says_again("decisions", "'Camille'", id, &decision).into_iter().map(|one| one.text).collect();
        let actions = self.says_again("actions", "coalesce(summary_owner, owner, 'Camille')", id, &action);
        let (is_open, carried_on) = (self.is_open(id), self.carries_on(id));
        let mut what = format!("{word} is the summary, {decisions:?} {actions:?} {carried_on:?}");
        write_summary(d, id, &word, (&decisions, &actions), carried_on.as_slice());
        let earlier = numbers(d, &format!("SELECT id FROM decisions WHERE meeting_id <> '{id}' ORDER BY id"));
        if let Some(earlier) = self.dice.pick(&earlier).filter(|_| self.dice.one_in(3)) {
            what += &format!(", {} is replaced", self.cell("decisions", "text", earlier));
            let by = decisions.last().unwrap().clone();
            d.set_replaced_decisions(id, &[ReplacedDecision { id: earlier, by }]).unwrap();
        }
        // What the agent read in the notes, once it wrote the summary.
        let notes = numbers(d, &format!("SELECT id FROM memos WHERE deleted_at IS NULL AND NOT {MEMO_CONFIDENTIAL} ORDER BY id"));
        if let Some(read) = self.dice.pick(&notes).filter(|_| self.dice.one_in(2) && is_open) {
            let quoted = text_of(d, read).1;
            what += &format!(", quoting {quoted}");
            let scope = RunScope { notes_rev: Some(d.notes_rev().unwrap()), ..Default::default() };
            let markdown = format!("{word}\n\n## {SECTION}\n\n{quoted}\n");
            ignore(d.save_correlation(id, &scope, &markdown, ("claude", None), &[]).unwrap());
        }
        self.does(what, id);
        self.wrote.push(word);
    }

    /// Some of what the last summary said in `table`, not always as it did, and one thing more, the word `new`.
    fn says_again(&mut self, table: &str, owner: &str, id: &str, new: &str) -> Vec<NewAction> {
        let sql = format!("SELECT {owner} || ': ' || coalesce(summary_text, text) FROM {table} WHERE meeting_id='{id}' ORDER BY id");
        let mut all = column(self.d, &sql);
        all.retain(|_| self.dice.one_in(2));
        all.push(format!("Camille: {new}{NEXT_TO_IT}{}", DAYS[0]));
        let mut says = |one: &String| {
            let (owner, text) = one.split_once(": ").unwrap();
            let owner = if owner.starts_with("Camille") { self.dice.pick(&["Camille", "Camille Martin"]).unwrap() } else { owner };
            let day = self.dice.pick(&DAYS).unwrap();
            let text = text.split_once(NEXT_TO_IT).map_or_else(|| text.to_string(), |(word, _)| format!("{word}{NEXT_TO_IT}{day}"));
            NewAction { owner: Some(owner.into()), text, due: self.dice.one_in(3).then(|| self.a_date()) }
        };
        all.iter().map(&mut says).collect()
    }

    /// An action of another meeting to which the summary of the meeting `id` gives another date: that of a confidential one
    /// changes nothing of the others.
    fn carries_on(&mut self, id: &str) -> Option<ContinuedAction> {
        let open = format!(
            "SELECT a.id FROM actions a JOIN meetings m ON m.id = a.meeting_id JOIN meetings this ON this.id = '{id}' \
             WHERE m.id <> this.id AND this.confidential = 0 AND m.confidential = 0 AND m.deleted_at IS NULL AND m.status = 'done' \
             AND a.status = 'open' ORDER BY a.id"
        );
        let action = self.dice.pick(&numbers(self.d, &open)).filter(|_| self.dice.one_in(3))?;
        Some(ContinuedAction { id: action, text: self.cell("actions", "text", action), due: self.a_date() })
    }

    fn on_a_passage(&mut self, id: &str) {
        let d = self.d;
        let Some(extract) = self.dice.pick(&self.rows("extracts", id)).filter(|_| self.dice.one_in(2)) else {
            let mut some = self.sentences(id);
            some.retain(|_| self.dice.one_in(2));
            let word = self.word();
            // Refused without a sentence, or in a confidential meeting.
            if d.create_extract(id, &some, Some(&word)).is_ok() {
                let moments: Vec<i64> = some.iter().map(|s| self.cell("segments", "CAST(t0 AS INTEGER)", *s).parse().unwrap()).collect();
                self.does(format_args!("{word} is a passage, {moments:?}"), id);
                self.kept.quoted.insert(word, (*moments.iter().min().unwrap(), *moments.iter().max().unwrap()));
            }
            return;
        };
        let title = self.cell("extracts", "title", extract);
        if self.dice.one_in(2) {
            self.does(format_args!("deletes the passage {title}"), id);
            ignore(d.delete_extract(extract).unwrap());
        } else {
            let word = self.word();
            self.does(format_args!("{word} is the passage {title}"), id);
            ignore(d.rename_extract(extract, Some(&word)).unwrap());
            self.kept.quoted.insert(word, self.kept.quoted[&title]);
        }
    }

    fn on_what_it_is_called(&mut self, id: &str) {
        let (d, word) = (self.d, self.word());
        match self.dice.below(4) {
            0 => {
                self.does(format_args!("{word} is the title"), id);
                let was = column(d, &format!("SELECT title FROM meetings WHERE id='{id}'")).concat();
                self.gives(id, "title", &start_of(d, id), &was, &word);
                d.rename_meeting(id, &format!("Réunion {word}")).unwrap();
            }
            1 => {
                self.does(format_args!("{word} speaks"), id);
                d.rename_speaker(id, "Eux-1", &word).unwrap();
            }
            2 => {
                self.does(format_args!("{word} is there"), id);
                let there = |name: String| Participant { name, email: None, source: "manual".into() };
                d.set_participants(id, &[there("Camille".into()), there(word)]).unwrap();
            }
            _ => {
                let tags: Vec<String> = ["Un", "Deux", "Trois"].iter().filter(|_| self.dice.one_in(2)).map(|t| (*t).into()).collect();
                self.does(format_args!("tags {tags:?}"), id);
                ignore(d.set_meeting_tags(id, &tags).unwrap());
            }
        }
    }

    /// The meeting `id` is about to be deleted for good.
    fn erases(&mut self, id: &str) {
        self.gone.extend(words(self.d, Some(id)).into_iter().map(|(word, _)| word));
        self.deleted.extend(name_of(self.d, Kind::Meeting, id).map(|uid| (Kind::Meeting, uid)));
    }

    /// Something of the trash comes back, or goes for good; else `other` goes there.
    fn on_the_trash(&mut self, other: Option<String>) {
        let d = self.d;
        let thrown_away = column(d, "SELECT id FROM meetings WHERE deleted_at IS NOT NULL ORDER BY id");
        match (self.one_of(&thrown_away).filter(|_| self.dice.one_in(2)), other) {
            (Some(id), _) if self.dice.one_in(2) => {
                self.does("restores", &id);
                ignore(d.restore_meetings(&[id]).unwrap());
            }
            (Some(id), _) => {
                self.does("erases", &id);
                self.erases(&id);
                ignore(d.delete_trashed_meetings(FromTrash::One(&id)).unwrap());
            }
            (None, Some(id)) => {
                self.does("throws away", &id);
                ignore(d.trash_meeting(&id).unwrap());
            }
            (None, None) => {}
        }
    }

    /// The retention deletes the transcripts of the oldest meetings.
    fn purge(&mut self) {
        let (d, before) = (self.d, local_text("2026-11-05T00:00:00Z"));
        self.said = "purges the transcripts of".into();
        for id in column(d, &format!("SELECT id FROM meetings WHERE unixepoch(started_at) < unixepoch('{before}') ORDER BY id")) {
            let said = format!("SELECT coalesce(text, '') || ' ' || coalesce(original_text, '') FROM segments WHERE meeting_id='{id}'");
            let said = column(d, &said);
            if !said.is_empty() {
                self.said += &format!(" {}", name_of(d, Kind::Meeting, &id).unwrap_or_else(|| id.clone()));
                self.gone.extend(said.iter().flat_map(|text| words_of(text)));
                self.kept.purged.insert(start_of(d, &id));
            }
        }
        ignore(d.purge_transcripts_before(&before).unwrap());
    }

    /// Deletes a project with its meetings.
    fn delete_a_project(&mut self) {
        let (d, Some(p)) = (self.d, self.a_project()) else { return };
        let of_it = format!("SELECT id FROM meetings WHERE project_id={p} AND deleted_at IS NULL");
        // Refused while one is listened to.
        if !column(d, &format!("{of_it} AND status = 'live'")).is_empty() {
            return;
        }
        let meetings = column(d, &of_it);
        self.said = format!("deletes the project {:?} with {} meetings", name_of(d, Kind::Project, p), meetings.len());
        meetings.iter().for_each(|id| self.erases(id));
        self.gone.extend(all_of_a_project(d, p));
        self.deleted.extend(name_of(d, Kind::Project, p).map(|uid| (Kind::Project, uid)));
        ignore(d.delete_project(p, true).unwrap());
    }
}
