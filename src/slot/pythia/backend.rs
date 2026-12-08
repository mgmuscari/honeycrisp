//! The brain behind the mailbox. The card never blocks on it: requests go
//! in with `submit`, events come out of `poll`, which returns at once.

use std::collections::VecDeque;

/// A request decoded from a mailbox frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    /// Append text to the pending prompt.
    Prompt(Vec<u8>),
    Generate,
    /// Pursue the pending prompt as a goal: look, propose actions, repeat.
    Agent,
    Cancel,
    /// The driver's verdict on proposal `seq` (see `Verdict`), plus the value
    /// read for a read action.
    /// The driver's verdict; `data` carries what a READ_MEM read.
    Result { seq: u16, verdict: u8, value: u8, data: Vec<u8> },
    /// Prompt context the card hands the backend from its reasoning history
    /// (digest + recent steps), to seed the next GENERATE/agent prompt.
    History(Vec<u8>),
}

/// Something the card should tell the IIgs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// A response chunk; `last` ends the stream.
    Tokens { text: Vec<u8>, last: bool },
    /// The model's reasoning for the action it is about to propose. The card
    /// records it in the history; it is never acted on.
    Reasoning(Vec<u8>),
    /// An agent action for the driver to vet and perform.
    Propose(crate::slot::pythia::Action),
    Error(Vec<u8>),
    /// Write `data` at `addr` (bank from the IIgs DMA bank register) by bus
    /// mastering. Only happens with the physical switch on and a session grant.
    Dma { addr: u16, data: Vec<u8> },
}

/// The cause an agent session's ERROR carries when it was cancelled (or
/// KILLed): the host hears that the session ended, and why.
pub const CANCELLED: &[u8] = b"cancelled";

pub trait Backend: Send {
    fn submit(&mut self, req: Request);
    fn poll(&mut self) -> Option<Event>;
    /// True only when a request in flight needs a fresh frame. The card asks
    /// this before copying anything, so idle frames cost nothing.
    fn wants_frame(&self) -> bool { false }
    /// Deliver a display frame (vision tap), 0x00RRGGBB, `w` x `h`. Called on
    /// the emulation thread, only while `wants_frame` is true.
    fn frame(&mut self, _px: &[u32], _w: usize, _h: usize) {}
    /// The display mode of the next frame (`slot::vmode` bits).
    fn video_mode(&mut self, _mode: u8) {}
    /// Once a frame: whether any drive motor runs.
    /// Wants each drive's catalog, delivered with `disk_catalog`.
    fn wants_catalog(&self) -> bool { false }
    fn disk_catalog(&mut self, _text: &str) {}
    /// Wants the super hi-res screen's text picture, delivered with
    /// `screen_picture` ("" when super hi-res is off).
    fn wants_picture(&self) -> bool { false }
    fn screen_picture(&mut self, _text: &str) {}
    /// Wants the agent's code in flight stopped (`run`), answered with
    /// `code_stopped`: whether code was running.
    fn wants_stop(&self) -> bool { false }
    fn code_stopped(&mut self, _running: bool) {}
    /// Wants the text screen, delivered with `screen_text`.
    fn wants_text(&self) -> bool { false }
    fn screen_text(&mut self, _text: &str) {}
    /// Holds a driven program open (docs/design/agent-live-keys.md): its
    /// clock kept at 0, and `next_key` and `live_status` once a frame. A
    /// stop gives this up first: held, its clock would be put back.
    fn wants_live(&self) -> bool { false }
    /// The next key for the program: asked while it runs and the type-ahead
    /// queue is empty, so at most one is ever queued.
    fn next_key(&mut self) -> Option<u8> { None }
    fn live_status(&mut self, _status: &crate::slot::LiveStatus) {}
    fn drive_busy(&mut self, _on: bool) {}
    /// The guest's pause, each time it changes (its PAUSED notes, a reset,
    /// a KILL): the one truth of whether one is open (mailbox #15).
    fn pause(&mut self, _p: Option<&crate::slot::pythia::Pause>) {}
    /// The card was reset: nothing from before it may reach the card after.
    /// Required, so no backend can forget it (mailbox #51): a backend that
    /// still sends what a job before the reset produced ends the next
    /// session with it.
    fn reset(&mut self);
}

/// Deterministic backend for tests: GENERATE streams the prompt back, one
/// word (with its trailing space) per chunk. Scripted events go out first,
/// before anything generated.
#[derive(Default)]
pub struct Echo {
    prompt: Vec<u8>,
    out: VecDeque<Event>,
    pub results: Vec<Request>,
}

impl Echo {
    pub fn new() -> Self {
        Self::default()
    }

    /// Queue events as if the model had produced them (agent proposals).
    pub fn scripted(events: impl IntoIterator<Item = Event>) -> Self {
        Echo { out: events.into_iter().collect(), ..Self::default() }
    }
}

impl Backend for Echo {
    fn submit(&mut self, req: Request) {
        match req {
            Request::Prompt(t) => self.prompt.extend(t),
            Request::Generate => {
                let text = std::mem::take(&mut self.prompt);
                let mut words: Vec<&[u8]> = text.split_inclusive(|&b| b == b' ').collect();
                if words.is_empty() { words.push(&[]); }
                let n = words.len();
                for (i, w) in words.into_iter().enumerate() {
                    self.out.push_back(Event::Tokens { text: w.to_vec(), last: i + 1 == n });
                }
            }
            // No model behind Echo: the agent gives up at once.
            Request::Agent => self.out.push_back(Event::Tokens { text: Vec::new(), last: true }),
            Request::Cancel => self.out.retain(|e| !matches!(e, Event::Tokens { .. })),
            r @ Request::Result { .. } => self.results.push(r),
            Request::History(_) => {}
        }
    }

    fn poll(&mut self) -> Option<Event> {
        self.out.pop_front()
    }

    /// Nothing runs behind a script, and tests queue it before resetting.
    fn reset(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn echo_streams_the_prompt_word_by_word() {
        let mut e = Echo::new();
        e.submit(Request::Prompt(b"HELLO ".to_vec()));
        e.submit(Request::Prompt(b"PYTHIA".to_vec()));
        assert_eq!(e.poll(), None, "nothing until GENERATE");
        e.submit(Request::Generate);
        assert_eq!(e.poll(), Some(Event::Tokens { text: b"HELLO ".to_vec(), last: false }));
        assert_eq!(e.poll(), Some(Event::Tokens { text: b"PYTHIA".to_vec(), last: true }));
        assert_eq!(e.poll(), None);
    }

    #[test]
    fn cancel_drops_unsent_tokens() {
        let mut e = Echo::new();
        e.submit(Request::Prompt(b"A B C".to_vec()));
        e.submit(Request::Generate);
        e.poll();
        e.submit(Request::Cancel);
        assert_eq!(e.poll(), None);
    }
}
