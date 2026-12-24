//! The QR code the camera of an Android phone sees, read here: Android has no reader of its own without Google's
//! services. The page shows the camera and sends one picture after the other. (An iPhone reads them itself.)

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;

/// The widest picture read, in pixels.
const WIDEST: usize = 1024;

/// The text of the code in a square picture of `width` pixels, one byte of grey each, in base64. `None`: no code is
/// seen whole and sharp enough.
pub(crate) fn read(width: usize, pixels: &str) -> Option<String> {
    if width == 0 || width > WIDEST {
        return None;
    }
    let grey = STANDARD.decode(pixels).ok().filter(|grey| grey.len() == width * width)?;
    let mut picture = rqrr::PreparedImage::prepare_from_greyscale(width, width, |x, y| grey[y * width + x]);
    picture.detect_grids().iter().find_map(|grid| grid.decode().ok().map(|(_, text)| text))
}

#[cfg(test)]
mod tests {
    use super::*;
    use khairan_core::core::{Core, CoreOptions};
    use khairan_core::db::Db;

    /// The picture a camera takes of a code drawn by the core: `turn` in degrees, `dark` and `light` its extreme greys.
    fn taken(path: &str, size: usize, width: usize, turn: f64, dark: u8, light: u8) -> String {
        let mut modules = vec![false; size * size];
        for run in path.split_terminator('z') {
            let (at, rest) = run.strip_prefix('M').unwrap().split_once('h').unwrap();
            let (x, y) = at.split_once(' ').unwrap();
            let (x, y, len): (usize, usize, usize) =
                (x.parse().unwrap(), y.parse().unwrap(), rest.split_once('v').unwrap().0.parse().unwrap());
            modules[y * size + x..][..len].fill(true);
        }
        let px = |n: usize| f64::from(u32::try_from(n).unwrap());
        let (sin, cos) = turn.to_radians().sin_cos();
        // The code takes 70 % of the picture.
        let module = px(width) * 0.7 / px(size);
        let is_dark = |v: f64, w: f64| {
            let at = |d: f64| (d / module + px(size) / 2.0).floor();
            let (x, y) = (at(v * cos + w * sin), at(w * cos - v * sin));
            let within = (0.0..px(size)).contains(&x) && (0.0..px(size)).contains(&y);
            #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "within the code")]
            let dark = within && modules[y as usize * size + x as usize];
            dark
        };
        let half = px(width) / 2.0;
        let grey: Vec<u8> =
            (0..width * width).map(|n| if is_dark(px(n % width) - half, px(n / width) - half) { dark } else { light }).collect();
        STANDARD.encode(grey)
    }

    #[test]
    fn the_code_of_a_computer_is_read_turned_and_in_poor_light() {
        let dir = tempfile::tempdir().unwrap();
        let core = Core::new(Db::open(&dir.path().join("khairan.db")).unwrap(), CoreOptions::default()).unwrap();
        let _ = core.device_sync_set_direct(true).unwrap();
        let shown = core.device_sync_new_code(true, true).unwrap();
        let size = usize::try_from(shown.qr.size).unwrap();
        for (turn, dark, light) in [(0.0, 0, 255), (12.0, 0, 255), (90.0, 0, 255), (171.0, 30, 200), (-33.0, 70, 130)] {
            let picture = taken(&shown.qr.path, size, 512, turn, dark, light);
            assert_eq!(read(512, &picture).as_deref(), Some(shown.code.as_str()), "{turn}° {dark} {light}");
        }
    }

    #[test]
    fn a_picture_without_a_code_gives_nothing() {
        assert_eq!(read(64, &STANDARD.encode([200; 64 * 64])), None);
        // Not what it says it is.
        assert_eq!(read(64, &STANDARD.encode([200; 10])), None);
        assert_eq!(read(64, "not base64"), None);
        assert_eq!(read(0, ""), None);
        assert_eq!(read(usize::MAX, ""), None);
    }
}
