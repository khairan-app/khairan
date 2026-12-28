//! Capture session on Windows, from `start` to `stop`: the microphone (« me » channel), the
//! call apps' sound (« them » channel: one process loopback per watched app's root process,
//! mixed), or the whole output when per-app capture stays silent (`fallback.rs`, which also keeps
//! the output's sound aside until then) or with `KHAIRAN_TAP_MODE=global`. Reopens what Windows
//! ends (device unplugged, app restarted), follows `set_input` and a chosen microphone that comes
//! back, and turns echo cancellation on or off with the default output.
//!
//! The pipelines, files, levels, mixing and the aside, pause and mute switches are
//! `khairan_audio_common::session`.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use crossbeam_channel::Sender;
use khairan_audio_common::aec::{self, EchoCanceller3};
use khairan_audio_common::calls::ProcInfo;
use khairan_audio_common::log;
use khairan_audio_common::models::SpeechModels;
use khairan_audio_common::pipeline::Chunk;
use khairan_audio_common::protocol::{Outgoing, WatchedApp};
use khairan_audio_common::segmenter::SAMPLE_RATE;
use khairan_audio_common::session::{SessionConfig, SessionCore, SessionOutput, lock};
use khairan_protocol::ErrorCode;

use crate::devices::{self, DeviceSnapshot};
use crate::endpoints::{InputChoice, choose_input};
use crate::fallback::{HEARD, KeptOutput, Observation, OutputWatch, SILENT, SilenceWatch, output_needed};
use crate::messages;
use crate::stream::{self, DataSink, Ended, Source, Stream};
use crate::targets::{self, CaptureTarget, ProcEntry, RETRY_DELAY};

/// `KHAIRAN_TAP_MODE=global`: everything the default output plays, from the start, instead of
/// the call apps (the other sidecars' plan B; here also the automatic fallback).
pub(crate) fn global_mode() -> bool {
    khairan_audio_common::env::var("TAP_MODE").as_deref() == Some("global")
}

/// Logged when echo cancellation would be on but this build has none (built without the default
/// `aec` feature).
const AEC_UNAVAILABLE: &str = "echo cancellation unavailable in this build (built without the `aec` feature): on \
     loudspeakers the microphone also hears the participants, and only the core's echo filter drops their repeated \
     sentences; a headset avoids it";

const MIC_RETRY: Duration = Duration::from_secs(5);

/// Stream ids, unique for the whole process: an `Ended` that arrives after its session cannot be
/// mistaken for a stream of the next one. 0 is the wake word test's microphone outside a session.
static NEXT_STREAM_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Default)]
struct MicState {
    stream: Option<Stream>,
    /// The chosen microphone (`None`: the default one).
    wanted: Option<String>,
    /// The chosen microphone is missing: the default one replaces it.
    fallback: bool,
    /// When to try again after a failure or the end of the stream.
    retry_at: Option<Instant>,
}

struct AppCapture {
    target: CaptureTarget,
    stream: Stream,
    /// Samples of the buffers that carried sound since the last silence check.
    sound: Arc<AtomicU64>,
    watch: SilenceWatch,
}

/// The whole output's capture: `KHAIRAN_TAP_MODE=global`, or the silence fallback.
#[derive(Default)]
struct OutputCapture {
    stream: Option<Stream>,
    /// The output the call app was heard on (`None`: the default output).
    device: Option<String>,
    retry_at: Option<Instant>,
    /// The call app whose own capture stays silent, followed from one output to the next (`None`:
    /// `KHAIRAN_TAP_MODE=global`, which stays on the default output).
    app: Option<CaptureTarget>,
    watch: OutputWatch,
}

/// The sound of an output kept in memory next to the apps' own captures, until these are trusted.
struct OutputKeep {
    stream: Stream,
    device: String,
    /// As [`AppCapture::sound`].
    sound: Arc<AtomicU64>,
    kept: Arc<Mutex<KeptOutput<Chunk>>>,
}

#[derive(Default)]
struct AppState {
    /// The apps this session captures (`start.apps` resolved against `watch`).
    apps: Vec<WatchedApp>,
    targets: Vec<CaptureTarget>,
    /// By root process id.
    captures: HashMap<u32, AppCapture>,
    retry_at: HashMap<u32, Instant>,
    keep: Option<OutputKeep>,
    keep_retry_at: Option<Instant>,
    /// `Some`: the whole output is captured instead of the apps, for the rest of the session.
    output: Option<OutputCapture>,
    /// No app ran at `start`: logged once their sound is captured.
    waiting: bool,
    last_watch: Option<Instant>,
}

impl AppState {
    fn label(&self) -> String {
        let names: Vec<&str> = self.apps.iter().map(|a| a.name.as_str()).collect();
        if names.is_empty() { "aucune app".into() } else { names.join(", ") }
    }
}

/// What Windows' meters say at one moment.
struct Meters {
    sessions: Vec<devices::SessionMeter>,
    /// The outputs' own peaks, by endpoint id.
    outputs: HashMap<String, f32>,
    default_output: Option<String>,
    table: HashMap<u32, ProcInfo>,
}

impl Meters {
    fn read(procs: &[ProcEntry]) -> Option<Meters> {
        let (sessions, outputs) = devices::meters().inspect_err(|e| log::debug(&format!("audio session meters: {e:#}"))).ok()?;
        Some(Meters { sessions, outputs, default_output: devices::default_output_id(), table: targets::proc_table(procs) })
    }

    /// The loudest session whose sound the capture `c` should hold.
    fn loudest(&self, c: &AppCapture) -> Option<&devices::SessionMeter> {
        self.sessions.iter().filter(|m| targets::in_tree(m.pid, c.target.pid, &self.table)).max_by(|a, b| a.peak.total_cmp(&b.peak))
    }

    /// Is a program other than the app of the capture `c` heard on this output?
    fn others_heard(&self, c: &AppCapture, output: &str) -> bool {
        let mut heard = self.sessions.iter().filter(|m| m.device_id == output && m.peak >= HEARD);
        heard.any(|m| targets::another_program(m.pid, c.target.pid, &self.table))
    }

    /// The output that the app of an untrusted capture plays on.
    fn output_of(&self, c: &AppCapture) -> Option<String> {
        if c.watch.trusted() { None } else { self.loudest(c).map(|m| m.device_id.clone()) }
    }
}

/// Adds the samples of a buffer that carries sound.
fn count_sound(sound: &AtomicU64, samples: &[f32]) {
    if samples.iter().any(|s| s.abs() >= SILENT) {
        sound.fetch_add(samples.len() as u64, Ordering::Relaxed);
    }
}

/// An app heard while its own capture stays silent.
struct SilentCapture {
    app: CaptureTarget,
    /// The output it plays on, when one of its sessions says so.
    output: Option<String>,
    /// How long ago the capture started to miss it.
    missed: Duration,
}

/// Adds one observation of each app's capture; the first one to give up on, if any.
fn weigh_captures(a: &mut AppState, elapsed: Duration, meters: &Meters) -> Option<SilentCapture> {
    let mut silent = None;
    let taken = |sound: &AtomicU64| Duration::from_secs_f64(sound.swap(0, Ordering::Relaxed) as f64 / SAMPLE_RATE as f64);
    let captured: Vec<Duration> = a.captures.values().map(|c| taken(&c.sound)).collect();
    let kept = a.keep.as_ref().map(|k| (&k.device, taken(&k.sound)));
    let delivering = captured.iter().filter(|sound| !sound.is_zero()).count();
    for (c, captured) in a.captures.values_mut().zip(captured) {
        let loudest = meters.loudest(c);
        let output = loudest.map(|m| m.device_id.clone());
        let device = output.as_ref().or(meters.default_output.as_ref());
        let others_captured = delivering > usize::from(!captured.is_zero());
        let observation = Observation {
            captured,
            played: kept.filter(|(kept, _)| device == Some(kept)).map(|(_, played)| played),
            session_peak: loudest.map(|m| m.peak),
            device_peak: device.and_then(|d| meters.outputs.get(d)).copied(),
            others_heard: others_captured || device.is_some_and(|d| meters.others_heard(c, d)),
        };
        if c.watch.observe(elapsed, observation) && silent.is_none() {
            silent = Some(SilentCapture { app: c.target.clone(), output, missed: c.watch.missed().unwrap_or_default() });
        }
    }
    silent
}

impl OutputCapture {
    /// Leaves for the output that the app now plays on; true when it did, for `reconcile` to open.
    fn follow_app(&mut self, elapsed: Duration, meters: &Meters, apps: &[WatchedApp]) -> bool {
        let (Some(app), Some(current)) = (&self.app, self.device.as_ref().or(meters.default_output.as_ref())) else { return false };
        let sessions: Vec<(&str, f32)> = meters
            .sessions
            .iter()
            .filter(|m| targets::session_owner(m.pid, &meters.table, apps).is_some_and(|owner| owner.id == app.app_id))
            .map(|m| (m.device_id.as_str(), m.peak))
            .collect();
        let Some(next) = self.watch.observe(elapsed, current, &sessions) else { return false };
        log::info(&format!("{} plays on another output: following it", app.app_name));
        (self.device, self.stream, self.retry_at) = (Some(next.to_string()), None, None);
        true
    }
}

pub(crate) struct Session {
    core: SessionCore,
    ended: Sender<Ended>,
    mic: Mutex<MicState>,
    apps: Mutex<AppState>,
}

impl Session {
    pub(crate) fn start(
        cfg: SessionConfig,
        models: SpeechModels,
        muted: bool,
        devices: &DeviceSnapshot,
        apps: Vec<WatchedApp>,
        targets: Vec<CaptureTarget>,
        ended: Sender<Ended>,
    ) -> Session {
        let aec = if cfg.room { None } else { initial_aec(devices.default_output_headphones) };
        let room = cfg.room;
        let wanted = cfg.input_device.clone();
        let core = SessionCore::start(cfg, models, muted, aec);
        let s = Session {
            core,
            ended,
            mic: Mutex::new(MicState { wanted, ..Default::default() }),
            apps: Mutex::new(AppState { apps, targets, ..Default::default() }),
        };
        s.open_mic(devices);
        if room {
            log::info("in-room meeting: microphone only");
            return s;
        }
        {
            let mut a = lock(&s.apps);
            if global_mode() {
                log::info("KHAIRAN_TAP_MODE=global: capturing everything the default output plays");
                a.output = Some(OutputCapture::default());
            } else if a.apps.is_empty() {
                a.waiting = true;
                s.core.report(ErrorCode::TapFailed, messages::NO_WATCHED_APP.into(), true);
            } else if a.targets.is_empty() {
                a.waiting = true;
                s.core.report(ErrorCode::TapFailed, messages::no_app_process(&a.label()), true);
            }
        }
        s.reconcile(Instant::now());
        s
    }

    fn id(&self) -> u64 {
        NEXT_STREAM_ID.fetch_add(1, Ordering::Relaxed)
    }

    // MARK: Microphone

    fn mic_sink(&self) -> DataSink {
        let shared = self.core.shared().clone();
        Box::new(move |samples: Vec<f32>| shared.on_mic(samples))
    }

    fn open_mic(&self, devices: &DeviceSnapshot) {
        let mut m = lock(&self.mic);
        // The previous stream stops before the next one opens.
        m.stream = None;
        let source = match choose_input(m.wanted.as_deref(), &devices.inputs) {
            InputChoice::Device(id) => {
                m.fallback = false;
                Source::Microphone(Some(id))
            }
            InputChoice::Default { missing: Some(id) } => {
                if !m.fallback {
                    log::send(&Outgoing::Error {
                        code: ErrorCode::DeviceMissing,
                        message: messages::microphone_missing(&id),
                        recoverable: true,
                    });
                }
                m.fallback = true;
                Source::Microphone(None)
            }
            InputChoice::Default { missing: None } => Source::Microphone(None),
        };
        match stream::open(self.id(), source, self.mic_sink(), self.ended.clone()) {
            Ok(s) => {
                log::info(&format!("microphone open: {}", s.label));
                m.stream = Some(s);
                m.retry_at = None;
            }
            Err(e) => {
                m.retry_at = Some(Instant::now() + MIC_RETRY);
                self.core.report(ErrorCode::DeviceChanged, messages::microphone_failed(&format!("{e:#}")), true);
            }
        }
    }

    /// Another microphone without stopping the capture (`None`: the default one).
    pub(crate) fn set_input(&self, wanted: Option<String>, devices: &DeviceSnapshot) {
        {
            let mut m = lock(&self.mic);
            m.wanted = wanted;
            m.fallback = false;
        }
        self.open_mic(devices);
    }

    /// The microphone is to be opened again now (it failed or ended).
    pub(crate) fn mic_due(&self, now: Instant) -> bool {
        let m = lock(&self.mic);
        m.stream.is_none() && m.retry_at.is_some_and(|t| now >= t)
    }

    pub(crate) fn reopen_mic(&self, devices: &DeviceSnapshot) {
        self.open_mic(devices);
    }

    // MARK: Call apps

    fn app_sink(&self, id: u64, sound: Arc<AtomicU64>) -> DataSink {
        let shared = self.core.shared().clone();
        Box::new(move |samples: Vec<f32>| {
            count_sound(&sound, &samples);
            shared.on_app(id, samples);
        })
    }

    fn open_app(&self, target: &CaptureTarget) -> anyhow::Result<AppCapture> {
        let id = self.id();
        let sound = Arc::new(AtomicU64::new(0));
        let stream = stream::open(id, Source::ProcessTree(target.pid), self.app_sink(id, sound.clone()), self.ended.clone())?;
        Ok(AppCapture { target: target.clone(), stream, sound, watch: SilenceWatch::default() })
    }

    /// New capture targets (process scan, every second while listening).
    pub(crate) fn update_targets(&self, targets: Vec<CaptureTarget>, now: Instant) {
        lock(&self.apps).targets = targets;
        self.reconcile(now);
    }

    /// Opens the captures wanted, closes the others, retries failures past their delay.
    fn reconcile(&self, now: Instant) {
        if self.core.cfg.room {
            return;
        }
        let mut a = lock(&self.apps);
        if let Some(out) = a.output.as_mut() {
            if out.stream.is_some() || out.retry_at.is_some_and(|t| now < t) {
                return;
            }
            out.retry_at = Some(now + RETRY_DELAY);
            let id = self.id();
            match stream::open(id, Source::Output(out.device.clone()), self.app_sink(id, Arc::default()), self.ended.clone()) {
                Ok(s) => {
                    log::info(&format!("capturing {}", s.label));
                    out.stream = Some(s);
                }
                Err(e) => {
                    // The output the app played on may be gone: the default one next time.
                    out.device = None;
                    self.core.report(ErrorCode::TapFailed, messages::system_capture_failed(&format!("{e:#}")), true);
                }
            }
            return;
        }
        let open: Vec<u32> = a.captures.keys().copied().collect();
        let plan = targets::plan(&open, &a.targets, &a.retry_at, now);
        for pid in plan.close {
            if let Some(c) = a.captures.remove(&pid) {
                log::info(&format!("{} (process {pid}) no longer captured", c.target.app_name));
                self.core.shared().remove_stream(c.stream.id);
            }
        }
        let mut failed: Vec<String> = Vec::new();
        for t in plan.open {
            a.retry_at.insert(t.pid, now + RETRY_DELAY);
            match self.open_app(&t) {
                Ok(c) => {
                    log::info(&format!("capturing {} ({})", t.app_name, c.stream.label));
                    a.captures.insert(t.pid, c);
                }
                Err(e) => {
                    log::warn(&format!("capture of {} (process {}) failed: {e:#}", t.app_name, t.pid));
                    failed.push(format!("{e:#}"));
                }
            }
        }
        if let Some(cause) = failed.first() {
            self.core.report(ErrorCode::TapFailed, messages::app_capture_failed(&a.label(), cause), true);
        }
        let wanted: Vec<u32> = a.targets.iter().map(|t| t.pid).collect();
        a.retry_at.retain(|pid, _| wanted.contains(pid));
        if a.waiting && !a.captures.is_empty() {
            a.waiting = false;
            log::info(&format!("{} found: capturing the participants' sound", a.label()));
        }
    }

    /// Compares each app's capture with what Windows' meters say it plays; switches to the whole
    /// output when a capture stays silent while its app is heard, then follows the app from one
    /// output to the next (`fallback.rs`).
    pub(crate) fn watch_silence(&self, procs: &[ProcEntry], now: Instant) {
        if self.core.cfg.room {
            return;
        }
        let mut switched = None;
        {
            let a = &mut *lock(&self.apps);
            let elapsed = a.last_watch.map_or(Duration::ZERO, |t| now.saturating_duration_since(t));
            a.last_watch = Some(now);
            if a.output.as_ref().is_some_and(|out| out.app.is_none()) {
                return;
            }
            if a.output.is_none() && a.captures.is_empty() {
                self.keep_output(a, None, now);
                return;
            }
            let Some(meters) = Meters::read(procs) else { return };
            if let Some(out) = a.output.as_mut() {
                if !out.follow_app(elapsed, &meters, &a.apps) {
                    return;
                }
            } else if let Some(silent) = weigh_captures(a, elapsed, &meters) {
                log::warn(&format!(
                    "{}'s own capture stays silent while it plays: capturing the whole output instead",
                    silent.app.app_name
                ));
                switched = Some(silent.app.app_name.clone());
                self.switch_to_output(a, silent, &meters, now);
            } else {
                let needed = output_needed(a.captures.values().map(|c| &c.watch));
                let wanted = if needed { a.captures.values().find_map(|c| meters.output_of(c)).or(meters.default_output) } else { None };
                self.keep_output(a, wanted, now);
                self.core.shared().doubt(a.captures.values().any(|c| c.watch.doubted()));
                return;
            }
        }
        if let Some(app) = switched {
            self.core.report(ErrorCode::OutputCaptured, messages::output_captured(&app), true);
        }
        self.reconcile(now);
    }

    /// The whole output becomes the capture, from the moment the app's own one missed it.
    fn switch_to_output(&self, a: &mut AppState, silent: SilentCapture, meters: &Meters, now: Instant) {
        self.close_captures(a);
        let mut out = OutputCapture { device: silent.output, app: Some(silent.app), ..Default::default() };
        if let Some(keep) = a.keep.take()
            && out.device.as_ref().or(meters.default_output.as_ref()) == Some(&keep.device)
        {
            self.hear_kept(&keep, silent.missed, now);
            if out.device.is_some() {
                out.stream = Some(keep.stream);
            }
        }
        self.core.shared().hold_silence(None);
        a.output = Some(out);
    }

    fn close_captures(&self, a: &mut AppState) {
        for (_, c) in a.captures.drain() {
            self.core.shared().remove_stream(c.stream.id);
        }
        a.retry_at.clear();
    }

    /// Transcribes what the kept output played in the last `missed`, then all that it plays from
    /// now on: its stream waits for the lock, so nothing comes in between.
    fn hear_kept(&self, keep: &OutputKeep, missed: Duration, now: Instant) {
        let mut kept = lock(&keep.kept);
        let missed = kept.go_live(now, missed);
        self.core.shared().on_kept_sound(missed);
    }

    /// Keeps the sound of the output `wanted` next to the apps' own captures (`None`: no longer
    /// needed).
    fn keep_output(&self, a: &mut AppState, wanted: Option<String>, now: Instant) {
        if a.keep.as_ref().map(|k| &k.device) == wanted.as_ref() {
            return;
        }
        a.keep = None;
        let shared = self.core.shared().clone();
        shared.hold_silence(None);
        let Some(device) = wanted else {
            log::debug("the apps' own captures are enough: the output's sound is no longer kept");
            return;
        };
        if a.keep_retry_at.is_some_and(|t| now < t) {
            return;
        }
        let id = self.id();
        let (kept, sound) = (Arc::new(Mutex::new(KeptOutput::default())), Arc::new(AtomicU64::new(0)));
        let sink = {
            let (shared, kept, sound) = (shared.clone(), kept.clone(), sound.clone());
            Box::new(move |samples: Vec<f32>| {
                count_sound(&sound, &samples);
                // A paused listening keeps nothing.
                if shared.paused() {
                    return;
                }
                let chunk = Chunk::now(samples);
                let live = lock(&kept).push(chunk.at, chunk);
                if let Some(chunk) = live {
                    shared.on_app(id, chunk.samples);
                }
            })
        };
        match stream::open(id, Source::Output(Some(device.clone())), sink, self.ended.clone()) {
            Ok(stream) => {
                log::debug(&format!("keeping the sound of {} until the apps' own captures are trusted", stream.label));
                shared.hold_silence(Some(Duration::from_millis(self.core.cfg.silence_ms.into())));
                a.keep = Some(OutputKeep { stream, device, sound, kept });
            }
            // Only the first seconds of an app that Windows keeps to itself would be lost.
            Err(e) => {
                log::info(&format!("the output's sound is not kept: {e:#}"));
                a.keep_retry_at = Some(now + RETRY_DELAY);
            }
        }
    }

    // MARK: Windows events

    /// A stream Windows ended (device unplugged, process gone): reopened later.
    pub(crate) fn stream_ended(&self, ended: &Ended) {
        let now = Instant::now();
        {
            let mut m = lock(&self.mic);
            if m.stream.as_ref().is_some_and(|s| s.id == ended.id) {
                log::info(&format!("microphone stream ended ({}): reopening", ended.error));
                m.stream = None;
                m.retry_at = Some(now);
                return;
            }
        }
        let mut a = lock(&self.apps);
        if a.keep.as_ref().is_some_and(|k| k.stream.id == ended.id) {
            log::debug(&format!("the kept output ended ({})", ended.error));
            self.keep_output(&mut a, None, now);
            a.keep_retry_at = Some(now + RETRY_DELAY);
        }
        if let Some(out) = a.output.as_mut()
            && out.stream.as_ref().is_some_and(|s| s.id == ended.id)
        {
            log::info(&format!("output capture ended ({}): reopening", ended.error));
            out.stream = None;
            out.device = None;
            out.retry_at = Some(now + RETRY_DELAY);
        }
        let gone: Option<u32> = a.captures.iter().find(|(_, c)| c.stream.id == ended.id).map(|(pid, _)| *pid);
        if let Some(pid) = gone
            && let Some(c) = a.captures.remove(&pid)
        {
            log::info(&format!("capture of {} (process {pid}) ended ({})", c.target.app_name, ended.error));
            a.retry_at.insert(pid, now + RETRY_DELAY);
        }
        self.core.shared().remove_stream(ended.id);
    }

    /// Echo cancellation follows the default output: off with a headset, on with loudspeakers.
    fn update_aec(&self, devices: &DeviceSnapshot) {
        if self.core.cfg.room {
            return;
        }
        let wanted = aec::wanted(devices.default_output_headphones);
        let shared = self.core.shared();
        if wanted && !shared.has_aec() {
            if let Some(canceller) = EchoCanceller3::new() {
                shared.set_aec(Some(canceller));
                log::info("output on loudspeakers: echo cancellation on");
            }
        } else if !wanted && shared.has_aec() {
            shared.set_aec(None);
            log::info("output on a headset: echo cancellation off");
        }
    }

    /// The device lists changed: the chosen microphone may be back, the default output changed.
    pub(crate) fn devices_changed(&self, devices: &DeviceSnapshot) {
        self.update_aec(devices);
        let back = {
            let m = lock(&self.mic);
            m.fallback && m.wanted.as_ref().is_some_and(|w| devices.inputs.iter().any(|d| &d.id == w))
        };
        if back {
            log::info("the chosen microphone is back: switching to it");
            self.open_mic(devices);
        }
        self.reconcile(Instant::now());
    }

    // MARK: Aside, pause, mute, wake word test

    pub(crate) fn set_aside(&self, on: bool) {
        self.core.set_aside(on);
    }

    pub(crate) fn set_paused(&self, on: bool) {
        self.core.set_paused(on);
    }

    pub(crate) fn set_muted(&self, on: bool) {
        self.core.set_muted(on);
    }

    pub(crate) fn collector_start(&self) -> u64 {
        self.core.collector_start()
    }

    pub(crate) fn collector_take(&self, id: u64) -> Vec<f32> {
        self.core.collector_take(id)
    }

    pub(crate) fn language(&self) -> Option<&str> {
        self.core.cfg.language.as_deref()
    }

    pub(crate) fn start_dictation(&self) {
        self.core.start_dictation();
    }

    pub(crate) fn finish_dictation(&self) -> Vec<f32> {
        self.core.finish_dictation()
    }

    pub(crate) fn cancel_dictation(&self) {
        self.core.cancel_dictation();
    }

    // MARK: Stop

    pub(crate) fn output(&self) -> SessionOutput {
        self.core.output()
    }

    /// Stops every stream, then lets the channels transcribe what they hold.
    pub(crate) fn stop(self) {
        lock(&self.mic).stream = None;
        {
            let a = &mut *lock(&self.apps);
            let missed = a.captures.values().filter_map(|c| c.watch.missed_at_stop()).max();
            a.captures.clear();
            if let (Some(keep), Some(missed)) = (a.keep.take(), missed) {
                self.hear_kept(&keep, missed, Instant::now());
            }
            a.output = None;
        }
        self.core.finish();
    }
}

/// Echo cancellation at `start`, logged.
fn initial_aec(headphones: Option<bool>) -> Option<EchoCanceller3> {
    if !aec::wanted(headphones) {
        log::info("echo cancellation off (headset, or KHAIRAN_AEC=0)");
        return None;
    }
    let canceller = EchoCanceller3::new();
    if canceller.is_some() {
        log::info("echo cancellation on (WebRTC AEC3 through sonora, output on loudspeakers)");
    } else {
        log::warn(AEC_UNAVAILABLE);
    }
    canceller
}
