//! The AIs of a computer that read what is asked of it: which they are, whatever the user chose there, and what a phone reads
//! of them.

use super::tests::{A_WHILE, Computer, until};
use crate::core::Core;
use crate::correlate::should_auto;
use crate::db::Db;
use crate::db::device_sync::meeting_testing::meeting;
use crate::model::{CorrelationMode, DeviceSyncAi, DeviceSyncAis, Meeting, ProjectSettings};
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
    project(&core, "Verger", Some(("gemini", "gemini")), |s| s.confidential = true);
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
            let by_itself = [None, *its].map(|its| should_auto(&core.inner, &set(its)));
            let from_a_phone = |project_id| should_auto(&core.inner, &Meeting { project_id, correlation: None, ..set(*its) });
            let is_read = by_itself.contains(&true) || from_a_phone(None) || from_a_phone(Some(p));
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

fn ai(name: &str, company: &str) -> Vec<DeviceSyncAi> {
    vec![DeviceSyncAi { name: Some(name.into()), company: Some(company.into()) }]
}

/// Before the first summary, and again each time one that they have not agreed to is chosen there.
#[test]
fn a_phone_is_told_which_ones_read_and_when_they_change() {
    let (computer, phone) = (Computer::new(), Computer::phone());
    phone.joins(&computer);
    let told = || phone.device(&computer.id()).unwrap().ai;
    let claude = ai("Claude Code", "Anthropic");
    until("the phone knows them", || told() == DeviceSyncAis { report: claude.clone(), question: claude.clone() });
    choose(&computer.core, |s| s.agent.tiers.summary = agent("codex"));
    until("it hears of another one", || told() == DeviceSyncAis { report: ai("Codex", "OpenAI"), question: claude.clone() });
    choose(&computer.core, |s| s.agent.provider = "local".into());
    choose(&computer.core, |s| s.agent.tiers.summary = TierChoice::default());
    until("nothing leaves the computer any more", || told() == DeviceSyncAis::default());

    // A phone has none, whatever its settings say.
    std::thread::sleep(A_WHILE);
    let said = "SELECT ai FROM sync_devices WHERE type = 'phone'";
    let said = |c: &Computer| c.core.inner.db.with(|c| c.query_row(said, [], |r| r.get::<_, Option<String>>(0))).unwrap();
    assert_eq!((said(&phone), said(&computer)), (None, None));
    assert_eq!(computer.device(&phone.id()).unwrap().ai, DeviceSyncAis::default());
}

/// Its user reads that an AI reads the meeting, without its name.
#[test]
fn a_computer_that_does_not_say_which_has_one_that_is_not_named() {
    let (computer, phone) = (Computer::new(), Computer::phone());
    phone.joins(&computer);
    let told = || phone.device(&computer.id()).unwrap().ai;
    until("the phone knows them", || told().report == ai("Claude Code", "Anthropic"));
    // As its version of before does.
    let id = computer.id();
    computer.quits();
    phone.core.inner.db.with(|c| c.execute("UPDATE sync_devices SET ai=NULL WHERE id=?1", [&id])).unwrap();
    let unknown = vec![DeviceSyncAi::default()];
    assert_eq!(phone.device(&id).unwrap().ai, DeviceSyncAis { report: unknown.clone(), question: unknown });
}

/// What the others hold of this computer is its own to say.
#[test]
fn what_was_changed_behind_its_back_is_said_again() {
    let (computer, phone) = (Computer::new(), Computer::phone());
    phone.joins(&computer);
    let told = || phone.device(&computer.id()).unwrap().ai.report;
    until("the phone knows them", || told() == ai("Claude Code", "Anthropic"));
    let other = r#"{"report":[{"name":"Codex","company":"OpenAI"}],"question":[]}"#;
    phone.core.inner.db.with(|c| c.execute("UPDATE sync_devices SET ai=?2 WHERE id=?1", [&computer.id(), other])).unwrap();
    phone.writes("Cygne");
    computer.hears_of("Cygne");
    until("it says them again", || told() == ai("Claude Code", "Anthropic"));
}
