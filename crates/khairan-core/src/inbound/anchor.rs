//! Places in a transcript that an agent's answer points to (issue #1030): the time of one of the
//! lines it was sent, as the transcript shows it (`12:34`, `1:02:03`). A time is only ever matched
//! to a line that was sent, so it can never point to an aside or an echo (they are never sent), nor
//! to a sentence of another meeting. A time that is not one of those lines points nowhere: what
//! holds it is dropped (`docs/contracts.md` §9, Summary JSON block).

use crate::prompts::TranscriptLine;

/// Seconds of a time written by an agent: `mm:ss`, `h:mm:ss` or `hh:mm:ss`, in square brackets or
/// not, white space around ignored. Minutes and seconds have two digits and are below 60; `None`
/// for anything else (a range, a word, a negative or a fractional time).
pub(crate) fn seconds(at: &str) -> Option<u64> {
    let t = at.trim();
    let t = t.strip_prefix('[').and_then(|r| r.strip_suffix(']')).unwrap_or(t).trim();
    if t.len() > 12 {
        return None;
    }
    let parts: Vec<&str> = t.split(':').collect();
    let number =
        |p: &str| (!p.is_empty() && p.len() <= 3 && p.bytes().all(|b| b.is_ascii_digit())).then(|| p.parse::<u64>().ok()).flatten();
    let sixty = |p: &str| (p.len() == 2).then(|| number(p)).flatten().filter(|n| *n < 60);
    match parts.as_slice() {
        [m, s] => Some(number(m)? * 60 + sixty(s)?),
        [h, m, s] => Some(number(h)? * 3600 + sixty(m)? * 60 + sixty(s)?),
        _ => None,
    }
}

/// The first line sent at the time `at` (see [`seconds`]), `None` when no line starts then.
pub(crate) fn line_at(lines: &[TranscriptLine], at: &str) -> Option<usize> {
    let s = seconds(at)?;
    lines.iter().position(|l| l.second() == s)
}

/// The sentences of the passage from the line at `from` to the line at `to` (the same line when
/// `to` is `None`), both included: `None` when either time points nowhere, when `to` comes before
/// `from`, or when the passage holds more than `max` sentences.
pub(crate) fn passage(lines: &[TranscriptLine], from: &str, to: Option<&str>, max: usize) -> Option<Vec<i64>> {
    let start = line_at(lines, from)?;
    let end = match to.map(str::trim).filter(|t| !t.is_empty()) {
        Some(to) => line_at(lines, to)?,
        None => start,
    };
    if end < start {
        return None;
    }
    let ids: Vec<i64> = lines[start..=end].iter().flat_map(|l| l.segments.iter().copied()).collect();
    (!ids.is_empty() && ids.len() <= max).then_some(ids)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(t0: f64, segments: &[i64]) -> TranscriptLine {
        TranscriptLine { t0, who: "Eux-1".into(), text: "…".into(), segments: segments.to_vec() }
    }

    #[test]
    fn times_are_read_as_the_transcript_writes_them() {
        assert_eq!(seconds("12:34"), Some(754));
        assert_eq!(seconds(" [00:05] "), Some(5));
        assert_eq!(seconds("1:02:03"), Some(3723));
        assert_eq!(seconds("01:02:03"), Some(3723));
        assert_eq!(seconds("75:10"), Some(4510), "minutes past the hour, as a small model may write them");
        for wrong in ["", "12", "12:3", "12:60", "1:60:00", "-1:00", "1.5:00", "12:34:56:78", "abc", "12:34 - 13:00", "[12:34", "１２:３４"]
        {
            assert_eq!(seconds(wrong), None, "{wrong:?}");
        }
    }

    #[test]
    fn a_time_points_to_the_first_line_sent_then_or_nowhere() {
        let lines = [line(4.2, &[1, 2]), line(65.9, &[4]), line(65.1, &[5]), line(3700.0, &[9])];
        assert_eq!(line_at(&lines, "00:04"), Some(0));
        assert_eq!(line_at(&lines, "01:05"), Some(1), "two lines in the same second: the first one");
        assert_eq!(line_at(&lines, "1:01:40"), Some(3));
        // Sentence 3 is an aside: it was never sent, so no time points to it.
        assert_eq!(line_at(&lines, "00:30"), None);
        assert_eq!(line_at(&lines, "nowhere"), None);
    }

    #[test]
    fn a_passage_runs_from_one_line_to_another() {
        let lines = [line(4.0, &[1, 2]), line(10.0, &[4]), line(20.0, &[5, 6]), line(30.0, &[7])];
        assert_eq!(passage(&lines, "00:10", Some("00:20"), 10), Some(vec![4, 5, 6]));
        assert_eq!(passage(&lines, "00:04", None, 10), Some(vec![1, 2]));
        assert_eq!(passage(&lines, "00:04", Some(" "), 10), Some(vec![1, 2]));
        assert_eq!(passage(&lines, "00:20", Some("00:10"), 10), None, "backwards");
        assert_eq!(passage(&lines, "00:10", Some("00:11"), 10), None, "its end points nowhere");
        assert_eq!(passage(&lines, "00:04", Some("00:30"), 4), None, "too long");
    }
}
