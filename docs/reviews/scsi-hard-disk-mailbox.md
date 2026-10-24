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
