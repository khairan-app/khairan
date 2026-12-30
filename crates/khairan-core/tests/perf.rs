//! Critère de performance (PLAN §2) : recherche plein texte sur 500 réunions < 200 ms.
//! Lancement : `cargo test -p khairan-core --release --test perf -- --ignored --nocapture --test-threads=1`
//! (one at a time: side by side, the tests time each other's work and disk writes too).
#![cfg(test)]

use khairan_core::db::Db;
use khairan_core::db::NewSegment;
use khairan_core::model::{Meeting, MeetingFilter, NewAction};
use std::time::Instant;

/// Set in the child process started by [`run_in_child`].
const CHILD_MARKER: &str = "KHAIRAN_PERF_CHILD";

/// Attached files are stored in the data folder, whatever database the core was given: a test that
/// makes some reruns itself, alone, with a data folder of its own, never the user's. Returns `true`
/// in the parent, which must then return.
fn run_in_child(test: &str) -> bool {
    if std::env::var_os(CHILD_MARKER).is_some() {
        return false;
    }
    let home = tempfile::tempdir().unwrap();
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args([test, "--exact", "--ignored", "--nocapture", "--test-threads=1"])
        .env(CHILD_MARKER, "1")
        .env("KHAIRAN_HOME", home.path())
        .status()
        .unwrap();
    assert!(status.success(), "{test} failed in its child process ({status})");
    true
}

/// 500 meetings of 300 sentences and a summary each. Returns each meeting's id and the ids of its
/// first two sentences.
fn fill_500_meetings(db: &Db) -> Vec<(String, [i64; 2])> {
    let words = [
        "verrou",
        "créneau",
        "ms-booking",
        "export",
        "Brindille",
        "saga",
        "gateway",
        "recette",
        "latence",
        "batch",
        "monitor",
        "ticket",
        "migration",
        "pagination",
        "timeout",
        "client",
        "location",
        "station",
        "sprint",
        "démo",
    ];
    let mut seed = 7u64;
    let mut rnd = |n: usize| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) as usize % n
    };
    let mut meetings = Vec::new();
    for m in 0..500 {
        let id = format!("m{m:03}");
        let mut first = [0; 2];
        db.insert_meeting(&Meeting {
            id: id.clone(),
            title: Some(format!("Réunion {m}")),
            title_source: None,
            started_at: format!("2026-{:02}-{:02}T10:00:00+01:00", 1 + m % 12, 1 + m % 28),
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
        for s in 0..300 {
            // Vocabulaire réaliste : 3 000 mots courants + un terme métier par phrase.
            let mut text: Vec<String> = (0..11).map(|_| format!("mot{}", rnd(3000))).collect();
            text.insert(rnd(11), words[rnd(words.len())].to_string());
            let segment = db
                .insert_segment(&NewSegment {
                    meeting_id: id.clone(),
                    ts: "2026-01-01T10:00:00+01:00".into(),
                    t0: Some(s as f64),
                    t1: Some(s as f64 + 2.0),
                    channel: if s % 2 == 0 { "me".into() } else { "them".into() },
                    speaker: "Eux".into(),
                    text: format!("Phrase {s} : {}", text.join(" ")),
                    private: false,
                    is_echo: false,
                })
                .unwrap();
            if let Some(slot) = first.get_mut(s) {
                *slot = segment.id;
            }
        }
        db.save_report(&id, &format!("# Réunion {m}\n## Décisions\n- {}", words[m % 20]), None, None, false).unwrap();
        meetings.push((id, first));
    }
    meetings
}

/// Like [`best_of`], for a write: `prepare` (not timed) gives it something to write again, and the
/// runs stop at the first one within the budget. A shared CI machine can stall one run (#1342).
fn best_within(what: &str, budget_ms: u128, runs: usize, mut prepare: impl FnMut(usize), mut f: impl FnMut()) {
    let mut best = std::time::Duration::MAX;
    for run in 0..runs {
        prepare(run);
        let t = Instant::now();
        f();
        let d = t.elapsed();
        report(format_args!("{what}: {d:?} (budget {budget_ms} ms, run {} of {runs} at most)", run + 1));
        best = best.min(d);
        if best.as_millis() < budget_ms {
            return;
        }
    }
    panic!("{what} too slow: best {best:?} of {runs} runs, budget {budget_ms} ms");
}

/// Prints a figure even when the test passes (libtest captures `eprintln!`, not the handle), so
/// that a CI log shows how close it ran to its limit.
fn report(line: std::fmt::Arguments<'_>) {
    use std::io::Write;
    let _ = writeln!(std::io::stderr(), "{line}");
}

#[test]
#[ignore]
fn recherche_sur_500_reunions() {
    let dir = tempfile::tempdir().unwrap();
    let db = Db::open(&dir.path().join("perf.db")).unwrap();
    let t = Instant::now();
    fill_500_meetings(&db);
    eprintln!("remplissage : {:?} (150 000 phrases)", t.elapsed());
    for q in ["verrou de créneau", "Brindille", "ms-booking timeout", "pagination batch recette"] {
        let t = Instant::now();
        let hits = db.search(q, 100).unwrap();
        let d1 = t.elapsed();
        let t = Instant::now();
        let list = db.list_meetings(&MeetingFilter { query: Some(q.into()), ..Default::default() }).unwrap();
        let d2 = t.elapsed();
        eprintln!("« {q} » : search {} résultats en {d1:?} ; liste filtrée {} réunions en {d2:?}", hits.len(), list.len());
        assert!(d1.as_millis() < 200, "recherche trop lente : {d1:?}");
        assert!(d2.as_millis() < 200, "liste filtrée trop lente : {d2:?}");
    }
}

#[test]
#[ignore]
fn saving_a_note_with_2000_references() {
    use khairan_core::core::{Core, CoreOptions, MemoInput};
    let dir = tempfile::tempdir().unwrap();
    let core = Core::new(Db::open(&dir.path().join("perf.db")).unwrap(), CoreOptions::default()).unwrap();
    let line = |n: usize| format!("Ligne {n} : voir [Note {n}](steno:note/{}) pour le détail de la recette.\n", n + 1);
    let mut body: String = (1..=2000).map(line).collect();
    while body.len() < 200_000 {
        body.push_str("Du texte de remplissage sans aucun lien, pour peser sur le texte de la note.\n");
    }
    let memo = core.create_memo(MemoInput { body: Some(body.clone()), ..Default::default() }).unwrap();
    for i in 0..5 {
        let edited = body.replacen(&line(1000), &format!("Ligne 1000 modifiée {i} : voir [Note 1000](steno:note/1001).\n"), 1);
        let t = Instant::now();
        core.update_memo(memo.id, MemoInput { body: Some(edited), ..Default::default() }).unwrap();
        let d = t.elapsed();
        eprintln!("mise à jour d'une note de {} Ko, 2 000 références : {d:?}", body.len() / 1000);
        assert!(d.as_millis() < 200, "enregistrement trop lent : {d:?}");
    }
}

/// #1097: the boxes' statuses come with the references' one lookup, not one query each.
#[test]
fn exporting_a_note_with_500_action_boxes() {
    use khairan_core::core::{Core, CoreOptions, MemoInput};
    let dir = tempfile::tempdir().unwrap();
    let core = Core::new(Db::open(&dir.path().join("perf.db")).unwrap(), CoreOptions::default()).unwrap();
    let db = core.db();
    db.insert_meeting(&Meeting {
        id: "m1".into(),
        title: Some("Point Cygne".into()),
        title_source: None,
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
    let new: Vec<NewAction> = (0..500).map(|i| NewAction { text: format!("Action {i}"), ..Default::default() }).collect();
    db.replace_decisions_actions("m1", &[], &new).unwrap();
    let actions = db.actions("m1").unwrap();
    for a in &actions {
        db.set_action_status(a.id, "done").unwrap();
    }
    let body: String = actions.iter().map(|a| format!("- [ ] [Action](steno:action/m1/{})\n", a.id)).collect();
    let memo = core.create_memo(MemoInput { body: Some(body), ..Default::default() }).unwrap();
    let t = Instant::now();
    let md = core.export_memo(memo.id).unwrap();
    let d = t.elapsed();
    eprintln!("export of a note with 500 action boxes: {d:?}");
    assert_eq!(md.matches("- [x] Action").count(), 500);
    assert!(d.as_millis() < 200, "export too slow: {d:?}");
}

#[test]
#[ignore]
fn saving_a_note_of_distinct_short_links() {
    use khairan_core::core::{Core, CoreOptions, MemoInput};
    let dir = tempfile::tempdir().unwrap();
    let core = Core::new(Db::open(&dir.path().join("perf.db")).unwrap(), CoreOptions::default()).unwrap();
    let link = |n: usize| format!("[a](steno:note/{n})\n");
    let mut body = String::new();
    let mut n = 1;
    while body.len() < 1_000_000 {
        body.push_str(&link(n));
        n += 1;
    }
    let memo = core.create_memo(MemoInput { body: Some(body.clone()), ..Default::default() }).unwrap();
    for i in 0..3 {
        let edited = body.replacen(&link(500), &format!("[b{i}](steno:note/{})\n", n + i), 1);
        let t = Instant::now();
        core.update_memo(memo.id, MemoInput { body: Some(edited), ..Default::default() }).unwrap();
        let d = t.elapsed();
        eprintln!("mise à jour d'une note de {} Ko, {n} références distinctes : {d:?}", body.len() / 1000);
        assert!(d.as_millis() < 1000, "enregistrement trop lent : {d:?}");
    }
}

#[test]
#[ignore]
fn references_on_500_meetings() {
    use khairan_core::core::{Core, MemoInput};
    use khairan_core::model::NewAction;
    use khairan_core::planning::Participant;
    let dir = tempfile::tempdir().unwrap();
    let db = Db::open(&dir.path().join("perf.db")).unwrap();
    let t = Instant::now();
    let meetings = fill_500_meetings(&db);
    let core = Core::new(db, Default::default()).unwrap();
    let cygne = core.create_project("Cygne").unwrap().project.id;
    let first = ["Inès", "Paul", "Léa", "Hugo", "Zoé", "Jules", "Chloé", "Louis"];
    let last = ["Garnier", "Mercier", "Martin", "Bernard", "Lambert", "Roux"];
    for (m, (id, sentences)) in meetings.iter().enumerate() {
        let owner = |i: usize| Some(if (m + i).is_multiple_of(2) { "Inès Garnier" } else { "Paul Mercier" }.to_string());
        let actions: Vec<NewAction> =
            (0..3).map(|i| NewAction { owner: owner(i), text: format!("Relire le budget {m}-{i}"), due: None }).collect();
        let decisions = [format!("Valider la recette {m}"), format!("Garder le serveur Brindille {m}")];
        core.db().replace_decisions_actions(id, &decisions, &actions).unwrap();
        core.create_extract(id, &sentences[..1], None, Some(&format!("Le budget Cygne {m}"))).unwrap();
        core.create_extract(id, &sentences[1..], None, None).unwrap();
        let guests: Vec<Participant> = (0..3)
            .map(|i| Participant {
                name: format!("{} {}", first[(m + i) % first.len()], last[(m / 3 + i) % last.len()]),
                email: None,
                source: "calendar".into(),
            })
            .collect();
        core.set_participants(id, &guests).unwrap();
    }
    for n in 0..1000 {
        let (title, body) = if n % 5 == 0 {
            (String::new(), format!("Point budget du jour {n}\nla suite de la note"))
        } else {
            (format!("Budget Cygne {n}"), "Une note de travail.".to_string())
        };
        let project_id = (n % 3 == 0).then_some(cygne);
        core.create_memo(MemoInput { title: Some(title), body: Some(body), project_id: Some(project_id), ..Default::default() }).unwrap();
    }
    eprintln!("fill: {:?} (500 meetings, 1,000 notes)", t.elapsed());
    for q in ["", "bud", "budjet cygne", "ines", "réunion 42"] {
        let t = Instant::now();
        let found = core.find_link_targets(q, None, Some(cygne), None).unwrap();
        let d = t.elapsed();
        eprintln!("« {q} »: find_link_targets, {} targets in {d:?}", found.len());
        assert!(!found.is_empty(), "{q}");
        assert!(d.as_millis() < 50, "autocomplete too slow: {d:?}");
    }
}

// ------------------------------------------------------------------ notes (#1111)

/// Made-up vocabulary of the notes' text.
const NOTE_WORDS: [&str; 24] = [
    "recette",
    "budget",
    "nouvelle",
    "maquette",
    "relecture",
    "planning",
    "Brindille",
    "Hublot",
    "Cygne",
    "livraison",
    "devis",
    "atelier",
    "notre",
    "chantier",
    "jalon",
    "lot",
    "export",
    "écran",
    "palier",
    "noyau",
    "suivi",
    "retour",
    "nombre",
    "version",
];

/// A tiny deterministic generator: the same fixture on every run.
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) as usize % n
    }
}

/// Lines of made-up words appended to `text` until it holds at least `bytes` bytes.
fn pad_with_words(text: &mut String, bytes: usize, rng: &mut Rng) {
    while text.len() < bytes {
        let line: Vec<&str> = (0..12).map(|_| NOTE_WORDS[rng.below(NOTE_WORDS.len())]).collect();
        text.push_str(&line.join(" "));
        text.push_str(".\n");
    }
}

/// What [`fill_10k_notes`] made: a 4 KB note, the 1 MiB one and the projects.
struct NotesFixture {
    small: i64,
    big: i64,
    projects: Vec<i64>,
    /// The note references of `big`, in text order.
    big_refs: Vec<i64>,
}

/// 10,000 notes of about 4 KB (20 % untitled, 30 % in 3 projects), each citing two earlier notes
/// and a project; 20 of them of 200 KB; then one of 1 MiB with 2,000 references.
fn fill_10k_notes(core: &khairan_core::core::Core) -> NotesFixture {
    use khairan_core::core::MemoInput;
    let projects: Vec<i64> = ["Cygne", "Hublot", "Brindille"].iter().map(|p| core.create_project(p).unwrap().project.id).collect();
    let mut rng = Rng(11);
    let mut ids: Vec<i64> = Vec::with_capacity(10_000);
    for n in 0..10_000usize {
        let title = if n % 5 == 0 { String::new() } else { format!("Note {n} {}", NOTE_WORDS[n % NOTE_WORDS.len()]) };
        let project_id = (n % 10 < 3).then(|| projects[n % 3]);
        let mut body = format!("Point {n} sur la {}\n", NOTE_WORDS[rng.below(NOTE_WORDS.len())]);
        if !ids.is_empty() {
            let (a, b) = (ids[rng.below(ids.len())], ids[rng.below(ids.len())]);
            let p = projects[rng.below(projects.len())];
            body.push_str(&format!("Voir [Note {a}](steno:note/{a}) et [Note {b}](steno:note/{b}), projet [P](steno:project/{p}).\n"));
        }
        let size = if n % 500 == 250 { 200_000 } else { 4_000 };
        pad_with_words(&mut body, size, &mut rng);
        let memo = core.create_memo(MemoInput { title: Some(title), body: Some(body), project_id: Some(project_id), ..Default::default() });
        ids.push(memo.unwrap().id);
    }
    let big_refs: Vec<i64> = (0..2000).map(|k| ids[k * 5 + 1]).collect();
    let mut body: String = big_refs.iter().enumerate().map(|(k, id)| format!("Ligne {k} : voir [Note {id}](steno:note/{id}).\n")).collect();
    pad_with_words(&mut body, 1_040_000, &mut rng);
    let big = core.create_memo(MemoInput { title: Some("Grand cahier".into()), body: Some(body), ..Default::default() }).unwrap().id;
    NotesFixture { small: ids[5001], big, projects, big_refs }
}

/// Runs a read `runs` times, prints each time, and fails when even the fastest run took
/// `budget_ms` or more: a shared CI machine can stall one run, a slow path stalls them all.
fn best_of<T>(what: &str, budget_ms: u128, runs: usize, mut f: impl FnMut() -> T) -> T {
    let mut best = None;
    let mut out = None;
    for _ in 0..runs {
        let t = Instant::now();
        out = Some(f());
        let d = t.elapsed();
        eprintln!("{what}: {d:?} (budget {budget_ms} ms, best of {runs})");
        best = Some(best.map_or(d, |b: std::time::Duration| b.min(d)));
    }
    let (Some(best), Some(out)) = (best, out) else { unreachable!("runs is at least 1") };
    assert!(best.as_millis() < budget_ms, "{what} too slow: best {best:?}, budget {budget_ms} ms");
    out
}

/// Runs `f`, prints how long it took, and fails when it took `budget_ms` or more.
fn timed<T>(what: &str, budget_ms: u128, f: impl FnOnce() -> T) -> T {
    let t = Instant::now();
    let out = f();
    let d = t.elapsed();
    eprintln!("{what}: {d:?} (budget {budget_ms} ms)");
    assert!(d.as_millis() < budget_ms, "{what} too slow: {d:?}, budget {budget_ms} ms");
    out
}

#[test]
#[ignore]
fn ten_thousand_notes_stay_fast() {
    use khairan_core::core::{Core, CoreOptions, MemoInput};
    use khairan_core::model::{LinkKind, LinkRef, MemoFilter, MemoSort};
    let dir = tempfile::tempdir().unwrap();
    let core = Core::new(Db::open(&dir.path().join("perf.db")).unwrap(), CoreOptions::default()).unwrap();
    let t = Instant::now();
    let fx = fill_10k_notes(&core);
    eprintln!("fill: {:?} (10,000 notes, 20 of 200 KB, one of 1 MiB)", t.elapsed());

    for (limit, budget) in [(50, 10), (200, 30)] {
        let page = best_of(&format!("list_memo_summaries limit {limit}"), budget, 3, || {
            core.list_memo_summaries(&MemoFilter { limit: Some(limit), ..Default::default() }).unwrap()
        });
        assert_eq!(page.memos.len(), usize::try_from(limit).unwrap());
        let json = serde_json::to_vec(&page).unwrap().len();
        eprintln!("  JSON of the page: {json} bytes");
        assert!(json < 300_000, "page of {limit}: {json} bytes");
    }
    for &p in &fx.projects {
        let page = best_of("list_memo_summaries limit 50, one project", 10, 3, || {
            core.list_memo_summaries(&MemoFilter { project_id: Some(p), limit: Some(50), ..Default::default() }).unwrap()
        });
        assert_eq!(page.memos.len(), 50);
    }
    // Pinning and extra sort orders (`created`, `title`) walk their own indexes (#1171).
    core.set_memo_pinned(fx.small, true).unwrap();
    for (label, sort) in [("sort=created, pins_first", MemoSort::Created), ("sort=title, pins_first", MemoSort::Title)] {
        let page = best_of(label, 15, 3, || {
            core.list_memo_summaries(&MemoFilter { sort: Some(sort), pins_first: true, limit: Some(50), ..Default::default() }).unwrap()
        });
        assert_eq!(page.pinned.len(), 1);
        assert_eq!(page.memos.len(), 50);
    }
    core.set_memo_pinned(fx.small, false).unwrap();
    // A one- or two-letter query matches almost every note, so ranking it reads far more rows:
    // about 30 ms here and about four times that on a slow CI runner, hence its wider budget.
    for (q, budget) in [("recette budget", 100), ("no", 250), ("n", 250), ("point 42", 100)] {
        let page = best_of(&format!("ranked search « {q} »"), budget, 3, || {
            core.list_memo_summaries(&MemoFilter { query: Some(q.into()), ranked: true, ..Default::default() }).unwrap()
        });
        eprintln!("  {} shown of {}", page.memos.len(), page.total);
        assert!(!page.memos.is_empty(), "{q}");
    }

    // Each edit writes a body the note did not have yet, so no run is a no-op.
    let small = core.memo(fx.small).unwrap().body;
    let mut i = 0;
    best_of("edit of a 4 KB note", 20, 3, || {
        i += 1;
        core.update_memo(fx.small, MemoInput { body: Some(format!("{small}Retouche {i}.\n")), ..Default::default() }).unwrap()
    });
    best_of("edit of a 4 KB note adding a reference", 20, 3, || {
        i += 1;
        let body = format!("{small}Retouche {i} [x](steno:note/1).\n");
        core.update_memo(fx.small, MemoInput { body: Some(body), ..Default::default() }).unwrap()
    });

    let big = core.memo(fx.big).unwrap().body;
    let line = format!("Ligne 1000 : voir [Note {id}](steno:note/{id}).\n", id = fx.big_refs[1000]);
    assert!(big.contains(&line));
    let mut edited = (0..3).map(|i| big.replacen(&line, &format!("Ligne 1000 modifiée {i} : voir [Note 1](steno:note/1).\n"), 1));
    best_of("body edit of the 1 MiB note", 300, 3, || {
        let Some(body) = edited.next() else { unreachable!("one edited body per run") };
        core.update_memo(fx.big, MemoInput { body: Some(body), ..Default::default() }).unwrap()
    });
    let mut i = 0;
    best_of("title-only edit of the 1 MiB note", 50, 3, || {
        i += 1;
        core.update_memo(fx.big, MemoInput { title: Some(format!("Grand cahier {i}")), ..Default::default() }).unwrap()
    });

    let refs: Vec<LinkRef> = fx.big_refs.iter().take(500).map(|id| LinkRef { kind: LinkKind::Note, target: id.to_string() }).collect();
    let resolved = best_of("resolve_links, 500 references", 30, 3, || core.resolve_links(&refs).unwrap());
    assert_eq!(resolved.len(), 500);
    let md = best_of("export_memo of the 1 MiB note", 200, 3, || core.export_memo(fx.big).unwrap());
    assert!(md.len() > 1_000_000);
    // `[[` among the 10,001 notes (#1147): scored in the database on the stored title keys.
    for q in ["", "note", "budjet", "note 4242 recette", "zz"] {
        let found = best_of(&format!("[[ « {q} », 10,001 notes"), 50, 3, || {
            core.find_link_targets(q, Some(&[LinkKind::Note]), Some(fx.projects[0]), None).unwrap()
        });
        assert_eq!(found.is_empty(), q == "zz", "{q}");
    }
    // The global search, which reads the notes too (#1147, #1186). Snippets are built in Rust on
    // the kept rows only, stopping at the first match (~10–25 ms here; 200 ms leaves CI headroom).
    for (q, budget) in [("recette budget", 200), ("point 4242", 100)] {
        let hits = best_of(&format!("global search « {q} », 10,001 notes"), budget, 3, || core.db().search(q, 100).unwrap());
        assert!(!hits.is_empty(), "{q}");
    }
    let page = best_of("MCP page at offset 5,000 (public only)", 50, 3, || {
        core.db().list_memo_summaries(&MemoFilter { public_only: true, offset: Some(5000), limit: Some(51), ..Default::default() }).unwrap()
    });
    assert_eq!(page.len(), 51);
    timed("reindex_all_memos of the 10,001 notes", 5000, || core.db().reindex_all_memos().unwrap());
    // Several notes at once (#1242): 1,000 notes (200 untitled, two of 200 KB) moved into a project,
    // then trashed, each batch one call and one transaction (about 45 ms and 5 ms here).
    let batch: Vec<i64> = {
        let raw = rusqlite::Connection::open(dir.path().join("perf.db")).unwrap();
        let mut st = raw.prepare("SELECT id FROM memos WHERE deleted_at IS NULL ORDER BY id LIMIT 1000 OFFSET 3000").unwrap();
        st.query_map([], |r| r.get(0)).unwrap().collect::<rusqlite::Result<_>>().unwrap()
    };
    assert_eq!(batch.len(), 1000);
    let moved = timed("move_memos of 1,000 notes into a project", 400, || core.move_memos(&batch, None, Some(fx.projects[1])).unwrap());
    assert_eq!(moved.moved.len(), 1000);
    let trashed = timed("delete_memos of 1,000 notes", 150, || core.delete_memos(&batch).unwrap());
    assert_eq!(trashed.trashed.len(), 1000);
    // Trash 2,000 notes (the 2,000 most recent): active lists and trash listing keep their
    // budgets thanks to partial `WHERE deleted_at IS NULL` and `memos_deleted` indexes (#1169).
    let raw = rusqlite::Connection::open(dir.path().join("perf.db")).unwrap();
    raw.execute("UPDATE memos SET deleted_at = '2026-12-10T10:00:00Z' WHERE id > 8000", []).unwrap();
    drop(raw);
    let page = best_of("list_memo_summaries limit 50 with 2,000 trashed", 10, 3, || {
        core.list_memo_summaries(&MemoFilter { pins_first: true, limit: Some(50), ..Default::default() }).unwrap()
    });
    assert_eq!(page.memos.len(), 50);
    let trash = best_of("list_trashed_memos limit 50 of 2,000", 10, 3, || core.list_trashed_memos(Some(50), None).unwrap());
    assert!(trash.total >= 2000);
    assert_eq!(trash.memos.len(), 50);
    // 1,000 notes of the day (#1178), the latest changed of those left, so that the list's sort
    // index walks past all of them before its first row. A day each, written here directly.
    let raw = rusqlite::Connection::open(dir.path().join("perf.db")).unwrap();
    let days = raw.execute("UPDATE memos SET day = date('2030-01-01', '-' || (8000 - id) || ' days') WHERE id > 7000 AND id <= 8000", []);
    assert_eq!(days.unwrap(), 1000);
    drop(raw);
    for (label, sort) in [("updated", MemoSort::Updated), ("created", MemoSort::Created), ("title", MemoSort::Title)] {
        let filter = MemoFilter { sort: Some(sort), pins_first: true, group_day_notes: true, limit: Some(50), ..Default::default() };
        let page = best_of(&format!("list_memo_summaries limit 50, 1,000 notes of the day apart, sort={label}"), 15, 3, || {
            core.list_memo_summaries(&filter).unwrap()
        });
        assert_eq!(page.memos.len(), 50);
        assert!(page.memos.iter().all(|m| m.day.is_none()));
    }
    let grouped = MemoFilter { pins_first: true, ..Default::default() };
    for limit in [5, 31] {
        let page =
            best_of(&format!("list_day_notes limit {limit} of 1,000"), 10, 3, || core.list_day_notes(&grouped, None, Some(limit)).unwrap());
        assert_eq!((page.total, page.memos.len()), (1000, usize::try_from(limit).unwrap()));
    }
    let old = best_of("list_day_notes, an older page", 10, 3, || core.list_day_notes(&grouped, Some("2028-01-01"), Some(31)).unwrap());
    assert_eq!(old.memos.len(), 31);
    for &p in &fx.projects {
        let filter = MemoFilter { project_id: Some(p), pins_first: true, ..Default::default() };
        let page = best_of("list_day_notes limit 5, one project", 10, 3, || core.list_day_notes(&filter, None, Some(5)).unwrap());
        assert_eq!(page.memos.len(), 5);
    }
    let around = best_of("day_note_around", 5, 3, || core.day_note_around(7500).unwrap().unwrap());
    assert!(around.previous.is_some() && around.next.is_some());
}

#[test]
#[ignore]
fn autocomplete_among_2000_untitled_50kb_notes() {
    use khairan_core::core::{Core, CoreOptions, MemoInput};
    use khairan_core::model::LinkKind;
    let dir = tempfile::tempdir().unwrap();
    let core = Core::new(Db::open(&dir.path().join("perf.db")).unwrap(), CoreOptions::default()).unwrap();
    let mut rng = Rng(5);
    let t = Instant::now();
    for n in 0..2000 {
        let mut body = format!("Point {n} du jour sur la {}\n", NOTE_WORDS[rng.below(NOTE_WORDS.len())]);
        pad_with_words(&mut body, 50_000, &mut rng);
        core.create_memo(MemoInput { body: Some(body), ..Default::default() }).unwrap();
    }
    eprintln!("fill: {:?} (2,000 untitled notes of 50 KB)", t.elapsed());
    for q in ["", "point", "pont", "point 42"] {
        let found = best_of(&format!("[[ « {q} »"), 50, 3, || core.find_link_targets(q, Some(&[LinkKind::Note]), None, None).unwrap());
        assert!(!found.is_empty(), "{q}");
    }
}

// ------------------------------------------------------------------ people in the `@` menu (#1116)

/// 5,000 meetings, each with 4 guests out of 2,000 made-up people and 2 actions owned by them.
fn fill_5000_meetings_2000_people(core: &khairan_core::core::Core) {
    use khairan_core::model::NewAction;
    use khairan_core::planning::Participant;
    let first = ["Inès", "Paul", "Léa", "Hugo", "Zoé", "Jules", "Chloé", "Louis", "Maël", "Nina"];
    let person = |n: usize| format!("{} Martin{}", first[n % first.len()], n / first.len());
    let mut rng = Rng(11);
    for m in 0..5000 {
        let id = format!("p{m:04}");
        core.db()
            .insert_meeting(&Meeting {
                id: id.clone(),
                title: Some(format!("Point {m}")),
                title_source: None,
                started_at: format!("20{:02}-{:02}-{:02}T10:00:00+01:00", 20 + m / 400, 1 + m % 12, 1 + m % 28),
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
        let guests: Vec<Participant> =
            (0..4).map(|_| Participant { name: person(rng.below(2000)), email: None, source: "calendar".into() }).collect();
        core.set_participants(&id, &guests).unwrap();
        let actions: Vec<NewAction> =
            (0..2).map(|i| NewAction { owner: Some(person(rng.below(2000))), text: format!("Relire {m}-{i}"), due: None }).collect();
        core.db().replace_decisions_actions(&id, &[], &actions).unwrap();
    }
}

#[test]
#[ignore]
fn people_menu_among_5000_meetings() {
    use khairan_core::model::{LinkKind, LinkRef};
    use khairan_core::planning::Participant;
    let dir = tempfile::tempdir().unwrap();
    let core = khairan_core::core::Core::new(Db::open(&dir.path().join("perf.db")).unwrap(), Default::default()).unwrap();
    let t = Instant::now();
    fill_5000_meetings_2000_people(&core);
    eprintln!("fill: {:?} (5,000 meetings, 2,000 people)", t.elapsed());
    let people = |q: &str| core.find_link_targets(q, Some(&[LinkKind::Person]), None, None).unwrap();
    // The first `@` after a change reads every name once (about 27 ms here)…
    let found = timed("@ « i », people read again", 200, || people("i"));
    assert_eq!(found.len(), 20);
    // …then each key only scores them (about 0.15 ms here; 27 ms before #1116).
    for q in ["in", "ine", "inès mar", "zz"] {
        best_of(&format!("@ « {q} », people"), 10, 3, || people(q));
        // Every kind: meetings, notes, extracts… (about 12 ms here).
        best_of(&format!("@ « {q} », every kind"), 100, 3, || core.find_link_targets(q, None, None, None).unwrap());
    }
    // A note citing a person, saved again and again: its chips resolve from the people already
    // read, the save does not read every name again (#1147; about 29 ms each before).
    use khairan_core::core::MemoInput;
    let seen = people("ines").into_iter().next().unwrap();
    let person = LinkRef { kind: LinkKind::Person, target: seen.target.clone() };
    let cite = |more: &str| format!("[{}](steno:person/{}){more}", seen.title, seen.target);
    let memo = core.create_memo(MemoInput { body: Some(cite("")), ..Default::default() }).unwrap();
    timed("resolve_links of a person, people read again", 200, || core.resolve_links(std::slice::from_ref(&person)).unwrap());
    let mut i = 0;
    let resolved = best_of("note autosave, then resolve_links of a person", 5, 5, || {
        i += 1;
        let body = cite(&format!(" retouche {i}"));
        core.update_memo(memo.id, MemoInput { body: Some(body), ..Default::default() }).unwrap();
        core.resolve_links(std::slice::from_ref(&person)).unwrap()
    });
    assert_eq!(resolved[0].title.as_deref(), Some(seen.title.as_str()));
    // A sentence of a meeting (no action of its speaker) leaves them read too.
    let mut s = 0;
    best_of("a sentence said, then resolve_links of a person", 5, 5, || {
        s += 1;
        core.db()
            .insert_segment(&NewSegment {
                meeting_id: "p4999".into(),
                ts: "2026-03-12T10:01:00+01:00".into(),
                t0: Some(f64::from(s)),
                t1: Some(f64::from(s) + 1.0),
                channel: "them".into(),
                speaker: "Eux".into(),
                text: format!("Phrase {s}."),
                private: false,
                is_echo: false,
            })
            .unwrap();
        core.resolve_links(std::slice::from_ref(&person)).unwrap()
    });
    // A name added since is found at once.
    core.set_participants("p0000", &[Participant { name: "Ophélie Zébulon".into(), email: None, source: "calendar".into() }]).unwrap();
    let found = timed("@ « zébu », after a change", 200, || people("zébu"));
    assert_eq!(found.iter().map(|t| t.title.as_str()).collect::<Vec<_>>(), ["Ophélie Zébulon"]);
}

// ------------------------------------------------------------------ old targets in `[[` and `@` (#1155)

/// `[[` and `@` filter every meeting, extract, action and decision by the query in the database,
/// then keep the best of each kind: the oldest of 10,000 meetings is found as fast as the newest.
#[test]
#[ignore]
fn old_targets_among_10000_meetings() {
    use khairan_core::model::{LinkKind, NewAction};
    let dir = tempfile::tempdir().unwrap();
    let core = khairan_core::core::Core::new(Db::open(&dir.path().join("perf.db")).unwrap(), Default::default()).unwrap();
    let t = Instant::now();
    for m in 0..10_000 {
        let id = format!("m{m:05}");
        let title = if m == 0 { "Bail du dépôt".to_string() } else { format!("Point budget {m}") };
        core.db()
            .insert_meeting(&Meeting {
                id: id.clone(),
                title: Some(title),
                title_source: None,
                started_at: format!("20{:02}-{:02}-{:02}T10:00:00+01:00", 10 + m / 400, 1 + m % 12, 1 + m % 28),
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
        let said = if m == 0 { "Le propriétaire veut renégocier le loyer.".to_string() } else { format!("On relit le budget {m}.") };
        let s = core
            .db()
            .insert_segment(&NewSegment {
                meeting_id: id.clone(),
                ts: "2026-03-12T10:01:00+01:00".into(),
                t0: Some(60.0),
                t1: Some(64.0),
                channel: "them".into(),
                speaker: "Eux-1".into(),
                text: said,
                private: false,
                is_echo: false,
            })
            .unwrap();
        let word = if m == 0 { "bail" } else { "budget" };
        core.create_extract(&id, &[s.id], None, Some(&format!("Le {word} {m}"))).unwrap();
        core.create_extract(&id, &[s.id], None, None).unwrap();
        let actions: Vec<NewAction> =
            (0..3).map(|i| NewAction { owner: None, text: format!("Relire le {word} {m}-{i}"), due: None }).collect();
        let decisions = [format!("Valider le {word} {m}"), format!("Geler le {word} {m}")];
        core.db().replace_decisions_actions(&id, &decisions, &actions).unwrap();
    }
    eprintln!("fill: {:?} (10,000 meetings, 20,000 extracts, 30,000 actions, 20,000 decisions)", t.elapsed());
    let kinds = [LinkKind::Meeting, LinkKind::Extract, LinkKind::Action, LinkKind::Decision];
    for (q, oldest) in [("", false), ("bail", true), ("baill", true), ("renegocier", true), ("budjet 9999", false), ("zz", false)] {
        // About 45 ms with nothing typed and 55 ms with a word on a recent Mac; a CI runner is about
        // four times slower (its fill above takes about 20 s, against 4 s). The budget catches a
        // regression of an order of magnitude (reading every extract's sentences, say), not noise.
        let found =
            best_of(&format!("[[ « {q} », 10,000 meetings"), 400, 3, || core.find_link_targets(q, Some(&kinds), None, None).unwrap());
        let of_oldest =
            |t: &khairan_core::model::LinkTarget| t.target.starts_with("m00000") || t.meeting.as_deref() == Some("Bail du dépôt");
        assert_eq!(found.iter().any(of_oldest), oldest, "{q}");
        assert_eq!(found.is_empty(), q == "zz", "{q}");
    }
}

// ------------------------------------------------------------------ 50,000 notes (#1147)

/// 50,000 notes of about 600 bytes (20 % untitled, 30 % in 3 projects), each citing nine earlier
/// notes and a project: about 500,000 references. The last 5,000 are confidential, and cited by
/// none (a citer would be confidential too). Written straight into the database by another
/// connection, as an older version left them (no reference indexed, no first line, markers
/// removed), so that [`Db::open`] runs the one-time reindex on them. Returns the database's path.
fn write_50k_unindexed_notes(dir: &std::path::Path) -> std::path::PathBuf {
    let path = dir.join("perf.db");
    drop(Db::open(&path).unwrap());
    let mut c = rusqlite::Connection::open(&path).unwrap();
    let t = c.transaction().unwrap();
    for name in ["Cygne", "Hublot", "Brindille"] {
        t.execute(
            "INSERT INTO projects (name, created_at, updated_at) VALUES (?1, '2026-01-05T09:00:00Z', '2026-01-05T09:00:00Z')",
            [name],
        )
        .unwrap();
    }
    let projects: Vec<i64> =
        t.prepare("SELECT id FROM projects ORDER BY id").unwrap().query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
    let mut rng = Rng(23);
    {
        let mut memo =
            t.prepare("INSERT INTO memos (title, project_id, confidential, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?4)").unwrap();
        let mut body = t.prepare("INSERT INTO memo_bodies (memo_id, body, search_body) VALUES (?1, ?2, '')").unwrap();
        for n in 0..50_000usize {
            let title = if n % 5 == 0 { String::new() } else { format!("Note {n} {}", NOTE_WORDS[n % NOTE_WORDS.len()]) };
            let project = (n % 10 < 3).then(|| projects[n % 3]);
            let at = format!("2026-{:02}-{:02}T{:02}:{:02}:00+01:00", 1 + n / 5000, 1 + n % 28, n % 24, n % 60);
            memo.execute(rusqlite::params![title, project, n >= 45_000, at]).unwrap();
            let id = i64::try_from(n).unwrap() + 1;
            let mut text = format!("Point {n} sur la {}\n", NOTE_WORDS[rng.below(NOTE_WORDS.len())]);
            if n > 0 {
                for _ in 0..9 {
                    let to = 1 + rng.below(n.min(45_000));
                    text.push_str(&format!("Voir [Note {to}](steno:note/{to}).\n"));
                }
            }
            let p = projects[rng.below(projects.len())];
            text.push_str(&format!("Projet [P](steno:project/{p}).\n"));
            pad_with_words(&mut text, 600, &mut rng);
            body.execute(rusqlite::params![id, text]).unwrap();
        }
    }
    t.execute("DELETE FROM runtime WHERE key IN ('memo_summaries_indexed', 'memo_links_indexed', 'memo_lines_plain')", []).unwrap();
    t.commit().unwrap();
    path
}

/// 50,000 notes and about 500,000 references (#1147): the one-time reindex never keeps another
/// process waiting long, then a list page, a search, a note opened, saved with a new reference,
/// made confidential, and `[[`, each within its budget whatever the number of references.
#[test]
#[ignore]
fn fifty_thousand_notes_stay_fast() {
    use khairan_core::core::{Core, CoreOptions, MemoInput};
    use khairan_core::model::{LinkKind, MemoFilter};
    use std::sync::atomic::{AtomicBool, Ordering};
    let dir = tempfile::tempdir().unwrap();
    let t = Instant::now();
    let path = write_50k_unindexed_notes(dir.path());
    eprintln!("fill: {:?} (50,000 notes written as an older version left them)", t.elapsed());

    // Another process writes while the one-time reindex runs: none of its writes waits long.
    let reindexing = std::sync::Arc::new(AtomicBool::new(true));
    let writer = {
        let (path, reindexing) = (path.clone(), reindexing.clone());
        std::thread::spawn(move || {
            let c = rusqlite::Connection::open(&path).unwrap();
            c.pragma_update(None, "busy_timeout", 5000).unwrap();
            let (mut longest, mut writes, mut refused) = (std::time::Duration::ZERO, 0, 0);
            while reindexing.load(Ordering::Relaxed) {
                let t = Instant::now();
                let written = c.execute(
                    "INSERT INTO runtime (key, value, updated_at) VALUES ('perf_other_process', ?1, '2026-01-05T09:00:00Z') \
                     ON CONFLICT(key) DO UPDATE SET value=excluded.value",
                    [writes.to_string()],
                );
                longest = longest.max(t.elapsed());
                writes += 1;
                // « database is locked » once its `busy_timeout` is over.
                refused += usize::from(written.is_err());
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            (longest, writes, refused)
        })
    };
    let db = timed("Db::open with the one-time reindex of 50,000 notes", 60_000, || Db::open(&path).unwrap());
    reindexing.store(false, Ordering::Relaxed);
    let (longest, writes, refused) = writer.join().unwrap();
    eprintln!("  another process wrote {writes} times meanwhile ({refused} refused), its longest wait {longest:?}");
    assert_eq!(refused, 0, "another process could not write during the reindex");
    assert!(longest.as_millis() < 1500, "another process waited {longest:?} for the reindex");
    let core = Core::new(db, CoreOptions::default()).unwrap();
    let links: i64 = {
        let c = rusqlite::Connection::open(&path).unwrap();
        c.query_row("SELECT count(*) FROM memo_links", [], |r| r.get(0)).unwrap()
    };
    eprintln!("  {links} references indexed");
    assert!(links > 450_000, "{links}");

    let page = best_of("list_memo_summaries limit 50, 50,000 notes", 10, 3, || {
        core.list_memo_summaries(&MemoFilter { limit: Some(50), ..Default::default() }).unwrap()
    });
    assert_eq!(page.memos.len(), 50);
    for (q, budget) in [("recette budget", 250), ("point 42424", 100)] {
        let page = best_of(&format!("ranked search « {q} », 50,000 notes"), budget, 3, || {
            core.list_memo_summaries(&MemoFilter { query: Some(q.into()), ranked: true, ..Default::default() }).unwrap()
        });
        assert!(!page.memos.is_empty(), "{q}");
        let hits = best_of(&format!("global search « {q} », 50,000 notes"), budget, 3, || core.db().search(q, 100).unwrap());
        assert!(!hits.is_empty(), "{q}");
    }
    for q in ["", "note 4242", "budjet"] {
        let found = best_of(&format!("[[ « {q} », 50,000 notes"), 100, 3, || {
            core.find_link_targets(q, Some(&[LinkKind::Note]), None, None).unwrap()
        });
        assert!(!found.is_empty(), "{q}");
    }
    let note = best_of("open a note, 50,000 notes", 5, 3, || core.memo(25_000).unwrap());
    // Each save adds a reference the note did not have: the spread runs (it read every reference
    // before #1147, whatever the change).
    let mut i = 0;
    best_of("save adding a reference, 50,000 notes", 5, 5, || {
        i += 1;
        let body = format!("{}\nVoir aussi [Note {i}](steno:note/{i}).\n", note.body);
        core.update_memo(25_000, MemoInput { body: Some(body), ..Default::default() }).unwrap()
    });
    // Recent public notes have few citers: each made confidential flags them, and their citers.
    let mut id = 45_000;
    best_of("a note made confidential, 50,000 notes", 5, 5, || {
        id -= 1;
        core.update_memo(id, MemoInput { confidential: Some(true), ..Default::default() }).unwrap()
    });
    note_boxes_of_fifty_thousand_notes(&core, &path);
}

/// The checkboxes of notes (#1324) among the same 50,000 notes, with one note of 4 MiB and one of
/// 20,000 boxes, written straight into the database (the core refuses a note over 1 MiB).
fn note_boxes_of_fifty_thousand_notes(core: &khairan_core::core::Core, path: &std::path::Path) {
    use khairan_core::model::{NoteBoxFilter, NoteBoxStatus};
    let c = rusqlite::Connection::open(path).unwrap();
    let insert = |title: &str, body: &str| {
        c.execute("INSERT INTO memos (title, created_at, updated_at) VALUES (?1, '2020-01-05T09:00:00Z', '2020-01-05T09:00:00Z')", [title])
            .unwrap();
        c.execute(
            "INSERT INTO memo_bodies (memo_id, body, search_body) VALUES (?1, ?2, '')",
            rusqlite::params![c.last_insert_rowid(), body],
        )
        .unwrap();
    };
    let mut rng = Rng(5);
    let mut huge = String::new();
    for n in 0..40 {
        huge.push_str(&format!("- [ ] point {n}\n"));
        let size = huge.len() + 100_000;
        pad_with_words(&mut huge, size, &mut rng);
        huge.push('\n');
    }
    insert("Très grand cahier", &huge);
    insert("Liste", &(0..20_000).map(|n| format!("- [ ] case **{n}** à faire\n")).collect::<String>());

    let open = NoteBoxFilter { status: Some(NoteBoxStatus::Open), ..Default::default() };
    let first_page = |what: &str, filter: &NoteBoxFilter| best_of(what, 150, 3, || core.list_note_boxes(filter).unwrap());
    // The two only notes with boxes are the oldest: every body is walked, confidential ones too.
    let page = first_page("note boxes, two old notes among 50,000, to do", &open);
    assert_eq!(page.notes.len(), 2);
    assert!(!page.confidential_left_out);
    first_page("note boxes, two old notes among 50,000, all", &NoteBoxFilter::default());
    // The same two notes on the first page.
    c.execute("UPDATE memos SET updated_at='2030-01-05T09:00:00Z' WHERE updated_at='2020-01-05T09:00:00Z'", []).unwrap();
    first_page("note boxes, two recent notes among 50,000, to do", &open);
    // One public note in ten holds boxes: a full page of notes.
    c.execute("UPDATE memo_bodies SET body = body || char(10) || '- [ ] à faire' WHERE memo_id <= 45000 AND memo_id % 10 = 0", []).unwrap();
    let page = first_page("note boxes, one note in ten, first page", &open);
    assert_eq!(page.notes.len(), 20);
    let next = NoteBoxFilter { after: page.next.clone(), ..open.clone() };
    assert!(page.next.is_some());
    first_page("note boxes, one note in ten, next page", &next);
    let (id, revision) = (page.notes[0].id, page.notes[0].revision);
    let mut done = false;
    let mut revision = revision;
    best_of("tick a box of the note of 4 MiB or of 20,000 boxes", 1_000, 2, || {
        done = !done;
        let line = &page.notes[0].boxes[0];
        revision = core.tick_note_box(id, revision, line.line, &line.text, done, None).unwrap().revision;
    });
}

/// Note folders (#1221) with 50,000 notes and about 500,000 references: the tree with its counts,
/// a folder's page (its sub-folders included), a note moved, a folder of 5,000 notes reordered,
/// nested elsewhere, moved to another project, then to a confidential one (its notes made
/// confidential, and what cites them), and deleted to the trash.
#[test]
#[ignore]
fn note_folders_with_fifty_thousand_notes() {
    use khairan_core::core::{Core, CoreOptions};
    use khairan_core::model::{MemoFilter, ProjectSettings};
    let dir = tempfile::tempdir().unwrap();
    let path = write_50k_unindexed_notes(dir.path());
    let core = Core::new(Db::open(&path).unwrap(), CoreOptions::default()).unwrap();
    let (cygne, hublot) = (1, 2);
    // A confidential project no note cites (one they cite would make them all confidential).
    let phare = core.create_project("Phare").unwrap().project.id;
    core.set_project_settings(phare, &ProjectSettings { confidential: true, ..Default::default() }).unwrap();

    // 200 folders out of any project, 20 with 10 sub-folders each; « Archives » and its sub-folders
    // hold 5,000 public notes, the other ones 25,000; « Suivi » in Cygne, 1,000 of its notes.
    let t = Instant::now();
    let mut leaves = Vec::new();
    let mut archives = 0;
    for top in 0..20 {
        let name = if top == 0 { "Archives".to_owned() } else { format!("Classeur {top}") };
        let id = core.create_memo_folder(&name, None, None).unwrap().id;
        if top == 0 {
            archives = id;
        }
        for sub in 0..10 {
            leaves.push(core.create_memo_folder(&format!("Intercalaire {sub}"), Some(id), None).unwrap().id);
        }
    }
    let suivi = core.create_memo_folder("Suivi", None, Some(cygne)).unwrap().id;
    {
        // The notes are filed straight in the database: the fill is not what is measured.
        let mut c = rusqlite::Connection::open(&path).unwrap();
        let tx = c.transaction().unwrap();
        let loose: Vec<i64> = tx
            // The most recent first: as in `fifty_thousand_notes_stay_fast`, a recent note has few
            // citers (references point to older notes), and « Archives » gets the 5,000 most recent.
            .prepare("SELECT id FROM memos WHERE project_id IS NULL AND confidential = 0 ORDER BY id DESC LIMIT 30000")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        assert_eq!(loose.len(), 30_000);
        let mut set = tx.prepare("UPDATE memos SET folder_id=?2 WHERE id=?1").unwrap();
        for (i, id) in loose.iter().enumerate() {
            let leaf = if i < 5_000 { leaves[i / 500] } else { leaves[10 + (i - 5_000) % 190] };
            set.execute([*id, leaf]).unwrap();
        }
        tx.execute(
            &format!("UPDATE memos SET folder_id={suivi} WHERE id IN (SELECT id FROM memos WHERE project_id={cygne} LIMIT 1000)"),
            [],
        )
        .unwrap();
        drop(set);
        tx.commit().unwrap();
    }
    eprintln!("fill: {:?} (201 folders, 31,000 notes filed)", t.elapsed());

    let tree = best_of("list_memo_folders, 201 folders, 50,000 notes", 60, 3, || core.memo_folder_tree().unwrap());
    let total = |tree: &khairan_core::model::MemoFolderTree, id: i64| tree.folders.iter().find(|f| f.id == id).unwrap().total;
    assert_eq!(total(&tree, archives), 5_000);
    let page = best_of("a folder's page with its sub-folders, 5,000 of 50,000 notes", 30, 3, || {
        core.list_memo_summaries(&MemoFilter { folder_id: Some(archives), limit: Some(50), ..Default::default() }).unwrap()
    });
    assert_eq!((page.memos.len(), page.total), (50, 5_000));
    let note = page.memos[0].id;
    let mut to = 0;
    best_of("a note moved to another folder, 50,000 notes", 5, 5, || {
        to += 1;
        core.move_memo(note, Some(leaves[to]), None).unwrap()
    });
    best_of("a folder of 5,000 notes reordered among its siblings", 10, 3, || {
        core.move_memo_folder(archives, None, None, Some(0)).unwrap()
    });
    timed("a folder of 5,000 notes nested in another folder", 10, || {
        core.move_memo_folder(archives, Some(leaves[199]), None, None).unwrap()
    });
    timed("a folder of 5,000 notes moved to another project", 250, || core.move_memo_folder(archives, None, Some(hublot), None).unwrap());
    let secret = || -> i64 {
        let c = rusqlite::Connection::open(&path).unwrap();
        c.query_row("SELECT count(*) FROM memos WHERE confidential = 1", [], |r| r.get(0)).unwrap()
    };
    let before = secret();
    let moved = timed("a folder of 5,000 notes moved to a confidential project", 1_000, || {
        core.move_memo_folder(archives, None, Some(phare), None).unwrap()
    });
    eprintln!("  {} notes made confidential, its own and those citing them", secret() - before);
    assert_eq!((moved.project_id, moved.total), (Some(phare), 5_000));
    assert!(
        core.list_memo_summaries(&MemoFilter { folder_id: Some(archives), ..Default::default() })
            .unwrap()
            .memos
            .iter()
            .all(|m| m.confidential)
    );
    let trashed = timed("a folder of 5,000 notes deleted to the trash", 250, || core.delete_memo_folder(archives).unwrap());
    assert_eq!(trashed, 5_000);
    best_of("list_memo_folders after the deletion", 60, 3, || core.memo_folder_tree().unwrap());
}

// ------------------------------------------------------------------ « Cité dans » (#1094)

/// « Cité dans » reads a page of citing notes from the `(kind, target)` index, and only the bodies
/// of that page, around their reference, in the database: a project cited by 5,000 notes of 4 KB
/// and 20 of 1 MiB (the most recent, cited at their end), a meeting whose 1,000 actions are each
/// cited, and a person cited under three merged spellings.
#[test]
#[ignore]
fn backlinks_of_a_project_a_meeting_and_a_person() {
    use khairan_core::core::{Core, MemoInput};
    use khairan_core::model::{LinkKind, LinkRef, NewAction};
    let dir = tempfile::tempdir().unwrap();
    let core = Core::new(Db::open(&dir.path().join("perf.db")).unwrap(), Default::default()).unwrap();
    let project = core.create_project("Cygne").unwrap().project.id;
    let meeting = "2026-03-12-1000-point-budget";
    core.db()
        .insert_meeting(&Meeting {
            id: meeting.into(),
            title: Some("Point budget".into()),
            title_source: None,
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
    let spellings = ["Inès Garnier", "Inès G", "I Garnier"];
    let mut actions: Vec<NewAction> = (0..1000).map(|i| NewAction { owner: None, text: format!("Relire le lot {i}"), due: None }).collect();
    actions.extend(spellings.iter().map(|s| NewAction { owner: Some((*s).into()), text: "Prévenir".into(), due: None }));
    core.db().replace_decisions_actions(meeting, &[], &actions).unwrap();
    let action_ids: Vec<i64> = core.db().actions(meeting).unwrap().iter().map(|a| a.id).collect();
    core.merge_people("ines garnier", "ines g").unwrap();
    core.merge_people("ines garnier", "i garnier").unwrap();

    let t = Instant::now();
    let mut rng = Rng(7);
    let create = |body: String| core.create_memo(MemoInput { body: Some(body), ..Default::default() }).unwrap().id;
    for n in 0..5000usize {
        let person = spellings[n % 3];
        let mut body = format!(
            "Point {n} : [Cygne](steno:project/{project}), [lot](steno:action/{meeting}/{}) et [{person}](steno:person/{}).\n",
            action_ids[n % 1000],
            person.replace(' ', "%20").replace('è', "%C3%A8"),
        );
        pad_with_words(&mut body, 4_000, &mut rng);
        create(body);
    }
    for _ in 0..20 {
        let mut body = String::new();
        pad_with_words(&mut body, 1_040_000, &mut rng);
        body.push_str(&format!("Enfin, voir [Cygne](steno:project/{project}).\n"));
        create(body);
    }
    eprintln!("fill: {:?} (5,000 notes of 4 KB, 20 of 1 MiB)", t.elapsed());

    let list = |kind: LinkKind, target: &str| core.list_backlinks(&LinkRef { kind, target: target.into() }, None, None).unwrap();
    // About 80 ms on a recent Mac (20 bodies of 1 MiB searched by `instr`, about 4 ms each); a CI
    // runner is about four times slower. The budget catches reading every citing body (5,020 of
    // them), not noise.
    let page = best_of("« Cité dans » of a project, first page (20 notes of 1 MiB)", 1_000, 3, || {
        list(LinkKind::Project, &project.to_string())
    });
    assert_eq!((page.total, page.backlinks.len()), (5020, 20));
    assert!(page.backlinks.iter().all(|b| b.snippet == "Enfin, voir Cygne."), "{:?}", page.backlinks[0].snippet);
    let next = page.next.clone();
    let second = best_of("« Cité dans » of a project, second page (4 KB notes)", 300, 3, || {
        core.list_backlinks(&LinkRef { kind: LinkKind::Project, target: project.to_string() }, Some(100), next.as_ref()).unwrap()
    });
    assert_eq!(second.backlinks.len(), 100);
    let page = best_of("« Cité dans » of a meeting with 1,000 cited actions", 300, 3, || list(LinkKind::Meeting, meeting));
    assert_eq!(page.total, 5000);
    let page = best_of("« Cité dans » of a person under three merged spellings", 300, 3, || list(LinkKind::Person, "ines garnier"));
    assert_eq!(page.total, 5000);
}

// ------------------------------------------------------------------ Notes import into a folder (#1243)

/// 5,000 notes (the most an import reads) in 500 sub-folders of a vault, imported into a folder 20
/// levels deep: about as fast as into a project's root. A folder of the import is looked up once,
/// never once per note, whatever the depth of the destination.
#[test]
#[ignore]
fn five_thousand_notes_imported_into_a_deep_folder() {
    use khairan_core::core::{Core, CoreOptions};
    use khairan_core::memo_import::MemoImportRequest;
    let write_vault = |root: &std::path::Path| {
        for n in 0..5_000usize {
            let dir = root.join(format!("Classeur {}", n / 500)).join(format!("Intercalaire {}", n / 10 % 50));
            std::fs::create_dir_all(&dir).unwrap();
            let body = format!("# Note {n}\nPoint {n} sur la {}.\nVoir [[Note {}]].\n", NOTE_WORDS[n % NOTE_WORDS.len()], n / 2);
            std::fs::write(dir.join(format!("Note {n}.md")), body).unwrap();
        }
    };
    let import = |what: &str, deep: bool| {
        let core = Core::new(Db::open_in_memory().unwrap(), CoreOptions::default()).unwrap();
        let cygne = core.create_project("Cygne").unwrap().project.id;
        let mut folder = None;
        if deep {
            folder = Some(core.create_memo_folder("Niveau 1", None, Some(cygne)).unwrap().id);
            for level in 2..=20 {
                folder = Some(core.create_memo_folder(&format!("Niveau {level}"), folder, None).unwrap().id);
            }
        }
        let vault = tempfile::tempdir().unwrap();
        write_vault(vault.path());
        let request = MemoImportRequest {
            path: vault.path().to_str().unwrap().into(),
            project_id: Some(cygne),
            folder_id: folder,
            ..Default::default()
        };
        let t = Instant::now();
        let outcome = core.import_memos(&request).unwrap();
        let took = t.elapsed();
        eprintln!("{what}: {took:?}");
        assert_eq!(outcome.created.len(), 5_000);
        assert_eq!(outcome.links_converted, 5_000);
        let tree = core.memo_folder_tree().unwrap();
        assert_eq!(tree.folders.len(), if deep { 20 } else { 0 } + 10 + 500);
        took
    };
    let root = import("5,000 notes in 500 sub-folders into a project's root", false);
    let deep = import("5,000 notes in 500 sub-folders into a folder 20 levels deep", true);
    // Folders made below a deep one cost a walk up of its parents each (510 of them): never more
    // than a fraction of the import itself.
    assert!(deep.as_millis() < root.as_millis() * 3 / 2 + 200, "into a deep folder {deep:?}, into a root {root:?}");
}

// ------------------------------------------------------------------ Linked note folders (#1245)

/// A project of 10,000 notes in 100 folders linked to a folder on disk: while Khairan runs, the
/// folder is polled every 5 s for the changes made there. A poll that finds nothing changed reads
/// only names and stats (no file opened): under 150 ms, so polling stays under 3 % of one core. An
/// edit is then applied by one pass over that file alone.
#[test]
#[ignore]
fn polling_ten_thousand_linked_files() {
    use khairan_core::core::{Core, CoreOptions, MemoInput};
    let dir = tempfile::tempdir().unwrap();
    let core = Core::new(Db::open(&dir.path().join("perf.db")).unwrap(), CoreOptions::default()).unwrap();
    let cygne = core.create_project("Cygne").unwrap().project.id;
    let folders: Vec<i64> = (0..100).map(|f| core.create_memo_folder(&format!("Classeur {f}"), None, Some(cygne)).unwrap().id).collect();
    let t = Instant::now();
    for n in 0..10_000usize {
        let body = format!("Point {n} sur la {}.\n", NOTE_WORDS[n % NOTE_WORDS.len()]);
        let input = MemoInput { title: Some(format!("Note {n}")), body: Some(body), project_id: Some(Some(cygne)), ..Default::default() };
        let id = core.create_memo(input).unwrap().id;
        core.move_memo(id, Some(folders[n / 100]), Some(cygne)).unwrap();
    }
    eprintln!("fill: {:?} (10,000 notes in 100 folders)", t.elapsed());
    let vault = std::fs::canonicalize(dir.path()).unwrap().join("Coffre");
    std::fs::create_dir_all(&vault).unwrap();
    let link = core.link_memo_folder(vault.to_str().unwrap(), Some(cygne), None).unwrap();
    let t = Instant::now();
    core.sync_memo_folder_now(link.id).unwrap();
    eprintln!("first pass: {:?} (10,000 files written)", t.elapsed());
    assert_eq!(core.list_memo_sync_links().unwrap()[0].files, 10_000);

    // The first poll after a pass reads once what the link's rows hold of its files.
    timed("first poll of 10,000 linked files (index read from the database)", 500, || assert_eq!(core.poll_memo_sync_now(), 0));
    best_of("poll of 10,000 linked files, nothing changed", 150, 5, || assert_eq!(core.poll_memo_sync_now(), 0));

    // An edit, old enough to have settled by the next poll: one pass over that file.
    let edited = vault.join("Classeur 42").join("Note 4242.md");
    let text = std::fs::read_to_string(&edited).unwrap().replace("Point 4242", "Point 4242, revu dans l'éditeur");
    std::fs::write(&edited, text).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(1_100));
    timed("poll of 10,000 linked files, one edit applied", 1_500, || assert_eq!(core.poll_memo_sync_now(), 1));
    // The sync's own writes are not changes made on disk.
    best_of("poll of 10,000 linked files after the edit", 500, 2, || assert_eq!(core.poll_memo_sync_now(), 0));
}

/// A folder of 10,000 Markdown files of about 4 KB in 50 sub-folders, written by another tool
/// (no `khairan_id`; a third with an Obsidian front matter), linked to project « Cygne »:
/// - linking it imports every file and writes each one's id back into it: about 5.5 s on an
///   M-series Mac (it took 79 s when each id written back was flushed to the drive on its own,
///   `F_FULLFSYNC`, about 5 ms each; now one flush per batch of 500);
/// - then a full pass with nothing changed, an idle poll, an edit made on disk, a save made in
///   Khairan (only that note's file rewritten), and the notes budgets (#1111) with the link there.
#[test]
#[ignore]
fn ten_thousand_linked_files_stay_fast() {
    if run_in_child("ten_thousand_linked_files_stay_fast") {
        return;
    }
    use khairan_core::core::{Core, CoreOptions, MemoInput};
    use khairan_core::model::MemoFilter;
    let dir = tempfile::tempdir().unwrap();
    let core = Core::new(Db::open(&dir.path().join("perf.db")).unwrap(), CoreOptions::default()).unwrap();
    let cygne = core.create_project("Cygne").unwrap().project.id;
    let vault = std::fs::canonicalize(dir.path()).unwrap().join("Coffre");
    let mut rng = Rng(23);
    let t = Instant::now();
    for n in 0..10_000usize {
        let sub = vault.join(format!("Carnet {}", n % 50));
        std::fs::create_dir_all(&sub).unwrap();
        let mut text = if n % 3 == 0 { format!("---\ntags: [recette, lot-{}]\naliases: [Point {n}]\n---\n", n % 7) } else { String::new() };
        text.push_str(&format!("Point {n} sur la {}\n", NOTE_WORDS[rng.below(NOTE_WORDS.len())]));
        // Half of the notes name two others, one of them always the same.
        if n % 2 == 0 {
            text.push_str(&format!("Voir [[Note {}]] et [[Carnet 1/Note 1|la première]].\n", (n + 501) % 10_000));
        }
        // One in five shows an image of its own, by its name alone (Obsidian) or by its path.
        if n % 5 == 0 {
            let image = [b"\x89PNG\r\n\x1a\n".as_slice(), format!("plan {n}").repeat(2_000).as_bytes()].concat();
            std::fs::create_dir_all(vault.join("Images")).unwrap();
            std::fs::write(vault.join("Images").join(format!("plan {n}.png")), image).unwrap();
            text.push_str(&if n % 10 == 0 { format!("![[plan {n}.png]]\n") } else { format!("![Le plan](../Images/plan%20{n}.png)\n") });
        }
        pad_with_words(&mut text, 4_000, &mut rng);
        std::fs::write(sub.join(format!("Note {n}.md")), text).unwrap();
    }
    eprintln!("fill: {:?} (10,000 files of 4 KB in 50 folders, 2,000 images)", t.elapsed());

    let link = core.link_memo_folder(vault.to_str().unwrap(), Some(cygne), None).unwrap();
    // About 5.5 s alone, up to about 15 s when run beside the other perf tests: 30 s still fails
    // the 79 s of one flush per file.
    timed("linking a folder of 10,000 files (imported, ids written back)", 30_000, || core.sync_memo_folder_now(link.id).unwrap());
    assert_eq!(core.list_memo_sync_links().unwrap()[0].files, 10_000);
    for n in [0, 4_241, 9_999] {
        let text = std::fs::read_to_string(vault.join(format!("Carnet {}", n % 50)).join(format!("Note {n}.md"))).unwrap();
        assert!(text.starts_with("---\nkhairan_id: "), "Note {n}: {}", &text[..80]);
        assert_eq!(text.contains("aliases: [Point"), n % 3 == 0, "Note {n}: the other tool's keys are kept");
    }

    // The images, 200 a pass, a note saved meanwhile being written between two of them. About 7 ms
    // each on macOS, nearly all of it the flush of the stored copy to the drive.
    timed("the other images of 10,000 linked files, taken by the next polls", 60_000, || while core.poll_memo_sync_now() > 0 {});
    assert_eq!(core.memo_files_usage().unwrap().files, 2_000);

    best_of("full pass of 10,000 linked files, nothing changed", 300, 3, || core.sync_memo_folder_now(link.id).unwrap());
    timed("first poll of 10,000 linked files (index read from the database)", 500, || assert_eq!(core.poll_memo_sync_now(), 0));
    best_of("poll of 10,000 linked files, nothing changed", 150, 3, || assert_eq!(core.poll_memo_sync_now(), 0));

    // An edit made on disk, old enough to have settled by the next poll: one pass over that file.
    let edited = vault.join("Carnet 42").join("Note 4242.md");
    let text = std::fs::read_to_string(&edited).unwrap().replace("Point 4242 ", "Point 4242 revu dans l'éditeur ");
    std::fs::write(&edited, text).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(1_100));
    timed("poll of 10,000 linked files, one edit applied", 1_500, || assert_eq!(core.poll_memo_sync_now(), 1));
    let note_titled = |title: &str| -> i64 {
        let found = core.list_memo_summaries(&MemoFilter { query: Some(title.into()), ranked: true, ..Default::default() }).unwrap();
        found.memos.iter().find(|m| m.title == title).unwrap().id
    };
    let note = note_titled("Note 4242");
    assert!(core.memo(note).unwrap().body.contains("revu dans l'éditeur"));
    // An image changed on disk: that file only is read.
    let shown = note_titled("Note 4245");
    let had = core.list_memo_files(shown).unwrap();
    assert_eq!((had.len(), had[0].embeds.len()), (1, 1));
    std::fs::write(vault.join("Images/plan 4245.png"), b"\x89PNG\r\n\x1a\nautre").unwrap();
    std::thread::sleep(std::time::Duration::from_millis(1_100));
    timed("poll of 10,000 linked files, one image changed", 1_500, || assert_eq!(core.poll_memo_sync_now(), 1));
    assert_ne!(core.list_memo_files(shown).unwrap()[0].id, had[0].id);

    // Its wikilinks: what 500 names mean, asked once per note shown, and « Cité dans » of a note
    // 5,000 others name. The link's paths are read and compared, never a file nor a body.
    let names: Vec<String> = (0..500).map(|n| format!("Note {}", n * 20)).collect();
    let meant = best_of("resolve_wikilinks, 500 names among 10,000 linked files", 40, 3, || core.resolve_wikilinks(note, &names).unwrap());
    assert!(meant.iter().all(Option::is_some));
    // The `[[` menu, asked while a name is typed: the notes found, and the name each is linked by.
    let menu = best_of("[[ menu among 10,000 linked files", 100, 3, || {
        core.find_link_targets_for(Some(note), "note 42", Some(&[khairan_core::model::LinkKind::Note]), None, Some(21)).unwrap()
    });
    assert!(menu.len() == 21 && menu.iter().all(|t| t.wikilink.is_some()), "{menu:?}");
    let first = core.resolve_wikilinks(note, &["Carnet 1/Note 1".into()]).unwrap().remove(0).unwrap();
    let first = khairan_core::model::LinkRef { kind: first.kind, target: first.target };
    let page = best_of("« Cité dans » of a note 5,000 linked files name", 100, 3, || core.list_backlinks(&first, None, None).unwrap());
    assert_eq!((page.total, page.backlinks.len()), (5_000, 20));

    // Renaming that note: its pass finds the 5,000 notes that name it (`memo_sync::renames`), then
    // the user is asked, and their 5,000 texts are written.
    let named: i64 = first.target.parse().unwrap();
    core.update_memo(named, MemoInput { title: Some("Point renommé".into()), ..Default::default() }).unwrap();
    timed("the pass of a rename, 5,000 notes naming the note", 500, || core.sync_memo_notes_now(link.id, &[named]).unwrap());
    let mut renamed = Instant::now();
    timed("renamed note settled: the user is asked about 5,000 notes", 500, || core.settle_renames_now());
    assert_eq!(core.list_memo_sync_links().unwrap()[0].pending_wikilinks.as_ref().map(|p| p.notes), Some(5_000));
    best_within(
        "5,000 notes changed to the new name",
        8_000,
        3,
        |run| {
            // Again: the files are written first, then the note is renamed once more. Not within 15 s of the last
            // time (`RENAME_SETTLED`): a title is saved while it is typed, and no link follows a name it went through.
            if run > 0 {
                core.sync_memo_folder_now(link.id).unwrap();
                std::thread::sleep(std::time::Duration::from_secs(16).saturating_sub(renamed.elapsed()));
                let title = Some(format!("Point renommé {run}"));
                core.update_memo(named, MemoInput { title, ..Default::default() }).unwrap();
                core.sync_memo_notes_now(link.id, &[named]).unwrap();
                renamed = Instant::now();
                core.settle_renames_now();
                assert_eq!(core.list_memo_sync_links().unwrap()[0].pending_wikilinks.as_ref().map(|p| p.notes), Some(5_000));
            }
        },
        || {
            core.update_renamed_wikilinks(link.id, true).unwrap();
        },
    );
    let page = core.list_backlinks(&first, None, None).unwrap();
    assert_eq!(page.total, 5_000, "they still name it");
    best_of("nothing renamed to settle", 5, 3, || core.settle_renames_now());

    // A save made in Khairan: its pass rewrites that note's file only.
    let mtimes = || -> Vec<(std::path::PathBuf, std::time::SystemTime)> {
        let mut out = Vec::new();
        for d in std::fs::read_dir(&vault).unwrap() {
            let d = d.unwrap().path();
            if !d.is_dir() || d.file_name().unwrap().to_str().unwrap().starts_with('.') {
                continue;
            }
            for f in std::fs::read_dir(&d).unwrap() {
                let f = f.unwrap();
                out.push((f.path(), f.metadata().unwrap().modified().unwrap()));
            }
        }
        out.sort();
        out
    };
    let saved = note_titled("Note 777");
    let before = mtimes();
    // A save's pass looks at what the saved notes need only (#1386): their rows, their files and the
    // names in their folders, no walk. The file it rewrites holds the user's text, so it is flushed to
    // the drive before it replaces the old one (5–15 ms on macOS): most of the 12 ms or so here, in
    // the background, 2 s after the last keystroke, with no connection held while it writes.
    best_within(
        "a save's pass: one note written to its file",
        100,
        3,
        |run| {
            std::thread::sleep(std::time::Duration::from_millis(20));
            let body = format!("{}Retouche {run} dans Khairan.\n", core.memo(saved).unwrap().body);
            core.update_memo(saved, MemoInput { body: Some(body), ..Default::default() }).unwrap();
        },
        || core.sync_memo_notes_now(link.id, &[saved]).unwrap(),
    );
    let after = mtimes();
    assert_eq!(before.len(), after.len());
    let changed: Vec<_> = before.iter().zip(&after).filter(|(b, a)| b != a).map(|(_, a)| a.0.clone()).collect();
    assert_eq!(changed, vec![vault.join("Carnet 27").join("Note 777.md")]);
    assert!(std::fs::read_to_string(&changed[0]).unwrap().contains("dans Khairan."));
    best_of("poll of 10,000 linked files after the save", 150, 2, || assert_eq!(core.poll_memo_sync_now(), 0));

    // The notes budgets (#1111) hold with the link in place.
    for (limit, budget) in [(50, 10), (200, 30)] {
        let page = best_of(&format!("list_memo_summaries limit {limit}, 10,000 linked notes"), budget, 3, || {
            core.list_memo_summaries(&MemoFilter { limit: Some(limit), ..Default::default() }).unwrap()
        });
        assert_eq!(page.memos.len(), usize::try_from(limit).unwrap());
    }
    let page = best_of("ranked search « recette budget », 10,000 linked notes", 100, 3, || {
        core.list_memo_summaries(&MemoFilter { query: Some("recette budget".into()), ranked: true, ..Default::default() }).unwrap()
    });
    assert!(!page.memos.is_empty());
}

/// 1,000 notes written in Khairan, each with a screenshot of the same name, in a linked folder
/// (#1277): copied there once, then nothing is read again.
#[test]
#[ignore]
fn a_thousand_attachments_copied_to_a_linked_folder_stay_fast() {
    if run_in_child("a_thousand_attachments_copied_to_a_linked_folder_stay_fast") {
        return;
    }
    use khairan_core::core::{Core, CoreOptions, MemoInput};
    let dir = tempfile::tempdir().unwrap();
    let core = Core::new(Db::open(&dir.path().join("perf.db")).unwrap(), CoreOptions::default()).unwrap();
    let cygne = core.create_project("Cygne").unwrap().project.id;
    let vault = std::fs::canonicalize(dir.path()).unwrap().join("Coffre");
    std::fs::create_dir_all(&vault).unwrap();
    let shot = dir.path().join("image.png");
    let mut last = 0;
    let t = Instant::now();
    for n in 0..1_000usize {
        let title = Some(format!("Capture {n}"));
        last = core.create_memo(MemoInput { title, project_id: Some(Some(cygne)), ..Default::default() }).unwrap().id;
        std::fs::write(&shot, [b"\x89PNG\r\n\x1a\n".as_slice(), format!("capture {n}").repeat(2_000).as_bytes()].concat()).unwrap();
        let file = core.add_memo_file_path(last, shot.to_str().unwrap()).unwrap().id;
        core.update_memo(last, MemoInput { body: Some(format!("![](steno:file/{file})")), ..Default::default() }).unwrap();
    }
    eprintln!("fill: {:?} (1,000 notes with an image of about 20 KB)", t.elapsed());
    let link = core.link_memo_folder(vault.to_str().unwrap(), Some(cygne), None).unwrap();
    // About 1 s alone, most of it the copies handed to the drive.
    timed("1,000 notes and their images written to the folder", 10_000, || core.sync_memo_folder_now(link.id).unwrap());
    assert_eq!(std::fs::read_dir(vault.join("attachments")).unwrap().count(), 1_000);
    best_of("full pass of 1,000 notes with an image, nothing changed", 100, 3, || core.sync_memo_folder_now(link.id).unwrap());
    timed("first poll of 1,000 notes with an image", 100, || assert_eq!(core.poll_memo_sync_now(), 0));
    best_of("poll of 1,000 notes with an image, nothing changed", 50, 3, || assert_eq!(core.poll_memo_sync_now(), 0));
    let body = format!("{}\n\nUne retouche.", core.memo(last).unwrap().body);
    core.update_memo(last, MemoInput { body: Some(body), ..Default::default() }).unwrap();
    timed("a save's pass with 1,000 copies in the folder", 100, || core.sync_memo_notes_now(link.id, &[last]).unwrap());
}

/// A 500,000-character note typed in for an hour, saved every 5 s, with its history (#1168): a save
/// that keeps a version is not felt, the others cost what they did, the list never reads a text,
/// and a full history takes less room than a few copies of the note.
#[test]
#[ignore]
fn a_note_typed_for_an_hour_keeps_its_history() {
    use khairan_core::core::{Core, CoreOptions, MemoInput};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("perf.db");
    let core = Core::new(Db::open(&path).unwrap(), CoreOptions::default()).unwrap();
    // Made-up words, not repeated from a list: repeated ones would compress far better than a text.
    let mut seed = 11u64;
    let mut word = || {
        let mut w = String::new();
        for _ in 0..2 {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            let r = (seed >> 33) as usize;
            w.push_str(["ba", "lan", "te", "ri", "no", "quai", "mou", "sel", "vi", "phare", "du", "ché"][r % 12]);
        }
        w
    };
    let mut body = String::new();
    while body.len() < 500_000 {
        for _ in 0..11 {
            body.push_str(&word());
            body.push(' ');
        }
        body.push('\n');
    }
    let id = core.create_memo(MemoInput { title: Some("Journal".into()), body: Some(body.clone()), ..Default::default() }).unwrap().id;
    // The clock: a second connection moves the note and its versions back by the time gone by.
    let clock = rusqlite::Connection::open(&path).unwrap();
    clock.busy_timeout(std::time::Duration::from_secs(5)).unwrap();
    let pass = |secs: i64| {
        for (table, col, key) in [("memos", "created_at", "id"), ("memo_versions", "saved_at", "memo_id")] {
            let sql =
                format!("UPDATE {table} SET {col} = strftime('%Y-%m-%dT%H:%M:%SZ', unixepoch({col}) - ?2, 'unixepoch') WHERE {key}=?1");
            clock.execute(&sql, [id, secs]).unwrap();
        }
    };
    let (mut plain, mut keeping) = (Vec::new(), Vec::new());
    let mut kept = 0;
    let at = body.len() / 2;
    let at = (at..).find(|&i| body.is_char_boundary(i)).unwrap();
    for _ in 0..720 {
        pass(5);
        body.insert_str(at, "encore un mot ");
        let input = MemoInput { body: Some(body.clone()), ..Default::default() };
        let t = Instant::now();
        core.update_memo(id, input).unwrap();
        let took = t.elapsed();
        let now = core.memo_versions(id).unwrap().len();
        if now > kept {
            keeping.push(took);
        } else {
            plain.push(took);
        }
        kept = now;
    }
    plain.sort();
    keeping.sort();
    assert_eq!(kept, 6, "one every ten minutes");
    let (usual, typical, slowest) = (plain[plain.len() / 2], keeping[keeping.len() / 2], keeping[keeping.len() - 1]);
    report(format_args!(
        "a save: {usual:?} (median of {}); keeping a version: {typical:?} (median of {kept}), {slowest:?} at most",
        plain.len()
    ));
    // The median: a shared CI machine stalls one of the six for 300 to 450 ms now and then (#1342).
    assert!(typical.as_millis() < 250, "a save that keeps a version: {typical:?}");
    // And beside an ordinary save, on the same machine: compressing the replaced text about doubles
    // it, which a limit in milliseconds wide enough for CI would let triple unnoticed.
    assert!(typical < usual * 4, "keeping a version: {typical:?}, an ordinary save: {usual:?}");

    for n in 0..60 {
        body.insert_str(at, &format!("version {n} "));
        core.update_memo(id, MemoInput { body: Some(body.clone()), ..Default::default() }).unwrap();
        pass(601);
    }
    let size: i64 = clock.query_row("SELECT SUM(length(body)) FROM memo_versions", [], |r| r.get(0)).unwrap();
    eprintln!("50 versions of a {} KB note: {} KB", body.len() / 1000, size / 1000);
    assert!(size < 20_000_000, "{size}");
    let versions = best_of("the list of 50 versions of 500 KB", 5, 3, || core.memo_versions(id).unwrap());
    assert_eq!(versions.len(), 50);
    let text = best_of("the text of a version of 500 KB", 50, 3, || core.memo_version(id, versions[49].id).unwrap().body);
    assert!(text.len() > 500_000);
}

/// 2,000 lines prepared for one planned meeting, all within a few seconds (a long paste), then lines
/// typed in the middle and on top (#1173): the worst case, every line above may have to move.
#[test]
#[ignore]
fn a_line_typed_in_the_middle_of_two_thousand_prepared_ones() {
    use khairan_core::core::{Core, CoreOptions};
    let dir = tempfile::tempdir().unwrap();
    let core = Core::new(Db::open(&dir.path().join("perf.db")).unwrap(), CoreOptions::default()).unwrap();
    let id = core.plan_meeting("Comité Cygne", "2030-01-08T10:00:00+01:00", None).unwrap().id;
    let ids: Vec<i64> = (0..2_000).map(|n| core.add_note(&id, &format!("- point {n}")).unwrap().id).collect();
    best_of("line typed in the middle of 2,000 prepared ones", 60, 5, || {
        core.add_note_before(&id, "- ajout", ids[1_000]).unwrap();
    });
    best_of("line typed above 2,000 prepared ones", 60, 5, || {
        core.add_note_before(&id, "- ajout", ids[0]).unwrap();
    });
    let notes = core.db().notes(&id).unwrap();
    assert_eq!(notes.len(), 2_010);
    assert_eq!(notes.iter().filter(|n| n.text != "- ajout").map(|n| n.id).collect::<Vec<_>>(), ids);
}

// ------------------------------------------------------------------ meetings' trash (#1258)

/// Every read goes through the `live_*` views: 10,000 meetings, 2,000 of them in the trash, are
/// listed, searched and linked to within the budgets, and a bulk move to the trash stays short.
#[test]
#[ignore]
fn ten_thousand_meetings_with_a_trash_stay_fast() {
    use khairan_core::model::{ActionFilter, LinkKind, NewAction};
    let dir = tempfile::tempdir().unwrap();
    let core = khairan_core::core::Core::new(Db::open(&dir.path().join("perf.db")).unwrap(), Default::default()).unwrap();
    let id = |m: usize| format!("m{m:05}");
    for m in 0..10_000 {
        core.db()
            .insert_meeting(&Meeting {
                id: id(m),
                title: Some(format!("Point budget {m}")),
                title_source: None,
                started_at: format!("20{:02}-{:02}-{:02}T10:00:00+01:00", 10 + m / 400, 1 + m % 12, 1 + m % 28),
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
        for s in 0..10 {
            core.db()
                .insert_segment(&NewSegment {
                    meeting_id: id(m),
                    ts: "2026-03-12T10:01:00+01:00".into(),
                    t0: Some(f64::from(s)),
                    t1: Some(f64::from(s) + 1.0),
                    channel: "them".into(),
                    speaker: "Eux-1".into(),
                    text: format!("On relit le budget {m}, ligne {s}."),
                    private: false,
                    is_echo: false,
                })
                .unwrap();
        }
        let actions = [NewAction { owner: None, text: format!("Relire le budget {m}"), due: None }];
        core.db().replace_decisions_actions(&id(m), &[format!("Valider le budget {m}")], &actions).unwrap();
    }
    for first in [0, 1000] {
        let ids: Vec<String> = (first..first + 1000).map(|m| id(m * 2)).collect();
        timed("1,000 meetings to the trash", 5000, || core.trash_meetings(&ids).unwrap());
    }
    let listed = best_of("list_meetings, newest", 200, 3, || core.db().list_meetings(&MeetingFilter::default()).unwrap());
    assert!(!listed.is_empty());
    let filtered = MeetingFilter { query: Some("budget 9999".into()), ..Default::default() };
    best_of("list_meetings, filtered", 400, 3, || core.db().list_meetings(&filtered).unwrap());
    best_of("search", 400, 3, || core.db().search("relit budget", 100).unwrap());
    let kinds = [LinkKind::Meeting, LinkKind::Action, LinkKind::Decision];
    best_of("[[ « budget »", 400, 3, || core.find_link_targets("budget", Some(&kinds), None, None).unwrap());
    best_of("list_actions", 400, 3, || core.db().list_actions(&ActionFilter::default()).unwrap());
    best_of("list_decisions", 400, 3, || core.db().list_decisions(None, None).unwrap());
    let page = best_of("list_trashed_meetings", 100, 3, || core.list_trashed_meetings(None, None).unwrap());
    assert_eq!(page.total, 2000);
    let back: Vec<String> = (0..1000).map(|m| id(m * 2)).collect();
    timed("1,000 meetings restored", 5000, || core.restore_meetings(&back).unwrap());
}

/// The note of the day (#1178) at its largest: the home screen's card, and a line added to it.
#[test]
#[ignore]
fn a_note_of_the_day_of_one_mebibyte() {
    use khairan_core::core::{Core, CoreOptions, MemoInput};
    let dir = tempfile::tempdir().unwrap();
    let core = Core::new(Db::open(&dir.path().join("perf.db")).unwrap(), CoreOptions::default()).unwrap();
    let id = core.add_day_note_line("Première", None).unwrap().id;
    let mut body = String::new();
    while body.len() < 1_000_000 {
        body.push_str("- **09:10** Vérifier le [plan](steno:meeting/m1) des **balises** avant jeudi.\n");
    }
    core.update_memo(id, MemoInput { body: Some(body), ..Default::default() }).unwrap();
    best_of("card of a 1 MiB note of the day", 100, 3, || core.day_note().unwrap());
    let mut line = 0;
    best_within(
        "a line added to a 1 MiB note of the day",
        200,
        3,
        |_| {},
        || {
            line += 1;
            core.add_day_note_line(&format!("Ligne {line}"), None).unwrap();
        },
    );
}

/// The notes taken in meetings, as the « Notes » list reads them (#1297): 5,000 meetings with four
/// lines each, one of them with 3,000 more lines of 2 KB. A page is read on every change to a
/// notepad or a meeting.
#[test]
#[ignore]
fn notes_of_5000_meetings_stay_fast() {
    use khairan_core::core::{Core, CoreOptions};
    use khairan_core::model::{MemoFilter, MemoSort, RestoredNote};
    let dir = tempfile::tempdir().unwrap();
    let core = Core::new(Db::open(&dir.path().join("perf.db")).unwrap(), CoreOptions::default()).unwrap();
    let t = Instant::now();
    let line = |meeting_id: &str, text: String, minute: usize| {
        core.restore_note(&RestoredNote {
            meeting_id: meeting_id.into(),
            text,
            ts: format!("2026-03-10T{:02}:{:02}:00+01:00", minute / 60 % 24, minute % 60),
            at_s: None,
            kind: "text".into(),
            source: "user".into(),
            private: false,
        })
        .unwrap();
    };
    for m in 0..5_000 {
        let id = format!("m{m:04}");
        core.db()
            .insert_meeting(&Meeting {
                id: id.clone(),
                title: Some(format!("Point {m}")),
                title_source: None,
                started_at: format!("2026-{:02}-{:02}T10:00:00+01:00", 1 + m % 12, 1 + m % 28),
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
        for k in 0..4 {
            line(&id, format!("Ligne {k} de la réunion {m} sur la recette"), m % 1000 + k);
        }
    }
    for k in 0..3_000 {
        line("m0000", format!("{k} {}", "brindille ".repeat(200)), k);
    }
    eprintln!("fill: {:?} (5,000 meetings with notes, one of 3,000 lines of 2 KB)", t.elapsed());

    for sort in [MemoSort::Updated, MemoSort::Created, MemoSort::Title] {
        let filter = MemoFilter { sort: Some(sort), ..Default::default() };
        let page = best_of(&format!("list_meeting_notes {sort:?}, first page"), 100, 3, || {
            core.list_meeting_notes(&filter, None, Some(50)).unwrap()
        });
        assert_eq!((page.meetings.len(), page.total), (50, 5_000));
        let json = serde_json::to_vec(&page).unwrap().len();
        assert!(json < 50_000, "page of 50: {json} bytes");
        let next = best_of(&format!("list_meeting_notes {sort:?}, second page"), 100, 3, || {
            core.list_meeting_notes(&filter, page.next.clone(), Some(50)).unwrap()
        });
        assert_eq!(next.meetings.len(), 50);
    }
    let filter = MemoFilter { query: Some("recette".into()), ..Default::default() };
    let found = best_of("list_meeting_notes, a search every meeting matches", 250, 3, || {
        core.list_meeting_notes(&filter, None, Some(200)).unwrap()
    });
    assert_eq!((found.meetings.len(), found.total), (200, 5_000));
    let filter = MemoFilter { query: Some("ligne réunion recette".into()), ..Default::default() };
    let found = best_of("list_meeting_notes, three words every meeting matches", 250, 3, || {
        core.list_meeting_notes(&filter, None, Some(200)).unwrap()
    });
    assert_eq!((found.meetings.len(), found.total), (200, 5_000));
}

/// A meeting of 8 hours (10,000 sentences) with its transcript translated (#1028): the page loads
/// the list of translations without their text, the text is read when it is shown, and correcting a
/// sentence or removing the meeting does not scan the translations.
#[test]
#[ignore]
fn translated_transcript_of_10000_sentences() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("perf.db");
    let core = khairan_core::core::Core::new(Db::open(&path).unwrap(), Default::default()).unwrap();
    let meeting = Meeting {
        id: "long".into(),
        title: Some("Atelier Hublot".into()),
        title_source: None,
        started_at: "2026-03-05T09:00:00+01:00".into(),
        ended_at: Some("2026-03-05T17:00:00+01:00".into()),
        status: "done".into(),
        confidential: false,
        agent_provider: None,
        agent_session_id: None,
        correlation: None,
        call_app: None,
        project_id: None,
    };
    core.db().insert_meeting(&meeting).unwrap();
    let ids: Vec<i64> = (0..10_000)
        .map(|n| {
            let s = NewSegment {
                meeting_id: "long".into(),
                ts: meeting.started_at.clone(),
                t0: Some(f64::from(n) * 2.8),
                t1: Some(f64::from(n) * 2.8 + 2.0),
                channel: "system".into(),
                speaker: "Eux-1".into(),
                text: format!("Phrase {n} sur la recette du lot deux et le planning."),
                private: false,
                is_echo: false,
            };
            core.db().insert_segment(&s).unwrap().id
        })
        .collect();
    // The rows a translation job writes, in three languages.
    let mut sql = rusqlite::Connection::open(&path).unwrap();
    let tx = sql.transaction().unwrap();
    for language in ["en", "de", "es"] {
        for id in &ids {
            tx.execute(
                "INSERT INTO segment_translations (segment_id, meeting_id, language, text, agent, created_at) \
                 VALUES (?1, 'long', ?2, 'Sentence about the acceptance tests of lot two.', 'claude-code', '2026-03-05T18:00:00+01:00')",
                rusqlite::params![id, language],
            )
            .unwrap();
        }
    }
    tx.commit().unwrap();
    drop(sql);

    let detail = best_of("meeting page, 10,000 sentences in 3 languages", 150, 3, || core.meeting_detail("long").unwrap().unwrap());
    let translations = detail.transcript_translations.unwrap();
    assert_eq!((translations.total, translations.list.len()), (10_000, 3));
    let json = serde_json::to_vec(&translations).unwrap().len();
    assert!(json < 1_000, "the list holds no text: {json} bytes");
    let text = best_of("one translation read, 10,000 sentences", 100, 3, || core.transcript_translation("long", "en").unwrap());
    assert_eq!(text.len(), 10_000);
    let plan = best_of("translation plan, 10,000 sentences", 200, 3, || core.transcript_translation_plan("long", "fr").unwrap());
    assert_eq!(plan.sentences, 10_000);
    timed("a sentence of a translated meeting corrected", 50, || core.edit_segment(ids[5000], Some("Phrase corrigée.")).unwrap());
}
