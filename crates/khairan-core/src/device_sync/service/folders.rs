//! Which of the user's devices keeps each folder of Markdown files (`crate::db::device_sync`, `mirrors`): looked at each turn,
//! so that one linked here is left to another device as soon as it is known that it keeps the same.

use super::Service;
use crate::core::{Core, Inner};
use crate::db::device_sync::KeptFolders;
use crate::events::CoreEvent;
use anyhow::Result;
use std::collections::BTreeSet;
use std::sync::Arc;

impl Service {
    /// Settles which device keeps each folder linked here, and shows what changed. Whether the others are to hear of
    /// something.
    pub(super) fn settle_folders(&self, inner: &Arc<Inner>) -> Result<bool> {
        if !self.is_open() {
            return Ok(false);
        }
        let kept = inner.db.sync_settle_folders()?;
        let (news, now) = (kept.news, KeptFolders { news: false, ..kept });
        let before = std::mem::replace(&mut self.now().kept, now.clone());
        if before != now {
            let moved: BTreeSet<i64> = before.elsewhere.iter().chain(&now.elsewhere).map(|(id, _)| *id).collect();
            let core = Core { inner: inner.clone() };
            for link in inner.db.sync_links()?.iter().filter(|link| before.wait != now.wait || moved.contains(&link.id)) {
                inner.emit(CoreEvent::MemoSync(core.memo_sync_link(link)?));
            }
        }
        Ok(news)
    }
}
