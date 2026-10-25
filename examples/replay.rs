//! Debug aid: replay an agent's typed keys through the reference driver at
//! one pump per frame (as the window does) and report what arrived.
use honeycrisp::machine::{normalize_rom, Machine};
use honeycrisp::pythia_host::*;
use honeycrisp::slot::pythia::backend::{Echo, Event};
use honeycrisp::slot::pythia::{op, Action, Pythia};
fn main() {
    let text = std::env::args().nth(1).unwrap().replace('⏎', "\r");
    let mut m = Machine::new(normalize_rom(std::fs::read("roms/rom01.bin").unwrap()), 18);
    let events: Vec<Event> = text.bytes().map(|k| Event::Propose(Action::KeyInject(k))).collect();
    boot_rom01_to_applesoft(&mut m);
    m.sys.insert_card(4, Box::new(Pythia::with_backend(4, Box::new(Echo::scripted(events))))).unwrap();
    grant_input(&mut m, 4).unwrap();
    declare_driver_memory(&mut m, 4);
    request(&mut m, 4, op::PROMPT, b"replay");
    request(&mut m, 4, op::AGENT, b"");
    let (mut typed, mut last_typed_frame) = (0, 0);
    for f in 0..3000u64 {
        m.run_frame();
        match pump(&mut m, 4) {
            Step::Typed(_) => { typed += 1; last_typed_frame = f; }
            Step::Idle => {}
            s => println!("frame {f}: {s:?}"),
        }
    }
    println!("typed {typed} of {} keys; last at frame {last_typed_frame}; PC={:02X}:{:04X}", text.len(), m.cpu.pbr, m.cpu.pc);
}
