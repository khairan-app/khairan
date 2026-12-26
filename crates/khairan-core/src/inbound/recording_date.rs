//! When a recording was made, as its own file says: an MP4 or QuickTime file (`mvhd`), a WAV of a
//! dictation machine (`bext`), else a date and a time in its name. The dates of the file itself are
//! those of its last copy once it was sent from a phone. Everything read here is untrusted and
//! bounded: a few small headers, never the sound.

use std::io::{Read, Seek, SeekFrom};

use jiff::civil::DateTime;
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};

/// Boxes or chunks looked at on one level before giving up.
const MAX_BLOCKS: usize = 200;

/// Seconds from 1904-01-01, where an MP4 file counts from, to 1970-01-01.
const MP4_EPOCH: i64 = 2_082_844_800;

/// Longest recording whose length is taken off the hour at which it ended.
const MAX_LENGTH: SignedDuration = SignedDuration::from_hours(24);

/// When the recording started: what the file holds, else what its name says. `None` when neither
/// does, or when the date cannot be right (before 2000, a clock never set; after `now`).
pub(super) fn started_at<R: Read + Seek>(file: &mut R, name: &str, tz: &TimeZone, now: Timestamp) -> Option<Timestamp> {
    let earliest = Timestamp::from_second(946_684_800 + 24 * 3600).ok()?;
    let likely = |t: &Timestamp| *t >= earliest && *t <= now;
    let local = |d: DateTime| d.to_zoned_datetime(tz.clone()).ok().map(|z| z.timestamp());
    mp4(file).filter(likely).or_else(|| wave(file).and_then(local).filter(likely)).or_else(|| in_name(name).and_then(local).filter(likely))
}

/// `N` bytes at `at`.
fn bytes<const N: usize, R: Read + Seek>(file: &mut R, at: u64) -> Option<[u8; N]> {
    let mut out = [0; N];
    file.seek(SeekFrom::Start(at)).ok()?;
    file.read_exact(&mut out).ok()?;
    Some(out)
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    b.get(at..at + 4)?.try_into().ok().map(u32::from_be_bytes)
}

fn u64_at(b: &[u8], at: usize) -> Option<u64> {
    b.get(at..at + 8)?.try_into().ok().map(u64::from_be_bytes)
}

/// Where the content of the box `kind` starts, among those that follow each other from `at` to `end`.
fn mp4_box<R: Read + Seek>(file: &mut R, kind: &[u8; 4], mut at: u64, end: u64) -> Option<(u64, u64)> {
    for _ in 0..MAX_BLOCKS {
        let head: [u8; 8] = bytes(file, at)?;
        let (header, size) = match u32_at(&head, 0)? {
            // To the end of the file.
            0 => (8, end.checked_sub(at)?),
            1 => (16, u64::from_be_bytes(bytes(file, at + 8)?)),
            n => (8, u64::from(n)),
        };
        let next = at.checked_add(size).filter(|&n| size >= header && n <= end)?;
        if &head[4..] == kind {
            return Some((at + header, next));
        }
        at = next;
    }
    None
}

/// The date of an MP4 or QuickTime file. Android's recorders write the hour at which the recording
/// **ended** (`MPEG4Writer`: the same hour twice, brand `mp42` or `3gp4`, version 0, `isom` first):
/// its length is then taken off.
fn mp4<R: Read + Seek>(file: &mut R) -> Option<Timestamp> {
    let end = file.seek(SeekFrom::End(0)).ok()?;
    let first: [u8; 8] = bytes(file, 0)?;
    if ![b"ftyp", b"moov", b"mdat", b"wide", b"free", b"skip"].iter().any(|kind| &first[4..] == *kind) {
        return None;
    }
    let (moov, moov_end) = mp4_box(file, b"moov", 0, end)?;
    let (at, _) = mp4_box(file, b"mvhd", moov, moov_end)?;
    let b: [u8; 32] = bytes(file, at)?;
    let (created, changed, scale, length) = match b[0] {
        0 => (u64::from(u32_at(&b, 4)?), u64::from(u32_at(&b, 8)?), u32_at(&b, 12)?, u64::from(u32_at(&b, 16)?)),
        1 => (u64_at(&b, 4)?, u64_at(&b, 12)?, u32_at(&b, 20)?, u64_at(&b, 24)?),
        _ => return None,
    };
    let date = Timestamp::from_second(i64::try_from(created).ok()?.checked_sub(MP4_EPOCH)?).ok()?;
    let brands: Option<[u8; 20]> = bytes(file, 0);
    let android = brands.is_some_and(|b| {
        &b[4..8] == b"ftyp" && (&b[8..12] == b"mp42" || &b[8..12] == b"3gp4") && b[12..16] == [0; 4] && &b[16..20] == b"isom"
    });
    if !android || created != changed || scale == 0 {
        return Some(date);
    }
    let length = SignedDuration::from_secs(i64::try_from(length / u64::from(scale)).ok()?);
    if length > MAX_LENGTH { Some(date) } else { date.checked_sub(length).ok() }
}

/// The date of a broadcast WAV, which dictation machines and field recorders write: the local hour of
/// the start (EBU Tech 3285, `OriginationDate` and `OriginationTime`).
fn wave<R: Read + Seek>(file: &mut R) -> Option<DateTime> {
    let head: [u8; 12] = bytes(file, 0)?;
    if !(head.starts_with(b"RIFF") || head.starts_with(b"RF64")) || &head[8..] != b"WAVE" {
        return None;
    }
    let mut at: u64 = 12;
    for _ in 0..MAX_BLOCKS {
        let chunk: [u8; 8] = bytes(file, at)?;
        let size = u64::from(u32::from_le_bytes(chunk[4..].try_into().ok()?));
        if &chunk[..4] == b"bext" {
            // After a description (256 bytes), who made it (32) and its reference (32).
            let date: [u8; 18] = bytes(file, at + 8 + 320)?;
            return in_name(&format!("{} {}", str::from_utf8(&date[..10]).ok()?, str::from_utf8(&date[10..]).ok()?));
        }
        at = at.checked_add(8 + size + size % 2)?;
    }
    None
}

/// A full date followed by an hour, as recorders name their files: `20261226_103000`,
/// `2026-12-26 10.30`, `2026-12-26T10-30-00`. A date alone, or a year on two digits, is no answer.
fn in_name(name: &str) -> Option<DateTime> {
    let text: Vec<char> = name.chars().take(300).collect();
    (0..text.len()).filter(|&i| i == 0 || !text[i - 1].is_ascii_digit()).find_map(|i| date_and_hour(&text[i..]))
}

fn date_and_hour(text: &[char]) -> Option<DateTime> {
    let mut at = 0;
    let mut digits = |count: usize, separators: &[char], optional: bool| -> Option<i16> {
        let mut from = at;
        let separated = text.get(from).is_some_and(|c| separators.contains(c));
        from += usize::from(separated);
        if !separated && !optional {
            return None;
        }
        let part = text.get(from..from + count)?;
        let n = part.iter().try_fold(0i16, |n, c| Some(n * 10 + i16::try_from(c.to_digit(10)?).ok()?))?;
        at = from + count;
        Some(n)
    };
    let year = digits(4, &[], true)?;
    let month = digits(2, &['-', '_', '.', '/', ':'], true)?;
    let day = digits(2, &['-', '_', '.', '/', ':'], true)?;
    let hour = digits(2, &['-', '_', ' ', 'T', '.'], false)?;
    let minute = digits(2, &['-', '_', '.', ':', 'h'], true)?;
    let second = digits(2, &['-', '_', '.', ':', 'm'], true).unwrap_or(0);
    let part = |n: i16| i8::try_from(n).ok();
    DateTime::new(year, part(month)?, part(day)?, part(hour)?, part(minute)?, part(second)?, 0).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn now() -> Timestamp {
        "2026-12-26T12:00:00Z".parse().unwrap()
    }

    fn paris() -> TimeZone {
        TimeZone::get("Europe/Paris").unwrap()
    }

    fn found(file: &[u8], name: &str) -> Option<String> {
        started_at(&mut Cursor::new(file), name, &paris(), now()).map(|t| t.to_string())
    }

    fn mp4_part(kind: &[u8; 4], content: &[u8]) -> Vec<u8> {
        [&u32::try_from(content.len() + 8).unwrap().to_be_bytes()[..], kind, content].concat()
    }

    /// A film header: made at `created`, changed at `changed`, `length` seconds long.
    fn mvhd(created: &str, changed: &str, length: u32) -> Vec<u8> {
        let hour = |t: &str| u32::try_from(t.parse::<Timestamp>().unwrap().as_second() + MP4_EPOCH).unwrap().to_be_bytes();
        let content = [&[0; 4][..], &hour(created), &hour(changed), &1000u32.to_be_bytes(), &(length * 1000).to_be_bytes(), &[0; 80]];
        mp4_part(b"mvhd", &content.concat())
    }

    fn mp4_file(brands: &[u8], mvhd: &[u8]) -> Vec<u8> {
        [mp4_part(b"ftyp", brands), mp4_part(b"mdat", &[7; 500]), mp4_part(b"moov", &[&mp4_part(b"free", &[0; 9])[..], mvhd].concat())]
            .concat()
    }

    fn wav(date: &str) -> Vec<u8> {
        let mut bext = vec![0; 320];
        bext.extend(date.bytes());
        bext.resize(602, 0);
        let chunk = |kind: &[u8; 4], content: &[u8]| [kind, &u32::try_from(content.len()).unwrap().to_le_bytes()[..], content].concat();
        // An odd chunk first: chunks start on an even byte.
        [&b"RIFF\0\0\0\0WAVE"[..], &chunk(b"junk", &[0; 3]), &[0], &chunk(b"bext", &bext), &chunk(b"data", &[0; 64])].concat()
    }

    #[test]
    fn a_phone_file_says_when_it_was_made_whatever_the_date_of_the_copy() {
        let apple = mp4_file(b"M4A \0\0\0\0M4A mp42isom", &mvhd("2026-12-14T09:02:00Z", "2026-12-14T09:47:00Z", 2700));
        assert_eq!(found(&apple, "Atelier Hublot.m4a").as_deref(), Some("2026-12-14T09:02:00Z"));
        // Written once the recording is over: 45 minutes are taken off.
        let android = mp4_file(b"mp42\0\0\0\0isommp42", &mvhd("2026-12-14T09:47:00Z", "2026-12-14T09:47:00Z", 2700));
        assert_eq!(found(&android, "Voice 001.m4a").as_deref(), Some("2026-12-14T09:02:00Z"));
        let exported = mp4_file(b"mp42\0\0\0\x01isommp42", &mvhd("2026-12-14T09:47:00Z", "2026-12-14T09:47:00Z", 2700));
        assert_eq!(found(&exported, "film.mp4").as_deref(), Some("2026-12-14T09:47:00Z"), "another tool: its date as it is");
    }

    #[test]
    fn the_long_forms_of_an_mp4_are_read() {
        let made = u64::try_from("2026-12-14T09:02:00Z".parse::<Timestamp>().unwrap().as_second() + MP4_EPOCH).unwrap();
        let long = [&[1, 0, 0, 0][..], &made.to_be_bytes(), &made.to_be_bytes(), &1000u32.to_be_bytes(), &5000u64.to_be_bytes(), &[0; 80]];
        let film = mp4_part(b"moov", &mp4_part(b"mvhd", &long.concat()));
        // A sound over 4 GB gives its size on 64 bits, and the last box may go to the end of the file.
        let mut file = mp4_part(b"ftyp", b"qt  \0\0\0\0qt  ");
        file.extend([&1u32.to_be_bytes()[..], b"mdat", &(16u64 + 40).to_be_bytes(), &[7; 40]].concat());
        file.extend(film);
        assert_eq!(found(&file, "x.mov").as_deref(), Some("2026-12-14T09:02:00Z"));
        let last = file.len() - (8 + 8 + long.concat().len());
        file[last..last + 4].copy_from_slice(&[0; 4]);
        assert_eq!(found(&file, "x.mov").as_deref(), Some("2026-12-14T09:02:00Z"));
    }

    #[test]
    fn a_dictation_machine_writes_the_local_hour_of_the_start() {
        assert_eq!(found(&wav("2026-12-1410:02:00"), "DM670001.wav").as_deref(), Some("2026-12-14T09:02:00Z"));
        assert_eq!(found(&wav("2026:12:1410-02-00"), "DM670001.wav").as_deref(), Some("2026-12-14T09:02:00Z"));
        assert_eq!(found(&wav(""), "DM670001.wav"), None);
    }

    #[test]
    fn else_the_name_says_it() {
        for name in [
            "20261214_100200.mp3",
            "REC-20261214-100200.mp3",
            "2026-12-14 10.02.00.ogg",
            "audio_2026-12-14_10-02-00.ogg",
            "Point 2026-12-14T10:02.mp3",
            "2026-12-14 10h02.mp3",
        ] {
            assert_eq!(found(b"ID3\x04", name).as_deref(), Some("2026-12-14T09:02:00Z"), "{name}");
        }
        for name in [
            "Atelier.mp3",
            "2026-12-14.mp3",
            "20261214.mp3",
            "261214_100200.mp3",
            "Point 2026 12.mp3",
            "20261340_100200.mp3",
            "120261214_1002.mp3",
        ] {
            assert_eq!(found(b"ID3\x04", name), None, "{name}");
        }
        // What the file holds comes first.
        let file = mp4_file(b"M4A \0\0\0\0M4A ", &mvhd("2026-12-14T09:02:00Z", "2026-12-14T09:02:00Z", 60));
        assert_eq!(found(&file, "2026-12-20 10.00.00.m4a").as_deref(), Some("2026-12-14T09:02:00Z"));
    }

    #[test]
    fn a_date_that_cannot_be_right_is_no_answer() {
        for date in ["1970-01-01T00:00:00Z", "2000-01-01T00:12:00Z", "2027-06-01T09:00:00Z"] {
            let file = mp4_file(b"M4A \0\0\0\0M4A ", &mvhd(date, date, 60));
            assert_eq!(found(&file, "x.m4a"), None, "{date}");
        }
        let none = mp4_file(b"M4A \0\0\0\0M4A ", &mp4_part(b"mvhd", &[0; 100]));
        assert_eq!(found(&none, "2026-12-14 10.02.m4a").as_deref(), Some("2026-12-14T09:02:00Z"), "no date inside: the name's");
        assert_eq!(found(b"", "2027-06-01 10.00.mp3"), None);
    }

    #[test]
    fn a_damaged_file_is_read_neither_for_long_nor_wrongly() {
        let whole = mp4_file(b"M4A \0\0\0\0M4A ", &mvhd("2026-12-14T09:02:00Z", "2026-12-14T09:02:00Z", 60));
        for cut in 0..whole.len() {
            let _ = found(&whole[..cut], "x.m4a");
        }
        for (at, value) in (0..whole.len()).flat_map(|at| [0, 1, 0x7F, 0xFF].map(|v| (at, v))) {
            let mut file = whole.clone();
            file[at] = value;
            let _ = found(&file, "x.m4a");
        }
        // Thousands of empty boxes: given up after a few.
        let many = [mp4_part(b"ftyp", b"M4A "), mp4_part(b"free", b"").repeat(100_000), whole].concat();
        assert_eq!(found(&many, "x.m4a"), None);
        let recording = wav("2026-12-1410:02:00");
        for cut in 0..recording.len() {
            let _ = found(&recording[..cut], "x.wav");
        }
    }
}
