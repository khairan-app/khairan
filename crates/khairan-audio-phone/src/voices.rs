//! Who speaks. The voice of each sentence is measured as it is written, and the sentences of a meeting are gathered by
//! voice at its end: a phone has neither the time nor the memory to go through the whole recording again.
//!
//! What was measured is kept next to the recording, and goes with it.

use anyhow::Result;
use khairan_protocol::Turn;
use serde::{Deserialize, Serialize};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;

const FILE: &str = "voices.jsonl";

/// Two groups of sentences closer than this are one voice.
const SAME: f32 = 0.45;
/// Shorter, a sentence says too little of a voice to make a group: it goes to the nearest one.
const SURE_S: f64 = 1.5;
/// A voice heard for less than this in all is taken for the nearest one, when it is at all like it.
const HARDLY_HEARD_S: f64 = 4.0;
const LIKE: f32 = 0.3;
/// Most sentences compared with one another. The others go to the nearest group.
const MOST: usize = 3_000;

/// A sentence, and its voice as a vector of length 1; empty when it could not be measured.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Spoken {
    pub t0: f64,
    pub t1: f64,
    pub voice: Vec<f32>,
}

impl Spoken {
    fn seconds(&self) -> f64 {
        self.t1 - self.t0
    }
}

pub(crate) fn note(dir: &Path, spoken: &Spoken) -> Result<()> {
    // A line cut by the end of the app spoils only itself.
    let line = format!("\n{}\n", serde_json::to_string(spoken)?);
    Ok(OpenOptions::new().create(true).append(true).open(dir.join(FILE))?.write_all(line.as_bytes())?)
}

/// The sentences of the recording kept in `dir`. One written twice, by an app that was stopped in between, is there once.
pub(crate) fn noted(dir: &Path) -> Vec<Spoken> {
    let text = std::fs::read(dir.join(FILE)).unwrap_or_default();
    let mut all: Vec<Spoken> = vec![];
    for spoken in String::from_utf8_lossy(&text).lines().filter_map(|l| serde_json::from_str::<Spoken>(l).ok()) {
        while all.last().is_some_and(|last| last.t1 > spoken.t0 + 0.05) {
            all.pop();
        }
        all.push(spoken);
    }
    all
}

/// Brings `voice` to length 1.
pub(crate) fn measured(mut voice: Vec<f32>) -> Vec<f32> {
    let length = voice.iter().map(|x| x * x).sum::<f32>().sqrt();
    if !length.is_normal() {
        return vec![];
    }
    voice.iter_mut().for_each(|x| *x /= length);
    voice
}

fn like(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

struct Group {
    /// The sum of its voices, by the time each speaks.
    sum: Vec<f32>,
    seconds: f64,
}

impl Group {
    fn of(sentences: &[Spoken], members: &[usize]) -> Group {
        let mut group = Group { sum: vec![], seconds: 0.0 };
        for spoken in members.iter().map(|i| &sentences[*i]) {
            group.sum.resize(spoken.voice.len(), 0.0);
            #[expect(clippy::cast_possible_truncation, reason = "the seconds of a sentence")]
            group.sum.iter_mut().zip(&spoken.voice).for_each(|(s, x)| *s += x * spoken.seconds() as f32);
            group.seconds += spoken.seconds();
        }
        group.sum = measured(group.sum);
        group
    }
}

/// Who says each sentence, `None` where nobody can tell. The voices are numbered in the order they are first heard.
fn tell_apart(sentences: &[Spoken]) -> Vec<Option<usize>> {
    let dim = sentences.iter().map(|s| s.voice.len()).max().unwrap_or(0);
    let heard: Vec<usize> = (0..sentences.len()).filter(|i| dim > 0 && sentences[*i].voice.len() == dim).collect();
    let mut sure: Vec<usize> = heard.iter().copied().filter(|i| sentences[*i].seconds() >= SURE_S).collect();
    if sure.is_empty() {
        sure.clone_from(&heard);
    }
    let step = sure.len().div_ceil(MOST).max(1);
    let compared: Vec<usize> = sure.into_iter().step_by(step).collect();
    let mut groups: Vec<Group> = gathered(sentences, &compared).iter().map(|m| Group::of(sentences, m)).collect();
    // The one heard longest is somebody, however short.
    groups.sort_by(|a, b| b.seconds.total_cmp(&a.seconds));
    let mut kept: Vec<Group> = vec![];
    for group in groups {
        let known = nearest(&kept, &group.sum).is_some_and(|(_, how)| how >= LIKE);
        if group.seconds >= HARDLY_HEARD_S || !known {
            kept.push(group);
        }
    }
    let mut order: Vec<usize> = vec![];
    let mut who = vec![None; sentences.len()];
    for i in heard {
        let Some((group, _)) = nearest(&kept, &sentences[i].voice) else { continue };
        let number = order.iter().position(|g| *g == group).unwrap_or_else(|| {
            order.push(group);
            order.len() - 1
        });
        who[i] = Some(number);
    }
    who
}

fn nearest(groups: &[Group], voice: &[f32]) -> Option<(usize, f32)> {
    groups.iter().enumerate().map(|(i, g)| (i, like(&g.sum, voice))).max_by(|a, b| a.1.total_cmp(&b.1))
}

/// The sentences `among` gathered by likeness: two groups are one as long as their sentences are, on average, alike
/// ([`SAME`]). Always the two nearest first, found by following each group to its nearest one.
fn gathered(sentences: &[Spoken], among: &[usize]) -> Vec<Vec<usize>> {
    let n = among.len();
    let mut alike = vec![f32::MIN; n * n];
    for i in 0..n {
        for j in 0..i {
            let how = like(&sentences[among[i]].voice, &sentences[among[j]].voice);
            alike[i * n + j] = how;
            alike[j * n + i] = how;
        }
    }
    let mut groups: Vec<Option<Vec<usize>>> = among.iter().map(|i| Some(vec![*i])).collect();
    let mut chain: Vec<usize> = vec![];
    let mut closed = vec![];
    while let Some(last) = chain.last().copied().or_else(|| groups.iter().position(Option::is_some)) {
        if chain.is_empty() {
            chain.push(last);
        }
        let before = chain.len().checked_sub(2).map(|i| chain[i]);
        let row = &alike[last * n..(last + 1) * n];
        let near = (0..n).filter(|i| *i != last && groups[*i].is_some()).max_by(|a, b| {
            // The one it comes from wins a tie: the chain ends.
            row[*a].total_cmp(&row[*b]).then_with(|| (Some(*a) == before).cmp(&(Some(*b) == before)))
        });
        match near {
            Some(near) if row[near] >= SAME => {
                if Some(near) != before {
                    chain.push(near);
                    continue;
                }
                chain.truncate(chain.len() - 2);
                let (Some(a), Some(b)) = (groups[near].take(), groups[last].take()) else { break };
                #[expect(clippy::cast_precision_loss, reason = "a few thousand sentences")]
                let (x, y) = (a.len() as f32, b.len() as f32);
                for i in 0..n {
                    let how = (alike[near * n + i] * x + alike[last * n + i] * y) / (x + y);
                    alike[near * n + i] = how;
                    alike[i * n + near] = how;
                }
                groups[near] = Some([a, b].concat());
            }
            // Nothing is like it any more, and nothing will be: a group only gets further from the others.
            _ => {
                chain.pop();
                closed.extend(groups[last].take());
            }
        }
    }
    closed
}

/// The turns of the meeting whose sentences are `sentences`.
pub(crate) fn turns(sentences: &[Spoken]) -> Vec<Turn> {
    let who = tell_apart(sentences);
    let said = sentences.iter().zip(who);
    said.filter_map(|(s, who)| Some(Turn { speaker: format!("S{}", who? + 1), t0: s.t0, t1: s.t1 })).collect()
}

/// The same, or why there is none: a sentence was written, and the voice of none is known.
pub(crate) fn told(sentences: &[Spoken]) -> Result<Vec<Turn>> {
    anyhow::ensure!(sentences.is_empty() || sentences.iter().any(|s| !s.voice.is_empty()), "no voice was measured");
    Ok(turns(sentences))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sentences_without_a_voice_are_no_one_and_it_is_said() {
        let silent = Spoken { t0: 0.0, t1: 2.0, voice: vec![] };
        assert!(told(std::slice::from_ref(&silent)).is_err());
        assert_eq!(told(&[silent, spoken(4.0, 2.0, 0, 0)]).unwrap().len(), 1);
        assert!(told(&[]).unwrap().is_empty());
    }

    /// A voice near the axis `who`, more or less by `n`.
    fn spoken(at: f64, seconds: f64, who: usize, n: usize) -> Spoken {
        let mut voice = vec![0.0; 12];
        voice[who] = 1.0;
        voice[6 + n % 6] = 0.6;
        Spoken { t0: at, t1: at + seconds, voice: measured(voice) }
    }

    fn who(sentences: &[Spoken]) -> Vec<Option<usize>> {
        tell_apart(sentences)
    }

    #[test]
    fn each_voice_is_found_again_and_named_in_the_order_it_is_heard() {
        let all: Vec<Spoken> = (0..400).map(|n| spoken(n as f64 * 5.0, 3.0, [2, 0, 2, 1][n % 4], n)).collect();
        let found = who(&all);
        assert!(found.chunks(4).all(|c| c == [Some(0), Some(1), Some(0), Some(2)]), "{found:?}");
        assert_eq!(turns(&all)[1], Turn { speaker: "S2".into(), t0: 5.0, t1: 8.0 });
    }

    #[test]
    fn a_word_goes_to_the_nearest_voice_and_makes_no_new_one() {
        let mut all: Vec<Spoken> = (0..20).map(|n| spoken(n as f64 * 5.0, 3.0, n % 2, n)).collect();
        // Half one voice, half nothing known.
        let mut short = spoken(200.0, 0.6, 1, 3);
        short.voice[5] = 1.4;
        short.voice = measured(short.voice);
        all.push(short);
        all.push(Spoken { t0: 210.0, t1: 212.0, voice: vec![] });
        assert_eq!(who(&all)[19..], [Some(1), Some(1), None]);
    }

    #[test]
    fn one_person_alone_is_one_voice() {
        assert_eq!(who(&(0..9).map(|n| spoken(n as f64, 0.8, 1, n)).collect::<Vec<_>>()), vec![Some(0); 9]);
        assert!(turns(&[]).is_empty());
    }

    #[test]
    fn what_is_written_again_after_a_stop_is_there_once() {
        let dir = tempfile::tempdir().unwrap();
        assert!(noted(dir.path()).is_empty());
        for s in [spoken(0.0, 2.0, 0, 0), spoken(3.0, 2.0, 1, 1), spoken(6.0, 2.0, 0, 2)] {
            note(dir.path(), &s).unwrap();
        }
        // Cut in the middle of a line, then taken up from the second sentence.
        OpenOptions::new().append(true).open(dir.path().join(FILE)).unwrap().write_all(b"{\"t0\":9.0,\"t1\"").unwrap();
        note(dir.path(), &spoken(3.1, 1.9, 1, 1)).unwrap();
        assert_eq!(noted(dir.path()).iter().map(|s| s.t0).collect::<Vec<_>>(), [0.0, 3.1]);
    }
}
