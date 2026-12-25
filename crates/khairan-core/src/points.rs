//! Points to raise at a planned meeting (#1098): the check boxes written in the notes prepared
//! before it. A point is such a row of the notepad, nothing more: no copy, no id of its own.

use crate::model::{Meeting, Note};

/// Most points a summary is asked about, and whose state it gives: the others stay plain notes.
pub(crate) const MAX_POINTS: usize = 40;

/// A line of the notepad that is a point.
pub(crate) struct Point<'a> {
    pub note: &'a Note,
    /// What follows its box, on its first line.
    pub text: &'a str,
    /// Its box is ticked: covered, whatever a summary says.
    pub ticked: bool,
    /// The lines under it that are not points themselves, as written, each with its row.
    pub details: Vec<(i64, &'a str)>,
}

/// The points of `meeting` among its notes: prepared before it, neither private nor a marked
/// moment, a task item with some text. The lines right under a point that are indented deeper are
/// its details, and so are the later lines of a row stored on several.
pub(crate) fn of<'a>(notes: &'a [Note], meeting: &Meeting) -> Vec<Point<'a>> {
    let mut points: Vec<Point<'a>> = vec![];
    // The points a following line can be under: (indentation, position), the deepest last.
    let mut open: Vec<(usize, usize)> = vec![];
    for note in notes.iter().filter(|n| !n.private && !n.is_mark() && n.is_before(meeting)) {
        let mut lines = note.text.lines().filter(|l| !l.trim().is_empty());
        let Some(first) = lines.next() else { continue };
        let depth = indent(first);
        while open.last().is_some_and(|o| o.0 >= depth) {
            open.pop();
        }
        if let Some((at, text)) = task(&note.text) {
            open.push((depth, points.len()));
            let details = lines.map(|l| (note.id, l)).collect();
            points.push(Point { note, text, ticked: &note.text[at..=at] != " ", details });
        } else if let Some(point) = open.last().and_then(|o| points.get_mut(o.1)) {
            point.details.extend(std::iter::once(first).chain(lines).map(|l| (note.id, l)));
        }
    }
    points
}

/// The width of the blanks a line starts with, a tab counting for four.
pub(crate) fn indent(line: &str) -> usize {
    line.chars().take_while(|c| c.is_whitespace()).map(|c| if c == '\t' { 4 } else { 1 }).sum()
}

/// `text` with the box of its task item unticked.
pub(crate) fn untick(text: &str) -> String {
    let mut out = text.to_string();
    if let Some((at, _)) = task(text) {
        out.replace_range(at..=at, " ");
    }
    out
}

/// A task item (`- [ ] …`, `1. [x] …`): where the character of its box is, and its text.
fn task(line: &str) -> Option<(usize, &str)> {
    let first = line.lines().next()?;
    let item = first.trim_start();
    let number = item.trim_start_matches(|c: char| c.is_ascii_digit());
    let marker = if number.len() == item.len() { item.strip_prefix(['-', '*', '+']) } else { number.strip_prefix(['.', ')']) }?;
    let boxed = marker.trim_start_matches(' ');
    if boxed.len() == marker.len() {
        return None;
    }
    let after = boxed.strip_prefix('[')?.strip_prefix([' ', 'x', 'X'])?.strip_prefix(']')?;
    let text = after.strip_prefix([' ', '\t'])?.trim();
    // `first` starts `line`: the box's character is 2 bytes before what follows « ] ».
    (!text.is_empty()).then_some((first.len() - after.len() - 2, text))
}
