//! A question that goes from one device of the user to another, and its answer (`device_sync::questions`,
//! `docs/contracts.md` §10, Questions asked of a computer). The device that puts it cuts it to the same measure before.

use super::super::links::valid_uid;
use super::super::text::fitted_line;
use super::MAX_TITLE_CHARS;
use super::shape::{Shape, is_of};
use crate::device_sync::questions::{Answer, Question};
use anyhow::{Result, bail};

/// Characters of a question.
pub(crate) const MAX_QUESTION_CHARS: usize = 2_000;
/// Characters of what was said in its meeting.
pub(crate) const MAX_SAID_CHARS: usize = 200_000;
/// Characters of the user's notes of the meeting, and of its summary.
pub(crate) const MAX_PAGE_CHARS: usize = 40_000;
/// Questions answered before it.
pub(crate) const MAX_BEFORE: usize = 5;
/// The longest a question may have waited, in seconds: a month.
const MAX_AGO: u32 = 30 * 24 * 3_600;
/// Characters of an answer.
pub(crate) const MAX_ANSWER_CHARS: usize = 100_000;

/// [`measured`] of a question. `None`: it has no name.
pub(crate) fn question(question: Question) -> Option<Question> {
    valid_uid(&question.id).then(|| measured(question))
}

/// `question`, with what goes with it cut to its measure, and without what is not what it says. Its own text is left as it
/// is: cut, it would be another question.
pub(crate) fn measured(mut question: Question) -> Question {
    let about = &mut question.meeting;
    about.uid = about.uid.take().filter(|uid| valid_uid(uid));
    about.project = about.project.take().filter(|uid| valid_uid(uid));
    about.title = fitted_line(&about.title, MAX_TITLE_CHARS).unwrap_or_default();
    if !Shape::Instant.fits(&about.started_at.as_str().into()) {
        about.started_at.clear();
    }
    if let Some(end) = end_of(&about.transcript, MAX_SAID_CHARS) {
        about.transcript = end.to_string();
        about.cut = true;
    }
    cut(&mut about.notes, MAX_PAGE_CHARS);
    cut(&mut about.report, MAX_PAGE_CHARS);
    about.ago = about.ago.min(MAX_AGO);
    let before = &mut question.before;
    before.drain(..before.len().saturating_sub(MAX_BEFORE));
    for one in before {
        cut(&mut one.question, MAX_QUESTION_CHARS);
        cut(&mut one.answer, MAX_QUESTION_CHARS);
    }
    question
}

/// Refuses a question that is too long to be put.
pub(crate) fn fits(text: &str) -> Result<()> {
    if !is_of(text, MAX_QUESTION_CHARS) {
        bail!("question trop longue ({MAX_QUESTION_CHARS} caractères au plus)");
    }
    Ok(())
}

/// `answer`, cut to its measure.
pub(crate) fn answer(mut answer: Answer) -> Answer {
    cut(&mut answer.text, MAX_ANSWER_CHARS);
    answer
}

/// Keeps the first `max` characters of `s`.
fn cut(s: &mut String, max: usize) {
    if let Some((end, _)) = s.char_indices().nth(max) {
        s.truncate(end);
    }
}

/// The end of `s`, of `max` characters at most, from the start of a line. `None`: it is not longer.
fn end_of(s: &str, max: usize) -> Option<&str> {
    if is_of(s, max) {
        return None;
    }
    let (from, _) = s.char_indices().rev().nth(max.saturating_sub(1))?;
    let end = s.get(from..)?;
    Some(end.split_once('\n').map_or(end, |(_, whole)| whole))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device_sync::questions::{About, Before, State};

    const UID: &str = "0b9d7c1a-52e6-4a0c-9f2b-6d5c1e7a8f30";

    fn asked() -> Question {
        Question {
            id: UID.into(),
            text: "Qui vérifie les freins ?".into(),
            lang: "fr".into(),
            meeting: About {
                yours: true,
                ago: MAX_AGO,
                uid: Some(UID.into()),
                project: Some(UID.into()),
                title: "Point client Hublot".into(),
                started_at: "2026-12-01T08:30:00Z".into(),
                live: true,
                at: Some(6),
                transcript: "[00:04] Sophie : Bonjour.\n[00:09] Moi : Bonjour.".into(),
                cut: false,
                notes: "- Freins".into(),
                report: "# Hublot".into(),
            },
            before: vec![Before { question: "Et la suite ?".into(), answer: "Lundi.".into() }],
        }
    }

    #[test]
    fn a_question_as_a_phone_puts_it_is_kept_whole() {
        let whole = |q: Question| assert!(question(q.clone()) == Some(q));
        whole(asked());
        let mut long = asked();
        long.meeting.title = "é".repeat(MAX_TITLE_CHARS);
        long.meeting.transcript = "é".repeat(MAX_SAID_CHARS);
        long.meeting.notes = "é".repeat(MAX_PAGE_CHARS);
        long.meeting.report = "é".repeat(MAX_PAGE_CHARS);
        long.before = vec![Before { question: "é".repeat(MAX_QUESTION_CHARS), answer: "é".repeat(MAX_QUESTION_CHARS) }; MAX_BEFORE];
        whole(long);
        // Whoever answers it refuses one that is too long.
        whole(Question { text: "é".repeat(MAX_QUESTION_CHARS + 1), ..asked() });
    }

    #[test]
    fn what_goes_with_it_is_cut_to_its_measure() {
        let mut long = asked();
        long.meeting.ago = u32::MAX;
        long.meeting.title = "é\n".repeat(MAX_TITLE_CHARS);
        long.meeting.notes = format!("{}!", "é".repeat(MAX_PAGE_CHARS));
        long.meeting.report = long.meeting.notes.clone();
        long.before = (0..9).map(|n| Before { question: n.to_string(), answer: "é".repeat(MAX_QUESTION_CHARS + 1) }).collect();
        let kept = question(long).unwrap();
        assert_eq!((kept.meeting.title.chars().count(), kept.meeting.ago), (MAX_TITLE_CHARS, MAX_AGO));
        assert!(!kept.meeting.title.contains('\n') && kept.meeting.title.ends_with('…'));
        assert!(kept.meeting.notes == "é".repeat(MAX_PAGE_CHARS) && kept.meeting.report == kept.meeting.notes);
        // The last ones.
        assert_eq!(kept.before.iter().map(|b| b.question.as_str()).collect::<Vec<_>>(), ["4", "5", "6", "7", "8"]);
        assert!(kept.before.iter().all(|b| b.answer == "é".repeat(MAX_QUESTION_CHARS)));
        assert!(!kept.meeting.cut);
        assert!(question(kept.clone()) == Some(kept), "cut once and for all");
    }

    #[test]
    fn a_long_transcript_keeps_its_end_and_says_so() {
        let line = "[10:00] Inès : après l'été.\n";
        let mut long = asked();
        long.meeting.transcript = format!("[00:00] Moi : le début.\n{}[59:59] Moi : la fin.", line.repeat(MAX_SAID_CHARS / 20));
        let kept = question(long).unwrap();
        let said = &kept.meeting.transcript;
        assert!(kept.meeting.cut && said.starts_with(line) && said.ends_with("\n[59:59] Moi : la fin."));
        let length = said.chars().count();
        assert!(length <= MAX_SAID_CHARS && length > MAX_SAID_CHARS - 2 * line.len(), "{length}");
        // Of one line, the end of it.
        let mut one = asked();
        one.meeting.transcript = format!("a{}", "é".repeat(MAX_SAID_CHARS));
        assert!(question(one).unwrap().meeting.transcript == "é".repeat(MAX_SAID_CHARS));
    }

    #[test]
    fn what_is_not_what_it_says_is_left_out() {
        let mut odd = asked();
        odd.meeting.uid = Some("3".into());
        odd.meeting.project = Some("../projet".into());
        odd.meeting.started_at = "hier".into();
        let expected = About { uid: None, project: None, started_at: String::new(), ..asked().meeting };
        assert!(question(odd).unwrap().meeting == expected);
        for id in ["", "3", "steno:meeting/12"] {
            assert!(question(Question { id: id.into(), ..asked() }).is_none(), "{id}");
        }
    }

    #[test]
    fn an_answer_is_cut_to_its_measure() {
        let long = Answer { id: UID.into(), state: State::Done, text: "é".repeat(MAX_ANSWER_CHARS + 5) };
        assert!(answer(long.clone()) == Answer { text: "é".repeat(MAX_ANSWER_CHARS), ..long });
    }
}
