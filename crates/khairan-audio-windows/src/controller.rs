//! Protocol mode on Windows (docs/contracts.md §2): reads the commands, drives the capture
//! session, the device lists (`devices`, `set_input`), the permissions and the sound cue
//! (`play`). One loop on the main thread handles, in order: stdin lines, device change
//! notifications, streams Windows ended, and a timer. Long jobs (wake word test, diarization,
//! retranscription, recording import) run on threads of their own (`khairan_audio_common::jobs`).
//!
//! The timer also looks for calls every 2 s, capturing or not (`calls.rs`): `watch` sets the
//! apps whose calls are announced and that a `start` captures.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, Sender, select, unbounded};
use khairan_audio_common::calls::resolve_capture;
use khairan_audio_common::dictation::{self, DictationActive, IdleUnload, StandaloneLevels};
use khairan_audio_common::hotkeys::supported;
use khairan_audio_common::insertion::Insertions;
use khairan_audio_common::jobs::{self, FileJobs, StopSignal};
use khairan_audio_common::log;
use khairan_audio_common::media::Cancel;
use khairan_audio_common::models::{self, SpeechModels};
use khairan_audio_common::protocol::{self, Command, Outgoing, PermissionsSnapshot, StartOptions, WatchedApp, selection_label};
use khairan_audio_common::session::SessionConfig;
use khairan_protocol::{AudioDevices, CaptureState, Channel, DictationPhase, ErrorCode, PermissionValue, clock};
use wasapi::DeviceEventRegistration;

use crate::calendar;
use crate::calls::{self, AppActivity, CallEvent, CallTracker};
use crate::devices::{self, DeviceSnapshot, DevicesChanged};
use crate::hotkeys::Hotkeys;
use crate::keyboard::Keyboard;
use crate::session::Session;
use crate::stream::{self, Ended, Source};
use crate::targets::{self, CaptureTarget};

/// Timer step while a capture runs or a device refresh is pending.
const TICK: Duration = Duration::from_millis(200);
/// Timer step otherwise.
const IDLE_TICK: Duration = Duration::from_secs(1);
/// How often a running capture looks at the processes (apps started or quit) and at the meters.
const SCAN_EVERY: Duration = Duration::from_secs(1);
/// Device notifications come in bursts (a headset is several endpoints).
const DEVICES_DEBOUNCE: Duration = Duration::from_millis(300);
/// How often the microphones' sessions are looked at for calls (as on Linux).
const CALL_SCAN_EVERY: Duration = Duration::from_secs(2);

fn tick_interval(session: bool, devices_due: bool) -> Duration {
    if session || devices_due { TICK } else { IDLE_TICK }
}

enum DictationSource {
    Capture(Arc<Session>),
    Standalone { stream: stream::Stream, buf: Arc<Mutex<Vec<f32>>>, levels: StandaloneLevels },
    Transcribing(Cancel),
}

struct ActiveDictation {
    id: String,
    language: Option<String>,
    vocabulary: Vec<String>,
    source: DictationSource,
    /// Its claim on `Controller::dictation_active`, released only by this dictation (#1083).
    generation: u64,
}

pub(crate) struct Controller {
    devices_events: Receiver<DevicesChanged>,
    /// Device change notifications, unregistered when dropped.
    _devices_watch: Option<DeviceEventRegistration>,
    ended_tx: Sender<Ended>,
    ended_rx: Receiver<Ended>,
    models: SpeechModels,
    session: Option<Arc<Session>>,
    session_active: Arc<AtomicBool>,
    pending_stop: Option<Arc<StopSignal>>,
    dictation: Option<ActiveDictation>,
    dictation_active: DictationActive,
    /// « Dicter ici »: the text of a dictation typed where the cursor is.
    insertions: Insertions,
    idle_unload: IdleUnload,
    mic_muted: bool,
    input_selection: Option<String>,
    /// `start.apps`, resolved against `watched` at each scan.
    capture_request: Vec<String>,
    hotkeys: Hotkeys,
    watched: Vec<WatchedApp>,
    devices: DeviceSnapshot,
    last_devices: Option<AudioDevices>,
    devices_due: Option<Instant>,
    next_scan: Instant,
    calls: CallTracker,
    /// The watched apps at the last scan.
    activity: Vec<AppActivity>,
    next_call_scan: Instant,
    shutting_down: bool,
    file_jobs: FileJobs,
    calendar: calendar::Worker,
}

impl Controller {
    pub(crate) fn new() -> Controller {
        // COM on the main thread: device lists, meters and notifications are read from here.
        let _ = wasapi::initialize_mta();
        let (tx, devices_events) = unbounded();
        let devices_watch = match devices::watch(tx) {
            Ok(r) => Some(r),
            Err(e) => {
                log::warn(&format!("device change notifications unavailable: {e:#}"));
                None
            }
        };
        let (ended_tx, ended_rx) = unbounded();
        Controller {
            devices_events,
            _devices_watch: devices_watch,
            ended_tx,
            ended_rx,
            models: SpeechModels::default(),
            session: None,
            session_active: Arc::new(AtomicBool::new(false)),
            pending_stop: None,
            dictation: None,
            dictation_active: DictationActive::default(),
            insertions: Insertions::new(Arc::new(Keyboard::new()), |answer| log::send(&answer)),
            idle_unload: IdleUnload::default(),
            mic_muted: false,
            input_selection: None,
            capture_request: vec![],
            hotkeys: Hotkeys::start(),
            watched: WatchedApp::defaults(),
            devices: DeviceSnapshot::default(),
            last_devices: None,
            devices_due: None,
            next_scan: clock::now(),
            calls: CallTracker::default(),
            activity: vec![],
            next_call_scan: clock::now(),
            shutting_down: false,
            file_jobs: FileJobs::default(),
            calendar: calendar::Worker::start(),
        }
    }

    fn permissions(&self) -> PermissionsSnapshot {
        PermissionsSnapshot {
            microphone: crate::privacy_settings::microphone(),
            // Process loopback and window titles need no permission on Windows.
            system_audio: PermissionValue::Granted,
            accessibility: PermissionValue::Granted,
            // Nothing to grant: `granted` once `calendars.txt` holds a calendar.
            calendar: calendar::status(&calendar::list().unwrap_or_default()),
        }
    }

    fn refresh_devices(&mut self) -> bool {
        match devices::snapshot() {
            Ok(d) => {
                self.devices = d;
                true
            }
            Err(e) => {
                log::debug(&format!("devices: {e:#}"));
                false
            }
        }
    }

    fn emit_devices(&mut self, force: bool) {
        let list = AudioDevices { inputs: self.devices.inputs.clone(), outputs: self.devices.outputs.clone() };
        if force || self.last_devices.as_ref() != Some(&list) {
            log::send(&Outgoing::Devices(list.clone()));
            self.last_devices = Some(list);
        }
    }

    fn boot(&mut self) {
        log::send(&Outgoing::Ready { version: protocol::VERSION.into(), asr: models::ASR_NAME.into() });
        log::send(&Outgoing::Permissions(self.permissions()));
        self.refresh_devices();
        self.emit_devices(true);
        if khairan_audio_common::env::var("PRELOAD_MODELS").as_deref() == Some("1") {
            self.models.preload();
        }
        log::info(&format!(
            "ready (khairan-audio {} for Windows, ASR {}, models in {})",
            protocol::VERSION,
            models::ASR_NAME,
            models::models_dir().display()
        ));
    }

    /// Serves the protocol until `shutdown` or the end of stdin, then returns the exit code.
    pub(crate) fn run(mut self, lines: Receiver<Option<String>>) -> i32 {
        self.boot();
        let mut next_tick = clock::now() + TICK;
        loop {
            if self.shutting_down {
                return 0;
            }
            let now = clock::now();
            next_tick = next_tick.min(now + tick_interval(self.session.is_some(), self.devices_due.is_some()));
            if now >= next_tick {
                self.tick();
                next_tick = clock::now() + tick_interval(self.session.is_some(), self.devices_due.is_some());
                continue;
            }
            select! {
                recv(lines) -> l => match l {
                    Ok(Some(line)) => self.handle_line(&line),
                    Ok(None) | Err(_) => self.shutdown("end of stdin"),
                },
                recv(self.devices_events) -> e => if e.is_ok() {
                    self.devices_due.get_or_insert(clock::now() + DEVICES_DEBOUNCE);
                },
                recv(self.ended_rx) -> e => if let Ok(e) = e {
                    match &self.session {
                        Some(s) => s.stream_ended(&e),
                        None => log::debug(&format!("stream {} ended after its session: {}", e.id, e.error)),
                    }
                },
                default(next_tick.saturating_duration_since(now)) => {}
            }
        }
    }

    fn tick(&mut self) {
        let now = clock::now();
        if let Some(t) = self.devices_due
            && now >= t
        {
            self.devices_due = None;
            if self.refresh_devices() {
                self.emit_devices(false);
                if let Some(s) = &self.session {
                    s.devices_changed(&self.devices);
                }
            }
        }
        if now >= self.next_call_scan {
            self.next_call_scan = now + CALL_SCAN_EVERY;
            self.scan_calls();
        }
        let Some(s) = self.session.clone() else { return };
        if s.mic_due(now) {
            self.refresh_devices();
            s.reopen_mic(&self.devices);
        }
        if now >= self.next_scan {
            self.next_scan = now + SCAN_EVERY;
            s.follow_power();
            let procs = match crate::processes::snapshot() {
                Ok(p) => p,
                Err(e) => {
                    log::debug(&format!("process list: {e:#}"));
                    return;
                }
            };
            s.update_targets(self.targets(&procs), now);
            s.watch_silence(&procs, now);
        }
    }

    /// Looks for calls in the watched apps, sends a `call` event for each change, and has a capture
    /// follow the microphone of its call. The process list is only read when some other process
    /// records a microphone, and the windows only when a call needs a title.
    fn scan_calls(&mut self) {
        let recording = devices::recording_sessions().unwrap_or_else(|e| {
            log::debug(&format!("microphone sessions: {e:#}"));
            vec![]
        });
        let self_pid = std::process::id();
        let procs = if calls::needs_processes(&recording, self_pid) {
            crate::processes::snapshot().unwrap_or_else(|e| {
                log::debug(&format!("process list: {e:#}"));
                vec![]
            })
        } else {
            vec![]
        };
        self.activity = calls::activity(&recording, &procs, &self.watched, self_pid);
        let mut windows = None;
        let events = self
            .calls
            .update(&self.activity, |app| calls::call_title(app, windows.get_or_insert_with(crate::window_titles::top_level_windows)));
        for e in events {
            announce(&e);
        }
        if let Some(s) = &self.session {
            s.follow_call(&calls::inputs(&self.activity, &self.capture_apps().0), &self.devices);
        }
    }

    /// The apps a `start` captures (its `apps`, or every watched app).
    fn capture_apps(&self) -> (Vec<WatchedApp>, Vec<String>) {
        resolve_capture(&self.capture_request, &self.watched)
    }

    fn targets(&self, procs: &[targets::ProcEntry]) -> Vec<CaptureTarget> {
        targets::roots(procs, &self.capture_apps().0)
    }

    fn handle_line(&mut self, line: &str) {
        match protocol::parse(line) {
            Ok(cmd) => self.handle(cmd),
            Err(e) => {
                log::warn(&format!("command rejected: {}", e.message()));
                log::send(&Outgoing::Error { code: ErrorCode::BadCommand, message: e.message(), recoverable: true });
            }
        }
    }

    fn handle(&mut self, cmd: Command) {
        if self.shutting_down {
            return;
        }
        match cmd {
            Command::Watch(apps) => {
                log::info(&format!(
                    "watched apps: {}",
                    if apps.is_empty() { "none".into() } else { apps.iter().map(|a| a.id.as_str()).collect::<Vec<_>>().join(", ") }
                ));
                for e in self.calls.set_apps(&self.watched, &apps) {
                    log::info(&format!("{} no longer watched during a call: end of the call announced", e.app().name));
                    log::send(&e.message());
                }
                self.watched = apps;
                self.next_call_scan = clock::now();
            }
            Command::Hotkeys(bindings) => {
                let bindings = supported(bindings);
                log::info(&format!("hotkeys: {} binding(s)", bindings.len()));
                self.hotkeys.update(bindings);
            }
            Command::Start(o) => self.start(o),
            Command::SetInput(sel) => {
                self.input_selection = sel.clone();
                match self.session.clone() {
                    Some(s) => {
                        log::info(&format!("set_input: microphone {}", selection_label(&sel)));
                        self.refresh_devices();
                        s.set_input(sel, &self.devices);
                    }
                    None => {
                        log::info(&format!("set_input outside a capture: microphone {} kept for the next start", selection_label(&sel)));
                    }
                }
            }
            Command::Devices => {
                self.refresh_devices();
                self.emit_devices(true);
            }
            Command::Play { sound, device } => {
                // An output that is gone: the default one.
                let device = device.filter(|d| self.devices.outputs.iter().any(|o| &o.id == d));
                stream::play(device, khairan_audio_common::devices::tone(&sound), khairan_audio_common::devices::TONE_RATE);
            }
            Command::Stop => self.stop(),
            Command::Aside(on) => {
                if let Some(s) = &self.session {
                    s.set_aside(on);
                }
                log::info(&format!("aside {}", if on { "on" } else { "off" }));
            }
            Command::Pause => {
                if let Some(s) = &self.session {
                    s.set_paused(true);
                    log::info("listening paused");
                    log::send(&Outgoing::State(CaptureState::Paused));
                }
            }
            Command::Resume => {
                if let Some(s) = &self.session {
                    s.set_paused(false);
                    log::info("listening resumed");
                    log::send(&Outgoing::State(CaptureState::Listening));
                }
            }
            Command::Mute(on) => {
                self.mic_muted = on;
                if let Some(s) = &self.session {
                    s.set_muted(on);
                }
                log::info(&format!("microphone {} in Sténo", if on { "muted" } else { "unmuted" }));
            }
            Command::WakeTest { seconds } => self.wake_test(seconds),
            Command::DictateStart { id, language, vocabulary, insert } => self.dictate_start(id, language, vocabulary, insert),
            Command::DictateStop { id } => {
                // First: what is in front now is what the text is meant for. A capture that ends a dictation by itself
                // (`stop_session`) is no release.
                self.insertions.released(&id);
                self.dictate_stop(&id);
            }
            Command::DictateCancel { id } => {
                self.insertions.cancel(&id);
                self.dictate_cancel(&id);
            }
            Command::InsertText { id, text, mode } => self.insertions.insert(&id, text, mode),
            Command::Diarize { meeting_id, audio_dir, file, voiceprints } => {
                let pending = self.pending_stop.clone();
                std::thread::spawn(move || jobs::diarize(pending, meeting_id, PathBuf::from(audio_dir), file, voiceprints));
            }
            Command::Retranscribe { meeting_id, audio_dir, language, vocabulary, items } => {
                let pending = self.pending_stop.clone();
                std::thread::spawn(move || jobs::retranscribe(pending, meeting_id, PathBuf::from(audio_dir), language, vocabulary, items));
            }
            Command::TranscribeFile(request) => {
                self.file_jobs.start(self.pending_stop.clone(), request, &self.models, &self.session_active);
            }
            Command::CancelFile { request_id } => self.file_jobs.cancel(&request_id),
            Command::Permissions => log::send(&Outgoing::Permissions(self.permissions())),
            Command::RequestPermission(kind) => {
                if kind == "microphone" {
                    crate::privacy_settings::open_microphone_settings();
                } else {
                    log::info(&format!("request_permission {kind}: nothing to ask on Windows"));
                }
                log::send(&Outgoing::Permissions(self.permissions()));
            }
            // Exactly one answer, from a thread of its own: a slow file or address holds no capture.
            Command::CalendarEvents { from, to } => self.calendar.ask(from, to),
            Command::Shutdown => self.shutdown("shutdown command"),
        }
    }

    fn start(&mut self, o: StartOptions) {
        if let Some(s) = self.session.clone() {
            log::warn("start while capturing: ignored (except input_device)");
            if let Some(sel) = o.input_device
                && sel != self.input_selection
            {
                self.input_selection = sel.clone();
                self.refresh_devices();
                s.set_input(sel, &self.devices);
            }
            log::send(&Outgoing::State(CaptureState::Listening));
            return;
        }
        self.idle_unload.cancel();
        self.models.retry_if_failed();
        self.models.preload();
        if let Some(sel) = o.input_device {
            self.input_selection = sel;
        }
        self.capture_request = o.apps.clone();
        let (apps, unknown) = self.capture_apps();
        if !unknown.is_empty() {
            log::warn(&format!("start.apps: apps not watched, ignored: {}", unknown.join(", ")));
        }
        let procs = crate::processes::snapshot().unwrap_or_else(|e| {
            log::warn(&format!("process list: {e:#}"));
            vec![]
        });
        let targets = if o.room { vec![] } else { targets::roots(&procs, &apps) };
        self.refresh_devices();
        let cfg = SessionConfig {
            vocabulary: o.vocabulary.clone(),
            silence_ms: o.silence_ms,
            keep_audio: o.keep_audio,
            audio_dir: o.audio_dir.as_ref().map(PathBuf::from),
            input_device: self.input_selection.clone(),
            room: o.room,
            language: o.language.clone(),
        };
        // Acknowledge the new session before its audio can produce segments.
        log::send(&Outgoing::State(CaptureState::Listening));
        if let Some(message) = jobs::live_model_notice(&models::models_dir()) {
            log::info("live transcription model missing: downloading it before the first sentence");
            log::send(&Outgoing::Error { code: ErrorCode::ModelMissing, message, recoverable: true });
        }
        let app_ids = apps.iter().map(|a| a.id.clone()).collect::<Vec<_>>().join(", ");
        let call = calls::inputs(&self.activity, &apps);
        let session = Session::start(cfg, self.models.clone(), self.mic_muted, &self.devices, apps, targets, &call, self.ended_tx.clone());
        // A call under way: the output's sound is kept from the first moment.
        session.watch_silence(&procs, clock::now());
        self.session = Some(Arc::new(session));
        self.session_active.store(true, Ordering::SeqCst);
        self.next_scan = clock::now() + SCAN_EVERY;
        log::info(&format!(
            "capture started (microphone {}, {}, silence {} ms, vocabulary {} words, audio {})",
            selection_label(&self.input_selection),
            if o.room { "in-room meeting".to_string() } else { format!("apps {app_ids}") },
            o.silence_ms,
            o.vocabulary.len(),
            if o.keep_audio { "kept" } else { "not kept" }
        ));
    }

    fn stop_session(&mut self) -> Option<Arc<StopSignal>> {
        // Hand off any dictation recording on this capture session before stopping the session.
        if let Some(id) = self.dictation.as_ref().and_then(|d| matches!(d.source, DictationSource::Capture(_)).then(|| d.id.clone())) {
            self.dictate_stop(&id);
        }
        let s = self.session.take()?;
        self.session_active.store(false, Ordering::SeqCst);
        // The end of the session must not wait for a model download (minutes on a slow link).
        self.models.let_go();
        let output = s.output();
        // Only the controller holds the session (wake word tests keep a weak reference).
        let done = jobs::stop_in_background(s, output, Session::stop);
        self.pending_stop = Some(done.clone());
        Some(done)
    }

    fn stop(&mut self) {
        let Some(done) = self.stop_session() else {
            log::send(&Outgoing::State(CaptureState::Stopped));
            return;
        };
        jobs::answer_stop(done, &self.models, &self.session_active, &self.dictation_active);
    }

    fn clear_finished_dictation(&mut self) {
        if let Some(d) = &self.dictation
            && matches!(d.source, DictationSource::Transcribing(_))
            && !self.dictation_active.is_owned_by(d.generation)
        {
            self.dictation = None;
        }
    }

    fn dictate_start(&mut self, id: String, language: Option<String>, vocabulary: Vec<String>, insert: bool) {
        self.clear_finished_dictation();
        if self.dictation.is_some() {
            log::send(&Outgoing::Error {
                code: ErrorCode::DictateFailed,
                message: "Une dictée est déjà en cours.".into(),
                recoverable: true,
            });
            return;
        }
        self.idle_unload.cancel();
        self.models.retry_if_failed();
        self.models.preload();

        if let Some(s) = self.session.clone() {
            s.start_dictation();
            let generation = self.dictation_active.claim();
            let lang = language.or_else(|| s.language().map(String::from));
            self.dictation =
                Some(ActiveDictation { id: id.clone(), language: lang, vocabulary, source: DictationSource::Capture(s), generation });
            self.insertions.started(&id, insert);
            log::send(&Outgoing::Dictation { id, state: DictationPhase::Recording });
            return;
        }

        let device = self.input_selection.clone().filter(|d| self.devices.inputs.iter().any(|i| &i.id == d));
        let buf = Arc::new(Mutex::new(Vec::<f32>::new()));
        let levels = StandaloneLevels::start();
        let (b, meter) = (buf.clone(), levels.meter());
        let sink = Box::new(move |s: Vec<f32>| {
            meter.add(&s, Channel::Me);
            dictation::push_bounded(&mut b.lock().unwrap_or_else(|e| e.into_inner()), &s);
        });
        match stream::open(0, Source::Microphone(device), sink, self.ended_tx.clone()) {
            Ok(mic) => {
                self.dictation = Some(ActiveDictation {
                    id: id.clone(),
                    language,
                    vocabulary,
                    generation: self.dictation_active.claim(),
                    source: DictationSource::Standalone { stream: mic, buf, levels },
                });
                self.insertions.started(&id, insert);
                log::send(&Outgoing::Dictation { id, state: DictationPhase::Recording });
            }
            Err(e) => {
                levels.stop();
                log::send(&Outgoing::Error {
                    code: ErrorCode::DictateFailed,
                    message: format!("Micro indisponible pour la dictée : {e:#}"),
                    recoverable: true,
                });
            }
        }
    }

    fn dictate_stop(&mut self, id: &str) {
        self.clear_finished_dictation();
        let Some(d) = self.dictation.take() else { return };
        if d.id != id {
            self.dictation = Some(d);
            return;
        }
        let samples = match d.source {
            DictationSource::Capture(s) => s.finish_dictation(),
            DictationSource::Standalone { stream, buf, levels } => {
                drop(stream);
                levels.stop();
                std::mem::take(&mut *buf.lock().unwrap_or_else(|e| e.into_inner()))
            }
            DictationSource::Transcribing(cancel) => {
                self.dictation = Some(ActiveDictation { source: DictationSource::Transcribing(cancel), ..d });
                return;
            }
        };
        let cancel = Cancel::default();
        self.dictation = Some(ActiveDictation {
            id: d.id.clone(),
            language: d.language.clone(),
            vocabulary: d.vocabulary.clone(),
            source: DictationSource::Transcribing(cancel.clone()),
            generation: d.generation,
        });
        log::send(&Outgoing::Dictation { id: d.id.clone(), state: DictationPhase::Transcribing });
        let (models, active, dict_active, idle) =
            (self.models.clone(), self.session_active.clone(), self.dictation_active.clone(), self.idle_unload.clone());
        let generation = d.generation;
        let spawned = std::thread::Builder::new().name("steno.dictate".into()).spawn(move || {
            dictation::run(d.id, samples, d.language, d.vocabulary, cancel, models, active, dict_active, generation, idle);
        });
        if let Err(e) = spawned {
            self.dictation = None;
            self.dictation_active.release(generation);
            log::send(&Outgoing::Error {
                code: ErrorCode::DictateFailed,
                message: format!("Transcription de la dictée impossible : {e}"),
                recoverable: true,
            });
        }
    }

    fn dictate_cancel(&mut self, id: &str) {
        self.clear_finished_dictation();
        let Some(d) = self.dictation.take() else { return };
        if d.id != id {
            self.dictation = Some(d);
            return;
        }
        match d.source {
            DictationSource::Capture(s) => {
                s.cancel_dictation();
                self.dictation_active.release(d.generation);
            }
            DictationSource::Standalone { stream, levels, .. } => {
                drop(stream);
                levels.stop();
                self.dictation_active.release(d.generation);
            }
            // Its thread releases its claim when it ends; a new dictation may start meanwhile.
            DictationSource::Transcribing(cancel) => cancel.cancel(),
        }
        log::info(&format!("dictation {id} cancelled"));
        if !self.session_active.load(Ordering::SeqCst) && !self.dictation_active.is_active() {
            self.idle_unload.schedule(
                self.models.clone(),
                self.session_active.clone(),
                self.dictation_active.clone(),
                dictation::IDLE_UNLOAD_DELAY,
            );
        }
    }

    fn wake_test(&mut self, seconds: f64) {
        let models = self.models.clone();
        let duration = Duration::from_secs_f64(seconds);
        if let Some(s) = &self.session {
            let id = s.collector_start();
            let weak = Arc::downgrade(s);
            std::thread::spawn(move || {
                std::thread::sleep(duration);
                let samples = weak.upgrade().map(|s| s.collector_take(id)).unwrap_or_default();
                jobs::finish_wake_test(&models, &samples);
            });
            return;
        }
        let device = self.input_selection.clone().filter(|d| self.devices.inputs.iter().any(|i| &i.id == d));
        let (active, ended) = (self.session_active.clone(), self.ended_tx.clone());
        std::thread::spawn(move || {
            let buf = Arc::new(Mutex::new(Vec::<f32>::new()));
            let b = buf.clone();
            let sink = Box::new(move |s: Vec<f32>| b.lock().unwrap_or_else(|e| e.into_inner()).extend_from_slice(&s));
            match stream::open(0, Source::Microphone(device), sink, ended) {
                // Dropping the stream after the test's duration stops it.
                Ok(mic) => {
                    // Loaded while the user speaks. A microphone that does not open loads nothing.
                    models.prepare_wake_test();
                    std::thread::sleep(duration);
                    drop(mic);
                }
                Err(e) => {
                    log::send(&Outgoing::Error {
                        code: ErrorCode::WakeTestFailed,
                        message: crate::messages::wake_test_microphone(&format!("{e:#}")),
                        recoverable: true,
                    });
                    return;
                }
            }
            let samples = std::mem::take(&mut *buf.lock().unwrap_or_else(|e| e.into_inner()));
            jobs::finish_wake_test(&models, &samples);
            // As at the end of a capture, the idle sidecar does not keep the model in memory.
            jobs::unload_if_idle(&models, &active);
        });
    }

    /// Clean stop: the capture is cut (segments flushed within 5 s when possible), then `run`
    /// returns. Diarization, retranscription and import threads are not joined.
    fn shutdown(&mut self, reason: &str) {
        if !self.shutting_down {
            self.shutting_down = true;
            log::info(&format!("stopping ({reason})"));
            self.idle_unload.cancel();
            self.insertions.stop();
            if let Some(d) = self.dictation.take() {
                match d.source {
                    DictationSource::Capture(s) => s.cancel_dictation(),
                    DictationSource::Standalone { stream, levels, .. } => {
                        drop(stream);
                        levels.stop();
                    }
                    DictationSource::Transcribing(cancel) => cancel.cancel(),
                }
                self.dictation_active.release(d.generation);
            }
            if let Some(done) = self.stop_session() {
                done.wait(Some(Duration::from_secs(5)));
                log::send(&Outgoing::State(CaptureState::Stopped));
            } else if let Some(done) = &self.pending_stop {
                // A session already answered `stopped` may still be writing its audio.
                done.wait(Some(Duration::from_secs(5)));
            }
        }
    }
}

/// Logs a call event (never the title at INFO: it is often the meeting's name, and khairan.log
/// ends up in bug reports) and sends it.
fn announce(e: &CallEvent) {
    match e {
        CallEvent::Started { app, title } => {
            log::info(&khairan_audio_common::calls::call_started_line(&app.name, title.as_deref()));
            if let Some(title) = title {
                log::debug(&format!("call {}: window title « {title} »", app.name));
            }
        }
        CallEvent::TitleFound { app, title } => log::debug(&format!("call {}: window title found « {title} »", app.name)),
        CallEvent::Ended { app } => log::info(&format!("end of the call {}", app.name)),
    }
    log::send(&e.message());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_timer_slows_down_while_idle() {
        assert_eq!(tick_interval(false, false), IDLE_TICK);
        assert_eq!(tick_interval(true, false), TICK);
        assert_eq!(tick_interval(false, true), TICK);
    }
}
