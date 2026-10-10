//! The Palimpsest target (design P4): the agent drives Threadsnake, the
//! Python on Palimpsest, through the card's EXEC, EVAL and STATE, which
//! the guest's own driver (`pythia().serve()`) carries out. Full control:
//! no per-action policy; KILL and the audit log are the limits.
//!
//! Each look is a STATE request. Its answer comes only once `serve()` is
//! waiting for the next proposal, so the machine has settled by the time
//! it arrives: no screen-stillness settle (mailbox #29). The screenshot is
//! an action (`look`), for graphics.

use crate::agent_panel::Kind;

use super::machine::{Config, Env, Observation, Outcome, Profile, Step};
use super::{Action, ExecResult};

/// What only the Palimpsest target does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CodeAct {
    /// Run statements in the session's globals.
    Exec(String),
    /// Evaluate one expression; its repr comes back.
    Eval(String),
    /// Read the session's state now (it comes with every look too).
    State,
    /// Attach a screenshot to the next look.
    Look,
    /// One key through Palimpsest's input queue: for a program that is
    /// reading the keyboard (input(), a game).
    Key(u8),
}

#[derive(Default)]
pub struct Palimpsest {
    /// A `look` asked for the screenshot with the next observation.
    look: bool,
}

impl Profile for Palimpsest {
    type Act = CodeAct;

    fn system_prompt(&self, cfg: &Config) -> String {
        let mut p = String::from(SYSTEM);
        if cfg.revise { p.push_str(REVISE); }
        p.push_str(RULES);
        if !cfg.notes.trim().is_empty() {
            p.push_str("\n\nNotes for this task:\n");
            p.push_str(cfg.notes.trim());
        }
        p
    }

    fn schema(&self, cfg: &Config) -> serde_json::Value {
        let mut kinds = vec!["exec", "eval", "state", "look", "key", "wait", "note", "patch"];
        if cfg.revise { kinds.push("revise"); }
        kinds.push("done");
        serde_json::json!({
            "type": "object",
            "properties": {
                "thought": { "type": "string", "maxLength": 400 },
                "do": { "type": "string", "enum": kinds },
                "input": { "type": "array", "items": { "type": "string", "maxLength": 240 }, "maxItems": 60 },
            },
            "required": ["thought", "do", "input"],
            "additionalProperties": false,
        })
    }

    fn observe(&mut self, env: &mut dyn Env, _cfg: &Config, _settle: bool) -> Result<Observation, String> {
        let mut text = String::new();
        let frame = if std::mem::take(&mut self.look) { env.look().0 } else { None };
        if frame.is_some() { text.push_str("SCREEN: the attached image, as the display shows it now.\n\n"); }
        let state = match env.propose(Action::State)? {
            (0, _, data) => String::from_utf8_lossy(&data).trim_end().to_string(),
            (v, why, _) => format!("(unavailable: the driver answered {v}, reason {why})"),
        };
        text.push_str(&format!("STATE (the session as it is now, from the driver):\n{state}\n\n"));
        Ok(Observation { frame, text, blocking: None })
    }

    fn parse(&self, reply: &str, cfg: &Config) -> Result<Step<CodeAct>, String> {
        let a = reply.find('{').ok_or_else(|| format!("no JSON action in {reply:?}"))?;
        let v: serde_json::Value = serde_json::Deserializer::from_str(&reply[a..]).into_iter().next()
            .ok_or_else(|| format!("no JSON action in {reply:?}"))?.map_err(|e| format!("bad action JSON: {e}"))?;
        let lines: Vec<String> = match &v["input"] {
            serde_json::Value::Array(a) => a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect(),
            serde_json::Value::String(t) => t.split('\n').map(str::to_string).collect(),
            _ => vec![],
        };
        let code = lines.join("\n");
        let sentence = lines.iter().map(|l| l.trim()).collect::<Vec<_>>().join(" ").trim().to_string();
        let nonempty = |s: String, what: &str| if s.trim().is_empty() { Err(format!("{what} with nothing in it")) } else { Ok(s) };
        Ok(match v["do"].as_str().unwrap_or("") {
            "exec" => Step::Act(CodeAct::Exec(nonempty(code.trim_end().to_string(), "an exec")?)),
            "eval" => Step::Act(CodeAct::Eval(nonempty(sentence.clone(), "an eval")?)),
            "state" => Step::Act(CodeAct::State),
            "look" => Step::Act(CodeAct::Look),
            "key" => Step::Act(CodeAct::Key(key(sentence.as_str())?)),
            "wait" => Step::Wait(sentence.split(|c: char| !c.is_ascii_digit()).find(|t| !t.is_empty())
                .and_then(|t| t.parse::<u64>().ok()).unwrap_or(2).clamp(1, 30)),
            "note" => Step::Note(nonempty(code.trim().to_string(), "a note")?),
            "patch" => Step::Patch(nonempty(code, "a patch")?),
            "revise" if cfg.revise => Step::Revise(nonempty(sentence, "a revised goal")?),
            "done" => {
                // "x" or "Placeholder" is a decoder falling through, not the
                // model finishing.
                if sentence.split_whitespace().count() < 2 || sentence.eq_ignore_ascii_case("placeholder") {
                    return Err(format!("done with answer {sentence:?}: done ends the session for good; \
if the goal is reached, say in a sentence what was achieved, otherwise choose another action"));
                }
                Step::Done(sentence)
            }
            d => return Err(format!("unknown action {d:?}: use exec, eval, state, look, key, wait, note, patch or done")),
        })
    }

    fn describe(&self, act: &CodeAct) -> String {
        match act {
            CodeAct::Exec(s) => format!("exec:\n{s}"),
            CodeAct::Eval(e) => format!("eval {e}"),
            CodeAct::State => "state".into(),
            CodeAct::Look => "look".into(),
            CodeAct::Key(k) => format!("key {}", key_name(*k)),
        }
    }

    fn execute(&mut self, env: &mut dyn Env, act: CodeAct) -> Result<Outcome, String> {
        let refused = |v: u8, why: u8| format!("refused by the driver (verdict {v}, reason {why})");
        Ok(Outcome::Record(match act {
            CodeAct::Exec(source) => {
                let head = first_line(&source);
                match env.propose(Action::Exec { source: source.into_bytes() })? {
                    (0, _, data) => format!("exec {head}: {}", result_line(&data, false)),
                    (v, why, _) => format!("exec {head}: {}", refused(v, why)),
                }
            }
            CodeAct::Eval(e) => match env.propose(Action::Eval { source: e.clone().into_bytes() })? {
                (0, _, data) => format!("eval {e}: {}", result_line(&data, true)),
                (v, why, _) => format!("eval {e}: {}", refused(v, why)),
            },
            CodeAct::State => match env.propose(Action::State)? {
                (0, _, data) => format!("state:\n{}", cut(&String::from_utf8_lossy(&data), 1500)),
                (v, why, _) => format!("state: {}", refused(v, why)),
            },
            CodeAct::Look => {
                self.look = true;
                "look: the screenshot comes with your next turn".into()
            }
            CodeAct::Key(k) => match env.propose(Action::KeyInject(k))? {
                (0, ..) => format!("key {}: typed", key_name(k)),
                (v, why, _) => {
                    env.panel(Kind::Problem, format!("key {} {}", key_name(k), refused(v, why)));
                    format!("key {}: {}", key_name(k), refused(v, why))
                }
            },
        }))
    }
}

/// An EXEC's or EVAL's RESULT data as one history line: the error if it
/// raised, else the repr (EVAL) and what it printed.
fn result_line(data: &[u8], eval: bool) -> String {
    let Some(r) = ExecResult::decode(data) else { return "(no result from the driver)".into() };
    let text = |b: &[u8], n| cut(&String::from_utf8_lossy(b), n);
    let mut parts = vec![];
    if !r.output.is_empty() { parts.push(format!("printed {:?}", text(&r.output, 600))); }
    if !r.error.is_empty() {
        parts.push(format!("raised {}", text(&r.error, 300)));
    } else if eval {
        parts.push(format!("= {}", text(&r.repr, 600)));
    }
    if parts.is_empty() { "done, nothing printed".into() } else { parts.join("; ") }
}

fn first_line(source: &str) -> String {
    let mut l = source.lines();
    let first = l.next().unwrap_or("").to_string();
    let more = l.count();
    if more > 0 { format!("{first:?} (+{more} lines)") } else { format!("{first:?}") }
}

/// At most `n` characters, marked when cut.
fn cut(s: &str, n: usize) -> String {
    if s.chars().count() <= n { return s.to_string(); }
    format!("{}... (cut)", s.chars().take(n).collect::<String>())
}

fn key(k: &str) -> Result<u8, String> {
    match k.to_ascii_uppercase().as_str() {
        "RETURN" | "ENTER" => Ok(0x0D),
        "ESC" | "ESCAPE" => Ok(0x1B),
        "SPACE" => Ok(b' '),
        "CTRL-C" | "CTRL+C" | "^C" => Ok(0x03),
        "LEFT" => Ok(0x08),
        "RIGHT" => Ok(0x15),
        _ if k.len() == 1 && k.is_ascii() => Ok(k.as_bytes()[0]),
        _ => Err(format!("unknown key {k:?}: one character, or RETURN, ESC, SPACE, CTRL-C, LEFT, RIGHT")),
    }
}

fn key_name(k: u8) -> String {
    match k { 0x0D => "RETURN".into(), 0x03 => "CTRL-C".into(), 0x1B => "ESC".into(), b' ' => "SPACE".into(),
        0x08 => "LEFT".into(), 0x15 => "RIGHT".into(), c => (c as char).to_string() }
}

const SYSTEM: &str = "You operate Palimpsest, a ROM for the Apple IIgs (a 65816 computer from 1987), through \
Threadsnake: a Python 3 that runs on the machine itself. You have full control: your code runs in the \
session's globals, as if typed at its >>> prompt, and nothing checks it first. Each turn you are presented with:\n\
- STATE: the session as the driver reports it now: each global (name, type, a short repr), the last exec's \
output, the display mode, and the text screen's lines. Trust it over what you remember doing.\n\
- SCREEN: a screenshot, only on the turn after you asked for one with do \"look\".\n\
- NOTEBOOK: notes you wrote yourself with do \"note\", kept across turns.\n\
- HISTORY: your earlier actions and what came of them, oldest first.\n\n\
Reply with one JSON object of three fields: \"thought\" (briefly: what to do next and why), \"do\" (the kind of \
action) and \"input\" (a list of strings, one line per string):\n\
- do \"exec\": input is Threadsnake statements, one source line per string (indent blocks with spaces, as in \
Python). They run in the session's globals; what they print, and the error line if one is raised, come back.\n\
- do \"eval\": input is one expression; its repr comes back (or the error line).\n\
- do \"state\": read the state again now (it comes with every turn anyway).\n\
- do \"look\": attach a screenshot to your next turn: for graphics, which STATE can't show.\n\
- do \"key\": input is one key for a program that is reading the keyboard (input(), a game): a character, or \
RETURN, ESC, SPACE, CTRL-C, LEFT, RIGHT.\n\
- do \"wait\": input is seconds to let the machine run, 1-30.\n\
- do \"note\": input is a note for your notebook. The notebook is shown to you every turn; your thoughts are \
not, so write down anything you will need later.\n\
- do \"patch\": input is a unified diff that edits the notebook (hunks starting with @@; \" \" context, \
\"-\" removes, \"+\" adds; a hunk of only \"+\" lines appends).\n";

const REVISE: &str = "- do \"revise\": input is your goal restated, sharper or nearer. It replaces GOAL from the \
next turn; the user's ORIGINAL GOAL stays shown and is what you answer to.\n";

const RULES: &str = "- do \"done\": input says in a sentence what was achieved. It ends the session for good: only \
when the goal is fully reached.\n\n\
Threadsnake is Python 3 with these differences that matter: ints are 31 bits (-1073741824 to 1073741823; past \
that, OverflowError); there are no floats yet (no 1.5, no / giving a float: use //); strings are bytes (ASCII); \
no classes, try/except or imports yet; exec() and eval() exist. The machine's own builtins: peek(address) reads \
a byte at a 24-bit address, poke(address, byte) writes one (the I/O page $C000-$CFFF is the hardware: careful), \
run() runs the program buffer, monitor() enters the machine-language monitor. A long-running loop holds the \
machine until it ends: keep loops bounded.\n\n\
Rules: one action per turn. Prefer exec and eval to typing keys. Check results in STATE and in what came back \
rather than assuming. When stuck, change approach rather than repeat.";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::slot::pythia::backend::Event;
    use crate::slot::pythia::http::Frame;
    use crate::slot::pythia::machine::{Machine, State, Verdict};
    use std::collections::VecDeque;
    use std::time::Duration;

    /// A scripted model and a stand-in for the guest's `serve()`: globals
    /// as text, set by `name = value` execs and read back by evals.
    #[derive(Default)]
    struct Driver {
        replies: VecDeque<String>,
        asked: Vec<String>,
        framed: Vec<bool>,
        proposals: Vec<Action>,
        globals: Vec<(String, String)>,
        settles: usize,
        looks: usize,
    }

    impl Env for Driver {
        fn cancelled(&self) -> bool { false }
        fn panel(&mut self, _k: Kind, _t: String) {}
        fn emit(&mut self, _e: Event) {}
        fn propose(&mut self, a: Action) -> Result<Verdict, String> {
            self.proposals.push(a.clone());
            let r = |output: &str, repr: &str, error: &str| ExecResult {
                output: output.into(), repr: repr.into(), error: error.into() }.encode();
            Ok(match a {
                Action::Exec { source } => {
                    let s = String::from_utf8(source).unwrap();
                    match s.split_once(" = ") {
                        Some((n, v)) => { self.globals.push((n.trim().into(), v.trim().into())); (0, 0, r("", "", "")) }
                        None if s.starts_with("print(") => (0, 0, r(&format!("{}\n", &s[6..s.len() - 1]), "", "")),
                        None => (0, 0, r("", "", "NameError: name 'nope' is not defined")),
                    }
                }
                Action::Eval { source } => {
                    let s = String::from_utf8(source).unwrap();
                    match self.globals.iter().find(|(n, _)| *n == s) {
                        Some((_, v)) => (0, 0, r("", v, "")),
                        None => (0, 0, r("", "", &format!("NameError: name '{s}' is not defined"))),
                    }
                }
                Action::State => {
                    let g: Vec<String> = self.globals.iter().map(|(n, v)| format!("{n}: int = {v}")).collect();
                    (0, 0, format!("globals:\n{}\nmode: text", g.join("\n")).into_bytes())
                }
                _ => (1, 0, vec![]),
            })
        }
        fn complete(&mut self, _s: &str, user: &str, f: Option<&Frame>, _sc: &serde_json::Value) -> Result<(String, String), String> {
            let r = self.replies.pop_front().ok_or("the script ran out")?;
            self.asked.push(user.to_string());
            self.framed.push(f.is_some());
            Ok((r, String::new()))
        }
        fn summarize(&mut self, _g: &str, _o: &str) -> Result<String, String> { Ok(String::new()) }
        fn settle(&mut self) { self.settles += 1; }
        fn look(&mut self) -> (Option<Frame>, u8) { self.looks += 1; (Some((vec![0; 4], 2, 2)), 0) }
        fn sleep(&mut self, _d: Duration) {}
    }

    fn reply(d: &str, input: &[&str]) -> String {
        serde_json::json!({"thought": "t", "do": d, "input": input}).to_string()
    }

    fn session(replies: &[String]) -> (Machine, Driver) {
        let mut env = Driver { replies: replies.iter().cloned().collect(), ..Driver::default() };
        let mut m = Machine::new(Config { goal: "work it out".into(), max_steps: 10, max_tokens: 100, ..Config::default() });
        assert_eq!(m.run(&mut env, &mut Palimpsest::default()), Ok(()));
        (m, env)
    }

    #[test]
    fn a_session_defines_calls_and_reads_back_through_exec_eval_and_state() {
        let (m, env) = session(&[
            reply("exec", &["x = 42"]),
            reply("eval", &["x"]),
            reply("exec", &["nope()"]),
            reply("done", &["x is 42."]),
        ]);
        assert_eq!(m.state, State::Done);
        assert!(env.asked[1].contains("exec \"x = 42\": done, nothing printed"), "{}", env.asked[1]);
        assert!(env.asked[1].contains("STATE (the session as it is now, from the driver):\nglobals:\nx: int = 42"), "{}", env.asked[1]);
        assert!(env.asked[2].contains("eval x: = 42"), "{}", env.asked[2]);
        assert!(env.asked[3].contains("raised NameError: name 'nope' is not defined"), "{}", env.asked[3]);
    }

    #[test]
    fn every_look_is_a_state_request_and_never_a_settle() {
        // Mailbox #29: "settled" is the driver's state (serve() answers STATE
        // only when it's waiting), not the screen holding still.
        let (_, env) = session(&[reply("exec", &["x = 1"]), reply("done", &["It is set."])]);
        assert_eq!(env.settles, 0);
        assert_eq!(env.looks, 0, "no screenshot unless asked");
        let states = env.proposals.iter().filter(|a| matches!(a, Action::State)).count();
        assert_eq!(states, 2, "one per look");
    }

    #[test]
    fn look_attaches_a_screenshot_to_the_next_turn_only() {
        let (_, env) = session(&[reply("look", &[]), reply("exec", &["x = 1"]), reply("done", &["It is drawn."])]);
        assert_eq!(env.framed, [false, true, false]);
        assert!(env.asked[1].contains("SCREEN: the attached image"));
    }

    #[test]
    fn key_goes_to_the_driver_as_a_key() {
        let (_, env) = session(&[reply("key", &["RETURN"]), reply("done", &["It is answered."])]);
        assert!(env.proposals.contains(&Action::KeyInject(0x0D)));
        assert!(env.asked[1].contains("key RETURN: refused by the driver (verdict 1, reason 0)"), "the stand-in refuses keys: {}", env.asked[1]);
    }

    #[test]
    fn a_multi_line_exec_keeps_its_lines_and_the_schema_is_this_targets() {
        let p = Palimpsest::default();
        let cfg = Config::default();
        let step = p.parse(&reply("exec", &["def f(n):", "    return n * 2"]), &cfg);
        assert_eq!(step, Ok(Step::Act(CodeAct::Exec("def f(n):\n    return n * 2".into()))));
        assert!(p.parse(&reply("type", &["RUN"]), &cfg).is_err(), "no keyboard-target actions");
        assert!(p.parse(&reply("click", &["100 100"]), &cfg).is_err());
        assert!(p.parse(&reply("done", &["x"]), &cfg).is_err());
        let kinds = p.schema(&cfg)["properties"]["do"]["enum"].clone();
        assert_eq!(kinds, serde_json::json!(["exec", "eval", "state", "look", "key", "wait", "note", "patch", "done"]));
        let sys = p.system_prompt(&cfg);
        assert!(sys.contains("31 bits") && sys.contains("no floats") && sys.contains("peek(address)"), "{sys}");
    }
}
