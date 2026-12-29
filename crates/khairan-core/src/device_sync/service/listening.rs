//! What this computer says of the meeting it listens to, to a phone where the user has Khairan open
//! ([`crate::device_sync::listening`]).

use super::Service;
use crate::core::Inner;
use crate::device_sync::listening::{Listened, Listening, Told};
use crate::device_sync::stamp::DeviceId;
use anyhow::{Result, ensure};
use std::collections::BTreeSet;
use std::time::{Duration, Instant};

/// Between two looks at what this computer listens to, while a phone waits to hear of it.
const LOOK: Duration = Duration::from_millis(if cfg!(test) { 20 } else { 500 });

impl Service {
    /// What this computer listens to, for the device `from`, that keeps questions about the meetings `about`: at once the first
    /// time on its connection, then as soon as something changes since what it was `told`, or after a while.
    ///
    /// # Errors
    ///
    /// Fails once nothing more is to be said on that connection.
    pub(super) fn listening(&self, inner: &Inner, from: DeviceId, about: &BTreeSet<String>, told: &mut Told) -> Result<Listening> {
        if told.number == 0 {
            told.number = self.followers.follows(from);
        }
        let until = Instant::now() + self.rhythm.news;
        loop {
            let now = listened(inner, about)?;
            let left = until.saturating_duration_since(Instant::now());
            let is_told = left.is_zero() || told.last.as_ref().is_none_or(|last| now.is_news(last));
            // One that was taken out of the group meanwhile hears nothing more.
            let goes_on = if is_told { inner.db.sync_is_with(from)? } else { self.followers.stays(from, told.number, left.min(LOOK)) };
            ensure!(goes_on && self.is_open(), "l'autre appareil ne suit plus cet ordinateur sur cette connexion");
            if is_told {
                told.last = Some(now.clone());
                return Ok(now);
            }
        }
    }
}

/// What this computer listens to now, and those of `about` that will not come.
fn listened(inner: &Inner, about: &BTreeSet<String>) -> Result<Listening> {
    let live = {
        let live = inner.live_state.lock().unwrap_or_else(|e| e.into_inner());
        let is_paused = live.state == "paused";
        live.meeting.as_ref().filter(|_| is_paused || live.state == "listening").map(|m| (m.id.clone(), is_paused))
    };
    if live.is_none() && about.is_empty() {
        return Ok(Listening::default());
    }
    // Whether it is confidential is read where it is written.
    let (id, paused) = live.unzip();
    let said = inner.db.sync_listening(id.as_deref(), about)?;
    Ok(Listening { meeting: said.meeting.map(|m| Listened { paused: paused.unwrap_or_default(), ..m }), ..said })
}
