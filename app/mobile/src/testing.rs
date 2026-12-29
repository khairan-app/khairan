//! The tests of this crate never touch the folders of whoever runs them. The core's own tests are kept apart by the core itself,
//! which cannot know that another crate is testing: a core made here without this one uses the real data folder.

use khairan_core::core::{Core, CoreOptions, DeviceKind};
use khairan_core::db::Db;
use std::path::Path;
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

/// The folder all the tests of this run share. Chosen before the first core is made.
pub(crate) fn folder() -> &'static Path {
    static FOLDER: OnceLock<std::path::PathBuf> = OnceLock::new();
    FOLDER.get_or_init(|| {
        let folder = tempfile::Builder::new().prefix("khairan-mobile-tests-").tempdir().unwrap().keep();
        assert!(khairan_core::paths::use_app_folders(folder.join("data"), folder.join("work")), "a core was made before");
        assert_eq!(khairan_core::paths::db_path(), folder.join("data/khairan.db"));
        // The texts that the tests read are the French ones, whatever the language of the machine.
        khairan_core::settings::use_system_language("fr");
        folder
    })
}

pub(crate) fn core_on(db: impl FnOnce() -> Db, options: CoreOptions) -> Core {
    folder();
    Core::new(db(), options).unwrap()
}

/// Held by a test that turns the sync on: the key of this device is in the folder that all of them share.
pub(crate) fn syncs() -> MutexGuard<'static, ()> {
    static ONE: Mutex<()> = Mutex::new(());
    ONE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A phone's core, over nothing.
pub(crate) fn phone() -> Core {
    core_on(|| Db::open_in_memory().unwrap(), CoreOptions { device: DeviceKind::Phone, ..Default::default() })
}

#[test]
fn no_test_makes_a_core_over_the_real_folders() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    for file in std::fs::read_dir(src).unwrap().map(|f| f.unwrap().path()).filter(|f| !f.ends_with("testing.rs")) {
        let text = std::fs::read_to_string(&file).unwrap();
        let tests = text.split_once("#[cfg(test)]").map_or("", |(_, tests)| tests);
        assert!(!tests.contains("Core::new("), "{}: use `testing::phone`", file.display());
    }
}
