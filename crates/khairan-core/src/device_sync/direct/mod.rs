//! The direct way: two of the user's devices read each other over a connection of their own, on the
//! local network or through Tailscale. Here, what a computer shows for another device to find it: its
//! addresses ([`local_addresses`]), in a pairing code ([`Code`]) drawn as a QR code ([`qr()`]).

mod addresses;
mod code;
mod qr;

#[expect(unused_imports, reason = "used by the settings page, which comes next (#1180)")]
pub(crate) use {
    addresses::{Address, AddressKind, Via, local_addresses},
    code::{Code, NewCode},
    qr::{Qr, qr},
};

use std::fmt;

/// Why two devices do not talk, when the user can do something about it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DirectError {
    /// The code cannot be read: cut when it was copied, or something else.
    CodeUnreadable,
    /// The code is the one this device shows itself.
    CodeOwn,
    /// The code is not good any more: used, cancelled, replaced by another one, or its time is over.
    CodeGone,
    /// This computer has no address another device could reach.
    NoAddress,
    /// None of the addresses of the other device answers, or something else does there.
    Unreachable,
    /// The other device does not count this one in its group: it was removed, or the other has not
    /// heard of it yet (it was linked to a third one a moment ago).
    NotInGroup,
    /// The versions of Khairan of the two devices do not understand each other. `newer`: the other one
    /// has the later version, this one is to be updated.
    Version { newer: bool },
    /// The other device failed; its own log says how.
    OtherFailed,
}

impl DirectError {
    /// The one behind `err`, if any.
    pub(crate) fn find(err: &anyhow::Error) -> Option<DirectError> {
        err.chain().find_map(|cause| cause.downcast_ref::<DirectError>()).copied()
    }
}

impl fmt::Display for DirectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            DirectError::CodeUnreadable => "this is not a pairing code, or it was cut",
            DirectError::CodeOwn => "this pairing code is the one of this device",
            DirectError::CodeGone => "this pairing code expired or was already used",
            DirectError::NoAddress => "this computer has no address on a local network nor on Tailscale",
            DirectError::Unreachable => "the other device answers at none of its addresses",
            DirectError::NotInGroup => "the other device does not know this one, or removed it from the group",
            DirectError::Version { newer: true } => "the other device has a later version of Khairan: this one is to be updated",
            DirectError::Version { newer: false } => "the other device has an earlier version of Khairan: it is to be updated",
            DirectError::OtherFailed => "the other device failed",
        })
    }
}

impl std::error::Error for DirectError {}
