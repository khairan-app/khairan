//! The screen under the pointer, and where a window goes on it.
//!
//! macOS places everything in points, one plane for all the screens. Tauri gives each value in
//! pixels at a scale of its own: the main screen's for the pointer, each screen's for that screen,
//! and it divides a window's position by the scale of the screen the window is on. With screens of
//! different scales those pixels cannot be compared, so everything goes back to points here.
//! Elsewhere, the pixels are the system's own plane and are used as they are.

use tauri::{AppHandle, Monitor, WebviewWindow};

/// A screen, in the unit windows are placed in: points on macOS, pixels elsewhere. On Windows,
/// without its task bar, which stays in front of the windows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Screen {
    pub(crate) origin: (f64, f64),
    pub(crate) size: (f64, f64),
    /// What a pixel of the interface (CSS) measures in that unit.
    pub(crate) scale: f64,
}

/// The screen under the pointer, else the one the window is on.
pub(crate) fn under_pointer(app: &AppHandle, w: &WebviewWindow) -> Option<Screen> {
    pointed(app).or_else(|| w.current_monitor().ok().flatten().map(|m| screen(&m)))
}

/// Puts the window's top-left corner there.
#[cfg(target_os = "macos")]
pub(crate) fn place(w: &WebviewWindow, (x, y): (f64, f64)) {
    let _ = w.set_position(tauri::LogicalPosition::new(x, y));
}

/// Puts the window's top-left corner there.
#[cfg(not(target_os = "macos"))]
pub(crate) fn place(w: &WebviewWindow, (x, y): (f64, f64)) {
    let _ = w.set_position(tauri::PhysicalPosition::new(x, y));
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
        scale: m.scale_factor(),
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

    /// A main screen of 1920×1080 at scale 1, a laptop's of 1728×1117 at scale 2 on its right and
    /// lower, another of 1920×1080 on its left, as Tauri gives them on macOS.
    fn three() -> [Screen; 3] {
        [
            Screen { origin: (0.0, 0.0), size: (1920.0, 1080.0), scale: 1.0 },
            Screen { origin: (3840.0, 400.0), size: (3456.0, 2234.0), scale: 2.0 },
            Screen { origin: (-1920.0, 0.0), size: (1920.0, 1080.0), scale: 1.0 },
        ]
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
