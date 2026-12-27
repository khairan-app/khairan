//! « Importer des notes » (#1531): the files the page was given come in slices into a temporary folder
//! of the app's own, and the core imports them from there. The page never names a path.

use base64::Engine;
use khairan_core::core::Core;
use khairan_core::i18n_messages::localize;
use khairan_core::memo_import::{MemoImportOutcome, MemoImportPreview, MemoImportRequest};
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, SystemTime};

/// Bytes all the chosen files may take on the disk.
const MOST: u64 = 1024 * 1024 * 1024;
/// Bytes of a file's name that are kept.
const NAME_BYTES: usize = 200;

/// The files being imported: at most one import at a time.
#[derive(Default)]
pub(crate) struct Intake {
    /// `None`: in the app's work folder ([`khairan_core::paths::import_dir`]), which is known once the core
    /// is open.
    folder: Option<PathBuf>,
    files: Mutex<Vec<Given>>,
    /// Bytes written for them.
    held: AtomicU64,
    cancel: AtomicBool,
    running: AtomicBool,
    /// The folders of the shares whose files are being imported (`shared.rs`): deleted with them.
    shares: Mutex<Vec<PathBuf>>,
}

struct Given {
    path: PathBuf,
    /// When the file was last changed, as the system told the page.
    modified: Option<SystemTime>,
}

/// The last part of `name`, without what a file system refuses, its extension kept when it is cut.
fn safe(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let clean: String = last.chars().filter(|c| !c.is_control()).collect();
    if clean.is_empty() || clean == "." || clean == ".." {
        return "note.txt".into();
    }
    if clean.len() <= NAME_BYTES {
        return clean;
    }
    let (stem, ext) =
        clean.rsplit_once('.').filter(|(_, e)| e.len() < 10).map_or((clean.as_str(), String::new()), |(s, e)| (s, format!(".{e}")));
    let mut end = stem.len().min(NAME_BYTES - ext.len());
    while !stem.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}{ext}", &stem[..end])
}

impl Intake {
    #[cfg(test)]
    pub(crate) fn at(folder: PathBuf) -> Self {
        Self { folder: Some(folder), ..Default::default() }
    }

    fn folder(&self) -> PathBuf {
        self.folder.clone().unwrap_or_else(khairan_core::paths::import_dir)
    }

    /// Forgets the files of before, and makes room for others.
    pub(crate) fn begin(&self) -> Result<(), String> {
        if self.running.load(Ordering::SeqCst) {
            return Err("un import est déjà en cours".into());
        }
        self.discard();
        std::fs::create_dir_all(self.folder()).map_err(|e| self.failed(e))
    }

    /// A file of this name, empty, to be filled by [`Intake::slice`]. Returns its number.
    pub(crate) fn add(&self, name: &str, modified_ms: u64) -> Result<usize, String> {
        let mut files = self.files();
        let number = files.len();
        // A folder of its own: two files of the same name keep it.
        let folder = self.folder().join(number.to_string());
        let path = folder.join(safe(name));
        if let Err(e) = std::fs::create_dir_all(&folder).and_then(|()| std::fs::File::create(&path).map(|_| ())) {
            drop(files);
            return Err(self.failed(e));
        }
        let modified = (modified_ms > 0).then(|| SystemTime::UNIX_EPOCH.checked_add(Duration::from_millis(modified_ms))).flatten();
        files.push(Given { path, modified });
        Ok(number)
    }

    /// The files of shares, imported from where they are instead of files of the page, with those of the shares it holds
    /// already: shared one after the other, all of them wait. `false`: an import is going on.
    pub(crate) fn give(&self, paths: Vec<PathBuf>, shares: Vec<PathBuf>) -> bool {
        if self.running.load(Ordering::SeqCst) {
            return false;
        }
        let mut held = std::mem::take(&mut *self.shares());
        let mut files = std::mem::take(&mut *self.files());
        files.retain(|f| held.iter().any(|share| f.path.starts_with(share)));
        self.discard();
        files.extend(paths.into_iter().map(|path| Given { path, modified: None }));
        held.extend(shares);
        *self.files() = files;
        *self.shares() = held;
        true
    }

    /// Whether the files of the share in `folder` are the ones being imported.
    pub(crate) fn holds(&self, folder: &std::path::Path) -> bool {
        self.shares().iter().any(|held| held == folder)
    }

    fn shares(&self) -> MutexGuard<'_, Vec<PathBuf>> {
        self.shares.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Writes the next slice (base64) of the file `number`.
    pub(crate) fn slice(&self, number: usize, data: &str) -> Result<(), String> {
        let files = self.files();
        let given = files.get(number).ok_or("fichier inconnu")?;
        let bytes = base64::engine::general_purpose::STANDARD.decode(data).map_err(|_bad| "contenu de fichier invalide")?;
        let size = bytes.len() as u64;
        if self.held() + size > MOST {
            return Err("trop de fichiers à la fois : importez-les en plusieurs fois".into());
        }
        let written = std::fs::File::options().append(true).open(&given.path).and_then(|mut file| file.write_all(&bytes));
        match written {
            Ok(()) => {
                self.held.fetch_add(size, Ordering::SeqCst);
                Ok(())
            }
            Err(e) => {
                drop(files);
                Err(self.failed(e))
            }
        }
    }

    fn held(&self) -> u64 {
        self.held.load(Ordering::SeqCst)
    }

    /// Why a file could not be written. On a full phone, the files given are what fills it: they go.
    fn failed(&self, e: std::io::Error) -> String {
        if e.kind() != std::io::ErrorKind::StorageFull {
            return e.to_string();
        }
        self.discard();
        crate::started::NO_ROOM.into()
    }

    /// The files given, their dates set now that they are whole.
    pub(crate) fn paths(&self) -> Vec<PathBuf> {
        self.files()
            .iter()
            .map(|f| {
                if let Some(when) = f.modified
                    && let Err(e) = std::fs::File::options().write(true).open(&f.path).and_then(|file| file.set_modified(when))
                {
                    tracing::warn!("an imported file keeps today's date: {e}");
                }
                f.path.clone()
            })
            .collect()
    }

    pub(crate) fn preview(&self, core: &Core) -> Result<MemoImportPreview, String> {
        core.inspect_memo_files(&self.paths()).map_err(|e| localize(core.settings().lang(), &format!("{e:#}")))
    }

    /// Imports the files given, then deletes them. `None`: one is already going on.
    pub(crate) fn run(
        &self,
        core: &Core,
        to: &MemoImportRequest,
        mut progress: impl FnMut(usize),
    ) -> Result<Option<MemoImportOutcome>, String> {
        if self.running.swap(true, Ordering::SeqCst) {
            return Ok(None);
        }
        self.cancel.store(false, Ordering::SeqCst);
        let done = core.import_memo_files(&self.paths(), to, &mut progress, &self.cancel);
        self.running.store(false, Ordering::SeqCst);
        let done = done.map_err(|e| localize(core.settings().lang(), &format!("{e:#}")))?;
        self.discard();
        Ok(Some(done))
    }

    /// Stops the import going on before its next note.
    pub(crate) fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }

    /// Deletes the files given. Nothing while they are being imported.
    pub(crate) fn discard(&self) {
        if self.running.load(Ordering::SeqCst) {
            return;
        }
        // Held while the folder goes: nothing is added to it meanwhile.
        let mut files = self.files();
        files.clear();
        self.held.store(0, Ordering::SeqCst);
        for share in self.shares().drain(..) {
            if let Err(e) = std::fs::remove_dir_all(share)
                && e.kind() != std::io::ErrorKind::NotFound
            {
                tracing::warn!("what was shared is left over: {e}");
            }
        }
        if let Err(e) = std::fs::remove_dir_all(self.folder())
            && e.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!("files given to import are left over: {e}");
        }
    }

    fn files(&self) -> MutexGuard<'_, Vec<Given>> {
        self.files.lock().unwrap_or_else(|e| e.into_inner())
    }
}

#[cfg(mobile)]
pub(crate) mod phone {
    use super::Intake;
    use crate::commands::CallError;
    use crate::started::Started;
    use khairan_core::core::Core;
    use khairan_core::i18n_messages::localize;
    use khairan_core::memo_import::{MemoImportOutcome, MemoImportPreview, MemoImportRequest};
    use std::sync::Arc;
    use tauri::{AppHandle, Emitter, Manager, State};

    /// Sent to the page while notes are imported.
    const PROGRESS: &str = "phone://import";

    async fn core(app: &AppHandle) -> Result<Core, CallError> {
        app.state::<Started>().core().await.map_err(CallError::from)
    }

    /// Runs `what` off the async threads: files are long to write and to read.
    async fn aside<T: Send + 'static>(what: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, CallError> {
        tauri::async_runtime::spawn_blocking(what).await.map_err(|e| e.to_string())?.map_err(CallError::from)
    }

    /// Runs `what` on the files given, a refusal said in the language of the app.
    async fn on_files<T: Send + 'static>(
        app: &AppHandle,
        intake: &Arc<Intake>,
        what: impl FnOnce(&Intake) -> Result<T, String> + Send + 'static,
    ) -> Result<T, CallError> {
        // The folder is known once the core is open.
        let lang = core(app).await?.settings().lang();
        let intake = Arc::clone(intake);
        aside(move || what(&intake).map_err(|e| localize(lang, &e))).await
    }

    #[tauri::command]
    pub(crate) async fn import_begin(app: AppHandle, intake: State<'_, Arc<Intake>>) -> Result<(), CallError> {
        on_files(&app, &intake, Intake::begin).await
    }

    #[tauri::command]
    pub(crate) async fn import_add(
        app: AppHandle,
        intake: State<'_, Arc<Intake>>,
        name: String,
        modified: u64,
    ) -> Result<usize, CallError> {
        on_files(&app, &intake, move |intake| intake.add(&name, modified)).await
    }

    #[tauri::command]
    pub(crate) async fn import_slice(app: AppHandle, intake: State<'_, Arc<Intake>>, file: usize, data: String) -> Result<(), CallError> {
        on_files(&app, &intake, move |intake| intake.slice(file, &data)).await
    }

    #[tauri::command]
    pub(crate) async fn import_preview(app: AppHandle, intake: State<'_, Arc<Intake>>) -> Result<MemoImportPreview, CallError> {
        let core = core(&app).await?;
        let intake = Arc::clone(&intake);
        aside(move || intake.preview(&core)).await
    }

    /// `None`: one is already going on.
    #[tauri::command]
    pub(crate) async fn import_run(
        app: AppHandle,
        intake: State<'_, Arc<Intake>>,
        project_id: Option<i64>,
        folder_id: Option<i64>,
        confidential: bool,
    ) -> Result<Option<MemoImportOutcome>, CallError> {
        let core = core(&app).await?;
        let intake = Arc::clone(&intake);
        let to = MemoImportRequest { project_id, folder_id, confidential, ..Default::default() };
        let told = app.clone();
        aside(move || {
            let mut last = std::time::Instant::now();
            intake.run(&core, &to, |done| {
                // A few times a second is all the page shows.
                if last.elapsed().as_millis() >= 200 {
                    last = std::time::Instant::now();
                    let _ = told.emit(PROGRESS, done);
                }
            })
        })
        .await
    }

    #[tauri::command]
    pub(crate) fn import_cancel(intake: State<'_, Arc<Intake>>) {
        intake.cancel();
    }

    /// Off the main thread: up to a gigabyte, or thousands of files.
    #[tauri::command]
    pub(crate) async fn import_discard(intake: State<'_, Arc<Intake>>) -> Result<(), CallError> {
        let intake = Arc::clone(&intake);
        aside(move || {
            intake.discard();
            Ok(())
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine;
    use khairan_core::memo_import::MemoImportRequest;

    fn b64(bytes: &[u8]) -> String {
        base64::engine::general_purpose::STANDARD.encode(bytes)
    }

    /// A folder of this test's own: the core's cache folder is per thread.
    fn intake() -> (Intake, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        (Intake::at(dir.path().join("import")), dir)
    }

    fn give(intake: &Intake, name: &str, slices: &[&[u8]]) {
        let file = intake.add(name, 0).unwrap();
        for slice in slices {
            intake.slice(file, &b64(slice)).unwrap();
        }
    }

    #[test]
    fn files_come_in_slices_and_two_of_the_same_name_both_count() {
        let (core, (intake, dir)) = (crate::testing::phone(), intake());
        intake.begin().unwrap();
        give(&intake, "liste.txt", &[b"Pom", b"mes"]);
        give(&intake, "liste.txt", &[b"Poires"]);
        assert_eq!(intake.preview(&core).unwrap().new_count, 2);
        let done = intake.run(&core, &MemoImportRequest::default(), |_| {}).unwrap().unwrap();
        assert_eq!(done.created.len(), 2);
        let mut bodies: Vec<String> = done.created.iter().map(|&id| core.memo(id).unwrap().body).collect();
        bodies.sort();
        assert_eq!(bodies, ["Poires", "Pommes"]);
        assert!(!dir.path().join("import").exists(), "nothing is left once imported");
    }

    #[test]
    fn a_name_never_leaves_the_folder() {
        let (intake, dir) = intake();
        intake.begin().unwrap();
        for name in ["../../dehors.txt", "/etc/dehors.txt", "..\\..\\dehors.txt", "..", "", ".", "a\0b.txt"] {
            give(&intake, name, &[b"x"]);
        }
        let inside = dir.path().join("import").canonicalize().unwrap();
        for path in intake.paths() {
            assert!(path.canonicalize().unwrap().starts_with(&inside), "{path:?}");
        }
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
        let long = "é".repeat(400) + ".txt";
        give(&intake, &long, &[b"x"]);
        assert!(intake.paths().last().unwrap().to_string_lossy().ends_with(".txt"));
    }

    #[test]
    fn a_slice_for_no_file_or_that_is_not_base64_is_refused() {
        let (intake, _dir) = intake();
        intake.begin().unwrap();
        assert!(intake.slice(0, &b64(b"x")).is_err());
        let file = intake.add("a.txt", 0).unwrap();
        assert!(intake.slice(file, "%%%").is_err());
    }

    #[test]
    fn the_date_of_the_file_is_the_note_s() {
        let (core, (intake, _dir)) = (crate::testing::phone(), intake());
        intake.begin().unwrap();
        let file = intake.add("vieux.txt", 1_600_000_000_000).unwrap();
        intake.slice(file, &b64(b"Ancien")).unwrap();
        intake.preview(&core).unwrap();
        let done = intake.run(&core, &MemoImportRequest::default(), |_| {}).unwrap().unwrap();
        assert!(core.memo(done.created[0]).unwrap().updated_at.starts_with("2020-09-"));
    }

    #[test]
    fn stopped_what_is_in_stays_and_the_files_go() {
        let (core, (intake, dir)) = (crate::testing::phone(), intake());
        intake.begin().unwrap();
        for i in 0..3 {
            give(&intake, &format!("{i}.txt"), &[format!("Note {i}").as_bytes()]);
        }
        let done = intake.run(&core, &MemoImportRequest::default(), |_| intake.cancel()).unwrap().unwrap();
        assert_eq!(done.created.len(), 1);
        assert!(!dir.path().join("import").exists());
    }

    #[test]
    fn what_is_held_is_counted_as_it_comes_and_from_nothing_after() {
        let (intake, _dir) = intake();
        intake.begin().unwrap();
        give(&intake, "a.txt", &[b"abc", b"de"]);
        give(&intake, "b.txt", &[b"f"]);
        assert_eq!(intake.held(), 6);
        intake.begin().unwrap();
        assert_eq!(intake.held(), 0);
        give(&intake, "a.txt", &[b"ab"]);
        intake.discard();
        assert_eq!(intake.held(), 0);
    }

    #[test]
    fn a_full_phone_is_said_in_plain_words_and_the_files_given_go() {
        let (intake, dir) = intake();
        intake.begin().unwrap();
        give(&intake, "a.txt", &[b"abc"]);
        let why = intake.failed(std::io::ErrorKind::StorageFull.into());
        assert_eq!(why, crate::started::NO_ROOM);
        assert!(!dir.path().join("import").exists() && intake.paths().is_empty());
    }

    #[test]
    fn given_up_or_begun_again_or_found_at_the_next_start_nothing_is_left() {
        let (intake, dir) = intake();
        let folder = dir.path().join("import");
        intake.begin().unwrap();
        give(&intake, "a.txt", &[b"x"]);
        intake.begin().unwrap();
        assert!(intake.paths().is_empty() && std::fs::read_dir(&folder).unwrap().count() == 0);
        give(&intake, "a.txt", &[b"x"]);
        intake.discard();
        assert!(!folder.exists() && intake.paths().is_empty());
        std::fs::create_dir_all(folder.join("0")).unwrap();
        Intake::at(folder.clone()).discard();
        assert!(!folder.exists());
    }
}
