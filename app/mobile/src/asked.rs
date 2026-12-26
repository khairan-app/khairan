//! The summaries asked for from this phone, « Générer dès que possible »: a linked computer writes them with its own AI,
//! once it has the text. The core carries the request and the answer with the rest of the sync; here, the summary that has
//! come is announced, and only one that was asked for from this phone. While one is awaited, the system gives the app a
//! moment off the screen now and then, and the computer is looked at: a job on Android, a background refresh on an iPhone.

use khairan_core::i18n::tr;
use khairan_core::model::{AskedReport, AskedReportState, Meeting};
use khairan_core::outside::meeting_title;
use khairan_phone::Notice;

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

#[cfg(mobile)]
pub(crate) mod phone {
    use super::{awaits, notice};
    use crate::commands::CallError;
    use khairan_core::core::Core;
    use khairan_core::events::CoreEvent;
    use khairan_core::i18n_messages::localize;
    use khairan_core::model::AskedReport;
    use khairan_phone::{Notice, PhoneExt};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Mutex, PoisonError};
    use std::time::{Duration, Instant};
    use tauri::{AppHandle, Manager};
    use tokio::sync::broadcast::error::RecvError;

    /// Longest a look waits for the computer: an iPhone gives about half a minute.
    const LOOK: Duration = Duration::from_secs(18);
    const STEP: Duration = Duration::from_millis(500);

    /// Held by the look of a closed app (Android). The app that starts meanwhile, in the same process, waits for its end:
    /// two cores would otherwise sync the same data.
    static LOOKING: Mutex<()> = Mutex::new(());
    static STARTED: AtomicBool = AtomicBool::new(false);

    /// Before the app opens its core.
    pub(crate) fn app_starts() {
        STARTED.store(true, Ordering::SeqCst);
        drop(LOOKING.lock().unwrap_or_else(PoisonError::into_inner));
    }

    /// Whether a summary is still to come; `None` when the data cannot be read.
    fn waiting(core: &Core) -> Option<bool> {
        core.device_sync_asked_reports().ok().map(|asked| awaits(&asked))
    }

    /// Until no summary is awaited, [`LOOK`] at most, or until the app starts.
    async fn waits(core: &Core, cut: impl Fn() -> bool) {
        let end = Instant::now() + LOOK;
        while Instant::now() < end && !cut() && waiting(core) == Some(true) {
            tokio::time::sleep(STEP).await;
        }
    }

    /// The system gave the app a moment off the screen: the computer is looked at, if a summary is awaited. Whether it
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

    /// Says from here on when a summary asked for has come.
    pub(crate) fn follow(app: &AppHandle, core: &Core) {
        let (app, core, mut events) = (app.clone(), core.clone(), core.subscribe());
        tauri::async_runtime::spawn(async move {
            // What the system was last told: it gives the app moments off the screen while a summary is awaited.
            let mut said = None;
            loop {
                let come = come(&core).unwrap_or_else(|e| {
                    tracing::warn!("the summaries asked for could not be looked at: {e:#}");
                    vec![]
                });
                let told = crate::wrist::phone::tells_ready(&app);
                for what in come.into_iter().filter(|_| told) {
                    if let Err(e) = app.phone().notify(&what).await {
                        tracing::warn!("a summary that has come is not announced: {e}");
                    }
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
                        Ok(_) => {}
                        Err(RecvError::Closed) => return,
                    }
                }
            }
        });
    }

    /// The same look with the app closed (Android): the core is opened for the sync only, and closed again. No job runs,
    /// nothing records.
    #[cfg(target_os = "android")]
    mod closed {
        use super::{LOOKING, STARTED, come, waiting, waits};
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
            awaits: bool,
        }

        async fn look(data: &Path, name: &str, machine: &str, language: &str) -> anyhow::Result<Found> {
            crate::start::use_folders(data)?;
            // What the page says when the app runs: without it, the settings that follow the system would answer in French.
            khairan_core::settings::use_system_language(language);
            let db = Db::open_on(&khairan_core::paths::db_path(), DeviceKind::Phone)?;
            let core = Core::new(db, CoreOptions { device: DeviceKind::Phone, ..CoreOptions::default() })?;
            core.set_this_device(Some(name), Some(machine));
            // What was ticked on a widget is written before any exchange with a computer.
            let widgets = crate::widgets::phone::Closed::new(data.join("files/widgets"), &core);
            core.start_sync_only();
            core.device_sync_wake();
            waits(&core, || STARTED.load(Ordering::SeqCst)).await;
            let last = core.clone();
            let _ = tauri::async_runtime::spawn_blocking(move || last.device_sync_sleep(CLOSE)).await;
            // Nothing fails from here on without the core being closed.
            let mut notices = come(&core).unwrap_or_else(|e| {
                tracing::warn!("the summaries asked for could not be looked at: {e:#}");
                vec![]
            });
            if !crate::wrist::tells_ready(data) {
                notices.clear();
            }
            widgets.write(&core);
            let awaits = waiting(&core) != Some(false);
            core.stop_sync_only(CLOSE).await;
            Ok(Found { notices, awaits })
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
        localize(core.settings().lang(), &format!("{e:#}")).into()
    }

    /// « Générer dès que possible ».
    #[tauri::command]
    pub(crate) async fn ask_report(app: AppHandle, meeting: String) -> Result<(), CallError> {
        let core = app.state::<crate::started::Started>().core().await?;
        core.device_sync_ask_report(&meeting).map_err(|e| refused(&core, &e))?;
        // The answer may come when another app is in front.
        let _ = app.phone().notifications(true).await;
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
    use super::ready;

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
