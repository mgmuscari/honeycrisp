//! The built-in boot ROM. A schematic carries no ROM contents, so this is
//! Palimpsest, a homebrew firmware written for this emulator
//! (`rom/palimpsest.s`) with Threadsnake, its language (`rom/threadsnake/`),
//! assembled at startup by `crate::asm`.

use crate::asm::assemble;

/// The assembler has no `.include`, so the ROM is these files, concatenated
/// in this order. Order matters: direct-page symbols (`defs.s`) must be
/// defined before their first use, or the assembler sizes them absolute.
macro_rules! rom_files {
    ($($f:literal),* $(,)?) => {
        pub const SOURCE: &str = concat!($(include_str!(concat!("../rom/", $f))),*);
        const FILES: &[(&str, &str)] = &[$(($f, include_str!(concat!("../rom/", $f)))),*];
    };
}

rom_files!(
    "palimpsest.s",
    "threadsnake/defs.s",
    "threadsnake/bridge.s",
    "threadsnake/repl.s",
    "threadsnake/objects.s",
    "threadsnake/gc.s",
    "threadsnake/vm.s",
    "threadsnake/calls.s",
    "threadsnake/gens.s",
    "threadsnake/builtins.s",
    "threadsnake/containers.s",
    "threadsnake/slices.s",
    "threadsnake/hash.s",
    "threadsnake/methods.s",
    "threadsnake/dicts.s",
    "threadsnake/sets.s",
    "threadsnake/iters.s",
    "threadsnake/unwind.s",
    "threadsnake/modules.s",
    "threadsnake/seam.s",
    // bank $FC
    "threadsnake/strings.s",
    "threadsnake/pythia.s",
    "threadsnake/iters_fc.s",
    "threadsnake/exc.s",
    "threadsnake/pause.s",
    "threadsnake/classes.s",
    "threadsnake/dunders.s",
    "threadsnake/format.s",
    "threadsnake/messages_fc.s",
    "threadsnake/seam_fd.s",
    // bank $FD
    "threadsnake/lexer.s",
    "threadsnake/compiler.s",
    "threadsnake/comprehensions.s",
    "threadsnake/closures.s",
    "threadsnake/trys.s",
    "threadsnake/fstrings.s",
    "threadsnake/prelude.s",
    "threadsnake/helptext.s",
    "threadsnake/bytearray.s",
    "threadsnake/show3200.s",
    "threadsnake/text.s",
    "threadsnake/events.s",
    // bank $FF, below Palimpsest
    "threadsnake/prodos.s",
    "threadsnake/iigs.s",
    "threadsnake/blit.s",
    "threadsnake/sprite.s",
    "threadsnake/sony.s",
    "threadsnake/pdwrite.s",
    "threadsnake/numfmt.s",
    "threadsnake/verify.s",
    "threadsnake/cache.s",
    // what waits on the keyboard (input(), iigs.wait, iigs.key): bank $FF,
    // above Palimpsest's firmware
    "threadsnake/input.s",
    // bank $FF from $E000, below the bridge, seen from bank 0 too
    "threadsnake/track.s",
    "threadsnake/track_emu.s",
    // the modem port's natives, below the bridge too
    "threadsnake/serial.s",
    // the writer's bitmap layer, below the bridge too (hd-writer)
    "threadsnake/pdbitmap.s",
);

/// `SOURCE` line number (1-based) -> "file:line".
fn source_line(mut line: usize) -> String {
    for (name, text) in FILES {
        let n = text.lines().count();
        if line <= n {
            return format!("{name}:{line}");
        }
        line -= n;
    }
    format!("line {line}")
}

/// Software type-ahead queue, the driver-owned input path for agent
/// KEY_INJECT (the analog of a GS/OS driver's PostEvent). KEYIN drains it
/// before polling the keyboard; it never touches $C000/$C010. A 16-byte
/// ring at `KEYQ_BUF` in bank 0; consumer owns `KEYQ_HEAD`, producer
/// `KEYQ_TAIL`; empty when equal.
pub const KEYQ_HEAD: u16 = 0x03B0;
pub const KEYQ_TAIL: u16 = 0x03B1;
pub const KEYQ_BUF: u16 = 0x03B2;
pub const KEYQ_LEN: u16 = 16;

/// Threadsnake (`rom/threadsnake/*.s`): its direct page in bank 0, the
/// flag byte there whose `TS_SERIAL` bit copies output to SCC channel B,
/// and the program buffer `run()` compiles (zero-terminated source).
pub const TS_DP: u16 = 0x0800;
pub const TS_FLAGS: u16 = TS_DP;
pub const TS_SERIAL: u8 = 0x01;
/// Collect at every allocation and poison freed memory (tests GC roots).
pub const TS_TORTURE: u8 = 0x08;
pub const TS_PROGRAM: u32 = 0x02_0000;
pub const TS_PROGRAM_LEN: usize = 0x1_0000;

/// Palimpsest is a 256 KB ROM, banks $FC-$FF, as ROM 03's (mailbox #22):
/// Threadsnake's code fills $FD-$FE.
pub const ROM_BASE: u32 = 0xFC_0000;
pub const ROM_SIZE: usize = 0x4_0000;

/// Assemble Palimpsest into its 256 KB image.
pub fn image() -> Result<Vec<u8>, String> {
    assemble(SOURCE, ROM_BASE, ROM_SIZE, 0xFF)
        .map(|img| {
            let mut b = img.bytes;
            // T7b U10b: the build ID, a CRC-32 over the image with its slot 0
            // (cache.s ts_build): a cache from another build never loads
            let at = (img.symbols["ts_build"] - ROM_BASE) as usize;
            let id = crate::tscache::crc32(&b);
            b[at..at + 4].copy_from_slice(&id.to_le_bytes());
            b
        })
        .map_err(|errs| {
            errs.iter().map(|e| format!("{}: {}", source_line(e.line), e.msg)).collect::<Vec<_>>().join("\n")
        })
}

/// The build ID image() writes (T7b U10b).
pub fn build_id() -> u32 {
    let b = image().unwrap();
    let img = assemble(SOURCE, ROM_BASE, ROM_SIZE, 0xFF).unwrap();
    let at = (img.symbols["ts_build"] - ROM_BASE) as usize;
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

/// The 128 KB build, banks $FE-$FF, for ROM 01 boards: Palimpsest without
/// Threadsnake (boot and Y say it needs a 256K ROM). Mailbox #35.
pub const SOURCE_128K: &str = concat!(include_str!("../rom/palimpsest.s"), include_str!("../rom/palimpsest_128k.s"));

/// Assemble the 128 KB build.
pub fn image_128k() -> Result<Vec<u8>, String> {
    assemble(SOURCE_128K, 0xFE_0000, 0x2_0000, 0xFF)
        .map(|img| img.bytes)
        .map_err(|errs| errs.iter().map(|e| e.to_string()).collect::<Vec<_>>().join("\n"))
}

/// An agent EXEC's clock (vm.s vm_poll; mailbox #61): `PY_INEXEC` is
/// nonzero while the agent's code runs, `PY_TICKS` counts its frames,
/// and at `PY_LIMIT` its TimeoutError is raised (a second later, a hard
/// stop). Pythia's `run` ends a program early by setting the count to
/// one short of the limit (System's stop tap): the ROM's own timeout,
/// sooner, so the EXEC still answers.
pub const PY_INEXEC: u32 = 0x03_3114;
pub const PY_TICKS: u32 = 0x03_3124;
pub const PY_LIMIT: u16 = 1800;
/// Nonzero while input() reads its line (input.s, rh_noh), in bank 0.
pub const RH_NOH: u16 = 0x6A0C;

#[cfg(test)]
mod tests {
    #[test]
    fn the_exec_clocks_addresses_are_the_roms() {
        let img = assemble(SOURCE, ROM_BASE, ROM_SIZE, 0xFF).unwrap();
        assert_eq!((PY_INEXEC, PY_TICKS, PY_LIMIT as u32), (img.symbols["py_inexec"], img.symbols["py_ticks"], img.symbols["PY_LIMIT"]));
        assert_eq!(RH_NOH as u32, img.symbols["rh_noh"]);
    }

    use super::*;
    use crate::iwm::GCR62;
    use crate::machine::Machine;

    fn boot() -> Machine {
        Machine::new(image().unwrap(), 18)
    }

    /// Boot to Threadsnake's `>>>`, then go to the monitor with monitor().
    fn boot_monitor() -> Machine {
        let mut m = boot();
        run(&mut m, 120);
        type_line(&mut m, "monitor()");
        m
    }

    /// The screen's lines (trailing blanks trimmed) printed after the REPL
    /// line `>>> typed`, up to the next prompt.
    fn reply(m: &Machine, typed: &str) -> Vec<String> {
        let lines: Vec<String> = screen(m).iter().map(|l| l.trim_end().to_string()).collect();
        let prompt = format!(">>> {typed}");
        let i = lines.iter().rposition(|l| *l == prompt).unwrap_or_else(|| panic!("no {prompt:?} in {lines:#?}"));
        lines[i + 1..].iter().take_while(|l| !l.starts_with(">>>")).cloned().collect()
    }

    /// The reply to `>>> typed` as one string, wrapped rows joined.
    fn reply_text(m: &Machine, typed: &str) -> String {
        let rows = screen(m);
        let prompt = format!(">>> {typed}");
        let i = rows.iter().rposition(|l| l.trim_end() == prompt).unwrap_or_else(|| panic!("no {prompt:?} in {rows:#?}"));
        rows[i + 1..].iter().take_while(|l| !l.starts_with(">>>")).cloned().collect::<String>().trim_end().to_string()
    }

    /// The 40-column text screen as 24 lines of ASCII.
    pub fn screen(m: &Machine) -> Vec<String> {
        (0..24)
            .map(|r| {
                let base = crate::video::text_addr(false, r);
                m.sys.mem.slow[base..base + 40].iter().map(|&b| (b & 0x7F) as char).map(|c| {
                    if (c as u8) < 0x20 { ((c as u8) + 0x40) as char } else { c }
                }).collect()
            })
            .collect()
    }

    fn type_line(m: &mut Machine, s: &str) {
        for c in s.bytes().chain([b'\r']) {
            while m.sys.adb.kbd & 0x80 != 0 { m.run_frame(); }
            m.sys.adb.key_down(c);
            m.sys.adb.key_up();
            m.run_frame();
        }
        for _ in 0..10 { m.run_frame(); }
    }

    fn run(m: &mut Machine, frames: usize) {
        for _ in 0..frames { m.run_frame(); }
    }

    fn shows(m: &Machine, needle: &str) -> bool {
        screen(m).iter().any(|l| l.contains(needle))
    }

    /// Offset in the image of bank $FF's byte `a` (the image starts at $FC).
    const FF: usize = 0x3_0000;

    #[test]
    fn assembles_with_vectors_in_place() {
        let rom = image().unwrap();
        assert_eq!(rom.len(), 0x4_0000, "256 KB, banks $FC-$FF (mailbox #22, #31)");
        let reset = u16::from_le_bytes([rom[FF + 0xFFFC], rom[FF + 0xFFFD]]);
        assert_eq!(reset, 0xD000);
        assert_eq!(rom[FF + 0xC601], 0x20, "Disk II signature byte");
        assert_eq!(rom[FF + 0xFDED], 0x4C, "COUT entry is a JMP");
    }

    /// The fill's free runs in `bank` (64 KB of image): every run of `min`
    /// or more $FF bytes, as (offset, length). Data that happens to be $FF
    /// counts as free, so a trailer is an upper bound on free space.
    /// Runs of at least `min` bytes the assembler didn't emit: (start, length).
    fn free_runs_of(emitted: &[bool], min: usize) -> Vec<(usize, usize)> {
        let mut runs = Vec::new();
        let mut start = None;
        for (i, &e) in emitted.iter().chain([&true]).enumerate() {
            match (e, start) {
                (false, None) => start = Some(i),
                (true, Some(s)) => {
                    if i - s >= min { runs.push((s, i - s)); }
                    start = None;
                }
                _ => {}
            }
        }
        runs
    }

    fn free_runs(bank: &[u8], min: usize) -> Vec<(usize, usize)> {
        let mut runs = Vec::new();
        let mut start = None;
        for (i, &b) in bank.iter().chain([&0u8]).enumerate() {
            match (b == 0xFF, start) {
                (true, None) => start = Some(i),
                (false, Some(s)) => {
                    if i - s >= min { runs.push((s, i - s)); }
                    start = None;
                }
                _ => {}
            }
        }
        runs
    }

    #[test]
    fn free_runs_finds_long_fill_only() {
        let mut b = vec![0xFFu8; 300];
        b[0] = 1;
        b[100] = 2;
        b[120] = 3;
        assert_eq!(free_runs(&b, 64), vec![(1, 99), (121, 179)]);
        assert_eq!(free_runs(&[0xFF; 63], 64), vec![]);
        assert_eq!(free_runs(&[0xFF; 64], 64), vec![(0, 64)]);
    }

    /// The agent's helpers: dir() of a builtin value tries, by hasattr,
    /// every method and attribute name mt_names (objects.s) has (prodos.s
    /// gl_intro's list): the list is mt_names', less the keyword arguments'
    /// names, so a method added there is one dir() can show.
    #[test]
    fn dirs_list_of_tries_is_every_method_and_attribute_name() {
        let objs = include_str!("../rom/threadsnake/objects.s");
        let mut lines = objs.lines().skip_while(|l| !l.starts_with("mt_names:"));
        let first = lines.next().expect("mt_names");
        let kw = ["sep", "end", "key", "default", "maxsplit", "flush", "strict", "base", "mode", "frames", "wave", "vol", "v", "loop", "mask", "fg", "bg", "font", "xor"];
        let want: std::collections::BTreeSet<String> = std::iter::once(first).chain(lines.take_while(|l| l.starts_with(char::is_whitespace)))
            .map(|l| l.split(';').next().unwrap())
            .flat_map(|l| l.split('"').skip(1).step_by(2).map(str::to_string).collect::<Vec<_>>())
            .map(|n| if n == "<format>" { "format".to_string() } else { n })
            .filter(|n| !kw.contains(&n.as_str())).collect();
        assert!(want.contains("append") && want.contains("throw") && want.len() > 70, "{want:?}");
        let pd = include_str!("../rom/threadsnake/prodos.s");
        let line = pd.lines().find(|l| l.contains("'.split() if hasattr(o, k)")).expect("gl_intro's list");
        let list = line.split("for k in '").nth(1).and_then(|r| r.split('\'').next()).expect("the list");
        let got: std::collections::BTreeSet<String> = list.split(' ').map(str::to_string).collect();
        assert_eq!(got, want);
    }

    /// The layout lint (modem U7's bug, the verifier's gate on d7ca327):
    /// no bank's bytes run into the next, and no two sections overlap;
    /// the assembler says so (src/asm.rs), so the shipped ROM can't be
    /// laid out that way. d7ca327's fault, rebuilt (a help line more than
    /// $FD has room for), is refused with bank $FD named.
    #[test]
    fn lint_rom_banks_neither_overlap_nor_cross() {
        let img = assemble(SOURCE, ROM_BASE, ROM_SIZE, 0xFF).unwrap();
        assert_eq!(&img.bytes[(0xFE0000 - ROM_BASE) as usize..][..10], b"PALIMPSEST", "$FE's signature");
        let help = include_str!("../rom/threadsnake/helptext.s");
        let now = help.lines().find(|l| l.contains(",\"serial(data, n, ticks)")).unwrap();
        let then = format!("{now}\n        .byte \"{}\"", "x".repeat(600));
        let old = SOURCE.replace(now, &then);
        assert_ne!(old, SOURCE);
        let e = assemble(&old, ROM_BASE, ROM_SIZE, 0xFF).unwrap_err();
        // ($FE's signature was emitted first, so the first byte over is a
        // byte emitted twice; with nothing there, it'd be the crossing.)
        assert!(e.iter().any(|e| e.msg.starts_with("$FE0000 emitted twice") || e.msg.contains("runs past the end of bank $FD")), "{e:?}");
    }

    /// T6b-0: each bank's trailer, measured, never estimated:
    /// `cargo test --lib bank_report -- --ignored --nocapture`.
    /// Used is the highest non-fill byte + 1 ($FF: below $C100, the part
    /// Threadsnake's code grows into); free is the runs of 64+ fill bytes.
    #[test]
    #[ignore]
    fn bank_report() {
        let img = assemble(SOURCE, ROM_BASE, ROM_SIZE, 0xFF).unwrap();
        for bank in 0xFCusize..=0xFF {
            let off = (bank << 16) - ROM_BASE as usize;
            let top = if bank == 0xFF { 0xC100 } else { 0x1_0000 };
            // From what the assembler emitted, not the fill: a gap of $FF
            // mid-bank isn't room at its end, and a byte over the end isn't
            // in this bank's slice at all (U7's "$FD 211 free").
            let em = &img.emitted[off..off + 0x1_0000];
            let used = em[..top].iter().rposition(|&x| x).map_or(0, |i| i + 1);
            let end_free = top - used;
            let runs = free_runs_of(em, 64);
            let free: usize = runs.iter().map(|r| r.1).sum();
            println!("bank ${bank:02X}: used to {used:#06X}{}, {end_free} free at its end; free {free} in {} runs of 64+",
                if bank == 0xFF { " (below $C100)" } else { "" }, runs.len());
            for (s, n) in runs.iter().filter(|r| r.1 >= 1024) {
                println!("    ${bank:02X}:{s:04X}-{:04X} {n}", s + n - 1);
            }
        }
    }

    /// help()'s lines (helptext.s hl_text), one per builtin k, read from the
    /// image, each with the builtin's name (bi_names, then ig_names: an iigs
    /// function's without its <>) and whether a program can reach it (a
    /// name without <>, or any of the iigs module's). The walk must end at
    /// hl_end: one entry per builtin, no more.
    fn help_lines() -> Vec<(String, bool, String)> {
        let img = assemble(SOURCE, ROM_BASE, ROM_SIZE, 0xFF).unwrap();
        let at = |s: &str| (img.symbols[s] - ROM_BASE) as usize;
        let (bi_n, bi_end) = (img.symbols["BI_N"] as usize, img.symbols["BI_END"] as usize);
        let b = &img.bytes;
        let (mut nm, mut tx) = (at("bi_names"), at("hl_text"));
        let mut out = Vec::new();
        for k in 0..bi_end {
            let n = b[nm] as usize;
            let name = String::from_utf8(b[nm + 1..nm + 1 + n].to_vec()).unwrap();
            nm += 1 + n;
            let l = b[tx] as usize;
            let line = String::from_utf8(b[tx + 1..tx + 1 + l].to_vec()).unwrap();
            tx += 1 + l;
            out.push(if k >= bi_n {
                (name.trim_matches(['<', '>']).to_string(), true, line)
            } else {
                let public = !name.starts_with('<');
                (name, public, line)
            });
        }
        assert_eq!(tx, at("hl_end"), "hl_text: one entry per builtin");
        out
    }

    /// The parameters of a help line's first form, `name(a, b=1, /, *, c)`:
    /// each as written, less the bare `/` and `*` markers.
    fn help_params(sig: &str) -> Vec<String> {
        let open = sig.find('(').expect("(");
        let close = open + sig[open..].find(')').expect(")");
        sig[open + 1..close].split(", ").filter(|p| !p.is_empty() && *p != "/" && *p != "*").map(str::to_string).collect()
    }

    /// help(x) of every builtin a program can reach, the machine's and the
    /// iigs module's, prints a real signature and what it does: each has a
    /// line, `name(params) -- what`, so a builtin added without one fails
    /// here; a hidden one (<name>) has none.
    #[test]
    fn every_public_builtin_has_a_help_line() {
        let lines = help_lines();
        let mut missing = Vec::new();
        for (name, public, line) in &lines {
            if *public {
                if !(line.starts_with(&format!("{name}(")) && line.contains(") -- ")) {
                    missing.push(format!("{name}: {line:?}"));
                }
            } else if !line.is_empty() {
                missing.push(format!("hidden {name} has {line:?}"));
            }
        }
        assert!(missing.is_empty(), "{}", missing.join("\n"));
        let public: Vec<&str> = lines.iter().filter(|l| l.1).map(|l| l.0.as_str()).collect();
        for n in ["print", "peek", "poke", "run", "save", "monitor", "dir", "help", "locals", "vars", "open",
                  "palette", "note", "playing", "shr", "text"] {
            assert!(public.contains(&n), "{n} {public:?}");
        }
        assert!(public.len() > 75, "{public:?}");
    }

    /// The help lines agree with the reference the agent reads
    /// (docs/pythia/palimpsest-context.md) wherever it gives a signature:
    /// every iigs.NAME(...) in it, and the machine's own builtins' list.
    #[test]
    fn help_lines_agree_with_the_reference() {
        let doc = include_str!("../docs/pythia/palimpsest-context.md");
        let lines = help_lines();
        let line = |n: &str| lines.iter().find(|l| l.1 && l.0 == n).map(|l| l.2.clone());
        let mut seen = Vec::new();
        let mut bad = Vec::new();
        let mut check = |name: &str, args: &str| {
            if args == "..." {
                return;
            }
            let Some(l) = line(name) else { return };
            let want = help_params(&format!("{name}({args})"));
            if help_params(&l) != want {
                bad.push(format!("{name}({args}) in the reference, {l:?} in hl_text"));
            }
            seen.push(name.to_string());
        };
        let ident = |c: char| c.is_ascii_alphanumeric() || c == '_';
        for (i, _) in doc.match_indices("iigs.") {
            let rest = &doc[i + 5..];
            let n = rest.find(|c| !ident(c)).unwrap_or(rest.len());
            if rest[n..].starts_with('(') {
                let args = &rest[n + 1..n + rest[n..].find(')').unwrap()];
                check(&rest[..n], args);
            }
        }
        let sec = doc.split("The machine's own builtins:").nth(1).unwrap().split("Palimpsest, the ROM").next().unwrap();
        for (i, _) in sec.match_indices('(') {
            let s = sec[..i].rfind(|c| !ident(c)).map_or(0, |j| j + 1);
            let name = &sec[s..i];
            if !name.is_empty() && lines.iter().any(|l| l.1 && l.0 == name && l.0 != "help") {
                check(name, &sec[i + 1..i + sec[i..].find(')').unwrap()]);
            }
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
        for n in ["palette", "note", "instrument", "play", "shr", "peek", "poke", "run", "save", "pythia"] {
            assert!(seen.iter().any(|s| s == n), "{n} not checked: {seen:?}");
        }
    }

    /// help(x) of a builtin prints CPython's first line, the iigs module's
    /// as its own, then the signature and what it does.
    #[test]
    fn help_prints_a_builtins_signature() {
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        r.exec("import iigs", 200).unwrap();
        for (x, want) in [
            ("iigs.palette", "Help on built-in function palette in module iigs:\npalette(n, i, rgb) -- set palette n's colour i to $0RGB (0-$FFF)\n"),
            ("iigs.note", "Help on built-in function note in module iigs:\nnote(v, pitch, frames=60) -- sound voice v at pitch (centi-Hz) for frames\n"),
            ("peek", "Help on built-in function peek in module builtins:\npeek(address), peek(address, n) -- the byte at a 24-bit address, or a bytearray of the n bytes there\n"),
            ("save", "Help on built-in function save in module builtins:\nsave(name, src=None) -- write the program buffer, or the str src, to the disk as NAME.py\n"),
            ("len", "Help on built-in function len in module builtins:\nlen(obj, /) -- the number of items in a container\n"),
        ] {
            let out = r.exec(&format!("help({x})"), 400).unwrap();
            assert_eq!(out.text, want, "help({x})");
        }
    }

    /// Threadsnake spans three code banks: the lexer and compiler in $FD,
    /// the str methods in $FC, everything else in $FE, joined by the long
    /// veneers in seam.s.
    #[test]
    fn the_compiler_runs_from_its_own_bank() {
        let img = assemble(SOURCE, ROM_BASE, ROM_SIZE, 0xFF).unwrap();
        for s in ["cp_compile", "lx_next", "cp_comp", "cp_compile_l"] {
            assert_eq!(img.symbols[s] >> 16, 0xFD, "{s}");
        }
        for s in ["vm_push", "ts_alloc", "ts_raise", "op_list_append", "ts_alloc_l"] {
            assert_eq!(img.symbols[s] >> 16, 0xFE, "{s}");
        }
        // the str methods: bank $FC (mailbox #17, #18), entered through $FE's thunks
        for s in ["sx_split", "ss_self", "sx_split_l", "ss_isspace_l", "bi_exec", "py_driver", "py_exerr",
            "bi_sorted", "bi_min", "bi_keysort", "bi_detach", "bi_sorted_l"] {
            assert_eq!(img.symbols[s] >> 16, 0xFC, "{s}");
        }
        // the builtins over iterables: $FC (T3-0); the iterators they make step in $FE
        for s in ["sxv_split", "str_new_l", "ts_truth_l", "bxv_sorted", "nx_zip", "nx_enum", "ds_put_back", "hd_next"] {
            assert_eq!(img.symbols[s] >> 16, 0xFE, "{s}");
        }
    }

    /// Code in one bank names another bank's label only through a long
    /// operand (jsl/jml, f:) or as an immediate: a jsr/jmp, a branch, an
    /// absolute data operand or a .word dispatch entry would land in its own
    /// bank instead. The assembler ignores bank bits there, so this checks.
    /// And an error message (e_*) lives in $FE, where ts_raise reads it, and
    /// no X or Y immediate is a $FC address ($FE's routines that take a
    /// pointer there read it with DBR = $FE). An ec_* message is $FC's and
    /// an ed_* $FD's (T6a-0), each read only by its bank's raise.
    #[test]
    fn threadsnake_never_names_another_banks_label_short() {
        let bad = bank_lint(FILES);
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }

    /// T6a-0: an $FD message (ed_*) raised through $FE's reader is found
    /// (ts_raise_l would print $FE's bytes at its address).
    #[test]
    fn an_fd_message_is_read_from_fd() {
        let files: Vec<(&str, String)> = FILES.iter().map(|(n, t)| {
            let t = if *n == "threadsnake/compiler.s" {
                assert!(t.contains("@yr:    jml ts_raise_fd_l"), "the yield messages' raise moved");
                t.replace("@yr:    jml ts_raise_fd_l", "@yr:    jml ts_raise_l")
            } else {
                t.to_string()
            };
            (*n, t)
        }).collect();
        let refs: Vec<(&str, &str)> = files.iter().map(|(n, t)| (*n, t.as_str())).collect();
        let bad = bank_lint(&refs);
        assert!(bad.iter().any(|b| b.contains("ed_yieldgen") && b.contains("wrong bank")), "{bad:?}");
    }

    /// T6b U3b (mailbox #22, lead): iigs.s's messages live in $FF (ef_*),
    /// read only through ts_raise_ff_l; one raised through $FE's reader is
    /// caught, and so is an ef_ message outside $FF.
    #[test]
    fn an_ff_message_is_read_from_ff() {
        let mutate = |from: &str, to: &str| {
            let files: Vec<(&str, String)> = FILES.iter().map(|(n, t)| {
                let t = if *n == "threadsnake/iigs.s" {
                    assert!(t.contains(from), "{from:?} moved");
                    t.replacen(from, to, 1)
                } else {
                    t.to_string()
                };
                (*n, t)
            }).collect();
            let refs: Vec<(&str, &str)> = files.iter().map(|(n, t)| (*n, t.as_str())).collect();
            bank_lint(&refs)
        };
        let bad = mutate("@off:   ldx #ef_igoff & $FFFF\n        jml ts_raise_ff_l", "@off:   ldx #ef_igoff & $FFFF\n        jml ts_raise_l");
        assert!(bad.iter().any(|b| b.contains("ef_igoff") && b.contains("wrong bank")), "{bad:?}");
        let bad = mutate("@off:   ldx #ef_igoff & $FFFF\n        jml ts_raise_ff_l", "@off:   ldx #e_keyerror & $FFFF\n        jml ts_raise_ff_l");
        assert!(bad.iter().any(|b| b.contains("e_keyerror") && b.contains("wrong bank")), "{bad:?}");
        assert!(bank_lint(FILES).is_empty());
        let img = assemble(SOURCE, ROM_BASE, ROM_SIZE, 0xFF).unwrap();
        assert!(img.symbols.iter().filter(|(k, _)| k.starts_with("e_ig")).count() == 0, "no iigs message left in $FE");
        assert!(img.symbols.iter().filter(|(k, _)| k.starts_with("ef_")).all(|(_, &v)| v >> 16 == 0xFF));
    }

    /// T6a-0: the compiler's yield messages, moved to $FD (ed_*), print
    /// whole through ts_raise_fd_l (the oracle compares a SyntaxError by
    /// its type only, so this is their text's pin).
    #[test]
    fn the_compilers_fd_messages_print_whole() {
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        for (src, kind) in [("[(yield) for x in y]", "list comprehension"), ("{(yield) for x in y}", "set comprehension"),
                            ("{x: (yield) for x in y}", "dict comprehension"), ("list((yield) for x in y)", "generator expression")] {
            let out = r.exec(&format!("def f(): {src}"), 200).unwrap();
            assert_eq!(out.text, format!("SyntaxError: 'yield' inside {kind}\n"), "{src}");
        }
        assert_eq!(r.exec("1+1", 100).unwrap().text, "2\n");
    }

    /// #16 (T6a U3d): a dict becomes a module's namespace in one place,
    /// modules.s md_flag, which also moves the epoch (a namespace may take
    /// a freed one's address, and the name lines key on it). HT_MODNS is
    /// written there and read in hash.s ht_mod, nowhere else.
    #[test]
    fn only_md_flag_makes_a_namespace() {
        let mut at = Vec::new();
        for (name, text) in FILES.iter().filter(|(n, _)| n.starts_with("threadsnake/")) {
            let mut label = String::new();
            for (n, raw) in text.lines().enumerate() {
                let code = raw.split(';').next().unwrap();
                if let Some((l, _)) = code.split_once(':') {
                    if !l.is_empty() && !l.starts_with(char::is_whitespace) && !l.contains(' ') && !l.starts_with('@') {
                        label = l.to_string();
                    }
                }
                if code.contains("#HT_MODNS") && !["md_flag", "ht_mod"].contains(&label.as_str()) {
                    at.push(format!("{name}:{}: {} (in {label})", n + 1, raw.trim()));
                }
            }
        }
        assert!(at.is_empty(), "HT_MODNS outside md_flag and ht_mod:\n{}", at.join("\n"));
    }

    /// The bank lint over `files` (FILES, or a variant of it): its
    /// complaints. The image is always SOURCE's, for the labels' banks.
    fn bank_lint(files: &[(&str, &str)]) -> Vec<String> {
        let img = assemble(SOURCE, ROM_BASE, ROM_SIZE, 0xFF).unwrap();
        let label_bank = |id: &str| img.symbols.get(id).copied().filter(|&v| v >= 0xFC_0000).map(|v| v >> 16);
        let mut bad = Vec::new();
        for (name, text) in files.iter().filter(|(n, _)| n.starts_with("threadsnake/")) {
            let mut bank = None;
            // (#13) the last immediate X got: an ec_* message is $FC's, read
            // only by ts_raise_fc_l and ts_puts_fc; an ed_* $FD's, read only
            // by ts_raise_fd_l; an ef_* $FF's, by ts_raise_ff_l (T6b U3b);
            // an e_* (or s_*) is $FE's, read by the rest
            let mut last_x = String::new();
            for (n, raw) in text.lines().enumerate() {
                let code = raw.split(';').next().unwrap().trim();
                if let Some(org) = code.strip_prefix(".org") {
                    bank = u32::from_str_radix(org.trim().trim_start_matches('$'), 16).ok().map(|v| v >> 16);
                    continue;
                }
                let code = match code.split_once(':') {
                    Some((l, rest)) if !l.contains(' ') && !l.is_empty() && !["f", "a", "z"].contains(&l) => rest.trim(),
                    _ => code,
                };
                if let Some(l) = raw.split(':').next().filter(|l| !l.contains(' ') && !l.starts_with(';') && !l.is_empty()) {
                    if bank.is_none() { bank = label_bank(l.trim_start_matches('@')); }
                }
                let (mn, operand) = code.split_once(char::is_whitespace).map_or((code, ""), |(m, o)| (m, o.trim()));
                let mn = mn.to_ascii_lowercase();
                // THUNK thunk, entry (defs.s): the thunk is this bank's, the
                // entry another's, called long.
                let operand = if mn == "thunk" { operand.split(',').next().unwrap() } else { operand };
                if mn == "ldx" {
                    last_x = operand.trim_start_matches('#').to_string();
                }
                // (X from A: whatever was loaded is no longer what's raised)
                if mn == "tax" {
                    last_x.clear();
                }
                if ["jml", "jsl", "jmp", "jsr"].contains(&mn.as_str()) {
                    let fc_reader = ["ts_raise_fc_l", "ts_raise_fc", "ts_puts_fc"].contains(&operand);
                    let fd_reader = operand == "ts_raise_fd_l";
                    let ff_reader = operand == "ts_raise_ff_l";
                    let fe_reader = ["ts_raise_l", "ts_raise", "ts_puts_l", "ts_puts"].contains(&operand);
                    let ec = last_x.starts_with("ec_");
                    let ed = last_x.starts_with("ed_");
                    let ef = last_x.starts_with("ef_");
                    // (T6b U3b: iigs.s's ig_args raises a spec's message
                    // with tax, X unseen here: an empty last_x passes for
                    // $FF's reader, and the specs' .words are checked below;
                    // graphics U4: bytearray.s's bk_check the same for $FD's)
                    if (fc_reader && !ec) || (fd_reader && !ed && !last_x.is_empty()) || (ff_reader && !ef && !last_x.is_empty())
                        || (fe_reader && (ec || ed || ef)) {
                        bad.push(format!("{name}:{}: {}  (the message {last_x} read from the wrong bank)", n + 1, raw.trim()));
                    }
                    last_x.clear();
                }
                if let Some(msg) = operand.strip_prefix('#').filter(|o| o.starts_with("ec_")) {
                    let id: String = msg.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
                    if label_bank(&id) != Some(0xFC) {
                        bad.push(format!("{name}:{}: {}  (an ec_ message is $FC's)", n + 1, raw.trim()));
                    }
                }
                if let Some(msg) = operand.strip_prefix('#').filter(|o| o.starts_with("ed_")) {
                    let id: String = msg.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
                    if label_bank(&id) != Some(0xFD) {
                        bad.push(format!("{name}:{}: {}  (an ed_ message is $FD's)", n + 1, raw.trim()));
                    }
                }
                if let Some(msg) = operand.strip_prefix('#').filter(|o| o.starts_with("ef_")) {
                    let id: String = msg.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
                    if label_bank(&id) != Some(0xFF) {
                        bad.push(format!("{name}:{}: {}  (an ef_ message is $FF's)", n + 1, raw.trim()));
                    }
                }
                // ts_raise reads its message from $FE, whoever raises.
                if let Some(msg) = operand.strip_prefix('#').filter(|o| o.starts_with("e_")) {
                    let id: String = msg.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
                    if label_bank(&id).is_some_and(|b| b != 0xFE) {
                        bad.push(format!("{name}:{}: {}  (a message outside $FE)", n + 1, raw.trim()));
                    }
                }
                // A $FC address in X or Y: $FE's routines that take a pointer
                // there (ts_raise, ts_puts, kw_only) read it with DBR = $FE.
                // ($FC code's own data pointers in A, read by $FC code or
                // long, are fine.)
                if let (Some(imm), true) = (operand.strip_prefix('#'), ["ldx", "ldy"].contains(&mn.as_str())) {
                    for ident in imm.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).filter(|s| !s.is_empty()) {
                        if label_bank(ident) == Some(0xFC) && !ident.starts_with("ec_") {
                            bad.push(format!("{name}:{}: {}  (a $FC address in X or Y)", n + 1, raw.trim()));
                        }
                    }
                }
                if operand.is_empty() || ["jsl", "jml"].contains(&mn.as_str()) || operand.starts_with(['#', '[']) || operand.starts_with("f:") {
                    continue;
                }
                if mn.starts_with('.') && mn != ".word" {
                    continue;
                }
                for ident in operand.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '@')).filter(|s| !s.is_empty() && !s.starts_with('@')) {
                    if let (Some(here), Some(there)) = (bank, label_bank(ident)) {
                        if here != there {
                            bad.push(format!("{name}:{}: {}  (${there:02X}'s label from ${here:02X})", n + 1, raw.trim()));
                        }
                    }
                }
            }
        }
        bad
    }

    /// Threadsnake's routines as a graph (the lints below): a global
    /// label's jumps, calls, branches, pushed addresses (pea, per) and
    /// `.word` entries, LONG and THUNK veneers, and a fall into the next
    /// label; and, per label, every name its operands spell (`refs`).
    struct TsGraph {
        next: std::collections::HashMap<String, Vec<String>>,
        refs: std::collections::HashMap<String, std::collections::HashSet<String>>,
    }

    fn ts_graph() -> TsGraph {
        use std::collections::{HashMap, HashSet};
        let mut next: HashMap<String, Vec<String>> = HashMap::new();
        let mut refs: HashMap<String, HashSet<String>> = HashMap::new();
        let ident = |s: &str| -> Vec<String> {
            s.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '@'))
                .filter(|w| !w.is_empty() && !w.starts_with('@') && !w.starts_with(|c: char| c.is_ascii_digit()))
                .map(str::to_string).collect()
        };
        for (_, text) in FILES.iter().filter(|(n, _)| n.starts_with("threadsnake/")) {
            let mut cur: Option<String> = None;
            let mut falls = false;
            for raw in text.lines() {
                let code = raw.split(';').next().unwrap();
                let mut body = code.trim();
                if let Some((l, rest)) = code.split_once(':') {
                    if !l.is_empty() && !l.starts_with(char::is_whitespace) && !l.contains(' ') && !["f", "a", "z"].contains(&l) {
                        if !l.starts_with('@') {
                            if let (Some(c), true) = (&cur, falls) {
                                next.entry(c.clone()).or_default().push(l.to_string());
                            }
                            cur = Some(l.to_string());
                            falls = true;
                        }
                        body = rest.trim();
                    }
                }
                if body.is_empty() || body.contains('=') && !body.starts_with('.') {
                    continue;
                }
                let (mn, operand) = body.split_once(char::is_whitespace).map_or((body, ""), |(m, o)| (m, o.trim()));
                let mn = mn.to_ascii_lowercase();
                if mn == "long" || mn == "thunk" {
                    let mut it = operand.split(',').map(str::trim);
                    let (a, b) = (it.next().unwrap(), it.next().unwrap());
                    next.entry(a.to_string()).or_default().push(b.to_string());
                    cur = None;
                    continue;
                }
                let Some(c) = &cur else { continue };
                refs.entry(c.clone()).or_default().extend(ident(operand));
                // (pea/per: an address pushed for an rts or rtl to go to, #69.)
        let jumps = ["jsr", "jsl", "jmp", "jml", "bra", "brl", "beq", "bne", "bcc", "bcs", "bmi", "bpl", "bvc", "bvs", "pea", "per"];
                if jumps.contains(&mn.as_str()) || mn == ".word" {
                    next.entry(c.clone()).or_default().extend(ident(operand));
                }
                if !mn.starts_with('.') && !["m8", "m16", "x8", "x16", "mx8", "mx16"].contains(&mn.as_str()) {
                    falls = !["rts", "rtl", "rti", "jmp", "jml", "bra", "brl"].contains(&mn.as_str());
                }
            }
        }
        TsGraph { next, refs }
    }

    /// The compile never polls (mailbox #60): no $FD routine but those of
    /// the runtime files it names (T6a-0, #8), and nothing
    /// the constant folder reaches (ts_fold_l, cp_set_fold), gets to
    /// vm_poll. An agent's EXEC is compiled before py_inexec is set
    /// (pythia.s pe_go), so a Ctrl-C taken there would be the driver's,
    /// and inside folding fo_s would turn its raise into "not foldable".
    /// The routines are ts_graph's. A raise ends a compile (it never comes back), so the
    /// walk stops at ts_raise and ts_err_end.
    #[test]
    fn the_compile_never_polls() {
        use std::collections::{HashMap, HashSet, VecDeque};
        let img = assemble(SOURCE, ROM_BASE, ROM_SIZE, 0xFF).unwrap();
        let next = ts_graph().next;
        // (A raise ends the compile, by any of its entries: the message it
        // prints can't need a frame, TSF_ERRMSG, though the graph can't
        // tell: T4 U9's dn_prinst.)
        let stop = ["ts_raise", "ts_raise_l", "ts_raise_fc", "ts_raise_fc_l", "ts_raise_fd_l", "ts_raise_m", "ts_err_end", "ts_err_end_l"];
        // The roots: every $FD routine but those of the files named here,
        // runtime code that may poll, each with its reason (T6a-0, T5 #6;
        // inverted in U1, #8: a new $FD file is the compiler's until it
        // is listed).
        let runtime: &[(&str, &str)] = &[
            ("bytearray.s", "a program's bytearrays (graphics U2): $FE's dispatch calls it; its moves tick the frame clock"),
            ("show3200.s", "iigs.show3200 (graphics U9): a native that runs for frames, polling for Ctrl-C and its key"),
            ("text.s", "iigs.text_at, font and grab (2026-10-19): natives that tick the frame clock"),
            ("events.s", "iigs.events (ts-deck #L4): a native, and the frame routine's capture"),
        ];
        let exempt: std::collections::HashSet<&str> = FILES.iter()
            .filter(|(n, _)| runtime.iter().any(|(r, _)| n.strip_prefix("threadsnake/") == Some(*r)))
            .flat_map(|(_, t)| t.lines())
            .filter_map(|l| {
                let l = l.split(';').next().unwrap();
                // (a LONG veneer's entry is the file's too: `LONG x_l, x`)
                if let Some(v) = l.trim_start().strip_prefix("LONG ") { return v.split(',').next().map(str::trim); }
                l.split_once(':').map(|(lab, _)| lab)
            })
            .filter(|lab| !lab.is_empty() && !lab.starts_with(char::is_whitespace) && !lab.contains(' '))
            .collect();
        let mut roots: Vec<String> = img.symbols.iter()
            .filter(|(k, v)| **v >> 16 == 0xFD && !k.starts_with('@') && next.contains_key(k.as_str()) && !exempt.contains(k.as_str()))
            .map(|(k, _)| k.clone()).collect();
        roots.extend(["ts_fold_l", "cp_set_fold"].map(String::from));
        assert!(roots.len() > 100, "the $FD routines: {}", roots.len());
        let mut from: HashMap<String, String> = HashMap::new();
        let mut seen: HashSet<String> = roots.iter().cloned().collect();
        let mut todo: VecDeque<String> = roots.into_iter().collect();
        while let Some(r) = todo.pop_front() {
            if stop.contains(&r.as_str()) {
                continue;
            }
            for n in next.get(&r).into_iter().flatten() {
                if seen.insert(n.clone()) {
                    from.insert(n.clone(), r.clone());
                    todo.push_back(n.clone());
                }
            }
        }
        for target in ["vm_poll", "vm_poll_l"] {
            if seen.contains(target) {
                let mut path = vec![target.to_string()];
                while let Some(p) = from.get(path.last().unwrap()) {
                    path.push(p.clone());
                }
                path.reverse();
                panic!("the compile reaches {target}: {}", path.join(" -> "));
            }
        }
        assert!(seen.contains("ts_binary") || seen.contains("int_add"), "the walk reached the folder's routines");
    }

    /// The dispatch table (mailbox #7.1, #8 Root 2): every opcode, builtin
    /// and method (vm_ops, bi_table, mt_tab) that reaches an instance's
    /// exit from native code says how it gets there. An exit is where a
    /// choke point meets an instance: ts_eq's (dn_eqother), ts_cmp's
    /// (dn_cmpother), ts_binary's arithmetic (dn_arother), ts_print_repr's
    /// (dn_prinst), ts_truth's (dn_truth), ts_subscr's (dn_item); and
    /// ts_hash, which calls no dunder yet (U14: every path to it is listed
    /// now). Each
    /// (root, exit) is one of:
    /// - `PL_*`: the op again in bytecode, the prelude function named: a
    ///   restart record (rs_set, then dunders.s dn_rtab) or a call the
    ///   root makes itself (bool()'s <bool>);
    /// - `FRK_*`: path 1, the dunder's frame pushed by the op, that kind;
    /// - `NOPL tag`: not redirected, a deviation: docs/threadsnake-
    ///   deviations.md names `(NOPL tag)`.
    /// The lint checks that a root CAN record, not that every argument
    /// type or call form does (an iterator any() may leave half taken,
    /// list.sort(l): those are deviation lines and pins, #51).
    /// A path found that the table lacks fails, and so does an entry the
    /// graph no longer finds (a stale line hides the next one). The walk
    /// is ts_graph's, stopping at a raise (its message prints an instance
    /// natively, TSF_ERRMSG: U9's dn_prinst), at the dispatch tables (their
    /// entries are roots of their own), and at the cuts below: each a place
    /// the graph can't see that no instance gets through, with why.
    #[test]
    fn every_path_to_an_instance_exit_is_in_the_dispatch_table() {
        use std::collections::{HashMap, HashSet, VecDeque};
        let TsGraph { next, refs } = ts_graph();
        let exits = [("eq", "dn_eqother"), ("repr", "dn_prinst"), ("truth", "dn_truth"), ("item", "dn_item"),
            ("hash", "dn_hashinst"), ("order", "dn_cmpother"), ("arith", "dn_arother")];
        let cuts: &[(&str, &str)] = &[
            ("cl_dget", "a namespace's dict (a class's, an instance's): str keys; a key put through __dict__ meets one only on a hash collision, then loud (U14: re-read once instances hash)"),
            ("cl_store_name", "the same: a class body's namespace"),
            ("cl_delete_name", "the same"),
            ("cl_fillcell", "the same: __classcell__ out of a class's namespace"),
            ("cl_moddoc", "the same: __module__ and __doc__ into it"),
            ("cl_dsnap", "the same: vars(C) copies str keys"),
            ("fn_getattr", "a function's __dict__: str keys"),
            ("gl_key", "a module's names (T6a U3c): the name's text, hashed in place (hs_bytes)"),
            ("gl_find", "a module's dict by a name: HTN_STR, strs by their bytes, no __eq__ (T6a U2)"),
            ("mo_setattr", "the same: a module's attribute, HTN_STR"),
            ("mo_delattr", "the same"),
            ("md_new", "a new module's dict: its two str keys, __name__ and __doc__"),
            ("md_newmain", "a new sys.modules: its one str key, '__main__'"),
            ("ts_setattr", "an instance's __dict__: str keys; a key put through __dict__ meets one only on a hash collision, then loud (U14: re-read)"),
            ("ts_delattr", "the same"),
            ("hd_kwargs", "keyword arguments: str keys"),
            ("vm_push", "a new frame: its own ops are roots, binding str keyword names"),
            ("vm_bind", "the same"),
            ("dn_pushgo", "path 1: the dunder's frame (its ops are roots)"),
            ("vm_run", "a nested run: its ops are roots"),
            ("ts_repl", "the same: the REPL (a pause, a session)"),
            ("ex_unwind", "an exception's handler: bytecode; its text is ex_pstr's"),
            ("ex_pstr", "an exception's text: native (py_brep), #5.3"),
            ("ts_brepr", "native repr (py_brep): an instance as <C object>, #5.3"),
            ("in_bad", "int()'s message prints the str it couldn't parse"),
            ("cl_putname", "a class's name: a str"),
            ("cl_puttype", "the same"),
            ("cl_putcls", "the same"),
            ("ex_putn", "the same: an exception's class's name (U15)"),
            ("ex_putmod", "the same: its class's __module__, fc_str_t0 has checked it is a str (T6a U6b)"),
            ("ex_impkw", "ImportError's name= and path= into its dict: str keys (T6a U6b)"),
            ("gn_load", "compiling the prelude: str names"),
            ("gen_opcall", "the op already sent to bytecode"),
            ("ts_frame_needed", "the exit itself: the record's op in bytecode (dn_redirect)"),
        ];
        let cut_edges: &[(&str, &str, &str)] = &[
            ("gen_end", "ts_print_whole", "StopIteration's message (TSF_ERRMSG: dn_prinst prints natively)"),
            ("ga_find", "ts_print_value_l", "AttributeError's message: str names (TSF_ERRMSG)"),
            ("cx_add", "ht_find", "a keyword's name: str_t0 has checked it is a str"),
            ("cx_add", "ts_print_repr", "TypeError's message: the str name (TSF_ERRMSG)"),
            ("bi_objrepr", "bi_repr_l", "object.__repr__: pr_nofr (never the class's __repr__)"),
            ("bi_fsplit", "fm_render", "<fsplit> splits (fm_pm 3): fm_render1 goes to fm_split1, never to a lookup or a value (T5 U5)"),
            ("bi_keystr", "bi_str_l", "KeyError.__str__ and BaseException.__str__: pr_nofr (never the class's __str__, U15)"),
            ("bi_excstr", "ts_str_l", "BaseException.__str__ of one argument: str(args[0]), pr_nofr (T5 U1)"),
            ("bi_delattr", "ht_del_l", "an instance's __dict__ by a str name"),
            ("ht_put", "ht_add_h_l", "ht_noeq: <hfind> compared, the native add compares nothing"),
            ("ht_delent", "ht_del_h_l", "ht_noeq: by its stored hash and itself, no __eq__"),
            ("dm_popitem", "ht_del_h", "ht_noeq: by its stored hash and itself (CPython hashes nothing)"),
            ("cx_add", "ts_hash", "a keyword's name: str_t0 has checked it is a str"),
            ("cx_add", "ht_add", "the same, into the call's own keyword dict (str keys only)"),
            ("op_set_consts", "ht_add", "a constant set display's items: constants, never instances"),
            ("op_set_consts", "hs_add_entries", "the same"),
            ("op_set_consts", "hs_update", "the same"),
            ("sm_copy", "st_copy", "a set copied into an empty one: its stored hashes, inserted clean (ht_noeq)"),
            ("op_store_global", "ht_add_h", "a module's dict by a name: HTN_STR, no __eq__ (T6a U2)"),
            ("op_delete_global", "ht_del_h", "the same"),
            ("md_putstr", "ht_add_h", "a str key into a module's dict or sys.modules: HTN_STR, by its bytes (T6a U6)"),
        ];
        // (U14b's: a dict's many-key operations, displays, comprehensions)
        const HMAP: &[&str] = &["op_build_map", "op_set_add", "op_map_add", "bi_dict", "bi_fromkeys", "dm_update",
            "dm_copy"];
        // (and a set's)
        const HSET: &[&str] = &["op_build_set", "bi_set", "bi_frozenset", "sm_update", "sm_union", "sm_intersection",
            "sm_difference", "sm_symdiff", "sm_issubset", "sm_issuperset", "sm_isdisjoint", "sm_intersection_update",
            "sm_difference_update", "sm_symdiff_update"];
        // (U14's single-key operations: <hop>)
        const HOP: &[&str] = &["op_subscr", "op_store_subscr", "op_delete_subscr", "dm_get", "dm_pop",
            "dm_setdefault", "sm_add", "sm_remove", "sm_discard"];
        let table: &[(&str, &str, &[&str])] = &[
            ("eq", "PL_BINOP", &["op_binary"]),
            ("eq", "PL_LINDEX", &["sm_index"]),
            ("eq", "PL_LCOUNT", &["sm_count"]),
            ("eq", "PL_LREMOVE", &["lm_remove"]),
            ("eq", "PL_SORTEDN", &["bxv_sorted"]),
            ("eq", "PL_KSORT", &["bxv_keysort"]),
            ("eq", "PL_LSORT", &["lm_sort"]),
            ("eq", "PL_MIN", &["bxv_min"]),
            ("eq", "PL_MAX", &["bxv_max"]),
            ("eq", "PL_SUM", &["bxv_sum"]),
            ("eq", "PL_HOP", HOP),
            ("eq", "PL_HMAP", HMAP),
            ("eq", "NOPL hash", &["bi_type", "bxv_mkclass"]),
            ("eq", "PL_HSET", HSET),
            ("order", "PL_BINOP", &["op_binary"]),
            ("order", "PL_SORTEDN", &["bxv_sorted"]),
            ("order", "PL_KSORT", &["bxv_keysort"]),
            ("order", "PL_LSORT", &["lm_sort"]),
            ("order", "PL_MIN", &["bxv_min"]),
            ("order", "PL_MAX", &["bxv_max"]),
            ("order", "PL_SUM", &["bxv_sum"]),
            ("arith", "PL_BINOP", &["op_binary"]),
            ("arith", "PL_SUM", &["bxv_sum"]),
            // (the sorts' and min/max's ts_cmp is ts_binary's: the graph
            // can't tell a compare never takes its arithmetic exit)
            ("arith", "PL_SORTEDN", &["bxv_sorted"]),
            ("arith", "PL_KSORT", &["bxv_keysort"]),
            ("arith", "PL_LSORT", &["lm_sort"]),
            ("arith", "PL_MIN", &["bxv_min"]),
            ("arith", "PL_MAX", &["bxv_max"]),
            ("repr", "PL_ECHO", &["op_print_expr"]),
            ("repr", "PL_PRINT", &["bi_print"]),
            ("repr", "PL_STRC", &["bi_str", "bi_repr", "bxv_objstr", "bxv_format", "op_convert", "op_format", "bxv_objfmt"]),
            // (T5 U5) str % args, str.format, and a container holding an
            // instance at format(), ascii(), CONVERT and FORMAT
            ("repr", "PL_PMOD", &["op_binary"]),
            ("repr", "PL_PFORMAT", &["sxv_format"]),
            ("repr", "PL_ASCII", &["bxv_ascii"]),
            ("eq", "PL_PFORMAT", &["sxv_format"]),
            ("hash", "PL_PFORMAT", &["sxv_format"]),
            ("item", "PL_PFORMAT", &["sxv_format"]),
            // <pmod>'s own passes (<pmm>): a mapping that is an instance, or
            // an instance key it meets, is loud (a %s value is collected,
            // never printed: the graph can't tell)
            ("repr", "NOPL format", &["bxv_pmm"]),
            ("eq", "NOPL format", &["bxv_pmm"]),
            ("hash", "NOPL format", &["bxv_pmm"]),
            ("truth", "FRK_TRB1", &["op_not"]),
            ("truth", "FRK_TRB3", &["op_pop_jump_if_false", "op_jump_if_false_or_pop", "op_jump_if_true_or_pop"]),
            ("truth", "PL_ANY", &["bxv_any"]),
            ("truth", "PL_ALL", &["bxv_all"]),
            ("truth", "PL_BOOL", &["bi_tobool"]),
            // a sort's reverse= (srt_kw, <keysort>'s rev): their records
            ("truth", "PL_SORTEDN", &["bxv_sorted"]),
            ("truth", "PL_KSORT", &["bxv_keysort"]),
            ("truth", "PL_LSORT", &["lm_sort"]),
            // dn_binret's: __contains__'s answer, the != made from __eq__'s
            ("truth", "NOPL result truth", &["op_return"]),
            // zip(strict=), splitlines()
            ("truth", "NOPL argument truth", &["bxv_zip", "sxv_splitlines", "bi_shr", "bi_play", "bi_events", "bi_rect", "bi_line", "bi_fill"]),
            ("item", "FRK_GETI", &["op_subscr"]),
            ("item", "FRK_SETI", &["op_store_subscr"]),
            ("item", "FRK_DELI", &["op_delete_subscr"]),
            ("hash", "PL_HMAP", HMAP),
            ("hash", "NOPL hash", &["bi_type", "bxv_mkclass"]),
            ("hash", "PL_HSET", HSET),
            ("hash", "PL_HOP", HOP),
            ("hash", "PL_HASH", &["bi_hash"]),
            ("hash", "PL_BINOP", &["op_binary"]),
            // (the records U12 and U13 made: their bytecode hashes as it goes)
            ("hash", "PL_SORTEDN", &["bxv_sorted"]),
            ("hash", "PL_KSORT", &["bxv_keysort"]),
            ("hash", "PL_LSORT", &["lm_sort"]),
            ("hash", "PL_MIN", &["bxv_min"]),
            ("hash", "PL_MAX", &["bxv_max"]),
            ("hash", "PL_SUM", &["bxv_sum"]),
            ("hash", "PL_LINDEX", &["sm_index"]),
            ("hash", "PL_LCOUNT", &["sm_count"]),
            ("hash", "PL_LREMOVE", &["lm_remove"]),
        ];
        let deviations = include_str!("../docs/threadsnake-deviations.md");
        let words = |t: &str| -> Vec<String> {
            refs[t].iter().filter(|w| next.contains_key(*w) || refs.contains_key(*w)).cloned().collect()
        };
        let mut roots: Vec<String> = Vec::new();
        for t in ["vm_ops", "bi_table", "mt_tab"] {
            let mut w = words(t);
            w.sort();
            roots.extend(w.into_iter().filter(|w| !roots.contains(w) && !["vm_ops", "bi_table", "mt_tab"].contains(&w.as_str()))
                .collect::<Vec<_>>());
        }
        assert!(roots.len() > 200, "the roots: {}", roots.len());
        for (c, _) in cuts {
            assert!(next.contains_key(*c), "the cut {c} is no routine");
        }
        for (a, b, _) in cut_edges {
            assert!(next.get(*a).is_some_and(|n| n.iter().any(|x| x == b)), "the cut {a} -> {b} is no edge");
        }
        let stop: HashSet<&str> = ["ts_raise", "ts_raise_l", "ts_raise_fc", "ts_raise_fc_l", "ts_raise_m", "ts_err_end",
            "ts_err_end_l", "vm_ops", "bi_table", "mt_tab"].into_iter().chain(cuts.iter().map(|c| c.0)).collect();
        let mut found: HashMap<(String, &str), String> = HashMap::new();
        let mut reached: HashMap<String, HashSet<String>> = HashMap::new();
        for r in &roots {
            let mut from: HashMap<String, String> = HashMap::new();
            let mut seen: HashSet<String> = HashSet::from([r.clone()]);
            let mut todo = VecDeque::from([r.clone()]);
            while let Some(x) = todo.pop_front() {
                if x != *r && stop.contains(x.as_str()) {
                    continue;
                }
                for n in next.get(&x).into_iter().flatten() {
                    if cut_edges.iter().any(|(a, b, _)| *a == x && b == n) {
                        continue;
                    }
                    if seen.insert(n.clone()) {
                        from.insert(n.clone(), x.clone());
                        todo.push_back(n.clone());
                    }
                }
            }
            for (e, label) in exits {
                if seen.contains(label) {
                    let mut path = vec![label.to_string()];
                    while let Some(p) = from.get(path.last().unwrap()) {
                        path.push(p.clone());
                    }
                    path.reverse();
                    found.insert((r.clone(), e), path.join(" -> "));
                }
            }
            reached.insert(r.clone(), seen);
        }
        let mut listed: HashMap<(String, &str), &str> = HashMap::new();
        for (e, how, rs) in table {
            for r in *rs {
                assert!(listed.insert((r.to_string(), *e), how).is_none(), "{r} ({e}) is in the table twice");
            }
        }
        let mut missing: Vec<String> = found.iter().filter(|(k, _)| !listed.contains_key(*k))
            .map(|((r, e), p)| format!("{r} ({e}): {p}")).collect();
        missing.sort();
        assert!(missing.is_empty(), "paths to an instance's exit the dispatch table lacks:\n{}", missing.join("\n"));
        let mut stale: Vec<String> = listed.keys().filter(|k| !found.contains_key(*k)).map(|(r, e)| format!("{r} ({e})")).collect();
        stale.sort();
        assert!(stale.is_empty(), "table entries the graph no longer finds: {}", stale.join(", "));
        // dn_rtab's pairs: the record's names (RS_METH + J_REMOVE ...) -> PL_*
        let dunders = FILES.iter().find(|(n, _)| *n == "threadsnake/dunders.s").unwrap().1;
        let rtab: Vec<(Vec<&str>, &str)> = dunders.split_once("\ndn_rtab:").unwrap().1.lines().skip(1)
            .map_while(|l| l.trim().strip_prefix(".word "))
            .map(|l| {
                let (rec, pl) = l.split(';').next().unwrap().split_once(',').unwrap();
                (rec.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).filter(|w| !w.is_empty() && !w.starts_with(|c: char| c.is_ascii_digit())).collect(),
                    pl.split('+').next().unwrap().trim())
            }).collect();
        assert!(rtab.len() >= 10, "dn_rtab: {}", rtab.len());
        for ((r, e), how) in &listed {
            let seen = &reached[r];
            let names = |w: &str| seen.iter().any(|l| refs.get(l).is_some_and(|f| f.contains(w)));
            if let Some(tag) = how.strip_prefix("NOPL ") {
                assert!(deviations.contains(&format!("(NOPL {tag})")), "{r} ({e}): no deviation line names (NOPL {tag})");
            } else if how.starts_with("PL_") {
                let by_record = (seen.contains("rs_set") || seen.contains("rs_set_l"))
                    && rtab.iter().any(|(rec, pl)| pl == how && rec.iter().all(|w| names(w)));
                assert!(by_record || names(how), "{r} ({e}): neither a restart record for {how} nor a call of it");
            } else {
                assert!(how.starts_with("FRK_") && names(how), "{r} ({e}): reaches no {how}");
            }
        }
    }

    /// $FC's copies of $FE's leaf routines (strings.s fc_*) come from one
    /// source (defs.s LEAF_*): both instances assemble to the same bytes,
    /// up to the next label (mailbox #33).
    #[test]
    fn leaf_routines_are_the_same_in_both_banks() {
        let img = assemble(SOURCE, ROM_BASE, ROM_SIZE, 0xFF).unwrap();
        let mut globals: Vec<u32> = img.symbols.iter().filter(|(k, _)| !k.contains('@')).map(|(_, &v)| v).collect();
        globals.sort();
        let span = |at: u32| -> &[u8] {
            let next = globals.iter().copied().find(|&v| v > at).unwrap();
            let off = (at - ROM_BASE) as usize;
            &img.bytes[off..off + (next - at) as usize]
        };
        for (fe, fc) in [("gc_hold", "fc_hold"), ("gc_drop", "fc_drop"), ("mt_arg", "fc_arg"), ("p0_r0", "fc_p0_r0"),
            ("ret_bool", "fc_ret_bool"), ("str_tp2", "fc_str_tp2"), ("hd_t0", "fc_hd_t0"), ("hd_set", "fc_hd_set"),
            ("gc_hold", "fd_hold"), ("gc_drop", "fd_drop"), ("nm_hash", "fc_nm_hash")] {
            let (a, b) = (img.symbols[fe], img.symbols[fc]);
            assert!(a >> 16 == 0xFE && [0xFC, 0xFD].contains(&(b >> 16)), "{fe}, {fc}");
            assert_eq!(span(a), span(b), "{fe} and {fc}");
        }
    }

    /// #56: an exception of a class's own is an instance at every gate,
    /// and goes where an instance goes (#59.2). A `cmp #TY_INST` and a
    /// `cmp #TY_EXC` within four lines of each other must send the two
    /// types to the same place (the label a `beq` takes, or what follows
    /// a `bne`), where the class is asked (dn_icls and the rest read
    /// IN_CLASS, where EX_CLASS is); containers.s ty_inst's gates (`jsr
    /// ty_inst`) do it by construction. Any other test of either type is
    /// named here with why, and how many type tests it holds, so a new
    /// gate in a named routine fails until it's routed or counted (U15b,
    /// U16b, U18c).
    #[test]
    fn every_instance_gate_takes_an_exception() {
        let named: &[(&str, usize, &str)] = &[
            ("ty_inst", 3, "the predicate itself"),
            ("ts_typecell", 2, "type(): TY_EXC is sent to the same @inst a few lines on"),
            ("ts_typename", 1, "a class's own exception is named as an instance is (object), a cell's by ex_name_x"),
            ("ts_print_value", 2, "TY_EXC has its own branch (exc.s ex_pval: the class asked for __str__)"),
            ("ts_print_repr", 1, "TY_EXC has its own branch (exc.s ex_prval: the class asked for __repr__)"),
            ("mt_data", 2, "TY_EXC has its own branch: ex_getattr's data fields, then cl_instattr, the instance's way"),
            ("op_load_method", 1, "an exception's method: mt_data's TY_EXC branch binds it"),
            ("cl_setattr", 2, "an exception's own fields first (ex_nofield), then the instance's cl_isetattr"),
            ("cl_delattr", 2, "the same, then cl_idelattr"),
            ("cl_call", 1, "the instance just made: an exception takes any arguments but keywords"),
            ("cl_idict", 1, "an exception always has a dict, a builtin one's too"),
            ("cl_puttype", 2, "a class's own exception is named as an instance is (the same @in)"),
            ("ga_miss", 1, "hasattr's quick miss: an exception's own fields aren't in its dict, so it takes the prelude's way"),
            ("dn_strof", 1, "str() of an exception: BaseException's __str__ stands before any __repr__"),
            ("ex_methattr", 1, "BaseException's methods, for an exception alone"),
            ("bi_excinit", 1, "BaseException.__init__'s self must be an exception"),
            ("fm_isinst", 2, "str.format's lookups: an instance and an exception of a class's own both go to @f; a builtin one is looked up natively (T5 U3)"),
            ("fm_inst", 2, "the predicate itself (T5 U5)"),
            ("fm_strdn", 1, "an exception's BaseException str stands before its __repr__, as dn_strof's (T5 U5)"),
            ("fm_value", 2, "format(): an instance and an exception of a class's own both go to @inst; a builtin one is object's (T5 U2)"),
            ("bi_excstr", 1, "BaseException.__str__'s args[0] is an exception's, a class's own too (T5 U1)"),
            ("ex_inst", 1, "raise: an exception is raised as it is"),
            ("gc_contents", 2, "marking: TY_EXC has its own branch (its cells, EX_CLASS to EX_FLAGS)"),
        ];
        // Where a type test sends its type: a beq's label, or what follows
        // a bne (its label, or the line itself).
        fn target(lines: &[&str], n: usize) -> Option<String> {
            let code = |l: &str| l.split(';').next().unwrap().trim().to_string();
            let next = code(lines.get(n + 1)?);
            let next = next.split_once(':').map_or(next.as_str(), |(a, b)| if a.starts_with('@') { b.trim() } else { next.as_str() }).to_string();
            if let Some(l) = next.strip_prefix("beq ") {
                return Some(l.trim().to_string());
            }
            next.strip_prefix("bne ")?;
            let after = lines.get(n + 2)?;
            Some(match after.split_once(':') {
                Some((a, _)) if !a.is_empty() && !a.starts_with(char::is_whitespace) => a.to_string(),
                _ => format!("line {}", n + 3),
            })
        }
        let mut bad = Vec::new();
        let mut used: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
        for (name, text) in FILES.iter().filter(|(n, _)| n.starts_with("threadsnake/")) {
            let lines: Vec<&str> = text.lines().collect();
            let code = |l: &str| l.split(';').next().unwrap().to_string();
            let mut label = "";
            for (n, l) in lines.iter().enumerate() {
                if let Some((lab, _)) = l.split_once(':') {
                    if !lab.is_empty() && lab.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                        label = lab;
                    }
                }
                let (me, other) = if code(l).contains("cmp #TY_INST") {
                    ("cmp #TY_INST", "cmp #TY_EXC")
                } else if code(l).contains("cmp #TY_EXC") {
                    ("cmp #TY_EXC", "cmp #TY_INST")
                } else {
                    continue;
                };
                if named.iter().any(|(g, _, _)| *g == label) {
                    *used.entry(label).or_default() += 1;
                    continue;
                }
                let mine = target(&lines, n);
                let routed = (n.saturating_sub(4)..(n + 5).min(lines.len()))
                    .filter(|&k| code(lines[k]).contains(other))
                    .any(|k| mine.is_some() && target(&lines, k) == mine);
                if !routed {
                    bad.push(format!("{name}:{}: {me} in {label}", n + 1));
                }
            }
        }
        for (g, n, _) in named {
            assert_eq!(used.get(g).copied().unwrap_or(0), *n, "{g}: its count of type tests changed: route the new one, or count it with its reason");
        }
        assert!(bad.is_empty(), "type tests that don't send an exception of a class's own where an instance goes (#56, #59.2):\n{}", bad.join("\n"));
    }

    /// dunders.s cn_strs (#58.2): every slot is a str object a lookup can
    /// use as it is: TY_STR, its NS_SIZE, a length the characters fill
    /// exactly (none 0 within it, only 0 after it), 4-aligned.
    #[test]
    fn the_rom_name_strs_are_whole() {
        let img = assemble(SOURCE, ROM_BASE, ROM_SIZE, 0xFF).unwrap();
        let at = |a: u32| img.bytes[(a - ROM_BASE) as usize];
        let (base, size) = (img.symbols["cn_strs"], img.symbols["NS_SIZE"]);
        let n = img.symbols["CN_N"] + img.symbols["DN_N"];
        assert_eq!(base % 4, 0, "cn_strs isn't 4-aligned");
        for i in 0..n {
            let s = base + i * size;
            assert_eq!((at(s) as u32, at(s + 1)), (img.symbols["TY_STR"], 0), "slot {i}: not an unmarked str");
            assert_eq!(at(s + 2) as u32 | (at(s + 3) as u32) << 8, size, "slot {i}: its size");
            let len = at(s + 4) as u32 | (at(s + 5) as u32) << 8;
            assert!((1..=size - 6).contains(&len), "slot {i}: length {len}");
            assert!((0..len).all(|k| at(s + 6 + k) != 0), "slot {i}: a 0 within its length");
            assert!((len..size - 6).all(|k| at(s + 6 + k) == 0), "slot {i}: characters past its length");
        }
    }

    /// exc.s ex_kids marks exactly the exception classes ex_parent names
    /// as a base: ex_isa compares, without a walk, against one it doesn't
    /// mark (U15).
    #[test]
    fn ex_kids_marks_every_base() {
        let img = assemble(SOURCE, ROM_BASE, ROM_SIZE, 0xFF).unwrap();
        let at = |a: u32| img.bytes[(a - ROM_BASE) as usize] as u32;
        let (parent, kids, n) = (img.symbols["ex_parent"], img.symbols["ex_kids"], img.symbols["EX_N"]);
        for c in 0..n {
            assert_eq!(at(kids + c) == 1, (0..n).any(|d| at(parent + d) == c), "exception class {c}");
        }
    }

    /// Every error is an exception of the class its message names
    /// (exc.s ex_make reads the word before the ':'), so every message
    /// (e_*) starts with one of repl.s's class names, and so does every
    /// other string that starts an error printed piece by piece.
    #[test]
    fn every_error_message_names_an_exception_class() {
        let repl = FILES.iter().find(|(n, _)| *n == "threadsnake/repl.s").unwrap().1;
        let classes: Vec<&str> = repl.lines().filter_map(|l| l.strip_prefix("exn_"))
            .filter_map(|l| l.split('"').nth(1)).collect();
        assert_eq!(classes.len(), 31, "{classes:?}");
        let mut bad = Vec::new();
        let mut checked = 0;
        for (name, text) in FILES.iter().filter(|(n, _)| n.starts_with("threadsnake/")) {
            for (n, line) in text.lines().enumerate() {
                let Some(s) = line.split(".byte \"").nth(1) else { continue };
                let word: String = s.chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
                let is_msg = line.starts_with("e_");
                let looks = ["Error", "Interrupt", "Iteration", "Exit", "Exception"].iter().any(|e| word.ends_with(e))
                    && s[word.len()..].starts_with([':', '"']);
                if is_msg || looks {
                    checked += 1;
                    if !classes.contains(&word.as_str()) || !s[word.len()..].starts_with([':', '"']) {
                        bad.push(format!("{name}:{}: {}", n + 1, line.trim()));
                    }
                }
            }
        }
        assert!(checked > 200, "only {checked} messages");
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }

    #[test]
    fn inverse_gcr_table_matches_the_encoder() {
        let rom = image().unwrap();
        for (i, &n) in GCR62.iter().enumerate() {
            assert_eq!(rom[FF + 0xC900 + n as usize], i as u8, "nibble {n:02X}");
            assert_eq!(rom[FF + 0xC800 + i], n);
        }
    }

    #[test]
    fn boots_to_banner_and_threadsnake_prompt() {
        let mut m = boot();
        run(&mut m, 120);
        let s = screen(&m);
        assert!(shows(&m, "PALIMPSEST"), "{s:#?}");
        assert!(shows(&m, "RAM:   1152K"), "{s:#?}");
        assert!(shows(&m, "ADB:   FIRMWARE $05"), "{s:#?}");
        assert!(s.iter().any(|l| l.starts_with("CLOCK: 20")), "{s:#?}");
        assert!(s.iter().any(|l| l.starts_with(">>> ")), "prompt: {s:#?}");
    }

    /// Text page 2 ($0800-$0BFF) is Threadsnake's direct page and the
    /// bottom of its stack. On a ROM 03 board (the board a 256 KB ROM
    /// fits) $C035 bit 5 clear shadows it into slow RAM at 1 MHz, so
    /// Palimpsest sets it (mailbox #33). The emulated ROM 01 board has no
    /// such bit, so only the register's value can be checked here.
    #[test]
    fn boot_inhibits_text_page_2_shadowing() {
        use crate::cpu::Bus;
        let mut m = boot();
        run(&mut m, 120);
        assert_eq!(m.sys.read(0xC035), 0x28);
        // The effect, on the ROM 03 board a 256 KB ROM gets (mailbox #35):
        // a direct-page write stays in fast RAM...
        let before = m.sys.mem.slow[0x0800];
        m.sys.write(0x00_0800, before ^ 0x5A);
        assert_eq!(m.sys.mem.slow[0x0800], before, "text page 2 shadowed with $C035 = $28");
        // ...and with bit 5 clear it would reach the Mega II's $E0:0800.
        m.sys.write(0x00_C035, 0x08);
        m.sys.write(0x00_0800, 0xA5);
        assert_eq!(m.sys.mem.slow[0x0800], 0xA5, "the ROM 03 board shadows text page 2");
    }

    /// The 128 KB build: Palimpsest without Threadsnake, for ROM 01 boards
    /// (mailbox #35). Its vectors are in place; boot and Y say why there
    /// is no >>>, and leave the monitor running.
    #[test]
    fn the_128k_build_runs_the_monitor_without_threadsnake() {
        let rom = image_128k().unwrap();
        assert_eq!(rom.len(), 0x2_0000);
        let reset = u16::from_le_bytes([rom[0x1_FFFC], rom[0x1_FFFD]]);
        assert_eq!(reset, 0xD000);
        assert_eq!(rom[0x1_C601], 0x20, "Disk II signature byte");
        assert_eq!(rom[0x1_FDED], 0x4C, "COUT entry is a JMP");
        let mut m = Machine::new(rom, 18);
        run(&mut m, 120);
        let s = screen(&m);
        assert!(shows(&m, "PALIMPSEST"), "{s:#?}");
        assert_eq!(s.iter().filter(|l| l.starts_with("THREADSNAKE NEEDS A 256K ROM")).count(), 1, "{s:#?}");
        assert!(s.iter().rev().find(|l| !l.trim().is_empty()).unwrap().starts_with('*'), "{s:#?}");
        type_line(&mut m, "Y");
        let s = screen(&m);
        assert_eq!(s.iter().filter(|l| l.starts_with("THREADSNAKE NEEDS A 256K ROM")).count(), 2, "{s:#?}");
        type_line(&mut m, "300:EA");
        assert_eq!(m.sys.mem.fast[0x300], 0xEA, "the monitor still works");
    }

    /// T6a U1: the names take banks $05 and $06, so the heap starts at
    /// $07: 448K, enough before, is too small now.
    #[test]
    fn a_448k_machine_is_too_small_for_threadsnake() {
        let mut m = Machine::new(image().unwrap(), 7);
        run(&mut m, 120);
        assert!(shows(&m, "THREADSNAKE NEEDS 512K"), "{:#?}", screen(&m));
    }

    #[test]
    fn a_machine_too_small_for_threadsnake_boots_to_the_monitor() {
        let mut m = Machine::new(image().unwrap(), 2);
        run(&mut m, 120);
        let s = screen(&m);
        assert!(shows(&m, "THREADSNAKE NEEDS 512K"), "{s:#?}");
        assert!(s.iter().any(|l| l.starts_with('*')), "{s:#?}");
    }

    /// --ram 256: Y at the monitor must not start Threadsnake on banks
    /// that do not exist (it used to hang running garbage bytecode).
    #[test]
    fn y_on_a_256k_machine_refuses_and_stays_at_the_monitor() {
        let mut m = Machine::new(image().unwrap(), 4);
        run(&mut m, 120);
        type_line(&mut m, "Y");
        let s = screen(&m);
        assert_eq!(s.iter().filter(|l| l.starts_with("THREADSNAKE NEEDS 512K")).count(), 2, "{s:#?}");
        assert!(s.iter().rev().find(|l| !l.trim().is_empty()).unwrap().starts_with('*'), "{s:#?}");
        type_line(&mut m, "300:EA");
        assert_eq!(m.sys.mem.fast[0x300], 0xEA, "the monitor still works");
    }

    /// The monitor's I command counts RAM by writing to the first byte of
    /// each bank; it must put back what was there (the program buffer at
    /// $02:0000, the heap's first object at $05:0000).
    #[test]
    fn the_monitors_ram_count_leaves_memory_as_it_was() {
        use crate::cpu::Bus;
        let mut m = boot();
        run(&mut m, 120);
        type_line(&mut m, "s = 'kept' * 3");
        m.sys.write(0x2_0000, 0x77);
        let heap0: Vec<u8> = (0..8).map(|i| m.sys.read(0x5_0000 + i)).collect();
        type_line(&mut m, "monitor()");
        type_line(&mut m, "I");
        type_line(&mut m, "Y");
        assert_eq!(m.sys.read(0x2_0000), 0x77);
        assert_eq!((0..8).map(|i| m.sys.read(0x5_0000 + i)).collect::<Vec<u8>>(), heap0);
        type_line(&mut m, "s");
        assert_eq!(reply(&m, "s"), ["'keptkeptkept'"]);
    }

    #[test]
    fn monitor_goes_to_the_star_prompt_and_y_comes_back_with_the_variables() {
        let mut m = boot();
        run(&mut m, 120);
        type_line(&mut m, "k = 9");
        type_line(&mut m, "monitor()");
        let s = screen(&m);
        assert!(s.iter().any(|l| l.starts_with('*')), "{s:#?}");
        type_line(&mut m, "Y");
        type_line(&mut m, "k");
        assert_eq!(reply(&m, "k"), ["9"]);
    }

    #[test]
    fn repl_echoes_expressions_but_not_assignments() {
        let mut m = boot();
        run(&mut m, 120);
        type_line(&mut m, "1+2");
        assert_eq!(reply(&m, "1+2"), ["3"]);
        type_line(&mut m, "x = 5");
        assert!(reply(&m, "x = 5").is_empty(), "{:#?}", screen(&m));
        type_line(&mut m, "x * 2");
        assert_eq!(reply(&m, "x * 2"), ["10"]);
        type_line(&mut m, "None");
        assert!(reply(&m, "None").is_empty());
        type_line(&mut m, "'ab' * 2");
        assert_eq!(reply(&m, "'ab' * 2"), ["'abab'"]);
        type_line(&mut m, "\"it's\"");
        assert_eq!(reply(&m, "\"it's\""), ["\"it's\""]);
        type_line(&mut m, "x < 6, 'a'");
        assert_eq!(reply(&m, "x < 6, 'a'"), ["(True, 'a')"]);
    }

    #[test]
    fn repl_continues_a_block_with_dots_until_an_empty_line() {
        let mut m = boot();
        run(&mut m, 120);
        type_line(&mut m, "def sq(n):");
        assert!(screen(&m).iter().any(|l| l.starts_with("... ")), "{:#?}", screen(&m));
        type_line(&mut m, "    return n * n");
        type_line(&mut m, "");
        type_line(&mut m, "sq(7)");
        assert_eq!(reply(&m, "sq(7)"), ["49"]);
        type_line(&mut m, "if sq(2) == 4:");
        type_line(&mut m, "    'four'");
        type_line(&mut m, "");
        let s: Vec<String> = screen(&m).iter().map(|l| l.trim_end().to_string()).collect();
        assert!(s.iter().any(|l| l == "'four'"), "{s:#?}");
    }

    /// U5d (mailbox #21, #23): the REPL goes on (`...`) while brackets or a
    /// triple-quoted string are open, and a blank line inside one doesn't
    /// end the block.
    #[test]
    fn the_repl_continues_inside_brackets_and_triple_quotes() {
        let mut m = boot();
        run(&mut m, 120);
        for l in ["def f(x):", "    \"\"\"Doubles x.", "", "    Returns a number.", "    \"\"\"", "    return x * 2", ""] {
            type_line(&mut m, l);
        }
        type_line(&mut m, "f(21), f.__doc__");
        assert_eq!(reply_text(&m, "f(21), f.__doc__"), "(42, 'Doubles x.\\n\\nReturns a number.\\n')");
        for l in ["max(1,", "  7,", "  3)"] {
            type_line(&mut m, l);
        }
        assert_eq!(reply(&m, "max(1,"), ["...   7,", "...   3)", "7"]);
        for l in ["d = {'a': 1,", "     'b': 2}"] {
            type_line(&mut m, l);
        }
        type_line(&mut m, "sorted(d.items())");
        assert_eq!(reply(&m, "sorted(d.items())"), ["[('a', 1), ('b', 2)]"]);
        for l in ["s = '''one", "", "three'''"] {
            type_line(&mut m, l);
        }
        type_line(&mut m, "s.split('\\n')");
        assert_eq!(reply(&m, "s.split('\\n')"), ["['one', '', 'three']"]);
    }

    /// U5d: the same through the type-ahead queue, as Pythia's agent types
    /// in Keyboard mode: a def with a multi-line docstring.
    #[test]
    fn a_multi_line_def_typed_ahead_runs() {
        use crate::cpu::Bus;
        let mut m = boot();
        run(&mut m, 120);
        let keys = b"def g():\r    '''a\r\r    b'''\r    return 5\r\rg() + len(g.__doc__)\r";
        let mut sent = 0;
        for _ in 0..600 {
            let head = m.sys.read(KEYQ_HEAD as u32);
            let tail = m.sys.read(KEYQ_TAIL as u32);
            while sent < keys.len() && (tail.wrapping_add(1) as u16 % KEYQ_LEN) as u8 != head {
                let t = m.sys.read(KEYQ_TAIL as u32);
                if (t as u16 + 1) % KEYQ_LEN == head as u16 { break; }
                m.sys.write((KEYQ_BUF + t as u16) as u32, keys[sent]);
                m.sys.write(KEYQ_TAIL as u32, ((t as u16 + 1) % KEYQ_LEN) as u8);
                sent += 1;
            }
            m.run_frame();
            // (the reply itself, under its line: the banner's clock can
            // show a '9')
            let lines: Vec<String> = screen(&m).iter().map(|l| l.trim_end().to_string()).collect();
            let done = lines.iter().rposition(|l| l == ">>> g() + len(g.__doc__)")
                .is_some_and(|i| lines.get(i + 1).is_some_and(|n| n == "9"));
            if sent == keys.len() && done { break; }
        }
        assert_eq!(reply(&m, "g() + len(g.__doc__)"), ["9"]);
    }

    /// Keys typed with no Return after them.
    fn type_keys(m: &mut Machine, s: &str) {
        for c in s.bytes() {
            while m.sys.adb.kbd & 0x80 != 0 { m.run_frame(); }
            m.sys.adb.key_down(c);
            m.sys.adb.key_up();
            m.run_frame();
        }
        for _ in 0..10 { m.run_frame(); }
    }

    /// U6b (mailbox #25, #26, #27): Ctrl-C at the prompt throws the
    /// statement away (KeyboardInterrupt, a fresh `>>>`): half-typed, in a
    /// triple, in a block; nothing of it runs, and no Ctrl-C is left for
    /// the next statement to meet. A backslash in a one-line string keeps
    /// its quote from closing it, so `(` there leaves no `...` waiting.
    #[test]
    fn ctrl_c_at_the_prompt_discards_the_statement() {
        let mut m = boot();
        run(&mut m, 120);
        type_keys(&mut m, "y = 5\x03");
        assert!(shows(&m, "KeyboardInterrupt"), "{:#?}", screen(&m));
        type_line(&mut m, "print(y)");
        assert_eq!(reply(&m, "print(y)"), ["NameError: name 'y' is not defined"]);
        type_line(&mut m, "s = '''abc");
        type_keys(&mut m, "def\x03");
        type_line(&mut m, "print(1)");
        assert_eq!(reply(&m, "print(1)"), ["1"]);
        type_line(&mut m, "if True:");
        type_line(&mut m, "    z = 3");
        type_keys(&mut m, "\x03");
        type_line(&mut m, "print(z)");
        assert_eq!(reply(&m, "print(z)"), ["NameError: name 'z' is not defined"]);
        type_line(&mut m, "(");
        type_keys(&mut m, "\x03");
        type_line(&mut m, "print(2)");
        assert_eq!(reply(&m, "print(2)"), ["2"]);
        type_line(&mut m, "x = '\\'('");
        type_line(&mut m, "print(x)");
        assert_eq!(reply(&m, "print(x)"), ["'("]);
        type_line(&mut m, "print(\"a\\\"(\")");
        assert_eq!(reply(&m, "print(\"a\\\"(\")"), ["a\"("]);
    }

    /// U6b: the same Ctrl-C through the type-ahead queue, as Pythia's
    /// agent types it in Keyboard mode: `(`, Return, Ctrl-C, `print(1)`.
    #[test]
    fn ctrl_c_typed_ahead_at_the_prompt_discards_the_statement() {
        use crate::cpu::Bus;
        let mut m = boot();
        run(&mut m, 120);
        let keys = b"(\r\x83print(1)\r";
        for (i, k) in keys.iter().enumerate() {
            m.sys.write((KEYQ_BUF + i as u16) as u32, *k);
        }
        m.sys.write(KEYQ_TAIL as u32, keys.len() as u8);
        run(&mut m, 60);
        assert!(shows(&m, "KeyboardInterrupt"), "{:#?}", screen(&m));
        assert_eq!(reply(&m, "print(1)"), ["1"]);
    }

    /// Mailbox #77: KEYIN takes a queued key, then keeps it only if a
    /// Pythia in slot 4 isn't KILLED, so whoever reads keys (here the
    /// monitor's GETLN), no queued key is taken after a KILL at any of
    /// 1,500 instruction offsets. `300:EA` and a Return queued at `*`.
    fn monitor_kill_sweep(rom: Vec<u8>, from_repl: bool) {
        use crate::slot::pythia::{backend::Echo, Pythia, KILL_KEY};
        use crate::cpu::Bus;
        let mut m = Machine::new(rom, 18);
        run(&mut m, 120);
        if from_repl {
            type_line(&mut m, "monitor()");
        }
        let line = b"300:EA\r";
        for k in 0..1500u32 {
            m.sys.mem.fast[0x300] = 0;
            m.sys.remove_card(4);
            m.sys.insert_card(4, Box::new(Pythia::with_backend(4, Box::new(Echo::default())))).unwrap();
            let tail = m.sys.read(KEYQ_TAIL as u32) as u16;
            for (i, &c) in line.iter().enumerate() {
                m.sys.write((KEYQ_BUF + (tail + i as u16) % 16) as u32, c);
            }
            let head0 = m.sys.read(KEYQ_HEAD as u32) as u16;
            m.sys.write(KEYQ_TAIL as u32, ((tail + line.len() as u16) % 16) as u8);
            for _ in 0..k {
                m.cpu.step(&mut m.sys);
            }
            let taken = (m.sys.read(KEYQ_HEAD as u32) as u16 + 16 - head0) % 16;
            let sel = m.sys.mem.slotromsel;
            m.sys.write(0x00_C02D, sel | 0x10);
            m.sys.write(0x00_C0C9, KILL_KEY);
            m.sys.write(0x00_C02D, sel);
            run(&mut m, 5);
            assert_eq!(m.sys.read(KEYQ_HEAD as u32), m.sys.read(KEYQ_TAIL as u32), "k={k}: the queue is dropped");
            let landed = m.sys.mem.fast[0x300] == 0xEA;
            assert!(!landed || taken == line.len() as u16, "k={k}: {taken} taken, yet the line ran");
            if !landed {
                let sc = screen(&m);
                let typed = sc.iter().rev().find(|l| l.starts_with('*')).unwrap()[1..].trim_end_matches(['`', ' ', '_']).len();
                assert!(typed as u16 <= taken, "k={k}: {taken} taken before the KILL, {typed} landed");
            }
            type_line(&mut m, ""); // (the user's Return ends what was typed)
        }
    }

    #[test]
    fn no_queued_key_reaches_the_monitor_after_kill() {
        monitor_kill_sweep(image().unwrap(), true);
    }

    #[test]
    fn no_queued_key_reaches_the_128k_monitor_after_kill() {
        monitor_kill_sweep(image_128k().unwrap(), false);
    }

    /// Mailbox #77: a card inserted while >>> already waits is looked for
    /// at each key, so its KILL drops the queue too.
    #[test]
    fn a_card_inserted_at_a_waiting_prompt_is_killed_too() {
        use crate::slot::pythia::{backend::Echo, Pythia, KILL_KEY};
        use crate::cpu::Bus;
        let mut m = boot();
        run(&mut m, 120);
        m.sys.insert_card(4, Box::new(Pythia::with_backend(4, Box::new(Echo::default())))).unwrap();
        let sel = m.sys.mem.slotromsel;
        m.sys.write(0x00_C02D, sel | 0x10);
        m.sys.write(0x00_C0C9, KILL_KEY);
        m.sys.write(0x00_C02D, sel);
        for (i, &c) in b"print(6*7)\r".iter().enumerate() {
            m.sys.write(KEYQ_BUF as u32 + i as u32, c);
        }
        m.sys.write(KEYQ_TAIL as u32, 11);
        run(&mut m, 30);
        assert_eq!(m.sys.read(KEYQ_HEAD as u32), m.sys.read(KEYQ_TAIL as u32), "dropped");
        let s = screen(&m);
        assert!(!s.iter().any(|l| l.contains("print") || l.trim() == "42"), "{s:#?}");
    }

    /// Mailbox #71 A3: a generator runs in the dispatch loop, so a
    /// 500-deep `yield from` chain takes no more native stack than a
    /// 5-deep one (the lowest S seen in Threadsnake's banks).
    #[test]
    fn a_deep_yield_from_chain_keeps_the_native_stack_flat() {
        use crate::cpu::Bus;
        let lowest = |depth: u32| -> u16 {
            let mut m = boot();
            run(&mut m, 120);
            for l in ["def c(n):", "    if n:", "        yield from c(n - 1)", "    else:", "        yield 7", ""] {
                type_line(&mut m, l);
            }
            let line = format!("x=list(c({depth}))\r"); // (the queue holds 15)
            for (i, &b) in line.as_bytes().iter().enumerate() {
                m.sys.write(KEYQ_BUF as u32 + i as u32, b);
            }
            m.sys.write(KEYQ_TAIL as u32, line.len() as u8);
            let mut low = u16::MAX;
            for n in 0..20_000_000u32 {
                m.cpu.step(&mut m.sys);
                if (0xFC..=0xFE).contains(&m.cpu.pbr) {
                    low = low.min(m.cpu.s);
                }
                if n % 100_000 == 0 && m.sys.read(KEYQ_HEAD as u32) == m.sys.read(KEYQ_TAIL as u32)
                    && screen(&m).iter().rev().find(|l| l.starts_with(">>>")).is_some_and(|l| l.trim_end_matches(['`', ' ']) == ">>>") {
                    break;
                }
            }
            type_line(&mut m, "x");
            assert_eq!(reply(&m, "x"), ["[7]"], "depth {depth}");
            low
        };
        assert_eq!(lowest(5), lowest(500));
    }

    /// Mailbox #7 T2-a: an error inside a generator finishes it, so the
    /// next resume (at the next prompt) is StopIteration.
    #[test]
    fn a_generator_that_raised_is_finished() {
        let mut m = boot();
        run(&mut m, 120);
        for l in ["def g():", "    yield 1", "    1 // 0", "", "x = g()", "next(x)"] {
            type_line(&mut m, l);
        }
        assert_eq!(reply(&m, "next(x)"), ["1"]);
        type_line(&mut m, "next(x)");
        assert_eq!(reply_text(&m, "next(x)"), "ZeroDivisionError: integer division or modulo by zero");
        type_line(&mut m, "next(x)");
        assert_eq!(reply(&m, "next(x)"), ["StopIteration"]);
    }

    #[test]
    fn a_decorator_line_starts_a_block() {
        let mut m = boot();
        run(&mut m, 120);
        type_line(&mut m, "@print");
        assert!(screen(&m).iter().any(|l| l.starts_with("... ")), "{:#?}", screen(&m));
        type_line(&mut m, "def f(): pass");
        type_line(&mut m, "");
        let s: Vec<String> = screen(&m).iter().map(|l| l.trim_end().to_string()).collect();
        assert!(s.iter().any(|l| l.starts_with("<function f")), "{s:#?}");
    }

    #[test]
    fn an_error_prints_its_line_and_the_repl_goes_on() {
        let mut m = boot();
        run(&mut m, 120);
        type_line(&mut m, "1//0");
        // (40 columns: the line wraps)
        assert_eq!(reply_text(&m, "1//0"), "ZeroDivisionError: integer division or modulo by zero");
        type_line(&mut m, "nope");
        assert_eq!(reply(&m, "nope"), ["NameError: name 'nope' is not defined"]);
        type_line(&mut m, "2+2");
        assert_eq!(reply(&m, "2+2"), ["4"]);
    }

    /// Verification 4: the type-ahead queue (the Pythia agent's path) reaches
    /// the REPL, without the keyboard strobe.
    #[test]
    fn the_type_ahead_queue_reaches_the_repl() {
        use crate::cpu::Bus;
        let mut m = boot();
        run(&mut m, 120);
        for (i, k) in b"6*7\r".iter().enumerate() {
            m.sys.write((KEYQ_BUF + i as u16) as u32, *k);
        }
        m.sys.write(KEYQ_TAIL as u32, 4);
        for _ in 0..30 {
            m.run_frame();
            assert_eq!(m.sys.adb.kbd & 0x80, 0, "keyboard strobe set");
        }
        assert_eq!(reply(&m, "6*7"), ["42"]);
    }

    /// Verification 6: recursion 10,000 deep and an expression 200
    /// brackets deep stop with an error line (201 for the brackets), and
    /// the REPL works afterwards.
    #[test]
    fn deep_recursion_and_deep_brackets_stop_cleanly() {
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        r.load_program("def d(n):\n    if n == 0:\n        return 0\n    return 1 + d(n - 1)\nprint(d(10000))\n").unwrap();
        let out = r.exec("run()", 3000).unwrap();
        assert_eq!(out.text, "RecursionError: maximum recursion depth exceeded\n");
        assert_eq!(r.exec("1+1", 100).unwrap().text, "2\n");
        // CPython allows 200 open brackets at once.
        let deep = |n: usize| format!("x = {}1{}\nprint(x)\n", "(".repeat(n), ")".repeat(n));
        r.load_program(&deep(200)).unwrap();
        // (a budget, not a measure: 298-301 frames after the recursion
        // above since T4's FR_KIND, #17)
        assert_eq!(r.exec("run()", 340).unwrap().text, "1\n");
        r.load_program(&deep(201)).unwrap();
        assert_eq!(r.exec("run()", 300).unwrap().text, "SyntaxError: too many nested parentheses\n");
        assert_eq!(r.exec("3*3", 100).unwrap().text, "9\n");
    }

    #[test]
    fn poke_writes_the_screen_and_peek_reads_the_rom() {
        let mut m = boot();
        run(&mut m, 120);
        type_line(&mut m, "poke(0x0400, 0xC1)");
        assert_eq!(m.sys.mem.slow[0x400], 0xC1);
        assert!(screen(&m)[0].starts_with('A'), "{:#?}", screen(&m));
        type_line(&mut m, "peek(0xFE0000)");
        assert_eq!(reply(&m, "peek(0xFE0000)"), [format!("{}", b'P')]);
        type_line(&mut m, "poke(0x20000, 255)");
        assert_eq!(m.sys.mem.fast[0x2_0000], 255);
        type_line(&mut m, "peek(0x20000) + 1");
        assert_eq!(reply(&m, "peek(0x20000) + 1"), ["256"]);
    }

    /// peek of a soft switch reads that one byte: peek(0xC054) must not
    /// also touch $C055 (PAGE2 on).
    #[test]
    fn peek_reads_exactly_one_byte() {
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        r.m.sys.io_log = Some(Vec::new());
        assert_eq!(r.exec("peek(0xC054) >= 0", 100).unwrap().text, "True\n");
        let log = r.m.sys.io_log.take().unwrap();
        assert!(log.iter().any(|&(a, _, _)| a == 0xC054), "peek(0xC054) read nothing");
        assert!(!log.iter().any(|&(a, _, _)| a == 0xC055), "peek(0xC054) also touched $C055");
    }

    #[test]
    fn peek_and_poke_check_their_arguments() {
        let mut m = boot();
        run(&mut m, 120);
        for (line, err) in [
            ("poke(1)", "TypeError: poke() takes exactly 2 arguments (1 given)"),
            ("peek()", "TypeError: peek() takes from 1 to 2 arguments (0 given)"),
            ("poke(1, 256)", "ValueError: byte must be in range(0, 256)"),
            ("poke(-1, 0)", "ValueError: address must be in range(0, 0x1000000)"),
            ("peek(0x1000000)", "ValueError: address must be in range(0, 0x1000000)"),
            ("peek('a')", "TypeError: 'str' object cannot be interpreted as an integer"),
        ] {
            type_line(&mut m, line);
            assert_eq!(reply_text(&m, line), err, "{line}");
        }
    }

    /// Graphics U4: block poke and peek. poke(address, data) writes a
    /// bytearray's or str's bytes from the address; peek(address, n) is a
    /// new bytearray of the n bytes there. Round trip through fast RAM and
    /// the SHR screen in $E1, and across a bank's end.
    #[test]
    fn block_poke_and_peek_round_trip() {
        for torture in [false, true] {
            let mut r = crate::threadsnake::Repl::boot().unwrap();
            if torture { r.torture(); }
            let out = r.exec("b = bytearray(range(200)); poke(0x6000, b); poke(0x6100, 'hi'); c = peek(0x6000, 200); print(c == b, type(c).__name__, len(peek(0x6000, 0)), peek(0x6100, 2))", 600).unwrap();
            assert_eq!(out.text, "True bytearray 0 bytearray(b'hi')\n", "torture {torture}");
            assert_eq!(&r.m.sys.mem.fast[0x6000..0x60C8], &(0..200u8).collect::<Vec<_>>()[..]);
            assert_eq!(&r.m.sys.mem.fast[0x6100..0x6102], b"hi");
            let out = r.exec("s = bytearray([0x11, 0x22]) * 80; poke(0xE12000, s); print(peek(0xE12000, 160) == s, peek(0xE1209F, 1))", 600).unwrap();
            assert_eq!(out.text, "True bytearray(b'\"')\n");
            assert!(r.m.sys.mem.slow[0x1_2000..0x1_20A0].chunks(2).all(|c| c == [0x11, 0x22]));
            // Across a bank's end: the ROM's $FE:FFFE into $FF.
            let out = r.exec("print(list(peek(0xFEFFFE, 4)) == [peek(0xFEFFFE), peek(0xFEFFFF), peek(0xFF0000), peek(0xFF0001)])", 600).unwrap();
            assert_eq!(out.text, "True\n");
        }
    }

    /// Graphics U4: a block poke or peek touching a protected span is
    /// refused, naming it, before any byte moves (the reference's "don't
    /// poke" list; peek only the I/O page, where a read is a soft switch).
    #[test]
    fn block_poke_refuses_protected_spans_whole() {
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        let before = r.m.sys.mem.fast[0x0..0x2000].to_vec();
        let mid = r.m.sys.mem.fast[0x2_0000..0x2_0010].to_vec();
        for (line, err) in [
            ("poke(0x80, bytearray(4))", "ValueError: poke() refused: $0000-$00FF is the zero page"),
            ("poke(0x60, bytearray(0x100))", "ValueError: poke() refused: $0000-$00FF is the zero page"),
            ("poke(0x3FF, bytearray(2))", "ValueError: poke() refused: $0100-$03FF is the stack and the input line"),
            ("poke(0x7FF, 'ab')", "ValueError: poke() refused: $0800-$1FFF is Threadsnake's registers and stack"),
            ("poke(0xBFFF, bytearray(2))", "ValueError: poke() refused: $C000-$CFFF is the I/O page"),
            ("poke(0xE1C000, bytearray(1))", "ValueError: poke() refused: $C000-$CFFF is the I/O page"),
            ("poke(0x1FFFF, bytearray(2))", "ValueError: poke() refused: banks $02-$04 are Threadsnake's program, compiler and names"),
            ("poke(0x70000, bytearray(1))", "ValueError: poke() refused: banks $05-$DF are Threadsnake's names and heap"),
            ("poke(0xFFFFFF, bytearray(2))", "ValueError: address must be in range(0, 0x1000000)"),
            ("peek(0xC000, 1)", "ValueError: peek() refused: $C000-$CFFF is the I/O page"),
            ("peek(0x6000, -1)", "ValueError: negative count"),
            ("peek(0x6000, 1, 2)", "TypeError: peek() takes from 1 to 2 arguments (3 given)"),
            ("poke(0x6000, [1])", "TypeError: 'list' object cannot be interpreted as an integer"),
        ] {
            assert_eq!(r.exec(line, 200).unwrap().text, format!("{err}\n"), "{line}");
        }
        assert!(r.m.sys.mem.fast[0x80..0x84].iter().zip(&before[0x80..0x84]).all(|(a, b)| a == b), "nothing written in the zero page");
        assert_eq!(r.m.sys.mem.fast[0x2_0000..0x2_0010], mid[..], "nothing written in bank $02");
        // Reads of the rest are allowed: the heap, zero page, the ROM.
        assert_eq!(r.exec("print(len(peek(0x0, 256)), peek(0xFE0000, 1))", 200).unwrap().text, "256 bytearray(b'P')\n");
    }

    /// A screen of noise: every pixel byte from `seed`'s generator, the
    /// SCBs as given.
    fn noise_screen(r: &mut crate::threadsnake::Repl, seed: &mut u32, scb: impl Fn(usize) -> u8) {
        for y in 0..200 { r.m.sys.mem.slow[0x1_9D00 + y] = scb(y); }
        for a in 0..32_000 {
            *seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            r.m.sys.mem.slow[0x1_2000 + a] = (*seed >> 16) as u8;
        }
    }

    /// Graphics U8 (design Part 5): iigs.draw(s, x, y) of a compiled sprite
    /// leaves the screen byte for byte as blit(x, y, w, h, data, key) of
    /// the bytes it was compiled from: random sprites, keyed and plain,
    /// odd byte widths, in 320 and 640, wholly on screen (the compiled
    /// path, counted at sp_run) and off every edge (blit's); a sprite
    /// compiled in 320 drawn on a 640 line; its data mutated after compiling.
    #[test]
    fn iigs_draw_of_a_compiled_sprite_is_blit() {
        for torture in [false, true] {
            let mut r = crate::threadsnake::Repl::boot().unwrap();
            if torture { r.torture(); }
            let b = if torture { 20_000 } else { 600 };
            assert_eq!(r.exec("import iigs; iigs.shr()", b).unwrap().text, "");
            let run = sym("sp_run");
            let mut seed = 0x5EED_0001u32;
            let mut compiled = 0;
            let cases: &[(u8, &[(i32, i32)], &[&str])] = &[
                (0x00, &[(16, 16), (2, 1), (6, 5), (40, 3)], &["None", "0", "5"]),
                (0x80, &[(16, 4), (4, 1), (12, 3)], &["None", "0", "3"]),
            ];
            for &(mode, sizes, keys) in cases {
                let (ppb, width) = if mode == 0 { (2, 320) } else { (4, 640) };
                for &(w, h) in sizes {
                    let n = (w / ppb * h) as usize;
                    let data: Vec<String> = (0..n).map(|_| { seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345); ((seed >> 16) as u8 & if seed & 0x100 != 0 { 0xFF } else { 0x0F }).to_string() }).collect();
                    for key in keys {
                        for y in 0..200 { r.m.sys.mem.slow[0x1_9D00 + y] = mode; }
                        assert_eq!(r.exec("d = bytearray()", b).unwrap().text, "");
                        for part in data.chunks(40) {
                            assert_eq!(r.exec(&format!("d += bytearray([{}])", part.join(", ")), b).unwrap().text, "");
                        }
                        let mk = format!("s = iigs.sprite({w}, {h}, d, {key}); k = {key}");
                        assert_eq!(r.exec(&mk, b).unwrap().text, "", "{mk}");
                        for &(x, y) in &[(0, 0), (8, 4), (width - w, 200 - h), (-ppb, 3), (width - w + ppb, 3), (8, -1), (8, 200 - h + 1), (width + 40, 0)] {
                            noise_screen(&mut r, &mut seed, |_| mode);
                            let before = r.m.sys.mem.slow[0x1_2000..0x1_9D00].to_vec();
                            let mut ran = 0;
                            let o = r.exec_hook(&format!("iigs.draw(s, {x}, {y})"), b, run, &mut |_| ran += 1).unwrap();
                            assert_eq!(o.text, "");
                            let on = x >= 0 && y >= 0 && x + w <= width && y + h <= 200;
                            assert_eq!(ran, on as i32, "the compiled path at ({x}, {y})");
                            compiled += ran;
                            let got = r.m.sys.mem.slow[0x1_2000..0x1_9D00].to_vec();
                            r.m.sys.mem.slow[0x1_2000..0x1_9D00].copy_from_slice(&before);
                            assert_eq!(r.exec(&format!("iigs.blit({x}, {y}, {w}, {h}, d, k)"), b).unwrap().text, "");
                            let want = &r.m.sys.mem.slow[0x1_2000..0x1_9D00];
                            if let Some(i) = (0..32_000).find(|&i| got[i] != want[i]) {
                                panic!("{w}x{h} key {key} mode {mode:02X} at ({x}, {y}): line {} byte {}: {:02X}, blit's {:02X}", i / 160, i % 160, got[i], want[i]);
                            }
                        }
                    }
                }
            }
            assert!(compiled > 30, "{compiled}");
            // a snapshot: the bytearray changed after compiling draws nothing new
            noise_screen(&mut r, &mut seed, |_| 0);
            let before = r.m.sys.mem.slow[0x1_2000..0x1_9D00].to_vec();
            assert_eq!(r.exec("d = bytearray([0x12] * 32); s = iigs.sprite(16, 4, d, 1); d[0] = 0x99; d[5] = 0x11; iigs.draw(s, 4, 4); iigs.draw(s, -2, 198)", b).unwrap().text, "");
            let got = r.m.sys.mem.slow[0x1_2000..0x1_9D00].to_vec();
            r.m.sys.mem.slow[0x1_2000..0x1_9D00].copy_from_slice(&before);
            assert_eq!(r.exec("e = bytearray([0x12] * 32); iigs.blit(4, 4, 16, 4, e, 1); iigs.blit(-2, 198, 16, 4, e, 1)", b).unwrap().text, "");
            assert!(got[..] == r.m.sys.mem.slow[0x1_2000..0x1_9D00], "the mutated source changed the sprite");
            // compiled in 320, drawn where line y is 640: blit's, by line y's mode
            noise_screen(&mut r, &mut seed, |y| if y == 50 { 0x80 } else { 0 });
            let before = r.m.sys.mem.slow[0x1_2000..0x1_9D00].to_vec();
            let mut ran = 0;
            assert_eq!(r.exec_hook("s = iigs.sprite(8, 2, 'abcdefgh', 1); iigs.draw(s, 8, 50)", b, run, &mut |_| ran += 1).unwrap().text, "");
            assert_eq!(ran, 0, "a 640 line: not the 320 code");
            let got = r.m.sys.mem.slow[0x1_2000..0x1_9D00].to_vec();
            r.m.sys.mem.slow[0x1_2000..0x1_9D00].copy_from_slice(&before);
            assert_eq!(r.exec("iigs.blit(8, 50, 8, 2, 'abcdefgh', 1)", b).unwrap().text, "");
            assert!(got[..] == r.m.sys.mem.slow[0x1_2000..0x1_9D00], "after a mode change");
        }
    }

    /// The screen after a masked sprite's draw at (x, y), as blit packs and
    /// clips (line y's mode, clamped to the screen, for every row): each
    /// pixel the data's where its mask pixel isn't 0, the screen's where
    /// it is.
    fn mask_ref(pix: &[u8], scb: &[u8], (x, y, w, h): (i32, i32, i32, i32), data: &[u8], mask: &[u8]) -> Vec<u8> {
        let mut out = pix.to_vec();
        let ppb = if scb[y.clamp(0, 199) as usize] & 0x80 != 0 { 4 } else { 2 };
        let (bits, bw, bx) = (8 / ppb, w / ppb, x.div_euclid(ppb));
        for r in 0..h {
            for c in 0..bw {
                let (sy, sx) = (y + r, bx + c);
                if !(0..200).contains(&sy) || !(0..160).contains(&sx) { continue; }
                let (i, o) = ((r * bw + c) as usize, (sy * 160 + sx) as usize);
                let mut keep = 0u8;
                for f in 0..ppb {
                    let fm = (((1u16 << bits) - 1) << (f * bits)) as u8;
                    if mask[i] & fm == 0 { keep |= fm; }
                }
                out[o] = out[o] & keep | data[i] & !keep;
            }
        }
        out
    }

    /// Graphics U8 (Maddy's alpha, 2026-10-18): iigs.sprite(..., mask=m)
    /// shows a pixel where its mask pixel is nonzero, all 16 colours, as
    /// mask_ref: compiled (wholly on screen) and by blit's rows (off each
    /// edge, and on a line of the other mode), in 320 and 640, under
    /// torture; the mask a snapshot as the data is.
    #[test]
    fn iigs_a_masked_sprite_draws_as_its_reference() {
        for torture in [false, true] {
            let mut r = crate::threadsnake::Repl::boot().unwrap();
            if torture { r.torture(); }
            let b = if torture { 20_000 } else { 600 };
            assert_eq!(r.exec("import iigs; iigs.shr()", b).unwrap().text, "");
            let run = sym("sp_run");
            let mut seed = 0xA1FA_0001u32;
            let mut next = || { seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345); (seed >> 16) as u8 };
            for (mode, w, h) in [(0x00u8, 16, 16), (0x00, 6, 3), (0x80, 16, 4), (0x80, 4, 1)] {
                let (ppb, width) = if mode == 0 { (2, 320) } else { (4, 640) };
                let n = (w / ppb * h) as usize;
                let data: Vec<u8> = (0..n).map(|_| next()).collect();
                let mask: Vec<u8> = (0..n).map(|_| [0x00, 0xFF, 0x0F, 0xF0, 0x30, 0x03, 0x81, next()][(next() & 7) as usize]).collect();
                let lit = |v: &[u8]| v.iter().map(|b| b.to_string()).collect::<Vec<_>>().join(", ");
                for y in 0..200 { r.m.sys.mem.slow[0x1_9D00 + y] = mode; }
                for (name, v) in [("d", &data), ("m", &mask)] {
                    assert_eq!(r.exec(&format!("{name} = bytearray()"), b).unwrap().text, "");
                    for part in v.chunks(40) {
                        assert_eq!(r.exec(&format!("{name} += bytearray([{}])", lit(part)), b).unwrap().text, "");
                    }
                }
                assert_eq!(r.exec(&format!("s = iigs.sprite({w}, {h}, d, mask=m); d[0] ^= 255; m[0] ^= 255"), b).unwrap().text, "");
                for &(x, y, other) in &[(0, 0, false), (8, 4, false), (width - w, 200 - h, false), (-ppb, 3, false), (width - w + ppb, 3, false),
                                        (8, -1, false), (8, 200 - h + 1, false), (8, 50, true)] {
                    let mut scb = vec![mode; 200];
                    if other { scb[50] = mode ^ 0x80; }
                    for (i, v) in scb.iter().enumerate() { r.m.sys.mem.slow[0x1_9D00 + i] = *v; }
                    for a in 0..32_000 { let v = next(); r.m.sys.mem.slow[0x1_2000 + a] = v; }
                    let before = r.m.sys.mem.slow[0x1_2000..0x1_9D00].to_vec();
                    let mut ran = 0;
                    let o = r.exec_hook(&format!("iigs.draw(s, {x}, {y})"), b, run, &mut |_| ran += 1).unwrap();
                    let refused = match (other, mode) {
                        (true, 0) if w % 4 != 0 => Some("ValueError: blit's x and w must be multiples of 4 on a 640 line".to_string()),
                        (true, 0x80) => Some(format!("ValueError: blit's data has {n} bytes; it needs {}", 2 * n)),
                        _ => None,
                    };
                    if let Some(err) = refused {
                        assert!(o.text.ends_with(&format!("{err}\n")), "{}", o.text);
                        assert!(r.m.sys.mem.slow[0x1_2000..0x1_9D00] == before[..]);
                        continue;
                    }
                    assert_eq!(o.text, "", "({x}, {y})");
                    let on = !other && x >= 0 && y >= 0 && x + w <= width && y + h <= 200;
                    assert_eq!(ran, on as i32, "the compiled path at ({x}, {y})");
                    // (line y's mode packs every row, as blit's)
                    let want = mask_ref(&before, &scb, (x, y, w, h), &data, &mask);
                    let got = &r.m.sys.mem.slow[0x1_2000..0x1_9D00];
                    if let Some(i) = (0..32_000).find(|&i| got[i] != want[i]) {
                        panic!("{w}x{h} mode {mode:02X} at ({x}, {y}): line {} byte {}: {:02X}, want {:02X}", i / 160, i % 160, got[i], want[i]);
                    }
                }
            }
            for (line, want) in [
                ("iigs.shr(); iigs.sprite(4, 1, 'ab', 1, 'ab')", "ValueError: sprite takes key or mask, not both"),
                ("iigs.sprite(4, 1, 'ab', mask='a')", "ValueError: sprite's mask has 1 bytes; it needs 2"),
                ("iigs.sprite(4, 1, 'ab', mask=[1, 2])", "TypeError: sprite's mask must be a bytearray or str, not list"),
                ("print(iigs.sprite(4, 1, 'ab', None, None) is not None)", "True"),
            ] {
                let o = r.exec(line, b).unwrap().text;
                assert_eq!(o.lines().last().unwrap_or(""), want, "{line}: {o}");
            }
        }
    }

    /// Graphics U8: what iigs.sprite and iigs.draw refuse, in blit's terms
    /// where they are blit's, and what a sprite is.
    #[test]
    fn iigs_sprite_refusals_and_type() {
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        r.exec("import iigs; iigs.shr()", 600).unwrap();
        for (line, want) in [
            ("s = iigs.sprite(8, 2, 'abcdefgh'); print(type(s).__name__, s is s)", "sprite True"),
            ("print(iigs.sprite(8, 2, 'abcdefgh', key=3) is not None)", "True"),
            ("iigs.sprite(7, 1, 'abcd')", "ValueError: sprite's w must be even on a 320 line"),
            ("iigs.sprite(8, 3, 'abcdefgh')", "ValueError: sprite's data has 8 bytes; it needs 12"),
            ("iigs.sprite(8, 1, [1, 2, 3, 4])", "TypeError: sprite's data must be a bytearray or str, not list"),
            ("iigs.sprite(8, 1, 'abcd', 16)", "ValueError: color must be in range(0, 16)"),
            ("iigs.sprite(-2, 1, 'abcd')", "ValueError: sprite's w and h must be in range(0, 32768)"),
            ("iigs.sprite(320, 200, 'a' * 32000)", "ValueError: sprite is too big to compile"),
            ("iigs.draw('x', 0, 0)", "TypeError: draw's sprite must be a sprite, not str"),
            ("iigs.draw(s, 1, 0)", "ValueError: blit's x and w must be even on a 320 line"),
            ("iigs.draw(s, 0, 0, 0)", "TypeError: draw expected 3 arguments, got 4"),
            ("iigs.draw(s, 'a', 0)", "TypeError: 'str' object cannot be interpreted as an integer"),
            ("iigs.draw(s, 1000, 0); iigs.draw(s, -4000, 5); print('ok')", "ok"),
            ("iigs.shr(640); s4 = iigs.sprite(8, 2, 'abcd', 3); iigs.sprite(8, 1, 'ab', 4)", "ValueError: color must be in range(0, 4)"),
            ("iigs.sprite(6, 1, 'ab')", "ValueError: sprite's w must be a multiple of 4 on a 640 line"),
        ] {
            let o = r.exec(line, 600).unwrap().text;
            assert_eq!(o.lines().last().unwrap_or(""), want, "{line}: {o}");
        }
    }

    /// Graphics U8, reviewer #18.1: the code a sprite compiles to is only
    /// the compiler's templates. The CPU decodes it as it runs (every
    /// instruction from sp_run's jump until the RTL back), and each must be
    /// a template opcode with M = X = 0 (16-bit), the stream contiguous,
    /// ending with the RTL at the code's last byte (sp_cx: its first, sp_cn:
    /// its length).
    #[test]
    fn a_compiled_sprite_runs_only_template_instructions() {
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        r.exec("import iigs; iigs.shr()", 600).unwrap();
        let (run, cx, cn) = (sym("sp_run"), sym("sp_cx"), sym("sp_cn"));
        let rd = |m: &mut crate::machine::Machine, a: u32| crate::cpu::Bus::read(&mut m.sys, a) as u32;
        let mut seed = 7u32;
        let mut total = 0;
        for (mode, w, h, key) in [("320", 16, 16, "0"), ("320", 16, 16, "None"), ("320", 6, 3, "9"), ("320", 2, 1, "None"),
                                  ("640", 16, 4, "1"), ("640", 4, 2, "None"), ("320", 160, 60, "0"),
                                  ("320", 16, 16, "mask=bytearray(range(128))"), ("640", 16, 4, "mask=bytearray(range(16))")] {
            let ppb = if mode == "320" { 2 } else { 4 };
            let n = w / ppb * h;
            let data: Vec<String> = (0..n).map(|_| { seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345); ((seed >> 16) & 0xFF).to_string() }).collect();
            r.load_program(&format!("import iigs\niigs.shr({mode})\ns = iigs.sprite({w}, {h}, bytearray([{}]), {key})\niigs.draw(s, 0, 0)\n", data.join(", "))).unwrap();
            let (mut code, mut len, mut inside, mut trace) = (0u32, 0u32, false, Vec::<(u32, u8, u8)>::new());
            let o = r.exec_hook("run()", 2000, crate::threadsnake::EVERY, &mut |m| {
                let pc = (m.cpu.pbr as u32) << 16 | m.cpu.pc as u32;
                if pc == run {
                    code = rd(m, cx) | rd(m, cx + 1) << 8 | rd(m, cx + 2) << 16;
                    len = rd(m, cn) | rd(m, cn + 1) << 8;
                    inside = true;
                } else if inside && pc >= code && pc < code + len {
                    trace.push((pc, crate::cpu::Bus::read(&mut m.sys, pc), m.cpu.p));
                }
            }).unwrap();
            assert_eq!(o.text, "", "{mode} {w}x{h}");
            assert!(len > 0 && !trace.is_empty(), "{mode} {w}x{h}: never ran");
            let mut at = code;
            for &(pc, op, p) in &trace {
                assert_eq!(pc, at, "{mode} {w}x{h}: an instruction at {pc:06X}, the stream at {at:06X}");
                let size = match op {
                    0xC2 => { assert_eq!(pc, code, "REP only as the prologue"); 2 }
                    0xA9 | 0x29 | 0x09 => 3,
                    0x9F | 0xBF | 0x22 => 4,
                    0x6B => 1,
                    _ => panic!("{mode} {w}x{h}: opcode {op:02X} at {pc:06X} is no template's"),
                };
                if pc != code { assert_eq!(p & 0x30, 0, "{op:02X} at {pc:06X} runs with M or X set"); }
                if op == 0x22 { assert_eq!(rd(&mut r.m, pc + 1) | rd(&mut r.m, pc + 2) << 8 | rd(&mut r.m, pc + 3) << 16, sym("sp_tick_l"), "a JSL to the tick only"); }
                at += size;
            }
            assert_eq!(trace.last().unwrap().1, 0x6B, "ends with its RTL");
            assert_eq!(at, code + len, "the RTL is the code's last byte");
            total += trace.len();
        }
        assert!(total > 1000, "{total}");
    }

    /// Graphics U5: iigs.blit(x, y, w, h, data, key=None) draws a w x h
    /// bitmap packed as line y's mode packs pixels (2 a byte on a 320
    /// line), byte-aligned; key's colour is transparent; clipped at each
    /// edge, and nothing past line 199 (the SCBs follow the pixels).
    #[test]
    fn blit_draws_exact_bytes_with_key_and_clipping() {
        fn row(r: &crate::threadsnake::Repl, y: usize, bx: usize, n: usize) -> Vec<u8> {
            let a = 0x1_2000 + y * 160 + bx;
            r.m.sys.mem.slow[a..a + n].to_vec()
        }
        for torture in [false, true] {
            let mut r = crate::threadsnake::Repl::boot().unwrap();
            if torture { r.torture(); }
            r.exec("import iigs; iigs.shr(320); b = bytearray(range(1, 33))", 600).unwrap();
            let scbs = r.m.sys.mem.slow[0x1_9D00..0x1_9E00].to_vec();
            assert_eq!(r.exec("iigs.blit(10, 20, 8, 8, b)", 300).unwrap().text, "");
            for y in 0..8 {
                assert_eq!(row(&r, 20 + y, 5, 4), (1 + 4 * y as u8..5 + 4 * y as u8).collect::<Vec<_>>(), "row {y}");
            }
            assert_eq!(row(&r, 19, 5, 4), [0; 4]);
            assert_eq!(row(&r, 28, 5, 4), [0; 4]);
            assert_eq!(row(&r, 20, 4, 1), [0]);
            assert_eq!(row(&r, 20, 9, 1), [0]);
            // The key: colour 0 is transparent, nibble by nibble.
            r.exec("iigs.fill(0, 40, 319, 40, 5); iigs.blit(0, 40, 8, 1, bytearray([0x10, 0x02, 0x00, 0x34]), key=0)", 300).unwrap();
            assert_eq!(row(&r, 40, 0, 5), [0x15, 0x52, 0x55, 0x34, 0x55]);
            r.exec("iigs.blit(8, 40, 4, 1, 'xy', 7)", 300).unwrap();
            assert_eq!(row(&r, 40, 4, 2), [0x58, 0x59], "'x' and 'y' are $78 and $79: their 7s show the 5s under them");
            // Clipped: left, right, top, bottom; wholly off draws nothing.
            r.exec("iigs.clear(); iigs.blit(-4, 0, 8, 2, b)", 300).unwrap();
            assert_eq!(row(&r, 0, 0, 3), [3, 4, 0]);
            assert_eq!(row(&r, 1, 0, 2), [7, 8]);
            r.exec("iigs.clear(); iigs.blit(316, 0, 8, 1, b)", 300).unwrap();
            assert_eq!(row(&r, 0, 157, 3), [0, 1, 2]);
            assert_eq!(row(&r, 1, 0, 2), [0, 0], "nothing wraps onto the next line");
            r.exec("iigs.clear(); iigs.blit(0, -1, 8, 2, b)", 300).unwrap();
            assert_eq!(row(&r, 0, 0, 4), [5, 6, 7, 8]);
            r.exec("iigs.clear(); iigs.blit(0, 199, 8, 2, b); iigs.blit(400, 0, 8, 8, b); iigs.blit(0, 300, 8, 8, b); iigs.blit(-100, 0, 8, 8, b)", 300).unwrap();
            assert_eq!(row(&r, 199, 0, 4), [1, 2, 3, 4]);
            assert_eq!(r.m.sys.mem.slow[0x1_9D00..0x1_9E00], scbs[..], "the SCBs untouched");
            assert!(r.m.sys.mem.slow[0x1_2000..0x1_2000 + 199 * 160].iter().all(|&v| v == 0), "only line 199 drawn");
            // 640: four pixels a byte, x and w multiples of 4.
            r.exec("iigs.shr(640); iigs.blit(8, 0, 8, 1, bytearray([0x1B, 0xE4]))", 300).unwrap();
            assert_eq!(row(&r, 0, 2, 2), [0x1B, 0xE4]);
            for (line, err) in [
                ("iigs.blit(2, 0, 8, 1, b)", "ValueError: blit's x and w must be multiples of 4 on a 640 line"),
                ("iigs.shr(320); iigs.blit(1, 0, 8, 1, b)", "ValueError: blit's x and w must be even on a 320 line"),
                ("iigs.blit(0, 0, 7, 1, b)", "ValueError: blit's x and w must be even on a 320 line"),
                ("iigs.blit(0, 0, 8, 9, b)", "ValueError: blit's data has 32 bytes; it needs 36"),
                ("iigs.blit(0, 0, 8, 1, b, key=16)", "ValueError: color must be in range(0, 16)"),
                ("iigs.blit(0, 0, 8, 1, [1, 2, 3, 4])", "TypeError: blit's data must be a bytearray or str, not list"),
                ("iigs.blit(0, 0, -2, 1, b)", "ValueError: blit's w and h must be in range(0, 32768)"),
            ] {
                assert_eq!(r.exec(line, 300).unwrap().text, format!("{err}\n"), "{line}");
            }
        }
    }

    /// Graphics U6: iigs.copy(x0, y0, x1, y1, dx, dy) moves the box with
    /// those corners by (dx, dy): right, left, down and up over itself,
    /// clipped where either end is off the screen.
    #[test]
    fn copy_moves_overlapping_boxes_both_ways() {
        fn shr(r: &crate::threadsnake::Repl) -> Vec<u8> { r.m.sys.mem.slow[0x1_2000..0x1_2000 + 200 * 160].to_vec() }
        // The model: bytes (2 pixels each), the box's columns c0..c1 and
        // rows y0..=y1, moved by bdx bytes and dy rows, read before written.
        fn model(before: &[u8], c0: i32, c1: i32, y0: i32, y1: i32, bdx: i32, dy: i32) -> Vec<u8> {
            let mut after = before.to_vec();
            for y in y0..=y1 {
                for c in c0..c1 {
                    let (ty, tc) = (y + dy, c + bdx);
                    if (0..200).contains(&y) && (0..160).contains(&c) && (0..200).contains(&ty) && (0..160).contains(&tc) {
                        after[(ty * 160 + tc) as usize] = before[(y * 160 + c) as usize];
                    }
                }
            }
            after
        }
        for torture in [false, true] {
            let mut r = crate::threadsnake::Repl::boot().unwrap();
            if torture { r.torture(); }
            r.exec("import iigs; iigs.shr(320)", 600).unwrap();
            // A pattern: every byte different along a row and down the rows.
            r.exec("row = bytearray(range(160)); poke(0xE12000, row * 200)", 600).unwrap();
            for (args, (c0, c1, y0, y1, bdx, dy)) in [
                ("20, 10, 59, 29, 8, 0", (10, 30, 10, 29, 4, 0)),       // right over itself
                ("20, 10, 59, 29, -8, 0", (10, 30, 10, 29, -4, 0)),     // left over itself
                ("20, 10, 59, 29, 0, 5", (10, 30, 10, 29, 0, 5)),       // down over itself
                ("20, 10, 59, 29, 6, -5", (10, 30, 10, 29, 3, -5)),     // up and right
                ("0, 8, 319, 199, 0, -8", (0, 160, 8, 199, 0, -8)),     // a full-width scroll up
                ("300, 190, 319, 199, 16, 8", (150, 160, 190, 199, 8, 8)), // off the right and bottom: clipped
                ("-8, -4, 15, 3, 4, 2", (-4, 8, -4, 3, 2, 2)),          // from off the left and top
                ("59, 29, 20, 10, 8, 0", (10, 30, 10, 29, 4, 0)),       // corners either way round
            ] {
                let before = shr(&r);
                assert_eq!(r.exec(&format!("iigs.copy({args})"), 600).unwrap().text, "", "{args}");
                assert!(shr(&r) == model(&before, c0, c1, y0, y1, bdx, dy), "copy({args}), torture {torture}");
            }
            for (line, err) in [
                ("iigs.copy(1, 0, 8, 0, 0, 1)", "ValueError: copy's x0, x1 + 1 and dx must be even on a 320 line"),
                ("iigs.copy(0, 0, 8, 0, 0, 1)", "ValueError: copy's x0, x1 + 1 and dx must be even on a 320 line"),
                ("iigs.copy(0, 0, 7, 0, 1, 1)", "ValueError: copy's x0, x1 + 1 and dx must be even on a 320 line"),
                ("iigs.copy(0, 0, 7, 0, 0, 5000)", "ValueError: coordinate must be in range(-4096, 4096)"),
            ] {
                assert_eq!(r.exec(line, 300).unwrap().text, format!("{err}\n"), "{line}");
            }
        }
    }

    /// copy in every direction: dx and dy each negative, zero or positive,
    /// in 320 and 640 mode, the box moved over itself and clear of it. The
    /// destination gets the box's bytes exactly and the rest of the source
    /// stays as it was (copy moves, it doesn't erase). Pins the left-and-
    /// diagonal case that landed a byte short (deck MAILBOX #7: p2's sum
    /// carried bdx < 0's wrap into the add of p1).
    #[test]
    fn copy_moves_exactly_in_all_nine_directions_both_modes() {
        fn shr(r: &crate::threadsnake::Repl) -> Vec<u8> { r.m.sys.mem.slow[0x1_2000..0x1_2000 + 200 * 160].to_vec() }
        // A pattern with every byte of a row different and every row
        // shifted, so a move by a byte or a row shows.
        let pattern: Vec<u8> = (0..200 * 160).map(|i| ((i / 160) * 7 + (i % 160) * 3 + 1) as u8).collect();
        let (c0, c1, y0, y1) = (40i32, 60i32, 80i32, 99i32); // 20 bytes by 20 rows
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        for (mode, ppb) in [(320, 2i32), (640, 4)] {
            r.exec(&format!("import iigs; iigs.shr({mode})"), 600).unwrap();
            for (bstep, ystep, kind) in [(3i32, 5i32, "overlapping"), (25, 25, "clear")] {
                for sx in [-1i32, 0, 1] {
                    for sy in [-1i32, 0, 1] {
                        let (bdx, dy) = (sx * bstep, sy * ystep);
                        r.m.sys.mem.slow[0x1_2000..0x1_2000 + 200 * 160].copy_from_slice(&pattern);
                        let mut want = pattern.clone();
                        for y in y0..=y1 {
                            for c in c0..c1 {
                                want[((y + dy) * 160 + c + bdx) as usize] = pattern[(y * 160 + c) as usize];
                            }
                        }
                        let args = format!("{}, {y0}, {}, {y1}, {}, {dy}", c0 * ppb, c1 * ppb - 1, bdx * ppb);
                        assert_eq!(r.exec(&format!("iigs.copy({args})"), 600).unwrap().text, "", "{args}");
                        let got = shr(&r);
                        if got != want {
                            let first = (0..got.len()).find(|&i| got[i] != want[i]).unwrap();
                            panic!("{mode} {kind} copy({args}): first wrong byte at row {} col {}: {:02X}, want {:02X}",
                                first / 160, first % 160, got[first], want[first]);
                        }
                    }
                }
            }
        }
    }

    // ---- iigs.clip (deck MAILBOX #11, #L9: a clip rectangle every
    // drawing native honours as it honours the screen's edge) ----------

    /// iigs.clip's model: a draw with the clip (x0, y0, x1, y1) set is the
    /// same draw without it (`unclipped`, the screen after it) inside the
    /// clip, a pixel at a time in each line's own mode, and the screen as
    /// it was (`before`) everywhere else.
    fn clip_merge(before: &[u8], unclipped: &[u8], scb: &[u8], (x0, y0, x1, y1): (i32, i32, i32, i32)) -> Vec<u8> {
        let mut out = before.to_vec();
        for y in y0.max(0)..=y1.min(199) {
            let m640 = scb[y as usize] & 0x80 != 0;
            for x in x0.max(0)..=x1.min(if m640 { 639 } else { 319 }) {
                let (b, mask) = if m640 {
                    (y as usize * 160 + x as usize / 4, 0xC0u8 >> (2 * (x & 3)))
                } else {
                    (y as usize * 160 + x as usize / 2, if x & 1 == 0 { 0xF0 } else { 0x0F })
                };
                out[b] = out[b] & !mask | unclipped[b] & mask;
            }
        }
        out
    }

    /// iigs.clip(x0, y0, x1, y1) sets the clip (inclusive corners,
    /// intersected with the screen: 0..639 by 0..199, a 320 line's own
    /// width within that) and returns the one before as a tuple;
    /// clip() and clip(None) set the whole screen, (0, 0, 639, 199). An
    /// empty clip is (0, 0, -1, -1). It is the machine's, not a
    /// program's: a reset and a new run (run(): a new sys.modules, so
    /// iigs imported afresh) both set the whole screen; an import of iigs
    /// already imported doesn't.
    #[test]
    fn iigs_clip_sets_returns_and_resets() {
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        let b = 2_000;
        let mut ex = |r: &mut crate::threadsnake::Repl, l: &str| r.exec(l, b).unwrap().text;
        assert_eq!(ex(&mut r, "import iigs; iigs.shr(320); print(iigs.clip())"), "(0, 0, 639, 199)\n");
        assert_eq!(ex(&mut r, "print(iigs.clip(10, 20, 30, 40))"), "(0, 0, 639, 199)\n");
        assert_eq!(ex(&mut r, "print(iigs.clip(-5, -6, 1000, 2000))"), "(10, 20, 30, 40)\n");
        assert_eq!(ex(&mut r, "print(iigs.clip(30, 40, 10, 20))"), "(0, 0, 639, 199)\n", "intersected with the screen");
        assert_eq!(ex(&mut r, "print(iigs.clip(700, 0, 800, 10))"), "(0, 0, -1, -1)\n", "the one before: empty");
        assert_eq!(ex(&mut r, "print(iigs.clip(None))"), "(0, 0, -1, -1)\n", "off the screen: empty");
        assert_eq!(ex(&mut r, "old = iigs.clip(1, 2, 3, 4); print(old, iigs.clip(*old), iigs.clip())"), "(0, 0, 639, 199) (1, 2, 3, 4) (0, 0, 639, 199)\n");
        assert_eq!(ex(&mut r, "print(iigs.clip(-10**6, -10**6, 10**6, True))"), "(0, 0, 639, 199)\n");
        assert_eq!(ex(&mut r, "print(iigs.clip())"), "(0, 0, 639, 1)\n", "past 16 bits: saturated; a bool is an int");
        for (line, err) in [
            ("iigs.clip(1, 2)", "TypeError: clip expected 4 arguments, got 2"),
            ("iigs.clip(1, 2, 3, 4, 5)", "TypeError: clip expected 4 arguments, got 5"),
            ("iigs.clip(1)", "TypeError: clip expected 4 arguments, got 1"),
            ("iigs.clip(1, 2, 3, 'a')", "TypeError: 'str' object cannot be interpreted as an integer"),
        ] {
            assert!(ex(&mut r, &format!("_ = iigs.clip(5, 6, 7, 8); {line}")).ends_with(&format!("{err}\n")), "{line}");
            assert_eq!(ex(&mut r, "print(iigs.clip())"), "(5, 6, 7, 8)\n", "{line}: refused, the clip as it was");
        }
        // an import of iigs already imported keeps it; run() and a reset don't
        assert_eq!(ex(&mut r, "_ = iigs.clip(1, 2, 3, 4); import iigs; print(iigs.clip(1, 2, 3, 4))"), "(1, 2, 3, 4)\n");
        r.load_program("import iigs\nprint(iigs.clip(7, 7, 9, 9))\n").unwrap();
        assert_eq!(ex(&mut r, "run()"), "(0, 0, 639, 199)\n", "a new run");
        r.m.reset();
        r.frames(120);
        crate::cpu::Bus::write(&mut r.m.sys, crate::rom::TS_FLAGS as u32, crate::rom::TS_SERIAL);
        r.sync();
        assert_eq!(ex(&mut r, "import iigs; print(iigs.clip())"), "(0, 0, 639, 199)\n", "after a reset");
    }

    /// Every drawing native honours the clip as it honours the screen's
    /// edge: plot, line, rect, fill, clear (it fills the clip), text_at
    /// (fast, row-loop and byte-wise paths), blit plain, keyed and a
    /// sprite's mask, draw (its code wholly inside the clip; blit's rows
    /// when it straddles an edge), copy (the clip limits where it writes,
    /// never where it reads: a box from outside the clip lands inside it).
    /// Clips at odd and even x in 320, at each pixel of a byte in 640,
    /// a pixel wide, the whole screen and empty, and a 320 screen with 640
    /// lines in the clip. Each screen byte is checked against clip_merge
    /// of the same call unclipped: no pixel outside the clip changes, and
    /// every one inside is the unclipped draw's. The result (text_at's)
    /// and any error are the unclipped call's too.
    #[test]
    fn iigs_clip_every_drawing_native_matches_the_model() {
        fn shr(r: &crate::threadsnake::Repl) -> Vec<u8> { r.m.sys.mem.slow[0x1_2000..0x1_2000 + 200 * 160].to_vec() }
        // (x, w and dx multiples of 4; colours 0-3: right in either mode)
        let calls = [
            "iigs.plot(13, 30, 1); iigs.plot(12, 30, 2); iigs.plot(70, 40, 3); iigs.plot(71, 40, 1); iigs.plot(40, 20, 2); iigs.plot(40, 51, 3)",
            "iigs.line(0, 0, 100, 80, 1)",
            "iigs.line(90, 10, 3, 60, 2)",
            "iigs.rect(5, 10, 90, 60, 3)",
            "iigs.rect(13, 21, 70, 50, 2)",
            "iigs.fill(0, 15, 90, 70, 3)",
            "iigs.fill(20, 25, 30, 30, 1)",
            "iigs.fill(13, 0, 15, 199, 2)",
            "iigs.clear(2)",
            "print(iigs.text_at(0, 18, 'Hello, clip!', 1, 2))",
            "print(iigs.text_at(8, 40, 'aligned', 3))",
            "print(iigs.text_at(9, 30, 'odd x', 3))",
            "print(iigs.text_at(10, 44, 'two\\nlines', 1, 0))",
            "print(iigs.text_at(11, 15, 'tall', 2, 3, bytearray([0xA5]) * (95 * 12)))",
            "iigs.blit(4, 16, 80, 20, b)",
            "iigs.blit(8, 24, 72, 30, b, 3)",
            "iigs.draw(s, 20, 24)",
            "iigs.draw(s, 8, 40)",
            "iigs.draw(m, 60, 46)",
            "iigs.copy(0, 0, 99, 60, 8, 4)",
            "iigs.copy(20, 22, 59, 41, -4, -2)",
            "iigs.copy(100, 100, 139, 139, -80, -70)",
            "iigs.copy(16, 24, 55, 47, 4, 0)",
            "iigs.copy(16, 24, 55, 47, -4, 0)",
            "iigs.fill(0, 0, 10, 10, 7)",
        ];
        // 320 only: colours past 3, x by 2
        let calls320 = [
            "iigs.fill(1, 19, 72, 52, 9)",
            "iigs.blit(6, 18, 70, 36, b, 5)",
            "iigs.copy(10, 30, 61, 49, 2, -6)",
            "iigs.copy(30, 10, 71, 61, -2, 6)",
            "print(iigs.text_at(7, 21, 'seven', 9, 12))",
        ];
        let setup = "b = bytearray(range(256)) * 12; \
                     s = iigs.sprite(16, 8, bytearray(range(64)), 0); \
                     m = iigs.sprite(16, 8, bytearray(range(100, 164)), mask=bytearray([0xF0, 0x0F, 0xFF, 0, 0x30, 0xC3]) * 11)";
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        for (mode, scbs, clips) in [
            ("iigs.shr(320)", "", &["13, 21, 70, 50", "12, 20, 71, 51", "13, 21, 13, 60", "-20, -20, 400, 300", "50, 50, 10, 10"][..]),
            ("iigs.shr(640)", "", &["13, 21, 70, 50", "14, 21, 73, 50", "15, 20, 72, 51", "12, 20, 75, 51", "13, 21, 13, 60", "-3, 5, 2, 9"][..]),
            ("iigs.shr(320)", "_ = [iigs.scb(y, 0x80) for y in range(30, 36)]", &["13, 21, 70, 50", "14, 22, 73, 49"][..]),
        ] {
            assert_eq!(r.exec(&format!("import iigs; {mode}"), 600).unwrap().text, "");
            assert_eq!(r.exec(setup, 2_000).unwrap().text, "");
            let mut all: Vec<&str> = calls.to_vec();
            if !scbs.is_empty() {
                // lines of both modes: the drawings a pixel at a time (each
                // line's mode, as the model's); blit, copy, draw and text_at
                // take the clip's x in the one mode they pack in (line y's)
                assert_eq!(r.exec(scbs, 2_000).unwrap().text, "");
                all.truncate(9);
            } else if mode.contains("320") {
                all.extend(calls320);
            }
            let scb = r.m.sys.mem.slow[0x1_9D00..0x1_9DC8].to_vec();
            for clip in clips {
                let c: Vec<i32> = clip.split(", ").map(|v| v.parse().unwrap()).collect();
                for call in &all {
                    assert_eq!(r.exec(SHR_PATTERN, 2_000).unwrap().text, "");
                    let before = shr(&r);
                    let want_out = r.exec(&format!("_ = iigs.clip(); {call}"), 2_000).unwrap().text;
                    let unclipped = shr(&r);
                    assert_eq!(r.exec(SHR_PATTERN, 2_000).unwrap().text, "");
                    let out = r.exec(&format!("_ = iigs.clip({clip}); {call}"), 2_000).unwrap().text;
                    assert_eq!(r.exec("_ = iigs.clip()", 600).unwrap().text, "");
                    assert_eq!(out, want_out, "{mode} {scbs}: clip({clip}); {call}");
                    let got = shr(&r);
                    let want = clip_merge(&before, &unclipped, &scb, (c[0], c[1], c[2], c[3]));
                    if let Some(i) = (0..32000).find(|&i| got[i] != want[i]) {
                        panic!("{mode} {scbs}: clip({clip}); {call}: first difference at line {}, byte {}: got {:02X}, want {:02X} (before {:02X}, unclipped {:02X})",
                            i / 160, i % 160, got[i], want[i], before[i], unclipped[i]);
                    }
                }
            }
        }
    }

    /// deck MAILBOX #11's case, measured (the gfxprof method: cycles a
    /// pass of a loop, net of the same loop without the body): a 120 x 64
    /// window's chrome (deck.wm paint_frame's 7 parts: 4 edges, the title
    /// bar, its rule, the content) repainted where a 4-pixel strip meets
    /// it, as a drag across a lower window exposes it. Python clipping
    /// (paint_frame's own intersection, a fill per part that meets the
    /// strip; no title text) against iigs.clip (the strip set, the 7 parts
    /// filled whole, the close box and the title drawn, the clip put
    /// back), and against no clipping at all (the whole chrome). Prints
    /// cycles and frames (~46,700 cycles a frame at 2.8 MHz):
    /// `cargo test --release --lib iigs_clip_strip_repaint_cost -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn iigs_clip_strip_repaint_cost() {
        const N: u64 = 40;
        let defs = "import iigs\n\
from iigs import fill, clip, rect, text_at\n\
X, Y, W, H = 60, 50, 120, 64\n\
def py(within):\n    \
    x, y, w, h = X, Y, W, H\n    \
    parts = (((x, y, w, 1), 3), ((x, y + h - 1, w, 1), 3), ((x, y + 1, 1, h - 2), 3), ((x + w - 1, y + 1, 1, h - 2), 3), ((x + 1, y + 1, w - 2, 8), 3), ((x + 1, y + 9, w - 2, 1), 3), ((x + 1, y + 10, w - 2, h - 11), 1))\n    \
    for r, c in parts:\n        \
        px, py, pw, ph = r\n        \
        wx, wy, ww, wh = within\n        \
        if px >= wx + ww or wx >= px + pw or py >= wy + wh or wy >= py + ph:\n            \
            continue\n        \
        if px < wx:\n            \
            pw -= wx - px\n            \
            px = wx\n        \
        if py < wy:\n            \
            ph -= wy - py\n            \
            py = wy\n        \
        if px + pw > wx + ww:\n            \
            pw = wx + ww - px\n        \
        if py + ph > wy + wh:\n            \
            ph = wy + wh - py\n        \
        fill(px, py, px + pw - 1, py + ph - 1, c)\n\
def chrome():\n    \
    x, y, w, h = X, Y, W, H\n    \
    fill(x, y, x + w - 1, y, 3)\n    \
    fill(x, y + h - 1, x + w - 1, y + h - 1, 3)\n    \
    fill(x, y + 1, x, y + h - 2, 3)\n    \
    fill(x + w - 1, y + 1, x + w - 1, y + h - 2, 3)\n    \
    fill(x + 1, y + 1, x + w - 2, y + 8, 3)\n    \
    fill(x + 1, y + 9, x + w - 2, y + 9, 3)\n    \
    fill(x + 1, y + 10, x + w - 2, y + h - 2, 1)\n    \
    rect(x + 3, y + 2, x + 9, y + 8, 1)\n    \
    text_at(x + 14, y + 1, 'A window', 1)\n\
def native(within):\n    \
    wx, wy, ww, wh = within\n    \
    old = clip(wx, wy, wx + ww - 1, wy + wh - 1)\n    \
    chrome()\n    \
    clip(*old)\n\
S = (100, 50, 4, 64)\n";
        let cost = |body: &str| -> u64 {
            let mut r = crate::threadsnake::Repl::boot().unwrap();
            assert_eq!(r.exec("import iigs; iigs.shr(320)", 600).unwrap().text, "");
            r.load_program(&format!("{defs}for i in range({N}):\n    {body}\n")).unwrap();
            let c0 = r.m.cpu.cycles;
            assert_eq!(r.exec("run()", 100_000).unwrap().text, "", "{body}");
            r.m.cpu.cycles - c0
        };
        let base = cost("pass");
        for (what, body) in [("python clipping, 7 parts, no text", "py(S)"), ("iigs.clip, 7 parts + close box + title", "native(S)"),
                             ("no clipping, the whole chrome", "chrome()")] {
            let c = (cost(body) - base) / N;
            eprintln!("{what}: {c} cycles, {:.2} frames", c as f64 / 46_700.0);
        }
    }

    /// rect's xor (deck MAILBOX #13, the drag outline): each pixel of the
    /// outline, once, gets its colour ^ c (c's bits in its byte: a nibble
    /// on a 320 line, 2 bits on a 640 one), in the clip and on the screen.
    #[allow(clippy::too_many_arguments)]
    fn xor_rect_model(pix: &mut [u8], scb: &[u8], (x0, y0, x1, y1): (i32, i32, i32, i32), c: u8, (cx0, cy0, cx1, cy1): (i32, i32, i32, i32)) {
        let (xa, xb, ya, yb) = (x0.min(x1), x0.max(x1), y0.min(y1), y0.max(y1));
        let mut pts = Vec::new();
        for x in xa..=xb {
            pts.push((x, ya));
            if yb != ya { pts.push((x, yb)); }
        }
        for y in ya + 1..yb {
            pts.push((xa, y));
            if xb != xa { pts.push((xb, y)); }
        }
        for (x, y) in pts {
            if !(0..200).contains(&y) || y < cy0 || y > cy1 || x < cx0 || x > cx1 { continue; }
            let row = y as usize * 160;
            if scb[y as usize] & 0x80 != 0 {
                if !(0..640).contains(&x) { continue; }
                pix[row + x as usize / 4] ^= (c & 3) << (6 - 2 * (x & 3));
            } else {
                if !(0..320).contains(&x) { continue; }
                pix[row + x as usize / 2] ^= if x & 1 == 0 { c << 4 } else { c };
            }
        }
    }

    /// iigs.rect(x0, y0, x1, y1, c, xor=True) xors c into the outline's
    /// pixels, each once, so drawing it again puts back every byte: in
    /// 320, 640 and a 320 screen with 640 lines, at odd and even corners,
    /// corners either way round, one row, one column, one pixel, two
    /// columns in a byte, off every edge, with and without a clip at odd
    /// x; the sixth argument positional too. xor=False is rect.
    #[test]
    fn iigs_rect_xor_draws_and_erases_exactly() {
        fn shr(r: &crate::threadsnake::Repl) -> Vec<u8> { r.m.sys.mem.slow[0x1_2000..0x1_2000 + 200 * 160].to_vec() }
        let rects = [(5, 10, 90, 60), (90, 60, 5, 10), (13, 21, 70, 50), (20, 30, 20, 40), (20, 30, 60, 30), (25, 25, 25, 25),
                     (-10, -10, 700, 250), (1, 1, 318, 198), (12, 40, 13, 45), (14, 22, 73, 49), (3, 199, 635, 0)];
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        for (mode, scbs, c) in [("iigs.shr(320)", "", 13u8), ("iigs.shr(640)", "", 3), ("iigs.shr(320)", "_ = [iigs.scb(y, 0x80) for y in range(30, 36)]", 2)] {
            assert_eq!(r.exec(&format!("import iigs; {mode}"), 600).unwrap().text, "");
            if !scbs.is_empty() { assert_eq!(r.exec(scbs, 600).unwrap().text, ""); }
            let scb = r.m.sys.mem.slow[0x1_9D00..0x1_9DC8].to_vec();
            for clip in [(0, 0, 639, 199), (13, 21, 70, 50), (14, 22, 73, 49)] {
                for (k, &(x0, y0, x1, y1)) in rects.iter().enumerate() {
                    assert_eq!(r.exec(SHR_PATTERN, 2_000).unwrap().text, "");
                    let before = shr(&r);
                    let mut want = before.clone();
                    xor_rect_model(&mut want, &scb, (x0, y0, x1, y1), c, clip);
                    let xor = if k % 2 == 0 { "xor=True" } else { "True" };
                    let call = format!("iigs.rect({x0}, {y0}, {x1}, {y1}, {c}, {xor})");
                    let set = format!("_ = iigs.clip({}, {}, {}, {}); ", clip.0, clip.1, clip.2, clip.3);
                    assert_eq!(r.exec(&format!("{set}{call}; _ = iigs.clip()"), 2_000).unwrap().text, "", "{call}");
                    let got = shr(&r);
                    if let Some(i) = (0..32000).find(|&i| got[i] != want[i]) {
                        panic!("{mode} {scbs} clip {clip:?}: {call}: first difference at line {}, byte {}: got {:02X}, want {:02X} (before {:02X})",
                            i / 160, i % 160, got[i], want[i], before[i]);
                    }
                    assert_eq!(r.exec(&format!("{set}{call}; _ = iigs.clip()"), 2_000).unwrap().text, "");
                    let back = shr(&r);
                    if let Some(i) = (0..32000).find(|&i| back[i] != before[i]) {
                        panic!("{mode} {scbs} clip {clip:?}: {call} twice: line {}, byte {} is {:02X}, was {:02X}", i / 160, i % 160, back[i], before[i]);
                    }
                }
            }
            // xor=False is rect
            assert_eq!(r.exec(SHR_PATTERN, 2_000).unwrap().text, "");
            assert_eq!(r.exec("iigs.rect(5, 10, 90, 60, 1)", 600).unwrap().text, "");
            let plain = shr(&r);
            assert_eq!(r.exec(SHR_PATTERN, 2_000).unwrap().text, "");
            assert_eq!(r.exec("iigs.rect(5, 10, 90, 60, 1, xor=False)", 600).unwrap().text, "");
            assert!(shr(&r) == plain, "{mode}: xor=False");
        }
    }

    /// rect's xor= refusals: given twice, another keyword, too many
    /// arguments, a colour a 640 line can't hold (nothing drawn); after
    /// any of them a plain rect is plain (the xor flag never outlives
    /// its call).
    #[test]
    fn iigs_rect_xor_refusals_leave_rect_plain() {
        fn shr(r: &crate::threadsnake::Repl) -> Vec<u8> { r.m.sys.mem.slow[0x1_2000..0x1_2000 + 200 * 160].to_vec() }
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        assert_eq!(r.exec("import iigs; iigs.shr(640)", 600).unwrap().text, "");
        assert_eq!(r.exec("iigs.rect(5, 10, 90, 60, 1)", 600).unwrap().text, "");
        let plain = shr(&r);
        for (line, err) in [
            ("iigs.rect(0, 0, 9, 9, 1, True, xor=True)", "TypeError: rect() got multiple values for argument 'xor'"),
            ("iigs.rect(0, 0, 9, 9, 1, xor=True, key=1)", "TypeError: rect() got an unexpected keyword argument 'key'"),
            ("iigs.rect(0, 0, 9, 9, 1, 2, 3)", "TypeError: rect expected at most 6 arguments, got 7"),
            ("iigs.rect(0, 0, 9, 9, 7, xor=True)", "ValueError: color must be in range(0, 4)"),
            ("iigs.rect(0, 0, 9, 'a', 1, xor=True)", "TypeError: 'str' object cannot be interpreted as an integer"),
        ] {
            assert_eq!(r.exec("iigs.clear()", 600).unwrap().text, "");
            let o = r.exec(line, 600).unwrap().text;
            assert!(o.ends_with(&format!("{err}\n")), "{line}: {o}");
            assert!(shr(&r).iter().all(|&b| b == 0), "{line}: nothing drawn");
            assert_eq!(r.exec("iigs.rect(5, 10, 90, 60, 1); iigs.rect(5, 10, 90, 60, 1)", 600).unwrap().text, "");
            assert!(shr(&r) == plain, "after {line}: rect is plain");
        }
    }

    /// deck #13's case, measured: a 300 x 180 outline drawn and erased (two
    /// xor rects, each a call from Python), cycles a pass net of the empty
    /// loop's (the gfxprof method), in 320 and 640; ~46,700 cycles a frame.
    /// Prints them, and pins each under 52,000 (the measured cost, ~1.04
    /// frames in 320, with a little room), so a slower path shows. The
    /// target was half a frame: each call is ~3,100 cycles before it draws
    /// (~4,600 with xor= by name), a side row ~74 (two read-modify-writes
    /// of slow RAM and the row's mode), a 150-byte row ~3,200.
    #[test]
    fn iigs_rect_xor_drag_outline_cost() {
        const N: u64 = 30;
        for mode in [320, 640] {
            let cost = |body: &str| -> u64 {
                let mut r = crate::threadsnake::Repl::boot().unwrap();
                assert_eq!(r.exec(&format!("import iigs; iigs.shr({mode})"), 600).unwrap().text, "");
                r.load_program(&format!("from iigs import rect\nfor i in range({N}):\n    {body}\n")).unwrap();
                let c0 = r.m.cpu.cycles;
                assert_eq!(r.exec("run()", 100_000).unwrap().text, "", "{body}");
                r.m.cpu.cycles - c0
            };
            let c = (cost("rect(10, 10, 309, 189, 3, xor=True); rect(10, 10, 309, 189, 3, xor=True)") - cost("pass")) / N;
            eprintln!("{mode}: a 300 x 180 outline drawn and erased: {c} cycles, {:.2} frames", c as f64 / 46_700.0);
            assert!(c < 52_000, "{mode}: {c} cycles");
        }
    }

    /// draw's compiled code runs where the sprite is wholly inside the
    /// clip (and on whole bytes, on a line of its mode), and blit's rows
    /// otherwise: the clip changes the path, never the bytes (the model
    /// pins those).
    #[test]
    fn iigs_clip_draw_runs_its_code_only_wholly_inside_the_clip() {
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        assert_eq!(r.exec("import iigs; iigs.shr(320); s = iigs.sprite(16, 8, bytearray(range(64)), 0)", 2_000).unwrap().text, "");
        let run = sym("sp_run");
        for (clip, x, y, compiled) in [("0, 0, 639, 199", 20, 24, true), ("13, 21, 70, 50", 20, 24, true), ("13, 21, 70, 50", 14, 21, true),
                                       ("13, 21, 70, 50", 12, 24, false), ("13, 21, 70, 50", 56, 24, false), ("13, 21, 70, 50", 54, 24, true),
                                       ("13, 21, 71, 50", 56, 24, true), ("13, 21, 71, 50", 58, 24, false), ("12, 21, 71, 50", 12, 24, true),
                                       ("13, 21, 70, 50", 20, 43, true), ("13, 21, 70, 50", 20, 44, false), ("13, 21, 70, 50", 20, 20, false)] {
            let mut hit = false;
            let o = r.exec_hook(&format!("_ = iigs.clip({clip}); iigs.draw(s, {x}, {y}); _ = iigs.clip()"), 2_000, run, &mut |_| hit = true).unwrap();
            assert_eq!(o.text, "");
            assert_eq!(hit, compiled, "clip({clip}); draw(s, {x}, {y})");
        }
    }

    // ---- iigs.text_at, iigs.font, iigs.grab (Maddy, 2026-10-19: the
    // primitives an agent's window manager needs) ----------------------

    /// The built-in font: src/font.txt's 5x7 glyphs (the emulator's own
    /// text font), ' ' to '~', each in columns 1-5 and rows 0-6 of an 8x8
    /// cell, a byte a row, bit 7 the leftmost pixel.
    fn font8() -> Vec<u8> {
        let f = crate::video::Font::load();
        (0x20u8..0x7F).flat_map(|c| (0..8).map(|r| f.row(c, r) << 1).collect::<Vec<_>>()).collect()
    }

    /// text_at's model, a pixel at a time: s's glyphs (font: h = len / 95
    /// rows a glyph, ' '..'~'; any other character is ' ') from (x, y),
    /// packed as line y's mode (clamped to the screen, as blit's), fg where
    /// a glyph's bit is 1 and bg (or nothing) where it's 0, clipped at every
    /// edge; a newline goes down h lines, back to x. Returns x after the
    /// last character.
    #[allow(clippy::too_many_arguments)]
    fn text_model(pix: &mut [u8], scb: &[u8], x: i32, y: i32, s: &[u8], fg: u8, bg: Option<u8>, font: &[u8]) -> i32 {
        let h = (font.len() / 95) as i32;
        let m640 = scb[y.clamp(0, 199) as usize] & 0x80 != 0;
        let put = |pix: &mut [u8], x: i32, y: i32, c: u8| {
            if !(0..200).contains(&y) { return; }
            let row = y as usize * 160;
            if m640 {
                if !(0..640).contains(&x) { return; }
                let (b, sh) = (row + x as usize / 4, 6 - 2 * (x as usize & 3));
                pix[b] = pix[b] & !(3 << sh) | (c & 3) << sh;
            } else {
                if !(0..320).contains(&x) { return; }
                let b = row + x as usize / 2;
                pix[b] = if x & 1 == 0 { pix[b] & 0x0F | c << 4 } else { pix[b] & 0xF0 | c };
            }
        };
        let (mut px, mut py) = (x, y);
        for &c in s {
            if c == b'\n' {
                (px, py) = (x, py + h);
                continue;
            }
            let g = if (0x20..0x7F).contains(&c) { (c - 0x20) as usize } else { 0 };
            for r in 0..h {
                let bits = font[g * h as usize + r as usize];
                for i in 0..8 {
                    if bits & (0x80 >> i) != 0 {
                        put(pix, px + i, py + r, fg);
                    } else if let Some(b) = bg {
                        put(pix, px + i, py + r, b);
                    }
                }
            }
            px += 8;
        }
        px
    }

    /// A Python literal of the bytes s (a str of them).
    fn py_str(s: &[u8]) -> String {
        let mut o = String::from("'");
        for &c in s {
            match c {
                b'\\' => o += "\\\\",
                b'\'' => o += "\\'",
                0x20..=0x7E => o.push(c as char),
                _ => o += &format!("\\x{c:02x}"),
            }
        }
        o + "'"
    }

    /// The SHR pixels and SCBs.
    fn shr_now(r: &crate::threadsnake::Repl) -> (Vec<u8>, Vec<u8>) {
        (r.m.sys.mem.slow[0x1_2000..0x1_9D00].to_vec(), r.m.sys.mem.slow[0x1_9D00..0x1_9DC8].to_vec())
    }

    /// Fill the SHR pixels with a pattern whose every byte along a line
    /// differs (so a transparent cell shows what was there).
    const SHR_PATTERN: &str = "poke(0xE12000, bytearray(range(7, 167)) * 200)";

    /// Run one text_at call (its arguments after x, y, s as written in
    /// `rest`) over the pattern and check the screen and the result,
    /// byte for byte, against text_model.
    #[allow(clippy::too_many_arguments)]
    fn text_case(r: &mut crate::threadsnake::Repl, x: i32, y: i32, s: &[u8], rest: &str, fg: u8, bg: Option<u8>, font: &[u8], budget: u64) {
        assert_eq!(r.exec(SHR_PATTERN, budget).unwrap().text, "");
        let (mut want, scb) = shr_now(r);
        let ret = text_model(&mut want, &scb, x, y, s, fg, bg, font);
        let call = format!("print(iigs.text_at({x}, {y}, {}{rest}))", py_str(s));
        let o = r.exec(&call, budget).unwrap().text;
        assert_eq!(o, format!("{ret}\n"), "{call}");
        let (got, _) = shr_now(r);
        if let Some(i) = (0..32000).find(|&i| got[i] != want[i]) {
            panic!("{call}: first difference at line {}, byte {}: got {:02X}, expected {:02X}", i / 160, i % 160, got[i], want[i]);
        }
    }

    /// iigs.font() is the built-in font, a new bytearray each time (760
    /// bytes: 95 glyphs of 8 rows), so a program can copy and change it.
    #[test]
    fn iigs_font_is_the_built_in_font_as_a_new_bytearray() {
        for torture in [false, true] {
            let mut r = crate::threadsnake::Repl::boot().unwrap();
            if torture { r.torture(); }
            let b = if torture { 12_000 } else { 600 };
            assert_eq!(r.exec("import iigs; f = iigs.font(); print(type(f).__name__, len(f))", b).unwrap().text, "bytearray 760\n");
            let want: Vec<String> = font8().iter().map(|v| v.to_string()).collect();
            assert_eq!(r.exec("print(list(f))", b).unwrap().text, format!("[{}]\n", want.join(", ")));
            assert_eq!(r.exec("f[0] = 255; g = iigs.font(); print(g[0], f is g, f[0])", b).unwrap().text, "0 False 255\n");
            assert!(r.exec("iigs.font(1)", b).unwrap().text.starts_with("TypeError: font"));
        }
    }

    /// iigs.text_at(x, y, s, fg=15, bg=None, font=None): exact bytes for a
    /// known glyph, at whole-byte and odd x, fg and bg, clipped at each
    /// edge, a newline, characters outside ' '..'~', in both modes; it
    /// returns x after the last character.
    #[test]
    fn iigs_text_at_draws_the_font_exactly() {
        let f8 = font8();
        // 'A' (rows $10 $28 $44 $44 $7C $44 $44 $00), fg 15, no bg, on a
        // clear 320 screen at (0, 0): row 4's $7C is pixels 1-5
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        assert_eq!(r.exec("import iigs; iigs.shr(320); print(iigs.text_at(0, 0, 'A'))", 600).unwrap().text, "8\n");
        let row = |r: &crate::threadsnake::Repl, y: usize| r.m.sys.mem.slow[0x1_2000 + y * 160..0x1_2000 + y * 160 + 5].to_vec();
        assert_eq!(row(&r, 0), [0x00, 0x0F, 0x00, 0x00, 0x00]);
        assert_eq!(row(&r, 1), [0x00, 0xF0, 0xF0, 0x00, 0x00]);
        assert_eq!(row(&r, 4), [0x0F, 0xFF, 0xFF, 0x00, 0x00]);
        assert_eq!(row(&r, 7), [0x00; 5]);
        // the same at x = 1, colour 2 on 9: the cell is 9s, shifted a nibble
        assert_eq!(r.exec("print(iigs.text_at(1, 0, 'A', 2, 9))", 600).unwrap().text, "9\n");
        assert_eq!(row(&r, 4), [0x09, 0x22, 0x22, 0x29, 0x90]);
        assert_eq!(row(&r, 7), [0x09, 0x99, 0x99, 0x99, 0x90]);
        for torture in [false, true] {
            let mut r = crate::threadsnake::Repl::boot().unwrap();
            if torture { r.torture(); }
            let b = if torture { 12_000 } else { 600 };
            assert_eq!(r.exec("import iigs; iigs.shr(320)", b).unwrap().text, "");
            let cases: &[(i32, i32, &[u8], &str, u8, Option<u8>)] = &[
                (0, 0, b"Hello, world!", "", 15, None),
                (10, 20, b"Hi!", ", 9, 2", 9, Some(2)),
                (11, 20, b"odd x", ", fg=3", 3, None),
                (13, 21, b"two\nlines", ", 5, bg=0", 5, Some(0)),
                (-3, 5, b"left", ", 1, 4", 1, Some(4)),
                (-13, 5, b"lefter", ", 1", 1, None),
                (300, 5, b"right", ", 2, 6", 2, Some(6)),
                (315, 5, b"right", ", bg=7", 15, Some(7)),
                (100, -4, b"top", ", 7, 1", 7, Some(1)),
                (100, -9, b"gone\nback", ", 7, 1", 7, Some(1)),
                (101, 196, b"bottom", ", 7", 7, None),
                (-200, -200, b"far off", ", 1, 1", 1, Some(1)),
                (40, 50, b"\x01\x7f\xe9|~ {}", ", 12, 3", 12, Some(3)),
                (0, 100, &[b'W'; 80], ", 4, 5", 4, Some(5)),
                (318, 150, b"a\nb\nc", ", 8, 10", 8, Some(10)),
            ];
            for &(x, y, s, rest, fg, bg) in cases {
                text_case(&mut r, x, y, s, rest, fg, bg, &f8, b);
            }
            // a 640 line in the cell: line y's mode decides, as blit's
            assert_eq!(r.exec("iigs.scb(53, 0x80)", b).unwrap().text, "");
            text_case(&mut r, 20, 50, b"mixed", ", 6, 1", 6, Some(1), &f8, b);
            // 640: four pixels a byte; a default fg is 3 there
            assert_eq!(r.exec("iigs.shr(640)", b).unwrap().text, "");
            let cases: &[(i32, i32, &[u8], &str, u8, Option<u8>)] = &[
                (0, 0, b"Hello, world!", "", 3, None),
                (4, 8, b"Hi", ", 1, 2", 1, Some(2)),
                (5, 8, b"odd", ", 2", 2, None),
                (6, 9, b"six\nseven", ", 3, 0", 3, Some(0)),
                (7, 9, b"seven", ", 1, 3", 1, Some(3)),
                (-5, 30, b"left", ", 2, 1", 2, Some(1)),
                (630, 30, b"right", ", 2, 1", 2, Some(1)),
                (100, 195, b"bottom", ", 1, 0", 1, Some(0)),
                (0, 100, &[b'M'; 80], ", 2, 1", 2, Some(1)),
            ];
            for &(x, y, s, rest, fg, bg) in cases {
                text_case(&mut r, x, y, s, rest, fg, bg, &f8, b);
            }
        }
    }

    /// text_at(font=...): a str or bytearray of 95 glyphs of h rows (h =
    /// len // 95), read at the call; a 12-tall font draws its exact bytes,
    /// and a newline goes down 12; font=iigs.font() is the default; a length
    /// that isn't a whole number of glyphs is refused, nothing drawn.
    #[test]
    fn iigs_text_at_takes_a_custom_font() {
        let f12: Vec<u8> = (0..95 * 12).map(|i| (i * 37 + i / 12 * 11 + 5) as u8).collect();
        let f12s: Vec<String> = f12.iter().map(|v| v.to_string()).collect();
        for torture in [false, true] {
            let mut r = crate::threadsnake::Repl::boot().unwrap();
            if torture { r.torture(); }
            let b = if torture { 12_000 } else { 600 };
            r.load_program(&format!("import iigs\nf12 = bytearray([{}])\n", f12s.join(", "))).unwrap();
            assert_eq!(r.exec("run()", b).unwrap().text, "");
            assert_eq!(r.exec("iigs.shr(320)", b).unwrap().text, "");
            text_case(&mut r, 9, 30, b"Tall\nfont!", ", 6, 1, f12", 6, Some(1), &f12, b);
            text_case(&mut r, 4, 190, b"edge", ", font=f12, fg=2", 2, None, &f12, b);
            // a str font: its characters' bytes
            assert_eq!(r.exec("s12 = ''.join([chr(c) for c in f12])", b).unwrap().text, "");
            text_case(&mut r, 21, 3, b"str font", ", 3, None, s12", 3, None, &f12, b);
            // font=iigs.font() is the default, byte for byte
            let f8 = font8();
            text_case(&mut r, 3, 60, b"Same as default", ", 11, 2, iigs.font()", 11, Some(2), &f8, b);
            assert_eq!(r.exec("iigs.shr(640)", b).unwrap().text, "");
            text_case(&mut r, 6, 60, b"Tall 640", ", 1, 2, font=f12", 1, Some(2), &f12, b);
            // refused: nothing drawn
            assert_eq!(r.exec(SHR_PATTERN, b).unwrap().text, "");
            let (before, _) = shr_now(&r);
            for (line, err) in [
                ("iigs.text_at(0, 0, 'x', font=bytearray(96))", "ValueError: text_at's font has 96 bytes; it needs a multiple of 95"),
                ("iigs.text_at(0, 0, 'x', font='')", "ValueError: text_at's font has 0 bytes; it needs a multiple of 95"),
                ("iigs.text_at(0, 0, 'x', font=[0] * 95)", "TypeError: text_at's font must be a bytearray or str, not list"),
            ] {
                assert_eq!(r.exec(line, b).unwrap().text, format!("{err}\n"), "{line}");
            }
            assert!(shr_now(&r).0 == before, "a refused call drew nothing");
        }
    }

    /// The window manager's text (lead, 2026-10-19): every x mod 4, both
    /// modes, fonts of 8, 12 and 16 rows, opaque and transparent, byte for
    /// byte as the pixel model (the byte-wise path's own pin), whole cells
    /// on the screen (the fast runs) and over its edges.
    #[test]
    fn iigs_text_at_any_x_and_height_matches_the_model() {
        let f8 = font8();
        let f12: Vec<u8> = (0..95 * 12).map(|i| (i * 37 + i / 12 * 11 + 5) as u8).collect();
        let f16: Vec<u8> = (0..95 * 16).map(|i| (i * 91 + i / 16 * 7 + 3) as u8).collect();
        let list = |f: &[u8]| f.iter().map(|v| v.to_string()).collect::<Vec<_>>().join(", ");
        for torture in [false, true] {
            let mut r = crate::threadsnake::Repl::boot().unwrap();
            if torture { r.torture(); }
            let b = if torture { 12_000 } else { 600 };
            r.load_program(&format!("import iigs\nf12 = bytearray([{}])\nf16 = bytearray([{}])\n", list(&f12), list(&f16))).unwrap();
            assert_eq!(r.exec("run()", 20 * b).unwrap().text, "");
            for mode in [320, 640] {
                assert_eq!(r.exec(&format!("iigs.shr({mode})"), b).unwrap().text, "");
                let (fg, bg) = if mode == 320 { (13u8, 4u8) } else { (2, 1) };
                for (font, name) in [(&f8, "None"), (&f12, "f12"), (&f16, "f16")] {
                    let xs: &[i32] = if torture { &[41, 302] } else { &[40, 41, 42, 43, -3, mode as i32 - 13] };
                    for &x in xs {
                        for opaque in [false, true] {
                            let (rest, bgv) = if opaque { (format!(", {fg}, {bg}, {name}"), Some(bg)) } else { (format!(", {fg}, font={name}"), None) };
                            text_case(&mut r, x, 30, b"Win 1!\n~menu", &rest, fg, bgv, font, b);
                        }
                    }
                }
                text_case(&mut r, 7, 190, b"low", ", 1, 0, f16", 1, Some(0), &f16, b);
            }
        }
    }

    /// text_at's refusals: its arguments' types and ranges, the colours on
    /// a 640 line; nothing drawn.
    #[test]
    fn iigs_text_at_refuses_bad_arguments() {
        for torture in [false, true] {
            let mut r = crate::threadsnake::Repl::boot().unwrap();
            if torture { r.torture(); }
            let b = if torture { 12_000 } else { 600 };
            assert_eq!(r.exec("import iigs; iigs.shr(320); iigs.scb(100, 0x80)", b).unwrap().text, "");
            assert_eq!(r.exec(SHR_PATTERN, b).unwrap().text, "");
            let (before, _) = shr_now(&r);
            for (line, err) in [
                ("iigs.text_at(0, 0, 5)", "TypeError: text_at's s must be a str or bytearray, not int"),
                ("iigs.text_at(0, 0, 'x', 16)", "ValueError: color must be in range(0, 16)"),
                ("iigs.text_at(0, 0, 'x', -1)", "ValueError: color must be in range(0, 16)"),
                ("iigs.text_at(0, 0, 'x', 1, 16)", "ValueError: color must be in range(0, 16)"),
                ("iigs.text_at(0, 100, 'x', 4)", "ValueError: color must be in range(0, 4)"),
                ("iigs.text_at(0, 100, 'x', 1, bg=4)", "ValueError: color must be in range(0, 4)"),
                ("iigs.text_at(0, 0, 'x', 'a')", "TypeError: 'str' object cannot be interpreted as an integer"),
                ("iigs.text_at('a', 0, 'x')", "TypeError: 'str' object cannot be interpreted as an integer"),
                ("iigs.text_at(0, 0, 'x', 1, fg=2)", "TypeError: text_at() got multiple values for argument 'fg'"),
                ("iigs.text_at(0, 0, 'x', colour=2)", "TypeError: text_at() got an unexpected keyword argument 'colour'"),
                ("iigs.text_at(0, 0)", "TypeError: text_at expected at least 3 arguments, got 2"),
                ("iigs.text_at(0, 0, 'x', 1, 2, None, 4)", "TypeError: text_at expected at most 6 arguments, got 7"),
            ] {
                assert_eq!(r.exec(line, b).unwrap().text, format!("{err}\n"), "{line}");
            }
            assert!(shr_now(&r).0 == before, "a refused call drew nothing");
            // a bytearray's characters draw as a str's
            assert_eq!(r.exec("print(iigs.text_at(0, 0, bytearray('ok'), bg=0) == iigs.text_at(0, 10, 'ok', bg=0))", b).unwrap().text, "True\n");
            assert_eq!(r.m.sys.mem.slow[0x1_2000..0x1_2000 + 8 * 160][..8], r.m.sys.mem.slow[0x1_2000 + 10 * 160..0x1_2000 + 10 * 160 + 8]);
            // an empty s draws nothing and returns x; a huge x comes back
            // whole, plus 8 a character
            assert_eq!(r.exec("print(iigs.text_at(7, 0, ''), iigs.text_at(10**6, 0, 'ab'), iigs.text_at(0, 0, 'ab\\ncde'))", b).unwrap().text, "7 1000016 24\n");
        }
    }

    /// The bytes of the bytearray at `addr` (id()'s): its length at +4, its
    /// data a str at +8, whose bytes start at +6.
    fn bytes_of(r: &mut crate::threadsnake::Repl, addr: u32) -> Vec<u8> {
        let mut rd = |a: u32| crate::cpu::Bus::read(&mut r.m.sys, a);
        let n = rd(addr + 4) as u32 | (rd(addr + 5) as u32) << 8;
        if n == 0 { return Vec::new(); }
        let d = rd(addr + 8) as u32 | (rd(addr + 9) as u32) << 8 | (rd(addr + 10) as u32) << 16;
        (0..n).map(|i| rd(d + 6 + i)).collect()
    }

    /// iigs.grab(x, y, w, h): the box's SHR bytes, packed as blit takes them
    /// (whole bytes, line y's mode), what's off the screen 0; blit puts
    /// them back exactly (save-under), at several places in both modes.
    #[test]
    fn iigs_grab_is_blits_inverse() {
        // the model: rows y.., byte columns x / ppb.., 0 off the screen
        fn model(pix: &[u8], bx: i32, y: i32, bw: i32, h: i32) -> Vec<u8> {
            let mut o = Vec::new();
            for r in y..y + h {
                for c in bx..bx + bw {
                    o.push(if (0..200).contains(&r) && (0..160).contains(&c) { pix[(r * 160 + c) as usize] } else { 0 });
                }
            }
            o
        }
        for torture in [false, true] {
            let mut r = crate::threadsnake::Repl::boot().unwrap();
            if torture { r.torture(); }
            let b = if torture { 12_000 } else { 600 };
            for (mode, ppb) in [(320, 2), (640, 4)] {
                assert_eq!(r.exec(&format!("import iigs; iigs.shr({mode})"), b).unwrap().text, "");
                for (x, y, w, h) in [(10 * ppb / 2, 20, 4 * ppb, 4), (0, 0, mode, 200), (-2 * ppb, -2, 8 * ppb, 6),
                                     (mode - 4 * ppb, 196, 8 * ppb, 8), (2 * ppb, 3, ppb, 1), (0, 0, 0, 5), (-4000 * ppb / 2, 300, 4 * ppb, 2)] {
                    assert_eq!(r.exec(SHR_PATTERN, b).unwrap().text, "");
                    let (pix, _) = shr_now(&r);
                    let want = model(&pix, x / ppb, y, w / ppb, h);
                    let o = r.exec(&format!("g = iigs.grab({x}, {y}, {w}, {h}); print(type(g).__name__, len(g), id(g))"), b).unwrap().text;
                    let words: Vec<&str> = o.split_whitespace().collect();
                    assert_eq!(words[..2], ["bytearray", &want.len().to_string()], "grab({x}, {y}, {w}, {h}) in {mode}: {o}");
                    assert_eq!(bytes_of(&mut r, words[2].parse().unwrap()), want, "grab({x}, {y}, {w}, {h}) in {mode}");
                    // the round trip leaves the screen as it was
                    assert_eq!(r.exec(&format!("iigs.blit({x}, {y}, {w}, {h}, g)"), b).unwrap().text, "");
                    assert!(shr_now(&r).0 == pix, "blit(grab()) changed the screen: ({x}, {y}, {w}, {h}) in {mode}");
                    // and puts the box back on a cleared screen
                    assert_eq!(r.exec(&format!("iigs.clear(0); iigs.blit({x}, {y}, {w}, {h}, g)"), b).unwrap().text, "");
                    let (after, _) = shr_now(&r);
                    for (i, (&a, &p)) in after.iter().zip(&pix).enumerate() {
                        let (row, col) = ((i / 160) as i32, (i % 160) as i32);
                        let inside = (y..y + h).contains(&row) && (x / ppb..(x + w) / ppb).contains(&col);
                        assert_eq!(a, if inside { p } else { 0 }, "({x}, {y}, {w}, {h}) in {mode}: line {row}, byte {col}");
                    }
                }
            }
            for (line, err) in [
                ("iigs.grab(2, 0, 8, 1)", "ValueError: grab's x and w must be multiples of 4 on a 640 line"),
                ("iigs.grab(0, 0, 6, 1)", "ValueError: grab's x and w must be multiples of 4 on a 640 line"),
                ("iigs.shr(320); iigs.grab(1, 0, 8, 1)", "ValueError: grab's x and w must be even on a 320 line"),
                ("iigs.grab(0, 0, 7, 1)", "ValueError: grab's x and w must be even on a 320 line"),
                ("iigs.grab(0, 0, -2, 1)", "ValueError: grab's w and h must be in range(0, 32768)"),
                ("iigs.grab(0, 0, 2, 32768)", "ValueError: grab's w and h must be in range(0, 32768)"),
                ("iigs.grab(0, 0, 'a', 1)", "TypeError: 'str' object cannot be interpreted as an integer"),
                ("iigs.grab(0, 0, 2)", "TypeError: grab expected 4 arguments, got 3"),
                ("iigs.grab(0, 0, 32766, 32767)", "MemoryError"),
            ] {
                assert_eq!(r.exec(line, b).unwrap().text, format!("{err}\n"), "{line}");
            }
        }
    }

    /// The text_at cost target (Maddy, 2026-10-19: about a frame, <= ~40,000
    /// cycles): 80 characters at a whole-byte x, the native's own cycles
    /// (entry to its end, the arguments included), in 640 (all 80 drawn)
    /// and 320 (40 drawn, the rest clipped), transparent and opaque.
    #[test]
    fn iigs_text_at_costs_about_a_frame() {
        let line = "W".repeat(80);
        let mut bad = Vec::new();
        for (mode, call, most) in [
            (640, format!("iigs.text_at(0, 0, '{line}', 1)"), 40_000),
            (640, format!("iigs.text_at(0, 0, '{line}', 1, 2)"), 40_000),
            (320, format!("iigs.text_at(0, 0, '{line}', 1)"), 40_000),
            (320, format!("iigs.text_at(0, 0, '{line}', 1, 2)"), 40_000),
        ] {
            let c = text_at_cycles(mode, &call);
            eprintln!("{mode}: {call:.40}...: {c} cycles");
            if c > most { bad.push(format!("{call}: {c} cycles, over {most}")); }
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }

    /// The window manager's cases (lead, 2026-10-19): text at any x, and
    /// fonts of any height, cost at most about twice the whole-byte 8-row
    /// path's per row: 40 'W's at x = 1 (320) and x = 1-3 (640) against
    /// x = 0; 12- and 16-row fonts (every row lit) at x = 0 and 1 against
    /// the 8-row font's cost scaled by h / 8. Opaque and transparent.
    /// Measured (2026-10-19): transparent 1.4-1.7x (640 at x = 3, every
    /// row's last 3 pixels lit: 2.15x); opaque 320 at an odd x 2.2x, its
    /// first and last bytes shared with what's beside the cell; opaque 640
    /// off a whole byte 2.7x, against an unrolled path of one store a row.
    /// The bounds (tenths): 2.2 transparent, 2.3 opaque 320, 2.9 opaque
    /// 640 off a byte; 2 for any height at a whole byte.
    #[test]
    fn iigs_text_at_any_x_and_height_cost_about_twice_the_fast_path() {
        let w = "W".repeat(40);
        let mut bad = Vec::new();
        for (mode, xs) in [(320, &[1][..]), (640, &[1, 2, 3][..])] {
            for bg in ["", ", 2"] {
                let k = if bg.is_empty() { 22 } else if mode == 320 { 23 } else { 29 };
                let base = text_at_cycles(mode, &format!("x = iigs.text_at(0, 0, '{w}', 1{bg})"));
                eprintln!("{mode} bg '{bg}': x = 0: {base} cycles");
                for &x in xs {
                    let c = text_at_cycles(mode, &format!("x = iigs.text_at({x}, 0, '{w}', 1{bg})"));
                    eprintln!("{mode} bg '{bg}': x = {x}: {c} cycles, {:.2}x", c as f64 / base as f64);
                    if c * 10 > k * base { bad.push(format!("{mode}, x = {x}, bg '{bg}': {c} cycles, over {k}/10 x {base}")); }
                }
                for h in [12u64, 16] {
                    for x in [0, 1] {
                        let call = format!("f = bytearray([0x7E]) * {}; x = iigs.text_at({x}, 0, '{w}', 1{bg}, font=f)", 95 * h);
                        let c = text_at_cycles(mode, &call);
                        let most = if x == 0 { 20 } else { k } * base * h / 80;
                        eprintln!("{mode} bg '{bg}': {h} rows, x = {x}: {c} cycles, {:.2}x the 8-row path scaled", c as f64 * 8.0 / (base * h) as f64);
                        if c > most { bad.push(format!("{mode}, {h} rows, x = {x}, bg '{bg}': {c} cycles, over {most}")); }
                    }
                }
            }
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }

    /// text_at's own cycles for `call` (a line at the prompt) on a fresh
    /// machine in `mode`: from its entry to tx_end.
    fn text_at_cycles(mode: u32, call: &str) -> u64 {
        let (entry, end) = (sym("tx_text"), sym("tx_end"));
        {
            let mut r = crate::threadsnake::Repl::boot().unwrap();
            assert_eq!(r.exec(&format!("import iigs; iigs.shr({mode})"), 600).unwrap().text, "");
            let (mut c0, mut c) = (None, None);
            let o = r.exec_hook(call, 600, crate::threadsnake::EVERY, &mut |m| {
                let pc = (m.cpu.pbr as u32) << 16 | m.cpu.pc as u32;
                if pc == entry { c0 = Some(m.cpu.cycles); }
                if pc == end && c.is_none() { c = Some(m.cpu.cycles - c0.unwrap()); }
            }).unwrap();
            c.unwrap_or_else(|| panic!("{call}: tx_end not reached: {:?}", o.text))
        }
    }

    /// Graphics U7: the acceptance demo, examples/sprites.py (8 balls by
    /// blit over a palette-streamed starfield, paced by vbl, timed by
    /// ticks) runs to its end at a steady rate: every update the same
    /// whole number of frames, and that number at most 2 (30 a second,
    /// since the balls are compiled sprites: lead's last unit).
    #[test]
    fn the_sprite_demo_runs_steady() {
        let src = include_str!("../examples/sprites.py").replace("UPDATES = 600 ", "UPDATES = 300 ");
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        r.load_program(&src).unwrap();
        let out = r.exec("run()", 3000).unwrap();
        let words: Vec<&str> = out.text.split_whitespace().collect();
        assert_eq!(words.get(1..3), Some(&["updates", "in"][..]), "{}", out.text);
        let (n, t): (u64, u64) = (words[0].parse().unwrap(), words[3].parse().unwrap());
        assert_eq!(n, 300, "{}", out.text);
        assert!(t % n == 0 && t / n <= 2, "steady, 2 frames an update at most: {}", out.text);
    }

    /// Graphics C4: fill's rows paint their ragged end bytes alone (keep
    /// the other pixels, set the span's) around the whole-byte middle.
    /// Every (x0 mod 4, x1 mod 4), in 320 and 640, on a pair of lines of
    /// different modes, and clipped at both sides: byte for byte what a
    /// pixel model says.
    #[test]
    fn fill_paints_ragged_ends_byte_exact_in_both_modes() {
        fn model(scb640: [bool; 2], x0: i32, x1: i32, c: u8) -> Vec<u8> {
            let mut out = vec![0u8; 320];
            for (row, &w) in scb640.iter().enumerate() {
                let (ppb, bits, width) = if w { (4, 2, 640) } else { (2, 4, 320) };
                for x in x0.max(0)..=x1.min(width - 1) {
                    let b = row * 160 + (x / ppb) as usize;
                    let shift = (ppb - 1 - x % ppb) * bits;
                    out[b] |= c << shift;
                }
            }
            out
        }
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        r.exec("import iigs; iigs.shr(320)", 600).unwrap();
        for scbs in [[false, false], [true, true], [false, true]] {
            r.exec(&format!("iigs.scb(5, {}); iigs.scb(6, {})", if scbs[0] { 0x80 } else { 0 }, if scbs[1] { 0x80 } else { 0 }), 300).unwrap();
            let c = 2u8;
            for x0 in [-3, 8, 9, 10, 11, 317, 637] {
                for d in 0..13 {
                    let x1 = x0 + d;
                    r.exec(&format!("iigs.clear(); iigs.fill({x0}, 5, {x1}, 6, {c})"), 300).unwrap();
                    let got = r.m.sys.mem.slow[0x1_2000 + 5 * 160..0x1_2000 + 7 * 160].to_vec();
                    assert!(got == model(scbs, x0, x1, c), "fill({x0}, 5, {x1}, 6, {c}) on lines {scbs:?}");
                }
            }
        }
    }

    /// Cycles one `x = expr` costs, less `x = 0`'s, over `n` turns of a
    /// for loop after `setup` (a program: run()), between two id() calls.
    fn attr_cost(setup: &str, expr: &str) -> u64 {
        let n = 200u64;
        let entry = sym("bi_id");
        let mut cycles = |body: &str| {
            let mut r = crate::threadsnake::Repl::boot().unwrap();
            r.load_program(&format!("{setup}\nid(1)\nfor i in range({n}):\n    x = {body}\nid(2)\n")).unwrap();
            let mut at = Vec::new();
            let o = r.exec_hook("run()", 3000, entry, &mut |m| at.push(m.cpu.cycles)).unwrap();
            assert_eq!(o.text, "", "{setup} / {body}");
            assert_eq!(at.len(), 2);
            at[1] - at[0]
        };
        (cycles(expr) - cycles("0")) / n
    }

    /// ts-attrhash: the strs' hash memo (hash.s hm_look) changes no answer:
    /// attributes set and read, inherited, shadowed and overridden; getattr
    /// and setattr with names built at run time; a dict's key found by an
    /// equal str made another way; hash() of equal strs equal; and strs
    /// made, dropped and made again across collections (torture: one at
    /// every allocation, so addresses are reused) never take another's hash.
    #[test]
    fn attr_hash_memo_keeps_python_semantics() {
        let prog = "class A:\n    k = 'A'\n    def m(self): return 'A.m'\n    def n(self): return 'A.n'\n\
            class B(A):\n    def n(self): return 'B.n'\nclass C(B): pass\n\
            c = C()\nc.p = 1\nc.pressedness = 2\nout = [c.p, c.pressedness, c.k, c.m(), c.n()]\n\
            c.k = 'own'\nout.append(c.k)\nout.append(C.k)\ndel c.k\nout.append(c.k)\n\
            nm = 'press' + 'edness'\nout.append(getattr(c, nm))\nsetattr(c, 'q' + 'q', 5)\nout.append(c.qq)\n\
            out.append(hasattr(c, 'p' + 'x'))\nd = {'ab': 1, 'pressedness': 2}\nout.append(d['a' + 'b'])\nout.append(d[nm])\n\
            out.append(hash('ab') == hash('a' + 'b'))\nout.append('a' + 'b' in {'ab'})\n\
            seen = {}\nfor i in range(60):\n    s = 'k' + str(i % 7)\n    seen[s] = seen.get(s, 0) + 1\n    t = str(i) + 'x'\n    if t in seen: out.append('bad ' + t)\n\
            out.append(sorted(seen.items()))\nprint(out)\n";
        let want = "[1, 2, 'A', 'A.m', 'B.n', 'own', 'A', 'A', 2, 5, False, 1, 2, True, True, \
            [('k0', 9), ('k1', 9), ('k2', 9), ('k3', 9), ('k4', 8), ('k5', 8), ('k6', 8)]]\n";
        for torture in [false, true] {
            let mut r = crate::threadsnake::Repl::boot().unwrap();
            if torture { r.torture(); }
            r.load_program(prog).unwrap();
            assert_eq!(r.exec("run()", if torture { 40_000 } else { 3000 }).unwrap().text, want, "torture {torture}");
        }
    }

    /// ts-attrhash (1): the classes' attribute cache (classes.s ca_*)
    /// follows every change that could move an answer: a method replaced,
    /// added lower in the MRO, deleted, set and deleted by setattr and
    /// delattr; a plain class value rewritten (no descriptor, so cl_epoch
    /// didn't move); a class made; a lookup that found nothing, then a
    /// write that adds it; under torture too (a collection at every
    /// allocation: classes made and freed, their addresses reused). And a
    /// class body's locals() dict is not the class's namespace (CPython's
    /// type() copies it), so writing it can't reach the class behind the
    /// cache's back.
    #[test]
    fn attr_class_cache_follows_every_class_change() {
        let prog = "class A:\n    def m(self): return 'A'\nclass B(A): pass\nb = B()\nr = [b.m(), b.m()]\n\
            A.m = lambda self: 'A2'\nr.append(b.m())\nB.m = lambda self: 'B'\nr.append(b.m())\n\
            del B.m\nr.append(b.m())\nsetattr(A, 'm', lambda self: 'A3')\nr.append(b.m())\n\
            delattr(A, 'm')\nr.append(hasattr(b, 'm'))\nr.append(hasattr(b, 'm'))\nA.m = lambda self: 'A4'\nr.append(b.m())\n\
            A.k = 1\nr.append(b.k)\nA.k = 2\nr.append(b.k)\nr.append(B.k)\n\
            for i in range(3):\n    class D(B):\n        k = i\n    r.append(D().k)\n    r.append(D().m())\n\
            class E:\n    ns = locals()\nE.ns['z'] = 1\nr.append(hasattr(E, 'z'))\nprint(r)\n";
        let want = "['A', 'A', 'A2', 'B', 'A2', 'A3', False, False, 'A4', 1, 2, 2, 0, 'A4', 1, 'A4', 2, 'A4', False]\n";
        for torture in [false, true] {
            let mut r = crate::threadsnake::Repl::boot().unwrap();
            if torture { r.torture(); }
            r.load_program(prog).unwrap();
            assert_eq!(r.exec("run()", if torture { 40_000 } else { 3000 }).unwrap().text, want, "torture {torture}");
        }
    }

    /// ts-attrhash (deck-impl #17): what an attribute read costs. An
    /// instance's own attribute, a long name, a method two classes up
    /// (bound, so its allocation too), against a module's attribute (cached
    /// by gl_epoch). `--nocapture` prints them.
    #[test]
    fn attr_lookup_costs() {
        let setup = "import sys\nclass A:\n    def m(self): return 1\nclass B(A): pass\nclass C(B): pass\n\
            c = C()\nc.p = 1\nc.pressedness = 2";
        let costs: Vec<(&str, u64)> = ["c.p", "c.pressedness", "c.m", "sys.path"].iter().map(|e| (*e, attr_cost(setup, e))).collect();
        eprintln!("attribute reads, cycles each: {costs:?}");
        let get = |e: &str| costs.iter().find(|c| c.0 == e).unwrap().1;
        // before (2bb0847): c.p 2,091, c.pressedness 4,438, c.m 6,506,
        // sys.path 580. The hash memo: no name hashed at each read
        // (pressedness's extra over p is its dict's probe run, ht_step, not
        // its letters): 1,840, 2,207, 5,253. The classes' attribute cache:
        // c.m's MRO walk answered at once, 2,986 (its bound method's
        // allocation is most of the rest).
        assert!(get("c.p") <= 1950, "{costs:?}");
        assert!(get("c.pressedness") <= get("c.p") + 500, "a long name costs no more per letter: {costs:?}");
        assert!(get("c.m") <= 3200, "a method two classes up: {costs:?}");
    }

    /// T6b U1: `iigs` is a built-in module of natives. Each is bound into
    /// the module's dict under its public name without being a global
    /// builtin, and a disk's IIGS.PY never shadows the ROM's module.
    #[test]
    fn iigs_is_a_module_of_natives() {
        use crate::prodos::{build, Node, BLOCKS_140K};
        let src = b"text = 'the disk'\n".to_vec();
        let img = build(&[Node::File("iigs.py".into(), src.clone()), Node::File("probe.py".into(), src)], "LIBS", BLOCKS_140K).unwrap();
        for torture in [false, true] {
            let mut r = crate::threadsnake::Repl::boot().unwrap();
            r.insert_disk(&img).unwrap();
            if torture { r.torture(); }
            let budget = if torture { 12_000 } else { 600 };
            let mut ex = |line: &str| r.exec(line, budget).unwrap().text;
            assert_eq!(ex("import probe; print(probe.text)"), "the disk\n", "the disk is readable");
            assert_eq!(ex("import iigs; print(iigs.__name__, repr(iigs.text), iigs.text.__name__)"),
                "iigs <built-in function text> text\n");
            assert_eq!(ex("print(iigs.text())"), "None\n");
            assert_eq!(ex("print(sorted(vars(iigs)))"), "['__doc__', '__name__', 'blit', 'clear', 'clip', 'copy', 'draw', 'events', 'fill', 'font', 'grab', 'hgr', 'hline', 'hplot', 'instrument', 'key', 'line', 'mouse', 'note', 'palette', 'pixel', 'play', 'playing', 'plot', 'rect', 'scb', 'serial', 'show3200', 'shr', 'sprite', 'stop', 'text', 'text_at', 'ticks', 'tone', 'vbl', 'wait', 'wavetable']\n");
            assert!(ex("text").ends_with("NameError: name 'text' is not defined\n"));
            assert_eq!(ex("from iigs import text; print(text is iigs.text)"), "True\n");
            // the methods' names follow the natives' (mailbox #8, #10: clear is both)
            assert_eq!(ex("print(repr([].append), repr({}.items), repr([].clear))"),
                "<built-in method append of list object> <built-in method items of dict object> <built-in method clear of list object>\n");
            assert_eq!(ex("a = [1]; a.clear(); s = {1}; s.clear(); print(a, s)"), "[] set()\n");
            let e = ex("iigs.text(1)");
            assert!(e.starts_with("TypeError: text") && !e.contains('<'), "{e}");
            assert_eq!(ex("print(iigs.text.__name__ is iigs.text.__name__)"), "True\n", "interned once (#11)");
            assert_eq!(r.disks_unchanged(), Ok(()), "the disk unchanged");
        }
    }

    /// T6b U2: the default palettes, as iigs.s writes them: 320 is
    /// QuickDraw II's standard 320 palette; 640 is black, blue, orange, white in
    /// each column group.
    const IG_PAL320: [u16; 16] = [0x000, 0x777, 0x841, 0x72C, 0x00F, 0x080, 0xF70, 0xD00,
                                  0xFA9, 0xFF0, 0x0E0, 0x4DF, 0xDAF, 0x78F, 0xCCC, 0xFFF];
    const IG_PAL640: [u16; 4] = [0x000, 0x00F, 0xF70, 0xFFF];

    fn e1(r: &crate::threadsnake::Repl, off: usize) -> u8 {
        r.m.sys.mem.slow[0x1_0000 + off]
    }

    fn palette0(r: &crate::threadsnake::Repl) -> Vec<u16> {
        (0..16).map(|i| e1(r, 0x9E00 + 2 * i) as u16 | (e1(r, 0x9E01 + 2 * i) as u16) << 8).collect()
    }

    /// T6b U2: shr() and text(): newvideo, the SCBs, palette 0, the pixels.
    #[test]
    fn iigs_shr_turns_super_hires_on_and_text_off() {
        for torture in [false, true] {
            let mut r = crate::threadsnake::Repl::boot().unwrap();
            if torture { r.torture(); }
            let b = if torture { 12_000 } else { 600 };
            let boot = r.m.sys.video.newvideo;
            assert_eq!(boot, 0x41, "Palimpsest's classic video ($41, palimpsest.s), kept by ts_init's switch (#19)");
            assert_eq!(r.exec("import iigs; iigs.shr()", b).unwrap().text, "");
            assert_eq!(r.m.sys.video.newvideo, boot | 0xC0, "SHR on, linear");
            assert!((0..200).all(|y| e1(&r, 0x9D00 + y) == 0x00), "320, palette 0");
            assert_eq!(palette0(&r), IG_PAL320);
            assert!((0x2000..0x9D00).all(|a| e1(&r, a) == 0), "cleared");
            assert_eq!(r.exec("iigs.text()", b).unwrap().text, "");
            assert_eq!(r.m.sys.video.newvideo, boot);
            for line in ["iigs.shr(640)", "iigs.shr(mode=640)"] {
                r.exec("iigs.shr()", b).unwrap();
                assert_eq!(r.exec(line, b).unwrap().text, "", "{line}");
                assert!((0..200).all(|y| e1(&r, 0x9D00 + y) == 0x80), "{line}: 640, palette 0");
                assert_eq!(palette0(&r), [IG_PAL640; 4].concat(), "{line}");
            }
            // clear=False: only each SCB's bit 7; pixels, palettes and the
            // SCBs' other bits stay
            r.exec("iigs.shr(); iigs.scb(5, 0x23); iigs.palette(0, 3, 0xABC); iigs.clear(7)", b).unwrap();
            r.exec("iigs.text()", b).unwrap();
            assert_eq!(r.exec("iigs.shr(640, False)", b).unwrap().text, "");
            assert_eq!(r.m.sys.video.newvideo & 0x80, 0x80);
            assert_eq!(e1(&r, 0x9D05), 0xA3);
            assert_eq!(e1(&r, 0x9D06), 0x80);
            assert_eq!(palette0(&r)[3], 0xABC);
            assert_eq!(e1(&r, 0x2000 + 160 * 6), 0x77, "the pixels are 320's, kept");
            assert_eq!(r.exec("iigs.shr(clear=False, mode=320)", b).unwrap().text, "");
            assert_eq!((e1(&r, 0x9D05), e1(&r, 0x9D06)), (0x23, 0x00));
        }
    }

    /// T6b U2: palette, scb and clear write $E1; clear(1) shows palette
    /// 0's colour 1; out of range is ValueError, a non-int TypeError, and
    /// nothing is written.
    #[test]
    fn iigs_palette_scb_clear() {
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        let mut ex = |r: &mut crate::threadsnake::Repl, l: &str| r.exec(l, 600).unwrap().text;
        assert_eq!(ex(&mut r, "import iigs; iigs.shr(); iigs.palette(2, 15, 0x123); iigs.clear(1); iigs.scb(199, 0xFF)"), "");
        assert_eq!((e1(&r, 0x9E00 + 2 * 32 + 30), e1(&r, 0x9E00 + 2 * 32 + 31)), (0x23, 0x01));
        assert_eq!(e1(&r, 0x9D00 + 199), 0xFF);
        assert_eq!(ex(&mut r, "iigs.scb(199, 0)"), "");
        assert!((0x2000..0x9D00).all(|a| e1(&r, a) == 0x11));
        r.frames(2);
        let (x, y) = (crate::video::BORDER_X + 100, crate::video::BORDER_Y + 50);
        assert_eq!(r.m.sys.fb[y * crate::video::FB_W + x], crate::video::rgb12(0x777), "palette 0's colour 1");
        for (line, err) in [
            ("iigs.shr(400)", "ValueError: mode must be 320 or 640"),
            ("iigs.palette(16, 0, 0)", "ValueError: palette must be in range(0, 16)"),
            ("iigs.palette(0, 16, 0)", "ValueError: entry must be in range(0, 16)"),
            ("iigs.palette(0, 0, 0x1000)", "ValueError: color must be in range(0, 0x1000)"),
            ("iigs.scb(200, 0)", "ValueError: line must be in range(0, 200)"),
            ("iigs.scb(0, 256)", "ValueError: byte must be in range(0, 256)"),
            ("iigs.clear(16)", "ValueError: color must be in range(0, 16)"),
            ("iigs.clear('a')", "TypeError: 'str' object cannot be interpreted as an integer"),
            ("iigs.palette(0, 0)", "TypeError: palette expected 3 arguments, got 2"),
            ("iigs.shr(320, mode=320)", "TypeError: shr() got multiple values for argument 'mode'"),
            ("iigs.shr(depth=8)", "TypeError: shr() got an unexpected keyword argument 'depth'"),
        ] {
            assert!(ex(&mut r, line).ends_with(&format!("{err}\n")), "{line}: {}", ex(&mut r, "1"));
        }
        // (NOPL argument truth) an instance's __bool__ for clear=: loud
        r.load_program("import iigs\nclass B:\n    def __bool__(self):\n        return False\niigs.shr(clear=B())\n").unwrap();
        let o = r.exec("run()", 600).unwrap().text;
        assert!(o.starts_with("SystemError"), "{o}");
        assert_eq!(ex(&mut r, "iigs.shr(clear=0); iigs.text()"), "");
        // 640 on one line: a colour past 3 is refused, before anything is written
        assert_eq!(ex(&mut r, "iigs.scb(100, 0x80)"), "");
        assert!(ex(&mut r, "iigs.clear(5)").ends_with("ValueError: color must be in range(0, 4)\n"));
        assert!((0x2000..0x9D00).all(|a| e1(&r, a) == 0x11), "nothing half-drawn");
        assert_eq!(ex(&mut r, "iigs.clear(2)"), "");
        assert_eq!((e1(&r, 0x2000), e1(&r, 0x2000 + 160 * 100), e1(&r, 0x2000 + 160 * 100 + 159)), (0x22, 0xAA, 0xAA));
    }

    /// T6b U2 (mailbox #3, Seam 3): the REPL's top-level traceback print
    /// turns text back on, so an error is never invisible; a program that
    /// ends normally leaves the picture up. So does Ctrl-C.
    #[test]
    fn iigs_an_error_at_the_prompt_turns_text_on() {
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        r.exec("import iigs; iigs.shr()", 600).unwrap();
        assert_eq!(r.m.sys.video.newvideo & 0x80, 0x80, "left up");
        assert!(r.exec("1//0", 600).unwrap().text.ends_with("ZeroDivisionError: integer division or modulo by zero\n"));
        assert_eq!(r.m.sys.video.newvideo & 0x80, 0, "text for the traceback");
        r.exec("iigs.shr()", 600).unwrap();
        r.load_program("try:\n    1//0\nexcept ZeroDivisionError:\n    pass\n").unwrap();
        assert_eq!(r.exec("run()", 600).unwrap().text, "");
        assert_eq!(r.m.sys.video.newvideo & 0x80, 0x80, "a caught error isn't one");
        r.load_program("while True:\n    pass\n").unwrap();
        for c in b"run()\r" { r.press(*c); }
        r.frames(30);
        r.press(3);
        r.frames(10);
        assert_eq!(r.m.sys.video.newvideo & 0x80, 0, "Ctrl-C: {:?}", String::from_utf8_lossy(&r.m.sys.scc.b.tx[r.m.sys.scc.b.tx.len().saturating_sub(80)..]));
        r.exec("iigs.shr()", 600).unwrap();
        r.m.reset();
        r.frames(120);
        assert_eq!(r.m.sys.video.newvideo & 0x80, 0, "a reset");
    }

    /// T6b U3: a reference for the drawing calls, in Rust: SHR's pixel
    /// area (32,000 bytes from $E1:2000) and its SCBs, one point at a time,
    /// clipped to the point's own line's mode.
    struct ShrRef { pix: Vec<u8>, scb: Vec<u8> }

    impl ShrRef {
        fn of(r: &crate::threadsnake::Repl) -> ShrRef {
            ShrRef { pix: (0..32000).map(|i| e1(r, 0x2000 + i)).collect(), scb: (0..200).map(|y| e1(r, 0x9D00 + y)).collect() }
        }
        fn put(&mut self, x: i32, y: i32, c: u8) {
            if !(0..200).contains(&y) { return; }
            let row = y as usize * 160;
            if self.scb[y as usize] & 0x80 != 0 {
                if !(0..640).contains(&x) { return; }
                let (b, sh) = (row + x as usize / 4, 6 - 2 * (x as usize & 3));
                self.pix[b] = self.pix[b] & !(3 << sh) | (c & 3) << sh;
            } else {
                if !(0..320).contains(&x) { return; }
                let b = row + x as usize / 2;
                self.pix[b] = if x & 1 == 0 { self.pix[b] & 0x0F | c << 4 } else { self.pix[b] & 0xF0 | c };
            }
        }
        fn line(&mut self, (mut x0, mut y0): (i32, i32), (x1, y1): (i32, i32), c: u8) {
            let (dx, sx) = ((x1 - x0).abs(), if x0 < x1 { 1 } else { -1 });
            let (dy, sy) = (-(y1 - y0).abs(), if y0 < y1 { 1 } else { -1 });
            let mut err = dx + dy;
            loop {
                self.put(x0, y0, c);
                if x0 == x1 && y0 == y1 { break; }
                let e2 = 2 * err;
                if e2 >= dy { err += dy; x0 += sx; }
                if e2 <= dx { err += dx; y0 += sy; }
            }
        }
        fn fill(&mut self, (x0, y0): (i32, i32), (x1, y1): (i32, i32), c: u8) {
            for y in y0.min(y1)..=y0.max(y1) { for x in x0.min(x1)..=x0.max(x1) { self.put(x, y, c); } }
        }
        fn rect(&mut self, (x0, y0): (i32, i32), (x1, y1): (i32, i32), c: u8) {
            for x in x0.min(x1)..=x0.max(x1) { self.put(x, y0, c); self.put(x, y1, c); }
            for y in y0.min(y1)..=y0.max(y1) { self.put(x0, y, c); self.put(x1, y, c); }
        }
        fn same(&self, r: &crate::threadsnake::Repl, what: &str) {
            let got = ShrRef::of(r);
            if let Some(i) = (0..32000).find(|&i| got.pix[i] != self.pix[i]) {
                panic!("{what}: first difference at line {}, byte {}: got {:02X}, expected {:02X}", i / 160, i % 160, got.pix[i], self.pix[i]);
            }
        }
    }

    /// T6b U3: plot and pixel: the pixel bytes (nibbles in 320, 2-bit pairs
    /// in 640), x = 639, off the screen ignored with nothing written either
    /// side of the pixel area, pixel()'s ValueError, the colour per line.
    #[test]
    fn iigs_plot_and_pixel() {
        for torture in [false, true] {
            let mut r = crate::threadsnake::Repl::boot().unwrap();
            if torture { r.torture(); }
            let b = if torture { 12_000 } else { 600 };
            let mut ex = |r: &mut crate::threadsnake::Repl, l: &str| r.exec(l, b).unwrap().text;
            assert_eq!(ex(&mut r, "import iigs; iigs.shr(); iigs.scb(1, 0x80)"), "");
            assert_eq!(ex(&mut r, "iigs.plot(0, 0, 5); iigs.plot(1, 0, 7); iigs.plot(319, 0, 15)"), "");
            assert_eq!((e1(&r, 0x2000), e1(&r, 0x2000 + 159)), (0x57, 0x0F));
            assert_eq!(ex(&mut r, "iigs.plot(0, 1, 3); iigs.plot(2, 1, 1); iigs.plot(639, 1, 2)"), "");
            assert_eq!((e1(&r, 0x20A0), e1(&r, 0x20A0 + 159)), (0b11_00_01_00, 0b00_00_00_10));
            assert_eq!(ex(&mut r, "print(iigs.pixel(0, 0), iigs.pixel(1, 0), iigs.pixel(319, 0), iigs.pixel(639, 1), iigs.pixel(2, 1))"), "5 7 15 2 1\n");
            let before: Vec<u8> = r.m.sys.mem.slow[0x1_0000..0x2_0000].to_vec();
            assert_eq!(ex(&mut r, "for p in [(-1, 0), (320, 0), (0, -1), (0, 200), (640, 1), (-5, 1), (10**6, 3), (3, -10**6)]:\n    iigs.plot(p[0], p[1], 3)\n"), "");
            assert_eq!(ex(&mut r, "for p in [(-1, 0), (320, 0), (0, -1), (0, 200), (10**6, 3), (3, -10**6)]:\n    iigs.plot(p[0], p[1], 9)\n"), "");
            assert!(r.m.sys.mem.slow[0x1_0000..0x2_0000] == before[..], "an off-screen plot wrote nothing in $E1");
            for (line, err) in [
                ("iigs.pixel(320, 0)", "ValueError: pixel is off the screen"),
                ("iigs.pixel(0, 200)", "ValueError: pixel is off the screen"),
                ("iigs.pixel(-1, 1)", "ValueError: pixel is off the screen"),
                ("iigs.plot(0, 1, 4)", "ValueError: color must be in range(0, 4)"),
                // one rule (#25): a 640 row in y refuses, whatever x is
                ("iigs.plot(-5, 1, 7)", "ValueError: color must be in range(0, 4)"),
                ("iigs.plot(640, 1, 7)", "ValueError: color must be in range(0, 4)"),
                ("iigs.fill(-100, 0, -50, 10, 7)", "ValueError: color must be in range(0, 4)"),
                ("iigs.plot(0, 0, 16)", "ValueError: color must be in range(0, 16)"),
                ("iigs.plot(0, 'a', 1)", "TypeError: 'str' object cannot be interpreted as an integer"),
            ] {
                let o = ex(&mut r, line);
                assert!(o.ends_with(&format!("{err}\n")), "{line}: {o}");
            }
            assert_eq!(e1(&r, 0x20A0), 0b11_00_01_00, "the refused plot wrote nothing");
        }
    }

    /// Net CPU cycles per iteration of `for i in range(2000): BODY`, the
    /// empty loop's subtracted (threadsnake-graphics Part 1's measure; the
    /// frame quantum, ~37,000 cycles each end, is ~40 an iteration).
    fn ig_cost(body: &str) -> i64 {
        ig_cost_after("pass", body)
    }

    /// ig_cost, with `setup` run once before the loop.
    fn ig_cost_after(setup: &str, body: &str) -> i64 {
        ig_cost_n(setup, body, 2000)
    }

    /// ig_cost_after over `n` iterations: the frame quantum's share shrinks
    /// as 1/n (at 2,000, ~40 cycles an iteration; at 10,000, ~8).
    fn ig_cost_n(setup: &str, body: &str, n: i64) -> i64 {
        let run = |body: &str| -> i64 {
            let mut r = crate::threadsnake::Repl::boot().unwrap();
            assert_eq!(r.exec("import iigs; iigs.shr(320)", 600).unwrap().text, "");
            r.load_program(&format!("import iigs\n{setup}\nfor i in range({n}):\n    {body}\n")).unwrap();
            let c0 = r.m.cpu.cycles;
            assert_eq!(r.exec("run()", 100_000).unwrap().text, "", "{body}");
            (r.m.cpu.cycles - c0) as i64
        };
        (run(body) - run("pass")) / n
    }

    /// threadsnake-graphics U1: an `iigs.*` call's overhead is cut (Part 1's
    /// targets: plot <= 2,000 cycles, an 8x8 fill <= 4,500; the baseline
    /// was 4,200 and 9,990). Each of A, B, C1 and C2 tightens its rows.
    /// A 16 x 16 ball, colour 9 on key 0, packed for 320: the sprite Part
    /// 5's target is measured on.
    fn ball16() -> String {
        let px = |r: i32, c: i32| if (2 * c - 15).pow(2) + (2 * r - 15).pow(2) <= 224 { 9 } else { 0 };
        let b: Vec<String> = (0..16).flat_map(|r| (0..8).map(move |k| (px(r, 2 * k) << 4 | px(r, 2 * k + 1)).to_string())).collect();
        format!("bytearray([{}])", b.join(", "))
    }

    /// Graphics U8 (Part 5's target): a compiled 16 x 16 keyed sprite drawn
    /// in at most 3,000 cycles net, the plain one less; blit's for scale.
    #[test]
    fn iigs_a_compiled_sprite_costs_what_part_5_targets() {
        let setup = format!("b = {}\nk = iigs.sprite(16, 16, b, 0)\np = iigs.sprite(16, 16, b)\nm = iigs.sprite(16, 16, b, mask=b)", ball16());
        for (body, most) in [("iigs.draw(k, 40, 40)", 3_000), ("iigs.draw(m, 40, 40)", 3_000), ("iigs.draw(p, 40, 40)", 2_700)] {
            let c = ig_cost_after(&setup, body);
            eprintln!("{body}: {c} cycles a call");
            assert!(c <= most, "{body}: {c} cycles a call, over {most}");
        }
        eprintln!("iigs.blit(40, 40, 16, 16, b, 0): {} cycles a call", ig_cost_after(&setup, "iigs.blit(40, 40, 16, 16, b, 0)"));
    }

    /// Measured over 10,000 iterations since accelerators U11 (lead #43): at
    /// 2,000 the frame quantum (~40 cycles an iteration) swamped rect's
    /// 4-cycle margin (a run ending a frame later read 5,171; at 10,000,
    /// 5,139 before and after U11). The same bounds: a better measure.
    #[test]
    fn iigs_calls_cost_what_part_1_targets() {
        for (body, most) in [
            ("iigs.plot(10, 10, 3)", 2_000),        // A: the attribute's cached; B: the move
            ("iigs.fill(8, 8, 15, 15, 3)", 4_500),  // B: five values moved; C1: read straight; C2: ticks by work; C3: rows
            ("iigs.line(8, 8, 15, 15, 3)", 4_600),  // C1
            ("iigs.rect(8, 8, 15, 15, 3)", 5_150),  // C1, C2
        ] {
            let c = ig_cost_n("pass", body, 10_000);
            eprintln!("{body}: {c} cycles a call");
            assert!(c <= most, "{body}: {c} cycles a call, over {most}");
        }
    }

    /// threadsnake-graphics U6: iigs.ticks() is the frames counted (the
    /// frame routine's ig_fc, 32 bits wide): at the prompt and in a busy
    /// loop it agrees with the emulator's frames, and it carries past
    /// 65,535. iigs.vbl() returns as the beam enters the vertical blank
    /// (line 192), one frame apart when called back to back, and its
    /// edges are counted.
    #[test]
    fn iigs_ticks_counts_frames_and_vbl_returns_in_the_blank() {
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        let mut ex = |r: &mut crate::threadsnake::Repl, l: &str| r.exec(l, 600).unwrap();
        assert_eq!(ex(&mut r, "import iigs; t = iigs.ticks(); print(type(t).__name__, t >= 0)").text, "int True\n");
        r.frames(30);
        let o = ex(&mut r, "print(iigs.ticks() - t)");
        let d: i64 = o.text.trim().parse().unwrap();
        assert!((30..=33 + o.frames as i64).contains(&d), "{d} ticks over 30 frames and {} more", o.frames);
        r.load_program("import iigs\nt = iigs.ticks()\ni = 0\nwhile i < 3000:\n    i += 1\nprint(iigs.ticks() - t)\n").unwrap();
        let entry = sym("igb_ticks");
        let mut at = Vec::new();
        let o = r.exec_hook("run()", 600, entry, &mut |m| at.push(m.sys.frame)).unwrap();
        let d: i64 = o.text.trim().parse().unwrap();
        assert_eq!(at.len(), 2);
        let frames = (at[1] - at[0]) as i64;
        assert!(d >= 20 && (d - frames).abs() <= 1, "a busy loop: {d} ticks in {frames} frames");
        assert_eq!(ex(&mut r, "t = iigs.ticks(); iigs.vbl(); iigs.vbl(); iigs.vbl(); print(iigs.ticks() - t)").text, "3\n");
        // past 16 bits: the count's low word near its end
        let fc = sym("ig_fc");
        crate::cpu::Bus::write(&mut r.m.sys, fc, 0xF0);
        crate::cpu::Bus::write(&mut r.m.sys, fc + 1, 0xFF);
        r.frames(40);
        let o = ex(&mut r, "print(iigs.ticks())");
        let t: i64 = o.text.trim().parse().unwrap();
        assert!((65536 + 20..65536 + 45).contains(&t), "{t}");
        // vbl's returns: in the blank's first lines, a frame apart
        let back = sym("ig_vblx");
        let mut at: Vec<(usize, u64)> = Vec::new();
        let o = r.exec_hook("iigs.vbl(); iigs.vbl(); x = 1; iigs.vbl()", 600, back, &mut |m| at.push((m.sys.line, m.cpu.cycles))).unwrap();
        assert_eq!(o.text, "");
        assert_eq!(at.len(), 3, "{at:?}");
        for &(line, _) in &at {
            assert!((192..=194).contains(&line), "vbl returned at line {line}: {at:?}");
        }
        let gap = at[1].1 - at[0].1;
        assert!((30_000..45_000).contains(&gap), "back to back, {gap} cycles apart");
        assert_eq!(ex(&mut r, "iigs.vbl(1)").text.lines().last().unwrap(), "TypeError: vbl expected 0 arguments, got 1");
        assert_eq!(ex(&mut r, "iigs.ticks(1)").text.lines().last().unwrap(), "TypeError: ticks expected 0 arguments, got 1");
    }

    /// Graphics U9, step 1 (fidelity): a palette word written while the
    /// beam is in line L shows from the line the emulator renders next
    /// (it renders a line at its end, with memory as it stands then), and
    /// 32 bytes of slow-RAM palette writes fit in a line with room. The
    /// measured budget is printed (`--nocapture`).
    #[test]
    fn u9_palette_write_mid_frame_shows_at_its_line_and_fits_a_line() {
        let src = r#"
        .org $006000
        ; wait for the blank, then for line 100's half-pair ($C02E $B2),
        ; then palette 0's colour 1 := red
mid:    php
        rep #$30
        .a16
        .i16
@w1:    lda f:$00C02E
        and #$00FF
        cmp #$00E0
        bcc @w1
@w2:    lda f:$00C02E
        and #$00FF
        cmp #$00B2
        bne @w2
        lda #$0F00
        sta f:$E19E02
wrote:  plp
        rtl
nul:    php
        rep #$30
        plp
        rtl
        ; 32 bytes, long absolute both sides, 16 bits: the unrolled form
unr:    php
        rep #$30
        lda f:$006800
        sta f:$E19E00
        lda f:$006802
        sta f:$E19E02
        lda f:$006804
        sta f:$E19E04
        lda f:$006806
        sta f:$E19E06
        lda f:$006808
        sta f:$E19E08
        lda f:$00680A
        sta f:$E19E0A
        lda f:$00680C
        sta f:$E19E0C
        lda f:$00680E
        sta f:$E19E0E
        lda f:$006810
        sta f:$E19E10
        lda f:$006812
        sta f:$E19E12
        lda f:$006814
        sta f:$E19E14
        lda f:$006816
        sta f:$E19E16
        lda f:$006818
        sta f:$E19E18
        lda f:$00681A
        sta f:$E19E1A
        lda f:$00681C
        sta f:$E19E1C
        lda f:$00681E
        sta f:$E19E1E
        plp
        rtl
        ; 32 bytes by a [dp],y source and a ,x destination loop
lp:     php
        rep #$30
        ldx #$0000
@l:     lda f:$006800,x
        sta f:$E19E00,x
        inx
        inx
        cpx #32
        bne @l
        plp
        rtl
        ; 32 bytes by PEA through the stack: bank 0 writes to bank 1
        ; (RAMWRT), shadowed to $E1 (SHR shadowing on)
pea16:  php
        sep #$20
        .a8
        lda f:$00C035
        pha
        and #$F7
        sta f:$00C035
        sta f:$00C005
        rep #$20
        .a16
        tsc
        sta f:$019DFE
        lda #$9E1F
        tcs
pea_a:  pea $0F01
        pea $0F02
        pea $0F03
        pea $0F04
        pea $0F05
        pea $0F06
        pea $0F07
        pea $0F08
        pea $0F09
        pea $0F0A
        pea $0F0B
        pea $0F0C
        pea $0F0D
        pea $0F0E
        pea $0F0F
        pea $0F10
pea_b:  lda f:$019DFE
        tcs
        sep #$20
        .a8
        sta f:$00C004
        pla
        sta f:$00C035
        plp
        rtl
"#;
        let img = assemble(src, 0x6000, 0x1000, 0).unwrap();
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        r.exec("import iigs; iigs.shr(320); iigs.clear(1)", 600).unwrap();
        for (i, &b) in img.bytes.iter().enumerate() {
            crate::cpu::Bus::write(&mut r.m.sys, 0x6000 + i as u32, b);
        }
        let s = |n: &str| img.symbols[n];
        let old = crate::video::rgb12(0x0777);
        let mut at = None;
        r.call_hook(s("mid"), 0, 2_000_000, s("wrote"), |m| at = Some((m.sys.line, m.sys.frame))).unwrap();
        let (line, frame) = at.unwrap();
        while r.m.sys.frame == frame { r.m.cpu.step(&mut r.m.sys); }
        let px = |r: &crate::threadsnake::Repl, y: usize| r.m.sys.fb[(y + crate::video::BORDER_Y) * crate::video::FB_W + crate::video::BORDER_X];
        let first_red = (0..200).find(|&y| px(&r, y) == 0xFF0000).unwrap();
        assert!((0..first_red).all(|y| px(&r, y) == old), "every line above the write keeps the old colour");
        assert!((first_red..200).all(|y| px(&r, y) == 0xFF0000));
        eprintln!("U9 fidelity: write retired in line {line}; first red line {first_red}");
        assert!(first_red == line || first_red == line + 1, "write in line {line}, shown from {first_red}");
        // The budget: ticks for each form, less the empty call's.
        let mut cost = |r: &mut crate::threadsnake::Repl, n: &str| {
            let t = r.m.sys.ticks;
            r.call(s(n), 0, 10_000).unwrap();
            r.m.sys.ticks - t
        };
        let base = cost(&mut r, "nul");
        let unr = cost(&mut r, "unr") - base;
        let lp = cost(&mut r, "lp") - base;
        let shadow = r.m.sys.mem.map.shadow;
        // The PEAs themselves, first to past the last, from many starts: the
        // 1 MHz phase and the line both move under them. (A whole call's
        // cost less an empty call's isn't this: each starts at its own
        // phase, and the difference ran from under the floor to over a line.)
        let (a, b) = (s("pea_a"), s("pea_b"));
        let mut pea = Vec::new();
        for i in 0..600u32 {
            r.call_hook(s("pea16"), 0, 10_000, a, |m| {
                let t = m.sys.ticks;
                while ((m.cpu.pbr as u32) << 16 | m.cpu.pc as u32) != b { m.cpu.step(&mut m.sys); }
                pea.push(m.sys.ticks - t);
            }).unwrap();
            for _ in 0..i % 7 + 1 { r.m.cpu.step(&mut r.m.sys); }
        }
        let pal: Vec<u8> = r.m.sys.mem.slow[0x1_9E00..0x1_9E20].to_vec();
        let want: Vec<u8> = (1..=16u16).rev().flat_map(|i| (0x0F00 | i).to_le_bytes()).collect();
        assert_eq!(pal, want, "the PEAs reach $E1:9E00 through bank 1's shadow");
        assert_eq!(r.m.sys.mem.map.shadow, shadow, "shadowing put back");
        assert!(!r.m.sys.mem.map.ramwrt, "RAMWRT put back");
        let pct = |t: u64| t as f64 * 100.0 / crate::timing::TICKS_LINE as f64;
        eprintln!("U9 budget: a line is {} ticks; 32 palette bytes: unrolled lda/sta long {unr} ticks ({:.0}% of a line), loop {lp} ({:.0}%); PEA x16 min {} max {} ({:.1}%-{:.1}%)",
            crate::timing::TICKS_LINE, pct(unr), pct(lp), pea.iter().min().unwrap(), pea.iter().max().unwrap(), pct(*pea.iter().min().unwrap()), pct(*pea.iter().max().unwrap()));
        // 16 PEAs are 64 Mega II cycles (3 fast fetches miss one 1 MHz
        // edge: 4 cycles each), plus refresh: a line's 65, all but one.
        let (least, most) = (*pea.iter().min().unwrap(), *pea.iter().max().unwrap());
        assert!(least >= 64 * crate::timing::TICKS_SLOW && most <= crate::timing::TICKS_LINE, "{least}-{most}");
        assert!(unr > crate::timing::TICKS_LINE, "lda/sta long can't keep up: why show3200 pushes");
    }

    /// Graphics U9: the test picture. Line y's pixel p is colour
    /// (p / 20 + y) % 16 (16 bars, shifted a bar a line), and line y's
    /// palette entry i is $0RGB (y * 16 + i) * 5 & $FFF: every line's 16
    /// colours its own, and lines 16 apart (which share a palette slot)
    /// unlike.
    const U9_PICTURE: &str = "import iigs\nrows = []\nfor s in range(16):\n    r = bytearray(160)\n    for b in range(160):\n        r[b] = ((b * 2 // 20 + s) % 16) << 4 | ((b * 2 + 1) // 20 + s) % 16\n    rows.append(r)\npx = bytearray()\nfor y in range(200):\n    px += rows[y % 16]\npal = bytearray(6400)\nfor y in range(200):\n    for i in range(16):\n        c = (y * 16 + i) * 5 & 0xFFF\n        pal[y * 32 + i * 2] = c & 255\n        pal[y * 32 + i * 2 + 1] = c >> 8\n";

    fn u9_expected(y: usize, x640: usize) -> u32 {
        let p = x640 / 2;
        let i = (p / 20 + y) % 16;
        crate::video::rgb12(((y * 16 + i) * 5 & 0xFFF) as u16)
    }

    /// The active area's line y as the emulator drew it.
    fn u9_line(m: &Machine, y: usize) -> Vec<u32> {
        let at = (y + crate::video::BORDER_Y) * crate::video::FB_W + crate::video::BORDER_X;
        m.sys.fb[at..at + crate::video::ACTIVE_W].to_vec()
    }

    /// Graphics U9: iigs.show3200(pixels, palettes, frames) shows a
    /// 3200-colour picture: read back from the emulator's framebuffer at
    /// each blank, every one of the 200 lines has its own 16 colours, in
    /// every frame shown; frames=3 shows three and returns; the machine is
    /// put back (shadowing, RAMWRT, the stack, the interrupt mask). The
    /// margin (how many lines before line 199 the last palette lands) is
    /// printed (--nocapture) and must stay at least 2.
    #[test]
    fn u9_show3200_draws_every_line_in_its_own_colours() {
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        r.load_program(&format!("{U9_PICTURE}iigs.show3200(px, pal, frames=3)\nprint('done')\n")).unwrap();
        let shadow = r.m.sys.mem.map.shadow;
        let i_before = r.m.cpu.p & 0x04;
        let mut shots: Vec<Vec<Vec<u32>>> = Vec::new();
        let vblk = sym("s3_vbl");
        let g2end = sym("S3_G1_END");
        let mut ends: Vec<usize> = Vec::new();
        // Reviewer #33: the beam's line at each of G1's pushes; block k
        // (pushes 16k..16k+15) rewrites the palette line k used.
        let (g1, g1end) = (sym("S3_G1"), sym("S3_G1_END"));
        let mut pushes: Vec<Vec<usize>> = Vec::new();
        let o = r.exec_hook("run()", 3000, crate::threadsnake::EVERY, &mut |m| {
            let pc = (m.cpu.pbr as u32) << 16 | m.cpu.pc as u32;
            if pc == vblk {
                shots.push((0..200).map(|y| u9_line(m, y)).collect());
            } else if pc == g2end {
                ends.push(m.sys.line);
            }
            if pc == g1 { pushes.push(Vec::new()); }
            if (g1..g1end).contains(&pc) && m.sys.mem.fast[pc as usize] == 0xF4 {
                pushes.last_mut().unwrap().push(m.sys.line);
            }
        }).unwrap();
        assert_eq!(o.text, "done\n");
        assert_eq!(shots.len(), 4, "a blank before each of 3 frames, and the one that ends it");
        assert_eq!(ends.len(), 3);
        for (f, shot) in shots.iter().enumerate().skip(1) {
            for (y, line) in shot.iter().enumerate() {
                let want: Vec<u32> = (0..crate::video::ACTIVE_W).map(|x| u9_expected(y, x)).collect();
                assert!(*line == want, "frame {f} line {y}: first wrong pixel at x {}", line.iter().zip(&want).position(|(a, b)| a != b).unwrap());
            }
        }
        let worst = ends.iter().max().unwrap();
        eprintln!("U9 margin: the last palette (line 199's) lands in line {ends:?}: {} lines to spare", 199 - *worst as i64);
        assert!(*worst + 2 <= 199, "line 199's palette lands in line {worst}");
        // Each palette between the beam's leaving its line (k + 1) and the
        // line that next uses it starting (k + 16), at the emulator's speed.
        assert_eq!(pushes.len(), 3);
        let (mut early, mut late) = (usize::MAX, usize::MAX);
        for frame in &pushes {
            assert_eq!(frame.len(), 184 * 16);
            for (k, block) in frame.chunks(16).enumerate() {
                let (first, last) = (block[0], block[15]);
                assert!(first >= k + 1 && last <= k + 15, "palette for line {}: written in lines {first}..={last}", k + 16);
                early = early.min(first - (k + 1));
                late = late.min(k + 15 - last);
            }
        }
        eprintln!("U9 overtake margins: a palette starts at least {early} lines after its line ends, and ends at least {late} lines before its next line starts");
        assert_eq!(r.m.sys.mem.map.shadow, shadow, "shadowing put back");
        assert!(!r.m.sys.mem.map.ramwrt, "RAMWRT off");
        assert_eq!(r.m.cpu.p & 0x04, i_before, "the interrupt mask as it was");
        assert_eq!(r.exec("print(1 + 1)", 100).unwrap().text, "2\n");
        // Reviewer #25.4: data never becomes an opcode. The generated code,
        // decoded from each entry (M tracked by sep/rep), is only the
        // templates' instructions, ends at its RTL, and its PEA operands
        // are the palettes, line by line, entries 15 down to 0.
        // And with a writer of no time at all (reviewer #33's faster
        // machine): every G1 push of palette k comes after a beam check for
        // line k + 2 or later, so no writing speed overtakes the beam.
        let mut operands = Vec::new();
        for (entry, end) in [(sym("S3_G0"), sym("S3_G0_END")), (sym("S3_G1"), sym("S3_G1_END"))] {
            let in_g1 = entry == sym("S3_G1");
            let mem = &r.m.sys.mem.fast;
            let (mut pc, mut m8) = (entry as usize, false);
            let (mut waited, mut n) = (None::<usize>, 0usize);
            loop {
                let op = mem[pc];
                let len = match op {
                    0x3B | 0x1B | 0xEB | 0x0A | 0x6B => 1,
                    0xE2 | 0xC2 => { assert_eq!(mem[pc + 1], 0x20, "sep/rep #$20 only, at ${pc:06X}"); m8 = op == 0xE2; 2 }
                    0xC9 if !m8 => { waited = Some(mem[pc + 1] as usize | (mem[pc + 2] as usize) << 8); 3 }
                    0x29 | 0xA9 | 0xC9 => if m8 { 2 } else { 3 },
                    0xB0 | 0x90 => 2,
                    0xF4 => {
                        if in_g1 {
                            let k = n / 16;
                            assert!(waited.is_some_and(|w| w >= k + 2), "palette k {k}: after a wait for line {waited:?}");
                            n += 1;
                        }
                        operands.push(u16::from_le_bytes([mem[pc + 1], mem[pc + 2]]));
                        3
                    }
                    0x8F | 0xAF => 4,
                    _ => panic!("${op:02X} at ${pc:06X} is no template's"),
                };
                if op == 0x6B { assert_eq!(pc as u32, end, "the RTL ends it"); break; }
                pc += len;
            }
        }
        let want: Vec<u16> = (0..200).flat_map(|y| (0..16).rev().map(move |i| ((y * 16 + i) * 5 & 0xFFF) as u16)).collect();
        assert!(operands == want, "the PEAs' operands are the palettes in order ({} of {})", operands.len(), want.len());
    }

    /// Graphics U9: examples/show3200.py, the demo, shows its 3200-colour
    /// picture until a key: every line of a frame has its own 16 colours
    /// (the same bands, a different palette), and the key ends it.
    #[test]
    fn u9_the_show3200_demo_shows_a_palette_a_line() {
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        r.load_program(include_str!("../examples/show3200.py")).unwrap();
        let vbl = sym("s3_vbl");
        let mut shot: Option<Vec<Vec<u32>>> = None;
        let mut hits = 0;
        let o = r.exec_hook("run()", 3000, vbl, &mut |m| {
            hits += 1;
            if hits == 3 {
                shot = Some((0..200).map(|y| u9_line(m, y)).collect());
                // a key, as the Pythia host types one (pythia_host.rs enqueue_key)
                let tail = m.sys.mem.fast[KEYQ_TAIL as usize] as u16;
                m.sys.mem.fast[(KEYQ_BUF + tail) as usize] = b' ';
                m.sys.mem.fast[KEYQ_TAIL as usize] = ((tail + 1) & (KEYQ_LEN - 1)) as u8;
            }
        }).unwrap();
        assert_eq!(o.text, "building 3200 colours...\nany key ends it\n");
        assert_eq!(hits, 3, "the key, in before that blank's check, ended it there");
        let shot = shot.unwrap();
        let mut all = std::collections::HashSet::new();
        for (y, line) in shot.iter().enumerate() {
            // band i (40 of the 640 dots) is colour i of line y's palette
            let bands: Vec<u32> = (0..16).map(|i| line[i * 40 + 20]).collect();
            assert!(line.iter().enumerate().all(|(x, &c)| c == bands[x / 40]), "line {y}: 16 even bands");
            if y > 0 {
                assert_ne!(bands, shot[y - 1].iter().step_by(40).copied().collect::<Vec<_>>(), "line {y} has the line above's colours");
            }
            all.extend(bands);
        }
        eprintln!("U9 demo: {} distinct colours in one frame", all.len());
        assert!(all.len() > 2000, "far more than SHR's 16 palettes hold at once: {}", all.len());
    }

    /// Graphics U9, reviewer #25: (1) making the code in bank $01 never
    /// paints the screen, even with SHR shadowing on, and $C035 comes back
    /// exactly; (2) ticks() counts every frame shown, by the beam: over
    /// show3200(frames=30) it agrees with the emulator's frames.
    #[test]
    fn u9_show3200_keeps_shadowing_and_counts_every_frame() {
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        r.exec("import iigs; iigs.shr(320); iigs.clear(5); px = bytearray(32000); pal = bytearray(6400)", 600).unwrap();
        r.exec("poke(0xC035, peek(0xC035) & 0xF7)", 100).unwrap();
        let shadow = r.m.sys.mem.map.shadow;
        assert_eq!(shadow & 0x08, 0, "SHR shadowing on for the test");
        let screen = r.m.sys.mem.slow[0x1_2000..0x1_A000].to_vec();
        let pix = sym("s3_pix");
        let mut at_pix = None;
        r.load_program("import iigs\npx = bytearray(32000)\npal = bytearray(6400)\nt = iigs.ticks()\niigs.show3200(px, pal, frames=30)\nprint(iigs.ticks() - t)\n").unwrap();
        let ticks = sym("igb_ticks");
        let mut frames = Vec::new();
        let o = r.exec_hook("run()", 600, crate::threadsnake::EVERY, &mut |m| {
            let pc = (m.cpu.pbr as u32) << 16 | m.cpu.pc as u32;
            if pc == pix && at_pix.is_none() { at_pix = Some(m.sys.mem.slow[0x1_2000..0x1_A000].to_vec()); }
            if pc == ticks { frames.push(m.sys.frame); }
        }).unwrap();
        let at_pix = at_pix.expect("s3_pix ran");
        let first = at_pix.iter().zip(&screen).position(|(a, b)| a != b);
        assert!(first.is_none(), "the generator painted $E1:{:04X}", 0x2000 + first.unwrap_or(0));
        // and nothing of its state reaches $E1 while it runs: past the SCBs,
        // $E1:9DC8-$9DFF, is as it was after the whole show
        assert_eq!(r.m.sys.mem.slow[0x1_9DC8..0x1_9E00], screen[0x7DC8..0x7E00], "$E1:9DC8-$9DFF untouched");
        assert_eq!(r.m.sys.mem.map.shadow, shadow, "$C035 exactly as it was");
        let d: i64 = o.text.trim().parse().unwrap_or_else(|_| panic!("{:?}", o.text));
        assert_eq!(frames.len(), 2);
        let seen = (frames[1] - frames[0]) as i64;
        assert!(d >= 30 && (d - seen).abs() <= 1, "ticks() {d} over {seen} frames");
        r.exec("poke(0xC035, peek(0xC035) | 8)", 100).unwrap();
    }

    /// Graphics U9: frames=0 runs until a key, which ends it and is taken
    /// (the next line typed doesn't start with it); Ctrl-C is a
    /// KeyboardInterrupt, as in any long native; bad arguments are
    /// refused before anything changes.
    #[test]
    fn u9_show3200_ends_on_a_key_and_refuses_bad_arguments() {
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        r.exec("import iigs; px = bytearray(32000); pal = bytearray(6400)", 600).unwrap();
        r.sync();
        r.type_line("iigs.show3200(px, pal)");
        r.frames(30);
        assert!(!screen(&r.m).iter().any(|l| l.trim_end() == ">>>"), "still showing after 30 frames");
        let f0 = r.m.sys.frame;
        r.press(b'q');
        r.frames(3);
        r.sync();
        assert_eq!(r.exec("print('after')", 100).unwrap().text, "after\n", "the key ended it and was taken");
        assert!(r.m.sys.frame - f0 < 20);
        for from_keyboard in [false, true] {
            r.sync();
            r.type_line("iigs.show3200(px, pal)");
            r.frames(10);
            if from_keyboard { r.m.sys.adb.kbd = 0x83; } else { r.press(3); }
            r.frames(5);
            let o = r.exec("print('next')", 100).unwrap();
            assert!(o.text.contains("KeyboardInterrupt"), "keyboard {from_keyboard}: {:?}", o.text);
            assert!(o.text.ends_with("next\n"), "{:?}", o.text);
        }
        assert!(!r.m.sys.mem.map.ramwrt);
        // Reviewer #33: a raise leaves the interrupt mask as the caller had
        // it. Threadsnake always runs masked, so the test clears I at the
        // native's entry, and reads it where vm_poll raises.
        let (entry, raise) = (sym("s3_show"), sym("ts_raise_fc"));
        let (mut f0, mut sent, mut at_raise) = (None, false, None);
        let o = r.exec_hook("iigs.show3200(px, pal)", 300, crate::threadsnake::EVERY, &mut |m| {
            let pc = (m.cpu.pbr as u32) << 16 | m.cpu.pc as u32;
            if pc == entry { m.cpu.p &= !0x04; f0 = Some(m.sys.frame); }
            if !sent && f0.is_some_and(|f| m.sys.frame > f + 10) {
                let tail = m.sys.mem.fast[KEYQ_TAIL as usize] as u16;
                m.sys.mem.fast[(KEYQ_BUF + tail) as usize] = 3;
                m.sys.mem.fast[KEYQ_TAIL as usize] = ((tail + 1) & (KEYQ_LEN - 1)) as u8;
                sent = true;
            }
            if pc == raise && at_raise.is_none() { at_raise = Some(m.cpu.p & 0x04); }
        }).unwrap();
        assert!(o.text.contains("KeyboardInterrupt"), "{:?}", o.text);
        assert_eq!(at_raise, Some(0), "unmasked at the raise, as the caller had it");
        r.m.cpu.p |= 0x04;
        for torture in [false, true] {
            if torture { r.torture(); }
            for (line, err) in [
                ("iigs.show3200(bytearray(10), pal)", "ValueError: show3200's pixels have 10 bytes; they need 32000"),
                ("iigs.show3200(px, 'abc')", "ValueError: show3200's palettes have 3 bytes; they need 6400"),
                ("iigs.show3200([1], pal)", "TypeError: show3200's pixels must be a bytearray or str, not list"),
                ("iigs.show3200(px, 5)", "TypeError: show3200's palettes must be a bytearray or str, not int"),
                ("iigs.show3200(px, pal, -1)", "ValueError: show3200's frames must be in range(0, 32768)"),
                ("iigs.show3200(px, pal, frames=32768)", "ValueError: show3200's frames must be in range(0, 32768)"),
                ("iigs.show3200(px, pal, 'a')", "TypeError: 'str' object cannot be interpreted as an integer"),
                ("iigs.show3200(px, pal, 3, frames=2)", "TypeError: show3200() got multiple values for argument 'frames'"),
                ("iigs.show3200(px, pal, wait=1)", "TypeError: show3200() got an unexpected keyword argument 'wait'"),
                ("iigs.show3200(px)", "TypeError: show3200 expected at least 2 arguments, got 1"),
                ("iigs.show3200(px, pal, 1, 2)", "TypeError: show3200 expected at most 3 arguments, got 4"),
            ] {
                assert_eq!(r.exec(line, 300).unwrap().text, format!("{err}\n"), "{line}");
            }
        }
    }

    /// threadsnake-graphics U1-C2: the drawing natives sample the frame
    /// clock by work done, not a row (or a line, or 256 bytes) at a time,
    /// and the samples stay under one blank (~70 lines, ~9,900 cycles)
    /// apart, so no blank falls between two (#69; reviewer #25): from the
    /// native's entry, between samples (ig_gsync's and ig_gtick_l's), and
    /// to its end (ig_none, or a sprite's compile's sp_made), on the
    /// dearest draws in both modes: fills, rect, line, clear, shr, hgr, a
    /// compiled sprite's draw and compile, blit plain and keyed (its first
    /// keyed call, so its tables are made), copy up and down, text_at's
    /// paths and grab (ending at tx_end, gb_end). In wall time
    /// too (reviewer #31: $E1 stores stretch, and a slow-mode frame is
    /// ~17,000 cycles): every gap at most 75% of a frame in the emulator's
    /// ticks, in fast mode and in slow.
    #[test]
    fn iigs_draws_sample_the_clock_by_work_well_under_a_frame_apart() {
        const FRAME_TICKS: u64 = crate::timing::LINES as u64 * crate::timing::TICKS_LINE; // 238,944
        let (tick, sync, done, made) = (sym("ig_gtick_l"), sym("ig_gsync"), sym("ig_none"), sym("sp_made"));
        let (tx_end, gb_end) = (sym("tx_end"), sym("gb_end"));
        let mut bad = Vec::new();
        for (mode, draw, native, most) in [
            ("iigs.shr(320)", "iigs.fill(0, 0, 319, 199, 3)", "igb_fill", 70),
            ("iigs.shr(640)", "iigs.fill(0, 0, 639, 199, 3)", "igb_fill", 70),
            ("iigs.shr(320)", "iigs.fill(0, 0, 1, 199, 3)", "igb_fill", 40),
            ("iigs.shr(320)", "iigs.fill(-4000, 0, 4000, 199, 3)", "igb_fill", 70),
            ("iigs.shr(320)", "iigs.rect(0, 0, 319, 199, 3)", "igb_rect", 40),
            ("iigs.shr(320)", "iigs.line(0, 0, 319, 199, 3)", "igb_line", 40),
            ("iigs.shr(320)", "iigs.clear(5)", "igb_clear", 70),
            ("iigs.shr(640)", "iigs.clear(1)", "igb_clear", 70),
            ("iigs.shr(320)", "iigs.shr(640)", "igb_shr", 40),
            ("iigs.shr(320)", "iigs.hgr()", "igb_hgr", 40),
            ("iigs.shr(320); s = iigs.sprite(160, 60, 'ab' * 2400, 1)", "iigs.draw(s, 0, 0)", "sp_draw", 40),
            ("iigs.shr(320); d = 'a\\x01' * 2400", "s = iigs.sprite(160, 60, d, 1)", "sp_sprite", 1500),
            ("iigs.shr(320); b = bytearray(32000)", "iigs.blit(0, 0, 320, 200, b)", "bl_blit", 100),
            ("iigs.shr(320); b = bytearray(range(256)) * 125", "iigs.blit(0, 0, 320, 200, b, 5)", "bl_blit", 400),
            ("iigs.shr(640); b = bytearray(range(256)) * 125", "iigs.blit(0, 0, 640, 200, b, 1)", "bl_blit", 400),
            ("iigs.shr(320); m = bytearray(range(160)) * 20; s = iigs.sprite(320, 20, m, mask=m)", "iigs.draw(s, -2, 0)", "sp_draw", 200),
            ("iigs.shr(320)", "iigs.copy(0, 8, 319, 199, 0, -8)", "sc_copy", 100),
            ("iigs.shr(320)", "iigs.copy(0, 0, 319, 191, 0, 8)", "sc_copy", 100),
            ("iigs.shr(640)", "iigs.copy(0, 0, 639, 191, 0, 8)", "sc_copy", 100),
            // text_at and grab (2026-10-19): a screenful of text, aligned
            // (the fast path) and at odd x (byte by byte), opaque and not;
            // a long string clipped away; a full grab and a mostly-off one
            ("iigs.shr(320); s = ('W' * 40 + '\\n') * 25", "x = iigs.text_at(0, 0, s, 1, 2)", "tx_text", 400),
            ("iigs.shr(320); s = ('W' * 40 + '\\n') * 25", "x = iigs.text_at(0, 0, s, 1)", "tx_text", 400),
            ("iigs.shr(320); s = ('W' * 40 + '\\n') * 25", "x = iigs.text_at(1, 0, s, 1, 2)", "tx_text", 400),
            ("iigs.shr(640); s = ('W' * 80 + '\\n') * 25", "x = iigs.text_at(0, 0, s, 1, 2)", "tx_text", 400),
            ("iigs.shr(640); s = ('W' * 80 + '\\n') * 25", "x = iigs.text_at(3, 0, s, 1)", "tx_text", 700),
            ("iigs.shr(320); s = 'W' * 20000", "x = iigs.text_at(0, 0, s)", "tx_text", 400),
            ("iigs.shr(320); f = bytearray(95 * 40)", "x = iigs.text_at(0, 0, 'W' * 40, 1, 2, f)", "tx_text", 400),
            ("iigs.shr(320); f = bytearray([0x7E]) * (95 * 32); s = ('W' * 40 + '\\n') * 6", "x = iigs.text_at(1, 0, s, 1, 2, f)", "tx_text", 400),
            ("iigs.shr(640); f = bytearray([0x7E]) * (95 * 16); s = ('W' * 80 + '\\n') * 12", "x = iigs.text_at(3, 0, s, 1, 2, f)", "tx_text", 700),
            // iigs.clip (deck #11): the clip's paths, with ragged edges
            ("iigs.shr(320); _ = iigs.clip(1, 0, 318, 199)", "iigs.clear(5)", "igb_clear", 70),
            ("iigs.shr(320); b = bytearray(32000); _ = iigs.clip(1, 0, 318, 199)", "iigs.blit(0, 0, 320, 200, b)", "bl_blit", 100),
            ("iigs.shr(320); b = bytearray(range(256)) * 125; _ = iigs.clip(1, 1, 318, 198)", "iigs.blit(0, 0, 320, 200, b, 5)", "bl_blit", 400),
            ("iigs.shr(640); _ = iigs.clip(1, 0, 638, 199)", "iigs.copy(0, 0, 639, 191, 0, 8)", "sc_copy", 100),
            ("iigs.shr(320); s = ('W' * 40 + '\\n') * 25; _ = iigs.clip(1, 1, 318, 198)", "x = iigs.text_at(0, 0, s, 1, 2)", "tx_text", 400),
            ("iigs.shr(320); s = ('W' * 40 + '\\n') * 25; _ = iigs.clip(3, 1, 316, 198)", "x = iigs.text_at(1, 0, s, 1, 2)", "tx_text", 400),
            // rect's xor (deck #13): the drag outline, a screen's size
            ("iigs.shr(320)", "iigs.rect(0, 0, 319, 199, 5, xor=True)", "igb_rect", 40),
            ("iigs.shr(640); _ = iigs.clip(1, 1, 637, 198)", "iigs.rect(0, 0, 639, 199, 3, True)", "igb_rect", 40),
            ("iigs.shr(320)", "g = iigs.grab(0, 0, 320, 200)", "gb_grab", 100),
            ("iigs.shr(640)", "g = iigs.grab(-320, -100, 1280, 160)", "gb_grab", 400),
        ] {
          for fast in [true, false] {
            let mut r = crate::threadsnake::Repl::boot().unwrap();
            assert_eq!(r.exec(&format!("import iigs; {mode}"), 600).unwrap().text, "");
            if !fast {
                // slow mode (CYAREG bit 7 clear): ~17,000 cycles a frame
                let c = crate::cpu::Bus::read(&mut r.m.sys, 0xC036);
                crate::cpu::Bus::write(&mut r.m.sys, 0xC036, c & 0x7F);
            }
            let entry = sym(native);
            let (mut on, mut last, mut gap, mut samples, mut ended) = (false, 0u64, 0u64, 0usize, false);
            let (mut lastt, mut gapt) = (0u64, 0u64);
            let o = r.exec_hook(draw, 3000, crate::threadsnake::EVERY, &mut |m| {
                let pc = (m.cpu.pbr as u32) << 16 | m.cpu.pc as u32;
                if pc == entry && !ended {
                    (on, last, lastt) = (true, m.cpu.cycles, m.sys.ticks);
                } else if on && (pc == tick || pc == sync || pc == done || pc == made || pc == tx_end || pc == gb_end) {
                    gap = gap.max(m.cpu.cycles - last);
                    gapt = gapt.max(m.sys.ticks - lastt);
                    (last, lastt) = (m.cpu.cycles, m.sys.ticks);
                    if pc == tick { samples += 1; }
                    if pc == done || pc == made || pc == tx_end || pc == gb_end { (on, ended) = (false, true); }
                }
            }).unwrap();
            assert_eq!(o.text, "", "{draw}");
            assert!(ended, "{draw}: never reached ig_none");
            let speed = if fast { "fast" } else { "slow" };
            let pct = gapt * 100 / FRAME_TICKS;
            eprintln!("{speed}, {mode}; {draw}: {samples} ticks, the widest gap {gap} cycles, {pct}% of a frame");
            if fast && gap > 9_900 { bad.push(format!("{draw}: samples {gap} cycles apart, a blank's length (~9,900) or more")); }
            if gapt * 4 > FRAME_TICKS * 3 { bad.push(format!("{draw} ({speed}): samples {pct}% of a frame apart, over 75%")); }
            if fast && samples > most { bad.push(format!("{draw}: {samples} ticks, over {most}")); }
          }
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }

    /// T6b U3b (#24, #25): ig_args clears its keyword list after each use,
    /// so a native given keywords (bi_kwok) without a list of its own
    /// refuses them. Probed on a ROM where palette takes keywords.
    #[test]
    fn iigs_a_native_without_its_own_keyword_list_refuses_keywords() {
        let src = SOURCE.replacen("        .byte 0, 1, 0, 0, 0     ; <text>, <shr> (mode=, clear=), <palette>",
                                  "        .byte 0, 1, 1, 0, 0     ; <text>, <shr> (mode=, clear=), <palette>", 1);
        assert_ne!(src, SOURCE, "bi_kwok's iigs row moved");
        let img = assemble(&src, ROM_BASE, ROM_SIZE, 0xFF).unwrap();
        let mut r = crate::threadsnake::Repl::boot_rom(img.bytes).unwrap();
        assert_eq!(r.exec("import iigs; iigs.shr(mode=320)", 600).unwrap().text, "");
        let o = r.exec("iigs.palette(0, 0, 0, mode=1)", 600).unwrap().text;
        assert!(o.ends_with("TypeError: palette() got an unexpected keyword argument 'mode'\n"), "{o}");
    }

    /// T6b U3: line, rect and fill against the Rust reference, byte for
    /// byte: the eight octants, both ends, clipping, corners swapped, a
    /// 640 line among 320 ones; a colour a touched line can't hold is
    /// refused before anything is written.
    #[test]
    fn iigs_line_rect_fill_match_the_reference() {
        for torture in [false, true] {
            let mut r = crate::threadsnake::Repl::boot().unwrap();
            if torture { r.torture(); }
            let b = if torture { 40_000 } else { 2_000 };
            r.exec("import iigs; iigs.shr(); iigs.scb(150, 0x80); iigs.scb(151, 0x80)", b).unwrap();
            let mut want = ShrRef::of(&r);
            let mut prog = String::from("import iigs\n");
            let ends = [(250, 130), (250, 70), (190, 10), (130, 10), (70, 70), (70, 130), (130, 190), (190, 190),
                        (160, 100), (-40, 260), (400, -30), (319, 199), (0, 0)];
            for (k, &e) in ends.iter().enumerate() {
                let c = (k % 3 + 1) as u8;
                want.line((160, 100), e, c);
                prog += &format!("iigs.line(160, 100, {}, {}, {c})\n", e.0, e.1);
            }
            want.line((-4096, 150), (4095, 151), 2);
            prog += "iigs.line(-4096, 150, 4095, 151, 2)\n";
            want.line((-4096, -4096), (4095, 4095), 3);
            prog += "iigs.line(-4096, -4096, 4095, 4095, 3)\n";
            want.fill((300, 199), (290, 140), 3);
            prog += "iigs.fill(300, 199, 290, 140, 3)\n";
            want.fill((-10, -10), (20, 5), 1);
            prog += "iigs.fill(-10, -10, 20, 5, 1)\n";
            want.fill((600, 150), (700, 151), 1);
            prog += "iigs.fill(600, 150, 700, 151, 1)\n";
            // U1-C3: whole-byte spans crossing the 640 lines, aligned in
            // both modes, in 320's only, and clipped wide
            for ((x0, y0), (x1, y1), c) in [((8, 140), (15, 160), 1), ((2, 145), (9, 155), 2), ((4, 146), (11, 154), 3),
                                            ((0, 148), (639, 153), 1), ((-3, 147), (1000, 152), 2), ((316, 149), (323, 152), 3)] {
                want.fill((x0, y0), (x1, y1), c);
                prog += &format!("iigs.fill({x0}, {y0}, {x1}, {y1}, {c})\n");
            }
            want.rect((10, 20), (5, 145), 2);
            prog += "iigs.rect(10, 20, 5, 145, 2)\n";
            want.rect((100, 149), (330, 152), 1);
            prog += "iigs.rect(100, 149, 330, 152, 1)\n";
            want.rect((40, 40), (40, 40), 3);
            prog += "iigs.rect(40, 40, 40, 40, 3)\n";
            r.load_program(&prog).unwrap();
            assert_eq!(r.exec("run()", b).unwrap().text, "");
            want.same(&r, "the drawing");
            // a colour the 640 lines can't hold: refused, nothing written
            let before = ShrRef::of(&r);
            for line in ["iigs.line(0, 140, 10, 160, 5)", "iigs.fill(0, 151, 0, 151, 4)", "iigs.rect(0, 100, 1, 200, 7)"] {
                let o = r.exec(line, b).unwrap().text;
                assert!(o.ends_with("ValueError: color must be in range(0, 4)\n"), "{line}: {o}");
            }
            before.same(&r, "nothing half-drawn");
            for line in ["iigs.line(0, 0, 4096, 0, 1)", "iigs.fill(-4097, 0, 0, 0, 1)", "iigs.line(-5000, 0, 10, 10, 1)"] {
                assert!(r.exec(line, b).unwrap().text.ends_with("ValueError: coordinate must be in range(-4096, 4096)\n"), "{line}");
            }
            // a full-screen fill is clear()
            r.exec("iigs.shr(); iigs.fill(319, 199, 0, 0, 6)", b).unwrap();
            assert!((0x2000..0x9D00).all(|a| e1(&r, a) == 0x66));
        }
    }

    /// Every forward use, in SOURCE's order, of a symbol below $100 in an
    /// instruction's operand that isn't long (`f:`, jsl/jml) or immediate:
    /// the assembler sizes such a forward reference absolute and never
    /// shrinks it, so with DBR = $FF a direct-page store goes into ROM,
    /// silently (T6b U4 met it in iigs.s; the verifier's fwdscan, mailbox
    /// #29, #30).
    fn forward_dp_uses(files: &[(&str, &str)]) -> Vec<String> {
        let img = assemble(&files.iter().map(|(_, t)| *t).collect::<String>(), ROM_BASE, ROM_SIZE, 0xFF).unwrap();
        let lines: Vec<(&str, usize, &str)> = files.iter()
            .flat_map(|(n, t)| t.lines().enumerate().map(move |(i, l)| (*n, i + 1, l))).collect();
        let ident = |c: char| c.is_ascii_alphanumeric() || c == '_';
        let mut defined: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
        for (k, (_, _, l)) in lines.iter().enumerate() {
            let name: &str = &l[..l.find(|c: char| !ident(c)).unwrap_or(l.len())];
            let rest = l[name.len()..].trim_start();
            if !name.is_empty() && (rest.starts_with('=') || rest.starts_with(':')) {
                defined.entry(name).or_insert(k);
            }
        }
        let mut bad = Vec::new();
        for (k, (f, i, l)) in lines.iter().enumerate() {
            let code = l.split(';').next().unwrap();
            let name_end = code.find(|c: char| !ident(c)).unwrap_or(code.len());
            if code[name_end..].trim_start().starts_with('=') { continue; }
            let code = code.split_once(':').filter(|(lab, _)| !lab.contains(' ') && !["f", "a", "z"].contains(lab)).map_or(code, |(_, r)| r).trim();
            let (mn, arg) = code.split_once(char::is_whitespace).map_or((code, ""), |(m, a)| (m, a.trim()));
            if mn.len() != 3 || mn.starts_with('.') || arg.starts_with('#') || arg.starts_with("f:")
                || ["jsl", "jml"].contains(&mn.to_ascii_lowercase().as_str()) { continue; }
            let arg: String = arg.split('"').step_by(2).collect();
            // (a small constant shifted into an address, CP_BANK<<16, is no
            // alias: only the token a << follows is skipped, #34)
            let shifted: Vec<&str> = arg.split("<<").map(|p| p.trim_end()).filter(|p| p.len() < arg.len())
                .map(|p| &p[p.rfind(|c: char| !ident(c)).map_or(0, |i| i + 1)..]).collect();
            for t in arg.split(|c: char| !ident(c)).filter(|t| !t.is_empty() && !t.starts_with(|c: char| c.is_ascii_digit()) && !shifted.contains(t)) {
                if let (Some(&d), Some(&v)) = (defined.get(t), img.symbols.get(t)) {
                    if d > k && v < 0x100 {
                        bad.push(format!("{f}:{i}: {}  ({t} = ${v:02X}, defined later)", l.trim()));
                    }
                }
            }
        }
        bad
    }

    /// T6b U4b: no direct-page alias is used before it's defined, in any
    /// file; the verifier's planted case (iigs.s's alias block moved to its
    /// end) is caught.
    #[test]
    fn no_direct_page_name_is_used_before_its_definition() {
        let bad = forward_dp_uses(FILES);
        assert!(bad.is_empty(), "{}", bad.join("\n"));
        let planted: Vec<(&str, String)> = FILES.iter().map(|(n, t)| {
            if *n != "threadsnake/iigs.s" { return (*n, t.to_string()); }
            let a = t.find("ig_x       = t1").expect("iigs.s's alias block");
            let b = a + t[a..].find("\n; mp:").expect("its end");
            (*n, format!("{}{}\n{}\n", &t[..a], &t[b..], &t[a..b]))
        }).collect();
        let refs: Vec<(&str, &str)> = planted.iter().map(|(n, t)| (*n, t.as_str())).collect();
        let bad = forward_dp_uses(&refs);
        assert!(bad.iter().any(|b| b.contains("ig_x")), "the planted case: {bad:?}");
        // and one behind a shift (the verifier's #34): zz_fa+(1<<0), zz_fa defined at the end
        let planted: Vec<(&str, String)> = FILES.iter().map(|(n, t)| {
            if *n != "threadsnake/iigs.s" { return (*n, t.to_string()); }
            let a = t.find("ig_text:\n").expect("ig_text");
            (*n, format!("{}ig_text:\n        sta zz_fa+(1<<0)\n{}zz_fa      = $44\n", &t[..a], &t[a + "ig_text:\n".len()..]))
        }).collect();
        let refs: Vec<(&str, &str)> = planted.iter().map(|(n, t)| (*n, t.as_str())).collect();
        let bad = forward_dp_uses(&refs);
        assert!(bad.iter().any(|b| b.contains("zz_fa")), "the shifted planted case: {bad:?}");
    }

    /// T6b U4: a reference for HGR, Applesoft's HCOLOR: bank 0's page 1
    /// ($2000-$3FFF, the rows interleaved), 7 dots a byte, bit 7 the colour
    /// group (HCOLOR 4-7); 1 and 5 light odd columns only, 2 and 6 even
    /// ones, 3 and 7 all, 0 and 4 none.
    struct HgrRef { mem: Vec<u8> }

    impl HgrRef {
        fn of(r: &crate::threadsnake::Repl) -> HgrRef {
            HgrRef { mem: r.m.sys.mem.fast[0x2000..0x4000].to_vec() }
        }
        fn put(&mut self, x: i32, y: i32, c: u8) {
            if !(0..280).contains(&x) || !(0..192).contains(&y) { return; }
            let a = crate::video::hires_addr(false, y as usize) - 0x2000 + x as usize / 7;
            let bit = 1u8 << (x % 7);
            let on = match c & 3 { 0 => false, 3 => true, 1 => x & 1 == 1, _ => x & 1 == 0 };
            let hi = if c >= 4 { 0x80 } else { 0 };
            self.mem[a] = (self.mem[a] & !bit & 0x7F) | if on { bit } else { 0 } | hi;
        }
        fn line(&mut self, (mut x0, mut y0): (i32, i32), (x1, y1): (i32, i32), c: u8) {
            let (dx, sx) = ((x1 - x0).abs(), if x0 < x1 { 1 } else { -1 });
            let (dy, sy) = (-(y1 - y0).abs(), if y0 < y1 { 1 } else { -1 });
            let mut err = dx + dy;
            loop {
                self.put(x0, y0, c);
                if x0 == x1 && y0 == y1 { break; }
                let e2 = 2 * err;
                if e2 >= dy { err += dy; x0 += sx; }
                if e2 <= dx { err += dx; y0 += sy; }
            }
        }
    }

    /// T6b U4: hgr, hplot, hline: the bytes at bank 0's row-interleaved
    /// addresses, Applesoft's HCOLOR by column parity, the dots the renderer
    /// shows, text() and an error putting the text switches back.
    #[test]
    fn iigs_hgr_hplot_hline() {
        for torture in [false, true] {
            let mut r = crate::threadsnake::Repl::boot().unwrap();
            if torture { r.torture(); }
            let b = if torture { 20_000 } else { 1_000 };
            let v0 = r.m.sys.video.clone();
            assert!(v0.text && !v0.hires);
            r.m.sys.mem.fast[0x2000..0x4000].fill(0x5A);
            assert_eq!(r.exec("import iigs; iigs.shr(); iigs.hgr()", b).unwrap().text, "");
            let v = r.m.sys.video.clone();
            assert!(!v.text && !v.mixed && !v.page2 && v.hires && r.m.sys.video.newvideo & 0x80 == 0, "full-screen HGR page 1, SHR off");
            assert!(r.m.sys.mem.fast[0x2000..0x4000].iter().all(|&x| x == 0), "cleared to black");
            let mut want = HgrRef::of(&r);
            let mut prog = String::from("import iigs\n");
            // isolated dots, so the renderer shows their colours: green, violet, orange, blue
            for (x, y, c) in [(21, 10, 1), (28, 20, 2), (35, 30, 5), (42, 40, 6), (0, 0, 3), (279, 191, 7), (100, 100, 1), (101, 101, 2)] {
                want.put(x, y, c);
                prog += &format!("iigs.hplot({x}, {y}, {c})\n");
            }
            for (a, z, c) in [((10, 150), (270, 120), 3), ((270, 150), (10, 180), 7), ((140, 50), (141, 191), 5), ((-50, -10), (300, 200), 6), ((0, 60), (279, 60), 4)] {
                want.line(a, z, c);
                prog += &format!("iigs.hline({}, {}, {}, {}, {c})\n", a.0, a.1, z.0, z.1);
            }
            prog += "for p in [(-1, 0), (280, 0), (0, -1), (0, 192), (10**6, 5)]:\n    iigs.hplot(p[0], p[1], 3)\n";
            r.load_program(&prog).unwrap();
            assert_eq!(r.exec("run()", b).unwrap().text, "");
            let got = HgrRef::of(&r);
            if let Some(i) = (0..0x2000).find(|&i| got.mem[i] != want.mem[i]) {
                panic!("$00:{:04X}: got {:02X}, expected {:02X}", 0x2000 + i, got.mem[i], want.mem[i]);
            }
            assert_eq!(r.m.sys.mem.fast[crate::video::hires_addr(false, 10) + 3], 0b0000_0001, "(21, 10): row 10's byte 3, bit 0, green (odd)");
            assert_eq!(r.m.sys.mem.fast[crate::video::hires_addr(false, 30) + 5], 0b1000_0001, "(35, 30): orange, bit 7 set");
            r.frames(2);
            let at = |r: &crate::threadsnake::Repl, x: usize, y: usize| r.m.sys.fb[(crate::video::BORDER_Y + y) * crate::video::FB_W + crate::video::BORDER_X + 40 + 2 * x];
            for (x, y, idx) in [(21, 10, 12), (28, 20, 3), (35, 30, 9), (42, 40, 6)] {
                assert_eq!(at(&r, x, y), crate::video::rgb12([0x000, 0xD03, 0x009, 0xD2D, 0x072, 0x555, 0x22F, 0x6AF, 0x850, 0xF60, 0xAAA, 0xF98, 0x1D0, 0xFF0, 0x4F9, 0xFFF][idx]), "({x}, {y})");
            }
            for (line, err) in [("iigs.hplot(0, 0, 8)", "ValueError: color must be in range(0, 8)"),
                                ("iigs.hline(0, 0, 4096, 0, 1)", "ValueError: coordinate must be in range(-4096, 4096)")] {
                let o = r.exec(line, b).unwrap().text;
                assert!(o.ends_with(&format!("{err}\n")), "{line}: {o}");
            }
            let v = r.m.sys.video.clone();
            assert_eq!((v.text, v.mixed, v.page2, v.hires, v.newvideo), (v0.text, v0.mixed, v0.page2, v0.hires, v0.newvideo),
                "an error at the prompt after hgr() puts every switch back, as text() does (#30)");
            r.exec("iigs.hgr()", b).unwrap();
            assert_eq!(r.exec("iigs.text()", b).unwrap().text, "");
            let v = r.m.sys.video.clone();
            assert_eq!((v.text, v.mixed, v.page2, v.hires, v.newvideo), (v0.text, v0.mixed, v0.page2, v0.hires, v0.newvideo), "text() puts the text switches back");
        }
    }

    /// T6b U5: the mouse. After import iigs, vm_poll's frame tick drains
    /// the ADB mouse into an absolute pointer, clamped to the SHR mode of
    /// the pointer's line, with the slot-4 screen holes kept current.
    #[test]
    fn iigs_the_mouse() {
        for torture in [false, true] {
            let mut r = crate::threadsnake::Repl::boot().unwrap();
            if torture { r.torture(); }
            let b = if torture { 20_000 } else { 1_000 };
            // before the import nothing reads it
            r.m.sys.adb.mouse_move(5, 5, false);
            r.exec("x = 1", b).unwrap();
            r.load_program("i = 0\nwhile i < 300:\n    i += 1\n").unwrap();
            r.exec("run()", b).unwrap();
            assert!(!r.m.sys.adb.mouse_idle(), "nothing read the mouse before import iigs");
            let mut mouse = |r: &mut crate::threadsnake::Repl| r.exec("print(iigs.mouse())", b).unwrap().text;
            r.exec("import iigs; iigs.shr()", b).unwrap();
            mouse(&mut r);
            for _ in 0..8 { r.m.sys.adb.mouse_move(-64, -64, false); }
            assert_eq!(mouse(&mut r), "(0, 0, False)\n");
            r.m.sys.adb.mouse_move(10, 20, false);
            assert_eq!(mouse(&mut r), "(10, 20, False)\n");
            r.m.sys.adb.mouse_move(-3, 5, true);
            assert_eq!(mouse(&mut r), "(7, 25, True)\n", "the button");
            let holes = |r: &crate::threadsnake::Repl| { let f = &r.m.sys.mem.fast; (u16::from_le_bytes([f[0x047C], f[0x057C]]), u16::from_le_bytes([f[0x04FC], f[0x05FC]])) };
            assert_eq!(holes(&r), (7, 25), "the slot-4 screen holes");
            // clamping at each edge, by the pointer's line's mode
            for _ in 0..8 { r.m.sys.adb.mouse_move(-64, -64, false); }
            assert_eq!(mouse(&mut r), "(0, 0, False)\n");
            for _ in 0..8 { r.m.sys.adb.mouse_move(63, 63, false); }
            assert_eq!(mouse(&mut r), "(319, 199, False)\n");
            r.exec("iigs.scb(199, 0x80)", b).unwrap();
            for _ in 0..8 { r.m.sys.adb.mouse_move(63, 0, false); }
            assert_eq!(mouse(&mut r), "(639, 199, False)\n", "a 640 line: 640 wide");
            // 20 reports between two calls, fed across frames (adb holds 8)
            r.exec("iigs.scb(199, 0)", b).unwrap();
            for _ in 0..8 { r.m.sys.adb.mouse_move(-64, -64, false); }
            assert_eq!(mouse(&mut r), "(0, 0, False)\n");
            r.load_program("import iigs\ni = 0\nwhile i < 3000:\n    i += 1\nprint(iigs.mouse())\n").unwrap();
            for c in b"run()\r" { r.press(*c); }
            for _ in 0..20 {
                while r.m.sys.adb.mouse_move_room() == 0 { r.frames(1); }
                r.m.sys.adb.mouse_move(1, 2, false);
            }
            let tx0 = r.m.sys.scc.b.tx.len();
            for _ in 0..b {
                if String::from_utf8_lossy(&r.m.sys.scc.b.tx[tx0..]).ends_with(">>> ") { break; }
                r.frames(1);
            }
            let out = String::from_utf8_lossy(&r.m.sys.scc.b.tx[tx0..]).into_owned();
            assert!(out.contains("(20, 40, False)"), "{out}");
            r.sync();
            // Pythia's mouse_to: in SHR, the pointer lands in mode pixels
            for _ in 0..40 {
                r.m.mouse_to(crate::video::BORDER_X as i32 + 200, crate::video::BORDER_Y as i32 + 60, true);
                r.exec("iigs.mouse()", b).unwrap();
            }
            assert_eq!(mouse(&mut r), "(100, 60, True)\n", "x 200 of 640 framebuffer pixels: 100 on a 320 line");
            // in text, the last SHR position and the live button
            let t = r.exec("iigs.text()", b).unwrap().text;
            assert_eq!(t, "", "text()");
            r.m.sys.adb.mouse_move(5, 5, false);
            assert_eq!(mouse(&mut r), "(100, 60, False)\n");
            // a reset forgets the pointer (#45)
            r.m.reset();
            r.frames(120);
            crate::cpu::Bus::write(&mut r.m.sys, crate::rom::TS_FLAGS as u32, crate::rom::TS_SERIAL);
            r.sync();
            assert_eq!(r.exec("import iigs; print(iigs.mouse())", b).unwrap().text, "(0, 0, False)\n", "after a reset");
        }
    }

    /// iigs.events (ts-deck #L4): `prog` run with run(); once it prints
    /// "go", `inject(r, k)` before each frame k until the prompt. What it
    /// printed after "go" comes back. Input goes in through the ADB GLU
    /// (m.sys.adb), as a person's does, not the type-ahead queue.
    fn ev_run(r: &mut crate::threadsnake::Repl, prog: &str, budget: u64, inject: &mut dyn FnMut(&mut crate::threadsnake::Repl, u64)) -> String {
        r.load_program(prog).unwrap();
        let tx0 = r.m.sys.scc.b.tx.len();
        let out = |r: &crate::threadsnake::Repl| String::from_utf8_lossy(&r.m.sys.scc.b.tx[tx0..]).into_owned();
        for c in b"run()\r" { r.press(*c); }
        let mut f = 0;
        while !out(r).contains("go\n") {
            assert!(f < 600, "no go: {}", out(r));
            r.frames(1);
            f += 1;
        }
        let mut k = 0;
        while !out(r).ends_with(">>> ") {
            assert!(k < budget, "still running after {budget} frames: {}", out(r));
            inject(r, k);
            r.frames(1);
            k += 1;
        }
        r.sync();
        let o = out(r);
        o[o.find("go\n").unwrap() + 3..o.len() - 4].to_string()
    }

    /// A loop whose iterations take 4+ frames: a full-screen fill (a long
    /// native: its ticks sample the clock) and a wait to the 4th frame.
    const EV_SLOW: &str = "import iigs\niigs.shr()\n\
        def slow():\n    t0 = iigs.ticks()\n    iigs.fill(0, 0, 319, 199, t0 & 15)\n    while iigs.ticks() - t0 < 4:\n        pass\n";

    /// A 1-frame click in a loop of 4-frame iterations is captured, down
    /// and up, each with the pointer where it was; at every phase of the
    /// iteration. (Polling mouse() once an iteration sees none of them:
    /// the verifier's V-b.)
    #[test]
    fn iigs_events_catch_a_one_frame_click_in_a_slow_loop() {
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        let prog = format!("{EV_SLOW}iigs.events(True)\ngot = []\nn = 0\nprint('go')\n\
            t = iigs.ticks()\nwhile iigs.ticks() - t < 90:\n    slow()\n    n += 1\n    got.extend(iigs.events())\n\
            print(got)\nprint((iigs.ticks() - t) // n)\n");
        // the pointer to (10, 20) first, the button up
        r.exec("import iigs; iigs.shr()", 600).unwrap();
        for _ in 0..8 { r.m.sys.adb.mouse_move(-64, -64, false); }
        r.frames(3);
        r.m.sys.adb.mouse_move(10, 20, false);
        r.frames(3);
        let mut want = Vec::new();
        let (mut x, mut y) = (10, 20);
        for i in 0..5 {
            x += 3 + i;
            y += 2;
            want.push(format!("('down', {x}, {y}), ('up', {x}, {y})"));
        }
        let o = ev_run(&mut r, &prog, 400, &mut |r, k| {
            // a click every 9 frames from frame 5: each 1 frame down, at
            // a new place, landing at each phase of the 4-frame loop
            if k >= 5 && (k - 5) % 9 == 0 && (k - 5) / 9 < 5 {
                let i = ((k - 5) / 9) as i32;
                r.m.sys.adb.mouse_move(3 + i, 2, true);
            } else if k >= 6 && (k - 6) % 9 == 0 && (k - 6) / 9 < 5 {
                r.m.sys.adb.mouse_move(0, 0, false);
            }
        });
        let mut lines = o.lines();
        assert_eq!(lines.next().unwrap(), format!("[{}]", want.join(", ")));
        let per: u32 = lines.next().unwrap().parse().unwrap();
        assert!(per >= 4, "an iteration took {per} frames");
    }

    /// A burst of 5 keys a frame apart, in 4-frame iterations, arrives
    /// whole and in order, each with its modifiers ($C025: shift 1,
    /// control 2, Option $40, Open-Apple $80).
    #[test]
    fn iigs_events_keep_a_key_burst_in_order_with_modifiers() {
        use crate::adb::modkey::*;
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        let prog = format!("{EV_SLOW}iigs.events(True)\ngot = []\nprint('go')\n\
            t = iigs.ticks()\nwhile iigs.ticks() - t < 60:\n    slow()\n    got.extend(iigs.events())\nprint(got)\n");
        let keys = [(b'a', 0), (b'B', SHIFT), (4u8, CONTROL), (b'e', COMMAND), (b'f', OPTION | SHIFT | CAPS)];
        let o = ev_run(&mut r, &prog, 400, &mut |r, k| {
            let k = k as usize;
            if (10..15).contains(&k) {
                let (c, m) = keys[k - 10];
                r.m.sys.adb.modifiers = m;
                r.m.sys.adb.key_down(c);
            } else if k == 15 {
                r.m.sys.adb.modifiers = 0;
            }
            if (11..16).contains(&k) { r.m.sys.adb.key_up(); }
        });
        assert_eq!(o.trim(), "[('key', 97, 0), ('key', 66, 1), ('key', 4, 2), ('key', 101, 128), ('key', 102, 65)]",
            "caps lock (4) is not a modifier events() reports");
    }

    /// Ctrl-C still stops a capturing program (KeyboardInterrupt, as
    /// today: never queued); and >>> ends the capture, so the next line's
    /// keys reach the REPL.
    #[test]
    fn iigs_events_leave_ctrl_c_and_the_prompt_alone() {
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        let prog = format!("{EV_SLOW}iigs.events(True)\nprint('go')\nwhile True:\n    slow()\n");
        let o = ev_run(&mut r, &prog, 300, &mut |r, k| {
            if k == 20 { r.m.sys.adb.key_down(3); }
            if k == 21 { r.m.sys.adb.key_up(); }
        });
        assert!(o.contains("KeyboardInterrupt"), "{o}");
        // and from a long native's tick: the key lands mid-fill
        let prog = "import iigs\niigs.shr()\niigs.events(True)\nprint('go')\nwhile True:\n    iigs.fill(0, 0, 319, 199, 1)\n";
        let o = ev_run(&mut r, prog, 300, &mut |r, k| {
            if k == 7 { r.m.sys.adb.key_down(3); }
            if k == 8 { r.m.sys.adb.key_up(); }
        });
        assert!(o.contains("KeyboardInterrupt"), "{o}");
        // show3200(frames=0) while capturing: the key is events()', so it
        // waits on (docs/threadsnake-deviations.md); Ctrl-C ends it
        let prog = "import iigs\np = bytearray(32000)\nq = bytearray(6400)\niigs.events(True)\nprint('go')\n\
            iigs.show3200(p, q)\nprint('back')\n";
        let o = ev_run(&mut r, prog, 300, &mut |r, k| {
            if k == 20 { r.m.sys.adb.key_down(b'x'); r.m.sys.adb.key_up(); }
            if k == 90 { r.m.sys.adb.key_down(3); r.m.sys.adb.key_up(); }
        });
        assert!(!o.contains("back") && o.contains("KeyboardInterrupt"), "{o}");
        // at >>>: capture is off, a key typed goes to the line
        r.exec("iigs.events(True)", 600).unwrap();
        r.m.sys.adb.key_down(b'7');
        r.m.sys.adb.key_up();
        r.frames(10);
        assert_eq!(r.exec("", 600).unwrap().text, "7\n", "the key reached the REPL");
        assert_eq!(r.exec("print(iigs.events())", 600).unwrap().text, "[]\n");
    }

    /// Keys a frame apart while the VM runs straight-line code (no call, no
    /// back edge) for over a frame: vm_poll's own samples fall between the
    /// frame crossings, and a key taken only at a crossing was overwritten
    /// by the next (deck-impl #16: 'x' of a, x, y, measured on deck's
    /// on_key). vm_poll hands a waiting key to the capture at every poll.
    #[test]
    fn iigs_events_take_a_key_at_any_poll_not_only_a_frames() {
        // a loop turn of k attribute reads in one expression, with a
        // vm_poll only at the back edge; k calibrated so a turn is 0.6-0.9
        // of a frame (polls under a frame apart, rarely in a blank),
        // whatever an attribute read costs today
        let prog = |k: usize| {
            let sum = vec!["o.abcdefghijk"; k].join(" + ");
            format!("import iigs\nclass O: pass\no = O()\no.abcdefghijk = 1\niigs.events(True)\ngot = []\nprint('go')\n\
                t = iigs.ticks()\nn = 0\nwhile iigs.ticks() - t < 60:\n    x = {sum}\n    n += 1\n    got.extend(iigs.events())\n\
                print(''.join([chr(e[1]) for e in got]), n)\n")
        };
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        let turns = |o: &str| -> u32 { o.split_whitespace().last().unwrap().parse().unwrap() };
        let k = (2..60).step_by(2).find(|&k| {
            let n = turns(&ev_run(&mut r, &prog(k), 400, &mut |_, _| {}));
            (67..=100).contains(&n)
        }).expect("a turn of 0.6-0.9 frame");
        let o = ev_run(&mut r, &prog(k), 400, &mut |r, f| {
            if (10..16).contains(&f) { r.m.sys.adb.key_down(b"axyzw!"[f as usize - 10]); r.m.sys.adb.key_up(); }
        });
        let (keys, n) = o.trim().split_once(' ').unwrap();
        assert_eq!(keys, "axyzw!", "{k} reads a turn, {n} turns in 60 frames");
    }

    /// Past 32 events the newest are dropped and counted, reported once
    /// as ('dropped', n) after the rest.
    #[test]
    fn iigs_events_count_what_overflows() {
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        let prog = format!("{EV_SLOW}iigs.events(True)\nprint('go')\n\
            t = iigs.ticks()\nwhile iigs.ticks() - t < 70:\n    slow()\nprint(iigs.events())\nprint(iigs.events())\n");
        let o = ev_run(&mut r, &prog, 400, &mut |r, k| {
            if (5..45).contains(&k) {
                r.m.sys.adb.key_down(b'A' + (k as u8 - 5) % 26);
                r.m.sys.adb.key_up();
            }
        });
        let want: Vec<String> = (0..32).map(|i| format!("('key', {}, 0)", b'A' + i % 26)).collect();
        assert_eq!(o, format!("[{}, ('dropped', 8)]\n[]\n", want.join(", ")));
    }

    /// Keys typed ahead are captured too: KEYIN's queue ($03B0, which
    /// Repl::press and the type-ahead tests write directly) gives a burst
    /// of 20 (more than its 15) whole and in order, mods 0, among the
    /// keyboard's; a Ctrl-C there still interrupts. And the app's agent
    /// keys for a running program (pythia_host::feed_keyboard, the ADB
    /// latch, --agent-keyboard) arrive whole, each answered as taken.
    /// (pythia_host::enqueue_key is the Applesoft demo hook's queue, $0380:
    /// not Threadsnake's.)
    #[test]
    fn iigs_events_take_the_agents_typed_keys() {
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        let prog = format!("{EV_SLOW}iigs.events(True)\ngot = []\nprint('go')\n\
            t = iigs.ticks()\nwhile iigs.ticks() - t < 80:\n    slow()\n    got.extend(iigs.events())\n\
            print(''.join([chr(e[1]) for e in got if e[0] == 'key']), set([e[2] for e in got]))\n");
        let room = |r: &crate::threadsnake::Repl| {
            let f = &r.m.sys.mem.fast;
            (f[KEYQ_TAIL as usize] as u16 + 1) % KEYQ_LEN != f[KEYQ_HEAD as usize] as u16
        };
        let text = b"hello, deck fields!!";
        let mut sent = 0;
        let o = ev_run(&mut r, &prog, 400, &mut |r, k| {
            if k == 3 { r.m.sys.adb.key_down(b'<'); r.m.sys.adb.key_up(); }
            if (5..40).contains(&k) {
                while sent < text.len() && room(r) {
                    r.press(text[sent]);
                    sent += 1;
                }
            }
            if k == 50 { r.m.sys.adb.key_down(b'>'); r.m.sys.adb.key_up(); }
        });
        assert_eq!(o, "<hello, deck fields!!> {0}\n");
        // the app's agent keys, paced on the latch
        r.m.agent_keys = Some(b"type me".iter().enumerate().map(|(i, &c)| (i as u16, c)).collect());
        let o = ev_run(&mut r, &prog, 400, &mut |r, _| crate::pythia_host::feed_keyboard(&mut r.m, 4));
        assert_eq!(o, "type me {0}\n");
        assert!(r.m.agent_keys.as_ref().unwrap().is_empty() && r.m.agent_key_inflight.is_none(), "each taken");
        r.m.agent_keys = None;
        let prog = format!("{EV_SLOW}iigs.events(True)\nprint('go')\nwhile True:\n    slow()\n");
        let o = ev_run(&mut r, &prog, 300, &mut |r, k| {
            if k == 10 { for c in [b'a', 3, b'b'] { r.press(c); } }
        });
        assert!(o.contains("KeyboardInterrupt"), "{o}");
    }

    /// iigs.wait also ends on a pointer move while capturing (deck: after
    /// a quiet spell the cursor's first move lagged up to 4 frames): a
    /// move with no button change queues no event, so it returns False,
    /// within a frame; mouse() has the move. Capture off, a move doesn't.
    #[test]
    fn iigs_wait_wakes_on_a_pointer_move_while_capturing() {
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        let prog = "import iigs\niigs.shr()\niigs.events(True)\nm0 = iigs.mouse()\nprint('go')\nt = iigs.ticks()\n\
            w = iigs.wait(600)\nprint(w, iigs.ticks() - t, iigs.mouse()[0] - m0[0], iigs.events())\n";
        let o = ev_run(&mut r, prog, 700, &mut |r, k| if k == 60 { r.m.sys.adb.mouse_move(5, 0, false); });
        let f: Vec<&str> = o.split_whitespace().collect();
        let d: i64 = f[1].parse().unwrap();
        assert_eq!((f[0], f[2], f[3]), ("False", "5", "[]"), "{o}");
        assert!((60..=62).contains(&d), "woke {d} frames in, the move at ~60: {o}");
        // capture off: a move doesn't end it
        let o = r.exec("iigs.events(False); t = iigs.ticks(); print(iigs.wait(20), iigs.ticks() - t)", 600).unwrap().text;
        assert!(o == "False 20\n" || o == "False 21\n", "{o}");
    }

    /// iigs.wait(frames) sleeps until an event is queued or the frames
    /// pass: True if events wait. An event wakes it within a frame;
    /// capture off, it waits the frames; its argument is checked.
    #[test]
    fn iigs_wait_wakes_on_an_event_or_its_frames() {
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        let prog = "import iigs\niigs.events(True)\nprint('go')\nt = iigs.ticks()\nw = iigs.wait(600)\n\
            print(w, iigs.ticks() - t, iigs.events())\n";
        let o = ev_run(&mut r, prog, 700, &mut |r, k| if k == 30 { r.m.sys.adb.key_down(b'k'); r.m.sys.adb.key_up(); });
        let (head, rest) = o.split_once(' ').unwrap();
        let (d, evs) = rest.split_once(' ').unwrap();
        let d: i64 = d.parse().unwrap();
        assert_eq!((head, evs), ("True", "[('key', 107, 0)]\n"), "{o}");
        assert!((29..=32).contains(&d), "woke {d} frames in, the key at ~30: {o}");
        // no event: its frames, False; capture off the same; events waiting: at once
        let o = r.exec("t = iigs.ticks(); print(iigs.wait(20), iigs.ticks() - t)", 600).unwrap().text;
        assert!(o == "False 20\n" || o == "False 21\n", "{o}");
        let o = r.exec("iigs.events(True); t = iigs.ticks(); print(iigs.wait(20), iigs.ticks() - t)", 600).unwrap().text;
        assert!(o == "False 20\n" || o == "False 21\n", "{o}");
        let o = r.exec("iigs.events(True); t = iigs.ticks(); print(iigs.wait(0), iigs.ticks() - t)", 600).unwrap().text;
        assert!(o == "False 0\n" || o == "False 1\n", "{o}");
        for (line, err) in [("iigs.wait(-1)", "ValueError: frames must be in range(0, 32768)"),
                            ("iigs.wait(32768)", "ValueError: frames must be in range(0, 32768)"),
                            ("iigs.wait('a')", "TypeError: 'str' object cannot be interpreted as an integer"),
                            ("iigs.wait()", "TypeError: wait expected 1 argument, got 0")] {
            let o = r.exec(line, 600).unwrap().text;
            assert!(o.ends_with(&format!("{err}\n")), "{line}: {o}");
        }
    }

    /// deck's idle loop on iigs.wait costs under 3% of a frame's cycles
    /// outside the wait (deck-impl measured 34% spinning in Python), and
    /// Ctrl-C stops it.
    #[test]
    fn iigs_wait_makes_an_idle_loop_cheap() {
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        let prog = "import iigs\niigs.shr()\niigs.events(True)\ndef handle(evs):\n    for e in evs:\n        pass\n\
            print('go')\nwhile True:\n    iigs.wait(60)\n    handle(iigs.events())\n";
        r.load_program(prog).unwrap();
        let tx0 = r.m.sys.scc.b.tx.len();
        for c in b"run()\r" { r.press(*c); }
        while !String::from_utf8_lossy(&r.m.sys.scc.b.tx[tx0..]).contains("go\n") { r.frames(1); }
        let (entry, exit) = (sym("ev_wait"), sym("ev_waitx"));
        let (mut inside, mut last, mut outside, mut start, mut waits) = (false, 0u64, 0u64, None, 0);
        for _ in 0..300 {
            r.m.run_frame_each(&mut |m| {
                let pc = (m.cpu.pbr as u32) << 16 | m.cpu.pc as u32;
                if pc == entry && !inside {
                    if start.is_none() { start = Some(m.cpu.cycles); } else { outside += m.cpu.cycles - last; }
                    inside = true;
                    waits += 1;
                } else if pc == exit && inside {
                    inside = false;
                    last = m.cpu.cycles;
                }
            });
        }
        let total = r.m.cpu.cycles - start.unwrap();
        let pct = outside as f64 * 100.0 / total as f64;
        eprintln!("idle loop: {waits} waits, {outside} of {total} cycles outside wait ({pct:.2}%)");
        assert!(waits >= 4, "{waits} waits in 300 frames");
        assert!(pct < 3.0, "{pct:.2}% of the frames' cycles outside wait");
        r.m.sys.adb.key_down(3);
        r.m.sys.adb.key_up();
        let o = r.exec("", 300).unwrap().text;
        assert!(o.contains("KeyboardInterrupt"), "{o}");
    }

    /// With capture off (never on, or switched off) $C000 is the
    /// program's, as before; and events() checks its arguments.
    #[test]
    fn iigs_events_off_leave_the_keyboard_to_the_program() {
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        for setup in ["", "iigs.events(True)\niigs.events(False)\n"] {
            let prog = format!("{EV_SLOW}{setup}print('go')\nwhile peek(0xC000) < 128:\n    slow()\nprint(peek(0xC000) & 127)\npoke(0xC010, 0)\n");
            let o = ev_run(&mut r, &prog, 300, &mut |r, k| {
                if k == 9 { r.m.sys.adb.key_down(b'q'); r.m.sys.adb.key_up(); }
            });
            assert_eq!(o, "113\n", "{setup:?}");
        }
        let o = r.exec("print(iigs.events(None), iigs.events(True), iigs.events(False))", 600).unwrap().text;
        assert_eq!(o, "[] None None\n");
        let o = r.exec("iigs.events(1, 2)", 600).unwrap().text;
        assert!(o.ends_with("TypeError: events expected at most 1 argument, got 2\n"), "{o}");
        // on's truth is Python's for what native code can judge (an int,
        // a str, a list, a plain instance: true); an instance whose class
        // has __bool__ or __len__ is the dispatch table's NOPL argument
        // truth, the loud SystemError (docs/threadsnake-deviations.md)
        assert_eq!(r.exec("class P: pass", 600).unwrap().text, "");
        assert_eq!(r.exec("class B: __bool__ = lambda self: False", 600).unwrap().text, "");
        let on = sym("ev_on");
        for (arg, want) in [("1", "1\n"), ("''", "0\n"), ("[0]", "1\n"), ("P()", "1\n")] {
            let line = format!("iigs.events({arg}); print(peek({on}))");
            assert_eq!(r.exec(&line, 600).unwrap().text, want, "{line}");
        }
        let o = r.exec("iigs.events(B())", 600).unwrap().text;
        assert_eq!(o, "SystemError: a Python frame is needed outside a restartable operation\n");
    }

    /// T6b U7: examples/paint.py on the emulator: Pythia's mouse_to drags
    /// with the button down and the line appears; a key clears; Ctrl-C ends
    /// it in text.
    #[test]
    fn example_paint_draws_where_the_mouse_is_dragged() {
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        r.load_program(include_str!("../examples/paint.py")).unwrap();
        for c in b"run()\r" { r.press(*c); }
        while r.m.sys.video.newvideo & 0x80 == 0 { r.frames(1); }
        let (bx, by) = (crate::video::BORDER_X as i32, crate::video::BORDER_Y as i32);
        let to = |r: &mut crate::threadsnake::Repl, x: i32, y: i32, down: bool, n: usize| {
            for _ in 0..n { r.m.mouse_to(bx + 2 * x, by + y, down); r.frames(1); }
        };
        to(&mut r, 40, 50, false, 30);
        to(&mut r, 40, 50, true, 10);
        to(&mut r, 120, 50, true, 40);
        to(&mut r, 120, 50, false, 10);
        let pix = |r: &crate::threadsnake::Repl, x: usize, y: usize| { let b = e1(r, 0x2000 + y * 160 + x / 2); if x & 1 == 0 { b >> 4 } else { b & 15 } };
        let lit = (40..=120).filter(|&x| pix(&r, x, 50) == 15).count();
        assert!(lit >= 75, "the drag drew line 50 from 40 to 120: {lit} of 81 lit");
        assert_eq!(pix(&r, 80, 100), 0, "and nothing elsewhere");
        r.m.sys.adb.key_down(b' ');
        r.m.sys.adb.key_up();
        r.frames(20);
        assert!((0x2000..0x9D00).all(|a| e1(&r, a) == 0), "a key cleared it");
        r.sync();
        r.press(3);
        let o = r.exec("1", 600).unwrap().text;
        assert!(o.contains("KeyboardInterrupt"), "{o}");
        assert_eq!(r.m.sys.video.newvideo & 0x80, 0, "Ctrl-C: back to text");
    }

    /// T6b U7: examples/sonata.py on the emulator (mailbox #64): both hands
    /// from play(), each note starting within a frame of its place across 3
    /// bars, at its pitch; the picture there and its palette turning; the
    /// mouse playing and drawing a third voice; Ctrl-C ending it all.
    #[test]
    fn example_sonata_plays_in_time_with_its_picture() {
        let src = include_str!("../examples/sonata.py");
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        r.load_program(src).unwrap();
        r.sync();
        for c in b"run()\r" { r.press(*c); }
        let mut first: [Option<u32>; 2] = [None, None];
        for f in 0..20_000 {
            for v in 0..2 { if first[v].is_none() && sounding(&r, v) { first[v] = Some(f); } }
            if first.iter().all(|x| x.is_some()) { break; }
            r.frames(1);
        }
        assert!(sounding(&r, 0) && sounding(&r, 1), "both hands sound");
        assert!(first[0].unwrap().abs_diff(first[1].unwrap()) <= 1, "the hands start together: {first:?}");
        // 3 bars: 288 frames of both voices, (sounding, F, resolution)
        let mut log: [Vec<(bool, u16, u8)>; 2] = [Vec::new(), Vec::new()];
        let pal0 = palette0(&r);
        for _ in 0..300 {
            for v in 0..2 { log[v].push((sounding(&r, v), voice(&r, v).freq, voice(&r, v).size & 7)); }
            r.frames(1);
        }
        assert_ne!(palette0(&r), pal0, "the palette turns");
        // the expected starts: each note d * 6 frames on from the last
        let rh = [8, 4, 4, 6, 1, 1, 8, 8, 4, 4, 4, 2, 2, 8, 4, 2, 2, 8, 16];
        for (v, durs) in [(0usize, rh.to_vec()), (1, vec![2; 48])] {
            let starts: Vec<usize> = (1..log[v].len()).filter(|&i| log[v][i].0 && !log[v][i - 1].0).collect();
            let mut want = Vec::new();
            let mut at = 0;
            for d in durs.iter().cycle() {
                at += d * 6;
                if at >= 288 { break; }
                want.push(at);
            }
            assert!(starts.len() >= want.len(), "voice {v}: {} starts, {} expected", starts.len(), want.len());
            for (k, w) in want.iter().enumerate() {
                assert!((starts[k] as i32 - *w as i32).abs() <= 1, "voice {v}, note {}: at {}, want {w} (+-1)", k + 1, starts[k]);
            }
        }
        // pitches: the RH's first note (C5) and the LH's first (C3)
        let rate = |e: (bool, u16, u8)| e.1 as f64 * 74574.0 / (1u64 << (17 + e.2)) as f64;
        assert!((rate(log[0][1]) - 523.25).abs() < 1.6, "RH C5: {}", rate(log[0][1]));
        assert!((rate(log[1][1]) - 130.81).abs() < 0.4, "LH C3: {}", rate(log[1][1]));
        // the mouse: button down at x 160 plays PENT[5] (C5) and draws there
        let (bx, by) = (crate::video::BORDER_X as i32, crate::video::BORDER_Y as i32);
        for _ in 0..40 { r.m.mouse_to(bx + 320, by + 120, true); r.frames(1); }
        assert!(sounding(&r, 2), "the mouse's voice");
        assert!((rate((true, voice(&r, 2).freq, voice(&r, 2).size & 7)) - 523.25).abs() < 1.6);
        let b = e1(&r, 0x2000 + 120 * 160 + 80);
        assert_eq!(b >> 4, 15, "drawn where the pointer is");
        assert_eq!(r.m.sys.video.newvideo & 0x80, 0x80);
        // Ctrl-C: text, every voice silent
        let tx0 = r.m.sys.scc.b.tx.len();
        r.press(3);
        settle(&mut r, tx0);
        assert_eq!(r.m.sys.video.newvideo & 0x80, 0);
        assert!((0..8).all(|v| !sounding(&r, v)));
    }

    /// The frequency in `samples` (44.1 kHz), from its rising zero
    /// crossings: (crossings - 1) over the time between the first and last.
    fn tone_hz(samples: &[f32]) -> f64 {
        let up: Vec<usize> = samples.windows(2).enumerate().filter(|(_, w)| w[0] < 0.0 && w[1] >= 0.0).map(|(i, _)| i).collect();
        assert!(up.len() > 3, "no tone: {} rising crossings", up.len());
        (up.len() - 1) as f64 * crate::sound::OUT_RATE as f64 / (up[up.len() - 1] - up[0]) as f64
    }

    /// T6b U6: tone(hz, frames) plays one DOC oscillator and returns when
    /// the note ends, halted; Ctrl-C halts it (caught or not); its ranges.
    #[test]
    fn iigs_tone() {
        for torture in [false, true] {
            let mut r = crate::threadsnake::Repl::boot().unwrap();
            if torture { r.torture(); }
            let b = if torture { 20_000 } else { 1_000 };
            r.exec("import iigs", b).unwrap();
            let halted = |r: &crate::threadsnake::Repl| r.m.sys.sound.osc.iter().all(|o| o.ctrl & 1 == 1);
            for hz in [110u32, 440, 1760] {
                r.m.sys.sound.samples.clear();
                let out = r.exec(&format!("iigs.tone({}, 30)", hz * 100), b).unwrap();
                assert_eq!(out.text, "", "{hz}");
                assert!(out.frames >= 30, "{hz}: returned after {} frames, before the note ended", out.frames);
                let got = tone_hz(&r.m.sys.sound.samples);
                assert!((got - hz as f64).abs() <= hz as f64 * 0.02, "{hz} Hz: measured {got:.1}");
                assert!(halted(&r), "{hz}: the oscillator halted after it");
            }
            for (line, err) in [("iigs.tone(1999, 1)", "ValueError: pitch must be in range(2000, 1000001), hundredths of a Hz"),
                                ("iigs.tone(1000001, 1)", "ValueError: pitch must be in range(2000, 1000001), hundredths of a Hz"),
                                ("iigs.tone(0, 1)", "ValueError: pitch must be in range(2000, 1000001), hundredths of a Hz"),
                                ("iigs.tone(44000, 0)", "ValueError: frames must be in range(1, 3601)"),
                                ("iigs.tone(44000, 3601)", "ValueError: frames must be in range(1, 3601)")] {
                let o = r.exec(line, b).unwrap().text;
                assert!(o.ends_with(&format!("{err}\n")), "{line}: {o}");
            }
            // Ctrl-C at frame 30 of a 600-frame tone: KeyboardInterrupt, and silence
            for prog in ["import iigs\niigs.tone(44000, 600)\n", "import iigs\ntry:\n    iigs.tone(44000, 600)\nexcept KeyboardInterrupt:\n    print('caught')\n"] {
                r.load_program(prog).unwrap();
                r.sync();
                for c in b"run()\r" { r.press(*c); }
                for _ in 0..b {
                    if !halted(&r) { break; }
                    r.frames(1);
                }
                assert!(!halted(&r), "{prog}: the tone started");
                r.frames(30);
                assert!(!halted(&r), "{prog}: still sounding at frame 30");
                r.press(3);
                r.frames(10);
                assert!(halted(&r), "{prog}: Ctrl-C halted it");
                let o = r.exec("1", b).unwrap().text;
                assert!(o.contains(if prog.contains("try") { "caught" } else { "KeyboardInterrupt" }), "{prog}: {o}");
            }
        }
    }

    /// Run until a program started with press() is back at a >>> newer than
    /// serial byte tx0 (taken before the keys), then forget its output (an
    /// exec here could return at an older prompt).
    fn settle(r: &mut crate::threadsnake::Repl, tx0: usize) {
        let done = |r: &crate::threadsnake::Repl| r.m.sys.scc.b.tx.len() > tx0 && r.m.sys.scc.b.tx.ends_with(b">>> ");
        for _ in 0..20_000 {
            if done(r) { break; }
            r.frames(1);
        }
        assert!(done(r), "the program didn't end");
        r.sync();
    }

    /// T6b U6b: frame by frame, voice v's (sounding, F) while a program
    /// started with press() runs, until it is back at >>>.
    fn voice_log(r: &mut crate::threadsnake::Repl, v: usize, max: usize) -> Vec<(bool, u16)> {
        let tx0 = r.m.sys.scc.b.tx.len();
        let mut log = Vec::new();
        for _ in 0..max {
            r.frames(1);
            log.push((sounding(r, v), voice(r, v).freq ^ ((voice(r, v).size as u16 & 7) << 13)));
            if r.m.sys.scc.b.tx.len() > tx0 && r.m.sys.scc.b.tx.ends_with(b">>> ") { break; }
        }
        log
    }

    /// The frames (from the first sounding one) where the log's (sounding, F) changes.
    fn changes(log: &[(bool, u16)]) -> Vec<usize> {
        let start = log.iter().position(|e| e.0).expect("it sounded");
        (start + 1..log.len()).filter(|&i| log[i] != log[i - 1]).map(|i| i - start).collect()
    }

    /// T6b U6b: play() runs a track in the background: its notes' boundaries
    /// within a frame, the same while full-screen fills run; chords; loop;
    /// playing(); stop(v); >>> ends it; tone() over it; the copy; ranges.
    #[test]
    fn iigs_play() {
        for torture in [false, true] {
            let mut r = crate::threadsnake::Repl::boot().unwrap();
            if torture { r.torture(); }
            let b = if torture { 40_000 } else { 2_000 };
            r.exec("import iigs; iigs.shr()", b).unwrap();
            let track = "[(44000, 20), (0, 10), (55000, 20), (66000, 20)]";
            let want = [20, 30, 50, 70];
            // a plain loop, then a loop of fills: the same boundaries, +-1
            for body in ["    i = 0\n    while i < 30:\n        i += 1\n", "    iigs.fill(0, 0, 319, 199, 1)\n"] {
                r.load_program(&format!("import iigs\niigs.play({track})\nwhile iigs.playing():\n{body}print(iigs.playing())\n")).unwrap();
                r.sync();
                // play()'s entry: the frame ig_t0 (its time base, #76) takes
                // a value; the sentinel can't be one ig_fc reaches here.
                let t0a = { let img = assemble(SOURCE, ROM_BASE, ROM_SIZE, 0xFF).unwrap(); img.symbols["ig_t0"] };
                crate::cpu::Bus::write(&mut r.m.sys, t0a, 0xFF);
                crate::cpu::Bus::write(&mut r.m.sys, t0a + 1, 0xFF);
                for c in b"run()\r" { r.press(*c); }
                let mut entry = None;
                let tx0 = r.m.sys.scc.b.tx.len();
                let mut log = Vec::new();
                for f in 0..b as usize {
                    r.frames(1);
                    if entry.is_none() && (crate::cpu::Bus::read(&mut r.m.sys, t0a) != 0xFF || crate::cpu::Bus::read(&mut r.m.sys, t0a + 1) != 0xFF) { entry = Some(f); }
                    log.push((sounding(&r, 0), voice(&r, 0).freq ^ ((voice(&r, 0).size as u16 & 7) << 13)));
                    if r.m.sys.scc.b.tx.len() > tx0 && r.m.sys.scc.b.tx.ends_with(b">>> ") { break; }
                }
                let got = changes(&log);
                assert_eq!(got.len(), 4, "{body}: {got:?}");
                if !torture {
                    // From play()'s entry, as the ROM times a track (#76): its
                    // setup moves the first sound across a frame edge, not the
                    // boundaries. The first sound comes within two frames of it.
                    let (e, first) = (entry.expect("play() ran"), log.iter().position(|l| l.0).unwrap());
                    assert!(first >= e && first - e <= 2, "{body}: first sound at {first}, entry {e}");
                    let from_entry: Vec<usize> = got.iter().map(|g| first + g - e).collect();
                    for (g, w) in from_entry.iter().zip(want) {
                        assert!((*g as i32 - w).abs() <= 1, "{body}: boundaries {from_entry:?} from its entry, want {want:?}");
                    }
                } else {
                    // (Lead's ruling on reviewer #31: with the collector
                    // sampling too (C5b), +-1 from the first sound still
                    // fails under torture (18 for 20): the first note sounds
                    // after play()'s copy and wave load, real frames now
                    // counted. So under torture the boundaries are pinned
                    // from play()'s entry instead, within +3/-1.)
                    let entry = entry.expect("play() was entered");
                    let start = log.iter().position(|e| e.0).unwrap();
                    let from: Vec<i32> = got.iter().map(|g| (start + g) as i32 - entry as i32).collect();
                    for (g, w) in from.iter().zip(want) {
                        assert!(*g >= w - 1 && *g <= w + 3, "{body}: boundaries from play()'s entry {from:?}, want {want:?} +3/-1");
                    }
                }
                assert!(String::from_utf8_lossy(&r.m.sys.scc.b.tx).ends_with("False\n>>> "), "playing() false at the end");
                r.sync();
            }
            // a chord on voices 0-2, loop wraps, stop(1) leaves voice 0, tone over them
            r.load_program("import iigs\nfor v in range(3):\n    iigs.play([(22000 * (v + 1), 10), (27500 * (v + 1), 10)], v, True)\ni = 0\nwhile i < 3000:\n    i += 1\niigs.stop(1)\niigs.tone(88000, 5)\nj = 0\nwhile j < 500:\n    j += 1\nprint(iigs.playing(0), iigs.playing(1))\n").unwrap();
            let tx0 = r.m.sys.scc.b.tx.len();
            for c in b"run()\r" { r.press(*c); }
            let mut seen = std::collections::HashSet::new();
            let mut max_on = 0;
            for _ in 0..b {
                r.frames(1);
                let on: Vec<(u16, u8)> = (0..3).filter(|&v| sounding(&r, v)).map(|v| (voice(&r, v).freq, voice(&r, v).size & 7)).collect();
                max_on = max_on.max(on.len());
                for &f in &on { seen.insert(f); }
                if r.m.sys.scc.b.tx.len() > tx0 && r.m.sys.scc.b.tx.ends_with(b">>> ") { break; }
            }
            assert_eq!(max_on, 3, "three voices at once");
            assert!(seen.len() >= 6, "both notes of each voice, looping: {seen:?}");
            assert!(String::from_utf8_lossy(&r.m.sys.scc.b.tx).ends_with("True False\n>>> "), "stop(1) left voice 0; the tone left it");
            assert!((0..8).all(|v| !sounding(&r, v)), ">>> ends the tracks");
            r.sync();
            // the track is copied: changing the list after play() changes nothing
            r.load_program("import iigs\nt = [(44000, 30)]\niigs.play(t, 4)\nt[0] = (88000, 30)\nt.append((11000, 30))\ni = 0\nwhile i < 200:\n    i += 1\n").unwrap();
            let tx0 = r.m.sys.scc.b.tx.len();
            for c in b"run()\r" { r.press(*c); }
            while !sounding(&r, 4) { r.frames(1); }
            let f0 = voice(&r, 4).freq;
            settle(&mut r, tx0);
            r.exec("iigs.note(5, 44000, 600)", b).unwrap();
            assert_eq!(f0, voice(&r, 5).freq, "the copy's 440");
            r.exec("iigs.stop()", b).unwrap();
            // a note at >>> plays on; a play() at >>> ends there
            r.exec("iigs.play([(44000, 600)], 6)", b).unwrap();
            assert!(!sounding(&r, 6), "a track typed at >>> ends at >>>");
            for (line, err) in [("iigs.play(5)", "TypeError: a track must be a list or tuple"),
                                ("iigs.play([(44000, 10), 7])", "TypeError: a track's notes are (pitch, frames) pairs of ints"),
                                ("iigs.play([(44000, 10, 3)])", "TypeError: a track's notes are (pitch, frames) pairs of ints"),
                                ("iigs.play([(1999, 10)])", "ValueError: pitch must be 0 or in range(2000, 1000001), hundredths of a Hz"),
                                ("iigs.play([(44000, 0)])", "ValueError: frames must be in range(1, 3601)"),
                                ("iigs.play([(44000, 1)] * 4097)", "ValueError: a track holds at most 4096 notes"),
                                ("iigs.play([], 8)", "ValueError: voice must be in range(0, 8)")] {
                let o = r.exec(line, b).unwrap().text;
                assert!(o.ends_with(&format!("{err}\n")), "{line}: {o}");
            }
        }
    }

    /// T6b U6c (#69): the long drawing loops tick on the vertical counter, so
    /// the voices' frame count keeps pace with real frames under a loop of
    /// each (+-1% over 1,200), and an 80-note track under fills ends within
    /// 2 frames of its time.
    #[test]
    fn iigs_drawing_keeps_the_voices_time() {
        let img = assemble(SOURCE, ROM_BASE, ROM_SIZE, 0xFF).unwrap();
        let ig_fc = img.symbols["ig_fc"] as usize;
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        let fc = |r: &crate::threadsnake::Repl| r.m.sys.mem.fast[ig_fc] as u32 | (r.m.sys.mem.fast[ig_fc + 1] as u32) << 8;
        for (mode, body) in [("shr", "pass"),
                             ("shr", "iigs.line(0, 0, 319, 199, c & 15)"),
                             ("shr", "iigs.line(0, c % 50, 219, 199 - c % 50, c & 15)"),
                             ("shr", "iigs.fill(0, 0, 319, 199, c & 15)"),
                             ("shr", "iigs.clear(c & 15)"),
                             ("shr", "iigs.rect(0, 0, 319, 199, c & 15)"),
                             ("hgr", "iigs.hline(0, c % 192, 279, c % 192, 3)"),
                             ("hgr", "iigs.hline(0, 0, 279, 191, 3)"),
                             ("hgr", "iigs.hgr()")] {
            r.load_program(&format!("import iigs\niigs.{mode}()\niigs.note(0, 44000, 3600)\nc = 0\nwhile True:\n    {body}\n    c += 1\n")).unwrap();
            r.sync();
            let tx0 = r.m.sys.scc.b.tx.len();
            for ch in b"run()\r" { r.press(*ch); }
            for _ in 0..2_000 { if sounding(&r, 0) { break; } r.frames(1); }
            r.frames(120);
            let a = fc(&r);
            r.frames(1_200);
            let d = (fc(&r) + 0x10000 - a) & 0xFFFF;
            assert!((d as i32 - 1200).abs() <= 12, "{body}: the voices counted {d} of 1,200 frames");
            r.press(3);
            settle(&mut r, tx0);
        }
        // an 80-note track (1,480 frames) under full-screen fills
        let durs = [30, 7, 13, 30, 5, 22, 30, 11];
        let track: Vec<String> = (0..80).map(|k| format!("({}, {})", 44000 + 1000 * (k % 8), durs[k % 8])).collect();
        r.load_program(&format!("import iigs\niigs.shr()\niigs.play([{}])\nc = 0\nwhile iigs.playing():\n    iigs.fill(0, 0, 319, 199, c & 15)\n    c += 1\n", track.join(", "))).unwrap();
        r.sync();
        for ch in b"run()\r" { r.press(*ch); }
        let log = voice_log(&mut r, 0, 4_000);
        let got = changes(&log);
        let mut want = Vec::new();
        let mut t = 0;
        for k in 0..80 { t += durs[k % 8]; want.push(t); }
        assert_eq!(got.len(), 80, "{got:?}");
        for (g, w) in got.iter().zip(&want) {
            assert!((*g as i32 - *w as i32).abs() <= 2, "boundary at {g}, want {w}: {got:?}");
        }
    }

    /// T6b U6c (#80, #81): the collector's samples are spaced by objects as
    /// well as bytes, so on any heap's shape a looping track keeps time
    /// through four collections: the voices' clock against real frames +-1,
    /// every boundary +-1. (At dc3da9c a heap of 1-tuples lost two frames a
    /// pass: gc_rescan's 1 KB held over a frame of work.)
    #[test]
    fn iigs_tempo_through_collections_on_any_heap() {
        let img = assemble(SOURCE, ROM_BASE, ROM_SIZE, 0xFF).unwrap();
        let (ig_fc, gc_count) = (img.symbols["ig_fc"] as usize, img.symbols["gc_count"] as usize);
        for shape in ["(i,)", "(i, -i)", "str(i)"] {
            let mut r = crate::threadsnake::Repl::boot().unwrap();
            let fc = |r: &crate::threadsnake::Repl| r.m.sys.mem.fast[ig_fc] as i64 | (r.m.sys.mem.fast[ig_fc + 1] as i64) << 8;
            let gcs = |r: &crate::threadsnake::Repl| r.m.sys.mem.fast[gc_count];
            r.load_program(&format!("import iigs\nlive = [{shape} for i in range(12000)]\niigs.play([(44000, 30), (55000, 30)], 0, True)\nc0 = peek(0x03A844)\nn = 0\nwhile (peek(0x03A844) - c0) & 255 < 4:\n    g = (n, n)\n    n += 1\n")).unwrap();
            r.sync();
            let tx0 = r.m.sys.scc.b.tx.len();
            for ch in b"run()\r" { r.press(*ch); }
            let mut log = Vec::new();
            for _ in 0..40_000 {
                r.frames(1);
                log.push((sounding(&r, 0), voice(&r, 0).freq, fc(&r), gcs(&r)));
                if r.m.sys.scc.b.tx.len() > tx0 && r.m.sys.scc.b.tx.ends_with(b">>> ") { break; }
            }
            let st = log.iter().position(|e| e.0).unwrap();
            let en = log.iter().rposition(|e| e.0).unwrap();
            let passes = (st + 1..=en).filter(|&i| log[i].3 != log[i - 1].3).count();
            assert!(passes >= 3, "{shape}: {passes} collections inside the track");
            let counted = (log[en].2 - log[st].2) & 0xFFFF;
            assert!((counted - (en - st) as i64).abs() <= 1, "{shape}: the voices counted {counted} of {} frames", en - st);
            let ch: Vec<usize> = (st + 1..=en).filter(|&i| (log[i].0, log[i].1) != (log[i - 1].0, log[i - 1].1)).map(|i| i - st).collect();
            assert!(ch.len() > 100, "{shape}: {} notes", ch.len());
            for (k, &c) in ch.iter().enumerate() {
                assert!((c as i64 - 30 * (k as i64 + 1)).abs() <= 1, "{shape}: boundary {} at {c}, want {}", k + 1, 30 * (k + 1));
            }
        }
    }

    /// T6b U7b (#95, #96): a program that never used iigs's sound leaves the
    /// sound GLU alone: an uncaught error (where the voices are silenced)
    /// writes nothing to $C03C-$C03F.
    #[test]
    fn an_error_without_iigs_sound_leaves_the_glu_alone() {
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        for line in ["1 // 0", "import iigs; 1 // 0"] {
            r.m.sys.io_log = Some(Vec::new());
            let o = r.exec(line, 600).unwrap().text;
            assert!(o.ends_with("ZeroDivisionError: integer division or modulo by zero\n"), "{o}");
            let log = r.m.sys.io_log.take().unwrap();
            let glu: Vec<_> = log.iter().filter(|e| (0xC03C..=0xC03F).contains(&e.0) && e.1.is_some()).collect();
            assert!(glu.is_empty(), "{line}: GLU writes {glu:?}");
        }
    }

    /// T6b U7 (#79): stop() and playing() take v= as play() does, None (or
    /// nothing) meaning every voice; a wrong keyword or voice is refused
    /// as before.
    #[test]
    fn iigs_stop_and_playing_take_v_by_name() {
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        r.exec("import iigs", 600).unwrap();
        r.exec("iigs.note(0, 44000, 600); iigs.note(1, 55000, 600)", 600).unwrap();
        assert_eq!(r.exec("print(iigs.playing(v=0), iigs.playing(v=2), iigs.playing(v=None), iigs.playing(None), iigs.playing())", 600).unwrap().text, "True False True True True\n");
        assert_eq!(r.exec("iigs.stop(v=1)", 600).unwrap().text, "");
        assert!(sounding(&r, 0) && !sounding(&r, 1), "stop(v=1) stopped voice 1 only");
        assert_eq!(r.exec("print(iigs.playing(v=1), iigs.playing(0))", 600).unwrap().text, "False True\n");
        assert_eq!(r.exec("iigs.stop(v=None)", 600).unwrap().text, "");
        assert!(!sounding(&r, 0), "stop(v=None) stopped them all");
        for (line, err) in [("iigs.stop(w=1)", "TypeError: stop() got an unexpected keyword argument 'w'"),
                            ("iigs.playing(loop=1)", "TypeError: playing() got an unexpected keyword argument 'loop'"),
                            ("iigs.stop(v=8)", "ValueError: voice must be in range(0, 8)"),
                            ("iigs.playing(v=-1)", "ValueError: voice must be in range(0, 8)"),
                            ("iigs.stop(1, v=1)", "TypeError: stop() got multiple values for argument 'v'"),
                            ("iigs.stop(1, 2)", "TypeError: stop expected at most 1 argument, got 2"),
                            ("iigs.stop('a')", "TypeError: 'str' object cannot be interpreted as an integer")] {
            let o = r.exec(line, 600).unwrap().text;
            assert!(o.ends_with(&format!("{err}\n")), "{line}: {o}");
        }
    }

    /// T6b U6d (#75, #76): play() times its track from its own entry, so a
    /// collection inside its copy doesn't push the track late: two looping
    /// tracks started one after the other stay in phase, though a collection
    /// (forced by torture around the second call only) runs inside the second.
    #[test]
    fn iigs_play_times_a_track_from_its_entry() {
        let img = assemble(SOURCE, ROM_BASE, ROM_SIZE, 0xFF).unwrap();
        let gc_count = img.symbols["gc_count"] as usize;
        let (tf, tt) = (TS_FLAGS, TS_TORTURE);
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        // period 36: boundaries at 5, 12, 23, 36; a shift of the second hand
        // shows unless it is a multiple of 36
        r.load_program(&format!("import iigs\nballast = [(i,) for i in range(12000)]\nleft = [(22000, 5), (24000, 7), (26000, 11), (28000, 13)]\nright = [(44000, 5), (48000, 7), (52000, 11), (56000, 13)]\niigs.play(left, 1, True)\nf = peek({tf})\npoke({tf}, f | {tt})\niigs.play(right, 0, True)\npoke({tf}, f)\nk = 0\nwhile k < 100000:\n    k += 1\n")).unwrap();
        r.sync();
        for ch in b"run()\r" { r.press(*ch); }
        let mut log = Vec::new();
        let g0 = r.m.sys.mem.fast[gc_count];
        for _ in 0..20_000 {
            r.frames(1);
            log.push((sounding(&r, 1), voice(&r, 1).freq, sounding(&r, 0), voice(&r, 0).freq));
            if log.len() > 2 && log[log.len() - 1].2 && log.iter().filter(|e| e.2).count() > 200 { break; }
        }
        assert_ne!(r.m.sys.mem.fast[gc_count], g0, "a collection ran");
        let st = log.iter().position(|e| e.2).expect("the right hand sounded");
        let b1: Vec<usize> = (st + 1..log.len()).filter(|&i| log[i].1 != log[i - 1].1).collect();
        let b0: Vec<usize> = (st + 1..log.len()).filter(|&i| log[i].3 != log[i - 1].3).collect();
        assert!(b0.len() >= 10, "{b0:?}");
        for b in &b0 {
            assert!(b1.iter().any(|x| (*x as i64 - *b as i64).abs() <= 1), "the right hand's boundary at {b} isn't the left's: right {b0:?}, left {b1:?}");
        }
    }

    /// T6b U6d (#87, #88): a list growing past its capacity copies its cells
    /// with the counter clock's ticks while music plays, so the notes keep
    /// time while a comprehension builds 12,000 items (at dc3da9c one copy
    /// held the voices 16.7 frames).
    #[test]
    fn iigs_a_growing_list_keeps_the_music() {
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        r.load_program("import iigs\niigs.play([(44000, 30), (55000, 30)], 0, True)\nlive = [(i, -i) for i in range(12000)]\nk = 0\nwhile k < 300:\n    k += 1\n").unwrap();
        r.sync();
        let tx0 = r.m.sys.scc.b.tx.len();
        for ch in b"run()\r" { r.press(*ch); }
        let mut log = Vec::new();
        // (the track's time starts at play()'s entry, #76: its copy, ~23,000
        // cycles, may end in the next frame, so the first note is timed
        // from the entry's frame)
        let (play, mut entry) = (sym("igb_play"), None);
        for _ in 0..20_000 {
            let i = log.len();
            r.m.run_frame_hook(play, &mut |_| entry = entry.or(Some(i)));
            log.push((sounding(&r, 0), voice(&r, 0).freq));
            if r.m.sys.scc.b.tx.len() > tx0 && r.m.sys.scc.b.tx.ends_with(b">>> ") { break; }
        }
        let ch = changes(&log);
        assert!(ch.len() > 15, "{ch:?}");
        let start = log.iter().position(|e| e.0).unwrap();
        let entry = entry.expect("play() ran");
        assert!(start - entry <= 1, "play() sounded {} frames after its entry", start - entry);
        let mut last = 0;
        let ch: Vec<usize> = ch.iter().map(|c| c + start - entry).collect();
        for &c in &ch[..ch.len() - 1] {
            assert!((c as i64 - last as i64 - 30).abs() <= 1, "a note of {} frames: {ch:?}", c - last);
            last = c;
        }
    }

    /// T6b U6d (#77): the collector ticks only while something sounds: after
    /// a note, a track or the bell has ended, IGM_MUSIC is clear again, and a
    /// collection costs what one does with no music at all.
    #[test]
    fn iigs_music_flag_clears_when_the_music_ends() {
        let img = assemble(SOURCE, ROM_BASE, ROM_SIZE, 0xFF).unwrap();
        let ig_mon = img.symbols["ig_mon"] as usize;
        let music = |r: &crate::threadsnake::Repl| r.m.sys.mem.fast[ig_mon] & 0x02 != 0;
        // the cost of a collection itself (gc_collect's entry to its return,
        // emulated time), the steady passes' mean, as the verifier measures it
        let gc = img.symbols["gc_collect"];
        let work = "live = [(i,) for i in range(6000)]\nc0 = peek(0x03A844)\nn = 0\nwhile (peek(0x03A844) - c0) & 255 < 3:\n    g = (n, n)\n    n += 1\n";
        let cost = |head: &str, pre: &str| {
            let mut r = crate::threadsnake::Repl::boot().unwrap();
            r.exec(head, 2_000).unwrap();
            r.frames(10);
            let on = music(&r);
            r.load_program(&format!("{pre}{work}")).unwrap();
            r.sync();
            let tx0 = r.m.sys.scc.b.tx.len();
            for ch in b"run()\r" { r.press(*ch); }
            let mut durs = Vec::new();
            let mut inside: Option<(u64, u16)> = None;
            while !(r.m.sys.scc.b.tx.len() > tx0 && r.m.sys.scc.b.tx.ends_with(b">>> ")) {
                let a = (r.m.cpu.pbr as u32) << 16 | r.m.cpu.pc as u32;
                match inside {
                    None => if a == gc { inside = Some((r.m.sys.ticks, r.m.cpu.s)); },
                    Some((t, s0)) => if r.m.cpu.s > s0 { durs.push((r.m.sys.ticks - t) as f64); inside = None; },
                }
                r.m.cpu.step(&mut r.m.sys);
            }
            let big: Vec<f64> = durs.iter().copied().filter(|d| *d > 262.0 * 912.0).collect();
            assert!(big.len() >= 2, "{head}: {} passes", big.len());
            (on, big[1..].iter().sum::<f64>() / (big.len() - 1) as f64)
        };
        let (_, none) = cost("import iigs", "");
        let (on, after) = cost("import iigs; iigs.note(0, 44000, 2)", "");
        assert!(!on, "the flag is clear once the note has ended");
        let (_, playing) = cost("import iigs", "import iigs\niigs.play([(44000, 30)], 0, True)\n");
        assert!((after - none).abs() <= none * 0.005, "a pass after the note: {after}, with none {none}");
        assert!(playing > none * 1.03, "the control: playing {playing}, none {none}");
        // a track's end and the bell's end clear it too
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        r.exec("import iigs", 2_000).unwrap();
        r.load_program("import iigs\niigs.play([(44000, 5)] * 3)\nwhile iigs.playing():\n    pass\nk = 0\nwhile k < 300:\n    k += 1\n").unwrap();
        assert_eq!(r.exec("run()", 2_000).unwrap().text, "");
        assert!(!music(&r), "after a track");
        r.exec("print(chr(7), end='')", 600).unwrap();
        assert!(music(&r), "the bell sets it");
        r.frames(20);
        assert!(!music(&r), "after the bell");
    }

    /// T6b U6c (#67): the newest call owns oscillator 0: a tone() started
    /// inside Threadsnake's bell's 12 frames (the voices set up, so $07 is
    /// its bell, #61) sounds all its 30, not cut at the bell's end. (550 Hz:
    /// 440's F is the bell's own, $C15C.)
    #[test]
    fn iigs_tone_after_the_bell_sounds_whole() {
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        r.exec("import iigs; iigs.note(0, 44000, 1)", 600).unwrap();
        r.frames(10);
        r.exec("print(chr(7), end='')", 600).unwrap();
        assert_eq!(r.m.sys.sound.osc[0].freq, 0xC15C, "Threadsnake's bell rings");
        r.exec("iigs.stop()", 600).unwrap();
        r.frames(30);
        r.load_program("import iigs\nprint(chr(7), end='')\niigs.tone(55000, 30)\n").unwrap();
        r.sync();
        let tx0 = r.m.sys.scc.b.tx.len();
        for ch in b"run()\r" { r.press(*ch); }
        let mut on = 0;
        for _ in 0..600 {
            r.frames(1);
            let o = r.m.sys.sound.osc[0];
            if o.ctrl & 1 == 0 && o.freq != 0xC15C { on += 1; }
            if r.m.sys.scc.b.tx.len() > tx0 && r.m.sys.scc.b.tx.ends_with(b">>> ") { break; }
        }
        assert!(on >= 29, "tone sounded {on} of its 30 frames");
    }

    /// T6b U6c (#68): the collector's clock (iigs.s ig_gtick) takes $C02E =
    /// $E0 for the VBL's first line, which is line 192 only while VBL_LINE is.
    #[test]
    fn the_vbl_line_is_the_one_the_rom_assumes() {
        assert_eq!(crate::system::VBL_LINE, 192, "ig_gtick's $E0 is (0x100 + 192) >> 1");
    }

    /// T6b U6b (mailbox #47, #48, #49): the voices keep time through a
    /// collection (its sweep, rescan and mark tick); a note's deadline holds
    /// inside one; a 500-note track and a replaced sounding track under
    /// torture; a reset mid-music zeroes the roots before the new heap.
    #[test]
    fn iigs_music_through_a_collection() {
        let img = assemble(SOURCE, ROM_BASE, ROM_SIZE, 0xFF).unwrap();
        let (gc_count, vt_buf) = (img.symbols["gc_count"], img.symbols["vt_buf"]);
        let gcs = |r: &crate::threadsnake::Repl| (0..4).map(|i| (r.m.sys.mem.fast[(gc_count + i) as usize] as u32) << (8 * i)).sum::<u32>();
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        let bank3 = |r: &crate::threadsnake::Repl, a: u32| r.m.sys.mem.fast[a as usize];
        // ~200 KB live, then churn until collections come, while a 30-frame track plays
        // (small allocations in a polling loop: a long native, as 'x' * 1000
        // or [n] * 3000, holds the music by itself, the documented slip)
        r.load_program("import iigs\nlive = [(i, -i) for i in range(10000)]\niigs.play([(44000, 30), (55000, 30)] * 40)\nn = 0\nwhile iigs.playing():\n    g = (n, n)\n    n += 1\n").unwrap();
        r.sync();
        for c in b"run()\r" { r.press(*c); }
        let mut log = Vec::new();
        let mut during = Vec::new();
        let c0 = gcs(&r);
        let tx0 = r.m.sys.scc.b.tx.len();
        for _ in 0..30_000 {
            r.frames(1);
            log.push((sounding(&r, 0), voice(&r, 0).freq ^ ((voice(&r, 0).size as u16 & 7) << 13)));
            during.push(gcs(&r));
            if r.m.sys.scc.b.tx.len() > tx0 && r.m.sys.scc.b.tx.ends_with(b">>> ") { break; }
        }
        let start = log.iter().position(|e| e.0).unwrap();
        let end = log.iter().rposition(|e| e.0).unwrap();
        assert!(during[end] > during[start], "a collection ran inside the track: {} -> {} (from {c0})", during[start], during[end]);
        let ch = changes(&log);
        let gaps: Vec<usize> = ch.windows(2).map(|w| w[1] - w[0]).collect();
        let gcf: Vec<usize> = (1..during.len()).filter(|&i| during[i] != during[i - 1]).collect();
        assert!(((end - start + 1) as i32 - 2400).abs() <= 2, "eighty 30-frame notes in 2,400 frames +-1, across a collection: {} (gaps {gaps:?}, collections end at {gcf:?}, start {start})", end - start + 1);
        assert!(ch.iter().enumerate().all(|(k, &c)| (c as i32 - 30 * (k as i32 + 1)).abs() <= 1), "every boundary +-1: {ch:?}");
        // a note's deadline inside a long collection
        r.load_program("import iigs\nlive = [(i, -i) for i in range(10000)]\nc0 = peek(0x03A844)\nn = 0\nwhile peek(0x03A844) == c0:\n    g = (n, n)\n    n += 1\n    if n == 25000:\n        iigs.note(1, 44000, 5)\n").unwrap();
        r.sync();
        for c in b"run()\r" { r.press(*c); }
        let log = voice_log(&mut r, 1, 30_000);
        let on = log.iter().filter(|e| e.0).count();
        assert!((4..=6).contains(&on), "silent within a frame of its deadline: {on} frames sounding");
        // under torture: a 500-note track while allocating, and a sounding track replaced
        r.torture();
        r.load_program("import iigs\nt = [(20000 + 100 * (k % 50), 1) for k in range(500)]\niigs.play(t)\nm = []\nwhile iigs.playing():\n    m.append(str(len(m)))\n    if len(m) > 200:\n        m = []\niigs.play([(44000, 40)] * 3, 0)\niigs.play([(55000, 40)] * 3, 0)\nprint(len(t), t[499])\n").unwrap();
        r.sync();
        for c in b"run()\r" { r.press(*c); }
        let log = voice_log(&mut r, 0, 400_000);
        let distinct: std::collections::HashSet<u16> = log.iter().filter(|e| e.0).map(|e| e.1).collect();
        assert!(distinct.len() >= 50, "the 500-note track's 50 pitches all played: {}", distinct.len());
        assert!(String::from_utf8_lossy(&r.m.sys.scc.b.tx).contains("500 (24900, 1)"), "the heap intact");
        // a reset mid-music: the roots zero before the new heap; then allocate past collections under torture
        r.load_program("import iigs\niigs.play([(44000, 60)] * 100, 2, True)\nwhile True:\n    pass\n").unwrap();
        r.sync();
        for c in b"run()\r" { r.press(*c); }
        for _ in 0..100_000 { if sounding(&r, 2) { break; } r.frames(1); }
        r.frames(30);
        assert!((0..32).any(|i| bank3(&r, vt_buf + i) != 0), "a root while it plays");
        r.m.reset();
        r.frames(120);
        assert!((0..32).all(|i| bank3(&r, vt_buf + i) == 0), "the roots read 0 after ts_init");
        assert!((0..8).all(|v| !sounding(&r, v)));
        crate::cpu::Bus::write(&mut r.m.sys, crate::rom::TS_FLAGS as u32, crate::rom::TS_SERIAL | crate::rom::TS_TORTURE);
        r.sync();
        r.load_program("x = [str(i) for i in range(300)]\nprint(len(x), x[299])\n").unwrap();
        assert_eq!(r.exec("run()", 40_000).unwrap().text, "300 299\n", "the heap intact after a reset mid-music");
    }

    /// T6b U6b (#49): the VBL edge is tested in one place, FRAME_EDGE (defs.s),
    /// and the frame routine itself: nowhere else names ig_fvbl.
    #[test]
    fn the_vbl_edge_is_tested_only_in_frame_edge() {
        let mut bad = Vec::new();
        for (name, text) in FILES.iter().filter(|(n, _)| n.starts_with("threadsnake/")) {
            let mut in_macro = false;
            let mut in_frame = false;
            for (n, raw) in text.lines().enumerate() {
                let code = raw.split(';').next().unwrap();
                if code.trim_start().starts_with(".macro FRAME_EDGE") { in_macro = true; }
                if code.trim_start().starts_with(".endmacro") { in_macro = false; }
                if code.starts_with("ig_frame:") { in_frame = true; }
                if in_frame && code.starts_with("; The voices' tick") { in_frame = false; }
                if raw.starts_with("; The voices' tick") { in_frame = false; }
                if code.contains("ig_fvbl") && !in_macro && !in_frame && !code.contains('=') {
                    bad.push(format!("{name}:{}: {}", n + 1, raw.trim()));
                }
            }
        }
        assert!(bad.is_empty(), "a hand-rolled VBL edge test: {}", bad.join("\\n"));
    }

    /// T6b U6c (#75): the counter clock's two rules. Walking up from each
    /// routine that ticks it (FRAME_GC, iigs.s's ig_dtick) through every
    /// reference to it (a call, a jump, a branch, a fall-through, a table
    /// entry), (1) each path ends at a routine that syncs it (FRAME_ENTER,
    /// ig_dsync) before its first sample; (2) no routine on the way, the
    /// syncing one included, calls the edge clock (ig_frame, FRAME_EDGE,
    /// FRAME_TICK, vm_poll).
    fn counter_clock_findings(files: &[(&str, String)]) -> Vec<String> {
        // routines: a column-0 label (not @local, not a constant), its code lines
        let mut routines: Vec<(String, String, Vec<String>)> = Vec::new();
        for (name, text) in files.iter().filter(|(n, _)| n.starts_with("threadsnake/")) {
            let mut in_macro = false;
            for raw in text.lines() {
                let code = raw.split(';').next().unwrap().trim_end();
                let t = code.trim_start();
                if t.starts_with(".macro") { in_macro = true; continue; }
                if t.starts_with(".endmacro") { in_macro = false; continue; }
                if in_macro { continue; }
                if let Some((lab, rest)) = code.split_once(':') {
                    let lab = lab.trim_end();
                    if !code.starts_with(' ') && !lab.starts_with('@') && !lab.is_empty() && lab.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                        routines.push((name.to_string(), lab.to_string(), Vec::new()));
                        if !rest.trim().is_empty() { routines.last_mut().unwrap().2.push(rest.trim().to_string()); }
                        continue;
                    }
                }
                // (a local label's line: its instruction)
                let t = if t.starts_with('@') { t.split_once(':').map(|x| x.1.trim()).unwrap_or("") } else { t };
                if let Some(r) = routines.last_mut() { if !t.is_empty() { r.2.push(t.to_string()); } }
            }
        }
        let has = |body: &[String], f: &dyn Fn(&str) -> bool| body.iter().any(|l| f(l));
        let is_tick = |l: &str| l.starts_with("FRAME_GC") || l == "jsr ig_dtick";
        let is_enter = |l: &str| l.starts_with("FRAME_ENTER") || l == "jsr ig_dsync";
        let is_edge = |l: &str| l.starts_with("FRAME_EDGE") || l.starts_with("FRAME_TICK") || l.starts_with("jsr ig_frame") || l.starts_with("jsl ig_frame_l") || l.starts_with("jsl vm_poll") || l.starts_with("jsr vm_poll");
        let words = |l: &str| l.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).map(str::to_string).collect::<Vec<_>>();
        let mut bad = Vec::new();
        for (_, owner, body) in &routines {
            if let Some(e) = body.iter().position(|l| is_enter(l)) {
                if let Some(t) = body.iter().position(|l| is_tick(l)) {
                    if t < e { bad.push(format!("{owner}: a counter sample before its sync")); }
                }
                if body[e..].iter().any(|l| is_edge(l)) { bad.push(format!("{owner}: the edge clock after its sync")); }
            }
        }
        // who mentions each name (a call, jump, branch or table entry), and
        // who falls into it (the routine above, ending without leaving), once
        let mut up: std::collections::HashMap<String, std::collections::BTreeSet<String>> = Default::default();
        for (i, (_, name, body)) in routines.iter().enumerate() {
            for l in body {
                for w in words(l) {
                    if !w.is_empty() && w != *name { up.entry(w).or_default().insert(name.clone()); }
                }
            }
            if i + 1 < routines.len() {
                let last = body.last().map(|l| l.split_whitespace().next().unwrap_or("")).unwrap_or("");
                if !["rts", "rtl", "jmp", "jml", "bra", "brl", "rti", ".word", ".byte", ".addr"].contains(&last) {
                    up.entry(routines[i + 1].1.clone()).or_default().insert(name.clone());
                }
            }
        }
        let index: std::collections::HashMap<&str, usize> = routines.iter().enumerate().map(|(i, r)| (r.1.as_str(), i)).collect();
        let referrers = |target: &str| -> Vec<String> { up.get(target).map(|s| s.iter().cloned().collect()).unwrap_or_default() };
        for (_, start, _) in routines.iter().filter(|r| has(&r.2, &is_tick)) {
            let mut seen = std::collections::HashSet::new();
            let mut stack = vec![start.clone()];
            while let Some(r) = stack.pop() {
                if !seen.insert(r.clone()) { continue; }
                let rb = &routines[index[r.as_str()]].2;
                if has(rb, &is_enter) { continue; }
                if has(rb, &is_edge) { bad.push(format!("{start}: {r} calls the edge clock inside the region")); }
                if r == "ig_dtick" { continue; }
                let up = referrers(&r);
                if up.is_empty() { bad.push(format!("{start}: reached from {r}, which nothing brackets")); }
                stack.extend(up);
            }
        }
        bad
    }

    #[test]
    fn the_counter_clock_syncs_first_and_never_mixes_clocks() {
        let files: Vec<(&str, String)> = FILES.iter().map(|(n, t)| (*n, t.to_string())).collect();
        let bad = counter_clock_findings(&files);
        assert!(bad.is_empty(), "the counter clock's rules:\n{}", bad.join("\n"));
        // and it has teeth: a native's sync, or the collector's, taken out;
        // an edge-clock call put inside a region
        let sync = "        jsr ig_dsync            ; (the counter clock's sync: #69, #75)\n";
        for (file, cut, put) in [("threadsnake/iigs.s", format!("igb_line:\n{sync}"), "igb_line:\n".to_string()),
                                 ("threadsnake/gc.s", "        FRAME_ENTER @nt         ; (the collector's ticks: U6b, #75)\n".to_string(), String::new()),
                                 ("threadsnake/iigs.s", "        jsr ig_dtick\n@nt:    inc ig_y\n".to_string(), "        jsr ig_dtick\n        jsr ig_frame\n@nt:    inc ig_y\n".to_string())] {
            let cut_files: Vec<(&str, String)> = files.iter().map(|(n, t)| {
                if *n == file {
                    assert!(t.contains(&cut), "{cut}");
                    (*n, t.replacen(&cut, &put, 1))
                } else { (*n, t.clone()) }
            }).collect();
            assert!(!counter_clock_findings(&cut_files).is_empty(), "the lint misses: {cut}");
        }
    }

    /// T6b U6b (#60, #61): the GLU's volume is the program's (a poked lower
    /// one scales the samples); before any iigs sound, $07 is Palimpsest's
    /// bell, as it was.
    #[test]
    fn iigs_keeps_the_volume_and_palimpsests_bell() {
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        r.exec("print(chr(7), end='')", 600).unwrap();
        assert_eq!(r.m.sys.sound.read_reg(0xE1), 0x02, "Palimpsest's bell: its 2 oscillators");
        assert_eq!(r.m.sys.sound.osc[0].freq, 0x0102, "and its F");
        let peak = |r: &mut crate::threadsnake::Repl, vol: u8| {
            r.exec(&format!("poke(0xC03C, {vol}); iigs.note(0, 44000, 60)"), 600).unwrap();
            r.m.sys.sound.samples.clear();
            r.frames(20);
            let p = r.m.sys.sound.samples.iter().fold(0f32, |a, &b| a.max(b.abs()));
            r.exec("iigs.stop()", 600).unwrap();
            r.frames(30);
            p
        };
        r.exec("import iigs", 600).unwrap();
        let (loud, soft) = (peak(&mut r, 15), peak(&mut r, 7));
        assert!(loud > 0.01, "{loud}");
        assert!((soft / loud - 7.0 / 15.0).abs() < 0.05, "volume 7 of 15 scales it: {soft} / {loud}");
        assert_eq!(r.m.sys.sound.ctl & 0x0F, 7, "and stays the program's");
    }

    /// T6b U6a (mailbox #53, #55): in tune from 20 Hz to 4,186.01 Hz, within
    /// 0.3% (the DOC's resolution chosen per pitch), for tone and for a
    /// voice; pitches in hundredths of a Hz (2750: A0). Nothing past 7.8 kHz
    /// from samples (the audio is held at the line rate, #52).
    #[test]
    fn iigs_pitches_are_in_tune() {
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        r.exec("import iigs", 600).unwrap();
        for c in [2000u32, 2750, 4120, 5500, 11000, 44000, 418601] {
            let hz = c as f64 / 100.0;
            r.m.sys.sound.samples.clear();
            r.exec(&format!("iigs.tone({c}, 40)"), 600).unwrap();
            let got = tone_hz(&r.m.sys.sound.samples);
            assert!((got - hz).abs() <= hz * 0.003, "tone {c} centi-Hz: {got:.3}");
        }
        // the range's edges, 32 bits through the parser (#56): 2000 and
        // 1000000 taken, 1999 and 1000001 refused, 0 a rest for note() only
        assert_eq!(r.exec("iigs.tone(2000, 1); iigs.tone(1000000, 1); iigs.note(0, 1000000, 1); iigs.note(0, 0, 1)", 600).unwrap().text, "");
        for line in ["iigs.note(0, 1999)", "iigs.note(0, 1000001)", "iigs.note(0, -1)"] {
            let o = r.exec(line, 600).unwrap().text;
            assert!(o.ends_with("ValueError: pitch must be 0 or in range(2000, 1000001), hundredths of a Hz\n"), "{line}: {o}");
        }
        for line in ["iigs.tone(0, 1)", "iigs.tone(1000001, 1)", "iigs.tone(65536 * 16, 1)"] {
            let o = r.exec(line, 600).unwrap().text;
            assert!(o.ends_with("ValueError: pitch must be in range(2000, 1000001), hundredths of a Hz\n"), "{line}: {o}");
        }
        for c in [2000u32, 2750, 418601] {
            let hz = c as f64 / 100.0;
            r.exec(&format!("iigs.note(0, {c}, 60)"), 600).unwrap();
            r.m.sys.sound.samples.clear();
            r.frames(40);
            let got = tone_hz(&r.m.sys.sound.samples);
            assert!((got - hz).abs() <= hz * 0.003, "voice {c} centi-Hz: {got:.3}");
            r.exec("iigs.stop()", 600).unwrap();
        }
    }

    /// T6b U6a: a voice's oscillator (voices 0-7 are oscillators 2-9).
    fn voice(r: &crate::threadsnake::Repl, v: usize) -> crate::sound::Osc {
        r.m.sys.sound.osc[2 + v]
    }
    fn sounding(r: &crate::threadsnake::Repl, v: usize) -> bool {
        voice(r, v).ctrl & 1 == 0
    }

    /// T6b U6a: note() sounds a voice now and stops it at its deadline;
    /// renewing it moves the deadline without a retrigger; another hz or
    /// an instrument change applies live; eight voices at once; the
    /// shared count of 10 oscillators; tone's pitch under it.
    #[test]
    fn iigs_note_and_its_deadline() {
        for torture in [false, true] {
            let mut r = crate::threadsnake::Repl::boot().unwrap();
            if torture { r.torture(); }
            let b = if torture { 20_000 } else { 1_000 };
            r.exec("import iigs", b).unwrap();
            // a note not renewed stops at its deadline, +-1 frame, even in an endless loop
            r.load_program("import iigs\niigs.note(0, 44000, 30)\nwhile True:\n    pass\n").unwrap();
            r.sync();
            let tx0 = r.m.sys.scc.b.tx.len();
            let tx0 = r.m.sys.scc.b.tx.len();
        for c in b"run()\r" { r.press(*c); }
            let mut start = 0;
            for f in 0..b { if sounding(&r, 0) { start = f; break; } r.frames(1); }
            assert!(sounding(&r, 0), "the note started");
            let mut f = 0;
            while sounding(&r, 0) && f < 100 { r.frames(1); f += 1; }
            assert!((29..=31).contains(&f), "silent at frame 30 +-1, not {f} (started at {start})");
            assert_eq!(r.m.sys.sound.read_reg(0xE1), 0x12, "10 oscillators enabled");
            let tx0 = r.m.sys.scc.b.tx.len();
            r.press(3);
            settle(&mut r, tx0);
            // renewed: the accumulator runs on (no halt between), the deadline moves
            // (The deadline must outlast the longest pass between renewals,
            // or "renewed" means nothing. Measured (C5b, igb_note's entries
            // by emulator frame): the worst pass is 2 frames plain and 5
            // under torture (the first, which collects); the old level clock
            // lost the frames a long collection spanned, so 5 passed then.
            // Deadline: 5 plain (2.5x), 10 under torture (2x). The
            // unrenewed note above halts at its deadline in both modes.)
            let dl = if torture { 10 } else { 5 };
            r.load_program(&format!("import iigs\ni = 0\nwhile i < 40:\n    iigs.note(1, 44000, {dl})\n    j = 0\n    while j < 50:\n        j += 1\n    i += 1\n")).unwrap();
            r.sync();
            let tx0 = r.m.sys.scc.b.tx.len();
            let tx0 = r.m.sys.scc.b.tx.len();
        for c in b"run()\r" { r.press(*c); }
            while !sounding(&r, 1) { r.frames(1); }
            let mut gaps = 0;
            for _ in 0..20 { r.frames(1); if !sounding(&r, 1) { gaps += 1; } }
            assert_eq!(gaps, 0, "a renewed note never halts");
            settle(&mut r, tx0);
            // live changes: hz glides (F changes, no halt); instrument changes vol and wave live
            r.exec("iigs.note(2, 44000, 600)", b).unwrap();
            let rate = |o: crate::sound::Osc| o.freq as f64 / (1u32 << (o.size & 7)) as f64;
            let f440 = rate(voice(&r, 2));
            r.exec("iigs.note(2, 88000, 600)", b).unwrap();
            assert!(sounding(&r, 2) && (rate(voice(&r, 2)) / f440 - 2.0).abs() < 0.001, "glided to 880: F/2^res {} -> {}", f440, rate(voice(&r, 2)));
            r.exec("iigs.instrument(2, 'square', 100)", b).unwrap();
            assert!(sounding(&r, 2), "no retrigger");
            assert_eq!(voice(&r, 2).vol, 100);
            assert_eq!(voice(&r, 2).ptr, 2, "the square's page");
            // eight voices at once
            r.load_program("import iigs\nfor v in range(8):\n    iigs.note(v, 22000 + 11000 * v, 600)\n").unwrap();
            r.exec("run()", b).unwrap();
            assert!((0..8).all(|v| sounding(&r, v)), "eight voices");
            // stop(v), stop()
            r.exec("iigs.stop(3)", b).unwrap();
            assert!(!sounding(&r, 3) && sounding(&r, 2));
            r.exec("iigs.note(5, 0, 10)", b).unwrap();
            assert!(!sounding(&r, 5), "note(v, 0, f) is a rest");
            r.exec("iigs.stop()", b).unwrap();
            assert!((0..8).all(|v| !sounding(&r, v)));
            // tone under the shared count: its pitch, and the voices left alone
            r.exec("iigs.note(0, 33000, 600)", b).unwrap();
            r.exec("iigs.stop()", b).unwrap();
            r.m.sys.sound.samples.clear();
            r.exec("iigs.tone(44000, 30)", b).unwrap();
            let got = tone_hz(&r.m.sys.sound.samples);
            assert!((got - 440.0).abs() <= 1.32, "tone at 10 oscillators: {got:.1}");
            r.exec("iigs.note(0, 33000, 600); iigs.tone(44000, 5)", b).unwrap();
            assert!(sounding(&r, 0), "a tone over a voice leaves it");
            for (line, err) in [("iigs.note(8, 44000)", "ValueError: voice must be in range(0, 8)"),
                                ("iigs.note(0, 1999)", "ValueError: pitch must be 0 or in range(2000, 1000001), hundredths of a Hz"),
                                ("iigs.note(0, 44000, 0)", "ValueError: frames must be in range(1, 3601)"),
                                ("iigs.instrument(0, 'flute')", "ValueError: no wave named 'flute'"),
                                ("iigs.instrument(0, vol=256)", "ValueError: vol must be in range(0, 256)"),
                                ("iigs.instrument(0, 5)", "TypeError: wave must be a str, not int")] {
                let o = r.exec(line, b).unwrap().text;
                assert!(o.ends_with(&format!("{err}\n")), "{line}: {o}");
            }
            r.exec("iigs.stop()", b).unwrap();
        }
    }

    /// T6b U6a: the built-in waves' shapes (and no 0 sample: it halts the
    /// DOC); wavetable()'s rules; a custom wave plays.
    #[test]
    fn iigs_waves() {
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        r.exec("import iigs; iigs.note(0, 44000, 2)", 600).unwrap();
        let page = |r: &crate::threadsnake::Repl, p: usize| r.m.sys.sound.ram[p * 256..p * 256 + 256].to_vec();
        let (sine, square, saw, tri) = (page(&r, 1), page(&r, 2), page(&r, 3), page(&r, 4));
        for (name, w) in [("sine", &sine), ("square", &square), ("saw", &saw), ("triangle", &tri)] {
            assert!(w.iter().all(|&s| s >= 1), "{name}: no 0 sample");
        }
        assert!(sine[64] > 250 && sine[192] < 6 && (sine[0] as i32 - 128).abs() <= 1, "sine: {:?}", &sine[..8]);
        assert!(square[..128].iter().all(|&s| s == 255) && square[128..].iter().all(|&s| s == 1), "square");
        assert!(saw.windows(2).all(|w| w[1] >= w[0]) && saw[0] == 1 && saw[255] == 255, "saw");
        assert!(tri[127] >= 254 && tri[0] == 1 && tri[255] <= 3, "triangle");
        // a custom wave: its page, and it plays
        let o = r.exec("iigs.wavetable('organ', [1 + (i * 7) % 255 for i in range(256)]); iigs.instrument(1, 'organ'); iigs.note(1, 22000, 30)", 600).unwrap().text;
        assert_eq!(o, "");
        assert!(sounding(&r, 1) && voice(&r, 1).ptr == 5, "the first custom wave is page 5: {}", voice(&r, 1).ptr);
        assert_eq!(page(&r, 5)[3], 22);
        for (line, err) in [("iigs.wavetable('bad', [0] * 256)", "ValueError: a wave's samples must be in range(1, 256)"),
                            ("iigs.wavetable('short', [1] * 255)", "ValueError: a wave has 256 samples"),
                            ("iigs.wavetable('sine', [1] * 256)", "ValueError: 'sine' is a built-in wave"),
                            ("iigs.wavetable('gen', (1 for i in range(256)))", "TypeError: samples must be a list or tuple")] {
            let o = r.exec(line, 600).unwrap().text;
            assert!(o.ends_with(&format!("{err}\n")), "{line}: {o}");
        }
        r.load_program("import iigs\nfor k in range(7):\n    iigs.wavetable('w' + str(k), [128] * 256)\n").unwrap();
        assert_eq!(r.exec("run()", 2000).unwrap().text, "", "eight custom waves");
        let o = r.exec("iigs.wavetable('ninth', [128] * 256)", 600).unwrap().text;
        assert!(o.ends_with("ValueError: at most 8 custom waves\n"), "{o}");
        assert_eq!(r.exec("iigs.wavetable('organ', [200] * 256)", 600).unwrap().text, "", "a reused name replaces");
        assert_eq!(page(&r, 5)[3], 200);
    }

    /// T6b U6a: the watchdog ticks inside a long native (a fill), at the
    /// prompt, and through Palimpsest's bell; what stops the voices.
    #[test]
    fn iigs_voices_tick_everywhere_and_stop_where_a_program_is_over() {
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        r.exec("import iigs; iigs.shr()", 600).unwrap();
        // inside a fill: note(v, 440, 3), then one full-screen fill (~7 frames)
        r.load_program("import iigs\niigs.note(0, 44000, 3)\niigs.fill(0, 0, 319, 199, 1)\niigs.fill(0, 0, 319, 199, 2)\n").unwrap();
        r.sync();
        let tx0 = r.m.sys.scc.b.tx.len();
        for c in b"run()\r" { r.press(*c); }
        while !sounding(&r, 0) { r.frames(1); }
        let mut f = 0;
        while sounding(&r, 0) && f < 50 { r.frames(1); f += 1; }
        assert!(f <= 4, "silent within a frame of its deadline, inside the fill: {f} frames");
        settle(&mut r, tx0);
        // at the prompt: a note typed there plays out to its deadline
        r.exec("iigs.note(1, 44000, 30)", 600).unwrap();
        let mut f = 0;
        while sounding(&r, 1) && f < 100 { r.frames(1); f += 1; }
        assert!((26..=31).contains(&f), "a note at >>> sounds to its deadline: {f}");
        // the bell (#61): once the voices are set up, Threadsnake's own, on
        // osc 0, and the chord plays on through it (frames 1, 6 and 11)
        r.load_program("import iigs\nfor v in range(3):\n    iigs.note(v, 22000 * (v + 1), 600)\nprint(chr(7), end='')\ni = 0\nwhile i < 3000:\n    i += 1\n").unwrap();
        r.sync();
        for c in b"run()\r" { r.press(*c); }
        while r.m.sys.sound.osc[0].ctrl & 1 != 0 { r.frames(1); }
        for f in 1..=11 {
            r.frames(1);
            if [1, 6, 11].contains(&f) {
                assert!((0..3).all(|v| sounding(&r, v)), "the chord at the bell's frame {f}");
                assert_eq!(r.m.sys.sound.osc[0].ctrl & 1, 0, "the bell at its frame {f}");
                assert_eq!(r.m.sys.sound.read_reg(0xE1), 0x12, "the count left alone at frame {f}");
            }
        }
        r.frames(3);
        assert_eq!(r.m.sys.sound.osc[0].ctrl & 1, 1, "the watchdog ended the bell");
        assert!((0..3).all(|v| sounding(&r, v)));
        settle(&mut r, 0);
        r.exec("iigs.stop()", 600).unwrap();
        // a caught error leaves them; an uncaught one silences
        r.load_program("import iigs\niigs.note(0, 44000, 600)\ntry:\n    1//0\nexcept ZeroDivisionError:\n    pass\n").unwrap();
        r.exec("run()", 600).unwrap();
        assert!(sounding(&r, 0), "a caught error leaves the music");
        r.exec("1//0", 600).unwrap();
        assert!((0..8).all(|v| !sounding(&r, v)), "an uncaught one silences");
        // Ctrl-C, caught or not
        r.load_program("import iigs\niigs.note(0, 44000, 600)\ntry:\n    while True:\n        pass\nexcept KeyboardInterrupt:\n    print('caught')\n").unwrap();
        r.sync();
        let tx0 = r.m.sys.scc.b.tx.len();
        for c in b"run()\r" { r.press(*c); }
        r.frames(30);
        r.press(3);
        let o = r.exec("1", 600).unwrap().text;
        assert!(o.contains("caught"), "{o}");
        assert!(sounding(&r, 0), "a caught KeyboardInterrupt leaves it");
        r.load_program("while True:\n    pass\n").unwrap();
        r.sync();
        let tx0 = r.m.sys.scc.b.tx.len();
        for c in b"run()\r" { r.press(*c); }
        r.frames(20);
        r.press(3);
        r.exec("1", 600).unwrap();
        assert!(!sounding(&r, 0), "an uncaught Ctrl-C silences");
        // a reset silences
        r.exec("iigs.note(0, 44000, 600)", 600).unwrap();
        r.m.reset();
        r.frames(120);
        assert!((0..8).all(|v| !sounding(&r, v)), "a reset");
    }

    /// T6b U6: the boot chime still plays (palimpsest.s untouched).
    #[test]
    fn the_boot_chime_still_plays() {
        let mut m = boot();
        m.sys.sound.samples.clear();
        run(&mut m, 40);
        assert!(m.sys.sound.samples.iter().any(|&s| s.abs() > 0.01), "the chime");
    }

    /// F11: a line longer than GETLN holds is not split (its tail must not
    /// run as a line of its own): the whole line is discarded, one error.
    #[test]
    fn an_overlong_repl_line_is_rejected_whole() {
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        let line = format!("x = 1{} ; y = 42", "+1".repeat(129));
        assert!(line.len() > 254);
        assert_eq!(r.exec(&line, 600).unwrap().text, "SyntaxError: line too long (more than 253 characters)\n");
        assert_eq!(r.exec("y", 100).unwrap().text, "NameError: name 'y' is not defined\n");
        let fits = format!("x = 1{}", "+1".repeat(124));
        assert!(fits.len() <= 253);
        assert_eq!(r.exec(&fits, 600).unwrap().text, "");
        assert_eq!(r.exec("x", 100).unwrap().text, "125\n");
    }

    /// T4 U1: at >>> and ..., Up ($0B, KEYIN's $8B) recalls the lines
    /// entered before, newest first, the last 10 kept; an Up past the
    /// oldest stays on it; Down ($0A) goes forward, to an empty line past
    /// the newest.
    #[test]
    fn repl_history_recalls_the_last_ten_lines_newest_first() {
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        for n in 1..=12 {
            assert_eq!(r.exec(&n.to_string(), 100).unwrap().text, format!("{n}\n"));
        }
        assert_eq!(r.exec("\x0B", 100).unwrap().text, "12\n");
        assert_eq!(r.exec(&"\x0B".repeat(10), 200).unwrap().text, "3\n");
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        for n in 1..=12 {
            r.exec(&n.to_string(), 100).unwrap();
        }
        assert_eq!(r.exec(&"\x0B".repeat(11), 200).unwrap().text, "3\n", "an 11th Up stays on the oldest");
        assert_eq!(r.exec("\x0B\x0B\x0B\x0A", 100).unwrap().text, "12\n"); // (3, 12, 11, then 12)
        assert_eq!(r.exec("\x0B\x0A", 100).unwrap().text, "", "Down past the newest: an empty line");
        assert_eq!(r.exec("\x0A\x0A2", 100).unwrap().text, "2\n", "Down at the new line does nothing");
    }

    /// A recalled line can be edited before Return, and runs as edited; the
    /// screen shows only it, even over a longer line that wrapped.
    #[test]
    fn an_edited_recall_runs_as_edited() {
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        assert_eq!(r.exec("12", 100).unwrap().text, "12\n");
        assert_eq!(r.exec("\x0B+1", 100).unwrap().text, "13\n");
        assert_eq!(r.exec("\x0B\x08\x08\x08\x087", 100).unwrap().text, "7\n");
        let long = format!("{}1", "1+".repeat(30)); // 61 characters: it wraps
        assert_eq!(r.exec(&long, 200).unwrap().text, "31\n");
        assert_eq!(r.exec("2", 100).unwrap().text, "2\n");
        for k in [0x0B, 0x0B, 0x0A] {
            r.press(k);
        }
        r.frames(20);
        let s = crate::threadsnake::screen(&r.m);
        let at = s.iter().rposition(|l| l.starts_with(">>> ")).unwrap();
        assert_eq!(s[at].trim_end().trim_end_matches('`'), ">>> 2", "(` is the cursor) {s:#?}");
        assert!(s[at + 1..].iter().all(|l| l.trim().is_empty()), "the long line's tail is erased: {s:#?}");
        r.press(0x0B);
        r.frames(10);
        let s = crate::threadsnake::screen(&r.m);
        let at = s.iter().rposition(|l| l.starts_with(">>> ")).unwrap();
        assert_eq!(format!("{}{}", s[at], s[at + 1]).trim_end().trim_end_matches('`'), format!(">>> {long}"), "{s:#?}");
        assert_eq!(r.exec("", 200).unwrap().text, "31\n");
    }

    /// Blank lines and immediate repeats aren't stored; a block's lines are
    /// recalled one at a time; the ring survives an error and a Ctrl-C.
    #[test]
    fn history_survives_an_error_and_ctrl_c() {
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        r.exec("5", 100).unwrap();
        r.exec("   ", 100).unwrap();
        r.exec("5", 100).unwrap();
        r.exec("6", 100).unwrap();
        assert_eq!(r.exec("\x0B\x0B\x0B", 100).unwrap().text, "5\n");
        assert_eq!(r.exec("1//0", 100).unwrap().text, "ZeroDivisionError: integer division or modulo by zero\n");
        r.load_program("while True:\n    pass\n").unwrap();
        for c in b"run()\r" {
            r.press(*c);
        }
        r.frames(30);
        r.press(3);
        // (run(), 1//0, then 5)
        assert_eq!(r.exec("\x0B\x0B\x0B", 100).unwrap().text, "KeyboardInterrupt\n>>> 5\n");
        r.type_line("def f():");
        r.type_line("    return 7");
        assert_eq!(r.exec("", 100).unwrap().text, "... ... ", "(the block's prompts)");
        assert_eq!(r.exec("\x0B", 100).unwrap().text, "IndentationError: unexpected indent\n", "a block's last line, alone");
        r.type_line("\x0B\x0B"); // def f(): (the repeat wasn't stored)
        r.type_line("\x0B\x0B"); // at ..., its body
        assert_eq!(r.exec("", 100).unwrap().text, "... ... ");
        assert_eq!(r.exec("f()", 100).unwrap().text, "7\n");
    }

    /// A reset clears the history (#12); and a ring whose state is out of
    /// range, its magic intact, is set up afresh, never stored past.
    #[test]
    fn a_reset_clears_the_history_and_a_bad_ring_starts_afresh() {
        use crate::cpu::Bus;
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        assert_eq!(r.exec("41", 100).unwrap().text, "41\n");
        r.m.reset();
        for _ in 0..600 {
            r.m.run_frame();
            if crate::threadsnake::screen(&r.m).iter().any(|l| l.starts_with(">>>")) {
                break;
            }
        }
        r.frames(2); // (the prompt whole first, as Repl::boot waits)
        r.m.sys.write(TS_FLAGS as u32, TS_SERIAL);
        r.sync();
        assert_eq!(r.exec("\x0B", 100).unwrap().text, "", "nothing to recall after a reset");
        assert_eq!(r.exec("42", 100).unwrap().text, "42\n");
        r.m.sys.write(0x6A02, 200); // rh_head out of range
        assert_eq!(r.exec("\x0B", 100).unwrap().text, "", "a bad ring: empty");
        assert_eq!(r.exec("43", 100).unwrap().text, "43\n");
        assert_eq!((r.m.sys.read(0x6A02), r.m.sys.read(0x6A03)), (1, 1), "afresh, one line kept");
        assert_eq!(r.exec("\x0B", 100).unwrap().text, "43\n");
    }

    /// T4 U2: a class statement typed at the REPL is a block, as a def is.
    #[test]
    fn a_class_block_at_the_repl() {
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        r.type_line("class C:");
        r.type_line("    x = 41");
        r.type_line("    def f():");
        r.type_line("        return C.x + 1");
        assert_eq!(r.exec("", 100).unwrap().text, "... ... ... ... ");
        assert_eq!(r.exec("C.f(), C", 100).unwrap().text, "(42, <class '__main__.C'>)\n");
    }

    /// F9: Ctrl-C stops a running program with KeyboardInterrupt, from the
    /// type-ahead queue (the agent's way) or the keyboard; the REPL and the
    /// program's globals survive.
    #[test]
    fn ctrl_c_stops_a_running_program() {
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        r.load_program("i = 0\nwhile True:\n    i += 1\n").unwrap();
        for c in b"run()\r" {
            r.press(*c);
        }
        r.frames(30);
        r.press(3);
        assert_eq!(r.exec("i > 0", 100).unwrap().text, "KeyboardInterrupt\n>>> True\n");
        r.load_program("def f(n):\n    return f(n)\nwhile True:\n    pass\n").unwrap();
        for c in b"run()\r" {
            r.press(*c);
        }
        r.frames(30);
        r.m.sys.adb.key_down(3);
        r.m.sys.adb.key_up();
        assert_eq!(r.exec("1+1", 100).unwrap().text, "KeyboardInterrupt\n>>> 2\n");
    }

    /// T7b U10a-0 (mailbox #63, #64): a Ctrl-C at an except clause's way
    /// out (the JUMP after its POP_EXCEPT) is raised where the jump lands,
    /// so the clause's cleanup never runs again over a cell already
    /// popped: the outer handler's exception (vm_exc) stays the outer one,
    /// as a later raise's __context__ shows. Before, it was the stale None
    /// `n = None` left there.
    #[test]
    fn ctrl_c_at_an_except_clauses_exit_keeps_the_outer_handlers_state() {
        let src = "def h():\n    pass\ndef f():\n    try:\n        raise ValueError('outer')\n    except ValueError:\n        try:\n            try:\n                raise KeyError('inner')\n            except KeyError as n:\n                pass\n            h()\n        except KeyboardInterrupt:\n            print('interrupted')\n        try:\n            raise TypeError('t')\n        except TypeError as e:\n            print(repr(e.__context__))\nf()\n";
        for torture in [false, true] {
            let mut r = crate::threadsnake::Repl::boot().unwrap();
            if torture {
                r.torture();
            }
            r.load_program(src).unwrap();
            for c in b"run()\r" {
                r.press(*c);
            }
            // the first POP_EXCEPT run is the inner clause's way out; the
            // next jump is its JUMP out: Ctrl-C there. (U10a-0b: a forward
            // jump doesn't take it; h()'s call does, inside the try.)
            let (pe, oj) = (sym("op_pop_except"), sym("op_jump_forward"));
            let (mut armed, mut pressed) = (false, false);
            for _ in 0..2_000_000_000u64 {
                let pc = (r.m.cpu.pbr as u32) << 16 | r.m.cpu.pc as u32;
                if pc == pe {
                    armed = true;
                }
                if armed && pc == oj {
                    r.press(3);
                    pressed = true;
                    break;
                }
                r.m.cpu.step(&mut r.m.sys);
            }
            assert!(pressed, "never reached the clause's way out (torture {torture})");
            r.frames(if torture { 6000 } else { 300 });
            assert_eq!(r.exec("0", 6000).unwrap().text, "interrupted\nValueError('outer')\n>>> 0\n", "torture {torture}");
        }
    }

    /// T7b U10a-0 (mailbox #63, #64): `return v` inside `except E as e`, with
    /// a raise in the name's clear (a MemoryError at its STORE_GLOBAL, put
    /// there by the test): the clause's cleanup gives back the handler's
    /// own saved state, not v. Before, the clear ran after the POP_EXCEPT,
    /// so the cleanup took v (any object) for the state to put back.
    #[test]
    fn a_raise_in_an_as_names_clear_after_a_return_keeps_the_state() {
        let src = "e = 'start'\ndef f():\n    global e\n    try:\n        raise ValueError('outer')\n    except ValueError:\n        try:\n            try:\n                raise KeyError('inner')\n            except KeyError as e:\n                return 'value'\n        except MemoryError:\n            print('no memory')\n        try:\n            raise TypeError('t')\n        except TypeError as t:\n            print(repr(t.__context__))\nf()\n";
        for torture in [false, true] {
            let mut r = crate::threadsnake::Repl::boot().unwrap();
            if torture {
                r.torture();
            }
            r.load_program(src).unwrap();
            for c in b"run()\r" {
                r.press(*c);
            }
            // the first STORE_GLOBAL of None is the clear's: a MemoryError there
            let dp = crate::rom::TS_DP as u32;
            let rd32 = |r: &mut crate::threadsnake::Repl, a: u32| (0..4).map(|i| (crate::cpu::Bus::read(&mut r.m.sys, a + i) as u32) << (8 * i)).sum::<u32>();
            let og = sym("op_store_global");
            let mut hit = false;
            for _ in 0..2_000_000_000u64 {
                let pc = (r.m.cpu.pbr as u32) << 16 | r.m.cpu.pc as u32;
                if pc == og {
                    let sp = rd32(&mut r, dp + sym("vm_sp"));
                    if rd32(&mut r, sp - 4) == 4 {
                        let mem = rd32(&mut r, sym("ex_mem"));
                        for i in 0..4 {
                            crate::cpu::Bus::write(&mut r.m.sys, dp + sym("r0") + i, (mem >> (8 * i)) as u8);
                        }
                        let to = sym("ex_raise_l");
                        (r.m.cpu.pbr, r.m.cpu.pc) = ((to >> 16) as u8, to as u16);
                        hit = true;
                        break;
                    }
                }
                r.m.cpu.step(&mut r.m.sys);
            }
            assert!(hit, "never reached the clear (torture {torture})");
            r.frames(if torture { 6000 } else { 300 });
            assert_eq!(r.exec("0", 6000).unwrap().text, "no memory\nValueError('outer')\n>>> 0\n", "torture {torture}");
        }
    }

    /// `src` run, with Ctrl-C pressed as the first JUMP onto a FINALLY
    /// starts (at op_jump_forward's entry: a try body's, or a handler's, way to
    /// its finally); the output, to the prompt after.
    fn ctrl_c_at_a_jump_onto_finally(src: &str, torture: bool) -> String {
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        if torture {
            r.torture();
        }
        r.load_program(src).unwrap();
        for c in b"run()\r" {
            r.press(*c);
        }
        let dp = crate::rom::TS_DP as u32;
        let rd = |r: &mut crate::threadsnake::Repl, a: u32| crate::cpu::Bus::read(&mut r.m.sys, a);
        let rd16 = |r: &mut crate::threadsnake::Repl, a: u32| rd(r, a) as u32 | (rd(r, a + 1) as u32) << 8;
        let oj = sym("op_jump_forward");
        let mut pressed = false;
        for _ in 0..2_000_000_000u64 {
            let pc = (r.m.cpu.pbr as u32) << 16 | r.m.cpu.pc as u32;
            if pc == oj {
                let ip = rd16(&mut r, dp + sym("vm_ip")) | (rd(&mut r, dp + sym("vm_ip") + 2) as u32) << 16;
                let bc = rd16(&mut r, dp + sym("vm_bc")) | (rd(&mut r, dp + sym("vm_bc") + 2) as u32) << 16;
                let t = bc + rd16(&mut r, ip + 1);
                if rd(&mut r, ip) == 13 && rd(&mut r, t) == 65 {
                    r.press(3);
                    pressed = true;
                    break;
                }
            }
            r.m.cpu.step(&mut r.m.sys);
        }
        assert!(pressed, "never reached a jump onto a finally (torture {torture})");
        r.frames(if torture { 6000 } else { 300 });
        r.exec("0", 6000).unwrap().text
    }

    /// T7b U10a-0b (mailbox #68-#71): a Ctrl-C as a try body's last jump
    /// (an if/else's, a handler's) goes to its `FINALLY normal`: a forward
    /// jump doesn't poll, so the finally runs, and the KeyboardInterrupt
    /// comes at the next Python call (h()). At U10a-0, the jump polled
    /// where it landed, past the end of the finally's region: F never ran.
    #[test]
    fn a_ctrl_c_as_a_try_body_ends_still_runs_its_finally() {
        let tail = "def h():\n    pass\ntry:\n    g(True)\n    h()\nexcept KeyboardInterrupt:\n    print('KI')\nprint('after')\n";
        let ifelse = "def g(c):\n    try:\n        if c:\n            x = 1\n        else:\n            x = 2\n    finally:\n        print('F ran')\n";
        let handler = "def g(c):\n    try:\n        raise KeyError('k')\n    except KeyError:\n        x = 1\n    finally:\n        print('F ran')\n";
        for torture in [false, true] {
            for g in [ifelse, handler] {
                let out = ctrl_c_at_a_jump_onto_finally(&format!("{g}{tail}"), torture);
                assert_eq!(out, "F ran\nKI\nafter\n>>> 0\n", "torture {torture}: {g}");
            }
        }
    }

    /// The same as a `with` body ends: `__exit__` is a Python call, which
    /// takes the Ctrl-C as it starts (vm_push), before its body runs, as
    /// CPython 3.12 takes one at a function's start (RESUME). The
    /// KeyboardInterrupt reaches the caller's handler either way.
    #[test]
    fn a_ctrl_c_as_a_with_body_ends_is_taken_at_exits_call() {
        let w = "class W:\n    def __enter__(self):\n        return self\n    def __exit__(self, t, v, tb):\n        print('exit ran')\n        return False\n";
        let tail = "try:\n    g(True)\nexcept KeyboardInterrupt:\n    print('KI')\nprint('after')\n";
        let ifelse = "def g(c):\n    with W():\n        if c:\n            x = 1\n        else:\n            x = 2\n";
        let handler = "def g(c):\n    with W():\n        try:\n            raise KeyError('k')\n        except KeyError:\n            x = 1\n";
        for torture in [false, true] {
            for g in [ifelse, handler] {
                let out = ctrl_c_at_a_jump_onto_finally(&format!("{w}{g}{tail}"), torture);
                assert_eq!(out, "KI\nafter\n>>> 0\n", "torture {torture}: {g}");
            }
        }
    }

    /// Ctrl-C reaches a long native loop too (a builtin stepping a big
    /// iterable), not only the VM's jumps and calls; it is never lost.
    #[test]
    fn ctrl_c_stops_a_long_native_loop() {
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        for prog in [
            "x = list(range(100000000))\n",
            "x = tuple(range(100000000))\n",
            "x = all(range(1, 1000000000))\n",
            "x = max(range(1000000000))\n",
            "x = sum(range(1000000000), -500000000)\n",
            "x = list(enumerate(zip(range(100000000), range(100000000))))\n",
        ] {
            r.load_program(prog).unwrap();
            for c in b"run()\r" {
                r.press(*c);
            }
            r.frames(20);
            r.press(3);
            r.frames(5); // (stopped before 1+1 is typed, wherever in a frame)
            assert_eq!(r.exec("1+1", 400).unwrap().text, "KeyboardInterrupt\n>>> 2\n", "{prog}");
        }
    }

    /// The capture shares bank 4 with the compiler, so compiling while a
    /// capture is open is refused (T4's __repr__ could call run()).
    #[test]
    fn compiling_during_a_capture_is_refused() {
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        r.load_program("print(1)\n").unwrap();
        let out = r.exec("poke(2048, peek(2048) + 2) or run()", 300).unwrap();
        assert_eq!(out.text, "SystemError: compiling during a capture\n");
        assert_eq!(r.exec("run()", 300).unwrap().text, "1\n");
    }

    /// A comprehension typed at the REPL runs inline with hidden locals:
    /// its target does not touch the session's variable of that name.
    #[test]
    fn a_comprehension_at_the_repl_keeps_its_target_hidden() {
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        assert_eq!(r.exec("x = 5", 100).unwrap().text, "");
        assert_eq!(r.exec("[x * 2 for x in range(3)]", 100).unwrap().text, "[0, 2, 4]\n");
        assert_eq!(r.exec("{x: x for x in 'ab'}", 100).unwrap().text, "{'a': 'a', 'b': 'b'}\n");
        assert_eq!(r.exec("x", 100).unwrap().text, "5\n");
    }

    /// Any other key typed while a program runs is left for the REPL.
    #[test]
    fn other_keys_wait_for_the_repl_while_a_program_runs() {
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        r.load_program("i = 0\nwhile i < 3000:\n    i += 1\nprint(i)\n").unwrap();
        for c in b"run()\r" {
            r.press(*c);
        }
        r.frames(10);
        r.m.sys.adb.key_down(b'7');
        r.m.sys.adb.key_up();
        r.frames(300);
        let tx = String::from_utf8_lossy(&r.m.sys.scc.b.tx).into_owned();
        assert!(tx.ends_with("3000\n>>> "), "{tx:?}");
        let s = crate::threadsnake::screen(&r.m);
        assert!(s.iter().any(|l| l.starts_with(">>> 7")), "the 7 reached the next line: {s:#?}");
    }

    #[test]
    fn monitor_deposits_examines_and_calls() {
        let mut m = boot_monitor();
        // LDA #$C8 ; STA $0750 ; RTS  -> writes 'H' at the bottom-left text row
        type_line(&mut m, "300:A9 C8 8D 50 07 60");
        type_line(&mut m, "300.305");
        assert!(shows(&m, "00/0300- A9 C8 8D 50 07 60"), "{:#?}", screen(&m));
        type_line(&mut m, "300G");
        assert_eq!(m.sys.mem.slow[0x750], 0xC8);
        // 24-bit deposit into the Mega II bank.
        type_line(&mut m, "E12000:5A");
        assert_eq!(m.sys.mem.slow[0x1_2000], 0x5A);
    }

    #[test]
    fn clock_reads_the_rtc() {
        let mut m = boot_monitor();
        type_line(&mut m, "K");
        let s = screen(&m);
        let line = s.iter().rev().find(|l| l.starts_with("20")).expect("date line");
        // YYYY-MM-DD HH:MM:SS
        let b = line.as_bytes();
        assert_eq!((b[4], b[7], b[10], b[13], b[16]), (b'-', b'-', b' ', b':', b':'), "{line}");
    }

    #[test]
    fn shr_demo_turns_on_super_hires_and_key_exits() {
        let mut m = boot_monitor();
        type_line(&mut m, "S");
        run(&mut m, 30);
        assert_eq!(m.sys.video.newvideo & 0x80, 0x80);
        assert_eq!(m.sys.mem.slow[0x1_2000 + 10], 0x11, "second stripe");
        m.sys.adb.key_down(b' ');
        run(&mut m, 10);
        assert_eq!(m.sys.video.newvideo & 0x80, 0);
    }

    #[test]
    fn tone_runs_a_doc_oscillator() {
        let mut m = boot_monitor();
        m.sys.sound.samples.clear(); // the host normally drains this each frame
        m.sys.adb.key_down(b'T');
        m.sys.adb.key_up();
        run(&mut m, 3);
        m.sys.adb.key_down(b'\r');
        m.sys.adb.key_up();
        run(&mut m, 4);
        assert_eq!(m.sys.sound.osc[0].ctrl & 1, 0, "oscillator 0 running");
        assert!(m.sys.sound.samples.iter().any(|&s| s.abs() > 0.01));
        run(&mut m, 20);
        assert_eq!(m.sys.sound.osc[0].ctrl & 1, 1, "halted again");
    }

    #[test]
    fn boots_a_disk_through_the_iwm() {
        disk_boots(boot_monitor());
    }

    /// The 128 KB build (no Threadsnake) boots a disk from its monitor too.
    #[test]
    fn the_128k_build_boots_a_disk() {
        let mut m = Machine::new(image_128k().unwrap(), 18);
        run(&mut m, 120);
        disk_boots(m);
    }

    /// Insert a two-sector boot disk at the monitor, P: the boot sector
    /// prints through COUT and shows a byte from its second sector.
    fn disk_boots(mut m: Machine) {
        // Boot sector: $0800 = 2 sectors; print a message with COUT, then
        // show a byte loaded from the second sector, then hang.
        let boot_src = r#"
            .org $0800
            .byte 2
        start:
            ldy #0
        @l: lda msg,y
            beq @done
            jsr $FDED
            iny
            bne @l
        @done:
            lda $0900
            jsr $FDDA
        @hang: jmp @hang
        msg: .byte "BOOTED FROM SLOT ", $B6, " ", 0
        "#;
        let sect = crate::asm::assemble(boot_src, 0x0800, 256, 0).unwrap();
        let mut bytes = sect.bytes.clone();
        // Make the message high-bit ASCII for COUT.
        let msg_at = sect.symbols["msg"] as usize - 0x800;
        for b in &mut bytes[msg_at..] {
            if *b != 0 && *b < 0x80 { *b |= 0x80; }
        }
        let mut img = vec![0u8; 143360];
        img[..256].copy_from_slice(&bytes);
        // Sector 1 read by the boot ROM is *physical* sector 1 = DOS logical 7.
        img[7 * 256] = 0x99;
        m.insert_disk(0, &img, "test.dsk").unwrap();
        type_line(&mut m, "P");
        run(&mut m, 240);
        assert!(shows(&m, "BOOTED FROM SLOT 6 99"), "{:#?}", screen(&m));
    }

    #[test]
    fn keyq_symbols_match_the_source() {
        let img = assemble(SOURCE, ROM_BASE, ROM_SIZE, 0xFF).unwrap();
        assert_eq!(img.symbols["kqhead"], KEYQ_HEAD as u32);
        assert_eq!(img.symbols["kqtail"], KEYQ_TAIL as u32);
        assert_eq!(img.symbols["kqbuf"], KEYQ_BUF as u32);
    }

    /// The Python source in ROM (the prelude, Pythia's driver) is indented
    /// by tabs, one a level, which the lexer takes to the next multiple of
    /// 8: four spaces a level cost 8.8K of `$FD` (T5-0).
    #[test]
    fn the_prelude_is_indented_by_tabs() {
        for (name, text) in FILES.iter().filter(|(n, _)| n.ends_with("prelude.s") || n.ends_with("pythia.s")) {
            for (n, line) in text.lines().enumerate() {
                if let Some(src) = line.trim_start().strip_prefix(".byte \"") {
                    assert!(!src.starts_with(' '), "{name}:{}: a source line indented by spaces", n + 1);
                }
            }
        }
    }

    /// A method's name column (mt_tab+1) is read in one place each way
    /// (methods.s mt_jname, and mt_init's grid): str.format's column holds
    /// a placeholder whose real name is the builtin "format"'s, and a
    /// reader of its own would print `<format>` (T5 U3b, mailbox #10).
    /// mt_call reads it inline, on every method call's hot path (#22): no
    /// message of str.format's prints that err_name (#12's n7).
    #[test]
    fn only_mt_jname_reads_a_methods_name() {
        let mut bad = Vec::new();
        for (name, text) in FILES.iter().filter(|(n, _)| n.starts_with("threadsnake/")) {
            let mut label = "";
            for (n, line) in text.lines().enumerate() {
                let code = line.split(';').next().unwrap();
                if let Some((l, _)) = code.split_once(':') {
                    if !l.is_empty() && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                        label = l;
                    }
                }
                if code.contains("mt_tab+1") && !["mt_jname", "mt_init", "mt_call"].contains(&label) {
                    bad.push(format!("{name}:{}: in {label}", n + 1));
                }
            }
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }

    /// hd-writer U2b (reviewer #21): pd_wblk's body writes past the bitmap
    /// fence; every caller but the bitmap layer's flush goes through the
    /// fenced entry, pd_wblkf. Over `files`: the calls (jsr/jmp/jsl) of
    /// pd_wblk outside pdbitmap.s's pw_bmflush.
    fn unfenced_writes(files: &[(&str, &str)]) -> Vec<String> {
        let mut bad = Vec::new();
        for (name, text) in files {
            let mut label = String::new();
            for (n, raw) in text.lines().enumerate() {
                let code = raw.split(';').next().unwrap();
                if let Some((l, _)) = code.split_once(':') {
                    if !l.is_empty() && !l.starts_with(char::is_whitespace) && !l.contains(' ') && !l.starts_with('@') {
                        label = l.to_string();
                    }
                }
                let toks: Vec<&str> = code.split_whitespace().collect();
                let call = toks.windows(2).any(|w| ["jsr", "jmp", "jsl", "jml"].contains(&w[0].to_ascii_lowercase().as_str()) && w[1] == "pd_wblk");
                if call && !(*name == "threadsnake/pdbitmap.s" && label == "pw_bmflush") {
                    bad.push(format!("{name}:{}: {} (in {label})", n + 1, raw.trim()));
                }
            }
        }
        bad
    }

    #[test]
    fn only_the_bitmap_layer_calls_pd_wblk_past_the_fence() {
        let bad = unfenced_writes(FILES);
        assert!(bad.is_empty(), "{}", bad.join("\n"));
        let planted: Vec<(&str, String)> = FILES.iter().map(|(n, t)| {
            let t = if *n == "threadsnake/pdwrite.s" { t.replacen("jsr pd_wblkf", "jsr pd_wblk", 1) } else { t.to_string() };
            (*n, t)
        }).collect();
        let refs: Vec<(&str, &str)> = planted.iter().map(|(n, t)| (*n, t.as_str())).collect();
        assert_eq!(unfenced_writes(&refs).len(), 1, "a planted direct call is caught");
    }

    #[test]
    fn every_rom_file_ends_with_a_newline() {
        // Otherwise concatenation joins its last line to the next file's first.
        for (name, text) in FILES {
            assert!(text.ends_with('\n'), "{name}");
        }
    }

    /// Threadsnake runs with D = $0800 and DBR = $FE, and the assembler
    /// sizes operands by value. Two mistakes assemble silently: a direct-
    /// page name indexed by Y (only LDX/STX have dp,Y; the rest become
    /// absolute, in bank $FE), and a bank-0 address above the direct page
    /// without `f:` (absolute, so bank $FE too).
    /// The operand lint over `files` (threadsnake_operands_suit_native_mode).
    fn operand_lint(files: &[(&str, &str)]) -> Vec<String> {
        let src: String = files.iter().map(|(_, t)| *t).collect();
        let img = assemble(&src, ROM_BASE, ROM_SIZE, 0xFF).unwrap();
        // (verify.s runs with DBR = $04, T7b U10a: its tv_* names inside its
        // declared work area, TV_VLO..TV_VHI, are bank-4 offsets, absolute
        // by design; #83)
        let (vlo, vhi) = (img.symbols["TV_VLO"], img.symbols["TV_VHI"]);
        // (and cache.s's cc_* names, T7b U10b: DBR = $04 as well)
        let (clo, chi) = (img.symbols["CC_VLO"], img.symbols["CC_VHI"]);
        let no_data = ["jsr", "jmp", "jsl", "jml", "brl", "bra", "bcc", "bcs", "beq", "bne", "bmi", "bpl", "bvc", "bvs", "pea", "mvn", "mvp"];
        let mut bad = Vec::new();
        // (bridge.s and track_emu.s run in emulation mode with DBR = 0, under
        // the bridge: bank-0 operands absolute by design; track_emu.s's DBR
        // pinned by track_emu_runs_with_dbr_0)
        for (name, text) in files.iter().filter(|(n, _)| n.starts_with("threadsnake/") && !n.ends_with("bridge.s") && *n != "threadsnake/track_emu.s") {
            let own_bank4 = *name == "threadsnake/verify.s" || *name == "threadsnake/cache.s";
            for (n, raw) in text.lines().enumerate() {
                let mut code = raw.trim();
                if let Some(i) = code.find(';').filter(|_| !code.contains('\'')) {
                    code = code[..i].trim();
                }
                if let Some((l, rest)) = code.split_once(':').filter(|(l, _)| !l.contains(' ') && !l.is_empty()) {
                    if l != "f" && l != "a" && l != "z" {
                        code = rest.trim();
                    }
                }
                let (mn, operand) = code.split_once(char::is_whitespace).map_or((code, ""), |(m, o)| (m, o.trim()));
                let mn = mn.to_ascii_lowercase();
                if mn.len() != 3 || mn.starts_with('.') || operand.is_empty() || no_data.contains(&mn.as_str()) {
                    continue;
                }
                // (#93.1: in the two DBR = $04 files, `f:` on a work-area
                // offset reads bank 0: a long address needs TV_W in it)
                if let Some(long) = operand.strip_prefix("f:").filter(|_| own_bank4) {
                    let id: String = long.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
                    if let Some(&v) = img.symbols.get(&id) {
                        if (vlo..vhi).contains(&v) || (clo..chi).contains(&v) {
                            bad.push(format!("{name}:{}: {}  (a bank-4 offset read long: bank 0)", n + 1, raw.trim()));
                        }
                    }
                }
                if operand.starts_with(['#', '[', '(']) || operand.starts_with("f:") || operand.starts_with("a:") || operand.starts_with("z:") {
                    continue;
                }
                let (expr, idx) = match operand.rsplit_once(',') {
                    Some((e, i)) => (e.trim(), i.trim().to_ascii_lowercase()),
                    None => (operand, String::new()),
                };
                if idx == "s" {
                    continue;
                }
                let ident: String = expr.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
                let Some(&v) = img.symbols.get(&ident) else { continue };
                let at = format!("{name}:{}: {}", n + 1, raw.trim());
                if v < 0x100 && idx == "y" && mn != "ldx" && mn != "stx" {
                    bad.push(format!("{at}  (direct page,Y assembles absolute)"));
                }
                let own_dbr = *name == "threadsnake/verify.s" && ident.starts_with("tv_") && (vlo..vhi).contains(&v)
                    || *name == "threadsnake/cache.s" && ident.starts_with("cc_") && (clo..chi).contains(&v)
                    // (track.s's tc_merge reads the track buffer with DBR = $00,
                    // set around its loops: TC_BUF,y has no long form; pinned
                    // by track_emu_runs_with_dbr_0)
                    || *name == "threadsnake/track.s" && ident == "TC_BUF";
                if (0x100..=0xFFFF).contains(&v) && !own_dbr {
                    bad.push(format!("{at}  (bank-0 address needs f:)"));
                }
            }
        }
        bad
    }

    #[test]
    fn threadsnake_operands_suit_native_mode() {
        let bad = operand_lint(FILES);
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }

    /// #83: a 24-bit symbol where the mode has no long form. Only ORA, AND,
    /// EOR, ADC, STA, LDA, CMP and SBC have long and long,X; nothing else
    /// does, so the assembler quietly keeps the low 16 bits and the access
    /// goes through DBR. Over `files`: the operand's first symbol, unless
    /// it's forced (`f:` or `a:`), masked (`&`), or the instruction has no
    /// data operand. A table in the code's own ROM bank is fine: each bank's
    /// code runs with DBR = that bank (the seam's LONG veneers set it), but
    /// verify.s's, which runs with DBR = $04.
    fn long_lint(files: &[(&str, &str)]) -> Vec<String> {
        let src: String = files.iter().map(|(_, t)| *t).collect();
        let img = assemble(&src, ROM_BASE, ROM_SIZE, 0xFF).unwrap();
        let no_data = ["jsr", "jmp", "jsl", "jml", "brl", "bra", "bcc", "bcs", "beq", "bne", "bmi", "bpl", "bvc", "bvs", "pea", "per", "mvn", "mvp", "rep", "sep", "cop", "brk", "wdm"];
        let long = ["ora", "and", "eor", "adc", "sta", "lda", "cmp", "sbc"];
        let mut bad = Vec::new();
        for (name, text) in files {
            // (the code's bank: its last label's)
            let mut bank = None;
            for (n, raw) in text.lines().enumerate() {
                let mut code = raw.trim();
                if let Some(i) = code.find(';').filter(|_| !code.contains('\'')) {
                    code = code[..i].trim();
                }
                if let Some((l, rest)) = code.split_once(':').filter(|(l, _)| !l.contains(' ') && !l.is_empty()) {
                    if l != "f" && l != "a" && l != "z" {
                        if let Some(&a) = img.symbols.get(l).filter(|&&a| a >= ROM_BASE) {
                            bank = Some(a >> 16);
                        }
                        code = rest.trim();
                    }
                }
                let (mn, operand) = code.split_once(char::is_whitespace).map_or((code, ""), |(m, o)| (m, o.trim()));
                let mn = mn.to_ascii_lowercase();
                if mn.len() != 3 || mn.starts_with('.') || operand.is_empty() || no_data.contains(&mn.as_str()) {
                    continue;
                }
                if operand.starts_with(['#', '[', '(']) || ["f:", "a:", "z:"].iter().any(|p| operand.starts_with(p)) || operand.contains('&') {
                    continue;
                }
                let (expr, idx) = match operand.rsplit_once(',') {
                    Some((e, i)) => (e.trim(), i.trim().to_ascii_lowercase()),
                    None => (operand, String::new()),
                };
                if idx == "s" {
                    continue;
                }
                let ident: String = expr.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '$').collect();
                let v = if let Some(h) = ident.strip_prefix('$') { u32::from_str_radix(h, 16).ok() } else { img.symbols.get(&ident).copied() };
                let Some(v) = v else { continue };
                let own = bank == Some(v >> 16) && *name != "threadsnake/verify.s";
                if v > 0xFFFF && !(long.contains(&mn.as_str()) && idx != "y") && !own {
                    bad.push(format!("{name}:{}: {}  (${v:06X}: no long form, DBR's bank)", n + 1, raw.trim()));
                }
            }
        }
        bad
    }

    #[test]
    fn no_24_bit_operand_loses_its_bank() {
        let bad = long_lint(FILES);
        assert!(bad.is_empty(), "{} hits:\n{}", bad.len(), bad.join("\n"));
    }

    /// The lint's two catches: $FE code reading $FC's table by Y, and
    /// verify.s (DBR $04) reading its own bank's table by Y.
    #[test]
    fn a_table_read_through_the_wrong_bank_is_flagged() {
        let mutate = |file: &str, at: &str, add: &str| {
            let files: Vec<(&str, String)> = FILES.iter().map(|(n, t)| {
                let t = if *n == file { assert!(t.contains(at), "{at}"); t.replacen(at, &format!("{at}{add}"), 1) } else { t.to_string() };
                (*n, t)
            }).collect();
            let refs: Vec<(&str, &str)> = files.iter().map(|(n, t)| (*n, t.as_str())).collect();
            long_lint(&refs)
        };
        let bad = mutate("threadsnake/vm.s", "        lda bi_kwok,y\n", "        lda bd_kinds,y\n");
        assert!(bad.len() == 1 && bad[0].contains("lda bd_kinds,y"), "{bad:?}");
        let bad = mutate("threadsnake/verify.s", "        inc tv_runs\n", "        lda tv_rf,y\n");
        assert!(bad.len() == 1 && bad[0].contains("lda tv_rf,y"), "{bad:?}");
    }

    /// T7b U10b: the build ID is the image's CRC-32 with its slot 0, and
    /// any change to the ROM's source changes it.
    #[test]
    fn the_build_id_is_the_images_crc() {
        let id = build_id();
        let img = assemble(SOURCE, ROM_BASE, ROM_SIZE, 0xFF).unwrap();
        assert_ne!(id, 0);
        assert_eq!(id, crate::tscache::crc32(&img.bytes));
        let other = SOURCE.replace("ts_build: .byte 0, 0, 0, 0", "ts_build: .byte 0, 0, 0, 0\n        nop");
        let img2 = assemble(&other, ROM_BASE, ROM_SIZE, 0xFF).unwrap();
        assert_ne!(crate::tscache::crc32(&img2.bytes), id);
    }

    /// #91, #92: every call or jump in verify.s lands in verify.s. Its DP
    /// restore is safe only because nothing it reaches allocates (the
    /// heap's hp_ptr is in that range), and its DBR = $04 only because
    /// nothing it reaches expects $FE's. The flagged lines.
    fn verify_isolation(files: &[(&str, &str)]) -> Vec<String> {
        let text = files.iter().find(|(n, _)| *n == "threadsnake/verify.s").unwrap().1;
        let code = |raw: &str| raw.split(';').next().unwrap().trim().to_string();
        let mut defined = std::collections::BTreeSet::new();
        for raw in text.lines() {
            let c = code(raw);
            if let Some((l, _)) = c.split_once(':').filter(|(l, _)| !l.contains(' ') && !l.is_empty() && !l.starts_with('@')) {
                defined.insert(l.to_string());
            }
        }
        let mut bad = Vec::new();
        for (n, raw) in text.lines().enumerate() {
            let mut c = code(raw);
            if let Some((l, rest)) = c.clone().split_once(':').filter(|(l, _)| !l.contains(' ') && !l.is_empty()) {
                if !["f", "a", "z"].contains(&l) {
                    c = rest.trim().to_string();
                }
            }
            let (mn, op) = c.split_once(char::is_whitespace).map_or((c.as_str(), ""), |(m, o)| (m, o.trim()));
            if !["jsr", "jsl", "jmp", "jml", "brl"].contains(&mn.to_ascii_lowercase().as_str()) {
                continue;
            }
            let target: String = op.trim_start_matches(['(', '[']).trim_start_matches("f:").chars().take_while(|ch| ch.is_ascii_alphanumeric() || *ch == '_' || *ch == '@').collect();
            if !target.starts_with('@') && !defined.contains(&target) {
                bad.push(format!("verify.s:{}: {}  (lands outside verify.s)", n + 1, raw.trim()));
            }
        }
        bad
    }

    #[test]
    fn verify_s_calls_only_itself() {
        let bad = verify_isolation(FILES);
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }

    /// The lint bites: a call to an allocator, a jump to $FE's code.
    #[test]
    fn a_call_out_of_verify_s_is_flagged() {
        for add in ["        jsl ts_alloc_l\n", "        jsr gc_hold\n", "        jmp (vm_ops,x)\n", "        jml ts_raise_l\n"] {
            let files: Vec<(&str, String)> = FILES.iter().map(|(n, t)| {
                let t = if *n == "threadsnake/verify.s" { t.replacen("        inc tv_runs\n", &format!("        inc tv_runs\n{add}"), 1) } else { t.to_string() };
                (*n, t)
            }).collect();
            let refs: Vec<(&str, &str)> = files.iter().map(|(n, t)| (*n, t.as_str())).collect();
            let bad = verify_isolation(&refs);
            assert_eq!(bad.len(), 1, "{add:?}: {bad:?}");
        }
    }

    /// #93.1: `f:` on a bank-4 work-area offset, in verify.s or cache.s,
    /// is flagged (it reads bank 0).
    #[test]
    fn a_work_area_offset_read_long_is_flagged() {
        for (file, at, add) in [("threadsnake/cache.s", "cc_load:\n", "        lda f:cc_dps\n"), ("threadsnake/verify.s", "        inc tv_runs\n", "        lda f:tv_why\n")] {
            let files: Vec<(&str, String)> = FILES.iter().map(|(n, t)| {
                let t = if *n == file { assert!(t.contains(at)); t.replacen(at, &format!("{at}{add}"), 1) } else { t.to_string() };
                (*n, t)
            }).collect();
            let refs: Vec<(&str, &str)> = files.iter().map(|(n, t)| (*n, t.as_str())).collect();
            let bad = operand_lint(&refs);
            assert!(bad.len() == 1 && bad[0].contains("read long"), "{file}: {bad:?}");
        }
    }

    /// #83: verify.s's exception is its declared work area, not the tv_
    /// prefix: a tv_ name outside it is flagged.
    #[test]
    fn a_tv_name_outside_the_work_area_is_flagged() {
        let files: Vec<(&str, String)> = FILES.iter().map(|(n, t)| {
            let t = if *n == "threadsnake/verify.s" {
                assert!(t.contains("        inc tv_runs\n"));
                t.replace("        inc tv_runs\n", "        inc tv_runs\n        lda tv_stray\n") + "tv_stray = $1234\n"
            } else { t.to_string() };
            (*n, t)
        }).collect();
        let refs: Vec<(&str, &str)> = files.iter().map(|(n, t)| (*n, t.as_str())).collect();
        let bad = operand_lint(&refs);
        assert_eq!(bad.len(), 1, "{bad:?}");
        assert!(bad[0].contains("lda tv_stray") && bad[0].contains("needs f:"), "{bad:?}");
    }


    /// Each Threadsnake routine's comment says its widths on entry
    /// ("Entry A16 I16"); the assembler sizes immediates by its own
    /// .a8/.a16/.i8/.i16 state, carried line to line. They must agree at
    /// the routine's label, or its immediates are the wrong length (the
    /// design's named hazard; rp_scan had it). The assembler takes widths
    /// only from those directives (never from rep/sep), so following them
    /// and the M8/M16/MX16 macros reproduces it exactly; a new width macro
    /// must be added to the match below, or it goes unseen.
    #[test]
    fn threadsnake_routines_are_assembled_at_their_declared_widths() {
        let width = |c: &str, reg: char| -> Option<bool> {
            let at = c.find("Entry ")?;
            let rest = &c[at..];
            let i = rest.find(reg)?;
            match &rest[i + 1..] {
                r if r.starts_with("16") => Some(true),
                r if r.starts_with('8') => Some(false),
                _ => None,
            }
        };
        let (mut a16, mut i16) = (false, false);
        let mut comment = String::new();
        let mut checked = 0;
        let mut bad = Vec::new();
        for (name, text) in FILES {
            for (n, raw) in text.lines().enumerate() {
                let t = raw.trim();
                if let Some(c) = t.strip_prefix(';') {
                    comment.push_str(c);
                    continue;
                }
                let code = t.split(';').next().unwrap().trim();
                let label = code.split_once(':').filter(|(l, _)| {
                    let l = l.strip_prefix('@').unwrap_or(l);
                    !l.is_empty() && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                });
                let stmt = label.map_or(code, |(_, rest)| rest.trim());
                match stmt {
                    ".a8" => a16 = false,
                    ".a16" => a16 = true,
                    ".i8" => i16 = false,
                    ".i16" => i16 = true,
                    "MX16" => (a16, i16) = (true, true),
                    "M8" => a16 = false,
                    "M16" => a16 = true,
                    _ => {}
                }
                if code.starts_with('.') || code.is_empty() {
                    continue; // directives keep the comment above them
                }
                if let (Some((l, _)), true) = (label, name.starts_with("threadsnake/")) {
                    if l.starts_with('@') {
                        continue;
                    }
                    for (reg, state) in [('A', a16), ('I', i16)] {
                        if let Some(declared) = width(&comment, reg) {
                            checked += 1;
                            if declared != state {
                                bad.push(format!("{name}:{}: {code}  declares {reg}{} but assembles {reg}{}",
                                    n + 1, if declared { 16 } else { 8 }, if state { 16 } else { 8 }));
                            }
                        }
                    }
                }
                comment.clear();
            }
        }
        assert!(checked > 100, "only {checked} declarations found");
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }

    #[test]
    fn threadsnake_symbols_match_the_source() {
        let img = assemble(SOURCE, ROM_BASE, ROM_SIZE, 0xFF).unwrap();
        assert_eq!(img.symbols["ts_dp"], TS_DP as u32);
        assert_eq!(TS_DP as u32 + img.symbols["ts_flags"], TS_FLAGS as u32);
        assert_eq!(img.symbols["TSF_SERIAL"], TS_SERIAL as u32);
        assert_eq!(img.symbols["TSF_TORTURE"], TS_TORTURE as u32);
        assert_eq!(img.symbols["ts_program"], TS_PROGRAM);
    }

    #[test]
    fn keyin_drains_the_type_ahead_queue_without_the_keyboard_strobe() {
        use crate::cpu::Bus;
        let mut m = boot_monitor();
        let ram_lines = |m: &Machine| screen(m).iter().filter(|l| l.starts_with("RAM:")).count();
        assert_eq!(ram_lines(&m), 1);
        for (i, k) in [b'I', 0x0D].into_iter().enumerate() {
            m.sys.write((KEYQ_BUF + i as u16) as u32, k);
        }
        m.sys.write(KEYQ_TAIL as u32, 2);
        for _ in 0..30 {
            m.run_frame();
            assert_eq!(m.sys.adb.kbd & 0x80, 0, "keyboard strobe set");
        }
        assert_eq!(ram_lines(&m), 2, "{:#?}", screen(&m));
        assert_eq!(m.sys.mem.fast[KEYQ_HEAD as usize], 2, "queue drained");
    }

    // ---- T7a U1: the 3.5" drive's control layer (sony.s) -------------------

    fn syms() -> &'static std::collections::HashMap<String, u32> {
        static S: std::sync::OnceLock<std::collections::HashMap<String, u32>> = std::sync::OnceLock::new();
        S.get_or_init(|| assemble(SOURCE, ROM_BASE, ROM_SIZE, 0xFF).unwrap().symbols)
    }

    fn sym(name: &str) -> u32 {
        *syms().get(name).unwrap_or_else(|| panic!("no symbol {name}"))
    }

    /// `name`'s long entry called with A = `a`: (A, carry) at its return.
    fn sn(r: &mut crate::threadsnake::Repl, name: &str, a: u16) -> (u16, bool) {
        wsession(r, name);
        let c = r.call(sym(name), a, 20_000_000).unwrap();
        (c.a, c.p & 1 != 0)
    }

    /// A writer routine runs in a writer's session (pd_wchk, as the
    /// natives set it after pd_begin: #104, #107), so its lookups are the
    /// strict ones and pw_wonly lets it in.
    fn wsession(r: &mut crate::threadsnake::Repl, name: &str) {
        if name.starts_with("pw_") {
            crate::cpu::Bus::write(&mut r.m.sys, sym("pd_wchk"), 1);
            crate::cpu::Bus::write(&mut r.m.sys, sym("pd_wchk") + 1, 0);
        }
    }

    /// An 800K image whose every block starts with its number.
    fn img800() -> Vec<u8> {
        let mut img = vec![0u8; crate::drive35::BLOCKS_800K * 512];
        for b in 0..crate::drive35::BLOCKS_800K {
            img[b * 512] = b as u8;
            img[b * 512 + 1] = (b >> 8) as u8;
        }
        img
    }

    use crate::iwm::DiskEvent;

    fn strobes(r: &crate::threadsnake::Repl) -> Vec<DiskEvent> {
        r.m.sys.iwm.disk_log.as_deref().unwrap().iter().copied().filter(|e| matches!(e, DiskEvent::Strobe { .. })).collect()
    }

    /// Lead #14: every strobe and every 3.5" status read (all of them the
    /// ROM's, in these pins) happened with the IWM's enable on, as a real
    /// drive needs; the model doesn't enforce it, the log shows it.
    fn all_enabled(r: &crate::threadsnake::Repl) {
        let log = r.m.sys.iwm.disk_log.as_deref().unwrap();
        let off: Vec<_> = log.iter().filter(|e| matches!(e, DiskEvent::Strobe { en: false, .. } | DiskEvent::Sense { en: false, .. })).collect();
        assert!(off.is_empty(), "with the enable off: {off:?}");
    }

    /// The ROM's command table (sony.s sn_cmds), each entry CA2 CA1 CA0
    /// SEL: exactly the reader's five, and nothing that ejects.
    fn sn_table() -> Vec<u8> {
        let img = image().unwrap();
        let at = (sym("sn_cmds") - ROM_BASE) as usize;
        let n = (sym("sn_cmds_end") - sym("sn_cmds")) as usize;
        img[at..at + n].to_vec()
    }

    #[test]
    fn sony_command_table_is_the_readers_six() {
        // DIRTN in, out; STEP; motor on, off (T7a-0's table); and U4's
        // SWITCHED clear (CA2 and SEL high, #26), for the volume table.
        // Never 110 + CA2 (eject: $0E).
        assert_eq!(sn_table(), vec![0x00, 0x08, 0x02, 0x04, 0x0C, 0x09]);
        assert!(!sn_table().contains(&0x0E));
        for (name, k) in [("SN_IN", 0), ("SN_OUT", 1), ("SN_STEP", 2), ("SN_MON", 3), ("SN_MOFF", 4), ("SN_CLRSW", 5)] {
            assert_eq!(sym(name), k, "{name}");
        }
    }

    #[test]
    fn sony_status_lines_read_through_the_rom() {
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        let img = img800();
        r.insert_disk_at(0, &img).unwrap();
        r.m.sys.iwm.disk_log = Some(Vec::new());
        r.m.sys.io_log = Some(Vec::new());
        let stat = |r: &mut crate::threadsnake::Repl, reg: u16| sn(r, "sn_stat_l", reg).0;
        assert_eq!(sn(&mut r, "sn_begin_l", 0), (0, false), "drive 1's session");
        assert_eq!(r.m.sys.iwm.mode(), 0x0F, "the 3.5\" mode: latch, async, no timer, 2 us cells");
        assert!(r.m.sys.iwm.motor_on(), "the enable on (a real drive answers only then)");
        assert_eq!(stat(&mut r, 0xE), 0, "DRVIN low: a drive");
        assert_eq!(stat(&mut r, 0x1), 0, "CSTIN low: a disk in");
        assert_eq!(stat(&mut r, 0x3), 1, "WRTPRT high: writable");
        assert_eq!(stat(&mut r, 0x4), 1, "MOTORON high: stopped");
        assert_eq!(stat(&mut r, 0x5), 0, "TK0 low: at track 0");
        r.m.sys.iwm.drives35[0].disk.as_mut().unwrap().write_protect = true;
        assert_eq!(stat(&mut r, 0x3), 0, "WRTPRT low: protected");
        r.m.sys.iwm.drives35[0].disk.as_mut().unwrap().write_protect = false;
        r.m.sys.iwm.drives35[0].track = 7;
        assert_eq!(stat(&mut r, 0x5), 1, "TK0 high off track 0");
        r.m.sys.iwm.drives35[0].track = 0;
        assert_eq!(sn(&mut r, "sn_cmd_l", sym("SN_MON") as u16).1, false);
        assert_eq!(stat(&mut r, 0x4), 0, "MOTORON low: running");
        assert!(r.m.sys.iwm.drives35[0].motor_on());
        assert_eq!(sn(&mut r, "sn_cmd_l", 6).1, true, "an index past the table: refused");
        assert_eq!(sn(&mut r, "sn_cmd_l", 0xFFFF).1, true);
        sn(&mut r, "sn_end_l", 0);
        assert!(!r.m.sys.iwm.drives35[0].motor_on(), "the drive's own motor off at the end");
        assert!(!r.m.sys.iwm.motor_on(), "the enable off");
        assert_eq!(r.m.sys.iwm.mode(), 0x00, "the IWM's mode as reset left it");
        assert!(!r.m.sys.iwm.sel35, "$C031 back to slot 6");
        // Drive 2, empty: CSTIN high.
        sn(&mut r, "sn_begin_l", 1);
        assert_eq!(stat(&mut r, 0x1), 1, "CSTIN high: no disk in drive 2");
        sn(&mut r, "sn_end_l", 0);
        // The log: every strobe one of the table's, the motor's on and off
        // to drive 1, the off to drive 2; the mode written only in begin
        // and end; $C031 written whole, never read.
        let s = strobes(&r);
        let on = DiskEvent::Strobe { drive: 0, ca: 0b010, sel: false, en: true };
        let off = |d| DiskEvent::Strobe { drive: d, ca: 0b110, sel: false, en: true };
        assert_eq!(s, vec![on, off(0), off(1)], "{s:?}");
        let modes: Vec<_> = r.m.sys.iwm.disk_log.as_deref().unwrap().iter().filter(|e| matches!(e, DiskEvent::Mode(_))).copied().collect();
        assert_eq!(modes, [0x0F, 0x00, 0x0F, 0x00].map(DiskEvent::Mode));
        let senses = r.m.sys.iwm.disk_log.as_deref().unwrap().iter().filter(|e| matches!(e, DiskEvent::Sense { .. })).count();
        assert_eq!(senses, 9, "one logged status read a sn_stat call, and none from the guard");
        let io = r.m.sys.io_log.as_deref().unwrap();
        assert!(io.iter().all(|&(a, w, _)| a != 0xC031 || w.is_some()), "$C031 never read");
        all_enabled(&r);
        assert_eq!(r.disks_unchanged(), Ok(()));
    }

    #[test]
    fn sony_mode_waits_out_a_running_enable_and_writes_nothing() {
        // A program started the enable (slot 6's motor, its one-second
        // timer in mode 0): begin turns it off, waits until the status
        // says so, then writes the mode (U11b's guard, lead #7).
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        let img = img800();
        r.insert_disk_at(0, &img).unwrap();
        r.m.sys.iwm.disk_log = Some(Vec::new());
        r.exec("poke(0xC0E9, 0)", 100).unwrap();
        assert!(r.m.sys.iwm.motor_on());
        assert_eq!(sn(&mut r, "sn_begin_l", 0), (0, false));
        assert_eq!(r.m.sys.iwm.mode(), 0x0F);
        sn(&mut r, "sn_end_l", 0);
        all_enabled(&r);
        assert_eq!(r.disks_unchanged(), Ok(()));
    }

    #[test]
    fn slot_6_after_a_3_5_session_strobes_no_3_5_command() {
        // Reviewer #3, lead #5: a 3.5" session, then slot 6 reads (their
        // recal and seeks drive the phase lines): no phase access becomes a
        // 3.5" command, and neither disk changes. And with $C031's 3.5"
        // select left set by a program, rdblk clears it first. Since U4,
        // a disk session reads the 3.5" drives' status (the volume table,
        // a session of its own ended by its motor-off), so the strobes a
        // read may make are those: never DIRTN, STEP or eject, the ones
        // a stepper's phases would make.
        use crate::prodos::{build, Node, BLOCKS_140K};
        let five = build(&[Node::File("data.txt".into(), b"hello\n".to_vec())], "FIVE", BLOCKS_140K).unwrap();
        let img = img800();
        for poke in ["", "poke(0xC031, 0x40)", "poke(0xC031, 0xC0)"] {
            let mut r = crate::threadsnake::Repl::boot().unwrap();
            r.insert_disk_at(0, &five).unwrap();
            r.insert_disk_at(0, &img).unwrap();
            r.m.sys.iwm.disk_log = Some(Vec::new());
            sn(&mut r, "sn_begin_l", 0);
            sn(&mut r, "sn_cmd_l", sym("SN_MON") as u16);
            sn(&mut r, "sn_end_l", 0);
            let out = r.exec("print(open('data.txt').read(), end='')", 4000).unwrap();
            assert_eq!(out.text, "hello\n", "{poke}: the first read (the volume table)");
            let before = strobes(&r).len();
            if !poke.is_empty() {
                r.exec(poke, 100).unwrap();
            }
            let out = r.exec("print(open('data.txt').read(), end='')", 4000).unwrap();
            assert_eq!(out.text, "hello\n", "{poke}");
            let moff = |e: &DiskEvent| matches!(e, DiskEvent::Strobe { ca: 0b110, sel: false, .. });
            let after = strobes(&r)[before..].to_vec();
            assert!(after.iter().all(moff), "{poke}: only the status scan's motor-offs: {after:?}");
            assert!(r.m.sys.iwm.drives35[0].disk.is_some(), "{poke}: not ejected");
            all_enabled(&r);
            assert_eq!(r.disks_unchanged(), Ok(()), "{poke}");
        }
    }

    #[test]
    fn a_reset_stops_the_3_5_motor() {
        // Lead #7: a Ctrl-Reset with the 3.5" motor running: ts_init turns
        // it off through the table's motor-off, and nothing is written.
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        let img = img800();
        r.insert_disk_at(0, &img).unwrap();
        r.m.sys.iwm.disk_log = Some(Vec::new());
        sn(&mut r, "sn_begin_l", 0);
        sn(&mut r, "sn_cmd_l", sym("SN_MON") as u16);
        assert!(r.m.sys.iwm.drives35[0].motor_on());
        r.m.reset();
        let mut back = false;
        for _ in 0..600 {
            r.m.run_frame();
            if crate::threadsnake::screen(&r.m).iter().any(|l| l.starts_with(">>>")) {
                back = true;
                break;
            }
        }
        assert!(back, "back at >>>");
        assert!(!r.m.sys.iwm.drives35[0].motor_on(), "the 3.5\" motor off after a reset");
        assert!(!r.m.sys.iwm.sel35);
        let table = sn_table();
        for e in strobes(&r) {
            let DiskEvent::Strobe { ca, sel, .. } = e else { unreachable!() };
            assert!(table.contains(&(ca << 1 | sel as u8)), "{e:?} is in the table");
        }
        all_enabled(&r);
        assert_eq!(r.disks_unchanged(), Ok(()));
    }

    /// Every line of `files` that touches $C031 other than by a store.
    fn c031_lint(files: &[(&str, &str)]) -> Vec<String> {
        let mut bad = Vec::new();
        for (name, text) in files {
            for (n, raw) in text.lines().enumerate() {
                let code = raw.split(';').next().unwrap().trim();
                if !code.to_ascii_uppercase().contains("C031") || code.contains('=') { continue; }
                let code = match code.split_once(':') {
                    Some((l, rest)) if !l.contains(' ') && !l.is_empty() && !["f", "a", "z"].contains(&l) => rest.trim(),
                    _ => code,
                };
                let mn = code.split_whitespace().next().unwrap_or("").to_ascii_lowercase();
                if !["sta", "stz"].contains(&mn.as_str()) {
                    bad.push(format!("{name}:{}: {}", n + 1, raw.trim()));
                }
            }
        }
        bad
    }

    #[test]
    fn the_rom_never_reads_c031() {
        // Lead #7: $C031 is written whole, never read-modify-written; the
        // ROM has no reason to read it at all.
        let bad = c031_lint(FILES);
        assert!(bad.is_empty(), "$C031 read or changed in place:\n{}", bad.join("\n"));
        for line in ["        lda f:$00C031", "@q:     lda $C031", "        tsb $C031", "x:  ora f:$00C031"] {
            assert_eq!(c031_lint(&[("t.s", line)]).len(), 1, "{line} caught");
        }
        assert!(c031_lint(&[("t.s", "@s:     sta f:$00C031\n        stz $C031")]).is_empty());
    }

    // ---- T7a U2: seek -------------------------------------------------------

    /// Seek the session's drive to `t`, calling again while it says busy
    /// (A = 1, carry set: a yield for KILL and Ctrl-C). (A, carry, calls).
    fn sn_seek(r: &mut crate::threadsnake::Repl, t: u16) -> (u16, bool, u32) {
        for calls in 1..=40 {
            let (a, c) = sn(r, "sn_seek_l", t);
            if !(c && a == 1) {
                return (a, c, calls);
            }
        }
        panic!("seek to {t} never finished");
    }

    #[test]
    fn sony_seeks_every_zone_and_back() {
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        let img = img800();
        r.insert_disk_at(0, &img).unwrap();
        r.m.sys.iwm.disk_log = Some(Vec::new());
        let peek = |r: &mut crate::threadsnake::Repl, a: u32| crate::cpu::Bus::read(&mut r.m.sys, a);
        assert_eq!(peek(&mut r, sym("sn_trk")), 0xFF, "unknown after a reset");
        assert_eq!(peek(&mut r, sym("sn_trk") + 1), 0xFF);
        sn(&mut r, "sn_begin_l", 0);
        sn(&mut r, "sn_cmd_l", sym("SN_MON") as u16);
        let mut at = 0u16;
        let mut steps = 0;
        for t in [0u16, 16, 32, 48, 64, 79, 0] {
            assert_eq!(sn_seek(&mut r, t).0, 0, "seek to {t}");
            assert_eq!(r.m.sys.iwm.drives35[0].track, t as usize, "the head at {t}");
            assert_eq!(peek(&mut r, sym("sn_trk")), t as u8, "sn_trk {t}");
            steps += t.abs_diff(at) as usize;
            at = t;
            let spt = sn(&mut r, "sn_spt_l", t).0;
            assert_eq!(spt as usize, crate::drive35::sectors_on(t as usize), "sectors on {t}");
        }
        let s = strobes(&r);
        let step = DiskEvent::Strobe { drive: 0, ca: 0b001, sel: false, en: true };
        assert_eq!(s.iter().filter(|&&e| e == step).count(), steps, "one strobe a track");
        let table = sn_table();
        for e in &s {
            let DiskEvent::Strobe { ca, sel, .. } = *e else { unreachable!() };
            assert!(table.contains(&(ca << 1 | sel as u8)), "{e:?} is in the table");
        }
        // Past the last track: refused, nothing strobed.
        let n = strobes(&r).len();
        assert_eq!(sn(&mut r, "sn_seek_l", 80), (0x27, true));
        assert_eq!(strobes(&r).len(), n);
        sn(&mut r, "sn_end_l", 0);
        all_enabled(&r);
        assert_eq!(r.disks_unchanged(), Ok(()));
    }

    #[test]
    fn sony_seek_from_an_unknown_place_finds_track_0_first() {
        // After a reset the head's place is unknown (the drive keeps it,
        // the ROM doesn't trust it): the first seek steps out until TK0,
        // then in. A long seek yields every SN_RSTEP steps.
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        let img = img800();
        r.insert_disk_at(1, &img).unwrap();
        r.m.sys.iwm.disk_log = Some(Vec::new());
        r.m.sys.iwm.drives35[1].track = 40;
        sn(&mut r, "sn_begin_l", 1);
        sn(&mut r, "sn_cmd_l", sym("SN_MON") as u16);
        let (a, c, calls) = sn_seek(&mut r, 70);
        assert_eq!((a, c), (0, false));
        assert_eq!(r.m.sys.iwm.drives35[1].track, 70);
        let rstep = sym("SN_RSTEP") as u32;
        assert!(calls >= (40 + 70) / rstep, "yields: {calls} calls of at most {rstep} steps");
        let step = DiskEvent::Strobe { drive: 1, ca: 0b001, sel: false, en: true };
        assert_eq!(strobes(&r).iter().filter(|&&e| e == step).count(), 40 + 70, "40 out, 70 in");
        assert!(strobes(&r).iter().all(|e| matches!(e, DiskEvent::Strobe { drive: 1, .. })), "drive 2 only");
        sn(&mut r, "sn_end_l", 0);
        all_enabled(&r);
        assert_eq!(r.disks_unchanged(), Ok(()));
    }

    #[test]
    fn sony_seek_with_no_track_0_gives_up() {
        // A drive whose TK0 never comes low (no drive, a broken sensor):
        // the recal gives up within its steps, $27, the place unknown.
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        r.m.sys.iwm.disk_log = Some(Vec::new());
        r.m.sys.iwm.drives35[0].track = 79;
        r.m.sys.iwm.drives35[0].stuck_off_track0 = true;
        sn(&mut r, "sn_begin_l", 0);
        let (a, c, _) = sn_seek(&mut r, 3);
        assert_eq!((a, c), (0x27, true));
        let peek = crate::cpu::Bus::read(&mut r.m.sys, sym("sn_trk"));
        assert_eq!(peek, 0xFF);
        sn(&mut r, "sn_end_l", 0);
        all_enabled(&r);
    }

    #[test]
    fn slot_6_boot_entered_directly_clears_the_3_5_select() {
        // Reviewer #15, lead #16: $C600 entered without a reset (C600G, a
        // program's jump) with $C031's 3.5" select poked on: its recal
        // reaches the Disk II, no 3.5" command, and the boot sector loads.
        use crate::prodos::{build, Node, BLOCKS_140K};
        let mut five = build(&[Node::File("data.txt".into(), b"hi\n".to_vec())], "BOOT", BLOCKS_140K).unwrap();
        five[0] = 0x01; // one sector, then JMP $0801 (a loop: "booted")
        five[1..4].copy_from_slice(&[0x4C, 0x01, 0x08]);
        five[4..256].fill(0xEA);
        let three = img800();
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        r.insert_disk_at(0, &five).unwrap();
        r.insert_disk_at(0, &three).unwrap();
        r.m.sys.iwm.disk_log = Some(Vec::new());
        r.exec("poke(0xC031, 0x40)", 100).unwrap();
        assert!(r.m.sys.iwm.sel35);
        let c = &mut r.m.cpu;
        (c.e, c.p, c.pbr, c.dbr, c.d, c.pc) = (true, 0x34, 0, 0, 0, 0xC600);
        c.s = 0x01FF;
        let mut booted = false;
        for _ in 0..600 {
            r.m.run_frame();
            if r.m.cpu.pbr == 0 && (0x0801..=0x0803).contains(&r.m.cpu.pc) {
                booted = true;
                break;
            }
        }
        assert!(booted, "the boot sector runs (pc ${:02X}:{:04X})", r.m.cpu.pbr, r.m.cpu.pc);
        assert!(strobes(&r).is_empty(), "no 3.5\" command: {:?}", strobes(&r));
        assert!(r.m.sys.iwm.drives35[0].disk.is_some());
        assert_eq!(r.disks_unchanged(), Ok(()));
    }

    // ---- T7a U3: a sector read --------------------------------------------

    /// Seek drive 1 to `t` (in a session, motor on) and read sector `s`
    /// of `side`: (A, carry, the 512 bytes at PD_BUF, the frames it took).
    fn sn_read(r: &mut crate::threadsnake::Repl, t: u16, side: u16, s: u16) -> (u16, bool, Vec<u8>, u64) {
        assert_eq!(sn_seek(r, t).0, 0, "seek {t}");
        let f0 = r.m.sys.frame;
        let (a, c) = sn(r, "sn_rdsec_l", s | side << 8);
        let f = r.m.sys.frame - f0;
        let buf = (0..512).map(|i| crate::cpu::Bus::read(&mut r.m.sys, 0x00_6C00 + i)).collect();
        (a, c, buf, f)
    }

    fn sn_session(img: &[u8]) -> crate::threadsnake::Repl {
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        r.insert_disk_at(0, img).unwrap();
        r.m.sys.iwm.disk_log = Some(Vec::new());
        sn(&mut r, "sn_begin_l", 0);
        sn(&mut r, "sn_cmd_l", sym("SN_MON") as u16);
        r
    }

    #[test]
    fn sony_reads_a_sector_of_every_zone_byte_for_byte() {
        let mut img = img800();
        for (i, b) in img.iter_mut().enumerate() {
            if i % 512 >= 2 { *b = (i * 7 + i / 512 * 13) as u8; }
        }
        let mut r = sn_session(&img);
        let mut worst = 0;
        for t in [0u16, 15, 16, 31, 32, 47, 48, 63, 64, 79] {
            let n = crate::drive35::sectors_on(t as usize);
            for side in 0..2 {
                for s in [0, n / 2, n - 1] {
                    let (a, c, buf, f) = sn_read(&mut r, t, side, s as u16);
                    assert_eq!((a, c), (0, false), "t{t} side{side} s{s}");
                    let block = crate::drive35::first_block(t as usize) + side as usize * n + s;
                    assert!(buf == img[block * 512..block * 512 + 512], "t{t} side{side} s{s}: block {block}");
                    worst = worst.max(f);
                }
            }
        }
        // (one revolution is 143 ms on track 0, 9 frames: a sector comes
        // within one, and the seek's own time is outside this count)
        assert!(worst <= 10, "a sector within a revolution: {worst} frames");
        sn(&mut r, "sn_end_l", 0);
        all_enabled(&r);
        assert_eq!(r.disks_unchanged(), Ok(()));
    }

    #[test]
    fn sony_read_failures_are_bounded_and_write_nothing() {
        let img = img800();
        // A data field whose checksum fails, every time: $27 within the
        // read's budget.
        let mut r = sn_session(&img);
        let tr = &mut r.m.sys.iwm.drives35[0].disk.as_mut().unwrap().tracks[0];
        let at = (0..tr.len() - 4).find(|&i| tr[i..i + 4] == [0xD5, 0xAA, 0xAD, crate::iwm::GCR62[3]]).unwrap();
        tr[at + 4 + 100] = if tr[at + 4 + 100] == 0x96 { 0x97 } else { 0x96 };
        let (a, c, _, f) = sn_read(&mut r, 0, 0, 3);
        assert_eq!((a, c), (0x27, true), "a bad checksum");
        assert!(f <= 60, "gives up within a second: {f} frames");
        let (a, c, buf, _) = sn_read(&mut r, 0, 0, 4);
        assert_eq!((a, c), (0, false), "its neighbour reads");
        assert_eq!(buf[..2], [4, 0]);
        // No such sector (8 on track 79): $27, bounded.
        let (a, c, _, f) = sn_read(&mut r, 79, 0, 8);
        assert_eq!((a, c), (0x27, true), "sector 8 of a zone of 8");
        assert!(f <= 60, "{f} frames");
        // The head on another track than the ROM thinks: $27, and the
        // place no longer trusted.
        r.m.sys.iwm.drives35[0].track = 5;
        let (a, c) = sn(&mut r, "sn_rdsec_l", 0);
        assert_eq!((a, c), (0x27, true), "a wrong track");
        assert_eq!(crate::cpu::Bus::read(&mut r.m.sys, sym("sn_trk")), 0xFF);
        let (a, c, buf, _) = sn_read(&mut r, 79, 1, 7);
        assert_eq!((a, c), (0, false), "found again after a recal");
        let block = crate::drive35::first_block(79) + 8 + 7;
        assert_eq!(buf[..2], [block as u8, (block >> 8) as u8]);
        sn(&mut r, "sn_end_l", 0);
        all_enabled(&r);
        assert_eq!(r.m.sys.iwm.nibbles_written, 0);
        // The motor never started: $27 at once (MOTORON read first), and
        // no disk in the drive: $28 at once (CSTIN), as T6a's "no disk".
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        r.insert_disk_at(0, &img).unwrap();
        r.m.sys.iwm.disk_log = Some(Vec::new());
        sn(&mut r, "sn_begin_l", 0);
        let (a, c, _, f) = sn_read(&mut r, 0, 0, 0);
        assert_eq!((a, c), (0x27, true), "no motor");
        assert!(f <= 1, "{f} frames");
        sn(&mut r, "sn_end_l", 0);
        sn(&mut r, "sn_begin_l", 1);
        sn(&mut r, "sn_cmd_l", sym("SN_MON") as u16);
        let (a, c) = sn(&mut r, "sn_rdsec_l", 0);
        assert_eq!((a, c), (0x28, true), "no disk in drive 2");
        sn(&mut r, "sn_end_l", 0);
        all_enabled(&r);
        assert_eq!(r.disks_unchanged(), Ok(()));
        // A spinning disk with nothing on it (every nibble $FF): the poll
        // budget ends it.
        let mut r = sn_session(&img);
        for tr in r.m.sys.iwm.drives35[0].disk.as_mut().unwrap().tracks.iter_mut() {
            tr.fill(0xFF);
        }
        let (a, c, _, f) = sn_read(&mut r, 0, 0, 0);
        assert_eq!((a, c), (0x27, true), "unformatted");
        assert!(f <= 60, "unformatted: {f} frames");
        eprintln!("unformatted: {f} frames");
        sn(&mut r, "sn_end_l", 0);
        assert_eq!(r.m.sys.iwm.nibbles_written, 0);
    }

    /// sn_rdts(track | side << 7 | sector << 8) called while it says busy:
    /// (A, carry, calls).
    fn sn_rdts(r: &mut crate::threadsnake::Repl, t: u16, side: u16, s: u16) -> (u16, bool, u32) {
        for calls in 1..=60 {
            let (a, c) = sn(r, "sn_rdts_l", t | side << 7 | s << 8);
            if !(c && a == 1) {
                return (a, c, calls);
            }
        }
        panic!("sn_rdts never finished");
    }

    fn dirtn(r: &crate::threadsnake::Repl) -> Vec<bool> {
        strobes(r).iter().filter_map(|e| match *e {
            DiskEvent::Strobe { ca, sel: false, .. } if ca & 0b011 == 0 => Some(ca & 0b100 != 0),
            _ => None,
        }).collect()
    }

    #[test]
    fn sony_a_stale_place_is_found_by_the_address_field_and_one_recal() {
        // Lead #23, the verifier's #24 case: the ROM thinks track 10; a
        // program stepped the head to 40. A read of track 60 seeks 50 in
        // (to 79, the last track), sees track 79 in the address field,
        // forgets the place, recalibrates once and lands.
        let img = img800();
        let mut r = sn_session(&img);
        assert_eq!(sn_seek(&mut r, 10).0, 0);
        r.m.sys.iwm.drives35[0].track = 40;
        let before = strobes(&r).len();
        let (a, c, _) = sn_rdts(&mut r, 60, 0, 3);
        assert_eq!((a, c), (0, false));
        let block = crate::drive35::first_block(60) + 3;
        let got: Vec<u8> = (0..2).map(|i| crate::cpu::Bus::read(&mut r.m.sys, 0x00_6C00 + i)).collect();
        assert_eq!(got, [block as u8, (block >> 8) as u8]);
        assert_eq!(r.m.sys.iwm.drives35[0].track, 60);
        let steps = strobes(&r)[before..].iter().filter(|e| matches!(e, DiskEvent::Strobe { ca: 0b001, .. })).count();
        assert_eq!(steps, 50 + 79 + 60, "50 in, a recal of 79, 60 in");
        // DIRTN out only for a recal (the seek re-sends its direction
        // each yielding call): exactly one, after the seek to 10's.
        let outs = dirtn(&r).iter().filter(|&&o| o).count();
        assert_eq!(outs, 2, "the cold start's recal, then the one for the stale place");
        sn(&mut r, "sn_end_l", 0);
        all_enabled(&r);
        assert_eq!(r.disks_unchanged(), Ok(()));
    }

    #[test]
    fn sony_a_second_mismatch_is_an_error() {
        // Track 60's address fields all say 61 (checksums right): the
        // read recalibrates once, finds 61 again, and gives up, $27.
        let img = img800();
        let mut r = sn_session(&img);
        let tr = &mut r.m.sys.iwm.drives35[0].disk.as_mut().unwrap().tracks[120];
        let g = crate::iwm::GCR62;
        let inv = |n: u8| g.iter().position(|&x| x == n).unwrap() as u8;
        let mut n = 0;
        for i in 0..tr.len() - 8 {
            if tr[i..i + 3] == [0xD5, 0xAA, 0x96] {
                let v: Vec<u8> = (3..8).map(|k| inv(tr[i + k])).collect();
                let t = 61u8 & 0x3F;
                tr[i + 3] = g[t as usize];
                tr[i + 7] = g[(t ^ v[1] ^ v[2] ^ v[3]) as usize];
                n += 1;
            }
        }
        assert_eq!(n, 9, "track 60: 9 sectors");
        let (a, c, _) = sn_rdts(&mut r, 60, 0, 3);
        assert_eq!((a, c), (0x27, true));
        let outs = dirtn(&r).iter().filter(|&&o| o).count();
        assert_eq!(outs, 2, "the cold start's recal, then exactly one more");
        assert_eq!(crate::cpu::Bus::read(&mut r.m.sys, sym("sn_trk")), 0xFF, "the place not known after");
        sn(&mut r, "sn_end_l", 0);
        all_enabled(&r);
        assert_eq!(r.m.sys.iwm.nibbles_written, 0);
    }

    /// trackread: the code the operand lint lets name bank 0 without `f:`
    /// runs with DBR = $00: every entry of track_emu.s (the 5.25" half,
    /// under the bridge) and tc_merge's three loops (track.s), each seen,
    /// over a 5.25" session's first block (spin-up, seek, fill, merge).
    #[test]
    fn track_emu_runs_with_dbr_0() {
        use crate::prodos::{build, Node, BLOCKS_140K};
        let img = build(&[Node::File("a.txt".into(), b"a\n".to_vec())], "DBR", BLOCKS_140K).unwrap();
        for at in ["tf_take", "tf_seek", "tf_ms", "tf_spin", "tf_bit", "tc_merge@p0", "tc_merge@p1", "tc_merge@p2"] {
            let mut r = crate::threadsnake::Repl::boot().unwrap();
            r.insert_disk_at(0, &img).unwrap();
            crate::cpu::Bus::write(&mut r.m.sys, 0x00_6A10, 0); // (pd_ht: the head at track 0, no cold recal)
            sn(&mut r, "pd_begin_l", 0);
            crate::cpu::Bus::write(&mut r.m.sys, sym("pd_unit"), 0);
            crate::cpu::Bus::write(&mut r.m.sys, sym("pd_unit") + 1, 0);
            let mut dbrs = Vec::new();
            // (track_emu.s runs from bank 0, PBR = 0; tc_merge from $FF)
            let bp = if at.starts_with("tf_") { sym(at) & 0xFFFF } else { sym(at) };
            r.call_hook(sym("pd_blk_l"), 17, 200_000_000, bp, |m| dbrs.push(m.cpu.dbr)).unwrap();
            sn(&mut r, "pd_done_l", 0);
            assert!(!dbrs.is_empty(), "{at} reached");
            assert!(dbrs.iter().all(|&d| d == 0), "{at}: DBR {dbrs:02X?}");
        }
    }

    /// trackread: track.s's seek steps are ProDOS 8's, byte for byte, from
    /// the P8 file of GS/OS 6.0.4's System.Disk (roms/, which isn't in
    /// the repository: said and passed when it's missing). Its seek loop
    /// (DOS 3.3's SEEKABS) at P8 offset $343B: the cap CMP #$09 at $3462,
    /// ONTBL at $3673 and OFFTBL at $367C, nine each, then MSWAIT.
    #[test]
    fn prodos_8s_seek_tables_are_tf_seeks() {
        let Ok(img) = std::fs::read("roms/gsos604_System.Disk.po") else {
            eprintln!("roms/gsos604_System.Disk.po missing: not checked");
            return;
        };
        let v = crate::prodos::Volume::new(&img);
        let p8 = v.read(&v.lookup("system/p8").expect("SYSTEM/P8"));
        assert_eq!(p8.len(), 17128, "the P8 this cites");
        let rom = image().unwrap();
        let at = |s: &str, n: usize| { let o = (sym(s) - ROM_BASE) as usize; rom[o..o + n].to_vec() };
        assert_eq!(&p8[0x3673..0x3673 + 9], &at("tf_ontbl", 9)[..], "ONTBL");
        assert_eq!(&p8[0x367C..0x367C + 9], &at("tf_offtbl", 9)[..], "OFFTBL");
        assert_eq!(&p8[0x3462..0x3466], &[0xC9, 0x09, 0xB0, 0x02], "P8's cap, CMP #$09");
        assert_eq!(at("tf_seek@max", 2), [0xC9, 0x09], "tf_seek's cap");
        assert_eq!(&p8[0x3685..0x3685 + 4], &[0xA2, 0x11, 0xCA, 0xD0], "then MSWAIT: LDX #$11, DEX, BNE");
    }

    // ---- T7a U4: the block call, by unit ----------------------------------

    /// pd_blk with the lookup's unit `unit` (0: slot 6 drive 1; 1, 2: the
    /// 3.5" drives): (A, carry, PD_BUF's first two bytes).
    fn pd_blk(r: &mut crate::threadsnake::Repl, unit: u8, block: u16) -> (u16, bool, [u8; 2]) {
        crate::cpu::Bus::write(&mut r.m.sys, sym("pd_unit"), unit);
        crate::cpu::Bus::write(&mut r.m.sys, sym("pd_unit") + 1, 0);
        let (a, c) = sn(r, "pd_blk_l", block);
        let b = [crate::cpu::Bus::read(&mut r.m.sys, 0x00_6C00), crate::cpu::Bus::read(&mut r.m.sys, 0x00_6C01)];
        (a, c, b)
    }

    fn modes(r: &crate::threadsnake::Repl) -> Vec<u8> {
        r.m.sys.iwm.disk_log.as_deref().unwrap().iter().filter_map(|e| match *e { DiskEvent::Mode(m) => Some(m), _ => None }).collect()
    }

    #[test]
    fn pd_blk_reads_by_unit_one_drive_session_at_a_time() {
        // #4, #12: the block call takes the unit; a 3.5" read ends a 5.25"
        // session first and the other way round, so neither reads with the
        // other's mode or enable. In one session: 5.25", 3.5", 5.25", 3.5"
        // drive 2, past the end.
        use crate::prodos::{build, Node, BLOCKS_140K};
        let mut five = build(&[Node::File("a.txt".into(), b"a\n".to_vec())], "FIVE", BLOCKS_140K).unwrap();
        five[3 * 512] = 0x33;
        five[3 * 512 + 1] = 0x55;
        let three = img800();
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        r.insert_disk_at(0, &five).unwrap();
        r.insert_disk_at(0, &three).unwrap();
        r.insert_disk_at(1, &three).unwrap();
        r.m.sys.iwm.disk_log = Some(Vec::new());
        sn(&mut r, "pd_begin_l", 0);
        assert_eq!(pd_blk(&mut r, 0, 3), (0, false, [0x33, 0x55]), "5.25\" block 3");
        assert_eq!(pd_blk(&mut r, 1, 1234), (0, false, [1234 % 256, 1234 / 256].map(|b| b as u8)), "3.5\" block 1234");
        assert_eq!(crate::cpu::Bus::read(&mut r.m.sys, 0x00_6A1A), 0, "the 5.25\" session ended (pd_on)");
        assert_eq!(pd_blk(&mut r, 0, 3), (0, false, [0x33, 0x55]), "5.25\" again");
        assert_eq!(pd_blk(&mut r, 2, 1599), (0, false, [1599 % 256, 1599 / 256].map(|b| b as u8)), "3.5\" drive 2, the last block");
        assert_eq!(pd_blk(&mut r, 1, 1600).0, 0x2D, "past an 800K disk");
        assert_eq!(pd_blk(&mut r, 2, 0), (0, false, [0, 0]));
        sn(&mut r, "pd_done_l", 0);
        assert_eq!(modes(&r), [0x04, 0x00, 0x0F, 0x00, 0x04, 0x00, 0x0F, 0x00], "each drive's mode before its reads, and back");
        assert!(!r.m.sys.iwm.motor_on() && !r.m.sys.iwm.drives35[0].motor_on() && !r.m.sys.iwm.drives35[1].motor_on(), "every motor off");
        assert!(!r.m.sys.iwm.sel35);
        all_enabled(&r);
        assert_eq!(r.disks_unchanged(), Ok(()));
    }

    // ---- T7b U6: a block written, and read back (pd_wblk) -----------------

    fn put_buf(r: &mut crate::threadsnake::Repl, data: &[u8]) {
        for (i, &b) in data.iter().enumerate() {
            crate::cpu::Bus::write(&mut r.m.sys, 0x00_6C00 + i as u32, b);
        }
    }

    fn get_buf(r: &mut crate::threadsnake::Repl) -> Vec<u8> {
        (0..512).map(|i| crate::cpu::Bus::read(&mut r.m.sys, 0x00_6C00 + i)).collect()
    }

    /// pd_wblk with the lookup's unit `unit`: (A, carry).
    fn pd_wblk(r: &mut crate::threadsnake::Repl, unit: u8, block: u16) -> (u16, bool) {
        crate::cpu::Bus::write(&mut r.m.sys, sym("pd_unit"), unit);
        crate::cpu::Bus::write(&mut r.m.sys, sym("pd_unit") + 1, 0);
        sn(r, "pd_wblk_l", block)
    }

    /// 512 bytes that differ from every block of the test images, with
    /// the nibble marks' values in them ($D5, $AA, $96, $AD, $DE).
    fn pattern(seed: u8) -> Vec<u8> {
        (0..512).map(|i| match i % 97 {
            0 => 0xD5, 1 => 0xAA, 2 => 0x96, 3 => 0xAD, 4 => 0xDE,
            _ => (i as u8).wrapping_mul(37) ^ seed ^ (i >> 8) as u8,
        }).collect()
    }

    /// The image in unit `unit`'s drive, as the drive's tracks now decode.
    fn image_of(r: &mut crate::threadsnake::Repl, unit: u8) -> Vec<u8> {
        match unit {
            0 => r.m.sys.iwm.disks[0].as_ref().unwrap().to_image(),
            u => r.m.sys.iwm.drives35[u as usize - 1].disk.as_mut().unwrap().to_image(),
        }
    }

    /// The verifier's #3.2, on unit `unit`: its nibble tracks against a
    /// fresh build of `orig`. Every address field is byte-identical at
    /// the same offset (through the 5.25"'s DE AA, the 3.5"'s DE AA); a
    /// byte differs only between an address field's end and the next
    /// one's start (the gap and the data field a write rewrote); and each
    /// address field is followed there by exactly one data mark (a write
    /// begun late leaves the old one in front of its own), whose data
    /// field decodes (on the 3.5", naming its sector).
    fn format_intact(r: &mut crate::threadsnake::Repl, unit: u8, orig: &[u8]) {
        let (now, fresh, span): (Vec<Vec<u8>>, Vec<Vec<u8>>, usize) = match unit {
            0 => (r.m.sys.iwm.disks[0].as_ref().unwrap().tracks.clone(),
                  crate::iwm::Disk525::from_image(orig, crate::iwm::Order::ProDos).unwrap().tracks, 13),
            u => (r.m.sys.iwm.drives35[u as usize - 1].disk.as_ref().unwrap().tracks.clone(),
                  crate::drive35::Disk35::from_image(orig).unwrap().tracks, 10),
        };
        let inv = |n: u8| crate::iwm::GCR62.iter().position(|&g| g == n).map(|p| p as u8);
        for (t, (tr, fr)) in now.iter().zip(&fresh).enumerate() {
            assert_eq!(tr.len(), fr.len(), "track {t}: its length");
            let len = fr.len();
            let marks: Vec<usize> = (0..len).filter(|&i| fr[i] == 0xD5 && fr[(i + 1) % len] == 0xAA && fr[(i + 2) % len] == 0x96).collect();
            for (k, &a) in marks.iter().enumerate() {
                let next = marks[(k + 1) % marks.len()];
                for j in 0..span {
                    assert_eq!(tr[(a + j) % len], fr[(a + j) % len], "track {t}: the address field at {a}, byte {j}");
                }
                // The region after it, to the next address field (cyclic).
                let reg: Vec<u8> = (a + span..if next > a { next } else { next + len }).map(|i| tr[i % len]).collect();
                let marks_here: Vec<usize> = (0..reg.len().saturating_sub(3)).filter(|&i| reg[i..i + 3] == [0xD5, 0xAA, 0xAD]).collect();
                assert_eq!(marks_here.len(), 1, "track {t}: one data mark after the address field at {a} (an old one left before a new is unreadable)");
                let at = marks_here[0];
                if unit == 0 {
                    assert!(reg.len() >= at + 3 + 343 && crate::iwm::decode_62(&reg[at + 3..at + 3 + 343]).is_some(),
                        "track {t}: the data field after {a} doesn't decode");
                } else {
                    let sec = inv(fr[(a + 4) % len]).unwrap();
                    assert_eq!(inv(reg[at + 3]), Some(sec), "track {t}: the data field after {a} names its sector");
                    assert!(reg.len() >= at + 4 + 703 && crate::drive35::decode_sector(&reg[at + 4..at + 4 + 703]).is_some(),
                        "track {t}: the data field after {a} doesn't decode");
                }
            }
        }
    }

    /// Unit `unit`'s write sessions, from the IWM's write log: each
    /// store's tick, split where the gap is past a nibble's 10 times.
    fn sessions(r: &crate::threadsnake::Repl) -> Vec<Vec<u64>> {
        let mut out: Vec<Vec<u64>> = Vec::new();
        for &t in r.m.sys.iwm.write_log.as_deref().unwrap() {
            match out.last_mut() {
                Some(s) if t - s.last().unwrap() < 10 * 448 => s.push(t),
                _ => out.push(vec![t]),
            }
        }
        out
    }

    /// Three disks: a 140K in slot 6 drive 1, an 800K in each 3.5" drive.
    fn three_disks() -> (crate::threadsnake::Repl, [Vec<u8>; 3]) {
        use crate::prodos::{build, Node, BLOCKS_140K};
        let five = build(&[Node::File("a.txt".into(), b"a\n".to_vec())], "FIVE", BLOCKS_140K).unwrap();
        let one = img800();
        let mut two = img800();
        two.iter_mut().step_by(512).for_each(|b| *b ^= 0x5A);
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        r.insert_disk_at(0, &five).unwrap();
        r.insert_disk_at(0, &one).unwrap();
        r.insert_disk_at(1, &two).unwrap();
        r.m.sys.iwm.disk_log = Some(Vec::new());
        r.m.sys.iwm.write_log = Some(Vec::new());
        (r, [five, one, two])
    }

    #[test]
    fn pd_wblk_writes_a_block_and_reads_it_back_on_each_drive() {
        // U6's RED pin: on each drive, blocks at its edges and a zone's
        // (3.5") or a track's (5.25") boundary, each written, then the
        // image holds exactly that change and the tracks keep their format.
        let (mut r, origs) = three_disks();
        let mut want = origs.clone();
        sn(&mut r, "pd_begin_l", 0);
        let cases: [(u8, u16); 10] = [(0, 0), (0, 7), (0, 8), (0, 279), (1, 0), (1, 23), (1, 384), (1, 1599), (2, 800), (2, 1)];
        for (k, &(unit, block)) in cases.iter().enumerate() {
            let data = pattern(k as u8);
            put_buf(&mut r, &data);
            assert_eq!(pd_wblk(&mut r, unit, block), (0, false), "unit {unit} block {block}");
            assert_eq!(get_buf(&mut r), data, "PD_BUF holds the block written");
            let b = block as usize * 512;
            want[unit as usize][b..b + 512].copy_from_slice(&data);
            let now = image_of(&mut r, unit);
            let changed: Vec<usize> = (0..now.len() / 512).filter(|&i| now[i * 512..i * 512 + 512] != origs[unit as usize][i * 512..i * 512 + 512]).collect();
            assert!(now == want[unit as usize], "unit {unit}: the image is the writes so far; blocks differing from the original: {changed:?}");
        }
        sn(&mut r, "pd_done_l", 0);
        for unit in 0..3 {
            let orig = origs[unit as usize].clone();
            format_intact(&mut r, unit, &orig);
        }
        let w = &r.m.sys.iwm;
        assert_eq!((w.write_early, w.write_underruns), (0, 0), "every 3.5\" store paced by the handshake");
        assert!(!w.motor_on() && !w.drives35[0].motor_on() && !w.drives35[1].motor_on() && !w.sel35, "every motor off");
        // The 5.25"'s cadence (sync mode: no handshake): each sector is one
        // session of 6 syncs at 40 cycles, then D5 AA AD, 343 nibbles,
        // DE AA EB and a last FF at 32 (14 ticks a cycle; a long cycle is 16).
        let five: Vec<Vec<u64>> = sessions(&r).into_iter().filter(|s| s.len() == 356).collect();
        assert_eq!(five.len(), 8, "four 5.25\" blocks, two sectors each");
        for s in &five {
            for (i, d) in s.windows(2).map(|p| p[1] - p[0]).enumerate() {
                let want = if i < 6 { 40 * 14 } else { 32 * 14 };
                assert!(d.abs_diff(want) <= 4, "store {i}: {d} ticks after the one before, not {want}");
            }
        }
        all_enabled(&r);
    }

    #[test]
    fn pd_wblk_keeps_the_block_cache_coherent() {
        // T7a's carry: a block written, then read in the same session,
        // is what was written, on both kinds of drive; one that was cached
        // before the write too. A refused write leaves no stale claim.
        let (mut r, origs) = three_disks();
        sn(&mut r, "pd_begin_l", 0);
        for unit in [0u8, 1] {
            let o = &origs[unit as usize];
            let old = |b: usize| [o[b * 512], o[b * 512 + 1]];
            assert_eq!(pd_blk(&mut r, unit, 5), (0, false, old(5)), "block 5, cached");
            let data = pattern(0x40 + unit);
            put_buf(&mut r, &data);
            assert_eq!(pd_wblk(&mut r, unit, 5), (0, false));
            assert_eq!(pd_blk(&mut r, unit, 5), (0, false, [data[0], data[1]]), "read straight after");
            assert_eq!(pd_blk(&mut r, unit, 6), (0, false, old(6)));
            assert_eq!(pd_blk(&mut r, unit, 5), (0, false, [data[0], data[1]]), "read again from the disk");
            assert_eq!(get_buf(&mut r), data);
            // Protected: refused, and PD_BUF (now the refused data) is no
            // longer claimed to be block 6.
            match unit {
                0 => r.m.sys.iwm.disks[0].as_mut().unwrap().write_protect = true,
                _ => r.m.sys.iwm.drives35[0].disk.as_mut().unwrap().write_protect = true,
            }
            assert_eq!(pd_blk(&mut r, unit, 6), (0, false, old(6)));
            put_buf(&mut r, &pattern(0x77));
            assert_eq!(pd_wblk(&mut r, unit, 6), (0x2B, true), "write-protected");
            assert_eq!(pd_blk(&mut r, unit, 6), (0, false, old(6)), "read from the disk, not the refused buffer");
        }
        sn(&mut r, "pd_done_l", 0);
        assert_eq!((r.m.sys.iwm.write_early, r.m.sys.iwm.write_underruns), (0, 0));
        let orig = origs[0].clone();
        format_intact(&mut r, 0, &orig);
        let orig = origs[1].clone();
        format_intact(&mut r, 1, &orig);
    }

    #[test]
    fn pd_wblk_refuses_before_the_first_write() {
        // #1: write-protect is checked before the first store; a block
        // past the disk and an empty drive write nothing either.
        let (mut r, _) = three_disks();
        r.m.sys.iwm.disks[0].as_mut().unwrap().write_protect = true;
        r.m.sys.iwm.drives35[0].disk.as_mut().unwrap().write_protect = true;
        r.m.sys.iwm.drives35[1].disk.as_mut().unwrap().write_protect = true;
        sn(&mut r, "pd_begin_l", 0);
        put_buf(&mut r, &pattern(1));
        for (unit, block) in [(0u8, 3u16), (1, 3), (2, 1599)] {
            assert_eq!(pd_wblk(&mut r, unit, block), (0x2B, true), "unit {unit}: write-protected");
        }
        assert_eq!(pd_wblk(&mut r, 0, 280), (0x2D, true), "past a 140K disk");
        assert_eq!(pd_wblk(&mut r, 1, 1600), (0x2D, true), "past an 800K disk");
        sn(&mut r, "pd_done_l", 0);
        let w = &r.m.sys.iwm;
        assert_eq!((w.nibbles_written, w.write_sessions), (0, 0), "no store tried, no write session begun");
        assert!(!w.motor_on() && !w.drives35[0].motor_on() && !w.drives35[1].motor_on() && !w.sel35);
        assert_eq!(r.disks_unchanged(), Ok(()));
        // The 3.5" at 1 MHz ($C036 bit 7 clear): its writes need 2.8 MHz
        // (a nibble is 16 us; the write begins 4 nibbles after its address
        // field, and the old data mark is 6 in), so refused, nothing written.
        let (mut r, _) = three_disks();
        let speed = crate::cpu::Bus::read(&mut r.m.sys, 0x00_C036);
        crate::cpu::Bus::write(&mut r.m.sys, 0x00_C036, speed & 0x7F);
        sn(&mut r, "pd_begin_l", 0);
        put_buf(&mut r, &pattern(2));
        assert_eq!(pd_wblk(&mut r, 1, 3), (0x27, true), "slow: refused");
        sn(&mut r, "pd_done_l", 0);
        assert_eq!(r.m.sys.iwm.nibbles_written, 0);
        assert_eq!(r.disks_unchanged(), Ok(()));
        // An empty drive: no disk, nothing written.
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        r.insert_disk_at(0, &img800()).unwrap();
        sn(&mut r, "pd_begin_l", 0);
        assert_eq!(pd_wblk(&mut r, 2, 3), (0x28, true), "3.5\" drive 2: no disk");
        sn(&mut r, "pd_done_l", 0);
        assert_eq!(r.m.sys.iwm.nibbles_written, 0);
        assert_eq!(r.disks_unchanged(), Ok(()));
    }

    #[test]
    fn pd_wblk_reads_back_from_the_drive() {
        // #2.8: the compare reads the disk, not PD_BUF against itself. A
        // drive whose write head is dead (stores that never reach the
        // track) gives $27, with PD_BUF the block meant and no cache claim.
        for unit in [0u8, 1] {
            let (mut r, origs) = three_disks();
            r.m.sys.iwm.dead_write_head = true;
            sn(&mut r, "pd_begin_l", 0);
            let data = pattern(9);
            put_buf(&mut r, &data);
            assert_eq!(pd_wblk(&mut r, unit, 9), (0x27, true), "unit {unit}: the read-back differs");
            assert_eq!(get_buf(&mut r), data, "PD_BUF: the block meant");
            let o = &origs[unit as usize];
            assert_eq!(pd_blk(&mut r, unit, 9), (0, false, [o[9 * 512], o[9 * 512 + 1]]), "read again, not claimed");
            sn(&mut r, "pd_done_l", 0);
            assert!(r.m.sys.iwm.nibbles_written > 0);
        }
    }

    // ---- T7b U7a: the volume bitmap (pw_alloc, pw_free) -------------------

    /// pw_alloc(n) on unit `unit`: (A, carry, the blocks it gave).
    fn pw_alloc(r: &mut crate::threadsnake::Repl, unit: u8, n: u16) -> (u16, bool, Vec<usize>) {
        crate::cpu::Bus::write(&mut r.m.sys, sym("pd_unit"), unit);
        crate::cpu::Bus::write(&mut r.m.sys, sym("pd_unit") + 1, 0);
        let (a, c) = sn(r, "pw_alloc_l", n);
        let at = sym("pw_new");
        let got = (0..n as u32).map(|i| {
            crate::cpu::Bus::read(&mut r.m.sys, at + 2 * i) as usize | (crate::cpu::Bus::read(&mut r.m.sys, at + 2 * i + 1) as usize) << 8
        }).collect();
        (a, c, if c { vec![] } else { got })
    }

    /// pw_free of `blocks` (put in pw_new) on unit `unit`: (A, carry).
    fn pw_free(r: &mut crate::threadsnake::Repl, unit: u8, blocks: &[usize]) -> (u16, bool) {
        crate::cpu::Bus::write(&mut r.m.sys, sym("pd_unit"), unit);
        crate::cpu::Bus::write(&mut r.m.sys, sym("pd_unit") + 1, 0);
        for (i, &b) in blocks.iter().enumerate() {
            crate::cpu::Bus::write(&mut r.m.sys, sym("pw_new") + 2 * i as u32, b as u8);
            crate::cpu::Bus::write(&mut r.m.sys, sym("pw_new") + 2 * i as u32 + 1, (b >> 8) as u8);
        }
        sn(r, "pw_free_l", blocks.len() as u16)
    }

    /// The first `n` free blocks in `img`'s bitmap, as ProDOS counts them.
    fn first_free(img: &[u8], n: usize) -> Vec<usize> {
        let total = img.len() / 512;
        (0..total).filter(|&k| img[6 * 512 + k / 8] & (0x80 >> (k % 8)) != 0).take(n).collect()
    }

    fn two_volumes() -> (crate::threadsnake::Repl, [Vec<u8>; 2]) {
        use crate::prodos::{build, Node, BLOCKS_140K, BLOCKS_800K};
        let five = build(&[Node::File("a.py".into(), b"a = 1\n".to_vec())], "FIVE", BLOCKS_140K).unwrap();
        let three = build(&[Node::File("b.py".into(), vec![b'b'; 3000])], "THREE", BLOCKS_800K).unwrap();
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        r.insert_disk_at(0, &five).unwrap();
        r.insert_disk_at(0, &three).unwrap();
        (r, [five, three])
    }

    #[test]
    fn pw_alloc_marks_blocks_used_first_and_pw_free_gives_them_back() {
        // R1: a block is marked used before anything points at it; check()
        // then calls it a leak, never an error. Freed again, the image is
        // as it was.
        let (mut r, origs) = two_volumes();
        sn(&mut r, "pd_begin_l", 0);
        for unit in [0u8, 1] {
            let o = &origs[unit as usize];
            let want = first_free(o, 5);
            let (a, c, got) = pw_alloc(&mut r, unit, 5);
            assert_eq!((a, c), (0, false), "unit {unit}");
            assert_eq!(got, want, "first fit");
            let img = image_of(&mut r, unit);
            let rep = crate::prodos::check(&img);
            assert!(rep.ok(), "{rep:?}");
            assert_eq!(rep.leaks, want, "allocated, reached by nothing: leaks");
            let changed: Vec<usize> = (0..img.len() / 512).filter(|&k| img[k * 512..k * 512 + 512] != o[k * 512..k * 512 + 512]).collect();
            assert_eq!(changed, vec![6], "the bitmap alone written");
            assert_eq!(pw_free(&mut r, unit, &got), (0, false));
            assert!(image_of(&mut r, unit) == *o, "unit {unit}: freed, the image as it was");
        }
        sn(&mut r, "pd_done_l", 0);
    }

    #[test]
    fn pw_alloc_refuses_what_it_cant_give_and_writes_nothing() {
        let (mut r, origs) = two_volumes();
        sn(&mut r, "pd_begin_l", 0);
        // More than are free: $48, nothing written.
        let free = first_free(&origs[0], 1000).len() as u16;
        assert!(free < 280);
        // (one call takes at most PW_NMAX; fill the disk first)
        let mut left = free;
        let nmax = sym("PW_NMAX") as u16;
        while left > 0 {
            let n = left.min(nmax);
            assert_eq!(pw_alloc(&mut r, 0, n).0, 0);
            left -= n;
        }
        let full = image_of(&mut r, 0);
        assert_eq!(pw_alloc(&mut r, 0, 1).0, 0x48, "the disk full");
        assert!(image_of(&mut r, 0) == full, "nothing written");
        assert_eq!(pw_alloc(&mut r, 0, nmax + 1).0, 0x53, "past what one call takes: a bad parameter");
        assert_eq!(pw_alloc(&mut r, 0, 0).0, 0x53);
        sn(&mut r, "pd_done_l", 0);
        // A bitmap that can't be (the volume directory's block 3 free, or a
        // free bit past the volume's end): $5A, nothing written.
        let mut bad = origs[1].clone();
        bad[6 * 512] |= 0x10; // block 3
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        r.insert_disk_at(0, &bad).unwrap();
        sn(&mut r, "pd_begin_l", 0);
        assert_eq!(pw_alloc(&mut r, 1, 1).0, 0x5A);
        assert_eq!(pw_free(&mut r, 1, &[3]).0, 0x5A, "freeing the volume's own block: refused");
        assert_eq!(pw_free(&mut r, 1, &[1600]).0, 0x5A, "past the volume");
        sn(&mut r, "pd_done_l", 0);
        assert_eq!(r.disks_unchanged(), Ok(()));
        // A header that isn't the drive's size: refused.
        let mut small = origs[1].clone();
        small[2 * 512 + 4 + 0x25] = 0x18; // 280 ($0118), a 5.25"'s, in an 800K
        small[2 * 512 + 4 + 0x26] = 0x01;
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        r.insert_disk_at(0, &small).unwrap();
        sn(&mut r, "pd_begin_l", 0);
        assert_eq!(pw_alloc(&mut r, 1, 1).0, 0x5A);
        sn(&mut r, "pd_done_l", 0);
        assert_eq!(r.disks_unchanged(), Ok(()));
        // Write-protected: $2B, nothing written.
        let (mut r, _) = two_volumes();
        r.m.sys.iwm.disks[0].as_mut().unwrap().write_protect = true;
        sn(&mut r, "pd_begin_l", 0);
        assert_eq!(pw_alloc(&mut r, 0, 1).0, 0x2B);
        sn(&mut r, "pd_done_l", 0);
        assert_eq!(r.m.sys.iwm.nibbles_written, 0);
    }

    // ---- T7b U7b: create, write, grow, close (pw_create, pw_write, pw_close)

    fn poke16(r: &mut crate::threadsnake::Repl, at: u32, v: u16) {
        crate::cpu::Bus::write(&mut r.m.sys, at, v as u8);
        crate::cpu::Bus::write(&mut r.m.sys, at + 1, (v >> 8) as u8);
    }

    /// pw_create of ProDOS name `name` (type `ty`) in the folder whose key
    /// block is `dir`, on unit `unit`: (A, carry).
    fn pw_create(r: &mut crate::threadsnake::Repl, unit: u8, dir: u16, name: &str, ty: u8) -> (u16, bool) {
        poke16(r, sym("pd_unit"), unit as u16);
        poke16(r, sym("pd_dkey"), dir);
        poke16(r, sym("pd_pn"), name.len() as u16);
        for (i, b) in name.bytes().enumerate() {
            crate::cpu::Bus::write(&mut r.m.sys, sym("pd_pnm") + i as u32, b);
        }
        poke16(r, sym("pw_ctyp"), ty as u16);
        sn(r, "pw_create_l", 0)
    }

    /// pw_write of `data`, PW_CHUNK bytes a call through the program buffer.
    fn pw_write(r: &mut crate::threadsnake::Repl, data: &[u8]) -> (u16, bool) {
        for chunk in data.chunks(4096) {
            for (i, &b) in chunk.iter().enumerate() {
                crate::cpu::Bus::write(&mut r.m.sys, 0x02_0000 + i as u32, b);
            }
            poke16(r, sym("pw_src"), 0x0000);
            poke16(r, sym("pw_src") + 2, 0x0002);
            // (a call that writes a block checks the disk's identity
            // first: three reads more)
            let c = r.call(sym("pw_write_l"), chunk.len() as u16, 100_000_000).unwrap();
            let (a, c) = (c.a, c.p & 1 != 0);
            if c { return (a, c); }
        }
        (0, false)
    }

    fn pw_close(r: &mut crate::threadsnake::Repl) -> (u16, bool) {
        // (a replace's close frees the old file, 16 blocks a bitmap write:
        // a 140 KB tree's is about 18 of them)
        wsession(r, "pw_close_l");
        let c = r.call(sym("pw_close_l"), 0, 200_000_000).unwrap();
        (c.a, c.p & 1 != 0)
    }

    /// The entry named `name` in the root of `img`.
    fn root_entry(img: &[u8], name: &str) -> Option<crate::prodos::Entry> {
        crate::prodos::Volume::new(img).entries(2).into_iter().find(|e| e.name == name)
    }

    /// The raw 39 bytes of `name`'s root entry.
    fn root_raw(img: &[u8], name: &str) -> Vec<u8> {
        for blk in [2usize, 3, 4, 5] {
            for slot in 0..13 {
                let o = blk * 512 + 4 + slot * 39;
                if img[o] >> 4 != 0 && img[o] >> 4 < 0xE && &img[o + 1..o + 1 + (img[o] & 15) as usize] == name.as_bytes() {
                    return img[o..o + 39].to_vec();
                }
            }
        }
        panic!("{name}: no root entry");
    }

    const T0: i64 = 1_792_154_096; // 2026-10-16 12:34:56 UTC

    fn dated(r: &mut crate::threadsnake::Repl) {
        r.m.sys.rtc.set_unix_time(T0);
    }

    #[test]
    fn pw_creates_files_of_every_size_the_checker_and_reader_accept() {
        // U7's RED pin: seedling, sapling and tree, each written, closed,
        // and read back by the host's reader; check() finds no error and
        // no leak (the pool given back); dated from the clock; file_count
        // one more.
        let sizes: &[(usize, u8)] = &[(0, 1), (1, 1), (511, 1), (512, 1), (513, 2), (3000, 2), (131_072, 2), (131_073, 3), (140_000, 3)];
        for unit in [0u8, 1] {
            let (mut r, origs) = two_volumes();
            dated(&mut r);
            sn(&mut r, "pd_begin_l", 0);
            for (k, &(n, st)) in sizes.iter().enumerate() {
                if unit == 0 && n > 100_000 { continue; }
                let name = format!("F{k}.DAT");
                let data: Vec<u8> = (0..n).map(|i| (i * 13 + k) as u8).collect();
                r.m.sys.rtc.set_unix_time(T0 - 56); // 12:34:00, so the create's minute is 34
                assert_eq!(pw_create(&mut r, unit, 2, &name, 0x06), (0, false), "unit {unit} {name}");
                assert_eq!(pw_write(&mut r, &data), (0, false), "unit {unit} {name}: write");
                assert_eq!(pw_close(&mut r), (0, false), "unit {unit} {name}: close");
                let img = image_of(&mut r, unit);
                let rep = crate::prodos::check(&img);
                assert!(rep.ok() && rep.leaks.is_empty(), "unit {unit} {name}: {rep:?}");
                let e = root_entry(&img, &name).unwrap();
                assert_eq!((e.storage, e.file_type, e.eof), (st, 0x06, n), "unit {unit} {name}");
                assert!(crate::prodos::Volume::new(&img).read(&e) == data, "unit {unit} {name}: read back");
                let raw = root_raw(&img, &name);
                assert_eq!(&raw[0x18..0x1C], &crate::prodos::prodos_stamp(T0)[..], "created");
                // Modified at the commit, the clock's minute then (a big
                // file's write takes emulated time: 140K is about a minute).
                let now = r.m.sys.rtc.seconds() as i64 - 2_082_844_800;
                let m = &raw[0x21..0x25];
                assert!(m == crate::prodos::prodos_stamp(now) || m == crate::prodos::prodos_stamp(now - 60), "modified: {m:?} at {now}");
                assert_eq!(raw[0x1E], 0xE3, "access: destroy, rename, backup, write, read");
                assert_eq!((raw[0x1C], raw[0x1D]), (0, 0), "version and min_version 0 (#2.7)");
                assert_eq!(&raw[0x25..0x27], &[2, 0], "its header pointer: the root's key block");
            }
            sn(&mut r, "pd_done_l", 0);
            let img = image_of(&mut r, unit);
            let v = crate::prodos::Volume::new(&img);
            let count = img[2 * 512 + 4 + 0x21] as usize;
            assert_eq!(count, v.entries(2).len(), "file_count exact after the last write");
            let o = crate::prodos::Volume::new(&origs[unit as usize]);
            for e in o.entries(2) {
                assert!(v.read(&v.entries(2).into_iter().find(|x| x.name == e.name).unwrap()) == o.read(&e), "{} untouched", e.name);
            }
            assert_eq!((r.m.sys.iwm.write_early, r.m.sys.iwm.write_underruns), (0, 0));
        }
    }

    #[test]
    fn pw_power_cut_before_any_write_leaves_a_disk_prodos_reads() {
        // #1's crash consistency: a cut before each block write of a create
        // that grows (a sapling on the 5.25", a tree on the 3.5"). Each
        // image passes check() (leaks allowed, never a reached block marked
        // free), and the file that was there before reads back byte for
        // byte. Mutation-checked: with pw_alloc's bitmap write taken out,
        // cut 2 fails ("block 15 is reached by /T.DAT but marked free").
        for (unit, n) in [(0u8, 30_000usize), (1, 140_000)] {
            let (mut r, origs) = two_volumes();
            dated(&mut r);
            let data: Vec<u8> = (0..n).map(|i| (i * 7) as u8).collect();
            sn(&mut r, "pd_begin_l", 0);
            let mut snaps: Vec<Vec<u8>> = Vec::new();
            let bp = sym("pd_wblk");
            let mut take = |m: &mut crate::machine::Machine| snaps.push(match unit {
                0 => m.sys.iwm.disks[0].as_ref().unwrap().to_image(),
                _ => m.sys.iwm.drives35[0].disk.as_mut().unwrap().to_image(),
            });
            poke16(&mut r, sym("pd_unit"), unit as u16);
            poke16(&mut r, sym("pd_dkey"), 2);
            poke16(&mut r, sym("pd_pn"), 5);
            for (i, b) in b"T.DAT".iter().enumerate() {
                crate::cpu::Bus::write(&mut r.m.sys, sym("pd_pnm") + i as u32, *b);
            }
            poke16(&mut r, sym("pw_ctyp"), 6);
            wsession(&mut r, "pw_create_l");
            let c = r.call_hook(sym("pw_create_l"), 0, 50_000_000, bp, &mut take).unwrap();
            assert_eq!(c.p & 1, 0, "created");
            for chunk in data.chunks(4096) {
                for (i, &b) in chunk.iter().enumerate() {
                    crate::cpu::Bus::write(&mut r.m.sys, 0x02_0000 + i as u32, b);
                }
                poke16(&mut r, sym("pw_src"), 0);
                poke16(&mut r, sym("pw_src") + 2, 2);
                let c = r.call_hook(sym("pw_write_l"), chunk.len() as u16, 50_000_000, bp, &mut take).unwrap();
                assert_eq!(c.p & 1, 0);
            }
            let c = r.call_hook(sym("pw_close_l"), 0, 50_000_000, bp, &mut take).unwrap();
            assert_eq!(c.p & 1, 0, "closed");
            sn(&mut r, "pd_done_l", 0);
            snaps.push(image_of(&mut r, unit));
            assert!(snaps.len() > n / 512, "unit {unit}: every block written is a cut: {}", snaps.len());
            let o = crate::prodos::Volume::new(&origs[unit as usize]);
            let old = o.entries(2).into_iter().find(|e| e.name != "PYNAMES").unwrap();
            for (k, img) in snaps.iter().enumerate() {
                let rep = crate::prodos::check(img);
                assert!(rep.ok(), "unit {unit} cut {k}: {:?}", rep.errors);
                let v = crate::prodos::Volume::new(img);
                let e = v.entries(2).into_iter().find(|e| e.name == old.name).unwrap();
                assert!(v.read(&e) == o.read(&old), "unit {unit} cut {k}: {} untouched", old.name);
                if let Some(e) = root_entry(img, "T.DAT") {
                    // (U8c, #55: the entry is written at the commit: a new
                    // file appears whole or not at all)
                    assert!(v.read(&e) == data, "unit {unit} cut {k}: T.DAT there, but not whole");
                }
            }
            let last = snaps.last().unwrap();
            assert!(crate::prodos::check(last).leaks.is_empty(), "unit {unit}: the end: no leak");
            let v = crate::prodos::Volume::new(last);
            assert!(v.read(&root_entry(last, "T.DAT").unwrap()) == data);
        }
    }

    /// #107: a writer routine outside a writer's session (pd_wchk 0, as
    /// pd_begin leaves it) fails closed: $27, nothing read tolerantly,
    /// nothing written.
    #[test]
    fn a_writer_entry_without_the_writer_flag_fails_closed() {
        let (mut r, _) = two_volumes();
        sn(&mut r, "pd_begin_l", 0);
        poke16(&mut r, sym("pd_unit"), 0);
        poke16(&mut r, sym("pd_dkey"), 2);
        poke16(&mut r, sym("pd_pn"), 4);
        for (i, b) in b"N.PY".iter().enumerate() {
            crate::cpu::Bus::write(&mut r.m.sys, sym("pd_pnm") + i as u32, *b);
        }
        poke16(&mut r, sym("pw_ctyp"), 4);
        for name in ["pw_create_l", "pw_open_l"] {
            poke16(&mut r, sym("pd_wchk"), 0);
            let c = r.call(sym(name), 1, 20_000_000).unwrap();
            assert_eq!((c.a, c.p & 1), (0x27, 1), "{name}");
        }
        sn(&mut r, "pd_done_l", 0);
        assert_eq!(r.m.sys.iwm.nibbles_written, 0);
        assert_eq!(r.disks_unchanged(), Ok(()));
    }

    #[test]
    fn pw_create_refuses_and_writes_nothing() {
        let (mut r, origs) = two_volumes();
        sn(&mut r, "pd_begin_l", 0);
        // A name already there (ProDOS compares without regard to case).
        assert_eq!(pw_create(&mut r, 0, 2, "A.PY", 4), (0x47, true));
        assert_eq!(pw_create(&mut r, 0, 2, "a.py", 4), (0x47, true));
        // Not a ProDOS name.
        assert_eq!(pw_create(&mut r, 0, 2, "1X", 4).0, 0x40);
        // Not a folder's key block.
        assert_eq!(pw_create(&mut r, 0, 7, "N.PY", 4).0, 0x4B);
        sn(&mut r, "pd_done_l", 0);
        assert_eq!(r.disks_unchanged(), Ok(()));
        // One file open for writing at a time (#18): a second is $50.
        sn(&mut r, "pd_begin_l", 0);
        assert_eq!(pw_create(&mut r, 0, 2, "N.PY", 4), (0, false));
        assert_eq!(pw_create(&mut r, 0, 2, "M.PY", 4), (0x50, true));
        assert_eq!(pw_close(&mut r), (0, false));
        assert_eq!(pw_close(&mut r), (0x43, true), "closed already");
        sn(&mut r, "pd_done_l", 0);
        // A full root (51 entries): $49, nothing written.
        use crate::prodos::{build, Node, BLOCKS_140K};
        let full: Vec<Node> = (0..50).map(|i| Node::File(format!("f{i}.py"), vec![b'x'])).collect();
        let img = build(&full, "FULL", BLOCKS_140K).unwrap();
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        r.insert_disk_at(0, &img).unwrap();
        sn(&mut r, "pd_begin_l", 0);
        assert_eq!(pw_create(&mut r, 0, 2, "N.PY", 4), (0x49, true));
        sn(&mut r, "pd_done_l", 0);
        assert_eq!(r.disks_unchanged(), Ok(()));
        // The disk full mid-write: $48; the handle can only be closed,
        // which commits nothing new; the disk checks clean (leaks allowed).
        let (mut r, _) = two_volumes();
        sn(&mut r, "pd_begin_l", 0);
        let free = first_free(&origs[0], 1000).len();
        assert_eq!(pw_create(&mut r, 0, 2, "BIG.DAT", 6), (0, false));
        let big = vec![0x5Au8; (free + 4) * 512];
        assert_eq!(pw_write(&mut r, &big).0, 0x48, "the disk full");
        assert_eq!(pw_write(&mut r, b"more").0, 0x48, "poisoned: every call says what went wrong");
        assert_eq!(pw_close(&mut r).0, 0x48, "close says what went wrong, and commits nothing");
        sn(&mut r, "pd_done_l", 0);
        let img = image_of(&mut r, 0);
        let rep = crate::prodos::check(&img);
        assert!(rep.ok(), "{rep:?}");
        assert!(root_entry(&img, "BIG.DAT").is_none(), "never committed: no entry (U8c, #55)");
    }

    // ---- T7b U7c: 'w' over a file, 'a', flush; copy-on-write; identity ---

    /// pw_open of an existing ProDOS name, `mode` 1 ('w': replace by swap)
    /// or 2 ('a'): (A, carry).
    fn pw_open(r: &mut crate::threadsnake::Repl, unit: u8, dir: u16, name: &str, mode: u16) -> (u16, bool) {
        poke16(r, sym("pd_unit"), unit as u16);
        poke16(r, sym("pd_dkey"), dir);
        poke16(r, sym("pd_pn"), name.len() as u16);
        for (i, b) in name.bytes().enumerate() {
            crate::cpu::Bus::write(&mut r.m.sys, sym("pd_pnm") + i as u32, b);
        }
        sn(r, "pw_open_l", mode)
    }

    fn pw_flush(r: &mut crate::threadsnake::Repl) -> (u16, bool) {
        sn(r, "pw_flush_l", 0)
    }

    /// A disk of files of the sizes given (named S<k>.DAT, type $06, aux
    /// $1234 set by hand), dated; 800K when any is past 100K.
    fn sized(sizes: &[usize]) -> Vec<u8> {
        sized_on(sizes, sizes.iter().any(|&n| n > 100_000))
    }

    fn sized_on(sizes: &[usize], big: bool) -> Vec<u8> {
        use crate::prodos::{build_at, prodos_stamp, Node, BLOCKS_140K, BLOCKS_800K};
        let nodes: Vec<Node> = sizes.iter().enumerate().map(|(k, &n)| Node::File(format!("s{k}.dat"), (0..n).map(|i| (i * 3 + k) as u8).collect())).collect();
        let blocks = if big { BLOCKS_800K } else { BLOCKS_140K };
        let mut img = build_at(&nodes, "OLD", blocks, prodos_stamp(T0 - 86_400)).unwrap();
        for blk in [2usize, 3, 4, 5] {
            for slot in 0..13 {
                let o = blk * 512 + 4 + slot * 39;
                if img[o] >> 4 != 0 && img[o] >> 4 < 0xE {
                    img[o + 0x1F] = 0x34;
                    img[o + 0x20] = 0x12;
                }
            }
        }
        img
    }

    fn old_data(k: usize, n: usize) -> Vec<u8> {
        (0..n).map(|i| (i * 3 + k) as u8).collect()
    }

    fn unit_of(img: &[u8]) -> u8 {
        if img.len() == 819_200 { 1 } else { 0 }
    }

    #[test]
    fn pw_appends_to_every_storage_type() {
        // 'a': seedling, at a block's end, sapling, sapling to tree, tree.
        // The old bytes kept, the new after; check() clean with no leak
        // (copy-on-write's replaced blocks freed); type, aux and created
        // kept; the backup bit set; modified from the clock.
        let cases: &[(usize, usize)] = &[(300, 1000), (512, 100), (0, 700), (3000, 5000), (130_000, 3000), (140_000, 3000)];
        for &(n, add) in cases {
            let img = sized(&[n]);
            let unit = unit_of(&img);
            let mut r = crate::threadsnake::Repl::boot().unwrap();
            r.insert_disk_at(0, &img).unwrap();
            dated(&mut r);
            sn(&mut r, "pd_begin_l", 0);
            let before = root_raw(&img, "S0.DAT");
            assert_eq!(pw_open(&mut r, unit, 2, "S0.DAT", 2), (0, false), "{n}+{add}");
            let more: Vec<u8> = (0..add).map(|i| (i * 11 + 5) as u8).collect();
            assert_eq!(pw_write(&mut r, &more), (0, false));
            assert_eq!(pw_close(&mut r), (0, false));
            sn(&mut r, "pd_done_l", 0);
            let now = image_of(&mut r, unit);
            let rep = crate::prodos::check(&now);
            assert!(rep.ok() && rep.leaks.is_empty(), "{n}+{add}: {rep:?}");
            let e = root_entry(&now, "S0.DAT").unwrap();
            let mut want = old_data(0, n);
            want.extend_from_slice(&more);
            assert!(crate::prodos::Volume::new(&now).read(&e) == want, "{n}+{add}: the old bytes, then the new");
            let raw = root_raw(&now, "S0.DAT");
            assert_eq!((raw[0x10], raw[0x1F], raw[0x20]), (before[0x10], 0x34, 0x12), "type and aux kept");
            assert_eq!(&raw[0x18..0x1C], &before[0x18..0x1C], "created kept");
            assert_eq!(raw[0x1E], before[0x1E] | 0x20, "the backup bit set");
            assert!(raw[0x21..0x25] != before[0x21..0x25], "modified now");
            assert_eq!(crate::prodos::Volume::new(&now).free_blocks(), crate::prodos::Volume::new(&img).free_blocks() + e.blocks_used.min(0) + root_entry(&img, "S0.DAT").unwrap().blocks_used - e.blocks_used, "{n}+{add}: no block lost");
        }
    }

    #[test]
    fn pw_replaces_by_swap_and_frees_the_old_file() {
        // 'w' on an existing file (#10): new blocks, the entry rewritten in
        // one write, then the old blocks freed. Type, aux and created kept.
        for &(n, m) in &[(3000usize, 100usize), (100, 3000), (140_000, 600), (600, 140_000)] {
            let img = sized_on(&[n, 50], n.max(m) > 100_000);
            let unit = unit_of(&img);
            let mut r = crate::threadsnake::Repl::boot().unwrap();
            r.insert_disk_at(0, &img).unwrap();
            dated(&mut r);
            sn(&mut r, "pd_begin_l", 0);
            assert_eq!(pw_open(&mut r, unit, 2, "S0.DAT", 1), (0, false), "{n}->{m}");
            let new: Vec<u8> = (0..m).map(|i| (i * 5 + 1) as u8).collect();
            assert_eq!(pw_write(&mut r, &new), (0, false));
            assert_eq!(pw_close(&mut r), (0, false));
            sn(&mut r, "pd_done_l", 0);
            let now = image_of(&mut r, unit);
            let rep = crate::prodos::check(&now);
            assert!(rep.ok() && rep.leaks.is_empty(), "{n}->{m}: {rep:?}");
            let v = crate::prodos::Volume::new(&now);
            let e = root_entry(&now, "S0.DAT").unwrap();
            assert!(v.read(&e) == new, "{n}->{m}");
            let old = root_entry(&img, "S0.DAT").unwrap();
            assert_eq!(v.free_blocks(), crate::prodos::Volume::new(&img).free_blocks() + old.blocks_used - e.blocks_used, "{n}->{m}: the old file's blocks given back");
            let raw = root_raw(&now, "S0.DAT");
            assert_eq!((raw[0x10], raw[0x1F], raw[0x20]), (root_raw(&img, "S0.DAT")[0x10], 0x34, 0x12));
            assert_eq!(&raw[0x18..0x1C], &root_raw(&img, "S0.DAT")[0x18..0x1C], "created kept");
            assert!(v.read(&root_entry(&now, "S1.DAT").unwrap()) == old_data(1, 50), "the other file untouched");
        }
    }

    /// The file `name` in the root of each cut image is exactly `a` or `b`.
    fn cuts(unit: u8, r: &mut crate::threadsnake::Repl, ops: &mut dyn FnMut(&mut crate::threadsnake::Repl, &mut dyn FnMut(&mut crate::machine::Machine))) -> Vec<Vec<u8>> {
        let mut snaps: Vec<Vec<u8>> = Vec::new();
        {
            let mut take = |m: &mut crate::machine::Machine| snaps.push(match unit {
                0 => m.sys.iwm.disks[0].as_ref().unwrap().to_image(),
                _ => m.sys.iwm.drives35[0].disk.as_mut().unwrap().to_image(),
            });
            ops(r, &mut take);
        }
        snaps.push(image_of(r, unit));
        snaps
    }

    /// `call_hook` of a pw_ entry with the pd_wblk breakpoint.
    fn hooked(r: &mut crate::threadsnake::Repl, name: &str, a: u16, take: &mut dyn FnMut(&mut crate::machine::Machine)) -> bool {
        wsession(r, name);
        let c = r.call_hook(sym(name), a, 80_000_000, sym("pd_wblk"), take).unwrap();
        c.p & 1 == 0
    }

    fn hooked_write(r: &mut crate::threadsnake::Repl, data: &[u8], take: &mut dyn FnMut(&mut crate::machine::Machine)) {
        for chunk in data.chunks(4096) {
            for (i, &b) in chunk.iter().enumerate() {
                crate::cpu::Bus::write(&mut r.m.sys, 0x02_0000 + i as u32, b);
            }
            poke16(r, sym("pw_src"), 0);
            poke16(r, sym("pw_src") + 2, 2);
            assert!(hooked(r, "pw_write_l", chunk.len() as u16, take));
        }
    }

    #[test]
    fn pw_power_cut_in_an_append_or_a_replace_leaves_the_old_file_or_the_new() {
        // #21: an append to a seedling, a sapling and a tree, and a replace,
        // cut before every block write. At each cut check() is clean and
        // the file reads exactly as before or exactly as after: never a mix.
        let cases: &[(usize, usize, u16)] = &[(300, 900, 2), (3000, 4000, 2), (140_000, 2000, 2), (3000, 700, 1)];
        for &(n, add, mode) in cases {
            let img = sized(&[n]);
            let unit = unit_of(&img);
            let mut r = crate::threadsnake::Repl::boot().unwrap();
            r.insert_disk_at(0, &img).unwrap();
            dated(&mut r);
            sn(&mut r, "pd_begin_l", 0);
            let more: Vec<u8> = (0..add).map(|i| (i * 11 + 5) as u8).collect();
            let snaps = cuts(unit, &mut r, &mut |r, take| {
                poke16(r, sym("pd_unit"), unit as u16);
                poke16(r, sym("pd_dkey"), 2);
                poke16(r, sym("pd_pn"), 6);
                for (i, b) in b"S0.DAT".iter().enumerate() {
                    crate::cpu::Bus::write(&mut r.m.sys, sym("pd_pnm") + i as u32, *b);
                }
                assert!(hooked(r, "pw_open_l", mode, take));
                hooked_write(r, &more, take);
                assert!(hooked(r, "pw_close_l", 0, take));
            });
            let old = old_data(0, n);
            let new = if mode == 2 { [old.clone(), more.clone()].concat() } else { more.clone() };
            let mut saw = (false, false);
            for (k, cut) in snaps.iter().enumerate() {
                let rep = crate::prodos::check(cut);
                assert!(rep.ok(), "{n}+{add} mode {mode} cut {k}: {:?}", rep.errors);
                let got = crate::prodos::Volume::new(cut).read(&root_entry(cut, "S0.DAT").unwrap());
                assert!(got == old || got == new, "{n}+{add} mode {mode} cut {k}: neither the old file nor the new ({} bytes)", got.len());
                if got == old { saw.0 = true } else { saw.1 = true }
            }
            assert_eq!(saw, (true, true), "both states seen");
            assert!(crate::prodos::check(snaps.last().unwrap()).leaks.is_empty(), "{n}+{add} mode {mode}: no leak at the end");
        }
    }

    #[test]
    fn pw_flush_commits_and_the_handle_goes_on() {
        let img = sized(&[100]);
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        r.insert_disk_at(0, &img).unwrap();
        sn(&mut r, "pd_begin_l", 0);
        assert_eq!(pw_create(&mut r, 0, 2, "F.TXT", 4), (0, false));
        let mut all = Vec::new();
        for k in 0..4usize {
            let part: Vec<u8> = (0..(k * 300 + 200)).map(|i| (i + k) as u8).collect();
            all.extend_from_slice(&part);
            assert_eq!(pw_write(&mut r, &part), (0, false));
            assert_eq!(pw_flush(&mut r), (0, false));
            let now = image_of(&mut r, 0);
            let rep = crate::prodos::check(&now);
            assert!(rep.ok(), "flush {k}: {rep:?}");
            assert!(crate::prodos::Volume::new(&now).read(&root_entry(&now, "F.TXT").unwrap()) == all, "flush {k}: all so far");
        }
        let n0 = r.m.sys.iwm.write_sessions;
        assert_eq!(pw_flush(&mut r), (0, false));
        assert_eq!(r.m.sys.iwm.write_sessions, n0, "nothing new: a flush writes nothing");
        assert_eq!(pw_close(&mut r), (0, false));
        sn(&mut r, "pd_done_l", 0);
        let now = image_of(&mut r, 0);
        let rep = crate::prodos::check(&now);
        assert!(rep.ok() && rep.leaks.is_empty(), "{rep:?}");
    }

    #[test]
    fn pw_open_refuses_and_writes_nothing() {
        use crate::prodos::{build, Node, BLOCKS_140K};
        let mut img = build(&[Node::File("a.py".into(), b"a".to_vec()), Node::File("b.py".into(), b"b".to_vec()), Node::Dir("d".into(), vec![])], "R", BLOCKS_140K).unwrap();
        // b.py locked: no write bit; a.py made an extended file (storage 5).
        for blk in [2usize, 3, 4, 5] {
            for slot in 0..13 {
                let o = blk * 512 + 4 + slot * 39;
                if &img[o + 1..o + 5] == b"B.PY" { img[o + 0x1E] = 0x01; }
                if &img[o + 1..o + 5] == b"A.PY" { img[o] = 0x50 | (img[o] & 15); }
            }
        }
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        r.insert_disk_at(0, &img).unwrap();
        sn(&mut r, "pd_begin_l", 0);
        for mode in [1u16, 2] {
            assert_eq!(pw_open(&mut r, 0, 2, "NOPE.PY", mode).0, 0x46, "not there");
            assert_eq!(pw_open(&mut r, 0, 2, "D", mode).0, 0x4B, "a folder");
            assert_eq!(pw_open(&mut r, 0, 2, "A.PY", mode).0, 0x4B, "an extended file");
            assert_eq!(pw_open(&mut r, 0, 2, "B.PY", mode).0, 0x4E, "no write access");
        }
        assert_eq!(pw_open(&mut r, 0, 2, "PYNAMES", 3).0, 0x53, "no mode 3");
        sn(&mut r, "pd_done_l", 0);
        assert_eq!(r.disks_unchanged(), Ok(()));
        // A disk with no block free: an append that copy-on-write can't
        // place is $48, nothing written (#21).
        use crate::prodos::Volume;
        let mut full = build(&[Node::File("a.txt".into(), vec![b'x'; 100])], "FULL", BLOCKS_140K).unwrap();
        full[6 * 512..6 * 512 + 35].fill(0); // every block marked used
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        r.insert_disk_at(0, &full).unwrap();
        assert_eq!(Volume::new(&full).free_blocks(), 0);
        sn(&mut r, "pd_begin_l", 0);
        assert_eq!(pw_open(&mut r, 0, 2, "A.TXT", 2), (0, false));
        assert_eq!(pw_write(&mut r, b"more").0, 0, "buffered");
        assert_eq!(pw_close(&mut r).0, 0x48, "no block for the copy");
        sn(&mut r, "pd_done_l", 0);
        assert_eq!(r.disks_unchanged(), Ok(()));
    }

    #[test]
    fn pw_refuses_a_swapped_disk_and_writes_nothing_to_it() {
        // #10: a same-name, same-stamp disk, and a byte-identical copy of
        // the original taken before the open, swapped in between two
        // writes: $2E, the swapped-in image unchanged; on both drives.
        use crate::prodos::{build_at, prodos_stamp, Node, BLOCKS_140K, BLOCKS_800K};
        for blocks in [BLOCKS_140K, BLOCKS_800K] {
            let st = prodos_stamp(T0 - 3600);
            let a = build_at(&[Node::File("a.txt".into(), vec![b'a'; 700])], "SAME", blocks, st).unwrap();
            let b = build_at(&[Node::File("b.txt".into(), vec![b'b'; 70])], "SAME", blocks, st).unwrap();
            let unit = unit_of(&a);
            for (what, other) in [("same name and stamp", b.clone()), ("an identical copy", a.clone())] {
                for mode in [0u16, 2] {
                    let mut r = crate::threadsnake::Repl::boot().unwrap();
                    r.insert_disk_at(0, &a).unwrap();
                    sn(&mut r, "pd_begin_l", 0);
                    match mode {
                        0 => assert_eq!(pw_create(&mut r, unit, 2, "N.TXT", 4), (0, false)),
                        _ => assert_eq!(pw_open(&mut r, unit, 2, "A.TXT", 2), (0, false)),
                    }
                    assert_eq!(pw_write(&mut r, &vec![b'n'; 2000]), (0, false), "{what}: the first write");
                    r.m.insert_disk(0, &other, "disk.po").unwrap();
                    let before = image_of(&mut r, unit);
                    let w = pw_write(&mut r, &vec![b'm'; 20_000]);
                    let c = pw_close(&mut r);
                    assert!(w.0 == 0x2E || c.0 == 0x2E, "{what} mode {mode}: write {w:?}, close {c:?}");
                    assert_eq!(c.1, true, "{what}: close fails");
                    sn(&mut r, "pd_done_l", 0);
                    assert!(image_of(&mut r, unit) == before, "{blocks} {what} mode {mode}: the swapped-in disk unchanged");
                }
            }
        }
    }

    // ---- T7b U7d: by Python name: PYNAMES, folders that grow, strict '/X'

    /// pw_openpy of Python path `path` ('w' = 1, 'a' = 2; a new file of
    /// type `ty`): (A, carry). The path goes in at $02:8000, [p1] at it.
    fn pw_openpy(r: &mut crate::threadsnake::Repl, path: &str, mode: u16, ty: u8) -> (u16, bool) {
        for (i, b) in path.bytes().enumerate() {
            crate::cpu::Bus::write(&mut r.m.sys, 0x02_8000 + i as u32, b);
        }
        let p1 = crate::rom::TS_DP as u32 + sym("p1");
        poke16(r, p1, 0x8000);
        poke16(r, p1 + 2, 0x0002);
        poke16(r, sym("pw_pmode"), mode);
        poke16(r, sym("pw_ctyp"), ty as u16);
        wsession(r, "pw_openpy_l");
        let c = r.call(sym("pw_openpy_l"), path.len() as u16, 200_000_000).unwrap();
        (c.a, c.p & 1 != 0)
    }

    /// Write `data` to the file `path` (created or replaced) and close it.
    fn put_py(r: &mut crate::threadsnake::Repl, path: &str, data: &[u8]) -> (u16, bool) {
        let o = pw_openpy(r, path, 1, 0x04);
        if o.1 { return o; }
        let w = pw_write(r, data);
        if w.1 { pw_close(r); return w; }
        pw_close(r)
    }

    fn libs_disk() -> Vec<u8> {
        use crate::prodos::{build, Node, BLOCKS_140K};
        build(&[
            Node::File("a.py".into(), b"a = 1\n".to_vec()),
            Node::File("a.b.py".into(), b"ab = 1\n".to_vec()),
            Node::Dir("pkg".into(), vec![Node::File("__init__.py".into(), b"".to_vec())]),
        ], "LIBS", BLOCKS_140K).unwrap()
    }

    fn clean(img: &[u8]) -> crate::prodos::Report {
        let rep = crate::prodos::check(img);
        assert!(rep.ok() && rep.leaks.is_empty(), "{rep:?}");
        rep
    }

    #[test]
    fn pw_openpy_creates_by_python_name_and_lists_it() {
        // A folder with a map: the default spelling where it is valid and
        // free, else honeycrisp-disk's rule avoiding every entry and every
        // map name; the line appended to PYNAMES after the file (#2.4).
        let img = libs_disk();
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        r.insert_disk_at(0, &img).unwrap();
        sn(&mut r, "pd_begin_l", 0);
        let files: &[(&str, &str, &[u8])] = &[
            ("my_lib.py", "MY.LIB.PY", b"x = 1\n"),
            ("_bisect.py", "BISECT.1.PY", b"y = 2\n"),
            ("a_b.py", "A.B.1.PY", b"z = 3\n"),          // A.B.PY is a.b.py's
            ("/pkg/new_mod.py", "NEW.MOD.PY", b"w = 4\n"),
            ("pkg/Data.TXT", "DATA.TXT", b"d\n"),
            ("a_very_long_module_name.py", "A.VERY.LON.1.PY", b"v\n"), // 15: the stem cut to fit .1.PY
        ];
        for &(py, _, data) in files {
            assert_eq!(put_py(&mut r, py, data), (0, false), "{py}");
        }
        sn(&mut r, "pd_done_l", 0);
        let now = image_of(&mut r, 0);
        let rep = clean(&now);
        assert!(rep.tolerated.iter().all(|t| !t.contains("name map")), "every file listed: {:?}", rep.tolerated);
        let v = crate::prodos::Volume::new(&now);
        for &(py, prodos, data) in files {
            let e = v.lookup(py.trim_start_matches('/')).unwrap_or_else(|| panic!("{py}: not found by its Python name"));
            assert_eq!(e.name, prodos, "{py}");
            assert!(v.read(&e) == data, "{py}");
        }
        assert!(v.read(&v.lookup("a.b.py").unwrap()) == b"ab = 1\n", "the old a.b.py untouched");
        // Opened again by its Python name: 'a' appends, 'w' replaces.
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        r.insert_disk_at(0, &now).unwrap();
        sn(&mut r, "pd_begin_l", 0);
        assert_eq!(pw_openpy(&mut r, "my_lib.py", 2, 0x04), (0, false));
        assert_eq!(pw_write(&mut r, b"x += 1\n"), (0, false));
        assert_eq!(pw_close(&mut r), (0, false));
        assert_eq!(put_py(&mut r, "a.py", b"a = 2\n"), (0, false));
        sn(&mut r, "pd_done_l", 0);
        let img2 = image_of(&mut r, 0);
        clean(&img2);
        let v = crate::prodos::Volume::new(&img2);
        assert!(v.read(&v.lookup("my_lib.py").unwrap()) == b"x = 1\nx += 1\n");
        assert!(v.read(&v.lookup("a.py").unwrap()) == b"a = 2\n");
        assert_eq!(v.index(2).unwrap().iter().filter(|(p, _)| p == "my_lib.py").count(), 1, "one line, not two");
        std::fs::create_dir_all("/private/tmp/claude-501/ts-t7b").ok();
        std::fs::write("/private/tmp/claude-501/ts-t7b/u7d.po", &img2).ok();
    }

    #[test]
    fn pw_openpy_in_a_folder_without_a_map() {
        // #18: a hand-made folder (no PYNAMES) gets no map. A name whose
        // default spelling is ProDOS's goes in as ProDOS would; any other
        // is $40, nothing written.
        let mut img = libs_disk();
        // The root's map taken out by hand: its entry cleared, file_count
        // down, its block freed.
        for blk in [2usize, 3, 4, 5] {
            for slot in 0..13 {
                let o = blk * 512 + 4 + slot * 39;
                if &img[o + 1..o + 8] == b"PYNAMES" && img[o] >> 4 == 1 {
                    let key = img[o + 0x11] as usize | (img[o + 0x12] as usize) << 8;
                    img[o..o + 39].fill(0);
                    img[2 * 512 + 4 + 0x21] -= 1;
                    img[6 * 512 + key / 8] |= 0x80 >> (key % 8);
                }
            }
        }
        clean(&img);
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        r.insert_disk_at(0, &img).unwrap();
        sn(&mut r, "pd_begin_l", 0);
        assert_eq!(put_py(&mut r, "plain.txt", b"p\n"), (0, false));
        assert_eq!(put_py(&mut r, "my_mod.py", b"m\n"), (0, false));
        let before = image_of(&mut r, 0);
        assert_eq!(put_py(&mut r, "_odd.py", b"o\n").0, 0x40, "no default spelling: refused");
        assert_eq!(put_py(&mut r, "x.py", b"o\n").0, 0, "(but this one is fine)");
        sn(&mut r, "pd_done_l", 0);
        let now = image_of(&mut r, 0);
        clean(&now);
        let v = crate::prodos::Volume::new(&now);
        assert!(v.index(2).is_none(), "still no map");
        assert!(v.read(&v.lookup("plain.txt").unwrap()) == b"p\n");
        assert!(v.read(&v.lookup("my_mod.py").unwrap()) == b"m\n");
        assert!(v.lookup("_odd.py").is_none());
        let _ = before;
    }

    #[test]
    fn pw_folders_grow_and_the_root_never_does() {
        // A subfolder's one block (12 entries: its map and 11 files) takes a
        // 13th: a block linked, then the parent's eof (#5.5). The volume
        // directory (51 entries) is full at 51: $49.
        use crate::prodos::{build, Node, BLOCKS_140K};
        let kids: Vec<Node> = (0..11).map(|i| Node::File(format!("k{i}.py"), vec![b'k'])).collect();
        let img = build(&[Node::Dir("sub".into(), kids)], "GROW", BLOCKS_140K).unwrap();
        assert_eq!(crate::prodos::Volume::new(&img).lookup("sub").unwrap().eof, 512);
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        r.insert_disk_at(0, &img).unwrap();
        sn(&mut r, "pd_begin_l", 0);
        let mut snaps = Vec::new();
        {
            let mut take = |m: &mut crate::machine::Machine| snaps.push(m.sys.iwm.disks[0].as_ref().unwrap().to_image());
            for (i, b) in b"sub/new.py".iter().enumerate() {
                crate::cpu::Bus::write(&mut r.m.sys, 0x02_8000 + i as u32, *b);
            }
            let p1 = crate::rom::TS_DP as u32 + sym("p1");
            poke16(&mut r, p1, 0x8000);
            poke16(&mut r, p1 + 2, 2);
            poke16(&mut r, sym("pw_pmode"), 1);
            poke16(&mut r, sym("pw_ctyp"), 4);
            assert!(hooked(&mut r, "pw_openpy_l", 10, &mut take));
            hooked_write(&mut r, b"n = 1\n", &mut take);
            assert!(hooked(&mut r, "pw_close_l", 0, &mut take));
        }
        sn(&mut r, "pd_done_l", 0);
        snaps.push(image_of(&mut r, 0));
        for (k, cut) in snaps.iter().enumerate() {
            let rep = crate::prodos::check(cut);
            assert!(rep.ok(), "cut {k}: {:?}", rep.errors);
            let v = crate::prodos::Volume::new(cut);
            for i in 0..11 {
                assert!(v.lookup(&format!("sub/k{i}.py")).is_some(), "cut {k}: sub/k{i}.py");
            }
        }
        let last = snaps.last().unwrap();
        clean(last);
        let v = crate::prodos::Volume::new(last);
        let sub = v.lookup("sub").unwrap();
        assert_eq!((sub.eof, sub.blocks_used), (1024, 2), "the folder two blocks");
        assert!(v.read(&v.lookup("sub/new.py").unwrap()) == b"n = 1\n");
        // The root: 50 files and the map fill its 51 entries.
        let full: Vec<Node> = (0..50).map(|i| Node::File(format!("f{i}.py"), vec![b'x'])).collect();
        let img = build(&full, "FULL", BLOCKS_140K).unwrap();
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        r.insert_disk_at(0, &img).unwrap();
        sn(&mut r, "pd_begin_l", 0);
        assert_eq!(put_py(&mut r, "one_more.py", b"x").0, 0x49);
        sn(&mut r, "pd_done_l", 0);
        assert_eq!(r.disks_unchanged(), Ok(()));
    }

    #[test]
    fn pw_power_cut_in_a_create_by_name_leaves_it_absent_unlisted_or_listed() {
        // #2.4: the file first, then its line. At every cut check() is
        // clean; the new name is not there, there unlisted (tolerated), or
        // listed and readable.
        let img = libs_disk();
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        r.insert_disk_at(0, &img).unwrap();
        sn(&mut r, "pd_begin_l", 0);
        let mut snaps = Vec::new();
        {
            let mut take = |m: &mut crate::machine::Machine| snaps.push(m.sys.iwm.disks[0].as_ref().unwrap().to_image());
            for (i, b) in b"_odd_name.py".iter().enumerate() {
                crate::cpu::Bus::write(&mut r.m.sys, 0x02_8000 + i as u32, *b);
            }
            let p1 = crate::rom::TS_DP as u32 + sym("p1");
            poke16(&mut r, p1, 0x8000);
            poke16(&mut r, p1 + 2, 2);
            poke16(&mut r, sym("pw_pmode"), 1);
            poke16(&mut r, sym("pw_ctyp"), 4);
            assert!(hooked(&mut r, "pw_openpy_l", 12, &mut take));
            hooked_write(&mut r, b"q = 1\n", &mut take);
            assert!(hooked(&mut r, "pw_close_l", 0, &mut take));
        }
        sn(&mut r, "pd_done_l", 0);
        snaps.push(image_of(&mut r, 0));
        let mut seen = [false; 3];
        for (k, cut) in snaps.iter().enumerate() {
            let rep = crate::prodos::check(cut);
            assert!(rep.ok(), "cut {k}: {:?}", rep.errors);
            let v = crate::prodos::Volume::new(cut);
            if root_entry(cut, "ODD.NAME.1.PY").is_some() && v.lookup("_odd_name.py").is_none() { seen[1] = true; }
            let listed = v.lookup("_odd_name.py");
            let entry = root_entry(cut, "ODD.NAME.1.PY");
            match (entry, listed) {
                (None, None) => seen[0] = true,
                (Some(e), None) => { assert!(v.read(&e) == b"q = 1\n", "cut {k}: unlisted, but not whole"); }
                (Some(_), Some(e)) => { seen[2] = true; assert!(v.read(&e) == b"q = 1\n", "cut {k}: listed, but not whole"); }
                (None, Some(_)) => panic!("cut {k}: a map line naming no file"),
            }
        }
        assert_eq!(seen, [true, true, true], "absent, unlisted, then listed");
    }

    #[test]
    fn pw_openpy_is_strict_where_a_slash_name_is_ambiguous() {
        // T7a's carry (#52, #23): a write's '/X' that names both an online
        // volume and a folder in the root (by Python or ProDOS name) is $45;
        // so is one naming a volume seen since the reset but not online
        // now. Nothing written. A volume with no such folder is written.
        use crate::prodos::{build, Node, BLOCKS_800K};
        let root = build(&[Node::Dir("vervol".into(), vec![]), Node::File("r.txt".into(), b"r".to_vec())], "ROOTV", BLOCKS_800K).unwrap();
        let duo = build(&[Node::File("d.txt".into(), b"d".to_vec())], "DUO", BLOCKS_800K).unwrap();
        let ver = build(&[Node::File("v.txt".into(), b"v".to_vec())], "VERVOL", BLOCKS_800K).unwrap();
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        r.insert_disk_at(0, &root).unwrap();
        r.insert_disk_at(1, &duo).unwrap();
        sn(&mut r, "pd_begin_l", 0);
        assert_eq!(put_py(&mut r, "/DUO/x.txt", b"x\n"), (0, false), "a volume, no root folder of its name: written");
        sn(&mut r, "pd_done_l", 0);
        let duo_now = image_of(&mut r, 2);
        clean(&duo_now);
        assert!(crate::prodos::Volume::new(&duo_now).lookup("x.txt").is_some(), "on DUO");
        // VERVOL online, and a root folder 'vervol': ambiguous.
        r.m.sys.iwm.drives35[1].command(0b110, true);
        r.m.insert_disk(1, &ver, "v.po").unwrap();
        sn(&mut r, "pd_begin_l", 0);
        assert_eq!(pw_openpy(&mut r, "/VERVOL/v.txt", 2, 4).0, 0x45, "a volume and a root folder (Python name)");
        assert_eq!(pw_openpy(&mut r, "/vervol/v.txt", 1, 4).0, 0x45, "(without regard to case)");
        sn(&mut r, "pd_done_l", 0);
        assert!(image_of(&mut r, 2) == ver, "VERVOL unchanged");
        // Taken out: '/VERVOL' would fall through to the root's folder for a
        // read; for a write it is refused. So is DUO's name, gone too.
        r.m.sys.iwm.drives35[1].command(0b110, true);
        sn(&mut r, "pd_begin_l", 0);
        let before = image_of(&mut r, 1);
        assert_eq!(pw_openpy(&mut r, "/VERVOL/x.txt", 1, 4).0, 0x45, "ejected: refused");
        assert_eq!(pw_openpy(&mut r, "/DUO/y.txt", 1, 4).0, 0x45, "ejected: refused");
        sn(&mut r, "pd_done_l", 0);
        assert!(image_of(&mut r, 1) == before, "the root unchanged by the refusals");
        sn(&mut r, "pd_begin_l", 0);
        assert_eq!(pw_openpy(&mut r, "/r.txt", 2, 4), (0, false), "the root's own file: fine");
        assert_eq!(pw_write(&mut r, b"r\n"), (0, false));
        assert_eq!(pw_close(&mut r), (0, false));
        assert_eq!(put_py(&mut r, "/ROOTV/z.txt", b"z\n"), (0, false), "the root by its own name: fine");
        sn(&mut r, "pd_done_l", 0);
        let now = image_of(&mut r, 1);
        clean(&now);
        let v = crate::prodos::Volume::new(&now);
        assert!(v.lookup("vervol/x.txt").is_none(), "nothing in the root's folder");
        assert!(v.read(&v.lookup("r.txt").unwrap()) == b"rr\n");
        assert!(v.lookup("z.txt").is_some());
    }

    // ---- T7b U7e: the 3.5" disk-switched latch before every block write --

    #[test]
    fn pw_a_3_5_swapped_inside_one_call_is_refused_at_the_next_block() {
        // #24 (lead): on the 3.5" the drive says when its disk was switched,
        // so the window inside one long write call closes: a swap between
        // two block writes of one call is $2E at the next, and the
        // swapped-in disk is unchanged.
        use crate::prodos::{build, Node, BLOCKS_800K};
        let a = build(&[Node::File("a.txt".into(), vec![b'a'; 100])], "SAME", BLOCKS_800K).unwrap();
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        r.insert_disk_at(0, &a).unwrap();
        sn(&mut r, "pd_begin_l", 0);
        assert_eq!(pw_create(&mut r, 1, 2, "N.TXT", 4), (0, false));
        for (i, &b) in vec![b'n'; 4096].iter().enumerate() {
            crate::cpu::Bus::write(&mut r.m.sys, 0x02_0000 + i as u32, b);
        }
        poke16(&mut r, sym("pw_src"), 0);
        poke16(&mut r, sym("pw_src") + 2, 2);
        let mut n = 0;
        let mut swapped: Option<Vec<u8>> = None;
        let c = r.call_hook(sym("pw_write_l"), 4096, 100_000_000, sym("pd_wblk"), |m| {
            n += 1;
            if n == 3 {
                m.insert_disk(0, &a, "copy.po").unwrap();
                swapped = Some(m.sys.iwm.drives35[0].disk.as_mut().unwrap().to_image());
            }
        }).unwrap();
        assert_eq!((c.a, c.p & 1), (0x2E, 1), "refused at the next block");
        assert!(Some(image_of(&mut r, 1)) == swapped, "the swapped-in disk unchanged");
        assert_eq!(pw_close(&mut r).0, 0x2E);
        sn(&mut r, "pd_done_l", 0);
    }

    #[test]
    fn pw_a_switch_a_read_scan_clears_still_refuses_the_writer() {
        // The latch is read, and cleared, by a read's volume scan too
        // (vt_scan). A switch it sees on the writer's drive is kept for the
        // writer. Here the disk put in is identical to the one taken out,
        // so only the latch can tell.
        use crate::prodos::{build, Node, BLOCKS_800K};
        let a = build(&[Node::File("a.txt".into(), vec![b'a'; 100])], "SAME", BLOCKS_800K).unwrap();
        let mut r = crate::threadsnake::Repl::boot().unwrap();
        r.insert_disk_at(0, &a).unwrap();
        sn(&mut r, "pd_begin_l", 0);
        assert_eq!(pw_create(&mut r, 1, 2, "N.TXT", 4), (0, false));
        assert_eq!(pw_write(&mut r, &vec![b'n'; 2000]), (0, false));
        let same = image_of(&mut r, 1);
        r.m.insert_disk(0, &same, "same.po").unwrap();
        poke16(&mut r, sym("pd_scan"), 0); // a read's lookup: the 3.5"s scanned
        sn(&mut r, "vt_need_l", 0);
        assert!(!r.m.sys.iwm.drives35[0].sense(0x6), "the scan cleared the latch");
        assert_eq!(pw_write(&mut r, &vec![b'm'; 2000]).0, 0x2E);
        assert!(image_of(&mut r, 1) == same, "nothing written");
        assert_eq!(pw_close(&mut r).0, 0x2E);
        sn(&mut r, "pd_done_l", 0);
    }

    #[test]
    fn pw_an_append_refused_for_a_swap_closes_with_the_swap_s_error() {
        // The verifier's #30, lead #31: a poisoned handle's close is its
        // poison ($2E), before anything is looked up, for 'a' as for a create.
        use crate::prodos::{build, Node, BLOCKS_800K};
        let a = build(&[Node::File("log.txt".into(), vec![b'l'; 3000]), Node::File("keep.txt".into(), vec![b'k'; 700])], "MINE", BLOCKS_800K).unwrap();
        for at in [2, 6] {
            let mut r = crate::threadsnake::Repl::boot().unwrap();
            r.insert_disk_at(0, &a).unwrap();
            sn(&mut r, "pd_begin_l", 0);
            assert_eq!(pw_open(&mut r, 1, 2, "LOG.TXT", 2), (0, false));
            for (i, &b) in vec![b'n'; 4096].iter().enumerate() {
                crate::cpu::Bus::write(&mut r.m.sys, 0x02_0000 + i as u32, b);
            }
            poke16(&mut r, sym("pw_src"), 0);
            poke16(&mut r, sym("pw_src") + 2, 2);
            let mut n = 0;
            let c = r.call_hook(sym("pw_write_l"), 4096, 100_000_000, sym("pd_wblk"), |m| {
                n += 1;
                if n == at {
                    let copy = m.sys.iwm.drives35[0].disk.as_mut().unwrap().to_image();
                    m.insert_disk(0, &copy, "copy.po").unwrap();
                }
            }).unwrap();
            assert_eq!((c.a, c.p & 1), (0x2E, 1), "at {at}: the write refused");
            assert_eq!(pw_close(&mut r), (0x2E, true), "at {at}: close says the disk changed");
            sn(&mut r, "pd_done_l", 0);
        }
    }

    // ---- T7b U8c: a create is written at its first commit (#55) -----------

    /// The blocks pd_wblk is called with during `f`, in order.
    fn blocks_written(r: &mut crate::threadsnake::Repl, name: &str, a: u16) -> Vec<u16> {
        let mut got = Vec::new();
        let bp = sym("pd_wblk");
        wsession(r, name);
        let c = r.call_hook(sym(name), a, 100_000_000, bp, |m| got.push(m.cpu.a)).unwrap();
        assert_eq!(c.p & 1, 0, "{name}");
        got
    }

    #[test]
    fn pw_a_create_writes_block_2_once_and_an_append_the_bitmap_twice() {
        let (mut r, _) = two_volumes();
        sn(&mut r, "pd_begin_l", 0);
        let mut all = Vec::new();
        poke16(&mut r, sym("pd_unit"), 0);
        poke16(&mut r, sym("pd_dkey"), 2);
        poke16(&mut r, sym("pd_pn"), 5);
        for (i, b) in b"N.DAT".iter().enumerate() {
            crate::cpu::Bus::write(&mut r.m.sys, sym("pd_pnm") + i as u32, *b);
        }
        poke16(&mut r, sym("pw_ctyp"), 6);
        all.extend(blocks_written(&mut r, "pw_create_l", 0));
        assert!(!all.contains(&2), "nothing in the folder at the open: {all:?}");
        for (i, &b) in vec![b'n'; 700].iter().enumerate() {
            crate::cpu::Bus::write(&mut r.m.sys, 0x02_0000 + i as u32, b);
        }
        poke16(&mut r, sym("pw_src"), 0);
        poke16(&mut r, sym("pw_src") + 2, 2);
        all.extend(blocks_written(&mut r, "pw_write_l", 700));
        all.extend(blocks_written(&mut r, "pw_close_l", 0));
        assert_eq!(all.iter().filter(|&&b| b == 2).count(), 1, "block 2 once: {all:?}");
        // An append: the bitmap twice (taken; the copies' originals and the
        // pool's rest freed in one write).
        assert_eq!(pw_open(&mut r, 0, 2, "A.PY", 2), (0, false));
        for (i, &b) in vec![b'm'; 900].iter().enumerate() {
            crate::cpu::Bus::write(&mut r.m.sys, 0x02_0000 + i as u32, b);
        }
        let mut app = blocks_written(&mut r, "pw_write_l", 900);
        app.extend(blocks_written(&mut r, "pw_close_l", 0));
        assert_eq!(app.iter().filter(|&&b| b == 6).count(), 2, "the bitmap twice: {app:?}");
        sn(&mut r, "pd_done_l", 0);
        let img = image_of(&mut r, 0);
        let rep = crate::prodos::check(&img);
        assert!(rep.ok() && rep.leaks.is_empty(), "{rep:?}");
    }
}
