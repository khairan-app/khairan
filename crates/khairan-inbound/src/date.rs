//! Dates and times from outside: RFC 3339 only, compared as instants.

use anyhow::{Result, anyhow};

/// The instant of an RFC 3339 time (`2026-11-24T10:00:00+01:00`, `2026-11-24T09:00:00.5Z`).
///
/// # Errors
///
/// Fails on any other text (a date alone, a time without an offset, extra characters), naming
/// `field`.
pub fn rfc3339(field: &str, s: &str) -> Result<jiff::Timestamp> {
    khairan_protocol::parse_rfc3339(s).map(|t| t.timestamp()).ok_or_else(|| anyhow!("date invalide dans {field}"))
}

/// Refuses `t` when it is more than `margin` after `limit` (with [`jiff::SignedDuration::ZERO`]:
/// when it is after it at all). An export date may be a day ahead of the reader's clock that
/// drifts; a start may not be after its end.
///
/// # Errors
///
/// Fails when `t` is too late, naming `field`.
pub fn not_after(field: &str, t: jiff::Timestamp, limit: jiff::Timestamp, margin: jiff::SignedDuration) -> Result<()> {
    if t.duration_since(limit) > margin {
        return Err(anyhow!("date trop tardive dans {field}"));
    }
    Ok(())
}
