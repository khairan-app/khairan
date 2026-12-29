//! Which processes the `them` channel captures: the **root process** of each running watched
//! app. Process loopback (`PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE`) then takes the
//! sound of that process and of every process it started (Teams' `ms-teams_modulehost.exe` and
//! WebView2 helpers, a browser's tabs), so each app is captured once, from the top.
//!
//! A process belongs to a watched app when its executable name starts with one of the app's
//! prefixes (`watch.bundles`, case-insensitive), or when one of its ancestors does (a helper
//! with its own name). Its root is the first one whose parent is not of the same app.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use khairan_audio_common::calls::{ProcInfo, match_names, owner_by_ancestry};
use khairan_audio_common::protocol::WatchedApp;

/// A running process: its id, its parent's, and its executable's file name (`ms-teams.exe`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcEntry {
    pub pid: u32,
    pub ppid: u32,
    pub exe: String,
}

/// One process tree to capture.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CaptureTarget {
    pub app_id: String,
    pub app_name: String,
    /// The root process of the tree.
    pub pid: u32,
}

/// The process table as the shared call heuristics read it.
pub fn proc_table(procs: &[ProcEntry]) -> HashMap<u32, ProcInfo> {
    procs.iter().map(|p| (p.pid, ProcInfo { pid: p.pid, ppid: Some(p.ppid), names: vec![p.exe.clone()] })).collect()
}

/// The root processes of the watched apps that run, in the order of `apps`, then by process id.
/// System processes (ids 0 and 4) are never targets.
pub fn roots(procs: &[ProcEntry], apps: &[WatchedApp]) -> Vec<CaptureTarget> {
    let by_pid: HashMap<u32, &ProcEntry> = procs.iter().map(|p| (p.pid, p)).collect();
    let app_of = |p: &ProcEntry| match_names(std::slice::from_ref(&p.exe), apps);
    let mut out: Vec<(usize, CaptureTarget)> = Vec::new();
    for p in procs {
        if p.pid <= 4 {
            continue;
        }
        let Some(app) = app_of(p) else { continue };
        // A parent of the same app (an ended parent's id may be reused by another program,
        // which then does not match): the process is inside a tree already captured.
        let parent_same_app =
            p.ppid != p.pid && by_pid.get(&p.ppid).and_then(|parent| app_of(parent)).is_some_and(|parent_app| parent_app.id == app.id);
        if parent_same_app {
            continue;
        }
        let rank = apps.iter().position(|a| a.id == app.id).unwrap_or(usize::MAX);
        out.push((rank, CaptureTarget { app_id: app.id.clone(), app_name: app.name.clone(), pid: p.pid }));
    }
    out.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.pid.cmp(&b.1.pid)));
    out.into_iter().map(|(_, t)| t).collect()
}

/// The watched app an audio session's process belongs to (itself or an ancestor).
pub fn session_owner<'a>(pid: u32, table: &HashMap<u32, ProcInfo>, apps: &'a [WatchedApp]) -> Option<&'a WatchedApp> {
    owner_by_ancestry(pid, table, apps)
}

/// Is the process `pid` in the tree that starts at `root`: does the capture of `root` hold its sound?
pub fn in_tree(pid: u32, root: u32, table: &HashMap<u32, ProcInfo>) -> bool {
    let parent = |pid: &u32| table.get(pid).and_then(|p| p.ppid);
    // A reused id may close a loop: 16 levels at most, as for the owner of a session.
    std::iter::successors(Some(pid), parent).take(16).any(|p| p == root)
}

/// Does the process `pid` belong to a program other than the one whose tree starts at `root`? Not when nobody can
/// tell: a process that ended, or a WebView2 helper whose app did (Teams, Outlook and others all start them). Not this
/// process either: to keep what an output plays, it has a session there, as loud as all the others together.
pub fn another_program(pid: u32, root: u32, table: &HashMap<u32, ProcInfo>) -> bool {
    let parent = |p: &&ProcInfo| p.ppid.and_then(|parent| table.get(&parent));
    let first = std::iter::successors(table.get(&pid), parent).take(16).last();
    pid != std::process::id()
        && !in_tree(pid, root, table)
        && first.is_some_and(|p| !p.names.iter().any(|n| n.eq_ignore_ascii_case("msedgewebview2.exe")))
}

/// Wait before opening again a capture that failed or ended: an app whose capture ends at once
/// must not cause a tight reopen loop.
pub const RETRY_DELAY: Duration = Duration::from_secs(5);

/// The tries at opening a capture, [`RETRY_DELAY`] apart at least: one that ends after it lasted (a headset unplugged in the
/// middle of a call) is opened again at once, and one that ends as soon as it opens is not.
#[derive(Debug, Default)]
pub struct Tries(Option<Instant>);

impl Tries {
    /// Is it time to try? Yes counts as a try.
    pub fn due(&mut self, now: Instant) -> bool {
        let due = self.0.is_none_or(|last| now >= last + RETRY_DELAY);
        if due {
            self.0 = Some(now);
        }
        due
    }
}

/// What to change so that the open captures match the targets.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Plan {
    /// Root processes captured that are no longer targets (the app quit, or is not watched).
    pub close: Vec<u32>,
    /// Targets not captured whose retry delay has passed.
    pub open: Vec<CaptureTarget>,
}

/// The plan for the captures `open` (root process ids) at `now`. `retry_at` holds the time
/// before which a target is not tried again.
pub fn plan(open: &[u32], targets: &[CaptureTarget], retry_at: &HashMap<u32, Instant>, now: Instant) -> Plan {
    Plan {
        close: open.iter().copied().filter(|pid| !targets.iter().any(|t| t.pid == *pid)).collect(),
        open: targets.iter().filter(|t| !open.contains(&t.pid) && retry_at.get(&t.pid).is_none_or(|at| now >= *at)).cloned().collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(pid: u32, ppid: u32, exe: &str) -> ProcEntry {
        ProcEntry { pid, ppid, exe: exe.into() }
    }

    fn apps() -> Vec<WatchedApp> {
        vec![
            WatchedApp::new("teams", "Microsoft Teams", &["ms-teams", "teams.exe"]),
            WatchedApp::new("slack", "Slack", &["slack.exe"]),
            WatchedApp::new("browser", "Navigateur", &["chrome.exe", "msedge.exe"]),
        ]
    }

    #[test]
    fn each_running_app_is_captured_once_from_its_root_process() {
        let procs = [
            p(4, 0, "System"),
            p(900, 1, "explorer.exe"),
            p(1200, 900, "ms-teams.exe"),
            // Teams' call process and its WebView2 helpers belong to the tree of ms-teams.exe.
            p(1210, 1200, "ms-teams_modulehost.exe"),
            p(1220, 1200, "msedgewebview2.exe"),
            p(1300, 900, "slack.exe"),
            p(1301, 1300, "slack.exe"),
            p(1302, 1300, "slack.exe"),
            p(1400, 900, "chrome.exe"),
            p(1401, 1400, "chrome.exe"),
            p(1500, 900, "notepad.exe"),
        ];
        let ids: Vec<(String, u32)> = roots(&procs, &apps()).into_iter().map(|t| (t.app_id, t.pid)).collect();
        assert_eq!(ids, [("teams".into(), 1200), ("slack".into(), 1300), ("browser".into(), 1400)]);
    }

    #[test]
    fn a_reused_parent_id_or_two_instances_give_two_roots() {
        let procs = [
            // The parent that started this Slack ended, and its id went to another program.
            p(70, 1, "svchost.exe"),
            p(2000, 70, "slack.exe"),
            // Two separate instances (two users' sessions, a second profile).
            p(3000, 900, "chrome.exe"),
            p(3100, 901, "chrome.exe"),
            // A process whose parent is itself (seen with id reuse) is a root, not a loop.
            p(4000, 4000, "teams.exe"),
        ];
        let ids: Vec<(String, u32)> = roots(&procs, &apps()).into_iter().map(|t| (t.app_id, t.pid)).collect();
        assert_eq!(ids, [("teams".into(), 4000), ("slack".into(), 2000), ("browser".into(), 3000), ("browser".into(), 3100)]);
        assert!(roots(&procs, &[]).is_empty(), "no watched app: nothing to capture");
    }

    #[test]
    fn an_audio_session_belongs_to_the_app_of_its_process_or_ancestor() {
        let procs = [p(1200, 900, "ms-teams.exe"), p(1220, 1200, "msedgewebview2.exe"), p(1500, 900, "spotify.exe")];
        let table = proc_table(&procs);
        let apps = apps();
        assert_eq!(session_owner(1220, &table, &apps).map(|a| a.id.as_str()), Some("teams"));
        assert_eq!(session_owner(1200, &table, &apps).map(|a| a.id.as_str()), Some("teams"));
        assert_eq!(session_owner(1500, &table, &apps), None);
        assert_eq!(session_owner(9999, &table, &apps), None, "a process that ended");
    }

    /// Two instances of a browser, and a call in the second one: the first one's capture is silent
    /// because it has nothing to deliver.
    #[test]
    fn a_process_is_anothers_only_when_its_program_is_known() {
        let procs = [
            p(900, 1, "explorer.exe"),
            p(1200, 900, "ms-teams.exe"),
            p(1220, 1200, "msedgewebview2.exe"),
            p(1300, 900, "spotify.exe"),
            // Outlook's WebView2, then one whose app is gone.
            p(1400, 900, "olk.exe"),
            p(1410, 1400, "msedgewebview2.exe"),
            p(1500, 1499, "msedgewebview2.exe"),
            p(1510, 1500, "msedgewebview2.exe"),
            p(std::process::id(), 900, "khairan-audio.exe"),
        ];
        let table = proc_table(&procs);
        let others = |pid| another_program(pid, 1200, &table);
        assert!(others(1300) && others(1410));
        assert!(!others(1200) && !others(1220), "the app itself and its helper");
        assert!(!others(1500) && !others(1510), "it may be the app's");
        assert!(!others(9999), "a process that ended");
        assert!(!others(std::process::id()), "this one, that listens to what the output plays");
    }

    #[test]
    fn a_session_is_in_the_tree_of_its_own_instance() {
        let procs = [
            p(3000, 900, "chrome.exe"),
            p(3001, 3000, "chrome.exe"),
            p(3100, 901, "chrome.exe"),
            p(3101, 3100, "chrome.exe"),
            p(3102, 3101, "chrome.exe"),
            p(4000, 4000, "teams.exe"),
        ];
        let table = proc_table(&procs);
        assert!(in_tree(3102, 3100, &table) && in_tree(3100, 3100, &table));
        assert!(!in_tree(3102, 3000, &table));
        assert!(!in_tree(4000, 3000, &table), "a process whose parent is itself");
        assert!(!in_tree(9999, 3000, &table), "a process that ended");
    }

    fn target(app: &str, pid: u32) -> CaptureTarget {
        CaptureTarget { app_id: app.into(), app_name: app.into(), pid }
    }

    #[test]
    fn the_plan_opens_new_targets_closes_stale_ones_and_respects_retry_delays() {
        let now = Instant::now();
        let targets = [target("teams", 10), target("slack", 20), target("slack", 30)];
        // Teams is open, Slack 20 failed a second ago, Zoom (40) quit.
        let retry_at: HashMap<u32, Instant> = [(20, now + RETRY_DELAY - Duration::from_secs(1))].into_iter().collect();
        let p = plan(&[10, 40], &targets, &retry_at, now);
        assert_eq!(p.close, [40]);
        assert_eq!(p.open, [target("slack", 30)]);
        // Once the delay has passed, Slack 20 is tried again; healthy captures are left alone.
        let p = plan(&[10, 30], &targets, &retry_at, now + RETRY_DELAY);
        assert_eq!(p, Plan { close: vec![], open: vec![target("slack", 20)] });
        // Nothing to capture: everything open is closed.
        assert_eq!(plan(&[10], &[], &HashMap::new(), now).close, [10]);
    }

    /// The headset is unplugged in the middle of a call: what the others say meanwhile is lost.
    #[test]
    fn a_capture_that_lasted_is_opened_again_at_once() {
        let start = Instant::now();
        let mut tries = Tries::default();
        assert!(tries.due(start));
        let unplugged = start + Duration::from_secs(600);
        assert!(tries.due(unplugged));
        // One that ends as soon as it opens, or cannot be opened.
        assert!(!tries.due(unplugged + Duration::from_secs(1)));
        assert!(!tries.due(unplugged + RETRY_DELAY - Duration::from_millis(1)));
        assert!(tries.due(unplugged + RETRY_DELAY));
        assert!(!tries.due(unplugged + RETRY_DELAY + Duration::from_secs(1)));
    }
}
