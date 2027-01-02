//! The recall before a planned meeting (#1722), whether it has a project or not: the brief of its
//! project, or else what the previous meeting of its calendar series (without a series: with the
//! same invited people) left. No AI call; nothing from a confidential meeting.

use super::Core;
use super::people::{is_speaker_label, name_key};
use crate::model::{BriefMeeting, ProjectBrief};
use crate::planning::participants_from_event;
use anyhow::{Context, Result, bail};
use khairan_protocol::CalendarEvent;
use std::collections::{BTreeSet, HashMap};

/// The meeting being prepared.
struct Prepared {
    /// None for a calendar event not yet prepared.
    meeting_id: Option<String>,
    started_at: String,
    project_id: Option<i64>,
    series: Option<String>,
    invited: Vec<String>,
}

impl Core {
    /// What to recall before the planned meeting `meeting_id`, or before the calendar event
    /// `event_id` (that of its planned meeting once there is one). Empty when there is nothing to
    /// go by. The open actions are those of every earlier meeting of the series, or with the same
    /// people, so that none is lost when a week goes by without it being done.
    ///
    /// # Errors
    ///
    /// Fails when neither is given or the meeting is unknown.
    pub fn meeting_brief(&self, meeting_id: Option<&str>, event_id: Option<&str>) -> Result<ProjectBrief> {
        let db = &self.inner.db;
        let meeting_id = match (meeting_id, event_id) {
            (Some(id), _) => Some(id.to_string()),
            (None, Some(event)) => db.meeting_for_event(event)?,
            (None, None) => bail!("réunion introuvable"),
        };
        let prepared = match meeting_id {
            Some(id) => {
                let m = db.get_meeting(&id)?.context("réunion introuvable")?;
                let event = db.meeting_event_id(&id)?;
                Prepared {
                    series: db.meeting_series(&id)?.map(|(series, _)| series),
                    invited: self.invited_to(&id, event.as_deref())?,
                    meeting_id: Some(id),
                    started_at: m.started_at,
                    project_id: m.project_id,
                }
            }
            None => {
                let Some(event) = event_id.and_then(|id| self.cached_event(id)) else {
                    return Ok(ProjectBrief::default());
                };
                // As `join_series_project` will once it is planned.
                let project_id = match &event.series {
                    Some(series) => db.series_project(series)?,
                    None => None,
                };
                let project_id = match project_id {
                    Some(id) => db.get_project(id)?.filter(|p| !p.archived).map(|p| p.id),
                    None => None,
                };
                Prepared {
                    meeting_id: None,
                    started_at: event.start.clone(),
                    project_id,
                    // Nobody who still comes: nobody to go by, as once it is planned.
                    invited: if names(&event).is_empty() { vec![] } else { everybody_invited(&event) },
                    series: event.series,
                }
            }
        };
        match prepared.project_id {
            Some(id) => self.brief_of_project(id, &prepared.started_at, prepared.meeting_id.as_deref()),
            None => self.brief_of_earlier(&prepared),
        }
    }

    fn cached_event(&self, id: &str) -> Option<CalendarEvent> {
        let cached = self.inner.calendar_cache.lock().unwrap_or_else(|e| e.into_inner());
        cached.iter().find(|e| e.id == id).cloned()
    }

    /// Who the planned meeting is with: the participants it has, as corrected by hand, and those of
    /// its calendar event who declined, whom it was never given. Nobody when it has none left.
    fn invited_to(&self, meeting_id: &str, event_id: Option<&str>) -> Result<Vec<String>> {
        let mut invited: Vec<String> = self.inner.db.participants(meeting_id)?.into_iter().map(|p| p.name).collect();
        if !invited.is_empty()
            && let Some(event) = event_id.and_then(|id| self.cached_event(id))
        {
            let coming = names(&event);
            invited.extend(everybody_invited(&event).into_iter().filter(|n| !coming.contains(n)));
        }
        Ok(invited)
    }

    fn brief_of_earlier(&self, prepared: &Prepared) -> Result<ProjectBrief> {
        let db = &self.inner.db;
        let (before, exclude) = (prepared.started_at.as_str(), prepared.meeting_id.as_deref());
        let earlier = match &prepared.series {
            Some(series) => db.earlier_of_series(series, before, exclude)?,
            None => self.earlier_with(&prepared.invited, before, exclude)?,
        };
        let ids: Vec<String> = earlier.iter().map(|m| m.id.clone()).collect();
        let Some(last) = earlier.into_iter().next() else { return Ok(ProjectBrief::default()) };
        let mut brief =
            ProjectBrief { actions: db.open_actions_of_meetings(&ids)?, same_invitees: prepared.series.is_none(), ..Default::default() };
        db.add_said_done(&mut brief.actions)?;
        self.add_last_meeting(&mut brief, last)?;
        Ok(brief)
    }

    /// The meetings held before `before` whose invited people are exactly `invited`, latest first.
    /// A person is who their page says: the same name once normalized, spellings merged by hand.
    fn earlier_with(&self, invited: &[String], before: &str, exclude: Option<&str>) -> Result<Vec<BriefMeeting>> {
        let merges = self.inner.db.person_merges()?;
        let people = |names: &[String]| -> BTreeSet<String> {
            names
                .iter()
                .filter(|n| !is_speaker_label(n.trim()))
                .map(|n| name_key(n))
                .filter(|k| !k.is_empty())
                .map(|k| merges.get(&k).cloned().unwrap_or(k))
                .collect()
        };
        let wanted = people(invited);
        if wanted.is_empty() {
            return Ok(vec![]);
        }
        let mut names: HashMap<String, Vec<String>> = HashMap::new();
        let mut meetings = vec![];
        for (meeting, name) in self.inner.db.earlier_invitations(before, exclude)? {
            names
                .entry(meeting.id.clone())
                .or_insert_with(|| {
                    meetings.push(meeting);
                    vec![]
                })
                .push(name);
        }
        meetings.retain(|m| names.get(&m.id).is_some_and(|n| people(n) == wanted));
        Ok(meetings)
    }
}

/// The names a meeting planned from `event` gets: neither the user nor who declined.
fn names(event: &CalendarEvent) -> Vec<String> {
    participants_from_event(event).into_iter().map(|p| p.name).collect()
}

/// The names of everybody `event` invites but the user, those who declined included.
fn everybody_invited(event: &CalendarEvent) -> Vec<String> {
    let mut event = event.clone();
    for a in event.attendees.iter_mut().filter(|a| a.status == "declined") {
        a.status.clear();
    }
    names(&event)
}
