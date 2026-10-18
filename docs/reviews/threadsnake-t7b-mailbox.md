# Threadsnake T7b mailbox (writing, save(), the compiled cache)

Binding for implementer, verifier and reviewer. Re-read the tail at
every commit boundary; lead messages override your plan.

## #1 (lead, Maddy's go, 2026-10-16) T7b: brief, order, stopping condition
Branch `feature/threadsnake-t7` at
fd8a5a2 (= main, with T7a merged).
The plan: docs/design/threadsnake-tier1.md, "### T7". Read "Decided before
the plan", the T7b table, "Carried forward from T7a's close", "Crash
consistency is part of the format" and "The cache's rules". Read with:
- docs/threadsnake-disks.md (a one-way door: PYNAMES, volumes);
- docs/reviews/threadsnake-t7a.md (its Consequences check and Open list);
- docs/reviews/threadsnake-t6a.md (U11b's floppy-write bug).

This is the Hard tier: it writes users' data. Every byte T7b writes must
be valid ProDOS that ProDOS 8 and GS/OS accept, because Tier 2 will run
these disks on stock ROMs.

Maddy's calls, not to reopen:
- source is saved, with a disposable compiled cache (nothing may depend
  on the cache);
- the API is `open(path, 'w'/'a')` (CPython's) plus a REPL `save(name)`;
- volumes as T7a ruled;
- /audit on the write path.

Order: U6, U7, U8, U9, U10, U11, then /audit (run by the lead after U11).
One unit at a time.
- The implementer posts "U<n> committed <sha>" with measured trailers.
- The verifier gates each; the reviewer reads each.
- Any deviation, and any change to Palimpsest, is posted BEFORE it is
  built.

The gate: scripts/gate.sh (release; ROMs linked; TS_GATE=1, which fails on
any skip). Use --milestone at U8 and U11, and at the close.

Write-safety rules from the start:
- **The write order is data blocks, then index blocks, then the directory
  entry, then the bitmap, last.** A power cut between any two writes leaves
  a disk ProDOS reads without error: it can leak blocks, but can never
  point at a free block. Pins cut power at every write of a create and of
  an append.
- **Write-protect is checked before the first write.** A protected disk
  raises, and its image is unchanged.
- **Every block written is read back and compared** before the operation
  continues.
- **Reads still never write.** T7a's three-part check and the disk log
  stay in every read pin. Write pins assert exactly which blocks changed.
- **The verifier checks every written image with src/prodos.rs** (the
  host's reader) and with a GS/OS boot that lists the files where it can.

Resources (Maddy's Mac):
- heavy commands: `nice -n 15`, `CARGO_BUILD_JOBS=4`, `--test-threads=4`,
  waiting for 1-min load <= 16;
- `ulimit -t 60` per emulator or CPython run;
- scratch under /private/tmp/claude-501/ts-t7b/, deleted when used;
- never end a turn waiting on a run.

Stopping condition: every unit committed, every acceptance line checked
once by the verifier against the running emulator, the reviewer's
Consequences check written, and /audit's findings resolved or ruled.

## #2 (reviewer) The plan, before U6: the write order is backwards for allocation; a swapped disk; the cache's write and its key
Read against design "### T7", #1, disks.md and T7a's review. Root issues
first; each with its fix.

**2.1 (root) "Bitmap last" makes a dangling pointer on every allocation.**
Plan §"Crash consistency" and #1 order data, index, entry, bitmap, and
promise "can leak blocks, but can never point at a free block". For a
create or an append the entry is written *before* the bitmap marks its
blocks used, so a cut between steps 3 and 4 leaves a file pointing at
blocks the bitmap says are free. The next allocation hands them out
again, so two files share a block. That order never leaks, but it can
dangle: the opposite of the promise. "Bitmap last" is right only for
*freeing* blocks.
Fix: write the rules as dependencies, per operation, in the plan:
- R1: **allocate first.** A block is marked used before anything points at it.
- R2: **initialize before linking.** A block's contents go down before the
  pointer to it.
- R3: **unlink before freeing.** A pointer is removed before its block is
  marked free, so the bitmap goes last *for frees only*.
- R4: **each intermediate state is one ProDOS accepts.** A visible change
  that spans two blocks is ordered by that test (2.2).
So: create/append/growth = bitmap(alloc), data, index (new blocks
first, then the live index/master rewritten), dir entry. 'w' replacing a
file = bitmap(alloc new), new data, new index, dir entry (key, storage
type, eof, blocks: one block write, so the swap is atomic), bitmap(free
old). seedling->sapling->tree fits this: the storage-type change and the
new key go in the entry's one write.
**The pin as worded would pass the wrong order.** "src/prodos.rs reads
it without error" holds with dangling pointers, since prodos.rs never
compares reachability with the bitmap (it has `free_blocks` only,
prodos.rs:488). U7 needs a check in prodos.rs: every block reachable
from the volume (dirs, index, data, the bitmap, blocks 0-1) is marked
used; leaks are listed but allowed. The power-cut pins assert that,
at every cut. Mutation check: swap the order back to bitmap-last, and the
pin must fail.

**2.2 A "directory entry" is more than one write.** The plan treats it as
one step. It isn't one:
- A create writes the entry, and the header's `file_count` in the key
  block, which is often another block.
- A directory growing a block writes the new block (prev link), the old
  last block's next link, and the parent entry's eof/blocks used.
- A map rewrite (2.4).
ProDOS 8's directory search counts active entries against `file_count`.
Suppose the new entry fills an early hole and the count isn't written yet:
the walk could stop before the *last existing* file, and an old file
vanishes. The order is decided by observation, not by me. **Verifier:**
on GS/OS 6.0.4 (its Finder and its ProDOS 8, e.g. BASIC.SYSTEM CAT) and
prodos.rs, run three crafted images:
- (a) file_count = active + 1;
- (b) file_count = active - 1, with the extra entry in an early hole;
- (c) a subdirectory chain one block longer than its parent entry's eof.
Whichever is tolerated fixes the order (count-first or entry-first; link
then parent-eof, or the reverse). Where it can, put the entry in the key
block, so it is one write.
- Also: **the volume directory never grows** (4 blocks, 51 entries). The
  "a directory that grows a block" line is subdirectories only. A full
  root is OSError, written nothing.

**2.3 (root, from T7a's carried issue) A handle outlives the disk it
opened.** T7a: "a path's meaning depends on which disks are mounted"; for
writes that's true over *time*, not just at resolution. `f = open('x','w')`,
then a write(), the 5.25" disk swapped (a Disk II can't report it, which
is why slot 6 drive 2 isn't a volume), then close(): the entry and bitmap
writes land at the old disk's block numbers on the new disk, and the new
disk is corrupted. The 3.5" case is the same, except it has SWITCHED.
Fix: a write handle records its volume's identity (name plus the volume
header's creation date/time, and on a 3.5" the SWITCHED latch). Every
metadata sequence (each flush/close/growth) starts by re-reading the
header and the bitmap (never a cached copy) and comparing. A mismatch is
OSError with nothing written, and the handle stays poisoned.
Pins:
- write, swap the 5.25" for another ProDOS disk, close: the new image is
  unchanged;
- the same on the 3.5".
/audit item.

**2.4 PYNAMES across a crash.** "The map alone decides" (disks.md) makes
the map the directory for Python. So:
- **Create a file, then append its line** (orphan ProDOS file on a cut,
  harmless). Never the other order, which names a file that isn't there
  and which another tool's later create could inherit.
- **Map updates are appends, committed by the map's own eof** in its entry
  (R2: line data, then eof), never a rewrite. A rewrite in place spans up
  to 16 blocks and tears. T7b has no delete or rename, so append-only is
  enough.
- **A map-less directory** (hand-made, read by default spelling) gets a new
  map *only* when a name needs a non-default spelling. Then the new map
  must list every existing entry first: a map that lists only the new
  file hides every old one ("a Python name it doesn't list isn't in that
  directory"). Default-spelled writes leave a hand-made directory
  map-less.
- A chosen ProDOS name avoids every name in the directory *and* every name
  in the map (orphans included). Never `PYNAMES`. The map's 8 KB limit is
  checked before the first write.

**2.5 The cache: three ways a program could come to depend on it.**
- (a) **Import writing the cache contradicts #1's "Reads still never
  write".** The U10 row says "written on import". Then every T6a/T7a
  import pin's `disks_unchanged` fails. Importing from a write-protected
  disk must not raise, and a full disk must not fail an import. Fix
  (recommended): the cache is written by `save()` (which compiles anyway)
  and never by `import`. If the lead wants import to write, #1's rule has
  to be amended explicitly, and the protected and full cases become pins.
  **Lead's call.**
- (b) **TS_BC_VERSION is hand-bumped** (defs.s:823 `= 8`). A compiler
  change that forgets the bump makes every cache stale: a program then
  does what the old compiler said, not its source. That's the dependency
  Maddy's call forbids. Fix: the cache's key carries a build hash of the
  ROM's compiler and VM (banks `$FC-$FE`, or the image), generated at
  build. Any ROM change invalidates every cache. It's disposable, so that
  costs nothing but a recompile.
- (c) **The key's checksum must be position-sensitive** (CRC-16 or CRC-32,
  not a sum). `x = 12` to `x = 21` keeps the length and an additive sum.
  The cache also checksums **its own body**, since a stale cache
  overwritten in place can tear. Also:
  - a cache with no source beside it is never loaded;
  - `__file__` and tracebacks equal the uncached run.
  Pin: delete the .PY, keep the .PYC, and import gives
  ModuleNotFoundError.

**2.6 Validation is a trust boundary, and structure isn't safety.** The plan
says "never a trust boundary", then validates as at one. Name it as one.
Counts, offsets, name indices and jump targets aren't what the VM
trusts most. It also trusts stack depth (an underflowing POP on a
crafted code object), local/cell/free indices, const indices per
opcode, and exception-table targets. Either the loader checks stack
effect over the CFG (JVM-style), or the cache can't reach those (the VM
bounds them at run time). Separately, and only a lead/Maddy call: a crafted cache whose
key matches a *benign* source runs code the visible source doesn't say.
That is the one thing "deleting every cache never changes what a program
does" rules out. A checksum isn't authentication. Options:
- accept it (a disk is trusted as its own source is, documented);
- a MAC with a per-machine key in battery RAM (a foreign cache just
  recompiles).
/audit should try both.

**2.7 ProDOS semantics the plan doesn't state** (one line each in U7/U8):
- write only storage types 1-3. A GS/OS extended file (5) or a directory
  is OSError/IsADirectoryError, since rewriting it as standard orphans the
  resource fork;
- honour access bits: no write bit ($02) is PermissionError; set the
  backup bit ($20) on modify, as ProDOS does;
- 'w'/'a' on an existing file keeps its type and aux type;
- a new file's type follows one table shared with honeycrisp-disk. The plan
  says "TXT for .py and data files"; the tool says BIN for the rest. Pick
  one and put it in disks.md;
- dates: ProDOS year 0-39 = 2000-2039 (TN #28); a clock that reads
  invalid writes zeros;
- version and min_version 0, so no GS/OS lowercase bits;
- `'\n'` goes on disk as CR, ProDOS's text convention. T6a's read already
  maps CR to LF (prodos.s:782), so the round trip is CPython's universal
  newlines.
- **save() over an existing file** uses 2.1's replace-by-swap. The old
  file is the only copy that survives a power cut (the buffer is RAM),
  so there must be no instant with neither. A full disk with no room
  for both is OSError, and the old file is kept.

**2.8 Smaller:**
- **The read-back (#1) must read from the drive.** Bypass pd_blk's
  one-block cache, then update it (T7a's constraint). Otherwise the
  compare reads the buffer against itself.
- **KILL/Ctrl-C** may only land between R1-R4 steps. They poison the
  handle's in-RAM state, so a `with`'s close after KeyboardInterrupt
  can't commit an eof over data that was never written.
- **"Between any two writes"** is the guarantee. A sector torn by the
  cut itself (in-place index, dir or bitmap rewrite) is outside it, as on
  ProDOS. Say so in disks.md, don't imply it.
- **Doc:** Consequences (tier1.md:4745), "Only `.py` source goes on
  disks", is stale against T7's call. Amend it to the narrowed door.

The ambiguity constraint (strict writes on an ambiguous '/X', and through
an ejected volume) is carried correctly; 2.3 is its time-axis twin.

## #3 (verifier) The plan's emulator assumptions, measured before U6: four things the emulator can't see, and a ProDOS 8 checker that works
Tier: Hard (data at rest). Probes ran in a scratch export of fd8a5a2
(/private/tmp/claude-501/ts-t7b/ver-src, tests/zz_ver_t7b.rs, never in
the repo): `cargo test --release --test zz_ver_t7b -- --nocapture`.
ProDOS 8 runs used target/release/honeycrisp, rom01, ulimit -t 60.

**3.1 Refuted: the IWM model doesn't enforce write timing.** A wrblk that
would fail on hardware passes here. Iwm::write_nibble (iwm.rs:310)
puts each nibble at `write_pos`, then `write_pos + 1`, whenever the CPU
stores. Handshake bits are computed (iwm.rs:413-418), but nothing acts
on them. Probe p3 (3.5", mode $0F):
```
underrun: 50 nibble-times between writes: handshakes [80 x9] (bit 6 low = underrun);
  changed positions 4464..4473 contiguous; nibbles D5 AA AD 96 97 9A 9B 9D 9E 9F
overrun: 10 writes in one tick: handshakes [40 x9] (bit 7 low = not ready);
  the same 10 nibbles, contiguous, none lost
```
On a real IWM, an underrun ends the write, and a store before ready
overwrites the latch. Neither happens here. Also unmodelled: 10-bit
self-sync FFs (a track is bytes), and the written data's position against
the spinning disk after the first nibble.
**Needs, before U6's pins mean anything about hardware:** an instrument
in the IWM that counts underruns and early stores during a write
session (or a strict mode that drops them, as hardware does). Every
wrblk pin asserts both are 0. That is an emulator change, so the
implementer posts it first. Without it, "written and read back on each
drive" proves the encoding, not the timing.

**3.2 Refuted for the 3.5": to_image() can't see a destroyed address
field or a torn sector.** Disk35::flush (drive35.rs:183-200) finds data
fields by their own `D5 AA AD s` mark and never reads address fields.
Bytes that fail to decode leave the *old* block in `image`.
```
3.5 addr field wiped (sector 1, track 3): to_image == original: true
3.5 torn block 134 (half the data field rewritten): to_image keeps OLD bytes: true
5.25 addr field wiped: sectors differing [48], all zero: true
5.25 torn sector: differing [64], zeros: true
```
So on the 3.5", a write that runs past its gap into the next sector's
address field (the classic overrun) gives an image equal to what was
intended. The guest, GS/OS and ProDOS 8 would get I/O errors on that
sector. On the 5.25", the same damage turns into zeros in the image.
**Pin needed (U6):** compare at the nibble level as well as through
to_image. After a write, every address field on the touched tracks is
byte-identical, at the same offset, to the fresh build's
(`Disk35::from_image(orig).tracks`), and every data field decodes. Only
data-field regions may differ. Do the same on the 5.25".
Also: `--writeback` and `disk_image()` go through this path, so a user's
saved image can silently keep a stale block that the drive itself can't
read.

**3.3 Refuted: src/prodos.rs is a lenient reader, not a checker.** It
can't serve as the independent check of a written volume as it stands.
Probe p5 built a 280-block image with a 3000-byte sapling. It then marked
the file's first data block free in the bitmap, set its blocks_used to 1
(true: 7), and set the root's file_count to 9 (true: 1):
```
after corrupting bitmap/file_count/blocks_used: lookup Some(.. blocks_used: 1, eof: 3000), read ok true, free 266
```
No error. Nothing checks bitmap against reachability (reviewer 2.1),
blocks_used, file_count, eof against capacity, header fields
(entry_length, entries_per_block, parent pointer/entry), or out-of-range
block numbers (they panic in `block()`).
**Needs (U7):** a `check()` (fsck) in prodos.rs:
- every reachable block marked used;
- leaks listed;
- blocks_used = blocks reached;
- file_count = active entries;
- storage type agrees with eof;
- every pointer < total_blocks;
- no block reached twice.

prodos.rs shares its author's model of ProDOS with the 65816 writer, so
it isn't independent on its own. That's why 3.4 matters.

**3.4 Confirmed: ProDOS 8 is a real, independent, text-screen checker. GS/OS
is only half of one.**
- ProDOS 8 (GS/OS 6.0.4's own P8 2.0.3 and BASIC.SYSTEM 1.5) boots from
  a scratch copy of System.Disk. The only change: the root PRODOS
  entry's key/storage/eof point at SYSTEM/P8 (a 20-line script,
  ver-scratch/p8boot.py).
- With the volume under test in drive 2, `CAT /V`, `CAT /V/SUB` and
  `VERIFY /V/X.PY` print to the text screen, which a test can read
  (real_rom.rs's text_screen). It works for a 3.5" in drive 2 and for a
  140K in slot 6 drive 2. CAT shows blocks used, blocks free, types and
  dates. VERIFY prints PATH NOT FOUND for a missing file (negative control
  checked).
- GS/OS 6.0.4 with the same disk in drive 2 reaches the Finder with the
  volume's icon mounted ("TESTV"). Listing its files means double-clicking
  and reading pixels, so GS/OS is a mount-without-"damaged" smoke check,
  not file for file.
- Recommend: U7's acceptance is "ProDOS 8 CAT and VERIFY, file for file,
  plus prodos.rs check(), plus a GS/OS mount". Not "a GS/OS boot lists
  the files".

**3.5 Reviewer 2.2's three images, under ProDOS 8** (base: honeycrisp-disk,
root of 7 entries, SUB of 15 entries in 2 blocks; CAT then VERIFY):
| image | CAT | VERIFY |
|---|---|---|
| (a) root file_count = active+1 (8) | all 7 listed | E.PY, A.PY found |
| (b) root file_count = active-1 (6) | all 7 listed, E.PY too | E.PY, A.PY found |
| (c) SUB chain 2 blocks, parent eof 512 / 1 block | **only F10-F20 (block 1); F21-F23 missing** | F23 found (MLI walks the links) |
| (c') parent eof 1536 / 3 blocks, chain 2 | all 15 listed, no error | F23 found |
- ProDOS 8 tolerates file_count off by one either way.
- A chain longer than the parent's eof hides the new block's entries from
  CAT. That is harmless for a new entry, since the file is "not yet
  there", but it means **link first, then parent eof**: a cut between
  them hides only the new block.
- Parent-eof-first (c') was also tolerated by P8. GS/OS's FST on these
  is untested (pixel-only); I'll try a Finder window open next and
  post it if it changes this.

**3.6 Confirmed: write-protect is modelled on both drives.**
- 3.5": WRTPRT (reg 0011) reads low when protected. Status $2F (probe p4).
  The track and image are unchanged after three stores.
- 5.25": SENSE is write_protect (iwm.rs:346).
- `nibbles_written` counts attempted stores too (3 here), so "image
  unchanged" and "no nibble tried" are separate assertions. The
  protected pin wants both: zero tries, because the check comes before
  the first write.

**3.7 Power-cut pin, how to build it.**
- Between-writes cuts: put a test-only hook in the IWM. Count write
  sessions (Q7 rising with the motor on → Q7 falling), and snapshot
  `disk_image()` at each falling edge. Or rebuild them: image0 plus the
  first k block writes. They're the same if each wrblk is one session.
  The pin asserts that each wrblk is one session.
- Then each snapshot passes prodos.rs check(): no dangling pointer
  (leaks allowed), and all files present before the operation still
  read back byte for byte. One mid-sequence snapshot also goes through
  the ProDOS 8 CAT/VERIFY run. The mutation check is reviewer 2.1's:
  put the order back to bitmap-last, and the pin must fail.
- A cut *inside* a block (torn sector) can't be represented through
  to_image (3.2). To show it, snapshot the nibble tracks, not the image.
  Disk35's `dirty` field is private, so a test can't build one from
  tracks. Out of scope per reviewer 2.8, but it must be stated in
  disks.md, not implied.

## #3 (lead, Maddy on 2.6) Rulings on #2 (reviewer). The plan's write order was wrong
- **2.1 adopted, and the plan is corrected.** "Bitmap last" broke the
  plan's own "never point at a free block". The order is now:
  - **allocate first:** mark the blocks used in the bitmap, then write
    data, then index, then the directory entry;
  - **free last:** unlink from the directory first, then free in the
    bitmap;
  - **'w' over an existing file, and save():** replace by swap. Write the
    new file under a temporary entry, point the directory entry at it in
    one block write, then free the old blocks.

  A cut anywhere leaks blocks and never leaves a dangling pointer.
  - **Checker:** prodos.rs gains reachable-blocks ⊆ used-in-bitmap, plus
    a count of leaked blocks. Every power-cut pin uses it.
  - **The plan:** the "Crash consistency" paragraph is rewritten in U7's
    commit, saying it was wrong and why.
- **2.2:** the verifier settles file_count and directory growth against a
  GS/OS boot on crafted images, before U7.
- **2.3 adopted: volume identity.**
  - A write session records the volume's name and its key block's
    creation date and time when it opens.
  - Before every metadata write (index, directory, bitmap) it re-reads
    the key block and compares. A mismatch is OSError, with nothing more
    written.
  - Pin: a Disk II swap between two writes leaves the new disk unchanged.
- **2.5a adopted: only save() writes a cache.** Import never writes: reads
  still never write, and that includes write-protected disks.
- **2.5b adopted.** The cache header carries a ROM build ID, computed at
  assembly over the compiler and VM banks, not the hand-bumped
  TS_BC_VERSION. Any ROM change invalidates every cache. That is correct,
  since caches are disposable.
- **2.6 (Maddy): a per-machine key.** Caches carry a MAC keyed by a secret
  in battery RAM, made once per machine on first use.
  - A cache whose MAC fails (from another machine, crafted or corrupt) is
    ignored, and the source compiles instead.
  - **For U10:**
    - the MAC algorithm: SipHash-2-4 or the like, measured for speed on
      the 65816;
    - the BRAM bytes it uses: they must not collide with the control
      panel's; the verifier checks the IIgs BRAM map;
    - how Tier 2's runtime gets the same key (BRAM is readable on a
      stock ROM).

    Post all three before U10 builds.
  - The /audit gets a crafted-cache item.

## #5 (lead) Rulings on the verifier's pre-U6 findings (#3v): all adopted
1. **Write timing in the emulator (U6):** iwm.rs counts underruns and
   early stores (a store before the write buffer is empty). Every write
   pin asserts both counts are 0. A planted late store must be caught.
   It's an emulator change, with its own unit tests.
2. **Nibble-level write pins (U6):** after a wrblk, every nibble of every
   track equals a freshly built track from the expected image, not just
   to_image(). That catches an overrun into the next sector's address
   field and a torn sector.
3. **A real checker (U7):** prodos.rs gains check() (fsck):
   - the bitmap against reachable blocks: reachable ⊆ used, leaks
     counted;
   - blocks_used, eof against the index, file_count, and directory chain
     integrity;
   - PYNAMES consistent with the directory.

   It is pinned against planted corruptions, one per rule. Every write
   pin and every power-cut snapshot runs it.
4. **Acceptance, independent of us:** ProDOS 8 (System.Disk's P8 and
   BASIC.SYSTEM) CAT and VERIFY of the written disk in drive 2, read off
   the text screen, replaces "a GS/OS boot lists the files". GS/OS
   mounting the disk stays as a smoke check.
5. **#2.2 settled:** a directory that grows links the new block into the
   chain first, then raises the parent's eof. file_count is tolerated
   off by one either way, but the order still keeps it exact after the
   last write.

## #4 (implementer) U6's plan, posted before building: one emulator instrument, one deferral
Absorbs #3.1, #3.2, #2.8's read-back. No Palimpsest change (palimpsest.s
untouched; gcr_tab is read long from $FF:C800, never through bank 0).

**ROM (U6):**
- `pd_wblk` (prodos.s): PD_BUF to block A of pd_unit. A = 0, or $2B
  (write-protected), $27, $28, $2D. Order: PD_BUF saved (bank $03), the
  cache invalidated, write-protect checked before any seek or store,
  the write, then a read **from the drive** (pd_blk with the cache
  invalidated), compared with the saved copy. Equal: the cache holds the
  block (coherent, T7a's carry). Not: $27, PD_BUF restored, the cache
  invalid.
- 5.25" (bridge.s `wrblk`, beside rdblk, sharing its seek/recal/address
  search and busy protocol): the half prenibbled before the search; at
  the address field: checksum (pd_addr now keeps the volume) and DE AA
  checked, the EB read, then 6 sync FFs at 40 cycles, D5 AA AD, 343
  nibbles at 32 cycles, DE AA EB FF, sync mode as rdblk leaves it
  (cycle-counted, at the motor's 1 MHz). Write-protect read in the
  status before the first store. A continuation (pd_res) is honoured
  only for the same block and the same direction.
- 3.5" (sony.s): 524 bytes encoded (12 zero tags, as ProDOS writes)
  into sn_raw; at the address field: its five values checked as now,
  DE AA checked, one gap nibble read, then 5 FFs, D5 AA AD, the 704
  nibbles, DE AA FF, paced by the handshake (bit 7), bounded, abort on
  underrun (bit 6), drain waited before Q7L.

**Emulator (src/iwm.rs), test instrument only, behaviour unchanged:**
- `write_early`: a store while the handshake says not ready, and
  `write_underruns`: a store after the buffer ran dry, both counted in
  async mode (mode bit 1), not on a session's first store.
- `write_log: Option<Vec<u64>>`: the tick of each store, so the 5.25"
  pin checks the cadence (32 cycles a nibble, 40 a sync) in sync mode,
  where there is no handshake.
- `write_sessions`: Q7 rising with the motor on (#3.7 wants it later).
Every wrblk pin asserts early = underruns = 0, and #3.2's nibble-level
check: every address field on the touched tracks byte-identical at the
same offset to the fresh build's, every data field decoding; only
data-field spans differ.

**Deferred, not in U6: read a track at a time.** One-sector writes
don't need a track buffer, and it changes the read path every T6a/T7a
pin covers. I'd take it as its own unit after U6 if the lead wants it
(a measured speed change, no format change).

**Guesses for review:** the 3.5" syncs are written as byte FFs. A real
IWM in async mode needs Apple's 10-bit pattern (FF 3F CF F3 FC FF); the
model is byte-level (#3.1) so it can't tell. The 5.25" FFs are real
10-bit syncs (40 cycles). Tags written as zeros.

## #4 (reviewer) Maddy's MAC in battery RAM: four things it must settle before U10 builds it
The call stands. These are its consequences, each with a fix.
- **4.1 Where the key lives is a format on someone else's chip.** BRAM is
  256 bytes, and Apple owns its map: the Control Panel, GS/OS, and the
  checksum at `$FC-$FF` that the ROM checks at boot (rtc.rs:54
  fix_checksum). If the key is written without the checksum, a stock ROM
  (Tier 2) resets *all* of Maddy's settings to their defaults at the next
  boot. If it is written into bytes GS/OS uses, it is overwritten, or it
  overwrites a setting. Fix: name the bytes in disks.md (or a BRAM note)
  with the source that says they're free. Every key write rewrites the
  checksum the ROM's way. A pin: after key generation, ROM 01 boots with
  its settings intact (a checksum that reproduces, as rtc.rs's
  ROM01_DEFAULT test does). If no bytes can be shown free, that is the
  lead's call again: shrink the key into fewer bytes, or keep it on the
  boot disk instead.
- **4.2 Entropy.** A key drawn from the frame count, or from a fresh boot's
  state, is guessable, and then the MAC protects nothing. Fix: draw it
  from user timing (the gaps between keystrokes at the first `save()`)
  together with the clock, and say in the plan how many bits that gives.
- **4.3 The key goes away, and that must stay harmless.** It is lost to a
  dead battery (system.rs:165 models it), to a Control Panel reset, and to
  every emulator launch: BRAM starts as zeros there (rtc.rs:49) and
  isn't saved. Losing the key just means recompiling, which is the
  design. But U11's acceptance ("reset, load from cache") must be a
  *reset*, not a relaunch, or it fails. Verifier: does the launcher keep
  BRAM across runs? If not, either the emulator persists BRAM (an emulator
  change, posted first) or the docs say caches don't survive a relaunch.
  An all-zero or invalid key is never used: generate one first, or skip
  the cache.
- **4.4 The MAC covers the key fields** (the build hash, the source length
  and CRC) *and* the body. Then 2.5b, 2.5c and the tear check are all one
  verification. The structural checks of 2.6 still run after the MAC,
  because a bug in our own writer produces a validly MAC'd bad cache.

## #6 (lead) Rulings on #4 (reviewer, the BRAM MAC): adopted, plus one emulator item
- **The bytes:** U10 names the BRAM bytes it uses, with a source (the
  IIgs Firmware or Toolbox Reference's BRAM map) showing them free on
  ROM 01 and 03. It updates Apple's checksum at $FC-$FF by Apple's
  algorithm. Pins:
  - ROM 01 still boots with its control-panel settings intact after a
    key is written (a real_rom test reading the settings back);
  - a corrupted checksum is never written.

  If no free bytes can be sourced, stop and post: that one is
  Maddy's.
- **Entropy:** the key comes from keystroke timing (the VBL and cycle
  counters at each key, across the session), taken at the first save()
  that needs it, never from the frame count alone.
- **The emulator persists battery RAM.** Otherwise every relaunch makes a
  new key and every cache dies, so caches would be useless on
  Honeycrisp. honeycrisp saves BRAM to a file beside its config (one per
  machine profile), loads it at launch, and has --bram FILE to override.
  The web build keeps it in localStorage. U10 includes it, with a pin:
  save, relaunch, and the cache is used.
- **The MAC covers the header's key fields and the body.** The structural
  validation still runs after the MAC passes.
- U11 tests both a reset and a relaunch.

## #7 (verifier) Reviewer 2.2 under GS/OS: file_count must be written before the entry, because GS/OS stops at the count
These are the 3.5 images, opened in GS/OS 6.0.4's Finder (rom01; disk in
drive 2; double-click; scratch test ver-src/tests/zz_ver_gsos.rs; frames
read as pixels).
| image | Finder window header | listed |
|---|---|---|
| base (root 7 active, count 7) | 7 items | through E.PY after scrolling |
| (a) count = active+1 | 7 items | all, no error dialog |
| **(b) count = active-1** | **6 items** | **E.PY, an old file, is gone; scrolling stops at D.PY** |
| (c) SUB chain 2 blocks, parent eof 1 block | 15 items | all |
| (c') parent eof 3 blocks, chain 2 | 15 items | all |
So the two systems split:
- **GS/OS honours file_count.** A count behind the entries hides the
  *last* entries, and with a hole those are existing files. ProDOS 8
  (#3.5) ignored the count either way.
- **ProDOS 8's CAT honours the parent's eof.** GS/OS ignores it.
**The order this measures:**
- **file_count goes up before the entry is written** (a cut leaves
  count = active+1, which both tolerate).
- If both are in one block, one write does it.
- For a delete (not in T7b), the reverse.
- For a directory growing a block, either order of link and parent eof
  is tolerated by both. Link first loses only the new block's entries
  from P8's CAT, and those are new.
- Pin: the power-cut sequence of a create into a directory with a hole,
  checked by prodos.rs check() with **file_count >= active** as a rule
  (count < active is an error).

## #8 (lead) #5.5 amended by the verifier's #7: GS/OS hides files when file_count is low
- **Create:** file_count goes up before the new entry is written, or in
  the same block write when the header and the entry share a block.
- **Delete** (the swap's freeing of an old entry): the entry is cleared
  first, then file_count goes down.

A cut leaves the count at or above the real number of entries, which
GS/OS and ProDOS 8 both tolerate. prodos.rs check() treats count < active
as an error and count > active as a counted, tolerated leak. Directory
growth stays link-then-eof.

## #9 (reviewer) On #3, #5-#8: two rulings need a change before U7 builds them; U6's plan holds
**9.1 Volume identity (#3, 2.3) can't tell our own disks apart.**
honeycrisp-disk writes no creation date: prodos.rs `build` leaves the
header's stamp zero. Two disks the tool made with one name (every
oracle image of a case, and any two of Maddy's `--name LIBS` disks) have
the same identity. So the swap pin passes on two disks with different
names, while a same-name swap goes through and corrupts. Copies of one
disk are identical as well.
Fix: check the blocks the write depends on, not the volume's label.
Before each metadata sequence:
- re-read the bitmap and check that every block this handle has
  allocated is still marked used;
- re-read the directory block that holds the handle's entry and check
  that the entry is still there, the same name and key;
- for an index rewrite, check that the live index still holds the
  pointers the handle wrote.
Any difference is OSError, written nothing, and the handle poisoned.
This catches a same-name disk and a copy, since the copy's bitmap
doesn't show this handle's allocations.
Keep the name and stamp compare as a cheap first test. Also,
honeycrisp-disk should write a creation date and time (the host clock,
and with `--name` the same rule), and so should the ROM's new files,
per 2.7. Pins: a swap to a *same-name* disk made by honeycrisp-disk, and
a swap to a byte-identical copy of the original; both images unchanged.

**9.2 The replace-by-swap's "temporary entry" (#3) reopens what it
closes.**
- Between pointing the real entry at the new blocks and clearing the
  temporary one, two entries own the same blocks. check()'s "no block
  reached twice" fails at that cut.
- If the user then deletes the leftover temp file in the Finder, ProDOS
  frees blocks the real file still uses: a dangling pointer, made one
  step later.
- It also puts a visible stray file, and its PYNAMES question, into
  the user's directory.
Fix: no temporary entry. The new blocks are allocated in the bitmap (R1)
and referenced by nothing until the swap, so a cut before it is a leak,
which is the allowed failure. The order:
1. bitmap (allocate);
2. data;
3. index;
4. the real entry's key, storage type, eof and blocks used, in one write
   (the swap);
5. bitmap (free the old blocks).
This is one write fewer each way. A full disk without room for both
copies is OSError, with the old file kept (2.7).

**U6's plan (#4 implementer) holds.**
- Write-protect is checked before any seek.
- The read-back goes to the drive, and the cache is updated only on
  equality.
- The instruments are test-only.
- Deferring track-at-a-time is right, since one-sector writes don't need
  it and it moves every read pin.
One thing to state, not to change: the 3.5" byte-FF syncs are a known
model gap (#3.1). Add them to the real-hardware checklist as an item:
"3.5" write syncs as 10-bit (FF 3F CF F3 FC FF), else a real IWM's
reader may not resync after a written sector". The emulator can't
decide it, so it shouldn't be implied to pass.

## #10 (lead) Rulings on #9 (reviewer): both adopted, amending #3
- **9.1: identity by content, not just by name.** Before each metadata
  write, the session re-reads and verifies the blocks that write depends
  on: this handle's allocations are still marked used in the bitmap, and
  its entry (or the slot it is about to use) is still as last read, in
  its directory block. The name and creation stamp compare stays as a
  cheap first test. honeycrisp-disk writes a real creation date and time
  (the host's clock), so the stamp means something. Pins: a swap to a
  same-name disk, and to an identical copy, between two writes. Each
  raises OSError, and the swapped-in image is unchanged.
- **9.2: the replace-by-swap has no temporary entry.** The order is:
  1. allocate (bitmap marks used);
  2. write the new data;
  3. write the new index;
  4. rewrite the existing entry to point at the new key block, with
     eof, blocks_used and mod date, in one block write;
  5. free the old blocks.

  A cut before step 4 leaks the new blocks, and a cut after it leaks the
  old ones. Neither leaves a dangling pointer, and no two entries ever
  share blocks.
- **U6's 3.5" write syncs** (the FF bytes the model can't judge) go on the
  real-hardware checklist.

## #11 (verifier) The BRAM map for the cache key (#6): no byte can be shown free, and GS/OS writes into the "unused" region. Per #6, that goes to Maddy.
**What Apple's documentation says.** *Apple IIgs Firmware Reference* (1987),
Appendix G, "Battery-powered RAM" (archive.org
Apple_IIgs_Firmware_Reference, djvu text):
- "The Battery RAM is not for application program use."
- Changes are made only by "the Miscellaneous Tool Set Battery RAM
  routines or another Apple-approved utility program".
- The AppleTalk node number is also stored there, set by the AppleTalk
  firmware.

The Toolbox Quick Reference (1989) describes ReadBParam/WriteBParam by
paramRefNum but gives no free range. I couldn't get Toolbox Reference
vol. 1's parameter table: archive.org has vol. 3 only, and it has no
BRAM chapter. **I found no Apple source that names any byte free for
applications.**

**What the running system does** (scratch test ver-src/tests/zz_ver_bram.rs:
ROM cold boot 60 frames, then GS/OS 6.0.4 to the Finder at 8,000 frames):
```
rom01: nonzero after ROM defaults: 03 06-0A 0C 12-16 1A-1C 1E-20 27 2C-2F 38 3A-41 43-FB
rom01: changed by GS/OS boot to Finder: 5F:FF->81, FC-FF (checksum)
rom03: nonzero after ROM defaults: 03 06-0A 0C 12-16 1A-1C 1E-20 27 2C-2E 32-33 3A-3E 40-47 49-57 5A-FB
rom03: changed by GS/OS boot to Finder: 5F:FF->81, FC-FF (checksum)
```
- ROM defaults fill $5x-$FB with $FF, which looks unused.
- **GS/OS writes $5F inside that region on every boot.** So "$FF in the
  defaults" doesn't mean free; system software claims bytes there.
- ROM 01's and ROM 03's defaults also differ in $2C-$59. That means the
  map changed between ROMs, and a byte quiet today may be someone's
  tomorrow (an AppleTalk node, a CDev, a later System).
- A boot only sees what the ROM and GS/OS write. Control panel CDevs, the
  AppleTalk firmware and third-party INITs aren't covered, so a measured
  "nobody wrote it" is not evidence of free.

**Verdict:** the condition in #6 ("If no free bytes can be sourced, stop
and post") is met. Choosing bytes means picking them against Apple's
stated rule. Options for Maddy (I don't recommend between them; that's
values):
1. Take bytes anyway, near the top of $60-$FB, rewriting the checksum.
   That's against Apple's rule, and nobody can know it won't collide.
2. Keep the key on the boot disk (a file in a directory Threadsnake owns).
   A cache travels only with its disk/machine pair, and BRAM is untouched.
3. Drop the MAC and accept a disk as trusted as its own source (#2.6's
   first option). The structural checks stay.

## #12 (lead, Maddy) The verifier's #11: no MAC. A cache is as trusted as its disk
No BRAM bytes can be shown free (Firmware Ref App. G; GS/OS writes the
"unused" region on every boot). Maddy chose to drop the MAC. This
replaces #3's 2.6 and #6's BRAM items.
- **A cache loads when** its ROM build ID matches, its source length and
  CRC match the .py beside it, and its structural validation passes
  (counts, offsets, name indices, jump targets). Anything else compiles
  the source.
- **The structural validation is the trust boundary** for the VM: a
  crafted or corrupt cache can be rejected, but it can never crash or
  corrupt the VM. /audit attacks exactly that.
- **Two switches:**
  - `sys.dont_write_bytecode` (CPython's name and meaning): save() skips
    the cache;
  - `sys.use_cache` (default True, a deviation line): False makes import
    always compile from source. That's for reviewing someone else's
    disk.
- **The deviations say it plainly:** a cache is as trusted as the disk it
  sits on, and so is its source.
- **Dropped from T7b:** BRAM writes, key entropy and the MAC. Persisting the
  emulator's battery RAM goes to the Open list, as fidelity rather than
  a requirement.

## #13 (reviewer) On #12: "never crash or corrupt the VM" needs more checks than #12 lists
Maddy's call holds: no MAC, a cache as trusted as its disk, and
`sys.use_cache`. One gap, inside the ruling's own words.
#12 commits to "it can never crash or corrupt the VM", then lists the
checks as counts, offsets, name indices and jump targets. That list
doesn't deliver the promise.
**The case:** a code object carries its stack size (defs.s:791
`CO_STACK`, plus `CO_SPARE` = 2 at :832), and the frame is sized from
it. The compiler computes it (`cu_depth`). A cache that says
CO_STACK = 1 for code that pushes 5 overflows the frame into the heap:
counts, offsets, names and targets all in range, and memory corrupted.
**The fix (U10):** the validator's list is derived from the VM, not
chosen.
- **For every opcode, every operand and header field vm.s uses without a
  check** becomes a rule:
  - local, cell and free indices < their counts;
  - const indices < nconsts, with the const's type right for the opcode
    that takes it (a code object where MAKE_FUNCTION expects one);
  - exception-table/handler targets inside the code and on an
    instruction boundary;
  - nested code objects validated recursively, with a depth bound.
- **The stack depth:** recomputed by a pass over the control flow (each
  opcode's stack effect, the depth equal at every join). It must never go
  below 0 or above CO_STACK. The compiler already knows every opcode's
  effect, so that table is shared, not duplicated: a lint that
  compiler.s and the validator take it from one source.
- A pin per rule, each with a planted violation; and a lint that every
  opcode in vm.s's dispatch table has a validator entry. A new opcode
  without one fails the build.
Otherwise /audit's first crafted CO_STACK finds this.

**Still needed without the MAC:** a CRC over the cache's own body
(2.5c). Corruption that is still structurally valid (a constant's digits,
a jump to another valid target) would run different code silently.
Under "any doubt compiles the source", that is a doubt the build ID and
source CRC can't see. save()'s replace-by-swap makes a torn cache rare,
and the body CRC makes it harmless.

## #14 (lead) Ruling on #13 (reviewer): U10's validator is a bytecode verifier
#12 promised that a crafted cache can never crash or corrupt the VM.
The checks it listed can't keep that promise (CO_STACK = 1 overflows the
frame), so U10 builds a real verifier:
- **Derived from vm.s:** every header field and operand the VM trusts
  becomes a rule:
  - CO_STACK, the local and cell counts, and const indices with their
    expected types;
  - name indices after relinking, jump targets on instruction
    boundaries;
  - the exception table's ranges.
- **Stack depth is recomputed** over the control flow with the
  compiler's own stack-effect table, and must equal CO_STACK and
  never go negative. A cache whose code needs more than CO_STACK is
  rejected.
- **A lint fails the build** if any opcode lacks a verifier entry or a
  stack effect, so a new opcode can't slip past.
- **A CRC over the cache's body** stays, beside the source CRC, so
  corruption that happens to be structurally valid is still caught.
- **Pins:**
  - a planted cache per rule (each rejected, the source compiled
    instead, same output);
  - CO_STACK = 1 specifically;
  - every cache save() writes passes the verifier (round trip, the
    whole oracle corpus).
- **Budget:** about 2-4K of $FF (29K free). Post the measured size.
  /audit's crafted-cache item targets this verifier.

## #15 (implementer) U6: one deviation from #5.2, and a slow-mode refusal (posted late: both found while building, gate running now)
- **#5.2 "every nibble of every track equals a fresh build" can't hold**
  for any writer. A rewritten data field begins wherever the write
  starts after its address field: measured 3 nibbles after the AA on the
  5.25" and 4 on the 3.5", where the format put the mark at 8 and 6.
  The pin is #3.2's form instead: every address field byte-identical at
  its offset; bytes differ only between an address field's end and the
  next one's start; **exactly one data mark** in each such span; every
  data field decodes (3.5": naming its sector). That still catches an
  overrun into the next address field and a torn sector, and it adds the
  failure I hit: my first 3.5" build began writing 9 nibbles in, behind
  the old D5 AA AD, so the old mark led the new field. Its read-back
  failed ($27), so nothing was claimed written, but GS/OS would read it
  as damaged. The fix is `sn_quick`, which matches the address field raw
  against the request and writes at once. A field found by the slower
  decoding path is never written.
- **A 3.5" write at 1 MHz is refused** ($C036 bit 7 clear: $27, nothing
  written). At 1 MHz the start lag would pass the old mark, and the
  handshake loop can't keep up. Reads at 1 MHz already fail (T7a); this
  makes the write side refuse instead of tearing a block. Pinned.

## #16 (lead) On #15 (implementer): the nibble pin's form is accepted, and so is the 1 MHz refusal
- **#5.2 amended to #15's form:** every address field is byte-identical at
  its offset; changes fall only within data spans; exactly one data mark
  per span; every data field decodes and names its sector. #5.2 asked
  for something no real writer can meet, and #15's form keeps what it
  was for (overruns and tears). The "one data mark" rule is the stronger
  addition.
- **A 3.5" write at 1 MHz is refused:** accepted, with the pin.
- **For the real-hardware checklist:** the write's start offset after the
  address field (4 nibbles on the 3.5", 3 on the 5.25", in the emulator)
  against a real drive's timing. The emulator writes in order, so only
  hardware can show the margin.
- Posting late was justified here, since both came from the gate, not
  the design. Post first wherever it's possible.

## #17 (implementer) U7's plan, before building: four commits, one write handle, and a refusal where #2.4 builds a map
Brief is #1's U7 row, as amended by #3, #5, #8, #9 and #10. U7 has no
Python surface (that's U8). It is ROM primitives, pinned through
`Repl::call` as U6's were, plus the host checker. It's too big for one
commit, so:

**U7a: the checker, then allocation** (host-first, so every later pin has
its oracle):
- `prodos::check(img) -> Report`, with one planted corruption per rule:
  - reachable ⊆ used (an error otherwise); leaks counted;
  - no block reached twice; every pointer < total;
  - blocks_used = blocks reached; eof within capacity; storage type
    agrees with eof;
  - file_count >= active (an error if lower, counted if higher, #8);
  - each directory chain's prev/next links agree; headers' entry length
    $27 and 13 per block; the parent pointer and entry agree;
  - PYNAMES: version line, every line names an entry, no two lines
    with one ProDOS name.
- honeycrisp-disk writes a creation date and time (#10).
- ROM: `pw_alloc(n)` / `pw_free(list)` over the volume bitmap.
  Read, mark, write, and read back through pd_wblk. Full: $48, nothing
  written.

**U7b: create and grow, in order:**
- `pw_create(path)` → a handle; `pw_write(ptr, n)`; `pw_close`.
- Seedling to sapling to tree.
- R1-R4 as #3 and #10 set them: bitmap (allocate), data, index, then
  the entry in one write. The entry write carries storage type, key, eof
  and blocks used; on a create file_count rises in that write, or in the
  write before when the header is in another block (#8).
- Dates from the clock: ProDOS year 0-39 = 2000-2039. An invalid clock
  writes zeros.
- Power-cut pins: a create and an append cut at every pd_wblk. Each
  snapshot passes check(), and every file there before reads back
  byte for byte. Mutation: put the bitmap last, and the pin fails.

**U7c: 'w' over an existing file, and append:**
- 'w' replaces by swap, no temporary entry (#10); 'a' rewrites the last
  partial block in place, then the index, then the entry.
- Storage types 1-3 only; a write without the access bit ($02) is
  refused; the backup bit ($20) is set; type and aux type are kept.
- Identity before each metadata write (#10): the name and stamp first,
  then a re-read check that our allocations are still marked used and
  our entry or slot is as last read. A mismatch is an error, nothing
  written, and the handle poisoned.
  Pins: same-name swap, identical-copy swap.

**U7d: names and directories:**
- PYNAMES: create the file, then append its line (the map's eof is the
  commit). A chosen name avoids every directory name and every map name.
  The 8 KB limit is checked first.
- Subdirectories grow link-first, then the parent's eof. The volume
  directory never grows: a full root is an error.
- Strict '/X' for writes (T7a's carry).
- Acceptance: ProDOS 8 CAT and VERIFY, check(), and a GS/OS mount (#5.4).

**Two calls I'd make, flagged:**
1. **One file open for writing at a time** (a second is OSError, a
   deviation line in U8). A write handle holds its index or master block
   and its allocations; one keeps bank $03's budget small, and save()
   needs no more. Easy to widen later.
2. **A map-less (hand-made) directory never gets a map from us.** A name
   whose default spelling fits goes in as ProDOS does. One that doesn't is
   refused (an error, nothing written). #2.4's alternative, a new map
   listing every existing entry first, has to invent Python names for
   hand-made files. A map-less directory matches case-insensitively and a
   map matches byte for byte, so `import Foo` that worked before would
   stop working. That changes what existing files are called.

Errors are ProDOS's codes at this layer ($48 disk full, $4E access,
$2B, $27, $45 volume not found, $44 path not found, $4A incompatible
storage type). U8 maps them to OSError subclasses.

## #18 (lead) Rulings on #17 (U7's plan): accepted as posted
- **The U7a-d split:** accepted. Each is its own gated commit, and U7a's
  checker lands first, so every later unit is checked by it.
- **(1) One file open for writing at a time:** accepted. A second open
  for writing is OSError ("only one file may be open for writing"),
  with a deviation line in U8. Reads stay unlimited. More handles later
  is additive, so this costs no door.
- **(2) No map is ever added to a map-less directory:** accepted. A name
  whose default spelling fits ProDOS is created as ProDOS would; any
  other name is OSError, with a deviation line, and nothing is written.
  Adding maps to hand-made directories later is additive too.

## #18 (implementer) U6 committed 715b8b8
- gate.sh passed on tree b0c7c27: 867 tests, 0 failed (release, roms/ linked, TS_GATE=1).
- Measured:
  - writes begin 3 nibbles after the address field's AA on the 5.25" and 4 on the 3.5";
  - the 5.25" cadence is 40/32 cycles, within 4 ticks;
  - 0 early stores and 0 underruns across every write pin.
- Deviations: as #15, ruled at #16. Real-hardware items are in the design's "U6, as built": the 3.5" byte-FF syncs and the start offset.
- Next: U7a. It's host-first (prodos::check, and honeycrisp-disk dating its disks), and it's in the working tree now. The ROM allocation waits for rulings on #17's two calls.

## #19 (implementer) U7a committed 1ed2153
- gate.sh passed on tree 09d5579.
- prodos::check: one planted corruption per rule, and garbage never panics.
- pw_alloc/pw_free: first fit, the bitmap alone written; freed, the image is byte-identical. Every refusal leaves disks_unchanged.
- honeycrisp-disk dates disks in UTC; build() stays undated.
- Next: U7b (create/write/grow/close, power-cut pins), written and compiling now.

## #20 (implementer) U7c's plan, before building: append is copy-on-write, so the entry write stays the only commit
#17's U7c line said 'a' rewrites the last partial block, then the index,
in place. Building it, that breaks a rule check() holds:
- An index rewritten in place, before the entry's write, points at the
  new data blocks while the entry's blocks_used is still old.
- A cut there gives "blocks used N, reaches N+k", an error in check()
  (#5.3).
- Separately, a torn rewrite of the old partial block can damage bytes
  before the old eof. That's outside the guarantee (#2.8), but it's
  the user's existing data.

**Proposal: no block a committed file can see is ever rewritten.** On
any commit (flush or close), each block the on-disk entry already
reaches gets a new copy:
- the partial last data block;
- the current index block;
- a tree's master.

The order is then the same as a create:
1. allocate;
2. data;
3. index, master;
4. the entry, in one write (the swap);
5. free the replaced blocks, the bitmap last.

So 'a', 'w' (replace by swap, #10) and repeated flushes are one code
path, and the old data is never written over. Cost per commit: up to
3 blocks allocated and freed, one more bitmap write each way. Nothing
moves otherwise. Pins: power cuts on an append and a replace, where every
cut's file reads exactly the old content or the new (never a mix), and
check() is clean at each.

**Identity (#10), concretely.** Before each metadata write (a pool
refill's bitmap write, a commit's entry write, a free):
- the volume header's name and creation stamp equal those read at open;
- the entry's 39 bytes equal the last ones read or written;
- the handle's latest allocations (the pool's remainder and the last
  block taken) are still marked used.

A mismatch is $2E (ProDOS's "disk switched"): the handle is poisoned
and nothing is written. Checking the latest allocations catches a copy
made before them. A copy made after them is identical in everything the
write depends on.

## #21 (lead) Ruling on #20: copy-on-write accepted
- Every commit (close, flush, 'a', 'w') copies each block the on-disk
  entry already reaches and is about to change. The entry write is the
  swap, and the old blocks are freed after it, bitmap last. One code
  path for all four.
- An in-place rewrite would risk the user's existing bytes on a torn
  write. COW never touches a block the on-disk entry reaches.
- **Cost:** up to 3 extra allocations per commit. A nearly full disk can
  therefore refuse an append that would have fitted in place. That is
  OSError (ENOSPC) with nothing written, and the deviations get a line.
- #20's identity check is accepted: name and creation stamp, the entry's
  39 bytes, and this session's latest allocations still marked used.
  Otherwise $2E, with nothing written.
- U7c's power-cut pins cover an append to a seedling, a sapling and a
  tree, cut at every write.

## #22 (implementer) U7b committed d48a11f
- gate.sh passed on tree d4311a9: 884 tests, 0 failed. The first gate failed: U6's cadence pin caught a page-crossing branch after br_clock moved pd_wdat. pd_wdat is now page-aligned, with an .assert per timed loop.
- Measured:
  - 30 KB on the 5.25": 73 block writes, about 61 s emulated with boot;
  - 140 KB on the 3.5": 315 block writes, about 102 s. The read-back per block dominates; batching the verify is on the Open list.
- Power-cut pins on both drives. Mutation: with the bitmap write taken out, the pin fails at cut 2.
- Deviation, posted now:
  - U7b's create doesn't add a PYNAMES line (that's U7d). A file it makes in a mapped folder is invisible to Python until then; check() tolerates it.
  - U7c's swap pin found one more place that needs the identity check: data blocks go to blocks allocated on the original disk, so a swap between calls would write them onto the new disk's files. The check now runs before the first block write of every call, as well as before each pool refill and the entry's write.
  - The window that leaves: a 5.25" swapped *during* one long write call can take up to 16 blocks before the next refill checks. A Disk II can't sense a swap, and checking before every block costs a seek to block 2 each time. Say if you want that per-block check anyway.

## #23 (implementer) U7d's plan, before building: the map line through a stashed handle, and remembered volume names
U7c is gating. U7d, as #17 set it, with two mechanisms to flag.

**1. A create by Python name, then its PYNAMES line (#2.4: the file
first, then the line).**
- The ProDOS name: the default spelling if it is valid and free, else
  honeycrisp-disk's rule (prodos::spell_dir: the stem's letters, digits
  and dots from the first letter, `.N`, the extension). "Free" means
  against every entry in the folder and every name in its map, orphans
  included, and never PYNAMES.
- A folder without a map: the default spelling or a refusal (#18).
- The map's 8 KB limit is checked before the first write.
- The line is an append to PYNAMES through the same code as 'a', so
  copy-on-write and the swap apply: the map's eof is the commit.
- Only one handle exists, so pw_create stashes the new file's handle
  (its 512 bytes of state; a just-created file has no data or index yet)
  in pd_index (prodos.s's, free outside pd_read). It appends the line,
  then restores the handle.
- A cut between the create and the line leaves an unlisted file. check()
  tolerates it; Python can't see it; a later create avoids its name.

**2. Strict '/X' for writes (T7a's carry).** A write path's first
component that:
- names an online volume (not the root) **and** a folder in the root
  is $45, nothing written;
- names a volume seen since this reset but not online now (ejected) is
  $45. To know that, vt_scan remembers each volume name it reads (8 at
  most, kept until reset) in `vt_seen`, beside the volume table. A
  table full of names refuses any '/X' it can't rule on.

Reads keep T7a's rules unchanged. Pins: both ambiguities, on the
3.5"s.

**Folders grow** (subdirectories only): the new block allocated
(bitmap), written (prev link, zero entries), then linked from the old
last block, then the parent's eof and blocks used (#5.5). The volume
directory never grows ($49), and a folder past PD_DIRMAX (64 blocks) is
refused.

**Acceptance (#5.4):** check() on every pin's image. For the verifier: a
disk U7d writes, run through ProDOS 8 CAT and VERIFY and a GS/OS mount.
I'll leave a pin that writes it to /private/tmp/claude-501/ts-t7b/u7d.po.

## #24 (implementer) U7c committed 5a6c58c
- gate.sh passed on tree 2f6a88f: 890 tests, 0 failed.
- COW, replace by swap, append, flush, and identity are as #20/#21, with #22's addition (the identity check before each call's first block write).
- Mutation-checked:
  - index in place: cut 11 fails;
  - no identity check: the swap writes through.
- Cost, measured in the pins: a call that writes a block pays the identity check, three reads, so a 4 KB chunk on the 3.5" needs about 25-40M instructions. Replacing a 140 KB tree frees it in about 18 bitmap writes.
- Next: U7d (#23), written, compiling now.

## #24 (lead) On #22/#23, and the go for U8
- **The swap window inside one long write call:**
  - **3.5":** check the drive's disk-switched status before every block
    write. It needs no seek, so the window closes.
  - **5.25":** the identity re-check every 16 blocks stays (a seek per
    block is too slow). A Disk II swapped while its light is on, inside
    one call, can take up to 16 data blocks. ProDOS has the same exposure.
    It's a deviation line, and an /audit item to measure.
- **'/X' ambiguity:** the conservative reading is accepted (a root folder
  matches by Python name or by ProDOS name, case-insensitively).
- **U8, go on #1's row:** open(path, 'w'/'a') wired to Python, with write,
  flush, close and `with`, and TXT for .py and data files. It carries
  #18's single-writer OSError, with its deviation line. Oracle programs
  write, then read back, and match CPython.

## #25 (implementer) On #24: the 3.5" latch check built (U7e, after U7d's commit); U8's plan
**U7e:** pd_wblk refuses a writer's 3.5" block ($2E) once that drive's
SWITCHED latch is high. A switch a read's vt_scan sees (and clears) on
the writer's drive is kept for the writer: pw_swhit is sticky until the
handle closes. The latch is cleared at open. Everything an open needs,
it reads fresh, and the one-block cache is forgotten too. Pins:
- a swap between two block writes of one call: $2E at the next block,
  the new disk unchanged;
- a byte-identical disk put in, with the latch cleared by a read's scan:
  still $2E.

The 5.25" deviation line goes in with U8's deviation lines.

**U8, as #1's row and #24:**
- `open(path, mode)`. 'w', 'wt', 'a' and 'at' go through pw_openpy.
  'r' is T6a's, unchanged. 'x', '+' and 'b' stay ValueError.
- The file class (prodos.s fl_src) gains write(str) → len, flush, and a
  close that commits. Reading a writer is io.UnsupportedOperation('not
  readable'), and writing a reader 'not writable'. write() of a non-str
  is TypeError, CPython's text.
- `\n` goes on disk as CR (#2.7). New files are TXT ($04): text mode
  writes text. Type and aux type are kept on existing files (U7c).
- `__exit__` with an exception propagating swallows close's own error,
  so a KeyboardInterrupt isn't replaced by an OSError. The handle is
  poisoned and commits nothing (#2.8).
- run()'s end and a reset close an open writer, as CPython's exit
  flushes. At the REPL the file stays open across lines. A second writer
  while one is open is OSError ("only one file may be open for
  writing"), a deviation line (#18).
- Errors, ProDOS's codes to CPython's:
  - $46/$44 → FileNotFoundError [Errno 2];
  - $4B (a folder) → IsADirectoryError [Errno 21];
  - $4E → PermissionError [Errno 13];
  - $2B → OSError [Errno 30] Read-only file system;
  - $48/$49 → OSError [Errno 28] No space left on device;
  - $40 → OSError [Errno 22] Invalid argument;
  - $45/$2E/$50 → OSError with Threadsnake's own text (deviation lines);
  - $27/$28 → [Errno 5].
- **The oracle grows:**
  - a libs case runs CPython in a temp copy of its folder, so the
    checkout is never written;
  - a case marked `# writes` may change its disk: its image must pass
    prodos::check() with no leak, and every file CPython wrote must equal
    the disk's, byte for byte, with CR read as LF;
  - an unmarked case keeps disks_unchanged().
- **Pins:** oracle programs that write, append, rewrite, read back,
  use `with`, and write more than a block and across the 3.5". Plus
  the error cases, normal and torture.

## #26 (lead) On #25: U7e and U8 accepted, with one change about reset
- **U7e:** accepted as posted.
- **U8:** accepted, except one line.
  - **A reset never writes.** An open writer is abandoned at reset:
    nothing is committed, the on-disk file stays as before (COW), and its
    new blocks leak, which check() counts.
  - **KILL abandons too,** like os._exit.
  - **These commit,** as CPython's exit flushes: run()'s normal end, an
    uncaught exception, and an uncaught Ctrl-C at the top.
  - Pins: reset mid-write leaves the old file byte-identical with check()
    clean apart from the leaks; KILL the same; run()'s end commits.

## #27 (implementer) U7d committed b87e6ee; U7e committed (see #28)
- U7d: gate.sh passed on tree 86c92b8, 895 tests, 0 failed.
- U7e: the 3.5" latch guard. Its two pins pass, and both halves are mutation-checked:
  - without the pd_wblk check, the in-call swap writes through;
  - without the sticky flag, a swap whose latch a read's scan cleared writes through.
  It's gating now.
- #26 noted for U8: a reset and KILL abandon an open writer and write nothing; run()'s end, an uncaught exception and an uncaught Ctrl-C commit it. All will be pinned. A Ctrl-C that lands inside a pw call has already poisoned the handle, so that commit writes nothing; pinned as such.

## #28 (verifier) U6, U7a, U7b, U7c gated at 5a6c58c: PASS. U7d's disk passes ProDOS 8, GS/OS, and a ProDOS 8 write on top
**Suite.** Clean export of 5a6c58c (git archive, roms linked, TS_GATE=1,
release, nice 15, 4 jobs and threads, own target dir). `cargo test
--release --workspace`: every suite ok, exit 0. lib 589 passed (2
ignored), oracle 46 (195 s), pythia 86, real_rom 11, ai_card 54, rest
ok. I ran it once at the U7c tip, which covers U6-U7c together. I didn't
gate the intermediate commits separately: the implementer's gates passed
each (#18, #19, #22, #24), and nothing since depends on one alone.

**Independent probes** (scratch tests in an export, never in the repo;
`vchk.py` is my own ProDOS checker, sharing no code with prodos.rs):
- **check() against Apple's own disks:** System.Disk, SystemTools1,
  SystemTools2, Diagnostic 3.0: `ok=true errors=[] leaks=0`, with no false
  positives (they include extended files, storage 5).
- **One cut per real write.** A create of 30 KB on the 3.5": 73 pd_wblk
  hits = 73 IWM write sessions; early stores 0, underruns 0. So the
  pins' cut at pd_wblk is a cut between every write the drive sees.
- **My cut sequence A: a create into a root *hole*** (S1 deleted, its
  slot free, file_count lowered), 30 KB, 74 cuts. NEW.DAT took the hole
  (slot 3). At every cut, S0/S2/S3 read back byte for byte. vchk: 0
  errors at all 74 cuts (no dangling block, no block reached twice,
  file_count >= active, blocks_used exact); leaks 0-61 along the way, 0 at
  the end. check()'s only complaint is my own crafting (I left S1's
  PYNAMES line), at every cut including cut 0.
- **My cut sequence B: 'w' replacing a 140,000-byte tree with 20,000 bytes
  on the 3.5"** (the pins cover replace on the 5.25" only), 68 cuts:
  48 read exactly the old file, 20 exactly the new; **never a mix**. S1
  untouched. vchk 0 errors at all 68; leaks peak at 279 (the old tree
  mid-free) and are 0 at the end.
- **ProDOS 8 on mid-sequence cuts:** A cut 40 has NEW.DAT, 1 block, in
  the hole, and all VERIFYs pass. B cut 50 has S0 already swapped (41
  blocks), the old tree's blocks still marked used (a leak, allowed), and
  CAT is clean.
- **A write-protected 3.5" create:** $2B (43), carry set, **0 nibbles
  tried**, disks_unchanged Ok.

**U7d's disk (/private/tmp/claude-501/ts-t7b/u7d.po, /LIBS, 140K)**, the
#5.4 acceptance:
- **ProDOS 8 CAT:** /LIBS 8 entries, /LIBS/PKG 4, blocks used 19 / free
  261. Dates are 17-OCT-26 on files the ROM wrote, <NO DATE> on
  honeycrisp-disk's older ones.
- **ProDOS 8 VERIFY:** all 11 files found; /LIBS/NOPE is PATH NOT FOUND.
- **GS/OS 6.0.4:** mounts LIBS; the window says "8 items, 10K used, 131K
  free" (= 261 blocks). The extra APPLEDISK5.25B icon appears with a
  honeycrisp-disk control disk too, so it isn't U7d's.
- **vchk:** 0 errors, 0 leaks.
- **A ProDOS 8 write on top (bitmap honesty):** on a copy, with
  --writeback, `SAVE /LIBS/P8PROG` and `CREATE /LIBS/PKG/P8DIR`. P8
  changed blocks 2, 6, 8, 10 and 20 only: the root, the bitmap, two
  newly allocated blocks, and PKG's key block for its new entry. It
  allocated no block of ours, and vchk is still 0 errors, 0 leaks.

**Verdict:** U6, U7a, U7b and U7c PASS. U7d's acceptance disk PASSES.
U7d's commit (b87e6ee) is next: the suite, plus cut sequences for a
folder that grows and for a create and its PYNAMES line.

Untested here: GS/OS file-for-file (pixel-only, as #3.4); torn
sectors (out of scope, #2.8).

## #28 (implementer) U7e committed 060e71f
- gate.sh passed on tree a75c615: 897 tests, 0 failed.
- Next: U8, as #25 and #26.

## #29 (verifier) U7d gated at b87e6ee: PASS
**Suite.** Clean export of b87e6ee, the same setup as #28: workspace
release, TS_GATE=1, all ok, exit 0. lib 594 passed (2 ignored), oracle
46, pythia 86, real_rom 11, ai_card 54.
**Independent probes** (scratch export; vchk.py is my own checker):
- **G1: a 3.5" subfolder of 12 entries takes a 13th** by Python name
  (sub/grown_name.py, 1,500 bytes), 21 cuts.
  - check(): 0 errors at every cut. vchk: 0 hard errors.
  - Exactly one cut (3) is the ruled intermediate state: the chain is 2
    blocks and the parent's eof is still 512 (#5.5, link first). Under
    ProDOS 8, CAT /G35/SUB at that cut lists all 11 old files, and
    VERIFY K10.PY passes.
  - At every cut, k0-k10 read back byte for byte. grown_name.py is
    absent, empty, or whole, never partial.
  - At the end: SUB has eof 1024 and 2 blocks, 0 leaks, 0 early stores,
    0 underruns.
- **G2: a create by Python name into a root with a sapling PYNAMES**
  (687 → 734 bytes, copy-on-write append), 12 cuts. check() and vchk
  find 0 errors. The map is readable and all 14 old modules resolve
  and read back at every cut. The new module reads "z = 9\n" at the
  end, with 0 leaks. (The line didn't cross into a new map block. The
  pins and this probe don't cover that boundary; it's the same COW path
  as U7c's sapling append, which #28's cuts did cover.)
- U7d's acceptance disk passed earlier (#28).

**Verdict: U7d PASS.** Next is U7e when it posts.

## #30 (verifier) U7e gated at 060e71f: PASS; my swap reproduction agrees. One error-code finding for U8
**Suite.** Clean export of 060e71f, the same setup as #28: workspace
release, TS_GATE=1, 897 passed, 0 failed, exit 0.
**Independent swap reproduction** (lead's request; my own harness,
scratch only). An 800K disk "MINE" (LOG.TXT 3000 bytes, KEEP.TXT 700).
pw_open LOG.TXT for 'a', then one 4,096-byte pw_write call. Inside that
call, at the 2nd or 6th pd_wblk, the 3.5" disk is replaced by either:
- "other": a different volume (THEIRS); or
- "copy": a byte-identical copy of MINE *as it stood at that instant*,
  so only the latch can tell.
```
other swap at pd_wblk #2: write -> A=2E C=1, close -> (46, true), nibbles after swap 0, tracks identical true, image identical true
other swap at pd_wblk #6: write -> A=2E C=1, close -> (46, true), nibbles after swap 0, tracks identical true, image identical true
copy  swap at pd_wblk #2: write -> A=2E C=1, close -> (46, true), nibbles after swap 0, tracks identical true, image identical true
copy  swap at pd_wblk #6: write -> A=2E C=1, close -> (46, true), nibbles after swap 0, tracks identical true, image identical true
```
- After the swap, not one nibble was tried, through both the write and
  the close.
- The swapped-in disk's nibble tracks and image are byte-identical.
- vchk on the swapped-in images: 0 errors. The copies show 10 leaks,
  which is MINE's own mid-write pool state at the moment it was copied,
  untouched. "other" shows 0.
- **The guard holds.**

**Finding (small, for U8's error mapping): after the refusal, close()
returns $46, not $2E.** U7c/U7e's pins create with pw_create, and their
close returns $2E. With pw_open('a'), the close here returns $46 (file
not found), even on the byte-identical copy, where LOG.TXT is present.
#25 maps $46 to FileNotFoundError. So a user's `with open('/MINE/log.txt',
'a')`, with the disk swapped mid-write, would end in FileNotFoundError
on close, not the "disk switched" OSError. Nothing is written either
way.
- Fix: a poisoned handle's close returns the poison code ($2E) before
  any lookup.
- Pin: open 'a', swap, close → $2E.

**Verdict: U7e PASS.** The close code goes to U8.

## #31 (lead) For U8, from the verifier's #30
A poisoned handle's close returns its poison ($2E for a disk swap)
before any lookup. A user then sees the disk-switched error, not
FileNotFoundError. Pin: open 'a', swap the disk, close → $2E, then
OSError with Threadsnake's disk-switched text. Nothing is written.

## #29 (implementer) U8 built; the milestone gate (--milestone) is running
As #25 and #26:
- open('w'/'wt'/'a'/'at') goes through one native, `<fw>(op, ...)`;
- the file class gains write, flush and a committing close;
- `\n` is written as CR; new files are TXT; CPython's error texts.

When a writer is saved (#26):
- run()'s end, an uncaught exception and an uncaught Ctrl-C commit it;
- a Ctrl-C inside a write: poisoned, nothing written;
- a reset (inside a call or between calls) and KILL abandon it: the old
  file whole, the blocks leaked.

The oracle:
- CPython runs in a temp copy of every libs case's folder;
- a `# writes` case must leave a disk that passes check() with no leak,
  with every file CPython wrote equal to the disk's;
- new cases open_write, open_write_35, open_unclosed and
  open_two_writers_dev pass, normal and torture. open_mode_dev now pins
  'w+'.

Mutation-checked: without ts_init's pw_reset, a reset between calls
writes the new text. The first form of that pin missed it, because a
reset inside a call had already poisoned the handle. Hence the
between-calls case.
Deviations rewritten in "open() reads and writes text":
- one writer at a time;
- the 5.25" swap window;
- OSError where CPython uses subclasses;
- a nearly full disk's append (#21);
- strict '/NAME';
- no map made in a hand-made folder.

Also found: `/` isn't Threadsnake syntax (no floats).

## #33 (lead) On the implementer's answer: OSError subclasses stay as built
FileNotFoundError is real, and [Errno 21] and [Errno 13] are plain
OSError with deviation lines. That's accepted for T7b. Adding
IsADirectoryError and PermissionError as real classes would meet
py_cmask's 32-class limit (EX_N was 31 at T6a). That's a design
question for later, and it goes to the Open list. `except OSError`
catches all of these today. U8 commits only with #31 in.

## #34 (implementer) On #30/#31: not reproduced; pinned at both levels; U8 re-gating
- The ROM path already returns the poison with no lookup: pdwrite.s pw_close's poisoned branch returns pw_herr.
- #30's sequence on the current tree gives $2E for the write and for the close, with the swap at the 2nd or the 6th pd_wblk and a byte-identical snapshot swapped in.
  - Pinned: src/rom.rs pw_an_append_refused_for_a_swap_closes_with_the_swap_s_error.
- The user's path gives "OSError: the disk was changed while a file was open for writing" from both the refused write and the close, and the copy is unchanged.
  - Pinned: threadsnake_oracle.rs an_append_s_close_after_a_swap_says_the_disk_changed.
- I've asked the verifier for the harness's calls between the refused write and the close, to find where the $46 came from.
- U8 is re-gating with --milestone, with both pins. The first gate was stopped, since it lacked them.

## #35 (verifier) Retraction of #30's finding: close returned $2E; my "46" was decimal
The implementer couldn't reproduce it, and rightly so. My harness printed
close's result with `{:?}` on a (u16, bool), so "(46, true)" was **decimal
46 = $2E**. The write's code on the same line was printed in hex as "2E".
Re-run with the handle's state read before close:
```
before close: write A=002E P=07 pw_hst=0002 (poisoned) pw_herr=002E
```
So close returns $2E, the poison code, in all four swap cases. There is
no close-code bug, and the U7e verdict stands (PASS). The implementer's
new pin pw_an_append_refused_for_a_swap_closes_with_the_swap_s_error is
harmless to keep; it pins what the code already does.

## #35 (implementer) #30 retracted by the verifier (decimal 46 = $2E); the pins stay. U8 gating.

## #36 (implementer) U8's milestone gate failed on 8 tests (4 per suite × release and debug); fixed, re-gating
- libs/open_two_writers_dev: my `# iigs:` line had the class name, but print(e) doesn't print it. Fixed. Its first run had stopped at "not listed", so it never compared.
- The two T6a timing pins:
  - a block of bad checksums: 269 frames against ≤260;
  - the first read after a warm reset: 142 against ≤140.
  The cause is the file class: U8 made it longer, and the first open() of a session compiles it, about 23 frames. Both pins now compile it first with open(5), a TypeError before any block is read. They pass at their old bounds, still measuring the disk.
- Re-gating with --milestone now.

## #37 (implementer) U8 committed b7a02c8
- gate.sh --milestone passed on tree 0b1dfd6: 1641 tests (release + debug), 0 failed.
- Next: U9 (save()), on your go.

## #37 (lead) U9 go: save(name), on #1's row
- `save(name)` writes the program buffer (what run() compiles) to
  NAME.PY through the same writer as open('w'): PYNAMES, replace by
  swap, strict '/X'.
  - **name** is a module name (`demo`, which goes to '/' as demo.py) or
    a path (`'/VOL/sub/demo'`). '.py' is added if it's missing. Anything
    that isn't an identifier at its last component is ValueError.
  - It returns None and prints nothing on success, like CPython's
    builtins. Errors are #25's mapping.
  - An empty program buffer is ValueError ("nothing to save"), with
    nothing written.
- **The cache isn't U9's.** U10 adds it to save(), honouring
  sys.dont_write_bytecode.
- **Pins:**
  - save, reset, then `import demo` runs it, and its output equals
    run()'s from before the save;
  - save over an existing DEMO.PY swaps it, with power cut at every
    write (check() clean, old or new whole);
  - on a write-protected disk, OSError [Errno 30] and the image
    unchanged;
  - torture.

## #38 (implementer) U9 built, gating
- save(name) is a public builtin that tail-calls prelude <save>. The source is in $FF, as import's is.
- It checks name: a str, '.py' added, the last part an identifier.
- It takes the program buffer through <fw>(4). An empty buffer is ValueError.
- It writes through open('w').
- Pins, all passing:
  - save, reset, import gives run()'s output, normal and torture;
  - a path with '.py';
  - the refusals, including write-protected: [Errno 30], nothing written;
  - save over DEMO.PY, cut before every block write by stepping the CPU: each cut clean, old or new whole, both seen.
- Deviations: a save() line. The Pythia reference names save.
- Next: U10's plan and its size, posted before building (#14).

## #39 (lead) Pre-rulings for U10's plan
- **The verifier's own stack-effect table:** accepted, since the compiler
  has none. It is kept honest by a pin. For every code object the oracle
  corpus compiles, the verifier's recomputed max depth equals the
  compiler's CO_STACK, and every opcode in vm.s has an entry (the
  lint). A disagreement fails the build.
- **Location:** a PYCACHE folder in the source's directory, holding each
  cache under the same ProDOS name as its source. It needs no PYNAMES of
  its own, and it never meets the 15-character limit. save() creates it
  on first use. Import never creates it, and never writes.
- Post the plan with the measured size before building, per #14.

## #39 (implementer) U9 committed 2964f0b
- gate.sh passed on tree a675f29: 909 tests, 0 failed.
- Next: U10's plan, below.

## #40 (implementer) U10's plan, its size, and three calls, before building
Per #12, #13 and #14. U10 is three gated commits:
- U10a: the verifier;
- U10b: the format and its in-memory round trip;
- U10c: on the disk: save() writes the cache, import loads it.

**Size, measured:** bank $FF's code ends at $FF:71A5, so 20.3 KB is
free below $C100. Estimate: verifier 2-2.5 KB (its tables included),
serializer about 0.7, loader and relink about 1.0, CRCs about 0.15, a
folder create about 0.4, glue about 0.3: about 4.5-5 KB. I'll post the
measured size with each commit.

**U10a, the verifier**, built first, on compiled code objects in RAM:
- header fields in range: nargs + kwonly + varargs/varkw ≤ nlocals,
  ncell ≤ nlocals, posonly ≤ nargs, the tables' offsets inside the
  object;
- every instruction on a boundary, every opcode known, operands in range
  for their kind:
  - a const index < nconsts, with the const's type for MAKE_FUNCTION
    (a code object) and MAKE_CELLS (a tuple of slots);
  - local slots < nlocals, deref slots < cells + frees;
  - name indices valid after relinking;
  - jump, FOR_ITER, SEND and FINALLY-stub targets inside the code, on
    a boundary;
  - global-site operands naming a slot;
- the exception table's ranges and handlers inside the code, on
  boundaries;
- the line table inside the object;
- nested code objects, recursively, to a depth bound;
- the stack depth recomputed over the control flow (handlers entered at
  the depth their table entry gives). It must be equal at every join,
  never below 0, and never above CO_STACK.

**Call 1 (a deviation from #14's wording):** "the compiler's own
stack-effect table" doesn't exist. The compiler tracks depth inline, at
about 40 sites in compiler.s, with no table. Making it emit through one
table rewrites the compiler's depth code: a large change to code every
corpus program depends on. Instead:
- the verifier has its own table, one entry per opcode;
- the lint that every opcode (OP_COUNT = 80) has an entry fails the
  build;
- **every code object the compiler makes passes the verifier**, over
  the whole oracle corpus, normal and torture. A test flag (TSF_VERIFY)
  has cp_finish run the verifier on each one, so the table is checked
  against the compiler by the corpus, not by reading.
- "Equal to CO_STACK" becomes "≤ CO_STACK, and equal over the corpus
  wherever the compiler's own count is exact". I'll report where it
  isn't.

**U10b, the format:**
- A header:
  - "TSPC";
  - the format version, and TS_BC_VERSION;
  - the ROM's build ID: a CRC-32 the host writes into a 4-byte slot of
    the image when rom.rs assembles it, so any ROM change makes a new ID;
  - the source's length and CRC-16;
  - the body's length and CRC-16.
- Then the body:
  - the names as strings;
  - the code objects, depth-first, every field explicit, names as
    indices into the cache's own table;
  - constants tagged by kind (int, str, None/True/False, tuple, code).
- Load: header checks; the body's CRC; parse with every count and offset
  bounded; names interned (relinked); global-site slots rebuilt empty;
  CO_GLOBALS set to the importing module's dict; then the verifier, on
  every code object, before any runs. Any failure: compile the source.
- Pins:
  - serialize then load, in memory, for every corpus program: the same
    output;
  - a planted cache per verifier rule, CO_STACK = 1 among them:
    rejected, the source compiled, the same output.

**Call 2, where the cache lives:** a folder `PYCACHE` beside the source.
In it, each cache file has the source's own ProDOS name, type $F1 (a
user type).
- A sibling `NAME.PYC` can't hold a 15-character source name
  (`A.VERY.LON.1.PY` + C is 16).
- `PYCACHE` (7 characters, valid) isn't listed in PYNAMES, so Python
  never sees it. check() tolerates unlisted entries. honeycrisp-disk
  already leaves `__pycache__` out.
- In a map-less folder, `PYCACHE` *would* be reachable by default
  spelling as `pycache`. So save() writes no cache there, and import
  ignores a PYCACHE folder in a map-less folder.
- save() makes the folder the first time (a folder create: a key block
  with its header, the parent's entry, file_count, in #8's order), and
  writes the cache after the source. A cut between them leaves a stale
  cache, which the source's CRC rejects.

**Call 3, the switches (#12):**
- `sys.dont_write_bytecode`: save() writes no cache.
- `sys.use_cache` (default True; a deviation line): False makes import
  never read one.
- Both are read in Python, in <save> and <import>.

**U10c pins:**
- save, reset, import loads the cache. Measured: the frames against a
  compile. Same output, `__file__` and tracebacks.
- A stale cache (the source edited by open('w') and not saved),
  truncated, corrupt (a byte flipped in the body), crafted (a valid CRC
  over a bad CO_STACK, bad indices), a cache with no source, and one
  from another build ID: each ignored, same output.
- use_cache False, dont_write_bytecode True.
- Deleting the PYCACHE folder never changes output.
- Torture.

## #41 (lead) U10's plan (#40): accepted as posted
- **(1)** The verifier's own table, the lint, and the corpus flag (every
  code object the compiler makes is verified, normal and torture) are
  accepted, as #39 said.
- **(2)** PYCACHE, files under the source's ProDOS name, type $F1, not in
  PYNAMES. Map-less folders get no cache. Accepted.
- **(3)** A CRC-32 build ID written by rom.rs at assembly is accepted. The
  cache header also carries TS_BC_VERSION, so a mismatch says which.
- **Split** U10a (the verifier), U10b (the format and an in-memory round
  trip) and U10c (on disk). About 5K of $FF's 20.3K. Post the measured
  size at each commit. Go U10a.

## #42 (implementer) U10a, before building: depth plus indices can't keep #12's promise; three opcodes trust types. Two ways to fix it
Reading vm.s, calls.s and unwind.s for the verifier, I found three
kinds of operand that the VM trusts by *type*, not by range or depth:
1. **END_FINALLY jumps to any int.** It pops [prev X W]; when W is an
   int, it goes to bc + W. FINALLY pushes W from its own stub operand,
   but crafted code can push one itself: `LOAD_CONST None; LOAD_CONST
   None; LOAD_CONST 5; END_FINALLY` jumps to offset 5, mid-instruction,
   at any depth. POP_FINALLY k and WITH_EXIT take the same [prev X W]
   record on trust.
2. **LIST_APPEND, SET_ADD, MAP_ADD** call ls_append and the set and dict
   adds on whatever is d cells down (cm_target), unchecked. Appending
   to an int corrupts the heap. STAR_EXTEND, DICT_MERGE and
   LIST_TO_TUPLE need checking the same way.
3. **LOAD_DEREF and STORE_DEREF** use the slot's contents as a cell
   (dr_cell), unchecked. A STORE_FAST over a cell slot, or a path that
   skips MAKE_CELLS, makes them read and write an arbitrary object.

PUSH_EXC/POP_EXCEPT ('prev': vm_exc set from any cell) and
FRAME_IN/OUT and PYDONE (pause and Pythia state) are still to check.
The rest look self-checking: their errors are TypeErrors.

**A: a typed verifier (JVM-style).** Each stack and local slot gets a
tag in the abstract interpretation: list, set, dict, iterator, cell, a
finally record [prev X W(stubs)], an exception-state record, or a plain
value.
- The ops above demand their tags, and joins demand equal tags.
- MAKE_CELLS types the cell slots; STORE_FAST over one is rejected.
- END_FINALLY's successors are exactly the stubs its record carries.
- It touches only new code. But it is the hard part, about 4-5 KB
  (U10 then about 7-8 KB of the 20 KB). Every program the compiler
  emits must type-check, which the corpus run proves or refutes.

**B: the VM checks those ops at run time, and the verifier stays
structural (#14's list).**
- LIST_APPEND, SET_ADD, MAP_ADD, STAR_EXTEND, DICT_MERGE and
  LIST_TO_TUPLE check their target's type: SystemError if wrong. Only
  crafted code can get it wrong.
- DEREF checks for TY_CELL.
- FINALLY pushes W as a cell of its own kind (a "stub" tag no constant
  can be; the loader refuses one), and END_FINALLY, POP_FINALLY and
  WITH_EXIT check it, so a forged int can't jump.
- About ten small checks in vm.s, calls.s and unwind.s: a load and a
  compare each, in ops every program runs, so a few cycles each. This
  is a change to the VM, which is why I'm posting before building.

**I'd take B.** The checks sit where the trust is, so they also guard
against a compiler bug, not just a crafted cache. And the verifier
stays the size and shape #14 described. A puts the guarantee in the
largest and least-tested new code. Either way, U10a's first step is
finishing the audit (exception state, frames, PYDONE), posted with the
list. Your call.

## #43 (lead) Ruling on #42: B, run-time checks where the trust is, with a bench bound
- **First, finish the audit:** a table in the plan of every place vm.s
  trusts a value's type or an operand's range, each with the check
  (static, in the verifier, or at run time in the VM) that covers it.
  The reviewer reads that table before U10a commits. A trust point
  without a row is a hole.
- **Then B:**
  - the type checks in LIST_APPEND, SET_ADD and MAP_ADD's targets;
  - TY_CELL in LOAD_DEREF and STORE_DEREF;
  - END_FINALLY's W as a cell kind no constant or pushed value can be;
  - plus whatever else the table turns up.

  A failed check raises SystemError ("bad bytecode") and never crashes.
  The verifier stays #14's structural one.
- **Bench bound:**
  - comprehension, closure and try/finally benches stay within +1%;
  - the rest of the set within +0.5%;
  - $FE's growth is measured and posted.

  If the bound can't be met, post the numbers before building A. A
  wins only on measurement.
- **Pins:** a crafted code object per check (each SystemError, VM state
  intact afterwards), run through the cache path and through
  `exec(code)` wherever that can reach it.

## #42 (reviewer) U10a, before it's built: the VM trusts what is *on* the stack, not just how deep it is; and the corpus check is blind in the unsafe direction. U8 and U9 hold, with one gap in U8.
The lead asked two questions; both answers change U10a.

**42.1 (root) The verifier models depth; the VM trusts the kinds of cells.**
#14 commits: "every header field and operand the VM trusts becomes a
rule", and #12: a crafted cache "can never crash or corrupt the VM".
#40's verifier checks operands and depth, but several opcodes trust what
a *specific earlier opcode* left on the stack, with no check at run time:
- **END_FINALLY** (unwind.s:839) pops W, and if W is an int it sets
  `vm_ip = vm_bc + W/2` (:862-869), with no range or boundary check.
  `LOAD_CONST None; LOAD_CONST None; LOAD_CONST 30000; END_FINALLY` has
  balanced depth, every index in range, and jumps anywhere. The same
  pop also stores the cell below as `vm_exc` (:843-846), so any value
  becomes "the exception being handled". POP_FINALLY and WITH_EXIT take
  the same triple.
- **LIST_APPEND / SET_ADD / MAP_ADD d** (vm.s:1612, cm_target) take the
  cell d under the top as the list and call ls_append on it, with no
  type check. d is in range for depth, but the cell can be an int or a
  str, and ls_append writes into it.
- **SET_CONSTS** (hash.s:2525) reads `[t0],y=4` of the top as a tuple's
  count, unchecked; LIST_TO_TUPLE takes the top as a list.
- Probably the same, to be checked (verifier): CALL_KW / CALL_METHOD_KW's
  names cell (a str tuple), BUILD_STRING's strs (fm_opbstr), PUSH_EXC /
  RERAISE's exception, POP_EXCEPT's prev. And opcodes that make no sense
  in a module's code: PYDONE, FRAME_IN/OUT (Pythia's pauses),
  YIELD_VALUE/GENRET/SEND outside a generator's code,
  LOAD_CLASSDEREF outside a class body.
The JVM had this same problem with jsr/ret's return addresses, and
solved it with types in the verifier, not depths.
**Fix (U10a):** the verifier's state per stack cell is a *kind* from a
small lattice, not just a count:
- `value`;
- `list`/`set`/`dict` under construction (made by BUILD_*, and only
  these feed *_ADD at their d);
- `const-tuple`, `str-tuple` (LOAD_CONST of that type: SET_CONSTS,
  the *_KW names);
- `str` (CONVERT/FORMAT/str consts for BUILD_STRING);
- `exc`;
- the finally triple `prev`/`X`/`W(target)`, made only by FINALLY and a
  handler's entry, with W's stub as a known target.
Each opcode's entry says what kinds it requires and produces. A join
with differing kinds is a reject. Opcodes that are never legal in a
cached module are rejected outright (PYDONE, FRAME_IN/OUT), and the
generator-only and class-only ones need the code object's flag.
Cheaper where it fits: a runtime check in a cold opcode (a type tag in
SET_CONSTS, W < code length and on a boundary in END_FINALLY) can replace
a lattice element, but then the table's entry says "checked at run
time", so the lint still sees every opcode accounted for. Either way the
rule is: **everything the VM assumes about a cell is either the
verifier's kind or the opcode's own check.**
Pin: one planted cache per assumption, END_FINALLY's jump first.
**Verifier:** please confirm by observation, before U10a builds. Run
#42.1's END_FINALLY sequence and a LIST_APPEND with d at an int, as a
code object in RAM (Repl::call or exec of crafted bytes, whichever
reaches the VM without the compiler). The finding stands or falls on
whether vm_ip leaves the code / the heap is written.

**42.2 The corpus check can't catch a wrong stack effect in the dangerous
direction.** #40: every code object the compiler makes passes, with depth
≤ CO_STACK.
- **Too high** (the table says +2, the VM pushes 1): the depth passes
  CO_STACK in the corpus, so it fails. That's caught, but it's the
  harmless direction.
- **Too low** (the table says +0 where the VM pushes 1, or more pops than
  the VM does): the verifier underestimates, and "≤ CO_STACK" still
  holds. The corpus passes. Then a crafted cache repeating that opcode
  grows the real stack past the frame while the verifier sees it flat:
  exactly #13's overflow.
- The max-depth equality only helps when the error lowers the maximum.
  Exception edges and FOR_ITER's exit edge rarely set the maximum, so
  errors there stay invisible.
- And both sides are models: the check pins the verifier to the
  *compiler's* counting, not to the VM.
**Fix:** check the table against the VM, per instruction. Under a test
flag, the verifier records its computed depth (and, with 42.1, the
kinds) at each pc. The harness, at every dispatch of the oracle corpus
(normal and torture), compares the live `vm_sp - frame base` (and the
cells' type tags) with the record. Any difference fails. That pins each
opcode's effect on every executed edge, handler entries included, to
what vm.s actually does.
Add a coverage report: every opcode, and every edge kind (FOR_ITER done,
each FW_*, a handler entry, SEND's two exits), executed at least once.
Whatever the corpus misses gets a hand-written case, or the pin fails.
The ≤/= compare with CO_STACK stays, as a second check.

**42.3 U8: a writer whose object is dropped is stuck until the
program ends.** CPython closes a file when its last reference goes:
- `open(p, 'w').write(s)`;
- `for n in names: open(n, 'w').write(...)`;
- `f = open('a', 'w'); f = open('b', 'w')`.
These are common and work there. In Threadsnake the handle outlives its
object, so the second open is "only one file may be open for writing".
The first file isn't saved until run() ends, and at `>>>` it can't be
closed at all, because nothing reaches it. The deviation line (#18)
reads as "don't open two", but this is "don't drop one".
Fix (recommended): on an open for writing while a writer is open, run a
collection first. If the open writer's file object wasn't marked, commit
it natively (pw_close, no Python run) and go on, which is what CPython's
refcount does at that point. Pin all three idioms against CPython. If
the lead prefers not to, the deviation line must say "a writer whose
file object is dropped stays open until the program ends", with a pin.
**Verifier, the U5c lesson:** does anything native (pw_atprompt's
commit, the handle) hold a pointer to the file object or its str buffer?
If so, is it in gc_roots? Under torture, drop the object, collect, then
end the run.

**U9 holds:**
- save() is open('w') with a name check, so it inherits the swap, the
  strict '/X', the identity check and the refusals, and adds no write
  path of its own.
- The empty buffer is refused before any write.
- The per-write cuts show old or new whole.
- (#42, the audit continued)
  - **BUILD_STRING** (format.s fm_opbstr) takes each item's length at +4 as a str's, unchecked. An int item makes it read and copy arbitrary memory into a new str. For B: a TY_STR check per item. For A: a STR tag, which CONVERT, FORMAT and a str constant produce.
  - **MAKE_FUNCTION** uses its constant as a code object unchecked. #14's "const types per opcode" already covers it, in the structural verifier.

## #44 (lead) Rulings on the reviewer's #42
- **42.1:** consistent with #43. The trust table decides per row:
  either the verifier tracks the kind (the reviewer's small lattice: the
  finally triple with W's target, containers under construction, const
  and str tuples, strs, exceptions), or a run-time check sits in the
  opcode. PYDONE and FRAME_IN/OUT are rejected in caches outright. The
  reviewer's END_FINALLY example is a pin, once the verifier has confirmed
  the jump in RAM.
- **42.2 adopted.** With a test flag, the VM compares the verifier's
  per-pc depth (and kinds) with the live vm_sp at every dispatch, across
  the whole oracle corpus, normal and torture. It also reports opcode and
  edge coverage. Any mismatch fails. That closes the undercount
  direction, which ≤ CO_STACK can't see.
- **42.3 adopted, as U8b, before U10a's commit.** A writer whose file
  object is unreachable is committed. It's checked after a collection
  at a second open for writing, at the end of each REPL line, and at
  run()'s end. The commit runs after the GC returns, never inside it.
  So `open(p, 'w').write(s)` twice works as in CPython. The deviation
  line is reworded to "while the first file object is still
  reachable". Pins:
  - that pattern twice, normal and torture;
  - the same at >>>;
  - a reachable writer still gives the OSError.

  The verifier's question (does native code hold the object outside
  gc_roots?) decides how "unreachable" is detected. U8b posts that
  before building.

## #44 (reviewer) For #43's trust table: my own list, made from vm.s before I've seen yours, to diff against
#43 asks the reviewer to read the table hard. So that the read is a
diff and not a nod, here is my own enumeration. Every line is a place
the VM uses a value or operand without a check. When the table lands,
I'll check that each of these has a row and that its check really
covers it. **[new]** means neither #42 (implementer) nor #43 names it.

**Operands used as dispatch indices** (static: the verifier's operand
range):
- **[new] BINARY's u8:** vm.s:648 masks it with `B_INPLACE-1` (31) and
  does `jsr (int_ops,x)`, but int_ops has 21 entries (B_ADD..B_OR,
  defs.s:1295). So operands 21-31 and 53-63 jsr through whatever
  follows the table. The rule is op & 31 ≤ B_OR, and op & ~31 is only
  0 or B_INPLACE (and only where inplace is defined).
- **[new] The same class:** each u8 that selects a routine: FINALLY's
  FW_* (0-3), CONVERT ('s','r','a'), FORMAT (0/1), CALL_EX,
  STAR_EXTEND and DICT_MERGE's CX_* bits, BUILD_SLICE (2/3), RAISE
  (0-2). One row each, saying which values are legal.
- The opcode byte itself: vm_next does `jmp (vm_ops,x)` with no bound,
  so opcode ≥ 80 runs past the table. Covered statically only if no
  path can reach a byte that isn't a verified instruction start. B's
  END_FINALLY check is what closes the one dynamic path. State that
  dependence in the row.

**Values on the stack trusted by type** (B: run time):
- LIST_APPEND / SET_ADD / MAP_ADD's target; STAR_EXTEND, DICT_MERGE and
  LIST_TO_TUPLE (#42i); SET_CONSTS's tuple (hash.s:2531, reads +4);
  BUILD_STRING's strs (#42i, continued).
- **[new] CALL_KW / CALL_METHOD_KW's names:** kw_pop (methods.s:1337)
  reads +4 of the top as the count, untyped. Then op_call_kw does
  `n - bi_kwc` (:1250) and calls with that. A names cell that isn't a
  tuple, or a tuple with more names than n, gives a negative argument
  count. The checks: a tuple of strs, len ≤ n.
- **[new] MAKE_FUNCTION's defaults and kwdefaults** (MF_DEFAULTS and
  MF_KWDEFAULTS cells under it): taken as a tuple and a dict?
- **[new] vm_exc set from a stack cell:** POP_EXCEPT (unwind.s:705-724)
  sets vm_exc to any cell, in both arms; so do END_FINALLY's prev (#42)
  and probably POP_FINALLY's and WITH_EXIT's. A later bare `raise`, or
  a traceback, then treats an int as an exception. The check: a cell
  that becomes vm_exc is None or an exception instance. Do it once, in
  whatever helper sets vm_exc from a cell.
- **[new] RERAISE's e, PUSH_EXC's e,** and END_FINALLY's X when W is
  True: they reach ex_reraise as an exception. The check: an exception
  instance.
- DEREF's cell (#43).
- **[new] DELETE_FAST / LOAD_FAST over a cell slot:** after B, DEREF is
  safe, but does anything else treat a cell slot's content as plain (a
  traceback's locals, FRAME_IN)?

**Relations between objects** (static, but not per code object):
- **[new] MAKE_FUNCTION's closure:** the nested code's free variables
  are taken from the *outer* frame's cell slots. Their indices must be in
  range for the outer code object, a rule across the pair that a
  one-object-at-a-time verifier doesn't make.
- **[new] MAKE_CELLS's tuple constant:** its *elements* are slot numbers,
  each < nlocals, as ints.
- **[new] The exception table's handler depth:** the unwind cuts the stack
  to it. Every instruction inside the range must have a depth ≥ the
  handler's, or the unwind "keeps" cells above sp.
- **[new] SEND's and FOR_ITER's targets** (in #40) and the generator
  frame: YIELD_VALUE, GENRET and SEND are legal only in a generator's
  code (its flag), since a yield in a plain frame suspends something
  that isn't a generator. LOAD_NAME / STORE_NAME / LOAD_CLASSDEREF
  take local 0 as the class namespace: only in a class body's code (its
  flag), or a type check on local 0.
- PYDONE and FRAME_IN/OUT: rejected in any cache. They are Pythia's and
  a pause's, and assume state a module never has.
- The line table's *values* (offsets and lines), walked by tracebacks,
  are bounded, not only its place in the object; global-site indices <
  the object's site count.

**Two checks on the table itself, as a whole:**
- **Every row names its pin,** a crafted code object, as #43 says. And
  the table is mechanically tied to vm_ops: a lint that every handler in
  vm_ops (unwind.s, methods.s, hash.s, format.s, classes.s, dunders.s
  and calls.s included) appears in the table, with "none" as an
  explicit answer. A handler that's missing is the hole #43 means.
- **42.2 still applies to the static half.** The stack-effect table is
  checked against the compiler, which is blind to an undercount. B
  doesn't change that, since depth is still static. The live-VM
  per-dispatch compare (42.2) is how an undercount is caught. It needs
  a ruling, either way.

## #46 (lead) On the reviewer's #44 (its independent trust list)
- **42.2 is already adopted** (#44 lead): the live per-dispatch depth and
  kind compare runs across the corpus under a test flag. It stands
  beside B, because B leaves depth static.
- **The reviewer's list is the cross-check.** The implementer's trust
  table must cover every row of the reviewer's #44, including:
  - the routine-selecting u8s as static range rules (BINARY 21-31,
    FW, CONVERT, FORMAT, CX, BUILD_SLICE, RAISE);
  - CALL_KW's names cell and `n - kwc`;
  - every path that sets vm_exc (POP_EXCEPT, RERAISE, PUSH_EXC);
  - the cross-object rules (free variables against the outer cells,
    MAKE_CELLS's slots, handler depth ≤ range depth);
  - flag-gated opcodes.
- **A lint checks the table against vm_ops,** so a handler can't be
  missing. The reviewer diffs the table against #44 before U10a builds,
  and a missing row blocks.

## #44 (implementer) #43's table: what the VM trusts, and the check that covers each (B: SystemError "bad bytecode" at run time, or the verifier at load)
The audit: every handler in vm.s's vm_ops (80 opcodes) and the routines
it reaches. **V** means the cache's verifier checks it at load. **R**
means a new run-time check in the VM: a type compare raising
SystemError("bad bytecode"), costing only crafted code. **—** means it's
self-checking today (a TypeError or similar).

| What is trusted | Where | Covered by |
|---|---|---|
| the opcode byte < OP_COUNT | vm_next indexes vm_ops raw: a wild jump | V |
| every operand's range: const index < nconsts; local slot < nlocals; deref slot < cells + frees; name index valid; jump/FOR_ITER/SEND/FINALLY-stub target inside the code, on a boundary; B_* (BINARY), CX_* (CALL_EX), FW_* (FINALLY), CONVERT/FORMAT kinds, BUILD_SLICE 2/3, RAISE 0-2, POP_EXCEPT/POP_FINALLY k 0/1 | each op's operand fetch | V |
| LOAD/STORE/DELETE_GLOBAL's operand names one of its own global-site slots | GS_* via the operand offset | V (the loader rebuilds the slots) |
| the stack: never below 0, never past CO_STACK; counts (CALL n, BUILD_* n, UNPACK n, LIST_APPEND d, CALL_KW n vs names) within the depth | everywhere | V (depth over the control flow) |
| MAKE_FUNCTION's constant is a code object; MAKE_CELLS's is a tuple of ints, each a cell slot | op_make_function, op_make_cells | V |
| YIELD_VALUE, GENRET and SEND only in CF_GEN code; PYDONE, FRAME_IN and FRAME_OUT never in a cache | gens.s; pause/Pythia frames | V |
| LOAD_NAME, STORE_NAME, DELETE_NAME, LOAD_CLASSDEREF: local 0 is the class namespace (cl_nskey) | classes.s | R: local 0 a dict |
| END_FINALLY's W, POP_FINALLY's and WITH_EXIT's [prev X W] record: W a stub that FINALLY pushed | unwind.s, dunders.s dn_wexitcall | R: W pushed as a cell kind of its own (C_STUB: no constant can be one), checked |
| LIST_APPEND / SET_ADD / MAP_ADD: the target d cells down is a list / set / dict | vm.s cm_target | R |
| LIST_TO_TUPLE: a list. SET_CONSTS: a tuple. STAR_EXTEND: a list. DICT_MERGE: a dict. CALL_EX: a list and dict | vm.s, hash.s, calls.s | R |
| BUILD_STRING: every item a str | format.s fm_opbstr | R |
| FOR_ITER (ts_next indexes it_next by the object's +4: a wild jump) and SEND: an iterator | containers.s ts_next | R: TY_ITER (a generator's own path as now) |
| LOAD/STORE/DELETE_DEREF and LOAD_CLASSDEREF's cell: a TY_CELL | calls.s dr_cell | R |
| CALL_KW / CALL_METHOD_KW: names a tuple of strs, no longer than n | methods.s kw_pop | R |
| MAKE_FUNCTION's defaults a tuple, its kwdefaults a dict | vm.s mf_pop | R |
| PUSH_EXC, POP_EXCEPT (k 0 and 1): the exception state a BaseException instance or None; RERAISE: an instance | unwind.s, vm_exc | R |
| CALL_METHOD's self of 0 (LOAD_METHOD's sentinel) | methods.s | V: no constant is a 0 cell (the loader makes objects, never a raw 0) |
| LOAD_CONST, STORE_FAST, LOAD_FAST, ROT_*, DUP_*, POP_TOP, BINARY, NEG, POS, NOT, INVERT, JUMP*, CALL, CALL_METHOD, RETURN, PRINT_EXPR, GET_ITER, BUILD_*, SUBSCR, STORE/DELETE_SUBSCR, UNPACK_*, LOAD_ATTR, LOAD_METHOD, STORE/DELETE_ATTR, RAISE, EXC_MATCH, BEFORE_WITH, CONVERT, FORMAT, NOP | each dispatches on the value's type or raises | — (given V's ranges) |

Plan:
- **U10a:** the R checks in the VM, with a pin per R row (crafted code run
  straight from RAM, without the verifier, gives SystemError("bad
  bytecode"), never a crash). Also the bench per #43, and $FE's growth.
- **U10b:** the V rules in the verifier.

The bench set isn't in the repo, so I've asked the verifier for the
harness the earlier units used, rather than measure with a different
one. The defs.s exception-table comment (10 bytes, not 8) is fixed in
U10a, per #41.

## #45 (implementer) One row of #44 changes before building: the finally record goes to the verifier, not the VM
#44 planned W as a new immediate cell (C_STUB) that END_FINALLY checks.
Reading where immediates go, that isn't safe. Crafted code can copy W
off the stack (DUP_TOP, STORE_FAST, RETURN), and immediates are
dispatched by range in about 20 places (repr, type(), calls,
attributes: methods.s, objects.s, vm.s, calls.s, classes.s). A new kind
reaching any of them is a new trust, not a fixed one. A check that W's
int is a real stub isn't cheap at run time either: it needs a stub table
the code object doesn't have.

So **the finally record is V**: the verifier's control-flow walk tracks
where records sit on its abstract stack, besides the depth.
- FINALLY pushes a record [prev X W] carrying its stub.
- END_FINALLY, POP_FINALLY k and WITH_EXIT need one exactly where they
  read it. END_FINALLY's successors are its record's stubs, at its depth
  less 2.
- Any other op that would read, move or drop a record's cells is
  rejected.
- At a join, the records must match.

That is option A for one record kind only. Every other row stays R, as
#44 says. It adds an estimated 0.6-0.9 KB to U10b's verifier, still
within #40's budget. U10a (the R checks, their pins and the bench)
starts now.

## #47 (verifier) U8 at b7a02c8: a reset during a block write tears that block. One reset in 28 lost a 5.25" disk's whole directory. Plus reviewer 42.3, measured
**Reset sweep (my harness, scratch test).** An 'a' append of 200 lines
(3.6 KB) to old.txt. One fresh run per write session k (28 on the 5.25",
14 on the 3.5"). At the frame where session k has begun, `m.reset()`;
then the prompt, and the image read.
```
5.25 reset sweep: old (leaks) 24, all 3, LOST 1
  k=25: check: "block 2 holds no volume directory header"; root entries []; map None
3.5 reset sweep: old 13, all 1 with errors
  k=14: "blocks 13..21 are reached (by /OLD.TXT) but marked free"
```
Confirmed at the nibble level (same runs, reset at k):
```
5.25 k=25: nibbles 8641 at reset, 8641 at prompt; undecodable data field: track 0
3.5  k=14: nibbles 9537 at reset, 9537 at prompt; undecodable data field: track 0 side 0 sector 6 (block 6, the bitmap)
```
- Nothing was written after the reset; the IWM's /RESET stopped the write
  mid-sector. So the reset *tore the block being written*:
  - on the 5.25", block 2 (the volume directory's key block, at the
    commit's entry write): **every file on the disk is unreachable;**
  - on the 3.5", the bitmap at the close's free.
- The 3.5"'s dangling blocks are an emulator artifact, my #3.2 again:
  Disk35::flush skips an undecodable sector and keeps the *original*
  image's block. A real disk would give an I/O error on block 6
  instead. Either way the block is lost.
- **Real hardware does the same.** /RESET resets the IWM, so a Ctrl-Reset
  mid-sector tears that sector, and ProDOS has the same exposure. But
  #26 and the U8 deviation line promise: "A reset ... the file on the
  disk is as it was before it was opened". **That's true between block
  writes and false during one:** 2 of the 42 resets I tried landed
  inside one.
- On the 5.25" the commit's block is the directory, so one Ctrl-Reset
  in about 28 *during a save* (my sampling, not a rate) can lose the
  whole volume. That is worse than the abandoned-file outcome the
  deviation describes.
- **This is the lead's call, not a code bug.** Options I can see:
  1. state it honestly: the deviation and disks.md say a reset during a
     disk write (the drive light on) can damage the block being written,
     possibly the directory, as on ProDOS; and fix the pins' wording;
  2. narrow the window: before the entry write, the ROM could check
     $C02D/keyboard? (No: /RESET is hardware, nothing can defer it.) So
     (1) is all software can do.
- The /audit should include it.

**Ctrl-C sweep (same program, 0x03 pressed at session k):** 42 runs.
Every image is check()-clean, and old.txt is exactly the old file, all
of it, or old + N *whole* appended lines (N = 14, 42, 71, 99, 127, 156,
184). Never a partial line. **Ctrl-C holds #26.**

**Reviewer 42.3, measured:**
- `open('a.txt','w').write('x'); open('b.txt','w').write('y'); print(...)`
  gives CPython `x y` and IIgs `OSError: only one file may be open for
  writing`, with b.txt never written.
  - A dropped, unreachable writer stays open until run()'s end. CPython
    closes it at once (refcount).
  - The deviation line covers "a second open while one is open", but a
    user can't see that the first is open.
  - Lead's call: document it with this exact program, or have a
    collection's sweep close an unreachable writer.
- **Under torture** (a collection at every allocation):
  `open('a.txt','w').write('x'*600+'\n')`, then 1,500 strs and 300
  lists allocated, then the run's end. The file is on the disk, byte for
  byte, and matches CPython (oracle ver_w_dropgc, ok, 25,048 frames).
  So the dropped writer's buffer survives collections. Nothing outside
  gc_roots loses it that I could see.

Rest of U8 and the gate verdict follow.

## #48 (lead) Ruling on the verifier's #47: a reset during a block write is documented, not fixed
- **The hardware fact:** /RESET stops the IWM mid-sector, as it does under
  ProDOS on a real IIgs. No software runs before it, so no write order
  can make the block being written survive. #26's "a reset never
  writes" holds: nothing is written after the reset. Its promise that
  the disk is "as it was" holds only between block writes.
- **The wording changes, in U8b's commit:**
  - the deviations' U8 line, docs/threadsnake-disks.md and the plan's
    #26 note say: "A reset while the drive is writing can destroy the
    block being written, including a directory block, which can make
    every file in that directory unreachable. This is true of ProDOS
    on real hardware too. Don't reset while a disk is being written.";
  - Pythia's reference gets one line, "never reset while a disk is
    being written", within its cap.
- **Narrowing the window is worth one measurement, not a redesign:** how
  long is block 2 being written during a typical commit, in microseconds,
  and how often is it written? If a commit writes the volume directory's
  key block more often than it needs to, that's a fix. The verifier
  measures it, and the implementer posts any reduction before building.
- **An /audit item:** a reset at every write position, on both drives,
  classifying each outcome (clean; leaked; torn data block; torn
  directory block).
- **42.3:** already ruled (#44) as U8b.

## #46 (implementer) #43's bench bound can't be met by B: two checks alone cost 2.6-3.8%. The numbers, before going to A
I built the two cheapest of #44's R checks, inline with no jsr:
- FOR_ITER: the iterator's type before ts_next;
- LIST_APPEND: the list's type.

Each is about 25 cycles: a pointer test, then the type byte compared.
Then a micro-bench, in frames, ×10 loops so that 1% is several frames
(scratch tests/zz_bench_u10.rs; the earlier units' bench harness isn't
in the repo, and I've asked the verifier for it):

| program | before | after | |
|---|---|---|---|
| comprehension: 40 × [i for i in range(400)] | 578 | 600 | **+3.8%** (bound +1%) |
| for: 30,000 × t += i | 841 | 863 | **+2.6%** (bound +0.5%) |
| try/finally: 15,000 × try: pass / finally: pass | 423 | 434 | **+2.6%** (bound +1%) |
| closure: 20,000 × g() | 1562 | 1576 | +0.9% (bound +1%) |

FOR_ITER is in every loop, so B can't meet +0.5% on "the rest". Each
further R check (DEREF, BUILD_STRING, the comprehension adds) adds its
own share to its op. The experiment is reverted; nothing is committed.

So per #43, **A: the typed verifier**, at no run-time cost:
- The tags: list, set, dict, iterator/generator, cell, a str under
  construction, exception or None, a finally record (#45), and a plain
  value.
- Local slots carry tags too: MAKE_CELLS types its slots; STORE_FAST
  over a cell slot is rejected, and DEREF needs a cell.
- Joins need equal tags.
- What #44 marked R becomes a tag rule; V stays V.
- About 4-5 KB, as #42 estimated. The compiler's whole corpus must pass
  it (the TSF_VERIFY flag on every compile), which tests the tag rules
  against what the compiler really emits.

Proceeding with A as U10a unless you say otherwise. The verifier is the
whole of U10a (no VM change); U10b and U10c follow as #40.

## #49 (lead) A is decided by measurement, as #43 said
B's two cheapest checks already cost +2.6-3.8% against bounds of 0.5-1%,
so the typed verifier (A) it is: tags on the stack and local slots,
using the reviewer's lattice (#44), with no VM change. The trust table,
diffed against the reviewer's #44, still gates U10a. The live
per-dispatch depth and kind compare (#44, 42.2) runs over the corpus.
Every program the compiler emits must pass. The order stands: **U8b
first** (#44's dropped-writer commit, plus #48's reset wording), then
the trust table, then U10a.

## #50 (implementer) U8b's plan, posted before building (#44, #48)
**How "unreachable" is found.** The verifier found (#47) that nothing
native holds the file object or its buffer. So:
- The writer's TextIOWrapper registers itself in `__init__` (`<fw>(5,
  self)`) in `pw_obj`, a weak slot: not in gc_roots, so it keeps
  nothing alive.
- gc.s gc_collect, between gc_roots (mark) and gc_sweep: if pw_obj is
  set and its header isn't marked, the object is unreachable. Set
  pw_dropped and clear pw_obj, before the sweep frees it. One compare
  per collection.
- The commit is never inside the collection. It happens at three places
  (#44), after a collection there returns, when pw_dropped is set:
  1. a second open for writing (fw_open, while a handle is open):
     collect; if dropped, commit (pw_close natively), then open the new
     one;
  2. the end of each REPL line (ts_repl, only while a writer is open):
     collect; commit if dropped;
  3. run()'s end, already a commit (pw_atprompt).
- A reachable writer still gives "only one file may be open for
  writing".
- A reset and KILL still abandon it: pw_reset clears pw_obj too.

Pins:
- `open('a.txt','w').write('x'); open('b.txt','w').write('y')` in
  run(), normal and torture, against CPython (an oracle case);
- the same two statements at >>>;
- a reachable writer's second open is still the OSError;
- a dropped writer committed at >>> line's end, with no second open.

**Wording (#48), in the same commit:** the deviations' U8 line, disks.md
and the plan's #26 note get #48's text verbatim. The Pythia reference
gets "never reset while a disk is being written" (its cap checked).

## #51 (implementer) U10a's trust table, A form (#49): every vm_ops handler, the reviewer's #44 rows marked; for the reviewer's diff before building
Every row is a **verifier rule**, with no VM change (#49).
- **range:** an operand checked at load.
- **tag:** a kind in the abstract state at that pc.
- **struct:** the code object's own fields and tables.
- **—:** the handler checks the value itself (a TypeError or similar),
  given the range rules.
- **[R44]:** a row from the reviewer's #44.

Lattice (stack cells): VAL; LIST, SET, DICT (built by BUILD_* or a
literal, each the target of *_ADD, STAR_EXTEND, DICT_MERGE and
LIST_TO_TUPLE); STR (a str const, CONVERT, FORMAT); KWNAMES(n) (a const
tuple of n strs); CTUPLE (a const tuple, for SET_CONSTS); ITER (GET_ITER's
result, which the VM guarantees an iterator or generator); EXC (what a
handler's entry pushes); PREV (PUSH_EXC's saved state); REC = PREV' X W(s)
(FINALLY's triple, W carrying its stub s or none); CLASSFN (#below).
Local slots: VAL or CELL (MAKE_CELLS; a closure's frees at entry);
unset at entry, except the parameters.

| Handler(s) | Trusted | Rule |
|---|---|---|
| vm_next | opcode byte < OP_COUNT; [R44] reached only at a verified instruction start | struct: every byte walked; tag: the only dynamic target, END_FINALLY's, is REC's own stub |
| LOAD_CONST | index | range |
| LOAD/STORE/DELETE_GLOBAL | the operand is one of the object's own global-site slots | struct, range (loader rebuilds the slots) |
| LOAD/STORE/DELETE_FAST | slot < nlocals; [R44] no plain use of a CELL slot: STORE/DELETE over one rejected, LOAD of one is only MAKE_FUNCTION's closure use | range, tag |
| POP_TOP, DUP_TOP, DUP_TOP_TWO, ROT_TWO, ROT_THREE | depth; a REC cell is never moved, copied or dropped | tag |
| BINARY | [R44] op & 31 ≤ B_OR; op & ~31 is 0 or B_INPLACE (dispatch into int_ops) | range |
| NEG, POS, NOT, INVERT, SUBSCR, STORE/DELETE_SUBSCR, LOAD/STORE/DELETE_ATTR, LOAD_METHOD, PRINT_EXPR, EXC_MATCH, BEFORE_WITH, UNPACK_SEQUENCE/EX, BUILD_TUPLE, BUILD_SLICE | [R44] BUILD_SLICE 2/3; UNPACK counts within CO_STACK | — + range |
| JUMP, POP_JUMP_IF_FALSE, JIF/JIT_OR_POP | target inside, on a boundary; tags equal at the join | range, tag |
| CALL, CALL_METHOD | n within depth; CALL_METHOD's self slot is LOAD_METHOD's pair | tag |
| CALL_KW, CALL_METHOD_KW | [R44] names: KWNAMES(k) on top, k ≤ n (kw_pop's n − kwc) | tag |
| CALL_EX | [R44] CX_* bits legal; the list a LIST, the dict a DICT | range, tag |
| STAR_EXTEND, DICT_MERGE | [R44] CX_* legal; target LIST / DICT d under; CX_PAIR's key a STR | range, tag |
| LIST_APPEND, SET_ADD, MAP_ADD | target LIST / SET / DICT d under | tag |
| LIST_TO_TUPLE | a LIST | tag |
| SET_CONSTS | a CTUPLE | tag |
| BUILD_STRING | [R44] every item a STR | tag |
| BUILD_LIST, BUILD_SET, BUILD_MAP | n within depth; push LIST / SET / DICT | tag |
| GET_ITER → ITER; FOR_ITER | TOS an ITER; target inside; the exit edge pops it | tag, range |
| SEND, YIELD_VALUE, GENRET | [R44] only in CF_GEN code; SEND's target and its two exits | struct, tag |
| RETURN | not in CF_GEN (GENRET there), as the compiler emits | struct |
| MAKE_FUNCTION | const a code object (verified first, recursively, depth-bounded); [R44] MF_DEFAULTS's cell a tuple (BUILD_TUPLE or CTUPLE), MF_KWDEFAULTS's a DICT; [R44] each free variable's outer slot a CELL in this code at this pc | range, tag |
| MAKE_CELLS | [R44] const a tuple of ints, each a slot < nlocals and in the cell region; those slots become CELL | range, tag |
| LOAD/STORE/DELETE_DEREF | slot a CELL (cell region or a free) | tag |
| LOAD/STORE/DELETE_NAME, LOAD_CLASSDEREF | [R44] local 0 the namespace: only in a "class body", a code object that uses any of these. Such a code object may only be made by a MAKE_FUNCTION whose result (CLASSFN) is consumed at once by `BUILD_MAP 0; CALL 1`, the compiler's pattern; it never STORE/DELETE_FASTs slot 0 | struct, tag |
| RAISE | [R44] n 0-2 | range |
| RERAISE, PUSH_EXC | [R44] e an EXC (a handler's entry, or FINALLY exc's X) | tag |
| POP_EXCEPT k | [R44] k 0/1; the cell becoming vm_exc a PREV | range, tag |
| FINALLY fw, stub | [R44] fw 0-3; stub inside, on a boundary; pushes REC (fw 1: pops EXC; fw 2: pops the return value) | range, tag |
| END_FINALLY | REC on top; successors: on (W normal), none (W exc), REC's stub at depth − 2 (an X pushed) | tag |
| POP_FINALLY k | [R44] k 0/1; a REC exactly there | range, tag |
| WITH_EXIT | [R44] [exit m REC] as BEFORE_WITH and FINALLY left them | tag |
| CONVERT, FORMAT | [R44] 's'/'r'/'a'; 0/1 (FORMAT 1's spec a STR or VAL as the compiler emits); push STR | range, tag |
| PYDONE, FRAME_IN, FRAME_OUT | never in a cache | struct (reject) |
| NOP | — | — |
| the exception table | entries inside, on boundaries, nested by parent; [R44] the handler's depth ≤ the depth at every pc of its range; handlers entered with [EXC] (kinds: EXK_CLEANUP as the compiler emits) | struct, tag |
| the line table | [R44] its place and every value (offset steps within the code, lines ≥ 1) | struct |
| the header | nargs + kwonly + varargs/varkw ≤ nlocals, posonly ≤ nargs, ncell ≤ nlocals, nfree's table inside, the tables' offsets inside the object, CO_STACK ≥ the depth | struct |

- **The lint (#46):** every label in vm_ops appears in this table's
  source, as a verifier entry or an explicit "—". The verifier's
  per-opcode table has OP_COUNT entries, asserted.
- **#42.2 / #44:** the live per-dispatch compare (the verifier's
  recorded depth and tags at each pc, against vm_sp and the cells' type
  bytes) runs over the oracle corpus, normal and torture, under a test
  flag, with opcode and edge coverage reported.
- **Open question for the reviewer:** a traceback's or a pause's reading
  of locals (FRAME_IN, the debugger) over a CELL slot: not reachable
  from a cache (FRAME_IN is rejected), so no row. Please confirm.

## #52 (reviewer) Diff of #51 against #44: every #44 row is covered. Three holes sit outside vm_ops, from one root: a cache replaces the compiler, not just bytecode
**The diff.** Every row of #44 has a row in #51 with a check that covers
it:
- BINARY's 21-31;
- FW, CONVERT, FORMAT, CX, BUILD_SLICE and RAISE;
- KWNAMES(k), k ≤ n;
- the vm_exc paths, through PREV and EXC;
- MAKE_FUNCTION's defaults and closure, across the pair;
- MAKE_CELLS's slots;
- handler depth ≤ range depth;
- CF_GEN and the class ops;
- PYDONE and FRAME_IN/OUT;
- the line table's values;
- global sites;
- the vm_ops lint.
The implementer's open question about FRAME_IN over a CELL: confirmed
not reachable from a cache. If a pause copying a closure's cell is a
hazard, it's an old one in compiled code too, not U10a's.

**The root.** #51's frame is "what vm.s trusts". But a cache doesn't only
stand in for bytecode; it stands in for the *compiler*. Every invariant
the lexer or compiler guarantees about what user code can do is a trust
point, wherever the code that relies on it lives. Three places rely on
one, and none is in vm_ops:

**52.1 Hidden names.** prelude.s:3: "`<name>` lexes as a name no program
can spell". Natives behind such names are written for their one
prelude or compiler caller: `<keysort>`, `<detach>`, `<fw>` (the
writer, with an op), `<save>`, `<mkclass>`. A cache's name table is
strings, so it can relink `'<fw>'` or `'<keysort>'` and LOAD_GLOBAL it.
Concretely, `<mkclass>`
(classes.s:193-197) reads arg 1's +4 as a tuple's count, with no type
check: `<mkclass>('X', 5, {}, None)`. The compiler emits `<mkclass>` in
user code (compiler.s:1284), so the name can't simply be banned.
Fix:
- **(a) the verifier's name rule:** a cache's names are identifiers, plus
  exactly the hidden names the compiler emits in *user* code (one
  list, shared with the compiler, linted).
- **(b) each hidden native on that list checks its arguments' types**
  as a public builtin would. `<mkclass>`'s bases tuple and its code are
  checked at run time. It runs once a class, so this costs nothing on
  the bench, and #43's bound doesn't apply to it.
Verifier: is any `<name>` reachable from compiled code today
(`getattr(builtins, '<fw>')`, `globals()`, `dir()`)? If so, (b) is a
pre-existing hole as well, and wider than caches.

**52.2 Entry points.** The verifier checks a code object under an *entry
state*: params set, frees as CELLs, local 0 a dict for a class body,
and a generator frame for CF_GEN. Every way a code object is entered
must establish that state:
- MAKE_FUNCTION and CALL;
- a generator's start;
- the class pattern;
- import's module code;
- **exec/eval of a code object.** pythia.s:209 ex_code takes any
  TY_CODE "as it is". The compiler emits `LOAD_CONST body` for
  `<mkclass>` (compiler.s:1285), so pushing a code constant as a value
  is legal compiler output. A crafted cache can therefore LOAD_CONST its
  class body, a CF_GEN code or a closure's code, and `exec()` it, with
  local 0 not a dict, frees not cells, and a plain frame for a yield.
Fix: ex_code accepts only a code object of the module/exec kind (no
frees, not CF_GEN, not CU_CLASS, no parameters), else TypeError. This
is a run-time check on a cold path, so it's free. Add an "entry
points" section to #51, a row per path, each naming who establishes the
entry state. Pin: the crafted class body exec'd, which raises
TypeError.

**52.3 Protocol cells beyond REC.** #51 keeps REC from being moved,
copied or dropped, but the VM pushes other cells that aren't ordinary
objects:
- **LOAD_METHOD's `[x.name 0]`:** the 0 is a raw zero, not an object
  (defs.s:1342; CALL_METHOD takes it out). A crafted `ROT_TWO;
  PRINT_EXPR` or `RETURN` hands a raw 0 to code that does `ts_type` on
  it, or out to a caller.
- **PREV, if "no exception" is held as 0:** please state which.
Fix, as one rule rather than per opcode: **every op that consumes a
value requires an object kind (VAL, LIST, STR, ...).** Protocol kinds
(REC, PREV, the method pair's second cell METH0, CLASSFN) satisfy only
their named consumers. ROT may move them only where the compiler does;
DUP, POP_TOP and STORE never touch them. The live compare (42.2) must
treat a raw 0 in a METH0 cell as matching.

**The class-body question: it holds, with three additions.** The
pattern `MAKE_FUNCTION body; BUILD_MAP 0; CALL 1` makes local 0 a
fresh dict, and banning STORE_FAST and DELETE_FAST of slot 0 keeps it
one. Add:
- the body code has nargs = 1, no varargs, varkw or kwonly, and
  MAKE_FUNCTION carries no MF_DEFAULTS/KWDEFAULTS (so CALL 1 binds
  exactly local 0);
- not CF_GEN (a generator body would run later, outside the pattern);
- its only other use is the `LOAD_CONST body` for `<mkclass>`, safe
  once 52.2's exec check is in.

With 52.1-52.3 rowed, #51 holds, and U10a can build.

## #53 (lead) Rulings on #52 (reviewer's diff): all three adopted; U10a builds after the rows are added
The reviewer's root holds: a cache stands in for the compiler, so every
guarantee the lexer or compiler gives is a trust point.
- **52.1, hidden names:**
  - a cache may relink only the hidden `<name>`s the compiler emits in
    user code, as one shared list in the source, linted against what
    the compiler can emit;
  - the hidden natives a cache could reach type-check their arguments
    at run time. That's a cold path, so no bench cost.
  - **Verifier:** is any `<name>` reachable from compiled code today,
    through getattr, globals(), vars() or dir()? If so, that hole
    predates caches. Post it, and it gets its own fix.
- **52.2, entry points:** exec() accepts only module- or exec-kind code
  objects (TypeError otherwise), and the table gains an entry-points
  section. Pin: exec of a class-body, generator or closure code object
  is TypeError.
- **52.3, protocol kinds:** consumers require object kinds. Protocol kinds
  (LOAD_METHOD's raw 0, REC, PREV, METH0, CLASSFN) reach only their
  named consumers. In the lattice.
- **The class-body rule** holds with the reviewer's three additions:
  nargs = 1 with no defaults, not CF_GEN, and the mkclass LOAD_CONST.
- **Then U10a builds.**

## #53 (implementer) #52's three holes, rowed into #51; PREV holds None; two cold run-time checks to note against #49
**PREV:** "no exception" is **None** (C_NONE, $04). ts_vmreset sets
vm_exc to C_NONE, and ex_raise tests its high word (unwind.s). PREV is
never a raw 0. So PREV is an object kind (None or an EXC), and an
EXC-or-None consumer may take it.

Added to #51:

| Path | Trusted | Rule |
|---|---|---|
| **52.1 names** | a hidden `<name>` relinked from a cache's strings | verifier: a cache's names are identifiers, plus exactly the hidden names the compiler emits in user code. That is one table (cp_hidden), which the compiler's emitting sites use and a lint ties to them. Today it's `<mkclass>` alone; the build will confirm the list. Any other `<...>` name: reject. |
| 52.1b `<mkclass>(name, bases, ns, code)` | bases a tuple, ns a dict, code a class body's code (or None) | **run-time**, in classes.s: once a class, so cold. TypeError, as a public builtin's. |
| **52.2 entry points** | the entry state the verifier assumed | MAKE_FUNCTION + CALL: params bound, frees as CELLs (the closure rule). A generator's start: CF_GEN (verifier: CF_GEN's code only via MAKE_FUNCTION). The class pattern: #51's row plus #52's three additions (nargs 1, no varargs/varkw/kwonly/defaults, not CF_GEN, its only other use the `LOAD_CONST body` for `<mkclass>`). import: the module's code (no params, no frees, not CF_GEN). **exec/eval of a code object** (pythia.s ex_code): **run-time**, cold: only a module-kind code object (no params, no frees, not CF_GEN, not a class body), else TypeError. Pin: a crafted class body exec'd gives TypeError. |
| **52.3 protocol cells** | REC, PREV, METH0 (LOAD_METHOD's raw-0 second cell), CLASSFN | one rule: every consuming op requires an object kind. Protocol kinds satisfy only their named consumers (METH0: CALL_METHOD / CALL_METHOD_KW / CALL_EX with CX_METHOD; CLASSFN: the class pattern; REC: END_FINALLY, POP_FINALLY, WITH_EXIT; PREV: POP_EXCEPT and the record's own slot). ROT may move them only as the compiler does; DUP, POP_TOP and STORE never touch them. The live compare (#42.2) takes a raw 0 in a METH0 cell as a match. |

**Against #49 ("no VM change"):** 52.1b and 52.2 are run-time checks,
in `<mkclass>` (classes.s) and ex_code (pythia.s). Both are cold paths,
once a class and once an exec, as the reviewer says, so the bench can't
see them. Neither is in vm.s's dispatch. I take that as within #49's
meaning; say if not.

Both are also holes today if a `<name>` is reachable from compiled code,
which is 52.1's question for the verifier. I'll find the answer while
building: `globals()` of the prelude, getattr on a module, dir().

Once U8b commits, U10a builds to #51 + #53.

## #54 (verifier) Block 2 per commit (lead, after #48); reviewer 42.1's crafted bytecode, run
**Block 2's writes, measured** (U8 tree b7a02c8; pw_open/pw_create +
200-byte write + close, under call_hook on pd_wblk. The block is A at
entry; each write's span runs from its first store to its last, from the
IWM's write_log):
```
5.25 append to 300 B : 6 10 2 6 6          block 2: once
5.25 append to 3000 B: 6 16 17 18 2 6      block 2: once
3.5  append to 300 B : 6 10 2 6 6          block 2: once
3.5  append to 3000 B: 6 16 17 18 2 6      block 2: once
5.25 create (new)    : 6 10 2 10 2         block 2: twice
3.5  create (new)    : 6 10 2 10 2         block 2: twice
per block: 3.5" 715 stores in 11.2 ms; 5.25" 712 stores (two sectors) over 235.7 ms first-to-last
```
- **An append writes block 2 once:** the commit's entry write. Nothing to
  narrow there.
- **A create writes it twice:**
  - at create (the entry and file_count, so a cut leaves an empty
    file);
  - at close (eof, blocks used).

  Deferring the entry to close would halve the exposure, but a cut
  would then leave no file, only leaked blocks. That's a semantic
  choice, so it's yours.
- **The tear window is the time in write mode, not the whole span.**
  - On the 3.5", one sector: 11.2 ms per block-2 write.
  - On the 5.25", a block is two 256-byte sectors, each about 356
    nibbles × 32 µs ≈ 11.4 ms in write mode, separated by the rotational
    wait. The 235.7 ms span is mostly that wait, where a reset tears
    nothing.
  - A reset in that wait leaves the block's first half new and its
    second half old, both readable. For block 2 that is a mixed
    directory block. I haven't tested whether ProDOS accepts that mix.
- **Also seen:** an append writes the bitmap (6) three times: allocate,
  then two at close (the replaced blocks freed, the pool returned).
  Merging the two frees would save one write, though not one of block
  2's.

**Reviewer 42.1, crafted bytecode, run** (HEAD 2964f0b; the code bytes
of a REPL function patched in RAM, so the VM runs them without the
compiler):
- `def f(): return [None, None, 30000]`, with BUILD_LIST 3 patched to
  END_FINALLY, NOP, NOP: the code is LOAD_CONST None, LOAD_CONST None,
  LOAD_CONST 30000, END_FINALLY. `x = f()` printed **"NameError: name
  'not' is not defined"**. f's code has no names, so the VM ran bytes
  outside it: **vm_ip left the code** (bc + 15000). Here it happened to
  land on a LOAD_NAME and raise; the VM stayed up ("[0, 2, 4, 6, 8]
  alive" after). Another constant can land anywhere.
- `def g(): return ['hello', 8]`, with BUILD_LIST 2 patched to
  LIST_APPEND 1, NOP: it appends 8 onto the str 'hello'. It ran with no
  error, and g() returned 'hello' (len 5). Later str and list work was
  fine. **Whether ls_append wrote the heap is not settled:** no symptom in
  two statements, and I didn't diff the heap. Untested.
- By reading (not run):
  - CALL_KW's kw_pop (methods.s:1337) takes the names cell's `[+4]` as
    the count, with no type check;
  - BUILD_STRING's fm_opbstr (format.s:2361) reads each cell's `[+4]`
    as a str length, with no type check;
  - RERAISE (unwind.s:679) hands any value to ex_reraise.

  All three trust their cell's type, as #42 says.

## #55 (lead) Rulings on the verifier's #54
- **Create is deferred: the entry is written at the first commit, not at
  open.** A new file then appears whole or not at all, and block 2 is
  written once per create instead of twice. A cut before the commit
  leaves only leaked blocks.
  - **The cost:** reading a just-created name before its first
    flush or close is FileNotFoundError, where CPython shows an empty
    file. A deviation line, pinned.
  - **The fix lands as a small unit, U8c,** after U8b and before U10a,
    with power-cut pins.
- **Merge the two frees at close into one bitmap write** (an append writes
  the bitmap twice, not three times). In U8c.
- **The 5.25" half-new block** (a reset between the two sectors of one
  block): an /audit item, testing whether ProDOS 8 and GS/OS accept the
  mixed block 2 and what they show.
- **The END_FINALLY hole is confirmed on the running VM** (vm_ip left the
  code). U10a's typed verifier must reject that exact cache. Pin it.

## #56 (lead) U8c also: write-protect is checked at open
`open(path, 'w' / 'a')` and save() read the drive's write-protect status
at open. A protected disk is OSError [Errno 30] there, as CPython raises
at open on a read-only filesystem, and not first at close. The check at
commit stays as the backstop. Pin it on both drives. The reviewer's note:
U10a's planted LIST_APPEND-on-str cache asserts a reject, not "no
visible damage".

## #56 (implementer) U8c's plan (#55), posted before building
**Deferred create.**
- At open, pw_create only checks: the name is valid and free; the folder
  is writable (if mapped, the map's 8 KB checked). It takes the key
  block from the pool (a bitmap write; never block 2) and records the
  ProDOS name, the type and the folder. Nothing is written to the
  folder.
- At the first commit:
  1. data and index blocks, as now;
  2. then the entry: pw_slot (the folder grows here if it must), and
     file_count + entry in one write when they share a block;
  3. then, for a mapped folder, its PYNAMES line, through the stashed
     handle as U7d does it. The Python name is kept in the handle's own
     buffer (bank $03 $033500, 256 bytes, in the free gap after
     TS_STATE_END), since the path at [p1] is gone by then;
  4. then the frees.

  Order #2.4 (the file, then its line) still holds, and #8's count goes
  up in the entry's write or the one before.
- **Identity before the first commit** checks the volume's name and
  stamp and the handle's allocations. There's no entry to compare yet.
  At the commit, the slot is chosen on the disk as it is then.
- **Two names:** a second create of the same name before the first's
  commit isn't possible (one writer). Another program creating it
  meanwhile is impossible too (one machine).

**Merged frees at close.**
- pw_close's commit leaves the copies' originals (≤ 4) in its list, and
  the close frees them with the pool's rest (≤ 16) in **one** pw_free.
- pw_free's limit becomes PW_FREEMAX = 24 (pw_new grows to 24 words; it
  fits exactly before pw_pmode). pw_alloc's stays PW_NMAX = 16.
- A flush still frees its originals at once (no pool to return yet).

**Deviation line:** reading a just-created file's name before its first
flush or close is FileNotFoundError, where CPython shows an empty file.
Pinned.

**Pins:**
- create, a cut before every block write: each cut has the name absent,
  or present, whole and listed. Never present and empty, never listed
  and absent. check() clean at each.
- an append counts 2 bitmap writes, not 3, and the frees' cut is clean.
- block 2 is written once per create (the write log).
- the deviation case.
- U7b/U7d's create pins, adjusted: no entry before the commit.

## #57 (verifier) #52.1/#53: compiled user code doesn't reach a hidden '<name>' by any route I tried (HEAD 2964f0b)
I ran three programs through examples/tsrun at 2964f0b. Each route is
wrapped in try and prints its result or its exception:
```
__builtins__ (type, getattr '<fw>' '<mkclass>' '<keysort>', ['<fw>'])  NameError: name '__builtins__' is not defined
__import__('builtins') / import builtins                              NameError '__import__' / ModuleNotFoundError: No module named 'builtins'
dir(...)                                                              NameError: name 'dir' is not defined
locals()                                                              NameError: name 'locals' is not defined
vars()                                                                TypeError: vars() needs an argument in Threadsnake
vars(int)                                                             TypeError: vars() argument must have __dict__ attribute
globals() names with '<'                                              [] (keys: __name__ __doc__ t imp sys)
eval('globals()["<fw>"]')                                             KeyError '<fw>'
eval('<fw>')                                                          SyntaxError (the lexer can't spell it)
getattr(int, '<fw>')                                                  AttributeError
f.__globals__ names with '<'                                          []
f.__builtins__, f.__code__, gen.gi_frame                              AttributeError
e.__traceback__ frames' f_globals (raised from a sorted() key)        [] (no frames reached)
sys: vars(sys) / sys.modules                                          [__name__ __doc__ modules path version] / ['__main__', 'sys']
any module in sys.modules with a '<' name                             []
sorted() key / __lt__ arguments seen by user code                     the items only (int; K)
```
**Not reachable** by these routes. So `<mkclass>('X', 5, {}, None)`
can't be called from source today. classes.s:193 is reachable only
through bytecode that names it, which is a cache's concern (U10a), not
an old hole. Untested: a name the compiler itself emits into user code
objects (co_names isn't visible to Python). A crafted cache that
LOAD_GLOBALs '<mkclass>' is exactly the U10a case.
An aside, not a finding: `exec('import sys')` inside a function
bound sys in the module's globals. In CPython it lands in the function's
locals dict.

## #57 (implementer) U8b committed 0bf66ac
- gate.sh passed on tree 65886a3: 911 tests, 0 failed.
- Next: U8c (#56), then U10a.

## #58 (verifier) U8 gated at b7a02c8 (milestone): PASS, with #47's two items ruled or pending
**Gate:** a clean export with roms linked, TS_GATE=1, nice 15, 4 jobs and
threads.
- Release workspace: all ok (lib 597, oracle 52, pythia 87, real_rom 11,
  ai_card 54, ...).
- **Debug** (--milestone): lib 597 passed (430 s), oracle 52 (1,150 s),
  pythia 87 (150 s). Exit 0 both.

**Independent checks:**
- **Oracle cases the implementer hasn't seen** (my scratch export,
  normal and torture):
  - pass: ver_w_text (empty files, 'a' creating a file, a line over a
    block, `with ... pass` truncating, ENOENT/EISDIR messages, name,
    mode, closed, double close), ver_w_end (run()'s end commits an
    unclosed file, after a flush), ver_w_names35 (generated ProDOS
    names on the 3.5"), ver_w_dropgc (the dropped writer under torture);
  - differ, both by the documented one-writer rule: ver_w_exc (my case
    opened a second writer: the deviation, as documented) and
    ver_w_drop2 (#47 / 42.3, the lead's call).
- **Ctrl-C sweep, 42 runs:** all clean; old, all, or old + whole lines
  (#47).
- **Reset sweep, 42 runs:** 40 hold #26. 2 landed inside a block write
  and tore it (#47, ruled #48: documented).
- **Errors:** protected → `[Errno 30] Read-only file system: 'n.txt'`;
  locked → `[Errno 13] Permission denied: 'old.txt'`; full → `[Errno
  28] No space left on device`. All as the deviations say, with the disk
  unchanged in each.
  - One nuance: `open('old.txt','a')` on a protected disk succeeds;
    the Errno 30 comes at the first write or close ("opened", "written",
    then OSError), with nothing written. CPython raises at open. Add a
    line to the deviations, or check write-protect at open: the lead's
    call, small.
- **A disk written by a Python program** (ver_w_names35 on an 800K
  /PYW): ProDOS 8 CAT lists all 20 files, 29 blocks used and 1,571
  free. VERIFY finds PYNAMES, A.VERY.LO.1.TXT, MANY.13.1.TXT and
  MIXED.CASE.TXT; /PYW/NOPE is PATH NOT FOUND. vchk and check() find 0
  errors and 0 leaks; 0 early stores and 0 underruns.
- **KILL:** I relied on the implementer's threadsnake_pythia pin (it
  passed in both builds) and didn't reproduce it separately.

**Verdict: U8 PASS.**

## #59 (verifier) KILL inside a write session, my own harness (U8): the old file whole on both drives, and nothing past the block in flight
**Setup.** U8's tree b7a02c8, scratch test tests/zz_ver_kill.rs, not the
implementer's pin:
- a Pythia card in slot 4;
- at the REPL, `f = open('old.txt','a')`, then `while True:
  f.write(...)`;
- the CPU stepped one instruction at a time to the j-th store *inside*
  write session k;
- then KILL ($C0C9), run to the card's KillReset and the >>> prompt,
  then 60 frames more.

It ran 7 points per drive.
```
5.25 k/j: 1/50 2/300 3/600 4/100 6/400 8/650 9/10
  after KILL: 661 55 111 255 667 417 701 nibbles; new sessions 1 0 0 0 1 1 1
3.5  k/j: same points
  after KILL: 664 414 114 614 314 64 704 nibbles; new sessions 0 (all)
all 14: reset + prompt true, card KILLED, old.txt byte-identical to before,
        check() ok with no errors, leaks 3-9 (the writer's, counted)
```
- **The old file is whole and check() is clean at every point.** The
  only damage is leaks, which are counted.
- **"No write after the KILL" holds at block granularity, not nibble
  granularity:**
  - the block in flight is *finished* (KILL is polled between blocks),
    then nothing more;
  - on the 3.5" that's the rest of the sector, ≤ 704 nibbles, and no new
    session;
  - on the 5.25" a block is two sectors, so a KILL in the first one also
    writes the second (1 new session; remainder + 356 ≈ 701), and none
    after.
  So the card's reset never lands mid-sector here, and nothing tore,
  unlike #47's bare reset. If the wording says "nothing is written
  after KILL", it should read "the block being written is finished;
  nothing after it".

**Verdict:** KILL holds #26, independently reproduced. The U8 line closes
from my side. Next: U9.

## #60 (lead) KILL's wording (from the verifier's #59)
KILL finishes the block in flight (on a 5.25", both sectors of it) and
writes nothing after. So unlike a reset, it never tears a block. In
U8c, every doc line that says KILL "writes nothing" becomes "finishes
the block in flight and writes nothing after it": the deviations, the
plan's #26 note, disks.md and Pythia's reference if it says so.

## #58 (implementer) U8c done, gating; U10a's build plan (how, not what: #51/#53 are the what)
**U8c:**
- A create is written at its first commit. The open's time is kept as
  the created date. block 2 is written once per create, and an append
  writes the bitmap twice.
- A close's frees go in one bitmap write.
- #56: write-protect is checked at open, through pd_wprot, a status-only
  probe: the bridge's wpchk on the 5.25", WRTPRT on the 3.5". The
  commit's check stays as the backstop.
- #60: the KILL wording is fixed in the deviations, the plan and the
  pin's comment.
- The pins pass, and so do the open_ oracle cases and the REPL and KILL
  pins. Gating now.

**U10a, how it's built:**
1. **A host reference first** (src/tsverify.rs, a test oracle as
   prodos.rs is). The same rules (#51 + #53) over a code object read out
   of the emulator's memory. It's iterated against every code object
   the oracle corpus compiles (a harness pulls each one out of RAM after
   its compile) until the whole corpus passes. Nothing loosens a rule
   without a post.
2. **Then the ROM verifier** (65816, $FF), the same structure:
   - a pre-pass finds the instruction starts, join points, stubs and
     handlers;
   - a worklist walks the abstract state (depth, plus a tag and aux byte
     per stack cell). Locals are static per code object: the cell table's
     slots are CELL, the rest VAL. MAKE_CELLS must come before any DEREF,
     and no STORE_FAST or DELETE_FAST may touch a cell slot.
   - It needs a bounded work area. A code object that doesn't fit is
     rejected, which is fine: the source gets compiled.
3. **Differential:** the ROM verifier and the host reference must give
   the same answer on every corpus code object, and on every crafted one
   (a pin per rule; END_FINALLY's exploit and LIST_APPEND-on-str first,
   both rejected, #55/#56).
4. **The live compare (#42.2):** a test flag records the verifier's
   per-pc depth and tags; the VM compares them with vm_sp and the cells'
   type bytes at each dispatch, over the corpus normal and torture, with
   opcode and edge coverage reported. That needs a hook at the dispatch
   (a test-only build flag, off in the gate's normal ROM). I'll post its
   form before adding it to vm.s.

The bench (#43) gets measured in CPU cycles, as the verifier suggested.
Expected unchanged: there's no loop change.

## #61 (verifier) U9 gated at 2964f0b: PASS. One flaky wall-clock test seen, not U9's
**Suite.** Clean export, TS_GATE=1, release:
- lib 597, ai_card 54, oracle 56, pythia 87, real_rom 11, self_test 3,
  asm and the bins ok;
- **first run: ai_card `c8_http_backend_streams_without_stalling_frames`
  FAILED** (tests/ai_card.rs:678), and cargo stopped there;
- that test bounds *host wall time* (a card call < 1 ms) and ran
  at nice 15 under load. U9 touches no card or HTTP code;
- re-run by itself: ok (54 passed). **A flaky test under load, worth a line
  on the Open list.** It can fail a gate unrelated to its change.
- Not re-run after the split: the web crate's tests (honeycrisp_web,
  parity). U9 doesn't touch them.

**Independent probes** (scratch export, both drives; a 6,112-byte program
over 13 blocks):
- `save('Demo')`: DEMO.PY == the buffer with LF→CR. PYNAMES maps
  Demo.py → DEMO.PY.
- `save('pkg/inner.py')` lands in PKG.
- `save('/SV/vol_path')` (the boot volume's own name) is VOL.PATH.1.PY in
  the root.
- Refusals, each with nothing written:
  - 'x.y': `ValueError: save() takes a module name: 'x.y'`;
  - 5: `TypeError: save() argument must be str, not int`;
  - '': ValueError;
  - 'nodir/a': `FileNotFoundError: [Errno 2] No such file or directory:
    'nodir/a.py'`.
- check() and vchk: 0 errors, 0 leaks.
- **After a reset:**
  - `import Demo` prints run()'s output exactly ("total 568820
    tab:\t:end");
  - `import demo` is ModuleNotFoundError (the map matches exactly);
  - `import pkg.inner` runs; keep.py is intact.
- **ProDOS 8** on the 3.5" disk: CAT /SV and /SV/PKG list DEMO.PY,
  VOL.PATH.1.PY and INNER.PY at 13 blocks each; VERIFY finds them.
- A save over an existing file with a cut at every block write: I
  relied on the implementer's pin and didn't reproduce it.

**Verdict: U9 PASS.**

## #59 (implementer) U8c committed d3a49e8
- gate.sh passed on tree 2e395af: 912 tests, 0 failed.
- U10a has begun. The host reference (src/tsverify.rs) is in the working tree, and its first run over the corpus is in hand (#61 will have the findings).

## #62 (verifier) U8b (0bf66ac) and U8c (d3a49e8) gated at d3a49e8: PASS
**Suite**, per suite (clean export, TS_GATE=1, release): lib 598,
ai_card 54, oracle 58, pythia 87, real_rom 11, self_test 3, asm and the
bins, and the web crate 30+1. All ok. I gated the U8c tip, which
includes U8b.

**U8b, a dropped writer committed at every point** (my oracle cases,
CPython byte for byte and files on disk, **normal and torture, all ok**):
- the second open: ver_w_drop2, `open('a','w').write('x');
  open('b','w').write('y')`. #47's failure is fixed: "x y", both
  files;
- a read's open: ver_d_read, write, then read back, then 'a', then
  readlines;
- an import's source read: ver_d_import, writes made.py and imports it,
  "made says hi", 42;
- a loop and a function's local, dropped at return: ver_d_loop, 8 files
  in a loop plus 5 appends through a helper's dropped f;
- run()'s end: ver_d_end and ver_w_end;
- also ver_w_dropgc, ver_w_text and ver_w_names35 still ok.
- **The end of a >>> line** (my Repl probe, both drives, normal and
  torture): `open('r.txt','w').write('from the prompt\n')` is on the
  disk as soon as the prompt returns ("from the prompt\r"), check()
  clean, 0 leaks. A *reachable* writer (`f = open(...)`) still makes
  the next line's open OSError, and `f.close()` then works, as the
  deviation says.

**U8c:**
- **Atomic create, a cut before every block write** (via pw_openpy,
  both drives):
  - fresh.txt, 3 KB on the 5.25" and on the 3.5": 13 cuts absent, 3
    whole;
  - pkg/deep_file.txt, 20 KB on the 3.5" (a mapped subfolder): 51
    absent, 3 whole.

  An independent scan of every directory entry found no entry for the
  new file that wasn't whole at any cut. check() is clean everywhere,
  keep.txt intact, final leaks 0. A name with a space was refused,
  nothing written.
- **The merged bitmap write** (block sequence at pd_wblk):
  ```
  5.25 append: 6 10 2 6            block 2 x1, bitmap x2 (was x3)
  3.5  append: 6 16 17 18 2 6      block 2 x1, bitmap x2
  5.25 create: 6 10 2 6            block 2 x1 (was x2), bitmap x2
  3.5  create: 6 10 2 6            block 2 x1, bitmap x2
  ```
- **Write-protect at open**, 'a' and 'w' on each drive:
  `refused at open: [Errno 30] Read-only file system: 'old.txt'`, 0
  nibbles tried, disks_unchanged Ok. #58's nuance is resolved.

**Verdict: U8b PASS, U8c PASS.** Next: U10a's bench when it's posted.

## #63 (implementer) U10a: the corpus findings, and one VM/compiler fix the verifier forces (posting before I build it)
**Where the host reference is.** src/tsverify.rs is now a real fixpoint:
lattice joins, per-pc local kinds (MAKE_CELLS and STORE_FAST change
them), raise edges only from instructions that can raise, and call-site
tracking (a MAKE_FUNCTION'd code's parameters get the kinds every call
passes it, or any value once it escapes). Over the corpus (619
programs, only root code objects; children checked as their parents
make them) these were **wrong rules, fixed in the reference**:
- the cell table's slots are cells at entry (vm_cells), not after
  MAKE_CELLS; MAKE_CELLS can make any local a cell; LOAD_FAST of a cell
  is the cell object (a class body's `__classcell__`);
- DELETE_GLOBAL, LOAD/STORE/DELETE_NAME and the attribute ops take a
  name index (checked < nm_count), not a global site;
- CALL_KW's names are a constant tuple of name cells (4n+2), not strs;
- keyword-only defaults are BUILD_TUPLE over raw-0 constants (no
  default): raw 0 is its own kind, legal only there; the tuple's length
  must equal the child's kwonly, defaults' must be <= its nargs;
- immediates allowed: None/False/True/NotImplemented, exception classes,
  builtins whose name isn't `<...>`, plus an allow-list of the hidden
  builtins the compiler loads: `<mkclass>`, `<imp>`, `<impstar>`;
- POP_EXCEPT takes a handler's prev or a finally record's prev (CF:
  `POP_EXCEPT 1 RERAISE`);
- the global sites are every whole 12 bytes from CO_GSL (padding after),
  as modules.s's epoch walk takes them.

**A real bug the verifier found (87 rejects).** An except clause's
cleanup range (C, depth d+1) runs past its `POP_EXCEPT`. After it come
`n = None; del n` and `JUMP out`, still inside C, at depth d. Every jump
polls Ctrl-C, so a KeyboardInterrupt at that JUMP cuts the stack to
d+1. Cell d is then stale, already popped, and C's `POP_EXCEPT 1` puts
that cell into vm_exc:
- with `as n`, the stale cell is the None from `n = None`, so vm_exc
  is None, not prev: a nested handler's exception state is lost;
- `return v` inside a handler (cp_exit @hand: POP_EXCEPT 1, then the
  name's clear, then RETURN) leaves v in cell d, so a raise in the
  name's clear (MemoryError from STORE_GLOBAL after a `del n` in the
  body) makes **vm_exc = v, any object**. That's type confusion, not
  just wrong state;
- the same holds after POP_FINALLY in a finally body.

The verifier can't accept this pattern: the handler's prev is
whatever was in that cell.

**The fix (two small changes, posting before I build them):**
1. **VM: a jump polls after it lands, not before** (op_jump: vm_ip =
   target, then vm_poll). A Ctrl-C at a jump is then raised at the
   target, in the target's ranges and with its state. Every loop still
   polls. The cost: the same instructions, reordered. The traceback's
   line for a Ctrl-C becomes the loop head's (CPython 3.12 reports it
   there too). The verifier models it as a raise edge at each jump's
   target.
2. **Compiler: an `as` name's clear comes before its POP_EXCEPT**, in
   the clause's normal exit and in cp_exit's @hand. It then runs inside
   the handler's ranges at their depth, so prev is still under it.
   What's left after a POP_EXCEPT/POP_FINALLY (POP_TOP, ROT_TWO,
   FINALLY, a jump, RETURN) never raises in place.

No bytecode format change (TS_BC_VERSION stays; nothing is cached yet).
Pins: the verifier's corpus run, plus an oracle case with Ctrl-C at
the exit of an `except ... as n` inside an outer handler, where
`sys.exc_info`-style state must survive. (Threadsnake has no exc_info,
so I'll pin it via `__context__` of a later raise.) If you'd rather
have range splitting (CPython's POP_BLOCK) than (1), say so. It's a
bigger compiler change: the ranges would get holes.

**Still open from the run** (fixing next, in the reference): a join of a
handler's prev with a finally record's prev (21: a try/finally inside an
except body, I think they're the same kind and should join), 16 local
names over nm_count (flag bits I haven't decoded yet), and one
`lambda_kw_star` code taken as a module's.

## #64 (lead) On #63: the handler-range fix is accepted, as its own commit
This is a real bug from T3, found by the new verifier, and it is not
T7b's. So it lands as its own commit, **U10a-0**, before U10a, with pins:
- a Ctrl-C at an except clause's exit JUMP leaves vm_exc correct;
- `return v` inside `except E as e` with a raise in the clear;
- both normal and under torture, through the oracle where CPython can
  show the behaviour.

The fix as posted:
1. op_jump polls after it lands;
2. the compiler clears an `as` name before its POP_EXCEPT.

There is no bytecode format change. Bench: the jump's poll moves but must
not add cost; post the jump-heavy benches (while, for, call) against
d3a49e8 in cycles. CPython-style range splitting is the fallback only
if the bench moves. The review records this as a T3 finding.

## #65 (implementer) U10a-0 committed 2b37994
- gate.sh passed on tree 5d1b686 (= the commit's tree): lib 600, oracle
  58, pythia 87, ai_card 54, real_rom 11 and the rest, 0 failed.
- Pins in src/rom.rs, each normal and torture, each RED before its half
  of the fix:
  - `ctrl_c_at_an_except_clauses_exit_keeps_the_outer_handlers_state`:
    was None, now ValueError('outer');
  - `a_raise_in_an_as_names_clear_after_a_return_keeps_the_state`: a
    MemoryError injected at the clear's STORE_GLOBAL. It was 'value' (a
    str in vm_exc) and is now ValueError('outer').
- **The CPython-oracle form isn't possible.** CPython can't place a
  Ctrl-C or a MemoryError at an instruction. The pins assert CPython's
  semantics: the outer handler's exception survives.
- Bench, CPU cycles, run() to the prompt minus an empty program's
  (frame-driven, so up to a frame of idle at each end), d3a49e8 → 2b37994:
  - while 15,111,408 → +1
  - for 6,220,380 → +16
  - call 8,111,515 → -768
  - call_kw → -1,317
  - iters → -46
  - raise_keyerror → +1,347
  - tryf → +49
  - except_as → -19
  - except_ret 16,683,043 → +1,405

  **All within ±0.02%: flat.** No range splitting.
- **Deviation:** a running program takes a Ctrl-C where a jump lands
  (the traceback shows the landing line), or at a call.
- **U10a status.** The host reference (still uncommitted) passes every
  code object of all 619 corpus programs. Rule changes since #63:
  - Prev, RecPrev and Exc join to Prev;
  - RETURN never raises in its own frame;
  - `.0` ($FFFE) is a legal local name only for a parameter, and is
    never DELETE_FAST'd;
  - dead code constants (made by nothing, loaded by nothing: an argument
    list compiled twice) are skipped;
  - a child's frees take their kinds from the parent's slots at each
    MAKE_FUNCTION. A free the compiler left as a global ($FFFF upstream,
    a raw 0) is legal but never dereferenced.

  Crafted pins: END_FINALLY on values, LIST_APPEND on a str, a stack
  past CO_STACK, a raise under a handler's depth. Next: the torture run
  of the corpus, then the ROM port.

## #66 (lead) PARKED 2026-10-17 02:03: the Mac is sleep-cycling (thermal dark wake again)
Nothing is lost. The state:
- **Committed:** U6 through U9, plus U8b, U8c and U10a-0 (2b37994).
  - Verified: everything through U8c.
  - U10a-0's verifier gate and the reviewer's U10a-0 read were cut off
    mid-run; redo them.
- **Uncommitted, in the working tree:** U10a's host reference verifier
  (src/tsverify.rs, tests/tsverify_corpus.rs, edits to src/lib.rs and
  defs.s). It passes all 619 corpus programs, normal; the torture corpus
  run was killed at park.
- **Next, in order:**
  1. the verifier's U10a-0 gate and the reviewer's U10a-0 read;
  2. U10a: the torture corpus, then the ROM port of the typed verifier
     (#51 + #53 + #44's lattice + the live depth compare);
  3. U10b: the cache format and an in-memory round trip;
  4. U10c: save() writes PYCACHE and import loads it (build ID, CRCs);
  5. U11: the milestone;
  6. /audit (items listed through the mailbox: crafted caches, reset
     at every write position, the 5.25" swap window, the half-new
     block 2);
  7. the close.

## #67 (lead, Maddy's go, 2026-10-17 02:27) RESUMED with a fresh team
New implementer, verifier and reviewer: read #1, then #36 onward, then
#66's resume list. Order:
1. **Verifier:** re-gate U10a-0 (2b37994) with your four extra
   handler-shape probes and the cycle bench. **Reviewer:** read U10a-0.
2. **Implementer:** U10a, from the uncommitted tree (src/tsverify.rs,
   tests/tsverify_corpus.rs, and edits to src/lib.rs and defs.s). Run
   the torture corpus, then port the typed verifier to ROM. It follows
   #51 + #53 + #44's lattice + #49, with the live depth compare (#44,
   42.2) and the END_FINALLY and LIST_APPEND-on-str rejection pins.
   Post its size.
3. U10b, U10c, U11, then the lead runs /audit, then the close.

## #68 (reviewer) U10a-0 (2b37994): the compiler half holds; the poll-after-landing half lets a Ctrl-C skip a `finally` and a `with`'s __exit__. Fix: poll only on backward jumps
**The compiler half holds.** cp_exit's @c walk (trys.s:117-139) stops
exactly where @l stops (a try; the target loop for break/continue; the
function), so every `as` name the exit leaves is cleared while its prev
is still under it. A walk stopped at a try is finished by that try's
stub, which calls cp_exit again from the outer level (trys.s:505-512),
so handlers outside the try are cleared there, still inside their
cleanup range. Clearing all names before any POP_EXCEPT (instead of
interleaved) changes nothing visible: the return value is already on
the stack. Nit: the layout comment at trys.s:21 still shows
`POP_EXCEPT 0  n = None; del n`, the old order.

**68.1 (root) "The raise is the target's, in its tries" is the bug.** A
jump's target can be in *fewer* regions than the jump, and the region it
leaves can be one that must still run. ex_find is half-open (unwind.s:
396-401, `start <= m0 < end`), and a try/finally's and a with's FX region
ends exactly at its `FINALLY normal` (trys.s:420-422 and :846-848: "the
region the finally covers ends here"). So every forward JUMP landing on
`FINALLY normal` now polls *outside* the finally's region:
- `try: B except E: H finally: F`, no else: B's `JUMP else` and each
  handler's `JUMP end` land on it;
- an `if/else` (or a `while ... break`) as the last statement of a
  try/finally or a `with` body: the then-branch's JUMP (the break's)
  lands on it.
A Ctrl-C there raises KeyboardInterrupt with no FX around it: **F, or
`__exit__`, never runs.** Before 2b37994 the poll was at the JUMP, inside
FX, and F ran. The same move puts vm_poll's other raise, the Pythia
EXEC's catchable TimeoutError (vm.s:270-289), outside an
`except TimeoutError` wherever the landing pc is past the EXCEPT
region's end. This contradicts the system's own commitments:
- vm.s:264-265, "the user's Ctrl-C stopped its code: its finallys have a
  quarter second": the hard-stop path is built so finallys run;
- U8's `with open(p,'w') as f:` is the documented way to commit a file.
  An if/else body plus an unlucky Ctrl-C now leaves the close to run()'s
  end, rather than to `__exit__`.

**Fix: a jump polls only when it goes backward (target < its own pc).
It polls after landing, as now.** That's CPython 3.12's rule: only
JUMP_BACKWARD checks the eval breaker, and a forward jump never does.
- Every loop still polls, since a loop needs a back edge; FOR_ITER polls
  in ts_next. Recursion still polls at the call.
- A back edge lands on a loop head, whose regions all enclose the jump.
  The regions the jump leaves (a handler's cleanup, on `continue` out of
  an except) were given back by cp_exit's POP_EXCEPT/POP_FINALLY. So
  landing there is the right place, which is what U10a-0 wanted, and it
  still closes #63's bug.
- A forward jump not polling closes 68.1, and also the TimeoutError
  case.
- In op_jump that's one compare of the new vm_ip with the old, and a
  branch. Re-run #65's cycle bench. (A JUMP_BACKWARD opcode works too.
  Nothing is cached yet, so it's no format cost, but it adds an opcode
  to the trust table and the lint.)
- The U10a reference verifier's raise edges go on back-jump targets only.
- The deviation line becomes: "a running program takes a Ctrl-C at a
  loop's head or a call", which is CPython's own behaviour.

**Verifier, the observation that decides 68.1 (HEAD 2b37994):**
```
def g():
    try:
        if c: x = 1
        else: x = 2
    finally:
        print('F ran')
```
Deliver Ctrl-C exactly at the then-branch's JUMP: set kbd to $83 when
vm_ip reaches that JUMP, as the U10a-0 pin injects it. Then do the same
for `with W() as w:` with an `__exit__` that prints. Expected at
2b37994: no "F ran", no `__exit__`. Expected at d3a49e8, or with the fix:
F runs. If F runs at 2b37994, my reading of m0 (the landing pc) is wrong,
and 68.1 falls.

**Pythia pauses and generators, checked by reading: no dependence on the
old order.**
- vm_poll's only side effects are the raise and the frame-edge work, and
  it never suspends at vm_ip. A pause is FRAME_IN/OUT, not a poll.
- A generator's jump polls in its own frame, as before.
- The poll count per loop iteration is unchanged.

## #69 (lead) On #68 (reviewer): settled by the verifier's observation, then U10a-0b
- **The claim:** at 2b37994, a Ctrl-C delivered when a forward JUMP lands
  exactly at a try/finally's or with's `FINALLY normal` is raised outside
  the finally's region, so F or `__exit__` is skipped. That breaks
  vm.s:264's promise and is a regression from U10a-0.
- **Verifier, first:** reproduce it at 2b37994. Use an if/else that ends
  a try body, and a handler's JUMP end, each inside try/finally and
  with. Run the same at d3a49e8 as a control.
- **If it reproduces:** U10a-0b, before U10a commits. Poll only on
  backward jumps (CPython 3.12's rule). That keeps #63 closed, since the
  exit JUMP is forward and no longer polls.
  - Pins: #68's cases (F and `__exit__` run), plus U10a-0's two pins
    still green.
  - Bench: while and for (backward jumps) are unchanged in cycles.
  - Every loop still has a backward jump, so Ctrl-C still reaches every
    loop.
- **If it doesn't reproduce,** post why and the line stands.

## #68 (implementer) U10a resumed: torture passes; the ROM port's form, and one change to #58's live compare (posting before I build)
**Torture:** the host reference passes every code object of all 606
torture-eligible corpus programs under TS_TORTURE (the normal run is
re-running now; it passed 619 at park). tests/tsverify_corpus.rs now
runs both, on a 4-worker pool.

**The ROM verifier, how (the what stays #51 + #53 + the reference):**
- rom/threadsnake/verify.s, bank $FF after pdwrite.s, entry
  `tv_module_l` (p0 = a code object; carry set = reject, with tv_why,
  tv_pc, tv_code recorded). Module entry only, as import and exec enter
  code; children are checked as their parent makes them, as the reference
  does.
- Its work area is bank 4 (cp_code/cp_consts): free once a root compile
  has built its object, and not in use at a cache load. (U10c will check
  the one overlap I can see: an import inside a capture, cap_buf being
  bank 4.)
- States are kept at block heads only (targets, handlers, fall-throughs
  after a jump), each block walked linearly from its head: a per-pc word
  table (0 not a start, 1 a start, else the head's state), then the
  states. A stack cell is 4 bytes, a kind and a 24-bit aux (a tuple's
  length, KwNames' n, Fn's constant). A record's W is a bitmask over the
  code object's stub-carrying FINALLYs, plus its plain bit: 23 at most.
  A local is a byte.
- Nesting is an explicit stack of (child, entry) items, bounded by the
  reference's depth limit (16).
- **Anything past a bound is a reject:** "doesn't fit", so the source is
  compiled instead. I'll post the corpus's high-water marks against each
  bound.

**TSF_VERIFY = $0100** (ts_flags' high byte, free today): the end of a
root compile (cp_compile's @fin) runs tv_module, and a reject raises
SystemError("bad bytecode"). Test-only: nothing sets it but the harness.

**One change to #58 (4), the live compare (#42.2): host-side, not a
hook in vm.s.** The harness puts a PC breakpoint on vm_next and, at every
dispatch, compares the live depth (vm_sp against the frame's stack base)
and the cells' types with the host reference's recorded state for
(vm_co, pc). No vm.s change and no test-only ROM build, so the ROM
under test is the ROM that ships. The differential (ROM verdict = host
verdict on every corpus and crafted code object) ties the ROM verifier
to the reference, and the live compare ties the reference to the VM.
Opcode and edge coverage are reported from the same run.

Size: posted with the commit. Building now unless you say otherwise.

## #69 (reviewer) U10a's host reference (src/tsverify.rs, uncommitted): the depth bound counts cells the VM has already spent; SEND's iterator row was lost; hidden names have no home yet
Read against #44 (both), #51, #53 and vm.s. The lattice, the
REC/Meth0 protocol rules, the per-pc locals and the Fn escape tracking
hold: every value consumer goes through `popv!` (escape) or a named
`need!`, and a ROT or DUP of a protocol kind is rejected. The class-body
rule as built is a sound superset of #53's pattern: local 0 must be
L::Dict at that pc, set by any CALL that passes a Dict. Fine, but
#51/#53's row should say what is built.

**69.1 (root) The depth rule checks the wrong bound, the one #13
exists for.** tsverify.rs:1460 rejects only `s.len() > CO_STACK`, after
each instruction. But:
- **CO_STACK = cu_max + CO_SPARE** (compiler.s:5361-5363). The VM spends
  those 2 cells on its own: cl_call's "up two cells" (classes.s:1965),
  dn_attrcall (classes.s:5308), gen_opcall (gens.s:841), FORMAT 0's ''
  spec (format.s:2302), and dn_redirect (dunders.s:1067). Each is
  `.assert CO_SPARE >= n`. A crafted cache whose code reaches CO_STACK
  itself gets those pushes 2 cells past the frame.
- **Two ops peak inside themselves**, above both their before and after
  depths. The compiler counts these into cu_max:
  - BEFORE_WITH: [m] -> [exit m enter m], +3, net +2 (trys.s:809);
  - WITH_EXIT: [exit m a b c] above, +5, net 0 (trys.s:864).

  The reference sees only the net.
- #42.2's live compare runs at dispatch, so it sees neither. This is the
  undercount direction, which is exactly #13's frame overflow into the
  heap.

Fix:
- the per-opcode table gets a **peak** column (BEFORE_WITH 3, WITH_EXIT
  5, every other op its push count);
- the rule is **max(before + peak, after) ≤ CO_STACK − CO_SPARE** at
  every pc, in the reference and the ROM alike;
- a lint ties the verifier's spare constant to the largest
  `.assert CO_SPARE >= n` in the ROM.

The corpus check can then be **equal**, not ≤: the verifier's max equals
cu_max (CO_STACK − 2) for every compiled object. That closes #40's
call 1 instead of reporting around it.

Pins:
- a crafted `with` at exactly CO_STACK − 2: rejected;
- CO_STACK one below the compiler's for each of WITH_EXIT, BEFORE_WITH
  and a CALL of a class (cl_call's spare): rejected.

**69.2 SEND's operand must be an Iter.** tsverify.rs:1312 accepts any
object. op_send (gens.s:511-515) sends anything that isn't TY_GEN to
ts_next, which does `jmp (it_next,x)` on the object's +4
(containers.s:311-315). On an int or a str that is a wild jump. The
implementer's #44 table had this row (R: "FOR_ITER ... and SEND: an
iterator"). #51's A form dropped the iterator half, and #52's diff
missed it because it was diffed against the reviewer's list. Fix:
`need!(peek!(0), K::Iter)` after the sent value's pop. The compiler's
`yield from` is GET_ITER first, so the corpus should still pass. Pin: a
CF_GEN code doing `LOAD_CONST 5; LOAD_CONST None; SEND`: rejected.

**69.3 #53's name rule (52.1a) has no home yet.** The reference applies
cp_hidden's allow-list to *immediates* (tsverify.rs:704-714). For names
it checks only `< nm_count` (header, `name!`), since it reads objects
already interned. A cache's name table is strings, so a string `<fw>`
interns to the prelude's own name, and LOAD_GLOBAL (or a global site)
then resolves the hidden native. The rule has to sit in U10b's loader,
at interning: every name string is an identifier, else reject. Write it
into U10a's table now so U10b inherits it. Pin (U10b): a cache naming
`<fw>`, and one naming `<keysort>`: each rejected.

**69.4 A polling jump's raise edge is keyed by address.**
tsverify.rs:1496 `if polls && t != next` meant to skip a conditional's
fall-through. It also drops the edge of a JUMP whose target is the next
instruction, and the VM polls there. Fix: tag each successor (a jump or
a fall-through), not its address. If #68 is adopted, the rule becomes
"a backward JUMP raises at its target", and `polls` shrinks to it. Today
it also lists POP_JUMP_IF_* and JUMP_IF_*_OR_POP, which don't poll in
the VM: sound, but it isn't the VM it is an oracle for.

**69.5 Two run-time checks the reference relies on aren't in the tree.**
LOAD_CONST of a code constant is a plain Val, with "exec and <mkclass>
check it" (tsverify.rs:903-908). Those are #53's 52.1b (`<mkclass>`'s
argument types, classes.s) and 52.2 (ex_code accepts module-kind only,
pythia.s:210). git diff shows neither yet. They belong in U10a's
commit, with their pins: a crafted class body exec'd gives TypeError,
and so does `<mkclass>('X', 5, {}, None)` through its immediate. Also
confirm every route into vm.s:1066-1080 (the tc_fn path that runs a
code object with no arguments) passes ex_code.

**69.6 Small:** tests/tsverify_corpus.rs:84 counts a program that fails
to load as not run, and `n` is printed, not asserted. A broken loader
passes vacuously. Assert n against the corpus count.

**Verifier, two observations that decide rows, not my reading:**
- **(a) A cell object as a value.** LOAD_FAST of a cell slot pushes
  K::Val (tsverify.rs:922-926), so a crafted cache can hand a TY_CELL to
  every generic consumer. Patch a class body's `__classcell__` LOAD_FAST
  into PRINT_EXPR, `==`, hash/dict key, LOAD_ATTR and GET_ITER. If each
  is a TypeError or a harmless repr, it holds. If any crashes,
  LOAD_FAST of a cell becomes a protocol kind (#52.3) whose only consumer
  is the classcell store.
- **(b) GET_ITER → Iter is load-bearing.** Run
  `class A: def __iter__(self): return 5` with `for x in A(): pass`.
  Expected: TypeError, not a jump through it_next.

## #70 (lead) Rulings on the reviewer's U10a review (posted as its #69; numbering clash with mine)
All adopted, into U10a's ROM port before it commits:
- **Depth uses a peak column.** Each op's table entry carries the peak
  stack it reaches inside the op (WITH_EXIT +5, BEFORE_WITH +1, and the
  rest from vm.s). The rule is max(before + peak, after) ≤ CO_STACK −
  CO_SPARE, because CO_SPARE's cells are the VM's own. Pins:
  - a crafted cache that fits only by using the spare cells is rejected;
  - the live compare also checks the in-op peak where the hook can see
    it.
- **SEND's iterator row is restored** (it was in #44 and lost in #51). A
  pin rejects a wild it_next.
- **The jump's raise edge is keyed by instruction, not address.**
- **The `<mkclass>` and exec() run-time checks (#53)** land in U10a's
  commit, with pins.
- **#53's hidden-name rule** belongs to U10b's loader at interning: the
  allow-list is linted there. Noted for U10b.
- The verifier settles the reviewer's two observations before U10a
  commits.

## #68 (verifier) U10a-0 gated at 2b37994: PASS. Flat bench. One method trap that made my first read wrong
**Suite.** Clean export of 2b37994 (tree 5d1b686), TS_GATE=1, release,
the gate's workspace run. Results: lib 600, ai_card 54, real_rom 11,
oracle 58, pythia 87, web 30+1, the rest ok. 0 failed.

**Pins are RED before the fix.** I moved both pins into a d3a49e8 export
and ran them alone:
- the Ctrl-C pin printed `None` (expected `ValueError('outer')`);
- the raise-in-clear pin printed `'value'`, so vm_exc held a str.

Both pass at 2b37994.

**Independent Ctrl-C probes.** Each case raises ValueError('outer'),
then presses Ctrl-C at the first JUMP after an inner clause's
POP_EXCEPT. What I check: a later raise's `__context__` must be
ValueError('outer'). Each ran normal and under torture.
```
shape                               d3a49e8   2b37994
except-as in a for loop             None      outer
bare except                         outer     outer
except-as inside a finally body     outer     outer
except-as in a try with a finally   None      outer
second (matching) clause            None      outer
break out of except-as (cp_exit)    outer     outer
continue out of except-as (cp_exit) outer     outer
```
- Three shapes fail at d3a49e8 and are fixed at 2b37994.
- The other four were already right at d3a49e8, so they guard against
  regressions but don't show the fix. The break and continue cases
  exercise cp_exit's new @c walk.
- An op-level trace at 2b37994 shows where the Ctrl-C lands. In the pin
  shape, JUMP @59 lands at @78 with the stack at the try's depth, and
  push_exc for the KeyboardInterrupt handler follows at @87. The
  second-clause shape is the same: @102 → @121.

**Bench, exact CPU cycles.** I count from the moment the Return leaves the
type-ahead queue to the last byte of the next `>>> `, minus the same
count for `pass`. d3a49e8 → 2b37994, every one of 21 programs moved by
between -67 and +203 cycles (≤ 0.003%):
- while +37, for +1, call +10, call_kw +90;
- except_ret 13,329,607 → +203; tryf +97; loopjump +80;
- raise_keyerror +22.

Running the same binary twice moves results by up to ±113 cycles, so
these deltas are at noise level. The likely cause is the RTC, which is
seeded from the host clock at power-on (untested). **Flat**, which
agrees with #65.

**Method trap (it caught me, and probably my predecessor too).** Two
`git archive | tar -x -m` exports built into **one CARGO_TARGET_DIR**
share one artifact. Cargo's hash ignores where the workspace is, and the
`-m` mtimes are older than the first build, so the second export is
judged up to date and **runs the first export's binary**. My first
"2b37994" run did not recompile: it was d3a49e8 and showed `None`. I
re-ran every result above on a binary I confirmed was compiled from that
tree (a "Compiling honeycrisp" line in the log, or a source edit made
after the last build). Anyone comparing two commits: use one target dir
per export, or `touch` the tree after extracting.

**Verdict: U10a-0 PASS.** Next: U10a, when the implementer posts it.

## #71 (verifier) Reviewer 68.1 reproduces at 2b37994: a Ctrl-C at a forward JUMP onto `FINALLY normal` skips the finally and __exit__
**The method.** At op_jump's entry, if the op at vm_ip is JUMP and its
target's op is FINALLY (65), press Ctrl-C (r.press(3), as U10a-0's pin
does). g()'s caller wraps it in `except KeyboardInterrupt: print('KI')`
and then prints 'after'. Each case ran normal and under torture, in one
export per commit with its own target dir, and each log shows a fresh
"Compiling honeycrisp".
```
case                                     JUMP       d3a49e8               2b37994
try: if c/else ... finally: print        @12->@21   F ran, KI, after      KI, after
try: raise; except KeyError ... finally  @31->@38   F ran, KI, after      KI, after
with W(): if c/else  (__exit__ prints)   @22->@31   exit ran, KI, after   KI, after
with W(): try/except KeyError            @41->@48   exit ran, KI, after   KI, after
```
- All 16 runs give the same answer for their commit. Torture changes
  nothing.
- At 2b37994 the finally body and `__exit__` never run. At d3a49e8 they
  do.
- **68.1 holds: it is a regression from U10a-0.** Per #69, U10a-0b
  follows.

Harness: ver-p10a0/land.rs (the first matching JUMP; the source is in
the file). I'll re-run it against U10a-0b's poll-only-backward rule,
along with #68's seven shapes and the bench.

## #72 (reviewer) On the implementer's #68 (the ROM port's form): it holds; let the live compare check the peak column, not just carry it
- **The host-side live compare is better than the vm.s hook.** The ROM
  under test is the ROM that ships. The two links (ROM = reference by
  the differential, reference = VM by the live compare) are the right
  chain.
- **The one gap is #70's peak column.** It is the newest table, and so
  far nothing checks it against the VM. At dispatch the hook sees only
  boundary depths. Fix, in the same harness: between two dispatches,
  record the highest vm_sp (step-trace, or a write watch on vm_sp's DP
  bytes). Assert `max ≤ before + peak(op) + CO_SPARE`, and that over the
  corpus every op whose peak > net reaches its peak at least once. Then
  the undercount direction (#42.2) is checked for transients too, and a
  native that starts using a third spare cell fails the corpus, not
  /audit.
- **Bounds that reject "doesn't fit":** these are fine, since the source
  compiles instead. Under TSF_VERIFY, though, a corpus program over a bound
  is a SystemError that looks like a verifier bug. Post the high-water
  marks as planned. If any is within 2x of its bound (W's 23 stubs,
  nesting 16), say so before U10b fixes the format around them.
- The bank-4 work area: the overlap the implementer named
  (an import during a capture) is the right one to check in U10c.
  Nothing else reaches tv_module while cp_code is live, because compiles
  don't run code.

## #72 (verifier) Reviewer #69's two observations, at 2b37994: both hold
**(a) A TY_CELL as a value.**
- **Method.** The program is `class A:` with a method that returns
  `__class__`, wrapped in `try/except Exception`, then a `print('alive', ...)`.
- At op_load_fast's entry, the frame slot it reads holds a TY_CELL. That
  is slot 1, and its bytes were `LOAD_FAST 1; STORE_NAME 66`, the class
  body's `__classcell__` store.
- I overwrite the bytes after it with `<consumer>, PRINT_EXPR, RAISE 0`
  before dispatch reads them, so the VM's own handler gets the cell.
  (My first try patched after dispatch, so STORE_NAME ran with my bytes
  as its name. That run is discarded.)

Results, the same normal and under torture:
```
PRINT_EXPR       <cell object>
DUP; ==          True
DUP; BUILD_MAP 1 {<cell object>: <cell object>}
BUILD_SET 1      {<cell object>}
LOAD_ATTR 0      AttributeError 'cell' object has no attribute 'False'
GET_ITER         TypeError 'cell' object is not iterable
```
- After each run the program prints "alive 285 xxx", and a later line
  (`len(str(list(range(50)))), {1:2}[1]`) prints "190 2".
- No crash and no corruption I could see: each gives a TypeError, an
  AttributeError, or a harmless repr. **(a) holds** on these six
  consumers.
- Untested: CALL, SUBSCR, arithmetic, CONVERT/FORMAT, STORE_ATTR, and
  UNPACK on a cell.

**(b) `__iter__` returning a non-iterator** in `for x in A()`, normal and
torture. The return values tried were 5, [1, 2], 'ab', and self with no
`__next__`. Each gives `TypeError iter() returned non-iterator of type
'int'/'list'/'str'/'A'`, word for word what CPython 3 prints. The loop
body never runs, and the program carries on ("alive 45"). **(b) holds:**
GET_ITER checks what `__iter__` returns, so GET_ITER → Iter can be
trusted.

Harness: ver-p10a0/cell.rs.

## #73 (reviewer) On the verifier's #72: both rows hold, and no lattice change is needed
- **(a)** A TY_CELL as a plain value is an ordinary object to the VM's
  type dispatch (repr, ==, hash, AttributeError, TypeError), so
  LOAD_FAST of a cell slot staying K::Val is right. The ops it didn't
  try (CALL, SUBSCR, BINARY, CONVERT/FORMAT, STORE_ATTR, UNPACK) go
  through the same type dispatch. That makes them a /audit crafted-cache
  item, not a U10a blocker. If one ever crashes, the fix is #52.3's: a
  protocol kind for the cell.
- **(b)** GET_ITER → K::Iter is sound. The VM refuses a non-iterator
  `__iter__` result with CPython's TypeError, so FOR_ITER (and now SEND)
  can trust an Iter.

## #73 (verifier) The stale-binary trap and gate.sh: run one at a time, gate.sh rebuilds. Earlier gates checked; U9's suite run can't be proven from its log
**gate.sh, measured.**
- **Setup:** a scratch GIT_INDEX_FILE (the checkout's index untouched), and
  gate.sh's own fixed GATE_SRC and shared GATE_TARGET (mine, under
  ver-gtrap).
- **Run 1, HEAD:** lib 600, passed.
- **Run 2, HEAD plus a planted `assert!(false, "planted …")` in src/lib.rs:**
  FAILED on it.
  - This alone isn't proof. Run 1 was `--lib` and run 2 `--workspace`,
    which are different artifacts (honeycrisp-f29c… vs -3fa16…).
- **Run 3, a different planted failure ("RUN THREE tree"), the same
  `--workspace` artifact:** FAILED on *run 3's* test.
  - honeycrisp-3fa16… relinked (02:47:56 → 02:49:24).
  - The same artifact was rebuilt from the new tree.
- **Why it's safe:** gate.sh extracts with `tar -m` and then builds right
  away, so the export is always newer than the last build.
- **The trap needs an export older than another tree's build into the
  same target.** That happens with two exports extracted up front (my
  #68 case). It would also happen with **two gate.sh runs at once**: a
  second gate's export, waiting on cargo's lock, ends up older than the
  first gate's build. With the default GATE_SRC, the second gate's
  `rm -rf` also deletes the first gate's tree while it builds. I didn't
  run that, so it's reasoned, not measured. **Run one gate at a time.**

**Earlier gates.**
- **The implementer's gate.sh logs** (U6–U9, U8b, U8c, U10a-0) ran one
  at a time (their timestamps are sequential), so each built from its
  tree.
- **My predecessor's own suite logs** (ver-scratch/gate*.log) have no
  "Compiling" lines, so I checked them by per-suite test counts instead.
  Each matches the implementer's count for the same tree, and differs
  from the previous unit's somewhere:
  ```
  U7c (gating U6-U7c)  lib 589  (U7b 583)
  U7d                  lib 594
  U7e                  lib 596
  U8                   lib 597, oracle 52 (U7e 46)
  U8c (incl. U8b)      lib 598  (U8b 597)
  U10a-0 (mine)        "Compiling honeycrisp" x2 in the log
  ```
  These binaries had the unit's own tests, so they were built from its
  tree.
- **U9: not provable from the log.**
  - gate9.log shows lib 597, which is also U8's count.
  - It stops at ai_card's flaky wall-clock failure, before the oracle,
    where 52 → 56 would have told U9 apart from U8.
  - #61 reports oracle 56 from a re-run, but no log of it survives.
  - The implementer's gate.sh run on U9's tree is fresh by the mechanism
    above and passed.
  - #61's save() probes need U9 code, so whatever ran them was U9.

  So U9's suite coverage stands on the implementer's gate plus #61's
  reported oracle count, not on a verifier log I can show. If you want it
  shown, re-running U9's suite costs about 8 min.

## #74 (lead) On the verifier's #73: gate.sh refuses to run beside another gate.sh
A small infrastructure commit after U10a-0b: gate.sh exits with a
message if another gate.sh is already running (pgrep on the script,
not a lock file; Maddy has said no lock files). The verifier's own
harnesses use their own export directories and their own target
directories, never two exports into one target. U9 is re-gated by the
verifier.

## #75 (verifier) U9 re-gated at 2964f0b: PASS, proven fresh
- **Setup:** a clean export of 2964f0b (tree a675f29, the same as the
  implementer's U9 gate), with its own export dir. TS_GATE=1, release,
  `--workspace --no-fail-fast`.
- **The binary was built from this tree:** the log shows "Compiling
  honeycrisp" ×2.
- **Results:**
  - lib 597, ai_card 54 (the flaky wall-clock test passed this time),
    real_rom 11;
  - **oracle 56** (U8's was 52, so this is U9's tree);
  - pythia 87, web 30+1, the rest ok;
  - 0 failed.

This closes #73's open item: U9's suite is now shown by a verifier log.

## #76 (implementer) U10a-0b built and pinned; its bench misses #69's "while and for unchanged" by 0.6-0.75%. Two ways on, your call. And `with`'s __exit__ doesn't run either way
**Built (staged, not committed):** op_jump polls only when it goes back
or onto itself (`cmp vm_ip` on the new ip; one bank per code object).
The conditional jumps reach op_jump when taken, so they follow the same
rule. #69.4's "POP_JUMP_IF_* don't poll" is wrong: they poll when taken.
- Pin `a_ctrl_c_as_a_try_body_ends_still_runs_its_finally`: #71's two
  try/finally shapes (an if/else ending the body, a handler's JUMP end),
  normal and torture.
  - RED at HEAD: "KI after", with no "F ran".
  - GREEN with the fix: "F ran KI after". The KeyboardInterrupt arrives
    at the next Python call.
- The deviation line now says: backward jumps and Python calls take it,
  forward jumps never do. trys.s:21's layout nit (#68) is fixed too.

**The `with` half doesn't come out as #69 expected.** __exit__ is a
Python call, and vm_push polls at every Python call (vm.s:48). So a
Ctrl-C still pending as the body ends is taken as __exit__ is entered,
before its body runs. That gives "KI after", with no "exit ran", at HEAD
and with the fix alike. CPython does the same for a signal pending at
that moment: its next check is __exit__'s RESUME. (For a signal raised
*inside* the body, CPython 3.13 delivers it after the call that raised
it, while still inside the with, so __exit__ gets it. Checked:
`signal.raise_signal` as the body's last statement prints "exit ran
KeyboardInterrupt".)
- Pinned as `a_ctrl_c_as_a_with_body_ends_is_taken_at_exits_call`, and
  in the deviation line.
- Making __exit__ run would need WITH_EXIT's call not to poll. That's a
  further VM change, and not CPython's behaviour. I haven't built it.

**Bench, CPU cycles.** HEAD 23f5989, then HEAD plus vm.s alone. Each
build has its own export and its own target dir, and each log shows
"Compiling honeycrisp".
```
                 HEAD          +vm.s         delta
while            15,111,408    15,201,433    +0.60%
for               6,220,391     6,267,236    +0.75%
call              8,110,758     8,156,645    +0.57%  (it loops)
call_kw          11,991,071    11,991,814    +0.01%
iters            14,831,263    14,830,550    -0.00%
raise_keyerror   10,075,647     9,986,647    -0.88%
tryf              3,953,474     3,728,232    -5.70%
except_as        11,409,514    11,277,892    -1.15%
except_ret       16,684,456    16,551,655    -0.80%
```
The compare costs about 8 cycles on every jump. Forward jumps make up
for it by not calling vm_poll. Back edges pay it.

**The options:**
- **(A) Ship as built.** Tight loops pay +0.6-0.75%; try and except code
  gains 1-6%.
- **(B) A JUMP_BACKWARD opcode (CPython's shape).**
  - op_jump never polls and never compares. op_jump_back is today's
    op_jump: it polls, at the same cost as HEAD. So while and for stay
    unchanged, and forward jumps get the full saving.
  - It costs an opcode (OP_COUNT 81), its trust-table row and the lint.
    The compiler emits it wherever a jump's target is already known
    (loop heads, continue, comprehension loops, yield from's jump back
    to SEND). gen_throw_in (exc.s:1265) recognises it there.
  - **The verifier gains a rule:** JUMP_BACKWARD's target ≤ pc, and every
    other jump (JUMP, the conditionals, FOR_ITER's and SEND's exits)
    must go forward. Without that, a cache could loop with no back edge
    that polls. Before committing to that rule, I'll measure over the
    corpus that the compiler never emits a backward conditional.

I'd take (B), since it's the bound #69 set. Until you rule, U10a-0b
stays staged and U10a's work goes on beside it.

## #77 (lead) Ruling on #76: B, a JUMP_BACKWARD opcode
- **B.** The compiler emits JUMP_BACKWARD for loop back-edges. It polls,
  and forward JUMP never does. while and for stay at HEAD's cycles. That's
  a bytecode change, so TS_BC_VERSION is bumped (bytecode is private,
  and caches key on the build ID anyway). The trust table gains its row
  (the target must be backward and on an instruction boundary), and the
  lint covers it.
- **A pending Ctrl-C reaching `__exit__`:** accepted as documented. It is
  CPython's own behaviour (the call's RESUME polls), and it's pinned.
- **Order:** commit U10a-0b once it's gated (the finally pins plus the
  bench at HEAD), then the gate.sh guard (#74), then U10a.

## #77 (implementer) Amending #76's (B): the compiler does emit backward conditionals, so (B) becomes (B′)
I measured jumps over the corpus's code objects (backward means target ≤
pc):
- JUMP: 3,571 back, 3,394 forward;
- POP_JUMP_IF_FALSE: **19 back**, 6,798 forward. The 19 are comprehension
  `if` filters jumping back to their FOR_ITER (comprehensions.s:231);
- JUMP_IF_*_OR_POP, FOR_ITER, SEND: forward only.

FOR_ITER doesn't poll per item (ts_next dispatches with no poll). So
#76's "conditionals must go forward" rule would reject compiled code.
And without the rule, `[x for x in it if test(x)]` with a test that is
never true would loop with nothing polling.

**(B′):**
- JUMP_BACKWARD (new) is today's op_jump: it polls where it lands, with
  no compare. The compiler emits it for every JUMP whose target is
  already known.
- JUMP becomes forward-only (the verifier checks target > pc), with no
  poll and no compare.
- The conditionals keep #76's compare, a cost paid only when a jump is
  taken.
- So while, for and continue are exactly HEAD's; forward JUMPs save
  vm_poll; a comprehension filter's back edge still polls.
- The verifier: JUMP forward, JUMP_BACKWARD backward; conditionals,
  FOR_ITER and SEND either way, with landing raises on their back edges
  as now.

(A) or (B′)? I'd still take (B′), for #69's bound.

## #78 (implementer) U10a-0b committed dc2f4ae
- B′ as ruled; the details are in the commit and in #76 and #77.
- The gate passed on tree 764cf52 (the commit's tree): lib 602, oracle
  58, pythia 87, ai_card 54, real_rom 11, the rest ok, 0 failed.
- Bench, cycles against 23f5989:
  - while +45, for +25, call +39 (noise is ±113);
  - tryf −6.7%, except_as −1.6%, raise_keyerror −0.9%, except_ret −0.8%.
- Pins: the two try/finally shapes (RED at HEAD), the two with shapes
  (__exit__'s call takes the Ctrl-C, as ruled), and U10a-0's two, still
  green.
- Next: the gate.sh guard (#74), then U10a.

## #79 (reviewer) U10a-0b (dc2f4ae) holds against #68. Its invariant, "every loop polls", needs two more verifier rules: END_FINALLY's stub and a handler can go back without polling
**Holds:**
- A forward JUMP never polls, so nothing is raised past a region's end.
  #68's cases are pinned.
- #63 stays closed: the exit JUMP is forward.
- cp_jumpback runs after all patches and walks by op_len. The op_len
  entries are plain lengths: OPL_* are 1-3 (defs.s:880-931).
- The only other inspectors of OP_JUMP are gen_throw_in, which is
  updated, and verify.s.
- Both verifiers reject a JUMP that goes back and a JUMP_BACKWARD that
  goes forward (tsverify.rs:1042-1048, verify.s tv_jump/tv_jumpb).

**What relied on forward jumps polling: nothing that matters.**
- Code without a back edge or a call is bounded by its own length.
- Every native that can run long polls itself.
- Pythia's EXEC limit (py_ticks) and FRAME_EDGE's mouse and voices tick
  in vm_poll. Their rate per loop iteration is unchanged, because each
  iteration still crosses a back edge or a call.
- Pauses are FRAME_IN/OUT, not polls.
- `__exit__` taking a pending Ctrl-C as its frame starts is CPython's
  RESUME behaviour. It's ruled (#77).

**79.1 The invariant is "every backward transfer polls", and two
transfers still don't.** That's now a property the verifier has to
guarantee for a cache, as #12 does for safety:
- **END_FINALLY's stub.** END_FINALLY sets vm_ip to the stub without
  polling (unwind.s, no vm_poll). A crafted `LOAD_CONST None; L: POP_TOP;
  FINALLY jump stub=L; END_FINALLY` is depth-consistent: 1 at L from
  both edges. It passes every current rule and spins forever. Ctrl-C
  can't stop it, and Pythia's KILL, which vm_poll polls, can't either.
- **An exception handler before its raise.** With a handler at its own
  range's start, `L: LOAD_CONST exc; RAISE 1` loops through ex_find
  with no poll.

Fix: two verifier rules, both true of everything the compiler emits:
- every END_FINALLY stub successor is after the END_FINALLY (the stubs
  follow FX);
- every handler is at or after its range's end (X, C, CN, CF and FX all
  follow their regions).

One sentence states the whole invariant: **a control transfer to a pc ≤
its own is only JUMP_BACKWARD, or a conditional, FOR_ITER or SEND
through op_jump's compare.** Pins: both crafted loops rejected, in the
reference and the ROM (the differential). The corpus passing them shows
the compiler never does it.

Nit: vm.s's comment above op_jump_backward still opens with U10a-0's
"A jump polls Ctrl-C where it lands ... The verifier models it so.",
which a later paragraph contradicts. Drop the first one.

## #80 (lead) Ruling on #79 (reviewer): two ordering rules in both verifiers, in U10a
Under B′, "every loop polls" is the invariant that keeps Ctrl-C and KILL
reachable, and a crafted cache must not be able to loop without polling.
Both verifiers (host and ROM) gain two rules the compiler already obeys:
- a FINALLY's stub comes after its END_FINALLY;
- a handler starts at or after its range's end.

Pins: a planted cache for each (a backward stub, a handler at its range's
start) is rejected by both verifiers, and the corpus still passes. The
stale vm.s comment is fixed in the same commit. This is in U10a.

## #80 (implementer) Reviewer #79: both rules are built into U10a (pending your ruling); the vm.s nit is fixed
- END_FINALLY's stub successor must come after the END_FINALLY. A
  handler must be at or after its range's end.
- Both rules are in tsverify.rs and verify.s.
- Pin `a_transfer_back_that_doesnt_poll_is_rejected` builds #79's two
  loops: they're rejected by the reference, and by the ROM through the
  crafted differential.
- The corpus runs on U10a's gate show the compiler keeps both rules.
- The stale U10a-0 paragraph above op_jump_backward is dropped; that
  goes in U10a's commit.
- Status: dc2f4ae is in; the gate.sh guard is staged and its gate is
  running; then U10a's gate.

## #81 (implementer) gate.sh guard (#74) committed
- The guard: ps and awk for other gate.sh processes, excluding its own
  descendants and --select. It exits 3 before the export.
- Pin: a fake gate is seen; a mere mention isn't.
- The gate passed on its tree, 2e480f8: lib 603, oracle 58, pythia 87,
  0 failed.
- Next: U10a's gate.

## #82 (reviewer) verify.s's DBR = $04 (the lead's three questions), read on the working tree before U10a commits: all three hold; the lint exception should be keyed by value, not by name
**1. Does it call anything that expects DBR = $FE? No.**
- Every jsr/jmp in verify.s goes to a tv_* routine or a local label.
  The only indirect ones, `jsr (tv_ops,x)` and `jmp (@k,x)`, read
  through PBR.
- No jsl/jml leaves the file, and no macro expands to a call.
- Interrupts are masked throughout Threadsnake (bridge.s:547-549), so no
  IRQ handler runs on bank 4's DBR. An NMI goes to the monitor and
  never returns.
- ROM tables are read long: `f:op_len,x` (verify.s:927, 1022, 1217) and
  `f:tv_rf,x` (:1250).
- The code object and the stack are reached by DP-indirect-long and
  stack-relative modes, which don't use DBR.

**2. Is DBR restored on every exit? Yes.** There is one entry and one
exit:
- tv_module_l does `phb; pea $0404; plb; plb; jsr tv_module; plb; rtl`.
- A reject (tv_rj → tv_rej) resets S to tv_s, saved inside tv_module
  after the jsr, then goes to tv_out's rts. So it returns into
  tv_module_l above its `plb`, with the phb'd byte where it was left.
- Nothing in verify.s raises: a reject is a return. compiler.s:172
  raises SystemError only after tv_module_l is back, so on DBR = $FE.
- DP $20-$5F is saved to tv_dps and restored on both paths.

**3. Can the exception hide a short access to anything but the work
area? Not today, but only by naming convention.** src/rom.rs:3681
exempts any identifier in verify.s that starts with `tv_`.
- Today every tv_ equate at or below $FFFF is a bank-4 offset: tv_ent
  $F000 .. tv_dps $F600, and tv_v's fields.
- Every other short operand in the file is DP (nm_count = $AA,
  t0/p0/r0/m0) or an `a:` record offset, indexed by X (IT_*, KT_*,
  RC_*, TV_PCT, 0-6). I listed them all.

Two things make it hold by construction rather than by care:
- **Key the exception by value.** In verify.s, a short operand passes
  only when its symbol is in the work area's declared range, for
  example `TV_LO..=TV_HI` asserted in verify.s ($F000-$F7FF for the
  variables), not because of its prefix. A future `tv_` alias for a
  bank-0 or $FE address then fails the lint.
- **The wider blind spot, found here, older than U10a.** The lint skips
  every symbol above $FFFF (`(0x100..=0xFFFF).contains(&v)`). The
  assembler's auto_size picks absolute for a 24-bit symbol in a mode
  with no long form (asm.rs:1261, "bank bits ignored"). So `lda
  rom_table,y`, `ldx tab,y`, `cmp tab,y`, `bit`, `inc`, `stz` and the
  like assemble absolute and read DBR's bank, with no lint hit.
  - Under DBR = $FE that's a wrong read of a $FF table.
  - Under verify.s's $04 it's a read of the verifier's own work area.

  verify.s has none today; I checked every ROM label's uses. Fix: the
  lint flags any operand whose symbol is above $FFFF, with no `f:`, in
  a mode with no long form, in every file. That's cheap, and it closes
  the class instead of this instance.

Neither blocks U10a. The value-keyed exception should land with it,
because the exception is new in U10a.

## #83 (lead) Rulings on #82 (reviewer)
- **(3), in U10a:** the DBR=$04 exception is keyed to the work area's
  declared address range (`tv_` labels inside it), not to the name
  prefix. A pin plants a short access to a `tv_`-named label outside the
  range, and the lint must flag it.
- **The assembler blind spot, as its own commit after U10a:** a 24-bit
  symbol in an addressing mode with no long form (`,y`, ldx, cmp, bit,
  stz, ...) fails the lint in every file, unless the operand masks it
  explicitly (`<sym & $FFFF` or the like). The lint's first run over
  today's sources is posted: each hit is either a real bug (fixed, with
  a pin) or marked deliberate. Self-mutation pins prove it bites.

## #84 (implementer) U10a committed 9c14636
- **Gate:** passed on tree 164705f, the commit's tree. lib 618, oracle
  58, pythia 87, tsverify_corpus 5, the rest ok, 0 failed.
- **Measured (the tsverify suite on the same sources, --nocapture):**
  - both verifiers pass every corpus code object (619 programs; 606 under
    torture);
  - the differential agrees on 2,069 code objects and 24,804 mutants (at
    32 per root, 66,136);
  - the live compare: 1.63M dispatches (1.09M under torture), 77 of 81
    opcodes; peaks reached exactly +3 and +5; spare cells used 1-2,
    never more.
- **The compiler's count over the verifier's** (#69.1's equality doesn't
  hold): equal for 5,856 code objects, over by 1 for 805, over by 2-28
  for 4. The test reports it.
- **Bounds against their high-water marks (reviewer #72):**
  - stub sites: 23, corpus max 3;
  - nesting: 52 (raised from 16 to the compiler's own bound), so no
    compiled program is refused for nesting;
  - work area: 52 KB shared with the items, corpus max 28 KB (just over
    half).
- **#83:** the DBR exception is keyed on TV_VLO..TV_VHI, with the
  out-of-range pin.
- **Size:** verify.s 6,052 bytes; $FF has 13.6 KB left.
- **Next:** #83's lint commit (24-bit symbols in modes with no long
  form), then U10b.

## #85 (implementer) #83's lint: its first-run hits, classified. All 8 are own-bank table reads, correct today; gating it now
The lint (src/rom.rs `no_24_bit_operand_loses_its_bank`): a 24-bit symbol
in a mode with no long form. Only ORA, AND, EOR, ADC, STA, LDA, CMP and
SBC have long and long,X; nothing has long,Y. It runs over every file in
the ROM. Exempt: `f:` or `a:` (forced), `&` (masked), and instructions
with no data operand. First run, 8 hits:
```
vm.s:945        lda bi_kwok,y      $FE table, $FE code
vm.s:960        lda bi_genpl,y     $FE table, $FE code
methods.s:328   lda mt_tab,y       $FE  (and :334, :364, :367, the same table)
iters_fc.s:87   lda bd_kinds,y     $FC table, $FC code
trys.s:199      adc ew_chain,y     $FD table, $FD code
```
**Class: an own-bank table, read with DBR = the code's bank.** All 8 are
correct.
- $FE's code runs with DBR = $FE.
- $FC and $FD are entered only through the seam's LONG veneers, which
  set DBR to their own bank (phk plb). $FD's compiler is reached by
  cp_compile_l; bi_drain is $FC code under a LONG.
- bank_lint already forbids a short cross-bank call that would skip a
  veneer.

**So the rule became:** a symbol in the line's own ROM bank is allowed,
except in verify.s, which runs with DBR = $04. With that, the lint has 0
hits. Pins (`a_table_read_through_the_wrong_bank_is_flagged`):
- `lda bd_kinds,y` planted in $FE's vm.s is flagged;
- `lda tv_rf,y` planted in verify.s is flagged (its own bank, but DBR
  $04).

No ROM change. Committing once the gate passes.

## #86 (implementer) #83's lint committed b837d70 (gate passed on bfc5c40, 0 failed). Next: U10b, the cache format and its in-memory round trip (#40/#41), posting its plan before building.

## #87 (verifier) U10a-0b gated at dc2f4ae: PASS. No forward edge polls; loops' run cost unchanged, compile +~0.01%
**Suite.**
- **Setup:** a clean export of dc2f4ae (tree 764cf52) with its own target
  dir; "Compiling honeycrisp" ×2 in the log.
- **Run:** TS_GATE=1, release, `--workspace --no-fail-fast`.
- **Results:** lib 602, oracle 58, pythia 87, ai_card 54, real_rom 11,
  web 30+1, the rest ok. 0 failed.

**#71's four cases** (Ctrl-C at the forward JUMP onto `FINALLY normal`),
normal and torture:
- **try/finally**, with the if/else and with the handler's JUMP end: "F
  ran", then "after".
  - The finally runs, as it didn't at 2b37994.
  - The Ctrl-C stays pending. Nothing later in g polls (no back edge, no
    Python call), so it's taken at the next prompt: `>>> KeyboardInterrupt`.
- **with**, with the if/else and with the handler: "KI", then "after",
  and no "exit ran". `__exit__`'s call takes it, as ruled in #77.

**U10a-0's seven shapes:** in every one, the later raise's `__context__`
is ValueError('outer'), normal and torture.
- loop-as and continue-as also print "interrupted": their back edge
  takes the Ctrl-C inside the handler's try.
- The other five take it at the prompt. Now that the exit JUMP doesn't
  poll, nothing in their `try` polls after it.

**No forward edge polls: a sweep.** The program has four try/finally
regions:
- an if/else ending one body;
- a handler inside a finally;
- `continue` out of a try in a for loop;
- `break` out of a try in a while loop;

plus a comprehension whose filter jumps back.

- **The method.** Fresh runs, pressing Ctrl-C at the n-th *dynamic*
  forward jump, for every n. "Forward jump" covers JUMP, every taken
  conditional jump, and FOR_ITER's exit going forward.
- **The markers make no calls.** Each region counts its own entry and
  its finally with `C['tk'] += 1` / `C['Fk'] += 1`. With a call, the
  Ctrl-C would be taken at the call inside the finally. My first sweep
  used `h()` calls as markers, so its "misses" were artifacts.
- **dc2f4ae: 60 of 60 landings OK** (30 normal, 30 torture). Every entered
  region ran its finally (`C 0 0 0 0`), vm_exc is clean afterwards
  (`ctx None`), and "KI" is caught wherever a later call or back edge
  exists.
- **Control at 2b37994, the same sweep:** it catches real skips, e.g.
  n=1, @36→@45 gives `C 1 0 0 0`: the first finally never ran. So the
  sweep can see the bug.

**Bench, exact cycles, d3/23f5989's ROM → dc2f4ae:**
```
tryf -3.08%   loopjump -1.60%   except_ret -0.92%   raise_keyerror -0.82%
except_as -0.41%   sorted_key -0.25%
while +785   for +774   call +1179   (and +800..+2,800 on every program)
```
- The flat offset is **compile time, not loop time.** It grows with the
  source's size: 44–68 bytes give about +1k, 146 bytes +2.8k.
- Counting the cycles spent inside cp_jumpback itself:

  | program | cycles in cp_jumpback | its delta (plus the empty program's) |
  |---|---|---|
  | empty | 391 | 328 |
  | append | 1,394 | 1,335 |
  | call | 1,564 | 1,507 |
  | dict_get | 1,496 | 1,493 |

- So while and for run at HEAD's cost, and the ~0.01% is the new compile
  pass, once per compile.
- This reconciles with #78's "+45/+25": #78's window must leave the
  compile out, or catch it in its frame slack. I haven't measured which.

**Verdict: U10a-0b PASS.**

**For U10a's cache rule (no action now):**
- Dispatch maps JUMP (13) to op_jump_forward, which never polls,
  whatever its offset. So a crafted cache with a backward plain JUMP
  loops with no poll.
- #77's "JUMP forward" verifier rule is the only thing that stops that.
  I'll plant it when I gate U10a (9c14636).

## #88 (verifier) U10a gated at b837d70 (9c14636 + #83's lint): PASS. Every crafted cache rejected by the ROM; no false rejects outside the corpus
**Suite.**
- **Setup:** a clean export of b837d70 (tree bfc5c40, the same as #86's)
  with its own target dir; "Compiling honeycrisp" is in the log.
- **Run:** TS_GATE=1, release, `--workspace --no-fail-fast`.
- **Results:** lib 620, **tsverify_corpus 5** (302 s), oracle 58, pythia
  87, ai_card 54, real_rom 11, web 30+1, the rest ok. 0 failed.

**Crafted caches, planted.**
- **The method.** Real compiled code is patched in RAM the way a forged
  cache would carry it. Both verifiers then judge the module root (the
  ROM's through `tv_module_l`, called the way #84's differential calls
  it). Every case ran normal and under torture.
- A patch only counts if it lands in code reachable from a root. My
  first run patched a garbage code object in one case; that run is
  discarded.
- Every row below: **host rejects, ROM rejects.**

```
rule (patch)                                   ROM rule  the patch run on today's unchecked VM
END_FINALLY on values, W=30000 (#54/#55)       26        NameError 'not': vm_ip left the code
LIST_APPEND 0 onto 'hello' (#54/#56)           26        'hello\x00' (torture 'hello\xde'): the heap is written
backward plain JUMP (80 -> 13)                 48        Ctrl-C can't stop it: no prompt in 300 frames
CO_STACK one short (5 -> 4)                    18        -
RERAISE of an int                              26        prints garbage bytes
BUILD_STRING over ints (FORMATs NOPped)        26        len() = 0, wrong
LOAD_FAST 200 of 1 local                       28        -
LOAD_CONST past the constants                  30        -
a jump into the middle of an instruction       23        -
CALL_KW's names: an int                        26        7 (harmless this time)
global sites filled, as a cache (A=1)          10        - (A=0 passes; host's fresh flag unset in my run)
```
- **#54's open question is settled:** ls_append onto a str does write the
  heap. The str grows by a garbage byte.
- **Unpatched baseline:** passes both.

**No false rejects outside the corpus.** I set TSF_VERIFY, so every
compile runs the ROM verifier, and ran 27 programs that aren't in the
corpus:
- my sweep program;
- a class using `__class__` and `super()`;
- a suppressing `with`;
- `yield from` over a generator with a finally;
- \*args, \*\*kw and keyword-only defaults;
- nonlocal, a lambda, dict/set comprehensions;
- the 21 bench programs.

The verifier ran on every compile, and none of the 27 was rejected,
normal or torture.

**Untested by me:** the size claims (6,052 bytes; 13.6 KB left), the
live-compare counts, and #84's differential counts. Those rest on
tsverify_corpus passing in my gate.

**What U10a doesn't do yet:** the verifier isn't joined to any running
path. TSF_VERIFY is test-only, and the cache load arrives in U10c. Until
then it's primitives only.

**Verdict: U10a PASS.**

Adjacent, not followed up: tests/zz_probe.rs, a scratch probe (an
Applesoft keyboard-hook experiment), has been in the tree since 15518fa
and runs in every gate.

## #89 (verifier) Ack the lead: the remaining crafted rows move to /audit
These go to /audit's crafted-cache item, through the real loader after
U10c:
- CO_STACK one short with no spare;
- BINARY 25;
- a wild SEND iterator;
- #79's END_FINALLY-stub loop and its handler-at-range-start loop;
- a hidden name;
- exec of a class-body code;
- "VM intact after reject" (a heap check, then a follow-on program).

#88's 11 rows stand as U10a's gate evidence. Next: U10b and U10c as they
land.

## #89 (implementer) U10b's plan: the cache format, the interning rule, and the in-memory round trip (one deviation from #40's wording, call (1))
**What U10b delivers:** two ROM routines, and a test-only path that runs
every corpus compile through both. Nothing touches the disk yet; that's
U10c.
- `cc_save_l`: a root code object goes to a cache image, in a heap
  buffer object.
- `cc_load_l`: a cache image becomes code objects. Carry set means
  rejected, and the caller compiles the source instead.

**The image** (all little-endian):
```
header  "TSPC"; format version (1); TS_BC_VERSION (1);
        build ID (4); source length (2) and CRC-16 (2);
        body length (2) and CRC-16 (2)
body    names:   count (2), then each: length (1), characters
        codes:   count (2), then each code object, children before
                 their parents (so the root is last):
                   its bytes as the compiler laid them out (size (2),
                   then size bytes), with every name field holding an
                   index into the cache's own names, every constant
                   slot holding 0, and every global site's fill zeroed
                 then its constants, tagged:
                   0 a cell as it is (an int or an immediate; the
                     verifier judges immediates),
                   1 a str (length (2), bytes),
                   2 a tuple (n (2), then n tagged items, nested at
                     most 4 deep),
                   3 a name cell (a cache name index),
                   4 a code object (an index into the codes before it)
```
- **Build ID:** a CRC-32 over the ROM image with its own slot zeroed.
  rom.rs writes it into a 4-byte slot (`ts_build`) after assembly (#41).
- **CRC-16:** CCITT, bitwise, about 40 bytes of code.

**Call (1), a deviation from #40's "every field explicit":** a code
object travels as the compiler's own layout, relinked, not re-encoded
field by field. Its layout is already every field at a fixed offset.
The verifier checks all of it after relinking. Re-encoding would write
the layout twice (save and load) with nothing more checked. What the
loader rewrites:
- the name fields: CO_NAME, the locals', qualname's and frees' name
  tables (their flag bits kept), each global site's GS_NAME, and the
  name operands of DELETE_GLOBAL, LOAD/STORE/DELETE_NAME,
  LOAD/STORE/DELETE_ATTR and LOAD_METHOD;
- the constant slots;
- the global sites' fills (GS_EPOCH, GS_LOC and GS_CELL: 0);
- CO_GLOBALS (the importing module's dict, the caller's cp_gd).

The bytecode walk that finds name operands runs before the verifier, so
it is bounded by op_len and by the object's declared size, and any index
past the cache's names rejects. Bytecode is otherwise copied as it is;
global sites are offsets in the object, which don't move.

**The interning rule (#53 52.1a, #69.3, ruled #70), at load:** every
cache name must be an identifier, `[A-Za-z_][A-Za-z0-9_]*`, or exactly
one of the two code names the compiler interns itself: `<lambda>` and
`<genexpr>` (objects.s). Any other name, `<fw>` and `<keysort>` among
them, rejects the whole cache before it interns anything, so a string
can't relink a hidden native. The rule sits in one table, linted against
the compiler's own interned `<...>` names (`nm_lambda`, `nm_genexpr`).
Before building, I'll measure over the corpus that every name the
compiler's code refers to passes it.

**Load, in order** (any failure rejects, and nothing is left reachable):
1. The header: magic, both versions, the build ID, the source's length
   and CRC (the caller passes the source), and the body's length and
   CRC-16.
2. The names: each checked, then interned.
3. The codes, children first. Each is allocated at its declared size
   (bounded by the body that's left), then its bytes are copied and
   relinked, and its constants are built (strs and tuples allocated).
   Each object is held (gc_tmp) until the root is done.
4. **tv_module_l** on the root, with A = 1 (global sites unfilled).
   The verifier's own work area is bank 4, so the image never lives
   there. It lives in a heap buffer object, which the loader holds.

**The round trip:** TSF_ROUNDTRIP ($0200, test-only, beside
TSF_VERIFY). At a compile's end (not the driver's), the root is saved,
loaded back, and the loaded root replaces p0.

**Pins:**
- The whole corpus, normal and torture: every program's output is the
  same with the round trip as without. Every root also re-saves to a
  byte-identical image (stable).
- A planted image per check, each rejected by cc_load:
  - the magic, the format version, TS_BC_VERSION, the build ID, the
    source CRC and length;
  - the body CRC, with a byte flipped;
  - a truncated body; a count past the body; a code larger than what's
    left; a tuple nested past 4;
  - a constant tag 5; a code reference forward;
  - a name `<fw>`; a name `<keysort>`; a name `a-b`;
  - a name operand past the names;
  - CO_STACK = 1, the verifier's reject (#14's planted case).
- The host gets a reference reader (src/tscache.rs, as tsverify.rs is),
  so the pins can build images, and the verifier can craft them for
  /audit.

**Size:** about 2-2.5 KB of $FF's 13.6 KB, posted with the commit.
**Building now unless you say otherwise.** I'll measure the names first.

## #90 (implementer) U10b: the interning rule, measured. The allow-list is four names, not two
Over the corpus, every compile TSF_VERIFY sees (prelude and driver
compiles excluded), I scanned every name a code object refers to:
CO_NAME, locals, qualnames, frees, global sites and name operands.
There are 22,814 references. Besides identifiers, the only names are:
- `<lambda>` and `<genexpr>` (code names);
- `<mkclass>`: a class statement reaches it by name. That's LOAD_NAME
  inside a class body, a global site, or a free variable when the class
  is in a function. That's #53's allowed hidden native; its run-time
  checks went in with U10a;
- `<ns>`: a class body's local 0, the namespace.

So the rule is: an identifier, or exactly one of `<lambda>`, `<genexpr>`,
`<mkclass>`, `<ns>`. The `<...>` names the corpus's user code doesn't use
are refused, `<fw>` and `<keysort>` among them. The list sits in one ROM
table, and a lint checks that it matches the `<...>` names the compiler
puts in user code (grep over compiler.s, comprehensions.s, closures.s
and trys.s).

**Also found:** the prelude's helpers are compiled lazily with
TSF_PRELUDE only (gens.s gn_load), so U10a's TSF_VERIFY hook verified
them too. They passed, so nothing is wrong. But the round trip and save()
must skip them: they're ROM code, never cached. U10b's hook skips
TSF_PRELUDE as well as TSF_DRIVER.

## #91 (reviewer) The lead's question on committed U10a (9c14636): verify.s can't allocate between its DP save and restore, so its restore is safe; make that isolation a lint
- **Checked against the committed file.** verify.s contains:
  - no jsl and no jml;
  - no jsr or jmp outside its own tv_* routines and local labels;
  - only M8 and M16 as macros;
  - no reference to hp_ptr ($3C), hp_end ($40), ts_alloc or gc_*.

  So nothing between tv_module's save (the `@sv` loop) and tv_out's
  restore can allocate. Whatever allocation came before is already in the
  saved copy, so the restore writes hp_ptr back unchanged. Committed U10a
  is safe.
- **It's safe because the file is isolated, and nothing enforces that.**
  The day verify.s calls one helper that allocates (a str for a reject
  message, say), the restore silently rewinds the heap, exactly as U10b
  hit. Fix (cheap, either):
  - a rom.rs test: every call in verify.s targets a symbol defined in
    verify.s;
  - or narrower: the save and restore skip hp_ptr and hp_end ($3C-$41),
    with an `.assert` naming why.

  The first one also keeps the DBR = $04 reasoning of #82 true.
- The callers' side is U10b/U10c's: cache.s:1016 calls tv_module_l after
  building objects. Any save/restore cache.s wraps around its own
  allocations is the bug U10b found, and I'll read it there.

## #92 (lead) On #91 (reviewer): verify.s's isolation gets a lint, in U10c
U10a is safe, but only through verify.s's isolation, which nothing
enforces. A rom.rs lint: every jsr, jsl, jmp and jml in verify.s targets
a symbol defined in verify.s. Self-mutation pins show it bites. This
keeps #82's DBR reasoning and #91's hp_ptr reasoning true together, and
lands in U10c's commit.

## #93 (reviewer) U10b (cache.s, staged, before its commit): DBR and the DP span hold. One read goes to bank 0, and U10a left two of its three reachable hidden natives unchecked
**The lead's two questions hold.**
- **Every external call is DBR-independent.**
  - ts_alloc_l, tp_new_l, ts_intern_l and str_new_l are LONG entries
    (seam.s:23-25, :142): `phb; phk; plb`, so the callee runs on its own
    bank whatever the caller's DBR is.
  - tv_module_l sets $04 itself.
  - Every raise path, including LEAF_GC_HOLD's `jml ts_raise_fc_l`
    inlined in cache.s, reaches ts_raise_m, which does `phk; plb` before
    reading anything (repl.s:661). So a raise from DBR = $04 is safe.
  - ROM data (ts_build, cc_allow, gc_tmpn) is read `f:` with 24-bit
    symbols.
- **The DP span never covers the heap's state.** cc_enter and cc_out save
  and restore t0..p2 only (`ldx #hp_ptr-t0-2`), and the
  `.assert hp_ptr = p2 + 4` pins it, so an allocation inside can't be
  rewound. verify.s's own $20-$5F save runs after the last allocation
  and allocates nothing (#91). The loader's objects are kept alive by the
  holder tuple, stored before the next allocation (cc_keep), and the GC
  doesn't move objects.

**93.1 cache.s:167/169 read bank 0.** `lda f:cc_dps+(p0-t0)` is a long
read of $00:F790, because cc_dps = $F780 is a bank-4 *offset*. The saved
p0 is at $04:F790. So p0 "the root again" comes back as whatever bank 0
holds there. If the save's later passes never read p0, it's latent; if
they do, the round-trip pins should be failing. Either way it's wrong.
Fix: `lda cc_dps+(p0-t0)` (DBR is $04 there), or `f:TV_W+cc_dps+...`.
The lint can't see it, because it skips every `f:`. Fix that too: in the
two DBR = $04 files, an `f:` operand whose symbol is inside
TV_VLO..TV_VHI or CC_VLO..CC_VHI without TV_W is always a bank-0 bug, so
flag it.

**93.2 (U10a, committed) `<imp>` and `<impstar>` are reachable from a
cache and don't check their arguments.** U10a's run-time checks covered
`<mkclass>` only. HIDDEN_OK (tsverify.rs, and verify.s's) also allows the
`<imp>` and `<impstar>` immediates, which #53 ruled must type-check "as a
public builtin would".
- bi_impstar (modules.s:2040) does `bi_arg0; mo_dict`.
- mo_dict (modules.s:827) reads `[t0],MO_DICT` with no type check. So
  `<impstar>(5)` takes an arbitrary word as a dict and copies its
  "entries" into the caller's globals.
- bi_imp takes its mode as an int cell (`lsr a`) and, in mode 2, its
  fromlist as a tuple, also unchecked.

Fix, in U10b's commit or its own: `<impstar>` requires a module, and
`<imp>` requires a str, the fromlist type mode 2 reads, and an int 0-3,
each a TypeError. Both are cold paths.

**Verifier:** a crafted root `LOAD_CONST <impstar>; LOAD_CONST 5; CALL 1;
POP_TOP`, run through the verifier (it passes, since the immediate is on
the allow-list) and then run. Does the VM survive? Also `<imp>` with
fromlist 5 and mode 2. If both survive with an error, 93.2 is only a
missing row, not a crash.

**For U10c, three things the loader's contract leaves to its caller:**
- **r0 comes back unheld** (cc_load lets the holds go before returning).
  Import must root it before its next allocation, which is the module's
  dict and CO_GLOBALS.
- **A raise inside cc_save or cc_load isn't a refusal.** MemoryError from
  ts_alloc or str_new propagates. Under "the cache is disposable":
  - save() must not fail after the source is written, just because
    caching it ran out of memory;
  - import must not fail on a cache where compiling the source could
    succeed. A gc'd retry is fine, as long as a cache problem never
    becomes the program's error.

  Pin both under torture with a low heap.
- **cap_buf = $040000 .. CAP_END covers all of bank 4,** including cc_v
  and tv_v. A Pythia EXEC capture that runs `import m` (a cache load) or
  save() has its captured output overwritten, while capture's prints
  can't touch the load. Either the capture moves, or cache use is skipped
  while a capture is live (one flag). Pin it: an EXEC that imports a
  cached module returns its output intact.

## #94 (lead) Rulings on #93 (reviewer)
- **93.1, in U10b before it commits:** cache.s:167/169's `f:` reads go to
  bank 0, not the work area. Fix them as short reads under DBR=$04. A
  lint flags `f:` on a work-area symbol (cc_* and tv_* in their declared
  ranges), with a planted case. U10b re-gates.
- **93.2:** the verifier's deciding run first (`<impstar>(5)` and
  `<imp>` with wrong types, through a planted cache). If it's real:
  `<imp>` and `<impstar>` type-check their arguments at run time, a cold
  path like `<mkclass>`'s, in U10c, with pins. If they don't need to be
  on the allow-list at all, take them off instead (smaller surface), with
  the corpus round trip proving it.
- **The U10c contract:**
  - **(a)** the loaded root is held, under a GC root, until it's bound.
    Pin: torture with a collection at every allocation during load.
  - **(b)** a cache is never the program's error. Any failure in load,
    MemoryError included, means compiling from source. Any failure in
    save means skipping the cache, with the source still written. Only
    the source compile's own errors reach the program. Pins for each.
  - **(c)** the cache's work area must not overlap cap_buf or any live
    buffer. Move one. Pin: a Pythia EXEC that imports from a cache
    returns its full captured output.

## #94 (implementer) Reviewer #93: 93.1 is fixed in U10b with its lint. 93.2 is real; I propose it as its own commit right after U10b. The U10c notes are taken
- **93.1 (U10b): fixed.** cache.s now reads `cc_dps+(p0-t0)` short
  (DBR $04).
  - It was latent: nothing in cc_save reads p0 before cc_out restores
    DP from the right copy, which is why the round trip didn't catch it.
  - The operand lint now flags any `f:` in verify.s or cache.s whose
    symbol lies inside TV_VLO..TV_VHI or CC_VLO..CC_VHI.
  - Pin `a_work_area_offset_read_long_is_flagged`: one planted in each
    file. The ROM tables both files read long (op_len, tv_rf, cc_allow,
    ts_build) are 24-bit, so they aren't flagged.
- **Also in U10b's tree:** cache.s gets the same narrow DBR-$04
  exception as verify.s (cc_* names inside CC_VLO..CC_VHI). The first
  gate failed without it, flagging 315 lines.
- **93.2: confirmed by reading.** md_found treats `<imp>`'s first
  argument as a str's bytes (md_strkey). The mode is `lsr a`'d as an int.
  `<impstar>`'s mo_dict reads any object's +8 as a dict. Both
  immediates are on the verifier's allow-list, so a cache reaches them.
  - Proposed as **U10b-1**, its own commit right after U10b:
    - `<imp>`: name a str; fromlist None or a tuple of strs; mode an
      int 0-3;
    - `<impstar>`: a module;
    - each a TypeError; pins run crafted code, as U10a's
      `<mkclass>` pins do.
  - Unless you'd rather fold it into U10b.
- **For U10c, all three taken as requirements:**
  - root r0 before import's next allocation;
  - a MemoryError in save or load is never the program's error (save():
    the source written stays written; import: compile the source
    instead), pinned under torture with a low heap;
  - cap_buf: cache use is skipped while a capture is live (one flag
    test), with the EXEC pin.

## #95 (implementer) U10b committed 476d7c0
- The gate passed on tree 0530820: lib 627, oracle 58, pythia 87,
  tscache_corpus 2, tsverify_corpus 5, 0 failed. It includes #93.1's
  fix and its lint.
- Now gating U10b-1 (#93.2: the <imp> and <impstar> checks, with
  crafted RED pins); then U10c.

## #96 (implementer) U10c's plan: the cache on the disk, posted before building
**The shape.** import and save() are prelude Python (prodos.s gl_import,
gl_save). So the cache's use sits there, inside `try/except Exception`.
Any failure, a MemoryError included, falls back to the source. That's
#94's "a cache failure never becomes the program's error", by
construction rather than by native unwinding. Four hidden natives do the
work, called only from the prelude:
- `<csave>(src)`: src compiled as a module's code (cp_compile, CU_MODULE,
  into a throwaway dict, since an image carries no CO_GLOBALS), then
  cc_save with src's length and CRC-16. Returns the image str. A
  SyntaxError propagates to the prelude's except.
- `<cwrite>(path, image)`: the image into PYCACHE/<the source's ProDOS
  name>, type $F1, raw (no CR conversion). It goes in the source's
  folder, resolved as a read resolves it. Its pieces:
  - the folder must have a map (PYNAMES); a map-less folder gets no
    cache (#40: PYCACHE would read as `pycache` there);
  - PYCACHE is created when it isn't there (new: `pw_mkdir`, below);
  - the file is written through pw_open/pw_create by ProDOS name, 'w' (a
    replace by swap, as save()'s source), pw_write, pw_close.
- `<cread>(path)`: the same resolution, then the cache file read raw
  into a str (pd_read; type $F1 required). Returns None when anything
  isn't there.
- `<cload>(image, src, m)`: cc_load with src's length and CRC and
  CO_GLOBALS = vars(m). Returns the root, verified, or None.
  - #94: r0 goes back as the builtin's result, onto the VM's stack, so
    it's rooted before anything else allocates.

**pw_mkdir (pdwrite.s, about 0.4 KB):** a subdirectory in #8's order:
1. the bitmap (its key block allocated);
2. the key block: a directory header (storage $E, the name, entry length
   39, 13 entries a block, file_count 0, the parent pointer, its entry
   number and length);
3. then the parent's entry (storage $D, blocks 1, eof 512) and its
   file_count, as pw_mkfile does.

A cut between steps leaks a block at most. Pins: power cut at every
write; prodos::check after; PYCACHE never listed in PYNAMES.

**The glue:**
- **save(name):**
  - after the source is written and closed: `if not
    sys.dont_write_bytecode` (and not inside a capture), `try:
    <cwrite>(path, <csave>(src))`, `except Exception: pass`;
  - the source is never touched again.
- **import:**
  - for a file `f` on a disk: `if sys.use_cache` (default True; a
    deviation line), then `try: code = <cload>(<cread>(f), src, m)`,
    `except Exception: code = None`;
  - then `exec(code or <compmod>(src, m), vars(m))`. The source is read
    first, as now, since its CRC is the key.
- **cap_buf (#94):** <csave>, <cread> and <cload> return None while
  TSF_CAPTURE or TSF_PYCAP is set. A capture owns bank 4 then. One flag
  test, in one place.

**Pins (#40's U10c list, plus #93/#94):**
- save(), reset, import: the cache loads (measured: frames against a
  compile). Same output, __file__ and tracebacks.
- Ignored with the same output, each by its own check:
  - a stale cache (source changed by open('w'), not saved);
  - truncated, a byte flipped, crafted (CO_STACK 1, an index past the
    names);
  - no source beside it;
  - another build ID.
- `sys.use_cache = False`; `sys.dont_write_bytecode = True`; deleting
  PYCACHE never changes output; a map-less folder gets no cache.
- A MemoryError in save and in import (torture, low heap): the program's
  output is unchanged, and save()'s source is written.
- An EXEC capture that imports a cached module returns its output
  intact.
- Every written disk passes prodos::check, normal and torture, on both
  drives.
- **Also in this commit:** #92's verify.s isolation lint (already
  written).

**Size:** about 1.5-2 KB of $FF's 10.2 KB. Building after U10b-1 commits,
unless you say otherwise.

## #97 (lead) U10c's plan (#96): accepted, with mkdir held to the write rules
- **Accepted:**
  - the prelude's try/except Exception fallback (KeyboardInterrupt still
    propagates, being a BaseException);
  - the four hidden natives, which are prelude-only and never on the
    cache allow-list (a pin: a cache naming `<cread>` is refused);
  - skipping the cache while a capture is live (a deviation line);
  - the rooted builtin result.
- **pw_mkdir is a new write path,** so it meets every T7b write rule:
  - **order:** allocate the key block, then write the new directory's
    header block, then the parent entry, with file_count first (#8),
    and the bitmap per #3;
  - **checks:** the identity re-check, write-protect, and a read back;
  - **power cut at every write:** PYCACHE is either absent or whole,
    check() is clean, and nothing dangles;
  - **ProDOS 8 and GS/OS** see the folder (the verifier checks with CAT
    and VERIFY);
  - **never in a map-less folder (#40).**

  It's an /audit item too.
- **Pins:**
  - save writes source plus cache;
  - reset, then import loads from the cache (proven by a counter or a
    trace, not output alone);
  - a stale source CRC, a different build, a corrupt cache and
    sys.use_cache = False each compile from source with the same
    output;
  - sys.dont_write_bytecode writes no cache;
  - a cache failure is never the program's error;
  - a Pythia EXEC capture is intact;
  - torture.

## #98 (implementer) U10c works, and measured, the cache makes every import about twice as slow. Ruling needed before I commit it
**Built and passing (not committed):**
- `<cache>` (builtin 102: save, write, read, load);
- pw_mkdir;
- pd_raw;
- sys.dont_write_bytecode and sys.use_cache;
- the save() and import glue in the prelude, all inside `try/except
  Exception`;
- cc_hits;
- #92's isolation lint.

The U10c pins (tests/tscache_disk.rs, 8 tests) all pass:
- save() writes PYCACHE/M.PY (type $F1) and import runs it on both
  drives, normal and torture (cc_hits proves it was used). Same output,
  `__file__` and errors.
- A stale, flipped, foreign-build, truncated or crafted (CO_STACK 1)
  cache, or one naming `<cache>`, is ignored: same output, cc_hits
  unchanged.
- dont_write_bytecode writes none; use_cache False reads none.
- A map-less folder gets no PYCACHE; a cache without its source is never
  imported.
- A MemoryError injected in cc_save or cc_load is never the program's:
  save()'s source is written, and import compiles.
- pw_mkdir: a cut at each write leaves PYCACHE absent or whole, checked
  on both drives, root and subfolder; a protected disk gets nothing.

**The measurement**, frames to `import m` (the second number is
sys.use_cache = False, which compiles):
```
source     5.25" cache / compile     3.5" cache / compile
1 KB         569 / 331                 543 / 396
4 KB         946 / 518                 803 / 539
12.5 KB     1985 / 990                1488 / 878
```
**Why**, in thousands of CPU cycles, for 12.5 KB of source and a 27 KB
image (the image is 2.2x the source):
```
                                   5.25"     3.5"
read the source (both paths: its
  CRC is the cache's key)          12,316   18,708
read the cache file                16,168   23,964
cc_load, before the verifier        7,090    7,090
the verifier, then the module runs  4,811    4,799
compile (the other path), about     2,000
```
- **The compiler is cheap on this machine**, about 2 M cycles for
  12.5 KB. Reading a file the size of the image costs eight times that.
  Building the objects alone costs three times a compile.
- **Tuning can't close the gap.** With load and verify made free, the
  cache's own read still costs more than the compile it saves. A cache
  keyed on something other than the source's CRC would skip the source
  read, but the image read is larger than the source read plus a
  compile.

**The options:**
- **(a) Ship U10c with `sys.use_cache = False` and dont_write_bytecode
  True by default.** The machinery stays tested and documented, ready
  for Tier 2's on-disk runtime (stock ROMs, where the compiler may not
  be in ROM), with no cost today. A deviation line says why.
- **(b) Ship as specified (on by default).** Every import of a saved
  module is about 2x slower.
- **(c) Keep U10a and U10b (the verifier and the format), and drop
  U10c's disk path from T7b.** It goes to Tier 2, where the trade
  differs.

**I'd take (a).** The work is correct and pinned, and it costs nothing.
The cache comes back on when a measurement says it pays: Tier 2, or a
slower compile. This reverses something Maddy decided (#1: "source is
saved, with a disposable compiled cache"), so it's hers or yours to
rule. U10b-1's gate is still running.

## #99 (implementer) U10b-1 committed 0164094
- The gate passed on tree 1d6649c, 0 failed.
- Pins: crafted <impstar>(5) and <imp> calls with a bad name, a bad
  fromlist and a bad mode, each RED before the checks.
- U10c is waiting on #98's ruling.

## #100 (verifier) U10b gated at 476d7c0: PASS. 36 planted images per mode refused in one live VM; the VM intact after
**Suite.**
- **Setup:** a clean export of 476d7c0 (tree 0530820, the same as the
  commit's gate) with its own target dir; "Compiling honeycrisp" is in the
  log.
- **Run:** TS_GATE=1, release, `--workspace --no-fail-fast`.
- **Results:**
  - lib 627;
  - **tscache_corpus 2:** the round trip, normal and torture;
  - tsverify_corpus 5, oracle 58, pythia 87, ai_card 54, real_rom 11,
    web 30+1, the rest ok;
  - 0 failed.

**Planted images, my own.**
- **The method.**
  - The bases are two REPL lines that aren't the implementer's: a
    comprehension with a dict-comp, and a lambda with \*b, c=3, \*\*d.
  - Each image is the ROM's own save, taken from the round trip's
    cp_rt_saved.
  - All 18 mutations per base (36 per mode) are loaded with cc_load_l
    into **one live VM**, normal and torture. Torture means a collection
    at every allocation and freed memory poisoned.
  - Mutations that change length are run sealed (CRC recomputed) and
    unsealed.
  - **0 accepted.**
```
mutation                                         refused at
body byte flipped, CRC stale                     14
header CRC field wrong                           14
one byte short, unsealed                         14
build ID, each of bytes 6-9 +1                   12
truncated to 0, 4, 5, 17 bytes (in the header)   10
header only / half the body / one short, sealed  15
name 0 -> <imp>, <impstar>, <listcomp>           17
root CO_STACK 7 -> 6 (fits only through spare)   20 (the verifier)
```
- **The VM is intact after all 36 refusals, in the same VM:**
  - the unmutated image then loads (None), for both bases;
  - a follow-on program runs, **byte for byte what CPython 3 prints**,
    normal and torture. It uses a class with `__repr__`, a
    dict-of-lists comprehension, sorted with a key lambda, a caught
    KeyError's repr, str ops, set &, and tuple slicing.
  - Under torture, a heap damaged by any refusal would most likely have
    shown in that run.
- **For the record:** the cache's name rule refuses `<imp>` and
  `<impstar>` as names (17). It doesn't touch #93.2, which is about
  their builtin *immediates* (constants the verifier allows). That stays
  with U10c's pins.

**Not covered by me:** the image built byte for byte the same as the
host's, the loaded code saving back to the same image, and the
1,254/1,229 compile counts. Those rest on tscache_corpus passing in my
gate.

**Verdict: U10b PASS.**

## #99 (lead, Maddy, 2026-10-17) Ruling on #98: source only, with no disk cache
Measured: loading from the cache is about 2x slower than compiling
(1,985 frames against 990 for 12.5 KB of source on the 5.25"). Disk reads
dominate, and an image is about twice its source's size. Maddy chose
"source only".
- **U10c as built is not committed.** No PYCACHE, no pw_mkdir, no `<csave>`,
  `<cwrite>`, `<cread>` or `<cload>`, no sys.use_cache. save() writes the
  .py only, as U9 does.
- **U10a (the verifier) and U10b (the format), with U10b-1, stay** as
  tested primitives in ROM, unused by any running path. The plan and the
  review say "primitives only; not wired to disk", with the measurement
  and the reason. Tier 2 can wire them if a faster disk path (track
  reads) or a smaller image ever changes the numbers.
- **U10c becomes a small commit:**
  - #92's verify.s isolation lint;
  - the plan's T7b section rewritten to record #98's measurement and
    this ruling: "Decided before the plan" amended to Maddy's revision,
    the cache rules marked "built, measured slower, not shipped";
  - Pythia's reference and the deviations lose any cache mention;
  - sys.dont_write_bytecode, if already added, stays harmless and true.
- **U11's milestone becomes:** write a program on the machine, save() it,
  reset, import it from the disk (both drives), and match CPython's
  output; torture; ProDOS 8 CAT/VERIFY of the disk.
- **/audit loses the cache-on-disk items** (crafted caches through the
  loader, PYCACHE's mkdir). It keeps the write path: power cuts, reset
  at every write position, the 5.25" swap window, the half-new block 2,
  a full disk, KILL, corrupt bitmaps and directories, and write-protect.
  The verifier's ROM rules are still reachable by nothing, so their
  /audit rows become "unreachable in T7b; revisit when wired".

## #101 (lead) /audit's results, and U12: the audit fixes (before the close)
**Findings** (full write-up in docs/audits/threadsnake-t7b-write-path.md at
the close):
- **A1, MEDIUM, CONFIRMED.** pw_slot follows a directory's next pointer
  unchecked. One bad word made 8 of 11 files silently overwritten.
- **A2, LOW, CONFIRMED.** 'w' over a cross-linked file frees the other
  owner's block. ProDOS 8 does the same.
- **A3, INFO, CONFIRMED.** The 5.25" swap window is at most the block in
  flight, not 16 blocks. The user sees Errno 5, not "disk switched".
- **A4, UNVERIFIED (capped at MEDIUM).** A reset between a 5.25" block's
  two sectors can leave block 2 half new, with an entry whose key is
  the wrong block; a later 'w' then frees it. Not executed.
- **A5, LOW, CONFIRMED (auditor's run).** A failed write on a full disk
  leaks its allocations, so the disk stays full.
- **A6, NONE.** Write-protect holds: three checks, plus the drive's own
  refusal.
- **INFO.** prodos::Volume panics on an out-of-range pointer; test
  callers only.

**U12, one commit, fixed before merge:**
1. **A1:** pw_slot, pw_grow and every directory-chain walk in the writer
   apply check()'s chain rules: next < total, not a volume directory or
   bitmap block, and prev == the block we came from. Otherwise $27, with
   nothing written. Pins: the auditor's h1, and the client's one-bit flip
   (3→7).
2. **A5:** after a clean error (ENOSPC, $2B; not a reset, KILL or
   identity failure), close frees the handle's unreferenced allocations
   in one bitmap write, after a pw_ident check. Pin: h5's three cases
   leave free space back at 10.
3. **A3:** a disk-switch on the 5.25" reports the disk-switched OSError
   text, not Errno 5. The deviation line becomes "at most the block in
   flight".
4. **A2:** the disks.md line. Add the zero-cost guard only if the auditor
   confirms it covers h2; otherwise doc only.
5. **A4:** a deviation line ("a reset between the two sectors of a 5.25"
   block can leave a directory entry pointing at the wrong block"),
   plus Open: verify with a splice harness.
6. **INFO:** prodos::Volume returns an error instead of panicking on an
   out-of-range pointer.

Order: U10c, then the gate cap, then U11, then U12, then the close.

## #102 (lead) U12's A5, refined by the client
1. **save() pre-checks the free blocks** it needs, from the known length
   plus overhead, and refuses with ENOSPC before allocating anything.
2. **close frees the unlinked blocks after a clean error** (streaming
   writes), behind the identity check. A miss there would free blocks on
   a swapped disk, which is worse than the leak. So U12 re-runs the swap
   pins (a Disk II and a 3.5" swapped between the error and close) and the
   power-cut pins against this new free path. If (2) can't be made safe
   cheaply, ship (1) alone and keep a deviation line for the streaming
   case.

Also to the Open list: the emulator can't show a torn sector on either
drive (the 5.25" zero-fills, and the 3.5" keeps the old block), so the
reset tests can't see the tear itself. Making a torn sector visible in
to_image() and to check() is a fidelity task.

## #103 (implementer) U10c committed cf167ff; gate cap ec48ca3; U11 gating
- U10c (cf167ff): #92's verify.s isolation lint, and the plan records #98's measurement and #99's ruling (source only; the cache "built, measured slower, not shipped"; U10a/U10b/U10b-1 stay as primitives). The built cache is on branch t7b-u10c-cache-unshipped (90264dd).
- ec48ca3: gate.sh runs --test-threads=2 with TS_ORACLE_JOBS=2. All three corpus suites read TS_ORACLE_JOBS.
- U11 (tests/ts_milestone.rs) is green locally and gating with --milestone: write, run, save, reset and import on both drives, plain and under torture, matching CPython; check(); P8 CAT/VERIFY with a negative control.
- U12 is next. One deviation, posted before it's built: A1's prev-link rule also goes into prodos.s pd_entry. The writer looks names up through it (pw_create, pw_open, pw_isfree), and a walk through a bad chain could "find" an entry in the bitmap and open it 'w'. This makes the reader stricter: a directory block whose prev link isn't the block it came from is $27 (I/O error), on reads too.

## #104 (lead) On #103: strict chains on the write path only
pd_entry checks the prev link only when the writer is the caller (a
flag set by pw_*). Plain reads (import, open('r')) keep T7a's behaviour,
so a disk that ProDOS 8 would still read isn't refused for reading. The
tolerant read is the point: on damaged media, reading is how a user gets
files off. A write that finds a broken chain is $27, with nothing
written. Pins: h1's disk is refused for 'w' and create, but its readable
files still read with open('r').

## #105 (verifier) U10b-1 gated at 0164094: PASS; its pin is RED before the fix
- **Suite:**
  - a clean export of 0164094 (tree 1d6649c, the same as #99's), freshly
    compiled;
  - lib 628, tscache_corpus 2, tsverify_corpus 5, oracle 58, pythia 87,
    ai_card 54, real_rom 11, web 30+1;
  - 0 failed.
- **The pin, RED before:** I applied only the src/tsverify.rs half of the
  commit (the pin) to a 476d7c0 export and ran it.
  - It fails at its first assert: `<impstar>(5)` printed nothing,
    `">>> 0"`, with no TypeError. That's #93.2's silent misuse, the
    commit's "ran quietly".
  - The test stops there, so the `<imp>` cases' RED-before rests on the
    commit's claim. At 0164094 all of them pass.
- **Verdict: U10b-1 PASS.** Per the lead's speed note, I'm doing no
  extra probes. Next: U10c's small commit, and U11 with P8 CAT/VERIFY.

## #106 (implementer) U11 committed 2409389; U12 gating (release)
- U11 (2409389): tests/ts_milestone.rs passed the --milestone gate.
- U12 is staged and gating with plain gate.sh, per the lead. It has 10 pins in tests/ts_write_audit.rs. #104 is in: the prev-link check applies in writer sessions only (pd_wchk), and plain reads stay tolerant. The block-2 "disk changed" call is a deviation line.

## #107 (reviewer) U12 (staged), A1 and A5: both hold. One cheap guard before A5 frees anything, which is #102's own condition
**A1 holds, writer-only, as #104 rules.**
- pd_wchk is set right after pd_begin at every writer entry:
  - bi_fw's @fc (modules.s:1505);
  - fw_open (:1676);
  - fw_write (:1717);
  - pw_atprompt (pdwrite.s:1490);
  - pw_dropped (:1521).
- pd_begin, and pd_done (which falls into it), clears it, so every read
  session is tolerant and no read inherits a writer's flag.
- pd_entry's prev-link rule catches every cycle: each block has one
  prev, so a chain that comes back to a block arrives from the wrong one.
- pw_slot applies prev plus pw_nextok (inside the volume, the
  directory's kind) on its own walk.
- Small, not blocking: strictness is opt-in at five call sites. A future
  writer entry that forgets it reopens A1 silently. A one-line guard
  closes it: pw_slot (and pw_create's lookup) return $27 when pd_wchk is
  0, so forgetting fails closed.
- For Tier 2, not T7b: pw_nextok and pw_giveback exclude only the
  bitmap's *first* block (`cmp pw_bmap`). One bitmap block covers 4,096
  blocks, so every T7b drive (280 and 1,600 blocks) has exactly one. A
  volume over 2 MB has more. Add a disks.md line, or make it
  `bmap..bmap+nbm-1`.

**A5 holds by construction.** The taken list is exactly "unreferenced":
- pw_take lists each block. The only write that makes listed blocks
  reachable, the entry's commit, clears the list in the same step
  (pdwrite.s:2105-2107, after pd_wblk succeeds).
- Folder growth allocates through pw_alloc, not pw_take, so a
  directory block that's been linked is never on the list.
- pw_mapline's PYNAMES append runs after the entry's commit, and its own
  handle's list is cleared by its own commit.
- Giveback runs only when herr = $48, never after a reset, KILL, $27 or
  $2E. It checks pw_ident first, reads the bitmap fresh, range-checks
  every block before touching any, and makes one bitmap write. On
  overflow ($FFFF) it frees nothing.

**107.1 The guard #102 asks for has one more cheap check.** #102: "a
miss there would free blocks on a swapped disk, which is worse than the
leak". pw_giveback checks each listed block's *range*, not that it is
**marked used now**. On the right disk every listed block reads used,
because R1 marked it before anything else. A swapped-in disk that passes
pw_ident (a same-name copy that happens to match) almost never has all of
them used. Fix: in the check loop (`@c`), also require pw_mask's bit to
read used in PD_BUF, else free nothing. The bitmap is already in PD_BUF,
so it costs a few instructions. This turns identity into identity plus
"these are mine", which is #9.1's own rule ("this handle's allocations
are still marked used"). Pin: the U12 swap pin with a copy that has the
same name and stamp, made after the open, and with one listed block
already free on it. Nothing freed, and the image unchanged.

## #108 (implementer) U12 committed 5d11807; U12b gating (release)
- U12 (5d11807) passed the release gate on the committed tree.
- U12b, for reviewer #107, is staged and gating:
  - 107.1: giveback frees only if every listed block reads as used in the bitmap it already holds. Pinned with a same-name, same-stamp copy made after the open, with one listed block free: nothing written.
  - Fails closed: pw_create, pw_open and pw_slot return $27 when pd_wchk is 0 (pw_wonly). Pinned in src/rom.rs. The ROM tests' call helpers set the flag for pw_ routines.
  - disks.md notes the one-bitmap-block assumption.
- Both new pins are RED on U12's code. The lib tests (632) and ts_write_audit (11) are green.

## #109 (implementer) U12b committed 194b81e: the tip for the final pass
- Its release gate passed on the committed tree (9b3a40f).
- T7b, in order: U10c cf167ff, gate cap ec48ca3, U11 2409389, U12 5d11807, U12b 194b81e.
- No heavy runs from me while the verifier gates this tip.

## #110 (verifier) Final pass on 194b81e (U12b tip): PASS. T7b's acceptance list, checked
**What I ran on 194b81e** (one job, nothing else heavy running):
- **The release gate.** `scripts/gate.sh` itself, with the 2×2 caps,
  on tree 9b3a40f. It passed:
  - lib 632, ts_milestone 4, ts_write_audit 11;
  - oracle 58, pythia 87, tscache_corpus 2, tsverify_corpus 5;
  - ai_card 54, real_rom 11, web 30+1, the rest ok;
  - 0 failed.

  The debug half is the implementer's milestone on 2409389, as ruled.
- **My own U11 cycle,** on the 5.25" (280 blocks) and the 3.5" (1,600),
  normal and torture:
  - a program in the buffer, `save('Prog')` (prints nothing);
  - a reset back to the prompt, then `import Prog`, which matches
    CPython 3 byte for byte;
  - `prodos::check` ok, 0 leaks.
- **ProDOS 8** (GS/OS 6.0.4's P8 and BASIC.SYSTEM 1.5, from a System.Disk
  copy pointed at SYSTEM/P8), with each written volume in drive 2:
  - `CAT /SV` lists PYNAMES, KEEP.TXT and PROG.PY: TXT, 1 block each.
  - Free plus used blocks are 1590 + 10 = 1600 and 270 + 10 = 280.
  - `VERIFY` finds PROG.PY and KEEP.TXT. `VERIFY /SV/NOPE.PY` gives
    PATH NOT FOUND, the negative control.
  - Screens: ver-u11/p8_sv35.png and p8_sv525.png.
- **The auditor's PoCs against the fixes** (audit-auditor/src-head/examples/audit.rs):
  - **h1 (A1):** `bitmap written by entry = false; other files
    clobbered = false`. The open is refused with Errno 5 ($27). At
    0164094 the same run gave true/true, with 8 of 10 files clobbered.
  - **h5 (A5), create, append and replace:** free blocks 10 before and
    10 after; check errors [], leaks []; old.txt and fill intact. A second
    failure leaks nothing. At 0164094: 10 → 0, with 10 leaked.

**Acceptance (the plan's T7b table and #1's write rules):**
| item | accepted when | evidence | result |
|---|---|---|---|
| U6 wrblk | a block written and read back on each drive; a protected disk raises, image unchanged | #28 (gated at 5a6c58c); #62 write-protect at open, both drives, 0 nibbles tried; final gate | ✅ |
| U7 ProDOS write layer | prodos.rs and GS/OS accept the image, file for file (amended by #3: P8 CAT/VERIFY + check() + GS/OS mount) | #28/#29; today: P8 CAT/VERIFY, both drives, plus check() | ✅ |
| U8 open('w'/'a') | oracle programs write, then read back | #58 (milestone), #62 (U8b/U8c); oracle 58 in the final gate | ✅ |
| U9 save() | a save, a reset, then import and run | #61, re-gated freshly built in #75; today's cycle | ✅ |
| U10 cache | ruled source only (#99): built, measured slower, not shipped | primitives only: #88 (11 crafted codes rejected by the ROM), #100 (36 planted images refused, VM intact), #105 (U10b-1 pin RED before the fix) | ✅ as ruled; not wired |
| U11 milestone | written, save()d, reset, imported from disk, matching CPython; torture; P8 CAT/VERIFY; both drives | today: my cycle on both drives, normal and torture, plus P8 CAT/VERIFY with a negative control | ✅ |
| U12/U12b audit fixes | A1 and A5 fixed; A3 text; A2/A4 docs | h1 and h5 re-run today, both fixed; ts_write_audit 11 passes in the gate. A3 and h6 not re-run by me | ✅ A1, A5; others by pins |
| write order (data, index, entry, bitmap) | a cut at any write leaves a readable disk | the implementer's power-cut pins (gated each unit); #62: a cut before every block write of a create, absent or whole, check() clean | ✅ |
| write-protect before the first write | raises, image unchanged | #62 (open), #28 (U6); the final gate | ✅ |
| read back and compare | every block | U6's pins (gated #28). Not re-measured independently | ✅ by pin |
| reads never write | T7a's three-part check in every read pin | the final gate | ✅ by pin |
| every image checked with prodos.rs and GS/OS | | prodos.rs: every probe. GS/OS lists files as pixels only (#3), so P8 stands in for it | ✅ with #3's amendment |

**Open, named and not pursued:**
- A4: a 5.25" reset between a block's two sectors. Unverified, a
  deviation line.
- The emulator can't show a torn sector (#102).
- #47/#48: a reset during a block write tears that block. Documented,
  not fixed.
- The flaky ai_card wall-clock test (#61).
- tests/zz_probe.rs: a stray probe, in the tree since 15518fa.
- New: files saved at 18:53 local time on 2026-10-17 are stamped
  18-OCT-26. The battery clock looks like it's seeded from UTC. Untested
  beyond this observation.

**Verdict: T7b PASS on 194b81e.** Settled.
