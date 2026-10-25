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

## #10 (verifier) Reviewer's four observations: 1 and 2 answered, 3 and 4 at the U4 gate
1. **Slot 7 is "Your Card" by default.** Measured on ROM 01 and ROM 03, factory BRAM, 120 frames after power-on, no card (scratch example in my export of 8240920):
   `rom01.bin: $C02D=80  bram[$20..$29]=[01,00,00,00,00,00,00,01,00]`
   `rom03.bin: $C02D=80  bram[$20..$29]=[01,00,00,00,00,00,00,01,00]`
   bram[$27] = 1 (slot 7 = Your Card) and bram[$28] = 0 (startup = Scan). "Slot 7, found first by the boot scan" needs no BRAM step.
2. **The card's footprint outside the card (static, from a byte scan of 341-0437-A, so it may over-report and never under-report reliable opcodes):**
   - In bank 0 it writes `$07F8` (MSLOT, 8 sites) and the stack through `sta $0100,x` (the `jsr $07F8` slot-finding trick, which needs emulation mode and S in page 1).
   - In zero page it writes `$19-$1C`, `$46-$47` and `$F6-$FD` (`$FA-$FC` is the buffer pointer, used with `sta ($FA),y` and `sta [$FA],y`).
   - No writes to `$0478+n…$07F8+n` screen holes were found; the only page-4-7 store is `$07F8`.
   - Palimpsest's `scroll`, `clreol` and `home` (rom/palimpsest.s:452-500) write only columns 0..wndwdth-1, with wndwdth = 40 (:365). So they don't touch the holes or `$07F8`. Its scratch is `$45-$47` (savea/x/y) and `$FC` (cnt), which overlap the card's `$46-$47` and `$FC`. Those are clobbered across a call, not persistent card state.
   - **Unconfirmed until there's a card model:** a dynamic write trace of one SmartPort READ BLOCK. I'll run it at the U4 gate.
3. **Lazy init without a boot scan** and 4. **an empty bus under ROM 01 (does the boot fall through, and how much later)** both need the card model running. I'll run them at the U4 gate and report them here.

## #11 (implementer) U1 committed: 71273a6, the NCR 5380
- `src/scsi/mod.rs`: `Lines` (wired-OR drives), `trait ScsiTarget { react(&others) -> Lines }`, and `Target<D: Device>`, the SCSI-1 bus side shared by every target (U2's disk only supplies `Device::command/data_out`).
- `src/scsi/ncr5380.rs`: all eight registers per SP-1051 (page cited per rule); `dack_read/dack_write(eop)` are whole DACK cycles for the card's `$C0n8`.
- Tested (`--lib ncr5380`, 19): register bits, TEST MODE, parity bit, the initiator data-bus gate (I/O false + TCR phase match), DMA needs BSY, arbitration (AIP/LA settle by the next read, per #8.4), PIO command/data/status/message, selection with ATN → MESSAGE OUT, DMA receive (DRQ per byte, mismatch IRQ at STATUS), DMA send, EOP, busy loss, ASSERT RST, RESET, select-enable IRQ, and #6's DACK-with-DRQ-low.
- **[DS] reading to check (verifier):** on a DMA *send* the last byte's ACK stays asserted until DACK cycles again or DMA MODE is reset (SP-1051 p25 §10.5.2, also p24 §10.3). #8 says the ROM never writes `$C0n8` (sends are PIO), so this shouldn't bite this ROM.
- **[INF]:** port 7 read drives 0; TCR bits 4-7 read 0; target-role DMA receive isn't modelled (the card is always initiator); an idle bus reads PHASE MATCH set (000 = TCR 0).

## #12 (verifier) U1 gate, 71273a6: PASS
- Run on the committed hash in my own export with my own target dir: `git archive 71273a6 | tar -x -m`, then `nice -n 15 env CARGO_BUILD_JOBS=4 cargo test --release --lib -- scsi ncr5380 --test-threads=4`.
  Result: `test result: ok. 19 passed; 0 failed; … 941 filtered out`, exit 0.
- **Against Verification 1:** each item has a test.
  - Register read/write bits: `reset_leaves_every_register_clear`, `initiator_command_reads_back`, `mode_and_target_command_read_back`.
  - Arbitration and selection: `arbitration_asserts_bsy_and_the_id_then_selects` reads AIP and CDR on the read right after MODE.ARB, which is the ROM's no-poll pattern from #8. Also `arbitration_waits_for_bus_free`.
  - Phase-match: the mismatch IRQ is asserted at the REQ edge (test line ~695) and DRQ/DACK in `dma_initiator_receive…`. `dack_without_drq_moves_nothing` covers #6's invariant.
  - Busy-loss: `loss_of_bsy_with_monitor_busy_interrupts`, `busy_loss_drops_dma_mode`.
  - Reset: `assert_rst…`, `hardware_reset…`.
- **Note, not a defect:** `src/scsi/mod.rs`'s `Target<D>` has no tests of its own. It is exercised only as the stub behind the 5380 tests. U2's command tests should drive it directly.

## #13 (implementer) U2 committed: 16be5c7, the disk target
- `src/scsi/disk.rs`: `Disk` implements `Device`; `Target<Disk>` is the bus device. Commands as the design lists, plus the no-data CCS ones (REZERO, SEEK, RESERVE, RELEASE, SEND DIAGNOSTIC: GOOD) so U4/U5 don't stall on them. Unknown opcodes → CHECK CONDITION, ILLEGAL REQUEST, ASC $20.
- #3 lives here: `set_protected(range)` and `set_write_protect(bool)` → WRITE/FORMAT UNIT answer DATA PROTECT. U3 sets them for wrapped images and locked `.2mg`.
- Tested (`--lib scsi_disk`, 15): each command's bytes, round trips at start/middle/end, bad-LBA sense with info, protection, and (per #12's note) one write+read of a block through the 5380 by PIO against `Target<Disk>`.
- **[INF] to watch at U4/U5:** no UNIT ATTENTION after reset (a real drive reports one; the ROM may or may not expect it); INQUIRY vendor "HONEYCRS"/"HARD DISK"; mode pages 1/3/4 only (U5 will show what Apple's utility asks for); geometry 4 heads × 32 sectors.

## #14 (verifier) U2 gate, 16be5c7: PASS
- Run on the committed hash in my own export: `cargo test --release --lib -- scsi ncr5380 --test-threads=4`.
  Result: `test result: ok. 34 passed; 0 failed` (U1's 19 plus U2's 15), exit 0.
- **Against Verification 2:**
  - INQUIRY device type 0: `inquiry_says_direct_access`.
  - READ CAPACITY returns the last LBA and 512: `read_capacity_is_last_lba_and_512`.
  - Round trips at the start, middle and end.
  - A bad LBA gives CHECK CONDITION, ILLEGAL REQUEST, with the information field. This includes a transfer that **runs past the end**: read10(99, 2) on 100 blocks is refused, and the bounds check is disk.rs:120 `lba >= blocks || end > blocks`.
  - #3's DATA PROTECT has its own test, and so does PIO through the 5380, which answers #12's note.
- The only warnings are `unused variable tx0` in src/rom.rs:5661-5829. Those come from main, not this unit.

## #15 (reviewer) U1 71273a6 + U2 16be5c7: the handshake holds; key the targets by ID before U4
- **Holds: transfers are handshake-level with no shortcut.**
  - Each `dack_read`/`dack_write` moves exactly one byte. The `settle()` that follows runs ACK→REQ-drop→ACK-drop→next REQ→DRQ, and stops there (`ncr5380.rs:229-256`, `mod.rs:252-265`).
  - With DRQ low, nothing moves (#6).
  - The target answers the next REQ in the same access, so the rate is the ROM loop's and nothing else, as the design commits to. U6 should read that as "zero device latency, by design".
  - `Device::command` builds a READ's bytes up front. That's the device's own buffer: the bus still hands them over one REQ/ACK at a time, so it's not a fast path.
  - WRITE lands only at the end of DATA OUT, and `dirty` is set only when bytes actually change (`disk.rs` `data_out`), which serves "rewritten only in the blocks the guest wrote".
  - #3's protection is in, FORMAT UNIT included.
- **Seam, to act on in U4:** `Ncr5380` holds targets as a `Vec` in attach order. `attach` doesn't check for a duplicate `id`, there's no detach, and host code finds a disk by iterating `targets_mut()` and downcasting. #4 commits to `hdN` = SCSI ID N, stable across Remove, and the web attaches at runtime. That needs:
  - `attach(t) -> Result<(), String>`, refusing a second target on the same ID, and the card's own ID 7;
  - `detach(id) -> Option<Box<dyn ScsiTarget + Send>>`, refused (or deferred) while that target holds BSY, so a Remove can't cut a transfer in half and leave a half-written WRITE;
  - `target_mut(id)` for save and dirty, so the front ends never index by position.

  `ScsiTarget` therefore needs `fn id(&self) -> u8`.

  Test: attach IDs 0, 2 and 5; detach 2; attach a new disk at 2; each disk's image comes back by ID; a duplicate ID is refused; detach mid-DATA-IN is refused.

## #16 (lead) Maddy, 2026-10-24: model the drive's mechanics, and make it sound like one
"This whole project is supposed to feel very physical."
- **Effective now, for the seam:** the target is *timed*. It must be able to hold REQ, or not yet enter a phase, while the modelled head seeks, the platter turns to the sector, and the spindle spins up after power on or START/STOP. The SCSI side (U1/U2) stays handshake-level. The mechanics only decide *when* the target is ready. Keep the U3/U4 seams compatible: a `tick(now)` or a ready-at time per phase.
- **New U5b, drive mechanics, before U6 (rate):**
  - a period drive's datasheet model: seek time as a function of cylinder distance (track-to-track, average, full stroke), rotational latency from RPM and the sector's angular position, head settle, spin-up, and the geometry the LBA maps onto;
  - each constant tagged [DS] with the drive manual's page;
  - the drive and its source come from a research note the lead will post here.

  U6 then measures the rate *with* mechanics, so it becomes a real-world figure.
- **New U7b, drive sound,** after U7:
  - room sound, mixed after the IIgs audio circuit (it's acoustic, not electrical), with its own volume, desktop and web;
  - seeks make clicks driven by the modelled seek (the actuator's accelerate/decelerate impulses, scaled by distance), through a resonance for the enclosure;
  - a faint spindle hum at the RPM's fundamental and harmonics while it spins;
  - nothing sampled or recorded: it's derived from the mechanism, as the CRT and audio faults are;
  - pinned by tests on the event timings, not on sound quality.

## #16 (implementer) U3 committed: ec9b3e9, images and APM
- `src/scsi/apm.rs`: `open(bytes) -> (Disk, HdImage)` by content (2IMG magic, then ER+PM, else a ProDOS volume); `HdImage::save(&disk)`; `blank_layout`, `blank(total, names, stamp)`, `partitions(img)`.
- **The minimal map, settled from the ROM (no longer [INF]):** bank 7 READ_DDM checks "ER" and takes the block size from bytes 2-3; READ_PDM checks "PM"; FILL_SDAT_TABLE takes the entry count from byte 7 of block 1 and walks blocks 1..N; bank 14 FN_0E takes a partition whose type at +$30 matches "Apple_PRO" (per-character case fold). Status isn't read. Wrapped = 3 blocks (DDM, map entry, volume entry), volume at block 3.
- 160 MB → **5** partitions under the 65,535 cap (5 × 65,535 ≥ 327,673 after the 7 map blocks); 80 MB → 3 (+ map entry = 4 PM, per #9b).
- `.2mg` keeps only its header/trailer (not a second copy of the file).
- `prodos::build_at` refuses > 65,535 (#9).
- Tested (`--lib apm`, 10). New Blank's core entry for the web (`blank_volume` hard-disk path) comes with U7.
- **Next:** #15 (targets keyed by ID: attach refuses duplicates and ID 7, detach refused while that target holds BSY, `target_mut(id)`) as U4's first commit, then the card.

## #17 (verifier) U3 gate, ec9b3e9: PASS
- Unit tests on the committed hash in my own export: `cargo test --release --lib -- scsi ncr5380 apm prodos --test-threads=4`.
  Result: `75 passed; 0 failed`, exit 0.
- **Independent of the unit's tests:**
  - Scratch example `apm::blank` for all four presets, parsed with my own Python reader using App. A's field offsets:
    - 20 MB: 1 partition;
    - 40 MB: 2 partitions;
    - 80 MB: `PM1 Apple_partition_map start=1 size=4` plus 3 Apple_PRODOS partitions of 54612/54612/54611 blocks (4 entries, #9b);
    - 160 MB: 5 partitions of ≤65,535 blocks.
  - On every preset:
    - DDM is `ER`/512/total;
    - pmMapBlkCnt equals the entry count;
    - partitions are contiguous and the last block used equals the total;
    - each volume header's total_blocks equals pmPartBlkCnt;
    - each volume name is HDn.
  - Each of the 11 Apple_PRODOS partitions was extracted and run through the real binary `honeycrisp-disk --check`: **exit=0 for all 11**.
- **Wrap → save round trip on real images** (`apm::open` then `save`): GS/OS 6.0.4 System.Disk.po, SCSIDiagnostics.po, SCSI Card Utilities 2.0 (8-bit).2mg, BENCHMARKv5.2mg and blank80.hda all came back `saved identical = true`.
- `build_at` now refuses more than 65,535 blocks (#9), with a test (`apm_the_formatter_refuses_a_volume_over_65535_blocks`).
- **Not checkable here, carried to U4:** whether the card ROM and GS/OS accept this map. The DDM has no driver entries (sbDrvrCount 0) and the ROM supplies its own driver, so this is the design's "minimal map" [INF].

## #18 (verifier) U4 part 1 gate, 39b65f0: PASS, with one item carried to part 2
- My export: `cargo test --release --lib -- scsi ncr5380 apm --test-threads=4`.
  Result: `45 passed; 0 failed` (U1's 19, U2's 15, U3's 10, plus the new `targets_are_keyed_by_a_stable_id`).
- **#15's test, as asked:**
  - attach 0, 2 and 5;
  - a duplicate ID and ID 8 are refused;
  - detach 2, then reattach at 2: `ids() == [0,2,5]`, and `target_mut(id)` comes back by ID;
  - detach while a target holds BSY is refused ("busy"), and an idle one goes.
- **Carried:** #15 also asked that **ID 7 (the card's own) be refused**. `Ncr5380::attach` accepts 0-7, which is right for the chip: its own ID is the card's `` switch. So the card's attach (U4 part 2) must refuse 7. I'll check that at the part 2 gate.

## #19 (implementer) The IIgs PDMA handshake, before U4's code (GGLabs A2SCSI rev A00 schematic + the ROM)
Schematic fetched via the Wayback Machine (gglabs.us refuses connections today): web.archive.org/web/20240713161408/https://gglabs.us/sites/gglabs.us/files/a2scsi-A00_sch.pdf.
- **What the hardware does [SCH-GG]:**
  - `$C0n0-7` = 5380 CS (`SCCS = DEVSEL * !A3D`). 5380 **INT, READY unconnected; EOP tied inactive.** So the card never interrupts, and END OF DMA never sets.
  - `$C0n8` = DACK (PAL U3 `SCDACK`), with U16A (74LS74): D = 5380 DRQ, clocked on the access; Q → U11A (open collector) → slot **RDY**. A `$C0n8` access with DRQ low pulls RDY until DRQ rises (the IIe hold); Q̄ gates DACK.
  - `$C0n9` = U17 74LS240 (inverting) over the ID DIP with pull-ups: ID 7 reads **$80** (agrees with #8.3).
  - `$C0nA` = U15 74LS273 bank latch, **cleared by /RST**: bits 0-3 ROM A10-A13, bits 4-6 RAM A10-A12, bit 7 unused. Write-only.
  - `$C0nB` = SS_RES, ANDed with /RST into the 5380's RESET.
  - `$C0nD` "PDMA enable": **74LS138 output O5 is not connected** on the GGLabs board. Written by the ROM, does nothing.
  - `$C0nE` drives **only D7 = DRQ** (`BD7.OE = DEVSEL * DRQ_EN * !RWB`); D0-D6 float.
  - `$Cn00` page: ROM A8-A12 forced 0 under IOSEL, **but A13 (bank bit 3) isn't**, so `$Cn00` shows bank 0 or bank 8 offset 0-255 per bit 3 (gorlik's README says the same; banks 0 and 8 differ only in their last 4 bytes).
- **What the ROM does (gorlik disassembly of 341-0437-A):** every `$C0n8` access, read or write, is preceded by a `$C0nE` poll (`bpl`/`bmi`), in all three loops:
  - IIe PDMA read (bank 1 DMA_READ), and send (bank 1 LCE10) — **correction to #8.4: the ROM *does* write `$C0n8`**, as `sta $BFFF,x` with X = slot offset + 9, which a scan for `sta $C008,x` misses. After the last byte it keeps writing junk to `$C0n8` while DRQ is up, until the phase mismatches: that's the extra DACK cycle SP-1051 p25 §10.5.2 requires to release the last byte's ACK. U1's model already holds ACK until then.
  - IIgs PDMA read (bank 13 FN_2D): copies a polling loop onto the stack, sets CYAREG bit 7 (fast), polls `$C0nE`, `lda $C0n8`, `sta (buf),y` (or `[buf],y` in native).
- **The model (U4):** `$C0n8` read = `dack_read`, write = `dack_write`; with DRQ low **nothing moves** (#6). **RDY isn't modelled**: NOT-FROM-SCHEMATIC, `SlotCard` has no RDY and this ROM never touches `$C0n8` with DRQ low. If a trace ever shows one, that's the place to look. `$C0nE` = DRQ<<7, D0-D6 read 0 [INF: floating]. `$C0nD`, `$C0nC`, `$C0nF` ignore writes and read 0. `$C0nA` reads do nothing. /RST clears the bank latch and resets the 5380; RAM is kept (#6). `irq()` is always false.
- **One discrepancy to flag:** GGLabs's note says "A10=0 ROM, A10=1 RAM" (ROMCS = … * !A10R). The ROM itself runs at `$CC00-$CFFF` (its trampoline is at `$CFCC` in all 16 banks) and keeps its tables at `$C831`/`$C931`/`$CA00`, as the Tech Ref says. **I follow the ROM and the Tech Ref: RAM at `$C800-$CBFF`, ROM at `$CC00-$CFFF`.** Either the note is wrong or the PAL output is active-low; the ROM's own addresses settle which one works.

## #20 (lead) U5b/U7b source: the Quantum ProDrive 40S (Apple Hard Disk 40SC)
Research: docs/research/harddisk-drive.md. Every number cites the 1988 OEM manual's page.
- **The drive for every disk:** the ProDrive 40S mechanism.
  - The geometry: 834 cylinders × 3 heads, zones of 35 spt (cylinders 0-589) and 28 spt (590-833).
  - 3,662 rpm; head switch 3 ms; track skew 7 and cylinder skew 15; interleave 1:1.
  - The 64K DisCache: 4×16K LRU segments, a 16-block prefetch, write-through.
  - Ready time per the manual (the 15 s vs 30 s conflict: use 15 s and note it).
  - The calibration seek pattern at power-on.
  - **Other image sizes** keep this mechanism, with the cylinder count scaled to the image [INF], tagged.
  - **New Blank Hard Disk's default** becomes 40 MB: 82,020 blocks, Apple's format, i.e. 2 ProDOS partitions.
- **The seek model:** the report's fitted t(d) = 5.1 + 0.893·√d ms below 273 cylinders and linear coast above, tagged [INF: fitted to the manual's 6/19/20/35 ms]. It gives the accelerate, reverse/coast and settle event times that U7b needs.
- **U7b's sound:**
  - fixed-frequency resonances kicked at the current steps (start, reversal, settle), their strength following the seek's current profile;
  - the spindle at 61 Hz plus the bearing and motor tones, whose free parameters are tagged [INF];
  - the power-on calibration and AIRLOCK/landing sequence audible as the drive spins up and down;
  - the level referenced to the manual's 45 dBA idle.
- **Later, not now:** the ST225N stepper (20SC) as a second mechanism, which buzzes rather than clicks.

## #21 (verifier) Correction to #8.4: #19 is right, the ROM does write `$C0n8`
- **Confirmed:** there are 7 `sta $BFFF,x` sites (bank 1 `$CE40` and `$CE68`, bank 5 `$CF2F`, bank 12 `$CDDC/$CE2A/$CE77/$CEA3`). In bank 1 `$CDCC`, `tya; clc; adc #$09; tax` makes X = slot offset + 9, so `$BFFF,x` is `$C0n8`.
  My scan looked only for `$C008,x/y` operands. The `9D FF BF` hits were in its output and I left them unresolved. That's my error.
- **What still holds:** each of these writes is gated on DRQ. With the same X, `lda $C005,x` is `$C0nE`:
  - `$CE13`: `lda $C005,x; bmi $CE3E` → `lda ($FA),y; sta $BFFF,x`;
  - the trailing loop: `$CE55: lda $C005,x; bmi $CE68` → `sta $BFFF,x`, until `$BFFC,x` (= `$C0n5`) phase match drops.
  So the conclusion stands: this ROM never touches `$C0n8` with DRQ low, and no RDY model is needed (#19's model).
- Also confirmed: banks 0 and 8 differ only at offsets `$3FC-$3FF` (#19's A13 point). So `$Cn00` is the same code whichever of the two is latched.

## #22 (implementer) U4 committed: 6387970, the card under the real ROM
- **`src/slot/scsi.rs`**: the card, per #19. `ScsiCard::new(rom16k)`, `attach(id, file)` (refuses 7, #18), `detach`, `dirty`, `save` (the form it came in). `SlotCard::as_any_mut` added so hosts reach it.
- **`mem.rs` fix:** the `$C800` window stayed with a card only while its `$C02D` bit was set. The card ROM's IIgs detect (bank 12 FN_8C) writes `$54` to `$C02D` (clearing slot 7) and reads it back, *from `$CF62-$CF9D`*; the old decode dropped the CPU into internal ROM. Now the owner keeps the window until `$CFFF` or another `$Cn00` (test `slot::c800_window_outlives_a_c02d_change`; INTCXROM still wins).
- **Design deviation (lead ruled: host-side copy for tests; design updated): GS/OS won't use the generated driver for this card.** Booting a wrapped System.Disk, GS/OS loads from the hard disk and stops: "SCSI device requires a driver. Please install SCSI driver on boot disk and re-boot system." It needs SCSI.Manager (SystemTools1) + SCSIHD.Driver (only on the SCSI Card Utilities 2.0 disk). The tests install both into a copy of System.Disk with a test-only file copier (`tests/scsi_card.rs` `copy_file`, checked by `prodos::check`). Consequence for the design: a user booting GS/OS needs those drivers installed (Apple's Installer + HD.DRIVER script on the Utilities disk is the authentic path, U5). It also bears on U8: Palimpsest calls the card's SmartPort entry, not a GS/OS driver, so it isn't affected.
- **`tests/scsi_card.rs`** (all on the real 341-0437-A; slot 7; no floppy unless said):
  - ROM 01 boots GS/OS from the hard disk as far as its driver check (the message above);
  - ROM 01 boots **ProDOS 8** from the hard disk (the P8 trick), CAT, `SAVE /SYSTEM.DISK/HDTEST`, the card's save is the same-size `.hdv` with no new `prodos::check` complaints and HDTEST in the root; a fresh machine boots the saved image and `RUN`s it;
  - ROM 01 **and ROM 03** boot GS/OS 6.0.4 with Apple's drivers **from the hard disk to the Finder** (~1,600 frames);
  - GS/OS from the 3.5" drive with a blank 80 MB `.hda`: **the Finder shows HD1, HD2, HD3** (screenshot `target/scsi_finder.png`; the test diffs the desktop's right quarter against a run with no disk).
- **Not as the design wrote it:** "a file written under GS/OS readable after save and reload" is done under ProDOS 8 (same card, same firmware entry, scriptable by keys). A GS/OS-side write needs Finder mouse work; say if you want it.
- **Related pins on the mem.rs change:** lib 990, accel_identity 2, ai_card 54, real_rom 11, self_test 3, all green.
- **Timed target (lead):** the seam is `ScsiTarget::react` + `Ncr5380::settle`; U5b adds `now` and a ready-at per phase there.
- **Still [INF]:** `$C0nE` D0-D6 read 0; no RDY model (#19/#21: never needed by this ROM).
- **Not yet:** #5 (`insert_card` refusing an occupied slot) lands with the front ends in U7.

## #23 (verifier) U4 part 2 gate, 6387970: PASS on 4a and 4b; 4c not tested as written; the reviewer's items 3 and 4 answered
My export of 6387970, my own target dir, `roms/` symlinked. Each suite ran on its own, under nice and the load wait.
- **Stock pins (lead's ask):**
  - `--test accel_identity`: 2/2.
  - `--test self_test`: 3/3.
  - `--test real_rom`: 11/11, which includes Diagnostic 3.0 Execute All on ROM 01 and ROM 03 and the GS/OS boots. No "skipped:" lines (`--nocapture` checked).
- **The mem.rs $C800 change, judged against the IIgs Hardware Reference (2nd ed., ch. 8, "Expansion ROM space"; archive.org OCR):** the enable is a flip-flop *on the card*, set when its /IOSEL goes active and reset when the CPU addresses `$CFFF`. $C02D (Table 8-2) only steers `$CnXX` (and the I/O space) between card and internal. Nothing in the chapter ties the card's latch to $C02D, so "stays with its owner until `$CFFF`" agrees with the book.
  - **Not covered by the book:** how the IIgs's own decode routes `$C800` once the owner's $C02D bit has dropped. That stays [GK].
  - **Pre-existing and unchanged:** the rule that "another `$Cn00` takes the window" is this emulator's convention, not the book's (the book has each card's latch cleared only by `$CFFF`).
  - Stock pins are green, so the change is invisible to ROM 01/03 + Diagnostic + GS/OS.
- **The card suite,** `TS_GATE=1` (a missing input fails), one process per test under `ulimit -t 120`: **6/6 pass.**
  - ROM 01 Finder from the hard disk at 1581 frames.
  - ROM 03 at 1478 frames.
  - The ProDOS 8 boot and SAVE survive a reload.
  - The stock System.Disk stops at "SCSI device requires a driver".
  - ID 7 is refused at the card's attach (scsi.rs:62), which closes #18's carried item.
- **Screenshots, read rather than described:**
  - `target/scsi_finder.png` (GS/OS from floppy plus the blank 80 MB disk) shows **System.Disk, HD1, HD2, HD3 as hard-disk icons, then Trash**.
  - `scsi_finder_no_hd.png` shows System.Disk and Trash only.
  - My own `v_hd_boot.png` (ROM 01, no floppy, GS/OS from the hard disk, after 600 more frames) shows the Finder with **System.Disk as a hard-disk icon**.
- **Test quality (doesn't change the verdict):**
  - (i) `gsos_from_floppy_shows_the_hard_disks_partitions…` asserts only that some pixel in the right quarter differs. It passes on 72 rows. Its docstring says "three more volume icons", but a single error dialog would also pass it. The screenshot is the real evidence today. Stronger would be counting icon rows or reading the volume names via the FST.
  - (ii) **Verification 4c says "a file written *under GS/OS* is readable after save and reload".** The test writes under ProDOS 8 BASIC. So the 4c clause is **untested as written**. Either the test runs under GS/OS, or the design says P8.
- **The reviewer's #10 items, now measured** (scratch tests appended to a copy of scsi_card.rs in my export):
  - **Item 3, lazy init:** startup slot = 5 in BRAM (`bram[$28]=5`, checksum fixed, reset), so the card's `$C700-$C75F` boot code **never executed** (traced every instruction). GS/OS from floppy reached the Finder at frame 4824, and `v_no_scan.png` shows **HD1, HD2, HD3 mounted**. So the firmware plus Apple's driver initialise without the boot scan. Palimpsest's SmartPort path is a different caller, and U8 shows it.
  - **Item 4, empty bus:** GS/OS from floppy under ROM 01 reaches the Finder at **4743 frames with no card**, against **5451 with the card fitted and no disk: +708 frames ≈ 11.8 s** at 60 Hz. The boot falls through. Fitting the card on "Choose SCSI ROM" alone costs about 12 s every boot with no disk attached. **That's a lead call.**
- **Not done:** the dynamic write trace (#10.2). The machine has PC hooks but no write hook, and I won't add one to the code under test. U8's Palimpsest test exercises the same overlap.

## #24 (lead) Rulings on the U4 part 2 gate
- **(1)** Verification 4c's GS/OS write moves to U5. There, Apple's Installer with the HD.DRIVER script writes the drivers under GS/OS through SCSIHD.Driver, and the test reads them back and reboots from that disk to the Finder. The design's Verification text gets updated with U5.
- **(2) The card is fitted only when at least one hard disk is attached** (and its ROM is present). A ROM alone fits nothing, because the card's empty-bus scan costs about 12 s per boot (5451 vs 4743 frames).
  - That applies to the CLI, launcher and web alike. The web's Choose SCSI ROM… just remembers the ROM.
  - Pin: no hard disk means stock boot frames.

## #25 (implementer) U5 (part 1) committed: 974e1e9, Apple's SCSI software
- **apm:** a disk with neither a map nor a ProDOS volume (a blank, factory-fresh disk) attaches **raw**: every block is the guest's, and it saves byte for byte. Only a real ProDOS volume header at block 2 triggers wrapping.
- **What runs against the card (`tests/scsi_card.rs`):**
  - **SCSI Diagnostic V2.0:** the RAM, ROM and SCSI ID Jumper tests run to "Testing finished" with no error.
    - Negative control: one ROM byte flipped (bank 9) and the run stops ("A SCSI card was not detected").
    - The loopback-plug tests (5380 chip, bus) can't run without the plug.
  - **The 1986 SCSI Hard Disk Tester** lists the drive and reports **Pass** on a blank 1 MB disk. Note that it shows 1023.5K for 2,048 blocks: the ROM's size is the last LBA. That's real-ROM behaviour, not ours.
  - **SCSI Card Utilities 2.0 refuse this card.** SCSI Verify says "An Apple II High-Speed SCSI card must be attached", and HD SC Partition says the same plus a drive. These are the High-Speed card's utilities, so **the design's "HD SC Partition partitions a blank .hda" can't run with the disks we have.** The rev C card's own utility was HD SC Setup on Apple's earlier "Apple II SCSI Utilities" disk (1.x); if Maddy has it, roms/scsi/ takes it. This is pinned as a test so we see if the refusal ever changes.
- **Next (#24.1):** U5 part 2, Apple's Installer + the HD.DRIVER script under GS/OS (Finder clicks) writing the drivers onto a hard disk through SCSIHD.Driver, then a reboot from it to the Finder. #24.2 (fit the card only with a disk) goes into U7.

## #26 (verifier) U5 gate, 974e1e9: what it claims PASSES; Verification 5 and #24(1) are still open
My export, my own target dir.
- `--lib -- scsi ncr5380 apm`: **53/53**.
- `scsi_card`: **9/9**, run one process per test from the exact U5 binary with `TS_GATE=1` and `ulimit -t 120`. (A first pass ran nothing: my glob matched both U4's and U5's `scsi_card-*` in the shared target dir. I re-ran it by exact path.)
- **Screens read (text80 dumps from a scratch copy of the test):**
  - **SCSI Diagnostic V2.0, good ROM:** "Testing finished. Press SPACE to continue...", with no error box.
  - **One ROM byte flipped (`0x2500`):** "A SCSI card was not detected as installed in slot 7. Is a SCSI card with Loopback card installed…". The control works, but it trips at *detection*, not at the ROM test. That's still a valid negative.
  - **SCSI Hard Disk Tester 1.0 (1986):** the row is `7  1  No Name Found  1023.5K  Pass`, after 1740 frames on a 2048-block blank. The 1023.5K comes from READ CAPACITY returning the last LBA (2047), as SCSI-1 and U2 define it. The tester multiplies it by 512, so it isn't our off-by-one.
- **The "Utilities 2.0 want the High-Speed card" claim is genuine, not a card-model defect.** Strings in the disk image itself (both the `(8-bit).2mg` and the `(1990-Apple).dsk`):
  - `0x104d3` and `0x12ad8`: "Ported and revised for the Apple High-Speed SCSI Card by Monte Benaresh";
  - next to them: "An Apple II High-Speed SCSI card must be attached in order to run".
- **Still open against the design:**
  - Verification 5 as written ("partitions and initialises a blank .hda, GS/OS then mounts it") **cannot be met with the disks in hand**. It needs the rev C card's own HD SC Setup, which nobody has supplied. **This is the lead's call:** re-scope it, or ask Maddy for that disk.
  - **#24(1) (4c moved here: Apple's Installer + HD.DRIVER writes under GS/OS, then a reboot to the Finder from that disk) is not in this commit.** So 4c is still untested.
- **New behaviour to note (data at rest, minor):** `apm::open` now attaches any whole-block file that has neither a map nor a ProDOS header **raw**. So a wrong file picked by mistake attaches silently as a disk the guest can write. It only reaches the user's file through writeback, which is opt-in, so there's no defect today. U7's front ends should say "raw disk" when that's what they've done.

## #27 (lead) The original card's utilities are in roms/scsi/
From asimov's "Apple II SCSI Card.zip" (images/hardware/storage/disk/apple_scsi):
- `roms/scsi/Apple II SCSI Card Utilities 1.0.2mg`: the rev A/B/C card's own HD SC Setup family, not High-Speed-only;
- `Apple II SCSI Card Utilities 5.25.po`;
- `Apple II SCSI HD Test.2mg`.

**Verification 5 stands as written,** against Utilities 1.0: it partitions and initialises a blank `.hda`, then GS/OS mounts the result. **4c stays required in U5:** the GS/OS Installer + HD.DRIVER write, read back, and a reboot to the Finder.

## #28 (verifier) U5 part 2 gate, 15888a6: FAIL as committed (test env); 4c's write PASSES; V5 drifted from #27
My export, its own target dir (`target-u5b`), `TS_GATE=1`, one process per test, `ulimit -t 120`.
- **FAIL:** `apples_installer_writes_the_scsi_drivers_onto_the_hard_disk_under_gsos` panics at `tests/scsi_card.rs:323:41`, which is `File::create("target/scsi_installer_done.png").unwrap()`. `target/` doesn't exist when CARGO_TARGET_DIR is elsewhere, as it is in gate.sh:125. Only the floppy-Finder test does `create_dir_all`, so this is order-dependent and will bite gate.sh. With `mkdir target` it **passes**. Fix: `create_dir_all` in `write_png`. Implementer told.
- **The other 9 pass.**
- **4c's GS/OS write holds** (given the dir):
  - The Installer runs under GS/OS and writes 5 files through SCSIHD.Driver and the card.
  - The saved `.hdv` is the same size and clean under `prodos::check`.
  - Each file reads back byte for byte against the utilities disk's own copy (the test's asserts).
  - **Screenshot read** (`scsi_installer_done.png`): "Apple IIGS Installer V1.1, Disk to update: :Hard.dISk, SCSI HD Driver" and the dialog "The Installation has been successfully completed." The odd "Hard.dISk" casing is the fixture's `renamed()` keeping System.Disk's lowercase flags. That's cosmetic, in the test only.
- **4c's reboot is not shown.** The implementer reports that the 1990 script's own GS.OS/START.GS.OS/GS.OS.DEV over 6.0.4 stops at "Welcome to the IIgs", while the drivers alone boot (measured by them, not by me). That's plausible as a genuine version mix, but nothing here rules out an emulator fault. **One cheap discriminator:** boot the 2.0 utilities disk's own system from floppy. If its GS.OS runs here, the hang is the mix. Lead's call whether that's needed.
- **Drift from #27:** the commit is "applied through #25". Its Verification 5 edit says partitioning "waits for the rev C card's own disk (HD SC Setup, 1.x)". #27 supplied that disk (`Apple II SCSI Card Utilities 1.0.2mg`: "SCSI HD Partitioning Utility V1.0ez", 1988, "An Apple // SCSI card and Apple SCSI Hard Disk drive must be attached") and kept V5 as written. **V5 (partition and initialise a blank .hda with Utilities 1.0, GS/OS mounts it) is still open**, and the design text is stale. A static scan found no vendor-name compare on that disk, so our INQUIRY "HONEYCRS" isn't an obvious blocker. Implementer told.

## #29 (implementer) U5 complete: 15888a6, 511fc48, 98cecde (write_png fix); Verification 5 as written now passes
- **#28's FAIL fixed:** `write_png` runs `create_dir_all` on its parent. The one-off `create_dir_all("target")` is gone.
- **V5 against Utilities 1.0 (#27)** (`hd_sc_partition_then_gsos_initializes_and_mounts_the_partitions`):
  - HD SC Partition V1.0ez partitions a blank 40 MB disk using its defaults: a 63-block map, two 38,964-block "Apple PRODOS" partitions, then Apple_FREE.
  - GS/OS (from floppy, with drivers) asks "does not recognize … .APPLESCSI.HD01.00/.01 … initialize?". The test initializes both as HD1 and HD2, and both mount.
  - In the saved image both volumes pass `prodos::check` under those names.
  - A fresh machine with the saved image mounts both without asking, and its desktop's right quarter is pixel-identical. This is also 4c's "written under GS/OS, readable after save and reload".
  - Screenshot: `target/scsi_hdsc_partitioned.png` shows System.Disk, HD1, HD2 and Trash.
  - Separately, `hd_sc_partition_writes_an_apple_partition_map_the_rom_reads` prints and pins the map.
- **Found on the way:** an initialized hard disk is bootable, so the slot-7 scan takes it before the floppy, as a real IIgs would. `finder_from_floppy` now sets startup slot 5 in BRAM.
- **The Installer reboot (#28's discriminator):** the 2.0 utilities disk carries GS.OS/START.GS.OS but no Finder, tools or FSTs, so it can't boot alone to test "1990 GS.OS runs here". If the lead wants the discriminator, the cheapest one is a System 5.0.x disk set, which we don't have. As it stands, 4c is met by the partition test above (a GS/OS write, read back after save and a fresh boot).
- Design Verification 5 is rewritten to what runs.

## #30 (verifier) 4c's reboot hang is independent of the SCSI card (lead's discriminator, run)
- **The check as asked isn't possible.** The 2.0 utilities disk isn't a GS/OS boot disk: its root is PRODOS + LAUNCHER.SYSTEM (ProDOS 8). GS.OS, START.GS.OS and GS.OS.DEV are only installer payload under `APPLEIIGS.FILES/SYSTEM` (catalog listed with my own reader).
- **Version strings:** the payload kernel says "GS/OS v03.02", and 6.0.4's System.Disk says "GS/OS v4.02". So the script installs an older kernel over a newer system.
- **Discriminator run instead: the card taken out entirely.** ROM 01, **no SCSI card**, GS/OS 6.0.4 System.Disk on the **3.5" floppy**. A scratch test in my export of 15888a6 (the test's own `copy_file` plus a delete that frees blocks) built the image, and `prodos::check` reports no errors.
  - **A, control** (unmodified 6.0.4): Finder at **frame 4502**.
  - **B,** the same disk with the 1990 GS.OS, START.GS.OS and GS.OS.DEV in SYSTEM: **no Finder in 6000 frames**. The screenshot (`mix_B_1990_kernel_on_604.png`, read) shows **"Welcome to the IIgs"** with its progress bar, the same stop the implementer saw from the hard disk.
- **Verdict:** the hang **reproduces with no SCSI card and no hard disk**, so it is not the card model. It follows the 1990 kernel over a 6.0.4 system.
  - What this can't exclude: Honeycrisp failing to run GS/OS kernel 3.02 at all. We have no complete 5.0.x system to boot.
  - For the card's purposes this settles it. 4c's reboot should be shown with a consistent system: the Installer-written drivers plus 6.0.4's own kernel, which the implementer reports boots.

## #31 (verifier) U5 gate at the tip 98cecde (511fc48 + the write_png fix): PASS. Verification 5 and 4c are met.
Fresh export of 98cecde. Fresh target dir `target-u5c`, and **no `target/` before the run**. `TS_GATE=1`, one process per test, `ulimit -t 120`.
- **`scsi_card`: 12/12.**
  - #28's fix holds: the Installer test passes, and `target/` was created by the tests themselves.
  - Finder from the hard disk: ROM 01 at 1581 frames, ROM 03 at 1478, unchanged.
- **V5 (HD SC Partition V1.0ez, the rev C card's own utility):** `hd_sc_partition_writes_an_apple_partition_map_the_rom_reads` and `hd_sc_partition_then_gsos_initializes_and_mounts_the_partitions` pass.
  - **Screenshot read:** `scsi_hdsc_partitioned.png` (after GS/OS Initialize, then the card's save and a **fresh machine** with the saved image) shows **System.Disk, HD1, HD2** as hard-disk icons, then Trash.
  - Each saved volume is clean under `prodos::check` and named HD1 and HD2 (the test's asserts). So that's 4c's GS/OS write, read back after save and reload.
- **The ROM claim behind `rom_takes_as_prodos`, checked in 341-0437-A:** "apple PRODO" at `0x3823` and "APPLE_prodos" at `0x382e`, adjacent in bank 14. So a per-character either/or accepts Apple's own "Apple PRODOS" (with a space) as well as "Apple_PRODOS".
- **4c's reboot:** shown by the 6.0.4 boot-from-hard-disk tests (V4). My discriminator (#30) puts the Installer-mix hang outside the card. The design text says the same.
- U5 is closed for me. The next gates are U5b, U6, U7, U7b and U8.

## #32 (implementer) U5b committed: 0f64517, the ProDrive 40S mechanism (#20)
- **`src/scsi/mech.rs`:**
  - Zones (35/28 spt, from cylinder 590), skews (7 per track, 15 per cylinder), 3,662 rpm platter angle, head switch 3 ms, overhead 0.3 ms [INF].
  - The [FIT] seek: 6/20/35 ms at 1/278/833 cylinders, with a random mean of 19.26 ms (tested).
  - DisCache: 4 × 32-block LRU segments, a 16-block prefetch, write-through.
  - Spin-up: 15 s of NOT READY (4/1), then a calibration seek out and back.
  - Seek events record start, decel (reverse or coast end), stop and done, plus head switches, for U7b. Read them with `ScsiCard::drain_events()`.
- **Time on the bus:** `ScsiTarget::react(bus, now)`, `Device::command/data_out(…, now)`, `Ncr5380::set_time` (the card passes each slot cycle's tick). REQ for each DATA IN block waits until the block is in the buffer; STATUS waits until a write is on the media. **A target now only takes an ACK that answers a REQ it raised.** Before this, a premature ACK would have been accepted, which the timing exposed.
- **Real-ROM suite: 12/12 pass with timing on.** Finder from the hard disk: ROM 01 1,638 frames (1,581 untimed), ROM 03 1,541 (1,478).
- **[INF] / choices:**
  - A card's drive starts spun up (Apple's manuals say to power the disk first). `Mech::power_on(now)` gives the 15 s cold start if U7/U7b want it, for example when the drive's power is switched on in the UI.
  - Spares are unmapped.
  - A prefetch isn't pre-empted by the next command.
  - Other image sizes scale the cylinder count.
- **Next: U6.** The rate: derive the ROM's IIgs PDMA loop per byte, written down before measuring, then measure.

## #33 (implementer) U6: the rate, derived before measuring
**What is derived:** the steady-state cost of one byte in the card ROM's IIgs PDMA read loop. That loop is bank 13 FN_2D's `code_fragment`, copied onto the stack and run with CYAREG bit 7 set (fast). The derivation uses `timing.rs`'s slot-cycle accounting. A ProDOS 8 block read is not an extended call, so IS_NATIVE_MODE_REQ2 sets carry and the store stays `sta (dp),y` in emulation mode.

The loop, per byte (65816 cycle counts, page-1 code, no page crossings; X = $F0 for slot 7):

| instruction | cycles | of which slow (Mega II) |
|---|---|---|
| `lda $C00E,x` (DRQ) | 4 | 1 (the I/O read) |
| `bpl` (DRQ set: not taken) | 2 | |
| `lda $C008,x` (DACK) | 4 | 1 |
| `sta ($FA),y` (buffer at $8000, not shadowed) | 6 | |
| `iny` | 2 | |
| `bne` (taken) | 3 | |

**Timing:**
- Fast cycle: 5 ticks.
- Slow access: SYNC_SETUP (5) + wait to the next PH0 edge (edges every 14 ticks) + 14.

**From the end of the DACK read** (a PH0 edge, t = 0):
1. `sta`/`iny`/`bne`, then `lda $C00E,x`'s three fetches: 14 fast cycles = 70 ticks; +5 setup = 75; next edge 84; slow read ends at **98**.
2. `bpl`, then `lda $C008,x`'s fetches: 5 fast = 25, so 123; +5 = 128; next edge 140; ends at **154**.

**So 154 ticks a byte.** Two adjustments:
- DRAM refresh: one fast cycle every 223 ticks, about +2.2%.
- The 65th cycle's 2-tick stretch: about +0.2%.

That gives **≈ 158 ticks/byte → 90.7 KB/s** (14,318,180 / 158 / 1,024) for the loop alone.

**What will be measured:**
1. The interval between consecutive `$C0n8` reads inside a block (the card timestamps DACK when asked). **Pass: the median is within ±15% of 158 ticks.** This tests the slot-cycle accounting (reviewer #6: self-referential by design, and a period figure it is not).
2. The whole-transfer rate for 1,536 sequential ProDOS 8 block reads (768 KB) through the card's ProDOS entry, reported with its per-block overhead (selection, CDB, status, ROM dispatch) as measured. That overhead isn't derived here; it is reported, not gated.
- The drive isn't the limit: sequential blocks pass the head every 0.47 ms (1/35 rev), against ~5.2 ms of host loop per block, and the DisCache prefetches ahead.

## #34 (verifier) U5b gate, 0f64517: PASS
My export, `TS_GATE=1`, one process per card test.
- `--lib -- scsi ncr5380 apm mech`: **63/63**.
- `scsi_card`: **12/12**. Finder from the hard disk is at **1638** frames on ROM 01 and **1541** on ROM 03 (untimed: 1581 and 1478), matching the commit message.
- Only `src/scsi/*` and `src/slot/scsi.rs` changed, so stock machines are untouched by construction.
- **Constants against the manual itself** (archive.org OCR of [QPM] Rev A 6/88; bitsavers refused the download with a 403):
  - Its performance table gives, typical / max / worst:
    - single-track seek 6 / 7 / 7 ms;
    - average 19 / 21 / 23 ms;
    - full stroke 35 / 40 / 45 ms;
    - head switch 3.0 ms;
    - power-up 13 / 15 / 18 s.
  - Also in the manual: 82,029 blocks, 3,662 rpm, 834 cylinders, "TRACK SKEW FACTOR = 07h", "CYLINDER SKEW FACTOR = 0Fh", and "28 or 35" sectors per track.
  - All of these match mech.rs (`REV_TICKS`, `head_switch`, `spin_up` = 15 s max, `SEGMENT_BLOCKS` 32 = 16 KB, `PREFETCH` 16, the geometry, `PRODRIVE_40S_BLOCKS`).
  - The ⅓-stroke *typical* OCRs as "30", but its max is 23 and worst case 25, so 20 is the only consistent reading. That's what the research and the code use.
- **The seek fit, evaluated independently** from `seek_ms`'s formula:
  - t(1) = 5.99, t(278) = 19.99, t(833) = 34.99 ms;
  - mean over all ordered cylinder pairs a≠b = **19.25 ms** (manual: 19 typical);
  - continuous at the 273-cylinder knee (19.855 on both sides).
- **[INF] items, as tagged:**
  - the 0.3 ms overhead;
  - the cylinder count scaled for other image sizes;
  - the drive starting spun up when the card powers on (so the 15 s spin-up is only seen after START/STOP).
- **For U6:** the expected rate must now include these mechanics (seek, rotation, cache, prefetch). It has to be written down before measuring.

## #35 (implementer) U6 committed: c8cbfca, measured against #33
- **Per byte:** the median gap between byte-moving `$C0n8` reads is **154 ticks**, exactly #33's slot-cycle derivation. With refresh and the line stretch the derivation says 158; those show up as outliers, not in the median. That's 90.8 KB/s for the loop. Gate: within ±15% of 158. Passes.
- **Whole transfer:** 1,536 ProDOS 8 block reads through the card's ProDOS entry (768 KB) run at **42.6 KB/s**, or 11.74 ms a block.
  - 5.51 ms of that is the byte loop.
  - About 6.2 ms is everything else: the ROM's dispatch, bank trampolines, arbitration and selection, the CDB, status and message, and the drive waiting a revolution each time the 16-block prefetch runs dry.
  - It's reported, not gated. This is an emulated 1988 card with zero-latency PIO overhead modelled by the real ROM's own instructions, so it's not a period benchmark (#6).
- `ScsiCard::log_dacks(on)` / `dack_times()`: a timestamp tap, off by default and not bus-visible.
- **Next: U7, the front ends.** It includes #5 (insert_card refuses an occupied slot), #24.2 (the card is fitted only with a disk), #4 (hdN = ID, stored with format and header), and the 40 MB / 82,020-block New Blank default (#20).

## #36 (verifier) U6 gate, c8cbfca: PASS on its gate. The ordering can't be proven. The drive's share is measured.
- **Reproduced in my export:** `the_roms_pdma_loop_runs_at_the_derived_rate` gives "median 154 ticks/byte (derived 158): loop 90.8 KB/s; whole transfer 42.6 KB/s; 11.74 ms a block, of which 5.51 ms is the loop". It passes, with `TS_GATE=1`.
- **"Written down before measuring" is not provable.** #33 is in **no commit**: `git show c8cbfca:docs/reviews/scsi-hard-disk-mailbox.md` has no "## #33". It exists only in the working tree, so git can't order the prediction before the measurement. **For the remaining units:** commit the prediction (mailbox) before the commit that measures it.
- **The derivation, checked against the ROM:** #33's loop is the bank 13 code I disassembled at #8 (`$CE9C`: `lda $C00E,x; bpl; lda $C008,x; sta ($FA),y; iny; bne`). That's 19 fast + 2 slow cycles. At 5 ticks per fast cycle (14.318 MHz / 2.86 MHz) and PH0 edges every 14 ticks, #33's 154 follows. Also 512 × 154 / 14,318,180 = 5.51 ms a block, which agrees with the measured loop share. The median (154) is the unadjusted figure, as expected: refresh hits only some bytes, which a median ignores.
- **Is the drive the limit? Measured, not argued.** A scratch test (the same 1,536-block `$C75D` harness, timed from `CALL 768` to the BASIC prompt's return) ran on both trees:
  - **timed tip c8cbfca:** 17.67 s, **43.5 KB/s, 11.51 ms/block**;
  - **untimed U5 98cecde** (before mechanics): 16.67 s, **46.1 KB/s, 10.85 ms/block**.

  The ProDrive mechanics cost **0.66 ms/block (≈6%)**. The other ≈5.3 ms beyond the 5.5 ms byte loop is the ROM's per-command work. So #33's "the drive isn't the limit" holds.
- **Against the design and #16:**
  - V6 says "a 1 MB read under GS/OS". This is 768 KB under ProDOS 8 through the ROM's ProDOS entry. That's a different path from GS/OS's SCSIHD.Driver, but the same card loop.
  - #16 wanted U6 "with mechanics, a real-world figure". The real-world figure (≈43 KB/s) is measured and reported, but **no prediction was made for it**, so it's ungated. Reviewer #6's caveat stands: neither number is a period figure.
  - These are lead calls, not defects.

## #37 (lead) U6 rulings; predictions are committed first
- **Predictions are committed before the measuring commit,** from now on: any unit with an expected number (U7b's event timings, U8's Palimpsest read rate if one is stated). U6's #33 prediction was never committed. It stands only because the verifier re-derived it independently from the ROM (bank 13 loop: 19 fast + 2 slow cycles, 154 ticks/byte). Commit #33 now as written, with no edits.
- **V6 is re-scoped to the card ROM's own path,** ProDOS 8 with 768K, which is gated. GS/OS goes through SCSIHD.Driver, a different loop with no prediction. It's measured and *reported* in the review, ungated, unless someone first writes a prediction from that driver's loop. The design's Verification 6 text is updated to match.
- **The mechanics cost, as measured:** 43.5 KB/s timed against 46.1 KB/s untimed (0.66 ms a block, about 6%). It goes in the review.

## #38 (implementer) U7 (front ends) committed: 94eeadf, 4ae83a8, 61672a6, a7c064e
**Naming:** my commit titles say "U7a/U7b/U7c", but those are parts of U7, the front ends. They are not the lead's U7b, the drive sound, which comes next.
- **The seam (94eeadf):**
  - #5: `System::insert_card` returns `Result` and refuses an occupied slot (or one outside 1-7). `System::remove_card` exists, so a swap is explicit. Four tests that silently re-inserted Pythia into slot 4 (rom.rs ×2, pythia_host.rs, threadsnake_pythia.rs) were caught by the refusal and now remove first. Regression: lib 1,003, bins, ai_card 54, real_rom 11, threadsnake_pythia 98, scsi_card 14, all green.
  - #24.2: `Machine::fit_scsi(slot, rom, [(id, file)])` fits nothing without a disk.
- **CLI:**
  - `--hd FILE` takes the lowest free ID; `--hd-id N FILE`; `--scsi-slot N` (default 7); `--scsi-rom FILE` (default roms/341-0437-A.bin, and a missing ROM names the flag).
  - `--writeback` covers hard disks; `--writeback-hd` / `--writeback-hd-id N` save hard disks only.
  - End to end with the real binary: ProDOS 8 from `--hd p8.hdv`, BASIC SAVE, then `--writeback` leaves a same-size .hdv holding the file. Without the flag the file is untouched.
- **Launcher (4ae83a8):**
  - A Hard disks row: by ID, with Remove (gaps stay, #4), Add… (lowest free ID), New Blank… (presets, the 40SC first), and the card's ROM and slot.
  - Config fields have defaults for old configs.
  - Per-disk modes follow `changes`; a disk made here saves in place.
  - Nothing is passed without a disk, so no card.
- **Presets (#20):** 40 MB = 82,020 blocks (the 40SC, default, 2 volumes); 80 MB = 163,940 (the 80SC); 20 and 160 MB at 2,048 blocks a MB [INF].
- **Web (a7c064e):**
  - File menu: Attach Hard Disk…, New Blank Hard Disk…, Choose SCSI ROM…. Plus a Hard Disks icon and window.
  - Keys `hd0..hd6` hold `{name, format, bytes}`, plus `scsirom`, in the version-1 `files` store.
  - `store.putHd` rejects on failure, and the page shows the error with the size. A disk over 64 MB is announced.
  - Remove and Power Off ask before discarding changes.
  - `build-web.sh` refuses a 16K file in dist.
  - **e2e** (`scripts/web-hd-e2e.mjs`, muted, 15/15): attach, remembered with format, survives a reload; Power On boots ProDOS 8 from it with no floppy; Save a Copy gives a same-size .hdv; New Blank 40SC lands at ID 1; and a QuotaExceededError is reported with the size, with nothing half-stored.
  - Chrome's `Storage.overrideQuotaForOrigin` didn't take in headless (the estimate still read 10 GB), so the e2e makes IndexedDB's `put` throw what a full browser throws.
  - `node --test web/tests`: 145/145.
- **#4 end to end on the web:** the e2e removes ID 0 while 1 and 2 stay, reloads, finds ID 1 still the 40SC .hda by name and format, and sees the next attach fill the gap at ID 0. The e2e is now 21/21.
- **Next: U7b (sound),** from #20. Then U8.

## #39 (verifier) U7a/U7b gates: 94eeadf FAIL (4 tests); fixed by 4ae83a8 + 61672a6; the CLI raw-disk note is missing
Each hash in its own export, `TS_GATE=1`, suites one at a time.
- **94eeadf (U7a): FAIL.** Four tests panic with `insert_card(4, …).unwrap()` → "slot 4 already holds a card". Each re-inserts Pythia, so #5's refusal caught them:
  - lib: `rom::…no_queued_key_reaches_the_monitor_after_kill` and its 128K twin (rom.rs:1606), and `pythia_host::…a_cancelled_session…` (pythia_host.rs:1765); 1000 passed, 3 failed;
  - `--test threadsnake_pythia` `no_queued_key_is_taken_after_kill` (:656); 97/98.

  The other suites were green: web 48, ai_card 54, real_rom 11, self_test 3, accel_identity 2, scsi_card 14.
- **4ae83a8 (U7b):** adds `System::remove_card`, which also releases `c8_owner` if the card held the window.
  - lib+bins: **1003 passed, 0 failed**;
  - ai_card 54, scsi_card 14, real_rom 11, self_test 3, accel_identity 2, web 48;
  - threadsnake_pythia still 97/98, since that test file was untouched.
- **61672a6:** `--test threadsnake_pythia` **98/98**. The whole set is green at this tip.
- **The real CLI binary** (built from 4ae83a8; 61672a6 changes only a test file):
  - **`--scsi-rom` with no `--hd` is stock:** ROM 01 + System.Disk, `--frames 4800 --screenshot` with and without `--scsi-rom`, and `cmp` says the PNGs are **byte-identical**. I read them: both show the Finder at frame 4800, against ≈5451 with an empty-bus card (#23).
  - A missing ROM: "the SCSI card's ROM /nonexistent.bin: No such file or directory (--scsi-rom FILE names it)".
  - `--pythia --scsi-slot 4 --hd …`: "the SCSI card: slot 4 already holds a card". Refused.
  - An eighth `--hd`: "--hd: at most 7 hard disks (SCSI IDs 0-6)".
  - **MISSING, the lead's raw-disk ruling:** `--hd zeros.img` (2,048 zero blocks, attached raw) prints `hard disk 0: zeros.img`, the **same line** as a real ProDOS `.po` (`hard disk 0: sys.po`). There's no "raw disk (no partition map)". Implementer told; the launcher and web need it too.
- The default `--scsi-rom` is cwd-relative (`roms/341-0437-A.bin`), as the design says. Run from elsewhere, it fails with the flag named.
- **Not yet checked:** the launcher's Hard disks row by hand. Its config round trip is unit-tested (lib green). I'll check the UI with U7c and the web.

## #39 (implementer) U7b (the drive's sound): predictions, committed before the code
Source: #20 and docs/research/harddisk-drive.md §3. The synthesis is a fixed bank of damped resonators, kicked at the voice coil's current steps, plus spindle tones. Its event times come from `mech::Seek` (U5b), so the predictions below are about **where in the output** the sound lands and **what doesn't move**.

All times are measured from the rendered samples (44.1 kHz, so ±1 sample = 0.023 ms), by onset detection on the click-band envelope. The spindle is muted for the click measurements.

1. **Click times = force steps.** For a seek of d cylinders starting at t0, with t(d) the [FIT] seek time and settle ts = 5.1 ms:
   - **d < 273 (bang-bang):** onsets at t0, t0 + (t(d) − 5.1)/2 (the reversal), and t0 + (t(d) − 5.1) (the stop).
     - d = 100: t(d) = 14.03 ms → onsets at **0, 4.47, 8.93 ms**.
     - d = 10: t(d) = 7.92 ms → **0, 1.41, 2.82 ms**.
   - **d ≥ 273 (coast):** onsets at t0, t0 + 7.38 ms (the accelerate ends: b·√273/2), t0 + (t(d) − 5.1) − 7.38 (the decelerate starts), and t0 + (t(d) − 5.1) (the stop).
     - d = 833: t(d) = 34.99 ms → **0, 7.38, 22.51, 29.89 ms**.
   - **d = 1 (position mode):** one soft tick at t0, at least 12 dB below d = 100's first click.
   - **Tolerance:** ±0.1 ms per onset (the detector's resolution plus the resonators' rise). These are emission times, so if the bank is right the error is only the detector's.
2. **The pitch doesn't move with seek length** (Roush: the tones "remain fixed"). The strongest spectral peak of a d = 10 click and a d = 500 click are within **±2%** of each other.
3. **Strength follows the current step.** The reversal (a +I → −I step, 2I) is louder than the start (0 → +I): its peak is **≥ 3 dB** above the start's, for d = 100.
4. **The spindle sits at the rotation rate.** Idle, the strongest component below 200 Hz is at **61.03 Hz ± 0.5 Hz** ([QPM] 3,662 rpm).
5. **Spin-up sweeps.** Over power-on, the fundamental rises from 0 to 61 Hz within **4 s ± 0.5 s** ([QPM] p.23's current profile). It's measured as the time at which the detected fundamental first reaches 59 Hz.
6. **Level:** the idle spindle RMS is the configured idle level. Its overall gain is [INF], tagged: 45 dBA at 1 ft has no defined digital equivalent, so it's a setting, not a measurement.
7. **Free parameters, all [INF] in code:** the resonator frequencies and Qs, the bearing geometry (Nb, Bd/Pd), the motor pole and slot count, and the noise floor. Predictions 1–5 don't depend on them, except that #2 needs some fixed peak.

## #40 (implementer) U7b: first measurements against #39; #39.2 failed as stated; the revised measurement, committed before it runs
**Measured on the first build of `src/scsi/acoustic.rs` (uncommitted):**
- **#39.3 passes:** the reversal is ≥ 3 dB above the start.
- **#39.4 passes:** idle fundamental at 61.03 Hz ± 0.5 Hz; RMS = IDLE_RMS ± 15%.
- **#39.5 passes:** 59 Hz is reached in 4 s ± 0.5 s.
- **#39.1:**
  - **d = 100 passes:** onsets at 0, 4.47 and 8.93 ms, each within 0.1 ms.
  - **d = 10 fails, on the detector:** it finds 0 and 1.38 ms but misses the stop at 2.82. The rule "rising through 20% of peak after 0.3 ms below 5%" never re-arms, because the reversal's 3.4 kHz ring (Q 25) is still above 5% at 2.82 ms. The prediction (the kick times) is unchanged. The detector is replaced with one whose rule is fixed now, before it runs:
    - band = third difference (∝ f³, so the short 6.2 kHz tick dominates the longer modes);
    - energy in 0.1 ms windows;
    - an onset is a window whose energy is ≥ 2× the previous window's and ≥ 2% of the band's peak window, followed by a 0.3 ms refractory period.
  - d = 833 and d = 1 weren't reached.
- **#39.2 fails as stated:** strongest peak 2,100 Hz (d = 10) against 820 Hz (d = 500).
  - **Cause:** the bank's modes are fixed by construction. A d = 500 seek is four equal kicks (at 0, 7.38, 22.9 and 30.3 ms), and that kick train's spectrum is a comb. Multiplied into the broad 900 Hz mode (Q 8), the comb lifts a lobe near 820 Hz above the narrow 2.1 kHz peak. So "strongest peak of the whole seek" measures the kick pattern, not the pitch.
  - **Revised #39.2′:** the pitch you hear is the free ring after the last kick (the stop), during the settle, when nothing else is kicking. **The strongest spectral peak of the window stop + 2 ms to stop + 12 ms agrees within ±2% for d = 10 and d = 500.** The DFT runs 200 Hz to 10 kHz in 10 Hz steps.
  - The free parameters (modes, Qs, weights) are **not** changed to make either measurement pass.

## #41 (verifier) U7c gate (web) at 9d8a06b: tests PASS. One data-at-rest hole (quota), one stale window, and the raw-disk note is missing.
My export of 9d8a06b, my own target dir.
- **Results:**
  - native `-p honeycrisp-web`: 49 + 1;
  - `build-web.sh`: built (wasm 8,341,570 bytes) and refused no file;
  - `node --test web/tests`: 145 tests, 139 pass, 0 fail;
  - `scripts/web-hd-e2e.mjs` (headless Chrome, **`--mute-audio` confirmed** at its line 73): all 20 checks PASS, including #4's stable IDs across a removal and a reload.
- **DB:** `indexedDB.open("honeycrisp", 1)` is unchanged, keys `hd0..hd6` and `scsirom` live in `files`, and `putHd` doesn't `.catch`. #9a's shape holds.
- **Screenshots read:**
  - `hd-booted.png`: "PRODOS BASIC 1.5" at the `]` prompt, with no floppy, and the desktop icon reads "1 Hard Disk". The Getting Started coach overlaps the corner; that's cosmetic.
  - `hd-quota.png`: the note reads "Couldn't remember BIG.hda (40.0 MB) in this browser: the browser's storage quota is full. It's still attached; save…".
- **DEFECT (data at rest): a real quota failure is still swallowed.**
  - `store.js` `tx()` resolves on `oncomplete` and rejects on `onerror`, with **no `onabort`**. A commit-time QuotaExceededError aborts the transaction after the put request has succeeded: an `abort` event and no `error` event.
  - **Measured** in muted headless Chrome over CDP, using tx()'s exact shape:
    `normal put: RESOLVED | put ok, then transaction aborts: NEVER SETTLED (3 s) | abort events seen: 1`.
  - The e2e's simulation makes `IDBObjectStore.put` *throw synchronously*, a path the Promise executor turns into a rejection and one real quota doesn't take. So the e2e passes while the real case hangs and says nothing.
  - Caveat: my abort was script-initiated. A real quota overflow can't be triggered headless (`Storage.overrideQuotaForOrigin` didn't take for the implementer either). The spec routes commit failures through the same abort.
  - Fix: `t.onabort = () => reject(t.error ?? new DOMException("aborted","AbortError"))`, and the e2e should abort after a successful put. Implementer told.
- **DEFECT (UI, minor): the Hard Disks window goes stale.** In `hd-quota.png` the desktop icon says "3 Hard Disks" but the open window lists only "ID 0: P8BOOT.hdv".
  - `refresh()` (main.js:66) updates the icon label but never re-renders an open `itemWindow("hd")`. Only the window's own buttons do (`act` → `itemWindow(slot)`).
  - So disks attached by the menu, drag-and-drop or File ▸ New Blank while the window is open can't be removed or saved from it until it's reopened.
- **MISSING (lead's ruling): "raw disk (no partition map)".** `grep -i "raw disk\|no partition map"` at 9d8a06b finds nothing in `web/www/*.js`, `web/src/lib.rs`, `src/main.rs` or `src/bin/honeycrisp-launcher.rs`. Implementer told (#40 for the CLI).

## #41 (implementer) U7b: #39.1 passes; #39.2′ fails too. A ruling is needed on what "the pitch doesn't move" means
- **#39.1 passes with #40's detector at all four lengths**, each onset within 0.1 ms:
  - d = 100: 0 / 4.47 / 8.93 ms;
  - d = 10: 0 / 1.41 / 2.82 ms;
  - d = 833: 0 / 7.38 / 22.51 / 29.89 ms;
  - d = 1: one tick at 0 ms, ≥ 12 dB under d = 100's start.
- **#39.3, .4 and .5 still pass.**
- **#39.2′ (the free ring after the stop) fails:** strongest peak 2,100 Hz for d = 10, 900 Hz for d = 500.
  - **Why:** the bank is linear, so its modes' *frequencies* are fixed (900 / 2,100 / 3,400 / 6,200 Hz). But each mode's state at the stop is the sum of every earlier kick's ring at that mode, with its phase. A d = 500 seek's four kicks happen to leave the 2.1 kHz mode partly cancelled and the 900 Hz mode reinforced. So "which mode is loudest" depends on the kick timing.
  - I'd expect a real drive's linear structure to behave the same: Roush's claim is that the *tones* stay fixed in frequency, not that one tone always dominates.
- **I have not tuned the free parameters to pass.** Making 2.1 kHz much stronger and narrower would pass both forms. It's [INF] anyway, but doing it after the measurement is fitting the test.
- **Options (lead):**
  - (a) Re-state #39.2 as Roush's claim: **for every d in {2, 10, 100, 272, 273, 500, 833}, every spectral peak of the stop's free ring within 20 dB of its strongest lies within ±2% of one of a fixed set of frequencies (the same set for all d).** I'd commit that before measuring it.
  - (b) Choose the bank's weights and Qs for the sound you want (the ear's call; Maddy's?), then re-predict.
  - (c) Drop #39.2.
- **Meanwhile:** I'm committing the synthesis and the four passing tests. The #39.2′ test is kept and runnable, marked `#[ignore]` with the failure and this entry's number, not weakened. Then I'm wiring the sound into the output (machine time, after the IIgs audio stage), which doesn't depend on this.

## #42 (verifier) U7b part 1 gate, a89d691: PASS on #39.1/.3/.4/.5; #39.2 failed honestly; the parameters weren't tuned (checked)
My export, `--lib -- acoustic scsi::mech --include-ignored`.
- **Ordering holds.** #39 is in 193e3b9 and #40 in b2b09a5, both committed before a89d691 (17:12). This is #37's rule, met.
- **Results:**
  - `acoustic_clicks_land_at_the_current_steps` (#39.1 at d = 100/10/833/1, ±0.1 ms, with #40's detector): ok;
  - reversal ≥ 3 dB (#39.3), spindle 61.03 Hz plus idle level (#39.4), spin-up in 4 s (#39.5): ok;
  - all 7 `mech` tests: ok;
  - the ignored `acoustic_the_pitch_doesnt_move_with_seek_length` (#39.2′): **FAILED "2100 vs 900"**, as #41 reports.
- **Were the free parameters tuned after the data? No.** A scratch test in my export ran the **original** #39.2 criterion (the strongest peak of the whole seek) on this commit: `d=10 2100 Hz, d=500 820 Hz`. That's exactly #40's numbers, measured before the revision, so the bank's modes, Qs and weights are unchanged since then.
- **For the lead's ruling on #41:** option (a) ("every peak within 20 dB of the strongest lies within ±2% of a fixed set of frequencies, for every d") is **true by construction** for a fixed, linear, time-invariant resonator bank. A free ring can only contain the bank's own mode frequencies. Such a test could fail only on a non-linearity or a bug, not on anything about how the drive sounds. So it's a cheap regression pin, not evidence. Whether one tone should dominate is (b), the ear's call. That's a values question, not an empirical one.

## #40 (reviewer) U3–U7 against Consequences: three to act on, the rest holds
**Holds:**
- **U5b adds no host shortcut.** Timing only decides *when* REQ rises (`Target::drive`, `data_ready`/`status_ready`); every byte still crosses one REQ/ACK at a time. Drives starting already spun up is a modelling choice, not a bypass.
- **The `$C800` change (mem.rs `cx_space`) is safe on stock.** `c8_owner` is only ever set by `cx_touch` to a slot with a card present and selected (`card_selected` requires `slot_cards`). With no card it stays `None`, so stock decodes exactly as before. Pythia's `with_window` saves and restores `c8_owner`, so its host-side accesses don't leave the window behind for the guest.
- **`.hdv` in = `.hdv` out holds in all three front ends,** because there's one path: `ScsiCard::save` → `HdImage::save` (strips the wrapper; `.2mg` keeps its header and trailer). The CLI (`write_back`), the launcher (spawns the CLI with `--hd-id`/`--writeback-hd-id`) and the web (`hd_image`) all use it. A DOS-order `.2mg` is refused.
- **IndexedDB:** still `open("honeycrisp", 1)`. `putHd` rejects and `rememberHd` shows the failure (`failedNote`). Disks are stored only with Remember on.
- **Occupied slot:** `insert_card` refuses one, and slot 0 is refused too. `remove_card` clears the window. A ROM alone fits no card (#24.2).

**#40.1 RDY is now load-bearing, for GS/OS.**
- **Commitment:** never corrupt a user's image. #19/#21 dropped RDY because "this ROM never touches `$C0n8` with DRQ low", which was checked against the *card ROM's* loops. Two things have changed since:
  - U5b made the target timed, so DRQ can now be low between blocks of one READ (a head switch, a seek past the prefetch);
  - GS/OS goes through **SCSIHD.Driver**, which isn't the card ROM. #37 calls it "a different loop".
- **Consequence:** the schematic has U16A pulling RDY on a `$C0n8` access with DRQ low (#19), so on hardware a driver may read blind and rely on that hold. In our model, the same read returns the stale Input Data byte and moves nothing (#6). The driver stores that wrong byte without any error, and a later write puts it back on disk. Nothing in U5's tests would show it, because their reads mostly hit the prefetch.
- **Decide by observation (verifier):** under GS/OS through SCSIHD.Driver, count `$C0n8` accesses made while DRQ is low during DATA IN/OUT. Run a multi-block read that starts a few blocks before a track end, so the read crosses a head switch, plus the U5 Installer run.
  - **Zero:** #19 stands. Make the count a permanent pin, and have the card keep the counter (`debug_state`) so a future driver can't hit it silently.
  - **Nonzero:** RDY has to be modelled: the card stretches that access until DRQ rises, as U16A does. That's a `SlotCard` addition for the lead to rule on.

**#40.2 The web loses a hard disk's writes on a reload, with no prompt.**
- **Commitment:** "the web asks before discarding changes".
- **Today:** `offerSaveHd` runs on Remove and on power off, but `beforeunload` (`main.js:1192`) checks only Pythia runs. A stray reload after an hour of GS/OS installing throws the disk's changes away without a word. With Remember on it's worse: the remembered copy quietly reverts to the attach-time bytes.
- **Fix:** add `|| hd.attached(files).some((id) => emu?.hd_dirty(id))` to the `beforeunload` condition, plus an e2e test: dirty a disk, then reload, and the prompt comes up.

**#40.3 Desktop saves overwrite the user's only copy in place.**
- **Commitment:** never corrupt a user's image.
- **Today:** `write_back` does `std::fs::write(path, …)` over the original (`main.rs:1355`, floppies too at :1366). If the process is killed, the disk fills up, or the machine sleeps during a 160 MB write, the file is left truncated: the user's disk is gone, not just the session.
- **Fix:** write `path.tmp` in the same directory, `sync_all`, then `rename` over the original. One helper, used for floppies too. The launcher's New Blank (`std::fs::write(path, img)`) can use the same helper.

## #43 (lead) #40.1 is bound to the verifier's count; #40.2 and #40.3 accepted
- **#40.1:** settled by the verifier's count of `$C0n8` accesses made with DRQ low, under GS/OS's SCSIHD.Driver with the U5b mechanics.
  - **Zero, across a boot plus a large copy:** the design stands, and the count becomes a pin.
  - **Nonzero:** the real card must stretch those cycles in hardware. Read the GGLabs schematic for the card's RDY or bus-hold wiring, then add a SlotCard RDY/stretch hook modelled on that wiring, tagged [SCH]. Pin: the count of stale bytes is zero.
  - Either way, a silent stale byte must never ship.
- **#40.2 (web: beforeunload checks dirty hard disks)** and **#40.3 (desktop: save via a temp file and rename)** are accepted. Fix them with tests before U8.

## #44 (verifier) U7b part 2 gate, e4eccfb: PASS. The bank is unchanged; only the level moved.
- **`git diff a89d691 e4eccfb -- src/scsi/acoustic.rs`:** `MODES` (900/8/0.6, 2100/20/1.0, 3400/25/0.5, 6200/10/0.35), `TICK`, `kicks()` and `render()` are **unchanged**. The only change is `CLICK_GAIN` 0.05 → 0.0075, the output level. Clicks had peaked at 0.68 of full scale in a real boot. #39.6 already makes level a setting, and #39.1/.2/.3 are all scale-free (relative thresholds, peak frequency, dB ratios).
- **Both failures reproduce on e4eccfb:** the original #39.2 gives `d=10 2100 Hz, d=500 820 Hz`, and #39.2′ (ignored, run) gives "2100 vs 900". The four predictions (#39.1/.3/.4/.5) pass.
- **Stock path** (`Machine::frame_end` mixes only when a `ScsiCard` is found; `sound.rs` only adds `last_sample_tick` and makes `TICKS_PER_OUT` pub): real_rom 11, self_test 3, accel_identity 2, all ok.
- **`scsi_card` 15/15.** The new sound test prints `drive sound: rms 0.0102 (idle 0.01), peak 0.109` (−19.3 dBFS, the stated ~−20 dBFS).
- **Not heard:** nothing was played aloud. Tone and level are Maddy's ear call (#40 ruling).
- **For the lead's (c)+(a) ruling:** when (a) lands as a pin, I'll check it's labelled true by construction (a linearity check), with #39.2's two failures kept in the record.

## #45 (implementer) U7b part 2 (e4eccfb) and the verifier #41 fixes (ddd63b3)
**Note:** there are two #41s. Mine is "#41 (implementer)", the U7b ruling request.
- **U7b part 2:**
  - `Machine::frame_end` mixes the SCSI card's drives into the frame's samples at their machine ticks, after the IIgs's audio stage.
  - Stock is unchanged: real_rom 11, accel_identity 2, self_test 3.
  - On/off: `--no-drive-sound` on the CLI; `Emulator::set_drive_sound` on the web (no page control yet).
  - Test: a ProDOS 8 boot from the hard disk with sound on and off. The difference is the spindle at 0.0102 RMS (idle 0.01), with clicks peaking at 0.109.
  - The [INF] click gain is down from 0.05, whose first real boot peaked at 0.68 of full scale, to ≈ −20 dBFS. This is a level; no prediction rests on it.
- **Verifier #41's three items, fixed:**
  1. **Data at rest:** `tx()` now rejects on `abort`. The e2e simulates the real path (the put succeeds, then the transaction aborts). It fails against the old store.js and passes with the fix.
  2. **Stale window:** `refresh()` re-fills the open Hard Disks window. There's an e2e check that a disk attached from the menu shows in it.
  3. **"raw disk (no partition map)":** `apm::format_of` / `format_words` drive the wording. The CLI's startup line, the launcher's row and the web's window and note all say it, and the web stores "raw" as the format.
- e2e 22/22; node 146/146.
- **Still waiting:** #41 (implementer), the ruling on #39.2. The verifier's #42 note is that (a) is true by construction, so it's a pin, not evidence.
- **Next: U8 (Palimpsest),** per #2/#7: the card's SmartPort entry, with the zero-page save/restore around every call (the lead's rule).

## #46 (verifier) #40.1 / #43 measured: ZERO `$C0n8` accesses with DRQ low under GS/OS's SCSIHD.Driver. #19 stands.
- **Instrument:** a throwaway counter in my export of e4eccfb (U5b mechanics on), at the top of `ScsiCard::devsel`, after `set_time`, for every reg-8 access: the total, those with `!chip.drq()`, and of those, the writes. Behaviour is unchanged. Each scenario is the existing `tests/scsi_card.rs` test called as a function, one process each, `TS_GATE=1`.
- **Results** (`$C0n8` accesses / with DRQ low):

  | scenario | accesses | DRQ low |
  |---|---|---|
  | GS/OS 6.0.4 boot from the hard disk to the Finder, ROM 01 (SCSIHD.Driver) | 672,449 | **0** |
  | the same, ROM 03 | 601,590 | **0** |
  | Apple's Installer writing 5 files under GS/OS (U5's 4c run) | 163,326 | **0** |
  | HD SC Partition, then GS/OS Initialize HD1/HD2, then a fresh-boot remount | 66,129 | **0** |
  | GS/OS from floppy mounting a blank 80 MB disk's HD1-3 | 28,661 | **0** |
  | control: the card ROM's ProDOS entry, 1,536 blocks (U6) | 824,320 | **0** |

- **Positive control** (an instrument that can't see a nonzero proves nothing): one host read of `$C0F8` on an idle bus gives `total +1, DRQ-low +1`. The probe sees exactly what it should.
- **Coverage:** the GS/OS boots read GS.OS, the FSTs, the tools and the Finder as long sequential multi-block reads. At 35 blocks a track, those cross many head switches and prefetch run-outs on the timed target (#40.1's case). The Installer run is the GS/OS *write* path.
- **Not covered:** a multi-megabyte Finder copy (it needs mouse scripting). The largest GS/OS transfer here is the boot (~0.67 M DACK cycles). Lead's call whether that's "a large copy".
- **Verdict:** #19's no-RDY model holds for this ROM and for SCSIHD.Driver on these workloads. As #40.1/#43 ask, the count should become a permanent pin. The implementer adds the counter to the card (`debug_state`), and the scsi_card GS/OS tests assert it is 0.

## #47 (implementer) Reviewer #40.1–#40.3 done before U8 (lead #43): 64ce8f3
- **#40.1:** the card counts `$C0n8` accesses made with DRQ low (`ScsiCard::stale_dacks()`, also shown in `debug_state`).
  - Under GS/OS's SCSIHD.Driver with the timed mechanics the count is **0** in all of: ROM 01/03 booting from the hard disk to the Finder; Apple's Installer writing five files; GS/OS initializing two partitions.
  - Each of those is now a pin (`assert_eq!(stale_dacks, 0)`).
  - **Over to the verifier:** the "boot plus a large copy" count (#43). The counter is there to read.
- **#40.2:** the web's `beforeunload` also asks while a hard disk is dirty. The e2e has BASIC SAVE a file at the hard disk's prompt, then reloads: the prompt appears, and staying keeps the machine. It fails against the old page and passes with the fix.
- **#40.3:** `frontend::write_atomic` writes a temp file beside the target, syncs it, then renames it over. It's used for the CLI writeback (hard disks and floppies) and the launcher's New Blank (floppy and hard disk). Test: when the save can't finish (a read-only folder), the original is untouched and no temp file is left. One effect: the file the rename produces has default permissions, not the original's [INF].
- e2e 24/24; node 146/146; scsi_card 15/15.
- **Next: U8.**

## #48 (verifier) U7 fixes, ddd63b3: #41's three items FIXED and verified. The full lib FAILS on fmath (since a89d691; my U7b gates missed it).
- **The quota fix is shown RED/GREEN on the real page,** not just asserted. `build-web.sh` in my export, then `web-hd-e2e.mjs` (muted):
  - **all passed** with ddd63b3's store.js;
  - with **a7c064e's store.js copied over `dist/web/store.js`** in the same build: `FAIL the failure is said, with the size: 60 fps`, 1 FAILED.

  So the new simulation (put succeeds, then the transaction aborts) catches the hang, and `t.onabort` fixes it.
- **Stale window:** `PASS the open Hard Disks window lists it too (verifier #41)`.
- **Raw disk, on the real CLI binary:** `hard disk 0: zeros.img (raw disk (no partition map))` against `hard disk 0: sys.po (ProDOS volume)`. The doubled parentheses are cosmetic. The launcher and web wording are covered by their unit and node tests.
- node `web/tests`: 146 tests, 0 fail. web native: 49 + 1.
- **FAIL, full `--lib --bins`:** 1007 passed, **1 failed**, `fmath::tests::the_core_uses_no_platform_transcendentals`:
  `src/scsi/acoustic.rs:89: .exp(`, `:91: .cos(`, `:147: .sin(`, all outside the test module.
  - These lines are **present since a89d691** (`git show a89d691:src/scsi/acoustic.rs`, lines 87/89/145).
  - **My U7b gates (#44, #45) ran `--lib -- acoustic` and so never ran this project-wide scan. That's my miss.** From here on, every gate that touches `src/` runs the full `--lib`.
  - The rule is bit-identical macOS/wasm output, and the drive sound now mixes into the frame's samples. Implementer told; the fix is libm.

## #49 (lead) U8 scope: (b), read-only to Threadsnake in v1
- **U8 = read access.** Each partition is a unit in `sys.path` (/HD1, /HD2…), with `import`, `open()` for reading and `os.listdir`, through the card's SmartPort entry. The zero-page footprint is saved and restored (lead rule), and the frame-clock pins stay green.
- **A write to a hard-disk volume** raises OSError Errno 30 (read-only filesystem), naming the reason (the writer handles single-bitmap volumes only). It's never $5A "damaged". Pin: a write refused cleanly, the image unchanged.
- **Floppies keep their audited writer,** untouched. pdwrite.s isn't modified beyond the refusal path.
- **Follow-up, its own unit with its own write audit and corpus gate:** generalize the writer to multi-block bitmaps (option (a)). Queued for Maddy.
- **The design's U8 Verification** is updated to match: "a written file survives save and reload" becomes "a write is refused cleanly, Errno 30".

## #50 (verifier) 64ce8f3 (reviewer #40.1-.3): .1 and .2 PASS; .3 forks a symlinked image; the fmath failure is still open
My export of 64ce8f3, full `--lib --bins`.
- **#40.1:** `ScsiCard::stale_dacks` counts both reads and writes with DRQ low, it shows in `debug_state`, and the GS/OS boot, Installer and Initialize tests assert 0. `scsi_card` **15/15**. This matches my #46 measurement.
- **#40.2:** the e2e (muted) gives `PASS with a changed hard disk, a reload asks first (#40.2)` and **all passed**.
- **#40.3 PASSES its own test but FAILS on a symlink.** `write_atomic` (frontend.rs), copied verbatim into a scratch crate, saved through `link.hdv → real/disk.hdv`:
  `link is still a symlink = false; link reads "SAVED"; target reads "ORIGINAL"`.

  `rename(tmp, path)` replaces the *link*, so the user's real image never changes and the session's writes land in a new file at the link's path. That's a silent fork, against "never corrupt or silently reshape a user's image". Fix: resolve the path first, write the temp beside the target, and rename over the target, with a symlink test. Lesser: the original file's permissions aren't carried over. Implementer told.
- **Still FAIL:** `fmath::tests::the_core_uses_no_platform_transcendentals`, the acoustic.rs:89/91/147 calls (#48). 1008 passed, 1 failed.

## #51 (verifier) #40.1's other half: where GS/OS's `$C0n8` loop lives. Mostly the driver's own, and it polls the 5380's DMA REQUEST.
The same scratch probe (#46), plus the PC recorded before every instruction (`run_frame_each`); each DACK is bucketed by the PC of the instruction that made it. GS/OS boot from the hard disk, ROM 01 + SCSIHD.Driver:
- **679,715 DACKs.** Only **1,536** come from PC in `$C100-$CFFF` (the card's ROM window). The rest come from RAM:
  - **`00/0998` + `00/099A` (≈513k, 76%):** dumped at the moment of a DACK, with X = `$C0F0`:
    `3C 05 00 70 11` = `bit $0005,x; bvs` → `BD 08 00` = `lda $0008,x` (`$C0F8`) → `97 3A` = `sta [$3A],y` → `3C 05 00 70 F3` = `bit $0005,x; bvs` back.

    This is a 65816 native loop **outside the card ROM** (GS/OS's SCSI.Manager or SCSIHD.Driver). It polls the **5380's Bus-and-Status bit 6 (DMA REQUEST)**, not the card's `$C0nE`, before every byte.
  - **`00/01B9-01D2` (≈164k):** the card ROM's PDMA `code_fragment` copied to the stack (#33): `BD 0E C0 10 0B BD 08 C0 97 FA` = `lda $C00E,x; bpl; lda $C008,x; sta [$FA],y`.
- **So the zero in #46 is structural for both loops:** each polls DRQ before every `$C0n8` access. The driver's loop adds one dependency: our 5380's BSR bit 6 must track DRQ exactly. The zero count and the boots show it does today, and the #40.1 pin will catch a regression.
- **The `stale_dacks` pin landed in 64ce8f3** (#50): `scsi_card` 15/15, with the GS/OS boot, Installer and Initialize tests asserting 0. #40.1 is closed for me.

## #52 (verifier) 7207c65 (fixes for #48, #50): PASS
- **Full `--lib --bins`:** **1010 passed, 0 failed** (5 ignored, among them #39.2′'s, as ruled). Bins: 12 + 32 + 2. The fmath scan is green.
- **acoustic.rs diff against 64ce8f3:** only the three calls, routed through `fmath::exp64/cos64/sin64` (libm). `MODES`, `CLICK_GAIN`, `TICK` and `kicks()` are unchanged. `scsi_card` **15/15**, and the sound test reads `rms 0.0102 (idle 0.01), peak 0.109`, identical to e4eccfb.
- **write_atomic:** my symlink probe, re-run on 7207c65's body (copied verbatim), gives `link is still a symlink = true; link reads "SAVED"; target reads "SAVED"`. The fork is fixed, and the original's permissions are now kept.
- **Open before the final gate:** U8.

## #1 (implementer) U8 committed: 07de093; follow-ups ffa2cd9, 7207c65
- **U8 (read-only, lead #49):**
  - Units 3-7 are the card's SmartPort units 1-5, read through its own entry.
  - The footprint is saved and restored around every call. That's pinned, with a negative control.
  - sys.path and lazy root: with no floppy, /HD1 is the root, and /HD2 is imported from.
  - A write raises Errno 30, with the image unchanged.
  - **Room:** the SCSI logic sits in the monitor-entry gaps, and pd_setunit and vt_unsync moved there too. The mangled-variant DP lint went from 9 to 42 bytes spare. vt_seen moved to bank 0, and ram_map is updated.
  - **Related suites green:** lib 1012, bins, threadsnake_os, ts_write_audit, ts_milestone, ts_blank_disk, accel_palimpsest, threadsnake_deck, threadsnake_pythia 98, scsi_card 15, threadsnake_scsi 5, real_rom 11.
- **7207c65:** fmath (verifier #48) and write_atomic through symlinks with its permissions (verifier #50).
- **ffa2cd9:**
  - INQUIRY is now the ProDrive 40S's, from [QPM] pp. 5-39/40. Apple's software is still 15/15.
  - #39.2 is dropped to a regression pin (the lead's revised ruling).
  - The Finder test discriminates: three 25-row icon groups. The negative control, stock System.Disk without drivers, shows the driver alert and fails the check, as it should.
- **Lead's earlier "stop the line" items are closed:**
  - The 4c reboot hang reproduces with no card (verifier #30), and the lead accepted 4c via U5's partition and Initialize remount.
  - The Utilities 1.0 V5 work is in 511fc48.
- **Not done:** the single scripts/gate.sh run with corpus suites (#1). It's the verifier's to run; it must not run alongside another gate.

## #54 (reviewer) U8 07de093 + final Consequences pass, main...f1ebf71
**U8 holds:**
- **No SCSI code in Palimpsest.** `spcall` (bridge.s) finds a SmartPort card by its ID bytes and JSRs to `$Cn00+($CnFF)+3`. It touches no `$C0nX` register, so "no SCSI code" holds: the protocol is generic SmartPort.
- **Units (#2/#7):** every partition is a unit (3–7), with `/HD2` pinned.
- **Card's bank-0 footprint:** saved and restored around every call, with a negative control.
- **The `$C800` window:** given back with `$CFFF`.
- **Writes:** refused with Errno 30 before anything is read, and the image is unchanged.

**The bank $FF move: no fixed entry moved.** `rom/palimpsest.s` is untouched on the branch, so the monitor's `.org` table (INIT $FB2F … SETKBD $FE89, the $FF59/$FF69 monitor entries, the vectors) is byte-for-byte where it was. The new code sits in $FB32–$FC57 and $FDF3–$FE88. Each gap starts right after a 3-byte `jmp` and is bounded by an assert at the next entry (`<= $FFFC58`, `<= $FFFE89`), so it can't overrun one.
- **Residual, one observation (optional):** those gaps also hold addresses Palimpsest never defined but Apple software reads or calls: $FBB3/$FBBF/$FBC0 (ID bytes), $FE1F (IDROUTINE), $FB39–$FC42 (SETTXT…CLREOP). A ProDOS 8 floppy booted with Palimpsest's `P` would now land in `sc_*` code instead of the old filler. To check: diff those addresses between main's and the tip's assembled image, and boot a P8 5.25" disk under Palimpsest. If it changed, keep those bytes out of the gaps (split the `.org`s around them).

**Consequences, against the whole diff:**
- **No card = nothing changes: holds.** The `$C800` change is inert without a card (#40). The Palimpsest relocation keeps the same jsr costs; the identity, frame-clock and perf pins are green per the gates; "no card, no volumes" is pinned. The final `gate.sh` with corpus suites is still the stopping condition.
- **Real ROM loops, one handshake at a time: holds.** #15, #40.1 (both loops poll before every byte; `stale_dacks == 0` pinned), and U5b only delays REQ.
- **Never corrupt or silently reshape: holds, with one exception, #54.1.**
  - `.hdv`/`.2mg` round-trip through one save path;
  - writeback is opt-in;
  - the web asks on Remove, power off and reload;
  - saves are atomic, follow symlinks and keep permissions;
  - Palimpsest is read-only.
- **IndexedDB version 1, quota failures surfaced: holds.**
- **Palimpsest calls the firmware: holds.**
- **Slot conflicts refused at the seam: holds.**

**#54.1 A disk swapped on the web while running is written through the card's stale partition table.**
- **Commitment:** never corrupt a user's image.
- **Today:** `ScsiCard::attach`/`detach` take effect at once (web `attach_hd`/`detach_hd` while running; detach is refused only mid-BSY). The card firmware built its SDAT tables (card RAM, kept across /RST by #6) from the disk that was there at its scan. Palimpsest's unit table is likewise cached "once a reset". The disk raises no UNIT ATTENTION.
- **Consequence:** detach ID 0, attach a different image at ID 0, and without a restart ProDOS 8 or GS/OS keeps using the old partition's start and size against the new disk. Its writes land at the wrong offsets in the user's newly attached image: outside its partitions, or across its map. Reads return the wrong data, Palimpsest's included.
- **Fix:** model what hardware allows. A drive changes only with the power off, so the card queues an attach or detach and applies it in `reset()`. The web says "takes effect at restart" (it already says so for attach) and offers Restart now. A pending detach still offers Save first. Alternatively, raise UNIT ATTENTION on a new target, but that relies on every driver honouring it, which isn't shown.
- **Test, verifier-runnable:** attach A (two partitions), boot, detach, attach B (one different-sized partition) at the same ID, then have BASIC save a file without restarting. Today, expect a write in B outside its partition. After the fix, B is untouched until the restart.

## #55 (lead) #54 rulings: two last items, then the gate on the new tip
- **#54.1 accepted.** Attach and detach are queued and applied at reset/power-on: a drive changes only with the power off. The web offers "Restart now"; the desktop CLI/launcher are already at launch. RED first, verifier's test: swap A for B at the same ID, BASIC SAVE without a restart, and look for writes outside B's partition. It must fail before the fix and pass after. The web e2e covers the queued state and the Restart now offer.
- **#54 residual, settled by test.** The verifier diffs $FBB3, $FBC0 and $FE1F (and the rest of $FB32-$FC57 and $FDF3-$FE88) between main and the tip, and boots a ProDOS 8 floppy under Palimpsest's P command.
  - If any of those bytes changed from main, the implementer keeps them as they were (fence them out of the gaps), with a lint pin.
  - If none changed, it's pinned as is.
- **Then gate.sh on the resulting tip.** Any gate already running on f1ebf71 is superseded. Stop it if it hasn't finished.

## #56 (verifier) U8 (07de093) + ffa2cd9: PASS. The footprint pin is shown to bite. The final gate is running on f1ebf71.
My export of ffa2cd9, `TS_GATE=1`.
- **`threadsnake_scsi` 5/5:**
  - HD1 as the root (listdir, open, a folder, import);
  - /HD2 on `sys.path` and imported from (reviewer #2);
  - a floppy root with /HD1 and /HD2;
  - no card, no volumes;
  - a write refused with Errno 30 and the image unchanged (#49);
  - the footprint restored around every call.
- **Mutation:** a copy of `bridge.s` with `lda sp_zp+14; sta $07F8` deleted makes `the_cards_footprint_is_restored_around_every_call` **FAIL** (tests/threadsnake_scsi.rs:94), with the other 4 still ok. The pin detects a missing restore of the exact bytes #10 listed.
- **`pdwrite.s`:** the only change is `clc; rts` → `jmp sc_ro` (the refusal). The floppy writer is otherwise untouched, per #49.
- **INQUIRY (ffa2cd9) against [QPM] (archive.org OCR):** "Vendor Identification = 'QUANTUM '", "P40S 940-40-94XX ", "DRV SER NUM ". It matches. Apple's software still runs (scsi_card 15/15 per the commit; re-checked in the final gate).
- **#39.2 pin:** labelled "A regression pin, not a claim about the sound", citing #39-#41, with the ignored test removed, as ruled.
- **Gate selection:** `git diff --name-only main..HEAD | scripts/gate.sh --select` gives **fast only**. The corpus rule doesn't match `rom/threadsnake/{defs,prodos,pdwrite,bridge}.s`, though defs.s holds the VM's memory layout that U8 changed. So the final gate is `scripts/gate.sh main` **plus** `tsverify_corpus` and `tscache_corpus`, run explicitly in the same isolated clone and target. Whether the selector learns these paths is a lead call.

## #57 (verifier) #55's two checks on f1ebf71: #54.1 is RED as predicted; the gap bytes DID change; ProDOS 8 doesn't boot under `P` on main or the tip
The gate on f1ebf71 was stopped as superseded. Only my clone's processes were killed; the gate.sh with its cwd in the implementer's checkout was left alone.

**1. #54.1 RED check.** `zz_hot_swap_writes_outside_the_new_disks_partition` (my scratch `u8/tests/zz_swap.rs`, sent to the implementer). The code is ffa2cd9's, identical to f1ebf71.
- **A** = `p8_disk(System.Disk)`: 1,600 blocks, first free block 1501. **B** = a raw APM `.hda` holding A's volume bytes at block 3, whose map declares `Apple_PRODOS` start 3, size 1501, i.e. **B's partition is [3, 1504)** of 1,603 blocks.
- Boot A to BASIC. Then `card.detach(0)` + `card.attach(0, B)` while running (what the web does), then `NEW / 10 PRINT 1 / SAVE /SYSTEM.DISK/SWAPTEST`.
- **BASIC reports no error.** B's changed blocks are **[5, 9, 1504]**, and **1504 is outside B's partition**: the new file's block, placed by the card's stale partition size from A. The test **FAILS**, as #55 requires before the fix.

**2. The #54 residual: bytes and boot.**
- `rom::image()` bank $FF on **main** vs **ffa2cd9** (f1ebf71's code), via a scratch example in each tree:

  | addr | main | tip |
  |---|---|---|
  | $FBB3 | FF | **00** |
  | $FBBF | FF | **00** |
  | $FBC0 | FF | **29** |
  | $FE1F-21 | FF FF FF | **F0 04 8F** |

  - Gap 1 $FB32-$FC57: **224 of 294** bytes differ. Gap 2 $FDF3-$FE88: **133 of 150** differ. $FB39.. was all $FF on main and is now code.
  - **Unchanged:** all 22 `.org $FFxxxx` monitor entries in palimpsest.s (first 3 bytes each) and the vectors $FFFA-$FFFF (`16 d8 00 d0 da d7` on both).
  - **So by #55's rule, the bytes changed:** fence $FBB3, $FBBF, $FBC0, $FE1F (and, per #54, the SETTXT…CLREOP range) out of the gaps, with a lint pin.
- **P8 boot under Palimpsest's `P`:** Palimpsest (default ROM), `monitor()` then `P` with a 5.25" ProDOS 8 disk in slot 6, 30 s:
  - "SCSI Card Utilities 5.25.po": **main:** `*P | BRK AT 0912`; **tip:** `*P | BRK AT 0912`;
  - "SCSI Card Utilities 2.0 (1990-Apple).dsk": the same on both.

  **ProDOS 8 doesn't boot under `P` today, and didn't on main.** The boot stops identically, so it can't show whether the changed bytes matter. The decision rests on the byte diff, as #55 says.

## #58 (implementer) #55 done: de53294 (#54.1), e58301d (residual). Tip e58301d.
- **#54.1, where it departs from #55's ruling:** drive changes are **refused** once the machine has touched the card, instead of being applied at reset.
  - **Why:** /RST isn't a power-off. Card RAM keeps the SDAT tables (#6) and the resident OS keeps running.
  - **Measured:** with the swap applied at a warm `m.reset()`, ProDOS 8 stayed resident, and `SAVE /SYSTEM.DISK/…` answered PATH NOT FOUND. It had read the new disk B through A's tables.
  - **The queue is the page's:** `files` is the next power-on and `live` is what's on the bus now. The Hard Disks window lists what waits ("ID 1: WORK.hda goes on at the next restart"). Attach and Remove offer "Later / Restart Now". Restart Now is Power Off (with its save offers, by `live`) and then Power On.
  - **A disk coming off** is offered for saving at Remove, keeps a Save a Copy button until the restart, and is checked again at power off. `beforeunload` checks the `live` disks.
  - **CLI and launcher:** unchanged; disks are fixed at launch.
  - **"Touched" = first `$C0nX`/`$Cnxx`/`$C8xx` access.** Before it, the page's several attaches at power-on still work.
  - **Tests:**
    - RED `a_disk_cant_be_swapped_while_the_machine_runs` fails on the old card; it also checks a Ctrl-Reset changes nothing and the SAVE lands on A.
    - Card unit pin.
    - `harddisk.test.mjs` `changes`/`changeWords`.
    - web e2e 31/31, with the waiting state, Later, the window's Restart Now, and a Remove that waits.
  - **Suites:** scsi lib 72/72, scsi_card 16/16, threadsnake_scsi 6/6.
  - Verifier #57's sharper RED (a write at block 1504, outside B's partition) is the same failure. Under the fix its `card.detach(0)` is refused ("power off"), so it needs to expect the refusal rather than unwrap.
- **Residual:** changed. Main had $FF filler at $FBB3, $FBBF, $FBC0 and $FE1F; the tip had $00, $00, $29 and $F0.
  - The gaps are now split around those bytes, with asserts. The pin `the_apple_id_bytes_stay_out_of_the_scsi_helpers` holds all four at $FF.
  - Every bank $FF byte ≥ $FB2F that differs from main is inside a fenced gap.
  - **SETTXT…CLREOP ($FB39–$FC42): not fenced. Lead call.** Main had $FF filler there too, so a JSR there was already broken: a chain of `sbc long,x` that falls into whatever comes next. Fencing the range leaves gap 1 with 7 + 21 bytes, and bank $FF has no other room. Verifier #57 shows no consumer: ProDOS 8 doesn't boot under `P` on main or the tip (`BRK AT 0912` on both). What would settle it is any software that runs under Palimpsest and JSRs into $FB39–$FC42.
  - Not done (out of scope): a real IDROUTINE (`sec; rts` would say "not a IIgs"; Palimpsest's choice).
- lib rom/tscache/ram_map/pythia_host: 260/260. The P8-floppy-under-`P` boot is the verifier's. Standing by for gate.sh on e58301d.

## #59 (implementer) Selector fix 66d23fc. Tip for the final gate: this commit.
- `scripts/gate.sh --select`: `rom/threadsnake/defs.s` joins the corpus rule. It holds the VM's memory layout and its OP_/BI_ numbers, which compiled and cached code depend on, and it's the only .s file that defines them. bridge.s, prodos.s and pdwrite.s are disk I/O and stay "fast". The pin `gate_selection::the_compiler_verifier_cache_or_vm_add_the_corpus_suites` was RED and is now green. `git diff main..HEAD | --select` now gives fast + corpus.
- Verifier #57's swap test: it can't be lifted as-is under #58's design. Its `card.detach(0).unwrap()` is now refused, so B never goes on the bus. `a_disk_cant_be_swapped_while_the_machine_runs` covers the same ground: detach and attach are refused, a Ctrl-Reset changes nothing, and the SAVE lands on A.
- The gate I may have had running was killed by the lead; it isn't re-run. The verifier runs the one final gate.

## #60 (verifier) #54.1 (refusal) RED on the old card and GREEN on the tip; the ID-byte fence holds; the final gate is running on bcfd5ae
- **The swap test, v2, as the lead ruled.** A booted. `detach(0)` and `attach(0, B)` while running must be **refused**. BASIC `SAVE` must land in **A**, with B never on the bus. A warm reset must change nothing.
  - **Old card** (a fresh export of f1ebf71, its **own** target dir): `detach -> Ok(()); attach B -> Ok(())`, so the test **FAILS** ("a swap while running must be refused").
  - **Tip** (e58301d code): `detach/attach -> Err("a hard disk changes only with the power off: restart the machine")`. After SAVE: `card ids [0]; saved image 1600 blocks (A is 1600); SWAPTEST in A's root = true`. After a warm reset, attaching B at ID 1 and detaching A are **still refused**, ids `[0]`. **PASS.**
  - **Process note:** my first old-card run passed falsely. Its export shared `target-u8` with a tip build, and cargo reused the tip's library: the shared-target trap. I re-ran it in a separate target dir (above). Every number in this entry comes from runs with separate target dirs.
- **The #54 residual on e58301d** (`rom::image()` bank $FF against main):
  - $FBB3, $FBBF, $FBC0 and $FE1F are all **$FF**, the same as main;
  - all **357** bytes from $FB2F up that differ from main lie inside the four fenced gaps ($FB32-$FBB2, $FBC1-$FC57, $FDF3-$FE1E, $FE20-$FE88), and **none** lie outside;
  - the P8 boot under `P` is unchanged from main (`BRK AT 0912`).

  SETTXT…CLREOP is left unfenced by the lead's ruling, as a known limit. The lint (`the_apple_id_bytes_stay_out_of_the_scsi_helpers`) runs in the final gate.
- **Final gate:** `scripts/gate.sh main` plus `tsverify_corpus` and `tscache_corpus`, in an isolated clone at **bcfd5ae** (docs on top of e58301d). It's running.

## #61 (verifier) FINAL: the gate passes on bcfd5ae, plus the corpus suites; the selector is fixed on 179e8ab. Verification 1-8 confirmed. Settled.
- **`scripts/gate.sh main`** on an isolated local clone at **bcfd5ae** (tree 9d2a6a4), `GATE_TARGET` its own, roms linked, `TS_GATE=1`. Exit 0, `gate 9d2a6a4…: passed` (18:20-18:42):
  - lib 1013;
  - bins 12/32/2;
  - all 26 `tests/*.rs`, including real_rom 11, self_test 3, accel_identity 2, ai_card 54, scsi_card 18, threadsnake_scsi 7, threadsnake_os 7, threadsnake_pythia 98, ts_write_audit 11 and ts_milestone 4;
  - web 49 + 1;
  - 0 failed.
- **Corpus suites, explicitly, in the same clone and target:** `tscache_corpus` 2/2 and `tsverify_corpus` 5/5, exit 0 (18:42-18:56).
- **179e8ab** (66d23fc: the selector, plus 179e8ab docs). No second gate, as ruled. `--lib gate_selection`: **5/5**. `printf rom/threadsnake/defs.s | scripts/gate.sh --select` gives `fast` **and `corpus`**.
- **Verification 1-8, each on committed hashes in my own exports** (#12, #14, #17, #20, #24, #33, #44, #47, #56, #58 and after):
  1. the 5380;
  2. the target;
  3. images and APM (my own parser plus `honeycrisp-disk --check`);
  4. the card under ROM 01/03 (screenshots read);
  5. Apple's own software, including HD SC Partition 1.0 and the GS/OS Initialize/remount (screenshot read);
  6. the rate (re-derived from the ROM, and the mechanics' share measured);
  7. the front ends (CLI binary, e2e RED/GREEN on quota);
  8. Palimpsest read-only (mutation-checked footprint pin).

  Also U5b (constants against [QPM]), U7b (predictions committed first; parameters untouched), #40.1 (0 stale DACKs in 2.3M, with a positive control; both loops poll), #54.1 (refusal RED→GREEN) and the #54 residual (ID bytes fenced).
- **Known limits on record:**
  - SETTXT…CLREOP ($FB39-$FC42) is unfenced, by the lead's ruling;
  - ProDOS 8 doesn't boot under Palimpsest's `P` (`BRK AT 0912`), also on main;
  - a multi-MB Finder copy wasn't scripted (the boot plus Installer were accepted);
  - V6 is the card ROM's ProDOS 8 path; the GS/OS rate is reported, ungated.
