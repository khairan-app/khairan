//! Launch at login (#406): the system entry (`~/Library/LaunchAgents/Khairan.plist` on macOS,
//! `~/.config/autostart/Khairan.desktop` on Linux, the `Khairan` value of the `Run` registry key
//! on Windows) follows `profile.launch_at_login`, at start and whenever that choice changes.
//! Windows has a list of its own where the user turns the entry off (Settings, Startup apps): it
//! then counts as unticked in Khairan, which would otherwise write it again.
//!
//! The entry is named after the product name, which was `Steno` before the rename (#1194): an
//! entry left under that name is taken into account once and removed (see [`follow`]), so the app
//! does not start twice at login and unticking "At login" really stops it.

use std::sync::Mutex;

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

/// What the system holds of an entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Held {
    /// It is there and starts the app.
    On,
    /// It is there, turned off in the system's own list: Windows' startup apps (Settings, Task
    /// Manager). The other systems' lists change nothing that can be read here.
    TurnedOff,
    /// It is not there.
    Absent,
}

/// A launch-at-login entry: Khairan's own, or the one registered under the former name.
trait Entry {
    /// What the system holds of it, `None` (logged) when the system could not say.
    fn held(&self) -> Option<Held>;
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
fn starts_at_login(current: Option<Held>, legacy: Option<Held>) -> Option<bool> {
    if legacy == Some(Held::On) { Some(true) } else { current.map(|held| held == Held::On) }
}

/// What makes the system entry match `wanted`. `refresh` rewrites an entry that is already
/// there: the app may have moved since it was written (to `/Applications`, for example).
fn step(wanted: bool, held: Option<Held>, refresh: bool) -> Step {
    match (wanted, held) {
        (true, Some(Held::On)) if !refresh => Step::Leave,
        (true, _) => Step::Write,
        (false, Some(Held::Absent)) => Step::Leave,
        (false, _) => Step::Remove,
    }
}

/// Makes the entries match `on`: Khairan's written or removed, and the former one removed either
/// way, once Khairan's is as it should be (a failed write keeps the former entry, so the app still
/// starts at login).
fn follow(on: bool, refresh: bool, current: &impl Entry, legacy: &impl Entry) {
    let done = match step(on, current.held(), refresh) {
        Step::Write => current.write(),
        Step::Remove => current.remove(),
        Step::Leave => true,
    };
    if done && legacy.held() == Some(Held::On) {
        legacy.remove();
    }
}

/// At start: the choice to follow and to save, `None` when there is none yet (first run).
/// `setting` is the saved choice; without one, the entries the system holds decide, the former
/// one included. An entry turned off in the system's own list is the user's last word.
fn at_start(setting: Option<bool>, first_run: bool, current: &impl Entry, legacy: &impl Entry) -> Option<bool> {
    let held = current.held();
    let setting = setting.map(|on| on && held != Some(Held::TurnedOff));
    let on = wanted(setting, first_run, starts_at_login(held, legacy.held()))?;
    follow(on, true, current, legacy);
    Some(on)
}

/// Khairan's entry, written by the autostart plugin (on Windows, see [`for_this_user`]).
struct Current<'a>(&'a AppHandle);

/// Where Windows keeps the entries, for the user and for the whole computer.
#[cfg(windows)]
const RUN: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Run";

/// Whether an entry that starts nothing is still in the registry: the user turned it off in the
/// startup apps of Windows, which keeps it and says so in a key of its own.
#[cfg(windows)]
fn still_there(name: &str) -> bool {
    [false, true].into_iter().any(|machine| khairan_core::paths::registry::read_string(machine, RUN, name).is_some())
}

#[cfg(not(windows))]
fn still_there(_name: &str) -> bool {
    false
}

/// Khairan's entry as the plugin makes it, but for this user alone, like the app itself. The plugin
/// writes an administrator's for everyone on the computer: the others cannot open the app, the
/// uninstaller leaves it there, and ticking it again does not undo what the user turned off in the
/// startup apps.
#[cfg(windows)]
fn for_this_user(name: &str, args: &[&str]) -> Result<auto_launch::AutoLaunch, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    auto_launch::AutoLaunchBuilder::new()
        .set_app_name(name)
        .set_app_path(&exe.display().to_string())
        .set_args(args)
        .set_windows_enable_mode(auto_launch::WindowsEnableMode::CurrentUser)
        .build()
        .map_err(|e| e.to_string())
}

impl Entry for Current<'_> {
    fn held(&self) -> Option<Held> {
        let on = self.0.autolaunch().is_enabled().inspect_err(|e| tracing::warn!("launch at login state: {e}")).ok()?;
        Some(match on {
            true => Held::On,
            false if still_there(&self.0.package_info().name) => Held::TurnedOff,
            false => Held::Absent,
        })
    }

    fn write(&self) -> bool {
        #[cfg(windows)]
        let written =
            for_this_user(&self.0.package_info().name, &[crate::AUTOSTART_ARG]).and_then(|entry| entry.enable().map_err(|e| e.to_string()));
        #[cfg(not(windows))]
        let written = self.0.autolaunch().enable();
        written.inspect_err(|e| tracing::warn!("launch at login (write): {e}")).is_ok()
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
    fn held(&self) -> Option<Held> {
        let on = self.0.as_ref()?.is_enabled();
        let on = on.inspect_err(|e| tracing::warn!("former launch at login entry state: {e}")).ok()?;
        Some(if on { Held::On } else { Held::Absent })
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

/// The choice applied last.
static APPLIED: Mutex<Option<bool>> = Mutex::new(None);

/// Whether `on` is another choice than the last one, which it replaces.
fn newly_chosen(applied: &Mutex<Option<bool>>, on: bool) -> bool {
    applied.lock().unwrap_or_else(|e| e.into_inner()).replace(on) != Some(on)
}

/// At start: applies the saved choice (rewriting the entry with the current path). For an
/// install that predates the setting, keeps the entry as it is. Saves what it found, so
/// Settings shows the truth. An entry left under the former name counts as Khairan's, which
/// replaces it.
pub(crate) fn apply_at_start(app: &AppHandle, core: &Core, first_run: bool) {
    let mut settings = core.settings();
    let Some(on) = at_start(settings.profile.launch_at_login, first_run, &Current(app), &Legacy::new()) else { return };
    newly_chosen(&APPLIED, on);
    if settings.profile.launch_at_login != Some(on) {
        settings.profile.launch_at_login = Some(on);
        if let Err(e) = core.save_settings(settings) {
            tracing::warn!("saving the launch at login setting: {e:#}");
        }
    }
}

/// After the settings changed (`settings_changed`): applies the choice, if it is another one, to
/// Khairan's entry and to one left under the former name. Saving another setting does not undo
/// what the user did meanwhile in the system's own list.
pub(crate) fn apply(app: &AppHandle, setting: Option<bool>) {
    let Some(on) = setting else { return };
    if newly_chosen(&APPLIED, on) {
        follow(on, false, &Current(app), &Legacy::new());
    }
}

/// Once Sténo 1.x's app is in the Trash (`trash_old_app`): removes the entry it registered under
/// the former name, whatever Khairan's own entry is. [`follow`] keeps it while Khairan's could not
/// be written, and Sténo 1.x writes it back each time it starts; neither applies once it is gone.
pub(crate) fn remove_legacy_entry() {
    let legacy = Legacy::new();
    if legacy.held() == Some(Held::On) {
        legacy.remove();
    }
}

#[cfg(test)]
mod tests {
    use super::Held::{Absent, On, TurnedOff};
    use super::*;
    use std::cell::{Cell, RefCell};

    /// An entry in memory: what the system holds, whether writing fails, and what was done to it.
    struct Fake {
        held: Cell<Option<Held>>,
        fails: bool,
        done: RefCell<Vec<&'static str>>,
    }

    fn fake(held: Option<Held>) -> Fake {
        Fake { held: Cell::new(held), fails: false, done: RefCell::new(vec![]) }
    }

    impl Entry for Fake {
        fn held(&self) -> Option<Held> {
            self.held.get()
        }
        fn write(&self) -> bool {
            self.done.borrow_mut().push("write");
            if !self.fails {
                self.held.set(Some(On));
            }
            !self.fails
        }
        fn remove(&self) -> bool {
            self.done.borrow_mut().push("remove");
            if !self.fails {
                self.held.set(Some(Absent));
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
        let (current, legacy) = (fake(Some(Absent)), fake(Some(On)));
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
        assert_eq!(step(true, Some(Absent), false), Step::Write);
        assert_eq!(step(true, Some(On), false), Step::Leave);
        assert_eq!(step(true, Some(On), true), Step::Write, "rewritten at start with the current path");
        assert_eq!(step(true, Some(TurnedOff), false), Step::Write, "ticked again in Khairan");
        assert_eq!(step(true, None, false), Step::Write);
        assert_eq!(step(false, Some(On), false), Step::Remove);
        assert_eq!(step(false, Some(TurnedOff), true), Step::Remove);
        assert_eq!(step(false, Some(Absent), true), Step::Leave);
        assert_eq!(step(false, None, false), Step::Remove);
    }

    /// Either entry starts the app at login.
    #[test]
    fn the_former_entry_counts() {
        assert_eq!(starts_at_login(Some(Absent), Some(On)), Some(true));
        assert_eq!(starts_at_login(None, Some(On)), Some(true));
        assert_eq!(starts_at_login(Some(On), Some(Absent)), Some(true));
        assert_eq!(starts_at_login(Some(Absent), Some(Absent)), Some(false));
        assert_eq!(starts_at_login(Some(TurnedOff), Some(Absent)), Some(false));
        assert_eq!(starts_at_login(Some(Absent), None), Some(false));
        assert_eq!(starts_at_login(None, None), None);
    }

    /// A 1.x install that started at login, from before the setting: Khairan's entry replaces the
    /// former one, and the choice saved is "on".
    #[test]
    fn the_former_entry_is_replaced_by_khairans() {
        let (current, legacy) = (fake(Some(Absent)), fake(Some(On)));
        assert_eq!(at_start(None, false, &current, &legacy), Some(true));
        assert_eq!(*current.done.borrow(), ["write"]);
        assert_eq!(*legacy.done.borrow(), ["remove"]);
        assert_eq!((current.held(), legacy.held()), (Some(On), Some(Absent)));
    }

    /// Saved "on" (the usual 1.x case): one entry left, Khairan's.
    #[test]
    fn a_saved_on_leaves_only_khairans_entry() {
        let (current, legacy) = (fake(Some(Absent)), fake(Some(On)));
        assert_eq!(at_start(Some(true), false, &current, &legacy), Some(true));
        assert_eq!((current.held(), legacy.held()), (Some(On), Some(Absent)));
    }

    /// Saved "off", or unticked later: both entries are gone.
    #[test]
    fn off_removes_both_entries() {
        let (current, legacy) = (fake(Some(Absent)), fake(Some(On)));
        assert_eq!(at_start(Some(false), false, &current, &legacy), Some(false));
        assert_eq!((current.held(), legacy.held()), (Some(Absent), Some(Absent)));
        assert!(current.done.borrow().is_empty(), "Khairan's entry was already absent");

        let (current, legacy) = (fake(Some(On)), fake(Some(On)));
        follow(false, false, &current, &legacy);
        assert_eq!((current.held(), legacy.held()), (Some(Absent), Some(Absent)));
    }

    /// Khairan turned off in the startup apps of Windows: it stays off, and Settings shows it.
    #[test]
    fn turned_off_in_the_systems_list_is_off() {
        for setting in [Some(true), Some(false), None] {
            let (current, legacy) = (fake(Some(TurnedOff)), fake(Some(Absent)));
            assert_eq!(at_start(setting, false, &current, &legacy), Some(false), "{setting:?}");
            assert_eq!(*current.done.borrow(), ["remove"], "as when it is unticked in Khairan");
        }
    }

    /// What Windows itself writes when the user turns an entry off, read from the real registry.
    #[cfg(windows)]
    #[test]
    fn an_entry_turned_off_in_windows_is_told_from_a_missing_one() {
        const APPROVED: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
        fn reg(args: &[&str]) -> bool {
            khairan_core::paths::command("reg").args(args).output().unwrap().status.success()
        }
        struct Gone(auto_launch::AutoLaunch, String);
        impl Drop for Gone {
            fn drop(&mut self) {
                let _ = self.0.disable();
                reg(&["delete", APPROVED, "/v", &self.1, "/f"]);
            }
        }
        let name = format!("Khairan test {}", std::process::id());
        let entry = Gone(for_this_user(&name, &["--list"]).unwrap(), name.clone());
        let written_for = |machine| khairan_core::paths::registry::read_string(machine, RUN, &name).is_some();
        assert!(!still_there(&name));

        entry.0.enable().unwrap();
        assert!(entry.0.is_enabled().unwrap() && still_there(&name));
        assert!(written_for(false) && !written_for(true), "for this user alone, even written by an administrator");

        assert!(reg(&["add", APPROVED, "/v", &name, "/t", "REG_BINARY", "/d", "03000000803ACBC95F13DC01", "/f"]));
        assert!(!entry.0.is_enabled().unwrap(), "turned off in Windows");
        assert!(still_there(&name), "but not removed");

        entry.0.enable().unwrap();
        assert!(entry.0.is_enabled().unwrap(), "ticked again in Khairan");

        entry.0.disable().unwrap();
        assert!(!still_there(&name));
    }

    /// Saving another setting does not undo what the user did in the system's list meanwhile.
    #[test]
    fn only_a_new_choice_is_applied() {
        let applied = Mutex::new(None);
        assert!(newly_chosen(&applied, true), "the first-launch assistant's answer");
        assert!(!newly_chosen(&applied, true), "another setting saved");
        assert!(newly_chosen(&applied, false));
        assert!(newly_chosen(&applied, true));
    }

    /// Without a former entry, nothing is done to it.
    #[test]
    fn no_former_entry_is_left_alone() {
        for legacy_state in [Some(Absent), None] {
            let (current, legacy) = (fake(Some(On)), fake(legacy_state));
            follow(true, false, &current, &legacy);
            follow(false, false, &current, &legacy);
            assert!(legacy.done.borrow().is_empty());
        }
    }

    /// Khairan's entry could not be written: the former one stays, so the app still starts at
    /// login; it is replaced at a later start.
    #[test]
    fn a_failed_write_keeps_the_former_entry() {
        let current = Fake { fails: true, ..fake(Some(Absent)) };
        let legacy = fake(Some(On));
        follow(true, true, &current, &legacy);
        assert!(legacy.done.borrow().is_empty());
        assert_eq!(legacy.held(), Some(On));
    }
}
