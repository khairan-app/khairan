#![cfg(test)]
//! What has to stay of the meetings of the random games, and what may not come back.

use super::super::meetings::is_busy_sql;
use super::super::testing::{Device, column};
use super::super::{notepad, objects};
use super::{name_of, words_of};
use crate::db::Db;
use crate::device_sync::state::{Kind, SECRET};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// The title of a chapter written with the summary `word`, by its number: it stays when the user writes the summary anew, and
/// is no word that has to go then.
pub(super) fn chapter_of(word: &str) -> String {
    format!("{CHAPTER}{}", word.trim_start_matches("mot").trim_end_matches('.'))
}

const CHAPTER: &str = "Chapitre ";

/// When the meeting `id` started. No other one did at that second, but for what a copy of it became: that is what it is
/// known by on every computer, named or not.
pub(super) fn start_of(db: &Db, id: &str) -> String {
    column(db, &format!("SELECT unixepoch(started_at) FROM meetings WHERE id='{id}'")).remove(0)
}

/// The meeting number `n` of a colleague, who sent its file: its words are its title's, what was said, typed and summed
/// up, what was decided and what is to be done.
#[derive(Clone)]
pub(super) struct Sent {
    pub n: u32,
    pub day: u64,
    pub words: [String; 6],
}

impl Sent {
    pub(super) fn meeting(&self) -> Value {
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
            "chapters": [{ "segment": 0, "title": chapter_of(summary) }],
        })
    }
}

/// What users did to the meetings, and the computers that heard of it: one that was deleted comes back for something that
/// whoever deleted it had not seen, and for nothing else.
#[derive(Default)]
pub(super) struct Deeds {
    made: u32,
    /// What was done to each meeting, by when it started.
    on: BTreeMap<String, BTreeSet<u32>>,
    /// What each computer heard of: what was done there, or on the others by the time it read them.
    heard: BTreeMap<usize, BTreeSet<u32>>,
    /// What only the computer where it was done knows of.
    apart: BTreeSet<u32>,
    /// What the copies of a database hold, by their path.
    copies: BTreeMap<PathBuf, BTreeSet<u32>>,
    erased: Vec<Erased>,
}

/// The deletion of a meeting for good.
struct Erased {
    /// The name of the meeting, and when it started.
    uid: String,
    start: String,
    /// Which deed it was, and those its computer had heard of.
    deed: u32,
    seen: BTreeSet<u32>,
}

impl Deeds {
    /// The user of the computer `at` does something to the meeting that started then, that no other one hears of when it is
    /// `apart`.
    pub(super) fn done(&mut self, at: usize, start: &str, apart: bool) {
        self.made += 1;
        self.on.entry(start.into()).or_default().insert(self.made);
        self.heard.entry(at).or_default().insert(self.made);
        if apart {
            self.apart.insert(self.made);
        }
    }

    /// The user of the computer `at` deletes the meeting named `uid`, that started then.
    pub(super) fn erased(&mut self, at: usize, uid: &str, start: &str) {
        self.done(at, start, false);
        self.erased.push(Erased { uid: uid.into(), start: start.into(), deed: self.made, seen: self.heard[&at].clone() });
    }

    /// The computer `to` heard of all the computer `from` knows, but for the meetings of which nothing is said (`silent`).
    pub(super) fn hears(&mut self, to: usize, from: usize, silent: &BTreeSet<String>) {
        let silent: BTreeSet<u32> = silent.iter().filter_map(|start| self.on.get(start)).flatten().copied().collect();
        let known = self.heard.get(&from).cloned().unwrap_or_default();
        self.heard.entry(to).or_default().extend(known.difference(&silent).filter(|deed| !self.apart.contains(deed)));
    }

    /// The database of the computer `at` was copied.
    pub(super) fn copied(&mut self, at: usize, copy: &Path) {
        self.copies.insert(copy.into(), self.heard.get(&at).cloned().unwrap_or_default());
    }

    /// The computer `to` holds what is in `copy`. What no other one heard of was not done.
    pub(super) fn put_back(&mut self, to: usize, copy: &Path) {
        self.heard.insert(to, self.copies[copy].clone());
        self.erased.retain(|end| self.heard.values().any(|heard| heard.contains(&end.deed)));
    }

    /// The meetings that are there though whoever deleted them had seen all that was done to them. One that holds a line that
    /// never left stays for it, and one that a user locked, with its project or not, where nobody had heard it was deleted.
    fn undone(&self, dbs: &[Db]) -> Vec<String> {
        let is_there = |db: &Db, uid: &str| {
            let known = db.with(|c| Ok(objects::by_uid(c, Kind::Meeting, uid).unwrap())).unwrap();
            let Some((state, id)) = known.filter(|known| known.here).and_then(|known| Some((known.state, known.local_id?))) else {
                return false;
            };
            let is_locked = state.is_not_to_come() && state.f.get(SECRET).is_some_and(|f| !f.s.only_follows());
            !is_locked && !db.with(|c| notepad::holds_a_line_back(c, &id)).unwrap()
        };
        let had_seen_all = |end: &&Erased| self.on[&end.start].is_subset(&end.seen);
        let undone = self.erased.iter().filter(had_seen_all).filter(|end| dbs.iter().any(|db| is_there(db, &end.uid)));
        undone.map(|end| format!("the meeting {} of {}", end.uid, end.start)).collect()
    }
}

/// The meetings of which `d` says nothing now, by when they started: what is confidential, not finished or was never told.
/// Nor does it take in what the others say of the first two.
pub(super) fn silent_on(d: &Device) -> BTreeSet<String> {
    let busy = is_busy_sql("m.id");
    let mut silent: BTreeSet<String> =
        column(d, &format!("SELECT unixepoch(m.started_at) FROM meetings m WHERE m.confidential <> 0 OR {busy}")).into_iter().collect();
    let is_untold = |id: &&String| {
        let known = d.with(|c| Ok(objects::by_local(c, Kind::Meeting, id).unwrap())).unwrap();
        known.is_none_or(|known| known.state.f.is_empty())
    };
    silent.extend(column(d, "SELECT id FROM meetings").iter().filter(is_untold).map(|id| start_of(d, id)));
    silent
}

/// Something of the summary of a meeting that quotes a sentence, or did: an action, a decision, or its chapters.
struct Quote {
    /// For the chapters, the title those of the summary they are shown with have.
    called: String,
    /// The title of a chapter.
    title: String,
    /// Its meeting, and when that one started.
    meeting: String,
    start: String,
    /// As it is heard now, if there still is one that the user sees.
    sentence: Option<String>,
}

impl Quote {
    fn is_a_chapter(&self) -> bool {
        self.called.starts_with(CHAPTER)
    }
}

/// Those of the meetings of `db`.
fn quotes(db: &Db) -> Vec<Quote> {
    let sql = "SELECT q.called || '|' || q.title || '|' || m.id || '|' || unixepoch(m.started_at) || '|' || \
               coalesce(s.original_text, s.text, '') FROM ( \
               SELECT coalesce(a.summary_text, a.text) AS called, '' AS title, a.meeting_id, x.segment_id FROM actions a \
               LEFT JOIN action_sources x ON x.action_id = a.id \
               UNION ALL SELECT coalesce(d.summary_text, d.text), '', d.meeting_id, x.segment_id FROM decisions d \
               LEFT JOIN decision_sources x ON x.decision_id = d.id \
               UNION ALL SELECT 'chapters ' || substr(r.markdown, 1, 12), coalesce(c.title, ''), r.meeting_id, c.segment_id \
               FROM reports r LEFT JOIN chapters c ON c.meeting_id = r.meeting_id WHERE r.markdown <> '') q \
               JOIN meetings m ON m.id = q.meeting_id \
               LEFT JOIN segments s ON s.id = q.segment_id AND s.private = 0 AND s.is_echo = 0";
    let quote = |row: String| {
        let [called, title, meeting, start, sentence]: [&str; 5] = row.split('|').collect::<Vec<_>>().try_into().unwrap();
        let word = words_of(called).next().unwrap_or_default();
        Quote {
            called: if called.starts_with("chapters ") { chapter_of(&word) } else { word },
            title: title.into(),
            meeting: meeting.into(),
            start: start.into(),
            sentence: words_of(sentence).next(),
        }
    };
    column(db, sql).into_iter().map(quote).collect()
}

/// What has to stay of the meetings, beyond the texts [`super::World`] knows of.
#[derive(Default)]
pub(crate) struct Meetings {
    /// The users do most things to the same meeting, to its sentences and to what quotes them.
    pub(super) on_one: bool,
    pub(super) deeds: Deeds,
    /// The files that were imported, on one computer or more.
    pub(super) sent: Vec<Sent>,
    /// The words given to one thing (the title of a meeting, the correction of a sentence): one of them stays.
    given: BTreeMap<String, BTreeSet<String>>,
    /// The words that a user replaced, having seen them: nothing says that they stay.
    replaced: BTreeMap<String, BTreeSet<String>>,
    /// What the things that were removed were called then: that is kept with them, and stays instead of the name another
    /// user gave, when the one who removed them had not seen it.
    removed: BTreeMap<String, BTreeSet<String>>,
    /// The things of which nothing has to stay.
    let_go: BTreeSet<String>,
    /// What the sentences that were heard again are heard as, and the passages renamed called, and what they were first.
    pub(super) first: BTreeMap<String, String>,
    /// The first and the last moment of what each passage quotes, by its title.
    pub(super) quoted: BTreeMap<String, (i64, i64)>,
    /// When the meeting of each passage started, by its first title.
    pub(super) passages: BTreeMap<String, String>,
    /// The sentences that each action, each decision and the chapters of each summary were drawn from, as they were first
    /// heard. Of a summary its user wrote, nothing is known: the chapters are still those of the one before.
    drawn_from: BTreeMap<String, BTreeSet<String>>,
    /// Those that quoted nothing somewhere: an action its user typed, what a summary says when nobody is to be heard. A later
    /// summary that said from where may be gone, or never come.
    drawn_from_nothing: BTreeSet<String>,
    /// The sentences that were deleted or hidden on a computer, and the meetings that were confidential or without their
    /// transcript on one, by when they started: what quoted them may quote nothing any more.
    withheld: BTreeSet<String>,
    /// When the meetings started whose transcript the retention of a computer deleted: the others still have it.
    pub(super) purged: BTreeSet<String>,
    /// The words of the sentences and of the lines that were deleted.
    pub(super) taken_out: BTreeSet<String>,
    /// The sentences that were deleted and that nobody corrected since, as they were first heard, and the passages that were
    /// deleted and that nobody renamed since, as they were first called: on which computer, and in which meeting of it.
    pub(super) cut: BTreeMap<String, (usize, String)>,
}

impl Meetings {
    /// `on_one`: the users do most things to the same meeting.
    pub(crate) fn of(on_one: bool) -> Meetings {
        Meetings { on_one, ..Meetings::default() }
    }

    fn named(&self, what: &str, thing: &str) -> String {
        format!("the {what} of {}", self.first.get(thing).map_or(thing, String::as_str))
    }

    /// The `what` of `thing`, called by its first word, is `text` now.
    pub(super) fn gave(&mut self, what: &str, thing: &str, text: &str) {
        self.given.entry(self.named(what, thing)).or_default().extend(words_of(text));
    }

    /// Of the words given as the `what` of `thing`, nothing but those that are `left` has to stay.
    pub(super) fn leaves(&mut self, what: &str, thing: &str, left: impl Fn(&String) -> bool) {
        let thing = self.named(what, thing);
        if let Some(words) = self.given.get_mut(&thing) {
            let (stay, mut gone) = std::mem::take(words).into_iter().partition(|word| left(word));
            *words = stay;
            self.replaced.entry(thing).or_default().append(&mut gone);
        }
    }

    /// What the files say, imported on a computer or another: once a user changed it, that does not count any more.
    pub(super) fn files_say(&self) -> impl Iterator<Item = String> {
        self.sent.iter().flat_map(|file| file.words.clone())
    }

    /// The `what` of `thing` is `text` as it is removed: its user does not need that any more.
    pub(super) fn removed(&mut self, what: &str, thing: &str, text: &str) {
        let words: BTreeSet<String> = words_of(text).collect();
        self.leaves(what, thing, |word| !words.contains(word));
        self.removed.entry(self.named(what, thing)).or_default().extend(words);
    }

    /// Nothing has to stay of what was given as the `what` of `thing`.
    pub(super) fn took_back(&mut self, what: &str, thing: &str) {
        self.let_go.insert(self.named(what, thing));
    }

    /// What the sentence heard as `heard` was first heard as.
    pub(super) fn first_heard(&self, heard: &str) -> String {
        self.first.get(heard).map_or(heard, String::as_str).to_string()
    }

    /// What was deleted and is there again: a sentence or a passage, in its meeting on the computer where it was deleted, or a
    /// whole meeting.
    pub(crate) fn came_back(&self, dbs: &[Db]) -> Vec<String> {
        let is_shown = |(first, (at, id)): &(&String, &(usize, String))| {
            let shown = "SELECT coalesce(original_text, text) AS called, meeting_id FROM segments WHERE private = 0 AND is_echo = 0 \
                         UNION ALL SELECT title, meeting_id FROM extracts";
            let shown = column(&dbs[*at], &format!("SELECT called FROM ({shown}) WHERE meeting_id = '{id}'"));
            shown.iter().any(|called| self.first_heard(called) == **first)
        };
        let parts = self.cut.iter().filter(is_shown).map(|(first, (at, _))| format!("{first} on {at}"));
        parts.chain(self.deeds.undone(dbs)).collect()
    }

    /// The meetings that started then are confidential on a computer, or their transcript was deleted there: nothing has to
    /// stay of what quotes it.
    pub(super) fn lose_what_quotes(&mut self, starts: &[String]) {
        let lost = self.passages.iter().filter(|(_, start)| starts.contains(*start)).map(|(first, _)| self.named("passage", first));
        self.let_go.extend(lost.collect::<Vec<_>>());
        self.withheld.extend(starts.iter().cloned());
    }

    /// Nor of what quotes `sentence`, that is deleted or hidden on a computer.
    pub(super) fn withholds(&mut self, sentence: &str) {
        self.withheld.insert(self.first_heard(sentence));
    }

    /// The `summary` of the meeting `id` of `db` was just written: what it says is drawn from the sentences it quotes.
    pub(super) fn drew(&mut self, db: &Db, id: &str, summary: &str) {
        // The user may have written another one, that stays when the file is imported again.
        let is_new = |quote: &Quote| quote.meeting == id && (!quote.is_a_chapter() || quote.called == chapter_of(summary));
        for quote in quotes(db).into_iter().filter(is_new) {
            if quote.sentence.is_none() {
                self.quotes_nothing(&quote.called);
            }
            let sentence = quote.sentence.map(|sentence| self.first_heard(&sentence));
            self.drawn_from.entry(quote.called).or_default().extend(sentence);
        }
    }

    /// What is `called` so quotes no sentence, and never did.
    pub(super) fn quotes_nothing(&mut self, called: &str) {
        self.drawn_from_nothing.insert(called.into());
    }

    /// Whether what quotes something has to go on doing so, as far as its meeting goes: what a file says itself does not,
    /// for it is as old as the file each time it is imported.
    fn is_to_be_whole(&self, quote: &Quote) -> bool {
        let is_of = |file: &Sent| quote.called == chapter_of(&file.words[3]) || file.words[4..].contains(&quote.called);
        !self.withheld.contains(&quote.start) && !self.drawn_from_nothing.contains(&quote.called) && !self.sent.iter().any(is_of)
    }

    /// What quotes nothing on `db`, where all the sentences it was drawn from are still to be seen.
    pub(crate) fn quote_nothing(&self, db: &Db) -> Vec<String> {
        let shows_them_all = |quote: &Quote| {
            let Some(all) = self.drawn_from.get(&quote.called) else { return false };
            let shown = format!(
                "SELECT coalesce(original_text, text) FROM segments WHERE meeting_id = '{}' AND private = 0 AND is_echo = 0",
                quote.meeting
            );
            let shown: BTreeSet<String> = column(db, &shown).iter().map(|text| self.first_heard(text)).collect();
            all.is_subset(&shown) && all.is_disjoint(&self.withheld)
        };
        let is_wrong = |quote: &Quote| quote.sentence.is_none() && self.is_to_be_whole(quote) && shows_them_all(quote);
        quotes(db).into_iter().filter(is_wrong).map(|quote| quote.called).collect()
    }

    /// The sentence `was` is heard as `now`: one of the two stays.
    pub(super) fn heard(&mut self, was: &str, now: &str) {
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

    /// A database was put back to an older copy: the words that are `left`, those that are `waiting` on a computer until their
    /// meeting is finished there, and those a user worded ([`worded_by_hand`]).
    pub(super) fn put_back(&mut self, left: &BTreeSet<String>, waiting: &BTreeSet<String>, by_hand: &BTreeSet<String>) {
        // Where the text that replaced others is gone, one of those that are left, or that wait, is the last one again.
        for (thing, words) in self.given.iter_mut().filter(|(_, words)| !words.is_subset(left)) {
            let replaced = self.replaced.get(thing).into_iter().flatten();
            words.extend(replaced.filter(|word| left.contains(*word) || waiting.contains(*word)).cloned());
        }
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

    /// The chapters that `db` shows with another summary than theirs, which has its own. One that its user wrote has those of
    /// the one before, and one whose sentences are gone somewhere, or that never had any, leaves those there are.
    pub(crate) fn mix_up(&self, db: &Db) -> Vec<String> {
        let is_whole = |all: &BTreeSet<String>| all.is_disjoint(&self.withheld);
        let has_its_own = |quote: &Quote| self.drawn_from.get(&quote.called).is_some_and(is_whole) && self.is_to_be_whole(quote);
        let is_of_another = |quote: &Quote| quote.is_a_chapter() && quote.sentence.is_some() && quote.title != quote.called;
        let mixed_up = quotes(db).into_iter().filter(|quote| is_of_another(quote) && has_its_own(quote));
        mixed_up.map(|quote| format!("{} with {}", quote.title, quote.called)).collect()
    }

    /// What `d` shows as quoting something else than what it was made of: a passage, another moment; what a summary says,
    /// another sentence.
    pub(crate) fn quote_another(&self, d: &Db) -> Vec<String> {
        let sql = "SELECT e.title || ' ' || CAST(s.t0 AS INTEGER) FROM extracts e JOIN extract_segments x ON x.extract_id = e.id \
                   JOIN segments s ON s.id = x.segment_id";
        let is_wrong = |row: &String| {
            let (title, at) = row.rsplit_once(' ').unwrap();
            let (from, to) = self.quoted[title];
            !(from..=to).contains(&at.parse().unwrap())
        };
        let passages = column(d, sql).into_iter().filter(is_wrong);
        let is_another = |quote: &Quote| {
            // Chapters are those of the summary they were written with.
            let drawn_from = self.drawn_from.get(if quote.is_a_chapter() { &quote.title } else { &quote.called });
            drawn_from.zip(quote.sentence.as_ref()).is_some_and(|(all, sentence)| !all.contains(&self.first_heard(sentence)))
        };
        let drawn = quotes(d).into_iter().filter(is_another).map(|quote| format!("{} {}: {:?}", quote.called, quote.title, quote.sentence));
        passages.chain(drawn).collect()
    }

    /// The names of the meetings of `d` whose transcript the retention of a computer deleted.
    pub(crate) fn purged(&self, d: &Device) -> BTreeSet<String> {
        let ids = column(d, "SELECT id FROM meetings");
        ids.iter().filter(|id| self.purged.contains(&start_of(d, id))).filter_map(|id| name_of(d, Kind::Meeting, id)).collect()
    }
}
