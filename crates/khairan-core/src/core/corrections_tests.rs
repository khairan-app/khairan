#![cfg(test)]
//! A decision or an action corrected by hand (issue #1290): the correction survives a summary
//! written again, everything that reads the tables shows it, and a removed action stays removed.
//! Invented data only.

use super::Core;
use crate::Db;
use crate::db::{ContinuedAction, NewSummary};
use crate::model::*;
use crate::share::ImportOptions;

const ID: &str = "2026-11-24-1000-revue-atlas";
const SUMMARY: &str = "# Revue Atlas\n\n## En bref\n- Devis et budget.\n\n## Décisions\n- Garder le planing.\n\n## Actions\n- **Paul** : relancer le fournisseur\n- **Jade** : publier la note\n";

fn core() -> Core {
    let core = Core::new(Db::open_in_memory().unwrap(), Default::default()).unwrap();
    let mut s = core.settings();
    s.profile.language = "fr".into();
    core.save_settings(s).unwrap();
    core
}

fn meeting(id: &str, started_at: &str, project_id: Option<i64>) -> Meeting {
    Meeting {
        id: id.into(),
        title: Some("Revue Atlas".into()),
        title_source: Some("user".into()),
        started_at: started_at.into(),
        ended_at: Some(started_at.into()),
        status: "done".into(),
        confidential: false,
        agent_provider: None,
        agent_session_id: None,
        correlation: None,
        call_app: None,
        project_id,
    }
}

fn action(owner: &str, text: &str, due: Option<&str>) -> NewAction {
    NewAction { owner: (!owner.is_empty()).then(|| owner.into()), text: text.into(), due: due.map(Into::into) }
}

/// The summary's usual two actions and one decision.
fn usual() -> (Vec<&'static str>, Vec<NewAction>) {
    (
        vec!["Garder le planing"],
        vec![action("Paul", "Relancer le fournisseur", Some("2026-12-01")), action("Jade", "Publier la note", None)],
    )
}

/// Writes the meeting's summary as the summary job does.
fn summarize(core: &Core, meeting_id: &str, decisions: &[&str], actions: &[NewAction], continued: &[ContinuedAction]) {
    let decisions: Vec<String> = decisions.iter().map(|d| d.to_string()).collect();
    core.db()
        .save_summary(&NewSummary {
            meeting_id,
            scope: &Default::default(),
            markdown: SUMMARY,
            provider: None,
            model: None,
            decisions: &decisions,
            actions,
            continued,
            replaced: &[],
            chapters: &[],
            suggestions: &[],
            decision_sources: &[],
            action_sources: &[],
            mentions: &[],
        })
        .unwrap();
}

fn regenerate(core: &Core) {
    let (decisions, actions) = usual();
    summarize(core, ID, &decisions, &actions, &[]);
}

/// A meeting whose summary wrote the usual items; returns the ids of the two actions.
fn summarized() -> (Core, i64, i64) {
    let core = core();
    core.db().insert_meeting(&meeting(ID, "2026-11-24T10:00:00+01:00", None)).unwrap();
    regenerate(&core);
    let ids: Vec<i64> = core.db().actions(ID).unwrap().iter().map(|a| a.id).collect();
    (core, ids[0], ids[1])
}

fn rows(core: &Core) -> Vec<(i64, Option<String>, String, Option<String>)> {
    core.db().actions(ID).unwrap().into_iter().map(|a| (a.id, a.owner, a.text, a.due)).collect()
}

fn texts(core: &Core) -> Vec<String> {
    core.db().actions(ID).unwrap().into_iter().map(|a| a.text).collect()
}

fn decisions(core: &Core) -> Vec<(i64, String)> {
    core.db().decisions(ID).unwrap().into_iter().map(|d| (d.id, d.text)).collect()
}

fn s(v: &str) -> Option<String> {
    Some(v.into())
}

// ---------------------------------------------------------------- 1. fields survive

#[test]
fn a_corrected_text_survives_a_summary_written_again_and_the_other_fields_follow_it() {
    let (core, paul, jade) = summarized();
    core.update_action(paul, Some("Relancer le prestataire du devis"), None, None).unwrap();
    let (d, mut actions) = usual();
    actions[0].owner = Some("Paul Morel".into());
    actions[0].due = Some("2026-12-08".into());
    summarize(&core, ID, &d, &actions, &[]);
    assert_eq!(
        rows(&core),
        [
            (paul, s("Paul Morel"), "Relancer le prestataire du devis".into(), s("2026-12-08")),
            (jade, s("Jade"), "Publier la note".into(), None)
        ]
    );
}

#[test]
fn a_corrected_owner_and_a_corrected_due_date_each_survive_on_their_own() {
    let (core, paul, jade) = summarized();
    core.update_action(paul, None, Some("Léa"), None).unwrap();
    core.update_action(jade, None, None, Some("2026-12-15")).unwrap();
    let (d, mut actions) = usual();
    actions[0].text = "Relancer fournisseur".into();
    actions[1].text = "Publier note".into();
    actions[1].due = Some("2026-12-02".into());
    summarize(&core, ID, &d, &actions, &[]);
    assert_eq!(
        rows(&core),
        [(paul, s("Léa"), "Relancer fournisseur".into(), s("2026-12-01")), (jade, s("Jade"), "Publier note".into(), s("2026-12-15"))]
    );
    // A cleared owner and a cleared due date stay cleared.
    core.update_action(paul, None, Some(""), Some("")).unwrap();
    regenerate(&core);
    assert_eq!(rows(&core)[0], (paul, None, "Relancer le fournisseur".into(), None));
}

// ---------------------------------------------------------------- 2. the original wording

#[test]
fn the_summary_s_original_wording_and_owner_take_the_corrected_row() {
    let (core, paul, jade) = summarized();
    core.update_action(paul, Some("Rappeler le prestataire"), Some("Léa"), None).unwrap();
    regenerate(&core);
    assert_eq!(
        rows(&core),
        [(paul, s("Léa"), "Rappeler le prestataire".into(), s("2026-12-01")), (jade, s("Jade"), "Publier la note".into(), None)]
    );
    // The corrected wording, written by a later version, takes it too.
    let (d, mut actions) = usual();
    actions[0] = action("Léa", "Rappeler le prestataire", None);
    summarize(&core, ID, &d, &actions, &[]);
    assert_eq!(texts(&core), ["Rappeler le prestataire", "Publier la note"]);
}

#[test]
fn the_summary_s_original_wording_of_a_decision_takes_the_corrected_row() {
    let (core, ..) = summarized();
    let id = decisions(&core)[0].0;
    core.update_decision(id, "Garder le planning de mars").unwrap();
    regenerate(&core);
    assert_eq!(decisions(&core), [(id, "Garder le planning de mars".into())]);
    // A close wording of the summary's own takes it too; another number does not.
    let (_, actions) = usual();
    summarize(&core, ID, &["Garder le planing."], &actions, &[]);
    assert_eq!(decisions(&core), [(id, "Garder le planning de mars".into())]);
}

// ---------------------------------------------------------------- 3. left out

#[test]
fn a_corrected_item_the_new_summary_leaves_out_is_kept() {
    let (core, paul, _) = summarized();
    core.update_action(paul, None, Some("Léa"), None).unwrap();
    let decision = decisions(&core)[0].0;
    core.update_decision(decision, "Garder le planning").unwrap();
    summarize(&core, ID, &["Changer de prestataire"], &[action("Jules", "Ouvrir le ticket", None)], &[]);
    assert_eq!(texts(&core), ["Relancer le fournisseur", "Ouvrir le ticket"]);
    let d: Vec<String> = decisions(&core).into_iter().map(|d| d.1).collect();
    assert_eq!(d, ["Garder le planning", "Changer de prestataire"]);
}

// ---------------------------------------------------------------- 4. removed

#[test]
fn a_removed_action_does_not_come_back_with_the_same_or_a_close_wording() {
    let (core, paul, jade) = summarized();
    core.remove_action(paul).unwrap();
    regenerate(&core);
    assert_eq!(texts(&core), ["Publier la note"]);
    // Close wording, then the same text under another owner.
    let (d, mut actions) = usual();
    actions[0].text = "Relancer fournisseur".into();
    summarize(&core, ID, &d, &actions, &[]);
    assert_eq!(texts(&core), ["Publier la note"]);
    actions[0] = action("Jules", "Relancer le fournisseur.", None);
    summarize(&core, ID, &d, &actions, &[]);
    assert_eq!(rows(&core).iter().map(|r| r.0).collect::<Vec<_>>(), [jade]);
}

#[test]
fn a_similar_action_with_another_number_is_not_swallowed_by_a_removal() {
    let core = core();
    core.db().insert_meeting(&meeting(ID, "2026-11-24T10:00:00+01:00", None)).unwrap();
    summarize(&core, ID, &[], &[action("Paul", "Corriger le bug ATL-1234", None)], &[]);
    core.remove_action(core.db().actions(ID).unwrap()[0].id).unwrap();
    summarize(&core, ID, &[], &[action("Paul", "Corriger le bug ATL-1235", None)], &[]);
    assert_eq!(texts(&core), ["Corriger le bug ATL-1235"]);
}

#[test]
fn a_removed_corrected_action_is_not_brought_back_by_either_wording() {
    let (core, paul, _) = summarized();
    core.update_action(paul, Some("Rappeler le prestataire"), Some("Léa"), None).unwrap();
    core.remove_action(paul).unwrap();
    regenerate(&core);
    assert_eq!(texts(&core), ["Publier la note"]);
    let (d, mut actions) = usual();
    actions[0] = action("Léa", "Rappeler le prestataire", None);
    summarize(&core, ID, &d, &actions, &[]);
    assert_eq!(texts(&core), ["Publier la note"]);
}

#[test]
fn undo_restores_the_action_with_its_id_and_what_it_had() {
    let (core, paul, jade) = summarized();
    core.db().set_action_status(paul, "done").unwrap();
    core.update_action(paul, Some("Rappeler le prestataire"), None, None).unwrap();
    core.remove_action(paul).unwrap();
    core.restore_action(paul).unwrap();
    let a = &core.db().actions(ID).unwrap()[0];
    assert_eq!((a.id, a.text.as_str(), a.status.as_str()), (paul, "Rappeler le prestataire", "done"));
    // Still corrected: the summary's wording takes the row, nothing is remembered as removed.
    regenerate(&core);
    assert_eq!(rows(&core).iter().map(|r| r.0).collect::<Vec<_>>(), [paul, jade]);
    assert_eq!(format!("{:#}", core.restore_action(paul).unwrap_err()), "action introuvable");
}

/// A sentence it quoted was deleted meanwhile: the next one said, in this meeting or another, takes its number in the database.
#[test]
fn undo_quotes_nothing_that_was_said_since() {
    for said_in in [ID, "later"] {
        let (core, paul, _) = summarized();
        let db = core.db();
        db.insert_meeting(&meeting("later", "2026-12-01T10:00:00+01:00", None)).unwrap();
        let say = |id: &str, seq: i64, text: &str| -> i64 {
            let sql =
                "INSERT INTO segments (meeting_id, seq, ts, channel, speaker, text) VALUES (?1, ?2, 'now', 'them', 'Eux', ?3) RETURNING id";
            db.with(|c| c.query_row(sql, rusqlite::params![id, seq, text], |r| r.get(0))).unwrap()
        };
        let (kept, deleted) = (say(ID, 1, "On relance."), say(ID, 2, "Avant lundi."));
        for sentence in [kept, deleted] {
            db.with(|c| c.execute("INSERT INTO action_sources (action_id, segment_id) VALUES (?1, ?2)", [paul, sentence])).unwrap();
        }
        core.remove_action(paul).unwrap();
        db.delete_segment(deleted).unwrap();
        assert_eq!(say(said_in, 3, "On verra."), deleted);
        core.restore_action(paul).unwrap();
        let quoted = "SELECT group_concat(s.text) FROM action_sources x JOIN segments s ON s.id = x.segment_id WHERE x.action_id=?1";
        assert_eq!(db.with(|c| c.query_row(quoted, [paul], |r| r.get::<_, String>(0))).unwrap(), "On relance.", "{said_in}");
    }
}

/// Every text a removed action could leak through.
fn outbound(core: &Core, project: i64) -> Vec<String> {
    let db = core.db();
    let file = crate::share::read(&core.export_meeting_file(ID, true, None).unwrap()).unwrap();
    vec![
        core.export_meeting_as(ID, "markdown").unwrap(),
        format!("{file:?}"),
        core.export_project_markdown(project).unwrap(),
        db.public_report(ID).unwrap().unwrap().markdown,
        db.project_reports(project).unwrap().into_iter().map(|r| r.markdown).collect(),
        serde_json::to_string(&core.meeting_detail(ID).unwrap().unwrap().actions).unwrap(),
        serde_json::to_string(&db.list_actions(&Default::default()).unwrap()).unwrap(),
        serde_json::to_string(&db.open_actions_before(project, "later").unwrap().iter().map(|a| &a.text).collect::<Vec<_>>()).unwrap(),
    ]
}

/// A project meeting and a later one, so that the earlier one's actions are carried.
fn in_a_project() -> (Core, i64) {
    let core = core();
    let project = core.create_project("Cygne").unwrap().project.id;
    core.db().insert_meeting(&meeting(ID, "2026-11-24T10:00:00+01:00", Some(project))).unwrap();
    core.db().insert_meeting(&meeting("later", "2026-12-01T10:00:00+01:00", Some(project))).unwrap();
    regenerate(&core);
    (core, project)
}

#[test]
fn a_removed_action_shows_nowhere_and_goes_with_its_meeting() {
    let (core, project) = in_a_project();
    core.remove_action(core.db().actions(ID).unwrap()[0].id).unwrap();
    for text in outbound(&core, project) {
        assert!(!text.to_lowercase().contains("relancer le fournisseur"), "{text}");
    }
    assert_eq!(core.db().list_meetings(&Default::default()).unwrap().iter().map(|m| m.open_actions).sum::<i64>(), 1);
    let count = || -> i64 { core.db().with(|c| c.query_row("SELECT COUNT(*) FROM removed_actions", [], |r| r.get(0))).unwrap() };
    assert_eq!(count(), 1);
    core.delete_meeting(ID).unwrap();
    assert_eq!(count(), 0);
}

// ---------------------------------------------------------------- 5. ticked, sources, check

#[test]
fn an_edited_action_stays_ticked_keeps_its_sources_and_loses_its_check_when_the_text_changes() {
    let (core, paul, jade) = summarized();
    let db = core.db();
    db.set_action_status(paul, "done").unwrap();
    db.with(|c| {
        c.execute_batch(&format!(
            "INSERT INTO segments (meeting_id, seq, ts, channel, speaker, text) VALUES ('{ID}', 1, 'now', 'them', 'Eux', 'On relance.');
             INSERT INTO action_sources (action_id, segment_id) SELECT {paul}, id FROM segments;"
        ))
    })
    .unwrap();
    db.set_action_check(paul, Some((CheckStatus::Done, "Vu dans le ticket", None))).unwrap();
    db.set_action_check(jade, Some((CheckStatus::Done, "Publiée", None))).unwrap();
    core.update_action(paul, Some("Rappeler le prestataire"), None, None).unwrap();
    core.update_action(jade, None, Some("Léa"), None).unwrap();
    let a = db.actions(ID).unwrap();
    assert_eq!(a[0].status, "done");
    assert!(a[0].source.is_some());
    assert!(a[0].check.is_none(), "another text: the check no longer holds");
    assert!(a[1].check.is_some(), "the same text");
}

// ---------------------------------------------------------------- 6. continues

#[test]
fn a_due_date_set_by_hand_is_only_moved_by_a_meeting_started_after_the_correction() {
    let (core, project) = in_a_project();
    let id = core.db().actions(ID).unwrap()[0].id;
    core.update_action(id, None, None, Some("2026-12-15")).unwrap();
    let continued = [ContinuedAction { id, text: "Relancer le fournisseur".into(), due: "2026-12-22".into() }];
    // `later` started before the correction, which is made now.
    core.db().with(|c| c.execute("UPDATE meetings SET started_at='2020-01-02T10:00:00+01:00' WHERE id='later'", [])).unwrap();
    summarize(&core, "later", &[], &[], &continued);
    assert_eq!(core.db().actions(ID).unwrap()[0].due, s("2026-12-15"));
    // A meeting of after the correction may still move it, and its own summary keeps that date.
    core.db().insert_meeting(&meeting("next", "2099-01-05T10:00:00+01:00", Some(project))).unwrap();
    summarize(&core, "next", &[], &[], &continued);
    assert_eq!(core.db().actions(ID).unwrap()[0].due, s("2026-12-22"));
    regenerate(&core);
    assert_eq!(core.db().actions(ID).unwrap()[0].due, s("2026-12-22"));
}

// ---------------------------------------------------------------- 7. merged, noted, imported

#[test]
fn a_merged_action_and_decision_corrected_are_not_written_again_beside_themselves() {
    let (core, ..) = summarized();
    core.db()
        .with(|c| {
            c.execute_batch(&format!(
                "INSERT INTO actions (meeting_id, owner, text, status, merged_from) VALUES ('{ID}', 'Noa', 'Envoyer le plan de charge', 'open', 'x');
                 INSERT INTO decisions (meeting_id, text, merged_from) VALUES ('{ID}', 'Geler les embauches', 'x');"
            ))
        })
        .unwrap();
    let merged = core.db().actions(ID).unwrap().pop().unwrap().id;
    let merged_decision = decisions(&core).pop().unwrap().0;
    core.update_action(merged, Some("Transmettre le budget annuel"), None, None).unwrap();
    core.update_decision(merged_decision, "Reporter les recrutements").unwrap();
    let (mut d, mut actions) = usual();
    d.push("Geler les embauches");
    actions.push(action("Noa", "Envoyer le plan de charge", None));
    summarize(&core, ID, &d, &actions, &[]);
    assert_eq!(texts(&core), ["Relancer le fournisseur", "Publier la note", "Transmettre le budget annuel"]);
    let d: Vec<String> = decisions(&core).into_iter().map(|d| d.1).collect();
    assert_eq!(d, ["Garder le planing", "Reporter les recrutements"]);
}

#[test]
fn an_action_noted_by_the_user_and_corrected_keeps_its_note_s_sentences() {
    let (core, ..) = summarized();
    let db = core.db();
    let id = db.add_action(ID, Some("Moi"), "Commander les badges", None).unwrap();
    db.with(|c| {
        c.execute_batch(&format!(
            "INSERT INTO segments (meeting_id, seq, ts, t0, t1, channel, speaker, text) VALUES ('{ID}', 1, 'now', 40, 44, 'me', 'Moi', 'Les badges.');
             INSERT INTO notes (meeting_id, ts, text, source, at_s) VALUES ('{ID}', 'now', 'Commander les badges', 'voice', 42);"
        ))
    })
    .unwrap();
    core.update_action(id, Some("Commander les badges visiteurs"), None, None).unwrap();
    regenerate(&core);
    let a = db.actions(ID).unwrap().into_iter().find(|a| a.id == id).unwrap();
    assert_eq!(a.text, "Commander les badges visiteurs");
    assert!(a.source.is_some(), "found by the note's words");
}

fn imported() -> (Core, Core, String) {
    let (sender, ..) = summarized();
    let recipient = core();
    let bytes = sender.export_meeting_file(ID, false, None).unwrap();
    let id = recipient.import_meeting_file(&bytes, None, &ImportOptions::default()).unwrap().meeting_id;
    (sender, recipient, id)
}

#[test]
fn an_imported_meeting_updated_from_a_newer_file_keeps_its_corrections_and_removals() {
    let (sender, recipient, id) = imported();
    let db = recipient.db();
    let a = db.actions(&id).unwrap();
    let decision = db.decisions(&id).unwrap()[0].id;
    recipient.update_action(a[0].id, Some("Rappeler le prestataire"), Some("Léa"), None).unwrap();
    recipient.update_decision(decision, "Garder le planning").unwrap();
    recipient.remove_action(a[1].id).unwrap();
    // The newer file: the same items, one new action.
    sender.db().add_action(ID, Some("Jules"), "Ouvrir le ticket", None).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(1100));
    let bytes = sender.export_meeting_file(ID, false, None).unwrap();
    let options = ImportOptions { update: true, ..Default::default() };
    recipient.import_meeting_file(&bytes, None, &options).unwrap();
    let got: Vec<(i64, Option<String>, String)> = db.actions(&id).unwrap().into_iter().map(|a| (a.id, a.owner, a.text)).collect();
    assert_eq!(got.len(), 2, "{got:?}");
    assert_eq!(got[0], (a[0].id, s("Léa"), "Rappeler le prestataire".into()));
    assert_eq!(got[1].2, "Ouvrir le ticket");
    assert_eq!(
        db.decisions(&id).unwrap().into_iter().map(|d| (d.id, d.text)).collect::<Vec<_>>(),
        [(decision, "Garder le planning".into())]
    );
}

// ---------------------------------------------------------------- 8. what reads the tables

#[test]
fn exports_share_files_and_the_summary_read_elsewhere_show_the_corrected_version() {
    let (core, project) = in_a_project();
    let a = core.db().actions(ID).unwrap();
    core.update_action(a[0].id, Some("Rappeler le prestataire"), Some("Léa"), Some("2026-12-15")).unwrap();
    core.update_decision(decisions(&core)[0].0, "Garder le planning").unwrap();
    for text in outbound(&core, project).iter().take(5) {
        assert!(!text.contains("relancer le fournisseur") && !text.contains("Relancer le fournisseur"), "{text}");
        assert!(!text.contains("Garder le planing"), "{text}");
        assert!(text.contains("Rappeler le prestataire"), "{text}");
    }
    let detail = core.meeting_detail(ID).unwrap().unwrap();
    assert_eq!(detail.report.unwrap().markdown, SUMMARY, "the text the editor shows stays as written");
    let shown = detail.corrected_report.unwrap();
    assert!(shown.contains("Léa") && shown.contains("Garder le planning") && shown.contains("Devis et budget"), "{shown}");
}

#[test]
fn a_summary_without_corrections_is_read_as_written() {
    let (core, ..) = summarized();
    assert_eq!(core.db().public_report(ID).unwrap().unwrap().markdown, SUMMARY);
    assert!(core.meeting_detail(ID).unwrap().unwrap().corrected_report.is_none());
}

#[test]
fn a_replacing_decision_corrected_is_quoted_corrected() {
    let (core, project) = in_a_project();
    let earlier = decisions(&core)[0].0;
    core.db()
        .save_summary(&NewSummary {
            meeting_id: "later",
            scope: &Default::default(),
            markdown: SUMMARY,
            provider: None,
            model: None,
            decisions: &["Décaler au 12 janvier".into()],
            actions: &[],
            continued: &[],
            replaced: &[ReplacedDecision { id: earlier, by: "Décaler au 12 janvier".into() }],
            chapters: &[],
            suggestions: &[],
            decision_sources: &[],
            action_sources: &[],
            mentions: &[],
        })
        .unwrap();
    let later = core.db().decisions("later").unwrap()[0].id;
    core.update_decision(later, "Décaler au 19 janvier").unwrap();
    let by =
        |core: &Core| core.db().list_decisions(None, Some(project)).unwrap().into_iter().find(|d| d.id == earlier).unwrap().replaced_by;
    assert_eq!(by(&core), s("Décaler au 19 janvier"));
    core.db()
        .save_summary(&NewSummary {
            meeting_id: "later",
            scope: &Default::default(),
            markdown: SUMMARY,
            provider: None,
            model: None,
            decisions: &["Décaler au 12 janvier".into()],
            actions: &[],
            continued: &[],
            replaced: &[ReplacedDecision { id: earlier, by: "Décaler au 12 janvier".into() }],
            chapters: &[],
            suggestions: &[],
            decision_sources: &[],
            action_sources: &[],
            mentions: &[],
        })
        .unwrap();
    assert_eq!(by(&core), s("Décaler au 19 janvier"), "written again: still the corrected words");
}

#[test]
fn an_edit_queues_the_automatic_export_and_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let (core, paul, _) = summarized();
    let mut settings = core.settings();
    settings.privacy.auto_export_dir = Some(dir.path().display().to_string());
    core.save_settings(settings).unwrap();
    let pending = || core.db().has_job(JobKind::Export, ID, &["pending"]).unwrap();
    let mut events = core.subscribe();
    core.update_action(paul, Some("Rappeler le prestataire"), None, None).unwrap();
    assert!(pending());
    let mut seen = vec![];
    while let Ok(e) = events.try_recv() {
        seen.push(e);
    }
    assert!(seen.iter().any(|e| matches!(e, crate::events::CoreEvent::MeetingsChanged)), "{seen:?}");
    assert!(seen.iter().any(|e| matches!(e, crate::events::CoreEvent::Report { .. })), "{seen:?}");
}

// ---------------------------------------------------------------- the inputs

#[test]
fn edits_work_on_a_confidential_meeting_and_are_refused_while_listening() {
    let (core, paul, _) = summarized();
    core.db().with(|c| c.execute("UPDATE meetings SET confidential=1", [])).unwrap();
    core.update_action(paul, Some("Rappeler le prestataire"), None, None).unwrap();
    let decision = decisions(&core)[0].0;
    core.db().with(|c| c.execute("UPDATE meetings SET status='live'", [])).unwrap();
    let live = "réunion en cours d'écoute : corrigez les actions et les décisions une fois l'écoute arrêtée";
    let error = |r: anyhow::Result<()>| format!("{:#}", r.unwrap_err());
    assert_eq!(error(core.update_action(paul, Some("x"), None, None)), live);
    assert_eq!(error(core.update_decision(decision, "x")), live);
    assert_eq!(error(core.remove_action(paul)), live);
}

#[test]
fn inputs_are_checked() {
    let (core, paul, _) = summarized();
    let decision = decisions(&core)[0].0;
    let error = |r: anyhow::Result<()>| format!("{:#}", r.unwrap_err());
    assert_eq!(error(core.update_action(paul, Some("  "), None, None)), "le texte est vide");
    assert_eq!(error(core.update_decision(decision, "\n")), "le texte est vide");
    assert_eq!(error(core.update_action(paul, None, None, Some("vendredi"))), "échéance attendue sous la forme AAAA-MM-JJ");
    assert_eq!(error(core.update_action(paul, None, None, Some("2026-02-30"))), "échéance attendue sous la forme AAAA-MM-JJ");
    assert!(core.update_action(paul, Some(&"a".repeat(5001)), None, None).is_err());
    assert!(core.update_action(paul, None, Some(&"a".repeat(201)), None).is_err());
    assert_eq!(error(core.update_action(999, Some("x"), None, None)), "action introuvable");
    assert_eq!(error(core.update_decision(999, "x")), "décision introuvable");
    assert_eq!(error(core.remove_action(999)), "action introuvable");
    core.update_action(paul, Some("Rappeler\nle prestataire "), None, None).unwrap();
    assert_eq!(texts(&core)[0], "Rappeler le prestataire");
}
