//! What a phone's export lists (#1457): every note and every finished meeting out of the trash, and
//! whether each is confidential.

use super::Db;
use super::memos::PUBLIC_MEMO;
use anyhow::Result;

impl Db {
    /// The notes, `(id, confidential)`, by id.
    pub(crate) fn takeout_memos(&self) -> Result<Vec<(i64, bool)>> {
        self.with(|c| {
            let mut st = c.prepare(&format!("SELECT m.id, NOT ({PUBLIC_MEMO}) FROM memos m WHERE m.deleted_at IS NULL ORDER BY m.id"))?;
            st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect()
        })
    }

    /// The finished meetings, `(id, confidential)`, oldest first: neither planned nor being recorded.
    pub(crate) fn takeout_meetings(&self) -> Result<Vec<(String, bool)>> {
        self.with(|c| {
            let mut st = c.prepare(
                "SELECT m.id, m.confidential <> 0 OR EXISTS (SELECT 1 FROM projects p WHERE p.id = m.project_id AND p.confidential <> 0) \
                 FROM live_meetings m WHERE m.status NOT IN ('planned','live') ORDER BY unixepoch(m.started_at), m.id",
            )?;
            st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect()
        })
    }
}
