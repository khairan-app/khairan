//! What the sidecars read the way the core does (`khairan_core::paths`): environment variables
//! named `KHAIRAN_<name>` first, then Sténo 1.x's `STENO_<name>`, and the data folder `Khairan`
//! (or an existing `Steno` one, kept by installs made before the rename).

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// `KHAIRAN_<suffix>`, else `STENO_<suffix>`; an empty value counts as unset.
pub fn var(suffix: &str) -> Option<String> {
    var_from(std::env::var(format!("KHAIRAN_{suffix}")).ok(), std::env::var(format!("STENO_{suffix}")).ok())
}

/// [`var`], for a value that may not be UTF-8 (a path).
pub fn var_os(suffix: &str) -> Option<OsString> {
    std::env::var_os(format!("KHAIRAN_{suffix}"))
        .filter(|v| !v.is_empty())
        .or_else(|| std::env::var_os(format!("STENO_{suffix}")).filter(|v| !v.is_empty()))
}

fn var_from(khairan: Option<String>, steno: Option<String>) -> Option<String> {
    khairan.filter(|v| !v.is_empty()).or_else(|| steno.filter(|v| !v.is_empty()))
}

/// The app's folder in the user's folder `parent`: `Khairan`, or `Steno` when only that one
/// exists (as `khairan_core::paths`).
pub fn app_dir(parent: &Path) -> PathBuf {
    let khairan = parent.join("Khairan");
    let legacy = parent.join("Steno");
    if !khairan.exists() && legacy.exists() { legacy } else { khairan }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn khairan_s_variable_comes_first_and_an_empty_one_is_unset() {
        let s = |v: &str| Some(v.to_string());
        assert_eq!(var_from(s("a"), s("b")), s("a"));
        assert_eq!(var_from(None, s("b")), s("b"));
        assert_eq!(var_from(s(""), s("b")), s("b"));
        assert_eq!(var_from(s(""), s("")), None);
        assert_eq!(var_from(None, None), None);
    }

    #[test]
    fn app_dir_prefers_khairan_and_keeps_an_existing_steno_folder() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(app_dir(d.path()), d.path().join("Khairan"));
        std::fs::create_dir(d.path().join("Steno")).unwrap();
        assert_eq!(app_dir(d.path()), d.path().join("Steno"));
        std::fs::create_dir(d.path().join("Khairan")).unwrap();
        assert_eq!(app_dir(d.path()), d.path().join("Khairan"));
    }
}
