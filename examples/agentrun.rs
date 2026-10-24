//! Debug aid: the Applesoft agent demo headless against the real backend,
//! with a watchdog that dumps card state when typing stalls.
use honeycrisp::machine::{normalize_rom, Machine};
use honeycrisp::pythia_host::*;
use honeycrisp::slot::pythia::http::Http;
use honeycrisp::slot::pythia::{op, Pythia};
use std::time::Instant;
use honeycrisp::cpu::Bus;
fn main() {
    let goal = std::env::args().nth(1).unwrap();
    let mut m = Machine::new(normalize_rom(std::fs::read("roms/rom01.bin").unwrap()), 18);
    boot_rom01_to_applesoft(&mut m);
    let http = Http::new("http://localhost:1234/v1", "qwen3.6-35b-a3b-ud-mlx").with_vision().with_applesoft_listing().with_max_tokens(4000).with_max_steps(60);
    m.sys.insert_card(4, Box::new(Pythia::with_backend(4, Box::new(http)))).unwrap();
    grant_input(&mut m, 4).unwrap();
    declare_driver_memory(&mut m, 4);
    request(&mut m, 4, op::PROMPT, goal.as_bytes());
    request(&mut m, 4, op::AGENT, b"");
    let t0 = Instant::now();
    let mut last = Instant::now();
    let mut typed = 0;
    let mut recent: std::collections::VecDeque<String> = Default::default();
    m.sys.io_log = Some(Vec::new());
    loop {
        // CPU-side accesses to the card's registers (host accesses are
        // cleared below, after pump, so only the guest's remain here).
        // Real-time-ish pacing so model latency maps onto emulated time.
        let pc_before = (m.cpu.pbr, m.cpu.pc);
        m.run_frame();
        for (a, w, r) in m.sys.io_log.as_mut().unwrap().drain(..) {
            if (0xC0C0..=0xC0CF).contains(&a) {
                println!("{:.1}s GUEST {} ${a:04X} {} (frame began at PC {:02X}:{:04X}, now {:02X}:{:04X})", t0.elapsed().as_secs_f32(),
                    if w.is_some() { "write" } else { "read " }, w.map_or(format!("-> {r:02X}"), |v| format!("<- {v:02X}")), pc_before.0, pc_before.1, m.cpu.pbr, m.cpu.pc);
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(16));
        let cause_before = m.sys.slots[4].as_ref().unwrap().debug_state();
        let step = pump(&mut m, 4);
        m.sys.io_log.as_mut().unwrap().clear();
        if step != Step::Idle || !cause_before.contains("cause=08") && !cause_before.contains("cause=00") {
            recent.push_back(format!("{step:?} | before: {cause_before} | after: {}", m.sys.slots[4].as_ref().unwrap().debug_state()));
            if recent.len() > 30 { recent.pop_front(); }
        }
        match step {
            Step::Typed(_) => { typed += 1; last = Instant::now(); }
            Step::Idle => {}
            s => { println!("{:.0}s {s:?} (typed {typed})", t0.elapsed().as_secs_f32()); if matches!(s, Step::Done(_) | Step::Failed(_)) { break; } }
        }
        if last.elapsed().as_secs() == 20 && typed > 0 {
            let st = m.sys.read(0xC0C0); let cause = m.sys.read(0xC0C4);
            let (h, t) = (m.sys.mem.fast[HEAD as usize], m.sys.mem.fast[TAIL as usize]);
            println!("{:.0}s STALL 20s after key {typed}: status={st:02X} cause={cause:02X} queue head={h} tail={t} PC={:02X}:{:04X}\n   card: {}", t0.elapsed().as_secs_f32(), m.cpu.pbr, m.cpu.pc, m.sys.slots[4].as_ref().unwrap().debug_state());
            for r in &recent { println!("   {r}"); }
            last = Instant::now() - std::time::Duration::from_secs(21);
        }
        if t0.elapsed().as_secs() > 420 { println!("timeout; typed {typed}"); break; }
    }
}
