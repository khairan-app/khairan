//! What `project.json` of a project file holds: a project's template.

use serde::{Deserialize, Serialize};

/// A project's template: what a project means, never what belongs to one computer or one person
/// (repositories, connectors, documents, meetings, dates). Written by `export_project` (TOML) and in
/// the `project.json` of a `.khairan` project file (JSON); read from either, its fields are narrowed
/// before use (`import_project`), never trusted as they are.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ProjectTemplate {
    /// Name of the project.
    pub name: String,
    /// What the project is, in the words of whoever keeps it.
    pub context: String,
    /// Report template chosen for its meetings, if any.
    pub template: Option<String>,
    /// Language of its meetings, if set.
    pub language: Option<String>,
    /// Text of the file, which may come from another version: one that names no mode is dropped.
    pub correlation: Option<String>,
    /// The project is confidential.
    pub confidential: bool,
    /// Days its meetings are kept, if limited.
    pub retention_days: Option<i64>,
    /// Agent chosen for its tasks, if any.
    pub agent: Option<TierChoices>,
}

/// Agent, model and effort chosen for a kind of task.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct TierChoice {
    /// The agent; empty when not chosen.
    pub agent: String,
    /// Its model; empty when not chosen.
    pub model: String,
    /// Its effort; empty when not chosen.
    pub effort: String,
}

/// The choice for each kind of task.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct TierChoices {
    /// Live searches, questions on the history, correlation.
    pub search: TierChoice,
    /// The report at the end of a meeting.
    pub summary: TierChoice,
    /// Notes, recaps, tests.
    pub quick: TierChoice,
}
