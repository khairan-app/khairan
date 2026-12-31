//! Format versions of files from outside.

use anyhow::{Result, bail};

/// Refuses a format version above `supported`, the highest this Khairan reads: the file was written
/// by a newer Khairan, and the user is told to update. A version below the first one is the caller's
/// to judge (usually: not a file of that format).
///
/// # Errors
///
/// Fails when `found` is above `supported`.
pub fn check_format_version(found: u64, supported: u32) -> Result<()> {
    if found > u64::from(supported) {
        bail!("ce fichier vient d'une version plus récente de Khairan : mettez Khairan à jour");
    }
    Ok(())
}
