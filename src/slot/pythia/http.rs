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

pub struct Http {
    model: String,
    prompt: Vec<u8>,
    /// Jobs to the worker thread: (request body, cancel flag).
    jobs: Sender<(String, Arc<AtomicBool>)>,
    rx: Receiver<Event>,
    /// Cancel flag of the stream in flight.
    cancel: Arc<AtomicBool>,
}

impl Http {
    /// `url` is the API base, e.g. `http://localhost:8080/v1`.
    pub fn new(url: &str, model: &str) -> Self {
        let (tx, rx) = channel();
        let (jobs, job_rx) = channel::<(String, Arc<AtomicBool>)>();
        let url = url.trim_end_matches('/').to_string();
        // One long-lived worker: GENERATE on the emulation thread is just a
        // channel send (spawning a thread there can be preempted for >1 ms).
        std::thread::spawn(move || {
            for (body, cancel) in job_rx {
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
            rx,
            cancel: Arc::new(AtomicBool::new(false)),
        }
    }

    fn generate(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        self.cancel = Arc::new(AtomicBool::new(false));
        let prompt = String::from_utf8_lossy(&std::mem::take(&mut self.prompt)).into_owned();
        let body = serde_json::json!({
            "model": self.model,
            "messages": [{ "role": "user", "content": prompt }],
            "stream": true,
        })
        .to_string();
        let _ = self.jobs.send((body, self.cancel.clone()));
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
