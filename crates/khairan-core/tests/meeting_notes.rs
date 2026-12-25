//! The notes taken in meetings, as the « Notes » list reads them (`list_meeting_notes`, #1297).
#![cfg(test)]

use khairan_core::core::{Core, CoreOptions};
use khairan_core::db::Db;
use khairan_core::model::{Meeting, MeetingNoteSummary, MemoFilter, MemoSort, ProjectSettings, RestoredNote};

fn core() -> (tempfile::TempDir, Core) {
    let dir = tempfile::tempdir().unwrap();
    let core = Core::new(Db::open(&dir.path().join("t.db")).unwrap(), CoreOptions::default()).unwrap();
    (dir, core)
}

fn meeting(core: &Core, id: &str, title: &str, started_at: &str) {
    core.db()
        .insert_meeting(&Meeting {
            id: id.into(),
            title: (!title.is_empty()).then(|| title.into()),
            title_source: None,
            started_at: started_at.into(),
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

fn line(core: &Core, meeting_id: &str, text: &str, ts: &str, private: bool) {
    core.restore_note(&RestoredNote {
        meeting_id: meeting_id.into(),
        text: text.into(),
        ts: ts.into(),
        at_s: None,
        kind: "text".into(),
        source: "user".into(),
        private,
    })
    .unwrap();
}

fn all(core: &Core, filter: &MemoFilter) -> Vec<MeetingNoteSummary> {
    core.list_meeting_notes(filter, None, None).unwrap().meetings
}

fn ids(rows: &[MeetingNoteSummary]) -> Vec<&str> {
    rows.iter().map(|r| r.meeting_id.as_str()).collect()
}

#[test]
fn a_row_gives_the_first_line_and_the_time_of_the_last_one() {
    let (_dir, core) = core();
    meeting(&core, "m1", "Point Cygne", "2026-03-10T09:00:00+01:00");
    line(&core, "m1", "## Budget du **printemps**", "2026-03-10T09:05:00+01:00", false);
    line(&core, "m1", "Relancer le fournisseur", "2026-03-10T09:30:00+01:00", false);
    meeting(&core, "empty", "Sans notes", "2026-03-11T09:00:00+01:00");
    let page = core.list_meeting_notes(&MemoFilter::default(), None, None).unwrap();
    assert_eq!(page.total, 1);
    assert_eq!(page.next, None);
    let r = &page.meetings[0];
    assert_eq!((r.meeting_id.as_str(), r.title.as_deref()), ("m1", Some("Point Cygne")));
    assert_eq!((r.first_line.as_str(), r.confidential), ("Budget du printemps", false));
    assert_eq!(r.started_at, "2026-03-10T09:00:00+01:00");
    assert_eq!(r.updated_at, "2026-03-10T09:30:00+01:00");
}

#[test]
fn a_huge_first_line_is_cut() {
    let (_dir, core) = core();
    meeting(&core, "m1", "Point", "2026-03-10T09:00:00+01:00");
    line(&core, "m1", &"é".repeat(9_000), "2026-03-10T09:05:00+01:00", false);
    assert_eq!(all(&core, &MemoFilter::default())[0].first_line.chars().count(), 200);
}

#[test]
fn a_confidential_meeting_or_project_gives_no_text() {
    let (_dir, core) = core();
    meeting(&core, "flag", "Entretien", "2026-03-10T09:00:00+01:00");
    meeting(&core, "proj", "Comité", "2026-03-11T09:00:00+01:00");
    for id in ["flag", "proj"] {
        line(&core, id, "texte secret brindille", "2026-03-12T09:00:00+01:00", false);
    }
    core.set_confidential("flag", true).unwrap();
    let project = core.create_project("Hublot").unwrap().project.id;
    core.set_meeting_project("proj", Some(project)).unwrap();
    core.set_project_settings(project, &ProjectSettings { confidential: true, ..Default::default() }).unwrap();
    for filter in [MemoFilter::default(), MemoFilter { query: Some("brindille".into()), ..Default::default() }] {
        let rows = all(&core, &filter);
        assert_eq!(rows.len(), 2);
        for r in rows {
            assert_eq!((r.confidential, r.first_line.as_str()), (true, ""), "{}", r.meeting_id);
        }
    }
}

/// As the general search: a line typed during an aside is not read.
#[test]
fn aside_lines_are_left_out() {
    let (_dir, core) = core();
    meeting(&core, "only-aside", "Aparté seul", "2026-03-10T09:00:00+01:00");
    line(&core, "only-aside", "propos hublot", "2026-03-10T09:01:00+01:00", true);
    meeting(&core, "mixed", "Mixte", "2026-03-11T09:00:00+01:00");
    line(&core, "mixed", "propos hublot", "2026-03-11T09:01:00+01:00", true);
    line(&core, "mixed", "Ordre du jour", "2026-03-11T09:02:00+01:00", false);
    line(&core, "mixed", "autre aparté", "2026-03-11T09:30:00+01:00", true);
    let rows = all(&core, &MemoFilter::default());
    assert_eq!(ids(&rows), ["mixed"]);
    assert_eq!((rows[0].first_line.as_str(), rows[0].updated_at.as_str()), ("Ordre du jour", "2026-03-11T09:02:00+01:00"));
    assert!(all(&core, &MemoFilter { query: Some("hublot".into()), ..Default::default() }).is_empty());
}

#[test]
fn trashed_meetings_leave_and_come_back() {
    let (_dir, core) = core();
    meeting(&core, "m1", "Point", "2026-03-10T09:00:00+01:00");
    line(&core, "m1", "recette", "2026-03-10T09:05:00+01:00", false);
    core.trash_meeting("m1").unwrap();
    assert!(all(&core, &MemoFilter::default()).is_empty());
    assert!(all(&core, &MemoFilter { query: Some("recette".into()), ..Default::default() }).is_empty());
    core.restore_meeting("m1").unwrap();
    assert_eq!(ids(&all(&core, &MemoFilter::default())), ["m1"]);
}

#[test]
fn the_filters_of_the_list() {
    let (_dir, core) = core();
    meeting(&core, "filed", "Classée", "2026-03-10T09:00:00+01:00");
    meeting(&core, "free", "Libre", "2026-03-11T09:00:00+01:00");
    line(&core, "filed", "latence du batch", "2026-03-10T09:05:00+01:00", false);
    line(&core, "free", "démo client", "2026-03-11T09:05:00+01:00", false);
    let project = core.create_project("Hublot").unwrap().project.id;
    core.set_meeting_project("filed", Some(project)).unwrap();
    let kept = |f: MemoFilter| all(&core, &f).iter().map(|r| r.meeting_id.clone()).collect::<Vec<_>>();
    assert_eq!(kept(MemoFilter { project_id: Some(project), ..Default::default() }), ["filed"]);
    assert_eq!(all(&core, &MemoFilter { project_id: Some(project), ..Default::default() })[0].project_id, Some(project));
    assert_eq!(kept(MemoFilter { no_project: true, ..Default::default() }), ["free"]);
    // Folders and tags are about notes outside meetings only.
    assert!(kept(MemoFilter { folder_id: Some(1), ..Default::default() }).is_empty());
    assert!(kept(MemoFilter { tag: Some("urgent".into()), ..Default::default() }).is_empty());
    assert_eq!(kept(MemoFilter { query: Some("demo".into()), ..Default::default() }), ["free"]);
    assert_eq!(kept(MemoFilter { query: Some("lat".into()), project_id: Some(project), ..Default::default() }), ["filed"]);
    assert!(kept(MemoFilter { query: Some("?!".into()), ..Default::default() }).is_empty());
}

/// Each order, over several pages, with equal dates and titles: every meeting once, in order.
#[test]
fn pages_follow_the_order_chosen() {
    let (_dir, core) = core();
    let rows = [
        // id, title, started, last line
        ("a", "Zèbre", "2026-03-01T09:00:00+01:00", "2026-03-09T09:00:00+01:00"),
        ("b", "atelier", "2026-03-02T09:00:00+01:00", "2026-03-08T09:00:00+01:00"),
        ("c", "Écluse", "2026-03-02T09:00:00+01:00", "2026-03-08T09:00:00+01:00"),
        ("d", "Atelier", "2026-03-03T09:00:00+01:00", "2026-03-07T09:00:00+01:00"),
        // The same instant as `b` and `c`, written in another time zone.
        ("e", "", "2026-03-02T08:00:00Z", "2026-03-08T08:00:00Z"),
    ];
    for (id, title, started, last) in rows {
        meeting(&core, id, title, started);
        line(&core, id, "ligne", last, false);
    }
    for (sort, expected) in [
        (MemoSort::Updated, ["a", "e", "c", "b", "d"]),
        (MemoSort::Created, ["d", "e", "c", "b", "a"]),
        (MemoSort::Title, ["e", "b", "d", "c", "a"]),
    ] {
        for size in [1, 2, 3] {
            let filter = MemoFilter { sort: Some(sort), ..Default::default() };
            let mut got = vec![];
            let mut after = None;
            loop {
                let page = core.list_meeting_notes(&filter, after, Some(size)).unwrap();
                assert_eq!(page.total, 5);
                got.extend(page.meetings.iter().map(|r| r.meeting_id.clone()));
                after = page.next;
                if after.is_none() {
                    break;
                }
            }
            assert_eq!(got, expected, "{sort:?}, pages of {size}");
        }
    }
}

#[test]
fn a_search_reads_the_title_and_all_the_lines_together() {
    let (_dir, core) = core();
    meeting(&core, "daily", "Daily Cygne | Étape 2", "2026-03-10T09:00:00+01:00");
    line(&core, "daily", "Budget à revoir", "2026-03-10T09:05:00+01:00", false);
    line(&core, "daily", "Pierre relance l’atelier", "2026-03-10T09:06:00+01:00", false);
    line(&core, "daily", "mystère", "2026-03-10T09:07:00+01:00", true);
    meeting(&core, "other", "Point projet", "2026-03-11T09:00:00+01:00");
    line(&core, "other", "Budget seul, et le daily de demain", "2026-03-11T09:05:00+01:00", false);
    meeting(&core, "empty", "Daily sans notes", "2026-03-12T09:00:00+01:00");

    let search = |q: &str| {
        let filter = MemoFilter { query: Some(q.into()), ..Default::default() };
        let page = core.list_meeting_notes(&filter, None, None).unwrap();
        assert_eq!(usize::try_from(page.total).unwrap(), page.meetings.len(), "{q}");
        page.meetings.iter().map(|m| m.meeting_id.clone()).collect::<Vec<_>>()
    };
    // The title, a prefix, accents and case aside; the meeting whose title holds the word first,
    // though the other's line is later.
    assert_eq!(search("daily"), ["daily", "other"]);
    assert_eq!(search("cyg ETAP"), ["daily"]);
    // Every word somewhere: two lines, or the title and a line.
    assert_eq!(search("budget pierre"), ["daily"]);
    assert_eq!(search("cygne budget atelier"), ["daily"]);
    // The start of a word, never its middle; a word found nowhere; what was typed in an aside.
    assert_eq!(search("ygne"), Vec::<String>::new());
    assert_eq!(search("cygne absent"), Vec::<String>::new());
    assert_eq!(search("cygne mystère"), Vec::<String>::new());
}

#[test]
fn a_confidential_meeting_is_found_by_its_title_without_its_text() {
    let (_dir, core) = core();
    meeting(&core, "m1", "Comité Héron", "2026-03-10T09:00:00+01:00");
    line(&core, "m1", "à garder pour nous", "2026-03-10T09:05:00+01:00", false);
    core.set_confidential("m1", true).unwrap();
    let rows = all(&core, &MemoFilter { query: Some("héron".into()), ..Default::default() });
    assert_eq!(ids(&rows), ["m1"]);
    assert_eq!(rows[0].first_line, "");
}
