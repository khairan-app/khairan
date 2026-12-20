//! Double-press shortcuts (`hotkeys` command, `docs/contracts.md` §2) on X11: a worker thread
//! listens to XInput2 raw key events, which are delivered to every client whichever window has
//! the focus and without grabbing anything (a key is never swallowed). Keys are watched only
//! while there is a binding: the worker starts with the first one and lets go of the X server
//! when the list empties. Wayland sessions are never watched, even with XWayland.
//!
//! Privacy: key codes and keysyms stay in this module. Only the binding ids leave it, and the
//! log holds nothing but `hotkey <id> pressed`.

use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::xinput::{self, ConnectionExt as _, XIEventMask};
use x11rb::protocol::xproto::{AtomEnum, ClientMessageEvent, ConnectionExt as _, CreateWindowAux, EventMask, Window, WindowClass};
use x11rb::rust_connection::RustConnection;

use khairan_audio_common::hotkeys::{self, HotkeyBinding, KeyInput, Matcher, Mod};
use khairan_audio_common::log;
use khairan_audio_common::protocol::Outgoing;

/// `XIAllMasterDevices`: the virtual core devices, whatever physical keyboard is used.
const ALL_MASTER_DEVICES: xinput::DeviceId = 1;
/// Wait before looking for an X server again (none yet, or its connection broke).
const RETRY: Duration = Duration::from_secs(10);

/// The X keysyms of the modifier keys, side-agnostic. `0xffe7/0xffe8` (Meta) count as Alt.
pub(crate) fn modifier_for_keysym(keysym: u32) -> Option<Mod> {
    match keysym {
        0xffe1 | 0xffe2 => Some(Mod::Shift),
        0xffe3 | 0xffe4 => Some(Mod::Ctrl),
        0xffe7..=0xffea => Some(Mod::Alt),
        0xffeb | 0xffec => Some(Mod::Cmd),
        _ => None,
    }
}

/// The shared key tracker (left and right as one modifier, auto-repeat ignored: R7), with the
/// server's keycode → modifier map.
#[derive(Default)]
struct KeyTracker {
    modifiers: HashMap<u8, Mod>,
    keys: hotkeys::KeyTracker<u8>,
}

impl KeyTracker {
    /// Replaces the keycode → modifier map (the keyboard layout changed). Returns the modifiers
    /// that were down: the caller releases them in the matcher, which would keep them down.
    fn set_map(&mut self, modifiers: HashMap<u8, Mod>) -> Vec<Mod> {
        self.modifiers = modifiers;
        self.keys.clear()
    }

    fn input(&mut self, keycode: u8, pressed: bool) -> Option<KeyInput> {
        self.keys.input(keycode, self.modifiers.get(&keycode).copied(), pressed)
    }
}

/// What `update` and the worker share.
struct State {
    matcher: Matcher,
    /// The worker thread was started (with the first binding). It lives as long as the process.
    started: bool,
    /// Wakes the worker's event loop, which then lets go of the X server if there is no binding
    /// left. Set by the worker while it is connected.
    wake: Option<Box<dyn Fn() + Send>>,
}

/// The state and the signal of its changes. Locks are held for a few instructions only.
struct Shared {
    state: Mutex<State>,
    changed: Condvar,
}

fn lock(shared: &Shared) -> MutexGuard<'_, State> {
    shared.state.lock().unwrap_or_else(|e| e.into_inner())
}

/// Starts the worker thread.
type Spawn = Box<dyn Fn(Arc<Shared>) + Send>;

/// A Wayland session: XWayland may be there (`DISPLAY` set) but it sees keys only while an X11
/// window has the focus, so nothing is watched. Takes the values of `WAYLAND_DISPLAY` and
/// `XDG_SESSION_TYPE`.
fn wayland_session(wayland_display: Option<&str>, session_type: Option<&str>) -> bool {
    wayland_display.is_some_and(|d| !d.is_empty()) || session_type.is_some_and(|t| t.eq_ignore_ascii_case("wayland"))
}

/// XInput 2.1 and later deliver raw events whatever the grabs (a window manager grabs the keyboard
/// during Alt+Tab); 2.0 sends them to the grabbing client only.
fn raw_events_supported(major: u16, minor: u16) -> bool {
    major > 2 || (major == 2 && minor >= 1)
}

/// Why nothing is watched.
enum Unavailable {
    Wayland,
    NoServer,
    NoXInput,
}

impl Unavailable {
    fn text(&self) -> &'static str {
        match self {
            Unavailable::Wayland => "hotkeys unavailable: Wayland session",
            Unavailable::NoServer => "hotkeys unavailable: no X server",
            Unavailable::NoXInput => "hotkeys unavailable: XInput 2.1 missing",
        }
    }
}

/// Emits events while the caller still holds the state lock, so a `pressed` can never be sent
/// after the `released` of a later `update` (lock order: state, then stdout).
fn emit(events: Vec<(String, bool)>) {
    for (id, pressed) in events {
        if pressed {
            log::info(&format!("hotkey {id} pressed"));
        }
        log::send(&Outgoing::Hotkey { id, pressed });
    }
}

/// Watches the double-press shortcuts. Nothing runs before the first binding.
pub(crate) struct Hotkeys {
    shared: Arc<Shared>,
    spawn: Spawn,
}

impl Hotkeys {
    pub(crate) fn new() -> Hotkeys {
        Hotkeys::with_spawn(Box::new(spawn_worker))
    }

    fn with_spawn(spawn: Spawn) -> Hotkeys {
        let state = State { matcher: Matcher::new(vec![]), started: false, wake: None };
        Hotkeys { shared: Arc::new(Shared { state: Mutex::new(state), changed: Condvar::new() }), spawn }
    }

    /// Replaces the bindings. A hold hotkey still held is released first (never stuck on). The
    /// first binding starts the worker; without any, the worker lets go of the X server.
    pub(crate) fn update(&self, bindings: Vec<HotkeyBinding>) {
        let mut state = lock(&self.shared);
        emit(state.matcher.release_all());
        state.matcher = Matcher::new(bindings);
        if state.matcher.is_empty() {
            if let Some(wake) = &state.wake {
                wake();
            }
        } else if !state.started {
            state.started = true;
            (self.spawn)(self.shared.clone());
        }
        self.shared.changed.notify_all();
    }
}

fn spawn_worker(shared: Arc<Shared>) {
    let spawned = std::thread::Builder::new().name("hotkeys".into()).spawn(move || run(&shared));
    if let Err(e) = spawned {
        log::warn(&format!("hotkeys unavailable: {e}"));
    }
}

fn run(shared: &Shared) {
    // The session does not change while the process runs: a Wayland session or the lack of a
    // display is reported once, and the worker ends.
    let env = |name| std::env::var(name).ok();
    if wayland_session(env("WAYLAND_DISPLAY").as_deref(), env("XDG_SESSION_TYPE").as_deref()) {
        log::info(Unavailable::Wayland.text());
        return;
    }
    if std::env::var_os("DISPLAY").is_none() {
        log::info(Unavailable::NoServer.text());
        return;
    }
    let mut reported = false;
    loop {
        // Nothing to watch: no connection, no retry.
        drop(shared.changed.wait_while(lock(shared), |s| s.matcher.is_empty()).unwrap_or_else(|e| e.into_inner()));
        let result = watch(shared);
        // The connection is gone (dropped with the last reference, held by `wake`): let go of any
        // hold.
        let mut state = lock(shared);
        state.wake = None;
        emit(state.matcher.release_all());
        if let Err(why) = result {
            if !reported {
                reported = true;
                log::info(why.text());
            }
            // Look for the server again later, or never if the bindings go first.
            drop(shared.changed.wait_timeout_while(state, RETRY, |s| !s.matcher.is_empty()).unwrap_or_else(|e| e.into_inner()));
        }
    }
}

/// The server refused the XInput request: it has no XInput2.
fn no_xinput<E>(_: E) -> Unavailable {
    Unavailable::NoXInput
}

/// The reason of a failed X call is not worth keeping.
fn lost<E>(_: E) -> Unavailable {
    Unavailable::NoServer
}

/// Sends an event to the worker's own window: its event loop wakes up.
fn wake(conn: &RustConnection, window: Window) {
    let event = ClientMessageEvent::new(32, window, AtomEnum::NONE, [0u32; 5]);
    // A broken connection ends the worker's loop anyway.
    let _ = conn.send_event(false, window, EventMask::NO_EVENT, event);
    let _ = conn.flush();
}

/// Connects and feeds the matcher until there is no binding left (`Ok`) or the connection
/// breaks (`Err`: the reason nothing is, or no longer, watched).
fn watch(shared: &Shared) -> Result<(), Unavailable> {
    let (conn, screen) = x11rb::connect(None).map_err(lost)?;
    let conn = Arc::new(conn);
    let root = conn.setup().roots.get(screen).ok_or(Unavailable::NoServer)?.root;
    // Ask for 2.2: the server answers with the version it supports.
    let version = conn.xinput_xi_query_version(2, 2).map_err(lost)?.reply().map_err(no_xinput)?;
    if !raw_events_supported(version.major_version, version.minor_version) {
        return Err(Unavailable::NoXInput);
    }
    // An unmapped input-only window: an event sent to it with no mask reaches this client only,
    // which is how `update` wakes the loop below.
    let window = conn.generate_id().map_err(lost)?;
    conn.create_window(0, window, root, 0, 0, 1, 1, 0, WindowClass::INPUT_ONLY, 0, &CreateWindowAux::new())
        .map_err(lost)?
        .check()
        .map_err(lost)?;
    let mask = XIEventMask::RAW_KEY_PRESS | XIEventMask::RAW_KEY_RELEASE;
    conn.xinput_xi_select_events(root, &[xinput::EventMask { deviceid: ALL_MASTER_DEVICES, mask: vec![mask] }])
        .map_err(lost)?
        .check()
        .map_err(lost)?;

    let mut tracker = KeyTracker::default();
    let _ = tracker.set_map(keyboard_map(&conn).map_err(lost)?);
    {
        let mut state = lock(shared);
        if state.matcher.is_empty() {
            return Ok(());
        }
        let waker = conn.clone();
        state.wake = Some(Box::new(move || wake(&waker, window)));
    }
    let origin = Instant::now();
    loop {
        let (keycode, pressed) = match conn.wait_for_event().map_err(lost)? {
            Event::XinputRawKeyPress(e) => (e.detail, true),
            Event::XinputRawKeyRelease(e) => (e.detail, false),
            Event::ClientMessage(e) if e.window == window => {
                if lock(shared).matcher.is_empty() {
                    return Ok(());
                }
                continue;
            }
            Event::MappingNotify(_) => {
                let held = tracker.set_map(keyboard_map(&conn).map_err(lost)?);
                let at_ms = elapsed_ms(origin);
                let mut state = lock(shared);
                for m in held {
                    emit(state.matcher.feed(KeyInput::Up(m), at_ms));
                }
                continue;
            }
            _ => continue,
        };
        let Ok(keycode) = u8::try_from(keycode) else { continue };
        let Some(input) = tracker.input(keycode, pressed) else { continue };
        let mut state = lock(shared);
        emit(state.matcher.feed(input, elapsed_ms(origin)));
    }
}

fn elapsed_ms(origin: Instant) -> u64 {
    u64::try_from(origin.elapsed().as_millis()).unwrap_or(u64::MAX)
}

/// Which keycodes are modifiers, from the server's keyboard mapping.
fn keyboard_map(conn: &RustConnection) -> Result<HashMap<u8, Mod>, x11rb::errors::ReplyError> {
    let setup = conn.setup();
    let (min, max) = (setup.min_keycode, setup.max_keycode);
    let reply = conn.get_keyboard_mapping(min, max - min + 1)?.reply()?;
    let per_code = usize::from(reply.keysyms_per_keycode).max(1);
    let mut map = HashMap::new();
    for (i, syms) in reply.keysyms.chunks(per_code).enumerate() {
        let Ok(offset) = u8::try_from(i) else { break };
        if let Some(m) = syms.iter().find_map(|&s| modifier_for_keysym(s)) {
            map.insert(min.saturating_add(offset), m);
        }
    }
    Ok(map)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    #[test]
    fn keysym_mapping() {
        for (sym, want) in [
            (0xffe1, Mod::Shift),
            (0xffe2, Mod::Shift),
            (0xffe3, Mod::Ctrl),
            (0xffe4, Mod::Ctrl),
            (0xffe9, Mod::Alt),
            (0xffea, Mod::Alt),
            (0xffe7, Mod::Alt),
            (0xffe8, Mod::Alt),
            (0xffeb, Mod::Cmd),
            (0xffec, Mod::Cmd),
        ] {
            assert_eq!(modifier_for_keysym(sym), Some(want), "{sym:#x}");
        }
        for sym in [0x0061, 0xffe5, 0xffed, 0xff0d, 0] {
            assert_eq!(modifier_for_keysym(sym), None, "{sym:#x}");
        }
    }

    fn tracker() -> KeyTracker {
        let mut t = KeyTracker::default();
        t.set_map(HashMap::from([(50, Mod::Shift), (62, Mod::Shift), (64, Mod::Alt)]));
        t
    }

    #[test]
    fn a_wayland_session_is_not_watched() {
        assert!(wayland_session(Some("wayland-0"), None));
        assert!(wayland_session(None, Some("wayland")));
        assert!(wayland_session(Some(""), Some("Wayland")));
        assert!(!wayland_session(None, None));
        assert!(!wayland_session(Some(""), Some("x11")));
        assert!(!wayland_session(None, Some("tty")));
    }

    #[test]
    fn raw_events_need_xinput_2_1() {
        assert!(!raw_events_supported(2, 0));
        assert!(!raw_events_supported(1, 9));
        assert!(raw_events_supported(2, 1));
        assert!(raw_events_supported(2, 2));
        assert!(raw_events_supported(3, 0));
    }

    fn binding(id: &str, keys: &str) -> HotkeyBinding {
        HotkeyBinding::parse(id, keys, false).unwrap()
    }

    #[test]
    fn the_worker_starts_with_the_first_binding_and_lets_go_without_any() {
        let spawned = Arc::new(AtomicUsize::new(0));
        let counter = spawned.clone();
        let hotkeys = Hotkeys::with_spawn(Box::new(move |_| {
            counter.fetch_add(1, Ordering::SeqCst);
        }));
        // No binding: no worker, so no X connection, no log line and no retry.
        hotkeys.update(vec![]);
        hotkeys.update(vec![]);
        assert_eq!(spawned.load(Ordering::SeqCst), 0);
        hotkeys.update(vec![binding("mark", "Alt+Alt")]);
        hotkeys.update(vec![binding("mark", "Shift+Shift")]);
        assert_eq!(spawned.load(Ordering::SeqCst), 1);

        // Once connected, the worker leaves a way to wake it: an empty list uses it, a new list
        // does not, and the worker keeps it until it lets go of the X server.
        let woken = Arc::new(AtomicUsize::new(0));
        let counter = woken.clone();
        lock(&hotkeys.shared).wake = Some(Box::new(move || {
            counter.fetch_add(1, Ordering::SeqCst);
        }));
        hotkeys.update(vec![binding("mark", "Alt+Alt")]);
        assert_eq!(woken.load(Ordering::SeqCst), 0);
        hotkeys.update(vec![]);
        hotkeys.update(vec![binding("mark", "Alt+Alt")]);
        hotkeys.update(vec![]);
        assert_eq!(woken.load(Ordering::SeqCst), 2);
        assert_eq!(spawned.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn a_new_map_reports_the_modifiers_still_held() {
        let mut t = tracker();
        t.input(50, true);
        t.input(62, true);
        t.input(64, true);
        t.input(38, true);
        let mut held = t.set_map(HashMap::new());
        held.sort();
        assert_eq!(held, vec![Mod::Alt, Mod::Shift]);
        assert_eq!(t.set_map(HashMap::new()), vec![]);
        assert_eq!(t.input(50, true), Some(KeyInput::Other));
    }
}
