//! Commandes Tauri : l'API de docs/contracts.md §5, branchée sur `khairan-core`.

mod device_sync;
mod extracts;
mod live;
mod meetings;
mod memos;
mod projects;
mod settings;
mod system;

// Globs: each command comes with the hidden macro that `generate_handler!` looks up next to it.
pub(crate) use device_sync::*;
pub(crate) use extracts::*;
pub(crate) use live::*;
pub(crate) use meetings::*;
pub(crate) use memos::*;
pub(crate) use projects::*;
pub(crate) use settings::*;
pub(crate) use system::*;

type R<T> = Result<T, String>;

/// Cœur de l'app, pour lire la langue des réglages au moment de traduire une erreur.
static CORE: std::sync::OnceLock<khairan_core::core::Core> = std::sync::OnceLock::new();

/// Branche la traduction des erreurs des commandes sur les réglages du cœur.
pub(crate) fn init(core: &khairan_core::core::Core) {
    let _ = CORE.set(core.clone());
}

/// Erreur rendue à l'interface, dans la langue des réglages.
fn e(err: impl std::fmt::Display) -> String {
    let s = format!("{err:#}");
    // Without what the message quotes: a refusal may name confidential content (#1154).
    tracing::warn!("commande en échec : {}", khairan_core::i18n_messages::for_log(&s));
    match CORE.get() {
        Some(core) => khairan_core::i18n_messages::localize(core.settings().lang(), &s),
        None => s,
    }
}

fn er(err: anyhow::Error) -> String {
    e(format!("{err:#}"))
}

/// Error of a command whose failures the interface tells apart: the message, as [`e`] gives it,
/// and a stable code (`khairan_core::api::ApiError::code`), never the text. Serialized
/// `{ "message": "…", "code": "password_required" | "memo_conflict" | "space_of_others" | null }`.
#[derive(Debug, serde::Serialize)]
pub(crate) struct CodedError {
    message: String,
    code: Option<&'static str>,
}

impl From<String> for CodedError {
    fn from(message: String) -> Self {
        Self { message, code: None }
    }
}

/// [`er`], with the code of a protected `.steno` file read without its password, of a note changed
/// since the revision a change was made on, or of the online space of other devices.
fn coded(err: anyhow::Error) -> CodedError {
    let code = if khairan_core::share::PasswordRequired::find(&err) {
        Some(khairan_core::share::PasswordRequired::CODE)
    } else if khairan_core::core::MemoConflict::find(&err) {
        Some(khairan_core::core::MemoConflict::CODE)
    } else if khairan_core::core::SpaceOfOthers::find(&err) {
        Some(khairan_core::core::SpaceOfOthers::CODE)
    } else {
        None
    };
    CodedError { message: er(err), code }
}

/// Error of a command called by a window that may not call it.
pub(crate) fn reserved_to_main_window() -> String {
    e("commande réservée à la fenêtre principale de Khairan")
}

/// Commands that change data, export, save or administer: reserved for the main window. Second
/// line of defence: `window_commands.rs` already refuses, before any command runs, every command
/// not listed for the menu bar panel or the island.
fn main_window_only(window: &tauri::WebviewWindow) -> R<()> {
    if window.label() == "main" { Ok(()) } else { Err(reserved_to_main_window()) }
}

/// The two writes the quick capture window makes too (#1179).
fn main_or_capture_window(window: &tauri::WebviewWindow) -> R<()> {
    if window.label() == crate::capture::LABEL { Ok(()) } else { main_window_only(window) }
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::sync::{Arc, Mutex};

    /// The log, in memory.
    #[derive(Clone, Default)]
    struct Log(Arc<Mutex<Vec<u8>>>);

    impl Write for Log {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn a_refused_command_logs_no_quoted_title_and_still_shows_it() {
        let log = Log::default();
        let writer = log.clone();
        let subscriber = tracing_subscriber::fmt().with_writer(move || writer.clone()).with_ansi(false).finish();
        let shown = tracing::subscriber::with_default(subscriber, || {
            super::e("cette note cite du contenu confidentiel : « Revue secrète », « Paie de Léa »")
        });
        // The interface still names what blocks the change.
        assert!(shown.contains("« Revue secrète »"), "{shown}");
        let written = String::from_utf8(log.0.lock().unwrap().clone()).unwrap();
        assert!(written.contains("commande en échec : cette note cite du contenu confidentiel : «…», «…»"), "{written}");
        assert!(!written.contains("Revue") && !written.contains("Paie"), "{written}");
    }
}
