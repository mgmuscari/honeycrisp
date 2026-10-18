# Review: Threadsnake T7b (writing to disk)

Design: `docs/design/threadsnake-tier1.md`, "### T7", its T7b half, the
notes carried forward from T7a's close, and each unit's as-built note.
Branch `feature/threadsnake-t7`, from main at fd8a5a2 (T7a merged),
2026-10-16 to 2026-10-17. Rulings: `docs/reviews/threadsnake-t7b-mailbox.md`.
Audit: `docs/audits/threadsnake-t7b-write-path.md`.

## Outcome

T7b is built, one commit per unit, and it closes Threadsnake Tier 1.
**Programs and data can now be written to ProDOS disks, from Python, on
both drives**, in a form ProDOS 8 and GS/OS read.

**The milestone (U11):**
- at the REPL, a module is written with `open('w')` and a program is
  `run()` and `save()`d;
- the disk checks clean, and a reset follows;
- `import` matches CPython on the 5.25" and the 3.5", plain and under
  torture;
- ProDOS 8's CAT and VERIFY list both files as TXT.

**Threadsnake gained:**
- **`open(path, 'w' / 'a')`:** write, flush, close and `with`, with
  CPython's semantics and errors. Errno 2, 28 and 30 read as CPython's;
  FileNotFoundError is the only OSError subclass, a deviation.
  - A dropped file object is committed, as CPython's refcount closes it.
  - Commits happen at the end of run(), an uncaught exception or Ctrl-C.
    A reset or KILL abandons (KILL finishes the block in flight).
- **`save(name)`:** the program buffer to `NAME.PY`.
- **A ProDOS writer** (pdwrite.s) for both drives:
  - **the order:** allocate first, data, index, the entry (file_count
    first), then free last;
  - **copy-on-write** for every commit, so existing bytes are never
    rewritten in place;
  - **atomic create:** a new file appears whole or not at all;
  - **identity re-checks** before each block, with the 3.5" switched
    latch, so a swap mid-write costs at most the block in flight;
  - write-protect is checked at open and before every store;
  - PYNAMES is kept in step; folders grow; '/X' is strict for writes;
  - **directory chains are validated for writes; reads stay tolerant.**
- **Block writes** (wrblk and sony.s) on both drives, each block read
  back. Timing is checked by the emulator's new underrun and early-store
  counters.
- **prodos::check, a real fsck,** pinned against planted corruptions. It
  accepts Apple's own system disks with no false error.

**Built, tested, and not shipped (Maddy, #99):** the compiled cache.
- **Measured** (#98): loading from a cache was about 2x slower than
  compiling (1,985 frames against 990 for 12.5 KB on the 5.25"). Disk
  reads dominate, and an image is about 2.2x its source.
- **So save() writes source only.** The bytecode verifier (U10a) and the
  cache format (U10b, U10b-1) stay in ROM as tested primitives, not
  wired. The disk-cache code is on branch `t7b-u10c-cache-unshipped`.

## What T7b cost

- **ROM:** `$FF` holds pdwrite.s, verify.s (6,052 bytes) and cache.s
  (3,412), with about 10 KB free below `$C100` at U10b. `$FE` and
  `$FD` grew by small amounts, per the unit trailers.
- **Speed:**
  - loops are unchanged: JUMP_BACKWARD keeps them at HEAD's cycles;
  - try code is up to 3% faster;
  - each compile pays about 0.01% for the new jumpback pass;
  - the first open() of a session costs about 23 frames to compile the
    file class.
- **Writes:**
  - every block is read back, so 140 KB takes about 102 s emulated on
    the 3.5";
  - a typical save() takes a few seconds.

## What the review changed

Only where it changed what shipped:
- **The plan's write order was wrong** (reviewer, #2). "Bitmap last" broke
  the plan's own promise that a file never points at a free block. It
  became allocate-first and free-last, and then copy-on-write (#21).
- **GS/OS hides files when a directory's count is low** (verifier, #7,
  measured on a real Finder), so file_count goes up before an entry is
  written.
- **Identity by content, not by name** (#10): `honeycrisp-disk` disks had
  zero creation stamps.
- **The disk cache:** the MAC was dropped (no free BRAM, #11 and #12).
  Then the structural checks became a typed bytecode verifier (#13, #14,
  #44, #52), which exposed two **T3 bugs** in exception handling (U10a-0,
  then U10a-0b's JUMP_BACKWARD after a reviewer-found regression where a
  finally could be skipped). Then the cache was measured and not
  shipped (#99).
- **The gate:**
  - it had run debug builds (17-25 min a unit);
  - it skipped GS/OS silently, since its export had no ROMs;
  - it was unsafe when two ran at once;
  - it ran the Mac at load 26 or more.

  All four are fixed (#30-#36, #43, #74, and the 2x2 cap).
- **/audit** found A1, a directory-chain walk that let one bad pointer
  destroy 8 files, and A5, a full disk staying full after a failed write.
  Both are fixed in U12 with pins. The rest are documented.

## Accepted deviations

All are in `docs/threadsnake-deviations.md`:
- one file open for writing at a time (while the first is reachable);
- reading a just-created name before its first commit is
  FileNotFoundError;
- a reset during a block write can tear that block, including a
  directory block. That is ProDOS's own exposure; KILL never tears;
- after a 5.25" I/O error, an unreadable block 2 reports "disk changed";
- a reset between a 5.25" block's two sectors may leave a mixed directory
  entry (A4, UNVERIFIED);
- a cross-linked file's 'w' frees the other owner's block, as ProDOS 8's
  does (A2);
- a nearly full disk can refuse an append that would fit in place (COW);
- a Ctrl-C pending as `__exit__` starts is taken there (CPython's own
  behaviour).

## Process notes

- **Two overnight parks,** both thermal dark wakes with the lid closed,
  and a fresh team twice. No work was lost; the mailbox carried the
  context.
- **About 8 hours of team time were lost waiting on the cache question**
  (#98), with the team idle, when U11 and U10c didn't depend on the
  answer. That's now practice: route the team to independent work while
  a question is open.
- **The stale-build trap:** two exports in one CARGO_TARGET_DIR run the
  first one's binary. gate.sh was shown safe one at a time, and it now
  refuses to run beside another.

## Open, after T7b

- **Wire the cache in Tier 2,** if a faster disk path (track reads) or a
  smaller image changes #98's numbers. The preconditions are in the
  Consequences check.
- **Read a track at a time:** a 3.5" block takes about 12 frames
  sequential, and writes want the same buffer.
- **Torn sectors are invisible to the emulator's image checks** (the
  5.25" zero-fills, the 3.5" keeps the old block). A fidelity task.
- **A4's splice test.**
- **More OSError subclasses** (the 32-class py_cmask limit).
- **The skip lint over `src/`; a pointer-table lint.**
- **`tests/zz_probe.rs`,** an old scratch test that runs in every gate.
- **The flaky ai_card wall-clock test.**
- **The battery clock looks UTC-seeded:** files saved on the evening of
  2026-10-17 local time are stamped 18-OCT-26 (verifier #110). Untested.
- **Real-hardware checklist,** for Maddy's IIgs:
  - T7a's six items;
  - the write start offset (3.5": 4 nibbles after the address field;
    5.25": 3);
  - the 3.5" FF-byte syncs.

## Consequences check (reviewer)

**FINAL.** Checked against the code at **194b81e (U12b)**: 2409389 (U11) for the body, U12 (5d11807) and U12b (194b81e) at their commits.
The verifier's runs are the evidence for runtime claims. This is the design
read, and each line says which it rests on. Reviewed this run: U10a-0,
U10a-0b, U10a, U10b, U10b-1, U10c (the small commit), U12 and U12b. U6-U9 were
read by the previous reviewer (#2, #9, #42).

**Verdict: T7b holds against the Consequences and against #1's rules,
with the qualifications below.** No disk cache ships (Maddy, #99). The
verifier and the cache format are built and tested primitives, not
wired. One real regression was found and fixed inside the run: U10a-0
let Ctrl-C skip a `finally` (#68).

### The cache: built and tested, not wired
- **The verifier (U10a 9c14636: verify.s, src/tsverify.rs) and the cache
  format (U10b 476d7c0 and U10b-1 0164094: cache.s, src/tscache.rs) are
  primitives only. Nothing in T7b loads or writes a cache.**
  - Measured (#98): loading from the cache took about 2x as long as
    compiling the source (1,985 frames against 990 for 12.5 KB on the
    5.25"). Disk reads dominate, and an image is about 2.2x its source.
  - So save() writes the .py only, as U9 does. The built disk path is on
    branch t7b-u10c-cache-unshipped (90264dd), not on this branch.
- **Their only callers are test flags.** TSF_VERIFY ($0100) and
  TSF_ROUNDTRIP ($0200), at compiler.s:169-178 (the compile's end).
  - CHECKED at 2409389: ts_flags is zeroed at boot (repl.s:16).
  - Every ROM write to it ORs a named non-test bit: CAPTURE, COMPILING,
    PRELUDE, DRIVER, PYCAP, ERRMSG.
  - Nothing in rom/ sets $0100 or $0200 in it. Only the host's Repl does,
    for tests.
- **None of U10c's glue is committed.** CHECKED at 2409389:
  - No `<cache>`, cy_load or cy_save, cc_hits, pw_mkdir, PYCACHE or
    sys.use_cache in rom/ or src/.
  - Those names appear only in docs, in the plan's record of what was
    built and not shipped (tier1.md:5148-5154) and in the mailbox copy.
- **"A cache is as trusted as its disk" (#12) doesn't apply in T7b,
  because nothing loads one.**
  - #12's promise (a crafted cache can't crash or corrupt the VM) is a
    tested property of the primitive, not of any running path.
  - It was tested against:
    - all 619 corpus programs (606 under torture);
    - ROM = host on 2,069 objects and 24,804 seeded mutants;
    - the live per-dispatch depth and kind compare, with in-op peaks;
    - crafted pins per rule;
    - 36 planted images per mode refused in one live VM (verifier
      #100).
  - /audit's verifier rows are "unreachable in T7b; revisit when wired".
- **Preconditions for whoever wires it (Tier 2):**
  - The loaded root comes back unheld, so root it before the next
    allocation (#93).
  - A MemoryError inside cc_save or cc_load must never become the
    program's error. The unshipped glue wrapped it in try/except; keep
    that.
  - cap_buf spans all of bank 4, which is both verify.s's and cache.s's
    work area. Don't use the cache while a Pythia capture is live.
  - Already true of the primitive:
    - `<mkclass>`, `<imp>` and `<impstar>` check their arguments (U10a,
      U10b-1);
    - exec()/eval() take module code only;
    - a cache's names are identifiers or cc_allow, checked at interning;
    - the header carries the build ID and TS_BC_VERSION (9 since
      U10a-0b's JUMP_BACKWARD).
  - Re-measure first. A track-at-a-time read (Open) or a smaller image
    changes the trade, and nothing else should.

### Against the design's "## Consequences"
- **The bytecode stays private; "Only `.py` source goes on disks"**
  (tier1.md:5385): **holds.** #99 made it literally true again, so #2.8's
  amendment isn't needed. The T7 section records the cache as built,
  measured slower, and not shipped (cf167ff).
- **Slice 1's promises: hold** (design read; the gate is the evidence).
  - The width lint stands.
  - The operand lint grew in three ways, each by a finding of this run:
    - a 24-bit operand in a mode with no long form (#83, b837d70; it was
      blind to these before);
    - the DBR = $04 work-area exception, keyed by address range, not by
      name (#82);
    - `f:` on a work-area symbol (#93.1, in U10b).
  - #92 enforces verify.s's isolation (cf167ff): it calls only itself.
  - New deviations name their pins:
    - Ctrl-C taken at a loop's back edge or a call;
    - a just-created file absent until its first commit;
    - a dropped writer committed;
    - reset tears the block in flight;
    - U12's A2, A3 and A4 lines.
  - Palimpsest is untouched (U6 reads gcr_tab long, #4).
- **No Python inside a native helper: holds.**
  - The dropped writer is committed after gc_collect returns
    (fl_wdrop, pw_dropped, pw_atprompt), never inside the GC.
  - vm_poll only returns or raises.
  - PYNAMES's line is appended natively (pw_mapline: pw_open and
    pw_write, no Python).
  - save() is prelude Python calling `<fw>` natives, which is the right
    direction.
- **Errors catchable, output unchanged:** OSError's subclasses and
  Errno texts are pinned (#33, #58). Nothing in this run changed an
  uncaught error's text except A3's: a 5.25" disk switch now reads as
  "the disk was changed", where it used to be Errno 5. Ruled.
- **GC complete under torture: holds.**
  - pw_obj is a weak slot, checked between mark and sweep (#50).
  - The verifier corpus and the round trip ran under torture.
  - verify.s and cache.s never rewind hp_ptr: verify.s doesn't allocate
    (#91), and cache.s saves t0..p2 only (`.assert hp_ptr = p2 + 4`, #93).
- **One-way door, the disk layout: holds.**
  - PYNAMES is append-only, and a create comes before its line (#2.4).
  - No PYCACHE and no type $F1 ship.
  - A writer reads and writes only ProDOS storage types 1-3.
  - ProDOS 8 CAT/VERIFY of a written disk is U11's milestone, with a
    negative control (verifier).

### Against T7's own commitments (#1, the T7 section)
- **Write order (#3, #10): holds** (design read; the verifier's
  power-cut pins at U7-U8c and U12 are the evidence).
  - Allocate first: pw_take marks the bitmap before use.
  - Data, then index copies, then the entry in one write (the swap),
    then PYNAMES's line, then the frees, bitmap last for frees
    (pw_commit, pdwrite.s ~2090-2160).
  - Folder growth links, then the parent's eof (#5.5).
  - file_count goes up with or before the entry (#8).
  - The replace by swap has no temporary entry (#10).
- **Every block write goes through the writer: holds.**
  - pd_wblk is called only from pdwrite.s.
  - pdwrite.s is entered only through `<fw>` (bi_fw), the dropped-writer
    commit, pw_atprompt and pw_reset (which writes nothing).
- **"Reads never write": holds, with one deliberate qualification.** A
  read's open, or import's `<tryread>`, first commits a writer whose file
  object is unreachable (fl_wdrop, modules.s; U8b, #44). That is the
  writer's own pending write, moved to where CPython's refcount would
  already have closed the file. A read never writes on its own behalf,
  and with no cache, import has no write of its own.
- **Identity by content before each metadata write (#10): holds** (pins
  by the verifier). U12's A5 free path adds a use of it (below).
- **Write-protect is checked at open and at commit, plus the drive's own
  refusal:** holds (A6, NONE).
- **A reset tears the block in flight; KILL finishes it:** documented as
  ruled (#48, #60). U12 adds A4's line (a reset between the two sectors
  of a 5.25" block). The emulator can't show a torn sector (Open, #102).
- **"Deleting every cache never changes what a program does":** holds
  trivially. No cache exists.
- **Ctrl-C reaches every loop, and a `finally` is never skipped: holds
  at 2409389.**
  - U10a-0 (2b37994) polled where a jump lands. A forward JUMP onto
    FINALLY normal then skipped the `finally` or `__exit__` (#68,
    reproduced in #71). That broke T3's and T4's acceptance lines.
  - Fixed in U10a-0b (dc2f4ae): JUMP_BACKWARD polls, a forward JUMP never
    does, and conditionals poll only going back.
  - #79's verifier rules (END_FINALLY stubs and handlers go forward) keep
    every backward transfer a polling one for any future cache.
  - Nothing relied on forward polls. Pythia's EXEC limit and the iigs
    frame edge still tick at every back edge or call.

### U12 (the audit fixes), read as staged
- **A1, strict chains on the writer only: holds** (#104).
  - pd_wchk is set after pd_begin at every writer entry: bi_fw,
    fw_open, fw_write, pw_atprompt and pw_dropped.
  - pd_begin and pd_done clear it, so every read session stays tolerant
    and can still get files off damaged media.
  - The prev-link rule catches every cycle: a block has one prev, so a
    chain that returns to it arrives from the wrong block.
  - pw_slot also applies pw_nextok (inside the volume, the directory's
    kind).
  - The opt-in flag now fails closed (#107, U12b): pw_wonly makes
    pw_create, pw_open and pw_slot return $27 when pd_wchk is 0, so a
    future writer entry that forgets the flag can't reopen A1.
- **A5, free-on-error behind pw_ident: holds by construction.**
  - The taken list holds exactly the unreferenced blocks:
    - pw_take lists each block;
    - the entry's commit, the only write that makes listed blocks
      reachable, clears the list in the same step, after pd_wblk
      succeeds;
    - folder growth allocates via pw_alloc and is never listed;
    - PYNAMES's append runs after the entry's commit, with its own
      handle.
  - Giveback runs only when herr = $48. It checks pw_ident and reads the
    bitmap fresh, range-checks every block before touching any, and makes
    one bitmap write. On overflow it frees nothing.
  - save()'s pre-count (pw_room, `<fw>(6)`) refuses ENOSPC before any
    allocation.
  - **107.1, landed in U12b (194b81e):** also require each listed block to read
    *used* before freeing any. That's #9.1's own rule and #102's "worse
    than the leak" guard, for a few instructions.
- Tier 2 note: pw_nextok and giveback exclude only the bitmap's first
  block. That's right for every T7b drive (one bitmap block for up to
  4,096 blocks), not for volumes over 2 MB.

### At the tip, 194b81e (confirmed)
- [x] U12 (5d11807) matches what I read while it was staged: pd_entry's prev-link rule under pd_wchk, cleared by pd_begin; pw_nextok in pw_slot; the pw_tk list cleared at the entry's commit; pw_giveback on $48 behind pw_ident; pw_room with `<fw>(6)` in save().
- [x] U12b (194b81e): 107.1 is in. pw_giveback's check loop requires each listed block to read used (`pw_mask` and PD_BUF, else no write) before it frees any. pw_wonly makes pw_create, pw_open and pw_slot return $27 outside a writer's session (fails closed). disks.md:188 says the bitmap is assumed to be one block.
- [x] The two cache checks hold at 194b81e: no rom/ code sets TSF_VERIFY or TSF_ROUNDTRIP (ts_flags is zeroed at repl.s:16, and every setter ORs a named non-test bit), and no U10c glue is in rom/ or src/ (no
      `<cache>`, cy_*, cc_hits, PYCACHE, pw_mkdir or use_cache).

### Findings this run (reviewer), and what each changed
- #68: U10a-0's poll after landing skipped finallys. Became U10a-0b.
- #69 → #70: the verifier's depth bound ignored CO_SPARE and in-op peaks
  (the root); SEND's Iter; the hidden-name rule moved to the loader; the
  jump edge kind; the run-time checks landed. All in U10a.
- #72: the live compare checks the peak column (built).
- #79 → #80: every backward transfer polls (END_FINALLY stubs and
  handlers forward). In U10a.
- #82, #91, #92: verify.s's DBR and DP isolation, enforced by lints.
- #93: U10b's bank-0 read (fixed, linted); `<imp>`/`<impstar>`
  unchecked (U10b-1).
- #107: U12 holds. 107.1 and fail-closed strictness landed as U12b.

## The verifier's final pass

From the mailbox, #110, on 194b81e.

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
