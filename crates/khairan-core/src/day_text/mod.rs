//! The text of a note of the day (#1178): the timed items added at its end, and how two texts of it that two devices
//! wrote apart are put together (`docs/contracts.md` §10, Stamps and merge). Text alone: no database.

use crate::core::MEMO_MAX_BODY_BYTES;
use crate::device_sync::stamp::{DeviceId, Seen, Stamp};
use crate::device_sync::value::Digest;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::ops::Range;

/// The most groups of items an [`Ends`] remembers.
pub(crate) const MOST_GROUPS: usize = 10_000;

/// What a text ends with: the items added at each of these stamps, one group after the other. What comes before them was
/// last edited at `since`; `None`: the note began empty.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Ends {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<Stamp>,
    pub lines: Vec<(Stamp, u32)>,
}

/// The time and the text of a line written by `add_day_note_line`: `- **09:10** text`.
pub(crate) fn timed(line: &str) -> Option<(&str, &str)> {
    let rest = line.strip_prefix("- **")?;
    let time = rest.get(..5)?;
    let b = time.as_bytes();
    let digits = [0, 1, 3, 4].iter().all(|&i| b[i].is_ascii_digit());
    if !digits || b[2] != b':' || time[..2] > *"23" || time[3..] > *"59" {
        return None;
    }
    let text = rest[5..].strip_prefix("**")?;
    (text.is_empty() || text.starts_with(' ')).then_some((time, text))
}

/// Whether the last block of `body` is a list: its last line is an item, or continues one.
fn ends_in_a_list(body: &str) -> bool {
    for line in body.lines().rev() {
        if line.trim().is_empty() {
            continue;
        }
        let s = line.trim_start();
        let digits = s.bytes().take_while(u8::is_ascii_digit).count();
        let item = ["- ", "* ", "+ "].iter().any(|m| s.starts_with(m))
            || (digits > 0 && (s[digits..].starts_with(". ") || s[digits..].starts_with(") ")));
        if item {
            return true;
        }
        if !is_indented(line) {
            return false;
        }
    }
    false
}

fn is_indented(line: &str) -> bool {
    line.starts_with("  ") || line.starts_with('\t')
}

/// `body` without the blank lines it ends with.
fn trim_blank_end(body: &str) -> &str {
    let mut end = body.len();
    while let Some(start) = body[..end].rfind('\n') {
        if !body[start..end].trim().is_empty() {
            break;
        }
        end = start;
    }
    let kept = &body[..end];
    if kept.trim().is_empty() { "" } else { kept }
}

/// `body` with `item` at its end: in the list it ends with, else after a blank line.
pub(crate) fn with_item(body: &str, item: &str) -> String {
    let kept = trim_blank_end(body);
    if kept.is_empty() {
        return item.to_string();
    }
    let sep = if ends_in_a_list(kept) { "\n" } else { "\n\n" };
    format!("{kept}{sep}{item}")
}

/// Where the timed items `text` ends with are, each with the indented lines under it.
fn items(text: &str) -> Vec<Range<usize>> {
    let mut found: Vec<Range<usize>> = Vec::new();
    let mut start = 0;
    for line in text.split('\n') {
        let end = start + line.len();
        if timed(line).is_some() {
            found.push(start..end);
        } else if !line.trim().is_empty() {
            match found.last_mut().filter(|_| is_indented(line)) {
                Some(item) => item.end = end,
                None => found.clear(),
            }
        }
        start = end + 1;
    }
    found
}

/// What [`ends_after`] keeps of a text to know it again: the digest of it without the blank lines it ends with, which a
/// line added to it drops. `None`: it ends with none.
pub(crate) fn kept(text: &str) -> Option<Digest> {
    let trimmed = trim_blank_end(text);
    (trimmed.len() < text.len()).then(|| Digest::of_prefixes(text, &[trimmed.len()]).remove(0))
}

/// What was known of a text before another one took its place.
pub(crate) struct Previous<'a> {
    /// Its digest without the blank lines at its end ([`kept`]).
    pub kept: &'a Digest,
    pub a: Option<&'a Ends>,
    /// When it was given.
    pub s: Stamp,
}

/// What `text`, given at `s` over `previous`, ends with. `None`: nothing is said of it (a text from before the link).
pub(crate) fn ends_after(previous: Option<Previous<'_>>, text: &str, s: Stamp) -> Option<Ends> {
    if s.is_shared() {
        return None;
    }
    let empty = Digest::of_prefixes("", &[0]).remove(0);
    let (was, since, mut lines) = match &previous {
        None => (&empty, None, Vec::new()),
        Some(p) => match p.a {
            Some(a) => (p.kept, a.since, a.lines.clone()),
            None => (p.kept, Some(p.s), Vec::new()),
        },
    };
    let found = items(text);
    // What is left once the last `k` items are taken off, the shortest first.
    let ends: Vec<usize> = found.iter().map(|item| trim_blank_end(&text[..item.start]).len()).chain([trim_blank_end(text).len()]).collect();
    let at = Digest::of_prefixes(text, &ends).iter().rposition(|d| d == was);
    let added = at.map(|at| found.len() - at);
    match added {
        Some(added) if lines.len() < MOST_GROUPS => {
            lines.extend(u32::try_from(added).ok().filter(|&n| n > 0).map(|n| (s, n)));
            Some(Ends { since, lines })
        }
        _ => Some(Ends { since: Some(s), lines: Vec::new() }),
    }
}

/// A text, what it ends with, and what it was written from, itself included.
pub(crate) struct Text<'a> {
    pub text: &'a str,
    pub a: Option<&'a Ends>,
    pub b: &'a Seen,
}

/// Two texts put together.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Merged {
    pub text: String,
    pub a: Option<Ends>,
}

/// A text whose [`Ends`] fit it.
struct Parts<'a> {
    since: Option<Stamp>,
    begins: &'a str,
    groups: BTreeMap<Stamp, Vec<&'a str>>,
}

/// `None`: nothing is said of its end, or what is said does not fit it.
fn parts<'a>(text: &Text<'a>) -> Option<Parts<'a>> {
    let a = text.a?;
    let found = items(text.text);
    let total = a.lines.iter().try_fold(0_usize, |sum, (_, n)| sum.checked_add(usize::try_from(*n).ok()?))?;
    let first = found.len().checked_sub(total)?;
    let begins = found.get(first).map_or(text.text, |item| &text.text[..item.start]);
    let mut rest = found[first..].iter().map(|item| &text.text[item.clone()]);
    let mut groups = BTreeMap::new();
    for &(s, n) in &a.lines {
        let group: Vec<&str> = rest.by_ref().take(usize::try_from(n).ok()?).collect();
        if n == 0 || s.is_shared() || groups.insert(s, group).is_some() {
            return None;
        }
    }
    Some(Parts { since: a.since, begins: trim_blank_end(begins), groups })
}

/// Whether the one that was written from `b`, with the beginning of `of`, knew the beginning of `other`.
fn covers(b: &Seen, of: &Parts<'_>, other: &Parts<'_>) -> bool {
    match other.since {
        None => true,
        // One stamp for two texts, maybe: before the link.
        Some(s) if s.device == DeviceId::BEFORE => of.since == Some(s) && of.begins == other.begins,
        Some(s) => b.covers(s),
    }
}

/// `x` and `y`, neither of which was written from the other, as one text. `None`: both wrote what cannot be put together.
pub(crate) fn merge(x: &Text<'_>, y: &Text<'_>) -> Option<Merged> {
    let merged = by_stamps(x, y).or_else(|| by_texts(x.text, y.text))?;
    (merged.text.len() <= MEMO_MAX_BODY_BYTES).then_some(merged)
}

/// By what each text ends with. `None`: one says nothing of it, or neither knew the other's beginning.
fn by_stamps(x: &Text<'_>, y: &Text<'_>) -> Option<Merged> {
    let (mine, theirs) = (parts(x)?, parts(y)?);
    let begins = match (covers(x.b, &mine, &theirs), covers(y.b, &theirs, &mine)) {
        (true, true) => {
            if (mine.since, mine.begins) >= (theirs.since, theirs.begins) {
                &mine
            } else {
                &theirs
            }
        }
        (true, false) => &mine,
        (false, true) => &theirs,
        (false, false) => return None,
    };
    let mut all: BTreeMap<Stamp, &Vec<&str>> = BTreeMap::new();
    for (of, other, known) in [(&mine, &theirs, y.b), (&theirs, &mine, x.b)] {
        for (&s, group) in &of.groups {
            // One that the other lacks though it knew of it was deleted or edited there.
            if other.groups.contains_key(&s) || !known.covers(s) {
                let kept = all.entry(s).or_insert(group);
                *kept = (*kept).max(group);
            }
        }
    }
    // By the time written: a line may be stamped long after it (the sync was off, the app was closed). Those of one minute
    // keep the order of their stamps.
    let mut all: Vec<(Stamp, &Vec<&str>)> = all.into_iter().collect();
    all.sort_by_key(|(_, group)| group.first().and_then(|item| timed(item)).map(|(at, _)| at));
    let lines: Vec<(Stamp, u32)> = all.iter().map(|(s, group)| (*s, u32::try_from(group.len()).unwrap_or(u32::MAX))).collect();
    let added: Vec<&str> = all.iter().flat_map(|(_, group)| group.iter().copied()).collect();
    let text = if added.is_empty() { begins.begins.to_string() } else { with_item(begins.begins, &added.join("\n")) };
    Some(Merged { text, a: Some(Ends { since: begins.since, lines }) })
}

/// The timed items of `text`, when it holds nothing else.
fn items_alone(text: &str) -> Option<Vec<&str>> {
    let found = items(text);
    let before = found.first().map_or(text, |item| &text[..item.start]);
    before.trim().is_empty().then(|| found.into_iter().map(|item| &text[item]).collect())
}

/// Without stamps: what follows the common beginning of the two, never cut inside an item.
fn by_texts(x: &str, y: &str) -> Option<Merged> {
    let (x, y) = (trim_blank_end(x), trim_blank_end(y));
    let (mine, theirs): (Vec<&str>, Vec<&str>) = (x.split('\n').collect(), y.split('\n').collect());
    let mut common = mine.iter().zip(&theirs).take_while(|(a, b)| a == b).count();
    let goes_on = |line: Option<&&str>| line.is_some_and(|line| is_indented(line) && !line.trim().is_empty());
    while common > 0 && (goes_on(mine.get(common)) || goes_on(theirs.get(common))) {
        common -= 1;
    }
    let after = |text: &str, lines: &[&str]| lines[..common].iter().map(|line| line.len() + 1).sum::<usize>().min(text.len());
    let text = match (items_alone(&x[after(x, &mine)..]), items_alone(&y[after(y, &theirs)..])) {
        (Some(one), Some(two)) => {
            let mut all: Vec<&str> = one.into_iter().chain(two).collect();
            all.sort_unstable_by_key(|item| (timed(item).map(|(at, _)| at), *item));
            all.dedup();
            let start = trim_blank_end(&x[..after(x, &mine)]);
            if all.is_empty() { start.to_string() } else { with_item(start, &all.join("\n")) }
        }
        (Some(alone), None) => with_those_it_lacks(y, &alone),
        (None, Some(alone)) => with_those_it_lacks(x, &alone),
        (None, None) => return None,
    };
    Some(Merged { text, a: None })
}

fn with_those_it_lacks(text: &str, items_of_the_other: &[&str]) -> String {
    let had: std::collections::HashSet<&str> = items(text).into_iter().map(|item| &text[item]).collect();
    let lacks: Vec<&str> = items_of_the_other.iter().copied().filter(|item| !had.contains(item)).collect();
    if lacks.is_empty() { text.to_string() } else { with_item(text, &lacks.join("\n")) }
}

#[cfg(test)]
mod tests;
