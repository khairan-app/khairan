//! The text of a meeting listened to on a computer, read in its recording once it is over: what was said before the transcription
//! model was there. A first meeting is often stopped long before that model is downloaded.

use super::*;
use crate::local_summary::ListeningStarted;
use crate::recording_import::{CANCEL_GRACE, Failure, TempDir, follow};
use crate::time_limit::within;
use std::path::Path;
use tokio_util::sync::CancellationToken;

/// The longest that one channel may take: the download of the model, then hours of sound.
const LONGEST: Duration = Duration::from_secs(4 * 3600);

/// What is said in the meeting listened to and may be in its recording only.
#[derive(Default)]
pub(super) struct Unwritten {
    /// The model was not there when listening started.
    model_late: bool,
    /// All that is said waits for it.
    waits: bool,
    /// Something will not be written by the live transcription any more.
    lost: bool,
}

impl Unwritten {
    /// Listening starts. `lost`: the meeting goes on, and something said before is not written yet.
    pub(super) fn new(lost: bool) -> Unwritten {
        Unwritten { lost, ..Default::default() }
    }

    pub(super) fn model_missing(&mut self) {
        (self.model_late, self.waits) = (true, true);
    }

    /// A sentence is written: the model is there, and what waited for it follows.
    pub(super) fn written(&mut self) {
        self.waits = false;
    }

    /// The sidecar gave up on something said. Returns whether the recording is to give it: too much had waited for the model. A
    /// computer that is only slow would not read it any faster.
    pub(super) fn skipped(&mut self) -> bool {
        self.lost |= self.model_late;
        self.model_late
    }

    /// What waited went with the sidecar.
    pub(super) fn sidecar_gone(&mut self) {
        self.lost |= self.waits;
    }

    pub(super) fn something(&self) -> bool {
        self.waits || self.lost
    }
}

/// The transcription model is not there, and why.
#[derive(Debug)]
pub(crate) struct NoModel(String);

impl std::fmt::Display for NoModel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for NoModel {}

impl Session {
    pub(super) fn transcribe_file(&mut self, id: String, request: SidecarCommand, events: mpsc::UnboundedSender<SidecarEvent>) {
        if self.meeting.is_none() && self.send(request) {
            self.file = Some((id, events));
        }
    }

    pub(super) fn cancel_file(&self, id: &str) {
        if self.file.as_ref().is_some_and(|(asked, _)| asked == id) {
            self.send(SidecarCommand::CancelFile { request_id: id.into() });
        }
    }

    /// A meeting starts: nothing slows its transcription down.
    pub(super) fn leave_file(&mut self) {
        if let Some((id, _)) = self.file.take() {
            self.send(SidecarCommand::CancelFile { request_id: id });
        }
    }

    pub(super) fn on_file(&mut self, ev: SidecarEvent) {
        let over = matches!(ev, SidecarEvent::FileDone { .. } | SidecarEvent::Error { .. });
        self.file_lacks_model |= matches!(&ev, SidecarEvent::Error { code, .. } if code == "file_no_model");
        if let Some((_, events)) = &self.file {
            let _ = events.send(ev);
        }
        if over {
            self.file = None;
        }
    }
}

/// Writes what the meeting lacks of its text, all at once, and says so.
///
/// # Errors
///
/// [`ListeningStarted`] when a meeting is listened to, and [`NoModel`] when the transcription model is not there.
pub(crate) async fn write_from_recording(inner: &Inner, meeting_id: &str, superseded: &CancellationToken) -> Result<()> {
    if inner.db.live_meeting()?.is_some() {
        return Err(ListeningStarted.into());
    }
    let m = inner.db.get_meeting(meeting_id)?.context("réunion introuvable")?;
    let dir = crate::paths::meeting_subdir(&crate::paths::cache_dir(), meeting_id).context("identifiant de réunion invalide")?;
    let mut heard = vec![];
    let channels = [("them", dir.join("them.wav")), ("me", dir.join("me.wav"))];
    let channels: Vec<_> =
        channels.iter().filter(|(c, file)| (*c == "me" || !m.in_person()) && recording::has_readable_wav(file)).collect();
    if channels.is_empty() {
        bail!("pas d'audio conservé pour cette réunion");
    }
    for (channel, file) in channels {
        heard.extend(transcribe(inner, &m, file, superseded).await?.into_iter().map(|said| (*channel, said)));
        if superseded.is_cancelled() {
            return Ok(());
        }
    }
    let before = inner.db.segments(meeting_id, true, true)?;
    let new = inner.db.insert_segments(meeting_id, &missing(&m, &dir, heard, &before))?;
    if !new.is_empty() {
        inner.emit(CoreEvent::Notify {
            title: inner.tr("Transcription prête", "Transcript ready"),
            body: m.title.unwrap_or_default(),
            route: Some(format!("/meetings/{meeting_id}")),
        });
    }
    for sentence in new {
        inner.emit(CoreEvent::Segment(sentence));
    }
    Ok(())
}

/// The sentences of one channel: their start, their end and their words. None once `superseded`.
async fn transcribe(inner: &Inner, m: &Meeting, file: &Path, superseded: &CancellationToken) -> Result<Vec<(f64, f64, String)>> {
    let id = format!("import-{}", uuid::Uuid::new_v4().simple());
    let folder = TempDir::new(&id)?;
    let request = SidecarCommand::TranscribeFile {
        request_id: id.clone(),
        file: file.to_string_lossy().into_owned(),
        audio_dir: folder.path().to_string_lossy().into_owned(),
        language: crate::report::text_language(inner, m)?,
        vocabulary: inner.settings().audio.vocabulary.clone(),
        diarize: false,
        voiceprints: false,
        // The end-of-meeting model goes over it next, as over any other meeting.
        live: true,
    };
    let (events, mut answers) = mpsc::unbounded_channel();
    if !inner.send_live(LiveCmd::TranscribeFile { id: id.clone(), request, events }) {
        bail!("session en direct indisponible");
    }
    let cancel = || inner.send_live(LiveCmd::CancelFile { id: id.clone() });
    let followed = follow(&mut answers, &id, |_| _ = cancel(), superseded, CANCEL_GRACE, |_| {});
    let Some(done) = within(LONGEST, followed).await else {
        cancel();
        bail!("transcription : délai dépassé");
    };
    match done {
        Ok(read) => Ok(read.sentences),
        Err(_) if superseded.is_cancelled() => Ok(vec![]),
        Err(Failure::Sidecar { code, .. }) if code == "file_empty" => Ok(vec![]),
        Err(Failure::Sidecar { code, message }) if code == "file_no_model" => Err(NoModel(message).into()),
        Err(Failure::Sidecar { message, .. }) => bail!(message),
        Err(_) if inner.db.live_meeting()?.is_some() => Err(ListeningStarted.into()),
        Err(_) => bail!("le sidecar audio s'est arrêté"),
    }
}

/// What the recording says and the sentences of the meeting do not, in the order it was said.
fn missing(m: &Meeting, dir: &Path, heard: Vec<(&str, (f64, f64, String))>, before: &[Segment]) -> Vec<NewSegment> {
    let (from, asides, openings) = (recording::recorded_from(dir), aside_spans(dir), recording::openings(dir));
    let mut new: Vec<NewSegment> = heard
        .into_iter()
        .filter(|(channel, (t0, t1, _))| *t0 >= from && !written(before, channel, *t0, *t1))
        .map(|(channel, (t0, t1, text))| NewSegment {
            meeting_id: m.id.clone(),
            ts: hour(m, &openings, t0),
            t0: Some(t0),
            t1: Some(t1),
            channel: channel.into(),
            speaker: speaker_of(m, channel == "me").into(),
            text,
            private: channel == "me" && asides.iter().any(|[from, to]| t1 > *from && t0 < *to),
            is_echo: false,
        })
        .collect();
    let start = |t0: Option<f64>| t0.unwrap_or(0.0);
    new.sort_by(|a, b| start(a.t0).total_cmp(&start(b.t0)));
    mark_echoes(&mut new, before);
    new
}

/// Whether sentences of that channel take half of the time between `t0` and `t1` already.
fn written(before: &[Segment], channel: &str, t0: f64, t1: f64) -> bool {
    let same = before.iter().filter(|s| s.channel == channel);
    let common: f64 = same.filter_map(|s| Some((s.t1?.min(t1) - s.t0?.max(t0)).max(0.0))).sum();
    common > 0.0 && common * 2.0 >= t1 - t0
}

/// The time of day at the second `t` of the recording.
fn hour(m: &Meeting, openings: &[(f64, jiff::ZonedDateTime)], t: f64) -> String {
    let start = khairan_protocol::parse_rfc3339(&m.started_at).map(|day| (0.0, day));
    let part = openings.iter().rfind(|(at, _)| *at <= t).cloned().or(start);
    let day = part.and_then(|(at, day)| day.checked_add(jiff::SignedDuration::try_from_secs_f64((t - at).max(0.0)).ok()?).ok());
    day.map_or_else(|| m.started_at.clone(), |day| khairan_protocol::iso8601(&day))
}

/// Marks what the microphone took of the loudspeakers, whether the sentences of the others are new or were there.
fn mark_echoes(new: &mut [NewSegment], before: &[Segment]) {
    let times = |t0: Option<f64>, t1: Option<f64>| (t0.unwrap_or(0.0), t1.or(t0).unwrap_or(0.0));
    let there = before.iter().filter(|s| s.channel == "them").map(|s| (times(s.t0, s.t1), None, s.text.clone()));
    let said = (0_i64..).zip(new.iter()).map(|(n, s)| (times(s.t0, s.t1), (s.channel == "me").then_some(n), s.text.clone()));
    let mut all: Vec<((f64, f64), Option<i64>, String)> = there.chain(said).collect();
    all.sort_by(|a, b| a.0.0.total_cmp(&b.0.0));
    let (mut echo, mut echoes) = (EchoFilter::new(), HashSet::new());
    for ((t0, t1), me, text) in all {
        match me {
            Some(n) if echo.check_me(n, t0, t1, &text) => _ = echoes.insert(n),
            Some(_) => {}
            None => echoes.extend(echo.add_them(t0, t1, &text)),
        }
    }
    for (n, sentence) in (0_i64..).zip(new) {
        sentence.is_echo = echoes.contains(&n);
    }
}
