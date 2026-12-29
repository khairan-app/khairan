//! What a computer of the user says it listens to, and the meetings a phone asks after (`device_sync::listening`,
//! `docs/contracts.md` §10, What a computer listens to).

use super::super::links::valid_uid;
use super::super::text::fitted_line;
use super::MAX_TITLE_CHARS;
use crate::device_sync::listening::{Listened, Listening};
use crate::share::MAX_NAME;
use std::collections::BTreeSet;

/// Most meetings a phone asks after.
pub(crate) const MAX_ABOUT: usize = 200;
/// The longest a meeting may have lasted: a month.
const MAX_SECONDS: u32 = 30 * 24 * 3_600;

/// The meetings a phone asks after, by name.
pub(crate) fn about(asked: Vec<String>) -> BTreeSet<String> {
    asked.into_iter().filter(|uid| valid_uid(uid)).take(MAX_ABOUT).collect()
}

/// What a computer says, without what is not what it says. A meeting with no name could not be asked about, nor known again.
pub(crate) fn listening(said: Listening) -> Listening {
    let meeting = said.meeting.filter(|m| valid_uid(&m.uid)).map(|m| Listened {
        title: fitted_line(&m.title, MAX_TITLE_CHARS).unwrap_or_default(),
        project: m.project.filter(|uid| valid_uid(uid)),
        app: m.app.and_then(|app| fitted_line(&app, MAX_NAME)),
        seconds: m.seconds.min(MAX_SECONDS),
        ..m
    });
    Listening { meeting, gone: about(said.gone).into_iter().collect() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn uid(n: usize) -> String {
        format!("0b9d7c1a-52e6-4a0c-9f2b-{n:012}")
    }

    fn said() -> Listening {
        let meeting = Listened {
            uid: uid(1),
            title: "Point client Hublot".into(),
            project: Some(uid(2)),
            app: Some("teams".into()),
            seconds: 724,
            paused: true,
        };
        Listening { meeting: Some(meeting), gone: vec![uid(3)] }
    }

    #[test]
    fn what_a_computer_says_is_kept_whole() {
        assert!(listening(said()) == said());
        assert!(listening(Listening::default()) == Listening::default());
        let mut long = said();
        let meeting = long.meeting.as_mut().unwrap();
        (meeting.title, meeting.app) = ("é".repeat(MAX_TITLE_CHARS), Some("é".repeat(MAX_NAME)));
        long.gone = (0..MAX_ABOUT).map(uid).collect();
        assert!(listening(long.clone()) == long);
    }

    #[test]
    fn what_is_not_what_it_says_is_cut_or_left_out() {
        let mut odd = said();
        let meeting = odd.meeting.as_mut().unwrap();
        meeting.title = "Point\nclient ".repeat(MAX_TITLE_CHARS);
        (meeting.project, meeting.app, meeting.seconds) = (Some("../projet".into()), Some(" \n".into()), u32::MAX);
        odd.gone = (0..=MAX_ABOUT).map(uid).chain(["3".into(), String::new()]).collect();
        let kept = listening(odd);
        assert_eq!(kept.gone.len(), MAX_ABOUT);
        let kept = kept.meeting.unwrap();
        assert!(kept.title.starts_with("Point client Point") && kept.title.chars().count() == MAX_TITLE_CHARS);
        assert_eq!((kept.project, kept.app, kept.seconds, kept.paused), (None, None, MAX_SECONDS, true));
        let nameless = Listened { uid: "12".into(), ..said().meeting.unwrap() };
        assert!(listening(Listening { meeting: Some(nameless), ..said() }) == Listening { meeting: None, ..said() });
    }

    #[test]
    fn a_phone_asks_after_names_alone() {
        let asked = vec![uid(1), "12".into(), uid(1), "steno:meeting/12".into(), uid(2)];
        assert_eq!(about(asked), BTreeSet::from([uid(1), uid(2)]));
        assert_eq!(about((0..500).map(uid).collect()).len(), MAX_ABOUT);
    }
}
