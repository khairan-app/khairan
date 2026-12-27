//! The summary of a meeting asked of a linked computer: it is written there, with the AI of that computer, as if the
//! user had asked for it there. With the answers to the questions put from a phone (`answers.rs`), this is all that starts
//! something with what comes from another device.

use super::Service;
use crate::core::{Core, Inner};
use crate::db::device_sync::Settled;
use crate::events::CoreEvent;
use crate::model::AskedReport;
use anyhow::Result;

impl Core {
    /// Asks a linked computer for the summary of the meeting `id`, on the user's action: the one last in touch, that
    /// writes it once it has the meeting. Nothing is asked for one that has its summary.
    ///
    /// # Errors
    ///
    /// Refused when no computer is linked, and for a meeting that is confidential, or where nothing was said.
    pub fn device_sync_ask_report(&self, id: &str) -> Result<()> {
        self.inner.db.sync_ask_report(id)?;
        // What has the other devices told of it, too.
        self.inner.emit(CoreEvent::MeetingsChanged);
        Ok(())
    }

    /// The summaries asked for here that have not come yet, the last one asked for last.
    ///
    /// # Errors
    ///
    /// Fails when the database cannot be read.
    pub fn device_sync_asked_reports(&self) -> Result<Vec<AskedReport>> {
        self.inner.db.sync_asked_reports()
    }

    /// Gives up all that was asked here of the AI of a linked computer and is not done: the user no longer agrees that one reads
    /// their meetings. A summary that the computer has begun is written there all the same.
    ///
    /// # Errors
    ///
    /// Fails when the database cannot be read or written.
    pub fn device_sync_take_back_all(&self) -> Result<()> {
        for question in self.device_sync_awaited_questions()? {
            self.cancel_request(&question)?;
        }
        if self.inner.db.sync_forget_asks()? {
            self.inner.emit(CoreEvent::MeetingsChanged);
        }
        Ok(())
    }

    /// The meetings whose summary was asked for here and has come, each said once.
    ///
    /// # Errors
    ///
    /// Fails when the database cannot be read or written.
    pub fn device_sync_take_reports(&self) -> Result<Vec<String>> {
        self.inner.db.sync_take_reports()
    }
}

impl Service {
    /// Looks at what the devices ask of each other: what is asked of this one starts. Whether the others are to hear of
    /// something.
    pub(super) fn settle_asks(&self, inner: &Inner) -> Result<bool> {
        if !self.is_open() {
            return Ok(false);
        }
        let Settled { news, queued, asked } = inner.db.sync_settle_asks()?;
        if !queued.is_empty() {
            tracing::info!(meetings = ?queued, "summaries asked for from another device");
            inner.jobs_notify.notify_one();
        }
        let before = std::mem::replace(&mut self.now().asked, asked.clone());
        if before != asked || !queued.is_empty() {
            inner.emit(CoreEvent::MeetingsChanged);
        }
        Ok(news)
    }
}
