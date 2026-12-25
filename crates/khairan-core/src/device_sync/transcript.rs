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

/// What tells a sentence from another that took its number ([`Sentence::print`]): the first digits of a SHA-256.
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
    /// The digits that name it: of when it was said, and of which side of the call, as [`Sentence::identity`]. Without its
    /// place in the recording, of what was transcribed.
    pub(crate) fn print(&self) -> Print {
        match self.start {
            Some(start) => Print::of(&format!("{}\n{start}\n{}", self.ts, self.channel)),
            None => Print::of(&self.text),
        }
    }

    pub(crate) fn quoted(&self) -> Quoted {
        Quoted { seq: self.seq, of: self.print() }
    }

    /// What tells it from the others whatever its number: when it was said, and by which side of the call. One device may
    /// understand it otherwise. Without its place in the recording, only its text tells.
    pub(crate) fn identity(&self) -> (&str, Option<i64>, &str, Option<&str>) {
        (&self.ts, self.start, &self.channel, self.start.is_none().then_some(self.text.as_str()))
    }

    /// Whether `other`, which has the same number, was given it once this one was deleted: the meeting
    /// was listened to again. Said at nearly the same time, or without one, it is what a file imported
    /// again has in its place.
    pub(crate) fn is_of_another_time(&self, other: &Sentence) -> bool {
        const NEARLY: u64 = 5;
        let said = |s: &Sentence| s.start.and(s.ts.parse::<jiff::Timestamp>().ok()).map(jiff::Timestamp::as_second);
        said(self).zip(said(other)).is_some_and(|(a, b)| a.abs_diff(b) > NEARLY)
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
    /// Its value, for the sentence that `of` names.
    pub(crate) fn to_value(&self, of: Print) -> Value {
        let of = of.to_string();
        match self {
            Fix::Text(text) => json!({"text": text, "of": of}),
            Fix::Gone => json!({"gone": true, "of": of}),
            Fix::Cut => json!({"cut": true, "of": of}),
        }
    }

    /// The change `value` holds, and the sentence it was made on.
    pub(crate) fn from_value(value: &Value) -> Option<(Fix, Print)> {
        let of = Print::parse(value.get("of")?.as_str()?)?;
        let is = |key: &str| value.get(key).and_then(Value::as_bool) == Some(true);
        let fix = match value.get("text").and_then(Value::as_str) {
            Some(text) => Fix::Text(text.to_string()),
            None if is("gone") => Fix::Gone,
            None if is("cut") => Fix::Cut,
            None => return None,
        };
        Some((fix, of))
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

/// The sentences of a meeting that were exchanged, by number: those its transcript has, and those that
/// went since. Kept here, never sent.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Told(BTreeMap<i64, Print>);

impl Told {
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn insert(&mut self, seq: i64, of: Print) {
        self.0.insert(seq, of);
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = (i64, Print)> + '_ {
        self.0.iter().map(|(&seq, &of)| (seq, of))
    }
}

impl FromIterator<(i64, Print)> for Told {
    fn from_iter<I: IntoIterator<Item = (i64, Print)>>(sentences: I) -> Told {
        Told(sentences.into_iter().collect())
    }
}

/// `1:<8 digits for each sentence>;120:…`: the first number of each run of numbers that follow each
/// other. A transcript of 500 sentences takes 4 KB.
impl Serialize for Told {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut out = String::with_capacity(self.0.len() * 8 + 8);
        let mut next = None;
        for (&seq, of) in &self.0 {
            if next != Some(seq) {
                if next.is_some() {
                    out.push(';');
                }
                out.push_str(&format!("{seq}:"));
            }
            out.push_str(&of.to_string());
            next = seq.checked_add(1);
        }
        s.serialize_str(&out)
    }
}

impl<'de> Deserialize<'de> for Told {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Told, D::Error> {
        let text = std::borrow::Cow::<'de, str>::deserialize(d)?;
        let wrong = || D::Error::custom("not a list of sentences");
        let mut told = BTreeMap::new();
        for run in text.split(';').filter(|run| !run.is_empty()) {
            let (first, prints) = run.split_once(':').ok_or_else(wrong)?;
            let first: i64 = first.parse().map_err(D::Error::custom)?;
            for (seq, print) in (first..).zip(prints.as_bytes().chunks(8)) {
                let print = std::str::from_utf8(print).ok().and_then(Print::parse).ok_or_else(wrong)?;
                told.insert(seq, print);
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
        let of = Print::of("Le cygne est livré.");
        for fix in [Fix::Text("Cygne est livré.".into()), Fix::Gone, Fix::Cut] {
            assert_eq!(Fix::from_value(&fix.to_value(of)), Some((fix, of)));
        }
        for bad in
            [json!({"text": "x"}), json!({"of": "0123abcd"}), json!({"gone": false, "of": "0123abcd"}), json!({"gone": true, "of": "3"})]
        {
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
        assert_eq!(first.quoted().to_value(), json!({"seq": 2, "of": "54a18f09"}));
        assert_eq!(first.print(), Print::of("2026-12-01T08:30:05Z\n5000\nthem"));
        // Understood otherwise, by another number, cut otherwise, said by someone else: still that one.
        let again = Sentence { seq: 9, end: None, speaker: "Eux-2".into(), ..said(2, 5, "Le cygne est livré.") };
        assert_eq!((again.print(), again.identity()), (first.print(), first.identity()));
        let others = [
            said(2, 6, "Le signe est livré."),
            Sentence { start: Some(5_001), ..first.clone() },
            Sentence { ts: "2026-12-01T08:30:06Z".into(), ..first.clone() },
            Sentence { channel: "me".into(), ..first.clone() },
        ];
        for other in others {
            assert!(other.print() != first.print() && other.identity() != first.identity(), "{other:?}");
        }
        assert_eq!(untimed(1, "Le cygne.").print(), Print::of("Le cygne."));
        assert_ne!(untimed(1, "Le cygne.").print(), untimed(1, "Le signe.").print());
    }

    #[test]
    fn a_number_given_again_names_another_sentence() {
        let last = said(3, 9, "On livre mardi.");
        assert!(last.is_of_another_time(&said(3, 40, "On reprend.")) && said(3, 40, "On reprend.").is_of_another_time(&last));
        // What a file imported again has in its place.
        assert!(!last.is_of_another_time(&said(3, 11, "On livre jeudi.")));
        assert!(!last.is_of_another_time(&untimed(3, "On livre jeudi.")));
        assert!(!last.is_of_another_time(&Sentence { ts: "hier".into(), ..said(3, 40, "On livre jeudi.") }));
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
        let told: Told = [(1, "Un."), (2, "Deux."), (7, "Sept.")].map(|(seq, text)| (seq, Print::of(text))).into_iter().collect();
        let text = serde_json::to_string(&told).unwrap();
        assert_eq!(text, format!("\"1:{}{};7:{}\"", Print::of("Un."), Print::of("Deux."), Print::of("Sept.")));
        assert_eq!(serde_json::from_str::<Told>(&text).unwrap(), told);
        assert_eq!(serde_json::from_str::<Told>("\"\"").unwrap(), Told::default());
        for bad in ["\"1\"", "\"1:abc\"", "\"x:0123abcd\"", "\"1:0123ABCD\"", "3"] {
            assert!(serde_json::from_str::<Told>(bad).is_err(), "{bad}");
        }
    }
}
