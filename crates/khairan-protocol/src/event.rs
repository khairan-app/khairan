//! Sidecar → core messages.

use crate::types::{AudioDevice, CalendarEvent, CalendarSourceStatus, RetranscribedItem, Turn, Voiceprint};
use serde::de::IgnoredAny;
use serde::{Deserialize, Deserializer, Serialize};

/// Event sent by a sidecar (`"type"` field), parsed leniently: missing optional fields take
/// their default, unknown fields are ignored and an unknown `type` gives [`SidecarEvent::Unknown`].
/// Permission states, channels, capture states and error codes stay strings so that a value
/// this version does not know never makes the whole line unreadable.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SidecarEvent {
    Ready {
        #[serde(default)]
        version: String,
        #[serde(default)]
        asr: String,
    },
    Permissions {
        #[serde(default)]
        microphone: String,
        #[serde(default)]
        system_audio: String,
        #[serde(default)]
        accessibility: String,
        #[serde(default)]
        calendar: String,
    },
    /// Call started or ended in a watched app.
    Call {
        active: bool,
        app: String,
        #[serde(default)]
        title: Option<String>,
    },
    /// Former format (Teams only), still accepted.
    TeamsCall {
        active: bool,
        #[serde(default)]
        title: Option<String>,
    },
    Segment {
        ts: String,
        #[serde(default)]
        t0: Option<f64>,
        #[serde(default)]
        t1: Option<f64>,
        channel: String,
        text: String,
        #[serde(default)]
        private: bool,
        /// Speaker recognized live by the sidecar (`S1`…), `them` channel only.
        #[serde(default)]
        speaker: Option<String>,
    },
    /// The aside started (`on`) or ended at the second `t` of the capture's recording (#1449).
    Aside {
        on: bool,
        t: f64,
    },
    Level {
        me: f64,
        them: f64,
    },
    /// Available microphones and outputs.
    Devices {
        #[serde(default)]
        inputs: Vec<AudioDevice>,
        #[serde(default)]
        outputs: Vec<AudioDevice>,
    },
    State {
        state: String,
    },
    /// Recorder inside the app: seconds of sound the recording holds, pauses left out.
    Recorded {
        t: f64,
    },
    /// Recorder inside the app: something else took the microphone. What was recorded is kept, the
    /// capture is paused, and only `resume` opens the microphone again.
    Interrupted {
        /// One of [`crate::INTERRUPTIONS`].
        #[serde(default)]
        reason: String,
    },
    /// Recorder inside the app: seconds of sound the phone still has room for. Said when little is left, and when there
    /// is enough again. At 0 the microphone is closed, and the meeting is over.
    Space {
        left: f64,
    },
    /// A sentence of a `transcribe_rest`, in seconds of the recording.
    RestSegment {
        #[serde(default)]
        meeting_id: String,
        ts: String,
        t0: f64,
        t1: f64,
        text: String,
        #[serde(default)]
        private: bool,
    },
    /// The second of the recording a `transcribe_rest` stands at, and its last one.
    RestProgress {
        #[serde(default)]
        meeting_id: String,
        #[serde(default)]
        done: f64,
        #[serde(default)]
        total: f64,
    },
    /// The whole recording has its text.
    RestDone {
        #[serde(default)]
        meeting_id: String,
    },
    WakeTest {
        text: String,
    },
    /// Dictation state change (`"recording"` or `"transcribing"`, #1083).
    Dictation {
        #[serde(default)]
        id: String,
        #[serde(default)]
        state: String,
    },
    /// End of a dictation: transcribed text (empty when nothing was understood, #1083).
    DictationDone {
        #[serde(default)]
        id: String,
        #[serde(default)]
        text: String,
    },
    /// Answer to `insert_text`: `outcome` is the name of an [`crate::InsertOutcome`] (#1085).
    Inserted {
        #[serde(default)]
        id: String,
        #[serde(default)]
        outcome: String,
    },
    Diarization {
        #[serde(default)]
        meeting_id: String,
        turns: Vec<Turn>,
        /// Only when the command asked for them, with the same labels as `turns`.
        #[serde(default, skip_serializing_if = "Vec::is_empty", deserialize_with = "readable_voiceprints")]
        voiceprints: Vec<Voiceprint>,
    },
    /// Answer to `calendar_events`.
    Calendar {
        #[serde(default)]
        events: Vec<CalendarEvent>,
        /// Linux and Windows: what became of each calendar file and address of this computer. The other sidecars do not say.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        sources: Vec<CalendarSourceStatus>,
    },
    Retranscription {
        #[serde(default)]
        meeting_id: String,
        #[serde(default)]
        items: Vec<RetranscribedItem>,
    },
    /// Progress of a `transcribe_file`: `done` of `total` seconds of the file through `stage`
    /// (one of [`crate::FILE_STAGES`]).
    FileProgress {
        #[serde(default)]
        request_id: String,
        #[serde(default)]
        stage: String,
        #[serde(default)]
        done: f64,
        #[serde(default)]
        total: f64,
    },
    /// A sentence of a `transcribe_file`, in seconds from the start of the file.
    FileSegment {
        #[serde(default)]
        request_id: String,
        t0: f64,
        t1: f64,
        text: String,
    },
    /// End of a `transcribe_file`: the file's length and its speaker turns (empty when diarization
    /// was not asked, found a single voice or failed).
    FileDone {
        #[serde(default)]
        request_id: String,
        #[serde(default)]
        duration: f64,
        #[serde(default)]
        turns: Vec<Turn>,
        /// Only when the command asked for them, with the same labels as `turns`.
        #[serde(default, skip_serializing_if = "Vec::is_empty", deserialize_with = "readable_voiceprints")]
        voiceprints: Vec<Voiceprint>,
    },
    Error {
        code: String,
        #[serde(default)]
        message: String,
        #[serde(default)]
        recoverable: bool,
    },
    /// A watched global shortcut went down (`pressed`) or up (`released`); only its id is sent,
    /// never a key.
    Hotkey {
        #[serde(default)]
        id: String,
        #[serde(default)]
        state: String,
    },
    /// Event type this version does not know.
    #[serde(other)]
    Unknown,
}

/// The voiceprints that decode: one that does not (or a value that is not a list) is left out,
/// never the message and its turns.
fn readable_voiceprints<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<Voiceprint>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Entry {
        Readable(Voiceprint),
        Unreadable(IgnoredAny),
    }
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Entries {
        List(Vec<Entry>),
        Other(IgnoredAny),
    }
    Ok(match Entries::deserialize(deserializer)? {
        Entries::List(list) => list.into_iter().filter_map(|e| if let Entry::Readable(v) = e { Some(v) } else { None }).collect(),
        Entries::Other(_) => vec![],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Voiceprint;

    fn parse(line: &str) -> SidecarEvent {
        serde_json::from_str(line).unwrap()
    }

    #[test]
    fn lenient_parsing() {
        let e = parse(
            r#"{"type":"segment","ts":"2026-11-26T10:41:12+01:00","t0":668.2,"t1":672.9,"channel":"me","text":"Sténo, cherche…","private":false,"extra":1}"#,
        );
        assert!(matches!(e, SidecarEvent::Segment { ref channel, speaker: None, .. } if channel == "me"));
        assert_eq!(parse(r#"{"type":"new_type","x":1}"#), SidecarEvent::Unknown);
        assert_eq!(parse(r#"{"type":"teams_call","active":true,"title":null}"#), SidecarEvent::TeamsCall { active: true, title: None });
        assert_eq!(
            parse(r#"{"type":"call","active":true,"app":"slack","title":"Huddle"}"#),
            SidecarEvent::Call { active: true, app: "slack".into(), title: Some("Huddle".into()) }
        );
        assert_eq!(
            parse(r#"{"type":"hotkey","id":"aside","state":"pressed"}"#),
            SidecarEvent::Hotkey { id: "aside".into(), state: "pressed".into() }
        );
        assert_eq!(parse(r#"{"type":"hotkey"}"#), SidecarEvent::Hotkey { id: String::new(), state: String::new() });
        assert_eq!(parse(r#"{"type":"ready"}"#), SidecarEvent::Ready { version: String::new(), asr: String::new() });
        assert_eq!(
            parse(r#"{"type":"file_progress","request_id":"r1","stage":"decode","done":12.5,"total":600}"#),
            SidecarEvent::FileProgress { request_id: "r1".into(), stage: "decode".into(), done: 12.5, total: 600.0 }
        );
        assert_eq!(
            parse(r#"{"type":"file_done","request_id":"r1"}"#),
            SidecarEvent::FileDone { request_id: "r1".into(), duration: 0.0, turns: vec![], voiceprints: vec![] }
        );
        assert_eq!(
            parse(r#"{"type":"dictation","id":"d-1","state":"recording"}"#),
            SidecarEvent::Dictation { id: "d-1".into(), state: "recording".into() }
        );
        assert_eq!(
            parse(r#"{"type":"dictation_done","id":"d-1","text":"Relire le devis."}"#),
            SidecarEvent::DictationDone { id: "d-1".into(), text: "Relire le devis.".into() }
        );
    }

    /// A voiceprint that does not decode is left out: the turns and the other voiceprints stay.
    #[test]
    fn an_unreadable_voiceprint_never_loses_the_turns() {
        let line = r#"{"type":"diarization","meeting_id":"m","turns":[{"t0":0,"t1":1,"speaker":"S1"}],"voiceprints":[
            {"speaker":"S1","model":"a","seconds":2,"vector":[1,null]},
            {"speaker":"S2","model":"a","seconds":2,"vector":[0.6,0.8]},
            {"speaker":"S3"}, 7]}"#;
        let SidecarEvent::Diarization { turns, voiceprints, .. } = serde_json::from_str(line).unwrap() else { panic!("not a diarization") };
        assert_eq!(turns.len(), 1);
        assert_eq!(voiceprints, vec![Voiceprint { speaker: "S2".into(), model: "a".into(), seconds: 2.0, vector: vec![0.6, 0.8] }]);
        for other in ["null", "5", r#""x""#, "{}"] {
            let line = format!(r#"{{"type":"file_done","request_id":"r","turns":[],"voiceprints":{other}}}"#);
            let SidecarEvent::FileDone { voiceprints, .. } = serde_json::from_str(&line).unwrap() else { panic!("not file_done") };
            assert!(voiceprints.is_empty(), "{other}");
        }
    }

    /// A voiceprint is personal data: `{:?}` (a log line, a panic) never holds its numbers.
    #[test]
    fn debug_output_never_holds_the_vector() {
        let v = Voiceprint { speaker: "S1".into(), model: "a".into(), seconds: 2.0, vector: vec![0.125, 0.875] };
        let out = format!("{v:?}");
        assert!(!out.contains("0.125") && !out.contains("0.875"), "{out}");
        assert!(out.contains("S1"), "{out}");
    }

    #[test]
    fn the_state_of_each_calendar_is_optional() {
        let without: SidecarEvent = serde_json::from_str(r#"{"type":"calendar","events":[]}"#).unwrap();
        assert_eq!(without, SidecarEvent::Calendar { events: vec![], sources: vec![] });
        let line = r#"{"type":"calendar","events":[],"sources":[{"id":"0a1b","name":"Équipe","state":"unreachable"}]}"#;
        let SidecarEvent::Calendar { sources, .. } = serde_json::from_str(line).unwrap() else { panic!() };
        assert_eq!((sources[0].id.as_str(), sources[0].state.as_str()), ("0a1b", "unreachable"));
    }
}
