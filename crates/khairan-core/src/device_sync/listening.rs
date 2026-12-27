//! What a computer says of the meeting it listens to, to a phone where the user has Khairan open: that it does, which one, and
//! since when. Nothing of what is said in it leaves: a question the user puts about it from the phone ([`questions`]) is
//! answered from what the computer has.
//!
//! The phone follows it on a connection of its own ([`direct`]), where the computer answers as soon as something changes.
//!
//! [`questions`]: super::questions
//! [`direct`]: super::direct

use super::stamp::DeviceId;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::Duration;

/// What a computer that says it says it knows, in its `hello`.
pub(crate) const KNOWN: &str = "listening";

/// What a computer listens to.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Listening {
    /// `None`: nothing, or something confidential.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub meeting: Option<Listened>,
    /// Of the meetings the phone keeps questions about, those that will not come to it: confidential, deleted, in the trash,
    /// or over with nothing in them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub gone: Vec<String>,
}

/// A meeting that a computer listens to.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Listened {
    /// Its name in the group: it comes to the phone under that one, once it is over.
    pub uid: String,
    pub title: String,
    /// The project it is in, as the group names it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    /// The app of the call.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app: Option<String>,
    /// How long ago it started, pauses included. An hour of the computer would be read by the clock of the phone.
    pub seconds: u32,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub paused: bool,
}

/// What was said so far on a connection that follows a computer.
#[derive(Default)]
pub(crate) struct Told {
    /// Its number among the [`Followers`], 0 before it follows.
    pub number: u64,
    pub last: Option<Listening>,
}

/// The devices that follow this computer, each on one connection: the last it opened. This computer does not see a phone
/// that leaves, and there is room for a few connections only.
#[derive(Default)]
pub(crate) struct Followers {
    last: Mutex<Last>,
    /// Told each time a connection is not the last one of its device any more.
    changed: Condvar,
}

#[derive(Default)]
struct Last {
    /// The number of the last connection of all.
    given: u64,
    of: BTreeMap<DeviceId, u64>,
}

impl Followers {
    fn last(&self) -> MutexGuard<'_, Last> {
        self.last.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// `from` follows on a new connection, whose number is returned: the one it had is over.
    pub(crate) fn follows(&self, from: DeviceId) -> u64 {
        let mut last = self.last();
        last.given += 1;
        let number = last.given;
        last.of.insert(from, number);
        drop(last);
        self.changed.notify_all();
        number
    }

    /// Waits for `at_most`, as long as the connection `number` is the last one of `from`. Whether it still is.
    pub(crate) fn stays(&self, from: DeviceId, number: u64, at_most: Duration) -> bool {
        let is_last = |last: &mut Last| last.of.get(&from) == Some(&number);
        let (mut last, _) = self.changed.wait_timeout_while(self.last(), at_most, is_last).unwrap_or_else(|e| e.into_inner());
        is_last(&mut last)
    }

    /// Only the devices of `group` follow.
    pub(crate) fn keep(&self, group: &BTreeSet<DeviceId>) {
        self.last().of.retain(|id, _| group.contains(id));
        self.changed.notify_all();
    }

    /// Every connection is over: they are about to close.
    pub(crate) fn send_away(&self) {
        self.keep(&BTreeSet::new());
    }
}

impl Listening {
    /// Whether the phone, that was told `last`, is to hear this at once. The time that goes by is no news.
    pub(crate) fn is_news(&self, last: &Listening) -> bool {
        let still = |l: &Listening| l.meeting.clone().map(|m| Listened { seconds: 0, ..m });
        still(self) != still(last) || self.gone.iter().any(|uid| !last.gone.contains(uid))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;
    use std::time::Instant;

    const LONG: Duration = Duration::from_secs(30);

    #[test]
    fn a_device_follows_on_the_last_connection_it_opened() {
        let (all, phone, other) = (&Followers::default(), DeviceId::parse("0a1b2c3d").unwrap(), DeviceId::parse("4e5f6a7b").unwrap());
        let (first, elsewhere) = (all.follows(phone), all.follows(other));
        let start = Instant::now();
        assert!(all.stays(phone, first, Duration::from_millis(20)));
        assert!(start.elapsed() >= Duration::from_millis(20));
        thread::scope(|s| {
            let waiting = s.spawn(move || all.stays(phone, first, LONG));
            let second = all.follows(phone);
            assert!(!waiting.join().unwrap());
            assert!(all.stays(phone, second, Duration::ZERO) && all.stays(other, elsewhere, Duration::ZERO));

            let waiting = s.spawn(move || all.stays(phone, second, LONG));
            all.keep(&BTreeSet::from([other]));
            assert!(!waiting.join().unwrap());
            assert!(all.stays(other, elsewhere, Duration::ZERO));

            let waiting = s.spawn(move || all.stays(other, elsewhere, LONG));
            all.send_away();
            assert!(!waiting.join().unwrap());
        });
        // One that comes back is not taken for one that was sent away.
        let third = all.follows(phone);
        assert!(all.stays(phone, third, Duration::ZERO) && !all.stays(phone, first, Duration::ZERO));
        assert!(start.elapsed() < LONG);
    }

    fn listening(change: impl FnOnce(&mut Listened)) -> Listening {
        let mut meeting = Listened { uid: "m".into(), title: "Point client Hublot".into(), seconds: 60, ..Listened::default() };
        change(&mut meeting);
        Listening { meeting: Some(meeting), gone: vec!["old".into()] }
    }

    #[test]
    fn only_what_changes_is_news() {
        let last = listening(|_| {});
        assert!(!last.is_news(&last));
        assert!(!listening(|m| m.seconds = 90).is_news(&last));
        for change in [
            |m: &mut Listened| m.uid = "other".into(),
            |m: &mut Listened| m.title = "Point Hublot".into(),
            |m: &mut Listened| m.project = Some("p".into()),
            |m: &mut Listened| m.app = Some("teams".into()),
            |m: &mut Listened| m.paused = true,
        ] {
            assert!(listening(change).is_news(&last));
        }
        assert!(Listening { meeting: None, ..last.clone() }.is_news(&last));
        // One that is gone is told once, and stays so.
        assert!(Listening { gone: vec!["old".into(), "other".into()], ..last.clone() }.is_news(&last));
        assert!(!Listening { gone: Vec::new(), ..last.clone() }.is_news(&last));
    }

    #[test]
    fn a_later_version_may_say_more_and_an_earlier_one_less() {
        let read = |said: &str| serde_json::from_str::<Listening>(said).unwrap();
        assert!(read("{}") == Listening::default());
        let more = read(r#"{"meeting": {"uid": "m", "title": "Hublot", "seconds": 4, "room": "Potager"}, "next": 3}"#);
        assert!(more.meeting == Some(Listened { uid: "m".into(), title: "Hublot".into(), seconds: 4, ..Listened::default() }));
        assert_eq!(serde_json::to_string(&more).unwrap(), r#"{"meeting":{"uid":"m","title":"Hublot","seconds":4}}"#);
    }
}
