//! A meeting's summary as a Word file (#1033): what the printed summary holds (title, date,
//! participants, summary, actions, the user's notes), never the transcript. A `.docx` is a zip of
//! XML parts; its look comes from named styles only, so it can be changed from Word's Styles pane.
//!
//! The summary is Markdown written by an AI, read here for what summaries hold: headings, nested
//! lists, tasks, tables, quotes, rules, code, bold, italic, strikethrough and links. Whatever the
//! text holds, the file is a valid document, and reading it takes a time proportional to its
//! length.

use crate::db::Db;
use crate::i18n::tr;
use anyhow::{Context, Result};
use std::collections::{HashMap, HashSet};
use std::io::{Cursor, Write};

/// The Word file of a meeting. Every database read is done before the file is built.
pub(super) fn meeting(db: &Db, id: &str, lang: &str, translation: Option<&str>) -> Result<Vec<u8>> {
    let d = super::exported_detail(db, id, translation)?;
    let invited = db.participants(id)?;
    let notes = db.public_notes(id, lang)?;
    let names = super::export_names(&d.speakers, &[], lang);
    let notes = super::notes_markdown(&notes, &d.meeting, &[], &names, lang);

    let title = crate::report::meeting_title(&d.meeting, lang);
    let mut doc = Document::default();
    doc.paragraph("Title", &title);
    doc.paragraph("Subtitle", &crate::report::meeting_date(&d.meeting, lang));
    // Those invited, then the speakers given a name who are not among them.
    let mut seen = HashSet::new();
    let participants: Vec<&str> = invited
        .iter()
        .map(|p| p.name.as_str())
        .chain(d.speakers.iter().filter_map(|s| s.display_name.as_deref()))
        .map(str::trim)
        .filter(|n| !n.is_empty() && seen.insert(crate::text::normalize(n)))
        .collect();
    if !participants.is_empty() {
        doc.paragraph(
            "Normal",
            &format!("{}{}{}", tr(lang, "Participants", "Participants"), super::separator(lang), participants.join(", ")),
        );
    }

    let mut blocks = match super::summary_markdown(&d) {
        Some(md) => {
            let mut blocks = read_blocks(&md, false);
            // The summary's own title line repeats the document's.
            if matches!(blocks.first(), Some(Block::Heading { level: 1, .. })) {
                blocks.remove(0);
            }
            blocks
        }
        None => vec![Block::Para { style: "Normal", text: format!("_({})_", tr(lang, "pas encore de compte rendu", "no summary yet")) }],
    };
    if !d.actions.is_empty() {
        place_actions(&mut blocks, actions_table(&d, lang));
    }
    blocks.extend(read_blocks(&notes, true));
    for block in &blocks {
        doc.block(block);
    }
    doc.package(&title, if lang == "en" { "en-US" } else { "fr-FR" })
}

/// The actions as a table: what, who, when, done.
fn actions_table(d: &crate::model::MeetingDetail, lang: &str) -> Block {
    // An owner is a name, or a speaker label: shown as the transcript shows that speaker.
    let speakers = crate::prompts::speaker_names(&d.speakers);
    let header = [tr(lang, "Quoi", "What"), tr(lang, "Qui", "Who"), tr(lang, "Échéance", "When"), tr(lang, "Fait", "Done")];
    let rows = d
        .actions
        .iter()
        .map(|a| {
            let owner = a.owner.as_deref().map(|o| speakers.get(o).cloned().unwrap_or_else(|| super::export_label(o, lang)));
            let done = if a.status == "done" { "☒" } else { "☐" };
            vec![a.text.clone(), owner.unwrap_or_else(|| "—".into()), a.due.clone().unwrap_or_else(|| "—".into()), done.into()]
        })
        .collect();
    Block::Table { header: header.to_vec(), rows, widths: Some(&[5238, 2000, 1500, 900]) }
}

/// Puts the actions table in place of the body of the summary's Actions section (in any language:
/// its marker), else under a heading of its own at the end.
fn place_actions(blocks: &mut Vec<Block>, table: Block) {
    let start = blocks.iter().position(|b| matches!(b, Block::Heading { level: 2, text } if crate::report::heading_is(text, "Actions")));
    match start {
        Some(i) => {
            let end = blocks
                .iter()
                .skip(i + 1)
                .position(|b| matches!(b, Block::Heading { level: 1 | 2, .. }))
                .map_or(blocks.len(), |n| i + 1 + n);
            blocks.splice(i + 1..end, [table]);
        }
        None => blocks.extend([Block::Heading { level: 2, text: "Actions".into() }, table]),
    }
}

// ---------------------------------------------------------------- Markdown blocks

enum Block {
    /// `level`: the number of `#`.
    Heading {
        level: usize,
        text: String,
    },
    Para {
        style: &'static str,
        text: String,
    },
    /// `number`: the number an ordered list starts at, and which list it is; `None` for a bullet.
    Item {
        depth: usize,
        number: Option<(usize, u32)>,
        text: String,
    },
    Code(String),
    Table {
        header: Vec<String>,
        rows: Vec<Vec<String>>,
        widths: Option<&'static [u32]>,
    },
    Rule,
}

/// Levels a list style exists for.
const LIST_LEVELS: usize = 5;
/// Columns Word accepts in a table.
const MAX_COLUMNS: usize = 63;

/// An open list level: the column of its marker, and for an ordered one, which list it is.
struct Level {
    indent: usize,
    number: Option<(usize, u32)>,
}

/// The blocks of `md`. `keep_lines`: a line break typed in a paragraph or an item stays one
/// (the notes), else it reads as a space, as Markdown does.
fn read_blocks(md: &str, keep_lines: bool) -> Vec<Block> {
    let md = md.replace("\r\n", "\n");
    let lines: Vec<&str> = md.split(['\n', '\r']).collect();
    let mut blocks: Vec<Block> = Vec::new();
    let mut lists: Vec<Level> = Vec::new();
    let mut ordered = 0;
    let mut blank = false;
    // Whether the last block is a paragraph or an item the next line may continue.
    let mut open = false;
    let mut i = 0;
    while let Some(line) = lines.get(i) {
        i += 1;
        let text = line.trim_start();
        let indent = line.len() - text.len() + 3 * line.len().saturating_sub(line.trim_start_matches('\t').len());
        if text.is_empty() {
            blank = true;
            continue;
        }
        let after_blank = std::mem::take(&mut blank);
        if let Some(fence) = fence_of(text) {
            while let Some(code) = lines.get(i) {
                i += 1;
                if code.trim_start().starts_with(fence) && code.trim().trim_start_matches(&fence[..1]).is_empty() {
                    break;
                }
                let spaces = code.len() - code.trim_start_matches(' ').len();
                blocks.push(Block::Code(code.get(spaces.min(indent)..).unwrap_or_default().to_string()));
            }
            lists.clear();
            open = false;
        } else if let Some((level, title)) = heading(text) {
            blocks.push(Block::Heading { level, text: title.to_string() });
            lists.clear();
            open = false;
        } else if is_rule(text) {
            blocks.push(Block::Rule);
            lists.clear();
            open = false;
        } else if text.contains('|') && lines.get(i).is_some_and(|next| is_separator(next)) {
            let header = cells(text);
            i += 1;
            let mut rows = Vec::new();
            while let Some(row) = lines.get(i).filter(|l| l.contains('|')) {
                rows.push(cells(row));
                i += 1;
            }
            blocks.push(Block::Table { header, rows, widths: None });
            lists.clear();
            open = false;
        } else if text.starts_with('>') {
            // Every level of quotation reads as one; a list in it keeps its markers as text.
            let quoted = text.trim_start_matches(['>', ' ', '\t']);
            let continues = !after_blank && matches!(blocks.last(), Some(Block::Para { style: "Quote", .. }));
            let item = list_marker(quoted);
            if quoted.is_empty() {
                blank = true;
            } else if let (Some(Block::Para { text, .. }), true, None) = (blocks.last_mut(), continues, &item) {
                join(text, quoted, keep_lines);
            } else {
                let text = match item {
                    Some((None, rest)) => format!("• {rest}"),
                    _ => quoted.to_string(),
                };
                blocks.push(Block::Para { style: "Quote", text });
            }
            lists.clear();
            open = false;
        } else if let Some((start, rest)) = list_marker(text) {
            while lists.last().is_some_and(|l| l.indent > indent) {
                lists.pop();
            }
            let deeper = lists.last().is_none_or(|l| indent >= l.indent + 2);
            // A list that changes its kind at the same level is another list.
            let other = !deeper && lists.last().is_some_and(|l| l.number.is_some() != start.is_some());
            if other {
                lists.pop();
            }
            if deeper || other {
                let number = start.map(|s| {
                    ordered += 1;
                    (ordered, s)
                });
                lists.push(Level { indent, number });
            }
            let depth = lists.len().min(LIST_LEVELS) - 1;
            let text = match rest.get(..4) {
                Some("[ ] ") => format!("☐ {}", &rest[4..]),
                Some("[x] " | "[X] ") => format!("☒ {}", &rest[4..]),
                _ => rest.to_string(),
            };
            blocks.push(Block::Item { depth, number: lists.last().and_then(|l| l.number), text });
            open = true;
        } else {
            let more = match blocks.last_mut() {
                Some(Block::Item { text: previous, .. }) if open && (!after_blank || indent >= 2) => Some(previous),
                Some(Block::Para { style: "Normal", text: previous }) if open && !after_blank => Some(previous),
                _ => None,
            };
            match more {
                Some(previous) => join(previous, text, keep_lines || after_blank),
                None => {
                    blocks.push(Block::Para { style: "Normal", text: text.to_string() });
                    lists.clear();
                    open = true;
                }
            }
        }
    }
    blocks
}

/// Adds the next line of a paragraph: a line break where one was typed with two spaces or a
/// backslash (or with `keep`), else a space.
fn join(text: &mut String, line: &str, keep: bool) {
    let hard = text.ends_with("  ") || text.ends_with('\\');
    if text.ends_with('\\') {
        text.pop();
    }
    text.truncate(text.trim_end().len());
    text.push(if keep || hard { '\n' } else { ' ' });
    text.push_str(line);
}

fn fence_of(text: &str) -> Option<&str> {
    let mark = text.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let len = text.len() - text.trim_start_matches(mark).len();
    // "```a```" on one line is inline code.
    (len >= 3 && !(mark == '`' && text[len..].contains('`'))).then(|| &text[..len])
}

fn heading(text: &str) -> Option<(usize, &str)> {
    let rest = text.trim_start_matches('#');
    let level = text.len() - rest.len();
    ((1..=6).contains(&level) && (rest.is_empty() || rest.starts_with([' ', '\t']))).then(|| (level, rest.trim()))
}

fn is_rule(text: &str) -> bool {
    let mut marks = text.chars().filter(|c| !c.is_whitespace());
    let Some(first) = marks.next().filter(|c| matches!(c, '-' | '*' | '_')) else { return false };
    let mut count = 1;
    marks.all(|c| {
        count += 1;
        c == first
    }) && count >= 3
}

fn is_separator(line: &str) -> bool {
    line.contains('-') && line.contains('|') && line.chars().all(|c| matches!(c, '|' | '-' | ':' | ' ' | '\t'))
}

/// The cells of a table row, `\|` being a bar in a cell.
fn cells(line: &str) -> Vec<String> {
    let line = line.trim();
    let line = line.strip_prefix('|').unwrap_or(line);
    let mut out = vec![String::new()];
    let mut escaped = false;
    for c in line.chars() {
        if c == '|' && !escaped {
            out.push(String::new());
        } else if let Some(cell) = out.last_mut() {
            if c == '|' {
                cell.pop();
            }
            cell.push(c);
        }
        escaped = c == '\\' && !escaped;
    }
    // The closing bar of the row opens no cell.
    if line.ends_with('|') && !line.ends_with("\\|") {
        out.pop();
    }
    out.truncate(MAX_COLUMNS);
    out.iter().map(|c| c.trim().to_string()).collect()
}

/// The marker of a list item: the start number of an ordered one, and the item's text.
fn list_marker(text: &str) -> Option<(Option<u32>, &str)> {
    let (number, rest) = match text.strip_prefix(['-', '*', '+', '•']) {
        Some(rest) => (None, rest),
        None => {
            let digits = text.len() - text.trim_start_matches(|c: char| c.is_ascii_digit()).len();
            if !(1..=9).contains(&digits) {
                return None;
            }
            let rest = text[digits..].strip_prefix(['.', ')'])?;
            (Some(text[..digits].parse().unwrap_or(1)), rest)
        }
    };
    (rest.is_empty() || rest.starts_with([' ', '\t'])).then(|| (number, rest.trim_start()))
}

// ---------------------------------------------------------------- Markdown inline

/// A stretch of text with one look.
#[derive(Debug, Clone, Default)]
struct Run {
    text: String,
    bold: bool,
    italic: bool,
    strike: bool,
    code: bool,
    link: Option<String>,
}

enum Token {
    Text(String),
    Code(String),
    Link {
        label: Vec<Run>,
        url: String,
    },
    /// A run of `*`, `_` or `~`; `count`: the marks still written as text.
    Marks {
        mark: u8,
        count: usize,
        open: bool,
        close: bool,
    },
}

/// Longest address written as a link (Word refuses longer ones).
const MAX_URL: usize = 2048;

/// The runs of a paragraph's Markdown. `links`: whether links are read (not inside a link).
fn inlines(s: &str, links: bool) -> Vec<Run> {
    style(tokens(s, links))
}

fn tokens(s: &str, links: bool) -> Vec<Token> {
    let b = s.as_bytes();
    // Where each run of backquotes starts, by its length, and what closes each `[` and `(`: read
    // once here, so that marks never closed cost no more than any other.
    let mut ticks: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut brackets: HashMap<usize, usize> = HashMap::new();
    let mut parens: HashMap<usize, usize> = HashMap::new();
    let mut opened = Vec::new();
    let mut opened_parens = Vec::new();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'`' => {
                let n = run_length(b, i);
                ticks.entry(n).or_default().push(i);
                i += n;
                continue;
            }
            b'\\' => i += 1,
            b'[' => opened.push(i),
            b']' => {
                if let Some(from) = opened.pop() {
                    brackets.insert(from, i);
                }
            }
            b'(' => opened_parens.push(i),
            b')' => {
                if let Some(from) = opened_parens.pop() {
                    parens.insert(from, i);
                }
            }
            _ => {}
        }
        i += 1;
    }

    let mut out = Vec::new();
    let mut text = String::new();
    let mut comments_close = true;
    // The next `>` at or after the current position, and the end of an address found unreadable:
    // neither is looked for twice.
    let mut next_gt = s.find('>');
    let mut no_address_before = 0;
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        let token = match c {
            b'\\' if b.get(i + 1).is_some_and(u8::is_ascii_punctuation) => {
                text.push(char::from(b[i + 1]));
                i += 2;
                continue;
            }
            b'`' => {
                let n = run_length(b, i);
                let close = ticks.get(&n).and_then(|at| at.get(at.partition_point(|&p| p <= i)));
                if let Some(&close) = close {
                    let code = s[i + n..close].replace('\n', " ");
                    let padded = code.len() > 2 && code.starts_with(' ') && code.ends_with(' ');
                    let code = if padded { code[1..code.len() - 1].to_string() } else { code };
                    Some((Token::Code(code), close + n))
                } else {
                    text.push_str(&s[i..i + n]);
                    i += n;
                    continue;
                }
            }
            b'<' => {
                let rest = &s[i..];
                if rest.starts_with("<!--") && comments_close {
                    match rest.find("-->") {
                        Some(end) => {
                            i += end + 3;
                            continue;
                        }
                        None => comments_close = false,
                    }
                }
                if let Some(tag) = ["<br>", "<br/>", "<br />"].iter().find(|t| rest.as_bytes().starts_with(t.as_bytes())) {
                    text.push('\n');
                    i += tag.len();
                    continue;
                }
                // `<address>`.
                if next_gt.is_some_and(|at| at < i) {
                    next_gt = s[i..].find('>').map(|at| i + at);
                }
                let end = next_gt.map(|at| at - i).filter(|&end| end <= MAX_URL + 1);
                end.filter(|_| links).and_then(|end| {
                    let inside = &rest[1..end];
                    let url = web_address(inside)?;
                    Some((Token::Link { label: vec![Run { text: inside.to_string(), ..Run::default() }], url }, i + end + 1))
                })
            }
            b'[' | b'!' => {
                let from = if c == b'!' { i + 1 } else { i };
                brackets.get(&from).and_then(|&to| {
                    let close = *parens.get(&(to + 1))?;
                    if close - to > 2 * MAX_URL {
                        return None;
                    }
                    let (target, end) = (destination(&s[to + 2..close]), close + 1);
                    let label = &s[from + 1..to];
                    // No image is ever referenced: one reads as its description.
                    let url = web_address(target).filter(|_| c == b'[');
                    if !links {
                        return None;
                    }
                    let label = inlines(label, false);
                    Some(match url {
                        Some(url) => (Token::Link { label, url }, end),
                        None => (Token::Link { label, url: String::new() }, end),
                    })
                })
            }
            b'h' if links && i >= no_address_before && (i == 0 || !b[i - 1].is_ascii_alphanumeric()) => {
                let rest = &s[i..];
                if rest.starts_with("http://") || rest.starts_with("https://") {
                    let end = rest.find(|c: char| c.is_whitespace() || c == '<').unwrap_or(rest.len());
                    let found = bare_address(&rest[..end]);
                    if found.is_none() {
                        no_address_before = i + end;
                    }
                    found.map(|(len, url)| {
                        let written = rest[..len].to_string();
                        (Token::Link { label: vec![Run { text: written, ..Run::default() }], url }, i + len)
                    })
                } else {
                    None
                }
            }
            b'*' | b'_' | b'~' => {
                let n = run_length(b, i);
                let before = s[..i].chars().next_back();
                let after = s[i + n..].chars().next();
                let mut open = after.is_some_and(|c| !c.is_whitespace());
                let mut close = before.is_some_and(|c| !c.is_whitespace());
                // `snake_case` is a name, not emphasis.
                if c == b'_' {
                    open &= !before.is_some_and(char::is_alphanumeric);
                    close &= !after.is_some_and(char::is_alphanumeric);
                }
                if c == b'~' && n != 2 {
                    (open, close) = (false, false);
                }
                Some((Token::Marks { mark: c, count: n, open, close }, i + n))
            }
            _ => None,
        };
        match token {
            Some((token, next)) => {
                if !text.is_empty() {
                    out.push(Token::Text(std::mem::take(&mut text)));
                }
                out.push(token);
                i = next;
            }
            None => {
                let Some(c) = s[i..].chars().next() else { break };
                text.push(c);
                i += c.len_utf8();
            }
        }
    }
    if !text.is_empty() {
        out.push(Token::Text(text));
    }
    out
}

fn run_length(b: &[u8], from: usize) -> usize {
    b[from..].iter().take_while(|&&c| c == b[from]).count()
}

/// The address of what stands between the parentheses of a link: `address "title"`.
fn destination(inside: &str) -> &str {
    let target = inside.trim();
    match target.strip_prefix('<') {
        Some(t) => t.split('>').next().unwrap_or(t),
        None => target.split([' ', '\t', '\n']).next().unwrap_or(target),
    }
}

/// An address written as it is in the text (`word`: from `http` to the next space): its length
/// there and the link's target, without the punctuation that follows it.
fn bare_address(word: &str) -> Option<(usize, String)> {
    // Cheaper than reading a word too long to be an address.
    if word.len() > 2 * MAX_URL {
        return None;
    }
    let mut url = word;
    let mut unopened = url.matches(')').count().saturating_sub(url.matches('(').count());
    loop {
        match url.as_bytes().last() {
            Some(b'.' | b',' | b';' | b':' | b'!' | b'?' | b'\'' | b'"' | b'*' | b'_' | b'~' | b']') => {}
            Some(b')') if unopened > 0 => unopened -= 1,
            _ => break,
        }
        url = &url[..url.len() - 1];
    }
    web_address(url).map(|target| (url.len(), target))
}

/// The target of a link to `url`, when it is a web or mail address Word can read: every other
/// scheme (files, programs, the app's own `steno:` links) is text only.
fn web_address(url: &str) -> Option<String> {
    if url.len() > MAX_URL || url.chars().any(|c| c.is_control()) {
        return None;
    }
    let (scheme, rest) = url.split_once(':')?;
    let scheme = scheme.to_ascii_lowercase();
    let (authority, path) = match scheme.as_str() {
        "mailto" => (None, rest),
        "http" | "https" => {
            let rest = rest.strip_prefix("//")?;
            let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
            (Some(&rest[..end]), &rest[end..])
        }
        _ => return None,
    };
    let mut out = format!("{scheme}:");
    if let Some(authority) = authority {
        // No user information: nobody needs it in minutes, and `https://known.example@other.example/`
        // hides where a link goes.
        if authority.contains('@') {
            return None;
        }
        // Word calls a file with a malformed host or port damaged.
        let (host, port) = match authority.rsplit_once(':') {
            Some((host, port)) if !port.contains(']') => (host, Some(port)),
            _ => (authority, None),
        };
        let literal = host.len() > 2 && host.starts_with('[') && host.ends_with(']');
        let literal = literal && host[1..host.len() - 1].chars().all(|c| c.is_ascii_hexdigit() || matches!(c, ':' | '.'));
        let named = !host.is_empty() && host.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_'));
        // `parse` alone would take `+80`.
        let numbered = |p: &str| p.is_empty() || (p.bytes().all(|b| b.is_ascii_digit()) && p.parse::<u16>().is_ok());
        if !(literal || named) || port.is_some_and(|p| !numbered(p)) {
            return None;
        }
        out.push_str("//");
        out.push_str(authority);
    } else if path.is_empty() {
        return None;
    }
    let mut hash = false;
    let bytes = path.as_bytes();
    for (i, &c) in bytes.iter().enumerate() {
        let escape = c == b'%' && bytes.get(i + 1..i + 3).is_some_and(|h| h.iter().all(u8::is_ascii_hexdigit));
        let first_hash = c == b'#' && !std::mem::replace(&mut hash, true);
        if escape || first_hash || c.is_ascii_alphanumeric() || b"-._~:/?@!$&'()*+,;=".contains(&c) {
            out.push(char::from(c));
        } else {
            out.push_str(&format!("%{c:02X}"));
        }
    }
    Some(out)
}

/// Pairs the emphasis marks, then gives each stretch of text its look. One pass, one stack per
/// mark: a text full of marks that never pair costs no more than any other.
fn style(tokens: Vec<Token>) -> Vec<Run> {
    // Where bold, italic and strikethrough start (+1) and stop (-1), by token.
    let mut changes = vec![[0_i32; 3]; tokens.len() + 1];
    let mut left: Vec<usize> = tokens.iter().map(|t| if let Token::Marks { count, .. } = t { *count } else { 0 }).collect();
    let mut stacks: HashMap<u8, Vec<usize>> = HashMap::new();
    for (i, token) in tokens.iter().enumerate() {
        let &Token::Marks { mark, open, close, .. } = token else { continue };
        let stack = stacks.entry(mark).or_default();
        if close {
            while left[i] > 0 {
                let Some(&from) = stack.last() else { break };
                let used = if left[i] >= 2 && left[from] >= 2 { 2 } else { 1 };
                let what = match (mark, used) {
                    (b'~', _) => 2,
                    (_, 2) => 0,
                    _ => 1,
                };
                left[i] -= used;
                left[from] -= used;
                changes[from + 1][what] += 1;
                changes[i][what] -= 1;
                if left[from] == 0 {
                    stack.pop();
                }
            }
        }
        if open && left[i] > 0 {
            stack.push(i);
        }
    }

    let mut runs = Vec::new();
    let mut on = [0_i32; 3];
    for (i, token) in tokens.into_iter().enumerate() {
        for (on, change) in on.iter_mut().zip(changes[i]) {
            *on += change;
        }
        let look = |run: Run| Run { bold: run.bold || on[0] > 0, italic: run.italic || on[1] > 0, strike: run.strike || on[2] > 0, ..run };
        match token {
            Token::Text(text) => runs.push(look(Run { text, ..Run::default() })),
            Token::Code(text) => runs.push(look(Run { text, code: true, ..Run::default() })),
            Token::Link { label, url } => {
                let link = (!url.is_empty()).then_some(url);
                runs.extend(label.into_iter().map(|r| look(Run { link: link.clone(), ..r })));
            }
            Token::Marks { mark, .. } => {
                if left[i] > 0 {
                    runs.push(look(Run { text: char::from(mark).to_string().repeat(left[i]), ..Run::default() }));
                }
            }
        }
    }
    runs
}

// ---------------------------------------------------------------- the document

#[derive(Default)]
struct Document {
    body: String,
    /// Targets of the links, in the order met; `links` gives each its place there.
    targets: Vec<String>,
    links: HashMap<String, usize>,
    /// Ordered lists: the level and start number of each, by the list's number.
    ordered: HashMap<usize, (usize, u32)>,
}

/// First relationship id of a link (`rId1` and `rId2`: styles and numbering).
const FIRST_LINK: usize = 3;

/// `text` in XML: the characters XML forbids are left out.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\t' | '\n' | '\r' => out.push(c),
            c if c < ' ' || matches!(c, '\u{FFFE}' | '\u{FFFF}') => {}
            c => out.push(c),
        }
    }
    out
}

impl Document {
    /// A paragraph of plain text (not read as Markdown).
    fn paragraph(&mut self, style: &str, text: &str) {
        self.open(style, "");
        self.run(&Run { text: text.to_string(), ..Run::default() });
        self.body.push_str("</w:p>");
    }

    fn open(&mut self, style: &str, numbering: &str) {
        self.body.push_str("<w:p>");
        if style != "Normal" {
            self.body.push_str(&format!("<w:pPr><w:pStyle w:val=\"{style}\"/>{numbering}</w:pPr>"));
        }
    }

    fn markdown(&mut self, style: &str, numbering: &str, text: &str) {
        self.open(style, numbering);
        let runs = inlines(text, true);
        let mut i = 0;
        while let Some(run) = runs.get(i) {
            let same = runs[i..].iter().take_while(|r| r.link == run.link).count();
            if let Some(url) = &run.link {
                let next = self.targets.len();
                let at = *self.links.entry(url.clone()).or_insert(next);
                if at == next {
                    self.targets.push(url.clone());
                }
                self.body.push_str(&format!("<w:hyperlink r:id=\"rId{}\">", FIRST_LINK + at));
            }
            for r in &runs[i..i + same] {
                self.run(r);
            }
            if run.link.is_some() {
                self.body.push_str("</w:hyperlink>");
            }
            i += same;
        }
        self.body.push_str("</w:p>");
    }

    fn run(&mut self, run: &Run) {
        let style = match run {
            Run { link: Some(_), .. } => Some("Hyperlink"),
            Run { code: true, .. } => Some("CodeChar"),
            Run { bold: true, .. } => Some("Strong"),
            Run { italic: true, .. } => Some("Emphasis"),
            _ => None,
        };
        let mut look = String::new();
        if let Some(style) = style {
            look.push_str(&format!("<w:rStyle w:val=\"{style}\"/>"));
        }
        // What the one character style of the run does not already say.
        if run.bold && style != Some("Strong") {
            look.push_str("<w:b/>");
        }
        if run.italic && style != Some("Emphasis") {
            look.push_str("<w:i/>");
        }
        if run.strike {
            look.push_str("<w:strike/>");
        }
        self.body.push_str("<w:r>");
        if !look.is_empty() {
            self.body.push_str(&format!("<w:rPr>{look}</w:rPr>"));
        }
        for (i, line) in run.text.split('\n').enumerate() {
            if i > 0 {
                self.body.push_str("<w:br/>");
            }
            for (j, part) in line.split('\t').enumerate() {
                if j > 0 {
                    self.body.push_str("<w:tab/>");
                }
                if !part.is_empty() {
                    self.body.push_str(&format!("<w:t xml:space=\"preserve\">{}</w:t>", escape(part)));
                }
            }
        }
        self.body.push_str("</w:r>");
    }

    fn block(&mut self, block: &Block) {
        match block {
            // The summary's sections are `##`: the document's first level.
            Block::Heading { level, text } => self.markdown(&format!("Heading{}", level.saturating_sub(1).clamp(1, 3)), "", text),
            Block::Para { style, text } => self.markdown(style, "", text),
            Block::Item { depth, number, text } => {
                let suffix = if *depth == 0 { String::new() } else { (depth + 1).to_string() };
                match number {
                    None => self.markdown(&format!("ListBullet{suffix}"), "", text),
                    Some((list, start)) => {
                        self.ordered.entry(*list).or_insert((*depth, *start));
                        // Each list counts on its own (numbers 1 and 2 are the styles').
                        let numbering = format!("<w:numPr><w:ilvl w:val=\"{depth}\"/><w:numId w:val=\"{}\"/></w:numPr>", list + 2);
                        self.markdown(&format!("ListNumber{suffix}"), &numbering, text);
                    }
                }
            }
            Block::Code(line) => self.paragraph("Code", line),
            Block::Rule => {
                self.open("Rule", "");
                self.body.push_str("</w:p>");
            }
            Block::Table { header, rows, widths } => self.table(header, rows, *widths),
        }
    }

    fn table(&mut self, header: &[String], rows: &[Vec<String>], widths: Option<&[u32]>) {
        // Rows of any length: as many columns as the longest.
        let columns = rows.iter().map(Vec::len).chain([header.len(), 1]).max().unwrap_or(1);
        let equal = vec![TEXT_WIDTH / u32::try_from(columns).unwrap_or(1); columns];
        let widths = widths.filter(|w| w.len() == columns).unwrap_or(&equal);
        self.body.push_str(
            "<w:tbl><w:tblPr><w:tblStyle w:val=\"TableGrid\"/><w:tblW w:w=\"5000\" w:type=\"pct\"/>\
             <w:tblLook w:val=\"0620\" w:firstRow=\"1\" w:lastRow=\"0\" w:firstColumn=\"0\" w:lastColumn=\"0\" w:noHBand=\"1\" w:noVBand=\"1\"/>\
             </w:tblPr><w:tblGrid>",
        );
        for width in widths {
            self.body.push_str(&format!("<w:gridCol w:w=\"{width}\"/>"));
        }
        self.body.push_str("</w:tblGrid>");
        for (i, row) in std::iter::once(header).chain(rows.iter().map(Vec::as_slice)).enumerate() {
            self.body.push_str(if i == 0 { "<w:tr><w:trPr><w:tblHeader/></w:trPr>" } else { "<w:tr>" });
            for (column, width) in widths.iter().enumerate() {
                self.body.push_str(&format!("<w:tc><w:tcPr><w:tcW w:w=\"{width}\" w:type=\"dxa\"/></w:tcPr>"));
                self.markdown("TableText", "", row.get(column).map_or("", String::as_str));
                self.body.push_str("</w:tc>");
            }
            self.body.push_str("</w:tr>");
        }
        // Without a paragraph between them, Word makes one table of two.
        self.body.push_str("</w:tbl><w:p/>");
    }

    /// The parts, zipped. Fixed dates: the same meeting gives the same bytes.
    fn package(self, title: &str, lang: &str) -> Result<Vec<u8>> {
        let document = format!(
            "{XML}<w:document xmlns:w=\"{W}\" xmlns:r=\"{R}\"><w:body>{}<w:sectPr><w:pgSz w:w=\"11906\" w:h=\"16838\"/>\
             <w:pgMar w:top=\"1134\" w:right=\"1134\" w:bottom=\"1134\" w:left=\"1134\" w:header=\"567\" w:footer=\"567\" w:gutter=\"0\"/>\
             </w:sectPr></w:body></w:document>",
            self.body
        );
        let mut rels = format!(
            "{XML}<Relationships xmlns=\"{PACKAGE}/relationships\">\
             <Relationship Id=\"rId1\" Type=\"{R}/styles\" Target=\"styles.xml\"/>\
             <Relationship Id=\"rId2\" Type=\"{R}/numbering\" Target=\"numbering.xml\"/>"
        );
        for (i, url) in self.targets.iter().enumerate() {
            rels.push_str(&format!(
                "<Relationship Id=\"rId{}\" Type=\"{R}/hyperlink\" Target=\"{}\" TargetMode=\"External\"/>",
                FIRST_LINK + i,
                escape(url)
            ));
        }
        rels.push_str("</Relationships>");
        // The title and the language only: no author, no computer, no path.
        let core = format!(
            "{XML}<cp:coreProperties xmlns:cp=\"{PACKAGE}/metadata/core-properties\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\">\
             <dc:title>{}</dc:title><dc:language>{lang}</dc:language></cp:coreProperties>",
            escape(title)
        );
        let parts = [
            ("[Content_Types].xml", content_types()),
            ("_rels/.rels", root_rels()),
            ("docProps/core.xml", core),
            ("word/document.xml", document),
            ("word/styles.xml", styles(lang)),
            ("word/numbering.xml", numbering(&self.ordered)),
            ("word/_rels/document.xml.rels", rels),
        ];
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .last_modified_time(zip::DateTime::default());
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, xml) in parts {
            zip.start_file(name, options).context("écriture du document Word")?;
            zip.write_all(xml.as_bytes()).context("écriture du document Word")?;
        }
        Ok(zip.finish().context("écriture du document Word")?.into_inner())
    }
}

const XML: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PACKAGE: &str = "http://schemas.openxmlformats.org/package/2006";
/// Width between the margins of an A4 page, in twentieths of a point.
const TEXT_WIDTH: u32 = 9638;

fn content_types() -> String {
    let word = "application/vnd.openxmlformats-officedocument.wordprocessingml";
    format!(
        "{XML}<Types xmlns=\"{PACKAGE}/content-types\">\
         <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
         <Default Extension=\"xml\" ContentType=\"application/xml\"/>\
         <Override PartName=\"/word/document.xml\" ContentType=\"{word}.document.main+xml\"/>\
         <Override PartName=\"/word/styles.xml\" ContentType=\"{word}.styles+xml\"/>\
         <Override PartName=\"/word/numbering.xml\" ContentType=\"{word}.numbering+xml\"/>\
         <Override PartName=\"/docProps/core.xml\" ContentType=\"application/vnd.openxmlformats-package.core-properties+xml\"/>\
         </Types>"
    )
}

fn root_rels() -> String {
    format!(
        "{XML}<Relationships xmlns=\"{PACKAGE}/relationships\">\
         <Relationship Id=\"rId1\" Type=\"{R}/officeDocument\" Target=\"word/document.xml\"/>\
         <Relationship Id=\"rId2\" Type=\"{PACKAGE}/relationships/metadata/core-properties\" Target=\"docProps/core.xml\"/>\
         </Relationships>"
    )
}

/// The named styles the document uses, under Word's own names where it has one.
fn styles(lang: &str) -> String {
    let mut out = format!(
        "{XML}<w:styles xmlns:w=\"{W}\"><w:docDefaults><w:rPrDefault><w:rPr>\
         <w:rFonts w:ascii=\"Calibri\" w:hAnsi=\"Calibri\" w:eastAsia=\"Calibri\" w:cs=\"Calibri\"/>\
         <w:sz w:val=\"22\"/><w:szCs w:val=\"22\"/><w:lang w:val=\"{lang}\" w:eastAsia=\"{lang}\"/>\
         </w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after=\"120\" w:line=\"259\" w:lineRule=\"auto\"/></w:pPr></w:pPrDefault>\
         </w:docDefaults>\
         <w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/><w:qFormat/></w:style>"
    );
    let mut paragraph = |id: &str, name: &str, ppr: &str, rpr: &str| {
        out.push_str(&format!(
            "<w:style w:type=\"paragraph\" w:styleId=\"{id}\"><w:name w:val=\"{name}\"/><w:basedOn w:val=\"Normal\"/>\
             <w:next w:val=\"Normal\"/><w:qFormat/><w:pPr>{ppr}</w:pPr><w:rPr>{rpr}</w:rPr></w:style>"
        ));
    };
    paragraph("Title", "Title", "<w:spacing w:after=\"80\"/>", "<w:color w:val=\"17365D\"/><w:sz w:val=\"44\"/>");
    paragraph("Subtitle", "Subtitle", "", "<w:color w:val=\"595959\"/><w:sz w:val=\"24\"/>");
    for (level, size) in [(1, 32), (2, 26), (3, 22)] {
        paragraph(
            &format!("Heading{level}"),
            &format!("heading {level}"),
            &format!("<w:keepNext/><w:keepLines/><w:spacing w:before=\"240\" w:after=\"120\"/><w:outlineLvl w:val=\"{}\"/>", level - 1),
            &format!("<w:b/><w:color w:val=\"1F4E79\"/><w:sz w:val=\"{size}\"/>"),
        );
    }
    for level in 0..LIST_LEVELS {
        let suffix = if level == 0 { String::new() } else { format!(" {}", level + 1) };
        for (kind, num) in [("Bullet", 1), ("Number", 2)] {
            paragraph(
                &format!("List{kind}{}", suffix.trim()),
                &format!("List {kind}{suffix}"),
                // The indent is said here too: not every reader takes it from the numbering.
                &format!(
                    "<w:numPr><w:ilvl w:val=\"{level}\"/><w:numId w:val=\"{num}\"/></w:numPr><w:spacing w:after=\"40\"/>\
                     <w:ind w:left=\"{}\" w:hanging=\"360\"/>",
                    360 * (level + 1)
                ),
                "",
            );
        }
    }
    paragraph(
        "Quote",
        "Quote",
        "<w:pBdr><w:left w:val=\"single\" w:sz=\"18\" w:space=\"8\" w:color=\"BFBFBF\"/></w:pBdr><w:ind w:left=\"340\"/>",
        "<w:i/><w:color w:val=\"595959\"/>",
    );
    paragraph(
        "Code",
        "Code",
        "<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"F2F2F2\"/><w:spacing w:after=\"0\"/>",
        "<w:rFonts w:ascii=\"Consolas\" w:hAnsi=\"Consolas\" w:cs=\"Consolas\"/><w:sz w:val=\"19\"/>",
    );
    paragraph("TableText", "Table Text", "<w:spacing w:before=\"20\" w:after=\"20\"/>", "<w:sz w:val=\"20\"/>");
    paragraph("Rule", "Horizontal Rule", "<w:pBdr><w:bottom w:val=\"single\" w:sz=\"6\" w:space=\"1\" w:color=\"BFBFBF\"/></w:pBdr>", "");
    for (id, name, rpr) in [
        ("Strong", "Strong", "<w:b/>"),
        ("Emphasis", "Emphasis", "<w:i/>"),
        ("CodeChar", "Code Char", "<w:rFonts w:ascii=\"Consolas\" w:hAnsi=\"Consolas\" w:cs=\"Consolas\"/><w:sz w:val=\"19\"/>"),
        ("Hyperlink", "Hyperlink", "<w:color w:val=\"0563C1\"/><w:u w:val=\"single\"/>"),
    ] {
        out.push_str(&format!(
            "<w:style w:type=\"character\" w:styleId=\"{id}\"><w:name w:val=\"{name}\"/><w:qFormat/><w:rPr>{rpr}</w:rPr></w:style>"
        ));
    }
    let edge = |side: &str| format!("<w:{side} w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"BFBFBF\"/>");
    let borders: String = ["top", "left", "bottom", "right", "insideH", "insideV"].map(edge).concat();
    out.push_str(&format!(
        "<w:style w:type=\"table\" w:styleId=\"TableGrid\"><w:name w:val=\"Table Grid\"/><w:qFormat/>\
         <w:tblPr><w:tblBorders>{borders}</w:tblBorders><w:tblCellMar><w:left w:w=\"100\" w:type=\"dxa\"/>\
         <w:right w:w=\"100\" w:type=\"dxa\"/></w:tblCellMar></w:tblPr>\
         <w:tblStylePr w:type=\"firstRow\"><w:rPr><w:b/></w:rPr><w:tcPr><w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"DEEAF6\"/></w:tcPr>\
         </w:tblStylePr></w:style></w:styles>"
    ));
    out
}

/// The bullets (list 1), the numbering of the List Number styles (list 2), then one list for each
/// ordered list of the text, starting at its own number. Each has its own definition: two lists
/// sharing one are numbered on from each other by some readers.
fn numbering(ordered: &HashMap<usize, (usize, u32)>) -> String {
    let mut lists: Vec<_> = ordered.iter().collect();
    lists.sort_unstable();
    let mut out = format!("{XML}<w:numbering xmlns:w=\"{W}\">");
    abstract_list(&mut out, 0, "bullet", Some("ListBullet"), None);
    abstract_list(&mut out, 1, "decimal", Some("ListNumber"), None);
    for &(list, &start) in &lists {
        abstract_list(&mut out, list + 1, "decimal", None, Some(start));
    }
    for id in [1, 2].into_iter().chain(lists.iter().map(|(list, _)| *list + 2)) {
        out.push_str(&format!("<w:num w:numId=\"{id}\"><w:abstractNumId w:val=\"{}\"/></w:num>", id - 1));
    }
    out.push_str("</w:numbering>");
    out
}

/// A list's definition: its mark and indent at each level. `style`: the list styles it is the
/// numbering of; `start`: the level an ordered list of the text starts at, and its first number.
fn abstract_list(out: &mut String, id: usize, format: &str, style: Option<&str>, start: Option<(usize, u32)>) {
    out.push_str(&format!("<w:abstractNum w:abstractNumId=\"{id}\"><w:multiLevelType w:val=\"hybridMultilevel\"/>"));
    for level in 0..LIST_LEVELS {
        let first = start.filter(|(at, _)| *at == level).map_or(1, |(_, n)| n.min(32_767));
        let style = style.map_or_else(String::new, |s| {
            let suffix = if level == 0 { String::new() } else { (level + 1).to_string() };
            format!("<w:pStyle w:val=\"{s}{suffix}\"/>")
        });
        let mark = if format == "bullet" { ["•", "◦", "▪", "•", "◦"][level].to_string() } else { format!("%{}.", level + 1) };
        out.push_str(&format!(
            "<w:lvl w:ilvl=\"{level}\"><w:start w:val=\"{first}\"/><w:numFmt w:val=\"{format}\"/>{style}\
             <w:lvlText w:val=\"{mark}\"/><w:lvlJc w:val=\"left\"/><w:pPr><w:ind w:left=\"{}\" w:hanging=\"360\"/></w:pPr></w:lvl>",
            360 * (level + 1)
        ));
    }
    out.push_str("</w:abstractNum>");
}
