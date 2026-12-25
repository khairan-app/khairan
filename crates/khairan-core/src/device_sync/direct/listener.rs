//! The side that waits: a computer hears the other devices of its group, and a newcomer while it shows
//! a code.

use super::addresses::{Address, Via};
use super::code::{Code, NewCode, Offer, SECRET_BYTES, Shown};
use super::frame::{self, Frame, Message, Pair, Refused};
use super::session::{Session, check_format};
use super::tls::{self, Accepted};
use super::{DirectEvent, Events, Limits, MAX_ADDRESSES, Member, Newcomer, Peers, short};
use crate::device_sync::exchange::Engine;
use crate::device_sync::identity::Identity;
use crate::device_sync::stamp::DeviceId;
use crate::device_sync::state::Kind;
use crate::device_sync::wire::{Place, Want};
use anyhow::{Context, Result};
use rustls::ServerConfig;
use std::collections::BTreeMap;
use std::io;
use std::net::{Ipv4Addr, Ipv6Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

/// Most connections at once: a person has a few devices, each with one or two.
const MAX_LINKS: usize = 16;
/// Largest first frame: all that a device which is not in the group can make this one read.
const FIRST_FRAME: usize = 4 << 10;
/// Longest wait for the connections to end when the listener stops.
const STOP: Duration = Duration::from_secs(5);

/// Listens for the other devices, on threads of its own, until it is dropped.
pub(crate) struct Listener {
    shared: Arc<Shared>,
    /// Where this computer itself reaches it.
    here: SocketAddr,
    accepting: Option<JoinHandle<()>>,
}

struct Shared {
    identity: Arc<Identity>,
    engine: Arc<dyn Engine>,
    peers: Arc<dyn Peers>,
    events: Events,
    limits: Limits,
    tls: Arc<ServerConfig>,
    /// The code on show.
    offer: Mutex<Option<Offer>>,
    links: Mutex<Links>,
    /// Told each time a connection ends.
    ended: Condvar,
}

/// The connections open at the moment.
#[derive(Default)]
struct Links {
    stopped: bool,
    last: u64,
    open: BTreeMap<u64, TcpStream>,
    /// Those that are over, while the system closes them.
    closing: usize,
}

impl Listener {
    /// Listens on `port`, or on another one when it is taken: [`Listener::port`] says which.
    ///
    /// # Errors
    ///
    /// Fails when this computer lets no port be opened.
    pub(crate) fn start(
        port: Option<u16>,
        identity: Arc<Identity>,
        engine: Arc<dyn Engine>,
        peers: Arc<dyn Peers>,
        events: Events,
    ) -> Result<Listener> {
        let socket =
            open(port, Ipv4Addr::UNSPECIFIED, Ipv6Addr::UNSPECIFIED).context("aucun port n'a pu être ouvert pour les autres appareils")?;
        Self::on(socket, identity, engine, peers, events, Limits::default())
    }

    /// [`Listener::start`], for this computer alone.
    #[cfg(test)]
    pub(crate) fn start_here(
        port: Option<u16>,
        identity: Arc<Identity>,
        engine: Arc<dyn Engine>,
        peers: Arc<dyn Peers>,
        events: Events,
    ) -> Result<Listener> {
        let at = |port| TcpListener::bind((Ipv4Addr::LOCALHOST, port));
        let socket = at(port.unwrap_or(0)).or_else(|_| at(0))?;
        Self::on(socket, identity, engine, peers, events, Limits::default())
    }

    /// Listens on `socket`.
    pub(super) fn on(
        socket: TcpListener,
        identity: Arc<Identity>,
        engine: Arc<dyn Engine>,
        peers: Arc<dyn Peers>,
        events: Events,
        limits: Limits,
    ) -> Result<Listener> {
        let here = from_here(socket.local_addr()?);
        let tls = tls::server_config(&identity)?;
        let (offer, links, ended) = (Mutex::default(), Mutex::default(), Condvar::new());
        let shared = Arc::new(Shared { identity, engine, peers, events, limits, tls, offer, links, ended });
        let accepting = {
            let shared = shared.clone();
            named().spawn(move || accept_all(&shared, &socket))?
        };
        Ok(Listener { shared, here, accepting: Some(accepting) })
    }

    /// The port it listens on, to be asked for again next time: the other devices know it.
    pub(crate) fn port(&self) -> u16 {
        self.here.port()
    }

    /// Shows a new code, that sends another device to `addresses` with `secret`, a new one
    /// ([`super::new_secret`]). The former code is not good any more.
    ///
    /// # Errors
    ///
    /// Fails when the system gives no random bytes.
    pub(crate) fn new_code(&self, addresses: &[Address], secret: [u8; SECRET_BYTES]) -> Result<NewCode> {
        let code = Code::new(self.port(), addresses, &self.shared.identity.public_key(), secret).to_string();
        let offer = Offer::new(&secret, self.shared.limits.code)?;
        let expires_at = offer.expires_at;
        *self.shared.offer() = Some(offer);
        Ok(NewCode { code, expires_at })
    }

    /// The code on show, if any, is not good any more.
    pub(crate) fn cancel_code(&self) {
        *self.shared.offer() = None;
    }
}

/// Closes every connection, then waits for what each was asking of the engine, a few seconds at most:
/// whoever drops a listener holds no lock the engine or [`Peers`] may want.
impl Drop for Listener {
    fn drop(&mut self) {
        let mut links = self.shared.links();
        links.stopped = true;
        for stream in links.open.values() {
            let _ = stream.shutdown(Shutdown::Both);
        }
        drop(links);
        // Only a connection wakes the thread that waits for one.
        match TcpStream::connect_timeout(&self.here, Duration::from_secs(1)) {
            Ok(_) => {
                if let Some(accepting) = self.accepting.take() {
                    let _ = accepting.join();
                }
            }
            Err(e) => tracing::warn!("device sync: port {} stays open until the next connection: {e}", self.port()),
        }
        let ended = self.shared.ended.wait_timeout_while(self.shared.links(), STOP, |l| !l.open.is_empty());
        if ended.is_ok_and(|(_, wait)| wait.timed_out()) {
            tracing::warn!("device sync: a connection is still busy after {STOP:?}");
        }
    }
}

/// A thread of the direct way.
pub(super) fn named() -> thread::Builder {
    thread::Builder::new().name("khairan.sync".into())
}

/// Opens `port` at `v4` and `v6`, or any other when it is not free.
fn open(port: Option<u16>, v4: Ipv4Addr, v6: Ipv6Addr) -> io::Result<TcpListener> {
    let port = port.unwrap_or(0);
    bind(port, v4, v6).or_else(|e| {
        tracing::info!("device sync: port {port} is not free, another one is taken: {e}");
        bind(0, v4, v6)
    })
}

/// Opens `port` (0: any) at `v4` and, where one socket can do both, at `v6`.
fn bind(port: u16, v4: Ipv4Addr, v6: Ipv6Addr) -> io::Result<TcpListener> {
    // IPv4 alone first: macOS gives an IPv6 socket a port that another program has for IPv4, and that
    // program would get the connections.
    let port = TcpListener::bind((v4, port))?.local_addr()?.port();
    let Ok(both) = TcpListener::bind((v6, port)) else { return TcpListener::bind((v4, port)) };
    // Still free for IPv4: this system keeps IPv6 sockets to IPv6 (Windows), and the addresses given to
    // the other devices are IPv4.
    Ok(TcpListener::bind((v4, port)).unwrap_or(both))
}

/// Where this computer itself reaches a socket [`bind`] opened at `address`.
fn from_here(address: SocketAddr) -> SocketAddr {
    // By IPv4 even for an IPv6 socket, which takes both: IPv6 may be turned off.
    if address.ip().is_unspecified() { SocketAddr::new(Ipv4Addr::LOCALHOST.into(), address.port()) } else { address }
}

fn accept_all(shared: &Arc<Shared>, socket: &TcpListener) {
    loop {
        let accepted = socket.accept();
        if shared.links().stopped {
            return;
        }
        match accepted {
            Ok((stream, from)) => shared.serve(stream, from),
            // Too many files open, most often: it would fail again at once.
            Err(e) => {
                tracing::warn!("device sync: a connection cannot be accepted: {e}");
                thread::sleep(Duration::from_millis(100));
            }
        }
    }
}

/// The place of a connection among the few there can be. Its end closes the connection.
struct Slot {
    shared: Arc<Shared>,
    n: u64,
}

impl Drop for Slot {
    fn drop(&mut self) {
        let mut links = self.shared.links();
        let stream = links.open.remove(&self.n);
        links.closing += 1;
        drop(links);
        self.shared.ended.notify_all();
        // Without the lock: macOS can take a second to close a connection that a firewall watches, and
        // neither the next ones nor the end of the listener are to wait for it.
        drop(stream);
        self.shared.links().closing -= 1;
    }
}

fn refuse(link: &mut Accepted, why: Refused) {
    // The other side may be gone.
    let _ = frame::send(link, &Message::Refused(why));
}

impl Shared {
    fn links(&self) -> MutexGuard<'_, Links> {
        self.links.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn offer(&self) -> MutexGuard<'_, Option<Offer>> {
        self.offer.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn slot(self: &Arc<Self>, stream: &TcpStream) -> Option<Slot> {
        let mut links = self.links();
        if links.stopped || links.open.len() + links.closing >= MAX_LINKS {
            return None;
        }
        // To close it from the thread that stops the listener.
        let stream = stream.try_clone().ok()?;
        links.last += 1;
        let n = links.last;
        links.open.insert(n, stream);
        Some(Slot { shared: self.clone(), n })
    }

    /// Talks with whoever opened `stream`, on a thread of its own.
    fn serve(self: &Arc<Self>, stream: TcpStream, from: SocketAddr) {
        let Some(slot) = self.slot(&stream) else {
            tracing::debug!("device sync: one connection too many");
            return;
        };
        let shared = self.clone();
        let talk = move || {
            let events = shared.talk(stream, from);
            // Told once the connection is closed: what is done about it takes the time it takes.
            drop(slot);
            for event in events {
                if !shared.links().stopped {
                    (shared.events)(event);
                }
            }
        };
        if let Err(e) = named().spawn(talk) {
            tracing::warn!("device sync: a connection cannot be served: {e}");
        }
    }

    /// The whole conversation on a connection. Returns what there is to tell about it.
    fn talk(&self, stream: TcpStream, from: SocketAddr) -> Vec<DirectEvent> {
        let until = Instant::now() + self.limits.handshake;
        let opened = tls::accept(stream, &self.tls, self.limits.idle, until);
        let first = opened.and_then(|(mut link, key)| Ok((frame::read(&mut link, FIRST_FRAME)?, link, key)));
        let (first, mut link, key) = match first {
            Ok(first) => first,
            Err(e) => {
                tracing::debug!("device sync: a connection was refused: {e:#}");
                return Vec::new();
            }
        };
        link.sock.end_at(None);
        match first {
            // A device tries every address of this one, and keeps the first that answers.
            None => Vec::new(),
            Some(_) if key == self.identity.public_key() => {
                tracing::warn!("device sync: another device has the key of this one");
                Vec::new()
            }
            Some(Frame::Message(Message::Hello { format, read })) => self.exchange(&mut link, &key, from, format, read.as_ref()),
            Some(Frame::Message(Message::Pair(asked))) => self.pair(&mut link, key, asked),
            Some(other) => {
                tracing::debug!("device sync: a connection started with `{other:?}`");
                Vec::new()
            }
        }
    }

    fn exchange(&self, link: &mut Accepted, key: &[u8; 32], from: SocketAddr, format: u32, read: Option<&Place>) -> Vec<DirectEvent> {
        let peer = match self.peers.known(key) {
            Ok(Member::Here(peer)) => peer,
            Ok(Member::Removed) => {
                refuse(link, self.removed(DeviceId::of_key(key)));
                return Vec::new();
            }
            Ok(Member::Unknown) => {
                refuse(link, Refused::Unknown);
                return Vec::new();
            }
            Err(e) => {
                tracing::warn!("device sync: the devices of the group cannot be read: {e:#}");
                refuse(link, Refused::Failed);
                return Vec::new();
            }
        };
        let mut session = Session { link, me: self.identity.id(), peer, engine: &*self.engine, patience: self.limits.patience };
        match session.run_server(format, read) {
            Ok(()) => vec![DirectEvent::Exchanged { peer, via: Via::of(from.ip()) }],
            Err(error) => vec![DirectEvent::Failed { peer, error }],
        }
    }

    /// Why the device `id`, which the user took out of the group, is not answered.
    fn removed(&self, id: DeviceId) -> Refused {
        let when = Want { k: Kind::Device, u: id.to_string(), all: false, p: vec!["removed".into()] };
        match self.engine.values(&[when], 1) {
            Ok(said) => said.into_iter().find(|o| !o.f.is_empty()).map_or(Refused::Unknown, |o| Refused::Removed { last: Box::new(o) }),
            Err(e) => {
                tracing::warn!("device sync: when a device was taken out of the group cannot be read: {e:#}");
                Refused::Failed
            }
        }
    }

    /// A device asks to join the group.
    fn pair(&self, link: &mut Accepted, key: [u8; 32], asked: Pair) -> Vec<DirectEvent> {
        if let Err(e) = check_format(link, asked.format) {
            tracing::info!("device sync: a device cannot join: {e:#}");
            return Vec::new();
        }
        // Its own statement: the code is free again while the newcomer is written down.
        let shown = Offer::show(&mut self.offer(), &asked.secret);
        if let Shown::Wrong { ended } = shown {
            tracing::debug!("device sync: a device tried a code that is not good");
            refuse(link, Refused::Code);
            return if ended { vec![DirectEvent::CodeGone] } else { Vec::new() };
        }
        let peer = DeviceId::of_key(&key);
        let newcomer = Newcomer {
            key,
            name: short(&asked.name),
            kind: short(&asked.kind),
            port: asked.port.filter(|port| *port != 0),
            addresses: asked.addresses.into_iter().filter(|a| a.target().is_some()).take(MAX_ADDRESSES).collect(),
        };
        match self.peers.welcome(&newcomer) {
            Ok(group) => {
                if let Err(e) = frame::send(link, &Message::Welcome(group)) {
                    tracing::warn!("device sync: {peer} is in the group, but may not know it: {e:#}");
                }
                vec![DirectEvent::Joined { peer }]
            }
            Err(error) => {
                refuse(link, Refused::Failed);
                vec![DirectEvent::Failed { peer, error }, DirectEvent::CodeGone]
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_port_that_is_taken_is_left_to_whoever_has_it() {
        let open = |port| open(port, Ipv4Addr::LOCALHOST, Ipv6Addr::LOCALHOST).unwrap();
        let first = open(None);
        let port = first.local_addr().unwrap().port();
        // IPv4 whatever the system does of IPv6: these are the addresses given.
        assert!(first.local_addr().unwrap().is_ipv4());
        let other = open(Some(port)).local_addr().unwrap().port();
        assert!(other != port && other != 0);
        // Free again, it is kept from one time to the next.
        drop(first);
        assert_eq!(open(Some(port)).local_addr().unwrap().port(), port);
    }

    #[test]
    fn a_socket_open_to_every_address_is_reached_without_ipv6() {
        for (address, here) in [
            ("0.0.0.0:4321", "127.0.0.1:4321"),
            // IPv6 may be turned off: such a socket opens all the same, and `::1` is nowhere.
            ("[::]:4321", "127.0.0.1:4321"),
            ("127.0.0.1:4321", "127.0.0.1:4321"),
            ("[::1]:4321", "[::1]:4321"),
        ] {
            assert_eq!(from_here(address.parse().unwrap()), here.parse().unwrap(), "{address}");
        }
    }
}
