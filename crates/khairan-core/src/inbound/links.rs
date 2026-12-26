//! `steno:` addresses in note bodies: the grammar and the scanner (`docs/contracts.md` §9, Note
//! references). A link that does not match is ordinary text, never an error. The tables in
//! `fixtures/references/` are shared with the interface's TypeScript mirror (PR B of #1092).

use std::collections::HashMap;
use std::ops::Range;

use crate::model::{LinkKind, LinkRef};
use crate::paths::valid_meeting_id;

/// Longest whole destination, in bytes.
const MAX_ADDRESS: usize = 512;
/// Longest raw label, in bytes.
pub(crate) const MAX_LABEL: usize = 1_000;
/// Longest person key, in characters, once decoded.
const MAX_PERSON: usize = 200;

/// A reference found in a body: to something a note cites (`T` = [`LinkRef`]), or to one of the
/// note's attached files (`T` = its id, [`file_references`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Reference<T = LinkRef> {
    pub link: T,
    pub embed: bool,
    /// The label, unescaped.
    pub label: String,
    /// The whole `![label](dest)` (or `[label](dest)`).
    pub span: Range<usize>,
    /// The raw text between the brackets.
    pub label_span: Range<usize>,
}

fn kind_of(name: &str) -> Option<LinkKind> {
    LinkKind::ALL.into_iter().find(|k| k.as_str() == name)
}

/// A positive decimal id: digits only, no leading zero, within `i64`.
fn valid_id(s: &str) -> bool {
    !s.is_empty() && !s.starts_with('0') && s.bytes().all(|b| b.is_ascii_digit()) && s.parse::<i64>().is_ok()
}

fn hex(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn percent_decode(s: &str) -> Option<String> {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hi = hex(*bytes.get(i + 1)?)?;
            let lo = hex(*bytes.get(i + 2)?)?;
            out.push(hi << 4 | lo);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

pub(crate) fn percent_encode(s: &str) -> String {
    const DIGITS: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(s.len());
    for &b in s.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(b));
        } else {
            out.push('%');
            out.push(char::from(DIGITS[usize::from(b >> 4)]));
            out.push(char::from(DIGITS[usize::from(b & 15)]));
        }
    }
    out
}

/// Whether `target` is the canonical, valid target of `kind`.
fn valid_target(kind: LinkKind, target: &str) -> bool {
    match kind {
        LinkKind::Note | LinkKind::Extract | LinkKind::Project => valid_id(target),
        LinkKind::Meeting => valid_meeting_id(target),
        LinkKind::Action | LinkKind::Decision => target.split_once('/').is_some_and(|(m, id)| valid_meeting_id(m) && valid_id(id)),
        LinkKind::Person => {
            let n = target.chars().count();
            (1..=MAX_PERSON).contains(&n) && !target.chars().any(char::is_control)
        }
    }
}

/// Parses the address of an attached file (`steno:file/<id>`, #1095): its id, `None` when it is
/// not one. Not a [`LinkKind`]: a file belongs to one note, and only that note's own references to
/// it resolve (the owner check of every reader).
pub(crate) fn parse_file_address(dest: &str) -> Option<i64> {
    if dest.len() > MAX_ADDRESS {
        return None;
    }
    let id = dest.strip_prefix("steno:file/")?;
    if valid_id(id) { id.parse().ok() } else { None }
}

/// Parses a whole link destination (`steno:meeting/…`). `None` when it is not a valid address.
pub(crate) fn parse_address(dest: &str) -> Option<LinkRef> {
    if dest.len() > MAX_ADDRESS {
        return None;
    }
    let rest = dest.strip_prefix("steno:")?;
    let (kind, raw) = rest.split_once('/')?;
    let kind = kind_of(kind)?;
    let target = if kind == LinkKind::Person { percent_decode(raw)? } else { raw.to_owned() };
    if valid_target(kind, &target) { Some(LinkRef { kind, target }) } else { None }
}

/// What a reference names, in a text that goes from one of the user's devices to another
/// (`db::device_sync::links`): a thing of this device by its local address, or anything by the name it
/// has on every device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Address {
    Link(LinkRef),
    /// An attached file.
    File(i64),
    /// `steno:<kind>/~<uid>`. No local id starts with `~`: never taken for a local address, and
    /// ordinary text for everything else.
    Named {
        kind: NamedKind,
        uid: String,
    },
}

/// What has a name on every device: everything a note cites but a person, whose key already is one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NamedKind {
    Link(LinkKind),
    File,
}

impl NamedKind {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            NamedKind::Link(kind) => kind.as_str(),
            NamedKind::File => "file",
        }
    }
}

/// Whether `uid` is a name things have on every device: a UUID, as Khairan writes them.
pub(crate) fn valid_uid(uid: &str) -> bool {
    uid.len() == 36 && uuid::Uuid::parse_str(uid).is_ok_and(|u| u.hyphenated().to_string() == uid)
}

/// The address of a thing by the name it has on every device ([`Address::Named`]).
pub(crate) fn named_address(kind: NamedKind, uid: &str) -> String {
    format!("steno:{}/~{uid}", kind.as_str())
}

fn parse_any_address(dest: &str) -> Option<Address> {
    if let Some(link) = parse_address(dest) {
        return Some(Address::Link(link));
    }
    if let Some(id) = parse_file_address(dest) {
        return Some(Address::File(id));
    }
    parse_named(dest).map(|(kind, uid)| Address::Named { kind, uid: uid.to_string() })
}

/// What an address by name ([`Address::Named`]) says.
fn parse_named(dest: &str) -> Option<(NamedKind, &str)> {
    let (kind, uid) = dest.strip_prefix("steno:")?.split_once("/~")?;
    let kind = match kind {
        "file" => NamedKind::File,
        _ => NamedKind::Link(kind_of(kind).filter(|&k| k != LinkKind::Person)?),
    };
    valid_uid(uid).then_some((kind, uid))
}

/// The address of a reference: the inverse of [`parse_address`].
pub(crate) fn address(r: &LinkRef) -> String {
    let target = if r.kind == LinkKind::Person { percent_encode(&r.target) } else { r.target.clone() };
    format!("steno:{}/{target}", r.kind.as_str())
}

/// Whether the target of a reference given by an API client fits the grammar, and its address
/// stays within the length limit.
pub(crate) fn checked_link(r: &LinkRef) -> bool {
    parse_address(&address(r)).as_ref() == Some(r)
}

/// Puts a backslash before `\`, `[` and `]`.
pub(crate) fn escape_label(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if matches!(c, '\\' | '[' | ']') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

fn unescape_label(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\'
            && let Some(&n) = chars.peek()
            && n.is_ascii_punctuation()
        {
            out.push(n);
            chars.next();
        } else {
            out.push(c);
        }
    }
    out
}

const NO_MATCH: usize = usize::MAX;

/// For each `[` of the line that a backslash does not escape, the offset of its matching `]`
/// (`NO_MATCH` when none). One pass, so a long line of brackets stays linear. `\` escapes the next
/// ASCII punctuation character.
fn bracket_matches(line: &str) -> Vec<usize> {
    let bytes = line.as_bytes();
    let mut matches = vec![NO_MATCH; bytes.len()];
    let mut open = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' if bytes.get(i + 1).is_some_and(u8::is_ascii_punctuation) => i += 1,
            b'[' => open.push(i),
            b']' => {
                if let Some(o) = open.pop() {
                    matches[o] = i;
                }
            }
            _ => {}
        }
        i += 1;
    }
    matches
}

/// A line being scanned: its text, where it starts in the body, and its bracket and backtick
/// indexes (built once, so every scan of the line stays linear).
struct Line<'a, T> {
    text: &'a str,
    start: usize,
    matches: Vec<usize>,
    runs: HashMap<usize, Vec<usize>>,
    /// What a destination is a reference to ([`parse_address`], [`parse_file_address`]).
    parse: fn(&str) -> Option<T>,
}

impl<'a, T> Line<'a, T> {
    fn new(text: &'a str, start: usize, parse: fn(&str) -> Option<T>) -> Self {
        Line { text, start, matches: bracket_matches(text), runs: backtick_runs(text), parse }
    }

    /// Tries to read a reference whose `[` is at `open` (`start` is the `!` when embedded). Returns
    /// it and its end offset in the line. The destination is searched within its length limit
    /// only. With `check_label`, a candidate whose label itself holds a reference is not one (a
    /// link cannot contain a link): the caller goes on inside the label and finds the inner one.
    fn parse_at(&self, start: usize, open: usize, embed: bool, check_label: bool) -> Option<(Reference<T>, usize)> {
        let line = self.text;
        let bytes = line.as_bytes();
        let close = self.matches[open];
        let label_start = open + 1;
        if close == NO_MATCH || close - label_start > MAX_LABEL || *bytes.get(close + 1)? != b'(' {
            return None;
        }
        let dest_start = close + 2;
        let window = bytes.get(dest_start..)?;
        let window = &window[..window.len().min(MAX_ADDRESS + 1)];
        let mut dest_len = None;
        for (n, &b) in window.iter().enumerate() {
            match b {
                b')' => {
                    dest_len = Some(n);
                    break;
                }
                b'(' | b'<' | b'>' | b' ' | b'\t' | b'\r' | 0x0b | 0x0c => return None,
                _ => {}
            }
        }
        let dest_len = dest_len?;
        let dest = &line[dest_start..dest_start + dest_len];
        if dest.chars().any(char::is_whitespace) {
            return None;
        }
        let link = (self.parse)(dest)?;
        let raw = &line[label_start..close];
        // The label is at most `MAX_LABEL` bytes, and labels nest only a few dozen deep within
        // that limit (each level needs its own `](steno:…)`), so this stays linear.
        if check_label && raw.contains('[') && self.holds_reference(label_start, close) {
            return None;
        }
        let end = dest_start + dest_len + 1;
        Some((
            Reference {
                link,
                embed,
                label: unescape_label(raw),
                span: self.start + start..self.start + end,
                label_span: self.start + label_start..self.start + close,
            },
            end,
        ))
    }

    /// Reads the references lying within `text[from..to]`, in order, and gives each to `found`
    /// until it returns `false`. With `check_labels`, a candidate whose label holds a reference
    /// is skipped and the scan goes on inside its label.
    fn scan(&self, from: usize, to: usize, check_labels: bool, found: &mut dyn FnMut(Reference<T>) -> bool) {
        let bytes = self.text.as_bytes();
        let mut i = from;
        while i < to {
            let candidate = match bytes[i] {
                b'\\' if bytes.get(i + 1).is_some_and(u8::is_ascii_punctuation) => {
                    i += 2;
                    continue;
                }
                b'`' => {
                    let n = bytes[i..].iter().take_while(|&&b| b == b'`').count();
                    let after = i + n;
                    let at = self.runs.get(&n).map_or(0, |starts| starts.partition_point(|&s| s < after));
                    i = match self.runs.get(&n).and_then(|starts| starts.get(at)) {
                        Some(&closer) => closer + n,
                        None => after,
                    };
                    continue;
                }
                b'!' if bytes.get(i + 1) == Some(&b'[') => self.parse_at(i, i + 1, true, check_labels),
                b'[' => self.parse_at(i, i, false, check_labels),
                _ => None,
            };
            match candidate {
                Some((r, end)) if end <= to => {
                    if !found(r) {
                        return;
                    }
                    i = end;
                }
                _ => i += 1,
            }
        }
    }

    /// Whether `text[from..to]` holds a reference.
    fn holds_reference(&self, from: usize, to: usize) -> bool {
        let mut any = false;
        self.scan(from, to, false, &mut |_| {
            any = true;
            false
        });
        any
    }
}

/// The fence a line opens: its character and run length.
fn fence_open(line: &str) -> Option<(u8, usize)> {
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

fn fence_close(line: &str, fence: (u8, usize)) -> bool {
    let trimmed = line.trim_start_matches(' ');
    if line.len() - trimmed.len() > 3 {
        return false;
    }
    let run = trimmed.bytes().take_while(|&b| b == fence.0).count();
    run >= fence.1 && trimmed[run..].trim().is_empty()
}

/// The starts of the maximal backtick runs of the line, by run length (in increasing order), so a
/// code span's closer is found without scanning the line again.
fn backtick_runs(line: &str) -> HashMap<usize, Vec<usize>> {
    let bytes = line.as_bytes();
    let mut runs: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'`' {
            let n = bytes[i..].iter().take_while(|&&b| b == b'`').count();
            runs.entry(n).or_default().push(i);
            i += n;
        } else {
            i += 1;
        }
    }
    runs
}

fn scan_line<T>(line: &str, line_start: usize, parse: fn(&str) -> Option<T>, out: &mut Vec<Reference<T>>) {
    Line::new(line, line_start, parse).scan(0, line.len(), true, &mut |r| {
        out.push(r);
        true
    });
}

/// A block that holds other blocks, as far as fences need: a quote, or a list item and the width
/// a line needs in front of it to stay in that item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Container {
    Quote,
    Item(usize),
}

/// Containers read on one line at most: past them, the rest of the line is text.
const MAX_CONTAINERS: usize = 32;

/// Spaces at `at`, counting at most `max`.
fn spaces(line: &[u8], at: usize, max: usize) -> usize {
    line.get(at..).unwrap_or_default().iter().take(max).take_while(|&&b| b == b' ').count()
}

/// Whether `line` is a thematic break (`---`, `* * *`), which is not a list item.
fn thematic_break(line: &[u8]) -> bool {
    let at = spaces(line, 0, 4);
    let Some(&c) = line.get(at) else { return false };
    if at > 3 || !matches!(c, b'-' | b'*' | b'_') {
        return false;
    }
    let mut n = 0;
    for &b in &line[at..] {
        match b {
            b' ' | b'\t' => {}
            _ if b == c => n += 1,
            _ => return false,
        }
    }
    n >= 3
}

/// Goes through the line's part of `containers`: a quote needs its `>`, a list item its width in
/// spaces (or a blank line). Returns how many of them the line continues and where they end.
fn continue_containers(line: &[u8], containers: &[Container]) -> (usize, usize) {
    let mut at = 0;
    for (k, c) in containers.iter().enumerate() {
        match *c {
            Container::Quote => {
                let p = at + spaces(line, at, 3);
                if line.get(p) != Some(&b'>') {
                    return (k, at);
                }
                at = p + 1;
                if line.get(at) == Some(&b' ') {
                    at += 1;
                }
            }
            Container::Item(width) => {
                if spaces(line, at, width) == width {
                    at += width;
                } else if line[at..].iter().all(u8::is_ascii_whitespace) {
                    at = line.len();
                } else {
                    return (k, at);
                }
            }
        }
    }
    (containers.len(), at)
}

/// Reads the quote marks and list markers that open new containers from `at`, pushes them on
/// `stack`, and returns where the line's content starts.
fn open_containers(line: &[u8], mut at: usize, stack: &mut Vec<Container>) -> usize {
    while stack.len() < MAX_CONTAINERS {
        let indent = spaces(line, at, 4);
        let p = at + indent;
        if indent > 3 {
            break;
        }
        if line.get(p) == Some(&b'>') {
            stack.push(Container::Quote);
            at = p + 1;
            if line.get(at) == Some(&b' ') {
                at += 1;
            }
            continue;
        }
        let marker = match line.get(p) {
            Some(b'-' | b'*' | b'+') => 1,
            _ => {
                let digits = line.get(p..).unwrap_or_default().iter().take(10).take_while(|b| b.is_ascii_digit()).count();
                if (1..=9).contains(&digits) && matches!(line.get(p + digits), Some(b'.' | b')')) { digits + 1 } else { 0 }
            }
        };
        if marker == 0 || thematic_break(&line[at..]) {
            break;
        }
        let after = p + marker;
        let gap = spaces(line, after, 5);
        let (width, next) = match gap {
            _ if after == line.len() => (indent + marker + 1, after),
            0 => break,
            1..=4 => (indent + marker + gap, after + gap),
            // Five spaces or more: the item's content is an indented code block.
            _ => (indent + marker + 1, after + 1),
        };
        stack.push(Container::Item(width));
        at = next;
    }
    at
}

/// A fenced code block being read: its fence, and the containers it sits in.
struct Fence {
    fence: (u8, usize),
    containers: Vec<Container>,
}

/// The references of a body, in document order. Fenced code blocks and inline code are skipped,
/// including a fence inside a quote or a list item (as far as `Container` follows them).
pub(crate) fn references(body: &str) -> Vec<Reference> {
    scan_body(body, parse_address)
}

/// The references of a body to attached files (`steno:file/<id>`), in document order, read as
/// [`references`] reads the others (code skipped, a link inside a label wins). Whose file each one
/// names is for the reader to check: only the note's own files resolve.
pub(crate) fn file_references(body: &str) -> Vec<Reference<i64>> {
    // Most bodies cite no file: no scan for them.
    if !body.contains("steno:file/") {
        return Vec::new();
    }
    scan_body(body, parse_file_address)
}

/// The references `parse` reads in a body, in document order (see [`references`]).
fn scan_body<T>(body: &str, parse: fn(&str) -> Option<T>) -> Vec<Reference<T>> {
    let mut out = Vec::new();
    text_lines(body, |line, start, _| scan_line(line, start, parse, &mut out));
    out
}

/// A wikilink of a body, as Obsidian writes it: `[[Name]]`, `[[folder/Name#Heading|label]]`. Text
/// like any other, but in a note of a linked folder, where it may name another note of that folder
/// (`memo_sync::wikilinks`, `docs/contracts.md` §9, Linked folder files).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Wikilink {
    /// The file it names, as typed: without its heading, its label or a `.md`.
    pub name: String,
    /// The whole `[[…]]`.
    pub span: Range<usize>,
}

/// The wikilinks of a body, in document order: read as [`references`] reads the others (code
/// skipped, `\[` is text), and never inside one. An embed (`![[…]]`), a link to a heading of the
/// same note (`[[#Heading]]`) and a bracketed label (`[[1]](https://…)`) are not wikilinks.
pub(crate) fn wikilinks(body: &str) -> Vec<Wikilink> {
    let mut out = Vec::new();
    // Most bodies hold none: no scan for them.
    if body.contains("[[") {
        text_lines(body, |line, start, _| scan_wikilinks(line, start, &mut out));
    }
    out
}

/// What a wikilink shows: its label, else what it names with its heading. `raw`: the text between
/// its brackets.
pub(crate) fn wikilink_text(raw: &str) -> &str {
    match raw.split_once('|') {
        Some((_, label)) if !label.trim().is_empty() => label.trim(),
        // `\|`: the bar of a wikilink in a table.
        Some((target, _)) => target.strip_suffix('\\').unwrap_or(target).trim(),
        None => raw.trim(),
    }
}

/// The file the text between a wikilink's brackets names; `None` when it names none.
fn wikilink_name(raw: &str) -> Option<&str> {
    let target = match raw.split_once('|') {
        Some((target, _)) => target.strip_suffix('\\').unwrap_or(target),
        None => raw,
    };
    let name = target.split_once('#').map_or(target, |(name, _)| name).trim().trim_start_matches('/');
    let name = strip_markdown_ext(name);
    (!name.is_empty() && !name.chars().any(char::is_control)).then_some(name)
}

/// What to type between `[[` and `]]` to name the file `name` (no `.md`); `None` when a wikilink
/// cannot hold it (a bracket, a bar, `#` or `\` in it, more than 1,000 bytes).
pub(crate) fn wikilink_to(name: &str) -> Option<String> {
    // A name that itself ends in `.md` is only read whole with another one after it.
    let to = if strip_markdown_ext(name) == name { name.to_string() } else { format!("{name}.md") };
    let held = !to.contains(['[', ']', '|', '#', '\\']) && to.len() <= MAX_LABEL && wikilink_name(&to) == Some(name);
    held.then_some(to)
}

/// `body` with the names of its wikilinks changed: `new_name` gives the one to write in place of a
/// name ([`Wikilink::name`]), `None` to leave it. Headings and labels stay as typed, and so does a
/// wikilink that could not hold its new name (a bracket or a bar in it, more than 1,000 bytes).
pub(crate) fn rename_wikilinks(body: &str, new_name: impl Fn(&str) -> Option<String>) -> String {
    let mut out = String::with_capacity(body.len());
    let mut done = 0;
    for w in wikilinks(body) {
        let Some(to) = new_name(&w.name).and_then(|n| wikilink_to(&n)) else { continue };
        let raw = &body[w.span.start + 2..w.span.end - 2];
        // The name ends at its label or its heading, whichever comes first.
        let end = raw.find('|').map_or(raw.len(), |bar| if raw[..bar].ends_with('\\') { bar - 1 } else { bar });
        let end = raw[..end].find('#').unwrap_or(end);
        let typed = raw[..end].trim();
        let at = raw[..end].len() - raw[..end].trim_start().len();
        let new = format!("{}{to}{}", &raw[..at], &raw[at + typed.len()..]);
        if new.len() > MAX_LABEL {
            continue;
        }
        out.push_str(&body[done..w.span.start + 2]);
        out.push_str(&new);
        done = w.span.end - 2;
    }
    out.push_str(&body[done..]);
    out
}

/// `name` without its `.md` or `.markdown`, whatever their case.
pub(crate) fn strip_markdown_ext(name: &str) -> &str {
    let ext = |e: &str| name.len().checked_sub(e.len()).filter(|&at| name.is_char_boundary(at) && name[at..].eq_ignore_ascii_case(e));
    match ext(".md").or_else(|| ext(".markdown")) {
        Some(at) => &name[..at],
        None => name,
    }
}

fn scan_wikilinks(line: &str, line_start: usize, out: &mut Vec<Wikilink>) {
    if !line.contains("[[") {
        return;
    }
    let bytes = line.as_bytes();
    let runs = backtick_runs(line);
    // A reference, to an attached file too, wins over a wikilink written in its label.
    let mut refs: Vec<Range<usize>> = Vec::new();
    if line.contains("](steno:") {
        let (mut links, mut files) = (Vec::new(), Vec::new());
        scan_line(line, 0, parse_address, &mut links);
        scan_line(line, 0, parse_file_address, &mut files);
        refs.extend(links.into_iter().map(|r| r.span).chain(files.into_iter().map(|r| r.span)));
        refs.sort_by_key(|r| r.start);
    }
    let mut next_ref = 0;
    let mut i = 0;
    while i < bytes.len() {
        while refs.get(next_ref).is_some_and(|r| r.end <= i) {
            next_ref += 1;
        }
        if let Some(r) = refs.get(next_ref).filter(|r| r.contains(&i)) {
            i = r.end;
            continue;
        }
        match bytes[i] {
            b'\\' if bytes.get(i + 1).is_some_and(u8::is_ascii_punctuation) => i += 2,
            b'`' => {
                let n = bytes[i..].iter().take_while(|&&b| b == b'`').count();
                let after = i + n;
                let at = runs.get(&n).map_or(0, |starts| starts.partition_point(|&s| s < after));
                i = runs.get(&n).and_then(|starts| starts.get(at)).map_or(after, |closer| closer + n);
            }
            b'[' if bytes.get(i + 1) == Some(&b'[') => {
                // Looked for within the length limit only, and up to the first bracket: linear.
                let window = &bytes[i + 2..bytes.len().min(i + 2 + MAX_LABEL + 1)];
                let close = window.iter().position(|b| matches!(b, b'[' | b']')).map(|n| i + 2 + n);
                match close.filter(|&c| bytes[c] == b']' && bytes.get(c + 1) == Some(&b']')) {
                    Some(close) => {
                        let end = close + 2;
                        let embed = i > 0 && bytes[i - 1] == b'!';
                        if !embed
                            && bytes.get(end) != Some(&b'(')
                            && let Some(name) = wikilink_name(&line[i + 2..close])
                        {
                            out.push(Wikilink { name: name.to_owned(), span: line_start + i..line_start + end });
                        }
                        i = end;
                    }
                    None => i += 1,
                }
            }
            _ => i += 1,
        }
    }
}

/// A file a body embeds by its path: `![[image.png|label]]` (Obsidian) or `![label](image.png)`.
/// Text like any other, but in a note of a linked folder, where it may name a file of that folder
/// (`memo_sync::embeds`, `docs/contracts.md` §9, Linked folder files).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Embed {
    /// The path, as typed (`%20` decoded in a Markdown image), without what follows a `#`.
    pub target: String,
    /// What to show with it: its label without Obsidian's image size (`|300`, `|300x200`).
    pub label: String,
}

/// The files a body embeds by their path, in document order: read as [`references`] reads the others
/// (code skipped, `\!` is text). An address with a scheme (`https:`, `steno:`, `data:`), a note
/// (`![[Name]]`, `![[Name.md]]`) and a path of more than 1,000 bytes are not among them.
pub(crate) fn embeds(body: &str) -> Vec<Embed> {
    let mut out = Vec::new();
    // Most bodies hold none: no scan for them.
    if body.contains("![") {
        text_lines(body, |line, _, _| scan_embeds(line, &mut out));
    }
    out
}

/// The path of an embedded file; `None` when it names none (no extension, a note, a control
/// character, too long).
fn embed_target(path: &str) -> Option<&str> {
    let path = path.trim();
    let name = path.rsplit_once('/').map_or(path, |(_, n)| n);
    let (stem, ext) = name.rsplit_once('.')?;
    let file = !stem.is_empty() && !ext.is_empty() && strip_markdown_ext(name) == name;
    (file && path.len() <= MAX_LABEL && !path.chars().any(char::is_control)).then_some(path)
}

/// What an embed's label says, `raw` being cut by `|`: its first part that is not an image size.
fn embed_label(raw: &str) -> String {
    let size = |p: &str| {
        let (w, h) = p.split_once('x').unwrap_or((p, "0"));
        [w, h].iter().all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    };
    raw.split('|').map(|p| p.strip_suffix('\\').unwrap_or(p).trim()).find(|p| !p.is_empty() && !size(p)).unwrap_or_default().to_string()
}

/// Whether `dest` starts with a scheme (`https:`).
fn has_scheme(dest: &str) -> bool {
    dest.split_once(':').is_some_and(|(s, _)| {
        s.starts_with(|c: char| c.is_ascii_alphabetic()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'))
    })
}

/// Reads the destination of a Markdown image from `at`, just after its `(`: the path and where the
/// image ends. `<…>` holds a path with spaces; a title may follow. Each part is looked for within
/// [`MAX_LABEL`] bytes, so a long line stays linear.
fn embed_destination(line: &str, at: usize) -> Option<(&str, usize)> {
    let bytes = line.as_bytes();
    let blank = |mut i: usize| {
        while matches!(bytes.get(i), Some(b' ' | b'\t')) {
            i += 1;
        }
        i
    };
    let from = blank(at);
    let window = |from: usize| &bytes[from.min(bytes.len())..bytes.len().min(from + MAX_LABEL + 1)];
    let (dest, mut i) = if bytes.get(from) == Some(&b'<') {
        let end = from + 1 + window(from + 1).iter().position(|b| matches!(b, b'<' | b'>'))?;
        if bytes[end] == b'<' {
            return None;
        }
        (&line[from + 1..end], end + 1)
    } else {
        let mut depth = 0usize;
        let end = window(from).iter().position(|b| match b {
            b' ' | b'\t' => true,
            b'(' => {
                depth += 1;
                false
            }
            b')' if depth == 0 => true,
            b')' => {
                depth -= 1;
                false
            }
            _ => false,
        })?;
        (&line[from..from + end], from + end)
    };
    let after = blank(i);
    if after > i
        && let Some(&quote @ (b'"' | b'\'')) = bytes.get(after)
    {
        let end = after + 1 + window(after + 1).iter().position(|&b| b == quote)?;
        i = end + 1;
    }
    let close = blank(i);
    (bytes.get(close) == Some(&b')')).then_some((dest, close + 1))
}

fn scan_embeds(line: &str, out: &mut Vec<Embed>) {
    if !line.contains("![") {
        return;
    }
    let bytes = line.as_bytes();
    let runs = backtick_runs(line);
    let matches = bracket_matches(line);
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' if bytes.get(i + 1).is_some_and(u8::is_ascii_punctuation) => i += 2,
            b'`' => {
                let n = bytes[i..].iter().take_while(|&&b| b == b'`').count();
                let after = i + n;
                let at = runs.get(&n).map_or(0, |starts| starts.partition_point(|&s| s < after));
                i = runs.get(&n).and_then(|starts| starts.get(at)).map_or(after, |closer| closer + n);
            }
            b'!' if bytes.get(i + 1) == Some(&b'[') => {
                match wiki_embed_at(line, i).or_else(|| markdown_embed_at(line, i, matches[i + 1])) {
                    Some((embed, end)) => {
                        out.extend(embed);
                        i = end;
                    }
                    None => i += 1,
                }
            }
            _ => i += 1,
        }
    }
}

/// The `![[…]]` at `at` and where it ends (`None` in it: it names no file).
fn wiki_embed_at(line: &str, at: usize) -> Option<(Option<Embed>, usize)> {
    let bytes = line.as_bytes();
    if bytes.get(at + 2) != Some(&b'[') {
        return None;
    }
    let from = at + 3;
    let window = &bytes[from..bytes.len().min(from + MAX_LABEL + 1)];
    let close = from + window.iter().position(|b| matches!(b, b'[' | b']'))?;
    if bytes[close] != b']' || bytes.get(close + 1) != Some(&b']') || bytes.get(close + 2) == Some(&b'(') {
        return None;
    }
    let raw = &line[from..close];
    let (target, label) = match raw.split_once('|') {
        Some((t, l)) => (t.strip_suffix('\\').unwrap_or(t), l),
        None => (raw, ""),
    };
    let path = target.split_once('#').map_or(target, |(p, _)| p).trim().trim_start_matches('/');
    let embed = embed_target(path).filter(|p| !has_scheme(p)).map(|p| Embed { target: p.to_string(), label: embed_label(label) });
    Some((embed, close + 2))
}

/// The `![label](path)` at `at`, whose label ends at `close`, and where it ends.
fn markdown_embed_at(line: &str, at: usize, close: usize) -> Option<(Option<Embed>, usize)> {
    let from = at + 2;
    if close == NO_MATCH || line.as_bytes().get(close + 1) != Some(&b'(') || close - from > MAX_LABEL {
        return None;
    }
    let (dest, end) = embed_destination(line, close + 2)?;
    let path = destination_path(dest)?;
    let target = embed_target(&path)?.to_string();
    Some((Some(Embed { target, label: unescape_label(&embed_label(&line[from..close])) }), end))
}

/// Gives each line of `body` outside fenced code to `read`, with where it starts and where its
/// content does, past its quote marks and list markers.
pub(crate) fn text_lines<'a>(body: &'a str, mut read: impl FnMut(&'a str, usize, usize)) {
    let mut fence: Option<Fence> = None;
    // The containers the last line left open, outside fences.
    let mut stack: Vec<Container> = Vec::new();
    let mut offset = 0;
    for raw in body.split_inclusive('\n') {
        let line = raw.strip_suffix('\n').unwrap_or(raw);
        let bytes = line.as_bytes();
        let mut from_containers = None;
        if let Some(f) = &fence {
            let (k, at) = continue_containers(bytes, &f.containers);
            if k == f.containers.len() {
                if fence_close(&line[at..], f.fence) {
                    stack.clone_from(&f.containers);
                    fence = None;
                }
                offset += raw.len();
                continue;
            }
            // A container ended: so did the fence. The line is read as any other.
            stack = f.containers[..k].to_vec();
            from_containers = Some(at);
            fence = None;
        }
        let at = from_containers.unwrap_or_else(|| {
            let (k, at) = continue_containers(bytes, &stack);
            stack.truncate(k);
            at
        });
        let at = open_containers(bytes, at, &mut stack);
        match fence_open(&line[at..]) {
            Some(f) => fence = Some(Fence { fence: f, containers: stack.clone() }),
            None => read(line, offset, at),
        }
        offset += raw.len();
    }
}

/// Replaces each reference's span by what `f` returns; everything else is unchanged.
pub(crate) fn rewrite_references(body: &str, f: impl FnMut(&Reference) -> String) -> String {
    rewrite(body, references(body), f)
}

/// [`rewrite_references`] for the references to attached files ([`file_references`]).
pub(crate) fn rewrite_file_references(body: &str, f: impl FnMut(&Reference<i64>) -> String) -> String {
    let refs = file_references(body);
    if refs.is_empty() {
        return body.to_string();
    }
    rewrite(body, refs, f)
}

/// `body` with each reference to what is still on another of the user's devices ([`Address::Named`]) replaced by what `f`
/// makes of its label: its references to files, or all the others.
pub(crate) fn rewrite_awaited(body: &str, what: Awaited, mut f: impl FnMut(&str) -> String) -> String {
    // Most bodies wait for nothing: no scan for them.
    if !body.contains("/~") {
        return body.to_string();
    }
    let parse: fn(&str) -> Option<()> = match what {
        Awaited::Files => |dest| (parse_named(dest)?.0 == NamedKind::File).then_some(()),
        Awaited::Links => |dest| (parse_named(dest)?.0 != NamedKind::File).then_some(()),
    };
    rewrite(body, scan_body(body, parse), |r| f(&r.label))
}

/// Which references [`rewrite_awaited`] changes.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Awaited {
    Files,
    Links,
}

/// `body` with every address in it changed: `f` gives the one to write in place of what an address
/// names, `None` to leave it. Labels stay as typed and code is skipped, as for [`references`]. A
/// reference inside the label of another (an image that links to a note) changes with it, whichever
/// of the two is the link: none is left behind that would mean something else on another device.
///
/// # Errors
///
/// The first error of `f`.
pub(crate) fn try_rewrite_addresses<E>(body: &str, mut f: impl FnMut(&Address) -> Result<Option<String>, E>) -> Result<String, E> {
    // Most bodies cite nothing: no scan for them.
    if !body.contains("](steno:") {
        return Ok(body.to_string());
    }
    let mut out = String::with_capacity(body.len());
    let mut done = 0;
    for r in scan_nested(body, parse_any_address) {
        if let Some(to) = f(&r.link)? {
            // Between `](` and `)`.
            out.push_str(&body[done..r.label_span.end + 2]);
            out.push_str(&to);
            done = r.span.end - 1;
        }
    }
    out.push_str(&body[done..]);
    Ok(out)
}

/// The references `parse` reads in a body, those inside the label of another one included, in the
/// order of their addresses.
fn scan_nested<T>(body: &str, parse: fn(&str) -> Option<T>) -> Vec<Reference<T>> {
    let mut out: Vec<Reference<T>> = Vec::new();
    text_lines(body, |text, start, _| {
        let line = Line::new(text, start, parse);
        let mut within = vec![(0, text.len())];
        while let Some((from, to)) = within.pop() {
            line.scan(from, to, false, &mut |r| {
                within.push((r.label_span.start - start, r.label_span.end - start));
                out.push(r);
                true
            });
        }
    });
    out.sort_by_key(|r| r.label_span.end);
    out
}

/// The destination that writes the relative path `path` in a Markdown link: what a destination
/// cannot hold is percent-encoded, letters of any language kept as they are. `None`: too long.
pub(crate) fn path_destination(path: &str) -> Option<String> {
    let mut out = String::with_capacity(path.len());
    for c in path.chars() {
        if c.is_alphanumeric() || matches!(c, '-' | '.' | '_' | '~' | '/' | '+' | ',' | '=' | '@' | '&' | '!') {
            out.push(c);
        } else {
            out.push_str(&percent_encode(c.encode_utf8(&mut [0; 4])));
        }
    }
    (out.len() <= MAX_ADDRESS).then_some(out)
}

/// `body` with the destination of its links and images changed: `f` gives the one to write in
/// place of a destination, `None` to leave it. Labels stay as they are, code is skipped, and a
/// destination with spaces, brackets or a title is left out, as for [`references`].
pub(crate) fn rewrite_destinations(body: &str, f: impl Fn(&str) -> Option<String>) -> String {
    let refs: Vec<Reference<String>> = scan_body(body, |d| Some(d.to_owned()));
    rewrite(body, refs, |r| match f(&r.link) {
        Some(to) => format!("{}]({to})", &body[r.span.start..r.label_span.end]),
        None => body[r.span.clone()].to_string(),
    })
}

/// `body` with nothing left of what its links and images point at in Khairan or in a folder: two computers, or a note and its
/// file, say the same with other addresses.
pub(crate) fn without_addresses(body: &str) -> String {
    rewrite_destinations(body, |d| (d.starts_with("steno:") || destination_path(d).is_some()).then(|| "-".to_string()))
}

/// The destinations of the links and images of `body`, as [`rewrite_destinations`] reads them.
pub(crate) fn destinations(body: &str) -> Vec<String> {
    scan_body(body, |d| Some(d.to_owned())).into_iter().map(|r| r.link).collect()
}

/// The path a destination of a Markdown link means: `%20` decoded, what follows a `#` left out;
/// `None` for an address with a scheme.
pub(crate) fn destination_path(dest: &str) -> Option<String> {
    let path = dest.split_once('#').map_or(dest, |(p, _)| p);
    if has_scheme(path) { None } else { Some(percent_decode(path).unwrap_or_else(|| path.to_string())) }
}

/// `body` with the span of each of `refs` (in document order) replaced by what `f` returns.
fn rewrite<T>(body: &str, refs: Vec<Reference<T>>, mut f: impl FnMut(&Reference<T>) -> String) -> String {
    let mut out = String::with_capacity(body.len());
    let mut last = 0;
    for r in refs {
        out.push_str(&body[last..r.span.start]);
        out.push_str(&f(&r));
        last = r.span.end;
    }
    out.push_str(&body[last..]);
    out
}

/// The body with every reference replaced by its unescaped label, for search: to a file too ([`file_references`]), and to what
/// is still on another device ([`Address::Named`]). An address is no word of a note, which would be found by the number of its
/// images.
pub(crate) fn search_text(body: &str) -> String {
    // Most bodies cite nothing: no scan for them.
    if !body.contains("](steno:") {
        return body.to_string();
    }
    // The links first: an image that is one is read in its label.
    let text = rewrite_references(body, |r| r.label.clone());
    let here_or_awaited: fn(&str) -> Option<()> = |dest| parse_file_address(dest).map(|_| ()).or_else(|| parse_named(dest).map(|_| ()));
    let files = scan_body(&text, here_or_awaited);
    rewrite(&text, files, |r| r.label.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    #[derive(Deserialize)]
    struct Target {
        kind: LinkKind,
        target: String,
    }

    #[derive(Deserialize)]
    struct AddressCase {
        address: String,
        #[serde(rename = "ref")]
        link: Option<Target>,
    }

    #[derive(Deserialize)]
    struct RefCase {
        label: String,
        kind: LinkKind,
        target: String,
        embed: bool,
    }

    #[derive(Deserialize)]
    struct BodyCase {
        body: String,
        refs: Vec<RefCase>,
        search_text: String,
    }

    #[test]
    fn addresses_match_the_shared_table() {
        let cases: Vec<AddressCase> = serde_json::from_str(include_str!("../../../../fixtures/references/addresses.json")).unwrap();
        assert!(cases.len() >= 20);
        for c in cases {
            let want = c.link.map(|t| LinkRef { kind: t.kind, target: t.target });
            let got = parse_address(&c.address);
            assert_eq!(got, want, "{}", c.address);
            if let Some(r) = got {
                assert_eq!(address(&r), c.address);
                assert!(checked_link(&r));
            }
        }
    }

    #[test]
    fn bodies_match_the_shared_table() {
        let cases: Vec<BodyCase> = serde_json::from_str(include_str!("../../../../fixtures/references/bodies.json")).unwrap();
        for c in cases {
            let got: Vec<(String, LinkKind, String, bool)> =
                references(&c.body).into_iter().map(|r| (r.label, r.link.kind, r.link.target, r.embed)).collect();
            let want: Vec<(String, LinkKind, String, bool)> = c.refs.into_iter().map(|r| (r.label, r.kind, r.target, r.embed)).collect();
            assert_eq!(got, want, "{:?}", c.body);
            assert_eq!(search_text(&c.body), c.search_text, "{:?}", c.body);
        }
    }

    #[derive(Deserialize)]
    struct WikilinkCase {
        body: String,
        /// `[name, text shown]`.
        links: Vec<(String, String)>,
    }

    #[test]
    fn wikilinks_match_the_shared_table() {
        let cases: Vec<WikilinkCase> = serde_json::from_str(include_str!("../../../../fixtures/references/wikilinks.json")).unwrap();
        assert!(cases.len() >= 30);
        for c in cases {
            let got: Vec<(String, String)> = wikilinks(&c.body)
                .into_iter()
                .map(|w| (w.name, wikilink_text(&c.body[w.span.start + 2..w.span.end - 2]).to_string()))
                .collect();
            assert_eq!(got, c.links, "{:?}", c.body);
        }
    }

    #[derive(Deserialize)]
    struct EmbedCase {
        body: String,
        /// `[path, label]`.
        embeds: Vec<(String, String)>,
    }

    #[test]
    fn embeds_match_the_shared_table() {
        let cases: Vec<EmbedCase> = serde_json::from_str(include_str!("../../../../fixtures/references/embeds.json")).unwrap();
        assert!(cases.len() >= 25);
        for c in cases {
            let got: Vec<(String, String)> = embeds(&c.body).into_iter().map(|e| (e.target, e.label)).collect();
            assert_eq!(got, c.embeds, "{:?}", c.body);
        }
    }

    #[test]
    fn embeds_have_a_bounded_length_and_long_lines_stay_fast() {
        let path = |n: usize| format!("{}.png", "a".repeat(n - 4));
        for (n, held) in [(1_000, 1), (1_001, 0)] {
            assert_eq!(embeds(&format!("![[{}]]", path(n))).len(), held, "{n}");
            assert_eq!(embeds(&format!("![]({})", path(n))).len(), held, "{n}");
        }
        for unit in ["![", "![[", "![[a.png", "![](", "![](<", "![](a \"", "![a](b.png", "![](((", "`![[a.png]]"] {
            let line = unit.repeat(400_000 / unit.len());
            let started = std::time::Instant::now();
            embeds(&line);
            assert!(started.elapsed() < std::time::Duration::from_secs(5), "{unit}: {:?}", started.elapsed());
        }
    }

    #[test]
    fn a_wikilink_takes_a_new_name_and_keeps_the_rest() {
        let to = |body: &str, new: &str| rename_wikilinks(body, |n| (n == "a").then(|| new.to_string()));
        for (body, want) in [
            ("[[a]]", "[[b]]"),
            ("[[ a ]] [[a#H]] [[a#^x|l]] [[a|l#m]] [[/a]]", "[[ b ]] [[b#H]] [[b#^x|l]] [[b|l#m]] [[b]]"),
            ("[[a.md]] [[a.MARKDOWN#H]]", "[[b]] [[b#H]]"),
            ("| [[a\\|l]] |", "| [[b\\|l]] |"),
            ("[[c]] `[[a]]` \\[[a]] ![[a]] [[a]](x)", "[[c]] `[[a]]` \\[[a]] ![[a]] [[a]](x)"),
            ("é [[a]] é [[a]] é", "é [[b]] é [[b]] é"),
            ("rien", "rien"),
        ] {
            assert_eq!(to(body, "b"), want, "{body}");
        }
        // Read back as the new name, or left alone.
        assert_eq!(to("[[a]]", "b.md"), "[[b.md.md]]");
        for impossible in ["x]y", "x[y", "x|y", "x#y", "x\\", "", " ", &"x".repeat(MAX_LABEL + 1)] {
            assert_eq!(to("[[a]]", impossible), "[[a]]", "{impossible:?}");
        }
    }

    #[test]
    fn long_lines_of_wikilinks_stay_fast() {
        let started = std::time::Instant::now();
        for unit in ["[", "[[a", "[[a]", "[[a]](", "![["] {
            assert!(wikilinks(&unit.repeat((1 << 20) / unit.len())).is_empty(), "{unit}");
        }
        assert_eq!(wikilinks(&"`[[a]]".repeat(100_000)).len(), 50_000);
        assert_eq!(wikilinks(&"[[a]]".repeat(200_000)).len(), 200_000);
        assert_eq!(wikilinks(&"[a](steno:note/1)[[b]]".repeat(40_000)).len(), 40_000);
        assert!(started.elapsed() < std::time::Duration::from_secs(10), "{:?}", started.elapsed());
    }

    #[test]
    fn spans_cover_the_whole_link_and_the_raw_label() {
        let body = "voir [A\\]](steno:note/1) puis";
        let r = &references(body)[0];
        assert_eq!(r.span, 5..24);
        assert_eq!(&body[r.span.clone()], "[A\\]](steno:note/1)");
        assert_eq!(&body[r.label_span.clone()], "A\\]");
        let body = "é ![x](steno:extract/7)";
        let r = &references(body)[0];
        assert_eq!(&body[r.span.clone()], "![x](steno:extract/7)");
        assert_eq!(&body[r.label_span.clone()], "x");
    }

    #[test]
    fn escape_then_parse_round_trips() {
        for s in ["Budget [v2]", "a\\b", "][", "Budget [v2] \\ brouillon"] {
            let body = format!("[{}](steno:note/1)", escape_label(s));
            assert_eq!(references(&body)[0].label, s);
        }
    }

    #[test]
    fn a_link_inside_a_label_is_the_reference() {
        let body = "[voir [Budget gelé](steno:meeting/2026-03-12-1000-cygne)](steno:note/2)";
        let refs = references(body);
        assert_eq!(refs.len(), 1);
        assert_eq!(refs[0].link, LinkRef { kind: LinkKind::Meeting, target: "2026-03-12-1000-cygne".into() });
        assert_eq!(&body[refs[0].span.clone()], "[Budget gelé](steno:meeting/2026-03-12-1000-cygne)");
        // An embed inside a label, and a link inside an embed's label, too.
        let refs = references("[a ![b](steno:extract/3)](steno:note/2)");
        assert_eq!((refs.len(), refs[0].link.kind, refs[0].embed), (1, LinkKind::Extract, true));
        let refs = references("![a [b](steno:note/3)](steno:extract/2)");
        assert_eq!((refs.len(), refs[0].link.kind, refs[0].embed), (1, LinkKind::Note, false));
        // Brackets that are not a reference keep the outer one; so does a reference in a code span.
        assert_eq!(references("[a [b](https://e.org) c](steno:note/2)")[0].link.target, "2");
        assert_eq!(references("[a `[b](steno:note/3)` c](steno:note/2)")[0].link.target, "2");
        // Three levels: the innermost one only.
        let refs = references("[[[x](steno:note/1)](steno:note/2)](steno:note/3)");
        assert_eq!(refs.iter().map(|r| r.link.target.as_str()).collect::<Vec<_>>(), ["1"]);
    }

    #[test]
    fn rewrite_replaces_only_references() {
        let out = rewrite_references("x [a](steno:note/1) [b](https://e.org)", |r| r.label.clone());
        assert_eq!(out, "x a [b](https://e.org)");
    }

    #[test]
    fn long_lines_stay_fast() {
        let started = std::time::Instant::now();
        for unit in ["[a](x", "[", "[a]("] {
            let body = unit.repeat((1 << 20) / unit.len());
            assert!(references(&body).is_empty());
            assert_eq!(search_text(&body), body);
        }
        let body = "[a](steno:note/1)".repeat(60_000);
        assert_eq!(references(&body).len(), 60_000);
        let mut body = String::new();
        for n in 1..=1_000 {
            body.push_str(&"`".repeat(n));
            body.push('x');
        }
        body.push_str(&"y".repeat((1 << 20) - body.len()));
        assert!(references(&body).is_empty());
        assert_eq!(search_text(&body), body);
        // A quadratic scan of 1 MiB takes minutes: the budget only has to tell that apart from a
        // slow debug build on a CI runner.
        assert!(started.elapsed() < std::time::Duration::from_secs(10), "{:?}", started.elapsed());
    }

    #[test]
    fn fences_in_containers_stay_fast() {
        let started = std::time::Instant::now();
        let size = 1 << 20;
        // A fence inside 32 nested containers that never closes, over 1 MiB of code lines; then
        // 1 MiB of blank lines under deep list items, and a 1 MiB line of list markers.
        let line = "  ".repeat(31) + "> [a](steno:note/1)\n";
        let body = "- ".repeat(31) + "> ```\n" + &line.repeat(size / line.len());
        assert!(references(&body).is_empty());
        let body = "- ".repeat(32) + "x\n" + &"\n".repeat(size) + "```\n[a](steno:note/1)";
        assert!(references(&body).is_empty());
        let body = "- ".repeat(size / 2) + "x\n```\n[a](steno:note/1)";
        assert!(references(&body).is_empty());
        assert!(started.elapsed() < std::time::Duration::from_secs(10), "{:?}", started.elapsed());
    }

    #[test]
    fn nested_labels_stay_fast() {
        let started = std::time::Instant::now();
        // Nested labels, each holding the inner reference at its end: every level scans its label.
        let block = "[".repeat(31) + &"x".repeat(500) + "[a](steno:note/1)" + &"](steno:note/1)".repeat(31);
        let body = block.repeat((1 << 20) / block.len());
        assert_eq!(references(&body).len(), (1 << 20) / block.len());
        assert!(started.elapsed() < std::time::Duration::from_secs(10), "{:?}", started.elapsed());
    }

    #[test]
    fn limits_hold() {
        let long_label = "a".repeat(1_001);
        assert!(references(&format!("[{long_label}](steno:note/1)")).is_empty());
        let ok_label = "a".repeat(1_000);
        assert_eq!(references(&format!("[{ok_label}](steno:note/1)")).len(), 1);
        assert!(!checked_link(&LinkRef { kind: LinkKind::Note, target: "012".into() }));
        assert!(!checked_link(&LinkRef { kind: LinkKind::Person, target: "é".repeat(201) }));
        assert!(!checked_link(&LinkRef { kind: LinkKind::Person, target: "é".repeat(100) + "é".repeat(100).as_str() }));
    }

    #[test]
    fn file_addresses_are_read_apart_from_links() {
        assert_eq!(parse_file_address("steno:file/12"), Some(12));
        for not in ["steno:file/0", "steno:file/012", "steno:file/-1", "steno:file/1/2", "steno:file/", "steno:files/1", "steno:file/x"] {
            assert_eq!(parse_file_address(not), None, "{not}");
        }
        assert_eq!(parse_file_address(&format!("steno:file/{}", "9".repeat(30))), None, "beyond i64");
        // A file is not a kind of reference: the links never see it, the files only see files.
        assert_eq!(parse_address("steno:file/12"), None);
        let body = "![plan](steno:file/3) et [devis](steno:file/4), voir [Nova](steno:project/2)\n`[x](steno:file/5)`\n```\n[y](steno:file/6)\n```";
        let files: Vec<(i64, bool, String)> = file_references(body).into_iter().map(|r| (r.link, r.embed, r.label)).collect();
        assert_eq!(files, [(3, true, "plan".to_string()), (4, false, "devis".to_string())]);
        assert_eq!(references(body).len(), 1);
        // Inside another reference's label, the outer one is the link and the file is the file.
        let nested = "[![x](steno:file/1)](steno:note/2)";
        assert_eq!(references(nested).len(), 1);
        assert_eq!(file_references(nested).iter().map(|r| r.link).collect::<Vec<_>>(), [1]);
        assert_eq!(rewrite_file_references("a ![p](steno:file/3) b", |r| format!("<{}>", r.link)), "a <3> b");
        assert_eq!(rewrite_file_references("rien", |_| unreachable!()), "rien");
    }

    /// A note and its file, or two computers, say the same with other addresses.
    #[test]
    fn a_text_is_the_same_whatever_its_links_point_at_here() {
        let same = without_addresses("[Budget](steno:note/12) et ![plan](steno:file/3)");
        assert_eq!(same, without_addresses("[Budget](steno:note/40) et ![plan](Fichiers/plan%20%282%29.png)"));
        assert_ne!(same, without_addresses("[Devis](steno:note/12) et ![plan](steno:file/3)"), "what is read is not");
        assert_ne!(same, without_addresses("[Budget](steno:note/12), ![plan](steno:file/3)"));
        for kept in ["Rien de tout cela.", "[un site](https://example.org/a)", "`[Budget](steno:note/12)`"] {
            assert_eq!(without_addresses(kept), kept);
        }
    }

    #[test]
    fn addresses_change_and_the_rest_of_the_text_stays() {
        const U: &str = "0191e0a0-7c1e-7cc3-98c4-dc0c0c07398f";
        let rewrite = |body: &str| {
            try_rewrite_addresses(body, |a| {
                Ok::<_, std::convert::Infallible>(match a {
                    Address::Link(l) if l.kind == LinkKind::Person => None,
                    Address::Link(l) => Some(named_address(NamedKind::Link(l.kind), U)),
                    Address::File(_) => Some(named_address(NamedKind::File, U)),
                    Address::Named { kind, uid } => Some(format!("steno:{}/{}", kind.as_str(), if uid == U { 7 } else { 8 })),
                })
            })
            .unwrap()
        };
        let there = format!(
            "Voir [a \\] b](steno:note/~{U}) et ![Plan](steno:file/~{U}), [Ana](steno:person/ana), `[x](steno:note/5)`\n\
             [un [deux](steno:project/~{U}) [trois](steno:note/~{U})](steno:note/~{U}) [![Plan](steno:file/~{U})](steno:note/~{U})\n\
             ```\n[x](steno:note/5)\n```\n"
        );
        let here = "Voir [a \\] b](steno:note/7) et ![Plan](steno:file/7), [Ana](steno:person/ana), `[x](steno:note/5)`\n\
             [un [deux](steno:project/7) [trois](steno:note/7)](steno:note/7) [![Plan](steno:file/7)](steno:note/7)\n\
             ```\n[x](steno:note/5)\n```\n";
        assert_eq!(rewrite(here), there);
        assert_eq!(rewrite(&there), here);
        assert_eq!(rewrite("no reference"), "no reference");
        // Not a name: ordinary text, or a person of that key.
        for text in [format!("[x](steno:note/~{})", U.to_uppercase()), "[x](steno:note/~57)".to_string(), format!("[x](steno:other/~{U})")]
        {
            assert_eq!(rewrite(&text), text);
            assert_eq!(references(&text), []);
        }
        let person = format!("[x](steno:person/~{U})");
        assert_eq!(rewrite(&person), person);
        // For everything else, a named thing is ordinary text: only the person is cited there.
        assert_eq!(references(&there).iter().map(|r| r.link.kind).collect::<Vec<_>>(), [LinkKind::Person]);
    }
}
