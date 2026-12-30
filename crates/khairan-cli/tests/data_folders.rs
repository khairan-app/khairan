//! Data folders written by released versions (`fixtures/data-folders/<version>/`, made by
//! `fixtures/data-folders/generate.sh`), opened with the current core: an update keeps the
//! user's meetings, transcripts, reports, actions, projects, search and settings.
//!
//! A migration's own test inserts the rows its author thought of; these folders hold what the
//! released code really wrote (defaults that changed since, NULLs no longer written, settings in
//! an older shape).
#![cfg(test)]

#[path = "support/fake_bin.rs"]
mod fake_bin;

use serde_json::Value;
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

const TOKEN: &str = "data-folders-0123456789abcdef0123456789";

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}

fn steno(home: &Path) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_khairan"));
    c.env("KHAIRAN_HOME", home)
        .env("PATH", fake_bin::path())
        .env_remove("ANTHROPIC_API_KEY")
        .env("RUST_LOG", "warn")
        .env("KHAIRAN_SERVE_TOKEN", TOKEN)
        .env("LANGUAGE", "fr");
    c
}

/// The released versions' folders, oldest first.
fn folders() -> Vec<(String, PathBuf)> {
    let mut v: Vec<(Vec<u64>, String, PathBuf)> = std::fs::read_dir(root().join("fixtures/data-folders"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_dir())
        .map(|p| {
            let name = p.file_name().unwrap().to_string_lossy().to_string();
            let version = name.strip_prefix('v').unwrap_or_else(|| panic!("{name}: a folder is named after its tag (vX.Y.Z)"));
            let key = version.split('.').map(|n| n.parse().unwrap_or_else(|_| panic!("{name}: not a version"))).collect();
            (key, name, p)
        })
        .collect();
    v.sort();
    assert!(!v.is_empty(), "no data folder in fixtures/data-folders");
    v.into_iter().map(|(_, name, p)| (name, p)).collect()
}

/// The database of a released version's folder: `steno.db` before the rename (Sténo 1.x).
fn released_db(folder: &Path) -> PathBuf {
    ["khairan.db", "steno.db"].into_iter().map(|f| folder.join(f)).find(|f| f.exists()).unwrap()
}

/// The folders whose database the current core converts, oldest first: the latest release has
/// today's schema until a migration is added.
fn older_folders() -> Vec<(String, PathBuf)> {
    let latest = latest_schema();
    let v: Vec<_> = folders().into_iter().filter(|(_, folder)| user_version(&released_db(folder)) < latest).collect();
    assert!(!v.is_empty(), "no data folder with an older schema");
    v
}

/// Schema version of the current core: one migration per file.
fn latest_schema() -> i64 {
    let dir = root().join("crates/khairan-core/src/db/migrations");
    let n = std::fs::read_dir(dir).unwrap().filter(|e| e.as_ref().unwrap().path().extension().is_some_and(|x| x == "sql")).count();
    i64::try_from(n).unwrap()
}

fn user_version(db: &Path) -> i64 {
    rusqlite::Connection::open(db).unwrap().pragma_query_value(None, "user_version", |r| r.get(0)).unwrap()
}

/// Tables with their columns, and index names: what the core's queries rely on.
fn schema(db: &Path) -> BTreeMap<String, Vec<String>> {
    let c = rusqlite::Connection::open(db).unwrap();
    let mut out = BTreeMap::new();
    let objects: Vec<(String, String)> = c
        .prepare("SELECT type, name FROM sqlite_master WHERE name NOT LIKE 'sqlite_%' ORDER BY name")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    for (kind, name) in objects {
        let columns: Vec<String> = if kind == "table" {
            let mut cols: Vec<String> = c
                .prepare(&format!("SELECT name, type, \"notnull\", dflt_value, pk FROM pragma_table_info('{name}')"))
                .unwrap()
                .query_map([], |r| {
                    Ok(format!(
                        "{} {} notnull={} default={:?} pk={}",
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, i64>(2)?,
                        r.get::<_, Option<String>>(3)?,
                        r.get::<_, i64>(4)?
                    ))
                })
                .unwrap()
                .map(Result::unwrap)
                .collect();
            cols.sort();
            cols
        } else {
            vec![]
        };
        out.insert(format!("{kind} {name}"), columns);
    }
    out
}

struct Server(std::process::Child, u16);

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Server {
    fn start(home: &Path) -> Server {
        let mut child =
            steno(home).args(["serve", "--port", "0"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped()).spawn().unwrap();
        let stderr = child.stderr.take().unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        // Keeps draining stderr so the server never blocks on a full pipe.
        std::thread::spawn(move || {
            let mut tx = Some(tx);
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                let port = line
                    .split("http://127.0.0.1:")
                    .nth(1)
                    .and_then(|rest| rest.split(|c: char| !c.is_ascii_digit()).next()?.parse::<u16>().ok());
                if let Some(port) = port
                    && let Some(tx) = tx.take()
                {
                    let _ = tx.send(port);
                }
            }
        });
        let port = rx.recv_timeout(Duration::from_secs(30)).expect("the server did not announce its port");
        Server(child, port)
    }

    /// Calls an API command; panics unless it answers 200.
    fn call(&self, cmd: &str, args: Value) -> Value {
        let body = args.to_string();
        let mut s = std::net::TcpStream::connect(("127.0.0.1", self.1)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(30))).unwrap();
        write!(
            s,
            "POST /api/invoke/{cmd} HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nX-Steno-Token: {TOKEN}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
        let mut resp = String::new();
        s.read_to_string(&mut resp).unwrap();
        let code: u16 = resp[9..12].parse().unwrap();
        let body = resp.split("\r\n\r\n").nth(1).unwrap_or("");
        assert_eq!(code, 200, "{cmd}: {body}");
        serde_json::from_str(body).unwrap_or_else(|e| panic!("{cmd}: {e}: {body}"))
    }

    /// The content of a file attached to a note, as a page asks for it.
    fn file(&self, id: &Value) -> Vec<u8> {
        let mut s = std::net::TcpStream::connect(("127.0.0.1", self.1)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(30))).unwrap();
        write!(s, "GET /api/files/{id}?token={TOKEN} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n").unwrap();
        let mut resp = Vec::new();
        s.read_to_end(&mut resp).unwrap();
        let head = resp.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        assert!(resp.starts_with(b"HTTP/1.1 200"), "file {id}: {}", String::from_utf8_lossy(&resp[..head]));
        resp.split_off(head + 4)
    }
}

fn texts(v: &Value, field: &str) -> Vec<String> {
    v.as_array().unwrap().iter().map(|x| x[field].as_str().unwrap_or_default().to_string()).collect()
}

/// Twenty seconds after it starts, the core empties the trash of what is older than 30 days, and
/// drops the earlier texts of notes older than 90: on a slow machine, while they are being read
/// here. The copy is opened as if its version had been used today.
fn as_used_today(db: &Path) {
    let c = rusqlite::Connection::open(db).unwrap();
    for (table, date) in [("meetings", "deleted_at"), ("memos", "deleted_at"), ("memo_versions", "saved_at")] {
        let known: i64 = c.query_row("SELECT count(*) FROM pragma_table_info(?1) WHERE name = ?2", [table, date], |r| r.get(0)).unwrap();
        if known == 1 {
            c.execute(&format!("UPDATE {table} SET {date} = ?1 WHERE {date} IS NOT NULL"), [khairan_core::now_iso()]).unwrap();
        }
    }
}

/// What 2.0.0 brought: folders of notes, files, earlier texts, the note of the day, templates, the
/// trash, corrected actions.
fn check_what_2_0_0_brought(api: &Server, name: &str, folder: &Path, daily: &Value, notebook: &Value) {
    // A folder in the project, and one inside it.
    let tree = api.call("list_memo_folders", serde_json::json!({}));
    let find = |title: &str| {
        let all = tree["folders"].as_array().unwrap();
        all.iter().find(|f| f["name"] == title).unwrap_or_else(|| panic!("{name}: no folder {title}: {tree}"))
    };
    let (outer, inner) = (find("Reprise"), find("Ateliers"));
    assert_eq!((&outer["parent_id"], &outer["project_id"]), (&Value::Null, &daily["project_id"]), "{name}");
    assert_eq!((&inner["parent_id"], &inner["project_id"]), (&outer["id"], &daily["project_id"]), "{name}");

    // The pinned note of the inner folder: its text, the note it cites, its image, its earlier text.
    let inside = api.call("list_memo_summaries", serde_json::json!({ "filter": { "folderId": inner["id"] } }));
    assert_eq!(texts(&inside["memos"], "title"), ["Atelier du lundi"], "{name}: {inside}");
    let note = &inside["memos"][0];
    assert!(note["pinned_at"].is_string(), "{name}: {note}");
    let files = api.call("list_memo_files", serde_json::json!({ "memoId": note["id"] }));
    assert_eq!(texts(&files, "name"), ["plan.png"], "{name}");
    let body = api.call("get_memo", serde_json::json!({ "id": note["id"] }))["body"].clone();
    let image = &files[0]["id"];
    assert_eq!(body, format!("Suite du [Carnet Brindille](steno:note/{notebook}).\n\n![plan.png](steno:file/{image})"), "{name}");
    let kept: Vec<_> = std::fs::read_dir(folder.join("files")).unwrap().map(|f| std::fs::read(f.unwrap().path()).unwrap()).collect();
    assert_eq!([api.file(image)], *kept, "{name}: the image");
    let cited_in = api.call("list_backlinks", serde_json::json!({ "kind": "note", "target": notebook.to_string() }));
    assert_eq!(texts(&cited_in["backlinks"], "title"), ["Atelier du lundi"], "{name}: {cited_in}");
    let earlier = api.call("list_memo_versions", serde_json::json!({ "id": note["id"] }));
    let text = api.call("get_memo_version", serde_json::json!({ "id": note["id"], "versionId": earlier[0]["id"] }));
    assert_eq!(text["body"], "Premier jet.", "{name}");

    let templates = texts(&api.call("list_note_templates", serde_json::json!({})), "name");
    assert!(templates.contains(&"Atelier".to_string()), "{name}: {templates:?}");
    let days = api.call("list_day_notes", serde_json::json!({}));
    assert_eq!((days["total"].as_i64(), days["memos"][0]["day"].is_string()), (Some(1), true), "{name}: {days}");
    let day = api.call("get_memo", serde_json::json!({ "id": days["memos"][0]["id"] }));
    assert!(day["body"].as_str().unwrap().ends_with("Rappeler Marie pour la reprise."), "{name}: {day}");

    // The trash: out of the lists, still there to be restored, the meeting with its notes.
    let trashed = api.call("list_trashed_memos", serde_json::json!({}));
    assert_eq!(texts(&trashed["memos"], "title"), ["Idée abandonnée"], "{name}: {trashed}");
    let trashed = api.call("list_trashed_meetings", serde_json::json!({}));
    assert_eq!(texts(&trashed["meetings"], "title"), ["Point annulé"], "{name}: {trashed}");
    let back = &trashed["meetings"][0]["id"];
    api.call("restore_meeting", serde_json::json!({ "id": back }));
    let notes = api.call("get_meeting", serde_json::json!({ "id": back }))["notes"].clone();
    assert_eq!(texts(&notes, "text"), ["Reporté à janvier."], "{name}");

    // The action whose owner and date the user corrected.
    let m = api.call("get_meeting", serde_json::json!({ "id": daily["id"] }));
    let corrected = m["actions"].as_array().unwrap().iter().find(|a| a["status"] == "open").unwrap();
    assert_eq!((&corrected["owner"], &corrected["due"]), (&"Paul".into(), &"2026-12-04".into()), "{name}: {corrected}");
}

/// What 2.1.0 brought: the settings of « Dicter ici », as the user chose them.
fn check_what_2_1_0_brought(name: &str, settings: &Value) {
    let audio = &settings["audio"];
    let chosen = (&audio["shortcuts"]["dictate_here"], &audio["dictation_insertion"], &audio["dictation_keep_copy"]);
    assert_eq!(chosen, (&"Ctrl+Ctrl".into(), &"paste".into(), &true.into()), "{name}");
}

/// Opens one released version's folder (a copy) with the current core and reads everything back.
fn check_folder(name: &str, folder: &Path, latest: i64) {
    let dir = tempfile::Builder::new().prefix("steno-data-folder-").tempdir().unwrap();
    let home = dir.path();
    // Released as `steno.db` before the rename (Sténo 1.x): the core renames it to `khairan.db`.
    let released = released_db(folder);
    let copy = home.join(released.file_name().unwrap());
    std::fs::copy(&released, &copy).unwrap();
    as_used_today(&copy);
    if let Ok(files) = std::fs::read_dir(folder.join("files")) {
        std::fs::create_dir(home.join("files")).unwrap();
        for f in files.map(Result::unwrap) {
            std::fs::copy(f.path(), home.join("files").join(f.file_name())).unwrap();
        }
    }
    let old = user_version(&copy);
    assert!(old > 0 && old <= latest, "{name}: schema {old}");

    {
        let api = Server::start(home);
        let meetings = api.call("list_meetings", serde_json::json!({}));
        let titles = texts(&meetings, "title");
        assert_eq!(titles.len(), 2, "{name}: {titles:?}");
        let find = |title: &str| {
            meetings.as_array().unwrap().iter().find(|m| m["title"] == title).unwrap_or_else(|| panic!("{name}: no {title}")).clone()
        };
        let daily = find("Daily CYGNE");
        let secret = find("Point budget Brindille");
        assert_eq!(daily["confidential"], false, "{name}");
        assert_eq!(secret["confidential"], true, "{name}: the confidential meeting stays confidential");
        let id = daily["id"].as_str().unwrap();

        // The whole meeting: report, decisions, actions (one done), notes, named speaker.
        let m = api.call("get_meeting", serde_json::json!({ "id": id }));
        let report = m["report"]["markdown"].as_str().unwrap_or_default();
        assert!(report.contains("## Décisions") && report.contains("APP-1234"), "{name}: {report}");
        assert_eq!(texts(&m["decisions"], "text"), ["garder le verrou de créneau côté ms-booking jusqu'à la v2"], "{name}");
        let actions: Vec<(String, String)> = m["actions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| (a["text"].as_str().unwrap().to_string(), a["status"].as_str().unwrap().to_string()))
            .collect();
        assert!(actions.contains(&("Corriger le APP-1234 (verrou de créneau)".into(), "done".into())), "{name}: {actions:?}");
        assert!(actions.iter().any(|(_, s)| s == "open"), "{name}: {actions:?}");
        assert!(texts(&m["notes"], "text").contains(&"Relancer Paul sur la reprise des données.".to_string()), "{name}: {}", m["notes"]);
        let marie = m["speakers"].as_array().unwrap().iter().any(|s| s["label"] == "Eux" && s["display_name"] == "Marie");
        assert!(marie, "{name}: {}", m["speakers"]);

        // The transcript, sentence by sentence.
        let transcript = api.call("get_transcript", serde_json::json!({ "id": id }));
        let sentences = texts(&transcript, "text");
        assert!(sentences.len() > 400, "{name}: {} sentences", sentences.len());
        assert_eq!(sentences[0], "Je vais pairer avec Paul sur la reprise des données clients.", "{name}");

        // Across meetings: actions, decisions, full-text search.
        let all_actions = api.call("list_actions", serde_json::json!({}));
        assert!(texts(&all_actions, "status").contains(&"done".to_string()), "{name}: {all_actions}");
        let decisions = texts(&api.call("list_decisions", serde_json::json!({})), "text");
        assert!(decisions.contains(&"décaler la refonte du portail à l'été".to_string()), "{name}: {decisions:?}");
        let hits = api.call("search", serde_json::json!({ "query": "Brindille" }));
        let hit_ids = texts(&hits, "meeting_id");
        assert!(hit_ids.iter().any(|h| h == id), "{name}: {hits}");
        assert!(texts(&hits, "snippet").iter().any(|s| s.contains("support Brindille")), "{name}: {hits}");

        // The project, from the version that brought projects.
        let projects = api.call("list_projects", serde_json::json!({}));
        let had_table = |table: &str| {
            rusqlite::Connection::open(&released)
                .unwrap()
                .query_row("SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = ?1", [table], |r| r.get::<_, i64>(0))
                .unwrap()
                == 1
        };
        if had_table("projects") {
            let p = &projects[0];
            assert_eq!((p["name"].as_str(), p["meeting_count"].as_i64()), (Some("Brindille"), Some(1)), "{name}: {projects}");
            assert_eq!(daily["project_id"], p["id"], "{name}");
        } else {
            assert_eq!(projects, serde_json::json!([]), "{name}");
        }

        // Notes outside meetings, from the version that brought them: their project, tag,
        // references and confidentiality (taken from the confidential meeting one of them cites).
        let page = api.call("list_memo_summaries", serde_json::json!({}));
        if had_table("memos") {
            let memos = page["memos"].as_array().unwrap();
            let find =
                |title: &str| memos.iter().find(|m| m["title"] == title).unwrap_or_else(|| panic!("{name}: no note {title}: {page}"));
            let carnet = find("Carnet Brindille");
            assert_eq!(carnet["confidential"], false, "{name}");
            assert_eq!(carnet["project_id"], projects[0]["id"], "{name}");
            assert_eq!(carnet["tags"], serde_json::json!(["suivi"]), "{name}");
            assert_eq!(find("Budget à revoir")["confidential"], true, "{name}: citing a confidential meeting");
            let memo = api.call("get_memo", serde_json::json!({ "id": carnet["id"] }));
            let body = memo["body"].as_str().unwrap();
            assert!(body.contains(&format!("](steno:meeting/{id})")) && body.contains("](steno:person/marie)"), "{name}: {body}");
            let found = api.call("list_memo_summaries", serde_json::json!({ "filter": { "query": "verrou" } }));
            assert_eq!(texts(&found["memos"], "title"), ["Carnet Brindille"], "{name}: {found}");
            // What the list shows of them: the first two lines with text, read as plain text (the
            // references as their labels, no Markdown marks), rewritten from what 1.2.0 stored.
            let first = "Suite du Daily CYGNE : voir avec Marie pour la reprise.";
            assert_eq!(
                (carnet["first_line"].as_str(), carnet["excerpt"].as_str()),
                (Some(first), Some("Relire le verrou de créneau")),
                "{name}"
            );
            assert_eq!(find("Budget à revoir")["first_line"], "Chiffres du point budget.", "{name}");
            // The export reads the references as text: no address is left.
            let md = api.call("export_memo", serde_json::json!({ "id": carnet["id"] }));
            assert_eq!(
                md.as_str(),
                Some(
                    format!("# Carnet Brindille\n\nProjet : Brindille · #suivi\n\n{first}\n\n- [ ] Relire le verrou de créneau\n").as_str()
                ),
                "{name}"
            );
            // The chips: the meetings and the person cited, the confidential one flagged.
            let secret_id = secret["id"].as_str().unwrap();
            let links = serde_json::json!([
                { "kind": "meeting", "target": id },
                { "kind": "person", "target": "marie" },
                { "kind": "meeting", "target": secret_id },
            ]);
            let resolved = api.call("resolve_links", serde_json::json!({ "links": links }));
            let shown: Vec<(&str, &str, bool)> = resolved
                .as_array()
                .unwrap()
                .iter()
                .map(|r| (r["status"].as_str().unwrap(), r["title"].as_str().unwrap_or_default(), r["confidential"].as_bool().unwrap()))
                .collect();
            assert_eq!(
                shown,
                [("found", "Daily CYGNE", false), ("found", "Marie", false), ("found", "Point budget Brindille", true)],
                "{name}: {resolved}"
            );
            // The note's tag, counted apart from the meetings'.
            let tags = api.call("list_tags", serde_json::json!({}));
            assert_eq!(tags, serde_json::json!([{ "tag": "suivi", "meetings": 0, "memos": 1 }]), "{name}");
            if had_table("memo_folders") {
                check_what_2_0_0_brought(&api, name, folder, &daily, &carnet["id"]);
            }
        } else {
            assert_eq!(page["total"], 0, "{name}: {page}");
        }

        // The user's settings (`team-settings.toml`), not today's defaults.
        let s = api.call("get_settings", serde_json::json!({}));
        let saved_audio: Option<String> = rusqlite::Connection::open(&released)
            .unwrap()
            .query_row("SELECT value FROM settings WHERE key = 'audio'", [], |r| r.get(0))
            .ok();
        if saved_audio.is_some_and(|a| a.contains("dictate_here")) {
            check_what_2_1_0_brought(name, &s);
        }
        assert_eq!(s["report"]["context_delay_s"], 45, "{name}: {}", s["report"]);
        assert_eq!(s["report"]["ask_context_on_stop"], false, "{name}");
        assert!(texts(&s["report"]["templates"], "id").contains(&"retro-cygne".to_string()), "{name}: {}", s["report"]);
        assert_eq!(s["updates"]["check"], false, "{name}: {}", s["updates"]);
    }

    // Every migration ran, to the same schema as a new install, on a sound database, now named
    // `khairan.db`.
    let db = home.join("khairan.db");
    assert!(!home.join("steno.db").exists(), "{name}: the database keeps its former name");
    assert_eq!(user_version(&db), latest, "{name}");
    let fresh = tempfile::Builder::new().prefix("steno-data-folder-fresh-").tempdir().unwrap();
    assert!(steno(fresh.path()).arg("meetings").output().unwrap().status.success());
    let new_install = schema(&fresh.path().join("khairan.db"));
    assert!(new_install.contains_key("table meetings"), "{new_install:?}");
    assert_eq!(schema(&db), new_install, "{name}: the migrated schema differs from a new install's");
    let c = rusqlite::Connection::open(&db).unwrap();
    let integrity: String = c.query_row("PRAGMA integrity_check", [], |r| r.get(0)).unwrap();
    assert_eq!(integrity, "ok", "{name}");
    let orphans: i64 = c.query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |r| r.get(0)).unwrap();
    assert_eq!(orphans, 0, "{name}: rows pointing to nothing");
    drop(c);

    // The copy made just before migrating, as an update makes it.
    if old < latest {
        let backups: Vec<String> =
            std::fs::read_dir(home.join("backups")).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().to_string()).collect();
        assert!(backups.iter().any(|b| b.starts_with(&format!("avant-migration-v{old}-"))), "{name}: {backups:?}");
    }

    // `steno doctor` finds nothing wrong with the data (the audio capture is not part of these tests).
    let out = steno(home).arg("doctor").output().unwrap();
    let report = String::from_utf8_lossy(&out.stdout);
    for check in ["Base de données", "Sauvegardes"] {
        assert!(report.lines().any(|l| l.starts_with("✅") && l.contains(check)), "{name}: {check}\n{report}");
    }

    // The file that version exported (`.steno` before the rename, `.khairan` after) imports into
    // a new install.
    if let Some(exported) = ["daily.khairan", "daily.steno"].into_iter().map(|f| folder.join(f)).find(|f| f.exists()) {
        let other = tempfile::Builder::new().prefix("steno-data-folder-import-").tempdir().unwrap();
        let out = steno(other.path()).arg("import").arg(&exported).output().unwrap();
        assert!(out.status.success(), "{name}: {}", String::from_utf8_lossy(&out.stderr));
        let api = Server::start(other.path());
        let meetings = api.call("list_meetings", serde_json::json!({}));
        assert_eq!(texts(&meetings, "title"), ["Daily CYGNE"], "{name}");
        let id = meetings[0]["id"].as_str().unwrap();
        let sentences = texts(&api.call("get_transcript", serde_json::json!({ "id": id })), "text");
        assert!(sentences.len() > 400, "{name}: {} sentences", sentences.len());
        let m = api.call("get_meeting", serde_json::json!({ "id": id }));
        assert!(m["report"]["markdown"].as_str().unwrap_or_default().contains("## Décisions"), "{name}: {}", m["report"]);
    }
}

#[test]
fn data_folders_of_released_versions_open_with_the_current_core() {
    let latest = latest_schema();
    // One thread per folder: each runs its own servers and data folder.
    let handles: Vec<_> =
        folders().into_iter().map(|(name, folder)| std::thread::spawn(move || check_folder(&name, &folder, latest))).collect();
    let failed = handles.into_iter().filter_map(|h| h.join().err()).count();
    assert_eq!(failed, 0, "{failed} data folder(s) failed (see the messages above)");
}

const OLDER_APP_FR: &str = "Khairan est ouvert dans une version plus ancienne. Quittez-le et rouvrez-le, puis relancez cette commande.";
const OLDER_APP_EN: &str = "Khairan is running in an older version. Quit it and open it again, then run this command again.";

/// A copy of a released folder's database, with the heartbeat the app of `owner` wrote `at`.
fn held_copy(folder: &Path, owner: u32, at: &str) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::Builder::new().prefix("khairan-held-").tempdir().unwrap();
    let released = released_db(folder);
    let copy = dir.path().join(released.file_name().unwrap());
    std::fs::copy(&released, &copy).unwrap();
    rusqlite::Connection::open(&copy)
        .unwrap()
        .execute("INSERT OR REPLACE INTO runtime (key, value, updated_at) VALUES ('app_heartbeat', ?1, ?2)", [&owner.to_string(), at])
        .unwrap();
    (dir, copy)
}

/// Nothing was written: the same database under the same name, no WAL content, no backup.
fn assert_untouched(what: &str, home: &Path, db: &Path, before: &[u8]) {
    assert_eq!(std::fs::read(db).unwrap(), before, "{what}: database written");
    let wal = db.with_extension("db-wal");
    assert!(std::fs::metadata(&wal).map_or(true, |m| m.len() == 0), "{what}: WAL written");
    assert!(!home.join("backups").exists(), "{what}: backup made");
}

/// The test process stands for an app of an older version, running on its data (#1403): the
/// command line converts nothing under it.
#[test]
fn the_command_line_leaves_the_database_of_a_running_older_app() {
    for (name, folder) in older_folders() {
        let (dir, db) = held_copy(&folder, std::process::id(), &khairan_core::now_iso());
        let home = dir.path();
        let before = std::fs::read(&db).unwrap();
        let out = steno(home).args(["meetings"]).output().unwrap();
        let err = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{name}: {err}");
        assert!(err.contains(OLDER_APP_FR), "{name}: {err}");
        assert_untouched(&name, home, &db, &before);

        let out = steno(home).arg("doctor").output().unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        assert_eq!(out.status.code(), Some(0), "{name}: {text}");
        assert_eq!(text.trim_end(), format!("⚠️  Base de données : {OLDER_APP_FR}"), "{name}");
        assert_untouched(&name, home, &db, &before);
    }
}

#[test]
fn a_running_older_app_is_named_in_english_too() {
    let (_, folder) = older_folders().pop().unwrap();
    let (dir, db) = held_copy(&folder, std::process::id(), &khairan_core::now_iso());
    let before = std::fs::read(&db).unwrap();
    let out = steno(dir.path()).env("LANGUAGE", "en").args(["jobs"]).output().unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{err}");
    assert!(err.contains(OLDER_APP_EN), "{err}");
    let out = steno(dir.path()).env("LANGUAGE", "en").arg("doctor").output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert_eq!(text.trim_end(), format!("⚠️  Database: {OLDER_APP_EN}"));
    assert_untouched("english", dir.path(), &db, &before);
}

/// A heartbeat left by a crash, or by an app that quit long ago, holds nothing; `khairan mcp`
/// reads the database as it is; a database already converted is used beside a running app.
#[test]
fn the_command_line_converts_the_database_no_app_holds() {
    let latest = latest_schema();
    let (_, folder) = older_folders().pop().unwrap();
    let mut child = steno(&std::env::temp_dir()).arg("--version").stdout(Stdio::null()).spawn().unwrap();
    let dead = child.id();
    child.wait().unwrap();
    drop(child);
    let now = khairan_core::now_iso();
    for (what, owner, at) in [("dead process", dead, now.as_str()), ("old heartbeat", std::process::id(), "2026-01-01T00:00:00+00:00")] {
        let (dir, db) = held_copy(&folder, owner, at);
        let out = steno(dir.path()).args(["meetings"]).output().unwrap();
        assert!(out.status.success(), "{what}: {}", String::from_utf8_lossy(&out.stderr));
        assert!(!db.exists() || db.ends_with("khairan.db"), "{what}");
        assert_eq!(user_version(&db_after(dir.path())), latest, "{what}");
    }

    let (dir, db) = held_copy(&folder, std::process::id(), &now);
    let old = user_version(&db);
    let out = steno(dir.path()).args(["mcp", "call", "list_meetings"]).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(user_version(&db), old);

    // Converted, then held again by an app of this version.
    rusqlite::Connection::open(&db).unwrap().execute("DELETE FROM runtime WHERE key='app_heartbeat'", []).unwrap();
    assert!(steno(dir.path()).args(["meetings"]).status().unwrap().success());
    rusqlite::Connection::open(db_after(dir.path()))
        .unwrap()
        .execute(
            "INSERT OR REPLACE INTO runtime (key, value, updated_at) VALUES ('app_heartbeat', ?1, ?2)",
            [&std::process::id().to_string(), &khairan_core::now_iso()],
        )
        .unwrap();
    let out = steno(dir.path()).args(["meetings"]).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
}

/// The database of `home` once the core has opened it (`steno.db` renamed).
fn db_after(home: &Path) -> PathBuf {
    home.join("khairan.db")
}
