//! T7b U10a: every code object the compiler makes, over the whole oracle
//! corpus, passes the verifier's host reference (src/tsverify.rs). A rule
//! the compiler's output breaks is a rule that's wrong, or a compiler
//! habit to write down (mailbox #51, #58).

use honeycrisp::threadsnake::Repl;
use honeycrisp::tsverify::{children, heap_codes, hidden_builtins, Code, Verifier, CF_DRIVER, K};
use std::collections::BTreeSet;
use std::collections::BTreeMap;
use std::path::Path;
use honeycrisp::cpu::Bus;

/// op_len and the hidden builtins, out of the ROM image.
fn rom_tables() -> (honeycrisp::tsverify::OpLen, Vec<bool>) {
    let img = honeycrisp::asm::assemble(honeycrisp::rom::SOURCE, 0xFC_0000, 0x4_0000, 0xFF).unwrap();
    let at = (img.symbols["op_len"] - 0xFC_0000) as usize;
    let mut t = [0u8; honeycrisp::tsverify::op::COUNT as usize];
    let n = t.len();
    t.copy_from_slice(&img.bytes[at..at + n]);
    let bn = (img.symbols["bi_names"] - 0xFC_0000) as usize;
    (t, hidden_builtins(&img.bytes[bn..bn + 2048]))
}

/// The code objects a run of `src` leaves in the heap, each verified:
/// the failures, as (reason, program).
/// Only the roots: a code object another one holds is checked as that one
/// makes it.
/// CO_STACK - CO_SPARE less the verifier's highest, over the corpus: how
/// many code objects each.
static OVER: std::sync::Mutex<BTreeMap<isize, usize>> = std::sync::Mutex::new(BTreeMap::new());

fn verify_run(r: &mut Repl, lens: honeycrisp::tsverify::OpLen, hidden: &[bool]) -> Vec<String> {
    let dp = honeycrisp::rom::TS_DP as u32;
    let hp_end = r.m.sys.read(dp + 0x40);
    let hp_ptr = (0..4).map(|i| (r.m.sys.read(dp + 0x3C + i) as u32) << (8 * i)).sum::<u32>();
    let nm = r.m.sys.read(dp + 0xAA) as u32 | (r.m.sys.read(dp + 0xAB) as u32) << 8;
    let mut rd = |a: u32| r.m.sys.read(a);
    let codes = heap_codes(&mut rd, hp_end, hp_ptr);
    let held: BTreeSet<u32> = codes.iter().flat_map(|&a| children(&mut rd, a)).collect();
    let mut out = Vec::new();
    for a in codes {
        if held.contains(&a) { continue; }
        let c = Code::read(&mut rd, a, nm);
        if c.flags() & CF_DRIVER != 0 { continue; }
        let mut v = Verifier::new(&mut rd, lens, nm, hidden.to_vec());
        let res = v.check(a);
        // (#69.1 hoped the compiler's count exact; it's an upper bound:
        // how far over, reported, never under, which the rule rejects)
        if res.is_ok() {
            for (&code, &high) in &v.highest {
                let stack = rd(code + 7) as usize;
                let over = stack as isize - honeycrisp::tsverify::CO_SPARE as isize - high as isize;
                *OVER.lock().unwrap().entry(over).or_default() += 1;
            }
        }
        if let Err(e) = res {
            out.push(format!("{} (code ${:06X} pc {})", e.why, e.code, e.pc));
            if std::env::var("TS_DISASM").is_ok_and(|w| e.why.contains(&w)) {
                let bad = Code::read(&mut rd, e.code, nm);
                eprintln!("{}\n{}", e.why, honeycrisp::tsverify::disasm(&bad, &lens));
                for k in &bad.consts {
                    if let honeycrisp::tsverify::Const::Code(p) = k {
                        let ch = Code::read(&mut rd, *p, nm);
                        eprintln!("child ${p:06X}:\n{}", honeycrisp::tsverify::disasm(&ch, &lens));
                    }
                }
            }
        }
    }
    out
}

#[test]
fn every_code_object_the_compiler_makes_passes_the_verifier() {
    corpus(false);
}

/// The same under torture (a collection at every allocation): what the
/// compiler leaves in a heap the collector has moved through.
#[test]
fn every_code_object_passes_the_verifier_under_torture() {
    corpus(true);
}

fn corpus(torture: bool) {
    OVER.lock().unwrap().clear();
    let (lens, hidden) = rom_tables();
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/threadsnake");
    let mut files: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "py"))
        .filter(|p| !torture || !std::fs::read_to_string(p).unwrap().contains("# torture: skip"))
        .collect();
    files.sort();
    let only = std::env::var("TS_ORACLE_ONLY").ok();
    files.retain(|f| only.as_deref().map_or(true, |o| f.to_string_lossy().contains(o)));
    // A fixed pool (TS_ORACLE_JOBS, default 4), as the oracle's (#11).
    let jobs = std::env::var("TS_ORACLE_JOBS").ok().and_then(|v| v.parse().ok()).filter(|&n: &usize| n > 0).unwrap_or(4);
    let next = std::sync::atomic::AtomicUsize::new(0);
    let slots: Vec<std::sync::Mutex<Option<(bool, Vec<String>)>>> = files.iter().map(|_| std::sync::Mutex::new(None)).collect();
    std::thread::scope(|s| {
        for _ in 0..jobs.min(files.len()) {
            s.spawn(|| loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(f) = files.get(i) else { break };
                let src = std::fs::read_to_string(f).unwrap();
                let mut r = Repl::boot().unwrap();
                if torture { r.torture(); }
                // (and the ROM's verifier on every compile: a reject is
                // SystemError: bad bytecode)
                r.verify_compiles();
                let res = if r.load_program(&src).is_err() { (false, vec![]) } else {
                    let out = r.exec("run()", if torture { 60_000 } else { 3000 }).map(|o| o.text).unwrap_or_default();
                    let mut v = verify_run(&mut r, lens, &hidden);
                    if out.contains("bad bytecode") {
                        v.push(format!("the ROM's verifier rejected a compile (code $000000 pc 0): {}", out.lines().last().unwrap_or("")));
                    }
                    (true, v)
                };
                *slots[i].lock().unwrap() = Some(res);
            });
        }
    });
    let mut why: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut n = 0;
    for (f, m) in files.iter().zip(slots) {
        let (ran, errs) = m.into_inner().unwrap().unwrap();
        n += ran as usize;
        for e in errs {
            let key = e.split(" (code").next().unwrap().to_string();
            let key: String = key.chars().map(|c| if c.is_ascii_digit() { '#' } else { c }).collect();
            why.entry(key).or_default().push(format!("{}: {e}", f.file_name().unwrap().to_string_lossy()));
        }
    }
    let mut report = String::new();
    for (k, v) in &why {
        report.push_str(&format!("{} x {k}\n    e.g. {}\n", v.len(), v[0]));
    }
    eprintln!("{n} programs (torture {torture}); the compiler's count over the verifier's, by code objects: {:?}", OVER.lock().unwrap());
    // (a program that didn't load would pass vacuously: #69.6)
    assert_eq!(n, files.len(), "every program loaded and ran");
    assert!(why.is_empty(), "{n} programs (torture {torture}); rejects by reason:\n{report}");
}

/// U10a's differential (#58 (3)): the ROM's verifier (verify.s) and the
/// host's give the same verdict on every module-kind code object the
/// corpus leaves, and on each of them with bytes changed at random (a
/// fixed seed): the header, the tables, the bytecode, its children.
#[test]
fn the_rom_verifier_agrees_with_the_host_on_the_corpus_and_its_mutants() {
    let (lens, hidden) = rom_tables();
    let img = honeycrisp::asm::assemble(honeycrisp::rom::SOURCE, 0xFC_0000, 0x4_0000, 0xFF).unwrap();
    let entry = img.symbols["tv_module_l"];
    let why_at = 0x04_0000 + img.symbols["tv_why"];
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/threadsnake");
    let mut files: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "py")).collect();
    files.sort();
    let only = std::env::var("TS_ORACLE_ONLY").ok();
    files.retain(|f| only.as_deref().map_or(true, |o| f.to_string_lossy().contains(o)));
    let mutants: usize = std::env::var("TS_MUTANTS").ok().and_then(|v| v.parse().ok()).unwrap_or(12);
    let jobs = std::env::var("TS_ORACLE_JOBS").ok().and_then(|v| v.parse().ok()).filter(|&n: &usize| n > 0).unwrap_or(4);
    let next = std::sync::atomic::AtomicUsize::new(0);
    let out: std::sync::Mutex<(usize, usize, usize, Vec<String>)> = std::sync::Mutex::new((0, 0, 0, Vec::new()));
    std::thread::scope(|s| {
        for _ in 0..jobs.min(files.len()) {
            s.spawn(|| loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(f) = files.get(i) else { break };
                let src = std::fs::read_to_string(f).unwrap();
                let mut r = Repl::boot().unwrap();
                if r.load_program(&src).is_err() { continue; }
                let _ = r.exec("run()", 3000);
                let name = f.file_name().unwrap().to_string_lossy().to_string();
                let (checked, mutated, rejected, bad) = differential(&mut r, lens, &hidden, entry, why_at, &name, mutants, i as u64);
                let mut o = out.lock().unwrap();
                o.0 += checked;
                o.1 += mutated;
                o.2 += rejected;
                o.3.extend(bad);
            });
        }
    });
    let (checked, mutated, rejected, bad) = out.into_inner().unwrap();
    eprintln!("{checked} code objects, {mutated} mutants ({rejected} rejected by both)");
    assert!(bad.is_empty(), "{} disagreements:\n{}", bad.len(), bad.iter().take(40).cloned().collect::<Vec<_>>().join("\n"));
}

/// The ROM's verdict on the module at `at` (fresh: 0): passes?, its rule.
fn rom_verdict(r: &mut Repl, entry: u32, why_at: u32, at: u32) -> (bool, u16) {
    let dp = honeycrisp::rom::TS_DP as u32;
    for (i, b) in at.to_le_bytes().iter().enumerate() { r.m.sys.write(dp + 0x30 + i as u32, *b); }
    // (a hang is a disagreement: rule $FFFF)
    match r.call(entry, 0, 50_000_000) {
        Ok(c) => (c.p & 1 == 0, r.m.sys.read(why_at) as u16 | (r.m.sys.read(why_at + 1) as u16) << 8),
        Err(_) => (true, 0xFFFF),
    }
}

fn differential(r: &mut Repl, lens: honeycrisp::tsverify::OpLen, hidden: &[bool], entry: u32, why_at: u32, name: &str, mutants: usize, seed: u64) -> (usize, usize, usize, Vec<String>) {
    let dp = honeycrisp::rom::TS_DP as u32;
    let hp_end = r.m.sys.read(dp + 0x40);
    let hp_ptr = (0..4).map(|i| (r.m.sys.read(dp + 0x3C + i) as u32) << (8 * i)).sum::<u32>();
    let nm = r.m.sys.read(dp + 0xAA) as u32 | (r.m.sys.read(dp + 0xAB) as u32) << 8;
    let (roots, trees) = {
        let mut rd = |a: u32| r.m.sys.read(a);
        let codes = heap_codes(&mut rd, hp_end, hp_ptr);
        let held: BTreeSet<u32> = codes.iter().flat_map(|&a| children(&mut rd, a)).collect();
        let roots: Vec<u32> = codes.into_iter().filter(|a| !held.contains(a)).filter(|&a| {
            let c = Code::read(&mut rd, a, nm);
            c.flags() & CF_DRIVER == 0 && c.nargs() == 0 && c.kwonly() == 0 && c.nfree() == 0 && c.flags() & 7 == 0
        }).collect();
        // (each root's tree: it and every code object under it)
        let trees: Vec<Vec<u32>> = roots.iter().map(|&a| {
            let mut t = vec![a];
            let mut k = 0;
            while k < t.len() { let c = children(&mut rd, t[k]); t.extend(c); k += 1; }
            t
        }).collect();
        (roots, trees)
    };
    let host = |r: &mut Repl, at: u32| {
        let mut rd = |a: u32| r.m.sys.read(a);
        let mut v = Verifier::new(&mut rd, lens, nm, hidden.to_vec());
        v.module(at)
    };
    let mut bad = Vec::new();
    let (mut mutated, mut rejected) = (0, 0);
    let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut rnd = move || { x ^= x << 13; x ^= x >> 7; x ^= x << 17; x };
    for (root, tree) in roots.iter().zip(&trees) {
        let h = host(r, *root);
        let (rom, why) = rom_verdict(r, entry, why_at, *root);
        if h.is_ok() != rom {
            bad.push(format!("{name}: ${root:06X} as compiled: host {h:?}, ROM {rom} (rule {why})"));
            continue;
        }
        for _ in 0..mutants {
            let obj = tree[(rnd() as usize) % tree.len()];
            let size = r.m.sys.read(obj + 2) as u32 | (r.m.sys.read(obj + 3) as u32) << 8;
            if size <= 4 { continue; }
            let off = 4 + (rnd() as u32) % (size - 4);
            let old = r.m.sys.read(obj + off);
            let new = match rnd() % 4 { 0 => old ^ (1 << (rnd() % 8)), 1 => old.wrapping_add(1), 2 => old.wrapping_sub(1), _ => rnd() as u8 };
            if new == old { continue; }
            r.m.sys.write(obj + off, new);
            let h = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| host(r, *root)));
            let (rom, why) = rom_verdict(r, entry, why_at, *root);
            r.m.sys.write(obj + off, old);
            let Ok(h) = h else { bad.push(format!("{name}: host panicked at ${obj:06X}+{off} = {new:#04x}")); continue };
            mutated += 1;
            if h.is_err() && !rom { rejected += 1; }
            if h.is_ok() != rom || why == 0xFFFF {
                bad.push(format!("{name}: ${obj:06X}+{off} {old:#04x}->{new:#04x}: host {h:?}, ROM {} (rule {why})", if rom { "passes" } else { "rejects" }));
            }
        }
    }
    (roots.len(), mutated, rejected, bad)
}

/// #42.2 / #44 (lead), #68: at every dispatch of the running VM (vm_next),
/// the live depth (vm_sp from the frame's stack base) and each cell's
/// type match the host reference's state at that pc. That checks the
/// verifier's model against the VM in the direction "<= CO_STACK" can't
/// see (an undercount). Opcode coverage is reported from the same run.
#[test]
fn the_verifiers_states_match_the_running_vm() {
    live(false);
}

#[test]
fn the_verifiers_states_match_the_running_vm_under_torture() {
    live(true);
}

/// Does the live cell `c` fit the kind `k`?
fn fits<M: honeycrisp::tsverify::Mem>(k: &K, c: u32, m: &mut M) -> bool {
    let ty = if c & 3 == 0 && c >> 16 >= 7 { Some(m.rd(c)) } else { None };
    let inst = matches!(ty, Some(TY_INST));
    match k {
        K::List => ty == Some(TY_LIST),
        K::Set => ty == Some(TY_SET),
        K::Dict => ty == Some(TY_DICT),
        K::Str => ty == Some(TY_STR),
        K::KwNames(n) => ty == Some(TY_TUPLE) && m.rd16(c + 4) == *n,
        K::Tuple(Some(n)) | K::KwDef(n) => ty == Some(TY_TUPLE) && m.rd16(c + 4) == *n,
        K::Tuple(None) => ty == Some(TY_TUPLE),
        K::Iter => matches!(ty, Some(TY_ITER | TY_GEN)) || inst,
        K::Exc => matches!(ty, Some(TY_EXC)) || inst,
        K::Prev | K::RecPrev => c == 4 || matches!(ty, Some(TY_EXC)) || inst,
        K::RecW(w) => (w.plain && (c == 8 || c == 12)) || (c & 1 == 1 && w.stubs.contains(&((c >> 1) as u16))),
        K::Zero => c == 0,
        K::Fn(_) => ty == Some(TY_FUNC),
        K::Meth0 | K::Meth | K::RecX | K::Val => true,
    }
}
const TY_STR: u8 = 1;
const TY_FUNC: u8 = 3;
const TY_ITER: u8 = 6;
const TY_LIST: u8 = 7;
const TY_TUPLE: u8 = 9;
const TY_DICT: u8 = 11;
const TY_SET: u8 = 12;
const TY_GEN: u8 = 18;
const TY_EXC: u8 = 19;
const TY_INST: u8 = 21;

/// A code object's bytes up to its global sites, but its GC mark: what
/// stays the same while it lives (a freed one's address is reused).
fn fingerprint(m: &mut Machine, a: u32) -> u64 {
    let gsl = r16(m, a + 28) as u32;
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for i in (0..gsl.min(0x8000)).filter(|&i| i != 1) {
        h = (h ^ m.sys.read(a + i) as u64).wrapping_mul(0x100_0000_01b3);
    }
    h
}
fn r16(m: &mut Machine, a: u32) -> u16 { m.sys.read(a) as u16 | (m.sys.read(a + 1) as u16) << 8 }
fn r32(m: &mut Machine, a: u32) -> u32 { r16(m, a) as u32 | (r16(m, a + 2) as u32) << 16 }
use honeycrisp::machine::Machine;

/// An instruction dispatched and not yet followed by another in its frame:
/// the highest vm_sp seen in its frame meanwhile.
#[derive(Clone, Copy)]
struct Pending { co: u32, op: u8, before: usize, base: u32, max_sp: u32 }

fn live(torture: bool) {
    let (lens, hidden) = rom_tables();
    let img = honeycrisp::asm::assemble(honeycrisp::rom::SOURCE, 0xFC_0000, 0x4_0000, 0xFF).unwrap();
    let vm_next = img.symbols["vm_next"];
    let gc_count = img.symbols["gc_count"];
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/threadsnake");
    let mut files: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "py"))
        .filter(|p| !torture || !std::fs::read_to_string(p).unwrap().contains("# torture: skip"))
        .collect();
    files.sort();
    let only = std::env::var("TS_ORACLE_ONLY").ok();
    files.retain(|f| only.as_deref().map_or(true, |o| f.to_string_lossy().contains(o)));
    let jobs = std::env::var("TS_ORACLE_JOBS").ok().and_then(|v| v.parse().ok()).filter(|&n: &usize| n > 0).unwrap_or(4);
    let next = std::sync::atomic::AtomicUsize::new(0);
    #[derive(Default)]
    struct Total { bad: Vec<String>, n: u64, ops: BTreeSet<u8>, reached: usize, seen: usize, peaks: BTreeMap<u8, usize>, spare: BTreeMap<u8, i64>, reruns: u64, programs: usize }
    let total: std::sync::Mutex<Total> = std::sync::Mutex::new(Total::default());
    std::thread::scope(|s| {
        for _ in 0..jobs.min(files.len()) {
            s.spawn(|| loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(f) = files.get(i) else { break };
                let name = f.file_name().unwrap().to_string_lossy().to_string();
                let src = std::fs::read_to_string(f).unwrap();
                let mut r = Repl::boot().unwrap();
                if torture { r.torture(); }
                if r.load_program(&src).is_err() { continue; }
                // per code object: its fingerprint, the GC count it was
                // checked at, its states (None: the verifier didn't reach it)
                let mut known: BTreeMap<u32, (u64, u32, Option<BTreeMap<usize, Vec<K>>>)> = BTreeMap::new();
                let mut bad: BTreeSet<String> = BTreeSet::new();
                let mut seen_pcs: BTreeSet<(u32, usize)> = BTreeSet::new();
                let mut ops: BTreeSet<u8> = BTreeSet::new();
                let mut peaks: BTreeMap<u8, usize> = BTreeMap::new();
                // (per op, how far past its modelled highest it went: into
                // CO_SPARE, when above 0)
                let mut spare: BTreeMap<u8, i64> = BTreeMap::new();
                let mut reruns = 0u64;
                let mut n: u64 = 0;
                let dp = 0x0800u32;
                let mut cur: Option<(u32, Pending)> = None;
                let mut stash: BTreeMap<u32, Pending> = BTreeMap::new();
                {
                    let mut hook = |m: &mut Machine| {
                        let pc = (m.cpu.pbr as u32) << 16 | m.cpu.pc as u32;
                        if pc != vm_next {
                            // (the highest vm_sp in the dispatching frame)
                            if let Some((fp, p)) = cur.as_mut() {
                                if r16(m, dp + 0x0C) == *fp as u16 {
                                    let sp = r16(m, dp + 0x08) as u32 | (*fp & 0xFF_0000);
                                    if sp > p.max_sp { p.max_sp = sp; }
                                }
                            }
                            return;
                        }
                        let co = r32(m, dp + 0x10) & 0xFF_FFFF;
                        if co == 0 { return; }
                        let ip = r32(m, dp + 0x04) & 0xFF_FFFF;
                        let bc = r32(m, dp + 0x14) & 0xFF_FFFF;
                        let sp = r32(m, dp + 0x08) & 0xFF_FFFF;
                        let fp = r32(m, dp + 0x0C) & 0xFF_FFFF;
                        let nslots = m.sys.read(co + 6) as u32 + m.sys.read(co + 19) as u32;
                        let base = fp + 20 + 4 * nslots;
                        let depth = (sp as i64 - base as i64) / 4;
                        // the instruction before this one in this frame: no
                        // higher than its peak allows, CO_SPARE past it
                        if let Some((cfp, p)) = cur.take() { stash.insert(cfp, p); }
                        if let Some(p) = stash.remove(&fp) {
                            if p.co == co {
                                let seen = ((p.max_sp as i64 - p.base as i64) / 4).max(depth);
                                let modelled = (p.before + honeycrisp::tsverify::peak(p.op)).max(depth.max(0) as usize);
                                let allowed = modelled + honeycrisp::tsverify::CO_SPARE;
                                if seen > modelled as i64 {
                                    let e = spare.entry(p.op).or_default();
                                    *e = (*e).max(seen - modelled as i64);
                                }
                                if seen > allowed as i64 {
                                    bad.insert(format!("code ${co:06X} op {}: the stack reached {seen} inside it, {allowed} allowed (from {})", p.op, p.before));
                                }
                                if honeycrisp::tsverify::peak(p.op) > 0 {
                                    let e = peaks.entry(p.op).or_default();
                                    *e = (*e).max((seen - p.before as i64).max(0) as usize);
                                }
                            }
                        }
                        let gcn = r32(m, gc_count);
                        n += 1;
                        if m.sys.read(co + 17) & CF_DRIVER != 0 { return; }
                        // (its states: verified now, or again if a collection
                        // may have reused its address)
                        let stale = match known.get(&co) { None => true, Some(&(_, g, _)) => g != gcn };
                        if stale {
                            let fp_now = fingerprint(m, co);
                            if known.get(&co).is_some_and(|&(h, _, _)| h == fp_now) {
                                known.get_mut(&co).unwrap().1 = gcn;
                            } else {
                                let nm = r16(m, dp + 0xAA) as u32;
                                let hp_end = m.sys.read(dp + 0x40);
                                let hp_ptr = r32(m, dp + 0x3C);
                                let mut rdm = |a: u32| m.sys.read(a);
                                let codes = heap_codes(&mut rdm, hp_end, hp_ptr);
                                let held: BTreeSet<u32> = codes.iter().flat_map(|&a| children(&mut rdm, a)).collect();
                                let mut all: BTreeMap<u32, BTreeMap<usize, Vec<K>>> = BTreeMap::new();
                                for a in codes.iter().filter(|a| !held.contains(a)) {
                                    let mut v = Verifier::new(&mut rdm, lens, nm, hidden.clone());
                                    if v.check(*a).is_ok() {
                                        all.extend(v.states);
                                    }
                                }
                                if !all.contains_key(&co) {
                                    let mut v = Verifier::new(&mut rdm, lens, nm, hidden.clone());
                                    if v.check(co).is_ok() { all.extend(v.states); }
                                }
                                let st = all.remove(&co);
                                known.insert(co, (fp_now, gcn, st));
                            }
                        }
                        let Some((_, _, Some(states))) = known.get(&co) else {
                            bad.insert(format!("code ${co:06X}: no verified states"));
                            return;
                        };
                        let pc = (ip - bc) as usize;
                        let op = m.sys.read(ip);
                        ops.insert(op);
                        seen_pcs.insert((co, pc));
                        cur = Some((fp, Pending { co, op, before: depth.max(0) as usize, base, max_sp: sp }));
                        let Some(want) = states.get(&pc) else {
                            bad.insert(format!("code ${co:06X} pc {pc} (op {op}): the verifier never reached it"));
                            return;
                        };
                        if sp < base || (sp - base) % 4 != 0 || depth as usize != want.len() {
                            bad.insert(format!("code ${co:06X} pc {pc} (op {op}): depth {depth} live, {} verified {:?}", want.len(), want));
                            return;
                        }
                        let mut rdm = |a: u32| m.sys.read(a);
                        let cell = |rdm: &mut dyn FnMut(u32) -> u8, j: usize| (0..4).map(|i| (rdm(base + 4 * j as u32 + i) as u32) << (8 * i)).sum::<u32>();
                        // CALL_EX run again (#46.2: a builtin it called was
                        // redirected to the prelude): its list and dict are
                        // the tuples it made of them, the VM's own
                        let mut rerun = false;
                        if op == 49 {
                            let cx = rdm(ip + 1);
                            let li = want.len() - 1 - (cx & 1) as usize;
                            let c = cell(&mut rdm, li);
                            rerun = c & 3 == 0 && c >> 16 >= 7 && rdm(c) == TY_TUPLE;
                            if rerun { reruns += 1; }
                        }
                        for (j, k) in want.iter().enumerate() {
                            let c = cell(&mut rdm, j);
                            let ok = if rerun && matches!(k, K::List | K::Dict) {
                                c & 3 == 0 && c >> 16 >= 7 && rdm(c) == TY_TUPLE
                            } else {
                                fits(k, c, &mut rdm)
                            };
                            if !ok {
                                bad.insert(format!("code ${co:06X} pc {pc} (op {op}): cell {j} is {c:#010x} (type {}), verified {k:?}", if c & 3 == 0 && c >> 16 >= 7 { rdm(c) as i32 } else { -1 }));
                            }
                        }
                    };
                    let _ = r.exec_hook("run()", if torture { 60_000 } else { 3000 }, honeycrisp::threadsnake::EVERY, &mut hook);
                }
                let reached: usize = known.iter().filter_map(|(a, (_, _, s))| s.as_ref().map(|s| (a, s.len()))).filter(|(a, _)| seen_pcs.iter().any(|(c, _)| c == *a)).map(|(_, l)| l).sum();
                let mut t = total.lock().unwrap();
                t.bad.extend(bad.into_iter().map(|b| format!("{name}: {b}")));
                t.n += n;
                t.ops.extend(ops);
                t.reached += reached;
                t.seen += seen_pcs.len();
                for (o, h) in peaks { let e = t.peaks.entry(o).or_default(); *e = (*e).max(h); }
                for (o, h) in spare { let e = t.spare.entry(o).or_default(); *e = (*e).max(h); }
                t.reruns += reruns;
                t.programs += 1;
            });
        }
    });
    let t = total.into_inner().unwrap();
    let missing: Vec<u8> = (0..honeycrisp::tsverify::op::COUNT).filter(|o| !t.ops.contains(o)).collect();
    eprintln!("{} programs, {} dispatches compared (torture {torture}); {} of 81 opcodes dispatched (never: {missing:?}); {} of {} verified pcs in the codes that ran; peaks reached {:?}; ops into CO_SPARE (op: cells) {:?}; CALL_EX run again {}x",
        t.programs, t.n, t.ops.len(), t.seen, t.reached, t.peaks, t.spare, t.reruns);
    assert_eq!(t.programs, files.len(), "every program loaded");
    for o in [74u8, 75] {
        assert_eq!(t.peaks.get(&o).copied(), Some(honeycrisp::tsverify::peak(o)), "op {o}'s peak, as the VM reaches it (#72)");
    }
    assert!(t.bad.is_empty(), "{} mismatches:\n{}", t.bad.len(), t.bad.iter().take(60).cloned().collect::<Vec<_>>().join("\n"));
}
