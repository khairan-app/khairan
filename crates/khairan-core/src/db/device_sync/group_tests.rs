//! The devices of a group: who is in it, who is told, and what is kept of the exchanges with each.

use super::group::{Described, DeviceRow};
use super::testing::*;
use super::{NewSync, capture::Captured, objects::Mode};
use crate::db::Db;
use crate::device_sync::exchange::Source;
use crate::device_sync::stamp::DeviceId;
use crate::device_sync::state::Kind;
use std::time::Duration;

const HOME: &str = r#"[{"kind":"wifi","value":"192.168.7.20"}]"#;

/// The key of the device number `n`, and its name in the group.
fn key(n: u32) -> (String, DeviceId) {
    let mut key = [0; 32];
    key[28..].copy_from_slice(&n.to_be_bytes());
    (format!("{n:064x}"), DeviceId::of_key(&key))
}

fn listed(d: &Device) -> Vec<(String, bool)> {
    d.sync_devices().unwrap().into_iter().map(|r| (r.name, r.removed)).collect()
}

fn one(d: &Device, id: DeviceId) -> DeviceRow {
    d.sync_devices().unwrap().into_iter().find(|r| r.id == id).unwrap()
}

#[test]
fn a_device_welcomed_is_heard_of_by_the_others_and_so_is_its_removal() {
    let (a, b) = pair();
    let (key, id) = key(3);
    let phone = Described { id, key: &key, name: "iPhone de Camille", kind: "phone", addresses: "[]", port: None };
    a.sync_welcome(&phone).unwrap();
    b.read(&a);
    let known = [("Ordinateur 1".into(), false), ("Ordinateur 2".into(), false), ("iPhone de Camille".to_string(), false)];
    let sorted = |d: &Device| {
        let mut all = listed(d);
        all.sort();
        all
    };
    assert_eq!((sorted(&a), sorted(&b)), (known.to_vec(), known.to_vec()));
    assert_eq!((one(&b, id).kind.as_str(), one(&b, id).key.as_str()), ("phone", key.as_str()));

    assert!(b.sync_remove_device(id).unwrap());
    assert!(!b.sync_remove_device(id).unwrap(), "it was out already");
    a.read(&b);
    assert!(one(&a, id).removed && one(&b, id).removed);

    // It shows up again with a new code.
    a.sync_welcome(&Described { name: "iPhone", ..phone }).unwrap();
    b.read(&a);
    assert_eq!((one(&b, id).name.as_str(), one(&b, id).removed), ("iPhone", false));

    // A computer that was there and comes again listens where it did, until it says otherwise.
    b.sync_describe("Ordinateur 2", Some(47_474), HOME).unwrap();
    a.read(&b);
    let (key, id) = self::key(2);
    let again = Described { id, key: &key, name: "Ordinateur 2", kind: "computer", addresses: "[]", port: None };
    a.sync_welcome(&again).unwrap();
    assert_eq!((one(&a, id).port, one(&a, id).addresses.as_str()), (Some(47_474), HOME));
    a.sync_welcome(&Described { port: Some(47_475), ..again }).unwrap();
    assert_eq!((one(&a, id).port, one(&a, id).addresses.as_str()), (Some(47_475), "[]"));
}

#[test]
fn what_a_device_says_of_itself_is_told_once() {
    let (a, b) = pair();
    assert!(a.sync_describe("Portable de Camille", Some(47_474), HOME).unwrap());
    let said = |d: &Device| {
        let r = one(d, a.id);
        (r.name, r.port, r.addresses)
    };
    b.read(&a);
    assert_eq!(said(&b), ("Portable de Camille".into(), Some(47_474), HOME.into()));
    let seq = a.seq();
    assert!(!a.sync_describe("Portable de Camille", Some(47_474), HOME).unwrap());
    capture(&a);
    assert_eq!(a.seq(), seq, "nothing to tell again");
    // The direct way is turned off: it is not reached any more.
    assert!(a.sync_describe("Portable de Camille", None, "[]").unwrap());
    b.read(&a);
    assert_eq!(said(&b), ("Portable de Camille".into(), None, "[]".into()));
}

#[test]
fn how_the_last_exchange_with_each_device_went_is_kept() {
    let (a, b) = pair();
    let last = |a: &Device| {
        let r = one(a, b.id);
        (r.via, r.last_at.is_some(), r.error)
    };
    assert_eq!(last(&a), (None, false, None));
    a.sync_exchanged(b.id, Err("hors de portée")).unwrap();
    assert_eq!(last(&a), (None, false, Some("hors de portée".into())));
    a.sync_exchanged(b.id, Ok("wifi")).unwrap();
    assert_eq!(last(&a), (Some("wifi".into()), true, None));
    let at = one(&a, b.id).last_at;
    // The last one that went to its end stays.
    a.sync_exchanged(b.id, Err("hors de portée")).unwrap();
    assert_eq!((last(&a), one(&a, b.id).last_at), ((Some("wifi".into()), true, Some("hors de portée".into())), at));
    // How far it was read has not moved: nothing is read twice.
    assert_eq!(a.sync_read_so_far(Source::Direct(b.id)).unwrap(), Some(b.sync_place().unwrap()));
    // One that is not in the group leaves nothing.
    a.sync_remove_device(b.id).unwrap();
    a.sync_exchanged(b.id, Ok("wifi")).unwrap();
    a.sync_exchanged(device(9), Ok("wifi")).unwrap();
    assert_eq!((last(&a), count(&a, "sync_peers")), ((None, false, None), 0));
}

#[test]
fn a_device_that_joins_knows_its_host_and_leaves_it_to_speak_for_itself() {
    let a = Device::first(1);
    a.sync_describe("Portable de Camille", Some(47_474), HOME).unwrap();
    // It said so a while ago: what its code says is written here later, and yet wins over nothing.
    run(&a, "UPDATE sync_dirty SET at = at - 5000 WHERE at > 0", &[]);
    note(&a, "Cygne", "Le plan");
    let ((host_key, host), (key, id)) = (key(1), key(2));
    let db = Db::open_in_memory().unwrap();
    db.start_device_sync(NewSync {
        group: GROUP,
        device: id,
        key: &key,
        name: "Ordinateur 2",
        joining: true,
        // As its code gave it: the name is missing, and it was reached by one address only.
        host: Some(Described { id: host, key: &host_key, name: "", kind: "computer", addresses: "[]", port: Some(1) }),
        host_file: None,
    })
    .unwrap();
    let b = Device::on(db);
    assert_eq!(host, a.id);
    assert_eq!((one(&b, host).port, one(&b, host).removed), (Some(1), false));
    capture(&b);
    assert_eq!(b.capture_changes(Duration::ZERO).unwrap(), Some(Captured::default()));
    assert!(b.sync_changes(a.id, None, 10).unwrap().objects.iter().all(|o| o.u != host.to_string()), "nothing is said for the host");

    b.read(&a);
    let r = one(&b, host);
    assert_eq!((r.name.as_str(), r.port, r.addresses.as_str()), ("Portable de Camille", Some(47_474), HOME));
    assert_eq!(b.device_sync_state().unwrap().unwrap().mode, Mode::Steady);
    // And the host hears nothing of itself but what it said.
    let before = a.value_of(host);
    a.read(&b);
    assert_eq!(a.value_of(host), before);
    assert_eq!(one(&a, id).name, "Ordinateur 2");
}

impl Device {
    /// What the group knows of the device `id`.
    fn value_of(&self, id: DeviceId) -> Vec<(String, serde_json::Value)> {
        let of = format!("{} {id} ", Kind::Device.as_str());
        self.all().into_iter().filter(|(path, _)| path.starts_with(&of)).collect()
    }
}
