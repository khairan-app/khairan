#![cfg(test)]
//! The list of past requests (#1298): what it leaves out, its project filter and its pages.

use super::*;
use crate::Db;
use crate::model::{Meeting, ProjectSettings, Request};

fn core() -> Core {
    Core::new(Db::open_in_memory().unwrap(), Default::default()).unwrap()
}

fn meeting(core: &Core, id: &str, project_id: Option<i64>, confidential: bool) {
    core.db()
        .insert_meeting(&Meeting {
            id: id.into(),
            title: None,
            title_source: None,
            started_at: "2026-11-02T09:00:00+01:00".into(),
            ended_at: Some("2026-11-02T09:30:00+01:00".into()),
            status: "done".into(),
            confidential,
            agent_provider: None,
            agent_session_id: None,
            correlation: None,
            call_app: None,
            project_id,
        })
        .unwrap();
}

fn request(core: &Core, id: &str, meeting_id: Option<&str>, project_id: Option<i64>, created_at: &str, origin: &str) {
    core.db()
        .insert_request(&Request {
            id: id.into(),
            meeting_id: meeting_id.map(Into::into),
            created_at: created_at.into(),
            origin: origin.into(),
            intent: "history".into(),
            query: format!("question {id}"),
            context_seconds: None,
            tier: "search".into(),
            status: "done".into(),
            started_at: None,
            finished_at: None,
            error: None,
            summary: None,
            answer_md: Some("réponse".into()),
            tools_used: vec![],
            project_id,
            asked_about: None,
        })
        .unwrap();
}

fn ids(list: Vec<Request>) -> Vec<String> {
    list.into_iter().map(|r| r.id).collect()
}

/// It is refused without the agent. A question that only names a publication, or a place where one publishes, is not: it
/// would be left without its answer.
#[test]
fn only_an_order_to_publish_is_refused_at_once() {
    let core = core();
    let status = |query: &str| core.ask(query, None, "text").unwrap().status;
    for question in
        ["Qui envoie le devis ?", "Qu'est-ce que Paul a dit sur Slack ?", "Cherche sur Slack ce qu'a dit Paul", "Cherche poste de Karim"]
    {
        assert_eq!(status(question), "queued", "{question}");
    }
    for order in ["Envoie le devis à Paul", "Tu peux mettre ça sur Slack ?"] {
        assert_eq!(status(order), "refused", "{order}");
    }
}

#[test]
fn pages_give_every_request_once_even_with_the_same_time() {
    let core = core();
    let same = "2026-11-03T10:00:00+01:00";
    for i in 0..5 {
        request(&core, &format!("same{i}"), None, None, same, "text");
    }
    request(&core, "older", None, None, "2026-11-01T10:00:00+01:00", "text");
    request(&core, "newer", None, None, "2026-11-04T10:00:00+01:00", "text");
    let mut seen = vec![];
    let mut before: Option<String> = None;
    // One page more than needed: a page that came again would show in `seen`.
    for _ in 0..5 {
        let page = ids(core.recent_requests_page(2, None, before.as_deref()).unwrap());
        let Some(last) = page.last() else { break };
        before = Some(last.clone());
        seen.extend(page);
    }
    assert_eq!(seen, ["newer", "same4", "same3", "same2", "same1", "same0", "older"]);
    assert_eq!(ids(core.recent_requests(200).unwrap()), seen, "the same order without paging");
}

#[test]
fn filtered_by_project_keeps_its_questions_and_those_of_its_meetings() {
    let core = core();
    let project = core.create_project("Cygne").unwrap().project.id;
    meeting(&core, "in", Some(project), false);
    meeting(&core, "out", None, false);
    request(&core, "asked-from-project", None, Some(project), "2026-11-03T10:00:00+01:00", "text");
    request(&core, "asked-in-meeting", Some("in"), None, "2026-11-03T11:00:00+01:00", "text");
    request(&core, "other-meeting", Some("out"), None, "2026-11-03T12:00:00+01:00", "text");
    request(&core, "everywhere", None, None, "2026-11-03T13:00:00+01:00", "text");
    let of = |before| ids(core.recent_requests_page(200, Some(project), before).unwrap());
    assert_eq!(of(None), ["asked-in-meeting", "asked-from-project"]);
    assert_eq!(of(Some("asked-in-meeting")), ["asked-from-project"]);
}

#[test]
fn leaves_out_asides_confidential_and_trashed_meetings_and_confidential_projects() {
    let core = core();
    let project = core.create_project("Cygne").unwrap().project.id;
    let secret = core.create_project("Héron").unwrap().project.id;
    meeting(&core, "kept", Some(project), false);
    meeting(&core, "confidential", Some(project), true);
    meeting(&core, "trashed", Some(project), false);
    let at = "2026-11-03T10:00:00+01:00";
    request(&core, "shown", Some("kept"), None, at, "text");
    request(&core, "aside", Some("kept"), None, at, "hotkey");
    request(&core, "of-confidential", Some("confidential"), None, at, "text");
    request(&core, "of-trashed", Some("trashed"), None, at, "text");
    request(&core, "of-secret-project", None, Some(secret), at, "text");
    core.trash_meeting("trashed").unwrap();
    // The project is made confidential after its question was answered.
    core.set_project_settings(secret, &ProjectSettings { confidential: true, ..Default::default() }).unwrap();

    assert_eq!(ids(core.recent_requests(200).unwrap()), ["shown"]);
    assert_eq!(ids(core.recent_requests_page(200, Some(project), None).unwrap()), ["shown"]);
    assert!(core.recent_requests_page(200, Some(secret), None).unwrap().is_empty());
}
