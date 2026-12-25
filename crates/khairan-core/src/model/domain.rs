//! Closed sets of values kept as text in the database, the settings and the API payloads.

use serde::{Deserialize, Serialize};
use std::fmt;

/// Declares an enum with the text of each variant, written once: what is stored, what is read back
/// and the list of all variants cannot diverge.
macro_rules! text_enum {
    ($(#[$meta:meta])* pub enum $name:ident { $($(#[$variant_meta:meta])* $variant:ident = $text:literal),+ $(,)? }) => {
        $(#[$meta])*
        pub enum $name {
            $($(#[$variant_meta])* $variant),+
        }

        impl $name {
            pub const ALL: [$name; [$($text),+].len()] = [$($name::$variant),+];

            /// Text stored in the database and sent to the interface.
            pub const fn as_str(self) -> &'static str {
                match self {
                    $($name::$variant => $text),+
                }
            }

            /// `None` for a text that names no variant.
            pub fn parse(text: &str) -> Option<$name> {
                match text {
                    $($text => Some($name::$variant),)+
                    _ => None,
                }
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(self.as_str())
            }
        }
    };
}

text_enum! {
    /// When a summary is correlated with the code and the tools.
    #[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case", try_from = "String")]
    pub enum CorrelationMode {
        Off = "off",
        /// Only when the user asks for it.
        #[default]
        OnDemand = "on_demand",
        /// After each summary.
        Auto = "auto",
    }
}

/// Text that names no [`CorrelationMode`], refused when settings are saved or imported.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownCorrelationMode(String);

impl fmt::Display for UnknownCorrelationMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "mode inconnu de vérification avec le code et les outils : {}", self.0)
    }
}

impl std::error::Error for UnknownCorrelationMode {}

impl TryFrom<String> for CorrelationMode {
    type Error = UnknownCorrelationMode;

    fn try_from(text: String) -> Result<CorrelationMode, UnknownCorrelationMode> {
        CorrelationMode::parse(&text).ok_or(UnknownCorrelationMode(text))
    }
}

text_enum! {
    /// What the agent's check says of an open action: a suggestion, the user closes the action.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum CheckStatus {
        Done = "done",
        InProgress = "in_progress",
        NotStarted = "not_started",
        /// Nothing found about it.
        Unknown = "unknown",
    }
}

text_enum! {
    /// Work of the job queue (`jobs.type`).
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum JobKind {
        /// Answers a request (payload `request_id`).
        Request = "request",
        /// Writes a meeting's summary.
        Report = "report",
        /// Correlates a meeting's summary with the readable sources.
        Correlate = "correlate",
        /// Checks a project's open actions (payload `project_id`).
        CheckActions = "check_actions",
        /// Writes a project's status (payload `project_id`).
        ProjectStatus = "project_status",
        /// Retranscribes, then diarizes a finished meeting.
        Diarize = "diarize",
        /// « arrête l'écoute » or « annule » asked from another process.
        Control = "control",
        /// Exports a summary to the user's folder.
        Export = "export",
        /// Rewrites a note outside meetings on request (#1084).
        RewriteMemo = "rewrite_memo",
        /// Asks the user's agent to edit, link or extract actions from a public note (#1101, D-017).
        AssistMemo = "assist_memo",
        /// Translates a meeting's summary into another language on request (#1028, D-024).
        TranslateReport = "translate_report",
        /// Translates a meeting's transcript into another language on request (#1028, D-026).
        TranslateTranscript = "translate_transcript",
    }
}

impl JobKind {
    /// A job about a project as a whole: cancelled when the project is made confidential, deleted or
    /// merged.
    pub(crate) const fn is_about_a_project(self) -> bool {
        match self {
            JobKind::CheckActions | JobKind::ProjectStatus => true,
            JobKind::Request
            | JobKind::Report
            | JobKind::Correlate
            | JobKind::Diarize
            | JobKind::Control
            | JobKind::Export
            | JobKind::RewriteMemo
            | JobKind::AssistMemo
            | JobKind::TranslateReport
            | JobKind::TranslateTranscript => false,
        }
    }

    /// A job cancelled when its meeting is made confidential: it would send the meeting to the agent,
    /// or copy its summary out of the database.
    pub(crate) const fn stops_with_a_confidential_meeting(self) -> bool {
        match self {
            JobKind::Request | JobKind::Report | JobKind::Correlate | JobKind::Export => true,
            JobKind::CheckActions
            | JobKind::ProjectStatus
            | JobKind::Diarize
            | JobKind::Control
            | JobKind::RewriteMemo
            | JobKind::AssistMemo
            // Who translates is decided when the job runs (and, for a transcript, before each
            // request); a remote run under way is withdrawn with its meeting (`RunScope`).
            | JobKind::TranslateReport
            | JobKind::TranslateTranscript => false,
        }
    }

    /// Work the local AI may do (D-001, D-007, D-016, D-024): meeting summaries, their
    /// translation, their transcript's and rewriting a note on request, nothing else. A run for any other kind of job, or for no job, never reaches it,
    /// whatever the settings choose: questions, correlations, action checks, project statuses and
    /// note ✨ assists stay with the cloud agents.
    pub(crate) const fn runs_on_the_local_ai(self) -> bool {
        match self {
            JobKind::Report | JobKind::RewriteMemo | JobKind::TranslateReport | JobKind::TranslateTranscript => true,
            JobKind::Request
            | JobKind::Correlate
            | JobKind::CheckActions
            | JobKind::ProjectStatus
            | JobKind::Diarize
            | JobKind::Control
            | JobKind::Export
            | JobKind::AssistMemo => false,
        }
    }

    /// A job that only a core with a live session can run, because it reaches the audio sidecar:
    /// a core without one (the CLI) leaves it pending for the app.
    pub const fn needs_the_sidecar(self) -> bool {
        match self {
            JobKind::Diarize => true,
            JobKind::Request
            | JobKind::Report
            | JobKind::Correlate
            | JobKind::CheckActions
            | JobKind::ProjectStatus
            | JobKind::Control
            | JobKind::Export
            | JobKind::RewriteMemo
            | JobKind::AssistMemo
            | JobKind::TranslateReport
            | JobKind::TranslateTranscript => false,
        }
    }
}

/// Past meetings a request may draw from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequestScope {
    AllMeetings,
    /// This project's meetings only.
    Project(i64),
}

impl RequestScope {
    /// Scope asked by a command's optional `projectId`.
    pub fn asked(project_id: Option<i64>) -> RequestScope {
        project_id.map_or(RequestScope::AllMeetings, RequestScope::Project)
    }

    pub(crate) fn project_id(self) -> Option<i64> {
        match self {
            RequestScope::AllMeetings => None,
            RequestScope::Project(id) => Some(id),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{from_value, json, to_value};

    /// The texts below are in existing databases, saved settings and the interface: they never change.
    #[test]
    fn texts_are_the_stored_ones() {
        assert_eq!(CorrelationMode::ALL.map(CorrelationMode::as_str), ["off", "on_demand", "auto"]);
        assert_eq!(CheckStatus::ALL.map(CheckStatus::as_str), ["done", "in_progress", "not_started", "unknown"]);
        assert_eq!(
            JobKind::ALL.map(JobKind::as_str),
            [
                "request",
                "report",
                "correlate",
                "check_actions",
                "project_status",
                "diarize",
                "control",
                "export",
                "rewrite_memo",
                "assist_memo",
                "translate_report",
                "translate_transcript"
            ]
        );
    }

    #[test]
    fn json_is_the_stored_text() {
        for m in CorrelationMode::ALL {
            assert_eq!(
                (to_value(m).unwrap(), from_value(json!(m.as_str())).unwrap(), m.to_string().as_str()),
                (json!(m.as_str()), m, m.as_str())
            );
        }
        for s in CheckStatus::ALL {
            assert_eq!((to_value(s).unwrap(), from_value(json!(s.as_str())).unwrap()), (json!(s.as_str()), s));
        }
        for k in JobKind::ALL {
            assert_eq!((to_value(k).unwrap(), from_value(json!(k.as_str())).unwrap()), (json!(k.as_str()), k));
        }
    }

    #[test]
    fn unknown_texts_name_nothing() {
        for text in ["", "Off", "on-demand", " auto", "souvent"] {
            assert_eq!(CorrelationMode::parse(text), None, "{text:?}");
            assert_eq!(
                from_value::<CorrelationMode>(json!(text)).unwrap_err().to_string(),
                format!("mode inconnu de vérification avec le code et les outils : {text}")
            );
        }
        assert_eq!(CheckStatus::parse("uncertain"), None);
        assert_eq!(JobKind::parse("Report"), None);
    }

    /// The local AI writes summaries and note rewrites only (D-001, D-007, D-016): no other kind reaches it.
    #[test]
    fn only_summaries_run_on_the_local_ai() {
        let local: Vec<JobKind> = JobKind::ALL.into_iter().filter(|k| k.runs_on_the_local_ai()).collect();
        assert_eq!(local, [JobKind::Report, JobKind::RewriteMemo, JobKind::TranslateReport, JobKind::TranslateTranscript]);
    }
}
