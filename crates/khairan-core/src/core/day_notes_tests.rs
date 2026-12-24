#![cfg(test)]
//! The note of the day (#1178) through `Core`. Invented data only. Every time given carries its
//! zone: CI runs in UTC.

use super::Core;
use super::memos::MemoInput;
use crate::Db;
use crate::events::CoreEvent;
use crate::memo_import::MemoImportRequest;
use crate::model::*;
use jiff::ZonedDateTime;

fn core() -> Core {
    Core::new(Db::open_in_memory().unwrap(), Default::default()).unwrap()
}

fn core_in(lang: &str) -> Core {
    let core = core();
    let mut s = core.settings();
    s.profile.language = lang.into();
    core.save_settings(s).unwrap();
    core
}

fn at(s: &str) -> ZonedDateTime {
    s.parse().unwrap()
}

/// Tuesday 15 December 2026, 09:10 in Paris.
fn morning() -> ZonedDateTime {
    at("2026-12-15T09:10:00+01:00[Europe/Paris]")
}

fn add(core: &Core, now: &str, text: &str) -> DayNote {
    core.add_day_note_line_at(&at(now), text, None).unwrap()
}

fn body(core: &Core, id: i64) -> String {
    core.memo(id).unwrap().body
}

fn set_body(core: &Core, id: i64, body: &str) {
    core.update_memo(id, MemoInput { body: Some(body.into()), ..Default::default() }).unwrap();
}

fn day_of(core: &Core, id: i64) -> Option<String> {
    core.db().with(|c| c.query_row("SELECT day FROM memos WHERE id=?1", [id], |r| r.get(0))).unwrap()
}

fn memos(core: &Core) -> usize {
    core.list_memos(&MemoFilter::default()).unwrap().len()
}

fn project(core: &Core, name: &str) -> i64 {
    core.db().insert_project(name).unwrap()
}

#[test]
fn reading_the_note_of_the_day_writes_nothing() {
    let core = core();
    let mut rx = core.subscribe();
    assert_eq!(core.day_note_at(&morning()).unwrap(), None);
    assert_eq!(core.day_note().unwrap(), None);
    assert_eq!(memos(&core), 0);
    assert!(rx.try_recv().is_err());
}

#[test]
fn the_first_line_creates_the_note() {
    let core = core_in("fr");
    let mut rx = core.subscribe();
    let card = core.add_day_note_line_at(&morning(), "  Relire le plan Hublot  ", Some(7)).unwrap();
    assert_eq!(card.day, "2026-12-15");
    assert_eq!(card.line_count, 1);
    assert_eq!(card.lines, [DayNoteLine { time: Some("09:10".into()), text: "Relire le plan Hublot".into() }]);
    assert!(!card.confidential);
    let memo = core.memo(card.id).unwrap();
    assert_eq!(memo.title, "Mardi 15 décembre 2026");
    assert_eq!(memo.body, "- **09:10** Relire le plan Hublot");
    assert_eq!((memo.source.as_str(), memo.project_id), ("typed", None));
    assert_eq!(day_of(&core, card.id).as_deref(), Some("2026-12-15"));
    assert_eq!(core.day_note_at(&morning()).unwrap(), Some(card.clone()));
    let Ok(CoreEvent::Memos(ev)) = rx.try_recv() else { panic!("no event") };
    assert_eq!((ev.id, ev.write_id), (Some(card.id), Some(7)));
    assert!(ev.memo.is_some());
}

#[test]
fn the_title_is_the_date_in_the_interface_language() {
    let core = core_in("en");
    let card = add(&core, "2026-03-01T08:00:00+01:00[Europe/Paris]", "Point");
    assert_eq!(core.memo(card.id).unwrap().title, "Sunday 1 March 2026");
    let core = core_in("fr");
    let card = add(&core, "2026-03-01T08:00:00+01:00[Europe/Paris]", "Point");
    assert_eq!(core.memo(card.id).unwrap().title, "Dimanche 1er mars 2026");
}

#[test]
fn two_lines_are_both_there_in_order() {
    let core = core();
    add(&core, "2026-12-15T09:10:00+01:00[Europe/Paris]", "Premier");
    let card = add(&core, "2026-12-15T09:10:00+01:00[Europe/Paris]", "Second");
    assert_eq!(body(&core, card.id), "- **09:10** Premier\n- **09:10** Second");
    assert_eq!(memos(&core), 1);
}

#[test]
fn lines_sent_at_the_same_time_are_all_kept() {
    let core = core();
    std::thread::scope(|s| {
        for i in 0..8 {
            let core = &core;
            s.spawn(move || core.add_day_note_line_at(&morning(), &format!("Ligne {i}"), None).unwrap());
        }
    });
    assert_eq!(memos(&core), 1);
    let card = core.day_note_at(&morning()).unwrap().unwrap();
    assert_eq!(card.line_count, 8);
}

#[test]
fn a_line_follows_what_the_user_wrote() {
    let core = core();
    let id = add(&core, "2026-12-15T09:10:00+01:00[Europe/Paris]", "a").id;
    let cases = [
        ("Un paragraphe.", "Un paragraphe.\n\n- **11:00** b"),
        ("Un paragraphe.\n\n\n", "Un paragraphe.\n\n- **11:00** b"),
        ("# Titre", "# Titre\n\n- **11:00** b"),
        ("- un\n- deux\n\n", "- un\n- deux\n- **11:00** b"),
        ("* un", "* un\n- **11:00** b"),
        ("1. un\n2. deux", "1. un\n2. deux\n- **11:00** b"),
        ("- [ ] à faire", "- [ ] à faire\n- **11:00** b"),
        ("- un\n  suite de un\n", "- un\n  suite de un\n- **11:00** b"),
        ("- un\n\nPuis du texte", "- un\n\nPuis du texte\n\n- **11:00** b"),
        ("| a |\n|---|\n| 1 |", "| a |\n|---|\n| 1 |\n\n- **11:00** b"),
        ("", "- **11:00** b"),
        ("  \n\n", "- **11:00** b"),
    ];
    for (before, after) in cases {
        set_body(&core, id, before);
        add(&core, "2026-12-15T11:00:00+01:00[Europe/Paris]", "b");
        assert_eq!(body(&core, id), after, "{before:?}");
    }
}

#[test]
fn a_text_of_several_lines_stays_inside_its_item() {
    let core = core();
    add(&core, "2026-12-15T09:10:00+01:00[Europe/Paris]", "Courses\r\n\n# pas un titre\n- ni une puce");
    let card = add(&core, "2026-12-15T09:11:00+01:00[Europe/Paris]", "Suite");
    assert_eq!(body(&core, card.id), "- **09:10** Courses\n  # pas un titre\n  - ni une puce\n- **09:11** Suite");
    assert_eq!(card.line_count, 2);
    assert_eq!(card.lines[0].time.as_deref(), Some("09:10"));
    assert_eq!(card.lines[0].text, "Courses pas un titre ni une puce");
}

#[test]
fn an_empty_line_is_refused_and_writes_nothing() {
    let core = core();
    for text in ["", "   ", "\n\t\n"] {
        assert!(core.add_day_note_line_at(&morning(), text, None).is_err(), "{text:?}");
    }
    assert_eq!(memos(&core), 0);
}

#[test]
fn midnight_and_time_zones_give_the_day() {
    let core = core();
    let late = add(&core, "2026-12-15T23:59:00+01:00[Europe/Paris]", "Tard");
    let early = add(&core, "2026-12-16T00:01:00+01:00[Europe/Paris]", "Tôt");
    assert_ne!(late.id, early.id);
    assert_eq!((late.day.as_str(), early.day.as_str()), ("2026-12-15", "2026-12-16"));
    // The same instant, another computer time zone: that zone's date and time.
    let away = add(&core, "2026-12-15T23:01:00-05:00[America/Montreal]", "Ailleurs");
    assert_eq!(away.id, late.id);
    assert_eq!(body(&core, late.id), "- **23:59** Tard\n- **23:01** Ailleurs");
    // A past day keeps its note whatever the zone says later.
    assert_eq!(day_of(&core, early.id).as_deref(), Some("2026-12-16"));
}

#[test]
fn a_day_with_a_clock_change_has_one_note() {
    let core = core();
    // 02:30 happens twice in Paris on 25 October 2026.
    let first = add(&core, "2026-10-25T02:30:00+02:00[Europe/Paris]", "Avant");
    let second = add(&core, "2026-10-25T02:30:00+01:00[Europe/Paris]", "Après");
    assert_eq!(first.id, second.id);
    assert_eq!(body(&core, first.id), "- **02:30** Avant\n- **02:30** Après");
    let spring = add(&core, "2026-03-29T03:05:00+02:00[Europe/Paris]", "Printemps");
    assert_eq!(spring.day, "2026-03-29");
    assert_eq!(spring.lines[0].time.as_deref(), Some("03:05"));
}

#[test]
fn a_renamed_note_stays_the_days() {
    let core = core();
    let id = add(&core, "2026-12-15T09:10:00+01:00[Europe/Paris]", "a").id;
    core.update_memo(id, MemoInput { title: Some("Journée Cygne".into()), ..Default::default() }).unwrap();
    let card = add(&core, "2026-12-15T09:12:00+01:00[Europe/Paris]", "b");
    assert_eq!(card.id, id);
    assert_eq!(core.memo(id).unwrap().title, "Journée Cygne");
    assert_eq!(memos(&core), 1);
}

#[test]
fn after_the_trash_a_new_note_and_the_old_one_comes_back_ordinary() {
    let core = core();
    let old = add(&core, "2026-12-15T09:10:00+01:00[Europe/Paris]", "Ancienne").id;
    core.delete_memo(old).unwrap();
    assert_eq!(core.day_note_at(&morning()).unwrap(), None);
    let new = add(&core, "2026-12-15T10:00:00+01:00[Europe/Paris]", "Neuve").id;
    assert_ne!(new, old);
    core.restore_memo(old).unwrap();
    assert_eq!(day_of(&core, old), None);
    assert_eq!(core.day_note_at(&morning()).unwrap().map(|c| c.id), Some(new));
    // Even once the new one is gone, the old one is not the day's again.
    core.delete_memo(new).unwrap();
    assert_eq!(core.day_note_at(&morning()).unwrap(), None);
}

#[test]
fn restored_before_any_new_line_it_is_still_the_days() {
    let core = core();
    let id = add(&core, "2026-12-15T09:10:00+01:00[Europe/Paris]", "a").id;
    core.delete_memo(id).unwrap();
    core.restore_memo(id).unwrap();
    assert_eq!(core.day_note_at(&morning()).unwrap().map(|c| c.id), Some(id));
}

#[test]
fn a_copy_a_template_and_an_import_are_ordinary_notes() {
    let core = core();
    let id = add(&core, "2026-12-15T09:10:00+01:00[Europe/Paris]", "a").id;
    let copy = core.duplicate_memo(id).unwrap();
    assert_eq!(day_of(&core, copy.id), None);
    let template = core.save_note_template(id, "Journée", false).unwrap();
    let from = core.create_memo(MemoInput { body: Some(core.note_template(template.id).unwrap().body), ..Default::default() }).unwrap();
    assert_eq!(day_of(&core, from.id), None);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("journee.md");
    std::fs::write(&path, core.export_memo(id).unwrap()).unwrap();
    let out = core.import_memos(&MemoImportRequest { path: path.to_str().unwrap().into(), ..Default::default() }).unwrap();
    assert_eq!(out.created.len(), 1);
    assert_eq!(day_of(&core, out.created[0]), None);
    assert_eq!(core.day_note_at(&morning()).unwrap().map(|c| c.id), Some(id));
}

/// An open editor's save, made on the revision before the line, is refused (#1152): nothing is
/// written over.
#[test]
fn a_line_counts_as_an_edit() {
    let core = core();
    let id = add(&core, "2026-12-15T09:10:00+01:00[Europe/Paris]", "Avant la relecture").id;
    let before = core.memo(id).unwrap();
    core.db().with(|c| c.execute("UPDATE memos SET created_at='2026-01-01T08:00:00Z'", [])).unwrap();
    add(&core, "2026-12-15T09:12:00+01:00[Europe/Paris]", "Ajoutée");
    let after = core.memo(id).unwrap();
    assert_eq!(after.revision, before.revision + 1);
    let versions = core.memo_versions(id).unwrap();
    assert_eq!(versions.len(), 1);
    assert_eq!(core.memo_version(id, versions[0].id).unwrap().body, before.body);
    let stale = MemoInput { body: Some("écrasé".into()), ..Default::default() };
    let err = core.update_memo_as(id, stale, Some(before.revision), None).unwrap_err();
    assert!(crate::core::MemoConflict::find(&err));
    assert_eq!(body(&core, id), after.body);
    // And the search finds the new line.
    let found = core.list_memos(&MemoFilter { query: Some("ajoutée".into()), ..Default::default() }).unwrap();
    assert_eq!(found.len(), 1);
}

#[test]
fn an_archived_project_refuses_the_line() {
    let core = core_in("fr");
    let p = project(&core, "Hublot");
    let id = add(&core, "2026-12-15T09:10:00+01:00[Europe/Paris]", "a").id;
    core.update_memo(id, MemoInput { project_id: Some(Some(p)), ..Default::default() }).unwrap();
    core.db().with(|c| c.execute("UPDATE projects SET archived=1 WHERE id=?1", [p])).unwrap();
    let before = core.memo(id).unwrap();
    let err = core.add_day_note_line_at(&morning(), "b", None).unwrap_err().to_string();
    assert_eq!(err, "le projet de la note du jour est archivé");
    assert_eq!(crate::i18n_messages::localize("en", &err), "the project of today’s note is archived");
    let after = core.memo(id).unwrap();
    assert_eq!((after.body, after.revision), (before.body, before.revision));
}

#[test]
fn a_full_note_refuses_the_line() {
    let core = core();
    let id = add(&core, "2026-12-15T09:10:00+01:00[Europe/Paris]", "a").id;
    let full = "a".repeat(1_048_570);
    set_body(&core, id, &full);
    let err = core.add_day_note_line_at(&morning(), "une ligne de trop", None).unwrap_err().to_string();
    assert_eq!(err, "la note du jour est pleine (1 Mio au plus)");
    assert_eq!(crate::i18n_messages::localize("en", &err), "today’s note is full (1 MiB at most)");
    assert_eq!(body(&core, id), full);
    // A line longer than a note can be creates nothing.
    let other = at("2026-12-16T09:00:00+01:00[Europe/Paris]");
    assert!(core.add_day_note_line_at(&other, &"b".repeat(1_048_576), None).is_err());
    assert_eq!(memos(&core), 1);
}

#[test]
fn the_card_shows_the_last_three_lines() {
    let core = core();
    let id = add(&core, "2026-12-15T09:00:00+01:00[Europe/Paris]", "un").id;
    for (time, text) in [("09:01", "deux"), ("09:02", "**trois** [lien](steno:note/999)"), ("09:03", "quatre")] {
        add(&core, &format!("2026-12-15T{time}:00+01:00[Europe/Paris]"), text);
    }
    let card = core.day_note_at(&morning()).unwrap().unwrap();
    assert_eq!(card.id, id);
    assert_eq!(card.line_count, 4);
    let shown: Vec<_> = card.lines.iter().map(|l| (l.time.as_deref(), l.text.as_str())).collect();
    assert_eq!(shown, [(Some("09:01"), "deux"), (Some("09:02"), "trois lien"), (Some("09:03"), "quatre")]);
}

#[test]
fn the_card_shows_other_text_as_plain_lines() {
    let core = core();
    let id = add(&core, "2026-12-15T09:00:00+01:00[Europe/Paris]", "un").id;
    set_body(&core, id, "# Journée\n\nUn **paragraphe**.\n```\n- puce libre\n- **25:99** pas une heure");
    let card = core.day_note_at(&morning()).unwrap().unwrap();
    let shown: Vec<_> = card.lines.iter().map(|l| (l.time.as_deref(), l.text.as_str())).collect();
    assert_eq!(shown, [(None, "Un paragraphe."), (None, "puce libre"), (None, "25:99 pas une heure")]);
    assert_eq!(card.line_count, 4);
}

#[test]
fn a_large_note_gives_a_small_card() {
    let core = core();
    let id = add(&core, "2026-12-15T09:00:00+01:00[Europe/Paris]", "un").id;
    set_body(&core, id, &"x".repeat(1_000_000));
    let card = core.day_note_at(&morning()).unwrap().unwrap();
    assert_eq!(card.line_count, 1);
    assert!(card.lines[0].text.chars().count() <= 200);
}

#[test]
fn a_confidential_note_gives_no_text() {
    let core = core();
    let id = add(&core, "2026-12-15T09:00:00+01:00[Europe/Paris]", "secret").id;
    core.update_memo(id, MemoInput { confidential: Some(true), ..Default::default() }).unwrap();
    let card = add(&core, "2026-12-15T09:05:00+01:00[Europe/Paris]", "encore");
    assert!(card.confidential && card.lines.is_empty() && card.line_count == 0);
    assert_eq!(body(&core, id), "- **09:00** secret\n- **09:05** encore");
}

#[test]
fn a_note_of_a_confidential_project_gives_no_text() {
    let core = core();
    let p = project(&core, "Hublot");
    let id = add(&core, "2026-12-15T09:00:00+01:00[Europe/Paris]", "secret").id;
    core.update_memo(id, MemoInput { project_id: Some(Some(p)), ..Default::default() }).unwrap();
    // The project's flag alone, the note's not yet raised: the second lock.
    core.db().with(|c| c.execute("UPDATE projects SET confidential=1 WHERE id=?1", [p])).unwrap();
    let card = core.day_note_at(&morning()).unwrap().unwrap();
    assert!(card.confidential && card.lines.is_empty());
}

#[test]
fn a_line_that_cites_a_confidential_note_makes_the_day_confidential() {
    let core = core();
    let secret = core.create_memo(MemoInput { body: Some("x".into()), confidential: Some(true), ..Default::default() }).unwrap();
    let card = add(&core, "2026-12-15T09:00:00+01:00[Europe/Paris]", &format!("Voir [plan](steno:note/{})", secret.id));
    assert!(card.confidential);
}

// ------------------------------------------------------------------ the list and moving between days

/// A note of each of `days` (`YYYY-MM-DD`), in this order; their ids.
fn days(core: &Core, days: &[&str]) -> Vec<i64> {
    days.iter().map(|d| add(core, &format!("{d}T09:00:00+01:00[Europe/Paris]"), "point").id).collect()
}

fn ids(list: &[MemoSummary]) -> Vec<i64> {
    list.iter().map(|m| m.id).collect()
}

/// What the « Notes » list asks for.
fn grouped() -> MemoFilter {
    MemoFilter { pins_first: true, group_day_notes: true, ..Default::default() }
}

fn group(core: &Core, filter: &MemoFilter) -> DayNotePage {
    core.list_day_notes(filter, None, None).unwrap()
}

#[test]
fn the_grouped_list_leaves_the_notes_of_the_day_to_their_group_in_every_order() {
    let core = core();
    let day = days(&core, &["2026-12-10", "2026-12-15", "2026-12-11"]);
    let other = core.create_memo(MemoInput { title: Some("Autre".into()), ..Default::default() }).unwrap().id;
    for sort in [None, Some(MemoSort::Created), Some(MemoSort::Title)] {
        let filter = MemoFilter { sort, ..grouped() };
        let page = core.list_memo_summaries(&filter).unwrap();
        assert_eq!((ids(&page.memos), page.total), (vec![other], 4), "{sort:?}");
        let group = group(&core, &filter);
        // Latest day first, whatever the order of the list.
        assert_eq!((ids(&group.memos), group.total), (vec![day[1], day[2], day[0]], 3), "{sort:?}");
        assert_eq!(group.memos[0].day.as_deref(), Some("2026-12-15"));
    }
    // A client that does not ask for the grouping gets the flat list, each with its day.
    let flat = core.list_memo_summaries(&MemoFilter { pins_first: true, ..Default::default() }).unwrap();
    assert_eq!(flat.memos.len(), 4);
    assert_eq!(flat.memos.iter().filter(|m| m.day.is_some()).count(), 3);
    // A search finds them one by one, among the others.
    let found = core.list_memo_summaries(&MemoFilter { query: Some("point".into()), ..grouped() }).unwrap();
    assert_eq!(found.memos.len(), 3);
}

#[test]
fn a_pinned_note_of_the_day_is_with_the_pinned_ones_only() {
    let core = core();
    let day = days(&core, &["2026-12-14", "2026-12-15"]);
    core.set_memo_pinned(day[0], true).unwrap();
    let page = core.list_memo_summaries(&grouped()).unwrap();
    assert_eq!((ids(&page.pinned), ids(&page.memos)), (vec![day[0]], vec![]));
    assert_eq!((ids(&group(&core, &grouped()).memos), group(&core, &grouped()).total), (vec![day[1]], 1));
    // Without the pins set apart (the bar), every day is there.
    assert_eq!(ids(&group(&core, &MemoFilter::default()).memos), vec![day[1], day[0]]);
}

#[test]
fn the_group_keeps_only_what_the_filter_does() {
    let core = core();
    let day = days(&core, &["2026-12-14", "2026-12-15"]);
    let p = project(&core, "Hublot");
    let folder = core.create_memo_folder("Carnets", None, Some(p)).unwrap().id;
    core.move_memos(&[day[0]], Some(folder), None).unwrap();
    core.set_memo_tags(day[0], &["suivi".into()]).unwrap();
    for filter in [
        MemoFilter { project_id: Some(p), ..grouped() },
        MemoFilter { folder_id: Some(folder), ..grouped() },
        MemoFilter { tag: Some("Suivi".into()), ..grouped() },
    ] {
        assert_eq!((ids(&group(&core, &filter).memos), group(&core, &filter).total), (vec![day[0]], 1), "{filter:?}");
    }
    assert_eq!(ids(&group(&core, &MemoFilter { no_project: true, ..grouped() }).memos), vec![day[1]]);
    let none = group(&core, &MemoFilter { tag: Some("absent".into()), ..grouped() });
    assert_eq!((none.memos.len(), none.total, none.next), (0, 0, None));
}

#[test]
fn a_renamed_or_confidential_note_stays_and_a_trashed_one_leaves() {
    let core = core();
    let day = days(&core, &["2026-12-11", "2026-12-14", "2026-12-15"]);
    core.update_memo(day[0], MemoInput { title: Some("Bilan".into()), ..Default::default() }).unwrap();
    core.update_memo(day[1], MemoInput { confidential: Some(true), ..Default::default() }).unwrap();
    assert_eq!(ids(&group(&core, &grouped()).memos), vec![day[2], day[1], day[0]]);
    assert_eq!(group(&core, &grouped()).memos[2].day.as_deref(), Some("2026-12-11"));
    core.delete_memo(day[1]).unwrap();
    assert_eq!(ids(&group(&core, &grouped()).memos), vec![day[2], day[0]]);
    let around = core.day_note_around(day[2]).unwrap().unwrap();
    assert_eq!((around.previous, around.next), (Some(day[0]), None));
    assert!(core.day_note_around(day[1]).unwrap().is_none());
}

#[test]
fn the_group_is_paged_by_day_whatever_changes_between_two_pages() {
    let core = core();
    let day = days(&core, &["2026-11-30", "2026-12-01", "2026-12-02", "2026-12-03", "2026-12-04"]);
    let first = core.list_day_notes(&grouped(), None, Some(2)).unwrap();
    assert_eq!((ids(&first.memos), first.next.as_deref(), first.total), (vec![day[4], day[3]], Some("2026-12-03"), 5));
    // A shown note changes, one is trashed and a new day appears: the next page neither repeats nor skips.
    set_body(&core, day[4], "autre");
    core.delete_memo(day[3]).unwrap();
    days(&core, &["2026-12-05"]);
    let second = core.list_day_notes(&grouped(), first.next.as_deref(), Some(2)).unwrap();
    assert_eq!((ids(&second.memos), second.next.as_deref()), (vec![day[2], day[1]], Some("2026-12-01")));
    let last = core.list_day_notes(&grouped(), second.next.as_deref(), Some(2)).unwrap();
    assert_eq!((ids(&last.memos), last.next), (vec![day[0]], None));
    assert!(core.list_day_notes(&grouped(), Some("hier"), None).is_err());
}

#[test]
fn the_neighbours_are_the_days_that_have_a_note() {
    let core = core();
    let day = days(&core, &["2025-12-31", "2026-03-02", "2026-12-15"]);
    let around = |i: usize| {
        let a = core.day_note_around(day[i]).unwrap().unwrap();
        (a.memo.id, a.previous, a.next)
    };
    assert_eq!(around(0), (day[0], None, Some(day[1])));
    assert_eq!(around(1), (day[1], Some(day[0]), Some(day[2])));
    assert_eq!(around(2), (day[2], Some(day[1]), None));
    let only = self::core();
    let id = days(&only, &["2026-12-15"])[0];
    let a = only.day_note_around(id).unwrap().unwrap();
    assert_eq!((a.previous, a.next), (None, None));
    let plain = only.create_memo(MemoInput { title: Some("Autre".into()), ..Default::default() }).unwrap().id;
    assert!(only.day_note_around(plain).unwrap().is_none());
    assert!(only.day_note_around(9999).unwrap().is_none());
}
