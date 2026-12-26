//! Several computers of the group and the same folder of Markdown files, as a cloud drive or git brings it to each: one of
//! them writes it.

use super::mirrors::{KeptFolders, Mirror, gives_way};
use super::testing::*;
use crate::core::Core;
use crate::db::Db;
use crate::device_sync::state::Kind;
use crate::memo_sync::plan::Scope;
use crate::model::MemoSyncState::{self, Active, PausedElsewhere};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const A: &str = "0000000a";
const B: &str = "0000000b";

fn kept(day: u8, from: &[&str]) -> Mirror {
    let from = from.iter().map(|id| (*id).to_string()).collect();
    Mirror { of: "2f0b8f3e-6a51-4d3c-9b57-0d6f1f4e7a10".into(), since: on(day), from, wrote: Vec::new() }
}

pub(super) fn on(day: u8) -> String {
    format!("2026-12-{day:02}T08:00:00Z")
}

/// Whether `a`, then `b`, leaves the folder to the other.
fn who_gives_way((a, apart_a): (&Mirror, &[String]), (b, apart_b): (&Mirror, &[String])) -> (bool, bool) {
    (gives_way(a, apart_a, A, b, B), gives_way(b, apart_b, B, a, A))
}

#[test]
fn one_of_two_that_keep_the_same_folder_leaves_it() {
    let who = |a: &Mirror, b: &Mirror| who_gives_way((a, &[]), (b, &[]));
    assert_eq!(who(&kept(1, &[]), &kept(2, &[])), (false, true), "the one that has it for longer goes on");
    assert_eq!(who(&kept(2, &[]), &kept(1, &[])), (true, false));
    assert_eq!(who(&kept(1, &[]), &kept(1, &[])), (false, true), "each decides the same");
    assert_eq!(who(&kept(1, &[]), &kept(2, &[A])), (true, false), "the user took it from the other");
    assert_eq!(who(&kept(3, &[B]), &kept(2, &[A])), (false, true), "and took it back");
    assert_eq!(who(&kept(2, &[B]), &kept(3, &[])), (false, true), "linked again since, it is the last one");
    assert_eq!(who(&kept(2, &[B]), &kept(2, &[A])), (false, true));
}

/// Two folders that nobody writes are of no use, and one that both write is what this is all about.
#[test]
fn the_two_never_both_leave_it_nor_both_keep_it_unless_told_so() {
    let either = |id: &str| [vec![], vec![id.to_string()]];
    let mut seen = 0;
    for (since_a, since_b) in [(1, 1), (1, 2), (2, 1)] {
        for (from_a, from_b) in either(B).iter().flat_map(|a| either(A).map(|b| (a.clone(), b))) {
            for (apart_a, apart_b) in either(B).iter().flat_map(|a| either(A).map(|b| (a.clone(), b))) {
                let a = Mirror { from: from_a.clone(), ..kept(since_a, &[]) };
                let b = Mirror { from: from_b.clone(), ..kept(since_b, &[]) };
                let gives = who_gives_way((&a, &apart_a), (&b, &apart_b));
                let case = format!("{a:?} apart {apart_a:?}, {b:?} apart {apart_b:?}");
                assert_ne!(gives, (true, true), "{case}");
                assert!(gives != (false, false) || !(apart_a.is_empty() && apart_b.is_empty()), "{case}");
                seen += 1;
            }
        }
    }
    assert_eq!(seen, 48);
}

/// A computer of the group.
pub(super) struct Computer {
    pub(super) d: Device,
    pub(super) core: Core,
}

impl std::ops::Deref for Computer {
    type Target = Device;

    fn deref(&self) -> &Device {
        &self.d
    }
}

impl Computer {
    pub(super) fn first(n: u32) -> Computer {
        Computer::of(Computer::alone(), n, false)
    }

    /// One that joins the group, and has not read it yet.
    pub(super) fn joining(n: u32) -> Computer {
        Computer::of(Computer::alone(), n, true)
    }

    pub(super) fn alone() -> Core {
        Core::new(Db::open_in_memory().unwrap(), Default::default()).unwrap()
    }

    pub(super) fn of(core: Core, n: u32, joining: bool) -> Computer {
        Computer { d: Device::of(core.db().clone(), n, joining), core }
    }

    /// The user links the folder `dir` to the project `project`, that `day`.
    pub(super) fn links(&self, dir: &Vault, project: i64, day: u8) -> i64 {
        self.links_to(dir, (Some(project), None), day)
    }

    /// To the project or the folder of notes.
    pub(super) fn links_to(&self, dir: &Vault, (project, folder): (Option<i64>, Option<i64>), day: u8) -> i64 {
        link_in(self.core.db(), dir, (project, folder), day)
    }

    /// One look at the whole folder of the link.
    pub(super) fn pass(&self, link: i64) -> MemoSyncState {
        self.core.reconcile_link(link, &Scope::All).unwrap().state
    }

    /// The link as the user sees it: its state, and who keeps the folder.
    pub(super) fn shows(&self, link: i64) -> (MemoSyncState, Option<String>) {
        let link = self.core.list_memo_sync_links().unwrap().into_iter().find(|l| l.id == link).unwrap();
        (link.state, link.kept_by)
    }

    /// What it says it keeps.
    pub(super) fn says(&self) -> String {
        column(self, "SELECT mirrors FROM sync_devices d JOIN sync_state s ON s.device = d.id").remove(0)
    }

    pub(super) fn settles(&self) -> KeptFolders {
        self.sync_settle_folders().unwrap()
    }

    /// Its notes out of the trash, each with where it is.
    pub(super) fn notes(&self) -> Vec<String> {
        texts(
            &self.d,
            "WITH RECURSIVE path(id, name) AS ( \
               SELECT id, name FROM memo_folders WHERE parent_id IS NULL \
               UNION ALL SELECT f.id, path.name || '/' || f.name FROM memo_folders f JOIN path ON f.parent_id = path.id) \
             SELECT coalesce(p.name || '/', '') || coalesce(path.name || '/', '') || m.title FROM memos m \
             LEFT JOIN projects p ON p.id = m.project_id LEFT JOIN path ON path.id = m.folder_id WHERE m.deleted_at IS NULL ORDER BY 1",
        )
    }

    pub(super) fn note(&self, title: &str) -> i64 {
        self.with(|c| c.query_row("SELECT id FROM memos WHERE title=?1 AND deleted_at IS NULL", [title], |r| r.get(0))).unwrap()
    }
}

pub(super) fn link_in(db: &Db, dir: &Vault, (project, folder): (Option<i64>, Option<i64>), day: u8) -> i64 {
    let link = db.insert_sync_link(&dir.root.to_string_lossy(), project, folder).unwrap();
    run(db, "UPDATE memo_sync_links SET created_at=?2 WHERE id=?1", &[&link, &on(day)]);
    link
}

/// A folder on the disk: the same one for the computers that share it.
pub(super) struct Vault {
    pub(super) root: PathBuf,
    _dir: tempfile::TempDir,
}

impl Vault {
    pub(super) fn new() -> Vault {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap().join("Coffre");
        std::fs::create_dir_all(&root).unwrap();
        Vault { root, _dir: dir }
    }

    /// All it holds, those of its trash included, but what the computers leave there for each other (`claims_tests`): the text of
    /// each file, by its path as Khairan writes it, and when it was written.
    pub(super) fn holds(&self) -> BTreeMap<String, (String, std::time::SystemTime)> {
        fn look(root: &Path, at: &Path, all: &mut BTreeMap<String, (String, std::time::SystemTime)>) {
            for entry in std::fs::read_dir(at).unwrap().map(|e| e.unwrap().path()) {
                if entry == root.join(".khairan") {
                    continue;
                }
                if entry.is_dir() {
                    look(root, &entry, all);
                } else {
                    let written = std::fs::metadata(&entry).unwrap().modified().unwrap();
                    let text = String::from_utf8_lossy(&std::fs::read(&entry).unwrap()).into_owned();
                    let path = entry.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
                    all.insert(path, (text, written));
                }
            }
        }
        let mut all = BTreeMap::new();
        look(&self.root, &self.root, &mut all);
        all
    }

    pub(super) fn files(&self) -> Vec<String> {
        self.holds().into_keys().collect()
    }

    pub(super) fn puts(&self, path: &str, text: &str) {
        let path = self.root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
}

/// What is written to a file from now on has a later date than what was done until now. Windows may date a file with a clock that
/// moves every 16 ms.
pub(super) fn a_moment_later() {
    std::thread::sleep(std::time::Duration::from_millis(if cfg!(windows) { 20 } else { 3 }));
}

/// Two computers with the project « Cygne » and its note « Budget »: the project on each.
pub(super) fn two() -> (Computer, Computer, [i64; 2]) {
    let (a, b) = (Computer::first(1), Computer::joining(2));
    let there = project(&a, "Cygne", "");
    note_in(&a, "Budget", "Trois postes à revoir.", Some(there), None);
    sync(&a, &b);
    let here = b.same(&a, Kind::Project, there);
    (a, b, [there, here])
}

/// Both hear of what the other keeps.
pub(super) fn hear(a: &Computer, b: &Computer) {
    a.settles();
    b.settles();
    sync(a, b);
}

/// The user made the link on each while they were out of touch.
#[test]
fn of_two_that_keep_a_folder_only_the_first_goes_on() {
    let (a, b, [there, here]) = two();
    let vault = Vault::new();
    let (la, lb) = (a.links(&vault, there, 1), b.links(&vault, here, 2));
    assert_eq!((a.pass(la), b.pass(lb)), (Active, Active));
    assert_eq!(vault.files(), ["Budget.md"]);
    hear(&a, &b);
    let before = vault.holds();
    assert_eq!(b.settles(), KeptFolders { news: true, wait: false, elsewhere: vec![(lb, Some("Ordinateur 1".into()))] });
    assert_eq!(b.settles(), KeptFolders { news: false, wait: false, elsewhere: vec![(lb, Some("Ordinateur 1".into()))] });
    assert_eq!(b.shows(lb), (PausedElsewhere, Some("Ordinateur 1".into())));
    assert_eq!(b.says(), "[]");
    sync(&a, &b);
    assert_eq!((a.settles().elsewhere, a.shows(la)), (vec![], (Active, None)));

    // The notes go on, and come to the folder by the one that keeps it.
    let plan = note_in(&b, "Plan", "Une ligne.", Some(here), None);
    assert_eq!(b.pass(lb), PausedElsewhere);
    assert!(vault.holds() == before, "not one file is touched");
    sync(&a, &b);
    a.pass(la);
    assert_eq!(vault.files(), ["Budget.md", "Plan.md"]);
    write(&b, plan, "Deux lignes.");
    sync(&a, &b);
    a.pass(la);
    assert!(vault.holds()["Plan.md"].0.contains("Deux lignes."));
}

/// A pass looks first: what came since is not known by the background loop alone.
#[test]
fn a_pass_leaves_a_folder_that_another_keeps() {
    let (a, b, [there, here]) = two();
    let vault = Vault::new();
    let (la, lb) = (a.links(&vault, there, 1), b.links(&vault, here, 2));
    a.pass(la);
    b.pass(lb);
    hear(&a, &b);
    note_in(&b, "Plan", "Une ligne.", Some(here), None);
    let before = vault.holds();
    assert_eq!(b.pass(lb), PausedElsewhere);
    assert!(vault.holds() == before);
}

#[test]
fn a_folder_nobody_keeps_any_more_waits_for_the_user() {
    let (a, b, [there, here]) = two();
    let vault = Vault::new();
    let (la, lb) = (a.links(&vault, there, 1), b.links(&vault, here, 2));
    a.pass(la);
    b.pass(lb);
    hear(&a, &b);
    b.settles();
    a.core.unlink_memo_folder(la).unwrap();
    hear(&a, &b);
    assert_eq!(a.says(), "[]");
    assert_eq!(b.settles(), KeptFolders { news: false, wait: false, elsewhere: vec![(lb, None)] });
    assert_eq!((b.pass(lb), b.shows(lb)), (PausedElsewhere, (PausedElsewhere, None)));
}

#[test]
fn a_device_out_of_the_group_keeps_nothing() {
    let (a, b, [there, here]) = two();
    let vault = Vault::new();
    let (la, lb) = (a.links(&vault, there, 1), b.links(&vault, here, 2));
    a.pass(la);
    b.pass(lb);
    hear(&a, &b);
    b.settles();
    assert!(b.sync_remove_device(a.id).unwrap());
    assert_eq!((b.settles().elsewhere, b.shows(lb).1), (vec![(lb, None)], None));
    // Nor is the one that was taken out told what to do by the others.
    let (a, b, [there, here]) = two();
    let vault = Vault::new();
    let (la, lb) = (a.links(&vault, there, 2), b.links(&vault, here, 1));
    a.pass(la);
    b.pass(lb);
    hear(&a, &b);
    run(&a, "UPDATE sync_devices SET removed_at=?2 WHERE id=?1", &[&a.id.to_string(), &on(3)]);
    assert_eq!((a.pass(la), a.settles().elsewhere), (Active, vec![]));
}

/// What is the same thing on both is not known yet.
#[test]
fn nothing_is_said_nor_decided_before_the_group_is_known() {
    let (a, vault) = (Computer::first(1), Vault::new());
    let there = project(&a, "Cygne", "");
    let la = a.links(&vault, there, 1);
    a.pass(la);
    a.settles();
    capture(&a);
    let b = Computer::joining(2);
    let here = project(&b, "Hublot", "");
    let lb = b.links(&Vault::new(), here, 2);
    assert!(b.is_new());
    assert_eq!((b.settles(), b.says()), (KeptFolders { wait: true, ..Default::default() }, "[]".into()));
    assert!(b.core.list_memo_sync_links().unwrap()[0].waiting);
    sync(&a, &b);
    assert!(b.settles().news && b.says().contains(&b.uid(Kind::Project, here)));
    assert_eq!(b.shows(lb).0, MemoSyncState::Syncing);
    assert!(!b.core.list_memo_sync_links().unwrap()[0].waiting);
}

#[test]
fn of_three_only_one_goes_on() {
    let (a, b, [there, here]) = two();
    let c = Computer::joining(3);
    sync(&a, &c);
    let far = c.same(&a, Kind::Project, there);
    let vault = Vault::new();
    let (la, lb, lc) = (a.links(&vault, there, 2), b.links(&vault, here, 3), c.links(&vault, far, 1));
    a.pass(la);
    b.pass(lb);
    c.pass(lc);
    for (x, y) in [(&a, &b), (&b, &c), (&a, &c), (&a, &b)] {
        hear(x, y);
    }
    assert_eq!([a.shows(la).0, b.shows(lb).0, c.shows(lc).0], [PausedElsewhere, PausedElsewhere, Active]);
    assert_eq!((a.shows(la).1, b.shows(lb).1), (Some("Ordinateur 3".into()), Some("Ordinateur 3".into())));
    c.core.unlink_memo_folder(lc).unwrap();
    for (x, y) in [(&b, &c), (&a, &c), (&a, &b)] {
        hear(x, y);
    }
    assert_eq!([a.shows(la), b.shows(lb)], [(PausedElsewhere, None), (PausedElsewhere, None)]);
}

#[test]
fn a_folder_linked_at_the_same_time_is_left_by_the_same_one_on_both_sides() {
    let (a, b, [there, here]) = two();
    let vault = Vault::new();
    let (la, lb) = (a.links(&vault, there, 1), b.links(&vault, here, 1));
    a.pass(la);
    b.pass(lb);
    for _ in 0..2 {
        hear(&a, &b);
    }
    let paused = [a.shows(la).0, b.shows(lb).0].map(|state| state == PausedElsewhere);
    assert_eq!(paused, [a.id > b.id, a.id < b.id]);
}

/// Where the notes of the two are: one in the other, or side by side.
#[test]
fn a_folder_of_notes_is_kept_by_whoever_keeps_what_it_is_in() {
    let (a, b, [there, here]) = two();
    let make = |name: &str, parent: Option<i64>| a.create_memo_folder(name, parent, Some(there)).unwrap();
    let (devis, cadre) = (make("Devis", None), make("Cadre", None));
    let lots = make("Lots", Some(devis));
    sync(&a, &b);
    let on_b = |id: i64| b.same(&a, Kind::Folder, id);
    let vaults = [(); 4].map(|()| Vault::new());
    let la = a.links_to(&vaults[0], (None, Some(devis)), 1);
    let within = b.links_to(&vaults[1], (None, Some(on_b(lots))), 2);
    let beside = b.links_to(&vaults[2], (None, Some(on_b(cadre))), 2);
    a.pass(la);
    b.pass(within);
    b.pass(beside);
    hear(&a, &b);
    b.settles();
    assert_eq!([b.shows(within).0, b.shows(beside).0], [PausedElsewhere, Active]);
    // The whole project holds them all.
    b.core.unlink_memo_folder(within).unwrap();
    b.core.unlink_memo_folder(beside).unwrap();
    let around = b.links_to(&vaults[3], (Some(here), None), 3);
    // Passed while the two were out of touch.
    run(&b, "UPDATE memo_sync_links SET last_sync_at=?1", &[&on(4)]);
    b.settles();
    assert_eq!(b.shows(around), (PausedElsewhere, Some("Ordinateur 1".into())));
}

/// Not even its name, which says that something is there.
#[test]
fn what_is_confidential_or_was_never_told_is_not_said_to_be_kept() {
    let (a, _b, [there, _]) = two();
    let (la, vault) = (a.links(&Vault::new(), there, 1), Vault::new());
    a.pass(la);
    a.settles();
    assert!(a.says().contains(&a.uid(Kind::Project, there)));
    lock_project(&a, there, true);
    assert!(a.settles().news);
    assert_eq!(a.says(), "[]");
    let folder = a.create_memo_folder("Lectures", None, None).unwrap();
    let link = a.links_to(&vault, (None, Some(folder)), 1);
    a.pass(link);
    a.settles();
    assert!(a.says().contains(&a.uid(Kind::Folder, folder)));
    run(&a, "UPDATE memo_folders SET private=1 WHERE id=?1", &[&folder]);
    a.settles();
    assert_eq!(a.says(), "[]");
}

#[test]
fn a_computer_that_does_not_sync_keeps_its_folders() {
    let (core, vault) = (Computer::alone(), Vault::new());
    let cygne = core.db().insert_project("Cygne").unwrap();
    let link = link_in(core.db(), &vault, (Some(cygne), None), 1);
    assert_eq!(core.db().sync_settle_folders().unwrap(), KeptFolders::default());
    assert_eq!(core.reconcile_link(link, &Scope::All).unwrap().state, Active);
    assert_eq!(core.list_memo_sync_links().unwrap()[0].kept_by, None);
}

/// The cloud brought the folder to the other computer, where the user links it too.
#[test]
fn the_files_say_that_another_computer_keeps_the_folder() {
    let (a, b, [there, here]) = two();
    let vault = Vault::new();
    a.pass(a.links(&vault, there, 1));
    hear(&a, &b);
    let before = vault.holds();
    let lb = b.links(&vault, here, 2);
    assert_eq!(b.pass(lb), PausedElsewhere);
    assert_eq!((b.shows(lb), b.says()), ((PausedElsewhere, Some("Ordinateur 1".into())), "[]".into()));
    assert!(vault.holds() == before, "not one file is touched");
    assert_eq!(b.notes(), ["Cygne/Budget"]);
    // Whatever its name, the project it is linked to is not the one the files come from.
    b.core.unlink_memo_folder(lb).unwrap();
    let other = project(&b, "Hublot", "");
    let lb = b.links(&vault, other, 3);
    assert_eq!(b.pass(lb), PausedElsewhere);
    assert_eq!(b.shows(lb).1, Some("Ordinateur 1".into()));
    assert!(vault.holds() == before);
    assert_eq!(b.notes(), ["Cygne/Budget"]);
}

/// A note written there a moment ago has its file before it is known here.
#[test]
fn a_file_of_a_note_that_is_not_here_yet_may_be_the_other_computer_s() {
    let (a, b, [there, here]) = two();
    let vault = Vault::new();
    let la = a.links(&vault, there, 1);
    a.pass(la);
    hear(&a, &b);
    note_in(&a, "Plan", "Une ligne.", Some(there), None);
    a.pass(la);
    let brought = Vault::new();
    brought.puts("Plan.md", &vault.holds()["Plan.md"].0);
    let before = brought.holds();
    let lb = b.links(&brought, here, 2);
    assert_eq!(b.pass(lb), PausedElsewhere);
    assert!(brought.holds() == before);
    // In a project that computer keeps nothing of, it is a note like any other.
    b.core.unlink_memo_folder(lb).unwrap();
    let other = project(&b, "Hublot", "");
    assert_eq!(b.pass(b.links(&brought, other, 3)), Active);
    assert_eq!(b.notes(), ["Cygne/Budget", "Hublot/Plan"]);
}

/// What the other computer keeps is not here yet: which of its notes the files hold is not known.
#[test]
fn a_folder_of_a_project_that_is_not_here_yet_may_be_the_other_computer_s() {
    let (a, b, [there, here]) = two();
    let vault = Vault::new();
    a.pass(a.links(&vault, there, 1));
    hear(&a, &b);
    let me = a.id.to_string();
    let of = "5d1c9a52-3b0e-4f6b-8f4e-6a3d2c1b0a99";
    run(&b, "UPDATE sync_devices SET mirrors=?2 WHERE id=?1", &[&me, &format!(r#"[{{"of":"{of}","since":"{}"}}]"#, on(1))]);
    let known = Vault::new();
    known.puts("Budget.md", &vault.holds()["Budget.md"].0);
    assert_eq!(b.pass(b.links(&known, here, 2)), Active, "a note that is here is in nothing of theirs");
    let brought = Vault::new();
    brought.puts("Lots.md", "---\nkhairan_id: 0f6d1a7e-52c4-4c0b-9a37-8a1f4f0b6c21\n---\nTrois lots.\n");
    let other = project(&b, "Hublot", "");
    let lb = b.links(&brought, other, 2);
    assert_eq!((b.pass(lb), b.shows(lb).1), (PausedElsewhere, Some("Ordinateur 1".into())));
}

/// The same project, in a folder of its own on each computer.
#[test]
fn two_folders_of_the_same_notes_are_both_kept() {
    let (a, b, [there, here]) = two();
    let (vault, own) = (Vault::new(), Vault::new());
    own.puts("Lectures.md", "Deux livres.\n");
    let (la, lb) = (a.links(&vault, there, 2), b.links(&own, here, 3));
    a.pass(la);
    hear(&a, &b);
    assert_eq!(b.pass(lb), Active);
    for _ in 0..2 {
        hear(&a, &b);
    }
    assert_eq!((a.pass(la), b.pass(lb)), (Active, Active));
    assert_eq!(
        (vault.files(), own.files()),
        (vec!["Budget.md".into(), "Lectures.md".into()], vec!["Budget.md".into(), "Lectures.md".into()])
    );
    assert_eq!((a.notes(), b.notes()), (vec!["Cygne/Budget".into(), "Cygne/Lectures".into()], a.notes()));
    // Its clock is ahead: the other one, linked again since, does not give way for all that.
    let kept = column(&b, "SELECT kept_since FROM memo_sync_links").remove(0);
    assert!(kept > on(3), "{kept}");
}

/// The first computer, whose folder came first, does not give way to one linked while its clock was behind.
#[test]
fn a_folder_beside_another_comes_after_it_whatever_the_clocks() {
    let (a, b, [there, here]) = two();
    let (vault, own) = (Vault::new(), Vault::new());
    own.puts("Lectures.md", "Deux livres.\n");
    let (la, lb) = (a.links(&vault, there, 1), b.links(&own, here, 1));
    run(&a, "UPDATE memo_sync_links SET created_at='2031-03-01T08:00:00Z'", &[]);
    run(&b, "UPDATE memo_sync_links SET created_at='2031-03-02T08:00:00Z'", &[]);
    a.pass(la);
    hear(&a, &b);
    assert_eq!(b.pass(lb), Active);
    for _ in 0..2 {
        hear(&a, &b);
    }
    assert_eq!((a.shows(la).0, b.shows(lb).0), (Active, Active));
    assert_eq!(column(&b, "SELECT kept_since FROM memo_sync_links"), ["2031-03-02T08:00:00Z"]);
}

/// Two computers whose notes were kept in step by a folder alone, until the sync between them is turned on: each has its own
/// project for it.
pub(super) fn by_a_folder(vault: &Vault, theirs: &str, ours: &str) -> (Computer, Computer, [i64; 2]) {
    let a = Computer::first(1);
    let there = project(&a, theirs, "");
    let devis = a.create_memo_folder("Devis", None, Some(there)).unwrap();
    note_in(&a, "Budget", "Trois postes à revoir.", Some(there), None);
    note_in(&a, "Lot 1", "La charpente.", Some(there), Some(devis));
    let la = a.links(vault, there, 2);
    a.pass(la);
    a.settles();
    let core = Computer::alone();
    let here = core.db().insert_project(ours).unwrap();
    let lb = link_in(core.db(), vault, (Some(here), None), 1);
    assert_eq!(core.reconcile_link(lb, &Scope::All).unwrap().state, Active);
    (a, Computer::of(core, 2, true), [la, lb])
}

#[test]
fn two_computers_that_shared_a_folder_have_each_note_once() {
    for (theirs, ours) in [("Cygne", "Hublot"), ("Cygne", "Cygne")] {
        let vault = Vault::new();
        let (a, b, [la, lb]) = by_a_folder(&vault, theirs, ours);
        let first = [format!("{ours}/Budget"), format!("{ours}/Devis/Lot 1")];
        assert_eq!(b.notes(), first);
        // Written there, and gone to the folder, before the two know each other.
        let own = b.with(|c| c.query_row("SELECT id FROM projects", [], |r| r.get(0))).unwrap();
        let devis = b.with(|c| c.query_row("SELECT id FROM memo_folders", [], |r| r.get(0))).unwrap();
        note_in(&b, "Plan", "Une ligne.", Some(own), None);
        note_in(&b, "Lot 2", "La couverture.", Some(own), Some(devis));
        assert_eq!(b.core.reconcile_link(lb, &Scope::All).unwrap().wrote, 0, "nothing goes to the folder before the group is known");
        assert_eq!(b.shows(lb).0, Active);
        run(&b, "UPDATE sync_state SET mode=''", &[]);
        assert_eq!(b.pass(lb), Active);
        run(&b, "UPDATE sync_state SET mode='joining'", &[]);
        assert_eq!(vault.files(), ["Budget.md", "Devis/Lot 1.md", "Devis/Lot 2.md", "Plan.md"]);

        let before = vault.holds();
        sync(&a, &b);
        assert_eq!(b.shows(lb), (PausedElsewhere, Some("Ordinateur 1".into())), "{ours}");
        let all = ["Budget", "Devis/Lot 1", "Devis/Lot 2", "Plan"].map(|note| format!("{theirs}/{note}"));
        assert_eq!(b.notes(), all, "{ours}");
        assert_eq!(b.pass(lb), PausedElsewhere);
        assert!(vault.holds() == before, "not one file is touched");
        sync(&a, &b);
        assert_eq!(a.notes(), all, "{ours}");
        assert_eq!(a.pass(la), Active);
        assert!(vault.holds() == before, "each note has its file already");
        assert_eq!((a.notes(), a.shows(la)), (all.to_vec(), (Active, None)));
        sync(&a, &b);
        assert_eq!((b.notes(), unmet(&a), unmet(&b)), (all.to_vec(), vec![], vec![]));
    }
}

/// The same project name, and nothing else in common.
#[test]
fn two_folders_with_nothing_in_common_go_on_side_by_side() {
    let (vault, own) = (Vault::new(), Vault::new());
    own.puts("Lectures.md", "Deux livres.\n");
    let (a, b, [la, lb]) = by_a_folder(&vault, "Cygne", "Cygne");
    b.core.unlink_memo_folder(lb).unwrap();
    run(&b, "DELETE FROM memos", &[]);
    run(&b, "DELETE FROM memo_folders", &[]);
    let here = b.with(|c| c.query_row("SELECT id FROM projects", [], |r| r.get(0))).unwrap();
    let lb = b.links(&own, here, 1);
    run(&b, "UPDATE sync_state SET mode=''", &[]);
    assert_eq!(b.pass(lb), Active);
    run(&b, "UPDATE sync_state SET mode='joining'", &[]);
    sync(&a, &b);
    let all = ["Cygne/Budget", "Cygne/Devis/Lot 1", "Cygne/Lectures"];
    assert_eq!((b.notes(), b.shows(lb).0), (all.map(String::from).to_vec(), Active));
    for _ in 0..2 {
        hear(&a, &b);
        assert_eq!((a.pass(la), b.pass(lb)), (Active, Active));
    }
    let files = ["Budget.md", "Devis/Lot 1.md", "Lectures.md"];
    assert_eq!((vault.files(), own.files()), (files.map(String::from).to_vec(), files.map(String::from).to_vec()));
    assert_eq!(a.notes(), all);
}

/// Nobody keeps the folder on the other side, where its notes are somewhere else.
#[test]
fn a_note_whose_file_is_here_stays_where_its_file_is() {
    let vault = Vault::new();
    let (a, b, [la, lb]) = by_a_folder(&vault, "Cygne", "Hublot");
    a.core.unlink_memo_folder(la).unwrap();
    a.settles();
    let before = vault.holds();
    sync(&a, &b);
    let all = ["Hublot/Budget", "Hublot/Devis/Lot 1"];
    assert_eq!((b.notes(), b.shows(lb)), (all.map(String::from).to_vec(), (Active, None)));
    assert_eq!(b.pass(lb), Active);
    assert!(vault.holds() == before, "no file is moved nor removed");
    sync(&a, &b);
    assert_eq!((a.notes(), unmet(&a), unmet(&b)), (all.map(String::from).to_vec(), vec![], vec![]));
    // Moved since by the user, it goes, and its file with it.
    let there = a.with(|c| c.query_row("SELECT id FROM projects WHERE name='Cygne'", [], |r| r.get(0))).unwrap();
    a.core.move_memo(a.note("Budget"), None, Some(there)).unwrap();
    sync(&a, &b);
    assert_eq!(b.pass(lb), Active);
    assert_eq!((b.notes()[0].as_str(), vault.files()), ("Cygne/Budget", vec!["Devis/Lot 1.md".to_string()]));
}

/// A device that is cut off before the end starts that again from the start.
#[test]
fn the_folders_are_settled_once_however_often_it_is_cut_off() {
    for n in 1..400 {
        let vault = Vault::new();
        let (a, b, [_, lb]) = by_a_folder(&vault, "Cygne", "Hublot");
        let own = b.with(|c| c.query_row("SELECT id FROM projects", [], |r| r.get(0))).unwrap();
        note_in(&b, "Plan", "Une ligne.", Some(own), None);
        run(&b, "UPDATE sync_state SET mode=''", &[]);
        assert_eq!(b.pass(lb), Active);
        run(&b, "UPDATE sync_state SET mode='joining'", &[]);
        let before = vault.holds();
        let went = killed_after(n, &b, || b.try_read(&a));
        if went.is_none() {
            assert_eq!(b.core.reconcile_link(lb, &Scope::All).unwrap().wrote, 0);
        }
        sync(&a, &b);
        sync(&a, &b);
        let all = ["Cygne/Budget", "Cygne/Devis/Lot 1", "Cygne/Plan"];
        assert_eq!((b.notes(), b.shows(lb).0), (all.map(String::from).to_vec(), PausedElsewhere), "{n}");
        assert!(vault.holds() == before, "{n}");
        assert_eq!((a.notes(), unmet(&a), unmet(&b)), (all.map(String::from).to_vec(), vec![], vec![]), "{n}");
        if went.is_some() {
            // Once more when the folder is left and its notes are not settled yet.
            assert_eq!(n, 5);
            return;
        }
    }
    unreachable!("never read whole");
}
