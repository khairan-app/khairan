#![cfg(test)]
//! « Cité dans » (#1094) through `Core`: each scope, merges, a note citing itself, confidential
//! notes, paging and snippets. Invented data only.

use super::Core;
use super::backlinks::snippet_of;
use super::memos::MemoInput;
use crate::Db;
use crate::db::NewSegment;
use crate::inbound::links::address;
use crate::model::*;

const BUDGET: &str = "2026-03-12-1000-point-budget-cygne";

fn core() -> Core {
    Core::new(Db::open_in_memory().unwrap(), Default::default()).unwrap()
}

fn meeting(core: &Core, id: &str, title: &str) {
    core.db()
        .insert_meeting(&Meeting {
            id: id.into(),
            title: Some(title.into()),
            title_source: Some("user".into()),
            started_at: "2026-03-12T10:00:00+01:00".into(),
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

fn say(core: &Core, meeting_id: &str, speaker: &str, text: &str) -> Segment {
    core.db()
        .insert_segment(&NewSegment {
            meeting_id: meeting_id.into(),
            ts: "2026-03-12T10:01:00+01:00".into(),
            t0: Some(60.0),
            t1: Some(64.0),
            channel: "them".into(),
            speaker: speaker.into(),
            text: text.into(),
            private: false,
            is_echo: false,
        })
        .unwrap()
}

fn titled(core: &Core, title: &str, body: &str) -> Memo {
    core.create_memo(MemoInput { title: Some(title.into()), body: Some(body.into()), ..Default::default() }).unwrap()
}

fn link(kind: LinkKind, target: &str) -> LinkRef {
    LinkRef { kind, target: target.into() }
}

fn page(core: &Core, kind: LinkKind, target: &str) -> BacklinkPage {
    core.list_backlinks(&link(kind, target), Some(100), None).unwrap()
}

/// The citing notes' ids, in the page's order.
fn ids(core: &Core, kind: LinkKind, target: &str) -> Vec<i64> {
    page(core, kind, target).backlinks.iter().map(|b| b.memo_id).collect()
}

fn sorted(mut v: Vec<i64>) -> Vec<i64> {
    v.sort_unstable();
    v
}

#[test]
fn a_note_lists_the_notes_citing_it_but_never_itself() {
    let core = core();
    let plan = titled(&core, "Plan", "Trois écrans");
    let cite = format!("[Plan](steno:note/{})", plan.id);
    let a = titled(&core, "Suivi", &format!("Voir {cite}"));
    // Cited twice, as a link and as an embed: listed once.
    let b = titled(&core, "Revue", &format!("{cite} puis ![Plan](steno:note/{})", plan.id));
    titled(&core, "Autre", "Rien");
    core.update_memo(plan.id, MemoInput { body: Some(format!("Moi-même : [Plan](steno:note/{})", plan.id)), ..Default::default() })
        .unwrap();
    let p = page(&core, LinkKind::Note, &plan.id.to_string());
    assert_eq!(p.backlinks.iter().map(|b| b.memo_id).collect::<Vec<_>>(), [b.id, a.id], "most recent first, itself left out");
    assert_eq!(p.total, 2);
    assert_eq!(p.next, None);
    assert_eq!((p.backlinks[1].title.as_str(), p.backlinks[1].snippet.as_str()), ("Suivi", "Voir Plan"));
    // A deleted note is gone with its references.
    core.delete_memo(a.id).unwrap();
    assert_eq!(ids(&core, LinkKind::Note, &plan.id.to_string()), [b.id]);
}

#[test]
fn a_meeting_gathers_its_own_actions_decisions_and_extracts() {
    let core = core();
    meeting(&core, BUDGET, "Point budget");
    // Its id followed by `-2`: a prefix of the other, never in its range.
    let other = format!("{BUDGET}-2");
    meeting(&core, &other, "Point budget bis");
    let s = say(&core, BUDGET, "Inès Garnier", "On gèle les embauches.");
    let extract = core.create_extract(BUDGET, &[s.id], None, None).unwrap().id;
    let o = say(&core, &other, "Inès Garnier", "On reprend.");
    let other_extract = core.create_extract(&other, &[o.id], None, None).unwrap().id;
    core.db()
        .replace_decisions_actions(
            BUDGET,
            &["Geler les embauches".into()],
            &[NewAction { text: "Prévenir Paul Mercier".into(), ..Default::default() }],
        )
        .unwrap();
    let action = core.db().actions(BUDGET).unwrap()[0].id;
    let decision = core.db().decisions(BUDGET).unwrap()[0].id;
    let citing = [
        titled(&core, "Réunion", &format!("[Point budget](steno:meeting/{BUDGET})")).id,
        titled(&core, "Extrait", &format!("![Embauches](steno:extract/{extract})")).id,
        titled(&core, "Action", &format!("- [Prévenir](steno:action/{BUDGET}/{action})")).id,
        titled(&core, "Décision", &format!("[Geler](steno:decision/{BUDGET}/{decision})")).id,
        // A decision deleted since (a new summary replaced it): still a reference to the meeting.
        titled(&core, "Ancienne", &format!("[Ancienne](steno:decision/{BUDGET}/999)")).id,
    ];
    let elsewhere = [
        titled(&core, "Bis", &format!("[Bis](steno:meeting/{other})")).id,
        titled(&core, "Bis action", &format!("[Bis](steno:action/{other}/1)")).id,
        titled(&core, "Bis extrait", &format!("[Bis](steno:extract/{other_extract})")).id,
    ];
    assert_eq!(sorted(ids(&core, LinkKind::Meeting, BUDGET)), sorted(citing.to_vec()));
    assert_eq!(sorted(ids(&core, LinkKind::Meeting, &other)), sorted(elsewhere.to_vec()));
    assert_eq!(ids(&core, LinkKind::Extract, &extract.to_string()), [citing[1]]);
    assert_eq!(ids(&core, LinkKind::Action, &format!("{BUDGET}/{action}")), [citing[2]]);
    let p = page(&core, LinkKind::Meeting, BUDGET);
    let snippet = |id: i64| p.backlinks.iter().find(|b| b.memo_id == id).unwrap().snippet.clone();
    assert_eq!(snippet(citing[2]), "Prévenir");
    assert_eq!(snippet(citing[1]), "Embauches");
}

#[test]
fn a_person_gathers_every_spelling_merged_into_them() {
    let core = core();
    meeting(&core, BUDGET, "Point budget");
    let owner = |name: &str| NewAction { owner: Some(name.into()), text: "Prévenir".into(), due: None };
    core.db().replace_decisions_actions(BUDGET, &[], &[owner("Inès Garnier"), owner("Inès G")]).unwrap();
    let cite = |name: &str| format!("[{name}]({})", address(&link(LinkKind::Person, name)));
    let root = titled(&core, "Root", &format!("Voir {}", cite("ines garnier"))).id;
    // Typed by hand, as written: compared as a name is.
    let typed = titled(&core, "Typed", &format!("Voir {}", cite("Inès Garnier"))).id;
    let merged = titled(&core, "Merged", &format!("Voir {}", cite("ines g"))).id;
    titled(&core, "Someone else", &format!("Voir {}", cite("paul mercier")));
    assert_eq!(sorted(ids(&core, LinkKind::Person, "ines garnier")), sorted(vec![root, typed]));
    core.merge_people("ines garnier", "ines g").unwrap();
    assert_eq!(sorted(ids(&core, LinkKind::Person, "ines garnier")), sorted(vec![root, typed, merged]));
    // Found from the merged spelling too: the same person.
    assert_eq!(sorted(ids(&core, LinkKind::Person, "ines g")), sorted(vec![root, typed, merged]));
    assert_eq!(
        page(&core, LinkKind::Person, "ines garnier").backlinks.iter().find(|b| b.memo_id == typed).unwrap().snippet,
        "Voir Inès Garnier"
    );
    assert!(core.separate_person("ines g").unwrap());
    assert_eq!(sorted(ids(&core, LinkKind::Person, "ines garnier")), sorted(vec![root, typed]));
}

#[test]
fn a_project_lists_its_direct_citations_only() {
    let core = core();
    let cygne = core.create_project("Cygne").unwrap().project.id;
    let a = titled(&core, "Plan", &format!("[Cygne](steno:project/{cygne})")).id;
    // A note filed in the project but citing nothing is not a citation.
    core.create_memo(MemoInput {
        title: Some("Dedans".into()),
        body: Some("x".into()),
        project_id: Some(Some(cygne)),
        ..Default::default()
    })
    .unwrap();
    assert_eq!(ids(&core, LinkKind::Project, &cygne.to_string()), [a]);
    assert!(ids(&core, LinkKind::Project, &(cygne + 1).to_string()).is_empty());
}

#[test]
fn a_confidential_note_is_listed_by_title_without_its_text() {
    let core = core();
    let plan = titled(&core, "Plan", "Trois écrans");
    let cite = format!("Voir [Plan](steno:note/{})", plan.id);
    let named = core
        .create_memo(MemoInput { title: Some("Salaires".into()), body: Some(cite.clone()), confidential: Some(true), ..Default::default() })
        .unwrap();
    let unnamed = core.create_memo(MemoInput { body: Some(cite.clone()), confidential: Some(true), ..Default::default() }).unwrap();
    let public = core.create_memo(MemoInput { body: Some(cite), ..Default::default() }).unwrap();
    let p = page(&core, LinkKind::Note, &plan.id.to_string());
    let of = |id: i64| p.backlinks.iter().find(|b| b.memo_id == id).unwrap().clone();
    assert_eq!((of(named.id).title.as_str(), of(named.id).snippet.as_str(), of(named.id).confidential), ("Salaires", "", true));
    assert_eq!((of(unnamed.id).title.as_str(), of(unnamed.id).snippet.as_str()), ("Note confidentielle", ""));
    assert_eq!(
        (of(public.id).title.as_str(), of(public.id).snippet.as_str(), of(public.id).confidential),
        ("Voir Plan", "Voir Plan", false)
    );
    let mut s = core.settings();
    s.profile.language = "en".into();
    core.save_settings(s).unwrap();
    assert!(page(&core, LinkKind::Note, &plan.id.to_string()).backlinks.iter().any(|b| b.title == "Confidential note"));
}

#[test]
fn pages_follow_each_other_without_repeats() {
    let core = core();
    let plan = titled(&core, "Plan", "Trois écrans");
    let mut want: Vec<i64> = (0..25).map(|i| titled(&core, &format!("N{i}"), &format!("[Plan](steno:note/{})", plan.id)).id).collect();
    want.reverse();
    let target = link(LinkKind::Note, &plan.id.to_string());
    let mut got = Vec::new();
    let mut cursor = None;
    let mut pages = 0;
    loop {
        let p = core.list_backlinks(&target, Some(10), cursor.as_ref()).unwrap();
        assert_eq!(p.total, 25);
        got.extend(p.backlinks.iter().map(|b| b.memo_id));
        pages += 1;
        match p.next {
            Some(next) => cursor = Some(next),
            None => break,
        }
    }
    assert_eq!((got, pages), (want, 3));
    // 20 by default, 100 at most.
    assert_eq!(core.list_backlinks(&target, None, None).unwrap().backlinks.len(), 20);
    assert_eq!(core.list_backlinks(&target, Some(0), None).unwrap().backlinks.len(), 1);
}

#[test]
fn an_invalid_target_is_refused() {
    let core = core();
    for bad in [link(LinkKind::Note, "abc"), link(LinkKind::Action, "x"), link(LinkKind::Person, "")] {
        let err = core.list_backlinks(&bad, None, None).unwrap_err();
        assert_eq!(err.to_string(), "référence invalide", "{bad:?}");
    }
}

#[test]
fn the_snippet_is_the_citing_line_around_the_reference() {
    let core = core();
    let plan = titled(&core, "Plan", "Trois écrans");
    let dest = format!("steno:note/{}", plan.id);
    let body = format!("# Suivi\n\nPremière ligne\n- Revoir **le** [Plan]({dest}) avec Inès\nFin");
    let n = titled(&core, "Suivi", &body).id;
    let of = |core: &Core| page(core, LinkKind::Note, &plan.id.to_string()).backlinks.into_iter().find(|b| b.memo_id == n).unwrap().snippet;
    assert_eq!(of(&core), "Revoir le Plan avec Inès");
    // A long line: cut before and after the reference, from a whole word.
    let long = format!("{} [Plan]({dest}) {}", "mot ".repeat(400), "suite ".repeat(400));
    core.update_memo(n, MemoInput { body: Some(long), ..Default::default() }).unwrap();
    let s = of(&core);
    assert!(s.starts_with("…mot ") && s.contains(" Plan suite") && s.ends_with('…'), "{s}");
    assert!(s.chars().count() <= 200, "{}", s.chars().count());
    // At the end of a big note: found by the database, the body read around it only.
    let big = format!("{}\nfin [Plan]({dest}).", "ligne de texte\n".repeat(60_000));
    core.update_memo(n, MemoInput { body: Some(big), ..Default::default() }).unwrap();
    assert_eq!(of(&core), "fin Plan.");
}

#[test]
fn a_snippet_without_a_reference_at_its_destination_is_the_plain_line() {
    // A destination the scanner reads as no reference (a label holding one): the line as plain text.
    let text = "[voir [Budget](steno:meeting/m1)](steno:note/2) ensuite";
    let at = text.find("](steno:note/2)").unwrap();
    assert_eq!(snippet_of(text, at, "](steno:note/2)".len()), "voir Budget ensuite");
    // In inline code: shown as typed, no reference read.
    let text = "`[a](steno:note/2)` b";
    let at = text.find("](steno:note/2)").unwrap();
    assert_eq!(snippet_of(text, at, "](steno:note/2)".len()), "[a](steno:note/2) b");
}
