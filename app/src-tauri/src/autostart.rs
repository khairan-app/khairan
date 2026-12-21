//! Launch at login (#406): the system entry (`~/Library/LaunchAgents/Khairan.plist` on macOS,
//! `~/.config/autostart/Khairan.desktop` on Linux, the `Khairan` value of the `Run` registry key
//! on Windows) follows `profile.launch_at_login`, at start and whenever the settings are saved.
//!
//! The entry is named after the product name, which was `Steno` before the rename (#1194): an
//! entry left under that name is taken into account once and removed (see [`follow`]), so the app
//! does not start twice at login and unticking "At login" really stops it.

use khairan_core::core::Core;
use tauri::AppHandle;
use tauri_plugin_autostart::ManagerExt;

/// Product name of the 1.x versions, which named the entry they registered.
const LEGACY_NAME: &str = "Steno";

/// What to do with the system entry.
#[derive(Debug, PartialEq, Eq)]
enum Step {
    /// Write it, with the app's current path and arguments.
    Write,
    /// Remove it.
    Remove,
    /// Leave it as it is.
    Leave,
}

/// A launch-at-login entry: Khairan's own, or the one registered under the former name.
trait Entry {
    /// Whether it exists, `None` (logged) when the system could not say.
    fn registered(&self) -> Option<bool>;
    /// Writes it; false (logged) when that failed.
    fn write(&self) -> bool;
    /// Removes it; false (logged) when that failed.
    fn remove(&self) -> bool;
}

/// The choice to follow: the saved one, else, for an install that predates the setting, what
/// the system holds today (Khairan used to register itself at first run, and the user may have
/// removed the entry by hand since). Nothing on a first run: the first-launch assistant asks,
/// and saving its answer applies it. `registered` is `None` when the system could not say.
fn wanted(setting: Option<bool>, first_run: bool, registered: Option<bool>) -> Option<bool> {
    match setting {
        Some(on) => Some(on),
        None if first_run => None,
        None => registered,
    }
}

/// Whether the app starts at login, from Khairan's entry (`current`) and the former one
/// (`legacy`): either one starts it.
fn starts_at_login(current: Option<bool>, legacy: Option<bool>) -> Option<bool> {
    if legacy == Some(true) { Some(true) } else { current }
}

/// What makes the system entry match `wanted`. `refresh` rewrites an entry that is already
/// there: the app may have moved since it was written (to `/Applications`, for example).
fn step(wanted: bool, registered: Option<bool>, refresh: bool) -> Step {
    match (wanted, registered) {
        (true, Some(true)) if !refresh => Step::Leave,
        (true, _) => Step::Write,
        (false, Some(false)) => Step::Leave,
        (false, _) => Step::Remove,
    }
}

/// Makes the entries match `on`: Khairan's written or removed, and the former one removed either
/// way, once Khairan's is as it should be (a failed write keeps the former entry, so the app still
/// starts at login).
fn follow(on: bool, refresh: bool, current: &impl Entry, legacy: &impl Entry) {
    let done = match step(on, current.registered(), refresh) {
        Step::Write => current.write(),
        Step::Remove => current.remove(),
        Step::Leave => true,
    };
    if done && legacy.registered() == Some(true) {
        legacy.remove();
    }
}

/// At start: the choice to follow and to save, `None` when there is none yet (first run).
/// `setting` is the saved choice; without one, the entries the system holds decide, the former
/// one included.
fn at_start(setting: Option<bool>, first_run: bool, current: &impl Entry, legacy: &impl Entry) -> Option<bool> {
    let on = wanted(setting, first_run, starts_at_login(current.registered(), legacy.registered()))?;
    follow(on, true, current, legacy);
    Some(on)
}

/// Khairan's entry, written by the autostart plugin.
struct Current<'a>(&'a AppHandle);

impl Entry for Current<'_> {
    fn registered(&self) -> Option<bool> {
        self.0.autolaunch().is_enabled().inspect_err(|e| tracing::warn!("launch at login state: {e}")).ok()
    }

    fn write(&self) -> bool {
        self.0.autolaunch().enable().inspect_err(|e| tracing::warn!("launch at login (write): {e}")).is_ok()
    }

    fn remove(&self) -> bool {
        self.0.autolaunch().disable().inspect_err(|e| tracing::warn!("launch at login (remove): {e}")).is_ok()
    }
}

/// The entry a 1.x version registered under [`LEGACY_NAME`], read and removed the way the plugin
/// does it for Khairan's (same `auto-launch` crate), never written.
struct Legacy(Option<auto_launch::AutoLaunch>);

impl Legacy {
    fn new() -> Self {
        // The path is only written in the entry, never read: the current one is enough.
        let entry = std::env::current_exe()
            .map_err(|e| e.to_string())
            .and_then(|exe| {
                auto_launch::AutoLaunchBuilder::new()
                    .set_app_name(LEGACY_NAME)
                    .set_app_path(&exe.display().to_string())
                    .set_macos_launch_mode(auto_launch::MacOSLaunchMode::LaunchAgent)
                    .build()
                    .map_err(|e| e.to_string())
            })
            .inspect_err(|e| tracing::warn!("former launch at login entry: {e}"))
            .ok();
        Legacy(entry)
    }
}

impl Entry for Legacy {
    fn registered(&self) -> Option<bool> {
        let entry = self.0.as_ref()?;
        entry.is_enabled().inspect_err(|e| tracing::warn!("former launch at login entry state: {e}")).ok()
    }

    fn write(&self) -> bool {
        false
    }

    fn remove(&self) -> bool {
        let Some(entry) = &self.0 else { return false };
        match entry.disable() {
            Ok(()) => {
                tracing::info!("former launch at login entry ({LEGACY_NAME}) removed");
                true
            }
            Err(e) => {
                tracing::warn!("removing the former launch at login entry: {e}");
                false
            }
        }
    }
}

/// At start: applies the saved choice (rewriting the entry with the current path). For an
/// install that predates the setting, keeps the entry as it is and saves what it found, so
/// Settings shows the truth. An entry left under the former name counts as Khairan's, which
/// replaces it.
pub(crate) fn apply_at_start(app: &AppHandle, core: &Core, first_run: bool) {
    let mut settings = core.settings();
    let Some(on) = at_start(settings.profile.launch_at_login, first_run, &Current(app), &Legacy::new()) else { return };
    if settings.profile.launch_at_login.is_none() {
        settings.profile.launch_at_login = Some(on);
        if let Err(e) = core.save_settings(settings) {
            tracing::warn!("saving the launch at login setting: {e:#}");
        }
    }
}

/// After the settings changed (`settings_changed`): applies the choice, if there is one, to
/// Khairan's entry and to one left under the former name.
pub(crate) fn apply(app: &AppHandle, setting: Option<bool>) {
    let Some(on) = setting else { return };
    follow(on, false, &Current(app), &Legacy::new());
}

/// Once Sténo 1.x's app is in the Trash (`trash_old_app`): removes the entry it registered under
/// the former name, whatever Khairan's own entry is. [`follow`] keeps it while Khairan's could not
/// be written, and Sténo 1.x writes it back each time it starts; neither applies once it is gone.
pub(crate) fn remove_legacy_entry() {
    let legacy = Legacy::new();
    if legacy.registered() == Some(true) {
        legacy.remove();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    /// An entry in memory: what it holds, whether writing fails, and what was done to it.
    struct Fake {
        registered: Cell<Option<bool>>,
        fails: bool,
        done: RefCell<Vec<&'static str>>,
    }

    fn fake(registered: Option<bool>) -> Fake {
        Fake { registered: Cell::new(registered), fails: false, done: RefCell::new(vec![]) }
    }

    impl Entry for Fake {
        fn registered(&self) -> Option<bool> {
            self.registered.get()
        }
        fn write(&self) -> bool {
            self.done.borrow_mut().push("write");
            if !self.fails {
                self.registered.set(Some(true));
            }
            !self.fails
        }
        fn remove(&self) -> bool {
            self.done.borrow_mut().push("remove");
            if !self.fails {
                self.registered.set(Some(false));
            }
            !self.fails
        }
    }

    #[test]
    fn a_saved_choice_wins() {
        for first_run in [true, false] {
            for registered in [Some(true), Some(false), None] {
                assert_eq!(wanted(Some(true), first_run, registered), Some(true));
                assert_eq!(wanted(Some(false), first_run, registered), Some(false));
            }
        }
    }

    #[test]
    fn first_run_waits_for_the_assistant() {
        assert_eq!(wanted(None, true, Some(false)), None);
        assert_eq!(wanted(None, true, Some(true)), None);
        let (current, legacy) = (fake(Some(false)), fake(Some(true)));
        assert_eq!(at_start(None, true, &current, &legacy), None);
        assert!(current.done.borrow().is_empty() && legacy.done.borrow().is_empty(), "nothing touched");
    }

    /// An install from before the setting keeps what the system holds, entry removed by hand
    /// included; nothing is decided when the system cannot say.
    #[test]
    fn an_existing_install_keeps_its_entry() {
        assert_eq!(wanted(None, false, Some(true)), Some(true));
        assert_eq!(wanted(None, false, Some(false)), Some(false));
        assert_eq!(wanted(None, false, None), None);
    }

    #[test]
    fn steps_make_the_entry_match() {
        assert_eq!(step(true, Some(false), false), Step::Write);
        assert_eq!(step(true, Some(true), false), Step::Leave);
        assert_eq!(step(true, Some(true), true), Step::Write, "rewritten at start with the current path");
        assert_eq!(step(true, None, false), Step::Write);
        assert_eq!(step(false, Some(true), false), Step::Remove);
        assert_eq!(step(false, Some(false), true), Step::Leave);
        assert_eq!(step(false, None, false), Step::Remove);
    }

    /// Either entry starts the app at login.
    #[test]
    fn the_former_entry_counts() {
        assert_eq!(starts_at_login(Some(false), Some(true)), Some(true));
        assert_eq!(starts_at_login(None, Some(true)), Some(true));
        assert_eq!(starts_at_login(Some(true), Some(false)), Some(true));
        assert_eq!(starts_at_login(Some(false), Some(false)), Some(false));
        assert_eq!(starts_at_login(Some(false), None), Some(false));
        assert_eq!(starts_at_login(None, None), None);
    }

    /// A 1.x install that started at login, from before the setting: Khairan's entry replaces the
    /// former one, and the choice saved is "on".
    #[test]
    fn the_former_entry_is_replaced_by_khairans() {
        let (current, legacy) = (fake(Some(false)), fake(Some(true)));
        assert_eq!(at_start(None, false, &current, &legacy), Some(true));
        assert_eq!(*current.done.borrow(), ["write"]);
        assert_eq!(*legacy.done.borrow(), ["remove"]);
        assert_eq!((current.registered(), legacy.registered()), (Some(true), Some(false)));
    }

    /// Saved "on" (the usual 1.x case): one entry left, Khairan's.
    #[test]
    fn a_saved_on_leaves_only_khairans_entry() {
        let (current, legacy) = (fake(Some(false)), fake(Some(true)));
        assert_eq!(at_start(Some(true), false, &current, &legacy), Some(true));
        assert_eq!((current.registered(), legacy.registered()), (Some(true), Some(false)));
    }

    /// Saved "off", or unticked later: both entries are gone.
    #[test]
    fn off_removes_both_entries() {
        let (current, legacy) = (fake(Some(false)), fake(Some(true)));
        assert_eq!(at_start(Some(false), false, &current, &legacy), Some(false));
        assert_eq!((current.registered(), legacy.registered()), (Some(false), Some(false)));
        assert!(current.done.borrow().is_empty(), "Khairan's entry was already absent");

        let (current, legacy) = (fake(Some(true)), fake(Some(true)));
        follow(false, false, &current, &legacy);
        assert_eq!((current.registered(), legacy.registered()), (Some(false), Some(false)));
    }

    /// Without a former entry, nothing is done to it.
    #[test]
    fn no_former_entry_is_left_alone() {
        for legacy_state in [Some(false), None] {
            let (current, legacy) = (fake(Some(true)), fake(legacy_state));
            follow(true, false, &current, &legacy);
            follow(false, false, &current, &legacy);
            assert!(legacy.done.borrow().is_empty());
        }
    }

    /// Khairan's entry could not be written: the former one stays, so the app still starts at
    /// login; it is replaced at a later start.
    #[test]
    fn a_failed_write_keeps_the_former_entry() {
        let current = Fake { fails: true, ..fake(Some(false)) };
        let legacy = fake(Some(true));
        follow(true, true, &current, &legacy);
        assert!(legacy.done.borrow().is_empty());
        assert_eq!(legacy.registered(), Some(true));
    }
}
