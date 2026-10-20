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

use super::{Event, Failure, Scheme, Target, Transport, TrustBasis};

/// The crypto underneath, chosen here per platform: ring on the desktop;
/// in the browser rustls-rustcrypto (pure Rust: ring needs a C compiler
/// with a wasm backend; Maddy, mailbox #L3), an alpha the /audit covers.
#[cfg(not(target_arch = "wasm32"))]
pub fn provider() -> Arc<CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

#[cfg(target_arch = "wasm32")]
pub fn provider() -> Arc<CryptoProvider> {
    web_provider()
}

/// The web's provider: rustls-rustcrypto, with its RSA verifiers swapped
/// for ones that take the key sizes ring does (audit F2: it took RSA-1024
/// and refused RSA-4608). The tests run it natively too.
#[cfg(any(target_arch = "wasm32", test))]
pub fn web_provider() -> Arc<CryptoProvider> {
    let mut p = rustls_rustcrypto::provider();
    p.signature_verification_algorithms = sized_rsa::algorithms(p.signature_verification_algorithms);
    Arc::new(p)
}

#[cfg(any(target_arch = "wasm32", test))]
mod sized_rsa {
    //! RSA signature verification as rustls-rustcrypto does it (the rsa
    //! crate), with ring's key sizes: a modulus of 2048 to 8192 bits.
    use rsa::pkcs1::der::Decode;
    use rsa::{pkcs1v15, pss, BigUint, RsaPublicKey};
    use rustls::crypto::WebPkiSupportedAlgorithms;
    use rustls::pki_types::{alg_id, AlgorithmIdentifier, InvalidSignature, SignatureVerificationAlgorithm};
    use rustls::SignatureScheme;
    use sha2::{Sha256, Sha384, Sha512};
    use signature::Verifier;

    pub const MIN_BITS: usize = 2048;
    pub const MAX_BITS: usize = 8192;

    /// The key, if its modulus is MIN_BITS..=MAX_BITS.
    fn key(der: &[u8]) -> Result<RsaPublicKey, InvalidSignature> {
        let k = rsa::pkcs1::RsaPublicKey::from_der(der).map_err(|_| InvalidSignature)?;
        let n = BigUint::from_bytes_be(k.modulus.as_bytes());
        if !(MIN_BITS..=MAX_BITS).contains(&n.bits()) { return Err(InvalidSignature); }
        let e = BigUint::from_bytes_be(k.public_exponent.as_bytes());
        RsaPublicKey::new_with_max_size(n, e, MAX_BITS).map_err(|_| InvalidSignature)
    }

    macro_rules! sized {
        ($name:ident, $sig_alg:expr, $vk:ty, $sig:ty) => {
            #[derive(Debug)]
            struct $name;
            impl SignatureVerificationAlgorithm for $name {
                fn public_key_alg_id(&self) -> AlgorithmIdentifier { alg_id::RSA_ENCRYPTION }
                fn signature_alg_id(&self) -> AlgorithmIdentifier { $sig_alg }
                fn verify_signature(&self, public_key: &[u8], message: &[u8], signature: &[u8]) -> Result<(), InvalidSignature> {
                    let s = <$sig>::try_from(signature).map_err(|_| InvalidSignature)?;
                    <$vk>::new(key(public_key)?).verify(message, &s).map_err(|_| InvalidSignature)
                }
            }
        };
    }
    sized!(Pkcs1Sha256, alg_id::RSA_PKCS1_SHA256, pkcs1v15::VerifyingKey<Sha256>, pkcs1v15::Signature);
    sized!(Pkcs1Sha384, alg_id::RSA_PKCS1_SHA384, pkcs1v15::VerifyingKey<Sha384>, pkcs1v15::Signature);
    sized!(Pkcs1Sha512, alg_id::RSA_PKCS1_SHA512, pkcs1v15::VerifyingKey<Sha512>, pkcs1v15::Signature);
    sized!(PssSha256, alg_id::RSA_PSS_SHA256, pss::VerifyingKey<Sha256>, pss::Signature);
    sized!(PssSha384, alg_id::RSA_PSS_SHA384, pss::VerifyingKey<Sha384>, pss::Signature);
    sized!(PssSha512, alg_id::RSA_PSS_SHA512, pss::VerifyingKey<Sha512>, pss::Signature);

    const RSA: [(SignatureScheme, &dyn SignatureVerificationAlgorithm); 6] = [
        (SignatureScheme::RSA_PKCS1_SHA256, &Pkcs1Sha256), (SignatureScheme::RSA_PKCS1_SHA384, &Pkcs1Sha384),
        (SignatureScheme::RSA_PKCS1_SHA512, &Pkcs1Sha512), (SignatureScheme::RSA_PSS_SHA256, &PssSha256),
        (SignatureScheme::RSA_PSS_SHA384, &PssSha384), (SignatureScheme::RSA_PSS_SHA512, &PssSha512),
    ];

    /// `base` with every RSA verifier replaced by its sized one.
    pub fn algorithms(base: WebPkiSupportedAlgorithms) -> WebPkiSupportedAlgorithms {
        static MADE: std::sync::OnceLock<WebPkiSupportedAlgorithms> = std::sync::OnceLock::new();
        *MADE.get_or_init(|| {
            let is_rsa = |a: &&dyn SignatureVerificationAlgorithm| a.public_key_alg_id() == alg_id::RSA_ENCRYPTION;
            let mut all: Vec<&'static dyn SignatureVerificationAlgorithm> = base.all.iter().copied().filter(|a| !is_rsa(a)).collect();
            all.extend(RSA.iter().map(|r| r.1));
            let mapping: Vec<(SignatureScheme, &'static [&'static dyn SignatureVerificationAlgorithm])> = base.mapping.iter().map(|&(scheme, algs)| {
                match RSA.iter().find(|r| r.0 == scheme) {
                    Some(r) => (scheme, &*Box::leak(vec![r.1].into_boxed_slice())),
                    None => (scheme, algs),
                }
            }).collect();
            WebPkiSupportedAlgorithms { all: Box::leak(all.into_boxed_slice()), mapping: Box::leak(mapping.into_boxed_slice()) }
        })
    }
}

/// Pinned certificates by host name (lower case). Shared: a clone sees
/// pins added later (the web page adds them after the modem is built).
#[derive(Clone, Debug, Default)]
pub struct Pins(Arc<std::sync::RwLock<HashMap<String, Vec<CertificateDer<'static>>>>>);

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
        self.0.write().unwrap().entry(host.to_ascii_lowercase()).or_default().push(cert);
    }

    /// Parse `host=path` and read the file.
    pub fn add_arg(&mut self, arg: &str) -> Result<(), String> {
        let (host, path) = arg.split_once('=').ok_or_else(|| format!("pin {arg:?}: want host=cert.pem"))?;
        let pem = std::fs::read(path).map_err(|e| format!("pin {path}: {e}"))?;
        self.add_pem(host, &pem)
    }

    /// A pin is set for `host`.
    pub fn has(&self, host: &str) -> bool {
        self.0.read().unwrap().contains_key(&host.to_ascii_lowercase())
    }

    fn get(&self, host: &str) -> Option<Vec<CertificateDer<'static>>> {
        self.0.read().unwrap().get(&host.to_ascii_lowercase()).cloned()
    }
}

#[derive(Debug)]
struct Verifier {
    roots: Arc<WebPkiServerVerifier>,
    pins: Pins,
    check: bool,
    provider: Arc<CryptoProvider>,
    /// Which way this connection's server was trusted, once it was.
    seen: Arc<std::sync::Mutex<Option<TrustBasis>>>,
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
        let saw = |b| { *self.seen.lock().unwrap() = Some(b); };
        if !self.check {
            saw(TrustBasis::Unchecked);
            return Ok(ServerCertVerified::assertion());
        }
        if let Some(pinned) = self.pins.get(&name_of(server_name)) {
            return if pinned.iter().any(|p| p.as_ref() == end_entity.as_ref()) {
                saw(TrustBasis::Pin);
                Ok(ServerCertVerified::assertion())
            } else {
                Err(rustls::Error::General("not the certificate pinned for this host".into()))
            };
        }
        let ok = self.roots.verify_server_cert(end_entity, intermediates, server_name, ocsp, now)?;
        saw(TrustBasis::Roots);
        Ok(ok)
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
        Trust::with_provider(roots, pins, provider())
    }

    /// And another provider (the tests run the desktop's pins against the
    /// web's provider too: the same roots, pins and failures).
    pub fn with_provider(roots: rustls::RootCertStore, pins: Pins, provider: Arc<CryptoProvider>) -> Trust {
        let roots = WebPkiServerVerifier::builder_with_provider(Arc::new(roots), provider.clone()).build().expect("a root store");
        Trust { roots, pins, provider }
    }

    /// A connection's config, and the cell its verifier records how the
    /// server was trusted in. No session resumption: every call's server
    /// is checked afresh, so every call has a basis to log.
    fn client(&self, check: bool) -> (Arc<ClientConfig>, Arc<std::sync::Mutex<Option<TrustBasis>>>) {
        let seen = Arc::new(std::sync::Mutex::new(None));
        let v = Verifier { roots: self.roots.clone(), pins: self.pins.clone(), check, provider: self.provider.clone(), seen: seen.clone() };
        let mut cfg = ClientConfig::builder_with_provider(self.provider.clone())
            .with_safe_default_protocol_versions().expect("the provider's protocols")
            .dangerous().with_custom_certificate_verifier(Arc::new(v))
            .with_no_client_auth();
        cfg.resumption = rustls::client::Resumption::disabled();
        (Arc::new(cfg), seen)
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
    /// How this connection's server was trusted (the verifier's record).
    seen: Arc<std::sync::Mutex<Option<TrustBasis>>>,
}

impl<T: Transport> Tls<T> {
    pub fn new(inner: T, trust: Trust) -> Self {
        Tls { inner, trust, mode: Mode::Plain, ready: Default::default(), announced: false, addr: None, seen: Default::default() }
    }

    fn begin(&mut self, host: &str, check: bool) -> Result<(), String> {
        let name = ServerName::try_from(host.to_string()).map_err(|_| format!("{host}: not a host name for TLS"))?;
        let (cfg, seen) = self.trust.client(check);
        self.seen = seen;
        let conn = ClientConnection::new(cfg, name).map_err(|e| e.to_string())?;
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
            // A handshake can't finish unverified, so the verifier said how.
            let basis = self.seen.lock().unwrap().unwrap_or(TrustBasis::Unchecked);
            self.ready.push_back(Event::Trusted(basis));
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

    fn fetch(&mut self, url: &str, req: &super::https::Request) -> bool {
        matches!(self.mode, Mode::Plain) && self.inner.fetch(url, req)
    }

    fn start_tls(&mut self, host: &str, verify: bool) -> bool {
        if !matches!(self.mode, Mode::Plain) { return false; }
        // Plaintext not yet handed over goes too (mailbox #9 R2).
        self.ready.retain(|e| !matches!(e, Event::Data(_)));
        if let Err(why) = self.begin(host, verify) { self.ready.push_back(Event::Failed(Failure::Failed(why))); }
        true
    }
}

#[cfg(test)]
mod tests {
    #![cfg(not(target_arch = "wasm32"))]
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
        let _ = port;
        Policy::default()
    }

    /// The next event but a TLS call's Trusted (see `trusted`).
    fn wait(t: &mut impl Transport) -> Option<Event> {
        trusted(t).1
    }

    /// The next event but Trusted, and the Trusted basis seen before it.
    fn trusted(t: &mut impl Transport) -> (Option<TrustBasis>, Option<Event>) {
        let mut basis = None;
        let end = Instant::now() + Duration::from_secs(5);
        while Instant::now() < end {
            match t.poll() {
                Some(Event::Trusted(b)) => basis = Some(b),
                Some(e) => return (basis, Some(e)),
                None => std::thread::sleep(Duration::from_millis(2)),
            }
        }
        (basis, None)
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
        let (basis, e) = trusted(&mut t);
        assert!(matches!(e, Some(Event::Connected(Some(_)))));
        assert_eq!(basis, Some(TrustBasis::Pin), "trusted by its pin");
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
        let (basis, e) = trusted(&mut t);
        assert!(matches!(e, Some(Event::Connected(Some(_)))));
        assert_eq!(basis, Some(TrustBasis::Unchecked));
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
        let (basis, e) = trusted(&mut t);
        assert!(matches!(e, Some(Event::Connected(Some(_)))));
        assert_eq!(basis, Some(TrustBasis::Roots), "checked against the roots");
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

    /// #L3: the web's provider (rustls-rustcrypto) checks certificates as
    /// the desktop's (ring) does: the same roots and pins, the same
    /// answers, against the same servers. Run natively, the provider
    /// passed in.
    #[test]
    fn the_web_provider_checks_as_the_desktops_does() {
        let roots = || rustls::RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() };
        let (cert, key, issuer) = self_signed(true);
        let ca_port = tls_echo(server_cfg(vec![cert.der().clone()], &key), false);
        let leaf_key = rcgen::KeyPair::generate().unwrap();
        let leaf = rcgen::CertificateParams::new(vec!["localhost".into()]).unwrap().signed_by(&leaf_key, &issuer).unwrap();
        let leaf_port = tls_echo(server_cfg(vec![leaf.der().clone(), cert.der().clone()], &leaf_key), false);
        let mut answers = Vec::new();
        for (name, p) in [("ring", Arc::new(rustls::crypto::ring::default_provider())), ("web", web_provider())] {
            let dial = |port: u16, pins: Pins, verify: bool| -> String {
                let mut t = Tls::new(Tcp::new(allow(port)), Trust::with_provider(roots(), pins, p.clone()));
                t.dial(&tls_target(port, verify));
                match wait(&mut t) {
                    Some(Event::Connected(_)) => {
                        t.send(b"ping");
                        match wait(&mut t) { Some(Event::Data(d)) => String::from_utf8_lossy(&d).into_owned(), e => format!("{e:?}") }
                    }
                    Some(Event::Failed(Failure::Failed(why))) => why,
                    e => format!("{e:?}"),
                }
            };
            let got = [
                dial(ca_port, pinned(&cert), true),
                dial(ca_port, Pins::default(), true),
                dial(ca_port, Pins::default(), false),
                dial(leaf_port, pinned(&cert), true),
            ];
            assert_eq!(got[0], "ping", "{name}: pinned");
            assert!(got[1].starts_with("certificate:"), "{name}: refused, with a certificate reason: {}", got[1]);
            assert_eq!(got[2], "ping", "{name}: CERT_NONE");
            assert!(got[3].contains("pinned"), "{name}: a leaf the pin signed: {}", got[3]);
            answers.push(got);
        }
        assert_eq!(answers[0], answers[1], "the same answers from both providers");
    }

    /// The web's path, natively: the modem, TLS on the web's provider,
    /// the page's pipe; the test plays the page and the relay (bytes
    /// between the pipe and a TCP socket to a localhost TLS server). The
    /// carrier sees a ClientHello first, never the request.
    #[test]
    fn tls_over_the_pages_pipe() {
        use crate::modem::{pipe::pipe, Modem};
        use crate::scc::Scc;
        let (cert, key, _) = self_signed(false);
        let port = tls_echo(server_cfg(vec![cert.der().clone()], &key), false);
        let (p, host) = pipe();
        let roots = rustls::RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() };
        let trust = Trust::with_provider(roots, pinned(&cert), web_provider());
        let mut m = Modem::new(Box::new(Tls::new(p, trust)));
        let mut scc = Scc::new();
        let (mut now, mut got) = (0u64, Vec::new());
        let mut sock: Option<(u64, std::net::TcpStream)> = None;
        let mut first: Option<u8> = None;
        for b in format!("ATE0\rATDT tls://localhost:{port}\r").bytes() { scc.a.tx.push(b); now += crate::timing::TICKS_LINE * 20; m.step(&mut scc.a, now); }
        let start = Instant::now();
        let mut sent = false;
        while !String::from_utf8_lossy(&got).contains("pong") {
            assert!(start.elapsed() < Duration::from_secs(10), "{:?}", String::from_utf8_lossy(&got));
            // The page: take a dial (a plain TCP one: TLS is the core's).
            if let Some((id, t)) = host.take_dial() {
                assert_eq!((t.scheme, t.port), (Scheme::Tcp, port));
                let s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
                s.set_nonblocking(true).unwrap();
                host.connected(id, &s.peer_addr().unwrap().to_string());
                sock = Some((id, s));
            }
            if let Some((id, s)) = sock.as_mut() {
                let out = host.take_out(*id);
                if !out.is_empty() {
                    first.get_or_insert(out[0]);
                    s.set_nonblocking(false).unwrap();
                    s.write_all(&out).unwrap();
                    s.set_nonblocking(true).unwrap();
                }
                let mut b = [0u8; 4096];
                if let Ok(n) = s.read(&mut b) { if n > 0 { host.data(*id, &b[..n]); } }
            }
            if !sent && String::from_utf8_lossy(&got).contains("CONNECT") {
                for b in b"pong" { scc.a.tx.push(*b); }
                sent = true;
            }
            now += crate::timing::TICKS_LINE * 20;
            m.step(&mut scc.a, now);
            while let Some(b) = scc.a.rx.pop_front() { got.push(b); }
            std::thread::sleep(Duration::from_micros(300));
        }
        assert_eq!(first, Some(0x16), "the carrier's first byte: a TLS handshake record");
        assert!(m.log()[0].addr.as_deref() == Some(&format!("127.0.0.1:{port}")[..]));
    }

    /// A transport that counts what it's asked to send (the carrier).
    struct Count<T: Transport> { inner: T, sends: Arc<std::sync::Mutex<Vec<usize>>> }
    impl<T: Transport> Transport for Count<T> {
        fn dial(&mut self, t: &Target) { self.inner.dial(t) }
        fn send(&mut self, b: &[u8]) { self.sends.lock().unwrap().push(b.len()); self.inner.send(b) }
        fn poll(&mut self) -> Option<Event> { self.inner.poll() }
        fn close(&mut self) { self.inner.close() }
    }

    /// The guest's bytes go out in a few records, not one a byte (lead:
    /// bandwidth, and keystroke timing on the wire). The guest writes 400
    /// bytes through the SCC at 57,600 baud; the carrier sees them in a
    /// handful of sends, each a record or two.
    #[test]
    fn the_guests_bytes_go_out_batched() {
        use crate::modem::Modem;
        use crate::scc::Scc;
        let (cert, key, _) = self_signed(false);
        let port = tls_echo(server_cfg(vec![cert.der().clone()], &key), false);
        let sends = Arc::new(std::sync::Mutex::new(Vec::new()));
        let carrier = Count { inner: Tcp::new(allow(port)), sends: sends.clone() };
        let mut m = Modem::new(Box::new(Tls::new(carrier, Trust::new(pinned(&cert)))));
        let mut scc = Scc::new();
        for (reg, v) in [(4, 0x44), (11, 0x50), (12, 0), (13, 0), (14, 0x01)] { scc.write(1, reg); scc.write(1, v); }
        let (mut now, mut got) = (0u64, Vec::new());
        let mut step = |scc: &mut Scc, m: &mut Modem, got: &mut Vec<u8>| {
            now += crate::timing::TICKS_LINE;
            scc.advance(crate::timing::TICKS_LINE);
            m.step(&mut scc.a, now);
            while let Some(b) = scc.a.rx.pop_front() { got.push(b); }
        };
        for b in format!("ATE0\rATDT tls://localhost:{port}\r").bytes() { scc.a.tx.push(b); step(&mut scc, &mut m, &mut got); }
        let start = Instant::now();
        while !(String::from_utf8_lossy(&got).contains("CONNECT") && got.ends_with(b"\r\n")) {
            assert!(start.elapsed() < Duration::from_secs(5));
            step(&mut scc, &mut m, &mut got);
            std::thread::sleep(Duration::from_micros(50));
        }
        let before = sends.lock().unwrap().len();
        // The guest's 400 bytes, through the SCC's transmitter (paced).
        let data: Vec<u8> = (0..400u32).map(|i| b'a' + (i % 26) as u8).collect();
        let mut i = 0;
        got.clear();
        let start = Instant::now();
        while got.len() < 400 {
            assert!(start.elapsed() < Duration::from_secs(10), "{} of 400 back", got.len());
            if i < data.len() && { scc.write(1, 0); scc.read(1) & 0x04 != 0 } { scc.write(3, data[i]); i += 1; }
            step(&mut scc, &mut m, &mut got);
            if i == data.len() { std::thread::sleep(Duration::from_micros(50)); }
        }
        assert_eq!(got, data, "the echo, whole");
        let after: Vec<usize> = sends.lock().unwrap()[before..].to_vec();
        let wire: usize = after.iter().sum();
        eprintln!("400 bytes went out in {} sends, {wire} bytes on the wire", after.len());
        assert!(after.len() <= 8, "{} sends: {after:?}", after.len());
        assert!(wire < 400 + 8 * 40, "{wire} bytes on the wire for 400");
    }

    /// An RSA-`bits` CA and a P-256 leaf for localhost it signed, made by
    /// openssl (ring can't sign with RSA-1024): (CA, leaf, leaf key), DER.
    fn openssl_chain(bits: u32) -> Option<(CertificateDer<'static>, CertificateDer<'static>, Vec<u8>)> {
        use std::process::Command;
        let dir = std::env::temp_dir().join(format!("hc-rsa{bits}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).ok()?;
        let p = |n: &str| dir.join(n).to_string_lossy().into_owned();
        let run = |args: &[&str]| Command::new("openssl").args(args).output().ok().filter(|o| o.status.success()).map(|_| ());
        std::fs::write(p("ext"), "subjectAltName=DNS:localhost\nbasicConstraints=CA:FALSE\n").ok()?;
        run(&["req", "-x509", "-newkey", &format!("rsa:{bits}"), "-nodes", "-keyout", &p("ca.key"), "-out", &p("ca.pem"), "-days", "2", "-subj", "/CN=test CA",
            "-addext", "basicConstraints=critical,CA:TRUE", "-addext", "keyUsage=critical,keyCertSign"])?;
        run(&["genpkey", "-algorithm", "EC", "-pkeyopt", "ec_paramgen_curve:P-256", "-out", &p("leaf.key")])?;
        run(&["req", "-new", "-key", &p("leaf.key"), "-out", &p("leaf.csr"), "-subj", "/CN=localhost"])?;
        run(&["x509", "-req", "-in", &p("leaf.csr"), "-CA", &p("ca.pem"), "-CAkey", &p("ca.key"), "-CAcreateserial", "-out", &p("leaf.pem"), "-days", "2", "-sha256", "-extfile", &p("ext")])?;
        run(&["pkcs8", "-topk8", "-nocrypt", "-in", &p("leaf.key"), "-outform", "DER", "-out", &p("leaf.der")])?;
        use rustls::pki_types::pem::PemObject;
        let ca = CertificateDer::from_pem_file(p("ca.pem")).ok()?;
        let leaf = CertificateDer::from_pem_file(p("leaf.pem")).ok()?;
        let key = std::fs::read(p("leaf.der")).ok()?;
        let _ = std::fs::remove_dir_all(&dir);
        Some((ca, leaf, key))
    }

    /// Audit F2: the web's provider takes the RSA key sizes the desktop's
    /// does, 2048 to 8192 bits (rustls-rustcrypto took RSA-1024 and refused
    /// RSA-4608). Each chain against both providers: the same answers.
    #[test]
    fn rsa_key_sizes_are_the_same_on_both_providers() {
        if std::process::Command::new("openssl").arg("version").output().is_err() {
            return crate::machine::gate_missing("openssl (to make RSA test chains)");
        }
        for (bits, want) in [(1024, false), (2048, true), (4608, true)] {
            let (ca, leaf, key) = openssl_chain(bits).expect("openssl made the chain");
            let key = rustls::pki_types::PrivateKeyDer::try_from(key).unwrap();
            let cfg = Arc::new(rustls::ServerConfig::builder_with_provider(provider()).with_safe_default_protocol_versions().unwrap()
                .with_no_client_auth().with_single_cert(vec![leaf, ca.clone()], key).unwrap());
            let port = tls_echo(cfg, false);
            for (name, p) in [("ring", provider()), ("web", web_provider())] {
                let mut roots = rustls::RootCertStore::empty();
                roots.add(ca.clone()).unwrap();
                let mut t = Tls::new(Tcp::new(allow(port)), Trust::with_provider(roots, Pins::default(), p));
                t.dial(&tls_target(port, true));
                let got = wait(&mut t);
                assert_eq!(matches!(got, Some(Event::Connected(_))), want, "RSA-{bits} CA, {name}: {got:?}");
            }
        }
    }

    /// The trust boundary, held to it (the verifier's proof, kept): on the
    /// web's path (Tls over the page's Pipe), the bytes the page and the
    /// relay carry never hold the guest's plaintext, while the server
    /// decrypts it; a plain call is the control, the canary in the clear.
    /// No sockets: the test is the relay and an in-memory rustls server.
    /// Both providers, as the parity table runs them.
    #[test]
    fn the_carrier_never_sees_the_guests_plaintext() {
        use crate::modem::pipe::pipe;
        const CANARY: &[u8] = b"CANARY-plaintext-7f3a";
        let (cert, key, _) = self_signed(false);
        let scfg = server_cfg(vec![cert.der().clone()], &key);
        let roots = || rustls::RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() };
        for (name, p) in [("ring", provider()), ("web", web_provider())] {
            for tls in [true, false] {
                let (carrier, host) = pipe();
                let mut t = Tls::new(carrier, Trust::with_provider(roots(), pinned(&cert), p.clone()));
                t.dial(&Target { scheme: if tls { Scheme::Tls } else { Scheme::Tcp }, ..tls_target(443, true) });
                let (id, _) = host.take_dial().unwrap();
                host.connected(id, "");
                let mut server = rustls::ServerConnection::new(scfg.clone()).unwrap();
                let (mut wire, mut heard) = (Vec::new(), Vec::new());
                let mut up = false;
                for _ in 0..200 {
                    while let Some(e) = t.poll() { if matches!(e, Event::Connected(_)) { up = true; } }
                    let out = host.take_out(id);
                    wire.extend_from_slice(&out);
                    if tls {
                        let mut rd = &out[..];
                        while !rd.is_empty() { server.read_tls(&mut rd).unwrap(); }
                        server.process_new_packets().unwrap();
                        let mut b = [0u8; 256];
                        while let Ok(n) = server.reader().read(&mut b) { if n == 0 { break; } heard.extend_from_slice(&b[..n]); }
                        let mut back = Vec::new();
                        while server.wants_write() { server.write_tls(&mut back).unwrap(); }
                        if !back.is_empty() { host.data(id, &back); }
                    } else {
                        heard.extend_from_slice(&out);
                    }
                    if up && heard.is_empty() && !wire.windows(CANARY.len()).any(|w| w == CANARY) { t.send(CANARY); }
                    if heard.windows(CANARY.len()).any(|w| w == CANARY) { break; }
                }
                assert!(up, "{name} tls={tls}: the call came up");
                assert!(heard.windows(CANARY.len()).any(|w| w == CANARY), "{name} tls={tls}: the server got the guest's words");
                let in_clear = wire.windows(CANARY.len()).any(|w| w == CANARY);
                assert_eq!(in_clear, !tls, "{name}: tls={tls}: the canary on the carrier's wire");
            }
        }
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
