//! SingleStepTests 65816 vectors (https://github.com/SingleStepTests/65816).
//! Data lives in `testdata/65816/{XX}.{e,n}.json`; tests skip cleanly when it is absent.
//!
//! Each vector is checked for final registers, memory, cycle count and the exact
//! per-cycle bus trace (address, read/write/idle, value).
//!
//! MVN/MVP (44, 54): the vectors stop the clock after a fixed 100 cycles, which
//! usually lands mid-way through a re-executed move. We run whole steps for every
//! complete 7-cycle move, check the trace prefix, memory and every register except
//! PC (which the hardware leaves pointing into the half-fetched instruction).
//!
//! Env knobs: `SST_OPS=a9,6d` restricts opcodes, `SST_SAMPLE=n` sets the per-file
//! sample size of the default test, `SST_VERBOSE=1` dumps the first failure per file.

use honeycrisp::cpu::{Bus, Cpu};
use serde::Deserialize;
use std::path::PathBuf;

#[derive(Deserialize)]
struct State {
    pc: u16,
    s: u16,
    p: u8,
    a: u16,
    x: u16,
    y: u16,
    dbr: u8,
    d: u16,
    pbr: u8,
    e: u8,
    ram: Vec<(u32, u8)>,
}

#[derive(Deserialize)]
struct Case {
    name: String,
    initial: State,
    #[serde(rename = "final")]
    fin: State,
    cycles: Vec<(Option<u32>, Option<u8>, String)>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    R,
    W,
    I,
}

struct TestBus {
    mem: Vec<u8>,
    touched: Vec<u32>,
    log: Vec<(u32, Kind, u8)>,
}

impl Bus for TestBus {
    fn read(&mut self, addr: u32) -> u8 {
        assert!(addr < 1 << 24, "address out of range: {addr:#x}");
        let v = self.mem[addr as usize];
        self.log.push((addr, Kind::R, v));
        v
    }
    fn write(&mut self, addr: u32, val: u8) {
        assert!(addr < 1 << 24, "address out of range: {addr:#x}");
        self.mem[addr as usize] = val;
        self.touched.push(addr);
        self.log.push((addr, Kind::W, val));
    }
    fn idle(&mut self, addr: u32) {
        self.log.push((addr, Kind::I, 0));
    }
}

fn data_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata/65816")
}

/// Split a top-level JSON array of objects into object slices, stopping after `limit`.
fn split_objects(buf: &[u8], limit: usize) -> Vec<&[u8]> {
    let (mut out, mut depth, mut start) = (Vec::new(), 0usize, 0usize);
    for (i, &b) in buf.iter().enumerate() {
        match b {
            b'{' => {
                if depth == 0 {
                    start = i;
                }
                depth += 1;
            }
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    out.push(&buf[start..=i]);
                    if out.len() == limit {
                        break;
                    }
                }
            }
            _ => {}
        }
    }
    out
}

#[derive(Default)]
struct Tally {
    run: usize,
    state_fail: usize,
    count_fail: usize,
    trace_fail: usize,
}

fn run_case(c: &Case, bus: &mut TestBus, verbose: bool) -> (bool, bool, bool) {
    for &a in &bus.touched {
        bus.mem[a as usize] = 0;
    }
    bus.touched.clear();
    bus.log.clear();
    for &(a, v) in &c.initial.ram {
        bus.mem[a as usize] = v;
        bus.touched.push(a);
    }
    let i = &c.initial;
    let mut cpu = Cpu {
        a: i.a,
        x: i.x,
        y: i.y,
        s: i.s,
        d: i.d,
        dbr: i.dbr,
        pbr: i.pbr,
        pc: i.pc,
        p: i.p,
        e: i.e != 0,
        ..Cpu::default()
    };
    if cpu.e {
        // The vectors seed S with a random high byte even in emulation mode, a state
        // the chip cannot hold (SH is forced to 01); every final state has SH = 01.
        cpu.s = 0x100 | (cpu.s & 0xFF);
    }
    let opcode = bus.mem[((i.pbr as u32) << 16 | i.pc as u32) as usize];
    let block_move = opcode == 0x44 || opcode == 0x54;
    let want_cycles = c.cycles.len() as u32;
    let mut cycles = 0;
    let mut partial = false;
    if block_move {
        // One step per byte moved; stop before a step that would run past the cutoff.
        while cycles + 7 <= want_cycles {
            cycles += cpu.step(bus);
            if cpu.pc != i.pc || cpu.pbr != i.pbr {
                break;
            }
        }
        partial = cycles != want_cycles;
    } else {
        cycles = cpu.step(bus);
        if opcode == 0xCB || opcode == 0xDB {
            // WAI/STP vectors append one cycle of the halted chip with a floating
            // bus (address null): that is our next step, a single idle cycle.
            let mut halted = Cpu {
                cycles: 0,
                ..cpu.clone()
            };
            cycles += halted.step(bus);
            let ok = bus.log.last().map(|l| l.1) == Some(Kind::I) && halted.pc == cpu.pc;
            if !ok {
                cycles = u32::MAX;
            }
            bus.log.pop();
            bus.log.push((0, Kind::I, 0));
        }
    }

    let f = &c.fin;
    let mut state_ok = cpu.a == f.a
        && cpu.x == f.x
        && cpu.y == f.y
        && cpu.s == f.s
        && cpu.d == f.d
        && cpu.dbr == f.dbr
        && cpu.pbr == f.pbr
        && cpu.p == f.p
        && cpu.e == (f.e != 0)
        && (partial || cpu.pc == f.pc);
    let mut bad_mem = None;
    for &(a, v) in &f.ram {
        if bus.mem[a as usize] != v {
            state_ok = false;
            bad_mem = Some((a, bus.mem[a as usize], v));
            break;
        }
    }
    let count_ok = partial || cycles == want_cycles;
    let n = bus.log.len().min(c.cycles.len());
    let trace_ok = (partial || bus.log.len() == c.cycles.len())
        && bus.log[..n]
            .iter()
            .zip(&c.cycles)
            .all(|(&(a, k, v), (wa, wv, wf))| {
                let active = wf.as_bytes()[..3].iter().any(|&ch| ch != b'-');
                let wk = match (wf.as_bytes()[3], active) {
                    (b'w', _) => Kind::W,
                    (_, true) => Kind::R,
                    _ => Kind::I,
                };
                wa.is_none_or(|wa| a == wa) && k == wk && (k == Kind::I || Some(v) == *wv)
            });
    if verbose && !(state_ok && count_ok && trace_ok) {
        eprintln!(
            "--- FAIL {} (state {state_ok}, count {count_ok}, trace {trace_ok})",
            c.name
        );
        eprintln!(
            " init  a={:04x} x={:04x} y={:04x} s={:04x} d={:04x} dbr={:02x} pbr={:02x} pc={:04x} p={:02x} e={}",
            i.a, i.x, i.y, i.s, i.d, i.dbr, i.pbr, i.pc, i.p, i.e
        );
        eprintln!(
            " want  a={:04x} x={:04x} y={:04x} s={:04x} d={:04x} dbr={:02x} pbr={:02x} pc={:04x} p={:02x} e={}",
            f.a, f.x, f.y, f.s, f.d, f.dbr, f.pbr, f.pc, f.p, f.e
        );
        eprintln!(
            " got   a={:04x} x={:04x} y={:04x} s={:04x} d={:04x} dbr={:02x} pbr={:02x} pc={:04x} p={:02x} e={}",
            cpu.a, cpu.x, cpu.y, cpu.s, cpu.d, cpu.dbr, cpu.pbr, cpu.pc, cpu.p, cpu.e as u8
        );
        if let Some((a, got, want)) = bad_mem {
            eprintln!(" mem {a:06x}: got {got:02x} want {want:02x}");
        }
        for k in 0..bus.log.len().max(c.cycles.len()) {
            let w = c.cycles.get(k).map(|(a, v, f)| {
                let a = a.map_or("------".into(), |a| format!("{a:06x}"));
                format!(
                    "{a} {:>4} {f}",
                    v.map_or("--".into(), |v| format!("{v:02x}"))
                )
            });
            let g = bus
                .log
                .get(k)
                .map(|(a, k, v)| format!("{a:06x} {k:?} {v:02x}"));
            eprintln!(
                "  {:<28} | {}",
                w.unwrap_or_default(),
                g.unwrap_or_default()
            );
        }
    }
    (state_ok, count_ok, trace_ok)
}

fn run(sample: usize) {
    let dir = data_dir();
    if !dir.join("00.n.json").exists() {
        eprintln!("SingleStepTests data absent at {}; skipping", dir.display());
        return;
    }
    let only: Option<Vec<u8>> = std::env::var("SST_OPS").ok().map(|s| {
        s.split(',')
            .map(|h| u8::from_str_radix(h.trim(), 16).unwrap())
            .collect()
    });
    let verbose = std::env::var("SST_VERBOSE").is_ok();
    let mut bus = TestBus {
        mem: vec![0; 1 << 24],
        touched: Vec::new(),
        log: Vec::with_capacity(128),
    };
    let mut total = Tally::default();
    let mut failing = Vec::new();
    for op in 0..=255u8 {
        if only.as_ref().is_some_and(|o| !o.contains(&op)) {
            continue;
        }
        for mode in ["e", "n"] {
            let path = dir.join(format!("{op:02x}.{mode}.json"));
            let buf = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            let mut t = Tally::default();
            let mut shown = false;
            for obj in split_objects(&buf, sample) {
                let c: Case = serde_json::from_slice(obj).unwrap();
                let (s, n, tr) = run_case(&c, &mut bus, verbose && !shown);
                shown |= !(s && n && tr);
                t.run += 1;
                t.state_fail += !s as usize;
                t.count_fail += !n as usize;
                t.trace_fail += !tr as usize;
            }
            if t.state_fail + t.count_fail + t.trace_fail > 0 {
                failing.push(format!(
                    "{op:02x}.{mode}: state {1}/{0} count {2}/{0} trace {3}/{0} failing",
                    t.run, t.state_fail, t.count_fail, t.trace_fail
                ));
            }
            total.run += t.run;
            total.state_fail += t.state_fail;
            total.count_fail += t.count_fail;
            total.trace_fail += t.trace_fail;
        }
    }
    for f in &failing {
        eprintln!("{f}");
    }
    eprintln!(
        "SingleStepTests: {} run; state fail {}, cycle-count fail {}, bus-trace fail {}",
        total.run, total.state_fail, total.count_fail, total.trace_fail
    );
    assert!(
        failing.is_empty(),
        "{} opcode/mode files failing",
        failing.len()
    );
}

/// Fast default: a sample of each of the 512 files.
#[test]
fn singlestep_sampled() {
    let n = std::env::var("SST_SAMPLE")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(100);
    run(n);
}

/// Every vector (5.12M cases). `cargo test --release -- --ignored singlestep_full`
#[test]
#[ignore]
fn singlestep_full() {
    run(usize::MAX);
}
