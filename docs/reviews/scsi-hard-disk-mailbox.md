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
