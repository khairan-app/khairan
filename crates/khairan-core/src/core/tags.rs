//! Tags on meetings (issue #1034): typed by the user only (no AI proposes them), on a meeting's
//! page or on several meetings at once from the selection of the meetings list. A tag change
//! rewrites the meeting's note-vault export (its `tags` header). A confidential meeting keeps its
//! tags on the computer: like the meeting, they stay out of `steno mcp`, exports and `.steno` files.

use super::{Core, checked_meeting_ids};
use crate::events::CoreEvent;
use crate::inbound;
use anyhow::Result;

impl Core {
    /// Gives the meeting exactly these tags, as typed (each on one line, without a leading `#`;
    /// repeats whatever their case kept once), and returns them as saved: a tag already used on
    /// another meeting takes the spelling it has there.
    ///
    /// # Errors
    ///
    /// Refused for an unknown meeting, a tag of more than 40 characters and more than 30 tags.
    pub fn set_meeting_tags(&self, meeting_id: &str, tags: &[String]) -> Result<Vec<String>> {
        let tags = inbound::tags::checked(tags)?;
        let saved = self.inner.db.set_meeting_tags(meeting_id, &tags)?;
        self.tags_changed(&[meeting_id.to_string()]);
        Ok(saved)
    }

    /// Adds the tags `add` to each meeting of `ids` and removes the tags `remove` from it (compared
    /// without case). Unknown meetings are left out. Returns how many meetings changed.
    ///
    /// # Errors
    ///
    /// Refused as a whole, nothing changed: more than 1,000 ids or an id that cannot be a
    /// meeting's, a tag refused as by [`Core::set_meeting_tags`], or a meeting that would have more
    /// than 30 tags.
    pub fn tag_meetings(&self, ids: &[String], add: &[String], remove: &[String]) -> Result<usize> {
        let ids = checked_meeting_ids(ids)?;
        let (add, remove) = (inbound::tags::checked(add)?, inbound::tags::checked(remove)?);
        let changed = self.inner.db.tag_meetings(&ids, &add, &remove)?;
        self.tags_changed(&changed);
        Ok(changed.len())
    }

    /// The lists show the new tags, and the note-vault exports of these meetings are written again.
    fn tags_changed(&self, ids: &[String]) {
        if ids.is_empty() {
            return;
        }
        self.inner.emit(CoreEvent::MeetingsChanged);
        self.inner.refresh_auto_exports(ids);
    }
}
