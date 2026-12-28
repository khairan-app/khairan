//! Photos made up byte by byte, each with the place where a camera or a program writes it.

use super::*;
use std::time::{Duration, Instant};

/// Where these photos say they were taken, in each way of writing it.
const NORTH: [u8; 24] = *b"\0\0\0\x30\0\0\0\x01\0\0\0\x33\0\0\0\x01\0\0\x0B\xD0\0\0\0\x64";
const EAST: [u8; 24] = *b"\0\0\0\x02\0\0\0\x01\0\0\0\x11\0\0\0\x01\0\0\x0F\x64\0\0\0\x64";
const WORDS: [&[u8]; 7] = [b"48,51.504", b"2,17.67", b"Verger", b"Hublot", b"+48.8584", b"FRA", &NORTH];

fn holds(bytes: &[u8], word: &[u8]) -> bool {
    bytes.windows(word.len()).any(|w| w == word)
}

/// Checks that nothing in `photo` says where it was taken, and that it did before.
fn no_longer_says(before: &[u8], photo: &[u8], what: &str) {
    assert!(WORDS.iter().any(|word| holds(before, word)), "{what}: it said nothing to begin with");
    for word in WORDS.iter().chain([&&EAST[..]]) {
        assert!(!holds(photo, word), "{what}: still says {}", String::from_utf8_lossy(word));
    }
    assert_eq!(photo.len(), before.len(), "{what}: the same length");
}

/// A directory of an Exif block: what each entry is, and where the next directory is.
struct Exif {
    little: bool,
}

impl Exif {
    fn short(&self, n: u16) -> [u8; 2] {
        if self.little { n.to_le_bytes() } else { n.to_be_bytes() }
    }

    fn long(&self, n: usize) -> [u8; 4] {
        let n = u32::try_from(n).unwrap();
        if self.little { n.to_le_bytes() } else { n.to_be_bytes() }
    }

    fn entry(&self, tag: u16, kind: u16, count: usize, value: [u8; 4]) -> Vec<u8> {
        [&self.short(tag)[..], &self.short(kind), &self.long(count), &value].concat()
    }

    fn directory(&self, entries: &[Vec<u8>], next: usize) -> Vec<u8> {
        [&self.short(u16::try_from(entries.len()).unwrap())[..], &entries.concat(), &self.long(next)].concat()
    }

    /// What a camera writes, `notes` being its own (which other programs do not read): upright or not, the day, and the place when
    /// `place` is asked for. Without it: what is left once it was taken out, at the same length.
    fn block(&self, place: bool, notes: &[u8]) -> Vec<u8> {
        // 8: the first directory (four entries), its texts, the details, the place, the small copy.
        let first = 8;
        let make = first + 2 + 4 * 12 + 4;
        let details = make + 10;
        let day = details + 2 + 2 * 12 + 4;
        let own = day + 20;
        let gps = own + notes.len();
        let numbers = gps + 2 + 5 * 12 + 4;
        let small = numbers + 48;
        let padded = |two: &[u8; 2]| [two[0], two[1], 0, 0];
        let mut entries = vec![
            self.entry(0x010F, 2, 10, self.long(make)),
            self.entry(0x0112, 3, 1, padded(&self.short(6))),
            self.entry(0x8769, 4, 1, self.long(details)),
        ];
        let first_directory = if place {
            entries.push(self.entry(0x8825, 4, 1, self.long(gps)));
            self.directory(&entries, small)
        } else {
            [self.directory(&entries, small), vec![0; 12]].concat()
        };
        let place = if place {
            let gps = [
                self.entry(0, 1, 4, [2, 3, 0, 0]),
                self.entry(1, 2, 2, *b"N\0\0\0"),
                self.entry(2, 5, 3, self.long(numbers)),
                self.entry(3, 2, 2, *b"E\0\0\0"),
                self.entry(4, 5, 3, self.long(numbers + 24)),
            ];
            [self.directory(&gps, 0), NORTH.to_vec(), EAST.to_vec()].concat()
        } else {
            vec![0; 2 + 5 * 12 + 4 + 48]
        };
        [
            if self.little { b"II*\0".to_vec() } else { b"MM\0*".to_vec() },
            self.long(first).to_vec(),
            first_directory,
            b"Appareil\0\0".to_vec(),
            self.directory(&[self.entry(0x9003, 2, 20, self.long(day)), self.entry(0x927C, 7, notes.len(), self.long(own))], 0),
            b"2026:12:28 10:20:30\0".to_vec(),
            notes.to_vec(),
            place,
            self.directory(&[self.entry(0x0103, 3, 1, padded(&self.short(6)))], 0),
        ]
        .concat()
    }
}

const LITTLE: Exif = Exif { little: true };
const BIG: Exif = Exif { little: false };

/// A segment of a JPEG: its marker, its length, what it holds.
fn segment(marker: u8, holds: &[u8]) -> Vec<u8> {
    let length = u16::try_from(holds.len() + 2).unwrap().to_be_bytes();
    [&[0xFF, marker], &length[..], holds].concat()
}

/// What draws the picture, with bytes that look like all that is searched for.
fn picture() -> Vec<u8> {
    [
        segment(0xDB, b"II*\0\x08\0\0\0:city=\"Verge\"<a:City>Verge</a:City>"),
        segment(0xDA, b"\x01\x01\0\0\0\0"),
        b"\x12\xFF\0MM\0*\0\0\0\x08\xFF\xD0:city=\"Verge\"+12.3456+123.456/<a:City>Verge</a:City>".to_vec(),
    ]
    .concat()
}

/// The place in the words of XMP, `at` being what stands where the value was.
fn xmp(at: impl Fn(&str) -> String) -> Vec<u8> {
    format!(
        "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF><rdf:Description xmp:CreateDate=\"2026-12-28\" exif:GPSLatitude=\"{}\" \
         exif:GPSLongitude = '{}' photoshop:City=\"\" dc:title=\"Le balcon\" hdrgm:Version=\"1.0\">\
         <photoshop:City>{}</photoshop:City><Iptc4xmpExt:LocationShown rdf:parseType=\"Resource\">{}</Iptc4xmpExt:LocationShown>\
         <Iptc4xmpCore:CountryCode/><dc:subject>plan</dc:subject></rdf:Description></rdf:RDF></x:xmpmeta>",
        at("48,51.504N"),
        at("2,17.67E"),
        at("Hublot"),
        at("<rdf:li><Iptc4xmpExt:City>Hublot</Iptc4xmpExt:City></rdf:li>"),
    )
    .into_bytes()
}

/// The words that programs of the press write: a title, then the place.
fn press(at: impl Fn(&[u8]) -> Vec<u8>) -> Vec<u8> {
    let word = |id: u8, text: &[u8]| [&[0x1C, 2, id, 0, u8::try_from(text.len()).unwrap()], text].concat();
    let words = [word(5, b"Le balcon"), word(90, &at(b"Hublot")), word(100, &at(b"FRA")), word(120, b"Une vue")].concat();
    let size = u32::try_from(words.len()).unwrap().to_be_bytes();
    let filling = &b"\0"[..words.len() % 2];
    [&b"Photoshop 3.0\x008BIM\x04\x04\0\0"[..], &size, &words, filling, b"8BIM\x04\x25\0\0\0\0\0\x01x\0"].concat()
}

fn blank(text: &str) -> String {
    " ".repeat(text.len())
}

/// A photo with everything a phone writes in it, in the order it does: with the place, or as it is once the place is out.
fn photo(place: bool) -> Vec<u8> {
    let words = |text: &str| if place { text.to_owned() } else { blank(text) };
    let bytes = |text: &[u8]| if place { text.to_vec() } else { vec![b' '; text.len()] };
    let boxed = |name: &[u8; 4], holds: &[u8]| [&u32::try_from(holds.len() + 8).unwrap().to_be_bytes()[..], name, holds].concat();
    let shown = b"\0\0\0\0\x15\xC7Verger\0\x01\0\x02\x4B\x53\0\x30\xDB\x8A\0\0\0\0earth\0\0";
    let film = [
        &boxed(b"\xA9xyz", &[b"\0\x12\x15\xC7", &bytes(b"+48.8584+002.2945/")[..]].concat())[..],
        &if place { boxed(b"loci", shown) } else { boxed(b"free", &vec![0; shown.len()]) },
        if place { b"MCC_Data208" } else { b"MCC_Data000" },
    ]
    .concat();
    [
        &b"\xFF\xD8"[..],
        &segment(0xE0, b"JFIF\0\x01\x02\x01\0\x48\0\x48\0\0"),
        &segment(0xE1, &[b"Exif\0\0", &BIG.block(place, b"Apple iOS\0notes")[..]].concat()),
        &segment(0xE1, &[b"http://ns.adobe.com/xap/1.0/\0", &xmp(words)[..]].concat()),
        &segment(0xE2, b"ICC_PROFILE\0\x01\x01Display P3"),
        &segment(0xE2, b"MPF\0II*\0\x08\0\0\0"),
        &segment(0xED, &press(bytes)),
        &segment(0xFE, b"Sur le balcon"),
        &picture(),
        b"\xFF\xD9",
        // A second picture, with details of its own, then a film.
        b"\xFF\xD8",
        &segment(0xE1, &[b"Exif\0\0", &LITTLE.block(place, b"Apple iOS\0notes")[..]].concat()),
        &segment(0xDA, b"\x01\x01\0\0\0\0"),
        b"\x9A\xBC\xFF\xD9",
        &film,
    ]
    .concat()
}

#[test]
fn a_photo_no_longer_says_where_it_was_taken() {
    let (before, after) = (photo(true), without_place(&photo(true)).into_owned());
    no_longer_says(&before, &after, "a photo");
    // The day, the device, the way it is turned, the colours, the title, the second picture and the film are as they were.
    assert_eq!(after.escape_ascii().to_string(), photo(false).escape_ascii().to_string());
}

#[test]
fn a_photo_that_does_not_say_it_is_left_alone() {
    let (alone, said) = (photo(false), photo(true));
    assert!(matches!(without_place(&alone), Cow::Borrowed(same) if same == alone));
    let once = without_place(&said).into_owned();
    assert!(matches!(without_place(&once), Cow::Borrowed(same) if same == once));
}

/// The notes a camera writes for its own programs may hold a place too, in a way of its own: only Apple's are known to hold none.
#[test]
fn the_notes_of_a_camera_go_as_well() {
    let notes = b"Panasonic\0\0\0Verger";
    let of = |place, notes: &[u8]| {
        [&b"\xFF\xD8"[..], &segment(0xE1, &[b"Exif\0\0", &LITTLE.block(place, notes)[..]].concat()), &picture()].concat()
    };
    let after = without_place(&of(true, notes)).into_owned();
    assert_eq!(after, of(false, &[0; 18]));
    // Even when the place itself is not written.
    assert_eq!(without_place(&of(false, notes)).into_owned(), of(false, &[0; 18]));
}

/// A chunk of a PNG: its length, its name, what it holds, its checksum.
fn chunk(name: &[u8; 4], holds: &[u8]) -> Vec<u8> {
    let mut sum = flate2::Crc::new();
    sum.update(name);
    sum.update(holds);
    [&u32::try_from(holds.len()).unwrap().to_be_bytes()[..], name, holds, &sum.sum().to_be_bytes()].concat()
}

fn compressed(text: &[u8]) -> Vec<u8> {
    use std::io::Write;
    let mut to = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    to.write_all(text).unwrap();
    to.finish().unwrap()
}

#[test]
fn a_png_no_longer_says_it_and_can_still_be_read() {
    let packet = |text: &[u8]| [b"XML:com.adobe.xmp\0\0\0\0\0", text].concat();
    let small = |text: &[u8]| [&b"XML:com.adobe.xmp\0\x01\0\0\0"[..], &compressed(text)].concat();
    // What a drawing program leaves in its picture, to open it again.
    let drawing = [&b"mxfile\0\0"[..], &compressed(b"<mxfile>un plan</mxfile>")].concat();
    let png = |place: bool| {
        let words = xmp(|text| if place { text.to_owned() } else { blank(text) });
        let gone = |name: &[u8; 4], holds: Vec<u8>| if place { chunk(name, &holds) } else { chunk(b"voId", &vec![0; holds.len()]) };
        [
            &b"\x89PNG\r\n\x1a\n"[..],
            &chunk(b"IHDR", b"\0\0\0\x01\0\0\0\x01\x08\0\0\0\0"),
            &chunk(b"eXIf", &BIG.block(place, b"Apple iOS\0notes")),
            &chunk(b"iTXt", &packet(&words)),
            &gone(b"iTXt", small(&xmp(str::to_owned))),
            &gone(b"tEXt", b"Raw profile type exif\0\nexif\n  8\n4d4d002a".to_vec()),
            &chunk(b"zTXt", &drawing),
            &chunk(b"tEXt", b"Title\0Le balcon"),
            &chunk(b"IDAT", &picture()),
            &chunk(b"IEND", b""),
        ]
        .concat()
    };
    let after = without_place(&png(true)).into_owned();
    no_longer_says(&png(true), &after, "a png");
    assert_eq!(after.escape_ascii().to_string(), png(false).escape_ascii().to_string());
    assert!(matches!(without_place(&after), Cow::Borrowed(_)));
}

#[test]
fn a_webp_no_longer_says_it() {
    let part = |name: &[u8; 4], holds: &[u8]| {
        let filling = &[0][..holds.len() % 2];
        [name, &u32::try_from(holds.len()).unwrap().to_le_bytes()[..], holds, filling].concat()
    };
    let webp = |place: bool| {
        let words = xmp(|text| if place { text.to_owned() } else { blank(text) });
        let parts = [
            part(b"VP8X", b"\x0C\0\0\0\x01\0\0\x01\0\0"),
            part(b"VP8 ", &picture()),
            part(b"EXIF", &LITTLE.block(place, b"Apple iOS\0notes")),
            part(b"XMP ", &words),
        ]
        .concat();
        [&b"RIFF"[..], &u32::try_from(parts.len() + 4).unwrap().to_le_bytes(), b"WEBP", &parts].concat()
    };
    let after = without_place(&webp(true)).into_owned();
    no_longer_says(&webp(true), &after, "a webp");
    assert_eq!(after, webp(false));
}

/// The photos of an iPhone (HEIC), those of its raw camera (DNG), AVIF, JPEG XL: read as they come, their parts are not told apart.
#[test]
fn the_other_kinds_of_photos_no_longer_say_it() {
    let words = |place| xmp(move |text| if place { text.to_owned() } else { blank(text) });
    for start in [&b"\0\0\0\x18ftypheic\0\0\0\0mif1heic"[..], b"\0\0\0\x18ftypavif\0\0\0\0", b"\0\0\0\x0CJXL \r\n\x87\n"] {
        let of = |place: bool| {
            let details = [&b"\0\0\0\x06Exif\0\0"[..], &BIG.block(place, b"Apple iOS\0notes")].concat();
            [start, b"\0\0\0\x10mdat\x12\x34\x56\x78II*\0\xFF\xFF\xFF\xFFMM\0*", &details, &words(place), b"\x9A\xBC"].concat()
        };
        let after = without_place(&of(true)).into_owned();
        no_longer_says(&of(true), &after, &start.escape_ascii().to_string());
        assert_eq!(after, of(false));
    }
    // The notes of a raw photo are needed to draw it.
    for exif in [LITTLE, BIG] {
        let of = |place| [exif.block(place, b"Nikon\0notes to draw it"), words(place)].concat();
        let after = without_place(&of(true)).into_owned();
        no_longer_says(&of(true), &after, "a raw photo");
        assert_eq!(after, of(false));
    }
}

/// The tool that makes most JPEG XL files compresses their details, in a way that nothing here reads: they go whole.
#[test]
fn the_shut_details_of_a_jpeg_xl_go() {
    let boxed = |name: &[u8; 4], holds: &[u8]| [&u32::try_from(holds.len() + 8).unwrap().to_be_bytes()[..], name, holds].concat();
    let file = |shut: &[Vec<u8>], length: &[u8; 4]| {
        let start = b"\0\0\0\x0CJXL \r\n\x87\n\0\0\0\x14ftypjxl \0\0\0\0jxl ";
        [&start[..], &shut.concat(), length, b"jxlc\xFF\x0A\x12\x34"].concat()
    };
    let (exif, words) = (b"Exif\x8B\x05\x80Verger\x03", b"xml \x8B\x02\x80Hublot\x03");
    // The picture's box goes on to the end of the file, as this tool writes it.
    let before = file(&[boxed(b"brob", exif), boxed(b"brob", words), boxed(b"brob", b"jbrd\x01\x02")], &[0; 4]);
    let after = without_place(&before).into_owned();
    let gone = |holds: &[u8]| boxed(b"free", &vec![0; holds.len()]);
    assert_eq!(after, file(&[gone(exif), gone(words), boxed(b"brob", b"jbrd\x01\x02")], &[0; 4]));
    assert!(matches!(without_place(&after), Cow::Borrowed(_)));
}

/// A document, an archive, a film or a page that is attached to a note stays byte for byte what it is.
#[test]
fn what_is_not_a_photo_is_left_alone() {
    let said = xmp(str::to_owned);
    for start in
        [&b""[..], b"\xFF", b"%PDF-1.7 ", b"PK\x03\x04", b"GIF89a", b"\0\0\0\x18ftypmp42", b"\0\0\0\x14ftypqt  ", b"<svg>", b"# Une note "]
    {
        let file = [start, &said, &LITTLE.block(true, b"Panasonic Verger")].concat();
        assert!(matches!(without_place(&file), Cow::Borrowed(same) if same == file), "{}", start.escape_ascii());
    }
}

/// Whatever a byte becomes and wherever the file ends, its length and its picture stay.
#[test]
fn a_damaged_photo_keeps_its_picture() {
    let (photo, drawn) = (photo(true), picture());
    let at = photo.windows(drawn.len()).position(|w| w == drawn).unwrap();
    for end in 0..photo.len() {
        assert_eq!(without_place(&photo[..end]).len(), end);
    }
    for i in 2..photo.len() {
        for byte in [0x00, 0x01, 0x7F, 0xD9, 0xE1, 0xFF] {
            let mut damaged = photo.clone();
            damaged[i] = byte;
            let after = without_place(&damaged);
            assert_eq!(after.len(), photo.len(), "{byte:02X} at {i}");
            // A segment whose length became another one takes the picture for something else, as every program does.
            if i > at + drawn.len() {
                assert_eq!(after[at..at + drawn.len()], drawn, "{byte:02X} at {i}");
            }
        }
    }
}

/// Files full of what is searched for take a time that goes with their length. The budget is ten times what a debug build takes here.
#[test]
fn a_photo_made_to_be_slow_is_not() {
    const HEIC: &[u8] = b"\0\0\0\x18ftypheic\0\0\0\0mif1heic";
    let full = |start: &[u8], of: &[u8]| [start, &of.repeat(2 * 1024 * 1024 / of.len())].concat();
    let place = LITTLE.block(true, b"Panasonic");
    let kinds = [
        ("a scan", full(b"\xFF\xD8\xFF\xDA\0\x02", b"\x42\x43")),
        ("places", full(HEIC, &place)),
        ("blocks", full(HEIC, b"II*\0\x08\0\0\0")),
        ("directories", full(HEIC, b"II*\0\x08\0\0\0\xE8\x03\x25\x88\x04\0\x01\0\0\0\x08\0\0\0")),
        ("words", full(HEIC, b"<a:City>")),
        ("open words", full(HEIC, b" a:City=\"")),
        ("press", full(HEIC, b"8BIM\x04\x04\0\0\0\0\xFF\xFF\x1C\x02\x5A\0\0")),
        ("boxes", full(HEIC, b"\0\x0F\xFF\xFFloci\0\0\0\0")),
        ("numbers", full(HEIC, b"+48.8584")),
        ("chunks", full(b"\x89PNG\r\n\x1a\n", &chunk(b"zTXt", &[&b"a\0\0"[..], &compressed(&[b' '; 60_000])].concat()))),
    ];
    for (what, file) in kinds {
        let started = Instant::now();
        assert_eq!(without_place(&file).len(), file.len());
        let took = started.elapsed();
        assert!(took < Duration::from_secs(10), "{what}: {took:?}");
    }
}
