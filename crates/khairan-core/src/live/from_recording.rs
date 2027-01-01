//! The text of a meeting listened to on a computer, read in its recording once it is over: what was said before the transcription
//! model was there. A first meeting is often stopped long before that model is downloaded.

use super::*;
use crate::db::About;
use crate::local_summary::ListeningStarted;
use crate::recording_import::{CANCEL_GRACE, Failure, TempDir, follow};
use crate::time_limit::within;
use std::path::{Path, PathBuf};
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

    /// What still waited went with the sidecar: that a sentence is written does not say that all those before it are.
    pub(super) fn sidecar_gone(&mut self) {
        self.lost |= self.model_late;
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

/// A recording to transcribe, and who hears of it.
pub(crate) struct AskedFile {
    pub(super) id: String,
    pub(super) request: SidecarCommand,
    pub(super) events: mpsc::UnboundedSender<SidecarEvent>,
}

/// The recording that the sidecar transcribes.
pub(super) struct ReadFile {
    id: String,
    /// `None`: nobody waits for it any more.
    events: Option<mpsc::UnboundedSender<SidecarEvent>>,
    cancelled: bool,
}

impl Session {
    /// The sidecar takes one file at a time, and its errors do not say which one they are about: the next is asked for once it has
    /// answered about the one before.
    pub(super) fn transcribe_file(&mut self, asked: AskedFile) {
        if self.meeting.is_some() {
            return;
        }
        if self.file.is_some() {
            self.next_file = Some(asked);
        } else if self.send(asked.request) {
            self.file = Some(ReadFile { id: asked.id, events: Some(asked.events), cancelled: false });
        }
    }

    pub(super) fn cancel_file(&mut self, id: &str) {
        self.next_file.take_if(|next| next.id == id);
        if self.file.as_ref().is_some_and(|file| file.id == id && !file.cancelled) {
            self.send(SidecarCommand::CancelFile { request_id: id.into() });
            self.file.iter_mut().for_each(|file| file.cancelled = true);
        }
    }

    /// A meeting starts: nothing slows its transcription down.
    pub(super) fn leave_file(&mut self) {
        self.next_file = None;
        if let Some(file) = &mut self.file {
            file.events = None;
            let id = file.id.clone();
            self.cancel_file(&id);
        }
    }

    pub(super) fn on_file(&mut self, ev: SidecarEvent) {
        let error = if let SidecarEvent::Error { code, .. } = &ev { Some(code.as_str()) } else { None };
        self.file_lacks_model |= error == Some("file_no_model");
        let Some(file) = &self.file else { return };
        // One that was over as it was cancelled: the answer to that comes last, or first.
        let about = match &ev {
            SidecarEvent::FileProgress { request_id, .. }
            | SidecarEvent::FileSegment { request_id, .. }
            | SidecarEvent::FileDone { request_id, .. } => request_id,
            _ => &file.id,
        };
        if *about != file.id || error == Some("file_cancelled") && !file.cancelled {
            return;
        }
        let done = matches!(ev, SidecarEvent::FileDone { .. });
        let over = error.is_some() || done;
        if let Some(events) = &file.events {
            let _ = events.send(ev);
        }
        if done {
            self.live_model_is_ready();
        }
        if over {
            self.file = None;
            if let Some(next) = self.next_file.take() {
                self.transcribe_file(next);
            }
        }
    }

    /// The live model is not there. The folder of the meeting says it too: Khairan may be killed before the meeting ends.
    pub(super) fn model_is_late(&mut self) {
        let Some(m) = &self.meeting else { return };
        self.unwritten.model_missing();
        if let Some(dir) = crate::paths::meeting_subdir(&crate::paths::cache_dir(), &m.id).filter(|_| !self.records_itself()) {
            recording::mark_unwritten(&dir);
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
    if inner.sidecar_spec.is_none() {
        // `khairan daemon` may listen to nothing: the text waits for the app.
        return Err(NoModel("moteur audio introuvable : réinstallez Khairan".into()).into());
    }
    let m = inner.db.get_meeting(meeting_id)?.context("réunion introuvable")?;
    let dir = crate::paths::meeting_subdir(&crate::paths::cache_dir(), meeting_id).context("identifiant de réunion invalide")?;
    let before = inner.db.segments(meeting_id, true, true)?;
    let mut heard = vec![];
    let channels = [("them", dir.join("them.wav")), ("me", dir.join("me.wav"))];
    let channels: Vec<_> = channels.iter().filter(|(c, file)| (*c == "me" || !m.in_person()) && recording::holds_samples(file)).collect();
    if channels.is_empty() {
        bail!("pas d'audio conservé pour cette réunion");
    }
    for (channel, file) in channels {
        let there = before.iter().filter(|s| s.channel == *channel).filter_map(|s| s.t0.zip(s.t1)).collect();
        heard.extend(transcribe(inner, &m, file, there, superseded).await?.into_iter().map(|said| (*channel, said)));
        if superseded.is_cancelled() {
            return Ok(());
        }
    }
    let (new, echoes) = with_echoes(sentences(&m, &dir, heard), &before);
    let new = inner.db.insert_segments(meeting_id, &new)?;
    for id in echoes {
        inner.db.mark_echo(id)?;
        if let Some(echo) = inner.db.get_segment(id)? {
            inner.emit(CoreEvent::Segment(echo));
        }
    }
    if !new.is_empty() {
        inner.notify_about(About::Meeting(meeting_id), |confidential| CoreEvent::Notify {
            title: inner.tr("Transcription prête", "Transcript ready"),
            // A confidential meeting's title never shows in a notification.
            body: if confidential { inner.tr("Réunion confidentielle", "Confidential meeting") } else { m.title.unwrap_or_default() },
            route: Some(format!("/meetings/{meeting_id}")),
        });
    }
    for sentence in new {
        inner.emit(CoreEvent::Segment(sentence));
    }
    Ok(())
}

/// The sentences of one channel that are not `there`: their start, their end and their words. None once `superseded`.
async fn transcribe(
    inner: &Inner,
    m: &Meeting,
    file: &Path,
    there: Vec<(f64, f64)>,
    superseded: &CancellationToken,
) -> Result<Vec<(f64, f64, String)>> {
    let written = || std::fs::metadata(file).and_then(|m| Ok((m.len(), m.modified()?))).ok();
    let (copied, copy) = (written(), !there.is_empty());
    let said = transcribe_once(inner, m, file, there.clone(), superseded).await?;
    if !copy || superseded.is_cancelled() || written() == copied {
        return Ok(said);
    }
    // On a slow computer, the end of the recording is written after the stop. The sidecar has waited for it, but the copy was made
    // before.
    transcribe_once(inner, m, file, there, superseded).await
}

async fn transcribe_once(
    inner: &Inner,
    m: &Meeting,
    file: &Path,
    there: Vec<(f64, f64)>,
    superseded: &CancellationToken,
) -> Result<Vec<(f64, f64, String)>> {
    let id = format!("import-{}", uuid::Uuid::new_v4().simple());
    let folder = TempDir::new(&id)?;
    let file = without(file, there, folder.path()).await?;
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
    if !inner.send_live(LiveCmd::TranscribeFile(AskedFile { id: id.clone(), request, events })) {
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
        Err(_) => Err(SidecarGone.into()),
    }
}

/// The recording `file`, with silence in place of the sentences that are `there`: what was said just before or after one of them is
/// then a sentence of its own, and what is written is not transcribed again.
async fn without(file: &Path, there: Vec<(f64, f64)>, folder: &Path) -> Result<PathBuf> {
    if there.is_empty() {
        return Ok(file.into());
    }
    let (file, copy) = (file.to_path_buf(), folder.join(file.file_name().unwrap_or_default()));
    let copied = tokio::task::spawn_blocking(move || {
        std::fs::copy(file, &copy).map_err(anyhow::Error::from).and_then(|_| recording::silence(&copy, &there)).map(|()| copy)
    });
    copied.await?.context("dossier temporaire de l'import")
}

/// What was heard, as sentences of the meeting, in the order it was said.
fn sentences(m: &Meeting, dir: &Path, heard: Vec<(&str, (f64, f64, String))>) -> Vec<NewSegment> {
    let (asides, openings) = (aside_spans(dir), recording::openings(dir));
    let mut said: Vec<NewSegment> = heard
        .into_iter()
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
    said.sort_by(|a, b| a.t0.unwrap_or(0.0).total_cmp(&b.t0.unwrap_or(0.0)));
    said
}

/// The time of day at the second `t` of the recording.
fn hour(m: &Meeting, openings: &[(f64, jiff::ZonedDateTime)], t: f64) -> String {
    let start = khairan_protocol::parse_rfc3339(&m.started_at).map(|day| (0.0, day));
    let part = openings.iter().rfind(|(at, _)| *at <= t).cloned().or(start);
    let day = part.and_then(|(at, day)| day.checked_add(jiff::SignedDuration::try_from_secs_f64((t - at).max(0.0)).ok()?).ok());
    day.map_or_else(|| m.started_at.clone(), |day| khairan_protocol::iso8601(&day))
}

/// The new sentences, with those that the microphone took of the loudspeakers marked as such, and the ids of those that were there
/// already and turn out to be so.
fn with_echoes(mut new: Vec<NewSegment>, before: &[Segment]) -> (Vec<NewSegment>, Vec<i64>) {
    // The new ones have no id yet: theirs are below 0.
    let there = before.iter().filter(|s| !s.is_echo).map(|s| (s.id, s.t0, s.t1, s.channel.as_str(), s.text.as_str()));
    let said = (1_i64..).zip(&new).map(|(n, s)| (-n, s.t0, s.t1, s.channel.as_str(), s.text.as_str()));
    let start = |t0: Option<f64>| t0.unwrap_or(0.0);
    let mut all: Vec<_> = there.chain(said).collect();
    all.sort_by(|a, b| start(a.1).total_cmp(&start(b.1)));
    let (mut filter, mut echoes) = (EchoFilter::new(), HashSet::new());
    for (id, t0, t1, channel, text) in all {
        let (t0, t1) = (start(t0), t1.unwrap_or(start(t0)));
        match channel {
            "me" => _ = filter.check_me(id, t0, t1, text) && echoes.insert(id),
            _ => echoes.extend(filter.add_them(t0, t1, text)),
        }
    }
    (1_i64..).zip(&mut new).for_each(|(n, s)| s.is_echo = echoes.contains(&-n));
    (new, echoes.into_iter().filter(|id| *id > 0).collect())
}
