//! Exports d'une réunion : markdown complet (compte rendu, actions, transcription sans
//! apartés), compte rendu en document Word (`docx`, sans transcription) et transcription seule
//! (texte, sous-titres SRT / WebVTT).

use crate::db::Db;
use crate::model::{Memo, Segment};
use anyhow::{Context, Result, bail};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

mod docx;
#[cfg(test)]
mod docx_tests;
pub mod takeout;
pub(crate) mod vault;
pub use vault::AutoExportStyle;

/// Formats d'export : `markdown` (complet), `txt`, `srt`, `vtt` (transcription seule), `docx`
/// (compte rendu Word, sans transcription).
pub const FORMATS: [&str; 5] = ["markdown", "txt", "srt", "vtt", "docx"];

pub fn extension(format: &str) -> Result<&'static str> {
    Ok(match format {
        "markdown" => "md",
        "txt" => "txt",
        "srt" => "srt",
        "vtt" => "vtt",
        "docx" => "docx",
        other => bail!("format d'export inconnu : {other}"),
    })
}

/// The export as the file holds it: [`meeting_export`]'s text, or the Word file itself.
pub(crate) fn meeting_export_bytes(db: &Db, id: &str, format: &str, lang: &str) -> Result<Vec<u8>> {
    meeting_export_bytes_in(db, id, format, lang, None)
}

/// [`meeting_export_bytes`] with the summary's `translation` in its place: Markdown and Word only,
/// the other formats are the transcript ([`transcript_export`]).
pub(crate) fn meeting_export_bytes_in(db: &Db, id: &str, format: &str, lang: &str, translation: Option<&str>) -> Result<Vec<u8>> {
    match format {
        "docx" => docx::meeting(db, id, lang, translation),
        "markdown" => Ok(meeting_markdown_in(db, id, lang, translation)?.into_bytes()),
        _ if translation.is_some() => bail!("ce format ne contient pas le compte rendu"),
        _ => Ok(meeting_export(db, id, format, lang)?.into_bytes()),
    }
}

/// Contenu de l'export au format demandé ; en base64 pour `docx`, un fichier binaire.
/// `lang`: the interface language, for the title line (date format, untitled meeting), the fixed
/// headings and the speaker labels.
pub(crate) fn meeting_export(db: &Db, id: &str, format: &str, lang: &str) -> Result<String> {
    match format {
        "markdown" => meeting_markdown(db, id, lang),
        "docx" => Ok(crate::share::encode_base64(&docx::meeting(db, id, lang, None)?)),
        "txt" | "srt" | "vtt" => transcript_export(db, id, format, lang, &HashMap::new()),
        other => bail!("format d'export inconnu : {other}"),
    }
}

/// The transcript as `txt`, `srt` or `vtt`, each sentence of `translated` (by row) in place of the
/// one said (#1028): the others, the speakers and the times are those of the original. `lang`: the
/// language of the file, for its labels.
pub(crate) fn transcript_export(db: &Db, id: &str, format: &str, lang: &str, translated: &HashMap<i64, String>) -> Result<String> {
    let d = db.meeting_detail(id)?.context("réunion introuvable")?;
    let mut segs: Vec<Segment> = db.segments(id, false, false)?;
    for s in &mut segs {
        if let Some(text) = translated.get(&s.id) {
            s.text.clone_from(text);
        }
    }
    let names = export_names(&d.speakers, &segs, lang);
    Ok(match format {
        "txt" => format!(
            "{} — {}\n\n{}\n",
            crate::report::meeting_title(&d.meeting, lang),
            crate::report::meeting_date(&d.meeting, lang),
            crate::prompts::transcript_with(&segs, &names, separator(lang))
        ),
        "srt" => subtitles(&segs, &names, false, lang),
        "vtt" => subtitles(&segs, &names, true, lang),
        other => bail!("format d'export inconnu : {other}"),
    })
}

/// Nom de fichier proposé : `2026-11-27-point-dev.md`.
pub(crate) fn file_name(db: &Db, id: &str, format: &str) -> Result<String> {
    let m = db.get_meeting(id)?.context("réunion introuvable")?;
    let date = m.started_at.get(..10).unwrap_or("reunion");
    let title = crate::text::slugify(m.title.as_deref().unwrap_or("reunion"));
    let suffix = if matches!(format, "markdown" | "docx") { "" } else { "-transcription" };
    Ok(format!("{date}-{}{suffix}.{}", if title.is_empty() { "reunion" } else { &title }, extension(format)?))
}

/// Horodatage de sous-titre : `00:01:02,345` (SRT) ou `00:01:02.345` (WebVTT).
fn stamp(t: f64, vtt: bool) -> String {
    let ms = crate::text::whole((t * 1000.0).round());
    let (h, m, s, ms) = (ms / 3_600_000, (ms / 60_000) % 60, (ms / 1000) % 60, ms % 1000);
    format!("{h:02}:{m:02}:{s:02}{}{ms:03}", if vtt { '.' } else { ',' })
}

/// Sous-titres : une entrée par phrase (apartés et échos exclus), nom de l'intervenant en tête.
/// `names` holds every speaker of `segments` ([`export_names`]).
fn subtitles(segments: &[Segment], names: &HashMap<String, String>, vtt: bool, lang: &str) -> String {
    let mut out = String::new();
    if vtt {
        out.push_str("WEBVTT\n\n");
    }
    let mut n = 0;
    let mut last_end = 0.0_f64;
    for s in segments.iter().filter(|s| !s.private && !s.is_echo) {
        let t0 = s.t0.unwrap_or(last_end);
        let t1 = s.t1.unwrap_or(t0 + 2.0).max(t0 + 0.5);
        last_end = t1;
        let who = names.get(&s.speaker).cloned().unwrap_or_else(|| display_label(&s.speaker));
        n += 1;
        if vtt {
            let (who, text) = (vtt_text(&who), vtt_text(&s.text));
            out.push_str(&format!("{} --> {}\n<v {who}>{text}\n\n", stamp(t0, true), stamp(t1, true)));
        } else {
            let (who, text) = (one_line(&who), one_line(&s.text));
            out.push_str(&format!("{n}\n{} --> {}\n{who}{}{text}\n\n", stamp(t0, false), stamp(t1, false), separator(lang)));
        }
    }
    out
}

/// A subtitle text on one line: an empty line ends the cue (SRT and WebVTT).
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A WebVTT cue text or voice name: on one line (an empty line ends the cue), `&`, `<` and `>`
/// escaped (they start an escape, a tag, or end the voice annotation), and `-->`, which a cue
/// must not contain, written `→`.
fn vtt_text(text: &str) -> String {
    one_line(text).replace("-->", "→").replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// « Eux-3 » → « Intervenant 3 » (comme dans l'interface).
pub(crate) fn display_label(label: &str) -> String {
    match label.strip_prefix("Eux-") {
        Some(n) if n.chars().all(|c| c.is_ascii_digit()) && !n.is_empty() => format!("Intervenant {n}"),
        _ => label.to_string(),
    }
}

/// A speaker label as the interface shows it, in `lang`: « Moi » → "Me", « Eux » → "Them",
/// « Salle » → "Room", « Eux-3 » → "Speaker 3"; any other label (a name) as it is.
fn export_label(label: &str, lang: &str) -> String {
    match label {
        "Moi" => crate::i18n::tr(lang, "Moi", "Me"),
        "Eux" => crate::i18n::tr(lang, "Eux", "Them"),
        "Salle" => crate::i18n::tr(lang, "Salle", "Room"),
        _ => match label.strip_prefix("Eux-") {
            Some(n) if n.chars().all(|c| c.is_ascii_digit()) && !n.is_empty() => {
                crate::i18n::tr(lang, "Intervenant {n}", "Speaker {n}").replace("{n}", n)
            }
            _ => label.to_string(),
        },
    }
}

/// The names an export shows for the speakers of `segments`: the name given to a speaker, else
/// its label in `lang` ([`export_label`]). The agent prompts keep the French labels.
fn export_names(speakers: &[crate::model::Speaker], segments: &[Segment], lang: &str) -> HashMap<String, String> {
    let mut names = crate::prompts::speaker_names(speakers);
    for s in segments {
        if !names.contains_key(&s.speaker) {
            names.insert(s.speaker.clone(), export_label(&s.speaker, lang));
        }
    }
    names
}

/// Between a speaker and what they said: « Moi : » in French, "Me: " in English.
fn separator(lang: &str) -> &'static str {
    if lang == "en" { ": " } else { " : " }
}

pub(crate) fn meeting_markdown(db: &Db, id: &str, lang: &str) -> Result<String> {
    meeting_markdown_in(db, id, lang, None)
}

/// The meeting with `translation` in place of its summary, when one is asked (#1028).
fn exported_detail(db: &Db, id: &str, translation: Option<&str>) -> Result<crate::model::MeetingDetail> {
    let mut d = db.meeting_detail(id)?.context("réunion introuvable")?;
    if let Some(translation) = translation {
        d.corrected_report = Some(translation.to_string());
    }
    Ok(d)
}

fn meeting_markdown_in(db: &Db, id: &str, lang: &str, translation: Option<&str>) -> Result<String> {
    let d = exported_detail(db, id, translation)?;
    let segs = db.segments(id, false, false)?;
    markdown_with(db, &d, &segs, lang, None)
}

/// A note's title as typed, else the whole first line of its text read as plain text
/// ([`crate::db::plain_line`]: references as their labels, no Markdown marks); `None` when there is
/// neither.
pub(crate) fn memo_text_title(title: &str, body: &str) -> Option<String> {
    let title = title.trim();
    if !title.is_empty() {
        return Some(title.to_string());
    }
    // Line by line, and only up to the first line left with text: a long body is not read past it.
    body.split('\n').map(crate::db::plain_line).find(|l| !l.is_empty())
}

/// [`memo_text_title`] from a note's stored `first_line`, which is that first line already read
/// as plain text: not read again (an escaped mark it holds, `\*`, is a character now).
pub(crate) fn memo_stored_title(title: &str, first_line: &str) -> Option<String> {
    let title = title.trim();
    let shown = if title.is_empty() { first_line.trim() } else { title };
    (!shown.is_empty()).then(|| shown.to_string())
}

/// A note's title: [`memo_text_title`], else « Note du <date of creation> ».
pub(crate) fn memo_title(m: &Memo, lang: &str) -> String {
    memo_text_title(&m.title, &m.body).unwrap_or_else(|| dated_note_title(&m.created_at, lang))
}

/// « Note du <date of creation> »: the title of a note with neither title nor text.
pub(crate) fn dated_note_title(created_at: &str, lang: &str) -> String {
    let format = if lang == "fr" { "%d/%m/%Y %H:%M" } else { "%Y-%m-%d %H:%M" };
    let date =
        khairan_protocol::parse_rfc3339(created_at).map(|d| d.strftime(format).to_string()).unwrap_or_else(|| created_at.to_string());
    format!("{} {date}", crate::i18n::tr(lang, "Note du", "Note of"))
}

/// The Markdown export of a note outside meetings: `# <title, else its first line, else its
/// date>`, a line with its project and its tags (`#tag`) when it has any, a blank line, then the
/// body as typed. A confidential note is exported like any other: the user asked for it.
pub(crate) fn memo_markdown(db: &Db, id: i64, lang: &str) -> Result<String> {
    memo_markdown_with_files(db, id, lang, None)
}

/// [`memo_markdown`], the note's references to its own attached files written as relative links
/// to the paths `files` gives (an archive's `files/<name>`), or as text without it
/// ([`render_memo_files`]).
pub(crate) fn memo_markdown_with_files(db: &Db, id: i64, lang: &str, files: Option<&HashMap<i64, String>>) -> Result<String> {
    let m = db.memo(id)?.context("note introuvable")?;
    let mut out = format!("# {}\n\n", memo_title(&m, lang));
    let mut info: Vec<String> = Vec::new();
    if let Some(p) = m.project_id.map(|p| db.get_project(p)).transpose()?.flatten() {
        info.push(format!("{}{}{}", crate::i18n::tr(lang, "Projet", "Project"), separator(lang), p.name));
    }
    if !m.tags.is_empty() {
        info.push(m.tags.iter().map(|t| format!("#{t}")).collect::<Vec<_>>().join(" "));
    }
    if !info.is_empty() {
        out.push_str(&info.join(" · "));
        out.push_str("\n\n");
    }
    let body = render_memo_files(db, m.id, &m.body, lang, LinkRendering::Export, files)?;
    out.push_str(&render_memo_body(db, &body, lang, LinkRendering::Export, !m.confidential)?);
    if !out.ends_with('\n') {
        out.push('\n');
    }
    Ok(out)
}

/// The body of note `m` as it leaves when copied formatted or printed (#1175): [`render_memo_files`]
/// and [`render_memo_body`] as the export applies them, `body` being the text on screen. A file of
/// the note keeps its reference, so that the interface can show an image on paper.
pub(crate) fn memo_copy_body(db: &Db, m: &Memo, body: &str, lang: &str) -> Result<String> {
    let kept: HashMap<i64, String> = db.memo_files(m.id)?.into_iter().map(|f| (f.id, format!("steno:file/{}", f.id))).collect();
    let body = render_memo_files(db, m.id, body, lang, LinkRendering::Copy, Some(&kept))?;
    render_memo_body(db, &body, lang, LinkRendering::Copy, !m.confidential)
}

/// `text` for Markdown to read as written: each ASCII punctuation mark escaped.
fn escape_markdown(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c.is_ascii_punctuation() {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// A note's body with its references to attached files (`steno:file/<id>`) rendered for `to`; the
/// rest is unchanged. Only the files of note `memo_id` resolve (the owner check: ids are global,
/// and a public note citing a confidential note's file must show nothing of it); any other reads
/// as missing. A file of the note: its label (its name when the label is empty), or with `links`
/// (an archive), a link (an embed stays one) to the path `links` gives it. A missing file: its
/// label, followed by « (supprimé) » / "(deleted)" in an export. One that is still on another of the
/// user's devices: the same, with « (pas encore arrivé) » / "(not here yet)". Never the file's content.
pub fn render_memo_files(
    db: &Db,
    memo_id: i64,
    body: &str,
    lang: &str,
    to: LinkRendering,
    links: Option<&HashMap<i64, String>>,
) -> Result<String> {
    use crate::inbound::links;
    let body = links::rewrite_awaited(body, links::Awaited::Files, |label| match to {
        LinkRendering::Mcp => label.to_string(),
        to => written(&format!("{label} ({})", crate::i18n::tr(lang, "pas encore arrivé", "not here yet")), to),
    });
    let refs = links::file_references(&body);
    if refs.is_empty() {
        return Ok(body);
    }
    let mut ids: Vec<i64> = refs.iter().map(|r| r.link).collect();
    ids.sort_unstable();
    ids.dedup();
    let owned = db.owned_memo_files(memo_id, &ids)?;
    Ok(links::rewrite_file_references(&body, |r| {
        let label = r.label.as_str();
        match (owned.get(&r.link), to) {
            (Some((file, _)), _) => {
                let text = if label.trim().is_empty() { file.name.as_str() } else { label };
                match links.and_then(|l| l.get(&r.link)) {
                    Some(path) => format!("{}[{}]({path})", if r.embed { "!" } else { "" }, links::escape_label(text)),
                    None => text.to_string(),
                }
            }
            (None, LinkRendering::Mcp) => label.to_string(),
            (None, to) => written(&format!("{label} ({})", crate::i18n::tr(lang, "supprimé", "deleted")), to),
        }
    }))
}

/// `text` as `to` writes it: escaped in a copy, which is read as Markdown again.
fn written(text: &str, to: LinkRendering) -> String {
    if to == LinkRendering::Copy { escape_markdown(text) } else { text.to_string() }
}

/// Where a note's references are rendered: a file the user asked for, or what an agent reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkRendering {
    /// Plain text: the target's current title, no address.
    Export,
    /// As `Export`, each piece written escaped: the interface reads it as Markdown to show it
    /// formatted.
    Copy,
    /// A link `[title](steno:...)` an agent can follow with the MCP tools.
    Mcp,
}

/// An embedded extract in a note's Markdown export (#1093): its sentences as `> Speaker : text`
/// (or an italic note when retention removed the transcript), followed by the meeting and date.
fn extract_quote_block(e: &crate::model::Extract, lang: &str, to: LinkRendering) -> String {
    let (segs, names) = extract_segments(e, lang);
    let mut lines: Vec<String> = Vec::with_capacity(segs.len() + 2);
    if segs.is_empty() {
        let empty = crate::i18n::tr(lang, "(ce passage n'est plus dans la transcription)", "(this passage is no longer in the transcript)");
        lines.push(format!("> *{empty}*"));
    } else {
        let sep = separator(lang);
        for s in &segs {
            let who = names.get(&s.speaker).cloned().unwrap_or_else(|| export_label(&s.speaker, lang));
            lines.push(format!("> {}{sep}{}", written(&who, to), written(&one_line(&s.text), to)));
        }
    }
    lines.push(">".to_string());
    lines.push(format!("> — *{}*", written(&extract_context(e, lang), to)));
    lines.join("\n")
}

/// A note's body with its references (`steno:` links, embeds too) rendered for `to`; the rest is
/// unchanged. One lookup for the distinct references that are not people. A person is its typed
/// label only, never looked up (people are not confidential, and have no address in an export).
/// A target that is gone reads as its typed label (`Export`: followed by « (supprimé) »). A target
/// that is confidential now never shows its title in a public note (`note_public`; the core keeps
/// that from happening, this is the second wall); the export of a confidential note may show it.
/// An embedded extract (`![…](steno:extract/<id>)`, #1093) becomes a Markdown quote block in
/// `Export` and `Copy` (withheld when confidential on a public note).
pub fn render_memo_body(db: &Db, body: &str, lang: &str, to: LinkRendering, note_public: bool) -> Result<String> {
    use crate::inbound::links;
    use crate::model::{Extract, LinkKind, LinkRef, LinkStatus, ResolvedLink};
    let body = links::rewrite_awaited(body, links::Awaited::Links, |label| written(label, to));
    let refs = links::references(&body);
    if refs.is_empty() {
        return Ok(body);
    }
    let mut seen: HashSet<&LinkRef> = HashSet::new();
    let distinct: Vec<LinkRef> =
        refs.iter().filter(|r| r.link.kind != LinkKind::Person && seen.insert(&r.link)).map(|r| r.link.clone()).collect();
    let looked_up = if distinct.is_empty() { Vec::new() } else { db.lookup_links(&distinct)? };
    debug_assert_eq!(looked_up.len(), distinct.len(), "lookup_links gives one entry per distinct reference");
    let resolved: HashMap<&LinkRef, &ResolvedLink> = distinct.iter().zip(looked_up.iter()).collect();
    // The box of an item that starts with an action says its status now (#1097): one character for
    // another, so the references stay where they are.
    let mut boxed = body.clone();
    for r in refs.iter().filter(|r| !r.embed && r.link.kind == LinkKind::Action) {
        let Some(found) = resolved.get(&r.link).filter(|f| !(f.confidential && note_public)) else { continue };
        let Some(done) = found.done else { continue };
        let Some(at) = task_mark(&body[..r.span.start]) else { continue };
        if done == (&body[at..=at] == " ") {
            boxed.replace_range(at..=at, if done { "x" } else { " " });
        }
    }
    let body = boxed.as_str();
    // Preload embedded extracts for Markdown export (only those found and allowed to be shown).
    let mut embedded_extracts: HashMap<i64, Extract> = HashMap::new();
    if to != LinkRendering::Mcp {
        for r in &refs {
            if !r.embed || r.link.kind != LinkKind::Extract {
                continue;
            }
            let Some(found) = resolved.get(&r.link) else { continue };
            if found.status != LinkStatus::Found || (found.confidential && note_public) {
                continue;
            }
            if let Ok(id) = r.link.target.parse::<i64>()
                && !embedded_extracts.contains_key(&id)
                && let Some(ext) = db.extract(id)?
            {
                embedded_extracts.insert(id, ext);
            }
        }
    }
    Ok(links::rewrite_references(body, |r| {
        let label = r.label.as_str();
        let Some(found) = resolved.get(&r.link) else { return written(label, to) };
        let hidden = found.confidential && note_public;
        match (found.status, to) {
            (LinkStatus::Deleted, LinkRendering::Mcp) => label.to_string(),
            (LinkStatus::Deleted, _) => written(&format!("{label} ({})", crate::i18n::tr(lang, "supprimé", "deleted")), to),
            (LinkStatus::Found, _) if hidden => written(label, to),
            (LinkStatus::Found, LinkRendering::Export | LinkRendering::Copy) => {
                if r.embed
                    && r.link.kind == LinkKind::Extract
                    && alone_on_its_line(body, &r.span)
                    && let Ok(id) = r.link.target.parse::<i64>()
                    && let Some(ext) = embedded_extracts.get(&id)
                {
                    return extract_quote_block(ext, lang, to);
                }
                written(found.title.as_deref().unwrap_or(label), to)
            }
            (LinkStatus::Found, LinkRendering::Mcp) => {
                format!("[{}]({})", links::escape_label(found.title.as_deref().unwrap_or(label)), links::address(&r.link))
            }
            (LinkStatus::NotInReport, LinkRendering::Mcp) if !hidden => match &found.meeting_id {
                Some(m) => format!("[{}](steno:meeting/{m})", links::escape_label(label)),
                None => label.to_string(),
            },
            (LinkStatus::NotInReport, _) => written(label, to),
        }
    }))
}

/// Where the character of a task item's box is in `before`, the text up to a reference, when the
/// reference's line holds nothing before it but the item's marker and box (`- [ ] `,
/// `> 1. [x] `): a reference further in the sentence belongs to another task. The editor reads the
/// same items.
fn task_mark(before: &str) -> Option<usize> {
    // Read back over what a marker and a box are made of only, never a whole long line.
    let marks = |c: char| matches!(c, ' ' | '\t' | '>' | '-' | '*' | '+' | '.' | ')' | '[' | ']' | 'x' | 'X' | '0'..='9');
    let start = match before.rfind(|c| !marks(c)) {
        None => 0,
        Some(at) if before[at..].starts_with('\n') => at + 1,
        Some(_) => return None,
    };
    let head = before[start..].trim_end_matches([' ', '\t']);
    if start + head.len() == before.len() {
        return None;
    }
    let head = head.strip_suffix(']')?;
    let mark = head.len().checked_sub(1)?;
    let marker = head.strip_suffix([' ', 'x', 'X'])?.strip_suffix('[')?;
    let item = marker.trim_start_matches([' ', '\t', '>']);
    let number = item.trim_start_matches(|c: char| c.is_ascii_digit());
    let after = if number.len() == item.len() { item.strip_prefix(['-', '*', '+']) } else { number.strip_prefix(['.', ')']) }?;
    (!after.is_empty() && after.trim_matches([' ', '\t']).is_empty()).then_some(start + mark)
}

/// Whether `span` is the only thing on its line of `body` (spaces aside): the editor shows an
/// embedded extract as a card only then, and a quote block in the middle of a line or after a list
/// marker would break it.
fn alone_on_its_line(body: &str, span: &std::ops::Range<usize>) -> bool {
    let before = body[..span.start].rsplit('\n').next().unwrap_or("");
    let after = body[span.end..].split('\n').next().unwrap_or("");
    before.trim().is_empty() && after.trim().is_empty()
}

/// What a reference of a notepad line reads as when the line leaves the user's own view.
pub(crate) fn confidential_item(lang: &str) -> String {
    crate::i18n::tr(lang, "(élément confidentiel)", "(confidential item)")
}

/// The meeting's notepad lines as they may leave the user's own view (summary prompt, exports,
/// `.steno` files, `steno mcp`, live answers): each reference to something confidential, or to
/// something gone, reads « (élément confidentiel) » (`lang`), its label and address left out; the
/// rest of the text is unchanged. One lookup for the distinct references of every line.
pub(crate) fn hide_confidential_references(db: &Db, notes: &mut [crate::model::Note], lang: &str) -> Result<()> {
    use crate::inbound::links;
    use crate::model::{LinkKind, LinkRef, LinkStatus};
    let found: Vec<Vec<links::Reference>> = notes.iter().map(|n| links::references(&n.text)).collect();
    let mut seen: HashSet<&LinkRef> = HashSet::new();
    let distinct: Vec<LinkRef> =
        found.iter().flatten().filter(|r| r.link.kind != LinkKind::Person && seen.insert(&r.link)).map(|r| r.link.clone()).collect();
    if distinct.is_empty() {
        return Ok(());
    }
    let looked_up = db.lookup_links(&distinct)?;
    let resolved: HashMap<&LinkRef, &crate::model::ResolvedLink> = distinct.iter().zip(looked_up.iter()).collect();
    let placeholder = confidential_item(lang);
    for (n, refs) in notes.iter_mut().zip(&found) {
        let hidden: Vec<&links::Reference> = refs
            .iter()
            // Its label may name what a target gone was: hidden as well. A person never is.
            .filter(|r| {
                r.link.kind != LinkKind::Person && resolved.get(&r.link).is_none_or(|f| f.confidential || f.status == LinkStatus::Deleted)
            })
            .collect();
        if hidden.is_empty() {
            continue;
        }
        let mut out = String::with_capacity(n.text.len());
        let mut last = 0;
        for r in hidden {
            out.push_str(&n.text[last..r.span.start]);
            out.push_str(&placeholder);
            last = r.span.end;
        }
        out.push_str(&n.text[last..]);
        n.text = out;
    }
    Ok(())
}

/// The first non-empty line of a note's text, its references read as their labels (no address),
/// for lists.
pub fn memo_first_line(body: &str) -> String {
    memo_text_title("", body).unwrap_or_default()
}

/// The markdown export of a meeting (`segments`: its transcript without asides or echoes). With
/// a note-vault `style`, the actions are tasks and the decisions say what they replace (see
/// [`vault`]); the YAML header is added by the caller.
fn markdown_with(
    db: &Db,
    d: &crate::model::MeetingDetail,
    segs: &[Segment],
    lang: &str,
    style: Option<&AutoExportStyle>,
) -> Result<String> {
    let m = &d.meeting;
    let date = crate::report::meeting_date(m, lang);
    let title = crate::report::meeting_title(m, lang);
    let mut out = String::new();
    let stale_corr = d.report.as_ref().is_some_and(|r| r.correlation_stale);
    match summary_markdown(d) {
        Some(md) => {
            out.push_str(md.trim());
            out.push('\n');
        }
        None => {
            let none = crate::i18n::tr(lang, "pas encore de compte rendu", "no summary yet");
            out.push_str(&format!("# {title} — {date}\n\n_({none})_\n"));
        }
    }
    if let Some(style) = style {
        if let Some(body) = vault::decisions(db, d, lang)? {
            out = crate::report::replace_section_body(&out, "Décisions", &body)
                .unwrap_or_else(|| format!("{out}\n## {}\n{body}", crate::i18n::tr(lang, "Décisions", "Decisions")));
        }
        if !d.actions.is_empty() {
            let body = vault::actions(d, lang, style);
            out = crate::report::replace_section_body(&out, "Actions", &body).unwrap_or_else(|| format!("{out}\n## Actions\n{body}"));
        }
    } else if !d.actions.is_empty() && crate::report::section(&out, "Actions").is_none() {
        // An Actions section in any language (its marker, #230) already lists them.
        out.push_str("\n## Actions\n");
        // An owner is a name, or a speaker label: shown as the transcript shows that speaker.
        let speakers = crate::prompts::speaker_names(&d.speakers);
        for a in &d.actions {
            let check = if a.status == "done" { "x" } else { " " };
            let owner = a.owner.as_deref().map(|o| speakers.get(o).cloned().unwrap_or_else(|| export_label(o, lang)));
            out.push_str(&format!(
                "- [{check}] **{}** — {} — {}\n",
                owner.unwrap_or_else(|| "?".into()),
                a.text,
                a.due.clone().unwrap_or_else(|| "—".into())
            ));
        }
    }
    if !stale_corr && !d.refs.is_empty() {
        out.push_str(&format!("\n## {}\n", crate::i18n::tr(lang, "Références", "References")));
        for r in &d.refs {
            let v = if r.verified { crate::i18n::tr(lang, "vérifié", "verified") } else { crate::i18n::tr(lang, "supposé", "assumed") };
            let link = r.url.clone().map(|u| format!(" <{u}>")).unwrap_or_default();
            out.push_str(&format!("- [{}] `{}` {}{} ({v})\n", r.kind, r.reference, r.title.clone().unwrap_or_default(), link));
        }
    }
    let names = export_names(&d.speakers, segs, lang);
    out.push_str(&notes_markdown(&db.public_notes(&d.meeting.id, lang)?, &d.meeting, segs, &names, lang));
    if !segs.is_empty() {
        out.push_str(&transcript_markdown(segs, &db.chapters(&d.meeting.id)?, &names, lang));
    }
    Ok(out)
}

/// The summary as it leaves in an export: its decisions and actions as corrected by hand (#1290),
/// without a correlation that no longer holds.
pub(crate) fn summary_markdown(d: &crate::model::MeetingDetail) -> Option<String> {
    let r = d.report.as_ref()?;
    let md = d.corrected_report.as_ref().unwrap_or(&r.markdown);
    Some(if r.correlation_stale { crate::report::remove_section(md, crate::correlate::SECTION) } else { md.clone() })
}

/// The transcript section of the Markdown export (`segments`: without asides or echoes): its
/// chapters first (issue #1030), `- [mm:ss] Title`, then the transcript with each chapter's title
/// as a heading before the line it starts at.
fn transcript_markdown(segs: &[Segment], chapters: &[crate::model::Chapter], names: &HashMap<String, String>, lang: &str) -> String {
    let mut out = String::new();
    let starts: HashMap<i64, &str> = chapters.iter().map(|c| (c.segment_id, c.title.as_str())).collect();
    let breaks = starts.keys().copied().collect();
    let lines = crate::prompts::transcript_lines(segs, names, &breaks);
    // Only the chapters whose sentence is in this transcript.
    let listed: Vec<(&str, f64)> =
        lines.iter().filter_map(|l| l.segments.first().and_then(|s| starts.get(s)).map(|t| (*t, l.t0))).collect();
    if !listed.is_empty() {
        out.push_str(&format!("\n## {}\n\n", crate::i18n::tr(lang, "Chapitres", "Chapters")));
        for (title, t0) in &listed {
            out.push_str(&format!("- [{}] {title}\n", crate::prompts::clock(Some(*t0))));
        }
    }
    out.push_str(&format!("\n---\n\n## {}\n\n", crate::i18n::tr(lang, "Transcription", "Transcript")));
    for line in &lines {
        if let Some(title) = line.segments.first().and_then(|s| starts.get(s)) {
            if !out.ends_with("\n\n") {
                out.push('\n');
            }
            out.push_str(&format!("### {title}\n\n"));
        }
        for l in crate::prompts::render_line(line, separator(lang)).lines() {
            out.push_str(l);
            out.push_str("  \n");
        }
    }
    out
}

/// Seconds before a note (or a marked moment) in which the sentences of the passage it relates to start.
const PASSAGE_BEFORE_S: f64 = 30.0;
/// Sentences of that passage shown under the note: the last ones said before it.
const PASSAGE_SENTENCES: usize = 2;

/// The user's notes as typed (asides left out by the caller), each followed by the passage of the
/// transcript it relates to; those written before `meeting` say so (#1173). Their headings go two
/// levels down, under the section's.
fn notes_markdown(
    notes: &[crate::model::Note],
    meeting: &crate::model::Meeting,
    segs: &[Segment],
    names: &HashMap<String, String>,
    lang: &str,
) -> String {
    if notes.is_empty() {
        return String::new();
    }
    let mut out = format!("\n## {}\n\n", crate::i18n::tr(lang, "Notes prises pendant la réunion", "Notes taken during the meeting"));
    for n in notes {
        let at = match n.at_s {
            Some(t) => format!(" ({})", crate::prompts::clock(Some(t))),
            None if n.is_before(meeting) => format!(" ({})", crate::i18n::tr(lang, "avant la réunion", "before the meeting")),
            None => String::new(),
        };
        if n.is_mark() {
            let label = n.text.trim().replace('\n', " ");
            let mark = crate::i18n::tr(lang, "Moment marqué", "Marked moment");
            out.push_str(&format!("- ⏱{at} {mark}{}\n", if label.is_empty() { String::new() } else { format!(" — {label}") }));
        } else {
            let mut lines = n.text.trim().lines().filter(|l| !l.trim().is_empty());
            let Some(first) = lines.next() else { continue };
            let level = first.len() - first.trim_start_matches('#').len();
            let first = if (1..=4).contains(&level) {
                format!("{} {}", "#".repeat(level + 2), first[level..].trim())
            } else if first.starts_with("- ") || first.starts_with("* ") || first.starts_with("  ") {
                first.to_string()
            } else {
                format!("- {first}")
            };
            out.push_str(&format!("{first}{at}\n"));
            for l in lines {
                out.push_str(&format!("{l}\n"));
            }
        }
        if let Some(at_s) = n.at_s {
            let said: Vec<&Segment> =
                segs.iter().filter(|s| s.t0.is_some_and(|t0| (at_s - PASSAGE_BEFORE_S..=at_s + 1.0).contains(&t0))).collect();
            for s in &said[said.len().saturating_sub(PASSAGE_SENTENCES)..] {
                let who = names.get(&s.speaker).cloned().unwrap_or_else(|| export_label(&s.speaker, lang));
                out.push_str(&format!("  > [{}] {who}{}{}\n", crate::prompts::clock(s.t0), separator(lang), one_line(&s.text)));
            }
        }
    }
    out
}

/// [`auto_export_as`] in the plain format: `<dir>/<id>.md`.
pub fn auto_export(db: &Db, id: &str, dir: &Path, lang: &str) -> Result<Option<PathBuf>> {
    auto_export_as(db, id, dir, lang, &AutoExportStyle::default())
}

/// Writes the automatic export of a meeting and returns its path: `<dir>/<id>.md`, or in the
/// note-vault format `<dir>/<date> <title> [<short id>].md` (see [`AutoExportStyle`]). The meeting's file
/// in the other format, and its file under an earlier name (renamed meeting), are removed.
/// Automatic export (Settings → Privacy): never a confidential meeting. Confidentiality is
/// read again before and after writing a temporary file, which is only renamed if the
/// meeting has not switched to confidential in the meantime, and once more after the rename:
/// a meeting made confidential or deleted while the file was being moved into place loses it,
/// whichever of this check and the removal that follows the switch comes last.
/// `lang`: the interface language, for the title line, the headings and the file name (see
/// `meeting_export`).
pub fn auto_export_as(db: &Db, id: &str, dir: &Path, lang: &str, style: &AutoExportStyle) -> Result<Option<PathBuf>> {
    let Some(plain) = auto_export_path(dir, id) else {
        bail!("identifiant de réunion invalide");
    };
    let confidential = || -> Result<bool> { Ok(db.get_meeting(id)?.map(|m| m.confidential).unwrap_or(true)) };
    if confidential()? {
        return Ok(None);
    }
    std::fs::create_dir_all(dir)?;
    let (md, p) = if style.vault {
        let d = db.meeting_detail(id)?.context("réunion introuvable")?;
        (vault::markdown(db, &d, lang, style)?, vault::target(dir, &d.meeting, lang)?)
    } else {
        (meeting_markdown(db, id, lang)?, plain.clone())
    };
    let tmp = dir.join(format!(".{id}.md.tmp"));
    std::fs::write(&tmp, md)?;
    let put = crate::paths::rename_if(&tmp, &p, || matches!(confidential(), Ok(false)));
    if !matches!(put, Ok(true)) {
        let _ = std::fs::remove_file(&tmp);
    }
    if !put? {
        return Ok(None);
    }
    if style.vault {
        remove_plain_export(dir, id);
    }
    vault::remove(dir, id, Some(&p));
    if confidential()? {
        remove_auto_export(dir, id);
        return Ok(None);
    }
    Ok(Some(p))
}

/// File written by [`auto_export`] for a meeting in the plain format: `<dir>/<id>.md`. `None`
/// when the id could name a file elsewhere (path separators, `..`).
pub(crate) fn auto_export_path(dir: &Path, id: &str) -> Option<PathBuf> {
    crate::paths::valid_meeting_id(id).then(|| dir.join(format!("{id}.md")))
}

/// Removes the automatic export of a meeting made confidential or deleted, in either format:
/// exactly `<dir>/<id>.md`, and the note-vault files of the meeting (name ending with
/// ` [<short id>].md`, header not naming another meeting), and nothing else in the folder.
pub(crate) fn remove_auto_export(dir: &Path, id: &str) {
    remove_plain_export(dir, id);
    vault::remove(dir, id, None);
}

/// Removes exactly `<dir>/<id>.md`.
fn remove_plain_export(dir: &Path, id: &str) {
    let Some(p) = auto_export_path(dir, id) else { return };
    match std::fs::remove_file(&p) {
        Ok(()) => tracing::info!("automatic export of meeting {id} removed"),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => tracing::warn!("automatic export of meeting {id} not removed ({}): {e}", p.display()),
    }
}

/// Writes `<dir>/<id>.<extension>` in the given format (see [`FORMATS`]) and returns the path.
/// `lang`: the interface language, for the title line (see `meeting_export`).
pub fn export_to_dir_as(db: &Db, id: &str, dir: &Path, format: &str, lang: &str) -> Result<PathBuf> {
    if !crate::paths::valid_meeting_id(id) {
        anyhow::bail!("identifiant de réunion invalide");
    }
    let ext = extension(format)?;
    std::fs::create_dir_all(dir)?;
    let p = dir.join(format!("{id}.{ext}"));
    std::fs::write(&p, meeting_export_bytes(db, id, format, lang)?)?;
    Ok(p)
}

// ---------------------------------------------------------------- extracts (issue #947)

/// An extract's sentences as transcript segments (asides and echoes are never among them), with
/// the names an export shows for their speakers.
fn extract_segments(e: &crate::model::Extract, lang: &str) -> (Vec<Segment>, HashMap<String, String>) {
    let segs: Vec<Segment> = e
        .sentences
        .iter()
        .zip(1_i64..)
        .map(|(s, seq)| Segment {
            id: s.segment_id,
            meeting_id: e.meeting_id.clone(),
            seq,
            ts: s.ts.clone(),
            t0: s.t0,
            t1: s.t1,
            channel: String::new(),
            speaker: s.speaker.clone(),
            text: s.text.clone(),
            private: false,
            is_echo: false,
            request_id: None,
            original_text: None,
        })
        .collect();
    let speakers: Vec<crate::model::Speaker> = e
        .sentences
        .iter()
        .filter(|s| s.display_name.is_some())
        .map(|s| crate::model::Speaker { label: s.speaker.clone(), display_name: s.display_name.clone() })
        .collect();
    let names = export_names(&speakers, &segs, lang);
    (segs, names)
}

/// The local clock time of a point of the meeting: its start plus `offset` seconds on the
/// transcript's timeline, else the time a sentence was saved (`ts`).
fn clock_at(started_at: &str, offset: Option<f64>, ts: Option<&str>) -> Option<jiff::ZonedDateTime> {
    let from_start = offset.filter(|t| t.is_finite() && *t >= 0.0).and_then(|t| {
        let start = khairan_protocol::parse_rfc3339(started_at)?;
        let ms = i64::try_from(crate::text::whole((t * 1000.0).round())).ok()?;
        start.checked_add(jiff::SignedDuration::from_millis(ms)).ok()
    });
    from_start.or_else(|| ts.and_then(khairan_protocol::parse_rfc3339))
}

/// A day as people write it: « 12 mars 2026 » in French, where the first of a month is « 1er mars 2026 »,
/// "12 March 2026" in English.
pub(crate) fn spoken_day(d: jiff::civil::Date, lang: &str) -> String {
    const FR: [&str; 12] =
        ["janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre", "décembre"];
    const EN: [&str; 12] =
        ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    let months = if lang == "en" { EN } else { FR };
    let month = months.get(usize::try_from(d.month()).unwrap_or(1).saturating_sub(1)).copied().unwrap_or("");
    let ordinal = if d.day() == 1 && lang != "en" { "er" } else { "" };
    format!("{}{ordinal} {month} {}", d.day(), d.year())
}

/// The clock times of an extract's passage, « 10:42–10:44 », when they are known.
pub(crate) fn extract_times(e: &crate::model::Extract) -> Option<String> {
    let (first, last) = (e.sentences.first(), e.sentences.last());
    let start = clock_at(&e.meeting_started_at, e.t0.or(first.and_then(|s| s.t0)), first.map(|s| s.ts.as_str()))?;
    let end = clock_at(&e.meeting_started_at, e.t1.or(last.and_then(|s| s.t1.or(s.t0))), last.map(|s| s.ts.as_str()));
    Some(match end {
        Some(b) => format!("{}–{}", start.strftime("%H:%M"), b.strftime("%H:%M")),
        None => start.strftime("%H:%M").to_string(),
    })
}

/// An extract's context line: « Comité hebdomadaire, 12 mars 2026, 10:42–10:44 » (the meeting's
/// title, the day, and the clock times of the passage, when they are known).
pub(crate) fn extract_context(e: &crate::model::Extract, lang: &str) -> String {
    let title = e.meeting_title.clone().filter(|t| !t.trim().is_empty()).unwrap_or_else(|| crate::i18n::tr(lang, "Réunion", "Meeting"));
    let first = e.sentences.first();
    let start = clock_at(&e.meeting_started_at, e.t0.or(first.and_then(|s| s.t0)), first.map(|s| s.ts.as_str()))
        .or_else(|| khairan_protocol::parse_rfc3339(&e.meeting_started_at));
    let mut parts = vec![crate::inbound::text::single_line(&title, 200)];
    parts.extend(start.map(|d| spoken_day(d.date(), lang)));
    parts.extend(extract_times(e));
    parts.join(", ")
}

/// An extract as text (`txt`) or Markdown (`markdown`), in `lang`: its title or comment if any,
/// its context line, then its sentences as the transcript export writes them.
pub(crate) fn extract_export(e: &crate::model::Extract, format: &str, lang: &str) -> Result<String> {
    let (segs, names) = extract_segments(e, lang);
    let context = extract_context(e, lang);
    let body = crate::prompts::transcript_with(&segs, &names, separator(lang));
    let empty = crate::i18n::tr(lang, "(ce passage n'est plus dans la transcription)", "(this passage is no longer in the transcript)");
    match format {
        "txt" => {
            let mut out = String::new();
            if let Some(t) = &e.title {
                out.push_str(t);
                out.push('\n');
            }
            out.push_str(&context);
            out.push_str("\n\n");
            out.push_str(if body.is_empty() { &empty } else { &body });
            out.push('\n');
            Ok(out)
        }
        "markdown" => {
            let heading = e.title.clone().unwrap_or_else(|| crate::i18n::tr(lang, "Extrait", "Extract"));
            let mut out = format!("## {heading}\n\n_{context}_\n\n");
            if body.is_empty() {
                out.push_str(&format!("_{empty}_\n"));
            }
            for line in body.lines() {
                out.push_str("> ");
                out.push_str(line);
                out.push_str("  \n");
            }
            Ok(out)
        }
        other => bail!("format d'export inconnu : {other}"),
    }
}

/// Name proposed for an extract's file: `2026-03-12-comite-hebdomadaire-extrait-1042.<ext>`.
pub(crate) fn extract_file_name(e: &crate::model::Extract, ext: &str, lang: &str) -> String {
    let date = e.meeting_started_at.get(..10).unwrap_or("reunion");
    let title = crate::text::slugify(e.meeting_title.as_deref().unwrap_or("reunion"));
    let word = crate::i18n::tr(lang, "extrait", "extract");
    let at = clock_at(&e.meeting_started_at, e.t0, e.sentences.first().map(|s| s.ts.as_str()))
        .map(|d| format!("-{}", d.strftime("%H%M")))
        .unwrap_or_default();
    format!("{date}-{}-{word}{at}.{ext}", if title.is_empty() { "reunion" } else { &title })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #1097: the box of an item that starts with a reference to an action is that action's status,
    /// written when the note is read, never in its text.
    #[test]
    fn a_box_that_cites_an_action_takes_its_status_at_reading() {
        let core = crate::core::Core::new(Db::open_in_memory().unwrap(), Default::default()).unwrap();
        let db = core.db();
        for id in ["m1", "secret"] {
            db.insert_meeting(&crate::model::Meeting {
                id: id.into(),
                title: Some("Point Cygne".into()),
                title_source: None,
                started_at: "2026-03-12T10:00:00+01:00".into(),
                ended_at: None,
                status: "done".into(),
                confidential: false,
                agent_provider: None,
                agent_session_id: None,
                correlation: None,
                call_app: None,
                project_id: None,
            })
            .unwrap();
        }
        let new = |text: &str| crate::model::NewAction { text: text.into(), ..Default::default() };
        db.replace_decisions_actions("m1", &[], &[new("Faite"), new("Ouverte")]).unwrap();
        db.replace_decisions_actions("secret", &[], &[new("Cachée")]).unwrap();
        let (done, open) = (db.actions("m1").unwrap()[0].id, db.actions("m1").unwrap()[1].id);
        let hidden = db.actions("secret").unwrap()[0].id;
        db.set_action_status(done, "done").unwrap();
        db.set_action_status(hidden, "done").unwrap();
        let (d, o) = (format!("[f](steno:action/m1/{done})"), format!("[o](steno:action/m1/{open})"));
        let body = [
            format!("- [ ] {d}"),
            format!("* [x] {o} avant vendredi"),
            format!("> 1. [ ]   {d}"),
            format!("- [X] {d}"),
            "- [ ] [perdue](steno:action/m1/999)".into(),
            "- [x] [sans réunion](steno:action/nulle/1)".into(),
            format!("- [ ] relire avant {d}"),
            format!("- [ ]{d}"),
            format!("[ ] {d}"),
            "- [ ] [s](steno:action/secret/".to_string() + &format!("{hidden})"),
            "- [ ] ordinaire".into(),
            "```".into(),
            format!("- [ ] {d}"),
            "```".into(),
        ]
        .join("\n");
        let note = core.create_memo(crate::core::MemoInput { body: Some(body.clone()), ..Default::default() }).unwrap();
        // The second wall: the meeting turns confidential while the note stays public.
        db.with(|c| c.execute("UPDATE meetings SET confidential=1 WHERE id='secret'", [])).unwrap();
        db.with(|c| c.execute("UPDATE memos SET confidential=0", [])).unwrap();

        let want = [
            "- [x] Faite",
            "* [ ] Ouverte avant vendredi",
            "> 1. [x]   Faite",
            "- [X] Faite",
            "- [ ] perdue",
            "- [x] sans réunion (supprimé)",
            "- [ ] relire avant Faite",
            "- [ ]Faite",
            "[ ] Faite",
            "- [ ] s",
            "- [ ] ordinaire",
        ];
        let lines = |text: &str| -> Vec<String> { text.lines().map(String::from).collect() };
        let exported = lines(&memo_markdown(db, note.id, "fr").unwrap());
        let from = exported.iter().position(|l| l == want[0]).unwrap_or_else(|| panic!("{exported:?}"));
        assert_eq!(exported[from..from + want.len()], want);
        // The copy and the print read the text on screen the same way, escaped.
        let copied = core.render_memo_copy(note.id, &body).unwrap();
        assert!(copied.starts_with("- [x] Faite\n* [ ] Ouverte avant vendredi\n> 1. [x]   Faite\n"), "{copied}");
        // The note keeps its text, and code its own.
        assert_eq!(core.memo(note.id).unwrap().body, body);
        assert!(exported.contains(&format!("- [ ] {d}")), "{exported:?}");

        let found = core
            .resolve_links(&[
                crate::model::LinkRef { kind: crate::model::LinkKind::Action, target: format!("m1/{done}") },
                crate::model::LinkRef { kind: crate::model::LinkKind::Action, target: format!("m1/{open}") },
                crate::model::LinkRef { kind: crate::model::LinkKind::Action, target: "m1/999".into() },
                crate::model::LinkRef { kind: crate::model::LinkKind::Meeting, target: "m1".into() },
            ])
            .unwrap();
        assert_eq!(found.iter().map(|l| l.done).collect::<Vec<_>>(), [Some(true), Some(false), None, None]);

        // A trashed meeting: the box is the character written.
        core.trash_meeting("m1").unwrap();
        let trashed = memo_markdown(db, note.id, "fr").unwrap();
        assert!(trashed.contains("- [ ] f (supprimé)") && trashed.contains("* [x] o (supprimé)"), "{trashed}");
    }

    #[test]
    fn memo_markdown_has_title_project_tags_and_body() {
        let core = crate::core::Core::new(Db::open_in_memory().unwrap(), Default::default()).unwrap();
        let nova = core.create_project("Nova").unwrap().project.id;
        let m = core
            .create_memo(crate::core::MemoInput {
                title: Some("Idées d'atelier".into()),
                body: Some("Premier point\n\n- un\n- deux".into()),
                project_id: Some(Some(nova)),
                ..Default::default()
            })
            .unwrap();
        core.set_memo_tags(m.id, &["atelier".to_string(), "Idée".to_string()]).unwrap();
        let db = core.db();
        assert_eq!(
            memo_markdown(db, m.id, "fr").unwrap(),
            "# Idées d'atelier\n\nProjet : Nova · #atelier #Idée\n\nPremier point\n\n- un\n- deux\n"
        );
        assert_eq!(
            memo_markdown(db, m.id, "en").unwrap(),
            "# Idées d'atelier\n\nProject: Nova · #atelier #Idée\n\nPremier point\n\n- un\n- deux\n"
        );
        // No title: the first non-empty line; no project, no tag: no line about them.
        let bare =
            core.create_memo(crate::core::MemoInput { body: Some("\n  Appeler Inès  \nvendredi".into()), ..Default::default() }).unwrap();
        assert_eq!(memo_markdown(db, bare.id, "fr").unwrap(), "# Appeler Inès\n\n\n  Appeler Inès  \nvendredi\n");
        // Neither title nor text: the date.
        let empty = core.create_memo(crate::core::MemoInput { title: Some("x".into()), ..Default::default() }).unwrap();
        core.update_memo(empty.id, crate::core::MemoInput { title: Some(String::new()), ..Default::default() }).unwrap();
        assert!(memo_markdown(db, empty.id, "fr").unwrap().starts_with("# Note du "));
        assert!(memo_markdown(db, empty.id, "en").unwrap().starts_with("# Note of "));
        assert_eq!(memo_markdown(db, 9999, "fr").unwrap_err().to_string(), "note introuvable");
    }

    #[test]
    fn a_dated_note_title_reads_its_date_at_its_own_offset() {
        // The time as written, at the offset it was written with (the core writes local time).
        assert_eq!(dated_note_title("2026-03-04T21:05:09+01:00", "fr"), "Note du 04/03/2026 21:05");
        assert_eq!(dated_note_title("2026-03-04T21:05:09+01:00", "en"), "Note of 2026-03-04 21:05");
        assert_eq!(dated_note_title("2026-12-31T23:59:00.123456789-05:00", "fr"), "Note du 31/12/2026 23:59");
        // Not a date: shown as stored.
        assert_eq!(dated_note_title("hier", "fr"), "Note du hier");
    }

    fn meeting_row(core: &crate::core::Core, id: &str, title: &str) {
        core.db()
            .insert_meeting(&crate::model::Meeting {
                id: id.into(),
                title: Some(title.into()),
                title_source: Some("user".into()),
                started_at: "2026-03-12T10:00:00+01:00".into(),
                ended_at: None,
                status: "done".into(),
                confidential: false,
                agent_provider: None,
                agent_session_id: None,
                correlation: None,
                call_app: None,
                project_id: None,
            })
            .unwrap();
    }

    #[test]
    fn export_turns_references_into_current_titles() {
        let core = crate::core::Core::new(Db::open_in_memory().unwrap(), Default::default()).unwrap();
        meeting_row(&core, "m1", "Ancien titre");
        let old = core
            .create_memo(crate::core::MemoInput { title: Some("Ancienne note".into()), body: Some("x".into()), ..Default::default() })
            .unwrap();
        let body =
            format!("Voir [Ancien titre](steno:meeting/m1), [Inès](steno:person/in%C3%A8s) et [Ancienne note](steno:note/{}).", old.id);
        let note =
            core.create_memo(crate::core::MemoInput { title: Some("Suivi".into()), body: Some(body), ..Default::default() }).unwrap();
        core.rename_meeting("m1", "Point budget Cygne").unwrap();
        core.delete_memo(old.id).unwrap();
        let db = core.db();
        let fr = memo_markdown(db, note.id, "fr").unwrap();
        assert!(fr.contains("Voir Point budget Cygne, Inès et Ancienne note (supprimé)."), "{fr}");
        let en = memo_markdown(db, note.id, "en").unwrap();
        assert!(en.contains("Ancienne note (deleted)."), "{en}");
        assert!(!fr.contains("steno:") && !en.contains("steno:"));
    }

    #[test]
    fn export_of_a_public_note_never_shows_a_confidential_title() {
        let core = crate::core::Core::new(Db::open_in_memory().unwrap(), Default::default()).unwrap();
        meeting_row(&core, "m1", "Point budget Cygne");
        let note = core
            .create_memo(crate::core::MemoInput {
                title: Some("Suivi".into()),
                body: Some("[Réunion budget](steno:meeting/m1)".into()),
                ..Default::default()
            })
            .unwrap();
        assert!(!note.confidential);
        // Behind the core's back: the note stays public.
        core.db().with(|c| c.execute("UPDATE meetings SET confidential=1 WHERE id='m1'", [])).unwrap();
        let out = memo_markdown(core.db(), note.id, "fr").unwrap();
        assert!(out.contains("Réunion budget") && !out.contains("Point budget Cygne") && !out.contains("steno:"), "{out}");
    }

    #[test]
    fn a_copied_body_follows_the_export_rules_and_reads_as_written_in_markdown() {
        let core = crate::core::Core::new(Db::open_in_memory().unwrap(), Default::default()).unwrap();
        meeting_row(&core, "m1", "Ancien titre");
        let sentence = core
            .db()
            .insert_segment(&crate::db::NewSegment {
                meeting_id: "m1".into(),
                ts: "2026-03-12T10:02:00+01:00".into(),
                t0: Some(120.0),
                t1: Some(125.0),
                channel: "me".into(),
                speaker: "Moi".into(),
                text: "On sème *trois* bacs.".into(),
                private: false,
                is_echo: false,
            })
            .unwrap();
        let ext = core.create_extract("m1", &[sentence.id], None, Some("Semis")).unwrap();
        let note =
            core.create_memo(crate::core::MemoInput { title: Some("Suivi".into()), body: Some("x".into()), ..Default::default() }).unwrap();
        core.rename_meeting("m1", "Point __bacs__").unwrap();
        // The body as on screen, not the stored one: what was typed a moment ago is copied too.
        let body = format!("[Ancien titre](steno:meeting/m1) et [Parti](steno:note/999)\n\n![Semis](steno:extract/{})", ext.id);
        let out = core.render_memo_copy(note.id, &body).unwrap();
        assert!(out.starts_with(r"Point \_\_bacs\_\_ et Parti \(supprimé\)"), "{out}");
        assert!(out.contains(r"> Moi : On sème \*trois\* bacs\."), "{out}");
        assert!(out.contains(r"> — *Point \_\_bacs\_\_\, 12 mars 2026\, 10\:02–10\:02*"), "{out}");
        assert!(!out.contains("steno:"), "{out}");

        // A public note, a meeting since made confidential: neither its title nor its sentences.
        core.db().with(|c| c.execute("UPDATE meetings SET confidential=1 WHERE id='m1'", [])).unwrap();
        let hidden = core.render_memo_copy(note.id, &body).unwrap();
        assert!(hidden.starts_with("Ancien titre et "), "{hidden}");
        assert!(!hidden.contains("bacs") && hidden.ends_with("\n\nSemis"), "{hidden}");

        assert!(core.render_memo_copy(9999, "x").is_err());
        assert!(core.render_memo_copy(note.id, &"x".repeat(1_048_577)).is_err());
    }

    #[test]
    fn a_copied_body_shows_its_own_files_and_marks_the_others_gone() {
        let core = crate::core::Core::new(Db::open_in_memory().unwrap(), Default::default()).unwrap();
        let note =
            core.create_memo(crate::core::MemoInput { title: Some("Suivi".into()), body: Some("x".into()), ..Default::default() }).unwrap();
        let out = core.render_memo_copy(note.id, "![Plan](steno:file/999)").unwrap();
        assert_eq!(out, r"Plan \(supprimé\)");
    }

    #[test]
    fn what_is_still_on_another_device_leaves_as_its_label() {
        const U: &str = "0191e0a0-7c1e-7cc3-98c4-dc0c0c07398f";
        let core = crate::core::Core::new(Db::open_in_memory().unwrap(), Default::default()).unwrap();
        let body = format!(
            "![Plan *a*](steno:file/~{U}) puis [devis.pdf](steno:file/~{U}), voir [Atelier](steno:note/~{U}).\n\n\
             [![Croquis](steno:file/~{U})](steno:meeting/~{U}) et `[x](steno:note/~{U})`"
        );
        let note = core
            .create_memo(crate::core::MemoInput { title: Some("Suivi".into()), body: Some(body.clone()), ..Default::default() })
            .unwrap();
        let code = format!("`[x](steno:note/~{U})`");
        assert_eq!(
            memo_markdown(core.db(), note.id, "fr").unwrap(),
            format!(
                "# Suivi\n\nPlan *a* (pas encore arrivé) puis devis.pdf (pas encore arrivé), voir Atelier.\n\n\
                 Croquis (pas encore arrivé) et {code}\n"
            )
        );
        assert!(memo_markdown(core.db(), note.id, "en").unwrap().contains("devis.pdf (not here yet), voir Atelier."));
        let copied = core.render_memo_copy(note.id, &body).unwrap();
        assert!(copied.starts_with(r"Plan \*a\* \(pas encore arrivé\) puis devis\.pdf \(pas encore arrivé\), voir Atelier."), "{copied}");
        // What an agent reads: labels alone, as for a file that is gone.
        let read = render_memo_files(core.db(), note.id, &body, "fr", LinkRendering::Mcp, None).unwrap();
        let read = render_memo_body(core.db(), &read, "fr", LinkRendering::Mcp, true).unwrap();
        assert_eq!(read, format!("Plan *a* puis devis.pdf, voir Atelier.\n\nCroquis et {code}"));
    }

    #[test]
    fn embedded_extract_exports_as_quote_block_and_respects_privacy_and_retention() {
        let core = crate::core::Core::new(Db::open_in_memory().unwrap(), Default::default()).unwrap();
        meeting_row(&core, "m1", "Point budget Cygne");
        let db = core.db();
        db.upsert_speaker("m1", "Eux-1", Some("Marie")).unwrap();
        let s1 = db
            .insert_segment(&crate::db::NewSegment {
                meeting_id: "m1".into(),
                ts: "2026-03-12T10:02:00+01:00".into(),
                t0: Some(120.0),
                t1: Some(125.0),
                channel: "them".into(),
                speaker: "Eux-1".into(),
                text: "On valide le budget Q2.".into(),
                private: false,
                is_echo: false,
            })
            .unwrap();
        let s2 = db
            .insert_segment(&crate::db::NewSegment {
                meeting_id: "m1".into(),
                ts: "2026-03-12T10:02:06+01:00".into(),
                t0: Some(126.0),
                t1: Some(240.0),
                channel: "me".into(),
                speaker: "Moi".into(),
                text: "Parfait, je lance le devis.".into(),
                private: false,
                is_echo: false,
            })
            .unwrap();
        // An aside in the same time range must never leak into an extract or its export.
        db.insert_segment(&crate::db::NewSegment {
            meeting_id: "m1".into(),
            ts: "2026-03-12T10:02:03+01:00".into(),
            t0: Some(123.0),
            t1: Some(124.0),
            channel: "me".into(),
            speaker: "Moi".into(),
            text: "Aparté secret".into(),
            private: true,
            is_echo: false,
        })
        .unwrap();
        let ext = core.create_extract("m1", &[s1.id, s2.id], None, Some("Budget validé")).unwrap();
        assert_eq!(core.get_extract(ext.id).unwrap().unwrap().sentences.len(), 2);
        assert!(core.get_extract(99999).unwrap().is_none());

        let note = core
            .create_memo(crate::core::MemoInput {
                title: Some("Suivi Cygne".into()),
                body: Some(format!(
                    "Décision :\n\n![Budget validé](steno:extract/{})\n\nLien simple : [Budget](steno:extract/{})\n\nVoir ![x](steno:extract/{}) ici\n- ![x](steno:extract/{})",
                    ext.id, ext.id, ext.id, ext.id
                )),
                ..Default::default()
            })
            .unwrap();

        let fr = memo_markdown(db, note.id, "fr").unwrap();
        assert!(fr.contains("> Marie : On valide le budget Q2.\n> Moi : Parfait, je lance le devis.\n>\n> — *Point budget Cygne, 12 mars 2026, 10:02–10:04*"), "{fr}");
        assert!(fr.contains("Lien simple : Budget validé"), "{fr}");
        // Only an embed alone on its line becomes a quote block, as in the editor (#1203).
        assert!(fr.contains("Voir Budget validé ici\n- Budget validé"), "{fr}");
        assert_eq!(fr.matches("> Marie : On valide").count(), 1, "{fr}");
        assert!(!fr.contains("Aparté secret") && !fr.contains("steno:"), "{fr}");

        let en = memo_markdown(db, note.id, "en").unwrap();
        assert!(en.contains("> Marie: On valide le budget Q2.\n> Me: Parfait, je lance le devis.\n>\n> — *Point budget Cygne, 12 March 2026, 10:02–10:04*"), "{en}");

        // Second confidentiality wall: meeting marked confidential in SQL while the note stays public.
        db.with(|c| c.execute("UPDATE meetings SET confidential=1 WHERE id='m1'", [])).unwrap();
        let hidden = memo_markdown(db, note.id, "fr").unwrap();
        assert!(hidden.contains("Décision :\n\nBudget validé\n\n"), "{hidden}");
        assert!(!hidden.contains("On valide le budget Q2.") && !hidden.contains("Point budget Cygne"), "{hidden}");
        db.with(|c| c.execute("UPDATE meetings SET confidential=0 WHERE id='m1'", [])).unwrap();

        // Retention empties the transcript segments while keeping the extract row.
        db.with(|c| c.execute("DELETE FROM segments WHERE meeting_id='m1'", [])).unwrap();
        let emptied_fr = memo_markdown(db, note.id, "fr").unwrap();
        assert!(
            emptied_fr
                .contains("> *(ce passage n'est plus dans la transcription)*\n>\n> — *Point budget Cygne, 12 mars 2026, 10:02–10:04*"),
            "{emptied_fr}"
        );
        let emptied_en = memo_markdown(db, note.id, "en").unwrap();
        assert!(
            emptied_en
                .contains("> *(this passage is no longer in the transcript)*\n>\n> — *Point budget Cygne, 12 March 2026, 10:02–10:04*"),
            "{emptied_en}"
        );

        // Deleting the extract turns the embed into `<label> (supprimé)` / `(deleted)`.
        core.delete_extract(ext.id).unwrap();
        assert!(core.get_extract(ext.id).unwrap().is_none());
        let gone_fr = memo_markdown(db, note.id, "fr").unwrap();
        assert!(gone_fr.contains("Budget validé (supprimé)"), "{gone_fr}");
        let gone_en = memo_markdown(db, note.id, "en").unwrap();
        assert!(gone_en.contains("Budget validé (deleted)"), "{gone_en}");
    }

    fn seg(t0: f64, t1: f64, speaker: &str, text: &str) -> Segment {
        Segment {
            id: 0,
            meeting_id: "m".into(),
            seq: 0,
            ts: String::new(),
            t0: Some(t0),
            t1: Some(t1),
            channel: "them".into(),
            speaker: speaker.into(),
            text: text.into(),
            private: false,
            is_echo: false,
            request_id: None,
            original_text: None,
        }
    }

    #[test]
    fn sous_titres_srt_et_vtt() {
        let mut names = HashMap::new();
        names.insert("Eux-1".to_string(), "Marie".to_string());
        let mut aparte = seg(4.0, 5.0, "Moi", "secret");
        aparte.private = true;
        let segs = vec![seg(1.5, 3.25, "Eux-1", "Bonjour."), aparte, seg(3661.0, 3662.0, "Eux-2", "Oui.")];
        let srt = subtitles(&segs, &names, false, "fr");
        assert!(srt.starts_with("1\n00:00:01,500 --> 00:00:03,250\nMarie : Bonjour.\n"));
        assert!(srt.contains("2\n01:01:01,000 --> 01:01:02,000\nIntervenant 2 : Oui."));
        assert!(!srt.contains("secret"));
        let vtt = subtitles(&segs, &names, true, "fr");
        assert!(vtt.starts_with("WEBVTT\n\n00:00:01.500 --> 00:00:03.250\n<v Marie>Bonjour."));
    }

    /// WebVTT: `<`, `&`, `>` and `-->` in a sentence or a speaker's name do not cut the cue (#214).
    #[test]
    fn webvtt_escapes_cue_text_and_voice() {
        let mut names = HashMap::new();
        names.insert("Eux-1".to_string(), "R&D <x>\nbis".to_string());
        let segs = vec![seg(1.0, 2.0, "Eux-1", " a < b & c --> d\n\nsuite ")];
        let vtt = subtitles(&segs, &names, true, "fr");
        assert_eq!(vtt, "WEBVTT\n\n00:00:01.000 --> 00:00:02.000\n<v R&amp;D &lt;x&gt; bis>a &lt; b &amp; c → d suite\n\n");
        // SRT has no markup: the text is only put on one line.
        assert_eq!(subtitles(&segs, &names, false, "fr"), "1\n00:00:01,000 --> 00:00:02,000\nR&D <x> bis : a < b & c --> d suite\n\n");
    }

    /// The export adds the meeting's actions when the summary has no Actions section, not when it
    /// has one in another language (#230).
    #[test]
    fn actions_added_once_whatever_the_summary_language() {
        let db = Db::open_in_memory().unwrap();
        let meeting = |id: &str| crate::model::Meeting {
            id: id.into(),
            title: Some("Lenkungsausschuss".into()),
            title_source: Some("user".into()),
            started_at: "2026-11-23T09:30:00+01:00".into(),
            ended_at: None,
            status: "done".into(),
            confidential: false,
            agent_provider: None,
            agent_session_id: None,
            correlation: None,
            call_app: None,
            project_id: None,
        };
        let summaries = [
            (
                "de",
                "# Lenkungsausschuss\n\n## Maßnahmen — wer / was / bis wann <!-- Actions — who / what / due -->\n- **Lena** — Notiz schreiben — Freitag\n",
                0,
            ),
            ("fr", "# Comité\n\n## Actions — qui / quoi / échéance\n- **Lena** — Notiz schreiben — Freitag\n", 0),
            ("none", "# Comité\n\n## Décisions\n- Garder Postgres\n", 1),
        ];
        for (id, md, added) in summaries {
            db.insert_meeting(&meeting(id)).unwrap();
            db.save_report(id, md, None, None, false).unwrap();
            db.add_action(id, Some("Lena"), "Notiz schreiben", Some("Freitag")).unwrap();
            let out = meeting_markdown(&db, id, "fr").unwrap();
            assert_eq!(out.matches("\n## Actions\n").count(), added, "{id}: {out}");
            assert_eq!(out.matches("Notiz schreiben").count(), 1, "{id}: {out}");
        }
    }

    /// Exports follow the interface language: headings, reference status and speaker labels, as
    /// the interface shows them; a speaker's name stays as it is (#213).
    #[test]
    fn exports_follow_the_interface_language() {
        let db = Db::open_in_memory().unwrap();
        db.insert_meeting(&crate::model::Meeting {
            id: "m".into(),
            title: Some("Revue Nova".into()),
            title_source: Some("user".into()),
            started_at: "2026-11-23T09:30:00+01:00".into(),
            ended_at: None,
            status: "done".into(),
            confidential: false,
            agent_provider: None,
            agent_session_id: None,
            correlation: None,
            call_app: None,
            project_id: None,
        })
        .unwrap();
        for (t0, speaker, text) in [
            (1.0, "Moi", "On garde le verrou."),
            (6.0, "Eux-2", "Je relance le support."),
            (12.0, "Eux-1", "D'accord."),
            (18.0, "Salle", "Merci."),
        ] {
            let channel = if speaker == "Moi" { "me" } else { "them" };
            let s = crate::db::NewSegment {
                meeting_id: "m".into(),
                ts: "2026-11-23T09:30:01+01:00".into(),
                t0: Some(t0),
                t1: Some(t0 + 2.0),
                channel: channel.into(),
                speaker: speaker.into(),
                text: text.into(),
                private: false,
                is_echo: false,
            };
            db.insert_segment(&s).unwrap();
        }
        db.upsert_speaker("m", "Eux-1", Some("Lina")).unwrap();
        db.save_report("m", "# Revue Nova\n\n## Summary\nThe lock stays.\n", None, None, false).unwrap();
        db.add_action("m", Some("Eux-2"), "Relancer le support", None).unwrap();
        db.add_action("m", Some("Eux-1"), "Relire la note", None).unwrap();
        db.with(|c| {
            c.execute(
                "INSERT INTO report_refs (meeting_id, kind, ref, verified) VALUES ('m', 'ticket', 'NOVA-1', 1), ('m', 'ticket', 'NOVA-2', 0)",
                [],
            )
        })
        .unwrap();

        let md = meeting_export(&db, "m", "markdown", "en").unwrap();
        for expected in [
            "## References\n",
            "`NOVA-1`  (verified)",
            "`NOVA-2`  (assumed)",
            "**Speaker 2** — Relancer le support",
            "**Lina** — Relire la note",
            "## Transcript\n",
            "[00:01] Me: On garde le verrou.",
            "[00:06] Speaker 2: Je relance le support.",
            "[00:12] Lina: D'accord.",
            "[00:18] Room: Merci.",
        ] {
            assert!(md.contains(expected), "{expected:?} missing from {md}");
        }
        for french in ["Références", "vérifié", "supposé", "Intervenant", "Moi", "Salle", "## Transcription"] {
            assert!(!md.contains(french), "{french:?} in {md}");
        }
        let txt = meeting_export(&db, "m", "txt", "en").unwrap();
        assert!(txt.contains("[00:01] Me: On garde le verrou.\n[00:06] Speaker 2: Je relance le support."), "{txt}");
        let srt = meeting_export(&db, "m", "srt", "en").unwrap();
        assert!(
            srt.contains("\nMe: On garde le verrou.\n") && srt.contains("\nSpeaker 2: Je relance") && srt.contains("\nRoom: Merci."),
            "{srt}"
        );
        let vtt = meeting_export(&db, "m", "vtt", "en").unwrap();
        assert!(vtt.contains("<v Me>On garde") && vtt.contains("<v Speaker 2>Je relance") && vtt.contains("<v Lina>D'accord."), "{vtt}");

        // French stays as it was.
        let md = meeting_export(&db, "m", "markdown", "fr").unwrap();
        for expected in [
            "## Références\n",
            "(vérifié)",
            "(supposé)",
            "**Intervenant 2**",
            "## Transcription\n",
            "[00:01] Moi : On garde",
            "[00:18] Salle : Merci.",
        ] {
            assert!(md.contains(expected), "{expected:?} missing from {md}");
        }
        assert!(meeting_export(&db, "m", "srt", "fr").unwrap().contains("\nIntervenant 2 : Je relance"));
    }

    #[test]
    fn formats_connus() {
        for f in FORMATS {
            assert!(extension(f).is_ok());
        }
        assert!(extension("pdf").is_err());
    }
}
