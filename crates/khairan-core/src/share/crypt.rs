//! Password-protected `.khairan` files, the app's side: how a password is held and read. The
//! container and its encryption are `khairan_format::crypt`, re-exported here.

use crate::inbound;
use anyhow::{Context, Result, bail};
use zeroize::Zeroizing;

pub use khairan_format::crypt::{MAX_PASSWORD_CHARS, MIN_PASSWORD_CHARS, check_password, is_protected};
pub use khairan_format::{PasswordRequired, WrongPassword};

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
