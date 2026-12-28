//! A photo (JPEG) without what it says besides its picture. A camera writes in it the place, the day, the device, sometimes a
//! small copy of the whole picture; a phone adds other pictures or a film after it. None of it shows, and what makes a PDF copies a
//! JPEG as it is into it: a note printed to a file would carry the place where its photo was taken, and nothing would say so.

use std::ops::Range;

/// Start of the file, end of the picture, start of the data of a scan.
const SOI: u8 = 0xD8;
const EOI: u8 = 0xD9;
const SOS: u8 = 0xDA;

/// The picture of `jpeg` alone, not encoded again: the same picture, upright, with its colours. What is not a JPEG comes back as
/// it is, and one that ends too early ends there.
///
/// Only what draws the picture is kept, so that a kind of note nobody knows yet is left out as well.
pub(crate) fn picture_alone(jpeg: &[u8]) -> Vec<u8> {
    if !jpeg.starts_with(&[0xFF, SOI]) {
        return jpeg.to_vec();
    }
    let mut alone = Vec::with_capacity(jpeg.len());
    alone.extend_from_slice(&[0xFF, SOI]);
    let mut at = 2;
    let mut exif_read = false;
    while let Some((marker, after)) = next_marker(jpeg, at) {
        at = after;
        match marker {
            // What a phone adds after its picture (a film, other pictures and what they say) stays out.
            EOI => {
                alone.extend_from_slice(&[0xFF, EOI]);
                break;
            }
            // These have no length: nothing follows them.
            0x01 | 0xD0..=SOI => continue,
            _ => {}
        }
        // A length that goes past the end: no program reads further either.
        let Some(holds) = held(jpeg, after) else { break };
        at = after + 2 + holds.len();
        match marker {
            // Its size on paper, without the small copy of the picture it may hold.
            0xE0 if holds.starts_with(b"JFIF\0") && holds.len() >= 14 => {
                alone.extend_from_slice(&[0xFF, 0xE0, 0, 16]);
                alone.extend_from_slice(&holds[..12]);
                alone.extend_from_slice(&[0, 0]);
            }
            0xE1 if !exif_read && holds.starts_with(b"Exif\0\0") => {
                exif_read = true;
                if let Some(way) = way_up(&holds[6..]) {
                    alone.extend_from_slice(b"\xFF\xE1\0\x22Exif\0\0MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0");
                    alone.extend_from_slice(&[way, 0, 0, 0, 0, 0, 0]);
                }
            }
            // The colours, and how Adobe's programs write them.
            0xE2 if holds.starts_with(b"ICC_PROFILE\0") => alone.extend_from_slice(&jpeg[after - 2..at]),
            0xEE if holds.starts_with(b"Adobe") => alone.extend_from_slice(&jpeg[after - 2..at]),
            // The size of the picture, its tables, its scans.
            0xC0..=0xCF | SOS..=0xDF => alone.extend_from_slice(&jpeg[after - 2..at]),
            _ => {}
        }
        if marker == SOS {
            let end = scan_end(jpeg, at);
            alone.extend_from_slice(&jpeg[at..end]);
            at = end;
        }
    }
    alone
}

/// Where `jpeg` says something besides its picture: in the segments made for that, and in all that follows the picture.
pub(super) fn said(jpeg: &[u8]) -> Vec<Range<usize>> {
    let mut said = Vec::new();
    let mut at = 2;
    while let Some((marker, after)) = next_marker(jpeg, at) {
        at = after;
        match marker {
            EOI => break,
            0x01 | 0xD0..=SOI => continue,
            _ => {}
        }
        let Some(holds) = held(jpeg, after) else { break };
        at = after + 2 + holds.len();
        match marker {
            0xE0..=0xEF | 0xFE => said.push(after + 2..at),
            SOS => at = scan_end(jpeg, at),
            _ => {}
        }
    }
    said.push(at..jpeg.len());
    said
}

/// The first marker from `at` on, and where it ends. Bytes that belong to nothing are passed over, as every program does.
fn next_marker(jpeg: &[u8], mut at: usize) -> Option<(u8, usize)> {
    loop {
        at += jpeg.get(at..)?.iter().position(|&b| b == 0xFF)?;
        // Any number of FF may come before the marker.
        at += jpeg[at..].iter().position(|&b| b != 0xFF)?;
        at += 1;
        if jpeg[at - 1] != 0 {
            return Some((jpeg[at - 1], at));
        }
    }
}

/// What the segment whose length is at `at` holds; `None` when the file ends before it does.
fn held(jpeg: &[u8], at: usize) -> Option<&[u8]> {
    let length = u16::from_be_bytes([*jpeg.get(at)?, *jpeg.get(at + 1)?]);
    // The length counts its own two bytes; one that does not is read as a segment that holds nothing.
    jpeg.get(at + 2..at + usize::from(length.max(2)))
}

/// Where the data of the scan that starts at `at` ends: at the next marker that is not a restart, or with the file.
fn scan_end(jpeg: &[u8], mut at: usize) -> usize {
    while let Some(found) = jpeg[at..].iter().position(|&b| b == 0xFF) {
        at += found;
        match jpeg.get(at + 1) {
            // An FF of the picture itself, or a restart.
            Some(0 | 0xD0..=0xD7) => at += 2,
            Some(0xFF) => at += 1,
            Some(_) => return at,
            None => break,
        }
    }
    jpeg.len()
}

/// How to turn the picture for it to be upright (2 to 8), as its Exif block (`tiff`) says; `None` when it already is.
fn way_up(tiff: &[u8]) -> Option<u8> {
    let little = match tiff.get(..4)? {
        b"II*\0" => true,
        b"MM\0*" => false,
        _ => return None,
    };
    let number = |bytes: &[u8]| {
        let push = |n: u32, byte: &u8| (n << 8) | u32::from(*byte);
        if little { bytes.iter().rev().fold(0, push) } else { bytes.iter().fold(0, push) }
    };
    let list = tiff.get(usize::try_from(number(tiff.get(4..8)?)).ok()?..)?;
    let count = usize::try_from(number(list.get(..2)?)).ok()?;
    let (entries, _) = list[2..].as_chunks::<12>();
    let entry = entries.iter().take(count).find(|e| number(&e[..2]) == 0x0112 && number(&e[2..4]) == 3)?;
    u8::try_from(number(&entry[8..10])).ok().filter(|way| (2..=8).contains(way))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    const START: &[u8] = &[0xFF, 0xD8];
    const END: &[u8] = &[0xFF, 0xD9];

    /// A segment: its marker, its length, what it holds.
    fn segment(marker: u8, holds: &[u8]) -> Vec<u8> {
        let length = u16::try_from(holds.len() + 2).unwrap().to_be_bytes();
        [&[0xFF, marker], &length[..], holds].concat()
    }

    fn jfif() -> Vec<u8> {
        segment(0xE0, b"JFIF\0\x01\x02\x01\0\x48\0\x48\0\0")
    }

    /// An Exif block as a camera writes it: the orientation among other things, and the place, in the byte order asked for.
    fn exif(little: bool, orientation: Option<u16>) -> Vec<u8> {
        let short = |n: u16| if little { n.to_le_bytes() } else { n.to_be_bytes() };
        let long = |n: u32| if little { n.to_le_bytes() } else { n.to_be_bytes() };
        let entry = |tag: u16, kind: u16, value: [u8; 4]| [&short(tag)[..], &short(kind), &long(1), &value].concat();
        let mut entries = vec![entry(0x0100, 4, long(4032)), entry(0x0128, 3, [short(2), [0; 2]].concat().try_into().unwrap())];
        if let Some(way) = orientation {
            entries.push(entry(0x0112, 3, [short(way), [0; 2]].concat().try_into().unwrap()));
        }
        entries.push(entry(0x8825, 4, long(200)));
        let tiff = [
            if little { &b"II*\0"[..] } else { b"MM\0*" },
            &long(8),
            &short(u16::try_from(entries.len()).unwrap()),
            &entries.concat(),
            &long(0),
            b"GPSLatitude 48.8584 N",
        ];
        segment(0xE1, &[b"Exif\0\0", &tiff.concat()[..]].concat())
    }

    /// The only thing of an Exif block that changes how the picture looks.
    fn way_up(orientation: u8) -> Vec<u8> {
        let ifd = [0, 1, 0x01, 0x12, 0, 3, 0, 0, 0, 1, 0, orientation, 0, 0, 0, 0, 0, 0];
        segment(0xE1, &[b"Exif\0\0MM\0*\0\0\0\x08", &ifd[..]].concat())
    }

    fn colours() -> Vec<u8> {
        segment(0xE2, b"ICC_PROFILE\0\x01\x01Display P3")
    }

    /// What makes the picture: tables, its size, two scans, with a byte that looks like a marker and a restart.
    fn picture() -> Vec<u8> {
        [
            segment(0xDB, &[0x10; 65]),
            segment(0xC2, b"\x08\0\x02\0\x02\x01\x01\x11\0"),
            segment(0xC4, &[0x07; 28]),
            segment(0xDD, b"\0\x04"),
            segment(0xDA, b"\x01\x01\0\0\0\0"),
            b"\x12\x34\xFF\0\x56\xFF\xD0\x78\xFF\0".to_vec(),
            segment(0xC4, &[0x08; 28]),
            segment(0xDA, b"\x01\x01\0\x01\x3F\0"),
            b"\x9A\xFF\xFF\0\xBC".to_vec(),
        ]
        .concat()
    }

    /// Everything a phone may write besides the picture, where it writes it.
    fn photo() -> Vec<u8> {
        [
            START.to_vec(),
            jfif(),
            exif(false, Some(6)),
            segment(0xE1, b"http://ns.adobe.com/xap/1.0/\0<x exif:GPSLatitude=\"48,51.504N\"/>"),
            segment(0xE1, &[b"http://ns.adobe.com/xmp/extension/\0", &[b'x'; 900][..]].concat()),
            colours(),
            segment(0xE2, b"MPF\0II*\0GPSLatitude"),
            segment(0xE4, b"GPSLatitude"),
            segment(0xEB, b"JP GPSLatitude"),
            segment(0xED, b"Photoshop 3.0\x008BIM\x04\x04City GPSLatitude"),
            segment(0xFE, b"GPSLatitude, taken from the balcony"),
            picture(),
            END.to_vec(),
            // A second picture with details of its own, then a film.
            START.to_vec(),
            exif(true, Some(3)),
            picture(),
            END.to_vec(),
            b"MotionPhoto_Data GPSLatitude".to_vec(),
        ]
        .concat()
    }

    fn holds(bytes: &[u8], word: &[u8]) -> bool {
        bytes.windows(word.len()).any(|w| w == word)
    }

    #[test]
    fn a_photo_goes_to_paper_without_saying_where_it_was_taken() {
        assert!(holds(&photo(), b"GPSLatitude"));
        let alone = picture_alone(&photo());
        assert!(!holds(&alone, b"GPSLatitude"));
        assert_eq!(alone, [START.to_vec(), jfif(), way_up(6), colours(), picture(), END.to_vec()].concat());
        // Nothing is left to take out of it.
        assert_eq!(picture_alone(&alone), alone);
    }

    #[test]
    fn a_photo_held_sideways_stays_upright() {
        let turned = |little, way| picture_alone(&[START.to_vec(), exif(little, way), picture(), END.to_vec()].concat());
        for little in [true, false] {
            for way in 2..=8u8 {
                assert_eq!(
                    turned(little, Some(u16::from(way))),
                    [START.to_vec(), way_up(way), picture(), END.to_vec()].concat(),
                    "{little} {way}"
                );
            }
            // Upright already, or a value that means nothing.
            for way in [None, Some(0), Some(1), Some(9), Some(0x0600)] {
                assert_eq!(turned(little, way), [START.to_vec(), picture(), END.to_vec()].concat(), "{little} {way:?}");
            }
        }
        // Said twice, the first one counts, as when the photo is shown.
        let twice = [START.to_vec(), exif(true, Some(8)), exif(false, Some(3)), picture(), END.to_vec()].concat();
        assert_eq!(picture_alone(&twice), [START.to_vec(), way_up(8), picture(), END.to_vec()].concat());
    }

    #[test]
    fn what_draws_the_picture_is_kept_byte_for_byte() {
        let adobe = segment(0xEE, b"Adobe\0\x64\0\0\0\0\x02");
        let plain = [START.to_vec(), jfif(), colours(), adobe, segment(0xCC, b"\0\x10"), picture(), segment(0xDC, b"\0\x02"), END.to_vec()]
            .concat();
        assert_eq!(picture_alone(&plain), plain);
    }

    #[test]
    fn the_small_copy_in_the_first_header_is_left_out() {
        let small = segment(0xE0, &[&b"JFIF\0\x01\x02\x01\0\x48\0\x48\x02\x02"[..], &[0x55; 12]].concat());
        let copy = segment(0xE0, &[&b"JFXX\0\x13\x02\x02"[..], &[0x55; 12]].concat());
        let photo = [START.to_vec(), small, copy, picture(), END.to_vec()].concat();
        assert_eq!(picture_alone(&photo), [START.to_vec(), jfif(), picture(), END.to_vec()].concat());
    }

    #[test]
    fn what_is_not_a_photo_comes_back_as_it_is() {
        for other in [&b""[..], b"\xFF", b"GIF89a\x01\0\x01\0", b"\x89PNG\r\n\x1a\neXIfGPSLatitude", b"<html>GPSLatitude"] {
            assert_eq!(picture_alone(other), other);
        }
    }

    /// A photo cut anywhere (a full disk, a download that stopped) still shows what it can, and says nothing more.
    #[test]
    fn a_photo_cut_anywhere_says_nothing_more() {
        let (photo, whole) = (photo(), picture_alone(&photo()));
        for end in 2..photo.len() {
            let alone = picture_alone(&photo[..end]);
            assert!(whole.starts_with(&alone), "cut at {end}");
        }
        // Cut in its last scan: all there is of the picture is there.
        let start = [START.to_vec(), jfif(), picture()].concat();
        for end in start.len() - 5..start.len() {
            assert_eq!(picture_alone(&start[..end]), start[..end], "cut at {end}");
        }
    }

    /// Whatever a byte becomes, and whatever comes between two segments.
    #[test]
    fn a_damaged_photo_is_read_to_its_end() {
        let photo = photo();
        for at in 2..photo.len() {
            for byte in [0x00, 0x01, 0xD8, 0xD9, 0xDA, 0xE1, 0xFF] {
                let mut damaged = photo.clone();
                damaged[at] = byte;
                assert!(picture_alone(&damaged).len() <= photo.len() + 36, "{byte:02X} at {at}");
            }
        }
        // Bytes between two segments, filling before a marker, a marker that stands alone, a length that means nothing.
        for between in [&b"\0\x07"[..], b"\xFF\xFF\xFF", b"\xFF\x01\xFF\0", b"\xFF\xE5\0\0", b"\xFF\xFE\0\x01"] {
            let loose = [START, between, &jfif(), between, &exif(true, None), between, &picture(), END].concat();
            assert_eq!(picture_alone(&loose), [START.to_vec(), jfif(), picture(), END.to_vec()].concat(), "{between:02X?}");
        }
    }

    /// The largest file a note takes, whatever it holds. The budget is over ten times what a debug build takes here.
    #[test]
    fn the_largest_photo_is_read_once() {
        let of = |byte: u8| [START, &vec![byte; crate::memo_files::MAX_BYTES]].concat();
        let scan = [START.to_vec(), picture(), vec![0x42; crate::memo_files::MAX_BYTES], END.to_vec()].concat();
        for (what, photo) in [("a scan", scan), ("filling", of(0xFF)), ("nothing", of(0x00))] {
            let started = Instant::now();
            let alone = picture_alone(&photo);
            let took = started.elapsed();
            assert!(alone.len() <= photo.len());
            assert!(took < Duration::from_secs(10), "{what}: {took:?}");
        }
    }
}
