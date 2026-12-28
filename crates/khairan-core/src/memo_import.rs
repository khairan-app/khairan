//! Import of notes from Markdown and plain text files, folders (Obsidian vaults, Apple Notes
//! Markdown exports, Bear / Notion / Joplin exports) and `.zip` archives (`docs/contracts.md` §5
//! and §9, issue #1096).
//!
//! - **Sources:** a single `.md`/`.markdown`/`.txt` file, a folder (walked recursively, skipping
//!   hidden files and folders such as `.obsidian`, `.trash`, `.git`, never following symbolic
//!   links), or a `.zip` archive (bounded via `crate::inbound::zip`, skipping hidden segments and
//!   `__MACOSX`).
//! - **Decoding:** UTF-8 (with or without BOM), UTF-16 LE/BE with BOM, else Windows-1252.
//! - **Front matter:** hand-written reader (no YAML crate) for `title`, `created`/`date`,
//!   `updated`/`modified`, and `tags`. Unknown keys are kept at the top of the body inside a
//!   fenced code block whose fence is longer than any backtick run inside them.
//! - **Security:** any pre-existing `steno:` links in imported files are neutralized before
//!   intra-import link conversion so an imported file can never forge live references to existing
//!   notes, meetings, or attachments. Attachments are strictly confined to the import root (no
//!   parent traversal, no absolute paths, no symbolic links) and stored through [`crate::memo_files`].
//! - **Deduplication & dates:** each imported note records `(source_path, content_sha256)` in
//!   `memo_origins`. Re-importing an unchanged file creates no duplicate; a modified file is
//!   imported as a new note without overwriting. Original `created_at` and `updated_at` timestamps
//!   are normalized to RFC 3339 and preserved across the two-pass link/attachment rewrite.
//! - **No AI calls:** nothing leaves the computer.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::core::{Core, MAX_BODY_BYTES};
use crate::db::memos::ImportedMemo;
use crate::events::{CoreEvent, MemosChanged};
use crate::inbound::Refusal;
use crate::inbound::links::{escape_label, file_references, references, rewrite_file_references, rewrite_references};
use crate::inbound::photo_place::without_place;
use crate::inbound::tags::checked_memo as checked_memo_tags;
use crate::inbound::text::{Max, checked_block, checked_line};
use crate::inbound::zip::{Archive, Limits as ZipLimits, NotZip};
use crate::memo_files::MAX_BYTES as MAX_ATTACHMENT_BYTES;
use crate::transcript_import::local_time;

/// Most note files read from a folder or zip archive (the rest is left out, and `truncated` is set).
const MAX_NOTE_FILES: usize = 5_000;
/// Deepest sub-folder walked below the chosen root.
pub(crate) const MAX_DEPTH: usize = 12;
/// Most folders visited during a walk, so huge directory trees are bounded.
const MAX_FOLDERS: usize = 5_000;
/// Most raw bytes read from a single note file (allows UTF-16 encoding of a 1 MiB UTF-8 body).
pub(crate) const MAX_RAW_NOTE_BYTES: u64 = 2 * 1024 * 1024;
/// Largest `.zip` archive accepted on disk (256 MiB).
const MAX_ZIP_FILE_BYTES: u64 = 256 * 1024 * 1024;
/// Characters of a memo's title (same as [`crate::core::memos`]).
const MAX_TITLE_CHARS: usize = 500;
/// Bounds of a `.zip` archive of notes and attachments.
/// Bytes read from a folder in all (notes and attachments), as for the unpacked content of an
/// archive ([`ZIP_LIMITS`]): a huge vault is refused file by file past it, never read whole.
const MAX_FOLDER_TOTAL_BYTES: u64 = 512 * 1024 * 1024;
/// The refusal of a file read past [`MAX_FOLDER_TOTAL_BYTES`].
const FOLDER_TOO_LARGE: &str = "le dossier dépasse 512 Mo au total";
const ZIP_LIMITS: ZipLimits =
    ZipLimits { max_entries: 20_000, max_total_unzipped: 512 * 1024 * 1024, max_entry: MAX_ATTACHMENT_BYTES as u64 };

/// What the note import dialog shows before writing anything ([`Core::inspect_memo_import`]).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MemoImportPreview {
    /// Absolute path, symbolic links resolved.
    pub path: String,
    /// Name of the folder or file.
    pub name: String,
    /// `"file"`, `"folder"` or `"zip"`.
    pub source: String,
    /// One item per discovered note file, sorted by `key`.
    pub items: Vec<MemoImportItem>,
    /// True when files or folders were left out past the traversal limits.
    pub truncated: bool,
    /// New notes ready to import (`existing` and `error` both `None`).
    pub new_count: usize,
    /// Notes already imported from the same path and content.
    pub existing_count: usize,
    /// Files that cannot be imported (listed with `error`).
    pub error_count: usize,
    /// Intra-import note links across new items that will become `steno:note/` references.
    pub links_converted: usize,
    /// Note links across new items whose target is not in the import.
    pub unresolved_links: usize,
    /// Referenced attachments found in the import across new items.
    pub attachments: usize,
}

impl MemoImportPreview {
    fn empty(loaded: &LoadedSource) -> Self {
        let path = loaded.source.path();
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.display().to_string());
        Self::named(path.display().to_string(), name, loaded.source.kind())
    }

    fn named(path: String, name: String, source: &str) -> Self {
        Self {
            path,
            name,
            source: source.to_owned(),
            items: Vec::new(),
            truncated: false,
            new_count: 0,
            existing_count: 0,
            error_count: 0,
            links_converted: 0,
            unresolved_links: 0,
            attachments: 0,
        }
    }

    /// Lists a file that cannot be imported, and why.
    fn refuse(&mut self, key: &str, title: &str, lang: &str, error: &str) {
        self.error_count += 1;
        self.items.push(MemoImportItem {
            key: key.to_owned(),
            title: title.to_owned(),
            created_at: None,
            updated_at: None,
            tags: Vec::new(),
            links: 0,
            unresolved_links: 0,
            attachments: 0,
            existing: None,
            error: Some(crate::i18n_messages::localize(lang, error)),
        });
    }
}

/// One note file inside a preview.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MemoImportItem {
    /// Relative POSIX path in the folder or zip, or the file's name for a single file.
    pub key: String,
    pub title: String,
    /// RFC 3339 creation timestamp, when parsed.
    pub created_at: Option<String>,
    /// RFC 3339 update timestamp, when parsed.
    pub updated_at: Option<String>,
    pub tags: Vec<String>,
    /// Intra-import note links in this file.
    pub links: usize,
    /// Unresolved note links in this file.
    pub unresolved_links: usize,
    /// Referenced attachments found for this file.
    pub attachments: usize,
    /// Existing memo id if already imported from the same `(source_path, content_sha256)`.
    pub existing: Option<i64>,
    /// Why this file cannot be imported (localized); when set, the item is skipped on import.
    pub error: Option<String>,
}

/// A note import requested by the user ([`Core::import_memos`]).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct MemoImportRequest {
    pub path: String,
    /// Keys of items to import. Empty: every importable item.
    #[serde(default)]
    pub keys: Vec<String>,
    #[serde(default)]
    pub project_id: Option<i64>,
    /// Folder the notes go into (#1243): its project is theirs (`project_id`, when given, must be
    /// that one), and the import's sub-folders are recreated below it.
    #[serde(default)]
    pub folder_id: Option<i64>,
    #[serde(default)]
    pub confidential: bool,
}

/// What [`Core::import_memos`] did.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct MemoImportOutcome {
    /// Ids of created memos, in order.
    pub created: Vec<i64>,
    /// Selected items already imported and skipped.
    pub existing: usize,
    /// Attachment files stored and linked across imported notes.
    pub attachments: usize,
    /// Intra-import note links rewritten to `steno:note/<id>`.
    pub links_converted: usize,
    pub failed: Vec<MemoImportFailure>,
}

/// An item that could not be imported during [`Core::import_memos`].
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MemoImportFailure {
    pub key: String,
    pub title: String,
    pub error: String,
}

enum Source {
    File(PathBuf),
    Folder(PathBuf),
    Zip(PathBuf),
    /// Files chosen one by one (`several`), by their name.
    Loose(HashMap<String, PathBuf>),
}

impl Source {
    fn kind(&self) -> &'static str {
        match self {
            Self::File(_) => "file",
            Self::Folder(_) => "folder",
            Self::Zip(_) => "zip",
            Self::Loose(_) => "files",
        }
    }

    fn path(&self) -> &Path {
        match self {
            Self::File(p) | Self::Folder(p) | Self::Zip(p) => p,
            Self::Loose(_) => Path::new(""),
        }
    }
}

fn is_note_ext(path: &str) -> bool {
    let ext = Path::new(path).extension().and_then(|e| e.to_str()).unwrap_or_default();
    ext.eq_ignore_ascii_case("md") || ext.eq_ignore_ascii_case("markdown") || ext.eq_ignore_ascii_case("txt")
}

/// Whether the file at `key` is read as a note: by its extension, but for the files attached to the
/// notes of a phone's export (#1457), whatever they are.
fn is_note_key(key: &str) -> bool {
    is_note_ext(key) && !key.split_once('/').is_some_and(|(top, _)| top == crate::export::takeout::FILES_DIR)
}

pub(crate) fn is_markdown_ext(path: &str) -> bool {
    let ext = Path::new(path).extension().and_then(|e| e.to_str()).unwrap_or_default();
    ext.eq_ignore_ascii_case("md") || ext.eq_ignore_ascii_case("markdown")
}

fn is_zip_ext(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("zip"))
}

fn source(path: &str) -> Result<Source> {
    let raw = Path::new(path.trim());
    if path.trim().is_empty() || !raw.is_absolute() {
        bail!("chemin de l'import invalide");
    }
    let path = raw.canonicalize().context("dossier ou fichier introuvable")?;
    if path.is_dir() {
        return Ok(Source::Folder(path));
    }
    if path.is_file() {
        if is_zip_ext(&path) {
            return Ok(Source::Zip(path));
        }
        if path.to_str().is_some_and(is_note_ext) {
            return Ok(Source::File(path));
        }
    }
    bail!("fichier non pris en charge (Markdown, texte, archive .zip ou dossier attendu)")
}

pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// Windows-1252 lookup table for `0x80..=0x9F`.
const WIN1252_80_9F: [char; 32] = [
    '\u{20AC}', '\u{FFFD}', '\u{201A}', '\u{0192}', '\u{201E}', '\u{2026}', '\u{2020}', '\u{2021}', '\u{02C6}', '\u{2030}', '\u{0160}',
    '\u{2039}', '\u{0152}', '\u{FFFD}', '\u{017D}', '\u{FFFD}', '\u{FFFD}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}', '\u{2022}',
    '\u{2013}', '\u{2014}', '\u{02DC}', '\u{2122}', '\u{0161}', '\u{203A}', '\u{0153}', '\u{FFFD}', '\u{017E}', '\u{0178}',
];

/// Decodes raw note bytes: UTF-8 (with or without BOM), UTF-16 LE/BE with BOM, else Windows-1252.
/// Normalizes `\r\n` and `\r` to `\n`.
pub(crate) fn decode_text(bytes: &[u8]) -> String {
    let raw = if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        match std::str::from_utf8(rest) {
            Ok(s) => s.to_owned(),
            Err(_) => decode_win1252(rest),
        }
    } else if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        let units = rest.as_chunks::<2>().0.iter().copied().map(u16::from_le_bytes);
        char::decode_utf16(units).map(|r| r.unwrap_or('\u{FFFD}')).collect()
    } else if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        let units = rest.as_chunks::<2>().0.iter().copied().map(u16::from_be_bytes);
        char::decode_utf16(units).map(|r| r.unwrap_or('\u{FFFD}')).collect()
    } else if let Ok(s) = std::str::from_utf8(bytes) {
        s.to_owned()
    } else {
        decode_win1252(bytes)
    };
    if raw.contains('\r') { raw.replace("\r\n", "\n").replace('\r', "\n") } else { raw }
}

fn decode_win1252(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len());
    for &b in bytes {
        if (0x80..=0x9F).contains(&b) {
            out.push(WIN1252_80_9F[usize::from(b - 0x80)]);
        } else {
            out.push(char::from(b));
        }
    }
    out
}

/// Strips matching surrounding YAML quotes (`"..."` or `'...'`).
pub(crate) fn unquote(s: &str) -> String {
    let s = s.trim();
    if s.len() >= 2 && s.starts_with('"') && s.ends_with('"') {
        let inner = &s[1..s.len() - 1];
        let mut out = String::with_capacity(inner.len());
        let mut chars = inner.chars();
        while let Some(c) = chars.next() {
            if c == '\\'
                && let Some(n) = chars.next()
            {
                match n {
                    'n' => out.push('\n'),
                    't' => out.push('\t'),
                    '"' | '\\' | '/' => out.push(n),
                    other => {
                        out.push('\\');
                        out.push(other);
                    }
                }
            } else {
                out.push(c);
            }
        }
        return out;
    }
    if s.len() >= 2 && s.starts_with('\'') && s.ends_with('\'') {
        return s[1..s.len() - 1].replace("''", "'");
    }
    s.to_owned()
}

/// Splits an inline YAML tag value: `[a, "b, c"]`, `a, b`, or `#a #b`.
pub(crate) fn parse_inline_tags(raw: &str) -> Vec<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let list_body = if trimmed.starts_with('[') && trimmed.ends_with(']') { &trimmed[1..trimmed.len() - 1] } else { trimmed };
    if list_body.contains(',') || (trimmed.starts_with('[') && trimmed.ends_with(']')) {
        let mut items = Vec::new();
        let mut cur = String::new();
        let mut quote: Option<char> = None;
        let mut escaped = false;
        for c in list_body.chars() {
            if escaped {
                cur.push(c);
                escaped = false;
                continue;
            }
            if quote == Some('"') && c == '\\' {
                cur.push(c);
                escaped = true;
                continue;
            }
            if let Some(q) = quote {
                if c == q {
                    quote = None;
                }
                cur.push(c);
            } else if c == '"' || c == '\'' {
                quote = Some(c);
                cur.push(c);
            } else if c == ',' {
                let item = unquote(&cur);
                if !item.trim().is_empty() {
                    items.push(item);
                }
                cur.clear();
            } else {
                cur.push(c);
            }
        }
        let item = unquote(&cur);
        if !item.trim().is_empty() {
            items.push(item);
        }
        return items;
    }
    let words: Vec<&str> = trimmed.split_whitespace().collect();
    if words.len() > 1 && words.iter().all(|w| w.starts_with('#')) {
        return words.into_iter().map(String::from).collect();
    }
    let single = unquote(trimmed);
    if single.trim().is_empty() { Vec::new() } else { vec![single] }
}

#[derive(Debug, Default)]
struct FrontMatter {
    title: Option<String>,
    /// `title: ""`: a note that has no title, as a phone's export writes it (#1457).
    untitled: bool,
    /// `confidential: true`: a note or a meeting a phone's export marked so (#1457).
    confidential: bool,
    created: Option<String>,
    updated: Option<String>,
    tags: Vec<String>,
    unknown_lines: Vec<String>,
}

/// Hand-written front matter parser (no YAML crate): extracts `title`, `created`/`date`,
/// `updated`/`modified`, and `tags`; keeps every unknown key verbatim in `unknown_lines`.
fn split_front_matter(text: &str) -> (FrontMatter, &str) {
    let Some(after_open) = text.strip_prefix("---\n").or_else(|| {
        let first_end = text.find('\n')?;
        (text[..first_end].trim_end_matches([' ', '\t']) == "---").then(|| &text[first_end + 1..])
    }) else {
        return (FrontMatter::default(), text);
    };

    let mut fm_end = None;
    let mut body_start = None;
    let mut offset = 0;
    for raw in after_open.split_inclusive('\n') {
        let line = raw.strip_suffix('\n').unwrap_or(raw);
        let t = line.trim_end_matches([' ', '\t']);
        if t == "---" || t == "..." {
            fm_end = Some(offset);
            body_start = Some(offset + raw.len());
            break;
        }
        offset += raw.len();
    }
    let (Some(fm_end), Some(body_start)) = (fm_end, body_start) else {
        return (FrontMatter::default(), text);
    };
    let fm_text = &after_open[..fm_end];
    let body = &after_open[body_start..];

    let mut fm = FrontMatter::default();
    let lines: Vec<&str> = fm_text.lines().collect();
    let mut i = 0;
    let mut has_explicit_created = false;
    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim();
        if trimmed.is_empty() {
            i += 1;
            continue;
        }
        // Only top-level `key: value` lines (no leading indentation and not a comment).
        let is_top_level = !line.starts_with([' ', '\t']) && !trimmed.starts_with('#');
        if is_top_level && let Some((raw_key, raw_val)) = line.split_once(':') {
            let key = raw_key.trim().to_ascii_lowercase();
            let val = raw_val.trim();
            match key.as_str() {
                "confidential" if val == "true" => {
                    fm.confidential = true;
                    i += 1;
                    continue;
                }
                "title" => {
                    let v = unquote(val);
                    fm.untitled = val == "\"\"";
                    if !v.trim().is_empty() {
                        fm.title = Some(v);
                    }
                    i += 1;
                    continue;
                }
                "created" | "created_at" | "creation_date" => {
                    let v = unquote(val);
                    if !v.trim().is_empty() {
                        fm.created = Some(v);
                        has_explicit_created = true;
                    }
                    i += 1;
                    continue;
                }
                "date" => {
                    let v = unquote(val);
                    if !v.trim().is_empty() && !has_explicit_created {
                        fm.created = Some(v);
                    }
                    i += 1;
                    continue;
                }
                "updated" | "modified" | "updated_at" | "last_modified" => {
                    let v = unquote(val);
                    if !v.trim().is_empty() {
                        fm.updated = Some(v);
                    }
                    i += 1;
                    continue;
                }
                "tags" | "tag" => {
                    if !val.is_empty() {
                        fm.tags.extend(parse_inline_tags(val));
                        i += 1;
                        continue;
                    }
                    // Multi-line YAML list (`- item` or indented `- item`).
                    i += 1;
                    while i < lines.len() {
                        let sub = lines[i];
                        let st = sub.trim();
                        if st.is_empty() {
                            i += 1;
                            continue;
                        }
                        if let Some(item) = st.strip_prefix("- ") {
                            let v = unquote(item);
                            if !v.trim().is_empty() {
                                fm.tags.push(v);
                            }
                            i += 1;
                        } else if st == "-" {
                            i += 1;
                        } else {
                            break;
                        }
                    }
                    continue;
                }
                _ => {}
            }
        }
        // Unknown key (or comment): keep this line and any indented continuation lines verbatim.
        fm.unknown_lines.push(line.to_owned());
        i += 1;
        while i < lines.len() {
            let next = lines[i];
            if next.starts_with([' ', '\t']) {
                fm.unknown_lines.push(next.to_owned());
                i += 1;
            } else {
                break;
            }
        }
    }
    (fm, body)
}

/// Wraps unknown front matter lines in a fenced code block whose backtick fence is strictly longer
/// than any run of backticks inside the block, so nothing inside can close the fence.
pub(crate) fn fence_unknown_front_matter(lines: &[String]) -> Option<String> {
    let first = lines.iter().position(|l| !l.trim().is_empty())?;
    let last = lines.iter().rposition(|l| !l.trim().is_empty())?;
    let block = lines[first..=last].join("\n");
    let mut max_run = 0usize;
    let mut cur = 0usize;
    for b in block.bytes() {
        if b == b'`' {
            cur += 1;
            max_run = max_run.max(cur);
        } else {
            cur = 0;
        }
    }
    let fence = "`".repeat(max_run.max(2) + 1);
    Some(format!("{fence}yaml\n{block}\n{fence}"))
}

/// `body` without what [`fence_unknown_front_matter`] had put at its top.
pub(crate) fn without_fenced_front_matter(body: &str) -> &str {
    let after = || {
        let (first, rest) = body.split_once('\n')?;
        let fence = first.strip_suffix("yaml").filter(|fence| fence.len() > 2 && fence.bytes().all(|b| b == b'`'))?;
        let mut at = 0;
        let end = rest.split_inclusive('\n').find_map(|line| {
            at += line.len();
            (line.trim_end_matches('\n') == fence).then_some(at)
        })?;
        Some(rest[end..].trim_start_matches('\n'))
    };
    after().unwrap_or(body)
}

/// Normalizes a front matter date string (RFC 3339, `YYYY-MM-DD HH:MM[:SS]`, `YYYY-MM-DDTHH:MM[:SS]`,
/// or `YYYY-MM-DD`) to RFC 3339 in local time so SQLite `unixepoch()` always parses it.
pub(crate) fn parse_date_to_rfc3339(raw: &str) -> Option<String> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    if let Some(z) = khairan_protocol::parse_rfc3339(s) {
        return Some(khairan_protocol::iso8601(&z));
    }
    let civil = parse_civil_datetime(s)?;
    civil_to_rfc3339(civil)
}

fn civil_to_rfc3339(dt: jiff::civil::DateTime) -> Option<String> {
    let tz = jiff::tz::TimeZone::system();
    let zoned = dt.to_zoned_datetime(tz).ok()?;
    Some(local_time(zoned.timestamp()))
}

fn parse_civil_datetime(s: &str) -> Option<jiff::civil::DateTime> {
    let (date_part, time_part) = match s.find(['T', 't', ' ']) {
        Some(idx) => (&s[..idx], Some(s[idx + 1..].trim())),
        None => (s, None),
    };
    let mut d = date_part.split('-');
    let year: i16 = d.next()?.parse().ok()?;
    let month: i8 = d.next()?.parse().ok()?;
    let day: i8 = d.next()?.parse().ok()?;
    if d.next().is_some() || !(1900..=2200).contains(&year) {
        return None;
    }
    let (hour, minute, second) = if let Some(tp) = time_part.filter(|t| !t.is_empty()) {
        // Strip optional fractional seconds.
        let main = tp.split('.').next().unwrap_or(tp);
        let mut t = main.split(':');
        let h: i8 = t.next()?.parse().ok()?;
        let m: i8 = t.next()?.parse().ok()?;
        let sec: i8 = match t.next() {
            Some(v) => v.parse().ok()?,
            None => 0,
        };
        if t.next().is_some() {
            return None;
        }
        (h, m, sec)
    } else {
        (0, 0, 0)
    };
    jiff::civil::DateTime::new(year, month, day, hour, minute, second, 0).ok()
}

/// Extracts the first `# Heading` if it is the first non-empty line of a Markdown body, returning
/// `(heading_text, rest_of_body)`.
fn take_leading_h1(body: &str) -> Option<(String, String)> {
    let mut offset = 0;
    for raw in body.split_inclusive('\n') {
        let line = raw.strip_suffix('\n').unwrap_or(raw);
        let trimmed = line.trim();
        if trimmed.is_empty() {
            offset += raw.len();
            continue;
        }
        let heading = line.strip_prefix("# ")?;
        let title = heading.trim().trim_end_matches('#').trim();
        if title.is_empty() {
            return None;
        }
        let rest = body[offset + raw.len()..].trim_start_matches('\n').to_owned();
        return Some((title.to_owned(), rest));
    }
    None
}

/// Neutralizes any pre-existing `steno:` links or file references in imported text so an imported
/// file can never forge live references to existing notes, meetings, or attachments.
fn neutralize_steno_links(body: &str) -> String {
    let mut out = body.to_owned();
    // Each pass strictly shrinks `out` by at least the length of `](steno:...)`.
    for _ in 0..32 {
        let has_refs = !references(&out).is_empty();
        let has_files = !file_references(&out).is_empty();
        if !has_refs && !has_files {
            break;
        }
        if has_refs {
            out = rewrite_references(&out, |r| r.label.clone());
        }
        if has_files {
            out = rewrite_file_references(&out, |r| r.label.clone());
        }
    }
    out
}

/// Normalizes a relative POSIX path inside an import root, rejecting absolute paths, drive
/// letters, NUL bytes, or `..` escaping above the root.
pub(crate) fn normalize_confined_path(base_dir: &str, raw_rel: &str) -> Option<String> {
    let cleaned = raw_rel.trim().replace('\\', "/");
    if cleaned.is_empty()
        || cleaned.starts_with('/')
        || cleaned.contains('\0')
        || (cleaned.len() >= 2 && cleaned.as_bytes()[1] == b':' && cleaned.as_bytes()[0].is_ascii_alphabetic())
    {
        return None;
    }
    let mut parts: Vec<&str> = if base_dir.is_empty() { Vec::new() } else { base_dir.split('/').collect() };
    for seg in cleaned.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            other => {
                if other.starts_with('.') {
                    return None;
                }
                parts.push(other);
            }
        }
    }
    if parts.is_empty() { None } else { Some(parts.join("/")) }
}

/// Validates and normalizes a raw entry path from a zip archive, rejecting unsafe paths, hidden
/// segments, and macOS resource fork folders (`__MACOSX`).
fn sanitize_zip_entry_path(raw: &str) -> Option<String> {
    if raw.ends_with('/') || raw.contains('\0') || raw.starts_with('/') {
        return None;
    }
    let normalized = raw.replace('\\', "/");
    if normalized.len() >= 2 && normalized.as_bytes()[1] == b':' && normalized.as_bytes()[0].is_ascii_alphabetic() {
        return None;
    }
    let mut parts = Vec::new();
    for seg in normalized.split('/') {
        if seg.is_empty() || seg == "." || seg == ".." || seg.starts_with('.') || seg == "__MACOSX" {
            return None;
        }
        parts.push(seg);
    }
    if parts.is_empty() { None } else { Some(parts.join("/")) }
}

fn dir_of(key: &str) -> &str {
    key.rsplit_once('/').map_or("", |(d, _)| d)
}

fn file_name_of(key: &str) -> &str {
    key.rsplit_once('/').map_or(key, |(_, f)| f)
}

fn strip_note_ext(key: &str) -> &str {
    for ext in [".markdown", ".MARKDOWN", ".md", ".MD", ".txt", ".TXT"] {
        if let Some(stem) = key.strip_suffix(ext) {
            return stem;
        }
    }
    key
}

pub(crate) fn title_from_key(key: &str) -> String {
    strip_note_ext(file_name_of(key)).to_owned()
}

fn percent_decode_path(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && let (Some(&hi), Some(&lo)) = (bytes.get(i + 1), bytes.get(i + 2))
            && let (Some(h), Some(l)) = (hex_nibble(hi), hex_nibble(lo))
        {
            out.push((h << 4) | l);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| raw.to_owned())
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn has_uri_scheme(s: &str) -> bool {
    let Some((scheme, _)) = s.split_once(':') else { return false };
    !scheme.is_empty() && scheme.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'))
}

/// Index of all discovered notes and attachments inside an import root, for link and attachment
/// resolution.
struct ImportIndex {
    /// Exact relative POSIX path (lowercased) -> canonical note key.
    notes_by_path: HashMap<String, String>,
    /// Relative POSIX path without extension (lowercased) -> canonical note key.
    notes_by_stem_path: HashMap<String, String>,
    /// Basename without extension (lowercased) -> sorted list of canonical note keys.
    notes_by_stem: HashMap<String, Vec<String>>,
    /// Exact relative POSIX path (lowercased) -> canonical attachment key.
    files_by_path: HashMap<String, String>,
    /// Basename (lowercased) -> sorted list of canonical attachment keys.
    files_by_name: HashMap<String, Vec<String>>,
}

impl ImportIndex {
    /// Over the notes of `loaded` that can be read, and its other files.
    fn of(loaded: &LoadedSource) -> Self {
        let keys: Vec<String> = loaded.notes.iter().filter(|n| n.parsed.is_ok()).map(|n| n.key.clone()).collect();
        Self::build(&keys, &loaded.attachment_keys)
    }

    fn build(note_keys: &[String], file_keys: &[String]) -> Self {
        let mut notes_by_path = HashMap::with_capacity(note_keys.len());
        let mut notes_by_stem_path = HashMap::with_capacity(note_keys.len());
        let mut notes_by_stem: HashMap<String, Vec<String>> = HashMap::new();
        for key in note_keys {
            notes_by_path.insert(key.to_lowercase(), key.clone());
            notes_by_stem_path.insert(strip_note_ext(key).to_lowercase(), key.clone());
            notes_by_stem.entry(strip_note_ext(file_name_of(key)).to_lowercase()).or_default().push(key.clone());
        }
        let mut files_by_path = HashMap::with_capacity(file_keys.len());
        let mut files_by_name: HashMap<String, Vec<String>> = HashMap::new();
        for key in file_keys {
            files_by_path.insert(key.to_lowercase(), key.clone());
            files_by_name.entry(file_name_of(key).to_lowercase()).or_default().push(key.clone());
        }
        Self { notes_by_path, notes_by_stem_path, notes_by_stem, files_by_path, files_by_name }
    }

    fn resolve_note(&self, from_key: &str, raw_target: &str) -> Option<String> {
        let target = raw_target.trim();
        if target.is_empty() {
            return None;
        }
        let base_dir = dir_of(from_key);
        // 1. Relative to current note's directory.
        if let Some(rel) = normalize_confined_path(base_dir, target) {
            let lower = rel.to_lowercase();
            if let Some(k) = self.notes_by_path.get(&lower) {
                return Some(k.clone());
            }
            if let Some(k) = self.notes_by_stem_path.get(strip_note_ext(&lower)) {
                return Some(k.clone());
            }
        }
        // 2. Relative to import root.
        if let Some(root_rel) = normalize_confined_path("", target) {
            let lower = root_rel.to_lowercase();
            if let Some(k) = self.notes_by_path.get(&lower) {
                return Some(k.clone());
            }
            if let Some(k) = self.notes_by_stem_path.get(strip_note_ext(&lower)) {
                return Some(k.clone());
            }
        }
        // 3. Vault-wide by stem (Obsidian short wikilink `[[Note]]`), only when target has no `/`.
        if !target.contains('/') && !target.contains('\\') {
            let stem = strip_note_ext(target).to_lowercase();
            if let Some(candidates) = self.notes_by_stem.get(&stem) {
                return candidates.first().cloned();
            }
        }
        None
    }

    fn resolve_file(&self, from_key: &str, raw_target: &str) -> Option<String> {
        let target = raw_target.trim();
        if target.is_empty() {
            return None;
        }
        let base_dir = dir_of(from_key);
        // 1. Relative to current note's directory.
        if let Some(rel) = normalize_confined_path(base_dir, target)
            && let Some(k) = self.files_by_path.get(&rel.to_lowercase())
        {
            return Some(k.clone());
        }
        // 2. Relative to import root.
        if let Some(root_rel) = normalize_confined_path("", target)
            && let Some(k) = self.files_by_path.get(&root_rel.to_lowercase())
        {
            return Some(k.clone());
        }
        // 3. Vault-wide by filename (Obsidian attachments folder), only when no traversal attempted.
        if !target.starts_with('/') && !target.contains("..") {
            let name = file_name_of(&target.replace('\\', "/")).to_lowercase();
            if let Some(candidates) = self.files_by_name.get(&name) {
                return candidates.first().cloned();
            }
        }
        None
    }
}

/// What a single link/embed inside an imported note resolved to.
#[derive(Debug, Clone)]
enum ResolvedRef {
    Note { target_key: String, label: String },
    File { file_key: String, label: String, embed: bool },
    UnresolvedWiki { label: String },
    UnresolvedMd,
}

#[derive(Debug, Default)]
struct LinkStats {
    links: usize,
    unresolved: usize,
    attachments: usize,
}

/// Scans `body` outside fenced code blocks and inline code spans, invoking `rewrite` for each
/// wikilink (`[[...]]`, `![[...]]`) and local Markdown link/image (`[...](...)`, `![...](...)`).
/// When `apply` is true, returns the rewritten body; otherwise only gathers stats.
fn scan_and_rewrite_links(
    from_key: &str,
    body: &str,
    index: &ImportIndex,
    mut on_ref: impl FnMut(&ResolvedRef) -> Option<String>,
) -> (String, LinkStats) {
    let mut out = String::with_capacity(body.len());
    let mut stats = LinkStats::default();
    let mut fence: Option<(u8, usize)> = None;

    for raw_line in body.split_inclusive('\n') {
        let (line, nl) = match raw_line.strip_suffix('\n') {
            Some(l) => (l, "\n"),
            None => (raw_line, ""),
        };
        if let Some((fc, flen)) = fence {
            out.push_str(raw_line);
            let trimmed = line.trim_start_matches(' ');
            if line.len() - trimmed.len() <= 3 {
                let run = trimmed.bytes().take_while(|&b| b == fc).count();
                if run >= flen && trimmed[run..].trim().is_empty() {
                    fence = None;
                }
            }
            continue;
        }
        if let Some(f) = detect_fence_open(line) {
            fence = Some(f);
            out.push_str(raw_line);
            continue;
        }

        let rewritten = scan_line_links(from_key, line, index, &mut stats, &mut on_ref);
        out.push_str(&rewritten);
        out.push_str(nl);
    }
    (out, stats)
}

fn detect_fence_open(line: &str) -> Option<(u8, usize)> {
    let trimmed = line.trim_start_matches(' ');
    if line.len() - trimmed.len() > 3 {
        return None;
    }
    let c = *trimmed.as_bytes().first()?;
    if c != b'`' && c != b'~' {
        return None;
    }
    let run = trimmed.bytes().take_while(|&b| b == c).count();
    if run < 3 || (c == b'`' && trimmed[run..].contains('`')) {
        return None;
    }
    Some((c, run))
}

fn scan_line_links(
    from_key: &str,
    line: &str,
    index: &ImportIndex,
    stats: &mut LinkStats,
    on_ref: &mut impl FnMut(&ResolvedRef) -> Option<String>,
) -> String {
    let bytes = line.as_bytes();
    let mut out = String::with_capacity(line.len());
    let mut i = 0;

    while i < bytes.len() {
        // Escaped punctuation: copy verbatim.
        if bytes[i] == b'\\' && bytes.get(i + 1).is_some_and(u8::is_ascii_punctuation) {
            out.push_str(&line[i..i + 2]);
            i += 2;
            continue;
        }
        // Inline code span: skip to matching backtick run.
        if bytes[i] == b'`' {
            let run = bytes[i..].iter().take_while(|&&b| b == b'`').count();
            let after = i + run;
            if let Some(close) = find_closing_backticks(bytes, after, run) {
                let end = close + run;
                out.push_str(&line[i..end]);
                i = end;
            } else {
                out.push_str(&line[i..after]);
                i = after;
            }
            continue;
        }
        // Wikilink or wiki embed: `![[...]]` or `[[...]]`.
        let wiki_embed = bytes[i] == b'!' && bytes.get(i + 1..i + 3) == Some(b"[[");
        let wiki_link = bytes.get(i..i + 2) == Some(b"[[");
        if wiki_embed || wiki_link {
            let inner_start = if wiki_embed { i + 3 } else { i + 2 };
            if let Some(rel_close) = line[inner_start..].find("]]") {
                let inner = &line[inner_start..inner_start + rel_close];
                let end = inner_start + rel_close + 2;
                if !inner.is_empty() && !inner.contains('[') {
                    let resolved = resolve_wikilink(from_key, inner, wiki_embed, index);
                    match &resolved {
                        ResolvedRef::Note { .. } => stats.links += 1,
                        ResolvedRef::File { .. } => stats.attachments += 1,
                        ResolvedRef::UnresolvedWiki { .. } | ResolvedRef::UnresolvedMd => stats.unresolved += 1,
                    }
                    if let Some(replacement) = on_ref(&resolved) {
                        out.push_str(&replacement);
                    } else {
                        out.push_str(&line[i..end]);
                    }
                    i = end;
                    continue;
                }
            }
        }
        // Standard Markdown link or image: `![alt](dest)` or `[label](dest)`.
        let md_embed = bytes[i] == b'!' && bytes.get(i + 1) == Some(&b'[');
        let md_link = bytes[i] == b'[';
        if (md_embed || md_link)
            && let Some((label, dest, end)) = parse_md_link(line, if md_embed { i + 1 } else { i })
            && let Some(resolved) = resolve_md_link(from_key, label, dest, md_embed, index)
        {
            match &resolved {
                ResolvedRef::Note { .. } => stats.links += 1,
                ResolvedRef::File { .. } => stats.attachments += 1,
                ResolvedRef::UnresolvedWiki { .. } | ResolvedRef::UnresolvedMd => stats.unresolved += 1,
            }
            if let Some(replacement) = on_ref(&resolved) {
                out.push_str(&replacement);
            } else {
                out.push_str(&line[i..end]);
            }
            i = end;
            continue;
        }

        // Advance one UTF-8 character.
        let ch = line[i..].chars().next().unwrap_or('\0');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn find_closing_backticks(bytes: &[u8], from: usize, run: usize) -> Option<usize> {
    let mut i = from;
    while i < bytes.len() {
        if bytes[i] == b'`' {
            let n = bytes[i..].iter().take_while(|&&b| b == b'`').count();
            if n == run {
                return Some(i);
            }
            i += n;
        } else {
            i += 1;
        }
    }
    None
}

fn parse_md_link(line: &str, open_bracket: usize) -> Option<(&str, &str, usize)> {
    let bytes = line.as_bytes();
    let mut depth = 0usize;
    let mut close_bracket = None;
    let mut i = open_bracket;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' if bytes.get(i + 1).is_some_and(u8::is_ascii_punctuation) => i += 2,
            b'[' => {
                depth += 1;
                i += 1;
            }
            b']' => {
                depth -= 1;
                if depth == 0 {
                    close_bracket = Some(i);
                    break;
                }
                i += 1;
            }
            _ => i += 1,
        }
    }
    let close_bracket = close_bracket?;
    if bytes.get(close_bracket + 1) != Some(&b'(') {
        return None;
    }
    let dest_start = close_bracket + 2;
    let mut p_depth = 0usize;
    let mut close_paren = None;
    let mut j = dest_start;
    while j < bytes.len() {
        match bytes[j] {
            b'\\' if bytes.get(j + 1).is_some_and(u8::is_ascii_punctuation) => j += 2,
            b'(' => {
                p_depth += 1;
                j += 1;
            }
            b')' => {
                if p_depth == 0 {
                    close_paren = Some(j);
                    break;
                }
                p_depth -= 1;
                j += 1;
            }
            _ => j += 1,
        }
    }
    let close_paren = close_paren?;
    let label = &line[open_bracket + 1..close_bracket];
    let dest = &line[dest_start..close_paren];
    Some((label, dest, close_paren + 1))
}

fn resolve_wikilink(from_key: &str, inner: &str, embed: bool, index: &ImportIndex) -> ResolvedRef {
    let (target_part, alias) = match inner.split_once('|') {
        Some((t, a)) => (t.trim(), Some(a.trim())),
        None => (inner.trim(), None),
    };
    let (base, _heading) = match target_part.split_once('#') {
        Some((b, h)) => (b.trim(), Some(h.trim())),
        None => (target_part, None),
    };
    let visible = alias.filter(|a| !a.is_empty()).unwrap_or(target_part);
    if embed {
        if let Some(file_key) = index.resolve_file(from_key, base) {
            let label = alias.filter(|a| !a.is_empty()).unwrap_or_else(|| file_name_of(&file_key)).to_owned();
            return ResolvedRef::File { file_key, label, embed: true };
        }
        if let Some(target_key) = index.resolve_note(from_key, base) {
            return ResolvedRef::Note { target_key, label: visible.to_owned() };
        }
        return ResolvedRef::UnresolvedWiki { label: visible.to_owned() };
    }
    if let Some(target_key) = index.resolve_note(from_key, base) {
        return ResolvedRef::Note { target_key, label: visible.to_owned() };
    }
    if let Some(file_key) = index.resolve_file(from_key, base) {
        let label = alias.filter(|a| !a.is_empty()).unwrap_or_else(|| file_name_of(&file_key)).to_owned();
        return ResolvedRef::File { file_key, label, embed: false };
    }
    ResolvedRef::UnresolvedWiki { label: visible.to_owned() }
}

fn resolve_md_link(from_key: &str, label: &str, raw_dest: &str, embed: bool, index: &ImportIndex) -> Option<ResolvedRef> {
    let dest = raw_dest.trim();
    if dest.is_empty() || dest.starts_with('#') {
        return None;
    }
    // Strip optional `<...>` wrapper or trailing `"title"`.
    let path_part = if let Some(inner) = dest.strip_prefix('<').and_then(|s| s.split_once('>').map(|(p, _)| p)) {
        inner
    } else {
        dest.split_whitespace().next().unwrap_or(dest)
    };
    if path_part.is_empty() || path_part.starts_with('#') || has_uri_scheme(path_part) {
        return None;
    }
    let decoded = percent_decode_path(path_part);
    let (target_path, _frag) = match decoded.split_once('#') {
        Some((p, f)) => (p, Some(f)),
        None => (decoded.as_str(), None),
    };
    if target_path.is_empty() {
        return None;
    }
    if embed {
        if let Some(file_key) = index.resolve_file(from_key, target_path) {
            let lbl = if label.trim().is_empty() { file_name_of(&file_key) } else { label }.to_owned();
            return Some(ResolvedRef::File { file_key, label: lbl, embed: true });
        }
        return None;
    }
    if let Some(target_key) = index.resolve_note(from_key, target_path) {
        let lbl = if label.trim().is_empty() { title_from_key(&target_key) } else { label.to_owned() };
        return Some(ResolvedRef::Note { target_key, label: lbl });
    }
    if let Some(file_key) = index.resolve_file(from_key, target_path) {
        let lbl = if label.trim().is_empty() { file_name_of(&file_key).to_owned() } else { label.to_owned() };
        return Some(ResolvedRef::File { file_key, label: lbl, embed: false });
    }
    if is_note_ext(target_path) {
        return Some(ResolvedRef::UnresolvedMd);
    }
    None
}

/// A parsed note entry ready for preview or import.
struct ParsedNote {
    key: String,
    title: String,
    body: String,
    created_at: String,
    updated_at: String,
    tags: Vec<String>,
    /// The file says so itself, whatever the import asks.
    confidential: bool,
    content_sha256: String,
    /// Nothing was written in the file.
    blank: bool,
}

/// What stays of a note once its file was read and checked: never its text, which is read again
/// when it is used ([`NoteReader`]). A vault holds thousands of notes (#1002).
struct NoteHead {
    blank: bool,
}

impl From<ParsedNote> for NoteHead {
    fn from(note: ParsedNote) -> Self {
        NoteHead { blank: note.blank }
    }
}

/// Where a note is read from.
enum NoteAt {
    File(PathBuf),
    /// Entry of the source's archive.
    Zip(usize),
}

struct DiscoveredNote {
    key: String,
    fallback_title: String,
    at: NoteAt,
    parsed: Result<NoteHead>,
}

/// One pass over the notes of a source. Its archive is opened once, at its first note: each entry
/// counts once against the archive's bound, as when the source was loaded.
#[derive(Default)]
struct NoteReader {
    zip: Option<Archive<BufReader<std::fs::File>>>,
}

impl NoteReader {
    fn read(&mut self, loaded: &LoadedSource, entry: &DiscoveredNote) -> Result<ParsedNote> {
        match (&entry.at, &loaded.source) {
            (NoteAt::File(path), _) => read_note(path, &entry.key),
            (NoteAt::Zip(idx), Source::Zip(path)) => {
                let archive = match &mut self.zip {
                    Some(archive) => archive,
                    none => none.insert(open_archive(path)?),
                };
                read_zip_note(archive, *idx, &entry.key)
            }
            (NoteAt::Zip(_), _) => bail!("archive zip introuvable"),
        }
    }
}

struct LoadedSource {
    source: Source,
    notes: Vec<DiscoveredNote>,
    /// Confined non-note attachment files available in the import root.
    attachment_keys: Vec<String>,
    /// Zip entry index by normalized relative key (only for `Source::Zip`).
    zip_entries: HashMap<String, usize>,
    /// Bytes a folder import may still read for its attachments, out of
    /// [`MAX_FOLDER_TOTAL_BYTES`] (what its notes took is gone).
    folder_budget: u64,
    truncated: bool,
}

fn file_timestamps(meta: &std::fs::Metadata) -> (Option<String>, Option<String>) {
    let created = meta.created().ok().and_then(|t| jiff::Timestamp::try_from(t).ok());
    let modified = meta.modified().ok().and_then(|t| jiff::Timestamp::try_from(t).ok());
    file_dates(created, modified)
}

/// The creation and modification dates of a note file, as RFC 3339 local times. The creation date
/// is the earlier of the two: on Linux and Windows a copied or extracted file is "born" when it was
/// written here while keeping its original modification time, which would make a note created
/// after its last change. Without a creation time, the modification time stands for it.
fn file_dates(created: Option<jiff::Timestamp>, modified: Option<jiff::Timestamp>) -> (Option<String>, Option<String>) {
    let created = match (created, modified) {
        (Some(c), Some(m)) => Some(c.min(m)),
        (c, m) => c.or(m),
    };
    (created.map(local_time), modified.map(local_time))
}

/// `(created_at, updated_at)` with a note never changed before it was created: when `updated` is
/// the earlier instant, a creation date the front matter gave (`created_explicit`) wins and the
/// change date becomes it; otherwise (a file date) the creation date becomes the change date.
fn ordered_dates(created: String, created_explicit: bool, updated: String) -> (String, String) {
    let instant = |s: &str| khairan_protocol::parse_rfc3339(s).map(|z| z.timestamp());
    match (instant(&created), instant(&updated)) {
        (Some(c), Some(u)) if u < c => {
            if created_explicit {
                (created.clone(), created)
            } else {
                (updated.clone(), updated)
            }
        }
        _ => (created, updated),
    }
}

fn parse_note_bytes(key: &str, bytes: &[u8], file_created: Option<String>, file_updated: Option<String>) -> Result<ParsedNote> {
    let content_sha256 = sha256_hex(bytes);
    let decoded = decode_text(bytes);
    let markdown = is_markdown_ext(key);
    let (fm, after_fm) = if markdown { split_front_matter(&decoded) } else { (FrontMatter::default(), decoded.as_str()) };

    let mut title = fm.title.filter(|t| !t.trim().is_empty());
    let mut body = after_fm.to_owned();

    if markdown
        && title.is_none()
        && !fm.untitled
        && let Some((h1, rest)) = take_leading_h1(&body)
    {
        title = Some(h1);
        body = rest;
    }

    if let Some(fenced) = fence_unknown_front_matter(&fm.unknown_lines) {
        let trimmed_body = body.trim_start_matches('\n');
        body = if trimmed_body.is_empty() { fenced } else { format!("{fenced}\n\n{trimmed_body}") };
    }

    let raw_title = title.unwrap_or_else(|| if fm.untitled { String::new() } else { title_from_key(key) });
    let checked_title = checked_line("titre de la note", &raw_title, MAX_TITLE_CHARS)?;
    let neutralized = neutralize_steno_links(&body);
    let checked_body = checked_block("texte de la note", &neutralized, Max::Bytes(MAX_BODY_BYTES))?;
    if checked_title.trim().is_empty() && checked_body.trim().is_empty() {
        bail!("la note est vide");
    }
    let tags = checked_memo_tags(&fm.tags)?;

    let now = crate::now_iso();
    let fm_created = fm.created.as_deref().and_then(parse_date_to_rfc3339);
    let fm_updated = fm.updated.as_deref().and_then(parse_date_to_rfc3339);
    let created_explicit = fm_created.is_some();
    let created_at =
        fm_created.or(file_created).or_else(|| fm_updated.clone()).or_else(|| file_updated.clone()).unwrap_or_else(|| now.clone());
    let updated_at = fm_updated.or(file_updated).unwrap_or_else(|| created_at.clone());
    let (created_at, updated_at) = ordered_dates(created_at, created_explicit, updated_at);

    let confidential = fm.confidential;
    Ok(ParsedNote {
        key: key.to_owned(),
        title: checked_title,
        body: checked_body,
        created_at,
        updated_at,
        tags,
        confidential,
        content_sha256,
        blank: decoded.trim().is_empty(),
    })
}

/// Refuses ([`FOLDER_TOO_LARGE`]) a read of `size` bytes when fewer are left in `budget`.
fn fits(budget: u64, size: u64) -> Result<()> {
    if size > budget {
        bail!("{FOLDER_TOO_LARGE}");
    }
    Ok(())
}

/// Takes the `bytes` read out of `budget`, or refuses them ([`FOLDER_TOO_LARGE`]) when fewer are
/// left (a file that grew since its size was read).
fn spend(budget: &mut u64, bytes: &[u8]) -> Result<()> {
    let size = bytes.len() as u64;
    fits(*budget, size)?;
    *budget -= size;
    Ok(())
}

/// Reads and parses the note file at `path`.
fn read_note(path: &Path, key: &str) -> Result<ParsedNote> {
    let meta = std::fs::symlink_metadata(path).context("fichier introuvable")?;
    if !meta.file_type().is_file() {
        bail!("fichier non pris en charge");
    }
    let bytes = crate::inbound::bytes::read_bounded_file(path, MAX_RAW_NOTE_BYTES)
        .map_err(|e| if crate::inbound::refusal(&e).is_some() { anyhow::anyhow!("le fichier dépasse 1 Mo") } else { e })?;
    let (fc, fu) = file_timestamps(&meta);
    parse_note_bytes(key, &bytes, fc, fu)
}

/// Reads and parses the note that is the entry `idx` of `archive`.
fn read_zip_note(archive: &mut Archive<BufReader<std::fs::File>>, idx: usize, key: &str) -> Result<ParsedNote> {
    let data = archive
        .entry_at(idx, MAX_RAW_NOTE_BYTES)
        .map_err(|e| if crate::inbound::refusal(&e).is_some() { anyhow::anyhow!("le fichier dépasse 1 Mo") } else { e })?;
    let dt = archive.last_modified(idx).and_then(civil_to_rfc3339);
    parse_note_bytes(key, &data, dt.clone(), dt)
}

/// A note of a folder, a file or a choice of files, read within `budget`.
fn discover_note_file(path: &Path, key: &str, budget: &mut u64) -> DiscoveredNote {
    let fallback_title = title_from_key(key);
    let parsed = (|| -> Result<NoteHead> {
        let meta = std::fs::symlink_metadata(path).context("fichier introuvable")?;
        if !meta.file_type().is_file() {
            bail!("fichier non pris en charge");
        }
        // Checked at the size it declares (the read stops at 2 MiB anyway), counted at what was read.
        fits(*budget, meta.len().min(MAX_RAW_NOTE_BYTES))?;
        let bytes = crate::inbound::bytes::read_bounded_file(path, MAX_RAW_NOTE_BYTES)
            .map_err(|e| if crate::inbound::refusal(&e).is_some() { anyhow::anyhow!("le fichier dépasse 1 Mo") } else { e })?;
        spend(budget, &bytes)?;
        let (fc, fu) = file_timestamps(&meta);
        parse_note_bytes(key, &bytes, fc, fu).map(NoteHead::from)
    })();
    DiscoveredNote { key: key.to_owned(), fallback_title, at: NoteAt::File(path.to_owned()), parsed }
}

fn load_source(raw_path: &str) -> Result<LoadedSource> {
    load_source_within(raw_path, MAX_FOLDER_TOTAL_BYTES)
}

/// The archive at `path`, read from the disk as it is needed.
fn open_archive(path: &Path) -> Result<Archive<BufReader<std::fs::File>>> {
    let file = std::fs::File::open(path)?;
    if file.metadata()?.len() > MAX_ZIP_FILE_BYTES {
        return Err(Refusal::TooLarge { max: MAX_ZIP_FILE_BYTES }.into());
    }
    crate::inbound::zip::open_from(BufReader::new(file), ZIP_LIMITS, NotZip::Refuse)?.ok_or_else(|| anyhow::anyhow!("archive zip attendue"))
}

/// [`load_source`], a folder's files read within `folder_total` bytes in all.
fn load_source_within(raw_path: &str, mut folder_total: u64) -> Result<LoadedSource> {
    let src = source(raw_path)?;
    match &src {
        // Not a path: `several` loads them.
        Source::Loose(_) => bail!("fichier non pris en charge"),
        Source::File(path) => {
            let key = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let note = discover_note_file(path, &key, &mut folder_total);
            Ok(LoadedSource {
                source: src,
                notes: vec![note],
                attachment_keys: Vec::new(),
                zip_entries: HashMap::new(),
                folder_budget: 0,
                truncated: false,
            })
        }
        Source::Folder(root) => {
            let mut note_paths: BTreeMap<String, PathBuf> = BTreeMap::new();
            let mut attachment_keys: Vec<String> = Vec::new();
            let mut stack = vec![(root.clone(), String::new(), 0usize)];
            let mut visited = 0usize;
            let mut truncated = false;
            while let Some((dir, prefix, depth)) = stack.pop() {
                visited += 1;
                if visited > MAX_FOLDERS {
                    truncated = true;
                    break;
                }
                let Ok(entries) = std::fs::read_dir(&dir) else { continue };
                let mut children: Vec<_> = entries.flatten().collect();
                children.sort_by_key(|e| e.file_name());
                for entry in children {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    if name.starts_with('.') {
                        continue;
                    }
                    // `entry.file_type()` does NOT follow symlinks: symlinks return false for both
                    // `is_dir()` and `is_file()`, so they are safely skipped.
                    let Ok(kind) = entry.file_type() else { continue };
                    let rel = if prefix.is_empty() { name } else { format!("{prefix}/{name}") };
                    if kind.is_dir() {
                        if depth < MAX_DEPTH {
                            stack.push((entry.path(), rel, depth + 1));
                        } else {
                            truncated = true;
                        }
                    } else if kind.is_file() {
                        if is_note_key(&rel) {
                            if note_paths.len() >= MAX_NOTE_FILES {
                                truncated = true;
                            } else {
                                note_paths.insert(rel, entry.path());
                            }
                        } else {
                            attachment_keys.push(rel);
                        }
                    }
                }
            }
            attachment_keys.sort();
            let notes = note_paths.into_iter().map(|(key, path)| discover_note_file(&path, &key, &mut folder_total)).collect();
            Ok(LoadedSource { source: src, notes, attachment_keys, zip_entries: HashMap::new(), folder_budget: folder_total, truncated })
        }
        Source::Zip(path) => {
            let mut archive = open_archive(path)?;
            let mut note_indices: BTreeMap<String, usize> = BTreeMap::new();
            let mut attachment_keys: Vec<String> = Vec::new();
            let mut zip_entries: HashMap<String, usize> = HashMap::new();
            let mut truncated = false;
            for idx in 0..archive.len() {
                let Some(raw_name) = archive.name(idx) else { continue };
                let Some(rel) = sanitize_zip_entry_path(&raw_name) else { continue };
                if is_note_key(&rel) {
                    if note_indices.len() >= MAX_NOTE_FILES {
                        truncated = true;
                    } else {
                        note_indices.insert(rel, idx);
                    }
                } else {
                    zip_entries.insert(rel.clone(), idx);
                    attachment_keys.push(rel);
                }
            }
            attachment_keys.sort();
            let mut notes = Vec::with_capacity(note_indices.len());
            for (key, idx) in note_indices {
                let fallback_title = title_from_key(&key);
                let parsed = read_zip_note(&mut archive, idx, &key).map(NoteHead::from);
                notes.push(DiscoveredNote { key, fallback_title, at: NoteAt::Zip(idx), parsed });
            }
            Ok(LoadedSource { source: src, notes, attachment_keys, zip_entries, folder_budget: 0, truncated })
        }
    }
}

/// Reads an attachment's bytes strictly confined to the import root. A folder's are counted out of
/// `budget` (what is left of [`MAX_FOLDER_TOTAL_BYTES`]); an archive bounds its own.
fn read_attachment_bytes(
    loaded: &LoadedSource,
    zip: &mut Option<Archive<BufReader<std::fs::File>>>,
    budget: &mut u64,
    file_key: &str,
) -> Result<Vec<u8>> {
    match &loaded.source {
        Source::File(_) => bail!("pièce jointe hors de l'import"),
        Source::Folder(root) => {
            let norm = normalize_confined_path("", file_key).context("chemin de pièce jointe invalide")?;
            let full = root.join(&norm);
            let meta = std::fs::symlink_metadata(&full).context("pièce jointe introuvable")?;
            if !meta.file_type().is_file() {
                bail!("pièce jointe refusée");
            }
            let canon = full.canonicalize().context("pièce jointe introuvable")?;
            if !canon.starts_with(root) {
                bail!("pièce jointe hors du dossier importé");
            }
            fits(*budget, meta.len().min(MAX_ATTACHMENT_BYTES as u64))?;
            let bytes = crate::inbound::bytes::read_bounded_file(&canon, MAX_ATTACHMENT_BYTES as u64)?;
            spend(budget, &bytes)?;
            Ok(bytes)
        }
        Source::Loose(files) => {
            let path = files.get(file_key).context("pièce jointe introuvable")?;
            fits(*budget, std::fs::metadata(path)?.len().min(MAX_ATTACHMENT_BYTES as u64))?;
            let bytes = crate::inbound::bytes::read_bounded_file(path, MAX_ATTACHMENT_BYTES as u64)?;
            spend(budget, &bytes)?;
            Ok(bytes)
        }
        Source::Zip(_) => {
            let idx = *loaded.zip_entries.get(file_key).context("pièce jointe introuvable")?;
            let archive = zip.as_mut().context("archive zip introuvable")?;
            archive.entry_at(idx, MAX_ATTACHMENT_BYTES as u64)
        }
    }
}

impl Core {
    /// Reads a `.md`/`.markdown`/`.txt` file, a folder (Obsidian vault, Apple Notes export…), or a
    /// `.zip` archive and previews what [`Core::import_memos`] would import. Writes nothing.
    ///
    /// # Errors
    ///
    /// Refused for an invalid, missing, or unsupported path, or an invalid/oversized `.zip`.
    pub fn inspect_memo_import(&self, path: &str) -> Result<MemoImportPreview> {
        let lang = self.settings().lang();
        let loaded = load_source(path)?;
        let mut preview = MemoImportPreview::empty(&loaded);
        self.preview_source(lang, &loaded, &mut HashSet::new(), &mut preview)?;
        Ok(preview)
    }

    /// Adds what `loaded` holds to `preview`; `seen`: the new notes announced so far, so that the same one found
    /// twice is announced once. Returns the other files some note shows.
    fn preview_source(
        &self,
        lang: &str,
        loaded: &LoadedSource,
        seen: &mut HashSet<(String, String)>,
        preview: &mut MemoImportPreview,
    ) -> Result<HashSet<String>> {
        let index = ImportIndex::of(loaded);
        let mut shown = HashSet::new();
        preview.truncated |= loaded.truncated;
        let mut reader = NoteReader::default();
        for entry in &loaded.notes {
            let read = match &entry.parsed {
                Ok(_) => reader.read(loaded, entry),
                Err(err) => Err(anyhow::anyhow!("{err}")),
            };
            match read {
                Ok(note) => {
                    let existing = self.inner.db.memo_by_origin(&note.key, &note.content_sha256)?;
                    let (_, stats) = scan_and_rewrite_links(&note.key, &note.body, &index, |resolved| {
                        if let ResolvedRef::File { file_key, .. } = resolved {
                            shown.insert(file_key.clone());
                        }
                        None
                    });
                    if existing.is_some() || !seen.insert((note.key.clone(), note.content_sha256.clone())) {
                        preview.existing_count += 1;
                    } else {
                        preview.new_count += 1;
                        preview.links_converted += stats.links;
                        preview.unresolved_links += stats.unresolved;
                        preview.attachments += stats.attachments;
                    }
                    preview.items.push(MemoImportItem {
                        key: note.key.clone(),
                        title: crate::export::memo_text_title(&note.title, &note.body).unwrap_or_else(|| title_from_key(&note.key)),
                        created_at: Some(note.created_at.clone()),
                        updated_at: Some(note.updated_at.clone()),
                        tags: note.tags.clone(),
                        links: stats.links,
                        unresolved_links: stats.unresolved,
                        attachments: stats.attachments,
                        existing,
                        error: None,
                    });
                }
                Err(err) => preview.refuse(&entry.key, &entry.fallback_title, lang, &err.to_string()),
            }
        }
        Ok(shown)
    }

    /// Imports the chosen notes from a file, folder, or `.zip` archive in two passes:
    /// 1. Each note is inserted in its own transaction with its original RFC 3339 dates, tags, and
    ///    `memo_origins` row (already-imported files are skipped), in the folder matching its path
    ///    in the import (#1221: `Lectures/Romans/Dune.md` goes into `Lectures` › `Romans`, created
    ///    under the chosen folder (#1243), or at the root of the chosen project or « No project »,
    ///    when missing, reused when it has the same name, case aside). A note at the top of the
    ///    import goes into the chosen folder itself.
    /// 2. Referenced attachments are stored via [`crate::memo_files`] and intra-import links and
    ///    attachments are rewritten to `steno:note/<id>` and `steno:file/<id>` without touching
    ///    `updated_at`.
    ///
    /// Emits a single `steno://memos` (`MemosChanged::many()`) when at least one note was created.
    ///
    /// # Errors
    ///
    /// Refused (writing nothing) for an invalid/unsupported path, an unknown/archived project, an
    /// unknown folder, and a `project_id` that is not the folder's (« ce dossier n'est pas dans ce
    /// projet »).
    pub fn import_memos(&self, request: &MemoImportRequest) -> Result<MemoImportOutcome> {
        let (project_id, base_folder) = self.import_destination(request)?;
        let loaded = load_source(&request.path)?;
        let mut untold = |_| {};
        let mut run = ImportRun::new(project_id, base_folder, request, &mut untold, &NEVER_GIVEN_UP);
        self.import_source(&loaded, &mut run)?;
        Ok(self.end_import(run))
    }

    /// The project and folder the notes of `request` go into, checked before anything is written.
    fn import_destination(&self, request: &MemoImportRequest) -> Result<(Option<i64>, Option<i64>)> {
        // The destination: a folder gives the notes its project.
        let (project_id, base_folder) = match request.folder_id {
            Some(f) => {
                let p = self.inner.db.memo_folder_project(f)?;
                if request.project_id.is_some_and(|wanted| Some(wanted) != p) {
                    bail!("ce dossier n'est pas dans ce projet");
                }
                (p, Some(f))
            }
            None => (request.project_id, None),
        };
        // Validate project up-front so we fail before writing anything.
        if let Some(project_id) = project_id {
            let Some(project) = self.inner.db.get_project(project_id)? else {
                bail!("projet introuvable");
            };
            if project.archived {
                bail!("ce projet est archivé");
            }
        }
        Ok((project_id, base_folder))
    }

    /// Imports the notes of one loaded source. A note without links to other notes is finished (its
    /// attachments stored, its body rewritten) before the next one is read, so that an app ended or an
    /// import given up half way leaves whole notes; the others are finished once their targets have an id.
    fn import_source(&self, loaded: &LoadedSource, run: &mut ImportRun<'_>) -> Result<()> {
        let lang = self.settings().lang();
        let all = ImportIndex::of(loaded);
        // Map of relative note key -> memo_id (both newly created AND already-imported notes,
        // so incremental re-imports still resolve links to previously imported notes!).
        let mut note_ids: HashMap<String, i64> = HashMap::new();
        // The notes finished in pass 2, and the content they were created from.
        let mut linking: Vec<(i64, &DiscoveredNote, String)> = Vec::new();
        let mut reader = NoteReader::default();
        // Folder of each sub-folder path of the import (#1221), created once, under the chosen
        // folder (#1243), or at the root of the chosen project or « No project ».
        let mut folders: HashMap<String, Option<i64>> = HashMap::new();
        let mut files = SourceFiles { zip: None, budget: loaded.folder_budget };
        if let Source::Zip(path) = &loaded.source {
            // Opened again: what the notes took of the bound does not count against the attachments.
            files.zip = Some(open_archive(path)?);
        }

        // Pass 1: create each selected note in its own transaction.
        for entry in &loaded.notes {
            if run.cancel.load(Ordering::SeqCst) {
                break;
            }
            let chosen = run.selected.as_ref().is_none_or(|s| s.contains(entry.key.as_str()));
            let read = match &entry.parsed {
                Ok(_) => reader.read(loaded, entry),
                Err(err) => Err(anyhow::anyhow!("{err}")),
            };
            match read {
                Ok(note) => {
                    let (_, stats) = scan_and_rewrite_links(&note.key, &note.body, &all, |_| None);
                    if let Some(existing_id) = self.inner.db.memo_by_origin(&note.key, &note.content_sha256)? {
                        note_ids.insert(note.key.clone(), existing_id);
                        if chosen {
                            run.outcome.existing += 1;
                            // The app was ended between this note and its links: still as the file says.
                            let unfinished = stats.links + stats.unresolved + stats.attachments > 0
                                && self.inner.db.memo(existing_id)?.is_some_and(|m| m.body == note.body);
                            if unfinished {
                                linking.push((existing_id, entry, note.content_sha256));
                            }
                            run.step();
                        }
                        continue;
                    }
                    if !chosen {
                        continue;
                    }
                    let dir = dir_of(&note.key);
                    let folder_id = match folders.get(dir) {
                        Some(f) => *f,
                        None => {
                            let path: Vec<String> = dir.split('/').filter_map(crate::core::imported_folder_name).collect();
                            match self.inner.db.memo_folder_for_path(run.project_id, run.base_folder, &path) {
                                Ok(f) => {
                                    folders.insert(dir.to_owned(), f);
                                    f
                                }
                                Err(err) => {
                                    run.fail(&note.key, &note.title, lang, &err.to_string());
                                    continue;
                                }
                            }
                        }
                    };
                    let row = ImportedMemo {
                        title: &note.title,
                        body: &note.body,
                        project_id: run.project_id,
                        confidential: run.confidential || note.confidential,
                        created_at: &note.created_at,
                        updated_at: &note.updated_at,
                        tags: &note.tags,
                        source_path: &note.key,
                        content_sha256: &note.content_sha256,
                        folder_id,
                    };
                    match self.inner.db.insert_imported_memo(&row) {
                        Ok((id, withdrawn)) => {
                            self.inner.stop_runs(&withdrawn);
                            note_ids.insert(note.key.clone(), id);
                            run.outcome.created.push(id);
                            if stats.links == 0 {
                                self.finish_imported_note(loaded, &mut files, &all, &note_ids, id, &note, &mut run.outcome);
                            } else {
                                linking.push((id, entry, note.content_sha256));
                            }
                            run.step();
                        }
                        Err(err) => run.fail(&note.key, &note.title, lang, &err.to_string()),
                    }
                }
                Err(err) => {
                    if chosen {
                        run.fail(&entry.key, &entry.fallback_title, lang, &err.to_string());
                    }
                }
            }
        }

        // Pass 2: the links between the notes, now that each has its id.
        if linking.is_empty() {
            return Ok(());
        }
        let known_note_keys: Vec<String> = note_ids.keys().cloned().collect();
        let index = ImportIndex::build(&known_note_keys, &loaded.attachment_keys);
        let mut reader = NoteReader::default();
        for (memo_id, entry, content_sha256) in linking {
            match reader.read(loaded, entry) {
                Ok(note) if note.content_sha256 == content_sha256 => {
                    self.finish_imported_note(loaded, &mut files, &index, &note_ids, memo_id, &note, &mut run.outcome);
                }
                // Its file changed or went during the import: the note keeps the text it was made of.
                Ok(_) => tracing::warn!("an imported note's links are left as they were: its file changed"),
                Err(e) => tracing::warn!("an imported note's links are left as they were: {e:#}"),
            }
        }
        Ok(())
    }

    /// Stores the attachments `note` shows (as [`crate::memo_files`] does) and rewrites its links and
    /// attachments to `steno:note/<id>` and `steno:file/<id>` without touching `updated_at`.
    #[expect(clippy::too_many_arguments, reason = "the state of one import")]
    fn finish_imported_note(
        &self,
        loaded: &LoadedSource,
        files: &mut SourceFiles,
        index: &ImportIndex,
        note_ids: &HashMap<String, i64>,
        memo_id: i64,
        note: &ParsedNote,
        outcome: &mut MemoImportOutcome,
    ) {
        // Avoid attaching the same file twice to the same note if referenced multiple times, or if an
        // ended import had stored it already.
        let mut stored_files: HashMap<String, crate::model::MemoFile> = HashMap::new();
        let already = match self.inner.db.memo_files(memo_id) {
            Ok(already) => already,
            // Left as the file wrote it: importing again finishes it, without attaching a file twice.
            Err(e) => {
                tracing::warn!("an imported note's links are left as they were: {e:#}");
                return;
            }
        };
        let mut converted_here = 0usize;
        let (rewritten, _stats) = scan_and_rewrite_links(&note.key, &note.body, index, |resolved| match resolved {
            ResolvedRef::Note { target_key, label } => {
                let target_id = *note_ids.get(target_key)?;
                converted_here += 1;
                Some(format!("[{}](steno:note/{target_id})", escape_label(label)))
            }
            ResolvedRef::File { file_key, label, embed } => {
                let file = if let Some(existing) = stored_files.get(file_key) {
                    existing.clone()
                } else {
                    let bytes = match read_attachment_bytes(loaded, &mut files.zip, &mut files.budget, file_key) {
                        Ok(b) => b,
                        Err(e) => {
                            tracing::warn!(file = %file_key, "imported attachment skipped: {e:#}");
                            return None;
                        }
                    };
                    let name = file_name_of(file_key);
                    let size = i64::try_from(bytes.len()).unwrap_or(i64::MAX);
                    let kept = already.iter().find(|f| f.name == name && f.size == size).cloned();
                    match kept.map_or_else(|| self.store_memo_file_quiet(memo_id, name, &without_place(&bytes)), Ok) {
                        Ok(f) => {
                            outcome.attachments += 1;
                            stored_files.insert(file_key.clone(), f.clone());
                            f
                        }
                        Err(e) => {
                            tracing::warn!(file = %file_key, "imported attachment not stored: {e:#}");
                            return None;
                        }
                    }
                };
                let prefix = if *embed && file.inline { "!" } else { "" };
                Some(format!("{prefix}[{}](steno:file/{})", escape_label(label), file.id))
            }
            ResolvedRef::UnresolvedWiki { label } => Some(label.clone()),
            ResolvedRef::UnresolvedMd => None,
        });

        if rewritten == note.body {
            return;
        }
        match checked_block("texte de la note", &rewritten, Max::Bytes(MAX_BODY_BYTES)) {
            Ok(valid_body) => match self.inner.db.rewrite_imported_memo_body(memo_id, &note.title, &valid_body, &note.created_at) {
                Ok(withdrawn) => {
                    self.inner.stop_runs(&withdrawn);
                    outcome.links_converted += converted_here;
                }
                Err(e) => tracing::warn!(memo_id, "imported note body rewrite failed: {e:#}"),
            },
            Err(e) => tracing::warn!(memo_id, "rewritten imported note exceeded body limit: {e:#}"),
        }
    }

    /// One list refresh for the whole batch.
    fn end_import(&self, run: ImportRun<'_>) -> MemoImportOutcome {
        if !run.outcome.created.is_empty() {
            self.inner.emit(CoreEvent::Memos(MemosChanged::many()));
        }
        run.outcome
    }
}

/// An import of the computer is not given up.
static NEVER_GIVEN_UP: AtomicBool = AtomicBool::new(false);

/// Where the attachments of one source are read from.
struct SourceFiles {
    zip: Option<Archive<BufReader<std::fs::File>>>,
    budget: u64,
}

/// One import as it goes, over its sources.
struct ImportRun<'a> {
    project_id: Option<i64>,
    base_folder: Option<i64>,
    confidential: bool,
    selected: Option<HashSet<&'a str>>,
    /// Told the number of notes dealt with, after each.
    progress: &'a mut dyn FnMut(usize),
    done: usize,
    cancel: &'a AtomicBool,
    outcome: MemoImportOutcome,
}

impl<'a> ImportRun<'a> {
    fn new(
        project_id: Option<i64>,
        base_folder: Option<i64>,
        request: &'a MemoImportRequest,
        progress: &'a mut dyn FnMut(usize),
        cancel: &'a AtomicBool,
    ) -> Self {
        let selected = (!request.keys.is_empty()).then(|| request.keys.iter().map(String::as_str).collect());
        let confidential = request.confidential;
        Self { project_id, base_folder, confidential, selected, progress, done: 0, cancel, outcome: MemoImportOutcome::default() }
    }

    fn step(&mut self) {
        self.done += 1;
        (self.progress)(self.done);
    }

    fn fail(&mut self, key: &str, title: &str, lang: &str, error: &str) {
        let error = crate::i18n_messages::localize(lang, error);
        self.outcome.failed.push(MemoImportFailure { key: key.to_owned(), title: title.to_owned(), error });
    }
}

#[path = "memo_import_several.rs"]
mod several;

#[cfg(test)]
#[path = "memo_import_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "memo_import_several_tests.rs"]
mod several_tests;
