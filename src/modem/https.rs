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
        100 => "Continue", 101 => "Switching Protocols", 200 => "OK", 201 => "Created", 202 => "Accepted",
        203 => "Non-Authoritative Information", 204 => "No Content", 205 => "Reset Content", 206 => "Partial Content",
        300 => "Multiple Choices", 301 => "Moved Permanently", 302 => "Found", 303 => "See Other", 304 => "Not Modified",
        307 => "Temporary Redirect", 308 => "Permanent Redirect", 400 => "Bad Request", 401 => "Unauthorized",
        402 => "Payment Required", 403 => "Forbidden", 404 => "Not Found", 405 => "Method Not Allowed",
        406 => "Not Acceptable", 408 => "Request Timeout", 409 => "Conflict", 410 => "Gone", 411 => "Length Required",
        412 => "Precondition Failed", 413 => "Content Too Large", 414 => "URI Too Long", 415 => "Unsupported Media Type",
        416 => "Range Not Satisfiable", 417 => "Expectation Failed", 421 => "Misdirected Request",
        422 => "Unprocessable Content", 425 => "Too Early", 426 => "Upgrade Required", 428 => "Precondition Required",
        429 => "Too Many Requests", 431 => "Request Header Fields Too Large", 451 => "Unavailable For Legal Reasons",
        500 => "Internal Server Error", 501 => "Not Implemented", 502 => "Bad Gateway", 503 => "Service Unavailable",
        504 => "Gateway Timeout", 505 => "HTTP Version Not Supported", _ => "Unknown",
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
}
