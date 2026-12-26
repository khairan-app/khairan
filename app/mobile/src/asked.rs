//! The summaries asked for from this phone, « Générer dès que possible »: a linked computer writes them with its own AI,
//! once it has the text. The core carries the request and the answer with the rest of the sync; here, the summary that has
//! come is announced, and only one that was asked for from this phone.

use khairan_core::i18n::tr;
use khairan_core::model::Meeting;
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

#[cfg(mobile)]
pub(crate) mod phone {
    use super::notice;
    use crate::commands::CallError;
    use khairan_core::core::Core;
    use khairan_core::events::CoreEvent;
    use khairan_core::i18n_messages::localize;
    use khairan_core::model::AskedReport;
    use khairan_phone::{Notice, PhoneExt};
    use tauri::{AppHandle, Manager};
    use tokio::sync::broadcast::error::RecvError;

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
