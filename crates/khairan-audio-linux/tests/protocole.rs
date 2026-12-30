//! Test fonctionnel du binaire en mode protocole (sans modèle) : messages de démarrage, erreurs
//! de commande, permissions, périphériques, calendrier et arrêt propre. Fonctionne avec ou sans
//! serveur son (sans serveur, les listes de périphériques sont vides).
#![cfg(test)]
#![cfg(target_os = "linux")]

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, ExitStatus, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use serde_json::Value;

fn next_of(rx: &mpsc::Receiver<Value>, ty: &str, timeout: Duration) -> Value {
    let deadline = Instant::now() + timeout;
    while let Some(left) = deadline.checked_duration_since(Instant::now()) {
        match rx.recv_timeout(left) {
            Ok(v) if v["type"] == ty => return v,
            Ok(_) => continue,
            Err(_) => break,
        }
    }
    panic!("message « {ty} » non reçu");
}

#[test]
fn protocole_de_bout_en_bout() {
    let home = tempfile::tempdir().unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_khairan-audio-linux"))
        .env("KHAIRAN_HOME", home.path())
        .env("HOME", home.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let stdout = child.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            let v: Value = serde_json::from_str(&line).expect("ligne JSON valide");
            if tx.send(v).is_err() {
                break;
            }
        }
    });
    let mut stdin = child.stdin.take().unwrap();
    let mut send = |s: &str| {
        stdin.write_all(s.as_bytes()).unwrap();
        stdin.write_all(b"\n").unwrap();
        stdin.flush().unwrap();
    };

    let ready = next_of(&rx, "ready", Duration::from_secs(10));
    assert_eq!(ready["asr"], "parakeet-tdt-v3");
    let perms = next_of(&rx, "permissions", Duration::from_secs(5));
    for k in ["microphone", "system_audio", "accessibility", "calendar"] {
        assert!(["granted", "denied", "unknown"].contains(&perms[k].as_str().unwrap()), "{k}");
    }
    let devices = next_of(&rx, "devices", Duration::from_secs(5));
    assert!(devices["inputs"].is_array() && devices["outputs"].is_array());

    send("pas du json");
    assert_eq!(next_of(&rx, "error", Duration::from_secs(5))["code"], "bad_command");
    send(r#"{"cmd":"aside","on":"oui"}"#);
    let e = next_of(&rx, "error", Duration::from_secs(5));
    assert_eq!(e["message"], "Commande \"aside\" : champ \"on\" absent ou invalide.");

    send(r#"{"cmd":"watch","apps":[{"id":"slack","name":"Slack","bundles":["slack"]}]}"#);
    send(r#"{"cmd":"stop"}"#);
    assert_eq!(next_of(&rx, "state", Duration::from_secs(5))["state"], "stopped");
    send(r#"{"cmd":"request_permission","kind":"microphone"}"#);
    next_of(&rx, "permissions", Duration::from_secs(5));
    send(r#"{"cmd":"devices"}"#);
    next_of(&rx, "devices", Duration::from_secs(5));
    // Calendrier : aucune source dans ce dossier personnel vide.
    send(r#"{"cmd":"calendar_events","from":"2026-11-27T08:00:00+01:00","to":"2026-12-04T08:00:00+01:00"}"#);
    assert_eq!(next_of(&rx, "calendar", Duration::from_secs(5))["events"], serde_json::json!([]));
    // Diarisation d'un fichier absent : erreur claire, pas de plantage.
    send(&format!(r#"{{"cmd":"diarize","meeting_id":"m","audio_dir":"{}"}}"#, home.path().display()));
    let e = next_of(&rx, "error", Duration::from_secs(5));
    assert!(e["message"].as_str().unwrap().contains("Fichier audio introuvable"));
    assert_eq!(e["code"], "diarize_failed");
    // Retranscription in a language the final model does not know: its own failure code.
    send(&format!(
        r#"{{"cmd":"retranscribe","meeting_id":"m","audio_dir":"{}","language":"xx","vocabulary":[],"items":[]}}"#,
        home.path().display()
    ));
    assert_eq!(next_of(&rx, "error", Duration::from_secs(5))["code"], "retranscribe_failed");

    send(r#"{"cmd":"shutdown"}"#);
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(st) = child.try_wait().unwrap() {
            assert!(st.success());
            break;
        }
        assert!(Instant::now() < deadline, "le sidecar ne s'arrête pas");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// A sidecar in protocol mode in an empty home folder, models never downloaded: its stdin and
/// its JSON messages, once `ready`, `permissions` and `devices` are received.
struct Sidecar {
    child: Child,
    stdin: Option<ChildStdin>,
    rx: mpsc::Receiver<Value>,
    _home: tempfile::TempDir,
}

impl Sidecar {
    fn start() -> Sidecar {
        Sidecar::start_with(&[])
    }

    fn start_with(env: &[(&str, &str)]) -> Sidecar {
        let home = tempfile::tempdir().unwrap();
        let mut child = Command::new(env!("CARGO_BIN_EXE_khairan-audio-linux"))
            .envs(env.iter().copied())
            .env("KHAIRAN_HOME", home.path())
            .env("HOME", home.path())
            .env("KHAIRAN_MODELS_OFFLINE", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let stdout = child.stdout.take().unwrap();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                let v: Value = serde_json::from_str(&line).expect("valid JSON line");
                if tx.send(v).is_err() {
                    break;
                }
            }
        });
        let stdin = child.stdin.take();
        for ty in ["ready", "permissions", "devices"] {
            next_of(&rx, ty, Duration::from_secs(10));
        }
        Sidecar { child, stdin, rx, _home: home }
    }

    fn send(&mut self, line: &str) {
        let stdin = self.stdin.as_mut().unwrap();
        stdin.write_all(line.as_bytes()).unwrap();
        stdin.write_all(b"\n").unwrap();
        stdin.flush().unwrap();
    }

    /// Exit status, failing the test when the process is still running after `timeout`.
    fn exit_within(&mut self, timeout: Duration) -> ExitStatus {
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(st) = self.child.try_wait().unwrap() {
                return st;
            }
            if Instant::now() >= deadline {
                let _ = self.child.kill();
                panic!("the sidecar is still running after {timeout:?}");
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

/// The core crashed or was killed: its end of the pipe closes, and the sidecar must not outlive
/// it (an orphan process holding the microphone).
#[test]
fn the_end_of_stdin_stops_the_sidecar() {
    let mut s = Sidecar::start();
    drop(s.stdin.take());
    assert_eq!(s.exit_within(Duration::from_secs(10)).code(), Some(0));
}

#[test]
fn sigterm_stops_the_sidecar_cleanly() {
    let mut s = Sidecar::start();
    let killed = Command::new("kill").args(["-TERM", &s.child.id().to_string()]).status().unwrap();
    assert!(killed.success());
    // Exit code 0: the handler asked the controller to stop, the signal did not kill the process.
    assert_eq!(s.exit_within(Duration::from_secs(10)).code(), Some(0));
}

/// `listening` acknowledges `start`, and `stopped` comes once the session is drained: the core
/// relies on no segment of the session following it. Works without a sound server and without
/// network access (`KHAIRAN_MODELS_OFFLINE`).
#[test]
fn start_then_stop_reports_listening_then_stopped() {
    let mut s = Sidecar::start();
    s.send(r#"{"cmd":"start","room":true,"silence_ms":800,"keep_audio":false,"vocabulary":[]}"#);
    assert_eq!(next_of(&s.rx, "state", Duration::from_secs(10))["state"], "listening");
    s.send(r#"{"cmd":"stop"}"#);
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let left = deadline.checked_duration_since(Instant::now()).expect("« stopped » not received");
        let v = s.rx.recv_timeout(left).expect("« stopped » not received");
        if v["type"] == "state" {
            assert_eq!(v["state"], "stopped");
            break;
        }
    }
    // Nothing of the session after `stopped`.
    std::thread::sleep(Duration::from_millis(300));
    while let Ok(v) = s.rx.try_recv() {
        assert_ne!(v["type"], "segment", "a segment followed « stopped »: {v}");
    }
    s.send(r#"{"cmd":"shutdown"}"#);
    assert!(s.exit_within(Duration::from_secs(10)).success());
}

/// A microphone that cannot be opened fails the wake word test with the test's own code, so the
/// core ends the test without marking the capture as failed (docs/contracts.md §2). The sound
/// server is unreachable on purpose, whatever the machine running the test has.
#[test]
fn a_wake_test_without_microphone_reports_wake_test_failed() {
    let mut s = Sidecar::start_with(&[("PULSE_SERVER", "unix:/nonexistent/steno-test")]);
    s.send(r#"{"cmd":"wake_test","seconds":1}"#);
    let e = next_of(&s.rx, "error", Duration::from_secs(20));
    assert_eq!(e["code"], "wake_test_failed", "{e}");
    assert_eq!(e["recoverable"], true);
    assert!(e["message"].as_str().unwrap().starts_with("Micro indisponible pour le test"), "{e}");
    s.send(r#"{"cmd":"shutdown"}"#);
    assert!(s.exit_within(Duration::from_secs(10)).success());
}

/// Writes a program that can be started at once. Another process writes it: the child of a test running beside this one
/// holds a copy of every file open here until its program runs, and Linux refuses to start a file that somebody may still
/// write to (`Text file busy`).
fn write_program(path: &Path, text: &str) {
    let mut sh = Command::new("/bin/sh").args(["-c", "cat > \"$0\" && chmod 755 \"$0\""]).arg(path).stdin(Stdio::piped()).spawn().unwrap();
    sh.stdin.take().unwrap().write_all(text.as_bytes()).unwrap();
    assert!(sh.wait().unwrap().success(), "{}", path.display());
}

/// A stand-in for `gnome-session-inhibit`, first on the sidecar's `PATH`: it writes when it is asked, and when what it
/// holds is given back, that is when the command it was given ends. The sidecar kills the tool to give it back: the command
/// runs apart, to write it all the same.
struct FakeDesktop {
    dir: tempfile::TempDir,
    path: String,
}

impl FakeDesktop {
    fn new(script: &str) -> FakeDesktop {
        let dir = tempfile::tempdir().unwrap();
        let tool = dir.path().join("gnome-session-inhibit");
        write_program(&tool, &format!("#!/bin/sh\nlog='{}'\n{script}\n", dir.path().join("log").display()));
        let path = format!("{}:{}", dir.path().display(), std::env::var("PATH").unwrap());
        FakeDesktop { dir, path }
    }

    /// Grants what is asked.
    fn granting() -> FakeDesktop {
        FakeDesktop::new(
            // `asked` comes from the part that outlives the tool: once it is read, a kill cannot lose `released`.
            r#"all="$*"
while [ "$1" != cat ]; do shift; done
( echo "asked $all" >> "$log"; "$@"; echo released >> "$log" ) &
wait"#,
        )
    }

    fn sidecar(&self) -> Sidecar {
        Sidecar::start_with(&[("PATH", &self.path), ("XDG_CURRENT_DESKTOP", "ubuntu:GNOME")])
    }

    fn log(&self) -> Vec<String> {
        std::fs::read_to_string(self.dir.path().join("log")).unwrap_or_default().lines().map(str::to_string).collect()
    }

    /// Waits until the log holds `asked` requests and `released` releases.
    fn wait_for(&self, asked: usize, released: usize) {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let log = self.log();
            let count = |start: &str| log.iter().filter(|l| l.starts_with(start)).count();
            if (count("asked"), count("released")) == (asked, released) {
                return;
            }
            assert!(Instant::now() < deadline, "expected {asked} asked and {released} released: {log:?}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

const START_IN_A_ROOM: &str = r#"{"cmd":"start","room":true,"silence_ms":800,"keep_audio":false,"vocabulary":[]}"#;

#[test]
fn the_computer_is_kept_awake_while_listening_and_not_otherwise() {
    let desktop = FakeDesktop::granting();
    let mut s = desktop.sidecar();
    assert!(desktop.log().is_empty(), "asked before listening");

    s.send(START_IN_A_ROOM);
    desktop.wait_for(1, 0);
    let asked = &desktop.log()[0];
    assert!(asked.contains("--inhibit suspend "), "{asked}");
    assert!(!asked.contains("--inhibit idle"), "the screen may go off: {asked}");

    s.send(r#"{"cmd":"pause"}"#);
    desktop.wait_for(1, 1);
    s.send(r#"{"cmd":"resume"}"#);
    desktop.wait_for(2, 1);
    s.send(r#"{"cmd":"stop"}"#);
    desktop.wait_for(2, 2);
}

/// A new request might be refused, and leave nothing held.
#[test]
fn a_resume_while_listening_keeps_the_request() {
    let desktop = FakeDesktop::granting();
    let mut s = desktop.sidecar();
    s.send(START_IN_A_ROOM);
    assert_eq!(next_of(&s.rx, "state", Duration::from_secs(5))["state"], "listening");
    desktop.wait_for(1, 0);
    s.send(r#"{"cmd":"resume"}"#);
    assert_eq!(next_of(&s.rx, "state", Duration::from_secs(5))["state"], "listening");
    // Long enough for a second request to be written.
    std::thread::sleep(Duration::from_millis(500));
    desktop.wait_for(1, 0);
}

/// A crash runs none of the sidecar's code: the request is given back all the same.
#[test]
fn a_killed_sidecar_keeps_nothing_awake() {
    let desktop = FakeDesktop::granting();
    let mut s = desktop.sidecar();
    s.send(START_IN_A_ROOM);
    desktop.wait_for(1, 0);
    s.child.kill().unwrap();
    desktop.wait_for(1, 1);
}

#[test]
fn a_desktop_that_refuses_or_does_not_answer_holds_nothing_up() {
    for script in ["echo refused >&2; exit 1", "sleep 30"] {
        let desktop = FakeDesktop::new(script);
        let mut s = desktop.sidecar();
        s.send(START_IN_A_ROOM);
        assert_eq!(next_of(&s.rx, "state", Duration::from_secs(5))["state"], "listening");
        s.send(r#"{"cmd":"pause"}"#);
        assert_eq!(next_of(&s.rx, "state", Duration::from_secs(5))["state"], "paused");
        s.send(r#"{"cmd":"stop"}"#);
        assert_eq!(next_of(&s.rx, "state", Duration::from_secs(10))["state"], "stopped");
    }
}

#[test]
fn options_de_la_ligne_de_commande() {
    let out = Command::new(env!("CARGO_BIN_EXE_khairan-audio-linux")).arg("--version").output().unwrap();
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), env!("CARGO_PKG_VERSION"));
    let out = Command::new(env!("CARGO_BIN_EXE_khairan-audio-linux")).arg("--help").output().unwrap();
    assert!(String::from_utf8_lossy(&out.stdout).contains("--prefetch-models"));
    let out = Command::new(env!("CARGO_BIN_EXE_khairan-audio-linux")).arg("--inconnu").output().unwrap();
    assert_eq!(out.status.code(), Some(64));
    let out = Command::new(env!("CARGO_BIN_EXE_khairan-audio-linux")).args(["--list-audio-processes", "--apps", "fax"]).output().unwrap();
    assert_eq!(out.status.code(), Some(64));
}
