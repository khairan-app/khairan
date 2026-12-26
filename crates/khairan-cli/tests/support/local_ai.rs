#![cfg(test)]
//! Shared by the local AI's evaluations (`local_eval.rs`, `local_questions.rs`): a data folder of
//! their own holding the models, and a meeting replayed through the core.

use khairan_core::core::{Core, CoreOptions};
use khairan_core::db::Db;
use khairan_core::live::SidecarSpec;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub(crate) fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}

/// Accents, case and punctuation ignored.
pub(crate) fn norm(s: &str) -> String {
    let folded: String = s
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'à' | 'â' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' => 'i',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            c if c.is_alphanumeric() => c,
            _ => ' ',
        })
        .collect();
    folded.split_whitespace().collect::<Vec<_>>().join(" ")
}

const CHILD: &str = "KHAIRAN_LOCAL_EVAL_CHILD";

/// The core reads its data folder and the helper from the environment: runs `test` again in a child
/// process with its own data folder, and `true` in the parent once it has passed. `models`: folder
/// of the `.gguf` files linked into that folder (with a `local-models.json`, the catalogue it
/// holds replaces the built-in one).
pub(crate) fn ran_in_child(test: &str, label: &str, models: Option<&Path>) -> bool {
    if std::env::var_os(CHILD).is_some() {
        return false;
    }
    let home = std::env::temp_dir().join(format!("steno-local-eval-{label}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(home.join("models/llm")).unwrap();
    for e in models.map(|m| std::fs::read_dir(m).unwrap()).into_iter().flatten().flatten() {
        if e.file_name() == "local-models.json" {
            std::fs::create_dir_all(home.join("agent")).unwrap();
            std::fs::copy(e.path(), home.join("agent/local-models.json")).unwrap();
        }
        if e.path().extension().is_some_and(|x| x == "gguf") {
            let link = home.join("models/llm").join(e.file_name());
            #[cfg(unix)]
            std::os::unix::fs::symlink(std::path::absolute(e.path()).unwrap(), link).unwrap();
            // Windows: a symbolic link needs a privilege; a hard link, else a copy (another drive).
            #[cfg(not(unix))]
            std::fs::hard_link(e.path(), &link).or_else(|_| std::fs::copy(e.path(), &link).map(drop)).unwrap();
        }
    }
    let inherited = std::env::var_os("PATH").unwrap_or_default();
    let path = std::env::join_paths(std::iter::once(root().join("fixtures/fake-bin")).chain(std::env::split_paths(&inherited))).unwrap();
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args([test, "--exact", "--include-ignored", "--nocapture", "--test-threads=1"])
        .env(CHILD, "1")
        .env("KHAIRAN_HOME", &home)
        .env("PATH", path)
        .status()
        .unwrap();
    assert!(status.success(), "the evaluation failed (see above)");
    let _ = std::fs::remove_dir_all(&home);
    true
}

/// The meeting of `fixture` recorded by a core of its own (the child's data folder), stopped; with
/// `model`, the local AI then writes its summary, waited for. The core, the meeting and the minutes
/// from the stop to the end of the summary.
pub(crate) async fn replayed(fixture: &Path, model: Option<&str>, lang: &str) -> (Core, String, f64) {
    let home = PathBuf::from(std::env::var_os("KHAIRAN_HOME").unwrap());
    let sidecar = SidecarSpec {
        program: env!("CARGO_BIN_EXE_khairan").into(),
        args: vec!["replay".into(), fixture.display().to_string(), "--speed".into(), "0".into()],
    };
    let segments = std::fs::read_to_string(fixture).unwrap().lines().filter(|l| l.contains("\"type\": \"segment\"")).count();
    assert!(segments > 0, "no sentence in {}", fixture.display());
    let c = Core::new(Db::open(&home.join("eval.db")).unwrap(), CoreOptions { sidecar: Some(sidecar), ..Default::default() }).unwrap();
    let mut s = c.settings();
    (s.report.auto_summary, s.report.context_delay_s, s.report.ask_context_on_stop) = (model.is_some(), 0, false);
    s.profile.language = lang.into();
    s.agent.provider = "local".into();
    s.agent.local_model = model.unwrap_or_default().into();
    s.audio.vocabulary = vec!["ms-booking".into(), "CYGNE".into(), "Brindille".into(), "Confluence".into()];
    c.save_settings(s).unwrap();
    if let Some(model) = model {
        // The model files are linked in by hand: checked once, as after a download.
        assert!(khairan_core::local_model::verify_installed(model).unwrap(), "{model}: checksum differs from the catalogue");
    }
    c.start_background();
    let started = Instant::now();
    while !c.live_state().call.active {
        assert!(started.elapsed() < Duration::from_secs(30), "the replayed call never started");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let id = c.start_meeting(None).await.unwrap().id;
    while c.db().segments(&id, true, true).unwrap().len() < segments {
        assert!(started.elapsed() < Duration::from_secs(120), "sentences of the replay missing");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    tokio::time::sleep(Duration::from_millis(500)).await;
    c.stop_meeting().await.unwrap();
    let t = Instant::now();
    while model.is_some() {
        let m = c.db().get_meeting(&id).unwrap().unwrap();
        if m.status == "done" || m.status == "error" {
            assert_eq!(m.status, "done", "the summary failed");
            break;
        }
        assert!(t.elapsed() < Duration::from_secs(4 * 3600), "no summary after 4 hours");
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
    (c, id, t.elapsed().as_secs_f64() / 60.0)
}
