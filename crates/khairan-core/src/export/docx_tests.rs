//! Word export (#1033): what the file holds, that it stays a valid document whatever the text
//! holds, and that two exports of a meeting give the same bytes.

use super::{export_to_dir_as, extension, file_name, meeting_export, meeting_export_bytes};
use crate::db::{Db, NewSegment};
use crate::model::Meeting;
use std::io::Read;

fn meeting(id: &str, title: &str) -> Meeting {
    Meeting {
        id: id.into(),
        title: Some(title.into()),
        title_source: Some("user".into()),
        started_at: "2026-11-23T09:30:00+01:00".into(),
        ended_at: None,
        status: "done".into(),
        confidential: false,
        agent_provider: None,
        agent_session_id: None,
        correlation: None,
        call_app: None,
        project_id: None,
    }
}

const SUMMARY: &str = "# Revue Nova — 23/11/2026\n\n## Résumé\nLe **verrou** reste en *place* avec `slot_lock`, voir [la page](https://nova.example/a?x=1&y=2).\n\n\
## Décisions\n- Garder le verrou\n  - jusqu'à la version 2\n    1. puis relire\n    2. et livrer\n\n> Une phrase citée.\n\n### Détail\n| Poste | Charge |\n|---|---|\n| API | 3 |\n\n\
## Actions — qui / quoi / échéance\n- **Lina** — Relire la note — lundi\n\n## Questions ouvertes\n- [x] Fait\n- [ ] À faire\n";

fn nova() -> Db {
    let db = Db::open_in_memory().unwrap();
    db.insert_meeting(&meeting("m", "Revue Nova")).unwrap();
    db.set_participants(
        "m",
        &[crate::planning::Participant { name: "Marie Test".into(), email: Some("marie@nova.example".into()), source: "manual".into() }],
    )
    .unwrap();
    db.insert_segment(&NewSegment {
        meeting_id: "m".into(),
        ts: "2026-11-23T09:30:01+01:00".into(),
        t0: Some(1.0),
        t1: Some(3.0),
        channel: "them".into(),
        speaker: "Eux-1".into(),
        text: "Phrase de la transcription.".into(),
        private: false,
        is_echo: false,
    })
    .unwrap();
    db.upsert_speaker("m", "Eux-1", Some("Lina")).unwrap();
    db.save_report("m", SUMMARY, None, None, false).unwrap();
    db.add_action("m", Some("Eux-1"), "Relire la note", Some("lundi")).unwrap();
    db.add_note("m", "Penser au **support**", "user").unwrap();
    db
}

fn part(bytes: &[u8], name: &str) -> String {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut out = String::new();
    zip.by_name(name).unwrap_or_else(|_| panic!("{name} missing")).read_to_string(&mut out).unwrap();
    out
}

fn read_back(bytes: &[u8]) -> String {
    crate::context::extract("export.docx", bytes).unwrap().1
}

/// Every link leaves to the web or to mail, at an address that holds only what a URI may hold
/// (RFC 3986): Word calls a file with another one damaged.
fn assert_uris(rels: &str) {
    for relation in rels.split("<Relationship ").filter(|r| r.contains("TargetMode=\"External\"")) {
        let target = relation.split("Target=\"").nth(1).and_then(|r| r.split('"').next()).unwrap().replace("&amp;", "&");
        let (scheme, rest) = target.split_once(':').unwrap_or_else(|| panic!("no scheme: {target}"));
        let authority = match scheme {
            "http" | "https" => rest.strip_prefix("//").unwrap().split(['/', '?', '#']).next().unwrap(),
            "mailto" => "",
            _ => panic!("scheme of {target}"),
        };
        assert!(!authority.contains('@'), "user information: {target}");
        assert!(target.chars().all(|c| c.is_ascii_alphanumeric() || "-._~:/?#[]@!$&'()*+,;=%".contains(c)), "not a URI: {target}");
        // Brackets only around an IP literal, one fragment, `%` only as an escape.
        assert!(!target.replacen(authority, "", 1).contains(['[', ']']), "brackets: {target}");
        assert!(target.matches('#').count() <= 1, "two fragments: {target}");
        assert!(
            target.split('%').skip(1).all(|p| p.len() >= 2 && p.bytes().take(2).all(|b| b.is_ascii_hexdigit())),
            "bad escape: {target}"
        );
    }
}

/// Every part is well-formed XML holding no character XML forbids.
fn assert_valid(bytes: &[u8]) {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    for i in 0..zip.len() {
        let mut f = zip.by_index(i).unwrap();
        let name = f.name().unwrap().to_string();
        let mut xml = String::new();
        f.read_to_string(&mut xml).unwrap();
        assert!(
            xml.chars().all(|c| matches!(c, '\t' | '\n' | '\r' | '\u{20}'..='\u{D7FF}' | '\u{E000}'..='\u{FFFD}' | '\u{10000}'..)),
            "forbidden character in {name}"
        );
        let mut reader = quick_xml::Reader::from_str(&xml);
        let mut depth = 0_i64;
        loop {
            match reader.read_event().unwrap_or_else(|e| panic!("{name}: {e}")) {
                quick_xml::events::Event::Start(e) => {
                    depth += 1;
                    assert!(e.attributes().all(|a| a.is_ok()), "{name}: bad attribute");
                }
                quick_xml::events::Event::End(_) => depth -= 1,
                quick_xml::events::Event::Eof => break,
                _ => {}
            }
        }
        assert_eq!(depth, 0, "{name}: unbalanced");
    }
}

#[test]
fn a_word_file_holds_what_the_printed_summary_holds() {
    let db = nova();
    let bytes = meeting_export_bytes(&db, "m", "docx", "fr").unwrap();
    assert_valid(&bytes);
    for name in ["[Content_Types].xml", "_rels/.rels", "word/document.xml", "word/styles.xml", "word/numbering.xml", "docProps/core.xml"] {
        part(&bytes, name);
    }
    let text = read_back(&bytes);
    for expected in [
        "Revue Nova",
        "23/11/2026 09:30",
        "Participants : Marie Test, Lina",
        "Résumé",
        "Le verrou reste en place avec slot_lock, voir la page.",
        "jusqu'à la version 2",
        "Une phrase citée.",
        "Quoi",
        "Relire la note",
        "Poste",
        "☒ Fait",
        "☐ À faire",
        "Notes prises pendant la réunion",
        "Penser au support",
    ] {
        assert!(text.contains(expected), "{expected:?} missing from {text}");
    }
    for absent in ["Phrase de la transcription", "**", "# ", "|---", "marie@", "Revue Nova — 23/11/2026"] {
        assert!(!text.contains(absent), "{absent:?} in {text}");
    }
    // The table stands where the summary's Actions section was.
    assert!(text.find("Actions — qui").unwrap() < text.find("Quoi").unwrap(), "{text}");
    assert!(text.find("Quoi").unwrap() < text.find("Questions ouvertes").unwrap(), "{text}");
    let doc = part(&bytes, "word/document.xml");
    for style in [
        "Title",
        "Subtitle",
        "Heading1",
        "Heading2",
        "ListBullet",
        "ListBullet2",
        "ListNumber3",
        "Quote",
        "Strong",
        "Emphasis",
        "CodeChar",
        "Hyperlink",
    ] {
        assert!(doc.contains(&format!("w:val=\"{style}\"")), "{style} not used: {doc}");
    }
    assert!(doc.contains("<w:tblHeader/>") && doc.contains("w:w=\"11906\" w:h=\"16838\""), "{doc}");
    let styles = part(&bytes, "word/styles.xml");
    for name in ["Title", "heading 1", "heading 2", "heading 3", "List Bullet", "List Number", "Quote"] {
        assert!(styles.contains(&format!("<w:name w:val=\"{name}\"/>")), "{name}");
    }
    assert!(styles.contains("<w:lang w:val=\"fr-FR\""), "{styles}");
    assert!(part(&bytes, "word/_rels/document.xml.rels").contains("Target=\"https://nova.example/a?x=1&amp;y=2\" TargetMode=\"External\""));
    let core = part(&bytes, "docProps/core.xml");
    assert!(core.contains("<dc:title>Revue Nova</dc:title>") && !core.contains("creator") && !core.contains("lastModifiedBy"), "{core}");
}

#[test]
fn a_word_file_follows_the_interface_language() {
    let db = nova();
    let bytes = meeting_export_bytes(&db, "m", "docx", "en").unwrap();
    assert!(part(&bytes, "word/styles.xml").contains("<w:lang w:val=\"en-US\""));
    let text = read_back(&bytes);
    for expected in ["2026-11-23 09:30", "Participants: Marie Test, Lina", "What", "Who", "When", "Done", "Notes taken during the meeting"]
    {
        assert!(text.contains(expected), "{expected:?} missing from {text}");
    }
}

#[test]
fn two_word_exports_of_a_meeting_give_the_same_bytes() {
    let db = nova();
    let first = meeting_export_bytes(&db, "m", "docx", "fr").unwrap();
    std::thread::sleep(std::time::Duration::from_millis(2100));
    assert_eq!(first, meeting_export_bytes(&db, "m", "docx", "fr").unwrap());
}

/// The text formats of the API give text: a Word file travels in base64, and is written as is.
#[test]
fn a_word_export_is_base64_in_the_api_and_bytes_on_disk() {
    let db = nova();
    assert_eq!(extension("docx").unwrap(), "docx");
    assert_eq!(file_name(&db, "m", "docx").unwrap(), "2026-11-23-revue-nova.docx");
    let bytes = meeting_export_bytes(&db, "m", "docx", "fr").unwrap();
    let encoded = meeting_export(&db, "m", "docx", "fr").unwrap();
    assert_eq!(crate::share::decode_base64(&encoded).unwrap(), bytes);
    let dir = tempfile::tempdir().unwrap();
    let path = export_to_dir_as(&db, "m", dir.path(), "docx", "fr").unwrap();
    assert_eq!(std::fs::read(path).unwrap(), bytes);
}

#[test]
fn a_word_file_stays_valid_whatever_the_text_holds() {
    let db = Db::open_in_memory().unwrap();
    db.insert_meeting(&meeting("m", "A & B <\"C\"> ]]> \u{1}\u{b}\u{fffe} 🎉")).unwrap();
    let long = "x".repeat(100_000);
    let hostile = [
        "",
        "   \n\n",
        "\u{0}\u{8}\u{c}\u{1f}\u{ffff} ]]> </w:t> <script>x</script> & 🎉",
        "**never closed *nor this `nor this [nor](this",
        "| a | b | c |\n|---|---|---|\n| 1 |\n| 1 | 2 | 3 | 4 | 5 |\n|\n",
        "```\nnever closed <&>",
        "[file](file:///etc/hosts) [js](javascript:alert(1)) ![img](https://nova.example/x.png) [bad](https://) [port](http://a:b/) <file:///tmp/x>",
        "- \n1. \n> \n# \n---\n***\n- [ ]\n999999999999. huge\n99999. large",
        long.as_str(),
        "http://a.example\\b[r](mailto:a@b.example?subject=x y)",
        "https://known.example@other.example/ [t](http://é.example/) <http://a.example:+80/> http://a.example/[x]#y#z%2",
        "- a\n        - deeper\n                - deeper\n                        - deeper\n                                - deeper\n                                        - deeper\n                                                - deeper",
    ];
    // No summary yet, then each of them.
    let bytes = meeting_export_bytes(&db, "m", "docx", "fr").unwrap();
    assert_valid(&bytes);
    assert!(read_back(&bytes).contains("pas encore de compte rendu"));
    for md in hostile {
        db.save_report("m", md, None, None, false).unwrap();
        let bytes = meeting_export_bytes(&db, "m", "docx", "fr").unwrap();
        assert_valid(&bytes);
        read_back(&bytes);
        assert_uris(&part(&bytes, "word/_rels/document.xml.rels"));
    }
}

#[test]
fn only_web_and_mail_links_are_links() {
    let db = Db::open_in_memory().unwrap();
    db.insert_meeting(&meeting("m", "Liens")).unwrap();
    let md = "[w](https://nova.example/é t) [m](mailto:lina@nova.example) <http://nova.example/b> voir https://nova.example/c. \
[n](steno:memo/1) [f](file:///x) [r](../x) [u](https://known.example@other.example/) https://known.example@other.example/";
    db.save_report("m", md, None, None, false).unwrap();
    let bytes = meeting_export_bytes(&db, "m", "docx", "fr").unwrap();
    let rels = part(&bytes, "word/_rels/document.xml.rels");
    let targets: Vec<&str> = rels.split("Target=\"").skip(1).filter_map(|r| r.split('"').next()).collect();
    assert_eq!(
        targets,
        [
            "styles.xml",
            "numbering.xml",
            "https://nova.example/%C3%A9",
            "mailto:lina@nova.example",
            "http://nova.example/b",
            "https://nova.example/c"
        ]
    );
    assert!(
        read_back(&bytes).contains("w m http://nova.example/b voir https://nova.example/c. n f r u https://known.example@other.example/"),
        "{}",
        read_back(&bytes)
    );
}

#[test]
fn inline_marks_read_as_markdown_reads_them() {
    let db = Db::open_in_memory().unwrap();
    db.insert_meeting(&meeting("m", "Marques")).unwrap();
    db.save_report(
        "m",
        "***les deux*** snake_case_name 2 * 3 * 4 a\\*b\\* ~~barré~~ `**code**` <!-- caché -->fin\nsuite<br>ligne",
        None,
        None,
        false,
    )
    .unwrap();
    let bytes = meeting_export_bytes(&db, "m", "docx", "fr").unwrap();
    let text = read_back(&bytes);
    assert!(text.contains("les deux snake_case_name 2 * 3 * 4 a*b* barré **code** fin suite\nligne"), "{text}");
    assert!(part(&bytes, "word/document.xml").contains("<w:strike/>"));
}

/// The notes leave as in the Markdown export, and a trashed meeting is refused as there (D-022).
#[test]
fn a_word_file_follows_the_rules_of_the_markdown_export() {
    let db = nova();
    db.add_note("m", "Voir [Plan secret](steno:note/999)", "user").unwrap();
    let text = read_back(&meeting_export_bytes(&db, "m", "docx", "fr").unwrap());
    assert!(text.contains("(élément confidentiel)") && !text.contains("Plan secret"), "{text}");
    let _ = db.trash_meeting("m").unwrap();
    let refused = |format: &str| meeting_export_bytes(&db, "m", format, "fr").unwrap_err().to_string();
    assert_eq!(refused("docx"), refused("markdown"));
}

/// Marks never closed cost no more than any other: 200 KiB of them take well under a second.
#[test]
fn a_long_summary_is_written_in_linear_time_whatever_it_holds() {
    let db = Db::open_in_memory().unwrap();
    db.insert_meeting(&meeting("m", "Long")).unwrap();
    let section = "## Point\nUn **texte** avec *des* marques, `du code` et [un lien](https://nova.example/p).\n- a\n  1. b\n\n| x | y |\n|---|---|\n| 1 | 2 |\n\n";
    let summaries = |size: usize| {
        [section, "*a_ ", "[", "`a``", "<!--", "[a](", "[a](()", "http://", "![", ")"]
            .map(|unit| format!("{}{}", if unit == ")" { "http://a" } else { "" }, unit.repeat(size / unit.len())))
    };
    let time = |md: &str| {
        db.save_report("m", md, None, None, false).unwrap();
        let started = std::time::Instant::now();
        let bytes = meeting_export_bytes(&db, "m", "docx", "fr").unwrap();
        let took = started.elapsed();
        assert_valid(&bytes);
        took
    };
    let size = 200 * 1024;
    for (short, long) in summaries(size / 8).iter().zip(&summaries(size)) {
        // A slow debug build on a CI runner is told apart by what 8 times less takes there: a
        // quadratic read takes 64 times longer, not 8.
        let limit = std::time::Duration::from_secs(1).max(time(short) * 24);
        let took = time(long);
        assert!(took < limit, "{took:?} (limit {limit:?}) for {}…", &long[..20]);
    }
}

/// A translation's headings carry the mark that finds their section again: not text.
#[test]
fn the_mark_of_a_translated_heading_is_not_written() {
    let db = Db::open_in_memory().unwrap();
    db.insert_meeting(&meeting("m", "Marques")).unwrap();
    db.save_report("m", "## In brief <!-- Summary -->\n- x\n", None, None, false).unwrap();
    let text = read_back(&meeting_export_bytes(&db, "m", "docx", "fr").unwrap());
    assert!(text.contains("In brief") && !text.contains("<!--") && !text.contains("In brief <"), "{text}");
}
