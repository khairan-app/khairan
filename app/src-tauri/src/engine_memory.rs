//! What WebView2 keeps of the pages, as a browser does, and that an app has no use for.
//!
//! It is the engine of Edge. In a folder of its own, it writes the address of each page shown, which holds the title of the meeting
//! or the words looked for, what the fields hold, to propose it again, the files saved as a PDF, and a report of each page that
//! crashes, with pieces of its memory. « Delete all data » knew nothing of it. What is typed is no longer written, and the reports
//! no longer leave the computer (`windows::as_made`). An app cannot turn off the rest: it is taken away each time the engine
//! starts again, and with all the data. What the pages keep by themselves (`localStorage`: the theme, a draft) goes with all the data
//! only: the engine writes each change at the end of a file, where a draft that its page has removed can still be read. It then
//! erases the whole, and the page puts the theme and the like back (`dataDeleted.ts`).

use khairan_core::events::CoreEvent;
use std::path::Path;
use std::time::Duration;
use tokio::sync::broadcast::error::TryRecvError;
use tokio::sync::{broadcast, mpsc};

/// Where WebView2 writes the reports of its crashes, in the folder that Tauri gives it.
const REPORTS: &str = "EBWebView/Crashpad/reports";

/// Takes away the reports of the crashes of the engine that keeps its files in `folder`, or says why one stays: the engine may still
/// be writing it.
fn remove_reports(folder: &Path) -> Result<(), String> {
    let stays = |e: std::io::Error| format!("the report of a crash stays there: {e}");
    let reports = match std::fs::read_dir(folder.join(REPORTS)) {
        Ok(reports) => reports,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(stays(e)),
    };
    let mut gone = Ok(());
    for report in reports {
        let removed = report.map(|file| file.path()).and_then(|path| match path.extension() {
            Some(kind) if kind == "dmp" => std::fs::remove_file(path),
            _ => Ok(()),
        });
        gone = gone.and(removed.map_err(stays));
    }
    gone
}

/// Whether the core has just deleted its data, from what it `said` meanwhile. Its answer does not tell: it is an error both when it
/// refused, and everything stays, the drafts too, and when a file of its own could not go.
pub(crate) fn data_is_gone(said: &mut broadcast::Receiver<CoreEvent>) -> bool {
    loop {
        match said.try_recv() {
            Ok(CoreEvent::DataDeleted) => return true,
            Ok(_) | Err(TryRecvError::Lagged(_)) => {}
            Err(TryRecvError::Empty | TryRecvError::Closed) => return false,
        }
    }
}

/// What the engine says once it has forgotten, or why it has not. Its window may have closed before it was asked.
async fn heard(mut said: mpsc::UnboundedReceiver<Result<(), String>>, limit: Duration) -> Result<(), String> {
    match tokio::time::timeout(limit, said.recv()).await {
        Ok(Some(answer)) => answer,
        Ok(None) => Err("its window has closed".into()),
        Err(_) => Err(format!("no answer after {} s", limit.as_secs_f32())),
    }
}

#[cfg(windows)]
pub(crate) use native::{forget_all, forget_at_start};

#[cfg(windows)]
mod native {
    use super::{heard, remove_reports};
    use std::future::Future;
    use std::time::Duration;
    use tauri::webview::PlatformWebview;
    use tauri::{Manager, WebviewWindow};
    use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};
    use webview2_com::ClearBrowsingDataCompletedHandler;
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_BROWSING_DATA_KINDS as Kinds, COREWEBVIEW2_BROWSING_DATA_KINDS_BROWSING_HISTORY as HISTORY,
        COREWEBVIEW2_BROWSING_DATA_KINDS_DOWNLOAD_HISTORY as DOWNLOADS, COREWEBVIEW2_BROWSING_DATA_KINDS_GENERAL_AUTOFILL as FIELDS,
        COREWEBVIEW2_BROWSING_DATA_KINDS_LOCAL_STORAGE as KEPT_BY_THE_PAGES, ICoreWebView2_13, ICoreWebView2Profile2,
    };
    use windows_core::Interface as _;

    /// It takes less than half a second.
    const LIMIT: Duration = Duration::from_secs(10);

    /// With all the data: everything goes. Done once the answer is there.
    pub(crate) fn forget_all(window: &WebviewWindow) -> impl Future<Output = Result<(), String>> + Send + use<> {
        forget(window, HISTORY | DOWNLOADS | FIELDS | KEPT_BY_THE_PAGES)
    }

    /// Takes `kinds` away, for every window: they share it.
    fn forget(window: &WebviewWindow, kinds: Kinds) -> impl Future<Output = Result<(), String>> + Send + use<> {
        let (tell, said) = unbounded_channel();
        let asked = window.with_webview(move |page| {
            if let Err(e) = clear(&page, kinds, tell.clone()) {
                let _ = tell.send(Err(e.to_string()));
            }
        });
        let asked = asked.map_err(|e| e.to_string());
        let reports = window.path().app_local_data_dir().map_err(|e| e.to_string()).and_then(|folder| remove_reports(&folder));
        async move {
            asked?;
            heard(said, LIMIT).await.and(reports)
        }
    }

    /// As the engine starts, what only a browser has a use for, without keeping anyone waiting: what stays is taken away the next time.
    pub(crate) fn forget_at_start(window: &WebviewWindow) {
        let forgotten = forget(window, HISTORY | DOWNLOADS | FIELDS);
        tauri::async_runtime::spawn(async move {
            if let Err(e) = forgotten.await {
                tracing::warn!("the engine of the pages still remembers them: {e}");
            }
        });
    }

    #[expect(unsafe_code, reason = "Tauri clears everything or nothing, and does not say when it is done")]
    fn clear(page: &PlatformWebview, kinds: Kinds, tell: UnboundedSender<Result<(), String>>) -> windows_core::Result<()> {
        let done = ClearBrowsingDataCompletedHandler::create(Box::new(move |done| {
            let _ = tell.send(done.map_err(|e| e.to_string()));
            Ok(())
        }));
        // SAFETY: Tauri runs `with_webview` on the thread that made the page, and `page` lives until it returns.
        let page = unsafe { page.controller().CoreWebView2() }?.cast::<ICoreWebView2_13>()?;
        // SAFETY: the same.
        let profile = unsafe { page.Profile() }?.cast::<ICoreWebView2Profile2>()?;
        // SAFETY: the same. WebView2 keeps a reference to `done`, which owns what it holds.
        unsafe { profile.ClearBrowsingData(kinds, &done) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_reports_of_its_crashes_are_taken_away_and_nothing_else() {
        let folder = std::env::temp_dir().join(format!("khairan-engine-{}", std::process::id()));
        let reports = folder.join(REPORTS);
        std::fs::create_dir_all(&reports).unwrap();
        let (report, settings) = (reports.join("3f2a77d0.dmp"), folder.join("EBWebView/Crashpad/settings.dat"));
        std::fs::write(&report, "what a page showed").unwrap();
        std::fs::write(&settings, "its own").unwrap();
        let (gone, left) = (remove_reports(&folder), (report.exists(), settings.exists()));
        // One that resists is told, and keeps none of the others.
        std::fs::create_dir(reports.join("0b81c4f2.dmp")).unwrap();
        std::fs::write(&report, "what a page showed").unwrap();
        let (resists, others) = (remove_reports(&folder), report.exists());
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!((gone, left), (Ok(()), (false, true)));
        assert!(resists.is_err());
        assert!(!others);
        // An engine that has never crashed.
        assert_eq!(remove_reports(&folder), Ok(()));
    }

    #[test]
    fn it_is_asked_once_the_data_is_gone_and_never_when_the_core_refused() {
        let (core, mut said) = broadcast::channel(4);
        assert!(!data_is_gone(&mut said));
        core.send(CoreEvent::MeetingsChanged).unwrap();
        assert!(!data_is_gone(&mut said));
        // More than is kept for who listens, then the deletion and what the core says after it.
        for _ in 0..9 {
            core.send(CoreEvent::MeetingsChanged).unwrap();
        }
        core.send(CoreEvent::DataDeleted).unwrap();
        core.send(CoreEvent::MeetingsChanged).unwrap();
        assert!(data_is_gone(&mut said));
    }

    #[test]
    fn whoever_asks_learns_whether_it_has_forgotten() {
        let limit = Duration::from_millis(50);
        let after = |answers: Vec<Result<(), String>>, listening: bool| {
            let (tell, said) = mpsc::unbounded_channel();
            for answer in answers {
                tell.send(answer).unwrap();
            }
            let tell = listening.then_some(tell);
            let heard = tauri::async_runtime::block_on(heard(said, limit));
            drop(tell);
            heard
        };
        assert_eq!(after(vec![Ok(())], true), Ok(()));
        assert_eq!(after(vec![Err("refused".into())], true), Err("refused".into()));
        // Its window closed before it was asked, then an engine that does not answer.
        assert!(after(vec![], false).is_err());
        assert!(after(vec![], true).is_err());
    }
}
