//! TLS done by Honeycrisp for the guest (design honeycrisp-modem, Part 2b):
//! a 65816 can't do a modern handshake in useful time, so the modem does
//! it, over whatever transport carries the call. It wraps any `Transport`:
//! TCP on the desktop, the page's pipe on the web. Whatever carries the
//! bytes (the network, the user's relay) sees only ciphertext; the
//! plaintext exists between the guest and this emulator.
//!
//! - `ATDT tls://host:port` dials, then handshakes before CONNECT.
//! - `AT+TLS=host` upgrades a call already up (`Transport::start_tls`).
//! - Certificates are checked against the webpki roots, unless the host
//!   has a pin: then only that exact certificate (its DER, end entity)
//!   will do for that host name, whatever its CA flags say (mailbox #6,
//!   modem-reviewer: a pin is "this certificate for this host", never a
//!   trust anchor that could vouch for others). Pins are the host's
//!   configuration, not the guest's.
//! - `,0` turns the check off for one call (CERT_NONE); the modem logs it.
//!   The handshake's signatures are still checked against the key.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::sync::Arc;

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::client::WebPkiServerVerifier;
use rustls::crypto::CryptoProvider;
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{ClientConfig, ClientConnection, DigitallySignedStruct, SignatureScheme};

use super::{Event, Failure, Scheme, Target, Transport};

/// The crypto underneath: one place to choose it per platform.
pub fn provider() -> Arc<CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

/// Pinned certificates by host name (lower case).
#[derive(Clone, Debug, Default)]
pub struct Pins(HashMap<String, Vec<CertificateDer<'static>>>);

impl Pins {
    /// `host=cert.pem` (repeatable): the PEM's first certificate is the
    /// only one `host` may present.
    pub fn add_pem(&mut self, host: &str, pem: &[u8]) -> Result<(), String> {
        use rustls::pki_types::pem::PemObject;
        let cert = CertificateDer::from_pem_slice(pem).map_err(|e| format!("pin for {host}: {e:?}"))?;
        self.add(host, cert);
        Ok(())
    }

    pub fn add(&mut self, host: &str, cert: CertificateDer<'static>) {
        self.0.entry(host.to_ascii_lowercase()).or_default().push(cert);
    }

    /// Parse `host=path` and read the file.
    pub fn add_arg(&mut self, arg: &str) -> Result<(), String> {
        let (host, path) = arg.split_once('=').ok_or_else(|| format!("pin {arg:?}: want host=cert.pem"))?;
        let pem = std::fs::read(path).map_err(|e| format!("pin {path}: {e}"))?;
        self.add_pem(host, &pem)
    }

    fn get(&self, host: &str) -> Option<&Vec<CertificateDer<'static>>> {
        self.0.get(&host.to_ascii_lowercase())
    }
}

#[derive(Debug)]
struct Verifier {
    roots: Arc<WebPkiServerVerifier>,
    pins: Pins,
    check: bool,
    provider: Arc<CryptoProvider>,
}

fn name_of(n: &ServerName<'_>) -> String {
    match n {
        ServerName::DnsName(d) => d.as_ref().to_string(),
        ServerName::IpAddress(ip) => std::net::IpAddr::from(*ip).to_string(),
        _ => String::new(),
    }
}

impl ServerCertVerifier for Verifier {
    fn verify_server_cert(&self, end_entity: &CertificateDer<'_>, intermediates: &[CertificateDer<'_>], server_name: &ServerName<'_>, ocsp: &[u8], now: UnixTime) -> Result<ServerCertVerified, rustls::Error> {
        if !self.check { return Ok(ServerCertVerified::assertion()); }
        if let Some(pinned) = self.pins.get(&name_of(server_name)) {
            return if pinned.iter().any(|p| p.as_ref() == end_entity.as_ref()) {
                Ok(ServerCertVerified::assertion())
            } else {
                Err(rustls::Error::General("not the certificate pinned for this host".into()))
            };
        }
        self.roots.verify_server_cert(end_entity, intermediates, server_name, ocsp, now)
    }

    fn verify_tls12_signature(&self, message: &[u8], cert: &CertificateDer<'_>, dss: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(message, cert, dss, &self.provider.signature_verification_algorithms)
    }

    fn verify_tls13_signature(&self, message: &[u8], cert: &CertificateDer<'_>, dss: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(message, cert, dss, &self.provider.signature_verification_algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider.signature_verification_algorithms.supported_schemes()
    }
}

/// What the guest's TLS trusts: the webpki roots and the host's pins.
#[derive(Clone)]
pub struct Trust {
    roots: Arc<WebPkiServerVerifier>,
    pub pins: Pins,
    provider: Arc<CryptoProvider>,
}

impl Trust {
    pub fn new(pins: Pins) -> Trust {
        Trust::with_roots(rustls::RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() }, pins)
    }

    /// Other roots (a test's own CA).
    pub fn with_roots(roots: rustls::RootCertStore, pins: Pins) -> Trust {
        let provider = provider();
        let roots = WebPkiServerVerifier::builder_with_provider(Arc::new(roots), provider.clone()).build().expect("a root store");
        Trust { roots, pins, provider }
    }

    fn client(&self, check: bool) -> Arc<ClientConfig> {
        let v = Verifier { roots: self.roots.clone(), pins: self.pins.clone(), check, provider: self.provider.clone() };
        let cfg = ClientConfig::builder_with_provider(self.provider.clone())
            .with_safe_default_protocol_versions().expect("the provider's protocols")
            .dangerous().with_custom_certificate_verifier(Arc::new(v))
            .with_no_client_auth();
        Arc::new(cfg)
    }
}

/// Where the adapter is with its call.
enum Mode {
    /// No call, or a plain one: bytes pass straight through.
    Plain,
    /// A tls:// dial waiting for the transport's connect.
    Dialing { host: String, check: bool },
    /// Handshaking or up.
    Tls(Box<ClientConnection>),
}

/// TLS over any transport.
pub struct Tls<T: Transport> {
    inner: T,
    trust: Trust,
    mode: Mode,
    /// Events for the modem not yet polled.
    ready: std::collections::VecDeque<Event>,
    announced: bool,
    /// The carrier's peer address, for the secured Connected.
    addr: Option<String>,
}

impl<T: Transport> Tls<T> {
    pub fn new(inner: T, trust: Trust) -> Self {
        Tls { inner, trust, mode: Mode::Plain, ready: Default::default(), announced: false, addr: None }
    }

    fn begin(&mut self, host: &str, check: bool) -> Result<(), String> {
        let name = ServerName::try_from(host.to_string()).map_err(|_| format!("{host}: not a host name for TLS"))?;
        let conn = ClientConnection::new(self.trust.client(check), name).map_err(|e| e.to_string())?;
        self.mode = Mode::Tls(Box::new(conn));
        self.announced = false;
        self.flush();
        Ok(())
    }

    /// Hand the connection's pending records to the transport.
    fn flush(&mut self) {
        if let Mode::Tls(c) = &mut self.mode {
            let mut out = Vec::new();
            while c.wants_write() {
                if c.write_tls(&mut out).is_err() { break; }
            }
            if !out.is_empty() { self.inner.send(&out); }
        }
    }

    fn fail(&mut self, why: String) {
        self.inner.close();
        self.mode = Mode::Plain;
        self.ready.push_back(Event::Failed(Failure::Failed(why)));
    }

    /// Records from the far end: the handshake, then plaintext.
    fn records(&mut self, data: &[u8]) {
        let Mode::Tls(c) = &mut self.mode else { return };
        let mut rd = data;
        while !rd.is_empty() {
            if let Err(e) = c.read_tls(&mut rd) { return self.fail(format!("TLS: {e}")); }
            if let Err(e) = c.process_new_packets() {
                let why = match &e {
                    rustls::Error::InvalidCertificate(ce) => format!("certificate: {ce:?}"),
                    rustls::Error::General(g) => format!("certificate: {g}"),
                    other => format!("TLS: {other}"),
                };
                // Tell the server why, then go.
                self.flush();
                return self.fail(why);
            }
        }
        let Mode::Tls(c) = &mut self.mode else { return };
        let mut plain = Vec::new();
        let mut buf = [0u8; 4096];
        loop {
            match c.reader().read(&mut buf) {
                Ok(0) => break,
                Ok(n) => plain.extend_from_slice(&buf[..n]),
                Err(_) => break,
            }
        }
        let up = !c.is_handshaking();
        self.flush();
        if up && !self.announced {
            self.announced = true;
            self.ready.push_back(Event::Connected(self.addr.clone()));
        }
        if !plain.is_empty() { self.ready.push_back(Event::Data(plain)); }
    }
}

impl<T: Transport> Transport for Tls<T> {
    fn dial(&mut self, target: &Target) {
        self.ready.clear();
        if target.scheme == Scheme::Tls {
            self.mode = Mode::Dialing { host: target.host.clone(), check: target.verify };
            self.inner.dial(&Target { scheme: Scheme::Tcp, ..target.clone() });
        } else {
            self.mode = Mode::Plain;
            self.inner.dial(target);
        }
    }

    fn send(&mut self, b: &[u8]) {
        match &mut self.mode {
            Mode::Tls(c) if !c.is_handshaking() => {
                let _ = c.writer().write_all(b);
                self.flush();
            }
            Mode::Plain => self.inner.send(b),
            _ => {}
        }
    }

    fn poll(&mut self) -> Option<Event> {
        if let Some(e) = self.ready.pop_front() { return Some(e); }
        while let Some(e) = self.inner.poll() {
            match (&self.mode, e) {
                (Mode::Dialing { host, check }, Event::Connected(addr)) => {
                    let (host, check) = (host.clone(), *check);
                    self.addr = addr;
                    if let Err(why) = self.begin(&host, check) { self.fail(why); }
                }
                (Mode::Tls(_), Event::Data(d)) => self.records(&d),
                (Mode::Tls(c), Event::Closed) if c.is_handshaking() => {
                    self.mode = Mode::Plain;
                    self.ready.push_back(Event::Failed(Failure::Failed("TLS: the server closed during the handshake".into())));
                }
                (_, e) => {
                    if let Event::Connected(a) = &e { self.addr = a.clone(); }
                    self.ready.push_back(e)
                }
            }
            if !self.ready.is_empty() { break; }
        }
        self.ready.pop_front()
    }

    fn close(&mut self) {
        if let Mode::Tls(c) = &mut self.mode {
            c.send_close_notify();
            self.flush();
        }
        self.mode = Mode::Plain;
        self.ready.clear();
        self.inner.close();
    }

    fn start_tls(&mut self, host: &str, verify: bool) -> bool {
        if !matches!(self.mode, Mode::Plain) { return false; }
        // Plaintext not yet handed over goes too (mailbox #9 R2).
        self.ready.retain(|e| !matches!(e, Event::Data(_)));
        if let Err(why) = self.begin(host, verify) { self.ready.push_back(Event::Failed(Failure::Failed(why))); }
        true
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use crate::modem::policy::Policy;
    use crate::modem::tcp::Tcp;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;
    use std::time::{Duration, Instant};

    /// A certificate for `localhost`; `ca` makes it CA:TRUE (openssl's
    /// default for `req -x509`).
    fn self_signed(ca: bool) -> (rcgen::Certificate, rcgen::KeyPair, rcgen::Issuer<'static, rcgen::KeyPair>) {
        let mut p = rcgen::CertificateParams::new(vec!["localhost".into()]).unwrap();
        if ca { p.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained); }
        let key = rcgen::KeyPair::generate().unwrap();
        let cert = p.self_signed(&key).unwrap();
        let issuer = rcgen::Issuer::new(p, rcgen::KeyPair::from_pem(&key.serialize_pem()).unwrap());
        (cert, key, issuer)
    }

    fn server_cfg(chain: Vec<CertificateDer<'static>>, key: &rcgen::KeyPair) -> Arc<rustls::ServerConfig> {
        let key = rustls::pki_types::PrivateKeyDer::try_from(key.serialize_der()).unwrap();
        Arc::new(rustls::ServerConfig::builder_with_provider(provider()).with_safe_default_protocol_versions().unwrap()
            .with_no_client_auth().with_single_cert(chain, key).unwrap())
    }

    /// A localhost TLS echo server. `plain_first`: a line in the clear
    /// ("hello" -> "go"), then TLS (an upgrade in place).
    fn tls_echo(cfg: Arc<rustls::ServerConfig>, plain_first: bool) -> u16 {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for s in l.incoming() {
                let Ok(mut s) = s else { break };
                let cfg = cfg.clone();
                std::thread::spawn(move || {
                    if plain_first {
                        let mut line = String::new();
                        BufReader::new(&mut s).read_line(&mut line).unwrap();
                        s.write_all(b"go\n").unwrap();
                    }
                    let mut tls = rustls::StreamOwned::new(rustls::ServerConnection::new(cfg).unwrap(), s);
                    let mut b = [0u8; 1024];
                    loop {
                        match tls.read(&mut b) {
                            Ok(0) | Err(_) => break,
                            Ok(n) => { if tls.write_all(&b[..n]).is_err() { break; } let _ = tls.flush(); }
                        }
                    }
                });
            }
        });
        port
    }

    fn allow(port: u16) -> Policy {
        Policy::parse(&format!("127.0.0.1:{port}")).unwrap()
    }

    fn wait(t: &mut impl Transport) -> Option<Event> {
        let end = Instant::now() + Duration::from_secs(5);
        while Instant::now() < end {
            if let Some(e) = t.poll() { return Some(e); }
            std::thread::sleep(Duration::from_millis(2));
        }
        None
    }

    fn tls_target(port: u16, verify: bool) -> Target {
        Target { scheme: Scheme::Tls, host: "localhost".into(), port, url: String::new(), verify }
    }

    fn pinned(cert: &rcgen::Certificate) -> Pins {
        let mut p = Pins::default();
        p.add("localhost", cert.der().clone());
        p
    }

    #[test]
    fn a_pinned_server_round_trips_encrypted() {
        let (cert, key, _) = self_signed(false);
        let port = tls_echo(server_cfg(vec![cert.der().clone()], &key), false);
        let mut t = Tls::new(Tcp::new(allow(port)), Trust::new(pinned(&cert)));
        t.dial(&tls_target(port, true));
        assert!(matches!(wait(&mut t), Some(Event::Connected(Some(_)))));
        t.send(b"GET / HTTP/1.0\r\n\r\n");
        assert_eq!(wait(&mut t), Some(Event::Data(b"GET / HTTP/1.0\r\n\r\n".to_vec())));
        t.close();
    }

    #[test]
    fn an_unknown_certificate_fails_with_a_reason() {
        let (cert, key, _) = self_signed(false);
        let port = tls_echo(server_cfg(vec![cert.der().clone()], &key), false);
        let mut t = Tls::new(Tcp::new(allow(port)), Trust::new(Pins::default()));
        t.dial(&tls_target(port, true));
        match wait(&mut t) {
            Some(Event::Failed(Failure::Failed(why))) => assert!(why.starts_with("certificate:") && why.contains("UnknownIssuer"), "{why}"),
            e => panic!("{e:?}"),
        }
    }

    #[test]
    fn cert_none_connects_anyway() {
        let (cert, key, _) = self_signed(false);
        let port = tls_echo(server_cfg(vec![cert.der().clone()], &key), false);
        let mut t = Tls::new(Tcp::new(allow(port)), Trust::new(Pins::default()));
        t.dial(&tls_target(port, false));
        assert!(matches!(wait(&mut t), Some(Event::Connected(Some(_)))));
    }

    /// Mailbox #4/#6: openssl's default self-signed certificate is CA:TRUE.
    /// Pinned, it's accepted for its host; but it vouches for nothing else:
    /// a leaf it signed is refused.
    #[test]
    fn a_pin_is_this_certificate_not_a_ca() {
        let (ca, ca_key, issuer) = self_signed(true);
        let port = tls_echo(server_cfg(vec![ca.der().clone()], &ca_key), false);
        let mut t = Tls::new(Tcp::new(allow(port)), Trust::new(pinned(&ca)));
        t.dial(&tls_target(port, true));
        assert!(matches!(wait(&mut t), Some(Event::Connected(Some(_)))), "a CA:TRUE pin is accepted as itself");

        let leaf_key = rcgen::KeyPair::generate().unwrap();
        let leaf = rcgen::CertificateParams::new(vec!["localhost".into()]).unwrap().signed_by(&leaf_key, &issuer).unwrap();
        let port = tls_echo(server_cfg(vec![leaf.der().clone(), ca.der().clone()], &leaf_key), false);
        let mut t = Tls::new(Tcp::new(allow(port)), Trust::new(pinned(&ca)));
        t.dial(&tls_target(port, true));
        match wait(&mut t) {
            Some(Event::Failed(Failure::Failed(why))) => assert!(why.contains("pinned"), "{why}"),
            e => panic!("a leaf the pin signed must be refused: {e:?}"),
        }
    }

    #[test]
    fn a_pin_is_for_its_host_name_only() {
        let (cert, key, _) = self_signed(false);
        let port = tls_echo(server_cfg(vec![cert.der().clone()], &key), false);
        let mut t = Tls::new(Tcp::new(allow(port)), Trust::new(pinned(&cert)));
        t.dial(&Target { host: "127.0.0.1".into(), ..tls_target(port, true) });
        assert!(matches!(wait(&mut t), Some(Event::Failed(_))), "pinned for localhost, not for 127.0.0.1");
    }

    #[test]
    fn a_ca_in_the_roots_still_works_without_pins() {
        let (ca, _, issuer) = self_signed(true);
        let leaf_key = rcgen::KeyPair::generate().unwrap();
        let leaf = rcgen::CertificateParams::new(vec!["localhost".into()]).unwrap().signed_by(&leaf_key, &issuer).unwrap();
        let port = tls_echo(server_cfg(vec![leaf.der().clone()], &leaf_key), false);
        let mut roots = rustls::RootCertStore::empty();
        roots.add(ca.der().clone()).unwrap();
        let mut t = Tls::new(Tcp::new(allow(port)), Trust::with_roots(roots, Pins::default()));
        t.dial(&tls_target(port, true));
        assert!(matches!(wait(&mut t), Some(Event::Connected(Some(_)))));
    }

    #[test]
    fn upgrade_a_plain_call_in_place() {
        let (cert, key, _) = self_signed(false);
        let port = tls_echo(server_cfg(vec![cert.der().clone()], &key), true);
        let mut t = Tls::new(Tcp::new(allow(port)), Trust::new(pinned(&cert)));
        t.dial(&Target { scheme: Scheme::Tcp, ..tls_target(port, true) });
        assert!(matches!(wait(&mut t), Some(Event::Connected(Some(_)))));
        t.send(b"hello\n");
        assert_eq!(wait(&mut t), Some(Event::Data(b"go\n".to_vec())));
        assert!(t.start_tls("localhost", true));
        assert!(matches!(wait(&mut t), Some(Event::Connected(Some(_)))), "secured");
        t.send(b"inside");
        assert_eq!(wait(&mut t), Some(Event::Data(b"inside".to_vec())));
        assert!(!t.start_tls("localhost", true), "already TLS");
    }

    /// The bytes on the wire for a tls:// call are ciphertext: a plain
    /// TCP peer reading them sees a TLS ClientHello, never the request.
    #[test]
    fn the_carrier_sees_only_ciphertext() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let mut b = vec![0u8; 4096];
            let n = s.read(&mut b).unwrap();
            tx.send(b[..n].to_vec()).unwrap();
        });
        let mut t = Tls::new(Tcp::new(allow(port)), Trust::new(Pins::default()));
        t.dial(&tls_target(port, true));
        // The modem polls every scan line; the handshake starts on a poll.
        let end = Instant::now() + Duration::from_secs(5);
        let first = loop {
            t.poll();
            if let Ok(b) = rx.try_recv() { break b; }
            assert!(Instant::now() < end, "nothing reached the carrier");
            std::thread::sleep(Duration::from_millis(2));
        };
        assert_eq!(first[0], 0x16, "a TLS handshake record");
    }

    /// The whole path: AT commands on the SCC's channel A, the modem,
    /// TLS, TCP, a localhost TLS echo server; then the same with the
    /// certificate unknown, which the guest reads in ATI.
    #[test]
    fn the_modem_dials_tls_end_to_end() {
        use crate::modem::Modem;
        use crate::scc::Scc;
        let (cert, key, _) = self_signed(false);
        let port = tls_echo(server_cfg(vec![cert.der().clone()], &key), false);
        // Type each line, then wait for what it should answer.
        let run = |trust: Trust, steps: &[(&str, &str)]| -> String {
            let mut scc = Scc::new();
            let mut m = Modem::new(Box::new(Tls::new(Tcp::new(allow(port)), trust)));
            let mut now = 0u64;
            let mut got = Vec::new();
            for (typed, want) in steps {
                let mut pending: std::collections::VecDeque<u8> = typed.bytes().collect();
                let from = got.len();
                let start = Instant::now();
                while !pending.is_empty() || !String::from_utf8_lossy(&got[from..]).contains(want) {
                    assert!(start.elapsed() < Duration::from_secs(10), "never {want:?}: {:?}", String::from_utf8_lossy(&got));
                    if let Some(b) = pending.pop_front() { scc.a.tx.push(b); }
                    now += crate::timing::TICKS_LINE * 20;
                    m.step(&mut scc.a, now);
                    while let Some(b) = scc.a.rx.pop_front() { got.push(b); }
                    std::thread::sleep(Duration::from_micros(200));
                }
            }
            String::from_utf8_lossy(&got).into_owned()
        };
        let dial = format!("ATDT tls://localhost:{port}\r");
        let ok = run(Trust::new(pinned(&cert)), &[("ATE0\r", "OK"), (&dial, "CONNECT"), ("ping", "ping")]);
        assert!(ok.ends_with("ping"), "{ok}");
        let bad = run(Trust::new(Pins::default()), &[("ATE0\r", "OK"), (&dial, "NO CARRIER"), ("ATI\r", "OK")]);
        assert!(bad.contains("LAST: certificate:"), "{bad}");
    }

    /// Mailbox #9 R2 (modem-reviewer), Q4: plaintext the far end sends
    /// while the guest is in command mode, before AT+TLS, must never be
    /// delivered after the upgrade, where it would pass for data from the
    /// verified server (CVE-2011-0411's class). The host log counts it.
    #[test]
    fn plaintext_before_the_upgrade_never_follows_it() {
        use crate::modem::Modem;
        use crate::scc::Scc;
        let (cert, key, _) = self_signed(false);
        let cfg = server_cfg(vec![cert.der().clone()], &key);
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let mut line = String::new();
            BufReader::new(&mut s).read_line(&mut line).unwrap();
            s.write_all(b"go\n").unwrap();
            // Long enough for the guest to be in command mode; then the
            // injection, in the clear, and the TLS server.
            std::thread::sleep(Duration::from_millis(300));
            s.write_all(b"INJECT").unwrap();
            let mut tls = rustls::StreamOwned::new(rustls::ServerConnection::new(cfg).unwrap(), s);
            let mut b = [0u8; 256];
            while let Ok(n) = tls.read(&mut b) {
                if n == 0 || tls.write_all(&b[..n]).is_err() { break; }
                let _ = tls.flush();
            }
        });
        struct Guest { scc: Scc, m: Modem, now: u64, got: Vec<u8> }
        impl Guest {
            fn step(&mut self) {
                self.now += crate::timing::TICKS_LINE * 20;
                self.m.step(&mut self.scc.a, self.now);
                while let Some(b) = self.scc.a.rx.pop_front() { self.got.push(b); }
                std::thread::sleep(Duration::from_micros(200));
            }
            fn dtr(&mut self, on: bool) {
                self.scc.write(1, 5);
                self.scc.write(1, if on { 0xE8 } else { 0x68 });
            }
            fn say(&mut self, typed: &str, want: &str) {
                let from = self.got.len();
                let mut pending: std::collections::VecDeque<u8> = typed.bytes().collect();
                let start = Instant::now();
                while !pending.is_empty() || !String::from_utf8_lossy(&self.got[from..]).contains(want) {
                    assert!(start.elapsed() < Duration::from_secs(10), "never {want:?}: {:?}", String::from_utf8_lossy(&self.got));
                    if let Some(b) = pending.pop_front() { self.scc.a.tx.push(b); }
                    self.step();
                }
            }
        }
        let mut g = Guest { scc: Scc::new(), m: Modem::new(Box::new(Tls::new(Tcp::new(allow(port)), Trust::new(pinned(&cert))))), now: 0, got: Vec::new() };
        g.dtr(true);
        g.say("ATE0&D1\r", "OK");
        g.say(&format!("ATDT localhost:{port}\r"), "CONNECT");
        g.say("hello\n", "go\n");
        g.dtr(false); // &D1: command mode, the call up
        g.say("", "OK");
        g.dtr(true);
        // The injection lands while the guest is in command mode.
        let t = Instant::now();
        while t.elapsed() < Duration::from_millis(600) { g.step(); }
        let before = g.got.len();
        g.say("AT+TLS=localhost\r", "CONNECT");
        for _ in 0..1200 { g.step(); } // the guard time
        g.say("+++", "OK");
        for _ in 0..1200 { g.step(); }
        g.say("ATO\r", "CONNECT");
        g.say("secret", "secret");
        let (got, mut m) = (g.got, g.m);
        let after = String::from_utf8_lossy(&got[before..]).into_owned();
        assert!(!after.contains("INJECT"), "pre-TLS plaintext delivered after the upgrade: {after:?}");
        let notes = m.take_notes();
        assert!(notes.iter().any(|n| n.contains("6 plaintext bytes discarded before TLS")), "{notes:?}");
    }

    #[test]
    fn pins_from_arguments() {
        let (cert, _, _) = self_signed(false);
        let dir = std::env::temp_dir().join(format!("hc-pin-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("bbs.pem");
        std::fs::write(&path, cert.pem()).unwrap();
        let mut p = Pins::default();
        p.add_arg(&format!("BBS.Example={}", path.display())).unwrap();
        assert_eq!(p.get("bbs.example").unwrap()[0].as_ref(), cert.der().as_ref());
        assert!(p.add_arg("nohost").is_err());
        assert!(p.add_arg("h=/nonexistent.pem").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
