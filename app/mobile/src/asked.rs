//! What this phone asks of the AI of a linked computer: the summaries, « Générer dès que possible », which it writes once it
//! has the text, and the questions about a meeting. The core carries the requests and the answers with the sync; here, what
//! has come is announced, and only what was asked for from this phone. While something is awaited, the system gives the app a
//! moment off the screen now and then, and the computer is looked at: a job on Android, a background refresh on an iPhone.

use khairan_core::core::Core;
use khairan_core::i18n::tr;
use khairan_core::model::{AskedReport, AskedReportState, DeviceSyncElsewhere, Meeting, Request};
use khairan_core::outside::{glimpse, meeting_title};
use khairan_phone::{Glimpse, Notice};
use std::collections::{BTreeMap, HashSet};
use std::time::Duration;

/// Of a question, in its notification: the system cuts what does not fit.
const QUESTION_CHARS: usize = 120;

/// The title and the line of the notification of a summary that has come, with so many actions.
pub(crate) fn ready(lang: &str, meeting: &Meeting, actions: usize) -> (String, String) {
    let body = match actions {
        0 => tr(lang, "Le compte rendu est prêt", "The summary is ready"),
        1 => tr(lang, "Le compte rendu est prêt : 1 action", "The summary is ready: 1 action"),
        n => tr(lang, "Le compte rendu est prêt : {n} actions", "The summary is ready: {n} actions").replace("{n}", &n.to_string()),
    };
    (meeting_title(meeting, lang), body)
}

fn notice(lang: &str, meeting: &Meeting, actions: usize) -> Notice {
    let (title, body) = ready(lang, meeting, actions);
    let locked = tr(lang, "Compte rendu prêt", "Summary ready");
    Notice { title, locked, body, meeting: meeting.id.clone(), ..Notice::default() }
}

/// Whether there is something to look at the computer for, from time to time: a summary asked for that is not there and was
/// not given up on.
pub(crate) fn awaits(asked: &[AskedReport]) -> bool {
    asked.iter().any(|one| one.state != AskedReportState::Failed)
}

/// What a touch of that notification opens, `about` being what was asked about ([`about`]). One for each question, also about the
/// same meeting.
pub(crate) fn opens(question: &str, about: &str) -> String {
    format!("answer:{question}:{about}")
}

/// A meeting that is not on this phone, `uid` being what the group calls it.
fn there(uid: &str) -> String {
    format!("there:{uid}")
}

/// What `asked` is about: `meeting`, or one of those that the computers have, `elsewhere`. `None`: nothing is said of it any more,
/// that one was locked since, or is gone.
fn about(asked: &Request, meeting: Option<&Meeting>, elsewhere: &[DeviceSyncElsewhere]) -> Option<String> {
    match (meeting, &asked.asked_about) {
        (Some(meeting), _) => (!meeting.confidential).then(|| meeting.id.clone()),
        (None, Some(uid)) => elsewhere.iter().any(|m| m.meeting == *uid).then(|| there(uid)),
        (None, None) => None,
    }
}

/// All that may have been told of `meeting`, named as here, or as the group does for one that a computer has. What is said of a
/// meeting while it is `recorded` is for the recorder to take back.
fn told_of(core: &Core, meeting: &str, recorded: bool) -> anyhow::Result<Vec<String>> {
    // Said before it came.
    let before = core.device_sync_name_of(meeting)?.map(|uid| there(&uid));
    let mut told = vec![];
    for asked in core.db().requests(meeting)? {
        told.extend([Some(meeting), before.as_deref()].into_iter().flatten().map(|about| opens(&asked.id, about)));
    }
    told.extend(core.device_sync_asked_elsewhere(meeting)?.iter().map(|asked| opens(&asked.id, &there(meeting))));
    told.extend((!recorded).then(|| meeting.into()));
    Ok(told)
}

/// The meetings whose name is not to be read in the list of the phone, as they were last looked at.
#[derive(Debug, Default)]
pub(crate) struct Secrets {
    /// The confidential ones. `None`: not looked at yet.
    here: Option<HashSet<String>>,
    /// The questions about a meeting that only a computer has, each with what the group calls that one: nothing is left of them once
    /// it is confidential over there, or deleted.
    there: BTreeMap<String, String>,
}

impl Secrets {
    /// All that may have been told of the meetings made confidential since, here or where they are.
    pub(crate) fn come(&mut self, core: &Core) -> anyhow::Result<Vec<String>> {
        let now = core.db().confidential_meeting_ids()?;
        let recorded = core.live_state().meeting.map(|m| m.id);
        let mut told = vec![];
        for id in self.here.iter().flat_map(|before| now.difference(before)) {
            told.extend(told_of(core, id, recorded.as_ref() == Some(id))?);
        }
        for (id, uid) in self.gone(core.device_sync_questions_elsewhere()?) {
            // Those of a meeting that came are its own by now, and leave with it.
            if core.db().get_request(&id)?.is_none_or(|asked| asked.meeting_id.is_none()) {
                told.push(opens(&id, &there(&uid)));
            }
        }
        self.here = Some(now);
        Ok(told)
    }

    /// The questions that are no longer among `now`, those about a meeting that only a computer has.
    fn gone(&mut self, now: BTreeMap<String, String>) -> BTreeMap<String, String> {
        let mut gone = std::mem::replace(&mut self.there, now);
        gone.retain(|id, _| !self.there.contains_key(id));
        gone
    }

    /// Whether one of these meetings is no longer among those the computers have, `elsewhere`: it came, or never will.
    #[cfg_attr(not(any(mobile, test)), expect(dead_code, reason = "only a phone uses it"))]
    fn miss(&self, elsewhere: &[DeviceSyncElsewhere]) -> bool {
        self.there.values().any(|uid| !elsewhere.iter().any(|m| m.meeting == *uid && m.here.is_none()))
    }
}

/// The question that a notification opens, when it is about one.
#[cfg_attr(not(mobile), expect(dead_code, reason = "only a phone uses it"))]
fn question_of(notice: &Notice) -> Option<&str> {
    notice.meeting.strip_prefix("answer:")?.split(':').next()
}

/// The notification that the question `asked` about `about` is over. It says which one, and never what was answered: only the
/// island of an iPhone does. `None`: its user gave it up.
fn answered(lang: &str, asked: &Request, about: &str) -> Option<Notice> {
    let title = match asked.status.as_str() {
        "done" => tr(lang, "Réponse prête", "Answer ready"),
        "error" | "refused" => tr(lang, "Question restée sans réponse", "Question left unanswered"),
        _ => return None,
    };
    let mut body = asked.query.split_whitespace().collect::<Vec<_>>().join(" ");
    if let Some((end, _)) = body.char_indices().nth(QUESTION_CHARS) {
        body.truncate(end);
        body.push('…');
    }
    let seen = asked.answer_md.as_deref().filter(|_| asked.status == "done").and_then(glimpse);
    let glimpse = seen.map(|seen| Glimpse { text: seen.text, said: seen.said });
    Some(Notice { locked: title.clone(), title, body, meeting: opens(&asked.id, about), quiet: true, glimpse, ..Notice::default() })
}

/// The questions put from this phone that were still awaited when they were last looked at.
#[derive(Debug, Default)]
pub(crate) struct Questions(Vec<String>);

impl Questions {
    /// The question `id` was heard of: it may be over before the next look.
    pub(crate) fn hears_of(&mut self, id: &str) {
        if !self.0.iter().any(|one| one == id) {
            self.0.push(id.into());
        }
    }

    /// Those that are over, `open` being the ones that are not.
    fn over(&mut self, open: Vec<String>) -> Vec<String> {
        let mut over = std::mem::replace(&mut self.0, open);
        over.retain(|id| !self.0.contains(id));
        over
    }

    /// What to tell of each one that is over since.
    pub(crate) fn come(&mut self, core: &Core) -> anyhow::Result<Vec<Notice>> {
        let mut all = vec![];
        for id in self.over(core.device_sync_awaited_questions()?) {
            let Some(asked) = core.db().get_request(&id)? else { continue };
            let meeting = asked.meeting_id.as_deref().map(|meeting| core.db().get_meeting(meeting)).transpose()?.flatten();
            let elsewhere = if asked.asked_about.is_some() { core.device_sync_status()?.elsewhere } else { vec![] };
            if let Some(about) = about(&asked, meeting.as_ref(), &elsewhere) {
                all.extend(answered(core.settings().lang(), &asked, &about));
            }
        }
        Ok(all)
    }
}

/// What Android leaves an app that asks for it (`Phone::stays`), and a look of the closed one: a minute is promised.
const MINUTE: Duration = Duration::from_secs(90);

/// Whether the recording keeps the app running off the screen, `live` being where it is. An iPhone stops the app of a paused one.
fn goes_on(live: &str) -> bool {
    live == "listening" || (live == "paused" && cfg!(target_os = "android"))
}

/// How long the app waits for the answer to a question once its user has left it, `live` being where the recording is: while it
/// records, for all that a computer may take. An iPhone leaves it half a minute in all otherwise, last words included.
fn patience(live: &str) -> Duration {
    if goes_on(live) {
        Duration::from_secs(5 * 60)
    } else if cfg!(target_os = "ios") {
        Duration::from_secs(12)
    } else {
        MINUTE
    }
}

#[cfg(mobile)]
pub(crate) mod phone {
    use super::{MINUTE, Questions, Secrets, awaits, goes_on, notice, patience, question_of, told_of};
    use crate::commands::CallError;
    use khairan_core::core::{Core, DeviceKind};
    use khairan_core::events::CoreEvent;
    use khairan_core::model::{AskedReport, Request};
    use khairan_phone::{Notice, PhoneExt};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Mutex, PoisonError};
    use std::time::{Duration, Instant};
    use tauri::{AppHandle, Manager};
    use tokio::sync::broadcast::error::RecvError;

    /// Longest a look waits for the computer: an iPhone gives about half a minute.
    const LOOK: Duration = Duration::from_secs(18);
    const STEP: Duration = Duration::from_millis(500);
    /// What the watch that asked is left to show an answer by itself.
    const WRIST: Duration = Duration::from_secs(2);

    /// Held by the look of a closed app (Android). The app that starts meanwhile, in the same process, waits for its end:
    /// two cores would otherwise sync the same data.
    static LOOKING: Mutex<()> = Mutex::new(());
    static STARTED: AtomicBool = AtomicBool::new(false);

    /// Before the app opens its core.
    pub(crate) fn app_starts() {
        STARTED.store(true, Ordering::SeqCst);
        drop(LOOKING.lock().unwrap_or_else(PoisonError::into_inner));
    }

    /// Whether a summary or an answer is still to come; `None` when the data cannot be read.
    fn waiting(core: &Core) -> Option<bool> {
        let asked = core.device_sync_asked_reports().ok()?;
        Some(awaits(&asked) || !core.device_sync_awaited_questions().ok()?.is_empty())
    }

    /// Whether a question still is to be answered.
    fn is_awaited(core: &Core) -> bool {
        core.device_sync_awaited_questions().is_ok_and(|asked| !asked.is_empty())
    }

    /// The user has just left the app: until the questions they put are answered, for as long as the system leaves it running,
    /// and while `away`. How long that took.
    pub(crate) async fn waits_for_answers(app: &AppHandle, core: &Core, away: impl Fn() -> bool) -> Duration {
        let since = Instant::now();
        if !is_awaited(core) {
            return Duration::ZERO;
        }
        // The service of the recording keeps the app running by itself.
        let stays = core.live_state().state == "idle";
        if stays && let Err(e) = app.phone().stays(true).await {
            tracing::warn!("the app may be stopped before an answer comes: {e}");
        }
        while away() && is_awaited(core) && since.elapsed() < patience(&core.live_state().state) {
            tokio::time::sleep(STEP).await;
        }
        if stays {
            // For what has come to be announced before.
            tokio::time::sleep(STEP).await;
            let _ = app.phone().stays(false).await;
        }
        since.elapsed()
    }

    /// A question was put from the wrist, with the phone in a pocket: it leaves at once, and is waited for as if its user had just
    /// left the app.
    pub(crate) fn leaves_from_the_pocket(app: &AppHandle, core: &Core) {
        if crate::life::awake(app) || !is_awaited(core) {
            return;
        }
        let (phone, asked) = (app.clone(), core.clone());
        let answered = async move {
            waits_for_answers(&phone, &asked, || !crate::life::awake(&phone)).await;
        };
        tauri::async_runtime::spawn(crate::life::out_of_the_pocket(app, core, answered));
    }

    /// The user looks at their wrist, where the answer to a question may still be to come: the computer may be back. Only while the
    /// recording keeps the app running.
    pub(crate) fn looks_from_the_pocket(app: &AppHandle, core: &Core) {
        if crate::life::is_open(app) || !goes_on(&core.live_state().state) || !is_awaited(core) {
            return;
        }
        let asked = core.clone();
        let looked = async move { waits(&asked, || false).await };
        tauri::async_runtime::spawn(crate::life::out_of_the_pocket(app, core, looked));
    }

    /// Whether a computer is working on the answer to a question.
    fn is_answered(core: &Core) -> bool {
        let asked = core.device_sync_awaited_questions().unwrap_or_default();
        asked.iter().any(|id| core.db().get_request(id).is_ok_and(|asked| asked.is_some_and(|asked| asked.status == "running")))
    }

    /// Until nothing is awaited, [`LOOK`] at most, or until the app starts. An answer under way takes a minute: Android lets a
    /// look wait for it.
    async fn waits(core: &Core, cut: impl Fn() -> bool) {
        let since = Instant::now();
        let more = || cfg!(target_os = "android") && since.elapsed() < MINUTE && is_answered(core);
        while !cut() && waiting(core) == Some(true) && (since.elapsed() < LOOK || more()) {
            tokio::time::sleep(STEP).await;
        }
    }

    /// The system gave the app a moment off the screen: the computer is looked at, if something is awaited. Whether it
    /// was.
    pub(crate) async fn look(app: &AppHandle, core: &Core) -> bool {
        if waiting(core) != Some(true) {
            return false;
        }
        let meanwhile = async {
            waits(core, || false).await;
            // For what has come to be announced before the system takes the app back.
            tokio::time::sleep(STEP).await;
        };
        crate::life::out_of_the_pocket(app, core, meanwhile).await;
        true
    }

    /// Of what has come, what the user wants to be told: `ready` for the summaries, `answers` for the questions.
    fn told(core: &Core, questions: &mut Questions, ready: bool, answers: bool) -> Vec<Notice> {
        let unread = |e: anyhow::Error| {
            tracing::warn!("what was asked of the computer could not be looked at: {e:#}");
            vec![]
        };
        let summaries = come(core).unwrap_or_else(unread);
        let over = questions.come(core).unwrap_or_else(unread);
        summaries.into_iter().filter(|_| ready).chain(over.into_iter().filter(|_| answers)).collect()
    }

    /// What was told of the meetings made confidential since the last time.
    fn gone(core: &Core, secrets: &mut Secrets) -> Vec<String> {
        secrets.come(core).unwrap_or_else(|e| {
            tracing::warn!("the confidential meetings could not be looked at: {e:#}");
            vec![]
        })
    }

    /// What to tell of each summary that has come since the last time.
    fn come(core: &Core) -> anyhow::Result<Vec<Notice>> {
        let lang = core.settings().lang();
        let mut all = vec![];
        for id in core.device_sync_take_reports()? {
            let Some(meeting) = core.db().get_meeting(&id)? else { continue };
            all.push(notice(lang, &meeting, core.db().actions(&id)?.len()));
        }
        Ok(all)
    }

    /// Says from here on when a summary or an answer has come.
    pub(crate) fn follow(app: &AppHandle, core: &Core) {
        let (app, core, mut events) = (app.clone(), core.clone(), core.subscribe());
        tauri::async_runtime::spawn(async move {
            // What the system was last told: it gives the app moments off the screen while something is awaited.
            let mut said = None;
            let mut questions = Questions::default();
            let mut secrets = Secrets::default();
            loop {
                take_back(&app, &gone(&core, &mut secrets)).await;
                let wants = crate::wrist::phone::choice(&app);
                // On the screen, the page shows an answer.
                let answers = wants.answers && !crate::life::awake(&app);
                for what in told(&core, &mut questions, wants.ready, answers) {
                    say(&app, &core, what).await;
                }
                let waiting = waiting(&core);
                if waiting.is_some() && waiting != said {
                    match app.phone().awaits(waiting == Some(true)).await {
                        Ok(()) => said = waiting,
                        Err(e) => tracing::warn!("the computer is not looked at with the app closed: {e}"),
                    }
                }
                loop {
                    match events.recv().await {
                        Ok(CoreEvent::MeetingsChanged | CoreEvent::Report { .. }) | Err(RecvError::Lagged(_)) => break,
                        // A phone has no AI of its own: every one of them is asked of a computer.
                        Ok(CoreEvent::Request(asked)) => {
                            questions.hears_of(&asked.id);
                            break;
                        }
                        Ok(CoreEvent::DeviceSync(sync)) if secrets.miss(&sync.elsewhere) => break,
                        Ok(_) => {}
                        Err(RecvError::Closed) => return,
                    }
                }
            }
        });
    }

    async fn say(app: &AppHandle, core: &Core, what: Notice) {
        // Without a recording, the system may freeze the app before the watch has shown anything.
        let from_the_wrist = question_of(&what).filter(|id| core.live_state().meeting.is_some() && crate::wrist::phone::has_asked(app, id));
        let Some(id) = from_the_wrist.map(String::from) else { return notify(app, &what).await };
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(WRIST).await;
            if !crate::wrist::phone::has_read(&app, &id) {
                notify(&app, &what).await;
            }
        });
    }

    async fn notify(app: &AppHandle, what: &Notice) {
        if let Err(e) = app.phone().notify(what).await {
            tracing::warn!("what has come from the computer is not announced: {e}");
        }
    }

    async fn take_back(app: &AppHandle, told: &[String]) {
        if !told.is_empty()
            && let Err(e) = app.phone().take_back(told).await
        {
            tracing::warn!("what was told stays in the list of the phone: {e}");
        }
    }

    /// The same look with the app closed (Android): the core is opened for the sync only, and closed again. No job runs,
    /// nothing records.
    #[cfg(target_os = "android")]
    mod closed {
        use super::{LOOKING, Questions, STARTED, Secrets, gone, told, waiting, waits};
        use jni::JNIEnv;
        use jni::objects::{JObject, JString};
        use jni::sys::jstring;
        use khairan_core::core::{Core, CoreOptions, DeviceKind};
        use khairan_core::db::Db;
        use khairan_phone::Notice;
        use serde::Serialize;
        use std::path::Path;
        use std::sync::PoisonError;
        use std::sync::atomic::Ordering;
        use std::time::Duration;

        /// What closing may take.
        const CLOSE: Duration = Duration::from_secs(3);

        #[derive(Serialize)]
        struct Found {
            notices: Vec<Notice>,
            /// What leaves the list of the phone: it was told of a meeting that is confidential now.
            gone: Vec<String>,
            awaits: bool,
        }

        async fn look(data: &Path, name: &str, machine: &str, language: &str) -> anyhow::Result<Found> {
            crate::start::use_folders(data)?;
            // What the page says when the app runs: without it, the settings that follow the system would answer in French.
            khairan_core::settings::use_system_language(language);
            let db = Db::open_on(&khairan_core::paths::db_path(), DeviceKind::Phone)?;
            let core = Core::new(db, CoreOptions { device: DeviceKind::Phone, ..CoreOptions::default() })?;
            core.set_this_device(Some(name), Some(machine));
            let (mut questions, mut secrets) = (Questions::default(), Secrets::default());
            // Those of now: nothing is over yet, nor made confidential.
            questions.come(&core)?;
            secrets.come(&core)?;
            // What was ticked on a widget is written before any exchange with a computer.
            let widgets = crate::widgets::phone::Closed::new(data.join("files/widgets"), &core);
            core.start_sync_only();
            core.device_sync_wake();
            waits(&core, || STARTED.load(Ordering::SeqCst)).await;
            let last = core.clone();
            let _ = tauri::async_runtime::spawn_blocking(move || last.device_sync_sleep(CLOSE)).await;
            // Nothing fails from here on without the core being closed.
            let wants = crate::wrist::choice(data);
            let gone = gone(&core, &mut secrets);
            let notices = told(&core, &mut questions, wants.ready, wants.answers);
            widgets.write(&core);
            let awaits = waiting(&core) != Some(false);
            core.stop_sync_only(CLOSE).await;
            Ok(Found { notices, gone, awaits })
        }

        /// Called by `CalendarJob.kt`. Null: nothing was looked at.
        #[expect(unsafe_code, reason = "the name Android looks for")]
        // SAFETY: no other function of the library has the name of this Kotlin function.
        #[unsafe(no_mangle)]
        extern "system" fn Java_app_khairan_phone_CalendarJob_look(
            mut env: JNIEnv<'_>,
            _: JObject<'_>,
            data: JString<'_>,
            name: JString<'_>,
            machine: JString<'_>,
            language: JString<'_>,
        ) -> jstring {
            let mut read = |s: &JString<'_>| env.get_string(s).map(String::from).ok();
            let (Some(data), Some(name), Some(machine), Some(language)) = (read(&data), read(&name), read(&machine), read(&language))
            else {
                return std::ptr::null_mut();
            };
            let _one = LOOKING.lock().unwrap_or_else(PoisonError::into_inner);
            if STARTED.load(Ordering::SeqCst) {
                return std::ptr::null_mut();
            }
            let found = tauri::async_runtime::block_on(look(Path::new(&data), &name, &machine, &language));
            let found = found.map_err(|e| tracing::warn!("the computer was not looked at: {e:#}")).ok();
            let said = found.and_then(|found| serde_json::to_string(&found).ok()).and_then(|json| env.new_string(json).ok());
            said.map_or(std::ptr::null_mut(), JString::into_raw)
        }
    }

    /// What the core refuses, in the language of the settings.
    fn refused(core: &Core, e: &anyhow::Error) -> CallError {
        DeviceKind::Phone.says(core.settings().lang(), &format!("{e:#}")).into()
    }

    /// The answer may come when another app is in front: the system asks the user, once, whether it may be told. The page does not
    /// wait for it. A page stands still while Android asks: the sheet where the user has just agreed is given the time to leave.
    fn may_tell(app: AppHandle) {
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_millis(400)).await;
            app.phone().notifications(true).await
        });
    }

    /// Puts a question, as `put` does.
    async fn ask(app: AppHandle, put: impl FnOnce(&Core) -> anyhow::Result<Request>) -> Result<Request, CallError> {
        let core = app.state::<crate::started::Started>().core().await?;
        let asked = put(&core).map_err(|e| refused(&core, &e))?;
        may_tell(app);
        Ok(asked)
    }

    /// The screen shows `meeting`, or its questions while it is recorded or while a computer has it: what was told of it is read.
    #[tauri::command]
    pub(crate) async fn meeting_seen(app: AppHandle, meeting: String) -> Result<(), CallError> {
        let core = app.state::<crate::started::Started>().core().await?;
        let recorded = core.live_state().meeting.is_some_and(|m| m.id == meeting);
        take_back(&app, &told_of(&core, &meeting, recorded).map_err(|e| refused(&core, &e))?).await;
        Ok(())
    }

    /// A question about the meeting `meeting`, for the AI of a linked computer.
    #[tauri::command]
    pub(crate) async fn ask_question(app: AppHandle, meeting: String, question: String) -> Result<Request, CallError> {
        ask(app, |core| core.device_sync_ask(&meeting, &question)).await
    }

    /// The same about a meeting that a linked computer listens to, or has not sent yet: `meeting` is what the group calls it.
    #[tauri::command]
    pub(crate) async fn ask_elsewhere(app: AppHandle, meeting: String, question: String) -> Result<Request, CallError> {
        ask(app, |core| core.device_sync_ask_elsewhere(&meeting, &question)).await
    }

    /// What was asked from here about such a meeting, the oldest first; also once it came.
    #[tauri::command]
    pub(crate) async fn asked_elsewhere(app: AppHandle, meeting: String) -> Result<Vec<Request>, CallError> {
        let core = app.state::<crate::started::Started>().core().await?;
        core.device_sync_asked_elsewhere(&meeting).map_err(|e| refused(&core, &e))
    }

    /// « Générer dès que possible ».
    #[tauri::command]
    pub(crate) async fn ask_report(app: AppHandle, meeting: String) -> Result<(), CallError> {
        let core = app.state::<crate::started::Started>().core().await?;
        core.device_sync_ask_report(&meeting).map_err(|e| refused(&core, &e))?;
        may_tell(app);
        Ok(())
    }

    /// The summaries asked for from this phone that are not there yet.
    #[tauri::command]
    pub(crate) async fn asked_reports(app: AppHandle) -> Result<Vec<AskedReport>, CallError> {
        let core = app.state::<crate::started::Started>().core().await?;
        core.device_sync_asked_reports().map_err(|e| refused(&core, &e))
    }
}

#[cfg(test)]
mod tests {
    use super::{Questions, Secrets, about, answered, patience, ready, told_of};
    use khairan_core::core::Core;
    use khairan_core::model::{DeviceSyncElsewhere, DeviceSyncElsewhereState, Request};
    use khairan_phone::Glimpse;
    use std::collections::BTreeMap;
    use std::time::Duration;

    fn meeting(core: &Core, id: &str, confidential: bool) {
        let meeting = serde_json::json!({
            "id": id, "title": "Atelier Brindille", "title_source": "user", "started_at": "2026-11-26T14:30:00+01:00", "status": "done",
            "confidential": confidential,
        });
        core.db().insert_meeting(&serde_json::from_value(meeting).unwrap()).unwrap();
    }

    fn put(core: &Core, id: &str, about: &str, status: &str, query: &str) {
        let asked = serde_json::json!({
            "id": id, "meeting_id": about, "created_at": "2026-11-26T14:40:00+01:00", "origin": "text", "intent": "question", "query": query,
            "tier": "search", "status": status, "tools_used": [], "error": "détail", "summary": "Le 12.",
            "answer_md": "TL;DR: Le **12 décembre**.\n\nSources : [23:20] Thomas",
        });
        core.db().insert_request(&serde_json::from_value(asked).unwrap()).unwrap();
    }

    /// The meeting `uid` of a computer, that came as `here`.
    fn elsewhere(uid: &str, here: Option<&str>) -> DeviceSyncElsewhere {
        DeviceSyncElsewhere {
            meeting: uid.into(),
            device: "0a1b2c3d".into(),
            title: "Point Hublot".into(),
            project_id: None,
            call_app: None,
            started_at: "2026-11-26T14:30:00Z".into(),
            state: DeviceSyncElsewhereState::Listening,
            heard_at: None,
            asked: 1,
            here: here.map(Into::into),
        }
    }

    #[test]
    fn a_question_is_over_once_no_longer_awaited() {
        let names = |all: &[&str]| all.iter().map(|id| (*id).to_string()).collect::<Vec<_>>();
        let mut questions = Questions::default();
        assert!(questions.over(names(&["a", "b"])).is_empty(), "those the app finds as it starts");
        assert_eq!(questions.over(names(&["b"])), ["a"]);
        assert!(questions.over(names(&["b"])).is_empty(), "said once");
        // Answered before the next look, which would never have seen it.
        questions.hears_of("c");
        questions.hears_of("b");
        assert_eq!(questions.over(vec![]), ["b", "c"]);
        assert!(questions.over(vec![]).is_empty());
    }

    #[test]
    fn an_answer_that_has_come_is_told_without_what_it_says() {
        let core = crate::testing::phone();
        meeting(&core, "m", false);
        meeting(&core, "secret", true);
        let put = |id: &str, about: &str, status: &str, query: &str| put(&core, id, about, status, query);
        let told = |ids: &[&str]| {
            let mut questions = Questions::default();
            ids.iter().for_each(|id| questions.hears_of(id));
            questions.come(&core).unwrap()
        };
        put("a", "m", "done", "Quand livre-t-on\n le lot 2 ?");
        let [notice] = &told(&["a"])[..] else { panic!("one notice") };
        assert_eq!((&*notice.title, &*notice.body, &*notice.locked), ("Réponse prête", "Quand livre-t-on le lot 2 ?", "Réponse prête"));
        assert_eq!(notice.meeting, "answer:a:m");
        assert!(notice.quiet && !notice.sound, "a meeting may be recorded");
        let seen = Glimpse { text: "Le 12 décembre.".into(), said: Some("23:20, Thomas".into()) };
        assert_eq!(notice.glimpse, Some(seen), "for the island alone");

        put("b", "m", "error", &"é".repeat(300));
        put("c", "m", "refused", "Et le lot 3 ?");
        let left = told(&["b", "c"]);
        assert!(left.iter().all(|notice| notice.glimpse.is_none()), "nothing was answered");
        let left: Vec<_> = left.into_iter().map(|notice| (notice.title, notice.body, notice.meeting)).collect();
        let title = "Question restée sans réponse".to_string();
        let long = format!("{}…", "é".repeat(120));
        assert_eq!(left, [(title.clone(), long, "answer:b:m".into()), (title, "Et le lot 3 ?".into(), "answer:c:m".into())]);

        put("d", "m", "cancelled", "Laisse");
        put("e", "secret", "done", "Qui part ?");
        assert!(told(&["d", "e", "gone"]).is_empty());
    }

    #[test]
    fn what_was_told_of_a_meeting_goes_once_it_is_confidential() {
        let core = crate::testing::phone();
        for (id, confidential) in [("m", false), ("other", false), ("secret", true)] {
            meeting(&core, id, confidential);
            put(&core, &format!("a-{id}"), id, "done", "Quand livre-t-on ?");
            put(&core, &format!("b-{id}"), id, "error", "Et le lot 3 ?");
        }
        let mut secrets = Secrets::default();
        assert!(secrets.come(&core).unwrap().is_empty(), "those the app finds as it starts");
        core.set_confidential("m", true).unwrap();
        assert_eq!(secrets.come(&core).unwrap(), ["answer:a-m:m", "answer:b-m:m", "m"]);
        assert!(secrets.come(&core).unwrap().is_empty(), "once");
        core.set_confidential("m", false).unwrap();
        assert!(secrets.come(&core).unwrap().is_empty());
        core.set_confidential("m", true).unwrap();
        assert_eq!(secrets.come(&core).unwrap().len(), 3);
    }

    #[test]
    fn what_is_told_of_a_recording_is_for_the_recorder_to_take_back() {
        let core = crate::testing::phone();
        meeting(&core, "m", false);
        assert_eq!(told_of(&core, "m", false).unwrap(), ["m"]);
        put(&core, "a", "m", "done", "Quand livre-t-on ?");
        assert_eq!(told_of(&core, "m", true).unwrap(), ["answer:a:m"]);
    }

    #[test]
    fn an_answer_about_a_meeting_a_computer_has_opens_that_one() {
        let asked = |meeting: Option<&str>, there: Option<&str>| -> Request {
            let asked = serde_json::json!({
                "id": "a", "meeting_id": meeting, "asked_about": there, "created_at": "2026-11-26T14:40:00+01:00", "origin": "text",
                "intent": "question", "query": "Et le lot 2 ?", "tier": "search", "status": "done", "tools_used": [],
            });
            serde_json::from_value(asked).unwrap()
        };
        let there = [elsewhere("u1", None)];
        let one = asked(None, Some("u1"));
        assert_eq!(about(&one, None, &there).as_deref(), Some("there:u1"));
        assert_eq!(answered("fr", &one, "there:u1").unwrap().meeting, "answer:a:there:u1");
        // It is shown no longer: the user has thrown it away since it came, or made it confidential here.
        assert_eq!(about(&asked(None, Some("u2")), None, &there), None);
        // The meeting it was about is gone.
        assert_eq!((about(&asked(None, None), None, &there), about(&asked(Some("m"), None), None, &there)), (None, None));
    }

    #[test]
    fn what_was_told_of_a_meeting_a_computer_has_goes_with_it() {
        let of = |all: &[(&str, &str)]| all.iter().map(|(id, uid)| ((*id).into(), (*uid).into())).collect::<BTreeMap<String, String>>();
        let mut secrets = Secrets::default();
        assert!(!secrets.miss(&[]), "nothing was asked");
        assert!(secrets.gone(of(&[("a", "u1"), ("b", "u1"), ("c", "u2")])).is_empty(), "those the app finds as it starts");
        let both = [elsewhere("u1", None), elsewhere("u2", None)];
        assert!(!secrets.miss(&both));
        // One is confidential over there, or is here by now.
        assert!(secrets.miss(&both[1..]) && secrets.miss(&[elsewhere("u1", Some("m")), elsewhere("u2", None)]));
        assert_eq!(secrets.gone(of(&[("c", "u2"), ("d", "u2")])), of(&[("a", "u1"), ("b", "u1")]));
        assert!(!secrets.miss(&both[1..]));
        assert!(secrets.gone(of(&[("c", "u2"), ("d", "u2")])).is_empty(), "once");
    }

    #[test]
    fn what_was_told_before_a_meeting_came_goes_with_it() {
        let (_one, core) = (crate::testing::syncs(), crate::testing::phone());
        meeting(&core, "m", false);
        put(&core, "a", "m", "done", "Quand livre-t-on ?");
        core.device_sync_wake();
        let _ = core.device_sync_set_direct(true).unwrap();
        let uid = core.device_sync_name_of("m").unwrap().unwrap();
        let before = format!("answer:a:there:{uid}");
        assert_eq!(told_of(&core, "m", false).unwrap(), ["answer:a:m", &before, "m"]);
        // Its second screen is still open.
        assert_eq!(told_of(&core, &uid, true).unwrap(), [before]);

        // As it comes, its questions are no longer about one that a computer has: nothing is to be hidden of them. « b » is gone.
        let mut secrets = Secrets { here: None, there: [("a".into(), uid.clone()), ("b".into(), uid.clone())].into() };
        assert_eq!(secrets.come(&core).unwrap(), [format!("answer:b:there:{uid}")]);
    }

    #[test]
    fn an_app_that_records_waits_longer_for_an_answer() {
        assert_eq!(patience("listening"), Duration::from_secs(300));
        assert!(patience("idle") < Duration::from_secs(100), "the system would freeze it");
    }

    #[test]
    fn a_computer_is_looked_at_only_while_a_summary_is_awaited() {
        use khairan_core::model::{AskedReport, AskedReportState};
        let asked = |state| AskedReport { meeting_id: "a".into(), computer: "Poste Cygne".into(), state };
        assert!(!super::awaits(&[]));
        assert!(!super::awaits(&[asked(AskedReportState::Failed)]));
        assert!(super::awaits(&[asked(AskedReportState::Waiting)]));
        assert!(super::awaits(&[asked(AskedReportState::Failed), asked(AskedReportState::Writing)]));
    }

    #[test]
    fn a_summary_that_has_come_says_how_many_actions_it_has() {
        let meeting = serde_json::from_value(serde_json::json!({
            "id": "a", "title": "Atelier Brindille", "started_at": "2026-11-26T14:30:00+01:00", "status": "done", "confidential": false,
        }))
        .unwrap();
        let said = |lang, actions| ready(lang, &meeting, actions);
        let line = |body: &str| ("Atelier Brindille".to_string(), body.to_string());
        assert_eq!(said("fr", 0), line("Le compte rendu est prêt"));
        assert_eq!(said("fr", 1), line("Le compte rendu est prêt : 1 action"));
        assert_eq!(said("fr", 3), line("Le compte rendu est prêt : 3 actions"));
        assert_eq!(said("en", 3), line("The summary is ready: 3 actions"));
        let locked = |lang| super::notice(lang, &meeting, 3).locked;
        assert_eq!((locked("fr"), locked("en")), ("Compte rendu prêt".into(), "Summary ready".into()));
    }
}
