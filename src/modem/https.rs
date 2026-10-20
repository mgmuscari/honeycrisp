//! Fetch mode (design honeycrisp-modem, decision 8, U9; mailbox #L10):
//! `ATDT https://host` takes one HTTP/1.1 request from the guest and gives
//! back one response. One core mode on both platforms: one request parser,
//! one header filter, one size cap, one log line, one response normalizer.
//! Only the executor differs: the page's `fetch` on the web (no relay:
//! Maddy, decision 7), native rustls and a minimal HTTP/1.1 client on the
//! desktop. Either way the guest receives `HTTP/1.1 <status> <reason>`,
//! headers, a Content-Length and the decoded body, then NO CARRIER.
//!
//! This file is the HTTP itself: reading the guest's request, reading a
//! server's raw response (the desktop's client), and writing what the
//! guest gets.

/// The most a request body may be.
pub const MAX_REQUEST_BODY: usize = 64 * 1024;
/// The most a response body may be.
pub const MAX_RESPONSE_BODY: usize = 1024 * 1024;
/// The most a request's or a response's head may be.
const MAX_HEAD: usize = 16 * 1024;

/// One request, as the guest wrote it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub method: String,
    /// The path and query, as written (`/xrpc/x?y=1`).
    pub target: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    /// The bytes as written.
    pub raw: Vec<u8>,
}

impl Request {
    /// The path without its query string (for the log).
    pub fn path(&self) -> &str {
        self.target.split(['?', '#']).next().unwrap_or("")
    }
}

/// One response.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    pub reason: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

/// Where a parse got to.
#[derive(Debug, PartialEq, Eq)]
pub enum Parsed<T> {
    /// More bytes needed.
    More,
    Done(T),
    /// Not HTTP the modem can take; the reason.
    Bad(String),
}

fn head_end(b: &[u8]) -> Option<usize> {
    b.windows(4).position(|w| w == b"\r\n\r\n").map(|i| i + 4)
}

fn header_lines(head: &str) -> Result<Vec<(String, String)>, String> {
    head.split("\r\n").skip(1).filter(|l| !l.is_empty()).map(|l| {
        let (k, v) = l.split_once(':').ok_or_else(|| format!("a header without a colon: {l:?}"))?;
        Ok((k.trim().to_string(), v.trim().to_string()))
    }).collect()
}

fn header<'a>(h: &'a [(String, String)], name: &str) -> Option<&'a str> {
    h.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
}

/// The guest's request, once it's all there.
pub fn parse_request(b: &[u8]) -> Parsed<Request> {
    let Some(end) = head_end(b) else {
        return if b.len() > MAX_HEAD { Parsed::Bad("the request's head is too long".into()) } else { Parsed::More };
    };
    let head = String::from_utf8_lossy(&b[..end - 4]).into_owned();
    let mut first = head.lines().next().unwrap_or("").split(' ');
    let (Some(method), Some(target), Some(version)) = (first.next(), first.next(), first.next()) else {
        return Parsed::Bad("the request line isn't METHOD /path HTTP/1.x".into());
    };
    if !version.starts_with("HTTP/1.") || !target.starts_with('/') || method.is_empty() || !method.bytes().all(|c| c.is_ascii_uppercase()) {
        return Parsed::Bad("the request line isn't METHOD /path HTTP/1.x".into());
    }
    let headers = match header_lines(&head) { Ok(h) => h, Err(e) => return Parsed::Bad(e) };
    if header(&headers, "transfer-encoding").is_some() {
        return Parsed::Bad("send a body with Content-Length, not chunked".into());
    }
    let len = match header(&headers, "content-length").map(|v| v.parse::<usize>()) {
        None => 0,
        Some(Ok(n)) => n,
        Some(Err(_)) => return Parsed::Bad("a Content-Length that isn't a number".into()),
    };
    if len > MAX_REQUEST_BODY { return Parsed::Bad(format!("the request body is over {MAX_REQUEST_BODY} bytes")); }
    if b.len() < end + len { return Parsed::More; }
    Parsed::Done(Request { method: method.into(), target: target.into(), headers, body: b[end..end + len].to_vec(), raw: b[..end + len].to_vec() })
}

/// A server's raw response (the desktop's), once it's all there: by
/// Content-Length, chunked, or (`closed`) up to the close.
pub fn parse_response(b: &[u8], closed: bool) -> Parsed<Response> {
    let Some(end) = head_end(b) else {
        return if b.len() > MAX_HEAD { Parsed::Bad("the response's head is too long".into()) }
            else if closed { Parsed::Bad("the server closed before a whole response".into()) } else { Parsed::More };
    };
    let head = String::from_utf8_lossy(&b[..end - 4]).into_owned();
    let line = head.lines().next().unwrap_or("");
    let mut parts = line.splitn(3, ' ');
    let (Some(version), Some(code)) = (parts.next(), parts.next()) else { return Parsed::Bad("not an HTTP response".into()) };
    let Ok(status) = code.parse::<u16>() else { return Parsed::Bad("not an HTTP response".into()) };
    if !version.starts_with("HTTP/") { return Parsed::Bad("not an HTTP response".into()); }
    let reason = parts.next().unwrap_or("").to_string();
    let headers = match header_lines(&head) { Ok(h) => h, Err(e) => return Parsed::Bad(e) };
    let rest = &b[end..];
    let body = if header(&headers, "transfer-encoding").is_some_and(|v| v.to_ascii_lowercase().contains("chunked")) {
        match dechunk(rest) {
            Parsed::Done(body) => body,
            Parsed::More if closed => return Parsed::Bad("the server closed inside a chunked body".into()),
            Parsed::More => return if rest.len() > MAX_RESPONSE_BODY + MAX_HEAD { Parsed::Bad(too_big()) } else { Parsed::More },
            Parsed::Bad(e) => return Parsed::Bad(e),
        }
    } else if let Some(n) = header(&headers, "content-length") {
        let Ok(n) = n.parse::<usize>() else { return Parsed::Bad("a Content-Length that isn't a number".into()) };
        if n > MAX_RESPONSE_BODY { return Parsed::Bad(too_big()); }
        if rest.len() < n {
            return if closed { Parsed::Bad("the server closed before the whole body".into()) } else { Parsed::More };
        }
        rest[..n].to_vec()
    } else if status == 204 || status == 304 || (100..200).contains(&status) {
        Vec::new()
    } else {
        if rest.len() > MAX_RESPONSE_BODY { return Parsed::Bad(too_big()); }
        if !closed { return Parsed::More; }
        rest.to_vec()
    };
    if body.len() > MAX_RESPONSE_BODY { return Parsed::Bad(too_big()); }
    Parsed::Done(Response { status, reason, headers, body })
}

fn too_big() -> String {
    format!("the response body is over {MAX_RESPONSE_BODY} bytes")
}

/// A chunked body's bytes, once the last chunk is in.
fn dechunk(mut b: &[u8]) -> Parsed<Vec<u8>> {
    let mut out = Vec::new();
    loop {
        let Some(nl) = b.windows(2).position(|w| w == b"\r\n") else { return Parsed::More };
        let size = String::from_utf8_lossy(&b[..nl]);
        let size = size.split(';').next().unwrap_or("").trim();
        let Ok(n) = usize::from_str_radix(size, 16) else { return Parsed::Bad("a bad chunk size".into()) };
        b = &b[nl + 2..];
        if n == 0 { return Parsed::Done(out); }
        if out.len() + n > MAX_RESPONSE_BODY { return Parsed::Bad(too_big()); }
        if b.len() < n + 2 { return Parsed::More; }
        out.extend_from_slice(&b[..n]);
        b = &b[n + 2..];
    }
}

/// The header that tells the guest a redirect was followed, and where to.
pub const FINAL_URL: &str = "X-Honeycrisp-Final-URL";

/// What the guest receives, the same from both platforms (mailbox #L10):
/// `HTTP/1.1`, the reason phrase from the status table (HTTP/2's is empty,
/// and a server's own isn't kept), the headers less those describing bytes
/// it doesn't get (the body is decoded and whole), our own Content-Length,
/// `X-Honeycrisp-Final-URL` when a redirect was followed, then the body.
pub fn synthesize(r: &Response, final_url: Option<&str>) -> Vec<u8> {
    let skip = ["content-length", "transfer-encoding", "content-encoding", "connection", "keep-alive"];
    let mut out = format!("HTTP/1.1 {} {}\r\n", r.status, reason_for(r.status)).into_bytes();
    for (k, v) in &r.headers {
        if skip.iter().any(|s| k.eq_ignore_ascii_case(s)) || k.eq_ignore_ascii_case(FINAL_URL) { continue; }
        out.extend_from_slice(format!("{k}: {v}\r\n").as_bytes());
    }
    if let Some(u) = final_url { out.extend_from_slice(format!("{FINAL_URL}: {u}\r\n").as_bytes()); }
    out.extend_from_slice(format!("Content-Length: {}\r\n\r\n", r.body.len()).as_bytes());
    out.extend_from_slice(&r.body);
    out
}

/// The standard reason phrases.
pub fn reason_for(status: u16) -> &'static str {
    match status {
        100 => "Continue", 101 => "Switching Protocols", 102 => "Processing", 103 => "Early Hints", 200 => "OK", 201 => "Created", 202 => "Accepted",
        203 => "Non-Authoritative Information", 204 => "No Content", 205 => "Reset Content", 206 => "Partial Content",
        207 => "Multi-Status", 208 => "Already Reported", 226 => "IM Used",
        300 => "Multiple Choices", 301 => "Moved Permanently", 302 => "Found", 303 => "See Other", 304 => "Not Modified",
        305 => "Use Proxy", 307 => "Temporary Redirect", 308 => "Permanent Redirect", 400 => "Bad Request", 401 => "Unauthorized",
        402 => "Payment Required", 403 => "Forbidden", 404 => "Not Found", 405 => "Method Not Allowed",
        406 => "Not Acceptable", 407 => "Proxy Authentication Required", 408 => "Request Timeout", 409 => "Conflict", 410 => "Gone", 411 => "Length Required",
        412 => "Precondition Failed", 413 => "Content Too Large", 414 => "URI Too Long", 415 => "Unsupported Media Type",
        416 => "Range Not Satisfiable", 417 => "Expectation Failed", 418 => "I'm a teapot", 421 => "Misdirected Request",
        422 => "Unprocessable Content", 423 => "Locked", 424 => "Failed Dependency", 425 => "Too Early", 426 => "Upgrade Required", 428 => "Precondition Required",
        429 => "Too Many Requests", 431 => "Request Header Fields Too Large", 451 => "Unavailable For Legal Reasons",
        500 => "Internal Server Error", 501 => "Not Implemented", 502 => "Bad Gateway", 503 => "Service Unavailable",
        504 => "Gateway Timeout", 505 => "HTTP Version Not Supported", 506 => "Variant Also Negotiates", 507 => "Insufficient Storage",
        508 => "Loop Detected", 510 => "Not Extended", 511 => "Network Authentication Required", _ => "Unknown",
    }
}

/// The request with the headers no page may set taken out (both
/// platforms: one filter, mailbox #L10), and their names, for the log.
pub fn filter(mut r: Request) -> (Request, Vec<String>) {
    let mut dropped = Vec::new();
    r.headers.retain(|(k, _)| {
        let bad = forbidden(k);
        if bad { dropped.push(k.clone()); }
        !bad
    });
    (r, dropped)
}

/// The request as the desktop's client sends it to `host` (with `port`
/// when it isn't 443): the filtered headers, its own Host, no compression
/// asked for, Connection: close, and a Content-Length for the body.
pub fn wire(r: &Request, host: &str, port: u16) -> Vec<u8> {
    let host = if port == 443 { host.to_string() } else { format!("{host}:{port}") };
    let mut out = format!("{} {} HTTP/1.1\r\nHost: {host}\r\n", r.method, r.target).into_bytes();
    for (k, v) in &r.headers { out.extend_from_slice(format!("{k}: {v}\r\n").as_bytes()); }
    out.extend_from_slice(b"Accept-Encoding: identity\r\nConnection: close\r\n");
    if !r.body.is_empty() || matches!(r.method.as_str(), "POST" | "PUT" | "PATCH") {
        out.extend_from_slice(format!("Content-Length: {}\r\n", r.body.len()).as_bytes());
    }
    out.extend_from_slice(b"\r\n");
    out.extend_from_slice(&r.body);
    out
}

/// Request headers a page may not set (the Fetch standard's forbidden
/// names, and its Proxy- and Sec- prefixes): on the web they're dropped
/// before the page's fetch, and the log says which.
pub fn forbidden(name: &str) -> bool {
    const NAMES: [&str; 21] = ["accept-charset", "accept-encoding", "access-control-request-headers", "access-control-request-method",
        "connection", "content-length", "cookie", "cookie2", "date", "dnt", "expect", "host", "keep-alive", "origin",
        "referer", "set-cookie", "te", "trailer", "transfer-encoding", "upgrade", "via"];
    let n = name.to_ascii_lowercase();
    NAMES.contains(&n.as_str()) || n.starts_with("proxy-") || n.starts_with("sec-")
}

// ---- the mode: a transport adapter -------------------------------------

use std::collections::VecDeque;

use super::tls::Pins;
use super::{Event, Failure, Scheme, Target, Transport};

/// The most redirects the desktop's client follows (as browsers, about).
pub const MAX_REDIRECTS: u8 = 5;

/// The honest reason when the page's fetch fails (mailbox #L10): the browser
/// gives the same error for all of these and won't say which.
pub const FETCH_REFUSED: &str = "the browser refused or couldn't reach it (CORS, network or certificate; it doesn't say which)";

enum Mode {
    /// Not fetch mode: bytes pass to the inner transport.
    Pass,
    /// Collecting the guest's request for `host:port`.
    Collect { host: String, port: u16, buf: Vec<u8> },
    /// The page is fetching it (web).
    Fetching { host: String, req: Request },
    /// The core's client, on hop `hops`: dialled (`up` once connected),
    /// collecting the raw response.
    Native { host: String, port: u16, req: Request, hops: u8, up: bool, resp: Vec<u8>, moved: Option<String>, asked: String },
    /// Done: the response is with the guest, the call ends.
    Done,
}

/// Fetch mode over any transport (the modem's outermost): `Https<Tls<Tcp>>`
/// on the desktop, `Https<Tls<Pipe>>` on the web. Every scheme but https://
/// passes straight through.
pub struct Https<T: Transport> {
    inner: T,
    mode: Mode,
    ready: VecDeque<Event>,
    /// The web's pins: a pinned host refuses https:// (the browser's fetch
    /// uses its own roots, so a pin can't apply; mailbox #L10).
    web_pins: Option<Pins>,
}

impl<T: Transport> Https<T> {
    /// `web_pins`: Some on the web (the page's pins, refused for https://),
    /// None on the desktop (the TLS beneath applies them).
    pub fn new(inner: T, web_pins: Option<Pins>) -> Self {
        Https { inner, mode: Mode::Pass, ready: VecDeque::new(), web_pins }
    }

    fn fail(&mut self, why: String) {
        self.inner.close();
        self.mode = Mode::Done;
        self.ready.push_back(Event::Failed(Failure::Failed(why)));
    }

    /// The request is all in: filter it, log it, run it.
    fn start(&mut self, host: String, port: u16, req: Request) {
        let (req, dropped) = filter(req);
        if !dropped.is_empty() {
            self.ready.push_back(Event::Note(format!("https://{host}: dropped headers a page may not set: {}", dropped.join(", "))));
        }
        let url = if port == 443 { format!("https://{host}{}", req.target) } else { format!("https://{host}:{port}{}", req.target) };
        if let Some(pins) = &self.web_pins {
            if pins.has(&host) {
                return self.fail(format!("{host} is pinned: use tls:// through the relay (the browser's fetch can't use a pin)"));
            }
        }
        if self.inner.fetch(&url, &req) {
            self.mode = Mode::Fetching { host, req };
            return;
        }
        let asked = format!("{} {}", req.method, req.path());
        self.dial_hop(host, port, req, 0, None, asked);
    }

    fn dial_hop(&mut self, host: String, port: u16, req: Request, hops: u8, moved: Option<String>, asked: String) {
        self.inner.dial(&Target { scheme: Scheme::Tls, host: host.clone(), port, url: String::new(), verify: true });
        self.mode = Mode::Native { host, port, req, hops, up: false, resp: Vec::new(), moved, asked };
    }

    /// The response is in: summarize it (what the guest asked, the status,
    /// where it ended), hand it over, end the call.
    fn done(&mut self, asked: &str, r: Response, final_url: Option<String>) {
        let via = final_url.as_deref().map_or(String::new(), |u| format!(" (redirected to {u})"));
        self.ready.push_back(Event::Http(format!("{asked} -> {}{via}", r.status)));
        self.ready.push_back(Event::Data(synthesize(&r, final_url.as_deref())));
        self.ready.push_back(Event::Closed);
        self.inner.close();
        self.mode = Mode::Done;
    }

    /// The desktop client's response so far (`closed`: the server's done).
    fn native_progress(&mut self, closed: bool) {
        let Mode::Native { host, port, req, hops, resp, moved, asked, .. } = &self.mode else { return };
        let r = match parse_response(resp, closed) {
            Parsed::More => return,
            Parsed::Bad(why) => return self.fail(format!("https://{host}: {why}")),
            Parsed::Done(r) => r,
        };
        let (host, port, req, hops, moved, asked) = (host.clone(), *port, req.clone(), *hops, moved.clone(), asked.clone());
        if matches!(r.status, 301 | 302 | 303 | 307 | 308) {
            if let Some(loc) = r.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case("location")).map(|(_, v)| v.clone()) {
                if hops >= MAX_REDIRECTS { return self.fail(format!("https://{host}: more than {MAX_REDIRECTS} redirects")); }
                let Some((nh, np, nt)) = resolve(&host, port, &loc) else {
                    return self.fail(format!("https://{host}: a redirect to {loc}, not an https:// URL"));
                };
                self.inner.close();
                let mut next = req;
                next.target = nt.clone();
                // 303, and 301/302 after a POST, become a GET (as browsers do).
                if r.status == 303 || (matches!(r.status, 301 | 302) && next.method == "POST") {
                    next.method = "GET".into();
                    next.body.clear();
                    // The body's gone, and what described it (as browsers do).
                    next.headers.retain(|(k, _)| !k.eq_ignore_ascii_case("content-type"));
                }
                let url = if np == 443 { format!("https://{nh}{nt}") } else { format!("https://{nh}:{np}{nt}") };
                self.ready.push_back(Event::Note(format!("https://{host}: {} redirect to {url}", r.status)));
                // Another origin (host or port; the scheme is always https):
                // the credentials stay behind, as fetch's do (reviewer #15).
                // Cookie and Proxy-Authorization never got this far (forbidden).
                if !nh.eq_ignore_ascii_case(&host) || np != port {
                    let before = next.headers.len();
                    next.headers.retain(|(k, _)| !k.eq_ignore_ascii_case("authorization"));
                    if next.headers.len() != before {
                        self.ready.push_back(Event::Note(format!("https://{host}: Authorization not sent on to {url} (another origin)")));
                    }
                }
                // The next hop's TCP checks the policy on its own resolved address.
                return self.dial_hop(nh, np, next, hops + 1, Some(url), asked);
            }
        }
        let _ = req;
        self.done(&asked, r, moved);
    }
}

/// A redirect's Location against `host:port`: (host, port, path), https only.
fn resolve(host: &str, port: u16, loc: &str) -> Option<(String, u16, String)> {
    if let Some(rest) = loc.strip_prefix("https://") {
        let (auth, path) = match rest.find('/') { Some(i) => (&rest[..i], &rest[i..]), None => (rest, "/") };
        let t = Target::parse(auth)?;
        let port = if auth.contains(':') { t.port } else { 443 };
        return Some((t.host, port, path.to_string()));
    }
    if loc.starts_with('/') && !loc.starts_with("//") { return Some((host.to_string(), port, loc.to_string())); }
    None
}

impl<T: Transport> Transport for Https<T> {
    fn dial(&mut self, target: &Target) {
        self.ready.clear();
        if target.scheme == Scheme::Https {
            // CONNECT now: the guest writes its request, then the call is made.
            self.mode = Mode::Collect { host: target.host.clone(), port: target.port, buf: Vec::new() };
            self.ready.push_back(Event::Connected(None));
        } else {
            self.mode = Mode::Pass;
            self.inner.dial(target);
        }
    }

    fn send(&mut self, b: &[u8]) {
        match &mut self.mode {
            Mode::Pass => self.inner.send(b),
            Mode::Collect { host, port, buf } => {
                buf.extend_from_slice(b);
                match parse_request(buf) {
                    Parsed::More => {}
                    Parsed::Bad(why) => { let h = host.clone(); self.fail(format!("https://{h}: {why}")); }
                    Parsed::Done(req) => { let (h, p) = (host.clone(), *port); self.start(h, p, req); }
                }
            }
            // One request a call: more from the guest goes nowhere.
            _ => {}
        }
    }

    fn poll(&mut self) -> Option<Event> {
        if let Some(e) = self.ready.pop_front() { return Some(e); }
        while let Some(e) = self.inner.poll() {
            match (&mut self.mode, e) {
                (Mode::Pass, e) => self.ready.push_back(e),
                (Mode::Fetching { host, req }, Event::Fetched(r, final_url)) => {
                    let (h, asked) = (host.clone(), format!("{} {}", req.method, req.path()));
                    if r.body.len() > MAX_RESPONSE_BODY { self.fail(format!("https://{h}: {}", too_big())); } else { self.done(&asked, r, final_url); }
                }
                (Mode::Fetching { host, .. }, Event::Failed(f)) => {
                    let h = host.clone();
                    let why = match f { Failure::Refused => "refused".to_string(), Failure::Failed(w) => w };
                    self.fail(format!("https://{h}: {why}"));
                }
                (Mode::Native { up, .. }, Event::Connected(addr)) => {
                    *up = true;
                    let Mode::Native { host, port, req, .. } = &self.mode else { unreachable!() };
                    let w = wire(req, host, *port);
                    if let Some(a) = addr { self.ready.push_back(Event::Note(format!("https://{host}: connected to {a}"))); }
                    self.inner.send(&w);
                }
                (Mode::Native { .. }, Event::Trusted(b)) => self.ready.push_back(Event::Trusted(b)),
                (Mode::Native { resp, .. }, Event::Data(d)) => {
                    resp.extend_from_slice(&d);
                    self.native_progress(false);
                }
                (Mode::Native { .. }, Event::Closed) => self.native_progress(true),
                (Mode::Native { host, .. }, Event::Failed(f)) => {
                    let h = host.clone();
                    let why = match f { Failure::Refused => "refused".to_string(), Failure::Failed(w) => w };
                    self.fail(format!("https://{h}: {why}"));
                }
                (_, Event::Note(n)) => self.ready.push_back(Event::Note(n)),
                _ => {}
            }
            if !self.ready.is_empty() { break; }
        }
        self.ready.pop_front()
    }

    fn close(&mut self) {
        self.mode = Mode::Pass;
        self.ready.clear();
        self.inner.close();
    }

    fn start_tls(&mut self, host: &str, verify: bool) -> bool {
        matches!(self.mode, Mode::Pass) && self.inner.start_tls(host, verify)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_is_read_once_its_body_is_in() {
        let req = b"POST /xrpc/com.atproto.server.createSession HTTP/1.1\r\nHost: bsky.social\r\nContent-Type: application/json\r\nContent-Length: 4\r\n\r\n{\"a\"";
        assert_eq!(parse_request(&req[..40]), Parsed::More);
        assert_eq!(parse_request(&req[..req.len() - 1]), Parsed::More, "the body isn't all in");
        let Parsed::Done(r) = parse_request(req) else { panic!() };
        assert_eq!((r.method.as_str(), r.target.as_str(), r.body.as_slice()), ("POST", "/xrpc/com.atproto.server.createSession", &b"{\"a\""[..]));
        assert_eq!(r.headers[1], ("Content-Type".to_string(), "application/json".to_string()));
        assert_eq!(r.raw, req.to_vec());
        let Parsed::Done(g) = parse_request(b"GET /x/y?actor=me&limit=3 HTTP/1.1\r\nHost: h\r\n\r\n") else { panic!() };
        assert_eq!((g.path(), g.body.len()), ("/x/y", 0));
    }

    #[test]
    fn bad_requests_say_why() {
        for (req, why) in [
            (&b"get / HTTP/1.1\r\n\r\n"[..], "request line"),
            (b"GET http://x/ HTTP/1.1\r\n\r\n", "request line"),
            (b"GET / FTP\r\n\r\n", "request line"),
            (b"GET / HTTP/1.1\r\nnope\r\n\r\n", "colon"),
            (b"POST / HTTP/1.1\r\nContent-Length: x\r\n\r\n", "Content-Length"),
            (b"POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n", "chunked"),
        ] {
            match parse_request(req) { Parsed::Bad(e) => assert!(e.contains(why), "{e}"), o => panic!("{o:?}") }
        }
        let big = format!("POST / HTTP/1.1\r\nContent-Length: {}\r\n\r\n", MAX_REQUEST_BODY + 1);
        assert!(matches!(parse_request(big.as_bytes()), Parsed::Bad(e) if e.contains("over")));
        assert!(matches!(parse_request(&vec![b'a'; MAX_HEAD + 1]), Parsed::Bad(_)));
    }

    #[test]
    fn a_response_by_length_by_chunks_or_to_the_close() {
        let r = b"HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 5\r\n\r\nhello";
        assert_eq!(parse_response(&r[..r.len() - 1], false), Parsed::More);
        let Parsed::Done(x) = parse_response(r, false) else { panic!() };
        assert_eq!((x.status, x.reason.as_str(), x.body.as_slice()), (200, "OK", &b"hello"[..]));
        let c = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n6;x=1\r\n world\r\n0\r\n\r\n";
        assert_eq!(parse_response(&c[..c.len() - 5], false), Parsed::More);
        let Parsed::Done(x) = parse_response(c, false) else { panic!() };
        assert_eq!(x.body, b"hello world");
        let u = b"HTTP/1.0 404 Not Found\r\n\r\nnope";
        assert_eq!(parse_response(u, false), Parsed::More, "to the close: not yet");
        let Parsed::Done(x) = parse_response(u, true) else { panic!() };
        assert_eq!((x.status, x.body.as_slice()), (404, &b"nope"[..]));
        let Parsed::Done(x) = parse_response(b"HTTP/1.1 204 No Content\r\n\r\n", false) else { panic!() };
        assert!(x.body.is_empty());
        assert!(matches!(parse_response(b"HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\nshort", true), Parsed::Bad(e) if e.contains("closed")));
        assert!(matches!(parse_response(b"SSH-2.0-x\r\n\r\n", false), Parsed::Bad(_)));
        let huge = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", MAX_RESPONSE_BODY + 1);
        assert!(matches!(parse_response(huge.as_bytes(), false), Parsed::Bad(e) if e.contains("over")));
    }

    #[test]
    fn the_guest_gets_http_1_1_with_a_content_length() {
        let r = Response { status: 200, reason: String::new(), body: b"{}".to_vec(), headers: vec![
            ("content-type".into(), "application/json".into()), ("content-encoding".into(), "br".into()),
            ("transfer-encoding".into(), "chunked".into()), ("content-length".into(), "999".into())] };
        assert_eq!(synthesize(&r, None), b"HTTP/1.1 200 OK\r\ncontent-type: application/json\r\nContent-Length: 2\r\n\r\n{}");
        // The phrase is the table's, never the server's (nor HTTP/2's empty one);
        // a redirect followed says where it ended; a forged final-URL header goes.
        let r = Response { status: 404, reason: "Nah".into(), body: vec![], headers: vec![(FINAL_URL.into(), "evil".into())] };
        assert_eq!(synthesize(&r, Some("https://b.example/x")), b"HTTP/1.1 404 Not Found\r\nX-Honeycrisp-Final-URL: https://b.example/x\r\nContent-Length: 0\r\n\r\n");
        assert_eq!(reason_for(299), "Unknown");
        // Verifier #22: the IANA registry's codes, 418 as everyone knows it.
        for (code, why) in [(102, "Processing"), (103, "Early Hints"), (207, "Multi-Status"), (208, "Already Reported"),
            (226, "IM Used"), (305, "Use Proxy"), (407, "Proxy Authentication Required"), (418, "I'm a teapot"),
            (423, "Locked"), (424, "Failed Dependency"), (506, "Variant Also Negotiates"), (507, "Insufficient Storage"),
            (508, "Loop Detected"), (510, "Not Extended"), (511, "Network Authentication Required")] {
            assert_eq!(reason_for(code), why, "{code}");
        }
    }

    #[test]
    fn one_filter_and_the_desktops_wire_request() {
        let Parsed::Done(r) = parse_request(b"POST /p?q=1 HTTP/1.1\r\nHost: spoof\r\nCookie: s=1\r\nAuthorization: Bearer x\r\nContent-Type: application/json\r\nContent-Length: 2\r\n\r\n{}") else { panic!() };
        let (r, dropped) = filter(r);
        assert_eq!(dropped, ["Host", "Cookie", "Content-Length"]);
        assert_eq!(wire(&r, "bsky.social", 443), b"POST /p?q=1 HTTP/1.1\r\nHost: bsky.social\r\nAuthorization: Bearer x\r\nContent-Type: application/json\r\nAccept-Encoding: identity\r\nConnection: close\r\nContent-Length: 2\r\n\r\n{}");
        let Parsed::Done(g) = parse_request(b"GET / HTTP/1.1\r\n\r\n") else { panic!() };
        assert_eq!(wire(&g, "localhost", 8443), b"GET / HTTP/1.1\r\nHost: localhost:8443\r\nAccept-Encoding: identity\r\nConnection: close\r\n\r\n");
    }

    #[test]
    fn forbidden_headers() {
        for h in ["Cookie", "Host", "origin", "Referer", "Sec-Fetch-Mode", "Proxy-Authorization", "Content-Length", "Connection"] {
            assert!(forbidden(h), "{h}");
        }
        for h in ["Authorization", "Content-Type", "Accept", "User-Agent", "atproto-accept-labelers"] {
            assert!(!forbidden(h), "{h}");
        }
    }

    // ---- the mode on the desktop: localhost HTTPS servers ----------------

    use super::super::policy::Policy;
    use super::super::tcp::Tcp;
    use super::super::tls::{Tls, Trust};
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    /// A localhost HTTPS server for `localhost` (a throwaway certificate,
    /// pinned by the caller): each connection's request is recorded and
    /// `answer` writes the reply.
    fn server(answer: fn(&str, u16) -> Vec<u8>) -> (u16, rustls::pki_types::CertificateDer<'static>, Arc<Mutex<Vec<String>>>) {
        let ck = rcgen::generate_simple_self_signed(vec!["localhost".into()]).unwrap();
        let cert = ck.cert.der().clone();
        let key = rustls::pki_types::PrivateKeyDer::try_from(ck.signing_key.serialize_der()).unwrap();
        let cfg = Arc::new(rustls::ServerConfig::builder_with_provider(super::super::tls::provider()).with_safe_default_protocol_versions().unwrap()
            .with_no_client_auth().with_single_cert(vec![cert.clone()], key).unwrap());
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let s2 = seen.clone();
        std::thread::spawn(move || {
            for c in l.incoming() {
                let Ok(c) = c else { break };
                let (cfg, seen) = (cfg.clone(), s2.clone());
                std::thread::spawn(move || {
                    let mut t = rustls::StreamOwned::new(rustls::ServerConnection::new(cfg).unwrap(), c);
                    let mut req = Vec::new();
                    let mut b = [0u8; 1024];
                    while !req.windows(4).any(|w| w == b"\r\n\r\n") {
                        match t.read(&mut b) { Ok(0) | Err(_) => return, Ok(n) => req.extend_from_slice(&b[..n]) }
                    }
                    let text = String::from_utf8_lossy(&req).into_owned();
                    seen.lock().unwrap().push(text.clone());
                    let _ = t.write_all(&answer(&text, port));
                    let _ = t.flush();
                    // keep-alive, as servers do: the client must end on the length
                    std::thread::sleep(Duration::from_millis(300));
                });
            }
        });
        (port, cert, seen)
    }

    fn pins(cert: &rustls::pki_types::CertificateDer<'static>) -> Pins {
        let mut p = Pins::default();
        p.add("localhost", cert.clone());
        p
    }

    /// Run one fetch-mode call through `t` with the guest's `request`: what
    /// came back, in order, until the call ended.
    fn call(t: &mut impl Transport, port: u16, request: &[u8]) -> Vec<Event> {
        t.dial(&Target { scheme: Scheme::Https, host: "localhost".into(), port, url: String::new(), verify: true });
        let mut got = Vec::new();
        let end = Instant::now() + Duration::from_secs(5);
        let mut sent = false;
        while Instant::now() < end {
            match t.poll() {
                Some(Event::Connected(None)) if !sent => { t.send(request); sent = true; got.push(Event::Connected(None)); }
                Some(e) => {
                    let last = matches!(e, Event::Closed | Event::Failed(_));
                    got.push(e);
                    if last { return got; }
                }
                None => std::thread::sleep(Duration::from_millis(2)),
            }
        }
        panic!("never ended: {got:?}");
    }

    fn body_of(got: &[Event]) -> String {
        got.iter().filter_map(|e| if let Event::Data(d) = e { Some(String::from_utf8_lossy(d).into_owned()) } else { None }).collect()
    }

    #[test]
    fn the_desktops_client_normalizes_a_chunked_answer() {
        let (port, cert, seen) = server(|_, _| b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nTransfer-Encoding: chunked\r\n\r\n7\r\n{\"a\": 1\r\n1\r\n}\r\n0\r\n\r\n".to_vec());
        let mut t = Https::new(Tls::new(Tcp::new(Policy::default()), Trust::new(pins(&cert))), None);
        let got = call(&mut t, port, b"GET /xrpc/x?actor=me HTTP/1.1\r\nHost: spoof\r\nCookie: session=1\r\nAccept: application/json\r\n\r\n");
        assert_eq!(body_of(&got), "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 8\r\n\r\n{\"a\": 1}");
        assert!(matches!(got.last(), Some(Event::Closed)), "then the call ends (the server kept it open)");
        assert!(got.contains(&Event::Http("GET /xrpc/x -> 200".into())), "{got:?}");
        assert!(got.iter().any(|e| matches!(e, Event::Note(n) if n.contains("dropped headers") && n.contains("Host, Cookie"))), "{got:?}");
        assert!(got.contains(&Event::Trusted(super::super::TrustBasis::Pin)));
        let req = seen.lock().unwrap()[0].clone();
        assert_eq!(req, format!("GET /xrpc/x?actor=me HTTP/1.1\r\nHost: localhost:{port}\r\nAccept: application/json\r\nAccept-Encoding: identity\r\nConnection: close\r\n\r\n"));
    }

    #[test]
    fn redirects_are_followed_and_said() {
        let (port, cert, seen) = server(|req, port| {
            if req.starts_with("POST /old") { format!("HTTP/1.1 303 See Other\r\nLocation: https://localhost:{port}/new\r\nContent-Length: 0\r\n\r\n").into_bytes() }
            else { b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok".to_vec() }
        });
        let mut t = Https::new(Tls::new(Tcp::new(Policy::default()), Trust::new(pins(&cert))), None);
        let got = call(&mut t, port, b"POST /old HTTP/1.1\r\nContent-Length: 1\r\n\r\nx");
        let body = body_of(&got);
        assert!(body.contains(&format!("X-Honeycrisp-Final-URL: https://localhost:{port}/new\r\n")) && body.ends_with("\r\n\r\nok"), "{body}");
        let seen = seen.lock().unwrap();
        assert!(seen[1].starts_with("GET /new HTTP/1.1"), "303: a GET, no body: {}", seen[1]);
        assert!(got.contains(&Event::Http(format!("POST /old -> 200 (redirected to https://localhost:{port}/new)"))), "{got:?}");
    }

    /// Reviewer #15: a hop to another origin (host or port) drops
    /// Authorization, as browsers' fetch does, so a Session's bearer token
    /// never follows a redirect off its service; a body cleared by a
    /// POST-to-GET takes its Content-Type with it. A same-origin hop keeps
    /// Authorization.
    #[test]
    fn a_cross_origin_hop_drops_authorization() {
        use std::sync::atomic::{AtomicU16, Ordering};
        static B: AtomicU16 = AtomicU16::new(0);
        let (b, cert_b, seen_b) = server(|_, _| b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok".to_vec());
        B.store(b, Ordering::SeqCst);
        let (a, cert_a, seen_a) = server(|req, _| {
            if req.starts_with("POST /away") || req.starts_with("GET /away") {
                format!("HTTP/1.1 302 Found\r\nLocation: https://localhost:{}/there\r\nContent-Length: 0\r\n\r\n", B.load(Ordering::SeqCst)).into_bytes()
            } else if req.starts_with("GET /here") {
                b"HTTP/1.1 302 Found\r\nLocation: /home\r\nContent-Length: 0\r\n\r\n".to_vec()
            } else { b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok".to_vec() }
        });
        let mut p = pins(&cert_a);
        p.add("localhost", cert_b);
        let mut t = Https::new(Tls::new(Tcp::new(Policy::default()), Trust::new(p)), None);
        let got = call(&mut t, a, b"POST /away HTTP/1.1\r\nAuthorization: Bearer TOKEN-1\r\nContent-Type: application/json\r\nX-Keep: 1\r\nContent-Length: 2\r\n\r\n{}");
        assert!(body_of(&got).ends_with("\r\n\r\nok"), "{got:?}");
        let there = seen_b.lock().unwrap()[0].clone();
        assert!(there.starts_with("GET /there HTTP/1.1"), "{there}");
        assert!(!there.contains("TOKEN-1") && !there.to_ascii_lowercase().contains("authorization"), "the token went cross-origin: {there}");
        assert!(!there.to_ascii_lowercase().contains("content-type"), "the body went, its type too: {there}");
        assert!(there.contains("X-Keep: 1\r\n"), "other headers stay: {there}");
        assert!(got.iter().any(|e| matches!(e, Event::Note(n) if n.contains("Authorization") && n.contains("another origin"))), "logged: {got:?}");
        // Same origin: kept.
        let got = call(&mut t, a, b"GET /here HTTP/1.1\r\nAuthorization: Bearer TOKEN-2\r\n\r\n");
        assert!(body_of(&got).ends_with("\r\n\r\nok"), "{got:?}");
        let home = seen_a.lock().unwrap().iter().find(|r| r.starts_with("GET /home")).cloned().unwrap();
        assert!(home.contains("Authorization: Bearer TOKEN-2\r\n"), "{home}");
    }

    #[test]
    fn a_redirect_hop_meets_the_deny_list() {
        let (target, cert2, _) = server(|_, _| b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nno".to_vec());
        let (port, cert, _) = server(|_, _| b"HTTP/1.1 302 Found\r\nLocation: /x\r\nContent-Length: 0\r\n\r\n".to_vec());
        let _ = (target, cert2);
        // Denied: the port the redirect goes on to (the same host here; a hop's dial checks).
        let deny = Policy::parse(&format!("127.0.0.1:{port}, [::1]:{port}")).unwrap();
        let mut t = Https::new(Tls::new(Tcp::new(deny), Trust::new(pins(&cert))), None);
        let got = call(&mut t, port, b"GET / HTTP/1.1\r\n\r\n");
        match got.last() { Some(Event::Failed(Failure::Failed(w))) => assert!(w.contains("deny list"), "{w}"), e => panic!("{e:?}") }
    }

    #[test]
    fn a_bad_request_and_a_pinned_host_on_the_web_fail_with_reasons() {
        let mut t = Https::new(super::super::Loopback::default(), None);
        let got = call(&mut t, 443, b"BREW /pot HTCPCP/1.0\r\n\r\n");
        assert!(matches!(got.last(), Some(Event::Failed(Failure::Failed(w))) if w.contains("request line")), "{got:?}");
        let mut p = Pins::default();
        let ck = rcgen::generate_simple_self_signed(vec!["localhost".into()]).unwrap();
        p.add("localhost", ck.cert.der().clone());
        let mut t = Https::new(super::super::Loopback::default(), Some(p));
        let got = call(&mut t, 443, b"GET / HTTP/1.1\r\n\r\n");
        assert!(matches!(got.last(), Some(Event::Failed(Failure::Failed(w))) if w.contains("pinned: use tls://") || w.contains("is pinned")), "{got:?}");
    }

    /// The whole desktop path: AT commands on the SCC, the modem, fetch
    /// mode, the native client, a localhost HTTPS server; and ATI after a
    /// failure.
    #[test]
    fn the_modem_does_fetch_mode_end_to_end() {
        use super::super::Modem;
        use crate::scc::Scc;
        let (port, cert, _) = server(|_, _| b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhello".to_vec());
        let mut m = Modem::new(Box::new(Https::new(Tls::new(Tcp::new(Policy::default()), Trust::new(pins(&cert))), None)));
        let mut scc = Scc::new();
        let (mut now, mut got) = (0u64, Vec::<u8>::new());
        let mut say = |m: &mut Modem, scc: &mut Scc, got: &mut Vec<u8>, typed: &[u8], want: &str| {
            let from = got.len();
            scc.a.tx.extend_from_slice(typed);
            let end = Instant::now() + Duration::from_secs(5);
            while !String::from_utf8_lossy(&got[from..]).contains(want) {
                assert!(Instant::now() < end, "never {want:?}: {:?}", String::from_utf8_lossy(got));
                now += crate::timing::TICKS_LINE * 20;
                m.step(&mut scc.a, now);
                while let Some(b) = scc.a.rx.pop_front() { got.push(b); }
                std::thread::sleep(Duration::from_micros(200));
            }
        };
        say(&mut m, &mut scc, &mut got, b"ATE0\r", "OK");
        say(&mut m, &mut scc, &mut got, format!("ATDT https://localhost:{port}\r").as_bytes(), "CONNECT");
        say(&mut m, &mut scc, &mut got, b"GET /hi HTTP/1.1\r\n\r\n", "NO CARRIER");
        let text = String::from_utf8_lossy(&got).into_owned();
        assert!(text.contains("HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhello\r\nNO CARRIER"), "{text:?}");
        assert_eq!(m.log()[0].http.as_deref(), Some("GET /hi -> 200"));
        assert_eq!(m.log()[0].target, format!("https://localhost:{port}"));
        say(&mut m, &mut scc, &mut got, format!("ATDT https://localhost:{port}\r").as_bytes(), "CONNECT");
        say(&mut m, &mut scc, &mut got, b"NOT HTTP\r\n\r\n", "NO CARRIER");
        say(&mut m, &mut scc, &mut got, b"ATI\r", "OK");
        assert!(String::from_utf8_lossy(&got).contains("LAST: https://localhost"), "{:?}", String::from_utf8_lossy(&got));
    }
}
