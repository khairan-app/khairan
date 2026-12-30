//! Why a file is refused, and how the caller tells the reasons apart.

use std::fmt;

/// What kind of refusal an [`Error`] is. Match on it, never on the message.
///
/// A later 2.x may tell more kinds apart, so a `match` keeps a `_` arm.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ErrorKind {
    /// Written by a newer Khairan: a higher format version, or a kind of file not known yet.
    Unsupported,
    /// Over a limit of size or of number of entries, as it is or once decompressed.
    TooLarge,
    /// The file is protected and no password was given ([`unlock`](crate::unlock),
    /// [`archive::open`](crate::archive::open)).
    PasswordRequired,
    /// The file does not open with this password: a wrong one or a damaged file, which the
    /// encryption cannot tell apart.
    WrongPassword,
    /// Refused for what it is or holds: not a Khairan file, damaged, a field missing or over its
    /// limit; or a password too short or too long.
    Invalid,
    /// Not about the content: the file could not be read from the disk, or written.
    Other,
}

/// A file refused, or that could not be read or written.
///
/// Its message ([`Display`](fmt::Display)) is in French, the source language of Khairan's
/// interface, and names the reason; [`source`](std::error::Error::source) gives the cause under
/// it, if any.
#[derive(Debug)]
pub struct Error {
    kind: ErrorKind,
    cause: anyhow::Error,
}

impl Error {
    /// The kind of this refusal.
    #[must_use]
    pub fn kind(&self) -> ErrorKind {
        self.kind
    }

    /// The public error of an internal one.
    pub(crate) fn of(cause: anyhow::Error) -> Self {
        Self { kind: kind_of(&cause), cause }
    }

    /// A failure to write: not about the content of a file.
    pub(crate) fn writing(cause: anyhow::Error) -> Self {
        Self { kind: ErrorKind::Other, cause }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.cause)
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.cause.chain().nth(1)
    }
}

/// An internal error marked with its kind.
#[derive(Debug)]
struct Marked(ErrorKind, anyhow::Error);

impl fmt::Display for Marked {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.1)
    }
}

impl std::error::Error for Marked {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.1.chain().nth(1)
    }
}

/// `e`, told apart as `kind`; its message and causes are unchanged.
pub(crate) fn marked(kind: ErrorKind, e: anyhow::Error) -> anyhow::Error {
    anyhow::Error::new(Marked(kind, e))
}

/// The kind of an internal error: the one it was marked with, otherwise an input or output error,
/// otherwise a refusal of the content.
pub(crate) fn kind_of(e: &anyhow::Error) -> ErrorKind {
    if let Some(Marked(kind, _)) = e.downcast_ref::<Marked>() {
        return *kind;
    }
    if e.chain().any(|cause| cause.is::<std::io::Error>()) { ErrorKind::Other } else { ErrorKind::Invalid }
}
