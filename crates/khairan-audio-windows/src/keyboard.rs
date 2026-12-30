//! What « Dicter ici » asks of Windows (`khairan_audio_common::insertion`, D-037): the window in front, whether it has a
//! password field, whether Windows lets this program type there, and the typing itself (`SendInput`).
//!
//! A password field is told by UI Automation, as to a screen reader, and by the style of the old edit controls.
//!
//! The pure parts are built and tested on every system; the calls are Windows only.

use std::time::{Duration, Instant};

use khairan_audio_common::insertion::Field;

/// The mark (`dwExtraInfo`) of the keys typed here: the watching of the shortcuts leaves them aside (`hotkeys.rs`).
pub(crate) const OUR_KEYS: usize = 0x4B_6861_6972;

/// What UI Automation says of the element that has the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Said {
    password: bool,
    keyboard: bool,
    /// A menu, a button, a tab: a letter runs something there, or is lost.
    command: bool,
    /// A page of Firefox rather than a field of it.
    firefox_page: bool,
}

/// `said`: `None` when there was no answer in time, or an error. `page` says what the field of a page of Firefox may be.
fn field_of(said: Option<Said>, page: impl FnOnce() -> Field) -> Field {
    match said {
        Some(Said { password: true, .. }) => Field::Password,
        Some(Said { keyboard: true, command: false, firefox_page, .. }) => {
            if firefox_page {
                page()
            } else {
                Field::Other
            }
        }
        // The browsers made from Chromium name their own window, without the keyboard, until they know what the page has.
        Some(_) | None => Field::Unknown,
    }
}

/// How long Firefox gets to tell what its page holds, once it was first asked.
const PAGE_TOLD: Duration = Duration::from_millis(700);
/// How long what was found in a page holds good.
const PAGE_KNOWN: Duration = Duration::from_secs(2);

/// A page that Firefox names in place of its field. It does so when it was never asked anything before the field got the
/// keyboard, and until another field gets it: the field may then be a password's, unless the page has none.
#[derive(Debug)]
struct Page {
    first_named: Instant,
    /// Whether it has a password field, and when that was found.
    looked: Option<(Instant, bool)>,
}

impl Page {
    fn new(now: Instant) -> Page {
        Page { first_named: now, looked: None }
    }

    /// `has_password` looks for a password field in the page; `None` when Firefox does not say.
    fn field(&mut self, now: Instant, has_password: impl FnOnce() -> Option<bool>) -> Field {
        if now.duration_since(self.first_named) < PAGE_TOLD {
            return Field::Unknown;
        }
        if self.looked.is_none_or(|(at, _)| now.duration_since(at) >= PAGE_KNOWN) {
            self.looked = has_password().map(|found| (now, found));
        }
        if matches!(self.looked, Some((_, false))) { Field::Other } else { Field::Unknown }
    }
}

/// Whether the style of a control of this class says that it is a password's (`ES_PASSWORD`): the bit means something else
/// in the other controls. « WindowsForms10.EDIT.app… », « TEdit », « RICHEDIT50W » are edit controls under another name.
fn is_edit(class: &str) -> bool {
    class.to_ascii_lowercase().contains("edit")
}

#[cfg(windows)]
pub(crate) use system::Keyboard;

#[cfg(windows)]
mod system {
    use std::cell::RefCell;
    use std::time::{Duration, Instant};

    use khairan_audio_common::insertion::{Field, InsertionSystem};
    use khairan_audio_common::log;
    use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND};
    use windows::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION};
    use windows::Win32::System::Variant::VARIANT;
    use windows::Win32::UI::Accessibility::{
        CUIAutomation8, IUIAutomation2, IUIAutomationCacheRequest, IUIAutomationCondition, IUIAutomationElement, TreeScope,
        TreeScope_Children, TreeScope_Descendants, UIA_ButtonControlTypeId, UIA_CONTROLTYPE_ID, UIA_CheckBoxControlTypeId,
        UIA_ControlTypePropertyId, UIA_DocumentControlTypeId, UIA_FrameworkIdPropertyId, UIA_HasKeyboardFocusPropertyId,
        UIA_HyperlinkControlTypeId, UIA_IsPasswordPropertyId, UIA_MenuBarControlTypeId, UIA_MenuControlTypeId, UIA_MenuItemControlTypeId,
        UIA_RadioButtonControlTypeId, UIA_SplitButtonControlTypeId, UIA_TabControlTypeId, UIA_TabItemControlTypeId,
        UIA_TitleBarControlTypeId, UIA_ToolBarControlTypeId,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, SendInput,
        VIRTUAL_KEY, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        ES_PASSWORD, GUITHREADINFO, GWL_STYLE, GetClassNameW, GetForegroundWindow, GetGUIThreadInfo, GetWindowLongPtrW,
        GetWindowThreadProcessId,
    };
    use windows::core::Result;

    use super::{OUR_KEYS, Page, Said, field_of, is_edit};

    /// How long UI Automation waits for the app in front, in milliseconds: it is asked again afterwards.
    const ANSWER_LIMIT_MS: u32 = 500;
    /// Where a letter runs something, or is lost.
    const COMMANDS: [UIA_CONTROLTYPE_ID; 12] = [
        UIA_ButtonControlTypeId,
        UIA_CheckBoxControlTypeId,
        UIA_HyperlinkControlTypeId,
        UIA_MenuBarControlTypeId,
        UIA_MenuControlTypeId,
        UIA_MenuItemControlTypeId,
        UIA_RadioButtonControlTypeId,
        UIA_SplitButtonControlTypeId,
        UIA_TabControlTypeId,
        UIA_TabItemControlTypeId,
        UIA_TitleBarControlTypeId,
        UIA_ToolBarControlTypeId,
    ];

    /// The keyboard and the windows of this computer.
    pub(crate) struct Keyboard {
        since: Instant,
        /// This program was itself opened as an administrator.
        elevated: bool,
    }

    impl Keyboard {
        #[expect(unsafe_code, reason = "GetCurrentProcess is a Win32 call with no safe wrapper")]
        pub(crate) fn new() -> Keyboard {
            // SAFETY: takes no argument; returns a constant that stands for this process and needs no closing.
            let own = unsafe { GetCurrentProcess() };
            Keyboard { since: Instant::now(), elevated: elevated(own).unwrap_or(false) }
        }
    }

    impl InsertionSystem for Keyboard {
        #[expect(unsafe_code, reason = "GetForegroundWindow is a Win32 call with no safe wrapper")]
        fn front(&self) -> Option<u64> {
            // SAFETY: takes no argument; returns a window handle, possibly null.
            let window = unsafe { GetForegroundWindow() };
            (!window.is_invalid()).then(|| window.0.addr() as u64)
        }

        fn field(&self) -> Field {
            if has_password_style() { Field::Password } else { ASKING.with(|a| a.as_ref().map_or(Field::Unknown, Asking::field)) }
        }

        /// Windows drops in silence what an ordinary program types into the window of an administrator's: when it does not
        /// say whose window it is, the text goes to a note.
        fn may_type_into(&self, window: u64) -> bool {
            self.elevated || matches!(window_elevated(window), Ok(false))
        }

        fn modifiers_down(&self) -> bool {
            [VK_SHIFT, VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN].into_iter().any(is_down)
        }

        #[expect(unsafe_code, reason = "SendInput is a Win32 call with no safe wrapper")]
        fn type_text(&self, units: &[u16]) -> usize {
            let keys: Vec<INPUT> = units.iter().flat_map(|&unit| [key(unit, false), key(unit, true)]).collect();
            // SAFETY: `keys` is a slice of whole INPUT structures, which the call only reads, given with the size of one.
            let taken = unsafe { SendInput(&keys, size::<INPUT>().cast_signed()) };
            // A character is there from its key going down on.
            usize::try_from(taken).unwrap_or(0).div_ceil(2)
        }

        fn now(&self) -> Duration {
            self.since.elapsed()
        }

        fn pause(&self, how_long: Duration) {
            std::thread::sleep(how_long);
        }
    }

    /// The size that Windows asks for beside a structure; one it does not know (0) makes the call fail.
    fn size<T>() -> u32 {
        u32::try_from(size_of::<T>()).unwrap_or(0)
    }

    /// A character as a key of its own, whatever the layout of the keyboard.
    fn key(unit: u16, up: bool) -> INPUT {
        let flags = KEYEVENTF_UNICODE | if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) };
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(0), wScan: unit, dwFlags: flags, time: 0, dwExtraInfo: OUR_KEYS } },
        }
    }

    #[expect(unsafe_code, reason = "GetAsyncKeyState is a Win32 call with no safe wrapper")]
    fn is_down(key: VIRTUAL_KEY) -> bool {
        // SAFETY: takes a plain virtual-key code and only reads the state of the keyboard. The high bit (a negative value) is
        // « down ».
        unsafe { GetAsyncKeyState(i32::from(key.0)) < 0 }
    }

    /// The control that has the keyboard in the window in front is an edit control with the style of a password's.
    #[expect(unsafe_code, reason = "the window functions of user32 have no safe wrapper")]
    fn has_password_style() -> bool {
        let mut info = GUITHREADINFO { cbSize: size::<GUITHREADINFO>(), ..Default::default() };
        // SAFETY: `info` is a writable GUITHREADINFO of this frame, with its size in `cbSize`. Thread 0: the one in front.
        if unsafe { GetGUIThreadInfo(0, &mut info) }.is_err() || info.hwndFocus.is_invalid() {
            return false;
        }
        let mut class = [0u16; 128];
        // SAFETY: `class` is a writable buffer of this frame, of which the call writes at most the length. A window that is gone
        // makes it fail (0): a handle is not a pointer in this process.
        let length = unsafe { GetClassNameW(info.hwndFocus, &mut class) };
        let class = String::from_utf16_lossy(&class[..usize::try_from(length).unwrap_or(0).min(class.len())]);
        // SAFETY: takes a handle, valid or stale, and a plain value; it reads a number that Windows keeps with the window.
        let style = unsafe { GetWindowLongPtrW(info.hwndFocus, GWL_STYLE) };
        is_edit(&class) && style & ES_PASSWORD as isize != 0
    }

    /// UI Automation, and what it is asked.
    struct Asking {
        automation: IUIAutomation2,
        /// What to bring back with the element that has the keyboard.
        wanted: IUIAutomationCacheRequest,
        password: IUIAutomationCondition,
        anything: IUIAutomationCondition,
        page: RefCell<Option<(IUIAutomationElement, Page)>>,
    }

    thread_local! {
        /// Made with the first question, on the thread that types: an object of COM stays with its thread.
        static ASKING: Option<Asking> = Asking::new().inspect_err(|e| log::warn(&format!("UI Automation unavailable: {e}"))).ok();
    }

    #[expect(unsafe_code, reason = "UI Automation is only reachable through COM")]
    impl Asking {
        fn new() -> Result<Asking> {
            let _ = wasapi::initialize_mta();
            // SAFETY: COM was initialized on this thread just above; the class has this interface since Windows 8.
            let automation: IUIAutomation2 = unsafe { CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER) }?;
            // SAFETY: a call to a live interface, on the thread that made it, with plain values. The same below.
            unsafe { automation.SetConnectionTimeout(ANSWER_LIMIT_MS) }?;
            // SAFETY: as above.
            unsafe { automation.SetTransactionTimeout(ANSWER_LIMIT_MS) }?;
            // SAFETY: as above.
            let wanted = unsafe { automation.CreateCacheRequest() }?;
            for property in [UIA_IsPasswordPropertyId, UIA_HasKeyboardFocusPropertyId, UIA_ControlTypePropertyId, UIA_FrameworkIdPropertyId]
            {
                // SAFETY: as above.
                unsafe { wanted.AddProperty(property) }?;
            }
            // SAFETY: as above; the value is read before the call returns.
            let password = unsafe { automation.CreatePropertyCondition(UIA_IsPasswordPropertyId, &VARIANT::from(true)) }?;
            // SAFETY: as above.
            let anything = unsafe { automation.CreateTrueCondition() }?;
            Ok(Asking { automation, wanted, password, anything, page: RefCell::new(None) })
        }

        /// What has the keyboard.
        fn field(&self) -> Field {
            // SAFETY: a call to live interfaces, on the thread that made them, where COM is initialized.
            let element = unsafe { self.automation.GetFocusedElementBuildCache(&self.wanted) }.ok();
            field_of(element.as_ref().and_then(|e| said(e).ok()), || element.as_ref().map_or(Field::Unknown, |e| self.in_page(e)))
        }

        /// What the field of a page of Firefox may be.
        fn in_page(&self, named: &IUIAutomationElement) -> Field {
            let now = Instant::now();
            let mut known = self.page.borrow_mut();
            // SAFETY: as for `field`.
            let same =
                known.as_ref().is_some_and(|(page, _)| unsafe { self.automation.CompareElements(page, named) }.is_ok_and(|b| b.as_bool()));
            if !same {
                *known = None;
            }
            let (page, look) = known.get_or_insert_with(|| (named.clone(), Page::new(now)));
            // Without anything in it, the page is not told yet.
            look.field(now, || {
                if has(page, TreeScope_Children, &self.anything)? { has(page, TreeScope_Descendants, &self.password) } else { None }
            })
        }
    }

    /// What came with an element.
    #[expect(unsafe_code, reason = "UI Automation is only reachable through COM")]
    fn said(element: &IUIAutomationElement) -> Result<Said> {
        // SAFETY: a call to a live interface, on the thread that got it. The same below.
        let password = unsafe { element.CachedIsPassword() }?.as_bool();
        // SAFETY: as above.
        let keyboard = unsafe { element.CachedHasKeyboardFocus() }?.as_bool();
        // SAFETY: as above.
        let kind = unsafe { element.CachedControlType() }?;
        // SAFETY: as above.
        let framework = unsafe { element.CachedFrameworkId() }?;
        let firefox_page = kind == UIA_DocumentControlTypeId && framework == "Gecko";
        Ok(Said { password, keyboard, command: COMMANDS.contains(&kind), firefox_page })
    }

    /// Whether `page` has such an element; `None` when the app does not say.
    #[expect(unsafe_code, reason = "UI Automation is only reachable through COM")]
    fn has(page: &IUIAutomationElement, scope: TreeScope, such: &IUIAutomationCondition) -> Option<bool> {
        // SAFETY: a call to live interfaces, on the thread that got them, with a plain value.
        match unsafe { page.FindFirst(scope, such) } {
            Ok(_) => Some(true),
            // « Nothing found » is no failure.
            Err(e) if e.code().is_ok() => Some(false),
            Err(_) => None,
        }
    }

    /// A handle closed with its owner.
    struct Owned(HANDLE);

    impl Drop for Owned {
        #[expect(unsafe_code, reason = "CloseHandle is a Win32 call with no safe wrapper")]
        fn drop(&mut self) {
            // SAFETY: the handle was opened by the call that made this value, and is closed here only.
            let _ = unsafe { CloseHandle(self.0) };
        }
    }

    /// Whether the program of a window was opened as an administrator.
    #[expect(unsafe_code, reason = "the process functions of kernel32 have no safe wrapper")]
    fn window_elevated(window: u64) -> Result<bool> {
        let window = HWND(std::ptr::without_provenance_mut(usize::try_from(window).unwrap_or(0)));
        let mut pid = 0;
        // SAFETY: `pid` is a writable u32 of this frame; a window that is gone leaves it at 0, which opens nothing.
        unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
        // SAFETY: takes plain values; the handle it returns is closed by `Owned`.
        let process = Owned(unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }?);
        elevated(process.0)
    }

    #[expect(unsafe_code, reason = "the token functions of advapi32 have no safe wrapper")]
    fn elevated(process: HANDLE) -> Result<bool> {
        let mut token = HANDLE::default();
        // SAFETY: `process` is open; `token` is a writable handle of this frame, closed by `Owned`.
        unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) }?;
        let token = Owned(token);
        let (mut said, mut length) = (TOKEN_ELEVATION::default(), 0);
        // SAFETY: `said` is the structure that `TokenElevation` stands for, writable and given with its size; `length` is a
        // writable u32 of this frame.
        unsafe { GetTokenInformation(token.0, TokenElevation, Some((&raw mut said).cast()), size::<TOKEN_ELEVATION>(), &mut length) }?;
        Ok(said.TokenIsElevated != 0)
    }

    /// No key is pressed here: a test must not write into what its user has in front.
    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn a_window_that_is_gone_is_not_typed_into_by_an_ordinary_program() {
            let ordinary = Keyboard { since: Instant::now(), elevated: false };
            assert!(!ordinary.may_type_into(0));
        }

        #[test]
        fn a_character_is_a_key_pressed_then_let_go_with_our_mark() {
            for (up, flags) in [(false, KEYEVENTF_UNICODE), (true, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP)] {
                let input = key(0x00E9, up);
                assert_eq!(input.r#type, INPUT_KEYBOARD);
                // SAFETY: `key` writes the keyboard's part of the union, as its type says.
                #[expect(unsafe_code, reason = "reads back the union that SendInput takes")]
                let ki = unsafe { input.Anonymous.ki };
                assert_eq!((ki.wVk, ki.wScan, ki.dwFlags, ki.dwExtraInfo), (VIRTUAL_KEY(0), 0x00E9, flags, OUR_KEYS));
            }
        }

        /// The machines of CI may have nothing in front: only that the question is answered, and in time.
        #[test]
        fn asking_what_has_the_keyboard_ends() {
            let since = Instant::now();
            let _ = Keyboard::new().field();
            assert!(since.elapsed() < Duration::from_secs(10), "{:?}", since.elapsed());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT_FIELD: Said = Said { password: false, keyboard: true, command: false, firefox_page: false };

    fn field(said: Said) -> Field {
        field_of(Some(said), || panic!("no page of Firefox: {said:?}"))
    }

    #[test]
    fn a_password_field_is_told_from_the_others() {
        assert_eq!(field(TEXT_FIELD), Field::Other);
        assert_eq!(field(Said { password: true, ..TEXT_FIELD }), Field::Password);
        // Never typed into, whatever else is said.
        assert_eq!(field(Said { password: true, keyboard: false, command: true, firefox_page: true }), Field::Password);
        // A browser that was never asked names its window first, then the field of the page.
        assert_eq!(field(Said { keyboard: false, ..TEXT_FIELD }), Field::Unknown);
        assert_eq!(field_of(None, || panic!("nothing was said")), Field::Unknown);
    }

    /// « Alt » gives the keyboard to the menus or to the buttons of a browser.
    #[test]
    fn a_menu_or_a_button_is_no_field() {
        assert_eq!(field(Said { command: true, ..TEXT_FIELD }), Field::Unknown);
    }

    #[test]
    fn a_page_of_firefox_is_typed_into_only_when_it_has_no_password_field() {
        let page = Said { firefox_page: true, ..TEXT_FIELD };
        assert_eq!(field_of(Some(page), || Field::Other), Field::Other);
        assert_eq!(field_of(Some(page), || Field::Unknown), Field::Unknown);

        let named = Instant::now();
        let after = |ms| named + Duration::from_millis(ms);
        let unasked = || panic!("not looked for");
        for (found, field) in [(false, Field::Other), (true, Field::Unknown)] {
            let mut page = Page::new(named);
            // Firefox has not told yet what the page holds: an empty page proves nothing.
            assert_eq!(page.field(named, unasked), Field::Unknown);
            assert_eq!(page.field(after(699), unasked), Field::Unknown);
            assert_eq!(page.field(after(700), || None), Field::Unknown);
            assert_eq!(page.field(after(720), || Some(found)), field);
            // Looked for again only after a while: a long text asks at each piece.
            assert_eq!(page.field(after(2700), unasked), field);
            assert_eq!(page.field(after(2720), || Some(!found)), if found { Field::Other } else { Field::Unknown });
        }
    }

    #[test]
    fn the_style_of_a_password_is_read_on_edit_controls_only() {
        for class in ["Edit", "WindowsForms10.EDIT.app.0.141b42a_r9_ad1", "TEdit", "RICHEDIT50W"] {
            assert!(is_edit(class), "{class}");
        }
        for class in ["", "Button", "Chrome_WidgetWin_1", "ConsoleWindowClass", "SysListView32"] {
            assert!(!is_edit(class), "{class}");
        }
    }
}
