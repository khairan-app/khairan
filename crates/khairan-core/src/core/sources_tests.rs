#![cfg(test)]
//! Sources of decisions and actions (issue #1099): the transcript sentences an item of a summary
//! comes from, saved with the summary and read back with the item. Never an aside, an echo or
//! another meeting's sentence; replaced by a summary written again (a matched or merged item keeps
//! its own row), kept by hand edits and confidentiality. A sentence that became an echo or was
//! deleted is left out, and a database not migrated yet (opened read-only by `steno mcp`) still
//! lists. Invented data only.

use super::chapters_tests::{ID, atlas, core, summarize};
use crate::Db;
use crate::agents::fake::FakeAgent;
use crate::db::NewSummary;
use crate::model::*;
use rusqlite::params;

fn link(db: &Db, table: &str, column: &str, item: i64, segment: i64) {
    db.with(|c| c.execute(&format!("INSERT INTO {table} ({column}, segment_id) VALUES (?1, ?2)"), params![item, segment])).unwrap();
}

/// The meeting of `atlas` with one decision (sourced by the third sentence) and one action
/// (sourced by the second then the first, inserted out of order).
fn sourced() -> (super::Core, Vec<Segment>) {
    let core = core();
    let s = atlas(&core, false);
    let db = core.db();
    db.replace_decisions_actions(
        ID,
        &["Décaler la mise en production au 12 janvier".into()],
        &[NewAction { owner: Some("Moi".into()), text: "Comparer le devis au budget".into(), due: None }],
    )
    .unwrap();
    let decision = db.decisions(ID).unwrap()[0].id;
    let action = db.actions(ID).unwrap()[0].id;
    link(db, "decision_sources", "decision_id", decision, s[2].id);
    link(db, "action_sources", "action_id", action, s[1].id);
    link(db, "action_sources", "action_id", action, s[0].id);
    (core, s)
}

#[test]
fn a_decision_and_an_action_read_back_with_their_sentences() {
    let (core, s) = sourced();
    let db = core.db();

    let decision = ItemSource { segment_ids: vec![s[2].id], t0: Some(85.0), t1: Some(89.0) };
    assert_eq!(db.decisions(ID).unwrap()[0].source, Some(decision.clone()));

    let action = ItemSource { segment_ids: vec![s[0].id, s[1].id], t0: Some(50.0), t1: Some(62.0) };
    assert_eq!(db.actions(ID).unwrap()[0].source, Some(action.clone()));

    assert_eq!(db.list_decisions(None, None).unwrap()[0].source, Some(decision));
    assert_eq!(db.list_actions(&Default::default()).unwrap()[0].source, Some(action));
}

#[test]
fn without_sources_nothing_is_added() {
    let core = core();
    atlas(&core, false);
    let db = core.db();
    db.replace_decisions_actions(ID, &["Décaler".into()], &[NewAction { text: "Comparer".into(), ..Default::default() }]).unwrap();

    let decision = db.decisions(ID).unwrap().remove(0);
    let action = db.actions(ID).unwrap().remove(0);
    assert_eq!((decision.source.as_ref(), action.source.as_ref()), (None, None));
    assert!(serde_json::to_value(&decision).unwrap().get("source").is_none());
    assert!(serde_json::to_value(&action).unwrap().get("source").is_none());
}

#[test]
fn a_sentence_marked_as_an_echo_or_deleted_is_left_out() {
    let (core, s) = sourced();
    let db = core.db();

    db.mark_echo(s[0].id).unwrap();
    let source = db.actions(ID).unwrap()[0].source.clone().unwrap();
    assert_eq!((source.segment_ids, source.t0, source.t1), (vec![s[1].id], Some(58.0), Some(62.0)));

    db.delete_segment(s[1].id).unwrap();
    assert_eq!(db.actions(ID).unwrap()[0].source, None, "no sentence left, no source");
    assert_eq!(db.list_actions(&Default::default()).unwrap()[0].source, None);
    assert!(db.decisions(ID).unwrap()[0].source.is_some(), "the decision's own sentence stays");
}

#[test]
fn an_unmigrated_read_only_database_still_lists() {
    use rusqlite_migration::{M, Migrations};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("khairan.db");
    {
        let mut conn = rusqlite::Connection::open(&path).unwrap();
        conn.pragma_update(None, "foreign_keys", "ON").unwrap();
        // Every migration before `033_summary_sources.sql` (found by content: later ones follow it), as the database of an
        // app not restarted yet.
        let at = crate::db::MIGRATIONS.iter().position(|m| *m == include_str!("../db/migrations/033_summary_sources.sql")).unwrap();
        Migrations::new(crate::db::MIGRATIONS[..at].iter().map(|sql| M::up(sql)).collect()).to_latest(&mut conn).unwrap();
        conn.execute_batch(
            "INSERT INTO meetings (id, title, started_at, status, confidential) VALUES ('m', 'Daily', '2026-11-02T09:30:00+01:00', 'done', 0);
             INSERT INTO decisions (id, meeting_id, text) VALUES (1, 'm', 'Livrer vendredi');
             INSERT INTO actions (id, meeting_id, text) VALUES (1, 'm', 'Publier la note');",
        )
        .unwrap();
    }
    let db = Db::open_read_only(&path).unwrap();
    let decisions = db.list_decisions(None, None).unwrap();
    let actions = db.list_actions(&Default::default()).unwrap();
    assert_eq!((decisions.len(), actions.len()), (1, 1));
    assert_eq!(db.decisions("m").unwrap().len(), 1);
    assert_eq!(db.actions("m").unwrap().len(), 1);
    assert!(decisions[0].source.is_none() && actions[0].source.is_none());
}

// ------------------------------------------------------------------ written with the summary

const DELAY: &str = "Décaler la mise en production au 12 janvier";
const COMPARE: &str = "Comparer le devis au budget";

fn action(text: &str) -> NewAction {
    NewAction { owner: Some("Moi".into()), text: text.into(), due: None }
}

/// Saves a summary of the meeting with these decisions and actions and their sources.
fn save(db: &Db, decisions: &[&str], decision_sources: &[Vec<i64>], actions: &[NewAction], action_sources: &[Vec<i64>]) {
    let decisions: Vec<String> = decisions.iter().map(|d| d.to_string()).collect();
    db.save_summary(&NewSummary {
        meeting_id: ID,
        scope: &Default::default(),
        markdown: "# Revue Atlas",
        provider: None,
        model: None,
        decisions: &decisions,
        actions,
        continued: &[],
        replaced: &[],
        chapters: &[],
        suggestions: &[],
        decision_sources,
        action_sources,
        mentions: &[],
    })
    .unwrap();
}

/// Each decision's id and sentences, in order.
fn decision_sources(db: &Db) -> Vec<(i64, String, Option<Vec<i64>>)> {
    db.decisions(ID).unwrap().into_iter().map(|d| (d.id, d.text, d.source.map(|s| s.segment_ids))).collect()
}

/// Each action's id and sentences, in order.
fn action_sources(db: &Db) -> Vec<(i64, String, Option<Vec<i64>>)> {
    db.actions(ID).unwrap().into_iter().map(|a| (a.id, a.text, a.source.map(|s| s.segment_ids))).collect()
}

/// The rows of `table` as stored, whether or not a reader would show them.
fn stored(db: &Db, table: &str) -> Vec<(i64, i64)> {
    db.with(|c| {
        let mut st = c.prepare(&format!("SELECT * FROM {table} ORDER BY 1, 2"))?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
    })
    .unwrap()
}

fn sentences(source: &[(i64, String, Option<Vec<i64>>)]) -> Vec<Option<Vec<i64>>> {
    source.iter().map(|(_, _, s)| s.clone()).collect()
}

#[test]
fn sources_are_saved_with_the_summary() {
    let core = core();
    let s = atlas(&core, false);
    let db = core.db();
    save(db, &[DELAY, COMPARE], &[vec![s[2].id], vec![s[1].id, s[0].id]], &[action(COMPARE)], &[vec![s[1].id]]);

    assert_eq!(sentences(&decision_sources(db)), [Some(vec![s[2].id]), Some(vec![s[0].id, s[1].id])]);
    assert_eq!(sentences(&action_sources(db)), [Some(vec![s[1].id])]);
}

#[test]
fn an_aside_an_echo_or_another_meetings_sentence_is_never_saved() {
    let core = core();
    let s = atlas(&core, false);
    let db = core.db();
    db.with(|c| {
        c.execute(
            "INSERT INTO meetings (id, title, started_at, status, confidential) VALUES ('autre', 'Point Nova', '2026-11-25T09:00:00+01:00', 'done', 0)",
            [],
        )
    })
    .unwrap();
    let elsewhere = db
        .insert_segment(&crate::db::NewSegment {
            meeting_id: "autre".into(),
            ts: "2026-11-25T09:00:10+01:00".into(),
            t0: Some(10.0),
            t1: Some(12.0),
            channel: "them".into(),
            speaker: "Eux-1".into(),
            text: "Ailleurs.".into(),
            private: false,
            is_echo: false,
        })
        .unwrap();
    db.mark_echo(s[0].id).unwrap();
    save(db, &[DELAY, COMPARE], &[vec![s[3].id, elsewhere.id, s[2].id], vec![s[3].id]], &[action(COMPARE)], &[vec![s[0].id, s[1].id]]);

    assert_eq!(sentences(&decision_sources(db)), [Some(vec![s[2].id]), None]);
    assert_eq!(sentences(&action_sources(db)), [Some(vec![s[1].id])]);
    let (decision, action) = (decision_sources(db)[0].0, action_sources(db)[0].0);
    assert_eq!(stored(db, "decision_sources"), [(decision, s[2].id)], "never stored, not only hidden");
    assert_eq!(stored(db, "action_sources"), [(action, s[1].id)]);
}

#[test]
fn a_summary_written_again_replaces_the_sources() {
    let core = core();
    let s = atlas(&core, false);
    let db = core.db();
    save(db, &[DELAY, COMPARE], &[vec![s[2].id], vec![s[0].id]], &[action(COMPARE)], &[vec![s[1].id]]);
    let (before_decisions, before_actions) = (decision_sources(db), action_sources(db));

    // The same decisions and action, reworded only by case: same rows, new sentences; the second
    // decision is given none.
    save(db, &[&DELAY.to_uppercase(), COMPARE], &[vec![s[4].id]], &[action(&COMPARE.to_lowercase())], &[vec![s[0].id, s[2].id]]);

    let (after_decisions, after_actions) = (decision_sources(db), action_sources(db));
    assert_eq!(after_decisions.iter().map(|d| d.0).collect::<Vec<_>>(), before_decisions.iter().map(|d| d.0).collect::<Vec<_>>());
    assert_eq!(after_actions[0].0, before_actions[0].0, "the matched action keeps its row");
    assert_eq!(sentences(&after_decisions), [Some(vec![s[4].id]), None]);
    assert_eq!(sentences(&after_actions), [Some(vec![s[0].id, s[2].id])]);
}

/// Review Focus 1: a decision or an action a merged `.steno` file added is left out of the replace;
/// the sources of the items after it still land on their own rows.
#[test]
fn a_merged_item_left_out_does_not_shift_the_sources() {
    let core = core();
    let s = atlas(&core, false);
    let db = core.db();
    db.with(|c| {
        c.execute_batch(&format!(
            "INSERT INTO decisions (meeting_id, text, merged_from) VALUES ('{ID}', 'Garder Postgres', 'share-1');
             INSERT INTO actions (meeting_id, text, status, merged_from) VALUES ('{ID}', 'Relancer Nova', 'open', 'share-1');"
        ))
    })
    .unwrap();
    save(
        db,
        &["Garder Postgres", DELAY],
        &[vec![s[0].id], vec![s[2].id]],
        &[action("Relancer Nova"), action(COMPARE)],
        &[vec![s[0].id], vec![s[1].id]],
    );

    let decisions = decision_sources(db);
    assert_eq!(
        decisions.iter().map(|d| (d.1.as_str(), d.2.clone())).collect::<Vec<_>>(),
        [("Garder Postgres", None), (DELAY, Some(vec![s[2].id]))]
    );
    let actions = action_sources(db);
    assert_eq!(
        actions.iter().map(|a| (a.1.as_str(), a.2.clone())).collect::<Vec<_>>(),
        [("Relancer Nova", None), (COMPARE, Some(vec![s[1].id]))]
    );
}

#[test]
fn a_users_action_keeps_its_sources_when_the_summary_gives_none() {
    let core = core();
    let s = atlas(&core, false);
    let db = core.db();
    let noted = db.add_action(ID, Some("Moi"), COMPARE, None).unwrap();
    link(db, "action_sources", "action_id", noted, s[0].id);

    save(db, &[], &[], &[action(COMPARE)], &[vec![]]);
    assert_eq!(action_sources(db), [(noted, COMPARE.to_string(), Some(vec![s[0].id]))]);

    save(db, &[], &[], &[action(COMPARE)], &[vec![s[4].id]]);
    assert_eq!(action_sources(db), [(noted, COMPARE.to_string(), Some(vec![s[4].id]))]);
}

#[tokio::test]
async fn hand_edits_restore_and_confidentiality_keep_the_sources() {
    let core = core();
    let s = atlas(&core, false);
    let db = core.db();
    save(db, &[DELAY], &[vec![s[2].id]], &[action(COMPARE)], &[vec![s[0].id, s[1].id]]);
    let (decisions, actions) = (decision_sources(db), action_sources(db));
    assert_eq!((sentences(&decisions), sentences(&actions)), (vec![Some(vec![s[2].id])], vec![Some(vec![s[0].id, s[1].id])]));

    core.edit_report(ID, "# Revue Atlas\n\nCorrigé à la main.").unwrap();
    assert_eq!((decision_sources(db), action_sources(db)), (decisions.clone(), actions.clone()));
    core.restore_report_version(ID, 1).unwrap();
    assert_eq!((decision_sources(db), action_sources(db)), (decisions.clone(), actions.clone()));
    core.set_confidential(ID, true).unwrap();
    assert_eq!((decision_sources(db), action_sources(db)), (decisions, actions));
}

#[tokio::test]
async fn deleting_sentences_or_the_meeting_removes_the_sources() {
    let core = core();
    let s = atlas(&core, false);
    let db = core.db();
    save(db, &[DELAY], &[vec![s[0].id, s[1].id]], &[action(COMPARE)], &[vec![s[0].id, s[1].id]]);
    let (decision, action) = (decision_sources(db)[0].0, action_sources(db)[0].0);

    core.delete_segment(s[0].id).unwrap();
    assert_eq!(sentences(&decision_sources(db)), [Some(vec![s[1].id])]);
    assert_eq!(sentences(&action_sources(db)), [Some(vec![s[1].id])]);
    assert_eq!(stored(db, "decision_sources"), [(decision, s[1].id)]);
    assert_eq!(stored(db, "action_sources"), [(action, s[1].id)]);

    core.delete_meeting(ID).unwrap();
    assert!(stored(db, "decision_sources").is_empty());
    assert!(stored(db, "action_sources").is_empty());
}

// ------------------------------------------------------------------ the summary job

/// A summary answer: `decisions`, `actions` and `moments` in its block.
fn block_answer(decisions: serde_json::Value, actions: serde_json::Value, moments: serde_json::Value) -> String {
    let block = serde_json::json!({ "decisions": decisions, "actions": actions, "topics": [], "moments": moments });
    format!("# Revue Atlas\n\n## En bref\n- Devis et date de mise en production.\n\n```json\n{block}\n```\n")
}

fn moments_with_items() -> serde_json::Value {
    serde_json::json!([
        { "from": "01:25", "title": "Décaler la mise en production", "item": "d1" },
        { "from": "00:50", "to": "00:58", "title": "Comparer le devis au budget", "item": "D2" },
        { "from": "00:58", "title": "Envoyer le devis", "item": " a1 " },
        { "from": "02:20", "title": "Sans item" },
        { "from": "01:32", "title": "Dans l'aparté", "item": "a1" },
        { "from": "02:20", "to": "00:50", "title": "À l'envers", "item": "d1" },
        { "from": "00:50", "title": "Hors liste", "item": "d3" },
        { "from": "00:50", "title": "Pas un texte", "item": 1 },
    ])
}

fn decisions_json() -> serde_json::Value {
    serde_json::json!(["Décaler la mise en production au 12 janvier", "Comparer le devis au budget"])
}

fn actions_json() -> serde_json::Value {
    serde_json::json!([{ "owner": "Moi", "text": "Envoyer le devis", "due": null, "continues": null }])
}

fn without_items(moments: &serde_json::Value) -> serde_json::Value {
    let mut moments = moments.clone();
    for m in moments.as_array_mut().unwrap() {
        m.as_object_mut().unwrap().remove("item");
    }
    moments
}

fn suggested(core: &super::Core) -> Vec<(String, Vec<i64>)> {
    core.list_extract_suggestions(ID).unwrap().into_iter().map(|x| (x.title, x.sentences.iter().map(|y| y.segment_id).collect())).collect()
}

#[tokio::test]
async fn an_agents_moments_become_sources_of_its_decisions_and_actions() {
    let core = core();
    let mut agent = FakeAgent::install(&core);
    let s = atlas(&core, false);
    let moments = moments_with_items();
    summarize(&core, &mut agent, &block_answer(decisions_json(), actions_json(), moments.clone())).await;

    let db = core.db();
    assert_eq!(sentences(&decision_sources(db)), [Some(vec![s[2].id]), Some(vec![s[0].id, s[1].id])]);
    assert_eq!(sentences(&action_sources(db)), [Some(vec![s[1].id])]);

    // The same moments are still suggested as extracts, item or not.
    let with = suggested(&core);
    assert!(!with.is_empty());
    let other = super::chapters_tests::core();
    let mut agent = FakeAgent::install(&other);
    atlas(&other, false);
    summarize(&other, &mut agent, &block_answer(decisions_json(), actions_json(), without_items(&moments))).await;
    assert_eq!(with, suggested(&other));
}

#[tokio::test]
async fn a_summary_without_items_leaves_no_source_and_regeneration_clears_them() {
    let core = core();
    let mut agent = FakeAgent::install(&core);
    atlas(&core, false);
    let moments = moments_with_items();
    summarize(&core, &mut agent, &block_answer(decisions_json(), actions_json(), moments.clone())).await;
    assert!(decision_sources(core.db()).iter().all(|d| d.2.is_some()));

    summarize(&core, &mut agent, &block_answer(decisions_json(), actions_json(), without_items(&moments))).await;
    let db = core.db();
    assert_eq!(sentences(&decision_sources(db)), [None, None]);
    assert_eq!(sentences(&action_sources(db)), [None]);

    // An older agent: no `moments` at all.
    let text = "# Revue Atlas\n\n## En bref\n- x\n\n```json\n{\"decisions\":[\"Décaler la mise en production au 12 janvier\"],\"actions\":[]}\n```\n";
    summarize(&core, &mut agent, text).await;
    assert_eq!(sentences(&decision_sources(db)), [None]);
}

#[tokio::test]
async fn a_continued_action_gets_no_source_and_the_others_do_not_shift() {
    let core = core();
    let mut agent = FakeAgent::install(&core);
    let s = atlas(&core, false);
    let db = core.db();
    let project = core.create_project("Cygne").unwrap().project.id;
    db.with(|c| c.execute("UPDATE meetings SET project_id = ?1 WHERE id = ?2", params![project, ID])).unwrap();
    db.insert_meeting(&Meeting {
        id: "earlier".into(),
        title: Some("Comité Cygne".into()),
        started_at: "2026-11-16T09:30:00+01:00".into(),
        ended_at: None,
        status: "done".into(),
        project_id: Some(project),
        ..db.get_meeting(ID).unwrap().unwrap()
    })
    .unwrap();
    db.replace_decisions_actions("earlier", &[], &[NewAction { owner: Some("Marie".into()), text: "Corriger APP-1234".into(), due: None }])
        .unwrap();
    let carried = db.actions("earlier").unwrap()[0].id;

    let actions = serde_json::json!([
        { "owner": "Marie", "text": "Corriger APP-1234", "due": "lundi", "continues": carried },
        { "owner": "Moi", "text": "Nouvelle", "due": null, "continues": null },
    ]);
    let moments = serde_json::json!([
        { "from": "00:50", "title": "Suite", "item": "a1" },
        { "from": "00:58", "title": "Nouvelle", "item": "a2" },
    ]);
    summarize(&core, &mut agent, &block_answer(serde_json::json!([]), actions, moments)).await;

    let new = db.actions(ID).unwrap();
    assert_eq!(new.iter().map(|a| a.text.as_str()).collect::<Vec<_>>(), ["Nouvelle"]);
    assert_eq!(new[0].source.as_ref().map(|x| x.segment_ids.clone()), Some(vec![s[1].id]));
    let kept = db.actions("earlier").unwrap();
    assert_eq!((kept.len(), kept[0].source.is_none()), (1, true), "the carried action gets none");
}

// ------------------------------------------------------------------ actions noted while listening

const SUPPLIER: &str = "Appeler le fournisseur";

/// A note of the notepad written at `at_s` seconds, with the action the user noted by the same words.
fn noted(db: &Db, text: &str, at_s: Option<f64>, private: bool) -> i64 {
    db.insert_note(&crate::db::NewNote { meeting_id: ID, text, source: "user", kind: NOTE_TEXT, at_s, private, ts: None }).unwrap();
    db.add_action(ID, Some("Moi"), text, None).unwrap()
}

#[test]
fn an_action_noted_while_listening_points_at_the_sentences_around_it() {
    let core = core();
    let s = atlas(&core, false);
    let db = core.db();
    // 70 s, 30 s either side: 40 to 100 s. The fourth sentence (92 s) is an aside, the last one (140 s) is too far.
    let id = noted(db, SUPPLIER, Some(70.0), false);

    save(db, &[], &[], &[], &[]);
    assert_eq!(action_sources(db), [(id, SUPPLIER.to_string(), Some(vec![s[0].id, s[1].id, s[2].id]))]);
}

#[test]
fn an_action_typed_after_the_meeting_or_in_an_aside_gets_none() {
    let core = core();
    atlas(&core, false);
    let db = core.db();
    noted(db, "Écrire le compte rendu", None, false);
    noted(db, "Prévenir Jade en privé", Some(70.0), true);

    save(db, &[], &[], &[], &[]);
    assert_eq!(sentences(&action_sources(db)), [None, None]);
}

#[test]
fn a_noted_action_keeps_the_summarys_range_when_it_has_one() {
    let core = core();
    let s = atlas(&core, false);
    let db = core.db();
    let id = noted(db, SUPPLIER, Some(70.0), false);

    save(db, &[], &[], &[action(SUPPLIER)], &[vec![s[4].id]]);
    assert_eq!(action_sources(db), [(id, SUPPLIER.to_string(), Some(vec![s[4].id]))]);
}
