//! The file format of a linked folder (pure: no I/O): one Markdown file per note, with a YAML
//! front matter whose keys `khairan_id`, `title`, `created`, `updated` and `tags` Khairan owns and
//! whose other lines it keeps verbatim. No YAML crate: the hand-written reader of the import
//! (`memo_import`), without its rules for a first heading or unknown keys (a synced file is read
//! back exactly as written).

use crate::export::vault::{safe_title, yaml};
use crate::inbound::file_name::distinct;
use crate::inbound::links::{address, file_references, references, rewrite_file_references, rewrite_references};
use crate::memo_import::{decode_text, parse_date_to_rfc3339, parse_inline_tags, unquote};
use std::collections::HashSet;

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
                "khairan_id" => {
                    n.uid = valid_uid(val);
                    true
                }
                "title" => {
                    n.title = Some(unquote(val));
                    true
                }
                "created" => {
                    n.created = parse_date_to_rfc3339(&unquote(val));
                    true
                }
                "updated" => {
                    n.updated = parse_date_to_rfc3339(&unquote(val));
                    true
                }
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

/// The file of a note: the owned keys first, then the kept lines, then the body as stored.
pub(crate) fn render_file(r: &RenderInput<'_>) -> String {
    let mut out = String::with_capacity(r.body.len() + 256);
    out.push_str("---\n");
    out.push_str(&format!("khairan_id: {}\n", r.uid));
    if r.title_key {
        out.push_str(&format!("title: {}\n", yaml(r.title)));
    }
    out.push_str(&format!("created: {}\nupdated: {}\n", r.created, r.updated));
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

/// `text` with `khairan_id: <uid>` as the first line of its front matter (an invalid one already
/// there replaced), or a new front matter holding only it on top; nothing else changes (its line
/// ends are followed).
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
    // An id line already there (not a valid one: the caller would have used it) takes the new one.
    let mut offset = rest.find('\n').map_or(rest.len(), |i| i + 1);
    for l in &lines {
        let raw_len = rest[offset..].find('\n').map_or(rest.len() - offset, |i| i + 1);
        if key_value(l).is_some_and(|(k, _)| k == "khairan_id") {
            return format!("{bom}{}{line}{}", &rest[..offset], &rest[offset + raw_len..]);
        }
        offset += raw_len;
    }
    let first = rest.find('\n').map_or(rest.len(), |i| i + 1);
    format!("{bom}{}{line}{}", &rest[..first], &rest[first..])
}

/// The file name of a note: its title (else what names it in the lists) made safe, `.md`, distinct
/// from `taken` (lowercase names: macOS and Windows compare without case); `note.md` when nothing
/// is left of it.
pub(crate) fn note_file_name(title: &str, display_title: &str, taken: &mut HashSet<String>) -> String {
    let base = if title.trim().is_empty() { display_title } else { title };
    let safe = safe_title(base);
    let safe = if safe.is_empty() { "note".to_string() } else { safe };
    distinct(&format!("{safe}.md"), taken)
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

/// The title of the copy a conflict makes: « Budget (conflit 2026-03-12 10-00) ».
pub(crate) fn conflict_title(title: &str, at_local: &str, lang: &str) -> String {
    crate::i18n::tr(lang, "{title} (conflit {date})", "{title} (conflict {date})").replace("{title}", title).replace("{date}", at_local)
}
