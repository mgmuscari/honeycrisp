# Hard disks: the Apple II SCSI Card (rev C)

**Status:** DRAFT · **Weight:** design · **Test command:** `nice -n 15 env CARGO_BUILD_JOBS=4 cargo test --release --lib -- scsi ncr5380 apm -- --test-threads=4 && cargo test --release --test scsi_card -- --test-threads=4`

## Situation

Honeycrisp has floppies only: a 5.25" disk in slot 6, and 3.5" drives on
the IWM (`src/iwm.rs`, `src/drive35.rs`). `Machine::insert_disk`
(`src/machine.rs`) accepts an 800K or 140K image and nothing else. The web
picker offers `.hdv` (`web/www/main.js`), and the core then rejects it.
GS/OS, big programs and the disk library all want more room. Real IIgs
owners used hard disks.

Maddy's decisions (2026-10-24):
- **The card:** the Apple II SCSI Card rev C. That's Apple's own path,
  with Apple's own drivers and the Apple Partition Map.
- **The card ROM:** user-supplied, 341-0437-A (Apple copyright). It's kept
  in the gitignored `roms/`, never bundled, like ROM 01.
- **v1 scope:**
  - desktop (CLI and launcher) and web (attach, remember, save);
  - Palimpsest/Threadsnake sees the hard disk's volumes;
  - New Blank Hard Disk.
- **Standing rule:** no other emulator's source is read.

The research, with every claim cited, is in `docs/research/harddisk.md`.
The primary sources:
- the *Apple II SCSI Card Technical Reference* (A2G0029): the `$C0nX`
  map (Table 2-1), banking, firmware, and the Partition Map (App. A);
- the NCR 5380/53C80 Design Manual (SP-1051);
- the SCSI-1/CCS standard, for the target;
- GGLabs' published schematic of their rev C re-engineering, for the
  pseudo-DMA wiring;
- the real ROM, for its PDMA loop. The gorlik disassembly is a
  disassembly of that ROM, not emulator code, so it's usable as a reading
  aid.

## Proposal

The pieces are layered so that each can be tested on its own:
- `src/scsi/ncr5380.rs`, the controller;
- `src/scsi/disk.rs`, a target;
- `src/scsi/apm.rs`, images;
- `src/slot/scsi.rs`, the card;
- the front ends;
- Palimpsest.

### The NCR 5380 (`src/scsi/ncr5380.rs`)

Its eight registers follow SP-1051: Current/Output Data, Initiator
Command, Mode, Target Command, Current Bus Status/Select Enable, Bus and
Status, Input Data/Start DMA, and Reset Parity/Interrupt. The 5380 sees
the SCSI bus as signals, so the model works in signals too:
- the bus lines BSY, SEL, ATN, C/D, I/O, MSG, REQ, ACK and RST, plus data;
- arbitration, selection and the information phases;
- DMA mode: DRQ raised on REQ in the matching phase, cleared by DACK; EOP;
  the busy-loss and phase-mismatch interrupt bits.

It talks to targets through `trait ScsiTarget`, which steps one REQ/ACK
handshake at a time. That way the ROM's own PIO and PDMA loops drive the
transfer, and the transfer rate falls out of the ROM's cycles. Nothing
gets a host-side "fast path". Each rule's source is tagged [DS] for
SP-1051 or [SCSI] for the standard.

### The disk target (`src/scsi/disk.rs`)

A SCSI-1/CCS direct-access device backed by a `Vec<u8>` of 512-byte
blocks. It handles these commands, each from the standard:
- TEST UNIT READY, REQUEST SENSE, INQUIRY, READ CAPACITY;
- READ(6/10), WRITE(6/10), VERIFY;
- MODE SENSE/SELECT (the pages HD SC Setup asks for);
- START/STOP, FORMAT UNIT (zeroes the blocks).

Unsupported opcodes return CHECK CONDITION, ILLEGAL REQUEST. It keeps a
dirty flag and a saved-image method for writeback.

### Images (`src/scsi/apm.rs`)

- **Raw whole-disk images** (`.hda`, `.img`, BlueSCSI style): a Driver
  Descriptor Map ("ER") at block 0 and "PM" entries from block 1 (Tech Ref
  App. A). They're used as they are.
- **A ProDOS volume** (`.hdv`, `.po`, `.2mg` via `two_img_data`, at most
  65,535 blocks): wrapped in a synthesised Partition Map, a DDM plus one
  Apple_PRODOS partition and a map entry [INF: the minimal map the ROM
  accepts]. **On save the wrapper is stripped:** an `.hdv` attached is an
  `.hdv` saved, byte for byte the same apart from the volume's own blocks.
- **New Blank Hard Disk:** size presets 20, 40, 80 and 160 MB, split into
  ≤32 MB ProDOS partitions. Each partition is formatted by the existing
  ProDOS formatter behind `blank_volume` (`web/src/lib.rs`, which calls
  the core), and named by the user, e.g. `/HD1`, `/HD2`. The image is
  written as a raw APM image, `.hda`.

### The card (`src/slot/scsi.rs`)

A `SlotCard` (`src/slot.rs`):
- **`devsel(reg)`:** Table 2-1:
  - `$0–7`: the 5380's registers;
  - `$8`: PDMA/DACK;
  - `$9`: the SCSI ID switch (the card is ID 7);
  - `$A`: the bank select (RAM bank in the high bits, ROM bank in the low
    bits);
  - `$B`: reset the 5380;
  - `$D`: PDMA enable;
  - `$E`: DRQ on D7.
- **`iosel(off)`:** the lowest 256 bytes of the ROM.
- **`iostrobe(off)`:** `$C800–$CBFF` is the selected 1K RAM bank (8K
  SRAM); `$CC00–$CFFF` is the selected 1K ROM bank (16K).

The ROM comes from `--scsi-rom FILE`, defaulting to `roms/341-0437-A.bin`,
size-checked at 16K. Without it the card isn't fitted, and the program
says why.

**IIgs pseudo-DMA [INF]:** how a `$C0n8` access is held for DRQ comes from
the GGLabs schematic and the ROM's PDMA loop, read before writing it. It's
tagged NOT-FROM-SCHEMATIC where the Apple schematic is silent. The card
defaults to slot 7, where the boot scan finds it first. Targets are IDs 0
to 6, from the attach order.

### Front ends

- **CLI:**
  - `--hd FILE` attaches a disk, repeatable up to 7;
  - `--scsi-slot N` picks the slot, default 7;
  - `--scsi-rom FILE` names the ROM.

  `--writeback` also covers hard disks: same policy as floppies, off by
  default.
- **Launcher:** a "Hard disks" row listing the images in ID order with
  Add, Remove and New Blank…, plus the card ROM path and the slot. It's
  saved in the machine's config like the floppies.
- **Web:**
  - File ▸ Attach Hard Disk…, Save Hard Disk, and New Blank Hard Disk…;
  - Choose SCSI ROM… beside Choose ROM…;
  - images remembered in the existing IndexedDB `files` store under the
    keys `hd0..hd6`, with **no schema change** (see Consequences);
  - Emulator: `attach_hd(id, bytes, name)`, `hd_image(id)` and
    `set_scsi_rom(bytes)`.
- **A drive changes only with the power off (reviewer #54.1).** Once the
  machine has touched the card, `ScsiCard::attach`/`detach` are refused.
  A /RST isn't enough: the firmware's tables stay in card RAM (#6) and the
  resident OS keeps running. Measured: with a swap applied at a warm reset,
  ProDOS 8 went on to read the new disk through the old one's tables. The
  page queues the change: `files` is the next power-on and the card's bus
  is what's attached now. It lists what waits ("…at the next restart") and
  offers Restart Now, which is Power Off (with its save offers) and then
  Power On. A disk coming off stays saveable until then.

### Palimpsest (Threadsnake sees it)

Each ProDOS partition on the card is a unit: units 3-7 after the three
floppy drives (`VT_UNITS` = 8, `rom/threadsnake/prodos.s`; five at most,
the units' bits filling `vt_sync`'s byte). They join `sys.path` as
`/NAME` by the existing lazy rules (`docs/threadsnake-disks.md`); with no
floppy, the first is the root.

Blocks are read through the **card's own SmartPort entry**, `$Cn00 +
($CnFF) + 3` (Tech Ref ch. 3): STATUS of unit 0 counts the partitions,
READ BLOCK reads unit *k* (mailbox #2, #7: the ProDOS block entry's two
units a slot can't reach five partitions). The call goes through the
bridge's emulation-mode stub (`rom/threadsnake/bridge.s` `spcall`), which
finds the card by its ID bytes, selects its slot in `$C02D` for the call
alone, saves and restores the card's bank-0 footprint (zero page
`$19-$1C`, `$46-$47`, `$F6-$FD`, and `$07F8`: verifier #10, the lead's
rule) around every call, and gives back its `$C800` window. So
Palimpsest uses the real card firmware and contains no SCSI code.

**v1 is read-only (lead #49).** `import`, `open()` for reading and
`os.listdir` work; a write to a hard-disk volume is `OSError: [Errno 30]
Read-only file system`, before anything is read: the audited writer
(`pdwrite.s`) knows one-block volume bitmaps (4,096 blocks), and a
32 MB partition has sixteen. Generalizing it is its own unit, with its
own write audit and corpus gate.

## Consequences

- **No card fitted means nothing changes:** every timing and identity pin
  stays green. The card costs nothing unless `--hd`/`--scsi-rom` is given.
- **Transfers go through the real ROM's loops, one handshake at a time.**
  There's no host shortcut for block reads. The KB/s a user sees is
  whatever the ROM, the slot cycles and the accelerator (if any) produce.
  That's the hard-mode commitment, and it's why the target is
  handshake-level.
- **Never corrupt or silently reshape a user's image:**
  - a wrapped `.hdv` saves as `.hdv`;
  - writeback stays opt-in on the desktop;
  - the web asks before discarding changes, as it does for floppies;
  - a raw APM image is never rewritten except in the blocks the guest
    wrote.
- **The web's database keeps version 1.** New keys go in the existing
  `files` store. An upgrade would break older open tabs (the
  disk-library lesson, `docs/design/disk-library.md`). Big images
  (160 MB) must be stored only when the user has Remember on, and a
  quota failure is reported, never swallowed.
- **GS/OS needs Apple's SCSI drivers for this card.** Users install
  SCSI.Manager and SCSIHD.Driver from Apple's SCSI Card Utilities disk
  (its Installer and HD.DRIVER script), as on a real IIgs. Honeycrisp
  never bundles them. ProDOS 8 and Palimpsest need nothing: they call the
  card's firmware.
- **Palimpsest stays ROM-agnostic about SCSI.** It calls the card's
  firmware entry, so a fault in the card model shows up in ProDOS and
  GS/OS too. There's one model to fix, not two.
- **Slot conflicts are refused, not resolved silently:** Pythia (slot 4),
  the modem and SCSI each check their slot.
- **One-way doors:**
  - **The `.hda` raw-APM layout written by New Blank Hard Disk.** It's the
    standard Apple layout, so other tools read it.
  - **The IndexedDB keys `hd0..hd6`.** Choose them once.
  - **The launcher config fields.** Additive, with defaults for old
    configs.

## Verification

1. **U1, the 5380 (`--lib ncr5380`):** RED tests from SP-1051's register
   descriptions:
   - every register's read and write bits;
   - arbitration and selection against a stub target;
   - phase-match and DRQ/DACK in DMA mode;
   - the busy-loss interrupt;
   - reset.
2. **U2, the target (`--lib scsi`):** each command's response bytes per
   the standard:
   - INQUIRY's device type 0;
   - READ CAPACITY (last LBA, 512);
   - READ/WRITE round trips at block 0, the middle and the end;
   - bad LBA → CHECK CONDITION with sense ILLEGAL REQUEST.
3. **U3, images (`--lib apm`):**
   - wrapping an `.hdv` then stripping it gives identical bytes;
   - a blank 80 MB disk has a valid DDM and three PM entries;
   - each partition is a valid ProDOS volume (checked with the existing
     `honeycrisp-disk --check`).
4. **U4, the card under the real ROM** (`tests/scsi_card.rs`; skips without
   the ROMs, GS/OS 6.0.4 and the SCSI Card Utilities 2.0 disk). **GS/OS
   won't use its generated driver for this card** (measured, mailbox #22):
   it stops with "SCSI device requires a driver" until Apple's
   SCSI.Manager (SystemTools1) and SCSIHD.Driver (SCSI Card Utilities 2.0)
   are in SYSTEM/DRIVERS. The tests install both into a *test copy* of
   System.Disk:
   - ROM 01's slot scan boots ProDOS 8 from the hard disk; a file saved
     there survives the card's save and a fresh boot of the saved image;
   - stock System.Disk on the hard disk loads as far as GS/OS's driver
     message;
   - ROM 01 and ROM 03 boot GS/OS with Apple's drivers from the hard disk
     to the Finder;
   - GS/OS from floppy, with the drivers, shows a blank 80 MB disk's
     partitions in the Finder (screenshot).
5. **U5, Apple's own software** (the disks in `roms/scsi/`):
   - HD SC Partition (SCSI Card Utilities 1.0, the rev C card's own)
     partitions a blank disk (its default: two 20 MB "Apple PRODOS"
     partitions); GS/OS, from floppy with Apple's drivers, initializes
     both and mounts them; after save and a fresh boot they mount again
     unasked (the GS/OS write of 4c, read back);
   - Apple's Installer, under GS/OS, runs the 1990 utilities' "SCSI HD
     Driver" script onto a hard disk through SCSIHD.Driver, and every
     file it wrote reads back byte for byte. (That script also installs
     its own 1990 GS.OS over 6.0.4's, and the mix doesn't boot, so the
     reboot to the Finder is shown by Verification 4's 6.0.4 tests);
   - SCSI Diagnostic V2.0's RAM, ROM and SCSI ID tests pass, and fail
     with one card-ROM byte flipped (the loopback tests need the plug);
   - the 1986 SCSI Hard Disk Tester passes a blank disk;
   - SCSI Card Utilities 2.0 are the High-Speed card's and refuse this
     one (pinned).
6. **U6, rate, derived and then measured** (mailbox #33, #37): on the card
   ROM's own path, ProDOS 8 block reads through its ProDOS entry (768 KB):
   - first, the cost of a byte in the ROM's IIgs PDMA loop is derived from
     its cycle count and the slot-cycle timing (154 ticks; 158 with
     refresh), committed before measuring;
   - then the median interval between DACK reads is measured, gated at
     ±15% [INF]; the whole transfer's rate (≈43 KB/s) and the drive's
     share (≈6%) are reported, ungated;
   - GS/OS goes through SCSIHD.Driver, a different loop with no
     prediction: measured and reported in the review, ungated.
7. **U7, front ends:**
   - CLI `--hd`, desktop writeback on and off;
   - the launcher round-trips its config;
   - web: attach, remember, reload, save and New Blank (muted e2e,
     including a quota failure path);
   - the slot conflict is refused.
8. **U8, Palimpsest** (`tests/threadsnake_scsi.rs`): with a two-partition
   `.hda` and the card's ROM:
   - with no floppy, `/HD1` is the root: `os.listdir`, `open()`, a
     folder, `import` from it; `sys.path` gains `/HD2`, and `import`
     finds a module there (reviewer #2's second partition);
   - with a floppy as the root, `/HD1` and `/HD2` join `sys.path`;
   - no card, no hard-disk volumes;
   - the card's footprint is the same at the end of every SmartPort call
     as at its start (pinned, with a negative control);
   - a write is refused cleanly, `OSError: [Errno 30]`, the image
     unchanged;
   - the Threadsnake frame-clock and performance pins stay green.

Gates: per unit, the unit's own tests plus related tests (the `real_rom`,
`self_test` and identity pins; `threadsnake_os` for U8). One
`scripts/gate.sh` run at the end, with corpus suites because U8 touches
the VM's disk layer.

**What would show this wrong:**
- the real ROM refusing the card (it checks things in `$C0n9` or the RAM
  that the Tech Ref doesn't say);
- PDMA hanging at a `$C0n8` access;
- GS/OS not mounting a wrapped `.hdv`, which would mean the minimal map
  isn't enough.

## Open

- **Test software:** the High-Speed SCSI Card Utilities disk (HD SC Setup)
  is on archive.org. Maddy supplies it to `roms/scsi/`, like the
  accelerator oracles.
- **[INF] items:**
  - the IIgs PDMA handshake (GGLabs schematic + ROM);
  - the minimal Partition Map a wrapped volume needs;
  - which MODE SENSE pages the utilities ask for (we'll see them asked).
- **Out of scope:**
  - the High-Speed SCSI card and RamFAST (both undocumented, and they need
    DMA reads);
  - the CFFA, which is the obvious next card and shares the images and
    front ends;
  - a SmartPort-bus hard disk on the disk port;
  - HFS partitions (GS/OS mounts them, but Palimpsest reads ProDOS only);
  - CD-ROM targets.
