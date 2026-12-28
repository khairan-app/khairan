//! A photo without the place where it was taken. A camera writes that place in the file, where nothing shows it, and it then goes
//! wherever the photo goes: to the user's other devices, into an export, to whoever the photo is given to.
//!
//! It is written over where it stands, and nothing moves: the file keeps its length, its picture, its colours, its day.

use super::{jpeg, recording};
use regex::bytes::Regex;
use std::borrow::Cow;
use std::io::Read;
use std::ops::Range;
use std::sync::LazyLock;

/// The names of a place, whatever stands before their colon: `exif:GPSLatitude`, `photoshop:City`, `Iptc4xmpExt:LocationShown`.
const PLACE: &str = "gps[a-z]*|city|state|province-?state|country(?:code|name)?|world-?region\
                     |(?:sub-?|shot)?location(?:created|shown|name|id)?|lat(?:itude)?|lon(?:g(?:itude)?)?";

/// The place in a word: `exif:GPSLatitude="48,51.5N"`, or `"exif:GPSLatitude": "48,51.5N"`.
static WORD: LazyLock<Regex> =
    LazyLock::new(|| pattern(&format!(r#"[\w-]:(?:{PLACE})"?\s*[=:]\s*(?:"([^"<>\x00-\x08]+)"|'([^'<>\x00-\x08]+)')"#)));
/// The start of an element that holds it: `<photoshop:City>`.
static ELEMENT: LazyLock<Regex> = LazyLock::new(|| pattern(&format!(r"<([\w-]+:(?:{PLACE}))(?:\s[^<>]*)?>")));
/// The place in numbers (ISO 6709), as a film writes it: `+48.8584+002.2945/`.
static NUMBERS: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"[+-]\d{2}(?:\d\d){0,2}(?:\.\d+)?[+-]\d{3}(?:\d\d){0,2}(?:\.\d+)?(?:[+-]\d+(?:\.\d+)?)?(?:CRS[\w-]{1,20})?/")
});
/// The boxes that hold it in a way of their own, each after its length: that of a film, and the details of a JPEG XL once compressed.
static BOX: LazyLock<Regex> = LazyLock::new(|| pattern(r"\x00[\x00-\xFF]{3}(?:loci\x00\x00\x00\x00|brob(?:Exif|xml ))"));
/// The country that some phones write after the picture.
static COUNTRY: LazyLock<Regex> = LazyLock::new(|| pattern(r"MCC_Data(\d{3})"));
/// The start of the words that programs of the press write (IPTC), in the block that holds them.
static PRESS: LazyLock<Regex> = LazyLock::new(|| pattern(r"8BIM\x04\x04"));
/// The start of an Exif block.
static BLOCK: LazyLock<Regex> = LazyLock::new(|| pattern(r"II\*\x00|MM\x00\*"));

/// How many blocks, words or elements of a kind are read in one part: far more than a camera writes, so that a file made to be
/// slow is not.
const MOST: usize = 256;
/// How much text of a PNG is read once it is no longer compressed.
const MOST_TEXT: u64 = 8 * 1024 * 1024;

#[expect(clippy::expect_used, reason = "constant patterns, all compiled by the tests")]
fn pattern(of: &str) -> Regex {
    Regex::new(&format!("(?i-u){of}")).expect("valid pattern")
}

/// `file` as it goes into a note: a photo without the place where it was taken, anything else as it is.
///
/// A photo is what the note shows (JPEG, PNG, WebP) and what a phone's camera may write as well (HEIC, AVIF, JPEG XL, a raw photo).
/// The place is looked for where Exif, XMP, IPTC and a film write it, and never in the picture itself.
pub(crate) fn without_place(file: &[u8]) -> Cow<'_, [u8]> {
    let forget_in: fn(&mut [u8]) -> bool = if file.starts_with(b"\xFF\xD8\xFF") {
        |jpeg| jpeg::said(jpeg).into_iter().fold(false, |changed, part| forget(&mut jpeg[part], Notes::Unread) | changed)
    } else if file.starts_with(b"\x89PNG\r\n\x1a\n") {
        forget_in_png
    } else if file.starts_with(b"RIFF") && file.get(8..12) == Some(b"WEBP") {
        forget_in_webp
    } else if file.starts_with(b"II*\0") || file.starts_with(b"MM\0*") {
        |raw| forget(raw, Notes::Needed)
    } else if recording::is_boxed_image(file) || file.starts_with(b"\0\0\0\x0CJXL \r\n\x87\n") {
        |boxes| forget(boxes, Notes::Unread)
    } else {
        return Cow::Borrowed(file);
    };
    let mut photo = file.to_vec();
    if forget_in(&mut photo) { Cow::Owned(photo) } else { Cow::Borrowed(file) }
}

/// The notes that a camera writes for its own programs, in a way of its own: they may name a place. A raw photo cannot be drawn
/// without them.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Notes {
    Needed,
    Unread,
}

/// The texts of a PNG and its Exif block. Each part has a checksum.
fn forget_in_png(png: &mut [u8]) -> bool {
    let (mut at, mut changed, mut room) = (8, false, MOST_TEXT);
    while let Some(length) = png.get(at..at + 4).and_then(|length| Some(u32::from_be_bytes(length.try_into().ok()?))) {
        let holds = at + 8..(at + 8).saturating_add(length as usize);
        let end = holds.end.saturating_add(4);
        if end > png.len() {
            break;
        }
        let name = at + 4..at + 8;
        let altered = match &png[name.clone()] {
            // What cannot be written over in it goes whole: the name of its own says to pass over it.
            text @ (b"tEXt" | b"zTXt" | b"iTXt") if hides_place(text, &png[holds.clone()], &mut room) => {
                png[name.clone()].copy_from_slice(b"voId");
                png[holds.clone()].fill(0);
                true
            }
            b"tEXt" | b"iTXt" | b"eXIf" => forget(&mut png[holds.clone()], Notes::Unread),
            _ => false,
        };
        if altered {
            let mut sum = flate2::Crc::new();
            sum.update(&png[name.start..holds.end]);
            png[holds.end..end].copy_from_slice(&sum.sum().to_be_bytes());
            changed = true;
        }
        at = end;
    }
    forget(&mut png[at..], Notes::Unread) | changed
}

/// Whether a text of a PNG names the place where it cannot be written over: compressed, or an Exif block in digits.
fn hides_place(name: &[u8], holds: &[u8], room: &mut u64) -> bool {
    let after_nul = |from: usize| Some(from + holds.get(from..)?.iter().position(|&b| b == 0)? + 1);
    let Some(text) = after_nul(0) else { return false };
    if holds.starts_with(b"Raw profile type ") {
        return !holds.starts_with(b"Raw profile type ic");
    }
    let compressed = match (name, holds.get(text)) {
        (b"zTXt", Some(0)) => Some(text + 1),
        // Its language and its translated title come first.
        (b"iTXt", Some(1)) => after_nul(text + 2).and_then(after_nul),
        _ => None,
    };
    let Some(compressed) = compressed.and_then(|at| holds.get(at..)) else { return false };
    let mut read = Vec::new();
    // What is damaged is read as far as it goes.
    let _ = flate2::read::ZlibDecoder::new(compressed).take(*room).read_to_end(&mut read);
    *room -= read.len() as u64;
    forget(&mut read, Notes::Unread)
}

/// What a WebP says besides its picture, each kind in a part of its own.
fn forget_in_webp(webp: &mut [u8]) -> bool {
    let (mut at, mut changed) = (12, false);
    while let Some(length) = webp.get(at + 4..at + 8).and_then(|length| Some(u32::from_le_bytes(length.try_into().ok()?))) {
        let end = (at + 8).saturating_add(length as usize).min(webp.len());
        if matches!(&webp[at..at + 4], b"EXIF" | b"XMP ") {
            changed |= forget(&mut webp[at + 8..end], Notes::Unread);
        }
        at = (end + (length % 2) as usize).min(webp.len());
    }
    forget(&mut webp[at..], Notes::Unread) | changed
}

/// Writes over the place wherever `said` names it, and says whether it did.
fn forget(said: &mut [u8], notes: Notes) -> bool {
    let mut words: Vec<Range<usize>> =
        WORD.captures_iter(said).filter_map(|word| Some(word.get(1).or_else(|| word.get(2))?.range())).collect();
    words.extend(ELEMENT.captures_iter(said).take(MOST).filter_map(|element| {
        let start = element.get(0)?.end();
        let end = [b"</", &element[1]].concat();
        // One that closes itself holds nothing.
        let held = said[start..].get(..8192).unwrap_or(&said[start..]);
        let length = if said[start - 2] == b'/' { 0 } else { held.windows(end.len()).position(|w| w == end)? };
        Some(start..start + length)
    }));
    words.extend(NUMBERS.find_iter(said).map(|numbers| numbers.range()));
    let mut changed = words.into_iter().fold(false, |changed, word| write_over(&mut said[word], b' ') | changed);

    let countries: Vec<_> = COUNTRY.captures_iter(said).filter_map(|country| Some(country.get(1)?.range())).collect();
    changed |= countries.into_iter().fold(false, |changed, country| write_over(&mut said[country], b'0') | changed);

    let boxes: Vec<_> = BOX.find_iter(said).map(|found| found.start()).collect();
    let mut free = 0;
    for at in boxes {
        let length = usize::from(said[at + 1]) << 16 | usize::from(said[at + 2]) << 8 | usize::from(said[at + 3]);
        if at >= free
            && let Some(whole) = said.get_mut(at..at + length).filter(|whole| whole.len() > 12)
        {
            whole[4..8].copy_from_slice(b"free");
            whole[8..].fill(0);
            free = at + length;
            changed = true;
        }
    }

    let presses: Vec<_> = PRESS.find_iter(said).take(MOST).map(|found| found.end()).collect();
    for at in presses {
        changed |= forget_press(said, at).unwrap_or(false);
    }

    let blocks: Vec<_> = BLOCK.find_iter(said).map(|found| found.start()).collect();
    let mut read = 0;
    for at in blocks {
        if let Some(mut block) = Block::of(&mut said[at..]) {
            changed |= block.forget_place(notes);
            read += 1;
            if read == MOST {
                break;
            }
        }
    }
    changed
}

/// Fills `place` with `byte`, and says whether it held anything else.
fn write_over(place: &mut [u8], byte: u8) -> bool {
    let said = place.iter().any(|b| *b != byte);
    place.fill(byte);
    said
}

/// The words of the press, whose block goes on at `at` in `said`: its name, its length, then each word with its number.
fn forget_press(said: &mut [u8], at: usize) -> Option<bool> {
    // The name and its length take an even number of bytes.
    let at = at + (usize::from(*said.get(at)?) + 2) / 2 * 2;
    let length = u32::from_be_bytes(said.get(at..at + 4)?.try_into().ok()?);
    let words = said.get_mut(at + 4..)?;
    let end = words.len().min(length.min(0xFFFF) as usize);
    Some(forget_in_words(&mut words[..end]))
}

/// The city, the country and the like, among numbered words.
fn forget_in_words(words: &mut [u8]) -> bool {
    let (mut at, mut changed) = (0, false);
    while let Some(&[0x1C, record, number, high, low]) = words.get(at..at + 5) {
        at += 5;
        let end = (at + usize::from(u16::from_be_bytes([high, low]))).min(words.len());
        if record == 2 && matches!(number, 26 | 27 | 90 | 92 | 95 | 100 | 101) {
            changed |= write_over(&mut words[at..end], b' ');
        }
        at = end;
    }
    changed
}

/// An Exif block: directories that point to one another, each a count, entries of twelve bytes and where the next one is.
struct Block<'a> {
    bytes: &'a mut [u8],
    little: bool,
}

impl<'a> Block<'a> {
    /// The block that `bytes` start with, when there is a directory where it says.
    fn of(bytes: &'a mut [u8]) -> Option<Self> {
        let little = bytes.first() == Some(&b'I');
        let block = Block { bytes, little };
        let first = block.long(4).filter(|&at| at >= 8)?;
        block.entries(first)?;
        Some(block)
    }

    fn short(&self, at: usize) -> Option<u16> {
        let two = self.bytes.get(at..at.checked_add(2)?)?.try_into().ok()?;
        Some(if self.little { u16::from_le_bytes(two) } else { u16::from_be_bytes(two) })
    }

    fn long(&self, at: usize) -> Option<usize> {
        let four = self.bytes.get(at..at.checked_add(4)?)?.try_into().ok()?;
        usize::try_from(if self.little { u32::from_le_bytes(four) } else { u32::from_be_bytes(four) }).ok()
    }

    /// How many entries the directory at `at` has, when there can be one there.
    fn entries(&self, at: usize) -> Option<usize> {
        let count = usize::from(self.short(at)?);
        let fits = (1..=1000).contains(&count) && at + 2 + 12 * count <= self.bytes.len();
        (fits && size_of_one(self.short(at + 4)?).is_some()).then_some(count)
    }

    /// Where the value of the entry at `at` is: in it when it is short.
    fn value(&self, at: usize) -> Option<Range<usize>> {
        let length = self.long(at + 4)?.checked_mul(size_of_one(self.short(at + 2)?)?)?;
        let start = if length <= 4 { at + 8 } else { self.long(at + 8)? };
        let end = start.checked_add(length)?;
        (end <= self.bytes.len()).then_some(start..end)
    }

    /// Takes the place out of every directory, and says whether there was one.
    fn forget_place(&mut self, notes: Notes) -> bool {
        let (mut changed, mut read) = (false, 0);
        let mut to_read: Vec<usize> = self.long(4).into_iter().collect();
        while let Some(directory) = to_read.pop()
            && read < 32
        {
            read += 1;
            let Some(mut count) = self.entries(directory) else { continue };
            let mut i = 0;
            while i < count {
                let entry = directory + 2 + 12 * i;
                match self.short(entry) {
                    // The place, in a directory of its own.
                    Some(0x8825) => {
                        if let Some(place) = self.long(entry + 8) {
                            self.clear(place);
                        }
                        count -= 1;
                        self.take_out(directory, count, entry);
                        changed = true;
                        continue;
                    }
                    // The details, and the directories of other pictures.
                    Some(0x8769 | 0x014A) => {
                        let others = self.value(entry).into_iter().flatten().step_by(4).take(16);
                        to_read.extend(others.filter_map(|at| self.long(at)));
                    }
                    Some(0x927C) if notes == Notes::Unread => {
                        if let Some(own) = self.value(entry).map(|at| &mut self.bytes[at])
                            && !own.starts_with(b"Apple iOS\0")
                        {
                            changed |= write_over(own, 0);
                        }
                    }
                    Some(0x83BB) => {
                        changed |= self.value(entry).is_some_and(|words| forget_in_words(&mut self.bytes[words]));
                    }
                    _ => {}
                }
                i += 1;
            }
            to_read.extend(self.long(directory + 2 + 12 * count).filter(|&next| next != 0));
        }
        changed
    }

    /// Clears the directory at `at` and what its entries point to.
    fn clear(&mut self, at: usize) {
        let Some(count) = self.entries(at).filter(|&count| count <= 64) else { return };
        for entry in (at + 2..).step_by(12).take(count) {
            if let Some(value) = self.value(entry).filter(|value| value.len() <= 4096) {
                self.bytes[value].fill(0);
            }
        }
        let end = (at + 2 + 12 * count + 4).min(self.bytes.len());
        self.bytes[at..end].fill(0);
    }

    /// Takes `entry` out of `directory`, which has `left` other ones: those that follow it take its room.
    fn take_out(&mut self, directory: usize, left: usize, entry: usize) {
        let count = u16::try_from(left).unwrap_or_default();
        let count = if self.little { count.to_le_bytes() } else { count.to_be_bytes() };
        self.bytes[directory..directory + 2].copy_from_slice(&count);
        let end = (directory + 2 + 12 * (left + 1) + 4).min(self.bytes.len());
        self.bytes.copy_within(entry + 12..end, entry);
        self.bytes[end - 12..end].fill(0);
    }
}

/// The size of one value of each kind that an Exif block has.
fn size_of_one(kind: u16) -> Option<usize> {
    match kind {
        1 | 2 | 6 | 7 | 129 => Some(1),
        3 | 8 => Some(2),
        4 | 9 | 11 | 13 => Some(4),
        5 | 10 | 12 => Some(8),
        _ => None,
    }
}

#[cfg(test)]
#[path = "photo_place_tests.rs"]
mod tests;
