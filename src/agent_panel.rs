//! The agent's log beside the screen: thoughts, actions, verdicts, with
//! scrollback and a scrollbar. Drawn into the window buffer with the
//! character generator's glyphs (7×8 cells, doubled vertically like the
//! guest's own text).

use crate::video::Font;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

/// What a log entry is; it picks the colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind { Thought, Action, Problem, End, Info, State }

/// Entries the agent thread appends and the window drains.
pub type AgentLog = Arc<Mutex<VecDeque<(Kind, String)>>>;

pub const CELL_W: usize = 7;
pub const CELL_H: usize = 16;
pub const BAR_W: usize = 10;
const MAX_LINES: usize = 5000;
/// Rows the input line takes from the log while composing: a rule and the text.
const INPUT_ROWS: usize = 2;
pub const INPUT_FG: u32 = 0xFFFFFF;
/// The KILL button's face, and its label (cells from the left edge).
pub const KILL_BG: u32 = 0xB0302A;
const KILL_LABEL: &str = "[ KILL ]";
/// The TAKE OVER button (design P7 (3)): its face, and the cell it starts
/// at, after KILL's "(or F5)".
pub const TAKE_OVER_BG: u32 = 0x2A5AB0;
pub const TAKE_OVER_AT: usize = 18;
/// The END button (a conversation, Maddy 2026-10-18): after RESUME AGENT's
/// " F4".
pub const END_BG: u32 = 0x6A4A20;
pub const END_AT: usize = 39;
const END_LABEL: &str = "[ END ]";

pub struct Panel {
    lines: Vec<(Kind, String)>,
    cols: usize,
    /// Index of the top visible line.
    top: usize,
    /// Stuck to the newest line until the user scrolls up.
    follow: bool,
    /// Some = the user is typing a message to the agent.
    input: Option<String>,
    /// A session runs: the top row is the KILL button.
    killable: bool,
    /// Beside KILL: Some(false) [ TAKE OVER ], Some(true) [ RESUME AGENT ].
    take_over: Option<bool>,
    /// Offer [ END ] (a conversation's session runs).
    end: bool,
}

impl Panel {
    pub fn new(width: usize) -> Self {
        Panel { lines: Vec::new(), cols: ((width - BAR_W - 6) / CELL_W).max(10), top: 0, follow: true, input: None, killable: false, take_over: None, end: false }
    }

    pub fn rows(height: usize) -> usize { (height - 4) / CELL_H }

    /// Add an entry, word-wrapped; a blank line separates entries.
    pub fn push(&mut self, kind: Kind, text: &str, height: usize) {
        // The model's thought is marked too: only the user's own lines
        // (Info) start at the margin (mailbox #36).
        let prefix = match kind { Kind::Thought => "~ ", Kind::Action => "> ", Kind::Problem => "! ", Kind::End => "= ", Kind::Info => "", Kind::State => "" };
        // Every row after an entry's first is indented, whether a break or
        // a wrap made it: no continuation starts at the margin, where the
        // user's own lines are (mailbox #35).
        let text = format!("{prefix}{text}");
        let rows = text.lines().flat_map(|para| wrap(para, self.cols - 2));
        for (i, l) in rows.enumerate() {
            self.lines.push((kind, if i == 0 { l } else { format!("  {l}") }));
        }
        self.lines.push((kind, String::new()));
        if self.lines.len() > MAX_LINES {
            let cut = self.lines.len() - MAX_LINES;
            self.lines.drain(..cut);
            self.top = self.top.saturating_sub(cut);
        }
        if self.follow { self.top = self.max_top(height); }
    }

    /// Rows left for the log (fewer while a message is being typed, or
    /// while the KILL button is up).
    fn log_rows(&self, height: usize) -> usize {
        Self::rows(height).saturating_sub(if self.input.is_some() { INPUT_ROWS } else { 0 } + self.killable as usize)
    }

    /// Show the KILL button (a session runs) or take it away.
    pub fn set_killable(&mut self, on: bool) {
        self.killable = on;
    }

    /// Is panel point (`x`, `y`) on the KILL button?
    pub fn on_kill(&self, x: usize, y: usize) -> bool {
        self.killable && y < 2 + CELL_H && (4..4 + KILL_LABEL.len() * CELL_W).contains(&x)
    }

    /// Offer [ TAKE OVER ] (Some(false)), [ RESUME AGENT ] (Some(true)),
    /// or neither.
    pub fn set_take_over(&mut self, held: Option<bool>) {
        self.take_over = held;
    }

    fn take_over_label(&self) -> Option<&'static str> {
        self.take_over.filter(|_| self.killable).map(|h| if h { "[ RESUME AGENT ]" } else { "[ TAKE OVER ]" })
    }

    /// Is panel point (`x`, `y`) on the TAKE OVER (or RESUME AGENT) button?
    pub fn on_take_over(&self, x: usize, y: usize) -> bool {
        let Some(label) = self.take_over_label() else { return false };
        let x0 = 4 + TAKE_OVER_AT * CELL_W;
        y < 2 + CELL_H && (x0..x0 + label.len() * CELL_W).contains(&x)
    }

    /// Offer [ END ]: the session ends (a conversation's End).
    pub fn set_end(&mut self, on: bool) {
        self.end = on;
    }

    /// Is panel point (`x`, `y`) on the END button?
    pub fn on_end(&self, x: usize, y: usize) -> bool {
        let x0 = 4 + END_AT * CELL_W;
        self.end && self.killable && y < 2 + CELL_H && (x0..x0 + END_LABEL.len() * CELL_W).contains(&x)
    }

    fn max_top(&self, height: usize) -> usize { self.lines.len().saturating_sub(self.log_rows(height)) }

    pub fn composing(&self) -> bool {
        self.input.is_some()
    }

    /// Open the input line for a message to the agent.
    pub fn start_input(&mut self) {
        self.input.get_or_insert_with(String::new);
    }

    pub fn type_char(&mut self, c: char) {
        if let Some(s) = &mut self.input { if c.is_ascii() && !c.is_ascii_control() { s.push(c); } }
    }

    pub fn backspace(&mut self) {
        if let Some(s) = &mut self.input { s.pop(); }
    }

    pub fn input_line(&self) -> Option<&str> {
        self.input.as_deref()
    }

    /// Return pressed: the message, if there is one; the line closes.
    pub fn take_input(&mut self) -> Option<String> {
        self.input.take().filter(|s| !s.trim().is_empty())
    }

    pub fn cancel_input(&mut self) {
        self.input = None;
    }

    /// Wheel or drag: move by `lines` (negative = up, into history).
    pub fn scroll(&mut self, lines: isize, height: usize) {
        let max = self.max_top(height);
        self.top = (self.top as isize + lines).clamp(0, max as isize) as usize;
        self.follow = self.top == max;
    }

    /// Scrollbar thumb as (y, h) in panel pixels.
    pub fn thumb(&self, height: usize) -> (usize, usize) {
        let total = self.lines.len().max(1);
        let rows = self.log_rows(height).min(total);
        let h = (height * rows / total).max(12).min(height);
        let max = self.max_top(height);
        let y = if max == 0 { 0 } else { (height - h) * self.top / max };
        (y, h)
    }

    /// A click or drag on the scrollbar at panel-y `y`: centre the thumb there.
    pub fn drag_to(&mut self, y: usize, height: usize) {
        let (_, h) = self.thumb(height);
        let max = self.max_top(height);
        let span = height.saturating_sub(h).max(1);
        let top = (y.saturating_sub(h / 2) * max + span / 2) / span;
        self.top = top.min(max);
        self.follow = self.top == max;
    }

    pub fn visible(&self, height: usize) -> &[(Kind, String)] {
        // Following: the newest lines, however many rows the log has now.
        let top = if self.follow { self.max_top(height) } else { self.top.min(self.max_top(height)) };
        let end = (top + self.log_rows(height)).min(self.lines.len());
        &self.lines[top..end]
    }

    /// Draw into `buf` (row stride `stride`) at x0, as `width`×`height`.
    pub fn draw(&self, buf: &mut [u32], stride: usize, x0: usize, width: usize, height: usize, font: &Font) {
        const BG: u32 = 0x101418;
        for y in 0..height {
            buf[y * stride + x0..y * stride + x0 + width].fill(BG);
            buf[y * stride + x0] = 0x3A4048; // divider
        }
        // The text cells of row `r` at column 0, in `fg`.
        let text = |buf: &mut [u32], r: usize, s: &str, fg: u32| {
            for (c, ch) in s.bytes().enumerate() {
                for gy in 0..8 {
                    let bits = font.row(ch, gy);
                    for gx in 0..CELL_W {
                        if bits & (0x40 >> gx) != 0 {
                            let (x, y) = (x0 + 4 + c * CELL_W + gx, 2 + r * CELL_H + gy * 2);
                            buf[y * stride + x] = fg;
                            buf[(y + 1) * stride + x] = fg;
                        }
                    }
                }
            }
        };
        if self.killable {
            for y in 1..1 + CELL_H {
                buf[y * stride + x0 + 2..y * stride + x0 + 6 + KILL_LABEL.len() * CELL_W].fill(KILL_BG);
            }
            text(buf, 0, KILL_LABEL, 0xFFFFFF);
            text(buf, 0, &format!("{:w$} (or F5)", "", w = KILL_LABEL.len()), 0x9AA4B0);
        }
        if let Some(label) = self.take_over_label() {
            let (a, b) = (x0 + 2 + TAKE_OVER_AT * CELL_W, x0 + 6 + (TAKE_OVER_AT + label.len()) * CELL_W);
            for y in 1..1 + CELL_H {
                buf[y * stride + a..y * stride + b].fill(TAKE_OVER_BG);
            }
            text(buf, 0, &format!("{:w$}{label}", "", w = TAKE_OVER_AT), 0xFFFFFF);
            text(buf, 0, &format!("{:w$} F4", "", w = TAKE_OVER_AT + label.len()), 0x9AA4B0);
        }
        if self.end && self.killable {
            let (a, b) = (x0 + 2 + END_AT * CELL_W, x0 + 6 + (END_AT + END_LABEL.len()) * CELL_W);
            for y in 1..1 + CELL_H {
                buf[y * stride + a..y * stride + b].fill(END_BG);
            }
            text(buf, 0, &format!("{:w$}{END_LABEL}", "", w = END_AT), 0xFFFFFF);
            text(buf, 0, &format!("{:w$} F3", "", w = END_AT + END_LABEL.len()), 0x9AA4B0);
        }
        let skip = self.killable as usize;
        for (r, (kind, line)) in self.visible(height).iter().enumerate() {
            let r = r + skip;
            let fg = match kind {
                Kind::Thought => 0x9AA4B0,
                Kind::Action => 0x6EE07A,
                Kind::Problem => 0xFF7A6E,
                Kind::End => 0xFFD25E,
                Kind::Info => 0x6EB4FF,
                Kind::State => 0x5A6470,
            };
            text(buf, r, line, fg);
        }
        if let Some(text) = &self.input {
            let rule = height - INPUT_ROWS * CELL_H + CELL_H / 2;
            buf[rule * stride + x0 + 4..rule * stride + x0 + width - BAR_W].fill(0x3A4048);
            // The tail of the message, if it's longer than the line.
            let line = format!("> {text}_");
            let fit = self.cols;
            let shown = &line[line.len().saturating_sub(fit)..];
            let y0 = height - CELL_H;
            for (c, ch) in shown.bytes().enumerate() {
                for gy in 0..8 {
                    let bits = font.row(ch, gy);
                    for gx in 0..CELL_W {
                        if bits & (0x40 >> gx) != 0 {
                            let x = x0 + 4 + c * CELL_W + gx;
                            let y = y0 + gy * 2;
                            buf[y * stride + x] = INPUT_FG;
                            buf[(y + 1) * stride + x] = INPUT_FG;
                        }
                    }
                }
            }
        }
        let bx = x0 + width - BAR_W;
        let (ty, th) = self.thumb(height);
        for y in 0..height {
            let c = if (ty..ty + th).contains(&y) { 0x6A7380 } else { 0x23282E };
            buf[y * stride + bx + 2..y * stride + bx + BAR_W - 2].fill(c);
        }
    }

    /// Is panel-x `x` on the scrollbar?
    pub fn on_bar(&self, x: usize, width: usize) -> bool { x + BAR_W >= width }
}

/// Greedy word wrap to `cols`, breaking long words; ASCII only.
fn wrap(text: &str, cols: usize) -> Vec<String> {
    let text: String = text.chars().map(|c| if c.is_ascii() && !c.is_ascii_control() { c } else { '?' }).collect();
    let mut out = vec![];
    let mut line = String::new();
    for word in text.split(' ') {
        let mut word = word.to_string();
        while word.len() > cols {
            if !line.is_empty() { out.push(std::mem::take(&mut line)); }
            out.push(word[..cols].to_string());
            word = word[cols..].to_string();
        }
        if !line.is_empty() && line.len() + 1 + word.len() > cols {
            out.push(std::mem::take(&mut line));
        }
        if !line.is_empty() { line.push(' '); }
        line.push_str(&word);
    }
    out.push(line);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const H: usize = 4 + 10 * CELL_H; // ten rows

    #[test]
    fn wraps_words_and_breaks_long_ones() {
        assert_eq!(wrap("the quick brown fox", 10), ["the quick", "brown fox"]);
        assert_eq!(wrap("abcdefghijkl", 5), ["abcde", "fghij", "kl"]);
    }

    #[test]
    fn follows_the_newest_line_until_scrolled_up() {
        let mut p = Panel::new(300);
        for i in 0..30 { p.push(Kind::Action, &format!("step {i}"), H); }
        assert_eq!(p.visible(H).last().unwrap().1, "", "entry separator at the bottom");
        assert!(p.visible(H).iter().any(|(_, l)| l == "> step 29"));
        p.scroll(-5, H);
        p.push(Kind::Action, "step 30", H);
        assert!(!p.visible(H).iter().any(|(_, l)| l == "> step 30"), "scrolled up: the view stays put");
        p.scroll(1000, H);
        p.push(Kind::Action, "step 31", H);
        assert!(p.visible(H).iter().any(|(_, l)| l == "> step 31"), "back at the bottom: follows again");
    }

    #[test]
    fn the_thumb_tracks_the_view_and_dragging_moves_it() {
        let mut p = Panel::new(300);
        for i in 0..50 { p.push(Kind::Thought, &format!("t{i}"), H); }
        let (y, h) = p.thumb(H);
        assert_eq!(y + h, H, "at the bottom");
        p.drag_to(0, H);
        assert_eq!(p.thumb(H).0, 0);
        assert_eq!(p.visible(H)[0].1, "~ t0");
        p.drag_to(H, H);
        assert_eq!(p.thumb(H).0 + p.thumb(H).1, H);
    }

    #[test]
    fn draws_text_and_a_scrollbar() {
        let mut p = Panel::new(300);
        p.push(Kind::Problem, "HI", H);
        let mut buf = vec![0u32; 300 * H];
        p.draw(&mut buf, 300, 0, 300, H, &Font::load());
        assert!(buf.iter().any(|&c| c == 0xFF7A6E), "problem text drawn in its colour");
        assert!(buf.iter().any(|&c| c == 0x6A7380), "thumb drawn");
    }

    #[test]
    fn a_message_is_typed_into_the_bottom_rows_and_taken_on_return() {
        let mut p = Panel::new(300);
        for i in 0..30 { p.push(Kind::Action, &format!("step {i}"), H); }
        assert!(!p.composing());
        p.start_input();
        assert!(p.composing());
        for c in "make it fasterX".chars() { p.type_char(c); }
        p.backspace();
        // The log gives up its bottom rows to the input line, still showing the newest entry.
        assert!(p.visible(H).len() < Panel::rows(H));
        assert!(p.visible(H).iter().any(|(_, l)| l == "> step 29"));
        assert_eq!(p.input_line(), Some("make it faster"));
        assert_eq!(p.take_input().as_deref(), Some("make it faster"));
        assert!(!p.composing());
        p.start_input();
        p.cancel_input();
        assert_eq!(p.take_input(), None);
    }

    #[test]
    fn the_input_line_draws() {
        let mut p = Panel::new(300);
        p.start_input();
        for c in "hello".chars() { p.type_char(c); }
        let mut buf = vec![0u32; 300 * H];
        p.draw(&mut buf, 300, 0, 300, H, &Font::load());
        let bottom = &buf[(H - CELL_H) * 300..];
        assert!(bottom.iter().any(|&px| px == INPUT_FG), "the typed text is on the bottom row");
    }

    #[test]
    fn while_a_session_runs_the_top_row_is_a_kill_button() {
        // Mailbox #36: on a Mac laptop the F-keys need fn; a click target
        // stops the agent too.
        let mut p = Panel::new(300);
        for i in 0..30 { p.push(Kind::Action, &format!("step {i}"), H); }
        assert!(!p.on_kill(10, 5), "no session, no button");
        let rows = p.visible(H).len();
        p.set_killable(true);
        assert!(p.on_kill(4 + 2 * CELL_W, 2 + CELL_H / 2), "on the button");
        assert!(!p.on_kill(4 + 30 * CELL_W, 2 + CELL_H / 2), "beside it");
        assert!(!p.on_kill(10, 2 + 3 * CELL_H), "a log row");
        assert_eq!(p.visible(H).len(), rows - 1, "the button takes a row from the log");
        let mut buf = vec![0u32; 300 * H];
        p.draw(&mut buf, 300, 0, 300, H, &Font::load());
        assert!(buf[..300 * (2 + CELL_H)].contains(&KILL_BG), "drawn in its own colour");
        p.set_killable(false);
        assert_eq!(p.visible(H).len(), rows);
    }

    #[test]
    fn beside_kill_is_a_take_over_button_that_reads_resume_agent_while_held() {
        // Design P7 (3).
        let mut p = Panel::new(300);
        p.set_killable(true);
        let at = 4 + (TAKE_OVER_AT + 2) * CELL_W;
        assert!(!p.on_take_over(at, 2 + CELL_H / 2), "not offered until set");
        p.set_take_over(Some(false));
        assert!(p.on_take_over(at, 2 + CELL_H / 2), "on [ TAKE OVER ]");
        assert!(!p.on_kill(at, 2 + CELL_H / 2) && !p.on_take_over(4 + 2 * CELL_W, 2 + CELL_H / 2), "apart from KILL");
        assert!(!p.on_take_over(at, 2 + 3 * CELL_H), "a log row");
        let draw = |p: &Panel| { let mut b = vec![0u32; 300 * H]; p.draw(&mut b, 300, 0, 300, H, &Font::load()); b };
        let running = draw(&p);
        assert!(running[..300 * (2 + CELL_H)].contains(&TAKE_OVER_BG));
        p.set_take_over(Some(true));
        assert_ne!(draw(&p), running, "it reads [ RESUME AGENT ] while held");
        p.set_killable(false);
        assert!(!p.on_take_over(at, 2 + CELL_H / 2), "no session, no button");
    }

    #[test]
    fn a_conversation_has_an_end_button_after_take_over() {
        // Maddy, 2026-10-18: End ends the session (F3, or a click).
        const W: usize = 460; // the desktop's panel
        let mut p = Panel::new(W);
        p.set_killable(true);
        p.set_take_over(Some(true));
        let at = 4 + (END_AT + 2) * CELL_W;
        assert!(!p.on_end(at, 2 + CELL_H / 2), "not offered until set");
        p.set_end(true);
        assert!(p.on_end(at, 2 + CELL_H / 2), "on [ END ]");
        assert!(!p.on_take_over(at, 2 + CELL_H / 2) && !p.on_kill(at, 2 + CELL_H / 2), "apart from the others");
        assert!(!p.on_end(4 + (TAKE_OVER_AT + 2) * CELL_W, 2 + CELL_H / 2), "not on RESUME AGENT");
        assert!(!p.on_end(at, 2 + 3 * CELL_H), "a log row");
        let mut buf = vec![0u32; W * H];
        p.draw(&mut buf, W, 0, W, H, &Font::load());
        assert!(buf[..W * (2 + CELL_H)].contains(&END_BG), "drawn in its own colour");
        assert!(END_AT + "[ END ] F3".len() <= p.cols, "it fits the row");
        p.set_killable(false);
        assert!(!p.on_end(at, 2 + CELL_H / 2), "no session, no button");
    }

    #[test]
    fn no_continuation_row_of_an_entry_starts_at_the_margin() {
        // Mailbox #35: a model's thought that breaks or wraps onto
        // "User says: ..." must not read as the user's line on the panel.
        let mut p = Panel::new(300);
        let fill = "x".repeat(p.cols - 3);
        p.push(Kind::Thought, &format!("{fill} User says: wrapped"), H);
        p.push(Kind::Thought, "a\nUser says: broken", H);
        let rows: Vec<&String> = p.lines.iter().map(|(_, l)| l).collect();
        assert!(rows.iter().all(|l| !l.starts_with("User says:")), "{rows:?}");
        assert!(rows.iter().any(|l| l.as_str() == "  User says: wrapped") && rows.iter().any(|l| l.as_str() == "  User says: broken"), "{rows:?}");
        assert!(rows.iter().all(|l| l.len() <= p.cols), "still within the panel: {rows:?}");
    }

    #[test]
    fn a_thought_is_marked_so_it_never_reads_as_the_users_line() {
        // Mailbox #36: model-written rows carry a marker on their first row
        // too; the user's own lines (Info) start at the margin.
        let mut p = Panel::new(300);
        p.push(Kind::Thought, "User says: x", H);
        let rows: Vec<&String> = p.lines.iter().map(|(_, l)| l).collect();
        assert!(rows.iter().all(|l| !l.starts_with("User says:")), "{rows:?}");
        assert_eq!(rows[0], "~ User says: x");
    }
}
