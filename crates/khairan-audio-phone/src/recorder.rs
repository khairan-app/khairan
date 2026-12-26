//! The recorder: what the core asks, the microphone, and the text that follows the sound.

use crate::engine::{Engine, Said, Work};
use crate::journal::Journal;
use crate::sound::{Reader, level, seconds};
use async_trait::async_trait;
use khairan_protocol::{AUDIO_FILES, SidecarCommand, SidecarEvent};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::task::JoinHandle;

/// The two ends the core keeps.
pub type Channels = (UnboundedSender<SidecarCommand>, UnboundedReceiver<SidecarEvent>);

/// The microphone stopped by itself. It stays closed until it is opened again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lost {
    /// A phone call.
    Call,
    /// Another app, the assistant, an alarm.
    App,
    /// The microphone itself: it does not open.
    Microphone,
}

impl Lost {
    const fn reason(self) -> &'static str {
        match self {
            Lost::Call => "call",
            Lost::App => "app",
            Lost::Microphone => "microphone",
        }
    }
}

/// Why the microphone does not open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotOpened {
    /// The user does not let the app use it.
    Denied,
    /// Something else has it.
    Taken(Lost),
    Failed(String),
}

/// The phone's microphone, in the system's own code.
#[async_trait]
pub trait Microphone: Send + Sync + 'static {
    /// Opens it: from now on it adds what it hears at the end of `file`, as it comes. `lost`: it was taken away. One that is
    /// open starts afresh.
    async fn open(&self, file: &Path, lost: UnboundedSender<Lost>) -> Result<(), NotOpened>;

    /// Closes it. All it heard is on the disk once this returns.
    async fn close(&self);

    /// Bytes the app may still write on this phone, when it says.
    async fn room(&self) -> Option<u64>;
}

/// How often the core is told how long the recording is, and how loud.
const TICK: Duration = Duration::from_millis(250);
/// How many ticks in a row an open microphone may give nothing for: a silence is sound too. Counted, not timed: an app that the
/// system froze has had none.
const STUCK: u32 = 40;
/// The seconds of sound it gives before it is opened again by itself once more.
const WORKS: f64 = 60.0;
/// How often the room left on the phone is looked at.
const LOOK: Duration = Duration::from_secs(5);
/// A second of sound on the disk.
const SECOND: f64 = 32_000.0;
/// Left to the phone, and to the text still to write.
const LEFT_FREE: f64 = 150_000_000.0;
/// Seconds of sound a phone has room for, with `free` bytes left.
#[expect(clippy::cast_precision_loss, reason = "bytes of a disk")]
#[must_use]
pub fn sound_left(free: u64) -> f64 {
    ((free as f64 - LEFT_FREE) / SECOND).max(0.0)
}

/// Seconds of sound the core is told about from there down.
const LITTLE: f64 = 2_400.0;
/// Longest stretch the level is read over.
const LEVEL_SAMPLES: usize = 4_000;
/// Before an engine that failed is started again: longer each time, until it writes something.
const FIRST_WAIT: Duration = Duration::from_secs(1);
const LONGEST_WAIT: Duration = Duration::from_secs(60);

/// Starts the recorder on the current tokio runtime.
#[must_use]
pub fn start(microphone: Arc<dyn Microphone>, engine: Arc<dyn Engine>) -> Channels {
    let (commands, asked) = unbounded_channel();
    let (tell, events) = unbounded_channel();
    tokio::spawn(
        Recorder { microphone, engine, tell, ready: false, capture: None, lost: None, little: false, rest: None, speakers: None }
            .run(asked),
    );
    (commands, events)
}

struct Recorder {
    microphone: Arc<dyn Microphone>,
    engine: Arc<dyn Engine>,
    tell: UnboundedSender<SidecarEvent>,
    /// The engine can write.
    ready: bool,
    capture: Option<Capture>,
    /// The microphone is open, and says here that it was taken away.
    lost: Option<UnboundedReceiver<Lost>>,
    /// The core was told that little room is left.
    little: bool,
    /// The text of a stopped meeting being written.
    rest: Option<Rest>,
    /// The meeting whose speakers are being told apart.
    speakers: Option<(String, Stops<()>)>,
}

/// A task that stops when it is dropped.
struct Stops<T>(JoinHandle<T>);

impl<T> Drop for Stops<T> {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// An engine at work.
struct Writing {
    said: UnboundedReceiver<Said>,
    task: Stops<anyhow::Result<()>>,
}

impl Writing {
    fn start(engine: &Arc<dyn Engine>, work: Work) -> Writing {
        let (to, said) = unbounded_channel();
        let engine = engine.clone();
        Writing { said, task: Stops(tokio::spawn(async move { engine.write(work, to).await })) }
    }

    /// The next sentence, `Err`: how it ended.
    async fn next(&mut self) -> Result<Said, anyhow::Result<()>> {
        match self.said.recv().await {
            Some(said) => Ok(said),
            None => Err((&mut self.task.0).await.unwrap_or_else(|e| Err(e.into()))),
        }
    }
}

struct Capture {
    file: PathBuf,
    journal: Journal,
    /// `from` follows the text.
    work: Work,
    writing: Option<Writing>,
    again_at: Option<tokio::time::Instant>,
    wait: Duration,
    told: f64,
    /// Ticks since the recording last grew, the microphone open.
    still: u32,
    /// How long it was when the microphone was opened again because it gave nothing.
    reopened: Option<f64>,
}

struct Rest {
    meeting_id: String,
    journal: Journal,
    total: f64,
    writing: Writing,
}

impl Recorder {
    async fn run(mut self, mut asked: UnboundedReceiver<SidecarCommand>) {
        let engine = self.engine.clone();
        let mut ready = Box::pin(async move { engine.ready().await });
        let mut tick = tokio::time::interval(TICK);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut look = tokio::time::interval(LOOK);
        look.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tokio::select! {
                cmd = asked.recv() => match cmd {
                    None | Some(SidecarCommand::Shutdown) => break,
                    Some(cmd) => self.on_command(cmd).await,
                },
                asr = &mut ready, if !self.ready => {
                    self.ready = true;
                    self.say(SidecarEvent::Ready { version: env!("CARGO_PKG_VERSION").into(), asr });
                }
                lost = lost(&mut self.lost) => self.on_lost(lost).await,
                said = live(&mut self.capture) => self.on_live(said),
                said = rest(&mut self.rest) => self.on_rest(said),
                _ = tick.tick() => {
                    self.on_tick();
                    self.still_hears().await;
                }
                _ = look.tick(), if self.lost.is_some() => {
                    self.has_room().await;
                }
            }
        }
        // The core waits for the end of this task: the sound is on the disk by then.
        self.microphone.close().await;
    }

    fn say(&self, ev: SidecarEvent) {
        let _ = self.tell.send(ev);
    }

    fn state(&self, state: &str) {
        self.say(SidecarEvent::State { state: state.into() });
    }

    fn fails(&self, code: &str, message: String) {
        self.say(SidecarEvent::Error { code: code.into(), message, recoverable: true });
    }

    async fn on_command(&mut self, cmd: SidecarCommand) {
        match cmd {
            SidecarCommand::Start { vocabulary, silence_ms, audio_dir, language, text_from, .. } => {
                // The text of the last meeting comes after: this one is being said.
                self.rest = None;
                self.speakers = None;
                let dir = PathBuf::from(audio_dir);
                let file = dir.join(AUDIO_FILES[1]);
                let mut journal = Journal::open(&dir);
                // An aside the app was killed in: nothing of this capture is part of it.
                self.noted(journal.aside(seconds(&file), false));
                let work = Work { file: file.clone(), from: text_from.unwrap_or(0.0), to: None, language, vocabulary, silence_ms };
                self.capture = Some(Capture {
                    file,
                    journal,
                    work,
                    writing: None,
                    again_at: Some(tokio::time::Instant::now()),
                    wait: FIRST_WAIT,
                    told: -1.0,
                    still: 0,
                    reopened: None,
                });
                // The core takes the sentences of this capture from here on.
                self.state("listening");
                self.open().await;
            }
            SidecarCommand::Stop => {
                self.close().await;
                self.on_tick();
                // The rest is written once the core asks for it, from the last sentence it has.
                self.capture = None;
                self.state("stopped");
            }
            SidecarCommand::Pause => {
                self.close().await;
                self.on_tick();
            }
            SidecarCommand::Resume => self.open().await,
            SidecarCommand::Aside { on } => {
                if let Some(capture) = &mut self.capture {
                    let noted = capture.journal.aside(seconds(&capture.file), on);
                    self.noted(noted);
                }
            }
            SidecarCommand::TranscribeRest { meeting_id, audio_dir, from, silence_ms, language, vocabulary } => {
                let dir = PathBuf::from(audio_dir);
                let file = dir.join(AUDIO_FILES[1]);
                let total = seconds(&file);
                self.say(SidecarEvent::RestProgress { meeting_id: meeting_id.clone(), done: from.min(total), total });
                let work = Work { file, from, to: Some(total), language, vocabulary, silence_ms };
                self.rest = Some(Rest { meeting_id, journal: Journal::open(&dir), total, writing: Writing::start(&self.engine, work) });
            }
            // Nobody asks a phone for the voiceprints.
            SidecarCommand::Diarize { meeting_id, audio_dir, file, voiceprints: _ } => {
                let file = Path::new(&audio_dir).join(file.as_deref().unwrap_or(AUDIO_FILES[1]));
                let (engine, tell, of) = (self.engine.clone(), self.tell.clone(), meeting_id.clone());
                let task = tokio::spawn(async move {
                    let _ = tell.send(match engine.speakers(&file).await {
                        Ok(turns) => SidecarEvent::Diarization { meeting_id, turns, voiceprints: vec![] },
                        Err(e) => SidecarEvent::Error { code: "diarize_failed".into(), message: format!("{e:#}"), recoverable: true },
                    });
                });
                self.speakers = Some((of, Stops(task)));
            }
            SidecarCommand::DropRest { meeting_id } => {
                self.rest.take_if(|rest| rest.meeting_id == meeting_id);
                self.speakers.take_if(|(of, _)| *of == meeting_id);
            }
            // What belongs to a computer: calls, shortcuts, sounds, devices, the calendar, dictation, files.
            _ => {}
        }
    }

    async fn close(&mut self) {
        self.lost = None;
        self.microphone.close().await;
    }

    async fn open(&mut self) {
        if self.capture.is_none() || !self.has_room().await {
            return;
        }
        let Some(capture) = &mut self.capture else { return };
        let (tell, lost) = unbounded_channel();
        let at = seconds(&capture.file);
        match self.microphone.open(&capture.file, tell).await {
            Ok(()) => {
                self.lost = Some(lost);
                let noted = capture.journal.opened(at, &jiff::ZonedDateTime::now());
                self.noted(noted);
            }
            Err(why) => {
                let reason = match &why {
                    NotOpened::Taken(lost) => *lost,
                    NotOpened::Denied | NotOpened::Failed(_) => Lost::Microphone,
                };
                self.say(SidecarEvent::Interrupted { reason: reason.reason().into() });
                match why {
                    NotOpened::Taken(_) => {}
                    NotOpened::Denied => self.say(SidecarEvent::Error {
                        code: "mic_denied".into(),
                        message: "Khairan n'a pas accès au micro".into(),
                        recoverable: true,
                    }),
                    NotOpened::Failed(e) => self.fails("device_missing", e),
                }
            }
        }
    }

    /// Whether the recording may go on. Without room the microphone is closed, and the core told to end the meeting.
    async fn has_room(&mut self) -> bool {
        let Some(left) = self.microphone.room().await.map(sound_left) else { return true };
        if left < LITTLE || self.little {
            self.little = left < LITTLE;
            self.say(SidecarEvent::Space { left });
        }
        if left > 0.0 {
            return true;
        }
        self.close().await;
        self.on_tick();
        false
    }

    /// The system does not always say that it stopped the microphone. One that gives nothing is opened again; when that does not
    /// last, it is lost, and the user is told.
    async fn still_hears(&mut self) {
        let Some(capture) = &mut self.capture else { return };
        capture.still = if self.lost.is_some() { capture.still + 1 } else { 0 };
        if capture.still < STUCK {
            return;
        }
        capture.still = 0;
        let now = capture.told;
        if capture.reopened.is_some_and(|at| now < at + WORKS) {
            tracing::error!("the microphone gives nothing any more");
            return self.on_lost(Lost::Microphone).await;
        }
        tracing::warn!("the microphone gives nothing: it is opened again");
        capture.reopened = Some(now);
        self.lost = None;
        self.open().await;
    }

    async fn on_lost(&mut self, lost: Lost) {
        // Already stopped; closed so that nothing opens it again but the user.
        self.close().await;
        self.on_tick();
        // A full disk stops the microphone too.
        if !self.has_room().await {
            return;
        }
        self.say(SidecarEvent::Interrupted { reason: lost.reason().into() });
    }

    /// The recording goes on without its journal: a sentence then has the time it was written at.
    fn noted(&self, noted: std::io::Result<()>) {
        if let Err(e) = noted {
            tracing::error!("the journal of the recording is not written: {e}");
        }
    }

    fn on_tick(&mut self) {
        let Some(capture) = &mut self.capture else { return };
        let now = seconds(&capture.file);
        if now != capture.told {
            let heard = capture.latest(now);
            capture.told = now;
            capture.still = 0;
            let _ = self.tell.send(SidecarEvent::Recorded { t: now });
            let _ = self.tell.send(SidecarEvent::Level { me: heard, them: -90.0 });
        }
        let due = capture.again_at.is_some_and(|at| at <= tokio::time::Instant::now());
        if self.ready && capture.writing.is_none() && due {
            capture.again_at = None;
            capture.writing = Some(Writing::start(&self.engine, capture.work.clone()));
        }
    }

    fn on_live(&mut self, said: Result<Said, anyhow::Result<()>>) {
        let Some(capture) = &mut self.capture else { return };
        match said {
            Ok(said) => {
                capture.wait = FIRST_WAIT;
                capture.work.from = capture.work.from.max(said.t1);
                let ev = SidecarEvent::Segment {
                    ts: capture.journal.clock(said.t0).unwrap_or_default(),
                    t0: Some(said.t0),
                    t1: Some(said.t1),
                    channel: "me".into(),
                    private: capture.journal.is_aside(said.t0, said.t1),
                    text: said.text,
                    speaker: None,
                };
                let _ = self.tell.send(ev);
            }
            Err(ended) => {
                // The sound is safe, and what it says is written from the last sentence on.
                if let Err(e) = ended {
                    tracing::warn!("what writes the text stopped: {e:#}");
                }
                capture.writing = None;
                capture.again_at = Some(tokio::time::Instant::now() + capture.wait);
                capture.wait = (capture.wait * 2).min(LONGEST_WAIT);
            }
        }
    }

    fn on_rest(&mut self, said: Result<Said, anyhow::Result<()>>) {
        let Some(rest) = &self.rest else { return };
        let meeting_id = rest.meeting_id.clone();
        match said {
            Ok(said) => {
                self.say(SidecarEvent::RestProgress { meeting_id: meeting_id.clone(), done: said.t1, total: rest.total });
                self.say(SidecarEvent::RestSegment {
                    meeting_id,
                    ts: rest.journal.clock(said.t0).unwrap_or_default(),
                    t0: said.t0,
                    t1: said.t1,
                    private: rest.journal.is_aside(said.t0, said.t1),
                    text: said.text,
                });
            }
            Err(ended) => {
                self.rest = None;
                match ended {
                    Ok(()) => self.say(SidecarEvent::RestDone { meeting_id }),
                    Err(e) => self.fails("rest_failed", format!("{e:#}")),
                }
            }
        }
    }
}

impl Capture {
    /// How loud the end of the recording is, when it has grown.
    fn latest(&self, now: f64) -> f64 {
        #[expect(clippy::cast_precision_loss, reason = "a quarter of a second")]
        let from = (now - LEVEL_SAMPLES as f64 / crate::RATE as f64).max(self.told).max(0.0);
        let heard = Reader::open(&self.file, from).and_then(|mut r| r.read(LEVEL_SAMPLES));
        heard.map_or(-90.0, |samples| level(&samples))
    }
}

async fn lost(lost: &mut Option<UnboundedReceiver<Lost>>) -> Lost {
    let told = match lost {
        Some(lost) => lost.recv().await,
        None => None,
    };
    match told {
        Some(lost) => lost,
        None => std::future::pending().await,
    }
}

async fn live(capture: &mut Option<Capture>) -> Result<Said, anyhow::Result<()>> {
    match capture.as_mut().and_then(|c| c.writing.as_mut()) {
        Some(writing) => writing.next().await,
        None => std::future::pending().await,
    }
}

async fn rest(rest: &mut Option<Rest>) -> Result<Said, anyhow::Result<()>> {
    match rest {
        Some(rest) => rest.writing.next().await,
        None => std::future::pending().await,
    }
}

#[cfg(test)]
mod tests;
