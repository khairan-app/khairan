//! Tags of a meeting (issue #1034): a tag is a short label on one line: white space collapsed,
//! without the leading `#` a note vault writes, compared without case ([`key`]).

use std::collections::HashSet;

/// Characters of a tag.
pub const MAX_TAG_CHARS: usize = 40;
/// Tags of a meeting.
pub const MAX_MEETING_TAGS: usize = 30;

/// A tag as kept: control characters and line breaks become spaces, runs of white space a single
/// space, leading `#` removed, both ends trimmed. `None` when nothing is left.
pub fn cleaned(s: &str) -> Option<String> {
    let line = crate::text::single_line(s, usize::MAX);
    let t = line.trim_start_matches('#').trim();
    (!t.is_empty()).then(|| t.to_string())
}

/// What tags are compared by: the tag in lowercase. A meeting has a tag once whatever its case.
pub fn key(tag: &str) -> String {
    tag.to_lowercase()
}

/// Tags read from a `.steno` file, each [`cleaned`]: empty ones, those longer than
/// [`MAX_TAG_CHARS`] and repeats left out (never a reason to refuse the file), then the first
/// [`MAX_MEETING_TAGS`] kept.
pub fn from_file(tags: &[String]) -> Vec<String> {
    let mut out = vec![];
    let mut seen = HashSet::new();
    for t in tags {
        if out.len() >= MAX_MEETING_TAGS {
            break;
        }
        if let Some(t) = cleaned(t)
            && t.chars().count() <= MAX_TAG_CHARS
            && seen.insert(key(&t))
        {
            out.push(t);
        }
    }
    out
}
