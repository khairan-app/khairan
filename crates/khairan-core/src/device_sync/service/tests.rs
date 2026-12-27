//! Real cores, each on a data folder of its own, that exchange over this computer's own loopback.

use super::passes::Pace;
use super::turns::Rhythm;
use super::{Network, Service, Standing, Ways};
use crate::agents::fake::FakeAgent;
use crate::core::{Core, CoreOptions, DeviceKind, Ground, MemoInput};
use crate::db::Db;
use crate::db::device_sync::FORMAT_LEVEL;
use crate::db::device_sync::meeting_testing::{meeting, sentence};
use crate::device_sync::direct::{Address, AddressKind, Listener};
use crate::device_sync::identity::Identity;
use crate::device_sync::stamp::DeviceId;
use crate::events::CoreEvent;
use crate::i18n_messages::localize;
use crate::model::{
    DeviceSyncCodeState, DeviceSyncDevice, DeviceSyncDeviceState, DeviceSyncHeld, DeviceSyncPause, DeviceSyncStatus, DeviceSyncVersion,
    MemoFilter,
};
use anyhow::Result;
use rusqlite::params;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use tempfile::TempDir;

/// Longer than anything takes on a busy computer: only what is broken lasts that long.
pub(super) const LONG: Duration = Duration::from_secs(30);
/// Long enough for what should not happen to have happened.
pub(super) const A_WHILE: Duration = Duration::from_millis(400);

/// Nothing comes from the regular turn: what is told is told because something happened.
pub(super) const RHYTHM: Rhythm = Rhythm {
    startup: Duration::ZERO,
    settled: Duration::from_millis(20),
    at_most: Duration::from_millis(200),
    look: Duration::from_millis(50),
    capture: Duration::from_secs(2),
    regular: Duration::from_hours(1),
    contents: Duration::from_millis(50),
    retry: [Duration::from_millis(50); 6],
    shown: Duration::from_secs(1),
    progress: Duration::ZERO,
    out_of_reach: Duration::from_hours(1),
    goodbye: LONG,
    last_word: LONG,
    answer: LONG,
    patience: Duration::from_hours(1),
    held: Duration::from_millis(50),
    news: LONG,
    space: Pace {
        read: Duration::from_millis(50),
        look: Duration::from_millis(20),
        write: Duration::from_millis(20),
        apart: Duration::ZERO,
        relay: Duration::from_hours(1),
        check: Duration::from_hours(1),
        retry: [Duration::from_millis(50); 5],
    },
};

pub(super) const HERE: Network =
    Network { listen: Listener::start_here, addresses: || vec![Address { kind: AddressKind::Wifi, value: "127.0.0.1".into() }] };

/// Waits for `is`, which `what` says.
#[track_caller]
pub(super) fn until(what: &str, mut is: impl FnMut() -> bool) {
    let end = Instant::now() + LONG;
    while !is() {
        assert!(Instant::now() < end, "never: {what}");
        thread::sleep(Duration::from_millis(5));
    }
}

/// A computer where Khairan is open.
pub(super) struct Computer {
    pub core: Core,
    /// Where its loop runs, until it quits.
    at_work: Option<JoinHandle<()>>,
    pub dir: Arc<TempDir>,
}

impl Computer {
    pub(super) fn new() -> Computer {
        Self::with(&Arc::new(tempfile::tempdir().unwrap()), RHYTHM)
    }

    /// Khairan opened on the data folder `dir`.
    pub(super) fn with(dir: &Arc<TempDir>, rhythm: Rhythm) -> Computer {
        Self::on(dir, rhythm, HERE)
    }

    /// The one of the data folder `dir`, back with an agent: it has it before anyone reaches it.
    pub(super) fn back_with_an_agent(dir: &Arc<TempDir>) -> (Computer, FakeAgent) {
        let core = Self::core(dir, RHYTHM, HERE);
        let agent = FakeAgent::install(&core);
        (Self::at_work(core, dir), agent)
    }

    /// One where nothing is done but what is asked, and what the others come for.
    pub(super) fn still() -> Computer {
        Self::still_with(RHYTHM)
    }

    pub(super) fn still_with(rhythm: Rhythm) -> Computer {
        Self::still_on(rhythm, HERE)
    }

    pub(super) fn still_on(rhythm: Rhythm, network: Network) -> Computer {
        let dir = Arc::new(tempfile::tempdir().unwrap());
        Computer { core: Self::core(&dir, rhythm, network), at_work: None, dir }
    }

    /// The one of the data folder `dir`, back: the others find it, and it goes to nobody.
    pub(super) fn still_back(dir: &Arc<TempDir>) -> Computer {
        let computer = Computer { core: Self::core(dir, RHYTHM, HERE), at_work: None, dir: dir.clone() };
        computer.core.device_sync_set_direct(true).unwrap();
        computer
    }

    /// A phone where the app is open.
    pub(super) fn phone() -> Computer {
        Self::phone_with(RHYTHM)
    }

    pub(super) fn phone_with(rhythm: Rhythm) -> Computer {
        Self::phone_in(HERE, rhythm)
    }

    /// The same, on the network `network`.
    pub(super) fn phone_in(network: Network, rhythm: Rhythm) -> Computer {
        let phone = Self::phone_asleep(rhythm, network);
        phone.core.device_sync_wake();
        phone
    }

    /// The one of the data folder `dir`, back: the app is open again.
    pub(super) fn phone_back(dir: &Arc<TempDir>) -> Computer {
        let phone = Self::at_work(Self::core_of(dir, RHYTHM, HERE, DeviceKind::Phone, None), dir);
        phone.core.device_sync_wake();
        phone
    }

    /// One that says where it is, on the data folder `dir`.
    pub(super) fn phone_on(dir: &Arc<TempDir>, rhythm: Rhythm, ground: Ground) -> Computer {
        let phone = Self::at_work(Self::core_of(dir, rhythm, HERE, DeviceKind::Phone, Some(ground)), dir);
        phone.core.device_sync_wake();
        phone
    }

    /// One whose app has not said yet that it is there.
    pub(super) fn phone_not_awake() -> Computer {
        Self::phone_asleep(RHYTHM, HERE)
    }

    fn phone_asleep(rhythm: Rhythm, network: Network) -> Computer {
        let dir = Arc::new(tempfile::tempdir().unwrap());
        Self::at_work(Self::core_of(&dir, rhythm, network, DeviceKind::Phone, None), &dir)
    }

    fn core(dir: &Arc<TempDir>, rhythm: Rhythm, network: Network) -> Core {
        Self::core_of(dir, rhythm, network, DeviceKind::Computer, None)
    }

    pub(super) fn core_of(dir: &Arc<TempDir>, rhythm: Rhythm, network: Network, device: DeviceKind, ground: Option<Ground>) -> Core {
        let db = Db::open(&dir.path().join("khairan.db")).unwrap();
        let options = CoreOptions { device, ..CoreOptions::default() };
        let core = Core::with_sync(db, options, Service::with(dir.path().into(), rhythm, network, ground)).unwrap();
        core.inner.owns_heartbeat.store(true, Ordering::SeqCst);
        core
    }

    /// The same, on the network `network`.
    pub(super) fn on(dir: &Arc<TempDir>, rhythm: Rhythm, network: Network) -> Computer {
        Self::at_work(Self::core(dir, rhythm, network), dir)
    }

    fn at_work(core: Core, dir: &Arc<TempDir>) -> Computer {
        let inner = core.inner.clone();
        let at_work = thread::spawn(move || {
            tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
                super::spawn(inner.clone());
                inner.tasks.wait().await;
            });
        });
        Computer { core, at_work: Some(at_work), dir: dir.clone() }
    }

    /// Two computers linked by a code, in step.
    pub(super) fn linked() -> (Computer, Computer) {
        let (a, b) = (Computer::new(), Computer::new());
        b.joins(&a);
        (a, b)
    }

    /// Khairan quits, cleanly.
    pub(super) fn quits(self) -> Arc<TempDir> {
        self.dir.clone()
    }

    pub(super) fn code(&self) -> String {
        self.core.device_sync_set_direct(true).unwrap();
        self.core.device_sync_new_code(true, false).unwrap().code
    }

    pub(super) fn joins(&self, host: &Computer) {
        self.core.device_sync_join(&host.code(), None).unwrap();
        until("the two are in step", || self.is_in_step_with(host) && host.is_in_step_with(self));
    }

    pub(super) fn id(&self) -> String {
        self.core.inner.db.device_sync_state().unwrap().unwrap().device.to_string()
    }

    pub(super) fn state(&self) -> DeviceSyncStatus {
        self.core.device_sync_status().unwrap()
    }

    pub(super) fn device(&self, other: &str) -> Option<DeviceSyncDevice> {
        self.state().devices.into_iter().find(|d| d.id == other)
    }

    pub(super) fn is_in_step_with(&self, other: &Computer) -> bool {
        self.device(&other.id()).is_some_and(|d| d.state == DeviceSyncDeviceState::UpToDate)
    }

    pub(super) fn writes(&self, title: &str) -> i64 {
        self.core.create_memo(MemoInput { title: Some(title.into()), ..Default::default() }).unwrap().id
    }

    /// The titles of its notes, in order.
    pub(super) fn titles(&self) -> Vec<String> {
        let mut titles: Vec<String> = self.core.list_memos(&MemoFilter::default()).unwrap().into_iter().map(|m| m.title).collect();
        titles.sort();
        titles
    }

    #[track_caller]
    pub(super) fn hears_of(&self, title: &str) {
        until(&format!("« {title} » came"), || self.titles().iter().any(|t| t == title));
    }
}

impl Drop for Computer {
    fn drop(&mut self) {
        self.core.shutdown();
        if let Some(at_work) = self.at_work.take() {
            at_work.join().unwrap();
        }
    }
}

/// What the user reads, in French.
#[track_caller]
pub(super) fn refusal<T>(r: Result<T>) -> String {
    let said = r.err().expect("refused").to_string();
    assert_ne!(localize("en", &said), said, "not translated: {said}");
    said
}

#[test]
fn two_computers_linked_by_a_code_stay_in_step() {
    let (a, b) = (Computer::new(), Computer::new());
    a.writes("Cygne");
    b.writes("Hublot");
    // Two notes with one number, written in the same second, are taken for two copies of one.
    b.core.inner.db.with(|c| c.execute("UPDATE memos SET created_at='2026-05-04T09:12:00+02:00'", [])).unwrap();
    let off = a.state();
    assert_eq!((off.direct.on, off.devices.len(), off.paused, off.name.is_empty()), (false, 0, None, false));

    let code = a.code();
    let shown = a.state();
    assert_eq!((shown.direct.on, shown.code), (true, Some(DeviceSyncCodeState::Shown)));
    assert!(shown.direct.port.is_some() && shown.direct.addresses.len() == 1);

    let mut told = b.core.subscribe();
    let joined = b.core.device_sync_join(&code, None).unwrap();
    assert_eq!((joined.direct.on, joined.paused, joined.devices.len()), (true, None, 1));
    until("both notes are on both", || a.titles() == ["Cygne", "Hublot"] && b.titles() == a.titles());
    until("the two are in step", || a.is_in_step_with(&b) && b.is_in_step_with(&a));
    assert_eq!(a.state().code, Some(DeviceSyncCodeState::Used { device: b.id() }));
    for (one, other) in [(&a, &b), (&b, &a)] {
        let d = one.device(&other.id()).unwrap();
        assert_eq!((d.name.is_empty(), d.via.as_deref(), d.last_at.is_some(), d.error), (false, Some("wifi"), true, None));
    }
    // The interface saw the first exchange go.
    let mut seen = false;
    while let Ok(e) = told.try_recv() {
        if let CoreEvent::DeviceSync(s) = e {
            seen |= s.progress.is_some() && s.devices[0].state == DeviceSyncDeviceState::Syncing;
        }
    }
    assert!(seen);
    assert_eq!(b.state().progress, None);

    // Then by itself, both ways.
    a.writes("Brindille");
    b.hears_of("Brindille");
    let id = b.writes("Récolte");
    a.hears_of("Récolte");
    b.core.update_memo(id, MemoInput { title: Some("Récolte de mai".into()), ..Default::default() }).unwrap();
    a.hears_of("Récolte de mai");
    assert_eq!(a.titles(), b.titles());
}

#[test]
fn a_third_computer_is_known_to_all() {
    let (a, b) = Computer::linked();
    let c = Computer::new();
    c.joins(&b);
    until("the first and the last are in step", || a.is_in_step_with(&c) && c.is_in_step_with(&a));
    // Without the one between them.
    b.quits();
    c.writes("Cygne");
    a.hears_of("Cygne");
}

#[test]
fn a_device_taken_out_is_told_and_may_come_back() {
    let (a, b) = Computer::linked();
    a.writes("Cygne");
    b.hears_of("Cygne");
    let of_b = b.id();
    assert!(a.core.device_sync_remove_device(&of_b).unwrap().devices.is_empty());
    // It hears of it when it comes.
    b.core.device_sync_now().unwrap();
    until("the one taken out is paused", || b.state().paused == Some(DeviceSyncPause::Removed));
    let paused = b.state();
    assert_eq!((paused.direct.on, paused.devices.len(), b.titles()), (false, 0, vec!["Cygne".to_string()]));
    a.writes("Hublot");
    b.writes("Brindille");
    thread::sleep(A_WHILE);
    assert_eq!((a.titles(), b.titles()), (vec!["Cygne".into(), "Hublot".into()], vec!["Brindille".into(), "Cygne".into()]));

    b.joins(&a);
    assert_eq!(b.id(), of_b, "the same device");
    until("both have the three", || a.titles() == ["Brindille", "Cygne", "Hublot"] && b.titles() == a.titles());
}

#[test]
fn leaving_is_told_to_the_others() {
    let (a, b) = Computer::linked();
    b.writes("Cygne");
    let left = b.core.device_sync_leave().unwrap();
    assert_eq!((left.direct.on, left.devices.len(), left.paused), (false, 0, None));
    assert!(b.core.inner.db.device_sync_state().unwrap().is_none());
    assert!(Identity::load(b.dir.path()).unwrap().unwrap().group().is_none());
    // With what it wrote last.
    assert_eq!(a.titles(), ["Cygne"]);
    until("it is not in the list any more", || a.state().devices.is_empty());
    assert!(a.state().direct.on && b.titles() == ["Cygne"]);
}

#[test]
fn joining_another_group_leaves_the_first_one() {
    let (a, b) = Computer::linked();
    let c = Computer::new();
    c.writes("Hublot");
    a.writes("Cygne");
    b.hears_of("Cygne");
    b.joins(&c);
    assert!(a.state().devices.is_empty() && b.state().devices.len() == 1);
    until("what it had goes on", || c.titles() == ["Cygne", "Hublot"] && b.titles() == c.titles());
    c.writes("Brindille");
    b.hears_of("Brindille");
    assert_eq!(a.titles(), ["Cygne"]);
}

#[test]
fn linking_twice_changes_nothing() {
    let (a, b) = Computer::linked();
    a.writes("Cygne");
    b.hears_of("Cygne");
    let of_b = b.id();
    b.joins(&a);
    assert_eq!((b.id(), a.state().devices.len(), b.state().devices.len(), a.titles().len()), (of_b, 1, 1, 1));
    b.writes("Hublot");
    a.hears_of("Hublot");
}

#[test]
fn a_computer_says_itself_where_it_is() {
    let (a, b) = Computer::linked();
    let of_b = b.id();
    let port = b.state().direct.port;
    // Whatever another one holds of it.
    a.core.inner.db.with(|c| c.execute("UPDATE sync_devices SET port=NULL, addresses='[]' WHERE id=?1", [&of_b])).unwrap();
    let known = || a.core.inner.db.sync_devices().unwrap().into_iter().find(|d| d.id.to_string() == of_b).unwrap().port;
    assert_eq!(known(), None);
    // It hears of it the next time the two talk.
    b.writes("Hublot");
    until("it said it again", || known() == port);
    a.writes("Cygne");
    b.hears_of("Cygne");
}

#[test]
fn a_device_with_another_version_is_shown_as_such() {
    let (a, b) = Computer::linked();
    let of_b = b.id();
    let version = || a.device(&of_b).unwrap().version;
    assert_eq!((version(), b.device(&a.id()).unwrap().version), (DeviceSyncVersion::Same, DeviceSyncVersion::Same));
    let level = |d: &Computer, level: Option<i64>| {
        d.core.inner.db.with(|c| c.execute("UPDATE sync_devices SET level=?1 WHERE id=?2", params![level, of_b])).unwrap();
    };
    // As a version before this one says of itself, then one after it.
    for (says, shown) in [(FORMAT_LEVEL - 1, DeviceSyncVersion::Older), (FORMAT_LEVEL + 1, DeviceSyncVersion::Newer)] {
        level(&b, Some(says));
        b.writes("Hublot");
        until("it said its version", || version() == shown);
    }
    b.quits();
    // One from before they said it.
    level(&a, None);
    assert_eq!(version(), DeviceSyncVersion::Older);
    // One that has just been linked says it at its first exchange: nothing to update as far as is known.
    a.core.inner.db.with(|c| c.execute("DELETE FROM sync_peers", [])).unwrap();
    assert_eq!(version(), DeviceSyncVersion::Same);
}

#[test]
fn the_direct_way_turned_off_keeps_the_devices() {
    let (a, b) = Computer::linked();
    let off = a.core.device_sync_set_direct(false).unwrap();
    assert_eq!((off.direct.on, off.direct.port, off.direct.addresses.len(), off.devices.len()), (false, None, 0, 1));
    a.writes("Cygne");
    b.writes("Hublot");
    thread::sleep(A_WHILE);
    assert_eq!((a.titles(), b.titles()), (vec!["Cygne".to_string()], vec!["Hublot".to_string()]));
    assert!(a.core.device_sync_set_direct(true).unwrap().direct.port.is_some());
    until("both notes are on both", || a.titles() == ["Cygne", "Hublot"] && b.titles() == a.titles());
}

#[test]
fn the_direct_way_turned_off_alone_turns_everything_off() {
    let a = Computer::new();
    let on = a.core.device_sync_set_direct(true).unwrap().direct;
    assert!(on.on && on.port.is_some() && on.addresses.len() == 1, "{on:?}");
    assert!(!a.core.device_sync_set_direct(false).unwrap().direct.on);
    assert!(a.core.inner.db.device_sync_state().unwrap().is_none());
    assert_eq!(a.core.device_sync_set_direct(false).unwrap(), a.state());
}

#[test]
fn a_copy_of_the_data_is_paused_until_it_is_linked() {
    let (a, b) = Computer::linked();
    a.writes("Cygne");
    b.hears_of("Cygne");
    let of_b = b.id();
    // What was `b` opens on another computer.
    let copied = b.quits();
    let mut other = Identity::create_on(copied.path(), Some("another computer")).unwrap();
    other.set_group(Identity::load(a.dir.path()).unwrap().unwrap().group().cloned()).unwrap();
    let copy = Computer::with(&copied, RHYTHM);
    until("the copy is paused", || copy.state().paused == Some(DeviceSyncPause::Copied));
    copy.writes("Hublot");
    thread::sleep(A_WHILE);
    assert_eq!(a.titles(), ["Cygne"]);

    copy.joins(&a);
    assert_ne!(copy.id(), of_b, "another device");
    until("both notes are on both", || a.titles() == ["Cygne", "Hublot"] && copy.titles() == a.titles());
}

#[test]
fn many_deletions_wait_for_the_user() {
    let (a, b) = Computer::linked();
    let p = a.core.create_project("Verger").unwrap().project.id;
    a.core.create_memo_folder("Pommes", None, Some(p)).unwrap();
    for n in 0..25 {
        a.writes(&format!("Récolte {n:02}"));
    }
    // Notes, projects and folders.
    let has =
        |c: &Computer| (c.titles().len(), c.core.list_projects(true).unwrap().len(), c.core.memo_folder_tree().unwrap().folders.len());
    until("they came", || has(&b) == (25, 1, 1));
    // For good, all at once, and by another process: nothing tells it here.
    let delete_all = |a: &Computer| {
        a.core.inner.db.with(|c| c.execute_batch("DELETE FROM memos; DELETE FROM memo_folders; DELETE FROM projects")).unwrap();
    };
    let held = Some(DeviceSyncHeld { notes: 25, meetings: 0, projects: 1, folders: 1 });
    delete_all(&a);
    until("they are held", || b.state().held == held);
    assert_eq!((has(&a), has(&b)), ((0, 0, 0), (25, 1, 1)));
    assert_eq!(b.core.device_sync_answer_deletions(false).unwrap().held, None);
    until("they are back", || has(&a) == (25, 1, 1));

    delete_all(&a);
    until("they are held again", || b.state().held == held);
    assert_eq!(b.core.device_sync_answer_deletions(true).unwrap().held, None);
    assert_eq!(has(&b), (0, 0, 0));
}

#[test]
fn what_makes_no_sense_is_refused() {
    let (a, b) = (Computer::new(), Computer::new());
    let no_way = "Activez d'abord « En direct entre vos appareils », ou choisissez votre espace en ligne.";
    assert_eq!(refusal(a.core.device_sync_new_code(true, true)), no_way);
    assert_eq!(refusal(a.core.device_sync_answer_deletions(true)), "Aucune suppression n'attend votre réponse.");
    refusal(b.core.device_sync_join("khairan://link#nothing", None));
    let code = a.code();
    assert_eq!(refusal(a.core.device_sync_new_code(false, true)), "Choisissez au moins une adresse.");
    assert_eq!(refusal(a.core.device_sync_now()), "Aucun appareil relié.");
    for id in ["", "0a1b2c3d", &a.id()] {
        assert_eq!(refusal(a.core.device_sync_remove_device(id)), "Appareil introuvable.");
    }
    // Its own code: nothing changes.
    refusal(a.core.device_sync_join(&code, None));
    assert!(a.state().direct.on);

    a.core.device_sync_cancel_code();
    assert_eq!(a.state().code, None);
    refusal(b.core.device_sync_join(&code, None));
    assert!(!b.state().direct.on && b.core.inner.db.device_sync_state().unwrap().is_none());
    // Good for one device only.
    let code = a.code();
    b.core.device_sync_join(&code, None).unwrap();
    refusal(Computer::new().core.device_sync_join(&code, None));
}

#[test]
fn a_computer_is_found_again_when_khairan_opens() {
    let (a, b) = Computer::linked();
    let port = b.state().direct.port;
    b.writes("Cygne");
    let of_b = b.quits();
    assert_eq!(a.titles(), ["Cygne"], "the last thing written was told");
    a.writes("Hublot");
    thread::sleep(A_WHILE);
    let b = Computer::with(&of_b, RHYTHM);
    b.hears_of("Hublot");
    assert_eq!(b.state().direct.port, port, "where the others know it");
}

/// Whether what the others did while it was away may still be to come, for all it knows.
fn is_catching_up(c: &Computer) -> bool {
    c.core.inner.device_sync.is_catching_up()
}

#[test]
fn a_computer_that_is_back_waits_until_it_hears_from_the_others() {
    let (a, b) = Computer::linked();
    let knows_the_other = |c: &Computer| !c.core.inner.device_sync.now().peers.is_empty();
    until("both heard from the other", || [&a, &b].into_iter().all(|c| knows_the_other(c) && !is_catching_up(c)));
    let sleeps = || b.core.inner.device_sync.clocks.lock().unwrap().wall -= Duration::from_mins(20);
    sleeps();
    until("it heard from the other again", || !is_catching_up(&b));
    assert!(!is_catching_up(&a), "that one did not move");
    // The other is off when it wakes up.
    let of_a = a.quits();
    thread::sleep(A_WHILE);
    sleeps();
    thread::sleep(A_WHILE);
    assert!(is_catching_up(&b));
    let a = Computer::with(&of_a, RHYTHM);
    until("each heard from the other", || !is_catching_up(&a) && !is_catching_up(&b));

    // It was off, and the other is when it opens: it knows at any time that it is to wait.
    let (of_a, of_b) = (a.quits(), b.quits());
    let (b, start) = (Computer::with(&of_b, RHYTHM), Instant::now());
    while start.elapsed() < A_WHILE {
        assert!(is_catching_up(&b));
    }
    let a = Computer::with(&of_a, RHYTHM);
    until("each heard from the other", || !is_catching_up(&a) && !is_catching_up(&b));
}

/// Were it to know nobody for a moment, it would have heard from everyone.
#[test]
fn a_computer_knows_whom_to_wait_for_as_soon_as_it_opens() {
    let (a, b) = Computer::linked();
    let (_, dir) = (a.quits(), b.quits());
    let b = Computer { core: Computer::core(&dir, RHYTHM, HERE), at_work: None, dir };
    let inner = &b.core.inner;
    let Standing::On(identity) = inner.device_sync.standing(&inner.db).unwrap() else { panic!("its sync is on") };
    assert!(is_catching_up(&b));
    inner.device_sync.open(inner, identity, Ways::load(&inner.db).unwrap()).unwrap();
    assert!(is_catching_up(&b));
}

/// What it writes last in the folders goes by that.
#[test]
fn a_computer_that_quits_knows_still_whether_it_was_waiting() {
    let (a, b) = Computer::linked();
    until("it heard from the other", || !b.core.inner.device_sync.now().peers.is_empty() && !is_catching_up(&b));
    b.core.inner.device_sync.stop(&b.core.inner);
    assert!(!is_catching_up(&b));
    let (_, of_b) = (a.quits(), b.quits());
    let b = Computer::with(&of_b, RHYTHM);
    until("it is open", || b.state().direct.port.is_some());
    b.core.inner.device_sync.stop(&b.core.inner);
    assert!(is_catching_up(&b));
}

/// Another process was the one that syncs until then.
#[test]
fn a_process_that_takes_over_waits_as_one_that_opens() {
    let (a, b) = Computer::linked();
    a.quits();
    let service = &b.core.inner.device_sync;
    b.core.inner.set_heartbeat_owner(false);
    service.group_changed();
    until("it leaves that to the other process", || !service.is_open());
    // It had heard from the other when it was the one.
    service.now().back = None;
    b.core.inner.set_heartbeat_owner(true);
    assert!(is_catching_up(&b));
    // It says every few seconds that it is still the one.
    until("it syncs", || service.is_open());
    service.now().back = None;
    b.core.inner.set_heartbeat_owner(true);
    assert!(!is_catching_up(&b));
}

#[test]
fn a_computer_that_is_back_does_not_wait_for_long_nor_for_nobody() {
    let alone = Computer::new();
    until("it knows that it is alone", || !is_catching_up(&alone));
    alone.core.device_sync_set_direct(true).unwrap();
    until("so does it once the sync is on", || !is_catching_up(&alone));

    let (a, b) = Computer::linked();
    a.quits();
    let b = Computer::with(&b.quits(), Rhythm { patience: A_WHILE, ..RHYTHM });
    let start = Instant::now();
    until("it goes on without the other", || !is_catching_up(&b));
    assert!(start.elapsed() < LONG / 2);
}

#[test]
fn a_device_that_does_not_answer_is_shown_out_of_reach() {
    let often = Rhythm { regular: Duration::from_millis(100), ..RHYTHM };
    let (a, b) = (Computer::with(&Arc::new(tempfile::tempdir().unwrap()), often), Computer::new());
    b.joins(&a);
    let of_b = b.id();
    let long_ago = || {
        let sql = "UPDATE sync_peers SET last_at='2026-05-04T09:12:00+02:00' WHERE device=?1";
        a.core.inner.db.with(|c| c.execute(sql, [&of_b])).unwrap();
    };
    let state = || a.device(&of_b).unwrap().state;
    long_ago();
    until("it answers", || state() == DeviceSyncDeviceState::UpToDate);
    b.quits();
    until("it is out of reach", || {
        long_ago();
        state() == DeviceSyncDeviceState::Unreachable
    });
    let d = a.device(&of_b).unwrap();
    assert!(d.last_at.is_some() && d.error.is_none());
}

#[test]
fn a_device_that_gives_no_answer_is_silent_until_it_does() {
    let often = Rhythm { regular: Duration::from_millis(100), ..RHYTHM };
    let (a, b) = (Computer::with(&Arc::new(tempfile::tempdir().unwrap()), often), Computer::new());
    b.joins(&a);
    let of_b = b.id();
    let is = || a.device(&of_b).map(|d| (d.state, d.silent)).unwrap();
    until("it answers", || is() == (DeviceSyncDeviceState::UpToDate, false));
    let dir = b.quits();
    until("it gives no answer", || is() == (DeviceSyncDeviceState::UpToDate, true));
    let _b = Computer::still_back(&dir);
    until("it answers again", || is() == (DeviceSyncDeviceState::UpToDate, false));
}

/// Its last words are over, and its connections still open for a moment.
#[test]
fn a_device_that_closes_is_not_shown_as_one_that_failed() {
    let (a, b) = Computer::linked();
    let of_b = b.id();
    let failures = || a.core.inner.device_sync.now().turns.failures(DeviceId::parse(&of_b).unwrap());
    b.core.inner.device_sync.now().open.as_ref().unwrap().engine.shut();
    a.writes("Cygne");
    until("it goes there in vain", || failures() > 1);
    assert_eq!(a.device(&of_b).map(|d| (d.state, d.error)), Some((DeviceSyncDeviceState::UpToDate, None)));
}

#[test]
fn one_process_syncs_at_a_time() {
    let (a, b) = Computer::linked();
    a.core.inner.set_heartbeat_owner(false);
    a.core.inner.device_sync.group_changed();
    until("it does not listen any more", || a.state().direct.port.is_none());
    let s = a.state();
    assert_eq!((s.direct.on, s.devices.len(), s.paused), (true, 1, None), "what is stored is shown");
    b.writes("Cygne");
    thread::sleep(A_WHILE);
    assert!(a.titles().is_empty());
    a.core.inner.set_heartbeat_owner(true);
    a.hears_of("Cygne");
    // Another process has the heartbeat: it is the one to ask.
    a.core.inner.db.set_runtime("app_heartbeat", "1").unwrap();
    assert!(refusal(a.core.device_sync_set_direct(false)).starts_with("Khairan est ouvert deux fois"));
}

#[test]
fn everything_deleted_here_stays_on_the_others() {
    let (a, b) = Computer::linked();
    a.writes("Cygne");
    b.hears_of("Cygne");
    b.core.delete_all_data().unwrap();
    until("it left", || a.state().devices.is_empty());
    assert!(b.titles().is_empty() && !b.state().direct.on && Identity::load(b.dir.path()).unwrap().is_none());
    thread::sleep(A_WHILE);
    assert_eq!(a.titles(), ["Cygne"]);
}

/// The transcript on screen is told when one of its sentences was corrected on the other computer.
#[test]
fn a_sentence_corrected_elsewhere_is_told_to_the_transcript_on_screen() {
    let (a, b) = Computer::linked();
    let id = meeting(&a.core.inner.db, "Hublot", &["Bonjour Camille.", "Hublot est pret."]);
    // Its id there is made of the time it was on that computer.
    let there = || b.core.inner.db.with(|c| c.query_row("SELECT max(id) FROM meetings", [], |r| r.get::<_, Option<String>>(0))).unwrap();
    until("the meeting came", || there().is_some());
    let there = there().unwrap();
    let sentences = || -> Vec<String> { b.core.inner.db.segments(&there, false, false).unwrap().into_iter().map(|s| s.text).collect() };
    // It may have gone before what was said in it was written.
    until("its sentences came", || sentences().len() == 2);
    assert_eq!(sentences(), ["Bonjour Camille.", "Hublot est pret."]);
    until("the two are in step", || a.is_in_step_with(&b) && b.is_in_step_with(&a));

    let mut events = b.core.subscribe();
    a.core.edit_segment(sentence(&a.core.inner.db, &id, 2), Some("Hublot est prêt.")).unwrap();
    until("the correction came", || sentences()[1] == "Hublot est prêt.");
    let mut told = Vec::new();
    until("it is told", || {
        while let Ok(e) = events.try_recv() {
            told.extend(e.to_wire().filter(|(name, _)| *name == "steno://transcript").map(|(_, payload)| payload));
        }
        !told.is_empty()
    });
    assert_eq!(told, [serde_json::json!({ "meeting_id": there })]);
}
