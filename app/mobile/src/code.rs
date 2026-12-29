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
    let last = width - 1;
    // `rqrr` sometimes takes a drawing of the data for the mark of a corner, and then misreads a code that is whole and
    // sharp. It goes over a picture line by line, so the same one, turned by a quarter, shows it other marks first.
    for quarter in 0..4 {
        let mut picture = rqrr::PreparedImage::prepare_from_greyscale(width, width, |x, y| {
            let (x, y) = match quarter {
                0 => (x, y),
                1 => (y, last - x),
                2 => (last - x, last - y),
                _ => (last - y, x),
            };
            grey[y * width + x]
        });
        let grids = picture.detect_grids();
        // Most pictures show no code: one look is enough.
        if quarter == 0 && grids.is_empty() {
            return None;
        }
        if let Some((_, text)) = grids.iter().find_map(|grid| grid.decode().ok()) {
            return Some(text);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use khairan_core::core::CoreOptions;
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
        let (_one, dir) = (crate::testing::syncs(), tempfile::tempdir().unwrap());
        let core = crate::testing::core_on(|| Db::open(&dir.path().join("khairan.db")).unwrap(), CoreOptions::default());
        let _ = core.device_sync_set_direct(true).unwrap();
        let shown = core.device_sync_new_code(true, true).unwrap();
        let size = usize::try_from(shown.qr.size).unwrap();
        for (turn, dark, light) in [(0.0, 0, 255), (12.0, 0, 255), (90.0, 0, 255), (171.0, 30, 200), (-33.0, 70, 130)] {
            let picture = taken(&shown.qr.path, size, 512, turn, dark, light);
            assert_eq!(read(512, &picture).as_deref(), Some(shown.code.as_str()), "{turn}° {dark} {light}");
        }
    }

    /// A code whose data has, in the middle of its top edge, what looks like the mark of a corner: one number for each of
    /// its lines, the first square in the lowest bit.
    const LOOKALIKE: [u64; 37] = [
        0x1f_d020_687f,
        0x10_4837_c841,
        0x17_44e4_0d5d,
        0x17_44f1_7f5d,
        0x17_5e3f_f15d,
        0x10_5823_8941,
        0x1f_d555_557f,
        0x00_056e_8b00,
        0x07_dd49_f27d,
        0x00_d2f4_dd1e,
        0x1d_3b6f_da54,
        0x12_313c_fa38,
        0x07_4ddb_9c78,
        0x12_0035_f525,
        0x19_1a24_b244,
        0x11_21e0_908d,
        0x16_76f4_1371,
        0x04_e183_febf,
        0x18_bc16_4fc4,
        0x08_3165_18b3,
        0x05_e5f1_05f2,
        0x0e_1477_ea88,
        0x11_0e33_e97c,
        0x01_9567_76aa,
        0x14_6629_0bd7,
        0x02_be96_a539,
        0x1e_3a0b_c1cd,
        0x00_c03c_8009,
        0x1b_fc58_c7dd,
        0x0b_180d_5300,
        0x1f_5055_c47f,
        0x09_1100_8f41,
        0x1f_fa74_ab5d,
        0x15_6401_a35d,
        0x18_9956_375d,
        0x12_d4e5_2e41,
        0x1c_6c72_0d7f,
    ];

    #[test]
    fn a_code_whose_data_looks_like_a_corner_is_read_with_the_phone_held_straight() {
        let size = LOOKALIKE.len();
        let squares = (0..size).flat_map(|y| (0..size).filter(move |x| LOOKALIKE[y] >> x & 1 == 1).map(move |x| (x, y)));
        let path: String = squares.map(|(x, y)| format!("M{x} {y}h1v1h-1z")).collect();
        for turn in [-7.0, -4.0, -1.0, 0.0, 2.0, 4.0] {
            let text = read(512, &taken(&path, size, 512, turn, 0, 255));
            assert_eq!(text.as_deref(), Some("khairan://link#AZDZAQQKAQDkZoQ9PZrBjNBaoXWr0G-rM4ABKZq3O7ziBgp6Uy8oAqA"), "{turn}°");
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
