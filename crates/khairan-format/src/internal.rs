//! Types that the functions of this crate share and that are no part of its interface: the tests of
//! `khairan-core` reach for them through `testing`.

#![allow(missing_docs, reason = "private module: its items only leave the crate through the test hooks")]

use anyhow::Result;

/// Argon2id costs, as the header writes them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KdfParams {
    /// Memory, in KiB.
    pub memory_kib: u32,
    pub iterations: u32,
    pub parallelism: u32,
}

impl KdfParams {
    /// Written by this version: 64 MiB, 3 iterations, 1 lane.
    pub const EXPORT: Self = Self { memory_kib: 64 * 1024, iterations: 3, parallelism: 1 };
    /// The lowest a file may ask for (each cost on its own): 19 MiB, 2 iterations, 1 lane.
    pub const MIN: Self = Self { memory_kib: 19 * 1024, iterations: 2, parallelism: 1 };
    /// The highest a file may ask for (each cost on its own): 256 MiB, 10 iterations, 4 lanes.
    pub const MAX: Self = Self { memory_kib: 256 * 1024, iterations: 10, parallelism: 4 };

    /// Every cost within [`KdfParams::MIN`] and [`KdfParams::MAX`].
    pub fn within_bounds(self) -> bool {
        (Self::MIN.memory_kib..=Self::MAX.memory_kib).contains(&self.memory_kib)
            && (Self::MIN.iterations..=Self::MAX.iterations).contains(&self.iterations)
            && (Self::MIN.parallelism..=Self::MAX.parallelism).contains(&self.parallelism)
    }
}

/// A `.steno` entry of an archive, as `archive::read_within` gives it.
#[derive(Debug)]
pub struct Entry {
    /// Its file name (the last part of its path), on one line and cut, to show it.
    pub name: String,
    /// Its content (a `.steno` file, plain or protected, not checked yet), or why it cannot be read.
    pub data: Result<Vec<u8>>,
}

/// What the files of an archive may decompress in all: `archive::BOUNDS` (tests use smaller ones).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bounds {
    /// Bytes decompressed from the `.steno` entries.
    pub unzipped: u64,
    /// Bytes decompressed from the content of the files.
    pub content: u64,
}
