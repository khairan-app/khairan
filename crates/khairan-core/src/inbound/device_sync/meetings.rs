//! What another device of the user sends of a meeting. The limits are those of the shared files, or
//! what this application accepts itself when that is more.

use super::{MAX_WORD_CHARS, chars, instant, line, members, optional};
use crate::context::MAX_CONTEXT_CHARS;
use crate::device_sync::state::{CHAPTERS, CONTEXT, SUMMARY, TRANSCRIPT};
use crate::device_sync::transcript::{Print, Quoted};
use crate::inbound::links::valid_uid;
use crate::inbound::url::checked_url;
use crate::share::{
    LINK_SCHEMES, MAX_CHAPTER_TITLE, MAX_CHAPTERS, MAX_ITEM_TEXT, MAX_NAME, MAX_NOTE, MAX_NOTE_TEXT, MAX_PEOPLE, MAX_REF_KEY,
    MAX_REF_TITLE, MAX_REFS, MAX_SEGMENT_TEXT, MAX_SEGMENTS, MAX_SUMMARY_BYTES, MAX_TITLE, MAX_URL,
};
use serde_json::{Map, Value};

/// Characters of a line of the notepad: nothing limits what is typed there.
pub(crate) const MAX_LINE_CHARS: usize = 50 * MAX_NOTE_TEXT;
/// The end of the longest recording, in milliseconds (over thirty years).
const MAX_OFFSET: i64 = 1_000_000_000_000;

/// Whether `v` may be the value at `path` of a meeting.
pub(super) fn fits(path: &str, v: &Value) -> bool {
    match path {
        "title" => members(v, &["text", "source"])
            .is_some_and(|m| m.get("text").is_some_and(|v| line(v, MAX_TITLE)) && optional(m, "source", |v| line(v, MAX_WORD_CHARS))),
        "when" => members(v, &["start", "end"]).is_some_and(|m| m.get("start").is_some_and(instant) && optional(m, "end", instant)),
        "app" => line(v, MAX_NAME),
        "project" => uid(v),
        "people" => list(v, MAX_PEOPLE, person),
        "template" => line(v, MAX_WORD_CHARS),
        CONTEXT => chars(v, MAX_CONTEXT_CHARS),
        "origin" => members(v, &["kind", "name", "id", "at"]).is_some_and(|m| {
            m.get("kind").is_some_and(|v| line(v, MAX_WORD_CHARS))
                && m.get("name").is_some_and(|v| line(v, MAX_TITLE))
                && optional(m, "id", |v| line(v, MAX_TITLE))
                && m.get("at").is_some_and(instant)
        }),
        "import" => members(v, &["from", "at", "exported"]).is_some_and(|m| {
            optional(m, "from", |v| line(v, MAX_NAME)) && m.get("at").is_some_and(instant) && optional(m, "exported", instant)
        }),
        TRANSCRIPT => list(v, MAX_SEGMENTS, sentence),
        SUMMARY => summary(v),
        CHAPTERS => list(v, MAX_CHAPTERS, |v| {
            members(v, &["seq", "of", "title"])
                .is_some_and(|m| names_a_sentence(v) && m.get("title").is_some_and(|v| line(v, MAX_CHAPTER_TITLE)))
        }),
        _ => false,
    }
}

/// Whether `v` may be the value at `<group>/<key>` of a meeting.
pub(super) fn part_fits(group: &str, key: &str, v: &Value) -> bool {
    if group == "speakers" {
        return line(&Value::from(key), MAX_NAME) && line(v, MAX_NAME);
    }
    let (key, part) = key.split_once('/').map_or((key, None), |(key, part)| (key, Some(part)));
    match (group, part) {
        ("fixes", None) => key.parse().is_ok_and(|seq: i64| seq > 0 && seq.to_string() == key) && fix(v),
        ("lines", None) => valid_uid(key) && notepad_line(v),
        ("actions", None) => valid_uid(key) && action(v, &[]),
        ("actions", Some("status")) => valid_uid(key) && line(v, MAX_WORD_CHARS),
        ("actions", Some("check")) => valid_uid(key) && check(v),
        ("actions" | "decisions", Some("from")) => valid_uid(key) && list(v, MAX_SEGMENTS, quoted),
        ("removed", None) => valid_uid(key) && action(v, &["removed"]),
        ("decisions", None) => valid_uid(key) && decision(v),
        ("decisions", Some("replaced")) => valid_uid(key) && replaced(v),
        ("extracts", None) => valid_uid(key) && extract(v),
        _ => false,
    }
}

fn list(v: &Value, max: usize, fits: impl Fn(&Value) -> bool) -> bool {
    v.as_array().is_some_and(|all| all.len() <= max && all.iter().all(fits))
}

fn uid(v: &Value) -> bool {
    v.as_str().is_some_and(valid_uid)
}

/// The number of a sentence.
fn number(v: &Value) -> bool {
    v.as_i64().is_some_and(|seq| (1..=i64::from(i32::MAX)).contains(&seq))
}

/// Whether `v`, which may say more, names a sentence.
fn names_a_sentence(v: &Value) -> bool {
    v.get("seq").is_some_and(number) && Quoted::from_value(v).is_some()
}

/// A sentence that is quoted, `{"seq", "of"}`.
fn quoted(v: &Value) -> bool {
    members(v, &["seq", "of"]).is_some() && names_a_sentence(v)
}

/// A place in the recording, in milliseconds.
fn offset(v: &Value) -> bool {
    v.as_i64().is_some_and(|ms| (0..=MAX_OFFSET).contains(&ms))
}

fn text(m: &Map<String, Value>, key: &str, max: usize) -> bool {
    m.get(key).is_some_and(|v| chars(v, max))
}

fn person(v: &Value) -> bool {
    members(v, &["name", "email", "source"]).is_some_and(|m| {
        m.get("name").is_some_and(|v| line(v, MAX_NAME))
            && optional(m, "email", |v| line(v, MAX_URL))
            && optional(m, "source", |v| line(v, MAX_WORD_CHARS))
    })
}

fn sentence(v: &Value) -> bool {
    members(v, &["seq", "ts", "start", "end", "channel", "speaker", "text"]).is_some_and(|m| {
        m.get("seq").is_some_and(number)
            && m.get("ts").is_some_and(instant)
            && optional(m, "start", offset)
            && optional(m, "end", offset)
            && m.get("channel").is_some_and(|v| line(v, MAX_WORD_CHARS))
            && m.get("speaker").is_some_and(|v| line(v, MAX_NAME))
            && text(m, "text", MAX_SEGMENT_TEXT)
    })
}

/// A sentence corrected, `{"text", "of"}`, or gone, `{"gone": true, "of"}` or `{"cut": true, "of"}`.
fn fix(v: &Value) -> bool {
    members(v, &["text", "gone", "cut", "of"]).is_some_and(|m| {
        let change = m.iter().find(|(key, _)| *key != "of");
        m.len() == 2
            && m.get("of").and_then(Value::as_str).and_then(Print::parse).is_some()
            && change.is_some_and(|(key, v)| if key == "text" { chars(v, MAX_SEGMENT_TEXT) } else { v.as_bool() == Some(true) })
    })
}

fn notepad_line(v: &Value) -> bool {
    members(v, &["ts", "at", "kind", "source", "text"]).is_some_and(|m| {
        optional(m, "ts", instant)
            && optional(m, "at", offset)
            && matches!(m.get("kind").and_then(Value::as_str), Some("text" | "mark"))
            && optional(m, "source", |v| line(v, MAX_WORD_CHARS))
            && text(m, "text", MAX_LINE_CHARS)
    })
}

fn summary(v: &Value) -> bool {
    let known = ["markdown", "generated", "provider", "model", "correlated", "notes", "edited", "refs"];
    members(v, &known).is_some_and(|m| {
        m.get("markdown").and_then(Value::as_str).is_some_and(|s| s.len() <= MAX_SUMMARY_BYTES)
            && optional(m, "generated", instant)
            && optional(m, "provider", |v| line(v, MAX_NAME))
            && optional(m, "model", |v| line(v, MAX_NAME))
            && optional(m, "correlated", Value::is_boolean)
            && optional(m, "notes", Value::is_boolean)
            && optional(m, "edited", Value::is_boolean)
            && optional(m, "refs", |v| list(v, MAX_REFS, reference))
    })
}

fn reference(v: &Value) -> bool {
    members(v, &["kind", "ref", "title", "url", "verified", "note", "merged"]).is_some_and(|m| {
        optional(m, "kind", |v| chars(v, MAX_REF_KEY))
            && optional(m, "ref", |v| chars(v, MAX_REF_KEY))
            && optional(m, "title", |v| chars(v, MAX_REF_TITLE))
            && optional(m, "url", link)
            && optional(m, "verified", Value::is_boolean)
            && optional(m, "note", |v| chars(v, MAX_NOTE))
            && optional(m, "merged", |v| line(v, MAX_NAME))
    })
}

fn link(v: &Value) -> bool {
    v.as_str().is_some_and(|s| checked_url(s, MAX_URL, LINK_SCHEMES).as_deref() == Some(s))
}

/// An action, with the members `more` and no other.
fn action(v: &Value, more: &[&str]) -> bool {
    let known = [
        &["text", "owner", "due", "source", "restated", "summary_text", "summary_owner", "owner_edited", "due_edited", "merged"][..],
        more,
    ]
    .concat();
    members(v, &known).is_some_and(|m| {
        text(m, "text", MAX_ITEM_TEXT)
            && optional(m, "owner", |v| chars(v, MAX_NAME))
            && optional(m, "due", |v| chars(v, MAX_NAME))
            && optional(m, "source", |v| line(v, MAX_WORD_CHARS))
            && optional(m, "restated", Value::is_boolean)
            && optional(m, "summary_text", |v| chars(v, MAX_ITEM_TEXT))
            && optional(m, "summary_owner", |v| chars(v, MAX_NAME))
            && optional(m, "owner_edited", Value::is_boolean)
            && optional(m, "due_edited", instant)
            && optional(m, "merged", |v| line(v, MAX_NAME))
            && more.iter().all(|key| m.get(*key).is_some_and(instant))
    })
}

fn check(v: &Value) -> bool {
    members(v, &["status", "evidence", "url", "at", "notes"]).is_some_and(|m| {
        m.get("status").is_some_and(|v| line(v, MAX_WORD_CHARS))
            && optional(m, "evidence", |v| chars(v, MAX_NOTE))
            && optional(m, "url", link)
            && optional(m, "at", instant)
            && optional(m, "notes", Value::is_boolean)
    })
}

fn decision(v: &Value) -> bool {
    members(v, &["text", "created", "summary_text", "merged"]).is_some_and(|m| {
        text(m, "text", MAX_ITEM_TEXT)
            && optional(m, "created", instant)
            && optional(m, "summary_text", |v| chars(v, MAX_ITEM_TEXT))
            && optional(m, "merged", |v| line(v, MAX_NAME))
    })
}

/// The meeting that replaced a decision, and by which one.
fn replaced(v: &Value) -> bool {
    members(v, &["in", "by", "at"])
        .is_some_and(|m| m.get("in").is_some_and(uid) && optional(m, "by", |v| chars(v, MAX_ITEM_TEXT)) && optional(m, "at", instant))
}

fn extract(v: &Value) -> bool {
    members(v, &["title", "from", "created"]).is_some_and(|m| {
        optional(m, "title", |v| line(v, crate::db::MAX_EXTRACT_TITLE))
            && optional(m, "from", |v| list(v, crate::db::MAX_EXTRACT_SENTENCES, quoted))
            && optional(m, "created", instant)
    })
}

#[cfg(test)]
mod tests {
    use super::super::tests::{UID, fits_at, kept};
    use super::*;
    use crate::device_sync::state::Kind;
    use serde_json::json;

    const AT: &str = "2026-12-01T08:30:00Z";
    const SECOND: &str = "0b7f3c52-6d1e-4a90-8c35-2f9e41d7a6b8";

    #[test]
    fn a_meeting_as_another_device_gives_it_is_kept_whole() {
        let values = [
            ("title", json!({"text": "Point Cygne", "source": "user"})),
            ("when", json!({"start": AT, "end": "2026-12-01T09:15:00Z"})),
            ("app", json!("Hublot Visio")),
            ("project", json!(UID)),
            ("people", json!([{"name": "Camille", "email": "camille@example.test", "source": "calendar"}, {"name": "Noé"}])),
            ("template", json!("daily")),
            ("context", json!("Trois écrans\nà relire.")),
            ("origin", json!({"kind": "transcript", "name": "point.vtt", "id": "abc", "at": AT})),
            ("import", json!({"from": "Camille", "at": AT, "exported": AT})),
            (
                "transcript",
                json!([
                    {"seq": 1, "ts": AT, "start": 0, "end": 1_200, "channel": "me", "speaker": "Moi", "text": "Bonjour."},
                    {"seq": 2, "ts": AT, "channel": "them", "speaker": "Eux-1", "text": "On commence."},
                ]),
            ),
            (
                "summary",
                json!({
                    "markdown": "## Décisions\n\n- Livrer Cygne", "generated": AT, "provider": "claude", "model": "un modèle",
                    "correlated": true, "notes": true, "edited": false,
                    "refs": [{"kind": "ticket", "ref": "CYG-12", "title": "Livrer", "url": "https://tickets.example.test/CYG-12", "verified": true, "note": "ouvert"}],
                }),
            ),
            ("chapters", json!([{"seq": 1, "of": "0123abcd", "title": "Le démarrage"}])),
            ("secret", json!(true)),
            ("trashed", json!(AT)),
            ("tags/à relire", json!("À relire")),
            ("speakers/Eux-1", json!("Camille")),
            ("speakers/Salle A/B", json!("Noé")),
            (&*format!("docs/{UID}"), json!({"name": "plan.md", "kind": "md", "size": 12, "text": "# Plan", "added": AT})),
            ("fixes/1", json!({"text": "Bonjour Camille.", "of": "0123abcd"})),
            ("fixes/2", json!({"gone": true, "of": "0123abcd"})),
            ("fixes/3", json!({"cut": true, "of": "0123abcd"})),
            (
                &*format!("lines/{UID}"),
                json!({"ts": AT, "at": 1_200, "kind": "text", "source": "user", "text": "voir [Cygne](steno:note/~x)"}),
            ),
            (
                &*format!("actions/{UID}"),
                json!({
                    "text": "Relire le plan", "owner": "Camille", "due": "2026-12-03", "source": "summary", "restated": true,
                    "summary_text": "Relire", "summary_owner": "Moi", "owner_edited": true, "due_edited": AT, "merged": UID,
                }),
            ),
            (&*format!("actions/{UID}/status"), json!("done")),
            (&*format!("actions/{UID}/from"), json!([{"seq": 1, "of": "0123abcd"}, {"seq": 2, "of": "4567cdef"}])),
            (
                &*format!("actions/{UID}/check"),
                json!({"status": "in_progress", "evidence": "une branche", "url": "https://code.example.test/1", "at": AT, "notes": true}),
            ),
            (&*format!("removed/{UID}"), json!({"text": "Relire le plan", "source": "summary", "removed": AT})),
            (&*format!("decisions/{UID}"), json!({"text": "Livrer Cygne", "created": AT, "summary_text": "Livrer", "merged": UID})),
            (&*format!("decisions/{UID}/from"), json!([{"seq": 2, "of": "4567cdef"}])),
            (&*format!("decisions/{UID}/replaced"), json!({"in": UID, "by": "Livrer Hublot", "at": AT})),
            (&*format!("extracts/{UID}"), json!({"title": "Le démarrage", "from": [{"seq": 1, "of": "0123abcd"}], "created": AT})),
            // Its sentences went since.
            (&*format!("extracts/{SECOND}"), json!({"title": "La livraison", "created": AT})),
        ];
        let expected: Vec<&str> = values.iter().map(|(path, _)| *path).collect();
        let kept = kept(Kind::Meeting, UID, &values);
        let missing: Vec<&&str> = expected.iter().filter(|path| !kept.iter().any(|k| k == *path)).collect();
        assert!(missing.is_empty(), "left out: {missing:?}");
    }

    #[test]
    fn a_value_of_a_meeting_of_another_type_or_size_is_left_out() {
        let sentence = |more: Value| {
            let mut s = json!({"seq": 1, "ts": AT, "channel": "me", "speaker": "Moi", "text": "Bonjour."});
            for (key, v) in more.as_object().into_iter().flatten() {
                s[key] = v.clone();
            }
            json!([s])
        };
        assert!(fits_at(Kind::Meeting, "transcript", sentence(json!({}))));
        for (path, v) in [
            ("transcript", sentence(json!({"seq": 0}))),
            ("transcript", sentence(json!({"start": 0.5}))),
            ("transcript", sentence(json!({"start": -1}))),
            ("transcript", sentence(json!({"ts": "hier"}))),
            ("transcript", sentence(json!({"private": true}))),
            ("transcript", sentence(json!({"text": "x".repeat(20_001)}))),
            ("transcript", json!("Bonjour.")),
            ("title", json!("Point Cygne")),
            ("title", json!({"text": "deux\nlignes"})),
            ("when", json!({"end": AT})),
            ("project", json!("3")),
            ("people", json!([{"email": "camille@example.test"}])),
            ("summary", json!({"markdown": "x".repeat(2 * 1024 * 1024 + 1)})),
            ("summary", json!({"markdown": "", "refs": [{"url": "http://tickets.example.test"}]})),
            ("summary", json!({"markdown": "", "refs": [{"url": "javascript:alert(1)"}]})),
            ("chapters", json!([{"seq": 1, "of": "0123abcd"}])),
            ("chapters", json!([{"seq": 1, "title": "Le démarrage"}])),
            ("fixes/1", json!({"text": "x"})),
            ("fixes/1", json!({"gone": false, "of": "0123abcd"})),
            ("fixes/1", json!({"gone": true, "text": "x", "of": "0123abcd"})),
            ("fixes/1", json!({"gone": true, "of": "0123"})),
            ("fixes/01", json!({"gone": true, "of": "0123abcd"})),
            ("fixes/x", json!({"gone": true, "of": "0123abcd"})),
            ("speakers/Eux-1", json!(["Camille"])),
            ("lines/3", json!({"kind": "text", "text": "x"})),
            (&*format!("lines/{UID}"), json!({"kind": "audio", "text": "x"})),
            (&*format!("lines/{UID}"), json!({"kind": "text", "text": "x", "private": true})),
            (&*format!("actions/{UID}"), json!({"owner": "Camille"})),
            (&*format!("actions/{UID}"), json!({"text": "Relire", "removed": AT})),
            (&*format!("actions/{UID}/check"), json!({"status": "done", "url": "file:///etc/hosts"})),
            (&*format!("actions/{UID}/later"), json!("of a later version")),
            (&*format!("actions/{UID}/from"), json!([1])),
            (&*format!("actions/{UID}/from"), json!([{"seq": 1}])),
            (&*format!("actions/{UID}/from"), json!([{"seq": 1, "of": "0123ABCD"}])),
            (&*format!("actions/{UID}/from"), json!([{"seq": 1, "of": "0123abcd", "text": "Bonjour."}])),
            (&*format!("removed/{UID}"), json!({"text": "Relire"})),
            (&*format!("decisions/{UID}"), json!({"text": "Livrer", "replaced": {"in": UID}})),
            (&*format!("decisions/{UID}/replaced"), json!({"in": "la suivante"})),
            (&*format!("extracts/{UID}"), json!({"from": [1]})),
            (&*format!("extracts/{UID}"), json!({"from": [{"seq": 0, "of": "0123abcd"}]})),
            ("calendar", json!("of a later version")),
        ] {
            assert!(!fits_at(Kind::Meeting, path, v.clone()), "{path}: {v}");
        }
    }
}
