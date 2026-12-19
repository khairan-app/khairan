//! The fuzzy match of the reference autocomplete (`find_link_targets`): every word typed is the
//! start of a word of the title, compared without case, accents and punctuation
//! (`text::normalize`), with one typo tolerated in one word of 4 characters or more. Written by
//! hand: no dependency.
//!
//! Ported to TypeScript in `app/ui/src/lib/editor/linkMatch.ts`, which narrows the core's last
//! answer as the user types (#1111): a change here changes it there too.

use crate::text::normalize;

/// Shortest query word a typo is tolerated in, in characters.
const MIN_TYPO_CHARS: usize = 4;

/// What the user typed after `[[` or `@`, split into normalized words.
pub(crate) struct LinkQuery {
    words: Vec<Vec<char>>,
}

impl LinkQuery {
    pub(crate) fn new(q: &str) -> LinkQuery {
        LinkQuery { words: normalize(q).split_whitespace().map(|w| w.chars().collect()).collect() }
    }

    /// Whether the query has no word (nothing typed, or only spaces and punctuation): it matches
    /// everything.
    pub(crate) fn is_empty(&self) -> bool {
        self.words.is_empty()
    }

    /// How well `key` (already `text::normalize`d) matches: `Some(0)` when every query word is the
    /// start of some word of `key`; `Some(1)` when one query word of 4 characters or more is, but
    /// for one edit (a character inserted, deleted or replaced, or two neighbours swapped), the
    /// start of a word of `key` one character shorter to one longer than it, and every other query
    /// word is a plain start; `None` otherwise. An empty query matches everything.
    pub(crate) fn score(&self, key: &str) -> Option<u8> {
        let mut typo = false;
        for word in &self.words {
            if key.split_whitespace().any(|k| starts_with(k, word)) {
                continue;
            }
            if typo || word.len() < MIN_TYPO_CHARS || !key.split_whitespace().any(|k| near_start(k, word)) {
                return None;
            }
            typo = true;
        }
        Some(u8::from(typo))
    }
}

/// Whether `word` is the start of `key`.
fn starts_with(key: &str, word: &[char]) -> bool {
    let mut chars = key.chars();
    word.iter().all(|w| chars.next() == Some(*w))
}

/// Whether one edit turns `word` into a start of `key` whose length is that of `word`, one less or
/// one more.
fn near_start(key: &str, word: &[char]) -> bool {
    let key: Vec<char> = key.chars().take(word.len() + 1).collect();
    (word.len().saturating_sub(1)..=word.len() + 1).any(|n| key.get(..n).is_some_and(|start| one_edit(word, start)))
}

/// Whether `a` and `b` are at most one edit apart: an insertion, a deletion, a substitution or the
/// swap of two adjacent characters.
fn one_edit(a: &[char], b: &[char]) -> bool {
    let (short, long) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    let Some(i) = short.iter().zip(long).position(|(x, y)| x != y) else {
        return long.len() - short.len() <= 1;
    };
    match long.len() - short.len() {
        0 => {
            short[i + 1..] == long[i + 1..]
                || (i + 1 < short.len() && short[i] == long[i + 1] && short[i + 1] == long[i] && short[i + 2..] == long[i + 2..])
        }
        1 => short[i..] == long[i + 1..],
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn score(q: &str, title: &str) -> Option<u8> {
        LinkQuery::new(q).score(&normalize(title))
    }

    #[test]
    fn word_prefix_case_and_accents() {
        assert_eq!(score("ines GAR", "Inès Garnier"), Some(0));
        assert_eq!(score("bud cyg", "Point budget Cygne"), Some(0));
        assert_eq!(score("cygne point", "Point budget Cygne"), Some(0));
        // A start of a word, not any part of it.
        assert_eq!(score("get", "Point budget"), None);
        assert_eq!(score("budget nova", "Point budget Cygne"), None);
    }

    #[test]
    fn one_typo_is_tolerated() {
        assert_eq!(score("budjet", "Point budget Cygne"), Some(1));
        assert_eq!(score("bugdet", "Point budget Cygne"), Some(1));
        // A letter missing, or one too many.
        assert_eq!(score("budet", "Point budget Cygne"), Some(1));
        assert_eq!(score("buddget", "Point budget Cygne"), Some(1));
        // Typing goes on past the typo: the start of a longer word.
        assert_eq!(score("garnr", "Inès Garnier"), Some(1));
        assert_eq!(score("budjet cyg", "Point budget Cygne"), Some(1));
        // Two typos, in two words or in one.
        assert_eq!(score("budgte cygen", "Point budget Cygne"), None);
        assert_eq!(score("bjdjet", "Point budget Cygne"), None);
        // No typo in a word of fewer than 4 characters.
        assert_eq!(score("bxd", "Point bud"), None);
        assert_eq!(score("bud", "Point bxd"), None);
    }

    #[test]
    fn empty_query_matches_everything() {
        assert_eq!(score("", "Point budget Cygne"), Some(0));
        assert_eq!(score(" ,; ", ""), Some(0));
        assert_eq!(score("a", ""), None);
    }

    #[derive(serde::Deserialize)]
    struct KeyCase {
        text: String,
        key: String,
    }

    #[derive(serde::Deserialize)]
    struct ScoreCase {
        query: String,
        title: String,
        score: Option<u8>,
    }

    #[derive(serde::Deserialize)]
    struct Cases {
        keys: Vec<KeyCase>,
        scores: Vec<ScoreCase>,
    }

    /// The cases the editor's port and the fake backend run too (`fixtures/link-match/`), so the
    /// three matchers cannot drift apart.
    #[test]
    fn shared_cases() {
        let cases: Cases = serde_json::from_str(include_str!("../../../../fixtures/link-match/cases.json")).unwrap();
        assert!(cases.keys.len() >= 10 && cases.scores.len() >= 30);
        for c in &cases.keys {
            assert_eq!(normalize(&c.text), c.key, "{:?}", c.text);
        }
        for c in &cases.scores {
            assert_eq!(score(&c.query, &c.title), c.score, "{:?} in {:?}", c.query, c.title);
        }
    }

    #[test]
    fn one_edit_counts_swaps_of_neighbours_only() {
        let c = |s: &str| s.chars().collect::<Vec<_>>();
        assert!(one_edit(&c("abcd"), &c("abdc")));
        assert!(one_edit(&c("abcd"), &c("abcd")));
        assert!(one_edit(&c("abcd"), &c("abc")));
        assert!(one_edit(&c("abcd"), &c("xabcd")));
        assert!(!one_edit(&c("abcd"), &c("dbca")));
        assert!(!one_edit(&c("abcd"), &c("ab")));
        assert!(!one_edit(&c("abcd"), &c("bacd x")));
    }
}
