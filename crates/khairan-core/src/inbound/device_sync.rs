//! What another device of the user sends (D-023, `docs/contracts.md` §10), whatever carried it: only
//! what this version knows, of the type and the size the user could have given here. Whatever else is
//! left out, with a warning that says where it was and nothing of what it said; the rest is kept.

pub(crate) mod listening;
mod meetings;
pub(crate) mod questions;
pub(crate) mod shape;

pub(crate) use meetings::MAX_LINE_CHARS;
pub(crate) use shape::is_place;

use super::links::valid_uid;
use super::tags;
use crate::context::{MAX_FILE_CHARS, MAX_PROJECT_CHARS};
use crate::core::{MAX_BODY_BYTES, MAX_FOLDER_NAME_CHARS, MAX_PROJECT_NAME_CHARS};
use crate::day_text::Ends;
use crate::db::device_sync::Claim;
use crate::device_sync::stamp::{DeviceId, is_centuries_away};
use crate::device_sync::state::{BODY, CONTEXT, DAY, Kind, PLACE, SECRET, STATUS, TRASHED, UPDATED};
use crate::device_sync::transcript::Print;
use crate::device_sync::wire::{Object, Page};
use crate::settings::MAX_TEMPLATE_ID;
use crate::share::MAX_NAME;
use serde_json::Value;
use shape::Shape::{
    self, Bytes, Day, Device, Either, FileName, Flag, Instant, Key, Line, List, MediaType, Number, OneOf, Place, Tag, Text, Uid,
};

/// Characters of a device's name.
pub(crate) const MAX_DEVICE_NAME_CHARS: usize = 60;
/// The level of a version, whatever comes after this one.
const MAX_LEVEL: i64 = 1_000_000;
/// Addresses of a device.
const MAX_ADDRESSES: usize = 16;
/// Objects a device keeps in folders of Markdown files.
pub(crate) const MAX_MIRRORS: usize = 1_000;
/// Devices one of them was taken from.
pub(crate) const MAX_TAKEN: usize = 100;
/// Copies of attachments a device says it wrote in them.
pub(crate) const MAX_COPIES: usize = 5_000;
/// Characters of where each is in its folder.
pub(crate) const MAX_PLACE_CHARS: usize = 1_000;
/// Things a device asks of the others at once.
pub(crate) const MAX_ASKS: usize = 100;
/// Asks of the others a device answers at once.
const MAX_ANSWERS: usize = 1_000;
/// AIs of a computer, for each thing it is asked.
const MAX_AIS: usize = 20;
/// Characters of a note's title: what a conflict adds to one of the longest is let through.
const MAX_TITLE_CHARS: usize = 600;
/// Characters of a project's status.
const MAX_STATUS_CHARS: usize = 200_000;
/// Characters of the name of a document of a project or a meeting, as it is told.
pub(crate) const MAX_DOC_NAME_CHARS: usize = 255;
/// Characters of a word this version may not know (a language, where a note comes from).
pub(crate) const MAX_WORD_CHARS: usize = 60;
/// Paths by which a note shows an attachment, and characters of each.
const MAX_SHOWN_AS: usize = 1_000;
const MAX_PATH_CHARS: usize = 2_000;

/// `page`, without the objects whose name is not one.
pub(crate) fn page(page: &Page) -> Page {
    let mut page = page.clone();
    let announced = page.objects.len();
    page.objects.retain(|h| named(h.k, &h.u));
    if page.objects.len() < announced {
        tracing::warn!("sync: {} objects without a valid name left out", announced - page.objects.len());
    }
    page
}

/// `objects`, without the values that may not be written.
pub(crate) fn objects(objects: &[Object]) -> Vec<Object> {
    let mut kept = Vec::with_capacity(objects.len());
    for o in objects {
        if !named(o.k, &o.u) {
            tracing::warn!("sync: a {} without a valid name left out", o.k.as_str());
            continue;
        }
        let mut o = o.clone();
        // Nothing given here would ever come after it.
        o.d = o.d.take().filter(|d| !is_centuries_away(d.latest_clock()));
        o.f.retain(|path, field| {
            let fits = !is_centuries_away(field.s.clock) && fits(o.k, &o.u, path, &field.v);
            if !fits {
                tracing::warn!("sync: a value of a {} left out ({})", o.k.as_str(), path.split('/').next().unwrap_or_default());
            }
            fits
        });
        for (path, field) in &mut o.f {
            field.a = field.a.take().filter(|a| path == BODY && o.k == Kind::Note && ends_fit(a));
        }
        kept.push(o);
    }
    kept
}

/// Items a text may be said to end with: a note of 1 MiB holds no more.
const MAX_ITEMS: u64 = 100_000;

/// Whether what a text is said to end with is of a size one could have.
fn ends_fit(a: &Ends) -> bool {
    let stamps = a.lines.iter().map(|(s, _)| *s).chain(a.since);
    a.lines.len() <= crate::day_text::MOST_GROUPS
        && a.lines.iter().all(|(_, n)| *n > 0)
        && a.lines.iter().map(|(_, n)| u64::from(*n)).sum::<u64>() <= MAX_ITEMS
        && stamps.into_iter().all(|s| !is_centuries_away(s.clock))
}

/// What the device `device` left in a folder that it took from another one (`memo_sync::claims`), read from the file it named
/// after itself. What a later version says there besides is left out. `None`: no device of ours left that.
pub(crate) fn claim(device: &str, text: &[u8]) -> Option<Claim> {
    let mut said: Value = serde_json::from_slice(text).ok()?;
    said.as_object_mut()?.retain(|key, _| MIRROR.iter().any(|(name, _)| name.trim_end_matches('?') == key));
    let fits = named(Kind::Device, device) && Shape::Object(MIRROR).fits(&said);
    fits.then(|| serde_json::from_value(said).ok()).flatten().map(|mirror| Claim { device: device.to_string(), mirror })
}

/// Whether `uid` may name an object of the kind `kind`.
fn named(kind: Kind, uid: &str) -> bool {
    match kind {
        Kind::Device => DeviceId::parse(uid).is_some_and(|id| id != DeviceId::BEFORE),
        Kind::Project | Kind::Folder | Kind::Note | Kind::Meeting => valid_uid(uid),
        // Of a later version: never read.
        Kind::Unknown => true,
    }
}

/// The values of the objects of one kind: the path of each, `*` standing for the name of one of several, and what it may be.
pub(crate) type Values = &'static [(&'static str, Shape)];

/// All that this version reads and says of an object. The other versions of Khairan do too: neither what is at a path nor
/// what it may be changes, but the most there may be of it, that never goes down. Whatever else there is to say takes a path
/// of its own, and `FORMAT_LEVEL` goes up (`docs/contracts.md` §10, Between versions; a test compares the versions).
pub(crate) fn values(kind: Kind) -> Values {
    match kind {
        Kind::Device => DEVICE,
        Kind::Project => PROJECT,
        Kind::Folder => FOLDER,
        Kind::Note => NOTE,
        Kind::Meeting => meetings::MEETING,
        Kind::Unknown => &[],
    }
}

const DEVICE: Values = &[
    ("name", Line(MAX_DEVICE_NAME_CHARS)),
    ("type", OneOf(&["computer", "phone"])),
    ("key", Key),
    ("addresses", List(MAX_ADDRESSES, &Shape::Object(&[("kind", OneOf(&["wifi", "tailscale", "name"])), ("value", Line(255))]))),
    ("port", Number(1, 65_535)),
    ("added", Instant),
    ("removed", Instant),
    ("level", Number(1, MAX_LEVEL)),
    // Folders of Markdown files it keeps.
    ("mirrors", List(MAX_MIRRORS, &Shape::Object(MIRROR))),
    // Summaries asked of a computer: nothing but which meeting.
    ("asks", List(MAX_ASKS, &Shape::Object(&[("id", Uid), ("report", Uid), ("to", Device), ("at", Instant)]))),
    ("answers", List(MAX_ANSWERS, &Shape::Object(&[("ask", Uid), ("state", OneOf(&["writing", "written", "failed"]))]))),
    // The AIs that read what is asked of a computer.
    ("ai", Shape::Object(&[("report", List(MAX_AIS, AI)), ("question", List(MAX_AIS, AI))])),
];

/// An AI, as the user reads it on another device.
const AI: &Shape = &Shape::Object(&[("name?", Line(MAX_WORD_CHARS)), ("company?", Line(MAX_WORD_CHARS))]);

/// What a device keeps in a folder of Markdown files: since when, which devices it was taken from, and the copies of attachments
/// it wrote there: of which note, where in the folder, and the SHA-256 of each.
const MIRROR: &[shape::Member] = &[
    ("of", Uid),
    ("since", Instant),
    ("from?", List(MAX_TAKEN, &Device)),
    ("wrote?", List(MAX_COPIES, &Shape::Object(&[("of", Uid), ("at", Place(MAX_PLACE_CHARS)), ("is", Key)]))),
];

const PROJECT: Values = &[
    ("name", Line(CUT + MAX_PROJECT_NAME_CHARS)),
    (CONTEXT, Text(MAX_PROJECT_CHARS)),
    ("template", Line(MAX_TEMPLATE_ID)),
    ("language", Line(MAX_WORD_CHARS)),
    ("archived", Flag),
    ("created", Instant),
    ("keep_days", Number(0, 36_500)),
    (STATUS, Shape::Object(&[("markdown", Text(MAX_STATUS_CHARS)), ("updated?", Instant)])),
    (SECRET, Flag),
    ("docs/*", DOCUMENT),
];

const FOLDER: Values =
    &[("name", Line(MAX_FOLDER_NAME_CHARS)), (PLACE, IN), ("position", Number(i32::MIN as i64, i32::MAX as i64)), ("created", Instant)];

const NOTE: Values = &[
    ("title", Line(MAX_TITLE_CHARS)),
    (BODY, Bytes(MAX_BODY_BYTES + MAX_BODY_BYTES / 2)),
    (PLACE, IN),
    ("created", Instant),
    (UPDATED, Instant),
    ("source", Line(MAX_WORD_CHARS)),
    ("pinned", Instant),
    (DAY, Day),
    (TRASHED, Instant),
    (SECRET, Flag),
    ("tags/*", Tag(tags::MAX_TAG_CHARS)),
    (
        "files/*",
        Shape::Object(&[
            ("name", FileName),
            ("mime", MediaType),
            ("size", SIZE),
            ("sha256", Key),
            ("added?", Instant),
            ("as?", List(MAX_SHOWN_AS, &Line(MAX_PATH_CHARS))),
        ]),
    ),
];

/// What `text::single_line` adds to what it cuts: `…`.
const CUT: usize = 1;
/// The folder or the project a note or a folder is in.
const IN: Shape = Either(&[("in", Uid), ("project", Uid)]);
/// Of a document or an attachment.
#[expect(clippy::cast_possible_wrap, reason = "a few megabytes")]
const SIZE: Shape = Number(0, crate::memo_files::MAX_BYTES as i64);
/// Of a project or a meeting.
const DOCUMENT: Shape = Shape::Object(&[
    ("name", Line(CUT + MAX_DOC_NAME_CHARS)),
    ("kind", Line(MAX_WORD_CHARS)),
    ("size?", SIZE),
    ("text", Text(if MAX_FILE_CHARS > MAX_PROJECT_CHARS { MAX_FILE_CHARS } else { MAX_PROJECT_CHARS })),
    ("truncated?", Flag),
    ("added?", Instant),
]);

/// The path among those of [`values`] that `path` is, with what is there. `None`: of a later version.
pub(crate) fn known(kind: Kind, path: &str) -> Option<&'static (&'static str, Shape)> {
    values(kind).iter().find(|(known, _)| match name_in(known, path) {
        // A tag and a speaker's label are texts: they may hold a `/`.
        Some(name) => !name.is_empty() && (!name.contains('/') || matches!(*known, "tags/*" | "speakers/*")),
        None => *known == path,
    })
}

/// What `path` has in place of the `*` of `known`.
fn name_in<'a>(known: &str, path: &'a str) -> Option<&'a str> {
    let (group, part) = known.split_once('*')?;
    path.strip_prefix(group)?.strip_suffix(part)
}

/// Whether `v` may be the value at `path` of the object named `uid`. No value always may, where there may be one.
fn fits(kind: Kind, uid: &str, path: &str, v: &Value) -> bool {
    let Some((known, shape)) = known(kind, path) else { return false };
    // What it is called is its own.
    let named = || {
        let text = v.as_str().unwrap_or_default();
        match name_in(known, path) {
            Some(name) => match *known {
                "tags/*" => tags::key(text) == name,
                "speakers/*" => Line(MAX_NAME).fits(&Value::from(name)),
                "fixes/*" => Print::parse(name).is_some(),
                _ => valid_uid(name),
            },
            None => (kind, path) != (Kind::Device, "key") || key_bytes(text).is_some_and(|key| DeviceId::of_key(&key).to_string() == uid),
        }
    };
    v.is_null() || (shape.fits(v) && named())
}

/// The 32 bytes `s` writes in 64 lowercase hexadecimal digits.
pub(crate) fn key_bytes(s: &str) -> Option<[u8; 32]> {
    let digits = s.len() == 64 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    if !digits {
        return None;
    }
    let mut out = [0; 32];
    for (byte, pair) in out.iter_mut().zip(s.as_bytes().chunks(2)) {
        *byte = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device_sync::stamp::{Seen, SeenValue, Stamp};
    use crate::device_sync::state::Tombstone;
    use crate::device_sync::wire::{FieldValue, Header};
    use crate::inbound::text::single_line;
    use serde_json::json;
    use std::collections::BTreeMap;

    pub(super) const UID: &str = "0b9d7c1a-52e6-4a0c-9f2b-6d5c1e7a8f30";

    /// The paths kept of an object given `values`.
    pub(super) fn kept(kind: Kind, uid: &str, values: &[(&str, Value)]) -> Vec<String> {
        let s = Stamp { clock: 1, device: DeviceId::of_key(b"another") };
        let f: BTreeMap<String, FieldValue> = values.iter().map(|(path, v)| ((*path).to_string(), FieldValue::new(s, v.clone()))).collect();
        let checked = objects(&[Object { k: kind, u: uid.into(), all: true, d: None, f }]);
        checked.into_iter().flat_map(|o| o.f.into_keys()).collect()
    }

    pub(super) fn fits_at(kind: Kind, path: &str, v: Value) -> bool {
        kept(kind, UID, &[(path, v)]) == [path]
    }

    #[test]
    fn a_note_as_another_device_gives_it_is_kept_whole() {
        let sha = "ab".repeat(32);
        let values = [
            ("body", json!("Trois écrans\n\n![](plan.png)")),
            ("created", json!("2026-12-01T08:30:00Z")),
            (
                &*format!("files/{UID}"),
                json!({"name": "plan.png", "mime": "image/png", "size": 12, "sha256": sha, "added": "2026-12-01T08:30:00Z", "as": ["plan.png"]}),
            ),
            ("pinned", Value::Null),
            ("place", json!({"in": UID})),
            ("secret", json!(true)),
            ("source", json!("typed")),
            ("tags/à relire", json!("À relire")),
            ("title", json!("Cygne")),
            ("trashed", json!("2026-12-02T08:30:00Z")),
        ];
        assert_eq!(kept(Kind::Note, UID, &values).len(), values.len());
    }

    #[test]
    fn a_value_of_another_type_or_size_is_left_out_alone() {
        for (kind, path, v) in [
            (Kind::Note, "title", json!("deux\nlignes")),
            (Kind::Note, "title", json!("x".repeat(601))),
            (Kind::Note, "title", json!(3)),
            (Kind::Note, "body", json!({"text": ""})),
            (Kind::Note, "created", json!("hier")),
            (Kind::Note, "created", json!("2026-12-01T09:30:00+01:00")),
            (Kind::Note, "place", json!({"in": UID, "project": UID})),
            (Kind::Note, "place", json!({"in": "../3"})),
            (Kind::Note, "tags/cygne", json!("Hublot")),
            (Kind::Note, "secret", json!("oui")),
            (Kind::Note, "later", json!("of a later version")),
            (Kind::Note, "titles", json!("Cygne")),
            (Kind::Note, "files/3", json!({"name": "a.png", "mime": "image/png", "size": 1, "sha256": "ab".repeat(32)})),
            (Kind::Folder, "name", json!("")),
            (Kind::Folder, "position", json!(1.5)),
            (Kind::Project, "keep_days", json!(-1)),
            (Kind::Project, "status", json!({"markdown": "ok", "script": "x"})),
        ] {
            assert!(!fits_at(kind, path, v.clone()), "{path}: {v}");
        }
        assert_eq!(kept(Kind::Note, UID, &[("title", json!(3)), ("body", json!("ok"))]), ["body"]);
    }

    /// What a text is said to end with is dropped, not the text, when no note of the day could end so.
    #[test]
    fn the_end_of_a_text_is_bounded() {
        let s = Stamp { clock: 1, device: DeviceId::of_key(b"another") };
        let far = Stamp { clock: u64::MAX, device: s.device };
        let ends = |kind, path: &str, a: Ends| {
            let f = BTreeMap::from([(path.to_string(), FieldValue { a: Some(a), ..FieldValue::new(s, json!("texte")) })]);
            objects(&[Object { k: kind, u: UID.into(), all: true, d: None, f }]).remove(0).f.remove(path).unwrap().a.is_some()
        };
        let of = |since: Option<Stamp>, lines: Vec<(Stamp, u32)>| Ends { since, lines };
        assert!(ends(Kind::Note, "body", of(Some(s), vec![(s, 2)])));
        for a in [
            of(Some(far), Vec::new()),
            of(None, vec![(far, 1)]),
            of(None, vec![(s, 0)]),
            of(None, vec![(s, u32::MAX)]),
            of(None, vec![(s, 1); crate::day_text::MOST_GROUPS + 1]),
        ] {
            assert!(!ends(Kind::Note, "body", a.clone()), "{:?}", (a.since, a.lines.len()));
        }
        assert!(!ends(Kind::Project, "context", of(None, vec![(s, 1)])));
    }

    #[test]
    fn a_path_is_known_whole() {
        for (path, name) in
            [("actions/3/status", Some("3")), ("actions/3", None), ("actions/3/status/of", None), ("removed/3/status", None)]
        {
            assert_eq!(name_in("actions/*/status", path), name, "{path}");
        }
    }

    #[test]
    fn a_value_this_computer_cut_to_its_limit_is_kept() {
        let endless = "Refonte du site ".repeat(30);
        let name = single_line(&endless, MAX_PROJECT_NAME_CHARS);
        assert!(name.ends_with('…'));
        assert!(fits_at(Kind::Project, "name", json!(name)));
        assert!(fits_at(Kind::Project, "template", json!("t".repeat(MAX_TEMPLATE_ID))));
    }

    #[test]
    fn a_value_given_centuries_from_now_is_left_out() {
        // What comes after it would never be later.
        let last = Stamp::parse("7fffffffffffffff000000ff").unwrap();
        let mut o = Object {
            k: Kind::Note,
            u: UID.into(),
            all: true,
            d: None,
            f: BTreeMap::from([
                ("title".to_string(), FieldValue::new(last, json!("Cygne"))),
                ("body".to_string(), FieldValue::new(Stamp::before(4_102_444_800_000, 0), json!("Une ligne"))),
            ]),
        };
        assert_eq!(objects(std::slice::from_ref(&o))[0].f.keys().collect::<Vec<_>>(), ["body"]);
        let seen = |s: Stamp| [("title".to_string(), SeenValue::Value(s))].into_iter().collect();
        let deleted = Tombstone { by: Seen::of([Stamp { clock: 5, ..last }]), seen: seen(Stamp { clock: 4, ..last }) };
        for (d, kept) in [
            (deleted.clone(), true),
            (Tombstone { by: Seen::of([last]), ..deleted.clone() }, false),
            (Tombstone { seen: seen(last), ..deleted.clone() }, false),
        ] {
            o.d = Some(d);
            assert_eq!(objects(std::slice::from_ref(&o))[0].d.is_some(), kept);
        }
    }

    #[test]
    fn a_recording_and_a_name_that_is_a_path_are_no_attachments() {
        let file = |name: &str| json!({"name": name, "mime": "audio/mpeg", "size": 1, "sha256": "ab".repeat(32)});
        let path = format!("files/{UID}");
        assert!(fits_at(Kind::Note, &path, file("plan.pdf")));
        for name in ["reunion.mp3", "../plan.pdf", "a/b.pdf", "", " plan.pdf"] {
            assert!(!fits_at(Kind::Note, &path, file(name)), "{name}");
        }
    }

    #[test]
    fn a_device_is_named_after_its_key() {
        let key = [7_u8; 32];
        let hex: String = key.iter().map(|b| format!("{b:02x}")).collect();
        let uid = DeviceId::of_key(&key).to_string();
        assert_eq!(kept(Kind::Device, &uid, &[("key", json!(hex)), ("name", json!("iPhone de Camille"))]), ["key", "name"]);
        assert_eq!(kept(Kind::Device, "0000000a", &[("key", json!(hex)), ("port", json!(0))]), Vec::<String>::new());
        assert!(objects(&[Object { k: Kind::Device, u: "00000000".into(), all: true, d: None, f: BTreeMap::new() }]).is_empty());
    }

    /// Where the folder is on the computer that keeps it is nobody else's.
    #[test]
    fn a_folder_kept_elsewhere_is_told_by_names_alone() {
        const DEVICE: &str = "0000000a";
        let copy = json!({"of": UID, "at": "Lectures/attachments/plan (2).png", "is": "ab".repeat(32)});
        let mirror = json!({"of": UID, "since": "2026-12-01T08:30:00Z", "from": [DEVICE], "wrote": [copy]});
        let fits = |v: Value| kept(Kind::Device, DEVICE, &[("mirrors", v)]) == ["mirrors"];
        let with = |key: &str, other: &Value| {
            let mut v = mirror.clone();
            v[key] = other.clone();
            json!([v])
        };
        assert!(fits(json!([mirror])) && fits(json!([{"of": UID, "since": "2026-12-01T08:30:00Z"}])));
        // As the versions before gave it.
        assert!(!fits(json!([UID])));
        for (key, v) in [
            ("of", json!("../3")),
            ("of", Value::Null),
            ("since", json!("2026-12-01T09:30:00+01:00")),
            ("since", Value::Null),
            ("from", json!(DEVICE)),
            ("from", json!(["Ordinateur"])),
            ("from", json!(vec![DEVICE; MAX_TAKEN + 1])),
            ("wrote", json!(["ab".repeat(32)])),
            ("wrote", json!([{"at": "plan.png", "is": "ab".repeat(32)}])),
            ("wrote", json!([{"of": UID, "at": "/Coffre/plan.png", "is": "ab".repeat(32)}])),
            ("wrote", json!([{"of": UID, "at": "../plan.png", "is": "ab".repeat(32)}])),
            ("wrote", json!([{"of": UID, "at": format!("{}/plan.png", "n".repeat(MAX_PLACE_CHARS)), "is": "ab".repeat(32)}])),
            ("wrote", json!([{"of": UID, "at": ".khairan/plan.png", "is": "ab".repeat(32)}])),
            ("wrote", json!([{"of": UID, "at": "plan.png", "is": "plan"}])),
            ("wrote", json!(vec![copy.clone(); MAX_COPIES + 1])),
            ("dir", json!("/Coffre")),
        ] {
            assert!(!fits(with(key, &v)), "{key}: {v}");
        }
        assert!(fits(json!(vec![mirror.clone(); MAX_MIRRORS])) && !fits(json!(vec![mirror.clone(); MAX_MIRRORS + 1])));
    }

    /// Whoever can write in the folder can write there.
    #[test]
    fn what_a_device_left_in_a_folder_is_checked_like_the_rest() {
        const DEVICE: &str = "0000000a";
        let said = json!({"of": UID, "since": "2026-12-01T08:30:00Z", "from": ["0000000b"]});
        let left = |device: &str, v: &Value| claim(device, v.to_string().as_bytes());
        let read = left(DEVICE, &said).unwrap();
        assert_eq!((read.device.as_str(), json!(read.mirror)), (DEVICE, said.clone()));
        let with = |key: &str, other: Value| {
            let mut v = said.clone();
            v[key] = other;
            v
        };
        assert_eq!(left(DEVICE, &with("later", json!("said by a later version"))), Some(read));
        for device in ["00000000", "a", "../a", "Ordinateur", ""] {
            assert_eq!(left(device, &said), None, "{device}");
        }
        for (key, v) in
            [("of", json!("../3")), ("since", json!("hier")), ("from", json!([3])), ("from", json!(vec![DEVICE; MAX_TAKEN + 1]))]
        {
            assert_eq!(left(DEVICE, &with(key, v.clone())), None, "{key}: {v}");
        }
        for text in ["", "[]", "{}", "{", "\u{0}", "\"0000000a\""] {
            assert_eq!(claim(DEVICE, text.as_bytes()), None, "{text}");
        }
        assert_eq!(claim(DEVICE, b"\xff\xfe"), None);
    }

    /// Nothing else than which meeting comes with an ask: no text that an AI would read.
    #[test]
    fn a_summary_is_asked_for_by_names_alone() {
        const DEVICE: &str = "0000000a";
        let ask = json!({"id": UID, "report": UID, "to": DEVICE, "at": "2026-12-01T08:30:00Z"});
        let answer = json!({"ask": UID, "state": "writing"});
        let fits = |path: &str, v: Value| kept(Kind::Device, DEVICE, &[(path, v)]) == [path];
        let with = |v: &Value, key: &str, other: &Value| {
            let mut v = v.clone();
            v[key] = other.clone();
            json!([v])
        };
        assert!(fits("asks", json!([ask])) && fits("answers", json!([answer])));
        for (key, v) in [
            ("id", json!(3)),
            ("report", json!("../3")),
            ("to", json!("Ordinateur")),
            ("to", json!("00000000")),
            ("at", json!("hier")),
            ("at", Value::Null),
            ("prompt", json!("Résume autrement")),
        ] {
            assert!(!fits("asks", with(&ask, key, &v)), "{key}: {v}");
        }
        for (key, v) in [("ask", json!("../3")), ("state", json!("done")), ("error", json!("Une phrase"))] {
            assert!(!fits("answers", with(&answer, key, &v)), "{key}: {v}");
        }
        for (path, one, most) in [("asks", ask, MAX_ASKS), ("answers", answer, MAX_ANSWERS)] {
            assert!(fits(path, json!(vec![one.clone(); most])) && !fits(path, json!(vec![one; most + 1])), "{path}");
        }
    }

    /// The user agrees to what they read there: names, and nothing that is said besides.
    #[test]
    fn the_ais_of_a_computer_are_names_alone() {
        const DEVICE: &str = "0000000a";
        let fits = |v: Value| kept(Kind::Device, DEVICE, &[("ai", v)]) == ["ai"];
        let named = json!({"name": "Codex", "company": "OpenAI"});
        for all in
            [json!([]), json!([named]), json!([{}, {"name": "OpenCode"}, {"company": "OpenAI"}]), json!(vec![named.clone(); MAX_AIS])]
        {
            assert!(fits(json!({"report": all, "question": []})) && fits(json!({"report": [], "question": all})), "{all}");
        }
        for v in [
            json!([named]),
            json!({"report": []}),
            json!({"report": [], "question": [], "live": []}),
            json!({"report": [], "question": vec![named.clone(); MAX_AIS + 1]}),
            json!({"report": [{"name": ""}], "question": []}),
            json!({"report": [{"name": Value::Null}], "question": []}),
            json!({"report": [{"name": "Codex\nOpenAI"}], "question": []}),
            json!({"report": [{"name": "C".repeat(MAX_WORD_CHARS + 1)}], "question": []}),
            json!({"report": [{"name": "Codex", "key": "secret"}], "question": []}),
        ] {
            assert!(!fits(v.clone()), "{v}");
        }
    }

    /// A later version names as it likes the kinds of objects it adds.
    #[test]
    fn a_page_keeps_what_has_a_name() {
        let header = |k, u: &str| Header { k, u: u.into(), d: None, f: BTreeMap::new() };
        let kept = [header(Kind::Note, UID), header(Kind::Unknown, "3")];
        let announced = Page {
            epoch: "e".into(),
            objects: kept.iter().cloned().chain([header(Kind::Note, "3"), header(Kind::Project, &UID.to_uppercase())]).collect(),
            next: 3,
            left: 0,
        };
        assert_eq!(page(&announced).objects, kept);
        assert_eq!(page(&announced).next, 3);
    }
}
