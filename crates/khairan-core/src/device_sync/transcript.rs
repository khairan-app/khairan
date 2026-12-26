//! The sentences of a meeting, as its devices exchange them. No database, no network.
//!
//! The transcript is one value; what the user changes in a sentence has its own ([`Fix`]). Two devices
//! may give the transcript a new value at the same time (a meeting resumed on one, a sentence deleted on
//! the other): the sentences of both stay ([`union`]), but those that were taken out.
//!
//! A private sentence is never exchanged, nor anything that would tell of it: each device remembers the
//! sentences that were ([`Told`]), and only says of those that they are gone.

use super::value::hex_prefix;
use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;

/// What names a sentence, whatever its number ([`Sentence::print`]): the first digits of a SHA-256.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct Print(u32);

impl Print {
    pub(crate) fn of(what: &str) -> Print {
        Print::parse(&hex_prefix(what.as_bytes(), 4)).unwrap_or(Print(0))
    }

    /// Eight lowercase hexadecimal digits.
    pub(crate) fn parse(s: &str) -> Option<Print> {
        let digits = s.len() == 8 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
        if digits { u32::from_str_radix(s, 16).ok().map(Print) } else { None }
    }
}

impl fmt::Display for Print {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:08x}", self.0)
    }
}

/// A sentence, as what is said of it names it: by its number, and by what tells it from the others. Another that took its
/// number, or that had it on another device, is not the one that is quoted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct Quoted {
    pub seq: i64,
    pub of: Print,
}

impl Quoted {
    pub(crate) fn to_value(self) -> Value {
        json!({"seq": self.seq, "of": self.of.to_string()})
    }

    /// The sentence `value` names, whatever else it says.
    pub(crate) fn from_value(value: &Value) -> Option<Quoted> {
        Some(Quoted { seq: value.get("seq")?.as_i64()?, of: Print::parse(value.get("of")?.as_str()?)? })
    }
}

/// A sentence, with the text it was transcribed with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Sentence {
    pub seq: i64,
    /// When it was said (UTC, to the second).
    pub ts: String,
    /// Where it starts and ends in the recording, in milliseconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<i64>,
    pub channel: String,
    pub speaker: String,
    pub text: String,
}

impl Sentence {
    /// The digits that name it: of when it was said, and of which side of the call, as [`Sentence::identity`]. One that has
    /// no moment of its own is named after its number and what was transcribed.
    pub(crate) fn print(&self) -> Print {
        match self.moment() {
            Some((start, end)) => Print::of(&format!("{}\n{start}\n{end}\n{}", self.ts, self.channel)),
            None => Print::of(&format!("{}\n{}", self.seq, self.text)),
        }
    }

    /// Where it starts and ends in the recording, when that is a moment of its own: in a text that was imported, several
    /// sentences may be at one, that lasts nothing.
    fn moment(&self) -> Option<(i64, i64)> {
        self.start.zip(self.end).filter(|(start, end)| end > start)
    }

    /// Its number, when that is what names it, having no moment of its own.
    pub(crate) fn number(&self) -> Option<i64> {
        self.moment().is_none().then_some(self.seq)
    }

    /// What tells it from the others whatever its number: when it was said, and by which side of the call. One device may
    /// understand it otherwise. Without a moment of its own, only its text tells.
    pub(crate) fn identity(&self) -> (&str, Option<i64>, Option<i64>, &str, Option<&str>) {
        (&self.ts, self.start, self.end, &self.channel, self.number().map(|_| self.text.as_str()))
    }
}

/// The value of a transcript: none without a sentence.
pub(crate) fn to_value(sentences: &[Sentence]) -> Value {
    if sentences.is_empty() { Value::Null } else { serde_json::to_value(sentences).unwrap_or_default() }
}

/// The sentences `value` holds, in the order of their numbers; none when it is not a transcript.
pub(crate) fn from_value(value: &Value) -> Vec<Sentence> {
    let mut sentences: Vec<Sentence> =
        value.as_array().map(|all| all.iter().filter_map(|s| Sentence::deserialize(s).ok()).collect()).unwrap_or_default();
    sentences.sort_by_key(|s| s.seq);
    sentences.dedup_by_key(|s| s.seq);
    sentences
}

/// What the user changed in a sentence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Fix {
    /// Its text, corrected.
    Text(String),
    /// It became an aside or an echo after it was exchanged: the others hide it too.
    Gone,
    /// It was deleted.
    Cut,
}

impl Fix {
    pub(crate) fn to_value(&self) -> Value {
        match self {
            Fix::Text(text) => json!({"text": text}),
            Fix::Gone => json!({"gone": true}),
            Fix::Cut => json!({"cut": true}),
        }
    }

    pub(crate) fn from_value(value: &Value) -> Option<Fix> {
        let is = |key: &str| value.get(key).and_then(Value::as_bool) == Some(true);
        match value.get("text").and_then(Value::as_str) {
            Some(text) => Some(Fix::Text(text.to_string())),
            None if is("gone") => Some(Fix::Gone),
            None if is("cut") => Some(Fix::Cut),
            None => None,
        }
    }

    /// Whether the sentence is no longer to be seen.
    pub(crate) fn withdraws(&self) -> bool {
        matches!(self, Fix::Gone | Fix::Cut)
    }
}

/// The sentences of `stays`, and those of `goes`, the transcript another device gave without knowing it,
/// that it does not have. One whose number is taken goes after all the others: whoever merges the same
/// two finds the same.
pub(crate) fn union(stays: Vec<Sentence>, goes: Vec<Sentence>) -> Vec<Sentence> {
    let by_seq: HashMap<i64, usize> = stays.iter().enumerate().map(|(i, s)| (s.seq, i)).collect();
    let mut found = BTreeSet::new();
    let mut others = Vec::new();
    for g in goes {
        match by_seq.get(&g.seq) {
            Some(&i) if stays[i].identity() == g.identity() => {
                found.insert(i);
            }
            _ => others.push(g),
        }
    }
    // The same sentence under another number: what an earlier union gave it. Two alike are two.
    let mut alike: HashMap<_, Vec<usize>> = HashMap::new();
    for (i, s) in stays.iter().enumerate().rev().filter(|(i, _)| !found.contains(i)) {
        alike.entry(s.identity()).or_default().push(i);
    }
    let known: Vec<bool> = others.iter().map(|g| alike.get_mut(&g.identity()).is_some_and(|same| same.pop().is_some())).collect();
    let others: Vec<Sentence> = others.into_iter().zip(known).filter(|(_, known)| !known).map(|(s, _)| s).collect();

    let mut all = stays;
    let mut taken: BTreeSet<i64> = all.iter().map(|s| s.seq).collect();
    let mut last = all.iter().chain(&others).map(|s| s.seq).max().unwrap_or(0);
    for mut s in others {
        if !taken.insert(s.seq) {
            last += 1;
            s.seq = last;
            taken.insert(last);
        }
        all.push(s);
    }
    all.sort_by_key(|s| s.seq);
    all
}

/// The sentences of a meeting that were exchanged: those its transcript has, and those that went since. One that is named
/// after its number ([`Sentence::number`]) with that. Kept here, never sent.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Told(BTreeMap<Print, Option<i64>>);

impl Told {
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn insert(&mut self, of: Print, number: Option<i64>) {
        self.0.insert(of, number);
    }

    pub(crate) fn has(&self, of: Print) -> bool {
        self.0.contains_key(&of)
    }

    /// Adds those of `other`. Whether one of them was not there.
    pub(crate) fn join(&mut self, other: Told) -> bool {
        let before = self.0.len();
        self.0.extend(other.0);
        self.0.len() > before
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = (Print, Option<i64>)> + '_ {
        self.0.iter().map(|(&of, &number)| (of, number))
    }
}

impl FromIterator<(Print, Option<i64>)> for Told {
    fn from_iter<I: IntoIterator<Item = (Print, Option<i64>)>>(sentences: I) -> Told {
        Told(sentences.into_iter().collect())
    }
}

/// `<8 digits for each sentence>`, then `;3:<8 digits for each>` for each run of numbers that follow each other. A
/// transcript of 500 sentences takes 4 KB.
impl Serialize for Told {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut out = String::with_capacity(self.0.len() * 8);
        let mut next = None;
        for (number, of) in self.iter().map(|(of, number)| (number, of)).collect::<BTreeSet<_>>() {
            if let Some(number) = number.filter(|_| number != next) {
                out.push_str(&format!(";{number}:"));
            }
            out.push_str(&of.to_string());
            next = number.and_then(|number| number.checked_add(1));
        }
        s.serialize_str(&out)
    }
}

impl<'de> Deserialize<'de> for Told {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Told, D::Error> {
        let text = std::borrow::Cow::<'de, str>::deserialize(d)?;
        let wrong = || D::Error::custom("not a list of sentences");
        let mut told = BTreeMap::new();
        for run in text.split(';') {
            let (first, prints) = match run.split_once(':') {
                Some((first, prints)) => (Some(first.parse::<i64>().map_err(D::Error::custom)?), prints),
                None => (None, run),
            };
            for (i, print) in (0..).zip(prints.as_bytes().chunks(8)) {
                let print = std::str::from_utf8(print).ok().and_then(Print::parse).ok_or_else(wrong)?;
                told.insert(print, first.and_then(|first| first.checked_add(i)));
            }
        }
        Ok(Told(told))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The sentence `seq`, said `start` seconds after the start.
    fn said(seq: i64, start: i64, text: &str) -> Sentence {
        Sentence {
            seq,
            ts: format!("2026-12-01T08:30:{:02}Z", start % 60),
            start: Some(start * 1_000),
            end: Some(start * 1_000 + 800),
            channel: "them".into(),
            speaker: "Eux-1".into(),
            text: text.into(),
        }
    }

    /// One without its time, as some imported transcripts have.
    fn untimed(seq: i64, text: &str) -> Sentence {
        Sentence { start: None, end: None, ..said(seq, 0, text) }
    }

    fn texts(sentences: &[Sentence]) -> Vec<(i64, &str)> {
        sentences.iter().map(|s| (s.seq, s.text.as_str())).collect()
    }

    #[test]
    fn a_transcript_reads_back_as_it_was_written() {
        let all = vec![said(1, 0, "Bonjour Camille."), untimed(2, "On commence.")];
        let value = to_value(&all);
        assert_eq!(from_value(&value), all);
        assert_eq!(
            value[1],
            json!({"seq": 2, "ts": "2026-12-01T08:30:00Z", "channel": "them", "speaker": "Eux-1", "text": "On commence."})
        );
        assert_eq!(to_value(&[]), Value::Null);
        assert_eq!(from_value(&json!("autre chose")), []);
        // Out of order, or twice under a number: one of each, in order.
        let messy = json!([value[1], value[0], value[1]]);
        assert_eq!(from_value(&messy), all);
    }

    #[test]
    fn a_change_of_a_sentence_reads_back_as_it_was_written() {
        for fix in [Fix::Text("Cygne est livré.".into()), Fix::Gone, Fix::Cut] {
            assert_eq!(Fix::from_value(&fix.to_value()), Some(fix));
        }
        for bad in [Value::Null, json!({}), json!({"gone": false}), json!({"text": 3})] {
            assert_eq!(Fix::from_value(&bad), None, "{bad}");
        }
    }

    #[test]
    fn what_each_device_added_stays_whichever_is_later() {
        // The meeting was resumed on one device, while a file was merged into it on the other.
        let shared = [said(1, 0, "Bonjour."), said(2, 5, "On commence.")];
        let resumed = [&shared[..], &[said(3, 60, "On reprend."), said(4, 65, "Hublot est prêt.")]].concat();
        let merged = [&shared[..], &[said(3, 7, "Une phrase du fichier.")]].concat();
        assert_eq!(
            texts(&union(resumed.clone(), merged.clone())),
            [(1, "Bonjour."), (2, "On commence."), (3, "On reprend."), (4, "Hublot est prêt."), (5, "Une phrase du fichier.")]
        );
        assert_eq!(
            texts(&union(merged.clone(), resumed.clone())),
            [(1, "Bonjour."), (2, "On commence."), (3, "Une phrase du fichier."), (4, "Hublot est prêt."), (5, "On reprend.")]
        );
        // Each device merged them its own way: whichever stays has them all, and stays as it is.
        let (a, b) = (union(resumed.clone(), merged.clone()), union(merged, resumed));
        assert_eq!(union(a.clone(), b.clone()), a);
        assert_eq!(union(b.clone(), a), b);
    }

    #[test]
    fn a_sentence_understood_otherwise_is_the_same_one() {
        let (first, again) = (vec![said(1, 0, "Le signe est livré.")], vec![said(1, 0, "Le cygne est livré.")]);
        assert_eq!(union(again.clone(), first), again);
        // Whatever number an earlier union gave it.
        assert_eq!(union(again.clone(), vec![said(4, 0, "Le signe est livré.")]), again);
        // Without its time, nothing says it is the same: both stay.
        let (a, b) = (vec![untimed(1, "Le signe.")], vec![untimed(1, "Le cygne.")]);
        assert_eq!(texts(&union(a, b)), [(1, "Le signe."), (2, "Le cygne.")]);
    }

    /// The digits are what other versions of Khairan find too.
    #[test]
    fn a_sentence_is_named_after_when_it_was_said_or_else_after_its_words() {
        let first = said(2, 5, "Le signe est livré.");
        assert_eq!(first.print().to_string(), "c4109e9d");
        assert_eq!(first.print(), Print::of("2026-12-01T08:30:05Z\n5000\n5800\nthem"));
        // Understood otherwise, by another number, said by someone else: still that one.
        let again = Sentence { seq: 9, speaker: "Eux-2".into(), ..said(2, 5, "Le cygne est livré.") };
        assert_eq!((again.print(), again.identity()), (first.print(), first.identity()));
        let others = [
            said(2, 6, "Le signe est livré."),
            Sentence { start: Some(5_001), ..first.clone() },
            Sentence { end: Some(5_801), ..first.clone() },
            Sentence { ts: "2026-12-01T08:30:06Z".into(), ..first.clone() },
            Sentence { channel: "me".into(), ..first.clone() },
        ];
        for other in others {
            assert!(other.print() != first.print() && other.identity() != first.identity(), "{other:?}");
        }
        // Without a time, or at one where another is said too (in a text that was imported): its number and its words.
        let at_once = Sentence { end: Some(5_000), ..said(2, 5, "Le cygne.") };
        for s in [untimed(2, "Le cygne."), at_once.clone(), Sentence { end: None, ..at_once }] {
            assert_eq!(s.print(), Print::of("2\nLe cygne."));
            let others = [Sentence { seq: 3, ..s.clone() }, Sentence { text: "Le signe.".into(), ..s.clone() }];
            assert!(others.iter().all(|other| other.print() != s.print()), "{s:?}");
            assert_eq!(others.map(|other| other.identity() == s.identity()), [true, false]);
            assert_eq!(s.number(), Some(2));
        }
        assert_eq!(first.number(), None);
    }

    #[test]
    fn two_sentences_alike_are_two() {
        let twice = vec![untimed(1, "Oui."), untimed(2, "Oui."), untimed(3, "Non.")];
        assert_eq!(union(twice.clone(), twice.clone()), twice);
        assert_eq!(texts(&union(vec![untimed(1, "Oui.")], twice)), [(1, "Oui."), (2, "Oui."), (3, "Non.")]);
        // Renumbered by an earlier union: found again whatever its number.
        let renumbered = vec![untimed(4, "Oui."), untimed(5, "Oui.")];
        assert_eq!(union(renumbered.clone(), vec![untimed(1, "Oui."), untimed(2, "Oui.")]), renumbered);
        // The one of the same number is the one known, the other is added where it was.
        let both = [untimed(1, "Oui."), untimed(2, "Oui.")];
        assert_eq!(union(vec![both[1].clone()], both.to_vec()), both);
    }

    #[test]
    fn a_number_taken_by_two_others_is_given_once() {
        let stays = vec![said(1, 0, "Un."), said(3, 9, "Trois.")];
        let goes = vec![said(1, 1, "Un autre."), said(2, 5, "Deux."), said(3, 10, "Un troisième."), said(4, 12, "Quatre.")];
        let all = union(stays, goes);
        assert_eq!(texts(&all), [(1, "Un."), (2, "Deux."), (3, "Trois."), (4, "Quatre."), (5, "Un autre."), (6, "Un troisième.")]);
    }

    #[test]
    fn the_sentences_told_take_little_room() {
        let told = |all: &[(&str, Option<i64>)]| all.iter().map(|&(of, number)| (Print::parse(of).unwrap(), number)).collect::<Told>();
        let written = |told: &Told| {
            let text = serde_json::to_string(told).unwrap();
            assert_eq!(serde_json::from_str::<Told>(&text).unwrap(), *told);
            text
        };
        assert_eq!(written(&Told::default()), r#""""#);
        assert_eq!(written(&told(&[("89ab0123", None), ("0123abcd", None)])), r#""0123abcd89ab0123""#);
        // Two were named after the number 2, one after the other.
        let numbered = [("eeeeeeee", Some(1)), ("0123abcd", Some(2)), ("4567cdef", Some(7)), ("89ab0123", Some(2))];
        assert_eq!(written(&told(&numbered)), r#"";1:eeeeeeee0123abcd;2:89ab0123;7:4567cdef""#);
        let both = [&numbered[2..], &[("ffff0000", None)]].concat();
        assert_eq!(written(&told(&both)), r#""ffff0000;2:89ab0123;7:4567cdef""#);
        for bad in [r#""1""#, r#""1:abc""#, r#""x:0123abcd""#, r#""1:0123ABCD""#, "3"] {
            assert!(serde_json::from_str::<Told>(bad).is_err(), "{bad}");
        }
    }
}
