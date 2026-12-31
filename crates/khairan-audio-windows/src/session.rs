//! Capture session on Windows, from `start` to `stop`: the microphone (« me » channel), the
//! call apps' sound (« them » channel: one process loopback per watched app's root process,
//! mixed), or the whole output when per-app capture stays silent (`fallback.rs`, which also keeps
//! the output's sound aside until then) or with `KHAIRAN_TAP_MODE=global`. The echo canceller hears
//! that output from the start. Reopens what Windows ends (device unplugged, app restarted), follows
//! `set_input`, a chosen microphone that comes back and, without a chosen one, the microphone that the
//! call's app records, and turns echo cancellation on or off with the default output.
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
use khairan_audio_common::session::{OutputHeard, SessionConfig, SessionCore, SessionOutput, lock, no_app_sound};
use khairan_protocol::{ErrorCode, clock};
use wasapi::Direction;

use crate::awake::Awake;
use crate::devices::{self, DeviceSnapshot};
use crate::endpoints::{InputChoice, MicChoice};
use crate::fallback::{HEARD, KeptOutput, Observation, OutputWatch, RefusedCapture, SILENT, SilenceWatch, output_needed};
use crate::messages;
use crate::stream::{self, DataSink, Ended, Source, Stream};
use crate::targets::{self, CaptureTarget, ProcEntry, RETRY_DELAY, Tries};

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

/// Logged when the call goes through another microphone than the one listened to.
const CALL_MICROPHONE: &str = "the call records another microphone: listening to that one";

/// Stream ids, unique for the whole process: an `Ended` that arrives after its session cannot be
/// mistaken for a stream of the next one. 0 is the wake word test's microphone outside a session.
static NEXT_STREAM_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Default)]
struct MicState {
    stream: Option<Stream>,
    choice: MicChoice,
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
    tries: Tries,
    /// The call app whose own capture stays silent, followed from one output to the next (`None`:
    /// `KHAIRAN_TAP_MODE=global`, which stays on the default output).
    app: Option<CaptureTarget>,
    watch: OutputWatch,
}

/// An output heard next to the apps' own captures: by the echo canceller, and kept in memory until these are trusted.
struct OutputKeep {
    stream: Stream,
    device: String,
    /// Its sound is kept: one of the apps' own captures is not trusted yet.
    needed: bool,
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
    /// The targets whose capture could not be opened, by root process id.
    refused: HashMap<u32, RefusedCapture>,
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

    /// What is known of each app's own capture, opened or refused, with the root process id.
    fn watches(&self) -> impl Iterator<Item = (u32, &SilenceWatch)> {
        let opened = self.captures.iter().map(|(pid, c)| (*pid, &c.watch));
        opened.chain(self.refused.iter().map(|(pid, r)| (*pid, &r.watch)))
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

    /// The loudest session whose sound the capture of the tree that starts at `root` should hold.
    fn loudest(&self, root: u32) -> Option<&devices::SessionMeter> {
        self.sessions.iter().filter(|m| targets::in_tree(m.pid, root, &self.table)).max_by(|a, b| a.peak.total_cmp(&b.peak))
    }

    /// The output that one of the apps that start at `roots` plays on.
    fn output_played(&self, roots: impl IntoIterator<Item = u32>) -> Option<String> {
        roots.into_iter().find_map(|root| self.loudest(root)).map(|m| m.device_id.clone())
    }

    /// Is a program other than the app that starts at `root` heard on this output?
    fn others_heard(&self, root: u32, output: &str) -> bool {
        let mut heard = self.sessions.iter().filter(|m| m.device_id == output && m.peak >= HEARD);
        heard.any(|m| targets::another_program(m.pid, root, &self.table))
    }

    /// What is seen of the app that starts at `root`, whose capture delivered `captured`, and the output it plays on, when one
    /// of its sessions says so. `kept`: the output whose sound is kept, and how long it played.
    fn observe(
        &self,
        root: u32,
        captured: Duration,
        others_captured: bool,
        kept: Option<(&String, Duration)>,
    ) -> (Observation, Option<String>) {
        let loudest = self.loudest(root);
        let output = loudest.map(|m| m.device_id.clone());
        let device = output.as_ref().or(self.default_output.as_ref());
        let observation = Observation {
            captured,
            played: kept.filter(|(kept, _)| device == Some(kept)).map(|(_, played)| played),
            session_peak: loudest.map(|m| m.peak),
            device_peak: device.and_then(|d| self.outputs.get(d)).copied(),
            others_heard: others_captured || device.is_some_and(|d| self.others_heard(root, d)),
        };
        (observation, output)
    }
}

/// Adds the samples of a buffer that carries sound.
fn count_sound(sound: &AtomicU64, samples: &[f32]) {
    if samples.iter().any(|s| s.abs() >= SILENT) {
        sound.fetch_add(samples.len() as u64, Ordering::Relaxed);
    }
}

/// An app heard without its own capture.
struct SilentCapture {
    /// What this capture does, for the log.
    why: &'static str,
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
    // Taken at each turn, needed or not: all that the output played meanwhile would count in a later one.
    let played = a.keep.as_ref().map(|k| (k, taken(&k.sound)));
    let kept = played.filter(|(k, _)| k.needed).map(|(k, played)| (&k.device, played));
    let delivering = captured.iter().filter(|sound| !sound.is_zero()).count();
    let given_up = |why, app: &CaptureTarget, output, watch: &SilenceWatch| SilentCapture {
        why,
        app: app.clone(),
        output,
        missed: watch.missed().unwrap_or_default(),
    };
    for (c, captured) in a.captures.values_mut().zip(captured) {
        let others_captured = delivering > usize::from(!captured.is_zero());
        let (observation, output) = meters.observe(c.target.pid, captured, others_captured, kept);
        if c.watch.observe(elapsed, observation) && silent.is_none() {
            silent = Some(given_up("stays silent while it plays", &c.target, output, &c.watch));
        }
    }
    for app in &a.targets {
        let Some(refused) = a.refused.get_mut(&app.pid) else { continue };
        let (observation, output) = meters.observe(app.pid, Duration::ZERO, delivering > 0, kept);
        if refused.observe(elapsed, observation) && silent.is_none() {
            silent = Some(given_up("cannot be opened", app, output, &refused.watch));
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
        (self.device, self.stream, self.tries) = (Some(next.to_string()), None, Tries::default());
        true
    }
}

pub(crate) struct Session {
    core: SessionCore,
    ended: Sender<Ended>,
    mic: Mutex<MicState>,
    apps: Mutex<AppState>,
    /// `None` while paused: nothing is listened to, so a computer left alone may lock itself and go to sleep.
    awake: Mutex<Option<Awake>>,
}

impl Session {
    /// `call`: the microphones that the call apps record.
    #[expect(clippy::too_many_arguments, reason = "called once, by the controller, with what it holds")]
    pub(crate) fn start(
        cfg: SessionConfig,
        models: SpeechModels,
        muted: bool,
        devices: &DeviceSnapshot,
        apps: Vec<WatchedApp>,
        targets: Vec<CaptureTarget>,
        call: &[&str],
        ended: Sender<Ended>,
    ) -> Session {
        let aec = if cfg.room { None } else { initial_aec(devices.default_output_headphones) };
        let room = cfg.room;
        let mut choice = MicChoice::new(cfg.input_device.clone());
        if !room && choice.follow(call, &devices.inputs) {
            log::info(CALL_MICROPHONE);
        }
        let core = SessionCore::start(cfg, models, muted, aec);
        let s = Session {
            core,
            ended,
            mic: Mutex::new(MicState { choice, ..Default::default() }),
            apps: Mutex::new(AppState { apps, targets, ..Default::default() }),
            awake: Mutex::new(Awake::hold()),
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
                s.core.report(ErrorCode::NoAppSound, no_app_sound(&a.label()), true);
            }
        }
        s.reconcile(clock::now());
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
        let source = match m.choice.to_open(&devices.inputs) {
            InputChoice::Device(id) => {
                m.fallback = false;
                Source::Microphone(Some(id))
            }
            InputChoice::Default { missing: Some(id) } => {
                if !m.fallback {
                    log::send(&Outgoing::Error {
                        code: ErrorCode::DeviceMissing,
                        message: messages::microphone_missing(devices::name(&id).as_deref()),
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
            Err(e) if m.choice.failed() => {
                log::warn(&format!("the call's microphone cannot be opened ({e:#}): the default one instead"));
                drop(m);
                self.open_mic(devices);
            }
            Err(e) => {
                m.retry_at = Some(clock::now() + MIC_RETRY);
                let cause = if devices::none(Direction::Capture) { messages::NO_MICROPHONE.into() } else { format!("{e:#}") };
                self.core.report(ErrorCode::DeviceChanged, messages::microphone_failed(&cause), true);
            }
        }
    }

    /// Another microphone without stopping the capture (`None`: the default one).
    pub(crate) fn set_input(&self, wanted: Option<String>, devices: &DeviceSnapshot) {
        {
            let mut m = lock(&self.mic);
            m.choice.choose(wanted);
            m.fallback = false;
        }
        self.open_mic(devices);
    }

    /// The call apps record these microphones: without a chosen one, the user is listened to where the others hear them.
    pub(crate) fn follow_call(&self, call: &[&str], devices: &DeviceSnapshot) {
        if self.core.cfg.room || !lock(&self.mic).choice.follow(call, &devices.inputs) {
            return;
        }
        log::info(CALL_MICROPHONE);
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
            if out.stream.is_some() || !out.tries.due(now) {
                return;
            }
            let id = self.id();
            match stream::open(id, Source::Output(out.device.clone()), self.app_sink(id, Arc::default()), self.ended.clone()) {
                Ok(s) => {
                    log::info(&format!("capturing {}", s.label));
                    out.stream = Some(s);
                }
                Err(e) => {
                    // The output the app played on may be gone: the default one next time.
                    out.device = None;
                    let cause = if devices::none(Direction::Render) { messages::NO_OUTPUT.into() } else { format!("{e:#}") };
                    self.core.report(ErrorCode::TapFailed, messages::system_capture_failed(&cause), true);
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
                    a.refused.remove(&t.pid);
                    a.captures.insert(t.pid, c);
                }
                Err(e) => {
                    log::warn(&format!("capture of {} (process {}) failed: {e:#}", t.app_name, t.pid));
                    a.refused.entry(t.pid).or_default().failed();
                    failed.push(format!("{e:#}"));
                }
            }
        }
        if let Some(cause) = failed.first() {
            self.core.report(ErrorCode::TapFailed, messages::app_capture_failed(&a.label(), cause), true);
        }
        let wanted: Vec<u32> = a.targets.iter().map(|t| t.pid).collect();
        a.retry_at.retain(|pid, _| wanted.contains(pid));
        a.refused.retain(|pid, _| wanted.contains(pid));
        if a.waiting && !a.captures.is_empty() {
            a.waiting = false;
            log::info(&format!("{} found: capturing the participants' sound", a.label()));
        }
    }

    /// Compares each app's capture with what Windows' meters say it plays; switches to the whole
    /// output when a capture stays silent, or cannot be opened, while its app is heard, then follows
    /// the app from one output to the next (`fallback.rs`).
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
            if a.output.is_none() && a.watches().next().is_none() {
                self.hear_output(a, None, false, now);
                return;
            }
            let Some(meters) = Meters::read(procs) else { return };
            if let Some(out) = a.output.as_mut() {
                if !out.follow_app(elapsed, &meters, &a.apps) {
                    return;
                }
            } else if let Some(silent) = weigh_captures(a, elapsed, &meters) {
                log::warn(&format!("{}'s own capture {}: capturing the whole output instead", silent.app.app_name, silent.why));
                switched = Some(silent.app.app_name.clone());
                self.switch_to_output(a, silent, &meters, now);
            } else {
                let needed = output_needed(a.watches().map(|(_, watch)| watch));
                let wanted = if needed || self.core.shared().has_aec() {
                    let to_hear = a.watches().filter(|(_, watch)| !needed || !watch.trusted());
                    meters.output_played(to_hear.map(|(root, _)| root)).or(meters.default_output)
                } else {
                    None
                };
                self.hear_output(a, wanted, needed, now);
                self.core.shared().doubt(a.watches().any(|(_, watch)| watch.doubted()));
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
        a.refused.clear();
    }

    /// Transcribes what the kept output played in the last `missed`, then all that it plays from
    /// now on: its stream waits for the lock, so nothing comes in between.
    fn hear_kept(&self, keep: &OutputKeep, missed: Duration, now: Instant) {
        let mut kept = lock(&keep.kept);
        let missed = kept.go_live(now, missed);
        self.core.shared().on_kept_sound(missed);
    }

    /// The silence of the apps' own captures is held back while the output's sound is kept.
    fn hold_silence(&self, on: bool) {
        self.core.shared().hold_silence(on.then(|| Duration::from_millis(self.core.cfg.silence_ms.into())));
    }

    /// Hears the output `wanted` next to the apps' own captures (`None`: no longer). The echo canceller takes what the
    /// loudspeakers play from it: the apps' own captures may miss it. `needed`: its sound is also kept, for as long as one of
    /// these is not trusted.
    fn hear_output(&self, a: &mut AppState, wanted: Option<String>, needed: bool, now: Instant) {
        if a.keep.as_ref().map(|k| &k.device) == wanted.as_ref() {
            if let Some(keep) = a.keep.as_mut().filter(|k| k.needed != needed) {
                log::debug(if needed { "the output's sound is kept again" } else { "the output is heard for its echo only" });
                keep.needed = needed;
                lock(&keep.kept).keep(needed);
                self.hold_silence(needed);
            }
            return;
        }
        a.keep = None;
        let shared = self.core.shared().clone();
        self.hold_silence(false);
        let Some(device) = wanted else {
            log::debug("the apps' own captures are enough: the output's sound is no longer kept");
            return;
        };
        if a.keep_retry_at.is_some_and(|t| now < t) {
            return;
        }
        let id = self.id();
        let (mut keeping, sound) = (KeptOutput::default(), Arc::new(AtomicU64::new(0)));
        keeping.keep(needed);
        let kept = Arc::new(Mutex::new(keeping));
        let sink = {
            let echo = OutputHeard::new(shared.clone());
            let (kept, sound) = (kept.clone(), sound.clone());
            Box::new(move |samples: Vec<f32>| {
                echo.hear(&samples);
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
                let until = if needed { ", kept until the apps' own captures are trusted" } else { " for its echo only" };
                log::debug(&format!("hearing {}{until}", stream.label));
                self.hold_silence(needed);
                a.keep = Some(OutputKeep { stream, device, needed, sound, kept });
            }
            // Only the first seconds of an app that Windows keeps to itself would be lost.
            Err(e) => {
                log::info(&format!("the output's sound is not kept: {e:#}"));
                a.keep_retry_at = Some(now + RETRY_DELAY);
            }
        }
    }

    // MARK: Windows events

    /// The computer was plugged in or unplugged: looked at with the processes, every second.
    pub(crate) fn follow_power(&self) {
        if let Some(awake) = lock(&self.awake).as_mut() {
            awake.follow_power();
        }
    }

    /// A stream Windows ended (device unplugged, process gone): reopened later.
    pub(crate) fn stream_ended(&self, ended: &Ended) {
        let now = clock::now();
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
            self.hear_output(&mut a, None, false, now);
            a.keep_retry_at = Some(now + RETRY_DELAY);
        }
        if let Some(out) = a.output.as_mut()
            && out.stream.as_ref().is_some_and(|s| s.id == ended.id)
        {
            log::info(&format!("output capture ended ({}): reopening", ended.error));
            out.stream = None;
            out.device = None;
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
            let mut m = lock(&self.mic);
            m.choice.devices_changed();
            m.fallback && m.choice.chosen_is_present(&devices.inputs)
        };
        if back {
            log::info("the chosen microphone is back: switching to it");
            self.open_mic(devices);
        }
        self.reconcile(clock::now());
    }

    // MARK: Aside, pause, mute, wake word test

    pub(crate) fn set_aside(&self, on: bool) {
        self.core.set_aside(on);
    }

    pub(crate) fn set_paused(&self, on: bool) {
        self.core.set_paused(on);
        *lock(&self.awake) = if on { None } else { Awake::hold() };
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
            let missed = a.watches().filter_map(|(_, watch)| watch.missed_at_stop()).max();
            a.captures.clear();
            if let (Some(keep), Some(missed)) = (a.keep.take(), missed) {
                self.hear_kept(&keep, missed, clock::now());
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
