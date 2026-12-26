//! The notification a few minutes before a meeting around the phone, when the user wants one. Touched, it opens
//! « Avant »: it starts nothing.

use jiff::Timestamp;
use jiff::tz::TimeZone;
use khairan_core::i18n::tr;
use khairan_core::model::Meeting;
use khairan_core::outside::{event_title, meeting_title};
use khairan_core::planning::Upcoming;
use khairan_core::settings::PrivacySettings;
use khairan_phone::Reminder;
use serde::{Deserialize, Serialize};

/// The next ones: they are chosen again each time the app is opened.
const MOST: usize = 20;

/// What the user chose, in the app's folder.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[cfg_attr(not(mobile), expect(dead_code, reason = "only a phone uses it"))]
pub(crate) struct Choice {
    #[serde(default)]
    pub on: bool,
}

/// `{n}` in a title: the minutes left, known when it shows. A call is left out: a computer listens to it.
pub(crate) fn reminders(all: &Upcoming, now: Timestamp, privacy: &PrivacySettings, lang: &str, tz: &TimeZone) -> Vec<Reminder> {
    let made = |id: &str, name: &str, start: &str, place: Option<&str>| {
        let at: Timestamp = start.parse().ok().filter(|at| *at > now)?;
        let hour = at.to_zoned_datetime(tz.clone()).strftime(if lang == "en" { "%-I:%M %p" } else { "%H:%M" }).to_string();
        Some(Reminder {
            locked: tr(lang, "Réunion dans {n} min", "Meeting in {n} min"),
            id: id.into(),
            at: at.as_millisecond(),
            title: tr(lang, "{name} dans {n} min", "{name} in {n} min").replace("{name}", name),
            body: place.map_or_else(|| hour.clone(), |p| format!("{hour}, {p}")),
        })
    };
    let around = |m: &&Meeting| m.call_app.as_deref().is_none_or(|app| app == "room");
    let place = |m: &Meeting| {
        let e = all.events.iter().find(|e| e.meeting_id.as_deref() == Some(&m.id))?;
        e.event.location.as_deref().filter(|_| !m.confidential)
    };
    let planned = all.planned.iter().filter(around).filter_map(|m| made(&m.id, &meeting_title(m, lang), &m.started_at, place(m)));
    let read = all.events.iter().filter(|e| e.meeting_id.is_none() && !e.event.all_day && e.event.url.is_none());
    let events = read.filter_map(|e| {
        let place = e.event.location.as_deref().filter(|_| !privacy.title_excluded(&e.event.title));
        made(&e.event.id, &event_title(&e.event, privacy, lang), &e.event.start, place)
    });
    let mut all: Vec<Reminder> = planned.chain(events).collect();
    all.sort_by_key(|r| r.at);
    all.truncate(MOST);
    all
}

#[cfg(mobile)]
pub(crate) mod phone {
    use super::{Choice, reminders};
    use khairan_core::core::Core;
    use khairan_core::events::CoreEvent;
    use khairan_core::paths;
    use khairan_phone::{Allowed, PhoneExt};
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::time::Duration;
    use tauri::{AppHandle, Manager};
    use tokio::sync::Notify;
    use tokio::sync::broadcast::error::RecvError;

    /// Many changes come together.
    const QUIET: Duration = Duration::from_secs(2);

    struct Again(Arc<Notify>);

    fn file() -> PathBuf {
        paths::db_path().with_file_name("reminders.json")
    }

    fn choice() -> Choice {
        std::fs::read(file()).ok().and_then(|text| serde_json::from_slice(&text).ok()).unwrap_or_default()
    }

    /// Follows the meetings to come from here on.
    pub(crate) fn follow(app: &AppHandle, core: &Core) {
        let again = Arc::new(Notify::new());
        app.manage(Again(again.clone()));
        let (mut events, changed) = (core.subscribe(), again.clone());
        tauri::async_runtime::spawn(async move {
            loop {
                match events.recv().await {
                    Ok(CoreEvent::MeetingsChanged | CoreEvent::SettingsChanged(_)) | Err(RecvError::Lagged(_)) => changed.notify_one(),
                    Ok(_) => {}
                    Err(RecvError::Closed) => break,
                }
            }
        });
        let (app, core) = (app.clone(), core.clone());
        tauri::async_runtime::spawn(async move {
            loop {
                let all = if choice().on {
                    match core.upcoming(2).await {
                        Ok(all) => {
                            let s = core.settings();
                            reminders(&all, jiff::Timestamp::now(), &s.privacy, s.lang(), &jiff::tz::TimeZone::system())
                        }
                        Err(e) => {
                            tracing::warn!("the meetings to come are not known: {e:#}");
                            vec![]
                        }
                    }
                } else {
                    vec![]
                };
                if let Err(e) = app.phone().remind(&all, &khairan_core::i18n::tr(core.settings().lang(), "Enregistrer", "Record")).await {
                    tracing::warn!("no reminder: {e}");
                }
                again.notified().await;
                tokio::time::sleep(QUIET).await;
            }
        });
    }

    /// The calendar was read again.
    pub(crate) fn look_again<R: tauri::Runtime>(app: &AppHandle<R>) {
        if let Some(again) = app.try_state::<Again>() {
            again.0.notify_one();
        }
    }

    #[tauri::command]
    pub(crate) async fn reminders_on() -> bool {
        choice().on
    }

    /// Asks for the right to send notifications as the user turns them on. The answer: whether they are on.
    #[tauri::command]
    pub(crate) async fn set_reminders(app: AppHandle, on: bool) -> Result<bool, String> {
        let on = on && app.phone().notifications(true).await.map_err(|e| e.to_string())? == Allowed::Granted;
        let text = serde_json::to_vec(&Choice { on }).map_err(|e| e.to_string())?;
        std::fs::write(file(), text).map_err(|e| e.to_string())?;
        look_again(&app);
        Ok(on)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use khairan_core::planning::UpcomingEvent;
    use khairan_protocol::CalendarEvent;

    fn event(id: &str, name: &str, start: &str, location: Option<&str>, url: Option<&str>) -> UpcomingEvent {
        let event = CalendarEvent {
            id: id.into(),
            title: name.into(),
            start: start.into(),
            end: "2026-11-26T18:00:00+01:00".into(),
            location: location.map(Into::into),
            url: url.map(Into::into),
            ..CalendarEvent::default()
        };
        UpcomingEvent { event, meeting_id: None }
    }

    #[test]
    fn only_the_meetings_around_the_phone_are_announced_and_a_confidential_one_without_its_name() {
        let core = crate::testing::phone();
        let mut planned = vec![
            core.plan_meeting("Point Hublot", "2026-11-26T16:00:00+01:00", None).unwrap(),
            core.plan_meeting("Entretien de Noé", "2026-11-26T15:00:00+01:00", None).unwrap(),
            core.plan_meeting("Daily CYGNE", "2026-11-26T17:00:00+01:00", None).unwrap(),
            core.plan_meeting("Déjà passée", "2026-11-26T09:00:00+01:00", None).unwrap(),
        ];
        planned[1].confidential = true;
        planned[2].call_app = Some("teams".into());
        let secret = UpcomingEvent {
            meeting_id: Some(planned[1].id.clone()),
            ..event("s", "Entretien de Noé", "2026-11-26T15:00:00+01:00", Some("Bureau de Noé"), None)
        };
        let events = vec![
            event("a", "Atelier Brindille", "2026-11-26T14:30:00+01:00", Some("Salle Pléiade"), None),
            event("v", "Visio", "2026-11-26T14:40:00+01:00", None, Some("https://example.com/visio")),
            secret,
            event("e", "Révision des salaires", "2026-11-26T14:45:00+01:00", Some("Bureau de Noé"), None),
        ];
        let privacy = PrivacySettings { excluded_titles: vec!["salaires".into()], ..PrivacySettings::default() };
        let all = Upcoming { planned, with_notes: vec![], events, calendar: "granted".into() };
        let now = "2026-11-26T14:00:00+01:00".parse().unwrap();
        let tz = TimeZone::fixed(jiff::tz::offset(1));
        let told: Vec<(String, String)> = reminders(&all, now, &privacy, "fr", &tz).into_iter().map(|r| (r.title, r.body)).collect();
        let line = |t: &str, b: &str| (t.to_string(), b.to_string());
        assert_eq!(
            told,
            [
                line("Atelier Brindille dans {n} min", "14:30, Salle Pléiade"),
                line("Réunion confidentielle dans {n} min", "14:45"),
                line("Réunion confidentielle dans {n} min", "15:00"),
                line("Point Hublot dans {n} min", "16:00"),
            ]
        );
        assert_eq!(reminders(&all, now, &privacy, "en", &tz)[0].body, "2:30 PM, Salle Pléiade");
        // Neither the name nor the place on a locked screen.
        let locked =
            |lang| reminders(&all, now, &privacy, lang, &tz).into_iter().map(|r| r.locked).collect::<std::collections::BTreeSet<_>>();
        assert_eq!(locked("fr"), ["Réunion dans {n} min".to_string()].into());
        assert_eq!(locked("en"), ["Meeting in {n} min".to_string()].into());
    }
}
