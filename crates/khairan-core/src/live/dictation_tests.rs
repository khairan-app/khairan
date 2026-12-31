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

/// The first thing ever asked of Khairan may be a dictation: its text waits for the download of the live model. A notification
/// says so, and nothing is left on the Live screen, where no meeting would take it away.
#[tokio::test]
async fn a_dictation_that_waits_for_the_model_says_so_in_a_notification() {
    let waits = "Première utilisation : téléchargement du modèle de transcription (≈ 490 Mo, une seule fois). Votre dictée sera écrite à la fin du téléchargement, dans quelques minutes.";
    let (core, mut session) = session_with_sidecar().await;
    let mut events = core.subscribe();
    let id = session.start_dictation(None, false).unwrap().id.unwrap();
    session.stop_dictation(false).unwrap();
    session.on_event(SidecarEvent::Error { code: "model_missing".into(), message: waits.into(), recoverable: true }).await;

    let told = std::iter::from_fn(|| events.try_recv().ok()).find_map(|e| match e {
        CoreEvent::Notify { title, body, route } => Some((title, body, route)),
        _ => None,
    });
    assert_eq!(told, Some(("⏳ Préparation de la transcription".into(), waits.into(), None)));
    let live = core.live_state();
    assert_eq!((live.capture_notice, live.last_error), (None, None));
    assert_eq!(core.dictation_state().state, "transcribing", "it still waits for its text");

    session.on_event(SidecarEvent::DictationDone { id, text: "Relire le devis Hublot demain.".into() }).await;
    assert_eq!(core.dictation_state().state, "done");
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

fn notifications(events: &mut tokio::sync::broadcast::Receiver<CoreEvent>) -> Vec<(String, String, Option<String>)> {
    std::iter::from_fn(|| events.try_recv().ok())
        .filter_map(|e| match e {
            CoreEvent::Notify { title, body, route } => Some((title, body, route)),
            _ => None,
        })
        .collect()
}

/// The editor closed while the text was being transcribed: the core appends it to the note, on top
/// of what was written elsewhere meanwhile, once, and says where it went.
#[tokio::test]
async fn editor_closed_while_transcribing_gets_the_text_appended_by_the_core() {
    let (core, mut session) = session_with_sidecar().await;
    let note = core.create_memo(MemoInput { title: Some("Plan".into()), body: Some("Début".into()), ..Default::default() }).unwrap();
    let st = session.start_dictation(Some(note.id), false).unwrap();
    let id = st.id.unwrap();
    session.stop_dictation(false).unwrap();
    session.hand_over_dictation(&id).unwrap();
    // Changed elsewhere while transcribing: that change is kept.
    core.update_memo(note.id, MemoInput { body: Some("Début revu".into()), ..Default::default() }).unwrap();
    let mut events = core.subscribe();
    session.on_event(SidecarEvent::DictationDone { id: id.clone(), text: "Texte dicté".into() }).await;

    assert_eq!(core.db().memo(note.id).unwrap().unwrap().body, "Début revu\n\nTexte dicté");
    let st = core.dictation_state();
    assert_eq!((st.state.as_str(), st.memo_id), ("done", Some(note.id)));
    assert!(st.text.is_none(), "no editor may insert it a second time");
    let notes = notifications(&mut events);
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert_eq!(notes[0].0, "Dictée ajoutée à la note");
    assert_eq!(notes[0].2.as_deref(), Some(format!("/notes/{}", note.id).as_str()));

    // A late second hand-over writes nothing more.
    session.hand_over_dictation(&id).unwrap();
    assert_eq!(core.db().memo(note.id).unwrap().unwrap().body, "Début revu\n\nTexte dicté");
    assert_eq!(core.db().list_memos(&Default::default()).unwrap().len(), 1);

    if let Some(sc) = session.sidecar.take() {
        sc.shutdown().await;
    }
}

/// The text came just before the editor closed, which never inserted it: the hand-over appends it.
/// Without a hand-over (the editor inserted it), the core writes nothing.
#[tokio::test]
async fn text_delivered_as_the_editor_closed_is_appended_on_hand_over_only() {
    let (core, mut session) = session_with_sidecar().await;
    let note = core.create_memo(MemoInput { body: Some("Liste\n".into()), ..Default::default() }).unwrap();

    let id = session.start_dictation(Some(note.id), false).unwrap().id.unwrap();
    session.stop_dictation(false).unwrap();
    session.on_event(SidecarEvent::DictationDone { id: id.clone(), text: "Inséré par l'éditeur".into() }).await;
    assert_eq!(core.dictation_state().text.as_deref(), Some("Inséré par l'éditeur"));
    assert_eq!(core.db().memo(note.id).unwrap().unwrap().body, "Liste\n", "the editor inserts it, not the core");

    // The next dictation forgets the previous text: a stale hand-over appends nothing.
    let next = session.start_dictation(Some(note.id), false).unwrap().id.unwrap();
    session.hand_over_dictation(&id).unwrap();
    assert_eq!(core.db().memo(note.id).unwrap().unwrap().body, "Liste\n");
    session.stop_dictation(false).unwrap();
    session.on_event(SidecarEvent::DictationDone { id: next.clone(), text: "Jamais vu".into() }).await;
    session.hand_over_dictation(&next).unwrap();
    assert_eq!(core.db().memo(note.id).unwrap().unwrap().body, "Liste\n\nJamais vu");
    session.hand_over_dictation(&next).unwrap();
    assert_eq!(core.db().memo(note.id).unwrap().unwrap().body, "Liste\n\nJamais vu", "appended once");

    if let Some(sc) = session.sidecar.take() {
        sc.shutdown().await;
    }
}

/// Closing the editor while recording stops the dictation (the microphone is released) and keeps
/// the words; a note trashed meanwhile gets them as a new dictated note instead.
#[tokio::test]
async fn editor_closed_while_recording_keeps_the_words_even_if_the_note_is_gone() {
    let (core, mut session) = session_with_sidecar().await;
    let note = core.create_memo(MemoInput { body: Some("Brouillon".into()), ..Default::default() }).unwrap();
    let id = session.start_dictation(Some(note.id), false).unwrap().id.unwrap();
    session.hand_over_dictation(&id).unwrap();
    assert_eq!(core.dictation_state().state, "transcribing");
    core.delete_memo(note.id).unwrap();
    session.on_event(SidecarEvent::DictationDone { id, text: "Rien ne se perd".into() }).await;

    let st = core.dictation_state();
    assert_eq!(st.state, "done");
    let saved = core.db().memo(st.memo_id.unwrap()).unwrap().unwrap();
    assert_ne!(saved.id, note.id);
    assert_eq!((saved.body.as_str(), saved.source.as_str()), ("Rien ne se perd", "dictated"));

    if let Some(sc) = session.sidecar.take() {
        sc.shutdown().await;
    }
}

/// A transcription can be cancelled, and one that never ends is cancelled after the deadline with
/// an error the user sees.
#[tokio::test]
async fn transcription_can_be_cancelled_and_times_out() {
    let (core, mut session) = session_with_sidecar().await;
    let id = session.start_dictation(None, false).unwrap().id.unwrap();
    session.stop_dictation(false).unwrap();
    session.cancel_dictation().unwrap();
    assert_eq!(core.dictation_state(), DictationStatus::default());
    session.on_event(SidecarEvent::DictationDone { id, text: "Trop tard".into() }).await;
    assert!(core.db().list_memos(&Default::default()).unwrap().is_empty(), "a cancelled transcription saves nothing");

    let mut events = core.subscribe();
    let id = session.start_dictation(None, false).unwrap().id.unwrap();
    session.stop_dictation(false).unwrap();
    let since = session.dictation.as_ref().and_then(|d| d.transcribing_since).unwrap();
    session.check_dictation_cap(since + dictation::TRANSCRIBE_DEADLINE - Duration::from_secs(1));
    assert_eq!(core.dictation_state().state, "transcribing");
    session.check_dictation_cap(since + dictation::TRANSCRIBE_DEADLINE);
    let st = core.dictation_state();
    assert_eq!(st.state, "error");
    assert!(st.error.as_deref().is_some_and(|e| e.contains("à temps")), "{st:?}");
    assert!(session.dictation.is_none(), "a new dictation can start");
    assert!(notifications(&mut events).iter().any(|(title, _, _)| title == "Impossible de dicter une note"));
    session.on_event(SidecarEvent::DictationDone { id, text: "Trop tard".into() }).await;
    assert!(core.db().list_memos(&Default::default()).unwrap().is_empty());

    if let Some(sc) = session.sidecar.take() {
        sc.shutdown().await;
    }
}

/// The first download of the live model takes longer than that on a slow connection: the dictation that waits for it, on its
/// own or in a meeting whose start said so, is not given up meanwhile.
#[tokio::test]
async fn a_dictation_waits_for_the_model_as_long_as_its_download() {
    let missing = || SidecarEvent::Error { code: "model_missing".into(), message: "Première utilisation".into(), recoverable: true };
    for in_meeting in [false, true] {
        let (core, mut session) = session_with_sidecar().await;
        if in_meeting {
            let m = live_meeting("reunion-premiere", Some("teams"), None, false);
            core.db().insert_meeting(&m).unwrap();
            session.meeting = Some(m);
            session.on_event(missing()).await;
        }
        let id = session.start_dictation(None, false).unwrap().id.unwrap();
        session.stop_dictation(false).unwrap();
        if !in_meeting {
            session.on_event(missing()).await;
        }
        let since = session.dictation.as_ref().and_then(|d| d.transcribing_since).unwrap();
        session.check_dictation_cap(since + dictation::TRANSCRIBE_DEADLINE);
        assert_eq!(core.dictation_state().state, "transcribing", "in a meeting: {in_meeting}");
        session.on_event(SidecarEvent::DictationDone { id, text: "Relire le devis Hublot demain.".into() }).await;
        assert_eq!(core.dictation_state().state, "done", "in a meeting: {in_meeting}");

        // A sidecar that never answers does not hold the microphone for ever.
        session.start_dictation(None, false).unwrap();
        session.stop_dictation(false).unwrap();
        session.on_event(missing()).await;
        let since = session.dictation.as_ref().and_then(|d| d.transcribing_since).unwrap();
        session.check_dictation_cap(since + dictation::DOWNLOAD_DEADLINE);
        assert_eq!(core.dictation_state().state, "error", "in a meeting: {in_meeting}");
        if let Some(sc) = session.sidecar.take() {
            sc.shutdown().await;
        }
    }
}

/// A dictation that is written shows that the model is there, as a sentence of the meeting does: the notice of the download
/// is over, and the next dictation has the usual limit. One in which nothing was heard shows nothing.
#[tokio::test]
async fn a_dictation_that_is_written_ends_the_notice_of_the_download() {
    let (core, mut session) = session_with_sidecar().await;
    let m = live_meeting("reunion-silencieuse", Some("teams"), None, false);
    core.db().insert_meeting(&m).unwrap();
    session.meeting = Some(m);
    let missing = SidecarEvent::Error { code: "model_missing".into(), message: "Première utilisation".into(), recoverable: true };
    session.on_event(missing).await;
    for (text, told) in [("", true), ("Relire le devis Hublot demain.", false)] {
        let id = session.start_dictation(None, false).unwrap().id.unwrap();
        session.stop_dictation(false).unwrap();
        session.on_event(SidecarEvent::DictationDone { id, text: text.into() }).await;
        assert_eq!(core.live_state().capture_notice.is_some(), told, "after « {text} »");
    }

    session.start_dictation(None, false).unwrap();
    session.stop_dictation(false).unwrap();
    let since = session.dictation.as_ref().and_then(|d| d.transcribing_since).unwrap();
    session.check_dictation_cap(since + dictation::TRANSCRIBE_DEADLINE);
    assert_eq!(core.dictation_state().state, "error");
    if let Some(sc) = session.sidecar.take() {
        sc.shutdown().await;
    }
}

/// Starting a meeting during a stand-alone dictation stops the dictation before the capture starts:
/// the sidecar gets `dictate_stop` before `start`, so it never holds the microphone twice nor
/// records the dictated words into the meeting, and the words still become a note of their own.
#[cfg(unix)]
#[tokio::test]
async fn starting_a_meeting_stops_a_standalone_dictation_first() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("commands.log");
    let script = r#"
while IFS= read -r line; do
    printf '%s\n' "$line" >> "$1"
    case "$line" in
        *'"cmd":"start"'*) printf '%s\n' '{"type":"state","state":"listening"}' ;;
        *'"cmd":"shutdown"'*) exit 0 ;;
    esac
done
"#;
    let spec =
        SidecarSpec { program: "sh".into(), args: vec!["-c".into(), script.into(), "fake-sidecar".into(), log.display().to_string()] };
    let core = Core::new(Db::open_in_memory().unwrap(), CoreOptions { sidecar: Some(spec), ..Default::default() }).unwrap();
    let mut session = Session::new(core.inner.clone(), false);
    session.start_sidecar().await;

    let id = session.start_dictation(None, false).unwrap().id.unwrap();
    let meeting = session.create_meeting(Some("Point Hublot".into()), "user", None, None).await.unwrap();
    assert_eq!(core.dictation_state().state, "transcribing");

    let commands = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            let text = std::fs::read_to_string(&log).unwrap_or_default();
            if text.contains(r#""cmd":"start""#) {
                return text;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    let position = |cmd: &str| commands.lines().position(|l| l.contains(&format!(r#""cmd":"{cmd}""#))).unwrap();
    assert!(position("dictate_stop") < position("start"), "{commands}");

    session.on_event(SidecarEvent::DictationDone { id, text: "Idée notée avant la réunion".into() }).await;
    let saved = core.db().memo(core.dictation_state().memo_id.unwrap()).unwrap().unwrap();
    assert_eq!(saved.body, "Idée notée avant la réunion");
    let of_meeting = core.inner.live_dictated_memos.lock().unwrap().get(&meeting.id).cloned().unwrap_or_default();
    assert!(of_meeting.is_empty(), "not a note of the meeting");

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
