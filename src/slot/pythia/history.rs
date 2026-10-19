//! The agent's working history: what it did and what came of it, kept
//! short. A step that repeats the last one (same action, same outcome)
//! folds into it as "(×N)"; once the history passes its high mark, the
//! older part is compacted into a running summary, and only recent steps
//! stay verbatim. Its sizes come from the context size (`budget`).

use super::budget::Budget;

#[derive(Clone, Debug, PartialEq)]
struct Entry {
    thought: String,
    /// The action and its outcome; equal acts fold together.
    act: String,
    count: u32,
}

pub struct History {
    summary: String,
    entries: Vec<Entry>,
    pub budget: Budget,
}

impl History {
    /// Over `budget.history` characters (the high mark) the history is
    /// compacted down to recent steps of at most `budget.low`, so the next
    /// compaction is several steps away, never the next step (Maddy's
    /// window-manager run, 2026-10-19: ten big steps alone were over a
    /// single mark, and the agent re-summarized, and lost its recent work,
    /// every step). At least `budget.keep_min` steps stay verbatim.
    pub fn new(budget: Budget) -> Self { History { summary: String::new(), entries: vec![], budget } }

    pub fn is_empty(&self) -> bool { self.summary.is_empty() && self.entries.is_empty() }

    /// Record a step. A repeat of the last act folds into it (latest
    /// thought kept), so twenty waits are one line.
    pub fn push(&mut self, thought: &str, act: impl Into<String>) {
        let act = self.bound(act.into());
        let thought: String = thought.trim().chars().take(160).collect();
        if let Some(last) = self.entries.last_mut() {
            if last.act == act {
                last.count += 1;
                last.thought = thought;
                return;
            }
        }
        self.entries.push(Entry { thought, act, count: 1 });
    }

    /// A note from the system rather than a step (never folded away).
    pub fn note(&mut self, text: impl Into<String>) {
        let act = self.bound(text.into());
        self.entries.push(Entry { thought: String::new(), act, count: 1 });
    }

    /// An act within one line's budget: its head and its tail (where an
    /// error is), the middle said to be left out of the prompt, not lost
    /// on the machine (in the window-manager run the agent took a cut line
    /// for its literal having been truncated).
    fn bound(&self, act: String) -> String {
        let room = self.budget.entry.saturating_sub(100);
        if act.len() <= room { return act; }
        let back = |i: usize| (0..=i).rev().find(|&j| act.is_char_boundary(j)).unwrap_or(0);
        let head = back(room * 2 / 3);
        let tail = back(act.len() - room / 3);
        format!("{} [... {} characters of this step's result not shown here ...] {}", &act[..head], tail - head, &act[tail..])
    }

    /// The latest entry's act and how many times it ran (a repeat folds
    /// into it), to tell whether a step added one.
    pub fn last(&self) -> Option<(String, u32)> {
        self.entries.last().map(|e| (e.act.clone(), e.count))
    }

    /// Drop entries pushed since `mark` (a rewound step).
    pub fn mark(&self) -> usize { self.entries.len() }
    pub fn truncate(&mut self, mark: usize) { self.entries.truncate(mark); }

    fn line(e: &Entry) -> String { Self::line_with(e, true) }

    /// A line without its thought: old thoughts describe old screens.
    fn line_with(e: &Entry, thought: bool) -> String {
        let t = if !thought || e.thought.is_empty() { String::new() } else { format!("{} -> ", e.thought) };
        let n = if e.count > 1 { format!(" (x{})", e.count) } else { String::new() };
        // An entry's later lines are indented: none starts at the margin.
        format!("- {t}{}{n}", e.act).lines().collect::<Vec<_>>().join("\n  ")
    }

    /// The history as the model reads it.
    pub fn render(&self) -> String {
        let mut out = String::new();
        if !self.summary.is_empty() {
            // The model's own words: indented, so none passes for the user's.
            let summary = self.summary.trim().lines().map(|l| format!("  {l}")).collect::<Vec<_>>().join("\n");
            out.push_str(&format!("Story so far (summary of earlier steps):\n{summary}\n\nRecent steps:\n"));
        }
        let last = self.entries.len().saturating_sub(1);
        out.push_str(&self.entries.iter().enumerate().map(|(i, e)| Self::line_with(e, i == last)).collect::<Vec<_>>().join("\n"));
        out
    }

    pub fn needs_compaction(&self) -> bool {
        self.render().len() > self.budget.history && self.entries.len() > self.budget.keep_min
    }

    /// Fold the oldest entries into the summary until the recent ones fit
    /// the low mark (keeping at least `keep_min`). `summarize` gets the old
    /// summary plus the aged-out steps and returns the new summary (cut to
    /// `budget.summary`); if it fails, the old steps are dropped with a count.
    pub async fn compact(&mut self, summarize: impl AsyncFnOnce(&str) -> Result<String, String>) {
        let mut keep = 0;
        let mut size = 0;
        for e in self.entries.iter().rev() {
            let n = Self::line(e).len() + 1;
            if keep >= self.budget.keep_min && size + n > self.budget.low { break; }
            size += n;
            keep += 1;
        }
        if keep >= self.entries.len() { return; }
        let old: Vec<Entry> = self.entries.drain(..self.entries.len() - keep).collect();
        let steps: u32 = old.iter().map(|e| e.count).sum();
        let text = format!("{}\n{}", self.summary, old.iter().map(Self::line).collect::<Vec<_>>().join("\n"));
        self.summary = match summarize(text.trim()).await {
            Ok(s) if !s.trim().is_empty() => cut_bytes(s.trim(), self.budget.summary),
            _ => format!("{}\n({steps} earlier steps omitted)", self.summary).trim().to_string(),
        };
    }
}

/// `s` in at most `n` bytes, on a character boundary.
fn cut_bytes(s: &str, n: usize) -> String {
    let at = (0..=n.min(s.len())).rev().find(|&i| s.is_char_boundary(i)).unwrap_or(0);
    s[..at].to_string()
}

/// The agent's own notes (its plan, memory layout, findings), kept across
/// turns: unlike a thought, the notebook is not dropped from the next
/// prompt. One text document: `add` appends, `patch` edits it with
/// unified-diff hunks. It holds at most `max` characters; oldest notes go
/// first.
pub struct Notebook {
    lines: Vec<String>,
    max: usize,
}

impl Notebook {
    pub fn new(max: usize) -> Self { Notebook { lines: vec![], max } }

    pub fn add(&mut self, note: &str) {
        let note = note.trim();
        if note.is_empty() { return; }
        self.lines.extend(note.lines().map(|l| l.trim_end().to_string()));
        self.bound();
    }

    /// Apply unified-diff hunks ("@@" headers; ' ' context, '-' remove,
    /// '+' add). A hunk with no context or removals appends. All hunks
    /// apply or none do.
    pub fn patch(&mut self, diff: &str) -> Result<(), String> {
        let mut hunks: Vec<Vec<&str>> = vec![];
        for line in diff.lines() {
            if line.starts_with("@@") { hunks.push(vec![]); continue; }
            if line.starts_with("---") || line.starts_with("+++") { continue; }
            if hunks.is_empty() { hunks.push(vec![]); }
            hunks.last_mut().unwrap().push(line);
        }
        hunks.retain(|h| h.iter().any(|l| !l.trim().is_empty()));
        if hunks.is_empty() { return Err("empty patch: give @@ hunks with ' ' context, '-' and '+' lines".into()); }
        let mut lines = self.lines.clone();
        for (n, h) in hunks.iter().enumerate() {
            let (mut old, mut new) = (vec![], vec![]);
            for l in h {
                match l.chars().next() {
                    Some('-') => old.push(l[1..].trim_end().to_string()),
                    Some('+') => new.push(l[1..].trim_end().to_string()),
                    Some(' ') => { old.push(l[1..].trim_end().to_string()); new.push(l[1..].trim_end().to_string()); }
                    _ => { old.push(l.trim_end().to_string()); new.push(l.trim_end().to_string()); }
                }
            }
            if old.is_empty() { lines.extend(new); continue; }
            let at = (0..=lines.len().saturating_sub(old.len())).find(|&i| lines.get(i..i + old.len()) == Some(&old[..]))
                .ok_or_else(|| {
                    let missing = old.iter().find(|o| !lines.contains(o)).unwrap_or(&old[0]);
                    format!("hunk {}: these lines are not in the notebook as written (first missing: {missing:?}); nothing was changed", n + 1)
                })?;
            lines.splice(at..at + old.len(), new);
        }
        self.lines = lines;
        self.bound();
        Ok(())
    }

    fn bound(&mut self) {
        while self.render().len() > self.max && self.lines.len() > 1 { self.lines.remove(0); }
        // One line longer than all of it: its start, the cut said.
        if let Some(l) = self.lines.first_mut().filter(|l| l.len() > self.max) {
            const MORE: &str = " ... (the rest is over the notebook's size)";
            *l = format!("{}{MORE}", cut_bytes(l, self.max.saturating_sub(MORE.len())));
        }
    }

    pub fn render(&self) -> String { self.lines.join("\n") }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::slot::pythia::machine::block_once;
    use crate::slot::pythia::budget::Budget;

    /// The floor's budget (8K tokens): the size these tests were written at.
    fn small() -> History { History::new(Budget::for_tokens(8_000)) }
    fn notebook() -> Notebook { Notebook::new(Budget::for_tokens(8_000).notebook) }

    #[test]
    fn the_notebook_takes_unified_diff_patches() {
        let mut n = notebook();
        n.add("Layout:\ncode at $6000\nbuffers at $8000");
        n.patch("@@ -1,3 +1,4 @@\n Layout:\n-code at $6000\n+code at $6000-$67FF\n+command table at $6800\n buffers at $8000").unwrap();
        assert_eq!(n.render(), "Layout:\ncode at $6000-$67FF\ncommand table at $6800\nbuffers at $8000");
        // Two hunks; a hunk with only additions appends.
        n.patch("@@\n-buffers at $8000\n+buffers at $9000\n@@\n+TODO: clock command").unwrap();
        assert!(n.render().ends_with("buffers at $9000\nTODO: clock command"));
        // A hunk that doesn't match fails the whole patch and changes nothing.
        let before = n.render();
        let e = n.patch("@@\n-buffers at $9000\n+x\n@@\n-no such line\n+y").unwrap_err();
        assert!(e.contains("no such line"), "{e}");
        assert_eq!(n.render(), before);
        assert!(n.patch("").is_err(), "an empty patch is an error");
    }

    #[test]
    fn the_notebook_keeps_notes_across_turns_and_stays_bounded() {
        let mut n = notebook();
        assert_eq!(n.render(), "");
        n.add("Layout: code at $6000, buffers at $8000.");
        n.add("Command table at $6800.");
        assert_eq!(n.render(), "Layout: code at $6000, buffers at $8000.\nCommand table at $6800.");
        for i in 0..200 { n.add(&format!("note {i} {}", "x".repeat(50))); }
        assert!(n.render().len() <= Budget::for_tokens(8_000).notebook);
        assert!(n.render().contains("note 199"), "newest kept");
        assert!(!n.render().contains("Layout"), "oldest trimmed first");
    }

    #[test]
    fn only_the_latest_step_keeps_its_thought() {
        // Old thoughts describe old screens; kept, the model takes them
        // for the present.
        let mut h = small();
        h.push("the screen shows a hilltop", "typed \"WEST\": executed");
        h.push("the screen shows a beach", "typed \"LOOK\": executed");
        assert_eq!(h.render(), "- typed \"WEST\": executed\n- the screen shows a beach -> typed \"LOOK\": executed");
    }

    #[test]
    fn repeated_acts_fold_into_one_line_with_the_latest_thought() {
        let mut h = small();
        for i in 0..21 { h.push(&format!("still booting {i}"), "waited 2 s"); }
        h.push("the game is up", "typed \"LOOK\": executed");
        h.push("again", "typed \"LOOK\": executed");
        assert_eq!(h.render(), "- waited 2 s (x21)\n- again -> typed \"LOOK\": executed (x2)");
    }

    #[test]
    fn notes_and_different_outcomes_do_not_fold() {
        let mut h = small();
        h.push("t", "typed \"N\": executed");
        h.push("t", "typed \"N\": failed at key N");
        h.note("- reported done, but not done");
        assert_eq!(h.render().lines().count(), 3);
    }

    #[test]
    fn over_the_high_mark_the_old_part_becomes_a_summary_down_to_the_low_mark() {
        let mut h = small();
        for i in 0..120 { h.push("t", format!("typed \"GO {i} {}\": executed", "x".repeat(100))); }
        assert!(h.needs_compaction());
        let mut seen = String::new();
        block_once(h.compact(async |old: &str| { seen = old.to_string(); Ok("Went north a lot.".into()) }));
        assert!(seen.contains("GO 0"));
        let r = h.render();
        assert!(r.starts_with("Story so far (summary of earlier steps):\n  Went north a lot."), "{r}");
        assert!(r.contains("GO 119"), "the latest steps stay verbatim");
        let kept = r.split("Recent steps:\n").nth(1).unwrap();
        assert!(kept.len() <= h.budget.low && kept.lines().count() >= h.budget.keep_min, "{}", kept.len());
        assert!(!h.needs_compaction());
        // The next compaction folds the previous summary in.
        for i in 120..240 { h.push("t", format!("typed \"GO {i} {}\": executed", "x".repeat(100))); }
        let mut seen2 = String::new();
        block_once(h.compact(async |old: &str| { seen2 = old.to_string(); Ok("Went north more.".into()) }));
        assert!(seen2.starts_with("Went north a lot."));
    }

    #[test]
    fn compaction_is_rare_when_steps_are_big() {
        // Maddy's window-manager run (2026-10-19): ten big steps alone were
        // over the old budget, so every step compacted again (a summary of
        // a summary each time) and the agent never saw its own recent work.
        let mut h = small();
        let mut at = vec![];
        for i in 0..80 {
            h.push("t", format!("exec \"print(WS[{i}])\": printed \"{}\"", "y".repeat(400)));
            if h.needs_compaction() {
                at.push(i);
                block_once(h.compact(async |_: &str| Ok("summary".into())));
                let kept = h.render().split("Recent steps:\n").nth(1).unwrap().to_string();
                assert!(kept.lines().count() >= h.budget.keep_min, "at least {} recent steps stay verbatim", h.budget.keep_min);
            }
        }
        assert!(!at.is_empty() && at.len() <= 80 / 6, "{at:?}");
        assert!(at.windows(2).all(|w| w[1] - w[0] >= 5), "never step after step: {at:?}");
    }

    #[test]
    fn a_summary_is_capped() {
        let mut h = small();
        for i in 0..120 { h.push("t", format!("typed \"GO {i} {}\": executed", "x".repeat(100))); }
        block_once(h.compact(async |_: &str| Ok("w ".repeat(5000))));
        let r = h.render();
        let summary = r.split("\n\nRecent steps:").next().unwrap();
        assert!(summary.len() <= h.budget.summary + 200, "{}", summary.len());
    }

    #[test]
    fn a_failed_summary_drops_old_steps_with_a_count() {
        let mut h = small();
        for i in 0..120 { h.push("t", format!("typed \"GO {i} {}\": executed", "x".repeat(100))); }
        block_once(h.compact(async |_: &str| Err("server down".into())));
        let r = h.render();
        assert!(r.starts_with("Story so far (summary of earlier steps):\n  (") && r.contains("earlier steps omitted)"), "{r}");
    }

    #[test]
    fn a_rewound_step_leaves_no_trace() {
        let mut h = small();
        h.push("t", "a");
        let m = h.mark();
        h.push("t", "b");
        h.truncate(m);
        assert_eq!(h.render(), "- t -> a");
    }

    #[test]
    fn the_budgets_follow_the_context_size() {
        // The same 200 big steps: at 8K tokens they are compacted, at 32K
        // they all stay verbatim, and the notebook keeps more.
        let at = |tokens| {
            let mut h = History::new(Budget::for_tokens(tokens));
            for i in 0..100 { h.push("t", format!("exec \"step {i}\": printed \"{}\"", "z".repeat(300))); }
            h.needs_compaction()
        };
        assert!(at(8_000));
        assert!(!at(32_000));
        let mut n = Notebook::new(Budget::for_tokens(32_000).notebook);
        for i in 0..100 { n.add(&format!("note {i} {}", "x".repeat(50))); }
        assert!(n.render().contains("note 0"), "6,000 characters of notes are kept whole at 32K");
    }

    #[test]
    fn a_step_too_big_for_its_line_keeps_its_head_and_its_tail_and_says_so() {
        // A step's line is at most the low mark over KEEP_MIN, so the steps
        // always kept verbatim fit it.
        let mut h = small();
        let entry = h.budget.entry;
        h.push("t", format!("exec \"go()\": printed \"{}\"; raised ValueError: the end", "w".repeat(5 * entry)));
        let r = h.render();
        assert!(r.len() <= entry + 200, "{} > {entry}", r.len());
        assert!(r.contains("exec \"go()\": printed"), "the head stays: {r}");
        assert!(r.contains("raised ValueError: the end"), "the tail (an error) stays: {r}");
        assert!(r.contains("characters of this step's result not shown here"), "the cut is said, as the prompt's: {r}");
        h.note("x".repeat(5 * entry));
        assert!(h.render().len() <= 2 * entry + 400, "a note is held to it too");
    }
}
