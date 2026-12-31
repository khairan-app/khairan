//! Core → sidecar messages.

use crate::types::{HotkeyBinding, InsertMode, RetranscribeItem, WatchApp};
use serde::{Deserialize, Serialize};

/// Command sent by the core (`"cmd"` field). Device fields are `null` for the system default.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum SidecarCommand {
    /// Call apps to watch.
    Watch {
        apps: Vec<WatchApp>,
    },
    /// Global shortcuts the sidecar watches: only double presses (`"Alt+Alt"`), the others stay
    /// with the app. Replaces the previous list; empty means none.
    Hotkeys {
        keys: Vec<HotkeyBinding>,
    },
    Start {
        vocabulary: Vec<String>,
        silence_ms: u32,
        keep_audio: bool,
        audio_dir: String,
        /// Apps whose sound is captured (empty: every watched app).
        #[serde(default)]
        apps: Vec<String>,
        /// Microphone id (`None`: the system default).
        #[serde(default)]
        input_device: Option<String>,
        /// In-person meeting: microphone only, no app capture and no echo cancellation.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        room: bool,
        /// Spoken language hint for the live recognizer (ISO code, e.g. `fr`, `en`).
        #[serde(default, skip_serializing_if = "String::is_empty")]
        language: String,
        /// Recorder inside the app (a phone): the second of the recording its text stands at. The
        /// recorder writes the text of the file from there, and tells every time in seconds of the file.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        text_from: Option<f64>,
    },
    /// Changes the microphone (during the capture or for the next `start`).
    SetInput {
        device: Option<String>,
    },
    /// Asks for the device list.
    Devices,
    /// Plays one of [`crate::SOUNDS`] on an output (`None`: the default output).
    Play {
        sound: String,
        device: Option<String>,
    },
    Stop,
    Aside {
        on: bool,
    },
    /// Mutes (or unmutes) the microphone in Sténo.
    Mute {
        on: bool,
    },
    /// Pauses the capture (nothing is transcribed).
    Pause,
    Resume,
    /// Records for `seconds`, within [`crate::WAKE_TEST_SECONDS`], and transcribes what was heard.
    WakeTest {
        seconds: u32,
        /// Spoken language hint for that transcription outside a capture (ISO code, e.g. `fr`,
        /// `en`); during a capture, the sidecar uses the language of its `start`.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        language: String,
    },
    /// Starts dictating a note (#1083): samples stay in memory only, never written to disk.
    /// During a capture, the microphone channel emits silence to `me.wav` and no live `me`
    /// segments while keeping `them` running.
    DictateStart {
        id: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        language: String,
        #[serde(default)]
        vocabulary: Vec<String>,
        /// The text will be inserted where the cursor is (#1085): at `dictate_stop`, the sidecar
        /// remembers the app (on Windows, the window) in front.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        insert: bool,
    },
    /// Stops recording dictation `id` and transcribes the collected speech (#1083).
    DictateStop {
        id: String,
    },
    /// Cancels dictation `id` and drops its audio without transcribing (#1083); stops an
    /// `insert_text` of it that is still typing.
    DictateCancel {
        id: String,
    },
    /// Puts the text of dictation `id` where the cursor is, in the app (on Windows, the window) that was in front at its
    /// `dictate_stop` and in no other (#1085). `text` holds no control character (no line break, no
    /// tab) and at most [`crate::INSERT_TEXT_MAX_BYTES`]. Always answered by one `inserted`.
    InsertText {
        id: String,
        text: String,
        mode: InsertMode,
    },
    Diarize {
        meeting_id: String,
        audio_dir: String,
        /// Recording to analyze in `audio_dir`: `them.wav` (call, the default) or `me.wav`
        /// (in-person meeting).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        file: Option<String>,
        /// Also send a [`crate::Voiceprint`] per speaker.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        voiceprints: bool,
    },
    /// Recorder inside the app: writes the text a stopped meeting still lacks, from the second `from`
    /// of its recording to the end. Answered by `rest_segment`, `rest_progress` and one `rest_done`,
    /// or the error `rest_failed`. A `start` ends it: the capture goes on from where it stood.
    TranscribeRest {
        meeting_id: String,
        audio_dir: String,
        from: f64,
        silence_ms: u32,
        language: String,
        #[serde(default)]
        vocabulary: Vec<String>,
    },
    /// Recorder inside the app: the meeting was deleted, neither the rest of its text nor who speaks in it is
    /// wanted any more. Nothing answers.
    DropRest {
        meeting_id: String,
    },
    /// End-of-meeting transcription in a given language.
    Retranscribe {
        meeting_id: String,
        audio_dir: String,
        language: String,
        vocabulary: Vec<String>,
        items: Vec<RetranscribeItem>,
    },
    /// Transcribes an existing audio or video file (`docs/contracts.md` §2, "Recording import"):
    /// decoded to 16 kHz mono into [`crate::DECODED_FILE`] in `audio_dir`, cut by voice detection,
    /// transcribed with the end-of-meeting model in `language` (the live one when `live`), then
    /// diarized when `diarize`.
    /// Answered by `file_progress`, `file_segment` and one `file_done` (or a `file_*` error).
    TranscribeFile {
        request_id: String,
        /// Absolute path of the file to read (never written, never copied).
        file: String,
        /// Folder of the temporary decoded audio, created by the core and deleted by it.
        audio_dir: String,
        language: String,
        #[serde(default)]
        vocabulary: Vec<String>,
        #[serde(default)]
        diarize: bool,
        /// With `diarize`, also send a [`crate::Voiceprint`] per speaker.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        voiceprints: bool,
        /// The recording of a meeting, to be written as it would have been live: the end-of-meeting model goes over it next.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        live: bool,
    },
    /// Stops the transcription of a file: the sidecar answers `file_cancelled` and sends nothing
    /// more for it.
    CancelFile {
        request_id: String,
    },
    Permissions,
    /// Shows the system prompt of a permission (one of [`crate::PERMISSION_KINDS`]).
    RequestPermission {
        kind: String,
    },
    /// Calendar events between two ISO 8601 instants.
    CalendarEvents {
        #[serde(skip_serializing_if = "Option::is_none")]
        from: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        to: Option<String>,
    },
    Shutdown,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wire_format() {
        let c = serde_json::to_string(&SidecarCommand::Aside { on: true }).unwrap();
        assert_eq!(c, r#"{"cmd":"aside","on":true}"#);
        let w = serde_json::to_string(&SidecarCommand::Watch {
            apps: vec![WatchApp { id: "slack".into(), name: "Slack".into(), bundles: vec!["com.tinyspeck.slackmacgap".into()] }],
        })
        .unwrap();
        assert_eq!(w, r#"{"cmd":"watch","apps":[{"id":"slack","name":"Slack","bundles":["com.tinyspeck.slackmacgap"]}]}"#);
        assert_eq!(serde_json::to_string(&SidecarCommand::Stop).unwrap(), r#"{"cmd":"stop"}"#);
        let h = r#"{"cmd":"hotkeys","keys":[{"id":"aside","keys":"Alt+Alt","hold":true}]}"#;
        let hotkeys = SidecarCommand::Hotkeys { keys: vec![HotkeyBinding { id: "aside".into(), keys: "Alt+Alt".into(), hold: true }] };
        assert_eq!(serde_json::to_string(&hotkeys).unwrap(), h);
        assert_eq!(serde_json::from_str::<SidecarCommand>(h).unwrap(), hotkeys);
        let none = r#"{"cmd":"hotkeys","keys":[]}"#;
        assert_eq!(serde_json::to_string(&SidecarCommand::Hotkeys { keys: vec![] }).unwrap(), none);
        assert_eq!(serde_json::from_str::<SidecarCommand>(none).unwrap(), SidecarCommand::Hotkeys { keys: vec![] });
        let d = SidecarCommand::Diarize { meeting_id: "m".into(), audio_dir: "/a".into(), file: None, voiceprints: false };
        assert_eq!(serde_json::to_string(&d).unwrap(), r#"{"cmd":"diarize","meeting_id":"m","audio_dir":"/a"}"#);
        let c = SidecarCommand::CalendarEvents { from: None, to: None };
        assert_eq!(serde_json::to_string(&c).unwrap(), r#"{"cmd":"calendar_events"}"#);
        let f = SidecarCommand::TranscribeFile {
            request_id: "r1".into(),
            file: "/rec/point.m4a".into(),
            audio_dir: "/cache/import-r1".into(),
            language: "fr".into(),
            vocabulary: vec![],
            diarize: true,
            voiceprints: false,
            live: false,
        };
        assert_eq!(
            serde_json::to_string(&f).unwrap(),
            r#"{"cmd":"transcribe_file","request_id":"r1","file":"/rec/point.m4a","audio_dir":"/cache/import-r1","language":"fr","vocabulary":[],"diarize":true}"#
        );
        let c = SidecarCommand::CancelFile { request_id: "r1".into() };
        assert_eq!(serde_json::to_string(&c).unwrap(), r#"{"cmd":"cancel_file","request_id":"r1"}"#);
        let dropped = SidecarCommand::DropRest { meeting_id: "m1".into() };
        assert_eq!(serde_json::to_string(&dropped).unwrap(), r#"{"cmd":"drop_rest","meeting_id":"m1"}"#);
        let ds = SidecarCommand::DictateStart { id: "d-1".into(), language: "fr".into(), vocabulary: vec!["Hublot".into()], insert: false };
        assert_eq!(serde_json::to_string(&ds).unwrap(), r#"{"cmd":"dictate_start","id":"d-1","language":"fr","vocabulary":["Hublot"]}"#);
        assert_eq!(
            serde_json::to_string(&SidecarCommand::DictateStop { id: "d-1".into() }).unwrap(),
            r#"{"cmd":"dictate_stop","id":"d-1"}"#
        );
        assert_eq!(
            serde_json::to_string(&SidecarCommand::DictateCancel { id: "d-1".into() }).unwrap(),
            r#"{"cmd":"dictate_cancel","id":"d-1"}"#
        );
    }

    /// Voiceprints are asked for by name: left out otherwise, so the lines sent today do not change.
    #[test]
    fn voiceprints_are_written_only_when_asked_for() {
        let d = SidecarCommand::Diarize { meeting_id: "m".into(), audio_dir: "/a".into(), file: None, voiceprints: true };
        let line = r#"{"cmd":"diarize","meeting_id":"m","audio_dir":"/a","voiceprints":true}"#;
        assert_eq!(serde_json::to_string(&d).unwrap(), line);
        assert_eq!(serde_json::from_str::<SidecarCommand>(line).unwrap(), d);
    }

    #[test]
    fn wake_test_carries_the_live_language() {
        let w = SidecarCommand::WakeTest { seconds: 8, language: "en".into() };
        assert_eq!(serde_json::to_string(&w).unwrap(), r#"{"cmd":"wake_test","seconds":8,"language":"en"}"#);
        // An empty language is left out, as in `start`.
        let w = SidecarCommand::WakeTest { seconds: 8, language: String::new() };
        assert_eq!(serde_json::to_string(&w).unwrap(), r#"{"cmd":"wake_test","seconds":8}"#);
        assert_eq!(serde_json::from_str::<SidecarCommand>(r#"{"cmd":"wake_test","seconds":8}"#).unwrap(), w);
    }

    #[test]
    fn start_carries_the_live_language() {
        let start = |language: &str| SidecarCommand::Start {
            vocabulary: vec![],
            silence_ms: 1000,
            keep_audio: true,
            audio_dir: "/tmp/m".into(),
            apps: vec![],
            input_device: None,
            room: false,
            language: language.into(),
            text_from: None,
        };
        let c = serde_json::to_string(&start("en")).unwrap();
        assert!(c.ends_with(r#""input_device":null,"language":"en"}"#), "{c}");
        // An empty language is left out, so the sidecar keeps its default.
        let c = serde_json::to_string(&start("")).unwrap();
        assert!(!c.contains("language"), "{c}");
    }

    #[test]
    fn a_recorder_inside_the_app_is_told_where_the_text_stands() {
        let start = r#"{"cmd":"start","vocabulary":[],"silence_ms":800,"keep_audio":true,"audio_dir":"/a","apps":[],"input_device":null,"room":true,"language":"fr","text_from":12.5}"#;
        let read = serde_json::from_str::<SidecarCommand>(start).unwrap();
        assert!(matches!(read, SidecarCommand::Start { text_from: Some(t), .. } if t == 12.5));
        assert_eq!(serde_json::to_string(&read).unwrap(), start);
        let rest = r#"{"cmd":"transcribe_rest","meeting_id":"m","audio_dir":"/a","from":0.0,"silence_ms":800,"language":"fr","vocabulary":["Cygne"]}"#;
        assert_eq!(serde_json::to_string(&serde_json::from_str::<SidecarCommand>(rest).unwrap()).unwrap(), rest);
    }
}
