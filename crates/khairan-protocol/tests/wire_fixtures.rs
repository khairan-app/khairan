#![cfg(test)]
//! Golden files shared with the Swift sidecar (`audio/KhairanAudio`, `WireFixtureTests.swift`),
//! which implements the same protocol by hand:
//!
//! - `fixtures/protocol/commands.jsonl`: one line per command the core sends, written from
//!   [`SidecarCommand`]. This test fails when the file is stale; the Swift tests parse every line.
//! - `fixtures/protocol/events.jsonl`: one line per message the Swift sidecar encodes. The Swift
//!   tests check their encoder writes exactly these objects; this test parses every line into the
//!   [`SidecarEvent`] the core expects.
//!
//! After a deliberate change to the commands: `KHAIRAN_UPDATE_FIXTURES=1 cargo test -p
//! steno-protocol --test wire_fixtures`, then run `swift test` on a Mac.

use std::collections::BTreeSet;
use std::path::PathBuf;

use khairan_protocol::{
    AudioDevice, CalendarAttendee, CalendarEvent, ErrorCode, HotkeyBinding, InsertMode, InsertOutcome, RetranscribeItem, RetranscribedItem,
    SidecarCommand, SidecarEvent, Turn, Voiceprint, WatchApp,
};

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/protocol").join(name)
}

/// Wire name of a command. No wildcard: a new command does not compile until it is named here
/// (then add it to [`commands`], and to the Swift expectations).
fn command_name(c: &SidecarCommand) -> &'static str {
    match c {
        SidecarCommand::Watch { .. } => "watch",
        SidecarCommand::Hotkeys { .. } => "hotkeys",
        SidecarCommand::Start { .. } => "start",
        SidecarCommand::SetInput { .. } => "set_input",
        SidecarCommand::Devices => "devices",
        SidecarCommand::Play { .. } => "play",
        SidecarCommand::Stop => "stop",
        SidecarCommand::Aside { .. } => "aside",
        SidecarCommand::Mute { .. } => "mute",
        SidecarCommand::Pause => "pause",
        SidecarCommand::Resume => "resume",
        SidecarCommand::WakeTest { .. } => "wake_test",
        SidecarCommand::DictateStart { .. } => "dictate_start",
        SidecarCommand::DictateStop { .. } => "dictate_stop",
        SidecarCommand::DictateCancel { .. } => "dictate_cancel",
        SidecarCommand::InsertText { .. } => "insert_text",
        SidecarCommand::Diarize { .. } => "diarize",
        SidecarCommand::Retranscribe { .. } => "retranscribe",
        SidecarCommand::TranscribeFile { .. } => "transcribe_file",
        SidecarCommand::CancelFile { .. } => "cancel_file",
        SidecarCommand::Permissions => "permissions",
        SidecarCommand::RequestPermission { .. } => "request_permission",
        SidecarCommand::CalendarEvents { .. } => "calendar_events",
        SidecarCommand::Shutdown => "shutdown",
        SidecarCommand::TranscribeRest { .. } | SidecarCommand::DropRest { .. } => {
            unreachable!("only the recorder inside the phone app gets it")
        }
    }
}

const ALL_COMMANDS: [&str; 24] = [
    "watch",
    "hotkeys",
    "start",
    "set_input",
    "devices",
    "play",
    "stop",
    "aside",
    "mute",
    "pause",
    "resume",
    "wake_test",
    "dictate_start",
    "dictate_stop",
    "dictate_cancel",
    "insert_text",
    "diarize",
    "retranscribe",
    "transcribe_file",
    "cancel_file",
    "permissions",
    "request_permission",
    "calendar_events",
    "shutdown",
];

fn voiceprint(speaker: &str, seconds: f64, vector: [f32; 2]) -> Voiceprint {
    Voiceprint { speaker: speaker.into(), model: "exemple-voix-1".into(), seconds, vector: vector.into() }
}

/// Every command, in the shapes the core sends (optional fields both present and absent).
/// The Swift test expects the same list, in the same order.
fn commands() -> Vec<SidecarCommand> {
    let s = |v: &str| v.to_string();
    vec![
        SidecarCommand::Watch {
            apps: vec![
                WatchApp { id: s("teams"), name: s("Microsoft Teams"), bundles: vec![s("com.microsoft.teams2"), s("com.microsoft.teams")] },
                WatchApp { id: s("meet"), name: s("Google Meet"), bundles: vec![s("com.google.Chrome")] },
            ],
        },
        SidecarCommand::Hotkeys { keys: vec![HotkeyBinding { id: s("aside"), keys: s("Alt+Alt"), hold: true }] },
        SidecarCommand::Hotkeys { keys: vec![] },
        SidecarCommand::Start {
            vocabulary: vec![s("Hublot"), s("Kubernetes")],
            silence_ms: 1000,
            keep_audio: true,
            audio_dir: s("/tmp/steno/2026-11-26-daily"),
            apps: vec![s("teams")],
            input_device: None,
            room: false,
            language: s("fr"),
            text_from: None,
        },
        SidecarCommand::Start {
            vocabulary: vec![],
            silence_ms: 800,
            keep_audio: false,
            audio_dir: s("/tmp/steno/2026-11-27-atelier"),
            apps: vec![],
            input_device: Some(s("usb-casque-42")),
            room: true,
            language: s("en"),
            text_from: None,
        },
        SidecarCommand::Start {
            vocabulary: vec![],
            silence_ms: 1200,
            keep_audio: false,
            audio_dir: s("/tmp/steno/2026-11-28-point"),
            apps: vec![],
            input_device: None,
            room: false,
            language: String::new(),
            text_from: None,
        },
        SidecarCommand::SetInput { device: None },
        SidecarCommand::SetInput { device: Some(s("usb-casque-42")) },
        SidecarCommand::Devices,
        SidecarCommand::Play { sound: s("detect"), device: None },
        SidecarCommand::Play { sound: s("dictate"), device: None },
        SidecarCommand::Play { sound: s("detect"), device: Some(s("BuiltInSpeakerDevice")) },
        SidecarCommand::Stop,
        SidecarCommand::Aside { on: true },
        SidecarCommand::Mute { on: false },
        SidecarCommand::Pause,
        SidecarCommand::Resume,
        // Built from its JSON so that a new optional field does not break this list.
        serde_json::from_str(r#"{"cmd":"wake_test","seconds":8}"#).unwrap(),
        SidecarCommand::DictateStart { id: s("d-1"), language: s("fr"), vocabulary: vec![s("Hublot")], insert: false },
        SidecarCommand::DictateStart { id: s("d-2"), language: String::new(), vocabulary: vec![], insert: false },
        SidecarCommand::DictateStart { id: s("d-3"), language: s("fr"), vocabulary: vec![], insert: true },
        SidecarCommand::DictateStop { id: s("d-1") },
        SidecarCommand::DictateCancel { id: s("d-2") },
        SidecarCommand::InsertText { id: s("d-3"), text: s("Relire le devis Hublot demain matin."), mode: InsertMode::Type },
        SidecarCommand::InsertText { id: s("d-4"), text: s("Point « Cygne » à 9 h 👍"), mode: InsertMode::Paste },
        SidecarCommand::Diarize { meeting_id: s("2026-11-26-daily"), audio_dir: s("/tmp/steno/2026-11-26-daily"), file: None, voiceprints: false },
        SidecarCommand::Diarize {
            meeting_id: s("2026-11-27-atelier"),
            audio_dir: s("/tmp/steno/2026-11-27-atelier"),
            file: Some(s("me.wav")),
            voiceprints: false,
        },
        SidecarCommand::Diarize {
            meeting_id: s("2026-11-28-point"),
            audio_dir: s("/tmp/steno/2026-11-28-point"),
            file: None,
            voiceprints: true,
        },
        SidecarCommand::Retranscribe {
            meeting_id: s("2026-11-26-daily"),
            audio_dir: s("/tmp/steno/2026-11-26-daily"),
            language: s("fr"),
            vocabulary: vec![s("Hublot")],
            items: vec![
                RetranscribeItem { id: 12, file: s("them.wav"), t0: 3.5, t1: 7.25 },
                RetranscribeItem { id: 13, file: s("me.wav"), t0: 8.0, t1: 11.0 },
            ],
        },
        SidecarCommand::TranscribeFile {
            request_id: s("import-7f3a"),
            file: s("/tmp/enregistrements/atelier nova.m4a"),
            audio_dir: s("/tmp/steno/import-7f3a"),
            language: s("fr"),
            vocabulary: vec![s("Hublot")],
            diarize: true,
            voiceprints: false,
            live: false,
        },
        SidecarCommand::TranscribeFile {
            request_id: s("import-c04d"),
            file: s("/tmp/enregistrements/revue.mp3"),
            audio_dir: s("/tmp/steno/import-c04d"),
            language: s("fr"),
            vocabulary: vec![],
            diarize: true,
            voiceprints: true,
            live: false,
        },
        // Built from its JSON: the core always sends `vocabulary` and `diarize`, an older one may not.
        serde_json::from_str(
            r#"{"cmd":"transcribe_file","request_id":"import-8b21","file":"/tmp/enregistrements/memo.ogg","audio_dir":"/tmp/steno/import-8b21","language":"en"}"#,
        )
        .unwrap(),
        SidecarCommand::TranscribeFile {
            request_id: s("import-5d90"),
            file: s("/tmp/steno/2026-11-26-daily/them.wav"),
            audio_dir: s("/tmp/steno/import-5d90"),
            language: s("fr"),
            vocabulary: vec![],
            diarize: false,
            voiceprints: false,
            live: true,
        },
        SidecarCommand::CancelFile { request_id: s("import-7f3a") },
        SidecarCommand::Permissions,
        SidecarCommand::RequestPermission { kind: s("system_audio") },
        SidecarCommand::CalendarEvents { from: Some(s("2026-11-26T00:00:00+01:00")), to: Some(s("2026-12-03T00:00:00+01:00")) },
        SidecarCommand::CalendarEvents { from: None, to: None },
        SidecarCommand::Shutdown,
    ]
}

fn command_lines() -> String {
    commands().iter().map(|c| serde_json::to_string(c).unwrap() + "\n").collect()
}

#[test]
fn every_command_is_in_the_fixture() {
    let named: BTreeSet<&str> = commands().iter().map(command_name).collect();
    assert_eq!(named, ALL_COMMANDS.into_iter().collect::<BTreeSet<_>>());
}

#[test]
fn the_commands_fixture_is_up_to_date() {
    let path = fixture("commands.jsonl");
    let expected = command_lines();
    if std::env::var_os("KHAIRAN_UPDATE_FIXTURES").is_some() {
        std::fs::write(&path, &expected).unwrap();
    }
    let actual = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(
        actual == expected,
        "{} is stale: run `KHAIRAN_UPDATE_FIXTURES=1 cargo test -p khairan-protocol --test wire_fixtures`, \
         then `swift test` on a Mac (the Swift sidecar parses every line)",
        path.display()
    );
    // The lines read back into the same commands.
    let parsed: Vec<SidecarCommand> = actual.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    assert_eq!(parsed, commands());
}

/// Wire name of an event the Swift sidecar sends. No wildcard: a new event does not compile
/// until it is named here (then add it to the fixture and to the Swift test).
fn event_name(e: &SidecarEvent) -> Option<&'static str> {
    Some(match e {
        SidecarEvent::Ready { .. } => "ready",
        SidecarEvent::Permissions { .. } => "permissions",
        SidecarEvent::Call { .. } => "call",
        SidecarEvent::Hotkey { .. } => "hotkey",
        SidecarEvent::Aside { .. } => "aside",
        SidecarEvent::Segment { .. } => "segment",
        SidecarEvent::Level { .. } => "level",
        SidecarEvent::Devices { .. } => "devices",
        SidecarEvent::State { .. } => "state",
        SidecarEvent::WakeTest { .. } => "wake_test",
        SidecarEvent::Dictation { .. } => "dictation",
        SidecarEvent::DictationDone { .. } => "dictation_done",
        SidecarEvent::Inserted { .. } => "inserted",
        SidecarEvent::Diarization { .. } => "diarization",
        SidecarEvent::Calendar { .. } => "calendar",
        SidecarEvent::Retranscription { .. } => "retranscription",
        SidecarEvent::FileProgress { .. } => "file_progress",
        SidecarEvent::FileSegment { .. } => "file_segment",
        SidecarEvent::FileDone { .. } => "file_done",
        SidecarEvent::Error { .. } => "error",
        // Read for older sidecars only; no sidecar sends them any more.
        SidecarEvent::TeamsCall { .. } | SidecarEvent::Unknown => return None,
        // Only the recorder inside the phone app sends them.
        SidecarEvent::Recorded { .. }
        | SidecarEvent::Interrupted { .. }
        | SidecarEvent::Space { .. }
        | SidecarEvent::RestSegment { .. }
        | SidecarEvent::RestProgress { .. }
        | SidecarEvent::RestDone { .. } => return None,
    })
}

fn error(code: &str, message: &str, recoverable: bool) -> SidecarEvent {
    SidecarEvent::Error { code: code.into(), message: message.into(), recoverable }
}

/// What the core must read from each line of `events.jsonl`, in order.
fn expected_events() -> Vec<SidecarEvent> {
    let s = |v: &str| v.to_string();
    let device =
        |id: &str, name: &str, default: bool, transport: &str| AudioDevice { id: s(id), name: s(name), default, transport: s(transport) };
    vec![
        SidecarEvent::Ready { version: s("0.9.1"), asr: s("parakeet-tdt-v3") },
        SidecarEvent::Permissions {
            microphone: s("granted"),
            system_audio: s("denied"),
            accessibility: s("unknown"),
            calendar: s("granted"),
        },
        SidecarEvent::Call { active: true, app: s("teams"), title: Some(s("Daily flotte")) },
        SidecarEvent::Call { active: false, app: s("zoom"), title: None },
        SidecarEvent::Segment {
            ts: s("2026-11-26T10:41:12+01:00"),
            t0: Some(668.2),
            t1: Some(672.91),
            channel: s("me"),
            text: s("Khairan, cherche les erreurs du service de réservation"),
            private: false,
            speaker: None,
        },
        SidecarEvent::Segment {
            ts: s("2026-11-26T10:41:20+01:00"),
            t0: Some(673.5),
            t1: Some(675.25),
            channel: s("them"),
            text: s("On regarde ça demain."),
            private: true,
            speaker: Some(s("S2")),
        },
        SidecarEvent::Hotkey { id: s("aside"), state: s("pressed") },
        SidecarEvent::Hotkey { id: s("aside"), state: s("released") },
        SidecarEvent::Aside { on: true, t: 668.2 },
        SidecarEvent::Aside { on: false, t: 676.45 },
        SidecarEvent::Level { me: -32.5, them: -24.1 },
        SidecarEvent::Devices {
            inputs: vec![
                device("BuiltInMicrophoneDevice", "Micro MacBook", true, "builtin"),
                device("usb-casque-42", "Casque USB", false, "usb"),
            ],
            outputs: vec![device("BuiltInSpeakerDevice", "Haut-parleurs MacBook", true, "builtin")],
        },
        SidecarEvent::State { state: s("listening") },
        SidecarEvent::State { state: s("paused") },
        SidecarEvent::State { state: s("stopped") },
        SidecarEvent::WakeTest { text: s("Khairan, ouvre le tableau des tâches") },
        SidecarEvent::Dictation { id: s("d-1"), state: s("recording") },
        SidecarEvent::Dictation { id: s("d-1"), state: s("transcribing") },
        SidecarEvent::DictationDone { id: s("d-1"), text: s("Relire le devis Hublot demain matin.") },
        SidecarEvent::DictationDone { id: s("d-2"), text: String::new() },
        SidecarEvent::Inserted { id: s("d-3"), outcome: s("done") },
        SidecarEvent::Inserted { id: s("d-3"), outcome: s("protected") },
        SidecarEvent::Inserted { id: s("d-3"), outcome: s("moved") },
        SidecarEvent::Inserted { id: s("d-3"), outcome: s("denied") },
        SidecarEvent::Inserted { id: s("d-3"), outcome: s("partial") },
        SidecarEvent::Inserted { id: s("d-3"), outcome: s("failed") },
        SidecarEvent::Inserted { id: s("d-3"), outcome: s("unsupported") },
        SidecarEvent::Diarization {
            meeting_id: s("2026-11-26-daily"),
            turns: vec![Turn { t0: 0.0, t1: 12.5, speaker: s("S1") }, Turn { t0: 12.5, t1: 30.25, speaker: s("S2") }],
            voiceprints: vec![],
        },
        SidecarEvent::Diarization {
            meeting_id: s("2026-11-28-point"),
            turns: vec![Turn { t0: 0.0, t1: 41.25, speaker: s("S1") }, Turn { t0: 42.0, t1: 50.5, speaker: s("S2") }],
            voiceprints: vec![voiceprint("S1", 41.2, [0.6, 0.8]), voiceprint("S2", 8.5, [1.0, 0.0])],
        },
        SidecarEvent::Calendar {
            events: vec![
                CalendarEvent {
                    id: s("evt-1"),
                    title: s("Point d'équipe"),
                    start: s("2026-11-27T09:30:00+01:00"),
                    end: s("2026-11-27T10:00:00+01:00"),
                    all_day: false,
                    location: Some(s("Salle Hublot")),
                    url: Some(s("https://visio.exemple.org/point")),
                    notes: Some(s("Ordre du jour : livraison du module de cartes.")),
                    calendar: Some(s("Travail")),
                    attendees: vec![
                        CalendarAttendee {
                            name: Some(s("Alex Martin")),
                            email: Some(s("alex.martin@exemple.org")),
                            status: s("accepted"),
                            organizer: true,
                            me: false,
                        },
                        CalendarAttendee {
                            name: None,
                            email: Some(s("moi@exemple.org")),
                            status: s("pending"),
                            organizer: false,
                            me: true,
                        },
                    ],
                    series: Some(s("serie-point-hebdo")),
                },
                CalendarEvent {
                    id: s("evt-2"),
                    title: s("Congé"),
                    start: s("2026-11-30T00:00:00+01:00"),
                    end: s("2026-12-01T00:00:00+01:00"),
                    all_day: true,
                    ..CalendarEvent::default()
                },
            ],
            sources: vec![],
        },
        SidecarEvent::Retranscription {
            meeting_id: s("2026-11-26-daily"),
            items: vec![
                RetranscribedItem { id: 12, text: s("On livre le module vendredi.") },
                RetranscribedItem { id: 13, text: String::new() },
            ],
        },
        SidecarEvent::FileProgress { request_id: s("import-7f3a"), stage: s("decode"), done: 0.0, total: 612.5 },
        SidecarEvent::FileProgress { request_id: s("import-7f3a"), stage: s("transcribe"), done: 301.25, total: 612.5 },
        SidecarEvent::FileProgress { request_id: s("import-7f3a"), stage: s("diarize"), done: 612.5, total: 612.5 },
        SidecarEvent::FileSegment { request_id: s("import-7f3a"), t0: 1.25, t1: 4.5, text: s("On commence par le point sur Hublot.") },
        SidecarEvent::FileDone {
            request_id: s("import-7f3a"),
            duration: 612.5,
            turns: vec![Turn { t0: 1.0, t1: 4.75, speaker: s("S1") }, Turn { t0: 5.0, t1: 9.5, speaker: s("S2") }],
            voiceprints: vec![],
        },
        SidecarEvent::FileDone { request_id: s("import-8b21"), duration: 31.0, turns: vec![], voiceprints: vec![] },
        SidecarEvent::FileDone {
            request_id: s("import-c04d"),
            duration: 62.0,
            turns: vec![Turn { t0: 1.0, t1: 60.5, speaker: s("S1") }],
            voiceprints: vec![voiceprint("S1", 59.5, [0.8, 0.6])],
        },
        error("mic_denied", "Accès au micro refusé.", false),
        error("system_audio_denied", "Accès à l'audio du système refusé.", false),
        error("tap_failed", "Capture de l'app impossible.", true),
        error("no_app_sound", "Seul votre micro est transcrit pour l'instant.", true),
        error("output_captured", "Tout le son de la sortie audio est transcrit.", true),
        error("device_changed", "Le micro a changé.", true),
        error("device_missing", "Micro « usb-casque-42 » introuvable : micro par défaut utilisé.", true),
        error("recording_failed", "Enregistrement de la réunion impossible.", true),
        error("asr_failed", "Transcription impossible.", true),
        error("asr_skipped", "Transcription incomplète.", true),
        error("model_missing", "Modèle de transcription indisponible.", false),
        error("bad_command", "Commande inconnue : \"danse\".", true),
        error("diarize_failed", "Diarisation impossible.", true),
        error("retranscribe_failed", "Retranscription impossible.", true),
        error("wake_test_failed", "Transcription du test impossible.", true),
        error("dictate_failed", "Dictée impossible.", true),
        error("file_unsupported", "Format de fichier non pris en charge.", true),
        error("file_damaged", "Fichier endommagé ou incomplet.", true),
        error("file_protected", "Fichier protégé (DRM).", true),
        error("file_empty", "Aucune piste audio dans ce fichier.", true),
        error("file_no_model", "Modèle de transcription indisponible pour ce fichier.", true),
        error("file_failed", "Transcription du fichier impossible.", true),
        error("file_cancelled", "Transcription du fichier annulée.", true),
    ]
}

#[test]
fn the_core_reads_every_event_of_the_swift_sidecar() {
    let path = fixture("events.jsonl");
    let text = std::fs::read_to_string(&path).unwrap();
    let parsed: Vec<SidecarEvent> =
        text.lines().map(|l| serde_json::from_str(l).unwrap_or_else(|e| panic!("{}: {e}: {l}", path.display()))).collect();
    let expected = expected_events();
    assert_eq!(parsed.len(), expected.len(), "one line per expected event");
    for (i, (got, want)) in parsed.iter().zip(&expected).enumerate() {
        assert_eq!(got, want, "line {} of {}", i + 1, path.display());
    }

    // Every event type a sidecar sends is in the fixture.
    let named: BTreeSet<&str> = parsed.iter().filter_map(event_name).collect();
    let all: BTreeSet<&str> = [
        "ready",
        "permissions",
        "call",
        "segment",
        "hotkey",
        "aside",
        "level",
        "devices",
        "state",
        "wake_test",
        "dictation",
        "dictation_done",
        "inserted",
        "diarization",
        "calendar",
        "retranscription",
        "file_progress",
        "file_segment",
        "file_done",
        "error",
    ]
    .into_iter()
    .collect();
    assert_eq!(named, all);

    // Every outcome of an insertion, and only those.
    let outcomes: Vec<&str> = parsed
        .iter()
        .filter_map(|e| match e {
            SidecarEvent::Inserted { outcome, .. } => Some(outcome.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(outcomes, InsertOutcome::ALL.map(InsertOutcome::as_str));

    // Every error code the core knows, and only those.
    let codes: BTreeSet<String> = parsed
        .iter()
        .filter_map(|e| match e {
            SidecarEvent::Error { code, .. } => Some(code.clone()),
            _ => None,
        })
        .collect();
    let known: BTreeSet<String> = ERROR_CODES.iter().map(|c| c.as_str().to_string()).collect();
    assert_eq!(codes, known);
}

const ERROR_CODES: [ErrorCode; 23] = [
    ErrorCode::MicDenied,
    ErrorCode::SystemAudioDenied,
    ErrorCode::TapFailed,
    ErrorCode::NoAppSound,
    ErrorCode::OutputCaptured,
    ErrorCode::DeviceChanged,
    ErrorCode::DeviceMissing,
    ErrorCode::RecordingFailed,
    ErrorCode::AsrFailed,
    ErrorCode::AsrSkipped,
    ErrorCode::ModelMissing,
    ErrorCode::BadCommand,
    ErrorCode::DiarizeFailed,
    ErrorCode::RetranscribeFailed,
    ErrorCode::WakeTestFailed,
    ErrorCode::DictateFailed,
    ErrorCode::FileUnsupported,
    ErrorCode::FileDamaged,
    ErrorCode::FileProtected,
    ErrorCode::FileEmpty,
    ErrorCode::FileNoModel,
    ErrorCode::FileFailed,
    ErrorCode::FileCancelled,
];

/// No wildcard: a new code does not compile until it is listed here, then in [`ERROR_CODES`],
/// `events.jsonl` and the Swift test.
#[test]
fn error_codes_are_all_listed() {
    for code in ERROR_CODES {
        match code {
            ErrorCode::MicDenied
            | ErrorCode::SystemAudioDenied
            | ErrorCode::TapFailed
            | ErrorCode::NoAppSound
            | ErrorCode::OutputCaptured
            | ErrorCode::DeviceChanged
            | ErrorCode::DeviceMissing
            | ErrorCode::RecordingFailed
            | ErrorCode::AsrFailed
            | ErrorCode::AsrSkipped
            | ErrorCode::ModelMissing
            | ErrorCode::BadCommand
            | ErrorCode::DiarizeFailed
            | ErrorCode::RetranscribeFailed
            | ErrorCode::WakeTestFailed
            | ErrorCode::DictateFailed
            | ErrorCode::FileUnsupported
            | ErrorCode::FileDamaged
            | ErrorCode::FileProtected
            | ErrorCode::FileEmpty
            | ErrorCode::FileNoModel
            | ErrorCode::FileFailed
            | ErrorCode::FileCancelled => {}
        }
    }
}
