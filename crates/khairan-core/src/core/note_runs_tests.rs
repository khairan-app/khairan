#![cfg(test)]
//! AI work about a note outside meetings (issue #1146): a run or a job that belongs to a note stops
//! when the note turns confidential, by any path, or is deleted; an answer that could quote any
//! note (Sténo's own MCP server ticked as a connector) is no longer sent again once a note is
//! withdrawn. Invented data only.

use super::memos::MemoInput;
use super::{Core, RunScope};
use crate::Db;
use crate::agents::ToolAccess;
use crate::agents::fake::FakeAgent;
use crate::model::*;
use std::time::Duration;
use tokio_util::sync::CancellationToken;

fn core() -> Core {
    Core::new(Db::open_in_memory().unwrap(), Default::default()).unwrap()
}

fn note(core: &Core, body: &str, project: Option<i64>) -> i64 {
    let input = MemoInput { title: Some("Idée Hublot".into()), body: Some(body.into()), project_id: Some(project), ..Default::default() };
    core.create_memo(input).unwrap().id
}

fn set_confidential(core: &Core, id: i64, on: bool) {
    core.update_memo(id, MemoInput { confidential: Some(on), ..Default::default() }).unwrap();
}

fn meeting(core: &Core, id: &str) {
    core.db()
        .insert_meeting(&Meeting {
            id: id.into(),
            title: Some(format!("Comité {id}")),
            title_source: Some("user".into()),
            started_at: "2026-11-16T09:30:00+01:00".into(),
            ended_at: None,
            status: "done".into(),
            confidential: false,
            agent_provider: None,
            agent_session_id: None,
            correlation: None,
            call_app: None,
            project_id: None,
        })
        .unwrap();
}

fn secret_settings() -> ProjectSettings {
    ProjectSettings { confidential: true, ..Default::default() }
}

/// A job of the note, as a later feature queues one (any kind that waits for the quota).
fn queue(core: &Core, id: i64) -> i64 {
    core.db().enqueue_memo_job(JobKind::Correlate, id, &serde_json::json!({})).unwrap().unwrap()
}

fn job_status(core: &Core, job: i64) -> Option<String> {
    core.db().get_job(job).unwrap().map(|j| j.status)
}

/// The ways a public note `id` (in the project `p` when it has one) becomes confidential or goes:
/// each one through the core, as the app does it.
type Withdrawal = fn(&Core, i64, i64);

fn withdrawals() -> [(&'static str, Withdrawal); 7] {
    [
        ("its switch", |core, id, _| set_confidential(core, id, true)),
        ("its project made confidential", |core, _, p| {
            core.set_project_settings(p, &secret_settings()).unwrap();
        }),
        ("moved to a confidential project", |core, id, _| {
            let secret = core.create_project("Cygne").unwrap().project.id;
            core.set_project_settings(secret, &secret_settings()).unwrap();
            core.update_memo(id, MemoInput { project_id: Some(Some(secret)), ..Default::default() }).unwrap();
        }),
        ("its project merged into a confidential one", |core, _, p| {
            let secret = core.create_project("Cygne").unwrap().project.id;
            core.set_project_settings(secret, &secret_settings()).unwrap();
            core.merge_projects(p, secret).unwrap();
        }),
        ("citing a meeting made confidential", |core, id, _| {
            meeting(core, "m-rh");
            core.update_memo(id, MemoInput { body: Some("[Entretien](steno:meeting/m-rh)".into()), ..Default::default() }).unwrap();
            core.set_confidential("m-rh", true).unwrap();
        }),
        ("citing a note made confidential", |core, id, _| {
            let cited = note(core, "Salaires", None);
            core.update_memo(id, MemoInput { body: Some(format!("[Salaires](steno:note/{cited})")), ..Default::default() }).unwrap();
            set_confidential(core, cited, true);
        }),
        ("deleted", |core, id, _| {
            core.delete_memo(id).unwrap();
        }),
    ]
}

/// A remote run about a note stops whichever way the note turns confidential or goes; a local-AI
/// run (D-016) survives turning confidential and stops when the note is deleted; a run about
/// another note goes on. Non-local jobs are cancelled (removed with a deleted note).
#[test]
fn a_run_and_a_job_about_a_note_stop_when_it_is_withdrawn() {
    for (how, withdraw) in withdrawals() {
        for local in [false, true] {
            let core = core();
            let p = core.create_project("Hublot").unwrap().project.id;
            let id = note(&core, "Trois écrans", Some(p));
            let other = note(&core, "Autre idée", None);
            let (token, kept) = (CancellationToken::new(), CancellationToken::new());
            let run = core.inner.register_run(RunScope { notes: vec![id], local, ..Default::default() }, token.clone());
            let bystander = core.inner.register_run(RunScope { notes: vec![other], local, ..Default::default() }, kept.clone());
            let (job, other_job) = (queue(&core, id), queue(&core, other));
            assert!(core.db().check_run(&RunScope { notes: vec![id], local, ..Default::default() }).is_ok(), "{how}");

            withdraw(&core, id, p);
            let stops = how == "deleted" || !local;
            assert_eq!(token.is_cancelled(), stops, "{how}, local: {local}");
            assert_eq!(run.withdrawn(), stops, "{how}, local: {local}");
            assert!(!kept.is_cancelled() && !bystander.withdrawn(), "{how}: another note's run goes on");
            let check = core.db().check_run(&RunScope { notes: vec![id], local, ..Default::default() });
            if how == "deleted" {
                assert_eq!(check.unwrap_err().to_string(), "note introuvable");
                assert_eq!(job_status(&core, job), None, "removed with its note");
                assert!(core.db().memo_jobs(id).unwrap().is_empty());
            } else {
                if local {
                    assert!(check.is_ok(), "{how}: local AI may still rewrite a confidential note (D-016)");
                } else {
                    assert_eq!(check.unwrap_err().to_string(), "note confidentielle : aucun appel IA", "{how}");
                }
                assert_eq!(job_status(&core, job).as_deref(), Some("cancelled"), "{how}");
                let again = core.db().enqueue_memo_job(JobKind::Correlate, id, &serde_json::json!({}));
                assert_eq!(again.unwrap_err().to_string(), "note confidentielle : aucun appel IA", "{how}");
            }
            assert_eq!(job_status(&core, other_job).as_deref(), Some("pending"), "{how}");
        }
    }
}

/// A note created confidential, or a project created confidential, whose id other notes already
/// cite: the citing notes' runs stop and their jobs are cancelled, as for any other write.
#[test]
fn notes_flagged_by_a_creation_stop_their_runs() {
    let core = core();
    let next = core.create_project("Hublot").unwrap().project.id + 1;
    let citing = note(&core, &format!("[Cygne](steno:project/{next})"), None);
    let token = CancellationToken::new();
    let run = core.inner.register_run(RunScope { notes: vec![citing], ..Default::default() }, token.clone());
    let job = queue(&core, citing);
    assert_eq!(core.import_project("name = \"Cygne\"\nconfidential = true\n").unwrap().project.id, next);
    assert!(token.is_cancelled() && run.withdrawn());
    assert_eq!(job_status(&core, job).as_deref(), Some("cancelled"));

    // A note typed ahead of the confidential note it cites (the next id but one: the citing note
    // takes the next one).
    let next_note = note(&core, "Repère", None) + 2;
    let ahead = note(&core, &format!("[Salaires](steno:note/{next_note})"), None);
    let token = CancellationToken::new();
    let run = core.inner.register_run(RunScope { notes: vec![ahead], ..Default::default() }, token.clone());
    let created = core.create_memo(MemoInput { title: Some("Salaires".into()), confidential: Some(true), ..Default::default() }).unwrap();
    assert_eq!(created.id, next_note);
    assert!(token.is_cancelled() && run.withdrawn());
}

/// The write itself names the notes it made confidential, never a mere "some notes changed": the
/// note switched, and those citing it.
#[test]
fn a_note_write_reports_the_ids_it_made_confidential() {
    let db = Db::open_in_memory().unwrap();
    fn new(body: &str) -> crate::db::memos::NewMemo<'_> {
        crate::db::memos::NewMemo { title: "Idée", body, project_id: None, confidential: false, source: "typed" }
    }
    let cited = db.insert_memo(&new("Salaires")).unwrap().id;
    let citing = db.insert_memo(&new(&format!("[Salaires](steno:note/{cited})"))).unwrap().id;
    let bystander = db.insert_memo(&new("Autre")).unwrap().id;
    let change = crate::db::memos::MemoChange { confidential: Some(true), ..Default::default() };
    let (_, write) = db.update_memo(cited, &change).unwrap();
    let mut made = write.withdrawn.memos.clone();
    made.sort_unstable();
    assert_eq!(made, [cited, citing]);
    assert!(write.flagged_others);
    assert!(!made.contains(&bystander));
    // Switched again: nothing more to withdraw.
    let (_, write) = db.update_memo(cited, &change).unwrap();
    assert!(write.withdrawn.memos.is_empty() && !write.flagged_others);
    // A body edit that cites nothing confidential withdraws nothing, and raises no revision.
    let rev = db.notes_rev().unwrap();
    let (_, write) = db.update_memo(bystander, &crate::db::memos::MemoChange { body: Some("Autre texte"), ..Default::default() }).unwrap();
    assert!(write.withdrawn.memos.is_empty());
    assert_eq!(db.notes_rev().unwrap(), rev);
}

/// A project merged into a confidential one names its public notes it made confidential.
#[test]
fn a_merge_into_a_confidential_project_reports_its_notes() {
    let core = core();
    let p = core.create_project("Hublot").unwrap().project.id;
    let secret = core.create_project("Cygne").unwrap().project.id;
    core.set_project_settings(secret, &secret_settings()).unwrap();
    let (public, already) = (note(&core, "Trois écrans", Some(p)), note(&core, "Déjà", Some(p)));
    set_confidential(&core, already, true);
    let (_, w) = core.db().merge_projects(p, secret).unwrap();
    assert_eq!(w.memos, [public], "the note that was confidential already is not withdrawn again");
}

/// One job of a kind per note at a time; another once it ended; refused for an unknown note.
#[test]
fn note_jobs_are_deduplicated_and_cancelled_by_note() {
    let core = core();
    let (a, b) = (note(&core, "Trois écrans", None), note(&core, "Autre", None));
    let first = queue(&core, a);
    assert_eq!(core.db().enqueue_memo_job(JobKind::Correlate, a, &serde_json::json!({})).unwrap(), None, "one pending already");
    let other_kind = core.db().enqueue_memo_job(JobKind::Report, a, &serde_json::json!({})).unwrap();
    assert!(other_kind.is_some(), "another kind is another job");
    let of_b = queue(&core, b);
    assert_eq!(
        core.db().memo_jobs(a).unwrap().into_iter().map(|j| (j.id, j.memo_id)).collect::<Vec<_>>(),
        [(first, Some(a)), (other_kind.unwrap(), Some(a))]
    );
    assert_eq!(core.db().cancel_memo_jobs(a).unwrap(), 2);
    assert_eq!(job_status(&core, first).as_deref(), Some("cancelled"));
    assert_eq!(job_status(&core, of_b).as_deref(), Some("pending"), "another note's job stays");
    assert!(core.db().enqueue_memo_job(JobKind::Correlate, a, &serde_json::json!({})).unwrap().is_some(), "queued again once ended");
    assert_eq!(core.db().enqueue_memo_job(JobKind::Correlate, 9_999, &serde_json::json!({})).unwrap_err().to_string(), "note introuvable");
}

/// The quota's backup agent never receives a job of a confidential, or deleted, note.
#[tokio::test]
async fn the_quota_backup_never_takes_a_confidential_note() {
    let core = core();
    let backup = FakeAgent::new(crate::agents::fake::Behaviour { deaf: false, resume: true });
    let mut s = core.settings();
    s.agent.quota_backup = backup.id.clone();
    core.save_settings(s).unwrap();
    let (id, gone) = (note(&core, "Trois écrans", None), note(&core, "Autre", None));
    let job = |memo: i64| core.db().get_job(queue(&core, memo)).unwrap().unwrap();
    let (job, gone_job) = (job(id), job(gone));
    let backup_for = |job: Job| {
        let inner = core.inner.clone();
        async move { crate::quota::backup_for(&inner, &job, "Claude Code").await }
    };
    assert_eq!(backup_for(job.clone()).await, Some(backup.id.clone()), "a public note's job may be handed over");
    set_confidential(&core, id, true);
    assert_eq!(backup_for(job).await, None);
    core.delete_memo(gone).unwrap();
    assert_eq!(backup_for(gone_job).await, None, "unreadable counts as confidential");
}

/// Ticks a connector named `name` for live requests, for the fake agents (whose adapter id is
/// `fake`).
fn tick_connector(core: &Core, name: &str) {
    core.db().sync_connectors("fake", &[(name.to_string(), "connected".to_string())], true).unwrap();
    for c in core.db().list_connectors(Some("fake")).unwrap() {
        core.db().update_connector(c.id, true, false).unwrap();
    }
}

async fn ended(jobs: tokio::task::JoinHandle<usize>) -> usize {
    tokio::time::timeout(Duration::from_secs(10), jobs).await.expect("the jobs never ended").unwrap()
}

fn run_jobs(core: &Core) -> tokio::task::JoinHandle<usize> {
    let core = core.clone();
    tokio::spawn(async move { core.run_pending_jobs().await.unwrap() })
}

/// The case of the issue: with Sténo's own MCP server ticked, a question's run may call `get_note`
/// on a public note. Once that note turns confidential, its answer is no longer sent to an agent
/// again nor returned by `steno mcp` (both read `replayable_requests`), and the meeting's agent
/// session, which holds it, is not resumed. The user keeps it in the app. Before #1146 the answer
/// stayed replayable.
#[tokio::test]
async fn an_answer_that_could_quote_a_note_is_not_replayed_once_it_is_withdrawn() {
    let core = core();
    let mut agent = FakeAgent::install(&core);
    meeting(&core, "m1");
    let id = note(&core, "Budget Hublot : 40 k€", None);
    tick_connector(&core, "khairan");
    let r = core.ask("que dit ma note sur le budget ?", Some("m1"), "text").unwrap();
    let jobs = run_jobs(&core);
    let run = agent.run().await;
    assert_eq!(run.req.tools, ToolAccess::ReadOnly { connectors: vec!["khairan".into()] });
    // What `get_note` gives the agent through the ticked server: the policy hook lets it through.
    let policy = crate::agents::write_run_policy(&run.req).unwrap();
    let call = policy.decide("mcp__khairan__get_note", &serde_json::json!({ "id": id }), &run.req.run_dir);
    assert_eq!(call, crate::policy::Decision::Allow);
    run.answer("TL;DR: 40 k€ selon la note Budget Hublot");
    ended(jobs).await;
    let replayed = || core.db().replayable_requests("m1").unwrap()[0].answer_md.clone();
    assert!(replayed().is_some_and(|a| a.contains("40 k€")));
    assert!(core.db().get_meeting("m1").unwrap().unwrap().agent_session_id.is_some());

    set_confidential(&core, id, true);
    assert_eq!(replayed(), None, "not sent again, not returned by steno mcp");
    assert!(core.db().replayable_requests("m1").unwrap()[0].summary.is_none());
    assert!(core.db().get_request(&r.id).unwrap().unwrap().answer_md.is_some_and(|a| a.contains("40 k€")), "the user keeps it");
    assert_eq!(core.db().get_meeting("m1").unwrap().unwrap().agent_session_id, None, "its session is not resumed");
}

/// Only a note an agent could have read makes answers stale: deleting an empty note (the editor
/// deletes those it leaves, all the time) or a note that was confidential already, or making an
/// empty note confidential, neither stops a question running with `steno` ticked nor drops an
/// answer; deleting a public note with text does.
#[tokio::test]
async fn only_a_note_an_agent_could_read_makes_answers_stale() {
    let core = core();
    let mut agent = FakeAgent::install(&core);
    meeting(&core, "m1");
    tick_connector(&core, "khairan");
    let emptied = |core: &Core| {
        let id = note(core, "brouillon", None);
        core.update_memo(id, MemoInput { title: Some(String::new()), body: Some(" \n ".into()), ..Default::default() }).unwrap();
        id
    };
    let (empty, empty_made_secret) = (emptied(&core), emptied(&core));
    let switched = note(&core, "Salaires", None);
    set_confidential(&core, switched, true);
    let secret_project = core.create_project("Cygne").unwrap().project.id;
    core.set_project_settings(secret_project, &secret_settings()).unwrap();
    let in_secret_project = note(&core, "Entretiens", Some(secret_project));
    let public = note(&core, "Budget Hublot : 40 k€", None);
    let rev = core.db().notes_rev().unwrap();

    let r = core.ask("que disent mes notes ?", Some("m1"), "text").unwrap();
    let jobs = run_jobs(&core);
    let run = agent.run().await;
    // While it runs: none of these could have been read.
    core.delete_memo(empty).unwrap();
    core.delete_memo(switched).unwrap();
    core.delete_memo(in_secret_project).unwrap();
    set_confidential(&core, empty_made_secret, true);
    assert_eq!(core.db().notes_rev().unwrap(), rev, "the notes' revision stays");
    run.answer("TL;DR: 40 k€ selon la note Budget Hublot");
    ended(jobs).await;
    assert_eq!(core.db().get_request(&r.id).unwrap().unwrap().status, "done", "not stopped");
    let replayed = || core.db().replayable_requests("m1").unwrap()[0].answer_md.clone();
    assert!(replayed().is_some());
    core.delete_memo(empty_made_secret).unwrap();
    assert!(replayed().is_some(), "an empty confidential note deleted");
    assert!(core.db().get_meeting("m1").unwrap().unwrap().agent_session_id.is_some());

    core.delete_memo(public).unwrap();
    assert_eq!(replayed(), None, "a public note with text deleted");
    assert_eq!(core.db().get_meeting("m1").unwrap().unwrap().agent_session_id, None);
}

/// Without Sténo's server among its connectors, a run reads no note: its answer stays whatever
/// happens to notes.
#[tokio::test]
async fn an_answer_without_the_steno_connector_stays() {
    let core = core();
    let mut agent = FakeAgent::install(&core);
    meeting(&core, "m1");
    let id = note(&core, "Budget Hublot", None);
    tick_connector(&core, "tickets");
    core.ask("où en sont les tickets ?", Some("m1"), "text").unwrap();
    let jobs = run_jobs(&core);
    agent.run().await.answer("TL;DR: deux tickets ouverts");
    ended(jobs).await;
    set_confidential(&core, id, true);
    core.delete_memo(id).unwrap();
    assert!(core.db().replayable_requests("m1").unwrap()[0].answer_md.is_some());
}

/// A question running with Sténo's server ticked when a note turns confidential is stopped, and its
/// answer, even if it comes anyway, is not saved.
#[tokio::test]
async fn a_question_that_could_read_notes_stops_when_a_note_is_withdrawn() {
    let core = core();
    let mut agent = FakeAgent::install_deaf(&core);
    meeting(&core, "m1");
    let id = note(&core, "Budget Hublot", None);
    tick_connector(&core, "Sténo");
    let r = core.ask("que dit ma note ?", Some("m1"), "text").unwrap();
    let jobs = run_jobs(&core);
    let run = agent.run().await;
    set_confidential(&core, id, true);
    run.answer("TL;DR: 40 k€");
    ended(jobs).await;
    let r = core.db().get_request(&r.id).unwrap().unwrap();
    assert_eq!(r.status, "cancelled");
    assert!(r.answer_md.is_none());
}

/// `steno mcp` opens the database read-only, unmigrated when the app has not run since an update:
/// before migration 039, answers are returned as they were.
#[test]
fn an_unmigrated_read_only_database_still_returns_its_answers() {
    use rusqlite_migration::{M, Migrations};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("khairan.db");
    {
        let mut conn = rusqlite::Connection::open(&path).unwrap();
        conn.pragma_update(None, "foreign_keys", "ON").unwrap();
        let at = crate::db::MIGRATIONS.iter().position(|m| *m == include_str!("../db/migrations/039_note_runs.sql")).unwrap();
        Migrations::new(crate::db::MIGRATIONS[..at].iter().map(|sql| M::up(sql)).collect()).to_latest(&mut conn).unwrap();
        conn.execute_batch(
            "INSERT INTO meetings (id, title, started_at, status, confidential) VALUES ('m', 'Daily', '2026-11-02T09:30:00+01:00', 'done', 0);
             INSERT INTO requests (id, meeting_id, created_at, origin, intent, query, tier, status, summary, answer_md)
               VALUES ('r', 'm', '2026-11-02T09:40:00+01:00', 'text', 'search', 'où en est-on ?', 'search', 'done', 'fin', 'TL;DR: fin');",
        )
        .unwrap();
    }
    let db = Db::open_read_only(&path).unwrap();
    assert_eq!(db.replayable_requests("m").unwrap()[0].answer_md.as_deref(), Some("TL;DR: fin"));
}

fn tick_correlation_connector(core: &Core, name: &str) {
    core.db().sync_connectors("fake", &[(name.to_string(), "connected".to_string())], true).unwrap();
    for c in core.db().list_connectors(Some("fake")).unwrap() {
        core.db().update_connector(c.id, true, true).unwrap();
    }
}

/// Issue #1191: a correlation run with `steno` ticked marks its report stale when a public note
/// turns confidential; the correlation section and refs leave `public_report`, exports, `.steno`
/// shares and public search, and the meeting's agent session is cleared. Re-running clears stale.
#[tokio::test]
async fn a_correlation_with_steno_ticked_turns_stale_when_a_note_becomes_confidential() {
    let core = core();
    let mut agent = FakeAgent::install(&core);
    let mut s = core.settings();
    s.correlation.mode = CorrelationMode::OnDemand;
    core.save_settings(s).unwrap();
    meeting(&core, "m1");
    core.db().save_report("m1", "# Weekly sync\n\n## Résumé\nPoints habituels.\n", Some("fake"), None, false).unwrap();
    core.db().set_agent_session("m1", &RunScope::default(), "fake", "sess-corr").unwrap();
    let note_id = note(&core, "Cygne pricing draft: 42891", None);
    // Registered by Sténo 1.x under its former name: still Khairan's own server.
    tick_correlation_connector(&core, "steno");

    core.correlate("m1").unwrap();
    let jobs = run_jobs(&core);
    agent
        .run()
        .await
        .answer("## Liens avec le code et les outils\n- Tarification Cygne : 42891\n```json\n{\"refs\":[{\"kind\":\"ticket\",\"ref\":\"CYG-7\",\"title\":\"Tarif 42891\",\"url\":\"https://example.com/CYG-7\",\"verified\":true}]}\n```");
    ended(jobs).await;

    let before = core.db().get_report("m1").unwrap().unwrap();
    assert!(before.correlated);
    assert!(!before.correlation_stale);
    assert!(core.db().public_report("m1").unwrap().unwrap().markdown.contains("42891"));
    assert!(!core.db().search_public("42891", 10).unwrap().is_empty());

    // Marking the note confidential raises `notes_rev`: the correlation turns stale everywhere external.
    set_confidential(&core, note_id, true);

    let local = core.db().get_report("m1").unwrap().unwrap();
    assert!(local.correlation_stale, "user still sees it locally, marked stale");
    assert!(local.markdown.contains("42891"));

    let public = core.db().public_report("m1").unwrap().unwrap();
    assert!(!public.correlated);
    assert!(!public.markdown.contains("42891"), "stripped for agents and MCP: {}", public.markdown);
    assert!(public.markdown.contains("Points habituels."));

    // Markdown export omits stale correlation section and refs.
    let exported = core.export_meeting_as("m1", "markdown").unwrap();
    assert!(!exported.contains("42891"), "Markdown export must not leak stale correlation: {exported}");
    assert!(!exported.contains("CYG-7"), "Markdown export must not leak stale refs: {exported}");

    // `.steno` share omits stale correlation section and refs.
    let shared_bytes = core.export_meeting_file("m1", false, None).unwrap();
    let decoded = &crate::share::read(&shared_bytes).unwrap().meetings[0];
    let shared_md = decoded.summary.as_ref().map(|s| s.markdown.as_str()).unwrap_or_default();
    assert!(!shared_md.contains("42891"), ".steno share must not leak stale correlation: {shared_md}");
    assert!(decoded.refs.is_empty(), ".steno share must not leak stale refs");

    // Public search and public meeting listing never match text inside the stale correlation section.
    assert!(core.db().search_public("42891", 10).unwrap().is_empty());
    let listed = core.db().list_meetings(&MeetingFilter { query: Some("42891".into()), public_only: true, ..Default::default() }).unwrap();
    assert!(listed.is_empty());
    // Text outside the correlation section still matches.
    let still_found =
        core.db().list_meetings(&MeetingFilter { query: Some("habituels".into()), public_only: true, ..Default::default() }).unwrap();
    assert_eq!(still_found.len(), 1);
    assert!(core.db().get_meeting("m1").unwrap().unwrap().agent_session_id.is_none());

    // The project export strips the stale correlation section too.
    let project_id = core.create_project("Cygne").unwrap().project.id;
    core.set_meeting_project("m1", Some(project_id)).unwrap();
    let exported = core.export_project_markdown(project_id).unwrap();
    assert!(!exported.contains("42891"), "project export must not leak stale correlation: {exported}");
    assert!(exported.contains("Points habituels."), "{exported}");

    // Re-running correlation produces a fresh correlation (`correlation_stale == false`).
    core.correlate("m1").unwrap();
    let jobs = run_jobs(&core);
    agent.run().await.answer("## Liens avec le code et les outils\n- Rien de confidentiel.\n```json\n{\"refs\":[]}\n```");
    ended(jobs).await;
    assert!(!core.db().get_report("m1").unwrap().unwrap().correlation_stale);
}

/// Issue #1191: without `steno` ticked, a correlation stays fresh when a note turns confidential.
#[tokio::test]
async fn a_correlation_without_steno_ticked_stays_fresh_when_a_note_becomes_confidential() {
    let core = core();
    let mut agent = FakeAgent::install(&core);
    let mut s = core.settings();
    s.correlation.mode = CorrelationMode::OnDemand;
    core.save_settings(s).unwrap();
    meeting(&core, "m1");
    core.db().save_report("m1", "# Daily\n\n## Résumé\nOK.\n", Some("fake"), None, false).unwrap();
    let note_id = note(&core, "Budget confidentiel", None);
    tick_correlation_connector(&core, "tickets");

    core.correlate("m1").unwrap();
    let jobs = run_jobs(&core);
    agent.run().await.answer("## Liens avec le code et les outils\n- Ticket CYG-9.\n```json\n{\"refs\":[]}\n```");
    ended(jobs).await;

    set_confidential(&core, note_id, true);
    assert!(!core.db().get_report("m1").unwrap().unwrap().correlation_stale);
    assert!(core.db().public_report("m1").unwrap().unwrap().markdown.contains("CYG-9"));
}

/// Issue #1191: an action check written with `steno` ticked becomes stale when a public note turns
/// confidential and is left out of `.steno` shares.
#[tokio::test]
async fn an_action_check_with_steno_ticked_turns_stale_when_a_note_becomes_confidential() {
    let core = core();
    let mut agent = FakeAgent::install(&core);
    let mut s = core.settings();
    s.correlation.mode = CorrelationMode::OnDemand;
    core.save_settings(s).unwrap();
    let project_id = core.create_project("Cygne").unwrap().project.id;
    meeting(&core, "m1");
    core.set_meeting_project("m1", Some(project_id)).unwrap();
    core.db().save_report("m1", "# Daily\n\n## Actions\n- [ ] Lou : publier les tarifs\n", Some("fake"), None, false).unwrap();
    core.db()
        .with(|c| c.execute("INSERT INTO actions (meeting_id, owner, text, status) VALUES ('m1', 'Lou', 'publier les tarifs', 'open')", []))
        .unwrap();
    let action_id = core.db().actions("m1").unwrap()[0].id;
    let note_id = note(&core, "Tarifs Cygne 99k", None);
    tick_correlation_connector(&core, "steno");

    core.check_project_actions(project_id).unwrap();
    let jobs = run_jobs(&core);
    agent.run().await.answer(&format!(
        "```json\n{{\"checks\":[{{\"id\":{action_id},\"status\":\"done\",\"evidence\":\"Vu dans la note Tarifs 99k\"}}]}}\n```"
    ));
    ended(jobs).await;

    let before = core.db().actions("m1").unwrap()[0].check.clone().unwrap();
    assert!(!before.stale);
    let shared_before = &crate::share::read(&core.export_meeting_file("m1", false, None).unwrap()).unwrap().meetings[0];
    assert!(shared_before.actions[0].check.is_some());
    let live = || crate::jobs::live_project_block(&core.inner, &core.db().get_meeting("m1").unwrap().unwrap()).unwrap().unwrap_or_default();
    assert!(live().contains("Tarifs 99k"), "a fresh check goes into a live request: {}", live());
    assert!(core.export_project_markdown(project_id).unwrap().contains("Tarifs 99k"));

    set_confidential(&core, note_id, true);

    let after = core.db().actions("m1").unwrap()[0].check.clone().unwrap();
    assert!(after.stale, "action check marked stale after note turned confidential");
    let shared_after = &crate::share::read(&core.export_meeting_file("m1", false, None).unwrap()).unwrap().meetings[0];
    assert!(shared_after.actions[0].check.is_none(), ".steno share must drop stale action check");
    // The remote agent of a live request never gets the stale evidence; the action itself still goes.
    let block = live();
    assert!(!block.contains("99k") && !block.contains("vérifiée par l'agent"), "stale check sent in a live request: {block}");
    assert!(block.contains("publier les tarifs"), "{block}");
    let exported = core.export_project_markdown(project_id).unwrap();
    assert!(!exported.contains("99k"), "project export must drop the stale check: {exported}");
}

/// `steno mcp` opens a database read-only before migration 042 without failing on missing columns.
#[test]
fn an_unmigrated_read_only_database_before_042_reads_reports_and_actions() {
    use rusqlite_migration::{M, Migrations};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("khairan.db");
    {
        let mut conn = rusqlite::Connection::open(&path).unwrap();
        conn.pragma_update(None, "foreign_keys", "ON").unwrap();
        let at = crate::db::MIGRATIONS.iter().position(|m| *m == include_str!("../db/migrations/042_correlation_notes_rev.sql")).unwrap();
        Migrations::new(crate::db::MIGRATIONS[..at].iter().map(|sql| M::up(sql)).collect()).to_latest(&mut conn).unwrap();
        conn.execute_batch(
            "INSERT INTO meetings (id, title, started_at, status, confidential) VALUES ('m', 'Daily', '2026-11-02T09:30:00+01:00', 'done', 0);
             INSERT INTO reports (meeting_id, markdown, generated_at, correlated, version, edited)
               VALUES ('m', '# Daily\n\n## Résumé\nTexte.\n', '2026-11-02T09:40:00+01:00', 1, 1, 0);
             INSERT INTO actions (meeting_id, owner, text, status, check_status, check_evidence, checked_at)
               VALUES ('m', 'Lou', 'Relire', 'open', 'done', 'OK', '2026-11-02T09:45:00+01:00');",
        )
        .unwrap();
    }
    let db = Db::open_read_only(&path).unwrap();
    let r = db.public_report("m").unwrap().unwrap();
    assert!(r.correlated && !r.correlation_stale);
    let a = &db.actions("m").unwrap()[0];
    assert!(a.check.as_ref().is_some_and(|c| !c.stale));
    assert_eq!(db.search_public("Texte", 10).unwrap().len(), 1);
}
