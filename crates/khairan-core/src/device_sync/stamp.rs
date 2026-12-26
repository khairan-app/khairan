//! When a value was written, and by which device: what orders the changes of several devices.

use super::value::Digest;
use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use sha2::{Digest as _, Sha256};
use std::collections::BTreeMap;
use std::fmt;

/// Bits of a clock under its milliseconds: a counter for the changes of one millisecond.
const COUNTER_BITS: u32 = 16;
/// The last bit of a clock, under that of any change: set, the value only follows from the one given just before
/// ([`Stamp::follow`]).
const FOLLOWS: u64 = 1;
/// From one change of a millisecond to the next.
pub(crate) const STEP: u64 = 2;
/// Bits of the counter that say which text it is, for one given before the link ([`Stamp::of_text`]): above the
/// last one, and under the rank.
const TEXT_BITS: u32 = 13;
const TEXT: u64 = ((1 << TEXT_BITS) - 1) * STEP;
/// The greatest rank there is room for ([`Stamp::before`]).
const MOST: u16 = 3;
/// First clock refused: it would not fit SQLite's signed integers.
const CLOCK_END: u64 = 1 << 63;
/// Fifty years, as a clock: from the first instant of 1970 to that of 2020 ([`Stamp::typed_by_nobody`]).
const FIFTY_YEARS: u64 = 1_577_836_800_000 << COUNTER_BITS;
/// The clock of the first instant of 2025: there was no sync yet.
const FIRST_GIVEN: u64 = 1_735_689_600_000 << COUNTER_BITS;
/// The clock of the first instant of 2200.
const CENTURIES_AWAY: u64 = 7_258_118_400_000 << COUNTER_BITS;

/// `len` lowercase hexadecimal digits, as a number.
fn parse_hex(s: &str, len: usize) -> Option<u64> {
    let digits = s.len() == len && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    if digits { u64::from_str_radix(s, 16).ok() } else { None }
}

/// A device of the group, named by the start of the SHA-256 of its public key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct DeviceId(u32);

impl DeviceId {
    /// No device: what each device already held when its sync was turned on.
    pub(crate) const BEFORE: DeviceId = DeviceId(0);

    /// The device whose public key is `key`.
    pub(crate) fn of_key(key: &[u8]) -> DeviceId {
        Self::of_hash(&Sha256::digest(key))
    }

    /// The device whose public key has `hash` as its SHA-256, or as the start of it.
    pub(crate) fn of_hash(hash: &[u8]) -> DeviceId {
        let id = hash.first_chunk().map_or(0, |start| u32::from_be_bytes(*start));
        // Zero is not a device.
        DeviceId(id.max(1))
    }

    /// None in particular: what gives the values of a device whose database was put back to an older copy.
    pub(crate) fn random() -> DeviceId {
        DeviceId::of_key(uuid::Uuid::new_v4().as_bytes())
    }

    /// Eight lowercase hexadecimal digits.
    pub(crate) fn parse(s: &str) -> Option<DeviceId> {
        parse_hex(s, 8).and_then(|n| u32::try_from(n).ok()).map(DeviceId)
    }
}

impl fmt::Display for DeviceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:08x}", self.0)
    }
}

impl Serialize for DeviceId {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for DeviceId {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<DeviceId, D::Error> {
        let s = std::borrow::Cow::<'de, str>::deserialize(d)?;
        DeviceId::parse(&s).ok_or_else(|| D::Error::custom("not a device id"))
    }
}

/// The instant a device gave a value, on a hybrid clock: the milliseconds since 1970, then a
/// counter, never behind a clock already seen. Of two values, the one with the greater stamp stays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct Stamp {
    // The order of the fields is the order of the stamps.
    pub clock: u64,
    pub device: DeviceId,
}

impl Stamp {
    /// The stamp of what was last changed at `unix_ms`, before the sync was turned on. Two devices may
    /// give the same one to different values: `rank` says which matters most (what the user typed over
    /// what was guessed).
    pub(crate) fn before(unix_ms: i64, rank: u16) -> Stamp {
        Stamp { clock: clock_at(unix_ms) | ((u64::from(rank.min(MOST)) * STEP) << TEXT_BITS), device: DeviceId::BEFORE }
    }

    /// The stamp, one of before the link, of the text whose digest is `h`. Nothing says when some texts were last
    /// written: two that two copies of a database made of the same one would have the same, and whoever wrote a third one
    /// from either would be taken to know both.
    pub(crate) fn of_text(self, h: &Digest) -> Stamp {
        Stamp { clock: self.clock & !TEXT | (h.start() * STEP) & TEXT, ..self }
    }

    /// Whether nothing says which of the two values was given first: of the same instant, before the link.
    pub(crate) fn is_as_old_as(self, other: Stamp) -> bool {
        [self.device, other.device] == [DeviceId::BEFORE; 2] && self.clock | TEXT == other.clock | TEXT
    }

    /// The stamp of what is left of the value given at this one, when something else took some of it away (a note
    /// its text quoted). That is no change of a user's: whatever one gave since, anywhere, is later, and whoever
    /// deleted the object having seen that value does not miss this one. Every device gives it the same.
    pub(crate) fn follow(self) -> Stamp {
        Stamp { clock: self.clock | FOLLOWS, ..self }
    }

    /// The stamp of the value it follows from; that of any other value is its own.
    pub(crate) fn origin(self) -> Stamp {
        Stamp { clock: self.clock & !FOLLOWS, ..self }
    }

    /// Whether it is that of what is left of another value ([`Stamp::follow`]).
    pub(crate) fn only_follows(self) -> bool {
        self.clock & FOLLOWS != 0
    }

    /// The stamp of an action or a decision that only the summary written at this one says: fifty years earlier. Whoever has
    /// the summary of another device may have corrected the same one there, or removed it, and nobody here heard of it: that
    /// is later, whenever it was done. Of two summaries that say it, the one written last still is.
    pub(crate) fn typed_by_nobody(self) -> Stamp {
        Stamp { clock: self.clock.saturating_sub(FIFTY_YEARS), ..self }
    }

    /// When a device gave the value, even one that nobody typed ([`Stamp::typed_by_nobody`]).
    pub(crate) fn given(self) -> Stamp {
        let is_earlier = self.clock < FIFTY_YEARS && self.clock + FIFTY_YEARS >= FIRST_GIVEN;
        if is_earlier { Stamp { clock: self.clock + FIFTY_YEARS, ..self } } else { self }
    }

    /// Whether two devices may give it to different values: those they had before they were linked, or what is left
    /// of one, which two versions of Khairan may not say the same way.
    pub(crate) fn is_shared(self) -> bool {
        self.device == DeviceId::BEFORE || self.only_follows()
    }

    /// Whether it was given at `unix_ms` or later.
    pub(crate) fn is_since(self, unix_ms: i64) -> bool {
        self.clock >= clock_at(unix_ms)
    }

    /// The 16 digits of the clock, then the 8 of the device.
    pub(crate) fn parse(s: &str) -> Option<Stamp> {
        let (clock, device) = s.split_at_checked(16)?;
        let clock = parse_hex(clock, 16).filter(|&c| c < CLOCK_END)?;
        Some(Stamp { clock, device: DeviceId::parse(device)? })
    }
}

impl fmt::Display for Stamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:016x}{}", self.clock, self.device)
    }
}

impl Serialize for Stamp {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Stamp {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Stamp, D::Error> {
        let s = std::borrow::Cow::<'de, str>::deserialize(d)?;
        Stamp::parse(&s).ok_or_else(|| D::Error::custom("not a stamp"))
    }
}

/// Whether no computer in use can have given a value at `clock`.
pub(crate) fn is_centuries_away(clock: u64) -> bool {
    clock >= CENTURIES_AWAY
}

/// The clock of the instant `unix_ms`, its counter at zero.
fn clock_at(unix_ms: i64) -> u64 {
    // Instants before 1970 count as 1970, and one past the last clock as the last.
    let ms = u64::try_from(unix_ms).unwrap_or(0).min((CLOCK_END >> COUNTER_BITS) - 1);
    ms << COUNTER_BITS
}

/// The clock of a new stamp: `now_ms`, or just after `last`, the greatest clock given or seen so far,
/// when the computer's clock is behind it.
pub(crate) fn next_clock(last: u64, now_ms: i64) -> u64 {
    clock_at(now_ms).max((last | FOLLOWS).saturating_add(1)).min(CLOCK_END - STEP)
}

/// The texts one was written from, at one path: for each device, its latest clock. A device's later text
/// is written on top of its earlier ones, so it stands for them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Seen(BTreeMap<DeviceId, u64>);

impl Seen {
    pub(crate) fn of(stamps: impl IntoIterator<Item = Stamp>) -> Seen {
        let mut seen = Seen::default();
        for s in stamps {
            seen.add(s);
        }
        seen
    }

    pub(crate) fn covers(&self, s: Stamp) -> bool {
        self.0.get(&s.device).is_some_and(|&clock| clock >= s.origin().clock)
    }

    pub(crate) fn add(&mut self, s: Stamp) {
        let clock = self.0.entry(s.device).or_insert(s.clock);
        *clock = (*clock).max(s.clock);
    }

    /// Adds everything `other` had seen. Whether that was more.
    pub(crate) fn join(&mut self, other: &Seen) -> bool {
        let before = self.clone();
        for (&device, &clock) in &other.0 {
            self.add(Stamp { clock, device });
        }
        *self != before
    }

    /// The latest clock seen of `device`.
    pub(crate) fn clock(&self, device: DeviceId) -> Option<u64> {
        self.0.get(&device).copied()
    }

    /// The latest of all it covers.
    pub(crate) fn latest(&self) -> Option<Stamp> {
        self.0.iter().map(|(&device, &clock)| Stamp { clock, device }).max()
    }

    /// The greatest clock of all.
    pub(crate) fn latest_clock(&self) -> u64 {
        self.latest().map_or(0, |s| s.clock)
    }
}

/// What had been seen at a path of an object.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub(crate) enum SeenValue {
    /// A value: it stands for all those a later one replaces.
    Value(Stamp),
    /// A text, with those it was written from: an earlier one it does not know was not seen.
    Text(Seen),
}

impl SeenValue {
    fn covers(&self, s: Stamp) -> bool {
        match self {
            SeenValue::Value(at) => s.origin() <= *at,
            SeenValue::Text(seen) => seen.covers(s),
        }
    }

    /// Adds what someone else had seen there. Whether that was more.
    fn join(&mut self, other: &SeenValue) -> bool {
        match (&mut *self, other) {
            (SeenValue::Value(mine), SeenValue::Value(theirs)) => {
                let later = theirs > mine;
                *mine = (*mine).max(*theirs);
                later
            }
            (SeenValue::Text(mine), SeenValue::Text(theirs)) => mine.join(theirs),
            // One version of Khairan makes a text of it, another does not.
            (SeenValue::Text(mine), SeenValue::Value(at)) => mine.join(&Seen::of([*at])),
            (SeenValue::Value(at), SeenValue::Text(theirs)) => {
                let mut all = theirs.clone();
                all.add(*at);
                *self = SeenValue::Text(all);
                true
            }
        }
    }

    fn latest_clock(&self) -> u64 {
        match self {
            SeenValue::Value(at) => at.clock,
            SeenValue::Text(seen) => seen.latest_clock(),
        }
    }
}

/// What someone had seen of an object when they deleted it or threw it away, path by path. What a device
/// told last does not stand for what it told before: some of that may have been held back by a lock.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct SeenValues(BTreeMap<String, SeenValue>);

impl SeenValues {
    /// Whether something was seen at `path`.
    pub(crate) fn has(&self, path: &str) -> bool {
        self.0.contains_key(path)
    }

    /// The greatest clock seen at `path`.
    pub(crate) fn clock(&self, path: &str) -> u64 {
        self.0.get(path).map_or(0, SeenValue::latest_clock)
    }

    /// Whether the value given at `s` at `path` had been seen, or one that replaces it.
    pub(crate) fn covers(&self, path: &str, s: Stamp) -> bool {
        self.0.get(path).is_some_and(|seen| seen.covers(s))
    }

    /// Whether what was seen last at `path`, of what the device of `s` gave, is the very value given at `s`.
    pub(crate) fn ends_with(&self, path: &str, s: Stamp) -> bool {
        self.0.get(path).is_some_and(|seen| match seen {
            SeenValue::Value(at) => *at == s,
            SeenValue::Text(seen) => seen.clock(s.device) == Some(s.clock),
        })
    }

    /// Adds what was seen at `path`. Whether that was more.
    pub(crate) fn add(&mut self, path: &str, value: &SeenValue) -> bool {
        match self.0.get_mut(path) {
            Some(mine) => mine.join(value),
            None => self.0.insert(path.to_string(), value.clone()).is_none(),
        }
    }

    /// Adds everything `other` had seen. Whether that was more.
    pub(crate) fn join(&mut self, other: &SeenValues) -> bool {
        other.0.iter().fold(false, |more, (path, value)| self.add(path, value) | more)
    }

    /// The greatest clock of all.
    pub(crate) fn latest_clock(&self) -> u64 {
        self.0.values().map(SeenValue::latest_clock).max().unwrap_or(0)
    }
}

impl FromIterator<(String, SeenValue)> for SeenValues {
    fn from_iter<I: IntoIterator<Item = (String, SeenValue)>>(values: I) -> SeenValues {
        SeenValues(values.into_iter().collect())
    }
}

impl Serialize for Seen {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_map(self.0.iter().map(|(device, clock)| (device, format!("{clock:016x}"))))
    }
}

impl<'de> Deserialize<'de> for Seen {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Seen, D::Error> {
        let raw = BTreeMap::<DeviceId, String>::deserialize(d)?;
        let clock = |s: &str| parse_hex(s, 16).filter(|&c| c < CLOCK_END).ok_or_else(|| D::Error::custom("not a clock"));
        Ok(Seen(raw.iter().map(|(&device, s)| Ok((device, clock(s)?))).collect::<Result<_, D::Error>>()?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stamp(clock: u64, device: u32) -> Stamp {
        Stamp { clock, device: DeviceId(device) }
    }

    /// The stamp of the change number `n` of all.
    fn change(n: u64, device: u32) -> Stamp {
        stamp(n * STEP, device)
    }

    #[test]
    fn the_text_of_stamps_sorts_as_the_stamps() {
        let mut stamps = [stamp(9, 1), stamp(10, 0xffff_ffff), stamp(10, 2), stamp(1 << 40, 0), stamp(CLOCK_END - 1, 7)];
        stamps.sort();
        let texts: Vec<String> = stamps.iter().map(ToString::to_string).collect();
        assert!(texts.is_sorted(), "{texts:?}");
        for (s, text) in stamps.iter().zip(&texts) {
            assert_eq!(text.len(), 24);
            assert_eq!(Stamp::parse(text), Some(*s));
        }
    }

    #[test]
    fn a_text_that_is_not_a_stamp_is_refused() {
        for bad in [
            "",
            "00000000000000010000000",
            "0000000000000001000000010",
            "000000000000000A00000001",
            "+00000000000000100000001",
            "0000000000000001 0000001",
            "8000000000000000deadbeef",
            "ffffffffffffffffdeadbeef",
            "é00000000000000100000001",
        ] {
            assert_eq!(Stamp::parse(bad), None, "{bad}");
        }
        assert!(serde_json::from_str::<Stamp>("\"8000000000000000deadbeef\"").is_err());
        assert!(serde_json::from_str::<Seen>(r#"{"deadbeef":"8000000000000000"}"#).is_err());
        assert!(serde_json::from_str::<Seen>(r#"{"DEADBEEF":"0000000000000001"}"#).is_err());
    }

    #[test]
    fn a_new_clock_follows_every_clock_seen_whatever_the_computers_says() {
        let now = 1_766_500_000_000;
        assert_eq!(next_clock(0, now), clock_at(now));
        // Twice in the same millisecond, then with the computer's clock set back.
        let first = next_clock(0, now);
        let second = next_clock(first, now);
        assert_eq!(second, first + STEP);
        assert_eq!(next_clock(second, now - 60_000), second + STEP);
        // A device years ahead: what is written after seeing it still comes after.
        let ahead = clock_at(now + 100 * 365 * 86_400_000);
        assert_eq!(next_clock(ahead, now), ahead + STEP);
        assert_eq!(next_clock(0, -5), STEP);
        assert!(next_clock(u64::MAX, i64::MAX) < CLOCK_END);
    }

    #[test]
    fn what_is_left_of_a_value_comes_just_after_it() {
        let given = Stamp { clock: next_clock(0, 1_766_500_000_000), device: DeviceId(7) };
        let left = given.follow();
        assert!(given < left && left.clock < next_clock(given.clock, 0));
        assert_eq!((left.follow(), left.origin(), given.origin()), (left, given, given));
        // No change of any device has that clock, whatever it saw before.
        assert_eq!(next_clock(left.clock, 0), next_clock(given.clock, 0));
        // The start of its digest announces it, as what was there before the devices were linked.
        assert!(left.is_shared() && Stamp::before(1_766_500_000_000, 1).is_shared() && !given.is_shared());
        // What matters more was not guessed at the same instant, whatever is left of that.
        assert!(Stamp::before(5, 0).follow() < Stamp::before(5, 1));

        // Whoever had seen the value does not miss what is left of it.
        for seen in [SeenValue::Value(given), SeenValue::Text(Seen::of([given]))] {
            assert!(seen.covers(left) && seen.covers(given));
            assert!(!seen.covers(Stamp { clock: given.clock + STEP, ..given }.follow()));
        }
        // Two devices may write in the same instant: one did not see the other's.
        let other = Stamp { device: DeviceId(8), ..given };
        assert!(!SeenValue::Value(given).covers(other) && !SeenValue::Value(given).covers(other.follow()));
    }

    #[test]
    fn what_nobody_typed_is_earlier_than_whatever_a_user_did_and_the_last_written_later() {
        let at = |ms: i64, device: u32| Stamp { clock: next_clock(0, ms), device: DeviceId(device) };
        let (first, second) = (at(1_766_500_000_000, 7), at(1_766_500_000_001, 8));
        let [one, other] = [first, second].map(Stamp::typed_by_nobody);
        assert!(one < other && other < Stamp::before(1_577_836_800_000, 0) && other < first);
        assert_eq!((one.given(), other.given()), (first, second));
        // Left out by a summary, or said again by the next one, it still is.
        let left_out = Stamp { clock: next_clock(one.follow().clock, 0), ..one };
        assert!(one < left_out && left_out < other && left_out.given() > first && left_out.given() < second);
        // What a user gave, or had before, was given then.
        for s in [first, Stamp::before(1_766_500_000_000, 1), Stamp::before(1_577_836_800_000, 0), Stamp { clock: 0, device: DeviceId(7) }]
        {
            assert_eq!(s.given(), s);
        }
    }

    #[test]
    fn the_stamp_of_a_text_of_before_the_link_says_which_one_it_is() {
        let given = Stamp::before(1_766_500_000_000, 0);
        let [one, other] = ["Une ligne", "Une autre ligne"].map(|text| given.of_text(&Digest::of(&text.into())));
        assert!(one != other && one.is_as_old_as(other) && one.is_as_old_as(given));
        assert_eq!(one, other.of_text(&Digest::of(&"Une ligne".into())));
        assert_eq!((one.origin(), given.of_text(&Digest::none())), (one, given));
        // Neither a later instant, nor what matters more or less, nor what a device gave then.
        let next = Stamp::before(1_766_500_000_001, 0);
        let (typed, of_a_device) = (Stamp::before(1_766_500_000_000, 1), Stamp { device: DeviceId(7), ..given });
        for (earlier, later) in [(one, next), (one, typed), (typed, next), (one, Stamp::before(1_766_500_000_000, 3))] {
            assert!(earlier < later && !earlier.is_as_old_as(later) && !later.is_as_old_as(earlier));
        }
        assert!(!of_a_device.is_as_old_as(given) && !given.is_as_old_as(of_a_device) && !of_a_device.is_as_old_as(of_a_device));
        assert!(Stamp::before(1_766_500_000_000, 3).of_text(&Digest::of(&"Une ligne".into())) < next);
    }

    #[test]
    fn a_later_change_of_a_device_stands_for_its_earlier_ones_only() {
        let mut seen = Seen::of([change(10, 1), change(5, 1), change(3, 2)]);
        assert!(seen.covers(change(10, 1)) && seen.covers(change(7, 1)));
        assert!(!seen.covers(change(11, 1)));
        assert!(!seen.covers(change(4, 2)) && !seen.covers(change(1, 3)));
        assert!(seen.join(&Seen::of([change(4, 2), change(1, 1)])));
        assert!(!seen.join(&Seen::of([change(4, 2), change(1, 1)])));
        assert_eq!(seen, Seen::of([change(10, 1), change(4, 2)]));
        assert_eq!(seen.latest_clock(), change(10, 1).clock);
    }

    #[test]
    fn what_was_seen_at_a_path_says_nothing_of_another_one() {
        let of = |values: &[(&str, SeenValue)]| values.iter().map(|(path, v)| ((*path).to_string(), v.clone())).collect::<SeenValues>();
        let text = |stamps: &[Stamp]| SeenValue::Text(Seen::of(stamps.iter().copied()));
        let mut seen = of(&[("secret", SeenValue::Value(change(11, 2))), ("body", text(&[change(5, 1)]))]);
        assert!(seen.covers("secret", change(11, 2)) && seen.covers("secret", change(9, 3)));
        assert!(!seen.covers("body", change(10, 2)) && !seen.covers("title", change(1, 1)));
        // An earlier text it was not written from was not seen either.
        assert!(!seen.covers("body", change(3, 2)));
        assert_eq!(seen.latest_clock(), change(11, 2).clock);

        let more =
            of(&[("secret", SeenValue::Value(change(4, 1))), ("body", text(&[change(10, 2)])), ("title", SeenValue::Value(change(1, 1)))]);
        assert!(seen.join(&more) && !seen.join(&more));
        assert!(seen.covers("body", change(10, 2)) && seen.covers("body", change(5, 1)) && seen.covers("title", change(1, 1)));
        assert!(!seen.covers("secret", change(12, 1)));

        let json = serde_json::to_string(&seen).unwrap();
        assert_eq!(serde_json::from_str::<SeenValues>(&json).unwrap(), seen);
        assert!(serde_json::from_str::<SeenValues>(r#"{"title":"8000000000000000deadbeef"}"#).is_err());
    }

    #[test]
    fn a_value_a_version_makes_a_text_of_is_joined_the_same_both_ways() {
        let (value, text) = (SeenValue::Value(change(9, 1)), SeenValue::Text(Seen::of([change(4, 2)])));
        let (mut a, mut b) = (value.clone(), text.clone());
        assert!(a.join(&text) && b.join(&value));
        assert_eq!(a, b);
        assert!(a.covers(change(9, 1)) && a.covers(change(4, 2)) && !a.covers(change(5, 2)));
        assert!(!a.join(&value));
    }

    #[test]
    fn a_device_is_named_by_its_key() {
        let id = DeviceId::of_key(b"a key");
        assert_eq!(id, DeviceId::of_key(b"a key"));
        assert_ne!(id, DeviceId::of_key(b"another key"));
        assert_ne!(id, DeviceId::BEFORE);
        assert_eq!(DeviceId::parse(&id.to_string()), Some(id));
        assert_eq!(serde_json::to_string(&Seen::of([stamp(255, 0xab)])).unwrap(), r#"{"000000ab":"00000000000000ff"}"#);
    }
}
