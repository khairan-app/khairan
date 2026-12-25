//! The reports asked for from this phone, « Générer dès que possible »: a linked computer writes them with its own AI,
//! once it has the text. They are remembered here until they are written, and only they are announced.

use khairan_core::i18n::tr;
use khairan_core::model::Meeting;
use khairan_core::outside::meeting_title;
use serde::{Deserialize, Serialize};

/// In the app's folder.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Asked {
    #[serde(default)]
    pub meetings: Vec<String>,
}

/// What is known of a meeting whose report was asked for.
pub(crate) struct Known {
    pub meeting: Meeting,
    /// How many actions its report has, once it is written.
    pub written: Option<usize>,
}

/// A report that has come: the title and the line of its notification.
#[derive(Debug, PartialEq)]
pub(crate) struct Ready {
    pub meeting: String,
    pub title: String,
    pub body: String,
}

impl Asked {
    /// Whether it was not asked for yet.
    pub(crate) fn add(&mut self, id: &str) -> bool {
        let new = !self.meetings.iter().any(|m| m == id);
        if new {
            self.meetings.push(id.into());
        }
        new
    }

    /// Takes out what has come, and what will never come: deleted since, or made confidential, which no AI reads.
    /// What could not be read is looked at again the next time.
    pub(crate) fn come(&mut self, lang: &str, known: impl Fn(&str) -> anyhow::Result<Option<Known>>) -> Vec<Ready> {
        let mut ready = vec![];
        self.meetings.retain(|id| {
            let k = match known(id) {
                Ok(Some(k)) if !k.meeting.confidential => k,
                Ok(_) => return false,
                Err(e) => {
                    tracing::warn!("a report asked for could not be looked at: {e:#}");
                    return true;
                }
            };
            let Some(actions) = k.written else { return true };
            let body = match actions {
                0 => tr(lang, "Le compte rendu est prêt", "The summary is ready"),
                1 => tr(lang, "Le compte rendu est prêt : 1 action", "The summary is ready: 1 action"),
                n => tr(lang, "Le compte rendu est prêt : {n} actions", "The summary is ready: {n} actions").replace("{n}", &n.to_string()),
            };
            ready.push(Ready { meeting: id.clone(), title: meeting_title(&k.meeting, lang), body });
            false
        });
        ready
    }
}

#[cfg(mobile)]
pub(crate) mod phone {
    use super::{Asked, Known};
    use khairan_core::core::Core;
    use khairan_core::events::CoreEvent;
    use khairan_core::i18n::tr;
    use khairan_core::paths;
    use khairan_phone::PhoneExt;
    use std::path::PathBuf;
    use std::sync::{Mutex, PoisonError};
    use tauri::{AppHandle, Manager, State};
    use tokio::sync::broadcast::error::RecvError;

    #[derive(Default)]
    pub(crate) struct Kept(Mutex<Asked>);

    impl Kept {
        /// Changes what is asked for, and writes it.
        fn change<T>(&self, how: impl FnOnce(&mut Asked) -> T) -> std::io::Result<T> {
            let mut asked = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            let before = asked.clone();
            let answer = how(&mut asked);
            if *asked != before {
                std::fs::write(file(), serde_json::to_vec(&*asked)?)?;
            }
            Ok(answer)
        }
    }

    fn file() -> PathBuf {
        paths::db_path().with_file_name("asked-reports.json")
    }

    fn known(core: &Core, id: &str) -> anyhow::Result<Option<Known>> {
        let Some(meeting) = core.db().get_meeting(id)? else { return Ok(None) };
        let written = core.db().get_report(id)?.map(|_| core.db().actions(id)).transpose()?.map(|a| a.len());
        Ok(Some(Known { meeting, written }))
    }

    /// Remembers what was asked for from here on, and says when it has come.
    pub(crate) fn follow(app: &AppHandle, core: &Core) {
        let kept = std::fs::read(file()).ok().and_then(|text| serde_json::from_slice(&text).ok()).unwrap_or_default();
        *app.state::<Kept>().0.lock().unwrap_or_else(PoisonError::into_inner) = kept;
        let (app, core, mut events) = (app.clone(), core.clone(), core.subscribe());
        tauri::async_runtime::spawn(async move {
            loop {
                let come = app.state::<Kept>().change(|asked| asked.come(core.settings().lang(), |id| known(&core, id)));
                let told = crate::wrist::phone::tells_ready(&app);
                for r in come.unwrap_or_default().into_iter().filter(|_| told) {
                    if let Err(e) = app.phone().notify(&r.title, &r.body, &r.meeting).await {
                        tracing::warn!("a report that has come is not announced: {e}");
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

    /// « Générer dès que possible ». What carries the request to a computer goes here: for now it is only remembered.
    #[tauri::command]
    pub(crate) async fn ask_report(app: AppHandle, kept: State<'_, Kept>, meeting: String) -> Result<(), String> {
        let core = app.state::<crate::started::Started>().core().await?;
        let lang = core.settings().lang();
        let m = core.db().get_meeting(&meeting).map_err(|e| e.to_string())?;
        if m.is_none_or(|m| m.confidential) {
            return Err(tr(
                lang,
                "Cette réunion n’a pas de compte rendu : aucune IA ne la lit.",
                "This meeting has no summary: no AI reads it.",
            ));
        }
        kept.change(|asked| asked.add(&meeting)).map_err(|e| e.to_string())?;
        // Its answer comes when Khairan may be closed.
        let _ = app.phone().notifications(true).await;
        Ok(())
    }

    /// The meetings whose report was asked for, and is not there yet.
    #[tauri::command]
    pub(crate) async fn asked_reports(app: AppHandle, kept: State<'_, Kept>) -> Result<Vec<String>, String> {
        app.state::<crate::started::Started>().core().await?;
        Ok(kept.0.lock().unwrap_or_else(PoisonError::into_inner).meetings.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meeting(id: &str, confidential: bool) -> Meeting {
        serde_json::from_value(serde_json::json!({
            "id": id, "title": "Atelier Brindille", "started_at": "2026-11-26T14:30:00+01:00", "status": "done", "confidential": confidential,
        }))
        .unwrap()
    }

    #[test]
    fn a_report_asked_for_is_told_once_and_a_meeting_made_confidential_is_forgotten() {
        let mut asked = Asked::default();
        assert!(asked.add("a") && asked.add("b") && asked.add("c") && asked.add("gone"));
        assert!(!asked.add("a"), "a second tap asks nothing more");
        let known = |written: Option<usize>| {
            move |id: &str| {
                let there = Known { meeting: meeting(id, id == "c"), written: written.filter(|_| id != "b") };
                Ok((id != "gone").then_some(there))
            }
        };
        assert_eq!(asked.come("fr", |_| Err(anyhow::anyhow!("the database is busy"))), []);
        assert_eq!(asked.meetings, ["a", "b", "c", "gone"], "looked at again later");
        assert_eq!(asked.come("fr", known(None)), []);
        assert_eq!(asked.meetings, ["a", "b"], "a confidential one and a deleted one are not waited for");
        let ready = Ready { meeting: "a".into(), title: "Atelier Brindille".into(), body: "Le compte rendu est prêt : 2 actions".into() };
        assert_eq!(asked.come("fr", known(Some(2))), [ready]);
        assert_eq!(asked.come("fr", known(Some(2))), [], "once");
        assert_eq!(asked.meetings, ["b"]);
    }
}
