#![cfg(test)]
//! Evaluation of the local AI's summaries (#507, `docs/local-model.md`): the 45-minute synthetic
//! daily (`fixtures/daily-45min.jsonl`, made-up meeting) goes through the whole pipeline (replay,
//! asides, notes, summary job) with the local AI as the main engine, and the summary is scored
//! against `fixtures/daily-45min-reference.json`.
//!
//! Ignored: it needs the real helper and a downloaded model, and takes minutes. Run it with:
//!
//! ```text
//! make llm   # or: GGML_AVX2=ON … cargo build --release -p khairan-llm
//! KHAIRAN_LLM=$PWD/target/release/khairan-llm-runner KHAIRAN_EVAL_MODEL=ministral-3-8b \
//!   KHAIRAN_EVAL_MODELS=<folder holding the .gguf files> \
//!   cargo test -p khairan-cli --test local_eval -- --ignored --nocapture
//! ```
//!
//! The test itself runs in a debug build (`KHAIRAN_LLM` is only read with debug assertions); the
//! helper it points to is the release build, which does the work.
//!
//! The scores are written to `KHAIRAN_EVAL_OUT` (default `target/local-eval-<model>.json`).
//! `KHAIRAN_EVAL_DB=<eval.db>` scores the summary of an earlier run again, without the model.

use khairan_core::db::Db;
use std::path::{Path, PathBuf};
use support::{norm, root};

#[path = "support/local_ai.rs"]
mod support;

/// What the summary produced: its Markdown, decisions and actions (owner, text, due).
#[derive(Debug, Default, Clone, serde::Serialize)]
struct Produced {
    markdown: String,
    decisions: Vec<String>,
    actions: Vec<(Option<String>, String, Option<String>)>,
}

/// Scores of one summary; `passed` applies the threshold of `docs/local-model.md`.
#[derive(Debug, Clone, serde::Serialize)]
struct Score {
    sections: f64,
    decision_recall: f64,
    action_recall: f64,
    owner_accuracy: f64,
    due_accuracy: f64,
    action_precision: f64,
    invented_owners: usize,
    forbidden_found: Vec<String>,
    language_ok: bool,
    structured: bool,
    score: f64,
    passed: bool,
}

/// Minimum score, out of 100, with no forbidden fact, no invented owner, a structured block and
/// the right language.
const THRESHOLD: f64 = 70.0;

/// Every word of `all` is in `text`; `a|b` is either of them.
fn matches(text: &str, all: &[serde_json::Value]) -> bool {
    let t = norm(text);
    all.iter().filter_map(|w| w.as_str()).all(|w| w.split('|').any(|w| t.contains(&norm(w))))
}

/// The Markdown without its quoted lines (`> …`): they hold the sentences of the meeting, in the
/// language that was spoken, whatever the language of the summary.
fn own_words(markdown: &str) -> String {
    markdown.lines().filter(|l| !l.trim_start_matches([' ', '-', '*']).starts_with('>')).collect::<Vec<_>>().join("\n")
}

fn same(a: Option<&str>, b: Option<&str>) -> bool {
    let n = |x: Option<&str>| x.map(norm).filter(|x| !x.is_empty() && x != "null").map(|x| if x == "me" { "moi".to_string() } else { x });
    match (n(a), n(b)) {
        (None, None) => true,
        (Some(a), Some(b)) => a.contains(&b) || b.contains(&a),
        _ => false,
    }
}

fn score(reference: &serde_json::Value, p: &Produced) -> Score {
    let md = norm(&p.markdown);
    let list = |k: &str| reference[k].as_array().cloned().unwrap_or_default();
    let sections = list("sections");
    let sections_found = sections.iter().filter_map(|s| s.as_str()).filter(|s| md.contains(&norm(s))).count();
    let sections = if sections.is_empty() { 1.0 } else { sections_found as f64 / sections.len() as f64 };
    let decisions = list("decisions");
    let found =
        decisions.iter().filter(|d| p.decisions.iter().any(|x| matches(x, d["all"].as_array().map(Vec::as_slice).unwrap_or(&[])))).count();
    let decision_recall = if decisions.is_empty() { 1.0 } else { found as f64 / decisions.len() as f64 };
    let actions = list("actions");
    let (mut hit, mut owner_ok, mut due_ok) = (0usize, 0usize, 0usize);
    let mut used = vec![false; p.actions.len()];
    for a in &actions {
        let all = a["all"].as_array().map(Vec::as_slice).unwrap_or(&[]);
        if let Some(i) = p.actions.iter().enumerate().position(|(i, x)| !used[i] && matches(&x.1, all)) {
            used[i] = true;
            hit += 1;
            owner_ok += usize::from(same(p.actions[i].0.as_deref(), a["owner"].as_str()));
            due_ok += usize::from(same(p.actions[i].2.as_deref(), a["due"].as_str()));
        }
    }
    let action_recall = if actions.is_empty() { 1.0 } else { hit as f64 / actions.len() as f64 };
    let owner_accuracy = if hit == 0 { 0.0 } else { owner_ok as f64 / hit as f64 };
    let due_accuracy = if hit == 0 { 0.0 } else { due_ok as f64 / hit as f64 };
    let action_precision = if p.actions.is_empty() { 0.0 } else { hit as f64 / p.actions.len() as f64 };
    let people: Vec<String> = list("known_people").iter().filter_map(|x| x.as_str()).map(norm).collect();
    let invented_owners = p
        .actions
        .iter()
        .filter_map(|a| a.0.as_deref())
        .map(norm)
        .filter(|o| !o.is_empty() && o != "me" && !people.iter().any(|k| o.split(' ').any(|w| w == k)))
        .count();
    let everything =
        format!("{} {} {}", md, norm(&p.decisions.join(" ")), norm(&p.actions.iter().map(|a| a.1.clone()).collect::<Vec<_>>().join(" ")));
    let forbidden_found: Vec<String> =
        list("forbidden").iter().filter_map(|x| x.as_str()).filter(|f| everything.contains(&norm(f))).map(String::from).collect();
    let lang = reference["language"].as_str().unwrap_or("fr");
    let own = norm(&own_words(&p.markdown));
    let words: Vec<&str> = own.split(' ').collect();
    // Function words of the expected language only: a summary in the other one fails.
    let (fr, en): (&[&str], &[&str]) = (&["le", "la", "les", "des", "et", "pour", "sur", "est"], &["the", "and", "of", "to", "for", "is"]);
    let (mine, other) = if lang == "fr" { (fr, en) } else { (en, fr) };
    let count = |m: &[&str]| words.iter().filter(|w| m.contains(w)).count();
    let language_ok = count(mine) as f64 / words.len().max(1) as f64 > 0.04 && count(mine) > 2 * count(other);
    let structured = !p.markdown.contains("```json") && (!p.decisions.is_empty() || !p.actions.is_empty());
    let score = 100.0
        * (0.15 * sections
            + 0.20 * decision_recall
            + 0.30 * action_recall
            + 0.15 * owner_accuracy
            + 0.10 * due_accuracy
            + 0.10 * action_precision);
    let passed = score >= THRESHOLD && invented_owners == 0 && forbidden_found.is_empty() && language_ok && structured;
    Score {
        sections,
        decision_recall,
        action_recall,
        owner_accuracy,
        due_accuracy,
        action_precision,
        invented_owners,
        forbidden_found,
        language_ok,
        structured,
        score: (score * 10.0).round() / 10.0,
        passed,
    }
}

/// The reference, in the language of the evaluation (`KHAIRAN_EVAL_LANG`: `fr`, the default, or
/// `en`: the same French meeting summarized in English).
fn reference_in(lang: &str) -> serde_json::Value {
    let mut r: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(root().join("fixtures/daily-45min-reference.json")).unwrap()).unwrap();
    if let Some(over) = r.get(lang).cloned().and_then(|o| o.as_object().cloned()) {
        for (k, v) in over {
            r[k] = v;
        }
    }
    r
}

fn eval_lang() -> String {
    std::env::var("KHAIRAN_EVAL_LANG").unwrap_or_else(|_| "fr".into())
}

fn reference() -> serde_json::Value {
    reference_in(&eval_lang())
}

#[test]
fn scoring_follows_the_reference() {
    let r = reference();
    let perfect = Produced {
        markdown: "# Daily CYGNE\n## En bref\nPoint sur le verrou de créneau et l'export.\n## Décisions\n- x\n## Actions\n- y\n## Questions ouvertes\n- Aucune".into(),
        decisions: vec!["On garde le verrou de créneau dans ms-booking jusqu'à la v2".into()],
        actions: vec![
            (Some("Marie".into()), "Corriger APP-1234".into(), Some("vendredi".into())),
            (Some("Moi".into()), "Mettre à jour la page Confluence de l'export Brindille".into(), Some("jeudi".into())),
            (Some("Marie".into()), "Relancer le support Brindille".into(), Some("cet après-midi".into())),
        ],
    };
    let s = score(&r, &perfect);
    assert!(s.passed && s.score > 99.0, "{s:?}");
    // In English, the same meeting.
    let en = reference_in("en");
    let english = Produced {
        markdown: "# Daily CYGNE\n## Summary\nThe slot lock and the export.\n## Decisions\n- x\n## Actions\n- y\n## Open questions\n- None"
            .into(),
        decisions: vec!["Keep the slot lock in ms-booking until v2".into()],
        actions: vec![
            (Some("Marie".into()), "Fix APP-1234".into(), Some("Friday".into())),
            (Some("Me".into()), "Update the Confluence page on the Brindille export".into(), Some("by Thursday".into())),
            (Some("Marie".into()), "Follow up with Brindille support".into(), Some("this afternoon".into())),
        ],
    };
    let s = score(&en, &english);
    assert!(s.passed && s.score > 99.0, "{s:?}");
    assert!(!score(&en, &perfect).passed, "a French summary when English was asked fails");
    // The sentences it quotes are in French, as they were said; what it says of them is not.
    let quote = "> [33:24] Eux : Je relancerai le support et la page pour les stations, sur le front.\n";
    let mut quoting = english.clone();
    quoting.markdown.push_str(&format!("\n{}", quote.repeat(5)));
    quoting.decisions = vec!["Keep the slot lock in ms-booking until version 2".into()];
    let s = score(&en, &quoting);
    assert!(s.passed && s.score > 99.0, "{s:?}");
    quoting.markdown.push_str("Marie relance le support et la page pour les stations, sur le front.");
    assert!(!score(&en, &quoting).language_ok, "a comment in French is not a quote");
    let mut bad = perfect.clone();
    bad.actions[0].0 = Some("Lucas".into());
    bad.markdown.push_str("\n- Réserver la salle pour vendredi");
    let s = score(&r, &bad);
    assert!(!s.passed, "{s:?}");
    assert_eq!((s.invented_owners, s.forbidden_found.len()), (1, 1));
    let s = score(&r, &Produced { markdown: "# Daily\nRien.".into(), ..Default::default() });
    assert!(!s.passed && s.score < 10.0, "{s:?}");
}

#[test]
#[ignore = "needs the khairan-llm helper and a downloaded model; takes minutes"]
fn local_summary_meets_the_threshold() {
    let model = std::env::var("KHAIRAN_EVAL_MODEL").unwrap_or_else(|_| "ministral-3-8b".into());
    if let Some(db) = std::env::var_os("KHAIRAN_EVAL_DB") {
        let db = Db::open(Path::new(&db)).unwrap();
        let id = db.list_meetings(&Default::default()).unwrap().into_iter().next().expect("a meeting").meeting.id;
        report(&model, &db, &id, None);
        return;
    }
    assert!(std::env::var_os("KHAIRAN_LLM").is_some(), "KHAIRAN_LLM: path of the khairan-llm helper");
    let models = PathBuf::from(std::env::var_os("KHAIRAN_EVAL_MODELS").expect("KHAIRAN_EVAL_MODELS: folder of the .gguf files"));
    if support::ran_in_child("local_summary_meets_the_threshold", &model, Some(&models)) {
        return;
    }
    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
    rt.block_on(async {
        let (c, id, minutes) = support::replayed(&root().join("fixtures/daily-45min.jsonl"), Some(&model), &eval_lang()).await;
        let passed = report(&model, c.db(), &id, Some(minutes));
        c.shutdown();
        assert!(passed, "below the threshold of docs/local-model.md");
    });
}

/// Scores the summary of meeting `id`, prints and writes the results; `true` when it passes.
fn report(model: &str, db: &Db, id: &str, minutes: Option<f64>) -> bool {
    let report = db.get_report(id).unwrap().unwrap();
    let produced = Produced {
        markdown: report.markdown.clone(),
        decisions: db.decisions(id).unwrap().into_iter().map(|d| d.text).collect(),
        actions: db.actions(id).unwrap().into_iter().map(|a| (a.owner, a.text, a.due)).collect(),
    };
    let s = score(&reference(), &produced);
    let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1);
    let out = serde_json::json!({
        "model": model,
        "language": eval_lang(),
        "minutes": minutes.map(|m| (m * 10.0).round() / 10.0),
        "machine": format!("{} {}, {cores} cores", std::env::consts::OS, std::env::consts::ARCH),
        "score": s,
        "produced": produced,
    });
    let file = std::env::var_os("KHAIRAN_EVAL_OUT")
        .map(PathBuf::from)
        .unwrap_or_else(|| root().join("target").join(format!("local-eval-{model}-{}.json", eval_lang())));
    let _ = std::fs::create_dir_all(file.parent().unwrap_or(Path::new(".")));
    std::fs::write(&file, serde_json::to_string_pretty(&out).unwrap()).unwrap();
    println!("{}", serde_json::to_string_pretty(&out).unwrap());
    s.passed
}
