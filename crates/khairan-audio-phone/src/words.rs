//! Sentences out of the words an engine heard one after the other.

use crate::engine::Said;

/// Words, in seconds of the recording.
#[derive(Debug, Clone, PartialEq)]
pub struct Heard {
    pub t0: f64,
    pub t1: f64,
    pub text: String,
}

/// Longest sentence: past it, what is said is given as it is.
const LONGEST_S: f64 = 25.0;

#[derive(Debug, Default)]
pub(crate) struct Sentences {
    words: Vec<Heard>,
    /// Where a voice starts and stops: a sentence does not go over a silence. In order.
    voices: Vec<(f64, f64)>,
}

impl Sentences {
    pub(crate) fn voice(&mut self, t0: f64, t1: f64) {
        match self.voices.last_mut() {
            // The same voice, that never stopped.
            Some(last) if last.1 >= t0 => last.1 = t1,
            _ => self.voices.push((t0, t1)),
        }
    }

    pub(crate) fn hear(&mut self, words: Vec<Heard>) {
        self.words.extend(words.into_iter().filter(|w| w.t0.is_finite() && w.t1 >= w.t0));
    }

    /// The sentences that are whole, now that nothing more will be heard before `until`.
    pub(crate) fn whole(&mut self, until: f64) -> Vec<Said> {
        let mut found = vec![];
        let mut from = 0;
        for i in 0..self.words.len() {
            let next = self.words.get(i + 1);
            let over = ends_a_sentence(&self.words[i].text);
            let voice = self.voice_of(&self.words[i]);
            let silence = voice.is_some_and(|v| match next {
                Some(n) => self.voice_of(n).is_some_and(|w| w != v),
                None => self.voices[v].1 <= until,
            });
            let long = self.words[i].t1 - self.words[from].t0 >= LONGEST_S;
            if over || silence || long {
                found.extend(self.sentence(from, i + 1));
                from = i + 1;
            }
        }
        self.words.drain(..from);
        // A silence before what is left cuts nothing any more.
        let kept = self.words.first().map_or(until, |w| w.t0);
        self.voices.retain(|v| v.1 > kept);
        found
    }

    /// Whatever is left, at the end of the recording.
    pub(crate) fn rest(&mut self) -> Option<Said> {
        let said = (!self.words.is_empty()).then(|| self.sentence(0, self.words.len())).flatten();
        self.words.clear();
        said
    }

    /// The stretch of voice the middle of `word` is the nearest to. An engine shares a silence between the words around it.
    fn voice_of(&self, word: &Heard) -> Option<usize> {
        let middle = f64::midpoint(word.t0, word.t1);
        let away = |v: &(f64, f64)| (v.0 - middle).max(middle - v.1).max(0.0);
        let nearest = self.voices.iter().enumerate().min_by(|a, b| away(a.1).total_cmp(&away(b.1)));
        nearest.map(|(i, _)| i)
    }

    fn sentence(&self, from: usize, to: usize) -> Option<Said> {
        let words = &self.words[from..to];
        let (first, last) = (words.first()?, words.last()?);
        let text: String = words.iter().map(|w| w.text.as_str()).collect();
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let voice = |w: &Heard| self.voice_of(w).map_or((w.t0, w.t1), |v| self.voices[v]);
        let (t0, t1) = (first.t0.max(voice(first).0), last.t1.min(voice(last).1));
        let (t0, t1) = if t1 > t0 { (t0, t1) } else { (first.t0, last.t1) };
        text.chars().any(char::is_alphanumeric).then_some(Said { t0, t1, text })
    }
}

fn ends_a_sentence(word: &str) -> bool {
    let word = word.trim_end().trim_end_matches(['"', '»', '”', '\u{a0}', ' ']);
    let Some(before) = word.strip_suffix(['.', '?', '!', '…']) else { return false };
    // « M. Dupont », « J. »: a letter is no sentence.
    !(word.ends_with('.') && before.trim_start().chars().count() == 1 && before.trim_start().chars().all(char::is_uppercase))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Words of half a second, from `t0` on.
    fn words(mut t0: f64, text: &str) -> Vec<Heard> {
        text.split_inclusive(' ')
            .map(|w| {
                t0 += 0.5;
                Heard { t0: t0 - 0.5, t1: t0, text: w.into() }
            })
            .collect()
    }

    fn texts(said: &[Said]) -> Vec<&str> {
        said.iter().map(|s| s.text.as_str()).collect()
    }

    #[test]
    fn a_sentence_ends_with_its_punctuation() {
        let mut s = Sentences::default();
        s.hear(words(0.0, "Oui, à 14 h. Et M. Cygne ? Il "));
        let said = s.whole(5.0);
        assert_eq!(texts(&said), ["Oui, à 14 h.", "Et M. Cygne ?"]);
        assert_eq!((said[0].t0, said[0].t1, said[1].t0), (0.0, 2.0, 2.0));
        assert!(s.whole(6.0).is_empty(), "still being said");
        s.hear(words(4.0, "arrive."));
        assert_eq!(texts(&s.whole(6.0)), ["Il arrive."]);
        assert_eq!(s.rest(), None);
    }

    #[test]
    fn a_silence_ends_it_too_and_is_in_none() {
        let mut s = Sentences::default();
        // The engine shares the silence from 1 to 3 between the two words around it.
        s.hear(vec![Heard { t0: 0.0, t1: 2.0, text: "Bonjour".into() }, Heard { t0: 2.0, t1: 4.0, text: " à tous".into() }]);
        s.voice(0.4, 1.0);
        s.voice(3.0, 3.8);
        let said = s.whole(4.0);
        assert_eq!(said, [Said { t0: 0.4, t1: 1.0, text: "Bonjour".into() }, Said { t0: 3.0, t1: 3.8, text: "à tous".into() }]);
    }

    #[test]
    fn what_never_ends_is_given_as_it_is() {
        let mut s = Sentences::default();
        s.hear(words(0.0, &"encore ".repeat(60)));
        assert_eq!(s.whole(30.0).len(), 1);
        assert_eq!(s.rest().map(|r| (r.t0, r.t1)), Some((25.0, 30.0)));
    }

    #[test]
    fn a_dot_alone_is_no_sentence() {
        let mut s = Sentences::default();
        s.hear(words(0.0, "... Bien."));
        assert_eq!(texts(&s.whole(1.0)), ["Bien."]);
    }
}
