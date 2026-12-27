//! An answer of an AI as a wrist reads it, or the island of an iPhone: its words without their marks, no longer than one reads
//! there, and when the first thing it rests on was said. The AI ends with « Sources : [22:41] Sophie » (`phone_question`,
//! `prompts.rs`) and writes that line in many ways: the pages of the phone read it in `answer.ts`, where the user touches each
//! of them.

use crate::db::plain_line;
use crate::inbound::text::{fitted_line, single_line};
use crate::prompts::clock;

/// Longest answer given, in characters: a few turns of the crown.
const READ: usize = 480;
/// Longest answer of a [`Glimpse`], in characters: more than an island shows.
const GLIMPSED: usize = 240;
/// Longest name of who spoke.
const NAME: usize = 40;
const LABELS: [&str; 2] = ["sources", "source"];

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Short {
    /// A line for each of its paragraphs and points.
    pub text: String,
    /// The phone has more of it.
    pub more: bool,
    /// The second of the meeting its first source is at.
    pub at: Option<u32>,
    /// Who spoke then, when that is known.
    pub who: Option<String>,
}

/// What the island of a phone says of an answer, for the few seconds it opens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Glimpse {
    /// Its beginning, on one line.
    pub text: String,
    /// When what it rests on was said, and by whom when that is known: « 23:20, Thomas ».
    pub said: Option<String>,
}

/// `None`: nothing of `markdown` reads at a glance.
#[must_use]
pub fn glimpse(markdown: &str) -> Option<Glimpse> {
    let Short { text, at, who, .. } = short(markdown);
    let said = at.map(|at| [Some(clock(Some(f64::from(at)))), who].into_iter().flatten().collect::<Vec<_>>().join(", "));
    Some(Glimpse { text: fitted_line(&text, GLIMPSED)?, said })
}

pub(super) fn short(markdown: &str) -> Short {
    let mut all = Short::default();
    let (mut fence, mut under) = (false, false);
    let mut lines = vec![];
    for line in markdown.lines().map(str::trim) {
        if line.starts_with("```") || line.starts_with("~~~") {
            (fence, all.more) = (!fence, true);
            continue;
        }
        // Nobody reads a program or a table on a wrist.
        if fence || line.starts_with('|') {
            all.more = true;
            continue;
        }
        let bare = line.replace(['*', '`', '"', '#'], "");
        let item = bare.trim_start_matches(['-', '+', '•', '>', '_', ' ']);
        if let Some(own) = after_label(item) {
            under = own.is_empty();
            if !under {
                all.takes(own);
            }
            continue;
        }
        if under {
            let listed = item.len() < bare.trim_start().len() || line.starts_with('*') || moment(item).is_some();
            if line.is_empty() || listed {
                if listed {
                    all.takes(item);
                }
                continue;
            }
            under = false;
        }
        let read = plain_line(line);
        let read = without_tldr(&read);
        if !read.is_empty() {
            lines.push(read.to_string());
        }
    }
    all.keeps(lines);
    all
}

impl Short {
    /// What is written of the sources: only the first moment is shown on a wrist.
    fn takes(&mut self, own: &str) {
        match moment(own) {
            Some((at, who)) if self.at.is_none() => (self.at, self.who) = (Some(at), who),
            Some(_) => {}
            // A ticket, a file.
            None => self.more = true,
        }
    }

    fn keeps(&mut self, lines: Vec<String>) {
        let mut left = READ;
        for line in lines {
            let long = line.chars().count();
            if long <= left {
                left -= long;
                if !self.text.is_empty() {
                    self.text.push('\n');
                }
                self.text.push_str(&line);
                continue;
            }
            self.more = true;
            if self.text.is_empty() {
                self.text = beginning(&line);
            }
            return;
        }
    }
}

/// The beginning of a line that is too long: up to the end of a sentence, or else of a word.
fn beginning(line: &str) -> String {
    let end = line.char_indices().nth(READ).map_or(line.len(), |(at, _)| at);
    let start = &line[..end];
    if let Some(at) = start.rfind(['.', '!', '?', '…']).filter(|at| *at > start.len() / 2) {
        let last = start[at..].chars().next().map_or(0, char::len_utf8);
        return start[..at + last].to_string();
    }
    let word = start.rfind(char::is_whitespace).unwrap_or(start.len());
    format!("{}…", start[..word].trim_end())
}

/// What follows « Sources : » in a line that begins with it. Not « Sources de données : ».
fn after_label(line: &str) -> Option<&str> {
    let low = line.to_lowercase();
    let label = LABELS.into_iter().find(|label| low.starts_with(label))?;
    let rest = line.get(label.len()..)?.trim_start_matches(['_', ' ', '\u{a0}', '\u{202f}']);
    if rest.is_empty() { Some(rest) } else { rest.strip_prefix(':').map(|own| own.trim_start_matches(['_', ' ', '\u{a0}'])) }
}

/// The first moment written in `said`, and who spoke then: « [22:41] Sophie », « 1:02:58 Moi », « Sophie (22:41) ».
fn moment(said: &str) -> Option<(u32, Option<String>)> {
    let first = said.split(';').next().unwrap_or(said);
    let (from, to, at) = time(first)?;
    let marks = |c: char| c.is_whitespace() || matches!(c, '[' | ']' | '(' | ')' | '–' | '—' | '-' | ':' | ',' | '.' | '«' | '»' | '_');
    let (before, mut after) = (first[..from].trim_matches(marks), &first[to..]);
    // « [22:41]–[22:58] Sophie ».
    while let Some((_, to, _)) = time(after).filter(|(from, ..)| after[..*from].trim_matches(marks).is_empty()) {
        after = &after[to..];
    }
    let name = if before.is_empty() {
        let end = time(after).map_or(after.len(), |(next, ..)| next);
        after[..end].trim_matches(marks)
    } else if first[..from].ends_with(['[', '(']) {
        before
    } else {
        // « Un tableau de bord, hier 14:05 » is no moment of the meeting.
        return None;
    };
    Some((at, known(name)))
}

/// Everyone in a room has one name on a phone, until the voices are told apart: nobody's.
fn known(name: &str) -> Option<String> {
    let low = name.to_lowercase();
    let nobody =
        ["", "salle", "room", "moi", "me"].contains(&low.as_str()) || low.starts_with("intervenant ") || low.starts_with("speaker ");
    (!nobody).then(|| single_line(name, NAME))
}

/// The first « 22:41 » or « 1:02:58 » of `said`: where it begins, where it ends, and its seconds.
fn time(said: &str) -> Option<(usize, usize, u32)> {
    let digit = |c: char| c.is_ascii_digit() || c == ':';
    let mut from = 0;
    while let Some(start) = said[from..].find(|c: char| c.is_ascii_digit()).map(|at| from + at) {
        let end = said[start..].find(|c| !digit(c)).map_or(said.len(), |at| start + at);
        let alone = said[end..].chars().next().is_none_or(|c| !c.is_alphanumeric());
        if let Some(at) = seconds(said[start..end].trim_end_matches(':')).filter(|_| alone) {
            return Some((start, start + said[start..end].trim_end_matches(':').len(), at));
        }
        from = end;
    }
    None
}

fn seconds(clock: &str) -> Option<u32> {
    let parts: Vec<u32> = clock.split(':').map(|p| p.parse().ok()).collect::<Option<_>>()?;
    match parts[..] {
        [m, s] if s < 60 && m < 1_000 => Some(m * 60 + s),
        [h, m, s] if s < 60 && m < 60 && h < 100 => Some(h * 3600 + m * 60 + s),
        _ => None,
    }
}

fn without_tldr(line: &str) -> &str {
    let low = line.to_lowercase();
    let label = ["tl;dr", "tldr"].into_iter().find(|label| low.starts_with(label));
    label.and_then(|label| line.get(label.len()..)).map_or(line, |rest| rest.trim_start_matches([' ', ':', '\u{a0}', '–', '—', '-']))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(markdown: &str) -> (String, bool, Option<u32>, Option<String>) {
        let all = short(markdown);
        (all.text, all.more, all.at, all.who)
    }

    fn who(name: &str) -> Option<String> {
        Some(name.into())
    }

    #[test]
    fn the_answer_comes_without_its_marks_and_says_when_it_was_said() {
        assert_eq!(
            read("TL;DR: **Thomas**, d’ici lundi.\n\nIl relit `export.csv` avant.\n\nSources : [23:20] Thomas ; [24:02] Sophie"),
            ("Thomas, d’ici lundi.\nIl relit export.csv avant.".into(), false, Some(23 * 60 + 20), who("Thomas"))
        );
        assert_eq!(read("Oui.\n\nSources : [1:02:58] Karim, atelier vélo ; [1:03:10] Zoé").2, Some(3_778));
        assert_eq!(read("Oui.\n\nSources : [1:02:58] Karim, atelier vélo ; [1:03:10] Zoé").3, who("Karim, atelier vélo"));
        assert_eq!(read("Jeudi."), ("Jeudi.".into(), false, None, None));
    }

    /// As the pages of the phone read them (`answer.test.ts`).
    #[test]
    fn the_line_of_the_sources_is_read_however_it_is_written() {
        for line in [
            "Sources: [22:41] Sophie; [22:58] Me",
            "Source : [22:41] Sophie ; [22:58] Me",
            "**Sources :** [22:41] Sophie ; [22:58] Me",
            "**Sources** : [22:41] Sophie ; [22:58] Me",
            "*Sources : [22:41] Sophie ; [22:58] Me*",
            "_Sources : [22:41] Sophie ; [22:58] Me_",
            "Sources : 22:41 Sophie ; 22:58 Me",
            "Sources : [22:41] Sophie, [22:58] Me",
            "Sources : Sophie [22:41] ; Me (22:58)",
            "Sources : [22:41] – Sophie ; [22:58] : Me",
            "Sources : `[22:41] Sophie` ; `[22:58] Me`",
            "**Sources**\n- [22:41] Sophie\n- [22:58] Me",
            "## Sources\n\n* **[22:41]** Sophie\n* **[22:58]** Me",
            "Sources :\n[22:41] Sophie\n[22:58] Me",
            "Sources : [22:41] Sophie ; [22:58] Me.",
            "Sources : [22:41]–[22:58] Sophie",
        ] {
            assert_eq!(read(&format!("Jeudi.\n\n{line}\n")), ("Jeudi.".into(), false, Some(1_361), who("Sophie")), "{line}");
        }
    }

    #[test]
    fn a_name_that_says_nothing_is_left_out() {
        for name in ["Salle", "Room", "", "Moi", "Me", "Intervenant 1", "Speaker 2"] {
            assert_eq!(read(&format!("Oui.\n\nSources : [00:12] {name}")), ("Oui.".into(), false, Some(12), None), "{name}");
        }
    }

    #[test]
    fn what_a_wrist_does_not_show_is_said_to_be_on_the_phone() {
        assert_eq!(read("En revue.\n\nSources : NOVA-12 ; la page « Verrous »"), ("En revue.".into(), true, None, None));
        assert_eq!(read("Voici :\n\n```\nlet a = 1;\n```\nEt voilà."), ("Voici :\nEt voilà.".into(), true, None, None));
        assert_eq!(read("Trois.\n\n| Qui | Quand |\n|---|---|\n| Inès | lundi |"), ("Trois.".into(), true, None, None));
        assert_eq!(
            read("En revue.\n\n**Sources**\n- [22:41] Sophie\n- `SlotLock.kt:42`"),
            ("En revue.".into(), true, Some(1_361), who("Sophie"))
        );
    }

    #[test]
    fn a_time_of_the_text_is_not_one_of_its_sources() {
        assert_eq!(read("Jeudi à 14:05, selon Sophie."), ("Jeudi à 14:05, selon Sophie.".into(), false, None, None));
        assert_eq!(read("Jeudi.\n\nSources de données : [22:41] le journal").2, None);
        assert_eq!(read("Jeudi.\n\nSources : [22:71] Sophie"), ("Jeudi.".into(), true, None, None));
        assert_eq!(read("Jeudi.\n\nSources : tableau de bord, hier 14:05"), ("Jeudi.".into(), true, None, None));
        assert_eq!(read("Jeudi.\n\nSources : [22:41] Sophie\n\nJe peux approfondir.").0, "Jeudi.\nJe peux approfondir.");
    }

    #[test]
    fn a_long_answer_is_cut_between_two_of_its_lines_or_at_the_end_of_a_sentence() {
        let point = "mot ".repeat(60).trim().to_string();
        let (text, more, ..) = read(&format!("Jeudi.\n- {point}\n- {point}\n- Fin."));
        assert_eq!((text, more), (format!("Jeudi.\n{point}"), true));
        let sentence = "Une phrase qui compte.";
        let (text, more, ..) = read(&format!("{sentence} ").repeat(30));
        assert!(more && text.ends_with("compte.") && text.chars().count() <= READ && text.len() > READ / 2, "{text}");
        let (text, more, ..) = read(&"é".repeat(2_000));
        assert_eq!((text.chars().count(), more), (READ + 1, true));
        let (text, ..) = read(&"mot ".repeat(400));
        assert!(text.ends_with(" mot…"), "{text}");
    }

    #[test]
    fn an_island_shows_the_beginning_of_an_answer_and_who_said_it_when() {
        let seen = |markdown: &str| glimpse(markdown).map(|seen| (seen.text, seen.said));
        let said = |text: &str, said: Option<&str>| Some((text.to_string(), said.map(String::from)));
        assert_eq!(
            seen("TL;DR: **Thomas**, d’ici lundi.\n\nIl relit `export.csv` avant.\n\nSources : [23:20] Thomas ; [24:02] Sophie"),
            said("Thomas, d’ici lundi. Il relit export.csv avant.", Some("23:20, Thomas"))
        );
        assert_eq!(seen("Oui.\n\nSources : [1:02:58] Salle"), said("Oui.", Some("1:02:58")));
        assert_eq!(seen("Oui."), said("Oui.", None));
        assert_eq!(seen(&"mot ".repeat(400)).unwrap().0.chars().count(), GLIMPSED);
        assert_eq!(seen("Sources : [22:41] Sophie"), None);
        assert_eq!(seen("```\nlet a = 1;\n```"), None);
    }

    #[test]
    fn whatever_an_ai_writes_is_read_to_its_end() {
        for odd in
            ["", "\n\n", "Sources", "Sources :", "TL;DR:", ":::", "[:]", "Sources : [99999999999:00] x", "Sources : 1:2:3:4", "```", "|"]
        {
            let _ = short(odd);
        }
        assert_eq!(read("Sources : [22:41] Sophie"), (String::new(), false, Some(1_361), who("Sophie")));
    }
}
