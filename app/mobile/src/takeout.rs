//! « Exporter mes notes » (#1457): the core writes the archives (`export/takeout.rs`), the phone shares
//! them or saves them.

use khairan_core::core::Core;
use khairan_core::i18n_messages::localize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};

/// The export of this phone: at most one is written at a time.
#[derive(Default)]
pub(crate) struct Export {
    cancel: AtomicBool,
    running: AtomicBool,
    files: Mutex<Vec<PathBuf>>,
}

/// What was written.
#[derive(Debug, serde::Serialize)]
pub(crate) struct Written {
    pub files: usize,
    pub notes: usize,
    pub meetings: usize,
}

impl Export {
    /// Writes the archives, `progress` told at each new hundredth. `None`: cancelled, or one is already
    /// being written.
    pub(crate) fn write(&self, core: &Core, confidential: bool, progress: impl Fn(usize, usize)) -> Result<Option<Written>, String> {
        if self.running.swap(true, Ordering::SeqCst) {
            return Ok(None);
        }
        self.cancel.store(false, Ordering::SeqCst);
        self.files().clear();
        let mut told = usize::MAX;
        let done = core.write_takeout(
            confidential,
            |done, total| {
                let hundredth = done * 100 / total.max(1);
                if hundredth != told {
                    told = hundredth;
                    progress(done, total);
                }
            },
            &self.cancel,
        );
        self.running.store(false, Ordering::SeqCst);
        let done = done.map_err(|e| localize(core.settings().lang(), &format!("{e:#}")))?;
        Ok(done.map(|out| {
            let written = Written { files: out.files.len(), notes: out.notes, meetings: out.meetings };
            *self.files() = out.files;
            written
        }))
    }

    /// Stops the one being written: nothing of it is left.
    pub(crate) fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }

    /// The archives of the last export.
    pub(crate) fn paths(&self) -> Vec<String> {
        self.files().iter().map(|p| p.to_string_lossy().into_owned()).collect()
    }

    fn files(&self) -> MutexGuard<'_, Vec<PathBuf>> {
        self.files.lock().unwrap_or_else(|e| e.into_inner())
    }
}

#[cfg(mobile)]
pub(crate) mod phone {
    use super::{Export, Written};
    use crate::commands::CallError;
    use crate::started::Started;
    use khairan_core::core::Core;
    use khairan_core::export::takeout::TakeoutCounts;
    use khairan_phone::PhoneExt;
    use std::sync::Arc;
    use tauri::{AppHandle, Emitter, Manager, State};

    /// Sent to the page while an export is written.
    const PROGRESS: &str = "phone://export";

    async fn core(app: &AppHandle) -> Result<Core, CallError> {
        app.state::<Started>().core().await.map_err(CallError::from)
    }

    #[tauri::command]
    pub(crate) async fn export_counts(app: AppHandle) -> Result<TakeoutCounts, CallError> {
        core(&app).await?.takeout_counts().map_err(|e| format!("{e:#}").into())
    }

    /// `None`: cancelled.
    #[tauri::command]
    pub(crate) async fn export_write(
        app: AppHandle,
        export: State<'_, Arc<Export>>,
        confidential: bool,
    ) -> Result<Option<Written>, CallError> {
        let core = core(&app).await?;
        let export = Arc::clone(&export);
        let to = app.clone();
        let written = tauri::async_runtime::spawn_blocking(move || {
            export.write(&core, confidential, |done, total| {
                let _ = to.emit(PROGRESS, serde_json::json!({ "done": done, "total": total }));
            })
        });
        written.await.map_err(|e| e.to_string())?.map_err(CallError::from)
    }

    #[tauri::command]
    pub(crate) fn export_cancel(export: State<'_, Arc<Export>>) {
        export.cancel();
    }

    /// The share sheet on the archives of the last export.
    #[tauri::command]
    pub(crate) async fn export_share(app: AppHandle, export: State<'_, Arc<Export>>) -> Result<(), CallError> {
        app.phone().share_files(&export.paths()).await.map_err(|e| e.to_string().into())
    }

    /// Android: the system asks where, once for each archive. `false`: the user changed their mind; the
    /// archives are kept for another try. Once all are saved, they are deleted.
    #[tauri::command]
    pub(crate) async fn export_save(app: AppHandle, export: State<'_, Arc<Export>>) -> Result<bool, CallError> {
        for path in export.paths() {
            if !app.phone().save_file(&path).await.map_err(|e| CallError::from(e.to_string()))? {
                return Ok(false);
            }
        }
        core(&app).await?.discard_takeouts();
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use khairan_core::core::MemoInput;

    #[test]
    fn the_phone_keeps_the_archives_of_the_last_export_and_none_of_a_cancelled_one() {
        let core = crate::testing::phone();
        for title in ["Plan du port", "Courses"] {
            core.create_memo(MemoInput { title: Some(title.into()), ..Default::default() }).unwrap();
        }
        let export = Export::default();
        let written = export.write(&core, false, |_, _| {}).unwrap().unwrap();
        assert_eq!((written.files, written.notes, written.meetings), (1, 2, 0));
        assert!(std::path::Path::new(&export.paths()[0]).exists());
        let cancel_at_one = |done, _| {
            if done == 1 {
                export.cancel();
            }
        };
        assert!(export.write(&core, false, cancel_at_one).unwrap().is_none());
        assert_eq!(export.paths(), Vec::<String>::new());
    }
}
