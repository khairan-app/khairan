//! A made-up group whose devices tell each other everything there is to tell, once at least.

use super::super::files_tests::attach;
use super::super::meeting_apply_tests::full;
use super::super::meeting_testing::*;
use super::super::objects;
use super::super::reading::object;
use super::super::testing::*;
use crate::db::NewNote;
use crate::device_sync::state::Kind;
use crate::device_sync::wire::Object;
use serde_json::{Value, json};

const AT: &str = "2026-12-01T11:00:00+01:00";

/// All that `d` says of what it knows.
pub(super) fn said(d: &Device) -> Vec<Object> {
    let all = d.with_sync(|t, counters| {
        let known = objects::select(t, "state <> '{}' ORDER BY kind, uid", [])?;
        known.iter().map(|k| object(t, counters, (k.kind, &k.uid, false), None)).collect::<anyhow::Result<Vec<_>>>()
    });
    all.unwrap().unwrap().into_iter().filter(|o| o.d.is_some() || !o.f.is_empty()).collect()
}

/// All that one of two computers says, once a phone was in their group too, and what it gives of the attachments.
pub(super) fn everything() -> (Vec<Object>, Vec<String>) {
    let (a, b) = pair();
    let phone = Device::joining(3);
    run(&phone, "UPDATE sync_devices SET type='phone'", &[]);
    sync(&a, &phone);

    let plan = "Le plan du site.";
    let note = notes(&a, plan);
    what_goes(&a, &b);
    let meeting = a_meeting(&a);
    sync(&a, &b);
    what_changes(&a, &b, note, &meeting);
    devices(&a, &phone, &meeting);
    sync(&a, &phone);
    assert!(a.sync_remove_device(phone.id).unwrap());
    sync(&a, &b);
    (said(&a), vec![plan.into()])
}

/// A project with two notes: one in a folder of a folder, with an attachment that is `plan`.
fn notes(a: &Device, plan: &str) -> i64 {
    let p = project(a, "Brindille", "Le marché du samedi");
    a.save_project_status(p, "Le marché ouvre samedi.", None).unwrap();
    ignore(a.add_project_file(p, "stands.md", "md", 6, "Stands", true).unwrap());
    let folder = a.create_memo_folder("Relevés", None, Some(p)).unwrap();
    let inner = a.create_memo_folder("Décembre", Some(folder), None).unwrap();
    ignore(note_in(a, "Suivi du marché", "Une ligne", Some(p), None));
    let note = note_in(a, "Relire le plan", "![](plan.png)", Some(p), Some(inner));
    run(a, "UPDATE memos SET day='2026-12-01' WHERE id=?1", &[&note]);
    ignore(a.set_memo_tags(note, &["À relire".into()]).unwrap());
    assert!(a.set_memo_pinned(note, true).unwrap());
    let (file, _) = attach(a, note, "plan.png", plan.as_bytes());
    run(a, "UPDATE memo_embeds SET file_id=?1 WHERE memo_id=?2", &[&file, &note]);
    run(a, "UPDATE projects SET template='daily', language='fr', archived=1, retention_days=30 WHERE id=?1", &[&p]);
    note
}

/// One of each kind is told, then locked, thrown away or deleted.
fn what_goes(a: &Device, b: &Device) {
    let [locked, thrown, deleted] = ["Loyers", "Vieille idée", "Brouillon"].map(|title| note(a, title, "Une ligne"));
    let [closed, old, gone] = ["Point loyers", "Vieux point", "Essai"].map(|title| meeting(a, title, &["Une phrase."]));
    let [secret, over] = ["Loyers", "Essais"].map(|name| project(a, name, "Un contexte"));
    let folder = a.create_memo_folder("À vider", None, None).unwrap();
    sync(a, b);
    lock(a, locked, true);
    ignore(a.trash_memo(thrown).unwrap());
    erase(a, deleted);
    a.set_confidential(&closed, true).unwrap();
    ignore(a.trash_meeting(&old).unwrap());
    ignore(a.delete_meeting(&gone).unwrap());
    lock_project(a, secret, true);
    ignore(a.delete_project(over, false).unwrap());
    ignore(a.delete_memo_folder(folder).unwrap());
    sync(a, b);
}

/// A meeting with something of everything, whatever wrote it: a summary, a file, the user.
fn a_meeting(a: &Device) -> String {
    let later = meeting(a, "Point Hublot", &["Tout est prêt."]);
    let id = full(a);
    for text in ["Entre nous.", "À effacer."] {
        ignore(say(a, &id, text));
    }
    let mark = NewNote { meeting_id: &id, text: "", source: "user", kind: "mark", at_s: Some(12.5), private: false, ts: Some(AT) };
    ignore(a.insert_note(&mark).unwrap());
    let of_the_meeting = [
        "INSERT INTO meeting_origins (meeting_id, kind, name, external_id, imported_at) VALUES (?1, 'transcript', 'point.vtt', 'abc', ?2)",
        "INSERT INTO meeting_shares (meeting_id, share_id, imported_from, imported_at, exported_at) \
         VALUES (?1, '0b9d7c1a-52e6-4a0c-9f2b-6d5c1e7a8f30', 'Inès', ?2, ?2)",
        "INSERT INTO report_refs (meeting_id, kind, ref, title, url, verified, note, merged_from) SELECT ?1, 'ticket', 'CYG-12', \
         'Livrer le site', 'https://tickets.exemple.fr/CYG-12', 1, 'ouvert', 'Inès' WHERE ?2 <> ''",
        "UPDATE reports SET model='un modèle', correlated=1, correlation_notes_rev=0, edited=1 WHERE meeting_id=?1 AND ?2 <> ''",
        "UPDATE decisions SET summary_text='Livrer lundi', merged_from='Inès', replaced_by='Livrer jeudi', replaced_at=?2 WHERE meeting_id=?1",
    ];
    for sql in of_the_meeting {
        run(a, sql, &[&id, &AT]);
    }
    run(a, "UPDATE decisions SET replaced_in=?2 WHERE meeting_id=?1", &[&id, &later]);
    let corrected = "due='2026-12-03', due_restated=1, summary_text='Tout relire', summary_owner='Camille', owner_edited=1, \
                     due_edited_at=?2, merged_from='Inès' WHERE meeting_id=?1";
    run(a, &format!("UPDATE actions SET {corrected} AND text='Relire'"), &[&id, &AT]);
    run(a, &format!("UPDATE removed_actions SET {corrected}"), &[&id, &AT]);
    // From notes that may still be read.
    let rev = a.notes_rev().unwrap();
    run(a, "UPDATE reports SET correlation_notes_rev=?1", &[&rev]);
    run(a, "UPDATE actions SET check_notes_rev=?1 WHERE check_status IS NOT NULL", &[&rev]);
    id
}

/// What the others know already becomes something else.
fn what_changes(a: &Device, b: &Device, note: i64, id: &str) {
    write(b, b.same(a, Kind::Note, note), "![](plan.png)\n\nVu avec Zoé.");
    hide(a, id, 4);
    ignore(a.delete_segment(sentence(a, id, 5)).unwrap());
}

/// Where the computer is, and what the phone asked of it.
fn devices(a: &Device, phone: &Device, id: &str) {
    let addresses: Vec<Value> = [("wifi", "192.0.2.10"), ("tailscale", "100.64.0.10"), ("name", "ordinateur.local")]
        .iter()
        .map(|(kind, value)| json!({"kind": kind, "value": value}))
        .collect();
    let asks = ["1", "2", "3"].map(|n| UID.replace('0', n));
    let answers: Vec<Value> =
        asks.iter().zip(["writing", "written", "failed"]).map(|(ask, state)| json!({"ask": ask, "state": state})).collect();
    let copies = "SELECT json_group_array(json_object('of', m.uid, 'at', 'attachments/' || f.name, 'is', f.sha256)) \
                  FROM memo_files f JOIN memos m ON m.id = f.memo_id";
    let wrote: Value = serde_json::from_str(&column(a, copies)[0]).unwrap();
    let mirrors = json!([
        {"of": a.uid(Kind::Project, 1), "since": "2026-12-01T08:30:00Z"},
        {"of": a.uid(Kind::Folder, 1), "since": "2026-12-02T08:30:00Z", "from": [phone.id.to_string()], "wrote": wrote},
    ]);
    let codex = json!({"name": "Codex", "company": "OpenAI"});
    let ai = json!({"report": [codex], "question": [codex, {"name": "OpenCode"}, {}]});
    let own = "UPDATE sync_devices SET port=49321, addresses=?2, answers=?3, mirrors=?4, ai=?5 WHERE id=?1";
    let said = [json!(addresses), json!(answers), mirrors, ai].map(|v| v.to_string());
    run(a, own, &[&a.id.to_string(), &said[0], &said[1], &said[2], &said[3]]);
    let ask = json!([{"id": asks[0], "report": a.name(id), "to": a.id.to_string(), "at": "2026-12-01T10:00:00Z"}]);
    run(phone, "UPDATE sync_devices SET asks=?2 WHERE id=?1", &[&phone.id.to_string(), &ask.to_string()]);
}

const UID: &str = "00000000-0000-4000-8000-000000000000";
