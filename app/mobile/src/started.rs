//! The start of the app. The page is there before the core, which may have an older database to bring up to
//! date: whoever asks for the core waits for it, however long that takes.

use khairan_core::core::Core;
use tokio::sync::watch;

/// The core once it is open, or why it could not be.
#[derive(Debug, Clone)]
pub struct Started(watch::Sender<Option<Result<Core, String>>>);

impl Default for Started {
    fn default() -> Self {
        Started(watch::Sender::new(None))
    }
}

impl Started {
    /// The start is over. Everybody who waits goes on.
    pub fn over(&self, opened: Result<Core, String>) {
        self.0.send_replace(Some(opened));
    }

    /// # Errors
    ///
    /// Why the core could not open.
    pub async fn core(&self) -> Result<Core, String> {
        let mut seen = self.0.subscribe();
        let over = seen.wait_for(Option::is_some).await.map_err(|e| e.to_string())?;
        over.clone().unwrap_or_else(|| Err("not started".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use khairan_core::core::{CoreOptions, DeviceKind};
    use std::time::Duration;

    #[tokio::test]
    async fn whoever_asks_during_the_start_waits_for_its_end() {
        let started = Started::default();
        let early = tokio::spawn({
            let started = started.clone();
            async move { started.core().await }
        });
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(!early.is_finished());
        let db = khairan_core::db::Db::open_in_memory().unwrap();
        started.over(Ok(Core::new(db, CoreOptions { device: DeviceKind::Phone, ..Default::default() }).unwrap()));
        early.await.unwrap().unwrap();
        started.core().await.unwrap();

        let failed = Started::default();
        failed.over(Err("no room left".into()));
        assert_eq!(failed.core().await.unwrap_err(), "no room left");
    }
}
