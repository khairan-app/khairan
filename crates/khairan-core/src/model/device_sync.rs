//! The sync between the user's own devices, as the settings page shows it (`docs/contracts.md` §5).

use serde::{Deserialize, Serialize};

/// The whole state.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct DeviceSyncStatus {
    /// This computer, as the others show it.
    pub name: String,
    pub direct: DeviceSyncDirect,
    /// The folder the encrypted files go through, when the user picked one.
    pub space: Option<DeviceSyncSpace>,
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
    /// The contents of attachments still to come, on a phone. `None` on a computer, which takes them with the rest.
    pub files: Option<DeviceSyncFiles>,
    /// On a phone, the meetings the linked computers listen to, first, then those they listened to a moment ago and those that wait
    /// for what was asked about them, the last one first.
    pub elsewhere: Vec<DeviceSyncElsewhere>,
}

/// A meeting that a linked computer listens to, or listened to, as this phone knows it: nothing of what is said in it is here
/// until it is over and comes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DeviceSyncElsewhere {
    /// What the group calls it.
    pub meeting: String,
    /// The computer: one of the devices.
    pub device: String,
    /// Empty when it has none.
    pub title: String,
    /// Its project, on this phone.
    pub project_id: Option<i64>,
    /// The app of the call.
    pub call_app: Option<String>,
    /// By the clock of this phone (RFC 3339).
    pub started_at: String,
    pub state: DeviceSyncElsewhereState,
    /// When its computer was last heard, for one that is `away`; `None`: not since the app opened.
    pub heard_at: Option<String>,
    /// How many questions were put about it and wait here for it.
    pub asked: u32,
    /// Its id here, once it came.
    pub here: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum DeviceSyncElsewhereState {
    /// The computer listens to it now.
    Listening,
    Paused,
    /// The computer is done with it. It comes once its summary is written there.
    Over,
    /// The computer is not heard for now: whether it still listens to it is not known.
    Away,
}

/// What a phone still waits for: the images and files of notes that are here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct DeviceSyncFiles {
    pub left: u64,
    pub bytes: u64,
    /// What keeps them from coming by themselves.
    pub waits: Option<DeviceSyncFilesWait>,
    /// The user lets them come by any network.
    pub any_network: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum DeviceSyncFilesWait {
    /// One that costs nothing.
    Network,
    /// Too little of it is left on the phone.
    Room,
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

/// The online space: a folder that a drive keeps on each computer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DeviceSyncSpace {
    pub service: DeviceSyncService,
    /// As the user picked it.
    pub dir: String,
    pub state: DeviceSyncSpaceState,
    /// When it was last read to the end, and what was new here written (RFC 3339).
    pub last_at: Option<String>,
    /// What keeps it from being used, in the interface's language.
    pub error: Option<String>,
}

/// Whose folder an online space is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceSyncService {
    Icloud,
    GoogleDrive,
    Onedrive,
    Dropbox,
    Nextcloud,
    /// Any other folder.
    Folder,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceSyncSpaceState {
    Active,
    /// The folder is not there for now.
    Missing,
    Error,
}

/// A folder the user may pick for the online space.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DeviceSyncSpaceChoice {
    pub service: DeviceSyncService,
    pub dir: String,
}

/// A device linked to this computer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DeviceSyncDevice {
    pub id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub kind: DeviceSyncDeviceKind,
    pub state: DeviceSyncDeviceState,
    /// The way the two are in step by, else that of its last exchange: `wifi`, `tailscale` or `space`.
    pub via: Option<String>,
    /// Its last complete exchange (RFC 3339).
    pub last_at: Option<String>,
    /// What keeps it from being in step, in the interface's language.
    pub error: Option<String>,
    pub version: DeviceSyncVersion,
    /// It is a computer whose version answers what is asked of its AI from another device, as far as is known.
    pub answers: bool,
    /// Its AIs that read what is asked of it. A computer that has not said which has one without a name.
    pub ai: DeviceSyncAis,
    /// It gave no answer when this device last went to it, whatever `state` says of when the two were last in step: a question
    /// would wait here.
    pub silent: bool,
}

/// The AIs of a computer that read what is asked of it from another device. None: what they read stays there.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceSyncAis {
    /// The summary of a meeting, and what follows it by itself.
    pub report: Vec<DeviceSyncAi>,
    /// A question.
    pub question: Vec<DeviceSyncAi>,
}

/// An AI, as the user knows it. Without a name: a command of their own, or one of a computer whose version does not tell.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceSyncAi {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The company that offers it, and receives what it reads. `None`: not known, it goes by its own settings.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub company: Option<String>,
}

/// The version of Khairan of another device, next to the one of this device: what they exchange, not their numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum DeviceSyncVersion {
    /// They exchange the same things, as far as is known: one linked a moment ago has not said what it does yet.
    Same,
    /// It leaves aside what this version added, until it is updated.
    Older,
    /// This one leaves aside what that version added, until it is updated.
    Newer,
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

/// One of the things [`DeviceSyncHeld`] counts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DeviceSyncHeldItem {
    pub kind: DeviceSyncItemKind,
    /// The id of its own list, as a text.
    pub id: String,
    /// A note without a title gives its first line, unless it is confidential; empty when it has none.
    pub title: String,
    /// When a note was last written, or a meeting started. `None` for a project and a folder.
    pub at: Option<String>,
    pub confidential: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum DeviceSyncItemKind {
    Note,
    Meeting,
    Project,
    Folder,
}

/// What was written here and that no other device was told of yet, by id.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct DeviceSyncWaiting {
    pub notes: Vec<i64>,
    pub meetings: Vec<String>,
    /// Of meetings where nothing else was written.
    pub actions: Vec<i64>,
}

/// The summary of a meeting, asked of a computer from this device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AskedReport {
    pub meeting_id: String,
    /// The name of the computer it is asked of.
    pub computer: String,
    pub state: AskedReportState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum AskedReportState {
    /// For the computer, which has not heard of it yet or does not have the text.
    Waiting,
    Writing,
    /// The meeting says why on the computer.
    Failed,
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
