//! What `project.json` of a project file holds: a project's template.

use serde::{Deserialize, Serialize};

/// A project's template: what a project means, never what belongs to one computer or one person
/// (repositories, connectors, documents, meetings, dates). Written by `export_project` (TOML) and in
/// the `project.json` of a `.steno` project file (JSON); read from either, its fields are narrowed
/// before use (`import_project`), never trusted as they are.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ProjectTemplate {
    pub name: String,
    pub context: String,
    pub template: Option<String>,
    pub language: Option<String>,
    /// Text of the file, which may come from another version: one that names no mode is dropped.
    pub correlation: Option<String>,
    pub confidential: bool,
    pub retention_days: Option<i64>,
    pub agent: Option<TierChoices>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct TierChoice {
    pub agent: String,
    pub model: String,
    pub effort: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct TierChoices {
    /// Recherches en direct, questions sur l'historique, corrélation.
    pub search: TierChoice,
    /// Compte rendu de fin de réunion.
    pub summary: TierChoice,
    /// Notes, récapitulatifs, tests.
    pub quick: TierChoice,
}
