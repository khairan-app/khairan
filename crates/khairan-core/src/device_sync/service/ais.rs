//! Which AIs read what the user asks of this computer from another device, a summary or a question, and whose they are. Their
//! phone names them before the first one reads a meeting (`docs/contracts.md` §10, The AIs of a computer).

use super::Service;
use crate::agents;
use crate::core::Inner;
use crate::db::ProjectReading;
use crate::local_model;
use crate::model::{CorrelationMode, DeviceSyncAi, DeviceSyncAis, Tier};
use anyhow::Result;

/// The agent `id`, as it is named to the user. `None`: the local AI, whose reading stays on this computer, or one that does not run.
fn named(id: &str) -> Option<DeviceSyncAi> {
    let agent = agents::adapter_for(id, "").filter(|_| id != local_model::AGENT_ID)?;
    // A command of the user's own has no name to tell.
    let name = (id != "custom").then(|| agent.display_name().to_string());
    Some(DeviceSyncAi { name, company: agent.company().map(str::to_string) })
}

/// Each is named once.
fn add(all: &mut Vec<DeviceSyncAi>, id: &str) {
    all.extend(named(id).filter(|ai| !all.contains(ai)));
}

impl Inner {
    /// The AIs that would read a meeting now, whatever its project: nobody knows yet which one is asked about.
    pub(super) fn ais(&self) -> Result<DeviceSyncAis> {
        let s = self.settings();
        let mut ais = DeviceSyncAis::default();
        // A meeting in no project goes by the settings alone.
        for project in std::iter::once(ProjectReading::default()).chain(self.db.project_readings()?) {
            let agent = project.agent.as_ref().map_or_else(|| s.agent.clone(), |own| self.settings_with_agent(Some(own.clone())).agent);
            let (summary, search) = (agent.agent_for(Tier::Summary), agent.agent_for(Tier::Search));
            add(&mut ais.report, &summary);
            // The local AI is the main one: it answers no question, and nothing follows its summaries.
            if s.agent.local_only() {
                continue;
            }
            add(&mut ais.question, &search);
            // Asked of the database only when it changes something.
            if named(&search).is_some_and(|ai| !ais.report.contains(&ai)) && self.is_read_after(s.correlation.mode, &project, &summary)? {
                add(&mut ais.report, &search);
            }
        }
        // It takes the place of one that is out of quota; a command of the user's own never does (`quota::usable_agent`).
        let backup = s.agent.quota_backup.trim();
        if !ais.report.is_empty() && backup != "custom" {
            add(&mut ais.report, backup);
        }
        Ok(ais)
    }

    /// Whether the AI of the searches reads a meeting of `project` once its summary is written, by itself: to check it with the code
    /// (`correlate::should_auto`), or for the status of the project, that the local AI never writes (`project_status::run`).
    fn is_read_after(&self, mode: CorrelationMode, project: &ProjectReading, summary: &str) -> Result<bool> {
        let is_checked = match project.correlation.unwrap_or(mode) {
            _ if mode == CorrelationMode::Off => false,
            CorrelationMode::Auto => true,
            // Each meeting may have its own choice, unless its project makes one.
            _ => project.correlation.is_none() && self.db.checks_a_meeting(project.id)?,
        };
        Ok(is_checked || (project.has_status && summary == local_model::AGENT_ID))
    }
}

impl Service {
    /// Has the other devices told which AIs read what they ask of this computer, when these are not the last ones they were told of.
    /// Whether they are not.
    pub(super) fn say_the_ais(&self, inner: &Inner) -> Result<bool> {
        if !self.is_open() || !inner.device.has_agents() {
            return Ok(false);
        }
        let ais = inner.ais()?;
        if self.now().ais.as_ref() == Some(&ais) {
            return Ok(false);
        }
        let changed = inner.db.sync_say_ais(&ais)?;
        self.now().ais = Some(ais);
        Ok(changed)
    }
}
