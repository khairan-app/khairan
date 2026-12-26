//! The connection under the frames: TLS 1.3 over TCP, each side proving its own key as it is (a raw
//! public key, RFC 7250). No certificate, no authority, no name.
//!
//! Whoever connects accepts one key only. The listener lets any key in, and says what it may do.

use super::addresses;
use super::code::{HASH_BYTES, hash_of};
use crate::device_sync::identity::Identity;
use anyhow::{Context, Result, anyhow, bail};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::client::{AlwaysResolvesClientRawPublicKeys, Resumption};
use rustls::crypto::ring::sign::any_eddsa_type;
use rustls::crypto::{CryptoProvider, WebPkiSupportedAlgorithms, verify_tls13_signature_with_raw_key};
use rustls::pki_types::{CertificateDer, PrivatePkcs8KeyDer, ServerName, SubjectPublicKeyInfoDer, UnixTime};
use rustls::server::danger::{ClientCertVerified, ClientCertVerifier};
use rustls::server::{AlwaysResolvesServerRawPublicKeys, NoServerSessionStorage};
use rustls::sign::CertifiedKey;
use rustls::version::TLS13;
use rustls::{
    CertificateError, ClientConfig, ClientConnection, ConnectionCommon, DigitallySignedStruct, DistinguishedName, ServerConfig,
    ServerConnection, SideData, SignatureScheme, StreamOwned,
};
use std::io::{self, ErrorKind, IoSlice, Read, Write};
use std::net::{IpAddr, Ipv4Addr, TcpStream};
use std::ops::DerefMut;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Names the protocol when a connection opens (ALPN). A device that only speaks another one refuses it
/// there.
const PROTOCOL: &[u8] = b"khairan-sync/1";

/// What TLS puts before the 32 bytes of an Ed25519 key (`SubjectPublicKeyInfo`, RFC 8410).
const KEY_PREFIX: [u8; 12] = [0x30, 0x2a, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x03, 0x21, 0x00];

fn key_in(certificate: &CertificateDer<'_>) -> Option<[u8; 32]> {
    certificate.as_ref().strip_prefix(&KEY_PREFIX)?.try_into().ok()
}

/// The key the other side must prove.
#[derive(Debug, Clone, Copy)]
pub(super) enum Expected {
    /// Any: the listener looks at it afterwards.
    Any,
    Key([u8; 32]),
    /// The one with this hash, from a code.
    Hash([u8; HASH_BYTES]),
}

/// Checks the key of the other side, whichever it is.
#[derive(Debug)]
struct Verifier {
    expected: Expected,
    algorithms: WebPkiSupportedAlgorithms,
}

impl Verifier {
    fn check(&self, certificate: &CertificateDer<'_>) -> Result<(), rustls::Error> {
        let key = key_in(certificate).ok_or(CertificateError::BadEncoding)?;
        let right = match self.expected {
            Expected::Any => true,
            Expected::Key(k) => k == key,
            Expected::Hash(h) => h == hash_of(&key),
        };
        if right { Ok(()) } else { Err(CertificateError::ApplicationVerificationFailure.into()) }
    }

    fn signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer<'_>,
        signed: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls13_signature_with_raw_key(message, &SubjectPublicKeyInfoDer::from(certificate.as_ref()), signed, &self.algorithms)
    }
}

/// Never asked: neither side offers TLS 1.2.
fn no_tls12() -> Result<HandshakeSignatureValid, rustls::Error> {
    Err(rustls::Error::General("TLS 1.3 only".into()))
}

impl ServerCertVerifier for Verifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        self.check(end_entity).map(|()| ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        no_tls12()
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        self.signature(message, cert, dss)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        vec![SignatureScheme::ED25519]
    }

    fn requires_raw_public_keys(&self) -> bool {
        true
    }
}

impl ClientCertVerifier for Verifier {
    fn root_hint_subjects(&self) -> &[DistinguishedName] {
        &[]
    }

    fn verify_client_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _now: UnixTime,
    ) -> Result<ClientCertVerified, rustls::Error> {
        self.check(end_entity).map(|()| ClientCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        no_tls12()
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        self.signature(message, cert, dss)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        vec![SignatureScheme::ED25519]
    }

    fn requires_raw_public_keys(&self) -> bool {
        true
    }
}

fn provider() -> Arc<CryptoProvider> {
    #[expect(deprecated, reason = "deprecated for its lack of post-quantum algorithms; `Cargo.toml` says why not the other one")]
    Arc::new(rustls::crypto::ring::default_provider())
}

/// This device's key, as TLS shows it.
fn own_key(identity: &Identity) -> Result<Arc<CertifiedKey>> {
    let key = any_eddsa_type(&PrivatePkcs8KeyDer::from(identity.pkcs8()))?;
    let public = key.public_key().context("la clé de cet appareil n'a pas de partie publique")?;
    Ok(Arc::new(CertifiedKey::new(vec![CertificateDer::from(public.to_vec())], key)))
}

fn verifier(expected: Expected, provider: &CryptoProvider) -> Arc<Verifier> {
    Arc::new(Verifier { expected, algorithms: provider.signature_verification_algorithms })
}

pub(super) fn server_config(identity: &Identity) -> Result<Arc<ServerConfig>> {
    let provider = provider();
    let any = verifier(Expected::Any, &provider);
    let mut config = ServerConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&TLS13])?
        .with_client_cert_verifier(any)
        .with_cert_resolver(Arc::new(AlwaysResolvesServerRawPublicKeys::new(own_key(identity)?)));
    config.alpn_protocols = vec![PROTOCOL.to_vec()];
    // Each connection proves both keys again.
    config.send_tls13_tickets = 0;
    config.session_storage = Arc::new(NoServerSessionStorage {});
    Ok(Arc::new(config))
}

pub(super) fn client_config(identity: &Identity, expected: Expected) -> Result<Arc<ClientConfig>> {
    let provider = provider();
    let only = verifier(expected, &provider);
    let mut config = ClientConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&TLS13])?
        .dangerous()
        .with_custom_certificate_verifier(only)
        .with_client_cert_resolver(Arc::new(AlwaysResolvesClientRawPublicKeys::new(own_key(identity)?)));
    config.alpn_protocols = vec![PROTOCOL.to_vec()];
    config.resumption = Resumption::disabled();
    config.enable_sni = false;
    Ok(Arc::new(config))
}

/// A connection another device opened, and one this device did.
pub(super) type Accepted = StreamOwned<ServerConnection, Socket>;
pub(super) type Dialed = StreamOwned<ClientConnection, Socket>;

/// A connection open for frames, and the key the other side proved.
type Proved<L> = (L, [u8; 32]);

/// Opens TLS on a connection received, before `until`.
pub(super) fn accept(stream: TcpStream, config: &Arc<ServerConfig>, idle: Duration, until: Instant) -> Result<Proved<Accepted>> {
    open(ServerConnection::new(config.clone())?, Socket::new(stream, idle, until)?)
}

/// Opens TLS on a connection made, before `until`: the key is one `config` accepts.
pub(super) fn connect(stream: TcpStream, config: &Arc<ClientConfig>, idle: Duration, until: Instant) -> Result<Proved<Dialed>> {
    // Asked for by TLS, neither sent nor checked: a device has no name but its key.
    let name = ServerName::from(IpAddr::V4(Ipv4Addr::UNSPECIFIED));
    open(ClientConnection::new(config.clone(), name)?, Socket::new(stream, idle, until)?)
}

fn open<C, S>(tls: C, socket: Socket) -> Result<Proved<StreamOwned<C, Socket>>>
where
    C: DerefMut<Target = ConnectionCommon<S>>,
    S: SideData,
{
    let mut link = StreamOwned::new(tls, socket);
    while link.conn.is_handshaking() {
        link.conn.complete_io(&mut link.sock)?;
    }
    // TLS lets through a side that names no protocol.
    if link.conn.alpn_protocol() != Some(PROTOCOL) {
        bail!("l'autre appareil ne parle pas ce protocole");
    }
    let key =
        link.conn.peer_certificates().and_then(|c| key_in(c.first()?)).ok_or_else(|| anyhow!("l'autre appareil n'a prouvé aucune clé"))?;
    Ok((link, key))
}

/// Windows does not wake a read when its connection is shut down from another thread: another one starts
/// this often, and is told at once.
const LOOK: Duration = Duration::from_millis(250);

/// A TCP connection on which no wait lasts for ever.
#[derive(Debug)]
pub(super) struct Socket {
    stream: TcpStream,
    /// Longest wait for something to come, or to leave.
    idle: Duration,
    /// When all must be over, whatever comes until then.
    until: Option<Instant>,
    /// Once it is so, nothing is waited for any more.
    cut: Option<Arc<AtomicBool>>,
    /// The limits the system has at the moment for a read and for a write.
    reads: Duration,
    writes: Duration,
    /// A wait was too long: nothing more is tried.
    over: bool,
}

impl Socket {
    fn new(stream: TcpStream, idle: Duration, until: Instant) -> io::Result<Socket> {
        // A question is one small packet the other side waits for.
        stream.set_nodelay(true)?;
        stream.set_read_timeout(Some(LOOK))?;
        stream.set_write_timeout(Some(idle))?;
        Ok(Socket { stream, idle, until: Some(until), cut: None, reads: LOOK, writes: idle, over: false })
    }

    /// Moves the end: to `until`, or none but [`Socket::idle`].
    pub(super) fn end_at(&mut self, until: Option<Instant>) {
        self.until = until;
    }

    /// Ends what is waited for as soon as `cut` is so, in [`LOOK`] at the latest.
    pub(super) fn cut_by(&mut self, cut: Arc<AtomicBool>) {
        self.cut = Some(cut);
    }

    /// Whether what goes on it stays on a local network.
    pub(super) fn is_near(&self) -> bool {
        let ends = self.stream.local_addr().and_then(|here| Ok((here, self.stream.peer_addr()?)));
        ends.is_ok_and(|(here, there)| addresses::is_near(here.ip(), there.ip()))
    }

    #[cfg(test)]
    pub(super) fn close(&self) {
        self.stream.shutdown(std::net::Shutdown::Write).unwrap();
    }

    /// How long this connection may still wait for what it has already waited for during `waited`.
    fn left(&mut self, waited: Duration) -> io::Result<Duration> {
        if self.cut.as_ref().is_some_and(|cut| cut.load(Ordering::SeqCst)) {
            self.over = true;
            return Err(io::Error::new(ErrorKind::ConnectionAborted, "la connexion a été coupée ici"));
        }
        let idle = self.idle.saturating_sub(waited);
        let left = self.until.map_or(idle, |until| until.saturating_duration_since(Instant::now()).min(idle));
        if self.over || left.is_zero() {
            self.over = true;
            return Err(io::Error::new(ErrorKind::TimedOut, "l'autre appareil a mis trop de temps à répondre"));
        }
        Ok(left)
    }

    fn send(&mut self, mut io: impl FnMut(&mut TcpStream) -> io::Result<usize>) -> io::Result<usize> {
        loop {
            let left = self.left(Duration::ZERO)?;
            if left != self.writes {
                self.writes = limit(left, self.stream.set_write_timeout(Some(left)));
            }
            match io(&mut self.stream) {
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) if is_limit(&e) => self.over = true,
                other => return other,
            }
        }
    }
}

/// The limit the system has once it was asked for `wanted`. macOS refuses once the other side is gone: the
/// read or the write says so, and the limit set before is still there.
fn limit(wanted: Duration, set: io::Result<()>) -> Duration {
    if set.is_ok() { wanted } else { Duration::ZERO }
}

/// The time given to a read or a write is over. The first is what Unix says, and TLS would take it for
/// « try again ».
fn is_limit(e: &io::Error) -> bool {
    matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut)
}

impl Read for Socket {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let started = Instant::now();
        let mut waited = Duration::ZERO;
        loop {
            let left = self.left(waited)?.min(LOOK);
            if left != self.reads {
                self.reads = limit(left, self.stream.set_read_timeout(Some(left)));
            }
            // Looked at before it is taken: Windows may lose what comes just as a read gives up.
            match self.stream.peek(&mut [0]).and_then(|_| self.stream.read(buf)) {
                Err(e) if e.kind() == ErrorKind::Interrupted || is_limit(&e) => waited = started.elapsed(),
                other => return other,
            }
        }
    }
}

impl Write for Socket {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.send(|s| s.write(buf))
    }

    /// TLS says why it refuses a connection in one last write, behind all it had left to send.
    fn write_vectored(&mut self, bufs: &[IoSlice<'_>]) -> io::Result<usize> {
        self.send(|s| s.write_vectored(bufs))
    }

    fn flush(&mut self) -> io::Result<()> {
        self.stream.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{identity, sockets};
    use super::*;
    use crate::i18n_messages::localize;

    const IDLE: Duration = Duration::from_secs(20);

    fn soon() -> Instant {
        Instant::now() + IDLE
    }

    /// What each side says of a connection between `client` and `server`.
    fn meet(client: Arc<ClientConfig>, server: Arc<ServerConfig>) -> (Result<Proved<Dialed>>, Result<Proved<Accepted>>) {
        let (near, far) = sockets();
        std::thread::scope(|s| {
            let accepted = s.spawn(move || {
                let mut it = accept(far, &server, IDLE, soon())?;
                // What the client did wrong only shows after its own part is over.
                it.0.write_all(b"hello")?;
                it.0.flush()?;
                Ok(it)
            });
            let dialed = connect(near, &client, IDLE, soon()).and_then(|mut it| {
                let mut hello = [0; 5];
                it.0.read_exact(&mut hello)?;
                assert_eq!(&hello, b"hello");
                Ok(it)
            });
            (dialed, accepted.join().unwrap())
        })
    }

    #[test]
    fn each_side_knows_the_key_of_the_other() {
        let (a, b) = (identity(), identity());
        for expected in [Expected::Key(b.public_key()), Expected::Hash(hash_of(&b.public_key()))] {
            let (dialed, accepted) = meet(client_config(&a, expected).unwrap(), server_config(&b).unwrap());
            let (dialed, accepted) = (dialed.unwrap(), accepted.unwrap());
            assert_eq!((dialed.1, accepted.1), (b.public_key(), a.public_key()));
            assert_eq!(dialed.0.conn.protocol_version(), Some(rustls::ProtocolVersion::TLSv1_3));
        }
    }

    #[test]
    fn another_key_than_the_one_expected_is_refused() {
        let (a, b) = (identity(), identity());
        for expected in [Expected::Key(a.public_key()), Expected::Hash(hash_of(&a.public_key()))] {
            let (dialed, accepted) = meet(client_config(&a, expected).unwrap(), server_config(&b).unwrap());
            assert!(format!("{:#}", dialed.unwrap_err()).contains("ApplicationVerificationFailure"));
            accepted.unwrap_err();
        }
    }

    #[test]
    fn a_side_that_shows_a_key_it_does_not_hold_is_refused() {
        let (a, b, liar) = (identity(), identity(), identity());
        // The public key of `of`, with the private one of another device.
        let stolen = |of: &Identity| {
            let mut key = Arc::unwrap_or_clone(own_key(&liar).unwrap());
            key.cert = own_key(of).unwrap().cert.clone();
            Arc::new(key)
        };
        let mut client = Arc::unwrap_or_clone(client_config(&liar, Expected::Key(b.public_key())).unwrap());
        client.client_auth_cert_resolver = Arc::new(AlwaysResolvesClientRawPublicKeys::new(stolen(&a)));
        let (dialed, accepted) = meet(Arc::new(client), server_config(&b).unwrap());
        assert!(format!("{:#}", accepted.unwrap_err()).contains("BadSignature"));
        dialed.unwrap_err();

        let mut server = Arc::unwrap_or_clone(server_config(&liar).unwrap());
        server.cert_resolver = Arc::new(AlwaysResolvesServerRawPublicKeys::new(stolen(&b)));
        let (dialed, accepted) = meet(client_config(&a, Expected::Key(b.public_key())).unwrap(), Arc::new(server));
        assert!(format!("{:#}", dialed.unwrap_err()).contains("BadSignature"));
        accepted.unwrap_err();
    }

    #[test]
    fn a_side_that_speaks_something_else_is_refused() {
        let (a, b) = (identity(), identity());
        let ours = || client_config(&a, Expected::Key(b.public_key())).unwrap();
        for protocols in [vec![], vec![b"http/1.1".to_vec()], vec![b"khairan-sync/2".to_vec()]] {
            let (mut client, mut server) = (Arc::unwrap_or_clone(ours()), Arc::unwrap_or_clone(server_config(&b).unwrap()));
            client.alpn_protocols = protocols.clone();
            server.alpn_protocols = protocols.clone();
            for (client, server) in [(Arc::new(client), server_config(&b).unwrap()), (ours(), Arc::new(server))] {
                let (dialed, accepted) = meet(client, server);
                assert!(dialed.is_err() && accepted.is_err(), "{protocols:?}");
            }
        }
    }

    #[test]
    fn a_client_that_proves_no_key_is_refused() {
        let b = identity();
        let provider = provider();
        let only = verifier(Expected::Key(b.public_key()), &provider);
        let mut client = ClientConfig::builder_with_provider(provider)
            .with_protocol_versions(&[&TLS13])
            .unwrap()
            .dangerous()
            .with_custom_certificate_verifier(only)
            .with_no_client_auth();
        client.alpn_protocols = vec![PROTOCOL.to_vec()];
        let (dialed, accepted) = meet(Arc::new(client), server_config(&b).unwrap());
        assert!(dialed.is_err() && accepted.is_err());
    }

    #[test]
    fn a_web_page_gets_nothing() {
        let (mut browser, far) = sockets();
        browser.write_all(b"POST /sync HTTP/1.1\r\nHost: brindille.local\r\n\r\n").unwrap();
        accept(far, &server_config(&identity()).unwrap(), IDLE, soon()).unwrap_err();
        let mut answer = Vec::new();
        let _ = browser.read_to_end(&mut answer);
        assert!(!answer.starts_with(b"HTTP"), "{answer:?}");
    }

    fn kind(e: &anyhow::Error) -> Option<ErrorKind> {
        e.downcast_ref::<io::Error>().map(io::Error::kind)
    }

    #[test]
    fn a_side_that_says_nothing_is_not_waited_for_past_the_end() {
        let config = server_config(&identity()).unwrap();
        for (idle, end) in [(IDLE, Duration::from_millis(30)), (Duration::from_millis(30), IDLE)] {
            let (_silent, far) = sockets();
            let started = Instant::now();
            let e = accept(far, &config, idle, started + end).unwrap_err();
            assert_eq!(kind(&e), Some(ErrorKind::TimedOut), "{e:#}");
            assert!(started.elapsed() < IDLE, "{:?}", started.elapsed());
        }
    }

    #[test]
    fn a_side_that_goes_drop_by_drop_does_not_push_the_end_away() {
        let (mut slow, far) = sockets();
        // The start of a message of 16 KB, which takes minutes to come.
        let drops = std::thread::spawn(move || {
            for byte in [0x16, 3, 1, 0x40, 0].into_iter().chain(std::iter::repeat(0)) {
                if slow.write_all(&[byte]).is_err() {
                    return;
                }
                std::thread::sleep(Duration::from_millis(2));
            }
        });
        let e = accept(far, &server_config(&identity()).unwrap(), IDLE, Instant::now() + Duration::from_millis(60)).unwrap_err();
        assert_eq!(kind(&e), Some(ErrorKind::TimedOut), "{e:#}");
        drops.join().unwrap();
    }

    #[test]
    fn a_side_that_takes_its_time_is_waited_for() {
        let (mut slow, far) = sockets();
        let mut socket = Socket::new(far, IDLE, soon()).unwrap();
        let answer = std::thread::spawn(move || {
            std::thread::sleep(LOOK * 3);
            slow.write_all(b"here").unwrap();
        });
        let mut heard = [0; 4];
        socket.read_exact(&mut heard).unwrap();
        assert_eq!(&heard, b"here");
        answer.join().unwrap();
        // Then it is gone.
        assert_eq!(socket.read(&mut heard).unwrap(), 0);
    }

    #[test]
    fn a_connection_that_waited_too_long_is_over() {
        let (mut late, far) = sockets();
        let mut socket = Socket::new(far, Duration::from_millis(20), soon()).unwrap();
        let e = socket.read(&mut [0; 4]).unwrap_err();
        assert_eq!(e.kind(), ErrorKind::TimedOut);
        assert_eq!(localize("en", &e.to_string()), "the other device took too long to answer");
        late.write_all(b"late").unwrap();
        // Whatever comes afterwards, and however long it may wait from now on.
        socket.end_at(None);
        assert_eq!(socket.read(&mut [0; 4]).unwrap_err().kind(), ErrorKind::TimedOut);
        assert_eq!(socket.write(b"x").unwrap_err().kind(), ErrorKind::TimedOut);
    }
}
