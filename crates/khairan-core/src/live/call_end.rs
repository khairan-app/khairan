//! The call-end notice (#1291): when the call the meeting was started from ends while listening
//! goes on, the user is told once, after a short delay. Only a click stops listening.
//!
//! The decision is pure: the caller gives the instant of each observation, so the tests run on a
//! controlled clock and never sleep. The session feeds it on every tick and every call event.

use super::*;
use crate::i18n::tr;

/// How long the call must stay over before the notice: a dropped connection or a change of room
/// comes back within it.
pub(crate) const CALL_END_DELAY: Duration = Duration::from_secs(30);

/// What the session does after an observation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CallEndStep {
    /// Nothing to do.
    Idle,
    /// Give the notice now.
    Notify,
    /// The notice given for the call no longer holds (the call is back, or the listened meeting
    /// changed): withdraw it.
    Withdraw,
}

/// What the session knows at one instant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CallSituation<'a> {
    /// The listened meeting's id (`None`: nothing is listened to).
    pub meeting: Option<&'a str>,
    /// The notice may concern this meeting now: it started from a call in a watched app, it is not
    /// in person, the setting is on, and listening is not paused.
    pub watched: bool,
    /// The call the meeting started from is active.
    pub call_active: bool,
}

/// Follows the call of the listened meeting, from one observation to the next.
#[derive(Debug, Default)]
pub(crate) struct CallEndWatch {
    meeting: Option<String>,
    /// The call was seen active for this meeting: a call that was already over when the meeting
    /// started (or resumed) did not end while it was listened to.
    seen_active: bool,
    /// The call went over at this instant, and no notice was given for it yet.
    over_since: Option<Instant>,
    /// The notice was given for the current call period.
    notified: bool,
}

impl CallEndWatch {
    /// Feeds the watch what the session knows at `now`.
    pub(crate) fn observe(&mut self, now: Instant, situation: CallSituation<'_>) -> CallEndStep {
        // A notice given for the call (or for the meeting) is withdrawn when the call comes back or
        // the meeting changes. The watch starts over for another meeting, then reads the situation.
        let was_notified = self.notified;
        let changed = self.meeting.as_deref() != situation.meeting;
        if changed {
            *self = CallEndWatch { meeting: situation.meeting.map(String::from), ..Default::default() };
        }
        if situation.call_active {
            self.seen_active = true;
            self.over_since = None;
            self.notified = false;
            return if was_notified { CallEndStep::Withdraw } else { CallEndStep::Idle };
        }
        if was_notified && changed {
            return CallEndStep::Withdraw;
        }
        if !situation.watched || !self.seen_active || self.notified {
            self.over_since = None;
            return CallEndStep::Idle;
        }
        let since = *self.over_since.get_or_insert(now);
        if now.saturating_duration_since(since) < CALL_END_DELAY {
            return CallEndStep::Idle;
        }
        self.over_since = None;
        self.notified = true;
        CallEndStep::Notify
    }
}

impl Session {
    /// Feeds the call-end watch what the session knows now, and gives or withdraws the notice.
    pub(super) fn update_call_end(&mut self, now: Instant) {
        let watched = self.call_end_watched();
        let call_active =
            self.meeting.as_ref().and_then(|m| m.call_app.as_deref()).is_some_and(|app| self.calls.iter().any(|(a, _)| a == app));
        let meeting = self.meeting.as_ref().map(|m| m.id.as_str());
        match self.call_end.observe(now, CallSituation { meeting, watched, call_active }) {
            CallEndStep::Idle => {}
            CallEndStep::Notify => self.raise_call_end_notice(),
            CallEndStep::Withdraw => self.withdraw_call_end_notice(),
        }
    }

    /// The notice may concern the meeting listened to: it started from a call of a watched app, it
    /// is not in person, the setting is on, and listening is neither paused nor ending.
    fn call_end_watched(&self) -> bool {
        let Some(m) = self.meeting.as_ref() else { return false };
        if self.paused || self.ending || m.in_person() {
            return false;
        }
        let s = self.inner.settings();
        s.audio.call_end_notice && m.call_app.as_deref().and_then(|app| s.audio.call_app(app)).is_some_and(|a| a.enabled)
    }

    fn raise_call_end_notice(&mut self) {
        let Some(m) = self.meeting.as_ref() else { return };
        let id = self.next_call_end_notice;
        self.next_call_end_notice += 1;
        self.call_end_notice = Some(CallEndNotice { id, meeting_id: m.id.clone(), shown: true });
        let title =
            tr(self.inner.lang(), "L’appel est terminé. Khairan écoute toujours.", "The call has ended. Khairan is still listening.");
        // The one on the screen: `self.meeting` has the title of the start.
        let shown = self.inner.live_state.lock().unwrap_or_else(|e| e.into_inner()).meeting.as_ref().and_then(|m| m.title.clone());
        let body = shown.unwrap_or_default();
        self.publish_call_end();
        self.inner.emit(CoreEvent::CallEndNotify { notice: id, title, body });
    }

    fn withdraw_call_end_notice(&mut self) {
        if self.call_end_notice.take().is_some() {
            self.publish_call_end();
        }
    }

    /// The user closed the message: hidden, but the notice still stops listening from its button.
    pub(super) fn dismiss_call_end(&mut self) {
        if let Some(n) = self.call_end_notice.as_mut() {
            n.shown = false;
        }
        self.publish_call_end();
    }

    /// The notification's button: stops listening only while `notice` is the notice of the meeting
    /// listened to. An older notice, or one for a meeting already ended, stops nothing and gives
    /// `false`.
    pub(super) async fn stop_call_end(&mut self, notice: u64) -> Result<bool> {
        let current =
            self.call_end_notice.as_ref().is_some_and(|n| n.id == notice && self.meeting.as_ref().is_some_and(|m| m.id == n.meeting_id));
        if !current {
            tracing::debug!("notice {notice} is not the current call-end notice: nothing to stop");
            return Ok(false);
        }
        self.stop_by_user().await?;
        Ok(true)
    }

    /// The setting turned off removes the message. The watch keeps the notice it gave for this call,
    /// so turned on again it gives no new one.
    pub(super) fn call_end_setting_changed(&mut self) {
        if !self.inner.settings().audio.call_end_notice {
            self.withdraw_call_end_notice();
        }
    }

    /// The message shows while the notice stands, the user did not close it, and listening is not
    /// paused: a paused meeting is not one whose call is over, as far as the screen says.
    pub(super) fn publish_call_end(&self) {
        let shown = self.call_end_notice.as_ref().is_some_and(|n| n.shown) && !self.paused;
        self.inner.set_live_state(|s| s.call_ended = shown);
    }
}
