//! The code that links two devices: one shows it, the user scans it with the other or pastes it there.
//!
//! `khairan://link#` and, in base64url without padding:
//!
//! | Bytes | Field |
//! |---|---|
//! | 0 | version, [`VERSION`] |
//! | 1–2 | port (`u16`, big-endian): 0 when there is no address, and only then |
//! | 3 | number of addresses, 0 to [`MAX_ADDRESSES`] |
//! | 4– | each address: `4` or `6`, the version of IP, plus [`TAILSCALE`] for one of Tailscale's; then its 4 or 16 bytes |
//! | then 16 | start of the SHA-256 of the public key of the device that shows the code |
//! | last 16 | the secret: random bytes |
//!
//! The device that reads the code only talks to the one with that key, and proves with the secret that
//! it was shown the code. The one that shows it keeps it [`OnShow`], for a device to use it once, by a
//! connection or in the user's online space. A code without an address only serves there.

use super::DirectError;
use super::addresses::{Address, AddressKind, Target};
use crate::device_sync::identity::{encode, no_random, random};
use crate::device_sync::stamp::DeviceId;
use anyhow::Result;
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use jiff::Timestamp;
use ring::hmac;
use ring::rand::SystemRandom;
use sha2::{Digest, Sha256};
use std::fmt;
use std::net::IpAddr;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const PREFIX: &str = "khairan://link#";
/// Version of the codes shown, and the only one read.
const VERSION: u8 = 1;
/// Set in what an address is when Tailscale gave it.
const TAILSCALE: u8 = 0x10;
/// Most addresses in a code: a computer rarely has more than three, and each makes the QR code denser.
const MAX_ADDRESSES: usize = 8;
/// Longest text read as a code: far more than the longest one.
const MAX_CHARS: usize = 1_000;
/// Bytes kept of the hash of a key, enough for no other key to have the same.
pub(super) const HASH_BYTES: usize = 16;
pub(crate) const SECRET_BYTES: usize = 16;
/// Wrong secrets after which a code ends.
const MAX_WRONG: u8 = 5;
/// How long a code is good for.
const LIFE: Duration = Duration::from_mins(10);

/// The start of the hash of a public key.
pub(crate) fn hash_of(key: &[u8; 32]) -> [u8; HASH_BYTES] {
    let mut start = [0; HASH_BYTES];
    start.copy_from_slice(&Sha256::digest(key)[..HASH_BYTES]);
    start
}

/// The secret of a new code: each has its own.
pub(crate) fn new_secret() -> Result<[u8; SECRET_BYTES]> {
    random()
}

/// What a code says.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Code {
    port: u16,
    addresses: Vec<Address>,
    host: [u8; HASH_BYTES],
    secret: [u8; SECRET_BYTES],
}

impl Code {
    /// The code of the device with the public key `key`, listening on `port` (0: it does not) at
    /// `addresses`. A code only holds IP addresses: a name is left out.
    pub(crate) fn new(port: u16, addresses: &[Address], key: &[u8; 32], secret: [u8; SECRET_BYTES]) -> Code {
        let mut kept: Vec<Address> = Vec::new();
        for a in addresses {
            let new = matches!(a.target(), Some(Target::Ip(_))) && !kept.contains(a);
            if port != 0 && new && kept.len() < MAX_ADDRESSES {
                kept.push(a.clone());
            }
        }
        let port = if kept.is_empty() { 0 } else { port };
        Code { port, addresses: kept, host: hash_of(key), secret }
    }

    /// The code in `text`, as copied: white space is ignored, a message may have cut it in lines.
    ///
    /// # Errors
    ///
    /// [`DirectError::CodeUnreadable`], or [`DirectError::Version`] for the code of a later version.
    pub(crate) fn parse(text: &str) -> Result<Code> {
        let text: String = text.chars().filter(|c| !c.is_whitespace()).take(MAX_CHARS).collect();
        let body = text.split_at_checked(PREFIX.len()).filter(|(start, _)| start.eq_ignore_ascii_case(PREFIX)).map(|(_, body)| body);
        let bytes = body.and_then(|b| URL_SAFE_NO_PAD.decode(b).ok()).ok_or(DirectError::CodeUnreadable)?;
        match bytes.split_first() {
            Some((&VERSION, rest)) => Code::read(rest).ok_or_else(|| DirectError::CodeUnreadable.into()),
            Some((&later, _)) if later > VERSION => Err(DirectError::Version { newer: true }.into()),
            _ => Err(DirectError::CodeUnreadable.into()),
        }
    }

    /// What follows the version.
    fn read(mut rest: &[u8]) -> Option<Code> {
        let port = u16::from_be_bytes(rest.split_off(..2)?.try_into().ok()?);
        let count = usize::from(*rest.split_off_first()?);
        // One is of no use without the other.
        if count > MAX_ADDRESSES || (port == 0) != (count == 0) {
            return None;
        }
        let mut addresses = Vec::with_capacity(count);
        for _ in 0..count {
            let what = *rest.split_off_first()?;
            let ip = match what & !TAILSCALE {
                4 => IpAddr::from(<[u8; 4]>::try_from(rest.split_off(..4)?).ok()?),
                6 => IpAddr::from(<[u8; 16]>::try_from(rest.split_off(..16)?).ok()?),
                _ => return None,
            };
            let kind = if what & TAILSCALE == 0 { AddressKind::Wifi } else { AddressKind::Tailscale };
            addresses.push(Address { kind, value: ip.to_string() });
        }
        let host = rest.split_off(..HASH_BYTES)?.try_into().ok()?;
        Some(Code { port, addresses, host, secret: rest.try_into().ok()? })
    }

    /// Where to find the device that shows it. Nowhere for two that only meet in the online space.
    pub(crate) fn addresses(&self) -> &[Address] {
        &self.addresses
    }

    /// Its port at these addresses, 0 when there is none.
    pub(crate) fn port(&self) -> u16 {
        self.port
    }

    /// [`hash_of`] the key of the device that shows it.
    pub(crate) fn host(&self) -> &[u8; HASH_BYTES] {
        &self.host
    }

    /// The device that shows it.
    pub(crate) fn device(&self) -> DeviceId {
        DeviceId::of_hash(&self.host)
    }

    /// What proves that a device was shown the code.
    pub(crate) fn secret(&self) -> &[u8; SECRET_BYTES] {
        &self.secret
    }
}

impl fmt::Display for Code {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut bytes = vec![VERSION];
        bytes.extend(self.port.to_be_bytes());
        // `MAX_ADDRESSES` at most.
        bytes.push(u8::try_from(self.addresses.len()).unwrap_or(u8::MAX));
        for a in &self.addresses {
            let tailscale = if a.kind == AddressKind::Tailscale { TAILSCALE } else { 0 };
            match a.target() {
                Some(Target::Ip(IpAddr::V4(ip))) => {
                    bytes.push(4 | tailscale);
                    bytes.extend(ip.octets());
                }
                Some(Target::Ip(IpAddr::V6(ip))) => {
                    bytes.push(6 | tailscale);
                    bytes.extend(ip.octets());
                }
                // None is kept.
                Some(Target::Name(_)) | None => {}
            }
        }
        bytes.extend(self.host);
        bytes.extend(self.secret);
        write!(f, "{PREFIX}{}", encode(&bytes))
    }
}

/// Without the secret.
impl fmt::Debug for Code {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Code").field("port", &self.port).field("addresses", &self.addresses).finish_non_exhaustive()
    }
}

/// The code this device shows at the moment, if any. It lets one device in, whichever way it comes by.
#[derive(Default)]
pub(crate) struct OnShow(Mutex<Option<Offer>>);

impl OnShow {
    /// Shows the code of `secret`, a new one, in the place of the former. Returns until when it is good.
    ///
    /// # Errors
    ///
    /// Fails when the system gives no random bytes.
    pub(crate) fn show(&self, secret: &[u8; SECRET_BYTES]) -> Result<Timestamp> {
        let offer = Offer::new(secret, LIFE)?;
        let expires_at = offer.expires_at;
        self.put(Some(offer));
        Ok(expires_at)
    }

    /// The code on show is not good any more.
    pub(crate) fn cancel(&self) {
        self.put(None);
    }

    /// The device with the public key `key` gives `secret`. The first one that gives the right one uses the
    /// code up; the fifth wrong one ends it, as does any once its time is over.
    pub(crate) fn given(&self, secret: &[u8; SECRET_BYTES], key: &[u8; 32]) -> Shown {
        Offer::show(&mut self.0.lock().unwrap_or_else(|e| e.into_inner()), secret, key)
    }

    pub(super) fn put(&self, offer: Option<Offer>) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = offer;
    }
}

/// What a device needs to recognise the secret of the code it shows.
pub(super) struct Offer {
    key: hmac::Key,
    /// The secret signed with `key`. Comparing signatures takes the same time wherever they differ.
    signed: hmac::Tag,
    ends: Instant,
    /// The same on the computer's clock: `Instant` stops while the computer sleeps.
    pub(super) expires_at: Timestamp,
    wrong: u8,
    /// The public key of the device it let in.
    used_by: Option<[u8; 32]>,
}

/// What becomes of a code when a device gives a secret.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Shown {
    /// The right one. The code is used up: only the same device may come again with it, that did not hear
    /// it was let in.
    Right,
    /// Not the right one, or not any more.
    Wrong {
        /// The code ended with it, and let nobody in.
        ended: bool,
    },
}

impl Offer {
    /// A code with this `secret`, good for `life`.
    pub(super) fn new(secret: &[u8; SECRET_BYTES], life: Duration) -> Result<Offer> {
        let key = hmac::Key::generate(hmac::HMAC_SHA256, &SystemRandom::new()).map_err(no_random)?;
        let signed = hmac::sign(&key, secret);
        let expires_at = Timestamp::now().checked_add(life)?;
        Ok(Offer { key, signed, ends: Instant::now() + life, expires_at, wrong: 0, used_by: None })
    }

    /// As [`OnShow::given`], for the code of `slot`.
    fn show(slot: &mut Option<Offer>, secret: &[u8; SECRET_BYTES], key: &[u8; 32]) -> Shown {
        let Some(offer) = slot else { return Shown::Wrong { ended: false } };
        let is_over = Instant::now() >= offer.ends || Timestamp::now() >= offer.expires_at;
        let is_right = hmac::verify(&offer.key, secret, offer.signed.as_ref()).is_ok();
        if is_right && !is_over && offer.used_by.is_none_or(|by| by == *key) {
            offer.used_by = Some(*key);
            return Shown::Right;
        }
        if !is_right {
            offer.wrong += 1;
        }
        let ends = is_over || offer.wrong >= MAX_WRONG;
        let ended = ends && offer.used_by.is_none();
        if ends {
            *slot = None;
        }
        Shown::Wrong { ended }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: [u8; 32] = [3; 32];
    const SECRET: [u8; SECRET_BYTES] = [0xa5; SECRET_BYTES];

    fn address(kind: AddressKind, value: &str) -> Address {
        Address { kind, value: value.into() }
    }

    fn code(addresses: &[Address]) -> Code {
        Code::new(49_321, addresses, &KEY, SECRET)
    }

    fn refusal(text: &str) -> Option<DirectError> {
        DirectError::find(&Code::parse(text).unwrap_err())
    }

    #[test]
    fn a_code_is_read_back_as_it_was_shown() {
        let addresses = [
            address(AddressKind::Wifi, "192.168.1.50"),
            address(AddressKind::Wifi, "2001:db8::50"),
            address(AddressKind::Tailscale, "100.99.88.77"),
            address(AddressKind::Tailscale, "fd7a:115c:a1e0::77"),
        ];
        let shown = code(&addresses);
        let read = Code::parse(&shown.to_string()).unwrap();
        assert_eq!(read, shown);
        assert_eq!((read.port(), read.addresses()), (49_321, &addresses[..]));
        assert_eq!((read.host(), read.secret()), (&hash_of(&KEY), &SECRET));
        // As other versions show and read it.
        assert_eq!(
            shown.to_string(),
            "khairan://link#AcCpBATAqAEyBiABDbgAAAAAAAAAAAAAAFAUZGNYTRb9ehFcoeAAAAAAAAAAAAB3ZIqlxXn7MPOK90TZfW7IQKWlpaWlpaWlpaWlpaWlpaU"
        );
        // As a message gives it back.
        let text = shown.to_string();
        let (start, end) = text.split_at(40);
        for copied in [format!("  {start}\r\n{end}\u{a0}\n"), text.replacen("khairan", "Khairan", 1)] {
            assert_eq!(Code::parse(&copied).unwrap(), shown, "{copied}");
        }
    }

    #[test]
    fn a_code_only_holds_the_ip_addresses_once_and_not_too_many() {
        let given = [
            address(AddressKind::Wifi, "192.168.1.50"),
            address(AddressKind::Name, "Brindille.local"),
            address(AddressKind::Wifi, "192.168.1.50"),
            address(AddressKind::Wifi, "not an address"),
        ];
        assert_eq!(code(&given).addresses(), &given[..1]);
        let many: Vec<Address> = (1..=20).map(|n| address(AddressKind::Wifi, &format!("10.0.0.{n}"))).collect();
        assert_eq!(Code::parse(&code(&many).to_string()).unwrap().addresses(), &many[..MAX_ADDRESSES]);
        // The usual one stays short: its QR code is easy to read.
        assert!(code(&[given[0].clone(), address(AddressKind::Tailscale, "100.99.88.77")]).to_string().len() < 85);
    }

    #[test]
    fn a_code_can_hold_no_address_and_then_no_port() {
        let somewhere = [address(AddressKind::Wifi, "192.168.1.50")];
        let nowhere = Code::new(0, &[], &KEY, SECRET);
        // A name is no address, and an address is of no use without a port.
        for same in [code(&[]), code(&[address(AddressKind::Name, "Brindille.local")]), Code::new(0, &somewhere, &KEY, SECRET)] {
            assert_eq!(same, nowhere);
        }
        let read = Code::parse(&nowhere.to_string()).unwrap();
        assert_eq!(read, nowhere);
        assert_eq!((read.port(), read.addresses()), (0, &[][..]));
        assert_eq!((read.host(), read.secret()), (&hash_of(&KEY), &SECRET));
    }

    #[test]
    fn anything_else_is_not_a_code() {
        let good = code(&[address(AddressKind::Wifi, "192.168.1.50")]).to_string();
        let nowhere = code(&[]).to_string();
        // Cut anywhere, or with something after it.
        for whole in [&good, &nowhere] {
            for end in 0..whole.len() {
                assert_eq!(refusal(&whole[..end]), Some(DirectError::CodeUnreadable), "{end}");
            }
        }
        for text in [
            format!("{nowhere}AAAA"),
            format!("{good}AAAA"),
            format!("{good}="),
            good.replacen("link", "note", 1),
            good.replacen("khairan://link#", "https://example.org/#", 1),
            good.replacen('#', "#é", 1),
            "x".repeat(100_000),
        ] {
            assert_eq!(refusal(&text), Some(DirectError::CodeUnreadable), "{text:.80}");
        }
        let with = |code: &str, at: usize, put: &[u8]| {
            let mut bytes = URL_SAFE_NO_PAD.decode(&code[PREFIX.len()..]).unwrap();
            bytes[at..at + put.len()].copy_from_slice(put);
            format!("{PREFIX}{}", encode(&bytes))
        };
        // Another version, fewer or more addresses than there are, and something that is not an address.
        assert_eq!(refusal(&with(&good, 0, &[0])), Some(DirectError::CodeUnreadable));
        assert_eq!(refusal(&with(&good, 0, &[2])), Some(DirectError::Version { newer: true }));
        for (at, byte) in [(3, 0), (3, 2), (3, 200), (4, 5), (4, 6), (4, 0x24)] {
            assert_eq!(refusal(&with(&good, at, &[byte])), Some(DirectError::CodeUnreadable), "{at} {byte}");
        }
        // An address without a port, then a port without an address.
        assert_eq!(refusal(&with(&good, 1, &[0, 0])), Some(DirectError::CodeUnreadable));
        assert_eq!(refusal(&with(&nowhere, 1, &[0xc0, 0xa9])), Some(DirectError::CodeUnreadable));
    }

    #[test]
    fn a_code_does_not_print_its_secret() {
        let printed = format!("{:?}", code(&[address(AddressKind::Wifi, "192.168.1.50")]));
        assert!(printed.contains("192.168.1.50") && !printed.contains("165"), "{printed}");
    }

    /// What a device with the key `[n; 32]` hears.
    fn show(slot: &mut Option<Offer>, secret: [u8; SECRET_BYTES], n: u8) -> Shown {
        Offer::show(slot, &secret, &[n; 32])
    }

    fn offer(life: Duration) -> Option<Offer> {
        Some(Offer::new(&SECRET, life).unwrap())
    }

    #[test]
    fn a_code_lets_one_device_in_that_may_come_again() {
        let mut slot = offer(LIFE);
        assert_eq!(show(&mut slot, [0; SECRET_BYTES], 1), Shown::Wrong { ended: false });
        assert_eq!(show(&mut slot, SECRET, 1), Shown::Right);
        // Another one that has the code too.
        assert_eq!(show(&mut slot, SECRET, 2), Shown::Wrong { ended: false });
        // It did not hear that it was let in.
        assert_eq!(show(&mut slot, SECRET, 1), Shown::Right);
        // Its end is of no interest any more.
        for _ in 0..4 {
            assert_eq!(show(&mut slot, [0; SECRET_BYTES], 2), Shown::Wrong { ended: false });
        }
        assert!(slot.is_none());
        assert_eq!(show(&mut slot, SECRET, 1), Shown::Wrong { ended: false });
    }

    #[test]
    fn the_fifth_wrong_secret_ends_a_code() {
        let mut slot = offer(LIFE);
        for _ in 0..4 {
            assert_eq!(show(&mut slot, [1; SECRET_BYTES], 1), Shown::Wrong { ended: false });
        }
        assert_eq!(show(&mut slot, [1; SECRET_BYTES], 1), Shown::Wrong { ended: true });
        assert_eq!(show(&mut slot, SECRET, 1), Shown::Wrong { ended: false });
    }

    #[test]
    fn a_code_ends_with_its_time_on_either_clock() {
        let mut slot = offer(Duration::ZERO);
        assert_eq!(show(&mut slot, SECRET, 1), Shown::Wrong { ended: true });
        assert!(slot.is_none());
        // The computer slept: only its clock went on.
        let mut slept = offer(LIFE);
        assert_eq!(show(&mut slept, SECRET, 1), Shown::Right);
        let end = slept.as_mut().unwrap();
        assert!(end.expires_at > Timestamp::now());
        (end.expires_at, end.used_by) = (Timestamp::now(), None);
        assert_eq!(show(&mut slept, SECRET, 1), Shown::Wrong { ended: true });
    }
}
