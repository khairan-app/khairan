//! The online space, while the sync is on: one [`Pass`] at a time, on a thread of its own. A drive may keep
//! it waiting for long: a pass takes with it what it needs, and gives back what it found once it is over.

use super::passes::{Pace, Pass, Passes, Went};
use super::{CoreEngine, Now, Reading, Service, reason, status};
use crate::core::Inner;
use crate::device_sync::direct::{DirectError, Newcomer, OnShow, Peers, SECRET_BYTES, Shown};
use crate::device_sync::exchange::{LeftOut, Progress};
use crate::device_sync::identity::Identity;
use crate::device_sync::space::{self, Space, SpaceError};
use crate::device_sync::stamp::DeviceId;
use crate::model::DeviceSyncCodeState;
use anyhow::{Error, Result, anyhow, bail};
use jiff::Timestamp;
use std::collections::BTreeSet;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio::time::Instant;
use zeroize::Zeroizing;

/// The interface hears again that all is well after that long.
const TOLD: Duration = Duration::from_mins(1);

type Secret = Zeroizing<[u8; SECRET_BYTES]>;

/// The folder the user picked, and what is known of it.
pub(super) struct Online {
    /// As the user gave it.
    pub dir: PathBuf,
    /// `None` until it is opened, and once it is not there any more.
    pub space: Option<Arc<Space>>,
    pub passes: Passes,
    /// The devices that write there.
    pub there: BTreeSet<DeviceId>,
    /// What the last pass met.
    pub trouble: Option<Trouble>,
    /// When all went well, as the interface was last told.
    pub last_at: Option<(Instant, String)>,
    /// How far what the others wrote is read, while some is.
    pub reading: Option<Reading>,
    /// The user asked while a pass was under way: what that pass leaves alone is not left alone after it.
    is_asked: bool,
    code: Option<Offered>,
    /// The codes that are over: what is left of them there is to go.
    over: Vec<Secret>,
}

/// The code on show, for a computer that comes by the space.
#[derive(Clone, PartialEq, Eq)]
struct Offered {
    secret: Secret,
    /// When its time is over.
    ends: Timestamp,
}

/// Why the space is not used, or not all of it read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Trouble {
    /// What the user can do something about.
    pub why: Option<SpaceError>,
    /// What the user reads. `None`: nobody can say more than that it does not work.
    pub said: Option<String>,
    /// All that is there was read; only some of it could not be saved.
    pub is_read: bool,
}

impl Trouble {
    fn of(e: &Error) -> Trouble {
        let why = SpaceError::of(e);
        Trouble { why, said: why.map(|why| why.to_string()).or_else(|| reason(e)), is_read: e.is::<LeftOut>() }
    }
}

impl Online {
    /// The space in the folder `dir`.
    pub(super) fn new(dir: PathBuf, pace: Pace) -> Online {
        Online {
            dir,
            space: None,
            passes: Passes::new(pace, Instant::now()),
            there: BTreeSet::new(),
            trouble: None,
            last_at: None,
            reading: None,
            is_asked: false,
            code: None,
            over: Vec::new(),
        }
    }

    /// It is used now, whatever failed before.
    pub(super) fn at_once(&mut self, now: Instant) {
        // What kept it from being used may be gone: another copy of the data, a file that did not open.
        if self.passes.under_way().is_some() {
            self.is_asked = true;
        } else if self.trouble.is_some() {
            self.space = None;
        }
        self.passes.at_once(now);
    }

    #[cfg(test)]
    pub(super) fn has_a_code(&self) -> bool {
        self.code.is_some()
    }

    /// The code of `secret` is on show until `ends`, in the place of the former.
    pub(super) fn show_code(&mut self, secret: Secret, ends: Timestamp) {
        self.hide_code();
        self.code = Some(Offered { secret, ends });
        self.passes.expect_someone(true, Instant::now());
    }

    /// No code is on show any more.
    pub(super) fn hide_code(&mut self) {
        let over = self.take_code();
        self.over.extend(over);
    }

    /// The same, without a word on what is left of it there.
    fn take_code(&mut self) -> Option<Secret> {
        self.passes.expect_someone(false, Instant::now());
        self.code.take().map(|code| code.secret)
    }

    /// A pass that had `code` says what it `became`: the same for the interface to show, unless it shows another one.
    fn settle_code(&mut self, code: Option<&Offered>, became: DeviceSyncCodeState) -> Option<DeviceSyncCodeState> {
        let is_on_show = self.code.as_ref() == code;
        match became {
            // It is in, even when the code was hidden meanwhile. The answer stays there until it read it.
            DeviceSyncCodeState::Used { .. } if is_on_show || self.code.is_none() => drop(self.take_code()),
            DeviceSyncCodeState::Over if is_on_show => self.hide_code(),
            _ => return None,
        }
        Some(became)
    }
}

/// A pass: what it works with, then what it found.
struct Work {
    inner: Arc<Inner>,
    engine: Arc<CoreEngine>,
    identity: Arc<Identity>,
    on_show: Arc<OnShow>,
    /// What this computer is called.
    name: String,
    dir: PathBuf,
    space: Option<Arc<Space>>,
    code: Option<Offered>,
    over: Vec<Secret>,
    /// What became of the code.
    code_is: Option<DeviceSyncCodeState>,
    there: Option<BTreeSet<DeviceId>>,
    /// Something was read that could not be saved.
    left_out: Option<Error>,
}

impl Work {
    /// Does `pass`. Whether a file was written.
    fn run(&mut self, pass: Pass) -> Result<bool> {
        let space = match &self.space {
            Some(space) => space.clone(),
            None => {
                let Some(group) = self.identity.group() else { return Ok(false) };
                // Deleted by the user: it is not made again to be left.
                if pass == Pass::Leave && space::group_in(&self.dir)?.is_none() {
                    return Ok(false);
                }
                self.space.insert(Arc::new(Space::open(&self.dir, group)?)).clone()
            }
        };
        for secret in self.over.drain(..) {
            space.forget_code(&secret);
        }
        let mut wrote = false;
        if pass <= Pass::Check {
            self.answer(&space)?;
            let service = &self.inner.device_sync;
            match space.read(&self.engine, &mut |p| service.reading_online(&self.inner, &self.engine, p)) {
                Err(e) if e.is::<LeftOut>() => self.left_out = Some(e),
                read => read?,
            }
        }
        match pass {
            Pass::Read => {}
            Pass::Write | Pass::LastWord => wrote |= space.write(&self.engine)?,
            Pass::Check => wrote |= space.check(&self.engine)?,
            Pass::Leave => space.leave(&self.engine)?,
        }
        self.there = Some(space.devices()?.into_iter().collect());
        Ok(wrote)
    }

    /// Lets in the computer that has the code on show, if it came.
    fn answer(&mut self, space: &Space) -> Result<()> {
        let Some(code) = &self.code else { return Ok(()) };
        let mut let_in = None;
        let mut welcome = |newcomer: &Newcomer| {
            // A copy of the data of this computer, on another one.
            if newcomer.key == self.identity.public_key() {
                bail!(DirectError::CodeOwn);
            }
            if self.on_show.given(&code.secret, &newcomer.key) != Shown::Right {
                bail!(DirectError::CodeGone);
            }
            let_in = Some(DeviceId::of_key(&newcomer.key));
            self.engine.host.welcome(newcomer).map(drop)
        };
        match space.answer(&self.engine, &self.identity, &self.name, &code.secret, &mut welcome) {
            // Tried again with the next pass: the same computer is let in again.
            Err(e) if SpaceError::of(&e).is_some() => return Err(e),
            Err(e) => {
                tracing::warn!("online space: a computer could not be let in: {e:#}");
                self.code_is = Some(DeviceSyncCodeState::Over);
            }
            Ok(_) => self.code_is = let_in.map(|id| DeviceSyncCodeState::Used { device: id.to_string() }),
        }
        Ok(())
    }
}

impl Service {
    /// Uses the space, when its time has come.
    pub(super) fn go_online(&self, inner: &Arc<Inner>) {
        let mut now = self.now();
        if let Some(pass) = now.online.as_mut().and_then(|online| online.passes.start(Instant::now())) {
            Self::use_space(inner, &mut now, pass);
        }
    }

    /// Does `last`, the last pass, once no other one is under way: when there is something to say, or this
    /// computer leaves. Whether one is under way.
    pub(super) fn last_pass(inner: &Arc<Inner>, now: &mut Now, last: &mut Option<Pass>) -> bool {
        let Some(online) = &mut now.online else { return false };
        if online.passes.under_way().is_some() {
            return true;
        }
        let Some(pass) = last.take_if(|pass| *pass == Pass::Leave || online.passes.has_news()) else { return false };
        online.passes.run(pass, Instant::now());
        Self::use_space(inner, now, pass);
        true
    }

    /// Does `pass`, which is under way.
    fn use_space(inner: &Arc<Inner>, now: &mut Now, pass: Pass) {
        let Now { open: Some(open), online: Some(online), told, .. } = now else { return };
        if online.code.as_ref().is_some_and(|code| code.ends <= Timestamp::now()) {
            online.hide_code();
        }
        let mut work = Work {
            inner: inner.clone(),
            engine: open.engine.clone(),
            identity: open.identity.clone(),
            on_show: open.code.clone(),
            name: told.as_ref().map_or_else(|| status::own_name(inner.lang()), |(name, _)| name.clone()),
            dir: online.dir.clone(),
            space: online.space.clone(),
            code: online.code.clone(),
            over: std::mem::take(&mut online.over),
            code_is: None,
            there: None,
            left_out: None,
        };
        let gone = std::thread::Builder::new().name("khairan.space".into()).spawn(move || {
            let run = AssertUnwindSafe(|| work.run(pass));
            let done = catch_unwind(run).unwrap_or_else(|_panic| Err(anyhow!("échange interrompu")));
            let inner = work.inner.clone();
            inner.device_sync.went_online(&inner, work, done);
        });
        if let Err(e) = gone {
            tracing::warn!("device sync: no thread for the online space: {e}");
            online.passes.ended(Went::Wrong, Instant::now());
        }
    }

    /// What the others wrote is being read.
    fn reading_online(&self, inner: &Inner, engine: &Arc<CoreEngine>, p: Progress) {
        let tell = {
            let Some(mut now) = self.current(engine) else { return };
            now.online.as_mut().is_some_and(|online| self.note(&mut online.reading, p))
        };
        if tell {
            self.publish(inner);
        }
    }

    /// The pass `work` is over.
    fn went_online(&self, inner: &Arc<Inner>, mut work: Work, done: Result<bool>) {
        work.engine.host.tell_the_rest();
        // Before it is over: what is new came with it.
        if let Err(e) = self.tell_the_news(inner, None) {
            tracing::warn!("device sync: what the online space brought is not told: {e:#}");
        }
        let went = match &done {
            Ok(wrote) => Went::Well { wrote: *wrote },
            Err(e) if SpaceError::of(e) == Some(SpaceError::Missing) => Went::Missing,
            Err(_) => Went::Wrong,
        };
        let wrong = done.err().or(work.left_out);
        let trouble = wrong.as_ref().map(Trouble::of);
        {
            let Some(mut now) = self.current(&work.engine) else { return };
            let Now { online: Some(online), code, .. } = &mut *now else { return };
            let t = Instant::now();
            let is_asked = std::mem::take(&mut online.is_asked) && trouble.is_some();
            // Opened again once it is back.
            online.space = work.space.filter(|_| went != Went::Missing && !is_asked);
            if let Some(there) = work.there {
                online.there = there;
            }
            online.over.append(&mut work.over);
            online.reading = None;
            if trouble != online.trouble
                && let Some(e) = &wrong
            {
                tracing::warn!("online space: {e:#}");
            }
            online.trouble = trouble;
            if online.trouble.is_none() && online.last_at.as_ref().is_none_or(|(at, _)| t - *at >= TOLD) {
                online.last_at = Some((t, crate::now_iso()));
            }
            if let Some(became) = work.code_is.and_then(|is| online.settle_code(work.code.as_ref(), is)) {
                *code = Some(became);
            }
            online.passes.ended(went, t);
        }
        self.ended.notify_all();
        self.wake.notify_one();
        self.publish(inner);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Shows the code `n`, as a pass takes it with it.
    fn show(online: &mut Online, n: u8) -> Option<Offered> {
        online.show_code(Zeroizing::new([n; SECRET_BYTES]), Timestamp::MAX);
        online.code.clone()
    }

    /// The code on show, then those of which something is to go.
    fn codes(online: &Online) -> (Option<u8>, Vec<u8>) {
        (online.code.as_ref().map(|code| code.secret[0]), online.over.iter().map(|secret| secret[0]).collect())
    }

    #[test]
    fn one_code_is_on_show_at_a_time_and_what_is_left_of_the_others_is_to_go() {
        let mut online = Online::new("/nowhere".into(), Pace::default());
        for n in [1, 2] {
            show(&mut online, n);
        }
        assert_eq!(codes(&online), (Some(2), vec![1]));
        online.hide_code();
        online.hide_code();
        assert_eq!(codes(&online), (None, vec![1, 2]));
    }

    #[test]
    fn a_pass_says_what_became_of_the_code_it_had_and_of_no_other() {
        let used = || DeviceSyncCodeState::Used { device: "1".into() };
        let mut online = Online::new("/nowhere".into(), Pace::default());
        let first = show(&mut online, 1);
        assert_eq!(online.settle_code(first.as_ref(), used()), Some(used()));
        // The computer that is in has still to read the answer.
        assert_eq!(codes(&online), (None, vec![]));
        // Hidden while the pass was under way: that computer is in all the same.
        assert_eq!(online.settle_code(first.as_ref(), used()), Some(used()));
        assert_eq!(online.settle_code(first.as_ref(), DeviceSyncCodeState::Over), None);

        let second = show(&mut online, 2);
        for became in [used(), DeviceSyncCodeState::Over] {
            assert_eq!(online.settle_code(first.as_ref(), became), None);
        }
        assert_eq!(codes(&online), (Some(2), vec![]));
        assert_eq!(online.settle_code(second.as_ref(), DeviceSyncCodeState::Over), Some(DeviceSyncCodeState::Over));
        assert_eq!(codes(&online), (None, vec![2]));
    }

    #[test]
    fn the_space_is_looked_at_more_often_until_the_code_is_used_or_hidden() {
        /// Does the next pass, then says how long after it the following one comes.
        fn rest(online: &mut Online) -> Duration {
            let at = online.passes.next().unwrap();
            online.passes.start(at).unwrap();
            online.passes.ended(Went::Well { wrote: false }, at);
            online.passes.next().unwrap() - at
        }
        let (mut online, pace) = (Online::new("/nowhere".into(), Pace::default()), Pace::default());
        assert_eq!(rest(&mut online), pace.read);
        for n in [1, 2] {
            let code = show(&mut online, n);
            assert_eq!((rest(&mut online), rest(&mut online)), (pace.look, pace.look));
            if n == 1 {
                online.hide_code();
            } else {
                online.settle_code(code.as_ref(), DeviceSyncCodeState::Used { device: "1".into() }).unwrap();
            }
            assert_eq!((rest(&mut online), rest(&mut online)), (pace.read, pace.read));
        }
    }
}
