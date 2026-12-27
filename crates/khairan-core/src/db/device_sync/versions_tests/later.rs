//! What a later version of Khairan says and this one does not know: a word added to a list that is open, a path, a kind of
//! object. It is kept or left aside, said again as it came, and every screen and every export opens on it.

use super::super::testing::*;
use super::{differences, said, versions};
use crate::api::dispatch;
use crate::core::Core;
use crate::db::Db;
use crate::device_sync::exchange::{Source, pull};
use crate::device_sync::state::Kind;
use crate::device_sync::wire::{FieldValue, Object};
use crate::export::FORMATS;
use crate::inbound::device_sync::shape::Shape;
use crate::inbound::device_sync::{MAX_WORD_CHARS, known};
use serde_json::{Value, json};
use std::collections::BTreeSet;

/// A word this version does not know.
const LATER: &str = "un mot de plus tard";

/// Makes of each word of `v`, that `shape` lets through whatever it is, one of a later version. `words`: where they are.
fn say_later(at: &str, shape: &Shape, v: &mut Value, words: &mut BTreeSet<String>) {
    // Some have the length of a name, and some names that of a word.
    let named = ["meeting app", "meeting summary.provider", "meeting summary.refs[].kind", "project template"].contains(&at);
    let name = at == "device name" || at.starts_with("device ai.");
    match shape {
        Shape::Line(MAX_WORD_CHARS) if !name => {}
        _ if named => {}
        Shape::List(_, each) => {
            return v.as_array_mut().into_iter().flatten().for_each(|v| say_later(&format!("{at}[]"), each, v, words));
        }
        Shape::Object(members) | Shape::Either(members) => {
            return members.iter().for_each(|(name, shape)| {
                let name = name.trim_end_matches('?');
                if let Some(v) = v.get_mut(name) {
                    say_later(&format!("{at}.{name}"), shape, v, words);
                }
            });
        }
        _ => return,
    }
    if !v.is_null() {
        *v = LATER.into();
        ignore(words.insert(at.to_string()));
    }
}

/// What the interface reads and exports of all there is on the device of `core`.
async fn opens(core: &Core) {
    let db = core.db();
    let ids = |sql: &str| column(db, sql);
    let mut asked = vec![
        ("list_projects", json!({"includeArchived": true})),
        ("search", json!({"query": "plan"})),
        ("find_people", json!({"query": ""})),
    ];
    let whole = [
        "list_meetings",
        "list_actions",
        "list_decisions",
        "list_memos",
        "list_memo_summaries",
        "list_memo_folders",
        "list_meeting_notes",
        "list_note_boxes",
        "list_tags",
        "list_extracts",
        "list_trashed_meetings",
        "list_trashed_memos",
        "suggest_projects",
    ];
    asked.extend(whole.map(|command| (command, Value::Null)));
    for id in ids("SELECT id FROM live_meetings WHERE confidential = 0") {
        let read = ["get_meeting", "get_meeting_context", "get_participants", "get_meeting_audio"];
        asked.extend(read.map(|command| (command, json!({"id": id}))));
        asked.extend(["list_chapters", "list_extract_suggestions"].map(|command| (command, json!({"meetingId": id}))));
        asked.push(("get_transcript", json!({"id": id, "includePrivate": true})));
        asked.extend(FORMATS.map(|format| ("export_meeting", json!({"id": id, "format": format}))));
    }
    let number = |id: String| id.parse::<i64>().unwrap();
    for id in ids("SELECT id FROM memos WHERE confidential = 0 AND deleted_at IS NULL").into_iter().map(number) {
        asked.extend(["get_memo", "export_memo", "list_memo_versions"].map(|command| (command, json!({"id": id}))));
        asked.push(("list_memo_files", json!({"memoId": id})));
    }
    for id in ids("SELECT id FROM projects WHERE confidential = 0").into_iter().map(number) {
        let read =
            ["get_project", "project_brief", "list_project_reports", "export_project", "export_project_markdown", "preview_project_file"];
        asked.extend(read.map(|command| (command, json!({"id": id}))));
        asked.push(("export_project_file", json!({"id": id, "transcript": true})));
    }
    for id in ids("SELECT id FROM extracts").into_iter().map(number) {
        asked.extend(["get_extract", "export_extract"].map(|command| (command, json!({"id": id}))));
    }
    for (command, args) in asked {
        let done = dispatch(core, command, args.clone()).await;
        assert!(done.is_ok(), "{command} {args}: {:?}", done.err());
    }
    // The file of a meeting is read by whoever gets it.
    for id in ids("SELECT id FROM live_meetings WHERE confidential = 0") {
        let file = dispatch(core, "export_meeting_file", json!({"id": id, "transcript": true})).await.unwrap();
        let read = dispatch(core, "inspect_meeting_file", json!({"data": file})).await;
        assert!(read.is_ok(), "the file of {id}: {:?}", read.err());
    }
}

/// Every word that is let through, whatever it is: one that is added here is one that every screen must open on.
#[tokio::test]
async fn what_a_later_version_says_is_read_and_opens_everywhere() {
    let (_, mut told) = versions().pop().unwrap();
    let mut words = BTreeSet::new();
    for o in &mut told.objects {
        for (path, f) in &mut o.f {
            let (at, shape) = known(o.k, path).unwrap();
            say_later(&format!("{} {at}", o.k.as_str()), shape, &mut f.v, &mut words);
        }
    }
    let expected = told.objects.clone();
    let some = told.objects.iter().find_map(|o| o.f.values().next()).unwrap().s;
    for o in &mut told.objects {
        ignore(o.f.insert("later/one".into(), FieldValue::new(some, json!({"any": ["thing"]}))));
    }
    let f = [("name".to_string(), FieldValue::new(some, json!("Courir")))].into();
    told.objects.push(Object { k: Kind::Unknown, u: "0b9d7c1a-52e6-4a0c-9f2b-6d5c1e7a8f30".into(), all: false, d: None, f });

    let core = Core::new(Db::open_in_memory().unwrap(), Default::default()).unwrap();
    let d = Device::of(core.db().clone(), 9, true);
    pull(&d.engine, Source::Direct(device(1)), &mut &told, &mut |_| {}).unwrap();
    capture(&d);
    opens(&core).await;
    capture(&d);
    let again: Vec<Object> = said(&d).into_iter().filter(|o| o.u != d.id.to_string()).collect();
    assert_eq!(differences(&again, &expected), [""; 0]);
    // The words there are. Every screen opens on each of them too: `later-versions.test.ts`, to be completed with a new one.
    let open = [
        "meeting actions/*.source",
        "meeting actions/*/check.status",
        "meeting actions/*/status",
        "meeting app",
        "meeting docs/*.kind",
        "meeting lines/*.source",
        "meeting origin.kind",
        "meeting people[].source",
        "meeting removed/*.source",
        "meeting summary.provider",
        "meeting summary.refs[].kind",
        "meeting template",
        "meeting title.source",
        "meeting transcript[].channel",
        "note source",
        "project docs/*.kind",
        "project language",
        "project template",
    ];
    assert_eq!(words.into_iter().collect::<Vec<_>>(), open);
}
