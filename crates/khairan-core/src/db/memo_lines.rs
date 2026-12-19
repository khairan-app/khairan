//! The summary columns of a note (`memos.first_line`, `excerpt`, `title_key`, migration 035),
//! derived from its title and body by the core only.

use super::plain_line::plain_line;
use crate::export::dated_note_title;
use crate::text::{normalize, truncate};

/// Most characters of `first_line` and of `excerpt`: what MCP `list_notes` sends as a note's first
/// line. Cut, no `…`.
const LINE_CHARS: usize = 200;

/// The first two text lines of a note's body, as lists show them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct MemoLines {
    /// [`crate::export::memo_first_line`], cut to 200 characters.
    pub first_line: String,
    /// The next line with text after it, read the same way.
    pub excerpt: String,
}

/// The first two lines of `body` left with text once read as plain text ([`plain_line`], line by
/// line, as [`crate::export::memo_text_title`] reads them), cut to 200 characters. The body is not
/// read past the second one.
pub(crate) fn memo_lines(body: &str) -> MemoLines {
    let mut lines = body.split('\n').map(plain_line).filter(|l| !l.is_empty());
    let mut next = || lines.next().map(|l| l.chars().take(LINE_CHARS).collect::<String>()).unwrap_or_default();
    let first_line = next();
    let excerpt = next();
    MemoLines { first_line, excerpt }
}

/// The key a note's title is compared with (the `[[` note candidates): its title shown, cut to
/// the 120 characters of a link title and normalized. The trimmed title, else `first_line`; a note
/// with neither gets its dated title in both languages, so « Note du 15/12… » and "Note of
/// 2026-12-15…" both match. Not [`crate::text::title_key`] (meeting series).
pub(crate) fn memo_title_key(title: &str, first_line: &str, created_at: &str) -> String {
    let title = title.trim();
    let display = if title.is_empty() { first_line.trim() } else { title };
    if display.is_empty() {
        return normalize(&format!("{} {}", dated_note_title(created_at, "fr"), dated_note_title(created_at, "en")));
    }
    normalize(&truncate(display, crate::core::MAX_TITLE_CHARS))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_line_and_excerpt_skip_blank_lines_and_read_references_as_labels() {
        let l = memo_lines("\n  \n# Point [budget](steno:meeting/m1)\n\n---\n**Suite** du texte\nfin");
        assert_eq!((l.first_line.as_str(), l.excerpt.as_str()), ("Point budget", "Suite du texte"));
    }

    #[test]
    fn lines_are_cut_at_200_characters_without_ellipsis() {
        let l = memo_lines(&format!("{}\n{}", "é".repeat(250), "a".repeat(201)));
        assert_eq!((l.first_line.chars().count(), l.excerpt.chars().count()), (200, 200));
        assert!(!l.first_line.ends_with('…'));
    }

    #[test]
    fn title_key_uses_the_title_then_the_first_line_then_both_dated_titles() {
        assert_eq!(memo_title_key(" Idée Hublot ", "x", "2026-12-15T10:42:00+01:00"), "idee hublot");
        assert_eq!(memo_title_key("", "Point budget", "2026-12-15T10:42:00+01:00"), "point budget");
        let k = memo_title_key("", "", "2026-12-15T10:42:00+01:00");
        // `text::normalize` keeps hyphens (as in a `[[` query typed `2026-12-15`).
        assert!(k.starts_with("note du 15 12 2026") && k.contains("note of 2026-12-15"), "{k}");
    }
}
