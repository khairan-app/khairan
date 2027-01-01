//! Calendar requests to the sidecar, one at a time.
//!
//! The `calendar` event carries no request id, and the Linux sidecar answers each
//! `calendar_events` command on its own thread: with two requests in flight, the answers can
//! come back in either order and nothing tells which range each one covers (#225). So the next
//! request goes out only once the previous one is answered, or given up after
//! [`CALENDAR_TIMEOUT`](crate::planning::CALENDAR_TIMEOUT). A sidecar that answers after that
//! still answers the next request with the wrong range, but only then: and not with the meetings of
//! a calendar removed meanwhile, when it names the calendars it read.

use super::*;
use crate::planning::CalendarEvent;
use std::collections::VecDeque;
use std::sync::atomic::Ordering;

pub(super) type CalendarReply = oneshot::Sender<Result<Vec<CalendarEvent>>>;

/// A calendar request waiting for its turn.
pub(super) struct QueuedCalendarRequest {
    from: Option<String>,
    to: Option<String>,
    reply: CalendarReply,
}

/// A request sent: when, the count of calendars taken out of the list then, and what was asked.
struct SentCalendarRequest {
    at: Instant,
    list_changes: u64,
    request: QueuedCalendarRequest,
}

/// The request the sidecar is answering, and those queued behind it.
#[derive(Default)]
pub(super) struct CalendarRequests {
    /// The request sent, waiting for its answer.
    sent: Option<SentCalendarRequest>,
    /// Requests given up whose answer may still come.
    given_up: usize,
    queued: VecDeque<QueuedCalendarRequest>,
}

#[cfg(all(test, unix))]
impl CalendarRequests {
    /// When the request being answered went out.
    pub(super) fn sent_at(&self) -> Option<Instant> {
        self.sent.as_ref().map(|s| s.at)
    }
}

impl Session {
    pub(super) fn request_calendar(&mut self, from: Option<String>, to: Option<String>, reply: CalendarReply) {
        if self.sidecar.is_none() {
            let _ = reply.send(Err(anyhow!("sidecar absent")));
            return;
        }
        self.calendar.queued.push_back(QueuedCalendarRequest { from, to, reply });
        self.send_next_calendar_request();
    }

    /// Sends the oldest queued request whose caller still waits, unless one is being answered.
    fn send_next_calendar_request(&mut self) {
        if self.calendar.sent.is_some() {
            return;
        }
        while let Some(QueuedCalendarRequest { from, to, reply }) = self.calendar.queued.pop_front() {
            if reply.is_closed() {
                continue;
            }
            let list_changes = self.inner.calendar_list_changes.load(Ordering::SeqCst);
            if self.send(SidecarCommand::CalendarEvents { from: from.clone(), to: to.clone() }) {
                let request = QueuedCalendarRequest { from, to, reply };
                self.calendar.sent = Some(SentCalendarRequest { at: Instant::now(), list_changes, request });
                return;
            }
            let _ = reply.send(Err(anyhow!("sidecar absent")));
        }
    }

    /// `calendar` event: the answer to the request sent last. One asked for before a calendar was taken out of the list may
    /// hold its meetings (the count of removals has moved, or it names a calendar no longer listed): it is not kept, and the
    /// request is sent again. One that names such a calendar while a request was given up is taken for that request's, late:
    /// ignored, the request sent still waits for its own.
    pub(super) fn on_calendar_answer(&mut self, mut events: Vec<CalendarEvent>, sources: Vec<khairan_protocol::CalendarSourceStatus>) {
        crate::planning::mark_the_user(&mut events, &self.inner.settings().profile.name);
        let removed = crate::calendar_sources::names_a_removed_calendar(&sources);
        let changes = self.inner.calendar_list_changes.load(Ordering::SeqCst);
        let answers_the_sent = self.calendar.sent.as_ref().is_some_and(|s| s.list_changes == changes);
        // No request out: this answer can only be a late one.
        if self.calendar.sent.is_none() || (removed && answers_the_sent && self.calendar.given_up > 0) {
            self.calendar.given_up = self.calendar.given_up.saturating_sub(1);
            if removed || self.calendar.sent.is_some() {
                return;
            }
        }
        let sent = self.calendar.sent.take();
        let current = {
            let mut cache = self.inner.calendar_cache.lock().unwrap_or_else(|e| e.into_inner());
            let changes = self.inner.calendar_list_changes.load(Ordering::SeqCst);
            let current = !removed && sent.as_ref().is_none_or(|s| s.list_changes == changes);
            if current {
                cache.clone_from(&events);
                *self.inner.calendar_statuses.lock().unwrap_or_else(|e| e.into_inner()) = sources;
            }
            current
        };
        if let Some(SentCalendarRequest { request, .. }) = sent {
            if current {
                let _ = request.reply.send(Ok(events));
            } else {
                self.calendar.queued.push_front(request);
            }
        }
        self.send_next_calendar_request();
    }

    /// Gives up the request sent if the sidecar has not answered it in time, so that the
    /// requests queued behind it go out.
    pub(super) fn expire_calendar_request(&mut self, now: Instant) {
        if self.calendar.sent.as_ref().is_some_and(|s| now.saturating_duration_since(s.at) >= crate::planning::CALENDAR_TIMEOUT)
            && let Some(SentCalendarRequest { request, .. }) = self.calendar.sent.take()
        {
            tracing::warn!("calendar: the audio sidecar did not answer, request given up");
            self.calendar.given_up += 1;
            let _ = request.reply.send(Err(anyhow!("calendrier : délai dépassé")));
            self.send_next_calendar_request();
        }
    }

    /// Fails the request sent and those queued (the sidecar stopped).
    pub(super) fn fail_calendar_requests(&mut self, message: &str) {
        // A stopped sidecar answers nothing more.
        self.calendar.given_up = 0;
        let queued = self.calendar.queued.drain(..).map(|q| q.reply);
        for reply in self.calendar.sent.take().map(|s| s.request.reply).into_iter().chain(queued) {
            let _ = reply.send(Err(anyhow!(message.to_string())));
        }
    }
}
