//! A Hayes-compatible modem on the SCC's channel A, the modem port
//! (design honeycrisp-modem, Part 1). It sits between the channel's host
//! side (`tx`, `rx`, the DCD/CTS pins, DTR from WR5) and a `Transport`
//! that carries the bytes (a loopback here; TCP on the desktop, a
//! WebSocket on the web).
//!
//! NOT-FROM-SCHEMATIC: a modem is outside the machine. The command set
//! follows the Hayes AT conventions; the dialled "number" is a host:port.

use std::collections::VecDeque;

pub mod https;
pub mod pipe;
#[cfg(test)]
mod rom_natives;
pub mod policy;
#[cfg(not(target_arch = "wasm32"))]
pub mod tcp;
pub mod tls;

use crate::scc::Channel;
use crate::timing::TICKS_PER_SECOND;

/// How a dial reaches its host.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Scheme {
    /// Plain TCP (`ATDT host:port`).
    Tcp,
    /// TCP with TLS done by Honeycrisp (`ATDT tls://host:port`).
    Tls,
    /// A WebSocket service (`ATDT wss://…`), dialled as a URL.
    Ws,
    /// Fetch mode (`ATDT https://host`, U9): one HTTP request and its
    /// response, the same on both platforms (https.rs).
    Https,
}

/// A dialled destination.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub scheme: Scheme,
    pub host: String,
    pub port: u16,
    /// The whole URL, for `Scheme::Ws`; empty otherwise.
    pub url: String,
    /// Check the server's certificate (a TLS dial). `,0` after the
    /// number turns it off for this call (CERT_NONE), and the log says so.
    pub verify: bool,
}

impl Target {
    /// Parse the text after `ATD[T|P]`: `host[:port]`, `tls://host[:port]`,
    /// `ws://…` or `wss://…`. Quotes and spaces are dropped, as a Hayes
    /// modem drops them from a number.
    pub fn parse(s: &str) -> Option<Target> {
        let s: String = s.chars().filter(|&c| c != '"' && c != ' ').collect();
        let lower = s.to_ascii_lowercase();
        if lower.starts_with("tls://") {
            if let Some(rest) = s.strip_suffix(",0") {
                let t = Target::parse(rest)?;
                return Some(Target { verify: false, ..t });
            }
        }
        if lower.starts_with("wss://") || lower.starts_with("ws://") {
            let tls = lower.starts_with("wss://");
            let rest = &s[if tls { 6 } else { 5 }..];
            let auth = rest.split('/').next().unwrap_or("");
            let (host, port) = split_port(auth, if tls { 443 } else { 80 })?;
            return Some(Target { scheme: Scheme::Ws, host, port, url: s, verify: true });
        }
        let (scheme, rest, default) = if lower.starts_with("https://") {
            (Scheme::Https, s[8..].trim_end_matches('/'), 443)
        } else if lower.starts_with("tls://") {
            (Scheme::Tls, &s[6..], 443)
        } else if lower.starts_with("tcp://") {
            (Scheme::Tcp, &s[6..], 23)
        } else {
            (Scheme::Tcp, &s[..], 23)
        };
        let (host, port) = split_port(rest, default)?;
        Some(Target { scheme, host, port, url: String::new(), verify: true })
    }

    /// `host:port`, with the scheme when it isn't plain TCP.
    pub fn describe(&self) -> String {
        match self.scheme {
            Scheme::Tcp => format!("{}:{}", self.host, self.port),
            Scheme::Tls => format!("tls://{}:{}{}", self.host, self.port, if self.verify { "" } else { ",0" }),
            Scheme::Ws => self.url.clone(),
            Scheme::Https if self.port == 443 => format!("https://{}", self.host),
            Scheme::Https => format!("https://{}:{}", self.host, self.port),
        }
    }
}

fn split_port(s: &str, default: u16) -> Option<(String, u16)> {
    let (host, port) = match s.rsplit_once(':') {
        Some((h, p)) if !h.contains(':') || h.starts_with('[') => (h, p.parse().ok()?),
        _ => (s, default),
    };
    let host = host.trim_start_matches('[').trim_end_matches(']');
    if host.is_empty() || port == 0 { return None; }
    if !host.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':' | '_')) { return None; }
    Some((host.to_string(), port))
}

/// Why a dial didn't connect.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// The host refused the connection: `BUSY`.
    Refused,
    /// Anything else (no route, no such host, the policy, TLS): `NO CARRIER`,
    /// with the reason readable by `ATI`.
    Failed(String),
}

/// How a TLS call's server was trusted (mailbox #12, modem-reviewer).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrustBasis {
    /// Its certificate checked out against the webpki roots.
    Roots,
    /// It presented the certificate pinned for its name.
    Pin,
    /// Not checked: CERT_NONE, asked for by the guest.
    Unchecked,
}

impl TrustBasis {
    pub fn words(self) -> &'static str {
        match self {
            TrustBasis::Roots => "checked against the roots",
            TrustBasis::Pin => "pinned certificate",
            TrustBasis::Unchecked => "certificate not checked",
        }
    }
    pub fn name(self) -> &'static str {
        match self { TrustBasis::Roots => "roots", TrustBasis::Pin => "pin", TrustBasis::Unchecked => "none" }
    }
}

/// What a transport reports.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// A TLS call's handshake is done, and this is how its server was
    /// trusted (just before its Connected).
    Trusted(TrustBasis),
    /// The call is up; the peer's resolved address, when the transport
    /// knows it (mailbox #9 R1: with no destination policy, the log of
    /// where calls went is the record).
    Connected(Option<String>),
    Data(Vec<u8>),
    /// The far end closed (or the connection broke).
    Closed,
    Failed(Failure),
    /// A line for the host's log (fetch mode's dropped headers, say).
    Note(String),
    /// Fetch mode's summary of the call (`GET /path -> 200`), for its log.
    Http(String),
    /// The page's fetch is done (web): the response, and the final URL
    /// when a redirect was followed.
    Fetched(https::Response, Option<String>),
}

/// Carries a call's bytes. Nothing here blocks: `dial` starts a call that
/// completes later as `Event::Connected` or `Event::Failed`, which `poll`
/// returns at a later step.
pub trait Transport: Send {
    fn dial(&mut self, target: &Target);
    fn send(&mut self, b: &[u8]);
    fn poll(&mut self) -> Option<Event>;
    fn close(&mut self);
    /// Upgrade the call in place to TLS with `host` (AT+TLS). It completes
    /// as `Event::Connected` (secured) or `Event::Failed`. False: this
    /// transport can't.
    fn start_tls(&mut self, _host: &str, _verify: bool) -> bool {
        false
    }
    /// Make fetch mode's request with the platform's own HTTP (the page's
    /// fetch): `url`, the filtered request. It completes as
    /// `Event::Fetched` or `Event::Failed`. False: this transport can't (the
    /// desktop: the core's own client does it).
    fn fetch(&mut self, _url: &str, _req: &https::Request) -> bool {
        false
    }
}

/// Answers every dial and echoes what it's sent: the transport for tests
/// and for a modem with nowhere to go.
#[derive(Default)]
pub struct Loopback {
    events: VecDeque<Event>,
    up: bool,
}

impl Transport for Loopback {
    fn dial(&mut self, _target: &Target) {
        self.up = true;
        self.events.push_back(Event::Connected(None));
    }
    fn send(&mut self, b: &[u8]) {
        if self.up && !b.is_empty() { self.events.push_back(Event::Data(b.to_vec())); }
    }
    fn poll(&mut self) -> Option<Event> {
        self.events.pop_front()
    }
    fn close(&mut self) {
        self.up = false;
        self.events.clear();
    }
}

/// One call, as the host's dial log records it. The guest can't write it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Call {
    /// Emulated time of the dial, in ticks.
    pub at: u64,
    pub target: String,
    /// Where it connected: the resolved address (None: not connected, or
    /// the transport couldn't say).
    pub addr: Option<String>,
    /// A TLS call: how its server was trusted (Unchecked from the dial
    /// when the guest asked for CERT_NONE). None: not TLS.
    pub trust: Option<TrustBasis>,
    /// `CONNECT`, `BUSY`, `NO ANSWER`, `NO CARRIER: reason`, ...
    pub result: String,
    pub sent: u64,
    pub received: u64,
    /// How it ended: `remote`, `ATH`, `DTR`, `host: KILL`, ...
    pub ended: Option<String>,
    /// Fetch mode: the request and its status (`GET /path -> 200`).
    pub http: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Code {
    Ok,
    Connect,
    NoCarrier,
    Error,
    Busy,
    NoAnswer,
}

impl Code {
    fn text(self) -> &'static str {
        match self {
            Code::Ok => "OK",
            Code::Connect => "CONNECT",
            Code::NoCarrier => "NO CARRIER",
            Code::Error => "ERROR",
            Code::Busy => "BUSY",
            Code::NoAnswer => "NO ANSWER",
        }
    }
    fn number(self) -> u8 {
        match self {
            Code::Ok => 0,
            Code::Connect => 1,
            Code::NoCarrier => 3,
            Code::Error => 4,
            Code::Busy => 7,
            Code::NoAnswer => 8,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    /// Taking commands. `connected` says whether a call is up behind it.
    Command,
    /// Waiting for the transport, until the deadline (S7).
    Dialing { deadline: u64 },
    /// AT+TLS: the call is being upgraded, until the deadline (S7).
    Securing { deadline: u64 },
    /// Bytes pass through.
    Online,
}

/// The user-settable state that ATZ and AT&F restore.
#[derive(Clone)]
struct Config {
    echo: bool,
    verbose: bool,
    quiet: bool,
    /// &C: 0 = DCD always on, 1 = DCD follows carrier.
    dcd_follows: bool,
    /// &D: what an on-to-off DTR does (0 ignore, 1 command mode, 2 hang
    /// up, 3 hang up and reset).
    dtr_mode: u8,
    /// NET1: the telnet IAC filter.
    telnet: bool,
    s: [u8; 13],
}

impl Default for Config {
    fn default() -> Self {
        // S0 rings to answer, S1 ring count, S2 escape '+', S3 CR, S4 LF,
        // S5 BS, S6 dial-tone wait, S7 carrier wait (s), S8 comma pause,
        // S9-S11 timings, S12 guard time (1/50 s).
        let s = [0, 0, b'+', 13, 10, 8, 2, 50, 2, 6, 14, 95, 50];
        Config { echo: true, verbose: true, quiet: false, dcd_follows: true, dtr_mode: 2, telnet: false, s }
    }
}

/// The telnet filter's place in the incoming stream.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
enum Telnet {
    #[default]
    Data,
    Iac,
    Verb(u8),
    Sub,
    SubIac,
}

const IAC: u8 = 255;
const SB: u8 = 250;
const SE: u8 = 240;
const WILL: u8 = 251;
const WONT: u8 = 252;
const DO: u8 = 253;
const DONT: u8 = 254;

/// The longest command line; longer is ERROR.
const MAX_LINE: usize = 255;
/// The most the guest's bytes wait before going out regardless.
const TX_BATCH: usize = 1024;
/// The SCC's receive FIFO: the modem delivers no further ahead than this.
const RX_FIFO: usize = 3;

pub struct Modem {
    transport: Box<dyn Transport>,
    cfg: Config,
    state: State,
    /// A call is up (online, or in command mode after `+++`).
    connected: bool,
    line: Vec<u8>,
    last: Vec<u8>,
    /// Bytes for the guest, delivered one a character time.
    out: VecDeque<u8>,
    /// The far end's bytes that arrived in command mode, for ATO.
    held: VecDeque<u8>,
    /// After the far end closed: how many of `out`'s bytes it sent, still
    /// on their way. The carrier (DCD) stays up until they're delivered.
    draining: usize,
    next_rx: u64,
    /// Escape characters held back, and the time of the last byte sent.
    esc: u8,
    last_tx: u64,
    dtr: bool,
    now: u64,
    log: Vec<Call>,
    reason: Option<String>,
    telnet: Telnet,
    /// The SCC's rate, as CONNECT reports it.
    baud: u32,
    notes: Vec<String>,
    /// The guest's bytes not yet handed to the transport, and when the last
    /// came: they go out together once the guest pauses (two character
    /// times) or TX_BATCH wait, not one a byte (one TLS record each was 23
    /// bytes on the wire per byte typed, and showed the typing's timing).
    tx_wait: Vec<u8>,
    tx_at: u64,
    /// The destination policy, checked here before the transport is asked
    /// to dial (audit F3: on the web a ws:// dial goes from the browser,
    /// past the relay's check). Where an address is known without a lookup
    /// (an IP, localhost); a name the browser resolves is logged.
    policy: Option<policy::Policy>,
    /// Plaintext dropped at an AT+TLS (held, or arriving while securing):
    /// it must never pass for data from the verified server (mailbox #9 R2).
    discarded: usize,
    /// The front panel's lights lit since the last `take_leds`
    /// (crate::leds::Leds bits).
    lit: u32,
}

/// The nearest standard rate to the SCC's actual one, for CONNECT.
fn standard_baud(char_ticks: u64) -> u32 {
    const RATES: [u32; 13] = [110, 300, 600, 1200, 2400, 4800, 9600, 14400, 19200, 28800, 38400, 57600, 115200];
    // Nearest by ratio (the larger over the smaller): it orders as |ln| does,
    // with no platform transcendental (fmath's lint: they differ on wasm).
    let actual = (TICKS_PER_SECOND * 10) as f64 / char_ticks.max(1) as f64;
    let off = |r: u32| { let r = r as f64; if actual > r { actual / r } else { r / actual } };
    *RATES.iter().min_by(|a, b| off(**a).total_cmp(&off(**b))).unwrap()
}

impl Modem {
    pub fn new(transport: Box<dyn Transport>) -> Self {
        Modem {
            transport,
            cfg: Config::default(),
            state: State::Command,
            connected: false,
            line: Vec::new(),
            last: Vec::new(),
            out: VecDeque::new(),
            held: VecDeque::new(),
            draining: 0,
            next_rx: 0,
            esc: 0,
            last_tx: 0,
            dtr: false,
            now: 0,
            log: Vec::new(),
            reason: None,
            telnet: Telnet::Data,
            baud: 0,
            notes: Vec::new(),
            discarded: 0,
            tx_wait: Vec::new(),
            tx_at: 0,
            policy: None,
            lit: 0,
        }
    }

    /// The host's dial log, oldest first.
    pub fn log(&self) -> &[Call] {
        &self.log
    }

    /// A call is up.
    pub fn connected(&self) -> bool {
        self.connected
    }

    /// Hang up from the host (KILL, Reset): the guest sees NO CARRIER and
    /// the log records `why`.
    pub fn hangup(&mut self, why: &str) {
        if self.connected || matches!(self.state, State::Dialing { .. }) {
            self.drop_call(why);
            self.result(Code::NoCarrier);
        }
        self.state = State::Command;
    }

    /// A machine reset: the modem is power-cycled from the host, whatever
    /// the guest set &D to (mailbox #8, modem-reviewer). The call closes,
    /// carrier drops at the next step, settings go back to ATZ's, and
    /// nothing is said to the guest, which is starting over.
    pub fn power_cycle(&mut self, why: &str) {
        if self.connected || matches!(self.state, State::Dialing { .. }) { self.drop_call(why); }
        self.state = State::Command;
        self.cfg = Config::default();
        self.out.clear();
        self.draining = 0;
        self.held.clear();
        self.line.clear();
        self.esc = 0;
    }

    /// Check every dial against `p` before the transport sees it.
    pub fn set_policy(&mut self, p: policy::Policy) {
        self.policy = Some(p);
    }

    /// Why `target` may not be dialled, if the policy says so for an
    /// address known here; a name the browser will resolve is noted.
    fn refused_by_policy(&mut self, target: &Target) -> Option<String> {
        use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
        let p = self.policy.as_ref()?;
        let host = target.host.to_ascii_lowercase();
        let addrs: Vec<IpAddr> = if let Ok(ip) = host.parse::<IpAddr>() {
            vec![ip]
        } else if host == "localhost" || host.ends_with(".localhost") {
            vec![IpAddr::V4(Ipv4Addr::LOCALHOST), IpAddr::V6(Ipv6Addr::LOCALHOST)]
        } else {
            if target.scheme == Scheme::Ws {
                let note = format!("modem: {}: {} is resolved by the browser (where it points isn't checked here)", target.describe(), target.host);
                self.notes.push(note);
            }
            return None;
        };
        addrs.into_iter().find_map(|ip| p.check(SocketAddr::new(ip, target.port)).err())
    }

    /// A line of the host's own for the log (a pin set, say).
    pub fn note(&mut self, line: &str) {
        self.notes.push(format!("modem: {line}"));
    }

    /// The host's log lines since the last call (dials and how calls
    /// ended), for the desktop's stderr and the web page.
    pub fn take_notes(&mut self) -> Vec<String> {
        std::mem::take(&mut self.notes)
    }

    /// Run the modem up to `now` (ticks): take what the guest sent, poll
    /// the transport, drive DCD, and hand the guest at most a character a
    /// character time.
    /// The front panel's steady lights now ([HAYES] pp.2-7, 2-8): MR
    /// "illuminated at all times when the Smartmodem is powered up"; TR,
    /// the terminal's DTR (pin 20, configuration switch 1 up); OH, "when
    /// the Smartmodem is using the telephone line" (dialling, securing or
    /// a call up, in either state); CD, a carrier from the distant modem
    /// (a call up); AA, auto-answer set (S0 not 0). HS is the Smartmodem
    /// 1200's: a call at its high speed, 1200 bps and up [INF].
    fn levels(&self) -> u32 {
        use crate::leds::Leds;
        let on_line = self.connected || matches!(self.state, State::Dialing { .. } | State::Securing { .. });
        let mut l = Leds::MODEM | Leds::MR;
        if self.dtr { l |= Leds::TR; }
        if on_line { l |= Leds::OH; }
        if self.connected { l |= Leds::CD; }
        if self.cfg.s[0] != 0 { l |= Leds::AA; }
        if self.connected && self.baud >= 1200 { l |= Leds::HS; }
        l
    }

    /// The front panel lit at any time since the last call: the steady
    /// lights, and SD and RD, which "flash" on each byte from and to the
    /// RS-232C port ([HAYES] p.2-8). crate::leds::Leds bits.
    pub fn take_leds(&mut self) -> u32 {
        let now = self.levels();
        let r = self.lit | now;
        self.lit = now;
        r
    }

    pub fn step(&mut self, ch: &mut Channel, now: u64) {
        self.now = now;
        self.baud = standard_baud(ch.char_ticks());
        // What the guest sent came before any DTR change seen now.
        let sent = std::mem::take(&mut ch.tx);
        if !sent.is_empty() { self.lit |= crate::leds::Leds::SD; }
        for b in sent { self.from_guest(b); }
        // DTR: the on-to-off edge.
        let dtr = ch.dtr();
        if self.dtr && !dtr && self.connected {
            self.flush_tx();
            match self.cfg.dtr_mode {
                1 => if self.state == State::Online { self.state = State::Command; self.result(Code::Ok); },
                2 => { self.drop_call("DTR"); self.result(Code::NoCarrier); }
                3 => { self.drop_call("DTR"); self.cfg = Config::default(); self.result(Code::NoCarrier); }
                _ => {}
            }
        }
        self.dtr = dtr;

        if !self.tx_wait.is_empty() && now.saturating_sub(self.tx_at) >= 2 * ch.char_ticks() { self.flush_tx(); }

        while let Some(ev) = self.transport.poll() { self.event(ev); }

        if let State::Dialing { deadline } = self.state {
            if now >= deadline {
                self.transport.close();
                self.finish_dial("NO ANSWER");
                self.state = State::Command;
                self.result(Code::NoAnswer);
            }
        }
        if let State::Securing { deadline } = self.state {
            if now >= deadline {
                self.reason = Some("TLS handshake timed out".into());
                self.drop_call("TLS timeout");
                self.result(Code::NoCarrier);
            }
        }
        if self.state == State::Online && self.esc == 3 && now.saturating_sub(self.last_tx) >= self.guard() {
            self.flush_tx();
            self.esc = 0;
            self.state = State::Command;
            self.result(Code::Ok);
        }

        ch.set_dcd(self.connected || self.draining > 0 || !self.cfg.dcd_follows);

        // One character a character time, never further ahead than the FIFO.
        let char_ticks = ch.char_ticks();
        while now >= self.next_rx && ch.rx.len() < RX_FIFO {
            let Some(b) = self.out.pop_front() else { break };
            ch.rx.push_back(b);
            self.lit |= crate::leds::Leds::RD;
            self.draining = self.draining.saturating_sub(1);
            // After an idle spell the line starts again from now.
            let base = if self.next_rx + char_ticks < now { now } else { self.next_rx };
            self.next_rx = base + char_ticks;
        }
        self.lit |= self.levels();
    }

    fn guard(&self) -> u64 {
        self.cfg.s[12] as u64 * TICKS_PER_SECOND / 50
    }

    fn from_guest(&mut self, b: u8) {
        match self.state {
            State::Online => self.online_byte(b),
            State::Dialing { .. } | State::Securing { .. } => {
                // Any key aborts a dial.
                self.transport.close();
                self.finish_dial("NO CARRIER: aborted");
                self.state = State::Command;
                self.result(Code::NoCarrier);
            }
            State::Command => self.command_byte(b),
        }
    }

    fn online_byte(&mut self, b: u8) {
        let esc_char = self.cfg.s[2];
        let quiet_before = self.now.saturating_sub(self.last_tx) >= self.guard();
        if esc_char <= 127 && b == esc_char && self.esc < 3 && (self.esc > 0 || quiet_before) {
            self.esc += 1;
        } else {
            if self.esc > 0 {
                let held = vec![esc_char; self.esc as usize];
                self.esc = 0;
                self.send(&held);
            }
            self.send(&[b]);
        }
        self.last_tx = self.now;
    }

    fn send(&mut self, b: &[u8]) {
        let mut data = Vec::with_capacity(b.len());
        for &c in b {
            data.push(c);
            if self.cfg.telnet && c == IAC { data.push(IAC); }
        }
        if let Some(call) = self.log.last_mut() { call.sent += b.len() as u64; }
        self.tx_wait.extend_from_slice(&data);
        self.tx_at = self.now;
        if self.tx_wait.len() >= TX_BATCH { self.flush_tx(); }
    }

    /// Hand what the guest sent to the transport, in one piece.
    fn flush_tx(&mut self) {
        if !self.tx_wait.is_empty() {
            let data = std::mem::take(&mut self.tx_wait);
            self.transport.send(&data);
        }
    }

    fn command_byte(&mut self, b: u8) {
        if self.cfg.echo { self.out.push_back(b); }
        let cr = self.cfg.s[3];
        let bs = self.cfg.s[5];
        if b == cr {
            let line = std::mem::take(&mut self.line);
            self.command_line(line);
        } else if b == bs || b == 0x7F {
            self.line.pop();
        } else if b == b'\n' || b == 0 {
        } else {
            self.line.push(b & 0x7F);
            if self.line.len() == 2 && self.line.eq_ignore_ascii_case(b"A/") {
                self.line.clear();
                if self.cfg.echo { self.out.push_back(cr); }
                let last = self.last.clone();
                self.command_line(last);
            }
        }
    }

    fn command_line(&mut self, line: Vec<u8>) {
        if line.len() > MAX_LINE {
            self.result(Code::Error);
            return;
        }
        let text = String::from_utf8_lossy(&line).into_owned();
        let Some(at) = text.to_ascii_uppercase().find("AT") else { return };
        self.last = line.clone();
        let body: Vec<char> = text[at + 2..].chars().collect();
        match self.run(&body) {
            Ok(Some(code)) => self.result(code),
            Ok(None) => {}
            Err(()) => self.result(Code::Error),
        }
    }

    /// Run a command line's body. `Ok(None)` when the result comes later
    /// (a dial) or was already given (ATO, ATI's text then OK).
    fn run(&mut self, body: &[char]) -> Result<Option<Code>, ()> {
        let mut i = 0;
        let num = |i: &mut usize| -> Option<u32> {
            let start = *i;
            while *i < body.len() && body[*i].is_ascii_digit() { *i += 1; }
            if *i == start { None } else { body[start..*i].iter().collect::<String>().parse().ok() }
        };
        while i < body.len() {
            let c = body[i].to_ascii_uppercase();
            i += 1;
            match c {
                ' ' => {}
                'E' => self.cfg.echo = num(&mut i).unwrap_or(0) == 1,
                'V' => self.cfg.verbose = num(&mut i).unwrap_or(0) == 1,
                'Q' => self.cfg.quiet = num(&mut i).unwrap_or(0) == 1,
                // Speaker, volume, result set: accepted, nothing to do.
                'L' | 'M' | 'X' => { num(&mut i); }
                'H' => {
                    if num(&mut i).unwrap_or(0) != 0 { return Err(()); }
                    if self.connected { self.drop_call("ATH"); }
                }
                'Z' => {
                    num(&mut i);
                    if self.connected { self.drop_call("ATZ"); }
                    self.cfg = Config::default();
                }
                'I' => {
                    num(&mut i);
                    self.text_line("Honeycrisp modem (Hayes AT, dial-out over TCP)");
                    if let Some(r) = self.reason.clone() { self.text_line(&format!("LAST: {r}")); }
                }
                'O' => {
                    num(&mut i);
                    if !self.connected { return Ok(Some(Code::NoCarrier)); }
                    self.state = State::Online;
                    self.last_tx = self.now;
                    self.connect_result();
                    let held: Vec<u8> = self.held.drain(..).collect();
                    self.out.extend(held);
                    return Ok(None);
                }
                'A' => return Err(()), // answering: not in this version (dial-out only)
                '+' => {
                    // AT+TLS=host[,0]: upgrade this call in place (,0: no
                    // certificate check). The rest of the line is its argument.
                    let rest: String = body[i..].iter().collect();
                    let arg = rest.strip_prefix("TLS=").or_else(|| rest.strip_prefix("tls=")).ok_or(())?;
                    let arg: String = arg.chars().filter(|&c| c != '"' && c != ' ').collect();
                    let (host, verify) = match arg.strip_suffix(",0") { Some(h) => (h.to_string(), false), None => (arg, true) };
                    if host.is_empty() { return Err(()); }
                    if !self.connected { return Ok(Some(Code::NoCarrier)); }
                    if !self.transport.start_tls(&host, verify) { return Err(()); }
                    if !verify { self.mark_cert_none(); }
                    // What came in the clear before the upgrade is gone: it
                    // can't follow the CONNECT of a secured call.
                    self.discarded = self.held.len();
                    self.held.clear();
                    let wait = self.cfg.s[7].max(1) as u64 * TICKS_PER_SECOND;
                    self.state = State::Securing { deadline: self.now + wait };
                    return Ok(None);
                }
                'S' => {
                    let n = num(&mut i).ok_or(())? as usize;
                    if n >= self.cfg.s.len() { return Err(()); }
                    match body.get(i) {
                        Some('=') => {
                            i += 1;
                            let v = num(&mut i).ok_or(())?;
                            if v > 255 { return Err(()); }
                            self.cfg.s[n] = v as u8;
                        }
                        Some('?') => {
                            i += 1;
                            let v = format!("{:03}", self.cfg.s[n]);
                            self.text_line(&v);
                        }
                        _ => return Err(()),
                    }
                }
                '&' => {
                    let c = body.get(i).ok_or(())?.to_ascii_uppercase();
                    i += 1;
                    let n = num(&mut i).unwrap_or(0);
                    match c {
                        'F' => self.cfg = Config::default(),
                        'C' => self.cfg.dcd_follows = n == 1,
                        'D' if n <= 3 => self.cfg.dtr_mode = n as u8,
                        'K' | 'W' | 'S' => {}
                        _ => return Err(()),
                    }
                }
                'N' => {
                    // NET0 / NET1, as tcpser spells the telnet filter.
                    let rest: String = body[i..].iter().take(2).collect::<String>().to_ascii_uppercase();
                    if !rest.starts_with("ET") { return Err(()); }
                    i += 2;
                    self.cfg.telnet = num(&mut i).unwrap_or(0) == 1;
                }
                'D' => {
                    let mut rest: String = body[i..].iter().collect();
                    let first = rest.chars().next().map(|c| c.to_ascii_uppercase());
                    if matches!(first, Some('T') | Some('P')) { rest.remove(0); }
                    return self.dial(&rest).map(|_| None);
                }
                _ => return Err(()),
            }
        }
        Ok(Some(Code::Ok))
    }

    fn dial(&mut self, number: &str) -> Result<(), ()> {
        if self.connected { return Err(()); }
        let Some(target) = Target::parse(number) else { return Err(()) };
        self.log.push(Call { at: self.now, target: target.describe(), addr: None, trust: None, result: String::new(), sent: 0, received: 0, ended: None, http: None });
        if target.scheme == Scheme::Tls && !target.verify { self.mark_cert_none(); }
        if let Some(why) = self.refused_by_policy(&target) {
            self.finish_dial(&format!("NO CARRIER: {why}"));
            self.reason = Some(why);
            self.result(Code::NoCarrier);
            return Ok(());
        }
        self.reason = None;
        self.telnet = Telnet::Data;
        let wait = self.cfg.s[7].max(1) as u64 * TICKS_PER_SECOND;
        self.state = State::Dialing { deadline: self.now + wait };
        self.transport.dial(&target);
        Ok(())
    }

    /// This call doesn't check the certificate: the log says so.
    fn mark_cert_none(&mut self) {
        if let Some(call) = self.log.last_mut() {
            call.trust = Some(TrustBasis::Unchecked);
            let note = format!("modem: {}: certificate NOT checked (CERT_NONE, asked for by the guest)", call.target);
            self.notes.push(note);
        }
    }

    fn finish_dial(&mut self, result: &str) {
        if let Some(call) = self.log.last_mut() {
            if call.result.is_empty() {
                call.result = result.to_string();
                let at = call.addr.as_ref().map_or(String::new(), |a| format!(" ({a})"));
                let note = format!("modem: dial {}{at}: {result}", call.target);
                self.notes.push(note);
            }
        }
    }

    fn event(&mut self, ev: Event) {
        match (ev, self.state) {
            (Event::Connected(addr), State::Dialing { .. }) => {
                if let Some(call) = self.log.last_mut() { call.addr = addr; }
                self.finish_dial("CONNECT");
                self.connected = true;
                self.state = State::Online;
                self.esc = 0;
                self.last_tx = self.now;
                self.connect_result();
            }
            (Event::Failed(f), State::Dialing { .. }) => {
                self.state = State::Command;
                match f {
                    Failure::Refused => {
                        self.finish_dial("BUSY");
                        self.reason = Some("refused".into());
                        self.result(Code::Busy);
                    }
                    Failure::Failed(why) => {
                        self.finish_dial(&format!("NO CARRIER: {why}"));
                        self.reason = Some(why);
                        self.result(Code::NoCarrier);
                    }
                }
            }
            (Event::Connected(_), State::Securing { .. }) => {
                self.discarded += self.held.len();
                self.held.clear();
                if self.discarded > 0 {
                    let note = format!("modem: {} plaintext bytes discarded before TLS", self.discarded);
                    self.notes.push(note);
                    self.discarded = 0;
                }
                self.state = State::Online;
                self.esc = 0;
                self.last_tx = self.now;
                self.connect_result();
            }
            (Event::Failed(f), State::Securing { .. }) => {
                let why = match f { Failure::Refused => "refused".to_string(), Failure::Failed(w) => w };
                self.reason = Some(why.clone());
                self.drop_call(&format!("TLS: {why}"));
                self.result(Code::NoCarrier);
            }
            (Event::Trusted(b), _) => {
                if let Some(call) = self.log.last_mut() {
                    call.trust = Some(b);
                    let note = format!("modem: {}: TLS up ({})", call.target, b.words());
                    self.notes.push(note);
                }
            }
            (Event::Data(d), _) if self.connected => {
                if let Some(call) = self.log.last_mut() { call.received += d.len() as u64; }
                let d = if self.cfg.telnet { self.filter_telnet(&d) } else { d };
                if self.state == State::Online { self.out.extend(d); } else { self.held.extend(d); }
            }
            (Event::Closed, State::Securing { .. }) => {
                self.reason = Some("closed during the TLS handshake".into());
                self.end_call("remote");
                self.state = State::Command;
                self.result(Code::NoCarrier);
            }
            (Event::Closed, _) if self.connected => {
                self.draining = self.out.len();
                self.end_call("remote");
                self.state = State::Command;
                self.result(Code::NoCarrier);
            }
            (Event::Note(n), _) => self.notes.push(format!("modem: {n}")),
            (Event::Http(h), _) => {
                if let Some(call) = self.log.last_mut() {
                    let note = format!("modem: {}: {h}", call.target);
                    call.http = Some(h);
                    self.notes.push(note);
                }
            }
            // A call that fails after CONNECT (fetch mode's: no answer the
            // modem can give, a refused hop): NO CARRIER, the reason in ATI.
            (Event::Failed(f), _) if self.connected => {
                let why = match f { Failure::Refused => "refused".to_string(), Failure::Failed(w) => w };
                self.reason = Some(why.clone());
                self.end_call(&format!("failed: {why}"));
                self.transport.close();
                self.state = State::Command;
                self.result(Code::NoCarrier);
            }
            _ => {}
        }
    }

    /// Strip telnet commands from the far end's bytes, refusing every
    /// option except the server's echo and suppress-go-ahead.
    fn filter_telnet(&mut self, d: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(d.len());
        let mut reply = Vec::new();
        for &b in d {
            self.telnet = match (self.telnet, b) {
                (Telnet::Data, IAC) => Telnet::Iac,
                (Telnet::Data, _) => { out.push(b); Telnet::Data }
                (Telnet::Iac, IAC) => { out.push(IAC); Telnet::Data }
                (Telnet::Iac, SB) => Telnet::Sub,
                (Telnet::Iac, WILL | WONT | DO | DONT) => Telnet::Verb(b),
                (Telnet::Iac, _) => Telnet::Data,
                (Telnet::Verb(v), opt) => {
                    match v {
                        WILL if opt == 1 || opt == 3 => reply.extend([IAC, DO, opt]),
                        WILL => reply.extend([IAC, DONT, opt]),
                        DO => reply.extend([IAC, WONT, opt]),
                        _ => {}
                    }
                    Telnet::Data
                }
                (Telnet::Sub, IAC) => Telnet::SubIac,
                (Telnet::Sub, _) => Telnet::Sub,
                (Telnet::SubIac, SE) => Telnet::Data,
                (Telnet::SubIac, _) => Telnet::Sub,
            };
        }
        if !reply.is_empty() { self.transport.send(&reply); }
        out
    }

    /// Close the call from this side, recording why.
    fn drop_call(&mut self, why: &str) {
        // What the guest sent before the hang-up goes first (a close after
        // sendall sends it all).
        if self.connected { self.flush_tx(); }
        self.draining = 0;
        self.tx_wait.clear();
        self.transport.close();
        if matches!(self.state, State::Dialing { .. }) {
            self.finish_dial(&format!("NO CARRIER: {why}"));
        }
        self.end_call(why);
        self.state = State::Command;
    }

    fn end_call(&mut self, why: &str) {
        self.tx_wait.clear();
        if self.connected {
            if let Some(call) = self.log.last_mut() {
                if call.ended.is_none() {
                    call.ended = Some(why.to_string());
                    let note = format!("modem: {} ended ({why}): sent {}, received {}", call.target, call.sent, call.received);
                    self.notes.push(note);
                }
            }
        }
        self.connected = false;
        self.esc = 0;
        self.held.clear();
    }

    fn connect_result(&mut self) {
        if self.cfg.quiet { return; }
        if self.cfg.verbose {
            let baud = self.baud;
            self.text_line(&format!("CONNECT {baud}"));
        } else {
            self.numeric(Code::Connect);
        }
    }

    fn result(&mut self, code: Code) {
        if self.cfg.quiet { return; }
        if self.cfg.verbose { self.text_line(code.text()); } else { self.numeric(code); }
    }

    fn numeric(&mut self, code: Code) {
        self.out.extend(code.number().to_string().bytes());
        self.out.push_back(self.cfg.s[3]);
    }

    /// A verbose line: CR LF text CR LF.
    fn text_line(&mut self, s: &str) {
        let (cr, lf) = (self.cfg.s[3], self.cfg.s[4]);
        self.out.extend([cr, lf]);
        self.out.extend(s.bytes());
        self.out.extend([cr, lf]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scc::Scc;
    use crate::timing::TICKS_LINE;

    /// A transport that plays back a script and records what it was sent.
    #[derive(Default)]
    struct Script {
        on_dial: Vec<Event>,
        /// What AT+TLS gets: None, the transport can't.
        on_tls: Option<Vec<Event>>,
        tls_asked: std::sync::Arc<std::sync::Mutex<Vec<(String, bool)>>>,
        events: VecDeque<Event>,
        dialled: std::sync::Arc<std::sync::Mutex<Vec<Target>>>,
        sent: std::sync::Arc<std::sync::Mutex<Vec<u8>>>,
        closed: std::sync::Arc<std::sync::atomic::AtomicU32>,
    }

    impl Transport for Script {
        fn dial(&mut self, t: &Target) {
            self.dialled.lock().unwrap().push(t.clone());
            self.events.extend(self.on_dial.drain(..));
        }
        fn send(&mut self, b: &[u8]) { self.sent.lock().unwrap().extend_from_slice(b); }
        fn poll(&mut self) -> Option<Event> { self.events.pop_front() }
        fn close(&mut self) { self.closed.fetch_add(1, std::sync::atomic::Ordering::SeqCst); }
        fn start_tls(&mut self, host: &str, verify: bool) -> bool {
            let Some(ev) = self.on_tls.take() else { return false };
            self.tls_asked.lock().unwrap().push((host.to_string(), verify));
            self.events.extend(ev);
            true
        }
    }

    /// The modem on channel A, a guest that reads every byte, and the clock.
    struct Rig {
        scc: Scc,
        m: Modem,
        now: u64,
        got: Vec<u8>,
    }

    impl Rig {
        fn new(t: Box<dyn Transport>) -> Rig {
            let mut r = Rig { scc: Scc::new(), m: Modem::new(t), now: 0, got: Vec::new() };
            r.run(TICKS_LINE);
            r
        }
        fn loopback() -> Rig { Rig::new(Box::new(Loopback::default())) }
        /// Run the clock a line at a time, the guest reading as it goes.
        fn run(&mut self, ticks: u64) {
            let end = self.now + ticks;
            while self.now < end {
                self.now += TICKS_LINE;
                self.m.step(&mut self.scc.a, self.now);
                while let Some(b) = self.scc.a.rx.pop_front() { self.got.push(b); }
            }
        }
        fn ms(&mut self, ms: u64) { self.run(ms * TICKS_PER_SECOND / 1000); }
        fn send(&mut self, s: &str) {
            self.scc.a.tx.extend_from_slice(s.as_bytes());
            self.ms(50);
        }
        /// What the guest received since the last call.
        fn take(&mut self) -> String {
            String::from_utf8_lossy(&std::mem::take(&mut self.got)).into_owned()
        }
        fn dcd(&mut self) -> bool {
            self.scc.write(1, 0x10);
            self.scc.read(1) & 0x08 != 0
        }
        fn set_dtr(&mut self, on: bool) {
            self.scc.write(1, 5);
            self.scc.write(1, if on { 0xE8 } else { 0x68 });
        }
    }

    #[test]
    fn at_command_table() {
        // (input, what the guest reads back), each on a fresh modem, echo off.
        let table: &[(&str, &str)] = &[
            ("AT\r", "\r\nOK\r\n"),
            ("at\r", "\r\nOK\r\n"),
            ("ATV0\r", "0\r"),
            ("ATQ1\r", ""),
            ("ATQ1V1\rATQ0\r", "\r\nOK\r\n"),
            ("ATX4M0L0\r", "\r\nOK\r\n"),
            ("AT&C1&D2&K0\r", "\r\nOK\r\n"),
            ("ATS7=30S7?\r", "\r\n030\r\n\r\nOK\r\n"),
            ("ATS2?\r", "\r\n043\r\n\r\nOK\r\n"),
            ("ATS99=1\r", "\r\nERROR\r\n"),
            ("ATS7=300\r", "\r\nERROR\r\n"),
            ("ATY\r", "\r\nERROR\r\n"),
            ("ATA\r", "\r\nERROR\r\n"),
            ("ATH\r", "\r\nOK\r\n"),
            ("ATO\r", "\r\nNO CARRIER\r\n"),
            ("ATNET1\r", "\r\nOK\r\n"),
            ("ATD\r", "\r\nERROR\r\n"),
            ("ATDT bad host:23\r", "\r\nCONNECT"),
            ("noise\r", ""),
            ("ATQ\x08Q\r", "\r\nOK\r\n"),
        ];
        for (input, want) in table {
            let mut r = Rig::loopback();
            r.send("ATE0\r");
            r.take();
            r.send(input);
            let got = r.take();
            if input.contains("bad host") {
                // Spaces are dropped from a number, as Hayes drops them.
                assert!(got.starts_with(want), "{input:?} -> {got:?}");
            } else {
                assert_eq!(&got, want, "{input:?}");
            }
        }
    }

    #[test]
    fn echo_is_on_after_reset() {
        let mut r = Rig::loopback();
        r.send("AT\r");
        assert_eq!(r.take(), "AT\r\r\nOK\r\n");
        r.send("ATE0\r");
        r.take();
        r.send("ATZ\r");
        assert_eq!(r.take(), "\r\nOK\r\n", "ATZ's own line isn't echoed");
        r.send("AT\r");
        assert_eq!(r.take(), "AT\r\r\nOK\r\n", "echo back on");
    }

    #[test]
    fn a_slash_repeats_without_return() {
        let mut r = Rig::loopback();
        r.send("ATE0S7?\r");
        r.take();
        r.send("A/");
        assert_eq!(r.take(), "\r\n050\r\n\r\nOK\r\n");
    }

    #[test]
    fn identity_and_last_failure_reason() {
        let t = Script { on_dial: vec![Event::Failed(Failure::Failed("certificate not trusted".into()))], ..Default::default() };
        let mut r = Rig::new(Box::new(t));
        r.send("ATE0I\r");
        let id = r.take();
        assert!(id.contains("Honeycrisp modem") && id.ends_with("OK\r\n") && !id.contains("LAST"), "{id:?}");
        r.send("ATDT tls://example.test:443\r");
        assert_eq!(r.take(), "\r\nNO CARRIER\r\n");
        r.send("ATI\r");
        assert!(r.take().contains("LAST: certificate not trusted"));
    }

    #[test]
    fn tls_without_verification_is_per_call_and_logged() {
        let t = Target::parse("tls://example.test:443,0").unwrap();
        assert!(!t.verify && t.scheme == Scheme::Tls && t.port == 443);
        assert_eq!(t.describe(), "tls://example.test:443,0");
        assert!(Target::parse("tls://example.test").unwrap().verify);
        assert!(Target::parse("example.test:23,0").is_none(), "only a TLS dial has a check to turn off");
        let mut r = Rig::loopback();
        r.send("ATE0\r");
        r.send("ATDT tls://example.test,0\r");
        assert_eq!(r.m.log()[0].trust, Some(TrustBasis::Unchecked));
        assert!(r.m.take_notes().iter().any(|n| n.contains("certificate NOT checked")));
        r.m.hangup("host");
        r.send("ATDT tls://example.test\r");
        assert_eq!(r.m.log()[1].trust, None, "the next call checks again (the loopback isn't TLS: no basis)");
    }

    #[test]
    fn upgrade_in_place() {
        let t = Script { on_dial: vec![Event::Connected(None)], on_tls: Some(vec![Event::Trusted(TrustBasis::Pin), Event::Connected(None), Event::Data(b"secret".to_vec())]), ..Default::default() };
        let asked = t.tls_asked.clone();
        let mut r = Rig::new(Box::new(t));
        r.set_dtr(true);
        r.send("ATE0&D1\r");
        r.send("ATDT example.test:443\r");
        r.take();
        r.set_dtr(false); // &D1: command mode, the call stays up
        r.ms(10);
        assert_eq!(r.take(), "\r\nOK\r\n");
        r.set_dtr(true);
        r.send("AT+TLS=example.test\r");
        let got = r.take();
        assert!(got.starts_with("\r\nCONNECT") && got.ends_with("secret"), "{got:?}");
        assert_eq!(*asked.lock().unwrap(), [("example.test".to_string(), true)]);
        assert!(r.m.take_notes().iter().any(|n| n == "modem: example.test:443: TLS up (pinned certificate)"));
        assert_eq!(r.m.log()[0].trust, Some(TrustBasis::Pin));
    }

    /// Mailbox #9 R2: plaintext arriving while the call is being secured
    /// is dropped and counted, never delivered once it's up.
    #[test]
    fn plaintext_while_securing_is_dropped_and_counted() {
        let t = Script { on_dial: vec![Event::Connected(None)], on_tls: Some(vec![Event::Data(b"PLAIN".to_vec()), Event::Connected(None), Event::Data(b"sealed".to_vec())]), ..Default::default() };
        let mut r = Rig::new(Box::new(t));
        r.set_dtr(true);
        r.send("ATE0&D1\r");
        r.send("ATDT example.test:443\r");
        r.set_dtr(false);
        r.ms(10);
        r.set_dtr(true);
        r.take();
        r.send("AT+TLS=example.test\r");
        r.ms(1100);
        r.send("+++");
        r.ms(1100);
        r.send("ATO\r");
        let got = r.take();
        assert!(!got.contains("PLAIN") && got.contains("sealed"), "not after the upgrade, nor at ATO: {got:?}");
        assert!(r.m.take_notes().iter().any(|n| n == "modem: 5 plaintext bytes discarded before TLS"));
    }

    #[test]
    fn a_failed_upgrade_hangs_up_with_its_reason() {
        let t = Script { on_dial: vec![Event::Connected(None)], on_tls: Some(vec![Event::Failed(Failure::Failed("certificate: UnknownIssuer".into()))]), ..Default::default() };
        let mut r = Rig::new(Box::new(t));
        r.send("ATE0\r");
        r.send("ATDT example.test:443\r");
        r.ms(1100);
        r.send("+++");
        r.ms(1100);
        r.take();
        r.send("AT+TLS=example.test,0\r");
        assert_eq!(r.take(), "\r\nNO CARRIER\r\n");
        assert!(!r.m.connected() && !r.dcd());
        assert_eq!(r.m.log()[0].trust, Some(TrustBasis::Unchecked), "CERT_NONE asked for on the upgrade is logged too");
        r.send("ATI\r");
        assert!(r.take().contains("LAST: certificate: UnknownIssuer"));
    }

    #[test]
    fn upgrade_needs_a_call_and_a_transport_that_can() {
        let mut r = Rig::loopback();
        r.send("ATE0\r");
        r.take();
        r.send("AT+TLS=example.test\r");
        assert_eq!(r.take(), "\r\nNO CARRIER\r\n", "no call");
        r.send("ATDT example.test:23\r");
        r.ms(1100);
        r.send("+++");
        r.ms(1100);
        r.take();
        r.send("AT+TLS=example.test\r");
        assert_eq!(r.take(), "\r\nERROR\r\n", "the loopback can't");
        r.send("AT+TLS=\r");
        assert_eq!(r.take(), "\r\nERROR\r\n");
    }

    #[test]
    fn target_parsing() {
        let t = |s| Target::parse(s);
        assert_eq!(t("bbs.example:6400"), Some(Target { scheme: Scheme::Tcp, host: "bbs.example".into(), port: 6400, url: String::new(), verify: true }));
        assert_eq!(t("\"bbs.example\"").unwrap().port, 23, "telnet by default");
        assert_eq!(t("tls://example.test").unwrap(), Target { scheme: Scheme::Tls, host: "example.test".into(), port: 443, url: String::new(), verify: true });
        assert_eq!(t("TLS://Example.test:8443").unwrap().host, "Example.test");
        let w = t("wss://echo.example/ws?x=1").unwrap();
        assert_eq!((w.scheme, w.host.as_str(), w.port), (Scheme::Ws, "echo.example", 443));
        assert_eq!(w.url, "wss://echo.example/ws?x=1");
        assert_eq!(t("[::1]:23").unwrap().host, "::1");
        assert_eq!(t("127.0.0.1:7").unwrap().port, 7);
        assert!(t("").is_none());
        assert!(t("host:0").is_none());
        assert!(t("host:99999").is_none());
        assert!(t("a/b:23").is_none());
    }

    #[test]
    fn dial_connects_echoes_and_sets_dcd() {
        let mut r = Rig::loopback();
        r.send("ATE0\r");
        r.take();
        assert!(!r.dcd(), "no carrier before a call");
        r.send("ATDT127.0.0.1:7\r");
        let c = r.take();
        assert!(c.starts_with("\r\nCONNECT "), "{c:?}");
        assert!(r.dcd(), "carrier during a call");
        r.send("hello");
        assert_eq!(r.take(), "hello", "online: bytes pass through");
        assert_eq!(r.m.log().len(), 1);
        let call = &r.m.log()[0];
        assert_eq!((call.target.as_str(), call.result.as_str(), call.sent, call.received), ("127.0.0.1:7", "CONNECT", 5, 5));
    }

    /// x16 clock from the BRG on PCLK: TC = 3579545 / (2 * 16 * 9600) - 2 = 9.65 -> 10.
    fn baud_9600(r: &mut Rig) {
        for (reg, v) in [(4, 0x44), (11, 0x50), (12, 10), (13, 0), (14, 0x03)] {
            r.scc.write(1, reg);
            r.scc.write(1, v);
        }
    }

    #[test]
    fn the_reported_rate_is_the_nearest_standard_one() {
        let ticks = |baud: f64| (TICKS_PER_SECOND as f64 * 10.0 / baud) as u64;
        for (actual, want) in [(9321.0, 9600), (57600.0, 57600), (2400.0, 2400), (40000.0, 38400), (48000.0, 57600), (1.0e6, 115200), (50.0, 110)] {
            assert_eq!(standard_baud(ticks(actual)), want, "{actual}");
        }
    }

    #[test]
    fn connect_reports_the_scc_baud() {
        let mut r = Rig::loopback();
        baud_9600(&mut r);
        r.send("ATE0\r");
        r.take();
        r.send("ATDT127.0.0.1:7\r");
        assert_eq!(r.take(), "\r\nCONNECT 9600\r\n");
    }

    #[test]
    fn received_bytes_are_paced_at_the_baud() {
        let mut r = Rig::loopback();
        baud_9600(&mut r);
        r.send("ATE0DT127.0.0.1:7\r");
        r.take();
        let per_char = r.scc.a.char_ticks();
        let n = 40u64;
        r.scc.a.tx.extend(std::iter::repeat_n(b'x', n as usize));
        let start = r.now;
        while r.got.len() < n as usize { r.run(TICKS_LINE); }
        let took = r.now - start;
        assert!(took + TICKS_LINE >= (n - 1) * per_char, "{n} chars took {took} ticks, one is {per_char}");
        assert!(took <= (n + 2) * per_char + 2 * TICKS_LINE, "no slower than the baud either: {took}");
    }

    #[test]
    fn guarded_escape_and_back_online() {
        let mut r = Rig::loopback();
        r.send("ATE0DT127.0.0.1:7\r");
        r.take();
        r.ms(1100);
        r.send("+++");
        r.ms(1100);
        assert_eq!(r.take(), "\r\nOK\r\n", "escape to command mode, the + held back");
        assert!(r.m.connected() && r.dcd(), "the call stays up");
        r.send("ATO\r");
        assert!(r.take().starts_with("\r\nCONNECT"));
        r.send("ok");
        assert_eq!(r.take(), "ok");
    }

    #[test]
    fn plus_inside_data_is_data() {
        let mut r = Rig::loopback();
        r.send("ATE0DT127.0.0.1:7\r");
        r.take();
        r.ms(1100);
        r.send("a+++b");
        r.ms(1500);
        assert_eq!(r.take(), "a+++b", "no guard before: data");
        r.ms(1100);
        r.send("a+++");
        r.ms(1500);
        assert_eq!(r.take(), "a+++", "no guard before, silence after: still data");
        r.ms(1100);
        r.send("+++x");
        r.ms(1500);
        assert_eq!(r.take(), "+++x", "a byte after: the held + go out");
        r.ms(1100);
        r.send("ATS2=128\r");
        assert_eq!(r.take(), "ATS2=128\r", "still online: data");
    }

    #[test]
    fn escape_disabled_by_s2_over_127() {
        let mut r = Rig::loopback();
        r.send("ATE0S2=128DT127.0.0.1:7\r");
        r.take();
        r.ms(1100);
        r.send("+++");
        r.ms(1500);
        assert_eq!(r.take(), "+++");
    }

    #[test]
    fn ath_hangs_up_and_logs() {
        let mut r = Rig::loopback();
        r.send("ATE0DT127.0.0.1:7\r");
        r.ms(1100);
        r.send("+++");
        r.ms(1100);
        r.take();
        r.send("ATH\r");
        assert_eq!(r.take(), "\r\nOK\r\n");
        assert!(!r.m.connected() && !r.dcd());
        assert_eq!(r.m.log()[0].ended.as_deref(), Some("ATH"));
    }

    #[test]
    fn dtr_drop_hangs_up() {
        let mut r = Rig::loopback();
        r.set_dtr(true);
        r.send("ATE0DT127.0.0.1:7\r");
        r.take();
        r.set_dtr(false);
        r.ms(10);
        assert_eq!(r.take(), "\r\nNO CARRIER\r\n");
        assert!(!r.m.connected() && !r.dcd());
        assert_eq!(r.m.log()[0].ended.as_deref(), Some("DTR"));
    }

    /// Batched sends (TX_BATCH) never lose the tail: bytes sent just
    /// before a hang-up go out before the close.
    #[test]
    fn bytes_sent_just_before_a_hang_up_go_out_first() {
        let t = Script { on_dial: vec![Event::Connected(None)], ..Default::default() };
        let (sent, closed) = (t.sent.clone(), t.closed.clone());
        let mut r = Rig::new(Box::new(t));
        r.set_dtr(true);
        r.send("ATE0DT127.0.0.1:7\r");
        r.scc.a.tx.extend_from_slice(b"bye");
        r.set_dtr(false);
        r.run(crate::timing::TICKS_LINE);
        assert_eq!(*sent.lock().unwrap(), b"bye");
        assert_eq!(closed.load(std::sync::atomic::Ordering::SeqCst), 1);
    }

    #[test]
    fn dtr_ignored_with_and_d0() {
        let mut r = Rig::loopback();
        r.set_dtr(true);
        r.send("ATE0&D0DT127.0.0.1:7\r");
        r.take();
        r.set_dtr(false);
        r.ms(10);
        assert!(r.m.connected());
    }

    #[test]
    fn remote_close_is_no_carrier() {
        let t = Script { on_dial: vec![Event::Connected(None), Event::Data(b"bye".to_vec()), Event::Closed], ..Default::default() };
        let mut r = Rig::new(Box::new(t));
        r.send("ATE0DT127.0.0.1:7\r");
        r.ms(10);
        let got = r.take();
        assert!(got.ends_with("bye\r\nNO CARRIER\r\n"), "{got:?}");
        assert!(!r.dcd());
        assert_eq!(r.m.log()[0].ended.as_deref(), Some("remote"));
    }

    /// A real modem's carrier outlives what it has already received: the
    /// far end's close drops DCD once those bytes are down the line, not
    /// while they still are (a fetch-mode call closes as soon as its
    /// response is in, the whole of it still to come).
    #[test]
    fn carrier_stays_up_until_what_was_received_is_delivered() {
        let body = vec![b'x'; 20_000];
        let t = Script { on_dial: vec![Event::Connected(None), Event::Data(body.clone()), Event::Closed], ..Default::default() };
        let mut r = Rig::new(Box::new(t));
        r.send("ATE0DT127.0.0.1:7\r");
        let early = r.take();
        assert!(early.len() < 10_000, "still coming: {}", early.len());
        assert!(r.dcd(), "carrier up while the received bytes are on their way");
        r.ms(20_000);
        let rest = early + &r.take();
        assert!(rest.ends_with(&format!("{}\r\nNO CARRIER\r\n", "x".repeat(20_000))), "{}", rest.len());
        assert!(!r.dcd());
        assert_eq!(r.m.log()[0].ended.as_deref(), Some("remote"));
    }

    #[test]
    fn refused_is_busy_and_timeout_is_no_answer() {
        let t = Script { on_dial: vec![Event::Failed(Failure::Refused)], ..Default::default() };
        let mut r = Rig::new(Box::new(t));
        r.send("ATE0\r");
        r.take();
        r.send("ATDT127.0.0.1:9\r");
        assert_eq!(r.take(), "\r\nBUSY\r\n");
        assert_eq!(r.m.log()[0].result, "BUSY");

        let t = Script::default(); // never answers
        let closed = t.closed.clone();
        let mut r = Rig::new(Box::new(t));
        r.send("ATE0\r");
        r.take();
        r.send("ATS7=2DT127.0.0.1:9\r");
        r.ms(1900);
        assert_eq!(r.take(), "", "still waiting");
        r.ms(200);
        assert_eq!(r.take(), "\r\nNO ANSWER\r\n");
        assert_eq!(closed.load(std::sync::atomic::Ordering::SeqCst), 1, "the attempt is abandoned");
    }

    #[test]
    fn a_key_aborts_a_dial() {
        let t = Script::default();
        let closed = t.closed.clone();
        let mut r = Rig::new(Box::new(t));
        r.send("ATE0\r");
        r.take();
        r.send("ATDT127.0.0.1:9\r");
        r.send("x");
        assert_eq!(r.take(), "\r\nNO CARRIER\r\n");
        assert_eq!(closed.load(std::sync::atomic::Ordering::SeqCst), 1);
    }

    #[test]
    fn host_notes_record_dials_and_ends() {
        let mut r = Rig::loopback();
        r.send("ATE0\r");
        r.send("ATDT127.0.0.1:7\r");
        r.send("hi");
        r.m.hangup("host");
        assert_eq!(r.m.take_notes(), ["modem: dial 127.0.0.1:7: CONNECT", "modem: 127.0.0.1:7 ended (host): sent 2, received 2"]);
        assert!(r.m.take_notes().is_empty());
    }

    #[test]
    fn host_hangup() {
        let mut r = Rig::loopback();
        r.send("ATE0DT127.0.0.1:7\r");
        r.take();
        r.m.hangup("host");
        r.ms(10);
        assert_eq!(r.take(), "\r\nNO CARRIER\r\n");
        assert!(!r.dcd(), "the host's hang-up drops carrier");
        assert_eq!(r.m.log()[0].ended.as_deref(), Some("host"));
        r.send("ATDT127.0.0.1:7\r");
        assert!(r.take().starts_with("\r\nCONNECT"), "and the next dial goes ahead (no latch: #L4)");
    }

    #[test]
    fn telnet_filter() {
        let t = Script { on_dial: vec![Event::Connected(None), Event::Data(vec![b'a', IAC, DO, 24, IAC, WILL, 1, IAC, SB, 24, 1, IAC, SE, IAC, IAC, b'b'])], ..Default::default() };
        let sent = t.sent.clone();
        let mut r = Rig::new(Box::new(t));
        r.send("ATE0NET1DT127.0.0.1:23\r");
        r.ms(10);
        let got = std::mem::take(&mut r.got);
        assert!(got.ends_with(&[b'a', IAC, b'b']), "{got:?}");
        assert_eq!(*sent.lock().unwrap(), vec![IAC, WONT, 24, IAC, DO, 1]);
        r.scc.a.tx.push(IAC);
        r.ms(10);
        assert_eq!(&sent.lock().unwrap()[6..], &[IAC, IAC], "IAC doubled going out");
    }

    #[test]
    fn telnet_filter_off_by_default() {
        let t = Script { on_dial: vec![Event::Connected(None), Event::Data(vec![IAC, DO, 24])], ..Default::default() };
        let mut r = Rig::new(Box::new(t));
        r.send("ATE0DT127.0.0.1:23\r");
        r.ms(10);
        assert!(r.got.ends_with(&[IAC, DO, 24]));
    }

    /// The Hayes front panel, each light from its signal ([HAYES] the
    /// Stack Smartmodem owner's manual, 3rd ed. 1981, pp.2-7, 2-8; HS is
    /// the Smartmodem 1200's [INF]).
    #[test]
    fn the_front_panel_lights_follow_their_signals() {
        use crate::leds::Leds;
        let lit = |r: &mut Rig| r.m.take_leds();
        let mut r = Rig::new(Box::new(Script::default()));
        let l = lit(&mut r);
        assert_eq!(l & (Leds::MODEM | Leds::MR), Leds::MODEM | Leds::MR, "MR: powered up");
        assert_eq!(l & (Leds::TR | Leds::OH | Leds::CD | Leds::AA | Leds::HS | Leds::SD | Leds::RD), 0, "{l:#x}");
        r.set_dtr(true);
        r.ms(1);
        assert!(lit(&mut r) & Leds::TR != 0, "TR: DTR");
        r.send("AT\r");
        let l = lit(&mut r);
        assert!(l & Leds::SD != 0, "SD: bytes from the port");
        assert!(l & Leds::RD != 0, "RD: the echo and OK to the port");
        r.ms(20);
        assert_eq!(lit(&mut r) & (Leds::SD | Leds::RD), 0, "they flash, not stay");
        r.send("ATS0=2\r");
        assert!(lit(&mut r) & Leds::AA != 0, "AA: S0 not 0");
        r.send("ATS0=0\r");
        lit(&mut r);
        assert_eq!(lit(&mut r) & Leds::AA, 0);
        // A dial that doesn't answer: off hook, no carrier.
        r.send("ATDT example.org:23\r");
        let l = lit(&mut r);
        assert!(l & Leds::OH != 0 && l & Leds::CD == 0, "dialling: OH {l:#x}");
        r.send("x"); // any byte aborts the dial
        lit(&mut r);
        assert_eq!(lit(&mut r) & Leds::OH, 0, "on hook again");
        // A call: off hook, carrier, high speed at 1200 and up.
        let mut r = Rig::loopback();
        r.set_dtr(true);
        r.send("ATDT example.org:23\r");
        r.ms(50);
        let l = lit(&mut r);
        assert!(l & Leds::OH != 0 && l & Leds::CD != 0, "connected: {l:#x}");
        assert_eq!(l & Leds::HS != 0, r.m.baud >= 1200, "HS at {} bps", r.m.baud);
    }
}
