//! The desktop's transport: std TCP, one worker thread per call, as the
//! Pythia card's http.rs does. `poll` only drains a channel, so the
//! emulation thread never waits on the network.
//!
//! The dial resolves the name, checks each address against the `Policy`,
//! and connects to an address that passed: the same address, so the
//! check can't be got round by re-resolving.

use std::io::{Read, Write};
use std::net::{Shutdown, SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::policy::Policy;
use super::{Event, Failure, Scheme, Target, Transport};

/// How long a connect may take before the dial gives up (the modem's own
/// S7 usually ends it first).
const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);

/// One call: the events coming back, the bytes going out, and the socket
/// (for close).
struct Line {
    events: Receiver<Event>,
    out: Sender<Vec<u8>>,
    stream: Arc<Mutex<Option<TcpStream>>>,
    cancel: Arc<AtomicBool>,
}

pub struct Tcp {
    policy: Arc<Policy>,
    line: Option<Line>,
}

impl Tcp {
    pub fn new(policy: Policy) -> Tcp {
        Tcp { policy: Arc::new(policy), line: None }
    }
}

/// Connect to the first address the policy allows. `Err` carries the
/// modem's failure: refused if any allowed address refused, else why not.
pub fn connect(policy: &Policy, host: &str, port: u16, timeout: Duration) -> Result<(TcpStream, SocketAddr), Failure> {
    let addrs: Vec<SocketAddr> = (host, port).to_socket_addrs()
        .map_err(|e| Failure::Failed(format!("{host}: {e}")))?
        .collect();
    if addrs.is_empty() { return Err(Failure::Failed(format!("{host}: no address"))); }
    let mut why = None;
    let mut refused = false;
    for a in addrs {
        if let Err(e) = policy.check(a) {
            why.get_or_insert(e);
            continue;
        }
        match TcpStream::connect_timeout(&a, timeout) {
            Ok(s) => return Ok((s, a)),
            Err(e) if e.kind() == std::io::ErrorKind::ConnectionRefused => refused = true,
            Err(e) => { why = Some(format!("{a}: {e}")); }
        }
    }
    if refused { Err(Failure::Refused) } else { Err(Failure::Failed(why.unwrap_or_default())) }
}

impl Transport for Tcp {
    fn dial(&mut self, target: &Target) {
        self.close();
        let (etx, events) = channel();
        let (out, orx) = channel::<Vec<u8>>();
        let stream = Arc::new(Mutex::new(None));
        let cancel = Arc::new(AtomicBool::new(false));
        self.line = Some(Line { events, out, stream: stream.clone(), cancel: cancel.clone() });
        let target = target.clone();
        let policy = self.policy.clone();
        std::thread::spawn(move || {
            if target.scheme != Scheme::Tcp {
                let _ = etx.send(Event::Failed(Failure::Failed(format!("{} isn't supported on this transport", target.describe()))));
                return;
            }
            let (s, addr) = match connect(&policy, &target.host, target.port, CONNECT_TIMEOUT) {
                Ok(c) => c,
                Err(f) => { let _ = etx.send(Event::Failed(f)); return; }
            };
            let _ = s.set_nodelay(true);
            let (Ok(mut reader), Ok(mut writer)) = (s.try_clone(), s.try_clone()) else {
                let _ = etx.send(Event::Failed(Failure::Failed("socket clone failed".into())));
                return;
            };
            {
                let mut slot = stream.lock().unwrap();
                if cancel.load(Ordering::SeqCst) { let _ = s.shutdown(Shutdown::Both); return; }
                *slot = Some(s);
            }
            if etx.send(Event::Connected(Some(addr.to_string()))).is_err() { return; }
            std::thread::spawn(move || {
                while let Ok(b) = orx.recv() {
                    if writer.write_all(&b).is_err() { break; }
                }
            });
            let mut buf = [0u8; 4096];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) | Err(_) => { let _ = etx.send(Event::Closed); break; }
                    Ok(n) => if etx.send(Event::Data(buf[..n].to_vec())).is_err() { break },
                }
            }
        });
    }

    fn send(&mut self, b: &[u8]) {
        if let Some(l) = &self.line { let _ = l.out.send(b.to_vec()); }
    }

    fn poll(&mut self) -> Option<Event> {
        self.line.as_ref()?.events.try_recv().ok()
    }

    fn close(&mut self) {
        if let Some(l) = self.line.take() {
            l.cancel.store(true, Ordering::SeqCst);
            if let Some(s) = l.stream.lock().unwrap().take() { let _ = s.shutdown(Shutdown::Both); }
        }
    }
}

impl Drop for Tcp {
    fn drop(&mut self) {
        self.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::time::Instant;

    /// A localhost echo server on its own thread; the count of
    /// connections that reached EOF (the client's FIN) comes back.
    pub(crate) fn echo_server() -> (u16, Arc<Mutex<Vec<&'static str>>>) {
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
                    let mut buf = [0u8; 1024];
                    loop {
                        match c.read(&mut buf) {
                            Ok(0) => { s3.lock().unwrap().push("fin"); break; }
                            Ok(n) => { if c.write_all(&buf[..n]).is_err() { break; } }
                            Err(_) => { s3.lock().unwrap().push("error"); break; }
                        }
                    }
                });
            }
        });
        (port, seen)
    }

    fn wait_for(t: &mut Tcp, secs: u64) -> Option<Event> {
        let end = Instant::now() + Duration::from_secs(secs);
        while Instant::now() < end {
            if let Some(e) = t.poll() { return Some(e); }
            std::thread::sleep(Duration::from_millis(5));
        }
        None
    }

    fn wait_seen(seen: &Arc<Mutex<Vec<&'static str>>>, what: &str) -> bool {
        let end = Instant::now() + Duration::from_secs(5);
        while Instant::now() < end {
            if seen.lock().unwrap().contains(&what) { return true; }
            std::thread::sleep(Duration::from_millis(5));
        }
        false
    }

    fn local(port: u16) -> Target {
        Target { scheme: Scheme::Tcp, host: "127.0.0.1".into(), port, url: String::new(), verify: true }
    }

    fn allow(port: u16) -> Policy {
        let _ = port;
        Policy::default()
    }

    #[test]
    fn tcp_dial_echo_close() {
        let (port, seen) = echo_server();
        let mut t = Tcp::new(allow(port));
        t.dial(&local(port));
        assert!(matches!(wait_for(&mut t, 5), Some(Event::Connected(Some(_)))));
        t.send(b"hello");
        assert_eq!(wait_for(&mut t, 5), Some(Event::Data(b"hello".to_vec())));
        t.close();
        assert!(wait_seen(&seen, "fin"), "the server sees the hang-up: {:?}", seen.lock().unwrap());
        assert_eq!(t.poll(), None, "nothing after close");
    }

    /// Mailbox #9 R1: a call to a name logs the address it reached.
    #[test]
    fn a_dial_to_a_name_logs_its_address() {
        let (port, _) = echo_server();
        let mut scc = crate::scc::Scc::new();
        let mut m = crate::modem::Modem::new(Box::new(Tcp::new(allow(port))));
        let mut now = 0;
        for b in format!("ATDT localhost:{port}\r").bytes() { scc.a.tx.push(b); }
        let end = Instant::now() + Duration::from_secs(5);
        while !m.connected() {
            assert!(Instant::now() < end, "no CONNECT");
            now += crate::timing::TICKS_LINE * 20;
            m.step(&mut scc.a, now);
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(m.log()[0].addr.as_deref(), Some(format!("127.0.0.1:{port}").as_str()));
        let notes = m.take_notes();
        assert!(notes.contains(&format!("modem: dial localhost:{port} (127.0.0.1:{port}): CONNECT")), "{notes:?}");
    }

    /// #L1/#L2 (Maddy): the default lets this computer through, no flags.
    #[test]
    fn tcp_connects_to_this_computer_with_no_flags() {
        let (port, _) = echo_server();
        let mut t = Tcp::new(Policy::default());
        t.dial(&Target { host: "localhost".into(), ..local(port) });
        assert!(matches!(wait_for(&mut t, 5), Some(Event::Connected(Some(_)))));
    }

    #[test]
    fn tcp_refused_is_refused() {
        let port = { TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port() };
        let mut t = Tcp::new(allow(port));
        t.dial(&local(port));
        assert_eq!(wait_for(&mut t, 5), Some(Event::Failed(Failure::Refused)));
    }

    #[test]
    fn tcp_policy_denies_before_connecting() {
        let (port, seen) = echo_server();
        // A deny entry for this computer: the name resolves, the policy refuses.
        let mut t = Tcp::new(Policy::parse("127.0.0.1, ::1").unwrap());
        t.dial(&Target { host: "localhost".into(), ..local(port) });
        match wait_for(&mut t, 5) {
            Some(Event::Failed(Failure::Failed(why))) => assert!(why.contains("deny list"), "{why}"),
            e => panic!("{e:?}"),
        }
        std::thread::sleep(Duration::from_millis(100));
        assert!(seen.lock().unwrap().is_empty(), "no connection was made");
    }

    #[test]
    fn tcp_remote_close_is_closed() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (mut c, _) = l.accept().unwrap();
            c.write_all(b"bye").unwrap();
        });
        let mut t = Tcp::new(allow(port));
        t.dial(&local(port));
        assert!(matches!(wait_for(&mut t, 5), Some(Event::Connected(Some(_)))));
        let mut got = Vec::new();
        loop {
            match wait_for(&mut t, 5) {
                Some(Event::Data(d)) => got.extend(d),
                Some(Event::Closed) => break,
                e => panic!("{e:?}"),
            }
        }
        assert_eq!(got, b"bye");
    }
}
