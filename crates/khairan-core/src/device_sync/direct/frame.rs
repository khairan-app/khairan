//! What goes through a direct connection: frames, each a [`Message`] or the content of an attachment.
//!
//! A frame is the length of its payload (`u32`, big-endian), its type (1 byte), then the payload:
//!
//! | Type | Payload |
//! |---|---|
//! | 1 | a message, in JSON |
//! | 2 | the same, deflated (RFC 1951) |
//! | 3 | the content of an attachment, as it is |

use super::addresses::{self, Address};
use super::code::SECRET_BYTES;
use crate::device_sync::identity::{self, Group};
use crate::device_sync::listening::Listening;
use crate::device_sync::questions::{Answer, Question};
use crate::device_sync::wire::{Object, Page, Place, Want};
use crate::inbound::bytes::read_bounded;
use anyhow::{Context, Result, anyhow, bail};
use flate2::Compression;
use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::io::{ErrorKind, Read, Write};

/// Largest payload, once inflated too. The largest attachment is 20 MiB.
pub(super) const MAX_FRAME: usize = 32 << 20;
/// Size from which a message is deflated.
const DEFLATED_FROM: usize = 1 << 10;
/// Bytes before the payload.
const HEAD: usize = 5;

const JSON: u8 = 1;
const DEFLATED: u8 = 2;
const CONTENT: u8 = 3;

pub(super) enum Frame {
    Message(Message),
    Content(Vec<u8>),
}

/// What two devices say to each other. See the parent module for who says what, and when.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Message {
    /// First of each side in an exchange.
    Hello {
        /// `FORMAT` of the device that says it.
        format: u32,
        /// How far it read the other one.
        #[serde(default)]
        read: Option<Place>,
        /// What it understands besides what every version does.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        knows: Vec<String>,
    },
    /// `Engine::changes`, answered with [`Message::Page`].
    Changes {
        #[serde(default)]
        since: Option<Place>,
    },
    /// `Engine::values`, answered with [`Message::Objects`].
    Values {
        wants: Vec<Want>,
    },
    /// `Engine::file`, answered with its content or [`Message::NoFile`].
    File {
        sha256: String,
    },
    /// The device that opened the connection has read the other, which reads it in its turn.
    Turn,
    /// Both have read.
    Bye,
    Page(Page),
    Objects(Vec<Object>),
    NoFile,
    /// A question for the AI of the other device, answered with [`Message::Answer`]. Only said, as the next two, to one that
    /// knows it ([`questions::KNOWN`]).
    ///
    /// [`questions::KNOWN`]: crate::device_sync::questions::KNOWN
    Question(Box<Question>),
    /// What became of it, answered likewise.
    Wait {
        id: String,
    },
    /// Its answer is not waited for any more. Nothing is answered.
    Over {
        id: String,
    },
    Answer(Answer),
    /// What the other device listens to, answered with [`Message::Listening`]. Only said to one that knows it
    /// ([`listening::KNOWN`]). `about`: the meetings of that computer whose questions are kept, and that did not come yet.
    ///
    /// [`listening::KNOWN`]: crate::device_sync::listening::KNOWN
    Follow {
        #[serde(default)]
        about: Vec<String>,
    },
    Listening(Listening),
    /// Asks to join the group.
    Pair(Pair),
    /// The newcomer is in this group.
    Welcome(Group),
    /// No, and nothing more is said.
    Refused(Refused),
}

/// A device that asks to join the group. Its key is the one it proved.
#[derive(Serialize, Deserialize)]
pub(super) struct Pair {
    pub format: u32,
    /// What the code holds.
    #[serde(with = "identity::text")]
    pub secret: [u8; SECRET_BYTES],
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
    #[serde(default, skip_serializing_if = "Vec::is_empty", deserialize_with = "addresses::known")]
    pub addresses: Vec<Address>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "why", rename_all = "snake_case")]
pub(super) enum Refused {
    /// The device is not in the group.
    Unknown,
    /// It is not any more. `last`: when it was taken out of it, for the device to tell whether it was
    /// linked again since.
    Removed { last: Box<Object> },
    /// The secret is not the one of the code on show, if there is one.
    Code,
    /// The messages of the device are not those of this one.
    Format { format: u32 },
    /// The device is being read on another connection, for longer than this one waits.
    Busy,
    /// Something failed here.
    #[serde(other)]
    Failed,
}

impl Message {
    pub(super) fn name(&self) -> &'static str {
        match self {
            Message::Hello { .. } => "hello",
            Message::Changes { .. } => "changes",
            Message::Values { .. } => "values",
            Message::File { .. } => "file",
            Message::Turn => "turn",
            Message::Bye => "bye",
            Message::Page(_) => "page",
            Message::Objects(_) => "objects",
            Message::NoFile => "no_file",
            Message::Question(_) => "question",
            Message::Wait { .. } => "wait",
            Message::Over { .. } => "over",
            Message::Answer(_) => "answer",
            Message::Follow { .. } => "follow",
            Message::Listening(_) => "listening",
            Message::Pair(_) => "pair",
            Message::Welcome(_) => "welcome",
            Message::Refused(_) => "refused",
        }
    }
}

/// Its name only: a message holds texts of the user, or a secret.
impl fmt::Debug for Message {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl fmt::Debug for Frame {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Frame::Message(m) => m.fmt(f),
            Frame::Content(_) => f.write_str("content"),
        }
    }
}

/// Puts before a payload what announces it.
fn announced(mut frame: Vec<u8>, what: u8) -> Result<Vec<u8>> {
    let len = u32::try_from(frame.len() - HEAD)?;
    frame[..4].copy_from_slice(&len.to_be_bytes());
    frame[4] = what;
    Ok(frame)
}

/// Everything this process sends, as it is before it is deflated and encrypted, from the moment a test asks for it. The
/// other tests' too: only words that nobody else writes can be looked for.
#[cfg(test)]
pub(in crate::device_sync) mod sent {
    use std::sync::Mutex;

    static KEPT: Mutex<Option<Vec<u8>>> = Mutex::new(None);

    pub(in crate::device_sync) fn keep() {
        *KEPT.lock().unwrap() = Some(vec![]);
    }

    pub(super) fn add(bytes: &[u8]) {
        if let Some(kept) = &mut *KEPT.lock().unwrap() {
            kept.extend_from_slice(bytes);
        }
    }

    pub(in crate::device_sync) fn has(word: &str) -> bool {
        let kept = KEPT.lock().unwrap();
        kept.as_ref().unwrap().windows(word.len()).any(|w| w == word.as_bytes())
    }
}

#[cfg(not(test))]
mod sent {
    /// Kept by the tests alone.
    pub(super) const fn add(_: &[u8]) {}
}

/// `message` as a frame; `None` when its payload would be of more than `max` bytes, once inflated.
pub(super) fn pack(message: &Message, max: usize) -> Result<Option<Vec<u8>>> {
    let mut json = vec![0; HEAD];
    serde_json::to_writer(&mut json, message)?;
    sent::add(&json);
    if json.len() - HEAD > max {
        return Ok(None);
    }
    if json.len() - HEAD >= DEFLATED_FROM {
        let mut deflater = DeflateEncoder::new(vec![0; HEAD], Compression::fast());
        deflater.write_all(&json[HEAD..])?;
        let deflated = deflater.finish()?;
        if deflated.len() < json.len() {
            return announced(deflated, DEFLATED).map(Some);
        }
    }
    announced(json, JSON).map(Some)
}

pub(super) fn send(to: &mut impl Write, message: &Message) -> Result<()> {
    let frame = pack(message, MAX_FRAME)?.with_context(|| format!("message `{message:?}` trop volumineux pour être envoyé"))?;
    send_packed(to, &frame)
}

/// Sends what [`pack`] gave.
pub(super) fn send_packed(to: &mut impl Write, frame: &[u8]) -> Result<()> {
    to.write_all(frame)?;
    Ok(to.flush()?)
}

/// Sends the content of an attachment, [`MAX_FRAME`] bytes at most.
pub(super) fn send_content(to: &mut impl Write, content: &[u8]) -> Result<()> {
    sent::add(content);
    let [a, b, c, d] = u32::try_from(content.len())?.to_be_bytes();
    to.write_all(&[a, b, c, d, CONTENT])?;
    to.write_all(content)?;
    Ok(to.flush()?)
}

/// The next frame, whose payload is of `max` bytes at most. `None` when the other side closed the
/// connection instead.
pub(super) fn read(from: &mut impl Read, max: usize) -> Result<Option<Frame>> {
    let mut head = [0; HEAD];
    match from.read_exact(&mut head[..1]) {
        Err(e) if is_closed(&e) => return Ok(None),
        other => other?,
    }
    from.read_exact(&mut head[1..]).context("trame coupée au début")?;
    let [a, b, c, d, what] = head;
    let len = usize::try_from(u32::from_be_bytes([a, b, c, d]))?;
    if len > max {
        bail!("trame de {len} octets, pour {max} au plus");
    }
    // Held as it comes: a length announced costs nothing.
    let mut payload = Vec::new();
    from.take(u64::try_from(len)?).read_to_end(&mut payload)?;
    if payload.len() < len {
        bail!("trame coupée après {} octets sur {len}", payload.len());
    }
    let json = match what {
        JSON => payload,
        DEFLATED => read_bounded(DeflateDecoder::new(&payload[..]), u64::try_from(max)?).context("message compressé illisible")?,
        CONTENT => return Ok(Some(Frame::Content(payload))),
        _ => bail!("trame d'un type inconnu ({what})"),
    };
    // Without serde's own words: they quote what they read.
    let unreadable = |e: serde_json::Error| anyhow!("message illisible ({:?} à l'octet {})", e.classify(), e.column());
    serde_json::from_slice(&json).map(|m| Some(Frame::Message(m))).map_err(unreadable)
}

/// Whether `e` says that the other side is gone, whichever way it left.
pub(super) fn is_closed(e: &std::io::Error) -> bool {
    matches!(
        e.kind(),
        ErrorKind::UnexpectedEof
            | ErrorKind::ConnectionReset
            | ErrorKind::ConnectionAborted
            | ErrorKind::BrokenPipe
            | ErrorKind::NotConnected
    )
}

#[cfg(test)]
mod tests {
    use super::super::addresses::AddressKind;
    use super::*;
    use crate::device_sync::questions::{About, Before, KNOWN, State};
    use crate::device_sync::state::Kind;
    use serde_json::json;

    fn wants(n: usize) -> Message {
        Message::Values { wants: (0..n).map(|i| Want { k: Kind::Note, u: format!("n{i}"), all: false, p: vec!["title".into()] }).collect() }
    }

    fn frame(what: u8, payload: &[u8]) -> Vec<u8> {
        let mut frame = vec![0; HEAD];
        frame.extend(payload);
        announced(frame, what).unwrap()
    }

    fn failure(mut frame: &[u8], max: usize) -> String {
        format!("{:#}", read(&mut frame, max).unwrap_err())
    }

    #[test]
    fn frames_are_read_back_one_after_the_other() {
        let mut sent = Vec::new();
        send(&mut sent, &wants(1)).unwrap();
        let small = sent.len();
        send(&mut sent, &wants(500)).unwrap();
        let large = sent.len() - small;
        send_content(&mut sent, b"a drawing").unwrap();
        send_content(&mut sent, b"").unwrap();
        send(&mut sent, &Message::Turn).unwrap();
        assert_eq!((sent[4], sent[small + 4], sent[small + large + 4]), (JSON, DEFLATED, CONTENT));
        assert!(large < serde_json::to_vec(&wants(500)).unwrap().len() / 3, "{large}");

        let mut from = &sent[..];
        let mut next = || read(&mut from, MAX_FRAME).unwrap();
        for n in [1, 500] {
            let Some(Frame::Message(Message::Values { wants: read })) = next() else { panic!("not the values asked") };
            let Message::Values { wants: asked } = wants(n) else { unreachable!() };
            assert_eq!(read, asked);
        }
        assert!(matches!(next(), Some(Frame::Content(c)) if c == b"a drawing"));
        assert!(matches!(next(), Some(Frame::Content(c)) if c.is_empty()));
        assert!(matches!(next(), Some(Frame::Message(Message::Turn))));
        assert!(next().is_none());
    }

    #[test]
    fn a_frame_larger_than_allowed_is_refused_before_it_is_read() {
        struct Head(Vec<u8>);
        impl Read for Head {
            fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
                assert!(!self.0.is_empty(), "what follows was read");
                let n = buf.len().min(self.0.len());
                buf[..n].copy_from_slice(&self.0.drain(..n).collect::<Vec<_>>());
                Ok(n)
            }
        }
        for len in [u32::try_from(MAX_FRAME).unwrap() + 1, u32::MAX] {
            let mut head = len.to_be_bytes().to_vec();
            head.push(CONTENT);
            let e = read(&mut Head(head), MAX_FRAME).unwrap_err();
            assert!(e.to_string().contains(&format!("{len} octets")), "{e:#}");
        }
        assert!(read(&mut &frame(JSON, b"\"bye\"")[..], 5).is_ok());
        assert!(failure(&frame(JSON, b"\"bye\""), 4).contains("5 octets"));
    }

    #[test]
    fn a_frame_cut_anywhere_is_an_error_but_before_its_first_byte() {
        let whole = frame(JSON, br#"{"file":{"sha256":"ab"}}"#);
        assert!(read(&mut &whole[..0], MAX_FRAME).unwrap().is_none());
        for end in 1..whole.len() {
            assert!(failure(&whole[..end], MAX_FRAME).contains("trame coupée"), "{end}");
        }
        assert!(matches!(read(&mut &whole[..], MAX_FRAME), Ok(Some(Frame::Message(Message::File { sha256 }))) if sha256 == "ab"));
    }

    #[test]
    fn a_deflated_message_is_not_inflated_past_the_limit() {
        let deflated = |json: &[u8]| {
            let mut e = DeflateEncoder::new(Vec::new(), Compression::best());
            e.write_all(json).unwrap();
            frame(DEFLATED, &e.finish().unwrap())
        };
        let max = 64 << 10;
        // White space around a message is JSON like any other.
        let padded = |len: usize| format!("{}\"bye\"", " ".repeat(len - 5)).into_bytes();
        assert!(matches!(read(&mut &deflated(&padded(max))[..], max), Ok(Some(Frame::Message(Message::Bye)))));
        let bomb = deflated(&padded(4 << 20));
        assert!(bomb.len() < max / 8, "{}", bomb.len());
        assert!(failure(&bomb, max).contains("message compressé illisible"));
        assert!(failure(&frame(DEFLATED, b"not deflated"), max).contains("message compressé illisible"));
    }

    #[test]
    fn what_is_not_a_message_is_refused_without_quoting_it() {
        for (frame, says) in [
            (b"GET / HTTP/1.1\r\n\r\n".to_vec(), "octets, pour"),
            (frame(9, b""), "type inconnu (9)"),
            (frame(JSON, b""), "message illisible"),
            (frame(JSON, br#"{"later": {}}"#), "message illisible"),
            (frame(JSON, br#"{"file": {"sha256": "ab"}} and more"#), "message illisible"),
        ] {
            assert!(failure(&frame, MAX_FRAME).contains(says), "{}", failure(&frame, MAX_FRAME));
        }
        let quoted = failure(&frame(JSON, br#"{"changes": {"since": "text of a note"}}"#), MAX_FRAME);
        assert!(quoted.contains("message illisible") && !quoted.contains("text of a note"), "{quoted}");
    }

    #[test]
    fn a_message_too_large_for_a_frame_is_not_packed() {
        let len = serde_json::to_vec(&wants(500)).unwrap().len();
        // Deflated, it would fit: whoever reads it counts what it holds.
        assert!(pack(&wants(500), len).unwrap().unwrap().len() < len / 3);
        assert!(pack(&wants(500), len - 1).unwrap().is_none());
    }

    /// An earlier version writes them so, and reads no others: what changes here takes another `FORMAT`.
    #[test]
    fn the_messages_never_change() {
        fn read<T: serde::de::DeserializeOwned>(v: &serde_json::Value) -> T {
            serde_json::from_value(v.clone()).unwrap()
        }
        let stamp = "000001a2ad8c3f700a1b2c3d";
        let place = || Place { epoch: "e".into(), next: 3 };
        let header = json!({"k": "note", "u": "n1", "f": {"title": stamp}});
        let deleted = json!({"k": "note", "u": "n2", "d": {"by": {"0a1b2c3d": "000001a2ad8c3f70"}, "seen": {"title": stamp, "body": {"0a1b2c3d": "000001a2ad8c3f70"}}}});
        let object = json!({"k": "note", "u": "n1", "all": true, "f": {
            "body": {"s": stamp, "v": "Une ligne", "b": {"0a1b2c3d": "000001a2ad8c3f70"}},
            "trashed": {"s": stamp, "v": "2026-12-01T10:00:00Z", "o": {"title": stamp}},
            "title": {"s": stamp, "v": null},
        }});
        let gone = json!({"k": "device", "u": "0a1b2c3d", "f": {"removed": {"s": stamp, "v": "2026-12-01T10:00:00Z"}}});
        let group = Group { id: "ab".repeat(16), key: [7; 32] };
        let pair = Pair {
            format: 1,
            secret: [7; 16],
            name: "iPhone de Camille".into(),
            kind: "phone".into(),
            port: Some(49_321),
            addresses: vec![Address { kind: AddressKind::Tailscale, value: "100.64.0.10".into() }],
        };
        let wanted = |u: &str, all, p: &[&str]| Want { k: Kind::Note, u: u.into(), all, p: p.iter().map(|p| (*p).to_string()).collect() };
        let question = Question {
            id: "q1".into(),
            text: "Qui vérifie les droits ?".into(),
            lang: "fr".into(),
            meeting: About {
                uid: Some("m1".into()),
                project: Some("p1".into()),
                title: "Point Hublot".into(),
                started_at: "2026-12-01T10:00:00Z".into(),
                live: true,
                at: Some(12),
                transcript: "[00:12] Inès : Bonjour".into(),
                cut: true,
                notes: "- à relire".into(),
                report: "## Résumé".into(),
                ..About::default()
            },
            before: vec![Before { question: "Et avant ?".into(), answer: "Rien".into() }],
        };
        let of_the_computer = Question {
            meeting: About { uid: Some("m1".into()), yours: true, ago: 12, ..About::default() },
            before: vec![],
            ..question.clone()
        };
        let asked = json!({
            "id": "q1", "text": "Qui vérifie les droits ?", "lang": "fr",
            "meeting": {"uid": "m1", "project": "p1", "title": "Point Hublot", "started_at": "2026-12-01T10:00:00Z", "live": true,
                        "at": 12, "transcript": "[00:12] Inès : Bonjour", "cut": true, "notes": "- à relire", "report": "## Résumé"},
            "before": [{"question": "Et avant ?", "answer": "Rien"}],
        });
        let answer = |state, text: &str| Message::Answer(Answer { id: "q1".into(), state, text: text.into() });
        for (message, sent) in [
            (Message::Hello { format: 1, read: None, knows: vec![] }, json!({"hello": {"format": 1, "read": null}})),
            (
                Message::Hello { format: 1, read: Some(place()), knows: vec![KNOWN.into()] },
                json!({"hello": {"format": 1, "read": {"epoch": "e", "next": 3}, "knows": ["question"]}}),
            ),
            (Message::Changes { since: Some(place()) }, json!({"changes": {"since": {"epoch": "e", "next": 3}}})),
            (
                Message::Values { wants: vec![wanted("n1", true, &["title"]), wanted("n2", false, &[])] },
                json!({"values": {"wants": [{"k": "note", "u": "n1", "all": true, "p": ["title"]}, {"k": "note", "u": "n2"}]}}),
            ),
            (Message::File { sha256: "ab".into() }, json!({"file": {"sha256": "ab"}})),
            (Message::Turn, json!("turn")),
            (Message::Bye, json!("bye")),
            (
                Message::Page(Page { epoch: "e".into(), objects: vec![read(&header), read(&deleted)], next: 3, left: 1 }),
                json!({"page": {"epoch": "e", "objects": [header, deleted.clone()], "next": 3, "left": 1}}),
            ),
            (Message::Objects(vec![read(&object), read(&deleted)]), json!({"objects": [object, deleted]})),
            (Message::NoFile, json!("no_file")),
            (Message::Question(Box::new(question)), json!({"question": asked})),
            (
                Message::Question(Box::new(of_the_computer)),
                json!({"question": {"id": "q1", "text": "Qui vérifie les droits ?", "lang": "fr",
                                    "meeting": {"uid": "m1", "yours": true, "ago": 12}, "before": []}}),
            ),
            (Message::Wait { id: "q1".into() }, json!({"wait": {"id": "q1"}})),
            (Message::Over { id: "q1".into() }, json!({"over": {"id": "q1"}})),
            (answer(State::Running, ""), json!({"answer": {"id": "q1", "state": "running"}})),
            (answer(State::Done, "Thomas"), json!({"answer": {"id": "q1", "state": "done", "text": "Thomas"}})),
            (answer(State::Refused, "Non"), json!({"answer": {"id": "q1", "state": "refused", "text": "Non"}})),
            (answer(State::Failed, "Non"), json!({"answer": {"id": "q1", "state": "failed", "text": "Non"}})),
            (answer(State::Unknown, ""), json!({"answer": {"id": "q1", "state": "unknown"}})),
            (
                Message::Pair(pair),
                json!({"pair": {"format": 1, "secret": "BwcHBwcHBwcHBwcHBwcHBw", "name": "iPhone de Camille", "type": "phone", "port": 49_321,
                                "addresses": [{"kind": "tailscale", "value": "100.64.0.10"}]}}),
            ),
            (Message::Welcome(group), json!({"welcome": {"id": "ab".repeat(16), "key": "BwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwc"}})),
            (Message::Refused(Refused::Unknown), json!({"refused": {"why": "unknown"}})),
            (Message::Refused(Refused::Removed { last: Box::new(read(&gone)) }), json!({"refused": {"why": "removed", "last": gone}})),
            (Message::Refused(Refused::Code), json!({"refused": {"why": "code"}})),
            (Message::Refused(Refused::Format { format: 2 }), json!({"refused": {"why": "format", "format": 2}})),
            (Message::Refused(Refused::Busy), json!({"refused": {"why": "busy"}})),
            (Message::Refused(Refused::Failed), json!({"refused": {"why": "failed"}})),
        ] {
            assert_eq!(serde_json::to_value(&message).unwrap(), sent, "{message:?}");
            assert_eq!(serde_json::to_value(read::<Message>(&sent)).unwrap(), sent, "{message:?}");
        }
        let mut bytes = Vec::new();
        send(&mut bytes, &Message::Bye).unwrap();
        send_content(&mut bytes, b"ab").unwrap();
        assert_eq!(bytes, b"\0\0\0\x05\x01\"bye\"\0\0\0\x02\x03ab");
    }

    #[test]
    fn what_a_later_version_adds_is_left_aside() {
        let pair = json!({"pair": {
            "format": 1, "secret": identity::encode(&[7; 16]), "name": "iPhone de Camille", "type": "phone", "colour": "blue",
            "addresses": [{"kind": "satellite", "value": "x"}, {"kind": "wifi", "value": "192.168.1.50"}, 3]
        }});
        let Ok(Some(Frame::Message(Message::Pair(p)))) = read(&mut &frame(JSON, pair.to_string().as_bytes())[..], MAX_FRAME) else {
            panic!("not read");
        };
        assert_eq!((p.secret, p.name.as_str(), p.kind.as_str(), p.port), ([7; 16], "iPhone de Camille", "phone", None));
        assert_eq!(p.addresses, [Address { kind: AddressKind::Wifi, value: "192.168.1.50".into() }]);
        let hello = br#"{"hello":{"format":1,"knows":["ask"]}}"#;
        assert!(matches!(
            read(&mut &frame(JSON, hello)[..], MAX_FRAME),
            Ok(Some(Frame::Message(Message::Hello { format: 1, read: None, knows }))) if knows == ["ask"]
        ));
        let refused = |json: &str| serde_json::from_str::<Refused>(json).unwrap();
        assert_eq!(refused(r#"{"why": "format", "format": 2}"#), Refused::Format { format: 2 });
        assert_eq!(refused(r#"{"why": "tired", "until": "Monday"}"#), Refused::Failed);
        assert_eq!(serde_json::to_string(&Refused::Unknown).unwrap(), r#"{"why":"unknown"}"#);
        let last = Box::new(Object { k: Kind::Device, u: "0a1b2c3d".into(), all: false, d: None, f: Default::default() });
        assert_eq!(refused(r#"{"why": "removed", "last": {"k": "device", "u": "0a1b2c3d"}}"#), Refused::Removed { last });
    }

    #[test]
    fn a_message_only_prints_its_name() {
        let group = Group { id: "ab".repeat(16), key: [7; 32] };
        assert_eq!(format!("{:?}", Frame::Message(Message::Welcome(group))), "welcome");
        assert_eq!(format!("{:?}", Frame::Content(vec![1, 2])), "content");
        // The name is the one it is sent under.
        let id = || String::from("q1");
        for m in [
            wants(1),
            Message::NoFile,
            Message::Refused(Refused::Code),
            Message::Hello { format: 1, read: None, knows: vec![] },
            Message::Wait { id: id() },
            Message::Over { id: id() },
            Message::Answer(Answer { id: id(), state: State::Done, text: "Thomas".into() }),
        ] {
            let sent = serde_json::to_value(&m).unwrap();
            assert!(sent == json!(m.name()) || sent.get(m.name()).is_some(), "{sent}");
        }
    }
}
