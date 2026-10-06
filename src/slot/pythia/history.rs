//! The agent's working history: what it did and what came of it, kept
//! short. A step that repeats the last one (same action, same outcome)
//! folds into it as "(×N)"; once the history outgrows its budget, the older
//! part is compacted into a running summary, and only recent steps stay
//! verbatim.

/// History over this many characters is compacted.
pub const BUDGET: usize = 4000;
/// Steps kept verbatim after a compaction.
pub const KEEP: usize = 10;

#[derive(Clone, Debug, PartialEq)]
struct Entry {
    thought: String,
    /// The action and its outcome; equal acts fold together.
    act: String,
    count: u32,
}

#[derive(Default)]
pub struct History {
    summary: String,
    entries: Vec<Entry>,
}

impl History {
    pub fn is_empty(&self) -> bool { self.summary.is_empty() && self.entries.is_empty() }

    /// Record a step. A repeat of the last act folds into it (latest
    /// thought kept), so twenty waits are one line.
    pub fn push(&mut self, thought: &str, act: impl Into<String>) {
        let act = act.into();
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
        self.entries.push(Entry { thought: String::new(), act: text.into(), count: 1 });
    }

    /// Drop entries pushed since `mark` (a rewound step).
    pub fn mark(&self) -> usize { self.entries.len() }
    pub fn truncate(&mut self, mark: usize) { self.entries.truncate(mark); }

    fn line(e: &Entry) -> String { Self::line_with(e, true) }

    /// A line without its thought: old thoughts describe old screens.
    fn line_with(e: &Entry, thought: bool) -> String {
        let t = if !thought || e.thought.is_empty() { String::new() } else { format!("{} -> ", e.thought) };
        let n = if e.count > 1 { format!(" (x{})", e.count) } else { String::new() };
        format!("- {t}{}{n}", e.act)
    }

    /// The history as the model reads it.
    pub fn render(&self) -> String {
        let mut out = String::new();
        if !self.summary.is_empty() {
            out.push_str(&format!("Story so far (summary of earlier steps):\n{}\n\nRecent steps:\n", self.summary.trim()));
        }
        let last = self.entries.len().saturating_sub(1);
        out.push_str(&self.entries.iter().enumerate().map(|(i, e)| Self::line_with(e, i == last)).collect::<Vec<_>>().join("\n"));
        out
    }

    pub fn needs_compaction(&self) -> bool {
        self.render().len() > BUDGET && self.entries.len() > KEEP
    }

    /// Fold all but the last KEEP entries into the summary. `summarize`
    /// gets the old summary plus the aged-out steps and returns the new
    /// summary; if it fails, the old steps are dropped with a count.
    pub fn compact(&mut self, summarize: impl FnOnce(&str) -> Result<String, String>) {
        if self.entries.len() <= KEEP { return; }
        let old: Vec<Entry> = self.entries.drain(..self.entries.len() - KEEP).collect();
        let steps: u32 = old.iter().map(|e| e.count).sum();
        let text = format!("{}\n{}", self.summary, old.iter().map(Self::line).collect::<Vec<_>>().join("\n"));
        self.summary = match summarize(text.trim()) {
            Ok(s) if !s.trim().is_empty() => s.trim().to_string(),
            _ => format!("{}\n({steps} earlier steps omitted)", self.summary).trim().to_string(),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_latest_step_keeps_its_thought() {
        // Old thoughts describe old screens; kept, the model takes them
        // for the present.
        let mut h = History::default();
        h.push("the screen shows a hilltop", "typed \"WEST\": executed");
        h.push("the screen shows a beach", "typed \"LOOK\": executed");
        assert_eq!(h.render(), "- typed \"WEST\": executed\n- the screen shows a beach -> typed \"LOOK\": executed");
    }

    #[test]
    fn repeated_acts_fold_into_one_line_with_the_latest_thought() {
        let mut h = History::default();
        for i in 0..21 { h.push(&format!("still booting {i}"), "waited 2 s"); }
        h.push("the game is up", "typed \"LOOK\": executed");
        h.push("again", "typed \"LOOK\": executed");
        assert_eq!(h.render(), "- waited 2 s (x21)\n- again -> typed \"LOOK\": executed (x2)");
    }

    #[test]
    fn notes_and_different_outcomes_do_not_fold() {
        let mut h = History::default();
        h.push("t", "typed \"N\": executed");
        h.push("t", "typed \"N\": failed at key N");
        h.note("- reported done, but not done");
        assert_eq!(h.render().lines().count(), 3);
    }

    #[test]
    fn over_budget_the_old_part_becomes_a_summary_and_recent_steps_stay() {
        let mut h = History::default();
        for i in 0..60 { h.push("t", format!("typed \"GO {i} {}\": executed", "x".repeat(100))); }
        assert!(h.needs_compaction());
        let mut seen = String::new();
        h.compact(|old| { seen = old.to_string(); Ok("Went north fifty times.".into()) });
        assert!(seen.contains("GO 0") && seen.contains("GO 49") && !seen.contains("GO 50"));
        let r = h.render();
        assert!(r.starts_with("Story so far (summary of earlier steps):\nWent north fifty times."), "{r}");
        assert!(r.contains("GO 50") && r.contains("GO 59") && !r.contains("GO 49"));
        assert!(!h.needs_compaction());
        // The next compaction folds the previous summary in.
        for i in 60..120 { h.push("t", format!("typed \"GO {i} {}\": executed", "x".repeat(100))); }
        let mut seen2 = String::new();
        h.compact(|old| { seen2 = old.to_string(); Ok("Went north a lot.".into()) });
        assert!(seen2.starts_with("Went north fifty times."));
    }

    #[test]
    fn a_failed_summary_drops_old_steps_with_a_count() {
        let mut h = History::default();
        for i in 0..15 { h.push("t", format!("typed \"GO {i}\": executed")); }
        h.compact(|_| Err("server down".into()));
        assert!(h.render().starts_with("Story so far (summary of earlier steps):\n(5 earlier steps omitted)"), "{}", h.render());
    }

    #[test]
    fn a_rewound_step_leaves_no_trace() {
        let mut h = History::default();
        h.push("t", "a");
        let m = h.mark();
        h.push("t", "b");
        h.truncate(m);
        assert_eq!(h.render(), "- t -> a");
    }
}
