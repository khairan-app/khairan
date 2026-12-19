use super::*;

fn said(t: &Transcript) -> Vec<(Option<&str>, &str)> {
    t.sentences.iter().map(|s| (s.speaker.as_deref(), s.text.as_str())).collect()
}

fn times(t: &Transcript) -> Vec<(f64, f64)> {
    t.sentences.iter().map(|s| (s.t0.unwrap(), s.t1.unwrap())).collect()
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

#[test]
fn every_pattern_compiles() {
    for line in ["00:01", "Inès  0:03", "Inès (00:03): oui", "00:01 - Inès", "[00:01] Inès: oui", "x &amp; y"] {
        let _ = text_line(line);
    }
    assert_eq!(entities("a &amp; b"), "a & b");
    assert_eq!(strip_markup("<i>a</i>"), "a");
    let _ = cues("WEBVTT\n\n00:00.000 --> 00:01.000\n<v A>b\n", true).unwrap();
}

#[test]
fn clock_times_read_hours_minutes_seconds_and_fractions() {
    assert_eq!(clock("00:00:01.500"), Some(1.5));
    assert_eq!(clock("01:02:03,250"), Some(3723.25));
    assert_eq!(clock("2:05"), Some(125.0));
    assert_eq!(clock("1:02:03"), Some(3723.0));
    assert_eq!(clock("12:30.5"), Some(750.5));
    for bad in ["", "5", "1:2", "00:60", "00:61:00", "a:00", "1:2:3:4", "00:00.1234", "-1:00"] {
        assert_eq!(clock(bad), None, "{bad}");
    }
}

#[test]
fn webvtt_voices_cues_and_markup() {
    let vtt = "\u{feff}WEBVTT - Atelier Hublot\nKind: captions\n\nNOTE made-up meeting\nover two lines\n\nSTYLE\n::cue { color: red }\n\n\
               1\n00:00:01.000 --> 00:00:04.000 align:start\n<v Inès Moreau>On commence par le <i>planning</i>.</v>\n\n\
               00:00:04.500 --> 00:00:06.000\n<v.loud Sacha>D&apos;accord &amp; merci.\n\n\
               00:00:06.000 --> 00:00:08.000\nSuite sans voix,\nsur deux lignes.\n\n\
               00:00:08.000 --> 00:00:12.000\n<v Inès Moreau>Oui.\n<v Sacha>Non, attends, il reste le lot deux.\n";
    let t = parse(Format::Vtt, &decode(vtt.as_bytes()).unwrap()).unwrap();
    assert_eq!(
        said(&t),
        [
            (Some("Inès Moreau"), "On commence par le planning."),
            (Some("Sacha"), "D'accord & merci."),
            (Some("Sacha"), "Suite sans voix, sur deux lignes."),
            (Some("Inès Moreau"), "Oui."),
            (Some("Sacha"), "Non, attends, il reste le lot deux."),
        ]
    );
    assert_eq!(times(&t)[..3], [(1.0, 4.0), (4.5, 6.0), (6.0, 8.0)]);
    // A cue of two speakers is shared by their number of words (1 and 7 of 8).
    let (a, b) = (times(&t)[3], times(&t)[4]);
    assert!(close(a.0, 8.0) && close(a.1, 8.5) && close(b.0, 8.5) && close(b.1, 12.0), "{a:?} {b:?}");
    assert!(t.notes.is_empty() && t.title.is_none());
    assert!(close(t.duration(), 12.0));
}

#[test]
fn webvtt_names_from_a_prefix_and_a_header_is_required() {
    let vtt = "WEBVTT\n\n1\n00:00:00.000 --> 00:00:02.000\nInès Moreau: Bonjour à tous.\n\n2\n00:00:02.000 --> 00:00:03.000\nhttps://exemple.test: rien\n";
    let t = parse(Format::Vtt, vtt).unwrap();
    assert_eq!(said(&t), [(Some("Inès Moreau"), "Bonjour à tous."), (Some("Inès Moreau"), "https://exemple.test: rien")]);
    let e = parse(Format::Vtt, "00:00:00.000 --> 00:00:02.000\nBonjour\n").unwrap_err();
    assert!(e.to_string().contains("WEBVTT"), "{e}");
}

#[test]
fn subrip_cues_dashes_and_overrides() {
    let srt = "1\n00:00:01,000 --> 00:00:03,500\n{\\an8}<font color=\"#fff\">Sacha: Le lot deux est prêt.</font>\n\n\
               2\n00:00:04,000 --> 00:00:06,000\nIl manque la recette.\n\n\
               3\n00:00:06,000 --> 00:00:08,000\n- Vraiment ?\n- Oui.\n\n\
               4\nnot a timing line\nignored\n";
    let t = parse(Format::Srt, srt).unwrap();
    assert_eq!(
        said(&t),
        [(Some("Sacha"), "Le lot deux est prêt."), (Some("Sacha"), "Il manque la recette."), (None, "Vraiment ?"), (None, "Oui.")]
    );
    assert_eq!(times(&t)[0], (1.0, 3.5));
}

#[test]
fn a_cue_ending_before_it_starts_ends_at_its_start() {
    let t = parse(Format::Srt, "1\n00:00:05,000 --> 00:00:02,000\nTexte.\n").unwrap();
    assert_eq!(times(&t), [(5.0, 5.0)]);
}

#[test]
fn text_with_names_on_each_line_and_no_time() {
    let txt = "Inès : Bonjour.\nSacha: On commence ?\nOui, allons-y.\n\nNote importante sans nom\n";
    let t = parse(Format::Text, txt).unwrap();
    assert_eq!(
        said(&t),
        [
            (Some("Inès"), "Bonjour."),
            (Some("Sacha"), "On commence ?"),
            (Some("Sacha"), "Oui, allons-y."),
            (Some("Sacha"), "Note importante sans nom"),
        ]
    );
    assert!(t.sentences.iter().all(|s| s.t0.is_none() && s.t1.is_none()));
    // Twelve words at 0.4 s each: under a minute, so a minute.
    assert!(close(t.duration(), 60.0));
}

#[test]
fn text_with_speaker_headers_and_times_is_spread_by_words() {
    // Otter-like: a name and a time, then paragraphs.
    let txt = "Inès Moreau  0:03\nUn deux trois.\nQuatre.\n\nSacha  0:11\nCinq six.\n";
    let t = parse(Format::Text, txt).unwrap();
    assert_eq!(said(&t), [(Some("Inès Moreau"), "Un deux trois."), (Some("Inès Moreau"), "Quatre."), (Some("Sacha"), "Cinq six.")]);
    // Relative to the first time (0:03): 8 s for 4 words, then 2 words at 0.4 s.
    let ts = times(&t);
    assert!(close(ts[0].0, 0.0) && close(ts[0].1, 6.0) && close(ts[1].1, 8.0), "{ts:?}");
    assert!(close(ts[2].0, 8.0) && close(ts[2].1, 8.8), "{ts:?}");
}

#[test]
fn text_with_times_before_names_and_alone() {
    let txt = "[00:00:05] Inès: Bonjour.\n00:00:09 Sacha: Salut.\n(00:12) Inès: Et la suite.\n00:00:20\nSans nom ni heure.\n0:25 - Lou Martin\nMoi aussi.\nLou Martin (0:30): Fin.\n";
    let t = parse(Format::Text, txt).unwrap();
    assert_eq!(
        said(&t),
        [
            (Some("Inès"), "Bonjour."),
            (Some("Sacha"), "Salut."),
            (Some("Inès"), "Et la suite."),
            (Some("Inès"), "Sans nom ni heure."),
            (Some("Lou Martin"), "Moi aussi."),
            (Some("Lou Martin"), "Fin."),
        ]
    );
    let starts: Vec<f64> = times(&t).iter().map(|x| x.0).collect();
    assert_eq!(starts, [0.0, 4.0, 7.0, 15.0, 20.0, 25.0]);
}

#[test]
fn sentences_ending_with_a_time_are_not_speakers() {
    let t = parse(Format::Text, "On se voit à 10:30\nRendez-vous - demain matin\n").unwrap();
    assert_eq!(said(&t), [(None, "On se voit à 10:30"), (None, "Rendez-vous - demain matin")]);
}

#[test]
fn times_going_backwards_are_dropped() {
    let t = parse(Format::Text, "[00:10] Inès: Un.\n[00:05] Sacha: Deux.\n").unwrap();
    assert!(t.sentences.iter().all(|s| s.t0.is_none()));
}

#[test]
fn sentences_before_the_first_time_start_at_zero() {
    let t = parse(Format::Text, "Inès: Un deux.\n[00:10] Sacha: Trois.\n").unwrap();
    assert_eq!(times(&t)[0], (0.0, 10.0));
    assert_eq!(times(&t)[1].0, 10.0);
}

#[test]
fn markdown_is_notes_with_a_title_and_a_transcript_section() {
    let md = "---\ntitle: \"Atelier Hublot\"\ndate: 2026-10-05T14:00:00+02:00\ngranola_id: 0d6c2f1e-made-up\nattendees:\n  - Inès\n---\n\
              # Titre ignoré\n\n## Décisions\n- **On décale** la recette.\n\n## Transcript\n**Me:** On commence ?\n- **Them:** Oui.\n> Inès Moreau: Le lot deux.\n\n\
              ## Actions\n- Sacha relance le fournisseur.\n";
    let t = parse(Format::Markdown, md).unwrap();
    assert_eq!(t.title.as_deref(), Some("Atelier Hublot"));
    assert_eq!(t.started_at, Some("2026-10-05T12:00:00Z".parse().unwrap()));
    assert_eq!(t.external_id.as_deref(), Some("0d6c2f1e-made-up"));
    assert_eq!(said(&t), [(Some("Me"), "On commence ?"), (Some("Them"), "Oui."), (Some("Inès Moreau"), "Le lot deux.")]);
    assert_eq!(t.notes, "# Titre ignoré\n\n## Décisions\n- **On décale** la recette.\n\n## Actions\n- Sacha relance le fournisseur.");
}

#[test]
fn markdown_takes_its_first_heading_as_title_and_ignores_fenced_headings() {
    let t = parse(Format::Markdown, "\n# Point hebdo Cygne\n\n```\n# pas un titre\n## Transcript\n```\nTexte.\n").unwrap();
    assert_eq!(t.title.as_deref(), Some("Point hebdo Cygne"));
    assert!(t.sentences.is_empty());
    assert_eq!(t.notes, "```\n# pas un titre\n## Transcript\n```\nTexte.");
}

#[test]
fn front_matter_dates_without_a_zone_are_local() {
    let tz = jiff::tz::TimeZone::system();
    let local = |s: &str| s.parse::<jiff::civil::DateTime>().unwrap().to_zoned_datetime(tz.clone()).unwrap().timestamp();
    assert_eq!(front_date("2026-10-05 14:30"), Some(local("2026-10-05T14:30")));
    assert_eq!(front_date("2026-10-05"), Some(local("2026-10-05T00:00")));
    assert_eq!(front_date("demain"), None);
}

#[test]
fn nothing_to_import_is_refused() {
    for (format, text) in [
        (Format::Text, "\n \n"),
        (Format::Srt, "1\nno timing\n"),
        (Format::Markdown, "---\ntitle: Vide\n---\n\n"),
        (Format::Vtt, "WEBVTT\n\n"),
    ] {
        let e = parse(format, text).unwrap_err();
        assert!(e.to_string().contains("aucune phrase"), "{format:?}: {e}");
    }
}

#[test]
fn too_many_sentences_are_refused() {
    let txt = "Oui.\n".repeat(MAX_SENTENCES + 1);
    assert!(parse(Format::Text, &txt).unwrap_err().to_string().contains("trop longue"));
    let mut srt = String::new();
    for i in 0..=MAX_SENTENCES {
        srt.push_str(&format!("{i}\n00:00:01,000 --> 00:00:02,000\nOui.\n\n"));
    }
    assert!(parse(Format::Srt, &srt).unwrap_err().to_string().contains("trop longue"));
}

#[test]
fn long_sentences_and_names_are_cut() {
    let t = parse(Format::Text, &format!("Inès: {}\n", "mot ".repeat(3_000))).unwrap();
    assert_eq!(t.sentences[0].text.chars().count(), MAX_SENTENCE_CHARS + 1);
    let vtt = format!("WEBVTT\n\n00:00.000 --> 00:01.000\n<v {}>Oui\n", "N".repeat(100));
    let t = parse(Format::Vtt, &vtt).unwrap();
    assert_eq!(t.sentences[0].speaker.as_ref().unwrap().chars().count(), MAX_SPEAKER_CHARS + 1);
}

#[test]
fn encodings() {
    assert_eq!(decode(b"\xEF\xBB\xBFOui\r\nNon\rFin").unwrap(), "Oui\nNon\nFin");
    let le: Vec<u8> = [0xFF, 0xFE].into_iter().chain("Inès: oui".encode_utf16().flat_map(u16::to_le_bytes)).collect();
    assert_eq!(decode(&le).unwrap(), "Inès: oui");
    let be: Vec<u8> = [0xFE, 0xFF].into_iter().chain("Inès".encode_utf16().flat_map(u16::to_be_bytes)).collect();
    assert_eq!(decode(&be).unwrap(), "Inès");
    // Latin-1 « Inès », odd UTF-16, lone surrogate, binary.
    for bad in [&b"In\xe8s"[..], b"\xFF\xFEa", b"\xFF\xFE\x00\xD8", b"a\0b"] {
        assert!(decode(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn files_are_checked_and_read_bounded() {
    let dir = tempfile::tempdir().unwrap();
    let ok = dir.path().join("Point_Cygne.VTT");
    std::fs::write(&ok, "WEBVTT\n\n00:00.000 --> 00:01.000\nOui\n").unwrap();
    let f = checked(ok.to_str().unwrap()).unwrap();
    assert_eq!((f.format, f.name.as_str()), (Format::Vtt, "Point_Cygne.VTT"));
    assert_eq!(read(&f).unwrap().sentences.len(), 1);
    assert_eq!(title_from_name(&f.name), "Point Cygne");
    assert_eq!(title_from_name("___.txt"), "Transcription importée");

    let refused = |p: &str| format!("{:#}", checked(p).unwrap_err());
    assert!(refused("relatif.vtt").contains("invalide"));
    assert!(refused(dir.path().join("absent.srt").to_str().unwrap()).contains("introuvable"));
    assert!(refused(dir.path().to_str().unwrap()).contains("pas un fichier"));
    let audio = dir.path().join("a.mp3");
    std::fs::write(&audio, b"x").unwrap();
    assert!(refused(audio.to_str().unwrap()).contains("non pris en charge"));
    let empty = dir.path().join("vide.txt");
    std::fs::write(&empty, b"").unwrap();
    assert!(refused(empty.to_str().unwrap()).contains("vide"));
    let huge = dir.path().join("huge.txt");
    std::fs::File::create(&huge).unwrap().set_len(MAX_BYTES + 1).unwrap();
    assert!(refused(huge.to_str().unwrap()).contains("trop volumineuse"));
}

#[test]
fn a_truncated_file_keeps_its_whole_cues() {
    let vtt = "WEBVTT\n\n00:00:01.000 --> 00:00:02.000\n<v Inès>Un.\n\n00:00:02.000 --> 00:0";
    assert_eq!(said(&parse(Format::Vtt, vtt).unwrap()), [(Some("Inès"), "Un.")]);
}

#[test]
fn granola_transcripts_copied_or_exported() {
    // Copied from Granola: turns on one line, separated by runs of spaces.
    let t = parse(Format::Text, "Me: Yeah.  Them: On commence ?   Me: Allons-y, on a dix minutes.\n").unwrap();
    assert_eq!(said(&t), [(Some("Me"), "Yeah."), (Some("Them"), "On commence ?"), (Some("Me"), "Allons-y, on a dix minutes.")]);
    // Written by an exporter to Markdown: wall-clock times, made relative to the first one.
    let md = "# Point Cygne\n\n## Transcript\n**Me** *(09:01:12)*: Shall we start?\n\n**Them** *(09:01:15)*: Sure.\n\n**Inès Moreau** [09:01:20]: Oui.\n";
    let t = parse(Format::Markdown, md).unwrap();
    assert_eq!(said(&t), [(Some("Me"), "Shall we start?"), (Some("Them"), "Sure."), (Some("Inès Moreau"), "Oui.")]);
    assert_eq!(t.sentences.iter().map(|s| s.t0.unwrap()).collect::<Vec<_>>(), [0.0, 3.0, 8.0]);
    // An Otter-like header keeps its double space without being split.
    let t = parse(Format::Text, "Inès Moreau  0:03\nOui.\n").unwrap();
    assert_eq!(said(&t), [(Some("Inès Moreau"), "Oui.")]);
}

#[test]
fn granola_exports_give_their_id_participants_and_header() {
    // Front matter of an exporter to Obsidian.
    let md = "---\ngranola_id: made-up-9\ntitle: \"Weekly Sync\"\ncreated_at: 2026-03-02T09:00:00.000Z\nparticipants:\n  - \"[[Inès Moreau]]\"\n  - Sacha <sacha@exemple.test>\ntags:\n  - person/ines\n---\n# Weekly Sync\nNotes.\n";
    let t = parse(Format::Markdown, md).unwrap();
    assert!(t.granola);
    assert_eq!(t.external_id.as_deref(), Some("made-up-9"));
    assert_eq!(t.participants, ["Inès Moreau", "Sacha"]);
    assert_eq!(t.started_at, Some("2026-03-02T09:00:00Z".parse().unwrap()));
    // A link to the note gives its id; an inline list of attendees.
    let t = parse(Format::Markdown, "---\ngranola_url: https://notes.granola.ai/d/made-up-3/\nattendees: [Lou, \"Inès\"]\n---\nNotes.\n")
        .unwrap();
    assert!(t.granola);
    assert_eq!(t.external_id.as_deref(), Some("made-up-3"));
    assert_eq!(t.participants, ["Lou", "Inès"]);
    // Metadata lines under the title, then a rule.
    let md =
        "# Point Cygne\nDate: 2026-01-24 14:30\nMeeting ID: made-up-5\n---\n## AI-Generated Notes\n- Un.\n## Transcript\n**Me:** Oui.\n";
    let t = parse(Format::Markdown, md).unwrap();
    assert!(!t.granola);
    assert_eq!((t.title.as_deref(), t.external_id.as_deref()), (Some("Point Cygne"), Some("made-up-5")));
    assert!(t.started_at.is_some());
    assert_eq!(t.notes, "## AI-Generated Notes\n- Un.");
    assert_eq!(said(&t), [(Some("Me"), "Oui.")]);
    // A text file's header between rules.
    let txt = "========\nPoint Cygne\nID: made-up-6\nCreated: 2026-01-24T14:00:00Z\nSegments: 2\n========\n[14:00:04] System: Bonjour.\n[14:00:06] You: Salut.\n";
    let t = parse(Format::Text, txt).unwrap();
    assert_eq!((t.title.as_deref(), t.external_id.as_deref()), (Some("Point Cygne"), Some("made-up-6")));
    assert_eq!(said(&t), [(Some("System"), "Bonjour."), (Some("You"), "Salut.")]);
    assert_eq!(times(&t)[1].0, 2.0);
}
