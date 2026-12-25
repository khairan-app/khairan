//! The sync between the user's devices as it runs: real processes, each with a data folder of its own,
//! that meet at this computer's address on its network. What one process alone shows is tested in the core
//! (`device_sync::service::tests`).
#![cfg(test)]

use base64::Engine as _;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};
use tempfile::TempDir;

const TOKEN: &str = "device-sync-tests-0123456789abcdef01";
/// Longer than anything takes on a busy computer: only what is broken lasts that long.
const LONG: Duration = Duration::from_secs(60);

/// A computer where Khairan is open.
struct Khairan {
    /// Goes with it.
    #[cfg_attr(not(unix), expect(dead_code, reason = "read when Khairan is opened again, which this test only does on Unix"))]
    dir: TempDir,
    process: Child,
    port: u16,
}

impl Khairan {
    fn new() -> Khairan {
        let dir = tempfile::Builder::new().prefix("khairan-device-sync-").tempdir().unwrap();
        let (process, port) = Khairan::open(dir.path());
        Khairan { dir, process, port }
    }

    /// Opens Khairan on the data folder `dir`: the process, and the port of its API.
    fn open(dir: &Path) -> (Child, u16) {
        let mut process = Command::new(env!("CARGO_BIN_EXE_khairan"))
            .args(["serve", "--port", "0"])
            .env("KHAIRAN_HOME", dir.join("data"))
            .env("HOME", dir)
            .env("USERPROFILE", dir)
            .env("LANGUAGE", "fr")
            .env("RUST_LOG", "warn")
            .env("KHAIRAN_SERVE_TOKEN", TOKEN)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let said = process.stderr.take().unwrap();
        let (tx, rx) = mpsc::channel();
        // Read to the end: a full pipe would stop the process.
        std::thread::spawn(move || {
            for line in BufReader::new(said).lines().map_while(Result::ok) {
                let port = line.split_once("http://127.0.0.1:").map(|(_, rest)| rest.split(|c: char| !c.is_ascii_digit()).next());
                match port.flatten().and_then(|port| port.parse::<u16>().ok()) {
                    Some(port) => drop(tx.send(port)),
                    None => eprintln!("{line}"),
                }
            }
        });
        let port = rx.recv_timeout(LONG).expect("Khairan opens");
        (process, port)
    }

    /// The status and the body of the answer to `request`, its first line without the version.
    fn http(&self, request: &str, body: &str) -> (u16, Vec<u8>) {
        let mut s = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        s.set_read_timeout(Some(LONG)).unwrap();
        write!(
            s,
            "{request} HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nX-Steno-Token: {TOKEN}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
        let mut answer = Vec::new();
        s.read_to_end(&mut answer).unwrap();
        let head = answer.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        let status = std::str::from_utf8(&answer[9..12]).unwrap().parse().unwrap();
        (status, answer.split_off(head + 4))
    }

    #[track_caller]
    fn ask(&self, command: &str, args: Value) -> Value {
        let (status, body) = self.http(&format!("POST /api/invoke/{command}"), &args.to_string());
        assert_eq!(status, 200, "{command}: {}", String::from_utf8_lossy(&body));
        serde_json::from_slice(&body).unwrap()
    }

    fn sync(&self) -> Value {
        self.ask("device_sync_status", json!({}))
    }

    /// Whether every device linked has all that this one has.
    fn is_in_step(&self) -> bool {
        let devices = self.sync()["devices"].as_array().unwrap().clone();
        !devices.is_empty() && devices.iter().all(|d| d["state"] == "up_to_date")
    }

    fn writes(&self, title: &str, body: &str) -> i64 {
        self.ask("create_memo", json!({ "title": title, "body": body }))["id"].as_i64().unwrap()
    }

    /// The titles of its notes, in order.
    fn titles(&self) -> Vec<String> {
        let notes = self.ask("list_memos", json!({}));
        let mut titles: Vec<String> = notes.as_array().unwrap().iter().map(|n| n["title"].as_str().unwrap().into()).collect();
        titles.sort();
        titles
    }

    fn note(&self, title: &str) -> Value {
        let notes = self.ask("list_memos", json!({}));
        let id = notes.as_array().unwrap().iter().find(|n| n["title"] == title).expect("there")["id"].clone();
        self.ask("get_memo", json!({ "id": id }))
    }

    /// Khairan quits, as a service manager asks it to, and is opened again after `meanwhile`.
    #[cfg(unix)]
    fn closed(&mut self, meanwhile: impl FnOnce()) {
        assert!(Command::new("kill").args(["-TERM", &self.process.id().to_string()]).status().unwrap().success());
        assert!(self.process.wait().unwrap().success());
        meanwhile();
        (self.process, self.port) = Khairan::open(self.dir.path());
    }
}

impl Drop for Khairan {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

#[track_caller]
fn until(what: &str, mut is: impl FnMut() -> bool) {
    let end = Instant::now() + LONG;
    while !is() {
        assert!(Instant::now() < end, "never: {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn notes_and_their_files_follow_the_user_from_one_computer_to_another() {
    #[cfg_attr(not(unix), expect(unused_mut, reason = "it is only closed on Unix"))]
    let (mut a, b) = (Khairan::new(), Khairan::new());
    for k in [&a, &b] {
        let s = k.sync();
        assert_eq!((&s["direct"]["on"], &s["direct"]["port"], s["devices"].as_array().unwrap().len()), (&json!(false), &Value::Null, 0));
    }
    let content = "Trois écrans, deux salles.\n".repeat(2_000);
    let cygne = a.writes("Cygne", "Le plan est joint.");
    let file = base64::engine::general_purpose::STANDARD.encode(&content);
    a.ask("add_memo_file", json!({ "memoId": cygne, "name": "plan.txt", "dataBase64": file }));
    a.ask("create_memo", json!({ "title": "Entre nous", "body": "Rien à dire ailleurs.", "confidential": true }));
    // Two notes with one number, made in the same second, are taken for two copies of one.
    std::thread::sleep(Duration::from_millis(1_100));
    b.writes("Hublot", "Une ligne");

    let on = a.ask("device_sync_set_direct", json!({ "on": true }));
    assert_ne!(on["direct"]["addresses"], json!([]), "this test needs a network: this computer has no address on any");
    let ways = json!({ "wifi": true, "tailscale": on["direct"]["addresses"].as_array().unwrap().iter().all(|a| a["kind"] == "tailscale") });
    let code = a.ask("device_sync_new_code", ways)["code"].clone();
    b.ask("device_sync_join", json!({ "code": code }));
    until("each has the notes of the other", || b.titles() == ["Cygne", "Hublot"] && a.titles() == ["Cygne", "Entre nous", "Hublot"]);
    until("the two are in step", || a.is_in_step() && b.is_in_step());
    assert_eq!(a.sync()["code"]["state"], "used");

    let there = b.note("Cygne")["id"].clone();
    let files = b.ask("list_memo_files", json!({ "memoId": there }));
    let (status, read) = b.http(&format!("GET /api/files/{}", files[0]["id"]), "");
    assert_eq!((status, &files[0]["name"], read.as_slice()), (200, &json!("plan.txt"), content.as_bytes()));

    b.ask("update_memo", json!({ "id": there, "body": "Le plan a changé." }));
    until("what is written on one shows on the other", || a.note("Cygne")["body"] == "Le plan a changé.");

    #[cfg(unix)]
    {
        a.closed(|| {
            b.writes("Brindille", "Écrite pendant ce temps");
        });
        until("it hears of it once it is open again", || a.titles().contains(&"Brindille".into()));
    }

    let kept = b.titles();
    let left = b.ask("device_sync_leave", json!({}));
    assert_eq!((&left["direct"]["on"], left["devices"].as_array().unwrap().len()), (&json!(false), 0));
    until("the other hears of it", || a.sync()["devices"] == json!([]));
    a.writes("Après", "Rien ne part plus");
    assert_eq!(b.titles(), kept);
    assert!(!kept.contains(&"Entre nous".into()));
}
