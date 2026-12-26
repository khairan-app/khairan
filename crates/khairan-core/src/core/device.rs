//! What the core runs on. A phone reads and writes the same data as a computer, and does less with
//! it: everything it does not do is said here, and nowhere else.

use crate::i18n_messages::{localize, localize_on_a_phone};
use crate::model::JobKind;
use anyhow::{Result, bail};

/// The kind of device the app embeds the core on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum DeviceKind {
    /// Does everything.
    #[default]
    Computer,
    /// Starts no agent and no program, queues no job but the text and the speakers of the meetings it
    /// records, checks no update (its store does) and follows no folder of notes.
    Phone,
}

/// Message of what a phone refuses, translated by `i18n_messages`.
const NOT_ON_A_PHONE: &str = "indisponible sur un téléphone";

impl DeviceKind {
    /// Agents write summaries and answer questions.
    pub(crate) const fn has_agents(self) -> bool {
        matches!(self, DeviceKind::Computer)
    }

    /// The only jobs that enter the queue here; `None`: all of them.
    pub(crate) const fn only_jobs(self) -> Option<&'static [JobKind]> {
        match self {
            DeviceKind::Computer => None,
            DeviceKind::Phone => Some(&[JobKind::Diarize]),
        }
    }

    pub(crate) const fn checks_updates(self) -> bool {
        matches!(self, DeviceKind::Computer)
    }

    /// Notes linked to a folder of Markdown files are kept in step with it.
    pub(crate) const fn follows_folders(self) -> bool {
        matches!(self, DeviceKind::Computer)
    }

    /// Copies of the database are made every day and before a migration. Nothing on a phone could restore them.
    pub(crate) const fn keeps_copies(self) -> bool {
        matches!(self, DeviceKind::Computer)
    }

    /// Voices are remembered to propose a name (D-027).
    pub(crate) const fn remembers_voices(self) -> bool {
        matches!(self, DeviceKind::Computer)
    }

    /// The type this device gives itself to the user's other devices.
    pub(crate) const fn sync_kind(self) -> &'static str {
        match self {
            DeviceKind::Computer => "computer",
            DeviceKind::Phone => "phone",
        }
    }

    /// A message of the core, in the language `lang` and in the words of this device.
    pub(crate) fn says(self, lang: &str, message: &str) -> String {
        match self {
            DeviceKind::Computer => localize(lang, message),
            DeviceKind::Phone => localize_on_a_phone(lang, message),
        }
    }

    pub(crate) fn require_agents(self) -> Result<()> {
        if self.has_agents() { Ok(()) } else { bail!(NOT_ON_A_PHONE) }
    }

    pub(crate) fn require_voices(self) -> Result<()> {
        if self.remembers_voices() { Ok(()) } else { bail!(NOT_ON_A_PHONE) }
    }

    pub(crate) fn require_updates(self) -> Result<()> {
        if self.checks_updates() { Ok(()) } else { bail!(NOT_ON_A_PHONE) }
    }
}

#[cfg(test)]
mod tests {
    use super::DeviceKind;
    use crate::core::{Core, CoreOptions};
    use crate::model::{JobKind, Tier};
    use crate::planning::CalendarEvent;

    fn core_on(device: DeviceKind) -> Core {
        let core = Core::new(crate::Db::open_in_memory().unwrap(), CoreOptions { device, ..Default::default() }).unwrap();
        let mut s = core.settings();
        s.profile.language = "fr".into();
        core.save_settings(s).unwrap();
        core
    }

    fn jobs(core: &Core) -> i64 {
        core.db().with(|c| c.query_row("SELECT count(*) FROM jobs", [], |r| r.get(0))).unwrap()
    }

    #[test]
    fn only_the_text_of_a_recording_enters_the_queue_of_a_phone() {
        for (device, queued) in [(DeviceKind::Computer, 4), (DeviceKind::Phone, 1)] {
            let core = core_on(device);
            let memo = core.create_memo(crate::core::MemoInput { body: Some("Plan".into()), ..Default::default() }).unwrap();
            core.db().enqueue_job(JobKind::Export, None, &serde_json::json!({})).unwrap();
            core.db().enqueue_memo_job(JobKind::RewriteMemo, memo.id, &serde_json::json!({})).unwrap();
            core.db().enqueue_job_at(JobKind::Report, None, &serde_json::json!({}), None).unwrap();
            core.db().enqueue_job(JobKind::Diarize, None, &serde_json::json!({})).unwrap();
            assert_eq!(jobs(&core), queued, "{device:?}");
        }
    }

    #[test]
    fn a_phone_has_no_agent_and_refuses_a_question() {
        let core = core_on(DeviceKind::Phone);
        let c = core.agent_capabilities();
        assert!(!c.agent_features && !c.local_summary && !c.confidential_summary && !c.local_ready && !c.local_only);
        assert!(core.inner.adapter().is_err());
        assert!(core.inner.adapter_in(&core.settings(), Tier::Summary).is_err());
        assert!(core.inner.require_agent_features().is_err());
        assert!(core_on(DeviceKind::Computer).agent_capabilities().agent_features);
    }

    #[tokio::test]
    async fn a_phone_checks_no_update() {
        let core = core_on(DeviceKind::Phone);
        assert_eq!(core.check_update().await.unwrap_err().to_string(), "indisponible sur un téléphone");
        assert_eq!(core.update_status(), Default::default(), "nothing was looked for on this phone");
    }

    #[test]
    fn a_device_says_what_it_is_to_the_others() {
        assert_eq!((DeviceKind::Computer.sync_kind(), DeviceKind::Phone.sync_kind()), ("computer", "phone"));
    }

    fn event(id: &str, from_minutes: i64, to_minutes: i64) -> CalendarEvent {
        let at = |m: i64| khairan_protocol::iso8601(&(jiff::ZonedDateTime::now() + jiff::SignedDuration::from_mins(m)));
        CalendarEvent {
            id: id.into(),
            title: "Point Cygne".into(),
            start: at(from_minutes),
            end: at(to_minutes),
            all_day: false,
            location: None,
            url: None,
            notes: None,
            calendar: None,
            attendees: vec![],
            series: None,
        }
    }

    #[tokio::test]
    async fn the_calendar_of_a_phone_comes_from_the_app() {
        let core = core_on(DeviceKind::Phone);
        assert_eq!(core.upcoming(1).await.unwrap().calendar, "unknown");

        let events = vec![event("a", 30, 60), event("backwards", 60, 30), event("over", -90, -30), event("later", 3_000, 3_030)];
        core.set_phone_calendar("granted", events).unwrap();
        let up = core.upcoming(1).await.unwrap();
        assert_eq!(up.calendar, "granted");
        assert_eq!(up.events.iter().map(|e| e.event.id.as_str()).collect::<Vec<_>>(), ["a"]);

        core.set_phone_calendar("denied", vec![event("a", 30, 60)]).unwrap();
        let up = core.upcoming(1).await.unwrap();
        assert_eq!((up.calendar.as_str(), up.events.len()), ("denied", 0));

        assert!(core.set_phone_calendar("maybe", vec![]).is_err());
        assert!(core_on(DeviceKind::Computer).set_phone_calendar("granted", vec![]).is_err());
    }
}
