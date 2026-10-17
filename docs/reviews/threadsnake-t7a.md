# Review: Threadsnake T7a (the 3.5" drive and volume names)

Design: `docs/design/threadsnake-tier1.md`, "### T7", the T7a half and
its unit notes. Branch `feature/threadsnake-t7`, from main at 0ca90d9,
2026-10-16. Rulings: `docs/reviews/threadsnake-t7a-mailbox.md`.

## Outcome

T7a is built, one commit per unit:
- the plan (e0d06e7);
- U0 (T7a-0), U1, U2 and U3;
- U4, U4g and U4h;
- U5, U5b and U5c.

The rulings added U4g (a faster gate), U4h (a gate that can't pass on
skipped tests), U5b and U5c. Merge waits for Maddy.

**The milestone:** CPython 3.13.15's `heapq.py`, byte for byte, imports
from an 800K disk in the 3.5" drive with no 5.25" disk in. It matches
CPython, normal and under torture.

**Threadsnake gained:**
- **The 3.5" drive,** read-only (`rom/threadsnake/sony.s`, in `$FF`):
  - control through `$C031`, always written whole;
  - a table of six commands (direction in and out, step, motor on and
    off, clear disk-switched), with no eject;
  - status reads, a guarded IWM mode write, and a seek across 80 tracks,
    2 sides and 5 zones;
  - the 524-byte sector read, raw then decode, with all three checksums.

  The address field decides where the head is, and a stale head costs
  one recalibration.
- **Volumes (Maddy, mailbox #5, #27):**
  - '/' is slot 6 drive 1 when it holds a ProDOS disk, otherwise the
    first 3.5" volume. It is decided once per reset.
  - '/X/...' is volume X when one is online, except the root's own name.
    Otherwise it is folder X in '/'.
  - '/ROOTNAME/...' is the root, unless the root has a folder of that
    name.
  - Every T6a path keeps its meaning. One T6a pin that expected
    FileNotFoundError now reaches the root.
  - The importer searches '/' directly, so a volume can't jump ahead of
    sys.path's order.
  - Names are cached per reset. A 3.5" drive's name is re-read only when
    its status says the disk changed.
  - The ROM never assumes or invents a volume name (Maddy).
- **sys.path** gains '/VOL' for each other online volume at the first disk
  lookup, by import or by open(). Its entries follow the drives: the
  ROM's own are added and removed, and a program's are never touched.
  The ROM's record of its entries is a GC root (U5c).
- **Reads never write.** The pin is three-part: no nibble written, every
  track as built, the image equal. It also fails on an eject. The
  emulator's opt-in disk log records every drive command, mode write and
  `$C031` write. Pins assert that every 3.5" command was in the table and
  was sent with the enable on.
- **Palimpsest:** three one-line stores of `$C031 = $00`, in reset, at the
  slot 6 boot entry (`C600G`) and in rdblk. Each one guards slot 6's
  stepper against a 3.5" select left set.
- **The emulator follows the IIgs Hardware Reference on `$C031`:** bits 0-5
  read as 0, and reset clears it.
- **The gate (`scripts/gate.sh`):**
  - it runs in release, about 6x faster than the debug gates before it;
  - it has two classes, docs only and everything else;
  - `--milestone` adds a debug run;
  - it links `roms/` into its export, and under `TS_GATE=1` a missing ROM
    or a missing CPython fails rather than skips.

## What T7a cost

- **ROM:** `$FF` grew about 3K (29,193 free below `$C100`), `$FE` about
  420 bytes, and the bridge 3 bytes.
- **Speed:** boot is 60 frames, and the bench equals T7a-0's to within a
  frame.
- **Disk:**
  - A 3.5" block takes 95 ms on average when random (181 ms worst), and
    12.2 frames a block when sequential. Reading a track at a time is on
    the Open list.
  - The read loop takes 8.0-8.9 us a nibble against 15.6 us.
- **Volumes:**
  - the first lookup of a reset is 293-416 frames, depending on the
    drives (an empty Disk II is paid once);
  - after that, open('/sub/x') costs the same with or without a 3.5"
    disk in, and the 3.5" motor stays off.

## What the review changed

Only where it changed what shipped:
- **Path rules** (#2, #5, #27): the precedence that keeps every T6a path,
  the importer searching '/' directly, and the root's own name.
- **The never-write pins became real** (#2v, #6): the image comparison was
  blind to a garbled sector, and nothing recorded drive commands. Hence
  the three-part check and the disk log.
- **Shared IWM state** (#3, #7, #13, #16): `$C031` is always written
  whole, and slot 6 is guarded at reset, at `C600G` and in rdblk.
  ts_init stops the 3.5" motor. The guarded mode write follows U11b's
  rule.
- **The enable** (#14): a real drive needs it, and the emulator doesn't
  enforce it, so the log records it. The pin caught the mode guard
  reading status with the 3.5" still selected.
- **A stale head** (#22, #23): the seek could report success on the
  wrong track. The address field now decides.
- **The name cache** (#6r, #8): without it, every '/sub/x' would have
  spun the 3.5" drive.
- **The gate** (#30-#36, #42-#43):
  - it had run debug builds, at 17-25 min a unit;
  - its export had no ROMs, so the GS/OS boot tests "passed" as skips
    in the implementer's gates from U3 on. The verifier's own gates did
    boot them, so nothing slipped through.
- **sys.path** (#39-#41, #53-#57): it is filled in at open() as well, and
  had duplicates on re-insert. Fixing that turned up a U4 eject bug, and
  then an identity table that wasn't a GC root.

## Accepted deviations

All are in `docs/threadsnake-deviations.md`:
- sys.path shows ['/'] until the first disk lookup (the table is read
  lazily, so `import sys` never spins a drive);
- of two volumes with one name, only the first in slot order is
  reachable;
- slot 6 drive 2 isn't a volume (a Disk II can't report a swap);
- a root package whose name an online volume shares imports its
  submodules from that volume.

## Real-hardware checklist (only Maddy's machine can check these)

- The 3.5" drive answers commands and status only with the IWM's enable
  on. Pinned through the log; the emulator doesn't enforce it.
- The IWM's fast mode for 3.5" reads. The emulator reads in either mode.
- Step-settle timing. The emulator's steps take no time, and the ROM
  waits up to about 290 ms against a real drive's ~12 ms.
- The clear-disk-switched command ($09). It matches MAME, not Apple's
  documentation. Test: re-insert a disk, read SWITCHED, strobe $09, and
  read it again.
- Spin-up time on a real 800K drive.

## Open, after T7a

- **Read a track at a time** (12.2 frames a sequential block now). T7b's
  writes want the same buffer.
- **`iter(x).__next__`** as a bound method on built-in iterators
  (`heapq.merge` needs it).
- **Slot 6 drive 2** as a volume.
- **The skip lint over `src/`,** where 18 lib tests still skip on a missing
  ROM; real_rom fails first, so there is no false pass.
- **A lint, or an annotation scheme, for bank-$03 tables that hold heap
  pointers** (U5c's root cause).
- **Carried into T7b's plan:**
  - writes strict where '/X' is ambiguous;
  - wrblk keeping the block cache coherent;
  - Tier 2 resolving volumes over ON_LINE.

## Consequences check (reviewer)

Checked against the code at 122bcda (prodos.s, sony.s, modules.s, the
three `stz $C031`, the deviations and disks docs), not the unit notes.
Reviewed with it: U0-U5, U4g, U4h. The verifier's runs are the evidence
for runtime claims; this is the design read.

**Verdict: T7a holds against the Consequences and against #1's rules.**
One root issue carries forward, and it gets heavier at T7b: a path's
meaning depends on which disks are mounted. Two constraints for T7b
follow below.

- **Slice 1's promises hold.**
  - The width lint and assembles_with_vectors_in_place stand.
  - Every new deviation names its pin. docs/threadsnake-deviations.md
    "Volumes (T7a)" covers sys.path's lazy growth, the root package
    named like a volume, duplicates, slot 6 drive 2, and a volume taken
    out.
  - Palimpsest's entry points are unchanged. Since main (0ca90d9) the
    Palimpsest boundary moved by three one-line stores, each ruled
    before it was built (#13, #16): `stz $C031` in reset, in `slot6`
    after the signature bytes ($C601/03/05 checked by the verifier,
    #24), and in rdblk. palimpsest_128k.s is unchanged and gets both
    Palimpsest stores, because it is assembled from palimpsest.s
    (rom.rs:113). Bits 0-5 of $C031 are unused and read 0, per the
    Hardware Reference ch. 7 (#18), so writing the register whole loses
    nothing. Apple's own 3.5" driver writes it the same way (#17).
- **No Python runs inside a native helper.** md_volsync appends to
  sys.path's list natively (str_new, ls_append, under gc_hold). The
  volume table, the block layer and sony.s call no Python. vm_poll only
  returns or raises.
- **The bytecode stays private.** Nothing in T7a writes anything.
- **No read may ever write (#1, #3).** The rule held at every unit:
  - The pin checks effects at the drive, not the 3.5" code's own
    strobe list. Three checks: no nibble attempted, the tracks equal a
    fresh decode, and the image equal. An eject fails the check.
  - Six commands are listed in sn_cmds, with no eject. SN_CLRSW ($09)
    is the posted addition (#26). It sits three lines away from eject
    and is checked against MAME's model (#28).
  - Every strobe and status read happens with the enable on (#14). The
    mode is written only through U11b's guard, on both drives.
  - $C031 is never read, and the lint proves itself on mutations.
  - The other risk from the shared IWM, slot 6's stepper phases
    reaching a 3.5" drive as commands, is closed at all three places
    those phases are used (reset, slot6, rdblk), not upstream of them.
  - One drive kind has a session at a time (pd_blk's sn_close/BR_PDOFF),
    so neither drive is read in the other's mode or with the other's
    enable on.
  - KILL, Ctrl-C and reset each leave the 3.5" motor, the enable and
    $C031 off. The pins are mutation-checked, and they read the drive's
    own motor state.
- **Every walk over the disk's own pointers stays bounded.** The address
  search, the 90-step recal, the STEP wait and the enable-drop wait are
  each bounded. A stale head is caught by the address field's track and
  side, followed by one recal (#23). The 3.5" read has T6a's KILL and
  Ctrl-C bounds.
- **The block layer leaves room for wrblk (#4).**
  - pd_blk takes the unit as an argument (pd_unit, set per lookup).
  - Each drive keeps its own head position (sn_trk).
  - sn_rdts separates the seek and address search from the data field,
    so wrblk replaces only the data field.
  - **Constraint for T7b, U6:** pd_blk now keeps a one-block cache per
    session (pd_cblk, pd_cunit and pd_cerr, a failed block included,
    U4's posted deviation). wrblk must either update or invalidate that
    cache in the same routine. Otherwise a read after a write in one
    session returns the old block, or replays a cached error. U6 should
    pin a read-back of the block it just wrote, in the same session.
- **One-way door: the disk layout and paths.** docs/threadsnake-disks.md
  "Volumes" amends "Paths start at the disk's root" additively. Every
  T6a path that worked keeps its meaning. The one rewritten pin
  ('/PKG/data.txt', root PKG) turned an FNF into a success (#27.1).
  - The importer searches sys.path's '/' entry against the root
    directly (prodos.s:1319, `q = parts[i] if d == '/' else p`), so a
    volume can't come before the root.
  - The ROM never invents a name (#5).
  - Volume names compare without regard to case, as ProDOS's do.
  - **The root issue, carried forward.** '/X/...' depends on what is
    mounted: it is volume X if X is online, and otherwise the root's
    folder X. T6a's strings re-enter that rule: `__file__` and
    `__path__` are '/pkg/...'. Two read-side symptoms are already
    deviation lines:
    - `import pkg.mod` follows a volume named PKG;
    - a removed volume's '/NAME' in sys.path falls through to a root
      folder of that name.
    For reads, the result is a wrong module or an error.
  - **Constraint for T7b, U7/U8 and the /audit:** the same rule applied
    to writes sends one program's write to different disks depending on
    what is inserted. Examples: `open('/pkg/out.txt', 'w')` from a root
    package while a volume PKG is in a 3.5" drive; a write into a
    volume that was ejected, which lands in a root folder with that
    volume's name.
    - Nothing has ever written under these rules, so T7b can make
      writes strict without breaking a working program. A write whose
      first component names both an online volume and a folder in the
      root raises OSError rather than choosing.
    - Pin both cases.
    - The /audit's list should add "a write's target changed by a disk
      inserted or removed".
- **Tier 2 (the MLI) has to reproduce T7a's resolution itself, not
  delegate it.** Translation through PYNAMES already runs component by
  component, so this is possible. But a stock-ROM system has more
  online volumes than T7a's three units: slot 6 drive 2, SmartPort
  devices, and the IIgs RAM disk. "Three can hold a volume" is a T7a
  limit, not the format. When Tier 2 designs its volume list, it
  decides which of these join sys.path and in what order. The
  duplicate rule (first in drive order wins) must be implemented over
  ON_LINE's list, never left to the MLI's own search.
- **The GC stays complete.** No new heap type. md_volsync's string is
  held across ls_append. Torture is green at U3 and U5 (#25, #47).
- **Gate (U4g, U4h).** Two classes, release, and TS_GATE turns a
  missing ROM or a missing python3 into a failure instead of a skip.
  The verifier's three-way test (#47) shows the gate can't pass with
  GS/OS unbooted. The 18 src/ skips are on the Open list and can't
  cause a false pass (#48).

Open, carried (not T7a defects):
- Track-at-a-time reads (12.2 frames a block). Alternating drives also
  pays a cold 5.25" start each switch (session exclusion), so T7b's
  per-track buffer serves both.
- By reading the code, not yet run (verifier): an ejected and re-inserted volume appends a second '/NAME' to sys.path
  (vt_unsync clears its bit, and the old entry stays). It is harmless,
  and the deviation line could say so.

## The verifier's final pass

Mailbox #59, at 6bd02f9:

Gates, export ver-head (tree e6890ce), roms/ linked, TS_GATE=1:
- release --workspace --no-fail-fast: exit 0. lib 561; ai_card 54
  (59.6 s); real_rom 11 (10.1 s, booting); self_test 3; oracle 46
  incl. torture (169.6 s); pythia 86; zz_probe, parity, asm_*, singlestep
  green.
- debug (milestone): lib 561 (289 s), oracle 46 (1,012 s), pythia 86
  (137 s): exit 0.
- bank_report: FC 62,884 | FD 39,764 | FE 59,783 | FF 20,215 below
  $C100 ($FF:4EF7-C0FF = 29,193) | bridge 1,243. #58 matches exactly.
- Bench (tsrun, the bench/ set, HEAD; frames are emulated, so exact):
  while 327, for 137, call 177, call_kw 260, gl_read 283, gl_builtin
  317, append 189, lower_split 214, split 165, dict_get 177, sorted 228,
  iters 321, sorted_key 638, raise_keyerror 219, raise_hasattr 83,
  fmt_bench 168, fstr_bench 139, import math 94, boot 60. Equal to U4's
  line for line (iters 321 is k0's; U3-U5 posted 320). U5c's gc_mark
  costs nothing visible.

| # | Acceptance (plan T7a + rulings) | Evidence on HEAD (probe: ver-probe/src/bin/*) | |
|---|---|---|---|
| U1 | control: $C031 whole, listed strobes, status lines | rstmid/u1: $C031 only $00/$40/$C0; status via sn_stat pins; reset clears $C031 (reads 00) | holds |
| U2 | seek 80 tracks, both drives, bounded recal | u2: 40 random seeks exact; >79 = $27, 0 strobes; per-drive place; recal after reset 43 steps | holds |
| U3 | every zone's sectors byte for byte; 3 checksums; #23 stale place | u3: all 1,600 blocks of a random image, shuffled, 0 wrong (mean 94.6 ms, worst 181 ms); stale 79->10 and 11->10: right block, 1 recal | holds |
| U4 | rdblk by unit; '/', '/VOL/', '/sub/', '/ROOTNAME/', relative; no 5.25"; empty Disk II once; duplicates | u4 S1-S3, u4b: every path right (12,390-byte file equal to host); root fallback; '/DUO' 416 then 58, 59 fr; duplicate first-wins | holds |
| #8 | open('/sub/x') with a 3.5" within 3 fr, motor never on | u4 S4: 95/96 fr both, 0 motor-on strobes | holds |
| #39/#41 | sys.path ['/'] until the first lookup, then '/VOL's | u5 B: ['/'] -> open() -> ['/', '/VERVOL', '/DUO'] | holds |
| #54 | sys.path tracks drives; never a program's entry | reins: re-insert x2 keeps one '/VERVOL'; swap -> ['/', '/DUO']; own: a program's '/VERVOL' survives eject, normal and torture (#56 fixed) | holds |
| U5 | large library from an 800K disk matches CPython | heapq.py == host 3.13.15's (cmp); oracle 46 incl. heapq_35 normal+torture; unseen: bisect.py, a package with classes, a 5.25"+3.5" split lib all match CPython | holds |
| U5 | Ctrl-C mid-read bounded, motor off | u5 C: 7 offsets, prompt within 2-11 fr, KeyboardInterrupt; motor, enable, sel35 off; the next read works | holds |
| U5 | KILL mid-read | the implementer's pythia pins (gate green). Not independently reproduced | pinned only |
| #7 | reset mid-read: motor off, image unchanged | rstmid: 4 offsets: prompt, 3.5" motor off, enable off, $C031 00, 0 nibbles | holds |
| rule | no read writes; only listed commands, enable on | every probe: 0 events outside the six-entry table or with en=false; disks_unchanged Ok; nibbles_written 0 (u3 alone 183,882 events) | holds |
| #19 | $C031 per HW Ref; GS/OS still boots | reads 00 after reset; real_rom 11 booting | holds |

**Real-hardware checklist (Maddy's machine only; the emulator can't
settle these):**
1. **Fast mode for 3.5"** (#4, #7): the ROM writes mode $0F before a
   3.5" read and $04 before a 5.25" read. The model reads either in
   either; a real drive needs 2 us cells. Check: import from an 800K
   disk on the real IIgs.
2. **The enable during commands and status** (#12, #14): every strobe
   and status read is made with the IWM enable on (pinned from the
   log). The model doesn't require it; a real Sony drive does.
3. **The read loop's margin** (#21, #22): 21 cycles (8.9 us worst in
   the model) against 15.6 us a nibble, 1.75x. That rests on the FPI's
   slow-cycle cost as timing.rs models it. Check: a whole-disk read
   with no checksum retries.
4. **SN_CLRSW $09 clears SWITCHED** (#28): matches MAME, not Apple's
   spec. Check: insert, read SWITCHED (reg $06), strobe $09, read
   again; then eject, re-insert, import from it.
5. **Step timing** (U2): sn_wstep polls STEP up to SN_WSTEP = 4,096
   times at about 72 us a sn_stat (measured, including call overhead):
   about 0.29 s, against a real step of about 12 ms. Margin is fine. The
   model's STEP is always high, so the wait itself is untested; and
   there's no settle delay after the last step (the model has none to
   miss). Check: a seek 0 -> 79 -> 0 and a read on each zone's first
   track.
6. **Spin-up and READY** (U4's sn_open): the model's READY is always
   ready and its motor instant; the ROM's spin-up waits are the only
   thing between motor-on and the first read. Check: the first open()
   after power-on with a disk in.
7. **$C031** (#18): settled from the Hardware Reference and Apple's
   ROMs; no hardware check needed.

Open (the lead's lists, not re-litigated): read a track at a time (12.2
fr a block); bound __next__; #48's src/ skip lint; #58's root lint.
**Settled.**
