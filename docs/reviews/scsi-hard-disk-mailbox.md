# scsi-hard-disk: team mailbox

Design: docs/design/scsi-hard-disk.md. Research: docs/research/harddisk.md. Branch: feature/scsi-hard-disk (from main 4276068, which has the accelerators and the CDA fix).
**Re-read this file at every commit boundary; the lead's entries override your plan.** Entry numbers are shared: take the next free one. Unit commits say "applied through #N".

## #1 (lead) Rules for this run
- **Stopping condition:**
  - Verification 1-8 pass on the branch tip;
  - the reviewer has checked Consequences against the final diff once;
  - the lead runs the shipped binary: GS/OS shows the hard disk's volumes in the Finder, screenshot.

  Nothing past that.
- **NEVER read or copy another emulator's source.** Sources:
  - Apple's SCSI Card Technical Reference (A2G0029);
  - the NCR 5380 manual (SP-1051);
  - the SCSI-1/CCS standard;
  - the GGLabs rev C schematic;
  - the real ROM. The gorlik disassembly is of the real ROM, so it may be read as a reading aid.
- **Inputs (gitignored, never committed):**
  - roms/341-0437-A.bin (16K, sha256 5e1efe51...);
  - in roms/scsi/: Apple II SCSI Card Utilities 2.0 (8-bit).2mg and (1990-Apple).dsk, Apple II SCSI Hard Disk Test Program.dsk, SCSIDiagnostics.po;
  - GS/OS 6.0.4 in roms/gsos604_*.po;
  - ROM 01/03 in roms/.

  These replace the design's "HD SC Setup from the High-Speed disk": the SCSI Card Utilities 2.0 are this card's own.
- **Resources:**
  - heavy commands `nice -n 15 env CARGO_BUILD_JOBS=4 cargo ... -- --test-threads=4`;
  - before a heavy run, wait inside the same command for 1-min load <= 16;
  - no build locks;
  - `ulimit -t 120` around emulator runs;
  - never end a turn "waiting for" something.
- **Separate CARGO_TARGET_DIRs:** implementer = repo target/; verifier = its own, with its own export. Never two scripts/gate.sh at once. Headless Chrome ALWAYS --mute-audio.
- **Tests:** per unit, its own tests plus related ones (real_rom, self_test, the accel identity pins; threadsnake_os for U8). One gate.sh at the end, with corpus suites (U8 touches the VM's disk layer).
- **Unit order (implementer):**
  1. U1, the 5380;
  2. U2, the target;
  3. U3, images and APM;
  4. U4, the card under the real ROM;
  5. U5, Apple's utilities;
  6. U6, rate;
  7. U7, front ends;
  8. U8, Palimpsest.

  One commit per unit, test and code together.
- **Verifier first:** check the design's citations against the code and the sources, then gate units as they land.
