//! Real cores that share a folder, as an online drive would keep it on each computer.

use super::passes::{Pace, Pass, Passes, Went};
use super::tests::{A_WHILE, Computer, HERE, LONG, RHYTHM, refusal, until};
use super::turns::Rhythm;
use super::{Network, SpaceOfOthers};
use crate::db::device_sync::testing::ignore;
use crate::device_sync::direct::{Address, AddressKind};
use crate::device_sync::identity::Identity;
use crate::device_sync::space::SpaceError;
use crate::device_sync::stamp::DeviceId;
use crate::device_sync::wire::epoch_in_names;
use crate::events::CoreEvent;
use crate::model::{
    DeviceSyncCodeState, DeviceSyncDeviceState, DeviceSyncHeld, DeviceSyncPause, DeviceSyncService, DeviceSyncSpace, DeviceSyncSpaceState,
};
use anyhow::bail;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::Duration;
use tempfile::TempDir;
use tokio::time::Instant;

/// A folder an online drive keeps.
pub(super) struct Drive(TempDir);

impl Drive {
    pub(super) fn new() -> Drive {
        Drive(tempfile::tempdir().unwrap())
    }

    pub(super) fn path(&self) -> &Path {
        self.0.path()
    }

    fn dir(&self) -> &str {
        self.path().to_str().unwrap()
    }

    pub(super) fn root(&self) -> PathBuf {
        self.path().join("Khairan")
    }

    /// The files of `c`, by their names.
    pub(super) fn files_of(&self, c: &Computer) -> Vec<String> {
        names(&self.root().join("devices").join(c.id()))
    }
}

pub(super) fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> =
        std::fs::read_dir(dir).into_iter().flatten().map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    names
}

/// Moves a folder that computers use: Windows refuses to while one of them has a file of it open.
fn moves(from: &Path, to: &Path) {
    until("nobody has a file of it open", || std::fs::rename(from, to).is_ok());
}

impl Computer {
    pub(super) fn shares(&self, drive: &Drive) {
        let space = self.core.device_sync_set_space(Some(drive.dir())).unwrap().space.unwrap();
        assert_eq!((space.service, space.dir.as_str()), (DeviceSyncService::Folder, drive.dir()));
    }

    pub(super) fn space(&self) -> DeviceSyncSpace {
        self.state().space.unwrap()
    }

    /// A code that only leads to the space.
    pub(super) fn code_of_the_space(&self) -> String {
        self.core.device_sync_new_code(false, false).unwrap().code
    }

    pub(super) fn joins_by(&self, drive: &Drive, host: &Computer) {
        self.core.device_sync_join(&host.code_of_the_space(), Some(drive.dir())).unwrap();
        until("the two are in step", || self.is_in_step_with(host) && host.is_in_step_with(self));
    }

    fn via(&self, other: &Computer) -> Option<String> {
        self.device(&other.id()).and_then(|d| d.via)
    }

    /// Whether it has nothing to say in the space, and is not at it.
    pub(super) fn rests(&self) -> bool {
        self.core
            .inner
            .device_sync
            .now()
            .online
            .as_ref()
            .is_some_and(|online| online.passes.under_way().is_none() && !online.passes.has_news())
    }

    /// The name of its numbering: another one once it says all it has again.
    fn epoch(&self) -> String {
        self.core.inner.db.sync_place().unwrap().epoch
    }
}

/// Two computers that only meet in the space.
fn linked() -> (Drive, Computer, Computer) {
    let (drive, a, b) = (Drive::new(), Computer::new(), Computer::new());
    a.shares(&drive);
    b.joins_by(&drive, &a);
    (drive, a, b)
}

/// Two computers that also talk directly.
fn linked_both_ways() -> (Drive, Computer, Computer) {
    let (drive, a, b) = (Drive::new(), Computer::new(), Computer::new());
    a.shares(&drive);
    b.core.device_sync_join(&a.code(), Some(drive.dir())).unwrap();
    until("the two are in step", || a.is_in_step_with(&b) && b.is_in_step_with(&a));
    (drive, a, b)
}

#[test]
fn two_computers_linked_by_the_space_alone_stay_in_step() {
    let (drive, a, b) = (Drive::new(), Computer::new(), Computer::new());
    a.writes("Cygne");
    b.writes("Hublot");
    // Two notes with one number, written in the same second, are taken for two copies of one.
    b.core.inner.db.with(|c| c.execute("UPDATE memos SET created_at='2026-05-04T09:12:00+02:00'", [])).unwrap();
    a.shares(&drive);
    until("it was used", || a.space().last_at.is_some());
    assert_eq!((a.space().state, a.space().error, a.state().direct.on), (DeviceSyncSpaceState::Active, None, false));

    let code = a.code_of_the_space();
    assert_eq!(a.state().code, Some(DeviceSyncCodeState::Shown));
    let mut told = b.core.subscribe();
    let joined = b.core.device_sync_join(&code, Some(drive.dir())).unwrap();
    assert_eq!((joined.direct.on, joined.paused, joined.devices.len()), (false, None, 1));
    assert!(!joined.devices[0].name.is_empty());
    until("both notes are on both", || a.titles() == ["Cygne", "Hublot"] && b.titles() == a.titles());
    until("the two are in step", || a.is_in_step_with(&b) && b.is_in_step_with(&a));
    assert_eq!(a.state().code, Some(DeviceSyncCodeState::Used { device: b.id() }));
    for (one, other) in [(&a, &b), (&b, &a)] {
        let d = one.device(&other.id()).unwrap();
        assert_eq!((d.name.is_empty(), d.via.as_deref(), d.last_at.is_some(), d.error), (false, Some("space"), true, None));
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
    until("nothing is left of the code", || names(&drive.root().join("join")).is_empty());

    // Then by itself, both ways, and in the files nobody else reads.
    a.writes("Brindille");
    b.hears_of("Brindille");
    let id = b.writes("Récolte");
    a.hears_of("Récolte");
    b.core.delete_memo(id).unwrap();
    until("it went", || !a.titles().contains(&"Récolte".to_string()));
    assert_eq!(a.titles(), b.titles());
    for name in drive.files_of(&a) {
        let bytes = std::fs::read(drive.root().join("devices").join(a.id()).join(name)).unwrap();
        assert!(!String::from_utf8_lossy(&bytes).contains("Cygne"));
    }
}

/// The computers need not be on at the same time.
#[test]
fn what_was_written_is_there_for_a_computer_turned_on_later() {
    let (_drive, a, b) = linked();
    let of_b = b.quits();
    a.writes("Cygne");
    // Said at once when Khairan quits.
    let of_a = a.quits();
    let b = Computer::with(&of_b, RHYTHM);
    b.hears_of("Cygne");
    b.writes("Hublot");
    b.quits();
    Computer::with(&of_a, RHYTHM).hears_of("Hublot");
}

/// What a computer that is off wrote last is in the space.
#[test]
fn a_computer_that_is_back_hears_from_the_others_by_the_space() {
    let (drive, a, b) = linked_both_ways();
    until("each heard from the other", || [&a, &b].iter().all(|c| !c.core.inner.device_sync.is_catching_up()));
    a.quits();
    let b = Computer::with(&b.quits(), RHYTHM);
    until("it read what the other left there", || !b.core.inner.device_sync.is_catching_up());
    assert!(b.device(&b.id()).is_none());

    // The drive is not there: nobody said anything.
    let (of_b, away) = (b.quits(), drive.path().with_extension("away"));
    moves(drive.path(), &away);
    let b = Computer::with(&of_b, RHYTHM);
    until("it looked for it", || b.space().error.is_some());
    thread::sleep(A_WHILE);
    assert!(b.core.inner.device_sync.is_catching_up());
    moves(&away, drive.path());
    until("it is back", || !b.core.inner.device_sync.is_catching_up());

    // Nor is it when the computer wakes up: who writes there says nothing of what they wrote since.
    moves(drive.path(), &away);
    b.core.inner.device_sync.clocks.lock().unwrap().wall -= Duration::from_mins(20);
    until("it looked for it again", || b.space().error.is_some());
    thread::sleep(A_WHILE);
    assert!(b.core.inner.device_sync.is_catching_up());
    moves(&away, drive.path());
    until("it read it again", || !b.core.inner.device_sync.is_catching_up());
}

#[test]
fn what_was_written_last_is_said_when_khairan_quits_and_nothing_else() {
    // Nothing is written before it quits.
    let slow = Rhythm { space: Pace { write: Duration::from_hours(1), ..RHYTHM.space }, ..RHYTHM };
    let (drive, dir) = (Drive::new(), Arc::new(tempfile::tempdir().unwrap()));
    let a = Computer::with(&dir, slow);
    a.shares(&drive);
    until("it was used", || a.space().last_at.is_some());
    let before = drive.files_of(&a);
    a.writes("Cygne");
    until("the change was noticed", || a.core.inner.db.sync_place().unwrap().next > 1);
    thread::sleep(A_WHILE);
    assert_eq!(drive.files_of(&a), before);
    let id = a.id();
    a.quits();
    let after = names(&drive.root().join("devices").join(&id));
    assert_ne!(after, before);
    // Opened and closed again, it has nothing to say.
    Computer::with(&dir, slow).quits();
    assert_eq!(names(&drive.root().join("devices").join(&id)), after);
}

/// On the network, but where its address says it is nobody answers.
fn elsewhere() -> Computer {
    let nowhere = Network { addresses: || vec![Address { kind: AddressKind::Wifi, value: "::1".into() }], ..HERE };
    Computer::on(&Arc::new(tempfile::tempdir().unwrap()), RHYTHM, nowhere)
}

#[test]
fn a_code_whose_addresses_do_not_answer_is_used_in_the_space() {
    let (drive, a, b) = (Drive::new(), elsewhere(), Computer::new());
    a.core.device_sync_set_direct(true).unwrap();
    let unreachable = refusal(b.core.device_sync_join(&a.core.device_sync_new_code(true, false).unwrap().code, None));
    assert!(unreachable.starts_with("L'autre appareil ne répond pas."), "why, and nothing of how: {unreachable}");
    assert!(b.core.inner.db.device_sync_state().unwrap().is_none());

    a.shares(&drive);
    let code = a.core.device_sync_new_code(true, false).unwrap().code;
    let joined = b.core.device_sync_join(&code, Some(drive.dir())).unwrap();
    assert_eq!((joined.direct.on, joined.space.is_some()), (false, true));
    until("the two are in step", || a.is_in_step_with(&b) && b.is_in_step_with(&a));
    assert_eq!(a.via(&b).as_deref(), Some("space"));
}

#[test]
fn a_computer_that_can_open_no_port_says_why_and_does_with_the_space() {
    let why = "aucun port n'a pu être ouvert pour les autres appareils";
    let deaf = Network { listen: |_, _, _, _, _, _| bail!("aucun port n'a pu être ouvert pour les autres appareils"), ..HERE };
    let (drive, a, b) = (Drive::new(), Computer::on(&Arc::new(tempfile::tempdir().unwrap()), RHYTHM, deaf), Computer::new());
    let on = a.core.device_sync_set_direct(true).unwrap().direct;
    assert_eq!((on.on, on.port, on.addresses.len(), on.error.as_deref()), (true, None, 0, Some(why)));
    assert_eq!(refusal(a.core.device_sync_new_code(true, true)), why);
    a.shares(&drive);
    b.joins_by(&drive, &a);
}

#[test]
fn a_code_of_the_space_needs_its_folder() {
    let (drive, a, b) = (Drive::new(), Computer::new(), Computer::new());
    a.shares(&drive);
    let code = a.code_of_the_space();
    let said = "Ce code passe par l'espace en ligne de l'autre ordinateur. Choisissez d'abord le même dossier ici.";
    assert_eq!(refusal(b.core.device_sync_join(&code, None)), said);
    // The space of this computer alone is not where the other one is.
    let own = Drive::new();
    b.shares(&own);
    assert_eq!(refusal(b.core.device_sync_join(&code, None)), said);
    let nowhere = drive.path().join("nowhere");
    assert_eq!(refusal(b.core.device_sync_join(&code, nowhere.to_str())), SpaceError::Missing.to_string());
    assert!(b.state().devices.is_empty());
}

#[test]
fn nobody_answers_a_code_that_is_not_on_show_any_more() {
    let brief = Rhythm { answer: Duration::from_millis(300), ..RHYTHM };
    let (drive, a) = (Drive::new(), Computer::new());
    let b = Computer::with(&Arc::new(tempfile::tempdir().unwrap()), brief);
    a.shares(&drive);
    let code = a.code_of_the_space();
    a.core.device_sync_cancel_code();
    assert_eq!(a.state().code, None);
    assert_eq!(refusal(b.core.device_sync_join(&code, Some(drive.dir()))), SpaceError::NoAnswer.to_string());
    assert!(b.core.inner.db.device_sync_state().unwrap().is_none(), "nothing changed");
    // It took back what it had asked.
    assert!(names(&drive.root().join("join")).is_empty());
}

#[test]
fn a_code_lets_one_computer_in_whichever_way_it_comes_by() {
    let (drive, a, b, d) = (Drive::new(), Computer::new(), Computer::new(), Computer::new());
    // Nobody answers this one.
    let brief = Rhythm { answer: Duration::from_millis(300), ..RHYTHM };
    let c = Computer::with(&Arc::new(tempfile::tempdir().unwrap()), brief);
    a.shares(&drive);
    // Used by a connection, it is not any more in the space.
    let code = a.code();
    b.core.device_sync_join(&code, None).unwrap();
    until("it was used", || a.state().code == Some(DeviceSyncCodeState::Used { device: b.id() }));
    assert!(!a.core.inner.device_sync.now().online.as_ref().unwrap().has_a_code(), "nobody is waited for there");
    // Without an address.
    refusal(c.core.device_sync_join(&code, Some(drive.dir())));
    assert!(c.core.inner.db.device_sync_state().unwrap().is_none());

    // Used in the space, it is not any more by a connection.
    let code = a.code();
    let of_the_space = {
        use crate::device_sync::direct::Code;
        let code = Code::parse(&code).unwrap();
        Code::new(0, &[], &Identity::load(a.dir.path()).unwrap().unwrap().public_key(), *code.secret()).to_string()
    };
    d.core.device_sync_join(&of_the_space, Some(drive.dir())).unwrap();
    until("it was used", || a.state().code == Some(DeviceSyncCodeState::Used { device: d.id() }));
    for dir in [None, Some(drive.dir())] {
        let said = "Ce code n'est plus valable. Faites-en un nouveau sur l'autre ordinateur.";
        assert_eq!(refusal(c.core.device_sync_join(&code, dir)), said, "it is not asked again there");
    }
    assert_eq!(a.state().devices.len(), 2);
}

#[test]
fn two_computers_linked_directly_use_the_folder_given_with_the_code() {
    let (drive, a, b) = linked_both_ways();
    // One of them may have read the space before it noted the end of their first exchange.
    until("they talk directly", || [a.via(&b), b.via(&a)].iter().all(|via| via.as_deref() == Some("wifi")));
    until("both use it", || !drive.files_of(&b).is_empty() && b.space().last_at.is_some());
    // Without the direct way, the two go on.
    a.core.device_sync_set_direct(false).unwrap();
    b.core.device_sync_set_direct(false).unwrap();
    a.writes("Cygne");
    b.hears_of("Cygne");
    b.writes("Hublot");
    a.hears_of("Hublot");
    assert!(a.is_in_step_with(&b));
}

#[test]
fn computers_linked_by_the_space_find_each_other_on_the_network() {
    let (_drive, a, b) = linked();
    for c in [&a, &b] {
        assert!(c.core.device_sync_set_direct(true).unwrap().direct.port.is_some());
    }
    // Each says in the space where it is reached.
    until("they talk directly", || [a.via(&b), b.via(&a)].iter().all(|via| via.as_deref() == Some("wifi")));
    a.writes("Cygne");
    b.hears_of("Cygne");
}

#[test]
fn a_third_computer_is_known_to_all_by_the_space() {
    let (drive, a, b) = linked();
    let c = Computer::new();
    c.writes("Cygne");
    c.joins_by(&drive, &b);
    until("the first and the last are in step", || a.is_in_step_with(&c) && c.is_in_step_with(&a));
    a.hears_of("Cygne");
    b.quits();
    a.writes("Hublot");
    c.hears_of("Hublot");
}

#[test]
fn leaving_is_told_by_the_space_and_the_last_one_leaves_nothing() {
    let (drive, a, b) = linked();
    b.writes("Cygne");
    let start = Instant::now();
    let left = b.core.device_sync_leave().unwrap();
    assert!(start.elapsed() < LONG / 2, "as soon as it is said");
    assert_eq!((left.space, left.devices.len()), (None, 0));
    // With what it wrote last.
    a.hears_of("Cygne");
    until("it is not in the list any more", || a.state().devices.is_empty());
    assert!(!drive.files_of(&a).is_empty());
    a.core.device_sync_leave().unwrap();
    assert!(names(drive.0.path()).is_empty(), "{:?}", names(drive.0.path()));
    assert_eq!((a.titles(), b.titles()), (vec!["Cygne".to_string()], vec!["Cygne".to_string()]));
}

#[test]
fn a_device_taken_out_is_told_by_the_space_and_may_come_back() {
    let (drive, a, b) = linked();
    let of_b = b.id();
    assert!(a.core.device_sync_remove_device(&of_b).unwrap().devices.is_empty());
    until("the one taken out is paused", || b.state().paused == Some(DeviceSyncPause::Removed));
    assert_eq!(b.state().space, None);
    a.writes("Cygne");
    b.writes("Hublot");
    thread::sleep(A_WHILE);
    assert_eq!((a.titles(), b.titles()), (vec!["Cygne".to_string()], vec!["Hublot".to_string()]));

    // The folder is the one it had.
    b.core.device_sync_join(&a.code_of_the_space(), None).unwrap();
    until("both have the two", || a.titles() == ["Cygne", "Hublot"] && b.titles() == a.titles());
    assert_eq!((b.id(), b.space().dir), (of_b, drive.dir().to_string()));
}

#[test]
fn a_computer_linked_to_others_keeps_its_folder_when_it_is_theirs() {
    let (own, drive, a, b) = (Drive::new(), Drive::new(), Computer::new(), Computer::new());
    b.shares(&own);
    until("it wrote there", || !own.files_of(&b).is_empty());
    b.joins(&a);
    assert_eq!(b.state().space, None, "the one of a group it left");
    assert!(names(own.0.path()).is_empty());

    a.shares(&drive);
    b.shares(&drive);
    a.core.device_sync_remove_device(&b.id()).unwrap();
    until("it heard of it", || b.state().paused.is_some());
    b.joins(&a);
    assert_eq!(b.space().dir, drive.dir());
}

/// The other computer started anew, and its folder with it; or one that this one never met did.
#[test]
fn the_folder_of_this_computer_may_be_where_others_wait_for_it() {
    let (drive, a, b) = linked();
    let mut of_b = b.quits();
    a.core.device_sync_leave().unwrap();
    for other in [a, Computer::new()] {
        std::fs::remove_dir_all(drive.root()).unwrap();
        other.shares(&drive);
        let b = Computer::with(&of_b, RHYTHM);
        until("it is said", || b.space().error == Some(SpaceError::OtherGroup.to_string()));
        b.core.device_sync_join(&other.code_of_the_space(), None).unwrap();
        until("the two are in step", || other.is_in_step_with(&b) && b.is_in_step_with(&other));
        of_b = b.quits();
        other.core.device_sync_leave().unwrap();
    }
}

#[test]
fn a_folder_is_left_as_it_was_when_the_sync_cannot_start() {
    let (drive, a) = (Drive::new(), Computer::new());
    let refuse = "CREATE TRIGGER refused BEFORE INSERT ON sync_state BEGIN SELECT RAISE(ABORT, 'refused'); END";
    a.core.inner.db.with(|c| c.execute_batch(refuse)).unwrap();
    assert!(a.core.device_sync_set_space(Some(drive.dir())).is_err());
    assert_eq!(a.state().space, None);
    assert!(names(drive.0.path()).is_empty(), "{:?}", names(&drive.root()));
}

#[test]
fn a_folder_that_cannot_be_the_space_is_refused_and_nothing_changes() {
    let (drive, a, b) = (Drive::new(), Computer::new(), Computer::new());
    let of = |c: &Computer, dir: &Path| refusal(c.core.device_sync_set_space(dir.to_str()));
    a.shares(&drive);
    // Another group's.
    let refused = b.core.device_sync_set_space(Some(drive.dir())).unwrap_err();
    assert!(SpaceOfOthers::find(&refused));
    assert_eq!(refused.to_string(), SpaceError::OtherGroup.to_string());
    let gone = drive.0.path().join("gone");
    assert_eq!(of(&b, &gone), SpaceError::Missing.to_string());
    assert_eq!(of(&b, Path::new("here")), "le chemin du dossier doit être absolu");
    // Khairan's own data, inside and around.
    let own = "Le dossier de données de Khairan ne peut pas servir d'espace en ligne.";
    std::fs::create_dir(b.dir.path().join("Khairan")).unwrap();
    assert_eq!(of(&b, b.dir.path()), own);
    assert_eq!(of(&b, &b.dir.path().join("Khairan")), own);
    assert!(b.core.inner.db.device_sync_state().unwrap().is_none());
    assert_eq!(b.state().space, None);
    assert!(names(&b.dir.path().join("Khairan")).is_empty());
}

#[test]
fn the_space_and_the_folders_of_notes_are_kept_apart() {
    let (drive, notes, a) = (Drive::new(), tempfile::tempdir().unwrap(), Computer::new());
    let p = a.core.create_project("Verger").unwrap().project.id;
    let linked = notes.path().join("Verger");
    std::fs::create_dir(&linked).unwrap();
    a.core.link_memo_folder(linked.to_str().unwrap(), Some(p), None).unwrap();
    let said = "Ce dossier est dans un dossier synchronisé avec vos notes, ou en contient un. Choisissez-en un autre.";
    assert_eq!(refusal(a.core.device_sync_set_space(linked.to_str())), said);
    assert!(a.core.inner.db.device_sync_state().unwrap().is_none());
    // Next to it, in the same drive.
    a.core.device_sync_set_space(notes.path().to_str()).unwrap();
    a.shares(&drive);
    until("it wrote there", || !drive.files_of(&a).is_empty());

    let q = a.core.create_project("Potager").unwrap().project.id;
    let link = |dir: &Path| a.core.link_memo_folder(dir.to_str().unwrap(), Some(q), None);
    let said = "ce dossier contient les fichiers chiffrés de votre espace en ligne, ou en fait partie";
    for dir in [drive.0.path(), &drive.root(), &drive.root().join("devices")] {
        assert_eq!(refusal(link(dir)), said);
    }
    let beside = drive.0.path().join("Potager");
    std::fs::create_dir(&beside).unwrap();
    link(&beside).unwrap();
}

#[test]
fn a_space_nobody_else_uses_turned_off_turns_everything_off() {
    let (drive, a) = (Drive::new(), Computer::new());
    a.shares(&drive);
    until("it was used", || !drive.files_of(&a).is_empty());
    let there = names(&drive.root());
    assert_eq!(a.core.device_sync_set_space(None).unwrap().space, None);
    assert!(a.core.inner.db.device_sync_state().unwrap().is_none());
    assert_eq!(names(&drive.root()), there, "what is there stays");
    assert_eq!(a.core.device_sync_set_space(None).unwrap(), a.state());
}

#[test]
fn each_way_is_turned_off_without_the_other() {
    let (drive, a) = (Drive::new(), Computer::new());
    a.core.device_sync_set_direct(true).unwrap();
    a.shares(&drive);
    let group = || a.core.inner.db.device_sync_state().unwrap().map(|s| s.group);
    let before = group();
    let off = a.core.device_sync_set_direct(false).unwrap();
    assert_eq!((off.direct.on, off.space.is_some()), (false, true));
    a.core.device_sync_set_direct(true).unwrap();
    let off = a.core.device_sync_set_space(None).unwrap();
    assert_eq!((off.direct.on, off.space), (true, None));
    a.shares(&drive);
    assert!(before.is_some() && group() == before);
}

#[test]
fn the_space_turned_off_keeps_the_devices() {
    let (drive, a, b) = linked();
    let off = a.core.device_sync_set_space(None).unwrap();
    assert_eq!((off.space, off.devices.len(), off.devices[0].state), (None, 1, DeviceSyncDeviceState::Unreachable));
    a.writes("Cygne");
    b.writes("Hublot");
    thread::sleep(A_WHILE);
    assert_eq!((a.titles(), b.titles()), (vec!["Cygne".to_string()], vec!["Hublot".to_string()]));
    a.shares(&drive);
    until("both notes are on both", || a.titles() == ["Cygne", "Hublot"] && b.titles() == a.titles());
}

#[test]
fn the_space_moved_to_another_folder_goes_on_from_there() {
    let (drive, a, b) = linked();
    a.writes("Cygne");
    b.hears_of("Cygne");
    let (other, epochs) = (Drive::new(), (a.epoch(), b.epoch()));
    a.shares(&other);
    b.shares(&other);
    until("each wrote all it has there", || !other.files_of(&a).is_empty() && !other.files_of(&b).is_empty());
    a.writes("Hublot");
    b.hears_of("Hublot");
    // Then back.
    a.shares(&drive);
    b.shares(&drive);
    b.writes("Brindille");
    a.hears_of("Brindille");
    assert_eq!((a.epoch(), b.epoch()), epochs, "nothing is told again under another numbering");
    assert_eq!((a.state().devices.len(), b.titles()), (1, a.titles()));
}

#[test]
fn a_folder_that_went_is_said_missing_and_used_again_once_back() {
    let (drive, a, b) = linked();
    let (root, aside) = (drive.0.path().to_path_buf(), drive.0.path().with_extension("aside"));
    moves(&root, &aside);
    until("it is missing", || [&a, &b].iter().all(|c| c.space().state == DeviceSyncSpaceState::Missing));
    assert_eq!(a.space().error, Some(SpaceError::Missing.to_string()));
    assert_eq!(a.device(&b.id()).unwrap().state, DeviceSyncDeviceState::Unreachable);
    // Nobody could come by there.
    assert_eq!(refusal(a.core.device_sync_new_code(true, true)), SpaceError::Missing.to_string());
    a.writes("Cygne");
    moves(&aside, &root);
    until("it is back", || [&a, &b].iter().all(|c| c.space().state == DeviceSyncSpaceState::Active));
    assert_eq!(a.space().error, None);
    b.hears_of("Cygne");
}

#[test]
fn a_computer_whose_folder_went_leaves_as_any_other_one() {
    let (drive, a, b) = linked_both_ways();
    let aside = drive.path().with_extension("aside");
    moves(drive.path(), &aside);
    until("it is missing", || b.space().state == DeviceSyncSpaceState::Missing);
    b.core.device_sync_leave().unwrap();
    until("it is not in the list any more", || a.state().devices.is_empty());
    assert!(Identity::load(b.dir.path()).unwrap().is_some(), "its key is its own");
    std::fs::remove_dir_all(&aside).unwrap();
}

/// The user deleted the folder.
#[test]
fn a_space_that_was_deleted_is_not_made_again_to_be_left() {
    let slow = Pace { read: LONG * 100, ..RHYTHM.space };
    let (drive, a) = (Drive::new(), Computer::new());
    let b = Computer::with(&Arc::new(tempfile::tempdir().unwrap()), Rhythm { space: slow, ..RHYTHM });
    a.shares(&drive);
    b.joins_by(&drive, &a);
    a.quits();
    // Else it may notice by itself, and is then asked to make it again.
    until("it has nothing to do", || b.rests());
    std::fs::remove_dir_all(drive.root()).unwrap();
    b.core.device_sync_now().unwrap();
    until("it is missing", || b.space().state == DeviceSyncSpaceState::Missing);
    b.core.device_sync_leave().unwrap();
    assert!(names(drive.0.path()).is_empty(), "{:?}", names(&drive.root()));
}

/// What cannot be saved is no reason to call the others out of reach: the rest was read.
#[test]
fn what_could_not_be_saved_is_said_of_the_space_and_not_of_the_devices() {
    let (_drive, a, b) = linked();
    b.core
        .inner
        .db
        .with(|c| {
            c.execute_batch(
                "CREATE TRIGGER refused BEFORE UPDATE OF title ON memos WHEN NEW.title='Hublot' BEGIN SELECT RAISE(ABORT,'refused'); END;
                 CREATE TRIGGER refused_new BEFORE INSERT ON memos WHEN NEW.title='Hublot' BEGIN SELECT RAISE(ABORT,'refused'); END;",
            )
        })
        .unwrap();
    a.writes("Hublot");
    a.writes("Cygne");
    b.hears_of("Cygne");
    until("it is said", || b.space().state == DeviceSyncSpaceState::Error);
    assert_eq!(b.space().error.as_deref(), Some("Éléments reçus qui n'ont pas pu être enregistrés : 1"));
    let of_a = b.device(&a.id()).unwrap();
    assert_eq!((of_a.state, of_a.via.as_deref(), of_a.error), (DeviceSyncDeviceState::UpToDate, Some("space"), None));
    // Nor not to say what this one has.
    b.writes("Brindille");
    a.hears_of("Brindille");
    // Left alone for a while, unless the user asks for it.
    b.core.inner.db.with(|c| c.execute_batch("DROP TRIGGER refused; DROP TRIGGER refused_new")).unwrap();
    b.core.device_sync_now().unwrap();
    b.hears_of("Hublot");
    until("all is well", || b.space().state == DeviceSyncSpaceState::Active);
}

#[test]
fn what_comes_from_the_space_is_not_said_again_at_once() {
    let (drive, a, b) = linked();
    until("nothing is left to say", || b.rests());
    let of_b = drive.files_of(&b);
    a.writes("Cygne");
    b.hears_of("Cygne");
    thread::sleep(A_WHILE);
    assert_eq!(drive.files_of(&b), of_b);
    // With what it says itself.
    b.writes("Hublot");
    a.hears_of("Hublot");
    assert_ne!(drive.files_of(&b), of_b);
}

#[test]
fn what_another_way_brought_is_said_in_the_space_for_those_that_are_only_there() {
    // `c` only has the space, `b` only the network.
    let (drive, a, b, c) = (Drive::new(), Computer::new(), Computer::new(), Computer::new());
    a.shares(&drive);
    b.joins(&a);
    c.joins_by(&drive, &a);
    b.writes("Cygne");
    c.hears_of("Cygne");
    c.writes("Hublot");
    b.hears_of("Hublot");
    assert!(b.state().space.is_none() && !c.state().direct.on);
}

/// What was decided, on a computer where nothing of it is done.
#[test]
fn what_is_new_is_for_those_that_do_not_have_it() {
    let (drive, a, b, c) = (Drive::new(), Computer::still(), Computer::new(), Computer::new());
    a.shares(&drive);
    for other in [&b, &c] {
        other.core.device_sync_join(&a.code(), None).unwrap();
        until("it read this one", || other.is_in_step_with(&a));
    }
    // Each is off from here on: one that came while this one counts would have what is new.
    let [b, c] = [b, c].map(|other| DeviceId::parse(&other.id()).unwrap());
    let (inner, db) = (&a.core.inner, &a.core.inner.db);
    let sync = &inner.device_sync;
    until("the two are over", || sync.now().visits.is_empty());
    // It knows them both, and one of them uses the space too.
    a.state();
    a.core.device_sync_set_direct(true).unwrap();
    // The devices to go to, and whether the space is to be told at once. `pass`: one is under way there.
    let told = |from: Option<DeviceId>, pass: Option<Pass>| {
        let t = Instant::now();
        {
            let mut now = sync.now();
            now.turns.at_most(9);
            now.turns.start(t).into_iter().for_each(|id| now.turns.ended(id, true, t));
            let online = now.online.as_mut().unwrap();
            online.there = BTreeSet::from([b]);
            online.passes = Passes::new(RHYTHM.space, t);
            pass.into_iter().for_each(|pass| online.passes.run(pass, t));
        }
        sync.tell_the_news(inner, from).unwrap();
        let mut now = sync.now();
        let devices: BTreeSet<DeviceId> = now.turns.start(Instant::now()).into_iter().collect();
        devices.iter().for_each(|id| now.turns.ended(*id, true, t));
        (devices, now.online.as_ref().unwrap().passes.has_news())
    };
    let (none, both) = (BTreeSet::new(), BTreeSet::from([b, c]));
    told(None, None);
    assert_eq!(told(None, None), (none, false), "nothing is");
    let came = || ignore(db.with(|c| c.execute("UPDATE sync_state SET seq = seq + 1", [])).unwrap());
    let cases = [
        ("nobody knows whose", None, None, (both.clone(), true)),
        ("of a device that says it in the space too", Some(b), None, (BTreeSet::from([c]), false)),
        ("of one that does not use the space", Some(c), None, (BTreeSet::from([b]), true)),
        ("read in the space", None, Some(Pass::Read), (both.clone(), false)),
        ("read in the space, or of a device that does not use it", Some(c), Some(Pass::Read), (both.clone(), true)),
    ];
    for (what, from, pass, expected) in cases {
        came();
        assert_eq!(told(from, pass), expected, "{what}");
    }
    a.writes("Cygne");
    let engine = sync.now().open.as_ref().unwrap().engine.clone();
    engine.take_in(LONG).unwrap();
    assert_eq!(told(Some(b), None), (both.clone(), true), "its own");
    // Its database is an older copy: all it has is said again, whoever told it so.
    let file = db.space_next_file(epoch_in_names(&a.epoch()).unwrap(), 100).unwrap();
    db.space_seen_files(&[file], 100, 0).unwrap();
    assert!(db.space_lost_own_files().unwrap());
    assert_eq!(told(Some(b), None), (both, true), "all");
}

/// `b` and a copy of its data folder, on this very computer: the one that says so, and the other one.
fn twins(b: Computer) -> (Computer, Computer) {
    let copied = Arc::new(tempfile::tempdir().unwrap());
    std::fs::create_dir(copied.path().join("sync")).unwrap();
    std::fs::copy(b.dir.path().join("sync/identity.json"), copied.path().join("sync/identity.json")).unwrap();
    b.core.inner.db.with(|c| c.execute("VACUUM INTO ?1", [copied.path().join("khairan.db").to_str()])).unwrap();
    let copy = Computer::with(&copied, RHYTHM);
    assert_eq!(copy.id(), b.id());
    let said = |c: &Computer| c.state().space.and_then(|space| space.error);
    let twice = Some(SpaceError::Twice.to_string());
    let mut n = 0;
    until("one of the two says so", || {
        n += 1;
        b.writes(&format!("Cygne {n}"));
        copy.writes(&format!("Hublot {n}"));
        said(&b) == twice || said(&copy) == twice
    });
    if said(&b) == twice { (b, copy) } else { (copy, b) }
}

/// The other one may have stopped too: it goes on once the user asks.
fn goes_on(twin: &Computer, a: &Computer, name: &str) {
    twin.core.device_sync_now().unwrap();
    until("it is used", || twin.space().state == DeviceSyncSpaceState::Active);
    twin.writes("Brindille");
    a.hears_of("Brindille");
    assert!(a.device(name).is_some() && twin.id() == name);
}

#[test]
fn a_copy_of_the_data_that_leaves_does_not_take_the_other_one_with_it() {
    // By no way.
    for (drive, a, b) in [linked(), linked_both_ways()] {
        let name = b.id();
        let (out, stays) = twins(b);
        out.core.device_sync_leave().unwrap();
        assert!(Identity::load(out.dir.path()).unwrap().is_none(), "the key is the other one's");
        goes_on(&stays, &a, &name);
        // Linked again, it is another device.
        out.joins_by(&drive, &a);
        assert_ne!(out.id(), name);
        assert_eq!(a.state().devices.len(), 2);
    }
}

#[test]
fn a_copy_of_the_data_that_is_linked_is_another_device() {
    let (drive, a, b) = linked();
    let name = b.id();
    let (out, stays) = twins(b);
    out.joins_by(&drive, &a);
    assert_ne!(out.id(), name);
    goes_on(&stays, &a, &name);
    assert_eq!(a.state().devices.len(), 2);
}

#[test]
fn many_deletions_that_come_by_the_space_wait_for_the_user() {
    let (_drive, a, b) = linked();
    for n in 0..25 {
        a.writes(&format!("Récolte {n:02}"));
    }
    until("they came", || b.titles().len() == 25);
    a.core.inner.db.with(|c| c.execute("DELETE FROM memos", [])).unwrap();
    until("they are held", || b.state().held == Some(DeviceSyncHeld { notes: 25, meetings: 0, projects: 0, folders: 0 }));
    assert_eq!(b.titles().len(), 25);
    assert_eq!(b.core.device_sync_answer_deletions(false).unwrap().held, None);
    until("they are back", || a.titles().len() == 25);
}

/// Not taken for something the space has just brought, which the others have there already.
#[test]
fn an_answer_given_while_the_space_is_read_is_said_there_at_once() {
    let (_drive, a, b) = linked();
    for n in 0..25 {
        a.writes(&format!("Récolte {n:02}"));
    }
    until("they came", || b.titles().len() == 25);
    a.core.inner.db.with(|c| c.execute("DELETE FROM memos", [])).unwrap();
    until("they are held", || b.state().held.is_some());
    let sync = &b.core.inner.device_sync;
    // A reading that lasts, as when the drive is slow to give a file.
    until("nothing is under way", || {
        let mut now = sync.now();
        let passes = &mut now.online.as_mut().unwrap().passes;
        let is_free = passes.under_way().is_none();
        if is_free {
            passes.run(Pass::Read, Instant::now());
        }
        is_free
    });
    b.core.device_sync_answer_deletions(false).unwrap();
    let mut now = sync.now();
    let passes = &mut now.online.as_mut().unwrap().passes;
    assert!(passes.under_way().is_some() && passes.has_news());
    passes.ended(Went::Well { wrote: false }, Instant::now());
    drop(now);
    sync.wake.notify_one();
    until("they are back", || a.titles().len() == 25);
}

/// Nothing else wakes the loop: neither a change here, nor what is looked at once in a while.
#[test]
fn the_space_is_looked_at_when_its_time_comes() {
    let (drive, a) = (Drive::new(), Computer::new());
    let b = Computer::with(&Arc::new(tempfile::tempdir().unwrap()), Rhythm { look: LONG * 100, ..RHYTHM });
    a.shares(&drive);
    b.joins_by(&drive, &a);
    for name in ["Cygne", "Hublot"] {
        thread::sleep(A_WHILE);
        a.writes(name);
        b.hears_of(name);
    }
}

#[test]
fn the_user_may_ask_for_it_now() {
    // Nothing happens by itself after the start.
    let slow = Pace { read: LONG * 100, write: LONG * 100, ..RHYTHM.space };
    let (drive, a) = (Drive::new(), Computer::new());
    let b = Computer::with(&Arc::new(tempfile::tempdir().unwrap()), Rhythm { space: slow, ..RHYTHM });
    a.shares(&drive);
    // Alone there.
    a.core.device_sync_now().unwrap();
    b.core.device_sync_join(&a.code_of_the_space(), Some(drive.dir())).unwrap();
    until("the first reading is over", || b.is_in_step_with(&a));
    a.writes("Cygne");
    b.writes("Hublot");
    thread::sleep(A_WHILE);
    assert_eq!((a.titles(), b.titles()), (vec!["Cygne".to_string()], vec!["Hublot".to_string()]));
    until("both notes are on both", || {
        b.core.device_sync_now().unwrap();
        a.titles() == ["Cygne", "Hublot"] && b.titles() == a.titles()
    });
}
