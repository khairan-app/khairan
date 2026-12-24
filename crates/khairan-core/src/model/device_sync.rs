//! The sync between the user's own devices, as the settings page shows it (`docs/contracts.md` §5).

use serde::Serialize;

/// The whole state.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct DeviceSyncStatus {
    /// This computer, as the others show it.
    pub name: String,
    pub direct: DeviceSyncDirect,
    /// The other devices of the group.
    pub devices: Vec<DeviceSyncDevice>,
    /// The first exchange after a link, under way.
    pub progress: Option<DeviceSyncProgress>,
    /// Deletions made on another device that wait for the user.
    pub held: Option<DeviceSyncHeld>,
    /// The code made last, unless it was cancelled from here.
    pub code: Option<DeviceSyncCodeState>,
    /// The sync stopped until this computer is linked again.
    pub paused: Option<DeviceSyncPause>,
}

/// The direct way: the other devices of the user come to this computer.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct DeviceSyncDirect {
    pub on: bool,
    /// Where it listens.
    pub port: Option<u16>,
    pub addresses: Vec<DeviceSyncAddress>,
    /// Why it does not listen, in the interface's language.
    pub error: Option<String>,
}

/// An address another device can reach this computer by.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DeviceSyncAddress {
    pub kind: DeviceSyncAddressKind,
    pub value: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum DeviceSyncAddressKind {
    /// On its local network, with or without a cable.
    Wifi,
    Tailscale,
}

/// A device linked to this computer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DeviceSyncDevice {
    pub id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub kind: DeviceSyncDeviceKind,
    pub state: DeviceSyncDeviceState,
    /// The way of its last exchange: `wifi` or `tailscale`.
    pub via: Option<String>,
    /// Its last complete exchange (RFC 3339).
    pub last_at: Option<String>,
    /// What keeps it from being in step, in the interface's language.
    pub error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum DeviceSyncDeviceKind {
    Computer,
    Phone,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceSyncDeviceState {
    UpToDate,
    Syncing,
    /// By no way, for now.
    Unreachable,
    /// No exchange since it was linked.
    Never,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct DeviceSyncProgress {
    pub done: u64,
    pub total: u64,
}

/// What the user would see go.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct DeviceSyncHeld {
    pub notes: i64,
    pub meetings: i64,
    pub projects: i64,
    /// Folders of notes.
    pub folders: i64,
}

/// What became of a code shown here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum DeviceSyncCodeState {
    /// It can still be used, until its time is over.
    Shown,
    /// It linked `device`.
    Used { device: String },
    /// It was tried too many times with something wrong.
    Over,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceSyncPause {
    /// The data was copied from another computer.
    Copied,
    /// Another device took this one out of the group.
    Removed,
}

/// What links another device.
#[derive(Clone, PartialEq, Eq, Serialize)]
pub struct DeviceSyncCode {
    /// To paste there.
    pub code: String,
    pub qr: DeviceSyncQr,
    /// RFC 3339.
    pub expires_at: String,
}

/// Without the code: it holds a secret.
impl std::fmt::Debug for DeviceSyncCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DeviceSyncCode").field("expires_at", &self.expires_at).finish_non_exhaustive()
    }
}

/// A code as a QR code: the path (SVG) of its dark squares, one unit each, on a grid of `size` by `size`,
/// without the margin of 4 squares a reader needs around it.
#[derive(Clone, PartialEq, Eq, Serialize)]
pub struct DeviceSyncQr {
    pub size: u32,
    pub path: String,
}

/// Without its squares: they are the code.
impl std::fmt::Debug for DeviceSyncQr {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DeviceSyncQr").field("size", &self.size).finish_non_exhaustive()
    }
}
