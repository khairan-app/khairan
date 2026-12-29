//! A question the user puts to the AI from their phone (D-023, point 10): a linked computer runs it, as if it had been
//! asked there, and sends the answer back. What goes from one to the other, on a connection of its own ([`direct`]).
//!
//! With the summary of a meeting (`service/asks.rs`), this is all that starts something on another device: only the user asks.
//!
//! [`direct`]: super::direct

use super::listening::{Listening, Told};
use super::stamp::DeviceId;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// What a device that answers questions says it knows, in its `hello`.
pub(crate) const KNOWN: &str = "question";

/// A question, with what the phone has of the meeting it is about.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Question {
    /// Its name: put again under the same one, it is the same question.
    pub id: String,
    pub text: String,
    /// The language of the answer, and of why there is none: the one of the phone.
    #[serde(default)]
    pub lang: String,
    #[serde(default)]
    pub meeting: About,
    /// Those answered before it in this meeting, the last one last.
    #[serde(default)]
    pub before: Vec<Before>,
}

/// The meeting a question is about. The computer may not have it: it leaves the phone once it is over.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct About {
    /// Its name in the group, once it has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub uid: Option<String>,
    /// It is a meeting of the computer itself, that did not reach the phone ([`listening`]): nothing else is said of it, but
    /// `ago`, and the computer reads what it has.
    ///
    /// [`listening`]: super::listening
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub yours: bool,
    /// How long ago the question was put, in seconds: the computer finds where the meeting was.
    #[serde(skip_serializing_if = "is_zero")]
    pub ago: u32,
    /// The project it is in, as the group names it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub title: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub started_at: String,
    /// It goes on: more is said while the question is answered.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub live: bool,
    /// Where the question was put, in seconds, when more was said since: it waited for the computer.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<u32>,
    /// What was said, as a prompt has it, a line for each sentence (`prompts::format_sentences`).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub transcript: String,
    /// The start of it was left out.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub cut: bool,
    /// The user's own notes, likewise (`prompts::notes_lines`).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub notes: String,
    /// Its summary, in Markdown.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub report: String,
}

#[expect(clippy::trivially_copy_pass_by_ref, reason = "what serde calls takes a reference")]
fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// A question answered before, and its answer.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Before {
    pub question: String,
    pub answer: String,
}

/// What became of a question on the computer.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Answer {
    pub id: String,
    pub state: State,
    /// The answer, in Markdown, or why there is none, as the user reads it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum State {
    Done,
    /// The computer does not put that to its AI.
    Refused,
    Failed,
    /// The computer does not have it: it never came, or Khairan was closed there since.
    Unknown,
    /// It is being answered, or waits for its turn. So does whatever a later version says.
    #[serde(other)]
    Running,
}

/// What a computer answers the phones of the user, besides what they exchange. Each call holds the connection it came by.
pub(crate) trait Answers: Send + Sync {
    /// `from` puts `question`. One that is here already does not start again.
    fn asked(&self, from: DeviceId, question: Question) -> Answer;

    /// What became of the question `id` of `from`: at once when it is over, in a moment otherwise.
    fn wait(&self, from: DeviceId, id: &str) -> Answer;

    /// `from` has the answer to its question `id`, or wants none any more.
    fn over(&self, from: DeviceId, id: &str);

    /// What this computer listens to, for `from`, that asks after the meetings `about`: at once when it was `told` nothing yet,
    /// then as soon as that changes, or after a while. An error ends the connection.
    fn listening(&self, from: DeviceId, about: &BTreeSet<String>, told: &mut Told) -> Result<Listening>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_state_of_a_later_version_is_waited_for() {
        let state = |said: &str| serde_json::from_str::<State>(said).unwrap();
        assert_eq!(state(r#""thinking""#), State::Running);
        for known in [State::Done, State::Refused, State::Failed, State::Unknown, State::Running] {
            assert_eq!(state(&serde_json::to_string(&known).unwrap()), known);
        }
    }

    #[test]
    fn a_question_may_say_nothing_but_its_meeting() {
        let asked: Question =
            serde_json::from_str(r#"{"id": "q", "text": "Et la suite ?", "meeting": {"uid": "m1", "room": "Potager"}}"#).unwrap();
        let meeting = About { uid: Some("m1".into()), ..About::default() };
        assert!(asked == Question { id: "q".into(), text: "Et la suite ?".into(), lang: String::new(), meeting, before: Vec::new() });
    }
}
