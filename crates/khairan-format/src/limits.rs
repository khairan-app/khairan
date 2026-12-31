//! What a `.khairan` file may hold. Within 2.x a limit is only ever raised.

/// Characters of a project's name.
pub const MAX_PROJECT_NAME_CHARS: usize = 120;
/// Characters of a project's base context.
pub const MAX_CONTEXT_CHARS: usize = 60_000;
/// Largest plain file read (bytes).
pub const MAX_FILE_BYTES: usize = 32 * 1024 * 1024;
/// Largest file taken from outside (bytes): a plain file of [`MAX_FILE_BYTES`], or a protected one
/// holding it (77 bytes more).
pub const MAX_INPUT_BYTES: usize = MAX_FILE_BYTES + crate::crypt::OVERHEAD;
/// Meetings of a `project` file: a weekly meeting for 38 years, a daily one for 8.
pub const MAX_PROJECT_MEETINGS: usize = 2_000;
/// Sentences of a transcript.
pub const MAX_SEGMENTS: usize = 200_000;
/// Characters of a note.
pub const MAX_NOTE_TEXT: usize = 20_000;
/// Chapters of a transcript.
pub const MAX_CHAPTERS: usize = 500;
/// Characters of a chapter's title.
pub const MAX_CHAPTER_TITLE: usize = 120;
/// Speakers, participants.
pub const MAX_PEOPLE: usize = 1_000;
/// Characters of a title.
pub const MAX_TITLE: usize = 500;
/// Characters of a name, an owner, a due date, a provider, a model, a call app.
pub const MAX_NAME: usize = 200;
/// Characters of a sentence of the transcript.
pub const MAX_SEGMENT_TEXT: usize = 20_000;
/// Characters of a decision or an action.
pub const MAX_ITEM_TEXT: usize = 5_000;
/// Bytes of a summary.
pub const MAX_SUMMARY_BYTES: usize = 2 * 1024 * 1024;
/// References of a summary (links to code and tools).
pub const MAX_REFS: usize = 500;
/// Characters of a reference's kind or identifier (`kind`, `ref`).
pub const MAX_REF_KEY: usize = 200;
/// Characters of a reference's title.
pub const MAX_REF_TITLE: usize = 300;
/// Characters of a reference's note, or of the evidence of an action's check.
pub const MAX_NOTE: usize = 600;
/// Bytes of a link.
pub const MAX_URL: usize = 500;
/// Schemes of the links a file holds.
pub const LINK_SCHEMES: &[&str] = &["https"];
/// How far after the reader's clock an export date, or the date of an action's check, may be.
pub const MAX_CLOCK_AHEAD_SECONDS: i64 = 24 * 60 * 60;

/// The statuses an action's check may have.
pub const CHECK_STATUSES: [&str; 4] = ["done", "in_progress", "not_started", "unknown"];
