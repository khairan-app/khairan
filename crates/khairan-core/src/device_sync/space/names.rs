//! What is where in the space, and what the names of the files of a device say: which ones to read, in which
//! order, and which ones are of no use any more.
//!
//! A place is written with `/` on every system: it is part of what seals the file that is there.

use crate::device_sync::stamp::DeviceId;
pub(super) use crate::device_sync::wire::epoch_in_names;
use std::collections::BTreeSet;
use std::fmt;

/// Says whose space it is.
pub(super) const MARKER: &str = "khairan-sync.json";
/// Where the files of the devices are, each device in a folder of its own.
pub(super) const DEVICES: &str = "devices";
/// Where the contents of attachments are.
pub(super) const CONTENTS: &str = "files";
/// Where a computer that joins by the space is answered.
pub(super) const JOIN: &str = "join";
/// How the name of a sealed file ends.
pub(super) const SEALED: &str = ".kdat";
/// How a client of Nextcloud that does not keep a file here ends its name.
pub(super) const NOT_HERE: &str = ".nextcloud";

/// What a file of a device holds: the objects that had the numbers `first` to `last`, as they were when the
/// numbering of the device had reached `upto`. Written `<written>-<epoch>-<first>-<last>-<upto>.kdat`, the epoch in
/// 8 hexadecimal digits, the others in 10 decimal ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct Part {
    /// Greater than that of every file the device wrote before.
    pub written: u64,
    /// The start of the name of the numbering.
    pub epoch: u32,
    pub first: u64,
    pub last: u64,
    pub upto: u64,
}

impl fmt::Display for Part {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Part { written, epoch, first, last, upto } = self;
        write!(f, "{written:010}-{epoch:08x}-{first:010}-{last:010}-{upto:010}{SEALED}")
    }
}

impl Part {
    fn parse(name: &str) -> Option<Part> {
        let mut fields = name.strip_suffix(SEALED)?.split('-');
        let mut number = |digits: usize, radix: u32| {
            let text = fields.next()?;
            let is_digit = |b: u8| b.is_ascii_digit() || (radix == 16 && (b'a'..=b'f').contains(&b));
            if text.len() != digits || !text.bytes().all(is_digit) {
                return None;
            }
            u64::from_str_radix(text, radix).ok()
        };
        let (written, epoch) = (number(10, 10)?, number(8, 16)?);
        let (first, last, upto) = (number(10, 10)?, number(10, 10)?, number(10, 10)?);
        let whole = fields.next().is_none() && 0 < first && first <= last && last <= upto;
        whole.then_some(Part { written, epoch: u32::try_from(epoch).ok()?, first, last, upto })
    }

    /// Whether nothing was left to say after it.
    pub(super) fn is_end(self) -> bool {
        self.last == self.upto
    }
}

/// The place of what is called `name` in the folder of `device`.
pub(super) fn place_of(device: DeviceId, name: impl fmt::Display) -> String {
    format!("{DEVICES}/{device}/{name}")
}

/// A file, and its size.
pub(super) type Sized = (Part, u64);

/// The files of a device, as their names say. A name the device did not give is no file of its own: what a drive
/// called « … (conflicted copy) » is for that device alone to delete.
#[derive(Debug, Default)]
pub(super) struct Files {
    /// The last written first.
    all: Vec<Sized>,
    strays: Vec<String>,
}

impl Files {
    /// Those of the folder that holds the files `named`, each with its size.
    pub(super) fn of(named: impl IntoIterator<Item = (String, u64)>) -> Files {
        let mut files = Files::default();
        for (name, size) in named {
            match Part::parse(name.strip_suffix(NOT_HERE).unwrap_or(&name)) {
                Some(part) => files.all.push((part, size)),
                None if name.contains(SEALED) => files.strays.push(name),
                None => {}
            }
        }
        files.all.sort_unstable_by(|a, b| b.cmp(a));
        files
    }

    /// The last one written.
    pub(super) fn newest(&self) -> Option<Part> {
        self.all.first().map(|(part, _)| *part)
    }

    /// All of them, the last one written first.
    pub(super) fn parts(&self) -> impl Iterator<Item = Part> + '_ {
        self.all.iter().map(|(part, _)| *part)
    }

    /// The same, with their sizes.
    pub(super) fn sized(&self) -> impl Iterator<Item = Sized> + '_ {
        self.all.iter().copied()
    }

    /// Those that have these numbers.
    pub(super) fn numbered(mut self, numbers: &BTreeSet<u64>) -> Files {
        self.all.retain(|(part, _)| numbers.contains(&part.written));
        self
    }

    /// The names of the copies the drive made.
    pub(super) fn strays(&self) -> &[String] {
        &self.strays
    }

    /// The numberings that have files there, the last one that was written first.
    fn epochs(&self) -> Vec<u32> {
        let mut epochs = Vec::new();
        for part in self.parts() {
            if !epochs.contains(&part.epoch) {
                epochs.push(part.epoch);
            }
        }
        epochs
    }

    /// The files to read, in this order, to know the device as it was at the last moment they tell of it, for whoever
    /// knows what had a number up to `since`. `None`: nothing is newer, or a file that is needed is missing.
    ///
    /// They hold every number from there to the end of the numbering at that moment, and none was read later. An
    /// object that had the number `n` then has had it since it was given, and was not changed meanwhile: the file of
    /// theirs that holds `n` has it as it was then.
    pub(super) fn way(&self, epoch: u32, since: u64, is_shut: &dyn Fn(Part) -> bool) -> Option<Vec<Sized>> {
        let usable: Vec<Sized> = self.all.iter().copied().filter(|(part, _)| part.epoch == epoch && !is_shut(*part)).collect();
        let mut ends: Vec<u64> = usable.iter().filter(|(part, _)| part.is_end() && part.last > since).map(|(part, _)| part.last).collect();
        ends.sort_unstable();
        while let Some(end) = ends.pop() {
            let (mut way, mut at) = (Vec::new(), since);
            // Of several, the last written: the smaller ones it stands for may go at any time.
            while let Some(next) = usable.iter().find(|(part, _)| part.upto <= end && part.first <= at + 1 && at < part.last) {
                way.push(*next);
                at = next.0.last;
            }
            if at == end {
                return Some(way);
            }
            // The files of an earlier moment are among these: they go no further.
            ends.retain(|earlier| *earlier <= at);
        }
        None
    }

    /// [`Files::way`] for whoever read the device as far as `at`, in its last numbering that is whole there.
    pub(super) fn news(&self, at: Option<(u32, u64)>, is_shut: &dyn Fn(Part) -> bool) -> Option<Vec<Sized>> {
        for epoch in self.epochs() {
            match at.filter(|(read, _)| *read == epoch) {
                Some((_, since)) => return self.way(epoch, since, is_shut),
                None => {
                    let way = self.way(epoch, 0, is_shut);
                    if way.is_some() {
                        return way;
                    }
                }
            }
        }
        None
    }
}

/// What a device said at once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Run {
    /// The number it goes on from.
    pub after: u64,
    /// Bytes of its files.
    pub size: u64,
}

/// What was said by the files `way`, from the first number on.
pub(super) fn runs(way: &[Sized]) -> Vec<Run> {
    let mut runs = Vec::new();
    let mut run = Run { after: 0, size: 0 };
    for (part, size) in way {
        run.size += size;
        if part.is_end() {
            runs.push(run);
            run = Run { after: part.last, size: 0 };
        }
    }
    runs
}

#[cfg(test)]
#[path = "names_tests.rs"]
mod tests;
