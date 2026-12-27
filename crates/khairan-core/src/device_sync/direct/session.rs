//! One conversation on an open connection: an exchange, where each of the two devices reads the other in its turn, or what a
//! phone asks a computer: questions for its AI, or what it listens to.

use super::frame::{self, Frame, MAX_FRAME, Message, Refused};
use super::{DirectError, Peers};
use crate::device_sync::exchange::{ANSWER_BYTES, Engine, PAGE_OBJECTS, Progress, Remote, Shut, Source, pull};
use crate::device_sync::listening::{self, Told};
use crate::device_sync::questions::{self, Answers};
use crate::device_sync::stamp::DeviceId;
use crate::device_sync::state::Kind;
use crate::device_sync::wire::{Object, Page, Place, Want};
use crate::inbound::device_sync as checked;
use anyhow::{Context, Error, Result, anyhow, bail, ensure};
use std::collections::BTreeSet;
use std::io::{Read, Write};
use std::sync::{Condvar, Mutex};
use std::time::Duration;

/// Version of the messages. Raised only when an earlier version of Khairan could not follow: what it
/// does not know of the objects themselves, it leaves aside.
pub(super) const FORMAT: u32 = 1;

/// About the size of a question about values: a meeting can have thousands of paths, and `pull` asks
/// again for what is left.
const QUESTION_BYTES: usize = 256 << 10;

impl From<Refused> for DirectError {
    fn from(why: Refused) -> DirectError {
        match why {
            Refused::Unknown => DirectError::NotInGroup,
            Refused::Removed { .. } => DirectError::Removed,
            Refused::Code => DirectError::CodeGone,
            Refused::Format { format } => DirectError::Version { newer: format > FORMAT },
            Refused::Busy => DirectError::Busy,
            Refused::Failed => DirectError::OtherFailed,
        }
    }
}

/// Refuses the other device when its messages are of another `format`.
pub(super) fn check_format(link: &mut impl Write, format: u32) -> Result<()> {
    if format == FORMAT {
        return Ok(());
    }
    let _ = frame::send(link, &Message::Refused(Refused::Format { format: FORMAT }));
    Err(DirectError::Version { newer: format > FORMAT }.into())
}

/// What the other device says next.
pub(super) fn receive(link: &mut impl Read) -> Result<Frame> {
    heard(frame::read(link, MAX_FRAME)?)
}

fn heard(said: Option<Frame>) -> Result<Frame> {
    match said {
        Some(Frame::Message(Message::Refused(why))) => Err(DirectError::from(why).into()),
        Some(said) => Ok(said),
        None => bail!("l'autre appareil a fermé la connexion"),
    }
}

/// The other device `said` something that does not answer `question`.
pub(super) fn no_answer(question: &str, said: &Frame) -> Error {
    anyhow!("réponse inattendue à `{question}` : `{said:?}`")
}

/// What another device opened a connection for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Talk {
    /// The two have read each other.
    Exchange,
    /// It put questions to this one, or followed what it listens to.
    Questions,
}

/// Two devices of the group on one connection, seen from one of them.
pub(super) struct Session<'a, L> {
    pub link: &'a mut L,
    pub me: DeviceId,
    pub peer: DeviceId,
    pub engine: &'a dyn Engine,
    /// Whether the connection stays on a local network.
    pub is_near: bool,
    /// How long a reading of the other device under way on another connection is waited for.
    pub patience: Duration,
}

impl<L: Read + Write> Session<'_, L> {
    /// The whole exchange, on a connection this device opened.
    pub(super) fn run_client(&mut self, progress: &mut dyn FnMut(Progress)) -> Result<()> {
        let done = self.read_then_answer(progress);
        self.end(done)
    }

    /// The whole conversation, on a connection the other device opened: its hello said its `format`, and how
    /// far it `read` this one. What it says next tells what it came for.
    pub(super) fn run_server(&mut self, format: u32, read: Option<&Place>, peers: &dyn Peers) -> Result<Talk> {
        let answers = peers.answers();
        let done = match (self.greeted(format, read, answers.is_some()), answers) {
            (
                Ok(Frame::Message(first @ (Message::Question(_) | Message::Wait { .. } | Message::Over { .. } | Message::Follow { .. }))),
                Some(answers),
            ) => {
                // A phone cuts it as soon as its user leaves the app: what is asked goes on, and it comes back for the answer.
                if let Err(e) = self.answer_questions(first, answers) {
                    tracing::debug!("device sync: what {} asked did not go to its end: {e:#}", self.peer);
                }
                return Ok(Talk::Questions);
            }
            (Ok(first), _) => {
                peers.visited(self.peer);
                self.answer_then_read(first)
            }
            (Err(e), _) => Err(e),
        };
        self.end(done).map(|()| Talk::Exchange)
    }

    /// Says hello to the other device, on a connection this one opened, and hears it. What it knows besides what every
    /// version does.
    pub(super) fn greet(&mut self) -> Result<Vec<String>> {
        self.hello(Vec::new())?;
        let said = frame::read(self.link, MAX_FRAME)?;
        if let Some(Frame::Message(Message::Refused(Refused::Removed { last }))) = &said
            && (last.k, &last.u) == (Kind::Device, &self.me.to_string())
        {
            // Kept unless this device was linked again since, which the other has not heard of yet.
            self.engine.apply(std::slice::from_ref(last))?;
        }
        let (format, read, knows) = match heard(said)? {
            Frame::Message(Message::Hello { format, read, knows }) => (format, read, knows),
            other => return Err(no_answer("hello", &other)),
        };
        check_format(self.link, format)?;
        self.engine.met(self.peer, read.as_ref())?;
        Ok(knows)
    }

    /// Answers the hello of the other device, and hears what it says first.
    fn greeted(&mut self, format: u32, read: Option<&Place>, answers: bool) -> Result<Frame> {
        check_format(self.link, format)?;
        self.engine.met(self.peer, read)?;
        self.hello(if answers { vec![questions::KNOWN.into(), listening::KNOWN.into()] } else { Vec::new() })?;
        self.asked()
    }

    /// What the other device asks next. One that was taken out of the group is answered nothing more: whoever holds it could
    /// keep the connection it had.
    fn asked(&mut self) -> Result<Frame> {
        let asked = receive(self.link)?;
        ensure!(self.engine.is_with(self.peer)?, "l'autre appareil n'est plus dans le groupe");
        Ok(asked)
    }

    /// Both readings, the one of this device first. How that one went is inside, as from [`Session::read`].
    fn read_then_answer(&mut self, progress: &mut dyn FnMut(Progress)) -> Result<Result<()>> {
        self.greet()?;
        let reading = self.read(progress)?;
        frame::send(self.link, &Message::Turn)?;
        let first = self.asked()?;
        self.answer_until(first, |m| matches!(m, Message::Bye))?;
        Ok(reading)
    }

    /// Both readings, the one of the other device first: it said `first`.
    fn answer_then_read(&mut self, first: Frame) -> Result<Result<()>> {
        self.answer_until(first, |m| matches!(m, Message::Turn))?;
        let reading = self.read(&mut |_| {})?;
        // What it has was not read: it is to come again.
        let busy = reading.as_ref().is_err_and(|e| DirectError::find(e) == Some(DirectError::Busy));
        frame::send(self.link, &if busy { Message::Refused(Refused::Busy) } else { Message::Bye })?;
        Ok(reading)
    }

    fn hello(&mut self, knows: Vec<String>) -> Result<()> {
        let read = self.engine.read_so_far(Source::Direct(self.peer))?;
        frame::send(self.link, &Message::Hello { format: FORMAT, read, knows })
    }

    /// Tells the other device when this one gives up: it would take it for a network that fails. Not when this one closes:
    /// nothing failed, and the other one would show that it did for as long as this one is away.
    fn end(&mut self, done: Result<Result<()>>) -> Result<()> {
        done.unwrap_or_else(|e| {
            if DirectError::find(&e).is_none() && !e.is::<Shut>() {
                // In vain when the connection is what failed.
                let _ = frame::send(self.link, &Message::Refused(Refused::Failed));
            }
            Err(e)
        })
    }

    /// Reads the other device, once this one is not at it any more on another connection. Fails when
    /// nothing more can be said on this one. Whatever else went wrong, as something that cannot be saved
    /// here, is inside: it does not keep the other device from reading this one.
    fn read(&mut self, progress: &mut dyn FnMut(Progress)) -> Result<Result<()>> {
        let Some(_reading) = Reading::start(self.me, self.peer, self.patience) else { return Ok(Err(DirectError::Busy.into())) };
        let mut other = Asking { link: self.link, is_near: self.is_near, lost: false };
        let reading = pull(self.engine, Source::Direct(self.peer), &mut other, progress);
        // Once this one closes, it does not say either that all went well.
        let is_over = other.lost || reading.as_ref().is_err_and(|e| e.is::<Shut>());
        if is_over { reading.map(Ok) } else { Ok(reading) }
    }

    /// Answers what the other device asks besides an exchange, the `first` thing said already, until it leaves.
    fn answer_questions(&mut self, first: Message, answers: &dyn Answers) -> Result<()> {
        let (mut said, mut told) = (Frame::Message(first), Told::default());
        loop {
            let answer = match said {
                Frame::Message(Message::Question(question)) => {
                    let question = checked::questions::question(*question).context("une question n'a pas de nom valide")?;
                    Some(Message::Answer(answers.asked(self.peer, question)))
                }
                Frame::Message(Message::Wait { id }) => Some(Message::Answer(answers.wait(self.peer, &id))),
                Frame::Message(Message::Over { id }) => {
                    answers.over(self.peer, &id);
                    None
                }
                Frame::Message(Message::Follow { about }) => {
                    let about = checked::listening::about(about);
                    Some(Message::Listening(answers.listening(self.peer, &about, &mut told)?))
                }
                Frame::Message(Message::Bye) => return Ok(()),
                other => bail!("message inattendu : `{other:?}`"),
            };
            if let Some(answer) = answer {
                frame::send(self.link, &answer)?;
            }
            said = self.asked()?;
        }
    }

    /// Answers the other device, that said `first`, until it says `last`.
    fn answer_until(&mut self, first: Frame, last: fn(&Message) -> bool) -> Result<()> {
        let mut said = first;
        loop {
            match said {
                Frame::Message(Message::Changes { since }) => {
                    let page = pack_page(self.engine, self.peer, since.as_ref(), MAX_FRAME)?;
                    frame::send_packed(self.link, &page)?;
                }
                Frame::Message(Message::Values { wants }) => {
                    let objects = Message::Objects(self.engine.values(&wants, ANSWER_BYTES)?);
                    let objects = frame::pack(&objects, MAX_FRAME)?.context("un objet est trop volumineux pour être envoyé")?;
                    frame::send_packed(self.link, &objects)?;
                }
                Frame::Message(Message::File { sha256 }) => {
                    // The engine may look for a file of this name.
                    if sha256.len() != 64 || !sha256.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
                        bail!("pièce jointe demandée autrement que par son SHA-256");
                    }
                    // No attachment is as large as a frame: one that is would end every exchange here.
                    match self.engine.file(&sha256)?.filter(|content| content.len() <= MAX_FRAME) {
                        Some(content) => frame::send_content(self.link, &content)?,
                        None => frame::send(self.link, &Message::NoFile)?,
                    }
                }
                Frame::Message(said) if last(&said) => return Ok(()),
                other => bail!("message inattendu : `{other:?}`"),
            }
            said = self.asked()?;
        }
    }
}

/// The page of changes after `since` for `peer`, as a frame: with fewer objects when all of them do not fit.
fn pack_page(engine: &dyn Engine, peer: DeviceId, since: Option<&Place>, max: usize) -> Result<Vec<u8>> {
    let mut limit = PAGE_OBJECTS;
    loop {
        if let Some(frame) = frame::pack(&Message::Page(engine.changes(peer, since, limit)?), max)? {
            return Ok(frame);
        }
        limit /= 2;
        if limit == 0 {
            bail!("un objet est trop volumineux pour être envoyé");
        }
    }
}

/// The other device, asked over a connection.
struct Asking<'a, L> {
    link: &'a mut L,
    is_near: bool,
    /// A question got no answer, or something that does not answer it: nothing more can be said.
    lost: bool,
}

impl<L: Read + Write> Asking<'_, L> {
    fn ask<T>(&mut self, question: &Message, answer: impl FnOnce(Frame) -> Result<T>) -> Result<T> {
        let answered = frame::send(self.link, question).and_then(|()| receive(self.link)).and_then(answer);
        self.lost |= answered.is_err();
        answered
    }
}

impl<L: Read + Write> Remote for Asking<'_, L> {
    fn changes(&mut self, since: Option<&Place>) -> Result<Page> {
        self.ask(&Message::Changes { since: since.cloned() }, |said| match said {
            Frame::Message(Message::Page(page)) => Ok(page),
            other => Err(no_answer("changes", &other)),
        })
    }

    fn values(&mut self, wants: &[Want]) -> Result<Vec<Object>> {
        self.ask(&Message::Values { wants: first_ones(wants).to_vec() }, |said| match said {
            Frame::Message(Message::Objects(objects)) => Ok(objects),
            other => Err(no_answer("values", &other)),
        })
    }

    fn is_near(&self) -> bool {
        self.is_near
    }

    fn file(&mut self, sha256: &str) -> Result<Option<Vec<u8>>> {
        self.ask(&Message::File { sha256: sha256.into() }, |said| match said {
            Frame::Content(content) => Ok(Some(content)),
            Frame::Message(Message::NoFile) => Ok(None),
            other => Err(no_answer("file", &other)),
        })
    }
}

/// The first of `wants` that make about [`QUESTION_BYTES`]: one at least.
fn first_ones(wants: &[Want]) -> &[Want] {
    let mut bytes = 0;
    let fit = wants.iter().take_while(|w| {
        // 40: the names of the fields.
        bytes += 40 + w.u.len() + w.p.iter().map(|p| p.len() + 3).sum::<usize>();
        bytes <= QUESTION_BYTES
    });
    let n = fit.count().max(1);
    wants.get(..n).unwrap_or(wants)
}

/// `reader`, a device of this process, is reading `peer`. One reading at a time: two at once would ask
/// for the same things. The next one only asks for what came since.
struct Reading {
    reader: DeviceId,
    peer: DeviceId,
}

/// Who reads whom at the moment.
static READINGS: Mutex<BTreeSet<(DeviceId, DeviceId)>> = Mutex::new(BTreeSet::new());
/// One of them is over.
static READ: Condvar = Condvar::new();

impl Reading {
    /// `None` when `reader` is reading `peer`, and still is after `patience`.
    fn start(reader: DeviceId, peer: DeviceId, patience: Duration) -> Option<Reading> {
        let readings = READINGS.lock().unwrap_or_else(|e| e.into_inner());
        let at_it = |readings: &mut BTreeSet<_>| readings.contains(&(reader, peer));
        let (mut readings, _) = READ.wait_timeout_while(readings, patience, at_it).unwrap_or_else(|e| e.into_inner());
        // Not `then_some`: a second one, dropped at once, would end the first.
        readings.insert((reader, peer)).then(|| Reading { reader, peer })
    }
}

impl Drop for Reading {
    fn drop(&mut self) {
        READINGS.lock().unwrap_or_else(|e| e.into_inner()).remove(&(self.reader, self.peer));
        READ.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{LONG, Nobody, sockets};
    use super::*;
    use crate::device_sync::memory::Memory;
    use crate::device_sync::state::Kind;
    use serde_json::json;
    use std::net::TcpStream;

    fn session<'a>(link: &'a mut TcpStream, engine: &'a Memory, peer: &Memory) -> Session<'a, TcpStream> {
        Session { link, me: engine.id(), peer: peer.id(), engine, is_near: true, patience: LONG }
    }

    /// One exchange between `a`, which opened the connection, and `b`.
    fn exchange(a: &Memory, b: &Memory) -> (Result<()>, Result<()>) {
        exchange_within(LONG, a, b)
    }

    fn exchange_within(patience: Duration, a: &Memory, b: &Memory) -> (Result<()>, Result<()>) {
        let (mut near, mut far) = sockets();
        std::thread::scope(|s| {
            let second = s.spawn(move || {
                let Frame::Message(Message::Hello { format, read, .. }) = receive(&mut far)? else { panic!("no hello") };
                Session { patience, ..session(&mut far, b, a) }.run_server(format, read.as_ref(), &Nobody).map(drop)
            });
            let first = Session { patience, ..session(&mut near, a, b) }.run_client(&mut |_| {});
            drop(near);
            (first, second.join().unwrap())
        })
    }

    fn hello(format: u32) -> Message {
        Message::Hello { format, read: None, knows: vec![] }
    }

    /// Whoever reads.
    fn reader() -> DeviceId {
        Memory::new(0xf1).id()
    }

    fn notes(of: &Memory, from: usize, to: usize) {
        for i in from..to {
            of.write(Kind::Note, &format!("n{i}"), "title", json!(format!("Note {i}")));
        }
    }

    #[test]
    fn a_reading_under_way_on_another_connection_is_waited_for() {
        for opened_by_reader in [true, false] {
            let (a, b) = (Memory::new(0xa1), Memory::new(0xb1));
            notes(&a, 0, 3);
            notes(&b, 3, 5);
            let reading = Reading::start(a.id(), b.id(), LONG).unwrap();
            let (first, second) = std::thread::scope(|s| {
                let at_it = s.spawn(|| if opened_by_reader { exchange(&a, &b) } else { exchange(&b, &a) });
                std::thread::sleep(Duration::from_millis(50));
                assert!(!at_it.is_finished());
                // What comes meanwhile is read too, whatever the other connection had read.
                notes(&b, 5, 6);
                drop(reading);
                at_it.join().unwrap()
            });
            first.unwrap();
            second.unwrap();
            assert_eq!(a.count(), 6);
        }
    }

    #[test]
    fn a_reading_that_lasts_is_not_waited_for_for_ever() {
        let (a, b) = (Memory::new(0xa2), Memory::new(0xb2));
        notes(&a, 0, 3);
        notes(&b, 3, 5);
        let reading = Reading::start(a.id(), b.id(), LONG).unwrap();
        assert!(Reading::start(a.id(), b.id(), Duration::ZERO).is_none());
        let busy = |done: Result<()>| DirectError::find(&done.unwrap_err()) == Some(DirectError::Busy);
        // `a` cannot read `b`, which reads it all the same.
        let (first, second) = exchange_within(Duration::ZERO, &a, &b);
        assert!(busy(first));
        second.unwrap();
        assert_eq!((a.count(), b.count()), (3, 5));
        // `b` is told that what it has is not read.
        let (first, second) = exchange_within(Duration::ZERO, &b, &a);
        assert!(busy(first) && busy(second));
        drop(reading);
        let (first, second) = exchange_within(Duration::ZERO, &b, &a);
        first.unwrap();
        second.unwrap();
        assert_eq!((a.count(), b.count()), (5, 5));
    }

    /// Answers as `b` does, whose attachments are damaged. Returns what it is told next.
    fn answer_damaged(link: &mut TcpStream, b: &Memory) -> Message {
        loop {
            match receive(link).unwrap() {
                Frame::Message(Message::Changes { since }) => {
                    frame::send_packed(link, &pack_page(b, reader(), since.as_ref(), MAX_FRAME).unwrap()).unwrap();
                }
                Frame::Message(Message::Values { wants }) => {
                    frame::send(link, &Message::Objects(b.values(&wants, ANSWER_BYTES).unwrap())).unwrap();
                }
                Frame::Message(Message::File { .. }) => frame::send_content(link, b"damaged").unwrap(),
                Frame::Message(said) => return said,
                said @ Frame::Content(_) => panic!("{said:?}"),
            }
        }
    }

    #[test]
    fn what_fails_here_alone_does_not_keep_the_other_device_from_reading() {
        for opened_here in [true, false] {
            let (a, b) = (Memory::new(0xa5), Memory::new(0xb5));
            notes(&a, 0, 3);
            b.attach("n3", "files/x", b"a drawing");
            let (mut near, mut far) = sockets();
            let done = std::thread::scope(|s| {
                let here = s.spawn(|| {
                    let mut here = session(&mut near, &a, &b);
                    if opened_here { here.run_client(&mut |_| {}) } else { here.run_server(FORMAT, None, &Nobody).map(drop) }
                });
                assert!(matches!(receive(&mut far), Ok(Frame::Message(Message::Hello { .. }))));
                if opened_here {
                    frame::send(&mut far, &hello(FORMAT)).unwrap();
                    assert!(matches!(answer_damaged(&mut far, &b), Message::Turn));
                }
                session(&mut far, &b, &a).read(&mut |_| {}).unwrap().unwrap();
                if opened_here {
                    frame::send(&mut far, &Message::Bye).unwrap();
                } else {
                    frame::send(&mut far, &Message::Turn).unwrap();
                    assert!(matches!(answer_damaged(&mut far, &b), Message::Bye));
                }
                here.join().unwrap()
            });
            assert_eq!((a.count(), b.count()), (4, 4));
            // Told here once it is over, and not to the other device.
            let e = done.unwrap_err();
            assert!(DirectError::find(&e).is_none() && !e.is::<std::io::Error>(), "{e:#}");
            drop(near);
            assert!(frame::read(&mut far, MAX_FRAME).unwrap().is_none());
        }
    }

    /// Khairan quits, or the user of a phone leaves its app.
    #[test]
    fn a_device_that_closes_in_the_middle_of_an_exchange_has_not_failed() {
        for first_closes in [true, false] {
            let goes_well = |calls: usize| {
                let (a, b) = (Memory::new(0xa6), Memory::new(0xb6));
                notes(&a, 0, 2);
                notes(&b, 2, 4);
                let closes = if first_closes { &a } else { &b };
                closes.shut_after(calls);
                let (first, second) = exchange(&a, &b);
                let (here, there) = if first_closes { (first, second) } else { (second, first) };
                assert!(here.is_ok() || here.is_err_and(|e| e.is::<Shut>()));
                // Nor is it said to have all, when it has not.
                assert!(there.is_err() || closes.count() == 4, "{calls}");
                assert_eq!(there.as_ref().err().and_then(DirectError::find), None, "{calls}");
                there.is_ok()
            };
            assert!((0..100).find(|&calls| goes_well(calls)).is_some_and(|calls| calls > 5));
        }
    }

    #[test]
    fn a_page_that_does_not_fit_holds_fewer_objects() {
        let a = Memory::new(0xa2);
        notes(&a, 0, 600);
        let read = |frame: Vec<u8>| match frame::read(&mut &frame[..], MAX_FRAME) {
            Ok(Some(Frame::Message(Message::Page(p)))) => p,
            other => panic!("{other:?}"),
        };
        let whole = read(pack_page(&a, reader(), None, MAX_FRAME).unwrap());
        assert_eq!((whole.objects.len(), whole.left), (500, 100));
        let size = serde_json::to_vec(&whole).unwrap().len();
        let part = read(pack_page(&a, reader(), None, size / 3).unwrap());
        assert_eq!((part.objects.len(), part.left), (125, 475));
        // The next one starts where this one ends.
        let since = Place { epoch: part.epoch, next: part.next };
        assert_eq!(read(pack_page(&a, reader(), Some(&since), size / 3).unwrap()).objects[0], whole.objects[125]);
        assert!(pack_page(&a, reader(), None, 50).unwrap_err().to_string().contains("trop volumineux"));
    }

    #[test]
    fn a_question_is_cut_but_never_empty() {
        let want =
            |paths: usize| Want { k: Kind::Meeting, u: "m1".into(), all: true, p: (0..paths).map(|i| format!("fixes/{i:05}")).collect() };
        let few = vec![want(10); 30];
        assert_eq!(first_ones(&few).len(), 30);
        let many = vec![want(5_000); 30];
        let asked = first_ones(&many);
        assert_eq!(asked.len(), 3);
        assert!(serde_json::to_vec(asked).unwrap().len() <= QUESTION_BYTES);
        assert_eq!(first_ones(&[want(50_000), want(1)]).len(), 1);
        assert!(first_ones(&[]).is_empty());
    }

    #[test]
    fn versions_whose_messages_differ_say_so_on_both_sides() {
        let (a, b) = (Memory::new(0xa3), Memory::new(0xb3));
        let version = |e: Error| DirectError::find(&e);
        for (theirs, newer) in [(FORMAT + 1, true), (FORMAT - 1, false)] {
            // Said by the one that opened the connection, then by the other.
            let (mut near, mut far) = sockets();
            let refused = session(&mut far, &b, &a).run_server(theirs, None, &Nobody).unwrap_err();
            assert_eq!(version(refused), Some(DirectError::Version { newer }));
            drop(far);
            // This one is told the format of the other: its own.
            assert_eq!(version(receive(&mut near).unwrap_err()), Some(DirectError::Version { newer: false }));

            let (mut near, mut far) = sockets();
            frame::send(&mut far, &hello(theirs)).unwrap();
            assert_eq!(version(session(&mut near, &a, &b).run_client(&mut |_| {}).unwrap_err()), Some(DirectError::Version { newer }));
        }
        let refused = |format| DirectError::from(Refused::Format { format });
        assert_eq!(refused(FORMAT + 1), DirectError::Version { newer: true });
    }

    #[test]
    fn what_makes_no_sense_ends_the_exchange() {
        let b = Memory::new(0xb4);
        b.attach("n1", "files/x", b"a drawing");
        for (said, why) in [
            (Message::Bye, "message inattendu : `bye`"),
            (Message::NoFile, "message inattendu : `no_file`"),
            (hello(FORMAT), "message inattendu : `hello`"),
            // Of a device that says it answers none.
            (Message::Wait { id: "q1".into() }, "message inattendu : `wait`"),
            (Message::File { sha256: "../identity.json".into() }, "autrement que par son SHA-256"),
            (Message::File { sha256: "AB".repeat(32) }, "autrement que par son SHA-256"),
            (Message::File { sha256: "ab".repeat(31) }, "autrement que par son SHA-256"),
        ] {
            let (mut near, mut far) = sockets();
            frame::send(&mut near, &said).unwrap();
            let e = session(&mut far, &b, &Memory::new(0xa4)).run_server(FORMAT, None, &Nobody).unwrap_err();
            assert!(e.to_string().contains(why), "{e:#}");
            // The other side hears about it, after the hello.
            assert!(matches!(receive(&mut near), Ok(Frame::Message(Message::Hello { .. }))));
            assert_eq!(DirectError::find(&receive(&mut near).unwrap_err()), Some(DirectError::OtherFailed));
        }
    }
}
