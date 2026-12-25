//! The file format of a linked folder (pure: no I/O): one Markdown file per note, with a YAML
//! front matter whose keys `khairan_id`, `title`, `created`, `updated` and `tags` Khairan owns and
//! whose other lines it keeps verbatim. No YAML crate: the hand-written reader of the import
//! (`memo_import`), without its rules for a first heading or unknown keys (a synced file is read
//! back exactly as written).

use crate::export::vault::{safe_title, yaml};
use crate::inbound::file_name::distinct;
use crate::inbound::links::{address, file_references, references, rewrite_file_references, rewrite_references};
use crate::memo_import::{decode_text, parse_date_to_rfc3339, parse_inline_tags, unquote};
use std::collections::{HashMap, HashSet, VecDeque};

/// What a file of a linked folder says.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct DiskNote {
    /// `khairan_id`, when it is a valid UUID (lowercase).
    pub uid: Option<String>,
    /// The `title:` key, when there is one.
    pub title: Option<String>,
    /// `created` (else `date`), RFC 3339.
    pub created: Option<String>,
    /// `updated`, RFC 3339.
    pub updated: Option<String>,
    pub tags: Vec<String>,
    /// Every other front-matter line, verbatim and in order (indented continuations included).
    pub extras: Vec<String>,
    /// The text after the front matter, as it is.
    pub body: String,
    pub has_front_matter: bool,
}

/// The front matter of `text`: its lines (without line ends) and where the body starts; `None`
/// when `text` does not open with `---` or never closes it (`---` or `...`).
fn front_matter(text: &str) -> Option<(Vec<&str>, usize)> {
    let mut lines = text.split_inclusive('\n');
    let first = lines.next()?;
    if first.trim_end_matches(['\n', '\r', ' ', '\t']) != "---" || !first.ends_with('\n') {
        return None;
    }
    let mut offset = first.len();
    let mut out = Vec::new();
    for raw in lines {
        let line = raw.strip_suffix('\n').unwrap_or(raw);
        let line = line.strip_suffix('\r').unwrap_or(line);
        let t = line.trim_end_matches([' ', '\t']);
        offset += raw.len();
        if t == "---" || t == "..." {
            return Some((out, offset));
        }
        out.push(line);
    }
    None
}

/// The key of a top-level `key: value` line, lowercase, with its value.
fn key_value(line: &str) -> Option<(String, &str)> {
    if line.starts_with([' ', '\t']) || line.trim_start().starts_with('#') {
        return None;
    }
    let (k, v) = line.split_once(':')?;
    Some((k.trim().to_ascii_lowercase(), v.trim()))
}

fn valid_uid(raw: &str) -> Option<String> {
    let v = unquote(raw);
    uuid::Uuid::parse_str(v.trim()).ok().map(|u| u.to_string())
}

/// Reads a file of a linked folder (decoded as the import: BOM, UTF-16, Windows-1252, `\r\n`).
pub(crate) fn parse_file(bytes: &[u8]) -> DiskNote {
    let text = decode_text(bytes);
    let Some((lines, body_start)) = front_matter(&text) else {
        return DiskNote { body: text, ..Default::default() };
    };
    let mut n = DiskNote { has_front_matter: true, body: text[body_start..].to_string(), ..Default::default() };
    let mut date = None;
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        if line.trim().is_empty() {
            i += 1;
            continue;
        }
        if let Some((key, val)) = key_value(line) {
            let owned = match key.as_str() {
                // The first valid id is the file's; another valid one is dropped (a file has one
                // id), an invalid one kept as a comment (its text is not lost, and the key stays
                // single).
                "khairan_id" => match valid_uid(val) {
                    Some(u) => {
                        n.uid.get_or_insert(u);
                        true
                    }
                    None if val.is_empty() => true,
                    None => {
                        n.extras.push(format!("# {line}"));
                        true
                    }
                },
                "title" => {
                    n.title = Some(unquote(val));
                    true
                }
                // A date that does not parse stays as written (and Khairan writes none over it).
                "created" | "updated" => match parse_date_to_rfc3339(&unquote(val)) {
                    Some(d) => {
                        let slot = if key == "created" { &mut n.created } else { &mut n.updated };
                        slot.get_or_insert(d);
                        true
                    }
                    None => false,
                },
                "tags" if !val.is_empty() => {
                    n.tags.extend(parse_inline_tags(val));
                    true
                }
                "tags" => {
                    i += 1;
                    while let Some(sub) = lines.get(i) {
                        let st = sub.trim();
                        if let Some(item) = st.strip_prefix("- ") {
                            let v = unquote(item);
                            if !v.trim().is_empty() {
                                n.tags.push(v);
                            }
                        } else if !(st.is_empty() || st == "-") {
                            break;
                        }
                        i += 1;
                    }
                    continue;
                }
                "date" => {
                    date = parse_date_to_rfc3339(&unquote(val));
                    false
                }
                _ => false,
            };
            if owned {
                i += 1;
                continue;
            }
        }
        // Not owned: this line and its indented continuations, verbatim.
        n.extras.push(line.to_string());
        i += 1;
        while let Some(next) = lines.get(i).filter(|l| l.starts_with([' ', '\t'])) {
            n.extras.push((*next).to_string());
            i += 1;
        }
    }
    if n.created.is_none() {
        n.created = date;
    }
    n
}

/// What [`render_file`] writes.
#[derive(Debug, Clone)]
pub(crate) struct RenderInput<'a> {
    pub uid: &'a str,
    pub title: &'a str,
    /// Write a `title:` key (the file had one).
    pub title_key: bool,
    pub created: &'a str,
    pub updated: &'a str,
    pub tags: &'a [String],
    /// Lines kept from the file, verbatim (`\n` between them).
    pub extras: &'a str,
    pub body: &'a str,
}

/// Whether the kept lines `extras` hold the top-level key `key`.
fn has_key(extras: &str, key: &str) -> bool {
    extras.lines().any(|l| key_value(l).is_some_and(|(k, _)| k == key))
}

/// The file of a note: the owned keys first, then the kept lines, then the body as stored.
pub(crate) fn render_file(r: &RenderInput<'_>) -> String {
    let mut out = String::with_capacity(r.body.len() + 256);
    out.push_str("---\n");
    out.push_str(&format!("khairan_id: {}\n", r.uid));
    if r.title_key {
        out.push_str(&format!("title: {}\n", yaml(r.title)));
    }
    // A date the file holds and that does not parse is kept among its other lines instead.
    for (key, value) in [("created", r.created), ("updated", r.updated)] {
        if !has_key(r.extras, key) {
            out.push_str(&format!("{key}: {value}\n"));
        }
    }
    if !r.tags.is_empty() {
        out.push_str("tags:\n");
        for t in r.tags {
            out.push_str(&format!("  - {}\n", yaml(t)));
        }
    }
    let extras = r.extras.trim_end_matches('\n');
    if !extras.is_empty() {
        out.push_str(extras);
        out.push('\n');
    }
    out.push_str("---\n");
    out.push_str(r.body);
    out
}

/// `text` with `khairan_id: <uid>` as the first line of its front matter, or a new front matter
/// holding only it on top. Any other id line goes: an invalid one is kept as a comment (as
/// [`parse_file`] reads it), a valid one dropped (a file has one id, the first valid one).
/// Nothing else changes (its line ends are followed).
pub(crate) fn insert_uid(text: &str, uid: &str) -> String {
    let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let (bom, rest) = match text.strip_prefix('\u{FEFF}') {
        Some(rest) => ("\u{FEFF}", rest),
        None => ("", text),
    };
    let line = format!("khairan_id: {uid}{nl}");
    let Some((lines, _)) = front_matter(rest) else {
        return format!("{bom}---{nl}{line}---{nl}{rest}");
    };
    let first = rest.find('\n').map_or(rest.len(), |i| i + 1);
    let mut out = format!("{bom}{}{line}", &rest[..first]);
    let mut offset = first;
    for l in &lines {
        let raw_len = rest[offset..].find('\n').map_or(rest.len() - offset, |i| i + 1);
        let raw = &rest[offset..offset + raw_len];
        match key_value(l) {
            Some((k, v)) if k == "khairan_id" => {
                if !v.is_empty() && valid_uid(v).is_none() {
                    out.push_str("# ");
                    out.push_str(raw);
                }
            }
            _ => out.push_str(raw),
        }
        offset += raw_len;
    }
    out.push_str(&rest[offset..]);
    out
}

/// How a file system that ignores case and Unicode forms (macOS, Windows) compares a name: NFC,
/// lowercase.
pub(crate) fn name_key(name: &str) -> String {
    use unicode_normalization::{IsNormalized, UnicodeNormalization, is_nfc_quick};
    // A pass compares thousands of names: most are ASCII, or already NFC, and skip composing.
    if name.is_ascii() {
        return name.to_ascii_lowercase();
    }
    match is_nfc_quick(name.chars()) {
        IsNormalized::Yes => name.to_lowercase(),
        IsNormalized::No | IsNormalized::Maybe => name.nfc().collect::<String>().to_lowercase(),
    }
}

/// The file name of a note: its title (else what names it in the lists) made safe, `.md`, distinct
/// from `taken` (lowercase names: macOS and Windows compare without case); `note.md` when nothing
/// is left of it.
pub(crate) fn note_file_name(title: &str, display_title: &str, taken: &mut HashSet<String>) -> String {
    use unicode_normalization::UnicodeNormalization;
    let base = if title.trim().is_empty() { display_title } else { title };
    let safe = safe_title(&base.nfc().collect::<String>());
    let safe = if safe.is_empty() { "note".to_string() } else { safe };
    distinct(&format!("{safe}.md"), taken)
}

/// The name that a note titled `title` gives its file, as [`name_key`] compares names, without its extension.
pub(crate) fn named_after(title: &str) -> String {
    let given = note_file_name(title, "", &mut HashSet::new());
    name_key(given.strip_suffix(".md").unwrap_or(&given))
}

/// `stem` without the number that sets a file apart from another of the same name: « Devis » for « Devis (2) ». `None`: it
/// has none.
pub(crate) fn without_number(stem: &str) -> Option<&str> {
    let (alone, number) = stem.strip_suffix(')')?.rsplit_once(" (")?;
    number.parse::<u32>().is_ok_and(|n| n > 1).then_some(alone)
}

/// Whether a file named `stem` has the name that a note titled `title` gives its file, whatever was taken beside it.
pub(crate) fn is_named_after(stem: &str, title: &str) -> bool {
    let given = named_after(title);
    name_key(stem) == given || without_number(stem).is_some_and(|alone| name_key(alone) == given)
}

/// The name of the disk folder of a note folder, made safe and distinct from `taken`.
pub(crate) fn folder_dir_name(name: &str, taken: &mut HashSet<String>) -> String {
    let safe = safe_title(name);
    let safe = if safe.is_empty() { "folder".to_string() } else { safe };
    // Not `distinct`: a folder name has no extension to keep apart.
    let mut candidate = safe.clone();
    let mut n = 2;
    while !taken.insert(candidate.to_lowercase()) {
        candidate = format!("{safe} ({n})");
        n += 1;
    }
    candidate
}

/// The `steno:` addresses a body cites (attached files included), sorted, once each.
pub(crate) fn addresses(body: &str) -> Vec<String> {
    let mut out: Vec<String> = references(body).iter().map(|r| address(&r.link)).collect();
    out.extend(file_references(body).iter().map(|r| format!("steno:file/{}", r.link)));
    out.sort();
    out.dedup();
    out
}

/// Bound of the rewriting passes (each one removes at least one reference's destination).
const MAX_PASSES: usize = 32;
const MARK_OPEN: char = '\u{E000}';
const MARK_CLOSE: char = '\u{E001}';

/// Every reference of `body` read as its label (the import's rule for a file from outside).
fn neutralize_all(body: &str) -> String {
    let mut out = body.to_string();
    for _ in 0..MAX_PASSES {
        if references(&out).is_empty() && file_references(&out).is_empty() {
            break;
        }
        out = rewrite_references(&out, |r| r.label.clone());
        out = rewrite_file_references(&out, |r| r.label.clone());
    }
    out
}

/// A body read back from a linked folder: a reference whose address is in `known` (those Khairan
/// last wrote in that file) stays as it is; any other, nested ones included, becomes its label.
/// A file can therefore never forge a reference.
pub(crate) fn keep_known_references(body: &str, known: &HashSet<String>) -> String {
    if body.contains([MARK_OPEN, MARK_CLOSE]) {
        return neutralize_all(body);
    }
    // Each known reference is set aside behind a mark, so that one around it or inside its label
    // is seen and neutralized too; the marks are put back at the end, the last ones first.
    let mut kept: Vec<String> = Vec::new();
    let mut out = body.to_string();
    let mark = |span: &str, kept: &mut Vec<String>| {
        kept.push(span.to_string());
        format!("{MARK_OPEN}{}{MARK_CLOSE}", kept.len() - 1)
    };
    for _ in 0..MAX_PASSES {
        let refs = references(&out);
        let files = file_references(&out);
        if refs.is_empty() && files.is_empty() {
            break;
        }
        let src = out.clone();
        out = rewrite_references(&src, |r| {
            if known.contains(&address(&r.link)) { mark(&src[r.span.clone()], &mut kept) } else { r.label.clone() }
        });
        let src = out.clone();
        out = rewrite_file_references(&src, |r| {
            if known.contains(&format!("steno:file/{}", r.link)) { mark(&src[r.span.clone()], &mut kept) } else { r.label.clone() }
        });
    }
    for (i, span) in kept.iter().enumerate().rev() {
        out = out.replacen(&format!("{MARK_OPEN}{i}{MARK_CLOSE}"), span, 1);
    }
    // Past the bound, or a mark lost: nothing is kept rather than a reference let through.
    let unknown = references(&out).iter().any(|r| !known.contains(&address(&r.link)))
        || file_references(&out).iter().any(|r| !known.contains(&format!("steno:file/{}", r.link)));
    if unknown || out.contains([MARK_OPEN, MARK_CLOSE]) { neutralize_all(&out) } else { out }
}

/// `body`, the text of a file that another computer may have written, of the note whose text is `own`: each link of a label
/// that `own` has is to what `own` gives it, and any other becomes its label. What an address means there is not known here.
pub(crate) fn relabelled(body: &str, own: &str) -> String {
    let mut meant: HashMap<String, VecDeque<String>> = HashMap::new();
    for r in references(own) {
        meant.entry(r.label).or_default().push_back(address(&r.link));
    }
    for r in file_references(own) {
        meant.entry(r.label).or_default().push_back(format!("steno:file/{}", r.link));
    }
    if meant.is_empty() {
        return neutralize_all(body);
    }
    let known: HashSet<String> = meant.values().flatten().cloned().collect();
    // Of several links of a label, each in its turn.
    let mut of = |label: &str| meant.get_mut(label).and_then(|all| if all.len() > 1 { all.pop_front() } else { all.front().cloned() });
    let mut to = |label: &str, link: &str| of(label).map_or_else(|| label.to_string(), |address| format!("{link}]({address})"));
    let out = rewrite_references(body, |r| to(&r.label, &body[r.span.start..r.label_span.end]));
    let out = rewrite_file_references(&out, |r| to(&r.label, &out[r.span.start..r.label_span.end]));
    keep_known_references(&out, &known)
}

/// The title of the copy a conflict makes: « Budget (conflit 2026-03-12 10-00) ».
pub(crate) fn conflict_title(title: &str, at_local: &str, lang: &str) -> String {
    crate::i18n::tr(lang, "{title} (conflit {date})", "{title} (conflict {date})").replace("{title}", title).replace("{date}", at_local)
}
