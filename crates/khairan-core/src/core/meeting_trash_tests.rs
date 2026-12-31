#![cfg(test)]
//! The meetings' trash (#1258, D-022): a trashed meeting is invisible to every reader, nothing
//! about it can be written or sent, and restoring gives it back intact. Invented data only.

use super::Core;
use crate::Db;
use crate::api::dispatch;
use crate::db::NewSegment;
use crate::model::*;
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// A word every text of the trashed meeting holds, and nothing else does.
const MARK: &str = "Zibeline";
const TRASHED: &str = "2026-03-12-1000-atelier-zibeline";
const OTHER: &str = "2026-03-13-1000-point-cygne";
const UNKNOWN: &str = "2000-01-01-0000-rien";

fn core() -> Core {
    let core = Core::new(Db::open_in_memory().unwrap(), Default::default()).unwrap();
    let mut s = core.settings();
    s.privacy.confidential_local_summary = false;
    s.report.auto_summary = false;
    core.save_settings(s).unwrap();
    core
}

fn meeting(core: &Core, id: &str, title: &str, status: &str, project_id: Option<i64>) {
    core.db()
        .insert_meeting(&Meeting {
            id: id.into(),
            title: Some(title.into()),
            title_source: Some("user".into()),
            started_at: format!("{}T10:00:00+01:00", &id[..10]),
            ended_at: None,
            status: status.into(),
            confidential: false,
            agent_provider: None,
            agent_session_id: None,
            correlation: None,
            call_app: None,
            project_id,
        })
        .unwrap();
}

fn say(core: &Core, meeting_id: &str, text: &str) -> i64 {
    core.db()
        .insert_segment(&NewSegment {
            meeting_id: meeting_id.into(),
            ts: "2026-03-12T10:01:00+01:00".into(),
            t0: Some(60.0),
            t1: Some(64.0),
            channel: "them".into(),
            speaker: "Eux-1".into(),
            text: text.into(),
            private: false,
            is_echo: false,
        })
        .unwrap()
        .id
}

/// Ids of what hangs on the trashed meeting.
struct Rich {
    project: i64,
    segment: i64,
    note: i64,
    action: i64,
    decision: i64,
    extract: i64,
    context_file: i64,
    /// A note outside meetings that cites the meeting.
    memo: i64,
}

fn rich(core: &Core) -> Rich {
    let db = core.db();
    let project = core.create_project("Cygne").unwrap().project.id;
    meeting(core, TRASHED, "Atelier Zibeline", "done", Some(project));
    meeting(core, OTHER, "Point Cygne", "done", Some(project));
    say(core, OTHER, "Rien à signaler sur le budget.");
    let segment = say(core, TRASHED, "La Zibeline valide le budget du lutin.");
    db.rename_speaker(TRASHED, "Eux-1", "Zibeline Martin").unwrap();
    db.save_report(
        TRASHED,
        "# Atelier Zibeline\n\n## Décisions\n- Geler la Zibeline\n\n## Actions\n- [ ] Zibeline Martin : écrire à la Zibeline\n",
        None,
        None,
        false,
    )
    .unwrap();
    db.save_report(TRASHED, &db.get_report(TRASHED).unwrap().unwrap().markdown, None, None, false).unwrap();
    db.with(|c| {
        c.execute("INSERT INTO actions (meeting_id, owner, text) VALUES (?1, 'Eux-1', 'écrire à la Zibeline')", [TRASHED])?;
        c.execute(
            "INSERT INTO decisions (meeting_id, text, created_at) VALUES (?1, 'Geler la Zibeline', '2026-03-12T11:00:00Z')",
            [TRASHED],
        )?;
        c.execute(
            "INSERT INTO decisions (meeting_id, text, created_at, replaced_in, replaced_by, replaced_at) \
             VALUES (?1, 'Ancien budget', '2026-03-13T11:00:00Z', ?2, 'la Zibeline le gèle', '2026-03-13T11:00:00Z')",
            [OTHER, TRASHED],
        )
    })
    .unwrap();
    let note = core.add_note(TRASHED, "Note Zibeline").unwrap().id;
    core.set_meeting_tags(TRASHED, &["zibeline".into()]).unwrap();
    db.set_participants(TRASHED, &[crate::planning::Participant { name: "Zibeline Durand".into(), email: None, source: "manual".into() }])
        .unwrap();
    db.set_meeting_context(TRASHED, "Contexte Zibeline", None).unwrap();
    let context_file = db.add_context_file(TRASHED, "zibeline.txt", "text", 8, "Zibeline", false).unwrap();
    db.set_meeting_event(TRASHED, Some("event-zibeline"), Some("series-zibeline"), Some("Atelier Zibeline")).unwrap();
    let extract = core.create_extract(TRASHED, &[segment], None, Some("Extrait Zibeline")).unwrap().id;
    db.keep_meeting_audio(TRASHED).unwrap();
    let action = db.list_actions(&ActionFilter::default()).unwrap().iter().find(|a| a.meeting_id == TRASHED).unwrap().id;
    db.set_action_status(action, "done").unwrap();
    let decision = db.list_decisions(None, None).unwrap().iter().find(|d| d.meeting_id == TRASHED).unwrap().id;
    let memo = core
        .create_memo(super::memos::MemoInput {
            title: Some("Suivi".into()),
            body: Some(format!("[le point](steno:meeting/{TRASHED}) et [l'action](steno:action/{TRASHED}/{action})")),
            ..Default::default()
        })
        .unwrap()
        .id;
    Rich { project, segment, note, action, decision, extract, context_file, memo }
}

/// Every row of every table that names the meeting or hangs on it, `deleted_at` left out.
fn snapshot(core: &Core) -> BTreeMap<String, Vec<String>> {
    core.db()
        .with(|c| {
            let tables: Vec<String> = c
                .prepare("SELECT name FROM sqlite_schema WHERE type='table' AND name NOT LIKE 'sqlite_%' AND name NOT LIKE '%_fts%'")?
                .query_map([], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            let mut all = BTreeMap::new();
            for t in tables {
                // Jobs are cancelled by the trash and stay so; `runtime` marks the backups.
                if ["jobs", "runtime"].contains(&t.as_str()) {
                    continue;
                }
                let mut st = c.prepare(&format!("SELECT * FROM \"{t}\""))?;
                let columns: Vec<String> = st.column_names().map(|s| (*s).to_string()).collect();
                let mut rows = st.query([])?;
                let mut kept = vec![];
                while let Some(row) = rows.next()? {
                    let mut line = String::new();
                    for (i, name) in columns.iter().enumerate() {
                        // `source_rev` moves when a project forgets what it derived.
                        if name != "deleted_at" && name != "source_rev" {
                            line.push_str(&format!("{name}={:?};", row.get::<_, rusqlite::types::Value>(i)?));
                        }
                    }
                    // The question asked without a meeting is not part of it.
                    if !(t == "requests" && line.contains("meeting_id=Null")) {
                        kept.push(line);
                    }
                }
                kept.sort();
                all.insert(t, kept);
            }
            Ok(all)
        })
        .unwrap()
}

/// What the command answers, errors included, with the asked meeting id made anonymous.
async fn answer(core: &Core, cmd: &str, args: Value, id: &str) -> String {
    let out = match dispatch(core, cmd, args).await {
        Ok(v) => format!("ok {v}"),
        Err(e) => format!("err {e}"),
    };
    // A question about a meeting that does not exist is queued without one: only its own id and
    // time differ from a call to the other.
    let out = out.replace(id, "<id>");
    match out.strip_prefix("ok ").and_then(|v| serde_json::from_str::<Value>(v).ok()) {
        Some(Value::Object(mut o)) if cmd == "ask" => {
            o.remove("id");
            o.remove("created_at");
            format!("ok {}", Value::Object(o))
        }
        _ => out,
    }
}

/// Every command that lists or searches across meetings.
fn lists(r: &Rich) -> Vec<(&'static str, Value)> {
    let p = r.project;
    vec![
        ("list_meetings", json!({})),
        ("list_meetings", json!({ "filter": { "query": MARK } })),
        ("list_meetings", json!({ "filter": { "tag": "zibeline" } })),
        ("list_meetings", json!({ "filter": { "openActions": true } })),
        ("recent_requests", json!({ "limit": 50 })),
        ("list_tags", json!({})),
        ("search", json!({ "query": MARK })),
        ("list_actions", json!({})),
        ("list_decisions", json!({})),
        ("list_projects", json!({})),
        ("get_project", json!({ "id": p })),
        ("list_project_reports", json!({ "id": p })),
        ("export_project_markdown", json!({ "id": p })),
        ("preview_project_file", json!({ "id": p })),
        ("project_brief", json!({ "id": p })),
        ("meeting_brief", json!({ "eventId": "event-zibeline" })),
        ("suggest_projects", json!({})),
        ("find_people", json!({ "query": MARK })),
        ("list_extracts", json!({})),
        ("list_extracts", json!({ "projectId": p })),
        ("upcoming", json!({})),
        ("find_link_targets", json!({ "query": MARK })),
    ]
}

/// Every command that takes the id of a meeting or of something hanging on it, asked for `meeting`
/// and the ids of `r` moved by `shift` (0: the real ones).
fn by_id(r: &Rich, meeting: &str, shift: i64) -> Vec<(&'static str, Value)> {
    let m = meeting;
    vec![
        ("get_meeting", json!({ "id": m })),
        ("get_transcript", json!({ "id": m })),
        ("get_report_version", json!({ "id": m, "version": 1 })),
        ("get_meeting_context", json!({ "id": m })),
        ("get_meeting_audio", json!({ "id": m })),
        ("get_participants", json!({ "id": m })),
        ("list_chapters", json!({ "meetingId": m })),
        ("list_extract_suggestions", json!({ "meetingId": m })),
        ("list_extracts", json!({ "meetingId": m })),
        ("export_meeting", json!({ "id": m, "format": "markdown" })),
        ("get_extract", json!({ "id": r.extract + shift })),
        ("rename_meeting", json!({ "id": m, "title": "Autre" })),
        ("set_meeting_tags", json!({ "id": m, "tags": ["autre"] })),
        ("tag_meetings", json!({ "ids": [m], "add": ["autre"] })),
        ("set_confidential", json!({ "id": m, "on": true })),
        ("set_meeting_context", json!({ "id": m, "text": "Autre" })),
        ("set_meeting_project", json!({ "meetingId": m })),
        ("rename_speaker", json!({ "meetingId": m, "label": "Eux-1", "displayName": "Autre" })),
        ("add_note", json!({ "meetingId": m, "text": "Autre" })),
        ("edit_report", json!({ "id": m, "markdown": "# Autre" })),
        ("restore_report_version", json!({ "id": m, "version": 1 })),
        ("regenerate_report", json!({ "id": m })),
        ("report_now", json!({ "id": m })),
        ("correlate", json!({ "id": m })),
        ("check_actions", json!({ "meetingId": m })),
        ("resume_stopped_meeting", json!({ "id": m })),
        ("ask", json!({ "query": "Autre ?", "meetingId": m })),
        ("create_extract", json!({ "meetingId": m, "segmentIds": [r.segment + shift] })),
        ("attach_memo_to_meeting", json!({ "id": r.memo, "meetingId": m })),
        ("update_note", json!({ "id": r.note + shift, "text": "Autre" })),
        ("delete_note", json!({ "id": r.note + shift })),
        ("delete_segment", json!({ "id": r.segment + shift })),
        ("edit_segment", json!({ "id": r.segment + shift, "text": "Autre" })),
        ("set_action_status", json!({ "id": r.action + shift, "status": "open" })),
        ("update_action", json!({ "id": r.action + shift, "owner": "Autre" })),
        ("remove_action", json!({ "id": r.action + shift })),
        ("restore_action", json!({ "id": r.action + shift })),
        ("update_decision", json!({ "id": r.decision + shift, "text": "Autre" })),
        ("rename_extract", json!({ "id": r.extract + shift, "title": "Autre" })),
        ("delete_extract", json!({ "id": r.extract + shift })),
        ("set_keep_audio", json!({ "id": m, "on": false })),
        ("set_participants", json!({ "meetingId": m, "participants": [] })),
        ("add_context_file", json!({ "meetingId": m, "name": "a.txt", "dataBase64": "YQ==" })),
        ("mark_moment", json!({ "meetingId": m })),
        ("start_planned", json!({ "meetingId": m })),
        ("link_calendar_series", json!({ "meetingId": m, "link": true })),
        ("project_brief", json!({ "id": r.project, "meetingId": m })),
        ("meeting_brief", json!({ "meetingId": m })),
        ("suggest_project", json!({ "meetingId": m })),
        ("preview_share_selection", json!({ "selection": { "kind": "meetings", "ids": [m] }, "transcript": true })),
        ("export_meeting_file", json!({ "id": m, "transcript": true })),
        ("delete_context_file", json!({ "fileId": r.context_file + shift })),
    ]
}

#[tokio::test]
async fn a_trashed_meeting_is_invisible_to_every_reader_and_comes_back_intact() {
    let core = core();
    let r = rich(&core);
    for (cmd, args) in [("list_meetings", json!({})), ("search", json!({ "query": MARK })), ("list_actions", json!({}))] {
        assert!(answer(&core, cmd, args, "-").await.contains(MARK), "{cmd} sees the meeting before");
    }
    // Everything is read once first: what is cached must be forgotten too.
    for (cmd, args) in lists(&r) {
        answer(&core, cmd, args, "-").await;
    }
    let job = core.db().enqueue_job(JobKind::Report, Some(TRASHED), &json!({})).unwrap();
    let before = snapshot(&core);

    assert!(core.trash_meeting(TRASHED).unwrap().trashed);
    assert!(core.db().pending_jobs().unwrap().iter().all(|j| j.id != job), "its jobs are cancelled");
    assert!(core.db().enqueue_job(JobKind::Report, Some(TRASHED), &json!({})).is_err(), "and no new one starts");

    for (cmd, args) in lists(&r) {
        let got = answer(&core, cmd, args.clone(), "-").await;
        let got = got.to_lowercase();
        assert!(!got.contains(&MARK.to_lowercase()) && !got.contains(TRASHED), "{cmd} {args}: {got}");
    }
    let links =
        json!({ "links": [{ "kind": "meeting", "target": TRASHED }, { "kind": "action", "target": format!("{TRASHED}/{}", r.action) }] });
    let resolved = dispatch(&core, "resolve_links", links).await.unwrap();
    assert!(resolved.as_array().unwrap().iter().all(|l| l["status"] == json!("deleted")), "{resolved}");

    let mut differ = vec![];
    for (trashed, unknown) in by_id(&r, TRASHED, 0).into_iter().zip(by_id(&r, UNKNOWN, 1_000_000)) {
        let expected = answer(&core, unknown.0, unknown.1, UNKNOWN).await;
        let got = answer(&core, trashed.0, trashed.1, TRASHED).await;
        if got != expected {
            differ.push(format!("{}: {got}\n      unknown: {expected}", trashed.0));
        }
    }
    assert!(differ.is_empty(), "answers unlike an unknown meeting:\n{}", differ.join("\n"));

    assert_eq!(core.restore_meeting(TRASHED).unwrap().id, TRASHED);
    let after = snapshot(&core);
    let changed: Vec<_> = before
        .iter()
        .filter(|(table, rows)| &after[*table] != *rows)
        .map(|(table, rows)| format!("{table}\n  before {rows:?}\n  after  {:?}", after[table]))
        .collect();
    assert!(changed.is_empty(), "not as it was:\n{}", changed.join("\n"));
}

#[test]
fn people_known_only_from_a_trashed_meeting_are_forgotten_until_it_is_restored() {
    let core = core();
    rich(&core);
    // The « @ » menu caches the names.
    let known = |core: &Core| !core.find_link_targets_for(None, "zibeline", Some(&[LinkKind::Person]), None, None).unwrap().is_empty();
    assert!(known(&core));
    core.trash_meeting(TRASHED).unwrap();
    assert!(!known(&core), "the cache of names is read again");
    core.restore_meeting(TRASHED).unwrap();
    assert!(known(&core));
}

/// A database on disk, so that run and cache folders and backups behave as in the app.
fn trashed_long_ago(core: &Core, id: &str, days: i64) {
    let at = jiff::Timestamp::now().checked_sub(jiff::SignedDuration::from_hours(days * 24)).unwrap().to_string();
    core.db().with(|c| c.execute("UPDATE meetings SET deleted_at=?2 WHERE id=?1", [id, &at])).unwrap();
}

fn count(core: &Core, sql: &str) -> i64 {
    core.db().with(|c| c.query_row(sql, [], |r| r.get(0))).unwrap()
}

#[test]
fn after_30_days_the_maintenance_pass_deletes_for_good_without_a_word() {
    let core = core();
    rich(&core);
    core.trash_meeting(TRASHED).unwrap();
    let run = crate::paths::meeting_subdir(&crate::paths::runs_dir(), TRASHED).unwrap();
    std::fs::create_dir_all(&run).unwrap();
    trashed_long_ago(&core, TRASHED, 29);
    assert!(crate::maintenance::run_once(&core.inner).is_empty());
    assert_eq!(core.list_trashed_meetings(None, None).unwrap().total, 1, "not yet");

    let mut events = core.subscribe();
    trashed_long_ago(&core, TRASHED, 30);
    assert!(crate::maintenance::run_once(&core.inner).is_empty());
    assert_eq!(core.list_trashed_meetings(None, None).unwrap().total, 0);
    assert_eq!(count(&core, "SELECT COUNT(*) FROM segments WHERE meeting_id LIKE '%zibeline'"), 0);
    assert!(!run.exists(), "its folders go with it");
    let notified = std::iter::from_fn(|| events.try_recv().ok()).any(|e| matches!(e, crate::events::CoreEvent::Notify { .. }));
    assert!(!notified);
}

#[test]
fn the_retentions_keep_applying_in_the_trash() {
    for project_only in [false, true] {
        let core = core();
        let r = rich(&core);
        core.trash_meeting(TRASHED).unwrap();
        if project_only {
            core.set_project_settings(r.project, &ProjectSettings { retention_days: Some(7), ..Default::default() }).unwrap();
        } else {
            let mut s = core.settings();
            s.privacy.transcript_retention_days = Some(7);
            core.save_settings(s).unwrap();
        }
        assert!(crate::maintenance::run_once(&core.inner).is_empty());
        core.restore_meeting(TRASHED).unwrap();
        assert!(core.db().segments(TRASHED, true, true).unwrap().is_empty(), "project: {project_only}");
        assert!(core.db().any_meeting_audio(TRASHED).unwrap().is_none(), "the kept audio follows (D-004)");
    }
}

#[test]
fn emptying_the_trash_and_deleting_everything_leave_nothing() {
    let core = core();
    rich(&core);
    meeting(&core, "2026-03-14-1000-autre", "Autre", "done", None);
    core.trash_meeting(TRASHED).unwrap();
    core.trash_meeting("2026-03-14-1000-autre").unwrap();
    assert!(core.permanently_delete_meeting(OTHER).is_err(), "only from the trash");
    core.permanently_delete_meeting("2026-03-14-1000-autre").unwrap();
    assert_eq!(core.empty_meeting_trash().unwrap(), 1);
    assert_eq!(count(&core, "SELECT COUNT(*) FROM meetings"), 1);

    core.trash_meeting(OTHER).unwrap();
    core.delete_all_data().unwrap();
    assert_eq!(count(&core, "SELECT COUNT(*) FROM meetings"), 0);
}

#[test]
fn the_deletion_commands_still_delete_a_trashed_meeting_for_good() {
    let core = core();
    rich(&core);
    core.trash_meeting(TRASHED).unwrap();
    let ids = [TRASHED.to_string()];
    assert_eq!(core.preview_delete_meetings(&ids).unwrap().deleted, ids, "`khairan meetings delete`");
    assert_eq!(core.delete_meetings(&ids).unwrap().deleted, ids);
    assert_eq!(count(&core, "SELECT COUNT(*) FROM meetings WHERE deleted_at IS NOT NULL"), 0);
}

#[test]
fn several_meetings_go_and_come_back_with_one_event_each_way() {
    let core = core();
    rich(&core);
    meeting(&core, "2026-03-14-1000-prevue", "Prévue", "planned", None);
    meeting(&core, "2026-03-15-1000-ecoute", "Écoute", "live", None);
    let ids: Vec<String> = [TRASHED, OTHER, "2026-03-14-1000-prevue", "2026-03-15-1000-ecoute", UNKNOWN].map(String::from).to_vec();
    let mut events = core.subscribe();
    let out = core.trash_meetings(&ids).unwrap();
    assert_eq!(out.deleted, [TRASHED, OTHER]);
    assert_eq!(out.skipped.len(), 3);
    let changed = |events: &mut tokio::sync::broadcast::Receiver<crate::events::CoreEvent>| {
        std::iter::from_fn(|| events.try_recv().ok()).filter(|e| matches!(e, crate::events::CoreEvent::MeetingsChanged)).count()
    };
    assert_eq!(changed(&mut events), 1);
    assert_eq!(core.trash_meetings(&ids).unwrap().deleted, Vec::<String>::new(), "already there");

    let back = core.restore_meetings(&ids).unwrap();
    assert_eq!(back.restored, [TRASHED, OTHER]);
    assert_eq!(back.not_found.len(), 3);
    assert_eq!(changed(&mut events), 1);
}

#[test]
fn a_meeting_being_listened_to_is_refused_and_a_blank_planned_one_is_removed() {
    let core = core();
    meeting(&core, "2026-03-15-1000-ecoute", "Écoute", "live", None);
    assert!(core.trash_meeting("2026-03-15-1000-ecoute").is_err());

    meeting(&core, "2026-03-14-1000-vide", "Prévue", "planned", None);
    assert!(!core.trash_meeting("2026-03-14-1000-vide").unwrap().trashed);
    assert_eq!(count(&core, "SELECT COUNT(*) FROM meetings WHERE id LIKE '%vide'"), 0);

    meeting(&core, "2026-03-14-1000-notee", "Prévue", "planned", None);
    core.add_note("2026-03-14-1000-notee", "Ordre du jour").unwrap();
    assert!(core.trash_meeting("2026-03-14-1000-notee").unwrap().trashed);
}

#[test]
fn a_meeting_still_being_processed_stops_there_and_does_not_come_back_in_progress() {
    let core = core();
    meeting(&core, TRASHED, "Atelier", "processing", None);
    say(&core, TRASHED, "Bonjour.");
    core.db().enqueue_job(JobKind::Diarize, Some(TRASHED), &json!({})).unwrap();
    core.db().enqueue_job(JobKind::Report, Some(TRASHED), &json!({})).unwrap();
    core.trash_meeting(TRASHED).unwrap();
    assert!(core.db().pending_jobs().unwrap().is_empty());
    assert_eq!(core.restore_meeting(TRASHED).unwrap().status, "done");
    assert!(core.db().pending_jobs().unwrap().is_empty(), "nothing is sent on the way back");
}

#[test]
fn a_project_deleted_or_made_confidential_reaches_its_meetings_of_the_trash() {
    let core = core();
    let r = rich(&core);
    core.trash_meeting(TRASHED).unwrap();
    core.set_project_settings(r.project, &ProjectSettings { confidential: true, ..Default::default() }).unwrap();
    core.delete_project(r.project, true).unwrap();
    assert_eq!(core.list_trashed_meetings(None, None).unwrap().total, 1, "it was already deleted: it stays in the trash");
    let back = core.restore_meeting(TRASHED).unwrap();
    assert_eq!((back.project_id, back.confidential), (None, true));
}

#[test]
fn a_project_deletion_can_send_its_meetings_to_the_trash() {
    let core = core();
    let r = rich(&core);
    core.delete_project_with(r.project, true, true).unwrap();
    assert_eq!(core.list_trashed_meetings(None, None).unwrap().total, 2);
    assert_eq!(core.restore_meeting(OTHER).unwrap().project_id, None);
}

#[tokio::test]
async fn the_automatic_export_goes_with_the_meeting_and_is_written_again() {
    let dir = tempfile::tempdir().unwrap();
    let core = core();
    let mut s = core.settings();
    s.privacy.auto_export_dir = Some(dir.path().display().to_string());
    core.save_settings(s).unwrap();
    rich(&core);
    crate::export::auto_export(core.db(), TRASHED, dir.path(), "fr").unwrap().unwrap();
    let file = dir.path().join(format!("{TRASHED}.md"));
    core.trash_meeting(TRASHED).unwrap();
    assert!(!file.exists());
    core.restore_meeting(TRASHED).unwrap();
    core.run_pending_jobs().await.unwrap();
    assert!(file.exists());
}

#[test]
fn importing_again_the_file_of_a_trashed_meeting_brings_it_back() {
    let core = core();
    rich(&core);
    let file = core.export_meeting_file(TRASHED, true, None).unwrap();
    core.trash_meeting(TRASHED).unwrap();
    let mut events = core.subscribe();
    let out = core.import_meeting_file(&file, None, &crate::share::ImportOptions::default()).unwrap();
    assert_eq!(out.meeting_id, TRASHED);
    assert_eq!(out.status, crate::share::ImportStatus::Existing);
    assert!(core.db().get_meeting(TRASHED).unwrap().is_some());
    let told = std::iter::from_fn(|| events.try_recv().ok()).any(|e| matches!(e, crate::events::CoreEvent::MeetingsChanged));
    assert!(told, "the lists show it again");
    assert_eq!(count(&core, "SELECT COUNT(*) FROM meetings"), 2, "no second copy");
}

#[test]
fn the_file_of_a_trashed_meeting_is_not_merged_into_another_one() {
    let core = core();
    rich(&core);
    let file = core.export_meeting_file(TRASHED, true, None).unwrap();
    core.trash_meeting(TRASHED).unwrap();
    let e = core.merge_meeting_file(&file, None, OTHER).unwrap_err().to_string();
    assert_eq!(e, "ce fichier est une réunion de la corbeille : restaurez-la d'abord");
    assert_ne!(crate::i18n_messages::localize("en", &e), e);
}
