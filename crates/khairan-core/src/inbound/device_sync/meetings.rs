//! What another device of the user sends of a meeting. The limits are those of the shared files, or
//! what this application accepts itself when that is more.

use super::shape::Shape::{self, Bytes, Either, Flag, Instant, Line, Link, List, Number, OneOf, Print, Tag, Text, True, Uid};
use super::{DOCUMENT, MAX_WORD_CHARS, Values};
use crate::context::MAX_CONTEXT_CHARS;
use crate::db::{MAX_EXTRACT_SENTENCES, MAX_EXTRACT_TITLE};
use crate::device_sync::state::{CHAPTERS, CONTEXT, IMPORT, PROJECT, SECRET, SUMMARY, TRANSCRIPT, TRASHED, WHEN};
use crate::inbound::tags::MAX_TAG_CHARS;
use crate::share::{
    MAX_CHAPTER_TITLE, MAX_CHAPTERS, MAX_ITEM_TEXT, MAX_NAME, MAX_NOTE, MAX_NOTE_TEXT, MAX_PEOPLE, MAX_REF_KEY, MAX_REF_TITLE, MAX_REFS,
    MAX_SEGMENT_TEXT, MAX_SEGMENTS, MAX_SUMMARY_BYTES, MAX_TITLE, MAX_URL,
};

/// Characters of a line of the notepad: nothing limits what is typed there.
pub(crate) const MAX_LINE_CHARS: usize = 50 * MAX_NOTE_TEXT;

/// The number of a sentence.
const SEQ: Shape = Number(1, i32::MAX as i64);
/// A place in the recording, in milliseconds (over thirty years).
const OFFSET: Shape = Number(0, 1_000_000_000_000);
const WORD: Shape = Line(MAX_WORD_CHARS);
const NAME: Shape = Line(MAX_NAME);
/// The sentences something was drawn from.
const FROM: Shape = List(MAX_SEGMENTS, &QUOTED);
const QUOTED: Shape = Shape::Object(&[("seq", SEQ), ("of", Print)]);

/// An action, with the members `more`.
macro_rules! action {
    ($($more:expr),*) => {
        Shape::Object(&[
            ("text", Text(MAX_ITEM_TEXT)),
            ("owner?", Text(MAX_NAME)),
            ("due?", Text(MAX_NAME)),
            ("source?", WORD),
            ("restated?", Flag),
            ("summary_text?", Text(MAX_ITEM_TEXT)),
            ("summary_owner?", Text(MAX_NAME)),
            ("owner_edited?", Flag),
            ("due_edited?", Instant),
            ("merged?", NAME),
            $($more),*
        ])
    };
}

pub(super) const MEETING: Values = &[
    ("title", Shape::Object(&[("text", Line(MAX_TITLE)), ("source?", WORD)])),
    (WHEN, Shape::Object(&[("start", Instant), ("end?", Instant)])),
    ("app", NAME),
    (PROJECT, Uid),
    ("people", List(MAX_PEOPLE, &Shape::Object(&[("name", NAME), ("email?", Line(MAX_URL)), ("source?", WORD)]))),
    ("template", WORD),
    (CONTEXT, Text(MAX_CONTEXT_CHARS)),
    ("origin", Shape::Object(&[("kind", WORD), ("name", Line(MAX_TITLE)), ("id?", Line(MAX_TITLE)), ("at", Instant)])),
    (IMPORT, Shape::Object(&[("from?", NAME), ("at", Instant), ("exported?", Instant)])),
    (
        TRANSCRIPT,
        List(
            MAX_SEGMENTS,
            &Shape::Object(&[
                ("seq", SEQ),
                ("ts", Instant),
                ("start?", OFFSET),
                ("end?", OFFSET),
                ("channel", WORD),
                ("speaker", NAME),
                ("text", Text(MAX_SEGMENT_TEXT)),
            ]),
        ),
    ),
    (
        SUMMARY,
        Shape::Object(&[
            ("markdown", Bytes(MAX_SUMMARY_BYTES)),
            ("generated?", Instant),
            ("provider?", NAME),
            ("model?", NAME),
            ("correlated?", Flag),
            ("notes?", Flag),
            ("edited?", Flag),
            ("refs?", List(MAX_REFS, &REFERENCE)),
        ]),
    ),
    (CHAPTERS, List(MAX_CHAPTERS, &Shape::Object(&[("seq", SEQ), ("of", Print), ("title", Line(MAX_CHAPTER_TITLE))]))),
    (TRASHED, Instant),
    (SECRET, Flag),
    ("tags/*", Tag(MAX_TAG_CHARS)),
    ("speakers/*", NAME),
    ("docs/*", DOCUMENT),
    (
        "lines/*",
        Shape::Object(&[
            ("ts?", Instant),
            ("at?", OFFSET),
            ("kind", OneOf(&["text", "mark"])),
            ("source?", WORD),
            ("text", Text(MAX_LINE_CHARS)),
        ]),
    ),
    // A sentence corrected, or gone.
    ("fixes/*", Either(&[("text", Text(MAX_SEGMENT_TEXT)), ("gone", True), ("cut", True)])),
    ("actions/*", action!()),
    ("actions/*/from", FROM),
    ("actions/*/status", WORD),
    (
        "actions/*/check",
        Shape::Object(&[("status", WORD), ("evidence?", Text(MAX_NOTE)), ("url?", Link), ("at?", Instant), ("notes?", Flag)]),
    ),
    ("removed/*", action!(("removed", Instant))),
    (
        "decisions/*",
        Shape::Object(&[("text", Text(MAX_ITEM_TEXT)), ("created?", Instant), ("summary_text?", Text(MAX_ITEM_TEXT)), ("merged?", NAME)]),
    ),
    ("decisions/*/from", FROM),
    // The meeting that replaced it, and by which one.
    ("decisions/*/replaced", Shape::Object(&[("in", Uid), ("by?", Text(MAX_ITEM_TEXT)), ("at?", Instant)])),
    (
        "extracts/*",
        Shape::Object(&[("title?", Line(MAX_EXTRACT_TITLE)), ("from?", List(MAX_EXTRACT_SENTENCES, &QUOTED)), ("created?", Instant)]),
    ),
];

/// Something elsewhere that a summary names.
const REFERENCE: Shape = Shape::Object(&[
    ("kind?", Text(MAX_REF_KEY)),
    ("ref?", Text(MAX_REF_KEY)),
    ("title?", Text(MAX_REF_TITLE)),
    ("url?", Link),
    ("verified?", Flag),
    ("note?", Text(MAX_NOTE)),
    ("merged?", NAME),
]);

#[cfg(test)]
mod tests {
    use super::super::tests::{UID, fits_at, kept};
    use crate::device_sync::state::Kind;
    use crate::share::MAX_NAME;
    use serde_json::{Value, json};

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
            ("fixes/0123abcd", json!({"text": "Bonjour Camille."})),
            ("fixes/4567cdef", json!({"gone": true})),
            ("fixes/89ab0123", json!({"cut": true})),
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
            ("fixes/0123abcd", json!({})),
            ("fixes/0123abcd", json!({"text": 3})),
            ("fixes/0123abcd", json!({"gone": false})),
            ("fixes/0123abcd", json!({"gone": true, "text": "x"})),
            ("fixes/0123abcd", json!({"gone": true, "of": "0123abcd"})),
            ("fixes/0123ABCD", json!({"gone": true})),
            ("fixes/1", json!({"gone": true})),
            ("speakers/Eux-1", json!(["Camille"])),
            ("speakers/deux\nlignes", json!("Camille")),
            (&*format!("speakers/{}", "x".repeat(MAX_NAME + 1)), json!("Camille")),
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
