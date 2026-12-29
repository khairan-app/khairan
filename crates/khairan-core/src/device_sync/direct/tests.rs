//! Whole conversations between devices, over real connections on this computer's own loopback.

use super::code::{Code, Offer, OnShow, hash_of, new_secret};
use super::dialer::{Asking, Following, ask_within, exchange_within, follow_within, join_within};
use super::frame::{self, Frame, MAX_FRAME, Message, Pair, Refused};
use super::listener::Listener;
use super::session::{FORMAT, receive};
use super::tls::{self, Dialed, Expected};
use super::{Address, AddressKind, DirectError, DirectEvent, Limits, Member, Newcomer, Peer, Peers, Via};
use crate::device_sync::exchange::{Engine, Progress};
use crate::device_sync::identity::{Group, Identity, encode};
use crate::device_sync::listening::{Listened, Listening, Told};
use crate::device_sync::memory::Memory;
use crate::device_sync::questions::{About, Answer, Answers, Question, State};
use crate::device_sync::stamp::DeviceId;
use crate::device_sync::state::Kind;
use crate::i18n_messages::localize;
use anyhow::{Result, bail};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Barrier, Condvar, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};

/// Longer than anything takes on a busy computer: only what is broken lasts that long.
pub(super) const LONG: Duration = Duration::from_secs(20);

const LIMITS: Limits = Limits { connect: LONG, handshake: LONG, idle: LONG, patience: LONG, head_start: Duration::from_millis(5) };

/// A new device.
pub(super) fn identity() -> Identity {
    Identity::create_on(tempfile::tempdir().unwrap().path(), None).unwrap()
}

/// The two ends of a connection. A test that would wait for ever fails instead.
pub(super) fn sockets() -> (TcpStream, TcpStream) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let near = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let far = listener.accept().unwrap().0;
    for end in [&near, &far] {
        end.set_read_timeout(Some(LONG)).unwrap();
    }
    (near, far)
}

/// Knows nobody, and answers no question.
pub(super) struct Nobody;

impl Peers for Nobody {
    fn known(&self, _key: &[u8; 32]) -> Result<Member> {
        Ok(Member::Unknown)
    }

    fn welcome(&self, _newcomer: &Newcomer) -> Result<Group> {
        bail!("nobody joins")
    }
}

/// The questions put to a device, answered by hand.
#[derive(Default)]
struct Played {
    /// What each of them became.
    asked: Mutex<BTreeMap<String, Answer>>,
    given: Condvar,
    /// What was put, and what was over, in order.
    heard: Mutex<Vec<String>>,
    /// What it listens to.
    on: Mutex<Listening>,
    changed: Condvar,
}

impl Played {
    fn give(&self, id: &str, text: &str) {
        self.asked.lock().unwrap().insert(id.into(), Answer { id: id.into(), state: State::Done, text: text.into() });
        self.given.notify_all();
    }

    fn hears(&self, what: String) {
        self.heard.lock().unwrap().push(what);
    }

    fn listens_to(&self, on: Listening) {
        *self.on.lock().unwrap() = on;
        self.changed.notify_all();
    }
}

impl Answers for Played {
    fn asked(&self, from: DeviceId, question: Question) -> Answer {
        self.hears(format!("{from} puts {}: {}", question.id, question.text));
        let running = Answer { id: question.id.clone(), state: State::Running, text: String::new() };
        self.asked.lock().unwrap().entry(question.id).or_insert(running).clone()
    }

    fn wait(&self, _from: DeviceId, id: &str) -> Answer {
        let asked = self.asked.lock().unwrap();
        let (asked, _) = self.given.wait_timeout_while(asked, LONG, |all| all[id].state == State::Running).unwrap();
        asked[id].clone()
    }

    fn over(&self, from: DeviceId, id: &str) {
        self.hears(format!("{from} is done with {id}"));
    }

    fn listening(&self, from: DeviceId, about: &BTreeSet<String>, told: &mut Told) -> Result<Listening> {
        self.hears(format!("{from} follows it, and asks after {about:?}"));
        let on = self.on.lock().unwrap();
        let (on, _) = self.changed.wait_timeout_while(on, LONG, |on| told.last.as_ref() == Some(on)).unwrap();
        told.last = Some(on.clone());
        Ok(on.clone())
    }
}

/// The group, as one of its devices knows it.
struct Known {
    group: Group,
    keys: Mutex<BTreeSet<[u8; 32]>>,
    removed: Mutex<BTreeSet<[u8; 32]>>,
    welcomed: Mutex<Vec<Newcomer>>,
    /// Newcomers cannot be written down.
    full: bool,
    visits: Mutex<Vec<DeviceId>>,
    answers: Option<Played>,
}

impl Peers for Known {
    fn known(&self, key: &[u8; 32]) -> Result<Member> {
        Ok(match self.keys.lock().unwrap().contains(key) {
            true => Member::Here(DeviceId::of_key(key)),
            false if self.removed.lock().unwrap().contains(key) => Member::Removed,
            false => Member::Unknown,
        })
    }

    fn welcome(&self, newcomer: &Newcomer) -> Result<Group> {
        if self.full {
            bail!("the disk is full");
        }
        self.keys.lock().unwrap().insert(newcomer.key);
        self.welcomed.lock().unwrap().push(newcomer.clone());
        Ok(self.group.clone())
    }

    fn visited(&self, id: DeviceId) {
        self.visits.lock().unwrap().push(id);
    }

    fn answers(&self) -> Option<&dyn Answers> {
        self.answers.as_ref().map(|played| played as &dyn Answers)
    }
}

struct Device {
    identity: Arc<Identity>,
    memory: Arc<Memory>,
    known: Arc<Known>,
}

/// A device that listens.
struct Open {
    listener: Listener,
    on_show: Arc<OnShow>,
    key: [u8; 32],
    events: mpsc::Receiver<DirectEvent>,
}

impl Device {
    fn new() -> Device {
        Device::with(None)
    }

    fn with(answers: Option<Played>) -> Device {
        let identity = identity();
        let memory = Memory::new(u32::from_str_radix(&identity.id().to_string(), 16).unwrap());
        let known = Known {
            group: Group::new().unwrap(),
            keys: Mutex::default(),
            removed: Mutex::default(),
            welcomed: Mutex::default(),
            full: false,
            visits: Mutex::default(),
            answers,
        };
        Device { identity: Arc::new(identity), memory: Arc::new(memory), known: Arc::new(known) }
    }

    fn id(&self) -> DeviceId {
        self.identity.id()
    }

    fn knows(&self, other: &Device) {
        self.known.keys.lock().unwrap().insert(other.identity.public_key());
    }

    fn listen(&self, limits: Limits) -> Open {
        self.listen_on(TcpListener::bind("127.0.0.1:0").unwrap(), limits)
    }

    fn listen_on(&self, socket: TcpListener, limits: Limits) -> Open {
        let (tell, events) = mpsc::channel();
        let tell = Arc::new(move |e| drop(tell.send(e)));
        let (identity, on_show) = (self.identity.clone(), Arc::new(OnShow::default()));
        let listener = Listener::on(socket, identity, self.memory.clone(), self.known.clone(), on_show.clone(), tell, limits).unwrap();
        Open { listener, on_show, key: self.identity.public_key(), events }
    }

    /// This device, as another one knows it when it listens on `port`.
    fn at(&self, port: u16) -> Peer {
        Peer { id: self.id(), key: self.identity.public_key(), port, addresses: vec![loopback()] }
    }

    /// One exchange with `peer`, started by this device.
    fn exchange(&self, peer: &Peer, progress: &mut dyn FnMut(Progress)) -> Result<Via> {
        let engine: Arc<dyn Engine> = self.memory.clone();
        exchange_within(LIMITS, &self.identity, peer, &engine, progress)
    }

    /// Goes to `peer` to put questions, until `cut`.
    fn asks(&self, peer: &Peer, cut: &Arc<AtomicBool>) -> Result<Option<Asking>> {
        let engine: Arc<dyn Engine> = self.memory.clone();
        ask_within(LIMITS, &self.identity, peer, &engine, cut.clone())
    }

    /// Goes to `peer` to follow what it listens to, until `cut`.
    fn follows(&self, peer: &Peer, cut: &Arc<AtomicBool>) -> Result<Option<Following>> {
        let engine: Arc<dyn Engine> = self.memory.clone();
        follow_within(LIMITS, &self.identity, peer, &engine, cut.clone())
    }

    fn played(&self) -> &Played {
        self.known.answers.as_ref().unwrap()
    }

    /// A connection to the device `to`, on which nothing is said yet.
    fn call(&self, to: &Peer) -> Dialed {
        let stream = TcpStream::connect(("127.0.0.1", to.port)).unwrap();
        let config = tls::client_config(&self.identity, Expected::Key(to.key)).unwrap();
        tls::connect(stream, &config, LONG, Instant::now() + LONG).unwrap().0
    }

    fn join(&self, code: &Code) -> Result<super::Joined> {
        join_within(LIMITS, &self.identity, code, &phone())
    }

    /// When it was taken out of the group, as far as it knows.
    fn said_removed(&self) -> Option<serde_json::Value> {
        self.memory.read(Kind::Device, &self.id().to_string()).remove("removed")
    }

    fn notes(&self, from: usize, to: usize) {
        for i in from..to {
            self.memory.write(Kind::Note, &format!("n{i}"), "title", json!(format!("Note {i}")));
        }
    }
}

impl Open {
    fn port(&self) -> u16 {
        self.listener.port()
    }

    fn event(&self) -> DirectEvent {
        self.events.recv_timeout(LONG).unwrap()
    }

    fn code(&self) -> Code {
        let secret = new_secret().unwrap();
        self.on_show.show(&secret).unwrap();
        Code::new(self.port(), &[loopback()], &self.key, secret)
    }
}

/// Two devices of one group.
fn linked() -> (Device, Device) {
    let (a, b) = (Device::new(), Device::new());
    a.knows(&b);
    b.knows(&a);
    (a, b)
}

/// A phone, and a computer that answers its questions.
fn phone_and_computer() -> (Device, Device) {
    let (phone, computer) = (Device::new(), Device::with(Some(Played::default())));
    phone.knows(&computer);
    computer.knows(&phone);
    (phone, computer)
}

const Q0: &str = "00000000-0000-4000-8000-000000000000";
const Q1: &str = "00000000-0000-4000-8000-000000000001";

fn named(n: u32) -> String {
    format!("00000000-0000-4000-8000-{n:012}")
}

fn question(id: &str) -> Question {
    Question { id: id.into(), text: "Qui vérifie ?".into(), lang: "fr".into(), meeting: About::default(), before: Vec::new() }
}

fn loopback() -> Address {
    Address { kind: AddressKind::Wifi, value: "127.0.0.1".into() }
}

fn phone() -> Newcomer {
    Newcomer { key: [0; 32], name: "iPhone de Camille".into(), kind: "phone".into(), port: None, addresses: Vec::new() }
}

fn hello() -> Message {
    Message::Hello { format: FORMAT, read: None, knows: Vec::new() }
}

fn why<T: std::fmt::Debug>(done: Result<T>) -> Option<DirectError> {
    DirectError::find(&done.unwrap_err())
}

/// Whether the other side closed the connection, without a word.
fn is_closed(stream: &mut TcpStream) -> bool {
    stream.set_read_timeout(Some(LONG)).unwrap();
    match stream.read(&mut [0; 1]) {
        Ok(n) => n == 0,
        Err(e) => frame::is_closed(&e),
    }
}

#[test]
fn two_devices_end_the_same_after_one_exchange() {
    let (a, b) = linked();
    let open = b.listen(LIMITS);
    a.notes(0, 1_200);
    a.memory.delete(Kind::Note, "n5");
    // Larger than what TLS sends at once, and nothing deflates.
    let drawing: Vec<u8> = (0..700_000_u32).flat_map(|i| i.wrapping_mul(2_654_435_761).to_be_bytes()).collect();
    let drawing = a.memory.attach("n1", "files/x", &drawing);
    b.memory.write(Kind::Project, "p1", "name", json!("Cygne"));
    b.memory.write(Kind::Note, "m1", "body", json!("Réunion Hublot. ".repeat(50_000)));
    let photo = b.memory.attach("m1", "files/y", b"a photo");

    let mut seen = Vec::new();
    assert_eq!(a.exchange(&b.at(open.port()), &mut |p| seen.push(p)).unwrap(), Via::Wifi);
    assert!(matches!(open.event(), DirectEvent::Exchanged { peer, via: Via::Wifi } if peer == a.id()));
    assert_eq!(seen, [(0, 2), (2, 2), (3, 3)].map(|(done, total)| Progress { done, total }));
    assert_eq!((a.memory.count(), b.memory.count()), (1_201, 1_201));
    for (kind, uid) in [(Kind::Note, "n1"), (Kind::Note, "n1199"), (Kind::Note, "n5"), (Kind::Project, "p1"), (Kind::Note, "m1")] {
        assert_eq!(a.memory.read(kind, uid), b.memory.read(kind, uid), "{uid}");
    }
    for file in [&drawing, &photo] {
        assert_eq!(a.memory.file(file).unwrap().unwrap(), b.memory.file(file).unwrap().unwrap());
    }
    // Nothing new: nothing is asked again.
    let asked = (a.memory.asked(), b.memory.asked());
    a.exchange(&b.at(open.port()), &mut |_| {}).unwrap();
    assert_eq!((a.memory.asked(), b.memory.asked()), asked);
}

#[test]
fn a_device_with_another_key_than_the_one_expected_is_not_talked_to() {
    let (a, b) = linked();
    let c = Device::new();
    a.notes(0, 1);
    let open = c.listen(LIMITS);
    c.knows(&a);
    // At the address of `b`, by now, there is `c`.
    let e = a.exchange(&b.at(open.port()), &mut |_| {}).unwrap_err();
    assert_eq!(DirectError::find(&e), Some(DirectError::Unreachable));
    assert!(format!("{e:#}").contains("ApplicationVerificationFailure"), "{e:#}");
    // Nobody at all.
    drop(open);
    let nobody = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    assert_eq!(why(a.exchange(&b.at(nobody), &mut |_| {})), Some(DirectError::Unreachable));
    assert_eq!((a.memory.asked(), c.memory.count()), (0, 0));
}

#[test]
fn a_device_that_is_not_in_the_group_gets_nothing() {
    let (a, stranger) = (Device::new(), Device::new());
    let content = a.memory.attach("n1", "files/x", b"a drawing");
    let open = a.listen(LIMITS);
    let to = a.at(open.port());
    assert_eq!(why(stranger.exchange(&to, &mut |_| {})), Some(DirectError::NotInGroup));
    // Whatever it starts with.
    for said in [
        Message::Changes { since: None },
        Message::Values { wants: Vec::new() },
        Message::File { sha256: content },
        Message::Turn,
        Message::Question(Box::new(question(Q1))),
        Message::Wait { id: Q1.into() },
    ] {
        let mut link = stranger.call(&to);
        frame::send(&mut link, &said).unwrap();
        assert!(frame::read(&mut link, MAX_FRAME).unwrap().is_none(), "{said:?}");
    }
    // More than 4 KB is not even read, whatever it says.
    let pair = json!({"pair": {"format": FORMAT, "secret": encode(open.code().secret()), "name": "", "type": "phone"}}).to_string();
    let mut link = stranger.call(&to);
    link.write_all(&[&[0, 0, 0x10, 1, 1], format!("{pair:4097}").as_bytes()].concat()).unwrap();
    assert!(frame::read(&mut link, MAX_FRAME).unwrap().is_none());
    assert!(a.known.welcomed.lock().unwrap().is_empty());
    // Once refused, it is not listened to any more.
    let mut link = stranger.call(&to);
    frame::send(&mut link, &hello()).unwrap();
    assert!(matches!(frame::read(&mut link, MAX_FRAME), Ok(Some(Frame::Message(Message::Refused(Refused::Unknown))))));
    let _ = frame::send(&mut link, &Message::Changes { since: None });
    assert!(frame::read(&mut link, MAX_FRAME).unwrap().is_none());
    assert_eq!(a.memory.asked(), 0);
    assert!(open.events.try_recv().is_err());
}

#[test]
fn a_device_removed_from_the_group_reads_no_more() {
    let (a, b) = linked();
    let open = a.listen(LIMITS);
    a.notes(0, 2);
    b.exchange(&a.at(open.port()), &mut |_| {}).unwrap();
    let keys = std::mem::take(&mut *a.known.keys.lock().unwrap());
    a.notes(2, 4);
    b.notes(10, 11);
    assert_eq!(why(b.exchange(&a.at(open.port()), &mut |_| {})), Some(DirectError::NotInGroup));
    assert_eq!(b.said_removed(), None);
    // Taken out by the user: it is told so, and nothing else.
    *a.known.removed.lock().unwrap() = keys;
    a.memory.write(Kind::Device, &b.id().to_string(), "removed", json!("2026-12-23T10:00:00Z"));
    assert_eq!(why(b.exchange(&a.at(open.port()), &mut |_| {})), Some(DirectError::Removed));
    assert_eq!(b.said_removed(), Some(json!("2026-12-23T10:00:00Z")));
    // Linked again by a third device, `a` has not heard of it yet: `b` knows better.
    b.memory.write(Kind::Device, &b.id().to_string(), "removed", json!(null));
    assert_eq!(why(b.exchange(&a.at(open.port()), &mut |_| {})), Some(DirectError::Removed));
    assert_eq!(b.said_removed(), None);
    // Its notes, and `b` itself.
    assert_eq!((a.memory.count(), b.memory.count()), (2 + 2 + 1, 2 + 1 + 1));
}

/// Whoever holds it may keep the connection it had.
#[test]
fn a_device_taken_out_of_the_group_is_answered_nothing_more() {
    let (a, b) = linked();
    let open = a.listen(LIMITS);
    a.notes(0, 2);
    let mut link = b.call(&a.at(open.port()));
    let mut says = |said: &Message| {
        frame::send(&mut link, said).unwrap();
        receive(&mut link)
    };
    assert!(matches!(says(&hello()), Ok(Frame::Message(Message::Hello { .. }))));
    assert!(matches!(says(&Message::Changes { since: None }), Ok(Frame::Message(Message::Page(page))) if page.objects.len() == 2));
    a.memory.take_out(b.id());
    assert_eq!(why(says(&Message::Changes { since: None })), Some(DirectError::OtherFailed));
    assert!(matches!(open.event(), DirectEvent::Failed { peer, .. } if peer == b.id()));
}

/// Nor on a connection this device opened.
#[test]
fn a_device_taken_out_while_it_is_read_reads_nothing_in_its_turn() {
    let (a, b) = linked();
    let open = b.listen(LIMITS);
    a.notes(0, 2);
    b.notes(10, 11);
    a.exchange(&b.at(open.port()), &mut |_| a.memory.take_out(b.id())).unwrap_err();
    assert!(matches!(open.event(), DirectEvent::Failed { peer, .. } if peer == a.id()));
    assert_eq!((a.memory.count(), b.memory.count()), (3, 1));
}

#[test]
fn a_web_page_does_not_disturb_the_listener() {
    let (a, b) = linked();
    let open = a.listen(LIMITS);
    let mut page = TcpStream::connect(("127.0.0.1", open.port())).unwrap();
    page.set_read_timeout(Some(LONG)).unwrap();
    page.write_all(b"POST /changes HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: 2\r\n\r\n{}").unwrap();
    // At most what TLS says of it, then the connection is closed.
    let mut answer = Vec::new();
    let end = page.read_to_end(&mut answer);
    assert!(end.is_ok() || end.is_err_and(|e| frame::is_closed(&e)));
    assert!(answer.len() < 10, "{answer:?}");
    b.exchange(&a.at(open.port()), &mut |_| {}).unwrap();
}

#[test]
fn frames_that_make_no_sense_only_end_their_connection() {
    let (a, b) = linked();
    let open = a.listen(LIMITS);
    let to = a.at(open.port());
    // Too large, cut, deflated into too much: after the hello, of a device of the group.
    let mut bomb = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::fast());
    for _ in 0..=MAX_FRAME >> 20 {
        bomb.write_all(&[b' '; 1 << 20]).unwrap();
    }
    let bomb = bomb.finish().unwrap();
    let head = |len: usize, what: u8| [&u32::try_from(len).unwrap().to_be_bytes()[..], &[what]].concat();
    for bad in [head(MAX_FRAME + 1, 3), [head(100, 1), vec![b'{'; 10]].concat(), [head(bomb.len(), 2), bomb].concat()] {
        let mut link = b.call(&to);
        frame::send(&mut link, &hello()).unwrap();
        assert!(matches!(receive(&mut link), Ok(Frame::Message(Message::Hello { .. }))));
        link.write_all(&bad).unwrap();
        link.flush().unwrap();
        link.sock.close();
        let DirectEvent::Failed { peer, error } = open.event() else { panic!("no failure") };
        assert_eq!(peer, b.id());
        assert_eq!(DirectError::find(&error), None, "{error:#}");
    }
    b.exchange(&to, &mut |_| {}).unwrap();
}

/// A way to `port` that can be cut.
fn relay(port: u16) -> (u16, impl Fn()) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let from = listener.local_addr().unwrap().port();
    let ends = Arc::new(Mutex::new(Vec::new()));
    let kept = ends.clone();
    thread::spawn(move || {
        let near = listener.accept().unwrap().0;
        let far = TcpStream::connect(("127.0.0.1", port)).unwrap();
        for (from, to) in [(&near, &far), (&far, &near)] {
            let (mut from, mut to) = (from.try_clone().unwrap(), to.try_clone().unwrap());
            thread::spawn(move || drop(std::io::copy(&mut from, &mut to)));
        }
        kept.lock().unwrap().extend([near, far]);
    });
    (from, move || ends.lock().unwrap().iter().for_each(|end| end.shutdown(Shutdown::Both).unwrap()))
}

#[test]
fn an_exchange_cut_in_the_middle_goes_on_from_there() {
    let (a, b) = linked();
    let open = a.listen(LIMITS);
    a.notes(0, 1_200);
    let (port, cut) = relay(open.port());
    // Once the first page is read.
    b.exchange(&a.at(port), &mut |p| {
        if p.done > 0 {
            cut();
        }
    })
    .unwrap_err();
    assert!(matches!(open.event(), DirectEvent::Failed { peer, .. } if peer == b.id()));
    assert_eq!((b.memory.count(), a.memory.asked()), (500, 500));
    let mut seen = Vec::new();
    b.exchange(&a.at(open.port()), &mut |p| seen.push(p)).unwrap();
    assert_eq!(seen, [0, 500, 700].map(|done| Progress { done, total: 700 }));
    assert_eq!((b.memory.count(), a.memory.asked()), (1_200, 1_200));
}

#[test]
fn whoever_says_nothing_is_dropped_at_the_deadline() {
    let (a, b) = linked();
    let open = a.listen(Limits { handshake: Duration::from_millis(40), ..LIMITS });
    // Before TLS, then after it.
    assert!(is_closed(&mut TcpStream::connect(("127.0.0.1", open.port())).unwrap()));
    let stream = TcpStream::connect(("127.0.0.1", open.port())).unwrap();
    let config = tls::client_config(&b.identity, Expected::Key(a.identity.public_key())).unwrap();
    // On a busy computer the deadline may come before the end of the handshake.
    if let Ok((mut link, _)) = tls::connect(stream, &config, LONG, Instant::now() + LONG) {
        assert!(frame::read(&mut link, MAX_FRAME).unwrap().is_none());
    }
}

#[test]
fn a_listener_that_stops_ends_its_connections_and_frees_its_port() {
    let (a, b) = linked();
    let open = a.listen(LIMITS);
    let to = a.at(open.port());
    let _silent = TcpStream::connect(("127.0.0.1", to.port)).unwrap();
    let mut link = b.call(&to);
    frame::send(&mut link, &hello()).unwrap();
    assert!(matches!(receive(&mut link), Ok(Frame::Message(Message::Hello { .. }))));
    let started = Instant::now();
    let Open { listener, events, .. } = open;
    drop(listener);
    // Less than what it waits for a connection that does not end.
    assert!(started.elapsed() < Duration::from_secs(5), "{:?}", started.elapsed());
    assert!(frame::read(&mut link, MAX_FRAME).unwrap().is_none());
    // Stopped on purpose: no failure is told.
    assert!(events.recv_timeout(LONG).is_err_and(|e| e == mpsc::RecvTimeoutError::Disconnected));
    // A program that another test is starting holds a copy of every socket for an instant: the port is not free at once.
    let stopped = Instant::now();
    let freed = loop {
        match TcpListener::bind(("127.0.0.1", to.port)) {
            Ok(listener) => break listener,
            Err(e) => assert!(stopped.elapsed() < LONG, "the port is not free: {e}"),
        }
        thread::sleep(Duration::from_millis(5));
    };
    let again = a.listen_on(freed, LIMITS);
    b.exchange(&a.at(again.port()), &mut |_| {}).unwrap();
}

#[test]
fn two_devices_can_go_to_each_other_at_the_same_time() {
    let (a, b) = linked();
    let (at_a, at_b) = (a.listen(LIMITS), b.listen(LIMITS));
    a.notes(0, 700);
    b.notes(1_000, 1_700);
    let together = Barrier::new(2);
    thread::scope(|s| {
        for (from, to) in [(&a, b.at(at_b.port())), (&b, a.at(at_a.port()))] {
            let together = &together;
            s.spawn(move || {
                together.wait();
                from.exchange(&to, &mut |_| {}).unwrap();
            });
        }
    });
    assert_eq!((a.memory.count(), b.memory.count()), (1_400, 1_400));
    // Neither read the same thing twice.
    assert_eq!((a.memory.asked(), b.memory.asked()), (700, 700));
}

#[test]
fn a_question_is_put_and_its_answer_waited_for() {
    let (phone, computer) = phone_and_computer();
    let open = computer.listen(LIMITS);
    let to = computer.at(open.port());
    phone.notes(0, 3);
    let mut other = phone.asks(&to, &Arc::default()).unwrap().unwrap();
    assert_eq!(other.put(question(Q1)).unwrap().state, State::Running);
    computer.played().give(Q1, "Thomas");
    let answer = other.wait(Q1).unwrap();
    assert_eq!((answer.id.as_str(), answer.state, answer.text.as_str()), (Q1, State::Done, "Thomas"));
    // Put again, it is the same one.
    assert_eq!(other.put(question(Q1)).unwrap().state, State::Done);
    other.over(Q1).unwrap();
    // Neither read the other, which hears of no visit: the first is the one of the exchange that follows.
    assert_eq!((phone.memory.asked(), computer.memory.asked(), computer.memory.count()), (0, 0, 0));
    assert_eq!(*computer.known.visits.lock().unwrap(), []);
    phone.exchange(&to, &mut |_| {}).unwrap();
    assert!(matches!(open.event(), DirectEvent::Exchanged { peer, .. } if peer == phone.id()));
    assert_eq!((computer.memory.count(), &computer.known.visits.lock().unwrap()[..]), (3, &[phone.id()][..]));
    let from = phone.id();
    let heard =
        [format!("{from} puts {Q1}: Qui vérifie ?"), format!("{from} puts {Q1}: Qui vérifie ?"), format!("{from} is done with {Q1}")];
    assert_eq!(*computer.played().heard.lock().unwrap(), heard);
    assert!(open.events.try_recv().is_err());
}

#[test]
fn questions_are_waited_for_side_by_side() {
    let (phone, computer) = phone_and_computer();
    let open = computer.listen(LIMITS);
    let to = computer.at(open.port());
    let mut others: Vec<(Asking, String)> = (0..3)
        .map(|n| {
            let mut other = phone.asks(&to, &Arc::default()).unwrap().unwrap();
            other.put(question(&named(n))).unwrap();
            (other, named(n))
        })
        .collect();
    let (mut last, id) = others.pop().unwrap();
    thread::scope(|s| {
        let waiting: Vec<_> = others.iter_mut().map(|(other, id)| s.spawn(move || other.wait(id).unwrap().text)).collect();
        computer.played().give(&id, "Inès");
        assert_eq!(last.wait(&id).unwrap().text, "Inès");
        assert!(waiting.iter().all(|w| !w.is_finished()));
        // And an exchange goes on meanwhile.
        phone.exchange(&to, &mut |_| {}).unwrap();
        computer.played().give(Q0, "Karim");
        computer.played().give(Q1, "Sophie");
        assert_eq!(waiting.into_iter().map(|w| w.join().unwrap()).collect::<Vec<_>>(), ["Karim", "Sophie"]);
    });
}

#[test]
fn a_question_waited_for_is_cut_at_once_and_taken_up_again() {
    let (phone, computer) = phone_and_computer();
    let open = computer.listen(LIMITS);
    let (to, cut) = (computer.at(open.port()), Arc::new(AtomicBool::new(false)));
    let mut other = phone.asks(&to, &cut).unwrap().unwrap();
    other.put(question(Q1)).unwrap();
    let started = Instant::now();
    thread::scope(|s| {
        let waiting = s.spawn(move || other.wait(Q1).map(drop).unwrap_err());
        thread::sleep(Duration::from_millis(20));
        assert!(!waiting.is_finished());
        cut.store(true, Ordering::SeqCst);
        waiting.join().unwrap();
    });
    assert!(started.elapsed() < Duration::from_secs(5), "{:?}", started.elapsed());
    // Nobody asks anything more under the same flag.
    assert!(phone.asks(&to, &cut).is_err());
    computer.played().give(Q1, "Thomas");
    let mut other = phone.asks(&to, &Arc::default()).unwrap().unwrap();
    assert_eq!(other.wait(Q1).unwrap().text, "Thomas");
    drop(other);
    // That it left in the middle is no failure.
    phone.exchange(&to, &mut |_| {}).unwrap();
    assert!(matches!(open.event(), DirectEvent::Exchanged { .. }));
}

#[test]
fn what_a_computer_listens_to_is_followed() {
    let (phone, computer) = phone_and_computer();
    let open = computer.listen(LIMITS);
    let (to, cut) = (computer.at(open.port()), Arc::new(AtomicBool::new(false)));
    let mut other = phone.follows(&to, &cut).unwrap().unwrap();
    // At once the first time, even when there is nothing to say.
    assert!(other.next(Vec::new()).unwrap() == Listening::default());
    let meeting = Listened { uid: Q0.into(), title: "Point client Hublot".into(), seconds: 3, ..Listened::default() };
    let on = Listening { meeting: Some(meeting), gone: vec![Q1.into()] };
    thread::scope(|s| {
        let waiting = s.spawn(|| other.next(vec![Q1.into(), "../12".into()]).unwrap());
        thread::sleep(Duration::from_millis(20));
        assert!(!waiting.is_finished());
        computer.played().listens_to(on.clone());
        assert!(waiting.join().unwrap() == on);
    });
    // An app that leaves the screen waits for nothing.
    thread::scope(|s| {
        let waiting = s.spawn(|| other.next(Vec::new()).map(drop).unwrap_err());
        thread::sleep(Duration::from_millis(20));
        assert!(!waiting.is_finished());
        cut.store(true, Ordering::SeqCst);
        waiting.join().unwrap();
    });
    let asks = |after: &[&str]| format!("{} follows it, and asks after {after:?}", phone.id()).replace('[', "{").replace(']', "}");
    assert_eq!(*computer.played().heard.lock().unwrap(), [asks(&[]), asks(&[Q1]), asks(&[])]);
    // Neither read the other.
    assert_eq!(*computer.known.visits.lock().unwrap(), []);
    phone.exchange(&to, &mut |_| {}).unwrap();
    assert!(matches!(open.event(), DirectEvent::Exchanged { .. }));
}

/// Its version answers questions, and is older than what a phone may follow.
#[test]
fn a_computer_that_does_not_say_what_it_listens_to_is_left_in_peace() {
    let (phone, computer) = linked();
    let socket = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = socket.local_addr().unwrap().port();
    let config = tls::server_config(&computer.identity).unwrap();
    let served = thread::spawn(move || {
        let (mut link, _) = tls::accept(socket.accept().unwrap().0, &config, LONG, Instant::now() + LONG).unwrap();
        assert!(matches!(receive(&mut link), Ok(Frame::Message(Message::Hello { .. }))));
        frame::send(&mut link, &Message::Hello { format: FORMAT, read: None, knows: vec!["question".into()] }).unwrap();
        matches!(receive(&mut link), Ok(Frame::Message(Message::Bye)))
    });
    assert!(phone.follows(&computer.at(port), &Arc::default()).unwrap().is_none());
    assert!(served.join().unwrap());
}

#[test]
fn a_device_that_answers_no_question_is_asked_none() {
    let (a, b) = linked();
    let open = b.listen(LIMITS);
    assert!(a.asks(&b.at(open.port()), &Arc::default()).unwrap().is_none());
    assert!(a.follows(&b.at(open.port()), &Arc::default()).unwrap().is_none());
    // Nor is one that does not know this one.
    let (stranger, computer) = (Device::new(), Device::with(Some(Played::default())));
    let open = computer.listen(LIMITS);
    let refused = stranger.asks(&computer.at(open.port()), &Arc::default()).map(drop);
    assert_eq!(why(refused), Some(DirectError::NotInGroup));
    assert!(computer.played().heard.lock().unwrap().is_empty());
}

#[test]
fn only_so_many_connections_are_served() {
    let (a, b) = linked();
    let open = a.listen(LIMITS);
    let connect = || TcpStream::connect(("127.0.0.1", open.port())).unwrap();
    let held: Vec<TcpStream> = (0..16).map(|_| connect()).collect();
    assert!(is_closed(&mut connect()));
    for mut stream in held {
        stream.set_nonblocking(true).unwrap();
        assert_eq!(stream.read(&mut [0; 1]).unwrap_err().kind(), std::io::ErrorKind::WouldBlock);
    }
    // Their places are free again, in a moment.
    let started = Instant::now();
    while let Err(e) = b.exchange(&a.at(open.port()), &mut |_| {}) {
        assert!(started.elapsed() < LONG, "{e:#}");
    }
}

#[test]
fn a_device_that_only_speaks_a_later_version_says_so() {
    let (a, b) = linked();
    let socket = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = socket.local_addr().unwrap().port();
    let mut later = Arc::unwrap_or_clone(tls::server_config(&b.identity).unwrap());
    later.alpn_protocols = vec![b"khairan-sync/2".to_vec()];
    let served = thread::spawn(move || tls::accept(socket.accept().unwrap().0, &Arc::new(later), LONG, Instant::now() + LONG).is_err());
    let e = a.exchange(&b.at(port), &mut |_| {}).unwrap_err();
    assert_eq!(DirectError::find(&e), Some(DirectError::Version { newer: true }), "{e:#}");
    assert!(served.join().unwrap());
}

#[test]
fn a_newcomer_joins_with_the_code_and_exchanges_at_once() {
    let (host, newcomer) = (Device::new(), Device::new());
    let open = host.listen(LIMITS);
    host.notes(0, 3);
    newcomer.notes(10, 12);
    let addresses = vec![Address { kind: AddressKind::Name, value: "Hublot.local".into() }, loopback()];
    let me = Newcomer { name: " PC\nde  Camille".into(), kind: "computer".into(), port: Some(4_321), addresses, ..phone() };
    let joined = join_within(LIMITS, &newcomer.identity, &open.code(), &me).unwrap();
    assert_eq!((&joined.group, &joined.host, joined.via), (&host.known.group, &host.at(open.port()), Via::Wifi));
    // Its key is the one it proved.
    let proved = Newcomer { key: newcomer.identity.public_key(), name: "PC de Camille".into(), ..me };
    assert_eq!(*host.known.welcomed.lock().unwrap(), [proved]);
    assert!(matches!(open.event(), DirectEvent::Joined { peer } if peer == newcomer.id()));

    newcomer.exchange(&joined.host, &mut |_| {}).unwrap();
    assert!(matches!(open.event(), DirectEvent::Exchanged { .. }));
    assert_eq!((host.memory.count(), newcomer.memory.count()), (5, 5));
}

#[test]
fn a_name_too_long_for_the_group_is_cut() {
    let (host, newcomer) = (Device::new(), Device::new());
    let me = Newcomer { name: "é".repeat(5_000), ..phone() };
    join_within(LIMITS, &newcomer.identity, &host.listen(LIMITS).code(), &me).unwrap();
    assert_eq!(host.known.welcomed.lock().unwrap()[0].name, format!("{}…", "é".repeat(59)));
}

#[test]
fn a_code_is_good_once_for_a_time_and_until_the_next_one() {
    let (host, first, second) = (Device::new(), Device::new(), Device::new());
    let open = host.listen(LIMITS);
    let used = open.code();
    first.join(&used).unwrap();
    assert_eq!(why(second.join(&used)), Some(DirectError::CodeGone));

    let replaced = open.code();
    let cancelled = open.code();
    assert_eq!(why(second.join(&replaced)), Some(DirectError::CodeGone));
    open.on_show.cancel();
    assert_eq!(why(second.join(&cancelled)), Some(DirectError::CodeGone));
    // A device of the group may have lost it: it can come back.
    first.join(&open.code()).unwrap();
    assert_eq!(why(host.join(&open.code())), Some(DirectError::CodeOwn));

    let late = open.code();
    open.on_show.put(Some(Offer::new(late.secret(), Duration::ZERO).unwrap()));
    assert_eq!(why(second.join(&late)), Some(DirectError::CodeGone));
    assert!(matches!(open.event(), DirectEvent::Joined { .. }) && matches!(open.event(), DirectEvent::Joined { .. }));
    assert!(matches!(open.event(), DirectEvent::CodeGone));
    assert_eq!(host.known.welcomed.lock().unwrap().len(), 2);
}

#[test]
fn a_code_without_an_address_leads_to_no_connection() {
    let (host, newcomer) = (Device::new(), Device::new());
    let open = host.listen(LIMITS);
    let secret = new_secret().unwrap();
    open.on_show.show(&secret).unwrap();
    let nowhere = Code::new(open.port(), &[], &host.identity.public_key(), secret);
    assert_eq!((nowhere.secret(), nowhere.host()), (&secret, &hash_of(&host.identity.public_key())));
    assert_eq!(why(newcomer.join(&nowhere)), Some(DirectError::NoAddress));
    // The same secret, by a way that leads here.
    let code = Code::new(open.port(), &[loopback()], &host.identity.public_key(), secret);
    newcomer.join(&code).unwrap();
}

#[test]
fn the_fifth_wrong_secret_ends_the_code() {
    let (host, stranger) = (Device::new(), Device::new());
    let open = host.listen(LIMITS);
    for tries in [4, 5] {
        let right = open.code();
        let wrong = Code::new(right.port(), right.addresses(), &host.identity.public_key(), [0; 16]);
        for _ in 0..tries {
            assert_eq!(why(stranger.join(&wrong)), Some(DirectError::CodeGone));
        }
        assert_eq!(stranger.join(&right).is_ok(), tries < 5);
    }
    assert!(matches!(open.event(), DirectEvent::Joined { .. }));
    assert!(matches!(open.event(), DirectEvent::CodeGone));
    assert!(open.events.try_recv().is_err());
}

#[test]
fn a_newcomer_tries_once_by_connection() {
    let (host, stranger) = (Device::new(), Device::new());
    let open = host.listen(LIMITS);
    let code = open.code();
    let pair = |secret, format| {
        let Newcomer { name, kind, port, addresses, .. } = phone();
        Message::Pair(Pair { format, secret, name, kind, port, addresses })
    };
    let mut link = stranger.call(&host.at(open.port()));
    frame::send(&mut link, &pair([0; 16], FORMAT)).unwrap();
    assert_eq!(why(receive(&mut link)), Some(DirectError::CodeGone));
    let _ = frame::send(&mut link, &pair(*code.secret(), FORMAT));
    assert!(frame::read(&mut link, MAX_FRAME).unwrap().is_none());
    // A device of another version does not use the code up.
    let mut link = stranger.call(&host.at(open.port()));
    frame::send(&mut link, &pair(*code.secret(), FORMAT + 1)).unwrap();
    assert_eq!(why(receive(&mut link)), Some(DirectError::Version { newer: false }));
    assert!(host.known.welcomed.lock().unwrap().is_empty());
    stranger.join(&code).unwrap();
}

#[test]
fn what_the_user_is_told_is_a_sentence_in_both_languages() {
    let version = |newer| DirectError::Version { newer };
    for why in [
        DirectError::CodeUnreadable,
        DirectError::CodeOwn,
        DirectError::CodeGone,
        DirectError::NoAddress,
        DirectError::Unreachable,
        DirectError::NotInGroup,
        DirectError::Removed,
        version(true),
        version(false),
        DirectError::Busy,
        DirectError::OtherFailed,
    ] {
        let french = why.to_string();
        let english = localize("en", &french);
        assert_ne!(french, english);
        for said in [&french, &english] {
            assert!(said.starts_with(char::is_uppercase) && said.ends_with('.'), "{said}");
        }
    }
    // Behind what was tried too.
    let e = anyhow::Error::from(version(true)).context("adresses essayées en vain (Wifi: l'autre appareil n'a prouvé aucune clé)");
    let said =
        "addresses tried in vain (Wifi: the other device proved no key): The other device has a newer version of Khairan. Update this one.";
    assert_eq!(localize("en", &format!("{e:#}")), said);
}

#[test]
fn a_newcomer_that_cannot_be_written_down_is_told() {
    let (mut host, newcomer) = (Device::new(), Device::new());
    Arc::get_mut(&mut host.known).unwrap().full = true;
    let open = host.listen(LIMITS);
    assert_eq!(why(newcomer.join(&open.code())), Some(DirectError::OtherFailed));
    assert!(matches!(open.event(), DirectEvent::Failed { peer, error } if peer == newcomer.id() && error.to_string().contains("full")));
    assert!(matches!(open.event(), DirectEvent::CodeGone));
}
