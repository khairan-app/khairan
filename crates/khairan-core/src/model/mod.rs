//! Types de données partagés (base, app, CLI). Voir docs/contracts.md §5.

mod device_sync;
mod domain;

pub use device_sync::*;
pub use domain::{CheckStatus, CorrelationMode, JobKind, RequestScope};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Hash)]
#[serde(rename_all = "lowercase")]
pub enum Tier {
    Quick,
    Search,
    Summary,
}

impl Intent {
    /// The intent is answered by the agent (the others are handled by Khairan itself).
    pub(crate) fn needs_agent(self) -> bool {
        matches!(self, Intent::Search | Intent::Check | Intent::Recap | Intent::History)
    }
}

impl Tier {
    pub(crate) fn as_str(&self) -> &'static str {
        match self {
            Tier::Quick => "quick",
            Tier::Search => "search",
            Tier::Summary => "summary",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Hash)]
#[serde(rename_all = "lowercase")]
pub enum Intent {
    Search,
    Check,
    Note,
    Recap,
    Cancel,
    /// Arrêter l'écoute (« Khairan, arrête l'écoute »).
    Stop,
    /// Question sur l'historique des réunions (écran Recherche, `steno ask`).
    History,
}

impl Intent {
    pub fn as_str(&self) -> &'static str {
        match self {
            Intent::Search => "search",
            Intent::Check => "check",
            Intent::Note => "note",
            Intent::Recap => "recap",
            Intent::Cancel => "cancel",
            Intent::Stop => "stop",
            Intent::History => "history",
        }
    }
    pub(crate) fn parse(s: &str) -> Option<Intent> {
        Some(match s {
            "search" => Intent::Search,
            "check" => Intent::Check,
            "note" => Intent::Note,
            "recap" => Intent::Recap,
            "cancel" => Intent::Cancel,
            "stop" => Intent::Stop,
            "history" => Intent::History,
            _ => return None,
        })
    }
    /// Niveau de modèle utilisé pour cette intention.
    pub(crate) fn tier(&self) -> Tier {
        match self {
            Intent::Search | Intent::Check | Intent::History => Tier::Search,
            Intent::Note | Intent::Recap | Intent::Cancel | Intent::Stop => Tier::Quick,
        }
    }
}

/// Answer of `test_agent`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TestAgentResult {
    pub ok: bool,
    pub message: String,
    pub duration_ms: u128,
}

/// Answer of `wake_detect`: the voice command a sentence holds, if any.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WakeDetect {
    pub detected: bool,
    pub intent: Option<Intent>,
    pub query: Option<String>,
}

impl WakeDetect {
    #[must_use]
    pub fn new(command: Option<(Intent, String)>) -> Self {
        let (intent, query) = command.unzip();
        WakeDetect { detected: intent.is_some(), intent, query }
    }
}

/// Answer of `wake_test_record`: what was heard.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WakeText {
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Meeting {
    pub id: String,
    pub title: Option<String>,
    pub title_source: Option<String>,
    pub started_at: String,
    pub ended_at: Option<String>,
    pub status: String,
    pub confidential: bool,
    pub agent_provider: Option<String>,
    pub agent_session_id: Option<String>,
    pub correlation: Option<CorrelationMode>,
    /// App de visio de l'appel (teams, slack…), `room` pour une réunion en présentiel,
    /// `None` si l'écoute a démarré sans appel.
    #[serde(default)]
    pub call_app: Option<String>,
    /// Project the meeting belongs to (at most one), `None` without a project.
    #[serde(default)]
    pub project_id: Option<i64>,
}

/// Whether the app runs and is listening (a live meeting, confidential or not).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ListenState {
    pub listening: bool,
    pub app_running: bool,
}

/// `call_app` d'une réunion en présentiel : seul le micro du Mac est écouté.
pub(crate) const ROOM: &str = "room";

impl Meeting {
    /// Réunion en présentiel : toutes les voix passent par le micro (pas de son d'app).
    pub(crate) fn in_person(&self) -> bool {
        self.call_app.as_deref() == Some(ROOM)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MeetingSummary {
    #[serde(flatten)]
    pub meeting: Meeting,
    pub correlated: bool,
    pub open_actions: i64,
    pub segment_count: i64,
    pub snippet: Option<String>,
    /// Ended, without a summary, none on its way and none that failed: it can still be asked for
    /// (#1292). Absent when false.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub summary_missing: bool,
    /// The tags the user put on the meeting (#1034), in reading order (case, accents and punctuation
    /// aside); absent when it has none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
}

/// A tag used on meetings (`list_tags`), with the number of meetings that have it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TagCount {
    /// As shown (the spelling every meeting with it shares).
    pub tag: String,
    pub meetings: i64,
    #[serde(default)]
    pub memos: i64,
}

/// A person met in meetings (#1035), as a link: the page `get_person` opens with `key`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PersonRef {
    /// What the person is found by: the key of their main spelling (lowercase, accents and
    /// punctuation aside).
    pub key: String,
    /// As shown: their spelling used in the most meetings.
    pub name: String,
}

/// A person found by `find_people`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PersonSummary {
    pub key: String,
    pub name: String,
    /// Meetings they were in (as a guest, a named speaker or an action owner).
    pub meetings: i64,
    /// Start of the most recent one.
    pub last_met: String,
}

/// One way a person's name is written in the meetings.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PersonSpelling {
    /// As shown (the most used form of this key).
    pub name: String,
    pub key: String,
    /// Merged by hand into the person (`separate_person` undoes it); `false` for the main one.
    pub merged: bool,
}

/// A meeting of a person's page, with what they were in it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PersonMeeting {
    #[serde(flatten)]
    pub meeting: Meeting,
    /// `guest` (calendar or typed participant), `speaker` (a named speaker), `owner` (owns one of
    /// its actions), in that order.
    pub roles: Vec<String>,
}

/// A person's page (`get_person`), built from the meetings only: no AI, no lookup elsewhere.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Person {
    pub key: String,
    pub name: String,
    /// Every spelling of the person, the main one first, then the merged ones in reading order.
    pub spellings: Vec<PersonSpelling>,
    /// Their meetings, most recent first (confidential ones included: the page stays on the
    /// computer).
    pub meetings: Vec<PersonMeeting>,
    /// Open actions they own: late ones first (oldest due date first), then most recent meeting
    /// first.
    pub open_actions: Vec<Action>,
    /// Decisions of their meetings, most recent meeting first.
    pub decisions: Vec<Decision>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Segment {
    pub id: i64,
    pub meeting_id: String,
    pub seq: i64,
    pub ts: String,
    pub t0: Option<f64>,
    pub t1: Option<f64>,
    pub channel: String,
    pub speaker: String,
    pub text: String,
    pub private: bool,
    pub is_echo: bool,
    pub request_id: Option<String>,
    /// The transcribed text the user replaced by `text` (`edit_segment`); `None` when the sentence
    /// was never corrected by hand, or was restored.
    #[serde(default)]
    pub original_text: Option<String>,
}

/// Kept audio of a meeting (D-004), as the interface shows it. Never part of an export, a `.steno`
/// file or the MCP server: only the interface plays it, through its own stream.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MeetingAudio {
    pub meeting_id: String,
    /// `off` (not kept), `on` (kept once the meeting ends: being recorded or encoded), `kept`
    /// (playable), `failed` (could not be kept: `error`).
    pub state: String,
    /// Size of the file on disk, in bytes (0 until it is kept).
    pub bytes: u64,
    /// Length of the kept audio, in seconds, asides cut.
    pub duration_s: f64,
    /// Media type of the file (`audio/mp4` on macOS, `audio/ogg` on Linux), once kept.
    pub mime: Option<String>,
    /// Spans of the recording, on the sentences' clock (seconds), cut from the file (asides):
    /// a sentence at `t` plays at `t` minus the cut time before it.
    pub cuts: Vec<[f64; 2]>,
    pub error: Option<String>,
    /// Sentences the kept audio has nothing for (ids): those a merge added from a received `.steno`
    /// file. Never played: the meeting's audio at their time is someone else's speech.
    #[serde(default)]
    pub no_audio: Vec<i64>,
}

impl MeetingAudio {
    /// Keeping is off for the meeting.
    pub fn off(meeting_id: &str) -> Self {
        MeetingAudio {
            meeting_id: meeting_id.into(),
            state: "off".into(),
            bytes: 0,
            duration_s: 0.0,
            mime: None,
            cuts: vec![],
            error: None,
            no_audio: vec![],
        }
    }
}

/// What is known of the voice of one speaker of a meeting (`meeting_voices`, D-027). Never a
/// voiceprint.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MeetingVoice {
    pub label: String,
    /// Naming this speaker may remember their voice.
    pub can_remember: bool,
    /// The name this speaker has is one of the remembered people.
    pub remembered: bool,
    /// The remembered person whose voice this one sounds like: to be accepted or refused.
    pub proposed_name: Option<String>,
}

/// A person whose voice is remembered on this computer (`list_remembered_voices`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RememberedVoice {
    pub id: String,
    pub name: String,
    /// When the last meeting their voice comes from started (RFC 3339).
    pub last_meeting: String,
    /// Meetings their voice comes from.
    pub meetings: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Speaker {
    pub label: String,
    pub display_name: Option<String>,
}

/// A line of the user's notepad (`notes`, issue #944): typed or dictated, while listening or after.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Note {
    pub id: i64,
    pub meeting_id: String,
    /// When the note was started (RFC 3339).
    pub ts: String,
    /// Markdown kept as typed: a `#` heading or a `-` list item keeps the user's outline.
    pub text: String,
    /// `user` (typed), `voice` (dictated to Khairan), `shared` (from a `.steno` file).
    pub source: String,
    /// Seconds on the transcript's timeline (the base of `Segment::t0`) when the note was started
    /// while listening; `None` for a note written before the meeting ([`Note::is_before`]) or added
    /// after it. With `meeting_id`, it addresses
    /// the moment: the sentences around it are read again from the transcript at that time, so the
    /// link survives re-transcription.
    #[serde(default)]
    pub at_s: Option<f64>,
    /// [`NOTE_TEXT`] or [`NOTE_MARK`].
    #[serde(default = "note_kind_text")]
    pub kind: String,
    /// Typed during an aside: shown to the user only, never in the summary, the exports, a shared
    /// file, the MCP server or what the agent reads.
    #[serde(default)]
    pub private: bool,
}

/// A passage of a meeting's transcript the user saved (issue #947): it points at its sentences,
/// whose text and speaker names are read as they are now (a retranscription or a renamed speaker
/// shows in it). Never an aside sentence or an echo; never of a confidential meeting.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Extract {
    pub id: i64,
    pub meeting_id: String,
    /// The meeting's title (`None`: untitled).
    pub meeting_title: Option<String>,
    /// The meeting's start (RFC 3339, local time).
    pub meeting_started_at: String,
    pub project_id: Option<i64>,
    /// Start and end of the passage on the transcript's timeline (the base of `Segment::t0`);
    /// `None` when its sentences have no time.
    pub t0: Option<f64>,
    pub t1: Option<f64>,
    /// The user's one-line title or comment (`None`: none).
    pub title: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    /// Its sentences in the transcript's order, asides and echoes never among them. Empty when the
    /// passage is no longer in the transcript (deleted sentences, transcript purged).
    pub sentences: Vec<ExtractSentence>,
}

/// A sentence of an [`Extract`].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ExtractSentence {
    pub segment_id: i64,
    pub ts: String,
    pub t0: Option<f64>,
    pub t1: Option<f64>,
    /// The speaker's label (`Moi`, `Eux-2`…).
    pub speaker: String,
    /// The name the user gave that speaker, if any.
    pub display_name: Option<String>,
    pub text: String,
}

/// A chapter of a meeting's transcript (issue #1030): a topic its summary found, starting at a
/// sentence. It belongs to the summary that wrote it (a summary written again replaces it). Never
/// at an aside sentence or an echo; a confidential meeting only has the local AI's.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Chapter {
    pub id: i64,
    pub meeting_id: String,
    /// The sentence it starts at.
    pub segment_id: i64,
    /// That sentence's time (RFC 3339) and start on the transcript's timeline (`None`: no time).
    pub ts: String,
    pub t0: Option<f64>,
    /// One line, at most 120 characters.
    pub title: String,
}

/// An extract the summary suggests for a moment behind a decision or an action (issue #1030):
/// nothing is saved as an extract until the user keeps it (`keep_extract_suggestion`). Never of a
/// confidential meeting; never an aside sentence or an echo.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ExtractSuggestion {
    pub id: i64,
    pub meeting_id: String,
    /// What the moment is about (the decision or the action), one line.
    pub title: String,
    /// Start and end of its sentences on the transcript's timeline (`None` without times).
    pub t0: Option<f64>,
    pub t1: Option<f64>,
    /// Its sentences as the transcript holds them now, in its order.
    pub sentences: Vec<ExtractSentence>,
}

/// A notepad line to put back as it was (`restore_note`): what a [`Note`] held, without its id.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RestoredNote {
    pub meeting_id: String,
    pub text: String,
    pub ts: String,
    pub at_s: Option<f64>,
    pub kind: String,
    pub private: bool,
    pub source: String,
}

pub use khairan_format::{NOTE_MARK, NOTE_TEXT};

fn note_kind_text() -> String {
    NOTE_TEXT.into()
}

impl Note {
    /// A "mark this moment" line.
    pub fn is_mark(&self) -> bool {
        self.kind == NOTE_MARK
    }

    /// Written before `m`, its meeting, was listened to (#1173): it has no place on the transcript
    /// and is older than the start (`started_at`, which becomes the real one when listening starts).
    /// `<=`: times are stored to the second, and a line typed while listening has its `at_s`.
    pub fn is_before(&self, m: &Meeting) -> bool {
        let instant = |s: &str| khairan_protocol::parse_rfc3339(s).map(|z| z.timestamp());
        self.at_s.is_none() && (m.status == "planned" || instant(&self.ts).zip(instant(&m.started_at)).is_some_and(|(n, s)| n <= s))
    }

    /// Its time on the transcript as the transcript shows it (`12:34`, `1:02:03`), if it has one.
    pub fn at_clock(&self) -> Option<String> {
        self.at_s.map(|t| crate::prompts::clock(Some(t)))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Request {
    pub id: String,
    pub meeting_id: Option<String>,
    pub created_at: String,
    pub origin: String,
    pub intent: String,
    pub query: String,
    pub context_seconds: Option<i64>,
    pub tier: String,
    pub status: String,
    pub started_at: Option<String>,
    pub finished_at: Option<String>,
    pub error: Option<String>,
    pub summary: Option<String>,
    pub answer_md: Option<String>,
    pub tools_used: Vec<String>,
    /// Question about this project's meetings only (`ask_history` with `projectId`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<i64>,
    /// Question about a meeting that a linked computer listens to, or that is over there and not here yet: what the user's
    /// devices call it. `meeting_id` takes its place once it is here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asked_about: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Report {
    pub meeting_id: String,
    pub markdown: String,
    pub generated_at: String,
    pub provider: Option<String>,
    pub model: Option<String>,
    pub correlated: bool,
    pub version: i64,
    /// Written by hand (`edit_report`), not by the agent: the text is the user's.
    #[serde(default)]
    pub edited: bool,
    /// True when the correlation ran with `steno` ticked as a connector and a public note has
    /// since turned confidential or been deleted (#1191).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub correlation_stale: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReportVersion {
    pub version: i64,
    pub generated_at: String,
    pub correlated: bool,
    #[serde(default)]
    pub edited: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ReportRef {
    #[serde(default)]
    pub id: i64,
    #[serde(default)]
    pub kind: String,
    #[serde(rename = "ref", default)]
    pub reference: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub verified: bool,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Decision {
    pub id: i64,
    pub meeting_id: String,
    pub text: String,
    pub created_at: String,
    /// Meeting of the project whose decision replaced this one; `None` while it stands.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replaced_in: Option<String>,
    /// Text of the decision that replaced it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replaced_by: Option<String>,
    /// Title of its meeting, given by `list_decisions` only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meeting_title: Option<String>,
    /// Transcript sentences the decision comes from, when its summary named them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<ItemSource>,
}

/// Transcript sentences a decision or an action of a summary comes from (issue #1099).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ItemSource {
    /// Ids of the sentences, in transcript order. Sentences that became an aside, an echo or were
    /// deleted are left out.
    pub segment_ids: Vec<i64>,
    /// Earliest start of the sentences, in seconds on the meeting's timeline.
    pub t0: Option<f64>,
    /// Latest end of the sentences (their start when one has no end).
    pub t1: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Action {
    pub id: i64,
    pub meeting_id: String,
    pub owner: Option<String>,
    pub text: String,
    pub due: Option<String>,
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub meeting_title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub meeting_started_at: Option<String>,
    /// Name given to the owner's speaker label in its meeting (« Eux-2 » → « Sacha »), when there
    /// is one: listed actions only, the meeting's own page has its speakers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner_display_name: Option<String>,
    /// Last agent check of the action, a suggestion the user confirms (`check_project_actions`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check: Option<ActionCheck>,
    /// Transcript sentences the action comes from, when its summary named them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<ItemSource>,
    /// What a later meeting of the project said of it, when it says that the action is done and the
    /// user has not answered (#1664): given to the app's interface only, as `ask_again`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub said_done: Option<ActionSaidDone>,
    /// Open, with no due date, and not a word of it for a month: to ask whether it still stands.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ask_again: bool,
}

/// The meeting that says an open action of an earlier one is done: a suggestion the user confirms.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActionSaidDone {
    pub meeting_id: String,
    pub meeting_title: Option<String>,
    pub meeting_started_at: String,
    /// The sentences that say it, as they are in the transcript now.
    pub quote: String,
    pub source: ItemSource,
}

/// Action about to be saved with its meeting's summary.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NewAction {
    pub owner: Option<String>,
    pub text: String,
    pub due: Option<String>,
}

/// Earlier decision that a meeting replaced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplacedDecision {
    pub id: i64,
    /// Text of the new decision.
    pub by: String,
}

/// What the agent found about an open action in the project's readable sources.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ActionCheck {
    pub status: CheckStatus,
    pub evidence: String,
    pub url: Option<String>,
    pub checked_at: String,
    /// True when this check ran with `steno` ticked as a connector and a public note has since
    /// turned confidential or been deleted (#1191).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stale: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Draft {
    pub id: i64,
    pub kind: String,
    pub target: Option<String>,
    pub body: String,
    pub created_at: String,
}

/// The translations of a meeting's summary (#1028), without their text.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct ReportTranslations {
    /// Language the summary is written in (ISO 639-1), when it can be told.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_language: Option<String>,
    pub list: Vec<ReportTranslation>,
    /// The translation being written, or the one that failed last.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub job: Option<TranslationJob>,
    /// Why the summary cannot be translated, in the interface's language.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unavailable: Option<String>,
}

/// One translation of a summary.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ReportTranslation {
    pub language: String,
    /// Id of the agent that wrote it.
    pub agent: String,
    pub created_at: String,
    /// The summary changed since: the translation is of an earlier text.
    pub outdated: bool,
}

/// A translation being written, waiting or failed.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TranslationJob {
    pub language: String,
    /// Why it failed; `None` while it is being written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// The agent whose quota it waits for, and the next try.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quota_agent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quota_until: Option<String>,
    /// Waiting for the local AI (a meeting is being listened to, or it is busy).
    pub waiting_local: bool,
}

/// The translations of a meeting's transcript (#1028), without their text.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TranscriptTranslations {
    /// Sentences a translation covers (asides and echoes aside).
    pub total: usize,
    pub list: Vec<TranscriptTranslation>,
    /// The translation being written, or the one that failed last.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub job: Option<TranslationJob>,
    /// Why the transcript cannot be translated, in the interface's language.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unavailable: Option<String>,
}

/// One translation of a transcript.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TranscriptTranslation {
    pub language: String,
    /// Sentences translated.
    pub done: usize,
    /// Id of the agent that wrote the last one, and when.
    pub agent: String,
    pub created_at: String,
}

/// A translated sentence: its transcript row and its text.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TranslatedSentence {
    pub segment_id: i64,
    pub text: String,
}

/// What a translation of a transcript would send.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TranscriptTranslationPlan {
    pub sentences: usize,
    pub requests: usize,
    /// Id of the agent that gets them; `local`: the local AI, on this computer.
    pub agent: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MeetingDetail {
    pub meeting: Meeting,
    pub speakers: Vec<Speaker>,
    pub notes: Vec<Note>,
    pub requests: Vec<Request>,
    pub report: Option<Report>,
    /// The current summary as it is read elsewhere (exports, copies, `.khairan` files, `khairan mcp`,
    /// prompts) when corrections to the decisions or actions make it differ from `report.markdown`:
    /// their sections are then written from the rows (#1290).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corrected_report: Option<String>,
    /// The summary's translations (#1028), absent without a summary.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub translations: Option<ReportTranslations>,
    /// The transcript's translations (#1028), absent while listening and without a sentence.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transcript_translations: Option<TranscriptTranslations>,
    pub report_versions: Vec<ReportVersion>,
    pub refs: Vec<ReportRef>,
    pub decisions: Vec<Decision>,
    pub actions: Vec<Action>,
    pub drafts: Vec<Draft>,
    /// Where the meeting came from when it was imported from a `.steno` file; absent for the
    /// user's own meetings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub import: Option<MeetingImport>,
    /// Where the meeting came from when it was imported from another tool's file (a transcript,
    /// a Granola export); absent otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<MeetingOrigin>,
    /// The meeting's tags (#1034), as in [`MeetingSummary::tags`]; absent when it has none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    /// The people of the meeting (#1035), links to their page, in reading order: given to the
    /// app's interface only (`Core::meeting_detail`), never to `steno mcp`; absent when none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub people: Vec<PersonRef>,
    /// What is kept about its points to raise (#1098), given to the app's interface only, as
    /// `people`; absent when nothing is.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub point_states: Vec<NotePoint>,
    /// The open actions of the project's earlier meetings that this one says are done (#1664), each
    /// with its `said_done`: given to the app's interface only, as `people`; absent when none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub actions_said_done: Vec<Action>,
}

/// What is kept about a point to raise, on its line of the notepad.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct NotePoint {
    pub note_id: i64,
    /// `covered`, `not_covered` or `unverified`; `None` without one.
    pub state: Option<String>,
    /// Who said it: `summary` or `user`.
    pub by: Option<String>,
    /// The passage a summary points to, on the transcript's timeline.
    pub at_s: Option<f64>,
    /// The sentence said at `at_s` in the transcript as it is now.
    pub segment_id: Option<i64>,
    pub carried: Option<CarriedTo>,
}

/// The planned meeting a point was carried over to.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CarriedTo {
    pub meeting_id: String,
    pub title: Option<String>,
    /// `None` when that meeting is deleted or in the trash.
    pub started_at: Option<String>,
}

/// A point just carried over: its line, and the line added to the other meeting.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CarriedPoint {
    pub note_id: i64,
    pub copy_id: i64,
    /// The lines added under it: its details.
    #[serde(default)]
    pub detail_ids: Vec<i64>,
}

/// An imported meeting's origin (`.steno` file, see `crate::share`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MeetingImport {
    /// Name of the person who shared it, when the file gives one.
    pub from: Option<String>,
    /// When it was imported (first time).
    pub imported_at: String,
    /// When the file it was last imported or updated from was written (RFC 3339, UTC).
    pub exported_at: String,
}

/// An imported meeting's origin when it is another tool's file (`crate::transcript_import`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MeetingOrigin {
    /// `file` (a transcript file) or `granola` (a Granola export).
    pub kind: String,
    /// The file's name.
    pub name: String,
    /// When it was imported.
    pub imported_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchHit {
    pub meeting_id: String,
    pub title: Option<String>,
    pub started_at: String,
    pub kind: String,
    pub snippet: String,
    pub ts: Option<String>,
    /// The sentence a `segment` hit comes from (the transcript opens at it), or an `extract` hit's
    /// first sentence; `None` for a report.
    #[serde(default)]
    pub segment_id: Option<i64>,
    /// The extract an `extract` hit is; `None` for the other kinds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extract_id: Option<i64>,
    /// The note a `memo` hit is (its `meeting_id` is then empty), or the note a `memo_file` hit's
    /// file is attached to; `None` for the other kinds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memo_id: Option<i64>,
    /// The attached file a `memo_file` hit is (its text or its name matched); `None` for the other
    /// kinds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_id: Option<i64>,
    /// That file's name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Repo {
    pub id: i64,
    pub label: String,
    pub path: String,
    pub use_live: bool,
    pub use_correlation: bool,
    pub exclude_globs: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Connector {
    pub id: i64,
    pub provider: String,
    pub name: String,
    pub status: String,
    pub detected_at: String,
    pub use_live: bool,
    pub use_correlation: bool,
    pub write_blockable: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Job {
    pub id: i64,
    #[serde(rename = "type")]
    pub kind: JobKind,
    pub meeting_id: Option<String>,
    /// Note outside meetings the job belongs to (`jobs.memo_id`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memo_id: Option<i64>,
    pub payload: serde_json::Value,
    pub status: String,
    pub attempts: i64,
    pub created_at: String,
    pub error: Option<String>,
    /// Earliest start (UTC, RFC 3339): a summary's context delay, an agent's quota, a deferral.
    pub not_before: Option<String>,
    /// Claim this run of the job was started under (`Db::claim_job`).
    #[serde(skip)]
    pub claim: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MeetingFilter {
    pub query: Option<String>,
    pub from: Option<String>,
    pub to: Option<String>,
    pub correlated: Option<bool>,
    pub open_actions: Option<bool>,
    /// `false`: leaves out the planned meetings (status `planned`, `started_at` = the time
    /// they are planned for); `true`: only them.
    pub planned: Option<bool>,
    /// Meetings of this project only.
    pub project_id: Option<i64>,
    /// Meetings without a project only (ignored with `project_id`).
    pub no_project: Option<bool>,
    /// Meetings with this tag only (compared without case; empty: no filter).
    pub tag: Option<String>,
    /// Public view (MCP, agents): leaves out confidential meetings and notepad lines that cite a
    /// confidential or deleted item.
    #[serde(skip)]
    pub public_only: bool,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActionFilter {
    pub status: Option<String>,
    pub owner: Option<String>,
    pub from: Option<String>,
    pub to: Option<String>,
    /// Actions of this project's meetings only.
    pub project_id: Option<i64>,
}

/// Project: meetings grouped by hand, with a base context reused for each of them.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Project {
    pub id: i64,
    pub name: String,
    /// Base context (free text), sent with each meeting of the project.
    pub context: String,
    /// Report format of the project's meetings (`None` = the settings' default).
    pub template: Option<String>,
    pub archived: bool,
    pub created_at: String,
    pub updated_at: Option<String>,
    /// Spoken language of the project's meetings (ISO 639-1), `None` = the settings'.
    #[serde(default)]
    pub language: Option<String>,
    /// Readable repositories (ids), among those checked in Settings; `None` = all of them.
    #[serde(default)]
    pub repo_ids: Option<Vec<i64>>,
    /// Connectors (names), among those checked in Settings; `None` = all of them.
    #[serde(default)]
    pub connectors: Option<Vec<String>>,
    /// Correlation of the project's meetings, `None` = the meeting's.
    #[serde(default)]
    pub correlation: Option<CorrelationMode>,
    /// Confidential project: its meetings are confidential (no AI call).
    #[serde(default)]
    pub confidential: bool,
    /// Transcript retention (days) of the project's meetings, never longer than the settings'.
    #[serde(default)]
    pub retention_days: Option<i64>,
    /// Agent, model and reasoning effort per use for the project's meetings; empty fields =
    /// the settings'.
    #[serde(default)]
    pub agent: Option<crate::settings::TierChoices>,
}

/// Settings of a project that narrow the global ones (`set_project_settings`). Read from a request,
/// every field but `agent` must be there (`null` when it sets nothing) and no other one may be: a
/// field left out or misspelt would mean "everything the settings allow".
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProjectSettings {
    #[serde(deserialize_with = "present")]
    pub repo_ids: Option<Vec<i64>>,
    #[serde(deserialize_with = "present")]
    pub connectors: Option<Vec<String>>,
    #[serde(deserialize_with = "present")]
    pub correlation: Option<CorrelationMode>,
    pub confidential: bool,
    #[serde(deserialize_with = "present")]
    pub retention_days: Option<i64>,
    #[serde(default, deserialize_with = "strict_agent")]
    pub agent: Option<crate::settings::TierChoices>,
}

pub use khairan_format::ProjectTemplate;

/// A field that may be `null` but not left out.
fn present<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Option<T>, D::Error> {
    Option::deserialize(d)
}

/// The agent choices of a request, without unknown or missing fields: the settings' own type reads
/// older and newer files, and lets both through.
fn strict_agent<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<crate::settings::TierChoices>, D::Error> {
    use crate::settings::{TierChoice, TierChoices};
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Choice {
        agent: String,
        model: String,
        effort: String,
    }
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Choices {
        search: Choice,
        summary: Choice,
        quick: Choice,
    }
    let choice = |c: Choice| TierChoice { agent: c.agent, model: c.model, effort: c.effort };
    Ok(Option::<Choices>::deserialize(d)?.map(|c| TierChoices {
        search: choice(c.search),
        summary: choice(c.summary),
        quick: choice(c.quick),
    }))
}

/// A project in the list, with its counters.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectSummary {
    #[serde(flatten)]
    pub project: Project,
    /// Meetings that took place (planned ones excluded).
    pub meeting_count: i64,
    pub open_actions: i64,
    /// Start of the latest meeting that took place.
    pub last_meeting_at: Option<String>,
    /// Next planned meeting.
    pub next_meeting_at: Option<String>,
}

/// Document of a project's base context (without its text).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProjectFile {
    pub id: i64,
    pub project_id: i64,
    pub name: String,
    /// `pdf | tableur | csv | document | texte`.
    pub kind: String,
    /// Size of the original file (bytes).
    pub size: i64,
    /// Length of the extracted text (characters).
    pub chars: i64,
    pub truncated: bool,
    pub added_at: String,
}

/// A project with its documents and the size of its base context.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectDetail {
    #[serde(flatten)]
    pub project: Project,
    pub files: Vec<ProjectFile>,
    /// Characters of the documents' text.
    pub doc_chars: i64,
    /// Characters of documents sent with each report: beyond, the last documents are left out.
    pub doc_limit: i64,
    /// Where the project stands, written by the agent (`refresh_project_status`); `None` until
    /// the user first asks for it.
    #[serde(default)]
    pub status: Option<ProjectStatus>,
    /// Calendar series whose occurrences join the project.
    #[serde(default)]
    pub series: Vec<ProjectSeries>,
    /// Last status update (`project_status` job) while it waits or runs, or when it failed.
    #[serde(default)]
    pub status_job: Option<ProjectJob>,
    /// Last check of the open actions (`check_actions` job) while it waits or runs, or when it
    /// failed.
    #[serde(default)]
    pub check_job: Option<ProjectJob>,
}

/// A project's job ([`ProjectDetail::status_job`], [`ProjectDetail::check_job`]): the last one of
/// its kind, shown until a run of it ends well (or is cancelled).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProjectJob {
    /// `pending | running | error`.
    pub state: String,
    /// Why it failed (`error`), or why it waits (`pending`: its agent is out of quota), in the
    /// user's language.
    pub error: Option<String>,
    /// When it failed (`error`).
    pub finished_at: Option<String>,
}

/// A calendar series linked to a project: every occurrence of the recurring event joins it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProjectSeries {
    pub series: String,
    /// Title of the event when it was linked.
    pub title: String,
}

/// What to know before a project's next meeting, put together without AI: what the last
/// meeting decided and left open, and the open actions with their checks.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ProjectBrief {
    /// Last meeting of the project before the one being prepared (or before now).
    pub last_meeting: Option<BriefMeeting>,
    /// Its decisions that still stand.
    pub decisions: Vec<Decision>,
    /// "Open questions" section of its summary (markdown, empty if none).
    pub questions: String,
    /// Open actions of the project (not from confidential meetings), with their checks.
    pub actions: Vec<Action>,
    /// The meeting recalled was found by its invited people: the one being prepared has neither a
    /// project nor a calendar series. Absent otherwise.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub same_invitees: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BriefMeeting {
    pub id: String,
    pub title: Option<String>,
    pub started_at: String,
}

/// Status of a project written by the agent, with the base context update it suggests.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProjectStatus {
    pub markdown: String,
    pub updated_at: String,
    /// New base context suggested by the agent, applied only when the user accepts it.
    pub context_proposal: Option<String>,
    /// A summary of the project was written after this status.
    #[serde(default)]
    pub stale: bool,
}

/// Report of one of a project's meetings.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectReport {
    pub meeting_id: String,
    pub title: Option<String>,
    pub started_at: String,
    pub version: i64,
    pub generated_at: String,
    pub markdown: String,
}

/// Meetings without a project that look like one series (same title once dates and numbers are
/// left out): offered as a project, to create or to join, after the user reviews them.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProjectSuggestion {
    /// Normalized title shared by the meetings (also the key to dismiss the suggestion).
    pub key: String,
    /// Proposed project name, from the most recent meeting's title.
    pub name: String,
    /// Existing project with the same name: the meetings would join it.
    pub project_id: Option<i64>,
    /// Newest first.
    pub meetings: Vec<SuggestedMeeting>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SuggestedMeeting {
    pub id: String,
    pub title: Option<String>,
    pub started_at: String,
}

/// A waiting AI rewrite proposal for a note (`memo_rewrites`, #1084).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemoRewrite {
    /// Proposed rewritten body text (plain/Markdown).
    pub body: String,
    /// Revision of the note when the rewrite started (`Memo.revision`), so the editor can tell
    /// whether the user edited the note meanwhile (#1152).
    pub base_revision: i64,
    /// Agent id that wrote this proposal (e.g. `local`, `claude-code`).
    pub agent: String,
    /// When the proposal was saved (RFC 3339).
    pub created_at: String,
}

/// What replaced the text a version of a note keeps (`memo_versions`, #1168), and what a client
/// says replaces a note's text (`update_memo`, `replacing`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemoVersionReason {
    /// The user typing: the replaced text is kept now and then.
    #[default]
    Edit,
    /// A text the AI proposed, accepted by the user: always kept, as the next two.
    Ai,
    /// An earlier version, restored.
    Restore,
    /// The user's text, written over the one saved elsewhere.
    Conflict,
    /// The note's file in its linked folder, changed there.
    Sync,
    /// The same note on another device of the user.
    Device,
}

impl MemoVersionReason {
    /// Stable SQL / payload name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Edit => "edit",
            Self::Ai => "ai",
            Self::Restore => "restore",
            Self::Conflict => "conflict",
            Self::Sync => "sync",
            Self::Device => "device",
        }
    }

    /// Parses a stored reason.
    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "edit" => Some(Self::Edit),
            "ai" => Some(Self::Ai),
            "restore" => Some(Self::Restore),
            "conflict" => Some(Self::Conflict),
            "sync" => Some(Self::Sync),
            "device" => Some(Self::Device),
            _ => None,
        }
    }
}

/// An earlier text of a note, without the text (#1168).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemoVersion {
    pub id: i64,
    /// When the text was replaced (RFC 3339).
    pub saved_at: String,
    /// When the text was last written (RFC 3339): the date to show.
    pub written_at: String,
    /// What replaced it.
    pub reason: MemoVersionReason,
    pub chars: i64,
}

/// [`MemoVersion`] with its text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemoVersionText {
    #[serde(flatten)]
    pub version: MemoVersion,
    pub body: String,
}

/// An action offered by the note's ✨ agent menu (#1101, D-017).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemoAssistAction {
    Fix,
    Clarify,
    Shorten,
    Expand,
    Translate,
    Structure,
    Link,
    ExtractActions,
}

impl MemoAssistAction {
    /// Stable SQL / payload name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Fix => "fix",
            Self::Clarify => "clarify",
            Self::Shorten => "shorten",
            Self::Expand => "expand",
            Self::Translate => "translate",
            Self::Structure => "structure",
            Self::Link => "link",
            Self::ExtractActions => "extract_actions",
        }
    }

    /// Parses a stored action name.
    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "fix" => Some(Self::Fix),
            "clarify" => Some(Self::Clarify),
            "shorten" => Some(Self::Shorten),
            "expand" => Some(Self::Expand),
            "translate" => Some(Self::Translate),
            "structure" => Some(Self::Structure),
            "link" => Some(Self::Link),
            "extract_actions" => Some(Self::ExtractActions),
            _ => None,
        }
    }

    /// True when this action proposes edited text (tracked changes).
    #[must_use]
    pub const fn is_edit(self) -> bool {
        matches!(self, Self::Fix | Self::Clarify | Self::Shorten | Self::Expand | Self::Translate | Self::Structure)
    }
}

/// One verified reference suggested by the ✨ « Link » action (#1101).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssistLinkSuggestion {
    /// Verbatim passage inside the note (or selection) to wrap in a `steno:` link.
    pub quote: String,
    pub kind: LinkKind,
    /// Target identifier verified against the exact candidate list that was sent.
    pub target: String,
    /// Display title of the candidate (meeting/note title, project name, or person name).
    pub title: String,
}

/// One action item proposed by the ✨ « Extract actions » action (#1101).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssistActionItem {
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due: Option<String>,
}

/// A waiting ✨ agent proposal for a public note (`memo_assists`, #1101, D-017).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemoAssist {
    pub action: MemoAssistAction,
    /// Selected passage when the user ran the action on a selection; `None` for the whole note.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selection: Option<String>,
    /// Exact source text sent to the agent (whole note or selection), used for content-anchored diffing.
    pub original: String,
    /// Proposed edited text (for edit actions).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// Verified link suggestions (for `link`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<AssistLinkSuggestion>,
    /// Extracted to-do items (for `extract_actions`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub actions: Vec<AssistActionItem>,
    /// Revision of the note when the assist started (`Memo.revision`, #1152).
    pub base_revision: i64,
    /// Agent id that produced this proposal.
    pub agent: String,
    /// When the proposal was saved (RFC 3339).
    pub created_at: String,
}

/// A note outside meetings (`memos`, issue #1081).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Memo {
    pub id: i64,
    /// One line, 500 characters at most; may be empty.
    pub title: String,
    /// Markdown kept as typed, 1 MiB at most.
    pub body: String,
    pub project_id: Option<i64>,
    pub confidential: bool,
    /// `typed` for a note written by the user.
    pub source: String,
    pub tags: Vec<String>,
    /// RFC 3339, with the local offset of when it was written: compare them as instants, never as
    /// text (#1151).
    pub created_at: String,
    pub updated_at: String,
    /// Raised by every write that changes the title, the body, the project, the confidentiality or
    /// the tags (#1152): `update_memo` refuses a change made on an older one (`baseRevision`).
    pub revision: i64,
    /// Waiting AI rewrite proposal (`memo_rewrites`, #1084), if any. Never populated by `steno mcp`.
    #[serde(default)]
    pub rewrite: Option<MemoRewrite>,
    /// True while a `rewrite_memo` job is pending or running for this note (#1084).
    #[serde(default)]
    pub rewrite_pending: bool,
    /// Waiting ✨ agent proposal (`memo_assists`, #1101), if any. Never populated by `steno mcp`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assist: Option<MemoAssist>,
    /// True while an `assist_memo` job is pending or running for this note (#1101).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub assist_pending: bool,
    /// RFC 3339 when pinned (`memos.pinned_at`, #1171); `None` when not pinned. Local presentation
    /// only — never populated by `steno mcp`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pinned_at: Option<String>,
    /// The folder the note is in (`memos.folder_id`, #1221), always one of its project's (or of
    /// « No project »); `None` at the root of its project or of « No project ».
    #[serde(default)]
    pub folder_id: Option<i64>,
}

/// A file attached to a note (`memo_files`, #1095): what the interface lists of it, never its
/// content (served by the app's `khairanfile:` scheme and `steno serve`'s `/api/files/<id>`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemoFile {
    pub id: i64,
    pub memo_id: i64,
    /// The file's name as given, cleaned (`inbound::file_name::checked`).
    pub name: String,
    /// The media type Khairan found: an image type only when the content is one.
    pub mime: String,
    /// Bytes.
    pub size: i64,
    /// RFC 3339, local offset.
    pub added_at: String,
    /// Whether the file is shown in the note (PNG, JPEG, GIF or WebP, read from its content); any
    /// other file is only served as a download.
    pub inline: bool,
    /// The paths by which the note's body embeds it, as typed (`![[image.png]]`,
    /// `![](attachments/image.png)`), once the note's linked folder gave it (#1277).
    #[serde(default)]
    pub embeds: Vec<String>,
}

/// A file attached to a note on another of the user's devices, whose content has not come here yet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AwaitedFile {
    /// Its name on every device: the note's text cites it by `steno:file/~<uid>` until it comes.
    pub uid: String,
    pub name: String,
    pub mime: String,
    /// Bytes.
    pub size: i64,
    /// Whether it will be shown in the note ([`MemoFile::inline`]).
    pub inline: bool,
    /// The paths by which the note's body embeds it ([`MemoFile::embeds`]).
    pub embeds: Vec<String>,
}

/// Space the files attached to notes take on disk (`files/` in the data folder): each content once.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct MemoFilesUsage {
    /// Files stored (a content attached several times counts once).
    pub files: u64,
    /// Their size, in bytes.
    pub bytes: u64,
}

/// How [`crate::Db::list_memo_summaries`] orders unpinned notes (#1171).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemoSort {
    /// Most recently edited first (`unixepoch(updated_at) DESC, id DESC`).
    #[default]
    Updated,
    /// Most recently created first (`unixepoch(created_at) DESC, id DESC`).
    Created,
    /// Alphabetical by displayed title (`title_key ASC, id ASC`).
    Title,
}

/// Which memos to list ([`crate::Db::list_memos`]); everything unset keeps every memo.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoFilter {
    /// Words to look for in the title and the body.
    #[serde(default)]
    pub query: Option<String>,
    #[serde(default)]
    pub project_id: Option<i64>,
    /// Only the memos filed in no project.
    #[serde(default)]
    pub no_project: bool,
    /// Only the memos carrying this tag (compared without case).
    #[serde(default)]
    pub tag: Option<String>,
    /// Leave out the confidential memos and those filed in a confidential project (the rule of
    /// [`crate::Db::public_memo`], what `steno mcp` may read). Set by `steno mcp` only: neither
    /// read from nor written to the API.
    #[serde(skip)]
    pub public_only: bool,
    #[serde(default)]
    pub limit: Option<i64>,
    #[serde(default)]
    pub offset: Option<i64>,
    /// Keyset paging ([`crate::Db::list_memo_summaries`]): only the notes after this one in the
    /// list's order.
    #[serde(default)]
    pub after: Option<MemoCursor>,
    /// Only the notes created at or after this instant (RFC 3339, any offset).
    #[serde(default)]
    pub created_from: Option<String>,
    /// With `query`: best match first instead of most recently changed first.
    #[serde(default)]
    pub ranked: bool,
    /// Only the notes in this folder or one of its sub-folders (#1221).
    #[serde(default)]
    pub folder_id: Option<i64>,
    /// Sort order for unpinned notes (#1171); defaults to `updated`.
    #[serde(default)]
    pub sort: Option<MemoSort>,
    /// When true (Notes list and Project notes tab, #1171), pinned notes are returned separately
    /// on the first page (`MemoPage::pinned`, in the order they were pinned) and left out of
    /// `MemoPage::memos` so they never duplicate across pages.
    #[serde(default)]
    pub pins_first: bool,
    /// The « Notes » list (#1178): the notes of the day leave `MemoPage::memos`, which the list
    /// gathers apart ([`crate::core::Core::list_day_notes`]). Not used by a search, whose results
    /// hold them one by one.
    #[serde(default)]
    pub group_day_notes: bool,
}

/// A note without its body: what lists show ([`crate::Db::list_memo_summaries`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MemoSummary {
    pub id: i64,
    /// As typed; may be empty.
    pub title: String,
    /// The first line of the body with text, references read as their labels, 200 characters at
    /// most (no `…`).
    pub first_line: String,
    /// The next line with text, read the same way.
    pub excerpt: String,
    pub project_id: Option<i64>,
    pub confidential: bool,
    pub source: String,
    pub tags: Vec<String>,
    pub created_at: String,
    pub updated_at: String,
    /// The note's revision ([`Memo::revision`]).
    pub revision: i64,
    /// RFC 3339 when pinned (#1171); `None` when not pinned. Never populated by `steno mcp`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pinned_at: Option<String>,
    /// RFC 3339 when moved to the trash (#1169); `None` for active notes. Never populated by
    /// `steno mcp`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deleted_at: Option<String>,
    /// The note's folder ([`Memo::folder_id`], #1221).
    #[serde(default)]
    pub folder_id: Option<i64>,
    /// `YYYY-MM-DD` when it is the note of that day (#1178). Never populated by `steno mcp`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub day: Option<String>,
}

/// Some of the notes of the day, latest day first ([`crate::core::Core::list_day_notes`], #1178).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DayNotePage {
    /// Each with its `day`.
    pub memos: Vec<MemoSummary>,
    /// The `before` of the next page (the last day given); `None` on the last page.
    pub next: Option<String>,
    /// How many notes of the day the filter keeps, all pages together.
    pub total: i64,
}

/// A note of the day and its neighbours ([`crate::core::Core::day_note_around`], #1178).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DayNoteAround {
    /// The note itself, with its `day`.
    pub memo: MemoSummary,
    /// The note of the nearest earlier day that has one.
    pub previous: Option<i64>,
    /// The note of the nearest later day that has one.
    pub next: Option<i64>,
}

/// One line of the note of the day as the home screen shows it (#1178), as plain text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DayNoteLine {
    /// `HH:MM` for a line added from the home screen, `None` for any other text of the note.
    pub time: Option<String>,
    pub text: String,
}

/// What the home screen shows of today's note (#1178): never its whole text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DayNote {
    pub id: i64,
    /// Its day, `YYYY-MM-DD`.
    pub day: String,
    /// The note or its project is confidential: `lines` is empty and `line_count` 0.
    pub confidential: bool,
    /// Its last three lines, oldest first.
    pub lines: Vec<DayNoteLine>,
    pub line_count: i64,
}

/// What [`crate::core::Core::delete_memo`] did with a note (#1169).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct MemoDeletion {
    /// `true`: moved to the trash, `restore_memo` gives it back. `false`: a blank note (no title,
    /// no text, no attachment) deleted outright, nothing to restore.
    pub trashed: bool,
}

/// What [`crate::core::Core::delete_memos`] did with several notes (#1242), each list in the
/// order given, each id once.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct MemosDeletion {
    /// Moved to the trash: `restore_memo` gives each back.
    pub trashed: Vec<i64>,
    /// Blank notes (no title, no text, no attachment) deleted outright: nothing to restore.
    pub removed: Vec<i64>,
    /// Unknown ids and notes already in the trash: left alone.
    pub not_found: Vec<i64>,
}

/// What [`crate::core::Core::move_memos`] did with several notes (#1242), each list in the order
/// given, each id once.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct MemosMove {
    /// Now at the destination (those already there included).
    pub moved: Vec<i64>,
    /// Unknown ids and notes in the trash: left alone.
    pub not_found: Vec<i64>,
}

/// A meeting in the trash (#1258).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TrashedMeeting {
    #[serde(flatten)]
    pub meeting: Meeting,
    /// When it was moved there (RFC 3339); removed for good 30 days later.
    pub deleted_at: String,
}

/// A page of the meetings' trash ([`crate::core::Core::list_trashed_meetings`]).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MeetingTrashPage {
    pub meetings: Vec<TrashedMeeting>,
    /// Total number of meetings in the trash.
    pub total: i64,
}

/// What became of a deleted meeting: in the trash, or removed at once (a blank planned one).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct MeetingDeletion {
    pub trashed: bool,
}

/// What a restoration did, each list in the order given.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MeetingsRestoration {
    pub restored: Vec<String>,
    /// Not in the trash.
    pub not_found: Vec<String>,
}

/// A page of trashed notes ([`crate::core::Core::list_trashed_memos`], #1169).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MemoTrashPage {
    pub memos: Vec<MemoSummary>,
    /// Total number of notes currently in the trash.
    pub total: i64,
}

/// Where a page of [`MemoSummary`] ends: the last note it holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemoCursor {
    pub updated_at: String,
    pub id: i64,
    /// Sort key for non-default orders (`created_at` for `created`, `title_key` for `title`, #1171).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
}

/// Which checkboxes of notes are asked for ([`crate::core::Core::list_note_boxes`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NoteBoxStatus {
    Open,
    Done,
}

/// The filter of `list_note_boxes`: everything unset keeps every box.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NoteBoxFilter {
    pub status: Option<NoteBoxStatus>,
    /// The note's project.
    pub project_id: Option<i64>,
    /// Where the previous page ended.
    pub after: Option<MemoCursor>,
    /// Notes in the page (20 when unset, 200 at most).
    pub limit: Option<i64>,
}

/// A checkbox written in a note (#1324).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NoteBox {
    /// Its line in the note's body, from 1.
    pub line: u32,
    /// Its words as plain text.
    pub text: String,
    /// The start of its words as typed, to find them in the note.
    pub find: String,
    pub done: bool,
}

/// The checkboxes of one note, in text order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NoteBoxes {
    pub id: i64,
    pub title: String,
    pub first_line: String,
    pub created_at: String,
    /// With `id`, the `after` that resumes the list past this note.
    pub updated_at: String,
    /// The note's revision they were read at: what `tick_note_box` is made on.
    pub revision: i64,
    /// The first 20.
    pub boxes: Vec<NoteBox>,
    /// How many more the note has.
    pub more: usize,
}

/// A page of notes with checkboxes, most recently changed first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NoteBoxesPage {
    pub notes: Vec<NoteBoxes>,
    pub next: Option<MemoCursor>,
    /// Some confidential note holds such a box (said on the first page only).
    pub confidential_left_out: bool,
}

/// A page of notes ([`crate::core::Core::list_memo_summaries`]).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MemoPage {
    pub memos: Vec<MemoSummary>,
    /// Pinned notes matching the filter (first page only when `pinsFirst` is set, #1171).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pinned: Vec<MemoSummary>,
    /// The `after` of the next page; `None` on the last page and for a ranked search.
    pub next: Option<MemoCursor>,
    /// How many notes the filter keeps, all pages together.
    pub total: i64,
}

/// A meeting's notepad as the « Notes » list shows it (`list_meeting_notes`, #1297): a read-only row
/// that opens the meeting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MeetingNoteSummary {
    pub meeting_id: String,
    pub title: Option<String>,
    /// The meeting's start.
    pub started_at: String,
    pub project_id: Option<i64>,
    /// The meeting's flag or its project's.
    pub confidential: bool,
    /// The first line of the notepad as plain text, 200 characters at most; empty for a
    /// confidential meeting.
    pub first_line: String,
    /// When its last line was written.
    pub updated_at: String,
}

/// Where a page of [`MeetingNoteSummary`] ends: the sort value of its last row (a date, or the
/// normalized title) and its meeting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MeetingNoteCursor {
    pub key: String,
    pub id: String,
}

/// A page of the notes taken in meetings ([`crate::core::Core::list_meeting_notes`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MeetingNotesPage {
    pub meetings: Vec<MeetingNoteSummary>,
    /// The `after` of the next page; `None` on the last page and for a search.
    pub next: Option<MeetingNoteCursor>,
    /// How many meetings the filter keeps, all pages together.
    pub total: i64,
}

/// A folder of notes (`memo_folders`, #1221): inside a project or outside any project, nested in
/// another folder or at the root. A folder has no confidentiality of its own: its notes follow their
/// project's rules.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemoFolder {
    pub id: i64,
    /// `None` at the root of its project (or of « No project »).
    pub parent_id: Option<i64>,
    /// Always its parent's.
    pub project_id: Option<i64>,
    /// One line, 200 characters at most, without `/`; unique among its siblings (case aside).
    pub name: String,
    /// Order among its siblings, from 0.
    pub position: i64,
    pub created_at: String,
    /// Notes directly in it, out of the trash (confidential ones included: the user's own tree).
    pub notes: i64,
    /// Notes in it and in its sub-folders, out of the trash.
    pub total: i64,
}

/// The notes at the root of a project, or of « No project » (`project_id` `None`), in the tree of
/// [`MemoFolderTree`] (#1221).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MemoFolderRoot {
    pub project_id: Option<i64>,
    /// Notes at its root, in no folder.
    pub notes: i64,
    /// Every note of the project (or of « No project »), folders included.
    pub total: i64,
}

/// Every folder of notes with its counts, and the counts of each project's root (#1221): what the
/// sidebar's tree shows. Folders in their order among their siblings; roots for « No project »
/// (always) and every project that has notes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MemoFolderTree {
    pub folders: Vec<MemoFolder>,
    pub roots: Vec<MemoFolderRoot>,
}

/// Where a link between notes and a folder on disk stands (`memo_sync_links.state`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemoSyncState {
    /// Linked, the first pass has not ended yet.
    Syncing,
    /// Kept in step both ways.
    Active,
    /// The project became confidential: nothing is written, the files are left as they are.
    PausedConfidential,
    /// One pass saw many files disappear (a `git checkout`, an unmounted drive): nothing is
    /// trashed until the user says so (`resume_memo_sync`).
    PausedDeletions,
    /// The folder is gone or is not a folder any more.
    Missing,
    /// Another of the user's devices keeps the same folder: its files are left to it.
    PausedElsewhere,
}

impl MemoSyncState {
    /// Its value in the database and on the wire.
    pub fn as_str(self) -> &'static str {
        match self {
            MemoSyncState::Syncing => "syncing",
            MemoSyncState::Active => "active",
            MemoSyncState::PausedConfidential => "paused_confidential",
            MemoSyncState::PausedDeletions => "paused_deletions",
            MemoSyncState::Missing => "missing",
            MemoSyncState::PausedElsewhere => "paused_elsewhere",
        }
    }

    /// The state stored as `s`; an unknown value reads as `Syncing` (the next pass sets it).
    pub fn parse(s: &str) -> MemoSyncState {
        match s {
            "active" => MemoSyncState::Active,
            "paused_confidential" => MemoSyncState::PausedConfidential,
            "paused_deletions" => MemoSyncState::PausedDeletions,
            "missing" => MemoSyncState::Missing,
            "paused_elsewhere" => MemoSyncState::PausedElsewhere,
            _ => MemoSyncState::Syncing,
        }
    }

    /// The link is paused: passes change nothing until it is resumed.
    pub fn paused(self) -> bool {
        matches!(
            self,
            MemoSyncState::PausedConfidential | MemoSyncState::PausedDeletions | MemoSyncState::Missing | MemoSyncState::PausedElsewhere
        )
    }
}

/// A file of a linked folder the last pass could not read or write.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemoSyncFileError {
    /// POSIX, relative to the linked folder.
    pub path: String,
    /// Why, in the interface's language.
    pub error: String,
}

/// A project root or a note folder kept in step with a folder on disk (`list_memo_sync_links`,
/// `steno://memo-sync`, #1245).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MemoSyncLink {
    pub id: i64,
    /// The linked project root; `None` for a note folder.
    pub project_id: Option<i64>,
    /// The linked note folder; `None` for a project root.
    pub folder_id: Option<i64>,
    /// Absolute path of the folder on disk.
    pub dir: String,
    pub state: MemoSyncState,
    /// End of the last pass (ISO 8601); `None` before the first one.
    pub last_sync_at: Option<String>,
    /// Why the last pass did not sync everything, in the interface's language.
    pub last_error: Option<String>,
    /// Files written for the link's notes.
    pub files: i64,
    /// Conflict copies still out of the trash.
    pub conflicts: i64,
    /// Confidential notes of its scope, never written to the folder.
    pub withheld: i64,
    /// Files gone at once that wait for the user's choice (`paused_deletions`).
    pub pending_deletions: i64,
    /// The name of the device that keeps the same folder (`paused_elsewhere`); `None` when none does any more.
    pub kept_by: Option<String>,
    /// Nothing is read nor written there until the user's devices are in step for the first time.
    pub waiting: bool,
    /// Files the last pass could not read or write (at most 20).
    pub file_errors: Vec<MemoSyncFileError>,
    /// The folder is in a git repository (its history may keep what Khairan removes).
    pub git: bool,
    /// Wikilinks waiting for the user's choice after notes were renamed (#1279).
    pub pending_wikilinks: Option<PendingWikilinks>,
}

/// Wikilinks (`[[Name]]`) that still name renamed notes by their old name: too many notes hold one
/// to be changed without asking (`update_renamed_wikilinks`, #1279).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PendingWikilinks {
    /// Notes holding one.
    pub notes: i64,
    /// Notes renamed.
    pub renamed: i64,
    /// The title of the one renamed last.
    pub title: String,
}

/// What to do with the notes of the files gone at once from a linked folder
/// (`resume_memo_sync`, state `paused_deletions`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemoSyncDeletions {
    /// Their notes go to the 30-day trash.
    Trash,
    /// Their files are written again from the notes.
    Restore,
}

/// A folder about to be linked, read without opening a file (`inspect_memo_sync_folder`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MemoSyncPreview {
    /// Absolute canonical path.
    pub dir: String,
    /// Its last component.
    pub name: String,
    pub git: bool,
    /// Markdown files found (at most 20,000).
    pub notes: usize,
    /// The walk stopped early (too many files or folders, an unreadable sub-folder).
    pub truncated: bool,
}

/// A note that cites something, as « Cité dans » lists it (`list_backlinks`, #1094).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Backlink {
    pub memo_id: i64,
    /// As the lists name the note: its title, else its first line, else « Note du » and its creation date; « Note
    /// confidentielle » for a confidential note without title.
    pub title: String,
    pub confidential: bool,
    pub updated_at: String,
    /// The line that cites the target, as plain text (references read as their labels), cut
    /// around the reference (`…` where cut). Empty for a confidential note, as in the lists.
    pub snippet: String,
}

/// A page of [`Backlink`]s, most recently changed note first.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BacklinkPage {
    pub backlinks: Vec<Backlink>,
    /// The `cursor` of the next page; `None` on the last page.
    pub next: Option<MemoCursor>,
    /// How many notes cite the target, all pages together.
    pub total: i64,
}

/// What a `steno:` address in a note points to (`docs/contracts.md` §9, Note references).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LinkKind {
    Note,
    Meeting,
    Extract,
    Person,
    Project,
    Action,
    Decision,
}

impl LinkKind {
    /// Every kind, in the order of the address grammar.
    pub const ALL: [LinkKind; 7] =
        [LinkKind::Note, LinkKind::Meeting, LinkKind::Extract, LinkKind::Person, LinkKind::Project, LinkKind::Action, LinkKind::Decision];

    /// The lowercase name used in addresses and in the database.
    pub fn as_str(self) -> &'static str {
        match self {
            LinkKind::Note => "note",
            LinkKind::Meeting => "meeting",
            LinkKind::Extract => "extract",
            LinkKind::Person => "person",
            LinkKind::Project => "project",
            LinkKind::Action => "action",
            LinkKind::Decision => "decision",
        }
    }
}

/// A canonical reference: the kind and its target. `target` is a decimal id (note, extract,
/// project), the meeting id, the decoded person key, or `<meeting id>/<decimal id>` (action,
/// decision).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct LinkRef {
    pub kind: LinkKind,
    pub target: String,
}

/// What the reference autocomplete offers (`find_link_targets`): a target and what to show of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkTarget {
    pub kind: LinkKind,
    /// As in [`LinkRef::target`]; a person's is the key of the person a spelling was merged into.
    pub target: String,
    /// The current title (the label to insert). A note's is cut to 120 characters, as is the first
    /// sentence an extract without title is shown by.
    pub title: String,
    /// RFC 3339: a note's last change, a meeting's start, the start of the meeting of an extract,
    /// an action or a decision, a person's last meeting; `None` for a project.
    pub date: Option<String>,
    /// The title of the meeting of an extract, an action or a decision.
    pub meeting: Option<String>,
    /// The project of the note, or of the meeting (of the extract, action or decision).
    pub project_id: Option<i64>,
    pub project: Option<String>,
    /// Always `false` for a person.
    pub confidential: bool,
    /// The name a `[[Name]]` in the citing note means this note by: both are in one linked folder
    /// (`Core::find_link_targets_for`). `None` for anything else, cited by its `steno:` address.
    #[serde(default)]
    pub wikilink: Option<String>,
}

/// Whether the target of a reference still exists (`resolve_links`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkStatus {
    Found,
    /// The target is gone (or the address is not one).
    Deleted,
    /// An action or a decision the report no longer holds (a new summary replaced it), whose
    /// meeting is still there.
    NotInReport,
}

/// What a chip shows of a reference (`resolve_links`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolvedLink {
    pub kind: LinkKind,
    /// As given.
    pub target: String,
    pub status: LinkStatus,
    /// The current title, with the kind's fallback (« Réunion », « Note du … »); `None` when the
    /// target is not found, and for an action or a decision without text (the label is shown).
    pub title: Option<String>,
    /// As in [`LinkTarget::date`].
    pub date: Option<String>,
    /// The meeting of a meeting, an extract, an action or a decision (also when `not_in_report`).
    pub meeting_id: Option<String>,
    /// The first sentence of an extract.
    pub segment_id: Option<i64>,
    /// The key of the person a spelling was merged into.
    pub person_key: Option<String>,
    /// The current flag; for a target that is gone, the last one seen. Always `false` for a person.
    pub confidential: bool,
    /// Whether the action found is done (#1097); absent for anything else.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub done: Option<bool>,
}
