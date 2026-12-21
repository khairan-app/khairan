//! Moving a file or a folder to the Trash (macOS: `NSFileManager`), where the user can put it
//! back. Used for Sténo 1.x's app (`trash_old_app`); never a deletion.

use std::path::Path;

/// Moves `path` to the user's Trash.
#[cfg(target_os = "macos")]
pub(crate) fn move_to_trash(path: &Path) -> anyhow::Result<()> {
    use objc2_foundation::{NSFileManager, NSString, NSURL};
    let Some(path) = path.to_str() else { anyhow::bail!("chemin illisible : {}", path.display()) };
    // Called off the main thread (an async command): a pool for what Foundation autoreleases.
    objc2::rc::autoreleasepool(|_| {
        let url = NSURL::fileURLWithPath(&NSString::from_str(path));
        NSFileManager::defaultManager()
            .trashItemAtURL_resultingItemURL_error(&url, None)
            .map_err(|e| anyhow::anyhow!("{}", e.localizedDescription()))
    })
}

/// Nothing is moved to the Trash outside macOS (Sténo 1.x's app only exists there).
#[cfg(not(target_os = "macos"))]
pub(crate) fn move_to_trash(path: &Path) -> anyhow::Result<()> {
    anyhow::bail!("corbeille non prise en charge ici : {}", path.display())
}
