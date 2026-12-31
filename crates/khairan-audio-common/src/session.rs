//! The system-independent half of a capture session, from `start` to `stop`: the two channel
//! pipelines (« me » and « them »), the optional WAV files, the level meter, echo cancellation,
//! the mixing of the call apps' streams, the aside, pause and mute switches, and the wake word
//! test's collectors. Port of `CaptureSession.swift`.
//!
//! Each sidecar owns the streams (microphone, call apps) and hands their 16 kHz mono buffers to
//! [`Shared::on_mic`] and [`Shared::on_app`]; it keeps its own stream bookkeeping (reopening,
//! device changes) next to a [`SessionCore`].

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::aec::EchoCanceller3;
use crate::levels::{DIGITAL_SILENCE, LevelMeter};
use crate::log::{self, RateLimiter};
use crate::models::SpeechModels;
use crate::pipeline::{ChannelPipeline, Chunk, PipelineConfig, PipelineFeed};
use crate::protocol::{Outgoing, SegmentPayload};
use crate::resample::samples;
use crate::segmenter::SAMPLE_RATE;
use crate::wav::WavWriter;
use khairan_protocol::{Channel, ErrorCode, clock, iso8601};

#[derive(Debug, Clone)]
pub struct SessionConfig {
    pub vocabulary: Vec<String>,
    pub silence_ms: u32,
    pub keep_audio: bool,
    pub audio_dir: Option<PathBuf>,
    /// Micro (`None` = micro par défaut du système, en suivant ses changements).
    pub input_device: Option<String>,
    /// Réunion en présentiel : micro seul, sans capture des apps ni annulation d'écho.
    pub room: bool,
    /// Spoken language of the meeting (`start.language`), for the spelled-letters rule.
    pub language: Option<String>,
}

/// Locks one of this module's mutexes, recovering it when poisoned: no panic may cross a sound
/// server callback, and every critical section on them leaves valid data at each step (sample
/// buffers, an optional feed, the echo canceller's frame queues), so the state stays usable.
/// The sidecars use it for their own stream bookkeeping for the same reason.
pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Sends an `error` unless the same code was already sent less than the limiter's interval ago.
pub fn report(errors: &RateLimiter, code: ErrorCode, message: String, recoverable: bool) {
    if errors.allow(code.as_str()) {
        log::send(&Outgoing::Error { code, message, recoverable });
    }
}

/// The apps listened to, by their names, in a message: the first ones only when it would not hold them all.
#[must_use]
pub fn app_list<'a>(names: impl IntoIterator<Item = &'a str>) -> String {
    let names = names.into_iter().collect::<Vec<_>>().join(", ");
    if names.is_empty() {
        return "aucune app".into();
    }
    let max = khairan_protocol::APP_LIST_MAX_CHARS;
    if names.chars().count() <= max {
        return names;
    }
    let first: String = names.chars().take(max - 1).collect();
    format!("{}…", first.rsplit_once(", ").map_or(first.as_str(), |(whole, _)| whole))
}

/// `no_app_sound`: nothing can be captured from the call apps, `apps`, as a session starts. In French, the source language: the
/// core translates it (`i18n_messages.rs`). The macOS sidecar says the same (`CaptureSession.swift`).
#[must_use]
pub fn no_app_sound(apps: &str) -> String {
    format!(
        "Seul votre micro est transcrit pour l'instant : aucun son ne vient de {apps}. Les autres participants le seront dès qu'on les entendra. Appel dans une autre app (un navigateur…) ? Cochez-la dans Réglages → Audio & transcription."
    )
}

// MARK: - Mélangeur des flux d'apps

/// Mélange plusieurs flux d'apps arrivant de façon asynchrone : le flux « principal » cadence la
/// sortie, les autres y sont ajoutés (au plus 0,5 s de retard gardé).
#[derive(Debug, Default)]
pub struct Mixer {
    bufs: HashMap<u64, Vec<f32>>,
    primary: Option<u64>,
}

const MIX_MAX_BACKLOG: usize = 8_000;

impl Mixer {
    pub fn push(&mut self, id: u64, samples: Vec<f32>) -> Vec<f32> {
        // An empty buffer takes the samples as they are: a single stream is mixed without copies.
        let buf = self.bufs.entry(id).or_default();
        if buf.is_empty() {
            *buf = samples;
        } else {
            buf.extend_from_slice(&samples);
        }
        let primary = match self.primary {
            Some(p) if self.bufs.contains_key(&p) => p,
            _ => id,
        };
        // Le flux principal s'est tu (en pause) alors qu'un autre parle : il prend le relais.
        let primary_idle = self.bufs.get(&primary).is_none_or(Vec::is_empty);
        let primary = if id != primary && primary_idle && self.bufs.get(&id).map_or(0, Vec::len) > 3_200 { id } else { primary };
        self.primary = Some(primary);
        if id != primary {
            for b in self.bufs.values_mut() {
                if b.len() > MIX_MAX_BACKLOG {
                    let drop = b.len() - MIX_MAX_BACKLOG;
                    b.drain(..drop);
                }
            }
            return vec![];
        }
        let Some(buf) = self.bufs.get_mut(&primary) else { return vec![] };
        let mut out = std::mem::take(buf);
        let n = out.len();
        for (k, b) in self.bufs.iter_mut() {
            if *k == primary {
                continue;
            }
            let take = n.min(b.len());
            for (o, s) in out.iter_mut().zip(b.drain(..take)) {
                *o = (*o + s).clamp(-1.0, 1.0);
            }
            if b.len() > MIX_MAX_BACKLOG {
                let drop = b.len() - MIX_MAX_BACKLOG;
                b.drain(..drop);
            }
        }
        out
    }

    pub fn remove(&mut self, id: u64) {
        self.bufs.remove(&id);
        if self.primary == Some(id) {
            self.primary = None;
        }
    }
}

// MARK: - État partagé avec les rappels du serveur son

#[derive(Default)]
struct Flags {
    aside: Vec<(f64, Option<f64>)>,
    collectors: HashMap<u64, Vec<f32>>,
    next_collector: u64,
}

/// Turns the aside of `intervals` on or off at `now`: the event telling the core, when it changed.
fn switch_aside(intervals: &mut Vec<(f64, Option<f64>)>, on: bool, now: f64) -> Option<Outgoing> {
    match intervals.last_mut() {
        Some(last) if last.1.is_none() => {
            if on {
                return None;
            }
            last.1 = Some(now);
        }
        _ if on => intervals.push((now, None)),
        _ => return None,
    }
    Some(Outgoing::Aside { on, t: now })
}

/// Silence given after a sound whatever happens next, for the end of the last word.
const LAST_WORD: Duration = Duration::from_millis(150);

/// The « them » channel's input and what it was given.
#[derive(Debug, Default)]
struct Them {
    /// Closed at the end of the session.
    feed: Option<PipelineFeed>,
    /// `Some`: digital silence is held back, and ends a sentence once it has lasted this long
    /// ([`Shared::hold_silence`]).
    hold_silence: Option<Duration>,
    /// The sounds wait too ([`Shared::doubt`]).
    doubted: bool,
    /// What waits because of it, oldest first.
    waiting: Vec<Chunk>,
    /// The silence since the last sound: given with the next one if the sentence goes on.
    pause: Vec<Chunk>,
    /// Silence was held back since the last buffer given.
    held_back: bool,
    /// When the last sound of the sentence in progress arrived (`None`: no sentence).
    sound_at: Option<Instant>,
    /// When the last buffer fed arrived.
    fed_at: Option<Instant>,
}

impl Them {
    fn hold_silence(&mut self, sentence_over: Option<Duration>) {
        if self.hold_silence.is_none() {
            // What was fed may have left a sentence open: the silence that follows still ends it.
            self.sound_at = self.fed_at;
        }
        self.hold_silence = sentence_over;
        if sentence_over.is_none() {
            self.doubt(false);
            self.give_pause();
        }
    }

    fn doubt(&mut self, on: bool) {
        self.doubted = on && self.hold_silence.is_some();
        if !self.doubted {
            for chunk in std::mem::take(&mut self.waiting) {
                self.feed(chunk);
            }
        }
    }

    fn push(&mut self, chunk: Chunk) {
        let Some(sentence_over) = self.hold_silence else { return self.give(chunk) };
        if chunk.samples.iter().any(|s| s.abs() >= DIGITAL_SILENCE) {
            self.sound_at = Some(chunk.at);
            self.give_pause();
            return self.give(chunk);
        }
        match self.sound_at.map(|t| chunk.at.saturating_duration_since(t)) {
            Some(silence) if silence <= LAST_WORD => self.give(chunk),
            Some(silence) if silence < sentence_over => self.pause.push(chunk),
            Some(_) => {
                self.pause.clear();
                (self.sound_at, self.held_back) = (None, true);
                self.give(Chunk { at: chunk.at, wall: chunk.wall, ..Chunk::end_of_sentence() });
            }
            None => self.held_back = true,
        }
    }

    fn push_kept(&mut self, kept: Vec<Chunk>) {
        // What waited is in what was kept, but for what is older.
        let kept_from = kept.first().map(|c| c.at);
        for chunk in std::mem::take(&mut self.waiting) {
            if kept_from.is_none_or(|from| chunk.at < from) {
                self.feed(chunk);
            }
        }
        if kept.is_empty() {
            return;
        }
        self.pause.clear();
        self.held_back = true;
        let fed_at = self.fed_at;
        for mut chunk in kept {
            if let Some(fed_at) = fed_at {
                let new = samples(chunk.at.saturating_duration_since(fed_at).as_secs_f64() * SAMPLE_RATE as f64);
                chunk.samples.drain(..chunk.samples.len().saturating_sub(new));
            }
            if !chunk.samples.is_empty() {
                let after_silence = std::mem::take(&mut self.held_back);
                self.feed(Chunk { measure_level: false, after_silence, ..chunk });
            }
        }
        self.sound_at = self.fed_at;
    }

    fn give_pause(&mut self) {
        for chunk in std::mem::take(&mut self.pause) {
            self.give(chunk);
        }
    }

    /// Feeds a buffer, or has it wait while the capture is doubted.
    fn give(&mut self, mut chunk: Chunk) {
        if !chunk.ends_sentence {
            chunk.after_silence = std::mem::take(&mut self.held_back);
        }
        if self.doubted { self.waiting.push(chunk) } else { self.feed(chunk) }
    }

    fn feed(&mut self, chunk: Chunk) {
        if !chunk.ends_sentence {
            self.fed_at = Some(chunk.at);
        }
        if let Some(feed) = &self.feed {
            feed.feed_chunk(chunk);
        }
    }

    fn close(&mut self) {
        self.hold_silence(None);
        self.feed = None;
    }
}

/// State shared with the sound server's callbacks.
///
/// No code path holds two of its locks at once.
#[expect(missing_debug_implementations, reason = "holds the echo canceller, which has no Debug with the `aec` feature")]
pub struct Shared {
    flags: Arc<Mutex<Flags>>,
    /// Read on every buffer without taking `flags`. `Relaxed`: each is a standalone switch that
    /// publishes no other memory, and a buffer racing with a toggle may land on either side.
    muted: AtomicBool,
    paused: AtomicBool,
    /// Separate from `muted`: while dictating, `me` feeds silence into the meeting pipeline and
    /// collects raw microphone samples in `dictation_buf` without altering `muted`.
    dictating: AtomicBool,
    dictation_buf: Mutex<Option<Vec<f32>>>,
    /// Level meter shared with the pipelines so `on_mic` can measure raw `me` level while dictating.
    meter: Arc<LevelMeter>,
    /// `!flags.collectors.is_empty()`, written under the `flags` lock, so microphone buffers only
    /// take that lock while a wake-word test records. `Relaxed`: the collectors themselves are
    /// read under the lock; a buffer racing with `collector_start` may be missed.
    collecting: AtomicBool,
    aec: Mutex<Option<EchoCanceller3>>,
    /// How many [`OutputHeard`] live. `Relaxed`: a buffer of an app that comes as one is made may still reach the canceller.
    outputs_heard: AtomicUsize,
    mixer: Mutex<Mixer>,
    /// Entrées des canaux, fermées à l'arrêt (les rappels du serveur son peuvent survivre un instant).
    me_feed: Mutex<Option<PipelineFeed>>,
    them: Mutex<Them>,
}

impl Shared {
    /// A microphone buffer (sound server callback).
    pub fn on_mic(&self, samples: Vec<f32>) {
        let mut processed = {
            let mut aec = lock(&self.aec);
            match aec.as_mut() {
                Some(aec) => aec.capture(&samples),
                None => samples,
            }
        };
        if processed.is_empty() {
            return;
        }
        if self.collecting.load(Ordering::Relaxed) {
            let mut f = lock(&self.flags);
            for c in f.collectors.values_mut() {
                c.extend_from_slice(&processed);
            }
        }
        if self.dictating.load(Ordering::Relaxed) {
            // Measure raw microphone level for the VU meter before zeroing `me` for the meeting
            // pipeline (so `me.wav` and live ASR stay silent without diluting the meter).
            self.meter.add(&processed, Channel::Me);
            {
                let mut buf = lock(&self.dictation_buf);
                if let Some(buf) = buf.as_mut() {
                    crate::dictation::push_bounded(buf, &processed);
                }
            }
            processed.fill(0.0);
            let feed = lock(&self.me_feed);
            if let Some(feed) = feed.as_ref() {
                feed.feed_without_level(processed);
            }
            return;
        }
        // Muted microphone or pause: silence instead (silent VAD, continuous WAV and clock).
        if self.muted.load(Ordering::Relaxed) || self.paused.load(Ordering::Relaxed) {
            processed.fill(0.0);
        }
        let feed = lock(&self.me_feed);
        if let Some(feed) = feed.as_ref() {
            feed.feed(processed);
        }
    }

    /// A buffer of the app stream `id` (sound server callback).
    pub fn on_app(&self, id: u64, samples: Vec<f32>) {
        let mut mixed = lock(&self.mixer).push(id, samples);
        if mixed.is_empty() {
            return;
        }
        if self.outputs_heard.load(Ordering::Relaxed) == 0 {
            self.played(&mixed);
        }
        if self.paused.load(Ordering::Relaxed) {
            mixed.fill(0.0);
        }
        lock(&self.them).push(Chunk::now(mixed));
    }

    /// What the loudspeakers play, for the echo canceller: one continuous sound.
    fn played(&self, samples: &[f32]) {
        if let Some(aec) = lock(&self.aec).as_mut() {
            aec.render(samples);
        }
    }

    /// Holds back the digital silence of the call apps' streams (`None`: no longer), for a sidecar
    /// that is not sure yet that the system hands it their sound and keeps another source aside: the
    /// « them » channel stays free for [`Shared::on_kept_sound`]. A silence of `sentence_over` still
    /// ends a sentence. Nothing is lost if it was real: the next sound still takes its own place.
    pub fn hold_silence(&self, sentence_over: Option<Duration>) {
        lock(&self.them).hold_silence(sentence_over);
    }

    /// While silence is held back: the call apps are heard and their streams stay silent, so a sound
    /// that these hand over (a chime) waits too. It is dropped if [`Shared::on_kept_sound`] brings it
    /// with the rest, and given once the doubt is over.
    pub fn doubt(&self, on: bool) {
        lock(&self.them).doubt(on);
    }

    /// The call apps' sound from a source kept aside until now, oldest first. What arrived since
    /// the last buffer the « them » channel was given takes its own place there. The echo canceller
    /// does not get it: it was played too long ago to be in the microphone now.
    pub fn on_kept_sound(&self, kept: Vec<Chunk>) {
        lock(&self.them).push_kept(kept);
    }

    pub fn paused(&self) -> bool {
        self.paused.load(Ordering::Relaxed)
    }

    /// The app stream `id` is closed: its pending samples are dropped from the mix.
    pub fn remove_stream(&self, id: u64) {
        lock(&self.mixer).remove(id);
    }

    /// Every app stream is gone (sound server restarted): the mix starts afresh.
    pub fn reset_mixer(&self) {
        *lock(&self.mixer) = Mixer::default();
    }

    pub fn has_aec(&self) -> bool {
        lock(&self.aec).is_some()
    }

    pub fn set_aec(&self, aec: Option<EchoCanceller3>) {
        *lock(&self.aec) = aec;
    }

    fn collector_start(&self) -> u64 {
        let mut f = lock(&self.flags);
        f.next_collector += 1;
        let id = f.next_collector;
        f.collectors.insert(id, vec![]);
        self.collecting.store(true, Ordering::Relaxed);
        id
    }

    fn collector_take(&self, id: u64) -> Vec<f32> {
        let mut f = lock(&self.flags);
        let samples = f.collectors.remove(&id).unwrap_or_default();
        self.collecting.store(!f.collectors.is_empty(), Ordering::Relaxed);
        samples
    }

    pub fn start_dictation(&self) {
        *lock(&self.dictation_buf) = Some(Vec::new());
        self.dictating.store(true, Ordering::SeqCst);
    }

    pub fn finish_dictation(&self) -> Vec<f32> {
        self.dictating.store(false, Ordering::SeqCst);
        let mut dictated = lock(&self.dictation_buf).take().unwrap_or_default();
        // The end of the last word is still in the echo canceller.
        if let Some(aec) = lock(&self.aec).as_ref() {
            crate::dictation::push_bounded(&mut dictated, aec.waiting());
        }
        dictated
    }

    pub fn cancel_dictation(&self) {
        self.dictating.store(false, Ordering::SeqCst);
        *lock(&self.dictation_buf) = None;
    }
}

/// The output that the call apps play on, heard for the echo canceller: while one lives, it takes the place of the apps' own
/// captures there, which may miss what is said.
#[expect(missing_debug_implementations, reason = "holds the shared state, which has no Debug")]
pub struct OutputHeard(Arc<Shared>);

impl OutputHeard {
    pub fn new(shared: Arc<Shared>) -> OutputHeard {
        shared.outputs_heard.fetch_add(1, Ordering::Relaxed);
        OutputHeard(shared)
    }

    /// A buffer of what the output plays (sound server callback).
    pub fn hear(&self, samples: &[f32]) {
        self.0.played(samples);
    }
}

impl Drop for OutputHeard {
    fn drop(&mut self) {
        self.0.outputs_heard.fetch_sub(1, Ordering::Relaxed);
    }
}

// MARK: - Sortie de la session

/// What the transcription of one session sends: nothing once closed, which is how `stopped`
/// stays the last word about a session that is still draining.
#[derive(Debug, Clone, Default)]
pub struct SessionOutput(Arc<Mutex<bool>>);

impl SessionOutput {
    /// Runs `send` unless the output is closed. `close` waits for a send under way.
    pub fn unless_closed(&self, send: impl FnOnce()) {
        let closed = lock(&self.0);
        if !*closed {
            send();
        }
    }

    pub fn close(&self) {
        *lock(&self.0) = true;
    }
}

/// Opens `me.wav` and `them.wav` in `audio_dir` when the meeting audio is kept (both aligned at
/// the same offset when resumed). `Err` is the message of the `recording_failed` error: the
/// capture then goes on without any file.
pub fn open_recordings(keep_audio: bool, audio_dir: Option<&Path>) -> Result<(Option<WavWriter>, Option<WavWriter>), String> {
    if !keep_audio {
        return Ok((None, None));
    }
    let not_recorded = |cause: String| {
        log::error(&format!("meeting audio not recorded: {cause}"));
        format!("L'audio de la réunion n'est pas enregistré ({cause}) : la transcription en direct continue.")
    };
    let Some(dir) = audio_dir else { return Err(not_recorded("aucun dossier audio : audio_dir".into())) };
    let open = || -> anyhow::Result<(WavWriter, WavWriter)> {
        let mut me = WavWriter::create(&dir.join("me.wav"), 16_000)?;
        let mut them = WavWriter::create(&dir.join("them.wav"), 16_000)?;
        WavWriter::align_pair(&mut me, &mut them)?;
        Ok((me, them))
    };
    match open() {
        Ok((me, them)) => Ok((Some(me), Some(them))),
        Err(e) => Err(not_recorded(format!("{e:#}"))),
    }
}

// MARK: - Session

/// The pipelines, files, levels and switches of one capture session. The sidecar feeds it
/// through [`SessionCore::shared`] and ends it with [`SessionCore::finish`].
#[expect(missing_debug_implementations, reason = "holds the shared state, which has no Debug")]
pub struct SessionCore {
    pub cfg: SessionConfig,
    pub start_instant: Instant,
    me: ChannelPipeline,
    them: ChannelPipeline,
    shared: Arc<Shared>,
    levels_stop: Arc<AtomicBool>,
    levels: Option<std::thread::JoinHandle<()>>,
    errors: Arc<RateLimiter>,
    output: SessionOutput,
}

impl SessionCore {
    /// Starts both channels. `aec` is the echo canceller chosen by the sidecar (`None` in a room
    /// meeting, with headphones or without the `aec` feature).
    pub fn start(cfg: SessionConfig, models: SpeechModels, muted: bool, aec: Option<EchoCanceller3>) -> SessionCore {
        let start_instant = clock::now();
        let start_wall = jiff::ZonedDateTime::now();
        let meter = Arc::new(LevelMeter::default());
        let errors = Arc::new(RateLimiter::new(30));

        let (me_wav, them_wav) = open_recordings(cfg.keep_audio, cfg.audio_dir.as_deref()).unwrap_or_else(|message| {
            report(&errors, ErrorCode::RecordingFailed, message, true);
            (None, None)
        });
        // The two channels' files usually fail together (disk full): the user is told once.
        let recording_reported = Arc::new(AtomicBool::new(false));

        let flags: Arc<Mutex<Flags>> = Arc::new(Mutex::new(Flags::default()));
        let output = SessionOutput::default();
        let make = |channel: Channel, wav: Option<WavWriter>| {
            let flags = flags.clone();
            let errors = errors.clone();
            let recording_reported = recording_reported.clone();
            let start_wall = start_wall.clone();
            let (segments, reports) = (output.clone(), output.clone());
            ChannelPipeline::start(PipelineConfig {
                channel,
                session_start: start_instant,
                session_start_wall: start_wall.timestamp(),
                silence_ms: cfg.silence_ms,
                vocabulary: cfg.vocabulary.clone(),
                language: cfg.language.clone(),
                models: models.clone(),
                wav,
                meter: meter.clone(),
                on_segment: Arc::new(move |u, text| {
                    let private = channel == Channel::Me && {
                        let f = lock(&flags);
                        f.aside.iter().any(|(s, e)| *s <= u.t1() && e.unwrap_or(f64::INFINITY) >= u.t0())
                    };
                    // `t1` is a sample count over the rate and does not count the time the computer
                    // slept: `clock_shift` adds it back. A value that is not finite (NaN, infinite)
                    // stamps the start of the meeting rather than a time out of range.
                    let end = jiff::SignedDuration::try_from_secs_f64(u.t1() + u.clock_shift).unwrap_or_default();
                    let ts = iso8601(&start_wall.saturating_add(end));
                    segments.unless_closed(|| {
                        log::send(&Outgoing::Segment(SegmentPayload { ts, t0: u.t0(), t1: u.t1(), channel, text, private }));
                    });
                }),
                on_error: Arc::new(move |code, msg, recoverable| match code {
                    ErrorCode::ModelMissing => reports.unless_closed(|| log::send(&Outgoing::Error { code, message: msg, recoverable })),
                    ErrorCode::RecordingFailed => {
                        if !recording_reported.swap(true, Ordering::SeqCst) {
                            log::send(&Outgoing::Error { code, message: msg, recoverable });
                        }
                    }
                    _ => reports.unless_closed(|| report(&errors, code, msg, recoverable)),
                }),
            })
        };
        let me = make(Channel::Me, me_wav);
        let them = make(Channel::Them, them_wav);
        // Le même verrou sert aux rappels du serveur son et aux segments (aparté).
        let shared = Arc::new(Shared {
            flags: flags.clone(),
            muted: AtomicBool::new(muted),
            paused: AtomicBool::new(false),
            dictating: AtomicBool::new(false),
            dictation_buf: Mutex::new(None),
            meter: meter.clone(),
            collecting: AtomicBool::new(false),
            aec: Mutex::new(aec),
            outputs_heard: AtomicUsize::new(0),
            mixer: Mutex::new(Mixer::default()),
            me_feed: Mutex::new(Some(me.sender())),
            them: Mutex::new(Them { feed: Some(them.sender()), ..Default::default() }),
        });

        // Niveaux toutes les 250 ms.
        let levels_stop = Arc::new(AtomicBool::new(false));
        let levels = {
            let stop = levels_stop.clone();
            let meter = meter.clone();
            std::thread::Builder::new()
                .name("steno.levels".into())
                .spawn(move || {
                    while !stop.load(Ordering::SeqCst) {
                        std::thread::sleep(Duration::from_millis(250));
                        let (me, them) = meter.take();
                        log::send(&Outgoing::Level { me, them });
                    }
                })
                .ok()
        };

        SessionCore { cfg, start_instant, me, them, shared, levels_stop, levels, errors, output }
    }

    /// Where the sound server's callbacks send their buffers.
    pub fn shared(&self) -> &Arc<Shared> {
        &self.shared
    }

    /// Sends an `error`, at most one per code every 30 s.
    pub fn report(&self, code: ErrorCode, message: String, recoverable: bool) {
        report(&self.errors, code, message, recoverable);
    }

    // MARK: Aparté, pause, micro coupé

    fn now(&self) -> f64 {
        clock::now().saturating_duration_since(self.start_instant).as_secs_f64()
    }

    pub fn set_aside(&self, on: bool) {
        let now = self.now();
        let changed = switch_aside(&mut lock(&self.shared.flags).aside, on, now);
        if let Some(event) = changed {
            self.output.unless_closed(|| log::send(&event));
        }
    }

    pub fn set_paused(&self, on: bool) {
        self.shared.paused.store(on, Ordering::Relaxed);
    }

    pub fn set_muted(&self, on: bool) {
        self.shared.muted.store(on, Ordering::Relaxed);
    }

    /// Enregistre `seconds` secondes du micro déjà ouvert (test du mot d'appel en réunion).
    pub fn collector_start(&self) -> u64 {
        self.shared.collector_start()
    }

    pub fn collector_take(&self, id: u64) -> Vec<f32> {
        self.shared.collector_take(id)
    }

    pub fn start_dictation(&self) {
        self.shared.start_dictation();
    }

    pub fn finish_dictation(&self) -> Vec<f32> {
        self.shared.finish_dictation()
    }

    pub fn cancel_dictation(&self) {
        self.shared.cancel_dictation();
    }

    // MARK: Arrêt

    pub fn output(&self) -> SessionOutput {
        self.output.clone()
    }

    /// Ends the session once its streams are closed: the channel inputs close, which ends their
    /// loops, then the utterances in progress are transcribed (both channels in parallel).
    pub fn finish(mut self) {
        *lock(&self.shared.me_feed) = None;
        lock(&self.shared.them).close();
        self.levels_stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.levels.take() {
            let _ = h.join();
        }
        let (me, them) = (&mut self.me, &mut self.them);
        std::thread::scope(|sc| {
            sc.spawn(|| them.finish());
            me.finish();
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pattern that the core translates, and the words of the macOS sidecar.
    #[test]
    fn the_words_of_a_session_without_any_call_app_are_those_that_the_core_translates() {
        assert_eq!(
            no_app_sound("Zoom, Slack"),
            "Seul votre micro est transcrit pour l'instant : aucun son ne vient de Zoom, Slack. Les autres participants le seront dès qu'on les entendra. Appel dans une autre app (un navigateur…) ? Cochez-la dans Réglages → Audio & transcription."
        );
    }

    /// The core cuts a longer message, and would then no longer know it.
    #[test]
    fn a_message_names_the_first_apps_of_a_long_list() {
        let known = "Microsoft Teams, Slack, Zoom, Webex, Discord, Navigateur (Google Meet…)";
        assert_eq!(app_list(known.split(", ")), known);
        assert_eq!(app_list(known.split(", ").chain(["Visio maison"])), "Microsoft Teams, Slack, Zoom, Webex, Discord…");
        assert_eq!(app_list([]), "aucune app");
        let long = "é".repeat(120);
        for apps in [app_list(known.split(", ")), app_list([long.as_str(), "Zoom"])] {
            let (list, message) = (apps.chars().count(), no_app_sound(&apps).chars().count());
            assert!(list <= khairan_protocol::APP_LIST_MAX_CHARS && message <= khairan_protocol::ERROR_MESSAGE_MAX_CHARS, "{apps}");
        }
    }

    #[test]
    fn a_closed_session_output_sends_nothing_more() {
        let output = SessionOutput::default();
        let session_side = output.clone();
        let mut sent = 0;
        session_side.unless_closed(|| sent += 1);
        output.close();
        session_side.unless_closed(|| sent += 1);
        assert_eq!(sent, 1);
    }

    #[test]
    fn recordings_that_cannot_be_created_are_reported() {
        let dir = tempfile::tempdir().unwrap();
        // Kept audio: both files are created.
        let (me, them) = open_recordings(true, Some(&dir.path().join("m1"))).unwrap();
        assert!(me.is_some() && them.is_some());
        // Audio not kept: no file, no error.
        let (me, them) = open_recordings(false, Some(&dir.path().join("m2"))).unwrap();
        assert!(me.is_none() && them.is_none());
        assert!(!dir.path().join("m2").exists());
        // The folder cannot be created (a file is in the way), or no folder was given.
        let blocker = dir.path().join("not-a-folder");
        std::fs::write(&blocker, b"").unwrap();
        for audio_dir in [Some(blocker.join("m3")), None] {
            let message = open_recordings(true, audio_dir.as_deref()).err().unwrap();
            assert!(message.starts_with("L'audio de la réunion n'est pas enregistré ("), "{message}");
            assert!(message.ends_with(") : la transcription en direct continue."), "{message}");
        }
    }

    #[test]
    fn melangeur() {
        let mut m = Mixer::default();
        assert_eq!(m.push(1, vec![0.1; 10]), vec![0.1; 10]);
        assert!(m.push(2, vec![0.2; 5]).is_empty());
        let out = m.push(1, vec![0.1; 10]);
        assert_eq!(out.len(), 10);
        assert!((out[0] - 0.3).abs() < 1e-6 && (out[9] - 0.1).abs() < 1e-6);
        // Le flux principal se tait : l'autre prend le relais au-delà de 0,2 s d'avance.
        assert!(m.push(2, vec![0.2; 4_000]).len() == 4_000);
        m.remove(2);
        assert_eq!(m.push(1, vec![0.5; 3]), vec![0.5; 3]);
    }

    #[test]
    fn mixer_survives_its_primary_stream_disappearing() {
        let mut m = Mixer::default();
        assert_eq!(m.push(1, vec![0.1; 4]), vec![0.1; 4]);
        m.remove(1);
        assert_eq!(m.push(2, vec![0.2; 4]), vec![0.2; 4]);
        m.primary = Some(9);
        assert_eq!(m.push(2, vec![0.3; 2]), vec![0.3; 2]);
    }

    type Received = Box<dyn Fn() -> Vec<Vec<f32>>>;

    fn shared(muted: bool) -> (Shared, Received, Received) {
        let (me, me_received) = PipelineFeed::for_test();
        let (them, them_received) = PipelineFeed::for_test();
        let shared = Shared {
            flags: Arc::default(),
            muted: AtomicBool::new(muted),
            paused: AtomicBool::new(false),
            dictating: AtomicBool::new(false),
            dictation_buf: Mutex::new(None),
            meter: Arc::new(LevelMeter::default()),
            collecting: AtomicBool::new(false),
            aec: Mutex::new(None),
            outputs_heard: AtomicUsize::new(0),
            mixer: Mutex::default(),
            me_feed: Mutex::new(Some(me)),
            them: Mutex::new(Them { feed: Some(them), ..Default::default() }),
        };
        let samples = |received: Vec<Chunk>| received.into_iter().map(|c| c.samples).collect();
        (shared, Box::new(move || samples(me_received())), Box::new(move || samples(them_received())))
    }

    /// #1449: the core is told when the aside starts and ends, once each.
    #[test]
    fn the_aside_is_announced_when_it_changes_only() {
        let mut intervals = vec![];
        assert!(switch_aside(&mut intervals, false, 1.0).is_none(), "not in an aside");
        assert_eq!(switch_aside(&mut intervals, true, 2.0).map(|e| e.to_line()), Some(Outgoing::Aside { on: true, t: 2.0 }.to_line()));
        assert!(switch_aside(&mut intervals, true, 3.0).is_none(), "turned on twice");
        assert_eq!(switch_aside(&mut intervals, false, 4.5).map(|e| e.to_line()), Some(Outgoing::Aside { on: false, t: 4.5 }.to_line()));
        assert!(switch_aside(&mut intervals, false, 5.0).is_none(), "turned off twice");
        assert_eq!(intervals, vec![(2.0, Some(4.5))]);
    }

    #[test]
    fn muted_and_paused_buffers_become_silence_of_the_same_length() {
        let (s, me, them) = shared(true);
        s.on_mic(vec![0.5; 320]);
        assert_eq!(me(), vec![vec![0.0; 320]]);
        s.muted.store(false, Ordering::Relaxed);
        s.on_mic(vec![0.5; 320]);
        assert_eq!(me(), vec![vec![0.5; 320]]);
        s.paused.store(true, Ordering::Relaxed);
        s.on_mic(vec![0.5; 160]);
        s.on_app(7, vec![0.25; 160]);
        assert_eq!(me(), vec![vec![0.0; 160]]);
        assert_eq!(them(), vec![vec![0.0; 160]]);
        s.paused.store(false, Ordering::Relaxed);
        s.on_app(7, vec![0.25; 160]);
        assert_eq!(them(), vec![vec![0.25; 160]]);
    }

    /// `seconds` of `value`, whose last sample arrives `at` seconds after `start`.
    fn heard_for(start: Instant, at: f64, value: f32, seconds: f64) -> Chunk {
        Chunk { at: start + Duration::from_secs_f64(at), ..Chunk::now(vec![value; samples(seconds * 16_000.0)]) }
    }

    fn heard(start: Instant, at: f64, value: f32) -> Chunk {
        heard_for(start, at, value, 1.0)
    }

    /// What a channel was given: when, how loud (`None`: the sentence is over), and whether silence was held back just
    /// before.
    fn given(chunks: &[Chunk], start: Instant) -> Vec<(f64, Option<f32>, bool)> {
        chunks
            .iter()
            .map(|c| (((c.at - start).as_secs_f64() * 100.0).round() / 100.0, c.samples.first().copied(), c.after_silence))
            .collect()
    }

    /// The call apps' channel while their captures are not trusted: a sentence is over after one second.
    fn holding() -> (Them, impl Fn() -> Vec<Chunk>) {
        let (feed, chunks) = PipelineFeed::for_test();
        let mut them = Them { feed: Some(feed), ..Default::default() };
        them.hold_silence(Some(Duration::from_secs(1)));
        (them, chunks)
    }

    #[test]
    fn silence_is_held_back_and_still_ends_the_sentence() {
        let start = Instant::now();
        let (mut them, chunks) = holding();
        // Nothing heard yet: no sentence to end.
        them.push(heard(start, 1.0, 0.0));
        them.push(heard(start, 2.0, 0.00005));
        them.push(heard(start, 3.0, 0.3));
        for at in [4.0, 5.0, 6.0] {
            them.push(heard(start, at, 0.0));
        }
        them.push(heard(start, 7.0, 0.2));
        them.push(heard(start, 9.0, 0.0));
        // Held back no longer, then again: a sentence said meanwhile ends too.
        them.hold_silence(None);
        them.push(heard(start, 12.0, 0.0));
        them.push(heard(start, 13.0, 0.4));
        them.hold_silence(Some(Duration::from_secs(1)));
        them.push(heard(start, 14.0, 0.0));
        them.push(heard(start, 15.0, 0.0));
        let expected = [
            (3.0, Some(0.3), true),
            (4.0, None, false),
            (7.0, Some(0.2), true),
            (9.0, None, false),
            (12.0, Some(0.0), true),
            (13.0, Some(0.4), false),
            (14.0, None, false),
        ];
        assert_eq!(given(&chunks(), start), expected);
    }

    #[test]
    fn the_last_word_keeps_a_little_silence() {
        let start = Instant::now();
        let (mut them, chunks) = holding();
        them.push(heard(start, 1.0, 0.3));
        for tenth in 1..=12 {
            them.push(heard_for(start, 1.0 + f64::from(tenth) / 10.0, 0.0, 0.1));
        }
        assert_eq!(given(&chunks(), start), [(1.0, Some(0.3), false), (1.1, Some(0.0), false), (2.0, None, false)]);
    }

    #[test]
    fn a_pause_does_not_cut_the_sentence() {
        let start = Instant::now();
        let (mut them, chunks) = holding();
        them.push(heard(start, 1.0, 0.3));
        for tenth in 11..=17 {
            them.push(heard_for(start, f64::from(tenth) / 10.0, 0.0, 0.1));
        }
        them.push(heard_for(start, 1.8, 0.3, 0.1));
        let expected: Vec<_> =
            (10..=18).map(|tenth| (f64::from(tenth) / 10.0, Some(if (11..18).contains(&tenth) { 0.0 } else { 0.3 }), false)).collect();
        assert_eq!(given(&chunks(), start), expected);
    }

    #[test]
    fn a_sound_kept_aside_follows_what_the_channel_was_given() {
        let start = Instant::now();
        let (mut them, chunks) = holding();
        // A chime handed over by the app's own capture, then nothing.
        them.push(heard(start, 1.0, 0.1));
        for at in 2..=8 {
            them.push(heard(start, f64::from(at), 0.0));
        }
        // What the output played meanwhile, half a second behind: the chime again, then the voice.
        them.push_kept((1..=8).map(|at| heard(start, f64::from(at) + 0.5, if at < 2 { 0.1 } else { 0.4 })).collect());
        them.push(heard(start, 9.5, 0.5));
        let chunks = chunks();
        let live: Vec<bool> = chunks.iter().map(|c| c.measure_level).collect();
        assert_eq!(
            live,
            [true, true, false, false, false, false, false, false, false, false, true],
            "an old sound does not move the meter"
        );
        let lengths: Vec<usize> = chunks.iter().map(|c| c.samples.len()).collect();
        assert_eq!(lengths[..4], [16_000, 0, 8_000, 16_000], "the half that the channel was not given");
        let mut expected = vec![(1.0, Some(0.1), false), (2.0, None, false), (1.5, Some(0.1), true)];
        expected.extend((2..=8).map(|at| (f64::from(at) + 0.5, Some(0.4), false)));
        expected.push((9.5, Some(0.5), false));
        assert_eq!(given(&chunks, start), expected);
    }

    /// Somebody joins while others talk, before the capture was given up on: Windows hands over the chime, not the voices.
    #[test]
    fn a_sound_waits_while_the_capture_is_known_to_miss_something() {
        let start = Instant::now();
        let (mut them, chunks) = holding();
        them.push(heard(start, 1.0, 0.0));
        them.doubt(true);
        them.push(heard(start, 2.0, 0.0));
        them.push(heard(start, 3.0, 0.1));
        them.push(heard(start, 4.0, 0.0));
        assert_eq!(given(&chunks(), start), [], "the voices would have no place left before the chime");
        // The output becomes the capture: it played the voices, and the chime.
        them.push_kept((1..=4).map(|at| heard(start, f64::from(at), 0.4)).collect());
        them.hold_silence(None);
        them.push(heard(start, 5.0, 0.5));
        let expected = [(1.0, true), (2.0, false), (3.0, false), (4.0, false)].map(|(at, after_silence)| (at, Some(0.4), after_silence));
        let chunks = given(&chunks(), start);
        assert_eq!(chunks[..4], expected, "the chime is not given twice");
        assert_eq!(chunks[4..], [(5.0, Some(0.5), false)]);
    }

    #[test]
    fn a_sound_that_waited_is_given_once_the_capture_works_after_all() {
        let start = Instant::now();
        let expected = [(1.0, Some(0.3), false), (2.0, None, false), (4.0, Some(0.2), true)];
        let doubted = || {
            let (mut them, chunks) = holding();
            them.doubt(true);
            them.push(heard(start, 1.0, 0.3));
            them.push(heard(start, 2.0, 0.0));
            them.push(heard(start, 3.0, 0.0));
            them.push(heard(start, 4.0, 0.2));
            assert!(chunks().is_empty());
            (them, chunks)
        };
        let (mut them, chunks) = doubted();
        them.doubt(false);
        assert_eq!(given(&chunks(), start), expected);
        // The output could not be kept, or no longer is.
        let (mut them, chunks) = doubted();
        them.push_kept(vec![]);
        assert_eq!(given(&chunks(), start), expected);
        let (mut them, chunks) = doubted();
        them.hold_silence(None);
        assert_eq!(given(&chunks(), start), expected);
        // The listening stops.
        let (mut them, chunks) = doubted();
        them.close();
        assert_eq!(given(&chunks(), start), expected);
    }

    #[test]
    fn a_sound_older_than_what_was_kept_is_not_lost() {
        let start = Instant::now();
        let (mut them, chunks) = holding();
        them.doubt(true);
        them.push(heard(start, 1.0, 0.3));
        them.push(heard(start, 90.0, 0.1));
        them.push_kept(vec![heard(start, 89.0, 0.4), heard(start, 90.0, 0.4)]);
        assert_eq!(given(&chunks(), start), [(1.0, Some(0.3), false), (89.0, Some(0.4), true), (90.0, Some(0.4), false)]);
    }

    #[test]
    fn collectors_record_the_microphone_only_while_running() {
        let (s, me, _) = shared(true);
        s.on_mic(vec![0.1; 10]);
        assert!(!s.collecting.load(Ordering::Relaxed));
        let first = s.collector_start();
        s.on_mic(vec![0.2; 10]);
        let second = s.collector_start();
        // The wake-word test hears the microphone even while it is muted for the meeting.
        assert_eq!(s.collector_take(first), vec![0.2; 10]);
        assert!(s.collecting.load(Ordering::Relaxed));
        assert!(s.collector_take(second).is_empty());
        assert!(!s.collecting.load(Ordering::Relaxed));
        assert!(s.collector_take(first).is_empty());
        s.on_mic(vec![0.3; 10]);
        assert_eq!(me(), vec![vec![0.0; 10]; 3]);
    }

    fn poison<T: Send>(m: &Mutex<T>) {
        std::thread::scope(|sc| {
            let poisoner = sc.spawn(|| {
                let _guard = m.lock();
                panic!("poisoning the lock on purpose");
            });
            assert!(poisoner.join().is_err());
        });
        assert!(m.is_poisoned());
    }

    #[test]
    fn poisoned_locks_do_not_stop_the_callbacks() {
        let (s, me, them) = shared(false);
        poison(&s.flags);
        poison(&s.aec);
        poison(&s.mixer);
        poison(&s.me_feed);
        poison(&s.them);
        let id = s.collector_start();
        s.on_mic(vec![0.5; 4]);
        s.on_app(1, vec![0.25; 4]);
        assert_eq!(me(), vec![vec![0.5; 4]]);
        assert_eq!(them(), vec![vec![0.25; 4]]);
        assert_eq!(s.collector_take(id), vec![0.5; 4]);
    }

    /// With the microphone on (not muted), the meeting pipeline hears the voice before and after
    /// the dictation but only silence of the same length during it, while the dictation and the VU
    /// meter get the raw voice; a muted microphone stays muted.
    #[test]
    fn dictation_silences_me_measures_raw_level_and_preserves_mute() {
        let (s, me, them) = shared(false);
        s.on_mic(vec![0.25; 160]);
        assert_eq!(me(), vec![vec![0.25; 160]], "the unmuted microphone reaches the meeting");
        s.meter.take();
        s.start_dictation();
        s.on_mic(vec![0.25; 320]);
        s.on_app(3, vec![0.5; 320]);
        assert_eq!(me(), vec![vec![0.0; 320]], "meeting pipeline receives silence during dictation");
        assert_eq!(them(), vec![vec![0.5; 320]], "the call's sound goes on");
        let (me_db, _) = s.meter.take();
        assert!(me_db > -20.0, "VU meter measures raw dictation level ({me_db} dB)");
        assert_eq!(s.finish_dictation(), vec![0.25; 320]);
        assert!(!s.muted.load(Ordering::Relaxed), "mute flag is never touched by dictation");
        s.on_mic(vec![0.25; 160]);
        assert_eq!(me(), vec![vec![0.25; 160]], "the meeting hears the microphone again");

        let (s, me, _) = shared(true);
        s.start_dictation();
        s.on_mic(vec![0.25; 320]);
        assert_eq!(me(), vec![vec![0.0; 320]]);
        assert_eq!(s.finish_dictation(), vec![0.25; 320], "a muted meeting still lets the dictation hear the voice");
        assert!(s.muted.load(Ordering::Relaxed), "mute flag is never touched by dictation");
    }

    /// The others' voice, missed by their app's own capture, is taken out of the microphone thanks to the output that plays it;
    /// the silence of that capture does not come in between. Without the output, the app is heard again.
    #[cfg(all(feature = "aec", any(target_os = "linux", windows)))]
    #[test]
    fn the_echo_canceller_hears_the_output_rather_than_an_app() {
        let (s, me, _) = shared(false);
        let s = Arc::new(s);
        let left = |hear: &dyn Fn(&[f32])| {
            s.set_aec(EchoCanceller3::new());
            crate::aec::tests::left_when(320, |played, mic| {
                hear(played);
                s.on_mic(mic);
                me().concat()
            })
        };
        let output = OutputHeard::new(s.clone());
        let missed_by_the_app = left(&|played| {
            output.hear(played);
            s.on_app(1, vec![0.0; played.len()]);
        });
        assert!(missed_by_the_app < 0.001, "{missed_by_the_app} of it is left");
        drop(output);
        let given_by_the_app = left(&|played| s.on_app(1, played.to_vec()));
        assert!(given_by_the_app < 0.001, "{given_by_the_app} of it is left");
    }

    /// The echo canceller holds the microphone's last instants back: a dictation ends with the word that was being said.
    #[cfg(all(feature = "aec", any(target_os = "linux", windows, target_os = "macos")))]
    #[test]
    fn a_dictation_ends_with_what_the_echo_canceller_still_holds() {
        let (s, ..) = shared(false);
        s.set_aec(EchoCanceller3::new());
        s.start_dictation();
        s.on_mic(vec![0.0; 3_200]);
        s.on_mic(vec![0.25; 50]);
        assert!(s.finish_dictation().ends_with(&[0.25; 50]));
    }
}
