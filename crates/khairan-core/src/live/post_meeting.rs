//! After the meeting: speaker assignment, diarization and retranscription.

use super::*;
use crate::model::Speaker;
use crate::time_limit::within;
use khairan_protocol::Voiceprint;
use tokio_util::sync::CancellationToken;

/// The number of an `Eux-N` label.
fn number(label: &str) -> Option<u32> {
    label.strip_prefix("Eux-")?.parse().ok()
}

/// Gives the voices of the diarization the labels the sentences of `channel` already have, so that
/// names stay with their voices: each voice takes the `Eux-N` found most often on its sentences.
/// A voice tied to none is numbered after the highest `Eux-N` of the meeting.
///
/// `resumed` is the highest number given before the meeting was resumed. After a resume, one voice
/// may have a label in each part: a label the user named comes first, then the one of the earlier
/// part, then the number of sentences; two labels that both have a name are never merged.
pub(super) fn reconcile_with_live(
    segments: &[Segment],
    speakers: &[Speaker],
    assigned: &[(i64, String)],
    channel: &str,
    resumed: Option<u32>,
) -> Vec<(i64, String)> {
    let live: HashMap<i64, &str> =
        segments.iter().filter(|s| s.channel == channel && number(&s.speaker).is_some()).map(|s| (s.id, s.speaker.as_str())).collect();
    // A name followed by « ? » is only a summary's proposal.
    let named: HashSet<&str> = match resumed {
        Some(_) => {
            speakers.iter().filter(|s| s.display_name.as_deref().is_some_and(|n| !n.ends_with(" ?"))).map(|s| s.label.as_str()).collect()
        }
        None => HashSet::new(),
    };
    let rank = |label: &str| (named.contains(label), resumed.is_some_and(|last| number(label).is_some_and(|n| n <= last)));
    // Votes: diarized voice → (label it already has → number of sentences).
    let mut votes: HashMap<&str, HashMap<&str, usize>> = HashMap::new();
    for (id, off) in assigned {
        if let Some(l) = live.get(id) {
            *votes.entry(off.as_str()).or_default().entry(l).or_default() += 1;
        }
    }
    // Greedy: the best labels and largest overlaps first, one label per voice.
    let mut pairs: Vec<(&str, &str, usize)> = votes.iter().flat_map(|(o, m)| m.iter().map(move |(l, n)| (*o, *l, *n))).collect();
    pairs.sort_by(|a, b| rank(b.1).cmp(&rank(a.1)).then(b.2.cmp(&a.2)).then(a.0.cmp(b.0)).then(a.1.cmp(b.1)));
    let mut map: HashMap<&str, String> = HashMap::new();
    let mut used: HashSet<&str> = HashSet::new();
    for (o, l, _) in pairs {
        if !map.contains_key(o) && !used.contains(l) {
            map.insert(o, l.to_string());
            used.insert(l);
        }
    }
    let labels = segments.iter().map(|s| s.speaker.as_str()).chain(speakers.iter().map(|s| s.label.as_str()));
    let mut next = labels.filter_map(number).max().unwrap_or(0) + 1;
    let mut out = Vec::with_capacity(assigned.len());
    for (id, off) in assigned {
        let label = map.entry(off.as_str()).or_insert_with(|| {
            let l = format!("Eux-{next}");
            next += 1;
            l
        });
        let label = match live.get(id) {
            Some(own) if named.contains(own) && named.contains(label.as_str()) => own.to_string(),
            _ => label.clone(),
        };
        out.push((*id, label));
    }
    out
}

/// File of a meeting's audio folder keeping the highest `Eux-N` given before its first resume.
const BEFORE_RESUME: &str = "speakers-before-resume";

pub(super) fn mark_resumed(dir: &std::path::Path, highest: u32) {
    let path = dir.join(BEFORE_RESUME);
    if highest > 0
        && !path.exists()
        && let Err(e) = std::fs::write(path, highest.to_string())
    {
        tracing::warn!("speakers of the first part not noted: {e}");
    }
}

fn resumed_after(dir: &std::path::Path) -> Option<u32> {
    std::fs::read_to_string(dir.join(BEFORE_RESUME)).ok()?.trim().parse().ok()
}

/// The voice heard the longest between `a` and `b` seconds, if any.
pub(crate) fn voice_at(a: f64, b: f64, turns: &[Turn]) -> Option<&str> {
    turns
        .iter()
        .map(|t| (t, (b.min(t.t1) - a.max(t.t0)).max(0.0)))
        .filter(|(_, o)| *o > 0.0)
        .max_by(|x, y| x.1.partial_cmp(&y.1).unwrap_or(std::cmp::Ordering::Equal))
        .map(|(t, _)| t.speaker.as_str())
}

fn turn_of<'a>(s: &Segment, turns: &'a [Turn]) -> Option<&'a str> {
    voice_at(s.t0.unwrap_or(0.0), s.t1.unwrap_or(0.0), turns)
}

/// Assigns each segment of `channel` to a diarization turn: `them` for a call, `me` for an
/// in-person meeting (asides excluded).
pub(super) fn assign_speakers_on(segments: &[Segment], turns: &[Turn], channel: &str) -> Vec<(i64, String)> {
    let mut labels: HashMap<String, String> = HashMap::new();
    let mut out = vec![];
    for s in segments.iter().filter(|s| s.channel == channel && !s.private) {
        let (a, b) = (s.t0.unwrap_or(0.0), s.t1.unwrap_or(0.0));
        if let Some(voice) = voice_at(a, b, turns) {
            let n = labels.len() + 1;
            let label = labels.entry(voice.to_string()).or_insert_with(|| format!("Eux-{n}")).clone();
            out.push((s.id, label));
        }
    }
    out
}

/// The sidecar left in the middle of what it was asked: it died, or Khairan is ending.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SidecarGone;

impl std::fmt::Display for SidecarGone {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("le sidecar audio s'est arrêté")
    }
}

impl std::error::Error for SidecarGone {}

/// Diarisation hors ligne du canal `them` (via le sidecar), puis renommage des segments.
/// Fichier audio à diariser : le son de l'appel, ou le micro pour une réunion en présentiel.
pub(super) fn diarize_file(m: &Meeting) -> &'static str {
    if m.in_person() { "me.wav" } else { "them.wav" }
}

/// Phrases à retranscrire : tout sauf les échos, chacune dans le fichier de son canal.
/// A sentence corrected by hand is left out: the user's text stays.
pub(super) fn retranscribe_items(segs: &[Segment], has_me: bool, has_them: bool) -> Vec<RetranscribeItem> {
    segs.iter()
        .filter(|s| !s.is_echo && s.original_text.is_none())
        .filter_map(|s| {
            let (t0, t1) = (s.t0?, s.t1?);
            let file = match s.channel.as_str() {
                "me" if has_me => "me.wav",
                "them" if has_them => "them.wav",
                _ => return None,
            };
            (t1 > t0).then(|| RetranscribeItem { id: s.id, file: file.into(), t0, t1 })
        })
        .collect()
}

/// Retranscription de fin de réunion (langue imposée, modèle plus précis que le direct).
/// Renvoie le nombre de phrases réécrites ; `Ok(0)` si désactivée ou sans audio.
pub(crate) async fn retranscribe(inner: &Inner, meeting_id: &str, superseded: &CancellationToken) -> Result<usize> {
    let Some(language) = inner.settings().final_language() else {
        return Ok(0);
    };
    // The project's language wins over the settings' (retranscription stays off when disabled).
    let language = match inner.db.get_meeting(meeting_id)? {
        Some(m) => crate::report::meeting_language(inner, &m)?.unwrap_or(language),
        None => language,
    };
    let Some(dir) = crate::paths::meeting_subdir(&crate::paths::cache_dir(), meeting_id) else { return Ok(0) };
    let segs = inner.db.segments(meeting_id, true, false)?;
    let mut items =
        retranscribe_items(&segs, recording::has_readable_wav(&dir.join("me.wav")), recording::has_readable_wav(&dir.join("them.wav")));
    let from = recording::recorded_from(&dir);
    items.retain(|i| i.t0 >= from);
    if items.is_empty() {
        return Ok(0);
    }
    let (tx, rx) = oneshot::channel();
    if !inner.send_live(LiveCmd::Retranscribe { meeting_id: meeting_id.into(), language, items, reply: tx }) {
        bail!("session en direct indisponible");
    }
    let Some(done) = within(Duration::from_secs(3600), rx).await else {
        bail!("retranscription : délai dépassé");
    };
    let done = done.context("retranscription interrompue")??;
    if superseded.is_cancelled() {
        return Ok(0);
    }
    let mut n = 0;
    for it in done {
        let Some(old) = segs.iter().find(|s| s.id == it.id) else { continue };
        let text = it.text.trim();
        if text.is_empty() || text == old.text.trim() {
            continue;
        }
        // A sentence corrected by hand meanwhile keeps the user's text.
        if !inner.db.set_segment_text(it.id, text)? {
            continue;
        }
        let mut seg = old.clone();
        seg.text = text.to_string();
        inner.emit(CoreEvent::Segment(seg));
        n += 1;
    }
    Ok(n)
}

pub(crate) async fn diarize(inner: &Inner, meeting_id: &str, superseded: &CancellationToken) -> Result<()> {
    let meeting = inner.db.get_meeting(meeting_id)?.context("réunion introuvable")?;
    let wav = crate::paths::meeting_subdir(&crate::paths::cache_dir(), meeting_id).map(|d| d.join(diarize_file(&meeting)));
    // A phone's recorder reads what follows the header, whatever it says.
    let readable = if inner.recorder.is_some() { recording::has_sound } else { recording::has_readable_wav };
    if !wav.as_deref().is_some_and(readable) {
        bail!("pas d'audio conservé pour cette réunion");
    }
    let (tx, rx) = oneshot::channel();
    if !inner.send_live(LiveCmd::Diarize { meeting_id: meeting_id.into(), reply: tx }) {
        bail!("session en direct indisponible");
    }
    let Some(turns) = within(Duration::from_secs(900), rx).await else {
        bail!("diarisation : délai dépassé");
    };
    let (turns, voiceprints) = turns.context("diarisation interrompue")??;
    if superseded.is_cancelled() {
        return Ok(());
    }
    label_speakers(inner, &meeting, &turns, voiceprints)
}

/// Writes the speakers the diarization told apart on the meeting's sentences.
/// Their voiceprints then wait for a name under those labels (D-027).
pub(super) fn label_speakers(inner: &Inner, meeting: &Meeting, turns: &[Turn], voiceprints: Vec<Voiceprint>) -> Result<()> {
    let meeting_id = meeting.id.as_str();
    let channel = if meeting.in_person() { "me" } else { "them" };
    let segs = inner.db.segments(meeting_id, true, true)?;
    let dir = crate::paths::meeting_subdir(&crate::paths::cache_dir(), meeting_id).context("identifiant de réunion invalide")?;
    // Resumed after its recording was deleted: what comes before has no sound and keeps its labels.
    let from = recording::recorded_from(&dir);
    let (heard, silent): (Vec<Segment>, Vec<Segment>) = segs.iter().cloned().partition(|s| s.t0.unwrap_or(0.0) >= from);
    // The voice the diarization gave each sentence.
    let said: Vec<(i64, &str)> =
        heard.iter().filter(|s| s.channel == channel && !s.private).filter_map(|s| Some((s.id, turn_of(s, turns)?))).collect();
    let turns = assign_speakers_on(&heard, turns, channel);
    let assigned = reconcile_with_live(&segs, &inner.db.speakers(meeting_id)?, &turns, channel, resumed_after(&dir));
    let distinct: HashSet<&String> = assigned.iter().map(|(_, l)| l).collect();
    // The voices known from before count too: a single new one still gets its number.
    let earlier = silent.iter().filter(|s| s.channel == channel && number(&s.speaker).is_some()).map(|s| &s.speaker);
    // One voice only: the sentences keep their labels (« Eux »).
    let told_apart = !distinct.is_empty() && distinct.iter().copied().chain(earlier).collect::<HashSet<_>>().len() >= 2;
    if told_apart {
        for (id, label) in &assigned {
            inner.db.set_segment_speaker(*id, label)?;
        }
        for l in distinct {
            inner.db.upsert_speaker(meeting_id, l, None)?;
        }
    }
    let label_of: HashMap<i64, &str> = match told_apart {
        true => assigned.iter().map(|(id, l)| (*id, l.as_str())).collect(),
        false => segs.iter().map(|s| (s.id, s.speaker.as_str())).collect(),
    };
    let said: Vec<(&str, &str)> = said.iter().filter_map(|(id, voice)| Some((*voice, *label_of.get(id)?))).collect();
    inner.keep_voiceprints(meeting_id, crate::voices::by_label(&said, voiceprints));
    Ok(())
}
