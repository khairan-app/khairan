//! Note templates (#1172): a text to start a note from, saved from a note, apart from the notes (no
//! list, search, export, agent or server ever reads them). Three are built into the code. Nothing
//! here calls an agent.

use super::Core;
use crate::db::note_templates::TemplateName;
use crate::i18n::tr;
use crate::inbound::links::{Awaited, rewrite_awaited, rewrite_file_references};
use crate::inbound::text::checked_line;
use anyhow::{Result, anyhow, bail};

/// Characters of a template's name.
const MAX_NAME_CHARS: usize = 200;

/// A template as the menus list it: no text.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct NoteTemplate {
    /// Negative for a built-in one.
    pub id: i64,
    pub name: String,
    /// Its text may only go into a confidential note, and a note made from it is confidential.
    pub confidential: bool,
    pub builtin: bool,
}

/// A template's text and what a note made from it takes. `{date}`, `{time}` and `{title}` are left
/// as they are: the interface fills them.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct NoteTemplateText {
    pub body: String,
    pub tags: Vec<String>,
    /// `None` without a project, or when it is gone or archived.
    pub project_id: Option<i64>,
    pub confidential: bool,
}

/// The built-in templates, in the interface language: `(id, name, text)`. Their ids never change.
fn built_in(lang: &str) -> [(i64, String, String); 3] {
    let t = |fr: &str, en: &str| tr(lang, fr, en);
    [
        (
            -1,
            t("Entretien en tête-à-tête", "One-to-one"),
            t(
                "## Entretien du {date}\n\n## Comment ça va\n\n- \n\n## Sujets à aborder\n\n- \n\n## Retours\n\n- \n\n## Actions\n\n- [ ] \n",
                "## One-to-one, {date}\n\n## How things are going\n\n- \n\n## Topics\n\n- \n\n## Feedback\n\n- \n\n## Actions\n\n- [ ] \n",
            ),
        ),
        (
            -2,
            t("Revue de la semaine", "Weekly review"),
            t(
                "## Semaine du {date}\n\n## Ce qui a avancé\n\n- \n\n## Ce qui bloque\n\n- \n\n## La semaine prochaine\n\n- [ ] \n",
                "## Week of {date}\n\n## What moved forward\n\n- \n\n## What is stuck\n\n- \n\n## Next week\n\n- [ ] \n",
            ),
        ),
        (
            -3,
            t("Fiche de lecture", "Reading note"),
            t(
                "## Référence\n\n- Titre : \n- Auteur : \n- Lu le : {date}\n\n## En deux phrases\n\n\n\n## Passages à garder\n\n> \n\n## Ce que j’en retiens\n\n- \n",
                "## Reference\n\n- Title: \n- Author: \n- Read on: {date}\n\n## In two sentences\n\n\n\n## Passages to keep\n\n> \n\n## What I take from it\n\n- \n",
            ),
        ),
    ]
}

fn listed(t: TemplateName) -> NoteTemplate {
    NoteTemplate { id: t.id, name: t.name, confidential: t.confidential, builtin: false }
}

fn checked_name(name: &str) -> Result<String> {
    let name = checked_line("nom du modèle", name, MAX_NAME_CHARS)?;
    if name.is_empty() {
        bail!("le nom du modèle est vide");
    }
    Ok(name)
}

/// Refused for a built-in template.
fn check_own(id: i64) -> Result<()> {
    if id < 0 {
        bail!("un modèle fourni ne se modifie pas");
    }
    Ok(())
}

impl Core {
    /// The user's templates in name order, then the built-in ones. Reads no text.
    pub fn note_templates(&self) -> Result<Vec<NoteTemplate>> {
        let mut all: Vec<NoteTemplate> = self.inner.db.note_template_names()?.into_iter().map(listed).collect();
        all.extend(built_in(self.inner.lang()).into_iter().map(|(id, name, _)| NoteTemplate {
            id,
            name,
            confidential: false,
            builtin: true,
        }));
        Ok(all)
    }

    /// The text of the template `id`, and what a note made from it takes.
    ///
    /// # Errors
    ///
    /// An unknown template.
    pub fn note_template(&self, id: i64) -> Result<NoteTemplateText> {
        if let Some((_, _, body)) = built_in(self.inner.lang()).into_iter().find(|b| b.0 == id) {
            return Ok(NoteTemplateText { body, tags: Vec::new(), project_id: None, confidential: false });
        }
        let row = self.inner.db.note_template(id)?.ok_or_else(|| anyhow!("modèle introuvable"))?;
        Ok(NoteTemplateText { body: row.body, tags: row.tags, project_id: row.project_id, confidential: row.confidential })
    }

    /// Keeps the note `memo_id` as a template named `name`: its text, its tags, its project and
    /// whether it is confidential. References to its attached files become their label as text
    /// (files belong to their note); other references stay as written.
    ///
    /// # Errors
    ///
    /// An empty name or one of more than 200 characters, a name another template has without
    /// `replace`, an unknown or trashed note, and a note whose text is empty.
    pub fn save_note_template(&self, memo_id: i64, name: &str, replace: bool) -> Result<NoteTemplate> {
        let name = checked_name(name)?;
        let without_files =
            |body: &str| rewrite_file_references(&rewrite_awaited(body, Awaited::Files, |label| label.to_string()), |r| r.label.clone());
        Ok(listed(self.inner.db.save_note_template(memo_id, &name, replace, without_files)?))
    }

    /// # Errors
    ///
    /// Those of [`Core::save_note_template`] on the name, an unknown or built-in template.
    pub fn rename_note_template(&self, id: i64, name: &str) -> Result<NoteTemplate> {
        check_own(id)?;
        Ok(listed(self.inner.db.rename_note_template(id, &checked_name(name)?)?))
    }

    /// # Errors
    ///
    /// An unknown or built-in template.
    pub fn delete_note_template(&self, id: i64) -> Result<()> {
        check_own(id)?;
        if !self.inner.db.delete_note_template(id)? {
            bail!("modèle introuvable");
        }
        // No backup keeps what the user deleted for good.
        crate::maintenance::backups_outdated(&self.inner.db);
        Ok(())
    }
}

#[cfg(test)]
#[path = "note_templates_tests.rs"]
mod tests;
