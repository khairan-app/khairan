//! The side that goes to the other: from the addresses of a device to a connection with it.

use super::addresses::{Target, Via};
use super::code::{Code, hash_of};
use super::frame::{self, Frame, Message, Pair};
use super::listener::named;
use super::session::{FORMAT, Session, no_answer, receive};
use super::tls::{self, Dialed, Expected};
use super::{Address, DirectError, Joined, Limits, MAX_ADDRESSES, Newcomer, Peer, short};
use crate::device_sync::exchange::{Engine, Progress};
use crate::device_sync::identity::Identity;
use crate::device_sync::listening::{self, Listening};
use crate::device_sync::questions::{self, Answer, Question};
use crate::device_sync::stamp::DeviceId;
use crate::inbound::device_sync as checked;
use anyhow::{Error, Result};
use rustls::AlertDescription;
use std::collections::HashSet;
use std::io;
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, mpsc};
use std::time::Instant;

/// One exchange, both ways, started by this device: it reads `peer`, and `progress` tells how far it
/// is, then `peer` reads it. A device that is already reading the other one, on a connection the other
/// opened, does not read it twice.
///
/// # Errors
///
/// [`DirectError::find`] tells apart what the user can do something about. What was read before a
/// failure is kept: the next exchange goes on from there.
pub(crate) fn exchange(identity: &Identity, peer: &Peer, engine: &Arc<dyn Engine>, progress: &mut dyn FnMut(Progress)) -> Result<Via> {
    exchange_within(Limits::default(), identity, peer, engine, progress)
}

pub(super) fn exchange_within(
    limits: Limits,
    identity: &Identity,
    peer: &Peer,
    engine: &Arc<dyn Engine>,
    progress: &mut dyn FnMut(Progress),
) -> Result<Via> {
    let (mut link, _, via) = dial(limits, identity, Expected::Key(peer.key), peer.port, &peer.addresses)?;
    let is_near = link.sock.is_near();
    let mut session = Session { link: &mut link, me: identity.id(), peer: peer.id, engine: &**engine, is_near, patience: limits.patience };
    session.run_client(progress)?;
    Ok(via)
}

/// A connection with a computer that answers questions, until it is dropped.
pub(crate) struct Asking {
    link: Dialed,
}

/// Goes to `peer` to put questions to its AI. `None`: it answers none. Once `cut` is so, what is waited for ends at once.
///
/// # Errors
///
/// As [`exchange`].
pub(crate) fn ask(identity: &Identity, peer: &Peer, engine: &Arc<dyn Engine>, cut: Arc<AtomicBool>) -> Result<Option<Asking>> {
    ask_within(Limits::default(), identity, peer, engine, cut)
}

pub(super) fn ask_within(
    limits: Limits,
    identity: &Identity,
    peer: &Peer,
    engine: &Arc<dyn Engine>,
    cut: Arc<AtomicBool>,
) -> Result<Option<Asking>> {
    Ok(go_for(questions::KNOWN, limits, identity, peer, engine, cut)?.map(|link| Asking { link }))
}

/// A connection with `peer`, where it says what `known` stands for. `None`: it does not know that. Once `cut` is so, what is
/// waited for ends at once.
fn go_for(
    known: &str,
    limits: Limits,
    identity: &Identity,
    peer: &Peer,
    engine: &Arc<dyn Engine>,
    cut: Arc<AtomicBool>,
) -> Result<Option<Dialed>> {
    let (mut link, _, _) = dial(limits, identity, Expected::Key(peer.key), peer.port, &peer.addresses)?;
    link.sock.cut_by(cut);
    let is_near = link.sock.is_near();
    let mut session = Session { link: &mut link, me: identity.id(), peer: peer.id, engine: &**engine, is_near, patience: limits.patience };
    let knows = session.greet()?;
    if knows.iter().any(|it| it == known) {
        return Ok(Some(link));
    }
    frame::send(&mut link, &Message::Bye)?;
    Ok(None)
}

impl Asking {
    /// Puts `question`: what becomes of it is asked by [`Asking::wait`].
    pub(crate) fn put(&mut self, question: Question) -> Result<Answer> {
        let id = question.id.clone();
        self.said(&Message::Question(Box::new(question)), &id)
    }

    /// What became of the question `id`: the other device answers once it is over, or after a moment.
    pub(crate) fn wait(&mut self, id: &str) -> Result<Answer> {
        self.said(&Message::Wait { id: id.into() }, id)
    }

    /// The answer to the question `id` is here, or is not wanted any more.
    pub(crate) fn over(mut self, id: &str) -> Result<()> {
        frame::send(&mut self.link, &Message::Over { id: id.into() })?;
        frame::send(&mut self.link, &Message::Bye)
    }

    /// Says `what`, about the question `id`.
    fn said(&mut self, what: &Message, id: &str) -> Result<Answer> {
        frame::send(&mut self.link, what)?;
        match receive(&mut self.link)? {
            Frame::Message(Message::Answer(answer)) if answer.id == id => Ok(checked::questions::answer(answer)),
            other => Err(no_answer(what.name(), &other)),
        }
    }
}

/// A connection with a computer that says what it listens to, until it is dropped.
pub(crate) struct Following {
    link: Dialed,
}

/// Goes to `peer` to follow what it listens to. `None`: it does not say. Once `cut` is so, what is waited for ends at once.
///
/// # Errors
///
/// As [`exchange`].
pub(crate) fn follow(identity: &Identity, peer: &Peer, engine: &Arc<dyn Engine>, cut: Arc<AtomicBool>) -> Result<Option<Following>> {
    follow_within(Limits::default(), identity, peer, engine, cut)
}

pub(super) fn follow_within(
    limits: Limits,
    identity: &Identity,
    peer: &Peer,
    engine: &Arc<dyn Engine>,
    cut: Arc<AtomicBool>,
) -> Result<Option<Following>> {
    Ok(go_for(listening::KNOWN, limits, identity, peer, engine, cut)?.map(|link| Following { link }))
}

impl Following {
    /// What the other device listens to: at once the first time, then as soon as that changes, or after a while. It says too
    /// which of the meetings `about` will not come.
    pub(crate) fn next(&mut self, about: Vec<String>) -> Result<Listening> {
        frame::send(&mut self.link, &Message::Follow { about })?;
        match receive(&mut self.link)? {
            Frame::Message(Message::Listening(listening)) => Ok(checked::listening::listening(listening)),
            other => Err(no_answer("follow", &other)),
        }
    }
}

/// Joins the group of the computer that shows `code`, as `me` (whose key is the one of `identity`,
/// whatever it says).
///
/// # Errors
///
/// [`DirectError::find`] tells apart what the user can do something about.
pub(crate) fn join(identity: &Identity, code: &Code, me: &Newcomer) -> Result<Joined> {
    join_within(Limits::default(), identity, code, me)
}

pub(super) fn join_within(limits: Limits, identity: &Identity, code: &Code, me: &Newcomer) -> Result<Joined> {
    if *code.host() == hash_of(&identity.public_key()) {
        return Err(DirectError::CodeOwn.into());
    }
    if code.addresses().is_empty() {
        return Err(DirectError::NoAddress.into());
    }
    let (mut link, key, via) = dial(limits, identity, Expected::Hash(*code.host()), code.port(), code.addresses())?;
    let pair = Pair {
        format: FORMAT,
        secret: *code.secret(),
        name: short(&me.name),
        kind: me.kind.clone(),
        port: me.port,
        addresses: me.addresses.iter().take(MAX_ADDRESSES).cloned().collect(),
    };
    frame::send(&mut link, &Message::Pair(pair))?;
    match receive(&mut link)? {
        Frame::Message(Message::Welcome(group)) => {
            let host = Peer { id: DeviceId::of_key(&key), key, port: code.port(), addresses: code.addresses().to_vec() };
            Ok(Joined { group, host, via })
        }
        other => Err(no_answer("pair", &other)),
    }
}

/// A connection with the device that has the key `expected`, by one of `addresses`.
fn dial(limits: Limits, identity: &Identity, expected: Expected, port: u16, addresses: &[Address]) -> Result<(Dialed, [u8; 32], Via)> {
    let tls = tls::client_config(identity, expected)?;
    let reach = move |at: SocketAddr| {
        let stream = TcpStream::connect_timeout(&at, limits.connect)?;
        tls::connect(stream, &tls, limits.idle, Instant::now() + limits.handshake)
    };
    let look_up = |name: &str, port: u16| Ok((name, port).to_socket_addrs()?.collect());
    let ((mut link, key), via) = race(limits, port, addresses, look_up, reach)?;
    link.sock.end_at(None);
    Ok((link, key, via))
}

/// What `reach` gets from the first of `addresses` where it succeeds. All are tried at the same time,
/// but those of Tailscale start a little later: it may go through the local network itself.
fn race<T: Send + 'static>(
    limits: Limits,
    port: u16,
    addresses: &[Address],
    look_up: fn(&str, u16) -> io::Result<Vec<SocketAddr>>,
    reach: impl Fn(SocketAddr) -> Result<T> + Send + Sync + 'static,
) -> Result<(T, Via)> {
    let (tell, told) = mpsc::channel();
    let mut race = Race { reach: Arc::new(reach), tell, tried: HashSet::new(), running: 0 };
    let mut later = Vec::new();
    for target in addresses.iter().filter_map(Address::target).take(MAX_ADDRESSES) {
        match target {
            Target::Ip(ip) if Via::of(ip) == Via::Tailscale => later.push(SocketAddr::new(ip, port)),
            Target::Ip(ip) => race.try_at(SocketAddr::new(ip, port)),
            // The system may take seconds to say that nobody has this name.
            Target::Name(name) => race.run(move || Told::Found(look_up(&name, port))),
        }
    }
    let ahead = Instant::now() + limits.head_start;
    // Every attempt is over by then, unless the system still looks for a name.
    let end = ahead + limits.connect + limits.handshake;
    let mut failures = Vec::new();
    let mut newer = false;
    loop {
        let now = Instant::now();
        if race.running == 0 || now >= ahead {
            later.drain(..).for_each(|at| race.try_at(at));
        }
        if race.running == 0 || now >= end {
            break;
        }
        let until = if later.is_empty() { end } else { ahead };
        // Nothing heard: it is time for the next step.
        let Ok(heard) = told.recv_timeout(until.saturating_duration_since(now)) else { continue };
        race.running -= 1;
        match heard {
            Told::Tried(via, Ok(reached)) => return Ok((reached, via)),
            Told::Tried(via, Err(e)) => {
                newer |= speaks_another_version(&e);
                failures.push(format!("{via:?}: {e:#}"));
            }
            Told::Found(Ok(found)) => found.into_iter().take(MAX_ADDRESSES).for_each(|at| race.try_at(at)),
            Told::Found(Err(e)) => failures.push(format!("name: {e}")),
        }
    }
    let why = if newer { DirectError::Version { newer } } else { DirectError::Unreachable };
    Err(Error::from(why).context(format!("adresses essayées en vain ({})", failures.join("; "))))
}

/// What a thread of a race has to tell.
enum Told<T> {
    /// What is at an address.
    Tried(Via, Result<T>),
    /// Where a name leads.
    Found(io::Result<Vec<SocketAddr>>),
}

struct Race<R, T> {
    reach: Arc<R>,
    tell: mpsc::Sender<Told<T>>,
    tried: HashSet<SocketAddr>,
    /// Threads that have not told anything yet.
    running: usize,
}

impl<T: Send + 'static, R: Fn(SocketAddr) -> Result<T> + Send + Sync + 'static> Race<R, T> {
    fn try_at(&mut self, at: SocketAddr) {
        if self.tried.insert(at) {
            let reach = self.reach.clone();
            self.run(move || Told::Tried(Via::of(at.ip()), reach(at)));
        }
    }

    fn run(&mut self, work: impl FnOnce() -> Told<T> + Send + 'static) {
        let tell = self.tell.clone();
        // Once an address won, nobody hears the others: what they reached is closed here.
        match named().spawn(move || drop(tell.send(work()))) {
            Ok(_) => self.running += 1,
            Err(e) => tracing::warn!("device sync: an address cannot be tried: {e}"),
        }
    }
}

/// Whether the other side refused the version of the protocol this device speaks: it only has a later
/// one.
fn speaks_another_version(e: &Error) -> bool {
    let tls = e.downcast_ref::<io::Error>().and_then(|e| e.get_ref()?.downcast_ref::<rustls::Error>());
    matches!(tls, Some(rustls::Error::AlertReceived(AlertDescription::NoApplicationProtocol)))
}

#[cfg(test)]
mod tests {
    use super::super::AddressKind;
    use super::*;
    use anyhow::anyhow;
    use std::sync::Mutex;
    use std::time::Duration;

    const PORT: u16 = 4_321;
    const WIFI: &str = "192.0.2.10";
    const CABLE: &str = "192.0.2.20";
    const TAILSCALE: &str = "100.99.88.77";
    /// Longer than any test lasts.
    const LONG: Duration = Duration::from_secs(60);

    fn addresses(values: &[&str]) -> Vec<Address> {
        let kind = |v: &str| if v.ends_with(".local") { AddressKind::Name } else { AddressKind::Wifi };
        values.iter().map(|v| Address { kind: kind(v), value: (*v).into() }).collect()
    }

    /// Who wins among `values`, and which were tried. `answer` says what is at each: something, a
    /// failure, or nothing for ever.
    fn run(head_start: Duration, end: Duration, values: &[&str], answer: fn(&str) -> Option<bool>) -> (Result<(String, Via)>, Vec<String>) {
        let limits = Limits { head_start, connect: end, handshake: Duration::ZERO, ..Limits::default() };
        let tried = Arc::new(Mutex::new(Vec::new()));
        let reach = {
            let tried = tried.clone();
            move |at: SocketAddr| {
                assert_eq!(at.port(), PORT);
                let ip = at.ip().to_string();
                tried.lock().unwrap().push(ip.clone());
                match answer(&ip) {
                    Some(true) => Ok(ip),
                    Some(false) => Err(anyhow!("nobody at {ip}")),
                    None => loop {
                        std::thread::park();
                    },
                }
            }
        };
        let look_up = |name: &str, port: u16| match name {
            "Brindille.local" => Ok([WIFI, CABLE].map(|ip| SocketAddr::new(ip.parse().unwrap(), port)).to_vec()),
            _ => Err(io::Error::other("no such name")),
        };
        let won = race(limits, PORT, &addresses(values), look_up, reach);
        let mut tried = tried.lock().unwrap().clone();
        tried.sort();
        (won, tried)
    }

    #[test]
    fn the_local_network_goes_first() {
        let (won, tried) = run(LONG, LONG, &[TAILSCALE, WIFI], |_| Some(true));
        assert_eq!(won.unwrap(), (WIFI.to_string(), Via::Wifi));
        assert_eq!(tried, [WIFI]);
    }

    #[test]
    fn tailscale_does_not_wait_for_a_network_that_has_failed() {
        let (won, tried) = run(LONG, LONG, &[TAILSCALE, WIFI, CABLE], |ip| Some(ip == TAILSCALE));
        assert_eq!(won.unwrap(), (TAILSCALE.to_string(), Via::Tailscale));
        assert_eq!(tried.len(), 3);
        // Alone, it does not wait either.
        assert_eq!(run(LONG, LONG, &[TAILSCALE], |_| Some(true)).0.unwrap().1, Via::Tailscale);
    }

    #[test]
    fn tailscale_is_tried_after_its_head_start_when_nothing_answers() {
        let (won, _) = run(Duration::from_millis(5), LONG, &[WIFI, TAILSCALE], |ip| (ip == TAILSCALE).then_some(true));
        assert_eq!(won.unwrap().1, Via::Tailscale);
    }

    #[test]
    fn a_name_leads_to_addresses_that_are_tried_once() {
        let (won, _) = run(LONG, LONG, &["Hublot.local", "Brindille.local"], |ip| Some(ip == CABLE));
        assert_eq!(won.unwrap(), (CABLE.to_string(), Via::Wifi));
        let (won, tried) = run(LONG, LONG, &[WIFI, "Brindille.local", WIFI], |_| Some(false));
        won.unwrap_err();
        assert_eq!(tried, [WIFI, CABLE]);
    }

    #[test]
    fn a_device_that_answers_nowhere_is_unreachable() {
        let (won, _) = run(LONG, LONG, &[WIFI, TAILSCALE, "Hublot.local"], |_| Some(false));
        let e = won.unwrap_err();
        assert_eq!(DirectError::find(&e), Some(DirectError::Unreachable));
        let said = format!("{e:#}");
        assert!(["nobody at 192.0.2.10", "nobody at 100.99.88.77", "no such name"].iter().all(|s| said.contains(s)), "{said}");
        // Nothing to try, then nothing that ever answers.
        for (values, end) in [(&["example.org", ""][..], LONG), (&[WIFI, TAILSCALE][..], Duration::from_millis(5))] {
            let (won, tried) = run(Duration::from_millis(5), end, values, |_| None);
            assert_eq!(DirectError::find(&won.unwrap_err()), Some(DirectError::Unreachable));
            assert!(tried.len() <= values.len());
        }
    }

    #[test]
    fn only_so_many_addresses_are_tried() {
        let many: Vec<String> = (1..=40).map(|n| format!("192.0.2.{n}")).collect();
        let (won, tried) = run(LONG, LONG, &many.iter().map(String::as_str).collect::<Vec<_>>(), |_| Some(false));
        won.unwrap_err();
        assert_eq!(tried.len(), MAX_ADDRESSES);
    }
}
