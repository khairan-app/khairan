//! The checks of data from outside that `khairan-core` and `khairan-format` share, so that a limit
//! or a rule is written once: bounded reads, zip archives, texts, lists, dates, links, format
//! versions and tags.
//!
//! **Internal to Khairan**: no stability is promised, anything here may change in any version
//! (`docs/contracts.md`, Compatibility). What each input accepts is written in `docs/contracts.md`
//! (§9, Inputs).
//!
//! The refusals of [`bytes`] and [`zip`] carry a [`Refusal`]: its message is generic, and a caller
//! that names its input (a `.khairan` file, a document) words its own from it with [`refusal`].

pub mod bytes;
pub mod date;
pub mod list;
pub mod tags;
pub mod text;
pub mod url;
pub mod version;
pub mod zip;

use std::fmt;

/// Why [`bytes`] or [`zip`] refused an input (see [`refusal`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// More than `max` bytes: as is, once decoded or once decompressed.
    TooLarge { max: u64 },
    /// An archive of `count` entries, more than its limit.
    TooManyEntries { count: usize },
    /// Not a zip archive, where one is required.
    NotZip,
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        const MB: u64 = 1024 * 1024;
        match *self {
            // The limit in whole units, rounded down: what is refused is always more than it says.
            Self::TooLarge { max } if max >= MB => write!(f, "contenu trop volumineux (plus de {} Mo)", max / MB),
            Self::TooLarge { max } if max >= 1024 => write!(f, "contenu trop volumineux (plus de {} Ko)", max / 1024),
            Self::TooLarge { max } => write!(f, "contenu trop volumineux (plus de {max} octets)"),
            Self::TooManyEntries { count } => write!(f, "archive trop complexe ({count} fichiers internes)"),
            Self::NotZip => f.write_str("archive zip attendue"),
        }
    }
}

impl std::error::Error for Refusal {}

/// The [`Refusal`] that `e` is, if it is one (and not a read or format error).
pub fn refusal(e: &anyhow::Error) -> Option<Refusal> {
    e.downcast_ref::<Refusal>().copied()
}
