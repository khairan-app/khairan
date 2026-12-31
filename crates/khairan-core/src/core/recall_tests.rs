//! The recall before a planned meeting (#1722), on made-up meetings.

use crate::Db;
use crate::core::Core;
use crate::db::NewSegment;
use crate::model::*;
use crate::planning::Participant;

const WEEKLY: &str = "series-weekly";

fn core() -> Core {
    Core::new(Db::open_in_memory().unwrap(), Default::default()).unwrap()
}

/// A meeting on the `day` of November 2026 at `hour`, of the calendar `series` if any.
fn meeting(core: &Core, id: &str, day: u8, hour: u8, status: &str, series: Option<&str>, invited: &[&str]) {
    let db = core.db();
    db.insert_meeting(&Meeting {
        id: id.into(),
        title: Some(format!("Weekly {id}")),
        title_source: Some("user".into()),
        started_at: format!("2026-11-{day:02}T{hour:02}:00:00+01:00"),
        ended_at: None,
        status: status.into(),
        confidential: false,
        agent_provider: None,
        agent_session_id: None,
        correlation: None,
        call_app: None,
        project_id: None,
    })
    .unwrap();
    if let Some(series) = series {
        db.set_meeting_event(id, Some(&format!("event-{id}")), Some(series), Some("Weekly")).unwrap();
    }
    let invited: Vec<Participant> =
        invited.iter().map(|n| Participant { name: (*n).into(), email: None, source: "calendar".into() }).collect();
    db.set_participants(id, &invited).unwrap();
}

/// One decision and one open action, named after the meeting.
fn outcome(core: &Core, id: &str) {
    core.db()
        .replace_decisions_actions(
            id,
            &[format!("Decision of {id}")],
            &[NewAction { owner: Some("Nora".into()), text: format!("Action of {id}"), due: None }],
        )
        .unwrap();
}

fn recall(core: &Core, id: &str) -> ProjectBrief {
    core.meeting_brief(Some(id), None).unwrap()
}

fn from(b: &ProjectBrief) -> Option<&str> {
    b.last_meeting.as_ref().map(|m| m.id.as_str())
}

fn actions(b: &ProjectBrief) -> Vec<&str> {
    b.actions.iter().map(|a| a.text.as_str()).collect()
}

fn decisions(b: &ProjectBrief) -> Vec<&str> {
    b.decisions.iter().map(|d| d.text.as_str()).collect()
}

#[test]
fn a_meeting_without_a_project_recalls_the_previous_one_of_its_series() {
    let core = core();
    meeting(&core, "w1", 9, 10, "done", Some(WEEKLY), &[]);
    meeting(&core, "w2", 16, 10, "done", Some(WEEKLY), &[]);
    meeting(&core, "other", 20, 10, "done", Some("series-other"), &[]);
    meeting(&core, "next", 23, 10, "planned", Some(WEEKLY), &[]);
    // Held after the one being prepared: not a previous one.
    meeting(&core, "later", 30, 10, "done", Some(WEEKLY), &[]);
    for id in ["w1", "w2", "other", "later"] {
        outcome(&core, id);
    }
    core.db().save_report("w2", "# Weekly\n\n## Questions ouvertes\n- Who books the room?\n", None, None, false).unwrap();

    let b = recall(&core, "next");
    assert_eq!(from(&b), Some("w2"));
    assert_eq!(decisions(&b), ["Decision of w2"]);
    assert_eq!(b.questions, "- Who books the room?");
    assert!(!b.same_invitees, "found by its series");
    // Nothing still open is hidden: the older meetings of the series keep theirs.
    assert_eq!(actions(&b), ["Action of w2", "Action of w1"]);

    let done = b.actions[1].id;
    core.db().set_action_status(done, "done").unwrap();
    assert_eq!(actions(&recall(&core, "next")), ["Action of w2"]);
}

#[test]
fn two_meetings_of_a_series_on_the_same_day() {
    let core = core();
    meeting(&core, "morning", 16, 9, "done", Some(WEEKLY), &[]);
    meeting(&core, "noon", 16, 12, "planned", Some(WEEKLY), &[]);
    meeting(&core, "evening", 16, 18, "planned", Some(WEEKLY), &[]);
    outcome(&core, "morning");
    assert_eq!(from(&recall(&core, "evening")), Some("morning"), "a planned one has nothing to recall");
    meeting(&core, "afternoon", 16, 15, "done", Some(WEEKLY), &[]);
    outcome(&core, "afternoon");
    assert_eq!(from(&recall(&core, "evening")), Some("afternoon"));
    assert_eq!(from(&recall(&core, "noon")), Some("morning"), "only what was held before it");
}

#[test]
fn without_a_series_the_last_meeting_with_the_same_invited_people() {
    let core = core();
    meeting(&core, "same", 9, 10, "done", None, &["Zoé Martin", "Hugo Petit"]);
    meeting(&core, "more", 10, 10, "done", None, &["Zoé Martin", "Hugo Petit", "Léa Roux"]);
    meeting(&core, "fewer", 11, 10, "done", None, &["Zoé Martin"]);
    meeting(&core, "nobody", 12, 10, "done", None, &[]);
    meeting(&core, "next", 23, 10, "planned", None, &["HUGO PETIT", "Zoe Martin"]);
    for id in ["same", "more", "fewer", "nobody"] {
        outcome(&core, id);
    }
    let b = recall(&core, "next");
    assert_eq!((from(&b), actions(&b)), (Some("same"), vec!["Action of same"]));
    assert!(b.same_invitees, "what the brief says of how it was found");

    // Two spellings the user merged are one person, as on their page.
    meeting(&core, "nick", 16, 10, "done", None, &["Zouzou", "Hugo Petit"]);
    outcome(&core, "nick");
    assert_eq!(from(&recall(&core, "next")), Some("same"));
    core.merge_people("Zoé Martin", "Zouzou").unwrap();
    let b = recall(&core, "next");
    assert_eq!((from(&b), actions(&b)), (Some("nick"), vec!["Action of nick", "Action of same"]));
}

#[test]
fn nothing_to_recall() {
    let core = core();
    meeting(&core, "past", 9, 10, "done", None, &[]);
    meeting(&core, "invited", 10, 10, "done", None, &["Hugo Petit"]);
    outcome(&core, "past");
    outcome(&core, "invited");
    // Nobody known as invited.
    meeting(&core, "bare", 23, 10, "planned", None, &[]);
    // The first of its series: the same people elsewhere are not a previous one.
    meeting(&core, "first", 24, 10, "planned", Some(WEEKLY), &["Hugo Petit"]);
    for id in ["bare", "first"] {
        let b = recall(&core, id);
        assert!(b.last_meeting.is_none() && b.actions.is_empty() && b.decisions.is_empty() && b.questions.is_empty(), "{id}");
    }
    assert_eq!(core.meeting_brief(Some("unknown"), None).unwrap_err().to_string(), "réunion introuvable");
    assert!(core.meeting_brief(None, Some("unknown")).unwrap().last_meeting.is_none());
    assert!(core.meeting_brief(None, None).is_err());
}

/// Two weeks of a series, the second one holding what must not be recalled.
fn two_weeks(core: &Core) {
    meeting(core, "kept", 9, 10, "done", Some(WEEKLY), &["Hugo Petit"]);
    meeting(core, "hidden", 16, 10, "done", Some(WEEKLY), &["Hugo Petit"]);
    meeting(core, "next", 23, 10, "planned", Some(WEEKLY), &["Hugo Petit"]);
    meeting(core, "by-people", 24, 10, "planned", None, &["Hugo Petit"]);
    outcome(core, "kept");
    outcome(core, "hidden");
}

fn only_the_kept_one(core: &Core) {
    for id in ["next", "by-people"] {
        let b = recall(core, id);
        assert_eq!((from(&b), actions(&b), decisions(&b)), (Some("kept"), vec!["Action of kept"], vec!["Decision of kept"]), "{id}");
    }
}

#[test]
fn a_confidential_meeting_is_never_recalled() {
    let core = core();
    two_weeks(&core);
    core.set_confidential("hidden", true).unwrap();
    only_the_kept_one(&core);
}

/// A meeting may become confidential between the moment it is chosen and the moment it is read.
#[test]
fn a_meeting_that_became_confidential_after_it_was_chosen_gives_nothing() {
    let core = core();
    two_weeks(&core);
    core.db().save_report("hidden", "# Weekly\n\n## Questions ouvertes\n- zibeline?\n", None, None, false).unwrap();
    let chosen = core.db().get_meeting("hidden").unwrap().unwrap();
    core.set_confidential("hidden", true).unwrap();

    let ids = ["kept".to_string(), "hidden".to_string()];
    let open = core.db().open_actions_of_meetings(&ids).unwrap();
    assert_eq!(open.iter().map(|a| a.text.as_str()).collect::<Vec<_>>(), ["Action of kept"]);

    // Its actions were read while it was still public.
    core.set_confidential("hidden", false).unwrap();
    let mut brief = ProjectBrief { actions: core.db().open_actions_of_meetings(&ids).unwrap(), ..Default::default() };
    core.set_confidential("hidden", true).unwrap();
    core.add_last_meeting(&mut brief, BriefMeeting { id: chosen.id, title: chosen.title, started_at: chosen.started_at }).unwrap();
    assert!(brief.last_meeting.is_none() && brief.decisions.is_empty() && brief.questions.is_empty());
    assert_eq!(actions(&brief), ["Action of kept"]);
}

#[test]
fn a_meeting_in_the_trash_is_never_recalled() {
    let core = core();
    two_weeks(&core);
    core.trash_meeting("hidden").unwrap();
    only_the_kept_one(&core);
    core.trash_meeting("next").unwrap();
    assert!(core.meeting_brief(Some("next"), None).is_err());
}

#[test]
fn an_aside_is_never_in_the_recall() {
    let core = core();
    two_weeks(&core);
    core.db()
        .insert_segment(&NewSegment {
            meeting_id: "hidden".into(),
            ts: "2026-11-16T10:01:00+01:00".into(),
            t0: Some(1.0),
            t1: Some(2.0),
            channel: "me".into(),
            speaker: "Moi".into(),
            text: "zibeline, between us".into(),
            private: true,
            is_echo: false,
        })
        .unwrap();
    for id in ["next", "by-people"] {
        let b = recall(&core, id);
        assert_eq!(from(&b), Some("hidden"));
        assert!(!serde_json::to_string(&b).unwrap().contains("zibeline"), "{id}");
    }
}

fn event(id: &str, day: u8, series: Option<&str>, invited: &[&str]) -> khairan_protocol::CalendarEvent {
    khairan_protocol::CalendarEvent {
        id: id.into(),
        title: "Weekly".into(),
        start: format!("2026-11-{day:02}T10:00:00+01:00"),
        end: format!("2026-11-{day:02}T10:30:00+01:00"),
        series: series.map(String::from),
        attendees: invited
            .iter()
            .map(|n| khairan_protocol::CalendarAttendee {
                name: Some((*n).into()),
                email: None,
                status: "accepted".into(),
                organizer: false,
                me: false,
            })
            .collect(),
        ..Default::default()
    }
}

#[test]
fn a_calendar_event_not_yet_prepared_has_the_recall_of_the_meeting_it_will_make() {
    let core = core();
    meeting(&core, "w1", 9, 10, "done", Some(WEEKLY), &[]);
    meeting(&core, "people", 10, 10, "done", None, &["Hugo Petit"]);
    outcome(&core, "w1");
    outcome(&core, "people");
    *core.inner.calendar_cache.lock().unwrap() =
        vec![event("occurrence", 23, Some(WEEKLY), &[]), event("one-off", 24, None, &["Hugo Petit"])];
    for (event, previous) in [("occurrence", "w1"), ("one-off", "people")] {
        let before = core.meeting_brief(None, Some(event)).unwrap();
        assert_eq!(from(&before), Some(previous), "{event}");
        let start = if event == "occurrence" { "2026-11-23T10:00:00+01:00" } else { "2026-11-24T10:00:00+01:00" };
        let planned = core.plan_meeting("", start, Some(event)).unwrap();
        for after in [recall(&core, &planned.id), core.meeting_brief(None, Some(event)).unwrap()] {
            assert_eq!((from(&after), actions(&after)), (Some(previous), actions(&before)), "{event}");
        }
    }
}

#[test]
fn a_meeting_of_a_project_keeps_the_brief_of_its_project() {
    let core = core();
    let p = core.create_project("Cygne").unwrap().project.id;
    meeting(&core, "w1", 9, 10, "done", Some(WEEKLY), &[]);
    meeting(&core, "elsewhere", 16, 10, "done", None, &[]);
    meeting(&core, "next", 23, 10, "planned", Some(WEEKLY), &[]);
    for id in ["w1", "elsewhere", "next"] {
        core.set_meeting_project(id, Some(p)).unwrap();
    }
    outcome(&core, "w1");
    outcome(&core, "elsewhere");
    let b = recall(&core, "next");
    assert_eq!((from(&b), actions(&b)), (Some("elsewhere"), vec!["Action of elsewhere", "Action of w1"]));

    // An occurrence of a series linked to the project will join it.
    core.db().link_series(WEEKLY, p, "Weekly").unwrap();
    *core.inner.calendar_cache.lock().unwrap() = vec![event("occurrence", 30, Some(WEEKLY), &[])];
    assert_eq!(from(&core.meeting_brief(None, Some("occurrence")).unwrap()), Some("elsewhere"));
}

/// A section that only says there is nothing is nothing to recall, with or without a project.
#[test]
fn open_questions_that_only_say_there_are_none_are_no_questions() {
    let core = core();
    let p = core.create_project("Cygne").unwrap().project.id;
    meeting(&core, "w1", 9, 10, "done", Some(WEEKLY), &[]);
    meeting(&core, "next", 23, 10, "planned", Some(WEEKLY), &[]);
    for project in [None, Some(p)] {
        for id in ["w1", "next"] {
            core.set_meeting_project(id, project).unwrap();
        }
        for nothing in ["- Aucune", "Aucune", "- Aucune question ouverte.", "- No open questions", "- Keine offenen Fragen"] {
            let report = format!("# Weekly\n\n## Questions ouvertes\n{nothing}\n");
            core.db().save_report("w1", &report, None, None, false).unwrap();
            assert_eq!(recall(&core, "next").questions, "", "{nothing:?}, project {project:?}");
        }
        let both = "- Who books the room?\n- Aucune";
        core.db().save_report("w1", &format!("# Weekly\n\n## Questions ouvertes\n{both}\n"), None, None, false).unwrap();
        assert_eq!(recall(&core, "next").questions, both, "a section with one real question is kept whole");
    }
}

/// Somebody who declined is still invited: the one-to-one with the other guest is not the previous
/// meeting of this one.
#[test]
fn somebody_who_declined_is_still_one_of_the_invited_people() {
    let core = core();
    meeting(&core, "pair", 9, 10, "done", None, &["Zoé Martin"]);
    meeting(&core, "both", 2, 10, "done", None, &["Zoé Martin", "Hugo Petit"]);
    outcome(&core, "pair");
    outcome(&core, "both");
    let mut occurrence = event("one-off", 24, None, &["Zoé Martin", "Hugo Petit"]);
    occurrence.attendees[1].status = "declined".into();
    *core.inner.calendar_cache.lock().unwrap() = vec![occurrence];

    let before = core.meeting_brief(None, Some("one-off")).unwrap();
    assert_eq!(from(&before), Some("both"));
    let planned = core.plan_meeting("", "2026-11-24T10:00:00+01:00", Some("one-off")).unwrap().id;
    assert_eq!(from(&recall(&core, &planned)), Some("both"));

    // Somebody added by hand counts.
    let invited = |names: &[&str]| {
        let list: Vec<Participant> =
            names.iter().map(|n| Participant { name: (*n).into(), email: None, source: "manual".into() }).collect();
        core.db().set_participants(&planned, &list).unwrap();
    };
    invited(&["Zoé Martin", "Léa Roux"]);
    assert_eq!(from(&recall(&core, &planned)), None);
    // Somebody removed by hand no longer does.
    invited(&[]);
    meeting(&core, "declined", 10, 10, "done", None, &["Hugo Petit"]);
    outcome(&core, "declined");
    assert_eq!(from(&recall(&core, &planned)), None, "nobody left but somebody who declined");
    // Without the event, what the meeting kept is all there is.
    invited(&["Zoé Martin"]);
    core.inner.calendar_cache.lock().unwrap().clear();
    assert_eq!(from(&recall(&core, &planned)), Some("pair"));
}
