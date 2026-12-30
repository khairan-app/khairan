//! « Dicter ici » (#1085): the dictation whose text goes where the cursor is.

#![cfg(unix)]

use super::dictation::why_kept;
use super::*;
use crate::core::{Core, CoreOptions};
use crate::db::Db;
use crate::events::DictationStatus;
use crate::model::ProjectSettings;
use khairan_protocol::{InsertMode, InsertOutcome};
use serde_json::Value;

const SPOKEN: &str = "Relire le devis Hublot demain.";

/// A sidecar that writes down every command it is sent and answers nothing.
struct Desk {
    core: Core,
    session: Session,
    events: tokio::sync::broadcast::Receiver<CoreEvent>,
    log: std::path::PathBuf,
    _dir: tempfile::TempDir,
}

impl Desk {
    async fn new() -> Desk {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("commands.log");
        let script = r#"
while IFS= read -r line; do
    printf '%s\n' "$line" >> "$1"
    case "$line" in
        *'"cmd":"shutdown"'*) exit 0 ;;
    esac
done
"#;
        let spec =
            SidecarSpec { program: "sh".into(), args: vec!["-c".into(), script.into(), "fake-sidecar".into(), log.display().to_string()] };
        let core = Core::new(Db::open_in_memory().unwrap(), CoreOptions { sidecar: Some(spec), ..Default::default() }).unwrap();
        // Read before any sidecar starts: macOS asks a program for it, and a sidecar started at the
        // same moment can inherit that program's pipe, which then never ends.
        core.settings().lang();
        let mut session = Session::new(core.inner.clone(), false);
        session.start_sidecar().await;
        let events = core.subscribe();
        Desk { core, session, events, log, _dir: dir }
    }

    fn set(&self, change: impl FnOnce(&mut crate::settings::Settings)) {
        let mut s = self.core.settings();
        change(&mut s);
        self.core.save_settings(s).unwrap();
    }

    /// Dictates `text` for the cursor, up to the transcription.
    async fn dictate(&mut self, text: &str) -> String {
        let id = self.session.start_dictation_here(false).unwrap().id.unwrap();
        self.session.stop_dictation(false).unwrap();
        self.heard(&id, text).await;
        id
    }

    async fn heard(&mut self, id: &str, text: &str) {
        self.session.on_event(SidecarEvent::DictationDone { id: id.into(), text: text.into() }).await;
    }

    async fn inserted(&mut self, id: &str, outcome: &str) {
        self.session.on_event(SidecarEvent::Inserted { id: id.into(), outcome: outcome.into() }).await;
    }

    /// Every command the sidecar has been sent, once `last` is among them.
    async fn commands(&self, last: &str) -> Vec<Value> {
        tokio::time::timeout(Duration::from_secs(10), async {
            loop {
                let text = std::fs::read_to_string(&self.log).unwrap_or_default();
                let lines: Vec<Value> = text.lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
                if lines.iter().any(|l| l["cmd"] == last) {
                    return lines;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .unwrap()
    }

    async fn command(&self, cmd: &str) -> Value {
        self.commands(cmd).await.into_iter().find(|l| l["cmd"] == cmd).unwrap()
    }

    /// The commands of a dictation that ended without asking for an insertion: `marker` is sent
    /// last, so nothing sent before it is still on its way.
    async fn all_commands(&mut self) -> Vec<Value> {
        self.session.send(SidecarCommand::Devices);
        self.commands("devices").await
    }

    fn notes(&self) -> Vec<crate::model::Memo> {
        let db = self.core.db();
        let listed = db.list_memos(&Default::default()).unwrap();
        listed.iter().map(|m| db.memo(m.id).unwrap().unwrap()).collect()
    }

    /// What says how the dictation goes since the last call (`steno://dictation`, notifications; a
    /// note kept is a note like another), and the notifications (title, body, route).
    fn drain(&mut self) -> (String, Vec<(String, String, Option<String>)>) {
        let events: Vec<CoreEvent> = std::iter::from_fn(|| self.events.try_recv().ok()).collect();
        let notices = events
            .iter()
            .filter_map(|e| match e {
                CoreEvent::Notify { title, body, route } => Some((title.clone(), body.clone(), route.clone())),
                _ => None,
            })
            .collect();
        let told: Vec<&CoreEvent> = events.iter().filter(|e| matches!(e, CoreEvent::Dictation(_) | CoreEvent::Notify { .. })).collect();
        (format!("{told:?}"), notices)
    }

    fn state(&self) -> DictationStatus {
        self.core.dictation_state()
    }

    fn meeting(&mut self, id: &str, confidential: bool, project: Option<i64>) {
        let m = Meeting {
            id: id.into(),
            title: Some("Point Hublot".into()),
            title_source: Some("user".into()),
            started_at: now_iso(),
            ended_at: None,
            status: "live".into(),
            confidential,
            agent_provider: None,
            agent_session_id: None,
            correlation: None,
            call_app: Some("teams".into()),
            project_id: project,
        };
        self.core.db().insert_meeting(&m).unwrap();
        self.session.meeting = Some(m);
    }

    async fn end(mut self) {
        if let Some(sc) = self.session.sidecar.take() {
            sc.shutdown().await;
        }
    }
}

#[tokio::test]
async fn the_text_is_typed_by_default_and_nothing_is_kept() {
    let mut desk = Desk::new().await;
    let id = desk.session.start_dictation_here(false).unwrap().id.unwrap();
    assert_eq!(desk.command("dictate_start").await["insert"], true);
    desk.session.stop_dictation(false).unwrap();
    desk.heard(&id, SPOKEN).await;

    let sent = desk.command("insert_text").await;
    assert_eq!((&sent["id"], &sent["text"], &sent["mode"]), (&Value::from(id.as_str()), &SPOKEN.into(), &"type".into()));
    assert_eq!(desk.state().state, "transcribing", "not over until the sidecar answers");

    desk.inserted(&id, "done").await;
    assert_eq!((desk.state().state.as_str(), desk.state().memo_id), ("done", None));
    assert!(desk.notes().is_empty());
    let (events, notices) = desk.drain();
    assert!(notices.is_empty(), "{notices:?}");
    assert!(!events.contains("devis"), "the text is in an event: {events}");
    desk.end().await;
}

#[tokio::test]
async fn line_breaks_and_tabs_become_spaces_before_the_sidecar_is_asked() {
    let mut desk = Desk::new().await;
    desk.dictate("un\ndeux\r\ntrois\tquatre\u{2028}cinq\u{2029}six\u{85}sept\u{7}").await;
    let text = desk.command("insert_text").await["text"].as_str().unwrap().to_string();
    assert!(!text.chars().any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}')), "{text:?}");
    assert!(text.starts_with("un deux trois quatre cinq six"), "{text:?}");
    desk.end().await;
}

#[tokio::test]
async fn pasting_is_asked_only_when_chosen_and_never_in_a_confidential_meeting() {
    for (chosen, at_start, at_end, wanted) in [
        (InsertMode::Type, false, false, "type"),
        (InsertMode::Paste, false, false, "paste"),
        (InsertMode::Paste, true, true, "type"),
        (InsertMode::Paste, false, true, "type"),
        // What was said while the meeting was confidential stays off the clipboard.
        (InsertMode::Paste, true, false, "type"),
    ] {
        let mut desk = Desk::new().await;
        desk.set(|s| s.audio.dictation_insertion = chosen);
        desk.meeting("m-1", at_start, None);
        let id = desk.session.start_dictation_here(false).unwrap().id.unwrap();
        desk.session.stop_dictation(false).unwrap();
        desk.core.db().set_confidential("m-1", at_end).unwrap();
        desk.heard(&id, SPOKEN).await;
        assert_eq!(desk.command("insert_text").await["mode"], wanted, "{chosen:?}, {at_start} then {at_end}");
        desk.end().await;
    }
}

#[tokio::test]
async fn a_meeting_that_cannot_be_read_counts_as_confidential() {
    let mut desk = Desk::new().await;
    desk.set(|s| s.audio.dictation_insertion = InsertMode::Paste);
    desk.meeting("m-1", false, None);
    let id = desk.session.start_dictation_here(false).unwrap().id.unwrap();
    desk.session.stop_dictation(false).unwrap();
    desk.core.db().with(|c| c.execute("DELETE FROM meetings WHERE id='m-1'", [])).unwrap();
    desk.heard(&id, SPOKEN).await;
    assert_eq!(desk.command("insert_text").await["mode"], "type");
    desk.end().await;
}

#[tokio::test]
async fn a_confidential_meeting_started_after_the_release_forbids_the_clipboard_too() {
    let mut desk = Desk::new().await;
    desk.set(|s| s.audio.dictation_insertion = InsertMode::Paste);
    let id = desk.session.start_dictation_here(false).unwrap().id.unwrap();
    desk.session.stop_dictation(false).unwrap();
    desk.meeting("m-2", true, None);
    desk.heard(&id, SPOKEN).await;
    assert_eq!(desk.command("insert_text").await["mode"], "type");
    desk.end().await;
}

#[tokio::test]
async fn what_could_not_be_inserted_becomes_a_note_that_says_why() {
    for (outcome, why) in [
        ("moved", "changé d’app"),
        ("denied", "Accessibilité"),
        ("partial", "interrompue"),
        ("failed", "n’a pas pu être inséré"),
        ("unsupported", "sur ce système"),
        ("something new", "n’a pas pu être inséré"),
    ] {
        let mut desk = Desk::new().await;
        let id = desk.dictate(SPOKEN).await;
        desk.inserted(&id, outcome).await;

        let notes = desk.notes();
        assert_eq!(notes.len(), 1, "{outcome}");
        assert_eq!((notes[0].body.as_str(), notes[0].source.as_str()), (SPOKEN, "dictated"));
        let (events, notices) = desk.drain();
        let [(title, body, route)] = &notices[..] else { panic!("{outcome}: {notices:?}") };
        assert_eq!(title, "Dictée gardée dans une note", "{outcome}");
        assert!(body.contains(why), "{outcome}: {body}");
        assert_eq!(route.as_deref(), Some(format!("/notes/{}", notes[0].id).as_str()));
        assert!(!events.contains("devis"), "{outcome}: the text is in an event: {events}");
        assert_eq!((desk.state().state.as_str(), desk.state().text), ("done", None));
        desk.end().await;
    }
}

/// On Windows the text is meant for a window, and no permission is asked for: only a window opened as an administrator
/// refuses it.
#[test]
fn the_reason_names_what_the_system_has() {
    let on = |outcome, windows| why_kept(outcome, windows).unwrap();
    assert!(on(InsertOutcome::Denied, false).0.contains("Accessibilité"));
    assert!(on(InsertOutcome::Denied, false).1.contains("Accessibility"));
    assert!(on(InsertOutcome::Denied, true).0.contains("en tant qu’administrateur"));
    assert!(on(InsertOutcome::Denied, true).1.contains("as an administrator"));
    assert!(on(InsertOutcome::Moved, false).0.contains("changé d’app"));
    assert!(on(InsertOutcome::Moved, true).0.contains("changé de fenêtre"));
    for windows in [false, true] {
        assert_eq!(why_kept(InsertOutcome::Done, windows), None);
        for outcome in
            [InsertOutcome::Denied, InsertOutcome::Moved, InsertOutcome::Partial, InsertOutcome::Failed, InsertOutcome::Unsupported]
        {
            let (fr, en) = on(outcome, windows);
            assert!(fr.contains("dans une note") && en.contains("in a note"), "{outcome:?}: {fr} / {en}");
        }
    }
}

#[tokio::test]
async fn a_protected_field_gets_nothing_and_nothing_is_kept() {
    let mut desk = Desk::new().await;
    desk.set(|s| s.audio.dictation_keep_copy = true);
    let id = desk.dictate(SPOKEN).await;
    desk.inserted(&id, "protected").await;

    assert!(desk.notes().is_empty());
    let (events, notices) = desk.drain();
    let [(title, body, route)] = &notices[..] else { panic!("{notices:?}") };
    assert_eq!(title, "Rien n’a été tapé");
    assert!(body.contains("champ protégé"), "{body}");
    assert_eq!(route, &None);
    assert!(!events.contains("devis"), "{events}");
    desk.end().await;
}

#[tokio::test]
async fn the_copy_in_the_notes_follows_the_meeting() {
    let mut desk = Desk::new().await;
    desk.set(|s| s.audio.dictation_keep_copy = true);
    let project = desk.core.create_project("Projet Phare").unwrap().project.id;
    desk.core.set_project_settings(project, &ProjectSettings { confidential: true, ..Default::default() }).unwrap();
    desk.meeting("m-1", true, Some(project));
    let id = desk.dictate(SPOKEN).await;
    assert!(desk.notes().is_empty(), "no note before the text is in the app");
    desk.inserted(&id, "done").await;

    let notes = desk.notes();
    assert_eq!(notes.len(), 1);
    assert_eq!((notes[0].body.as_str(), notes[0].source.as_str()), (SPOKEN, "dictated"));
    assert_eq!((notes[0].confidential, notes[0].project_id), (true, Some(project)));
    assert_eq!(desk.core.inner.live_dictated_memos.lock().unwrap().get("m-1"), Some(&vec![notes[0].id]));
    let (events, notices) = desk.drain();
    assert!(notices.is_empty(), "{notices:?}");
    assert!(!events.contains("devis"), "{events}");
    assert_eq!(desk.state().memo_id, None);
    desk.end().await;
}

#[tokio::test]
async fn without_an_answer_the_text_becomes_a_note_once() {
    let mut desk = Desk::new().await;
    let id = desk.dictate(SPOKEN).await;
    desk.session.check_dictation_cap(Instant::now() + Duration::from_secs(5));
    assert!(desk.notes().is_empty(), "still waiting");
    desk.session.check_dictation_cap(Instant::now() + Duration::from_secs(60));

    assert_eq!(desk.notes().len(), 1);
    assert_eq!(desk.command("dictate_cancel").await["id"], id.as_str(), "the sidecar stops typing");
    desk.inserted(&id, "done").await;
    assert_eq!(desk.notes().len(), 1, "a late answer changes nothing");
    assert!(desk.session.dictation.is_none());
    desk.end().await;
}

#[tokio::test]
async fn a_sidecar_that_stops_while_typing_leaves_a_note() {
    let mut desk = Desk::new().await;
    desk.dictate(SPOKEN).await;
    desk.session.on_sidecar_exit();
    assert_eq!(desk.notes().len(), 1);
    let (_, notices) = desk.drain();
    assert!(notices.iter().any(|(t, ..)| t == "Dictée gardée dans une note"), "{notices:?}");
}

#[tokio::test]
async fn a_dictation_error_while_typing_does_not_lose_the_text() {
    let mut desk = Desk::new().await;
    let id = desk.dictate(SPOKEN).await;
    desk.session
        .on_event(SidecarEvent::Error { code: "dictate_failed".into(), message: "Dictée impossible.".into(), recoverable: true })
        .await;
    // Nor do the phases of the recording, late.
    desk.session.on_event(SidecarEvent::Dictation { id: id.clone(), state: "recording".into() }).await;
    desk.session.on_event(SidecarEvent::Dictation { id: id.clone(), state: "transcribing".into() }).await;
    desk.heard(&id, "Autre chose.").await;
    desk.inserted(&id, "failed").await;
    assert_eq!(desk.notes().iter().map(|n| n.body.as_str()).collect::<Vec<_>>(), [SPOKEN]);
    desk.end().await;
}

#[tokio::test]
async fn nothing_heard_types_nothing() {
    let mut desk = Desk::new().await;
    desk.dictate("  \n\t ").await;
    assert_eq!(desk.state().state, "empty");
    let (_, notices) = desk.drain();
    assert_eq!(notices, [("Rien entendu".to_string(), "Rien n’a été tapé.".to_string(), None)]);
    assert!(desk.all_commands().await.iter().all(|c| c["cmd"] != "insert_text"));
    desk.end().await;
}

#[tokio::test]
async fn a_text_too_long_to_type_is_kept_as_a_note() {
    let mut desk = Desk::new().await;
    desk.dictate(&"mot ".repeat(khairan_protocol::INSERT_TEXT_MAX_BYTES / 4 + 1)).await;
    assert_eq!(desk.notes().len(), 1);
    assert!(desk.all_commands().await.iter().all(|c| c["cmd"] != "insert_text"));
    desk.end().await;
}

#[tokio::test]
async fn cancelling_while_typing_stops_the_sidecar_and_keeps_nothing() {
    let mut desk = Desk::new().await;
    let id = desk.dictate(SPOKEN).await;
    desk.session.cancel_dictation().unwrap();
    assert_eq!(desk.command("dictate_cancel").await["id"], id.as_str());
    desk.inserted(&id, "partial").await;
    assert!(desk.notes().is_empty());
    assert_eq!(desk.state(), DictationStatus::default());
    desk.end().await;
}

#[tokio::test]
async fn a_dictated_note_asks_for_no_insertion() {
    let mut desk = Desk::new().await;
    let id = desk.session.start_dictation(None, false).unwrap().id.unwrap();
    desk.session.stop_dictation(false).unwrap();
    desk.heard(&id, SPOKEN).await;
    let sent = desk.all_commands().await;
    assert!(sent.iter().all(|c| c["cmd"] != "insert_text" && c.get("insert").is_none()), "{sent:?}");
    desk.end().await;
}

/// The log holds the outcome and a count, never the text.
#[tokio::test]
async fn the_log_never_holds_the_text() {
    #[derive(Clone, Default)]
    struct Lines(Arc<std::sync::Mutex<Vec<u8>>>);
    impl std::io::Write for Lines {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let lines = Lines::default();
    let writer = lines.clone();
    let subscriber = tracing_subscriber::fmt().with_max_level(tracing::Level::TRACE).with_writer(move || writer.clone()).finish();
    let _guard = tracing::subscriber::set_default(subscriber);
    // With a single dispatcher, a line first logged by another test's thread is switched off for
    // every thread, this one included.
    let _second = tracing::Dispatch::new(tracing::subscriber::NoSubscriber::default());

    for outcome in ["done", "protected", "partial"] {
        let mut desk = Desk::new().await;
        let id = desk.dictate(SPOKEN).await;
        desk.inserted(&id, outcome).await;
        desk.end().await;
    }
    let logged = String::from_utf8(lines.0.lock().unwrap().clone()).unwrap();
    assert!(logged.contains(&format!("partial ({} characters)", SPOKEN.chars().count())), "{logged}");
    assert!(!logged.contains("devis"), "{logged}");
}
