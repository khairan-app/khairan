//! The screen under the pointer, and where a window goes on it.
//!
//! macOS places everything in points, one plane for all the screens. Tauri gives each value in
//! pixels at a scale of its own: the main screen's for the pointer, each screen's for that screen,
//! and it divides a window's position by the scale of the screen the window is on. With screens of
//! different scales those pixels cannot be compared, so everything goes back to points here.
//! Elsewhere, the pixels are the system's own plane and are used as they are.

use tauri::{AppHandle, Monitor, PhysicalPosition, PhysicalSize, WebviewWindow};

/// A screen, in the unit windows are placed in: points on macOS, pixels elsewhere. On Windows,
/// without its task bar, which stays in front of the windows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Screen {
    pub(crate) origin: (f64, f64),
    pub(crate) size: (f64, f64),
    /// What a pixel of the interface (CSS) measures in that unit.
    pub(crate) scale: f64,
}

/// Where a window opened over the others goes: the screen under the pointer, else the one the window is on, and the
/// size it has there, in the interface's pixels.
pub(crate) fn under_pointer(app: &AppHandle, w: &WebviewWindow) -> Option<(Screen, (f64, f64))> {
    let on = pointed(app).or_else(|| w.current_monitor().ok().flatten().map(|m| screen(&m)))?;
    let declared = crate::windows::declared_size(app, w.label())?;
    // Elsewhere a window keeps the size it was made with ([`show`]).
    Some((on, if cfg!(windows) { fitting(on, declared) } else { declared }))
}

/// The declared size of a window, or what the screen holds of it: a larger text makes the windows larger on Windows, and
/// a laptop's screen may be too small for them.
fn fitting(on: Screen, (width, height): (f64, f64)) -> (f64, f64) {
    let most = |length: f64| length / on.scale - 2.0 * MARGIN;
    (width.min(most(on.size.0)), height.min(most(on.size.1)))
}

/// Between a window opened over the others and the edges of the screen, in the interface's pixels.
pub(crate) const MARGIN: f64 = 12.0;

/// How much larger than the screen draws it the user wants the text, 1 to 2.25 (Windows' settings, Accessibility).
/// WebView2 draws the whole page larger by as much: a window that keeps its size loses the end of its page.
#[cfg(windows)]
pub(crate) fn text_scale() -> f64 {
    ::windows::UI::ViewManagement::UISettings::new().and_then(|s| s.TextScaleFactor()).unwrap_or(1.0)
}

#[cfg(not(windows))]
pub(crate) fn text_scale() -> f64 {
    1.0
}

/// Shows a window of that size, in the interface's pixels, on the screen, its top-left corner at `at`, and gives it the
/// keyboard.
pub(crate) fn show(w: &WebviewWindow, screen: Screen, size: (f64, f64), at: (f64, f64)) {
    let show = || crate::windows::show_with_focus(w);
    if cfg!(windows) {
        shown(w, screen, size, at, show);
    } else {
        w.go(at);
        show();
    }
}

/// Shows a window as another one was that it takes the place of, given in pixels.
#[cfg(any(windows, test))]
pub(crate) fn as_it_was(w: &impl Placed, size: PhysicalSize<u32>, at: PhysicalPosition<i32>, show: impl FnOnce()) {
    let (size, at) = ((f64::from(size.width), f64::from(size.height)), (f64::from(at.x), f64::from(at.y)));
    // Whatever the scale of its screen, these are pixels already.
    shown(w, Screen { origin: at, size, scale: 1.0 }, size, at, show);
}

/// What a window is asked, in the unit windows are placed in.
pub(crate) trait Placed {
    fn resize(&self, size: (f64, f64));
    fn go(&self, at: (f64, f64));
}

impl Placed for WebviewWindow {
    fn resize(&self, (width, height): (f64, f64)) {
        let _ = self.set_size(PhysicalSize::new(width, height));
    }

    fn go(&self, (x, y): (f64, f64)) {
        let _ = if cfg!(target_os = "macos") {
            self.set_position(tauri::LogicalPosition::new(x, y))
        } else {
            self.set_position(PhysicalPosition::new(x, y))
        };
    }
}

/// A window that was hidden while a screen was plugged in is taken to the main screen by Windows 11 the first time it is
/// shown, wherever it was just put (any app's window). Put back once it is shown, it stays.
fn shown(w: &impl Placed, screen: Screen, size: (f64, f64), at: (f64, f64), show: impl FnOnce()) {
    settle(w, screen, size, at);
    show();
    settle(w, screen, size, at);
}

/// Windows draws a window at the scale of the screen that holds most of it, and resizes it by as
/// much when that scale changes. At the size it had on a screen of a larger scale, a window would
/// stay across the two, at the scale of the other; hidden while its screen changed its scale, it has
/// a size that fits none. So it takes its size before it goes, then again once it is there.
fn settle(w: &impl Placed, screen: Screen, (width, height): (f64, f64), at: (f64, f64)) {
    for _ in 0..2 {
        w.resize((width * screen.scale, height * screen.scale));
        w.go(at);
    }
}

#[cfg(target_os = "macos")]
fn pointed(app: &AppHandle) -> Option<Screen> {
    let pointer = app.cursor_position().ok()?;
    let main = app.primary_monitor().ok().flatten()?.scale_factor();
    let screens: Vec<Screen> = app.available_monitors().ok()?.iter().map(screen).collect();
    holding(&screens, (pointer.x / main, pointer.y / main))
}

#[cfg(not(target_os = "macos"))]
fn pointed(app: &AppHandle) -> Option<Screen> {
    let pointer = app.cursor_position().ok()?;
    app.monitor_from_point(pointer.x, pointer.y).ok().flatten().map(|m| screen(&m))
}

fn screen(m: &Monitor) -> Screen {
    let (origin, size) = if cfg!(windows) { (m.work_area().position, m.work_area().size) } else { (*m.position(), *m.size()) };
    let given = Screen {
        origin: (f64::from(origin.x), f64::from(origin.y)),
        size: (f64::from(size.width), f64::from(size.height)),
        scale: m.scale_factor() * text_scale(),
    };
    if cfg!(target_os = "macos") { in_points(given) } else { given }
}

/// A screen given in pixels at its own scale.
fn in_points(s: Screen) -> Screen {
    Screen { origin: (s.origin.0 / s.scale, s.origin.1 / s.scale), size: (s.size.0 / s.scale, s.size.1 / s.scale), scale: 1.0 }
}

#[cfg(any(target_os = "macos", test))]
fn holding(screens: &[Screen], (x, y): (f64, f64)) -> Option<Screen> {
    let within = |v: f64, start: f64, length: f64| v >= start && v < start + length;
    screens.iter().copied().find(|s| within(x, s.origin.0, s.size.0) && within(y, s.origin.1, s.size.1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// A main screen of 1920×1080 at scale 1, a laptop's of 1728×1117 at scale 2 on its right and
    /// lower, another of 1920×1080 on its left, as Tauri gives them on macOS.
    fn three() -> [Screen; 3] {
        [
            Screen { origin: (0.0, 0.0), size: (1920.0, 1080.0), scale: 1.0 },
            Screen { origin: (3840.0, 400.0), size: (3456.0, 2234.0), scale: 2.0 },
            Screen { origin: (-1920.0, 0.0), size: (1920.0, 1080.0), scale: 1.0 },
        ]
    }

    /// A window as Windows moves it: drawn at the scale of the screen that holds most of it, and
    /// resized by as much when that scale changes, its top-left corner where it is.
    struct OnWindows {
        screens: Vec<Screen>,
        at: Cell<(f64, f64)>,
        size: Cell<(f64, f64)>,
        scale: Cell<f64>,
        /// Hidden while a screen was plugged in.
        missed: Cell<bool>,
    }

    impl OnWindows {
        /// The first time that Windows 11 shows a window that missed a screen being plugged in, it takes it to the main screen,
        /// as far in it as it was in the other.
        fn show(&self) {
            if self.missed.replace(false) {
                let ((x, y), on, main) = (self.at.get(), self.holds(), self.screens[0]);
                self.at.set((
                    main.origin.0 + (x - on.origin.0) * main.size.0 / on.size.0,
                    main.origin.1 + (y - on.origin.1) * main.size.1 / on.size.1,
                ));
                self.follow();
            }
        }

        /// The screen that holds most of it.
        fn holds(&self) -> Screen {
            let ((x, y), (w, h)) = (self.at.get(), self.size.get());
            let shared = |start: f64, length: f64, from: f64, over: f64| ((start + length).min(from + over) - start.max(from)).max(0.0);
            let held = |s: &Screen| shared(x, w, s.origin.0, s.size.0) * shared(y, h, s.origin.1, s.size.1);
            *self.screens.iter().max_by(|a, b| held(a).total_cmp(&held(b))).expect("a screen")
        }

        fn follow(&self) {
            let (scale, (w, h)) = (self.holds().scale, self.size.get());
            let by = scale / self.scale.replace(scale);
            self.size.set((w * by, h * by));
        }
    }

    impl Placed for OnWindows {
        fn resize(&self, size: (f64, f64)) {
            self.size.set(size);
            self.follow();
        }

        fn go(&self, at: (f64, f64)) {
            self.at.set(at);
            self.follow();
        }
    }

    /// A screen of 1920×1080 at 100 %, and one of 3840×2160 at 200 % on its right, without their task bars.
    const DESK: Screen = Screen { origin: (0.0, 0.0), size: (1920.0, 1032.0), scale: 1.0 };
    const LARGE: Screen = Screen { origin: (1920.0, 0.0), size: (3840.0, 2064.0), scale: 2.0 };

    fn window(at: (f64, f64), size: (f64, f64), scale: f64) -> OnWindows {
        OnWindows {
            screens: vec![DESK, LARGE],
            at: Cell::new(at),
            size: Cell::new(size),
            scale: Cell::new(scale),
            missed: Cell::new(false),
        }
    }

    /// The quick panel, by the clock of the first screen after the second: at its old size, more of
    /// it was still on the second, which kept it at 200 %, across both.
    #[test]
    fn on_windows_a_window_of_a_larger_scale_comes_whole_on_the_other_screen() {
        let panel = window((5016.0, 960.0), (720.0, 1080.0), 2.0);
        settle(&panel, DESK, (360.0, 540.0), (1548.0, 480.0));
        assert_eq!((panel.at.get(), panel.size.get(), panel.scale.get()), ((1548.0, 480.0), (360.0, 540.0), 1.0));
        settle(&panel, LARGE, (360.0, 540.0), (5016.0, 960.0));
        assert_eq!((panel.at.get(), panel.size.get(), panel.scale.get()), ((5016.0, 960.0), (720.0, 1080.0), 2.0));
    }

    /// A window whose screen changed its scale while it was hidden, as when another one is plugged in.
    #[test]
    fn on_windows_a_window_takes_its_size_back() {
        let capture = window((300.0, 100.0), (367.0, 267.0), 1.0);
        settle(&capture, DESK, (440.0, 320.0), (740.0, 249.0));
        assert_eq!((capture.at.get(), capture.size.get()), ((740.0, 249.0), (440.0, 320.0)));
    }

    /// The first quick capture after the laptop is back at the desk.
    #[test]
    fn on_windows_a_window_shows_on_the_screen_that_was_just_plugged_in() {
        let capture = window((300.0, 100.0), (440.0, 320.0), 1.0);
        capture.missed.set(true);
        shown(&capture, LARGE, (440.0, 320.0), (3400.0, 498.0), || capture.show());
        assert_eq!((capture.at.get(), capture.size.get(), capture.scale.get()), ((3400.0, 498.0), (880.0, 640.0), 2.0));
    }

    /// The main window, made again on the first screen when the one it replaces was on the second.
    #[test]
    fn on_windows_a_window_made_again_is_where_the_other_one_was() {
        let main = window((360.0, 126.0), (1200.0, 780.0), 1.0);
        main.missed.set(true);
        as_it_was(&main, PhysicalSize::new(1800, 1300), PhysicalPosition::new(2400, 300), || main.show());
        assert_eq!((main.at.get(), main.size.get(), main.scale.get()), ((2400.0, 300.0), (1800.0, 1300.0), 2.0));
    }

    /// 1920×1080 at 150 %, without its task bar, and the text of Windows at its largest: a page then has 569×298 pixels.
    #[test]
    fn on_windows_a_window_grown_with_the_text_stays_within_the_screen() {
        let laptop = Screen { origin: (0.0, 0.0), size: (1920.0, 1008.0), scale: 1.5 * 2.25 };
        let (width, height) = fitting(laptop, (360.0, 540.0));
        assert_eq!(width, 360.0);
        assert!((height - (1008.0 / 3.375 - 24.0)).abs() < 1e-9, "{height}");
        // Too narrow as well.
        assert_eq!(fitting(Screen { size: (900.0, 600.0), scale: 2.0, ..laptop }, (440.0, 320.0)), (426.0, 276.0));
        // A text of 150 % on a large screen: the whole window, half as large again on the screen.
        assert_eq!(fitting(Screen { size: (1920.0, 1032.0), scale: 1.5, ..laptop }, (360.0, 540.0)), (360.0, 540.0));
    }

    /// From the size that everyone has to the largest of Windows' settings.
    #[test]
    fn the_text_is_never_smaller_than_the_screen_draws_it() {
        let text = text_scale();
        assert!((1.0..=2.25).contains(&text), "{text}");
        if !cfg!(windows) {
            assert_eq!(text, 1.0);
        }
    }

    #[test]
    fn in_points_screens_of_different_scales_share_one_plane() {
        let [main, laptop, left] = three().map(in_points);
        assert_eq!(main, Screen { origin: (0.0, 0.0), size: (1920.0, 1080.0), scale: 1.0 });
        assert_eq!(laptop, Screen { origin: (1920.0, 200.0), size: (1728.0, 1117.0), scale: 1.0 }, "beside the main one");
        assert_eq!(left, Screen { origin: (-1920.0, 0.0), size: (1920.0, 1080.0), scale: 1.0 });
    }

    #[test]
    fn the_screen_holding_the_pointer() {
        let screens = three().map(in_points);
        assert_eq!(holding(&screens, (1919.0, 500.0)), Some(screens[0]));
        assert_eq!(holding(&screens, (1920.0, 500.0)), Some(screens[1]), "a shared edge belongs to one screen");
        assert_eq!(holding(&screens, (3600.0, 1300.0)), Some(screens[1]));
        assert_eq!(holding(&screens, (-1.0, 0.0)), Some(screens[2]));
        assert_eq!(holding(&screens, (2000.0, 100.0)), None, "above the laptop's screen");
    }
}
