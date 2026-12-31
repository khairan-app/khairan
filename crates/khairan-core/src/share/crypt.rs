//! Password-protected `.khairan` files, the app's side: how a password is held and read. The
//! container and its encryption are `khairan_format::crypt`, re-exported here.

use crate::inbound;
use anyhow::{Context, Result, bail};
use std::fmt;
use zeroize::Zeroizing;

pub use khairan_format::crypt::{MAX_PASSWORD_CHARS, MIN_PASSWORD_CHARS, is_protected};

#[cfg(test)]
pub(crate) use khairan_format::testing::{HEADER_LEN, KdfParams, OVERHEAD, encrypt_with};

/// Largest password file read ([`read_password_file`]), in bytes.
pub const MAX_PASSWORD_FILE_BYTES: u64 = 4 * 1024;

/// A password as typed, wiped from memory when it is dropped.
pub type Password = Zeroizing<String>;

/// The password written on the first line of the file at `path` (the `steno` CLI's
/// `--password-file`: a password on the command line would be visible to the other programs of
/// the computer), without its line break (`\n` or `\r\n`); the rest of the file is not used. Read
/// with a bound ([`MAX_PASSWORD_FILE_BYTES`]), whatever size the file system reports; the buffers
/// are wiped once dropped. Its length is checked where it is used ([`check_password`]).
///
/// # Errors
///
/// Fails when the file cannot be read, holds more than [`MAX_PASSWORD_FILE_BYTES`] bytes or is
/// not UTF-8 text.
pub fn read_password_file(path: &std::path::Path) -> Result<Password> {
    let bytes = Zeroizing::new(
        inbound::bytes::read_bounded_file(path, MAX_PASSWORD_FILE_BYTES)
            .with_context(|| format!("impossible de lire {}", path.display()))?,
    );
    let Ok(text) = std::str::from_utf8(&bytes) else {
        bail!("fichier de mot de passe illisible ({} n'est pas en UTF-8)", path.display());
    };
    let line = text.split('\n').next().unwrap_or_default();
    Ok(Password::new(line.strip_suffix('\r').unwrap_or(line).to_string()))
}

/// A protected file read without a password: the interface recognises it by its code
/// ([`PasswordRequired::CODE`], `ApiError::PasswordRequired`) and asks for the password.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PasswordRequired;

impl PasswordRequired {
    /// Stable code of the API error (`docs/contracts.md` §5): never match on the message.
    pub const CODE: &'static str = "password_required";

    /// The refusal behind `err`, if any.
    #[must_use]
    pub fn find(err: &anyhow::Error) -> bool {
        err.chain().any(|cause| cause.downcast_ref::<Self>().is_some())
    }
}

impl fmt::Display for PasswordRequired {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ce fichier Khairan est protégé par un mot de passe")
    }
}

impl std::error::Error for PasswordRequired {}

/// A protected file that does not open with the password given: a wrong password or a damaged
/// file, which AEAD cannot tell apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WrongPassword;

impl WrongPassword {
    /// The refusal behind `err`, if any.
    #[must_use]
    pub fn find(err: &anyhow::Error) -> bool {
        err.chain().any(|cause| cause.downcast_ref::<Self>().is_some())
    }
}

impl fmt::Display for WrongPassword {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("mot de passe incorrect ou fichier endommagé")
    }
}

impl std::error::Error for WrongPassword {}

/// Refuses a password shorter than [`MIN_PASSWORD_CHARS`] or longer than [`MAX_PASSWORD_CHARS`]
/// characters. Used as typed: neither trimmed nor normalized.
///
/// # Errors
///
/// Fails for a password outside these bounds.
pub fn check_password(password: &str) -> Result<()> {
    Ok(khairan_format::crypt::check_password(password)?)
}
