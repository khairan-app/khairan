#![cfg(test)]
//! Chapters and suggested extracts (issue #1030): written by the summary job from the topics and
//! moments of its answer, anchored at the transcript lines it was sent (never an aside), dropped
//! when they point nowhere; suggestions saved as extracts only when the user keeps them, never for
//! a confidential meeting; chapters kept by a hand edit, replaced by a new summary, gone with their
//! sentence, in the Markdown export and in `.steno` files. Invented data only.

use super::Core;
use crate::Db;
use crate::agents::fake::FakeAgent;
use crate::db::{NewChapter, NewSegment, NewSuggestion, NewSummary};
use crate::model::*;

pub(super) const ID: &str = "2026-11-24-1000-revue-atlas";

pub(super) fn core() -> Core {
    let core = Core::new(Db::open_in_memory().unwrap(), Default::default()).unwrap();
    let mut s = core.settings();
    s.profile.language = "fr".into();
    core.save_settings(s).unwrap();
    core
}

fn meeting(id: &str, confidential: bool) -> Meeting {
    Meeting {
        id: id.into(),
        title: Some("Revue Atlas".into()),
        title_source: Some("user".into()),
        started_at: "2026-11-24T10:00:00+01:00".into(),
        ended_at: Some("2026-11-24T10:30:00+01:00".into()),
        status: "done".into(),
        confidential,
        agent_provider: None,
        agent_session_id: None,
        correlation: None,
        call_app: None,
        project_id: None,
    }
}

fn say(db: &Db, t0: f64, speaker: &str, text: &str, private: bool) -> Segment {
    let secs = crate::text::whole(t0);
    db.insert_segment(&NewSegment {
        meeting_id: ID.into(),
        ts: format!("2026-11-24T10:{:02}:{:02}+01:00", secs / 60, secs % 60),
        t0: Some(t0),
        t1: Some(t0 + 4.0),
        channel: if speaker == "Moi" { "me" } else { "them" }.into(),
        speaker: speaker.into(),
        text: text.into(),
        private,
        is_echo: false,
    })
    .unwrap()
}

/// A meeting of five sentences, the fourth said during an aside. The agent is sent four lines:
/// `[00:50]`, `[00:58]`, `[01:25]` and `[02:20]` (the aside, at `01:32`, is not sent).
pub(super) fn atlas(core: &Core, confidential: bool) -> Vec<Segment> {
    let db = core.db();
    db.insert_meeting(&meeting(ID, confidential)).unwrap();
    vec![
        say(db, 50.0, "Eux-1", "Le devis du prestataire arrive vendredi.", false),
        say(db, 58.0, "Moi", "Il faudra le comparer au budget de mars.", false),
        say(db, 85.0, "Eux-2", "On décale la mise en production au 12 janvier.", false),
        say(db, 92.0, "Eux-2", "Entre nous, Jade quitte l'équipe.", true),
        say(db, 140.0, "Eux-1", "Point suivant : le recrutement.", false),
    ]
}

/// A summary answer whose block carries `topics` and `moments`.
fn answer(topics: serde_json::Value, moments: serde_json::Value) -> String {
    let block = serde_json::json!({
        "decisions": ["Décaler la mise en production au 12 janvier"],
        "actions": [],
        "topics": topics,
        "moments": moments,
    });
    format!("# Revue Atlas\n\n## En bref\n- Devis et date de mise en production.\n\n```json\n{block}\n```\n")
}

/// Writes the meeting's summary with the fake agent answering `text`; returns the prompt sent.
pub(super) async fn summarize(core: &Core, agent: &mut FakeAgent, text: &str) -> String {
    let inner = core.inner.clone();
    let task = tokio::spawn(async move { crate::report::generate(&inner, ID, None).await });
    let run = agent.run().await;
    let prompt = run.req.prompt.clone();
    run.answer(text);
    task.await.unwrap().unwrap();
    prompt
}

fn titles(core: &Core) -> Vec<(String, i64)> {
    core.list_chapters(ID).unwrap().into_iter().map(|c| (c.title, c.segment_id)).collect()
}

fn the_usual() -> String {
    answer(
        serde_json::json!([
            { "at": "00:50", "title": "Devis" },
            { "at": "[01:25]", "title": "Mise en production" },
            // Points nowhere: the aside's time, a time no line has, a bad clock, no title.
            { "at": "01:32", "title": "Départ de Jade" },
            { "at": "01:00", "title": "Rien" },
            { "at": "99:99", "title": "Rien" },
            { "at": "02:20", "title": "  " },
            // A second topic at the same line.
            { "at": "00:50", "title": "Doublon" },
            { "title": "Sans heure" },
            "pas un objet",
        ]),
        serde_json::json!([
            { "from": "01:25", "title": "Décaler la mise en production" },
            { "from": "00:50", "to": "00:58", "title": "Comparer le devis au budget" },
            { "from": "02:20", "to": "00:50", "title": "À l'envers" },
            { "from": "01:32", "title": "Départ de Jade" },
            { "from": "01:25", "to": "02:20", "title": "Jusqu'au recrutement" },
        ]),
    )
}

#[tokio::test]
async fn topics_become_chapters_at_the_lines_sent_and_never_at_an_aside() {
    let core = core();
    let mut agent = FakeAgent::install(&core);
    let s = atlas(&core, false);
    let prompt = summarize(&core, &mut agent, &the_usual()).await;
    assert!(!prompt.contains("Jade"), "the aside is not sent");
    assert!(prompt.contains("[01:25] Intervenant 2"), "{prompt}");

    assert_eq!(titles(&core), [("Devis".to_string(), s[0].id), ("Mise en production".to_string(), s[2].id)]);
    let c = &core.list_chapters(ID).unwrap()[1];
    assert_eq!((c.meeting_id.as_str(), c.t0, c.ts.as_str()), (ID, Some(85.0), s[2].ts.as_str()));
    // The decisions of the same block are read as before.
    assert_eq!(core.db().decisions(ID).unwrap()[0].text, "Décaler la mise en production au 12 janvier");

    let suggested = core.list_extract_suggestions(ID).unwrap();
    let got: Vec<(&str, Vec<i64>)> =
        suggested.iter().map(|x| (x.title.as_str(), x.sentences.iter().map(|y| y.segment_id).collect())).collect();
    assert_eq!(
        got,
        [
            ("Comparer le devis au budget", vec![s[0].id, s[1].id]),
            ("Décaler la mise en production", vec![s[2].id]),
            // The aside inside the passage stays out of it.
            ("Jusqu'au recrutement", vec![s[2].id, s[4].id]),
        ]
    );
    assert_eq!((suggested[0].t0, suggested[0].t1), (Some(50.0), Some(62.0)));
    assert!(core.list_extracts(Some(ID), None).unwrap().is_empty(), "nothing is saved as an extract without the user");
}

#[tokio::test]
async fn a_suggestion_becomes_an_extract_only_when_kept() {
    let core = core();
    let mut agent = FakeAgent::install(&core);
    let s = atlas(&core, false);
    summarize(&core, &mut agent, &the_usual()).await;
    let suggested = core.list_extract_suggestions(ID).unwrap();

    let kept = core.keep_extract_suggestion(suggested[0].id, None).unwrap();
    assert_eq!(kept.title.as_deref(), Some("Comparer le devis au budget"));
    assert_eq!(kept.sentences.iter().map(|x| x.segment_id).collect::<Vec<_>>(), [s[0].id, s[1].id]);
    let renamed = core.keep_extract_suggestion(suggested[1].id, Some("  La date\n")).unwrap();
    assert_eq!(renamed.title.as_deref(), Some("La date"));
    core.dismiss_extract_suggestion(suggested[2].id).unwrap();

    assert!(core.list_extract_suggestions(ID).unwrap().is_empty());
    assert_eq!(core.list_extracts(Some(ID), None).unwrap().len(), 2, "the dismissed one is not saved");
    for id in [suggested[0].id, suggested[2].id] {
        assert_eq!(format!("{:#}", core.keep_extract_suggestion(id, None).unwrap_err()), "extrait suggéré introuvable");
        assert_eq!(format!("{:#}", core.dismiss_extract_suggestion(id).unwrap_err()), "extrait suggéré introuvable");
    }
}

#[tokio::test]
async fn a_suggestion_whose_sentences_are_gone_is_not_listed_nor_kept() {
    let core = core();
    let mut agent = FakeAgent::install(&core);
    let s = atlas(&core, false);
    summarize(&core, &mut agent, &the_usual()).await;
    let id = core.list_extract_suggestions(ID).unwrap()[1].id;
    core.delete_segment(s[2].id).unwrap();

    let left: Vec<String> = core.list_extract_suggestions(ID).unwrap().into_iter().map(|x| x.title).collect();
    assert_eq!(left, ["Comparer le devis au budget", "Jusqu'au recrutement"]);
    assert!(core.keep_extract_suggestion(id, None).is_err());
    assert!(core.list_extracts(Some(ID), None).unwrap().is_empty());
    // The chapter at the deleted sentence is gone too; no other sentence takes it.
    assert_eq!(titles(&core), [("Devis".to_string(), s[0].id)]);
}

#[tokio::test]
async fn chapters_follow_the_summary_not_its_hand_edits() {
    let core = core();
    let mut agent = FakeAgent::install(&core);
    let s = atlas(&core, false);
    summarize(&core, &mut agent, &the_usual()).await;
    let before = titles(&core);

    let edited = core.db().get_report(ID).unwrap().unwrap().markdown.replace("Devis et date", "Le devis et la date");
    core.edit_report(ID, &edited).unwrap();
    assert_eq!(titles(&core), before, "a hand edit keeps them");
    core.restore_report_version(ID, 1).unwrap();
    assert_eq!(titles(&core), before, "so does an earlier version made current again");

    // Written again: the new answer's topics replace them, and its suggestions the old ones.
    summarize(&core, &mut agent, &answer(serde_json::json!([{ "at": "02:20", "title": "Recrutement" }]), serde_json::json!([]))).await;
    assert_eq!(titles(&core), [("Recrutement".to_string(), s[4].id)]);
    assert!(core.list_extract_suggestions(ID).unwrap().is_empty());
    // An answer without topics leaves none.
    summarize(&core, &mut agent, "# Revue Atlas\n\n## En bref\n- Rien.\n").await;
    assert!(titles(&core).is_empty());
}

/// The database keeps a confidential meeting's suggestions out, whatever is handed to it, and a
/// summary that left the computer is never saved for it (D-001).
#[test]
fn a_confidential_meeting_gets_no_suggestion_and_no_remote_chapters() {
    let core = core();
    let s = atlas(&core, true);
    let db = core.db();
    let save = |local: bool| {
        db.save_summary(&NewSummary {
            meeting_id: ID,
            scope: &crate::core::run_scope::RunScope { meeting: Some(ID.into()), local, ..Default::default() },
            markdown: "# Revue Atlas",
            provider: None,
            model: None,
            decisions: &[],
            actions: &[],
            continued: &[],
            replaced: &[],
            chapters: &[NewChapter { segment_id: s[0].id, title: "Devis".into() }],
            suggestions: &[NewSuggestion { title: "Le devis".into(), segment_ids: vec![s[0].id] }],
            decision_sources: &[],
            action_sources: &[],
            mentions: &[],
        })
    };
    assert!(save(false).is_err(), "a remote agent's summary is refused");
    assert!(titles(&core).is_empty());
    save(true).unwrap();
    assert_eq!(titles(&core), [("Devis".to_string(), s[0].id)], "the local AI's chapters are kept");
    assert!(core.list_extract_suggestions(ID).unwrap().is_empty(), "never a suggested extract");
    let rows: i64 = db.with(|c| c.query_row("SELECT COUNT(*) FROM extract_suggestions", [], |r| r.get(0))).unwrap();
    assert_eq!(rows, 0);
}

/// A chapter or a suggestion is never anchored at an aside, an echo or another meeting's sentence,
/// even when the database is handed one.
#[test]
fn the_database_anchors_nothing_at_an_aside_or_elsewhere() {
    let core = core();
    let s = atlas(&core, false);
    let db = core.db();
    db.insert_meeting(&Meeting { id: "autre".into(), ..meeting("autre", false) }).unwrap();
    let elsewhere = db
        .insert_segment(&NewSegment {
            meeting_id: "autre".into(),
            ts: "2026-11-24T10:00:10+01:00".into(),
            t0: Some(10.0),
            t1: Some(12.0),
            channel: "them".into(),
            speaker: "Eux-1".into(),
            text: "Ailleurs.".into(),
            private: false,
            is_echo: false,
        })
        .unwrap();
    db.save_summary(&NewSummary {
        meeting_id: ID,
        scope: &Default::default(),
        markdown: "# Revue Atlas",
        provider: None,
        model: None,
        decisions: &[],
        actions: &[],
        continued: &[],
        replaced: &[],
        chapters: &[
            NewChapter { segment_id: s[3].id, title: "Aparté".into() },
            NewChapter { segment_id: elsewhere.id, title: "Ailleurs".into() },
            NewChapter { segment_id: s[4].id, title: "Recrutement".into() },
        ],
        suggestions: &[
            NewSuggestion { title: "Aparté".into(), segment_ids: vec![s[3].id] },
            NewSuggestion { title: "Mêlé".into(), segment_ids: vec![s[2].id, s[3].id, elsewhere.id] },
        ],
        decision_sources: &[],
        action_sources: &[],
        mentions: &[],
    })
    .unwrap();
    assert_eq!(titles(&core), [("Recrutement".to_string(), s[4].id)]);
    let got: Vec<(String, Vec<i64>)> = core
        .list_extract_suggestions(ID)
        .unwrap()
        .into_iter()
        .map(|x| (x.title, x.sentences.iter().map(|y| y.segment_id).collect()))
        .collect();
    assert_eq!(got, [("Mêlé".to_string(), vec![s[2].id])]);
}

#[tokio::test]
async fn becoming_confidential_drops_the_suggestions_and_the_remote_chapters() {
    let core = core();
    let mut agent = FakeAgent::install(&core);
    atlas(&core, false);
    summarize(&core, &mut agent, &the_usual()).await;
    core.set_confidential(ID, true).unwrap();
    assert!(core.list_extract_suggestions(ID).unwrap().is_empty());
    assert!(titles(&core).is_empty(), "written by a remote agent");
}

#[tokio::test]
async fn the_markdown_export_lists_and_heads_the_chapters() {
    let core = core();
    let mut agent = FakeAgent::install(&core);
    atlas(&core, false);
    summarize(&core, &mut agent, &the_usual()).await;
    let md = core.export_meeting_as(ID, "markdown").unwrap();
    assert!(md.contains("## Chapitres\n\n- [00:50] Devis\n- [01:25] Mise en production\n"), "{md}");
    let devis = md.find("### Devis\n\n[00:50] Intervenant 1").unwrap_or_else(|| panic!("{md}"));
    let date = md.find("### Mise en production\n\n[01:25] Intervenant 2").unwrap_or_else(|| panic!("{md}"));
    assert!(md.find("## Chapitres").unwrap() < devis && devis < date);
    assert!(!md.contains("Jade"), "no aside");
}

#[tokio::test]
async fn chapters_travel_in_a_steno_file() {
    let sender = core();
    let mut agent = FakeAgent::install(&sender);
    atlas(&sender, false);
    summarize(&sender, &mut agent, &the_usual()).await;
    // Tags (#1034) travel in the same file, next to the chapters.
    sender.set_meeting_tags(ID, &["Atlas".into(), "à relire".into()]).unwrap();
    let file = crate::share::read(&sender.export_meeting_file(ID, true, None).unwrap()).unwrap();
    assert_eq!(file.meetings[0].tags, ["à relire", "Atlas"]);
    let shared: Vec<(usize, &str)> = file.meetings[0].chapters.iter().map(|c| (c.segment, c.title.as_str())).collect();
    // Positions in the file's transcript, which has no aside.
    assert_eq!(shared, [(0, "Devis"), (2, "Mise en production")]);

    let recipient = core();
    let id =
        recipient.import_meeting_file(&sender.export_meeting_file(ID, true, None).unwrap(), None, &Default::default()).unwrap().meeting_id;
    let got: Vec<(String, String)> = recipient
        .list_chapters(&id)
        .unwrap()
        .into_iter()
        .map(|c| {
            let text = recipient.db().segments(&id, false, false).unwrap().into_iter().find(|s| s.id == c.segment_id).unwrap().text;
            (c.title, text)
        })
        .collect();
    assert_eq!(
        got,
        [
            ("Devis".to_string(), "Le devis du prestataire arrive vendredi.".to_string()),
            ("Mise en production".to_string(), "On décale la mise en production au 12 janvier.".to_string()),
        ]
    );
    assert!(recipient.list_extract_suggestions(&id).unwrap().is_empty(), "suggestions stay with the sender");
    assert_eq!(recipient.db().meeting_tags(&id).unwrap(), ["à relire", "Atlas"]);
    // Without the transcript, no chapter; the tags still go.
    let summary_only = crate::share::read(&sender.export_meeting_file(ID, false, None).unwrap()).unwrap();
    assert!(summary_only.meetings[0].chapters.is_empty());
    assert_eq!(summary_only.meetings[0].tags, ["à relire", "Atlas"]);
}
