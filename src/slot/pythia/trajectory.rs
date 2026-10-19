//! The training log: each agent run as one JSONL file, for gathering runs
//! into fine-tuning data. One line per record:
//!
//! - `start`: the run's goal, model and target.
//! - `call`: one agent model call. `messages` is ready to train on, and is
//!   exactly what the model was sent and gave back: system, user (with the
//!   screen it was shown, as a base64 PNG `image_url` part, as sent), and
//!   the assistant's answer. `observation` is the machine state the target
//!   read into that user turn; `reasoning` the model's free-form thinking.
//! - `result`: what the step's action did, as the next call's history says.
//! - `summary`: a history compaction (the aged-out history and the summary).
//! - `handback` / `resume`: a conversation's turn boundary: the agent
//!   handed the machine to the user with `message`; the user handed it
//!   back with what they `said` (empty: go on). One run is one session.
//! - `end`: how the run ended (Done, Failed, Interrupted) and why, so runs
//!   can be filtered by outcome.
//!
//! The recorder is given only what the model saw and said: never the API
//! key, which lives in the backend's job. Logging never stops an agent: the
//! first write that fails is reported once and the log goes quiet.
//!
//! The desktop writes a file; the browser keeps the lines in memory, takes
//! the time from the page, and hands the lines out as they're made.

use std::fs::File;
use std::io::{BufWriter, Write};
#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::json;

use super::wire::{answer_text, base64, frame_png};
use super::machine::Trace;

pub struct Recorder {
    run: String,
    sink: Sink,
    model: String,
    target: String,
    calls: usize,
    /// Unix seconds now.
    clock: Box<dyn Fn() -> u64 + Send>,
}

/// Where the lines go.
enum Sink {
    /// `dir/<run>.jsonl`; None once a write has failed.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    File { dir: PathBuf, out: Option<BufWriter<File>> },
    /// Kept until taken.
    Memory(Vec<String>),
}

impl Recorder {
    /// A new run's log, `<dir>/<run>.jsonl`; the directory is made if need be.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn create(dir: &Path, model: &str, target: &str) -> std::io::Result<Self> {
        std::fs::create_dir_all(dir)?;
        let run = run_id(system_secs(), &std::process::id().to_string());
        let out = BufWriter::new(File::create(dir.join(format!("{run}.jsonl")))?);
        Ok(Recorder { run, sink: Sink::File { dir: dir.to_path_buf(), out: Some(out) }, model: model.into(), target: target.into(), calls: 0, clock: Box::new(system_secs) })
    }

    /// A run kept in memory (the browser), named `<time>-<tag>-<n>`, with
    /// the time from `clock` (unix seconds).
    pub fn in_memory(model: &str, target: &str, tag: &str, clock: impl Fn() -> u64 + Send + 'static) -> Self {
        let run = run_id(clock(), tag);
        Recorder { run, sink: Sink::Memory(Vec::new()), model: model.into(), target: target.into(), calls: 0, clock: Box::new(clock) }
    }

    /// The file's path (empty for a run kept in memory).
    pub fn path(&self) -> PathBuf {
        match &self.sink {
            Sink::File { dir, .. } => dir.join(format!("{}.jsonl", self.run)),
            Sink::Memory(_) => PathBuf::new(),
        }
    }

    /// The lines made since the last take (a run kept in memory).
    pub fn take_lines(&mut self) -> Vec<String> {
        match &mut self.sink {
            Sink::Memory(l) => std::mem::take(l),
            Sink::File { .. } => Vec::new(),
        }
    }

    pub fn record(&mut self, t: &Trace) {
        if matches!(self.sink, Sink::File { out: None, .. }) { return; }
        let now = || iso((self.clock)());
        let line = match *t {
            Trace::Start { goal, max_steps } => json!({
                "type": "start", "run": self.run, "time": now(), "model": self.model, "target": self.target,
                "goal": goal, "max_steps": max_steps, "honeycrisp": env!("CARGO_PKG_VERSION"),
            }),
            Trace::Call { step, system, user, observation, frame, schema, content, reasoning } => {
                self.calls += 1;
                // The user turn as the request sent it (http.rs request_body).
                let user = match frame {
                    None => json!(user),
                    Some((px, w, h)) => json!([
                        { "type": "text", "text": user },
                        { "type": "image_url", "image_url": { "url": format!("data:image/png;base64,{}", base64(&frame_png(px, *w, *h))) } },
                    ]),
                };
                json!({
                    "type": "call", "run": self.run, "time": now(), "step": step, "call": self.calls,
                    "messages": [
                        { "role": "system", "content": system },
                        { "role": "user", "content": user },
                        { "role": "assistant", "content": answer_text(content, reasoning) },
                    ],
                    "observation": observation,
                    "reasoning": if content.trim().is_empty() { "" } else { reasoning },
                    "schema": schema,
                })
            }
            Trace::Result { step, outcome } => json!({
                "type": "result", "run": self.run, "time": now(), "step": step, "outcome": outcome,
            }),
            Trace::Summary { goal, old, summary } => json!({
                "type": "summary", "run": self.run, "time": now(), "goal": goal, "history": old, "summary": summary,
            }),
            Trace::Handback { step, message } => json!({
                "type": "handback", "run": self.run, "time": now(), "step": step, "message": message,
            }),
            Trace::Resume { step, said } => json!({
                "type": "resume", "run": self.run, "time": now(), "step": step, "said": said,
            }),
            Trace::End { state, why, steps } => json!({
                "type": "end", "run": self.run, "time": now(), "state": format!("{state:?}"), "why": why,
                "steps": steps, "calls": self.calls,
            }),
        };
        let path = self.path();
        match &mut self.sink {
            Sink::Memory(l) => l.push(line.to_string()),
            Sink::File { out, .. } => {
                if !out.as_mut().is_some_and(|o| writeln!(o, "{line}").and_then(|_| o.flush()).is_ok()) {
                    eprintln!("[pythia] training log: can't write {}; logging stops for this run", path.display());
                    *out = None;
                }
            }
        }
    }
}

/// `YYYYMMDD-HHMMSS-<tag>-<n>` (the tag is the pid on the desktop):
/// sortable, and unique within a process.
fn run_id(secs: u64, tag: &str) -> String {
    static N: AtomicUsize = AtomicUsize::new(0);
    let t = iso(secs);
    format!("{}{}{}-{}{}{}-{tag}-{}", &t[0..4], &t[5..7], &t[8..10], &t[11..13], &t[14..16], &t[17..19],
        N.fetch_add(1, Ordering::Relaxed))
}

/// Unix seconds now, from the system (the desktop; wasm has no clock).
#[cfg(not(target_arch = "wasm32"))]
fn system_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn iso(secs: u64) -> String {
    let (days, rem) = (secs / 86_400, secs % 86_400);
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", rem / 3600, rem % 3600 / 60, rem % 60)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::slot::pythia::machine::State;

    fn temp_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("honeycrisp-trajectory-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn lines(path: &Path) -> Vec<serde_json::Value> {
        std::fs::read_to_string(path).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }

    #[test]
    fn a_run_is_one_jsonl_file_whose_calls_are_ready_to_train_on() {
        let dir = temp_dir("run");
        let mut r = Recorder::create(&dir, "some/model", "palimpsest").unwrap();
        let schema = json!({ "type": "object" });
        let frame = (vec![0x00FF_0000u32; 4], 2usize, 2usize);
        r.record(&Trace::Start { goal: "print 42", max_steps: 40 });
        r.record(&Trace::Call { step: 1, system: "SYS", user: "GOAL: print 42\nSTATE: x = 1", observation: "STATE: x = 1", frame: Some(&frame), schema: &schema,
            content: r#"{"do":"exec","input":["print(42)"]}"#, reasoning: "think" });
        r.record(&Trace::Result { step: 1, outcome: "exec print(42): printed 42" });
        // A model that put its whole answer in the reasoning field (LM Studio does).
        r.record(&Trace::Call { step: 2, system: "SYS", user: "GOAL again", observation: "", frame: None, schema: &schema,
            content: "", reasoning: r#"{"do":"done","input":["42"]}"# });
        r.record(&Trace::Summary { goal: "print 42", old: "step 1", summary: "printed" });
        r.record(&Trace::End { state: State::Done, why: "42", steps: 2 });
        let l = lines(&r.path());
        assert_eq!(l.iter().map(|v| v["type"].as_str().unwrap()).collect::<Vec<_>>(), ["start", "call", "result", "call", "summary", "end"]);
        assert_eq!((l[0]["model"].as_str(), l[0]["target"].as_str(), l[0]["goal"].as_str()), (Some("some/model"), Some("palimpsest"), Some("print 42")));
        // The user turn exactly as sent: its text, then the frame as a base64 PNG.
        let png = format!("data:image/png;base64,{}", base64(&frame_png(&frame.0, 2, 2)));
        assert_eq!(l[1]["messages"], json!([
            { "role": "system", "content": "SYS" },
            { "role": "user", "content": [
                { "type": "text", "text": "GOAL: print 42\nSTATE: x = 1" },
                { "type": "image_url", "image_url": { "url": png } },
            ] },
            { "role": "assistant", "content": r#"{"do":"exec","input":["print(42)"]}"# },
        ]));
        assert!(png.starts_with("data:image/png;base64,iVBOR"), "a PNG: {}", &png[..40]);
        assert_eq!(l[1]["observation"], "STATE: x = 1", "the machine state read into the prompt");
        assert_eq!(l[1]["reasoning"], "think");
        assert_eq!((l[2]["step"].as_u64(), l[2]["outcome"].as_str()), (Some(1), Some("exec print(42): printed 42")));
        assert_eq!(l[3]["messages"][1]["content"], "GOAL again", "no frame shown: plain text");
        assert_eq!(l[3]["messages"][2]["content"], r#"{"do":"done","input":["42"]}"#, "the answer, wherever the server put it");
        assert_eq!(l[3]["reasoning"], "", "not counted twice");
        assert_eq!((l[5]["state"].as_str(), l[5]["why"].as_str(), l[5]["steps"].as_u64(), l[5]["calls"].as_u64()), (Some("Done"), Some("42"), Some(2), Some(2)));
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "one file per run: the frames are inside it");
        assert!(l.iter().all(|v| v["run"] == l[0]["run"]));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_run_kept_in_memory_matches_the_file_and_takes_its_time_from_its_caller() {
        // The browser (pythia-web U4): no filesystem, no clock of its own.
        // Its lines drain as they're made, for the page to keep.
        let dir = temp_dir("mem");
        let mut f = Recorder::create(&dir, "some/model", "palimpsest").unwrap();
        let mut m = Recorder::in_memory("some/model", "palimpsest", "web", || 1_791_712_861);
        let schema = json!({ "type": "object" });
        let frame = (vec![0x00FF_0000u32; 4], 2usize, 2usize);
        let traces = [
            Trace::Start { goal: "print 42", max_steps: 40 },
            Trace::Call { step: 1, system: "SYS", user: "GOAL", observation: "", frame: Some(&frame), schema: &schema, content: "{}", reasoning: "r" },
            Trace::Result { step: 1, outcome: "printed 42" },
        ];
        for t in &traces { f.record(t); m.record(t); }
        let first: Vec<serde_json::Value> = m.take_lines().iter().map(|l| serde_json::from_str(l).unwrap()).collect();
        m.record(&Trace::End { state: State::Done, why: "42", steps: 1 });
        f.record(&Trace::End { state: State::Done, why: "42", steps: 1 });
        let rest: Vec<serde_json::Value> = m.take_lines().iter().map(|l| serde_json::from_str(l).unwrap()).collect();
        assert_eq!((first.len(), rest.len()), (3, 1), "drained as made, each line once");
        assert!(m.take_lines().is_empty());
        let strip = |mut v: serde_json::Value| { v.as_object_mut().unwrap().remove("run"); v.as_object_mut().unwrap().remove("time"); v };
        let mem: Vec<_> = first.into_iter().chain(rest).collect();
        let file = lines(&f.path());
        assert_eq!(mem.iter().cloned().map(strip).collect::<Vec<_>>(), file.into_iter().map(strip).collect::<Vec<_>>(), "the same records");
        assert_eq!(mem[0]["time"], "2026-10-11T10:01:01Z", "the caller's clock");
        assert!(mem[0]["run"].as_str().unwrap().starts_with("20261011-100101-web-"), "{}", mem[0]["run"]);
        assert!(mem.iter().all(|v| v["run"] == mem[0]["run"]));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_conversations_turns_are_marked_by_handback_and_resume_records() {
        // One run is one session; each turn's boundary is a record.
        let mut m = Recorder::in_memory("m", "palimpsest", "web", || 0);
        let said = ["make it faster".to_string()];
        m.record(&Trace::Handback { step: 3, message: "Run it with import BOIDS." });
        m.record(&Trace::Resume { step: 3, said: &said });
        m.record(&Trace::Resume { step: 5, said: &[] });
        let l: Vec<serde_json::Value> = m.take_lines().iter().map(|l| serde_json::from_str(l).unwrap()).collect();
        assert_eq!((l[0]["type"].as_str(), l[0]["step"].as_u64(), l[0]["message"].as_str()), (Some("handback"), Some(3), Some("Run it with import BOIDS.")));
        assert_eq!((l[1]["type"].as_str(), l[1]["step"].as_u64()), (Some("resume"), Some(3)));
        assert_eq!(l[1]["said"], json!(["make it faster"]));
        assert_eq!(l[2]["said"], json!([]), "resumed without a word");
        assert!(l.iter().all(|v| v["run"] == l[0]["run"]));
    }

    #[test]
    fn two_runs_never_share_a_file() {
        let dir = temp_dir("two");
        let (a, b) = (Recorder::create(&dir, "m", "t").unwrap(), Recorder::create(&dir, "m", "t").unwrap());
        assert_ne!(a.path(), b.path());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_log_that_cant_be_made_is_an_error_not_a_panic() {
        let file = temp_dir("blocked");
        std::fs::write(&file, b"a file where the directory would go").unwrap();
        assert!(Recorder::create(&file, "m", "t").is_err());
        std::fs::remove_file(&file).unwrap();
    }

    #[test]
    fn times_are_utc_iso_8601() {
        assert_eq!(iso(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(iso(1_791_712_861), "2026-10-11T10:01:01Z"); // checked against Python's datetime
    }
}
