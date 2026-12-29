//! What the settings page asks. Each command blocks: linking a device takes as long as it takes to reach
//! it, and leaving a group as long as telling the others.

use super::following::Heard;
use super::passes::Pass;
use super::{Now, Service, Standing, Ways};
use crate::core::{Core, Inner};
use crate::db::Db;
use crate::db::device_sync::NewSync;
use crate::db::device_sync::group::Described;
use crate::device_sync::direct::{self, Address, AddressKind, Code, DirectError, Listener, Newcomer};
use crate::device_sync::host::as_json;
use crate::device_sync::identity::{Group, Identity, hex};
use crate::device_sync::space::{self, Space, SpaceError};
use crate::device_sync::stamp::DeviceId;
use crate::device_sync::state::Kind;
use crate::model::{
    DeviceSyncCode, DeviceSyncCodeState, DeviceSyncHeldItem, DeviceSyncItemKind, DeviceSyncSpaceChoice, DeviceSyncStatus, DeviceSyncWaiting,
};
use anyhow::{Context, Error, Result, bail};
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;
use tokio::time::Instant;
use zeroize::Zeroizing;

/// The longest wait between two looks at whether another computer answered.
const STEP: Duration = Duration::from_millis(500);

/// The folder given for the online space is the one of devices this computer is not linked to: it is to be
/// linked to one of them.
#[derive(Debug)]
pub struct SpaceOfOthers;

impl SpaceOfOthers {
    /// Stable code of the API error (`docs/contracts.md` §5): never match on the message.
    pub const CODE: &'static str = "space_of_others";

    /// Whether it is behind `err`.
    #[must_use]
    pub fn find(err: &Error) -> bool {
        err.chain().any(|cause| cause.is::<Self>())
    }
}

impl fmt::Display for SpaceOfOthers {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        SpaceError::OtherGroup.fmt(f)
    }
}

impl std::error::Error for SpaceOfOthers {}

/// Another computer let this one in its group.
struct Met {
    /// This computer, as it was let in.
    identity: Identity,
    group: Group,
    /// The other one: its public key, its name and where it is reached, as far as this one knows.
    key: [u8; 32],
    name: String,
    port: Option<u16>,
    addresses: Vec<Address>,
    /// The number of its last file, when the two met in the online space.
    file: Option<u64>,
    /// The folder of the online space picked with the code.
    dir: Option<PathBuf>,
}

/// While a command is at it, nothing else tells where the sync is.
struct Quiet<'a>(&'a Service);

impl Quiet<'_> {
    fn new(service: &Service) -> Quiet<'_> {
        service.quiet.fetch_add(1, Ordering::SeqCst);
        Quiet(service)
    }
}

impl Drop for Quiet<'_> {
    fn drop(&mut self) {
        self.0.quiet.fetch_sub(1, Ordering::SeqCst);
        self.0.wake.notify_one();
    }
}

impl Core {
    /// Where the sync between the user's devices is.
    ///
    /// # Errors
    ///
    /// Fails when the database cannot be read.
    pub fn device_sync_status(&self) -> Result<DeviceSyncStatus> {
        self.inner.device_sync.state(&self.inner)
    }

    /// Runs `f`, which changes what is on, then returns where the sync is. The loop does the rest: it
    /// goes to the other devices with what `f` wrote.
    pub(super) fn change_sync<R>(&self, f: impl FnOnce(&Service, &Arc<Inner>) -> Result<R>) -> Result<(R, DeviceSyncStatus)> {
        let (inner, service) = (&self.inner, &self.inner.device_sync);
        self.syncs_here()?;
        let done = {
            // Before the lock: the loop is woken up once it can take it.
            let _quiet = Quiet::new(service);
            let _acting = service.act();
            service.look_again.store(false, Ordering::SeqCst);
            service.settle(inner)?;
            let done = f(service, inner)?;
            service.describe(inner)?;
            service.capture(inner, service.rhythm.capture)?;
            done
        };
        Ok((done, self.device_sync_status()?))
    }

    /// Refused while another process is the one that syncs.
    fn syncs_here(&self) -> Result<()> {
        if self.inner.db.other_process_running()? {
            bail!("Khairan est ouvert deux fois sur cet ordinateur : réglez la synchronisation dans celui qui a été ouvert en premier.");
        }
        Ok(())
    }

    /// Turns the direct way on or off: this computer listens for the user's other devices, and goes to
    /// them. The devices linked stay so.
    ///
    /// # Errors
    ///
    /// Fails when the sync cannot be written.
    pub fn device_sync_set_direct(&self, on: bool) -> Result<DeviceSyncStatus> {
        Ok(self.change_sync(|s, inner| s.set_direct(inner, on))?.1)
    }

    /// The online spaces found on this computer, for the user to pick one: nothing is read in them.
    #[must_use]
    pub fn device_sync_spaces(&self) -> Vec<DeviceSyncSpaceChoice> {
        space::choices()
    }

    /// Goes through encrypted files in the folder `dir` from now on; `None`: through none any more, and those
    /// written stay there.
    ///
    /// # Errors
    ///
    /// [`SpaceOfOthers`] for the folder of devices this computer is not linked to. Refused for one that is
    /// not there, that cannot be written in, or that is one of Khairan's or of the notes' own.
    pub fn device_sync_set_space(&self, dir: Option<&str>) -> Result<DeviceSyncStatus> {
        self.syncs_here()?;
        let (db, service) = (&self.inner.db, &self.inner.device_sync);
        // Before anything is held: the system may ask the user whether Khairan may look there.
        let picked = dir.map(|dir| service.space_dir(db, dir).and_then(|dir| space::group_in(&dir).map(|_| dir))).transpose();
        let done = picked.and_then(|dir| {
            self.change_sync(|s, inner| match dir {
                Some(dir) => s.set_space(inner, dir),
                None => s.leave_space(inner),
            })
        });
        done.map(|((), status)| status).map_err(|e| match SpaceError::of(&e) {
            Some(SpaceError::OtherGroup) => SpaceOfOthers.into(),
            _ => plain(e),
        })
    }

    /// A code that links another device, with this computer's addresses of the kinds chosen. The one made
    /// before it is not good any more.
    ///
    /// # Errors
    ///
    /// Refused when there is no way to come by: both are off, no port could be opened, the folder is not there, or no
    /// address was chosen.
    pub fn device_sync_new_code(&self, wifi: bool, tailscale: bool) -> Result<DeviceSyncCode> {
        Ok(self.change_sync(|s, inner| s.new_code(inner, wifi, tailscale))?.0)
    }

    /// The code made last is not good any more.
    pub fn device_sync_cancel_code(&self) {
        let service = &self.inner.device_sync;
        {
            let mut now = service.now();
            let Now { open, online, code, .. } = &mut *now;
            if let Some(open) = open {
                open.code.cancel();
            }
            if let Some(online) = online {
                online.hide_code();
            }
            *code = None;
        }
        service.publish(&self.inner);
    }

    /// Links this computer to the one that made `code`: it leaves the devices it was linked to before. When
    /// nothing answers at the addresses of the code, or when it has none, the two meet in the online space
    /// the other one uses: `dir`, the same folder on this computer. Returns once the other one accepted; the
    /// first exchange goes on.
    ///
    /// # Errors
    ///
    /// Fails when `code` is not one, is not good any more, or when nothing answers.
    pub fn device_sync_join(&self, code: &str, dir: Option<&str>) -> Result<DeviceSyncStatus> {
        self.syncs_here()?;
        let (inner, service) = (&self.inner, &self.inner.device_sync);
        let code = Code::parse(code)?;
        let dir = dir.map(|dir| service.space_dir(&inner.db, dir)).transpose().map_err(plain)?;
        let _one = service.joining.lock().unwrap_or_else(|e| e.into_inner());
        // Nothing else is held: the other one may take a minute or two to answer.
        let met = service.meet(inner, &code, dir).map_err(plain)?;
        Ok(self.change_sync(|s, inner| s.join(inner, met))?.1)
    }

    /// Takes the device `id` out of the group. What it has stays there.
    ///
    /// # Errors
    ///
    /// Refused for an unknown device, and for this one.
    pub fn device_sync_remove_device(&self, id: &str) -> Result<DeviceSyncStatus> {
        Ok(self.change_sync(|s, inner| s.remove(inner, id))?.1)
    }

    /// Exchanges with every device that can be reached, and through the online space, now.
    ///
    /// # Errors
    ///
    /// Refused when no device is linked and there is no online space.
    pub fn device_sync_now(&self) -> Result<()> {
        self.change_sync(|s, inner| {
            if !s.has_others(&inner.db)? && Ways::load(&inner.db)?.space.is_none() {
                bail!("Aucun appareil relié.");
            }
            s.now().at_once();
            Ok(())
        })?;
        Ok(())
    }

    /// What was written here and that no other device was told of yet.
    ///
    /// # Errors
    ///
    /// Fails when the database cannot be read.
    pub fn device_sync_waiting(&self) -> Result<DeviceSyncWaiting> {
        let (inner, service) = (&self.inner, &self.inner.device_sync);
        // What was written a moment ago is part of it.
        service.capture(inner, service.rhythm.capture)?;
        let waiting = inner.db.sync_waiting()?;
        Ok(DeviceSyncWaiting { notes: waiting.notes, meetings: waiting.meetings, actions: waiting.actions })
    }

    /// The deletions held, one by one, the last first.
    ///
    /// # Errors
    ///
    /// Fails when the database cannot be read.
    pub fn device_sync_held_items(&self) -> Result<Vec<DeviceSyncHeldItem>> {
        let kind = |kind| match kind {
            Kind::Note => Some(DeviceSyncItemKind::Note),
            Kind::Meeting => Some(DeviceSyncItemKind::Meeting),
            Kind::Project => Some(DeviceSyncItemKind::Project),
            Kind::Folder => Some(DeviceSyncItemKind::Folder),
            Kind::Device | Kind::Unknown => None,
        };
        let items = self.inner.db.sync_held_items()?.into_iter();
        Ok(items
            .filter_map(|i| {
                Some(DeviceSyncHeldItem { kind: kind(i.kind)?, id: i.id, title: i.title, at: i.at, confidential: i.confidential })
            })
            .collect())
    }

    /// The user's answer to the deletions held: done here too, or everything given to the other devices
    /// again.
    ///
    /// # Errors
    ///
    /// Refused when none waits.
    pub fn device_sync_answer_deletions(&self, delete: bool) -> Result<DeviceSyncStatus> {
        Ok(self.change_sync(|s, inner| s.answer(inner, delete))?.1)
    }

    /// Leaves the group: nothing is exchanged any more. The data stays, here and on the other devices.
    ///
    /// # Errors
    ///
    /// Fails when the sync cannot be written.
    pub fn device_sync_leave(&self) -> Result<DeviceSyncStatus> {
        Ok(self.change_sync(Service::leave)?.1)
    }

    /// Everything is about to be deleted here: the other devices, which keep what they have, are left,
    /// and this computer forgets its key.
    pub(crate) fn device_sync_forget(&self) {
        let forgotten = self.change_sync(Service::leave).and_then(|_| Identity::remove(&self.inner.device_sync.dir));
        if let Err(e) = forgotten {
            tracing::warn!("device sync: the other devices are not left: {e:#}");
        }
    }
}

impl Service {
    fn set_direct(&self, inner: &Arc<Inner>, on: bool) -> Result<()> {
        let (db, ways) = (&inner.db, Ways::load(&inner.db)?);
        let is_on = matches!(self.standing(db)?, Standing::On(_));
        match (on, is_on) {
            (true, false) => self.enter(inner, self.own_identity()?, Group::new()?, None, None)?,
            (false, false) => return Ok(()),
            // Nobody to talk with, and no way to.
            (false, true) if ways.space.is_none() && !self.has_others(db)? => return self.forget(inner),
            _ => {}
        }
        go_by(db, &Ways { direct: on, ..ways })?;
        self.settle(inner)
    }

    /// The folder `dir`, given for the online space, when it can be one.
    fn space_dir(&self, db: &Db, dir: &str) -> Result<PathBuf> {
        let dir = PathBuf::from(dir.trim());
        if !dir.is_absolute() {
            bail!("le chemin du dossier doit être absolu");
        }
        let root = real(&space::root_in(&dir)?);
        if overlap(&root, &real(&self.dir)) {
            bail!("Le dossier de données de Khairan ne peut pas servir d'espace en ligne.");
        }
        // Its files would be taken for notes, and its folders for theirs.
        if db.sync_links()?.iter().any(|link| overlap(&root, Path::new(&link.dir))) {
            bail!("Ce dossier est dans un dossier synchronisé avec vos notes, ou en contient un. Choisissez-en un autre.");
        }
        Ok(dir)
    }

    fn set_space(&self, inner: &Arc<Inner>, dir: PathBuf) -> Result<()> {
        let db = &inner.db;
        match self.standing(db)? {
            Standing::On(identity) => {
                let group = identity.group().context(crate::db::device_sync::OFF)?;
                Space::open(&dir, group).map(drop)?;
            }
            Standing::Off | Standing::Paused(_) => {
                let (identity, group) = (self.own_identity()?, Group::new()?);
                // First: where nothing can be written, nothing changes.
                let space = Space::open(&dir, &group)?;
                if let Err(e) = self.enter(inner, identity, group, None, None) {
                    space.erase()?;
                    return Err(e);
                }
            }
        }
        let ways = Ways::load(db)?;
        go_by(db, &Ways { space: Some(dir), ..ways })?;
        self.settle(inner)?;
        // The same folder again, that failed.
        self.now().at_once();
        Ok(())
    }

    fn leave_space(&self, inner: &Arc<Inner>) -> Result<()> {
        let (db, ways) = (&inner.db, Ways::load(&inner.db)?);
        // Nobody to talk with, and no way to.
        if !ways.direct && matches!(self.standing(db)?, Standing::On(_)) && !self.has_others(db)? {
            return self.forget(inner);
        }
        go_by(db, &Ways { space: None, ..ways })?;
        self.settle(inner)
    }

    fn new_code(&self, inner: &Inner, wifi: bool, tailscale: bool) -> Result<DeviceSyncCode> {
        // As the network is now.
        self.describe(inner)?;
        let (code, expires_at) = {
            let mut now = self.now();
            let Now { open, error, online, told, code: state, .. } = &mut *now;
            let port = open.as_ref().and_then(|open| open.listener.as_ref()).map(Listener::port);
            let Some(open) = open.as_ref().filter(|_| port.is_some() || online.is_some()) else {
                // The direct way is on, and no port could be opened.
                if let Some(why) = error {
                    bail!(why.clone());
                }
                bail!("Activez d'abord « En direct entre vos appareils », ou choisissez votre espace en ligne.");
            };
            let wanted = |a: &&Address| match a.kind {
                AddressKind::Wifi => wifi,
                AddressKind::Tailscale => tailscale,
                AddressKind::Name => false,
            };
            let addresses: Vec<Address> = told.iter().flat_map(|(_, addresses)| addresses).filter(wanted).cloned().collect();
            if port.is_none() || addresses.is_empty() {
                let Some(online) = online else { bail!("Choisissez au moins une adresse.") };
                // Nobody could come by there.
                if let Some(why) = online.trouble.as_ref().and_then(|trouble| trouble.why) {
                    bail!(why);
                }
            }
            let secret = Zeroizing::new(direct::new_secret()?);
            let code = Code::new(port.unwrap_or(0), &addresses, &open.identity.public_key(), *secret).to_string();
            let expires_at = open.code.show(&secret)?;
            if let Some(online) = online {
                online.show_code(secret, expires_at);
            }
            *state = Some(DeviceSyncCodeState::Shown);
            (code, expires_at)
        };
        let expires_at = khairan_protocol::iso8601(&expires_at.to_zoned_datetime(jiff::tz::TimeZone::system()));
        Ok(DeviceSyncCode { qr: direct::qr(&code)?, code, expires_at })
    }

    /// Asks the computer that shows `code` to let this one in: directly, else in the online space in `dir`,
    /// or in the one this computer has.
    fn meet(&self, inner: &Inner, code: &Code, dir: Option<PathBuf>) -> Result<Met> {
        let identity = self.own_identity()?;
        let me = Newcomer {
            key: identity.public_key(),
            name: self.own_name(inner),
            kind: inner.device.sync_kind().into(),
            // It does not listen in this group yet: it says where in the first exchange.
            port: None,
            addresses: Vec::new(),
        };
        let is_first = inner.db.device_sync_state()?.is_none();
        let e = match self.answered(is_first, || direct::join(&identity, code, &me)) {
            Ok(joined) => {
                tracing::info!("device sync: {} let this computer in, by {}", joined.host.id, joined.via.as_str());
                let direct::Joined { group, host, .. } = joined;
                let (port, addresses) = (Some(host.port), host.addresses);
                return Ok(Met { identity, group, key: host.key, name: String::new(), port, addresses, file: None, dir });
            }
            Err(e) => e,
        };
        // What refused this one would do so there as well.
        if !matches!(DirectError::find(&e), Some(DirectError::Unreachable | DirectError::NoAddress)) {
            return Err(e);
        }
        let Some(dir) = dir.map_or_else(|| self.space_to_meet_in(&inner.db, code), |dir| Ok(Some(dir)))? else { return Err(e) };
        let until = Instant::now() + self.rhythm.answer;
        let wait = || {
            std::thread::sleep(self.rhythm.space.look.min(STEP));
            Instant::now() < until && !inner.shutdown.is_cancelled()
        };
        let space::Joined { group, key, name, file } = space::join(&dir, code.secret(), code.host(), &me, &wait)?;
        tracing::info!("device sync: {} let this computer in, by the online space", DeviceId::of_key(&key));
        Ok(Met { identity, group, key, name, port: None, addresses: Vec::new(), file: Some(file), dir: Some(dir) })
    }

    /// The online space of this computer, unless the one that made `code` cannot be there: it is the one of
    /// this computer's group, and the other one is not in it.
    fn space_to_meet_in(&self, db: &Db, code: &Code) -> Result<Option<PathBuf>> {
        let Some(dir) = Ways::load(db)?.space else { return Ok(None) };
        let own = db.device_sync_state()?.map(|s| s.group);
        let is_known = db.sync_devices()?.iter().any(|d| !d.removed && d.id == code.device());
        let is_own = space::group_in(&dir).is_ok_and(|group| group == own);
        Ok((is_known || !is_own).then_some(dir))
    }

    fn join(&self, inner: &Arc<Inner>, met: Met) -> Result<()> {
        let db = &inner.db;
        let Met { identity, group, key, name, port, addresses, file, dir } = met;
        let before = match self.standing(db)? {
            Standing::On(before) => Some(before),
            Standing::Off | Standing::Paused(_) => None,
        };
        let id = group.id.clone();
        // Linked already, the two go on as they were.
        if !before.as_ref().is_some_and(|b| b.id() == identity.id() && b.group().is_some_and(|g| g.id == id)) {
            if let Some(before) = before {
                self.say_goodbye(inner, before.id())?;
            }
            let (host, key, addresses) = (DeviceId::of_key(&key), hex(&key), as_json(&addresses)?);
            let host = Described { id: host, key: &key, name: &name, kind: "computer", addresses: &addresses, port };
            self.enter(inner, identity, group, Some(host), file)?;
        }
        let ways = Ways::load(db)?;
        // Two computers may have had the same folder before they were linked.
        let is_theirs = |dir: &PathBuf| space::group_in(dir).is_ok_and(|group| group.as_ref() == Some(&id));
        let space = dir.or_else(|| ways.space.filter(is_theirs));
        go_by(db, &Ways { direct: ways.direct || port.is_some(), port: ways.port, space, any_network: ways.any_network })?;
        self.settle(inner)?;
        self.now().at_once();
        Ok(())
    }

    fn remove(&self, inner: &Inner, id: &str) -> Result<()> {
        let db = &inner.db;
        let me = db.device_sync_state()?.map(|s| s.device);
        let other = DeviceId::parse(id).filter(|id| me.is_some_and(|me| me != *id));
        if !other.map(|id| db.sync_remove_device(id)).transpose()?.unwrap_or(false) {
            bail!("Appareil introuvable.");
        }
        self.meet_the_group(db)
    }

    fn answer(&self, inner: &Inner, delete: bool) -> Result<()> {
        let held = inner.db.sync_held()?;
        let engine = self.now().open.as_ref().map(|o| o.engine.clone());
        let Some(engine) = engine.filter(|_| held.is_some()) else { bail!("Aucune suppression n'attend votre réponse.") };
        let answered = engine.answer(delete);
        engine.host.tell_the_rest();
        answered
    }

    fn leave(&self, inner: &Arc<Inner>) -> Result<()> {
        let twin = self.twin();
        if let Standing::On(identity) = self.standing(&inner.db)? {
            self.say_goodbye(inner, identity.id())?;
        }
        self.forget(inner)?;
        // The other copy keeps the key.
        if twin.is_some() { Identity::remove(&self.dir) } else { Ok(()) }
    }

    /// This computer, when another copy of its data is at work under the same name.
    fn twin(&self) -> Option<DeviceId> {
        let now = self.now();
        let why = now.online.as_ref()?.trouble.as_ref()?.why;
        now.open.as_ref().filter(|_| why == Some(SpaceError::Twice)).map(|open| open.identity.id())
    }

    /// Tells the devices of the group that this one, `me`, is not in it any more.
    fn say_goodbye(&self, inner: &Arc<Inner>, me: DeviceId) -> Result<()> {
        // The other copy of it stays in.
        if self.twin() == Some(me) {
            return Ok(());
        }
        inner.db.sync_remove_device(me)?;
        self.farewell(inner, self.rhythm.goodbye, Pass::Leave);
        Ok(())
    }

    /// This computer is in no group, and nothing is followed any more.
    fn forget(&self, inner: &Inner) -> Result<()> {
        self.close(Some(Instant::now()));
        self.now().heard = Heard::default();
        inner.db.stop_device_sync()?;
        inner.db.delete_runtime(super::WAYS)?;
        match Identity::load(&self.dir) {
            Ok(Some(mut identity)) => identity.set_group(None),
            Ok(None) => Ok(()),
            Err(e) => {
                tracing::warn!("device sync: the key of this computer is left as it is: {e:#}");
                Ok(())
            }
        }
    }

    /// This computer is in `group` from now on. `host`, the device that let it in, is read whole before
    /// anything of this one is told; `file`: in the online space, as far as that file of its at least.
    fn enter(&self, inner: &Inner, mut identity: Identity, group: Group, host: Option<Described<'_>>, file: Option<u64>) -> Result<()> {
        self.close(Some(Instant::now()));
        let id = group.id.clone();
        // First: cut here, this computer is to be linked again, and does not talk meanwhile.
        identity.set_group(Some(group))?;
        inner.db.start_device_sync(NewSync {
            group: &id,
            device: identity.id(),
            key: &hex(&identity.public_key()),
            name: &self.own_name(inner),
            joining: host.is_some(),
            host,
            host_file: file,
        })?;
        inner.db.sync_is_a(inner.device.sync_kind())
    }

    /// The key of this computer, a new one when there is none, or none that is its own.
    fn own_identity(&self) -> Result<Identity> {
        match Identity::load(&self.dir) {
            Ok(Some(identity)) if !identity.is_foreign() && self.twin() != Some(identity.id()) => return Ok(identity),
            Ok(_) => {}
            Err(e) => tracing::warn!("device sync: this computer takes a new key: {e:#}"),
        }
        Identity::create(&self.dir)
    }

    /// Whether another device is in the group.
    fn has_others(&self, db: &Db) -> Result<bool> {
        let me = db.device_sync_state()?.context(crate::db::device_sync::OFF)?.device;
        Ok(db.sync_devices()?.iter().any(|d| !d.removed && d.id != me))
    }
}

/// What the user reads of `e`: why, without how, when they can do something about it.
fn plain(e: Error) -> Error {
    let why = DirectError::find(&e).map(Error::from).or_else(|| SpaceError::of(&e).map(Error::from));
    let Some(why) = why else { return e };
    tracing::warn!("device sync: {e:#}");
    why
}

/// The user goes by `ways` from now on.
pub(super) fn go_by(db: &Db, ways: &Ways) -> Result<()> {
    if Ways::load(db)?.space != ways.space {
        db.space_moved()?;
    }
    ways.save(db)
}

/// Whether `dir` is the folder of the online space, or one in it or around it.
pub(crate) fn is_by_the_space(db: &Db, dir: &Path) -> Result<bool> {
    let Some(space) = Ways::load(db)?.space else { return Ok(false) };
    // Not there for now: nothing says which part of it is Khairan's.
    let root = space::root_in(&space).unwrap_or(space);
    Ok(overlap(dir, &real(&root)))
}

/// `path` with its links followed, as far as it is there.
fn real(path: &Path) -> PathBuf {
    match (crate::paths::real_path(path), path.parent(), path.file_name()) {
        (Ok(real), ..) => real,
        (Err(_), Some(parent), Some(name)) => real(parent).join(name),
        _ => path.to_path_buf(),
    }
}

/// Whether one of the two folders is the other one, or in it.
fn overlap(a: &Path, b: &Path) -> bool {
    a.starts_with(b) || b.starts_with(a)
}
