#![cfg(test)]
//! A sentence corrected by hand (issue #1025): what everything reads afterwards (search, extracts,
//! exports, `.steno` files, a summary written again), restoring the transcribed text, the
//! end-of-meeting re-transcription and a newer `.steno` file leaving the correction alone. Invented
//! data only.

use super::Core;
use crate::Db;
use crate::db::NewSegment;
use crate::model::*;
use std::time::Duration;

const ID: &str = "2026-11-24-1000-revue-atlas";

fn core_in(lang: &str) -> Core {
    let core = Core::new(Db::open_in_memory().unwrap(), Default::default()).unwrap();
    let mut s = core.settings();
    s.profile.language = lang.into();
    core.save_settings(s).unwrap();
    core
}

fn meeting(status: &str) -> Meeting {
    Meeting {
        id: ID.into(),
        title: Some("Revue Atlas".into()),
        title_source: Some("user".into()),
        started_at: "2026-11-24T10:00:00+01:00".into(),
        ended_at: Some("2026-11-24T10:30:00+01:00".into()),
        status: status.into(),
        confidential: false,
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

/// A meeting of three sentences, the last one said during an aside. Returns them.
fn atlas(core: &Core) -> Vec<Segment> {
    let db = core.db();
    db.insert_meeting(&meeting("done")).unwrap();
    vec![
        say(db, 50.0, "Eux-1", "Le devis de Brindyl arrive vendredi.", false),
        say(db, 58.0, "Moi", "Il faudra le comparer au budget de mars.", false),
        say(db, 92.0, "Moi", "Entre nous, le devis de Brindyl est trop cher.", true),
    ]
}

fn texts(core: &Core) -> Vec<String> {
    core.db().segments(ID, true, false).unwrap().into_iter().map(|s| s.text).collect()
}

#[test]
fn a_corrected_sentence_is_what_search_exports_and_a_new_summary_read() {
    let core = core_in("fr");
    let s = atlas(&core);
    let mut events = core.subscribe();
    let fixed = core.edit_segment(s[0].id, Some("  Le devis de Brindille arrive vendredi.  ")).unwrap();
    assert_eq!(fixed.text, "Le devis de Brindille arrive vendredi.", "trimmed");
    assert_eq!(fixed.original_text.as_deref(), Some("Le devis de Brindyl arrive vendredi."));
    // Its times, speaker and place never change (the kept audio and the extracts rely on them).
    assert_eq!(
        (fixed.t0, fixed.t1, fixed.seq, fixed.ts.as_str(), fixed.speaker.as_str()),
        (s[0].t0, s[0].t1, s[0].seq, s[0].ts.as_str(), "Eux-1")
    );
    // The windows are told, as for a re-transcribed sentence.
    let told = std::iter::from_fn(|| events.try_recv().ok())
        .any(|e| matches!(e, crate::events::CoreEvent::Segment(ref g) if g.id == s[0].id && g.text == fixed.text));
    assert!(told, "steno://segment sent");

    let db = core.db();
    let found = db.search_in("Brindille", 10, None).unwrap();
    assert!(found.iter().any(|h| h.kind == "segment" && h.segment_id == Some(s[0].id)), "{found:?}");
    assert!(db.search_public("Brindille", 10).unwrap().iter().any(|h| h.segment_id == Some(s[0].id)));
    let old = db.search_in("Brindyl", 10, None).unwrap();
    assert!(old.iter().all(|h| h.segment_id != Some(s[0].id)), "the replaced word is no longer found: {old:?}");

    let txt = core.export_meeting_as(ID, "txt").unwrap();
    assert!(txt.contains("Le devis de Brindille arrive vendredi.") && !txt.contains("Brindyl arrive"), "{txt}");
    let file = crate::share::read(&core.export_meeting_file(ID, true, None).unwrap()).unwrap();
    let sent: Vec<&str> = file.meetings[0].segments.iter().map(|s| s.text.as_str()).collect();
    assert_eq!(sent, ["Le devis de Brindille arrive vendredi.", "Il faudra le comparer au budget de mars."], "never the aside");

    // A summary written again reads the transcript as `report::write` does.
    let names = crate::prompts::speaker_names(&db.speakers(ID).unwrap());
    let transcript = crate::prompts::format_transcript(&db.segments(ID, false, false).unwrap(), &names);
    assert!(transcript.contains("Brindille") && !transcript.contains("Brindyl"), "{transcript}");

    // An extract points at the sentence: it shows the correction.
    let e = core.create_extract(ID, &[s[0].id, s[1].id], None, None).unwrap();
    assert_eq!(db.extract(e.id).unwrap().unwrap().sentences[0].text, "Le devis de Brindille arrive vendredi.");
}

#[test]
fn restoring_brings_the_transcribed_text_back() {
    let core = core_in("fr");
    let s = atlas(&core);
    core.edit_segment(s[1].id, Some("Il faudra le comparer au budget d'avril.")).unwrap();
    // A second correction keeps the text it was transcribed with, not the first correction.
    let again = core.edit_segment(s[1].id, Some("Il faudra le comparer au budget de mai.")).unwrap();
    assert_eq!(again.original_text.as_deref(), Some("Il faudra le comparer au budget de mars."));
    let back = core.edit_segment(s[1].id, None).unwrap();
    assert_eq!((back.text.as_str(), back.original_text), ("Il faudra le comparer au budget de mars.", None));
    assert!(core.db().search_in("mai", 10, None).unwrap().is_empty());
    // Writing the transcribed text back is a restore too.
    core.edit_segment(s[1].id, Some("Il faudra le comparer au budget de juin.")).unwrap();
    let same = core.edit_segment(s[1].id, Some("Il faudra le comparer au budget de mars.")).unwrap();
    assert_eq!(same.original_text, None);
    // Restoring a sentence never corrected changes nothing.
    assert_eq!(core.edit_segment(s[0].id, None).unwrap(), s[0]);
}

#[test]
fn an_aside_stays_an_aside_once_corrected() {
    let core = core_in("fr");
    let s = atlas(&core);
    let fixed = core.edit_segment(s[2].id, Some("Entre nous, le devis de Brindille est trop cher.")).unwrap();
    assert!(fixed.private);
    let db = core.db();
    assert!(db.search_public("Brindille", 10).unwrap().iter().all(|h| h.segment_id != Some(s[2].id)));
    assert!(db.segments(ID, false, false).unwrap().iter().all(|x| x.id != s[2].id));
    assert!(!core.export_meeting_as(ID, "txt").unwrap().contains("trop cher"));
}

#[test]
fn a_correction_is_refused_when_empty_too_long_unknown_or_while_listening() {
    let core = core_in("en");
    let s = atlas(&core);
    let err = |id: i64, text: Option<&str>| crate::i18n_messages::localize("en", &core.edit_segment(id, text).unwrap_err().to_string());
    assert_eq!(err(s[0].id, Some(" \n ")), "the sentence is empty: delete it instead");
    let long = "a".repeat(crate::sidecar::MAX_SENTENCE_CHARS + 1);
    assert_eq!(err(s[0].id, Some(&long)), "sentence too long (over 20000 characters)");
    assert_eq!(err(999, Some("Bonjour.")), "sentence not found");
    core.db().set_meeting_status(ID, "live").unwrap();
    assert_eq!(err(s[0].id, Some("Bonjour.")), "the meeting is being listened to: correct the sentence once listening has stopped");
    assert_eq!(texts(&core)[0], "Le devis de Brindyl arrive vendredi.", "unchanged");
}

/// The end-of-meeting re-transcription (or one that finishes after the user corrected a sentence)
/// never undoes a correction; it still rewrites the other sentences.
#[test]
fn re_transcription_keeps_a_hand_correction() {
    let core = core_in("fr");
    let s = atlas(&core);
    core.edit_segment(s[0].id, Some("Le devis de Brindille arrive vendredi.")).unwrap();
    // Which sentences are sent to the sidecar again: `live::tests`.
    let db = core.db();
    assert!(!db.set_segment_text(s[0].id, "Le devis de Brindel arrive vendredi.").unwrap());
    assert!(db.set_segment_text(s[1].id, "Il faudra le comparer au budget de mars prochain.").unwrap());
    assert_eq!(
        texts(&core)[..2],
        ["Le devis de Brindille arrive vendredi.".to_string(), "Il faudra le comparer au budget de mars prochain.".to_string()]
    );
}

/// A newer `.steno` file of an imported meeting rewrites its transcript: the recipient's corrections
/// stay on the sentences the sender did not change; the sender's own change wins on the others.
#[test]
fn a_newer_steno_file_keeps_the_recipients_corrections() {
    let sender = core_in("fr");
    let s = atlas(&sender);
    let bytes = sender.export_meeting_file(ID, true, None).unwrap();
    let recipient = core_in("fr");
    let id = recipient.import_meeting_file(&bytes, None, &Default::default()).unwrap().meeting_id;
    let got = recipient.db().segments(&id, false, false).unwrap();
    recipient.edit_segment(got[0].id, Some("Le devis de Brindille arrive vendredi.")).unwrap();
    recipient.edit_segment(got[1].id, Some("Il faudra le comparer au budget d'avril.")).unwrap();

    // The sender changed its second sentence.
    sender.edit_segment(s[1].id, Some("Il faudra le comparer au budget de mars et d'avril.")).unwrap();
    std::thread::sleep(Duration::from_millis(1100));
    let newer = sender.export_meeting_file(ID, true, None).unwrap();
    let options = crate::share::ImportOptions { update: true, ..Default::default() };
    recipient.import_meeting_file(&newer, None, &options).unwrap();
    let after = recipient.db().segments(&id, false, false).unwrap();
    assert_eq!(after[0].text, "Le devis de Brindille arrive vendredi.");
    assert_eq!(after[0].original_text.as_deref(), Some("Le devis de Brindyl arrive vendredi."), "still restorable");
    assert_eq!((after[1].text.as_str(), after[1].original_text.as_deref()), ("Il faudra le comparer au budget de mars et d'avril.", None));
}
