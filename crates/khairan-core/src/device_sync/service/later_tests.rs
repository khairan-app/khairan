//! The images and files of the notes, that come to a phone once the texts are there.

use super::tests::{A_WHILE, Computer, HERE, LONG, RHYTHM, until};
use super::{Listen, Network};
use crate::core::{Ground, MemoInput};
use crate::db::Db;
use crate::device_sync::direct::Listener;
use crate::device_sync::exchange::{Engine, Source};
use crate::device_sync::later::Later;
use crate::device_sync::memory::sha256;
use crate::device_sync::stamp::DeviceId;
use crate::device_sync::wire::{Object, Page, Place, Want, WantedFile};
use crate::events::CoreEvent;
use crate::model::{DeviceSyncFiles, DeviceSyncFilesWait, MemoFilter};
use anyhow::Result;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use tempfile::TempDir;

/// What the computers of these tests have, by SHA-256: each thread of a unit test has a folder of its own, and those that answer
/// have none of the files of the one that wrote the notes.
static CONTENTS: Mutex<BTreeMap<String, Vec<u8>>> = Mutex::new(BTreeMap::new());

/// The engine of a computer that has them. Each takes a moment to come. What is second is called each time it has read a device.
struct Answers(Arc<dyn Engine>, fn());

impl Engine for Answers {
    fn is_with(&self, peer: DeviceId) -> Result<bool> {
        self.0.is_with(peer)
    }
    fn met(&self, peer: DeviceId, read: Option<&Place>) -> Result<()> {
        self.0.met(peer, read)
    }
    fn read_so_far(&self, from: Source) -> Result<Option<Place>> {
        self.0.read_so_far(from)
    }
    fn set_read(&self, from: Source, at: &Place) -> Result<()> {
        self.0.set_read(from, at)?;
        (self.1)();
        Ok(())
    }
    fn changes(&self, peer: DeviceId, since: Option<&Place>, limit: usize) -> Result<Page> {
        self.0.changes(peer, since, limit)
    }
    fn missing(&self, page: &Page) -> Result<Vec<Want>> {
        self.0.missing(page)
    }
    fn values(&self, wants: &[Want], max_bytes: usize) -> Result<Vec<Object>> {
        self.0.values(wants, max_bytes)
    }
    fn apply(&self, objects: &[Object]) -> Result<()> {
        self.0.apply(objects)
    }
    fn finish(&self) -> Result<()> {
        self.0.finish()
    }
    fn wanted_files(&self, limit: usize) -> Result<Vec<WantedFile>> {
        self.0.wanted_files(limit)
    }
    fn later(&self) -> Option<&Later> {
        self.0.later()
    }
    fn is_told(&self, peer: DeviceId) -> Result<bool> {
        self.0.is_told(peer)
    }
    fn file(&self, sha256: &str) -> Result<Option<Vec<u8>>> {
        thread::sleep(Duration::from_millis(10));
        Ok(CONTENTS.lock().unwrap().get(sha256).cloned())
    }
    fn store_file(&self, sha256: &str, content: &[u8]) -> Result<()> {
        self.0.store_file(sha256, content)
    }
}

const LISTEN: Listen = |port, identity, engine, peers, code, events| {
    Listener::start_here(port, identity, Arc::new(Answers(engine, || ())), peers, code, events)
};

/// A computer that goes to nobody: only what answers has the contents.
fn computer() -> Computer {
    Computer::still_on(RHYTHM, Network { listen: LISTEN, ..HERE })
}

/// Writes the note `title` on `computer`, with `images`, then `files`.
fn shows(computer: &Computer, title: &str, images: usize, files: usize) {
    let id = computer.core.create_memo(MemoInput { title: Some(title.into()), ..Default::default() }).unwrap().id;
    for n in 0..images + files {
        let (start, end) = if n < images { ("\u{89}PNG\r\n\u{1a}\n", "png") } else { ("", "txt") };
        // The first byte of an image is not one of a text.
        let content: Vec<u8> = start.chars().map(|c| u8::try_from(c).unwrap()).chain(format!("{title} {n:03}").into_bytes()).collect();
        computer.core.add_memo_file(id, &format!("{n:03}.{end}"), &STANDARD.encode(&content)).unwrap();
        CONTENTS.lock().unwrap().insert(sha256(&content), content);
    }
}

/// Bytes free on a phone where nothing is short, and on one where little is left.
const PLENTY: u64 = 50_000_000_000;
const LITTLE: u64 = 500_000_000;

/// Where a phone is.
struct There {
    costly: AtomicBool,
    room: AtomicU64,
}

impl There {
    fn new(costly: bool, room: u64) -> Arc<There> {
        Arc::new(There { costly: AtomicBool::new(costly), room: AtomicU64::new(room) })
    }
}

/// A phone that is `there`, on the data folder `dir`.
fn phone_on(dir: &Arc<TempDir>, there: &Arc<There>) -> Computer {
    let (a, b) = (there.clone(), there.clone());
    let ground = Ground::new(move || a.costly.load(Ordering::SeqCst), move || Some(b.room.load(Ordering::SeqCst)));
    Computer::phone_on(dir, RHYTHM, ground)
}

fn phone(there: &Arc<There>) -> Computer {
    phone_on(&Arc::new(tempfile::tempdir().unwrap()), there)
}

/// What is still to come on `phone`.
fn files(phone: &Computer) -> DeviceSyncFiles {
    phone.state().files.expect("a phone says it")
}

fn note(on: &Computer, title: &str) -> i64 {
    on.core.list_memos(&MemoFilter::default()).unwrap().into_iter().find(|m| m.title == title).unwrap().id
}

#[test]
fn images_come_to_a_phone_by_themselves() {
    let computer = computer();
    shows(&computer, "Cygne", 6, 2);
    let phone = phone(&There::new(false, PLENTY));
    let mut told = phone.core.subscribe();
    phone.joins(&computer);
    let all = DeviceSyncFiles { left: 0, bytes: 0, waits: None, any_network: false };
    until("all of them came", || files(&phone) == all);
    let cygne = note(&phone, "Cygne");
    assert_eq!((phone.core.list_memo_files(cygne).unwrap().len(), phone.core.list_awaited_files(cygne).unwrap().len()), (8, 0));
    // Then as soon as a note that is new is there: nothing else would have the phone go back to the computer.
    shows(&computer, "Hublot", 1, 0);
    phone.core.device_sync_now().unwrap();
    phone.hears_of("Hublot");
    until("its image came", || files(&phone) == all);
    // The interface saw how many were to come, and hears that none is.
    let mut seen = Vec::new();
    until("it was told", || {
        while let Ok(e) = told.try_recv() {
            if let CoreEvent::DeviceSync(s) = e {
                seen.extend(s.files);
            }
        }
        seen.last() == Some(&all)
    });
    assert!([8, 1].iter().all(|n| seen.iter().any(|f| f.left == *n)), "{seen:?}");
    assert!(seen.iter().all(|f| (f.left == 0) == (f.bytes == 0)), "{seen:?}");
    // A computer has nothing to say of it: it takes them as they come.
    assert_eq!(computer.state().files, None);
    computer.core.device_sync_fetch_files(1, None).unwrap();
}

#[test]
fn many_images_hold_back_nothing_that_is_written_meanwhile() {
    let computer = computer();
    shows(&computer, "Cygne", 400, 0);
    let phone = phone(&There::new(false, PLENTY));
    phone.core.device_sync_join(&computer.code(), None).unwrap();
    until("the first ones came", || phone.state().files.is_some_and(|f| (1..400).contains(&f.left)));
    computer.writes("Hublot");
    phone.hears_of("Hublot");
    phone.writes("Brindille");
    computer.hears_of("Brindille");
    assert!(files(&phone).left > 0, "all of them came first");

    // Nor does the phone wait for them when it goes to sleep…
    phone.writes("Verger");
    let start = Instant::now();
    phone.core.device_sync_sleep(LONG);
    assert!(start.elapsed() < LONG / 3, "{:?}", start.elapsed());
    assert!(computer.titles().contains(&"Verger".to_string()));
    let had = files(&phone).left;
    assert!(had > 0, "all of them came first");
    thread::sleep(A_WHILE);
    assert_eq!(files(&phone).left, had, "one came while it slept");
    phone.core.device_sync_wake();
    until("they come again", || files(&phone).left < had);
    // … nor when the app quits.
    phone.writes("Potager");
    let start = Instant::now();
    let dir = phone.quits();
    assert!(start.elapsed() < LONG / 3, "{:?}", start.elapsed());
    assert!(computer.titles().contains(&"Potager".to_string()));
    assert!(Db::open(&dir.path().join("khairan.db")).unwrap().sync_wanted_count().unwrap() > 0, "all of them came first");
}

/// The app is left at the very moment an exchange ends: what was written while it lasted leaves all the same.
#[test]
fn what_is_written_while_an_exchange_ends_is_told_before_the_phone_sleeps() {
    /// Held, the computer does not say that it has read the phone, which it then `HAS`.
    static READS: Mutex<()> = Mutex::new(());
    static HAS: AtomicBool = AtomicBool::new(false);
    const LATE: Listen = |port, identity, engine, peers, code, events| {
        let read = || {
            HAS.store(true, Ordering::SeqCst);
            drop(READS.lock().unwrap());
        };
        Listener::start_here(port, identity, Arc::new(Answers(engine, read)), peers, code, events)
    };
    let computer = Computer::still_on(RHYTHM, Network { listen: LATE, ..HERE });
    let phone = Computer::phone();
    phone.joins(&computer);
    let service = &phone.core.inner.device_sync;
    until("the loop has nothing left to settle", || !service.look_again.load(Ordering::SeqCst));

    let reads = READS.lock().unwrap();
    HAS.store(false, Ordering::SeqCst);
    phone.writes("Cygne");
    until("the computer has read the phone", || HAS.load(Ordering::SeqCst));
    // The exchange ends once the phone, on its way to sleep, has gone to whom it had to, and before it looks whether it is done.
    let (acting, putting) = (service.act(), service.putting.lock().unwrap());
    phone.writes("Verger");
    let core = phone.core.clone();
    let asleep = thread::spawn(move || core.device_sync_sleep(LONG));
    until("it falls asleep", || service.is_asleep());
    drop(acting);
    thread::sleep(A_WHILE);
    drop(reads);
    until("the exchange is over", || service.now().turns.under_way().next().is_none());
    // Nor is what the page saves meanwhile left for later: it hears that it is hidden after the phone falls asleep.
    HAS.store(false, Ordering::SeqCst);
    let reads = READS.lock().unwrap();
    drop(putting);
    until("the computer has read it again", || HAS.load(Ordering::SeqCst));
    phone.writes("Potager");
    drop(reads);
    asleep.join().unwrap();
    assert_eq!(computer.titles(), ["Cygne", "Potager", "Verger"]);
}

#[test]
fn by_mobile_data_only_the_texts_come_and_the_images_of_the_note_that_is_open() {
    let computer = computer();
    shows(&computer, "Cygne", 2, 1);
    shows(&computer, "Hublot", 3, 0);
    let there = There::new(true, PLENTY);
    let phone = phone(&there);
    phone.joins(&computer);
    let waits = |left: u64| files(&phone).left == left && files(&phone).waits == Some(DeviceSyncFilesWait::Network);
    until("they wait for the Wi-Fi", || waits(6));
    phone.core.device_sync_fetch_files(note(&phone, "Cygne"), None).unwrap();
    until("the images of the note came", || waits(4));
    // The texts go on, both ways.
    computer.writes("Brindille");
    phone.core.device_sync_now().unwrap();
    phone.hears_of("Brindille");
    phone.writes("Verger");
    computer.hears_of("Verger");
    assert!(waits(4), "{:?}", files(&phone));
    // Back at home.
    there.costly.store(false, Ordering::SeqCst);
    phone.core.device_sync_now().unwrap();
    until("the rest came", || files(&phone).left == 0 && files(&phone).waits.is_none());

    // Away again, with a user who counts nothing.
    there.costly.store(true, Ordering::SeqCst);
    shows(&computer, "Potager", 2, 0);
    phone.core.device_sync_now().unwrap();
    phone.hears_of("Potager");
    until("they wait again", || waits(2));
    phone.core.device_sync_set_any_network(true).unwrap();
    until("they came all the same", || files(&phone).left == 0);
}

#[test]
fn a_phone_with_little_room_only_gets_what_its_user_asks_for() {
    let computer = computer();
    for (title, images, files) in [("Cygne", 2, 0), ("Hublot", 1, 1), ("Brindille", 3, 0)] {
        shows(&computer, title, images, files);
    }
    let there = There::new(false, LITTLE);
    let phone = phone(&there);
    phone.joins(&computer);
    let is_short = |left: u64| files(&phone).left == left && files(&phone).waits == Some(DeviceSyncFilesWait::Room);
    until("it says that room is short", || is_short(7));
    // The note that is open, without its other files.
    let hublot = note(&phone, "Hublot");
    phone.core.device_sync_fetch_files(hublot, None).unwrap();
    until("its image came", || is_short(6));
    thread::sleep(A_WHILE);
    let awaited = phone.core.list_awaited_files(hublot).unwrap();
    assert_eq!(awaited.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["001.txt"]);
    phone.core.device_sync_fetch_files(hublot, Some(&awaited[0].uid)).unwrap();
    until("the file that was touched came", || is_short(5));
    // The rest comes once there is room.
    there.room.store(PLENTY, Ordering::SeqCst);
    phone.core.device_sync_now().unwrap();
    until("all of them came", || files(&phone).left == 0 && files(&phone).waits.is_none());
}

#[test]
fn a_phone_remembers_by_which_networks_they_come() {
    let computer = computer();
    let (dir, there) = (Arc::new(tempfile::tempdir().unwrap()), There::new(false, PLENTY));
    let phone = phone_on(&dir, &there);
    phone.joins(&computer);
    let comes_by_any = |phone: &Computer| phone.core.inner.device_sync.later.as_ref().unwrap().comes_by_any_network();
    assert!(!files(&phone).any_network && !comes_by_any(&phone));
    let port = phone.state().direct.port;
    let said = phone.core.device_sync_set_any_network(true).unwrap();
    assert!(said.files.unwrap().any_network && comes_by_any(&phone));
    assert_eq!((said.direct.on, said.direct.port), (true, port));

    phone.quits();
    let phone = phone_on(&dir, &there);
    until("it is open again", || phone.state().direct.port.is_some());
    assert!(files(&phone).any_network && comes_by_any(&phone));
    // Linked to another computer too, until it leaves them all.
    phone.joins(&computer);
    assert!(files(&phone).any_network);
    assert!(!phone.core.device_sync_set_any_network(false).unwrap().files.unwrap().any_network && !comes_by_any(&phone));
    phone.core.device_sync_set_any_network(true).unwrap();
    assert_eq!(phone.core.device_sync_leave().unwrap().files, None);
    phone.joins(&computer);
    assert!(!files(&phone).any_network && !comes_by_any(&phone));
}
