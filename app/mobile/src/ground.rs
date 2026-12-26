//! The images and files of the user's other devices: what the core asks of this phone before it takes them ([`Ground`]), and
//! what the pages want of them. The texts wait for nothing.

use khairan_core::core::Ground;
use khairan_phone::{PhoneExt, Unavailable};
use std::time::Duration;
use tauri::{AppHandle, Runtime};

/// The system answers at once. Longer than that, it is taken for one that says nothing.
const MOST: Duration = Duration::from_secs(2);

/// Blocks: the threads of the sync are its own.
fn answer<T>(asked: impl Future<Output = Result<T, Unavailable>>) -> Option<T> {
    let answered = tauri::async_runtime::block_on(async { tokio::time::timeout(MOST, asked).await });
    let why = match answered {
        Ok(Ok(said)) => return Some(said),
        Ok(Err(e)) => e.to_string(),
        Err(_late) => "no answer".into(),
    };
    tracing::warn!("this phone does not say where it is: {why}");
    None
}

/// A phone that does not say what its network costs is on one that does.
fn is_costly<R: Runtime>(app: &AppHandle<R>) -> bool {
    answer(app.phone().is_costly()).unwrap_or(true)
}

fn room<R: Runtime>(app: &AppHandle<R>) -> Option<u64> {
    answer(app.phone().room())?.free
}

#[cfg_attr(not(mobile), expect(dead_code, reason = "only a phone uses it"))]
pub(crate) fn ground<R: Runtime>(app: &AppHandle<R>) -> Ground {
    let (here, there) = (app.clone(), app.clone());
    Ground::new(move || is_costly(&here), move || room(&there))
}

#[cfg(mobile)]
pub(crate) mod phone {
    use crate::commands::{CallError, with_core};
    use khairan_core::model::DeviceSyncStatus;
    use tauri::AppHandle;

    /// The note `memo` is on the screen: its images come before all the rest, by any network. With `uid`, the file of that name in
    /// `list_awaited_files` was touched.
    #[tauri::command]
    pub(crate) async fn fetch_files(app: AppHandle, memo: i64, uid: Option<String>) -> Result<(), CallError> {
        with_core(&app, move |core| core.device_sync_fetch_files(memo, uid.as_deref())).await
    }

    /// « Images et fichiers en Wi-Fi seulement », off or on.
    #[tauri::command]
    pub(crate) async fn files_any_network(app: AppHandle, on: bool) -> Result<DeviceSyncStatus, CallError> {
        with_core(&app, move |core| core.device_sync_set_any_network(on)).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_that_does_not_come_is_not_waited_for() {
        assert_eq!(answer(async { Ok::<_, Unavailable>(12) }), Some(12));
        let start = std::time::Instant::now();
        assert_eq!(answer(std::future::pending::<Result<u64, Unavailable>>()), None);
        assert!(start.elapsed() < MOST * 3);
    }
}
