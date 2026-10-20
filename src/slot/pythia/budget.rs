//! How much the agent sees: one setting, the context size in tokens, and a
//! fixed share of it for each part of the prompt (Maddy, 2026-10-19: "agent
//! context needs to be far more than 2000 characters, that's not nearly
//! enough to build useful software").
//!
//! The context size is the prompt's: the system prompt and the turn the
//! agent reads, not its reply (max_tokens). Set it to the model's window
//! less max_tokens. A token is taken as 4 characters.
//!
//! The prompt's fixed FRAME (the system prompt, the schema, STATE and DISKS)
//! comes off first; the room left is shared out by SHARES. At the three
//! sizes the tests pin (characters):
//!
//! | part                          | share | 8K (floor) | 32K (default) | 128K (cap) |
//! |-------------------------------|------:|-----------:|--------------:|-----------:|
//! | room (4 x tokens - FRAME)     |       |     12,000 |       108,000 |    492,000 |
//! | history, high mark            | 55 %  |      6,600 |        59,400 |    270,600 |
//! | history, low mark             | 27.5% |      3,300 |        29,700 |    135,300 |
//! |   its summary (within)        |  8 %  |        960 |         8,640 |     39,360 |
//! |   one step's result (within)  |  3.5% |        420 |         3,780 |     17,220 |
//! | notebook                      | 10 %  |      1,200 |        10,800 |     49,200 |
//! | pinned source                 | 14 %  |      1,680 |        15,120 |     68,880 |
//! | definitions list              |  4 %  |        480 |         4,320 |     19,680 |
//! | earlier sessions              |  8 %  |        960 |         8,640 |     39,360 |
//! | library cards (mounted disks) |  3 %  |        360 |         3,240 |     14,760 |
//! | slack (screenshot, the user's lines, notes) | 6 % | | | |
//!
//! A step's whole line is at most the low mark over KEEP_MIN, so the steps
//! always kept verbatim fit it. Below 8K tokens the floor's budgets hold
//! (the frame alone is ~5K); above 128K the shares stop growing (a longer
//! prompt costs time and money and buys little attention).

/// The default context size, in tokens.
pub const DEFAULT_TOKENS: usize = 32_000;
/// The least it is taken as: small local models.
pub const MIN_TOKENS: usize = 8_000;
/// The most the shares grow to.
pub const MAX_TOKENS: usize = 128_000;
/// Characters per token, roughly.
pub const CHARS_PER_TOKEN: usize = 4;
/// The prompt's fixed part, in characters: the system prompt (Palimpsest's,
/// the longest: with its schema ~15,900, pinned under 16,000 by
/// palimpsest.rs; its reference capped at 9,000), the schema,
/// STATE (one card frame, at most 2,034 bytes before quoting) and DISKS.
pub const FRAME: usize = 20_000;
/// Steps always kept verbatim, however big.
pub const KEEP_MIN: usize = 6;

/// Each part's share of the room, in thousandths. The one place to tune.
pub struct Shares {
    /// History over this is compacted...
    pub history: usize,
    /// ...down to recent steps of at most this.
    pub low: usize,
    /// The summary of what was compacted (part of the history).
    pub summary: usize,
    /// What one result shows of the program's output, error or value.
    pub printed: usize,
    pub notebook: usize,
    /// SOURCE: the pinned definitions, in full.
    pub source: usize,
    /// YOUR DEFINITIONS: one line per def.
    pub definitions: usize,
    /// EARLIER SESSIONS: the card's digest of sessions before this one.
    pub earlier: usize,
    /// LIBRARY CARDS: what each mounted library is for (deck/CARD.txt).
    pub cards: usize,
}

pub const SHARES: Shares = Shares {
    history: 550, low: 275, summary: 80, printed: 35,
    notebook: 100, source: 140, definitions: 40, earlier: 80, cards: 30,
};

/// The budgets for one context size, in characters (bytes, as the prompt
/// is measured).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Budget {
    /// The context size these were derived from, as given.
    pub tokens: usize,
    pub history: usize,
    pub low: usize,
    pub keep_min: usize,
    pub summary: usize,
    /// One history line at most: KEEP_MIN of them fit the low mark.
    pub entry: usize,
    pub printed: usize,
    pub notebook: usize,
    pub source: usize,
    pub definitions: usize,
    pub earlier: usize,
    /// The mounted libraries' cards, cut at whole lines.
    pub cards: usize,
    /// A traceback's frames, and each frame's locals.
    pub trace_frames: usize,
    pub trace_locals: usize,
}

impl Budget {
    pub fn for_tokens(tokens: usize) -> Budget {
        let room = tokens.clamp(MIN_TOKENS, MAX_TOKENS) * CHARS_PER_TOKEN - FRAME;
        let share = |s: usize| room * s / 1000;
        let low = share(SHARES.low);
        let entry = low / KEEP_MIN;
        Budget {
            tokens,
            history: share(SHARES.history),
            low,
            keep_min: KEEP_MIN,
            summary: share(SHARES.summary),
            entry,
            // Room in the step's line for its head ("exec ...: printed").
            printed: share(SHARES.printed).min(entry.saturating_sub(200)),
            notebook: share(SHARES.notebook),
            source: share(SHARES.source),
            definitions: share(SHARES.definitions),
            earlier: share(SHARES.earlier),
            cards: share(SHARES.cards),
            trace_frames: (entry / 600).max(4),
            trace_locals: (entry / 300).max(8),
        }
    }

    /// The prompt's most, in characters.
    pub fn chars(&self) -> usize { self.tokens.clamp(MIN_TOKENS, MAX_TOKENS) * CHARS_PER_TOKEN }
}

impl Default for Budget {
    fn default() -> Self { Budget::for_tokens(DEFAULT_TOKENS) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn budgets_scale_with_the_context_size() {
        let (small, mid, big) = (Budget::for_tokens(8_000), Budget::for_tokens(32_000), Budget::for_tokens(128_000));
        assert_eq!((mid.history, mid.low, mid.summary, mid.notebook, mid.source, mid.definitions, mid.earlier, mid.printed),
            (59_400, 29_700, 8_640, 10_800, 15_120, 4_320, 8_640, 3_780), "the 32K row of the table");
        assert_eq!((small.cards, mid.cards, big.cards), (360, 3_240, 14_760), "library cards, the three rows");
        assert_eq!((small.history, small.low, small.notebook, small.source), (6_600, 3_300, 1_200, 1_680), "the 8K row");
        assert_eq!((big.history, big.notebook, big.source), (270_600, 49_200, 68_880), "the 128K row");
        assert_eq!(Budget::default(), mid, "32K is the default");
        for b in [small, mid, big] { assert_eq!(b.keep_min, 6); }
        assert!(mid.trace_frames > small.trace_frames && mid.trace_locals > small.trace_locals);
    }

    #[test]
    fn below_the_floor_and_above_the_cap_the_budgets_hold() {
        let floor = Budget::for_tokens(MIN_TOKENS);
        assert_eq!(Budget { tokens: 2_000, ..floor }, Budget::for_tokens(2_000));
        assert_eq!(Budget { tokens: 0, ..floor }, Budget::for_tokens(0));
        let cap = Budget::for_tokens(MAX_TOKENS);
        assert_eq!(Budget { tokens: 1_000_000, ..cap }, Budget::for_tokens(1_000_000));
    }

    #[test]
    fn the_parts_fit_the_context() {
        for t in [8_000, 16_000, 32_000, 100_000, 128_000] {
            let b = Budget::for_tokens(t);
            assert!(FRAME + b.history + b.notebook + b.source + b.definitions + b.earlier + b.cards <= b.chars(), "{t}: {b:?}");
            assert!(b.keep_min * b.entry <= b.low, "the steps kept verbatim fit the low mark: {b:?}");
            assert!(b.summary + b.low < b.history, "after compaction the history is under its high mark: {b:?}");
            assert!(b.printed < b.entry, "{b:?}");
        }
    }
}
