//! Double-press shortcuts (`hotkeys` command, `docs/contracts.md` §2) on Windows: a low-level
//! keyboard hook (`WH_KEYBOARD_LL`) on a thread of its own sees every key, whichever window has the
//! focus. It only observes: every key is passed on with `CallNextHookEx`, never swallowed, and it
//! needs no permission. The keys that Khairan types itself (`keyboard.rs`) are left aside. The hook is installed with the first binding and removed with the last,
//! so without a double-press shortcut no key goes through Sténo.
//!
//! Windows gives up on a hook that answers late, so the hook procedure does nothing but queue the
//! key; a worker thread does the matching and sends the events. A hook Windows removed that way
//! (`LowLevelHooksTimeout`) gives no notice and is not installed again: double presses stop until
//! the next change of bindings or the next start of the sidecar.
//!
//! Key-ups made on the secure desktop (Ctrl+Alt+Del, Win+L, UAC) never reach the hook; the worker
//! asks the keyboard (`GetAsyncKeyState`) about the keys it still thinks down (`Worker::resync`).
//!
//! Privacy: virtual-key codes stay in this module. Only the binding ids leave it, and the log holds
//! nothing but `hotkey <id> pressed`.
//!
//! The pure parts (key codes, the worker) are built and tested on every system; the hook and
//! `Hotkeys` are Windows only.

use std::time::Instant;

use khairan_audio_common::hotkeys::{HotkeyBinding, KeyTracker, Matcher, Mod};

/// The Windows virtual-key codes of the modifier keys, side-agnostic (the hook reports the left
/// and right codes; the generic ones are there in case a tool injects them).
pub(crate) fn modifier_for_vk(vk: u32) -> Option<Mod> {
    match vk {
        0x10 | 0xA0 | 0xA1 => Some(Mod::Shift),
        0x11 | 0xA2 | 0xA3 => Some(Mod::Ctrl),
        0x12 | 0xA4 | 0xA5 => Some(Mod::Alt),
        0x5B | 0x5C => Some(Mod::Cmd),
        _ => None,
    }
}

/// After this long without a key event, the keys still down here are checked against the
/// keyboard. Longer than the longest auto-repeat delay (1 s), so a key held alone keeps sending
/// events within it.
const RESYNC_GAP_MS: u64 = 1500;

/// What the worker thread receives, in order: from the hook, and from `update`.
#[derive(Debug)]
enum Message {
    /// A key went down or up, at `at` (taken in the hook procedure).
    Key { vk: u32, pressed: bool, at: Instant },
    /// The bindings of a `hotkeys` command.
    Bindings(Vec<HotkeyBinding>),
    /// The hook of this thread is gone: keys are no longer seen.
    HookStopped { thread_id: u32 },
}

/// The matching, off the hook thread. One thread owns it, so the events of a key and the
/// releases of an `update` come out in the order they went in.
struct Worker {
    tracker: KeyTracker<u32>,
    matcher: Matcher,
    origin: Instant,
    /// The time of the last key event.
    last_key_ms: Option<u64>,
    /// Whether a key is down on the keyboard now (`GetAsyncKeyState` on Windows).
    key_is_down: Box<dyn Fn(u32) -> bool>,
}

impl Worker {
    fn new(origin: Instant, key_is_down: impl Fn(u32) -> bool + 'static) -> Worker {
        Worker {
            tracker: KeyTracker::default(),
            matcher: Matcher::new(vec![]),
            origin,
            last_key_ms: None,
            key_is_down: Box::new(key_is_down),
        }
    }

    /// The (id, pressed) events a message produces.
    fn handle(&mut self, msg: Message) -> Vec<(String, bool)> {
        match msg {
            Message::Key { vk, pressed, at } => {
                let at_ms = u64::try_from(at.saturating_duration_since(self.origin).as_millis()).unwrap_or(u64::MAX);
                let mut out = self.resync(vk, pressed, at_ms);
                if let Some(input) = self.tracker.input(vk, modifier_for_vk(vk), pressed) {
                    out.extend(self.matcher.feed(input, at_ms));
                }
                out
            }
            // A hold hotkey still held is released first (never stuck on). Without bindings the
            // hook is removed, and keys are no longer seen.
            Message::Bindings(bindings) => {
                if bindings.is_empty() {
                    let _ = self.tracker.clear();
                }
                let released = self.matcher.release_all();
                self.matcher = Matcher::new(bindings);
                released
            }
            Message::HookStopped { .. } => {
                let _ = self.tracker.clear();
                self.matcher.release_all()
            }
        }
    }

    /// Releases the keys left down here that are no longer down. Windows hides from the hook the
    /// key-ups made on the secure desktop (Ctrl+Alt+Del, Win+L, UAC) or, sometimes, in an elevated
    /// window: the modifier would stay held and block every double press. The keyboard is asked
    /// after a gap without events, and when a modifier goes down while other keys are down. After
    /// a gap, a press of a key still down here is a new press, not a repeat.
    fn resync(&mut self, vk: u32, pressed: bool, at_ms: u64) -> Vec<(String, bool)> {
        let gap = self.last_key_ms.is_some_and(|t| at_ms.saturating_sub(t) > RESYNC_GAP_MS);
        self.last_key_ms = Some(at_ms);
        let chord = pressed && modifier_for_vk(vk).is_some() && self.tracker.keys_down().into_iter().any(|k| k != vk);
        let mut out = Vec::new();
        if !gap && !chord {
            return out;
        }
        for key in self.tracker.keys_down() {
            let stale = if key == vk { gap && pressed } else { !(self.key_is_down)(key) };
            if stale && let Some(input) = self.tracker.input(key, None, false) {
                out.extend(self.matcher.feed(input, at_ms));
            }
        }
        out
    }
}

#[cfg(windows)]
pub(crate) use hook::Hotkeys;

#[cfg(windows)]
mod hook {
    use std::sync::OnceLock;
    use std::sync::mpsc::{self, Sender};
    use std::thread::JoinHandle;
    use std::time::Instant;

    use khairan_audio_common::hotkeys::HotkeyBinding;
    use khairan_audio_common::log;
    use khairan_audio_common::protocol::Outgoing;
    use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    use windows::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, GetMessageW, HC_ACTION, KBDLLHOOKSTRUCT, MSG, PM_NOREMOVE, PeekMessageW, PostThreadMessageW, SetWindowsHookExW,
        UnhookWindowsHookEx, WH_KEYBOARD_LL, WM_KEYDOWN, WM_KEYUP, WM_QUIT, WM_SYSKEYDOWN, WM_SYSKEYUP, WM_USER,
    };

    use super::{Message, Worker};
    use crate::keyboard::OUR_KEYS;

    /// The worker's inbox, for the hook procedure, which gets no user data. Set once per process.
    static HOOK_INBOX: OnceLock<Sender<Message>> = OnceLock::new();

    fn emit(events: Vec<(String, bool)>) {
        for (id, pressed) in events {
            if pressed {
                log::info(&format!("hotkey {id} pressed"));
            }
            log::send(&Outgoing::Hotkey { id, pressed });
        }
    }

    /// Watches the double-press shortcuts. The worker thread lives as long as the process; the
    /// hook thread only while there are bindings.
    pub(crate) struct Hotkeys {
        inbox: Sender<Message>,
    }

    impl Hotkeys {
        pub(crate) fn start() -> Hotkeys {
            let (inbox, rx) = mpsc::channel::<Message>();
            if HOOK_INBOX.set(inbox.clone()).is_err() {
                log::warn("hotkeys unavailable: the keyboard hook is already in use");
                return Hotkeys { inbox };
            }
            let origin = Instant::now();
            let stopped = inbox.clone();
            let worker = std::thread::Builder::new().name("hotkeys".into()).spawn(move || {
                let mut worker = Worker::new(origin, key_is_down);
                let mut hook: Option<HookThread> = None;
                for msg in rx {
                    match &msg {
                        Message::Bindings(b) if b.is_empty() => {
                            if let Some(h) = hook.take() {
                                h.stop();
                            }
                        }
                        Message::Bindings(_) if hook.is_none() => hook = HookThread::start(stopped.clone()),
                        Message::HookStopped { thread_id } if hook.as_ref().is_some_and(|h| h.thread_id == *thread_id) => hook = None,
                        _ => {}
                    }
                    emit(worker.handle(msg));
                }
            });
            if let Err(e) = worker {
                log::warn(&format!("hotkeys unavailable: {e}"));
            }
            Hotkeys { inbox }
        }

        /// Replaces the bindings. A hold hotkey still held is released first (never stuck on).
        /// The hook is installed with the first binding and removed with the last.
        pub(crate) fn update(&self, bindings: Vec<HotkeyBinding>) {
            let _ = self.inbox.send(Message::Bindings(bindings));
        }
    }

    /// Whether a key is down on the keyboard now, whatever the hook saw.
    #[expect(unsafe_code, reason = "GetAsyncKeyState is a Win32 call with no safe wrapper")]
    fn key_is_down(vk: u32) -> bool {
        let Ok(vk) = i32::try_from(vk) else { return false };
        // SAFETY: GetAsyncKeyState takes a plain virtual-key code and only reads the keyboard
        // state; it has no pointer and no precondition. The high bit (a negative value) is "down".
        unsafe { GetAsyncKeyState(vk) < 0 }
    }

    /// The thread that holds the hook and pumps its messages.
    struct HookThread {
        thread_id: u32,
        handle: JoinHandle<()>,
    }

    impl HookThread {
        /// Starts the thread and waits until the hook is installed. `None` (logged) on failure.
        fn start(inbox: Sender<Message>) -> Option<HookThread> {
            let (ready_tx, ready_rx) = mpsc::channel();
            let spawned = std::thread::Builder::new().name("hotkeys-hook".into()).spawn(move || run_hook(&ready_tx, &inbox));
            let handle = match spawned {
                Ok(h) => h,
                Err(e) => {
                    log::warn(&format!("hotkeys unavailable: {e}"));
                    return None;
                }
            };
            match ready_rx.recv() {
                Ok(Ok(thread_id)) => Some(HookThread { thread_id, handle }),
                Ok(Err(e)) => {
                    log::warn(&format!("hotkeys unavailable: {e}"));
                    let _ = handle.join();
                    None
                }
                Err(_) => {
                    let _ = handle.join();
                    None
                }
            }
        }

        /// Ends the message loop with `WM_QUIT`; the thread removes the hook and exits.
        #[expect(unsafe_code, reason = "PostThreadMessageW is a Win32 call with no safe wrapper")]
        fn stop(self) {
            // SAFETY: `thread_id` is the hook thread's id, read on that thread after it created its
            // message queue; WM_QUIT carries no pointer (both parameters are 0).
            match unsafe { PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM(0), LPARAM(0)) } {
                Ok(()) => {
                    let _ = self.handle.join();
                }
                // The thread already ended (its loop failed and it said so): nothing to wait for.
                Err(e) => log::warn(&format!("hotkeys: could not stop the keyboard hook: {e}")),
            }
        }
    }

    /// Installs the hook on this thread, answers on `ready` with this thread's id (or the error),
    /// then pumps messages: Windows calls the hook procedure from `GetMessageW`. Returns on
    /// `WM_QUIT` (bindings gone), or on an error, which `inbox` hears about.
    #[expect(unsafe_code, reason = "the low-level keyboard hook and its message loop are only reachable through Win32 calls")]
    fn run_hook(ready: &Sender<Result<u32, String>>, inbox: &Sender<Message>) {
        let mut msg = MSG::default();
        // SAFETY: `&mut msg` points to a writable MSG owned by this frame; PM_NOREMOVE leaves the
        // queue as it is. The call creates this thread's message queue, so PostThreadMessageW can
        // reach it as soon as the id below is known.
        let _ = unsafe { PeekMessageW(&mut msg, None, WM_USER, WM_USER, PM_NOREMOVE) };
        // SAFETY: `keyboard_proc` has the HOOKPROC signature and lives for the whole program.
        // `hmod` is None: a low-level hook runs in this process, from this thread's message loop,
        // so no DLL is loaded anywhere else. Thread id 0: every desktop thread's keys.
        let hook = match unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), None, 0) } {
            Ok(hook) => hook,
            Err(e) => {
                let _ = ready.send(Err(e.to_string()));
                return;
            }
        };
        // SAFETY: GetCurrentThreadId takes nothing and cannot fail.
        let thread_id = unsafe { GetCurrentThreadId() };
        let _ = ready.send(Ok(thread_id));
        let ended = loop {
            // SAFETY: as for PeekMessageW above; no window filter, no message filter. 0 is
            // WM_QUIT and -1 an error: both end the loop.
            let got = unsafe { GetMessageW(&mut msg, None, 0, 0) }.0;
            if got <= 0 {
                break got;
            }
        };
        // SAFETY: `hook` came from SetWindowsHookExW above on this thread, and is removed once.
        let _ = unsafe { UnhookWindowsHookEx(hook) };
        if ended < 0 {
            log::warn("hotkeys stopped: the keyboard hook's message loop failed");
            let _ = inbox.send(Message::HookStopped { thread_id });
        }
    }

    /// The hook procedure: queues the key and its time, then always passes the key on. No lock,
    /// no log, no matching here: Windows removes a hook that answers late.
    ///
    /// # Safety
    ///
    /// Only Windows calls it, as a `WH_KEYBOARD_LL` hook: for `HC_ACTION`, `lparam` points to a
    /// `KBDLLHOOKSTRUCT` valid for the duration of the call.
    #[expect(unsafe_code, reason = "a Win32 hook procedure reads the KBDLLHOOKSTRUCT Windows passes as a raw pointer")]
    unsafe extern "system" fn keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if u32::try_from(code) == Ok(HC_ACTION) {
            let pressed = match u32::try_from(wparam.0) {
                Ok(WM_KEYDOWN | WM_SYSKEYDOWN) => Some(true),
                Ok(WM_KEYUP | WM_SYSKEYUP) => Some(false),
                _ => None,
            };
            if let (Some(pressed), Some(inbox)) = (pressed, HOOK_INBOX.get()) {
                let info = std::ptr::with_exposed_provenance::<KBDLLHOOKSTRUCT>(lparam.0.cast_unsigned());
                // SAFETY: for HC_ACTION on a WH_KEYBOARD_LL hook, `lparam` is the address of a
                // KBDLLHOOKSTRUCT that Windows keeps valid until this procedure returns; it is
                // only copied, here.
                let key = unsafe { *info };
                if key.dwExtraInfo != OUR_KEYS {
                    let _ = inbox.send(Message::Key { vk: key.vkCode, pressed, at: Instant::now() });
                }
            }
        }
        // SAFETY: the arguments are the ones Windows passed to this procedure, unchanged; the hook
        // handle is ignored by CallNextHookEx (None is allowed).
        unsafe { CallNextHookEx(None, code, wparam, lparam) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;
    use std::time::{Duration, Instant};

    use khairan_audio_common::hotkeys::{HotkeyBinding, Mod};

    #[test]
    fn vk_mapping() {
        for (vk, want) in [
            (0x10, Mod::Shift),
            (0xA0, Mod::Shift),
            (0xA1, Mod::Shift),
            (0x11, Mod::Ctrl),
            (0xA2, Mod::Ctrl),
            (0xA3, Mod::Ctrl),
            (0x12, Mod::Alt),
            (0xA4, Mod::Alt),
            (0xA5, Mod::Alt),
            (0x5B, Mod::Cmd),
            (0x5C, Mod::Cmd),
        ] {
            assert_eq!(modifier_for_vk(vk), Some(want), "{vk:#x}");
        }
        // A, Space, Caps Lock, the Apps (menu) key, F1, 0.
        for vk in [0x41, 0x20, 0x14, 0x5D, 0x70, 0] {
            assert_eq!(modifier_for_vk(vk), None, "{vk:#x}");
        }
    }

    const L_SHIFT: u32 = 0xA0;
    const L_CTRL: u32 = 0xA2;
    const L_ALT: u32 = 0xA4;
    const R_ALT: u32 = 0xA5;
    const L_WIN: u32 = 0x5B;
    const KEY_A: u32 = 0x41;
    const KEY_L: u32 = 0x4C;
    const DELETE: u32 = 0x2E;

    fn key(origin: Instant, ms: u64, vk: u32, pressed: bool) -> Message {
        Message::Key { vk, pressed, at: origin + Duration::from_millis(ms) }
    }

    fn ev(id: &str, pressed: bool) -> (String, bool) {
        (id.to_string(), pressed)
    }

    /// The keyboard agrees with the events: every key the worker asks about is down.
    fn all_down(_: u32) -> bool {
        true
    }

    fn worker(origin: Instant, key_is_down: impl Fn(u32) -> bool + 'static, keys: &str, hold: bool) -> Worker {
        let mut w = Worker::new(origin, key_is_down);
        let id = if hold { "aside" } else { "mark" };
        assert_eq!(w.handle(Message::Bindings(vec![HotkeyBinding::parse(id, keys, hold).unwrap()])), vec![]);
        w
    }

    #[test]
    fn the_worker_fires_a_double_press_and_releases_on_update() {
        let origin = Instant::now();
        let mut w = worker(origin, all_down, "Alt+Alt", true);
        assert_eq!(w.handle(key(origin, 0, L_ALT, true)), vec![]);
        assert_eq!(w.handle(key(origin, 60, L_ALT, false)), vec![]);
        // Right Alt for the second press: the same modifier.
        assert_eq!(w.handle(key(origin, 200, R_ALT, true)), vec![ev("aside", true)]);
        // Auto-repeat while held changes nothing.
        assert_eq!(w.handle(key(origin, 700, R_ALT, true)), vec![]);
        // New bindings end the hold first.
        assert_eq!(w.handle(Message::Bindings(vec![])), vec![ev("aside", false)]);
        assert_eq!(w.handle(key(origin, 900, R_ALT, false)), vec![]);
    }

    #[test]
    fn a_key_between_the_presses_cancels_the_double_press() {
        let origin = Instant::now();
        let mut w = worker(origin, all_down, "Shift+Shift", false);
        w.handle(key(origin, 0, L_SHIFT, true));
        w.handle(key(origin, 30, KEY_A, true));
        w.handle(key(origin, 40, KEY_A, false));
        w.handle(key(origin, 60, L_SHIFT, false));
        assert_eq!(w.handle(key(origin, 120, L_SHIFT, true)), vec![]);
    }

    #[test]
    fn a_stopped_hook_releases_the_held_hotkeys_and_forgets_the_keys() {
        let origin = Instant::now();
        let mut w = worker(origin, all_down, "Ctrl+Ctrl", true);
        w.handle(key(origin, 0, L_CTRL, true));
        w.handle(key(origin, 50, L_CTRL, false));
        assert_eq!(w.handle(key(origin, 100, L_CTRL, true)), vec![ev("aside", true)]);
        assert_eq!(w.handle(Message::HookStopped { thread_id: 7 }), vec![ev("aside", false)]);
        // The key-up the hook never saw does not count; the next press is a first press.
        assert_eq!(w.handle(key(origin, 5000, L_CTRL, true)), vec![]);
    }

    #[test]
    fn no_bindings_forget_the_keys() {
        // The hook is removed with the last binding: the keys down then are never seen going up.
        let origin = Instant::now();
        let mut w = worker(origin, all_down, "Ctrl+Ctrl", false);
        w.handle(key(origin, 0, L_CTRL, true));
        w.handle(Message::Bindings(vec![]));
        w.handle(Message::Bindings(vec![HotkeyBinding::parse("mark", "Ctrl+Ctrl", false).unwrap()]));
        assert_eq!(w.handle(key(origin, 100, L_CTRL, true)), vec![]);
        w.handle(key(origin, 150, L_CTRL, false));
        assert_eq!(w.handle(key(origin, 300, L_CTRL, true)), vec![ev("mark", true), ev("mark", false)]);
    }

    #[test]
    fn a_held_modifier_the_keyboard_reports_up_is_released() {
        // Ctrl went up where the hook could not see it: the second Alt press is not a chord.
        let origin = Instant::now();
        let mut w = worker(origin, |vk| vk != L_CTRL, "Alt+Alt", false);
        w.handle(key(origin, 0, L_CTRL, true));
        w.handle(key(origin, 300, L_ALT, true));
        w.handle(key(origin, 350, L_ALT, false));
        assert_eq!(w.handle(key(origin, 500, L_ALT, true)), vec![ev("mark", true), ev("mark", false)]);
    }

    #[test]
    fn a_modifier_really_held_keeps_the_chord() {
        let origin = Instant::now();
        let mut w = worker(origin, all_down, "Alt+Alt", false);
        w.handle(key(origin, 0, L_CTRL, true));
        w.handle(key(origin, 300, L_ALT, true));
        w.handle(key(origin, 350, L_ALT, false));
        assert_eq!(w.handle(key(origin, 500, L_ALT, true)), vec![]);
    }

    #[test]
    fn after_a_gap_the_keys_left_down_by_win_l_are_released() {
        // Win+L: the lock screen hides both key-ups. Back on the desktop, L is a key again: Shift,
        // L, Shift is no double press.
        let origin = Instant::now();
        let mut w = worker(origin, |_| false, "Shift+Shift", false);
        w.handle(key(origin, 0, L_WIN, true));
        w.handle(key(origin, 10, KEY_L, true));
        w.handle(key(origin, 5000, L_SHIFT, true));
        w.handle(key(origin, 5050, KEY_L, true));
        w.handle(key(origin, 5060, KEY_L, false));
        w.handle(key(origin, 5080, L_SHIFT, false));
        assert_eq!(w.handle(key(origin, 5150, L_SHIFT, true)), vec![]);
        // And Win no longer counts as held: a clean double press fires.
        w.handle(key(origin, 5200, L_SHIFT, false));
        w.handle(key(origin, 7000, L_SHIFT, true));
        w.handle(key(origin, 7050, L_SHIFT, false));
        assert_eq!(w.handle(key(origin, 7200, L_SHIFT, true)), vec![ev("mark", true), ev("mark", false)]);
    }

    #[test]
    fn after_a_gap_a_stuck_key_pressed_again_is_a_new_press() {
        // Ctrl+Alt+Del: the secure desktop hides the key-ups. Back, Alt goes down again (the
        // keyboard says so); Ctrl and Delete are up.
        let origin = Instant::now();
        let back = Rc::new(Cell::new(false));
        let keyboard = back.clone();
        let mut w = worker(origin, move |vk| !keyboard.get() || vk == L_ALT, "Alt+Alt", false);
        w.handle(key(origin, 0, L_CTRL, true));
        w.handle(key(origin, 5, L_ALT, true));
        w.handle(key(origin, 10, DELETE, true));
        back.set(true);
        assert_eq!(w.handle(key(origin, 10_000, L_ALT, true)), vec![]);
        w.handle(key(origin, 10_050, L_ALT, false));
        assert_eq!(w.handle(key(origin, 10_200, L_ALT, true)), vec![ev("mark", true), ev("mark", false)]);
    }

    /// The literals of `modifier_for_vk` (compiled everywhere) are the Windows constants.
    #[cfg(windows)]
    #[test]
    fn vk_codes_match_the_windows_constants() {
        use windows::Win32::UI::Input::KeyboardAndMouse::*;
        for (vk, want) in [
            (VK_SHIFT, Mod::Shift),
            (VK_LSHIFT, Mod::Shift),
            (VK_RSHIFT, Mod::Shift),
            (VK_CONTROL, Mod::Ctrl),
            (VK_LCONTROL, Mod::Ctrl),
            (VK_RCONTROL, Mod::Ctrl),
            (VK_MENU, Mod::Alt),
            (VK_LMENU, Mod::Alt),
            (VK_RMENU, Mod::Alt),
            (VK_LWIN, Mod::Cmd),
            (VK_RWIN, Mod::Cmd),
        ] {
            assert_eq!(modifier_for_vk(u32::from(vk.0)), Some(want), "{:#x}", vk.0);
        }
        for vk in [VK_A, VK_SPACE, VK_CAPITAL, VK_APPS, VK_F1] {
            assert_eq!(modifier_for_vk(u32::from(vk.0)), None, "{:#x}", vk.0);
        }
    }
}
