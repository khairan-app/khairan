//! The note of the day (#1178): an ordinary note that has a day. The core takes the date and the
//! time, in the computer's time zone, when a line is added; nothing is created before that.

use super::{Core, MEMO_MAX_BODY_BYTES};
use crate::events::{CoreEvent, MemoChangeKind, MemosChanged};
use crate::inbound::text::{Max, checked_block};
use crate::model::DayNote;
use anyhow::{Result, bail};
use jiff::ZonedDateTime;

/// Why a line was not added to the note of the day.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DayNoteRefusal {
    Archived,
    Full,
}

impl std::fmt::Display for DayNoteRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Archived => "le projet de la note du jour est archivé",
            Self::Full => "la note du jour est pleine (1 Mio au plus)",
        })
    }
}

impl std::error::Error for DayNoteRefusal {}

/// The date written in full, the title a note of the day is given: « Mardi 15 décembre 2026 »,
/// "Tuesday 15 December 2026".
fn title(date: jiff::civil::Date, lang: &str) -> String {
    const FR_DAYS: [&str; 7] = ["Lundi", "Mardi", "Mercredi", "Jeudi", "Vendredi", "Samedi", "Dimanche"];
    const EN_DAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
    let weekday = usize::try_from(date.weekday().to_monday_zero_offset()).unwrap_or(0);
    const FR_MONTHS: [&str; 12] =
        ["janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre", "décembre"];
    const EN_MONTHS: [&str; 12] =
        ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    let (days, months) = if lang == "en" { (EN_DAYS, EN_MONTHS) } else { (FR_DAYS, FR_MONTHS) };
    let month = usize::try_from(date.month()).unwrap_or(1).saturating_sub(1);
    let day = date.day();
    let ordinal = if day == 1 && lang != "en" { "er" } else { "" };
    format!(
        "{} {day}{ordinal} {} {}",
        days.get(weekday).copied().unwrap_or_default(),
        months.get(month).copied().unwrap_or_default(),
        date.year()
    )
}

/// `text` as one list item of the time `now`: its further lines stay inside it, its blank lines
/// are left out.
fn item(now: &ZonedDateTime, text: &str) -> String {
    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    let mut item = format!("- **{}** {}", now.strftime("%H:%M"), lines.next().unwrap_or_default());
    for line in lines {
        item.push_str("\n  ");
        item.push_str(line);
    }
    item
}

impl Core {
    /// What the home screen shows of today's note; `None` when it does not exist. Writes nothing.
    ///
    /// # Errors
    ///
    /// When the database cannot be read.
    pub fn day_note(&self) -> Result<Option<DayNote>> {
        self.day_note_at(&ZonedDateTime::now())
    }

    pub(crate) fn day_note_at(&self, now: &ZonedDateTime) -> Result<Option<DayNote>> {
        self.inner.db.day_note(&now.date().to_string())
    }

    /// Adds `text` with the current time at the end of today's note, creating the note with its
    /// first line. `write_id` comes back in the `steno://memos` of the change.
    ///
    /// # Errors
    ///
    /// Refused, nothing written, for an empty text, a note whose project is archived and a note
    /// that would be over 1 MiB.
    pub fn add_day_note_line(&self, text: &str, write_id: Option<i64>) -> Result<DayNote> {
        self.add_day_note_line_at(&ZonedDateTime::now(), text, write_id)
    }

    pub(crate) fn add_day_note_line_at(&self, now: &ZonedDateTime, text: &str, write_id: Option<i64>) -> Result<DayNote> {
        let text = checked_block("texte de la note", text, Max::Bytes(MEMO_MAX_BODY_BYTES))?;
        if text.trim().is_empty() {
            bail!("la note est vide");
        }
        let title = title(now.date(), self.inner.lang());
        let (summary, write, card) = self.inner.db.add_day_note_line(&now.date().to_string(), &title, &item(now, &text))?;
        self.inner.stop_runs(&write.withdrawn);
        let links_changed = write.links_changed;
        self.inner.emit(CoreEvent::Memos(MemosChanged { write_id, links_changed, ..MemosChanged::one(summary, MemoChangeKind::Body) }));
        if write.flagged_others {
            self.inner.emit(CoreEvent::Memos(MemosChanged::many()));
        }
        Ok(card)
    }
}
