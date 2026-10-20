//! The web's transport: the page does the I/O (a WebSocket to the user's
//! relay, or to a wss:// service), and the modem exchanges bytes with it
//! through queues, as the Pythia card's link.rs does. Nothing blocks.
//!
//! Each dial gets an id. The page answers with that id, so a late event
//! from a socket the modem already gave up on (closed, timed out, reset)
//! can't reach the next call. The relay's token never enters here: the
//! page adds it when it opens the socket.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use super::{Event, Failure, Target, Transport};

#[derive(Default)]
struct Shared {
    /// The call in progress (0: none). Ids only grow.
    id: u64,
    next: u64,
    /// A dial the page hasn't taken yet.
    dial: Option<(u64, Target)>,
    /// A fetch the page hasn't taken yet (fetch mode, U9): the URL and the
    /// filtered request.
    fetch: Option<(u64, String, super::https::Request)>,
    /// Bytes for the page to send, for call `id`.
    out: Vec<u8>,
    events: VecDeque<Event>,
    /// Calls the page should close.
    close: VecDeque<u64>,
    /// The page holds a socket for call `id` (it took the dial, and
    /// hasn't reported it failed or closed).
    live: bool,
}

/// The modem's end.
pub struct Pipe(Arc<Mutex<Shared>>);

/// The page's end.
#[derive(Clone)]
pub struct PipeHost(Arc<Mutex<Shared>>);

pub fn pipe() -> (Pipe, PipeHost) {
    let s = Arc::new(Mutex::new(Shared::default()));
    (Pipe(s.clone()), PipeHost(s))
}

impl Transport for Pipe {
    fn fetch(&mut self, url: &str, req: &super::https::Request) -> bool {
        let mut s = self.0.lock().unwrap();
        if s.live { let old = s.id; s.close.push_back(old); }
        s.next += 1;
        s.id = s.next;
        s.live = false;
        s.dial = None;
        s.events.clear();
        s.fetch = Some((s.id, url.to_string(), req.clone()));
        true
    }

    fn dial(&mut self, target: &Target) {
        let mut s = self.0.lock().unwrap();
        if s.live { let old = s.id; s.close.push_back(old); }
        s.live = false;
        s.next += 1;
        s.id = s.next;
        s.dial = Some((s.id, target.clone()));
        s.out.clear();
        s.events.clear();
    }
    fn send(&mut self, b: &[u8]) {
        let mut s = self.0.lock().unwrap();
        if s.id != 0 { s.out.extend_from_slice(b); }
    }
    fn poll(&mut self) -> Option<Event> {
        self.0.lock().unwrap().events.pop_front()
    }
    fn close(&mut self) {
        let mut s = self.0.lock().unwrap();
        // A dial the page never took, or a socket it already reported
        // gone, needs no close.
        s.dial = None;
        s.fetch = None;
        if s.live { let id = s.id; s.close.push_back(id); }
        s.live = false;
        s.id = 0;
        s.out.clear();
        s.events.clear();
    }
}

impl PipeHost {
    /// A dial to make: its id and where.
    pub fn take_dial(&self) -> Option<(u64, Target)> {
        let mut s = self.0.lock().unwrap();
        let d = s.dial.take();
        if d.is_some() { s.live = true; }
        d
    }

    /// A fetch to make (fetch mode): its id, the URL, the request (its
    /// headers already filtered).
    pub fn take_fetch(&self) -> Option<(u64, String, super::https::Request)> {
        let mut s = self.0.lock().unwrap();
        let f = s.fetch.take();
        if f.is_some() { s.live = true; }
        f
    }

    /// The page's fetch is done: the response (its decoded body), and the
    /// URL it ended at when a redirect was followed.
    pub fn fetched(&self, id: u64, r: super::https::Response, final_url: Option<String>) {
        self.push(id, Event::Fetched(r, final_url));
        self.0.lock().unwrap().live = false;
    }

    /// A call the page should close, if any.
    pub fn take_close(&self) -> Option<u64> {
        self.0.lock().unwrap().close.pop_front()
    }

    /// The bytes to send on call `id` (empty if it isn't current).
    pub fn take_out(&self, id: u64) -> Vec<u8> {
        let mut s = self.0.lock().unwrap();
        if s.id == id { std::mem::take(&mut s.out) } else { Vec::new() }
    }

    fn push(&self, id: u64, e: Event) {
        let mut s = self.0.lock().unwrap();
        if s.id == id && id != 0 {
            if matches!(e, Event::Closed | Event::Failed(_)) { s.live = false; }
            s.events.push_back(e);
        }
    }

    /// The call is up; `addr`: where the relay connected ("" if unknown).
    pub fn connected(&self, id: u64, addr: &str) {
        self.push(id, Event::Connected(if addr.is_empty() { None } else { Some(addr.to_string()) }));
    }
    pub fn data(&self, id: u64, b: &[u8]) { if !b.is_empty() { self.push(id, Event::Data(b.to_vec())); } }
    pub fn closed(&self, id: u64) { self.push(id, Event::Closed); }
    /// The call failed: `refused` is BUSY, anything else NO CARRIER with
    /// `detail` as the reason ATI shows.
    pub fn failed(&self, id: u64, refused: bool, detail: &str) {
        self.push(id, Event::Failed(if refused { Failure::Refused } else { Failure::Failed(detail.to_string()) }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modem::Scheme;

    fn t(port: u16) -> Target {
        Target { scheme: Scheme::Tcp, host: "example.test".into(), port, url: String::new(), verify: true }
    }

    #[test]
    fn a_call_through_the_pipe() {
        let (mut p, h) = pipe();
        p.dial(&t(23));
        let (id, target) = h.take_dial().unwrap();
        assert_eq!(target.port, 23);
        assert!(h.take_dial().is_none(), "taken once");
        h.connected(id, "93.184.215.14:443");
        assert_eq!(p.poll(), Some(Event::Connected(Some("93.184.215.14:443".into()))));
        p.send(b"hi");
        assert_eq!(h.take_out(id), b"hi");
        h.data(id, b"yo");
        assert_eq!(p.poll(), Some(Event::Data(b"yo".to_vec())));
        h.closed(id);
        assert_eq!(p.poll(), Some(Event::Closed));
    }

    #[test]
    fn a_late_event_from_an_old_call_is_dropped() {
        let (mut p, h) = pipe();
        p.dial(&t(23));
        let (old, _) = h.take_dial().unwrap();
        h.connected(old, "");
        p.poll();
        p.close();
        assert_eq!(h.take_close(), Some(old), "the page is asked to close it");
        h.data(old, b"late");
        assert_eq!(p.poll(), None);
        p.dial(&t(24));
        let (new, _) = h.take_dial().unwrap();
        assert_ne!(new, old);
        h.closed(old);
        h.failed(old, true, "");
        assert_eq!(p.poll(), None, "nothing from the old id reaches the new call");
        p.send(b"x");
        assert!(h.take_out(old).is_empty());
        assert_eq!(h.take_out(new), b"x");
    }

    #[test]
    fn redial_closes_the_old_and_an_untaken_dial_needs_no_close() {
        let (mut p, h) = pipe();
        p.dial(&t(1));
        let (a, _) = h.take_dial().unwrap();
        p.dial(&t(2));
        assert_eq!(h.take_close(), Some(a));
        p.close();
        assert_eq!(h.take_close(), None, "the second dial was never taken");
        assert!(h.take_dial().is_none());
    }

    #[test]
    fn a_socket_the_page_reported_gone_isnt_closed_again() {
        let (mut p, h) = pipe();
        p.dial(&t(1));
        let (a, _) = h.take_dial().unwrap();
        h.failed(a, false, "no relay");
        p.poll();
        p.dial(&t(2));
        assert_eq!(h.take_close(), None, "the failed call's socket is gone");
        let (b, _) = h.take_dial().unwrap();
        h.connected(b, "");
        h.closed(b);
        p.close();
        assert_eq!(h.take_close(), None, "nor the closed one's");
    }

    #[test]
    fn a_fetch_through_the_pipe() {
        use crate::modem::https::{parse_request, Parsed, Response};
        let (mut p, h) = pipe();
        let Parsed::Done(req) = parse_request(b"GET /x HTTP/1.1\r\n\r\n") else { panic!() };
        assert!(p.fetch("https://example.test/x", &req));
        let (id, url, got) = h.take_fetch().unwrap();
        assert_eq!((url.as_str(), got.method.as_str()), ("https://example.test/x", "GET"));
        assert!(h.take_fetch().is_none(), "taken once");
        let r = Response { status: 200, reason: String::new(), headers: vec![], body: b"ok".to_vec() };
        h.fetched(id, r.clone(), None);
        assert_eq!(p.poll(), Some(Event::Fetched(r, None)));
        p.close();
        assert_eq!(h.take_close(), None, "a finished fetch needs no close");
        // One given up on: the page is told, and its late answer goes nowhere.
        assert!(p.fetch("https://example.test/y", &req));
        let (id, _, _) = h.take_fetch().unwrap();
        p.close();
        assert_eq!(h.take_close(), Some(id));
        h.fetched(id, Response { status: 200, reason: String::new(), headers: vec![], body: vec![] }, None);
        assert_eq!(p.poll(), None);
    }

    #[test]
    fn failures_map_to_busy_or_a_reason() {
        let (mut p, h) = pipe();
        p.dial(&t(1));
        let (id, _) = h.take_dial().unwrap();
        h.failed(id, false, "relay: wrong token");
        assert_eq!(p.poll(), Some(Event::Failed(Failure::Failed("relay: wrong token".into()))));
        p.dial(&t(1));
        let (id, _) = h.take_dial().unwrap();
        h.failed(id, true, "");
        assert_eq!(p.poll(), Some(Event::Failed(Failure::Refused)));
    }
}
