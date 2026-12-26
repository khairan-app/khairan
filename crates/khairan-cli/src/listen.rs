//! `steno listen`: state, start and stop of listening, asked of the running app.
//!
//! The CLI never launches the app: it runs the installed executable with `--start` / `--stop` and
//! `--if-running`; the second instance hands the action over to the running app (single instance)
//! and exits, or, when no app runs, exits with code 3 without opening anything.
//! The database is only read (heartbeat and live meeting), never written.

use anyhow::{Result, bail};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use khairan_core::model::{ListenState, Project, ProjectSummary};

/// What the caller asks of the app.
pub(crate) enum Want {
    Start { title: Option<String>, project_id: Option<i64> },
    Stop,
}

/// Given to the app with the action: a launch that finds no running app exits with
/// [`APP_NOT_RUNNING`] instead of becoming the app (and starting to listen).
const IF_RUNNING: &str = "--if-running";

/// Exit code of the app launched with `--if-running` when no app was running (the app's
/// `EXIT_NOT_RUNNING`, `docs/contracts.md` §8).
const APP_NOT_RUNNING: i32 = 3;

/// The answer when the app is not running.
const NOT_OPEN: &str = "Khairan n'est pas ouvert : ouvrez-le pour démarrer ou arrêter l'écoute.";

/// Arguments handed to the app, always with `--if-running`. The title is one argument (`--title=<title>`), so that a title
/// that looks like a flag or a path is never read as one.
pub(crate) fn app_args(want: &Want) -> Vec<String> {
    match want {
        Want::Stop => vec!["--stop".to_string(), IF_RUNNING.to_string()],
        Want::Start { title, project_id } => {
            let mut args = vec!["--start".to_string(), IF_RUNNING.to_string()];
            if let Some(title) = title {
                args.push(format!("--title={title}"));
            }
            if let Some(id) = project_id {
                args.push(format!("--project={id}"));
            }
            args
        }
    }
}

/// The project named `name` (trimmed, case-insensitive) among `projects`: none, or one, and an
/// error when several have that name, so that the meeting never lands silently in the wrong one
/// (a public project rather than the confidential one of the same name). Shared with
/// `steno import --project`.
pub(crate) fn project_by_name<'a>(projects: impl IntoIterator<Item = &'a Project>, name: &str) -> Result<Option<i64>> {
    let name = name.trim();
    let wanted = name.to_lowercase();
    let mut found = projects.into_iter().filter(|p| p.name.trim().to_lowercase() == wanted);
    match (found.next(), found.next()) {
        (Some(p), None) => Ok(Some(p.id)),
        (Some(_), Some(_)) => bail!("plusieurs projets s'appellent « {name} » : précisez son identifiant"),
        (None, _) => Ok(None),
    }
}

/// A project given by id or by name among the non-archived ones: an integer that is the id of
/// one of them wins, else the only one whose name equals `arg` (trimmed, case-insensitive);
/// several with that name are refused.
pub(crate) fn resolve_project(projects: &[ProjectSummary], arg: &str) -> Result<i64> {
    let arg = arg.trim();
    if let Ok(id) = arg.parse::<i64>()
        && projects.iter().any(|p| p.project.id == id)
    {
        return Ok(id);
    }
    match project_by_name(projects.iter().map(|p| &p.project), arg)? {
        Some(id) => Ok(id),
        None => bail!("projet introuvable ou archivé : {arg}"),
    }
}

/// Inverse of the app's `shortcuts::quote`: `'a b'` → `a b`, `'it'\''s'` → `it's`.
pub(crate) fn unquote(command: &str) -> String {
    match command.strip_prefix('\'').and_then(|c| c.strip_suffix('\'')) {
        Some(inner) => inner.replace(r"'\''", "'"),
        None => command.to_string(),
    }
}

/// The app's executable: the one it recorded, else the usual install places, else the `PATH`.
pub(crate) fn find_app(recorded: Option<&str>) -> Option<PathBuf> {
    if let Some(path) = recorded.map(unquote).map(PathBuf::from)
        && path.is_file()
    {
        return Some(path);
    }
    let mut candidates = Vec::new();
    if cfg!(target_os = "macos") {
        candidates.push(PathBuf::from("/Applications/Khairan.app/Contents/MacOS/khairan-app"));
        if let Some(home) = std::env::var_os("HOME") {
            candidates.push(PathBuf::from(&home).join("Applications/Khairan.app/Contents/MacOS/khairan-app"));
        }
        candidates.push(PathBuf::from("/Applications/Steno.app/Contents/MacOS/steno-app"));
        if let Some(home) = std::env::var_os("HOME") {
            candidates.push(PathBuf::from(home).join("Applications/Steno.app/Contents/MacOS/steno-app"));
        }
    }
    candidates
        .into_iter()
        .find(|p| p.is_file())
        .or_else(|| khairan_core::paths::resolve_program("khairan-app").ok())
        // Installed before the rename (Sténo 1.x).
        .or_else(|| khairan_core::paths::resolve_program("steno-app").ok())
}

/// How long to wait for the app, and how often to look.
pub(crate) struct Wait {
    pub timeout: Duration,
    pub poll: Duration,
}

impl Wait {
    pub(crate) const APP: Wait = Wait { timeout: Duration::from_secs(15), poll: Duration::from_millis(200) };
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    Done,
    AlreadyThere,
}

/// Asks the app to start or stop listening and waits for it to do so.
pub(crate) fn switch(
    want: &Want,
    state: &mut dyn FnMut() -> Result<ListenState>,
    launch: &mut dyn FnMut(&[String], Instant) -> Result<()>,
    wait: &Wait,
) -> Result<Outcome> {
    let starting = matches!(want, Want::Start { .. });
    let reached = |s: &ListenState| s.listening == starting;
    let first = state()?;
    if !first.app_running {
        bail!(NOT_OPEN);
    }
    if reached(&first) {
        return Ok(Outcome::AlreadyThere);
    }
    // One budget for the launch and the wait together.
    let deadline = Instant::now() + wait.timeout;
    launch(&app_args(want), deadline)?;
    loop {
        if reached(&state()?) {
            return Ok(Outcome::Done);
        }
        if Instant::now() >= deadline {
            if starting {
                bail!("Khairan n'a pas démarré l'écoute (voir sa notification).");
            }
            bail!("Khairan n'a pas arrêté l'écoute (voir sa notification).");
        }
        std::thread::sleep(wait.poll);
    }
}

/// Runs the app with `args` and waits for it to exit (the second instance hands over and exits),
/// at most until `deadline`. With `--if-running`, a launch that finds no running app exits with
/// [`APP_NOT_RUNNING`]: the app is not open (`app_running` also counts `steno serve` or
/// `steno daemon`, which hold the heartbeat). One that does not exit is killed rather than left
/// running (a hand-off that hangs).
pub(crate) fn launch_app(app: &std::path::Path, args: &[String], deadline: Instant, poll: Duration) -> Result<()> {
    let mut child = khairan_core::paths::command(app)
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| anyhow::anyhow!("impossible de lancer l'application Khairan ({}) : {e}", app.display()))?;
    loop {
        match child.try_wait()? {
            Some(status) if status.success() => return Ok(()),
            Some(status) if status.code() == Some(APP_NOT_RUNNING) => bail!(NOT_OPEN),
            Some(status) => bail!("l'application Khairan a refusé la demande ({status})"),
            None if Instant::now() >= deadline => {
                // Killed, then reaped; both may fail if it just exited.
                let _ = child.kill();
                let _ = child.wait();
                bail!("Khairan n'a pas pris la demande en compte.");
            }
            None => std::thread::sleep(poll),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use khairan_core::model::Project;

    /// Soon over, for what never happens.
    const WAIT: Wait = Wait { timeout: Duration::from_millis(50), poll: Duration::from_millis(5) };
    /// For what happens after a few polls, however slow the machine is.
    const LONG: Wait = Wait { timeout: Duration::from_secs(30), ..WAIT };

    fn st(listening: bool, app_running: bool) -> ListenState {
        ListenState { listening, app_running }
    }

    fn title_start() -> Want {
        Want::Start { title: Some("Revue Nova".into()), project_id: Some(7) }
    }

    #[test]
    fn start_refuses_without_the_app() {
        let mut calls = 0;
        let r = switch(
            &title_start(),
            &mut || Ok(st(false, false)),
            &mut |_, _| {
                calls += 1;
                Ok(())
            },
            &WAIT,
        );
        assert!(r.unwrap_err().to_string().contains("pas ouvert"));
        assert_eq!(calls, 0);
    }

    #[test]
    fn start_when_already_listening_does_nothing() {
        let mut calls = 0;
        let r = switch(
            &title_start(),
            &mut || Ok(st(true, true)),
            &mut |_, _| {
                calls += 1;
                Ok(())
            },
            &WAIT,
        )
        .unwrap();
        assert_eq!(r, Outcome::AlreadyThere);
        assert_eq!(calls, 0);
    }

    #[test]
    fn stop_when_idle_does_nothing() {
        let mut calls = 0;
        let r = switch(
            &Want::Stop,
            &mut || Ok(st(false, true)),
            &mut |_, _| {
                calls += 1;
                Ok(())
            },
            &WAIT,
        )
        .unwrap();
        assert_eq!(r, Outcome::AlreadyThere);
        assert_eq!(calls, 0);
    }

    #[test]
    fn start_passes_the_title_and_waits() {
        let launched = std::cell::RefCell::new(Vec::<Vec<String>>::new());
        let polls = std::cell::Cell::new(0);
        let r = switch(
            &title_start(),
            &mut || {
                polls.set(polls.get() + 1);
                // Idle at first, listening a few polls after the launch.
                Ok(st(!launched.borrow().is_empty() && polls.get() > 3, true))
            },
            &mut |a, _| {
                launched.borrow_mut().push(a.to_vec());
                Ok(())
            },
            &LONG,
        )
        .unwrap();
        assert_eq!(r, Outcome::Done);
        assert_eq!(
            *launched.borrow(),
            vec![vec!["--start".to_string(), "--if-running".into(), "--title=Revue Nova".into(), "--project=7".into()]]
        );
    }

    #[test]
    fn a_title_that_looks_like_a_flag_stays_one_argument() {
        let want = Want::Start { title: Some("--stop".into()), project_id: None };
        assert_eq!(app_args(&want), vec!["--start", "--if-running", "--title=--stop"]);
        assert_eq!(app_args(&Want::Stop), vec!["--stop", "--if-running"]);
    }

    fn summary(id: i64, name: &str) -> ProjectSummary {
        let project: Project = serde_json::from_value(serde_json::json!({
            "id": id, "name": name, "context": "", "template": null, "archived": false, "created_at": "2026-01-01T00:00:00+01:00"
        }))
        .unwrap();
        ProjectSummary { project, meeting_count: 0, open_actions: 0, last_meeting_at: None, next_meeting_at: None }
    }

    #[test]
    fn resolve_project_by_id_or_name() {
        let projects = [summary(7, "Cygne"), summary(42, "Nova"), summary(9, "42")];
        assert_eq!(resolve_project(&projects, "7").unwrap(), 7);
        assert_eq!(resolve_project(&projects, "nova").unwrap(), 42);
        assert_eq!(resolve_project(&projects, " Cygne ").unwrap(), 7);
        assert_eq!(resolve_project(&projects, "42").unwrap(), 42);
        assert!(resolve_project(&projects, "Atlas").unwrap_err().to_string().contains("projet introuvable ou archivé"));
        // A number that is not an id falls back to a name.
        assert_eq!(resolve_project(&[summary(1, "42")], "42").unwrap(), 1);
    }

    #[test]
    fn an_ambiguous_project_name_is_refused() {
        let projects = [summary(3, "Nova"), summary(5, " nova "), summary(8, "Cygne")];
        let err = resolve_project(&projects, "NOVA").unwrap_err().to_string();
        assert!(err.contains("plusieurs projets s'appellent « NOVA »"), "{err}");
        // The id still wins, and a name used once is still found.
        assert_eq!(resolve_project(&projects, "5").unwrap(), 5);
        assert_eq!(resolve_project(&projects, "cygne").unwrap(), 8);
        assert_eq!(project_by_name(projects.iter().map(|p| &p.project), "Atlas").unwrap(), None);
    }

    #[test]
    fn start_times_out_when_nothing_changes() {
        let r = switch(&title_start(), &mut || Ok(st(false, true)), &mut |_, _| Ok(()), &WAIT);
        assert!(r.unwrap_err().to_string().contains("n'a pas démarré"));
        let r = switch(&Want::Stop, &mut || Ok(st(true, true)), &mut |_, _| Ok(()), &WAIT);
        assert!(r.unwrap_err().to_string().contains("n'a pas arrêté"));
    }

    #[cfg(unix)]
    #[test]
    fn a_launch_that_never_exits_is_killed_within_the_budget() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let app = dir.path().join("khairan-app");
        std::fs::write(&app, "#!/bin/sh\nexec sleep 30\n").unwrap();
        std::fs::set_permissions(&app, std::fs::Permissions::from_mode(0o755)).unwrap();
        let started = Instant::now();
        let r = launch_app(&app, &["--start".to_string()], started + Duration::from_millis(200), Duration::from_millis(5));
        assert!(r.unwrap_err().to_string().contains("pas pris la demande"));
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[cfg(unix)]
    #[test]
    fn a_launch_that_finds_no_app_means_not_open() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let app = dir.path().join("khairan-app");
        std::fs::write(&app, "#!/bin/sh\nexit 3\n").unwrap();
        std::fs::set_permissions(&app, std::fs::Permissions::from_mode(0o755)).unwrap();
        let r = launch_app(&app, &app_args(&Want::Stop), Instant::now() + Duration::from_secs(5), Duration::from_millis(5));
        assert_eq!(r.unwrap_err().to_string(), NOT_OPEN);
    }

    #[cfg(unix)]
    #[test]
    fn a_launch_that_fails_is_an_error() {
        let r = launch_app(std::path::Path::new("/usr/bin/false"), &[], Instant::now() + Duration::from_secs(5), Duration::from_millis(5));
        assert!(r.unwrap_err().to_string().contains("refusé"));
    }

    #[test]
    fn unquote_reverses_the_app_quoting() {
        assert_eq!(unquote("'/opt/My Apps/khairan-app'"), "/opt/My Apps/khairan-app");
        assert_eq!(unquote(r"'/x/it'\''s/khairan-app'"), "/x/it's/khairan-app");
        assert_eq!(unquote("/usr/bin/khairan-app"), "/usr/bin/khairan-app");
    }
}
