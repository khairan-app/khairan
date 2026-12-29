//! AltGr is Ctrl+Alt to Windows. On a keyboard where AltGr and a key write a character (« ś » with S in Polish, « € »
//! with E in French), a shortcut made of Ctrl, Alt and this key would take its place, and whoever types would start a
//! meeting. Pressed with AltGr, the character is typed and the shortcut does nothing; pressed with the Alt key on the
//! left, it is the shortcut.

use tauri_plugin_global_shortcut::{Code, Modifiers, Shortcut};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyState, GetKeyboardLayout, HKL, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE,
    MAPVK_VK_TO_VSC, MapVirtualKeyExW, SendInput, ToUnicodeEx, VIRTUAL_KEY, VK_CAPITAL, VK_CONTROL, VK_LCONTROL, VK_LMENU, VK_MENU,
    VK_OEM_1, VK_OEM_2, VK_OEM_3, VK_OEM_4, VK_OEM_5, VK_OEM_6, VK_OEM_7, VK_OEM_COMMA, VK_OEM_MINUS, VK_OEM_PERIOD, VK_OEM_PLUS, VK_RMENU,
    VK_SPACE,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{GUITHREADINFO, GetGUIThreadInfo, GetWindowThreadProcessId};

/// The keys of this shortcut, just pressed, are those of a character that the user is typing with AltGr: it is typed,
/// since Windows gave these keys to the shortcut only.
pub(crate) fn typed_instead(shortcut: &Shortcut) -> bool {
    if shortcut.mods != Modifiers::CONTROL | Modifiers::ALT || left_alt_is_down() {
        return false;
    }
    let Some(written) = key(shortcut.key).and_then(|key| written(key, keyboard_in_front())) else { return false };
    write(&written);
    true
}

/// The key as Windows names it, among those that write something.
fn key(code: Code) -> Option<VIRTUAL_KEY> {
    Some(match code {
        Code::Space => VK_SPACE,
        Code::Equal => VK_OEM_PLUS,
        Code::Comma => VK_OEM_COMMA,
        Code::Minus => VK_OEM_MINUS,
        Code::Period => VK_OEM_PERIOD,
        Code::Semicolon => VK_OEM_1,
        Code::Slash => VK_OEM_2,
        Code::Backquote => VK_OEM_3,
        Code::BracketLeft => VK_OEM_4,
        Code::Backslash => VK_OEM_5,
        Code::BracketRight => VK_OEM_6,
        Code::Quote => VK_OEM_7,
        // « KeyS », « Digit0 »: Windows names these keys by their letter or digit.
        _ => {
            let name = code.to_string();
            let sign = name.strip_prefix("Key").or_else(|| name.strip_prefix("Digit"))?;
            let [sign] = sign.as_bytes() else { return None };
            VIRTUAL_KEY::from(*sign)
        }
    })
}

/// For `ToUnicodeEx`: leaves an accent already typed, which waits for its letter, as it is.
const NO_CHANGE: u32 = 1 << 2;

/// What this key writes with AltGr on this keyboard: `None` when nothing, an empty text for an accent that waits for
/// the next letter.
#[expect(unsafe_code, reason = "neither Tauri nor the standard library reads the user's keyboard")]
fn written(key: VIRTUAL_KEY, keyboard: HKL) -> Option<Vec<u16>> {
    let mut keys = [0u8; 256];
    for held in [VK_CONTROL, VK_LCONTROL, VK_MENU, VK_RMENU] {
        keys[usize::from(held)] = 0x80;
    }
    // SAFETY: takes no pointer.
    keys[usize::from(VK_CAPITAL)] = u8::from(unsafe { GetKeyState(i32::from(VK_CAPITAL)) } & 1 != 0);
    // SAFETY: takes no pointer; Windows checks the keyboard.
    let place = unsafe { MapVirtualKeyExW(u32::from(key), MAPVK_VK_TO_VSC, keyboard) };
    let mut text = [0u16; 8];
    // SAFETY: Windows reads the 256 keys and writes at most 8 units in `text`; it checks the keyboard.
    let written = unsafe { ToUnicodeEx(u32::from(key), place, keys.as_ptr(), text.as_mut_ptr(), 8, NO_CHANGE, keyboard) };
    match usize::try_from(written) {
        Ok(0) => None,
        // Ctrl and a letter without a character give a control code.
        Ok(n) if text[0] < 0x20 || n > text.len() => None,
        Ok(n) => Some(text[..n].to_vec()),
        Err(_) => Some(Vec::new()),
    }
}

/// The keyboard with which the user types: that of the window which takes the keys. It may be another program's than
/// the window in front, as the page of an app is.
#[expect(unsafe_code, reason = "neither Tauri nor the standard library knows the user's keyboard")]
fn keyboard_in_front() -> HKL {
    let mut front = GUITHREADINFO { cbSize: u32::try_from(size_of::<GUITHREADINFO>()).unwrap_or(0), ..Default::default() };
    // SAFETY: Windows writes in `front`, whose size it is given, and leaves it when there is nothing to say.
    let _ = unsafe { GetGUIThreadInfo(0, &raw mut front) };
    // SAFETY: Windows checks the window; the null pointer says that its process is not wanted.
    let thread = unsafe { GetWindowThreadProcessId(front.hwndFocus, std::ptr::null_mut()) };
    // SAFETY: takes no pointer. No thread stands for this one.
    let keyboard = unsafe { GetKeyboardLayout(thread) };
    if keyboard.is_null() {
        // The old console tells the keyboard of nobody. SAFETY: takes no pointer.
        return unsafe { GetKeyboardLayout(0) };
    }
    keyboard
}

#[expect(unsafe_code, reason = "Tauri does not tell the two Alt keys apart")]
fn left_alt_is_down() -> bool {
    // SAFETY: takes no pointer.
    unsafe { GetAsyncKeyState(i32::from(VK_LMENU)) < 0 }
}

/// Types this text in the window in front, as an emoji picker does.
#[expect(unsafe_code, reason = "neither Tauri nor the standard library types text in another app")]
fn write(text: &[u16]) {
    let stroke = |unit: u16, flags: u32| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: 0, wScan: unit, dwFlags: KEYEVENTF_UNICODE | flags, time: 0, dwExtraInfo: 0 } },
    };
    let strokes: Vec<INPUT> = text.iter().flat_map(|unit| [stroke(*unit, 0), stroke(*unit, KEYEVENTF_KEYUP)]).collect();
    let (Ok(count), Ok(size)) = (u32::try_from(strokes.len()), i32::try_from(size_of::<INPUT>())) else { return };
    // SAFETY: Windows reads `count` strokes of `size` bytes each, which outlive the call.
    let sent = unsafe { SendInput(count, strokes.as_ptr(), size) };
    if sent != count {
        tracing::warn!("a character typed with AltGr was refused by the window in front");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use khairan_core::settings::{SHORTCUT_IDS, Shortcuts};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyboardLayoutList, LoadKeyboardLayoutW, UnloadKeyboardLayout, VK_E};

    /// What the keys of these letters write with AltGr on a keyboard of Windows, given by its number. The keyboard is
    /// then taken away again, unless the user has it.
    #[expect(unsafe_code, reason = "a keyboard that this computer may not have")]
    fn writes(number: &str, letters: &[VIRTUAL_KEY]) -> Vec<Option<String>> {
        let mut own = [std::ptr::null_mut(); 32];
        // SAFETY: Windows writes at most 32 keyboards in `own`.
        let known = unsafe { GetKeyboardLayoutList(32, own.as_mut_ptr()) };
        let number: Vec<u16> = number.encode_utf16().chain([0]).collect();
        // SAFETY: Windows reads `number` up to its zero.
        let keyboard = unsafe { LoadKeyboardLayoutW(number.as_ptr(), 0) };
        assert!(!keyboard.is_null());
        let text = letters.iter().map(|key| written(*key, keyboard).map(|text| String::from_utf16(&text).unwrap())).collect();
        if !own[..usize::try_from(known).unwrap()].contains(&keyboard) {
            // SAFETY: Windows checks the keyboard, loaded above.
            unsafe { UnloadKeyboardLayout(keyboard) };
        }
        text
    }

    /// The letters of the shortcuts that Khairan comes with.
    fn letters() -> Vec<VIRTUAL_KEY> {
        let shortcuts = Shortcuts::default();
        let keys = SHORTCUT_IDS.iter().filter_map(|(id, _)| shortcuts.get(id)?.strip_prefix("Ctrl+Alt+"));
        keys.filter(|key| key.len() == 1).map(|key| VIRTUAL_KEY::from(key.as_bytes()[0])).collect()
    }

    #[test]
    fn altgr_writes_its_characters_and_a_shortcut_keeps_its_keys_elsewhere() {
        let polish = writes("00000415", &b"SNC".map(VIRTUAL_KEY::from));
        assert_eq!(polish, ["ś", "ń", "ć"].map(|c| Some(c.into())));
        assert_eq!(letters().len(), 6);
        for number in ["0000040C", "00000409", "00000809"] {
            assert_eq!(writes(number, &letters()), vec![None; 6], "keyboard {number}");
        }
        assert_eq!(writes("0000040C", &[VK_E]), [Some("€".into())], "French, a letter that a user would choose");
    }

    #[test]
    fn the_keys_of_a_shortcut_have_the_names_of_windows() {
        let named = |text: &str| key(text.parse::<Shortcut>().unwrap().key);
        assert_eq!(named("Control+Alt+S"), Some(VIRTUAL_KEY::from(b'S')));
        assert_eq!(named("Control+Alt+0"), Some(VIRTUAL_KEY::from(b'0')));
        assert_eq!(named("Control+Alt+Space"), Some(VK_SPACE));
        assert_eq!(named("Control+Alt+F5"), None);
        assert_eq!(key(Code::KeyboardLayoutSelect), None);
    }
}
