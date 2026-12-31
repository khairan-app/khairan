//! Session en direct : pilote le sidecar audio, le cycle de vie des réunions, l'écriture
//! des segments, l'anti-écho, le mot d'appel et l'aparté (PLAN §5.1, §6, §7.1).

mod calendar;
mod call_end;
#[cfg(test)]
mod call_end_tests;
mod commands;
mod dictation;
#[cfg(test)]
mod dictation_here_tests;
#[cfg(test)]
mod dictation_tests;
mod events;
mod from_recording;
#[cfg(test)]
#[cfg(unix)]
mod from_recording_tests;
mod post_meeting;
mod recorder;
#[cfg(test)]
mod recorder_tests;
mod recording;
#[cfg(test)]
mod resume_tests;
mod session;
#[cfg(test)]
mod stop_tests;
#[cfg(test)]
mod tests;

pub use crate::sidecar::{InAppRecorder, RecorderChannels};
pub(crate) use from_recording::{NoModel, write_from_recording};
pub(crate) use post_meeting::{diarize, retranscribe, voice_at};
pub(crate) use recorder::transcribe_rest;

/// What a diarization answers: its turns, and the voiceprints asked for.
pub(crate) type Diarized = (Vec<Turn>, Vec<khairan_protocol::Voiceprint>);
pub(crate) use recording::{MAX_SECONDS, aside_spans, open_samples, recorded_from as recording_starts_at};
pub(crate) use session::inferred_title;

use crate::core::{Inner, create_request};
use crate::echo::EchoFilter;
use crate::events::{CoreEvent, Levels};
use crate::model::{Meeting, Segment};
use crate::sidecar::{RetranscribeItem, RetranscribedItem, SidecarCommand, SidecarEvent, SidecarProcess, Turn};
use crate::wake::Detector;
use crate::wake::assembler::{Assembled, CommandAssembler, Utterance};
use crate::{db::NewSegment, now_iso};
use anyhow::{Context, Result, anyhow, bail};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{mpsc, oneshot};

/// Commande de lancement du sidecar.
#[derive(Debug, Clone)]
pub struct SidecarSpec {
    pub program: String,
    pub args: Vec<String>,
}

/// `runtime` key of the capture of a running Khairan (see [`CaptureRecord`]).
pub(crate) const CAPTURE_KEY: &str = "capture";

/// What `runtime.capture` holds (`docs/contracts.md` §1).
#[derive(Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct CaptureRecord {
    /// The process that wrote it: what it says ends with it.
    pub(crate) pid: u32,
    /// `LiveState.sidecar`, or `none` for a process that runs no helper.
    pub(crate) state: String,
    /// The reason of the `error` state.
    pub(crate) error: Option<String>,
    /// The helper program that process runs.
    pub(crate) helper: Option<String>,
}

/// Kept until the meeting ends: its language changed while it was recorded.
pub(crate) fn text_again_key(meeting_id: &str) -> String {
    format!("text_again:{meeting_id}")
}

pub(crate) enum LiveCmd {
    /// `in_person` : réunion en présentiel (micro seul).
    Start {
        title: Option<String>,
        in_person: bool,
        /// Project of the new meeting (or of the planned meeting picked up).
        project_id: Option<i64>,
        reply: oneshot::Sender<Result<Meeting>>,
    },
    /// Listens to the planned meeting `id`, whatever its time, and to no other. With the recorder inside the app, `Start` never
    /// takes up a planned one: the screen names the meeting it records.
    StartPlanned {
        id: String,
        in_person: bool,
        reply: oneshot::Sender<Result<Meeting>>,
    },
    /// The user asked to listen to the last stopped meeting again.
    Resume {
        meeting_id: String,
        reply: oneshot::Sender<Result<Meeting>>,
    },
    /// The user asked to go on with the meeting this start found live, and closed.
    ResumeLeft {
        reply: oneshot::Sender<Result<Meeting>>,
    },
    Stop {
        reply: oneshot::Sender<Result<()>>,
    },
    /// The « Arrêter l’écoute » button of the call-end notice (#1291): stops listening only when
    /// `notice` is still the notice of the meeting listened to. The reply says whether it did.
    StopCallEnd {
        notice: u64,
        reply: oneshot::Sender<Result<bool>>,
    },
    /// The user closed the call-end message (#1291): hidden, but its notification still stops.
    DismissCallEnd {
        reply: oneshot::Sender<Result<()>>,
    },
    /// Aside on or off. Ignored outside a meeting: it must not carry into the next one.
    Aside(bool),
    /// Flips the session's own aside flag (`khairan-app --aside`); ignored outside a meeting.
    ToggleAside,
    /// Coupe (ou rétablit) le micro dans Khairan.
    Mute(bool),
    /// Pause / reprise de l'écoute (la réunion continue, rien n'est transcrit).
    Pause(bool),
    NextConfidential(bool),
    NextLanguage(Option<String>),
    /// Arrêt demandé à la voix ou par une demande tapée (« arrête l'écoute »).
    StopRequested,
    SettingsChanged,
    /// The process that held the heartbeat is gone: close the meeting it left live.
    CloseStale,
    WakeTest {
        seconds: u32,
        reply: oneshot::Sender<Result<String>>,
    },
    DictateStart {
        memo_id: Option<i64>,
        hold: bool,
        reply: oneshot::Sender<Result<crate::events::DictationStatus>>,
    },
    DictateHere {
        hold: bool,
        reply: oneshot::Sender<Result<crate::events::DictationStatus>>,
    },
    DictateStop {
        reply: oneshot::Sender<Result<()>>,
    },
    DictateCancel {
        reply: oneshot::Sender<Result<()>>,
    },
    DictateHandOver {
        id: String,
        reply: oneshot::Sender<Result<()>>,
    },
    Diarize {
        meeting_id: String,
        reply: oneshot::Sender<Result<Diarized>>,
    },
    /// Événements du calendrier entre deux instants (ISO 8601).
    Calendar {
        from: Option<String>,
        to: Option<String>,
        reply: oneshot::Sender<Result<Vec<crate::planning::CalendarEvent>>>,
    },
    Retranscribe {
        meeting_id: String,
        language: String,
        items: Vec<RetranscribeItem>,
        reply: oneshot::Sender<Result<Vec<RetranscribedItem>>>,
    },
    /// The text a stopped meeting still lacks (the recorder inside the app).
    TranscribeRest {
        meeting_id: String,
        reply: oneshot::Sender<Result<()>>,
    },
    /// The meeting was deleted: neither its text nor its speakers are wanted any more (the recorder inside the app).
    DropRest {
        meeting_id: String,
    },
    /// The recording of a meeting that is over, to transcribe. `events` hears what the sidecar says of it, and is dropped once
    /// nobody transcribes it: a meeting is listened to, or the sidecar is gone.
    TranscribeFile {
        id: String,
        request: SidecarCommand,
        events: mpsc::UnboundedSender<SidecarEvent>,
    },
    /// The file asked for under this id is not wanted any more.
    CancelFile {
        id: String,
    },
    /// Redemande l'état des permissions au sidecar.
    RefreshPermissions,
    /// Déclenche l'invite système d'un droit.
    RequestPermission(String),
    Shutdown,
}

#[derive(Clone)]
pub(crate) struct LiveHandle {
    tx: mpsc::UnboundedSender<LiveCmd>,
}

impl LiveHandle {
    pub(crate) fn send(&self, cmd: LiveCmd) -> bool {
        self.tx.send(cmd).is_ok()
    }
}

/// Délai avant de clore la commande d'aparté après le relâchement du raccourci.
const ASIDE_GRACE: Duration = Duration::from_millis(2500);
/// Minimum wait after the last private sentence before closing the aside request: the call
/// channel's copy of a loudspeaker echo arrives within it and takes the echo out of the request
/// (issue #228), the same guard as for a spoken stop command.
const ASIDE_ECHO_GUARD: Duration = crate::wake::assembler::STOP_FLUSH_AFTER;

/// Everyone heard by the only microphone of an in-person meeting, until the speakers are told apart.
const ROOM_SPEAKER: &str = "Salle";

/// Whose the sentences of a channel are, until the speakers are told apart.
fn speaker_of(m: &Meeting, me: bool) -> &'static str {
    match (me, m.in_person()) {
        (true, true) => ROOM_SPEAKER,
        (true, false) => "Moi",
        (false, _) => "Eux",
    }
}

/// A transcribed sentence received from the sidecar (`SidecarEvent::Segment`).
struct IncomingSegment<'a> {
    ts: String,
    t0: Option<f64>,
    t1: Option<f64>,
    channel: &'a str,
    text: &'a str,
    private: bool,
    /// Speaker recognized live on the "them" channel (`S3`).
    live_speaker: Option<&'a str>,
}

struct Session {
    inner: Arc<Inner>,
    sidecar: Option<SidecarProcess>,
    events: Option<mpsc::UnboundedReceiver<SidecarEvent>>,
    meeting: Option<Meeting>,
    capturing: bool,
    /// Open only after this Start is acknowledged; remains open during Stop drain.
    accepting_segments: bool,
    /// Stop sent, sidecar still draining: the published state stays `processing`.
    ending: bool,
    detector: Detector,
    assembler: CommandAssembler,
    echo: EchoFilter,
    echo_ids: HashSet<i64>,
    aside: bool,
    aside_buf: Vec<(i64, String)>,
    aside_flush_at: Option<Instant>,
    end_at: Option<Instant>,
    /// The meeting being ended was stopped by the user.
    user_stop: bool,
    /// The phone has no room left for the recording: the meeting ends by itself.
    no_space: bool,
    unsaved: recorder::Unsaved,
    /// What is said in the meeting listened to and may be in its recording only.
    unwritten: from_recording::Unwritten,
    /// The recording that the sidecar transcribes for a job, and who hears of it.
    file: Option<(String, mpsc::UnboundedSender<SidecarEvent>)>,
    /// One was refused for lack of the transcription model, and nothing was written live since.
    file_lacks_model: bool,
    /// Appels en cours (app, titre), du plus ancien au plus récent.
    calls: Vec<(String, Option<String>)>,
    /// Micro demandé au sidecar (UID, `None` = défaut du système).
    input_device: Option<String>,
    next_confidential: bool,
    next_language: Option<String>,
    mic_muted: bool,
    paused: bool,
    wake_waiters: Vec<oneshot::Sender<Result<String>>>,
    diarize_waiters: HashMap<String, oneshot::Sender<Result<Diarized>>>,
    retranscribe_waiters: HashMap<String, oneshot::Sender<Result<Vec<RetranscribedItem>>>>,
    rest_waiters: HashMap<String, oneshot::Sender<Result<()>>>,
    calendar: calendar::CalendarRequests,
    restart_at: Option<Instant>,
    /// The program that listens is not there, or the system does not open it: the user was told.
    no_program: bool,
    /// What this session last wrote in `runtime.capture`.
    recorded_capture: Option<CaptureRecord>,
    /// The record that could not be written, and when it was last tried.
    capture_write_failed: Option<(CaptureRecord, Instant)>,
    backoff: Duration,
    t_offset: f64,
    t_max: f64,
    /// Added to the numbers of the speakers recognised live: after a resume, the sidecar counts them
    /// from one again, and an earlier label may already carry a name.
    speaker_offset: u32,
    levels: Levels,
    last_level_emit: Instant,
    /// A meeting left live by a crash is to be closed, as soon as this session records none.
    close_stale: bool,
    /// The meeting closed so, until another one begins.
    left: Option<String>,
    /// Notice of the live model's first download (a recoverable `model_missing`), shown in
    /// `capture_notice` until the first sentence proves the model is ready.
    model_notice: Option<String>,
    /// What is transcribed of the others when nothing failed (`no_app_sound`, `output_captured`), shown there too, once the
    /// model is ready.
    others_notice: Option<String>,
    /// Failure of the capture the user was told about (the sidecar stopped, a sentence was not
    /// saved), shown in `last_error` until a sentence is saved again.
    capture_failure: Option<String>,
    /// Failure that the sidecar last told, shown in `last_error` until another capture starts.
    sidecar_failure: Option<String>,
    /// What it said of the microphone, shown there too, until the microphone works again.
    mic_trouble: events::MicTrouble,
    /// Why it hears nobody but the user (no app plays anything yet, or its sound cannot be captured), until it does.
    others_unheard: Option<events::Unheard>,
    /// Ids of the double-press shortcuts last sent to the sidecar: it is trusted for these only.
    hotkey_ids: BTreeSet<String>,
    /// The double-press shortcuts last sent to the sidecar (`None` before the first time).
    sent_hotkeys: Option<Vec<khairan_protocol::HotkeyBinding>>,
    /// Last call apps sent to the sidecar to watch.
    sent_watch: Option<Vec<khairan_protocol::WatchApp>>,
    /// Shortcuts reported `pressed` and not yet `released`: released when the sidecar goes or their
    /// binding leaves the list.
    held_hotkeys: BTreeSet<String>,
    /// Active voice dictation (#1083), at most one at a time.
    dictation: Option<dictation::ActiveDictation>,
    next_dictation_id: u64,
    /// Text last delivered to a note editor, kept until a `hand_over_dictation` or the next dictation.
    dictation_undelivered: Option<dictation::UndeliveredDictation>,
    /// Follows the call of the meeting listened to, for the call-end notice (#1291).
    call_end: call_end::CallEndWatch,
    /// The call-end notice given for the meeting listened to, if it has not been withdrawn.
    call_end_notice: Option<CallEndNotice>,
    /// Number of the next call-end notice (the notification names it, so a late click is told apart).
    next_call_end_notice: u64,
}

/// First number of the call-end notices: the time in nanoseconds, so that a notice given by an
/// earlier launch never has the number of one given now.
fn call_end_first_number() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok().and_then(|d| u64::try_from(d.as_nanos()).ok()).unwrap_or(1)
}

/// The call-end notice given for the meeting listened to (#1291).
#[derive(Debug, Clone, PartialEq, Eq)]
struct CallEndNotice {
    id: u64,
    meeting_id: String,
    /// Shown on the Live screen and the island: false once the user closed the message.
    shown: bool,
}

/// `close_stale`: close a meeting left live by a crash. False when another process (the app)
/// is running and still records that meeting ([`LiveCmd::CloseStale`] follows if it goes away).
pub(crate) fn spawn(inner: Arc<Inner>, close_stale: bool) -> LiveHandle {
    let (tx, rx) = mpsc::unbounded_channel();
    let mut s = Session::new(inner, close_stale);
    let tasks = s.inner.tasks.clone();
    tasks.spawn(async move { s.run(rx).await });
    LiveHandle { tx }
}

impl Session {
    fn new(inner: Arc<Inner>, close_stale: bool) -> Self {
        let detector = Detector::new(&inner.settings().voice);
        Session {
            inner,
            sidecar: None,
            events: None,
            meeting: None,
            capturing: false,
            accepting_segments: false,
            ending: false,
            detector,
            assembler: CommandAssembler::new(),
            echo: EchoFilter::new(),
            echo_ids: HashSet::new(),
            aside: false,
            aside_buf: vec![],
            aside_flush_at: None,
            end_at: None,
            user_stop: false,
            no_space: false,
            unsaved: Default::default(),
            unwritten: Default::default(),
            file: None,
            file_lacks_model: false,
            calls: vec![],
            input_device: None,
            next_confidential: false,
            next_language: None,
            mic_muted: false,
            paused: false,
            wake_waiters: vec![],
            diarize_waiters: HashMap::new(),
            retranscribe_waiters: HashMap::new(),
            rest_waiters: HashMap::new(),
            calendar: Default::default(),
            restart_at: None,
            no_program: false,
            recorded_capture: None,
            capture_write_failed: None,
            backoff: Duration::from_secs(2),
            t_offset: 0.0,
            t_max: 0.0,
            speaker_offset: 0,
            levels: Levels { me: -90.0, them: -90.0 },
            last_level_emit: Instant::now(),
            close_stale,
            left: None,
            model_notice: None,
            others_notice: None,
            capture_failure: None,
            sidecar_failure: None,
            mic_trouble: Default::default(),
            others_unheard: None,
            hotkey_ids: BTreeSet::new(),
            sent_hotkeys: None,
            sent_watch: None,
            held_hotkeys: BTreeSet::new(),
            dictation: None,
            next_dictation_id: 0,
            dictation_undelivered: None,
            call_end: Default::default(),
            call_end_notice: None,
            next_call_end_notice: call_end_first_number(),
        }
    }
}

async fn recv_opt(rx: &mut Option<mpsc::UnboundedReceiver<SidecarEvent>>) -> Option<SidecarEvent> {
    match rx {
        Some(r) => r.recv().await,
        None => std::future::pending().await,
    }
}

/// Sortie par défaut si c'est un casque ou des écouteurs (Bluetooth, USB).
pub(crate) fn headset_default(d: &crate::sidecar::AudioDevices) -> Option<String> {
    d.outputs.iter().find(|o| o.default && matches!(o.transport.as_str(), "bluetooth" | "usb")).map(|o| o.id.clone())
}

/// Apps surveillées (activées) au format du protocole.
pub fn watch_list(audio: &crate::settings::AudioSettings) -> Vec<crate::sidecar::WatchApp> {
    audio
        .call_apps
        .iter()
        .filter(|a| a.enabled)
        .map(|a| crate::sidecar::WatchApp { id: a.id.clone(), name: a.name.clone(), bundles: a.bundles.clone() })
        .collect()
}
