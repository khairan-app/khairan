//! The direct way: two of the user's devices read each other over a connection of their own, on the
//! local network or through Tailscale.
//!
//! A computer listens ([`Listener`], the server); any device goes to it ([`exchange`], the client). When
//! the connection opens, each proves its key ([`tls`]); then frames go through it ([`frame`]), one side
//! waiting for the other to answer:
//!
//! ```text
//! client                                 server
//! hello {format, read}              →
//!                                   ←    hello {format, read}
//! changes | values | file           →
//!                                   ←    page | objects | the content or no_file
//! … then, once it has read everything:
//! turn                              →
//!                                   ←    changes | values | file
//! page | objects | the content …    →
//! …                                      then, once it has read everything:
//!                                   ←    bye
//! ```
//!
//! A phone opens another connection to put a question to the AI of a computer whose `hello` says that it answers them
//! ([`super::questions`]):
//!
//! ```text
//! hello {format, read}              →
//!                                   ←    hello {format, read, knows}
//! question {…} | wait {id}          →
//!                                   ←    answer {id, state, text}
//! … then, once it has the answer:
//! over {id}, bye                    →
//! ```
//!
//! And another one while the app is on its screen, to follow what a computer listens to when it says so
//! ([`super::listening`]): `follow {about}`, answered with `listening {meeting, gone}` as soon as that changes.
//!
//! A device that is not in the group may only say `pair`, once, with the secret of the code it was
//! shown ([`code`], [`join`]); it hears `welcome`, with the group. Whoever cannot go on says `refused` and
//! why, then closes. What a device receives and cannot save is no reason to: it says `turn` or `bye` all
//! the same, and its own user is told once the exchange is over.
//!
//! Everything blocks, as the engine does: the listener, each connection and each address tried have a
//! thread of their own. No wait is endless ([`Limits`]).

mod addresses;
mod code;
mod dialer;
pub(in crate::device_sync) mod frame;
mod listener;
mod qr;
mod session;
#[cfg(test)]
mod tests;
mod tls;

#[cfg(test)]
pub(crate) use dialer::{Asking, Following};
pub(crate) use {
    addresses::{Address, AddressKind, Via, computer_name, local_addresses},
    code::{Code, OnShow, SECRET_BYTES, Shown, new_secret},
    dialer::{ask, exchange, follow, join},
    listener::Listener,
    qr::qr,
};

use super::identity::{Group, text};
use super::questions::Answers;
use super::stamp::DeviceId;
use crate::inbound::text::single_line;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::sync::Arc;
use std::time::Duration;

/// Most addresses of a device that are kept, or tried.
const MAX_ADDRESSES: usize = 16;
/// Most characters of a device's name: the other devices of the group leave a longer one out.
const MAX_NAME: usize = 60;

/// The name of a device, or its type, as the group may be told it.
pub(in crate::device_sync) fn short(text: &str) -> String {
    // `…` comes on top of what is kept.
    single_line(text, MAX_NAME - 1)
}

/// A device that asks to join the group.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Newcomer {
    /// Its public key. Over a connection, the one it proved, whatever it says.
    #[serde(with = "text")]
    pub key: [u8; 32],
    pub name: String,
    /// `computer` or `phone`, or what a later version of Khairan calls itself.
    #[serde(rename = "type")]
    pub kind: String,
    /// Where it listens. A phone does not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
    #[serde(default, skip_serializing_if = "Vec::is_empty", deserialize_with = "addresses::known")]
    pub addresses: Vec<Address>,
}

impl Newcomer {
    /// What the group may be told of a device that says this of itself: its name on one line, not too long,
    /// and what an address can be.
    pub(crate) fn checked(self) -> Newcomer {
        Newcomer {
            key: self.key,
            name: short(&self.name),
            kind: short(&self.kind),
            port: self.port.filter(|port| *port != 0),
            addresses: self.addresses.into_iter().filter(|a| a.target().is_some()).take(MAX_ADDRESSES).collect(),
        }
    }
}

/// What the group knows of a device that proved its key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Member {
    Here(DeviceId),
    /// It was in the group, until the user took it out.
    Removed,
    /// Not in it. This device may not have heard of it yet.
    Unknown,
}

/// What the direct way asks about the group.
pub(crate) trait Peers: Send + Sync {
    /// The device whose public key is `key`.
    fn known(&self, key: &[u8; 32]) -> Result<Member>;

    /// `newcomer` showed the secret of the code: it is in the group from now on, even if the connection
    /// is cut before it hears so. It may already be there.
    fn welcome(&self, newcomer: &Newcomer) -> Result<Group>;

    /// `id` came to exchange, and starts reading this device.
    fn visited(&self, _id: DeviceId) {}

    /// Where what the other devices ask besides an exchange goes. `None`: this one answers nothing else.
    fn answers(&self) -> Option<&dyn Answers> {
        None
    }
}

/// Another device of the group, that listens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Peer {
    pub id: DeviceId,
    pub key: [u8; 32],
    pub port: u16,
    pub addresses: Vec<Address>,
}

/// What a device that joined a group knows of it.
#[derive(Debug)]
pub(crate) struct Joined {
    pub group: Group,
    /// The device that showed the code.
    pub host: Peer,
    pub via: Via,
}

/// What happened on a connection another device opened.
#[derive(Debug)]
pub(crate) enum DirectEvent {
    /// This device and `peer` have read each other.
    Exchanged { peer: DeviceId, via: Via },
    /// They have not to the end, or `peer` could not be welcomed. [`DirectError::find`] tells what the
    /// user can do about it.
    Failed { peer: DeviceId, error: anyhow::Error },
    /// `peer` showed the secret of the code, which is used up: it is in the group.
    Joined { peer: DeviceId },
    /// The code on show is not good any more, and nobody joined: too many wrong secrets, or a device came
    /// once its time was over. Not told of a code cancelled or replaced from here.
    CodeGone,
}

/// Called on the thread of the connection, once it is closed.
pub(crate) type Events = Arc<dyn Fn(DirectEvent) + Send + Sync>;

/// How long things may last. Shorter in the tests.
#[derive(Debug, Clone, Copy)]
struct Limits {
    /// To reach an address.
    connect: Duration,
    /// To open TLS, and for the listener to be told why: a device that does neither holds one of the few
    /// connections there can be.
    handshake: Duration,
    /// Without anything coming, or leaving.
    idle: Duration,
    /// For another reading of the same device to end: well within `idle`, the other side waits meanwhile.
    patience: Duration,
    /// What the addresses of the local network have before those of Tailscale, which may go through it.
    head_start: Duration,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits {
            connect: Duration::from_secs(5),
            handshake: Duration::from_secs(10),
            idle: Duration::from_secs(30),
            patience: Duration::from_secs(5),
            head_start: Duration::from_millis(250),
        }
    }
}

/// Why two devices do not talk, when the user can do something about it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DirectError {
    /// The code cannot be read: cut when it was copied, or something else.
    CodeUnreadable,
    /// The code is the one this device shows itself.
    CodeOwn,
    /// The code is not good any more: used, cancelled, replaced by another one, or its time is over.
    CodeGone,
    /// The code has no address: the device that shows it is only met in the online space.
    NoAddress,
    /// None of the addresses of the other device answers, or something else does there.
    Unreachable,
    /// The other device does not know this one: it was linked to a third one a moment ago, and the
    /// other has not heard of it yet.
    NotInGroup,
    /// The user took this device out of the group, from the other one or from a third.
    Removed,
    /// The versions of Khairan of the two devices do not understand each other. `newer`: the other one
    /// has the later version, this one is to be updated.
    Version { newer: bool },
    /// The two are at it on another connection, for longer than this one waits.
    Busy,
    /// The other device failed; its own log says how.
    OtherFailed,
}

impl DirectError {
    #[cfg(test)]
    pub(crate) const ALL: [DirectError; 11] = [
        DirectError::CodeUnreadable,
        DirectError::CodeOwn,
        DirectError::CodeGone,
        DirectError::NoAddress,
        DirectError::Unreachable,
        DirectError::NotInGroup,
        DirectError::Removed,
        DirectError::Version { newer: true },
        DirectError::Version { newer: false },
        DirectError::Busy,
        DirectError::OtherFailed,
    ];

    /// The one behind `err`, if any.
    pub(crate) fn find(err: &anyhow::Error) -> Option<DirectError> {
        err.chain().find_map(|cause| cause.downcast_ref::<DirectError>()).copied()
    }
}

/// What the user reads.
impl fmt::Display for DirectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            DirectError::CodeUnreadable => "Ce n'est pas un code de Khairan. Copiez-le à nouveau sur l'autre ordinateur.",
            DirectError::CodeOwn => "Ce code est celui de cet ordinateur. Collez-le sur l'autre.",
            DirectError::CodeGone => "Ce code n'est plus valable. Faites-en un nouveau sur l'autre ordinateur.",
            DirectError::NoAddress => "Ce code passe par l'espace en ligne de l'autre ordinateur. Choisissez d'abord le même dossier ici.",
            DirectError::Unreachable => {
                "L'autre appareil ne répond pas. Vérifiez qu'il est allumé, que Khairan y est ouvert, et que les deux sont sur le même réseau ou sur Tailscale."
            }
            DirectError::NotInGroup => "L'autre appareil ne connaît pas encore celui-ci.",
            DirectError::Removed => "Cet ordinateur a été retiré du groupe depuis un autre appareil.",
            DirectError::Version { newer: true } => "L'autre appareil a une version plus récente de Khairan. Mettez à jour celui-ci.",
            DirectError::Version { newer: false } => "L'autre appareil a une version plus ancienne de Khairan. Mettez-le à jour.",
            DirectError::Busy => "Un échange avec l'autre appareil est déjà en cours.",
            DirectError::OtherFailed => "L'autre appareil a rencontré une erreur.",
        })
    }
}

impl std::error::Error for DirectError {}
