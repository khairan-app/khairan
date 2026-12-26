//! The start of the app. The page is there before the core, which may have an older database to bring up to
//! date: whoever asks for the core waits for it, however long that takes.

use khairan_core::core::{Core, DeviceKind};
use khairan_core::settings::Settings;
use tokio::sync::watch;

/// Why the core could not open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    /// As the core says it: in French.
    pub why: String,
    /// What had started may still be running: only the app closed, then opened, can try again.
    pub for_good: bool,
}

impl Failure {
    fn said(&self, lang: &str) -> String {
        DeviceKind::Phone.says(lang, &self.why)
    }
}

/// Why, when the start was cut short by an error nobody expected.
pub const INTERRUPTED: &str = "démarrage interrompu : fermez Khairan, puis rouvrez-le";

/// The core once it is open, or why it could not be.
#[derive(Debug, Clone)]
pub struct Started(watch::Sender<Option<Result<Core, Failure>>>);

impl Default for Started {
    fn default() -> Self {
        Started(watch::Sender::new(None))
    }
}

impl Started {
    /// The start is over. Everybody who waits goes on.
    pub fn over(&self, opened: Result<Core, Failure>) {
        self.0.send_replace(Some(opened));
    }

    /// After a failure, the start is to be done once more: whoever asks for the core waits for it again. `false`: it is
    /// open, it is being opened, or nothing here can open it.
    pub fn again(&self) -> bool {
        self.0.send_if_modified(|now| {
            let failed = matches!(now, Some(Err(f)) if !f.for_good);
            if failed {
                *now = None;
            }
            failed
        })
    }

    /// # Errors
    ///
    /// Why the core could not open, in the language of the page: the settings cannot be read then.
    pub async fn core(&self) -> Result<Core, String> {
        let mut seen = self.0.subscribe();
        let over = seen.wait_for(Option::is_some).await.map_err(|e| e.to_string())?;
        match over.as_ref() {
            Some(Ok(core)) => Ok(core.clone()),
            Some(Err(f)) => Err(f.said(Settings::default().lang())),
            None => Err("not started".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn failure(why: &str) -> Failure {
        Failure { why: why.into(), for_good: false }
    }

    #[tokio::test]
    async fn whoever_asks_during_the_start_waits_for_its_end() {
        let started = Started::default();
        let early = tokio::spawn({
            let started = started.clone();
            async move { started.core().await }
        });
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(!early.is_finished());
        started.over(Ok(crate::testing::phone()));
        early.await.unwrap().unwrap();
        started.core().await.unwrap();

        let failed = Started::default();
        failed.over(Err(failure("no room left")));
        assert_eq!(failed.core().await.unwrap_err(), "no room left");
    }

    #[tokio::test]
    async fn a_start_that_failed_is_done_again_and_only_that_one() {
        let started = Started::default();
        assert!(!started.again(), "it is being opened");
        started.over(Err(failure("no room left")));
        assert!(started.again());
        assert!(!started.again(), "once at a time");
        let waits = tokio::spawn({
            let started = started.clone();
            async move { started.core().await }
        });
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(!waits.is_finished(), "the failure is forgotten");
        started.over(Ok(crate::testing::phone()));
        waits.await.unwrap().unwrap();
        assert!(!started.again(), "it is open");

        started.over(Err(Failure { why: "stopped".into(), for_good: true }));
        assert!(!started.again(), "what had started may still run");
        assert_eq!(started.core().await.unwrap_err(), "stopped");
    }

    #[test]
    fn why_it_failed_is_said_in_the_language_of_the_page() {
        let disk = failure("ouverture de la base de données: disk I/O error");
        assert_eq!(disk.said("en"), "opening the database: disk I/O error");
        assert_eq!(disk.said("fr"), disk.why);
        let cut_short = Failure { why: INTERRUPTED.into(), for_good: true };
        assert_eq!(cut_short.said("en"), "start interrupted: close Khairan, then open it again");
        assert_eq!(cut_short.said("fr"), INTERRUPTED);
    }
}
