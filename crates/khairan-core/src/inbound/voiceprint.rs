//! Voiceprints the sidecar sends with a diarization (`docs/contracts.md` §9, "Sidecar JSON
//! lines"): personal data, never logged, so what is dropped is dropped without a word about it.

use khairan_protocol::Voiceprint;

/// Most voiceprints kept from one message.
pub(crate) const MAX_VOICEPRINTS: usize = 100;
/// Most numbers in a vector (the models used give a few hundred).
pub(crate) const MAX_DIMENSIONS: usize = 1024;
/// Longest model name, in characters: a longer one is refused, as a cut name could make two
/// models look like one.
pub(crate) const MAX_MODEL_CHARS: usize = 60;
/// Longest speaker label, in characters.
pub(crate) const MAX_SPEAKER_CHARS: usize = 60;

/// The voiceprints within their bounds, in order, at most [`MAX_VOICEPRINTS`].
pub(crate) fn checked(voiceprints: Vec<Voiceprint>) -> Vec<Voiceprint> {
    voiceprints.into_iter().filter(within_bounds).take(MAX_VOICEPRINTS).collect()
}

fn within_bounds(v: &Voiceprint) -> bool {
    let name = |s: &str, max: usize| !s.is_empty() && s.chars().count() <= max && !s.chars().any(char::is_control);
    name(&v.speaker, MAX_SPEAKER_CHARS)
        && name(&v.model, MAX_MODEL_CHARS)
        && v.seconds.is_finite()
        && v.seconds > 0.0
        && (1..=MAX_DIMENSIONS).contains(&v.vector.len())
        && v.vector.iter().all(|x| x.is_finite())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn good() -> Voiceprint {
        Voiceprint { speaker: "S1".into(), model: "exemple-voix-1".into(), seconds: 12.0, vector: vec![0.6, 0.8] }
    }

    #[test]
    fn a_voiceprint_out_of_bounds_is_dropped_and_the_others_are_kept() {
        let bad = [
            Voiceprint { speaker: String::new(), ..good() },
            Voiceprint { speaker: "S".repeat(MAX_SPEAKER_CHARS + 1), ..good() },
            Voiceprint { speaker: "S1\n".into(), ..good() },
            Voiceprint { model: String::new(), ..good() },
            Voiceprint { model: "é".repeat(MAX_MODEL_CHARS + 1), ..good() },
            Voiceprint { model: "a\u{1b}b".into(), ..good() },
            Voiceprint { seconds: 0.0, ..good() },
            Voiceprint { seconds: -1.0, ..good() },
            Voiceprint { seconds: f64::NAN, ..good() },
            Voiceprint { seconds: f64::INFINITY, ..good() },
            Voiceprint { vector: vec![], ..good() },
            Voiceprint { vector: vec![0.6, f32::NAN], ..good() },
            Voiceprint { vector: vec![f32::INFINITY], ..good() },
            Voiceprint { vector: vec![0.1; MAX_DIMENSIONS + 1], ..good() },
        ];
        for one in bad {
            let shown = format!("{one:?}");
            assert_eq!(checked(vec![one, good()]), vec![good()], "{shown}");
        }
        let at_the_limits = Voiceprint { model: "é".repeat(MAX_MODEL_CHARS), vector: vec![0.1; MAX_DIMENSIONS], ..good() };
        assert_eq!(checked(vec![at_the_limits.clone()]), vec![at_the_limits]);
    }

    #[test]
    fn at_most_a_hundred_voiceprints_are_kept() {
        let many: Vec<_> = (1..=MAX_VOICEPRINTS + 5).map(|n| Voiceprint { speaker: format!("S{n}"), ..good() }).collect();
        let kept = checked(many.clone());
        assert_eq!(kept, many[..MAX_VOICEPRINTS]);
    }
}
