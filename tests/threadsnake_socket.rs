//! socket and ssl in Threadsnake (design honeycrisp-modem U7): the library
//! from its disk (the DECK volume, drive 2), the modem on channel A with
//! the desktop's transport (TLS over TCP), and localhost servers: an echo,
//! a TLS echo with a throwaway certificate, one that speaks and hangs up.
//! No external network.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

use honeycrisp::modem::policy::Policy;
use honeycrisp::modem::tcp::Tcp;
use honeycrisp::modem::tls::{Pins, Tls, Trust};
use honeycrisp::modem::Modem;
use honeycrisp::threadsnake::Repl;

/// A localhost server: `serve` runs per connection; what happened is logged.
fn server(serve: fn(std::net::TcpStream, &Mutex<Vec<String>>)) -> (u16, Arc<Mutex<Vec<String>>>) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let log = Arc::new(Mutex::new(Vec::new()));
    let l2 = log.clone();
    std::thread::spawn(move || {
        for c in l.incoming() {
            let Ok(c) = c else { break };
            let log = l2.clone();
            std::thread::spawn(move || serve(c, &log));
        }
    });
    (port, log)
}

fn echo(mut c: std::net::TcpStream, log: &Mutex<Vec<String>>) {
    log.lock().unwrap().push("accepted".into());
    let mut b = [0u8; 1024];
    loop {
        match c.read(&mut b) {
            Ok(0) | Err(_) => { log.lock().unwrap().push("fin".into()); break; }
            Ok(n) => { let _ = c.write_all(&b[..n]); }
        }
    }
}

fn bye(mut c: std::net::TcpStream, _: &Mutex<Vec<String>>) {
    c.write_all(b"220 hello\r\n").unwrap();
}

fn silent(mut c: std::net::TcpStream, _: &Mutex<Vec<String>>) {
    let mut b = [0u8; 64];
    let _ = c.read(&mut b);
}

/// A TLS echo server for `localhost` with a fresh self-signed certificate.
fn tls_echo() -> (u16, rustls::pki_types::CertificateDer<'static>) {
    let ck = rcgen::generate_simple_self_signed(vec!["localhost".into()]).unwrap();
    let cert = ck.cert.der().clone();
    let key = rustls::pki_types::PrivateKeyDer::try_from(ck.signing_key.serialize_der()).unwrap();
    let cfg = Arc::new(rustls::ServerConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .with_safe_default_protocol_versions().unwrap().with_no_client_auth().with_single_cert(vec![cert.clone()], key).unwrap());
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for s in l.incoming() {
            let Ok(s) = s else { break };
            let cfg = cfg.clone();
            std::thread::spawn(move || {
                let mut t = rustls::StreamOwned::new(rustls::ServerConnection::new(cfg).unwrap(), s);
                let mut b = [0u8; 1024];
                loop {
                    match t.read(&mut b) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => { if t.write_all(&b[..n]).is_err() { break; } let _ = t.flush(); }
                    }
                }
            });
        }
    });
    (port, cert)
}

/// Threadsnake with the library disk in drive 2 and a modem whose policy
/// allows 127.0.0.1 and whose pins are `pins`.
fn machine(pins: Pins) -> Repl {
    let mut r = Repl::boot().unwrap();
    r.insert_disk_at(1, &honeycrisp::deck::image().unwrap()).unwrap();
    let t = Tls::new(Tcp::new(Policy::parse("127.0.0.1").unwrap()), Trust::new(pins));
    r.m.sys.modem = Some(Modem::new(Box::new(t)));
    let o = r.exec("import socket, ssl", 20_000).unwrap();
    assert_eq!(o.text, "", "import: {}", o.text);
    r
}

/// Run `code` as a program (run()), with socket and ssl imported.
fn run(r: &mut Repl, code: &str) -> String {
    r.load_program(&format!("import socket, ssl, iigs\n{code}\n")).unwrap();
    r.exec("run()", 30_000).unwrap().text
}

fn wait_for(log: &Arc<Mutex<Vec<String>>>, what: &str) -> bool {
    for _ in 0..500 {
        if log.lock().unwrap().iter().any(|l| l == what) { return true; }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    false
}

#[test]
fn a_tcp_round_trip_and_close() {
    let (port, log) = server(echo);
    let mut r = machine(Pins::default());
    let o = run(&mut r, &format!("s = socket.create_connection(('127.0.0.1', {port})); s.sendall('ping'); print(repr(s.recv(100))); s.close(); print('closed')"));
    assert_eq!(o, "'ping'\nclosed\n");
    assert!(wait_for(&log, "fin"), "the server saw the hang-up: {:?}", log.lock().unwrap());
    let notes = r.m.sys.modem.as_mut().unwrap().take_notes();
    assert!(notes.iter().any(|n| n.contains(&format!("127.0.0.1:{port} ended (ATH)"))), "{notes:?}");
}

#[test]
fn with_closes_and_the_line_is_free_again() {
    let (port, _) = server(echo);
    let mut r = machine(Pins::default());
    let code = format!("with socket.create_connection(('127.0.0.1', {port})) as s:\n    s.sendall('a')\n    print(s.recv(10))\n");
    assert_eq!(run(&mut r, &code), "a\n");
    assert_eq!(run(&mut r, &code), "a\n", "a second connection after the first closed");
}

#[test]
fn refused_and_no_modem() {
    let dead = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let mut r = machine(Pins::default());
    let o = run(&mut r, &format!("try:\n    socket.create_connection(('127.0.0.1', {dead}))\nexcept socket.ConnectionRefusedError as e:\n    print('refused', e)\n"));
    assert_eq!(o, "refused [Errno 111] Connection refused\n");
    r.m.sys.modem = None;
    let o = run(&mut r, "try:\n    socket.create_connection(('127.0.0.1', 7))\nexcept OSError as e:\n    print(e)\n");
    assert!(o.starts_with("[Errno 19] no modem"), "{o}");
}

#[test]
fn one_connection_at_a_time_and_hangup_frees_it() {
    let (port, log) = server(echo);
    let mut r = machine(Pins::default());
    let o = run(&mut r, &format!("a = socket.create_connection(('127.0.0.1', {port}))\ntry:\n    b = socket.create_connection(('127.0.0.1', {port}))\nexcept OSError as e:\n    print(e)\nsocket.hangup()\nb = socket.create_connection(('127.0.0.1', {port})); b.sendall('x'); print(b.recv(5)); b.close()"));
    let (busy, after) = o.split_once('\n').unwrap();
    assert!(busy.starts_with("[Errno 16]") && busy.contains("socket.hangup()"), "{o}");
    assert_eq!(after, "x\n");
    // A program that ends holding a socket: the next one's connect finds
    // no live owner and hangs the stale call up itself.
    run(&mut r, &format!("left = socket.create_connection(('127.0.0.1', {port}))"));
    let o = run(&mut r, &format!("s = socket.create_connection(('127.0.0.1', {port})); s.sendall('y'); print(s.recv(5)); s.close()"));
    assert_eq!(o, "y\n");
    assert_eq!(log.lock().unwrap().iter().filter(|l| *l == "accepted").count(), 4);
}

#[test]
fn the_far_end_closing_is_eof_without_the_modems_words() {
    let (port, _) = server(bye);
    let mut r = machine(Pins::default());
    let o = run(&mut r, &format!("s = socket.create_connection(('127.0.0.1', {port}))\nd = ''\nwhile True:\n    x = s.recv(100)\n    if not x:\n        break\n    d = d + x\nprint(repr(d)); s.close()\n"));
    assert_eq!(o, "'220 hello\\r\\n'\n");
}

#[test]
fn a_timeout_is_timeouterror() {
    let (port, _) = server(silent);
    let mut r = machine(Pins::default());
    let o = run(&mut r, &format!("s = socket.create_connection(('127.0.0.1', {port}), timeout=1)\ntry:\n    s.recv(10)\nexcept TimeoutError as e:\n    print('timed out', e)\ns.close()\n"));
    assert_eq!(o, "timed out timed out\n");
}

#[test]
fn ssl_round_trip_with_a_pinned_certificate() {
    let (port, cert) = tls_echo();
    let mut pins = Pins::default();
    pins.add("localhost", cert);
    let mut r = machine(pins);
    let o = run(&mut r, &format!("ctx = ssl.create_default_context()\ns = ctx.wrap_socket(socket.create_connection(('127.0.0.1', {port})), server_hostname='localhost')\ns.sendall('GET / HTTP/1.0\\r\\n\\r\\n')\nprint(repr(s.recv(100)))\ns.close()\n"));
    assert_eq!(o, "'GET / HTTP/1.0\\r\\n\\r\\n'\n");
    let notes = r.m.sys.modem.as_mut().unwrap().take_notes();
    assert!(notes.iter().any(|n| n.ends_with("TLS up (pinned certificate)")), "{notes:?}");
    assert_eq!(r.m.sys.modem.as_ref().unwrap().log().last().unwrap().trust, Some(honeycrisp::modem::TrustBasis::Pin), "the log says how it was trusted");
}

#[test]
fn ssl_refuses_an_unknown_certificate_and_cert_none_is_logged() {
    let (port, _) = tls_echo();
    let mut r = machine(Pins::default());
    let o = run(&mut r, &format!("try:\n    ssl.create_default_context().wrap_socket(socket.create_connection(('127.0.0.1', {port})), server_hostname='localhost')\nexcept ssl.SSLCertVerificationError as e:\n    print('refused:', e)\n"));
    assert!(o.starts_with("refused: [SSL: CERTIFICATE_VERIFY_FAILED]") && o.contains("UnknownIssuer"), "{o}");
    let o = run(&mut r, &format!("ctx = ssl.create_default_context(); ctx.check_hostname = False; ctx.verify_mode = ssl.CERT_NONE\ns = ctx.wrap_socket(socket.create_connection(('127.0.0.1', {port})), server_hostname='localhost')\ns.sendall('hi'); print(s.recv(10)); s.close()\n"));
    assert_eq!(o, "hi\n");
    let m = r.m.sys.modem.as_ref().unwrap();
    assert_eq!(m.log().last().unwrap().trust, Some(honeycrisp::modem::TrustBasis::Unchecked), "CERT_NONE is in the dial log");
    let notes = r.m.sys.modem.as_mut().unwrap().take_notes();
    assert!(notes.iter().any(|n| n.ends_with("TLS up (certificate not checked)")), "{notes:?}");
}


/// The oracle (design honeycrisp-modem, Verification): one program, in the
/// subset both run (bytes written as bytearray(str, 'ascii'), compared as
/// bytearrays), on CPython with real sockets and on the machine through
/// its modem, against the same localhost echo server and a refusing port.
#[test]
fn the_same_program_on_cpython_and_on_the_machine() {
    let Ok(py) = std::process::Command::new("python3").arg("--version").output() else {
        honeycrisp::machine::gate_missing("python3 (the CPython oracle)");
        return;
    };
    assert!(py.status.success());
    let (port, _) = server(echo);
    let dead = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let prog = format!(r#"import socket
s = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
s.settimeout(10)
s.connect(('127.0.0.1', {port}))
s.sendall(bytearray('hello there', 'ascii'))
got = bytearray()
while len(got) < 11:
    got = got + bytearray(s.recv(100))
print(got == bytearray('hello there', 'ascii'), len(got))
s.close()
with socket.create_connection(('127.0.0.1', {port}), timeout=10) as t:
    print(t.send(bytearray('abc', 'ascii')))
    print(len(t.recv(10)))
try:
    socket.create_connection(('127.0.0.1', {dead}), timeout=10)
except OSError as e:
    print(type(e).__name__)
print(socket.AF_INET, socket.SOCK_STREAM)
"#);
    let cpython = std::process::Command::new("python3").arg("-c").arg(&prog).output().unwrap();
    let want = String::from_utf8_lossy(&cpython.stdout).into_owned();
    assert!(cpython.status.success(), "CPython: {}", String::from_utf8_lossy(&cpython.stderr));
    assert_eq!(want, "True 11\n3\n3\nConnectionRefusedError\n2 1\n", "CPython's own answer");
    let mut r = machine(Pins::default());
    r.load_program(&prog).unwrap();
    let got = r.exec("run()", 30_000).unwrap().text;
    assert_eq!(got, want, "the machine against CPython");
}

/// The shipped demo (examples/modem_demo/https.py) as it runs: on its own
/// disk in drive 1, the library in drive 2, `import https`; here against a
/// local HTTPS server (its host and port the test's copy only; the
/// certificate pinned for localhost, as a machine's own setting would).
#[test]
fn the_https_demo_from_its_disk() {
    let ck = rcgen::generate_simple_self_signed(vec!["localhost".into()]).unwrap();
    let cert = ck.cert.der().clone();
    let key = rustls::pki_types::PrivateKeyDer::try_from(ck.signing_key.serialize_der()).unwrap();
    let cfg = Arc::new(rustls::ServerConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .with_safe_default_protocol_versions().unwrap().with_no_client_auth().with_single_cert(vec![cert.clone()], key).unwrap());
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for s in l.incoming() {
            let Ok(s) = s else { break };
            let mut t = rustls::StreamOwned::new(rustls::ServerConnection::new(cfg.clone()).unwrap(), s);
            let mut req = Vec::new();
            let mut b = [0u8; 512];
            while !req.ends_with(b"\r\n\r\n") {
                match t.read(&mut b) { Ok(0) | Err(_) => break, Ok(n) => req.extend_from_slice(&b[..n]) }
            }
            let body = "<html><head><title>Hello, IIgs</title></head><body>".to_string() + &"x".repeat(900) + "</body></html>";
            assert_eq!(body.len(), 965);
            let resp = format!("HTTP/1.0 200 OK\r\nContent-Type: text/html\r\nServer: test\r\nContent-Length: {}\r\n\r\n{body}", body.len());
            let _ = t.write_all(resp.as_bytes());
            let _ = t.flush();
            t.conn.send_close_notify();
            let _ = t.flush();
        }
    });
    let demo = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/modem_demo/https.py")).unwrap();
    assert!(demo.contains("HOST = 'example.com'\nPORT = 443\n"));
    let demo = demo.replace("HOST = 'example.com'\nPORT = 443\n", &format!("HOST = 'localhost'\nPORT = {port}\n"));
    let disk = honeycrisp::prodos::build(&[honeycrisp::prodos::Node::File("https.py".into(), demo.into_bytes())], "NET", honeycrisp::prodos::BLOCKS_140K).unwrap();
    let mut pins = Pins::default();
    pins.add("localhost", cert);
    let mut r = Repl::boot().unwrap();
    r.insert_disk_at(0, &disk).unwrap();
    r.insert_disk_at(1, &honeycrisp::deck::image().unwrap()).unwrap();
    let t = Tls::new(Tcp::new(Policy::parse("127.0.0.1").unwrap()), Trust::new(pins));
    r.m.sys.modem = Some(Modem::new(Box::new(t)));
    let o = r.exec("import https", 40_000).unwrap().text;
    assert_eq!(o, format!("Dialling localhost:{port} over TLS...\nHTTP/1.0 200 OK\n  Content-Type: text/html\n  Server: test\nTitle: Hello, IIgs\n965 bytes of page, verified TLS\n"));
}


/// #L6 (reviewer #10): bytes the library buffered before wrap_socket (the
/// server spoke in the clear first) never come out of the wrapped socket.
/// As CPython refuses to wrap with data pending, wrap_socket raises
/// SSLError and hangs up.
#[test]
fn plaintext_before_wrap_socket_is_refused_not_delivered() {
    let ck = rcgen::generate_simple_self_signed(vec!["localhost".into()]).unwrap();
    let cert = ck.cert.der().clone();
    let key = rustls::pki_types::PrivateKeyDer::try_from(ck.signing_key.serialize_der()).unwrap();
    let cfg = Arc::new(rustls::ServerConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .with_safe_default_protocol_versions().unwrap().with_no_client_auth().with_single_cert(vec![cert.clone()], key).unwrap());
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for s in l.incoming() {
            let Ok(mut s) = s else { break };
            let cfg = cfg.clone();
            std::thread::spawn(move || {
                s.write_all(b"INJECT").unwrap();
                let mut t = rustls::StreamOwned::new(rustls::ServerConnection::new(cfg).unwrap(), s);
                let mut b = [0u8; 256];
                while let Ok(n) = t.read(&mut b) {
                    if n == 0 || t.write_all(&b[..n]).is_err() { break; }
                    let _ = t.flush();
                }
            });
        }
    });
    let mut pins = Pins::default();
    pins.add("localhost", cert);
    let mut r = machine(pins);
    let o = run(&mut r, &format!("raw = socket.create_connection(('127.0.0.1', {port}))\niigs.serial('', 0, 30)\ntry:\n    s = ssl.create_default_context().wrap_socket(raw, server_hostname='localhost')\n    s.sendall('x')\n    print('got', repr(s.recv(64)))\nexcept ssl.SSLError as e:\n    print('refused:', e)\nprint('closed' if raw._closed else 'open')\n"));
    assert!(!o.contains("INJECT"), "pre-TLS bytes came out of the wrapped socket: {o}");
    assert!(o.starts_with("refused: "), "{o}");
    assert!(o.ends_with("closed\n"), "{o}");
}
