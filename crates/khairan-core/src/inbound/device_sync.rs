//! What another device of the user sends (D-023, `docs/contracts.md` §10), whatever carried it: only
//! what this version knows, of the type and the size the user could have given here. Whatever else is
//! left out, with a warning that says where it was and nothing of what it said; the rest is kept.

mod meetings;

pub(crate) use meetings::MAX_LINE_CHARS;

use super::links::valid_uid;
use super::text::is_single_line;
use super::{file_name, tags};
use crate::context::{MAX_FILE_CHARS, MAX_PROJECT_CHARS};
use crate::core::{MAX_BODY_BYTES, MAX_FOLDER_NAME_CHARS, MAX_PROJECT_NAME_CHARS};
use crate::device_sync::stamp::{DeviceId, is_centuries_away};
use crate::device_sync::state::{BODY, CONTEXT, Kind, SECRET, TRASHED};
use crate::device_sync::value::has_float;
use crate::device_sync::wire::{Object, Page};
use crate::settings::MAX_TEMPLATE_ID;
use serde_json::{Map, Value};

/// Characters of a device's name.
pub(crate) const MAX_DEVICE_NAME_CHARS: usize = 60;
/// Addresses of a device.
const MAX_ADDRESSES: usize = 16;
/// Objects a device keeps in folders of Markdown files.
const MAX_MIRRORS: usize = 1_000;
/// Things a device asks of the others at once.
pub(crate) const MAX_ASKS: usize = 100;
/// Asks of the others a device answers at once.
const MAX_ANSWERS: usize = 1_000;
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
            let fits = o.k.knows(path) && !is_centuries_away(field.s.clock) && !has_float(&field.v) && fits(o.k, &o.u, path, &field.v);
            if !fits {
                tracing::warn!("sync: a value of a {} left out ({})", o.k.as_str(), path.split('/').next().unwrap_or_default());
            }
            fits
        });
        kept.push(o);
    }
    kept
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

/// Whether `v` may be the value at `path` of the object named `uid`. No value always may.
fn fits(kind: Kind, uid: &str, path: &str, v: &Value) -> bool {
    if v.is_null() {
        return true;
    }
    if let Some((group, key)) = path.split_once('/') {
        return match (kind, group) {
            (Kind::Project | Kind::Meeting, "docs") => valid_uid(key) && document(v),
            (Kind::Note, "files") => valid_uid(key) && attachment(v),
            (Kind::Note | Kind::Meeting, "tags") => v.as_str().is_some_and(|tag| {
                tags::cleaned(tag).as_deref() == Some(tag) && tag.chars().count() <= tags::MAX_TAG_CHARS && tags::key(tag) == key
            }),
            (Kind::Meeting, _) => meetings::part_fits(group, key, v),
            _ => false,
        };
    }
    match (kind, path) {
        (_, TRASHED) => instant(v),
        (_, SECRET | "archived") => v.is_boolean(),
        (Kind::Meeting, _) => meetings::fits(path, v),
        (_, "created" | "updated" | "added" | "removed" | "pinned") => instant(v),
        (Kind::Device, "name") => line(v, MAX_DEVICE_NAME_CHARS),
        (Kind::Device, "type") => matches!(v.as_str(), Some("computer" | "phone")),
        (Kind::Device, "key") => v.as_str().and_then(key_bytes).is_some_and(|key| DeviceId::of_key(&key).to_string() == uid),
        (Kind::Device, "addresses") => v.as_array().is_some_and(|all| all.len() <= MAX_ADDRESSES && all.iter().all(address)),
        (Kind::Device, "port") => v.as_u64().is_some_and(|port| (1..=65_535).contains(&port)),
        (Kind::Device, "mirrors") => {
            v.as_array().is_some_and(|all| all.len() <= MAX_MIRRORS && all.iter().all(|uid| uid.as_str().is_some_and(valid_uid)))
        }
        (Kind::Device, "asks") => v.as_array().is_some_and(|all| all.len() <= MAX_ASKS && all.iter().all(ask)),
        (Kind::Device, "answers") => v.as_array().is_some_and(|all| all.len() <= MAX_ANSWERS && all.iter().all(answer)),
        (Kind::Project, "name") => cut_line(v, MAX_PROJECT_NAME_CHARS),
        (Kind::Project, CONTEXT) => chars(v, MAX_PROJECT_CHARS),
        (Kind::Project, "template") => line(v, MAX_TEMPLATE_ID),
        (Kind::Project, "language") | (Kind::Note, "source") => line(v, MAX_WORD_CHARS),
        (Kind::Project, "keep_days") => v.as_i64().is_some_and(|days| (0..=36_500).contains(&days)),
        (Kind::Project, "status") => members(v, &["markdown", "updated"])
            .is_some_and(|m| m.get("markdown").is_some_and(|v| chars(v, MAX_STATUS_CHARS)) && optional(m, "updated", instant)),
        (Kind::Folder, "name") => line(v, MAX_FOLDER_NAME_CHARS),
        (Kind::Folder | Kind::Note, "place") => place(v),
        (Kind::Folder, "position") => v.as_i64().is_some_and(|n| i32::try_from(n).is_ok()),
        (Kind::Note, "title") => line(v, MAX_TITLE_CHARS),
        (Kind::Note, BODY) => v.as_str().is_some_and(|s| s.len() <= MAX_BODY_BYTES + MAX_BODY_BYTES / 2),
        _ => false,
    }
}

/// A text of one line, not empty, of `max` characters at most.
fn line(v: &Value, max: usize) -> bool {
    v.as_str().is_some_and(|s| !s.trim().is_empty() && is_single_line(s) && s.chars().count() <= max)
}

/// [`line`], of what `text::single_line` cuts at `max`: its `…` comes after them.
fn cut_line(v: &Value, max: usize) -> bool {
    line(v, max + 1)
}

fn chars(v: &Value, max: usize) -> bool {
    v.as_str().is_some_and(|s| s.len() <= max || s.chars().count() <= max)
}

/// An instant, in UTC and to the second.
fn instant(v: &Value) -> bool {
    v.as_str().is_some_and(|s| s.len() == 20 && s.ends_with('Z') && khairan_protocol::parse_rfc3339(s).is_some())
}

/// The members of an object that has no other than `known`.
fn members<'a>(v: &'a Value, known: &[&str]) -> Option<&'a Map<String, Value>> {
    v.as_object().filter(|m| m.keys().all(|key| known.contains(&key.as_str())))
}

/// Whether the member `key` fits, when it is there.
fn optional(m: &Map<String, Value>, key: &str, fits: impl Fn(&Value) -> bool) -> bool {
    m.get(key).is_none_or(fits)
}

/// `{"in": folder}` or `{"project": project}`.
fn place(v: &Value) -> bool {
    members(v, &["in", "project"]).is_some_and(|m| m.len() == 1 && m.values().all(|uid| uid.as_str().is_some_and(valid_uid)))
}

fn address(v: &Value) -> bool {
    members(v, &["kind", "value"]).is_some_and(|m| {
        matches!(m.get("kind").and_then(Value::as_str), Some("wifi" | "tailscale" | "name")) && m.get("value").is_some_and(|v| line(v, 255))
    })
}

/// A summary asked of a computer.
fn ask(v: &Value) -> bool {
    let word = |m: &Map<String, Value>, key: &str, fits: fn(&str) -> bool| m.get(key).and_then(Value::as_str).is_some_and(fits);
    members(v, &["id", "report", "to", "at"]).is_some_and(|m| {
        word(m, "id", valid_uid)
            && word(m, "report", valid_uid)
            && word(m, "to", |id| named(Kind::Device, id))
            && m.get("at").is_some_and(instant)
    })
}

/// What became of one.
fn answer(v: &Value) -> bool {
    members(v, &["ask", "state"]).is_some_and(|m| {
        m.get("ask").and_then(Value::as_str).is_some_and(valid_uid)
            && matches!(m.get("state").and_then(Value::as_str), Some("writing" | "written" | "failed"))
    })
}

fn size(v: &Value) -> bool {
    v.as_u64().is_some_and(|n| n <= crate::memo_files::MAX_BYTES as u64)
}

fn document(v: &Value) -> bool {
    members(v, &["name", "kind", "size", "text", "truncated", "added"]).is_some_and(|m| {
        m.get("name").is_some_and(|v| cut_line(v, MAX_DOC_NAME_CHARS))
            && m.get("kind").is_some_and(|v| line(v, MAX_WORD_CHARS))
            && optional(m, "size", size)
            && m.get("text").is_some_and(|v| chars(v, MAX_FILE_CHARS.max(MAX_PROJECT_CHARS)))
            && optional(m, "truncated", Value::is_boolean)
            && optional(m, "added", instant)
    })
}

fn attachment(v: &Value) -> bool {
    members(v, &["name", "mime", "size", "sha256", "added", "as"]).is_some_and(|m| {
        let name = m.get("name").and_then(Value::as_str);
        // Its content is not here yet: a sound or a video is told by its name, then by what it holds.
        name.is_some_and(|name| file_name::checked(name).is_ok_and(|checked| checked == name) && !super::recording::is_recording(name, &[]))
            && m.get("mime").and_then(Value::as_str).is_some_and(media_type)
            && m.get("size").is_some_and(size)
            && m.get("sha256").and_then(Value::as_str).and_then(key_bytes).is_some()
            && optional(m, "added", instant)
            && optional(m, "as", |v| {
                v.as_array().is_some_and(|all| all.len() <= MAX_SHOWN_AS && all.iter().all(|path| line(path, MAX_PATH_CHARS)))
            })
    })
}

fn media_type(s: &str) -> bool {
    let word = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b".+-".contains(&b));
    s.len() <= 127 && s.split_once('/').is_some_and(|(a, b)| word(a) && word(b))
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

    #[test]
    fn a_page_keeps_what_has_a_name() {
        let header = |k, u: &str| Header { k, u: u.into(), d: None, f: BTreeMap::new() };
        let announced = Page {
            epoch: "e".into(),
            objects: vec![header(Kind::Note, UID), header(Kind::Note, "3"), header(Kind::Project, &UID.to_uppercase())],
            next: 3,
            left: 0,
        };
        assert_eq!(page(&announced).objects, [header(Kind::Note, UID)]);
        assert_eq!(page(&announced).next, 3);
    }
}
