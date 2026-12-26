//! A meeting recorded by the recorder inside the app: the sound goes to the disk without the core, the text follows
//! it, during the meeting and after.

use super::*;
use crate::context::{RecordedHere, TextState};
use crate::core::{Core, CoreOptions, DeviceKind};
use crate::model::JobKind;
use std::io::Write;
use std::sync::Mutex;

/// The recorder's side, played by the test.
struct Played {
    core: Core,
    asked: mpsc::UnboundedReceiver<SidecarCommand>,
    says: mpsc::UnboundedSender<SidecarEvent>,
}

type Ends = (mpsc::UnboundedReceiver<SidecarCommand>, mpsc::UnboundedSender<SidecarEvent>);

/// A phone's core over `db`, whose recorder hands its two ends to the test at each start.
fn phone(db: crate::db::Db) -> (Core, Arc<Mutex<Vec<Ends>>>) {
    let ends: Arc<Mutex<Vec<Ends>>> = Arc::default();
    let kept = ends.clone();
    let recorder = InAppRecorder::new(move || {
        let (commands, asked) = mpsc::unbounded_channel();
        let (says, events) = mpsc::unbounded_channel();
        kept.lock().unwrap().push((asked, says));
        (commands, events)
    });
    let options = CoreOptions { device: DeviceKind::Phone, recorder: Some(recorder), ..Default::default() };
    let core = Core::new(db, options).unwrap();
    core.start_background();
    (core, ends)
}

async fn until<T>(mut found: impl FnMut() -> Option<T>) -> T {
    let waited = async {
        loop {
            if let Some(t) = found() {
                return t;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(60), waited).await.expect("never came")
}

impl Played {
    async fn new(db: crate::db::Db) -> Played {
        let (core, ends) = phone(db);
        let (asked, says) = until(|| ends.lock().unwrap().pop()).await;
        Played { core, asked, says }
    }

    /// The next command that matters here.
    async fn asked(&mut self) -> SidecarCommand {
        loop {
            let cmd = tokio::time::timeout(Duration::from_secs(60), self.asked.recv()).await.expect("nothing asked").expect("gone");
            if !matches!(cmd, SidecarCommand::Watch { .. } | SidecarCommand::Hotkeys { .. }) {
                return cmd;
            }
        }
    }

    fn says(&self, ev: SidecarEvent) {
        self.says.send(ev).unwrap();
    }

    /// `t0..t1` of the recording holds `text`.
    fn sentence(&self, t0: f64, t1: f64, text: &str, private: bool) {
        self.says(SidecarEvent::Segment {
            ts: now_iso(),
            t0: Some(t0),
            t1: Some(t1),
            channel: "me".into(),
            text: text.into(),
            private,
            speaker: None,
        });
    }

    async fn start(&mut self) -> (Meeting, Option<f64>) {
        let core = self.core.clone();
        let started = tokio::spawn(async move { core.start_meeting(Some("Point Cygne".into())).await });
        let SidecarCommand::Start { audio_dir, text_from, room, .. } = self.asked().await else { panic!("not a start") };
        assert!(room, "a phone hears the room");
        assert!(std::path::Path::new(&audio_dir).join("me.wav").is_file(), "ready for the first second");
        self.says(SidecarEvent::State { state: "listening".into() });
        (started.await.unwrap().unwrap(), text_from)
    }

    /// « Reprendre » on the meeting just stopped. The second its text goes on from.
    async fn resumes(&mut self, id: &str) -> Option<f64> {
        let (core, id) = (self.core.clone(), id.to_string());
        let resumed = tokio::spawn(async move { core.resume_stopped_meeting(&id).await });
        let SidecarCommand::Start { text_from, .. } = self.asked().await else { panic!("not a start") };
        resumed.await.unwrap().unwrap();
        self.says(SidecarEvent::State { state: "listening".into() });
        text_from
    }

    async fn stop(&mut self) {
        let core = self.core.clone();
        let stopped = tokio::spawn(async move { core.stop_meeting().await });
        assert_eq!(self.asked().await, SidecarCommand::Stop);
        self.says(SidecarEvent::State { state: "stopped".into() });
        stopped.await.unwrap().unwrap();
    }

    /// The system ends the app while it records `m`, at half a sample. The last sound was an hour ago, an hour after the start:
    /// there were long pauses. Answers when that was.
    fn killed(&self, db: &crate::db::Db, m: &Meeting) -> jiff::Timestamp {
        let mut file = std::fs::OpenOptions::new().append(true).open(wav(&m.id)).unwrap();
        file.write_all(&[7]).unwrap();
        let start = khairan_protocol::parse_rfc3339(&m.started_at).unwrap().timestamp();
        let heard = start - jiff::SignedDuration::from_hours(1);
        db.with(|c| {
            c.execute(
                "UPDATE meetings SET started_at=?1",
                [khairan_protocol::iso8601(&(heard - jiff::SignedDuration::from_hours(1)).to_zoned_datetime(jiff::tz::TimeZone::UTC))],
            )
        })
        .unwrap();
        file.set_modified(std::time::UNIX_EPOCH + Duration::from_secs(u64::try_from(heard.as_second()).unwrap())).unwrap();
        let session = self.core.inner.live.lock().unwrap().take();
        drop(session);
        heard
    }

    /// What writes the text is there.
    fn ready(&self) {
        self.says(SidecarEvent::Ready { version: "1".into(), asr: "played".into() });
    }

    /// `t0..t1` of the recording of a stopped meeting holds `text`.
    fn rest(&self, id: &str, t0: f64, t1: f64, text: &str) {
        self.says(SidecarEvent::RestSegment { meeting_id: id.into(), ts: now_iso(), t0, t1, text: text.into(), private: false });
    }

    /// All that was said before this was heard.
    async fn heard(&self) {
        let name = uuid::Uuid::new_v4().to_string();
        self.says(SidecarEvent::Devices {
            inputs: vec![crate::sidecar::AudioDevice { id: name.clone(), ..Default::default() }],
            outputs: vec![],
        });
        until(|| self.core.audio_devices().inputs.iter().any(|d| d.id == name).then_some(())).await;
    }

    /// Writes the rest of the text of `id`, then who speaks. The second the text was asked from.
    async fn writes(&mut self, id: &str) -> f64 {
        let SidecarCommand::TranscribeRest { from, meeting_id, .. } = self.asked().await else { panic!("not the rest") };
        assert_eq!(meeting_id, id);
        self.says(SidecarEvent::RestDone { meeting_id });
        let SidecarCommand::Diarize { meeting_id, .. } = self.asked().await else { panic!("not who speaks") };
        assert_eq!(meeting_id, id);
        self.says(SidecarEvent::Diarization { meeting_id, turns: vec![], voiceprints: vec![] });
        until(|| (self.status(id) == "done").then_some(())).await;
        from
    }

    /// Deletes a meeting being written: the recorder is told at once, and nothing says that it is.
    async fn deletes(&mut self, id: &str) {
        assert!(self.core.live_state().writing.is_some());
        self.core.trash_meeting(id).unwrap();
        assert_eq!(self.asked().await, SidecarCommand::DropRest { meeting_id: id.into() });
        assert!(self.core.live_state().writing.is_none());
    }

    /// Records another meeting while `id` is being written, or about to be: it waits for the end, and nothing failed.
    async fn records_another(&mut self, id: &str) -> Meeting {
        let (m, _) = self.start().await;
        hear(&m.id, 5);
        self.ready();
        until(|| (self.here(id).text == TextState::Waiting).then_some(())).await;
        assert!(self.core.live_state().writing.is_none());
        self.core.inner.jobs_notify.notify_one();
        let asked = tokio::time::timeout(Duration::from_millis(200), self.asked()).await;
        assert!(asked.is_err(), "{asked:?}");
        let tries: i64 = self.core.db().with(|c| c.query_row("SELECT sum(attempts) FROM jobs", [], |r| r.get(0))).unwrap();
        assert_eq!((self.here(id).text, tries), (TextState::Waiting, 0));
        self.stop().await;
        m
    }

    /// The database takes no sentence, as when the disk is full.
    fn refuses(&self, on: bool) {
        let sql = match on {
            true => "CREATE TRIGGER full BEFORE INSERT ON segments BEGIN SELECT RAISE(ABORT, 'database or disk is full'); END",
            false => "DROP TRIGGER full",
        };
        self.core.db().with(|c| c.execute_batch(sql)).unwrap();
    }

    fn here(&self, id: &str) -> RecordedHere {
        self.core.meeting_context(id).unwrap().recorded_here.unwrap()
    }

    fn texts(&self, id: &str) -> Vec<(String, f64, bool)> {
        let written = self.core.db().segments(id, true, true).unwrap();
        written.into_iter().map(|s| (s.text, s.t0.unwrap(), s.private)).collect()
    }

    fn status(&self, id: &str) -> String {
        self.core.db().get_meeting(id).unwrap().unwrap().status
    }
}

fn wav(id: &str) -> std::path::PathBuf {
    crate::paths::cache_dir().join(id).join("me.wav")
}

/// What the native side does: it adds sound at the end of the file, and nothing else.
fn hear(id: &str, seconds: usize) {
    let mut file = std::fs::OpenOptions::new().append(true).open(wav(id)).unwrap();
    file.write_all(&vec![1; seconds * 32_000]).unwrap();
}

#[tokio::test]
async fn a_meeting_is_over_once_its_text_and_its_speakers_are_written() {
    let mut phone = Played::new(crate::db::Db::open_in_memory().unwrap()).await;
    let (m, text_from) = phone.start().await;
    assert_eq!(text_from, Some(0.0));
    assert!(m.in_person());
    hear(&m.id, 10);
    phone.sentence(1.0, 4.0, "On garde le plan Hublot.", false);
    // Said while an aside was on, written after it.
    phone.sentence(4.0, 5.0, "Entre nous, c'est serré.", true);
    phone.stop().await;
    assert_eq!(phone.texts(&m.id), [("On garde le plan Hublot.".into(), 1.0, false), ("Entre nous, c'est serré.".into(), 4.0, true)]);
    assert_eq!(phone.status(&m.id), "ended");
    assert!(recording::has_readable_wav(&wav(&m.id)), "the header says what the file holds");
    assert!(!phone.core.db().has_job(JobKind::Report, &m.id, &["pending", "running"]).unwrap());

    // The rest waits for what writes it.
    assert!(phone.core.db().has_job(JobKind::Diarize, &m.id, &["pending"]).unwrap());
    phone.says(SidecarEvent::Ready { version: "1".into(), asr: "played".into() });
    let SidecarCommand::TranscribeRest { from, meeting_id, .. } = phone.asked().await else { panic!("not the rest") };
    assert_eq!((from, meeting_id.as_str()), (5.0, m.id.as_str()));
    phone.says(SidecarEvent::RestProgress { meeting_id: m.id.clone(), done: 5.0, total: 10.0 });
    let writing = until(|| phone.core.live_state().writing).await;
    assert_eq!((writing.meeting_id.as_str(), writing.done_s, writing.total_s), (m.id.as_str(), 5.0, 10.0));
    phone.says(SidecarEvent::RestSegment {
        meeting_id: m.id.clone(),
        ts: now_iso(),
        t0: 6.0,
        t1: 9.0,
        text: "Rendez-vous jeudi.".into(),
        private: false,
    });
    phone.says(SidecarEvent::RestDone { meeting_id: m.id.clone() });
    assert!(matches!(phone.asked().await, SidecarCommand::Diarize { file: Some(f), .. } if f == "me.wav"));
    assert!(phone.core.live_state().writing.is_some_and(|w| w.speakers));
    assert!(wav(&m.id).is_file());
    let turn = |speaker: &str, t0, t1| Turn { speaker: speaker.into(), t0, t1 };
    phone.says(SidecarEvent::Diarization {
        meeting_id: m.id.clone(),
        turns: vec![turn("a", 0.0, 5.0), turn("b", 5.5, 10.0)],
        voiceprints: vec![],
    });
    until(|| (phone.status(&m.id) == "done").then_some(())).await;
    let written = phone.core.db().segments(&m.id, false, false).unwrap();
    let speakers: Vec<_> = written.into_iter().map(|s| s.speaker).collect();
    assert_eq!(speakers, ["Eux-1", "Eux-2"]);
    assert_eq!(phone.core.live_state().writing, None);
    until(|| (!wav(&m.id).exists()).then_some(())).await;
}

/// What was said aside is only known once the text is written: until then the recording itself is what is listened to,
/// and nothing is kept for good.
#[tokio::test]
async fn the_sound_kept_waits_for_the_text_which_says_what_was_an_aside() {
    let mut phone = Played::new(crate::db::Db::open_in_memory().unwrap()).await;
    let (m, _) = phone.start().await;
    phone.core.set_keep_audio(&m.id, true).unwrap();
    hear(&m.id, 10);
    let served = |phone: &Played| phone.core.meeting_audio_chunk(&m.id, None).unwrap().map(|c| c.total);
    assert_eq!(served(&phone), None, "still being recorded");
    phone.stop().await;
    crate::meeting_audio::maintain(&phone.core.inner).unwrap();
    assert_eq!(phone.core.meeting_audio(&m.id).unwrap().state, "on");
    assert_eq!(served(&phone), Some(44 + 320_000));

    phone.says(SidecarEvent::Ready { version: "1".into(), asr: "played".into() });
    assert!(matches!(phone.asked().await, SidecarCommand::TranscribeRest { .. }));
    phone.says(SidecarEvent::RestSegment {
        meeting_id: m.id.clone(),
        ts: now_iso(),
        t0: 4.0,
        t1: 5.0,
        text: "Entre nous, c'est serré.".into(),
        private: true,
    });
    phone.says(SidecarEvent::RestDone { meeting_id: m.id.clone() });
    assert!(matches!(phone.asked().await, SidecarCommand::Diarize { .. }));
    phone.says(SidecarEvent::Diarization { meeting_id: m.id.clone(), turns: vec![], voiceprints: vec![] });
    let kept = until(|| Some(phone.core.meeting_audio(&m.id).unwrap()).filter(|a| a.state == "kept")).await;
    assert!((kept.duration_s - 8.4).abs() < 0.01, "{}", kept.duration_s);
    assert_eq!(served(&phone), Some(44 + 268_800), "without the aside");
    until(|| phone.core.live_state().writing.is_none().then_some(())).await;

    // Resumed while it may be: the sound of before is still there, and the whole meeting is kept.
    crate::maintenance::run_once(&phone.core.inner);
    phone.resumes(&m.id).await;
    hear(&m.id, 60);
    phone.stop().await;
    phone.writes(&m.id).await;
    let kept = until(|| Some(phone.core.meeting_audio(&m.id).unwrap()).filter(|a| a.state == "kept" && a.duration_s > 11.0)).await;
    assert!((kept.duration_s - 68.4).abs() < 0.01, "{}", kept.duration_s);
}

/// The computer takes up a meeting planned at that time; the phone's screen names the one it records.
#[tokio::test]
async fn the_meeting_recorded_is_the_one_named_on_the_screen() {
    let mut phone = Played::new(crate::db::Db::open_in_memory().unwrap()).await;
    let planned = phone.core.plan_meeting("Atelier Brindille", &now_iso(), None).unwrap();
    let core = phone.core.clone();
    let started = tokio::spawn(async move { core.start_meeting(None).await });
    phone.asked().await;
    phone.says(SidecarEvent::State { state: "listening".into() });
    let other = started.await.unwrap().unwrap();
    assert_ne!(other.id, planned.id);
    phone.stop().await;

    let (core, id) = (phone.core.clone(), planned.id.clone());
    let started = tokio::spawn(async move { core.start_planned(&id, true).await });
    phone.asked().await;
    phone.says(SidecarEvent::State { state: "listening".into() });
    let m = started.await.unwrap().unwrap();
    assert_eq!((m.id.as_str(), m.status.as_str(), m.in_person()), (planned.id.as_str(), "live", true));
}

#[tokio::test]
async fn a_failure_to_write_the_text_keeps_the_sound_and_tries_again() {
    let mut phone = Played::new(crate::db::Db::open_in_memory().unwrap()).await;
    let (m, _) = phone.start().await;
    hear(&m.id, 2);
    phone.stop().await;
    phone.says(SidecarEvent::Ready { version: "1".into(), asr: "played".into() });
    assert!(matches!(phone.asked().await, SidecarCommand::TranscribeRest { .. }));
    phone.says(SidecarEvent::Error { code: "rest_failed".into(), message: "stopped".into(), recoverable: true });
    assert!(matches!(phone.asked().await, SidecarCommand::TranscribeRest { .. }), "again, a moment later");
    assert!(wav(&m.id).is_file());
    // Given up, or left by a version that forgot it with the deletion: the recording is all there is of the meeting.
    for status in ["error", "cancelled"] {
        phone.core.db().with(|c| c.execute("UPDATE jobs SET status=?1", [status])).unwrap();
        crate::maintenance::release_audio_if_done(&phone.core.inner, &m.id).unwrap();
        assert!(wav(&m.id).is_file());
        assert_eq!((phone.here(&m.id).text, phone.here(&m.id).cut_at_s), (TextState::Failed, None), "{status}");
        phone.core.retry_transcription(&m.id).unwrap();
        assert_ne!(phone.here(&m.id).text, TextState::Failed);
        assert!(phone.core.retry_transcription(&m.id).is_err(), "it did not fail");
    }
}

#[tokio::test]
async fn why_a_text_is_not_written_is_said_in_the_words_of_a_phone() {
    let mut phone = Played::new(crate::db::Db::open_in_memory().unwrap()).await;
    let (m, _) = phone.start().await;
    hear(&m.id, 2);
    phone.stop().await;
    let (core, id) = (phone.core.clone(), m.id.clone());
    let writing = tokio::spawn(async move { transcribe_rest(&core.inner, &id, &tokio_util::sync::CancellationToken::new()).await });
    assert!(matches!(phone.asked().await, SidecarCommand::TranscribeRest { .. }));
    let why = "ce qui écrit le texte ne répond plus";
    phone.says(SidecarEvent::Error { code: "rest_failed".into(), message: why.into(), recoverable: true });
    assert_eq!(writing.await.unwrap().unwrap_err().to_string(), why, "without the code of the protocol");
    let shown = |error: &str| {
        phone.core.db().with(|c| c.execute("UPDATE jobs SET status='error', error=?1", [error])).unwrap();
        phone.here(&m.id).error.unwrap()
    };
    assert_eq!(shown(why), why);
    assert_eq!(shown("le sidecar audio s'est arrêté"), "ce qui écrit le texte s'est arrêté");
}

#[tokio::test]
async fn a_text_not_begun_waits_for_the_end_of_the_next_meeting() {
    let mut phone = Played::new(crate::db::Db::open_in_memory().unwrap()).await;
    let (first, _) = phone.start().await;
    hear(&first.id, 30);
    phone.stop().await;
    let second = phone.records_another(&first.id).await;
    assert_eq!(phone.writes(&first.id).await, 0.0);
    assert_eq!(phone.writes(&second.id).await, 0.0);
}

#[tokio::test]
async fn a_text_being_written_waits_for_the_end_of_the_next_meeting() {
    let mut phone = Played::new(crate::db::Db::open_in_memory().unwrap()).await;
    let (first, _) = phone.start().await;
    hear(&first.id, 30);
    phone.stop().await;
    phone.ready();
    assert!(matches!(phone.asked().await, SidecarCommand::TranscribeRest { .. }));
    phone.rest(&first.id, 1.0, 3.0, "On garde le plan Hublot.");
    phone.heard().await;
    let second = phone.records_another(&first.id).await;
    assert_eq!(phone.writes(&first.id).await, 3.0, "from the last sentence kept");
    assert_eq!(phone.writes(&second.id).await, 0.0);
}

#[tokio::test]
async fn voices_being_told_apart_wait_for_the_end_of_the_next_meeting() {
    let mut phone = Played::new(crate::db::Db::open_in_memory().unwrap()).await;
    let (first, _) = phone.start().await;
    hear(&first.id, 30);
    phone.stop().await;
    phone.ready();
    assert!(matches!(phone.asked().await, SidecarCommand::TranscribeRest { .. }));
    phone.says(SidecarEvent::RestDone { meeting_id: first.id.clone() });
    assert!(matches!(phone.asked().await, SidecarCommand::Diarize { .. }));
    let second = phone.records_another(&first.id).await;
    phone.writes(&first.id).await;
    phone.writes(&second.id).await;
    assert!(!phone.here(&first.id).no_voices);
}

#[tokio::test]
async fn a_meeting_deleted_before_its_text_is_written_comes_back_whole() {
    let mut phone = Played::new(crate::db::Db::open_in_memory().unwrap()).await;
    let (m, _) = phone.start().await;
    hear(&m.id, 30);
    phone.stop().await;
    phone.core.trash_meeting(&m.id).unwrap();
    crate::maintenance::run_once(&phone.core.inner);
    assert!(wav(&m.id).is_file(), "all there is of the meeting");
    phone.core.restore_meeting(&m.id).unwrap();
    assert_eq!(phone.here(&m.id).text, TextState::Waiting);
    phone.ready();
    assert_eq!(phone.writes(&m.id).await, 0.0);
    until(|| (!wav(&m.id).exists()).then_some(())).await;
}

#[tokio::test]
async fn a_text_being_written_stops_with_the_deletion_and_goes_on_with_the_return() {
    let mut phone = Played::new(crate::db::Db::open_in_memory().unwrap()).await;
    let (m, _) = phone.start().await;
    hear(&m.id, 30);
    phone.stop().await;
    phone.ready();
    assert!(matches!(phone.asked().await, SidecarCommand::TranscribeRest { .. }));
    phone.rest(&m.id, 1.0, 3.0, "On garde le plan Hublot.");
    phone.says(SidecarEvent::RestProgress { meeting_id: m.id.clone(), done: 3.0, total: 30.0 });
    until(|| phone.core.live_state().writing).await;
    phone.deletes(&m.id).await;
    phone.rest(&m.id, 8.0, 9.0, "Rendez-vous jeudi.");
    phone.heard().await;
    assert!(wav(&m.id).is_file());
    phone.core.restore_meeting(&m.id).unwrap();
    // The same while the voices are told apart.
    assert!(matches!(phone.asked().await, SidecarCommand::TranscribeRest { .. }));
    phone.says(SidecarEvent::RestDone { meeting_id: m.id.clone() });
    assert!(matches!(phone.asked().await, SidecarCommand::Diarize { .. }));
    phone.deletes(&m.id).await;
    phone.core.restore_meeting(&m.id).unwrap();
    assert_eq!(phone.writes(&m.id).await, 3.0, "from the last sentence kept");
    assert_eq!(phone.texts(&m.id), [("On garde le plan Hublot.".into(), 1.0, false)]);
    assert!(!phone.here(&m.id).no_voices);
}

#[tokio::test]
async fn the_sound_of_a_text_never_written_goes_with_its_meeting() {
    let mut phone = Played::new(crate::db::Db::open_in_memory().unwrap()).await;
    let (m, _) = phone.start().await;
    hear(&m.id, 30);
    phone.stop().await;
    phone.core.trash_meeting(&m.id).unwrap();
    assert!(wav(&m.id).is_file());
    phone.core.permanently_delete_meeting(&m.id).unwrap();
    assert!(!wav(&m.id).exists());
}

#[tokio::test]
async fn a_text_whose_voices_cannot_be_told_apart_is_kept_and_says_so() {
    let mut phone = Played::new(crate::db::Db::open_in_memory().unwrap()).await;
    let (m, _) = phone.start().await;
    hear(&m.id, 8);
    phone.sentence(1.0, 4.0, "On garde le plan Hublot.", false);
    phone.stop().await;
    phone.says(SidecarEvent::Ready { version: "1".into(), asr: "played".into() });
    assert!(matches!(phone.asked().await, SidecarCommand::TranscribeRest { .. }));
    phone.says(SidecarEvent::RestDone { meeting_id: m.id.clone() });
    assert!(matches!(phone.asked().await, SidecarCommand::Diarize { .. }));
    phone.says(SidecarEvent::Error { code: "diarize_failed".into(), message: "no model".into(), recoverable: true });
    let here = until(|| phone.core.meeting_context(&m.id).unwrap().recorded_here.filter(|h| h.text == TextState::Written)).await;
    assert!(here.no_voices);
    assert_eq!((phone.status(&m.id).as_str(), phone.texts(&m.id).len()), ("done", 1));
}

/// The text written after the end goes on from the last sentence kept: one that came after the refused one would hide it for
/// ever.
#[tokio::test]
async fn a_sentence_the_database_refuses_is_kept_for_later_before_those_that_follow() {
    let mut phone = Played::new(crate::db::Db::open_in_memory().unwrap()).await;
    let (m, _) = phone.start().await;
    hear(&m.id, 20);
    phone.sentence(1.0, 4.0, "On garde le plan Hublot.", false);
    phone.heard().await;
    phone.refuses(true);
    phone.sentence(5.0, 9.0, "Entre nous, c'est serré.", true);
    phone.heard().await;
    phone.refuses(false);
    phone.sentence(10.0, 14.0, "Rendez-vous jeudi.", false);
    phone.heard().await;
    let all = [
        ("On garde le plan Hublot.".into(), 1.0, false),
        ("Entre nous, c'est serré.".into(), 5.0, true),
        ("Rendez-vous jeudi.".into(), 10.0, false),
    ];
    assert_eq!(phone.texts(&m.id), all);

    // Nobody speaks any more: it is saved all the same.
    phone.refuses(true);
    phone.sentence(15.0, 18.0, "À jeudi.", false);
    phone.heard().await;
    assert_eq!(phone.texts(&m.id).len(), 3);
    phone.refuses(false);
    until(|| (phone.texts(&m.id).len() == 4).then_some(())).await;
}

#[tokio::test]
async fn a_sentence_still_refused_at_the_end_is_written_from_the_recording() {
    let mut phone = Played::new(crate::db::Db::open_in_memory().unwrap()).await;
    let (m, _) = phone.start().await;
    hear(&m.id, 20);
    phone.sentence(1.0, 4.0, "On garde le plan Hublot.", false);
    phone.heard().await;
    phone.refuses(true);
    phone.sentence(5.0, 9.0, "Entre nous, c'est serré.", true);
    phone.sentence(10.0, 14.0, "Rendez-vous jeudi.", false);
    phone.stop().await;
    phone.refuses(false);
    phone.ready();
    assert_eq!(phone.writes(&m.id).await, 4.0, "from the last sentence kept");
    // Nor in the next meeting.
    let (next, _) = phone.start().await;
    phone.sentence(1.0, 2.0, "Bonjour.", false);
    phone.heard().await;
    assert_eq!((phone.texts(&m.id).len(), phone.texts(&next.id).len()), (1, 1));
}

/// The recorder of a phone reads what follows the header, whatever it says: the phone may have gone off before it reached the
/// disk.
#[tokio::test]
async fn a_recording_whose_header_cannot_be_completed_is_written_all_the_same() {
    let mut phone = Played::new(crate::db::Db::open_in_memory().unwrap()).await;
    let (m, _) = phone.start().await;
    hear(&m.id, 30);
    let mut whole = std::fs::read(wav(&m.id)).unwrap();
    whole[..44].fill(0);
    std::fs::write(wav(&m.id), whole).unwrap();
    phone.stop().await;
    assert!(wav(&m.id).is_file(), "all there is of the meeting");
    assert_eq!(phone.here(&m.id).text, TextState::Waiting);
    phone.ready();
    assert_eq!(phone.writes(&m.id).await, 0.0);

    // Nothing was heard: there is nothing to write.
    let (m, _) = phone.start().await;
    phone.stop().await;
    assert_eq!(phone.status(&m.id), "done");
    assert!(!wav(&m.id).exists());
}

#[tokio::test]
async fn only_the_user_goes_on_after_something_took_the_microphone() {
    let mut phone = Played::new(crate::db::Db::open_in_memory().unwrap()).await;
    let (m, _) = phone.start().await;
    phone.says(SidecarEvent::Recorded { t: 1458.0 });
    phone.says(SidecarEvent::Interrupted { reason: "call".into() });
    let live = until(|| Some(phone.core.live_state()).filter(|l| l.interrupted.is_some())).await;
    assert_eq!(live.state, "paused");
    assert_eq!(live.interrupted, Some(crate::events::Interruption { reason: "call".into(), at_s: 1458.0 }));
    // The recorder's own word changes nothing to it.
    phone.says(SidecarEvent::State { state: "listening".into() });
    phone.says(SidecarEvent::Recorded { t: 1459.0 });
    until(|| (phone.core.live_state().recorded_s == Some(1459.0)).then_some(())).await;
    assert_eq!(phone.core.live_state().state, "paused");
    // A note taken meanwhile is where the recording stands, whatever the clock says.
    phone.core.mark_moment(None).unwrap();
    assert_eq!(phone.core.db().notes(&m.id).unwrap()[0].at_s, Some(1459.0));

    phone.core.pause_meeting(false).unwrap();
    assert_eq!(phone.asked().await, SidecarCommand::Resume);
    let live = until(|| Some(phone.core.live_state()).filter(|l| l.state == "listening")).await;
    assert_eq!(live.interrupted, None);
}

#[tokio::test]
async fn a_phone_without_room_warns_then_ends_the_meeting_and_says_why() {
    let mut phone = Played::new(crate::db::Db::open_in_memory().unwrap()).await;
    let (m, _) = phone.start().await;
    hear(&m.id, 12);
    phone.says(SidecarEvent::Space { left: 1_200.0 });
    until(|| (phone.core.live_state().space_left_s == Some(1_200.0)).then_some(())).await;
    phone.says(SidecarEvent::Space { left: 7_200.0 });
    until(|| phone.core.live_state().space_left_s.is_none().then_some(())).await;
    assert_eq!(phone.status(&m.id), "live");

    phone.says(SidecarEvent::Space { left: 0.0 });
    assert_eq!(phone.asked().await, SidecarCommand::Stop);
    phone.says(SidecarEvent::State { state: "stopped".into() });
    let here = until(|| phone.core.meeting_context(&m.id).unwrap().recorded_here).await;
    assert_eq!(here, RecordedHere { text: TextState::Waiting, error: None, cut_at_s: Some(12.0), no_space: true, no_voices: false });
}

#[tokio::test]
async fn an_app_killed_in_the_middle_leaves_the_meeting_and_its_text_to_write() {
    let db = crate::db::Db::open_in_memory().unwrap();
    let mut phone = Played::new(db.clone()).await;
    let (m, _) = phone.start().await;
    hear(&m.id, 30);
    phone.sentence(1.0, 4.0, "On garde le plan Hublot.", false);
    until(|| (phone.texts(&m.id).len() == 1).then_some(())).await;
    let heard = phone.killed(&db, &m);

    let mut again = Played::new(db.clone()).await;
    let ended = until(|| db.get_meeting(&m.id).unwrap().filter(|m| m.status == "ended")).await;
    let ended_at = khairan_protocol::parse_rfc3339(ended.ended_at.as_deref().unwrap()).unwrap().timestamp();
    assert_eq!(ended_at.as_second(), heard.as_second(), "at its last second of sound");
    assert_eq!(std::fs::metadata(wav(&m.id)).unwrap().len(), 44 + 30 * 32_000);
    let here = until(|| again.core.meeting_context(&m.id).unwrap().recorded_here).await;
    assert_eq!(here, RecordedHere { text: TextState::Waiting, error: None, cut_at_s: Some(30.0), no_space: false, no_voices: false });
    again.says(SidecarEvent::Ready { version: "1".into(), asr: "played".into() });
    let SidecarCommand::TranscribeRest { from, .. } = again.asked().await else { panic!("a recording never starts by itself") };
    assert_eq!(from, 4.0);
}

/// « Reprendre », touched on a locked phone, starts the app that the system had ended during a pause. With the app still there,
/// a pause has no longest time.
#[tokio::test]
async fn a_meeting_left_by_an_app_that_was_ended_goes_on_when_the_user_asks() {
    let db = crate::db::Db::open_in_memory().unwrap();
    let mut phone = Played::new(db.clone()).await;
    let (m, _) = phone.start().await;
    hear(&m.id, 30);
    phone.sentence(1.0, 4.0, "On garde le plan Hublot.", false);
    until(|| (phone.texts(&m.id).len() == 1).then_some(())).await;
    phone.killed(&db, &m);

    let mut again = Played::new(db.clone()).await;
    assert_eq!(again.core.resume_left_meeting().await.unwrap().id, m.id);
    let SidecarCommand::Start { text_from, .. } = again.asked().await else { panic!("not a start") };
    assert_eq!(text_from, Some(4.0), "from the last sentence");
    let live = db.get_meeting(&m.id).unwrap().unwrap();
    assert_eq!((live.status.as_str(), live.ended_at), ("live", None));
    assert!(!db.has_job(JobKind::Diarize, &m.id, &["pending", "running"]).unwrap(), "its text is written as it goes");
    again.says(SidecarEvent::State { state: "listening".into() });
    again.stop().await;
    // Stopped by the user this time: only the page may resume it.
    assert!(again.core.resume_left_meeting().await.is_err());
    assert_eq!(again.status(&m.id), "ended");
}

#[tokio::test]
async fn stopped_and_resumed_at_once_the_same_text_goes_on() {
    let mut phone = Played::new(crate::db::Db::open_in_memory().unwrap()).await;
    let (m, _) = phone.start().await;
    hear(&m.id, 10);
    phone.sentence(1.0, 4.0, "On garde le plan Hublot.", false);
    phone.says(SidecarEvent::Ready { version: "1".into(), asr: "played".into() });
    phone.stop().await;
    assert!(matches!(phone.asked().await, SidecarCommand::TranscribeRest { .. }));
    assert_eq!(phone.resumes(&m.id).await, Some(4.0), "from the last sentence: what was not written yet is");
    // A sentence of the rest that was on its way is not written twice.
    let late = SidecarEvent::RestSegment {
        meeting_id: m.id.clone(),
        ts: now_iso(),
        t0: 5.0,
        t1: 6.0,
        text: "Rendez-vous jeudi.".into(),
        private: false,
    };
    phone.says(late);
    phone.sentence(5.0, 6.0, "Rendez-vous jeudi.", false);
    until(|| (phone.texts(&m.id).len() > 1).then_some(())).await;
    phone.stop().await;
    assert_eq!(phone.texts(&m.id).len(), 2);
    assert_eq!(phone.status(&m.id), "ended");
}

impl Played {
    /// Records a meeting in the language the recorder was asked for, in `project` or in none.
    async fn starts_in(&mut self, project: Option<i64>) -> (Meeting, String) {
        let core = self.core.clone();
        let started = tokio::spawn(async move { core.start_meeting_in(Some("Point Cygne".into()), false, project).await });
        let SidecarCommand::Start { language, .. } = self.asked().await else { panic!("not a start") };
        self.says(SidecarEvent::State { state: "listening".into() });
        (started.await.unwrap().unwrap(), language)
    }

    /// What the text left to write of `id` is asked in: from which second, in which language.
    async fn rest_asked(&mut self, id: &str) -> (f64, String) {
        let SidecarCommand::TranscribeRest { from, meeting_id, language, .. } = self.asked().await else { panic!("not the rest") };
        assert_eq!(meeting_id, id);
        (from, language)
    }

    fn chosen(&self, id: &str) -> Option<String> {
        self.core.meeting_context(id).unwrap().language
    }
}

fn english_project(core: &Core) -> i64 {
    let id = core.create_project("Cygne").unwrap().project.id;
    core.db().with(|c| c.execute("UPDATE projects SET language='en' WHERE id=?1", [id])).unwrap();
    id
}

#[tokio::test]
async fn the_language_chosen_before_a_meeting_is_the_one_of_that_meeting_only() {
    let mut phone = Played::new(crate::db::Db::open_in_memory().unwrap()).await;
    let project = english_project(&phone.core);
    let settings = phone.core.settings().live_language();
    phone.core.set_live_language(Some("de")).unwrap();
    let (m, language) = phone.starts_in(Some(project)).await;
    assert_eq!((language.as_str(), phone.chosen(&m.id).as_deref()), ("de", Some("de")));
    hear(&m.id, 2);
    phone.stop().await;
    phone.ready();
    assert_eq!(phone.rest_asked(&m.id).await, (0.0, "de".into()));
    phone.says(SidecarEvent::RestDone { meeting_id: m.id.clone() });
    assert!(matches!(phone.asked().await, SidecarCommand::Diarize { .. }));
    phone.says(SidecarEvent::Diarization { meeting_id: m.id.clone(), turns: vec![], voiceprints: vec![] });
    until(|| (phone.status(&m.id) == "done").then_some(())).await;

    // Nothing of it stays for the next one: the project's, else the one of the settings.
    let (next, language) = phone.starts_in(Some(project)).await;
    assert_eq!((language.as_str(), phone.chosen(&next.id)), ("en", None));
    phone.stop().await;
    let (_, language) = phone.starts_in(None).await;
    assert_eq!(language, settings);
    assert_eq!(phone.core.db().get_project(project).unwrap().unwrap().language.as_deref(), Some("en"));
}

#[tokio::test]
async fn a_language_changed_during_the_meeting_has_the_whole_text_written_again_at_its_end() {
    let mut phone = Played::new(crate::db::Db::open_in_memory().unwrap()).await;
    let (m, _) = phone.starts_in(None).await;
    hear(&m.id, 10);
    phone.sentence(1.0, 4.0, "Ouais ze plane.", false);
    phone.core.set_live_language(Some("en")).unwrap();
    phone.heard().await;
    assert_eq!(phone.chosen(&m.id).as_deref(), Some("en"));
    // What is still heard in the first language is dropped with the rest.
    phone.sentence(5.0, 6.0, "Encore.", false);
    phone.stop().await;
    assert_eq!(phone.texts(&m.id), Vec::<(String, f64, bool)>::new());
    phone.ready();
    assert_eq!(phone.rest_asked(&m.id).await, (0.0, "en".into()));
    phone.rest(&m.id, 1.0, 4.0, "We keep the plan.");
    phone.says(SidecarEvent::RestDone { meeting_id: m.id.clone() });
    assert!(matches!(phone.asked().await, SidecarCommand::Diarize { .. }));
    assert_eq!(phone.texts(&m.id), [("We keep the plan.".into(), 1.0, false)]);
}

#[tokio::test]
async fn the_same_language_said_again_keeps_the_text_already_written() {
    let mut phone = Played::new(crate::db::Db::open_in_memory().unwrap()).await;
    let (m, language) = phone.starts_in(None).await;
    hear(&m.id, 10);
    phone.sentence(1.0, 4.0, "On garde le plan.", false);
    phone.core.set_live_language(Some(&language)).unwrap();
    phone.heard().await;
    phone.stop().await;
    phone.ready();
    assert_eq!(phone.rest_asked(&m.id).await, (4.0, language));
}

#[tokio::test]
async fn what_is_not_a_language_code_is_refused() {
    let phone = Played::new(crate::db::Db::open_in_memory().unwrap()).await;
    for wrong in ["", "french", "../x", "FR"] {
        assert!(phone.core.set_live_language(Some(wrong)).is_err(), "{wrong}");
    }
    // Apple writes languages the models of the computers do not.
    assert!(phone.core.set_live_language(Some("ja")).is_ok());
    assert!(phone.core.set_live_language(None).is_ok());
}
