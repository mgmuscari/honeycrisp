# Review: Threadsnake T6a (modules and the disk)

Design: `docs/design/threadsnake-tier1.md`: the T6a plan, the bank
budget, and each unit's "as built" note.

Branch `feature/threadsnake-t6a`, from main at 2b309f5 (T5 merged),
2026-10-14. Rulings: `docs/reviews/threadsnake-t6a-mailbox.md`.

## Outcome

T6a is built, one commit per unit (U11b-U11d, from #39, #43 and #47, after the milestone):
- the plan (97a3f23) and T6a-0;
- U1, U1b, U2, U3b, U3c, U3d;
- U4, U4b;
- U5, U5b;
- U6, U6b;
- U7, U7b;
- U8, U8b, U8c;
- U9, U10, U11, U11b, U11c, U11d.

The mailbox added U1b, U3b-U3d, U4b, U5b, U6b, U7b, U8b and U8c. Merge
waits for Maddy.

**The milestone:**
- `libs/bisect` runs CPython 3.13.15's `Lib/bisect.py`, byte for byte,
  imported from a ProDOS disk.
- `libs/twomod_pkg` is a two-module package of our own: a registry, a
  decorator imported mid-initialization, and `from pkg.flat import *`
  with `__all__`.
- Both match CPython, normal and torture.

**Threadsnake gained:**
- **Modules.**
  - Each module has its own namespace, and `globals()`, `exec(str, d)`
    and `vars(m)` work.
  - Global ops are cached per site: a slot per LOAD_GLOBAL and
    STORE_GLOBAL, an epoch, and name lines. Only a write that can
    change an answer moves the epoch.
- **Names.** The name table moved to its own two banks: 16,384 names,
  each up to 255 characters, and one hash.
- **Disks.**
  - `honeycrisp-disk` makes a ProDOS image from a folder, with a
    versioned name map (PYNAMES) in every directory.
    `docs/threadsnake-disks.md` is the format, a one-way door.
  - The ROM reads ProDOS 5.25" disks: seedlings and saplings, the name
    map, and the default spelling for hand-made disks.
  - Every walk over the disk's own pointers is bounded. Ctrl-C and KILL
    get in between blocks, and the motor is off after every read.
- **`open()`**, read only: `read`, `readline`, iteration, `with`, and
  CPython's repr and `type(f)`.
- **`import`.**
  - All the statement's forms, and packages with `__path__`, a package
    before a module, and `from pkg import *` importing `__all__`'s
    submodules.
  - Circular imports with 3.13's two wordings.
  - `sys.modules` and `sys.path` read each time; ImportError's `name`
    and `path`.
  - Both of an import's tries happen in one disk session.
- **Built-in `sys`, `math` and `string`.** Their sources are in ROM,
  compiled on first import.
- **Also:**
  - TabError;
  - `C.__class__`;
  - a class's `__module__` from its module, with the uncaught line
    `lib.Err: u`;
  - module docstrings;
  - `__all__` read by index, as 3.13 does;
  - constant dedup as a hash, so long literals compile in linear time.

**Verified (my clean exports, every unit).** Each commit's tree passed
in a `git archive` export:
- lib (473 → 490);
- the oracle's normal run (the whole corpus, 28 tests at the end);
- the pythia binary (79 → 81);
- from U5b on, the full torture corpus too.
The verifier's own exports, normal and torture, agree at every unit
through U10 (#14v-#36v).

## What T6a cost

ROM (highest byte + 1):

| | T6a-0 (846edab) | T6a (fd18748) |
|---|---|---|
| `$FE` | 53,192 | 58,233 (+5,041) |
| `$FD` | 38,284 | 39,764 (+1,480) |
| `$FC` | 61,277 | 62,880 (+1,603; 2,656 left) |
| `$FF` (below Palimpsest, of 49,408) | 0 | 7,795 |

prodos.s, the importer, the file class and the built-in modules' sources
went to `$FF:0000-$C0FF` (#3, #6.4), not to the plan's `$FD`. The
natives went to `$FE`, beside the dicts and strs they make. **`$FC` has
2.6K left:** new code belongs in `$FE`, `$FD` or `$FF`.

Frames against T6a-0, measured in two clean exports with the same
programs (impl-bench.sh):

| | T6a-0 | T6a | change | allowed |
|---|---|---|---|---|
| while | 323 | 325 | +0.6% | +10% |
| for | 132 | 135 | +2.3% | +10% |
| call | 164 | 176 | +7.3% | +10% |
| call_kw | 242 | 258 | +6.6% | +10% |
| gl_read | 281 | 281 | 0 | +10% |
| gl_builtin | 319 | 315 | −1.3% | +10% |
| append, lower_split, split | 188, 214, 164 | 189, 214, 165 | ≤ +0.6% | +3% |
| dict_get, sorted, iters | 176, 227, 318 | 176, 227, 319 | ≤ +0.3% | +3% |
| sorted_key, raise_keyerror | 636, 214 | 636, 216 | +0.9% | +3% |
| raise_hasattr | 80 | 83 | +3.75% | +10% (#37; was +3%) |
| fmt_bench, fstr_bench | 167, 138 | 168, 139 | +0.7% | +3% |
| boot | 56 | 59 | +3 | +3 (#37; was +2) |

**Two lines were over their old limits. Both were accepted at #37, and
the plan's table was amended:**
- **raise_hasattr** is a top-level loop, `for i in range(1000):
  hasattr(o, 'nope')`. Its growth is STORE_GLOBAL and LOAD_GLOBAL on
  the cache's hit path, the same reason #15 moved `for` and `call_kw` to
  the +10% class. Its name lookup also hashes the name's bytes now (U1's
  table).
- **Boot** has been 59 since U1b, and the verifier reported it at every
  unit. The growth is the name table: nm_hash and nm_init's 4,096
  buckets.

**What else got faster:**
- A 2,000-int display compiles in 390 frames, down from 1,756 (U9).
- `import m` takes 159 frames: 207 after U7b's package-first order, 136
  at U7.

## What the review changed

These findings changed what shipped:
- **The global cache in U2, a slot per site (#10, U3b):** a plain dict
  lookup was 3.4× slower on `while`, so the cache came in with U2, and
  each site got its own slot.
- **One place makes a dict a namespace (#16, U3d):** `md_flag`, linted.
- **The disk's bounds (#18-#21, U5b), merge-blocking:**
  - PYNAMES' version line is honoured: any other first line means no
    map.
  - The file class is the driver's code, hidden from pauses.
  - A map over 8 KB is an OSError naming its folder.
  - Every directory walk stops at 64 blocks.
  - KILL and Ctrl-C are polled between blocks.
  - Each block has one retry budget, raised to RWTS's patience at #23.
- **Interrupts (#18's premise, corrected in #22):** Threadsnake never
  enables interrupts. Palimpsest's reset does `sei`, and its native IRQ
  vector is the BRK path. So a read is breakable only by polling, and
  the stop waits at most one block.
- **Import's loose ends (#24-#27, U6b), merge-blocking:**
  - `__all__` was read as a tuple whatever its type. It is now read by
    index, as the verifier measured 3.13 doing (#27 corrected #25's
    "iterates").
  - `sys.modules[x] = None` halts the import.
  - A class's `__module__` is its module's.
  - ImportError carries `name` and `path`.
- **Two package rules (#29, #30, U7b):** a package before a module, a
  one-way door, with the T6 design line corrected; and `from pkg import
  *` imports the submodules `__all__` names.
- **The circular-import wording (#20):** 3.13's two forms, keyed on
  sys.path[0].
- **One disk session per import (#31, U8b),** with no cache across calls
  (a Disk II can't tell when a disk is swapped).
- **Paths (#33, U8c):** a leading `/` is the disk's root, and a volume's
  name is never part of a path.
- **The reader never writes to a floppy (#38, #39, U11b), merge-blocking.**
  rdblk's mode write was a data write when the motor was already
  running (for example after `poke(0xC0E9, 0)`). It now stops the motor
  first (bounded, then EIO) and confirms the mode, and ts_init clears
  pd_on. pd_ht is kept rather than forced to $FF, because a forced recal
  measured 136 → 327 frames on the first import and a wrong head
  already recals. The image is byte-identical before and after.
- **The head's place (#42, #43, #45, #46, U11c).**
  - A cold start's first read recalibrates once: 303 frames against 84
    after, so `import m` is 327 cold and 136 warm. A warm reset keeps
    the head.
  - A "no disk" miss recalibrates while the head is unproven, since on a
    real Disk II a stale head can rest between tracks. An empty drive's
    open() is 294 frames, then 76.
  - A test-only IWM switch makes half tracks silent, so the pin is real
    without changing the default model.
- **KILL and Ctrl-C inside a recalibration (#47, U11d).** rdblk returns
  to the reader after every four recal steps, every spin-up wait and
  every sector, and the reader polls, so a stop never waits more than
  about 13 frames: inside the card's 0.25 s before it resets the
  machine. The KILL pin is back in its U11b form.

Found by the work itself:
- An unaligned NAMESTR read as an int (U5).
- `cp_dotted_str` clobbered X (U6).
- `getattr(m, '__file__', d)` gave the default when no program had
  spelled `__file__` (U8; ga_rt's fallback missed modules).
- Modules had no `__doc__` (U11).
- A display past about 1,000 items takes the general per-element path.
  It's linear, so it was left as it is (U9).

## Accepted deviations (pinned, `docs/threadsnake-deviations.md`)

T6a's lines:
- **Files and import:**
  - a module's `__file__` and ImportError's text name the disk's path
    (`libs/import_dev`);
  - relative imports are a SyntaxError (`relimport_dev.py`);
  - namespace packages aren't packages (`libs/nspkg_dev`).
- **`__all__`:** an instance with its own `__getitem__` as `__all__` is
  a TypeError (`libs/star_getitem_dev`).
- **The built-in modules:** sys, math and string are built in, small,
  print as `(built-in)` and have `__doc__` None
  (`modules_builtin_dev.py`). A disk math.py doesn't shadow math
  (`libs/math_shadow_dev`).
- **`open()`:** its modes, a directory's OSError, and the file class's
  limits (`open_mode_dev.py`, `libs/open_dir_dev`).
- **Hashing:** `hash('')` isn't 0 (`hash_empty_dev.py`).
- **Names:** 16,384 names or 64 KB of their text.

The "No TabError" deviation is gone (U10).

## Process notes

- **Units cut in by the mailbox, taken in its order.** Four times a
  ruling put a new unit ahead of one that was already built and gated:
  - U6 was parked for U5b;
  - U7 for U6b;
  - U8 for U7b;
  - U10 for U8b and U8c.
  Each time, the gated unit was kept as a commit object (`git
  commit-tree`, no branch moved). The new unit was built and committed
  first. The parked one was then cherry-picked, its conflicts resolved,
  and re-gated in full (all plus torture) before its own commit.
- **A lost message.** The lead's go for U8b, "sent earlier" at #33,
  never reached me, so U10 was built first and then parked.
- **A pin that was wrong.** U5b's cycle pin first claimed a file before
  the loop could still be read. With no map, finding PYNAMES walks the
  whole chain, so it's EIO. The pin was corrected and the finding noted.
- **Measured, not estimated:**
  - every ROM trailer, in the tree's own build;
  - the bad-block time (open() 246 frames against 73);
  - the import costs (#31v);
  - the dedup curve (the verifier's 4,000-item program: 6,198 → 795).
- **The bench rule.** Two lines were over their limits and are named
  above. Neither went to the lead until U11's full bench, although the
  verifier reported boot 59 at every unit from U1b. The lead accepted
  both at #37.
- **The Pythia reference is at its cap** (5,993 of 6,000 bytes). Naming
  TabError and the built-in modules cost three phrases.

## The close's own checks

- Every commit's tree passed lib, the oracle (normal) and pythia in its
  own clean export before the commit, and from U5b on the full torture
  corpus as well.
- The bench (above) was run on U11's final tree, f4bcc74 then 4f8046f,
  with identical frames.
- The Consequences check, the verifier's final pass and the reviewer's
  verdict are theirs to record below.

## Open, after T6a

- The retry budget was tuned on the emulator's images (#22, #23). A
  read on a real machine would settle it.
- `sys` has only `modules`, `path` and `version`. `sys.exit`, `argv`
  and `version_info` are out of T6a's scope.
- A display past about 1,000 items compiles each element the general
  way (linear, about 0.2 frames an item).
- Each `<tryread>` or `<findsrc>` still pays a spin-up (#24's perf
  note). A motor kept on for about a second of idle, as ProDOS does,
  would cut repeated imports further.
- 3.5" disks are T7.

## Consequences check (reviewer)

Checked against the code at fd18748, and the disk fixes after it at 5e6079d (U11b-U11d), not the unit notes. Reviewed with it: U8, U8b, U8c, U9, U10 and U11.
- U8: the built-in modules compile hidden into their own dicts, in CPython's order (sys and math before sys.path, string after).
- U8b: a disk session forgets its map at pd_begin, so nothing outlives a session, even one a raise abandoned. A Disk II can't tell when a disk is swapped.
- U8c: '/' is always the disk's root, for import and open() alike.
- U9: dedup is keyed by cell identity, so 1 and True stay distinct.
- U10: TabError follows CPython's three rules.
- U11: bisect.py, byte for byte, matches CPython.

- **Slice 1's promises hold.**
  - Every new T6a deviation section names its pin: exec in a module's globals, the name limits, open(), modules and their files, math shadowing, namespace packages, the `__getitem__` `__all__`, and hash('').
  - The width lint and assembles_with_vectors_in_place stand.
  - palimpsest.s and palimpsest_128k.s are unchanged from 2b309f5. bridge.s's br_tab only gained two entries at its end (rdblk, pd_off).
- **No Python runs inside a native helper.**
  - vm_run has the same four callers, all in repl.s.
  - Import is path 2: <imp> answers natively or tail-calls the prelude's <import>, and module bodies run as exec frames.
  - `from pkg import *` with submodules goes through <import>. `__all__` with its own `__getitem__` is a deviation rather than a native call into Python.
  - The reader's vm_poll only returns or raises.
- **Errors stay catchable, and the uncaught text is unchanged.** Only a class defined in another module now prints its module (`lib.Err: u`), as CPython does. Programs in `__main__` print as before.
- **The bytecode stays private.**
  - TS_BC_VERSION is 8.
  - Nothing writes bytecode, and the disk is read-only.
  - A code object runs only in the dict it was compiled for: exec(code, other) is refused.
  - No attribute exposes the bytecode's bytes.
- **Module dicts replaced the global table, measured.**
  - Each LOAD/STORE_GLOBAL site has its own slot in its code object, filled from a dict probe and checked against the epoch on every use.
  - A miss hashes the name in place and allocates nothing (#14). A second-level line keyed by (name, dict) cut unpack's cost by 6.8%.
  - The epoch moves on a resize, a delete, a clear, or a new key that shadows a builtin. A new dict that becomes a namespace moves it too, through md_flag, the single routine the lint enforces.
  - Frames against T6a-0: while +0.6%, call +7.3%, call_kw +6.6%, raise_hasattr +3.75% (top-level loops, in the +10% class by #15 and #37). Short top-level programs were +14 to 21% at U3c. All are under the design's 25%.
- **One-way door: the disk layout.** docs/threadsnake-disks.md fixes:
  - PYNAMES v1, whose header is checked exactly; another version means no map;
  - a map alone decides, byte for byte and case-sensitive;
  - the default spelling;
  - a package before a module;
  - '/' as the root, never the volume;
  - the limits: 830 entries, an 8 KB map, 64 directory blocks.

  prodos.rs, the oracle, keeps the same rules.
- **The GC stays complete.**
  - TY_MODULE is marked from MO_DICT to MO_SIZE (dict, name, file, init).
  - A code object is marked from CO_GLOBALS, asserted adjacent to CO_CONSTS.
  - The per-site slots hold no pointer that outlives its epoch, so they need no marking.
  - sys.modules, `__main__`, the prelude's and the driver's dicts are roots (md_mods..MD_END).
- **Palimpsest's slot 6 boot keeps working:** readsec is untouched, and the reader has its own bounded sector layer.
  - **Found at the close, merge-blocking (mailbox #38, fixed in U11b, e51f320; the verifier reproduced it at fd18748: 256 bytes of another file's block changed): the reader could write to the floppy.** rdblk's cold path (bridge.s:501-503) set the IWM's mode with Q6H then a store to $C08F. That is a mode write only while the motor is off; with the motor running, the same access is a data write onto the track under the head (src/iwm.rs models it). rdblk took that path whenever its pd_on flag wasn't set: after a program's `poke(0xC0E9, 0)`, within a second of other motor use, or on a power-on where $6A1A didn't hold $A5. The fix reads the IWM status first, turns a running motor off and waits (bounded) before writing the mode and confirming it. ts_init also clears pd_on, so a reset mid-read can't make the first open() a false FileNotFoundError (reproduced by the verifier, fixed and pinned in U11b, e51f320). Where the head is (U11c, dbacfaa): a cold start (ts_magic unset) marks it unknown, so the first read recalibrates once (303 frames). A warm reset keeps it, since a reset doesn't move the head. An odd or out-of-range value is treated as unknown, and a missed address search recalibrates while the head's place is unproven. The emulator floors half tracks, so that last path is pinned with a test-only switch (Iwm::silent_half_tracks, off by default). One residual, a note only: a head moved oddly between reads by something outside the reader (a program poking the stepper) can still give one false $28. KILL and Ctrl-C reach into a read (U11d, 5e6079d): rdblk yields to vm_poll every four recal steps, every spin-up wait and every sector, with its budgets carried across calls, so the bounds hold. KILL was measured at 13 frames at worst.
- **Bank rules:** prodos.s is in $FF below $C100, with an assert, and has its Banks row. The bank lint covers it. $C100-$C5FF stays fill.

Verdict: T6a holds against its Consequences, with the floppy-write path in rdblk's cold start fixed before the merge (U11b). It was the only way a read-only reader could damage someone's disk.

## The verifier's final pass

Every unit was verified in its own clean export (`git archive` of the
commit, its own target dir, prefix `ver-`), and every gate ran lib,
pythia, oracle rest, and the oracle's whole corpus, normal and torture.
The last pass was at **bba9821** (U11d, then the mailbox copy).

**Suites at bba9821:**
- lib 490 (1 ignored), pythia 82, oracle rest 32;
- the KILL tests (10) pass 3 of 3 runs;
- the corpus normal 632 and torture 619, all green;
- ROM matches the trailers; boot 59.

**The milestone, checked independently:**
- `tests/threadsnake/libs/bisect/bisect.py` is byte-identical to
  CPython 3.13.15's `Lib/bisect.py` (sha256 f1cf7b85…5999, `cmp`
  equal).
- libs/bisect matches in 424 frames (1,173 under torture).
- libs/twomod_pkg matches in 663 frames (2,904 under torture).
- Neither is torture-skipped.
- My own bisect program, on a disk from honeycrisp-disk, matches too:
  1,146 frames, 4,026 under torture.

**Totals against T6a-0 (846edab, k0 frames):**
- while 323 → 325, for 132 → 135, call 164 → 176 (+7.3%), call_kw
  242 → 258 (+6.6%).
- Global and builtin reads in a function (10,000 × 8): 447 → 445.
- raise_hasattr 80 → 83 (+3.8%, over its +3% line).
- A call through a global inside a function is +2.5% to +5.4%
  across heap offsets (layout-sensitive).
- Boot 56 → 59, one over the plan's +2.
- Constant dedup, 4,000 distinct ints: 6,198 → 963 frames.

**Corpus programs**, frame changes against T6a-0:
- the median is +3.9%;
- short top-level programs are +14% to +20% (unpack 35 → 41,
  gc_many_functions 381 → 459): a cold global site costs ~3,000
  cycles, and a new global name ~6,400.

**Torture headroom:**
- try_hard_classes 58,861 of 60,000 (**98.1%**);
- gc_many_functions 57,543 of 60,000 (**95.9%**; it was 56.7% at
  base, and U2's per-name store allocation moved it);
- errors_gen_19 100,675 of 110,000 (91.5%).

The next slice that slows either loop fails the torture run.

**ROM (highest + 1), 2b309f5 → bba9821:**
| bank | 2b309f5 | bba9821 | change | free (runs of 64+) |
|---|---|---|---|---|
| `$FC` | 61,277 | 62,880 | +1,603 | 2,859 |
| `$FD` | 38,095 | 39,764 | +1,669 | 25,983 |
| `$FE` | 53,337 | 58,277 | +4,940 | ~7,500 |
| `$FF` | 0 | 7,795 | from `$FF:0000` | about 53K in all |

**Unseen programs** (CPython 3.13.15 as the oracle, run with -B -E -s
from the folder; IIgs disks from the project's tool, and from my own
ProDOS writer for disks with no name map):
- **Imports:** a 45-case multi-module corpus. 36 match.
  - Five differ in documented ways: the path in ImportError, namespace
    packages, `errno`, relative imports, and math shadowing.
  - Four come from two **pre-existing gaps with no deviation line**:
    functions have no `__module__`, and SyntaxError/TabError have no
    `.msg`. Neither is T6a's; each needs a line or a fix.
- **Globals and the caches** (normal and torture): every dict method
  on `globals()`; builtins shadowed nine ways, then restored; exec
  dicts mutated, dropped and remade at freed addresses; an epoch wrap
  with moving entries; 300-site functions; non-str keys; the prelude
  with its builtins rebound (RED at base).
- **Names:** 3,000 setattr names; the 255/256/300-character boundary
  through every path; text exhaustion (MemoryError at the 963rd
  64-character name, and the session goes on).
- **The disk:** an independent ProDOS parser, validated first on
  Apple's diag30.po, read every tool image and found no problems.
  - Round-trips are byte for byte: a 300 KB tree file and 21 mapped
    names.
  - 24 header and pointer fuzz images all end, with the motor off and
    the while bench back at 325.
  - No disk, a bad sector, a zero image and the wrong sector order
    are all bounded.
  - Ctrl-C during a 59.5 KB read, at 13 points from frame 5 to 600 of
    a cold start (spin-up, recal, lookup, data), stops within 16 frames
    at worst (3-7 for most). The motor is off and while is 324-325
    after each. At U11c the recal took up to 242 frames (#48v: an
    earlier "at once" was a broken measurement).
- **TabError:** a 15-case matrix matches word for word. So do
  `C.__class__`, module `__doc__` (nine first-statement shapes) and
  constant dedup (1/True/0/False/None mixes, nested units, a
  1,500-item random display).

**What the running system decided:**
- **Plan citations (#5b):** the ProDOS skew was wrong (block k is 4k,
  4k+2, not 2k, 2k+2). Bank `$FF:0000-$C5FF` was 50,688 bytes the plan
  didn't count.
- **U2's cache thrashed:** iters_loop +23%, 40 global reads 4.6×. That
  became a slot per site (U3b).
- **The cold path allocated a str per miss**, contrary to #7 (fixed
  in U3c). The name lines save 0-6.8%; without them, unpack is +26%.
- **U1:** a name's one-byte length gave wrong names past 255 (U1b).
- **The disk reader:**
  - a looping directory hung open(), and Ctrl-C couldn't end it (U5b);
  - a root folder named like the volume was unreachable (U8c);
  - with the motor already running, a read **wrote 256 bytes into
    another file's block**, and a reset mid-read made the next open()
    a false FileNotFoundError. At bba9821 both are gone: no nibble
    changes, and reopens after resets at three points read all
    59,500 bytes.
- **CPython facts that corrected rulings:**
  - the circular-import wording depends on whether the module sits in
    sys.path[0];
  - `from m import *` indexes `__all__`;
  - a package wins over a same-named module (a one-way door, U7b).
- **Imports:**
  - a module's classes reported `__module__` '__main__' (U6b);
  - a non-str `__all__` item was skipped;
  - ImportError had no `.name`.
- **Not RED:** the epoch-wrap test passes under torture (23,876
  frames), so its skip went. The call +4 over U2 is heap layout (a
  dummy allocation alone moves it 4-6 frames).
- **A flake:** a typed-ahead test failed whenever the banner's clock
  showed a 9. It was fixed by waiting for its reply (1a5d536).

**pd_ht self-heals** (#41's ruling, U11c): with pd_ht poked to 0, 30,
$50 and $FE, a 59.5 KB read is right every time. At dbacfaa it takes
2,150, 2,222, 2,342 and 2,342 frames: $FE now costs one recal, where
it cost 2,761 at U11b.

**Import cost** (2-file tool disk): `import m` 160 frames, a package
157, a missing module 129, and `import bisect` 481 (217 compiled
inline). An open().read() of a small file is ~119 frames, then ~17
frames a block (~1.8 KB/s). None of this is in the plan's budget.

**Not checked by me** (others' pins cover some of it):
- KILL mid-read: Ctrl-C only.
- A disk swap between two imports (U8b).
- A KILL or reset mid-program against the name lines (U3c; the
  implementer's kill_resets pins cover it).
- A version-2 or headerless PYNAMES falling back.
- A Pythia pause inside TextIOWrapper.
- The reviewer's base-time global-share bench as specified. My
  LOAD_GLOBAL set (mailbox #4) stood in for it.
