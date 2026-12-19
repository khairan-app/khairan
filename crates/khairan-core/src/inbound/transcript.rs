//! Transcripts made by another tool (`docs/contracts.md` §9, "Imported transcripts"): a WebVTT
//! (`.vtt`), SubRip (`.srt`), plain text (`.txt`) or Markdown (`.md`) file picked in the app,
//! dropped on the Meetings window or passed to `steno import`. The file is read here, bounded,
//! decoded and parsed into sentences (and, for Markdown, notes); nothing in it is ever an
//! instruction: its sentences reach prompts as transcript data only.
//!
//! - WebVTT and SubRip: one cue, one sentence (several when a cue holds several speakers), timed by
//!   the cue; the speaker comes from a `<v Name>` voice span or a `Name:` prefix.
//! - Text: one line, one sentence. `Name: text` names the speaker, a line holding only a name and a
//!   time (`Name  0:03`) or only a name followed by `:` starts a speaker's turn, and a time at the
//!   start of a line (`[00:01:02]`, `00:01:02 -`) or alone on its line times what follows. Lines
//!   without a name continue the previous speaker.
//! - Markdown: the meeting's notes, as written; a section titled « Transcript » (or
//!   « Transcription ») is read as text instead. A YAML front matter gives a title, a date and an id.
//!
//! Times are seconds from the start of the transcript. Text files give times at some lines only:
//! each sentence then gets its share of the time to the next given time, by its number of words.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use anyhow::{Context, Result, bail};
use regex::Regex;

/// Extensions accepted, lowercase.
pub(crate) const EXTENSIONS: &[&str] = &["vtt", "srt", "txt", "md", "markdown"];

/// Largest file accepted: a day of meetings in text is a few megabytes.
pub(crate) const MAX_BYTES: u64 = 16 * 1024 * 1024;

/// Most sentences in one file (a ten-hour transcript has about 10,000).
pub(crate) const MAX_SENTENCES: usize = 50_000;

/// Longest sentence kept, in characters; a longer one is cut (and ends with `…`).
pub(crate) const MAX_SENTENCE_CHARS: usize = 5_000;

/// Longest speaker name, in characters; a longer one is cut.
pub(crate) const MAX_SPEAKER_CHARS: usize = 60;

/// Longest notes kept from a Markdown file, in characters; longer ones are cut.
pub(crate) const MAX_NOTES_CHARS: usize = 200_000;

/// Most participants kept from a file.
pub(crate) const MAX_PARTICIPANTS: usize = 100;

/// Time a word takes to say, for a meeting's length when its file gives no time at the end.
pub(crate) const SECONDS_PER_WORD: f64 = 0.4;

/// A transcript file's format, from its extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Format {
    Vtt,
    Srt,
    Text,
    Markdown,
}

impl Format {
    /// The format of a file named `name`, by its extension (any case).
    pub(crate) fn of(name: &Path) -> Option<Format> {
        match name.extension().and_then(|e| e.to_str()).map(str::to_lowercase).as_deref() {
            Some("vtt") => Some(Format::Vtt),
            Some("srt") => Some(Format::Srt),
            Some("txt") => Some(Format::Text),
            Some("md" | "markdown") => Some(Format::Markdown),
            _ => None,
        }
    }

    /// Its name in the contract and the API: `vtt`, `srt`, `txt` or `md`.
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Format::Vtt => "vtt",
            Format::Srt => "srt",
            Format::Text => "txt",
            Format::Markdown => "md",
        }
    }
}

/// One sentence of a transcript.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Sentence {
    /// Start and end, seconds from the start of the transcript; `None` when the file gives no time.
    pub t0: Option<f64>,
    pub t1: Option<f64>,
    /// The speaker's name as the file gives it (cleaned), `None` when it gives none.
    pub speaker: Option<String>,
    /// On one line, at most [`MAX_SENTENCE_CHARS`] characters.
    pub text: String,
}

/// A transcript file, read and parsed.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Transcript {
    pub format: Format,
    pub sentences: Vec<Sentence>,
    /// Notes of the meeting (Markdown), cleaned; empty for the other formats.
    pub notes: String,
    /// Title the file gives (Markdown: front matter `title`, else its first `# ` heading).
    pub title: Option<String>,
    /// Start of the meeting the file gives (Markdown front matter `date`, `created_at`…).
    pub started_at: Option<jiff::Timestamp>,
    /// Identifier the file gives its meeting in the tool it comes from (front matter `id`,
    /// `granola_id`…), single-line, at most 200 characters.
    pub external_id: Option<String>,
    /// The file says it is a Granola note (a `granola_id` or a link to Granola): its id is Granola's.
    pub granola: bool,
    /// Participants the file names (front matter `attendees` or `participants`), cleaned, at most
    /// [`MAX_PARTICIPANTS`].
    pub participants: Vec<String>,
}

impl Transcript {
    /// A transcript of `format` with nothing in it yet.
    pub(crate) fn empty(format: Format) -> Transcript {
        Transcript {
            format,
            sentences: vec![],
            notes: String::new(),
            title: None,
            started_at: None,
            external_id: None,
            granola: false,
            participants: vec![],
        }
    }

    /// Length of the meeting in seconds: the end of its last timed sentence, else an estimate from
    /// its number of words ([`SECONDS_PER_WORD`]), at least a minute.
    pub(crate) fn duration(&self) -> f64 {
        let timed = self.sentences.iter().filter_map(|s| s.t1.or(s.t0)).fold(0.0_f64, f64::max);
        if timed > 0.0 {
            return timed;
        }
        let words: usize = self.sentences.iter().map(|s| words(&s.text)).sum::<usize>() + words(&self.notes) / 4;
        (words as f64 * SECONDS_PER_WORD).max(60.0)
    }
}

/// A transcript file accepted for import, not read yet.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TranscriptFile {
    /// Absolute path, symbolic links resolved.
    pub path: PathBuf,
    /// File name, as shown.
    pub name: String,
    pub size: u64,
    pub format: Format,
    /// When the file was created (else last modified), if the system tells.
    pub created: Option<jiff::Timestamp>,
}

/// Checks the path of a transcript to import: absolute, an existing regular file, not empty, at most
/// [`MAX_BYTES`], with an extension of [`EXTENSIONS`].
///
/// # Errors
///
/// Each refusal says why, in French (translated at the boundary).
pub(crate) fn checked(path: &str) -> Result<TranscriptFile> {
    let raw = Path::new(path.trim());
    if path.trim().is_empty() || !raw.is_absolute() {
        bail!("chemin de la transcription invalide");
    }
    let path = raw.canonicalize().context("transcription introuvable")?;
    let meta = std::fs::metadata(&path).context("transcription introuvable")?;
    if !meta.is_file() {
        bail!("ce n'est pas un fichier de transcription");
    }
    let Some(format) = Format::of(&path) else {
        bail!("format de transcription non pris en charge (vtt, srt, txt ou md)");
    };
    if meta.len() == 0 {
        bail!("ce fichier est vide");
    }
    if meta.len() > MAX_BYTES {
        bail!("transcription trop volumineuse (plus de 16 Mo)");
    }
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let created = meta.created().or_else(|_| meta.modified()).ok().and_then(|t| jiff::Timestamp::try_from(t).ok());
    Ok(TranscriptFile { path, name, size: meta.len(), format, created })
}

/// Reads and parses a checked file, bounded by [`MAX_BYTES`] whatever its size says.
///
/// # Errors
///
/// Fails when the file cannot be read, is too large, is not text, or holds nothing to import.
pub(crate) fn read(file: &TranscriptFile) -> Result<Transcript> {
    let bytes = super::bytes::read_bounded_file(&file.path, MAX_BYTES).map_err(|e| match super::refusal(&e) {
        Some(_) => anyhow::anyhow!("transcription trop volumineuse (plus de 16 Mo)"),
        None => e.context("lecture de la transcription impossible"),
    })?;
    parse(file.format, &decode(&bytes)?)
}

/// Title a transcript gets from its file name: as for a recording, « Transcription importée » when
/// nothing is left.
pub(crate) fn title_from_name(name: &str) -> String {
    let title = super::recording::title_from_name(name);
    if title == "Enregistrement importé" { "Transcription importée".into() } else { title }
}

/// The text of a file: UTF-8 (a byte order mark is dropped), or UTF-16 with its byte order mark;
/// line breaks written `\n`.
///
/// # Errors
///
/// Refuses another encoding, and a file holding NUL characters (not text).
pub(crate) fn decode(bytes: &[u8]) -> Result<String> {
    let text = if let Some(rest) = bytes.strip_prefix(b"\xEF\xBB\xBF") {
        std::str::from_utf8(rest).ok().map(str::to_string)
    } else if let Some(rest) = bytes.strip_prefix(b"\xFF\xFE") {
        utf16(rest, u16::from_le_bytes)
    } else if let Some(rest) = bytes.strip_prefix(b"\xFE\xFF") {
        utf16(rest, u16::from_be_bytes)
    } else {
        std::str::from_utf8(bytes).ok().map(str::to_string)
    };
    let Some(text) = text else {
        bail!("encodage non reconnu : enregistrez la transcription en UTF-8");
    };
    if text.contains('\0') {
        bail!("ce n'est pas un fichier texte");
    }
    Ok(text.replace("\r\n", "\n").replace('\r', "\n"))
}

fn utf16(bytes: &[u8], unit: fn([u8; 2]) -> u16) -> Option<String> {
    let (units, odd) = bytes.as_chunks::<2>();
    if !odd.is_empty() {
        return None;
    }
    char::decode_utf16(units.iter().map(|c| unit(*c))).collect::<Result<String, _>>().ok()
}

/// Parses the text of a file of `format`.
///
/// # Errors
///
/// Refuses a WebVTT file without its `WEBVTT` header, a file with more than [`MAX_SENTENCES`]
/// sentences, and one with neither a sentence nor notes.
pub(crate) fn parse(format: Format, text: &str) -> Result<Transcript> {
    let mut t = Transcript::empty(format);
    match format {
        Format::Vtt => {
            if !text.trim_start().starts_with("WEBVTT") {
                bail!("fichier WebVTT invalide : il doit commencer par WEBVTT");
            }
            t.sentences = cues(text, true)?;
        }
        Format::Srt => t.sentences = cues(text, false)?,
        Format::Text => t.sentences = text_lines(text_header(text, &mut t).lines())?,
        Format::Markdown => markdown(text, &mut t)?,
    }
    if t.sentences.is_empty() && t.notes.is_empty() {
        bail!("aucune phrase trouvée dans ce fichier");
    }
    Ok(t)
}

fn too_many() -> anyhow::Error {
    anyhow::anyhow!("transcription trop longue (plus de 50 000 phrases)")
}

fn words(s: &str) -> usize {
    s.split_whitespace().count()
}

/// A constant pattern, compiled once.
fn pattern(cell: &'static OnceLock<Regex>, re: &str) -> &'static Regex {
    cell.get_or_init(|| {
        #[expect(clippy::expect_used, reason = "constant patterns, each one compiled by the unit tests below")]
        Regex::new(re).expect("invalid transcript pattern")
    })
}

/// A time written `[h:]mm:ss[.mmm]` (or with a comma), in seconds.
fn clock(s: &str) -> Option<f64> {
    let s = s.trim();
    let parts: Vec<&str> = s.split(':').collect();
    if !(2..=3).contains(&parts.len()) {
        return None;
    }
    let (last, head) = parts.split_last()?;
    let (sec, frac) = match last.split_once(['.', ',']) {
        Some((a, b)) => (a, Some(b)),
        None => (*last, None),
    };
    let digits = |p: &str, max: usize| !p.is_empty() && p.len() <= max && p.bytes().all(|b| b.is_ascii_digit());
    if !digits(sec, 2) || sec.len() != 2 || !frac.is_none_or(|f| digits(f, 3)) || !head.iter().all(|p| digits(p, 2)) {
        return None;
    }
    let sec: f64 = sec.parse().ok()?;
    let frac: f64 = frac.map(|f| format!("0.{f}").parse().unwrap_or(0.0)).unwrap_or(0.0);
    let nums: Vec<f64> = head.iter().map(|p| p.parse::<f64>()).collect::<Result<_, _>>().ok()?;
    if sec >= 60.0 || (nums.len() == 2 && nums[1] >= 60.0) {
        return None;
    }
    let minutes = match nums.as_slice() {
        [m] => *m,
        [h, m] => h * 60.0 + m,
        _ => return None,
    };
    Some(minutes * 60.0 + sec + frac)
}

/// Character references of WebVTT and HTML-ish subtitles, decoded.
fn entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    static RE: OnceLock<Regex> = OnceLock::new();
    pattern(&RE, r"&(#[0-9]{1,7}|#[xX][0-9a-fA-F]{1,6}|[a-zA-Z]{2,6});")
        .replace_all(s, |c: &regex::Captures<'_>| {
            let name = &c[1];
            let named = match name {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                "nbsp" => Some(' '),
                "lrm" | "rlm" => return String::new(),
                _ => None,
            };
            let code = name.strip_prefix("#x").or_else(|| name.strip_prefix("#X")).map(|h| u32::from_str_radix(h, 16).ok());
            let code = code.or_else(|| name.strip_prefix('#').map(|d| d.parse::<u32>().ok()));
            named.or_else(|| code.flatten().and_then(char::from_u32)).map(String::from).unwrap_or_else(|| c[0].to_string())
        })
        .into_owned()
}

/// A subtitle line without its markup: tags (`<i>`, `<c.red>`, `<00:00:01.000>`…) and SubRip's
/// `{\an8}` overrides.
fn strip_markup(s: &str) -> String {
    static TAGS: OnceLock<Regex> = OnceLock::new();
    static OVERRIDES: OnceLock<Regex> = OnceLock::new();
    let s = pattern(&TAGS, r"</?[a-zA-Z0-9.:_ -]*(?:\s[^<>]*)?>|<[0-9:.]+>").replace_all(s, "");
    let s = pattern(&OVERRIDES, r"\{\\[^}]*\}").replace_all(&s, "");
    entities(&s)
}

/// A speaker's name as written in a file, cleaned; `None` when nothing is left.
fn clean_name(s: &str) -> Option<String> {
    let s = s.trim().trim_matches(|c| matches!(c, '*' | '_' | '[' | ']')).trim();
    let n = super::text::single_line(s, MAX_SPEAKER_CHARS);
    (!n.is_empty()).then_some(n)
}

/// Whether `s` reads as a speaker's name before a `:` rather than the start of a sentence: at most
/// 60 characters and 4 words, starting with a capital letter (or « me », « moi »…), without the
/// punctuation of a sentence or a link.
fn plausible_name(s: &str) -> bool {
    let s = s.trim().trim_matches(|c| matches!(c, '*' | '_')).trim();
    let Some(first) = s.chars().next() else { return false };
    let lower = s.to_lowercase();
    let known = matches!(lower.as_str(), "me" | "moi" | "them" | "eux");
    s.chars().count() <= MAX_SPEAKER_CHARS
        && words(s) <= 4
        && (first.is_uppercase() || known)
        && !s.ends_with('.')
        && !s.chars().any(|c| ":/\\?!;,\"«»[]{}<>=#|~^@".contains(c))
}

/// `Name: text` split at its first colon that is not inside a time (`10:30`), when what comes before
/// it is a [`plausible_name`].
fn speaker_split(s: &str) -> Option<(&str, &str)> {
    let b = s.as_bytes();
    let at =
        (0..b.len()).find(|&i| b[i] == b':' && !(i > 0 && b[i - 1].is_ascii_digit() && b.get(i + 1).is_some_and(u8::is_ascii_digit)))?;
    let (name, text) = (&s[..at], &s[at + 1..]);
    plausible_name(name).then_some((name, text))
}

/// Whether `s`, alone on its line next to a time, is a speaker's name: a [`plausible_name`] of at
/// most 4 words, each starting with a capital letter or a digit (`Speaker 2`), particles excepted.
fn name_like(s: &str) -> bool {
    const PARTICLES: &[&str] = &["de", "du", "des", "la", "le", "van", "von", "der", "den", "da", "di", "del", "dos", "y", "bin", "al"];
    plausible_name(s)
        && words(s) <= 4
        && s.split_whitespace().all(|w| w.starts_with(|c: char| c.is_uppercase() || c.is_ascii_digit()) || PARTICLES.contains(&w))
}

/// The cues of a WebVTT (`vtt`) or SubRip file, in order: one sentence per cue, or one per speaker
/// when a cue holds several. A cue without a speaker keeps the previous cue's.
fn cues(text: &str, vtt: bool) -> Result<Vec<Sentence>> {
    static VOICE: OnceLock<Regex> = OnceLock::new();
    let voice = pattern(&VOICE, r"<v(?:\.[^\s>]*)?\s+([^>]+)>");
    let mut out: Vec<Sentence> = vec![];
    let mut speaker: Option<String> = None;
    let mut block: Vec<&str> = vec![];
    let lines = text.lines().chain(std::iter::once(""));
    for line in lines {
        if !line.trim().is_empty() {
            block.push(line);
            continue;
        }
        let lines = std::mem::take(&mut block);
        let Some(first) = lines.first() else { continue };
        if vtt && (first.starts_with("WEBVTT") || first.starts_with("NOTE") || first.starts_with("STYLE") || first.starts_with("REGION")) {
            continue;
        }
        let Some(timing) = lines.iter().position(|l| l.contains("-->")) else { continue };
        let Some((a, b)) = lines[timing].split_once("-->") else { continue };
        let (Some(t0), Some(t1)) = (clock(a), b.split_whitespace().next().and_then(clock)) else { continue };
        let t1 = t1.max(t0);
        // Speaker turns of the cue: (speaker, text).
        let mut turns: Vec<(Option<String>, String)> = vec![];
        for raw in &lines[timing + 1..] {
            let named = if vtt { voice.captures(raw).and_then(|c| clean_name(&strip_markup(&c[1]))) } else { None };
            let plain = super::text::single_line(&strip_markup(raw), MAX_SENTENCE_CHARS);
            let (who, said) = if let Some(n) = named {
                (Some(Some(n)), plain)
            } else if let Some(rest) = plain.strip_prefix('-').filter(|r| r.starts_with(' ') || !vtt) {
                // A dash starts another, unnamed, speaker's line (subtitles).
                (Some(None), rest.trim().to_string())
            } else if let Some((name, rest)) = speaker_split(&plain).filter(|(_, r)| !r.trim().is_empty()) {
                (Some(clean_name(name)), rest.trim().to_string())
            } else {
                (None, plain)
            };
            if said.is_empty() {
                continue;
            }
            match (who, turns.last_mut()) {
                (None, Some(last)) => {
                    last.1.push(' ');
                    last.1.push_str(&said);
                }
                (None, None) => turns.push((speaker.clone(), said)),
                (Some(w), _) => turns.push((w, said)),
            }
        }
        let total: usize = turns.iter().map(|(_, s)| words(s).max(1)).sum();
        let mut at = t0;
        for (who, said) in turns {
            let share = (t1 - t0) * words(&said).max(1) as f64 / total.max(1) as f64;
            speaker.clone_from(&who);
            out.push(Sentence {
                t0: Some(at),
                t1: Some(at + share),
                speaker: who,
                text: super::text::single_line(&said, MAX_SENTENCE_CHARS),
            });
            at += share;
            if out.len() > MAX_SENTENCES {
                return Err(too_many());
            }
        }
    }
    Ok(out)
}

/// What one line of a text transcript is.
enum TextLine {
    /// A time alone: it times the next sentence.
    Time(f64),
    /// A speaker's turn: their name, maybe a time, maybe the first sentence.
    Speaker { at: Option<f64>, name: Option<String>, text: Option<String> },
    /// A sentence of the current speaker, maybe timed.
    Text { at: Option<f64>, text: String },
}

fn text_line(line: &str) -> Option<TextLine> {
    const TS: &str = r"(?:\d{1,2}:)?\d{1,2}:\d{2}(?:[.,]\d{1,3})?";
    static TIME: OnceLock<Regex> = OnceLock::new();
    static NAME_TIME: OnceLock<Regex> = OnceLock::new();
    static TIME_DASH: OnceLock<Regex> = OnceLock::new();
    static TIME_REST: OnceLock<Regex> = OnceLock::new();
    static NAME_TIME_TEXT: OnceLock<Regex> = OnceLock::new();
    let line = line.trim();
    if line.is_empty() {
        return None;
    }
    if let Some(c) = pattern(&TIME, &format!(r"^[\[(]?({TS})[\])]?$")).captures(line) {
        return clock(&c[1]).map(TextLine::Time);
    }
    if let Some(c) = pattern(&NAME_TIME, &format!(r"^(.+?)\s+[\[(]?({TS})[\])]?$")).captures(line)
        && name_like(&c[1])
    {
        return Some(TextLine::Speaker { at: clock(&c[2]), name: clean_name(&c[1]), text: None });
    }
    if let Some(c) = pattern(&NAME_TIME_TEXT, &format!(r"^(.+?)\s*[\[(]({TS})[\])]\s*:\s*(.*)$")).captures(line)
        && plausible_name(&c[1])
    {
        let text = Some(c[3].trim().to_string()).filter(|t| !t.is_empty());
        return Some(TextLine::Speaker { at: clock(&c[2]), name: clean_name(&c[1]), text });
    }
    if let Some(c) = pattern(&TIME_DASH, &format!(r"^[\[(]?({TS})[\])]?\s*[-–—|]\s*(.+)$")).captures(line) {
        let at = clock(&c[1]);
        let rest = c[2].trim();
        if name_like(rest) {
            return Some(TextLine::Speaker { at, name: clean_name(rest), text: None });
        }
        return Some(with_time(at, rest));
    }
    if let Some(c) = pattern(&TIME_REST, &format!(r"^(?:\[({TS})\]|\(({TS})\)|({TS})\s)\s*(.+)$")).captures(line) {
        let at = c.get(1).or(c.get(2)).or(c.get(3)).and_then(|m| clock(m.as_str()));
        return Some(with_time(at, c[4].trim()));
    }
    Some(with_time(None, line))
}

/// A line's text after its time, if any: `Name: text`, `Name:` alone, or a sentence.
fn with_time(at: Option<f64>, rest: &str) -> TextLine {
    if let Some((name, text)) = speaker_split(rest) {
        let text = Some(text.trim().to_string()).filter(|t| !t.is_empty());
        return TextLine::Speaker { at, name: clean_name(name), text };
    }
    TextLine::Text { at, text: rest.to_string() }
}

/// A line holding several speakers' turns separated by runs of spaces (`Me: Yes.  Them: No.`, as
/// Granola gives a transcript on one line), one line per turn; any other line as is. A piece that is
/// not a turn belongs to the turn before it.
fn inline_turns(line: &str) -> Vec<String> {
    static GAP: OnceLock<Regex> = OnceLock::new();
    let turn = |p: &str| speaker_split(p).is_some_and(|(_, t)| !t.trim().is_empty());
    let pieces: Vec<&str> = pattern(&GAP, r"\s{2,}").split(line.trim()).collect();
    if pieces.iter().filter(|p| turn(p)).count() < 2 {
        return vec![line.to_string()];
    }
    let mut out: Vec<String> = vec![];
    for p in pieces {
        match out.last_mut() {
            Some(last) if !turn(p) => {
                last.push(' ');
                last.push_str(p);
            }
            _ => out.push(p.to_string()),
        }
    }
    out
}

/// The sentences of a text transcript, one per line with text, timed where the file says
/// ([`spread`]).
fn text_lines<'a>(lines: impl Iterator<Item = &'a str>) -> Result<Vec<Sentence>> {
    let mut out: Vec<(Option<f64>, Sentence)> = vec![];
    let mut speaker: Option<String> = None;
    let mut pending: Option<f64> = None;
    let push = |out: &mut Vec<(Option<f64>, Sentence)>, at: Option<f64>, speaker: &Option<String>, text: &str| -> Result<()> {
        let text = super::text::single_line(text, MAX_SENTENCE_CHARS);
        if !text.is_empty() {
            out.push((at, Sentence { t0: None, t1: None, speaker: speaker.clone(), text }));
        }
        if out.len() > MAX_SENTENCES { Err(too_many()) } else { Ok(()) }
    };
    for line in lines.flat_map(inline_turns) {
        match text_line(&line) {
            None => {}
            Some(TextLine::Time(t)) => pending = Some(t),
            Some(TextLine::Speaker { at, name, text }) => {
                speaker = name;
                let at = at.or(pending.take());
                match text {
                    Some(text) => push(&mut out, at, &speaker, &text)?,
                    None => pending = at,
                }
            }
            Some(TextLine::Text { at, text }) => {
                let at = at.or(pending.take());
                push(&mut out, at, &speaker, &text)?;
            }
        }
    }
    Ok(spread(out))
}

/// Times the sentences of a text transcript from the times some of them were given: made relative
/// to the first given time (or to the start, when the first sentence has none), each sentence gets
/// its share, by its number of words, of the time to the next given time; after the last one, the
/// time its words take to say. Times that go backwards are all dropped: the file's times are then
/// not offsets in one meeting.
fn spread(given: Vec<(Option<f64>, Sentence)>) -> Vec<Sentence> {
    let anchors: Vec<f64> = given.iter().filter_map(|(a, _)| *a).collect();
    let monotonic = anchors.windows(2).all(|w| w[0] <= w[1]);
    let mut out: Vec<Sentence> = given.iter().map(|(_, s)| s.clone()).collect();
    if anchors.is_empty() || !monotonic {
        return out;
    }
    let base = given.first().and_then(|(a, _)| *a).unwrap_or(0.0);
    let mut at: Vec<Option<f64>> = given.iter().map(|(a, _)| a.map(|a| a - base)).collect();
    if let Some(first) = at.first_mut() {
        first.get_or_insert(0.0);
    }
    let mut i = 0;
    while i < out.len() {
        let start = at[i].unwrap_or(0.0);
        let next = (i + 1..out.len()).find(|&j| at[j].is_some()).unwrap_or(out.len());
        let run_words: usize = out[i..next].iter().map(|s| words(&s.text).max(1)).sum();
        let span = if next < out.len() { at[next].unwrap_or(start) - start } else { run_words as f64 * SECONDS_PER_WORD };
        let mut cursor = start;
        for s in &mut out[i..next] {
            let share = span * words(&s.text).max(1) as f64 / run_words.max(1) as f64;
            s.t0 = Some(cursor);
            s.t1 = Some(cursor + share);
            cursor += share;
        }
        i = next;
    }
    out
}

/// A Markdown file: its front matter (title, date, id), its first `# ` heading as a title, a
/// transcript section read as text, and the rest as the meeting's notes.
fn markdown(text: &str, t: &mut Transcript) -> Result<()> {
    let mut body = text;
    if let Some(rest) = text.strip_prefix("---\n")
        && let Some(end) = rest.find("\n---")
    {
        front_matter(&rest[..end], t);
        body = rest[end + 4..].split_once('\n').map_or("", |(_, b)| b);
    }
    let mut notes: Vec<&str> = vec![];
    let mut transcript: Vec<String> = vec![];
    // Level of the transcript heading while in its section.
    let mut section: Option<usize> = None;
    let mut fence = false;
    // Just after the title: `Key: value` lines of metadata (`Date:`, `Meeting ID:`), then `---`.
    let mut after_title = false;
    for line in body.lines() {
        if after_title {
            let meta = line.split_once(':').is_some_and(|(k, v)| !k.contains('#') && metadata(k, v, t));
            if meta || line.trim().is_empty() {
                continue;
            }
            after_title = false;
            if line.trim() == "---" {
                continue;
            }
        }
        if line.trim_start().starts_with("```") {
            fence = !fence;
        }
        let heading = (!fence).then(|| heading(line)).flatten();
        if let Some((level, title)) = heading {
            if section.is_some_and(|l| level <= l) {
                section = None;
            }
            if section.is_none() && is_transcript_heading(&title) {
                section = Some(level);
                continue;
            }
            if level == 1 && t.title.is_none() && section.is_none() {
                t.title = Some(super::text::single_line(&title, 199)).filter(|s| !s.is_empty());
                if t.title.is_some() {
                    after_title = true;
                    continue;
                }
            }
        }
        if section.is_some() {
            transcript.push(unmark(line));
        } else {
            notes.push(line);
        }
    }
    t.sentences = text_lines(transcript.iter().map(String::as_str))?;
    t.notes = super::text::block(&notes.join("\n"), MAX_NOTES_CHARS);
    Ok(())
}

/// A Markdown heading line: its level and its text.
fn heading(line: &str) -> Option<(usize, String)> {
    let level = line.chars().take_while(|c| *c == '#').count();
    let rest = line.get(level..)?;
    ((1..=6).contains(&level) && rest.starts_with(' ')).then(|| (level, unmark(rest).trim().to_string()))
}

fn is_transcript_heading(title: &str) -> bool {
    let t = title.trim().trim_end_matches(':').trim().to_lowercase();
    matches!(t.as_str(), "transcript" | "transcription" | "full transcript" | "transcription complète" | "meeting transcript" | "verbatim")
}

/// A Markdown line without its outline and emphasis: quote and list marks, `*`, `__`, backticks.
fn unmark(line: &str) -> String {
    let mut s = line.trim();
    loop {
        let before = s;
        for mark in ["> ", ">", "- ", "* ", "+ "] {
            s = s.strip_prefix(mark).unwrap_or(s).trim_start();
        }
        if s == before {
            break;
        }
    }
    s.replace("__", "").replace(['*', '`'], "")
}

/// The keys of a YAML front matter that Khairan reads (see [`metadata`]), plus the list items of
/// `attendees` or `participants`. One `key: value` per line; a value may be quoted. Anything else is
/// ignored.
fn front_matter(yaml: &str, t: &mut Transcript) {
    let mut list = false;
    for line in yaml.lines() {
        if let Some(item) = line.trim_start().strip_prefix("- ").filter(|_| line.starts_with([' ', '\t', '-'])) {
            if list {
                add_participants(t, std::iter::once(item));
            }
            continue;
        }
        let Some((key, value)) = line.split_once(':') else { continue };
        if key.starts_with([' ', '\t']) {
            continue;
        }
        let key = key.trim().to_lowercase();
        list = matches!(key.as_str(), "attendees" | "participants");
        let value = unquote(value);
        if list {
            // An inline list: `[a, b]`, or names separated by commas.
            add_participants(t, value.trim_matches(|c| c == '[' || c == ']').split(','));
        } else {
            metadata(&key, value, t);
        }
    }
}

fn unquote(value: &str) -> &str {
    value.trim().trim_matches(|c| c == '"' || c == '\'').trim()
}

/// Reads one `key: value` of a file's metadata into `t`; `false` when the key is not one Khairan
/// reads. Keys, lowercase with `_` or spaces: `title`; `date`, `created`, `created_at`, `start`,
/// `start_time` or `started_at` (the start of the meeting, [`front_date`]); `id`, `meeting_id`,
/// `uid` or `document_id` (the meeting's id in its tool); `granola_id` (a Granola note's id) and
/// `granola_url` (a link to a Granola note: its id is the link's last part).
fn metadata(key: &str, value: &str, t: &mut Transcript) -> bool {
    let value = unquote(value);
    let key = key.trim().to_lowercase().replace(' ', "_");
    let one_line = |v: &str, max: usize| Some(super::text::single_line(v, max)).filter(|s| !s.is_empty());
    match key.as_str() {
        "title" => {
            if !value.is_empty() {
                t.title = one_line(value, 199);
            }
        }
        "date" | "created" | "created_at" | "start" | "start_time" | "started_at" => {
            if t.started_at.is_none() {
                t.started_at = front_date(value);
            }
        }
        "id" | "meeting_id" | "uid" | "document_id" => {
            if t.external_id.is_none() {
                t.external_id = one_line(value, 200);
            }
        }
        "granola_id" => {
            if !value.is_empty() {
                t.external_id = one_line(value, 200);
                t.granola = true;
            }
        }
        "granola_url" => {
            let id = value.trim_end_matches('/').rsplit('/').next().unwrap_or_default();
            if !id.is_empty() {
                t.granola = true;
                if t.external_id.is_none() {
                    t.external_id = one_line(id, 200);
                }
            }
        }
        _ => return false,
    }
    true
}

/// Adds participants' names: quotes, wiki links (`[[Name]]`) and an e-mail in angle brackets are
/// removed; an address alone is kept; each cleaned to one line of 100 characters at most, once.
pub(crate) fn add_participants<'a>(t: &mut Transcript, names: impl Iterator<Item = &'a str>) {
    for raw in names {
        let mut name = unquote(raw).trim_start_matches("[[").trim_end_matches("]]").trim().to_string();
        if let Some((before, _)) = name.split_once('<')
            && !before.trim().is_empty()
        {
            name = before.trim().to_string();
        }
        let name = super::text::single_line(unquote(&name), 100);
        if !name.is_empty() && t.participants.len() < MAX_PARTICIPANTS && !t.participants.iter().any(|p| p.eq_ignore_ascii_case(&name)) {
            t.participants.push(name);
        }
    }
}

/// A text file's header block, between two lines of `=` at its start (as Granola exporters write
/// it): its `key: value` lines read as [`metadata`]. Returns the text after it (all of it when there
/// is none).
fn text_header<'a>(text: &'a str, t: &mut Transcript) -> &'a str {
    let rule = |l: &str| l.trim().len() >= 3 && l.trim().chars().all(|c| c == '=');
    let start = text.trim_start_matches(['\n', ' ', '\t']);
    let Some((first, rest)) = start.split_once('\n') else { return text };
    if !rule(first) {
        return text;
    }
    let Some(end) = rest.lines().position(rule) else { return text };
    for line in rest.lines().take(end) {
        if let Some((k, v)) = line.split_once(':') {
            metadata(k, v, t);
        } else if t.title.is_none() && !line.trim().is_empty() {
            t.title = Some(super::text::single_line(line, 199));
        }
    }
    let skip: usize = rest.lines().take(end + 1).map(|l| l.len() + 1).sum();
    rest.get(skip.min(rest.len())..).unwrap_or("")
}

/// A front matter date: RFC 3339, or a date and time without a zone, or a date alone (local time,
/// at midnight).
pub(crate) fn front_date(value: &str) -> Option<jiff::Timestamp> {
    if let Ok(t) = value.parse::<jiff::Timestamp>() {
        return Some(t);
    }
    let tz = jiff::tz::TimeZone::system();
    if let Ok(dt) = value.replacen(' ', "T", 1).parse::<jiff::civil::DateTime>() {
        return dt.to_zoned_datetime(tz).ok().map(|z| z.timestamp());
    }
    let day = value.parse::<jiff::civil::Date>().ok()?;
    day.to_datetime(jiff::civil::Time::midnight()).to_zoned_datetime(tz).ok().map(|z| z.timestamp())
}

#[cfg(test)]
#[path = "transcript_tests.rs"]
mod tests;
