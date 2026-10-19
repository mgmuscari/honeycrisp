//! honeycrisp-relay: a WebSocket-to-TCP pipe for the web build's modem
//! (design honeycrisp-modem, Part 2 and Decision 1). Pages can't open
//! TCP, so the page's modem dials through this, run by the user beside
//! the browser. It's deliberately dumb: one TCP connection per socket,
//! bytes both ways, no TLS of the guest's (that happens in the WASM, so
//! for a tls:// dial this only ever carries ciphertext).
//!
//! The protocol: the page opens the WebSocket, then sends one text frame,
//! `{"token": "...", "host": "...", "port": n}`. The relay answers with
//! a text frame, `{"ok": true, "addr": "ip:port"}` once the TCP connection
//! is up (the address it reached: the page's log records it), or
//! `{"error": kind, "detail": "..."}` and closes. Kinds: `token`, `busy`,
//! `denied`, `refused`, `failed`, `protocol`. A hello with `"probe": true`
//! in place of host and port only checks the token (`{"ok": true,
//! "probe": true}`), for the page's Test button. After `ok`, binary frames
//! carry the bytes; a close either side closes the other.
//!
//! The safety rules:
//! - every connection presents the token (32 random bytes, hex) in that
//!   first frame, not in the URL, which ends up in logs; it's compared in
//!   constant time and never logged;
//! - it binds 127.0.0.1 by default; any other bind needs TLS (`wss://`,
//!   a configured certificate) and a host:port allowlist, or it won't start;
//! - a browser's Origin must be a local page or a listed one;
//! - destinations go through the modem's own policy (no private addresses
//!   unless allowed), checked on the resolved address;
//! - limits: connections at once, message size, the hello's deadline.

use std::io::{Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use tungstenite::handshake::server::{ErrorResponse, Request, Response};
use tungstenite::protocol::WebSocketConfig;
use tungstenite::{Message, WebSocket};

use crate::modem::policy::Policy;
use crate::modem::Failure;

/// The default port: the CPU's number.
pub const DEFAULT_PORT: u16 = 6502;
/// The published page's origin, allowed by default.
pub const PUBLISHED_ORIGIN: &str = "https://esoterica.ontologi.social";
/// The largest WebSocket message (and frame) accepted.
pub const MAX_MESSAGE: usize = 64 * 1024;
/// How long the page has to send its hello.
const HELLO_WAIT: Duration = Duration::from_secs(10);
/// How long a dial may take.
const CONNECT_WAIT: Duration = Duration::from_secs(15);
/// The pump's poll interval on each side.
const POLL: Duration = Duration::from_millis(10);

pub struct Config {
    pub bind: SocketAddr,
    pub token: String,
    /// `wss://`: the relay's certificate. Required off localhost.
    pub tls: Option<Arc<rustls::ServerConfig>>,
    /// Browser origins allowed besides local pages.
    pub origins: Vec<String>,
    /// host:port destinations; required off localhost, and then the only
    /// ones allowed. None: any (the policy still applies).
    pub dests: Option<Vec<(String, u16)>>,
    pub policy: Policy,
    pub max_conns: usize,
    /// How long a socket has, from its accept, to finish the WebSocket
    /// upgrade and send its hello: one deadline, not per read (audit F1).
    pub hello_wait: Duration,
    /// Sockets at once that haven't said hello yet (audit F1).
    pub max_pending: usize,
}

impl Config {
    /// A localhost relay with this token and nothing else configured.
    pub fn local(token: &str) -> Config {
        Config {
            bind: SocketAddr::from(([127, 0, 0, 1], DEFAULT_PORT)),
            token: token.to_string(),
            tls: None,
            origins: vec![PUBLISHED_ORIGIN.to_string()],
            dests: None,
            policy: Policy::default(),
            max_conns: 8,
            hello_wait: HELLO_WAIT,
            max_pending: 16,
        }
    }

    /// The rules a configuration must meet before the relay starts.
    pub fn validate(&self) -> Result<(), String> {
        if self.token.len() < 32 { return Err("the token is too short (want 32+ characters)".into()); }
        if !self.bind.ip().is_loopback() {
            if self.tls.is_none() {
                return Err(format!("binding {} (not localhost) needs TLS: give --cert and --key, so the token never crosses a network in the clear", self.bind));
            }
            if self.dests.as_ref().is_none_or(|d| d.is_empty()) {
                return Err(format!("binding {} (not localhost) needs an allowlist of host:port destinations (--allow)", self.bind));
            }
        }
        if self.max_conns == 0 { return Err("max connections must be at least 1".into()); }
        Ok(())
    }
}

/// A new token: 32 random bytes as hex.
pub fn new_token() -> std::io::Result<String> {
    let mut b = [0u8; 32];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut b)?;
    Ok(b.iter().map(|x| format!("{x:02x}")).collect())
}

/// Where the token lives: beside the launcher's settings.
pub fn token_path() -> std::path::PathBuf {
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from).unwrap_or_else(|| ".".into());
    home.join("Library/Application Support/Honeycrisp/relay-token")
}

/// The token in `path`, made (owner-only) at first run.
pub fn load_or_create_token(path: &std::path::Path) -> Result<String, String> {
    if let Ok(t) = std::fs::read_to_string(path) {
        let t = t.trim().to_string();
        if t.len() >= 32 { return Ok(t); }
    }
    if let Some(dir) = path.parent() { std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?; }
    let t = new_token().map_err(|e| format!("random: {e}"))?;
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    { use std::os::unix::fs::OpenOptionsExt; opts.mode(0o600); }
    let mut f = opts.open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    f.write_all(t.as_bytes()).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(t)
}

/// Parse `host:port` destinations, comma- or space-separated.
pub fn parse_dests(list: &str) -> Result<Vec<(String, u16)>, String> {
    list.split([',', ' ']).filter(|s| !s.is_empty()).map(|s| {
        let t = crate::modem::Target::parse(s).filter(|t| t.scheme == crate::modem::Scheme::Tcp && s.contains(':'))
            .ok_or_else(|| format!("allow entry {s:?}: want host:port"))?;
        Ok((t.host.to_ascii_lowercase(), t.port))
    }).collect()
}

/// Load a PEM certificate chain and key into a server config.
pub fn tls_config(cert_pem: &[u8], key_pem: &[u8]) -> Result<Arc<rustls::ServerConfig>, String> {
    use rustls::pki_types::pem::PemObject;
    use rustls::pki_types::{CertificateDer, PrivateKeyDer};
    let certs: Vec<CertificateDer<'static>> = CertificateDer::pem_slice_iter(cert_pem).collect::<Result<_, _>>().map_err(|e| format!("certificate: {e:?}"))?;
    if certs.is_empty() { return Err("certificate: no CERTIFICATE in the file".into()); }
    let key = PrivateKeyDer::from_pem_slice(key_pem).map_err(|e| format!("key: {e:?}"))?;
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let cfg = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions().map_err(|e| e.to_string())?
        .with_no_client_auth()
        .with_single_cert(certs, key).map_err(|e| format!("certificate and key: {e}"))?;
    Ok(Arc::new(cfg))
}

/// A local page (any port), or one of the listed origins.
fn origin_ok(origin: &str, listed: &[String]) -> bool {
    let local = ["http://localhost", "https://localhost", "http://127.0.0.1", "https://127.0.0.1", "http://[::1]", "https://[::1]"];
    if local.iter().any(|l| origin.strip_prefix(l).is_some_and(|rest| rest.is_empty() || rest.starts_with(':'))) { return true; }
    listed.iter().any(|o| o.trim_end_matches('/') == origin)
}

fn same_token(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// The page's end: plain on localhost, TLS otherwise.
enum Kind {
    Plain(TcpStream),
    Tls(Box<rustls::StreamOwned<rustls::ServerConnection, TcpStream>>),
}

/// The page's end, and the deadline its reads keep until the hello is in
/// (audit F1: a read timeout restarts at every byte or Ping; this doesn't).
struct Conn {
    kind: Kind,
    deadline: Option<Instant>,
}

impl Conn {
    fn tcp(&self) -> &TcpStream {
        match &self.kind {
            Kind::Plain(s) => s,
            Kind::Tls(s) => &s.sock,
        }
    }
}

impl Read for Conn {
    fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
        if let Some(d) = self.deadline {
            let left = d.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(std::io::Error::new(std::io::ErrorKind::TimedOut, "the hello's deadline passed"));
            }
            self.tcp().set_read_timeout(Some(left))?;
        }
        match &mut self.kind { Kind::Plain(s) => s.read(b), Kind::Tls(s) => s.read(b) }
    }
}

impl Write for Conn {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        match &mut self.kind { Kind::Plain(s) => s.write(b), Kind::Tls(s) => s.write(b) }
    }
    fn flush(&mut self) -> std::io::Result<()> {
        match &mut self.kind { Kind::Plain(s) => s.flush(), Kind::Tls(s) => s.flush() }
    }
}

fn would_block(e: &std::io::Error) -> bool {
    matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut)
}

/// Accept connections forever, a thread each. Sockets that haven't said
/// hello yet are capped (max_pending): past it, a new one is closed at once.
pub fn serve(listener: TcpListener, cfg: Arc<Config>) {
    let active = Arc::new(AtomicUsize::new(0));
    let pending = Arc::new(AtomicUsize::new(0));
    for s in listener.incoming() {
        let Ok(s) = s else { continue };
        if pending.fetch_add(1, Ordering::SeqCst) >= cfg.max_pending {
            pending.fetch_sub(1, Ordering::SeqCst);
            let _ = s.shutdown(std::net::Shutdown::Both);
            continue;
        }
        let (cfg, active, pending) = (cfg.clone(), active.clone(), pending.clone());
        std::thread::spawn(move || {
            let peer = s.peer_addr().map(|a| a.to_string()).unwrap_or_default();
            let waiting = Waiting(Some(&pending));
            if let Err(e) = handle(s, &cfg, &active, waiting) { eprintln!("relay: {peer}: {e}"); }
        });
    }
}

/// A socket counted as waiting for its hello, until `done` or dropped.
pub struct Waiting<'a>(Option<&'a AtomicUsize>);

impl Waiting<'_> {
    fn done(&mut self) {
        if let Some(p) = self.0.take() { p.fetch_sub(1, Ordering::SeqCst); }
    }
}

impl Drop for Waiting<'_> {
    fn drop(&mut self) {
        self.done();
    }
}

/// Counts a connection in, and out when dropped.
struct Slot<'a>(&'a AtomicUsize);

impl Drop for Slot<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

fn refuse(ws: &mut WebSocket<Conn>, kind: &str, detail: &str) -> String {
    let body = serde_json::json!({"error": kind, "detail": detail}).to_string();
    let _ = ws.send(Message::text(body));
    let _ = ws.close(None);
    let _ = ws.flush();
    format!("{kind}: {detail}")
}

/// One page connection, from the handshake to the close.
pub fn handle(stream: TcpStream, cfg: &Config, active: &AtomicUsize, mut waiting: Waiting) -> Result<(), String> {
    // One deadline from here for the TLS, the upgrade and the hello.
    let deadline = Instant::now() + cfg.hello_wait;
    let _ = stream.set_nodelay(true);
    let kind = match &cfg.tls {
        Some(tls) => {
            let sc = rustls::ServerConnection::new(tls.clone()).map_err(|e| e.to_string())?;
            Kind::Tls(Box::new(rustls::StreamOwned::new(sc, stream)))
        }
        None => Kind::Plain(stream),
    };
    let conn = Conn { kind, deadline: Some(deadline) };
    let origins = &cfg.origins;
    let check = |req: &Request, resp: Response| -> Result<Response, ErrorResponse> {
        match req.headers().get("origin").map(|o| o.to_str().unwrap_or("?")) {
            Some(o) if !origin_ok(o, origins) => {
                let mut r = ErrorResponse::new(Some(format!("origin {o} not allowed")));
                *r.status_mut() = tungstenite::http::StatusCode::FORBIDDEN;
                Err(r)
            }
            _ => Ok(resp),
        }
    };
    let wscfg = WebSocketConfig::default().max_message_size(Some(MAX_MESSAGE)).max_frame_size(Some(MAX_MESSAGE));
    let mut ws = tungstenite::accept_hdr_with_config(conn, check, Some(wscfg)).map_err(|e| format!("handshake: {e}"))?;

    // The hello, by the same deadline (Pings don't extend it).
    let hello = loop {
        match ws.read() {
            Ok(Message::Text(t)) => break t.to_string(),
            Ok(Message::Ping(_)) | Ok(Message::Pong(_)) => {}
            Ok(_) => return Err(refuse(&mut ws, "protocol", "the first message must be the hello (text)")),
            Err(e) => return Err(format!("before the hello: {e}")),
        }
    };
    ws.get_mut().deadline = None;
    waiting.done();
    let v: serde_json::Value = serde_json::from_str(&hello).map_err(|_| refuse(&mut ws, "protocol", "the hello isn't JSON"))?;
    let token = v["token"].as_str().unwrap_or("");
    if !same_token(token, &cfg.token) { return Err(refuse(&mut ws, "token", "wrong token")); }
    if v["probe"].as_bool() == Some(true) {
        // The page's "Test relay": the token is right; nothing is dialled.
        let _ = ws.send(Message::text(r#"{"ok":true,"probe":true}"#));
        let _ = ws.close(None);
        let _ = ws.flush();
        return Ok(());
    }
    let host = v["host"].as_str().unwrap_or("").to_ascii_lowercase();
    let port = v["port"].as_u64().filter(|&p| (1..=65535).contains(&p)).map(|p| p as u16);
    let Some(port) = port.filter(|_| !host.is_empty()) else { return Err(refuse(&mut ws, "protocol", "the hello needs host and port")) };
    if active.fetch_add(1, Ordering::SeqCst) >= cfg.max_conns {
        active.fetch_sub(1, Ordering::SeqCst);
        return Err(refuse(&mut ws, "busy", &format!("{} connections already", cfg.max_conns)));
    }
    let _slot = Slot(active);
    if let Some(d) = &cfg.dests {
        if !d.iter().any(|(h, p)| *h == host && *p == port) {
            return Err(refuse(&mut ws, "denied", &format!("{host}:{port} isn't on this relay's allowlist")));
        }
    }
    let (mut tcp, addr) = match crate::modem::tcp::connect(&cfg.policy, &host, port, CONNECT_WAIT) {
        Ok(c) => c,
        Err(Failure::Refused) => return Err(refuse(&mut ws, "refused", &format!("{host}:{port} refused the connection"))),
        Err(Failure::Failed(why)) if why.contains("not allowed") => return Err(refuse(&mut ws, "denied", &why)),
        Err(Failure::Failed(why)) => return Err(refuse(&mut ws, "failed", &why)),
    };
    ws.send(Message::text(serde_json::json!({"ok": true, "addr": addr.to_string()}).to_string())).map_err(|e| e.to_string())?;
    eprintln!("relay: connected to {host}:{port} ({addr})");

    // The pump: each side polled in turn.
    let _ = tcp.set_nodelay(true);
    tcp.set_read_timeout(Some(POLL)).map_err(|e| e.to_string())?;
    ws.get_ref().tcp().set_read_timeout(Some(POLL)).map_err(|e| e.to_string())?;
    let (mut up, mut down) = (0u64, 0u64);
    let mut buf = vec![0u8; 16 * 1024];
    let why = loop {
        match ws.read() {
            Ok(Message::Binary(b)) => {
                up += b.len() as u64;
                if let Err(e) = tcp.write_all(&b) { break format!("host write: {e}"); }
            }
            Ok(Message::Close(_)) => break "page closed".into(),
            Ok(Message::Text(_)) => break refuse(&mut ws, "protocol", "data must be binary frames"),
            Ok(_) => {}
            Err(tungstenite::Error::Io(e)) if would_block(&e) => {}
            Err(e) => break format!("page: {e}"),
        }
        match tcp.read(&mut buf) {
            Ok(0) => {
                let _ = ws.close(None);
                let _ = ws.flush();
                break "host closed".into();
            }
            Ok(n) => {
                down += n as u64;
                if let Err(e) = ws.send(Message::binary(buf[..n].to_vec())) { break format!("page write: {e}"); }
            }
            Err(e) if would_block(&e) => {}
            Err(e) => {
                let _ = ws.close(None);
                let _ = ws.flush();
                break format!("host: {e}");
            }
        }
    };
    let _ = tcp.shutdown(Shutdown::Both);
    eprintln!("relay: {host}:{port} ended ({why}): up {up}, down {down}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    use tungstenite::client::IntoClientRequest;

    const TOKEN: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    /// A localhost echo server; what it saw comes back.
    fn echo_server() -> (u16, Arc<Mutex<Vec<&'static str>>>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let s2 = seen.clone();
        std::thread::spawn(move || {
            for c in l.incoming() {
                let Ok(mut c) = c else { break };
                s2.lock().unwrap().push("accepted");
                let s3 = s2.clone();
                std::thread::spawn(move || {
                    let mut b = [0u8; 1024];
                    loop {
                        match c.read(&mut b) {
                            Ok(0) | Err(_) => { s3.lock().unwrap().push("fin"); break; }
                            Ok(n) => { let _ = c.write_all(&b[..n]); }
                        }
                    }
                });
            }
        });
        (port, seen)
    }

    /// A relay on an ephemeral localhost port.
    fn relay(cfg: Config) -> u16 {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || serve(l, Arc::new(cfg)));
        port
    }

    fn local_cfg(echo: u16) -> Config {
        Config { policy: Policy::parse(&format!("127.0.0.1:{echo}")).unwrap(), ..Config::local(TOKEN) }
    }

    type Client = WebSocket<tungstenite::stream::MaybeTlsStream<TcpStream>>;

    fn open(port: u16, origin: Option<&str>) -> Result<Client, tungstenite::Error> {
        let mut req = format!("ws://127.0.0.1:{port}/").into_client_request().unwrap();
        if let Some(o) = origin { req.headers_mut().insert("Origin", o.parse().unwrap()); }
        let s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        tungstenite::client(req, tungstenite::stream::MaybeTlsStream::Plain(s)).map(|(ws, _)| ws).map_err(|e| match e {
            tungstenite::HandshakeError::Failure(e) => e,
            tungstenite::HandshakeError::Interrupted(_) => tungstenite::Error::ConnectionClosed,
        })
    }

    fn hello<S: Read + Write>(ws: &mut WebSocket<S>, token: &str, host: &str, port: u16) -> serde_json::Value {
        ws.send(Message::text(serde_json::json!({"token": token, "host": host, "port": port}).to_string())).unwrap();
        match ws.read().unwrap() {
            Message::Text(t) => serde_json::from_str(&t).unwrap(),
            m => panic!("{m:?}"),
        }
    }

    fn wait_seen(seen: &Arc<Mutex<Vec<&'static str>>>, what: &str) -> bool {
        let end = Instant::now() + Duration::from_secs(5);
        while Instant::now() < end {
            if seen.lock().unwrap().contains(&what) { return true; }
            std::thread::sleep(Duration::from_millis(5));
        }
        false
    }

    #[test]
    fn relay_pipes_bytes_and_closes_both_ways() {
        let (echo, seen) = echo_server();
        let port = relay(local_cfg(echo));
        let mut ws = open(port, Some("http://localhost:8080")).unwrap();
        assert_eq!(hello(&mut ws, TOKEN, "127.0.0.1", echo), serde_json::json!({"ok": true, "addr": format!("127.0.0.1:{echo}")}), "the address it reached");
        ws.send(Message::binary(b"ping".to_vec())).unwrap();
        assert_eq!(ws.read().unwrap(), Message::binary(b"ping".to_vec()));
        ws.close(None).unwrap();
        while ws.read().is_ok() {}
        assert!(wait_seen(&seen, "fin"), "the host sees the page's close");
    }

    #[test]
    fn relay_refuses_a_wrong_token_before_dialing() {
        let (echo, seen) = echo_server();
        let port = relay(local_cfg(echo));
        let mut ws = open(port, None).unwrap();
        let r = hello(&mut ws, &TOKEN.replace('0', "1"), "127.0.0.1", echo);
        assert_eq!(r["error"], "token");
        let mut ws = open(port, None).unwrap();
        assert_eq!(hello(&mut ws, "", "127.0.0.1", echo)["error"], "token");
        std::thread::sleep(Duration::from_millis(100));
        assert!(seen.lock().unwrap().is_empty(), "no connection was made");
    }

    #[test]
    fn a_probe_checks_the_token_and_dials_nothing() {
        let (echo, seen) = echo_server();
        let port = relay(local_cfg(echo));
        let mut ws = open(port, None).unwrap();
        ws.send(Message::text(serde_json::json!({"token": TOKEN, "probe": true}).to_string())).unwrap();
        assert_eq!(ws.read().unwrap(), Message::text(r#"{"ok":true,"probe":true}"#));
        let mut ws = open(port, None).unwrap();
        ws.send(Message::text(serde_json::json!({"token": "nope", "probe": true}).to_string())).unwrap();
        let Message::Text(t) = ws.read().unwrap() else { panic!() };
        assert!(t.contains(r#""error":"token""#), "{t}");
        std::thread::sleep(Duration::from_millis(100));
        assert!(seen.lock().unwrap().is_empty());
    }

    #[test]
    fn relay_checks_the_origin() {
        let (echo, _) = echo_server();
        let port = relay(local_cfg(echo));
        assert!(open(port, Some("https://evil.example")).is_err());
        assert!(open(port, Some("http://localhost.evil.example")).is_err());
        assert!(open(port, Some(PUBLISHED_ORIGIN)).is_ok());
        assert!(open(port, Some("http://127.0.0.1:5173")).is_ok());
        assert!(open(port, None).is_ok(), "no Origin: not a browser; the token decides");
    }

    #[test]
    fn relay_applies_the_modem_policy_and_its_allowlist() {
        let (echo, seen) = echo_server();
        let port = relay(Config::local(TOKEN)); // no private destinations
        let mut ws = open(port, None).unwrap();
        let r = hello(&mut ws, TOKEN, "127.0.0.1", echo);
        assert_eq!(r["error"], "denied", "{r}");
        // The policy allows all of 127.0.0.1 here, so only the allowlist can deny.
        let (other, other_seen) = echo_server();
        let any_local = Policy::parse("127.0.0.1").unwrap();
        let port = relay(Config { dests: Some(vec![("127.0.0.1".into(), echo)]), policy: any_local, ..Config::local(TOKEN) });
        let mut ws = open(port, None).unwrap();
        let r = hello(&mut ws, TOKEN, "127.0.0.1", other);
        assert_eq!(r["error"], "denied");
        assert!(r["detail"].as_str().unwrap().contains("allowlist"), "{r}");
        std::thread::sleep(Duration::from_millis(100));
        assert!(other_seen.lock().unwrap().is_empty());
        let mut ws = open(port, None).unwrap();
        assert_eq!(hello(&mut ws, TOKEN, "127.0.0.1", echo)["ok"], true);
        assert!(wait_seen(&seen, "accepted"));
    }

    #[test]
    fn relay_limits_connections_and_message_size() {
        let (echo, _) = echo_server();
        let port = relay(Config { max_conns: 1, ..local_cfg(echo) });
        let mut a = open(port, None).unwrap();
        assert_eq!(hello(&mut a, TOKEN, "127.0.0.1", echo)["ok"], true);
        let mut b = open(port, None).unwrap();
        assert_eq!(hello(&mut b, TOKEN, "127.0.0.1", echo)["error"], "busy");
        a.send(Message::binary(vec![0u8; MAX_MESSAGE + 1])).unwrap();
        let mut closed = false;
        for _ in 0..100 {
            match a.read() {
                Ok(Message::Close(_)) | Err(_) => { closed = true; break; }
                Ok(_) => {}
            }
        }
        assert!(closed, "an oversize message ends the connection");
        // Its slot is free again.
        std::thread::sleep(Duration::from_millis(100));
        let mut c = open(port, None).unwrap();
        assert_eq!(hello(&mut c, TOKEN, "127.0.0.1", echo)["ok"], true);
    }

    #[test]
    fn relay_reports_refused() {
        let dead = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let port = relay(local_cfg(dead));
        let mut ws = open(port, None).unwrap();
        assert_eq!(hello(&mut ws, TOKEN, "127.0.0.1", dead)["error"], "refused");
    }

    fn cert() -> (String, String) {
        let c = rcgen::generate_simple_self_signed(vec!["localhost".into()]).unwrap();
        (c.cert.pem(), c.signing_key.serialize_pem())
    }

    #[test]
    fn off_localhost_needs_tls_and_an_allowlist() {
        let mut c = Config::local(TOKEN);
        assert_eq!(c.validate(), Ok(()));
        c.bind = "0.0.0.0:6502".parse().unwrap();
        assert!(c.validate().unwrap_err().contains("needs TLS"));
        let (pem, key) = cert();
        c.tls = Some(tls_config(pem.as_bytes(), key.as_bytes()).unwrap());
        assert!(c.validate().unwrap_err().contains("allowlist"));
        c.dests = Some(parse_dests("bbs.example:23").unwrap());
        assert_eq!(c.validate(), Ok(()));
        assert!(Config { token: "short".into(), ..Config::local(TOKEN) }.validate().is_err());
        assert!(parse_dests("bbs.example").is_err(), "a port is required");
        assert_eq!(parse_dests("A.example:23, b.example:6400").unwrap(), [("a.example".to_string(), 23), ("b.example".to_string(), 6400)]);
    }

    #[test]
    fn relay_serves_wss_with_its_certificate() {
        let (echo, _) = echo_server();
        let (pem, key) = cert();
        let port = relay(Config { tls: Some(tls_config(pem.as_bytes(), key.as_bytes()).unwrap()), ..local_cfg(echo) });
        use rustls::pki_types::{pem::PemObject, CertificateDer};
        let mut roots = rustls::RootCertStore::empty();
        roots.add(CertificateDer::from_pem_slice(pem.as_bytes()).unwrap()).unwrap();
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let cc = rustls::ClientConfig::builder_with_provider(provider).with_safe_default_protocol_versions().unwrap()
            .with_root_certificates(roots).with_no_client_auth();
        let conn = rustls::ClientConnection::new(Arc::new(cc), "localhost".try_into().unwrap()).unwrap();
        let s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let tls = rustls::StreamOwned::new(conn, s);
        let (mut ws, _) = tungstenite::client(format!("wss://localhost:{port}/"), tls).unwrap();
        assert_eq!(hello(&mut ws, TOKEN, "127.0.0.1", echo)["ok"], true);
        ws.send(Message::binary(b"secret".to_vec())).unwrap();
        assert_eq!(ws.read().unwrap(), Message::binary(b"secret".to_vec()));
    }

    #[test]
    fn the_token_file_is_made_once_owner_only() {
        let dir = std::env::temp_dir().join(format!("hc-relay-{}", std::process::id()));
        let path = dir.join("relay-token");
        let a = load_or_create_token(&path).unwrap();
        assert_eq!(load_or_create_token(&path).unwrap(), a, "kept across runs");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A raw socket that's done the WebSocket upgrade and says nothing.
    fn upgraded(port: u16) -> TcpStream {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.write_all(format!("GET / HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n").as_bytes()).unwrap();
        let mut b = [0u8; 512];
        let n = s.read(&mut b).unwrap();
        assert!(String::from_utf8_lossy(&b[..n]).contains(" 101 "));
        s
    }

    /// When the relay closes `s`, in seconds from now (None: still open at `limit`).
    fn closed_after(s: &mut TcpStream, limit: Duration, mut every: impl FnMut(&mut TcpStream)) -> Option<f64> {
        let t = Instant::now();
        s.set_read_timeout(Some(Duration::from_millis(100))).unwrap();
        let mut b = [0u8; 256];
        while t.elapsed() < limit {
            match s.read(&mut b) {
                Ok(0) => return Some(t.elapsed().as_secs_f64()),
                Ok(_) => {}
                Err(e) if would_block(&e) => {}
                Err(_) => return Some(t.elapsed().as_secs_f64()),
            }
            every(s);
        }
        None
    }

    /// Audit F1: the hello's wait is one deadline from the accept, whatever
    /// the client sends meanwhile: Pings (each read used to restart it)
    /// don't keep a socket that never says hello.
    #[test]
    fn a_ping_only_client_is_closed_at_the_hello_deadline() {
        let port = relay(Config { hello_wait: Duration::from_secs(1), ..Config::local(TOKEN) });
        let mut s = upgraded(port);
        let mut last = Instant::now();
        let ping = |s: &mut TcpStream| {
            if last.elapsed() > Duration::from_millis(200) {
                let _ = s.write_all(&[0x89, 0x84, 1, 2, 3, 4, b'k' ^ 1, b'e' ^ 2, b'e' ^ 3, b'p' ^ 4]);
                last = Instant::now();
            }
        };
        let t = closed_after(&mut s, Duration::from_secs(5), ping).expect("still open after 5 s of pings");
        assert!(t < 2.0, "closed after {t:.1} s (the deadline is 1 s)");
    }

    /// The same for a client trickling its upgrade request a byte at a time.
    #[test]
    fn a_trickled_upgrade_is_closed_at_the_deadline() {
        let port = relay(Config { hello_wait: Duration::from_secs(1), ..Config::local(TOKEN) });
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let req = b"GET / HTTP/1.1\r\nHost: x\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n".to_vec();
        let mut i = 0;
        let t = closed_after(&mut s, Duration::from_secs(5), |s| { if i < req.len() { let _ = s.write_all(&req[i..i + 1]); i += 1; } })
            .expect("still open after 5 s");
        assert!(t < 2.0, "closed after {t:.1} s");
    }

    /// Sockets that haven't said hello are capped: past the cap a new one
    /// is closed at once, and a slot frees when one says hello or times out.
    #[test]
    fn sockets_before_the_hello_are_capped() {
        let (echo, _) = echo_server();
        let port = relay(Config { hello_wait: Duration::from_secs(2), max_pending: 2, ..local_cfg(echo) });
        let (_a, _b) = (upgraded(port), upgraded(port));
        std::thread::sleep(Duration::from_millis(100));
        let mut c = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let t = closed_after(&mut c, Duration::from_secs(1), |_| {});
        assert!(t.is_some_and(|t| t < 0.5), "the third waiting socket is refused at once: {t:?}");
        std::thread::sleep(Duration::from_millis(2500)); // the two time out
        let mut ws = open(port, None).unwrap();
        assert_eq!(hello(&mut ws, TOKEN, "127.0.0.1", echo)["ok"], true, "slots free again");
    }

    #[test]
    fn tokens_are_fresh_and_long() {
        let (a, b) = (new_token().unwrap(), new_token().unwrap());
        assert_eq!(a.len(), 64);
        assert_ne!(a, b);
        assert!(same_token(&a, &a.clone()) && !same_token(&a, &b) && !same_token(&a, ""));
    }
}
