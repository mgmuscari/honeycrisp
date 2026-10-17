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
pub mod iwm;
pub mod drive35;
pub mod slot;
pub mod system;
pub mod pythia_host;
pub mod agent_panel;
pub mod machine;
pub mod frontend;
pub mod rom;
pub mod threadsnake;
pub mod prodos;
pub mod asm;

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
    fn anything_else_is_every_release_suite() {
        // (the verifier's #33 cases among them)
        for p in ["src/system.rs", "src/drive35.rs", "tests/threadsnake/arith.py", "tests/threadsnake/libs/x/y.py",
                  "Cargo.lock", "Cargo.toml", "rom/palimpsest.s", "rom/threadsnake/sony.s", "tests/asm_core.rs",
                  "scripts/gate.sh", "src/bin/honeycrisp-disk.rs",
                  // (#36) the deviations doc is the oracle's; .md files
                  // under tests/ or libs/ are a test's
                  "docs/threadsnake-deviations.md", "tests/threadsnake/libs/x/README.md", "libs/x/notes.md"] {
            assert_eq!(select(false, &[p]), ["workspace"], "{p}");
            assert_eq!(select(false, &["docs/x.md", p]), ["workspace"], "docs and {p}");
        }
    }

    #[test]
    fn a_milestone_adds_the_debug_run() {
        assert_eq!(select(true, &[]), ["workspace", "debug"]);
        assert_eq!(select(true, &["docs/x.md"]), ["workspace", "debug"]);
        assert_eq!(select(true, &["rom/threadsnake/gc.s"]), ["workspace", "debug"]);
    }
}
