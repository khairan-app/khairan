//! Keeps the computer awake while Khairan listens. In a meeting held in a room, nobody touches the keyboard: Windows would
//! go to sleep a few minutes later, and the recording would stop without a word. On a Mac, Core Audio asks for it on
//! behalf of every program that records.
//!
//! On battery, the screen stays on too. A recent laptop (Modern Standby) goes to sleep with its screen, and stops heeding
//! what programs ask for five minutes after its own delay (`PowerSetRequest`, Remarks). On mains power it goes on
//! heeding it: the screen may go off and the session be locked meanwhile.

use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};

use khairan_audio_common::log;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Power::{
    GetSystemPowerStatus, POWER_REQUEST_TYPE, PowerClearRequest, PowerCreateRequest, PowerRequestDisplayRequired,
    PowerRequestSystemRequired, PowerSetRequest, SYSTEM_POWER_STATUS,
};
use windows::Win32::System::Threading::{POWER_REQUEST_CONTEXT_SIMPLE_STRING, REASON_CONTEXT, REASON_CONTEXT_0};
use windows::core::{PWSTR, w};

/// Asks Windows to stay awake, until dropped or until this process ends. `powercfg /requests` shows it with its reason.
#[derive(Debug)]
pub(crate) struct Awake {
    request: OwnedHandle,
    /// The screen is asked for too.
    screen: bool,
}

impl Awake {
    /// `None` when Windows refuses: Khairan listens all the same.
    pub(crate) fn hold() -> Option<Awake> {
        let asked = Awake::ask().and_then(|awake| awake.set(PowerRequestSystemRequired, true).map(|()| awake));
        let mut awake = asked.inspect_err(|e| log::warn(&format!("the computer may go to sleep while it listens: {e}"))).ok()?;
        awake.follow_power();
        Some(awake)
    }

    /// Keeps the screen on or not, as the computer runs on battery or on mains power. To be called now and then.
    pub(crate) fn follow_power(&mut self) {
        self.keep_screen(on_battery());
    }

    fn keep_screen(&mut self, on: bool) {
        if self.screen == on {
            return;
        }
        // Not tried again at each call when Windows refuses.
        self.screen = on;
        match self.set(PowerRequestDisplayRequired, on) {
            Ok(()) if on => log::info("on battery: the screen stays on while listening, or the computer would go to sleep"),
            Ok(()) => log::info("on mains power: the screen may go off while listening"),
            Err(e) => log::warn(&format!("the screen's own delay is left as it is: {e}")),
        }
    }

    #[expect(unsafe_code, reason = "power requests have no safe wrapper in the windows crate")]
    fn ask() -> windows::core::Result<Awake> {
        let why = REASON_CONTEXT {
            // POWER_REQUEST_CONTEXT_VERSION
            Version: 0,
            Flags: POWER_REQUEST_CONTEXT_SIMPLE_STRING,
            Reason: REASON_CONTEXT_0 { SimpleReasonString: PWSTR(w!("Khairan is listening to a meeting").as_ptr().cast_mut()) },
        };
        // SAFETY: `why` outlives the call, which only reads it; its string is a constant with its final zero.
        let request = unsafe { PowerCreateRequest(&why) }?;
        // SAFETY: a handle just made, that nothing else holds and that `CloseHandle` ends, as an `OwnedHandle` does.
        let request = unsafe { OwnedHandle::from_raw_handle(request.0) };
        Ok(Awake { request, screen: false })
    }

    #[expect(unsafe_code, reason = "power requests have no safe wrapper in the windows crate")]
    fn set(&self, kind: POWER_REQUEST_TYPE, on: bool) -> windows::core::Result<()> {
        let request = HANDLE(self.request.as_raw_handle());
        if on {
            // SAFETY: the power request that `self` owns, open for as long as it lives.
            unsafe { PowerSetRequest(request, kind) }
        } else {
            // SAFETY: as above.
            unsafe { PowerClearRequest(request, kind) }
        }
    }
}

/// The computer runs on its battery (`false` when Windows does not know, as on a computer that has none).
#[expect(unsafe_code, reason = "GetSystemPowerStatus has no safe wrapper in the windows crate")]
fn on_battery() -> bool {
    let mut power = SYSTEM_POWER_STATUS::default();
    // SAFETY: `power` is a writable structure of this frame, that the call fills.
    unsafe { GetSystemPowerStatus(&mut power) }.is_ok() && power.ACLineStatus == 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Power::{
        CallNtPowerInformation, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, EXECUTION_STATE, SystemExecutionState,
    };

    /// What Windows is asked by all its programs together.
    #[expect(unsafe_code, reason = "CallNtPowerInformation has no safe wrapper in the windows crate")]
    fn asked() -> EXECUTION_STATE {
        let mut state = EXECUTION_STATE::default();
        let size = u32::try_from(size_of::<EXECUTION_STATE>()).unwrap();
        // SAFETY: `state` is a writable structure of `size` bytes, the ULONG that this level fills.
        let status = unsafe { CallNtPowerInformation(SystemExecutionState, None, 0, Some((&raw mut state).cast()), size) };
        status.ok().unwrap();
        state
    }

    /// Fails when another program of this computer keeps it awake (a film, a download), rather than pass without saying anything.
    #[test]
    fn the_computer_stays_awake_until_the_end_of_the_listening() {
        let (computer, screen) = (|| asked().contains(ES_SYSTEM_REQUIRED), || asked().contains(ES_DISPLAY_REQUIRED));
        assert!(!computer() && !screen(), "something else keeps this computer awake: {:?}", asked());

        let mut awake = Awake::hold().unwrap();
        assert!(computer(), "it may go to sleep");
        assert_eq!(screen(), on_battery());

        awake.keep_screen(true);
        assert!(computer() && screen(), "on battery, the screen goes off");
        awake.keep_screen(false);
        assert!(computer(), "it may go to sleep once plugged in");
        assert!(!screen(), "plugged in, the screen stays on");

        awake.keep_screen(true);
        drop(awake);
        assert!(!computer() && !screen(), "kept awake after the listening: {:?}", asked());
    }
}
