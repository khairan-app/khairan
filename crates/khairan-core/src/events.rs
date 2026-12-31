//! Événements émis par le cœur (l'app les relaie à la WebView et aux notifications).

use crate::model::{MemoSummary, Request, Segment};
use serde::Serialize;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Levels {
    pub me: f64,
    pub them: f64,
}

/// Appel en cours dans une app de visio surveillée (le plus récent s'il y en a plusieurs).
#[derive(Debug, Clone, Serialize, Default, PartialEq)]
pub struct CallState {
    pub active: bool,
    pub app: Option<String>,
    pub app_name: Option<String>,
    pub title: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct LiveState {
    pub state: String,
    pub meeting: Option<crate::model::Meeting>,
    pub levels: Levels,
    pub aside: bool,
    /// Micro coupé dans Khairan : vos paroles ne sont pas transcrites.
    pub mic_muted: bool,
    pub sidecar: String,
    pub last_error: Option<String>,
    /// What is transcribed, when it is not what the user expects and nothing failed: nobody yet, while the live model is
    /// downloaded (`model_missing`), until the first sentence; more than the call, when the system does not hand over the
    /// sound of its app alone (`output_captured`), until the meeting ends; the user alone, when no call app plays anything yet
    /// (`no_app_sound`), until the others are heard.
    pub capture_notice: Option<String>,
    pub pending_requests: i64,
    /// Appel détecté (l'écoute ne démarre jamais toute seule).
    pub call: CallState,
    /// The call the meeting started from has ended and listening goes on: the message « L’appel est
    /// terminé. Khairan écoute toujours. » stays on the Live screen and the island until the user
    /// stops listening or closes it (#1291).
    pub call_ended: bool,
    /// The meeting being listened to keeps its audio once it ends (D-004): shown while on.
    pub keep_audio: bool,
    /// Recorder inside the app (a phone): seconds of sound recorded so far, pauses left out.
    pub recorded_s: Option<f64>,
    /// Recorder inside the app: paused by something else than the user, until they resume.
    pub interrupted: Option<Interruption>,
    /// Recorder inside the app: seconds of sound the phone still has room for, `null` when there is enough.
    pub space_left_s: Option<f64>,
    /// Recorder inside the app: how far the text of a stopped meeting is, `null` when none is being written.
    pub writing: Option<Writing>,
}

/// The text of a stopped meeting being written from its recording, in seconds of sound.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Writing {
    pub meeting_id: String,
    /// The text is there: its speakers are being told apart, which says nothing of where it stands.
    pub speakers: bool,
    pub done_s: f64,
    pub total_s: f64,
}

/// What took the microphone from a meeting being recorded.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Interruption {
    /// `call`, `app` or `microphone` ([`khairan_protocol::INTERRUPTIONS`]).
    pub reason: String,
    /// The second of the recording it stopped at.
    pub at_s: f64,
}

impl Default for LiveState {
    fn default() -> Self {
        LiveState {
            state: "idle".into(),
            meeting: None,
            levels: Levels { me: -90.0, them: -90.0 },
            aside: false,
            mic_muted: false,
            sidecar: "stopped".into(),
            last_error: None,
            capture_notice: None,
            pending_requests: 0,
            call: CallState::default(),
            call_ended: false,
            keep_audio: false,
            recorded_s: None,
            interrupted: None,
            space_left_s: None,
            writing: None,
        }
    }
}

/// Payload of `steno://navigate`, sent by the desktop app to a window already open.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Navigate {
    pub route: String,
}

/// Size of a camera notch, in logical points.
#[derive(Debug, Clone, Copy, Serialize, PartialEq)]
pub struct Notch {
    pub width: f64,
    pub height: f64,
}

/// Payload of `steno://island`, sent by the macOS app to its island window.
#[derive(Debug, Clone, Copy, Serialize, PartialEq)]
pub struct IslandState {
    pub expanded: bool,
    /// The camera notch the island merges with.
    pub notch: Option<Notch>,
}

/// What a write did to a note (`steno://memos`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum MemoChangeKind {
    /// The note was created or its body changed (its first line and excerpt may have too).
    Body,
    /// Its title, project, confidentiality or tags changed; or, with no `id`, several notes did.
    Meta,
    /// It was deleted.
    Deleted,
}

/// Payload of `steno://memos`: which note changed, how, and its summary as stored now, so a list
/// can update its row without reading the note again. `id: None` (and no `memo`): several notes
/// changed at once (a project made confidential, merged or deleted, notes flagged by a reference
/// to confidential content); the lists read again.
///
/// The summary goes only where every note may already be read with `list_memos`, confidential
/// ones included as in the user's own lists: the desktop app's main window (not the menu bar
/// panel nor the island) and the event stream of `steno serve`, behind its token.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MemosChanged {
    pub id: Option<i64>,
    pub change: MemoChangeKind,
    pub memo: Option<MemoSummary>,
    /// The `writeId` the `create_memo` or `update_memo` that made this change was given, `None`
    /// otherwise: an editor tells its own saves from another window's, even within the same second
    /// (#1125).
    pub write_id: Option<i64>,
    /// The write changed what the note cites (a reference added or removed; a new note that cites
    /// something): a « Cité dans » list open elsewhere reads again only then, not at every
    /// autosave (#1094). `false` for a deletion and for several notes at once (the lists read
    /// again anyway).
    pub links_changed: bool,
}

impl MemosChanged {
    /// One note was created or changed: its summary as stored now.
    pub fn one(memo: MemoSummary, change: MemoChangeKind) -> MemosChanged {
        MemosChanged { id: Some(memo.id), change, memo: Some(memo), write_id: None, links_changed: false }
    }

    /// The note `id` was deleted.
    pub fn deleted(id: i64) -> MemosChanged {
        MemosChanged { id: Some(id), change: MemoChangeKind::Deleted, memo: None, write_id: None, links_changed: false }
    }

    /// Several notes changed: the lists read again.
    pub fn many() -> MemosChanged {
        MemosChanged { id: None, change: MemoChangeKind::Meta, memo: None, write_id: None, links_changed: false }
    }
}

/// State of an in-progress or just-finished voice dictation (`steno://dictation`, #1083).
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct DictationStatus {
    pub id: Option<String>,
    /// `"idle" | "recording" | "transcribing" | "done" | "empty" | "error"`.
    pub state: String,
    /// Open note targeted by « Dicter ici », or the newly created note once `state == "done"`.
    pub memo_id: Option<i64>,
    /// Transcribed text once `done` (never set for standalone confidential notes; stripped for
    /// non-main windows when `confidential` is true).
    pub text: Option<String>,
    /// Whether the resulting note is confidential.
    pub confidential: bool,
    /// Localized error message when `state == "error"`.
    pub error: Option<String>,
    /// Microphone level in dBFS while `recording` (`None` otherwise).
    pub level: Option<f64>,
}

impl Default for DictationStatus {
    fn default() -> Self {
        DictationStatus { id: None, state: "idle".into(), memo_id: None, text: None, confidential: false, error: None, level: None }
    }
}

#[derive(Debug, Clone)]
pub enum CoreEvent {
    Live(LiveState),
    /// Voice dictation state change (`steno://dictation`, #1083).
    Dictation(DictationStatus),
    Segment(Segment),
    /// Phrase retirée de la transcription (jamais dite).
    SegmentDeleted {
        meeting_id: String,
        id: i64,
    },
    Request(Request),
    Report {
        meeting_id: String,
        version: i64,
    },
    MeetingsChanged,
    /// « Tout supprimer » emptied the database: a window that keeps a text of the user's aside
    /// (the quick capture's draft, #1179) forgets it.
    DataDeleted,
    /// Notes outside meetings were written, changed, tagged or deleted: which one and how, or
    /// several at once ([`MemosChanged`]).
    Memos(MemosChanged),
    /// The user stopped listening and the window offering context and the summary is to be shown:
    /// the app brings the main window forward, which takes the request (`take_stop_prompt`).
    StopPrompt,
    /// A double-press shortcut watched by the sidecar went down or up. Internal: the app runs the
    /// action, the UI never sees it.
    Hotkey {
        id: String,
        pressed: bool,
    },
    /// Notification système à afficher (titre, corps, route à ouvrir au clic).
    Notify {
        title: String,
        body: String,
        route: Option<String>,
    },
    /// The call the meeting started from ended while listening goes on (#1291): a notification
    /// with a « Arrêter l’écoute » button, which stops listening only for the notice `notice`.
    CallEndNotify {
        notice: u64,
        title: String,
        body: String,
    },
    /// Une commande vocale vient d'être détectée. `played` : le sidecar a déjà joué le signal
    /// (sinon l'app peut le jouer elle-même).
    CommandDetected {
        played: bool,
    },
    /// État des mises à jour (nouvelle version, installation en cours ou terminée).
    Update(crate::updates::UpdateStatus),
    /// Settings saved: the other windows (menu bar panel) and the native menu follow the
    /// language, wake word and shortcuts.
    SettingsChanged(Box<crate::settings::Settings>),
    /// Download of the local summary model: progress, check, end.
    LocalModel(crate::local_model::Download),
    /// Recording import: progress, then its end (`crate::recording_import`).
    RecordingImport(crate::recording_import::RecordingImport),
    /// A note of the meeting was added or deleted elsewhere than in the notepad showing it (voice,
    /// "mark this moment" shortcut, island, another window): the notepad reads them again.
    Notes {
        meeting_id: String,
    },
    /// Sentences of a meeting were corrected, hidden, deleted or added on another of the user's devices:
    /// its transcript, when it is on screen, is read again.
    Transcript {
        meeting_id: String,
    },
    /// A link between notes and a folder on disk changed state, or a pass of it synced something
    /// (`steno://memo-sync`, main window only, #1245).
    MemoSync(crate::model::MemoSyncLink),
    /// The sync between the user's own devices changed: the whole state (`steno://device-sync`, main
    /// window only: it names the user's devices and their addresses).
    DeviceSync(Box<crate::model::DeviceSyncStatus>),
}

impl CoreEvent {
    /// Nom et charge de l'événement envoyé à l'interface (docs/contracts.md §5), ou `None`
    /// pour les événements internes (notifications système, retour sonore).
    pub fn to_wire(&self) -> Option<(&'static str, serde_json::Value)> {
        Some(match self {
            CoreEvent::Live(st) => ("steno://live", serde_json::to_value(st).ok()?),
            CoreEvent::Dictation(st) => ("steno://dictation", serde_json::to_value(st).ok()?),
            CoreEvent::Segment(s) => ("steno://segment", serde_json::to_value(s).ok()?),
            CoreEvent::SegmentDeleted { meeting_id, id } => {
                ("steno://segment_deleted", serde_json::json!({ "meeting_id": meeting_id, "id": id }))
            }
            CoreEvent::Request(r) => ("steno://request", serde_json::to_value(r).ok()?),
            CoreEvent::Report { meeting_id, version } => {
                ("steno://report", serde_json::json!({ "meeting_id": meeting_id, "version": version }))
            }
            CoreEvent::MeetingsChanged => ("steno://meetings", serde_json::Value::Null),
            CoreEvent::DataDeleted => ("steno://data-deleted", serde_json::Value::Null),
            CoreEvent::Memos(c) => ("steno://memos", serde_json::to_value(c).ok()?),
            CoreEvent::StopPrompt => ("steno://stop-prompt", serde_json::Value::Null),
            CoreEvent::Update(u) => ("steno://update", serde_json::to_value(u).ok()?),
            CoreEvent::SettingsChanged(s) => ("steno://settings", serde_json::to_value(s).ok()?),
            CoreEvent::LocalModel(d) => ("steno://local-model", serde_json::to_value(d).ok()?),
            CoreEvent::RecordingImport(r) => ("steno://recording-import", serde_json::to_value(r).ok()?),
            CoreEvent::Notes { meeting_id } => ("steno://notes", serde_json::json!({ "meeting_id": meeting_id })),
            CoreEvent::Transcript { meeting_id } => ("steno://transcript", serde_json::json!({ "meeting_id": meeting_id })),
            CoreEvent::MemoSync(l) => ("steno://memo-sync", serde_json::to_value(l).ok()?),
            CoreEvent::DeviceSync(s) => ("steno://device-sync", serde_json::to_value(s).ok()?),
            CoreEvent::Notify { .. } | CoreEvent::CallEndNotify { .. } | CoreEvent::CommandDetected { .. } | CoreEvent::Hotkey { .. } => {
                return None;
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_deleted_note_goes_on_the_wire_with_its_id_only() {
        assert_eq!(
            CoreEvent::Memos(MemosChanged::deleted(7)).to_wire(),
            Some(("steno://memos", json!({ "id": 7, "change": "deleted", "memo": null, "write_id": null, "links_changed": false })))
        );
        assert_eq!(
            CoreEvent::Memos(MemosChanged::many()).to_wire(),
            Some(("steno://memos", json!({ "id": null, "change": "meta", "memo": null, "write_id": null, "links_changed": false })))
        );
    }
}
