//! OpenAI-compatible streaming backend: POST {url}/chat/completions with
//! `"stream": true`, server-sent events back. Plain HTTP/1.1 over std's
//! TcpStream (a local llama.cpp / Ollama on the tailnet; no TLS, no new
//! dependencies). All network I/O happens on a worker thread; `poll` only
//! drains a channel, so the emulation thread never waits on the network.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;

use super::backend::{Backend, Event, Request};

/// Room for a reasoning model's thinking before the answer.
pub const MAX_TOKENS: u32 = 2000;

/// A display frame: pixels 0x00RRGGBB, width, height.
type Frame = (Vec<u32>, usize, usize);

struct Job {
    model: String,
    prompt: String,
    frame: Option<Frame>,
    cancel: Arc<AtomicBool>,
}

pub struct Http {
    model: String,
    prompt: Vec<u8>,
    /// Work for the network thread.
    jobs: Sender<Job>,
    /// Vision: the latest frame, kept only when enabled.
    vision: bool,
    frame: Option<Frame>,
    rx: Receiver<Event>,
    /// Cancel flag of the stream in flight.
    cancel: Arc<AtomicBool>,
}

impl Http {
    /// `url` is the API base, e.g. `http://localhost:8080/v1`.
    pub fn new(url: &str, model: &str) -> Self {
        let (tx, rx) = channel();
        let (jobs, job_rx) = channel::<Job>();
        let url = url.trim_end_matches('/').to_string();
        // One long-lived worker: GENERATE on the emulation thread is just a
        // channel send (spawning a thread there can be preempted for >1 ms).
        std::thread::spawn(move || {
            for job in job_rx {
                let (body, cancel) = (request_body(&job), job.cancel);
                if let Err(e) = stream(&url, &body, &tx, &cancel) {
                    if !cancel.load(Ordering::Relaxed) {
                        let _ = tx.send(Event::Error(e.into_bytes()));
                    }
                }
            }
        });
        Http {
            model: model.to_string(),
            prompt: Vec::new(),
            jobs,
            vision: false,
            frame: None,
            rx,
            cancel: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Send the latest display frame with each GENERATE (a vision model).
    pub fn with_vision(mut self) -> Self {
        self.vision = true;
        self
    }

    fn generate(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        self.cancel = Arc::new(AtomicBool::new(false));
        let prompt = String::from_utf8_lossy(&std::mem::take(&mut self.prompt)).into_owned();
        let _ = self.jobs.send(Job {
            model: self.model.clone(),
            prompt,
            frame: self.frame.clone(),
            cancel: self.cancel.clone(),
        });
    }
}

impl Backend for Http {
    fn submit(&mut self, req: Request) {
        match req {
            Request::Prompt(t) => self.prompt.extend(t),
            Request::Generate => self.generate(),
            Request::Cancel => self.cancel.store(true, Ordering::Relaxed),
            // Agent mode needs a tool-calling protocol: out of scope here.
            Request::Result { .. } => {}
        }
    }

    fn poll(&mut self) -> Option<Event> {
        self.rx.try_recv().ok()
    }

    fn frame(&mut self, px: &[u32], w: usize, h: usize) {
        if !self.vision { return; }
        match &mut self.frame {
            Some((buf, fw, fh)) if buf.len() == px.len() => { buf.copy_from_slice(px); (*fw, *fh) = (w, h); }
            f => *f = Some((px.to_vec(), w, h)),
        }
    }
}

/// The chat request; on the worker thread, since PNG-encoding a frame
/// takes milliseconds.
fn request_body(job: &Job) -> String {
    let content = match &job.frame {
        None => serde_json::json!(job.prompt),
        Some((px, w, h)) => serde_json::json!([
            { "type": "text", "text": job.prompt },
            { "type": "image_url", "image_url": { "url": format!("data:image/png;base64,{}", base64(&png(px, *w, *h))) } },
        ]),
    };
    serde_json::json!({
        "model": job.model,
        "messages": [{ "role": "user", "content": content }],
        "max_tokens": MAX_TOKENS,
        "stream": true,
    })
    .to_string()
}

fn png(px: &[u32], w: usize, h: usize) -> Vec<u8> {
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, w as u32, h as u32);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    let rgb: Vec<u8> = px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]).collect();
    let mut wr = enc.write_header().expect("png header");
    wr.write_image_data(&rgb).expect("png data");
    drop(wr);
    out
}

fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            s.push(if i <= c.len() { T[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    s
}

/// The IIgs text screen is 7-bit: keep ASCII, turn anything else into '?'.
fn to_ascii(s: &str) -> Vec<u8> {
    s.chars().map(|c| if c.is_ascii() { c as u8 } else { b'?' }).collect()
}

fn stream(url: &str, body: &str, tx: &Sender<Event>, cancel: &AtomicBool) -> Result<(), String> {
    let rest = url.strip_prefix("http://").ok_or("only http:// URLs are supported")?;
    let (hostport, base) = rest.split_once('/').map_or((rest, ""), |(h, p)| (h, p));
    let host = hostport.split(':').next().unwrap_or(hostport);
    let addr = if hostport.contains(':') { hostport.to_string() } else { format!("{hostport}:80") };
    let mut sock = TcpStream::connect(&addr).map_err(|e| format!("connect {addr}: {e}"))?;
    sock.set_read_timeout(Some(Duration::from_secs(300))).ok();
    let path = format!("/{}/chat/completions", base.trim_matches('/')).replace("//", "/");
    write!(
        sock,
        "POST {path} HTTP/1.1\r\nHost: {host}\r\nContent-Type: application/json\r\nAccept: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .map_err(|e| e.to_string())?;

    let mut r = BufReader::new(sock);
    let mut line = String::new();
    r.read_line(&mut line).map_err(|e| e.to_string())?;
    if !line.split_whitespace().nth(1).is_some_and(|c| c == "200") {
        return Err(format!("HTTP status: {}", line.trim()));
    }
    let mut chunked = false;
    loop {
        line.clear();
        r.read_line(&mut line).map_err(|e| e.to_string())?;
        let h = line.trim();
        if h.is_empty() { break; }
        if h.to_ascii_lowercase().starts_with("transfer-encoding:") && h.to_ascii_lowercase().contains("chunked") {
            chunked = true;
        }
    }
    let body: Box<dyn BufRead> = if chunked { Box::new(BufReader::new(Chunked { inner: r, left: 0, done: false })) } else { Box::new(r) };
    for l in body.lines() {
        if cancel.load(Ordering::Relaxed) { return Ok(()); }
        let l = l.map_err(|e| e.to_string())?;
        let Some(data) = l.strip_prefix("data:").map(str::trim) else { continue };
        if data == "[DONE]" { break; }
        let v: serde_json::Value = serde_json::from_str(data).map_err(|e| format!("bad SSE JSON: {e}"))?;
        if let Some(t) = v["choices"][0]["delta"]["content"].as_str() {
            if !t.is_empty() {
                let _ = tx.send(Event::Tokens { text: to_ascii(t), last: false });
            }
        }
    }
    if !cancel.load(Ordering::Relaxed) {
        let _ = tx.send(Event::Tokens { text: Vec::new(), last: true });
    }
    Ok(())
}

/// HTTP/1.1 chunked transfer decoding.
struct Chunked<R: BufRead> {
    inner: R,
    left: usize,
    done: bool,
}

impl<R: BufRead> Read for Chunked<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.done { return Ok(0); }
        if self.left == 0 {
            let mut size = String::new();
            self.inner.read_line(&mut size)?;
            if size.trim().is_empty() {
                // CRLF closing the previous chunk.
                size.clear();
                self.inner.read_line(&mut size)?;
            }
            let hex = size.trim().split(';').next().unwrap_or("");
            self.left = usize::from_str_radix(hex, 16)
                .map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidData, "bad chunk size"))?;
            if self.left == 0 {
                self.done = true;
                return Ok(0);
            }
        }
        let want = buf.len().min(self.left);
        let n = self.inner.read(&mut buf[..want])?;
        self.left -= n;
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunked_decoding_joins_chunks() {
        let raw = b"5\r\nhello\r\n6\r\n world\r\n0\r\n\r\n";
        let mut s = String::new();
        Chunked { inner: &raw[..], left: 0, done: false }.read_to_string(&mut s).unwrap();
        assert_eq!(s, "hello world");
    }

    #[test]
    fn base64_matches_rfc4648_vectors() {
        for (i, o) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foobar", "Zm9vYmFy")] {
            assert_eq!(base64(i.as_bytes()), o);
        }
    }

    #[test]
    fn non_ascii_becomes_question_marks() {
        assert_eq!(to_ascii("caf\u{e9} ok"), b"caf? ok");
    }

    #[test]
    fn unreachable_server_is_an_error_event_not_a_hang() {
        let mut h = Http::new("http://127.0.0.1:1/v1", "m");
        h.submit(Request::Generate);
        let t = std::time::Instant::now();
        loop {
            if let Some(e) = h.poll() {
                assert!(matches!(e, Event::Error(_)), "{e:?}");
                break;
            }
            assert!(t.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}
