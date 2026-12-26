//! The questions the user puts from their phone to the AI of a computer (D-023, point 10; `device_sync::questions`), in the
//! database of each of the two.

use super::ids;
use crate::db::Db;
use crate::device_sync::state::Kind;
use anyhow::Result;

impl Db {
    /// The meeting and the project the group names so. `None` for one that is not here; one in the trash is.
    pub(crate) fn sync_asked_about(&self, meeting: Option<&str>, project: Option<&str>) -> Result<(Option<String>, Option<i64>)> {
        self.with(|c| {
            let local = |kind, uid: Option<&str>| uid.map_or(Ok(None), |uid| ids::local_of(c, kind, uid));
            Ok((local(Kind::Meeting, meeting)?, local(Kind::Project, project)?.and_then(|id| id.parse().ok())))
        })
    }
}
