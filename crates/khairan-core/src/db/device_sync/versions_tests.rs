//! Devices whose versions of Khairan are not the same: each says what its version exchanges, and any of them reads what any
//! other says (`docs/contracts.md` §10, Between versions). Made-up data only.
//!
//! `fixtures/device-sync.json` holds what this version exchanges: what each value may be, and an example of everything a
//! device says. After a deliberate change: `KHAIRAN_UPDATE_FIXTURES=1 cargo test -p khairan-core --lib versions_tests`. The
//! one of a released version is kept with its data folder (`fixtures/data-folders/<tag>/device-sync.json`), and never
//! written again.

mod everything;
mod later;

use super::FORMAT_LEVEL;
use super::files_tests::attach;
use super::meeting_apply_tests::full;
use super::testing::*;
use crate::db::Db;
use crate::device_sync::exchange::{Remote, Source, pull};
use crate::device_sync::memory::sha256;
use crate::device_sync::state::Kind;
use crate::device_sync::wire::{FieldValue, Object, Page, Place, Want};
use crate::inbound::device_sync::known;
use crate::inbound::device_sync::shape::{Member, Shape};
use everything::{everything, said};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// What `d` knows of the version of `of`.
fn level(d: &Device, of: &Device) -> Option<i64> {
    d.sync_devices().unwrap().into_iter().find(|row| row.id == of.id).unwrap().level
}

#[test]
fn each_device_says_what_its_version_exchanges() {
    let (a, b) = (Device::first(1), Device::joining(2));
    assert_eq!((level(&a, &a), level(&b, &b)), (Some(FORMAT_LEVEL), Some(FORMAT_LEVEL)));
    sync(&a, &b);
    assert_eq!((level(&a, &b), level(&b, &a)), (Some(FORMAT_LEVEL), Some(FORMAT_LEVEL)));
}

#[test]
fn a_device_updated_since_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("2.db");
    let a = Device::first(1);
    let b = Device::of(Db::open(&path).unwrap(), 2, true);
    // As the version before this one left it, next to a device whose version is a later one.
    run(&b, "UPDATE sync_state SET level = level - 1", &[]);
    for (d, by) in [(&a, 1), (&b, -1)] {
        run(d, "UPDATE sync_devices SET level = level + ?1 WHERE id = (SELECT device FROM sync_state)", &[&by]);
    }
    sync(&a, &b);
    assert_eq!(level(&a, &b), Some(FORMAT_LEVEL - 1));
    drop(b);
    let b = Device::on(Db::open(&path).unwrap());
    a.read(&b);
    assert_eq!((level(&a, &b), level(&b, &a)), (Some(FORMAT_LEVEL), Some(FORMAT_LEVEL + 1)));
    // Nothing is left to say of it.
    sync(&a, &b);
    let said = b.seq();
    drop(b);
    let b = Device::on(Db::open(&path).unwrap());
    capture(&b);
    assert_eq!(b.seq(), said);
}

const KINDS: [Kind; 5] = [Kind::Device, Kind::Project, Kind::Folder, Kind::Note, Kind::Meeting];

/// What a version exchanges.
#[derive(Debug, Deserialize)]
struct Exchanged {
    /// Its [`FORMAT_LEVEL`].
    level: i64,
    /// What each value may be, by the kind of its object and its path.
    values: BTreeMap<String, Value>,
    /// The contents of the attachments of these objects.
    files: Vec<String>,
    /// Something of everything it says.
    objects: Vec<Object>,
}

impl Exchanged {
    /// As the files hold it: a value or an object on each line.
    fn text(&self) -> String {
        let lines = |all: Vec<String>| all.join(",\n    ");
        let values = self.values.iter().map(|(at, shape)| format!("{}: {shape}", json!(at))).collect();
        let objects = self.objects.iter().map(|o| serde_json::to_string(o).unwrap()).collect();
        format!(
            "{{\n  \"level\": {},\n  \"values\": {{\n    {}\n  }},\n  \"files\": {},\n  \"objects\": [\n    {}\n  ]\n}}\n",
            self.level,
            lines(values),
            json!(self.files),
            lines(objects),
        )
    }

    /// `None`: that version did not exchange anything, or none was written yet.
    fn read(path: &Path) -> Option<Exchanged> {
        let text = std::fs::read_to_string(path).ok()?;
        Some(serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display())))
    }
}

/// Another device, whose version is the one that exchanges that.
impl Remote for &Exchanged {
    fn changes(&mut self, _: Option<&Place>) -> anyhow::Result<Page> {
        let objects: Vec<_> = self.objects.iter().map(Object::header).collect();
        Ok(Page { epoch: "of another version".into(), next: u64::try_from(objects.len())?, objects, left: 0 })
    }

    fn values(&mut self, wants: &[Want]) -> anyhow::Result<Vec<Object>> {
        let asked = |w: &Want| {
            let mut o = self.objects.iter().find(|o| (o.k, &o.u) == (w.k, &w.u)).unwrap().clone();
            o.f.retain(|path, _| w.p.contains(path));
            Object { all: w.all, ..o }
        };
        Ok(wants.iter().map(asked).collect())
    }

    fn file(&mut self, wanted: &str) -> anyhow::Result<Option<Vec<u8>>> {
        Ok(self.files.iter().find(|f| sha256(f.as_bytes()) == wanted).map(|f| f.clone().into_bytes()))
    }
}

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures")
}

/// The folder of each released version whose devices exchange, by its tag.
fn released() -> Vec<(String, PathBuf)> {
    let folders = std::fs::read_dir(fixtures().join("data-folders")).unwrap().map(|e| e.unwrap()).filter(|e| e.path().is_dir());
    let folders = folders.map(|e| (e.file_name().into_string().unwrap(), e.path()));
    let major = |tag: &str| tag.trim_start_matches('v').split('.').next().and_then(|n| n.parse::<u32>().ok());
    let mut all: Vec<_> = folders.filter(|(tag, _)| major(tag).unwrap_or_else(|| panic!("{tag}: not a version")) >= 2).collect();
    all.sort();
    all
}

/// What each version exchanges, this one last.
fn versions() -> Vec<(String, Exchanged)> {
    let files = released().into_iter().map(|(tag, folder)| (tag, folder.join("device-sync.json")));
    let files = files.chain([("this version".to_string(), fixtures().join("device-sync.json"))]);
    let read = |path: PathBuf| Exchanged::read(&path).unwrap_or_else(|| panic!("no {}", path.display()));
    files.map(|(version, path)| (version, read(path))).collect()
}

/// `shape`, as the files write it.
fn written(shape: &Shape) -> Value {
    let members = |all: &[Member]| Value::Object(all.iter().map(|(name, shape)| ((*name).to_string(), written(shape))).collect());
    match shape {
        Shape::Flag => json!("flag"),
        Shape::True => json!("true"),
        Shape::Number(from, to) => json!(["number", from, to]),
        Shape::Instant => json!("instant"),
        Shape::Day => json!("day"),
        Shape::Uid => json!("uid"),
        Shape::Device => json!("device"),
        Shape::Key => json!("key"),
        Shape::Print => json!("print"),
        Shape::OneOf(words) => json!(["one of", words]),
        Shape::Line(most) => json!(["line", most]),
        Shape::Text(most) => json!(["text", most]),
        Shape::Bytes(most) => json!(["bytes", most]),
        Shape::Tag(most) => json!(["tag", most]),
        Shape::FileName => json!("file name"),
        Shape::MediaType => json!("media type"),
        Shape::Link => json!("link"),
        Shape::Place(most) => json!(["place", most]),
        Shape::List(most, each) => json!(["list", most, written(each)]),
        Shape::Object(all) => members(all),
        Shape::Either(all) => json!(["either", members(all)]),
    }
}

/// What each value this version exchanges may be.
fn values() -> BTreeMap<String, Value> {
    let of = |kind: Kind| {
        let values = crate::inbound::device_sync::values(kind).iter();
        values.map(move |(path, shape)| (format!("{} {path}", kind.as_str()), written(shape)))
    };
    KINDS.into_iter().flat_map(of).collect()
}

/// What `given`, the values at a place of what is said, never show of what may be there.
fn never_said(at: &str, shape: &Shape, given: &[&Value]) -> Vec<String> {
    if given.is_empty() {
        return vec![at.to_string()];
    }
    match shape {
        Shape::OneOf(words) => {
            let unsaid = words.iter().filter(|word| !given.iter().any(|v| v == *word));
            unsaid.map(|word| format!("{at}: {word}")).collect()
        }
        Shape::List(_, each) => {
            never_said(&format!("{at}[]"), each, &given.iter().filter_map(|v| v.as_array()).flatten().collect::<Vec<_>>())
        }
        Shape::Object(members) | Shape::Either(members) => {
            let of = |(name, shape): &Member| {
                let name = name.trim_end_matches('?');
                never_said(&format!("{at}.{name}"), shape, &given.iter().filter_map(|v| v.get(name)).collect::<Vec<_>>())
            };
            members.iter().flat_map(of).collect()
        }
        _ => vec![],
    }
}

/// What this version may say, and `objects` never do.
fn lacks(objects: &[Object]) -> Vec<String> {
    let mut missing: Vec<String> = KINDS
        .into_iter()
        .filter(|kind| *kind != Kind::Device && !objects.iter().any(|o| o.k == *kind && o.d.is_some()))
        .map(|kind| format!("{} deleted", kind.as_str()))
        .collect();
    type With = fn(&FieldValue) -> bool;
    let said_with: [(&str, With); 3] = [
        ("what a text was written from", |f| f.b.is_some()),
        ("what a text of a note of the day ends with", |f| f.a.is_some()),
        ("what was thrown away", |f| f.o.is_some()),
    ];
    missing.extend(said_with.iter().filter(|(_, is)| !objects.iter().any(|o| o.f.values().any(is))).map(|(what, _)| (*what).to_string()));
    for kind in KINDS {
        for (path, shape) in crate::inbound::device_sync::values(kind) {
            let of = objects.iter().filter(|o| o.k == kind).flat_map(|o| &o.f);
            let given = of.filter(|(p, f)| !f.v.is_null() && known(kind, p).is_some_and(|(known, _)| known == path));
            missing.extend(never_said(&format!("{} {path}", kind.as_str()), shape, &given.map(|(_, f)| &f.v).collect::<Vec<_>>()));
        }
    }
    missing
}

/// What two versions do not read the same at `at`: `then`, what may be there for the earlier one, is no longer said, or is
/// refused, by the later one, for which it is `now`; or the other way round. Only the most there may be of something goes up.
fn clashes(at: &str, then: &Value, now: &Value) -> Vec<String> {
    let clash = || vec![at.to_string()];
    let most = |v: &Value, i: usize| v[i].as_i64();
    match (then, now) {
        (Value::Object(a), Value::Object(b)) => {
            let names = a.keys().chain(b.keys().filter(|name| !a.contains_key(*name)));
            let compared = names.flat_map(|name| {
                let at = format!("{at}.{name}");
                a.get(name).zip(b.get(name)).map_or_else(|| vec![at.clone()], |(a, b)| clashes(&at, a, b))
            });
            compared.collect()
        }
        (Value::Array(a), Value::Array(b)) if a[0] == b[0] => match a[0].as_str().unwrap() {
            "number" if most(now, 1) <= most(then, 1) && most(now, 2) >= most(then, 2) => vec![],
            "list" if most(now, 1) >= most(then, 1) => clashes(&format!("{at}[]"), &a[2], &b[2]),
            "line" | "text" | "bytes" | "tag" | "place" if most(now, 1) >= most(then, 1) => vec![],
            "either" => clashes(at, &a[1], &b[1]),
            "one of" if a == b => vec![],
            _ => clash(),
        },
        _ if then == now => vec![],
        _ => clash(),
    }
}

/// The same for all that two versions exchange. A path that is new is left aside by the earlier one.
fn clashes_of(then: &BTreeMap<String, Value>, now: &BTreeMap<String, Value>) -> Vec<String> {
    then.iter().flat_map(|(at, then)| now.get(at).map_or_else(|| vec![at.clone()], |now| clashes(at, then, now))).collect()
}

/// Why `objects` are not the ones `expected`: what differs, by its path.
fn differences(objects: &[Object], expected: &[Object]) -> Vec<String> {
    let by_path = |all: &[Object]| -> BTreeMap<String, String> {
        let of = |o: &Object| {
            let name = format!("{} {}", o.k.as_str(), o.u);
            let deleted = o.d.iter().map(|d| (format!("{name} deleted"), json!(d).to_string())).collect::<Vec<_>>();
            deleted.into_iter().chain(o.f.iter().map(|(path, f)| (format!("{name} {path}"), json!(f).to_string()))).collect::<Vec<_>>()
        };
        all.iter().flat_map(of).collect()
    };
    let (found, expected) = (by_path(objects), by_path(expected));
    let paths = expected.keys().chain(found.keys().filter(|path| !expected.contains_key(*path)));
    let differ = paths.filter(|path| found.get(*path) != expected.get(*path));
    differ.map(|path| format!("{path}\n  is {:?}\n  not {:?}", found.get(path), expected.get(path))).collect()
}

const AGAIN: &str = "run `KHAIRAN_UPDATE_FIXTURES=1 cargo test -p khairan-core --lib versions_tests`";

#[test]
fn what_this_version_exchanges_is_written_down() {
    let path = fixtures().join("device-sync.json");
    if std::env::var_os("KHAIRAN_UPDATE_FIXTURES").is_some() {
        // What it says is written again only when something is missing: the names and the instants are others each time.
        let kept = Exchanged::read(&path).filter(|e| lacks(&e.objects).is_empty()).map(|e| (e.objects, e.files));
        let (objects, files) = kept.unwrap_or_else(everything);
        let exchanged = Exchanged { level: FORMAT_LEVEL, values: values(), files, objects };
        std::fs::write(&path, exchanged.text()).unwrap();
    }
    let exchanged = Exchanged::read(&path).unwrap_or_else(|| panic!("no {}: {AGAIN}", path.display()));
    assert_eq!((exchanged.level, &exchanged.values), (FORMAT_LEVEL, &values()), "{} is stale: {AGAIN}", path.display());
    assert_eq!(lacks(&exchanged.objects), [""; 0], "what is said is not all in {}: {AGAIN}", path.display());
    // Git may check the file out with CRLF.
    assert_eq!(std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n"), exchanged.text(), "{}: {AGAIN}", path.display());
}

#[test]
fn this_version_says_everything_there_is_to_say() {
    assert_eq!(lacks(&everything().0), [""; 0]);
}

#[test]
fn what_is_never_said_is_found() {
    type Change = fn(&mut Object);
    fn at(o: &mut Object, kind: Kind, path: &str, change: fn(&mut Value)) {
        if o.k == kind
            && let Some(f) = o.f.get_mut(path)
        {
            change(&mut f.v);
        }
    }
    let without: [(Change, &[&str]); 9] = [
        (|_| {}, &[]),
        (|o| o.d = o.d.take().filter(|_| o.k != Kind::Folder), &["folder deleted"]),
        (|o| o.f.values_mut().for_each(|f| f.b = None), &["what a text was written from"]),
        (|o| o.f.values_mut().for_each(|f| f.o = None), &["what was thrown away"]),
        (|o| ignore(o.f.remove("pinned")), &["note pinned"]),
        // Nothing says what it was.
        (|o| at(o, Kind::Note, "pinned", |v| *v = Value::Null), &["note pinned"]),
        (|o| at(o, Kind::Project, "status", |v| ignore(v.as_object_mut().unwrap().remove("updated"))), &["project status.updated"]),
        (|o| at(o, Kind::Device, "addresses", |v| v[1]["kind"] = "wifi".into()), &["device addresses[].kind: tailscale"]),
        (|o| at(o, Kind::Folder, "place", |v| *v = json!({"in": "x"})), &["folder place.project"]),
    ];
    let (_, all) = versions().pop().unwrap();
    for (leave_out, missing) in without {
        let mut objects = all.objects.clone();
        objects.iter_mut().for_each(leave_out);
        assert_eq!(lacks(&objects), missing);
    }
}

/// A device that has nothing yet reads all that a device of each version says, and says it again the same.
#[test]
fn what_each_version_says_is_read_whole() {
    for (version, exchanged) in versions() {
        let d = Device::joining(9);
        pull(&d.engine, Source::Direct(device(1)), &mut &exchanged, &mut |_| {}).unwrap();
        capture(&d);
        let again: Vec<Object> = said(&d).into_iter().filter(|o| o.u != d.id.to_string()).collect();
        assert_eq!(differences(&again, &exchanged.objects), [""; 0], "{version}");
        assert_eq!(unnoticed(&d), [""; 0], "{version}");
    }
}

/// Neither what is at a path nor what it may be ever changes, but the most there may be of it, that goes up. A path that is
/// new, or a limit raised, is read again by a device whose version comes to know it: its level is a higher one.
#[test]
fn two_versions_read_what_each_other_says() {
    let all = versions();
    for (i, (version, then)) in all.iter().enumerate() {
        for (later, now) in &all[i + 1..] {
            assert_eq!(clashes_of(&then.values, &now.values), [""; 0], "between {version} and {later}");
            let same = then.values == now.values;
            assert!(
                now.level > then.level || (same && now.level == then.level),
                "{later} reads more than {version}: `FORMAT_LEVEL` goes up"
            );
        }
    }
}

#[test]
fn what_two_versions_do_not_read_the_same_is_found() {
    let now = values();
    let with = |path: &str, shape: &Value| {
        let mut then = now.clone();
        ignore(then.insert(path.into(), shape.clone()));
        then
    };
    let asks = |most: i64, more: &str| {
        let mut asks = now["device asks"].clone();
        asks[1] = json!(most);
        if !more.is_empty() {
            asks[2][more] = json!("instant");
        }
        asks
    };
    let mirrors = |most: i64| {
        let mut mirrors = now["device mirrors"].clone();
        mirrors[2]["wrote?"][2]["at"] = json!(["place", most]);
        mirrors
    };
    let title = json!({"text": ["line", 300], "source": ["line", 60]});
    for (path, then, found) in [
        ("note habit", json!("flag"), "note habit"),
        ("note title", json!("flag"), "note title"),
        ("note title", json!(["text", 600]), "note title"),
        ("note title", json!(["line", 601]), "note title"),
        ("note body", json!(["bytes", 1 << 30]), "note body"),
        ("note place", json!(["either", {"in": "uid"}]), "note place.project"),
        ("device type", json!(["one of", ["computer", "phone", "watch"]]), "device type"),
        ("device type", json!(["one of", ["computer"]]), "device type"),
        ("device port", json!(["number", 0, 65_535]), "device port"),
        ("device port", json!(["number", 1, 65_536]), "device port"),
        ("device asks", asks(101, ""), "device asks"),
        ("device asks", asks(100, "until"), "device asks[].until"),
        ("device mirrors", mirrors(1_001), "device mirrors[].wrote?[].at"),
        ("meeting title", title, "meeting title.source"),
    ] {
        let clashes = clashes_of(&with(path, &then), &now);
        assert_eq!(clashes.first().map(String::as_str), Some(found), "{path}: {then}");
    }
    for (path, then) in [
        ("note title", json!(["line", 10])),
        ("device port", json!(["number", 1_024, 2_048])),
        ("device asks", asks(1, "")),
        ("device mirrors", mirrors(10)),
        ("note title", now["note title"].clone()),
    ] {
        assert_eq!(clashes_of(&with(path, &then), &now), [""; 0], "{path}: {then}");
    }
    let mut fewer = now.clone();
    ignore(fewer.remove("device level"));
    assert_eq!(clashes_of(&fewer, &now), [""; 0], "a path the earlier one does not know");
}

/// What was there before the link is named after what it is: of two copies of a database, or of one file imported on two
/// computers, the same things have the same names, whatever the versions.
#[test]
fn the_names_two_devices_find_alone_never_change() {
    let db = Db::open_in_memory().unwrap();
    let p = project(&db, "Brindille", "");
    ignore(db.add_project_file(p, "stands.md", "md", 6, "Stands", false).unwrap());
    ignore(db.create_memo_folder("Relevés", None, None).unwrap());
    let [typed, imported] = ["Relire le plan", "Lu dans un fichier"].map(|title| note(&db, title, "Une ligne"));
    ignore(attach(&db, typed, "plan.png", b"Le plan du site."));
    run(
        &db,
        "INSERT INTO memo_origins (memo_id, source_path, content_sha256, imported_at) VALUES (?1, 'notes/lu.md', 'ab12', '')",
        &[&imported],
    );
    ignore(full(&db));
    for table in ["projects", "memo_folders", "memos", "extracts"] {
        run(&db, &format!("UPDATE {table} SET created_at='2026-12-01T11:00:00+01:00'"), &[]);
    }
    turn_on(&db, 1);
    capture(&db);
    let names = "SELECT kind || ' ' || uid FROM (SELECT kind, uid FROM sync_objects UNION ALL SELECT kind, uid FROM sync_items) ORDER BY 1";
    let never_others = [
        "action 1db24d55-062b-84a1-b523-1a09c4a1552c",
        "action 564fc5fd-b228-8e9b-9b22-1126427ea6d5",
        "action a6bd4e1a-276c-82d7-b818-0e5431449b93",
        "decision 06d4e5f3-8e96-829f-816a-a853e8bd29d1",
        "device 00000001",
        "extract d5a4d771-a8eb-8092-9d3b-1361fbf7ed72",
        "file 8aba189a-3e63-8341-82ac-e0fdc56e4cb3",
        "folder 9354212d-8f85-85b6-8b9b-f35275bccb4a",
        "line 12d81715-badf-8c92-b0b9-6187a09e2641",
        "line 530da4ab-d548-8e84-b026-1ffe4e926473",
        "line a904f27f-ef67-8c03-a939-5728f8ed4b02",
        "meeting 531e394e-8df0-84b8-be41-2fb503bdbb57",
        "meeting_doc b465339b-4638-8898-93b6-3860ba23092f",
        "meeting_doc ed1343e6-2e13-8a10-a1cc-a716b79fbab5",
        "note 1ca6959d-67b5-8a33-b235-36b920a4c873",
        "note fa67a990-bc4c-8113-b734-9ea9c10f0afd",
        "project 841b5d19-2012-8c05-99ab-2582fc9c6462",
        "project dfeaa1b6-be62-8f18-bb50-5b7f52c3b60d",
        "project_doc 65cc7380-6100-84dd-94c6-c5f82dc8f975",
    ];
    assert_eq!(texts(&db, names), never_others);
}
