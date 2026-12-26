//! A folder of Markdown files that two computers have, as an online drive brings it to each: two real cores, and which of them
//! writes its files.

use super::tests::{Computer, RHYTHM, refusal, until};
use crate::core::MemoInput;
use crate::events::CoreEvent;
use crate::memo_sync::plan::Scope;
use crate::model::MemoSyncLink;
use crate::model::MemoSyncState::{Active, PausedElsewhere};
use rusqlite::params;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use tempfile::TempDir;
use tokio::sync::broadcast::Receiver;

/// The folder, the same one for both.
struct Vault {
    root: PathBuf,
    _dir: TempDir,
}

impl Vault {
    fn new() -> Vault {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap().join("Coffre");
        std::fs::create_dir(&root).unwrap();
        Vault { root, _dir: dir }
    }

    /// What each file says, and when it was written.
    fn holds(&self) -> BTreeMap<String, (String, std::time::SystemTime)> {
        let files = std::fs::read_dir(&self.root).unwrap().map(|e| e.unwrap().path()).filter(|path| path.is_file());
        let of = |path: &Path| (std::fs::read_to_string(path).unwrap(), std::fs::metadata(path).unwrap().modified().unwrap());
        files.map(|path| (path.file_name().unwrap().to_string_lossy().into_owned(), of(&path))).collect()
    }

    fn files(&self) -> Vec<String> {
        self.holds().into_keys().collect()
    }
}

/// Two computers in step, each with the project « Cygne » and its note « Budget »: the project on each.
fn two() -> (Computer, Computer, [i64; 2]) {
    let (a, b) = Computer::linked();
    let there = a.core.create_project("Cygne").unwrap().project.id;
    note(&a, "Budget", there);
    b.hears_of("Budget");
    let here = b.core.inner.db.with(|c| c.query_row("SELECT id FROM projects", [], |r| r.get(0))).unwrap();
    (a, b, [there, here])
}

fn note(c: &Computer, title: &str, project: i64) -> i64 {
    let input =
        MemoInput { title: Some(title.into()), body: Some("Une ligne.".into()), project_id: Some(Some(project)), ..Default::default() };
    c.core.create_memo(input).unwrap().id
}

/// The user links the project `project` of `c` to the folder on the day `day`.
fn links(c: &Computer, vault: &Vault, project: i64, day: u8) -> i64 {
    let link = c.core.link_memo_folder(&vault.root.to_string_lossy(), Some(project), None).unwrap().id;
    let of = format!("2026-12-{day:02}T08:00:00Z");
    c.core.inner.db.with(|c| c.execute("UPDATE memo_sync_links SET created_at=?2 WHERE id=?1", params![link, of])).unwrap();
    pass(c, link);
    link
}

/// Whether `c` heard since when another one keeps a folder.
fn has_heard(c: &Computer) -> bool {
    let heard = "SELECT EXISTS (SELECT 1 FROM sync_devices WHERE mirrors LIKE '%2026-12-01%')";
    c.core.inner.db.with(|c| c.query_row(heard, [], |r| r.get(0))).unwrap()
}

/// Two computers with the folder, that the first one keeps: the link of each.
fn shared() -> (Computer, Computer, Vault, [i64; 2], [i64; 2]) {
    let (a, b, projects) = two();
    let vault = Vault::new();
    let la = links(&a, &vault, projects[0], 1);
    until("the other one heard that it is kept", || has_heard(&b));
    let lb = links(&b, &vault, projects[1], 2);
    assert_eq!((shows(&b, lb).state, shows(&b, lb).kept_by), (PausedElsewhere, name(&a)));
    (a, b, vault, projects, [la, lb])
}

/// What the loop of the folders does when something changed.
fn pass(c: &Computer, link: i64) -> MemoSyncLink {
    c.core.reconcile_link(link, &Scope::All).unwrap();
    shows(c, link)
}

fn shows(c: &Computer, link: i64) -> MemoSyncLink {
    c.core.list_memo_sync_links().unwrap().into_iter().find(|l| l.id == link).unwrap()
}

fn name(c: &Computer) -> Option<String> {
    c.state().name.into()
}

/// The links whose folder the screens were told that another device keeps, or not any more.
fn told(events: &mut Receiver<CoreEvent>) -> Vec<Option<String>> {
    let next = || events.try_recv().ok();
    let links = std::iter::from_fn(next).filter_map(|e| if let CoreEvent::MemoSync(link) = e { Some(link.kept_by) } else { None });
    links.collect()
}

/// Both computers had it linked before they knew each other, or the user links it on the second one too.
#[test]
fn a_folder_is_left_to_the_one_that_keeps_it_and_taken_back_at_a_click() {
    let (a, b, vault, [there, here], [la, lb]) = shared();
    let before = vault.holds();
    assert_eq!(vault.files(), ["Budget.md"]);
    // What the second one writes gets there by the first.
    note(&b, "Devis", here);
    a.hears_of("Devis");
    assert!(pass(&b, lb).state == PausedElsewhere && vault.holds() == before, "it does not touch the folder");
    assert_eq!(pass(&a, la).state, Active);
    assert_eq!(vault.files(), ["Budget.md", "Devis.md"]);

    // « Le tenir ici »: the first one leaves it, though nothing else happens there.
    let (before, mut events) = (vault.holds(), a.core.subscribe());
    assert_eq!(b.core.resume_memo_sync(lb, None, false).unwrap().state, Active);
    until("the first one left it", || shows(&a, la).state == PausedElsewhere);
    until("its screens are told", || told(&mut events).contains(&name(&b)));
    assert_eq!(shows(&a, la).kept_by, name(&b));
    assert!(vault.holds() == before, "each file is as its note is");
    note(&a, "Lots", there);
    b.hears_of("Lots");
    assert_eq!((pass(&a, la).state, pass(&b, lb).state), (PausedElsewhere, Active));
    assert_eq!(vault.files(), ["Budget.md", "Devis.md", "Lots.md"]);
}

/// The online drive did not bring what the second one leaves in the folder: the first one hears of it from the group, though
/// nobody writes anything more.
#[test]
fn who_keeps_a_folder_is_told_at_once() {
    let (a, b, vault, [_, here], [la, lb]) = shared();
    let keeps = |of: &Computer, says: &Computer| {
        let said = "SELECT d.mirrors <> '[]' FROM sync_devices d WHERE d.name = ?1 AND d.id = ?2";
        let id = says.core.inner.db.device_sync_state().unwrap().unwrap().device.to_string();
        of.core.inner.db.with(|c| c.query_row(said, [name(says).unwrap(), id], |r| r.get::<_, bool>(0))).unwrap()
    };
    until("the second one says that it left the folder", || !keeps(&a, &b));
    let brought = Vault::new();
    std::fs::copy(vault.root.join("Budget.md"), brought.root.join("Budget.md")).unwrap();
    b.core.unlink_memo_folder(lb).unwrap();
    let lb = links(&b, &brought, here, 3);
    assert_eq!(shows(&b, lb).state, PausedElsewhere);
    assert_eq!(b.core.resume_memo_sync(lb, None, false).unwrap().state, Active);
    until("the first one left it", || shows(&a, la).state == PausedElsewhere);
    until("the second one hears so", || !keeps(&b, &a));
    assert!(keeps(&a, &b) && shows(&b, lb).state == Active);
}

/// Turned off when the user took the folder elsewhere: whatever its files are by now, the first thing it does is to ask.
#[test]
fn a_computer_that_is_back_leaves_the_folder_before_it_touches_it() {
    let (a, b, vault, [_, here], [la, lb]) = shared();
    let dir = a.quits();
    b.core.resume_memo_sync(lb, None, false).unwrap();
    let budget = b.core.list_memos(&crate::model::MemoFilter::default()).unwrap().remove(0).id;
    b.core.update_memo(budget, MemoInput { title: Some("Budget de mai".into()), ..Default::default() }).unwrap();
    note(&b, "Devis", here);
    pass(&b, lb);
    assert_eq!(vault.files(), ["Budget de mai.md", "Devis.md"]);
    // The drive did not bring what the second one left there for the first.
    std::fs::remove_dir_all(vault.root.join(".khairan")).unwrap();
    let before = vault.holds();

    let a = Computer::with(&dir, RHYTHM);
    until("it heard from the other one", || !a.core.inner.device_sync.is_catching_up());
    assert_eq!((pass(&a, la).state, shows(&a, la).kept_by), (PausedElsewhere, name(&b)));
    assert!(vault.holds() == before, "not one file is touched");
    a.hears_of("Budget de mai");
    a.hears_of("Devis");
    assert_eq!((a.titles(), b.titles()), (vec!["Budget de mai".to_string(), "Devis".into()], a.titles()));
}

/// The one that kept it leaves the user's devices: nobody does any more, and the user says who goes on.
#[test]
fn a_folder_whose_computer_left_the_group_waits_for_the_user() {
    let (a, b, _vault, _, [la, lb]) = shared();
    a.core.device_sync_leave().unwrap();
    until("nobody is said to keep it", || shows(&b, lb).kept_by.is_none());
    assert_eq!((shows(&b, lb).state, shows(&a, la).state), (PausedElsewhere, Active));
    b.core.resume_memo_sync(lb, None, false).unwrap();
    assert_eq!(shows(&b, lb).state, Active);
}

/// Which of them keeps it is known once they have met.
#[test]
fn nothing_is_taken_back_while_the_devices_meet() {
    let (a, b, [_, here]) = two();
    let vault = Vault::new();
    let lb = links(&b, &vault, here, 1);
    drop(a);
    let mut events = b.core.subscribe();
    b.core.inner.db.with(|c| c.execute("UPDATE sync_state SET mode='joining'", [])).unwrap();
    until("the screens are told that it waits", || {
        std::iter::from_fn(|| events.try_recv().ok()).any(|e| matches!(e, CoreEvent::MemoSync(link) if link.id == lb && link.waiting))
    });
    assert!(shows(&b, lb).waiting);
    let said = refusal(b.core.resume_memo_sync(lb, None, false));
    assert_eq!(said, "vos appareils se synchronisent pour la première fois : réessayez ensuite");
    let before = vault.holds();
    note(&b, "Devis", here);
    assert!(pass(&b, lb).waiting && vault.holds() == before);
}
