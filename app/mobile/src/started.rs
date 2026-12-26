//! The start of the app. The page is there before the core, which may have an older database to bring up to
//! date: whoever asks for the core waits for it, however long that takes.

use khairan_core::core::{Core, DeviceKind};
use khairan_core::settings::Settings;
use khairan_core::{db, paths};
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
    /// Why `e` keeps the core closed, for the page: a sentence, without the folders of the app, where nobody can go. The log
    /// has the whole of it.
    pub fn of(e: &anyhow::Error) -> Self {
        let cause = e.root_cause().to_string().replace(&*paths::db_path().to_string_lossy(), "khairan.db");
        let why = if db::no_room(e) {
            NO_ROOM.into()
        } else if DeviceKind::Phone.says("en", &cause) == cause {
            format!("vos notes et vos réunions ne s'ouvrent pas ({cause})")
        } else {
            cause
        };
        Self { why, for_good: false }
    }

    fn said(&self, lang: &str) -> String {
        DeviceKind::Phone.says(lang, &self.why)
    }
}

/// Why, when there is no room left to open the database, or to bring it up to date.
pub(crate) const NO_ROOM: &str = "il n'y a plus de place dans ce téléphone : libérez-en, puis réessayez";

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
    use anyhow::Context as _;
    use khairan_core::db::Db;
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
    fn why_it_failed_is_a_sentence_in_the_language_of_the_page_and_names_no_folder() {
        let opened = |file: &str| {
            let file = crate::testing::folder().join(file);
            Failure::of(&Db::open_on(&file, DeviceKind::Phone).context("ouverture de la base de données").unwrap_err())
        };
        std::fs::create_dir_all(crate::testing::folder().join("a-folder.db")).unwrap();
        let closed = opened("a-folder.db");
        assert_eq!(closed.said("fr"), "vos notes et vos réunions ne s'ouvrent pas (Error code 14: unable to open database file)");
        assert_eq!(closed.said("en"), "your notes and meetings do not open (Error code 14: unable to open database file)");
        std::fs::write(crate::testing::folder().join("a-text.db"), "not a database, by any means".repeat(100)).unwrap();
        assert!(opened("a-text.db").said("en").starts_with("your notes and meetings do not open ("), "{:?}", opened("a-text.db"));

        let full = std::io::Error::from(std::io::ErrorKind::StorageFull);
        let full = Failure::of(&anyhow::Error::from(full).context("création des dossiers de données"));
        assert_eq!(full.said("en"), "there is no room left on this phone: free some up, then try again");

        // What the core says for a reader is said as it is.
        let path = paths::db_path();
        let newer = format!(
            "la base de données {} a été écrite par une version plus récente de Khairan (schéma 99, cette version connaît jusqu'au 66) : vos données sont intactes ; réinstallez la version plus récente pour les retrouver",
            path.display()
        );
        let newer = Failure::of(&anyhow::Error::msg(newer).context("ouverture de la base de données"));
        assert!(
            newer.said("en").starts_with("the database khairan.db was written by a newer version of Khairan ("),
            "{}",
            newer.said("en")
        );

        let cut_short = Failure { why: INTERRUPTED.into(), for_good: true };
        assert_eq!(cut_short.said("en"), "start interrupted: close Khairan, then open it again");
        assert_eq!(cut_short.said("fr"), INTERRUPTED);
    }
}
