//! What devices send each other about their objects, whatever carries it (a direct connection, the
//! files of an online space): `docs/contracts.md` §10.

use super::stamp::{Seen, SeenValues, Stamp};
use super::state::{Kind, ObjectState, SECRET, Tombstone};
use super::value::Digest;
use crate::day_text::Ends;
use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fmt;

/// What announces a value: its stamp, and the start of its digest when the stamp alone does not name
/// one value ([`Stamp::is_shared`]).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Mark {
    // The order of the fields is the order of the marks.
    pub s: Stamp,
    pub h: Option<String>,
}

/// Digits of the digest a mark holds.
const MARK_DIGITS: usize = 8;

impl Mark {
    pub(crate) fn of(s: Stamp, h: &Digest) -> Mark {
        let start = || if h.is_none() { "0".repeat(MARK_DIGITS) } else { h.to_string().chars().take(MARK_DIGITS).collect() };
        Mark { s, h: s.is_shared().then(start) }
    }

    /// Whether it says that a value is over, and only because of something else (a lock, for one): nothing but its stamp
    /// tells of one a user took away.
    pub(crate) fn is_the_end(&self) -> bool {
        self.h.as_ref().is_some_and(|h| h.bytes().all(|b| b == b'0'))
    }

    fn parse(text: &str) -> Option<Mark> {
        let (stamp, digest) = text.split_at_checked(24)?;
        let s = Stamp::parse(stamp)?;
        let digits = digest.len() == MARK_DIGITS && digest.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
        match s.is_shared() {
            true => digits.then(|| Mark { s, h: Some(digest.to_string()) }),
            false => digest.is_empty().then_some(Mark { s, h: None }),
        }
    }
}

impl fmt::Display for Mark {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}", self.s, self.h.as_deref().unwrap_or_default())
    }
}

impl Serialize for Mark {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Mark {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Mark, D::Error> {
        let s = std::borrow::Cow::<'de, str>::deserialize(d)?;
        Mark::parse(&s).ok_or_else(|| D::Error::custom("not a mark"))
    }
}

/// An object as a device announces it: when each of its values was given, without the values.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Header {
    pub k: Kind,
    pub u: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub d: Option<Tombstone>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub f: BTreeMap<String, Mark>,
}

/// A value, with its stamp. `null`: removed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct FieldValue {
    pub s: Stamp,
    #[serde(default)]
    pub v: Value,
    /// Of a text: those it was written from (see `Field::b`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub b: Option<Seen>,
    /// Of `trashed`: what the object was thrown away with (see `Field::o`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub o: Option<SeenValues>,
    /// Of the text of a note of the day: what it ends with (see `Field::a`). One that cannot be read counts as none.
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "readable")]
    pub a: Option<Ends>,
}

fn readable<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Ends>, D::Error> {
    Ok(serde_json::from_value(Value::deserialize(d)?).ok())
}

#[cfg(test)]
impl FieldValue {
    /// The value `v` given at `s`, with nothing else to say of it.
    pub(crate) fn new(s: Stamp, v: Value) -> FieldValue {
        FieldValue { s, v, b: None, o: None, a: None }
    }
}

/// An object with some of its values.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Object {
    pub k: Kind,
    pub u: String,
    /// With all it has ([`Want::all`]).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub all: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub d: Option<Tombstone>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub f: BTreeMap<String, FieldValue>,
}

impl Object {
    /// What announces it.
    pub(crate) fn header(&self) -> Header {
        let mark = |f: &FieldValue| Mark::of(f.s, &if f.s.is_shared() { Digest::of(&f.v) } else { Digest::none() });
        Header { k: self.k, u: self.u.clone(), d: self.d.clone(), f: self.f.iter().map(|(path, f)| (path.clone(), mark(f))).collect() }
    }

    /// The lock it puts on what it is of, if any.
    pub(crate) fn lock(&self) -> Option<&FieldValue> {
        self.f.get(SECRET).filter(|f| f.v == Value::Bool(true))
    }
}

/// The values a device asks of an object: these paths, or none for its deletion alone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Want {
    pub k: Kind,
    pub u: String,
    /// `p` is all the object has: the device that asks holds nothing of it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub all: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub p: Vec<String>,
}

/// A place in a device's numbering: every change of an object it knows takes the next number.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Place {
    /// Names the numbering: another one starts again from the first object.
    pub epoch: String,
    /// The last number read (or given, for one's own).
    pub next: u64,
}

/// How the names of the files of the online space write the numbering `epoch`: the start of its name, a number. `None`:
/// it is not one of ours.
pub(crate) fn epoch_in_names(epoch: &str) -> Option<u32> {
    u32::from_str_radix(epoch.get(..8)?, 16).ok()
}

/// Objects changed since a place in the numbering of the device that announces them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Page {
    pub epoch: String,
    pub objects: Vec<Header>,
    /// Where the next page starts, of the numbering `epoch`.
    pub next: u64,
    /// How many more objects are to be announced after `next`; 0: the last page.
    pub left: u64,
}

/// The content of an attachment, asked for by its SHA-256.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct WantedFile {
    pub sha256: String,
    pub size: u64,
}

impl ObjectState {
    /// What announces the values `keep` keeps, but those that stay on this device. Of what was deleted, and may still
    /// be there until the user agrees: that it was.
    pub(crate) fn header(&self, k: Kind, u: &str, keep: impl Fn(&str) -> bool) -> Header {
        let dead = self.is_dead();
        let fields = self.f.iter().filter(|(path, f)| !dead && !f.x && !f.p && keep(path));
        Header { k, u: u.to_string(), d: self.d.clone(), f: fields.map(|(path, f)| (path.clone(), Mark::of(f.s, &f.h))).collect() }
    }
}

#[cfg(test)]
mod tests {
    use super::super::stamp::DeviceId;
    use super::*;
    use serde_json::json;

    #[test]
    fn a_mark_holds_a_digest_only_for_what_two_devices_may_say_differently() {
        let h = Digest::of(&json!("Budget"));
        let given = Stamp { clock: 6, device: DeviceId::of_key(b"a key") };
        let later = Mark::of(given, &h);
        assert_eq!(later.h, None);
        let before = Mark::of(Stamp { clock: 6, device: DeviceId::BEFORE }, &h);
        let left = Mark::of(given.follow(), &h);
        for m in [&before, &left] {
            assert!(m.to_string().ends_with(&h.to_string()[..8]));
        }
        let [gone, over] = [given, given.follow()].map(|s| Mark::of(s, &Digest::none()));
        assert!(over.is_the_end() && ![&gone, &later, &before, &left].iter().any(|m| m.is_the_end()));
        assert_eq!(Mark::of(Stamp { clock: 6, device: DeviceId::BEFORE }, &Digest::none()).to_string(), format!("{:016x}{:016x}", 6, 0));
        for m in [later, before, left, over] {
            assert_eq!(serde_json::from_value::<Mark>(json!(m.to_string())).unwrap(), m);
        }
        for bad in [
            "",
            "000000000000000600000000",
            "0000000000000006000000001234567",
            "0000000000000006000000ab12345678",
            "00000000000000060000000012345xyz",
            "0000000000000007000000ab",
        ] {
            assert!(serde_json::from_value::<Mark>(json!(bad)).is_err(), "{bad}");
        }
    }

    #[test]
    fn an_object_of_a_later_version_is_read_as_unknown() {
        let page: Page = serde_json::from_value(json!({
            "epoch": "e", "next": 3, "left": 0,
            "objects": [{"k": "habit", "u": "x", "f": {}}, {"k": "note", "u": "y", "f": {"title": "0000000000000006000000ab"}, "later": 1}],
        }))
        .unwrap();
        assert_eq!(page.objects[0].k, Kind::Unknown);
        assert_eq!(page.objects[1].k, Kind::Note);
        assert_eq!(Kind::parse("habit"), Kind::Unknown);
        assert_eq!(serde_json::to_value(Kind::Folder).unwrap(), json!("folder"));
    }

    /// In the online space, a device gives its objects whole: they are announced as over the direct way.
    #[test]
    fn an_object_is_announced_by_its_marks() {
        let (before, later) = (Stamp { clock: 6, device: DeviceId::BEFORE }, Stamp { clock: 8, device: DeviceId::of_key(b"a key") });
        let mut state = ObjectState::default();
        let mut object = Object { k: Kind::Note, u: "u".into(), all: true, d: None, f: BTreeMap::new() };
        let values = [("title", json!("Cygne"), before), ("pinned", Value::Null, before), ("body", json!("Budget"), later)];
        for (path, v, s) in values.into_iter().chain([("source", json!("Hublot"), later.follow())]) {
            state.set_here(Kind::Note, [(path.to_string(), Digest::of(&v))], s, false);
            object.f.insert(path.to_string(), FieldValue::new(s, v));
        }
        assert_eq!(object.header(), state.header(Kind::Note, "u", |_| true));
        assert_eq!(object.header().f.len(), 4);
    }

    #[test]
    fn a_removed_value_is_null() {
        let v = FieldValue::new(Stamp { clock: 2, device: DeviceId::BEFORE }, Value::Null);
        assert_eq!(serde_json::from_str::<FieldValue>(&serde_json::to_string(&v).unwrap()).unwrap(), v);
    }
}
