//! The photo of a note, taken by the camera of Android, an app of its own: it writes in a folder of ours, and wry gives the file
//! to the page. When the system closed Khairan meanwhile, for the memory the camera takes, nobody is left to receive it. The page
//! that is back in its note asks for it here.

use std::path::Path;
use std::time::SystemTime;

/// The last photo written in `folder` since `since`; `None` when nobody waits for one. Nothing stays there: a note has its own copy.
pub(crate) fn take(folder: &Path, since: Option<SystemTime>) -> Option<Vec<u8>> {
    let mut files: Vec<_> =
        std::fs::read_dir(folder).ok()?.flatten().filter_map(|f| Some((f.metadata().ok()?.modified().ok()?, f.path()))).collect();
    files.sort();
    let mut photo = None;
    for (written, file) in files {
        if since.is_some_and(|since| written >= since) {
            // Empty: made for a photo that the user did not take.
            photo = std::fs::read(&file).ok().filter(|bytes| !bytes.is_empty()).or(photo);
        }
        if let Err(e) = std::fs::remove_file(&file) {
            tracing::warn!("a photo is left over: {e}");
        }
    }
    photo
}

#[cfg(mobile)]
pub(crate) mod phone {
    use crate::commands::CallError;
    use std::time::{Duration, SystemTime};
    use tauri::ipc::Response;
    use tauri::{AppHandle, Manager};

    /// `since`: when the camera was opened, in milliseconds. A file may be dated to the second. No bytes: there is no photo.
    #[tauri::command]
    pub(crate) async fn photo_left(app: AppHandle, since: Option<u64>) -> Result<Response, CallError> {
        let folder = app.path().picture_dir().map_err(|e| e.to_string())?;
        let since = since.map(|ms| SystemTime::UNIX_EPOCH + Duration::from_secs(ms / 1000));
        let photo = tauri::async_runtime::spawn_blocking(move || super::take(&folder, since)).await.map_err(|e| e.to_string())?;
        Ok(Response::new(photo.unwrap_or_default()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::{File, read_dir, write};
    use std::time::Duration;

    const ASKED: u64 = 1_800_000_000;
    fn at(seconds: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(seconds)
    }
    /// A folder where each photo was last written at its hour.
    fn folder(photos: &[(&str, &[u8], u64)]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for (name, bytes, written) in photos {
            let path = dir.path().join(name);
            write(&path, bytes).unwrap();
            File::options().write(true).open(path).unwrap().set_modified(at(*written)).unwrap();
        }
        dir
    }
    fn left(dir: &tempfile::TempDir) -> usize {
        read_dir(dir.path()).unwrap().count()
    }

    #[test]
    fn the_photo_awaited_is_given_once_and_none_stays_there() {
        let dir = folder(&[("JPEG_1.jpg", b"received before", ASKED - 60), ("JPEG_2.jpg", b"awaited", ASKED + 9)]);
        assert_eq!(take(dir.path(), Some(at(ASKED))).as_deref(), Some(&b"awaited"[..]));
        assert_eq!(left(&dir), 0);
        assert_eq!(take(dir.path(), Some(at(ASKED))), None);
    }

    #[test]
    fn the_last_one_is_the_one_kept_in_the_camera() {
        let dir = folder(&[("JPEG_2.jpg", b"second try", ASKED + 40), ("JPEG_1.jpg", b"first try", ASKED + 9)]);
        assert_eq!(take(dir.path(), Some(at(ASKED))).as_deref(), Some(&b"second try"[..]));
    }

    #[test]
    fn a_photo_received_before_or_never_taken_is_not_the_one_awaited() {
        let dir = folder(&[("JPEG_1.jpg", b"received before", ASKED - 60), ("JPEG_2.jpg", b"", ASKED + 9)]);
        assert_eq!(take(dir.path(), Some(at(ASKED))), None);
        assert_eq!(left(&dir), 0);
    }

    #[test]
    fn when_nobody_waits_the_folder_is_only_emptied() {
        let dir = folder(&[("JPEG_1.jpg", b"received before", ASKED + 9)]);
        assert_eq!(take(dir.path(), None), None);
        assert_eq!(left(&dir), 0);
        assert_eq!(take(&dir.path().join("never made"), None), None);
    }
}
