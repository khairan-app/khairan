#![cfg(test)]
//! The file format of a linked folder: front matter owned by Khairan, unknown keys kept verbatim,
//! file names, and the reference guard. Invented data only.

use super::format::*;
use std::collections::HashSet;

const U: &str = "6f1c2a3b-4d5e-4f60-8a7b-9c0d1e2f3a4b";

#[test]
fn render_then_parse_round_trips() {
    let tags = vec!["Point budget".to_string(), "Cygne".to_string()];
    let text = render_file(&RenderInput {
        uid: U,
        title: "Budget \"Q3\"",
        title_key: true,
        created: "2026-03-12T10:00:00+01:00",
        updated: "2026-03-14T18:30:00+01:00",
        tags: &tags,
        extras: "aliases: [x]\nstatus: brouillon",
        body: "# Titre\nTexte\n",
    });
    let n = parse_file(text.as_bytes());
    assert!(n.has_front_matter);
    assert_eq!(n.uid.as_deref(), Some(U));
    assert_eq!(n.title.as_deref(), Some("Budget \"Q3\""));
    assert_eq!(n.created.as_deref(), Some("2026-03-12T10:00:00+01:00"));
    assert_eq!(n.updated.as_deref(), Some("2026-03-14T18:30:00+01:00"));
    assert_eq!(n.tags, tags);
    assert_eq!(n.extras, vec!["aliases: [x]".to_string(), "status: brouillon".to_string()]);
    assert_eq!(n.body, "# Titre\nTexte\n");
    // The exact layout.
    assert!(text.starts_with(&format!("---\nkhairan_id: {U}\ntitle: \"Budget \\\"Q3\\\"\"\ncreated: 2026-03-12T10:00:00+01:00\n")));
    assert!(text.contains("tags:\n  - \"Point budget\"\n  - \"Cygne\"\naliases: [x]\nstatus: brouillon\n---\n# Titre\n"));
    // Without a title key nor tags: neither line.
    let bare = render_file(&RenderInput {
        uid: U,
        title: "Budget",
        title_key: false,
        created: "2026-03-12T10:00:00+01:00",
        updated: "2026-03-12T10:00:00+01:00",
        tags: &[],
        extras: "",
        body: "Texte",
    });
    assert_eq!(bare, format!("---\nkhairan_id: {U}\ncreated: 2026-03-12T10:00:00+01:00\nupdated: 2026-03-12T10:00:00+01:00\n---\nTexte"));
}

#[test]
fn parse_keeps_unknown_and_mapped_but_unowned_keys_verbatim() {
    let src = "---\ndate: 2026-03-12\nmodified: 2026-03-13\ncssclasses:\n  - large\n---\nCorps";
    let n = parse_file(src.as_bytes());
    assert_eq!(n.extras, vec!["date: 2026-03-12", "modified: 2026-03-13", "cssclasses:", "  - large"]);
    assert!(n.created.as_deref().is_some_and(|c| c.starts_with("2026-03-12T00:00:00")), "{:?}", n.created);
    assert_eq!(n.updated, None, "`modified` is not owned");
    assert_eq!(n.body, "Corps");
    // `created` wins over `date`.
    let n = parse_file(b"---\ndate: 2026-01-01\ncreated: 2026-02-02T09:00:00+01:00\n---\n");
    assert_eq!(n.created.as_deref(), Some("2026-02-02T09:00:00+01:00"));
}

#[test]
fn parse_never_takes_the_first_heading_as_title() {
    let n = parse_file("# Idées\nx".as_bytes());
    assert_eq!(n.title, None);
    assert_eq!(n.body, "# Idées\nx");
    assert!(!n.has_front_matter);
    // An unclosed front matter is body text.
    let n = parse_file(b"---\ntitle: x\nsans fin");
    assert!(!n.has_front_matter);
    assert_eq!(n.body, "---\ntitle: x\nsans fin");
}

#[test]
fn an_invalid_khairan_id_is_ignored() {
    assert_eq!(parse_file(b"---\nkhairan_id: 42\n---\nx").uid, None);
    let upper = U.to_uppercase();
    assert_eq!(parse_file(format!("---\nkhairan_id: \"{upper}\"\n---\nx").as_bytes()).uid.as_deref(), Some(U));
}

#[test]
fn insert_uid_changes_nothing_else() {
    for src in [
        "---\ntitle: Budget\naliases: [x]\n---\n# Budget\nTexte\n",
        "# Budget\nTexte sans en-tête\n",
        "",
        "---\npas fermé\n",
        "---\r\ntitle: Budget\r\n---\r\nTexte\r\n",
    ] {
        let out = insert_uid(src, U);
        let nl = if src.contains("\r\n") { "\r\n" } else { "\n" };
        assert_eq!(out.replacen(&format!("khairan_id: {U}{nl}"), "", 1).replacen(&format!("---{nl}---{nl}"), "", 1), src, "{src:?}");
        assert_eq!(parse_file(out.as_bytes()).uid.as_deref(), Some(U), "{src:?}");
    }
    // An invalid id already there is replaced, not doubled.
    // An invalid id stays as a comment, as the parser reads it.
    let out = insert_uid("---\nkhairan_id: 42\nstatus: x\n---\nT", U);
    assert_eq!(out, format!("---\nkhairan_id: {U}\n# khairan_id: 42\nstatus: x\n---\nT"));
}

#[test]
fn crlf_files_parse_like_lf_files() {
    let lf = parse_file(b"---\ntitle: Budget\ntags:\n  - a\nstatus: x\n---\nLigne 1\nLigne 2\n");
    let crlf = parse_file(b"---\r\ntitle: Budget\r\ntags:\r\n  - a\r\nstatus: x\r\n---\r\nLigne 1\r\nLigne 2\r\n");
    assert_eq!(lf, crlf);
}

#[test]
fn file_names_are_safe_and_distinct_without_case() {
    let mut taken = HashSet::new();
    assert_eq!(note_file_name("Budget: Q3/T4", "", &mut taken), "Budget Q3 T4.md");
    assert_eq!(note_file_name("budget q3 t4", "", &mut taken), "budget q3 t4 (2).md");
    assert_eq!(note_file_name("", "Première ligne", &mut taken), "Première ligne.md");
    assert_eq!(note_file_name("", "", &mut taken), "note.md");
    assert_eq!(note_file_name("???", "", &mut taken), "note (2).md");
    let mut dirs = HashSet::new();
    assert_eq!(folder_dir_name("Lectures", &mut dirs), "Lectures");
    assert_eq!(folder_dir_name("lectures", &mut dirs), "lectures (2)");
}

#[test]
fn a_reference_last_written_is_kept_a_new_one_is_neutralized() {
    let known: HashSet<String> = ["steno:note/12".to_string()].into();
    assert_eq!(keep_known_references("[A](steno:note/12) [B](steno:meeting/2026-03-12-1000-cygne)", &known), "[A](steno:note/12) B");
    // Files too.
    assert_eq!(keep_known_references("![plan](steno:file/3)", &known), "plan");
    let known: HashSet<String> = ["steno:file/3".to_string()].into();
    assert_eq!(keep_known_references("![plan](steno:file/3) [x](steno:note/9)", &known), "![plan](steno:file/3) x");
    assert_eq!(
        addresses("[A](steno:note/12) ![p](steno:file/3) [A](steno:note/12) `[c](steno:note/4)`"),
        vec!["steno:file/3", "steno:note/12"]
    );
}

#[test]
fn a_new_reference_nested_in_a_label_is_neutralized_too() {
    let known: HashSet<String> = ["steno:note/12".to_string()].into();
    // A new reference around a known one: the new one goes, the known one stays.
    let out = keep_known_references("[[A](steno:note/12)](steno:meeting/2026-03-12-1000-cygne)", &known);
    assert_eq!(out, "[A](steno:note/12)");
    // A new one inside the label of a known one.
    let out = keep_known_references("[[B](steno:project/7) suite](steno:note/12)", &known);
    assert!(!out.contains("steno:project/7"), "{out}");
    assert!(out.contains("](steno:note/12)"), "{out}");
    assert_eq!(addresses(&out), vec!["steno:note/12"]);
}

#[test]
fn conflict_titles_name_the_date() {
    assert_eq!(conflict_title("Budget", "2026-03-12 10-00", "fr"), "Budget (conflit 2026-03-12 10-00)");
    assert_eq!(conflict_title("Budget", "2026-03-12 10-00", "en"), "Budget (conflict 2026-03-12 10-00)");
}

#[test]
fn an_unparseable_date_or_id_is_kept_as_written() {
    let n = parse_file(b"---\nkhairan_id: 42\ncreated: mardi dernier\nupdated: 2026-03-12\n---\nTexte");
    assert_eq!(n.uid, None);
    assert_eq!(n.created, None);
    assert!(n.updated.is_some());
    assert_eq!(n.extras, vec!["# khairan_id: 42".to_string(), "created: mardi dernier".to_string()]);
    // Written back: the date as it was (no second `created:`), the invalid id as a comment.
    let extras = n.extras.join("\n");
    let text = render_file(&RenderInput {
        uid: U,
        title: "Budget",
        title_key: false,
        created: "2026-03-12T10:00:00+01:00",
        updated: "2026-03-12T10:00:00+01:00",
        tags: &[],
        extras: &extras,
        body: "Texte",
    });
    assert_eq!(
        text,
        format!("---\nkhairan_id: {U}\nupdated: 2026-03-12T10:00:00+01:00\n# khairan_id: 42\ncreated: mardi dernier\n---\nTexte")
    );
    let again = parse_file(text.as_bytes());
    assert_eq!((again.uid.as_deref(), again.extras), (Some(U), n.extras));
}

#[test]
fn the_first_valid_id_is_the_files_and_a_rewrite_keeps_only_it() {
    const OTHER: &str = "6f1c1d2e-3b4a-4c5d-8e9f-0a1b2c3d4e5f";
    let src = format!("---\nkhairan_id: zz\nkhairan_id: {U}\nkhairan_id: {OTHER}\nstatus: x\n---\nT");
    assert_eq!(parse_file(src.as_bytes()).uid.as_deref(), Some(U));
    let out = insert_uid(&src, U);
    assert_eq!(out, format!("---\nkhairan_id: {U}\n# khairan_id: zz\nstatus: x\n---\nT"));
    assert_eq!(parse_file(out.as_bytes()).uid.as_deref(), Some(U));
    // The other id given: it is the file's now, for the parser too.
    assert_eq!(parse_file(insert_uid(&src, OTHER).as_bytes()).uid.as_deref(), Some(OTHER));
}

#[test]
fn a_name_key_is_the_nfc_lowercase_form_whatever_the_shortcut() {
    use unicode_normalization::UnicodeNormalization;
    let names = ["Budget Q3.md", "BUDGET q3.MD", "Écran.md", "E\u{301}cran.md", "ÉCRAN.md", "Cygne – Bilan.md", "ﬁn.md", "Σίσυφος.md"];
    for n in names {
        assert_eq!(name_key(n), n.nfc().collect::<String>().to_lowercase(), "{n}");
    }
    assert_eq!(name_key("E\u{301}cran.md"), name_key("écran.md"));
    assert_eq!(name_key("Budget.md"), name_key("BUDGET.md"));
}

/// « Devis (2) » is what the second note called « Devis » in a folder has for a file.
#[test]
fn a_file_has_the_name_of_its_note_with_a_number_or_not() {
    let given = note_file_name("Budget : 2026/2027", "", &mut HashSet::new());
    for (stem, title, is) in [
        ("Devis", "Devis", true),
        ("devis", "Devis", true),
        ("Devis (2)", "Devis", true),
        ("Devis (12)", "Devis", true),
        ("Devis (1)", "Devis", false),
        ("Devis (lot 2)", "Devis", false),
        ("Devis 2", "Devis", false),
        ("Devis (2)", "Devis (2)", true),
        ("Devis (2) (3)", "Devis (2)", true),
        ("Devis", "Devis (2)", false),
        (given.trim_end_matches(".md"), "Budget : 2026/2027", true),
        ("Budget", "Budget : 2026/2027", false),
    ] {
        assert_eq!(is_named_after(stem, title), is, "{stem} for {title}");
    }
    assert_eq!([without_number("Devis (2)"), without_number("Devis (1)"), without_number("Devis")], [Some("Devis"), None, None]);
}

/// Another computer wrote it, and its own numbers mean something else here.
#[test]
fn the_links_of_a_file_written_elsewhere_are_the_note_s() {
    let own = "[Budget](steno:note/12), ![plan](steno:file/3), [Budget](steno:note/14)";
    let says = |body: &str| relabelled(body, own);
    assert_eq!(says("![plan](steno:file/9) puis [Budget](steno:note/40)."), "![plan](steno:file/3) puis [Budget](steno:note/12).");
    // Those of one name in their order, and the last one for what comes after.
    let all = "[Budget](steno:note/40) [Budget](steno:note/41) [Budget](steno:note/42)";
    assert_eq!(says(all), "[Budget](steno:note/12) [Budget](steno:note/14) [Budget](steno:note/14)");
    // Never to a note that has nothing to do with it, even one whose number is the same.
    assert_eq!(says("[Cadre](steno:note/12) et [un site](https://example.org/a)"), "Cadre et [un site](https://example.org/a)");
    assert_eq!(relabelled("[Budget](steno:note/12) ![plan](steno:file/3)", "Sans lien."), "Budget plan");
    assert_eq!(says("Sans lien."), "Sans lien.");
}
