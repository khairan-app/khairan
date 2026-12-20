//! Tags of a meeting (issue #1034): typed by the user (`set_meeting_tags`, `tag_meetings`, a tag
//! filter), or brought by a `.steno` file. A tag is a short label on one line: white space
//! collapsed, without the leading `#` a note vault writes, compared without case ([`key`]).

use anyhow::{Result, anyhow};
use std::collections::HashSet;

/// Characters of a tag.
pub(crate) const MAX_TAG_CHARS: usize = 40;
/// Tags of a meeting.
pub(crate) const MAX_MEETING_TAGS: usize = 30;

/// A tag as kept: control characters and line breaks become spaces, runs of white space a single
/// space, leading `#` removed, both ends trimmed. `None` when nothing is left.
pub(crate) fn cleaned(s: &str) -> Option<String> {
    let line = super::text::single_line(s, usize::MAX);
    let t = line.trim_start_matches('#').trim();
    (!t.is_empty()).then(|| t.to_string())
}

/// What tags are compared by: the tag in lowercase. A meeting has a tag once whatever its case.
pub(crate) fn key(tag: &str) -> String {
    tag.to_lowercase()
}

/// The key of a tag filter (`tag` of a meeting list, a search or `search_meetings`); `None` when
/// the filter is empty once cleaned (no filter).
pub(crate) fn filter_key(s: &str) -> Option<String> {
    cleaned(s).map(|t| key(&t))
}

/// Tags typed by the user, each [`cleaned`]; empty ones and repeats (same [`key`]) left out, each
/// kept where it first appears.
///
/// # Errors
///
/// Refuses a tag of more than [`MAX_TAG_CHARS`] characters once cleaned, and more than
/// [`MAX_MEETING_TAGS`] tags once repeats are left out.
pub(crate) fn checked(tags: &[String]) -> Result<Vec<String>> {
    checked_on(tags, false)
}

/// [`checked`] for the tags of a memo: the same rules, and « trop d'étiquettes sur une note ».
pub(crate) fn checked_memo(tags: &[String]) -> Result<Vec<String>> {
    checked_on(tags, true)
}

/// [`checked`], naming what carries the tags (a memo or a meeting) when there are too many.
fn checked_on(tags: &[String], memo: bool) -> Result<Vec<String>> {
    let mut out = vec![];
    let mut seen = HashSet::new();
    for t in tags {
        let Some(t) = cleaned(t) else { continue };
        if t.chars().count() > MAX_TAG_CHARS {
            return Err(anyhow!("étiquette trop longue (plus de {MAX_TAG_CHARS} caractères)"));
        }
        if seen.insert(key(&t)) {
            out.push(t);
        }
    }
    if out.len() > MAX_MEETING_TAGS {
        return Err(if memo {
            anyhow!("trop d'étiquettes sur une note (plus de {MAX_MEETING_TAGS})")
        } else {
            anyhow!("trop d'étiquettes sur une réunion (plus de {MAX_MEETING_TAGS})")
        });
    }
    Ok(out)
}

/// Tags read from a `.steno` file, each [`cleaned`]: empty ones, those longer than
/// [`MAX_TAG_CHARS`] and repeats left out (never a reason to refuse the file), then the first
/// [`MAX_MEETING_TAGS`] kept.
pub(crate) fn from_file(tags: &[String]) -> Vec<String> {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n_messages::localize;

    #[test]
    fn a_tag_is_one_trimmed_line_without_its_hash() {
        assert_eq!(cleaned("  à   relire\n").as_deref(), Some("à relire"));
        assert_eq!(cleaned("#incident").as_deref(), Some("incident"));
        assert_eq!(cleaned("## Recrutement 2027 ").as_deref(), Some("Recrutement 2027"));
        assert_eq!(cleaned("a\u{1b}[2Jb").as_deref(), Some("a [2Jb"));
        assert_eq!(cleaned(" # \t"), None);
        assert_eq!(key("À Relire"), "à relire");
        assert_eq!(filter_key(" #Incident "), Some("incident".into()));
        assert_eq!(filter_key("  "), None);
    }

    #[test]
    fn typed_tags_are_deduplicated_and_bounded() {
        let typed = ["Incident", " incident", "", "#à relire", "INCIDENT"].map(String::from);
        assert_eq!(checked(&typed).unwrap(), ["Incident", "à relire"]);
        let long = "x".repeat(MAX_TAG_CHARS + 1);
        let err = checked(&[long]).unwrap_err().to_string();
        assert_eq!(err, "étiquette trop longue (plus de 40 caractères)");
        assert_eq!(localize("en", &err), "tag too long (over 40 characters)");
        assert!(checked(&["x".repeat(MAX_TAG_CHARS)]).is_ok());
        let many: Vec<String> = (0..=MAX_MEETING_TAGS).map(|i| format!("t{i}")).collect();
        let err = checked(&many).unwrap_err().to_string();
        assert_eq!(err, "trop d'étiquettes sur une réunion (plus de 30)");
        assert_eq!(localize("en", &err), "too many tags on a meeting (over 30)");
        assert_eq!(checked(&many[..MAX_MEETING_TAGS]).unwrap().len(), MAX_MEETING_TAGS);
    }

    #[test]
    fn a_file_s_tags_are_cleaned_never_refused() {
        let mut file: Vec<String> = vec!["Nova".into(), "nova".into(), "y".repeat(MAX_TAG_CHARS + 1), " ".into(), "\n#revue\n".into()];
        assert_eq!(from_file(&file), ["Nova", "revue"]);
        file.extend((0..100).map(|i| format!("t{i}")));
        assert_eq!(from_file(&file).len(), MAX_MEETING_TAGS);
    }
}
