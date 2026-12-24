//! What waits: what was written here for the other devices to come back, and what they deleted for the
//! user's answer, one by one.

use super::ids::{self, Part};
use super::objects;
use super::{meetings, snapshot};
use crate::db::Db;
use crate::device_sync::state::{ACTIONS, Kind};
use anyhow::Result;
use rusqlite::{Connection, params};
use std::collections::BTreeSet;

/// What was written here since another device was last told of anything: the rows it is in.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Waiting {
    pub notes: Vec<i64>,
    pub meetings: Vec<String>,
    /// Actions of meetings where nothing else was written.
    pub actions: Vec<i64>,
}

/// One of the things the other devices deleted, that is still here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HeldItem {
    pub kind: Kind,
    pub id: String,
    /// Empty for a note without a word.
    pub title: String,
    /// When a note was last written, or a meeting held. `None`: a project, a folder.
    pub at: Option<String>,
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

    /// What [`Db::sync_held`] counts, the last first.
    pub(crate) fn sync_held_items(&self) -> Result<Vec<HeldItem>> {
        let items = self.with_sync(|t, counters| if counters.held { Ok(held_items(t)?) } else { Ok(Vec::new()) })?;
        Ok(items.unwrap_or_default())
    }
}

fn held_items(t: &Connection) -> rusqlite::Result<Vec<HeldItem>> {
    t.prepare_cached(&format!(
        "SELECT * FROM (SELECT o.kind AS kind, m.id, coalesce(nullif(m.title, ''), m.first_line, '') AS title, m.updated_at AS at \
           FROM sync_objects o JOIN memos m ON m.id = CAST(o.local_id AS INTEGER) \
          WHERE o.kind = 'note' AND o.dying = 1 AND o.here = 1 AND m.deleted_at IS NULL \
         UNION ALL SELECT o.kind, m.id, coalesce(m.title, ''), m.started_at \
           FROM sync_objects o JOIN live_meetings m ON m.id = o.local_id \
          WHERE o.kind = 'meeting' AND o.dying = 1 AND o.here = 1 AND NOT {} \
         UNION ALL SELECT o.kind, p.id, p.name, NULL FROM sync_objects o JOIN projects p ON p.id = CAST(o.local_id AS INTEGER) \
          WHERE o.kind = 'project' AND o.dying = 1 AND o.here = 1 \
         UNION ALL SELECT o.kind, f.id, f.name, NULL FROM sync_objects o JOIN memo_folders f ON f.id = CAST(o.local_id AS INTEGER) \
          WHERE o.kind = 'folder' AND o.dying = 1 AND o.here = 1) \
         ORDER BY datetime(at) DESC, title",
        meetings::is_busy_sql("o.local_id")
    ))?
    .query_map([], |r| {
        let id: rusqlite::types::Value = r.get(1)?;
        let id = match id {
            rusqlite::types::Value::Integer(id) => id.to_string(),
            rusqlite::types::Value::Text(id) => id,
            _ => String::new(),
        };
        Ok(HeldItem { kind: Kind::parse(r.get_ref(0)?.as_str()?), id, title: r.get(2)?, at: r.get(3)? })
    })?
    .collect()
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
        ignore(phone.set_memo_confidential(locked, true).unwrap());
        let thrown = note(&phone, "Brouillon", "Rien");
        ignore(phone.trash_memo(thrown).unwrap());
        let (here, renamed) = (phone.meeting_of(&computer, &held), phone.meeting_of(&computer, &other));
        let ticked = action(&phone, &here, "Écrire à Karim");
        ignore(phone.set_action_status(ticked, "done").unwrap());
        phone.rename_meeting(&renamed, "Point Hublot, suite").unwrap();
        assert_eq!(waiting(&phone), Waiting { notes: vec![written], meetings: vec![renamed.clone()], actions: vec![ticked] });
        // What the computer wrote meanwhile does not wait here.
        note(&computer, "Du bureau", "Une ligne");
        phone.read(&computer);
        assert_eq!(waiting(&phone).notes, [written]);
        computer.read(&phone);
        assert_eq!(waiting(&phone), Waiting::default());
        // Written in twice, and in one of its actions: one meeting.
        ignore(phone.set_action_status(ticked, "open").unwrap());
        phone.rename_meeting(&here, "Cadrage").unwrap();
        assert_eq!(waiting(&phone), Waiting { meetings: vec![here], ..Waiting::default() });
    }

    #[test]
    fn what_is_held_is_named_the_last_first() {
        let (a, b) = pair();
        let notes: Vec<i64> = (0..30).map(|i| note(&a, &format!("Note {i:02}"), "Une ligne")).collect();
        let bare = note(&a, "", "Sans titre\nla suite");
        sync(&a, &b);
        let seventh = b.same(&a, Kind::Note, notes[7]).to_string();
        assert_eq!(b.sync_held_items().unwrap(), []);
        for &id in notes[..25].iter().chain([&bare]) {
            erase(&a, id);
        }
        b.read(&a);
        run(&b, "UPDATE memos SET updated_at='2026-12-01T08:00:00Z'", &[]);
        run(&b, "UPDATE memos SET updated_at='2026-12-01T09:30:00+01:00' WHERE title='Note 07'", &[]);
        let held = b.sync_held_items().unwrap();
        assert_eq!(held.len(), 26);
        assert_eq!((held[0].kind, held[0].id.as_str(), held[0].title.as_str()), (Kind::Note, seventh.as_str(), "Note 07"));
        assert!(held.iter().any(|item| item.title == "Sans titre"));
        b.sync_answer(false, "fr", &mut |_| {}).unwrap();
        assert_eq!(b.sync_held_items().unwrap(), []);
    }
}
