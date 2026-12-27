//! What may be seen of the user's data outside the app of a phone: a widget, the island of a recording, a notification,
//! a wrist. All of it is chosen here, before it leaves the core: anybody who looks at the phone may read it, so nothing
//! confidential is in it, not even its name. The native sides only draw what they are given.

mod answer;
mod wrist;

pub use answer::{Glimpse, glimpse};
pub use wrist::{Answerer, Asked, ForWrist, LastReport, Stands};

use crate::core::Core;
use crate::i18n::tr;
use crate::inbound::text::single_line;
use crate::model::{Meeting, MemoFilter};
use crate::planning::CalendarEvent;
use crate::settings::PrivacySettings;
use anyhow::Result;
use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Most of each kind in a [`Glance`].
const MEETINGS: usize = 60;
const ACTIONS: usize = 20;
const NOTES: i64 = 6;
/// The meetings of the coming days in a [`Glance`].
pub const DAYS: i64 = 7;
/// What a meeting without an end lasts.
const LASTS: SignedDuration = SignedDuration::from_hours(1);
/// Longest text given, in characters: more than any widget shows.
const CHARS: usize = 160;

/// What a meeting is called where a touch opens it ([`Coming::key`]). Never for a confidential one: its id is made from its title.
const MEETING_KEY: &str = "meeting:";

#[must_use]
pub fn meeting_key(id: &str) -> String {
    format!("{MEETING_KEY}{id}")
}

/// The meeting that `key` names, if it names one of this phone.
pub(crate) fn meeting_of(key: &str) -> Option<&str> {
    key.strip_prefix(MEETING_KEY).filter(|id| !id.is_empty())
}

/// The name of a meeting.
#[must_use]
pub fn meeting_title(m: &Meeting, lang: &str) -> String {
    if m.confidential {
        return secret(lang);
    }
    named(m.title.as_deref(), lang)
}

/// The name of an event of the calendar that is not a meeting of Khairan yet. It would be confidential if its title has one
/// of the words the user excluded.
#[must_use]
pub fn event_title(e: &CalendarEvent, privacy: &PrivacySettings, lang: &str) -> String {
    if privacy.title_excluded(&e.title) { secret(lang) } else { named(Some(&e.title), lang) }
}

fn secret(lang: &str) -> String {
    tr(lang, "Réunion confidentielle", "Confidential meeting")
}

fn named(title: Option<&str>, lang: &str) -> String {
    title.map(|t| single_line(t, CHARS)).filter(|t| !t.is_empty()).unwrap_or_else(|| tr(lang, "Réunion", "Meeting"))
}

/// All that the widgets and a wrist are given. No text in it depends on the hour, the day or the time zone: whoever draws it
/// says « in 25 min » or « tomorrow » by the clock of the phone.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Glance {
    /// Not over yet, in order of time.
    pub meetings: Vec<Coming>,
    /// Whether the calendar of the phone may be read: `granted`, `denied` or `unknown`.
    pub calendar: String,
    /// The first ones to do: by due date, then the others as the app lists them.
    pub actions: Vec<ToDo>,
    /// How many are open in all.
    pub open: i64,
    /// How many are due each day, `YYYY-MM-DD`, up to the last day of the meetings.
    pub due: BTreeMap<String, i64>,
    /// The last ones changed.
    pub notes: Vec<LastNote>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Coming {
    /// What a touch opens: a meeting, an event of the calendar, or for a confidential one its hour only, since the id of a
    /// meeting is made from its title.
    pub key: String,
    /// Seconds since 1970.
    pub start: i64,
    pub end: i64,
    pub title: String,
    pub place: Option<String>,
    /// The app of a call, which a computer listens to and a phone cannot.
    pub call: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ToDo {
    pub id: i64,
    pub text: String,
    /// `YYYY-MM-DD`, or the words as they were said.
    pub due: Option<String>,
}

impl ToDo {
    pub(crate) fn new(id: i64, text: &str, due: Option<&str>) -> Self {
        ToDo { id, text: single_line(text, CHARS), due: due.map(|d| single_line(d, CHARS)).filter(|d| !d.is_empty()) }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LastNote {
    pub id: i64,
    /// Its title, or its first line; empty when it has neither, as a photo alone: the day it was made then names it.
    pub title: String,
    pub line: String,
    /// Seconds since 1970.
    pub made: i64,
    /// Seconds since 1970.
    pub at: i64,
}

fn seconds(iso: &str) -> Option<i64> {
    khairan_protocol::parse_rfc3339(iso).map(|at| at.timestamp().as_second())
}

fn host(url: &str) -> Option<&str> {
    url.split_once("://")?.1.split(['/', '?', '#', ':']).next()
}

/// The app of a call, from the link of its event. As `callName` does in the phone's pages.
fn call_of(url: Option<&str>) -> Option<&'static str> {
    const HOSTS: [(&str, &str); 6] = [
        ("teams.microsoft.com", "Teams"),
        ("teams.live.com", "Teams"),
        ("zoom.us", "Zoom"),
        ("meet.google.com", "Google Meet"),
        ("webex.com", "Webex"),
        ("slack.com", "Slack"),
    ];
    let host = host(url?)?.to_lowercase();
    HOSTS.iter().find(|(of, _)| host == *of || host.strip_suffix(of).is_some_and(|sub| sub.ends_with('.'))).map(|(_, app)| *app)
}

fn app_of(call_app: Option<&str>) -> Option<String> {
    let app = call_app.filter(|app| *app != "room")?;
    Some(match app {
        "teams" => "Teams".into(),
        "zoom" => "Zoom".into(),
        "meet" => "Google Meet".into(),
        "webex" => "Webex".into(),
        "slack" => "Slack".into(),
        other => single_line(other, CHARS),
    })
}

/// The meetings planned in Khairan, and what decides which events of the calendar are confidential. Android tells an app that is
/// closed that the calendar changed: this is enough to say what may be seen of it, without opening the data.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Plans {
    lang: String,
    excluded_titles: Vec<String>,
    planned: Vec<Planned>,
    /// The events of the calendar whose meeting has begun in Khairan.
    held: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Planned {
    /// Empty in what an earlier version wrote, as `call` is false there: both are written again when the app runs.
    #[serde(default)]
    id: String,
    /// A computer listens to it.
    #[serde(default)]
    call: bool,
    /// The event of the calendar it was planned from.
    event: Option<String>,
    confidential: bool,
    coming: Coming,
}

impl Plans {
    /// The meetings of the seven days from `now` on, those of the calendar included, each once and in order of time.
    #[must_use]
    pub fn with(&self, events: &[CalendarEvent], now: Timestamp) -> Vec<Coming> {
        let privacy = self.privacy();
        let call = |e: &CalendarEvent| call_of(e.url.as_deref()).map(String::from);
        let mut all = vec![];
        for p in &self.planned {
            let mut c = p.coming.clone();
            if let Some(e) = events.iter().find(|e| p.event.as_ref() == Some(&e.id)) {
                c.end = seconds(&e.end).filter(|end| *end > c.start).unwrap_or(c.end);
                if !p.confidential {
                    c.place = place(e).or(c.place);
                    c.call = c.call.or_else(|| call(e));
                }
            }
            all.push(c);
        }
        for e in events.iter().filter(|e| !e.all_day && !self.has(&e.id)) {
            let (Some(start), Some(end)) = (seconds(&e.start), seconds(&e.end)) else { continue };
            let hidden = privacy.title_excluded(&e.title);
            all.push(Coming {
                key: if hidden { secret_key(start) } else { format!("event:{}", e.id) },
                start,
                end,
                title: event_title(e, &privacy, &self.lang),
                place: place(e).filter(|_| !hidden),
                call: call(e).filter(|_| !hidden),
            });
        }
        let (now, last) = (now.as_second(), now.as_second() + DAYS * 24 * 3600);
        all.retain(|c| c.end > now && c.start < last);
        all.sort_by(|a, b| (a.start, &a.key).cmp(&(b.start, &b.key)));
        all.truncate(MEETINGS);
        all
    }
}

/// A meeting to announce a little before it starts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Announced {
    /// The meeting's, or the event's of the calendar.
    pub id: String,
    /// Seconds since 1970.
    pub start: i64,
    pub title: String,
    pub place: Option<String>,
}

impl Plans {
    /// The language these were written in.
    #[must_use]
    pub fn lang(&self) -> &str {
        &self.lang
    }

    /// The meetings that start in the `days` after `now` and that a phone in the room can listen to: a call is left out, a
    /// computer listens to it. `events`: what the calendar has for those days, `None` when it may not be read. One planned
    /// from an event starts when the event does, and is left out once the calendar no longer has it.
    #[must_use]
    pub fn around(&self, events: Option<&[CalendarEvent]>, now: Timestamp, days: i64) -> Vec<Announced> {
        let privacy = self.privacy();
        let read = events.unwrap_or_default();
        let planned = self.planned.iter().filter(|p| !p.call).filter_map(|p| {
            let event = read.iter().find(|e| p.event.as_ref() == Some(&e.id));
            if p.event.is_some() && event.is_none() && events.is_some() {
                return None;
            }
            Some(Announced {
                id: p.id.clone(),
                start: event.and_then(|e| seconds(&e.start)).unwrap_or(p.coming.start),
                title: p.coming.title.clone(),
                place: event.filter(|_| !p.confidential).and_then(place),
            })
        });
        let others = read.iter().filter(|e| !e.all_day && e.url.is_none() && !self.has(&e.id)).filter_map(|e| {
            Some(Announced {
                id: e.id.clone(),
                start: seconds(&e.start)?,
                title: event_title(e, &privacy, &self.lang),
                place: place(e).filter(|_| !privacy.title_excluded(&e.title)),
            })
        });
        let (from, to) = (now.as_second(), now.as_second() + days * 24 * 3600);
        let mut all: Vec<Announced> = planned.chain(others).filter(|m| m.start > from && m.start < to && !m.id.is_empty()).collect();
        all.sort_by(|a, b| (a.start, &a.id).cmp(&(b.start, &b.id)));
        all
    }

    fn privacy(&self) -> PrivacySettings {
        PrivacySettings { excluded_titles: self.excluded_titles.clone(), ..PrivacySettings::default() }
    }

    /// Whether this event of the calendar has a meeting in Khairan already.
    fn has(&self, event: &str) -> bool {
        self.held.iter().any(|h| h == event) || self.planned.iter().any(|p| p.event.as_deref() == Some(event))
    }
}

fn place(e: &CalendarEvent) -> Option<String> {
    e.location.as_deref().map(|p| single_line(p, CHARS)).filter(|p| !p.is_empty())
}

impl Core {
    /// What the widgets show from `now` on.
    ///
    /// # Errors
    ///
    /// Fails when the database cannot be read.
    pub fn glance(&self, now: Timestamp) -> Result<Glance> {
        let to = now.checked_add(SignedDuration::from_hours(24 * DAYS))?;
        let db = &self.inner.db;
        let (actions, open, due) = db.public_open_actions(ACTIONS, &to.strftime("%Y-%m-%d").to_string())?;
        let notes = db
            .list_memo_summaries(&MemoFilter { public_only: true, limit: Some(NOTES), ..MemoFilter::default() })?
            .into_iter()
            .map(|n| {
                let (title, line) = if n.title.trim().is_empty() { (&n.first_line, &n.excerpt) } else { (&n.title, &n.first_line) };
                LastNote {
                    id: n.id,
                    title: single_line(title, CHARS),
                    line: single_line(line, CHARS),
                    made: seconds(&n.created_at).unwrap_or(0),
                    at: seconds(&n.updated_at).unwrap_or(0),
                }
            })
            .collect();
        let calendar = crate::planning::calendar_permission(&self.inner)?;
        let events = if calendar == "granted" { crate::planning::phone_events(&self.inner, Some(now), Some(to)) } else { vec![] };
        Ok(Glance { meetings: self.plans(now)?.with(&events, now), calendar, actions, open, due, notes })
    }

    /// What the core knows of the meetings to come, for [`Plans::with`].
    ///
    /// # Errors
    ///
    /// Fails when the database cannot be read.
    pub fn plans(&self, now: Timestamp) -> Result<Plans> {
        let (db, settings) = (&self.inner.db, self.inner.settings());
        let closed = db.confidential_project_ids()?;
        let since = now.checked_sub(SignedDuration::from_hours(24))?;
        let mut events = db.events_of_meetings(since)?;
        let mut planned = vec![];
        for mut m in db.planned_meetings_from(since)? {
            m.confidential |= m.project_id.is_some_and(|p| closed.contains(&p));
            let Some(start) = seconds(&m.started_at) else { continue };
            let around = m.call_app.as_deref() == Some("room");
            let coming = Coming {
                key: if m.confidential { secret_key(start) } else { meeting_key(&m.id) },
                start,
                end: start + LASTS.as_secs(),
                title: meeting_title(&m, settings.lang()),
                place: (around && !m.confidential).then(|| tr(settings.lang(), "en salle", "in a room")),
                call: app_of(m.call_app.as_deref()).filter(|_| !m.confidential),
            };
            let call = m.call_app.as_deref().is_some_and(|app| app != "room");
            planned.push(Planned { id: m.id.clone(), call, event: events.remove(&m.id), confidential: m.confidential, coming });
        }
        Ok(Plans {
            lang: settings.lang().into(),
            excluded_titles: settings.privacy.excluded_titles.clone(),
            planned,
            held: events.into_values().collect(),
        })
    }

    /// An action ticked, or no longer, outside the app. Nothing happens for one that was deleted, moved to the trash with its
    /// meeting, or locked since, nor for one that is so already. Returns whether something changed.
    ///
    /// # Errors
    ///
    /// Fails when the database cannot be written.
    pub fn tick_outside(&self, id: i64, done: bool) -> Result<bool> {
        let changed = self.inner.db.tick_public_action(id, done)?;
        if changed {
            // The core has no event for one action: the pages read their lists again.
            self.inner.emit(crate::events::CoreEvent::MeetingsChanged);
        }
        Ok(changed)
    }
}

fn secret_key(start: i64) -> String {
    format!("secret:{start}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::MemoInput;
    use crate::core::{CoreOptions, DeviceKind};
    use crate::db::Db;
    use crate::model::{NewAction, ProjectSettings};

    const NOW: &str = "2026-11-26T14:05:00+01:00";

    fn phone() -> Core {
        Core::new(Db::open_in_memory().unwrap(), CoreOptions { device: DeviceKind::Phone, ..Default::default() }).unwrap()
    }

    fn at(iso: &str) -> Timestamp {
        iso.parse().unwrap()
    }

    fn event(id: &str, title: &str, hours: (&str, &str), location: Option<&str>, url: Option<&str>) -> CalendarEvent {
        CalendarEvent {
            id: id.into(),
            title: title.into(),
            start: format!("2026-11-{}:00+01:00", hours.0),
            end: format!("2026-11-{}:00+01:00", hours.1),
            location: location.map(Into::into),
            url: url.map(Into::into),
            ..CalendarEvent::default()
        }
    }

    #[test]
    fn the_meetings_of_seven_days_are_given_each_once() {
        let core = phone();
        let events = vec![
            event("a", "Atelier Brindille", ("26T14:30", "26T15:30"), Some("Salle Pléiade"), None),
            event("v", "Point client Hublot", ("26T17:00", "26T17:30"), None, Some("https://eu.teams.microsoft.com/l/meet?x=1")),
            event("now", "Déjà commencée", ("26T13:50", "26T14:20"), None, None),
            event("over", "Déjà finie", ("26T09:00", "26T10:00"), None, None),
            event("held", "Déjà enregistrée", ("26T13:50", "26T14:50"), None, None),
            event("far", "Dans huit jours", ("29T09:00", "29T10:00"), None, None),
            CalendarEvent { all_day: true, ..event("day", "Salon", ("27T00:00", "28T00:00"), None, None) },
        ];
        core.set_phone_calendar("granted", events).unwrap();
        core.plan_meeting("Atelier Brindille", "2026-11-26T14:30:00+01:00", Some("a")).unwrap();
        let begun = core.plan_meeting("Déjà commencée ici", "2026-11-26T13:50:00+01:00", Some("held")).unwrap();
        core.db().set_meeting_event(&begun.id, Some("held"), None, None).unwrap();
        core.db().set_meeting_status(&begun.id, "done").unwrap();
        let alone = core.plan_meeting("Revue du stock", "2026-11-27T09:00:00+01:00", None).unwrap();
        let all = core.glance(at(NOW)).unwrap();
        let said: Vec<_> = all.meetings.iter().map(|m| (m.title.as_str(), m.place.as_deref(), m.call.as_deref())).collect();
        assert_eq!(
            said,
            [
                ("Déjà commencée", None, None),
                ("Atelier Brindille", Some("Salle Pléiade"), None),
                ("Point client Hublot", None, Some("Teams")),
                ("Revue du stock", None, None),
                ("Dans huit jours", None, None),
            ]
        );
        assert_eq!((all.meetings[1].start, all.meetings[1].end), (1_795_699_800, 1_795_703_400));
        assert_eq!(all.meetings[2].key, "event:v");
        assert_eq!(all.meetings[3].key, format!("meeting:{}", alone.id));
        let later = core.glance(at("2026-11-26T15:30:00+01:00")).unwrap();
        assert_eq!(later.meetings[0].title, "Point client Hublot", "over at half past three");
        assert_eq!(core.glance(at("2026-11-20T08:00:00+01:00")).unwrap().meetings.len(), 4, "seven days, no more");
        // Read again while the app is closed, from what the plans say.
        let plans: Plans = serde_json::from_str(&serde_json::to_string(&core.plans(at(NOW)).unwrap()).unwrap()).unwrap();
        let moved = [event("a", "Atelier Brindille", ("26T14:30", "26T16:00"), Some("Salle Orme"), None)];
        let read: Vec<_> = plans.with(&moved, at(NOW)).into_iter().map(|m| (m.title, m.place, m.end - m.start)).collect();
        assert_eq!(read, [("Atelier Brindille".into(), Some("Salle Orme".into()), 5400), ("Revue du stock".into(), None, 3600)]);
        core.set_phone_calendar("denied", vec![]).unwrap();
        let without = core.glance(at(NOW)).unwrap();
        assert_eq!((without.calendar.as_str(), without.meetings.len()), ("denied", 2));
    }

    /// What is announced a few minutes before it starts: the meetings a phone in the room can listen to.
    #[test]
    fn the_meetings_around_the_phone_of_fourteen_days_are_announced() {
        let core = phone();
        let mut settings = core.settings();
        settings.privacy.excluded_titles = vec!["salaires".into()];
        core.save_settings(settings).unwrap();
        let events = vec![
            event("a", "Atelier Brindille", ("26T14:30", "26T15:30"), Some("Salle Pléiade"), None),
            event("visio", "Visio", ("26T14:40", "26T15:00"), None, Some("https://example.com/visio")),
            event("pay", "Révision des salaires", ("26T14:45", "26T15:00"), Some("Bureau de Noé"), None),
            event("moved", "Point Hublot", ("30T10:00", "30T11:00"), Some("Salle Orme"), None),
            event("over", "Déjà commencée", ("26T14:00", "26T15:00"), None, None),
            CalendarEvent { all_day: true, ..event("day", "Salon", ("27T00:00", "28T00:00"), None, None) },
            CalendarEvent {
                start: "2026-12-11T09:00:00+01:00".into(),
                end: "2026-12-11T10:00:00+01:00".into(),
                ..event("far", "Dans quinze jours", ("26T00:00", "26T01:00"), None, None)
            },
        ];
        // Planned from the calendar, which moved them or dropped them since; and one of Khairan's own.
        let monday = core.plan_meeting("Point Hublot", "2026-11-27T16:00:00+01:00", Some("moved")).unwrap();
        core.plan_meeting("Annulée", "2026-11-27T17:00:00+01:00", Some("gone")).unwrap();
        let own = core.plan_meeting("Revue du stock", "2026-12-07T09:00:00+01:00", None).unwrap();
        let call = Meeting {
            id: "call".into(),
            title: Some("Daily Cygne".into()),
            started_at: "2026-11-27T09:00:00+01:00".into(),
            call_app: Some("teams".into()),
            ..own.clone()
        };
        core.db().insert_meeting(&call).unwrap();
        let plans = core.plans(at(NOW)).unwrap();
        let said = |events: Option<&[CalendarEvent]>| {
            let all = plans.around(events, at(NOW), 14);
            all.into_iter().map(|m| (m.id, m.start, m.title, m.place)).collect::<Vec<_>>()
        };
        let one = |id: &str, start: &str, title: &str, place: Option<&str>| {
            (id.to_string(), at(start).as_second(), title.to_string(), place.map(String::from))
        };
        assert_eq!(
            said(Some(&events)),
            [
                one("a", "2026-11-26T14:30:00+01:00", "Atelier Brindille", Some("Salle Pléiade")),
                one("pay", "2026-11-26T14:45:00+01:00", "Réunion confidentielle", None),
                one(&monday.id, "2026-11-30T10:00:00+01:00", "Point Hublot", Some("Salle Orme")),
                one(&own.id, "2026-12-07T09:00:00+01:00", "Revue du stock", None),
            ]
        );
        // A calendar that may not be read says nothing of what was planned from it.
        let kept: Vec<_> = said(None).into_iter().map(|m| m.2).collect();
        assert_eq!(kept, ["Point Hublot", "Annulée", "Revue du stock"]);
    }

    #[test]
    fn a_confidential_meeting_keeps_its_name_its_place_and_its_address() {
        let core = phone();
        let mut settings = core.settings();
        settings.privacy.excluded_titles = vec!["salaires".into()];
        core.save_settings(settings).unwrap();
        let closed = core.create_project("Brindille").unwrap().project.id;
        let events = vec![
            event("s", "Révision des salaires", ("26T15:00", "26T16:00"), Some("Bureau de Noé"), Some("https://zoom.us/j/1")),
            event("n", "Entretien de Noé", ("26T16:00", "26T17:00"), Some("Bureau de Noé"), None),
        ];
        core.set_phone_calendar("granted", events).unwrap();
        let locked = core.plan_meeting("Entretien de Noé", "2026-11-26T16:00:00+01:00", Some("n")).unwrap();
        let filed = core.plan_meeting("Offre Brindille", "2026-11-26T18:00:00+01:00", None).unwrap();
        assert_eq!(
            core.glance(at(NOW)).unwrap().meetings.iter().filter(|m| m.title.contains("Noé") || m.title.contains("Brindille")).count(),
            2
        );
        core.set_confidential(&locked.id, true).unwrap();
        let _ = core.db().set_project_settings(closed, &ProjectSettings { confidential: true, ..ProjectSettings::default() }).unwrap();
        core.set_meetings_project(&[filed.id], Some(closed)).unwrap();
        let all = core.glance(at(NOW)).unwrap();
        for m in &all.meetings {
            assert_eq!((m.title.as_str(), &m.place, &m.call), ("Réunion confidentielle", &None, &None), "{m:?}");
            assert_eq!(m.key, format!("secret:{}", m.start));
        }
        assert_eq!(all.meetings.len(), 3);
        let text = serde_json::to_string(&all).unwrap().to_lowercase();
        for word in ["noé", "noe", "brindille", "salaires", "zoom"] {
            assert!(!text.contains(word), "{word}: {text}");
        }
    }

    fn held(core: &Core, title: &str, actions: &[(&str, Option<&str>)]) -> String {
        let planned = core.plan_meeting(title, "2026-11-20T10:00:00+01:00", None).unwrap();
        let m = Meeting { id: format!("{}-held", planned.id), status: "done".into(), ..planned };
        core.db().insert_meeting(&m).unwrap();
        let new: Vec<NewAction> =
            actions.iter().map(|(t, d)| NewAction { text: (*t).into(), due: d.map(Into::into), ..NewAction::default() }).collect();
        core.db().replace_decisions_actions(&m.id, &[], &new).unwrap();
        m.id
    }

    #[test]
    fn the_open_actions_come_by_date_and_none_of_a_confidential_meeting_or_project() {
        let core = phone();
        let first = held(
            &core,
            "Daily CYGNE",
            &[
                ("Sans date", None),
                ("Vendredi, dit-on", Some("vendredi")),
                ("Demain", Some("2026-11-27")),
                ("En retard", Some("2026-11-23")),
            ],
        );
        let second = held(&core, "Entretien de Noé", &[("Parler à Noé", Some("2026-11-22"))]);
        let third = held(&core, "Offre", &[("Chiffrer l’offre", Some("2026-11-21"))]);
        let texts = |core: &Core| core.glance(at(NOW)).unwrap().actions.into_iter().map(|a| a.text).collect::<Vec<_>>();
        assert_eq!(texts(&core), ["Chiffrer l’offre", "Parler à Noé", "En retard", "Demain", "Vendredi, dit-on", "Sans date"]);
        core.set_confidential(&second, true).unwrap();
        assert!(!texts(&core).contains(&"Parler à Noé".to_string()), "locked a second ago");
        let project = core.create_project("Brindille").unwrap().project.id;
        core.set_meetings_project(&[third], Some(project)).unwrap();
        let _ = core.db().set_project_settings(project, &ProjectSettings { confidential: true, ..ProjectSettings::default() }).unwrap();
        let all = core.glance(at(NOW)).unwrap();
        assert_eq!((all.actions.len(), all.open), (4, 4));
        assert_eq!(all.due, BTreeMap::from([("2026-11-23".into(), 1), ("2026-11-27".into(), 1)]));
        core.trash_meeting(&first).unwrap();
        assert_eq!(core.glance(at(NOW)).unwrap().open, 0);
    }

    #[test]
    fn a_tick_from_outside_changes_only_what_may_be_seen_there() {
        let core = phone();
        let held = held(&core, "Daily CYGNE", &[("Prévenir le support", None), ("Ajouter la reprise", None)]);
        let ids: Vec<i64> = core.glance(at(NOW)).unwrap().actions.iter().map(|a| a.id).collect();
        let open = |core: &Core| core.glance(at(NOW)).unwrap().open;
        assert!(core.tick_outside(ids[0], true).unwrap());
        assert_eq!(open(&core), 1);
        assert!(!core.tick_outside(ids[0], true).unwrap(), "done already");
        assert!(core.tick_outside(ids[0], false).unwrap(), "taken back");
        assert!(!core.tick_outside(999, true).unwrap(), "deleted");
        core.set_confidential(&held, true).unwrap();
        assert!(!core.tick_outside(ids[1], true).unwrap(), "locked");
        core.set_confidential(&held, false).unwrap();
        core.trash_meeting(&held).unwrap();
        assert!(!core.tick_outside(ids[1], true).unwrap(), "in the trash");
        core.restore_meeting(&held).unwrap();
        assert_eq!(open(&core), 2);
    }

    #[test]
    fn the_last_notes_are_given_without_the_confidential_ones() {
        let core = phone();
        let write = |title: &str, body: &str, project: Option<i64>| {
            core.create_memo(MemoInput {
                title: Some(title.into()),
                body: Some(body.into()),
                project_id: Some(project),
                ..MemoInput::default()
            })
            .unwrap()
            .id
        };
        let project = core.create_project("Brindille").unwrap().project.id;
        let locked = write("Augmentation de Noé", "Entre nous", None);
        let filed = write("Offre Brindille", "Le prix", Some(project));
        write("", "Prendre des cartes\nLe support", None);
        for i in 0..5 {
            write(&format!("Note {i}"), "Une ligne", None);
        }
        assert_eq!(core.glance(at(NOW)).unwrap().notes.len(), 6);
        core.update_memo(locked, MemoInput { confidential: Some(true), ..MemoInput::default() }).unwrap();
        let _ = core.db().set_project_settings(project, &ProjectSettings { confidential: true, ..ProjectSettings::default() }).unwrap();
        let _ = filed;
        let notes = core.glance(at(NOW)).unwrap().notes;
        assert_eq!(notes.len(), 6);
        let untitled = notes.iter().find(|n| n.title == "Prendre des cartes").unwrap();
        assert_eq!(untitled.line, "Le support");
        assert!((0..60).contains(&(untitled.at - untitled.made + 30)), "{untitled:?}");
        assert!(notes.iter().all(|n| !n.title.contains("Noé") && !n.title.contains("Brindille")), "{notes:?}");
    }
}
