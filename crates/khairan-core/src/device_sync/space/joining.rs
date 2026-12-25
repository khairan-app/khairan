//! A computer joins the group by the space alone: the two exchange two files there, instead of a connection.
//!
//! What the code of the other computer says, its secret (16 random bytes), names the files and seals them:
//! `<id>` is the first 32 hexadecimal digits of the HMAC-SHA256 of the word `join` under the secret. They are
//! sealed as the others ([`super::seal`]), without a group in the associated data, under keys derived by
//! HKDF-SHA256:
//!
//! | File | Key | Plain bytes |
//! |---|---|---|
//! | `join/<id>.kdat` | the secret; no salt; `khairan-sync/1 join` | `{"newcomer": …, "key": "<A>"}` |
//! | `join/<id>-answer.kdat` | the secret; no salt; `khairan-sync/1 join answer` | `B`, 32 bytes, then sealed again: |
//! | | the secret, then the shared key; salt `A` then `B`; `khairan-sync/1 join group` | [`Answer`] |
//!
//! `A` and `B` are the one-time X25519 public keys of the newcomer and of the computer that shows the code; `A` is
//! written in base64url. Neither one is kept: with the code and a copy of the two files, nobody opens the group.
//! `newcomer` is what a device says of itself over a connection ([`Newcomer`]), with its own public key.
//!
//! The newcomer deletes both files once it read the answer; the other computer, once the code is over
//! ([`Space::forget_code`]).

use super::seal::{Key, to_hex};
use super::{Space, SpaceError, disk, folder, names};
use crate::device_sync::direct::Newcomer;
use crate::device_sync::engine::{Host, Stored};
use crate::device_sync::identity::{Group, Identity, text};
use anyhow::{Result, anyhow};
use ring::agreement::{EphemeralPrivateKey, UnparsedPublicKey, X25519, agree_ephemeral};
use ring::hmac;
use ring::rand::SystemRandom;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::Path;
use zeroize::Zeroizing;

/// The largest of the two files read.
const MAX_BYTES: u64 = 1 << 20;
/// Bytes of a one-time public key.
const KEY_LEN: usize = 32;

/// What the computer that joins says.
#[derive(Serialize, Deserialize)]
struct Request {
    newcomer: Newcomer,
    /// Its one-time public key.
    #[serde(with = "text")]
    key: [u8; KEY_LEN],
}

/// What the computer that shows the code answers.
#[derive(Serialize, Deserialize)]
struct Answer {
    group: Group,
    /// Its own public key, that names it.
    #[serde(with = "text")]
    key: [u8; KEY_LEN],
    name: String,
    /// The number of the last file it wrote: the newcomer reads this one's files first, as far as that one at least.
    file: u64,
}

/// The group a computer joined by the space.
#[derive(Debug)]
pub(crate) struct Joined {
    pub group: Group,
    /// The public key and the name of the computer that answered.
    pub key: [u8; KEY_LEN],
    pub name: String,
    /// The number of the last file it wrote (`NewSync::host_file`).
    pub file: u64,
}

/// What a secret names and seals.
struct Meeting {
    secret: Zeroizing<[u8; 16]>,
    request: String,
    answer: String,
}

impl Meeting {
    fn of(secret: &[u8; 16]) -> Meeting {
        let id = to_hex(hmac::sign(&hmac::Key::new(hmac::HMAC_SHA256, secret), b"join").as_ref());
        let id = id.get(..32).unwrap_or(&id);
        let place = |end: &str| format!("{}/{id}{end}{}", names::JOIN, names::SEALED);
        Meeting { secret: Zeroizing::new(*secret), request: place(""), answer: place("-answer") }
    }

    fn request_key(&self) -> Result<Key> {
        Key::derive(b"", self.secret.as_slice(), "khairan-sync/1 join")
    }

    fn answer_key(&self) -> Result<Key> {
        Key::derive(b"", self.secret.as_slice(), "khairan-sync/1 join answer")
    }

    /// The key only the two computers know, from the one-time key `own` of one and the public one of the other.
    /// `None`: it is not one.
    fn shared_key(&self, own: OneTime, theirs: &[u8], newcomer: &[u8], host: &[u8]) -> Result<Option<Key>> {
        let salt = [newcomer, host].concat();
        agree_ephemeral(own.private, &UnparsedPublicKey::new(&X25519, theirs), |shared| {
            let secret = Zeroizing::new([self.secret.as_slice(), shared].concat());
            Key::derive(&salt, &secret, "khairan-sync/1 join group")
        })
        .ok()
        .transpose()
    }

    /// Deletes what is left of it in the space `root`.
    fn forget(&self, root: &Path) {
        for place in [&self.request, &self.answer] {
            disk::remove(&disk::within(root, place));
        }
    }
}

/// A key pair that serves once.
struct OneTime {
    private: EphemeralPrivateKey,
    public: [u8; KEY_LEN],
}

impl OneTime {
    fn new() -> Result<OneTime> {
        let failed = |_rng_failed| anyhow!("générateur aléatoire du système indisponible");
        let private = EphemeralPrivateKey::generate(&X25519, &SystemRandom::new()).map_err(failed)?;
        let public = private.compute_public_key().map_err(failed)?;
        Ok(OneTime { private, public: public.as_ref().try_into()? })
    }
}

impl Space {
    /// The computer that shows a code: answers the one that has it, when it is there; `welcome` is asked to let it in.
    /// Whether it was answered: the code is then used up.
    pub(crate) fn answer<H: Host>(
        &self,
        engine: &Stored<H>,
        identity: &Identity,
        name: &str,
        secret: &[u8; 16],
        welcome: &mut dyn FnMut(&Newcomer) -> Result<()>,
    ) -> Result<bool> {
        let meeting = Meeting::of(secret);
        let Some(bytes) = disk::read(&disk::within(&self.root, &meeting.request), MAX_BYTES) else { return Ok(false) };
        if disk::is_kept(&disk::within(&self.root, &meeting.answer)) || self.remembered().answered.contains(&meeting.request) {
            return Ok(false);
        }
        // Not whole yet, or something else.
        let Some(plain) = meeting.request_key()?.open("", &meeting.request, &bytes) else { return Ok(false) };
        let request: Request = serde_json::from_slice(&plain)?;
        let own = OneTime::new()?;
        let public = own.public;
        let Some(shared) = meeting.shared_key(own, &request.key, &request.key, &public)? else { return Ok(false) };
        // A computer that joins the group itself does not know it yet.
        if self.visit(engine)?.own.is_joining {
            return Ok(false);
        }
        welcome(&request.newcomer.checked())?;

        // What the newcomer is about to read holds all this computer has.
        let mut visit = self.visit(engine)?;
        visit.write()?;
        let answer = Answer {
            group: identity.group().filter(|group| group.id == self.keys.group()).ok_or(SpaceError::OtherGroup)?.clone(),
            key: identity.public_key(),
            name: name.to_string(),
            file: visit.own_files()?.newest().map_or(0, |part| part.written),
        };
        let answer = Zeroizing::new(serde_json::to_vec(&answer)?);
        let inner = shared.seal("", &meeting.answer, &answer)?;
        let sealed = meeting.answer_key()?.seal("", &meeting.answer, &[&public, inner.as_slice()].concat())?;
        disk::put(&self.root, &meeting.answer, &sealed)?;
        visit.memory.answered.insert(meeting.request);
        Ok(true)
    }

    /// The code of `secret` is over: deletes what is left of it in the space.
    pub(crate) fn forget_code(&self, secret: &[u8; 16]) {
        Meeting::of(secret).forget(&self.root);
    }
}

/// The computer that joins: `host` is the start of the hash of the key of the one that shows the code (the first
/// 16 bytes of its SHA-256). `wait` is called between two looks at the space: it waits as long as it sees fit, and
/// says whether to go on.
///
/// # Errors
///
/// Those of [`SpaceError`]: nobody answered, the code was used, what answered is not `host`…
pub(crate) fn join(dir: &Path, secret: &[u8; 16], host: &[u8; 16], newcomer: &Newcomer, wait: &dyn Fn() -> bool) -> Result<Joined> {
    let meeting = Meeting::of(secret);
    // The space is the other computer's to make: the drive may not have brought it yet.
    let (root, group) = loop {
        let root = folder::root_in(dir)?;
        match folder::group_of(&root) {
            Ok(Some(group)) => break (root, group),
            Err(e) if SpaceError::of(&e) != Some(SpaceError::NotReady) => return Err(e),
            _ if wait() => {}
            _ => return Err(SpaceError::NoAnswer.into()),
        }
    };
    if disk::is_there(&disk::within(&root, &meeting.answer)) {
        return Err(SpaceError::CodeUsed.into());
    }
    // Asked with the same code before, and cut: that key is lost.
    disk::remove(&disk::within(&root, &meeting.request));
    let own = OneTime::new()?;
    let public = own.public;
    let request = serde_json::to_vec(&Request { newcomer: newcomer.clone(), key: public })?;
    let sealed = meeting.request_key()?.seal("", &meeting.request, &request)?;
    disk::put(&root, &meeting.request, &sealed)?;
    let answered = answered(&meeting, &root, own, wait);
    meeting.forget(&root);
    let answer = answered?;
    if Sha256::digest(answer.key).get(..host.len()) != Some(host) {
        return Err(SpaceError::Impostor.into());
    }
    if answer.group.id != group {
        return Err(SpaceError::OtherGroup.into());
    }
    let Answer { group, key, name, file } = answer;
    Ok(Joined { group, key, name, file })
}

/// Waits for the answer to the one-time key `own`.
fn answered(meeting: &Meeting, root: &Path, own: OneTime, wait: &dyn Fn() -> bool) -> Result<Answer> {
    let path = disk::within(root, &meeting.answer);
    let key = meeting.answer_key()?;
    let plain = loop {
        // Not there, or not whole yet.
        match disk::read(&path, MAX_BYTES).and_then(|bytes| key.open("", &meeting.answer, &bytes)) {
            Some(plain) => break plain,
            None if wait() => {}
            None => return Err(SpaceError::NoAnswer.into()),
        }
    };
    let (host, inner) = plain.split_at_checked(KEY_LEN).ok_or(SpaceError::CodeUsed)?;
    let public = own.public;
    let shared = meeting.shared_key(own, host, &public, host)?;
    // Another computer was answered: it had the same code.
    let answer = shared.and_then(|key| key.open("", &meeting.answer, inner)).map(Zeroizing::new).ok_or(SpaceError::CodeUsed)?;
    Ok(serde_json::from_slice(&answer)?)
}

#[cfg(test)]
#[path = "joining_tests.rs"]
mod tests;
