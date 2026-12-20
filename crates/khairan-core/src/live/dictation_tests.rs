use super::*;
use crate::core::{Core, CoreOptions, MemoInput};
use crate::db::Db;
use crate::events::DictationStatus;

fn fake_sidecar_spec() -> SidecarSpec {
    // Minimal shell sidecar that stays alive until `shutdown` so `self.sidecar` is Some.
    #[cfg(unix)]
    {
        SidecarSpec {
            program: "sh".into(),
            args: vec!["-c".into(), r#"while IFS= read -r line; do case "$line" in *'"cmd":"shutdown"'*) exit 0 ;; esac; done"#.into()],
        }
    }
    #[cfg(not(unix))]
    {
        SidecarSpec { program: "cmd".into(), args: vec!["/C".into(), "more".into()] }
    }
}

async fn session_with_sidecar() -> (Core, Session) {
    let core = Core::new(Db::open_in_memory().unwrap(), CoreOptions { sidecar: Some(fake_sidecar_spec()), ..Default::default() }).unwrap();
    let mut session = Session::new(core.inner.clone(), false);
    session.start_sidecar().await;
    assert!(session.sidecar.is_some());
    (core, session)
}

fn live_meeting(id: &str, call_app: Option<&str>, project_id: Option<i64>, confidential: bool) -> Meeting {
    Meeting {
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
        call_app: call_app.map(String::from),
        project_id,
    }
}

#[tokio::test]
async fn standalone_dictation_creates_dictated_note_and_notifies() {
    let (core, mut session) = session_with_sidecar().await;
    let mut events = core.subscribe();

    let status = session.start_dictation(None, false).unwrap();
    assert_eq!(status.state, "recording");
    let id = status.id.clone().unwrap();

    // Stop (non-hold ignores 400 ms guard) then deliver transcribed text with control chars.
    session.stop_dictation(false).unwrap();
    assert_eq!(core.dictation_state().state, "transcribing");
    session.on_event(SidecarEvent::DictationDone { id: id.clone(), text: "  Relire le devis\u{7}\nHublot demain.  ".into() }).await;

    let final_st = core.dictation_state();
    assert_eq!(final_st.state, "done");
    assert!(!final_st.confidential);
    assert_eq!(final_st.text.as_deref(), Some("Relire le devis Hublot demain."));
    let memo_id = final_st.memo_id.expect("new note id");

    let memo = core.db().memo(memo_id).unwrap().unwrap();
    assert_eq!(memo.source, "dictated");
    assert_eq!(memo.body, "Relire le devis Hublot demain.");
    assert!(!memo.confidential);

    let notified = std::iter::from_fn(|| events.try_recv().ok()).find_map(|e| match e {
        CoreEvent::Notify { title, body, route } => Some((title, body, route)),
        _ => None,
    });
    let (_, body, route) = notified.expect("dictated note notification");
    assert!(body.contains("Relire le devis Hublot demain."));
    assert_eq!(route.as_deref(), Some(format!("/notes/{memo_id}")).as_deref());

    if let Some(sc) = session.sidecar.take() {
        sc.shutdown().await;
    }
}

#[tokio::test]
async fn dictation_into_open_note_delivers_text_without_creating_another_note() {
    let (core, mut session) = session_with_sidecar().await;
    let existing = core.create_memo(MemoInput { title: Some("Plan".into()), body: Some("Début".into()), ..Default::default() }).unwrap();
    let mut events = core.subscribe();

    // Unknown memo id is refused.
    assert!(session.start_dictation(Some(999_999), false).is_err());

    let st = session.start_dictation(Some(existing.id), false).unwrap();
    let id = st.id.unwrap();
    session.stop_dictation(false).unwrap();
    session.on_event(SidecarEvent::DictationDone { id, text: "Texte inséré".into() }).await;

    let final_st = core.dictation_state();
    assert_eq!(final_st.state, "done");
    assert_eq!(final_st.memo_id, Some(existing.id));
    assert_eq!(final_st.text.as_deref(), Some("Texte inséré"));
    // Still only one memo in DB and no OS notification.
    assert_eq!(core.db().list_memos(&Default::default()).unwrap().len(), 1);
    let any_notify = std::iter::from_fn(|| events.try_recv().ok()).any(|e| matches!(e, CoreEvent::Notify { .. }));
    assert!(!any_notify);

    if let Some(sc) = session.sidecar.take() {
        sc.shutdown().await;
    }
}

#[tokio::test]
async fn empty_dictation_creates_no_note() {
    let (core, mut session) = session_with_sidecar().await;
    let mut events = core.subscribe();
    let st = session.start_dictation(None, false).unwrap();
    session.stop_dictation(false).unwrap();
    session.on_event(SidecarEvent::DictationDone { id: st.id.unwrap(), text: "  \n\t ".into() }).await;

    assert_eq!(core.dictation_state().state, "empty");
    assert!(core.dictation_state().memo_id.is_none());
    assert!(core.db().list_memos(&Default::default()).unwrap().is_empty());

    let notify = std::iter::from_fn(|| events.try_recv().ok()).find_map(|e| match e {
        CoreEvent::Notify { title, route, .. } => Some((title, route)),
        _ => None,
    });
    assert_eq!(notify, Some(("Rien entendu".into(), None)));

    if let Some(sc) = session.sidecar.take() {
        sc.shutdown().await;
    }
}

#[tokio::test]
async fn short_hold_cancels_silently_and_cap_stops_automatically() {
    let (core, mut session) = session_with_sidecar().await;

    // Released immediately while hold=true (< 400 ms): cancelled silently.
    session.start_dictation(None, true).unwrap();
    session.stop_dictation(false).unwrap();
    assert_eq!(core.dictation_state(), DictationStatus::default());
    assert!(session.dictation.is_none());

    // Simulate a dictation that hit the 10-minute cap: `check_dictation_cap` stops it automatically.
    session.start_dictation(None, true).unwrap();
    let expired = Instant::now() + Duration::from_secs(khairan_protocol::DICTATE_MAX_SECONDS + 1);
    session.check_dictation_cap(expired);
    assert_eq!(core.dictation_state().state, "transcribing");

    if let Some(sc) = session.sidecar.take() {
        sc.shutdown().await;
    }
}

#[tokio::test]
async fn dictation_is_refused_during_in_person_meeting() {
    let (core, mut session) = session_with_sidecar().await;
    let m = live_meeting("room-1", Some(crate::model::ROOM), None, false);
    core.db().insert_meeting(&m).unwrap();
    session.meeting = Some(m);

    let err = session.start_dictation(None, false).unwrap_err().to_string();
    assert!(err.contains("en personne"), "{err}");

    if let Some(sc) = session.sidecar.take() {
        sc.shutdown().await;
    }
}

#[tokio::test]
async fn dictation_inherits_meeting_project_and_confidentiality_and_hides_preview() {
    let (core, mut session) = session_with_sidecar().await;
    let project = core.create_project("Projet Phare").unwrap();
    let m = live_meeting("conf-live", Some("teams"), Some(project.project.id), true);
    core.db().insert_meeting(&m).unwrap();
    session.meeting = Some(m);
    let mut events = core.subscribe();

    let st = session.start_dictation(None, false).unwrap();
    session.stop_dictation(false).unwrap();
    session.on_event(SidecarEvent::DictationDone { id: st.id.unwrap(), text: "Clause secrète 42".into() }).await;

    let final_st = core.dictation_state();
    assert!(final_st.confidential);
    assert!(final_st.text.is_none(), "confidential note text must not be in DictationStatus");
    let memo = core.db().memo(final_st.memo_id.unwrap()).unwrap().unwrap();
    assert_eq!(memo.project_id, Some(project.project.id));
    assert!(memo.confidential);

    let notify = std::iter::from_fn(|| events.try_recv().ok()).find_map(|e| match e {
        CoreEvent::Notify { body, .. } => Some(body),
        _ => None,
    });
    assert!(!notify.unwrap().contains("Clause secrète 42"), "confidential text must never enter OS notification");

    if let Some(sc) = session.sidecar.take() {
        sc.shutdown().await;
    }
}

#[tokio::test]
async fn making_live_meeting_confidential_flags_notes_dictated_during_it() {
    let (core, mut session) = session_with_sidecar().await;
    let m = live_meeting("later-conf", Some("teams"), None, false);
    core.db().insert_meeting(&m).unwrap();
    session.meeting = Some(m.clone());

    let st = session.start_dictation(None, false).unwrap();
    session.stop_dictation(false).unwrap();
    session.on_event(SidecarEvent::DictationDone { id: st.id.unwrap(), text: "Point budgétaire".into() }).await;
    let memo_id = core.dictation_state().memo_id.unwrap();
    assert!(!core.db().memo(memo_id).unwrap().unwrap().confidential);

    // Later during the same live meeting, the user toggles the meeting confidential.
    core.set_confidential(&m.id, true).unwrap();
    assert!(core.db().memo(memo_id).unwrap().unwrap().confidential, "dictated note must become confidential with its live meeting");

    if let Some(sc) = session.sidecar.take() {
        sc.shutdown().await;
    }
}

#[tokio::test]
async fn dictate_failed_does_not_corrupt_live_state() {
    let (core, mut session) = session_with_sidecar().await;
    let mut events = core.subscribe();
    session.start_dictation(None, false).unwrap();
    session
        .on_event(SidecarEvent::Error {
            code: "dictate_failed".into(),
            message: "Accès au micro refusé : dictée impossible.".into(),
            recoverable: false,
        })
        .await;
    assert_eq!(core.dictation_state().state, "error");
    assert!(core.dictation_state().error.is_some());
    assert_eq!(core.live_state().sidecar, "running");
    assert!(core.live_state().last_error.is_none());

    let notify = std::iter::from_fn(|| events.try_recv().ok()).find_map(|e| match e {
        CoreEvent::Notify { route, .. } => Some(route),
        _ => None,
    });
    assert_eq!(notify, Some(Some("/settings?section=audio".into())));

    if let Some(sc) = session.sidecar.take() {
        sc.shutdown().await;
    }
}

#[test]
fn upgrading_shortcuts_clears_new_defaults_on_collision() {
    let db = Db::open_in_memory().unwrap();
    // Simulate settings saved before `dictate` and `new_note` existed, where the user bound
    // `toggle` to `Ctrl+Alt+D` (the new default for `dictate`).
    db.set_setting(
        "audio",
        r#"{"shortcuts":{"toggle":"Ctrl+Alt+D","aside":"Ctrl+Alt+Space","quick_note":"Ctrl+Alt+N","mark":"Ctrl+Alt+M"}}"#,
    )
    .unwrap();
    let loaded = crate::settings::Settings::load(&db).unwrap();
    assert_eq!(loaded.audio.shortcuts.toggle, "Ctrl+Alt+D");
    assert_eq!(loaded.audio.shortcuts.dictate, "", "colliding new default must be cleared");
    assert_eq!(loaded.audio.shortcuts.new_note, "Ctrl+Alt+J", "non-colliding default stays");
}
