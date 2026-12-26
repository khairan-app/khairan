//! The notification a few minutes before a meeting around the phone, when the user wants one. Touched, it opens
//! « Avant »: it starts nothing. The system keeps the ones of the next two weeks, so that they come with the app closed.

use jiff::Timestamp;
use jiff::tz::TimeZone;
use khairan_core::i18n::tr;
use khairan_core::outside::Plans;
use khairan_phone::Reminder;
use khairan_protocol::CalendarEvent;
use serde::{Deserialize, Serialize};

/// How far ahead: Monday is known on Friday, and a fortnight without the app still tells.
const DAYS: i64 = 14;
/// The soonest ones. An iPhone keeps 64 notifications to come, those of a recording included.
const MOST: usize = 60;

/// What the user chose, in the app's folder.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[cfg_attr(not(mobile), expect(dead_code, reason = "only a phone uses it"))]
pub(crate) struct Choice {
    #[serde(default)]
    pub on: bool,
}

/// `{n}` in a title: the minutes left, known when it shows. `events`: as [`Plans::around`] takes them.
pub(crate) fn reminders(plans: &Plans, events: Option<&[CalendarEvent]>, now: Timestamp, tz: &TimeZone) -> Vec<Reminder> {
    let lang = plans.lang();
    let made = plans.around(events, now, DAYS).into_iter().take(MOST).filter_map(|m| {
        let at = Timestamp::from_second(m.start).ok()?;
        let hour = at.to_zoned_datetime(tz.clone()).strftime(if lang == "en" { "%-I:%M %p" } else { "%H:%M" }).to_string();
        Some(Reminder {
            id: m.id,
            at: at.as_millisecond(),
            title: tr(lang, "{name} dans {n} min", "{name} in {n} min").replace("{name}", &m.title),
            locked: tr(lang, "Réunion dans {n} min", "Meeting in {n} min"),
            body: m.place.map_or_else(|| hour.clone(), |p| format!("{hour}, {p}")),
        })
    });
    made.collect()
}

/// The same for an app that is closed, from what it wrote in `folder` for its widgets. `events`: the phone's calendar, as
/// Android gives it, `None` when it may not be read.
#[cfg(any(target_os = "android", test))]
pub(crate) fn kept(folder: &std::path::Path, events: Option<&str>, now: Timestamp, tz: &TimeZone) -> anyhow::Result<Vec<Reminder>> {
    let events: Option<Vec<CalendarEvent>> = events.map(serde_json::from_str).transpose()?;
    Ok(reminders(&crate::widgets::read_plans(folder)?, events.as_deref(), now, tz))
}

/// Called by `Reminders.kt` when the app is closed.
#[cfg(target_os = "android")]
mod closed {
    use jni::JNIEnv;
    use jni::objects::{JObject, JString};
    use jni::sys::jstring;
    use std::path::Path;

    #[expect(unsafe_code, reason = "the name Android looks for")]
    // SAFETY: no other function of the library has the name of this Kotlin function.
    #[unsafe(no_mangle)]
    extern "system" fn Java_app_khairan_phone_Reminders_read(
        mut env: JNIEnv<'_>,
        _: JObject<'_>,
        folder: JString<'_>,
        events: JString<'_>,
    ) -> jstring {
        let said = |env: &mut JNIEnv<'_>| -> anyhow::Result<jstring> {
            let folder = String::from(env.get_string(&folder)?);
            let events = String::from(env.get_string(&events)?);
            let events = (!events.is_empty()).then_some(events.as_str());
            let all = super::kept(Path::new(&folder), events, jiff::Timestamp::now(), &jiff::tz::TimeZone::system())?;
            Ok(env.new_string(serde_json::to_string(&all)?)?.into_raw())
        };
        // Null: Kotlin keeps the list it has.
        said(&mut env).unwrap_or(std::ptr::null_mut())
    }
}

#[cfg(mobile)]
pub(crate) mod phone {
    use super::{Choice, DAYS, reminders};
    use khairan_core::core::Core;
    use khairan_core::events::CoreEvent;
    use khairan_core::paths;
    use khairan_phone::Reminder;
    use khairan_phone::{Allowed, PhoneExt};
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::time::Duration;
    use tauri::{AppHandle, Manager};
    use tokio::sync::Notify;
    use tokio::sync::broadcast::error::RecvError;

    /// Many changes come together.
    const QUIET: Duration = Duration::from_secs(2);
    /// Longest wait for the first reading of the calendar, without which its meetings would seem gone.
    const READS: Duration = Duration::from_secs(10);

    struct Again {
        notify: Arc<Notify>,
        /// The phone is told one list at a time.
        telling: tokio::sync::Mutex<()>,
    }

    fn file() -> PathBuf {
        paths::db_path().with_file_name("reminders.json")
    }

    fn choice() -> Choice {
        std::fs::read(file()).ok().and_then(|text| serde_json::from_slice(&text).ok()).unwrap_or_default()
    }

    /// Follows the meetings to come from here on.
    pub(crate) fn follow(app: &AppHandle, core: &Core) {
        let again = Arc::new(Notify::new());
        app.manage(Again { notify: again.clone(), telling: tokio::sync::Mutex::default() });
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
            let _ = tokio::time::timeout(READS, again.notified()).await;
            loop {
                set(&app, &core).await;
                again.notified().await;
                tokio::time::sleep(QUIET).await;
            }
        });
    }

    /// Leaves with the system the reminders to come. What it has stays if the meetings cannot be read.
    pub(crate) async fn set(app: &AppHandle, core: &Core) {
        let Some(again) = app.try_state::<Again>() else { return };
        let _one = again.telling.lock().await;
        let on = choice().on;
        let all = if on {
            match to_come(core).await {
                Ok(all) => all,
                Err(e) => return tracing::warn!("the meetings to come are not known: {e:#}"),
            }
        } else {
            vec![]
        };
        let record = khairan_core::i18n::tr(core.settings().lang(), "Enregistrer", "Record");
        if let Err(e) = app.phone().remind(&all, &record, on).await {
            tracing::warn!("no reminder: {e}");
        }
    }

    async fn to_come(core: &Core) -> anyhow::Result<Vec<Reminder>> {
        let upcoming = core.upcoming(DAYS).await?;
        let events: Vec<_> = upcoming.events.into_iter().map(|e| e.event).collect();
        let now = jiff::Timestamp::now();
        let read = (upcoming.calendar == "granted").then_some(events.as_slice());
        Ok(reminders(&core.plans(now)?, read, now, &jiff::tz::TimeZone::system()))
    }

    /// The calendar was read again.
    pub(crate) fn look_again<R: tauri::Runtime>(app: &AppHandle<R>) {
        if let Some(again) = app.try_state::<Again>() {
            again.notify.notify_one();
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
    use khairan_protocol::CalendarEvent;

    fn event(id: &str, name: &str, start: &str, location: Option<&str>) -> CalendarEvent {
        CalendarEvent {
            id: id.into(),
            title: name.into(),
            start: start.into(),
            end: "2026-11-30T18:00:00+01:00".into(),
            location: location.map(Into::into),
            ..CalendarEvent::default()
        }
    }

    const NOW: &str = "2026-11-27T18:00:00+01:00";

    fn said(core: &khairan_core::core::Core, events: &[CalendarEvent]) -> Vec<Reminder> {
        let now = NOW.parse().unwrap();
        reminders(&core.plans(now).unwrap(), Some(events), now, &TimeZone::fixed(jiff::tz::offset(1)))
    }

    #[test]
    fn a_meeting_of_monday_is_known_on_friday_and_says_its_hour_and_its_place() {
        let core = crate::testing::phone();
        let mut settings = core.settings();
        settings.profile.language = "fr".into();
        core.save_settings(settings).unwrap();
        let planned = core.plan_meeting("Entretien de Noé", "2026-11-30T15:00:00+01:00", None).unwrap();
        core.set_confidential(&planned.id, true).unwrap();
        let monday = event("a", "Atelier Brindille", "2026-11-30T09:30:00+01:00", Some("Salle Pléiade"));
        let all = said(&core, std::slice::from_ref(&monday));
        let lines: Vec<_> = all.iter().map(|r| (r.id.as_str(), r.title.as_str(), r.body.as_str(), r.locked.as_str())).collect();
        assert_eq!(
            lines,
            [
                ("a", "Atelier Brindille dans {n} min", "09:30, Salle Pléiade", "Réunion dans {n} min"),
                (planned.id.as_str(), "Réunion confidentielle dans {n} min", "15:00", "Réunion dans {n} min"),
            ]
        );
        assert_eq!(all[0].at, 1_796_027_400_000);
        let mut settings = core.settings();
        settings.profile.language = "en".into();
        core.save_settings(settings).unwrap();
        let english = said(&core, &[monday]);
        assert_eq!((english[0].body.as_str(), english[0].locked.as_str()), ("9:30 AM, Salle Pléiade", "Meeting in {n} min"));
    }

    /// An iPhone keeps 64 notifications to come, those of a recording included.
    #[test]
    fn no_more_than_the_phone_keeps() {
        let core = crate::testing::phone();
        let events: Vec<_> = (0..100)
            .map(|i| event(&format!("e{i}"), "Atelier Brindille", &format!("2026-11-28T{:02}:{:02}:00+01:00", i / 6, i % 6 * 10), None))
            .collect();
        let all = said(&core, &events);
        assert_eq!((all.len(), all[0].id.as_str(), all[59].id.as_str()), (60, "e0", "e59"), "the soonest");
    }

    /// What an app that is closed reads again when Android says that the calendar changed.
    #[test]
    fn an_app_that_is_closed_says_them_from_what_the_widgets_wrote() {
        let core = crate::testing::phone();
        let folder = tempfile::tempdir().unwrap();
        let now = NOW.parse().unwrap();
        crate::widgets::write_plans(folder.path(), &core.plans(now).unwrap()).unwrap();
        let events = [event("a", "Atelier Brindille", "2026-11-30T09:30:00+01:00", None)];
        let json = serde_json::to_string(&events).unwrap();
        let read = kept(folder.path(), Some(&json), now, &TimeZone::fixed(jiff::tz::offset(1))).unwrap();
        assert_eq!(read, said(&core, &events));
        assert!(kept(folder.path(), None, now, &TimeZone::UTC).unwrap().is_empty());
    }
}
