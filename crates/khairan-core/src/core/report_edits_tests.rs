#![cfg(test)]
//! A summary edited by hand (issue #1026): a new version the agent does not write, what reads it
//! (the exports, a `.steno` file, the automatic export, the project status), a summary written
//! again keeping the edit in the history, and an earlier version made current again. Invented data
//! only.

use super::Core;
use crate::Db;
use crate::model::*;

const ID: &str = "2026-11-24-1000-revue-atlas";
const AGENT: &str = "# Revue Atlas\n\n## En bref\n- Le devis arrive lundi.\n\n## Décisions\n- Garder le planning.\n";

fn core_in(lang: &str) -> Core {
    let core = Core::new(Db::open_in_memory().unwrap(), Default::default()).unwrap();
    let mut s = core.settings();
    s.profile.language = lang.into();
    core.save_settings(s).unwrap();
    core
}

fn meeting(id: &str, status: &str, project_id: Option<i64>) -> Meeting {
    Meeting {
        id: id.into(),
        title: Some("Revue Atlas".into()),
        title_source: Some("user".into()),
        started_at: "2026-11-24T10:00:00+01:00".into(),
        ended_at: Some("2026-11-24T10:30:00+01:00".into()),
        status: status.into(),
        confidential: false,
        agent_provider: None,
        agent_session_id: None,
        correlation: None,
        call_app: None,
        project_id,
    }
}

/// A finished meeting whose summary the agent wrote (version 1).
fn with_summary(status: &str) -> Core {
    let core = core_in("fr");
    core.db().insert_meeting(&meeting(ID, status, None)).unwrap();
    core.db().save_report(ID, AGENT, Some("claude-code"), None, false).unwrap();
    core
}

/// The agent's summary with one sentence changed by hand.
fn by_hand() -> String {
    AGENT.replace("Le devis arrive lundi.", "Le devis de Brindille arrive lundi.")
}

fn error(r: anyhow::Result<Report>) -> String {
    format!("{:#}", r.unwrap_err())
}

#[test]
fn an_edit_is_a_new_version_marked_edited_and_the_agents_version_stays() {
    let core = with_summary("done");
    let text = by_hand();
    let report = core.edit_report(ID, &text).unwrap();
    assert_eq!((report.version, report.edited, report.markdown.as_str()), (2, true, text.as_str()));
    // The text it changes came from this agent: the header keeps saying so.
    assert_eq!((report.provider.as_deref(), report.model.as_deref()), (Some("claude-code"), None));

    let db = core.db();
    assert_eq!(db.get_report(ID).unwrap().unwrap().markdown, text);
    let versions: Vec<(i64, bool)> = db.report_versions(ID).unwrap().iter().map(|v| (v.version, v.edited)).collect();
    assert_eq!(versions, [(2, true), (1, false)]);
    assert_eq!(db.get_report_version(ID, 1).unwrap().unwrap().markdown, AGENT, "the agent's text is kept");
}

#[test]
fn the_same_text_adds_no_version_and_an_empty_or_unknown_summary_is_refused() {
    let core = with_summary("done");
    assert_eq!(core.edit_report(ID, AGENT).unwrap().version, 1, "the same text: nothing new");
    assert_eq!(core.db().report_versions(ID).unwrap().len(), 1);

    assert_eq!(error(core.edit_report(ID, " \n\t ")), "le compte rendu est vide");
    assert_eq!(error(core.edit_report("inconnue", AGENT)), "réunion introuvable");
    core.db().insert_meeting(&meeting("sans-compte", "done", None)).unwrap();
    assert_eq!(error(core.edit_report("sans-compte", AGENT)), "pas encore de compte rendu à modifier");
}

#[test]
fn an_edit_is_refused_while_the_meeting_is_being_listened_to() {
    let core = with_summary("live");
    assert_eq!(error(core.edit_report(ID, &by_hand())), "réunion en cours d'écoute : modifiez le compte rendu une fois l'écoute arrêtée");
    assert_eq!(core.db().report_versions(ID).unwrap().len(), 1);
}

#[test]
fn an_edit_survives_a_restart_and_reaches_the_exports() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("khairan.db");
    let core = Core::new(Db::open(&path).unwrap(), Default::default()).unwrap();
    core.db().insert_meeting(&meeting(ID, "done", None)).unwrap();
    core.db().save_report(ID, AGENT, Some("claude-code"), None, false).unwrap();
    core.edit_report(ID, &by_hand()).unwrap();
    drop(core);

    let core = Core::new(Db::open(&path).unwrap(), Default::default()).unwrap();
    let report = core.db().get_report(ID).unwrap().unwrap();
    assert!(report.edited && report.markdown.contains("Brindille"), "{report:?}");

    let md = core.export_meeting_as(ID, "markdown").unwrap();
    assert!(md.contains("Le devis de Brindille arrive lundi.") && !md.contains("Le devis arrive lundi."), "{md}");
    let file = crate::share::read(&core.export_meeting_file(ID, true, None).unwrap()).unwrap();
    let summary = file.meetings[0].summary.as_ref().unwrap();
    assert!(summary.markdown.contains("Brindille") && !summary.markdown.contains("Le devis arrive"), "{summary:?}");
}

#[test]
fn a_summary_written_again_keeps_the_edit_in_the_history() {
    let core = with_summary("done");
    let text = by_hand();
    core.edit_report(ID, &text).unwrap();
    core.db().save_report(ID, "# Revue Atlas\n\nNouvelle rédaction.\n", Some("codex"), None, false).unwrap();

    let current = core.db().get_report(ID).unwrap().unwrap();
    assert_eq!((current.version, current.edited, current.provider.as_deref()), (3, false, Some("codex")));
    let kept = core.db().get_report_version(ID, 2).unwrap().unwrap();
    assert_eq!((kept.markdown.as_str(), kept.edited), (text.as_str(), true));
}

#[test]
fn restoring_copies_an_earlier_version_as_the_newest_and_keeps_who_wrote_it() {
    let core = with_summary("done");
    let text = by_hand();
    core.edit_report(ID, &text).unwrap();

    let agent_again = core.restore_report_version(ID, 1).unwrap();
    assert_eq!(
        (agent_again.version, agent_again.edited, agent_again.markdown.as_str(), agent_again.provider.as_deref()),
        (3, false, AGENT, Some("claude-code"))
    );
    let user_again = core.restore_report_version(ID, 2).unwrap();
    assert_eq!((user_again.version, user_again.edited, user_again.markdown.as_str()), (4, true, text.as_str()));
    assert_eq!(core.db().report_versions(ID).unwrap().len(), 4, "no version is lost");

    assert_eq!(error(core.restore_report_version(ID, 9)), "version introuvable");
    assert_eq!(core.restore_report_version(ID, 4).unwrap().version, 4, "the current text again: nothing new");
    assert_eq!(core.db().report_versions(ID).unwrap().len(), 4);
}

#[test]
fn an_edit_writes_the_automatic_export_and_refreshes_the_project_status() {
    let dir = tempfile::tempdir().unwrap();
    let core = core_in("fr");
    let mut s = core.settings();
    s.privacy.auto_export_dir = Some(dir.path().display().to_string());
    // The project status is written by an agent: a cloud one must be set for it to run.
    s.agent.tiers.quick.agent = "codex".into();
    s.agent.tiers.search.agent = "codex".into();
    core.save_settings(s).unwrap();

    let project = core.create_project("Atlas").unwrap().project.id;
    core.db().insert_meeting(&meeting(ID, "done", Some(project))).unwrap();
    core.db().save_report(ID, AGENT, Some("claude-code"), None, false).unwrap();
    // The user asked for the status once: it follows the project's summaries from now on.
    core.db().save_project_status(project, "Atlas en bonne voie.", None).unwrap();

    core.edit_report(ID, &by_hand()).unwrap();
    assert!(core.db().has_job(JobKind::Export, ID, &["pending"]).unwrap(), "the export file shows the new text");
    let pending_status = core
        .db()
        .with(|c| c.query_row("SELECT COUNT(*) FROM jobs WHERE type='project_status' AND status='pending'", [], |r| r.get::<_, i64>(0)))
        .unwrap();
    assert_eq!(pending_status, 1, "the project status is written again from the edited summary");
}
