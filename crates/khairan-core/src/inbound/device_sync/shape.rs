//! What a value that another device sends may be, said as data: the checks follow it, and the tests compare it with what
//! each released version reads and says (`db/device_sync/versions_tests.rs`; `docs/contracts.md` §10, Between versions).

use super::super::links::valid_uid;
use super::super::text::is_single_line;
use super::super::url::checked_url;
use super::super::{file_name, recording, tags};
use super::{key_bytes, named};
use crate::device_sync::state::Kind;
use crate::device_sync::transcript::Print;
use crate::memo_import::normalize_confined_path;
use crate::share::{LINK_SCHEMES, MAX_URL};
use serde_json::Value;

/// What a value may be. The lengths are in characters.
#[derive(Debug)]
pub(crate) enum Shape {
    /// `true` or `false`.
    Flag,
    /// `true`, and nothing else.
    True,
    /// A whole number, from the first of these to the second. No value has any other: two devices could read back differently one
    /// with decimals.
    Number(i64, i64),
    /// In UTC and to the second.
    Instant,
    /// A day of the calendar, `YYYY-MM-DD`.
    Day,
    /// The name of an object on every device.
    Uid,
    /// The name of a device.
    Device,
    /// 32 bytes, in 64 lowercase hexadecimal digits.
    Key,
    /// What names a sentence, next to its number.
    Print,
    /// One of these words.
    OneOf(&'static [&'static str]),
    /// A text of one line, not empty.
    Line(usize),
    /// Any text.
    Text(usize),
    /// Any text, of that many bytes.
    Bytes(usize),
    Tag(usize),
    /// The name of an attachment, not of a recording: its content is not here yet, a sound or a video is told by its name,
    /// then by what it holds.
    FileName,
    MediaType,
    /// The address of a page.
    Link,
    /// Where a file is in a folder ([`is_place`]).
    Place(usize),
    /// That many of them at most.
    List(usize, &'static Shape),
    /// These members and no other. One whose name ends with `?` may be missing.
    Object(&'static [Member]),
    /// One of these members, alone.
    Either(&'static [Member]),
}

pub(crate) type Member = (&'static str, Shape);

impl Shape {
    pub(super) fn fits(&self, v: &Value) -> bool {
        let is = |fits: &dyn Fn(&str) -> bool| v.as_str().is_some_and(fits);
        match self {
            Shape::Flag => v.is_boolean(),
            Shape::True => v.as_bool() == Some(true),
            Shape::Number(from, to) => v.as_i64().is_some_and(|n| (*from..=*to).contains(&n)),
            Shape::Instant => is(&|s| s.len() == 20 && s.ends_with('Z') && khairan_protocol::parse_rfc3339(s).is_some()),
            Shape::Day => is(&|s| s.parse::<jiff::civil::Date>().is_ok_and(|day| day.to_string() == s)),
            Shape::Uid => is(&valid_uid),
            Shape::Device => is(&|s| named(Kind::Device, s)),
            Shape::Key => is(&|s| key_bytes(s).is_some()),
            Shape::Print => is(&|s| Print::parse(s).is_some()),
            Shape::OneOf(words) => is(&|s| words.contains(&s)),
            Shape::Line(max) => is(&|s| !s.trim().is_empty() && is_single_line(s) && is_of(s, *max)),
            Shape::Text(max) => is(&|s| is_of(s, *max)),
            Shape::Bytes(max) => is(&|s| s.len() <= *max),
            Shape::Tag(max) => is(&|s| tags::cleaned(s).as_deref() == Some(s) && is_of(s, *max)),
            Shape::FileName => is(&|s| file_name::checked(s).is_ok_and(|checked| checked == s) && !recording::is_recording(s, &[])),
            Shape::MediaType => is(&is_a_media_type),
            Shape::Place(max) => is(&|s| is_place(s, *max)),
            Shape::Link => is(&|s| checked_url(s, MAX_URL, LINK_SCHEMES).as_deref() == Some(s)),
            Shape::List(max, each) => v.as_array().is_some_and(|all| all.len() <= *max && all.iter().all(|v| each.fits(v))),
            Shape::Object(members) => have(v, members) && members.iter().all(|(name, _)| name.ends_with('?') || v.get(name).is_some()),
            Shape::Either(members) => have(v, members) && v.as_object().is_some_and(|m| m.len() == 1),
        }
    }
}

/// Whether `v` has none but these `members`, each as it may be.
fn have(v: &Value, members: &[Member]) -> bool {
    let known = |key: &str| members.iter().find(|(name, _)| name.strip_suffix('?').unwrap_or(name) == key);
    v.as_object().is_some_and(|m| m.iter().all(|(key, v)| known(key).is_some_and(|(_, shape)| shape.fits(v))))
}

/// Whether `s`, of `max` characters at most, is the path of a file from a folder that it is in, or below, and not hidden there.
pub(crate) fn is_place(s: &str, max: usize) -> bool {
    is_of(s, max) && normalize_confined_path("", s).as_deref() == Some(s)
}

/// Whether `s` has `max` characters at most.
pub(super) fn is_of(s: &str, max: usize) -> bool {
    s.len() <= max || s.chars().count() <= max
}

fn is_a_media_type(s: &str) -> bool {
    let word = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b".+-".contains(&b));
    s.len() <= 127 && s.split_once('/').is_some_and(|(a, b)| word(a) && word(b))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const UID: &str = "0b9d7c1a-52e6-4a0c-9f2b-6d5c1e7a8f30";
    const NAMED: &[Member] = &[("id", Shape::Uid), ("as?", Shape::Text(3))];
    const EITHER: &[Member] = &[("in", Shape::Uid), ("project", Shape::Uid)];

    /// Each with what it lets through, up to its limits, then what comes nearest to it and is not one.
    #[test]
    fn each_lets_through_what_it_says_and_nothing_else() {
        let key = "0a".repeat(32);
        let long = |n: usize| json!(format!("image/{}", "b".repeat(n)));
        let cases = [
            (Shape::Flag, vec![json!(true), json!(false)], vec![json!(0), json!("true")]),
            (Shape::True, vec![json!(true)], vec![json!(false)]),
            (Shape::Number(1, 5), vec![json!(1), json!(5)], vec![json!(0), json!(6), json!(2.5), json!("3")]),
            (
                Shape::Instant,
                vec![json!("2026-12-01T08:30:00Z")],
                vec![json!("2026-12-01T08:30:00.5Z"), json!("2026-12-01T08:30:00z"), json!("2026-13-01T08:30:00Z")],
            ),
            (
                Shape::Day,
                vec![json!("2026-12-01"), json!("2028-02-29")],
                vec![json!("2026-02-29"), json!("2026-12-1"), json!("20261201"), json!("2026-12-01T00:00"), json!("+002026-12-01")],
            ),
            (Shape::Uid, vec![json!(UID)], vec![json!(UID.to_uppercase()), json!("3")]),
            (Shape::Device, vec![json!("0a1b2c3d")], vec![json!("00000000"), json!("0A1B2C3D"), json!("0a1b2c3")]),
            (
                Shape::Key,
                vec![json!(key)],
                vec![json!(key.to_uppercase()), json!(key[2..]), json!(format!("{key}0a")), json!("zz".repeat(32))],
            ),
            (Shape::Print, vec![json!("0a1b2c3d")], vec![json!("0A1B2C3D"), json!("bonjour")]),
            (Shape::OneOf(&["wifi", "name"]), vec![json!("wifi"), json!("name")], vec![json!("Wifi"), json!("")]),
            (Shape::Line(3), vec![json!("été")], vec![json!("étés"), json!(""), json!("  "), json!("a\nb")]),
            (Shape::Text(3), vec![json!(""), json!("a\nb"), json!("été")], vec![json!("étés")]),
            (Shape::Bytes(3), vec![json!("a\nb")], vec![json!("été"), json!("abcd")]),
            (Shape::Tag(5), vec![json!("Cygne")], vec![json!("#Cyg"), json!("Cygnes")]),
            (Shape::FileName, vec![json!("plan.png")], vec![json!("../plan.png"), json!("a/b.png"), json!("point.m4a")]),
            (
                Shape::MediaType,
                vec![json!("image/svg+xml"), json!("application/vnd.ms-excel"), json!("audio/mp4"), long(121)],
                vec![json!("image"), json!("image/"), json!("/png"), json!("image/PNG"), json!("image/a b"), long(122)],
            ),
            (Shape::Link, vec![json!("https://exemple.fr/a?b=1")], vec![json!("javascript:alert(1)"), json!(" https://exemple.fr")]),
            (
                Shape::List(2, &Shape::Flag),
                vec![json!([]), json!([true, false])],
                vec![json!([true, true, true]), json!([true, 1]), json!({})],
            ),
            (
                Shape::Object(NAMED),
                vec![json!({"id": UID}), json!({"id": UID, "as": "abc"})],
                vec![
                    json!({}),
                    json!({"as": "abc"}),
                    json!({"id": "3"}),
                    json!({"id": UID, "as": "abcd"}),
                    json!({"id": UID, "later": 1}),
                    json!([UID]),
                ],
            ),
            (
                Shape::Either(EITHER),
                vec![json!({"in": UID}), json!({"project": UID})],
                vec![json!({}), json!({"in": UID, "project": UID}), json!({"later": 1}), json!({"in": "3"})],
            ),
        ];
        for (shape, those, others) in cases {
            for v in &those {
                assert!(shape.fits(v), "{shape:?}: {v}");
            }
            for v in others.iter().chain([&Value::Null]) {
                assert!(!shape.fits(v), "{shape:?}: {v}");
            }
        }
    }
}
