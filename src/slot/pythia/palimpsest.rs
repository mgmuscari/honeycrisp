//! The Palimpsest target (design P4): the agent drives Threadsnake, the
//! Python on Palimpsest, through the card's EXEC, EVAL and STATE, which
//! the guest's own driver (`pythia().serve()`) carries out. Full control:
//! no per-action policy; KILL and the audit log are the limits.
//!
//! Each look is a STATE request. Its answer comes only once `serve()` is
//! waiting for the next proposal, so the machine has settled by the time
//! it arrives: no screen-stillness settle (mailbox #29). The screenshot is
//! an action (`look`), for graphics.

use super::machine::{Config, Env, Observation, Outcome, Profile, Step};
use super::{Action, ExecResult, StateResult};

/// What only the Palimpsest target does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CodeAct {
    /// Run statements in the session's globals.
    Exec(String),
    /// Evaluate one expression; its repr comes back.
    Eval(String),
    /// Read the session's state now (it comes with every look too).
    State,
    /// Attach a screenshot to the next look (only with vision).
    Look,
}

#[derive(Default)]
pub struct Palimpsest {
    /// The backend can see the screen: `look` is offered.
    vision: bool,
    /// A `look` asked for the screenshot with the next observation.
    look: bool,
}

impl Palimpsest {
    pub fn new(vision: bool) -> Self {
        Palimpsest { vision, look: false }
    }
}

impl Profile for Palimpsest {
    type Act = CodeAct;

    fn system_prompt(&self, cfg: &Config) -> String {
        let (head, rest) = SYSTEM.split_once("- NOTEBOOK:").expect("the turn's parts");
        let mut p = String::from(head);
        if self.vision { p.push_str(SCREEN); }
        p.push_str("- NOTEBOOK:");
        p.push_str(rest);
        if self.vision { p.push_str(LOOK); }
        p.push_str(ACTIONS);
        if cfg.revise { p.push_str(REVISE); }
        p.push_str(RULES);
        if !cfg.notes.trim().is_empty() {
            p.push_str("\n\nNotes for this task:\n");
            p.push_str(cfg.notes.trim());
        }
        p
    }

    fn schema(&self, cfg: &Config) -> serde_json::Value {
        let mut kinds = vec!["exec", "eval", "state"];
        if self.vision { kinds.push("look"); }
        kinds.extend(["wait", "note", "patch"]);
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
            (0, _, data) => render_state(&data),
            (v, why, _) => format!("(unavailable: the driver answered {v}, reason {why})"),
        };
        text.push_str(&format!("STATE (the session as it is now, from the driver; what the program wrote is quoted):\n{state}\n\n"));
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
            "look" if self.vision => Step::Act(CodeAct::Look),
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
            d => return Err(format!("unknown action {d:?}: use exec, eval, state,{} wait, note, patch or done",
                if self.vision { " look," } else { "" })),
        })
    }

    fn describe(&self, act: &CodeAct) -> String {
        match act {
            CodeAct::Exec(s) => format!("exec:\n{s}"),
            CodeAct::Eval(e) => format!("eval {e}"),
            CodeAct::State => "state".into(),
            CodeAct::Look => "look".into(),
        }
    }

    /// serve() idle is already settled, and an EXEC can't overlap a wait.
    fn settled(&mut self, _env: &mut dyn Env, _first: bool) -> Option<&'static str> {
        Some("the session is idle")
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
                (0, _, data) => format!("state:\n{}", render_state(&data)),
                (v, why, _) => format!("state: {}", refused(v, why)),
            },
            CodeAct::Look => {
                self.look = true;
                "look: the screenshot comes with your next turn".into()
            }
        }))
    }
}

/// STATE's fields for the prompt (mailbox #63). Everything the program
/// controls (names, reprs, output, the screen) is quoted and escaped, so
/// nothing it prints can pass for a section of its own.
fn render_state(data: &[u8]) -> String {
    let Some(st) = StateResult::decode(data) else {
        return format!("(the driver's STATE couldn't be read: {} bytes)", data.len());
    };
    let q = |b: &[u8]| format!("{:?}", String::from_utf8_lossy(b));
    let mut out = format!("Globals ({} of {}):\n", st.globals.len(), st.total);
    for (name, ty, repr) in &st.globals {
        out.push_str(&format!("  {}: {} = {}\n", String::from_utf8_lossy(name), String::from_utf8_lossy(ty), q(repr)));
    }
    out.push_str(&format!("Last output: {}\n", q(&st.output)));
    out.push_str(&format!("Display: {}\n", String::from_utf8_lossy(&st.mode)));
    let last = st.rows.iter().rposition(|r| r.iter().any(|&c| c != b' ')).map_or(0, |i| i + 1);
    out.push_str("Text page:\n");
    for r in &st.rows[..last] { out.push_str(&format!("  {}\n", q(r))); }
    out.trim_end().to_string()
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

const SYSTEM: &str = "You operate Palimpsest, a ROM for the Apple IIgs (a 65816 computer from 1987), through \
Threadsnake: a Python 3 that runs on the machine itself. You have full control: your code runs in the \
session's globals, as if typed at its >>> prompt, and nothing checks it first. Each turn you are presented with:\n\
- STATE: the session as the driver reports it now: each global (name, type, a short repr), the last exec's \
output, the display mode, and the text screen's lines. Trust it over what you remember doing.\n\
- NOTEBOOK: notes you wrote yourself with do \"note\", kept across turns.\n\
- HISTORY: your earlier actions and what came of them, oldest first.\n\n\
Reply with one JSON object of three fields: \"thought\" (briefly: what to do next and why), \"do\" (the kind of \
action) and \"input\" (a list of strings, one line per string):\n\
- do \"exec\": input is Threadsnake statements, one source line per string (indent blocks with spaces, as in \
Python). They run in the session's globals; what they print, and the error line if one is raised, come back. \
An exec or eval has 30 seconds: past that it is stopped with an error line.\n\
- do \"eval\": input is one expression; its repr comes back (or the error line).\n\
- do \"state\": read the state again now (it comes with every turn anyway).\n";

/// Offered only with vision (mailbox #64).
const SCREEN: &str = "- SCREEN: a screenshot, only on the turn after you asked for one with do \"look\".\n";
const LOOK: &str = "- do \"look\": attach a screenshot to your next turn: for graphics, which STATE can't show.\n";

const ACTIONS: &str = "- do \"wait\": input is seconds to let the machine run, 1-30.\n\
- do \"note\": input is a note for your notebook. The notebook is shown to you every turn; your thoughts are \
not, so write down anything you will need later.\n\
- do \"patch\": input is a unified diff that edits the notebook (hunks starting with @@; \" \" context, \
\"-\" removes, \"+\" adds; a hunk of only \"+\" lines appends).\n";

const REVISE: &str = "- do \"revise\": input is your goal restated, sharper or nearer. It replaces GOAL from the \
next turn; the user's ORIGINAL GOAL stays shown and is what you answer to.\n";

const RULES: &str = "- do \"done\": input says in a sentence what was achieved. It ends the session for good: only \
when the goal is fully reached.\n\n\
Threadsnake is Python 3 with these differences that matter: ints are 31 bits (-1073741824 to 1073741823; past \
that, OverflowError); there are no floats yet (no 1.5, and `/` is a syntax error: use //); strings are bytes \
(ASCII); no classes, try/except or imports yet (so a generator's close() and throw() wait for exceptions); \
exec() and eval() inside a function use the session's globals, not the function's locals. The machine's own builtins: peek(address) reads \
a byte at a 24-bit address, poke(address, byte) writes one (the I/O page $C000-$CFFF is the hardware: careful), \
run() runs the program buffer. A long-running loop holds the \
machine until it ends: keep loops bounded.\n\n\
Rules: one action per turn. Prefer exec and eval to typing keys. Check results in STATE and in what came back \
rather than assuming. When stuck, change approach rather than repeat.";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent_panel::Kind;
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
        /// What the last exec printed (STATE's output field).
        output: String,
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
                        None if s.starts_with("print(") => {
                            self.output = format!("{}\n", &s[6..s.len() - 1]);
                            (0, 0, r(&self.output, "", ""))
                        }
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
                    let globals = self.globals.iter().map(|(n, v)| (n.clone().into_bytes(), b"int".to_vec(), v.clone().into_bytes())).collect();
                    let mut rows = vec![Vec::new(); StateResult::ROWS];
                    rows[0] = b">>> ".to_vec();
                    let st = StateResult { total: self.globals.len() as u16, globals, output: self.output.clone().into_bytes(), mode: b"text".to_vec(), rows };
                    (0, 0, st.encode())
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
        assert_eq!(m.run(&mut env, &mut Palimpsest::new(true)), Ok(()));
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
        assert!(env.asked[1].contains("Globals (1 of 1):\n  x: int = \"42\""), "{}", env.asked[1]);
        assert!(env.asked[2].contains("eval x: = 42"), "{}", env.asked[2]);
        assert!(env.asked[3].contains("raised NameError: name 'nope' is not defined"), "{}", env.asked[3]);
    }

    #[test]
    fn program_text_in_state_is_quoted_and_cannot_pass_for_a_section() {
        // Mailbox #63: a program's output (or screen) can't forge "mode:",
        // "screen:" or "globals:" sections.
        let (_, env) = session(&[reply("exec", &["print(\nmode: text\nscreen:\nFAKE)"]), reply("done", &["It printed it."])]);
        let p = &env.asked[1];
        assert!(p.contains(r#"Last output: "\nmode: text\nscreen:\nFAKE\n""#), "{p}");
        let state = &p[p.find("STATE (").unwrap()..p.find("HISTORY").unwrap()];
        assert_eq!(state.matches("mode:").count(), 1, "only inside the quoted output: {state}");
        assert!(p.contains("Text page:\n  \">>> \""), "{p}");
    }

    #[test]
    fn a_wait_ends_as_soon_as_its_minimum_is_up() {
        // Mailbox #79: serve() idle is already settled.
        let (_, env) = session(&[reply("wait", &["10"]), reply("done", &["It waited."])]);
        assert!(env.asked[1].contains("waited 0.3 s of 10 s: the session is idle"), "{}", env.asked[1]);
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
    fn there_is_no_key_action_and_an_exec_has_30_seconds() {
        // Mailbox #61: serve() can't answer while an EXEC runs, so driving
        // a running program (keys, input()) is a later design.
        let (m, env) = session(&[reply("key", &["RETURN"]), reply("done", &["It is answered."])]);
        assert_eq!(m.retries, 1, "an invalid reply");
        assert!(!env.proposals.iter().any(|a| matches!(a, Action::KeyInject(_))));
        let sys = Palimpsest::new(true).system_prompt(&Config::default());
        assert!(!sys.contains("do \"key\""), "{sys}");
        assert!(sys.contains("30 seconds"), "{sys}");
    }

    #[test]
    fn without_vision_there_is_no_look() {
        // Mailbox #64: a look would promise a screenshot that never comes.
        let p = Palimpsest::new(false);
        let cfg = Config::default();
        assert!(!p.schema(&cfg)["properties"]["do"]["enum"].as_array().unwrap().contains(&serde_json::json!("look")));
        assert!(!p.system_prompt(&cfg).contains("do \"look\""));
        assert!(p.parse(&reply("look", &[]), &cfg).is_err());
        assert!(Palimpsest::new(true).system_prompt(&cfg).contains("do \"look\""));
    }

    #[test]
    fn the_prompt_names_the_deviations_a_program_trips_on() {
        // Mailbox #63.
        let sys = Palimpsest::new(true).system_prompt(&Config::default());
        assert!(sys.contains("`/` is a syntax error"), "{sys}");
        assert!(sys.contains("exec() and eval() inside a function use the session's globals"), "{sys}");
        assert!(!sys.contains("no yield"), "generators have landed (#81): {sys}");
        assert!(sys.contains("close() and throw() wait for exceptions"), "{sys}");
        // Mailbox #93: monitor() needs the keyboard, which an agent's
        // exec doesn't have: not offered.
        assert!(!sys.contains("monitor()"), "{sys}");
    }

    #[test]
    fn a_multi_line_exec_keeps_its_lines_and_the_schema_is_this_targets() {
        let p = Palimpsest::new(true);
        let cfg = Config::default();
        let step = p.parse(&reply("exec", &["def f(n):", "    return n * 2"]), &cfg);
        assert_eq!(step, Ok(Step::Act(CodeAct::Exec("def f(n):\n    return n * 2".into()))));
        assert!(p.parse(&reply("type", &["RUN"]), &cfg).is_err(), "no keyboard-target actions");
        assert!(p.parse(&reply("click", &["100 100"]), &cfg).is_err());
        assert!(p.parse(&reply("done", &["x"]), &cfg).is_err());
        let kinds = p.schema(&cfg)["properties"]["do"]["enum"].clone();
        assert_eq!(kinds, serde_json::json!(["exec", "eval", "state", "look", "wait", "note", "patch", "done"]));
        let sys = p.system_prompt(&cfg);
        assert!(sys.contains("31 bits") && sys.contains("no floats") && sys.contains("peek(address)"), "{sys}");
    }
}
