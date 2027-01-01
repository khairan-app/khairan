//! The first meeting ever listened to, whose transcription model is still being downloaded: its text is written from its recording
//! once the model is there, after the meeting was stopped as well.

use super::*;
use crate::context::TextState;
use crate::core::{Core, CoreOptions};
use crate::model::JobKind;
use std::path::{Path, PathBuf};

/// A made-up audio helper. What it does is said by files of the folder it is given: `model` (the transcription model is there),
/// `live` (what is heard in the meeting, said when it is paused), `crash` (it dies after that, or at the stop), `them` and `me` (what
/// a recording of each channel says, one sentence a line: its start, its end, its words), `stuck` (a file is never done, until it is
/// cancelled), `late` (a cancelled file is not left before this one has gone; what is then said of it, in this order), `broken` (why
/// no file can be transcribed), `writing` (the capture is not all written: a file is read once this one has gone), `again` (what the
/// first sentence says once it is read again; the two of [`Desk::talks`] are then of two people), `busy` (it is still reading a
/// recording again, or dies of it when this one says so). It notes in `asked` what it was asked to read, and keeps a copy of the last
/// file of each channel (`them.wav`, `me.wav`).
const HELPER: &str = r#"
dir=$1
error() { printf '{"type":"error","code":"%s","message":"%s","recoverable":true}\n' "$1" "$2"; }
while IFS= read -r line; do
  case "$line" in
    *'"cmd":"start"'*)
      printf '%s\n' '{"type":"state","state":"listening"}'
      [ -e "$dir/model" ] || error model_missing 'Première utilisation : téléchargement du modèle de transcription.' ;;
    *'"cmd":"pause"'*)
      cat "$dir/live"
      [ ! -e "$dir/crash" ] || exit 1 ;;
    *'"cmd":"stop"'*)
      [ ! -e "$dir/crash" ] || exit 1
      printf '%s\n' '{"type":"state","state":"stopped"}' ;;
    *'"cmd":"wake_test"'*) printf '%s\n' '{"type":"wake_test","text":"Bonjour."}' ;;
    *'"cmd":"transcribe_file"'*)
      id=${line#*\"request_id\":\"}; id=${id%%\"*}
      file=${line#*\"file\":\"}; file=${file%%\"*}
      case "$file" in */them.wav) channel=them ;; *) channel=me ;; esac
      if [ -e "$dir/late" ]; then error file_failed 'Une transcription de fichier est déjà en cours.'; continue; fi
      echo "$channel" >> "$dir/asked"
      while [ -e "$dir/writing" ]; do sleep 0.02; done
      cp "$file" "$dir/$channel.wav"
      if [ ! -e "$dir/model" ]; then error file_no_model 'Le modèle de transcription manque.'
      elif [ -e "$dir/broken" ]; then error file_failed "$(cat "$dir/broken")"
      elif [ ! -e "$dir/stuck" ]; then
        if [ -e "$dir/$channel" ]; then
          while read -r t0 t1 text; do
            printf '{"type":"file_segment","request_id":"%s","t0":%s,"t1":%s,"text":"%s"}\n' "$id" "$t0" "$t1" "$text"
          done < "$dir/$channel"
        fi
        printf '{"type":"file_done","request_id":"%s","duration":20,"turns":[]}\n' "$id"
      fi ;;
    *'"cmd":"cancel_file"'*)
      if [ -e "$dir/late" ]; then
        told=$(cat "$dir/late")
        ( while [ -e "$dir/late" ]; do sleep 0.02; done
          for one in $told; do
            if [ "$one" = file_cancelled ]; then error file_cancelled ''
            else printf '{"type":"%s","request_id":"%s","duration":20,"turns":[]}\n' "$one" "$id"; fi
          done ) &
      else error file_cancelled ''; fi ;;
    *'"cmd":"diarize"'*)
      id=${line#*\"meeting_id\":\"}; id=${id%%\"*}
      if [ -e "$dir/busy" ]; then echo voices >> "$dir/asked"; [ ! -s "$dir/busy" ] || exit 1
      elif [ ! -e "$dir/again" ]; then error diarize_failed 'une seule voix'
      else printf '{"type":"diarization","meeting_id":"%s","turns":[{"t0":1,"t1":3,"speaker":"S1"},{"t0":6,"t1":8,"speaker":"S2"}]}\n' "$id"; fi ;;
    *'"cmd":"retranscribe"'*)
      id=${line#*\"meeting_id\":\"}; id=${id%%\"*}
      first=${line#*\"items\":\[\{\"id\":}; first=${first%%,*}
      if [ -e "$dir/busy" ]; then echo again >> "$dir/asked"; [ ! -s "$dir/busy" ] || exit 1
      elif [ ! -e "$dir/again" ]; then error retranscribe_failed 'rien'
      else printf '{"type":"retranscription","meeting_id":"%s","items":[{"id":%s,"text":"%s"}]}\n' "$id" "$first" "$(cat "$dir/again")"; fi ;;
    *'"cmd":"shutdown"'*) exit 0 ;;
  esac
done
"#;

struct Desk {
    core: Core,
    helper: tempfile::TempDir,
}

impl Desk {
    fn new() -> Desk {
        Desk::with(Some("sh"))
    }

    /// `listens`: what runs the helper, or nothing listens here.
    fn with(listens: Option<&str>) -> Desk {
        let helper = tempfile::tempdir().unwrap();
        let args = ["-c", HELPER, "helper", helper.path().to_str().unwrap()].map(String::from).to_vec();
        let options = CoreOptions { sidecar: listens.map(|sh| SidecarSpec { program: sh.into(), args }), ..Default::default() };
        let core = Core::new(crate::db::Db::open_in_memory().unwrap(), options).unwrap();
        let mut s = core.settings();
        s.profile.language = "fr".into();
        core.save_settings(s).unwrap();
        *core.inner.live.lock().unwrap() = Some(spawn(core.inner.clone(), false));
        Desk { core, helper }
    }

    /// Writes one of the files that say what the helper does.
    fn put(&self, name: &str, text: &str) {
        std::fs::write(self.helper.path().join(name), text).unwrap();
    }

    fn take(&self, name: &str) {
        std::fs::remove_file(self.helper.path().join(name)).unwrap();
    }

    fn asked(&self) -> Vec<String> {
        std::fs::read_to_string(self.helper.path().join("asked")).unwrap_or_default().lines().map(String::from).collect()
    }

    /// A meeting is listened to. `None`: with the microphone alone.
    async fn listens(&self, call: Option<&str>) -> Meeting {
        let m = soon(self.core.start_meeting_with(Some("Point Hublot".into()), call.is_none())).await.unwrap();
        self.told_of_the_model().await;
        m
    }

    /// The helper has said whether it has its model.
    async fn told_of_the_model(&self) {
        let there = self.helper.path().join("model").exists();
        until(|| (there || self.core.live_state().capture_notice.is_some()).then_some(())).await;
    }

    /// A sentence of the call is transcribed live, from its second 1 to its second 3.
    async fn hears(&self, id: &str, text: &str) {
        self.is_told(id, &[sentence("them", text)]).await;
    }

    /// The helper says these lines, one of which is a sentence.
    async fn is_told(&self, id: &str, lines: &[serde_json::Value]) {
        self.put("live", &lines.iter().map(|line| format!("{line}\n")).collect::<String>());
        self.core.inner.send_live(LiveCmd::Pause(true));
        until(|| (!self.said(id).is_empty()).then_some(())).await;
    }

    /// A meeting whose model is there: two people said a sentence each, and its sound goes once it is processed.
    async fn talks(&self) -> Meeting {
        let mut s = self.core.settings();
        s.privacy.audio_retention_days = 0;
        self.core.save_settings(s).unwrap();
        self.put("model", "");
        self.put("again", "On livre vendredi.");
        let m = self.listens(Some("teams")).await;
        recorded(&m.id, 20.0);
        let mut answer = sentence("them", "et la recette");
        (answer["t0"], answer["t1"]) = (6.0.into(), 8.0.into());
        self.is_told(&m.id, &[sentence("them", "on livre vendredi"), answer]).await;
        until(|| (self.said(&m.id).len() == 2).then_some(())).await;
        m
    }

    /// Khairan ends without being asked, as when the computer shuts down.
    async fn ends(&self) {
        self.core.inner.send_live(LiveCmd::Shutdown);
        self.core.inner.tasks.close();
        soon(self.core.inner.tasks.wait()).await;
        self.core.inner.tasks.reopen();
    }

    /// Khairan is opened again.
    fn opens(&self) {
        *self.core.inner.live.lock().unwrap() = Some(spawn(self.core.inner.clone(), true));
    }

    /// Where there is sound in the last recording of `channel` given to the helper, in seconds.
    fn given(&self, channel: &str) -> Vec<(f64, f64)> {
        sound(&self.helper.path().join(format!("{channel}.wav")))
    }

    /// The meeting listened to is stopped after `seconds` of sound.
    async fn stops(&self, id: &str, seconds: f64) {
        recorded(id, seconds);
        soon(self.core.stop_meeting()).await.unwrap();
    }

    /// The jobs that may start now, one after the other.
    async fn works(&self) {
        soon(crate::jobs::drain(self.core.inner.clone())).await.unwrap();
    }

    /// The jobs put off are due.
    fn later(&self) {
        self.core.db().with(|c| c.execute("UPDATE jobs SET not_before=NULL WHERE status='pending'", [])).unwrap();
    }

    /// The text of the meeting has waited for `seconds`, and is due.
    fn waited(&self, id: &str, seconds: i64) {
        let since = khairan_protocol::iso8601(&(jiff::ZonedDateTime::now() - jiff::SignedDuration::from_secs(seconds)));
        self.core.db().with(|c| c.execute("UPDATE jobs SET created_at=?2, not_before=NULL WHERE meeting_id=?1", [id, &since])).unwrap();
    }

    /// In how many seconds the text of the meeting is tried again.
    fn tried_in(&self, id: &str) -> i64 {
        let start = self.core.db().pending_job_start(JobKind::Diarize, id).unwrap().flatten().expect("put off");
        start.parse::<jiff::Timestamp>().unwrap().duration_since(jiff::Timestamp::now()).as_secs()
    }

    fn text(&self, id: &str) -> Option<TextState> {
        self.core.meeting_context(id).unwrap().recorded_here.map(|r| r.text)
    }

    fn why(&self, id: &str) -> Option<String> {
        self.core.meeting_context(id).unwrap().recorded_here.and_then(|r| r.error)
    }

    fn status(&self, id: &str) -> String {
        self.core.db().get_meeting(id).unwrap().unwrap().status
    }

    fn said(&self, id: &str) -> Vec<(String, String)> {
        self.sentences(id).into_iter().map(|s| (s.speaker, s.text)).collect()
    }

    fn sentences(&self, id: &str) -> Vec<Segment> {
        self.core.db().segments(id, true, true).unwrap()
    }

    fn has(&self, kind: JobKind, id: &str) -> bool {
        self.core.db().has_job(kind, id, &["pending", "running"]).unwrap()
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        self.core.shutdown();
    }
}

/// Said live from the second 1 to the second 3.
fn sentence(channel: &str, text: &str) -> serde_json::Value {
    serde_json::json!({ "type": "segment", "ts": now_iso(), "t0": 1.0, "t1": 3.0, "channel": channel, "text": text })
}

fn said(sentences: &[(&str, &str)]) -> Vec<(String, String)> {
    sentences.iter().map(|(who, text)| (who.to_string(), text.to_string())).collect()
}

fn folder(id: &str) -> PathBuf {
    crate::paths::meeting_subdir(&crate::paths::cache_dir(), id).unwrap()
}

/// The recording of the meeting holds `seconds` of sound.
fn recorded(id: &str, seconds: f64) {
    recording::prepare_resume(&folder(id), seconds, "en").unwrap();
}

/// Both recordings of the meeting are full of sound.
fn loud(id: &str) {
    use std::io::{Seek, SeekFrom, Write};
    for channel in ["them.wav", "me.wav"] {
        let mut file = std::fs::OpenOptions::new().write(true).open(folder(id).join(channel)).unwrap();
        let samples = vec![100; usize::try_from(file.metadata().unwrap().len()).unwrap() - 44];
        file.seek(SeekFrom::Start(44)).unwrap();
        file.write_all(&samples).unwrap();
    }
}

/// The headers of these recordings of the meeting say that they hold nothing: that of a capture is written every 5 s of sound.
fn undeclared(id: &str, channels: &[&str]) {
    use std::io::{Seek, SeekFrom, Write};
    for channel in channels {
        let mut file = std::fs::OpenOptions::new().write(true).open(folder(id).join(channel)).unwrap();
        for (at, size) in [(4, 36_u32), (40, 0)] {
            file.seek(SeekFrom::Start(at)).unwrap();
            file.write_all(&size.to_le_bytes()).unwrap();
        }
    }
}

/// Where there is sound in a recording, in seconds.
fn sound(file: &Path) -> Vec<(f64, f64)> {
    let samples: Vec<bool> = std::fs::read(file).unwrap()[44..].chunks(2).map(|s| s != [0, 0]).collect();
    let changes = (0..=samples.len()).filter(|&i| samples.get(i).copied().unwrap_or(false) != (i > 0 && samples[i - 1]));
    let at: Vec<f64> = changes.map(|i| f64::from(u32::try_from(i).unwrap()) / 16_000.0).collect();
    at.chunks(2).map(|span| (span[0], span[1])).collect()
}

async fn soon<T>(f: impl Future<Output = T>) -> T {
    tokio::time::timeout(Duration::from_secs(20), f).await.expect("in time")
}

async fn until<T>(mut ready: impl FnMut() -> Option<T>) -> T {
    soon(async {
        loop {
            if let Some(v) = ready() {
                return v;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
}

const THEM: &str = "1.0 3.0 Bonjour, on commence par Atlas.\n6.0 8.0 La recette est finie depuis hier.\n";
const ME: &str = "3.5 5.0 Je partage mon écran.\n";

/// Whoever tries Khairan stops a first meeting after a minute, long before 490 MB are there: they read that nothing was said.
#[tokio::test]
async fn a_meeting_stopped_before_the_model_came_gets_its_text_from_its_recording() {
    let desk = Desk::new();
    let m = desk.listens(Some("teams")).await;
    desk.stops(&m.id, 20.0).await;
    assert_eq!(desk.text(&m.id), Some(TextState::Waiting));
    assert_eq!(desk.status(&m.id), "ended", "it is not over: its text is still to come");

    for (name, text) in [("model", ""), ("them", THEM), ("me", ME)] {
        desk.put(name, text);
    }
    let mut events = desk.core.subscribe();
    desk.works().await;
    assert_eq!(
        desk.said(&m.id),
        said(&[("Eux", "Bonjour, on commence par Atlas."), ("Moi", "Je partage mon écran."), ("Eux", "La recette est finie depuis hier.")])
    );
    let first = &desk.sentences(&m.id)[0];
    assert_eq!((first.t0, first.t1, first.channel.as_str()), (Some(1.0), Some(3.0), "them"));
    let (start, at) = (khairan_protocol::parse_rfc3339(&m.started_at).unwrap(), khairan_protocol::parse_rfc3339(&first.ts).unwrap());
    let after = at.timestamp().duration_since(start.timestamp()).as_secs_f64();
    assert!((0.0..4.0).contains(&after), "said a second after the start, not when it was written: {after}");
    assert_eq!(desk.text(&m.id), Some(TextState::Written));
    assert_eq!(desk.status(&m.id), "done");
    let told: Vec<(String, String)> = std::iter::from_fn(|| events.try_recv().ok())
        .filter_map(|e| if let CoreEvent::Notify { title, body, .. } = e { Some((title, body)) } else { None })
        .collect();
    assert_eq!(told, [("Transcription prête".to_string(), "Point Hublot".to_string())]);
}

/// With the microphone alone, only its channel is read.
#[tokio::test]
async fn a_meeting_in_a_room_is_written_from_the_microphone() {
    let desk = Desk::new();
    let m = desk.listens(None).await;
    desk.stops(&m.id, 20.0).await;
    for (name, text) in [("model", ""), ("them", THEM), ("me", ME)] {
        desk.put(name, text);
    }
    desk.works().await;
    assert_eq!(desk.said(&m.id), said(&[("Salle", "Je partage mon écran.")]));
    assert_eq!(desk.asked(), ["me"]);
}

/// The summary asked for by the settings comes once there is something to summarise.
#[tokio::test]
async fn its_summary_waits_for_its_text() {
    let desk = Desk::new();
    let mut s = desk.core.settings();
    (s.report.auto_summary, s.report.context_delay_s) = (true, 300);
    desk.core.save_settings(s).unwrap();
    let m = desk.listens(Some("teams")).await;
    desk.stops(&m.id, 20.0).await;
    assert!(!desk.has(JobKind::Report, &m.id));
    for (name, text) in [("model", ""), ("them", THEM)] {
        desk.put(name, text);
    }
    let mut events = desk.core.subscribe();
    desk.works().await;
    assert!(desk.has(JobKind::Report, &m.id));
    let last = std::iter::from_fn(|| events.try_recv().ok()).last();
    assert!(matches!(last, Some(CoreEvent::MeetingsChanged)), "the page said that the text was being written: {last:?}");
}

/// The model came during the meeting: what waited for it was written then, and nothing is read again.
#[tokio::test]
async fn a_meeting_whose_model_came_in_time_is_processed_as_any_other() {
    let desk = Desk::new();
    let m = desk.listens(Some("teams")).await;
    desk.put("model", "");
    desk.put("them", THEM);
    desk.hears(&m.id, "Bonjour, on commence.").await;
    desk.stops(&m.id, 20.0).await;
    desk.works().await;
    assert_eq!(desk.said(&m.id), said(&[("Eux", "Bonjour, on commence.")]));
    assert_eq!((desk.asked(), desk.text(&m.id)), (vec![], None));
}

/// The download goes on for minutes, or is tried again: the text comes when it can, and the page says what it waits for.
#[tokio::test]
async fn the_text_waits_for_the_model() {
    let desk = Desk::new();
    let m = desk.listens(Some("teams")).await;
    desk.stops(&m.id, 20.0).await;
    desk.works().await;
    assert_eq!(desk.text(&m.id), Some(TextState::Waiting));
    assert_eq!(desk.why(&m.id).as_deref(), Some("Le modèle de transcription manque."));
    assert_eq!(desk.status(&m.id), "ended");
    desk.works().await;
    assert_eq!(desk.asked().len(), 1, "not at once");

    desk.put("model", "");
    desk.put("them", THEM);
    desk.later();
    desk.works().await;
    assert_eq!(desk.said(&m.id).len(), 2);
    assert_eq!((desk.text(&m.id), desk.why(&m.id)), (Some(TextState::Written), None));
}

/// Each vain try may download hundreds of megabytes: soon after a connection that was cut, then a few times a day, for a week.
#[tokio::test]
async fn the_model_is_asked_for_less_and_less_often_and_for_a_week() {
    const HOUR: i64 = 3600;
    let desk = Desk::new();
    let m = desk.listens(Some("teams")).await;
    desk.stops(&m.id, 20.0).await;
    for (waited, next) in [(0, 60), (600, 300), (4 * HOUR, 2 * HOUR), (3 * 24 * HOUR, 6 * HOUR)] {
        desk.waited(&m.id, waited);
        desk.works().await;
        let tried_in = desk.tried_in(&m.id);
        assert!((tried_in - next).abs() < 20, "after {waited} s, tried again in {tried_in} s, not {next}");
    }
    desk.waited(&m.id, 8 * 24 * HOUR);
    desk.works().await;
    assert_eq!(desk.text(&m.id), Some(TextState::Failed));
}

/// The model came for something else that was said: the text put off for lack of it does not wait for its hour.
#[tokio::test]
async fn a_text_put_off_is_written_once_the_model_has_shown_that_it_is_there() {
    for another_meeting in [true, false] {
        let desk = Desk::new();
        let first = desk.listens(Some("teams")).await;
        desk.stops(&first.id, 20.0).await;
        desk.works().await;
        assert!(desk.why(&first.id).is_some());

        desk.put("model", "");
        desk.put("them", THEM);
        if another_meeting {
            let second = desk.listens(Some("teams")).await;
            desk.hears(&second.id, "Bonjour.").await;
            desk.stops(&second.id, 20.0).await;
        } else {
            soon(desk.core.wake_test_record(1)).await.unwrap();
        }
        desk.works().await;
        assert_eq!((desk.said(&first.id).len(), desk.text(&first.id)), (2, Some(TextState::Written)), "{another_meeting}");
    }
}

/// Two meetings wait for the model, each for an hour of its own: once it has come for one of them, the other follows.
#[tokio::test]
async fn the_texts_put_off_follow_one_another_once_the_model_is_there() {
    let desk = Desk::new();
    let mut waiting = vec![];
    for _ in 0..2 {
        let m = desk.listens(Some("teams")).await;
        desk.stops(&m.id, 20.0).await;
        desk.works().await;
        waiting.push(m.id);
    }
    desk.put("model", "");
    desk.put("them", THEM);
    desk.waited(&waiting[0], 60);
    desk.works().await;
    for id in &waiting {
        assert_eq!((desk.said(id).len(), desk.text(id)), (2, Some(TextState::Written)));
    }
}

/// The model comes for something else between the moment when a text is refused for lack of it and the one when it is put off.
#[tokio::test]
async fn a_model_that_comes_as_a_text_is_put_off_is_not_forgotten() {
    let desk = Desk::new();
    let m = desk.listens(Some("teams")).await;
    desk.stops(&m.id, 20.0).await;
    let db = desk.core.db();
    let mut session = Session::new(desk.core.inner.clone(), false);
    let writing = db.claim_job(&[JobKind::Diarize]).unwrap().unwrap();
    session.file_lacks_model = true;
    session.live_model_is_ready();
    assert!(db.put_off_text(&writing, false, &crate::db::utc_in(3600), "Le modèle de transcription manque.").unwrap());
    session.live_model_is_ready();
    assert_eq!(db.pending_job_start(JobKind::Diarize, &m.id).unwrap(), Some(None), "to be written now");
    session.live_model_is_ready();
    assert!(!session.file_lacks_model, "no text waits for the model any more");
}

/// Khairan is opened again, perhaps on another network than the one that refused the model.
#[tokio::test]
async fn a_text_put_off_is_tried_again_as_khairan_opens() {
    let desk = Desk::new();
    let m = desk.listens(Some("teams")).await;
    desk.stops(&m.id, 20.0).await;
    desk.works().await;
    desk.put("model", "");
    desk.put("them", THEM);
    desk.core.inner.recover_jobs();
    assert_eq!((desk.text(&m.id), desk.why(&m.id)), (Some(TextState::Waiting), None));
    desk.works().await;
    assert_eq!(desk.said(&m.id).len(), 2);
}

/// « Réessayer maintenant »: the user need not wait for the hour it was put off to.
#[tokio::test]
async fn a_text_put_off_is_written_at_once_when_the_user_asks_for_it() {
    let desk = Desk::new();
    let m = desk.listens(Some("teams")).await;
    desk.stops(&m.id, 20.0).await;
    desk.works().await;
    desk.put("model", "");
    desk.put("them", THEM);
    desk.core.retry_transcription(&m.id).unwrap();
    assert_eq!((desk.text(&m.id), desk.why(&m.id)), (Some(TextState::Waiting), None));
    assert!(desk.core.retry_transcription(&m.id).is_err(), "it is about to be written");
    desk.works().await;
    assert_eq!((desk.said(&m.id).len(), desk.text(&m.id)), (2, Some(TextState::Written)));
    assert!(desk.core.retry_transcription(&m.id).is_err(), "it is written");
}

/// The recording of a deleted meeting is no longer read, however long ago it ended: an hour of sound takes minutes. Back from the
/// trash, its text is written after all.
#[tokio::test]
async fn a_text_being_written_stops_with_the_deletion_of_its_meeting_and_is_written_when_it_comes_back() {
    let desk = Desk::new();
    let m = desk.listens(Some("teams")).await;
    desk.stops(&m.id, 20.0).await;
    for (name, text) in [("model", ""), ("stuck", ""), ("them", THEM)] {
        desk.put(name, text);
    }
    let mut events = desk.core.subscribe();
    let inner = desk.core.inner.clone();
    let working = tokio::spawn(async move { crate::jobs::drain(inner).await });
    until(|| (desk.asked() == ["them"]).then_some(())).await;
    assert_eq!(desk.text(&m.id), Some(TextState::Writing));
    assert!(matches!(events.try_recv(), Ok(CoreEvent::MeetingsChanged)), "the page may still say why the last try failed");
    let ended = khairan_protocol::iso8601(&(jiff::ZonedDateTime::now() - jiff::SignedDuration::from_hours(1)));
    desk.core.db().with(|c| c.execute("UPDATE meetings SET ended_at=?2 WHERE id=?1", [&m.id, &ended])).unwrap();
    // Meanwhile, the summary of another one is written.
    desk.core.inner.post_meeting_work("another");
    desk.core.trash_meeting(&m.id).unwrap();
    soon(working).await.unwrap().unwrap();
    assert!(folder(&m.id).join("them.wav").exists(), "all there is of the meeting");

    desk.take("stuck");
    desk.core.restore_meeting(&m.id).unwrap();
    desk.works().await;
    assert_eq!((desk.said(&m.id).len(), desk.text(&m.id)), (2, Some(TextState::Written)));
}

/// Nothing slows a meeting being listened to: the text of the one before is put off, and neither lost nor written twice.
#[tokio::test]
async fn listening_puts_the_text_of_another_meeting_off() {
    let desk = Desk::new();
    let first = desk.listens(Some("teams")).await;
    desk.stops(&first.id, 20.0).await;
    for (name, text) in [("model", ""), ("stuck", ""), ("them", THEM)] {
        desk.put(name, text);
    }
    let inner = desk.core.inner.clone();
    let working = tokio::spawn(async move { crate::jobs::drain(inner).await });
    until(|| (desk.asked() == ["them"]).then_some(())).await;

    let second = desk.listens(Some("teams")).await;
    soon(working).await.unwrap().unwrap();
    assert_eq!(desk.text(&first.id), Some(TextState::Waiting));
    desk.later();
    desk.works().await;
    assert_eq!(desk.asked(), ["them"], "not while another meeting is listened to");

    desk.stops(&second.id, 20.0).await;
    desk.take("stuck");
    desk.later();
    desk.works().await;
    assert_eq!(desk.said(&first.id).len(), 2);
    assert_eq!(desk.text(&first.id), Some(TextState::Written));
}

/// The helper takes one file at a time, and some time to leave one: the next is asked for once it has, and no answer about the
/// first is taken for one about the second.
#[tokio::test]
async fn a_text_asked_for_again_waits_until_the_helper_has_left_it() {
    for told in ["file_cancelled", "file_done file_cancelled", "file_cancelled file_done"] {
        let desk = Desk::new();
        let first = desk.listens(Some("teams")).await;
        desk.stops(&first.id, 20.0).await;
        for (name, text) in [("model", ""), ("stuck", ""), ("them", THEM)] {
            desk.put(name, text);
        }
        let work = || {
            let inner = desk.core.inner.clone();
            tokio::spawn(async move { crate::jobs::drain(inner).await })
        };
        let working = work();
        until(|| (desk.asked() == ["them"]).then_some(())).await;
        desk.put("late", told);
        let second = desk.listens(Some("teams")).await;
        soon(working).await.unwrap().unwrap();
        desk.stops(&second.id, 20.0).await;

        desk.take("stuck");
        desk.later();
        let working = work();
        tokio::time::sleep(Duration::from_millis(200)).await;
        desk.take("late");
        soon(working).await.unwrap().unwrap();
        assert_eq!((desk.why(&first.id), desk.text(&first.id)), (None, Some(TextState::Written)), "{told}");
        assert_eq!(desk.said(&first.id).len(), 2);
    }
}

/// Stopped without its text, then listened to again: the second part is written as it is said, and the first from the recording.
/// What is written is not read again: whoever was speaking at the stop and as it went on is heard in one breath in the recording,
/// and a whole meeting is long to transcribe for its first minutes.
#[tokio::test]
async fn a_meeting_listened_to_again_gets_the_text_of_its_first_part() {
    let desk = Desk::new();
    let mut s = desk.core.settings();
    s.privacy.audio_retention_days = 7;
    desk.core.save_settings(s).unwrap();
    let m = desk.listens(Some("teams")).await;
    desk.stops(&m.id, 5.0).await;
    desk.put("model", "");
    soon(desk.core.resume_stopped_meeting(&m.id)).await.unwrap();
    desk.hears(&m.id, "La recette est finie.").await;
    desk.put("them", "1.0 3.0 Bonjour, on commence par Atlas.\n");
    desk.stops(&m.id, 20.0).await;
    loud(&m.id);
    desk.works().await;
    assert_eq!(desk.said(&m.id), said(&[("Eux", "Bonjour, on commence par Atlas."), ("Eux", "La recette est finie.")]));
    assert_eq!(desk.given("them"), [(0.0, 6.0), (8.0, 20.0)], "said live from 6 to 8");
    assert_eq!(desk.given("me"), [(0.0, 20.0)]);
    assert_eq!(sound(&folder(&m.id).join("them.wav")), [(0.0, 20.0)], "the recording itself is whole");
    let left: Vec<_> = std::fs::read_dir(crate::paths::cache_dir()).unwrap().flatten().map(|e| e.file_name()).collect();
    assert!(left.iter().all(|name| !name.to_string_lossy().starts_with("import-")), "{left:?}");
}

/// A slow computer still writes the end of the recording as the meeting is over. The sidecar waits for it before it reads a file:
/// the copy made meanwhile lacks that end.
#[tokio::test]
async fn a_recording_is_read_to_its_end_even_when_that_comes_after_the_stop() {
    let desk = Desk::new();
    let m = desk.listens(Some("teams")).await;
    let skipped = serde_json::json!({ "type": "error", "code": "asr_skipped", "message": "3 s de réunion", "recoverable": true });
    desk.is_told(&m.id, &[sentence("them", "Bonjour, on commence."), skipped]).await;
    desk.stops(&m.id, 10.0).await;
    loud(&m.id);
    for (name, text) in [("model", ""), ("writing", ""), ("them", "11.0 14.0 La recette est finie depuis hier.\n")] {
        desk.put(name, text);
    }
    let inner = desk.core.inner.clone();
    let working = tokio::spawn(async move { crate::jobs::drain(inner).await });
    until(|| (desk.asked() == ["them"]).then_some(())).await;
    recorded(&m.id, 15.0);
    loud(&m.id);
    desk.take("writing");
    soon(working).await.unwrap().unwrap();
    assert_eq!(desk.given("them"), [(0.0, 1.0), (3.0, 15.0)]);
    assert_eq!(desk.asked(), ["them", "them", "me"], "read again, and only what was not whole");
    assert_eq!(desk.said(&m.id), said(&[("Eux", "Bonjour, on commence."), ("Eux", "La recette est finie depuis hier.")]));
}

/// Nor does its header say yet what it holds when it is that late, or that of one channel only.
#[tokio::test]
async fn a_recording_whose_header_comes_after_the_stop_is_not_forgotten() {
    for late in [&["them.wav", "me.wav"][..], &["them.wav"]] {
        let desk = Desk::new();
        let m = desk.listens(Some("teams")).await;
        recorded(&m.id, 4.0);
        undeclared(&m.id, late);
        soon(desk.core.stop_meeting()).await.unwrap();
        desk.put("model", "");
        desk.put("them", "1.0 3.0 Bonjour, on commence par Atlas.\n");
        desk.works().await;
        assert_eq!(desk.asked(), ["them", "me"], "{late:?}");
        assert_eq!(desk.said(&m.id), said(&[("Eux", "Bonjour, on commence par Atlas.")]), "{late:?}");
    }
}

/// That meeting goes on at once: the text of its first part is still to come.
#[tokio::test]
async fn a_meeting_listened_to_again_before_its_header_came_gets_the_text_of_its_first_part() {
    let desk = Desk::new();
    let m = desk.listens(Some("teams")).await;
    recorded(&m.id, 4.0);
    undeclared(&m.id, &["them.wav", "me.wav"]);
    soon(desk.core.stop_meeting()).await.unwrap();
    desk.put("model", "");
    soon(desk.core.resume_stopped_meeting(&m.id)).await.unwrap();
    desk.hears(&m.id, "La recette est finie.").await;
    desk.stops(&m.id, 20.0).await;
    assert_eq!(desk.text(&m.id), Some(TextState::Waiting));
}

/// Killed at the stop, the helper leaves a header that declares less than what is there, or nothing: a file is read as it says.
#[tokio::test]
async fn the_recording_left_by_a_helper_that_died_is_read_to_its_end() {
    let desk = Desk::new();
    let m = desk.listens(Some("teams")).await;
    recorded(&m.id, 4.0);
    undeclared(&m.id, &["them.wav", "me.wav"]);
    desk.put("crash", "");
    soon(desk.core.stop_meeting()).await.unwrap();
    assert_eq!(desk.text(&m.id), Some(TextState::Waiting));
    assert!(["them.wav", "me.wav"].iter().all(|file| recording::has_readable_wav(&folder(&m.id).join(file))));
}

/// Its cache was emptied before its text could be written: there is nothing left to write it from, and it goes on all the same.
#[tokio::test]
async fn a_meeting_whose_recording_has_gone_can_be_listened_to_again() {
    let desk = Desk::new();
    let m = desk.listens(Some("teams")).await;
    desk.stops(&m.id, 5.0).await;
    std::fs::remove_dir_all(folder(&m.id)).unwrap();
    desk.put("model", "");
    soon(desk.core.resume_stopped_meeting(&m.id)).await.unwrap();
    desk.hears(&m.id, "La recette est finie.").await;
    desk.stops(&m.id, 20.0).await;
    desk.works().await;
    assert_eq!(desk.said(&m.id), said(&[("Eux", "La recette est finie.")]));
    assert!(desk.asked().is_empty(), "nothing is missing that a recording could give: {:?}", desk.asked());
}

/// The model has come and what waited for it is being written: the rest goes with the helper when that one dies.
#[tokio::test]
async fn what_still_waited_in_a_helper_that_died_is_written_from_the_recording() {
    let desk = Desk::new();
    let m = desk.listens(Some("teams")).await;
    desk.put("crash", "");
    desk.hears(&m.id, "Bonjour, on commence.").await;
    until(|| (desk.core.live_state().sidecar != "running").then_some(())).await;
    desk.stops(&m.id, 20.0).await;
    assert_eq!(desk.text(&m.id), Some(TextState::Waiting));
}

/// The computer turned off while the second part was being listened to: that the first one still lacked its text is not forgotten.
#[tokio::test]
async fn a_meeting_listened_to_again_then_cut_by_a_crash_gets_the_text_of_its_first_part() {
    let desk = Desk::new();
    let m = desk.listens(Some("teams")).await;
    desk.stops(&m.id, 5.0).await;
    desk.put("model", "");
    desk.put("them", "1.0 3.0 Bonjour, on commence par Atlas.\n");
    soon(desk.core.resume_stopped_meeting(&m.id)).await.unwrap();
    desk.hears(&m.id, "La recette est finie.").await;
    // Khairan is opened again: whatever the former session knew is gone.
    let killed = desk.core.inner.live.lock().unwrap().replace(spawn(desk.core.inner.clone(), true));
    until(|| (desk.status(&m.id) != "live").then_some(())).await;
    until(|| desk.text(&m.id)).await;
    desk.works().await;
    assert_eq!(desk.said(&m.id), said(&[("Eux", "Bonjour, on commence par Atlas."), ("Eux", "La recette est finie.")]));
    drop(killed);
}

/// The computer was turned off during a first meeting: it ends with its sound, and its text is written once Khairan is open again.
#[tokio::test]
async fn a_meeting_cut_by_a_crash_before_its_model_came_gets_its_text() {
    let desk = Desk::new();
    let (m, _) = tests::insert_crashed_meeting(&desk.core, false, false);
    recorded(&m.id, 20.0);
    desk.core.inner.send_live(LiveCmd::CloseStale);
    until(|| (desk.status(&m.id) == "ended").then_some(())).await;
    assert_eq!(desk.core.db().get_meeting(&m.id).unwrap().unwrap().ended_at.as_deref(), Some("2026-11-26T10:00:20+01:00"));
    until(|| (desk.text(&m.id) == Some(TextState::Waiting)).then_some(())).await;
    desk.put("model", "");
    desk.put("them", THEM);
    desk.works().await;
    assert_eq!(desk.said(&m.id).len(), 2);
}

/// The meeting cut by a crash is closed by a Khairan that listens to nothing (`khairan daemon`): its text is left to the app, with
/// its recording, which is all there is of it.
#[tokio::test]
async fn the_text_of_a_meeting_closed_where_nothing_listens_is_left_to_the_app() {
    let desk = Desk::with(None);
    let mut s = desk.core.settings();
    (s.privacy.audio_retention_days, s.report.auto_summary) = (0, false);
    desk.core.save_settings(s).unwrap();
    let (m, _) = tests::insert_crashed_meeting(&desk.core, false, false);
    recorded(&m.id, 20.0);
    desk.core.inner.send_live(LiveCmd::CloseStale);
    until(|| desk.text(&m.id)).await;
    desk.works().await;
    assert_eq!((desk.text(&m.id), desk.status(&m.id).as_str()), (Some(TextState::Waiting), "ended"));
    assert_eq!(desk.why(&m.id).as_deref(), Some("moteur audio introuvable : réinstallez Khairan"));
    assert!(desk.tried_in(&m.id) > 0, "not at once");
    assert!(folder(&m.id).join("them.wav").exists());
}

/// No text at all would be worse than before: a confidential meeting has it, and nothing goes to an agent.
#[tokio::test]
async fn a_confidential_meeting_gets_its_text_and_no_summary() {
    let desk = Desk::new();
    let mut s = desk.core.settings();
    (s.report.auto_summary, s.report.context_delay_s) = (true, 0);
    desk.core.save_settings(s).unwrap();
    let m = desk.listens(Some("teams")).await;
    desk.core.set_confidential(&m.id, true).unwrap();
    desk.stops(&m.id, 20.0).await;
    assert_eq!(desk.text(&m.id), Some(TextState::Waiting));
    desk.put("model", "");
    desk.put("them", THEM);
    let mut events = desk.core.subscribe();
    desk.works().await;
    assert_eq!(desk.said(&m.id).len(), 2);
    assert_eq!(desk.status(&m.id), "done");
    assert!(desk.core.db().get_report(&m.id).unwrap().is_none());
    let told: Vec<String> = std::iter::from_fn(|| events.try_recv().ok())
        .filter_map(|e| if let CoreEvent::Notify { body, .. } = e { Some(body) } else { None })
        .collect();
    assert_eq!(told, ["Réunion confidentielle"], "a notification never says its title");
}

/// A recording that cannot be transcribed is tried three times. It stays on the disk, and the user may ask again.
#[tokio::test]
async fn a_text_that_cannot_be_written_keeps_its_recording() {
    let desk = Desk::new();
    let mut s = desk.core.settings();
    s.privacy.audio_retention_days = 0;
    desk.core.save_settings(s).unwrap();
    let m = desk.listens(Some("teams")).await;
    desk.stops(&m.id, 20.0).await;
    desk.put("model", "");
    desk.put("broken", "Transcription du fichier impossible : disque plein");
    let mut events = desk.core.subscribe();
    for _ in 0..3 {
        desk.later();
        desk.works().await;
    }
    assert_eq!(desk.text(&m.id), Some(TextState::Failed));
    assert!(desk.why(&m.id).unwrap().contains("disque plein"), "{:?}", desk.why(&m.id));
    assert_eq!(desk.asked().len(), 3);
    assert_eq!(desk.status(&m.id), "done");
    assert!(folder(&m.id).join("them.wav").exists());
    let mut told = 0;
    while let Ok(e) = events.try_recv() {
        if matches!(e, CoreEvent::Notify { .. }) {
            told += 1;
        }
    }
    assert_eq!(told, 1);

    desk.take("broken");
    desk.put("them", THEM);
    desk.core.retry_transcription(&m.id).unwrap();
    assert_eq!(desk.status(&m.id), "ended", "its text is to come again: nothing of it goes to the other devices meanwhile");
    desk.works().await;
    assert_eq!((desk.said(&m.id).len(), desk.text(&m.id)), (2, Some(TextState::Written)));
    assert_eq!(desk.status(&m.id), "done");
    assert!(!folder(&m.id).exists(), "with no retention, the sound goes once the text is written");
}

/// What the loudspeakers played into the microphone is marked, and an aside stays private, as when they are heard live.
#[tokio::test]
async fn echoes_and_asides_are_told_as_in_a_live_transcription() {
    let desk = Desk::new();
    let m = desk.listens(Some("teams")).await;
    let dir: &Path = &folder(&m.id);
    recording::note_aside(dir, 9.0, true).unwrap();
    recording::note_aside(dir, 11.0, false).unwrap();
    desk.stops(&m.id, 20.0).await;
    desk.put("model", "");
    desk.put("them", THEM);
    desk.put("me", "1.2 3.2 bonjour on commence par Atlas\n9.2 10.8 Retrouve le ticket de la recette.\n");
    desk.works().await;
    let read: Vec<(String, bool, bool)> = desk.sentences(&m.id).into_iter().map(|s| (s.text, s.is_echo, s.private)).collect();
    assert_eq!(
        read,
        [
            ("Bonjour, on commence par Atlas.".to_string(), false, false),
            ("bonjour on commence par Atlas".to_string(), true, false),
            ("La recette est finie depuis hier.".to_string(), false, false),
            ("Retrouve le ticket de la recette.".to_string(), false, true),
        ]
    );
}

/// The microphone heard the call from the loudspeakers, and the call itself could not be written live: once it is, the sentence of
/// the microphone is known for what it is, as when both are heard live.
#[tokio::test]
async fn what_the_microphone_took_of_a_call_written_afterwards_is_marked_too() {
    let desk = Desk::new();
    let m = desk.listens(Some("teams")).await;
    let skipped = serde_json::json!({ "type": "error", "code": "asr_skipped", "message": "3 s de réunion", "recoverable": true });
    desk.is_told(&m.id, &[sentence("me", "bonjour on commence par Atlas"), skipped]).await;
    desk.stops(&m.id, 20.0).await;
    desk.put("model", "");
    desk.put("them", THEM);
    let mut events = desk.core.subscribe();
    desk.works().await;
    let read: Vec<(String, bool)> = desk.sentences(&m.id).into_iter().map(|s| (s.text, s.is_echo)).collect();
    assert_eq!(
        read,
        [
            ("bonjour on commence par Atlas".to_string(), true),
            ("Bonjour, on commence par Atlas.".to_string(), false),
            ("La recette est finie depuis hier.".to_string(), false),
        ]
    );
    let echoes: Vec<String> = std::iter::from_fn(|| events.try_recv().ok())
        .filter_map(|e| if let CoreEvent::Segment(s) = e { s.is_echo.then_some(s.text) } else { None })
        .collect();
    assert_eq!(echoes, ["bonjour on commence par Atlas"], "the page shows it as an echo");
}

/// When the computer shuts down, Windows may end the helper before the app. The meeting was then closed with the text of the moment,
/// and its recording thrown away before it was read again.
#[tokio::test]
async fn a_meeting_cut_by_a_shutdown_is_read_again_at_the_next_start() {
    let desk = Desk::new();
    let m = desk.talks().await;
    desk.put("crash", "");
    desk.ends().await;
    assert_eq!(desk.status(&m.id), "ended");
    assert!(desk.has(JobKind::Diarize, &m.id), "to do at the next start");
    assert!(folder(&m.id).join("them.wav").exists(), "its recording is still needed");
    desk.opens();
    desk.works().await;
    assert_eq!(desk.said(&m.id), said(&[("Eux-1", "On livre vendredi."), ("Eux-2", "et la recette")]));
    assert_eq!(desk.status(&m.id), "done");
    assert!(!folder(&m.id).exists(), "with no retention, the sound goes once it was read again");
}

/// Khairan is quit, or the computer turned off, right after a meeting: its recording is being read again, or its speakers told apart.
/// That is not given up: it starts again at the next start. Windows may end the helper a moment before Khairan is told.
#[tokio::test]
async fn a_recording_being_read_again_as_khairan_ends_is_kept_for_the_next_start() {
    for (reading, helper_first) in [("again", false), ("again", true), ("voices", false), ("voices", true)] {
        let desk = Desk::new();
        if reading == "voices" {
            let mut s = desk.core.settings();
            s.audio.final_transcription = "off".into();
            desk.core.save_settings(s).unwrap();
        }
        let m = desk.talks().await;
        soon(desk.core.stop_meeting()).await.unwrap();
        desk.put("busy", if helper_first { "dies" } else { "" });
        let jobs = tokio::spawn(crate::jobs::drain(desk.core.inner.clone()));
        until(|| (desk.asked() == [reading]).then_some(())).await;
        if helper_first {
            until(|| (desk.core.live_state().sidecar != "running").then_some(())).await;
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        desk.core.shutdown_and_wait(Duration::from_millis(600)).await;
        soon(jobs).await.unwrap().unwrap();
        assert!(desk.has(JobKind::Diarize, &m.id), "{reading} {helper_first}: to do again");
        assert_eq!(desk.status(&m.id), "ended", "{reading} {helper_first}");
        assert!(folder(&m.id).join("them.wav").exists(), "{reading} {helper_first}: its recording is still needed");
        std::fs::remove_dir_all(folder(&m.id)).unwrap();
    }
}

/// The helper died as it told the speakers apart, and the meeting is listened to again while Khairan looks whether it is ending itself:
/// no summary is queued before the next stop.
#[tokio::test]
async fn a_meeting_listened_to_again_after_its_helper_died_has_no_summary_queued() {
    let desk = Desk::new();
    let mut s = desk.core.settings();
    (s.report.auto_summary, s.report.context_delay_s, s.audio.final_transcription) = (true, 300, "off".into());
    desk.core.save_settings(s).unwrap();
    let m = desk.talks().await;
    soon(desk.core.stop_meeting()).await.unwrap();
    desk.put("busy", "dies");
    let jobs = tokio::spawn(crate::jobs::drain(desk.core.inner.clone()));
    until(|| (desk.asked() == ["voices"] && desk.core.live_state().sidecar != "running").then_some(())).await;
    soon(desk.core.resume_stopped_meeting(&m.id)).await.unwrap();
    soon(jobs).await.unwrap().unwrap();
    assert_eq!(desk.status(&m.id), "live");
    let summaries = "SELECT COUNT(*) FROM jobs WHERE type='report' AND meeting_id=?1";
    assert_eq!(
        desk.core.db().with(|c| c.query_row(summaries, [&m.id], |r| r.get::<_, i64>(0))).unwrap(),
        0,
        "not even one that did nothing"
    );
}

/// The helper died as its meeting was being stopped: another one is started to read the recording again.
#[tokio::test]
async fn a_helper_that_died_is_started_again_to_read_the_recording() {
    let desk = Desk::new();
    let m = desk.talks().await;
    desk.put("crash", "");
    soon(desk.core.stop_meeting()).await.unwrap();
    desk.works().await;
    assert_eq!(desk.said(&m.id), said(&[("Eux-1", "On livre vendredi."), ("Eux-2", "et la recette")]));
}

/// The helper was taken away during the meeting, by an antivirus perhaps: its recording cannot be read again, and it ends all the same.
#[tokio::test]
async fn a_meeting_whose_helper_was_taken_away_ends_all_the_same() {
    let programs = tempfile::tempdir().unwrap();
    let program = programs.path().join("khairan-audio");
    crate::test_programs::write(&program, "#!/bin/sh\nexec sh \"$@\"\n");
    let desk = Desk::with(program.to_str());
    let m = desk.talks().await;
    std::fs::remove_file(&program).unwrap();
    desk.put("crash", "");
    soon(desk.core.stop_meeting()).await.unwrap();
    desk.works().await;
    assert_eq!(desk.said(&m.id), said(&[("Eux", "on livre vendredi"), ("Eux", "et la recette")]));
    assert_eq!(desk.status(&m.id), "done");
}
