//! Texts from outside, single-line or multi-line, rid of what could break a line, a prompt or a
//! terminal: either cleaned and cut to their limit, or refused over it and then cleaned.

use anyhow::{Result, anyhow};

/// A character that cannot stay in a single-line text: a control character (line breaks, tab,
/// NUL, escape…) or a Unicode line or paragraph separator.
pub fn breaks_line(c: char) -> bool {
    c.is_control() || matches!(c, '\u{2028}' | '\u{2029}')
}

/// A short field shown or inserted in a prompt outside a data block (title, file name,
/// participant, speaker): control characters and line separators become spaces, runs of white
/// space a single space, both ends trimmed. Beyond `max` characters it is cut and ends with `…`.
pub fn single_line(s: &str, max: usize) -> String {
    let one_line: String = s.chars().map(|c| if breaks_line(c) { ' ' } else { c }).collect();
    let t = one_line.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.chars().count() > max { format!("{}…", t.chars().take(max).collect::<String>()) } else { t }
}

/// Line breaks written `\n` (`\r\n` and a lone `\r` included), and no control character other than
/// `\n` and `\t`. Unicode line and paragraph separators are kept, and nothing is trimmed.
pub fn lines(s: &str) -> String {
    s.replace("\r\n", "\n")
        .chars()
        .map(|c| if c == '\r' { '\n' } else { c })
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
        .collect()
}

/// How a text is measured against its limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Max {
    /// Characters (Unicode scalar values).
    Chars(usize),
    /// Bytes of its UTF-8 form.
    Bytes(usize),
}

/// A single-line field: refused over `max` characters, then cleaned as `single_line` does (which
/// then has nothing to cut): control characters and line separators become spaces, runs of white
/// space a single space, both ends trimmed.
///
/// # Errors
///
/// Refuses a text of more than `max` characters, naming `field`.
pub fn checked_line(field: &str, s: &str, max: usize) -> Result<String> {
    within(field, s, Max::Chars(max))?;
    Ok(single_line(s, max))
}

/// A multi-line text: refused over `max`, then its line breaks written `\n` and its control
/// characters other than `\n` and `\t` removed. Nothing is cut or trimmed, and Unicode line and
/// paragraph separators are kept (unlike the core's `block`).
///
/// # Errors
///
/// Refuses a text longer than `max`, naming `field`.
pub fn checked_block(field: &str, s: &str, max: Max) -> Result<String> {
    within(field, s, max)?;
    Ok(lines(s))
}

fn within(field: &str, s: &str, max: Max) -> Result<()> {
    match max {
        Max::Chars(max) if s.chars().count() > max => Err(anyhow!("{field} trop long (plus de {max} caractères)")),
        Max::Bytes(max) if s.len() > max => Err(anyhow!("{field} trop long (plus de {max} octets)")),
        _ => Ok(()),
    }
}
