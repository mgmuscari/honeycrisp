# Threadsnake writes hard disks: the writer, for multi-block bitmaps

**Status:** DRAFT · **Weight:** hard (data at rest: users' disk images) · **Test command:** `nice -n 15 env CARGO_BUILD_JOBS=4 cargo test --release --test ts_write_audit --test threadsnake_scsi --test threadsnake_os -- --test-threads=4`

## Situation

Palimpsest's ProDOS writer (`rom/threadsnake/pdwrite.s`, T7b, audited in
`docs/audits/threadsnake-t7b-write-path.md`) assumes a volume's bitmap is
**one block** (≤ 4,096 blocks, 2 MB):

- **`pw_vol`** accepts only 280 blocks (unit 0) or 1,600 (the 3.5" units).
- **`pw_mask`** maps a block to (byte, bit) in a single bitmap block.
- **`pw_sane`** checks blocks 0..`pw_bmap` are marked used.
- **`pw_alloc` and `pw_free`** read, change and write the one bitmap
  block (`pw_bitmap`), as do the free count (`pw_room`) and the close's
  give-back (`pw_giveback`).

A SCSI hard-disk partition (U8, `docs/design/scsi-hard-disk.md`) is up
to 65,535 blocks, with up to 16 bitmap blocks. So U8 made every write to
a hard-disk unit raise OSError Errno 30 (`jmp sc_ro`, `pdwrite.s` ~1134,
`bridge.s` `sc_ro`). Threadsnake, and so Pythia's agent, can read `/HD1`
but not save there.

Maddy, 2026-10-26: make the hard disk writable from Threadsnake now.

## Proposal

Generalise the bitmap layer only. The handle, commit, swap, identity and
directory code keep their logic; they call the bitmap layer as now.

1. **`pw_vol`** accepts a hard-disk unit (`SC_FIRST`..`VT_UNITS`-1,
   `defs.s`) whose header total equals that unit's partition size, as
   U8's unit table records it. *(Superseded: "equals" became "at most
   min(size, 65,535)", from STATUS at the scan; see Deviations, lead #8.)*
   Floppy units keep their exact totals.
   It computes **`pw_nb`** = ⌈total / 4096⌉ (1..16), and requires
   `pw_bmap ≥ 3` and `pw_bmap + pw_nb ≤ total`. Otherwise $5A, nothing
   written.
2. **`pw_mask`** returns, for block A: the bitmap block (`pw_bmap + A>>12`),
   the byte (`(A & 4095) >> 3`) and the mask. The routines load that
   bitmap block into PD_BUF on demand (`pw_bmload`: no read when it's the
   one already held), so one PD_BUF serves all 16 bitmap blocks.
3. **`pw_sane`**: blocks 0..`pw_bmap + pw_nb − 1` (boot blocks, the volume
   directory and every bitmap block) are marked used, across the bitmap
   blocks.
4. **`pw_alloc`** scans from block `pw_bmap + pw_nb` upward, bitmap block
   by bitmap block, and collects the first free blocks, as ProDOS takes
   them. It marks them used, and writes **each touched bitmap block
   (ascending) before returning**.
   - The rule "allocate first: marked used before anything points at it"
     holds per block.
   - A cut between two bitmap writes leaks the blocks already marked. It
     never frees anything.
5. **`pw_free` and `pw_giveback`** validate every block first (inside
   the volume, past the last bitmap block: $5A, nothing written). Then
   they set the bits bitmap block by bitmap block, one write per touched
   block. All of this comes after the unlink, as now: "the bitmap goes
   last".
6. **`pw_room` (the free count)** sums across all bitmap blocks.
7. **The hard-disk write path:**
   - `pd_wblk` for a hard-disk unit calls the card's SmartPort WriteBlock
     through the bridge, as U8's reads use ReadBlock. Write-protect comes
     first (the SmartPort status), then a read-back verify, as for
     floppies.
   - The `sc_ro` refusal goes.
   - The card's bank-0 footprint is saved and restored around the call
     (U8's rule).
   - Identity (`pw_ident`) works per unit, as now. A hard disk can't
     change while running (#54.1), so it holds trivially, but stays.
8. **The agent's reference** (`src/slot/pythia/context.rs`) and
   `docs/threadsnake-disks.md` say hard disks are written like floppies.

**Bank `$FF`'s room** (mailbox #2, #3). U8 left 264 bytes free below
`$C100` (the "42" first quoted was the margin of a lint's planted variant).
The bitmap layer moved to `rom/threadsnake/pdbitmap.s`, in the same bank
below the bridge (`$FF:E9A2` up, asserted `<= $FFF000`): plain `jsr` both
ways, DBR = `$FF`, no veneers. Nothing in `$F000-$FFFF` moved, so the
monitor's entries and the `$FBB3`/`$FBBF`/`$FBC0`/`$FE1F` ID bytes stay
fenced.

**Deviations from the first draft** (mailbox #2, #3):
- **The partition's size** isn't in U8's unit table. It comes from the
  card's SmartPort STATUS (`sc_size`, about 8,000 cycles; a block read is
  about 19,000).
- **Hard-disk blocks are bounded** by that size (reviewer #2.4): the card
  doesn't bound a block to its partition (verifier #6), so a block at or
  past the partition's size gets `$2D` before the card is called, for
  reads and writes.
- **"Past the bitmap"** means past its *last* block (`pw_bmap + pw_nb - 1`)
  everywhere, `pw_nextok` included (reviewer #2.1).
- **The bound is the volume's total** (lead #8): `sc_sz` = min(STATUS
  size, 65,535, the header's total at the scan). A volume short of its
  partition is writable; a failed STATUS is size 0, nothing reachable.
- **Write-protect is the ROM's answer** (lead's #10 ruling). The drive
  model ends a WRITE to a locked image in CHECK CONDITION, sense key DATA
  PROTECT, ASC 27h (`src/scsi/disk.rs` `writable`). The card ROM
  (341-0437-A) then returns ProDOS **$27**, not $2B, from its WRITE BLOCK,
  and its STATUS byte is `$F8` locked or not (measured, mailbox #10, #18;
  the ROM routine wasn't traced). So a locked hard disk is Errno 5:
  'w' at the open, 'a' at its close, nothing written either way.
- **The bitmap fence** (U2b, reviewer #13, lead #16): in a writer's
  session `pd_wblk` refuses `$5A` for blocks 0-1 and the bitmap's blocks,
  for floppies and hard disks alike. Writers call the fenced entry
  `pd_wblkf`; only `pw_bmflush` calls `pd_wblk` itself, past the fence, so
  no flag exists for a stop to leave set (reviewer #21; a lint pins it).

## Consequences

- **The crash discipline is unchanged.** A power cut between *any* two
  block writes leaves a disk `prodos::check` (src/prodos.rs) accepts.
  That disk may leak blocks; it never points at a free one. This now
  covers multi-bitmap allocations and frees, including runs that
  straddle two bitmap blocks.
- **Floppies behave exactly as before:** the same blocks allocated in the
  same order, and the same bytes on disk for the same program. Every
  ts_write_audit, threadsnake_os and ts_blank_disk test stays green
  unchanged. Timing pins may move; any that do are reported, not
  silently re-pinned.
- **A disk's structures are still input.** A header total that isn't the
  unit's, a bitmap range outside the volume, or a bitmap that doesn't
  mark its own blocks used each refuse with $5A and write nothing. The
  audit's A1 (directory chain checks) and A2 (no freeing a cross-linked
  block) hold for hard disks too.
- **No host shortcut:** every hard-disk block goes through the card's
  firmware, as reads do.
- **Writes land in the user's image only through the card.** Desktop
  writeback stays opt-in. The web asks before discarding. A hard disk
  changes only with the power off.
- **One-way doors:** none in the formats, since this is stock ProDOS
  bitmap layout. The ROM's bank layout changes if code moves. Fixed entry
  points must not move.

## Verification

1. **U1, `pw_vol`:** RED tests that a hard-disk unit's header is accepted
   at sizes 4,096, 4,097, 32,768 and 65,535 blocks, and is refused with
   $5A when the total isn't the unit's or the bitmap range overruns.
   Floppy totals are unchanged.
2. **U2, the bitmap layer**, through Threadsnake on a hard-disk unit,
   checked by `prodos::check` and host reads (`prodos::Volume`):
   - write, append and replace files whose blocks straddle the
     4,095/4,096 bitmap boundary;
   - fill a partition to full: Errno 28 (no space), then free, with the
     count matching `Volume::free_blocks`;
   - a 65,535-block partition's last block allocated;
   - a host-built volume whose bitmap doesn't mark a bitmap block used is
     refused with $5A.
3. **U2, crash safety:** the harness from
   `a5_the_free_at_the_close_is_safe_at_every_power_cut`
   (tests/ts_write_audit.rs), run on a hard-disk unit for an allocation
   and a close that each **span two bitmap blocks**. Snapshot before
   every `pd_wblk`; every snapshot must pass `check()` with the files
   intact.
4. **U3, the write path:**
   - a file written from Threadsnake survives save and reload of the
     .hda;
   - ProDOS 8 and GS/OS then read it (the existing GS/OS-from-HD fixture
     lists it);
   - a GS/OS-written file is appended from Threadsnake; *(superseded:
     a ProDOS 8-written file, and GS/OS mounts the volume; mailbox #15)*
   - write-protect refuses: Errno 30 from the device, not from `sc_ro`;
     *(superseded: this card's answer is $27, Errno 5; see Deviations)*
   - `stale_dacks` stays 0.
5. **U4, the agent:** Pythia, with a hard disk attached, saves and
   imports a program on `/HD1`, using the mock model in the existing
   pythia tests.
6. **Floppy regression:** ts_write_audit, threadsnake_os, ts_blank_disk
   and ts_milestone are unchanged, plus the ID-byte and monitor-entry
   lints.
7. **Gate:** gate.sh with the corpus suites, since the VM's disk layer
   changes. **Then `/audit`**, as T7b had: an adversarial pass on
   malformed hard-disk volumes and cuts across bitmap blocks.

**What would show this wrong:**
- any power-cut snapshot failing `check()`;
- a floppy test changing;
- bank `$FF` overflowing into a fixed entry.

## Open

- **Bank room:** settled (above, mailbox #2).
- **Speed:** `pw_alloc` rescans from the first data block. On a
  nearly-full 32 MB partition, that's up to 16 bitmap-block reads per
  pool refill (about 0.2 s). A "first non-full bitmap block" hint is a
  possible later optimisation, out of scope unless a pin says otherwise.
- **Out of scope:**
  - HFS partitions;
  - partitions over 65,535 blocks;
  - a defragmenter;
  - writing through the ProDOS block entry (SmartPort only, as U8 reads).
