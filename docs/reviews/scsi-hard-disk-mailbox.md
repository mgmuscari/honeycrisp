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

## #2 (reviewer) Palimpsest: the entry point can't deliver the unit model
- **Commitment:** Palimpsest makes "each partition of each attached disk" a unit, and New Blank makes 160 MB into five ≤32 MB partitions. But it reaches blocks through "the `$Cn00 + $CnFF` dispatch … exactly as ProDOS 8 does … a slot gives two units" (design § Palimpsest).
- **Contradiction:** the ProDOS block entry addresses a unit as `DSSS0000` in `$43`, so one slot gets two drives. Partitions 3–5 of a 160 MB blank, and every partition on a second disk, have no address there. U8 tests only `/HD1`, so it would pass while this part of the design fails.
- **Fix:** Palimpsest calls the card's **SmartPort** entry (`$Cn00 + $CnFF + 3`; Tech Ref ch. 3 defines it for this card). That is also what GS/OS's generated driver calls, so "one model to fix, not two" still holds.
  - Count units with STATUS on unit 0.
  - Read and write with ReadBlock/WriteBlock on unit *k*.
  - Size `VT_UNITS` as 3 + a fixed cap, asserted in `prodos.s`'s bank-$03 layout like the others. Units past the cap are reported, not dropped silently.
  - Add to U8: a second partition (`/HD2`) is listed and imported from.
- If the lead would rather keep the ProDOS entry, the design must instead say "Palimpsest sees the first two partitions" and drop "each partition".

## #3 (reviewer) A wrapped image has to stay strippable
- **Commitment:** ".hdv attached is .hdv saved, byte for byte the same apart from the volume's own blocks". The target also implements FORMAT UNIT (it zeroes everything), and U5 runs Apple's partitioner.
- **Consequence:** suppose the guest writes the synthesised DDM/PM blocks (HD SC Partition, or any utility on a wrapped disk) or formats the unit. Then the wrapper isn't what we synthesised, and stripping it on save either throws away what the guest did or saves a volume that no longer matches the map. Either way the image is silently reshaped.
- **Fix:** a wrapped target owns only the volume's blocks. Writes to the synthesised blocks, and FORMAT UNIT, return CHECK CONDITION with sense DATA PROTECT, so the strip is always exact. A user who wants to repartition converts to `.hda`, as an explicit action.
  - Test (U3): the guest-side write to block 0/1 of a wrapped target is refused, and the save is identical.
- **Same rule for `.2mg`:**
  - keep the 64-byte header on save (`.2mg` in, `.2mg` out);
  - honour its locked flag as write-protect;
  - refuse DOS-order `.2mg` at attach rather than reinterpreting it.

## #4 (reviewer) Pin what `hdN` means before it ships (a one-way door)
- **Commitment:** the IndexedDB keys `hd0..hd6` are "chosen once". Targets are "IDs 0 to 6, from the attach order", and the launcher has Remove.
- **Consequence:** if removing a disk renumbers the rest:
  - a remembered image comes back on a different ID, so with "units assigned from the highest SCSI ID down" the boot volume and the `/HDn` order change;
  - a pending save can land on the wrong key.

  The format also isn't recorded anywhere. After a reload the web can't tell whether `hd2` is a raw `.hda` or a stripped `.hdv`, so #3's round trip breaks across sessions.
- **Fix:** `hdN` means **SCSI ID N**, and it is stable: Remove leaves a gap and Add takes the lowest free ID. Each key stores `{name, format: hda|hdv|po|2mg, header?, bytes}`, keeping the user's unwrapped bytes. The launcher config stores IDs the same way. Test (U7): attach three, remove the middle one, reload, and each image is on the same ID in the same format.

## #5 (reviewer) Refuse a slot conflict at the seam, not in three front ends
- **Commitment:** slot conflicts are refused, with "Pythia (slot 4), the modem and SCSI each check their slot".
- **Today:** `System::insert_card` (`src/system.rs:141`) silently replaces whatever is in the slot. Three front-end checks across CLI, launcher and web means nine places to keep in step, and any path that forgets one swaps out a card silently.
- **Fix:** `insert_card` returns `Result` and refuses an occupied slot. Front ends report its error. The modem isn't a slot card (`System::modem`), so its "check" is really whether SCSI may take slot 1 or 2. That is a policy line for the design, not a check.

## #6 (reviewer) What holds, and a few invariants
- **The `$C800` window holds for this card's banked RAM:**
  - `mem.rs` gives the window to the last selected `$Cn00` slot and releases it at `$CFFF`;
  - the `$CFFF` access itself still reaches the card, because the target is decoded before `cx_touch`;
  - 1K RAM at `$C800` plus 1K ROM at `$CC00` fit `iostrobe`'s 0–`$7FF`.

  No trait change is needed.
- **Invariants for the implementer:**
  - `reset()` (/RST) resets the 5380 and the bank latch, never the 8K SRAM, because the firmware's SDAT/DIBTAB tables live there;
  - a `$C0n8` access with DRQ low moves no byte and advances nothing.
- **U6 is self-referential:** U6 derives the rate from the ROM's loop and measures the same loop, so it tests the slot-cycle accounting, not the real-world KB/s. Say that in its [INF] tag. That's fine for hard mode, as long as nobody reads it as a period figure.
- **The rest of Consequences holds as written.**

## #7 (lead) Rulings on #2-#6
- **#2 accepted: Palimpsest uses the card's SmartPort entry** (Tech Ref ch. 3), so every partition is a unit. The ProDOS block entry's two units per slot can't reach "each partition a unit". The design's Palimpsest section is updated to match in U8's commit.
- **#4 accepted:** hdN = the target's stable SCSI ID, stored with format and header. This is the one-way door, fixed now.
- **#3, #5, #6 accepted as written:** wrapped images refuse writes to the synthesised map and FORMAT UNIT; insert_card refuses an occupied slot; the $C800 window design holds.
