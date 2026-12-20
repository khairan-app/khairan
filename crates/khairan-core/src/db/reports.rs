//! Reports, references, decisions, actions and drafts.

use super::Db;
use super::item_sources::{SourceTable, fill_user_action_sources, item_sources, replace_item_sources};
use super::privacy::notes_rev;
use super::rows::{action_row_at, b, report_row_at};
use crate::action_check::Check;
use crate::core::RunScope;
use crate::model::*;
use crate::now_iso;
use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, Row, Transaction, params};

/// `reports.correlation_notes_rev` (migration 042), or `NULL` in a read-only database older than it
/// (`steno mcp`).
pub(super) fn report_notes_rev_col(c: &Connection, table: &str, alias: &str) -> rusqlite::Result<String> {
    if !c.is_readonly(rusqlite::MAIN_DB)? {
        return Ok(format!("{alias}correlation_notes_rev"));
    }
    let has: bool = c.query_row(
        &format!("SELECT EXISTS (SELECT 1 FROM pragma_table_info('{table}') WHERE name = 'correlation_notes_rev')"),
        [],
        |r| r.get(0),
    )?;
    Ok(if has { format!("{alias}correlation_notes_rev") } else { "NULL".into() })
}

/// `actions.check_notes_rev` (migration 042), or `NULL` in a read-only database older than it
/// (`steno mcp`).
pub(super) fn action_check_notes_rev_col(c: &Connection, alias: &str) -> rusqlite::Result<String> {
    if !c.is_readonly(rusqlite::MAIN_DB)? {
        return Ok(format!("{alias}check_notes_rev"));
    }
    let has: bool =
        c.query_row("SELECT EXISTS (SELECT 1 FROM pragma_table_info('actions') WHERE name = 'check_notes_rev')", [], |r| r.get(0))?;
    Ok(if has { format!("{alias}check_notes_rev") } else { "NULL".into() })
}

/// An action followed by its meeting's title and start, then the name given to its owner's
/// speaker in that meeting (`LEFT JOIN speakers s` on the owner's label), then `check_notes_rev`.
fn listed_action_row(r: &Row<'_>, rev: i64) -> rusqlite::Result<Action> {
    let mut a = action_row_at(r, rev, 13)?;
    a.meeting_title = r.get(10)?;
    a.meeting_started_at = r.get(11)?;
    a.owner_display_name = r.get(12)?;
    Ok(a)
}

fn ids_of<T>(items: &[T], id: impl Fn(&T) -> i64) -> Vec<i64> {
    items.iter().map(id).collect()
}

/// Fills the `source` of the decisions that have one.
fn decisions_with_sources(c: &Connection, mut decisions: Vec<Decision>) -> rusqlite::Result<Vec<Decision>> {
    let mut sources = item_sources(c, SourceTable::Decisions, &ids_of(&decisions, |d| d.id))?;
    for d in &mut decisions {
        d.source = sources.remove(&d.id);
    }
    Ok(decisions)
}

/// Fills the `source` of the actions that have one.
fn actions_with_sources(c: &Connection, mut actions: Vec<Action>) -> rusqlite::Result<Vec<Action>> {
    let mut sources = item_sources(c, SourceTable::Actions, &ids_of(&actions, |a| a.id))?;
    for a in &mut actions {
        a.source = sources.remove(&a.id);
    }
    Ok(actions)
}

/// Decision of an earlier meeting of the project that still stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CarriedDecision {
    pub id: i64,
    pub text: String,
    pub meeting_start: String,
}

/// Decision of an earlier meeting that a meeting replaced (the automatic export says so).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ReplacedEarlier {
    pub text: String,
    /// Text of the decision that replaced it.
    pub by: String,
    pub meeting_title: Option<String>,
    pub meeting_started_at: String,
}

/// Earlier action restated with a due date. The row keeps its place; the date given again replaces
/// the old one, only while the action is still the one that was sent (`text`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ContinuedAction {
    pub id: i64,
    pub text: String,
    pub due: String,
}

/// A summary about to be saved (see [`Db::save_summary`]).
#[derive(Debug)]
pub(crate) struct NewSummary<'a> {
    pub meeting_id: &'a str,
    pub scope: &'a RunScope,
    pub markdown: &'a str,
    pub provider: Option<&'a str>,
    pub model: Option<&'a str>,
    pub decisions: &'a [String],
    /// The meeting's own actions.
    pub actions: &'a [NewAction],
    pub continued: &'a [ContinuedAction],
    pub replaced: &'a [ReplacedDecision],
    /// The transcript's chapters and the extracts it suggests (issue #1030): they replace the
    /// meeting's.
    pub chapters: &'a [super::NewChapter],
    pub suggestions: &'a [super::NewSuggestion],
    /// The sentences each decision comes from, by position in `decisions`; missing or empty: none.
    pub decision_sources: &'a [Vec<i64>],
    /// The sentences each of the meeting's own actions comes from, by position in `actions`.
    pub action_sources: &'a [Vec<i64>],
}

/// A version of a summary as the tables hold it: `report_versions`, and `reports` for the current one.
struct StoredReport<'a> {
    markdown: &'a str,
    generated_at: &'a str,
    provider: Option<&'a str>,
    model: Option<&'a str>,
    correlated: bool,
    edited: bool,
    correlation_notes_rev: Option<i64>,
}

/// Adds a version of the summary after the others and makes it the current one; returns its number.
fn store_report(t: &Transaction<'_>, meeting_id: &str, s: &StoredReport<'_>) -> rusqlite::Result<i64> {
    let version: i64 =
        t.query_row("SELECT COALESCE(MAX(version),0)+1 FROM report_versions WHERE meeting_id=?1", [meeting_id], |r| r.get(0))?;
    t.execute(
        "INSERT INTO report_versions (meeting_id, version, markdown, generated_at, provider, model, correlated, edited, correlation_notes_rev) \
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
        params![
            meeting_id,
            version,
            s.markdown,
            s.generated_at,
            s.provider,
            s.model,
            s.correlated as i64,
            s.edited as i64,
            s.correlation_notes_rev
        ],
    )?;
    t.execute(
        "INSERT INTO reports (meeting_id, markdown, generated_at, provider, model, correlated, version, edited, correlation_notes_rev) \
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9) \
         ON CONFLICT(meeting_id) DO UPDATE SET markdown=excluded.markdown, generated_at=excluded.generated_at, \
         provider=excluded.provider, model=excluded.model, correlated=excluded.correlated, version=excluded.version, \
         edited=excluded.edited, correlation_notes_rev=excluded.correlation_notes_rev",
        params![
            meeting_id,
            s.markdown,
            s.generated_at,
            s.provider,
            s.model,
            s.correlated as i64,
            version,
            s.edited as i64,
            s.correlation_notes_rev
        ],
    )?;
    Ok(version)
}

pub(super) fn save_report(
    t: &Transaction<'_>,
    meeting_id: &str,
    markdown: &str,
    provider: Option<&str>,
    model: Option<&str>,
    correlated: bool,
) -> rusqlite::Result<i64> {
    store_report(
        t,
        meeting_id,
        &StoredReport { markdown, generated_at: &now_iso(), provider, model, correlated, edited: false, correlation_notes_rev: None },
    )
}

/// The current version of a meeting's summary and its `correlation_notes_rev`, `None` when it has none.
fn current_report_with_rev(t: &Transaction<'_>, meeting_id: &str) -> rusqlite::Result<Option<(Report, Option<i64>)>> {
    let rev = notes_rev(t)?;
    t.query_row(
        "SELECT meeting_id, markdown, generated_at, provider, model, correlated, version, edited, correlation_notes_rev \
         FROM reports WHERE meeting_id=?1",
        [meeting_id],
        |r| Ok((report_row_at(r, rev)?, r.get(8)?)),
    )
    .optional()
}

/// The current version of a meeting's summary, `None` when it has none.
fn current_report(t: &Transaction<'_>, meeting_id: &str) -> rusqlite::Result<Option<Report>> {
    Ok(current_report_with_rev(t, meeting_id)?.map(|(r, _)| r))
}

/// Texts of the rows of `table` (`decisions` or `actions`) that a merged `.steno` file added to the
/// meeting (`merged_from`): they stay when its summary is written again.
fn merged_items(t: &Transaction<'_>, table: &str, meeting_id: &str) -> rusqlite::Result<crate::share::merge::Items> {
    let mut st = t.prepare(&format!("SELECT COALESCE(text, '') FROM {table} WHERE meeting_id=?1 AND merged_from IS NOT NULL"))?;
    let texts = st.query_map([meeting_id], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(crate::share::merge::Items::new(texts.iter().map(String::as_str)))
}

/// Replaces the meeting's references, except those a merged `.steno` file added (`merged_from`):
/// they stay, and a new one with the same link is left out.
pub(super) fn replace_refs(t: &Transaction<'_>, meeting_id: &str, refs: &[ReportRef]) -> rusqlite::Result<()> {
    let merged: std::collections::HashSet<String> = {
        let mut st = t.prepare("SELECT url FROM report_refs WHERE meeting_id=?1 AND merged_from IS NOT NULL AND url IS NOT NULL")?;
        let rows = st.query_map([meeting_id], |r| r.get::<_, String>(0))?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    t.execute("DELETE FROM report_refs WHERE meeting_id=?1 AND merged_from IS NULL", [meeting_id])?;
    for r in refs.iter().filter(|r| r.url.as_deref().is_none_or(|u| !merged.contains(u.trim()))) {
        t.execute(
            "INSERT INTO report_refs (meeting_id, kind, ref, title, url, verified, note) VALUES (?1,?2,?3,?4,?5,?6,?7)",
            params![meeting_id, r.kind, r.reference, r.title, r.url, r.verified as i64, r.note],
        )?;
    }
    Ok(())
}

/// An action of the meeting a summary written again may take (`merged_from IS NULL`).
struct HeldAction {
    id: i64,
    owner: Option<String>,
    text: String,
    /// Added by the user (`source = 'user'`): kept even when the summary leaves it out.
    by_user: bool,
}

/// The significant words of an action's text: normalized (`crate::text::normalize`), of at least 3
/// characters or holding a digit.
fn action_words(text: &str) -> std::collections::BTreeSet<String> {
    crate::text::normalize(text)
        .split(' ')
        .filter(|w| w.chars().count() >= 3 || w.chars().any(|c| c.is_ascii_digit()))
        .map(str::to_string)
        .collect()
}

/// Two owners that may be the same person: one is missing, or the same once normalized, or one
/// starts with the other's words (« Léa » and « Léa Martin »).
fn same_owner(a: Option<&str>, b: Option<&str>) -> bool {
    let (a, b) = (crate::text::normalize(a.unwrap_or("")), crate::text::normalize(b.unwrap_or("")));
    a.is_empty() || b.is_empty() || a == b || a.starts_with(&format!("{b} ")) || b.starts_with(&format!("{a} "))
}

/// How close an action written by a summary is to one the meeting holds, or `None` if they are two
/// actions. Their owners may be the same person, and either their texts are the same once normalized
/// (2.0), or they share at least 70 % of their significant words ([`action_words`], Jaccard index)
/// with the same words holding a digit (a ticket, a date): « Publier l'export CSV » and « Publier
/// export CSV » are one action, « Corriger APP-1234 » and « Corriger APP-1235 » two.
fn action_match(held: &HeldAction, new: &NewAction) -> Option<f64> {
    if !same_owner(held.owner.as_deref(), new.owner.as_deref()) {
        return None;
    }
    if crate::text::normalize(&held.text) == crate::text::normalize(&new.text) {
        return Some(2.0);
    }
    let (a, b) = (action_words(&held.text), action_words(&new.text));
    let numbered =
        |w: &std::collections::BTreeSet<String>| w.iter().filter(|x| x.chars().any(|c| c.is_ascii_digit())).cloned().collect::<Vec<_>>();
    if a.is_empty() || b.is_empty() || numbered(&a) != numbered(&b) {
        return None;
    }
    #[expect(clippy::cast_precision_loss, reason = "word counts of one action")]
    let score = a.intersection(&b).count() as f64 / a.union(&b).count() as f64;
    (score >= 0.7).then_some(score)
}

/// The meeting's actions written by a summary become `actions` (those a merged file added aside),
/// keeping the user's progress (issue #188). Each new action takes the row it matches best
/// ([`action_match`], each row taken once): the row keeps its id and status ("done"), takes the new
/// wording, owner (when one is given) and due date, except a due date a later meeting moved
/// (`due_restated`), and loses the agent's check, as a new row would. The other new actions are
/// inserted; the rows left over are deleted, except those the user added (`source = 'user'`).
/// Returns the row of each action, in the order given.
fn replace_actions<'a>(t: &Transaction<'_>, meeting_id: &str, actions: impl Iterator<Item = &'a NewAction>) -> rusqlite::Result<Vec<i64>> {
    let held: Vec<HeldAction> = {
        let mut st =
            t.prepare("SELECT id, owner, COALESCE(text, ''), source FROM actions WHERE meeting_id=?1 AND merged_from IS NULL ORDER BY id")?;
        let rows = st.query_map([meeting_id], |r| {
            Ok(HeldAction { id: r.get(0)?, owner: r.get(1)?, text: r.get(2)?, by_user: r.get::<_, String>(3)? == "user" })
        })?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    let actions: Vec<&NewAction> = actions.collect();
    // Best pairs first; on a tie, the earlier action and row.
    let mut pairs: Vec<(f64, usize, usize)> = actions
        .iter()
        .enumerate()
        .flat_map(|(i, a)| held.iter().enumerate().filter_map(move |(j, h)| action_match(h, a).map(|s| (s, i, j))))
        .collect();
    pairs.sort_by(|x, y| y.0.total_cmp(&x.0).then(x.1.cmp(&y.1)).then(x.2.cmp(&y.2)));
    let (mut row_of, mut taken) = (vec![None; actions.len()], vec![false; held.len()]);
    for (_, i, j) in pairs {
        if row_of[i].is_none() && !taken[j] {
            row_of[i] = Some(held[j].id);
            taken[j] = true;
        }
    }
    for (h, _) in held.iter().zip(&taken).filter(|(h, taken)| !**taken && !h.by_user) {
        t.execute("DELETE FROM actions WHERE id=?1", [h.id])?;
    }
    let mut rows = Vec::with_capacity(actions.len());
    for (NewAction { owner, text, due }, row) in actions.iter().zip(row_of) {
        rows.push(match row {
            Some(id) => {
                t.execute(
                    "UPDATE actions SET owner=COALESCE(?2, owner), text=?3, due=CASE WHEN due_restated=0 THEN ?4 ELSE due END, \
                     check_status=NULL, check_evidence=NULL, check_url=NULL, checked_at=NULL, check_notes_rev=NULL WHERE id=?1",
                    params![id, owner, text, due],
                )?;
                id
            }
            None => {
                t.execute(
                    "INSERT INTO actions (meeting_id, owner, text, due, status) VALUES (?1,?2,?3,?4,'open')",
                    params![meeting_id, owner, text, due],
                )?;
                t.last_insert_rowid()
            }
        });
    }
    Ok(rows)
}

/// The row of each decision and each action a summary gave, by position in its `decisions` and
/// `actions`: `None` for one left out as a merged file's.
type ItemRows = (Vec<Option<i64>>, Vec<Option<i64>>);

/// Replaces the meeting's decisions and actions, except those a merged `.steno` file added
/// (`merged_from`): they stay, and the new ones that are the same (`crate::share::merge::Items`) are
/// left out. A decision written again keeps its row (see [`replace_decisions`]).
///
/// Returns the row of each decision and each action ([`ItemRows`]).
fn replace_decisions_actions(
    t: &Transaction<'_>,
    meeting_id: &str,
    decisions: &[String],
    actions: &[NewAction],
) -> rusqlite::Result<ItemRows> {
    let now = now_iso();
    let (merged_decisions, merged_actions) = (merged_items(t, "decisions", meeting_id)?, merged_items(t, "actions", meeting_id)?);
    let kept_decisions: Vec<bool> = decisions.iter().map(|d| !merged_decisions.has(d)).collect();
    let kept_actions: Vec<bool> = actions.iter().map(|a| !merged_actions.has(&a.text)).collect();
    let decision_rows = replace_decisions(t, meeting_id, kept_items(decisions, &kept_decisions), &now)?;
    let action_rows = replace_actions(t, meeting_id, kept_items(actions, &kept_actions))?;
    Ok((aligned(&kept_decisions, decision_rows), aligned(&kept_actions, action_rows)))
}

/// The items whose `keep` is true.
fn kept_items<'a, T>(items: &'a [T], keep: &'a [bool]) -> impl Iterator<Item = &'a T> {
    items.iter().zip(keep).filter(|(_, k)| **k).map(|(item, _)| item)
}

/// The rows of the kept items (`rows`, in order) back at their items' positions; `None` for an item
/// left out.
fn aligned(keep: &[bool], rows: Vec<i64>) -> Vec<Option<i64>> {
    let mut rows = rows.into_iter();
    keep.iter().map(|k| if *k { rows.next() } else { None }).collect()
}

/// The sentences at position `i` of a summary's sources; none when the list is shorter.
fn source_at(sources: &[Vec<i64>], i: usize) -> &[i64] {
    sources.get(i).map_or(&[], Vec::as_slice)
}

/// Writes the sources of the decisions and actions a summary just wrote (their rows by position,
/// from [`replace_decisions_actions`]). A decision takes its own (none clears them). An action takes its
/// own when it has some; given none, it loses its old ones, except one the user added
/// (`source = 'user'`), which keeps those it has. The rows the summary did not write are untouched.
fn save_item_sources(t: &Transaction<'_>, s: &NewSummary<'_>, (decision_rows, action_rows): ItemRows) -> rusqlite::Result<()> {
    for (i, row) in decision_rows.into_iter().enumerate() {
        if let Some(id) = row {
            replace_item_sources(t, s.meeting_id, SourceTable::Decisions, id, source_at(s.decision_sources, i))?;
        }
    }
    for (i, row) in action_rows.into_iter().enumerate() {
        let Some(id) = row else { continue };
        let segment_ids = source_at(s.action_sources, i);
        let by_user = || t.query_row("SELECT source = 'user' FROM actions WHERE id=?1", [id], |r| r.get::<_, bool>(0));
        if !segment_ids.is_empty() || !by_user()? {
            replace_item_sources(t, s.meeting_id, SourceTable::Actions, id, segment_ids)?;
        }
    }
    Ok(())
}

/// The meeting's decisions become `decisions` (those a merged file added aside). Each one takes the
/// first row left whose text is the same once normalized (`crate::text::normalize`): the row keeps
/// its id, date and the mark of a later meeting that replaced it (`replaced_in`), and takes the new
/// wording. The others are inserted, and the rows left over are deleted. Returns the row of each
/// decision, in the order given.
fn replace_decisions<'a>(
    t: &Transaction<'_>,
    meeting_id: &str,
    decisions: impl Iterator<Item = &'a String>,
    now: &str,
) -> rusqlite::Result<Vec<i64>> {
    let mut left: Vec<(i64, String)> = {
        let mut st = t.prepare("SELECT id, COALESCE(text, '') FROM decisions WHERE meeting_id=?1 AND merged_from IS NULL ORDER BY id")?;
        let rows = st.query_map([meeting_id], |r| Ok((r.get::<_, i64>(0)?, crate::text::normalize(&r.get::<_, String>(1)?))))?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    let kept: Vec<(&String, Option<i64>)> = decisions
        .map(|d| {
            let key = crate::text::normalize(d);
            (d, left.iter().position(|(_, k)| *k == key).map(|i| left.remove(i).0))
        })
        .collect();
    for (id, _) in left {
        t.execute("DELETE FROM decisions WHERE id=?1", [id])?;
    }
    let mut rows = Vec::with_capacity(kept.len());
    for (d, id) in kept {
        rows.push(match id {
            Some(id) => {
                t.execute("UPDATE decisions SET text=?2 WHERE id=?1", params![id, d])?;
                id
            }
            None => {
                t.execute("INSERT INTO decisions (meeting_id, text, created_at) VALUES (?1,?2,?3)", params![meeting_id, d, now])?;
                t.last_insert_rowid()
            }
        });
    }
    Ok(rows)
}

fn set_replaced_decisions(t: &Transaction<'_>, meeting_id: &str, replaced: &[ReplacedDecision]) -> rusqlite::Result<()> {
    let now = now_iso();
    t.execute("UPDATE decisions SET replaced_in=NULL, replaced_by=NULL, replaced_at=NULL WHERE replaced_in=?1", [meeting_id])?;
    for ReplacedDecision { id, by } in replaced {
        t.execute(
            "UPDATE decisions SET replaced_in=?2, replaced_by=?3, replaced_at=?4 WHERE id=?1 AND meeting_id<>?2",
            params![id, meeting_id, by, now],
        )?;
    }
    Ok(())
}

impl Db {
    // ---------------------------------------------------------------- comptes rendus

    /// Enregistre une nouvelle version du compte rendu et renvoie son numéro.
    pub fn save_report(
        &self,
        meeting_id: &str,
        markdown: &str,
        provider: Option<&str>,
        model: Option<&str>,
        correlated: bool,
    ) -> Result<i64> {
        self.tx(|t| save_report(t, meeting_id, markdown, provider, model, correlated))
    }

    /// Saves a meeting's summary with everything it says (decisions, actions, earlier actions and
    /// decisions it changes), in one step and only while everything it was written from may still
    /// be read. Returns its version.
    pub(crate) fn save_summary(&self, s: &NewSummary<'_>) -> Result<i64> {
        self.try_tx(|t| {
            super::privacy::require_readable(t, s.scope)?;
            let version = save_report(t, s.meeting_id, s.markdown, s.provider, s.model, false)?;
            for ContinuedAction { id, text, due } in s.continued {
                t.execute(
                    "UPDATE actions SET due=?3, due_restated=1 WHERE id=?1 AND COALESCE(text, '')=?2 AND status='open'",
                    params![id, text, due],
                )?;
            }
            let rows = replace_decisions_actions(t, s.meeting_id, s.decisions, s.actions)?;
            save_item_sources(t, s, rows)?;
            fill_user_action_sources(t, s.meeting_id)?;
            set_replaced_decisions(t, s.meeting_id, s.replaced)?;
            super::chapters::replace_outline(t, s.meeting_id, s.chapters, s.suggestions)?;
            Ok(version)
        })
    }

    /// Saves a correlated version of a summary with its references, in one step and only while
    /// everything it was written from may still be read. Records `scope.notes_rev` when the run
    /// could read notes (`steno` ticked as a connector, #1191). Returns its version.
    pub(crate) fn save_correlation(
        &self,
        meeting_id: &str,
        scope: &RunScope,
        markdown: &str,
        (provider, model): (&str, Option<&str>),
        refs: &[ReportRef],
    ) -> Result<i64> {
        self.try_tx(|t| {
            super::privacy::require_readable(t, scope)?;
            let version = store_report(
                t,
                meeting_id,
                &StoredReport {
                    markdown,
                    generated_at: &now_iso(),
                    provider: Some(provider),
                    model,
                    correlated: true,
                    edited: false,
                    correlation_notes_rev: scope.notes_rev,
                },
            )?;
            replace_refs(t, meeting_id, refs)?;
            Ok(version)
        })
    }

    /// Saves `markdown` as a new version written by hand, from the current one: it keeps the
    /// current one's agent, correlation and `correlation_notes_rev`, and the version is `edited`.
    /// The same text as the current one adds nothing. `None` when the meeting has no summary.
    pub(crate) fn edit_report(&self, meeting_id: &str, markdown: &str) -> Result<Option<Report>> {
        self.tx(|t| {
            let Some((current, correlation_notes_rev)) = current_report_with_rev(t, meeting_id)? else { return Ok(None) };
            if current.markdown == markdown {
                return Ok(Some(current));
            }
            store_report(
                t,
                meeting_id,
                &StoredReport {
                    markdown,
                    generated_at: &now_iso(),
                    provider: current.provider.as_deref(),
                    model: current.model.as_deref(),
                    correlated: current.correlated,
                    edited: true,
                    correlation_notes_rev,
                },
            )?;
            current_report(t, meeting_id)
        })
    }

    /// Makes an earlier version the current one again: a copy of it added as the newest version,
    /// with its text, agent, date, correlation, `correlation_notes_rev` and whether the user wrote
    /// it, so the history keeps every version. `None` when the version does not exist.
    pub(crate) fn restore_report_version(&self, meeting_id: &str, version: i64) -> Result<Option<Report>> {
        self.tx(|t| {
            let rev = notes_rev(t)?;
            let old = t
                .query_row(
                    "SELECT meeting_id, markdown, generated_at, provider, model, correlated, version, edited, correlation_notes_rev \
                     FROM report_versions WHERE meeting_id=?1 AND version=?2",
                    params![meeting_id, version],
                    |r| Ok((report_row_at(r, rev)?, r.get::<_, Option<i64>>(8)?)),
                )
                .optional()?;
            let (Some((old, old_notes_rev)), Some(current)) = (old, current_report(t, meeting_id)?) else { return Ok(None) };
            if current.markdown != old.markdown {
                store_report(
                    t,
                    meeting_id,
                    &StoredReport {
                        markdown: &old.markdown,
                        generated_at: &old.generated_at,
                        provider: old.provider.as_deref(),
                        model: old.model.as_deref(),
                        correlated: old.correlated,
                        edited: old.edited,
                        correlation_notes_rev: old_notes_rev,
                    },
                )?;
            }
            current_report(t, meeting_id)
        })
    }

    pub fn get_report(&self, meeting_id: &str) -> Result<Option<Report>> {
        self.with(|c| {
            let rev = notes_rev(c)?;
            let col = report_notes_rev_col(c, "reports", "")?;
            c.query_row(
                &format!(
                    "SELECT meeting_id, markdown, generated_at, provider, model, correlated, version, edited, {col} \
                     FROM reports WHERE meeting_id=?1"
                ),
                [meeting_id],
                |r| report_row_at(r, rev),
            )
            .optional()
        })
    }

    /// The meeting's summary for an agent prompt, `steno mcp` or an export/share: when its
    /// correlation ran with `steno` ticked and a public note has since turned confidential or been
    /// deleted (`correlation_stale`, #1191), the correlation section is stripped and `correlated`
    /// is reported as `false`.
    pub fn public_report(&self, meeting_id: &str) -> Result<Option<Report>> {
        Ok(self.get_report(meeting_id)?.map(|mut r| {
            if r.correlation_stale {
                r.markdown = crate::report::remove_section(&r.markdown, crate::correlate::SECTION);
                r.correlated = false;
                r.correlation_stale = false;
            }
            r
        }))
    }

    pub fn get_report_version(&self, meeting_id: &str, version: i64) -> Result<Option<Report>> {
        self.with(|c| {
            let rev = notes_rev(c)?;
            let col = report_notes_rev_col(c, "report_versions", "")?;
            c.query_row(
                &format!(
                    "SELECT meeting_id, markdown, generated_at, provider, model, correlated, version, edited, {col} \
                     FROM report_versions WHERE meeting_id=?1 AND version=?2"
                ),
                params![meeting_id, version],
                |r| report_row_at(r, rev),
            )
            .optional()
        })
    }

    pub(crate) fn report_versions(&self, meeting_id: &str) -> Result<Vec<ReportVersion>> {
        self.with(|c| {
            let mut st = c.prepare(
                "SELECT version, generated_at, correlated, edited FROM report_versions WHERE meeting_id=?1 ORDER BY version DESC",
            )?;
            let rows = st.query_map([meeting_id], |r| {
                Ok(ReportVersion {
                    version: r.get(0)?,
                    generated_at: r.get::<_, Option<String>>(1)?.unwrap_or_default(),
                    correlated: b(r.get(2)?),
                    edited: b(r.get(3)?),
                })
            })?;
            rows.collect()
        })
    }

    pub fn refs(&self, meeting_id: &str) -> Result<Vec<ReportRef>> {
        self.with(|c| {
            let mut st = c.prepare("SELECT id, kind, ref, title, url, verified, note FROM report_refs WHERE meeting_id=?1 ORDER BY id")?;
            let rows = st.query_map([meeting_id], |r| {
                Ok(ReportRef {
                    id: r.get(0)?,
                    kind: r.get::<_, Option<String>>(1)?.unwrap_or_default(),
                    reference: r.get::<_, Option<String>>(2)?.unwrap_or_default(),
                    title: r.get(3)?,
                    url: r.get(4)?,
                    verified: b(r.get::<_, Option<i64>>(5)?.unwrap_or(0)),
                    note: r.get(6)?,
                })
            })?;
            rows.collect()
        })
    }

    // ---------------------------------------------------------------- décisions et actions

    /// Replaces a meeting's decisions and the actions its summary wrote, keeping the user's progress
    /// on those actions: done marks, due dates a later meeting moved, actions the user noted.
    pub fn replace_decisions_actions(&self, meeting_id: &str, decisions: &[String], actions: &[NewAction]) -> Result<()> {
        self.tx(|t| replace_decisions_actions(t, meeting_id, decisions, actions).map(|_| ()))
    }

    /// Adds an action the user noted (by voice or typed while listening): a summary written again
    /// keeps it (`source = 'user'`).
    pub(crate) fn add_action(&self, meeting_id: &str, owner: Option<&str>, text: &str, due: Option<&str>) -> Result<i64> {
        self.with(|c| {
            c.execute(
                "INSERT INTO actions (meeting_id, owner, text, due, status, source) VALUES (?1,?2,?3,?4,'open','user')",
                params![meeting_id, owner, text, due],
            )?;
            Ok(c.last_insert_rowid())
        })
    }

    pub fn decisions(&self, meeting_id: &str) -> Result<Vec<Decision>> {
        self.with(|c| {
            let mut st = c.prepare(
                "SELECT id, meeting_id, text, created_at, replaced_in, replaced_by FROM decisions WHERE meeting_id=?1 ORDER BY id",
            )?;
            let rows = st.query_map([meeting_id], |r| {
                Ok(Decision {
                    id: r.get(0)?,
                    meeting_id: r.get(1)?,
                    text: r.get::<_, Option<String>>(2)?.unwrap_or_default(),
                    created_at: r.get::<_, Option<String>>(3)?.unwrap_or_default(),
                    replaced_in: r.get(4)?,
                    replaced_by: r.get::<_, Option<String>>(4)?.and(r.get(5)?),
                    meeting_title: None,
                    source: None,
                })
            })?;
            decisions_with_sources(c, rows.collect::<rusqlite::Result<Vec<_>>>()?)
        })
    }

    /// Decisions of other meetings that `meeting_id` replaced, oldest first; never one of a
    /// confidential meeting.
    pub(crate) fn decisions_replaced_in(&self, meeting_id: &str) -> Result<Vec<ReplacedEarlier>> {
        self.with(|c| {
            let mut st = c.prepare(
                "SELECT d.text, d.replaced_by, m.title, m.started_at FROM decisions d JOIN meetings m ON m.id = d.meeting_id \
                 WHERE d.replaced_in = ?1 AND m.id <> ?1 AND m.confidential = 0 AND COALESCE(d.text, '') <> '' \
                 ORDER BY unixepoch(m.started_at), d.id",
            )?;
            let rows = st.query_map([meeting_id], |r| {
                Ok(ReplacedEarlier {
                    text: r.get(0)?,
                    by: r.get::<_, Option<String>>(1)?.unwrap_or_default(),
                    meeting_title: r.get(2)?,
                    meeting_started_at: r.get(3)?,
                })
            })?;
            rows.collect()
        })
    }

    /// Decisions since a date, of one project's meetings when `project_id` is given.
    pub fn list_decisions(&self, since: Option<&str>, project_id: Option<i64>) -> Result<Vec<Decision>> {
        self.with(|c| {
            let mut st = c.prepare(
                "SELECT d.id, d.meeting_id, d.text, m.started_at, d.replaced_in, d.replaced_by, m.title FROM decisions d JOIN meetings m ON m.id=d.meeting_id \
                 WHERE (?1 IS NULL OR m.started_at >= ?1) AND (?2 IS NULL OR m.project_id = ?2) \
                 ORDER BY unixepoch(m.started_at) DESC, d.id",
            )?;
            let rows = st.query_map(params![since, project_id], |r| {
                Ok(Decision {
                    id: r.get(0)?,
                    meeting_id: r.get(1)?,
                    text: r.get::<_, Option<String>>(2)?.unwrap_or_default(),
                    created_at: r.get::<_, Option<String>>(3)?.unwrap_or_default(),
                    replaced_in: r.get(4)?,
                    replaced_by: r.get::<_, Option<String>>(4)?.and(r.get(5)?),
                    meeting_title: r.get(6)?,
                    source: None,
                })
            })?;
            decisions_with_sources(c, rows.collect::<rusqlite::Result<Vec<_>>>()?)
        })
    }

    /// Standing decisions of the project's earlier meetings (not confidential, not replaced, or
    /// replaced by `meeting_id` itself, whose summary is being written again), most recent first.
    pub(crate) fn standing_decisions_before(&self, project_id: i64, meeting_id: &str) -> Result<Vec<CarriedDecision>> {
        self.with(|c| {
            let mut st = c.prepare(
                "SELECT d.id, d.text, m.started_at FROM decisions d JOIN meetings m ON m.id = d.meeting_id \
                 WHERE m.project_id = ?1 AND m.id <> ?2 AND m.confidential = 0 \
                   AND (d.replaced_in IS NULL OR d.replaced_in = ?2) AND COALESCE(d.text, '') <> '' \
                   AND unixepoch(m.started_at) < (SELECT unixepoch(started_at) FROM meetings WHERE id = ?2) \
                 ORDER BY unixepoch(m.started_at) DESC, d.id LIMIT 30",
            )?;
            let rows = st.query_map(params![project_id, meeting_id], |r| {
                Ok(CarriedDecision { id: r.get(0)?, text: r.get(1)?, meeting_start: r.get(2)? })
            })?;
            rows.collect()
        })
    }

    /// Marks the decisions a meeting replaced, after first restoring those it had marked (its
    /// summary is being written again).
    pub fn set_replaced_decisions(&self, meeting_id: &str, replaced: &[ReplacedDecision]) -> Result<()> {
        self.tx(|t| set_replaced_decisions(t, meeting_id, replaced))
    }

    /// The decision stands again (the user says it was not replaced). `false` if it does not exist.
    pub(crate) fn restore_decision(&self, id: i64) -> Result<bool> {
        let n = self.with(|c| c.execute("UPDATE decisions SET replaced_in=NULL, replaced_by=NULL, replaced_at=NULL WHERE id=?1", [id]))?;
        Ok(n > 0)
    }

    pub fn actions(&self, meeting_id: &str) -> Result<Vec<Action>> {
        self.with(|c| {
            let rev = notes_rev(c)?;
            let col = action_check_notes_rev_col(c, "")?;
            let mut st = c.prepare(&format!(
                "SELECT id, meeting_id, owner, text, due, status, check_status, check_evidence, check_url, checked_at, {col} \
                 FROM actions WHERE meeting_id=?1 ORDER BY id"
            ))?;
            let rows = st.query_map([meeting_id], |r| action_row_at(r, rev, 10))?;
            actions_with_sources(c, rows.collect::<rusqlite::Result<Vec<_>>>()?)
        })
    }

    /// Open actions of the project's non-confidential meetings, most recent meeting first.
    pub(crate) fn readable_open_actions(&self, project_id: i64) -> Result<Vec<Action>> {
        self.with(|c| {
            let rev = notes_rev(c)?;
            let col = action_check_notes_rev_col(c, "a.")?;
            let mut st = c.prepare(&format!(
                "SELECT a.id, a.meeting_id, a.owner, a.text, a.due, a.status, a.check_status, a.check_evidence, a.check_url, a.checked_at, \
                 m.title, m.started_at, s.display_name, {col} \
                 FROM actions a JOIN meetings m ON m.id=a.meeting_id \
                 LEFT JOIN speakers s ON s.meeting_id=a.meeting_id AND s.label=a.owner \
                 WHERE a.status='open' AND m.project_id=?1 AND m.confidential=0 ORDER BY unixepoch(m.started_at) DESC, a.id"
            ))?;
            let rows = st.query_map([project_id], |r| listed_action_row(r, rev))?;
            rows.collect()
        })
    }

    pub fn list_actions(&self, f: &ActionFilter) -> Result<Vec<Action>> {
        self.with(|c| {
            let rev = notes_rev(c)?;
            let col = action_check_notes_rev_col(c, "a.")?;
            let mut st = c.prepare(&format!(
                "SELECT a.id, a.meeting_id, a.owner, a.text, a.due, a.status, a.check_status, a.check_evidence, a.check_url, a.checked_at, \
                 m.title, m.started_at, s.display_name, {col} \
                 FROM actions a JOIN meetings m ON m.id=a.meeting_id \
                 LEFT JOIN speakers s ON s.meeting_id=a.meeting_id AND s.label=a.owner \
                 WHERE (?1 IS NULL OR a.status=?1) \
                   AND (?2 IS NULL OR a.owner LIKE '%' || ?2 || '%') \
                   AND (?3 IS NULL OR m.started_at >= ?3) \
                   AND (?4 IS NULL OR substr(m.started_at,1,10) <= ?4) \
                   AND (?5 IS NULL OR m.project_id = ?5) \
                 ORDER BY a.status='done', unixepoch(m.started_at) DESC, a.id"
            ))?;
            let rows = st.query_map(params![f.status, f.owner, f.from, f.to, f.project_id], |r| listed_action_row(r, rev))?;
            actions_with_sources(c, rows.collect::<rusqlite::Result<Vec<_>>>()?)
        })
    }

    /// Clears the agent's check of an action. `false` when the action does not exist.
    pub(crate) fn clear_action_check(&self, id: i64) -> Result<bool> {
        let n = self.with(|c| {
            c.execute(
                "UPDATE actions SET check_status=NULL, check_evidence=NULL, check_url=NULL, checked_at=NULL, check_notes_rev=NULL \
                 WHERE id=?1",
                [id],
            )
        })?;
        Ok(n > 0)
    }

    /// Sets or clears the check of an action, whatever the agent was asked.
    #[cfg(test)]
    pub(crate) fn set_action_check(&self, id: i64, check: Option<(CheckStatus, &str, Option<&str>)>) -> Result<bool> {
        let Some((status, evidence, url)) = check else { return self.clear_action_check(id) };
        let n = self.with(|c| {
            c.execute(
                "UPDATE actions SET check_status=?2, check_evidence=?3, check_url=?4, checked_at=?5, check_notes_rev=NULL WHERE id=?1",
                params![id, status, evidence, url, now_iso()],
            )
        })?;
        Ok(n > 0)
    }

    /// Stores the agent's checks of a project's actions, in one step and only while everything the
    /// run read may still be read. Each one only while its row still holds the same text, in the same
    /// readable meeting of the project: a summary written again may give its id to another action.
    /// Records `scope.notes_rev` when the run could read notes (#1191).
    /// Returns how many of them say the action is done.
    pub(crate) fn save_action_checks(&self, project_id: i64, scope: &RunScope, checks: &[(&Action, &Check)]) -> Result<usize> {
        self.try_tx(|t| {
            super::privacy::require_readable(t, scope)?;
            let mut done = 0;
            for (sent, c) in checks {
                let n = t.execute(
                    "UPDATE actions SET check_status=?2, check_evidence=?3, check_url=?4, checked_at=?5, check_notes_rev=?9 \
                     WHERE id=?1 AND meeting_id=?6 AND COALESCE(text, '')=?7 \
                       AND EXISTS (SELECT 1 FROM meetings m JOIN projects p ON p.id = m.project_id \
                                   WHERE m.id=?6 AND m.confidential=0 AND p.id=?8 AND p.confidential=0)",
                    params![sent.id, c.status, c.evidence, c.url, now_iso(), sent.meeting_id, sent.text, project_id, scope.notes_rev],
                )?;
                if n > 0 && c.status == CheckStatus::Done {
                    done += 1;
                }
            }
            Ok(done)
        })
    }

    pub fn set_action_status(&self, id: i64, status: &str) -> Result<()> {
        self.with(|c| c.execute("UPDATE actions SET status=?2 WHERE id=?1", params![id, status]))?;
        Ok(())
    }

    // ---------------------------------------------------------------- brouillons

    pub(crate) fn add_draft(&self, meeting_id: &str, kind: &str, target: Option<&str>, body: &str) -> Result<()> {
        self.with(|c| {
            c.execute(
                "INSERT INTO drafts (meeting_id, kind, target, body, created_at) VALUES (?1,?2,?3,?4,?5)",
                params![meeting_id, kind, target, body, now_iso()],
            )
        })?;
        Ok(())
    }

    pub(crate) fn clear_drafts(&self, meeting_id: &str) -> Result<()> {
        self.with(|c| c.execute("DELETE FROM drafts WHERE meeting_id=?1", [meeting_id]))?;
        Ok(())
    }

    pub(crate) fn drafts(&self, meeting_id: &str) -> Result<Vec<Draft>> {
        self.with(|c| {
            let mut st = c.prepare("SELECT id, kind, target, body, created_at FROM drafts WHERE meeting_id=?1 ORDER BY id")?;
            let rows = st.query_map([meeting_id], |r| {
                Ok(Draft {
                    id: r.get(0)?,
                    kind: r.get::<_, Option<String>>(1)?.unwrap_or_default(),
                    target: r.get(2)?,
                    body: r.get::<_, Option<String>>(3)?.unwrap_or_default(),
                    created_at: r.get::<_, Option<String>>(4)?.unwrap_or_default(),
                })
            })?;
            rows.collect()
        })
    }

    pub fn meeting_detail(&self, id: &str) -> Result<Option<MeetingDetail>> {
        let Some(meeting) = self.get_meeting(id)? else { return Ok(None) };
        Ok(Some(MeetingDetail {
            speakers: self.speakers(id)?,
            notes: self.notes(id)?,
            requests: self.requests(id)?,
            report: self.get_report(id)?,
            report_versions: self.report_versions(id)?,
            refs: self.refs(id)?,
            decisions: self.decisions(id)?,
            actions: self.actions(id)?,
            drafts: self.drafts(id)?,
            import: self.meeting_import(id)?,
            origin: self.meeting_origin(id)?,
            tags: self.meeting_tags(id)?,
            people: vec![],
            meeting,
        }))
    }
}
