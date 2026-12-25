//! What waits for the other devices to come back: what was written here since they were last told.

use super::ids::{self, Part};
use super::objects;
use super::snapshot;
use crate::db::Db;
use crate::device_sync::state::{ACTIONS, Kind};
use anyhow::Result;
use rusqlite::params;
use std::collections::BTreeSet;

/// What was written here since another device was last told of anything: the rows it is in.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Waiting {
    pub notes: Vec<i64>,
    pub meetings: Vec<String>,
    /// Actions of meetings where nothing else was written.
    pub actions: Vec<i64>,
}

impl Db {
    /// What was written here and that no other device was told of, once taken in. Nothing of what is
    /// confidential, which never leaves, nor of what is in the trash. Empty before the first exchange: what
    /// there is to say then is that nothing went yet.
    pub(crate) fn sync_waiting(&self) -> Result<Waiting> {
        let waiting = self.with_sync(|t, counters| {
            let told: i64 = t.query_row("SELECT coalesce(max(told), 0) FROM sync_peers", [], |r| r.get(0))?;
            let mut out = Waiting::default();
            if told == 0 {
                return Ok(out);
            }
            // The rest came from the others: not even read.
            let written = objects::select(
                t,
                "seq > ?1 AND here = 1 AND gone = 0 AND dying = 0 AND kind IN ('note', 'meeting') \
                 AND (instr(state, ?2) > 0 OR instr(state, ?3) > 0) ORDER BY seq",
                params![told, counters.writer.to_string(), counters.former_name()],
            )?;
            for known in written {
                let Some(id) = known.here_as() else { continue };
                let paths: Vec<&str> =
                    known.state.f.iter().filter(|(_, f)| !f.x && !f.p && counters.is_untold(f.s)).map(|(path, _)| path.as_str()).collect();
                if paths.is_empty() || !snapshot::is_live(t, known.kind, id)? || snapshot::is_locked(t, known.kind, id)? {
                    continue;
                }
                if known.kind == Kind::Note {
                    out.notes.extend(known.number());
                    continue;
                }
                let actions: Option<BTreeSet<&str>> =
                    paths.iter().map(|path| path.strip_prefix(ACTIONS).and_then(|rest| rest.split('/').next())).collect();
                match actions {
                    Some(actions) => {
                        for uid in actions {
                            out.actions.extend(ids::part_local(t, Part::Action, uid)?);
                        }
                    }
                    None => out.meetings.push(id.to_string()),
                }
            }
            Ok(out)
        })?;
        Ok(waiting.unwrap_or_default())
    }
}

#[cfg(test)]
mod tests {
    use super::super::meeting_testing::*;
    use super::super::testing::*;
    use super::*;

    fn waiting(d: &Device) -> Waiting {
        capture(d);
        d.sync_waiting().unwrap()
    }

    #[test]
    fn what_was_written_here_waits_until_another_device_is_told() {
        let (computer, phone) = pair();
        let held = meeting(&computer, "Cadrage Cygne", &["On garde le jeudi."]);
        summarize(&computer, &held, "# Cadrage", &["Jeudi"], &["Inès: Écrire à Karim", "Thomas: Relire"]);
        let other = meeting(&computer, "Point Hublot", &["Rien de neuf."]);
        note(&computer, "Brindille", "Trois écrans");
        // Linked, and nothing was exchanged yet.
        let alone = synced(9);
        note(&alone, "Écrite avant", "Une ligne");
        capture(&alone);
        assert_eq!(alone.sync_waiting().unwrap(), Waiting::default());
        sync(&computer, &phone);
        sync(&computer, &phone);
        assert_eq!(waiting(&phone), Waiting::default());

        let written = note(&phone, "Liste", "Du pain");
        let locked = note(&phone, "Privée", "Un secret");
        phone.set_memo_confidential(locked, true).unwrap();
        let thrown = note(&phone, "Brouillon", "Rien");
        ignore(phone.trash_memo(thrown).unwrap());
        let (here, renamed) = (phone.meeting_of(&computer, &held), phone.meeting_of(&computer, &other));
        let ticked = action(&phone, &here, "Écrire à Karim");
        phone.set_action_status(ticked, "done").unwrap();
        phone.rename_meeting(&renamed, "Point Hublot, suite").unwrap();
        assert_eq!(waiting(&phone), Waiting { notes: vec![written], meetings: vec![renamed.clone()], actions: vec![ticked] });
        // What the computer wrote meanwhile does not wait here.
        note(&computer, "Du bureau", "Une ligne");
        phone.read(&computer);
        assert_eq!(waiting(&phone).notes, [written]);
        computer.read(&phone);
        assert_eq!(waiting(&phone), Waiting::default());
        // Written in twice, and in one of its actions: one meeting.
        phone.set_action_status(ticked, "open").unwrap();
        phone.rename_meeting(&here, "Cadrage").unwrap();
        assert_eq!(waiting(&phone), Waiting { meetings: vec![here], ..Waiting::default() });
    }
}
