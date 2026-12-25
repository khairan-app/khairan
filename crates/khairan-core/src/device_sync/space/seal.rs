//! What seals the files of the space: XChaCha20-Poly1305, under keys derived from the group's.
//!
//! | Bytes | Field |
//! |---|---|
//! | 0–7 | [`MAGIC`], `KHAIRSYN` |
//! | 8 | version, [`VERSION`] |
//! | 9–32 | XChaCha20 nonce, 24 random bytes |
//! | 33– | the plain bytes sealed, then the 16-byte Poly1305 tag |
//!
//! The associated data is the magic, the version, the group's id (32 hexadecimal digits; nothing in `join/`,
//! where the newcomer does not know it yet) and the file's place in the space, with `/`: a file that was
//! moved, renamed, cut, or comes from another group does not open.
//!
//! Each key has one use. It is derived by HKDF-SHA256 from the group's key, salted with the group's id (its
//! 32 digits), with the use as `info`: [`RECORDS`], [`CONTENTS`], [`NAMES`]. Those of `join/` come from the
//! secret of the code (`super::joining`).

use super::names;
use crate::device_sync::identity::Group;
use anyhow::{Result, anyhow};
use chacha20poly1305::aead::{Aead, Generate, Payload};
use chacha20poly1305::{KeyInit, XChaCha20Poly1305, XNonce};
use ring::{hkdf, hmac};
use zeroize::Zeroizing;

/// First bytes of every sealed file.
const MAGIC: &[u8; 8] = b"KHAIRSYN";
/// Version of what follows them.
const VERSION: u8 = 1;
const NONCE_LEN: usize = 24;
const HEADER_LEN: usize = MAGIC.len() + 1 + NONCE_LEN;

/// What the devices write of their objects.
const RECORDS: &str = "khairan-sync/1 records";
/// The contents of attachments.
const CONTENTS: &str = "khairan-sync/1 files";
/// The names of the contents.
const NAMES: &str = "khairan-sync/1 names";

/// A key of one use, wiped once dropped.
pub(super) struct Key(Zeroizing<[u8; 32]>);

impl Key {
    /// The key of `secret` for `usage`.
    pub(super) fn derive(salt: &[u8], secret: &[u8], usage: &str) -> Result<Key> {
        let mut key = Zeroizing::new([0; 32]);
        hkdf::Salt::new(hkdf::HKDF_SHA256, salt)
            .extract(secret)
            .expand(&[usage.as_bytes()], hkdf::HKDF_SHA256)
            .and_then(|derived| derived.fill(key.as_mut_slice()))
            .map_err(|e| anyhow!("dérivation de la clé impossible : {e}"))?;
        Ok(Key(key))
    }

    fn cipher(&self) -> Result<XChaCha20Poly1305> {
        XChaCha20Poly1305::new_from_slice(self.0.as_slice()).map_err(|e| anyhow!("dérivation de la clé impossible : {e}"))
    }

    /// `plain`, sealed for its `place` in the space of `group`.
    pub(super) fn seal(&self, group: &str, place: &str, plain: &[u8]) -> Result<Vec<u8>> {
        let nonce = XNonce::try_generate().map_err(|_rng_failed| anyhow!("générateur aléatoire du système indisponible"))?;
        let sealed = self
            .cipher()?
            .encrypt(&nonce, Payload { msg: plain, aad: &bound_to(group, place) })
            .map_err(|e| anyhow!("chiffrement impossible : {e}"))?;
        let mut out = Vec::with_capacity(HEADER_LEN + sealed.len());
        out.extend_from_slice(MAGIC);
        out.push(VERSION);
        out.extend_from_slice(&nonce);
        out.extend_from_slice(&sealed);
        Ok(out)
    }

    /// What [`Key::seal`] sealed for that place; `None`: it is not all there, or not that.
    pub(super) fn open(&self, group: &str, place: &str, bytes: &[u8]) -> Option<Vec<u8>> {
        let (header, sealed) = bytes.split_at_checked(HEADER_LEN)?;
        let nonce = header.strip_prefix(MAGIC)?.strip_prefix(&[VERSION])?;
        let nonce = XNonce::try_from(nonce).ok()?;
        self.cipher().ok()?.decrypt(&nonce, Payload { msg: sealed, aad: &bound_to(group, place) }).ok()
    }
}

/// What a sealed file is bound to.
fn bound_to(group: &str, place: &str) -> Vec<u8> {
    [MAGIC.as_slice(), &[VERSION], group.as_bytes(), place.as_bytes()].concat()
}

/// The keys of a group's space.
pub(super) struct Keys {
    group: String,
    records: Key,
    contents: Key,
    names: hmac::Key,
}

impl Keys {
    pub(super) fn of(group: &Group) -> Result<Keys> {
        let key = |usage| Key::derive(group.id.as_bytes(), &group.key, usage);
        let names = key(NAMES)?;
        Ok(Keys {
            group: group.id.clone(),
            records: key(RECORDS)?,
            contents: key(CONTENTS)?,
            names: hmac::Key::new(hmac::HMAC_SHA256, names.0.as_slice()),
        })
    }

    /// The group whose keys they are.
    pub(super) fn group(&self) -> &str {
        &self.group
    }

    pub(super) fn seal_record(&self, place: &str, plain: &[u8]) -> Result<Vec<u8>> {
        self.records.seal(&self.group, place, plain)
    }

    pub(super) fn open_record(&self, place: &str, bytes: &[u8]) -> Option<Vec<u8>> {
        self.records.open(&self.group, place, bytes)
    }

    pub(super) fn seal_content(&self, place: &str, plain: &[u8]) -> Result<Vec<u8>> {
        self.contents.seal(&self.group, place, plain)
    }

    pub(super) fn open_content(&self, place: &str, bytes: &[u8]) -> Option<Vec<u8>> {
        self.contents.open(&self.group, place, bytes)
    }

    /// The place of the content whose SHA-256 is `sha256` (64 hexadecimal digits): `files/<xx>/<name>.kdat`,
    /// `name` being the HMAC-SHA256 of the 32 bytes of that digest in hexadecimal, and `xx` its first two
    /// digits. Whoever knows a file cannot tell whether it is there.
    pub(super) fn content_place(&self, sha256: &str) -> Option<String> {
        let digest = from_hex(sha256)?;
        let name = to_hex(hmac::sign(&self.names, &digest).as_ref());
        Some(format!("{}/{}/{name}{}", names::CONTENTS, name.get(..2)?, names::SEALED))
    }
}

/// `bytes` in lowercase hexadecimal.
pub(super) fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The 32 bytes `text` writes in lowercase hexadecimal.
fn from_hex(text: &str) -> Option<[u8; 32]> {
    if text.len() != 64 || !text.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
        return None;
    }
    let mut bytes = [0; 32];
    for (i, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(text.get(2 * i..2 * i + 2)?, 16).ok()?;
    }
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn group(n: u8) -> Group {
        Group { id: format!("{n:032x}"), key: [n; 32] }
    }

    #[test]
    fn a_file_opens_where_it_was_written_and_nowhere_else() {
        let keys = Keys::of(&group(1)).unwrap();
        let place = "devices/0000000a/00000001-00000001-00000001.kdat";
        let sealed = keys.seal_record(place, b"a note").unwrap();
        assert!(sealed.starts_with(b"KHAIRSYN\x01"));
        assert!(!sealed.windows(6).any(|w| w == b"a note"));
        assert_eq!(keys.open_record(place, &sealed).as_deref(), Some(&b"a note"[..]));
        assert_ne!(keys.seal_record(place, b"a note").unwrap(), sealed, "each with its own nonce");

        // Moved, renamed, of another use, or of another group that has the same key.
        for elsewhere in ["devices/0000000b/00000001-00000001-00000001.kdat", "devices/0000000a/00000001-00000002-00000002.kdat", ""] {
            assert_eq!(keys.open_record(elsewhere, &sealed), None, "{elsewhere}");
        }
        assert_eq!(keys.open_content(place, &sealed), None);
        assert_eq!(Keys::of(&group(2)).unwrap().open_record(place, &sealed), None);
        let same_key = Group { id: group(2).id.clone(), key: [1; 32] };
        assert_eq!(Keys::of(&same_key).unwrap().open_record(place, &sealed), None);
        // Cut anywhere, or changed anywhere.
        for len in 0..sealed.len() {
            assert_eq!(keys.open_record(place, &sealed[..len]), None, "{len}");
            let mut forged = sealed.clone();
            forged[len] ^= 1;
            assert_eq!(keys.open_record(place, &forged), None, "{len}");
        }
    }

    #[test]
    fn the_name_of_a_content_says_nothing_of_it() {
        let keys = Keys::of(&group(1)).unwrap();
        let sha = "ab".repeat(32);
        let place = keys.content_place(&sha).unwrap();
        let name = place.strip_prefix("files/").and_then(|p| p.strip_suffix(".kdat")).unwrap();
        let (start, name) = name.split_once('/').unwrap();
        assert!(name.len() == 64 && name.starts_with(start) && start.len() == 2 && !place.contains("abab"), "{place}");
        assert_eq!(keys.content_place(&sha), Some(place.clone()));
        assert_ne!(Keys::of(&group(2)).unwrap().content_place(&sha), Some(place));
        for bad in ["", "ab", "../../../etc/passwd", &"AB".repeat(32), &"é".repeat(32)] {
            assert_eq!(keys.content_place(bad), None, "{bad}");
        }
    }

    /// The format of the files, computed apart (Python's `hmac`): a key derived some other way would leave every
    /// space unread.
    #[test]
    fn keys_and_names_do_not_change() {
        let keys = Keys::of(&group(7)).unwrap();
        assert_eq!(to_hex(keys.records.0.as_slice()), "fd096cd3347ed419b9524ce158b684b2530be21a840dc3a45b48d57255b18a16");
        assert_eq!(to_hex(keys.contents.0.as_slice()), "d8b80c8abbbbee08449d13b7f0ccb0be33a5bdceb2c1df44115e6f061bafa7eb");
        assert_eq!(
            keys.content_place(&"01".repeat(32)).unwrap(),
            "files/83/837749c37ac411a0bd1793f3584b5ce1b6a94115b384d7b8f141c1fb3cfdb7fc.kdat"
        );
    }
}
