//! The references a note's body holds (`memo_links`), kept with every body write
//! (`docs/contracts.md` §9, Note references).

use super::Db;
use super::memos::{MemoStore, memo_store, not_deleted_memos};
use crate::inbound::links::{references, search_text};
use crate::model::{LinkKind, LinkRef, LinkStatus, ResolvedLink};
use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, Transaction};
use std::collections::{HashMap, HashSet};

/// The one rule of a confidential target, as an SQL condition on a reference of kind `kind` to
/// the address `target` (two SQL expressions: columns or parameters): a confidential meeting or
/// project, a confidential note (its flag or its project's: [`MEMO_CONFIDENTIAL`]), an extract of
/// a confidential meeting, and any action or decision address whose meeting is confidential,
/// whether that row exists or not. [`flag_links`] builds two statements from it, one for
/// [`spread_all`] and one for [`reindex_links`], so a reference the spread would flag is always
/// flagged when it is indexed. [`spread`] reads the same rule target by target
/// (`the_keyed_spread_flags_what_the_rule_says`).
///
/// Two forms of the same rule, which keep the same rows (`both_forms_of_the_rule_keep_the_same_rows`):
/// - `by_key == false`: each kind's set of confidential targets, built once per run of the
///   statement (one scan of each table), for every row at once ([`spread_all`]);
/// - `by_key == true`: each row's target looked up by its key (a few index lookups per row), for
///   the rows of one memo ([`reindex_links`]). The sets would cost a scan of every note at each
///   save, and of every note at each note of the one-time reindex (#1111).
///
/// A numeric id matches only its canonical text (`CAST(id AS TEXT) = target`), as in the sets.
fn secret_target(kind: &str, target: &str, by_key: bool) -> String {
    // The rows of `from` whose `id` is the target and that meet `condition`.
    let by_id = |from: &str, id: &str, condition: &str| {
        if by_key {
            format!(
                "EXISTS (SELECT 1 FROM {from} WHERE {id} = CAST({target} AS INTEGER) AND CAST({id} AS TEXT) = {target} AND {condition})"
            )
        } else {
            format!("{target} IN (SELECT CAST({id} AS TEXT) FROM {from} WHERE {condition})")
        }
    };
    // A confidential meeting whose id (text) is `id`.
    let meeting = |id: &str| {
        if by_key {
            format!("EXISTS (SELECT 1 FROM meetings WHERE id = {id} AND confidential <> 0)")
        } else {
            format!("{id} IN (SELECT id FROM meetings WHERE confidential <> 0)")
        }
    };
    format!(
        "(({kind}='meeting' AND {}) \
          OR ({kind}='project' AND {}) \
          OR ({kind}='note' AND {}) \
          OR ({kind}='extract' AND {}) \
          OR ({kind} IN ('action','decision') AND {}))",
        meeting(target),
        by_id("projects", "id", "confidential <> 0"),
        by_id("memos", "id", MEMO_CONFIDENTIAL),
        by_id("extracts e JOIN meetings m ON m.id = e.meeting_id", "e.id", "m.confidential <> 0"),
        meeting(&format!("substr({target}, 1, instr({target}, '/') - 1)")),
    )
}

/// The statement that flags the public references whose target is confidential by
/// [`secret_target`] (never a note's reference to itself): every row for [`spread_all`], or the rows
/// of one memo (`?1`) for [`reindex_links`]. Returns its SQL.
fn flag_links(one_memo: bool) -> &'static str {
    static ALL: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    static ONE: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    let sql = |filter: &str| {
        format!(
            "UPDATE memo_links SET confidential=1 WHERE confidential=0{filter} \
             AND NOT (kind='note' AND target = CAST(memo_id AS TEXT)) AND {}",
            secret_target("memo_links.kind", "memo_links.target", one_memo)
        )
    };
    if one_memo { ONE.get_or_init(|| sql(" AND memo_id=?1")) } else { ALL.get_or_init(|| sql("")) }
}

/// Whether the target of `r` is confidential: `None` when it does not exist. An action or a
/// decision answers with its meeting's flag (the row must belong to that meeting); a person is
/// never confidential, whatever the key (no lookup: migration 030's promise). [`reindex_links`]
/// then applies [`secret_target`], the rule of [`spread`], to the rows it wrote, so a reference
/// is never indexed public when the spread would flag it (an action or a decision of a
/// confidential meeting whose row is gone, for one).
pub(super) fn target_confidential(c: &Connection, r: &LinkRef) -> rusqlite::Result<Option<bool>> {
    let id = || r.target.parse::<i64>().ok();
    let by_id = |sql: &str| -> rusqlite::Result<Option<bool>> {
        match id() {
            Some(id) => c.prepare_cached(sql)?.query_row([id], |row| row.get(0)).optional(),
            None => Ok(None),
        }
    };
    match r.kind {
        LinkKind::Note => by_id(&format!("SELECT {MEMO_CONFIDENTIAL} FROM memos WHERE id=?1")),
        LinkKind::Project => by_id("SELECT confidential <> 0 FROM projects WHERE id=?1"),
        LinkKind::Extract => by_id("SELECT m.confidential <> 0 FROM extracts e JOIN meetings m ON m.id = e.meeting_id WHERE e.id=?1"),
        LinkKind::Meeting => {
            c.prepare_cached("SELECT confidential <> 0 FROM meetings WHERE id=?1")?.query_row([&r.target], |row| row.get(0)).optional()
        }
        LinkKind::Person => Ok((!r.target.is_empty()).then_some(false)),
        LinkKind::Action | LinkKind::Decision => {
            let table = if r.kind == LinkKind::Action { "actions" } else { "decisions" };
            let Some((meeting, row)) = r.target.split_once('/') else { return Ok(None) };
            let Ok(row) = row.parse::<i64>() else { return Ok(None) };
            c.prepare_cached(&format!(
                "SELECT m.confidential <> 0 FROM {table} a JOIN meetings m ON m.id = a.meeting_id WHERE a.id=?1 AND a.meeting_id=?2"
            ))?
            .query_row(rusqlite::params![row, meeting], |r| r.get(0))
            .optional()
        }
    }
}

type Key = (String, String, bool);

/// Whether the note of the current `memos` row is confidential: its own flag, or a confidential
/// project it is filed in (the rule of `PUBLIC_MEMO` in `db::memos`; the core keeps the flag in
/// line with the project, this is a second wall).
pub(super) const MEMO_CONFIDENTIAL: &str =
    "(confidential <> 0 OR EXISTS (SELECT 1 FROM projects p WHERE p.id = memos.project_id AND p.confidential <> 0))";

/// What [`reindex_memo`] did to the references of a memo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct LinkDiff {
    /// A `memo_links` row was added, removed, or had its `confidential` changed: the spread has
    /// something new to look at.
    pub changed: bool,
    /// One of the memo's rows is confidential now.
    pub any_confidential: bool,
}

/// Brings the derived data of a memo in line with `body`: `memo_bodies.search_body` (the body
/// without the addresses; written only when it differs) and `memo_links` (one row per distinct
/// `(kind, target, embed)` of the body; a row that did not change is not rewritten).
///
/// A row's `confidential` is the target's flag when it exists. For a missing target it is the row's
/// previous value, else the highest flag any note holds for it, else `0`: a reference to deleted
/// content stays as confidential as it was. Always `0` for a person and for a note citing itself.
pub(super) fn reindex_memo(t: &Transaction<'_>, memo_id: i64, body: &str) -> rusqlite::Result<LinkDiff> {
    index_search_text(t, memo_id, body)?;
    reindex_links(t, memo_id, body)
}

/// Brings `memo_bodies.search_body` in line with `body`; written only when it differs.
fn index_search_text(t: &Transaction<'_>, memo_id: i64, body: &str) -> rusqlite::Result<()> {
    t.prepare_cached("UPDATE memo_bodies SET search_body=?2 WHERE memo_id=?1 AND search_body <> ?2")?
        .execute(rusqlite::params![memo_id, search_text(body)])?;
    Ok(())
}

/// [`reindex_memo`] but `search_body`, for a caller that has just written it with the body.
/// The note's wikilinks and embedded files are indexed with them (`memo_wikilinks`,
/// `memo_embeds`), and are no part of the diff.
pub(super) fn reindex_links(t: &Transaction<'_>, memo_id: i64, body: &str) -> rusqlite::Result<LinkDiff> {
    super::wikilinks::index_wikilinks(t, memo_id, body)?;
    super::embeds::index_embeds(t, memo_id, body)?;
    let mut seen: HashSet<Key> = HashSet::new();
    let mut want: Vec<(Key, LinkRef)> = Vec::new();
    for r in references(body) {
        let key = (r.link.kind.as_str().to_string(), r.link.target.clone(), r.embed);
        if seen.insert(key.clone()) {
            want.push((key, r.link));
        }
    }
    let mut have: HashMap<Key, bool> = HashMap::new();
    {
        let mut st = t.prepare_cached("SELECT kind, target, embed, confidential FROM memo_links WHERE memo_id=?1")?;
        let rows = st
            .query_map([memo_id], |r| Ok(((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, bool>(2)?), r.get::<_, bool>(3)?)))?;
        for row in rows {
            let (k, v) = row?;
            have.insert(k, v);
        }
    }
    // One lookup per distinct target (a link and an embed of the same target share it).
    let mut flags: HashMap<(&str, &str), Option<bool>> = HashMap::new();
    let mut diff = LinkDiff { changed: false, any_confidential: false };
    for (key, link) in &want {
        let confidential = if link.kind == LinkKind::Person || (link.kind == LinkKind::Note && link.target == memo_id.to_string()) {
            false
        } else {
            let found = match flags.get(&(key.0.as_str(), key.1.as_str())) {
                Some(f) => *f,
                None => {
                    let f = target_confidential(t, link)?;
                    flags.insert((key.0.as_str(), key.1.as_str()), f);
                    f
                }
            };
            match found {
                Some(c) => c,
                None => match have.get(key) {
                    Some(&previous) => previous,
                    None => {
                        t.prepare_cached("SELECT COALESCE(MAX(confidential), 0) FROM memo_links WHERE kind=?1 AND target=?2")?
                            .query_row([&key.0, &key.1], |r| r.get::<_, i64>(0))?
                            != 0
                    }
                },
            }
        };
        diff.any_confidential |= confidential;
        match have.get(key) {
            Some(&c) if c == confidential => {}
            Some(_) => {
                t.prepare_cached("UPDATE memo_links SET confidential=?5 WHERE memo_id=?1 AND kind=?2 AND target=?3 AND embed=?4")?
                    .execute(rusqlite::params![memo_id, key.0, key.1, key.2, confidential])?;
                diff.changed = true;
            }
            None => {
                t.prepare_cached("INSERT INTO memo_links (memo_id, kind, target, embed, confidential) VALUES (?1,?2,?3,?4,?5)")?
                    .execute(rusqlite::params![memo_id, key.0, key.1, key.2, confidential])?;
                diff.changed = true;
            }
        }
    }
    for key in have.keys().filter(|k| !seen.contains(*k)) {
        t.prepare_cached("DELETE FROM memo_links WHERE memo_id=?1 AND kind=?2 AND target=?3 AND embed=?4")?
            .execute(rusqlite::params![memo_id, key.0, key.1, key.2])?;
        diff.changed = true;
    }
    // The rule of the spread, on this memo's rows: what it would flag is flagged now.
    if t.prepare_cached(flag_links(true))?.execute([memo_id])? > 0 {
        diff.changed = true;
        diff.any_confidential = true;
    }
    Ok(diff)
}

/// Marks confidential the references to the extracts of a meeting, before they are deleted with it
/// becoming confidential: once the rows are gone, nothing else could tell. Returns the notes holding
/// the rows it flagged: [`spread`] must start from them ([`Seeds::memos`]).
pub(super) fn mark_extracts_of(t: &Transaction<'_>, meeting_id: &str) -> rusqlite::Result<Vec<i64>> {
    t.prepare_cached(
        "UPDATE memo_links SET confidential=1 WHERE confidential=0 AND kind='extract' \
         AND target IN (SELECT CAST(id AS TEXT) FROM extracts WHERE meeting_id=?1) RETURNING memo_id",
    )?
    .query_map([meeting_id], |r| r.get(0))?
    .collect()
}

/// What a transaction may have made confidential: where [`spread`] starts. Each write that can make
/// [`secret_target`] true for a reference, or add a reference it is true for, names what it changed
/// (see [`spread`]); naming more than changed only costs a few index lookups.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(super) struct Seeds {
    /// Notes whose references changed, or that may have become confidential (their flag, or their
    /// project's).
    pub memos: Vec<i64>,
    /// Meetings that may have become confidential (made or created so).
    pub meetings: Vec<String>,
    /// Projects that may have become confidential (made or created so), or that notes or meetings
    /// joined: when one is confidential, its notes and meetings are seeds too.
    pub projects: Vec<i64>,
}

impl Seeds {
    pub(super) fn memo(id: i64) -> Seeds {
        Seeds { memos: vec![id], ..Default::default() }
    }

    pub(super) fn meeting(id: &str) -> Seeds {
        Seeds { meetings: vec![id.to_string()], ..Default::default() }
    }

    pub(super) fn project(id: i64) -> Seeds {
        Seeds { projects: vec![id], ..Default::default() }
    }
}

/// Flags the public references selected by `filter` (on the `memo_links_target` index: `kind` and
/// `target`), never a note's reference to itself. Returns the notes holding the rows it flagged.
fn flag_citers(t: &Connection, filter: &str, params: impl rusqlite::Params) -> rusqlite::Result<Vec<i64>> {
    t.prepare_cached(&format!(
        "UPDATE memo_links SET confidential=1 WHERE {filter} AND confidential=0 \
         AND NOT (kind='note' AND target = CAST(memo_id AS TEXT)) RETURNING memo_id"
    ))?
    .query_map(params, |r| r.get(0))?
    .collect()
}

/// Flags the public references to a confidential meeting `id`: the meeting, its extracts, and any
/// action or decision address of it (the part before the first `/` is `id`, row or not). Returns
/// the notes holding the rows it flagged; nothing when the meeting is not confidential.
fn flag_meeting_citers(t: &Connection, id: &str) -> rusqlite::Result<Vec<i64>> {
    let secret = t
        .prepare_cached("SELECT confidential <> 0 FROM meetings WHERE id=?1")?
        .query_row([id], |r| r.get::<_, bool>(0))
        .optional()?
        .unwrap_or(false);
    if !secret {
        return Ok(Vec::new());
    }
    let mut citers = flag_citers(t, "kind='meeting' AND target=?1", [id])?;
    let extracts: Vec<String> = t
        .prepare_cached("SELECT CAST(id AS TEXT) FROM extracts WHERE meeting_id=?1")?
        .query_map([id], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    for e in extracts {
        citers.extend(flag_citers(t, "kind='extract' AND target=?1", [e])?);
    }
    // The rule reads `substr(target, 1, instr(target, '/') - 1) = id`: for an id without `/`, the
    // targets that start with `id/` (a range of the index, `/` being followed by `0`), checked
    // again by the rule itself. An empty id also matches a target without `/` (a whole scan of the
    // kind, for an id the core never gives).
    let part = "substr(target, 1, instr(target, '/') - 1) = ?2";
    for kind in ["action", "decision"] {
        if id.is_empty() {
            citers.extend(flag_citers(t, &format!("kind=?1 AND {part}"), rusqlite::params![kind, id])?);
        } else {
            citers.extend(flag_citers(
                t,
                &format!("kind=?1 AND target >= ?3 AND target < ?4 AND {part}"),
                rusqlite::params![kind, id, format!("{id}/"), format!("{id}0")],
            )?);
        }
    }
    Ok(citers)
}

/// The one rule of confidentiality by reference: a note that cites confidential content is
/// confidential. Starting from `seeds`, flags the references whose target is confidential by
/// [`secret_target`] (a meeting, a project, another note, an extract, an action or a decision of a
/// confidential meeting), then the notes holding such a reference, then the references to those
/// notes, and so on: a note made confidential this way makes its own citers confidential. Each
/// step is a lookup on the `memo_links_target` index or on a note's own rows: the work follows what
/// changed, never the number of references (#1147). Flags only go from 0 to 1, and a note's citers
/// are looked up once, so it ends, cycles included; a note citing itself is never its own reason.
/// Never makes anything public. Returns the notes it flagged, by id; each one's revision goes up by
/// one (a note is flagged once).
///
/// The invariant: after every committed transaction, running the whole rule again ([`spread_all`])
/// changes nothing (`core::links_tests::every_write_leaves_nothing_to_spread`). So every write that
/// can make [`secret_target`] true for a reference, or add a reference it is true for, runs it
/// before it commits, with what it changed as [`Seeds`]:
/// - [`Db::withdraw`]: a meeting made confidential (or public), a project's settings (made
///   confidential), a meeting moved between projects or joining its series' project, meeting and
///   project deletions, project merges: the meetings made confidential, the projects made
///   confidential, gone, or that lost a meeting (a merge's target), the notes made confidential, and
///   those holding a reference to an extract flagged before its deletion ([`mark_extracts_of`]);
/// - a project created confidential (`projects::insert_project`: `insert_project_with`, so a
///   template's `import_project`, and a shared project's import): the project;
/// - a meeting created confidential (`Db::insert_meeting`, a shared meeting's import in
///   `shares::create`, a recording's import): its id is never one a note cites as a meeting, but an
///   action or a decision address may already name it. These creations return whether notes were
///   flagged, and the core then says [`crate::events::MemosChanged::many`];
/// - [`Db::insert_memo_flagging`], when the new note is confidential (a note may cite its id
///   ahead) or one of its references is ([`LinkDiff::any_confidential`]): the note;
/// - [`Db::update_memo`], when the note's references changed ([`LinkDiff::changed`], the body's
///   or the recheck of `set_memo_confidential`'s) or the note became confidential (its flag, or
///   its project's: a move or the confidential switch): the note.
///
/// [`reindex_all`] (the one-time fill and `reindex_all_memos`) runs [`spread_all`].
///
/// Each of these writes hands the notes it made confidential, the flagged ones and any its own
/// change made so, to `privacy::memos_withdrawn` in the same transaction (their jobs, the notes'
/// revision, the sessions that may hold them), and returns their ids so that the core stops their
/// runs (`Inner::stop_runs`): never a mere "some notes changed".
///
/// Nothing else can make the rule true: making something public, deleting a note (its id is never
/// given again), a public project or meeting created, a title, a body whose references are the
/// same, tags, an extract (never made in a confidential meeting).
pub(super) fn spread(t: &Connection, seeds: &Seeds) -> rusqlite::Result<Vec<i64>> {
    let mut memos: Vec<i64> = seeds.memos.clone();
    let mut meetings: Vec<String> = seeds.meetings.clone();
    for &p in &seeds.projects {
        let secret = t
            .prepare_cached("SELECT confidential <> 0 FROM projects WHERE id=?1")?
            .query_row([p], |r| r.get::<_, bool>(0))
            .optional()?
            .unwrap_or(false);
        if secret {
            memos.extend(flag_citers(t, "kind='project' AND target=?1", [p.to_string()])?);
            let mut st = t.prepare_cached("SELECT id FROM memos WHERE project_id=?1")?;
            memos.extend(st.query_map([p], |r| r.get::<_, i64>(0))?.collect::<rusqlite::Result<Vec<_>>>()?);
            let mut st = t.prepare_cached("SELECT id FROM meetings WHERE project_id=?1")?;
            meetings.extend(st.query_map([p], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?);
        }
    }
    let mut seen_meetings: HashSet<String> = HashSet::new();
    for m in meetings {
        if seen_meetings.insert(m.clone()) {
            memos.extend(flag_meeting_citers(t, &m)?);
        }
    }
    let mut flagged = Vec::new();
    // The confidential notes whose citers were looked up.
    let mut cited: HashSet<i64> = HashSet::new();
    while let Some(id) = memos.pop() {
        let made = t
            .prepare_cached(
                "UPDATE memos SET confidential=1, revision=revision+1 WHERE id=?1 AND confidential=0 \
                 AND EXISTS (SELECT 1 FROM memo_links WHERE memo_id=?1 AND confidential=1) RETURNING id",
            )?
            .query_row([id], |r| r.get::<_, i64>(0))
            .optional()?;
        flagged.extend(made);
        if cited.contains(&id) {
            continue;
        }
        let secret = t
            .prepare_cached(&format!("SELECT {MEMO_CONFIDENTIAL} FROM memos WHERE id=?1"))?
            .query_row([id], |r| r.get::<_, bool>(0))
            .optional()?
            .unwrap_or(false);
        if secret {
            cited.insert(id);
            memos.extend(flag_citers(t, "kind='note' AND target=?1", [id.to_string()])?);
        }
    }
    flagged.sort_unstable();
    Ok(flagged)
}

/// [`spread`] from everything: the whole rule on every reference and every note, until no note
/// changes. Reads every row of `memo_links` at each pass: only for [`reindex_all`], which rewrites
/// them all anyway, and for the tests of the invariant.
pub(super) fn spread_all(t: &Connection) -> rusqlite::Result<Vec<i64>> {
    let mut flagged = Vec::new();
    loop {
        t.prepare_cached(flag_links(false))?.execute([])?;
        let ids: Vec<i64> = t
            .prepare_cached(
                "UPDATE memos SET confidential=1, revision=revision+1 WHERE confidential=0 \
                 AND id IN (SELECT memo_id FROM memo_links WHERE confidential=1) RETURNING id",
            )?
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        if ids.is_empty() {
            flagged.sort_unstable();
            return Ok(flagged);
        }
        flagged.extend(ids);
    }
}

/// What keeps the memo `memo_id` from going public: the labels (unescaped, in text order, without
/// repeats) of the references of `body` whose row is confidential. An empty label is replaced by
/// the target's current title; the `bool` says some reference had neither (never named by its
/// address).
pub(super) fn confidential_labels(t: &Transaction<'_>, memo_id: i64, body: &str) -> rusqlite::Result<(Vec<String>, bool)> {
    let secret: HashSet<Key> = t
        .prepare_cached("SELECT kind, target, embed FROM memo_links WHERE memo_id=?1 AND confidential=1")?
        .query_map([memo_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    if secret.is_empty() {
        return Ok((Vec::new(), false));
    }
    let cited: Vec<_> = references(body)
        .into_iter()
        .filter(|r| secret.contains(&(r.link.kind.as_str().to_string(), r.link.target.clone(), r.embed)))
        .collect();
    let unlabelled: Vec<LinkRef> = cited.iter().filter(|r| r.label.trim().is_empty()).map(|r| r.link.clone()).collect();
    let titles: HashMap<LinkRef, String> = if unlabelled.is_empty() {
        HashMap::new()
    } else {
        unlabelled.iter().cloned().zip(lookup(t, &unlabelled)?).filter_map(|(r, l)| Some((r, non_empty(l.title)?))).collect()
    };
    let mut seen: HashSet<String> = HashSet::new();
    let mut labels: Vec<String> = Vec::new();
    let mut unnamed = false;
    for r in cited {
        let name = if r.label.trim().is_empty() { titles.get(&r.link).cloned() } else { Some(r.label) };
        match name {
            Some(name) => {
                if seen.insert(name.clone()) {
                    labels.push(name);
                }
            }
            None => unnamed = true,
        }
    }
    Ok((labels, unnamed))
}

/// Something a note can cite, as [`Db::link_candidates`] reads it; the core picks and ranks
/// (`find_link_targets`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Candidate {
    pub kind: LinkKind,
    pub target: String,
    /// A note's [`crate::export::memo_text_title`], a meeting's title, an extract's title else its
    /// first sentence cut to 120 characters, an action's or a decision's text, a project's name.
    /// `None` when there is none: the core puts the kind's own fallback.
    pub title: Option<String>,
    /// As in [`crate::model::LinkTarget::date`].
    pub date: Option<String>,
    /// The title of the meeting of an extract, an action or a decision (`None`: untitled).
    pub meeting: Option<String>,
    /// The project of a note, or of the meeting (of an extract, action or decision); `None` for a
    /// project.
    pub project_id: Option<i64>,
    pub confidential: bool,
    /// A note's creation date, for the title of a note with neither title nor text
    /// ([`crate::export::dated_note_title`]); `None` for the other kinds.
    pub created_at: Option<String>,
    /// The match the database found (`0` exact, `1` one typo): for a note, `steno_link_score` on
    /// its stored title key (the key of a note with neither title nor text holds its dated title in
    /// both languages, which the title shown does not); for the other kinds, `steno_link_match` on
    /// their label. `None` only for a person, which the core scores.
    pub score: Option<u8>,
}

/// What [`Db::link_candidates`] reads of an extract, an action or a decision: its meeting.
const MEETING_OF: &str = "m.started_at, m.title, m.project_id, m.confidential <> 0";

fn of_meeting(kind: LinkKind, target: String, title: Option<String>, r: &rusqlite::Row<'_>, at: usize) -> rusqlite::Result<Candidate> {
    Ok(Candidate {
        kind,
        target,
        title,
        date: r.get(at)?,
        meeting: r.get(at + 1)?,
        project_id: r.get(at + 2)?,
        confidential: r.get(at + 3)?,
        created_at: None,
        score: None,
    })
}

/// An action's or a decision's text as a title: `None` when it is empty, so the label is shown.
fn non_empty(text: Option<String>) -> Option<String> {
    text.filter(|t| !t.trim().is_empty())
}

/// How well a row's label matches the typed query, as an SQL expression: `?2` is the query, `?4`
/// whether it has no word (then `0` for every row, and the label, which may read a sentence, is
/// not computed for it).
fn match_of(label: &str) -> String {
    format!("CASE WHEN ?4 THEN 0 ELSE steno_link_match(?2, {label}) END")
}

/// The candidates of one kind, at most `limit`, filtered and ranked by the database the way the
/// core ranks them (`find_link_targets`): those whose label matches `query` (every kind's own
/// title, with the fallback the core gives an untitled one), those of the project `project_id`
/// first, then exact matches, then the most recent. An old target is found as well as a recent
/// one; nothing that does not match is read. Notes are scored on their stored title key
/// (`steno_link_score`), the other kinds on their label (`steno_link_match`).
fn candidates_of(
    c: &Connection,
    kind: LinkKind,
    limit: i64,
    query: &str,
    project_id: Option<i64>,
    lang: &str,
) -> rusqlite::Result<Vec<Candidate>> {
    let empty = crate::core::LinkQuery::new(query).is_empty();
    let score = |r: &rusqlite::Row<'_>, at: usize| r.get::<_, Option<u8>>(at);
    match kind {
        LinkKind::Note => {
            // Filtered and ranked on the stored `title_key`, titled from the stored `first_line`:
            // no body is read. Only the app asks (a database opened to write: migrated and filled).
            // `coalesce(… = ?3, 0)`: no project asked for puts no note first.
            // An empty query matches every note: ranked first on the id alone, then the `limit`
            // rows read, so the columns and the confidentiality are not computed for all of them,
            // nor the score (`LinkQuery::score` gives 0 to every titled note).
            let sql = if empty {
                format!(
                    "WITH ranked AS (\
                       SELECT id, coalesce(project_id = ?3, 0) AS here, unixepoch(updated_at) AS at FROM memos \
                       WHERE deleted_at IS NULL AND title_key IS NOT NULL \
                       ORDER BY here DESC, at DESC, id DESC LIMIT ?1) \
                     SELECT memos.id, title, first_line, created_at, updated_at, project_id, {MEMO_CONFIDENTIAL}, 0 \
                     FROM ranked JOIN memos ON memos.id = ranked.id \
                     ORDER BY ranked.here DESC, ranked.at DESC, ranked.id DESC"
                )
            } else {
                format!(
                    "SELECT id, title, first_line, created_at, updated_at, project_id, {MEMO_CONFIDENTIAL}, \
                       steno_link_score(?2, title_key) AS score \
                     FROM memos WHERE deleted_at IS NULL AND steno_link_score(?2, title_key) IS NOT NULL \
                     ORDER BY coalesce(project_id = ?3, 0) DESC, score, unixepoch(updated_at) DESC, id DESC LIMIT ?1"
                )
            };
            let mut st = c.prepare_cached(&sql)?;
            let rows = st.query_map(rusqlite::params![limit, query, project_id], |r| {
                let (title, first_line): (String, String) = (r.get(1)?, r.get(2)?);
                Ok(Candidate {
                    kind,
                    target: r.get::<_, i64>(0)?.to_string(),
                    title: crate::export::memo_stored_title(&title, &first_line),
                    created_at: Some(r.get(3)?),
                    date: r.get(4)?,
                    meeting: None,
                    project_id: r.get(5)?,
                    confidential: r.get(6)?,
                    score: score(r, 7)?,
                })
            })?;
            rows.collect()
        }
        LinkKind::Meeting => {
            // An untitled meeting is matched on the title the core shows it with.
            let mut st = c.prepare_cached(&format!(
                "SELECT id, title, started_at, project_id, confidential <> 0, {} AS score FROM live_meetings \
                 WHERE score IS NOT NULL \
                 ORDER BY coalesce(project_id = ?3, 0) DESC, score, unixepoch(started_at) DESC, id DESC LIMIT ?1",
                match_of("coalesce(title, ?5)")
            ))?;
            let fallback = crate::report::meeting_title_of(None, lang);
            let rows = st.query_map(rusqlite::params![limit, query, project_id, empty, fallback], |r| {
                Ok(Candidate {
                    kind,
                    target: r.get(0)?,
                    title: r.get(1)?,
                    date: r.get(2)?,
                    meeting: None,
                    project_id: r.get(3)?,
                    confidential: r.get(4)?,
                    created_at: None,
                    score: score(r, 5)?,
                })
            })?;
            rows.collect()
        }
        LinkKind::Extract => {
            // The first sentence as the extract reads it (`db::extracts`): its pointers, else, for
            // an extract that has none, its time range. Read only for an extract without title.
            let first = format!(
                "CASE WHEN trim(COALESCE(e.title, '')) = '' THEN COALESCE( \
                   (SELECT s.text FROM extract_segments x JOIN live_segments s ON s.id = x.segment_id \
                     WHERE x.extract_id = e.id AND s.private = 0 AND s.is_echo = 0 {order} LIMIT 1), \
                   (SELECT s.text FROM live_segments s \
                     WHERE NOT EXISTS (SELECT 1 FROM extract_segments x WHERE x.extract_id = e.id) \
                       AND s.meeting_id = e.meeting_id AND s.private = 0 AND s.is_echo = 0 AND s.t0 IS NOT NULL \
                       AND s.t0 >= e.t0 - ?6 AND COALESCE(s.t1, s.t0) <= e.t1 + ?6 {order} LIMIT 1)) END",
                order = super::extracts::SENTENCE_ORDER,
            );
            // Matched on what the core shows: its title, else its first sentence, else « Extrait ».
            let label = format!("CASE WHEN trim(COALESCE(e.title, '')) = '' THEN COALESCE(nullif(trim({first}), ''), ?5) ELSE e.title END");
            let mut st = c.prepare_cached(&format!(
                "SELECT e.id, e.title, {first}, {MEETING_OF}, {} AS score \
                 FROM live_extracts e JOIN live_meetings m ON m.id = e.meeting_id \
                 WHERE score IS NOT NULL \
                 ORDER BY coalesce(m.project_id = ?3, 0) DESC, score, unixepoch(m.started_at) DESC, e.id DESC LIMIT ?1",
                match_of(&label)
            ))?;
            let fallback = crate::i18n::tr(lang, "Extrait", "Extract");
            let params = rusqlite::params![limit, query, project_id, empty, fallback, super::extracts::RANGE_SLACK_S];
            let rows = st.query_map(params, |r| {
                let title = r.get::<_, Option<String>>(1)?.filter(|t| !t.trim().is_empty());
                let first = r
                    .get::<_, Option<String>>(2)?
                    .map(|s| crate::text::truncate(&s, crate::core::MAX_TITLE_CHARS))
                    .filter(|s| !s.is_empty());
                let mut candidate = of_meeting(kind, r.get::<_, i64>(0)?.to_string(), title.or(first), r, 3)?;
                candidate.score = score(r, 7)?;
                Ok(candidate)
            })?;
            rows.collect()
        }
        LinkKind::Action | LinkKind::Decision => {
            let table = if kind == LinkKind::Action { "actions" } else { "decisions" };
            let mut st = c.prepare_cached(&format!(
                "SELECT a.meeting_id, a.id, a.text, {MEETING_OF}, {} AS score \
                 FROM live_{table} a JOIN live_meetings m ON m.id = a.meeting_id \
                 WHERE score IS NOT NULL \
                 ORDER BY coalesce(m.project_id = ?3, 0) DESC, score, unixepoch(m.started_at) DESC, a.id DESC LIMIT ?1",
                match_of("a.text")
            ))?;
            let rows = st.query_map(rusqlite::params![limit, query, project_id, empty], |r| {
                let target = format!("{}/{}", r.get::<_, String>(0)?, r.get::<_, i64>(1)?);
                let mut candidate = of_meeting(kind, target, non_empty(r.get(2)?), r, 3)?;
                candidate.score = score(r, 7)?;
                Ok(candidate)
            })?;
            rows.collect()
        }
        LinkKind::Project => {
            let mut st = c.prepare_cached(&format!(
                "SELECT id, name, confidential <> 0, {} AS score FROM projects \
                 WHERE score IS NOT NULL \
                 ORDER BY coalesce(id = ?3, 0) DESC, score, COALESCE(updated_at, created_at) DESC, id DESC LIMIT ?1",
                match_of("name")
            ))?;
            let rows = st.query_map(rusqlite::params![limit, query, project_id, empty], |r| {
                Ok(Candidate {
                    kind,
                    target: r.get::<_, i64>(0)?.to_string(),
                    title: Some(r.get(1)?),
                    date: None,
                    meeting: None,
                    project_id: None,
                    confidential: r.get(2)?,
                    created_at: None,
                    score: score(r, 3)?,
                })
            })?;
            rows.collect()
        }
        // People come from the names the meetings hold, merges applied (`core::people`).
        LinkKind::Person => Ok(Vec::new()),
    }
}

/// What one query found of a target that exists.
struct Seen {
    title: Option<String>,
    date: Option<String>,
    meeting_id: Option<String>,
    segment_id: Option<i64>,
    confidential: bool,
    /// An action's status (#1097).
    done: Option<bool>,
}

/// A JSON array to read with `json_each`.
fn json_of<T: serde::Serialize>(items: &[T]) -> rusqlite::Result<String> {
    serde_json::to_string(items).map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))
}

/// The targets of `kind` among `refs`, without repeats.
fn targets_of(refs: &[LinkRef], kind: LinkKind) -> Vec<&str> {
    let mut v: Vec<&str> = refs.iter().filter(|r| r.kind == kind).map(|r| r.target.as_str()).collect();
    v.sort_unstable();
    v.dedup();
    v
}

/// The numeric ids among `targets` (`<id>`, or the part after the `/` of an action or a decision).
fn ids_of(targets: &[&str], after_slash: bool) -> Vec<i64> {
    targets
        .iter()
        .filter_map(|t| if after_slash { t.rsplit_once('/').map(|(_, id)| id) } else { Some(*t) }.and_then(|id| id.parse().ok()))
        .collect()
}

/// Whether `text` (a notepad line) cites something confidential, in the trash or not. Of what is gone, its
/// meeting says so, or a note that cites it too.
pub(super) fn cites_confidential(c: &Connection, text: &str) -> rusqlite::Result<bool> {
    for link in references(text).into_iter().map(|r| r.link) {
        let known = match (target_confidential(c, &link)?, link.kind, link.target.split_once('/')) {
            (None, LinkKind::Action | LinkKind::Decision, Some((meeting, _))) => {
                target_confidential(c, &LinkRef { kind: LinkKind::Meeting, target: meeting.to_string() })?
            }
            (known, ..) => known,
        };
        let secret = match known {
            Some(secret) => secret,
            None => c
                .prepare_cached("SELECT EXISTS (SELECT 1 FROM memo_links WHERE kind=?1 AND target=?2 AND confidential <> 0)")?
                .query_row([link.kind.as_str(), link.target.as_str()], |r| r.get(0))?,
        };
        if secret {
            return Ok(true);
        }
    }
    Ok(false)
}

/// [`Db::lookup_links`] on one connection: one query per kind, none per link.
/// Whether `text` (a notepad line) cites something confidential now, or gone: the rule of
/// [`crate::export::hide_confidential_references`], read on this connection.
pub(super) fn cites_hidden(c: &Connection, text: &str) -> rusqlite::Result<bool> {
    let refs: Vec<LinkRef> = references(text).into_iter().map(|r| r.link).filter(|l| l.kind != LinkKind::Person).collect();
    if refs.is_empty() {
        return Ok(false);
    }
    Ok(lookup(c, &refs)?.iter().any(|r| r.confidential || r.status == LinkStatus::Deleted))
}

fn lookup(c: &Connection, refs: &[LinkRef]) -> rusqlite::Result<Vec<ResolvedLink>> {
    let mut seen: HashMap<(LinkKind, String), Seen> = HashMap::new();

    let notes = targets_of(refs, LinkKind::Note);
    if !notes.is_empty() {
        // The stored first line, for a note without title (a title is stored trimmed): no body is
        // read. A database `steno mcp` opened read-only and that the app has not filled yet
        // ([`MemoStore`]) has no first line to read: its body is, only when the title is empty.
        let store = memo_store(c)?;
        let text = match store {
            MemoStore::Current => "first_line",
            MemoStore::Unfilled => "CASE WHEN title = '' THEN (SELECT body FROM memo_bodies WHERE memo_id = memos.id) END",
            MemoStore::Legacy => "CASE WHEN title = '' THEN body END",
        };
        let not_deleted = not_deleted_memos(c)?;
        let mut st = c.prepare(&format!(
            "SELECT id, title, {text}, updated_at, {MEMO_CONFIDENTIAL} \
             FROM memos WHERE id IN (SELECT value FROM json_each(?1)){not_deleted}"
        ))?;
        let rows = st.query_map([json_of(&ids_of(&notes, false))?], |r| {
            let (title, text): (String, Option<String>) = (r.get(1)?, r.get(2)?);
            Ok((
                r.get::<_, i64>(0)?.to_string(),
                Seen {
                    title: match store {
                        MemoStore::Current => crate::export::memo_stored_title(&title, text.as_deref().unwrap_or_default()),
                        MemoStore::Unfilled | MemoStore::Legacy => {
                            crate::export::memo_text_title(&title, text.as_deref().unwrap_or_default())
                        }
                    },
                    date: r.get(3)?,
                    meeting_id: None,
                    segment_id: None,
                    confidential: r.get(4)?,
                    done: None,
                },
            ))
        })?;
        for row in rows {
            let (id, s) = row?;
            seen.insert((LinkKind::Note, id), s);
        }
    }

    let projects = targets_of(refs, LinkKind::Project);
    if !projects.is_empty() {
        let mut st = c.prepare("SELECT id, name, confidential <> 0 FROM projects WHERE id IN (SELECT value FROM json_each(?1))")?;
        let rows = st.query_map([json_of(&ids_of(&projects, false))?], |r| {
            Ok((
                r.get::<_, i64>(0)?.to_string(),
                Seen { title: Some(r.get(1)?), date: None, meeting_id: None, segment_id: None, confidential: r.get(2)?, done: None },
            ))
        })?;
        for row in rows {
            let (id, s) = row?;
            seen.insert((LinkKind::Project, id), s);
        }
    }

    // The meetings cited, and those of the actions and decisions cited.
    let (actions, decisions) = (targets_of(refs, LinkKind::Action), targets_of(refs, LinkKind::Decision));
    let mut meeting_ids: Vec<&str> = targets_of(refs, LinkKind::Meeting);
    meeting_ids.extend(actions.iter().chain(&decisions).filter_map(|t| t.split_once('/').map(|(m, _)| m)));
    meeting_ids.sort_unstable();
    meeting_ids.dedup();
    let mut meetings: HashMap<String, (Option<String>, String, bool)> = HashMap::new();
    if !meeting_ids.is_empty() {
        let mut st =
            c.prepare("SELECT id, title, started_at, confidential <> 0 FROM live_meetings WHERE id IN (SELECT value FROM json_each(?1))")?;
        let rows = st.query_map([json_of(&meeting_ids)?], |r| Ok((r.get::<_, String>(0)?, (r.get(1)?, r.get(2)?, r.get(3)?))))?;
        for row in rows {
            let (id, m) = row?;
            meetings.insert(id, m);
        }
    }
    for t in targets_of(refs, LinkKind::Meeting) {
        if let Some((title, date, confidential)) = meetings.get(t) {
            let s = Seen {
                title: title.clone(),
                date: Some(date.clone()),
                meeting_id: Some(t.to_string()),
                segment_id: None,
                confidential: *confidential,
                done: None,
            };
            seen.insert((LinkKind::Meeting, t.to_string()), s);
        }
    }

    let extracts = targets_of(refs, LinkKind::Extract);
    if !extracts.is_empty() {
        // The first sentence as the extract reads it (`db::extracts`): its pointers, else, for an
        // extract that has none, its time range.
        let mut st = c.prepare(&format!(
            "SELECT e.id, e.title, e.meeting_id, m.started_at, m.confidential <> 0, COALESCE( \
               (SELECT s.id FROM extract_segments x JOIN live_segments s ON s.id = x.segment_id \
                 WHERE x.extract_id = e.id AND s.private = 0 AND s.is_echo = 0 {order} LIMIT 1), \
               (SELECT s.id FROM live_segments s \
                 WHERE NOT EXISTS (SELECT 1 FROM extract_segments x WHERE x.extract_id = e.id) \
                   AND s.meeting_id = e.meeting_id AND s.private = 0 AND s.is_echo = 0 AND s.t0 IS NOT NULL \
                   AND s.t0 >= e.t0 - ?2 AND COALESCE(s.t1, s.t0) <= e.t1 + ?2 {order} LIMIT 1)) \
             FROM live_extracts e JOIN live_meetings m ON m.id = e.meeting_id WHERE e.id IN (SELECT value FROM json_each(?1))",
            order = super::extracts::SENTENCE_ORDER,
        ))?;
        let rows = st.query_map(rusqlite::params![json_of(&ids_of(&extracts, false))?, super::extracts::RANGE_SLACK_S], |r| {
            Ok((
                r.get::<_, i64>(0)?.to_string(),
                Seen {
                    title: r.get::<_, Option<String>>(1)?.filter(|t| !t.trim().is_empty()),
                    meeting_id: Some(r.get(2)?),
                    date: r.get(3)?,
                    confidential: r.get(4)?,
                    segment_id: r.get(5)?,
                    done: None,
                },
            ))
        })?;
        for row in rows {
            let (id, s) = row?;
            seen.insert((LinkKind::Extract, id), s);
        }
    }

    for (kind, table, targets) in [(LinkKind::Action, "actions", &actions), (LinkKind::Decision, "decisions", &decisions)] {
        if targets.is_empty() {
            continue;
        }
        let done = if kind == LinkKind::Action { "a.status = 'done'" } else { "NULL" };
        let mut st = c.prepare(&format!(
            "SELECT a.id, a.meeting_id, a.text, m.started_at, m.confidential <> 0, {done} \
             FROM live_{table} a JOIN live_meetings m ON m.id = a.meeting_id WHERE a.id IN (SELECT value FROM json_each(?1))"
        ))?;
        let rows = st.query_map([json_of(&ids_of(targets, true))?], |r| {
            let meeting: String = r.get(1)?;
            Ok((
                format!("{meeting}/{}", r.get::<_, i64>(0)?),
                Seen {
                    title: non_empty(r.get(2)?),
                    date: r.get(3)?,
                    meeting_id: Some(meeting),
                    segment_id: None,
                    confidential: r.get(4)?,
                    done: r.get(5)?,
                },
            ))
        })?;
        for row in rows {
            let (target, s) = row?;
            seen.insert((kind, target), s);
        }
    }

    // The last flag seen for what is not found: kept by the references that cite it.
    let mut last: HashMap<(LinkKind, &str), bool> = HashMap::new();
    for kind in LinkKind::ALL.into_iter().filter(|k| *k != LinkKind::Person) {
        let missing: Vec<&str> = targets_of(refs, kind).into_iter().filter(|t| !seen.contains_key(&(kind, (*t).to_string()))).collect();
        if missing.is_empty() {
            continue;
        }
        let mut st = c.prepare_cached(
            "SELECT target, MAX(confidential) FROM memo_links WHERE kind=?1 AND target IN (SELECT value FROM json_each(?2)) GROUP BY target",
        )?;
        let rows =
            st.query_map(rusqlite::params![kind.as_str(), json_of(&missing)?], |r| Ok((r.get::<_, String>(0)?, r.get::<_, bool>(1)?)))?;
        let by_target: HashMap<String, bool> = rows.collect::<rusqlite::Result<_>>()?;
        for t in missing {
            last.insert((kind, t), by_target.get(t).copied().unwrap_or(false));
        }
    }

    Ok(refs
        .iter()
        .map(|r| {
            let gone = |status, meeting_id: Option<String>, confidential| ResolvedLink {
                kind: r.kind,
                target: r.target.clone(),
                status,
                title: None,
                date: None,
                meeting_id,
                segment_id: None,
                person_key: None,
                confidential,
                done: None,
            };
            let last = last.get(&(r.kind, r.target.as_str())).copied().unwrap_or(false);
            if let Some(s) = seen.get(&(r.kind, r.target.clone())) {
                return ResolvedLink {
                    kind: r.kind,
                    target: r.target.clone(),
                    status: LinkStatus::Found,
                    title: s.title.clone(),
                    date: s.date.clone(),
                    meeting_id: s.meeting_id.clone(),
                    segment_id: s.segment_id,
                    person_key: None,
                    confidential: s.confidential,
                    done: s.done,
                };
            }
            // An action or a decision a new summary replaced: its meeting is still there.
            if matches!(r.kind, LinkKind::Action | LinkKind::Decision)
                && let Some((meeting, (_, _, confidential))) = r.target.split_once('/').and_then(|(m, _)| meetings.get_key_value(m))
            {
                return gone(LinkStatus::NotInReport, Some(meeting.clone()), *confidential || last);
            }
            gone(LinkStatus::Deleted, None, last)
        })
        .collect())
}

/// The creation date of each active note of `ids`.
fn created_ats(c: &Connection, ids: &[i64]) -> rusqlite::Result<HashMap<i64, String>> {
    let not_deleted = not_deleted_memos(c)?;
    let mut st = c.prepare(&format!("SELECT id, created_at FROM memos WHERE id IN (SELECT value FROM json_each(?1)){not_deleted}"))?;
    let rows = st.query_map([json_of(ids)?], |r| Ok((r.get(0)?, r.get(1)?)))?;
    rows.collect()
}

/// The text of each sentence of `ids`.
fn sentence_texts(c: &Connection, ids: &[i64]) -> rusqlite::Result<HashMap<i64, String>> {
    let mut st = c.prepare("SELECT id, text FROM live_segments WHERE id IN (SELECT value FROM json_each(?1))")?;
    let rows = st.query_map([json_of(ids)?], |r| Ok((r.get(0)?, r.get(1)?)))?;
    rows.collect()
}

/// The `runtime` key that says every note has been indexed, its summary columns included
/// (`reindex_memos_once`, migration 035).
pub(super) const INDEXED_KEY: &str = "memo_summaries_indexed";

/// The `runtime` key that says every note's `first_line`, `excerpt` and `title_key` were written as
/// plain text ([`super::memo_lines::plain_line`], 1.2.1): before, they kept the Markdown marks.
pub(super) const PLAIN_LINES_KEY: &str = "memo_lines_plain";

/// The `runtime` key that says every note is searched by the labels of its files: a build between 1.2.1, whose notes hold
/// none, and 2.0.0 kept their addresses.
const FILES_LABELLED_KEY: &str = "memo_files_labelled";

/// The `runtime` key of migration 034's pass (`search_body` and `memo_links` only): still written
/// with [`INDEXED_KEY`], no longer read.
const LINKS_INDEXED_KEY: &str = "memo_links_indexed";

impl Db {
    /// What a note can cite, for each of `kinds` but person (planned meetings, archived projects
    /// and replaced decisions included), at most `per_kind` of each: those whose title matches
    /// `query` (untitled ones by the title shown in `lang`), those of the project `project_id`
    /// first, then exact matches, then the most recent ([`candidates_of`]).
    pub(crate) fn link_candidates(
        &self,
        kinds: &[LinkKind],
        per_kind: usize,
        query: &str,
        project_id: Option<i64>,
        lang: &str,
    ) -> Result<Vec<Candidate>> {
        let limit = i64::try_from(per_kind).unwrap_or(i64::MAX);
        self.with(|c| {
            let mut out = Vec::new();
            for &kind in kinds {
                out.extend(candidates_of(c, kind, limit, query, project_id, lang)?);
            }
            Ok(out)
        })
    }

    /// What each reference shows now, in the order given: found, deleted, or (action, decision)
    /// no longer in the report. `title` is the target's own title only (`None` for an untitled
    /// meeting or note, an extract without title), and the core puts the fallbacks. A person comes
    /// back deleted: the core knows people. A target that is gone keeps the highest flag any note
    /// holds for it. One query per kind, whatever the number of references.
    pub(crate) fn lookup_links(&self, refs: &[LinkRef]) -> Result<Vec<ResolvedLink>> {
        self.with(|c| lookup(c, refs))
    }

    /// The creation dates of the notes `ids` (for the title of a note with neither title nor text).
    pub(crate) fn memo_created_ats(&self, ids: &[i64]) -> Result<HashMap<i64, String>> {
        self.with(|c| created_ats(c, ids))
    }

    /// The text of the sentences `ids` (for the title of an extract without one).
    pub(crate) fn sentence_texts(&self, ids: &[i64]) -> Result<HashMap<i64, String>> {
        self.with(|c| sentence_texts(c, ids))
    }

    /// Every project's name, by id.
    pub(crate) fn project_names(&self) -> Result<HashMap<i64, String>> {
        self.with(|c| c.prepare("SELECT id, name FROM projects")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect())
    }

    /// Reindexes every memo unless the marker says it was done, and sets the markers in the
    /// transaction that ends the pass: a reindex that fails or is killed goes on at the next start
    /// (a database migrated to 034 whose bodies were not indexed would otherwise never count a
    /// confidential reference, and one migrated to 035 would list its notes without first lines).
    /// A new database has no memo and just gets the markers. A database indexed before its lines
    /// were read as plain text gets them rewritten, once, the same way (`write_summary`).
    ///
    /// Only [`Db::open`] runs it (never a read-only opener such as `steno mcp`), in short write
    /// transactions ([`reindex_step`]): each reads the markers and where the pass stands itself, so
    /// two processes started together share the pass instead of running it twice, and none holds
    /// the write lock for long enough that another process's write waits past its `busy_timeout`
    /// (#1147). Returns the number of notes this call went through.
    pub(crate) fn reindex_memos_once(&self) -> Result<usize> {
        // Done already, as at almost every open: read without taking the write lock (the markers,
        // once set, are never removed), so that opening never waits for another process's write.
        if self.get_runtime(INDEXED_KEY)?.is_some() && self.get_runtime(PLAIN_LINES_KEY)?.is_some() {
            return Ok(0);
        }
        let mut total = 0;
        loop {
            let (notes, finished) = self.tx(|t| reindex_step(t, REINDEX_BATCH))?;
            total += notes;
            if finished {
                return Ok(total);
            }
            std::thread::sleep(REINDEX_PAUSE);
        }
    }

    /// Writes again the text by which the notes that hold a file are searched ([`FILES_LABELLED_KEY`],
    /// [`Db::index_bodies_once`]).
    pub(crate) fn label_files_once(&self) -> Result<()> {
        self.index_bodies_once(FILES_LABELLED_KEY, "](steno:file/", index_search_text)
    }

    /// Runs [`spread`] once, in its own transaction; returns the notes it flagged. For the tests of
    /// the invariant that every write already ran it.
    #[cfg(test)]
    pub(crate) fn spread_now(&self) -> Result<Vec<i64>> {
        self.tx(|t| spread_all(t))
    }

    /// Rewrites what the core derives from every note, in one transaction: `search_body`,
    /// `memo_links`, `first_line`, `excerpt` and `title_key`; then runs `spread` once.
    pub fn reindex_all_memos(&self) -> Result<()> {
        self.tx(reindex_all)
    }
}

/// Most notes one transaction of the one-time pass goes through, and how long it goes on (a 1 MiB
/// note takes tens of milliseconds): well below the 5 s `busy_timeout` of the other processes.
pub(super) const REINDEX_BATCH: usize = 5_000;
pub(super) const REINDEX_BATCH_TIME: std::time::Duration = std::time::Duration::from_millis(400);

/// The pause between two transactions of the one-time pass: longer than the longest sleep of
/// SQLite's busy handler (100 ms), so that a process waiting to write gets the lock in between
/// instead of finding it taken again at each try.
pub(super) const REINDEX_PAUSE: std::time::Duration = std::time::Duration::from_millis(110);

/// The `runtime` key holding the id of the last note the one-time pass went through, while it runs.
const REINDEX_AFTER_KEY: &str = "memo_reindex_after";

/// One transaction of [`Db::reindex_memos_once`]: reads the markers and where the pass stands, goes
/// through the next notes (`batch` at most, for [`REINDEX_BATCH_TIME`] at most), and
/// writes where it stopped; past the last note, runs [`spread_all`] (for a full reindex), sets the
/// markers and forgets where it stood. Returns the notes it went through, and whether the pass is
/// over. A note saved meanwhile is reindexed by its own save; one gone meanwhile is skipped.
fn reindex_step(t: &Transaction<'_>, batch: usize) -> rusqlite::Result<(usize, bool)> {
    let get = |key: &str| t.query_row("SELECT value FROM runtime WHERE key=?1", [key], |r| r.get::<_, String>(0)).optional();
    let indexed = get(INDEXED_KEY)?.is_some();
    if indexed && get(PLAIN_LINES_KEY)?.is_some() {
        return Ok((0, true));
    }
    let after: i64 = get(REINDEX_AFTER_KEY)?.and_then(|v| v.parse().ok()).unwrap_or(0);
    let mut ids = t.prepare("SELECT id FROM memos WHERE id > ?1 ORDER BY id LIMIT ?2")?;
    let ids: Vec<i64> = ids
        .query_map(rusqlite::params![after, i64::try_from(batch).unwrap_or(i64::MAX)], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let mut read = t.prepare(
        "SELECT m.title, m.created_at, coalesce(b.body, '') FROM memos m LEFT JOIN memo_bodies b ON b.memo_id = m.id WHERE m.id=?1",
    )?;
    let started = std::time::Instant::now();
    let mut last = None;
    for &id in &ids {
        let (title, created_at, body): (String, String, String) = read.query_row([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        if !indexed {
            reindex_memo(t, id, &body)?;
        }
        super::memos::write_summary(t, id, &title, &body, &created_at)?;
        last = Some(id);
        if started.elapsed() >= REINDEX_BATCH_TIME {
            break;
        }
    }
    let done = ids.iter().position(|&id| Some(id) == last).map_or(0, |i| i + 1);
    let set = |key: &str, value: &str| {
        t.execute(
            "INSERT INTO runtime (key, value, updated_at) VALUES (?1,?2,?3) ON CONFLICT(key) DO UPDATE SET value=excluded.value, updated_at=excluded.updated_at",
            rusqlite::params![key, value, crate::now_iso()],
        )
    };
    // Stopped by the clock, or a full batch: notes may be left.
    if let Some(last) = last.filter(|_| done < ids.len() || ids.len() == batch) {
        set(REINDEX_AFTER_KEY, &last.to_string())?;
        return Ok((done, false));
    }
    if !indexed {
        // A body that already cites confidential content makes its note confidential now, not at
        // the next save; what that withdraws goes with it.
        let flagged = spread_all(t)?;
        super::privacy::memos_withdrawn(t, &flagged, &[], &[])?;
    }
    for key in [INDEXED_KEY, LINKS_INDEXED_KEY, PLAIN_LINES_KEY] {
        t.execute(
            "INSERT INTO runtime (key, value, updated_at) VALUES (?1,'1',?2) ON CONFLICT(key) DO NOTHING",
            rusqlite::params![key, crate::now_iso()],
        )?;
    }
    t.execute("DELETE FROM runtime WHERE key=?1", [REINDEX_AFTER_KEY])?;
    Ok((done, true))
}

/// [`Db::reindex_all_memos`] in `t`. Only the ids are collected: the bodies are read and
/// reindexed one at a time, so the pass never holds them all.
fn reindex_all(t: &Transaction<'_>) -> rusqlite::Result<()> {
    let ids: Vec<i64> = t.prepare("SELECT id FROM memos ORDER BY id")?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    let mut read = t.prepare(
        "SELECT m.title, m.created_at, coalesce(b.body, '') FROM memos m LEFT JOIN memo_bodies b ON b.memo_id = m.id WHERE m.id=?1",
    )?;
    for id in ids {
        let (title, created_at, body): (String, String, String) = read.query_row([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        reindex_memo(t, id, &body)?;
        super::memos::write_summary(t, id, &title, &body, &created_at)?;
    }
    // A body that already cites confidential content makes its note confidential now, not at the
    // next save; what that withdraws goes with it.
    let flagged = spread_all(t)?;
    super::privacy::memos_withdrawn(t, &flagged, &[], &[])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::memos::{MemoChange, NewMemo};
    use super::*;

    fn new<'a>(body: &'a str) -> NewMemo<'a> {
        NewMemo { title: "Note", body, project_id: None, confidential: false, source: "typed" }
    }

    fn rows(db: &Db, memo: i64) -> Vec<(String, String, bool)> {
        db.with(|c| {
            let mut st = c.prepare("SELECT kind, target, embed FROM memo_links WHERE memo_id=?1 ORDER BY kind, target, embed")?;
            let r = st.query_map([memo], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
            r.collect()
        })
        .unwrap()
    }

    fn row(kind: &str, target: &str, embed: bool) -> (String, String, bool) {
        (kind.into(), target.into(), embed)
    }

    /// `steno_link_score` is `LinkQuery::score` in SQL, on every connection the core opens: in
    /// memory, to write, and read-only (`steno mcp`).
    #[test]
    fn steno_link_score_matches_link_query() {
        let score = |db: &Db, q: &str| {
            db.with(|c| c.query_row("SELECT steno_link_score(?1, 'point budget cygne')", [q], |r| r.get::<_, Option<i64>>(0))).unwrap()
        };
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("khairan.db");
        drop(Db::open(&path).unwrap());
        for db in [Db::open_in_memory().unwrap(), Db::open(&path).unwrap(), Db::open_read_only(&path).unwrap()] {
            assert_eq!(score(&db, "budjet"), Some(1));
            assert_eq!(score(&db, "bud"), Some(0));
            assert_eq!(score(&db, "get"), None);
            assert_eq!(score(&db, ""), Some(0));
        }
        // A NULL key matches nothing; a NULL query is an empty one.
        let db = Db::open_in_memory().unwrap();
        let null_key: Option<i64> = db.with(|c| c.query_row("SELECT steno_link_score('bud', NULL)", [], |r| r.get(0))).unwrap();
        assert_eq!(null_key, None);
        let null_query: Option<i64> = db.with(|c| c.query_row("SELECT steno_link_score(NULL, 'point')", [], |r| r.get(0))).unwrap();
        assert_eq!(null_query, Some(0));
    }

    #[test]
    fn saving_a_body_indexes_its_references() {
        let db = Db::open_in_memory().unwrap();
        let body = "[A](steno:meeting/m1) [A bis](steno:meeting/m1) ![E](steno:extract/3) [P](steno:person/in%C3%A8s)";
        let m = db.insert_memo(&new(body)).unwrap();
        assert_eq!(rows(&db, m.id), [row("extract", "3", true), row("meeting", "m1", false), row("person", "inès", false)]);
        db.update_memo(m.id, &MemoChange { body: Some("[A](steno:meeting/m1)"), ..Default::default() }).unwrap();
        assert_eq!(rows(&db, m.id), [row("meeting", "m1", false)]);
        db.update_memo(m.id, &MemoChange { body: Some("rien"), ..Default::default() }).unwrap();
        assert!(rows(&db, m.id).is_empty());
        db.update_memo(m.id, &MemoChange { body: Some("[A](steno:meeting/m1)"), ..Default::default() }).unwrap();
        assert!(db.delete_memo(m.id).unwrap().is_some());
        assert!(rows(&db, m.id).is_empty());
    }

    #[test]
    fn references_in_code_are_not_indexed() {
        let db = Db::open_in_memory().unwrap();
        let m = db.insert_memo(&new("```\n[A](steno:meeting/m1)\n```")).unwrap();
        assert!(rows(&db, m.id).is_empty());
    }

    #[test]
    fn search_matches_labels_not_addresses() {
        let db = Db::open_in_memory().unwrap();
        let m = db.insert_memo(&new("Voir [Point budget](steno:meeting/2026-03-12-1000-point-budget-cygne)")).unwrap();
        let find = |q: &str| {
            db.list_memos(&crate::model::MemoFilter { query: Some(q.into()), ..Default::default() })
                .unwrap()
                .into_iter()
                .map(|m| m.id)
                .collect::<Vec<_>>()
        };
        assert_eq!(find("budget"), [m.id]);
        for q in ["meeting", "steno", "2026"] {
            assert!(find(q).is_empty(), "{q}");
        }
        assert!(db.search("steno", 20).unwrap().iter().all(|h| h.kind != "memo"));
        assert_eq!(db.memo(m.id).unwrap().unwrap().body, "Voir [Point budget](steno:meeting/2026-03-12-1000-point-budget-cygne)");
    }

    #[test]
    fn an_update_without_body_writes_nothing() {
        let db = Db::open_in_memory().unwrap();
        let m = db.insert_memo(&new("[A](steno:meeting/m1)")).unwrap();
        let writes = || db.with(|c| Ok(c.total_changes())).unwrap();
        let before = writes();
        let (_, write) = db.update_memo(m.id, &MemoChange::default()).unwrap();
        assert!(!write.changed && !write.body_changed && !write.flagged_others);
        assert_eq!(writes(), before);
        // The same body again: the index is not rewritten either (only the body itself is).
        let before = writes();
        let diff =
            db.with(|c| Ok(c.unchecked_transaction().map(|t| reindex_memo(&t, m.id, "[A](steno:meeting/m1)")))).unwrap().unwrap().unwrap();
        assert_eq!(writes(), before);
        assert_eq!(diff, LinkDiff { changed: false, any_confidential: false });
    }

    #[test]
    fn missing_targets_keep_their_flag() {
        let db = Db::open_in_memory().unwrap();
        let a = db.insert_memo(&new("[X](steno:note/777) [Me](steno:note/1) [P](steno:person/ines)")).unwrap();
        db.with(|c| c.execute("UPDATE memo_links SET confidential=1", [])).unwrap();
        // Rewriting the body keeps the flag of the row, a new note takes the highest one seen.
        db.update_memo(a.id, &MemoChange { body: Some("[X](steno:note/777) texte"), ..Default::default() }).unwrap();
        let b = db.insert_memo(&new("[X](steno:note/777)")).unwrap();
        let flags =
            |id| db.with(|c| c.query_row("SELECT confidential FROM memo_links WHERE memo_id=?1", [id], |r| r.get::<_, bool>(0))).unwrap();
        assert!(flags(a.id) && flags(b.id));
        // A person and a self-reference are never confidential.
        let c = db.insert_memo(&new("[P](steno:person/ines)")).unwrap();
        assert!(!flags(c.id));
    }

    /// The memo links migration in `MIGRATIONS`, found by content (a later one may follow it).
    fn memo_links_migration() -> usize {
        super::super::MIGRATIONS.iter().position(|m| *m == include_str!("migrations/034_memo_links.sql")).unwrap()
    }

    #[test]
    fn upgrading_reindexes_existing_bodies() {
        use rusqlite_migration::{M, Migrations};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("khairan.db");
        {
            let mut conn = Connection::open(&path).unwrap();
            conn.pragma_update(None, "foreign_keys", "ON").unwrap();
            let before = &super::super::MIGRATIONS[..memo_links_migration()];
            Migrations::new(before.iter().map(|sql| M::up(sql)).collect()).to_latest(&mut conn).unwrap();
            conn.execute(
                "INSERT INTO memos (title, body, created_at, updated_at) VALUES ('t', 'voir [x](steno:note/9)', '2026-03-12T12:00:00Z', '2026-03-12T12:00:00Z')",
                [],
            )
            .unwrap();
        }
        let db = Db::open(&path).unwrap();
        assert_eq!(rows(&db, 1), [row("note", "9", false)]);
        let search: String = db.with(|c| c.query_row("SELECT search_body FROM memo_bodies WHERE memo_id=1", [], |r| r.get(0))).unwrap();
        assert_eq!(search, "voir x");
    }

    /// A database whose notes are to be reindexed (as after migration 034): `notes` notes, the
    /// first citing a confidential meeting, their derived data cleared and the markers removed.
    /// Returns its path, and the two connections opened on it before the markers went.
    fn unindexed(dir: &tempfile::TempDir, notes: usize) -> (std::path::PathBuf, Db, Db) {
        let path = dir.path().join("khairan.db");
        let a = Db::open(&path).unwrap();
        let b = Db::open(&path).unwrap();
        meeting(&a, "secret", true);
        a.insert_memo(&new("Voir [Point](steno:meeting/secret)")).unwrap();
        for n in 1..notes {
            a.insert_memo(&new(&format!("Note {n} sur le budget"))).unwrap();
        }
        a.with(|c| {
            c.execute_batch(
                "DELETE FROM memo_links; UPDATE memos SET confidential=0, first_line='', excerpt='', title_key=''; \
                 UPDATE memo_bodies SET search_body=body; \
                 DELETE FROM runtime WHERE key IN ('memo_summaries_indexed', 'memo_links_indexed', 'memo_lines_plain');",
            )
        })
        .unwrap();
        (path, a, b)
    }

    /// The one-time reindex is shared by two processes started together (#1147): each of its
    /// short transactions reads the markers and where the pass stands, so every note is gone
    /// through once in all, both opens succeed, and the pass ends with the markers set. A pass cut
    /// short goes on where it stopped.
    #[test]
    fn two_processes_share_the_one_time_reindex() {
        let dir = tempfile::tempdir().unwrap();
        let notes = 1_100;
        let (path, a, b) = unindexed(&dir, notes);
        // Cut short after one transaction.
        let (first, finished) = a.tx(|t| reindex_step(t, 500)).unwrap();
        assert!(first >= 1 && !finished);
        let after: String = a.with(|c| c.query_row("SELECT value FROM runtime WHERE key=?1", [REINDEX_AFTER_KEY], |r| r.get(0))).unwrap();
        assert!(after.parse::<i64>().unwrap() >= 1);
        let (a, b) = (std::sync::Arc::new(a), std::sync::Arc::new(b));
        let runs: Vec<_> =
            [a.clone(), b.clone()].into_iter().map(|db| std::thread::spawn(move || db.reindex_memos_once().unwrap())).collect();
        let total: usize = runs.into_iter().map(|r| r.join().unwrap()).sum();
        assert_eq!(first + total, notes, "every note gone through once in all");
        for key in [INDEXED_KEY, LINKS_INDEXED_KEY, PLAIN_LINES_KEY] {
            assert!(a.get_runtime(key).unwrap().is_some(), "{key}");
        }
        assert!(a.get_runtime(REINDEX_AFTER_KEY).unwrap().is_none());
        assert_eq!(rows(&a, 1), [row("meeting", "secret", false)]);
        assert!(secret(&a, 1), "the spread ran at the end of the pass");
        let line: String = a.with(|c| c.query_row("SELECT first_line FROM memos WHERE id=2", [], |r| r.get(0))).unwrap();
        assert_eq!(line, "Note 1 sur le budget");
        // Done: a later open goes through no note.
        assert_eq!(Db::open(&path).unwrap().reindex_memos_once().unwrap(), 0);
    }

    /// A read-only opener (`steno mcp`) never runs the one-time reindex: it writes nothing.
    #[test]
    fn a_read_only_opener_never_reindexes() {
        let dir = tempfile::tempdir().unwrap();
        let (path, a, _) = unindexed(&dir, 3);
        let reader = Db::open_read_only(&path).unwrap();
        assert!(reader.memo(1).unwrap().is_some());
        assert!(a.get_runtime(INDEXED_KEY).unwrap().is_none());
        assert!(rows(&a, 1).is_empty());
        assert_eq!(Db::open(&path).unwrap().reindex_memos_once().unwrap(), 0, "the opener just ran it");
        assert_eq!(rows(&a, 1), [row("meeting", "secret", false)]);
    }

    /// A body that already cited confidential content before the upgrade makes its note
    /// confidential at the first start, not at its next save.
    #[test]
    fn an_upgraded_note_citing_confidential_content_is_confidential_after_open() {
        use rusqlite_migration::{M, Migrations};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("khairan.db");
        {
            let mut conn = Connection::open(&path).unwrap();
            conn.pragma_update(None, "foreign_keys", "ON").unwrap();
            let before = &super::super::MIGRATIONS[..memo_links_migration()];
            Migrations::new(before.iter().map(|sql| M::up(sql)).collect()).to_latest(&mut conn).unwrap();
            conn.execute_batch(
                "INSERT INTO meetings (id, title, started_at, status, confidential) \
                   VALUES ('2026-03-12-1000-point-budget-cygne', 'Point budget', '2026-03-12T10:00:00+01:00', 'done', 1); \
                 INSERT INTO memos (title, body, created_at, updated_at) \
                   VALUES ('Suivi', 'voir [Point budget](steno:meeting/2026-03-12-1000-point-budget-cygne)', '2026-03-12T12:00:00Z', '2026-03-12T12:00:00Z'); \
                 INSERT INTO memos (title, body, created_at, updated_at) VALUES ('Autre', 'rien', '2026-03-12T12:00:00Z', '2026-03-12T12:00:00Z');",
            )
            .unwrap();
        }
        let db = Db::open(&path).unwrap();
        assert_eq!(rows(&db, 1), [row("meeting", "2026-03-12-1000-point-budget-cygne", false)]);
        assert!(db.memo(1).unwrap().unwrap().confidential);
        assert!(!db.memo(2).unwrap().unwrap().confidential);
    }

    /// A note filed in a confidential project counts as confidential even when its own flag was
    /// left at 0 (behind the core's back): the rule of `PUBLIC_MEMO`.
    #[test]
    fn a_note_of_a_confidential_project_is_a_confidential_target() {
        let db = Db::open_in_memory().unwrap();
        let filed = db.insert_memo(&new("Plan")).unwrap();
        db.with(|c| {
            c.execute("INSERT INTO projects (name, created_at, confidential) VALUES ('Cygne', '2026-03-12T12:00:00Z', 1)", [])?;
            c.execute("UPDATE memos SET project_id=last_insert_rowid() WHERE id=?1", [filed.id])
        })
        .unwrap();
        assert!(!db.memo(filed.id).unwrap().unwrap().confidential);
        let link = LinkRef { kind: LinkKind::Note, target: filed.id.to_string() };
        assert_eq!(db.with(|c| target_confidential(c, &link)).unwrap(), Some(true));
        assert!(db.lookup_links(std::slice::from_ref(&link)).unwrap()[0].confidential);
        let candidate =
            db.link_candidates(&[LinkKind::Note], 10, "", None, "fr").unwrap().into_iter().find(|c| c.target == link.target).unwrap();
        assert!(candidate.confidential);
        let citer = db.insert_memo(&new(&format!("[Plan](steno:note/{})", filed.id))).unwrap();
        assert!(db.memo(citer.id).unwrap().unwrap().confidential);
    }

    /// An action or a decision without text has no title: the typed label is shown instead.
    #[test]
    fn an_action_without_text_has_no_title() {
        let db = Db::open_in_memory().unwrap();
        db.with(|c| {
            c.execute(
                "INSERT INTO meetings (id, title, started_at, status) VALUES ('m1', 'Point', '2026-03-12T10:00:00+01:00', 'done')",
                [],
            )?;
            c.execute("INSERT INTO actions (meeting_id, text) VALUES ('m1', '')", [])?;
            c.execute("INSERT INTO decisions (meeting_id, text) VALUES ('m1', '  ')", [])
        })
        .unwrap();
        let refs = [LinkRef { kind: LinkKind::Action, target: "m1/1".into() }, LinkRef { kind: LinkKind::Decision, target: "m1/1".into() }];
        for l in db.lookup_links(&refs).unwrap() {
            assert_eq!((l.status, l.title), (LinkStatus::Found, None), "{:?}", l.kind);
        }
        for c in db.link_candidates(&[LinkKind::Action, LinkKind::Decision], 10, "", None, "fr").unwrap() {
            assert_eq!(c.title, None, "{:?}", c.kind);
        }
    }

    #[test]
    fn an_interrupted_reindex_is_redone_at_the_next_start() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("khairan.db");
        {
            let db = Db::open(&path).unwrap();
            db.insert_memo(&new("voir [x](steno:note/9)")).unwrap();
            // As if the process was killed after the migration, before the reindex finished.
            db.with(|c| {
                c.execute("DELETE FROM memo_links", [])?;
                c.execute("UPDATE memo_bodies SET search_body = body", [])?;
                c.execute("UPDATE memos SET first_line = '', excerpt = '', title_key = ''", [])?;
                c.execute("DELETE FROM runtime WHERE key IN ('memo_links_indexed', 'memo_summaries_indexed')", [])
            })
            .unwrap();
            assert!(rows(&db, 1).is_empty());
        }
        let db = Db::open(&path).unwrap();
        assert_eq!(rows(&db, 1), [row("note", "9", false)]);
        assert!(db.get_runtime("memo_links_indexed").unwrap().is_some());
        assert!(db.get_runtime("memo_summaries_indexed").unwrap().is_some());
        let search: String = db.with(|c| c.query_row("SELECT search_body FROM memo_bodies WHERE memo_id=1", [], |r| r.get(0))).unwrap();
        assert_eq!(search, "voir x");
        let summary: (String, String) =
            db.with(|c| c.query_row("SELECT first_line, title_key FROM memos WHERE id=1", [], |r| Ok((r.get(0)?, r.get(1)?)))).unwrap();
        assert_eq!(summary, ("voir x".to_string(), "note".to_string()));
    }

    #[test]
    fn lines_written_before_plain_text_are_rewritten_once_and_nothing_else() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("khairan.db");
        {
            let db = Db::open(&path).unwrap();
            db.insert_memo(&new("**test** [x](steno:note/9) bonjour\n# Suite")).unwrap();
            // As 1.2.0 left it: indexed, its lines keeping the Markdown marks.
            db.with(|c| {
                c.execute("UPDATE memos SET first_line = '**test** x bonjour', excerpt = '# Suite'", [])?;
                c.execute("DELETE FROM runtime WHERE key = 'memo_lines_plain'", [])
            })
            .unwrap();
        }
        let db = Db::open(&path).unwrap();
        let lines: (String, String, String) = db
            .with(|c| {
                c.query_row("SELECT first_line, excerpt, title_key FROM memos WHERE id=1", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            })
            .unwrap();
        assert_eq!(lines, ("test x bonjour".into(), "Suite".into(), "note".into()));
        assert_eq!(rows(&db, 1), [row("note", "9", false)]);
        assert!(db.get_runtime("memo_lines_plain").unwrap().is_some());
        // Once: a line changed by hand afterwards stays as it is at the next start.
        db.with(|c| c.execute("UPDATE memos SET excerpt = 'à la main'", [])).unwrap();
        drop(db);
        let db = Db::open(&path).unwrap();
        let excerpt: String = db.with(|c| c.query_row("SELECT excerpt FROM memos WHERE id=1", [], |r| r.get(0))).unwrap();
        assert_eq!(excerpt, "à la main");
    }

    #[test]
    fn notes_written_when_the_number_of_a_file_was_searched_are_indexed_again_once() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("khairan.db");
        let found = |db: &Db, query: &str| db.search(query, 10).unwrap().iter().filter(|h| h.kind == "memo").count();
        {
            let db = Db::open(&path).unwrap();
            db.insert_memo(&new("Le plan ![Croquis](steno:file/12)")).unwrap();
            // As it was written then: the address of the image among the words of the note.
            db.with(|c| {
                c.execute("UPDATE memo_bodies SET search_body = body", [])?;
                c.execute("DELETE FROM runtime WHERE key = 'memo_files_labelled'", [])
            })
            .unwrap();
            assert_eq!((found(&db, "file"), found(&db, "12"), found(&db, "croquis")), (1, 1, 1));
        }
        let db = Db::open(&path).unwrap();
        assert_eq!((found(&db, "file"), found(&db, "12"), found(&db, "croquis")), (0, 0, 1));
        // Once: a text changed by hand afterwards stays as it is at the next start.
        db.with(|c| c.execute("UPDATE memo_bodies SET search_body = 'pistachier'", [])).unwrap();
        drop(db);
        assert_eq!(found(&Db::open(&path).unwrap(), "pistachier"), 1);
    }

    /// A meeting `id`, confidential or not, and a project `name`, confidential or not: written
    /// before any note cites them, so no spread is owed.
    fn meeting(db: &Db, id: &str, confidential: bool) {
        db.with(|c| {
            c.execute(
                "INSERT INTO meetings (id, title, started_at, status, confidential) VALUES (?1, 'Point', '2026-03-12T10:00:00+01:00', 'done', ?2)",
                rusqlite::params![id, confidential],
            )
        })
        .unwrap();
    }

    fn project(db: &Db, name: &str, confidential: bool) -> i64 {
        db.with(|c| {
            c.execute(
                "INSERT INTO projects (name, created_at, updated_at, confidential) VALUES (?1, '2026-03-12T12:00:00Z', '2026-03-12T12:00:00Z', ?2)",
                rusqlite::params![name, confidential],
            )?;
            Ok(c.last_insert_rowid())
        })
        .unwrap()
    }

    fn secret(db: &Db, id: i64) -> bool {
        db.memo(id).unwrap().unwrap().confidential
    }

    fn cite(id: i64) -> String {
        format!("[Voir](steno:note/{id})")
    }

    /// The spread is skipped when neither the links nor the note's flag change: a meeting made
    /// confidential behind the core's back (no spread ran) is not noticed by a title edit, and is
    /// by a save whose links change.
    #[test]
    fn spread_runs_only_when_links_or_confidentiality_change() {
        let db = Db::open_in_memory().unwrap();
        meeting(&db, "m1", false);
        let p = project(&db, "Hublot", false);
        let a = db.insert_memo(&new("[Point](steno:meeting/m1)")).unwrap();
        db.with(|c| c.execute("UPDATE meetings SET confidential=1 WHERE id='m1'", [])).unwrap();
        let (summary, write) = db.update_memo(a.id, &MemoChange { title: Some("Suivi"), ..Default::default() }).unwrap();
        assert!(write.changed && !write.body_changed && !write.flagged_others);
        assert!(!summary.confidential && !secret(&db, a.id), "a title edit runs no spread");
        let body = format!("[Point](steno:meeting/m1) [Hublot](steno:project/{p})");
        let (summary, write) = db.update_memo(a.id, &MemoChange { body: Some(&body), ..Default::default() }).unwrap();
        assert!(write.changed && write.body_changed);
        assert!(summary.confidential && secret(&db, a.id), "a links change runs the spread");
    }

    /// Review focus 2: a note that starts citing confidential content makes the notes citing it
    /// confidential, directly and through a chain of notes.
    #[test]
    fn adding_a_confidential_reference_still_spreads_to_citing_notes() {
        let db = Db::open_in_memory().unwrap();
        meeting(&db, "secret", true);
        let b = db.insert_memo(&new("Rien encore")).unwrap();
        let a = db.insert_memo(&new(&cite(b.id))).unwrap();
        let c = db.insert_memo(&new(&cite(a.id))).unwrap();
        let other = db.insert_memo(&new("Sans lien")).unwrap();
        assert!(!secret(&db, a.id) && !secret(&db, b.id) && !secret(&db, c.id));
        let (summary, write) =
            db.update_memo(b.id, &MemoChange { body: Some("[Point](steno:meeting/secret)"), ..Default::default() }).unwrap();
        assert!(summary.confidential && write.changed && write.body_changed && write.flagged_others);
        assert!(secret(&db, b.id) && secret(&db, a.id) && secret(&db, c.id));
        assert!(!secret(&db, other.id));
    }

    #[test]
    fn moving_a_note_into_a_confidential_project_spreads_to_its_citers() {
        let db = Db::open_in_memory().unwrap();
        let hidden = project(&db, "Cygne", true);
        let b = db.insert_memo(&new("Plan")).unwrap();
        let a = db.insert_memo(&new(&cite(b.id))).unwrap();
        let c = db.insert_memo(&new(&cite(a.id))).unwrap();
        let (summary, write) = db.update_memo(b.id, &MemoChange { project_id: Some(Some(hidden)), ..Default::default() }).unwrap();
        assert!(summary.confidential && write.changed && !write.body_changed && write.flagged_others);
        assert!(secret(&db, a.id) && secret(&db, c.id));
    }

    /// The target changes afterwards: a note switched to confidential, or a cited meeting made
    /// confidential, flags the notes citing it, directly and transitively.
    #[test]
    fn a_target_made_confidential_afterwards_spreads_to_its_citers() {
        let db = Db::open_in_memory().unwrap();
        let target = db.insert_memo(&new("Plan")).unwrap();
        let direct = db.insert_memo(&new(&cite(target.id))).unwrap();
        let chained = db.insert_memo(&new(&cite(direct.id))).unwrap();
        let (_, write) = db.update_memo(target.id, &MemoChange { confidential: Some(true), ..Default::default() }).unwrap();
        assert!(write.changed && write.flagged_others);
        assert!(secret(&db, direct.id) && secret(&db, chained.id));

        meeting(&db, "m2", false);
        let a = db.insert_memo(&new("[Point](steno:meeting/m2)")).unwrap();
        let b = db.insert_memo(&new(&cite(a.id))).unwrap();
        // A text edit before the change, then the meeting goes confidential through the core.
        db.update_memo(a.id, &MemoChange { body: Some("[Point](steno:meeting/m2) et du texte"), ..Default::default() }).unwrap();
        assert!(!secret(&db, a.id));
        db.set_confidential("m2", true).unwrap();
        assert!(secret(&db, a.id) && secret(&db, b.id));
        // A later text-only save keeps them confidential.
        db.update_memo(a.id, &MemoChange { body: Some("[Point](steno:meeting/m2) et encore du texte"), ..Default::default() }).unwrap();
        assert!(secret(&db, a.id) && secret(&db, b.id));
    }

    /// Removing a reference never makes a note public again, neither the note nor its citers; a
    /// note that no longer cites a target does not follow it.
    #[test]
    fn removing_a_reference_never_makes_a_note_public() {
        let db = Db::open_in_memory().unwrap();
        meeting(&db, "secret", true);
        let b = db.insert_memo(&new("[Point](steno:meeting/secret)")).unwrap();
        let a = db.insert_memo(&new(&cite(b.id))).unwrap();
        assert!(secret(&db, b.id) && secret(&db, a.id));
        db.update_memo(b.id, &MemoChange { body: Some("Plus rien"), ..Default::default() }).unwrap();
        db.update_memo(a.id, &MemoChange { body: Some("Plus rien non plus"), ..Default::default() }).unwrap();
        assert!(secret(&db, b.id) && secret(&db, a.id));

        let target = db.insert_memo(&new("Plan")).unwrap();
        let former = db.insert_memo(&new(&cite(target.id))).unwrap();
        db.update_memo(former.id, &MemoChange { body: Some("Sans lien"), ..Default::default() }).unwrap();
        db.update_memo(target.id, &MemoChange { confidential: Some(true), ..Default::default() }).unwrap();
        assert!(!secret(&db, former.id));
    }

    /// A new note spreads when it is confidential, not only when it cites confidential content:
    /// a note already citing its id (typed ahead) follows it, directly and transitively.
    #[test]
    fn a_new_confidential_note_flags_the_notes_already_citing_its_id() {
        let db = Db::open_in_memory().unwrap();
        let first = db.insert_memo(&new("Plan")).unwrap();
        let ahead = db.insert_memo(&new(&cite(first.id + 3))).unwrap();
        let chained = db.insert_memo(&new(&cite(ahead.id))).unwrap();
        let hidden = db.insert_memo(&NewMemo { confidential: true, ..new("Secret") }).unwrap();
        assert_eq!(hidden.id, first.id + 3);
        assert!(secret(&db, ahead.id) && secret(&db, chained.id));
        assert!(!secret(&db, first.id));

        let filed = project(&db, "Cygne", true);
        let ahead = db.insert_memo(&new(&cite(hidden.id + 2))).unwrap();
        let in_project = db.insert_memo(&NewMemo { project_id: Some(filed), ..new("Dans le projet") }).unwrap();
        assert_eq!(in_project.id, hidden.id + 2);
        assert!(in_project.confidential && secret(&db, ahead.id));

        // A public new note leaves the notes citing it public.
        let ahead = db.insert_memo(&new(&cite(in_project.id + 2))).unwrap();
        let public = db.insert_memo(&new("Public")).unwrap();
        assert_eq!(public.id, in_project.id + 2);
        assert!(!secret(&db, ahead.id) && !public.confidential);
    }

    /// Review fix 1: an action or a decision address of a confidential meeting is confidential
    /// whether its row exists or not, as the spread reads it, so a new note citing one is
    /// confidential at once.
    #[test]
    fn a_new_note_citing_an_action_of_a_confidential_meeting_is_confidential() {
        let db = Db::open_in_memory().unwrap();
        meeting(&db, "secret", true);
        for body in ["[X](steno:action/secret/42)", "[Y](steno:decision/secret/7)"] {
            let m = db.insert_memo(&new(body)).unwrap();
            assert!(m.confidential, "{body}");
            let flag: bool =
                db.with(|c| c.query_row("SELECT confidential FROM memo_links WHERE memo_id=?1", [m.id], |r| r.get(0))).unwrap();
            assert!(flag, "{body}");
        }
        assert!(db.spread_now().unwrap().is_empty());
    }

    /// A confidential and a public target of every kind (and missing ones), for the tests of the
    /// rule (`secret_target`). Returns the references, then those the rule flags, in that order.
    fn rule_world(db: &Db) -> (Vec<(LinkKind, String)>, Vec<String>) {
        meeting(db, "secret", true);
        meeting(db, "open", false);
        let hidden = project(db, "Cygne", true);
        let shown = project(db, "Hublot", false);
        let filed = db.insert_memo(&NewMemo { project_id: Some(shown), ..new("Plan") }).unwrap();
        let secret_note = db.insert_memo(&NewMemo { confidential: true, ..new("Secret") }).unwrap();
        db.with(|c| {
            c.execute("INSERT INTO actions (meeting_id, text) VALUES ('open', 'Relire')", [])?;
            c.execute("INSERT INTO decisions (meeting_id, text) VALUES ('open', 'Geler')", [])?;
            c.execute(
                "INSERT INTO extracts (id, meeting_id, created_at, updated_at) VALUES (1, 'open', '2026-03-12T12:00:00Z', '2026-03-12T12:00:00Z')",
                [],
            )?;
            // Never made by the core (an extract is not made in a confidential meeting), but the
            // rule still says it.
            c.execute(
                "INSERT INTO extracts (id, meeting_id, created_at, updated_at) VALUES (2, 'secret', '2026-03-12T12:00:00Z', '2026-03-12T12:00:00Z')",
                [],
            )
        })
        .unwrap();
        let mut refs: Vec<(LinkKind, String)> = vec![
            (LinkKind::Meeting, "secret".into()),
            (LinkKind::Meeting, "open".into()),
            (LinkKind::Meeting, "missing".into()),
            (LinkKind::Project, hidden.to_string()),
            (LinkKind::Project, shown.to_string()),
            (LinkKind::Project, "999".into()),
            (LinkKind::Note, secret_note.id.to_string()),
            (LinkKind::Note, filed.id.to_string()),
            (LinkKind::Note, "999".into()),
            (LinkKind::Extract, "1".into()),
            (LinkKind::Extract, "2".into()),
            (LinkKind::Extract, "999".into()),
            (LinkKind::Person, "ines-garnier".into()),
        ];
        for kind in [LinkKind::Action, LinkKind::Decision] {
            for target in ["secret/1", "secret/42", "open/1", "open/42", "missing/1"] {
                refs.push((kind, target.into()));
            }
        }
        let flagged = vec![
            "meeting/secret".to_string(),
            format!("project/{hidden}"),
            format!("note/{}", secret_note.id),
            "extract/2".into(),
            "action/secret/1".into(),
            "action/secret/42".into(),
            "decision/secret/1".into(),
            "decision/secret/42".into(),
        ];
        (refs, flagged)
    }

    /// A reference is indexed (`reindex_memo`) with exactly the flag the spread gives it: for
    /// every kind of address, existing or not, both read one rule (`secret_target`, by key for
    /// the one and by sets for the other). The note is indexed before any other row cites the
    /// same targets, so no flag comes from another note's rows.
    #[test]
    fn indexing_and_spread_read_one_rule() {
        let db = Db::open_in_memory().unwrap();
        let (refs, expected) = rule_world(&db);
        let flag = |memo: i64, kind: LinkKind, target: &str| -> bool {
            db.with(|c| {
                c.query_row(
                    "SELECT confidential FROM memo_links WHERE memo_id=?1 AND kind=?2 AND target=?3",
                    rusqlite::params![memo, kind.as_str(), target],
                    |r| r.get(0),
                )
            })
            .unwrap()
        };
        // A note indexed with a body citing each, and no spread; its flags read before the spread
        // below can touch them.
        let indexed = db.insert_memo(&new("Indexé")).unwrap();
        let body: String = refs.iter().map(|(k, t)| format!("[x](steno:{}/{t})\n", k.as_str())).collect();
        db.with(|c| {
            let t = c.unchecked_transaction()?;
            reindex_memo(&t, indexed.id, &body)?;
            t.commit()
        })
        .unwrap();
        let by_index: Vec<bool> = refs.iter().map(|(kind, target)| flag(indexed.id, *kind, target)).collect();
        // Another holds a public row for each, as if indexed before anything was confidential;
        // the spread then flags them.
        let spread_holder = db.insert_memo(&new("Porteur")).unwrap();
        db.with(|c| {
            for (kind, target) in &refs {
                c.execute(
                    "INSERT INTO memo_links (memo_id, kind, target, embed, confidential) VALUES (?1, ?2, ?3, 0, 0)",
                    rusqlite::params![spread_holder.id, kind.as_str(), target],
                )?;
            }
            Ok(())
        })
        .unwrap();
        db.spread_now().unwrap();
        let mut flagged = Vec::new();
        for ((kind, target), indexed) in refs.iter().zip(by_index) {
            let by_spread = flag(spread_holder.id, *kind, target);
            assert_eq!(indexed, by_spread, "{kind:?} {target}");
            if by_spread {
                flagged.push(format!("{}/{target}", kind.as_str()));
            }
        }
        // The rule itself, for the record.
        assert_eq!(flagged, expected);
    }

    /// The two SQL forms of the rule (`secret_target`: sets, and lookups by key) keep the same
    /// rows, compared side by side on every row, addresses no body would hold included (a padded
    /// or signed id, an action address without its row or without a slash).
    #[test]
    fn both_forms_of_the_rule_keep_the_same_rows() {
        let db = Db::open_in_memory().unwrap();
        let (refs, mut expected) = rule_world(&db);
        let secret_note: i64 = db.with(|c| c.query_row("SELECT id FROM memos WHERE confidential=1", [], |r| r.get(0))).unwrap();
        let hidden: i64 = db.with(|c| c.query_row("SELECT id FROM projects WHERE confidential=1", [], |r| r.get(0))).unwrap();
        let mut rows: Vec<(String, String)> = refs.into_iter().map(|(k, t)| (k.as_str().to_string(), t)).collect();
        for (kind, target) in [
            ("note", format!("00{secret_note}")),
            ("note", format!("+{secret_note}")),
            ("project", format!(" {hidden}")),
            ("project", format!("{hidden}.0")),
            ("extract", "2.0".into()),
            ("extract", "02".into()),
            ("action", "secret".into()),
            ("action", "secret/".into()),
            ("decision", "/secret".into()),
            ("person", "secret".into()),
        ] {
            rows.push((kind.into(), target));
        }
        expected.push("action/secret/".into());
        let holder = db.insert_memo(&new("Porteur")).unwrap();
        db.with(|c| {
            for (kind, target) in &rows {
                c.execute(
                    "INSERT INTO memo_links (memo_id, kind, target, embed, confidential) VALUES (?1, ?2, ?3, 0, 0)",
                    rusqlite::params![holder.id, kind, target],
                )?;
            }
            Ok(())
        })
        .unwrap();
        let (kind, target) = ("memo_links.kind", "memo_links.target");
        let sql = format!(
            "SELECT kind, target, {} AS by_sets, {} AS by_key FROM memo_links WHERE memo_id=?1",
            secret_target(kind, target, false),
            secret_target(kind, target, true)
        );
        let compared: Vec<(String, String, bool, bool)> =
            db.with(|c| c.prepare(&sql)?.query_map([holder.id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect()).unwrap();
        assert_eq!(compared.len(), rows.len());
        let mut flagged = Vec::new();
        for (kind, target, by_sets, by_key) in compared {
            assert_eq!(by_key, by_sets, "{kind}/{target}");
            if by_sets {
                flagged.push(format!("{kind}/{target}"));
            }
        }
        flagged.sort();
        expected.sort();
        assert_eq!(flagged, expected);
    }

    /// The keyed spread (`spread`, from what changed) flags exactly the rows and notes the whole rule
    /// (`spread_all`) does: two identical worlds, every kind of address (padded ids, an action
    /// address without slash, a meeting with an empty id), each held public by a note cited by a
    /// chain of two others; one world spreads from every meeting, project and note, the other runs
    /// the whole rule. Spreading again from the same seeds then writes nothing.
    #[test]
    fn the_keyed_spread_flags_what_the_rule_says() {
        fn world() -> (Db, Seeds) {
            let db = Db::open_in_memory().unwrap();
            let (refs, _) = rule_world(&db);
            meeting(&db, "", true);
            let ids = |sql: &str| {
                db.with(|c| c.prepare(sql)?.query_map([], |r| r.get::<_, i64>(0))?.collect::<rusqlite::Result<Vec<_>>>()).unwrap()
            };
            let (secret_note, hidden) =
                (ids("SELECT id FROM memos WHERE confidential=1")[0], ids("SELECT id FROM projects WHERE confidential=1")[0]);
            let mut rows: Vec<(String, String)> = refs.into_iter().map(|(k, t)| (k.as_str().to_string(), t)).collect();
            for (kind, target) in [
                ("note", format!("00{secret_note}")),
                ("project", format!(" {hidden}")),
                ("extract", "02".into()),
                ("action", "secret".into()),
                ("action", "secret/".into()),
                ("action", "secreta/1".into()),
                ("decision", "/secret".into()),
                ("decision", "open/secret/1".into()),
            ] {
                rows.push((kind.into(), target));
            }
            for (kind, target) in &rows {
                let holder = db.insert_memo(&new("Porteur")).unwrap();
                db.with(|c| {
                    c.execute(
                        "INSERT INTO memo_links (memo_id, kind, target, embed, confidential) VALUES (?1, ?2, ?3, 0, 0)",
                        rusqlite::params![holder.id, kind, target],
                    )
                })
                .unwrap();
                let first = db.insert_memo(&new(&cite(holder.id))).unwrap();
                db.insert_memo(&new(&cite(first.id))).unwrap();
            }
            let meetings = db.with(|c| c.prepare("SELECT id FROM meetings")?.query_map([], |r| r.get(0))?.collect()).unwrap();
            let seeds = Seeds { memos: ids("SELECT id FROM memos"), meetings, projects: ids("SELECT id FROM projects") };
            (db, seeds)
        }
        let state = |db: &Db| -> Vec<(i64, String, String, bool, bool)> {
            db.with(|c| {
                c.prepare(
                    "SELECT l.memo_id, l.kind, l.target, l.confidential, m.confidential FROM memo_links l \
                     JOIN memos m ON m.id = l.memo_id ORDER BY 1, 2, 3",
                )?
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?
                .collect()
            })
            .unwrap()
        };
        let (keyed, seeds) = world();
        let (whole, _) = world();
        assert_eq!(state(&keyed), state(&whole));
        let by_seeds = keyed.tx(|t| spread(t, &seeds)).unwrap();
        let by_rule = whole.spread_now().unwrap();
        assert!(!by_rule.is_empty());
        assert_eq!(by_seeds, by_rule);
        assert_eq!(state(&keyed), state(&whole));
        assert!(keyed.spread_now().unwrap().is_empty());
        let before = keyed.with(|c| Ok(c.total_changes())).unwrap();
        assert!(keyed.tx(|t| spread(t, &seeds)).unwrap().is_empty());
        assert_eq!(keyed.with(|c| Ok(c.total_changes())).unwrap(), before, "a spread with nothing to flag writes nothing");
    }

    #[test]
    fn a_cited_meeting_id_is_not_given_again() {
        let db = Db::open_in_memory().unwrap();
        let start = jiff::ZonedDateTime::now();
        let id = db.new_meeting_id(&start, Some("Point budget")).unwrap();
        db.insert_memo(&new(&format!("[Point](steno:meeting/{id})"))).unwrap();
        assert_eq!(db.new_meeting_id(&start, Some("Point budget")).unwrap(), format!("{id}-2"));
    }
}
