//! Honeycrisp: an Apple IIgs emulator, derived from the Apple IIgs schematic (8 sheets) plus
//! public datasheets for the stock parts (W65C816, Z8530, ES5503, M50740).
//! Behaviour of Apple's custom ASICs (FPI, Mega II, VGC, GLUs, IWM) that the
//! schematic cannot express is marked `// NOT-FROM-SCHEMATIC:` where it appears.

pub mod timing;
pub mod cpu;
pub mod mem;
pub mod adb;
pub mod rtc;
pub mod video;
pub mod crt;
pub mod fmath;
pub mod noise;
pub mod amp;
pub mod board;
pub mod sound;
pub mod scc;
pub mod modem;
#[cfg(not(target_arch = "wasm32"))]
pub mod relay;
pub mod iwm;
pub mod leds;
pub mod drive35;
pub mod slot;
pub mod scsi;
pub mod accel;
pub mod system;
pub mod pythia_host;
pub mod agent_panel;
pub mod machine;
pub mod frontend;
pub mod rom;
pub mod threadsnake;
pub mod prodos;
pub mod tsverify;
pub mod tscache;
pub mod asm;
pub mod deck;
mod ram_map;

/// T7a U4g (mailbox #30, #32, #34): scripts/gate.sh's choice of suites,
/// on fixed path lists, so the table can't drift from what the plan says.
#[cfg(test)]
mod gate_selection {
    fn select(milestone: bool, paths: &[&str]) -> Vec<String> {
        use std::io::Write;
        let dir = env!("CARGO_MANIFEST_DIR");
        let mut args = vec!["scripts/gate.sh", "--select"];
        if milestone { args.push("--milestone"); }
        let mut c = std::process::Command::new("bash").args(&args).current_dir(dir)
            .stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).spawn().unwrap();
        c.stdin.take().unwrap().write_all(paths.join("\n").as_bytes()).unwrap();
        let out = c.wait_with_output().unwrap();
        assert!(out.status.success());
        String::from_utf8(out.stdout).unwrap().lines().map(|l| l.split('\t').next().unwrap().to_string()).collect()
    }

    #[test]
    fn docs_alone_are_the_lib() {
        assert_eq!(select(false, &["docs/design/threadsnake-tier1.md", "docs/threadsnake-disks.md"]), ["lib"]);
        assert_eq!(select(false, &["README.md"]), ["lib"]);
    }

    #[test]
    fn anything_else_is_every_release_suite_but_the_corpus_ones() {
        // Maddy, 2026-10-18: test what's touched. The corpus suites (24 of
        // the gate's ~35 min) test the compiler, the bytecode verifier and
        // the cache against every program: only changes there run them.
        for p in ["src/system.rs", "src/drive35.rs", "tests/threadsnake/arith.py", "tests/threadsnake/libs/x/y.py",
                  "Cargo.lock", "Cargo.toml", "rom/palimpsest.s", "rom/threadsnake/sony.s", "rom/threadsnake/iigs.s",
                  "rom/threadsnake/methods.s", "tests/asm_core.rs", "scripts/gate.sh", "src/bin/honeycrisp-disk.rs",
                  "web/src/lib.rs",
                  // (#36) the deviations doc is the oracle's; .md files
                  // under tests/ or libs/ are a test's
                  "docs/threadsnake-deviations.md", "tests/threadsnake/libs/x/README.md", "libs/x/notes.md"] {
            assert_eq!(select(false, &[p]), ["fast"], "{p}");
            assert_eq!(select(false, &["docs/x.md", p]), ["fast"], "docs and {p}");
        }
    }

    #[test]
    fn the_compiler_verifier_cache_or_vm_add_the_corpus_suites() {
        for p in ["rom/threadsnake/compiler.s", "rom/threadsnake/vm.s", "rom/threadsnake/verify.s", "rom/threadsnake/cache.s",
                  "src/tsverify.rs", "src/tscache.rs", "tests/tsverify_corpus.rs", "tests/tscache_corpus.rs",
                  // (scsi #56) the VM's memory layout and its opcode and
                  // builtin numbers: what compiled and cached code depends on
                  "rom/threadsnake/defs.s"] {
            assert_eq!(select(false, &[p]), ["fast", "corpus"], "{p}");
            assert_eq!(select(false, &["src/system.rs", p, "docs/x.md"]), ["fast", "corpus"], "with others: {p}");
        }
    }

    /// #74: a gate finds another gate running (and then refuses to start:
    /// exit 3, before its export). A process that runs `bash
    /// scripts/gate.sh` is one; this test's own `--others` call isn't, nor
    /// is a shell whose command line only mentions the script.
    #[test]
    fn a_gate_sees_another_gate_running() {
        let dir = env!("CARGO_MANIFEST_DIR");
        let others = || {
            let out = std::process::Command::new("bash").args(["scripts/gate.sh", "--others"]).current_dir(dir).output().unwrap();
            assert!(out.status.success());
            String::from_utf8(out.stdout).unwrap().lines().map(|l| l.trim().to_string()).collect::<Vec<_>>()
        };
        let mut fake = std::process::Command::new("bash").args(["-c", "exec -a 'bash scripts/gate.sh' sleep 20"]).spawn().unwrap();
        let mut mention = std::process::Command::new("bash").args(["-c", "sleep 20; echo scripts/gate.sh"]).spawn().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(300));
        let seen = others();
        let _ = fake.kill();
        let _ = mention.kill();
        let _ = fake.wait();
        let _ = mention.wait();
        assert!(seen.contains(&fake.id().to_string()), "{seen:?}");
        assert!(!seen.contains(&mention.id().to_string()), "{seen:?}");
    }

    #[test]
    fn a_milestone_adds_the_debug_run() {
        assert_eq!(select(true, &[]), ["workspace", "debug"]);
        assert_eq!(select(true, &["docs/x.md"]), ["workspace", "debug"]);
        assert_eq!(select(true, &["rom/threadsnake/gc.s"]), ["workspace", "debug"]);
    }
}

/// T7a U4h (mailbox #42, #43, #45): a missing ROM, or a missing python3,
/// skips a test with a note, unless TS_GATE=1 (scripts/gate.sh sets it),
/// when it fails; and every test that skips says so through that one
/// switch.
#[cfg(test)]
mod gate_requires {
    #[test]
    fn a_required_thing_that_is_missing_fails() {
        let r = std::panic::catch_unwind(|| crate::machine::gate_missing_when("roms/rom01.bin", true));
        let msg = r.expect_err("required: a panic").downcast::<String>().unwrap();
        assert!(msg.contains("TS_GATE=1") && msg.contains("roms/rom01.bin"), "{msg}");
        crate::machine::gate_missing_when("python3 on PATH", false); // (not required: a note, no panic)
    }

    #[test]
    fn every_test_skips_through_gate_missing() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests");
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.extension().is_none_or(|x| x != "rs") { continue; }
            let text = std::fs::read_to_string(&p).unwrap();
            for (n, l) in text.lines().enumerate() {
                assert!(!(l.contains("eprintln!") && l.contains("\"skipped")),
                    "{}:{}: skips on its own; use honeycrisp::machine::gate_missing", p.display(), n + 1);
            }
        }
    }

    #[test]
    fn the_gate_sets_ts_gate_and_diffs_without_renames() {
        let g = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/scripts/gate.sh")).unwrap();
        assert!(g.contains("export TS_GATE=1"));
        assert!(g.contains("git diff --no-renames --name-only"), "a move from src/ into docs/ selects by both paths (#42)");
    }
}
