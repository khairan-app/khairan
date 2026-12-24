//! Rows of the note templates (`note_templates`, migration 055, #1172).

use super::Db;
use super::links::MEMO_CONFIDENTIAL;
use super::tags::memo_tags;
use anyhow::{Context, Result, bail};
use rusqlite::{Connection, OptionalExtension, params};

/// The refusal of a name another template has.
const NAME_TAKEN: &str = "un modèle porte déjà ce nom";

/// A stored template, without its text ([`Db::note_template_names`]).
pub(crate) struct TemplateName {
    pub id: i64,
    pub name: String,
    pub confidential: bool,
}

/// A stored template with its text.
pub(crate) struct TemplateRow {
    pub body: String,
    pub tags: Vec<String>,
    /// `None` when the project is gone or archived.
    pub project_id: Option<i64>,
    pub confidential: bool,
}

fn name_of(c: &Connection, id: i64) -> Result<TemplateName> {
    c.query_row("SELECT t.id, t.name, t.confidential FROM note_templates t WHERE t.id=?1", [id], |r| {
        Ok(TemplateName { id: r.get(0)?, name: r.get(1)?, confidential: r.get(2)? })
    })
    .optional()?
    .context("modèle introuvable")
}

fn holder(c: &Connection, name: &str) -> rusqlite::Result<Option<i64>> {
    c.query_row("SELECT id FROM note_templates WHERE name_key=?1", [name.to_lowercase()], |r| r.get(0)).optional()
}

impl Db {
    /// Every template's name, in name order. No text is read.
    pub(crate) fn note_template_names(&self) -> Result<Vec<TemplateName>> {
        self.with(|c| {
            let mut st = c.prepare("SELECT t.id, t.name, t.confidential FROM note_templates t ORDER BY t.name_key")?;
            let rows = st.query_map([], |r| Ok(TemplateName { id: r.get(0)?, name: r.get(1)?, confidential: r.get(2)? }))?;
            rows.collect()
        })
    }

    pub(crate) fn note_template(&self, id: i64) -> Result<Option<TemplateRow>> {
        let sql = "SELECT t.body, t.tags, (SELECT p.id FROM projects p WHERE p.id = t.project_id AND p.archived = 0), t.confidential \
                   FROM note_templates t WHERE t.id=?1";
        self.with(|c| {
            c.query_row(sql, [id], |r| {
                let tags: String = r.get(1)?;
                Ok(TemplateRow {
                    body: r.get(0)?,
                    tags: serde_json::from_str(&tags).unwrap_or_default(),
                    project_id: r.get(2)?,
                    confidential: r.get(3)?,
                })
            })
            .optional()
        })
    }

    /// Makes a template of the live note `memo_id`, under `name`: its text as `text` rewrites it,
    /// its tags, its project and whether it is confidential. With `replace`, the template that has
    /// that name (whatever its case) takes all of these and keeps its id. All or nothing.
    pub(crate) fn save_note_template(
        &self,
        memo_id: i64,
        name: &str,
        replace: bool,
        text: impl Fn(&str) -> String,
    ) -> Result<TemplateName> {
        self.try_tx(|t| {
            let found: Option<(String, Option<i64>, bool)> = t
                .query_row(
                    &format!(
                        "SELECT COALESCE(b.body, ''), memos.project_id, {MEMO_CONFIDENTIAL} FROM memos \
                         LEFT JOIN memo_bodies b ON b.memo_id = memos.id WHERE memos.id=?1 AND memos.deleted_at IS NULL"
                    ),
                    [memo_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .optional()?;
            let Some((body, project_id, confidential)) = found else { bail!("note introuvable") };
            let body = text(&body);
            if body.trim().is_empty() {
                bail!("cette note n’a pas de texte à garder");
            }
            let held = holder(t, name)?;
            if held.is_some() && !replace {
                bail!(NAME_TAKEN);
            }
            let tags = serde_json::to_string(&memo_tags(t, memo_id)?)?;
            // A `NULL` id takes the next one.
            t.execute(
                "INSERT INTO note_templates (id, name, name_key, confidential, project_id, tags, body) VALUES (?1,?2,?3,?4,?5,?6,?7) \
                 ON CONFLICT(id) DO UPDATE SET name=?2, confidential=?4, project_id=?5, tags=?6, body=?7",
                params![held, name, name.to_lowercase(), confidential, project_id, tags, body],
            )?;
            name_of(t, held.unwrap_or_else(|| t.last_insert_rowid()))
        })
    }

    pub(crate) fn rename_note_template(&self, id: i64, name: &str) -> Result<TemplateName> {
        self.try_tx(|t| {
            if holder(t, name)?.is_some_and(|other| other != id) {
                bail!(NAME_TAKEN);
            }
            t.execute("UPDATE note_templates SET name=?2, name_key=?3 WHERE id=?1", params![id, name, name.to_lowercase()])?;
            name_of(t, id)
        })
    }

    /// Whether there was such a template.
    pub(crate) fn delete_note_template(&self, id: i64) -> Result<bool> {
        self.with(|c| Ok(c.execute("DELETE FROM note_templates WHERE id=?1", [id])? > 0))
    }
}
