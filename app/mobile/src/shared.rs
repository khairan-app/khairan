//! What another app shared with Khairan (#1459). The system's side (`ShareFolder.swift` in the iPhone's extension,
//! `Shares.kt` on Android) leaves each share in a folder of its own, written under a name in `.part` and renamed once
//! whole. Here each whole one becomes a note (`khairan_core::core::Share`), or goes to « Importer des notes » when it
//! holds files of notes only, and its folder is deleted.

use crate::intake::Intake;
use khairan_core::core::{Core, DeviceKind};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// A share still being written after this long was cut short.
const UNFINISHED: Duration = Duration::from_secs(24 * 3600);
const UNREADABLE: &str = "ce qui a été partagé ne peut pas être lu";

/// What the page is told of the shares taken.
#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub(crate) struct Taken {
    /// The notes made, in the order they were shared.
    pub(crate) notes: Vec<i64>,
    /// The one to show (Android).
    pub(crate) show: Option<i64>,
    /// « Importer des notes » has files to show.
    pub(crate) import: bool,
    /// What was not kept, in the language of the app.
    pub(crate) failed: Vec<String>,
}

/// Takes every whole share of `root`: a note each, or files given to the import. One caller at a time.
pub(crate) fn take(core: &Core, root: &Path, intake: &Intake, now: SystemTime) -> Taken {
    let mut taken = Taken::default();
    let mut folders: Vec<PathBuf> =
        std::fs::read_dir(root).map(|d| d.flatten().filter(|e| e.path().is_dir()).map(|e| e.path()).collect()).unwrap_or_default();
    // Their names start with the hour they were shared at.
    folders.sort();
    let lang = core.settings().lang();
    let said = |why: &str| DeviceKind::Phone.says(lang, why);
    let (mut files, mut imports, mut left_out) = (Vec::new(), Vec::new(), Vec::new());
    for folder in folders {
        match folder.extension().and_then(|e| e.to_str()) {
            Some("part") => {
                let age = folder.metadata().and_then(|m| m.modified()).ok().and_then(|at| now.duration_since(at).ok());
                if age.is_some_and(|age| age > UNFINISHED) {
                    delete(&folder);
                }
                continue;
            }
            Some("done") => {
                delete(&folder);
                continue;
            }
            _ => {}
        }
        // Given to the import already, which deletes it.
        if intake.holds(&folder) {
            continue;
        }
        let mut share = match core.read_share(&folder) {
            Ok(share) => share,
            Err(e) => {
                tracing::warn!("a share cannot be read: {e:#}");
                taken.failed.push(said(UNREADABLE));
                done(&folder);
                continue;
            }
        };
        if share.is_for_import() {
            left_out.extend(share.refused.iter().map(|f| said(&f.why)));
            files.append(&mut share.files);
            imports.push(folder);
            continue;
        }
        match core.take_share(&folder, &mut share) {
            Ok(note) => {
                taken.failed.extend(share.refused.iter().map(|f| said(&f.why)));
                if let Some(id) = note {
                    taken.notes.push(id);
                    if share.show {
                        taken.show = Some(id);
                    }
                }
                done(&folder);
            }
            // Kept for another turn.
            Err(e) => {
                tracing::warn!("a share is not a note yet: {e:#}");
                taken.failed.push(if khairan_core::db::no_room(&e) { said(crate::started::NO_ROOM) } else { said(&format!("{e:#}")) });
            }
        }
    }
    // Refused while an import is going on: the page looks again after it.
    if !files.is_empty() && intake.give(files, imports) {
        taken.import = true;
        taken.failed.append(&mut left_out);
    }
    taken
}

/// Renamed first: a deletion cut short leaves nothing that looks whole.
fn done(folder: &Path) {
    let aside = folder.with_extension("done");
    delete(if std::fs::rename(folder, &aside).is_ok() { &aside } else { folder });
}

fn delete(folder: &Path) {
    if let Err(e) = std::fs::remove_dir_all(folder)
        && e.kind() != std::io::ErrorKind::NotFound
    {
        tracing::warn!("a share is left over: {e}");
    }
}

#[cfg(mobile)]
pub(crate) mod phone {
    use super::Taken;
    use crate::commands::CallError;
    use crate::intake::Intake;
    use crate::started::Started;
    use khairan_phone::PhoneExt;
    use std::sync::Arc;
    use std::time::SystemTime;
    use tauri::{AppHandle, Emitter, Manager, State};

    /// Sent to the page when something was shared: it may not be there yet, and asks when it is.
    const SHARED: &str = "phone://shared";

    /// One taking at a time: two would make two notes of one folder.
    #[derive(Default)]
    pub(crate) struct Taking(Arc<tokio::sync::Mutex<()>>);

    /// Takes what waits, unless the phone is locked: notes are made, the files of notes go to the import.
    #[tauri::command]
    pub(crate) async fn take_shared(app: AppHandle, intake: State<'_, Arc<Intake>>, taking: State<'_, Taking>) -> Result<Taken, CallError> {
        let core = app.state::<Started>().core().await?;
        let folder = app.phone().shared_folder().await.map_err(|e| e.to_string())?;
        if folder.locked || folder.path.as_os_str().is_empty() {
            return Ok(Taken::default());
        }
        let one = Arc::clone(&taking.0).lock_owned().await;
        let intake = Arc::clone(&intake);
        let taken = tauri::async_runtime::spawn_blocking(move || {
            let _one = one;
            super::take(&core, &folder.path, &intake, SystemTime::now())
        })
        .await
        .map_err(|e| e.to_string())?;
        Ok(taken)
    }

    pub(crate) fn follow(app: &AppHandle) {
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            let to = app.clone();
            let tell = move || {
                let _ = to.emit(SHARED, ());
            };
            if let Err(e) = app.phone().watch_shared(tell).await {
                tracing::error!("what is shared with the app is only taken when it opens: {e}");
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::intake::Intake;
    use std::path::{Path, PathBuf};
    use std::time::{Duration, SystemTime};

    fn share(root: &Path, name: &str, json: serde_json::Value, files: &[&str]) -> PathBuf {
        let folder = root.join(name);
        let mut items = Vec::new();
        for (number, file) in files.iter().enumerate() {
            std::fs::create_dir_all(folder.join(number.to_string())).unwrap();
            std::fs::write(folder.join(number.to_string()).join(file), format!("# {file}\n\ncontenu")).unwrap();
            items.push(serde_json::json!({ "name": file, "file": format!("{number}/{file}") }));
        }
        std::fs::create_dir_all(&folder).unwrap();
        let mut whole = json;
        whole["items"] = items.into();
        std::fs::write(folder.join("share.json"), whole.to_string()).unwrap();
        folder
    }

    struct Phone {
        core: Core,
        intake: Intake,
        root: PathBuf,
        _dir: tempfile::TempDir,
    }

    fn phone() -> Phone {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("shares");
        std::fs::create_dir_all(&root).unwrap();
        Phone { core: crate::testing::phone(), intake: Intake::at(dir.path().join("import")), root, _dir: dir }
    }

    impl Phone {
        fn take(&self) -> Taken {
            take(&self.core, &self.root, &self.intake, SystemTime::now())
        }

        fn notes(&self) -> usize {
            self.core.list_memo_summaries(&Default::default()).unwrap().memos.len()
        }

        fn left(&self) -> usize {
            std::fs::read_dir(&self.root).unwrap().count()
        }
    }

    #[test]
    fn what_waits_is_taken_once_in_its_order_and_its_folder_goes() {
        let phone = phone();
        share(&phone.root, "2-b", serde_json::json!({ "text": "Seconde", "show": true }), &[]);
        share(&phone.root, "1-a", serde_json::json!({ "text": "Première", "show": true }), &[]);
        let taken = phone.take();
        let bodies: Vec<String> = taken.notes.iter().map(|&id| phone.core.memo(id).unwrap().body).collect();
        assert_eq!(bodies, ["Première", "Seconde"]);
        assert_eq!(taken.show, Some(taken.notes[1]), "the last one is shown");
        assert_eq!((taken.import, taken.failed.len(), phone.left()), (false, 0, 0));
        assert_eq!(phone.take(), Taken::default());
        assert_eq!(phone.notes(), 2);
    }

    #[test]
    fn a_note_from_an_iphone_is_not_shown() {
        let phone = phone();
        share(&phone.root, "1-a", serde_json::json!({ "text": "Discrète" }), &[]);
        let taken = phone.take();
        assert_eq!((taken.notes.len(), taken.show), (1, None));
    }

    #[test]
    fn ended_between_the_note_and_the_deletion_it_is_not_made_again() {
        let phone = phone();
        let folder = share(&phone.root, "1-a", serde_json::json!({ "text": "Une fois" }), &["a.pdf"]);
        let mut read = phone.core.read_share(&folder).unwrap();
        phone.core.take_share(&folder, &mut read).unwrap();
        // Here the app ends, the folder still there.
        let taken = phone.take();
        assert_eq!((phone.notes(), taken.notes.len(), phone.left()), (1, 1, 0));
    }

    #[test]
    fn a_half_written_share_waits_a_day_then_goes() {
        let phone = phone();
        share(&phone.root, "1-a.part", serde_json::json!({ "text": "À moitié" }), &[]);
        assert_eq!((phone.take(), phone.left()), (Taken::default(), 1));
        let tomorrow = SystemTime::now() + Duration::from_secs(25 * 3600);
        take(&phone.core, &phone.root, &phone.intake, tomorrow);
        assert_eq!((phone.notes(), phone.left()), (0, 0));
    }

    #[test]
    fn what_is_left_of_a_share_already_taken_goes() {
        let phone = phone();
        share(&phone.root, "1-a.done", serde_json::json!({ "text": "Déjà" }), &[]);
        phone.take();
        assert_eq!((phone.notes(), phone.left()), (0, 0));
    }

    #[test]
    fn what_cannot_be_read_is_said_once() {
        let phone = phone();
        std::fs::create_dir_all(phone.root.join("1-a")).unwrap();
        std::fs::write(phone.root.join("1-a/share.json"), "{").unwrap();
        share(&phone.root, "2-b", serde_json::json!({ "text": "Gardé" }), &[]);
        let taken = phone.take();
        assert_eq!(taken.failed, ["ce qui a été partagé ne peut pas être lu"]);
        assert_eq!((phone.notes(), phone.left()), (1, 0));
    }

    #[test]
    fn files_of_notes_go_to_the_import_and_wait_until_it_ends() {
        let phone = phone();
        share(&phone.root, "1-a", serde_json::json!({}), &["un.md"]);
        share(&phone.root, "2-b", serde_json::json!({}), &["deux.txt"]);
        let taken = phone.take();
        assert!(taken.import && taken.notes.is_empty());
        assert_eq!((phone.notes(), phone.left()), (0, 2));
        assert_eq!(phone.intake.preview(&phone.core).unwrap().new_count, 2);
        // Asked again, as when the app comes back to the front: not given twice.
        assert_eq!(phone.take(), Taken::default());
        assert_eq!(phone.intake.paths().len(), 2);
        let done = phone.intake.run(&phone.core, &Default::default(), |_| {}).unwrap().unwrap();
        assert_eq!((done.created.len(), phone.left()), (2, 0));
    }

    #[test]
    fn files_shared_one_after_the_other_are_all_imported() {
        let phone = phone();
        // Chosen in the page, then left for a share: they are not mixed with it.
        phone.intake.begin().unwrap();
        phone.intake.add("choisi.md", 0).unwrap();
        share(&phone.root, "1-a", serde_json::json!({}), &["un.md"]);
        assert!(phone.take().import);
        // The preview is open, and the user goes back to share another one.
        share(&phone.root, "2-b", serde_json::json!({}), &["deux.txt"]);
        assert!(phone.take().import);
        assert_eq!(phone.left(), 2, "the first one is not lost");
        let names: Vec<_> = phone.intake.paths().iter().map(|p| p.file_name().unwrap().to_owned()).collect();
        assert_eq!(names, ["un.md", "deux.txt"]);
        let done = phone.intake.run(&phone.core, &Default::default(), |_| {}).unwrap().unwrap();
        assert_eq!((done.created.len(), phone.left()), (2, 0));
    }

    #[test]
    fn what_is_shared_during_an_import_waits_for_its_end() {
        let phone = phone();
        share(&phone.root, "1-a", serde_json::json!({}), &["un.md"]);
        phone.take();
        phone
            .intake
            .run(&phone.core, &Default::default(), |_| {
                share(&phone.root, "2-b", serde_json::json!({ "more": 3 }), &["deux.txt"]);
                assert_eq!(phone.take(), Taken::default(), "nothing is said of it yet");
            })
            .unwrap();
        assert_eq!((phone.notes(), phone.left()), (1, 1));
        let taken = phone.take();
        assert_eq!((taken.import, taken.failed.len()), (true, 1));
    }

    #[test]
    fn what_it_says_is_in_the_language_of_the_app() {
        for why in [UNREADABLE, crate::started::NO_ROOM] {
            assert_ne!(DeviceKind::Phone.says("en", why), why);
        }
    }

    #[test]
    fn an_import_given_up_forgets_what_was_shared_and_one_cut_short_by_the_app_does_not() {
        let phone = phone();
        share(&phone.root, "1-a", serde_json::json!({}), &["un.md"]);
        phone.take();
        // The app ends, then starts: the preview comes again.
        let again = Intake::at(phone.root.with_file_name("import"));
        again.discard();
        assert!(take(&phone.core, &phone.root, &again, SystemTime::now()).import);
        again.discard();
        assert_eq!(phone.left(), 0);
    }
}
