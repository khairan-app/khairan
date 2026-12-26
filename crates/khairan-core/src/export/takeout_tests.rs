#![cfg(test)]
//! What a phone exports (#1457), read back by the computer's « Importer des notes… ». Invented data only.

use super::*;
use crate::Db;
use crate::core::{Core, CoreOptions, DeviceKind, MemoInput};
use crate::db::NewSegment;
use crate::memo_import::MemoImportRequest;
use crate::model::{Meeting, MemoFilter};
use base64::Engine;
use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;

/// A tiny PNG: its signature, then anything.
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR-plan-cygne";

fn core() -> Core {
    Core::new(Db::open_in_memory().unwrap(), Default::default()).unwrap()
}

fn b64(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

fn note(core: &Core, title: &str, body: &str) -> i64 {
    core.create_memo(MemoInput { title: Some(title.into()), body: Some(body.into()), ..Default::default() }).unwrap().id
}

fn set_body(core: &Core, id: i64, body: &str) {
    core.update_memo(id, MemoInput { body: Some(body.into()), ..Default::default() }).unwrap();
}

fn confidential(core: &Core, id: i64) {
    core.update_memo(id, MemoInput { confidential: Some(true), ..Default::default() }).unwrap();
}

fn meeting(core: &Core, id: &str, title: &str, status: &str, confidential: bool) {
    core.db()
        .insert_meeting(&Meeting {
            id: id.into(),
            title: Some(title.into()),
            title_source: None,
            started_at: "2026-11-24T10:00:00+01:00".into(),
            ended_at: None,
            status: status.into(),
            confidential,
            agent_provider: None,
            agent_session_id: None,
            correlation: None,
            call_app: None,
            project_id: None,
        })
        .unwrap();
}

fn said(core: &Core, meeting: &str, text: &str, private: bool) {
    core.db()
        .insert_segment(&NewSegment {
            meeting_id: meeting.into(),
            ts: "2026-11-24T10:00:05+01:00".into(),
            t0: Some(5.0),
            t1: Some(7.0),
            channel: "mic".into(),
            speaker: "Moi".into(),
            text: text.into(),
            private,
            is_echo: false,
        })
        .unwrap();
}

fn export(core: &Core, confidential: bool) -> Takeout {
    core.write_takeout(confidential, |_, _| {}, &AtomicBool::new(false)).unwrap().unwrap()
}

/// Every entry of every part, by name.
fn entries(out: &Takeout) -> BTreeMap<String, Vec<u8>> {
    let mut all = BTreeMap::new();
    for part in &out.files {
        let mut zip = zip::ZipArchive::new(File::open(part).unwrap()).unwrap();
        for i in 0..zip.len() {
            let mut entry = zip.by_index(i).unwrap();
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).unwrap();
            assert!(all.insert(entry.name().unwrap().into_owned(), bytes).is_none(), "one entry per name");
        }
    }
    all
}

fn text_of(all: &BTreeMap<String, Vec<u8>>) -> String {
    all.values().map(|b| String::from_utf8_lossy(b).into_owned()).collect::<Vec<_>>().join("\n")
}

fn import(out: &Takeout) -> Core {
    let computer = core();
    for part in &out.files {
        let done = computer.import_memos(&MemoImportRequest { path: part.display().to_string(), ..Default::default() }).unwrap();
        assert_eq!(done.failed, []);
    }
    computer
}

/// A note as two cores can compare it: its folders by name, the numbers of its references replaced
/// by what they name.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Seen {
    folder: Vec<String>,
    title: String,
    body: String,
    tags: Vec<String>,
    created: i64,
    updated: i64,
    files: BTreeSet<(String, Vec<u8>)>,
}

fn seen(core: &Core) -> Vec<Seen> {
    let folders = core.db().memo_folders().unwrap();
    let instant = |s: &str| khairan_protocol::parse_rfc3339(s).unwrap().timestamp().as_second();
    let all = core.db().list_memo_summaries(&MemoFilter::default()).unwrap();
    let mut out: Vec<Seen> = all
        .iter()
        .map(|s| {
            let m = core.memo(s.id).unwrap();
            let mut folder = Vec::new();
            let mut at = m.folder_id;
            while let Some(f) = folders.iter().find(|f| Some(f.id) == at) {
                folder.insert(0, f.name.clone());
                at = f.parent_id;
            }
            if let Some(p) = m.project_id {
                folder.insert(0, core.db().get_project(p).unwrap().unwrap().name);
            }
            let mut body = m.body.clone();
            let mut files = BTreeSet::new();
            for f in core.list_memo_files(m.id).unwrap() {
                body = body.replace(&format!("steno:file/{})", f.id), &format!("file:{})", f.name));
                files.insert((f.name.clone(), std::fs::read(core.memo_file_copy_to_share(f.id).unwrap()).unwrap()));
            }
            for other in &all {
                let title = core.memo(other.id).unwrap().title;
                body = body.replace(&format!("steno:note/{})", other.id), &format!("note:{title})"));
            }
            Seen { folder, title: m.title, body, tags: m.tags, created: instant(&m.created_at), updated: instant(&m.updated_at), files }
        })
        .collect();
    out.sort();
    out
}

#[test]
fn the_computer_reads_back_the_same_notes_folders_tags_and_images() {
    let phone = core();
    let project = phone.create_project("Atelier Cygne").unwrap().project.id;
    let travel = phone.create_memo_folder("Voyages", None, None).unwrap().id;
    let summer = phone.create_memo_folder("Été 2026", Some(travel), None).unwrap().id;
    let quotes = phone.create_memo_folder("Devis", None, Some(project)).unwrap().id;

    let list = note(&phone, "Liste : \"départ\" (v2)", "Passeport\n\n- [ ] billets");
    phone.move_memo(list, Some(summer), None).unwrap();
    phone.set_memo_tags(list, &["voyage".into(), "été".into()]).unwrap();
    let plan = note(&phone, "Plan", "");
    let image = phone.add_memo_file(plan, "plan du port (1).png", &b64(PNG)).unwrap();
    let text = phone.add_memo_file(plan, "tarifs.txt", &b64(b"Dix euros")).unwrap();
    set_body(
        &phone,
        plan,
        &format!("Voir [la liste](steno:note/{list}).\n\n![le plan](steno:file/{})\n\n[tarifs](steno:file/{})", image.id, text.id),
    );
    phone.move_memo(plan, Some(quotes), None).unwrap();
    note(&phone, "", "# Un titre dans le texte\nsans titre à part");
    note(&phone, "", "Acheter du pain");
    note(&phone, "Plan", "un autre Plan, au même endroit");
    note(&phone, "Plan", "et un troisième");

    let out = export(&phone, false);
    assert_eq!((out.files.len(), out.notes, out.meetings), (1, 6, 0));
    let computer = import(&out);
    assert_eq!(seen(&computer), seen(&phone));
}

#[test]
fn an_empty_phone_reads_back_an_export_whole_and_only_once() {
    let phone = core();
    let project = phone.create_project("Atelier Cygne").unwrap().project.id;
    let travel = phone.create_memo_folder("Voyages", None, None).unwrap().id;
    let quotes = phone.create_memo_folder("Devis", None, Some(project)).unwrap().id;
    let list = note(&phone, "Liste", "Passeport");
    phone.move_memo(list, Some(travel), None).unwrap();
    phone.set_memo_tags(list, &["voyage".into()]).unwrap();
    let plan = note(&phone, "Plan", "");
    let image = phone.add_memo_file(plan, "plan.png", &b64(PNG)).unwrap();
    let prices = phone.add_memo_file(plan, "tarifs.txt", &b64(b"Dix euros")).unwrap();
    set_body(&phone, plan, &format!("![le plan](steno:file/{})\n\n[tarifs](steno:file/{})", image.id, prices.id));
    phone.move_memo(plan, Some(quotes), None).unwrap();
    let secret = note(&phone, "Code du local", "1234");
    confidential(&phone, secret);
    note(&phone, "", "Acheter du pain");
    meeting(&phone, "m1", "Point Nova", "done", false);
    said(&phone, "m1", "bonjour à tous", false);

    // Two archives, chosen together.
    let limits = Limits { notes: 3, entries: 100, bytes: 1 << 20 };
    let out = phone.write_takeout_within(limits, true, |_, _| {}, &AtomicBool::new(false)).unwrap().unwrap();
    assert_eq!(out.files.len(), 2);

    let empty = Core::new(Db::open_in_memory().unwrap(), CoreOptions { device: DeviceKind::Phone, ..Default::default() }).unwrap();
    assert_eq!(empty.inspect_memo_files(&out.files).unwrap().new_count, 5);
    let never = AtomicBool::new(false);
    let done = empty.import_memo_files(&out.files, &MemoImportRequest::default(), &mut |_| {}, &never).unwrap();
    assert_eq!((done.created.len(), done.existing, done.failed.len()), (5, 0, 0));
    let (meetings, notes): (Vec<Seen>, Vec<Seen>) = seen(&empty).into_iter().partition(|n| n.folder == ["Réunions"]);
    assert_eq!(notes, seen(&phone));
    assert_eq!(meetings.len(), 1);
    assert!(meetings[0].body.contains("bonjour à tous"), "{}", meetings[0].body);
    let kept: Vec<String> = empty
        .db()
        .list_memo_summaries(&MemoFilter::default())
        .unwrap()
        .into_iter()
        .filter(|s| s.confidential)
        .map(|s| empty.memo(s.id).unwrap().title)
        .collect();
    assert_eq!(kept, ["Code du local"]);

    assert_eq!(empty.inspect_memo_files(&out.files).unwrap().new_count, 0);
    let again = empty.import_memo_files(&out.files, &MemoImportRequest::default(), &mut |_| {}, &never).unwrap();
    assert_eq!((again.created.len(), again.existing), (0, 5));
}

#[test]
fn what_is_confidential_is_left_out_and_counted_and_included_only_when_asked() {
    let phone = core();
    let secret_project = phone.create_project("Projet Hublot").unwrap().project.id;
    note(&phone, "Ouverte", "");
    let secret = note(&phone, "Titre secret", "corps secret");
    confidential(&phone, secret);
    let filed = note(&phone, "Dans le projet", "budget secret");
    phone.move_memo(filed, None, Some(secret_project)).unwrap();
    confidential(&phone, filed);
    let gone = note(&phone, "Jetée", "à la corbeille");
    phone.delete_memo(gone).unwrap();
    meeting(&phone, "open", "Point ouvert", "done", false);
    said(&phone, "open", "bonjour à tous", false);
    said(&phone, "open", "aparté entre nous", true);
    meeting(&phone, "closed", "Point secret", "done", true);
    said(&phone, "closed", "chiffre secret", false);
    meeting(&phone, "later", "Point prévu", "planned", false);
    meeting(&phone, "trashed", "Point jeté", "done", false);
    phone.trash_meeting("trashed").unwrap();

    let counts = phone.takeout_counts().unwrap();
    assert_eq!(counts, TakeoutCounts { notes: 1, meetings: 1, confidential_notes: 2, confidential_meetings: 1 });

    let out = export(&phone, false);
    assert_eq!((out.notes, out.meetings), (1, 1));
    let written = entries(&out);
    let all = text_of(&written);
    assert!(all.contains("bonjour à tous"));
    for never in
        ["Titre secret", "corps secret", "budget secret", "chiffre secret", "aparté", "à la corbeille", "Point jeté", "Point prévu"]
    {
        assert!(!all.contains(never), "{never} left the phone");
    }
    assert!(!written.keys().any(|name| name.contains("secret") || name.contains("Hublot")), "{:?}", written.keys());

    let out = export(&phone, true);
    assert_eq!((out.notes, out.meetings), (3, 2));
    let all = text_of(&entries(&out));
    for there in ["corps secret", "budget secret", "chiffre secret"] {
        assert!(all.contains(there), "{there} was asked for");
    }
    for never in ["aparté", "à la corbeille", "Point jeté", "Point prévu"] {
        assert!(!all.contains(never), "{never} is never exported");
    }

    // What was confidential on the phone stays so on the computer.
    let computer = import(&out);
    let mut flags: Vec<(String, bool)> = computer
        .db()
        .list_memo_summaries(&MemoFilter::default())
        .unwrap()
        .into_iter()
        .map(|s| (computer.memo(s.id).unwrap().title.split(" — ").next().unwrap().to_string(), s.confidential))
        .collect();
    flags.sort();
    let expected = [("Dans le projet", true), ("Ouverte", false), ("Point ouvert", false), ("Point secret", true), ("Titre secret", true)];
    assert_eq!(flags, expected.map(|(title, secret)| (title.to_string(), secret)));
}

#[test]
fn a_large_history_is_cut_in_archives_the_computer_accepts() {
    let phone = core();
    let mut ids = Vec::new();
    for i in 0..7 {
        ids.push(note(&phone, &format!("Note {i}"), ""));
    }
    let image = phone.add_memo_file(ids[5], "plan.png", &b64(PNG)).unwrap();
    set_body(&phone, ids[5], &format!("![plan](steno:file/{})", image.id));
    set_body(&phone, ids[0], &format!("[la sixième](steno:note/{})", ids[5]));
    set_body(&phone, ids[4], &format!("[la sixième](steno:note/{})", ids[5]));
    meeting(&phone, "m1", "Point Nova", "done", false);

    let limits = Limits { notes: 3, entries: 100, bytes: 1 << 20 };
    let out = phone.write_takeout_within(limits, false, |_, _| {}, &AtomicBool::new(false)).unwrap().unwrap();
    assert_eq!(out.files.len(), 3);
    let names: Vec<String> = out.files.iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
    assert!(names[0].starts_with("khairan-") && names[0].ends_with("-1.zip") && names[2].ends_with("-3.zip"), "{names:?}");
    let computer = import(&out);
    assert_eq!(computer.db().list_memo_summaries(&MemoFilter::default()).unwrap().len(), 8);
    // A link stays one within its archive, and reads as its words when its note is in another.
    let of = |title: &str| seen(&computer).into_iter().find(|s| s.title == title).unwrap().body;
    assert_eq!(of("Note 4"), "[la sixième](note:Note 5)");
    assert_eq!(of("Note 0"), "Note 5");
}

#[test]
fn a_cancelled_or_discarded_export_leaves_nothing() {
    let phone = core();
    for i in 0..5 {
        note(&phone, &format!("Note {i}"), "texte");
    }
    let temporary = || std::fs::read_dir(crate::paths::opened_files_dir()).map_or(0, |d| d.count());
    let cancel = AtomicBool::new(false);
    let mut steps = Vec::new();
    let out = phone
        .write_takeout(
            false,
            |done, total| {
                steps.push((done, total));
                cancel.store(done == 2, Ordering::Relaxed);
            },
            &cancel,
        )
        .unwrap();
    assert!(out.is_none());
    assert_eq!(steps.last(), Some(&(2, 5)));
    assert_eq!(temporary(), 0);

    let out = export(&phone, false);
    assert_eq!(temporary(), 1);
    phone.discard_takeouts();
    assert_eq!(temporary(), 0);
    assert!(!out.files[0].exists());
}
