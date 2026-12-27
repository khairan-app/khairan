//! The devices of the group (`sync_devices`), exchanged like the rest: a device learns of a third one,
//! or of a new address, from any other.

use super::apply::{Values, Work};
use super::objects::Known;
use super::snapshot::{Snapshot, instant, text};
use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::Value;

/// The device `id`.
pub(super) fn read(t: &Connection, id: &str) -> rusqlite::Result<Option<Snapshot>> {
    t.prepare_cached(
        "SELECT added_at, key, name, type, addresses, port, removed_at, mirrors, asks, answers, level, ai FROM sync_devices WHERE id=?1",
    )?
    .query_row([id], |r| {
        let added: String = r.get(0)?;
        let mut s = Snapshot::of(&added, false);
        s.set("added", instant(&added));
        s.set("key", text(r.get(1)?));
        s.set("name", text(r.get(2)?));
        s.set("type", text(r.get(3)?));
        s.set("addresses", list(&r.get::<_, String>(4)?));
        s.set("port", r.get::<_, Option<u16>>(5)?.map_or(Value::Null, Value::from));
        if let Some(removed) = r.get::<_, Option<String>>(6)? {
            s.set_at("removed", instant(&removed), &removed);
        }
        s.set("mirrors", list(&r.get::<_, String>(7)?));
        s.set("asks", list(&r.get::<_, String>(8)?));
        s.set("answers", list(&r.get::<_, String>(9)?));
        s.set("level", r.get::<_, Option<i64>>(10)?.map_or(Value::Null, Value::from));
        let ai = r.get::<_, Option<String>>(11)?;
        s.set("ai", ai.and_then(|json| serde_json::from_str(&json).ok()).unwrap_or_default());
        Ok(s)
    })
    .optional()
}

/// A JSON list of the tables, none when it is empty.
fn list(json: &str) -> Value {
    match serde_json::from_str(json) {
        Ok(Value::Array(list)) if !list.is_empty() => Value::Array(list),
        _ => Value::Null,
    }
}

/// Writes `values` to the device `known` (its key was checked against its name when it was received).
pub(super) fn write(w: &mut Work<'_>, known: &mut Known, values: &Values) -> Result<()> {
    let t = w.t;
    if !known.here {
        let Some(key) = values.text("key").filter(|k| !k.is_empty()) else { return Ok(()) };
        let added = values.time("added").flatten().unwrap_or_else(crate::now_iso);
        // It is there already when this device joined by its code (`NewSync::host`).
        t.prepare_cached("INSERT INTO sync_devices (id, key, added_at) VALUES (?1, ?2, ?3) ON CONFLICT(id) DO NOTHING")?
            .execute([&known.uid, key, &added])?;
        known.arrived(known.uid.clone());
    }
    let json = |path: &str| values.get(path).map(|v| if v.is_null() { "[]".to_string() } else { v.to_string() });
    t.prepare_cached(
        "UPDATE sync_devices SET name=coalesce(?2, name), type=coalesce(?3, type), addresses=coalesce(?4, addresses), \
         port=CASE WHEN ?5 THEN ?6 ELSE port END, added_at=coalesce(?7, added_at), \
         removed_at=CASE WHEN ?8 THEN ?9 ELSE removed_at END, mirrors=coalesce(?10, mirrors), \
         asks=coalesce(?11, asks), answers=coalesce(?12, answers), level=coalesce(?13, level), \
         ai=CASE WHEN ?14 THEN ?15 ELSE ai END WHERE id=?1",
    )?
    .execute(params![
        known.uid,
        values.text("name"),
        values.text("type").filter(|kind| !kind.is_empty()),
        json("addresses"),
        values.has("port"),
        values.number("port").flatten(),
        values.time("added").flatten(),
        values.has("removed"),
        values.time("removed").flatten(),
        json("mirrors"),
        json("asks"),
        json("answers"),
        values.number("level").flatten(),
        values.has("ai"),
        values.get("ai").filter(|ai| !ai.is_null()).map(Value::to_string),
    ])?;
    w.out.devices = true;
    Ok(())
}
