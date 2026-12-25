//! What the settings page asks. Each command blocks: linking a device takes as long as it takes to reach
//! it, and leaving a group as long as telling the others.

use super::{Service, Standing, Ways, status};
use crate::core::{Core, Inner};
use crate::db::Db;
use crate::db::device_sync::NewSync;
use crate::db::device_sync::group::Described;
use crate::device_sync::direct::{self, Address, AddressKind, Code, Joined, Newcomer, Peer};
use crate::device_sync::host::as_json;
use crate::device_sync::identity::{Group, Identity, hex};
use crate::device_sync::stamp::DeviceId;
use crate::model::{DeviceSyncCode, DeviceSyncCodeState, DeviceSyncStatus};
use anyhow::{Context, Result, bail};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use tokio::time::Instant;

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
    fn change_sync<R>(&self, f: impl FnOnce(&Service, &Arc<Inner>) -> Result<R>) -> Result<(R, DeviceSyncStatus)> {
        let (inner, service) = (&self.inner, &self.inner.device_sync);
        if inner.db.other_process_running()? {
            bail!("Khairan est ouvert deux fois sur cet ordinateur : réglez la synchronisation dans celui qui a été ouvert en premier.");
        }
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

    /// Turns the direct way on or off: this computer listens for the user's other devices, and goes to
    /// them. The devices linked stay so.
    ///
    /// # Errors
    ///
    /// Fails when the sync cannot be written.
    pub fn device_sync_set_direct(&self, on: bool) -> Result<DeviceSyncStatus> {
        Ok(self.change_sync(|s, inner| s.set_direct(inner, on))?.1)
    }

    /// A code that links another device, with this computer's addresses of the kinds chosen. The one made
    /// before it is not good any more.
    ///
    /// # Errors
    ///
    /// Refused while the direct way is off, and without an address.
    pub fn device_sync_new_code(&self, wifi: bool, tailscale: bool) -> Result<DeviceSyncCode> {
        Ok(self.change_sync(|s, inner| s.new_code(inner, wifi, tailscale))?.0)
    }

    /// The code made last is not good any more.
    pub fn device_sync_cancel_code(&self) {
        let service = &self.inner.device_sync;
        {
            let mut now = service.now();
            if let Some(listener) = now.open.as_ref().and_then(|o| o.listener.as_ref()) {
                listener.cancel_code();
            }
            now.code = None;
        }
        service.publish(&self.inner);
    }

    /// Links this computer to the one that made `code`: it leaves the devices it was linked to before.
    /// Returns once the other one accepted; the first exchange goes on.
    ///
    /// # Errors
    ///
    /// Fails when `code` is not one, is not good any more, or when nothing answers.
    pub fn device_sync_join(&self, code: &str) -> Result<DeviceSyncStatus> {
        Ok(self.change_sync(|s, inner| s.join(inner, code))?.1)
    }

    /// Takes the device `id` out of the group. What it has stays there.
    ///
    /// # Errors
    ///
    /// Refused for an unknown device, and for this one.
    pub fn device_sync_remove_device(&self, id: &str) -> Result<DeviceSyncStatus> {
        Ok(self.change_sync(|s, inner| s.remove(inner, id))?.1)
    }

    /// Exchanges with every device that can be reached, now.
    ///
    /// # Errors
    ///
    /// Refused when no device is linked.
    pub fn device_sync_now(&self) -> Result<()> {
        self.change_sync(|s, inner| {
            if !s.has_others(&inner.db)? {
                bail!("Aucun appareil relié.");
            }
            s.now().turns.everyone(Instant::now());
            Ok(())
        })?;
        Ok(())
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
        let db = &inner.db;
        let is_on = matches!(self.standing(db)?, Standing::On(_));
        match (on, is_on) {
            (true, false) => self.enter(inner, self.own_identity()?, Group::new()?, None)?,
            (false, false) => return Ok(()),
            // Nobody to talk with, and no way to.
            (false, true) if !self.has_others(db)? => return self.forget(inner),
            _ => {}
        }
        Ways { direct: on, ..Ways::load(db)? }.save(db)?;
        self.settle(inner)
    }

    fn new_code(&self, inner: &Inner, wifi: bool, tailscale: bool) -> Result<DeviceSyncCode> {
        // As the network is now.
        self.describe(inner)?;
        let made = {
            let mut now = self.now();
            let Some(listener) = now.open.as_ref().and_then(|o| o.listener.as_ref()) else {
                bail!("Activez d'abord « En direct entre vos appareils ».");
            };
            let wanted = |a: &&Address| match a.kind {
                AddressKind::Wifi => wifi,
                AddressKind::Tailscale => tailscale,
                AddressKind::Name => false,
            };
            let addresses: Vec<Address> = now.told.iter().flat_map(|(_, addresses)| addresses).filter(wanted).cloned().collect();
            if addresses.is_empty() {
                bail!("Choisissez au moins une adresse.");
            }
            let made = listener.new_code(&addresses, direct::new_secret()?)?;
            now.code = Some(DeviceSyncCodeState::Shown);
            made
        };
        let expires_at = khairan_protocol::iso8601(&made.expires_at.to_zoned_datetime(jiff::tz::TimeZone::system()));
        Ok(DeviceSyncCode { qr: direct::qr(&made.code)?, code: made.code, expires_at })
    }

    fn join(&self, inner: &Arc<Inner>, code: &str) -> Result<()> {
        let (db, code) = (&inner.db, Code::parse(code)?);
        let identity = self.own_identity()?;
        let me = Newcomer {
            key: identity.public_key(),
            name: status::own_name(inner.lang()),
            kind: "computer".into(),
            // It does not listen in this group yet: it says where in the first exchange.
            port: None,
            addresses: Vec::new(),
        };
        let Joined { group, host, via } = direct::join(&identity, &code, &me)?;
        tracing::info!("device sync: {} let this computer in, by {}", host.id, via.as_str());
        let left = match self.standing(db)? {
            Standing::On(before) => before.group().map(|g| g.id.clone()),
            Standing::Off | Standing::Paused(_) => None,
        };
        // Linked already, the two go on as they were.
        if left.as_ref() != Some(&group.id) {
            if left.is_some() {
                self.say_goodbye(inner, identity.id())?;
            }
            self.enter(inner, identity, group, Some(&host))?;
        }
        Ways { direct: true, ..Ways::load(db)? }.save(db)?;
        self.settle(inner)?;
        self.now().turns.everyone(Instant::now());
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
        let host = self.now().open.as_ref().map(|o| o.engine.host.clone());
        let Some(host) = host.filter(|_| held.is_some()) else { bail!("Aucune suppression n'attend votre réponse.") };
        let answered = inner.db.sync_answer(delete, inner.lang(), &mut |what| host.tell(what));
        host.tell_the_rest();
        answered
    }

    fn leave(&self, inner: &Arc<Inner>) -> Result<()> {
        if let Standing::On(identity) = self.standing(&inner.db)? {
            self.say_goodbye(inner, identity.id())?;
        }
        self.forget(inner)
    }

    /// Tells the devices of the group that this one, `me`, is not in it any more.
    fn say_goodbye(&self, inner: &Arc<Inner>, me: DeviceId) -> Result<()> {
        inner.db.sync_remove_device(me)?;
        self.farewell(inner, self.rhythm.goodbye);
        Ok(())
    }

    /// This computer is in no group, and nothing is followed any more.
    fn forget(&self, inner: &Inner) -> Result<()> {
        self.close();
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
    /// anything of this one is told.
    fn enter(&self, inner: &Inner, mut identity: Identity, group: Group, host: Option<&Peer>) -> Result<()> {
        self.close();
        let host = host.map(|h| anyhow::Ok((h, hex(&h.key), as_json(&h.addresses)?))).transpose()?;
        let id = group.id.clone();
        // First: cut here, this computer is to be linked again, and does not talk meanwhile.
        identity.set_group(Some(group))?;
        inner.db.start_device_sync(NewSync {
            group: &id,
            device: identity.id(),
            key: &hex(&identity.public_key()),
            name: &status::own_name(inner.lang()),
            joining: host.is_some(),
            host: host.as_ref().map(|(h, key, addresses)| Described {
                id: h.id,
                key,
                name: "",
                kind: "computer",
                addresses,
                port: Some(h.port),
            }),
        })
    }

    /// The key of this computer, a new one when there is none, or none that is its own.
    fn own_identity(&self) -> Result<Identity> {
        match Identity::load(&self.dir) {
            Ok(Some(identity)) if !identity.is_foreign() => return Ok(identity),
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
