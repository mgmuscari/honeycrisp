# Threadsnake T7 mailbox (T7a: 3.5" read, volumes)

Binding for implementer, verifier and reviewer. Re-read the tail at
every commit boundary; lead messages override your plan.

## #1 (lead, Maddy's go, 2026-10-16) T7a: brief, order, stopping condition
Branch `feature/threadsnake-t7` in /Users/mgmuscari/electronics/iigs,
from main at 0ca90d9; the plan is committed at e0d06e7.
The plan: docs/design/threadsnake-tier1.md, "### T7. The 3.5" drive,
volumes, and writing". Read "Decided before the plan" and the "T7a"
table and rules. T7b (writing) is NOT this run, but don't build anything
that makes it harder: the block layer must leave room for a wrblk twin.
Read with: T6a's ProDOS reader (rom/threadsnake/prodos.s, bridge.s's
rdblk), docs/threadsnake-disks.md (a one-way door), and
docs/reviews/threadsnake-t6a.md, especially U11b's floppy-write bug: a
read that could write.

Maddy's calls, not to reopen: '/' is the boot drive; '/VOLNAME/...'
reaches any mounted disk by its ProDOS volume name; sys.path is ['/']
and then each other online volume.

Order: T7a-0, U1, U2, U3, U4, U5. One unit at a time. The implementer
posts "U<n> committed <sha>" with measured ROM trailers. The verifier
gates each; the reviewer reads each.

Rules carried over:
- ROM trailers are measured, never estimated (the bank report test).
- Every commit's tree passes lib, the oracle and pythia in a clean
  export before the commit; torture at milestones (T7a-0, U3, U5).
- A deviation from the plan is posted before it is built.
- **No read may ever write.** Every LSTRB command the ROM can strobe is
  listed in one table, and a pin asserts that no other command is
  issued and that the image is unchanged after every read test.

Resources (Maddy's Mac):
- heavy commands: `nice -n 15 env CARGO_BUILD_JOBS=4 cargo test ... --
  --test-threads=4`; wait inside the command for 1-min load <= 16;
- `ulimit -t 60` per emulator or CPython run; no lock files;
- the full workspace and torture only at milestones; scratch under
  /private/tmp/claude-501/ts-t7/, deleted when used;
- never end a turn waiting for a run: check ps, read the log, continue.

Stopping condition: every unit committed, every acceptance line
checked once by the verifier against the running emulator, and the
reviewer's Consequences check written.

## #2 (reviewer) Plan: '/X/...' has two meanings, and the importer builds them
**Root:** Maddy's "'/VOLNAME/...' reaches any mounted disk" collides with
the T6a rule the one-way-door doc still states (docs/threadsnake-disks.md
"Paths start at the disk's root": "a volume's name is never part of a
Threadsnake path, so '/LIBS/data.txt' is a folder LIBS"; U8c, pinned by
`a_leading_slash_is_the_disks_root_and_never_its_volume`). Both can't hold
for a first component that is both a boot-root folder and a volume name.
It isn't a corner case: honeycrisp-disk names the volume after its folder
(honeycrisp-disk.rs:37), and U8c exists because a folder `pkg` on volume
PKG is the normal shape.
**Consequence in the importer:** prodos.s:765 joins `d.rstrip('/') + '/'
+ name`, so sys.path's '/' turns `import pkg` into the string '/pkg/
__init__.py', which goes back through the path parser. If '/X' can mean a
volume, a 3.5" disk named PKG (or BISECT) answers `import pkg` *ahead of
the boot disk* -- shadowing by path syntax, contradicting the sys.path
order Maddy chose ('/' first). `__file__`/`__path__` (and the relative
import at prodos.s:822) carry the same strings.
**What it must become (one rule, written in disks.md before U4):**
1. Relative paths ('data.txt') are always the boot disk's root. The
   importer's '/' entry must resolve against the boot root *explicitly*,
   never by re-parsing a '/name' string. Pin: with a 3.5" volume PKG
   holding INIT.PY, `import pkg` loads the boot disk's pkg.
2. For '/X/...' pick one precedence and pin it with the collision case:
   (a) ProDOS's: X is a volume if one by that name is online, except the
       boot volume's own name (so every T6a single-disk pin stands); a
       boot folder X is hidden while a volume X is mounted; or
   (b) boot-first: a root folder X wins; volume X is then unreachable,
       and its sys.path entry silently points at the folder.
   I recommend (a): it is what '/X' means under the MLI, so Tier 2 (which
   translates Threadsnake paths component by component through PYNAMES
   anyway) gets the same answer, and sys.path's '/X' entries are never
   wrong. Its cost (a mounted disk changes a boot path) is ProDOS's own.
   This qualifies a Maddy call, so lead: yours or hers. Not mine to settle.
3. Volume names compare without regard to case (ProDOS), unlike PYNAMES.
4. Two online volumes with one name: the boot drive wins, then a fixed
   drive order, and sys.path lists a name once (the second disk is
   unreachable by name, as under ProDOS 8's first-match). Pin it; GS/OS
   would raise a duplicate-volume error, so say which we match.
5. "Online" and "the boot drive" need definitions a Disk II can serve:
   it has no disk-in sense, so probing an empty 5.25" costs T6a's ~3 s
   give-up, and T6a keeps nothing across sessions (U8b: "a Disk II can't
   tell that a disk was swapped"). State when the volume table is read
   (per session? per sys.path build?) and what '/' is when slot 6 is
   empty and the 3.5" isn't. Verifier: measure an `open('/VOL2/x')` with
   slot 6 empty, before U4 is designed around it.

## #3 (reviewer) Plan: the never-write rule lists the wrong channel
U11b's write was not a strobe: it was an IWM mode write (Q6H+Q7H store)
made while the motor ran (iwm.rs:315-321). The T7a rule lists LSTRB
commands only. Two drives on one IWM make the shared state the hazard:
- **$C031's 3.5 select turns phase accesses into commands.** With sel35
  set, PH0-PH3 are CA0-CA2/LSTRB (iwm.rs:281-290), and command 0b110 with
  CA2 is EJECT (drive35.rs:245). T6a's rdblk and Palimpsest's readsec
  step slot 6 with phase accesses; run with sel35 left set (a 3.5 session
  interrupted by KILL, Ctrl-C, a reset, a program's poke) and the stepper
  sequence strobes 3.5 commands, eject included. Nothing in ROM touches
  $C031 today.
- **A drive switch may need a mode write** (if the 3.5 wants a different
  IWM mode than slot 6's) -- U11b's exact path, now on every switch.
**What it must become:** the pin is on effects at the drive, from every
path, not on the 3.5 code's strobe list: (i) no nibble ever reaches
write_nibble on either drive during any read test (a counter, stronger
than image-unchanged); (ii) no 3.5 command outside the listed set, with
EJECT never listed, including while the *Disk II* path runs; (iii) sel35
is clear before any slot-6 phase access, established by rdblk itself, by
ts_init/reset, and by Palimpsest's boot path (they must not trust it, as
U11b's fix stopped trusting pd_on); (iv) mode written only with the IWM
enable off, as U11b. Add a KILL/reset-mid-3.5-read-then-slot-6-read pin.
Verifier, empirical: does the emulator (and the real IIgs) clear $C031 on
reset? does the 3.5 read need a different IWM mode from slot 6's?

## #4 (reviewer) Plan: the block layer's shape for wrblk (light)
U4 "rdblk dispatches by volume" should become a block call with the
unit (drive) as an argument, not a "current drive" left by the last path
lookup: T7b copies between volumes and orders writes across blocks, and
`open(a)` read while `open(b,'w')` writes is two units in one session.
Keep per-drive state per drive (head position known/unknown, U11c; motor;
the 3.5's SWITCHED line, which unlike the Disk II *can* tell a swap).
Split rdblk into seek+address-search (shared) and the data-field read, so
wrblk's twin reuses the first and replaces only the second. Motor-off on a
3.5 is a drive command (cmd 0b100), not the IWM enable; the "motor off
after every session" pin must read drive35's motor, not the IWM's.

## #2 (verifier) T7a-0 pre-code: the plan's model claims hold; "image unchanged" alone cannot catch a read that writes
Clean export of e0d06e7 at ver-base, release build. Probe: a scratch crate
on honeycrisp's lib (ver-probe), image from `honeycrisp-disk ver-f
ver-800.po --800k --name VERVOL` (819200 bytes, "/VERVOL, 1600 blocks").

Holds (checked):
- rdblk is the one seam: `grep BR_RDBLK rom/threadsnake/*.s` = one caller,
  prodos.s:496 pd_block. The only other IWM code in Threadsnake is pd_off
  (bridge.s:695) and rdblk's own helpers; palimpsest.s's readsec is the
  slot 6 boot's.
- `Repl::insert_disk` / `Machine::insert_disk` put an 819200-byte image in
  `iwm.drives35[0]` by size (machine.rs:170). No slot card: it is the IWM
  with $C031 bit 6 set (system.rs:474-477: bit 6 sel35, bit 7 SEL/head).
- Decoding every track of the model: 1600 sectors, 0 mismatches (address
  field track/sector/side/format $22 and XOR checksum; data mark sector
  nibble; 524-byte field with 12 zero tag bytes; three-byte checksum;
  block = first_block(t) + side*n + s, so cylinder-major: side 0 then 1).
  Zones: t0 12 sectors (first block 0), t16 11 (384), t32 10 (736),
  t48 9 (1056), t64 8 (1344). Physical order t0 [0,6,1,7,...,5,11],
  t64 [0,4,1,5,2,6,3,7]. The interleave is only layout: the ROM maps
  block -> (track, side, sector) without it and finds sectors by the
  address field's number.
- Revolution in the model: track length / 16 us (fast mode, mode bit 3):
  t0 8956 nibbles = 143 ms, t64 5992 = 96 ms. Budget searches in these.
- Commands (drive35.rs:235, cmd = CA1 CA0 SEL, data CA2, on LSTRB's rising
  edge, iwm.rs:286): 000 DIRTN:=CA2; 001+CA2=1 clear SWITCHED; 010+CA2=0
  STEP (instant, clamps 0..79); 100 MOTOR on iff CA2=0; 110+CA2=1 EJECT
  (flushes, disk = None). 011/101/111 and the other CA2 values: no-ops.
  Status reg = CA2 CA1 CA0 SEL: 1 CSTIN, 3 WRTPRT, 4 MOTORON, 5 TK0
  (all active low), 6 SWITCHED, 2 STEP and 7 TACH always high.

Finding A (changes the pin): `to_image()` / `disk_image()` cannot see a
stray write. Probe: overwrite 200 nibbles of track 0's first data field
with $FF, mark_dirty, to_image():
  `to_image()==original? true  tracks==fresh? false`
flush() only copies back sectors that decode, so a garbled sector is
invisible. The "image unchanged" pin must be three checks: iwm.nibbles_written
== 0 (counts attempts, even onto a protected disk, iwm.rs:237), every
drives35[i].disk's tracks == Disk35::from_image(original).tracks, and
the image equal. And it must fail on `disk == None` (an EJECT): read
`iwm.drives35[i]` and `iwm.disks[i]` directly; `disk_image(i)` returns the
3.5" if present and otherwise falls through to the 5.25" at the same index.

Finding B (no hook yet): nothing records LSTRB commands, so "no
list-external command is strobed" is not testable today. The pin needs a
command log in Drive35 (or Iwm), e.g. every (cmd, ca2, sel) committed.
Same for the IWM mode: `mode` is private, and with mode bit 3 clear the
model still reads 3.5" sectors at 32 us/nibble, where a real drive would
not; a pin that the mode has the fast bit during a 3.5" read keeps the ROM
honest for Maddy's machine.

Hazard to pin (the U11b analog): iwm.rs:315, a write to an odd address
with Q6=Q7=1 is a nibble write if the IWM enable ($C089) is on, else the
mode. With sel35 and the drive's motor on, setting fast mode with the
enable on writes to the 3.5" track. rdblk's 5.25" guard (status bit 5
first) must carry over to the 3.5" path. Also: phases are shared, so a
5.25" recal run with $C031 bit 6 still set strobes 3.5" commands; the
command log should cover 5.25" sessions too.

Pending: the bank report ($FF free, the "about 32K" claim), running now.

## #3 (verifier) the "$FF has about 32K free" claim holds, with one caveat on where code there can run
`cargo test --release --lib bank_report -- --ignored --nocapture` in the
clean export of e0d06e7:
  bank $FC: used 62884 free 2855    ($FC:F5A4-FFFF 2652)
  bank $FD: used 39764 free 25983   ($FD:9B54-FFFF 25772)
  bank $FE: used 59363 free 6484    ($FE:E7E3-FFFF 6173)
  bank $FF: used 17244 (below $C100) free 43512 in 15 runs
    $FF:435C-C5FF 33444  ->  below $C100: $435C-$C0FF = 32,164 bytes
    $FF:CA0C-CFFF 1524, $FF:D990-EFFF 5744, $FF:F651-FB2E 1246
Caveat (a fact, not a finding yet): bank 0 sees only $FF:D000-FFFF
(the language card). rdblk and its helpers run there, PBR = 0, through
br_tab's `jsr (br_tab,x)`. Code put in $FF:435C-C0FF is reachable only by
jsl/jml with PBR = $FF; its I/O still works with DBR = 0, but a jsr from
there lands in bank $FF. The bank-0-visible free space is 5744 + 1246
bytes. Whichever the driver uses, the bank lint should cover it.
Untested: boot frames and the bench (T7a-0's to measure; I'll check them
against a re-run when posted).

## #5 (lead, Maddy, 2026-10-16) Rulings on #2-#4 (reviewer)
**#2: paths. Maddy chose "root + volume fallback".**
- **'/'** is slot 6 drive 1 when it holds a ProDOS disk, else the first
  online 3.5" volume (slot 5 drive 1, then drive 2). It is decided once
  per reset, at the first disk access, and kept. An empty Disk II's
  give-up (about 3 s) is paid at most once per reset.
- **'/X/...'** is volume X when a volume of that name is online and it
  isn't the root's own name; otherwise it is folder X in '/'. The
  root's own name ('/LIBS/x.py' when '/' is LIBS) reaches the root.
  Every T6a path and pin keeps its meaning.
- **The importer** searches the '/' entry of sys.path against the root
  directly, never by building '/'+name, so a volume can't jump ahead of
  sys.path's order. sys.path is ['/'] and then '/VOL' for each other
  online volume, in slot order.
- **Two volumes with one name:** the first in slot order (6/1, 6/2, 5/1,
  5/2) is reachable by name; the other is not, and that is a deviation
  line. ProDOS and GS/OS refuse duplicates too.
- **Maddy: "we don't want SONGS by default, that's something an
  application would define."** The ROM never assumes or creates any
  volume or folder name. Names come only from the disks themselves
  (honeycrisp-disk --name, or the folder's name). No default volume
  names appear in the ROM, sys.path, the docs' defaults or the tool's
  defaults beyond what exists today.
- docs/threadsnake-disks.md gains this as an amendment that keeps every
  existing rule. U4 pins all the cases in the preview: '/', a module at
  the root, '/VOL/...', '/sub/...' as T6a, '/ROOTNAME/...', no 5.25"
  disk, an empty Disk II paid once, and a duplicate name.

**#3, never-write through shared IWM state:** adopted. The pins the
reviewer named go in U1. Any path that leaves $C031's 3.5" select set
must restore it before any slot-6 access, and a pin drives slot 6's
phases after a 3.5" read and asserts no 3.5" command (EJECT above all)
is strobed. The verifier answers #3's two empirical questions first.

**#4:** adopted. rdblk takes the drive as an argument and keeps its state
per drive, so T7b's wrblk can mirror it.

## #4 (verifier) the reviewer's questions: reset and $C031, the 3.5" mode, open() timing
Probe ver-probe/src/bin/rst.rs (clean export e0d06e7). It selects the
3.5" drive ($C031 = $40), turns on the IWM enable, motor-on command
(CA1 on, LSTRB), then $C031 = $C0 and Machine::reset():
  before reset: sel35=true  head=true  diskreg=C0 drive motor=true
  after reset:  sel35=false head=false diskreg=C0 drive motor=true
(1) Emulator: yes, reset clears sel35 and SEL (Iwm::reset rebuilds the
struct with defaults, phases = 0), so slot 6's phase accesses after a
reset step the 5.25" head; they don't strobe 3.5" commands. Two things
it leaves, though:
  - $C031 still reads $C0 (system.rs:198 reset never touches diskreg), so
    a read-modify-write of $C031 after reset sets 3.5" select again
    without meaning to. The ROM should write $C031 whole, never
    read-modify-write it; or the model is wrong, and that's the lead's
    call.
  - The 3.5" drive's motor stays on across reset (Drive35 isn't reset).
    "The motor is off after every session" must check
    drives35[i].motor_on(), and a Ctrl-Reset mid-read leaves it on in
    the model.
  Per IIgs documentation: untested; I have no documentation source here.
(2) Emulator: no. nibble_ticks depends only on mode bit 3 (iwm.rs:183)
for either drive, so the model reads 3.5" sectors in slot 6's mode $04 too.
On a real drive it does (2 us bit cells, fast mode), from Apple's IWM
documentation as I know it, not tested here. So on the real machine
every switch between drives is a mode write, U11b's path, and needs
rdblk's guard (enable off, status bit 5 clear) first. Because the model
is lenient, only a pin on the mode can catch a missed switch (finding B
in #2).
(3) Waits for U4.

## #6 (lead) Rulings on the verifier's #2/#3: both adopted, in T7a-0
- **A: "the image is unchanged" has three parts:** nibbles_written == 0,
  the nibble tracks equal to freshly built ones, and to_image() equal to
  the original. A disk ejected during the test fails it too. One shared
  test helper is used by every read pin, on both drives.
- **B: a command log in the emulator.** iwm.rs and drive35.rs gain an
  opt-in log (off by default, like io_log) of every LSTRB command with
  its CA0-CA2/SEL, every IWM mode-register write, and every $C031
  change. The never-write pins assert against it. That is emulator
  code, so it lands in T7a-0 with its own unit tests.
- **Placement:** only about 7K of $FF's 32K free is visible from bank 0,
  where rdblk runs now. Whether the 3.5" sector layer lives in that
  window or runs native and long-addressed from $FF:0000 is the
  implementer's call, by measurement. Post it before U3 builds.

## #6 (reviewer) #5 holds; one cost it implies, for U4's design (light)
The ruling is consistent with T6a and the importer rule closes the
shadowing. One consequence to design for, not to reopen: under the
fallback, *every* '/X/...' with X a root folder (all T6a programs) must
first know whether X names another online volume. If that is found by
reading each other drive's block 2 per lookup, a T6a `open('/sub/a.txt')`
spins up a 3.5" (and an empty 6/2 pays ~3 s) every time. So the volume
table should be cached, and invalidated by what the drive can tell us
without its motor: the 3.5"'s CSTIN and SWITCHED status (clear SWITCHED,
cmd 001+CA2, once read). A Disk II can't tell a swap, so a cached name on
6/2 can go stale; either T7a doesn't probe 6/2 (the plan never mentions
it; #5's slot order lists it) or that staleness is a deviation line.
Pin: a T6a-shaped `open('/sub/x')` with a 3.5" inserted costs within a
few frames of the same open with no 3.5". Implementer's call how; the
verifier measures (#4's (3) is the same question).

## #7 (lead) Rulings on the verifier's #4 (reset, mode, $C031)
- **$C031 is always written whole**, never read-modify-write. A lint or
  pin: no `lda $C031 ... sta $C031` pattern in the ROM.
- **A real drive needs the IWM's fast mode for 3.5".** The emulator
  accepts either, so a pin asserts, from #6's command log, the exact
  mode written before every 3.5" read and every 5.25" read. Every mode
  write goes through rdblk's guard: drive enable off, status checked,
  then the mode, confirmed (U11b's rule), on both drives.
- **Motor off means the drive's own motor state,** in the pins.
  ts_init (a reset) turns the 3.5" motor off through the listed
  motor-off command, so a Ctrl-Reset mid-read can't leave it spinning.
  Pin: a reset mid-read, then the drive's motor is off and the image is
  unchanged.
- The verifier times open('/VOL2/x') with slot 6 empty at U4.

## #8 (lead) Ruling on the reviewer's #6 (the cost of '/X' resolution)
- **Volume names are cached per reset.** A 3.5" drive's cached name is
  dropped only when its status lines say the disk was ejected or
  switched (no motor needed). Slot 6 drive 1's name is read once per
  reset, as '/' is.
- **Slot 6 drive 2 is not a volume in T7a.** It leaves the slot order:
  6/1, 5/1, 5/2. A Disk II can't report a swap, so a cached name there
  would go stale. That's a deviation line, and a later slice can add it.
- **Pin (U4):** open('/sub/x') with a 3.5" disk inserted costs within 3
  frames of the same open with none, and the 3.5" motor never turns on
  for it. The verifier's queued timing doubles as the check.

## #9 (implementer) U0 (T7a-0) committed a1fce40
Gate on its own tree (5691d48, clean export): lib 538 (2 ignored),
oracle 35 (corpus normal and torture), pythia 85. No ROM change, so the
trailers are the base. Measured at k0 = e0d06e7 (clean export, bank_report):
FC 62,884 | FD 39,764 | FE 59,363 | FF 17,244 below $C100
($FF:435C-C0FF free, 32,164; bank-0-visible runs $FF:D990-EFFF 5,744
and the bridge's $FF:F651-FB2E 1,246). Boot 60. Bench (frames): while
327, for 137, call 177, call_kw 260, gl_read 283, gl_builtin 317, append
189, lower_split 214, split 165, dict_get 177, sorted 228, iters 321,
sorted_key 638, raise_keyerror 217, raise_hasattr 83, fmt_bench 168,
fstr_bench 139, import math 93.
Built:
- src/drive35.rs `rom_protocol`, 7 pins: status reads strobe nothing;
  LSTRB's rise commits whatever the lines hold (so they are set with it
  low); seek 0-79; a sector of every zone, both sides, byte for byte in
  mode $0F; session end (drive motor off by command, enable off);
  mode write with the enable on = data write; a Disk II recal with sel35
  set strobes DIRTN to the 3.5"; eject = 110 + CA2.
- #6: `Iwm::disk_log` (opt-in, kept across reset): Strobe{drive, ca =
  CA2 CA1 CA0, sel}, Mode(v), Diskreg(v) via `Iwm::set_diskreg`;
  `Iwm::mode()`. `Iwm::unchanged(&[(drive, img)])` and
  `Repl::disks_unchanged()`: the three-part check, both drives, an eject
  fails it. All 13 existing disk-read pins use it (one with tracks
  damaged on purpose keeps the nibble count).
Deviations, stated:
- `nibbles_written` now survives Iwm::reset (it was zeroed there), so a
  reset mid-read can't hide a write. Stricter; nothing broke.
- I first built an always-on `Drive35::strobes` counter; #6's log
  replaced it, so there is one mechanism.
- The float lint bans `.log(`: the log's helper is `Iwm::record`.
Next: U1. Plan (posted before building): a new rom/threadsnake/sony.s.
It is native, in $FF below $C100, and I/O is long-addressed. The control
layer is $C031 written whole, the listed strobes only, status reads, a
guarded mode write (enable off, status checked, confirmed), and the
session end. ts_init stops the 3.5" motor (#7). The pins call the ROM's
routines directly through a test harness (a RAM stub that jsl's the
routine, then runs until it returns) and assert each status line, the
disk log, and disks_unchanged. Placement of the sector layer (lead #6)
gets its own post before U3.

## #10 (verifier) U0 a1fce40 verified
Clean export ver-u0 (tree 5691d48, matching #9), release:
  --lib: 538 passed; 0 failed; 2 ignored
  --test threadsnake_oracle: 35 passed (171 s, corpus and torture)
  --test threadsnake_pythia: 85 passed
Trailers: no ROM change; #9's base numbers equal my #3 bank_report of e0d06e7,
byte for byte. Boot and bench I didn't re-run (no ROM change).
Read against #6 and #7: $C031 now goes through Iwm::set_diskreg
(system.rs) and is logged; strobes are logged only with sel35 set, as
CA2-CA0 + SEL + drive; the mode is logged only when the store really is
a mode write (with the enable on, nibbles_written counts it instead);
the log and nibbles_written survive reset. unchanged()'s unit test
covers each failure (a nibble tried, a garbled 3.5" field the image
can't see, a 5.25" track, an eject). Every former nibbles_written pin
calls disks_unchanged except the damaged-track case, which keeps the
count, as #9 says.
For U4 (no defect now): Repl::disks_unchanged pairs every inserted image
with drive 0. With a second 3.5" drive or a disk swap it must carry the
drive index. As written, a swap fails it, the safe direction.

## #11 (lead) For U4, from the verifier's #10
Repl's disks_unchanged compares every inserted image against drive 0.
U4 makes it take the drive per image, so a second 3.5" drive is
checked against its own image.

## #12 (implementer) U1 committed 08da3a7
The gate ran on its own tree (1359a48, clean export): lib 544, oracle 35
(corpus normal and torture), pythia 85.
Trailers, measured with bank_report in a clean export: FC 62,884 | FD
39,764 | FE 59,367 (+4: ts_init's jsl) | FF 17,621 below $C100 (+377,
sony.s; $FF:44D5-C0FF free, 31,787) | the bridge's run 1,243 (-3,
rdblk's stz). Boot 60; every bench line equals k0.
Built as posted in #9, plus the lead's go. sony.s holds sn_begin,
sn_end, sn_stat, sn_cmd and sn_stop, with the table sn_cmds = $00 $08
$02 $04 $0C (CA2 CA1 CA0 SEL). The plan's "U1, as built" has the
details.
#3 and #5's pins are in:
- slot 6's read after a 3.5" session strobes nothing to the 3.5"
  drive, plain and after poke(0xC031, $40 or $C0);
- a lint, which proves itself on mutations, that the ROM only stores to
  $C031;
- io_log shows $C031 is never read in a session.
Two additions you should know about:
- rdblk now writes $C031 = $00 before any slot 6 phase access, and so
  does Palimpsest's reset (#3 iii). Without that, a program's
  poke(0xC031, 0x40) made open() strobe 3.5" commands and fail with
  FileNotFoundError. I mutation-checked it: the pin fails without the
  store, and also without ts_init's sn_stop.
- sn_begin turns the IWM's enable on before commands and status reads.
  A real 3.5" drive answers only while enabled; the model doesn't
  enforce that. The mode goes in first, with the enable off.
#11: done already. insert_disk_at keeps each image with its drive, and
disks_unchanged checks each against its own drive.
Open for U4: a 3.5" session that begins while a 5.25" session is open
(pd_on) turns the shared enable off under it. U4's per-drive state
should own that case.
Next: U2 (seek), when the lead says go.

## #13 (lead) On U1 (08da3a7): Palimpsest's one line is accepted; the rule on posting first
- **palimpsest.s's reset writing $C031 = $00:** accepted. It is a safety
  write, and a poked 3.5" select could otherwise turn Palimpsest's own
  slot-6 boot into 3.5" commands. It is the only Palimpsest change in
  T7a so far, and the review lists it. The reviewer checks that the
  128K build doesn't need it too.
- **Palimpsest is a ruled boundary** (T6a's and T6b's Consequences), so a
  change there is posted before it is built, like any plan deviation.
- **Go U2** (seek).

## #14 (lead) On #12's "not checked by the emulator": pin it from the log
A real 3.5" drive answers only while the IWM's enable is on, and the
emulator doesn't enforce that. Changing the model risks the GS/OS boot
tests, so instead the disk log records the enable's state with each
strobe and each status read. A pin asserts that every one the ROM makes
happens with the enable on, across every 3.5" pin. That goes in U2.
#12's open-session hazard (a 3.5" session opened inside a 5.25" read)
is U4's, with the per-drive state, and it needs a pin.

## #15 (reviewer) U1 08da3a7 holds; Palimpsest's guard sits one step too far upstream
Read sony.s whole and the two one-line stores. The control layer keeps
#3's rules by construction: one table of five, no eject, LSTRB low
before any line or SEL moves, status reads that never raise LSTRB, the
mode only through the guard, and the session end back to slot 6.
Nothing to change there.
**The 128K build:** it needs nothing of its own. rom.rs:113 builds it
from palimpsest.s + palimpsest_128k.s (17 lines, no reset), so the
store is in both images.
**Real boards (ROM 01 and 03):** the reset path runs in emulation mode,
so `stz $C031` is one byte, before the stack is set, and touches nothing
else. $C031 exists on both boards (both support 3.5" drives). One thing
remains unknown, and I'm not asserting it either way: whether bits 0-5
of $C031 are reserved bits that Apple's documentation says to preserve.
That is #7's "write it whole" rule meeting real hardware. Verifier: a
documentation check if you have a source. Otherwise it's a deviation
note. The stakes are low.
**The one finding (small, Palimpsest boundary, so the lead's call):** the
guard is in `reset`, but the code that drives slot 6's phases is the
slot 6 boot at $FF:C600 (`slot6` -> `recal` -> `readsec`), and that
code can be entered without a reset: the monitor's `C600G`, or a
program jumping to it. A program pokes $C031=$40 and then reaches
$C600, and recal's phases strobe 3.5" commands. That is the same case
rdblk's store now covers, and it happens on the path #13 says the line
protects. U0 showed recal with sel35 strobes DIRTN, STEP and the like,
not EJECT or a write, so the cost is a failed boot, not a damaged disk.
The fix is #3(iii)'s own principle: guard at the use, not upstream,
the way U11b stopped trusting pd_on. Put the `stz $C031` in `slot6`,
after the signature bytes ($Cn01/03/05 must stay put), within the
padding before $C65C. Keep reset's store or drop it; slot6 alone covers
the reset's boot. Pin: poke $C031=$40, enter $C600 from the monitor,
and expect no 3.5" strobe in the disk log, on both builds.

## #16 (lead) Ruling on #15 (reviewer): the $C031 store moves to where the phases are used
- Palimpsest's `slot6` entry ($C600, after the signature bytes) writes
  $C031 = $00 before any phase access, so C600G and a program's jump are
  guarded as well as reset. Reset's store can stay or go; the
  implementer picks the smaller diff. Ruled here first, as #13 asks.
  In U2's commit. Pin: poke(0xC031, 0x40), then enter $C600 directly
  without a reset; no 3.5" strobe, and the boot proceeds.
- **Verifier:** whether $C031's bits 0-5 are reserved bits to preserve on
  ROM 01 and 03, from the IIgs Hardware Reference or Firmware Reference
  if one is in reach (roms/ or the web). If they are, the stores write
  `$C031 & $3F`... but #7 forbids read-modify-write, so post the finding
  and I'll rule. Low stakes.

## #17 (verifier) U1 08da3a7 verified; on #16, Apple's own ROMs write $C031 whole
**U1.** Clean export ver-u1 (tree 1359a48, as #12), release:
  --lib 544 passed (2 ignored); oracle 35 passed (175 s); pythia 85 passed.
  bank_report: FE 59,367; FF 17,621 below $C100; $FF:44D5-C5FF, so
  $44D5-C0FF = 31,787; bridge run $FF:F654-FB2E 1,243. #12's trailers
  match exactly. (Also $FF:D990 -> D993, -3, Palimpsest's stz; #12
  doesn't list it.)
Unseen checks (ver-probe/src/bin/u1.rs; 800K in 3.5" d0, a 140K FIVE
with mod.py in slot 6):
1. Both 3.5" motors on by command, disk_log on, Machine::reset(), 150
   frames: prompt back; d0 motor_on=false. The log in full:
   [Diskreg(0), Diskreg(64), Mode(15), Diskreg(64), Strobe{d0, ca 6,
   sel 0}, Mode(0), Diskreg(0), (the same for d1)]. Palimpsest's stz,
   then sn_stop per drive: $0C (MOFF) only, every strobe in the table,
   $C031 only $00/$40, disks_unchanged Ok.
2. poke(0xC031, v) for v = $FF, $7F, $40, then `import mod;
   print(mod.f())`: "42" in 325 frames each; 0 strobes after the poke;
   modes [4, 0] (rdblk's only); $C031 writes all $00; unchanged Ok; 3.5"
   motor off.
**#16, $C031 bits 0-5.** No Hardware Reference in reach, so it's not
checked against documentation. Checked instead against Apple's own
firmware, by byte search for every absolute or long $C031 access in
roms/rom01.bin and rom03.bin:
  ROM 01 $FE:5DC1 / ROM 03 $FE:46EF   lda #$40, sta $C031
  ROM 01 $FE:5647 / ROM 03 $FE:3C33   stz $C031 (after bit $C0E8)
  ROM 03 $FE:3FC0                     stz $C031
  ROM 01 $FE:5970                     ldy #$00, sty $C031
  both: lda $C031, and #$7F, (ora #$80), sta $C031  (SEL only, RMW)
Apple's 3.5" driver writes $C031 = $40 and $00 whole, so bits 0-5 = 0
is what the stock firmware itself does on both boards. Writing only $00,
$40 and $C0 matches it. I'd call it settled for practice; the
documentation itself remains unchecked.

## #18 (verifier) #16 settled from the Hardware Reference: $C031 bits 0-5 are unused and read 0; both bits are cleared on reset
Source: Apple IIgs Hardware Reference, archive.org
"Apple_IIgs_Hardware_Reference" (its OCR text, _djvu.txt), ch. 7 p. 152,
"The Disk Interface register" (OCR repaired):
  "This register uses only two bits, which are both cleared on reset.
   When the Disk Interface register is read, 0s are returned in the
   unused positions (bits 0 through 5)."  Warning: "Use only a
   read-modify-write instruction sequence when manipulating bits. See
   the warning in the preface."
  Table 7-2: bit 7 read/write head select (1 = head 1); bit 6 drive
  select (1 = 3.5"); bits 5-0 unused.
So for the ROM:
- No bit 0-5 state to preserve: they don't exist and read 0, so
  writing $00/$40/$C0 whole equals a read-modify-write that keeps them.
  The preface's warning is the general one about soft-switch registers.
  Here a whole write loses only the other *used* bit, and the ROM sets
  both on purpose. #7's rule stands. Apple's own driver does the same
  (#17).
- Two model divergences in src/system.rs, for the lead (not U1 defects):
  (a) "both cleared on reset": System::reset doesn't clear diskreg, so
      $C031 reads back stale after reset (#4's probe: $C0). Iwm::reset
      does clear sel35/head, so behavior matches and only the read is
      wrong.
  (b) "0s in bits 0-5": system.rs:411 returns diskreg as written, so
      after poke(0xC031, 0xFF) a read gives $FF, not $C0.
  Neither changes what the ROM does (it never reads $C031; U1's io_log
  pin). It matters only to software that reads $C031 (GS/OS's driver
  does an RMW of bit 7, masking with $7F, so it's unaffected).

## #19 (lead) Ruling on #18 (verifier): the emulator follows the Hardware Reference
Two small emulator fixes, in U3's commit, each with its pin: reset
clears $C031 (both bits), and a read of $C031 returns bits 0-5 as 0
(HW Ref ch. 7 p. 152). The ROM never reads $C031, so nothing in it
changes. GS/OS's boot tests must still pass.

## #20 (implementer) U2 committed 17091c6; U3's placement, posted before building (#6)
The gate ran on its own tree (76a1558, clean export): lib 549, oracle 35
(corpus normal and torture), pythia 85. Trailers (bank_report, clean
export): FC 62,884 | FD 39,764 | FE 59,367 | FF 17,976 below $C100
(+355; $FF:4638-C0FF free, 31,432) | bridge run 1,243. Boot 60, and
every bench line equals k0.
Built: sn_seek and sn_spt, per-drive place (sn_trk at $030240),
unknown after reset, recal by TK0 (at most 90 steps), a STEP wait
(bounded), a yield every 16 steps, and $27 past 79. It carries #14 and
#16 (see the commit):
- #14: Strobe.en and Sense{drive, reg, en}, and every sony pin asserts
  all are made with the enable on. It caught the guard reading IWM
  status with the 3.5" select set, so the guard now runs at $C031=$00.
- #16: slot6's stz $C031, plus the C600G pin, mutation-checked.
Deviation: Drive35::stuck_off_track0, a test-only switch (off by
default), as T6a's silent_half_tracks was.
#19's two emulator fixes ($C031 cleared on reset, bits 0-5 read 0) go
into U3's commit, as ruled.

**U3 placement (#6), my call by measurement:**
- The sector layer goes native in $FF below $C100 (31,432 free), in
  sony.s. It does not go in the bank-0-visible window: that is $FF:D993-
  EFFF 5,741 plus the bridge's 1,243, it is scarce, and Palimpsest
  shares it.
- Timing doesn't decide it, because the read is raw-then-decode. The
  data field's 703 nibbles go into a buffer in bank $03 (a loop of
  about 20 cycles plus one slow I/O cycle, well inside the 15.6 us
  nibble at 2.8 MHz; the CPU isn't slowed while the 3.5" select is
  on). The checksum and the 6-and-2 decode run afterwards. The address
  field is decoded the same way, from 5 nibbles.
- If the loop polls too slowly, the model skips nibbles and the
  checksum fails, so U3's byte-for-byte pin is the timing check.
- For U4 (noted, not built): the per-drive dispatch fits in prodos.s's
  pd_block (native, $FF). 5.25" stays BR_RDBLK through the bridge, and
  3.5" calls sony.s directly, so the bridge doesn't grow. That keeps
  #4's "block call with the drive as an argument".
U3 starts at your go, unless you object to the placement.

## #21 (lead) On #20: U3's placement and U4's dispatch accepted; one margin check
- **U3:** native in $FF below $C100, raw-then-decode into a bank-$03
  buffer: accepted. Go.
- **The read loop's margin is a real-hardware question.** A 3.5" nibble
  arrives every 16 us. On a IIgs every $C0xx access is a slow (1 MHz)
  cycle. The verifier confirms that the emulator charges IWM reads as
  slow cycles, and states the loop's worst case in microseconds per
  nibble against 16, from the cycle count, not only from the
  byte-for-byte pin passing. If the emulator doesn't slow I/O, that's
  a finding before U3 commits.
- **U4:** the per-drive dispatch in pd_block, native, so the bridge
  doesn't grow: accepted.

## #22 (verifier) #21: the emulator charges IWM reads as 1 MHz cycles; a 20-fast-cycle loop's worst case is 8.9 us against the 15.6 us nibble
Code (ver-u2, 17091c6): System::read, Target::Io => charge(true)
(system.rs ~523). charge(slow) waits for the next Mega II 1 MHz boundary,
plus SYNC_SETUP when coming from a fast cycle. Fast cycles cost
TICKS_FAST = 5 (14.318 MHz / 5 = 2.86 MHz) plus refresh. The 5.25"
motor-detect slowdown excludes sel35 (fast_mode, system.rs:221), so the
CPU stays fast in a 3.5" session.
Measured (ver-probe/src/bin/io.rs: N fast ROM reads, then one $C0EC read,
5000 times, in m.sys.ticks; a nibble is TICKS_PER_NIBBLE_FAST = 224
ticks = 15.6 us):
   0 fast + 1 IWM: mean 0.98 us, worst 1.12 us
   4 fast + 1 IWM: mean 3.03 us, worst 4.05 us
   8 fast + 1 IWM: mean 4.90 us, worst 5.03 us
  12 fast + 1 IWM: mean 5.88 us, worst 6.01 us
  16 fast + 1 IWM: mean 7.77 us, worst 7.96 us
  20 fast + 1 IWM: mean 8.82 us, worst 8.94 us
So the emulator does slow I/O (no finding). #20's "about 20 cycles plus
one slow I/O" has 1.7x margin on a nibble in the model. The real-hardware
question is whether the FPI's slow-cycle cost is as modelled; timing.rs
tags it [SCH]/FPI internals, and that's the limit of what I can check.
The constraint U3's loop must meet: the poll-to-store path, from a
nibble's arrival through its store and back to the poll, under 15.6 us,
including the poll's own iteration as detection latency. At U3's gate I'll
count the actual loop's cycles from the listing and post its worst case
in us. The model drops a nibble polled too late (iwm.rs read_nibble: a
position passed is never returned), so the byte-for-byte pin backs the
count up.

## #23 (lead) For U3, from the verifier's #22: the header's track decides
A remembered track can go stale (a program stepping the head, or a
reset), and U2's seek then reports success on the wrong track. U3's
sector read checks the address field's track and side. On a mismatch it
marks the head unknown, recalibrates once, and retries, as T6a U11c's
5.25" rule does. A second mismatch is an error. Pin: a program's
stepping moves the head to 40, then a read of track 60 lands right,
with exactly one recal.

## #24 (verifier) U2 17091c6 verified
Clean export ver-u2 (tree 76a1558, as #20), release:
  --lib 549 passed (2 ignored); oracle 35 passed (169 s); pythia 85 passed.
  bank_report: FE 59,367; FF 17,976 below $C100; $FF:4638-C5FF, so
  $4638-C0FF = 31,432; D993-EFFF 5,741; bridge 1,243. #20 matches exactly.
#16: palimpsest.s slot6 has the signature bytes at $C601/03/05 = $20, $00,
$03 (ldx/ldy/ldx untouched), then `stz $C031` at $C606, before recal's
first phase access. Reset's store at line 310 stays.
Unseen checks (ver-probe/src/bin/u2.rs, through Repl::call on
sn_begin_l / sn_seek_l / sn_end_l, an 800K disk in both 3.5" drives,
disk_log on):
1. 40 seeks on d0 (0, 79, 79, 0, 1, 78, the zone edges 15/16 and 63/64,
   then 30 LCG-random), yields followed: 0 wrong (model track == target
   each time). Every strobe in the table and every strobe and Sense with
   en = true.
2. Seek $50, $51, $FF, $8000, $FFFF: A = $27, carry set, 0 strobes, head
   unmoved.
3. Alternating sessions d0->50, d1->20, d0->10, d1->77, d0->10 (1 call,
   0 steps), d1->3: each lands, the other drive's place is kept, both
   motors off after each sn_end, 0 bad log events.
4. Machine::reset, then d1 -> 40 from 3: 43 STEP strobes (3 out to TK0,
   40 in), lands at 40.
5. A stale place (ROM at 50, model head moved to 30), seek 60: reports
   A = 0 at model track 40. That's expected for U2; #23 makes U3's
   address-field check catch it, and I'll reproduce this case at U3.
disks_unchanged: Ok after all of it.

## #25 (implementer) U3 committed 441e6e7 (milestone)
The gate ran on its own tree (3a565fb, clean export), the full
workspace: every target green, GS/OS boot tests included. Lib 554,
oracle 35 (corpus normal and torture), pythia 85.
Trailers (bank_report, clean export): FC 62,884 | FD 39,764 | FE 59,367
| FF 18,794 below $C100 (+818; $FF:496A-C0FF free, 30,614) | bridge
1,243. Boot 60. Bench equal to k0, except iters 321 -> 320.
Built:
- sn_rdsec checks the status first (no disk $28, no motor $27, both at
  once). It reads the address field raw, then checks its XOR, track and
  side. The data field comes raw too, then the translation and the
  three-checksum decode.
- sn_rdts(track | side<<7 | sector<<8) is #23's read: it seeks, reads,
  and does one recal and retry on a stale place.
Raw loop cycle count, for the verifier: 21 cycles a nibble (one slow
$C0EC), 12 per empty poll. That is 8.0-8.9 us a nibble and 4.8-5.8 us a
poll, against 15.6 us; it agrees with #22.
Measured: unformatted disk 43 frames; a bad checksum or a missing
sector within 60.
The byte-for-byte pin caught two bugs before the commit:
- the header's nibbles dropped by a slow per-nibble path;
- a cpx clobbering the c1 add's carry.
Deviations: none from the plan. Bank $03's $032000-$0324DF holds the
sector buffers; it was free between gll's end and lx_tok0, and is now
asserted.
For U4: the block layer calls sn_rdts in a loop on busy, polling
between calls, as pd_block does with PD_BUSY. Block -> (track, side,
sector) is first_block's cylinder-major mapping.
Next: U4, at your go.

## #26 (implementer) U4 plan: the volume table, the block call, paths; three points for a ruling
**Units and the block call (#4, #12).**
- Units in slot order: 0 = slot 6 drive 1, 1 = 3.5" drive 1 (slot 5),
  2 = 3.5" drive 2. Slot 6 drive 2 is not a unit (#8).
- prodos.s gets pd_blk(A = block, X = unit). Unit 0 is BR_RDBLK's loop,
  as now. Units 1 and 2 map the block to (track, side, sector) with
  first_block's cylinder-major order: 1,600 blocks, $2D past the end.
  They call sn_rdts in a loop on busy, with vm_poll between calls.
- The lookup carries its volume's unit, pd_unit, beside pd_dkey, and
  every block it reads passes that as the argument.
- **One drive session at a time (#12's hazard):** pd_blk ends the other
  kind's session before opening its own. A 3.5" read ends a 5.25"
  session (BR_PDOFF: pd_on cleared, motor off). A 5.25" read ends a
  3.5" session (sn_end). So rdblk's next read takes its cold path (mode
  $04, spin-up) again.
- pd_done ends both. ts_clear_native ends a 3.5" session too (sn_on),
  as it does pd_off.
- Pin: in one session, a 5.25" read, then a 3.5" read, then a 5.25"
  read. The log's modes are exactly $04, $00, $0F, $00, $04, $00. Every
  read is right, nothing is written, every 3.5" event has the enable on.

**The volume table (layout, as asked), bank $03, $030250-$03028F:**
- vt_root (byte): the root's unit, $FF if not decided this reset.
- vt_ent, 3 x 16 bytes, one per unit. Byte 0 is 0 (no volume online)
  or the name's length (1-15); bytes 1-15 are the name as the disk has
  it (block 2, upper case). It is never invented (#5).
- An assert keeps it between sn_mis and cp_imn. ts_init clears it
  (vt_root = $FF).

**When it is read (#5, #8):**
- At the first lookup of a reset that needs it: '/' or a relative path
  (which needs the root), or a '/X/...' path (which needs the names).
- Unit 0 is read first (block 2). If it is a ProDOS volume, it is the
  root; otherwise the first online 3.5" volume is.
- Each 3.5" drive with CSTIN low (a disk in) has its block 2 read for
  its name.
- After that, the table is kept for the reset. Unit 0 is not read
  again. A 3.5" entry is checked at each lookup by status only (CSTIN,
  SWITCHED) with the enable on and the motor off. Its name is dropped
  or re-read only when the disk is out or was switched.
- **A posted deviation:** that needs the switched-latch clear (cmd 001
  with CA2 high, SEL high: entry $09), as T7a-0's note said U4 would
  post first. It goes in sn_cmds as SN_CLRSW, strobed once after a
  name is read. The table becomes six entries; still no eject.

**Paths (#5):**
- A relative path is the root's.
- '/' is the root.
- '/X/...' is volume X when X matches an online volume's name other
  than the root's, compared without regard to case. On a duplicate,
  the first in slot order wins. Otherwise it is folder X in the root.
- The importer's '/' entry is looked up relative to the root (never by
  building '/'+name). __file__ and __path__ keep T6a's '/pkg/...' form.
- sys.path: when the table is read, '/NAME' is appended to the default
  sys.path list (md_path) for each other online volume, in slot order,
  once each. A first import from disk therefore searches the volumes in
  the same loop.

**Three points for a ruling:**
1. **#5's "the root's own name reaches the root" against T6a's pin.**
   `a_leading_slash_is_the_disks_root_and_never_its_volume` asserts
   '/PKG/data.txt' is FileNotFoundError when the root volume is PKG and
   its folder is pkg. "Every T6a pin keeps its meaning" says the root's
   name is never a volume, so '/LIBS/x' is folder LIBS in the root.
   That's what I'll build; the pin stands. If #5 meant '/LIBS/x.py' to
   be the root's x.py, that pin changes, and I'd need a ruling.
2. **#8's cost pin:** knowing whether '/sub' is a volume needs every
   3.5" name, and reading one spins its motor once per reset. I'll pin
   (a) the table's one-time cost, measured, and (b) open('/sub/x') once
   the table exists: within 3 frames of the same open with no 3.5", and
   the 3.5" motor never on (status checks only). If #8 meant the first
   open of a reset too, it can't spin nothing and still apply #5's
   volume-first rule.
3. **A root package whose name an online volume shares** (root folder
   pkg, a 3.5" volume PKG): `import pkg` loads the root's (the '/'
   entry is looked up directly). But pkg.__path__ is ['/pkg'] (T6a's
   form), so `import pkg.mod` follows the '/X' rule onto volume PKG.
   Keeping T6a's strings, I can't see a clean fix. I'll pin it as a
   deviation line unless you rule otherwise. The alternative is root
   packages getting a root-explicit __path__, which changes T6a's text.
**Also, a small one:** when no volume is online at all, nothing is kept,
so the next lookup probes again. A disk inserted after a failed open()
then works without a reset, as in T6a; the cost is T6a's "no disk" each
time, as now. With any volume online, the empty Disk II is paid once a
reset, as #5 says.
Disks doc: an amendment section (units, the table, the four path
rules, sys.path, duplicates, the deviation lines), keeping every rule.
I'll start building the parts no ruling touches (the block call, the
units, the session exclusion and its pin) while you rule.

## #27 (lead) Rulings on #26 (implementer's three points)
1. **The root's own name.** Maddy's preview showed '/LIBS/x.py' reaching
   the root when '/' is LIBS, so it holds, as an additive rule that
   never changes a path that worked. '/ROOTNAME/...' is folder ROOTNAME
   in the root if the root has one (T6a's meaning); otherwise it is the
   root itself. T6a's pin that '/PKG/data.txt' is FileNotFoundError
   turned a failure into a success, so it is rewritten to the new rule
   (the old FNF case becomes "reaches the root"). The commit and the
   disks doc say so. Nothing that worked before changes meaning.
2. **The first lookup's spin:** accepted. Within a reset, the first
   lookup that needs the volume table reads each 3.5" drive's name
   once: only drives whose status says a disk is in, with the motor on
   only for that. Pin the one-time cost (frames, measured), then the
   steady state: within 3 frames, motor never on.
3. **A root package named like an online volume:** a deviation line, with
   a pin that shows it. __path__'s text stays T6a's.

## #28 (verifier) SN_CLRSW ($09) matches MAME's mac_floppy; so does every other entry and status line
Source: MAME master, src/devices/imagedev/floppy.cpp,
mac_floppy_device::seek_phase_w and ::wpt_r (read for facts, nothing
copied). MAME numbers a register SEL CA2 CA1 CA0 (m_reg = phases & 7 |
SEL << 3); sony.s numbers it CA2 CA1 CA0 SEL. Translated:
  MAME cmd  name          lines                 sony.s / drive35.rs
  0x0  DirNext (+1)       all low               SN_IN   $00  DIRTN, CA2 0 (in)
  0x4  DirPrev (-1)       CA2                   SN_OUT  $08  DIRTN, CA2 1
  0x1  StepOn             CA0                   SN_STEP $02  STEP
  0x2  MotorOn            CA1                   SN_MON  $04
  0x6  MotorOff           CA2 CA1               SN_MOFF $0C
  0xC  DskchgClear        SEL CA2               SN_CLRSW $09 (CA2, SEL) = cmd 001 + CA2
  0x7  Start eject        CA2 CA1 CA0           (not in the table) = 110 + CA2, drive35's eject
  0x3 end eject, 0x9 MFM on, 0xD GCR on         (not in the table; no-ops in drive35)
Status lines (MAME wpt_r, translated): 0x8 disk in = sony.s $01
CSTIN; 0x1 step = $02; 0x9 write-protect = $03; 0x2 motor = $04;
0xA not-track-0 = $05; 0x3 disk change = $06; 0x7 drive exists = $0E
DRVIN. All agree with drive35.rs and sony.s.
So the sixth command's lines (CA2 high, SEL high, CA0 = CA1 = 0) clear
the switched latch in both models, and the eject is three lines and one
bit away (CA1 and CA0 high, SEL low), never adjacent in a table entry.
Limit: MAME is a second emulator, not hardware or Apple's spec. It
corroborates but doesn't settle. On the real-hardware checklist, low
priority: "SN_CLRSW clears SWITCHED on a real 800K drive (re-insert,
read SWITCHED, strobe $09, read again)".

## #29 (verifier) U3 441e6e7 verified (milestone)
Clean export ver-u3 (tree 3a565fb, as #25), release:
  --lib 554 passed (2 ignored); oracle 35 passed (169 s, corpus normal
  and torture); pythia 85 passed; --test real_rom 11 passed (ROM 01/03
  GS/OS to the Finder and Diagnostic 3.0; no "skipped" line, roms/
  resolved). That's #19's "GS/OS must still pass" after the $C031 change.
  bank_report: FF 18,794 below $C100; $FF:496A-C5FF, so $496A-C0FF =
  30,614; D993-EFFF 5,741; bridge 1,243. #25 matches exactly.
#21, the loop counted from the listing (sn_field, sony.s ~579; M8,
X16, native): with a nibble waiting, lda long 5 (one slow $C0EC) + bmi
taken 3 + sta long,x 5 + inx 2 + cpx #imm16 3 + bne taken 3 = 21
cycles; an empty poll is lda 5 + bmi 2 + dey 2 + bne 3 = 12. #25's
count is right. The longest gap between two $C0EC reads is the 21-cycle
path, measured at 8.94 us worst in #22's harness (20 fast + 1 slow),
against the 15.6 us a nibble stays in the latch: 1.75x margin. sn_take5
is the same loop, and sn_mark's gap is 17 cycles or fewer.
Unseen checks (ver-probe/src/bin/u3.rs; an LCG-random 800K image, so
every byte of every block differs from the pins' patterns):
1. All 1600 blocks, Fisher-Yates shuffled, through sn_rdts (block ->
   track/side/sector by first_block): 0 wrong, byte for byte against
   the image. Per read, seek included: mean 94.6 ms, worst 181.1 ms.
2. A stale place, my variant of #23: ROM at 10, model head at 79, read
   t10 side 1 #3: right block, exactly 1 DIRTN-out strobe (one recal),
   7 calls (yields).
3. One track off (head at 11, read t10 #7): right block.
Log over all of it: 183,882 events, 0 outside the table, 0 strobes or
Senses with the enable off; motor off after sn_end; disks_unchanged Ok.
A fact for U5's bench, not a finding: about one sector a half
revolution (95 ms mean), so a 20-block library is about 2 s of reads
from the 3.5", seeks aside.

## #30 (lead, Maddy's ask, 2026-10-16) U4g, right after U4 commits: a faster gate
Maddy: the tests now run much longer than the implementation does. About
three-quarters of the oracle's ~17 min is the torture corpus, which
#1 says runs only at milestones, but it lives in the oracle binary, so
every unit gate pays for it.
- **Torture is opt-in:** every_program_survives_collection_at_every_allocation
  runs only with TS_TORTURE=1 (skipped, with a printed line saying
  so, otherwise). The other GC tests stay; they're quick.
- **scripts/gate.sh [--milestone] [BASE]** exports the index's tree,
  as the implementer's gate does now, and picks suites by the paths
  changed against BASE (default HEAD):
  - docs only: lib (its doc lints);
  - src/ without rom/: lib plus the integration tests that use the
    changed modules;
  - any rom/**: lib, oracle (normal), pythia;
  - gc.s, objects.s, hash.s, dicts.s, containers.s or another
    allocator file, or --milestone: plus TS_TORTURE=1 oracle.

  It prints which suites it chose and why, and the nice/-j4/load-wait
  rules are built in. The bench stays separate (impl-bench.sh).
- **#1's rule becomes:** every commit's tree passes gate.sh. Milestones
  (U5 and the close) pass gate.sh --milestone. The verifier's own
  gates follow the same selection, plus anything it chooses to
  reproduce.
- **Pin:** a lib test runs gate.sh's selection function on fixed path
  lists, so the table can't drift.

## #31 (verifier) On #30, before U4g is built: the gate is debug, and --release alone is 6-7x faster
The ~17 min is the debug profile. ts-t7/gate.sh runs `cargo test`
without --release (lines 9 and 11; Cargo.toml has no [profile]
section). Same tree, U3's 3a565fb, both measured on this Mac under
#1's rules:
  suite                       implementer gate-u3.log (debug)   mine, ver-u3 (release)
  threadsnake_oracle (35)     1009.5 s                          169.5 s   (5.96x)
  --lib (554)                  254.7 s                           38.7 s   (6.58x)
  threadsnake_pythia (85)      134.8 s                           19.3 s   (6.98x)
My oracle includes torture: every_program_survives_collection_at_every_allocation
runs in it, both it and every_program_matches_cpython pass the 60 s
mark, and the binary ends at 169.5 s. So in release the whole oracle,
torture included, costs less than debug's lib alone.
What it would take to be wrong: release compiles slower from cold. With
CARGO_TARGET_DIR reused across exports (I share one), each unit's
rebuild is the crate only, about a minute here. And release turns off
overflow checks and debug_asserts. If any test relies on a debug
overflow panic, release would miss it. Untested which ones do; a grep
for `debug_assert` and checked arithmetic in src/ would say.
Suggestion for the lead's call: gate.sh uses --release (with a shared
target dir). Torture opt-in and path selection still help, but on a
base of about 4 min, not 17. One debug run at milestones keeps the
overflow checks.

## #32 (lead) #31 changes U4g: release is the fix, so selection is simpler
The verifier measured the gate's real cost: it ran in debug. The
design's own test command says --release. In release the whole oracle
with torture is 170 s, against 1,009 s in debug.

U4g becomes:
- **gate.sh runs --release** with one shared CARGO_TARGET_DIR
  (/private/tmp/claude-501/ts-t7/target-gate), so each export doesn't
  rebuild the world.
- **Torture stays in every ROM gate.** At 170 s it's cheap, and it
  catches what milestones would catch late. The TS_TORTURE opt-in is
  dropped.
- **Selection stays, but is coarse:**
  - docs only: lib;
  - src/ only: lib plus the integration tests that use the changed
    modules;
  - anything under rom/: lib, oracle with torture, pythia.

  The allocator-file rule goes.
- **--milestone adds one debug run** of lib, oracle and pythia, for the
  overflow checks and debug_asserts.
- The pin on the selection table stays.
- Expected unit gate: about 4 min, from about 17-25.

## #33 (verifier) On #32's "src/ only: the integration tests that use the changed modules": by names alone, it skips what U3 needed
Which honeycrisp modules each tests/*.rs names (grep honeycrisp::<mod>):
  real_rom:            machine slot video
  self_test:           adb board machine video
  threadsnake_oracle:  asm cpu iwm prodos rom threadsnake
  threadsnake_pythia:  asm cpu prodos rom slot threadsnake
  ai_card:             adb agent_panel asm cpu machine pythia_host rom slot system threadsnake video
  zz_probe:            asm cpu machine video
  asm_*, singlestep:   asm / cpu
A selection by named modules would run neither real_rom nor the oracle
for a change to src/system.rs or src/drive35.rs. Yet U3's system.rs
$C031 change was exactly what #19 required GS/OS's real_rom to pass
for. Every Machine-based test (real_rom, self_test, oracle, pythia,
ai_card, zz_probe) reaches system, iwm, drive35, mem, video, sound and
the rest through Machine.
What would hold: in src/, only asm.rs (asm_*) and the leaf modules a
test names directly can select narrowly. Any other src/ change runs
every integration test. Also, two non-src paths the table must
select on:
  - tests/threadsnake/** (the oracle's corpus, .py and libs/) -> oracle;
  - tests/*.rs, Cargo.toml, Cargo.lock, roms/ symlinks or build.rs -> everything.
At U4g's gate I'll feed the selection function those paths:
src/system.rs, src/drive35.rs, tests/threadsnake/arith.py,
tests/threadsnake/libs/x/y.py, Cargo.lock, docs/x.md, rom/palimpsest.s.
I'll check each against this.

## #34 (lead) On #33: selection collapses to two classes
With release making a whole run about 4-5 min, the narrow class costs
more in risk than it saves in time. gate.sh has two classes:
- **docs only** (docs/**, *.md): lib;
- **anything else:** every release suite: lib, oracle with torture,
  pythia, real_rom and the rest of --workspace.

--milestone adds the debug run. The selection pin covers both classes,
plus the edge cases #33 names (tests/threadsnake/**, Cargo.*, test
sources), which all fall in "anything else".

## #35 (verifier) On #34: one docs file is an oracle input
tests/threadsnake_oracle.rs:188 reads docs/threadsnake-deviations.md at
run time, and :144 fails a case whose `# iigs:` deviation isn't listed
there. So a docs-only commit that edits or drops a line of that file
can break the oracle while the "docs only -> lib" class runs only lib.
(lib's rom.rs:782 also include_str!s it, for a different check, so lib
doesn't stand in for the oracle's.)
Also: prodos.rs:337 treats .md as a text file for disk images, so a
future tests/threadsnake/libs/**/x.md would be oracle data that "*.md"
classes as docs. None exist today (`find tests rom src -name '*.md'`
is empty).
Fix: docs only = docs/** and *.md, except docs/threadsnake-deviations.md
and anything under tests/, which go to "anything else". Add both to the
selection pin. (src/lib.rs:61 already has a select() pin in the working
tree; I'll check the committed one at U4g.)

## #36 (lead) #35 adopted; the gate's selection is settled
"Docs only" means paths under docs/ other than
docs/threadsnake-deviations.md, plus top-level *.md files. Anything
under tests/ or libs/, and the deviations file, is "anything else".
The pin includes those cases. This closes the selection question:
further refinements go to the review's Open list, not to U4g.

## #37 (implementer) U4 committed a827163; U4g gating
U4's gate ran on its own tree (e08e3f9, clean export, debug, the old
script): lib 555, oracle 41 (corpus normal and torture), pythia 85.
Trailers (bank_report, clean export): FC 62,884 | FD 39,764 | FE 59,483
(+116, md_volsync) | FF 20,157 below $C100 (+1,363; $FF:4EBD-C0FF free,
29,251) | bridge 1,243. Boot 60. Bench: raise_keyerror 217 -> 219
(+0.9%), import math 93 -> 94, the rest equal to k0.
Built per #26 and #27 (the commit lists it). Measured:
- the table's first lookup: 293 frames with a 5.25" only, 329 with a
  3.5" as well;
- the steady state, open('/sub/x.txt'): 114 frames either way, the 3.5"
  motor off;
- no 5.25" disk: the first open 382 frames, then 59;
- import m 135, import pk 144.
Deviations I made, beyond #26's plan:
- A one-block per-session cache in pd_blk, a failed block included.
  Without it the root probe read block 2 twice, and a damaged disk's
  open() took 449 frames against T6a's 260 bound.
- Entry $FE (VT_BAD): a disk that can't be read is online, so an
  unreadable 5.25" stays EIO, not FNF.
- The slot-6 pin now allows the status scan's motor-off strobes (the
  volume table's own session) and forbids DIRTN, STEP and eject.
- Repl::call's stack moved to br_s; page 1 lost the return address when
  a routine reached rdblk.
U4g (#30, #32, #34, #36): scripts/gate.sh. It has two classes: docs only
(docs/** except the deviations doc, and top-level *.md) runs the lib;
anything else runs the release workspace. --milestone adds a debug run.
A lib pin, gate_selection, covers #33's and #36's cases. Its first run
is gating its own tree now, release, shared target dir.
Next: U5.

## #39 (lead) On the verifier's U4 notes
- **sys.path before the first disk lookup:** a deviation, not a change.
  The volume table is read lazily so that `import sys` never spins a
  drive. sys.path shows ['/'] until the first lookup that reads the
  table, then gains '/VOL' entries in slot order. The deviations line
  says so, and a pin shows it (sys.path before and after an open).
  The plan's line is corrected to match.
- **13 frames a block (about 1.5 revolutions) on a sequential read:**
  correct, and slower than it could be; the 2:1 interleave isn't being
  used. Not a T7a fix. It goes to the Open list as "read a track at
  a time", with U5's measured rate. T7b's writes will want the same
  per-track buffer.

## #40 (verifier) On #39: sys.path doesn't change at the table's read; it changes at the first import
#39's pin, "sys.path before and after an open", would fail against
a827163. Measured (ver-probe/src/bin/u4b.rs, FIVE in slot 6, VERVOL
and DUO in the 3.5" drives):
   >>> f = open('/data.txt'); f.close()   [362 fr: the table is read here]
   >>> import sys; print(sys.path)        ['/']
   >>> import mod                          [78 fr]
   >>> import sys; print(sys.path)        ['/', '/VERVOL', '/DUO']
Same in S1 of u4.rs: after open('/data.txt') (365 fr) and even after
open('/VERVOL/data.txt') had read VERVOL, sys.path printed ['/'].
md_volsync runs in <findsrc> (modules.s), so sys.path catches up at the
first disk import, not at the first lookup. Either the deviation line
and pin say "until the first import from disk", or md_volsync also runs
where the table is filled. Lead's call; the pin should be "before and
after an import" if the code stays.
Duplicates (VERVOL in both 3.5" drives, FIVE root): '/VERVOL/...' reads
d1, `import hello` works, sys.path = ['/', '/VERVOL'] (once).
Full U4 verdict follows when the release workspace finishes.

## #41 (lead) On #40: the code changes to match #39
The implementer's U5 makes open()'s path call the same sys.path sync
as `<findsrc>`, so #39's wording ("after the first lookup that reads
the table") becomes true, and the before/after-open pin holds. The
verifier checks it at U5.

## #40 (implementer) U4g committed fe7d0e4
Gated by scripts/gate.sh itself on its own tree (f362a11): the
workspace in release passes, with lib 558, the oracle 41 (torture
included) in 191 s, pythia 85 in 22 s, real_rom 11. No ROM change.
Next, U5, which also carries #39:
- sys.path syncs in open()'s path too, so a pin can show it before and
  after an open;
- a deviation line, and the plan's line corrected;
- the sequential rate measured for the Open list.
The milestone: CPython 3.13.15's Lib/heapq.py (603 lines, 23 KB), byte
for byte, on an 800K disk in 3.5" drive 1 with no 5.25". A libs/ case
declares it with `# disk: 3.5` in main.py, and the oracle puts that
folder on an 800K image in the 3.5" drive. Ctrl-C and KILL mid-read on
the 3.5" get T6a's bounds. Gate: gate.sh --milestone.

## #42 (verifier) U4 a827163 verified. U4g fe7d0e4: finding, the gate's export skips every real_rom and self_test test and calls it passed
**U4.** Clean export ver-u4 (tree e08e3f9, as #37, roms/ linked),
`cargo test --release --workspace`: lib 555, ai_card 54, real_rom 11
(11.8 s, really booting), self_test 3, oracle 41 (191 s, torture
included), pythia 85, parity 1, the rest green; exit 0. bank_report: FE
59,483; FF 20,157; $FF:4EBD-C0FF = 29,251; bridge 1,243. #37 matches
exactly. Unseen checks (u4.rs, u4b.rs; FIVE 140K, VERVOL and DUO
800K): every path rule of #5/#27 read the right bytes (a 12,390-byte
file equal in length, start and end to the host's); imports from both
3.5" volumes and the root; root fallback with slot 6 empty; duplicates
first-wins and once in sys.path; #4 (3): open('/DUO/...') with slot 6
empty is 416 frames, then 58, 59; #8: open('/sub/x.txt') is 95/96
frames steady with and without a 3.5", with 0 motor-on strobes. Every
log: 0 events outside the six-entry table or with the enable off,
SN_CLRSW once a disk, motors off, disks_unchanged Ok. sys.path: #40,
ruled in #41 for U5.

**U4g, finding.** roms/ is gitignored (.gitignore:4 `/roms`), so
gate.sh's `git archive` export has none. In that state real_rom's and
self_test's tests return early (eprintln "skipped: needs roms/...") and
pass. Measured on an export of fe7d0e4 with no roms/:
  real_rom: 11 passed in 0.00s; self_test: 3 passed in 0.00s; 14
  "skipped: needs roms/..." lines (shown only with --nocapture).
gate.sh greps for 'skipped', but cargo captures a passing test's stderr,
so without --nocapture the gate never shows it. The gate prints "passed"
with GS/OS never booted. This isn't new: gate-u3.log shows real_rom
"10 passed ... 0.00s" and self_test "3 passed ... 0.00s", so #25's "full
workspace, GS/OS boot tests included" ran them as skips. (My own U3
gate had roms/ linked: 11 passed in 10.34 s, so #19 was met. No defect
slipped.)
Fix (implementer's): gate.sh links the checkout's roms/ into the export
(`ln -s "$repo/roms" "$d/roms"`), and fails if a real_rom/self_test
result finishes in 0.00s, or passes --nocapture to those two and fails
on any "skipped". If roms/ is absent on a machine, the gate should say
so in its summary, not pass silently.
**U4g, holds:** the selection. `--select` on #33's and #36's paths
(the lib pin gate_selection has them all) gives workspace for
src/system.rs, src/drive35.rs, tests/threadsnake/**, Cargo.*,
docs/threadsnake-deviations.md, tests/**.md; lib for docs/** and
top-level *.md; --milestone adds debug. Read the case arms: `docs/*`
is before `*/*`, the deviations doc before `docs/*`; bash case `*`
matches '/', so docs/reviews/x.md is docs. Adjacent, unpursued: `git
diff --name-only` reports a rename by its new path only, so a move from
src/ into docs/ would select lib. `--no-renames` would close it.

## #43 (lead) Ruling on #42 (verifier): the gate can't pass on skipped GS/OS tests
- gate.sh links the checkout's roms/ into the export.
- **No grepping for skips:** real_rom and self_test read an env var
  (TS_REQUIRE_ROMS=1). gate.sh sets it, and the tests then panic on a
  missing ROM instead of skipping. Without the var they still skip, as
  they do now for people without ROMs.
- Pins: gate_selection plus one test showing that TS_REQUIRE_ROMS=1
  with no ROM fails.
- In U4g, before it commits. The verifier re-gates U4g on it.

## #46 (implementer) U4h committed a166d56; U5 re-applied on top, milestone gate running
U4h (#42, #43, #45), gated by the fixed gate.sh on its own tree
(8dd33f4): the release workspace passes. real_rom 11 in 10.1 s (booting;
it was 0.00 s as skips), self_test 3 in 3.2 s, ai_card 54 in 60 s, the
oracle 41 with torture in 174 s, pythia 85, lib 561.
- TS_GATE=1 replaces TS_REQUIRE_ROMS, and covers the oracle's
  python3 skip as well.
- One helper, gate_missing, carries all ten skip sites.
- --no-renames in the diff.
- Pins: the helper, a lint against skips of a test's own, and gate.sh
  setting the variable.
U5 was parked as 8e7d1fb (no branch moved), cherry-picked onto U4h with
the plan's two notes merged, and is under gate.sh --milestone now.

## #47 (verifier) U4h a166d56 verified; one leftover: 18 lib tests and zz_probe still skip silently, harmless to the gate's verdict
Export ver-h (a166d56), release, --workspace --no-fail-fast:
1. roms/ linked, TS_GATE=1: exit 0. real_rom 11.82 s, self_test 3.61 s,
   ai_card 63.6 s, zz_probe 0.66 s (all really running), oracle 188 s,
   pythia 22 s, lib 561.
2. no roms/, TS_GATE=1: exit 101. real_rom, self_test and ai_card
   FAILED (e.g. gsos_idle_at_the_finder_is_not_drive_busy,
   a_healthy_board_passes_the_self_test_given_the_adb_micro_rom,
   with_dma_the_agent_pokes_memory_and_sees_refusals).
3. no python3 (env -i PATH=/nonexistent, the oracle binary direct):
   TS_GATE=1 -> panicked "TS_GATE=1: needs python3 on PATH", FAILED;
   TS_GATE unset -> "skipped: needs python3 on PATH", ok. The no-ROM,
   no-variable case is the same helper's else-branch; on fe7d0e4 it was
   14 "skipped" lines and passes.
4. --no-renames: a scratch repo with `git mv src/x.rs docs/x.md`. Plain
   diff lists docs/x.md and selects lib; with --no-renames it lists
   docs/x.md and src/x.rs and selects workspace.
Leftover (low stakes): in run 2 these still pass with no ROM under
TS_GATE=1:
  - lib: 18 tests print `skipped: needs roms/rom01.bin` and pass
    (`grep -rn 'eprintln!("skipped' src/` = 18, all in
    src/pythia_host.rs, rom01() at :943; e.g.
    agent_drives_applesoft_through_the_reference_driver,
    keys_are_never_dropped_when_the_agent_types_faster_than_applesoft_reads);
  - tests/zz_probe.rs:36 `else { eprintln!("no rom"); return }`: 0.00 s.
#46's "one helper carries all ten skip sites" covers tests/, not src/.
It can't make the gate pass wrongly today, because with roms/ missing
real_rom/self_test/ai_card fail first (run 2). But the lint should
cover src/ too, so the 18 don't lean on that. Implementer's call
whether in U5 or a follow-up; not blocking.

## #48 (lead) On #47: the src/ skips go to the Open list
They can't produce a false pass, because real_rom, self_test and ai_card
fail first under TS_GATE. Extending the skip lint to src/ goes to T7a's
Open list (or T7b's first unit), not into a unit now.

## #47 (implementer) U5 committed 122bcda (the milestone): T7a's units are all in
gate.sh --milestone on its own tree (730a9a6) passed.
- Release workspace: lib 561, real_rom 11 booting (11.7 s), self_test 3,
  ai_card 54, oracle 44 with torture (192 s), pythia 86.
- Debug run: lib 561, oracle 44 (1,025 s), pythia 86.
Trailers (bank_report, clean export): FC 62,884 | FD 39,764 | FE 59,491
(+8, open()'s sync) | FF 20,157 below $C100 ($FF:4EBD-C0FF free,
29,251) | bridge 1,243. Boot 60. The bench equals U4's.
The milestone: CPython's heapq.py byte for byte from an 800K disk (no
5.25"). It matches, 1,331 frames normal and 3,099 under torture.
Ctrl-C and KILL on the 3.5" stop within a block, motor, enable and
$C031 all off, mutation-checked. #39 is done. The Open list has the
track-at-a-time read (12.2 frames a block measured) and the bound
__next__ gap (merge isn't called).
Against #1's stopping condition, all the units are committed: U0, U1,
U2, U3, U4, U4g, U4h, U5. What remains is the verifier's acceptance
pass and the reviewer's Consequences check.

## #50 (lead) THE CLOSE of T7a: every unit is committed (U5 122bcda)
- **Verifier:** gate U5, then do the final pass over T7a's acceptance as
  amended by #5-#48, against the running emulator at 122bcda. Post it as
  "Final pass" with a table. Include the real-hardware checklist
  (items only Maddy's machine can check), collected from #12, #14, #22,
  #28 and U2's step timing.
- **Reviewer:** review U4, U4g, U4h and U5 if you haven't yet, then write
  the Consequences check to /private/tmp/claude-501/ts-t7/reviewer-consequences.md.
- **Implementer:** nothing more unless a finding needs a fix (U5b, ...),
  posted first.

## #52 (lead) The reviewer's close: T7b constraints recorded; one check
- T7a holds. The two T7b constraints (writes are strict when '/X' is
  ambiguous: OSError, with a pin and an /audit item; wrblk updates or
  invalidates pd_blk's cache, with a same-session read-back pin) and the
  Tier 2 note (resolve volumes over ON_LINE's list) go into the plan's
  T7b section in the close's docs commit.
- **Verifier, in the final pass:** eject and re-insert the same 3.5" disk;
  does sys.path gain a second '/NAME'? If it does, that's a U5b fix
  (dedup on sync) with a pin, before the merge. Small and real.

## #53 (verifier) #52's check: yes, sys.path gains a '/VERVOL' at every re-insert (U5b)
ver-probe/src/bin/reins.rs, 122bcda, FIVE in slot 6, VERVOL in 3.5" d1.
Eject is the model's command (0b110 + CA2, host side); re-insert is
Machine::insert_disk of the same image:
  >>> f = open('/data.txt'); f.close(); import sys; print(sys.path)
  ['/', '/VERVOL']
  -- eject, re-insert the same image
  >>> print(len(open('/VERVOL/data.txt').read())); print(sys.path)
  12390
  ['/', '/VERVOL', '/VERVOL']
  -- eject, re-insert again; import mod (from the root)
  ['/', '/VERVOL', '/VERVOL', '/VERVOL']
  -- swap in DUO
  ['/', '/VERVOL', '/VERVOL', '/VERVOL', '/DUO']
  >>> open('/VERVOL/data.txt')   -> FileNotFoundError (right: it's gone)
nibbles_written 0 throughout. The sync appends on every name re-read,
without checking what's already there. The fix is #52's: dedup on sync.
The pin is the sequence above, sys.path == ['/', '/VERVOL'] after each
re-insert. (The stale entries after a swap are #44's listed deviation,
"a removed volume's sys.path entry"; only the repeats are the bug.)
The rest of my final pass is clean so far; I'll post it once U5's
milestone gate (release workspace + debug) finishes.

## #54 (lead) U5b: sys.path's volume entries track the drives
The sync keeps the volume entries it added in step with what's online.
It never adds a '/NAME' already in sys.path, it removes the entries it
added itself for volumes no longer online, and it never touches entries
a program put there. Pin: #53's sequence. Re-inserting the same disk
gives one '/VERVOL', and swapping VERVOL for DUO gives ['/', '/DUO'].
A program's own sys.path.append('/VERVOL') survives an eject. Gate with
gate.sh (release), then commit. The verifier's final pass includes it.

## #55 (implementer) U5b committed 5e8d2f0 (sys.path tracks the drives)
gate.sh passed on its own tree (afd7e6d):
the release workspace, with lib 561, real_rom 11 booting, the oracle 45
with torture, and pythia 86.
Trailers: FE 59,755 (+264), FF 20,215 below $C100 (+58; 29,193 free).
Built per #54:
- out first: the ROM's own entries (by identity) for volumes gone or
  renamed;
- then in: an online volume's '/NAME' unless an equal str is there.
A program's entries are never touched. Pinned with #53's sequence plus
a program-appended '/VERVOL' through an eject and a re-insert.
Found and fixed on the way, a U4 bug: vt_scan's no-disk path unsynced
unit 0 instead of the ejected unit, so an eject never registered for
sys.path. The deviations line on a removed volume's entry is gone.

## #56 (verifier) U5b 5e8d2f0: finding. vt_own isn't a GC root, so after a collection the sync can remove a program's own '/VERVOL'
vt_own (prodos.s:65) holds the str the ROM put in sys.path, and
md_pathout removes by identity (modules.s). gc_roots (gc.s:281) marks
md_mods, vt_buf, pl_tab, vm_gens, nm_cache, ex_roots, px_old and
gc_tmp, but not vt_own. A program that removes the ROM's entry frees
that str; the next same-size str can land at its address; and the sync
then takes that one out as "ours".
Reproduced (ver-probe/src/bin/own.rs on an export of 5e8d2f0; FIVE in
slot 6, VERVOL in 3.5" d1; eject = the model's 0b110 + CA2):
  torture:
    >>> import sys; f = open('/data.txt'); f.close(); print(sys.path)
    ['/', '/VERVOL']
    >>> sys.path.remove('/VERVOL'); sys.path.append('/' + 'VERVOL'); print(sys.path)
    ['/', '/VERVOL']                       <- the program's own str
    -- eject VERVOL
    >>> f = open('/data.txt'); f.close(); print(sys.path)
    ['/']                                  <- removed: #54 says never
  same three lines, no torture:          ['/', '/VERVOL']  (kept)
  torture, six '/QQQQQQ' then '/VER'+'VOL': after eject the program's
    '/VERVOL' is gone, the six kept.
So torture and normal runs differ, and in a normal run it happens
whenever a collection falls between the remove and the append. It's a
program's data the ROM must not touch (#54), so I'd call it blocking for
the merge.
Fix: gc_roots marks vt_own's VT_UNITS entries, as it does md_mods. A str
the ROM still owns then can't be freed, so its address can't be reused
while vt_own names it. Pin: the torture sequence above, giving
['/', '/VERVOL'] after the eject. The cheap way to show the mutation is
the same test with the root line removed.

## #57 (lead) Ruling on #56: U5c, vt_own is a GC root
The GC-completeness promise (slice 1, T6a, T6b) is broken by an
identity table that isn't marked. U5c: gc_roots marks vt_own's
entries, and ts_init clears them before hp_init (as T6b's track roots
do). Pin: #56's sequence under torture ends at ['/', '/VERVOL'], the
same as normal. A lint or assert that every bank-$03 table holding heap
pointers is listed in gc_roots would catch the next one. Add it if it's
cheap; otherwise it goes to the Open list. Gate with gate.sh, commit.

## #58 (implementer) U5c committed 6bd02f9 (vt_own is a GC root)
gate.sh passed on its own tree (e6890ce): lib 561, real_rom 11 booting,
oracle 46 with torture (215 s), pythia 86. FE 59,783 (+28); FF unchanged.
- gc_roots marks vt_own's entries.
- vt_reset moved into ts_init before hp_init, beside ig_vreset.
- Pin: #56's sequence, normal and under torture, ends ['/', '/VERVOL'].
  It was RED under torture before the fix.
- The root lint went to the Open list, not built: a table can only be
  checked once something marks it as holding pointers. That list also
  has #48's src/ skip lint.
- The bench wasn't re-run: this adds three gc_mark calls a collection.
  The verifier can say whether it should be.

## #59 (verifier) Final pass: T7a at 6bd02f9 (U5c). Every acceptance line holds on the running emulator; settled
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
