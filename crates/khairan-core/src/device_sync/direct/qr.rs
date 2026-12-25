//! A text as a QR code the interface can draw.

use anyhow::{Result, anyhow};
use qrcodegen::{QrCode, QrCodeEcc};
use serde::Serialize;
use std::fmt::Write as _;

/// A QR code, without the margin of four modules a reader needs around it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct Qr {
    /// Modules on each side.
    pub size: u32,
    /// Its dark modules as the path of an SVG where a module is one unit, each run of a line in one go.
    pub path: String,
}

/// `text` as a QR code that can still be read with 15 % of it hidden.
pub(crate) fn qr(text: &str) -> Result<Qr> {
    let code =
        QrCode::encode_text(text, QrCodeEcc::Medium).map_err(|e| anyhow!("aucun QR code ne peut contenir {} octets : {e}", text.len()))?;
    let mut path = String::new();
    for y in 0..code.size() {
        let mut x = 0;
        while x < code.size() {
            let mut end = x;
            // Light past the last module of the line.
            while code.get_module(end, y) {
                end += 1;
            }
            if end > x {
                write!(path, "M{x} {y}h{run}v1h-{run}z", run = end - x)?;
            }
            x = end + 1;
        }
    }
    Ok(Qr { size: code.size().try_into()?, path })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The dark modules a path draws, line by line.
    fn drawn(qr: &Qr) -> Vec<Vec<bool>> {
        let size = usize::try_from(qr.size).unwrap();
        let mut out = vec![vec![false; size]; size];
        for run in qr.path.split_terminator('z') {
            let (at, rest) = run.strip_prefix('M').unwrap().split_once('h').unwrap();
            let (x, y) = at.split_once(' ').unwrap();
            let (width, back) = rest.split_once("v1h-").unwrap();
            assert_eq!(width, back);
            let (x, y, width): (usize, usize, usize) = (x.parse().unwrap(), y.parse().unwrap(), width.parse().unwrap());
            for module in &mut out[y][x..x + width] {
                assert!(!*module, "drawn twice");
                *module = true;
            }
        }
        out
    }

    #[test]
    fn the_path_draws_the_modules_of_the_code() {
        for text in ["a", "khairan://link#AZ-_", &"khairan".repeat(40)] {
            let code = QrCode::encode_text(text, QrCodeEcc::Medium).unwrap();
            let expected: Vec<Vec<bool>> = (0..code.size()).map(|y| (0..code.size()).map(|x| code.get_module(x, y)).collect()).collect();
            let qr = qr(text).unwrap();
            assert_eq!(drawn(&qr), expected, "{text}");
            // A run is as long as it can be: the next module of its line is light.
            assert!(qr.path.matches('M').count() < expected.iter().flatten().filter(|dark| **dark).count());
        }
    }

    #[test]
    fn a_text_too_long_for_a_code_is_refused() {
        assert!(qr(&"é".repeat(2_000)).is_err());
    }
}
