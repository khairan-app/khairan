//! Follow-up between meetings: action checks, project status, base context proposal, brief.

use super::Core;
use crate::events::CoreEvent;
use crate::model::{Action, ActionFilter, BriefMeeting, ProjectBrief, ProjectDetail};
use anyhow::{Context, Result, bail};

impl Core {
    /// Queues a read-only check of the project's open actions by the agent (search use): each
    /// action gets a proposed status and its evidence, which the user confirms or dismisses.
    pub fn check_project_actions(&self, id: i64) -> Result<()> {
        self.inner.require_agent_features()?;
        let p = self.inner.db.get_project(id)?.context("projet introuvable")?;
        if let Some(r) = crate::action_check::blocked_reason(&self.inner, &p) {
            bail!("Vérification des actions impossible : {r}");
        }
        if crate::action_check::open_actions(&self.inner, id)?.is_empty() {
            bail!("aucune action en attente à vérifier");
        }
        let src = self.inner.sources_for_project(false, Some(id))?;
        if src.repos.is_empty() && src.connectors.is_empty() {
            bail!("aucune source lisible pour ce projet");
        }
        if !crate::action_check::enqueue(&self.inner, id)? {
            bail!("une vérification des actions est déjà en cours");
        }
        Ok(())
    }

    /// Queues a rewrite of the project status by the agent (summary use, no tool). Once a project
    /// has a status, it is also rewritten after each new summary of its meetings.
    pub fn refresh_project_status(&self, id: i64) -> Result<()> {
        self.inner.require_agent_features()?;
        let p = self.inner.db.get_project(id)?.context("projet introuvable")?;
        if let Some(r) = crate::project_status::blocked_reason(&p) {
            bail!("État du projet impossible : {r}");
        }
        if self.inner.db.project_reports(id)?.is_empty() {
            bail!("aucun compte rendu dans ce projet");
        }
        if !crate::project_status::enqueue(&self.inner, id)? {
            bail!("l'état du projet est déjà en cours de mise à jour");
        }
        Ok(())
    }

    /// Replaces the base context with the agent's proposal (the user accepted it). Refused when the
    /// proposal is no longer the `expected` one, which the user read.
    pub fn apply_context_proposal(&self, id: i64, expected: Option<&str>) -> Result<ProjectDetail> {
        self.project(id)?;
        self.inner.db.accept_context_proposal(id, expected)?;
        self.project_touched(id)?;
        self.inner.emit(CoreEvent::MeetingsChanged);
        self.project_detail(id)
    }

    /// Dismisses the agent's base context proposal (the base context is unchanged).
    pub fn dismiss_context_proposal(&self, id: i64) -> Result<()> {
        self.project(id)?;
        self.inner.db.clear_context_proposal(id)?;
        self.inner.emit(CoreEvent::MeetingsChanged);
        Ok(())
    }

    /// Brief before a meeting of the project (`meeting_id`: the planned meeting being prepared;
    /// none: the next one). No AI call; nothing from a confidential meeting.
    pub fn project_brief(&self, id: i64, meeting_id: Option<&str>) -> Result<ProjectBrief> {
        self.project(id)?;
        let before = match meeting_id {
            Some(mid) => self.inner.db.get_meeting(mid)?.context("réunion introuvable")?.started_at,
            None => crate::now_iso(),
        };
        self.brief_of_project(id, &before, meeting_id)
    }

    /// The brief of the project for a meeting that starts at `before`, other than `exclude`.
    pub(crate) fn brief_of_project(&self, id: i64, before: &str, exclude: Option<&str>) -> Result<ProjectBrief> {
        let mut brief = ProjectBrief { actions: crate::action_check::open_actions(&self.inner, id)?, ..Default::default() };
        self.inner.db.add_said_done(&mut brief.actions)?;
        if let Some(last) = self.inner.db.last_project_meeting(id, before, exclude)? {
            self.add_last_meeting(&mut brief, last)?;
        }
        Ok(brief)
    }

    /// What the meeting a brief comes from decided and left open. Nothing of it, not even the
    /// actions already in the brief, when it has become confidential or gone to the trash since it
    /// was chosen.
    pub(crate) fn add_last_meeting(&self, brief: &mut ProjectBrief, last: BriefMeeting) -> Result<()> {
        let decisions = self.inner.db.decisions(&last.id)?.into_iter().filter(|d| d.replaced_in.is_none()).collect();
        let questions =
            self.inner.db.get_report(&last.id)?.and_then(|r| crate::report::section(&r.markdown, "Questions ouvertes")).unwrap_or_default();
        let questions = crate::report::unless_placeholders(questions);
        // Asked after the reads: what they gave is dropped if it may no longer be shown.
        if self.inner.db.get_meeting(&last.id)?.is_none_or(|m| m.confidential) {
            brief.actions.retain(|a| a.meeting_id != last.id);
            for a in &mut brief.actions {
                a.said_done = a.said_done.take().filter(|s| s.meeting_id != last.id);
            }
            return Ok(());
        }
        brief.decisions = decisions;
        brief.questions = questions;
        brief.last_meeting = Some(last);
        Ok(())
    }

    /// A decision marked as replaced stands again (the user says it was not replaced).
    pub fn restore_decision(&self, id: i64) -> Result<()> {
        if !self.inner.db.restore_decision(id)? {
            bail!("décision introuvable");
        }
        self.inner.emit(CoreEvent::MeetingsChanged);
        Ok(())
    }

    /// Dismisses the agent's check of an action (the action itself is unchanged).
    pub fn dismiss_action_check(&self, action_id: i64) -> Result<()> {
        if !self.inner.db.clear_action_check(action_id)? {
            bail!("action introuvable");
        }
        self.inner.emit(CoreEvent::MeetingsChanged);
        Ok(())
    }

    /// The actions as the interface lists them: with what a later meeting said of them, and those to
    /// ask about again (#1664).
    pub fn list_actions(&self, f: &ActionFilter) -> Result<Vec<Action>> {
        let mut actions = self.inner.db.list_actions(f)?;
        self.inner.db.add_said_done(&mut actions)?;
        self.inner.db.add_ask_again(&mut actions)?;
        Ok(actions)
    }

    /// Leaves open an action that a meeting said was done: the suggestion goes, and does not come back
    /// with a summary written again. The action itself is unchanged.
    pub fn leave_action_open(&self, action_id: i64) -> Result<()> {
        if !self.inner.db.leave_action_open(action_id)? {
            bail!("action introuvable");
        }
        self.inner.emit(CoreEvent::MeetingsChanged);
        Ok(())
    }

    /// The user says that an action is still to be done: it is not asked about again for a month.
    pub fn keep_action(&self, action_id: i64) -> Result<()> {
        if !self.inner.db.keep_action(action_id)? {
            bail!("action introuvable");
        }
        self.inner.emit(CoreEvent::MeetingsChanged);
        Ok(())
    }
}
