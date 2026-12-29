//! One line of a note read as plain text (`plain_line`): what lists show of a note
//! (`memos.first_line`, `excerpt`) and the title of a note without one. The interface's mirror is
//! `app/ui/src/lib/plainLine.ts`; both follow the cases of `fixtures/notes/plain-lines.json`.

use std::collections::{HashMap, VecDeque};

/// At most this many digits make an ordered list mark (`123456789.`), as CommonMark.
const LIST_DIGITS: usize = 9;

/// A line is read up to this many characters. Lists show 200 of them; reading a 1 MiB line whole
/// on each save cost about 100 ms in the interface's mirror. A mark or a link that runs past it is
/// left as typed.
const READ_CHARS: usize = 4_096;

/// One line of a note as plain text, trimmed: its first [`READ_CHARS`] characters, read once, in
/// time linear in their number whatever they hold (a note can be one 1 MiB line).
///
/// - Block marks at its start, read once each: quotes `>` and list items (`-` `+` `*` `1.` `1)`,
///   then a task box `[ ]` `[x]`), in any order, then a heading `#` with its closing run. A
///   heading's text is inline text: `# 1. Introduction` keeps its number.
/// - A line that is only a mark has no text: a thematic break (`---`, `***`, `___`), a setext
///   underline (`===`), a code fence (`` ``` `` or `~~~` and its info string).
/// - Inline: a code span is its text as typed; a link or an image (references included) is its
///   label read as inline text; an autolink `<…>` and a bare `http(s)://` address are kept as
///   typed; a backslash escape is the character; emphasis marks `*` `_` (not inside a word, nor
///   between spaces) and `~~` are left out.
///
/// One line at a time: what a block spanning lines means (inside a code block, a table, a
/// reference definition) is not read.
pub(crate) fn plain_line(line: &str) -> String {
    let line = line.strip_prefix('\u{feff}').unwrap_or(line);
    read_line(line.char_indices().nth(READ_CHARS).map_or(line, |(end, _)| &line[..end]))
}

/// `line` as plain text, read whole: see [`plain_line`].
fn read_line(line: &str) -> String {
    let Some(rest) = block_text(line.trim()) else { return String::new() };
    inline_text(rest).trim().to_string()
}

/// `line` (trimmed) without its block marks, or `None` when it is only a mark.
fn block_text(line: &str) -> Option<&str> {
    let mut s = line;
    loop {
        let before = s.len();
        if let Some(r) = s.strip_prefix('>') {
            s = r.trim_start();
        }
        if let Some(r) = list_mark(s) {
            s = r;
        }
        if s.len() == before {
            break;
        }
    }
    if is_fence(s) || ['-', '*', '_', '='].into_iter().any(|c| only(s, c)) {
        return None;
    }
    let hashes = s.bytes().take_while(|b| *b == b'#').take(7).count();
    if (1..=6).contains(&hashes) && s[hashes..].chars().next().is_none_or(char::is_whitespace) {
        s = s[hashes..].trim();
        // A closing run: `# Titre ##`, not `# C#`.
        let end = s.trim_end_matches('#');
        if end.is_empty() || end.ends_with(char::is_whitespace) {
            s = end.trim_end();
        }
    }
    Some(s)
}

/// Whether `s` is three or more `c` and nothing else but spaces.
fn only(s: &str, c: char) -> bool {
    s.chars().all(|x| x == c || x.is_whitespace()) && s.chars().filter(|x| *x == c).take(3).count() == 3
}

/// Whether `s` opens or closes a fenced code block: three or more `` ` `` (then no `` ` ``) or `~`.
fn is_fence(s: &str) -> bool {
    let backticks = s.bytes().take_while(|b| *b == b'`').count();
    (backticks >= 3 && !s[backticks..].contains('`')) || s.starts_with("~~~")
}

/// `s` after a list item mark (`-`, `+`, `*`, `1.`, `1)`) and the task box after it, if it starts
/// with one followed by a space or nothing.
fn list_mark(s: &str) -> Option<&str> {
    let digits = s.bytes().take_while(u8::is_ascii_digit).take(LIST_DIGITS + 1).count();
    let mark = match s.bytes().next()? {
        b'-' | b'+' | b'*' => 1,
        _ if (1..=LIST_DIGITS).contains(&digits) && s[digits..].starts_with(['.', ')']) => digits + 1,
        _ => return None,
    };
    let rest = &s[mark..];
    if !rest.chars().next().is_none_or(char::is_whitespace) {
        return None;
    }
    let rest = rest.trim_start();
    for task in ["[ ]", "[x]", "[X]"] {
        if let Some(r) = rest.strip_prefix(task).filter(|r| r.chars().next().is_none_or(char::is_whitespace)) {
            return Some(r.trim_start());
        }
    }
    Some(rest)
}

/// Not found.
const NONE: usize = usize::MAX;

/// The inline text of `s`: see [`plain_line`].
fn inline_text(s: &str) -> String {
    let scan = Scan::new(s);
    let mut out = String::with_capacity(s.len());
    scan.text(0, scan.chars.len(), &mut out);
    out
}

/// A line's characters, and where what each one opens closes: found once, before reading, so the
/// line is read in linear time.
struct Scan {
    chars: Vec<char>,
    /// The `]` that closes each unescaped `[` (balanced, as the core's reference scanner), or
    /// [`NONE`].
    bracket_close: Vec<usize>,
    /// The first `>` at or after each index (`len` when none).
    next_angle: Vec<usize>,
    /// The `)` that closes each unescaped `(` (balanced), or [`NONE`].
    paren_close: Vec<usize>,
    /// The start of the run of backticks that closes the code span each run opens.
    code_close: HashMap<usize, usize>,
}

impl Scan {
    fn new(s: &str) -> Scan {
        let chars: Vec<char> = s.chars().collect();
        let n = chars.len();
        let mut escaped = vec![false; n];
        for i in 1..n {
            escaped[i] = chars[i - 1] == '\\' && !escaped[i - 1];
        }
        let mut next_angle = vec![n; n + 1];
        for i in (0..n).rev() {
            next_angle[i] = if chars[i] == '>' { i } else { next_angle[i + 1] };
        }
        let pairs = |open: char, close: char| {
            let mut closes = vec![NONE; n];
            let mut stack = Vec::new();
            for i in 0..n {
                if escaped[i] {
                    continue;
                }
                if chars[i] == open {
                    stack.push(i);
                } else if chars[i] == close
                    && let Some(o) = stack.pop()
                {
                    closes[o] = i;
                }
            }
            closes
        };
        let (bracket_close, paren_close) = (pairs('[', ']'), pairs('(', ')'));
        // Backtick runs: a run opens a code span closed by the next run of the same length; the
        // runs between are text. An escaped backtick is text, the rest of its run a run. Each
        // length's runs are walked once.
        let mut runs = Vec::new();
        let mut i = 0;
        while i < n {
            if chars[i] == '`' {
                let len = chars[i..].iter().take_while(|c| **c == '`').count();
                match escaped[i] {
                    false => runs.push((i, len)),
                    true if len > 1 => runs.push((i + 1, len - 1)),
                    true => {}
                }
                i += len;
            } else {
                i += 1;
            }
        }
        let mut by_len: HashMap<usize, VecDeque<usize>> = HashMap::new();
        for &(start, len) in &runs {
            by_len.entry(len).or_default().push_back(start);
        }
        let mut code_close = HashMap::new();
        let mut after = 0;
        for &(start, len) in &runs {
            if start < after {
                continue;
            }
            let Some(queue) = by_len.get_mut(&len) else { continue };
            while queue.front().is_some_and(|s| *s <= start) {
                queue.pop_front();
            }
            if let Some(close) = queue.pop_front() {
                code_close.insert(start, close);
                after = close + len;
            }
        }
        Scan { chars, bracket_close, next_angle, paren_close, code_close }
    }

    /// Appends the text of `chars[from..to]` to `out`.
    fn text(&self, from: usize, to: usize, out: &mut String) {
        let chars = &self.chars;
        let mut i = from;
        while i < to {
            let c = chars[i];
            match c {
                '\\' if i + 1 < to && chars[i + 1].is_ascii_punctuation() => {
                    out.push(chars[i + 1]);
                    i += 2;
                }
                '`' => {
                    let len = chars[i..to].iter().take_while(|x| **x == '`').count();
                    match self.code_close.get(&i).filter(|close| **close + len <= to) {
                        Some(&close) => {
                            out.push_str(&code_text(&chars[i + len..close]));
                            i = close + len;
                        }
                        None => {
                            out.extend(&chars[i..i + len]);
                            i += len;
                        }
                    }
                }
                '*' | '_' | '~' => {
                    let run = chars[i..to].iter().take_while(|x| **x == c).count();
                    let before = (i > from).then(|| chars[i - 1]);
                    let after = chars[..to].get(i + run).copied();
                    let space = |x: Option<char>| x.is_none_or(char::is_whitespace);
                    let word = |x: Option<char>| x.is_some_and(char::is_alphanumeric);
                    let mark = match c {
                        '~' => run == 2 && !(space(before) && space(after)),
                        _ => !(space(before) && space(after)) && !(word(before) && word(after)),
                    };
                    if !mark {
                        out.extend(&chars[i..i + run]);
                    }
                    i += run;
                }
                '[' | '!' => match self.link(i, to) {
                    Some((label_end, next)) => {
                        let label = if c == '!' { i + 2 } else { i + 1 };
                        self.text(label, label_end, out);
                        i = next;
                    }
                    None => {
                        out.push(c);
                        i += 1;
                    }
                },
                '<' => {
                    let close = self.next_angle[i + 1].min(to);
                    let inside = &chars[i + 1..close];
                    if close < to && autolink(inside) {
                        out.extend(inside);
                        i = close + 1;
                    } else {
                        out.push(c);
                        i += 1;
                    }
                }
                'h' if (i == from || !chars[i - 1].is_alphanumeric()) && bare_address(&chars[i..to]) => {
                    // To the next space, without the emphasis marks that close around it.
                    let mut len = chars[i..to].iter().take_while(|x| !x.is_whitespace()).count();
                    while matches!(chars[i + len - 1], '*' | '_' | '~') {
                        len -= 1;
                    }
                    out.extend(&chars[i..i + len]);
                    i += len;
                }
                _ => {
                    out.push(c);
                    i += 1;
                }
            }
        }
    }

    /// The link or image at `i` (`[label](…)`, `![alt](…)`, the label's brackets and the address's
    /// parentheses balanced)
    /// ending before `to`: where its label ends, and where the text after it starts. A
    /// reference-style link (`[label][ref]`) is not read: in a line alone, `arr[i][j]` is text.
    fn link(&self, i: usize, to: usize) -> Option<(usize, usize)> {
        let open = if self.chars[i] == '!' { i + 1 } else { i };
        if open >= to || self.chars[open] != '[' {
            return None;
        }
        let close = self.bracket_close[open];
        if close == NONE || close + 1 >= to || self.chars[close + 1] != '(' {
            return None;
        }
        let end = self.paren_close[close + 1];
        (end < to).then(|| (close, end + 1))
    }
}

/// A code span's text: as typed, but one space each side is left out when both are there and the
/// text is not only spaces (as CommonMark).
fn code_text(inside: &[char]) -> String {
    let strip = inside.len() >= 2 && inside[0] == ' ' && inside[inside.len() - 1] == ' ' && inside.iter().any(|c| *c != ' ');
    let inside = if strip { &inside[1..inside.len() - 1] } else { inside };
    inside.iter().collect()
}

/// An autolink's inside: a URI (`scheme:` then no space) or an email address, without `<` or a
/// space (read once: the insides of successive `<` do not overlap past their first space).
fn autolink(inside: &[char]) -> bool {
    if inside.is_empty() || inside.iter().any(|c| c.is_whitespace() || *c == '<') {
        return false;
    }
    let scheme = inside.iter().take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-')).count();
    ((2..=32).contains(&scheme) && inside.get(scheme) == Some(&':')) || inside.contains(&'@')
}

/// Whether `s` starts with a bare web address (`http://` or `https://`).
fn bare_address(s: &[char]) -> bool {
    ["http://", "https://"].iter().any(|p| s.len() >= p.len() && s.iter().zip(p.chars()).all(|(a, b)| *a == b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(serde::Deserialize)]
    struct PlainCase {
        line: String,
        text: String,
    }

    #[test]
    fn plain_lines_follow_the_shared_cases() {
        // Shared with the interface (`app/ui/src/lib/plainLine.ts`).
        let cases: Vec<PlainCase> = serde_json::from_str(include_str!("../../../../fixtures/notes/plain-lines.json")).unwrap();
        assert!(cases.len() > 40);
        for c in cases {
            assert_eq!(plain_line(&c.line), c.text, "{:?}", c.line);
        }
    }

    #[test]
    fn odd_lines_never_panic() {
        for line in [
            "[",
            "![",
            "[a](",
            "[a][",
            "<",
            "<>",
            "\\",
            "`",
            "*",
            "_",
            "~~",
            "#",
            ">",
            "1.",
            "- [",
            "[a]\\",
            "é`",
            "``é",
            "(",
            ")",
            "[](",
            "![](",
            "\u{feff}",
            "#\u{a0}x",
            "1234567890. x",
            "`a``",
            "[a](b(c)",
        ] {
            let _ = plain_line(line);
        }
    }

    #[test]
    fn a_line_is_read_up_to_its_first_4096_characters() {
        // Characters, not bytes; a mark past them is left as typed.
        let long = "é".repeat(READ_CHARS - 1) + " **gras**";
        assert_eq!(plain_line(&long), "é".repeat(READ_CHARS - 1));
        assert_eq!(plain_line(&"𝄞".repeat(READ_CHARS + 5)), "𝄞".repeat(READ_CHARS));
        assert_eq!(plain_line(&format!("\u{feff}{}", "x".repeat(READ_CHARS))), "x".repeat(READ_CHARS));
        assert_eq!(plain_line(&format!("**a** {}", "x".repeat(2 * READ_CHARS))), "a ".to_string() + &"x".repeat(READ_CHARS - 6));
        let link = format!("[label]({})", "x".repeat(READ_CHARS));
        assert_eq!(plain_line(&link), link.chars().take(READ_CHARS).collect::<String>());
    }

    /// Linear: the time per character stays flat from an 8 KiB line to a 64 KiB one, whatever the
    /// line repeats, and a 1 MiB line takes well under a second. Read whole ([`read_line`]), not cut.
    #[test]
    fn a_line_is_read_in_linear_time_whatever_it_holds() {
        let shapes: [&dyn Fn(usize) -> String; 13] = [
            &|n| "**a** [b](c) `d` ".repeat(n / 17),
            &|n| "[".repeat(n),
            &|n| "![a]".repeat(n / 4),
            &|n| "<a".repeat(n / 2),
            &|n| "[a](".repeat(n / 4),
            &|n| "(".repeat(n / 2) + &")".repeat(n / 2),
            &|n| {
                (1..)
                    .map(|k| "`".repeat(k % 50 + 1) + "x")
                    .take_while({
                        let mut total = 0;
                        move |s| {
                            total += s.len();
                            total < n
                        }
                    })
                    .collect()
            },
            &|n| "# ".repeat(n / 4) + "x" + &"#".repeat(n / 2),
            &|n| "> ".repeat(n / 4) + &"1".repeat(n / 2),
            &|n| "- ".repeat(n / 2),
            &|n| "a".to_string() + &" ".repeat(n) + "b",
            &|n| "# a".to_string() + &"#".repeat(n) + "x",
            &|n| "[".repeat(n / 2) + &"]".repeat(n / 2) + "(x)",
        ];
        for (k, shape) in shapes.iter().enumerate() {
            let per_char = |line: &str| {
                let t = std::time::Instant::now();
                let _ = read_line(line);
                t.elapsed().as_secs_f64() / line.len().max(1) as f64
            };
            // 8 times the length: a quadratic read takes 8 times longer per character, and fails
            // here within seconds rather than at 1 MiB. The best of 3 runs, then of as many as the long
            // line needs, for 5 s: a busy machine stalls most of them, never all.
            let (short, long) = (shape(8 * 1024), shape(64 * 1024));
            let (mut small, mut big) = (f64::MAX, f64::MAX);
            let started = std::time::Instant::now();
            for run in 1.. {
                small = small.min(per_char(&short));
                big = big.min(per_char(&long));
                if run >= 3 && (big < 4.0 * small.max(2e-8) || started.elapsed().as_secs() >= 5) {
                    break;
                }
            }
            assert!(big < 4.0 * small.max(2e-8), "shape {k}: {small:e} s/char at 8 KiB, {big:e} at 64 KiB");
            let t = std::time::Instant::now();
            let _ = read_line(&shape(1024 * 1024));
            assert!(t.elapsed().as_secs() < 5, "shape {k}: {:?} for 1 MiB", t.elapsed());
        }
    }
}
