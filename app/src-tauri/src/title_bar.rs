//! The title bar that Windows draws above the main window, in the colour where the app's own frame starts: the window
//! is then of one piece, in every colour theme. It stays the bar of Windows, with its buttons, its menu of layouts and
//! what a double-click does there.
//!
//! Windows 11 takes any colour. Windows 10 knows a light bar and a dark one: it is asked for the dark one, since the
//! frame is dark in every theme, light or dark, and told to draw it at once. The page leaves out what would show where
//! the bar ends (`html.title-bar-above`, `app.css`).

/// `--side-1` of each colour theme (`app/ui/src/app.css`), light then dark: the colour where the frame starts.
const FRAMES: &[(&str, u32, u32)] = &[
    ("steno", 0x123c2f, 0x0d1c17),
    ("ocean", 0x0a2435, 0x041e2e),
    ("lagoon", 0x042827, 0x002120),
    ("forest", 0x122617, 0x0f2314),
    ("olive", 0x23240f, 0x1e1f0b),
    ("sand", 0x291f18, 0x231a13),
    ("terracotta", 0x321e15, 0x2a170e),
    ("peony", 0x331924, 0x2e141e),
    ("dusk", 0x132038, 0x0f1c34),
    ("amethyst", 0x291d37, 0x251932),
    ("graphite", 0x202225, 0x1c1e21),
    ("contrast", 0x000000, 0x000000),
    ("midnight", 0x0a0a0a, 0x000000),
];

/// The colour where the frame starts in a colour theme (`profile.color_theme`), as 0xRRGGBB.
fn frame(theme: &str, dark: bool) -> u32 {
    let (_, light, night) = FRAMES.iter().find(|(id, ..)| *id == theme).unwrap_or(&FRAMES[0]);
    if dark { *night } else { *light }
}

/// The colour as Windows writes it (`COLORREF`): 0x00BBGGRR.
fn colorref(rgb: u32) -> u32 {
    rgb.swap_bytes() >> 8
}

#[cfg(windows)]
pub(crate) use native::{dress, follow, on_window_event};

#[cfg(windows)]
mod native {
    use std::sync::Mutex;
    use tauri::window::Color;
    use tauri::{AppHandle, Manager, Theme, WebviewWindow, Window, WindowEvent};
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::Graphics::Dwm::{DWMWA_CAPTION_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
    use windows_sys::Win32::UI::Controls::{SetWindowThemeAttribute, WTA_NONCLIENT, WTA_OPTIONS, WTNCA_NODRAWCAPTION, WTNCA_NODRAWICON};
    use windows_sys::Win32::UI::WindowsAndMessaging::{DefWindowProcW, GetForegroundWindow, WM_NCACTIVATE};

    /// The colour theme last applied (`profile.color_theme`).
    static THEME: Mutex<String> = Mutex::new(String::new());

    /// The settings name this colour theme: the main window takes its colour, if there is one, and the next ones too.
    pub(crate) fn follow(app: &AppHandle, theme: &str) {
        theme.clone_into(&mut THEME.lock().unwrap_or_else(|e| e.into_inner()));
        if let Some(window) = app.get_webview_window("main") {
            dress(&window);
        }
    }

    /// The bar follows the main window, light or dark. It is painted again as the window comes to the front: at any
    /// change of the settings of Windows, Tauri gives it back the colours of the window's theme, light ones by day.
    pub(crate) fn on_window_event(window: &Window, event: &WindowEvent) {
        if window.label() != "main" {
            return;
        }
        let Some(window) = window.get_webview_window("main") else { return };
        match event {
            WindowEvent::ThemeChanged(_) => dress(&window),
            WindowEvent::Focused(true) => paint(&window),
            _ => {}
        }
    }

    /// Gives the main window, new or whose theme changed, the colour of its frame: the bar, and what is seen of the
    /// window before its page is drawn.
    pub(crate) fn dress(window: &WebviewWindow) {
        let [_, r, g, b] = colour(window).to_be_bytes();
        if let Err(e) = window.set_background_color(Some(Color(r, g, b, 255))) {
            tracing::warn!("window colour: {e}");
        }
        paint(window);
    }

    fn paint(window: &WebviewWindow) {
        let Ok(hwnd) = window.hwnd() else { return };
        let colour = colour(window);
        set(hwnd.0, DWMWA_USE_IMMERSIVE_DARK_MODE, 1);
        let takes_a_colour = set(hwnd.0, DWMWA_CAPTION_COLOR, super::colorref(colour));
        without_title(hwnd.0);
        if !takes_a_colour {
            let bar = window.clone();
            let _ = window.run_on_main_thread(move || draw_again(&bar));
        }
    }

    /// Windows 10 draws the bar as it was asked to only the next time that the window comes to the front or leaves it. It is
    /// told of both, one after the other, and ends as it was. The window's own procedure is left out, as Tauri does for its
    /// themes: the app would take it for a real change.
    #[expect(unsafe_code, reason = "Tauri draws the title bar again for its own themes only")]
    fn draw_again(window: &WebviewWindow) {
        let Ok(hwnd) = window.hwnd() else { return };
        // SAFETY: takes nothing, and answers with a window or none.
        let in_front = unsafe { GetForegroundWindow() } == hwnd.0;
        for active in [!in_front, in_front] {
            // SAFETY: on the thread of the window, which is there. This message carries no pointer.
            let _ = unsafe { DefWindowProcW(hwnd.0, WM_NCACTIVATE, usize::from(active), 0) };
        }
    }

    fn colour(window: &WebviewWindow) -> u32 {
        let dark = window.theme().is_ok_and(|theme| theme == Theme::Dark);
        super::frame(&THEME.lock().unwrap_or_else(|e| e.into_inner()), dark)
    }

    /// Sets one attribute of the frame that Windows draws. One that this version of Windows does not know is refused
    /// (`false`), and nothing changes.
    #[expect(unsafe_code, reason = "Tauri does not give the title bar a colour")]
    fn set(hwnd: HWND, attribute: i32, value: u32) -> bool {
        let Ok(size) = u32::try_from(size_of_val(&value)) else { return false };
        // SAFETY: Windows reads the `size` bytes of `value`, which outlives the call, and checks the window and the attribute.
        let done = unsafe { DwmSetWindowAttribute(hwnd, attribute.cast_unsigned(), (&raw const value).cast(), size) };
        done >= 0
    }

    /// Neither icon nor name in the bar: the app shows both just below. The task bar keeps them.
    #[expect(unsafe_code, reason = "Tauri does not hide the icon and the name of the title bar")]
    fn without_title(hwnd: HWND) {
        let hidden = WTNCA_NODRAWCAPTION | WTNCA_NODRAWICON;
        let options = WTA_OPTIONS { dwFlags: hidden, dwMask: hidden };
        let Ok(size) = u32::try_from(size_of_val(&options)) else { return };
        // SAFETY: Windows reads `options`, of the type that goes with `WTA_NONCLIENT`, which outlives the call, and checks the window.
        let _ = unsafe { SetWindowThemeAttribute(hwnd, WTA_NONCLIENT, (&raw const options).cast(), size) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The colour themes of the interface (`COLOR_THEMES`), light then dark. Its own test compares them with `app.css`.
    fn themes() -> Vec<(&'static str, u32, u32)> {
        let theme = |text: &'static str| {
            let side = |scheme: &str| {
                let (_, colour) = text.split_once(&format!("{scheme}: {{ side: '#")).unwrap();
                u32::from_str_radix(&colour[..6], 16).unwrap()
            };
            (text.split('\'').next().unwrap(), side("light"), side("dark"))
        };
        include_str!("../../ui/src/lib/themes.ts").split("\n    id: '").skip(1).map(theme).collect()
    }

    #[test]
    fn the_bar_has_the_colour_where_the_frame_of_each_theme_starts() {
        assert_eq!(themes().len(), khairan_core::settings::COLOR_THEMES.len());
        for (id, light, dark) in themes() {
            assert_eq!((frame(id, false), frame(id, true)), (light, dark), "{id}");
        }
        assert_eq!(frame("", false), frame("steno", false), "before the settings are read");
    }

    #[test]
    fn windows_writes_blue_first() {
        assert_eq!(colorref(0x123c2f), 0x2f3c12);
    }
}
