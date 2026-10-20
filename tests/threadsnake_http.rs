//! json and http in Threadsnake (design honeycrisp-modem U9, mailbox #L10):
//! the libraries from their disk (DECK, drive 2), the desktop's modem in
//! fetch mode, a localhost HTTPS server with a throwaway certificate pinned
//! for localhost. No external network.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

use honeycrisp::modem::https::Https;
use honeycrisp::modem::policy::Policy;
use honeycrisp::modem::tcp::Tcp;
use honeycrisp::modem::tls::{Pins, Tls, Trust};
use honeycrisp::modem::Modem;
use honeycrisp::threadsnake::Repl;

type Seen = Arc<Mutex<Vec<String>>>;

/// A localhost HTTPS server: each request (head and body) is recorded and
/// `answer` gives the reply. Returns the port and the pins for it.
fn server(answer: fn(&str) -> String) -> (u16, Pins, Seen) {
    let ck = rcgen::generate_simple_self_signed(vec!["localhost".into()]).unwrap();
    let cert = ck.cert.der().clone();
    let key = rustls::pki_types::PrivateKeyDer::try_from(ck.signing_key.serialize_der()).unwrap();
    let cfg = Arc::new(rustls::ServerConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .with_safe_default_protocol_versions().unwrap().with_no_client_auth().with_single_cert(vec![cert.clone()], key).unwrap());
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let seen: Seen = Arc::new(Mutex::new(Vec::new()));
    let s2 = seen.clone();
    std::thread::spawn(move || {
        for c in l.incoming() {
            let Ok(c) = c else { break };
            let (cfg, seen) = (cfg.clone(), s2.clone());
            std::thread::spawn(move || {
                let mut t = rustls::StreamOwned::new(rustls::ServerConnection::new(cfg).unwrap(), c);
                let mut req = Vec::new();
                let mut b = [0u8; 2048];
                loop {
                    if let Some(end) = req.windows(4).position(|w| w == b"\r\n\r\n") {
                        let head = String::from_utf8_lossy(&req[..end]).to_ascii_lowercase();
                        let len = head.lines().find_map(|l| l.strip_prefix("content-length:")).map_or(0, |v| v.trim().parse::<usize>().unwrap_or(0));
                        if req.len() >= end + 4 + len { break; }
                    }
                    match t.read(&mut b) { Ok(0) | Err(_) => return, Ok(n) => req.extend_from_slice(&b[..n]) }
                }
                let text = String::from_utf8_lossy(&req).into_owned();
                seen.lock().unwrap().push(text.clone());
                let _ = t.write_all(answer(&text).as_bytes());
                let _ = t.flush();
                t.conn.send_close_notify();
                let _ = t.flush();
            });
        }
    });
    let mut pins = Pins::default();
    pins.add("localhost", cert);
    (port, pins, seen)
}

fn machine(pins: Pins) -> Repl {
    let mut r = Repl::boot().unwrap();
    r.insert_disk_at(1, &honeycrisp::deck::image().unwrap()).unwrap();
    let t = Https::new(Tls::new(Tcp::new(Policy::default()), Trust::new(pins)), None);
    r.m.sys.modem = Some(Modem::new(Box::new(t)));
    assert_eq!(r.exec("import json, http", 30_000).unwrap().text, "");
    r
}

fn run(r: &mut Repl, code: &str) -> String {
    r.load_program(&format!("import json, http\n{code}\n")).unwrap();
    r.exec("run()", 40_000).unwrap().text
}

fn reply(status: &str, ctype: &str, body: &str) -> String {
    format!("HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\n\r\n{body}", body.len())
}

/// The oracle: the same json program on CPython and on the machine.
#[test]
fn json_on_cpython_and_on_the_machine() {
    let prog = r#"import json
v = json.loads('{"a": [1, -2, true, false, null], "b": "x\\"y\\\\z\\n", "c": {}, "d": [], "e": "\\u0041\\t"}')
print(sorted(v.keys()))
print(v['a'], repr(v['b']), v['c'], v['d'], repr(v['e']))
print(json.dumps({'k': [1, 2, None, True], 's': 'q"\\\n', 'n': {}}))
print(json.dumps([]), json.dumps('a\tb'), json.dumps(-7))
print(json.loads('["a\\"b", "c\\\\", "\\\\\\"q", {"k\\"": [1,{"x":[]},-3]}]'))
print(json.loads(' {"a" : [ true , false , null ] , "b":{} } '), json.loads('7'), json.loads('"s"'), json.loads('[]'))
for bad in ['{"a" 1}', '[1, 2', '"open', 'nul', '{"a": 1} x', '[1 2]', '{"a":1,}', '[,1]', '{"a":1 "b":2}', '[1,]', '{]', '[}', 'tru', '[]]', '{"a":}', '', '{"a":1}}', '["x" "y"]', '{1:2}', '"a\\"', '{"a":"b":"c"}', '[1:2]', ',', '"x"]']:
    try:
        json.loads(bad)
    except ValueError as e:
        print('bad', type(e).__name__)
"#;
    let Ok(py) = std::process::Command::new("python3").arg("-c").arg(prog).output() else {
        return honeycrisp::machine::gate_missing("python3 (the CPython oracle)");
    };
    assert!(py.status.success(), "{}", String::from_utf8_lossy(&py.stderr));
    let want = String::from_utf8_lossy(&py.stdout).into_owned();
    let mut r = machine(Pins::default());
    r.load_program(prog).unwrap();
    assert_eq!(r.exec("run()", 40_000).unwrap().text, want);
}

/// The deviations: escapes become UTF-8 bytes (strs are bytes); no floats.
#[test]
fn json_unicode_and_numbers() {
    let mut r = machine(Pins::default());
    let o = run(&mut r, r#"s = json.loads('"\\u00e9\\ud83d\\ude00!"')
print([ord(c) for c in s])
print(repr(json.loads('[1.5, 2e3, 7]')))"#);
    assert_eq!(o, "[195, 169, 240, 159, 152, 128, 33]\n['1.5', '2e3', 7]\n");
}

#[test]
fn http_get_post_and_the_text_rule() {
    let (port, pins, seen) = server(|req| {
        if req.starts_with("POST /echo") {
            let body = req.split("\r\n\r\n").nth(1).unwrap_or("").to_string();
            reply("200 OK", "application/json", &format!("{{\"got\": {body}}}"))
        } else if req.starts_with("GET /big") {
            reply("200 OK", "text/plain", &"y".repeat(70_000))
        } else if req.starts_with("GET /garbage") {
            "NOT HTTP AT ALL\r\n\r\n".into()
        } else if req.starts_with("GET /moved") {
            "HTTP/1.1 302 Found\r\nLocation: /profile\r\nContent-Length: 0\r\n\r\n".into()
        } else {
            // A display name with an accent and an emoji, as Bluesky's are.
            reply("200 OK", "application/json; charset=utf-8", "{\"displayName\": \"Caf\u{e9} \u{1F600}\", \"followersCount\": 42}")
        }
    });
    let mut r = machine(pins);
    let o = run(&mut r, &format!(r#"r = http.get('https://localhost:{port}/profile?actor=x')
print(r, r.status, r.ok, r.headers['content-type'])
p = r.json()
print(p['displayName'] == r.json()['displayName'], p['followersCount'], http.ascii(p['displayName']))
print(r.text)
print(len(r.content), len(r.text), r.text is r.text)
q = http.post('https://localhost:{port}/echo', json={{'text': 'hi', 'n': 1}})
print(q.json())
m = http.get('https://localhost:{port}/moved')
print(m.status, m.url)
try:
    http.get('https://localhost:{port}/big')
except http.HTTPError as e:
    print('big', e)
try:
    http.get('https://localhost:{port}/garbage')
except http.HTTPError as e:
    print('garbage', e)"#));
    let lines: Vec<&str> = o.lines().collect();
    assert_eq!(lines[0], "<Response 200> 200 True application/json; charset=utf-8", "{o}");
    assert_eq!(lines[1], "True 42 Caf? ?", "http.ascii: .text's rule, for one string");
    assert_eq!(lines[2], "{\"displayName\": \"Caf? ?\", \"followersCount\": 42}", "non-ASCII as '?' in .text");
    assert_eq!(lines[3], "51 47 True", ".content keeps the UTF-8 bytes (é 2, the emoji 4); .text one ? each, made once (verifier #21)");
    assert_eq!(lines[4], "{'got': {'text': 'hi', 'n': 1}}");
    assert_eq!(lines[5], format!("200 https://localhost:{port}/profile"), "redirected: url says where");
    assert_eq!(lines[6], "big the response is over 65,000 bytes, more than a str holds here", "a str is at most 64 KB (deviations)");
    assert!(lines[7].starts_with("garbage https://localhost") && lines[7].ends_with(": not an HTTP response"), "the modem's reason (ATI's LAST), not just 'no response' (verifier #22): {}", lines[7]);
    let posted = seen.lock().unwrap().iter().find(|s| s.starts_with("POST")).cloned().unwrap();
    assert!(posted.contains("Content-Type: application/json\r\n") && posted.ends_with("{\"text\": \"hi\", \"n\": 1}"), "{posted}");
}

/// Credentials stay off the screen and out of reprs (mailbox #L10, #L11;
/// reviewer #13 F3, #14; verifier #19): an attached agent is shown the
/// text screen and each global's repr. The password is typed at the real
/// keyboard into http.getpass, which doesn't echo it.
#[test]
fn a_login_keeps_its_password_and_token_off_the_screen_and_out_of_every_repr() {
    let (port, pins, seen) = server(|req| {
        if req.starts_with("POST /xrpc/com.atproto.server.createSession") {
            if req.contains("\"password\": \"hunter2-app-pw\"") { reply("200 OK", "application/json", "{\"accessJwt\": \"JWT-SECRET-123\", \"handle\": \"me\"}") }
            else { reply("401 Unauthorized", "application/json", "{}") }
        } else if req.contains("Authorization: Bearer JWT-SECRET-123\r\n") {
            reply("200 OK", "application/json", "{\"feed\": []}")
        } else {
            reply("401 Unauthorized", "application/json", "{}")
        }
    });
    let mut r = machine(pins);
    r.load_program(&format!(r#"import json, http
pw = http.getpass('App password: ')
s = http.login('https://localhost:{port}', 'me', pw)
print(pw, s)
print(s.get('/xrpc/app.bsky.feed.getTimeline?limit=5').json())
g = globals()
print(any(('hunter2' in repr(g[k]) or 'JWT-SECRET' in repr(g[k])) for k in g))
"#)).unwrap();
    r.type_line("run()");
    for _ in 0..2000 {
        if String::from_utf8_lossy(&r.m.sys.scc.b.tx).contains("App password: ") { break; }
        r.frames(1);
    }
    for c in "hunter2-app-px\x08w".bytes().chain([b'\r']) {
        r.m.sys.adb.key_down(c);
        r.frames(3);
        r.m.sys.adb.key_up();
        r.frames(3);
    }
    let o = r.exec("", 40_000).unwrap().text;
    assert!(o.contains(&format!("App password: \r\n<secret> <Session https://localhost:{port}, credentials hidden>\r\n{{'feed': []}}\r\nFalse")) || o.contains(&format!("App password: \n<secret> <Session https://localhost:{port}, credentials hidden>\n{{'feed': []}}\nFalse")), "{o:?}");
    assert_eq!(seen.lock().unwrap().len(), 2, "logged in (the backspace was honoured) and used the token");
    let screen = honeycrisp::threadsnake::screen(&r.m).join("\n");
    let serial = String::from_utf8_lossy(&r.m.sys.scc.b.tx).into_owned();
    for (what, text) in [("screen", &screen), ("serial", &serial)] {
        for secret in ["hunter", "app-p", "JWT-SECRET", "***"] {
            assert!(!text.contains(secret), "{secret:?} on the {what}:\n{text}");
        }
    }
}

/// The shipped demo (examples/modem_demo/bsky.py), its BASE pointed at a
/// localhost server answering as Bluesky's public API does, with a feed of
/// the real one's size (five posts, about 40 KB: each embeds its author).
#[test]
fn the_bluesky_demo_against_a_localhost_api() {
    let (port, pins, seen) = server(|req| {
        if req.starts_with("GET /xrpc/app.bsky.actor.getProfile?actor=bsky.app ") {
            reply("200 OK", "application/json; charset=utf-8", "{\"did\": \"did:plc:z\", \"handle\": \"bsky.app\", \"displayName\": \"Bluesky\", \"description\": \"official Bluesky account (check username\u{1F446})\\n\\nBugs, feature requests, feedback: support@bsky.app\", \"followersCount\": 35313399, \"postsCount\": 883}")
        } else if req.starts_with("GET /xrpc/app.bsky.feed.getAuthorFeed?actor=bsky.app&limit=5&filter=posts_no_replies ") {
            let pad = "x".repeat(7000);
            let post = |who: &str, at: &str, text: &str| format!("{{\"post\": {{\"uri\": \"at://z\", \"author\": {{\"handle\": \"{who}\", \"avatar\": \"https://cdn/{pad}\", \"labels\": []}}, \"record\": {{\"$type\": \"app.bsky.feed.post\", \"createdAt\": \"{at}\", \"text\": \"{text}\"}}, \"likeCount\": 12}}}}");
            let feed = [
                post("bsky.app", "2026-10-19T20:53:01.192Z", "if you remember none pizza with left beef, it\u{2019}s time to start taking a daily multivitamin and calling your mother"),
                post("someone.bsky.social", "2026-10-19T18:09:47.528Z", "a repost"),
                post("bsky.app", "2026-10-15T22:05:11.068Z", "\u{1F642}"),
                post("bsky.app", "2026-10-14T09:00:00.000Z", ""),
                post("bsky.app", "2026-10-13T09:00:00.000Z", "short"),
            ].join(", ");
            reply("200 OK", "application/json; charset=utf-8", &format!("{{\"feed\": [{feed}], \"cursor\": \"c\"}}"))
        } else {
            reply("404 Not Found", "application/json", "{}")
        }
    });
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/modem_demo/bsky.py")).unwrap();
    assert!(src.contains("BASE = 'https://public.api.bsky.app'\n"));
    let src = src.replace("BASE = 'https://public.api.bsky.app'\n", &format!("BASE = 'https://localhost:{port}'\n"));
    let mut r = machine(pins);
    r.load_program(&src).unwrap();
    let out = r.exec("run()", 40_000).unwrap();
    eprintln!("the demo took {} frames ({:.1} s)", out.frames, out.frames as f64 / 60.0);
    assert_eq!(out.text, format!("Dialling localhost:{port}...
Bluesky
@bsky.app
35313399 followers, 883 posts
official Bluesky account (check
username?) Bugs, feature requests,
feedback: support@bsky.app

Latest posts:
10-19 20:53
  if you remember none pizza with left
  beef, it's time to start taking a...
10-19 18:09 (repost)
  a repost
10-15 22:05
  ?
10-14 09:00
  (no text)
10-13 09:00
  short
"));
    assert_eq!(seen.lock().unwrap().len(), 2);
    for line in out.text.lines() { assert!(line.len() <= 39, "a 40-column line wraps: {line:?}"); }
}

/// A str as a Threadsnake literal, byte for byte (\xNN for the rest).
fn literal(s: &str) -> String {
    s.bytes().map(|b| if (32..127).contains(&b) && b != b'\\' && b != b'\'' { (b as char).to_string() } else { format!("\\x{b:02x}") }).collect()
}

/// The lead, after the heap-fragmentation verdict: json.dumps of a real
/// feed's shape (tests/fixtures/bsky_feed_shape.json: the bsky.app feed's
/// structure and sizes, 38 KB, every string replaced, escapes and
/// non-ASCII put back) matches CPython. One flat list of every token ran
/// past what the heap holds in one piece; each container joins its own.
#[test]
fn json_round_trips_a_real_shaped_feed() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/bsky_feed_shape.json");
    let feed = std::fs::read_to_string(path).unwrap();
    let Ok(py) = std::process::Command::new("python3").arg("-c")
        .arg("import json,sys; sys.stdout.write(json.dumps(json.loads(open(sys.argv[1], encoding='utf-8').read()), ensure_ascii=False) + chr(10))")
        .arg(path).output() else { return honeycrisp::machine::gate_missing("python3 (the CPython oracle)") };
    assert!(py.status.success(), "{}", String::from_utf8_lossy(&py.stderr));
    let want = String::from_utf8(py.stdout).unwrap();
    let mut r = machine(Pins::default());
    r.load_program(&format!("import json\nB = '{}'\nv = json.loads(B)\nB = None\nprint(json.dumps(v))\n", literal(&feed))).unwrap();
    let got = r.exec("run()", 40_000).unwrap().text;
    assert!(got == want, "differs from CPython at byte {:?}: {:?}", got.bytes().zip(want.bytes()).position(|(a, b)| a != b), &got[..got.len().min(200)]);
}

/// The lead: typographic punctuation reads as its ASCII look-alike on the
/// text screen ("I've", not "I?ve"); anything else non-ASCII is still '?'.
/// The expectation comes from CPython applying the same table.
#[test]
fn ascii_maps_typographic_punctuation() {
    let text = "it\u{2018}s \u{2019}em: \u{201C}ok\u{201D} \u{2013} a\u{2014}b\u{2026} x\u{00A0}y \u{2022} caf\u{00E9} \u{1F600}!";
    let Ok(py) = std::process::Command::new("python3").arg("-c").arg(r#"import sys
t = sys.argv[1]
for a, b in (('‘', "'"), ('’', "'"), ('“', '"'), ('”', '"'), ('–', '-'), ('—', '-'), ('…', '...'), (' ', ' '), ('•', '*')):
    t = t.replace(a, b)
sys.stdout.write(''.join(c if ord(c) < 128 else '?' for c in t) + chr(10))"#).arg(text).output()
    else { return honeycrisp::machine::gate_missing("python3 (the CPython oracle)") };
    let want = String::from_utf8(py.stdout).unwrap();
    assert_eq!(want, "it's 'em: \"ok\" - a-b... x y * caf? ?!\n");
    let mut r = machine(Pins::default());
    r.load_program(&format!("import http\nprint(http.ascii('{}'))\n", literal(text))).unwrap();
    assert_eq!(r.exec("run()", 40_000).unwrap().text, want);
}
