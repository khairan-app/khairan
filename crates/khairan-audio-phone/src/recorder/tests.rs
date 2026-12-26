use super::*;
use crate::made_up::MadeUp;
use anyhow::bail;
use khairan_protocol::Turn;
use std::io::Write;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

/// A microphone the test speaks into.
#[derive(Default)]
struct Mouth {
    open: Mutex<Option<(PathBuf, UnboundedSender<Lost>)>>,
    /// How many times it was opened.
    opened: AtomicUsize,
    refuses: Mutex<Option<NotOpened>>,
    room: Mutex<Option<u64>>,
}

impl Mouth {
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a few seconds")]
    fn say(&self, seconds: f64) {
        let open = self.open.lock().unwrap();
        let (file, _) = open.as_ref().expect("the microphone is closed");
        let samples = (seconds * 16_000.0) as usize;
        std::fs::OpenOptions::new().append(true).open(file).unwrap().write_all(&[0, 16].repeat(samples)).unwrap();
    }

    fn is_open(&self) -> bool {
        self.open.lock().unwrap().is_some()
    }

    /// Gives sound as time passes, as a microphone does.
    async fn hears(self: Arc<Self>) {
        loop {
            tokio::time::sleep(TICK).await;
            if self.is_open() {
                self.say(TICK.as_secs_f64());
            }
        }
    }

    fn lose(&self, how: Lost) {
        self.open.lock().unwrap().as_ref().unwrap().1.send(how).unwrap();
    }
}

#[async_trait]
impl Microphone for Mouth {
    async fn open(&self, file: &Path, lost: UnboundedSender<Lost>) -> Result<(), NotOpened> {
        if let Some(why) = self.refuses.lock().unwrap().clone() {
            return Err(why);
        }
        *self.open.lock().unwrap() = Some((file.into(), lost));
        self.opened.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }

    async fn close(&self) {
        *self.open.lock().unwrap() = None;
    }

    async fn room(&self) -> Option<u64> {
        *self.room.lock().unwrap()
    }
}

/// The made-up engine, that fails the first `fails` times.
struct Falls {
    writes: MadeUp,
    fails: AtomicUsize,
}

#[async_trait]
impl Engine for Falls {
    async fn ready(&self) -> String {
        self.writes.ready().await
    }

    async fn write(&self, work: Work, said: UnboundedSender<Said>) -> anyhow::Result<()> {
        if self.fails.load(Ordering::SeqCst) > 0 {
            self.fails.fetch_sub(1, Ordering::SeqCst);
            bail!("the engine fell");
        }
        self.writes.write(work, said).await
    }

    async fn speakers(&self, file: &Path) -> anyhow::Result<Vec<Turn>> {
        self.writes.speakers(file).await
    }
}

/// An engine that is never done, and how many times it is at work.
struct Endless(Arc<AtomicUsize>);

struct AtWork(Arc<AtomicUsize>);

impl Drop for AtWork {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Endless {
    async fn works<T>(&self) -> T {
        self.0.fetch_add(1, Ordering::SeqCst);
        let _at_work = AtWork(self.0.clone());
        std::future::pending().await
    }
}

#[async_trait]
impl Engine for Endless {
    async fn ready(&self) -> String {
        "endless".into()
    }

    async fn write(&self, _: Work, _: UnboundedSender<Said>) -> anyhow::Result<()> {
        self.works().await
    }

    async fn speakers(&self, _: &Path) -> anyhow::Result<Vec<Turn>> {
        self.works().await
    }
}

fn rest(meeting_id: &str, audio_dir: String, from: f64) -> SidecarCommand {
    SidecarCommand::TranscribeRest {
        meeting_id: meeting_id.into(),
        audio_dir,
        from,
        silence_ms: 800,
        language: "fr".into(),
        vocabulary: vec![],
    }
}

const SCRIPT: &str = r#"{"seconds":10,"sentences":[
    {"t0":1,"t1":3,"text":"On garde le plan Hublot.","speaker":"a"},
    {"t0":4,"t1":6,"text":"Entre nous, c'est serré.","speaker":"b"},
    {"t0":7,"t1":9,"text":"Rendez-vous jeudi.","speaker":"a"}]}"#;

struct Scene {
    dir: tempfile::TempDir,
    mouth: Arc<Mouth>,
    ask: UnboundedSender<SidecarCommand>,
    told: UnboundedReceiver<SidecarEvent>,
}

impl Scene {
    fn new(fails: usize) -> Scene {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("me.wav"), [0; 44]).unwrap();
        std::fs::write(dir.path().join("script.json"), SCRIPT).unwrap();
        let mouth = Arc::new(Mouth::default());
        let engine = Falls { writes: MadeUp { script: dir.path().join("script.json") }, fails: AtomicUsize::new(fails) };
        let (ask, told) = start(mouth.clone(), Arc::new(engine));
        Scene { dir, mouth, ask, told }
    }

    fn folder(&self) -> String {
        self.dir.path().display().to_string()
    }

    fn start(&self, text_from: f64) {
        self.asks(SidecarCommand::Start {
            vocabulary: vec![],
            silence_ms: 800,
            keep_audio: true,
            audio_dir: self.folder(),
            apps: vec![],
            input_device: None,
            room: true,
            language: "fr".into(),
            text_from: Some(text_from),
        });
    }

    fn asks(&self, cmd: SidecarCommand) {
        self.ask.send(cmd).unwrap();
    }

    /// What `pick` picks among what is told next.
    async fn told<T>(&mut self, pick: impl Fn(SidecarEvent) -> Option<T>) -> T {
        loop {
            // Time is made up: it only passes while nothing else is left to do.
            let ev = tokio::time::timeout(Duration::from_secs(600), self.told.recv()).await.expect("never told").expect("gone");
            if let Some(t) = pick(ev) {
                return t;
            }
        }
    }

    async fn state(&mut self, wanted: &str) {
        self.told(|ev| matches!(ev, SidecarEvent::State { state } if state == wanted).then_some(())).await;
    }

    async fn sentence(&mut self) -> (String, f64, bool) {
        self.told(|ev| match ev {
            SidecarEvent::Segment { t0, text, private, ts, .. } => {
                assert!(khairan_protocol::parse_rfc3339(&ts).is_some(), "{ts}");
                Some((text, t0?, private))
            }
            _ => None,
        })
        .await
    }

    async fn recorded(&mut self, seconds: f64) {
        self.told(|ev| matches!(ev, SidecarEvent::Recorded { t } if t == seconds).then_some(())).await;
    }
}

#[tokio::test(start_paused = true)]
async fn the_text_follows_the_sound_and_an_aside_stays_one() {
    let mut scene = Scene::new(0);
    scene.told(|ev| matches!(ev, SidecarEvent::Ready { .. }).then_some(())).await;
    scene.start(0.0);
    scene.state("listening").await;
    scene.recorded(0.0).await;
    scene.mouth.say(3.5);
    assert_eq!(scene.sentence().await, ("On garde le plan Hublot.".into(), 1.0, false));
    scene.asks(SidecarCommand::Aside { on: true });
    // The command is there before the sound that follows it, as on a phone.
    tokio::time::sleep(TICK).await;
    scene.mouth.say(2.5);
    assert_eq!(scene.sentence().await, ("Entre nous, c'est serré.".into(), 4.0, true));
    scene.asks(SidecarCommand::Aside { on: false });
    tokio::time::sleep(TICK).await;
    scene.mouth.say(3.0);
    assert_eq!(scene.sentence().await, ("Rendez-vous jeudi.".into(), 7.0, false));
}

#[tokio::test(start_paused = true)]
async fn an_aside_goes_on_after_a_pause() {
    let mut scene = Scene::new(0);
    scene.start(0.0);
    scene.state("listening").await;
    tokio::time::sleep(TICK).await;
    scene.asks(SidecarCommand::Aside { on: true });
    tokio::time::sleep(TICK).await;
    scene.asks(SidecarCommand::Pause);
    tokio::time::sleep(TICK).await;
    scene.asks(SidecarCommand::Resume);
    tokio::time::sleep(TICK).await;
    scene.mouth.say(3.2);
    assert_eq!(scene.sentence().await, ("On garde le plan Hublot.".into(), 1.0, true));
    scene.asks(SidecarCommand::Aside { on: false });
    tokio::time::sleep(TICK).await;
    scene.mouth.say(2.8);
    assert_eq!(scene.sentence().await, ("Entre nous, c'est serré.".into(), 4.0, false));
}

#[tokio::test(start_paused = true)]
async fn what_writes_the_text_may_fall_without_a_word_lost() {
    let mut scene = Scene::new(3);
    scene.start(0.0);
    scene.state("listening").await;
    tokio::time::sleep(TICK).await;
    scene.mouth.say(12.0);
    for t0 in [1.0, 4.0, 7.0, 11.0] {
        if t0 == 11.0 {
            scene.mouth.say(3.0);
        }
        assert_eq!(scene.sentence().await.1, t0);
    }
}

#[tokio::test(start_paused = true)]
async fn a_call_closes_the_microphone_until_the_user_goes_on() {
    let mut scene = Scene::new(0);
    scene.start(0.0);
    scene.state("listening").await;
    tokio::time::sleep(TICK).await;
    scene.mouth.say(2.0);
    scene.mouth.lose(Lost::Call);
    let reason = scene.told(|ev| if let SidecarEvent::Interrupted { reason } = ev { Some(reason) } else { None }).await;
    assert_eq!(reason, "call");
    assert!(!scene.mouth.is_open());
    // The call goes on: the microphone is refused, and says so again.
    *scene.mouth.refuses.lock().unwrap() = Some(NotOpened::Taken(Lost::Call));
    scene.asks(SidecarCommand::Resume);
    scene.told(|ev| matches!(ev, SidecarEvent::Interrupted { .. }).then_some(())).await;
    tokio::time::sleep(Duration::from_secs(3_600)).await;
    assert!(!scene.mouth.is_open(), "nothing goes on by itself");
    *scene.mouth.refuses.lock().unwrap() = None;
    scene.asks(SidecarCommand::Resume);
    tokio::time::sleep(TICK).await;
    scene.mouth.say(2.0);
    scene.recorded(4.0).await;
    let loud = scene.told(|ev| if let SidecarEvent::Level { me, .. } = ev { Some(me) } else { None }).await;
    assert!((-30.0..-10.0).contains(&loud), "{loud}");
}

/// The system does not always say that it stopped the microphone: a silence is sound too, and nothing at all is a failure.
#[tokio::test(start_paused = true)]
async fn a_microphone_that_gives_nothing_is_opened_again_then_said_to_have_stopped() {
    let mut scene = Scene::new(0);
    let interrupted = |ev| if let SidecarEvent::Interrupted { reason } = ev { Some(reason) } else { None };
    let opened = |scene: &Scene| scene.mouth.opened.load(Ordering::SeqCst);
    let stuck = TICK * STUCK;
    scene.start(0.0);
    scene.state("listening").await;
    tokio::time::sleep(TICK).await;
    for _ in 0..60 {
        scene.mouth.say(1.0);
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    assert_eq!(opened(&scene), 1);
    // Opened again, it gives what it hears: nobody has to know.
    tokio::time::sleep(stuck * 3 / 2).await;
    assert_eq!(opened(&scene), 2);
    for _ in 0..70 {
        scene.mouth.say(1.0);
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    // It gives nothing more, and nothing either once opened again.
    tokio::time::sleep(stuck * 3 / 2).await;
    assert!(scene.mouth.is_open());
    let reason = scene.told(interrupted).await;
    assert_eq!((reason.as_str(), opened(&scene), scene.mouth.is_open()), ("microphone", 3, false));
    // Closed, or paused by the user, it is expected to give nothing.
    tokio::time::sleep(stuck * 4).await;
    scene.asks(SidecarCommand::Resume);
    tokio::time::sleep(TICK).await;
    scene.mouth.say(70.0);
    tokio::time::sleep(TICK).await;
    scene.asks(SidecarCommand::Pause);
    tokio::time::sleep(stuck * 4).await;
    assert_eq!(opened(&scene), 4);
    while let Ok(ev) = scene.told.try_recv() {
        assert_eq!(interrupted(ev), None);
    }
}

/// One that hears a little each time it is opened would be opened for ever.
#[tokio::test(start_paused = true)]
async fn a_microphone_that_stops_as_soon_as_it_is_opened_is_said_to_have_stopped() {
    let mut scene = Scene::new(0);
    scene.start(0.0);
    scene.state("listening").await;
    tokio::time::sleep(TICK).await;
    scene.mouth.say(1.0);
    tokio::time::sleep(TICK * STUCK * 3 / 2).await;
    assert_eq!(scene.mouth.opened.load(Ordering::SeqCst), 2);
    scene.mouth.say(1.0);
    scene.told(|ev| matches!(ev, SidecarEvent::Interrupted { .. }).then_some(())).await;
    assert!(!scene.mouth.is_open());
}

#[tokio::test(start_paused = true)]
async fn the_room_left_is_told_when_little_and_ends_the_recording_when_none() {
    let mut scene = Scene::new(0);
    let left = |ev| if let SidecarEvent::Space { left } = ev { Some(left) } else { None };
    let room = |mouth: &Mouth, seconds: u64| *mouth.room.lock().unwrap() = Some(150_000_000 + seconds * 32_000);
    room(&scene.mouth, 100_000);
    tokio::spawn(scene.mouth.clone().hears());
    scene.start(0.0);
    scene.state("listening").await;
    tokio::time::sleep(Duration::from_secs(30)).await;
    room(&scene.mouth, 600);
    assert_eq!(scene.told(left).await, 600.0, "nothing said while there was enough");
    room(&scene.mouth, 90_000);
    assert_eq!(scene.told(|ev| left(ev).filter(|l| *l != 600.0)).await, 90_000.0);
    assert!(scene.mouth.is_open());
    // The disk filled at once: the microphone could write no more.
    *scene.mouth.room.lock().unwrap() = Some(1_000);
    scene.mouth.lose(Lost::Microphone);
    let first = scene.told(|ev| matches!(ev, SidecarEvent::Space { .. } | SidecarEvent::Interrupted { .. }).then_some(ev)).await;
    assert_eq!(first, SidecarEvent::Space { left: 0.0 });
    assert!(!scene.mouth.is_open());
    // « Reprendre » does not open it for a second.
    scene.asks(SidecarCommand::Resume);
    assert_eq!(scene.told(left).await, 0.0);
    assert!(!scene.mouth.is_open());
}

#[tokio::test(start_paused = true)]
async fn the_rest_is_written_after_the_stop_from_where_the_text_stands() {
    let mut scene = Scene::new(0);
    scene.start(0.0);
    scene.state("listening").await;
    tokio::time::sleep(TICK).await;
    scene.asks(SidecarCommand::Aside { on: true });
    tokio::time::sleep(TICK).await;
    scene.mouth.say(8.0);
    scene.asks(SidecarCommand::Stop);
    scene.state("stopped").await;
    assert!(!scene.mouth.is_open());
    scene.asks(rest("m", scene.folder(), 3.0));
    let first = scene
        .told(|ev| match ev {
            SidecarEvent::RestSegment { t0, private, .. } => Some((t0, private)),
            _ => None,
        })
        .await;
    let last = scene
        .told(|ev| match ev {
            SidecarEvent::RestSegment { t0, t1, private, .. } => Some((t0, t1, private)),
            _ => None,
        })
        .await;
    assert_eq!(first, (4.0, true));
    assert_eq!(last, (7.0, 8.0, true), "cut where the recording stops");
    scene.told(|ev| matches!(ev, SidecarEvent::RestDone { meeting_id } if meeting_id == "m").then_some(())).await;
    scene.asks(SidecarCommand::Diarize { meeting_id: "m".into(), audio_dir: scene.folder(), file: None, voiceprints: false });
    let turns = scene.told(|ev| if let SidecarEvent::Diarization { turns, .. } = ev { Some(turns) } else { None }).await;
    assert_eq!(turns.iter().map(|t| t.speaker.as_str()).collect::<Vec<_>>(), ["a", "b", "a"]);
}

#[tokio::test(start_paused = true)]
async fn a_deleted_meeting_is_worked_on_no_more_and_another_one_still_is() {
    let at_work = Arc::new(AtomicUsize::new(0));
    let (ask, _told) = start(Arc::new(Mouth::default()), Arc::new(Endless(at_work.clone())));
    let voices = SidecarCommand::Diarize { meeting_id: "deleted".into(), audio_dir: "/nowhere".into(), file: None, voiceprints: false };
    for work in [rest("deleted", "/nowhere".into(), 0.0), voices] {
        ask.send(work).unwrap();
        for (dropped, left) in [("another", 1), ("deleted", 0)] {
            ask.send(SidecarCommand::DropRest { meeting_id: dropped.into() }).unwrap();
            tokio::time::sleep(TICK).await;
            assert_eq!(at_work.load(Ordering::SeqCst), left, "{dropped}");
        }
    }
}

#[tokio::test(start_paused = true)]
async fn a_meeting_is_recorded_before_anything_can_write_it() {
    let mut scene = Scene::new(0);
    std::fs::rename(scene.dir.path().join("script.json"), scene.dir.path().join("later")).unwrap();
    scene.start(0.0);
    scene.state("listening").await;
    tokio::time::sleep(TICK).await;
    scene.mouth.say(5.0);
    scene.recorded(5.0).await;
    std::fs::rename(scene.dir.path().join("later"), scene.dir.path().join("script.json")).unwrap();
    assert_eq!(scene.sentence().await.1, 1.0);
}

#[tokio::test(start_paused = true)]
async fn the_end_of_the_app_closes_the_microphone() {
    let mut scene = Scene::new(0);
    scene.start(0.0);
    scene.state("listening").await;
    scene.asks(SidecarCommand::Shutdown);
    scene.ask.closed().await;
    assert!(!scene.mouth.is_open());
}
