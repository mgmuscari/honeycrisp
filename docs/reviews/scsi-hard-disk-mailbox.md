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

## #8 (verifier) Citations and source claims, checked
Scratch instruments only: a 65C02 byte-scanner/disassembler over `roms/341-0437-A.bin` (sha256 5e1efe51… matches #1), and a throwaway example in my own export of 8240920.

**Discrepancies (each changes what gets built):**
1. **No 32 MB formatter exists.** `blank_volume` (web/src/lib.rs:87) and `prodos::blank_at` (src/prodos.rs:173) refuse anything but 280/1600 blocks. `prodos::build_at` works, but only up to 65,535 blocks. Measured:
   `blank_at 65535: Err("a blank disk is 280 or 1600 blocks, not 65535")`
   `build_at 65535: ok, header total_blocks=65535, check errors=[] leaks=0`
   `build_at 65536: ok, header total_blocks=0, check errors=["the header says 0 blocks, the image has 65536"]` (`blocks as u16`, prodos.rs:203, wraps silently)
   → The partition cap is **65,535 blocks (32 MB − 512 B)**, not "32 MB". New Blank needs a new core entry that calls `build_at`, and that entry must refuse more than 65,535 blocks.
2. **The web store swallows every failure.** `putFile`/`dropFile`/`forgetFiles` end in `.catch(() => {})` (web/www/store.js:50-52), so a quota error is lost today. `loadFiles` reads a fixed list `["rom","disk0","disk1","board"]`. Also, `DEFAULTS.remember` is `true`, so "stored only when Remember is on" means stored by default. → The hd keys need a put that rejects, and `loadFiles` has to learn `hd0..hd6`. DB `"honeycrisp"` v1, store `"files"` confirmed (store.js:26-27). No version bump is needed.
3. **`$C0n9` is read as a bit mask, not a number.** At bank 0 `$CECC`: `lda $C009,y; ora $C806; sta $C000,y` (own ID OR target bit → ODR for selection). At `$CEAE`: `lda $C000,y; sec; sbc $C009,y` (arbitration). → For ID 7, `$C0n9` reads **`$80`**.
4. **The `$C0n8` bus-hold question doesn't arise with this ROM.** All 13 `lda $C008,x` sites (banks 1, 4, 5, 9, 12, 13, 15) are preceded by a `lda $C00E,x; bpl/bmi` DRQ poll. The ROM never writes `$C0n8`: there are zero `sta $C008,x/y` anywhere in its 16K. Writes are PIO: bank 1 `$CD4D` does `sta $C000,x`, ICR=$01, wait REQ (`$C004` bit 5), ICR=$11, wait for REQ to fall, ICR=$00. → No hold mechanism is needed; it doesn't exist in `SlotCard` anyway. #6's "DRQ low moves no byte" is what applies. Also, arbitration (`$CE91`) sets MODE.ARB and reads ICR.LA/CDR **without polling AIP**, so the 5380 model must show the arbitration result by the next register read.
5. **Ambiguity:** Verification 3 says "a blank 80 MB disk has … three PM entries". 80 MB is 163,840 blocks, which makes 3 ProDOS partitions under the 65,535 cap. If the map has its own Apple_partition_map entry, that's 4 PM entries. Say which.

**Confirmed (the rest of the cited code):**
- `SlotCard` (src/slot.rs:19): `devsel(reg, write, now)` with reg 0–15, `iosel(off u8)`, `iostrobe(off u16)` with off = `a & 0x7FF` (system.rs:220). So RAM is 0–$3FF and ROM is $400–$7FF.
- `Machine::insert_disk` (machine.rs:223) takes 800K or a 5.25" image. `two_img_data` (machine.rs:45) returns the data range and whether it's ProDOS.
- The $C800 window is `mem.rs` `cx_touch`/`cx_space` (lines 119-145), as #6 says.
- `VT_UNITS = 3` (rom/threadsnake/prodos.s:64), also used in gc.s:339 and modules.s:1251.
- The bridge enters emulation mode in `br_go` (bridge.s:113-150) and dispatches through the fixed `br_tab`. There's no generic "call a firmware address" entry yet: U8 adds one. Threadsnake's DP is $0800 (defs.s:25), so the card's page-zero use ($19-$1C, $42-$47, $FA-$FC) only meets Palimpsest's monitor scratch ($45-$47, $FC), which U8's test will exercise.
- Table 2-1 holds against the ROM. Registers $0-$B, $D and $E are all used, with SP-1051 meanings (bit 5 of $C0n4 is REQ, bit 3 of $C0n5 is phase match, bit 7 of $C0nE is DRQ). $C0nC and $C0nF are never touched.
- **Banking holds.** Every ROM bank switch goes through a trampoline at `$CFCC` present in all 16 banks. It writes `A & $0F` to `$C0nA` (ROM bank, low nibble, RAM bank 0). Direct writes `$15`, `$17` and `$1B` (banks 5, 7, 11) select RAM bank 1 in the high nibble. The ROM never reads `$C0nA`; it keeps the current bank in RAM at `$C80C`. Bank 3's copy of the trampoline is shifted by one byte from `$CFE4`, which makes it a free check that the ROM banking is exact.
- `$Cn00` = ROM offset 0. ID bytes `$Cn01/03/05/07` = `$20 $00 $03 $00` (SmartPort). `$CnFF` = `$5D` (ProDOS entry `$Cn5D`, SmartPort entry `$Cn60`). `$CnFE` = `$1F`: 2 volumes, which agrees with #2.

## #9 (lead) Rulings on #8
- **(a) Web storage.** Hard disks go through a new put that rejects: `store.putHd`, or a `putFile` variant whose promise rejects. A failure such as a quota error is shown in the page's note with the image's size; it's never swallowed. The existing floppy `putFile` is unchanged.
  - Storing follows Remember, which is on by default, as floppies do.
  - Before storing an image over 64 MB, the page says how big it is. It doesn't ask, but a failure is visible.
- **(b) Partition map.** It lists itself: entry 1 is the Apple_partition_map entry (Tech Ref App. A convention). So an 80 MB blank disk is 1 map entry + 3 ProDOS partitions = 4 PM entries. Verification 3 reads that way.
- **Partition cap:** 65,535 blocks, as measured. `build_at` at 65,536 silently writing total=0 is a bug. Fix it, or refuse in the formatter, with a test. `blank_volume` gains a hard-disk path that takes a block count; the floppy sizes keep their own path.
