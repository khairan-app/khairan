//! The answer of an agent asked to translate numbered sentences (#1028): one line `[n] translation`
//! per sentence. Contract: `docs/contracts.md` §9.

use super::text::single_line;
use std::sync::LazyLock;

/// Longest answer read: several times the largest request.
const MAX_ANSWER_BYTES: usize = 256 * 1024;

static LINE: LazyLock<regex::Regex> = LazyLock::new(|| {
    #[expect(clippy::expect_used, reason = "a constant pattern")]
    regex::Regex::new(r"^\[(\d{1,6})\](.*)$").expect("valid pattern")
});

/// The longest translation of a sentence of `source`: far more than any language needs.
fn longest(source: &str) -> usize {
    source.len() * 4 + 200
}

/// The translation of each of `sources`, the sentences numbered from 1 in the request, as `answer`
/// gives them; `None` for one it leaves out or leaves empty.
///
/// Nothing is taken from an answer whose numbers cannot be trusted, since a translation could then
/// be kept beside another sentence: a number added or repeated, a line without a number (a
/// translation on several lines, words around the lines), a translation far longer than its
/// sentence, or the last number missing (a sentence merged with another shifts the numbers).
pub(crate) fn numbered_sentences(answer: &str, sources: &[&str]) -> Vec<Option<String>> {
    read(answer, sources).unwrap_or_else(|| vec![None; sources.len()])
}

fn read(answer: &str, sources: &[&str]) -> Option<Vec<Option<String>>> {
    if answer.len() > MAX_ANSWER_BYTES {
        return None;
    }
    let mut out: Vec<Option<String>> = vec![None; sources.len()];
    let mut seen = vec![false; sources.len()];
    for line in answer.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let captures = LINE.captures(line)?;
        let at = captures[1].parse::<usize>().ok()?.checked_sub(1)?;
        let source = sources.get(at)?;
        if std::mem::replace(seen.get_mut(at)?, true) || captures[2].len() > longest(source) {
            return None;
        }
        let text = single_line(&captures[2], usize::MAX);
        *out.get_mut(at)? = (!text.is_empty()).then_some(text);
    }
    (seen.last() == Some(&true)).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_are_read_by_their_number() {
        let got = numbered_sentences("[2]  two\u{7} \n\n[1] one\n[3]", &["a", "b", "c"]);
        assert_eq!(got, [Some("one".into()), Some("two".into()), None]);
    }

    #[test]
    fn an_answer_that_cannot_be_trusted_gives_nothing() {
        let long = "y".repeat(205);
        for answer in ["", "[1] a", "[1] a\n[2] b\n[3] c", "[2] b\n[2] b", "[0] a\n[2] b", "[1] a\nb\n[2] c", &format!("[1] {long}\n[2] b")]
        {
            assert_eq!(numbered_sentences(answer, &["a", "b"]), [None, None], "{answer:?}");
        }
    }
}
