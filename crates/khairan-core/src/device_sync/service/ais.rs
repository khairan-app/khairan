//! Which AIs read what the user asks of this computer from another device, a summary or a question, and whose they are. Their
//! phone names them before the first one reads a meeting (`docs/contracts.md` §10, The AIs of a computer).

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::Core;
    use crate::db::Db;
    use crate::db::device_sync::meeting_testing::meeting;
    use crate::model::ProjectSettings;
    use crate::settings::{Settings, TierChoice, TierChoices};

    fn core_with(f: impl FnOnce(&mut Settings)) -> Core {
        let core = Core::new(Db::open_in_memory().unwrap(), Default::default()).unwrap();
        choose(&core, f);
        core
    }

    fn choose(core: &Core, f: impl FnOnce(&mut Settings)) {
        let mut s = core.settings();
        f(&mut s);
        core.save_settings(s).unwrap();
    }

    fn agent(id: &str) -> TierChoice {
        TierChoice { agent: id.into(), ..TierChoice::default() }
    }

    /// The project `name`, with a choice of agents: for its summaries, and for its searches.
    fn project(core: &Core, name: &str, own: Option<(&str, &str)>, f: impl FnOnce(&mut ProjectSettings)) -> i64 {
        let id = core.create_project(name).unwrap().project.id;
        let own = own.map(|(summary, search)| TierChoices { summary: agent(summary), search: agent(search), ..TierChoices::default() });
        let mut s = ProjectSettings { agent: own, ..ProjectSettings::default() };
        f(&mut s);
        core.set_project_settings(id, &s).unwrap();
        id
    }

    /// Those of a summary, then those of a question.
    fn read(core: &Core) -> [Vec<String>; 2] {
        let ais = core.inner.ais().unwrap();
        let say = |ai: DeviceSyncAi| match (ai.name, ai.company) {
            (Some(name), Some(company)) => format!("{name} ({company})"),
            (name, company) => name.or(company).unwrap_or_else(|| "?".into()),
        };
        [ais.report, ais.question].map(|all| all.into_iter().map(say).collect())
    }

    #[test]
    fn the_ones_of_the_settings_are_named_with_their_companies() {
        let core = core_with(|_| {});
        assert_eq!(read(&core), [["Claude Code (Anthropic)"], ["Claude Code (Anthropic)"]]);
        choose(&core, |s| (s.agent.tiers.summary, s.agent.tiers.search) = (agent("codex"), agent("gemini")));
        assert_eq!(read(&core), [["Codex (OpenAI)"], ["Gemini CLI (Google)"]]);
        // Where what it reads goes is in its own settings.
        choose(&core, |s| s.agent.tiers.summary = agent("opencode"));
        assert_eq!(read(&core), [["OpenCode"], ["Gemini CLI (Google)"]]);
        // It may be anything.
        choose(&core, |s| (s.agent.tiers.search, s.agent.custom_command) = (agent("custom"), "mon-ia --secret {prompt}".into()));
        assert_eq!(read(&core), [["OpenCode"], ["?"]]);
    }

    /// Nothing leaves the computer for the first, and only the questions do for the second.
    #[test]
    fn the_local_one_is_not_named() {
        let core = core_with(|s| s.agent.provider = "local".into());
        assert_eq!(read(&core), [vec![String::new(); 0], vec![]]);
        choose(&core, |s| (s.agent.provider, s.agent.tiers.summary) = ("claude-code".into(), agent("local")));
        assert_eq!(read(&core), [vec![], vec!["Claude Code (Anthropic)".to_string()]]);
    }

    /// Whatever a project chooses for its questions: none is answered there while the local AI is the main one.
    #[test]
    fn the_ones_a_project_chooses_are_named_too() {
        let core = core_with(|_| {});
        project(&core, "Hublot", Some(("codex", "grok")), |_| {});
        project(&core, "Cygne", Some(("codex", "claude-code")), |_| {});
        project(&core, "Loyers", Some(("gemini", "gemini")), |s| s.confidential = true);
        let (ours, theirs) = ("Claude Code (Anthropic)".to_string(), "Codex (OpenAI)".to_string());
        assert_eq!(read(&core), [vec![ours.clone(), theirs.clone()], vec![ours, "Grok Build (SpaceXAI)".into()]]);
        choose(&core, |s| s.agent.provider = "local".into());
        assert_eq!(read(&core), [vec![theirs], vec![]]);
    }

    /// No agent runs for it either.
    #[test]
    fn a_choice_that_cannot_be_read_keeps_nothing_from_being_told() {
        let core = core_with(|_| {});
        let id = project(&core, "Hublot", Some(("codex", "codex")), |_| {});
        core.db().with(|c| c.execute("UPDATE projects SET agent='{' WHERE id=?1", [id])).unwrap();
        assert!(core.inner.settings_for_project(Some(id)).is_err());
        assert_eq!(read(&core), [["Claude Code (Anthropic)"], ["Claude Code (Anthropic)"]]);
    }

    #[test]
    fn an_agent_that_does_not_exist_reads_nothing() {
        let core = core_with(|s| s.agent.provider = "autre".into());
        assert_eq!(read(&core), [vec![String::new(); 0], vec![]]);
    }

    /// Whether the AI of the searches is named with a summary goes with what follows one (`jobs::run_report`), for a meeting that comes
    /// from a phone, and for one that has its own choice.
    #[test]
    fn the_one_that_checks_a_summary_with_the_code_is_named_when_it_does_so_by_itself() {
        use CorrelationMode::{Auto, Off, OnDemand};
        let core = core_with(|s| s.agent.tiers.summary = agent("codex"));
        let (ours, checks) = ("Codex (OpenAI)", "Claude Code (Anthropic)");
        let id = meeting(core.db(), "Point Hublot", &["Tout est prêt."]);
        let p = project(&core, "Hublot", None, |_| {});
        let any = [None, Some(Off), Some(OnDemand), Some(Auto)];
        for mode in [Off, OnDemand, Auto] {
            choose(&core, |s| s.correlation.mode = mode);
            for (own, its, there) in any.iter().flat_map(|own| any.iter().flat_map(move |its| [(own, its, true), (own, its, false)])) {
                let place = "UPDATE meetings SET correlation=?2, project_id=?3 WHERE id=?1";
                let set = |mode: Option<CorrelationMode>| {
                    core.db().with(|c| c.execute(place, rusqlite::params![id, mode, there.then_some(p)])).unwrap();
                    core.db().get_meeting(&id).unwrap().unwrap()
                };
                core.db().with(|c| c.execute("UPDATE projects SET correlation=?2 WHERE id=?1", rusqlite::params![p, own])).unwrap();
                // One that came from a phone has no choice of its own, in the project or in none.
                let by_itself = [None, *its].map(|its| crate::correlate::should_auto(&core.inner, &set(its)));
                let elsewhere =
                    crate::correlate::should_auto(&core.inner, &crate::model::Meeting { project_id: None, correlation: None, ..set(*its) });
                let in_project = crate::correlate::should_auto(
                    &core.inner,
                    &crate::model::Meeting { project_id: Some(p), correlation: None, ..set(*its) },
                );
                let is_read = by_itself.contains(&true) || elsewhere || in_project;
                let expected = if is_read { vec![ours, checks] } else { vec![ours] };
                assert_eq!(read(&core)[0], expected, "{mode:?}, project {own:?}, meeting {its:?}, in the project: {there}");
            }
        }
    }

    /// No AI reads a confidential one, and one in the trash is not summarized.
    #[test]
    fn a_meeting_that_no_ai_reads_says_nothing_of_the_others() {
        let core = core_with(|s| s.agent.tiers.summary = agent("codex"));
        let id = meeting(core.db(), "Point Hublot", &["Tout est prêt."]);
        core.db().with(|c| c.execute("UPDATE meetings SET correlation='auto'", [])).unwrap();
        assert_eq!(read(&core)[0], ["Codex (OpenAI)", "Claude Code (Anthropic)"]);
        core.db().with(|c| c.execute("UPDATE meetings SET confidential=1 WHERE id=?1", [&id])).unwrap();
        assert_eq!(read(&core)[0], ["Codex (OpenAI)"]);
        core.db().with(|c| c.execute("UPDATE meetings SET confidential=0, deleted_at='2026-12-01T10:00:00+01:00'", [])).unwrap();
        assert_eq!(read(&core)[0], ["Codex (OpenAI)"]);
    }

    /// The local AI writes the summaries: the status of a project is for the other one.
    #[test]
    fn the_one_that_writes_the_status_of_a_project_is_named() {
        let core = core_with(|s| s.agent.tiers.summary = agent("local"));
        let p = project(&core, "Hublot", None, |_| {});
        assert_eq!(read(&core)[0], [""; 0]);
        core.db().save_project_status(p, "Tout avance.", None).unwrap();
        assert_eq!(read(&core)[0], ["Claude Code (Anthropic)"]);
        core.db().set_project_archived(p, true).unwrap();
        assert_eq!(read(&core)[0], [""; 0]);
        // Written by the one that writes the summaries, that is named already.
        core.db().set_project_archived(p, false).unwrap();
        choose(&core, |s| s.agent.tiers.summary = agent("codex"));
        assert_eq!(read(&core)[0], ["Codex (OpenAI)"]);
    }

    #[test]
    fn the_one_that_takes_over_when_the_quota_is_used_up_is_named_with_a_summary() {
        let core = core_with(|s| s.agent.quota_backup = " codex ".into());
        assert_eq!(read(&core), [vec!["Claude Code (Anthropic)", "Codex (OpenAI)"], vec!["Claude Code (Anthropic)"]]);
        for (backup, expected) in [("claude-code", 1), ("local", 1), ("custom", 1), ("gemini", 2)] {
            choose(&core, |s| s.agent.quota_backup = backup.into());
            assert_eq!(read(&core)[0].len(), expected, "{backup}");
        }
        // The local AI has no quota to use up.
        choose(&core, |s| s.agent.tiers.summary = agent("local"));
        assert_eq!(read(&core)[0], [""; 0]);
    }
}
