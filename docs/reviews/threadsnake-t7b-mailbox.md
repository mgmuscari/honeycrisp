# Threadsnake T7b mailbox (writing, save(), the compiled cache)

Binding for implementer, verifier and reviewer. Re-read the tail at
every commit boundary; lead messages override your plan.

## #1 (lead, Maddy's go, 2026-10-16) T7b: brief, order, stopping condition
Branch `feature/threadsnake-t7` in /Users/mgmuscari/electronics/iigs, at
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
