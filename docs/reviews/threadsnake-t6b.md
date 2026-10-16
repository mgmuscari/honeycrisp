# Review: Threadsnake T6b (the `iigs` module)

Design: `docs/design/threadsnake-tier1.md`, the T6b plan and its
rulings. Branch `feature/threadsnake-t6b`, from main at 2e4faf5,
2026-10-15 to 2026-10-16. Rulings: `docs/reviews/threadsnake-t6b-mailbox.md`.

## Outcome

T6b is built, one commit per unit:
- the plan (be6c672) and T6b-0;
- U1 and U2;
- U3 and U3b;
- U4, U4b and U4c;
- U5;
- U6a-0, U6a, U6b, U6c and U6d;
- U7 and U7b.

The rulings added U3b, U4b, U4c, U6c, U6d and U7b. The sound unit (U6)
was widened twice by Maddy mid-run (#36, #37, #55), which split it into
U6a-U6d. The run was parked overnight (#70, the Mac sleep-cycling) and
resumed with a fresh team (#71). Merge waits for Maddy.

**The milestone:** `examples/sonata.py`.
- Mozart's K.545, its opening, plays in two background voices
  (`play(..., loop=True)`) over a palette-cycling Super Hi-Res picture.
- While the button is down, the mouse plays and draws a third voice.
- It is pinned on the emulator: both hands' pitches, every note within
  ±1 frame across 3 bars, the palette turning, and the mouse voice.
- Maddy ran it in the desktop window, windowed and full screen through
  a worn CRT.

`examples/paint.py` is pinned too.

**`import iigs` gives Threadsnake:**
- **Super Hi-Res:**
  - `shr(mode=320, clear=True)`, `text()`;
  - `palette`, `scb`, `clear`;
  - `plot`, `pixel`, `line`, `rect`, `fill`.

  One mode rule: a line's own SCB decides its mode, colours and the
  mouse. Every colour is checked before a byte is written.
- **Classic hi-res:** `hgr`, `hplot`, `hline` with Applesoft's HCOLOR.
- **The mouse:** `mouse()` gives `(x, y, down)` in Super Hi-Res. Pythia's
  `mouse_to` steers it.
- **Sound:**
  - `tone(pitch, frames)`, which blocks;
  - 8 voices with `note(v, pitch, frames=60)`. The deadline is a
    watchdog, so a note can't stick on;
  - `instrument(v, wave, vol)` with sine, square, saw and triangle,
    and `wavetable(name, samples)` for custom waves;
  - `play(track, v=0, loop=False)`, `playing(v=None)`, `stop(v=None)`.

  Pitch is an int in hundredths of a Hz everywhere (Maddy, #55), so
  equal temperament is reachable without floats. All 88 keys A0-C8
  measure within 0.042%.
- **Music that keeps time.** One frame routine counts frames in vm_poll,
  inside every long drawing loop, inside the collector, inside a
  growing list's copy, at `>>>`, and in a Pythia pause. Tracks hold
  ±1 frame a note through drawing and collection.
- **Voices end only where a program ends:** an uncaught error, Ctrl-C at
  the prompt, KILL, `monitor()`, a reset. A caught error keeps the music.
  `>>>` ends tracks and lets a typed `note()` play out.

## What T6b cost

Numbers are the verifier's at 6de7c8c unless marked; see "The
verifier's final pass" for the table.

- **ROM:**
  - `$FF` holds iigs.s below `$C100`;
  - `$FE` is about +1K against U1 (the inline frame-edge test, the
    collector's tick hooks, the builtin thunks);
  - `$FC` gained 4 bytes (#46);
  - `$FD` is unchanged.
- **Speed:**
  - Before any import, every bench row is within +0.0-0.8% except `for`
    (+1.5%), and boot is 60 frames (+1).
  - After `import iigs`, a loop costs +2.3%, and +3.4% with a voice
    sounding.
  - A collection costs +8.9-9.6% while music plays (the implementer's run and the verifier's of the same programs), and 0% otherwise.
- **Drawing:**
  - `plot` costs 1.065x a `poke`;
  - a full-screen `fill` takes 7.15 frames and `clear` 5.2;
  - a full diagonal `line` takes about 1.9 frames.
- **First `import iigs`:** 58 frames, of which 49 compile the importer
  (any first import pays it).

## What the review changed

Only where it changed what shipped:
- **The sound API grew from one blocking `tone()` to the sonata engine**
  (Maddy, #36, #37, #55): voices, the watchdog, instruments, `play()`,
  and centi-Hz pitch. Every timing guarantee followed from that.
- **Two clocks, one count (U6c, #69-#75).**
  - Edge-sampled ticks missed frames inside long natives. The music
    dragged 24-33% under `line`/`hline` (RED at dc3da9c: 903-937 of
    1,200 frames).
  - Long regions now count by the vertical counter. Every sample also
    sets the edge flag, and each region syncs at its native's first
    instruction.
  - A lint walks every path and mutates itself to prove it bites.
- **The collector's spacing was bounded in time, not bytes (#80, #81).** A
  heap of 1-tuples lost 2 frames per collection. Samples are now
  bounded by objects as well as bytes: worst gap 0.39 frame.
- **`play()` times a track from its entry (U6d, #75, #76).** A collection
  inside the second hand's `play()` started the hands 275 frames apart,
  for good. They now start within 1.
- **Palimpsest's bell silenced every voice for 12 frames (#61).** Once
  the voices are in use, Threadsnake rings its own bell on `tone()`'s
  oscillator. U6c's `tone()` clears the bell's deadline (#66).
- **A growing list's copy ticks (#87, #88).** Building about 12,000 items
  stalled the notes 16.7 frames per growth.
- **The music flag clears when nothing sounds (#77).** Otherwise every
  later collection paid +9.6%.
- **Smaller ones:**
  - shr's `clear=` (#3);
  - the builtin cell range moved for 15 natives (#7, #8);
  - bracketed `ig_names` (#10);
  - the argument parser and messages moved to `$FF` (#18, #22);
  - one "back to text" (#30);
  - the forward direct-page lint over every file (#30, #35);
  - bass tuning by per-pitch resolution (#53);
  - `v=` on `stop`/`playing` (#79);
  - the GLU left alone by programs without iigs sound (#96, U7b).
- **The bench lines were amended at the close (#100):** +3.5% with a voice
  sounding (measured +3.4%), and +2% before any import (`for` +1.5%).

## Accepted deviations

All are in `docs/threadsnake-deviations.md`'s iigs section, with
measured rates:
- `iigs` has no CPython counterpart (`tests/threadsnake/iigs_import_dev.py`);
- `mouse()` is a Super Hi-Res pointer only;
- coordinates are limited to range(-4096, 4096) for `line`, `rect` and
  `fill`;
- a reset mid-tone leaves a 0.53 s tail until the boot chime;
- what still slips the music:
  - `'x' * n` (~3 frames per 1,000 characters);
  - `[v] * n` (~1.3 per 1,000);
  - `sorted()` on big lists;
  - an import's compile;
  - Palimpsest's I/O;
  - `play()`'s own copy (~1 frame per 40 notes; the playing voices pause,
    tracks started together stay together);
- the collector's +8.9-9.6% while music plays.

## Process notes

- **Maddy widened the scope mid-run, three times.**
  - The first two (#36, #37) came while U6 was being built, and the
    implementer had already built the old plan's `tone()`. It was kept
    as U6a-0, not discarded (#43).
  - The third (#55) changed a committed unit's unit of pitch before
    merge.
- **The demo she ran (lead, from ac8bb9b) became sonata.py's brief (#64).**
- **The overnight park** (#70) lost no work. The tree held U7's
  uncommitted drafts, and a fresh team resumed from the mailbox alone.
- **Unit order held under re-entry:** U4b before U5, U6a-0 before U6a,
  U6c and U6d before U7.
- **One measurement pitfall:** `Bus::read` charges a cycle, so timing
  instruments read through `mem.fast` (verifier).

## Open, after T6b

- **The emulator's DOC** advances once a scan line, so audio aliases
  above ~7.85 kHz, and square and saw harmonics with it (#52). A Direct
  task in src/sound.rs. It matters for how the sonata sounds on
  Honeycrisp.
- **A collection freezes the animation** for 2-4 s at a sonata's heap
  (#40v, #47); only the music ticks. An incremental GC is a later tier.
- **Ticking `ts_copy`'s long callers** (`'x' * n`, `[v] * n`).
- **A `play()` that starts several voices** in one call (the copy's
  start offset).
- **A 6,000-key dict, or 6,000 two-attribute instances,** runs out of
  memory with about 700 KB free (#40v; pre-existing, likely the 64 KB
  bank limit on one object).
- **Torture headroom:** errors_gen_19 is at 94.3% of its budget.
- **No-argument builtins** word a wrong call as "expected 0 arguments",
  where CPython says "takes no arguments" (pre-existing).

## Consequences check (reviewer)

Checked against the code at 73f8050 (U7), not the unit notes. U6c
(e850eb8), U6d (bf31d87) and U7 were reviewed with it. Runtime numbers
are the verifier's or the implementer's measurements, cited by
mailbox entry. The verifier's final pass is the authority for every
number below.

- **U6c:** the drawing loops and the collector now count frames by the
  vertical counter. Every sample also sets ig_fvbl from the same read
  (ig_gvset). Each counter-clock region syncs at its native's first
  instruction (ig_dsync / FRAME_ENTER), and the sync counts any edge
  still pending, so a crossing of line 192 is counted exactly once,
  whichever clock sees it. The lint
  `the_counter_clock_syncs_first_and_never_mixes_clocks` walks every
  path into a FRAME_GC / ig_dtick routine. It mutates its own sources
  three ways to prove it catches each. The collector's sample gap is
  bounded by objects as well as bytes, worst 0.25-0.39 frame on five
  heap shapes (#85; 1.195 before). Bresenham ticks every 32 points.
  Also in U6c: tone() clears ig_bon (#67), and VBL_LINE == 192 is
  asserted (#68).
- **U6d:** play() takes ig_t0 = ig_fc before argument parsing, the copy
  and any collection. ig_vskip drops the notes already over without
  sounding them; it terminates because every note is at least 1 frame.
  The hands stay together when the second play() collects (RED 275
  frames apart at dc3da9c, #82). ig_tickv clears IGM_MUSIC once no
  bell, track or note is live. That's safe mid-region: every counter
  region re-syncs at entry, and nothing that sets the flag runs inside
  one. ls_grow copies on the counter clock while music plays (sync
  after its ts_alloc, a tick every 64 cells), and the plain loop
  otherwise, so the bench is unchanged (#91).
- **U7:** stop() and playing() take `v=` through ig_args's IGK_VOICE
  (None means all; a negative or ≥8 voice is ValueError), so the parser
  now matches Pythia's reference. sonata.py's two hands come from
  play(loop=True), 96 sixteenths each, so the loops can't drift apart.
  frame() paces only the picture. paint.py is as planned.

**Slice 1's and T6a's promises**
- **Palimpsest is untouched apart from what was ruled.** palimpsest.s
  and palimpsest_128k.s are byte-identical to main.
  - bridge.s gained only Threadsnake's own pieces: one br_tab entry at
    its end (br_rdkt), br_ticker/br_tickkey (a KSW hook for the prompt
    with no card and for the long line's drain), and a br_tick call in
    br_attkey. br_tick goes native for ig_frame and back, on
    Palimpsest's stack with D = 0. That's safe because the frame
    routine touches no direct page.
  - `$FC`'s only change is pause.s's `jsl ig_frame_l` in px_wait (4
    bytes, #46). strings, pythia, iters_fc, exc, classes and
    messages_fc are unchanged, as are `$FD`'s compiler and lexer.
  - The boot chime's first 44,100 samples hash as at be6c672 (#51v,
    #59v). Before any iigs sound, a bell is still Palimpsest's
    ($E1 = $02, #83).
- **No Python runs inside a native.**
  - vm_run still has the same four callers, all in repl.s (counted at
    main and at 73f8050).
  - Tracks and wavetable samples are read by exact type (ig_cells:
    TY_LIST or TY_TUPLE storage, anything else TypeError), never
    through `__iter__`.
  - `clear=` and `loop=` go through ts_truth_l. An instance there
    reaches dn_truth's frame push from a native, which is the pinned
    (NOPL argument truth) SystemError, not a call into Python. *Light:*
    the comment above shr()'s ig_dsync (iigs.s, "clear='s truth, which
    may run a __bool__") says otherwise. It should say "may raise
    (NOPL)", so nobody later believes natives can run dunders.
  - The frame routine, the collector's ticks and ls_grow's ticks
    allocate nothing and never raise. Ctrl-C and KILL stay in vm_poll.
    tone()'s wait reaches vm_poll, as rdblk's does.
- **Errors stay catchable, and the uncaught text is unchanged.** iigs's
  messages are ef_* in `$FF`, raised through ts_raise_ff_l (ts_raise_m's
  @lff reader), and are ordinary ValueError/TypeError. Every T6a test
  and the oracle keep their output (#93: oracle 35/0).
  *Light:* the plan's Banks section still says every message lives in
  `$FE` (or `$FD`'s ed_*). #22 (lead)'s ef_* rule belongs in that bullet.
- **The bytecode stays private.** TS_BC_VERSION is 8, as on main. Nothing
  writes bytecode, and iigs adds no attribute that exposes it.
- **The GC stays complete.**
  - No new heap type: play()'s buffer is a str.
  - The 8 track roots (vt_buf) are marked in gc_roots.
  - ts_init zeroes the voices and the roots before hp_init (ig_vreset,
    repl.s:54). Pinned by a reset mid-music, including inside gc_sweep,
    and then 2,025 torture collections (#83).
  - play() checks every note, allocates, fills, and writes the root last
    (#49). A rejected play() leaves the old track playing (#83).
  - The frame routine reads only rooted buffers' payloads, and may clear
    a root but never set one. The collector never moves an object
    (#45), so a held pointer stays valid.
  - A busy flag guards re-entry. The verifier saw it set 0 times in
    ~30 M entries: a guard, not a path.
- **Bank rules:** iigs.s is in `$FF` below `$C100` under its assert and
  Banks row. Every soft switch and `$E1` access is long. The bank lint
  covers ef_*. `$FE` is about +1K against T6b's base (59,359 at U6d,
  #91), as the amended plan line says (#67).

**T6b's own commitments**
- **The API is public, and it is now consistent with itself and with its
  reference.**
  - Every name in vars(iigs) is pinned (rom.rs) and appears in Pythia's
    reference (context.rs's test). The reference is 7,195 bytes, under
    the 8,000 cap.
  - `v=` means the same in play, stop and playing (#79).
  - Pitch is one unit end to end: centi-Hz through IGK_CHZ for tone,
    note and track entries, with one message family (#56, #57).
    2,000-1,000,000, and 0 a rest where it is one.
  - The plan's `dir(iigs)` line is now `vars(iigs)`.
- **One mode rule.** Every SHR drawing call checks its colour against
  every line it touches before writing a byte: ig_ccheck in plot, line,
  fill and rect, and clear's 200-line scan. The mouse clamps x by the
  SCB of the pointer's line, in guest_target's units (held at U5, #40).
- **Voices go silent only where a program is over.**
  - ig_hush is in ex_uncaught (before its loud/silent split), Ctrl-C at
    the prompt, py_atprompt, monitor(), and ts_init (ig_vreset).
  - ts_repl's entry ends only tracks (ig_untrack), so a note() runs to
    its deadline under `>>>`'s tick (#40).
  - Only tone's oscillator (tn_on) is on ts_clear_native's list, so a
    caught error, KeyboardInterrupt included, leaves the music playing.
  - Pinned and verified (#59v, #83).
  - *Light:* ig_hush has no guard. Every uncaught error, in any program
    with or without `import iigs`, writes the GLU control and halts
    oscillators 2-9. It does no harm (Palimpsest uses 0-1, and the
    volume nibble is kept), but it is the one path where iigs touches
    the machine before it is used. A one-line `ig_wload` guard, as
    ig_untrack's ig_mon test, would make it true. Open list, not merge.
- **The watchdog is the guarantee.** Every sounding voice has a deadline
  (a note's frames, a track's current note's end, the bell's 13 edges).
  ig_tickv halts anything past it on every counted frame. Frames are
  counted wherever Threadsnake waits or works long: vm_poll, every long
  iigs loop, `>>>` with or without a card, the long line's drain, a
  pause's wait, the driver's wait, the collector, and ls_grow. The
  watchdog pin runs inside a fill (#59v: exactly 3 frames). tone()
  owning oscillator 0 against the bell closes the one two-owner gap
  (#66, #67).
- **Timing holds through drawing and collection.** The drawing pins
  (ig_fc within ±1% of 1,200 real frames under full and phased line,
  fill, clear, rect, hline and hgr) were RED at dc3da9c (903-937, #82)
  and are GREEN at U6c. Tempo across collections on any of five heap
  shapes holds to ≤1 frame (#85). What still slips is named, with
  measured rates, in the deviations: `'x' * n` (~3 frames per 1,000
  characters), `[v] * n` (~1.3 per 1,000), sorted() on big lists, an
  import's compile, Palimpsest's I/O, and play()'s own copy (a frame
  per ~40 notes, which the playing voices lose while tracks started
  together stay together). No note sticks through any of them: the
  deadline ends it at the next tick.
- **Cost, recorded honestly.**
  - After `import iigs`, a loop is +2.3% idle and +2.7% with a voice
    sounding, inside #54's 2.5% and 3%.
  - A collection while music plays is +8.9% (2-tuples) or +9.2%
    (1-tuples). #62 accepted +2.3% on one shape; #81 re-ruled ≤15%,
    and the plan records the measured range per shape.
  - After the music ends a collection is back to idle (#77, U6d).
  - Torture headroom: errors_gen_19 at 94.3% of its budget (#64) is the
    tightest, and goes on the close's list.

**For the close's Open list** (none blocks the merge):
- the DOC advancing per output sample, not per scan line (aliasing above
  ~7.85 kHz is the emulator's, #52);
- ticking ts_copy's long callers (`'x' * n`, `[v] * n`);
- the animation still freezes during a collection, since only the music
  ticks (#47). An incremental GC is a later tier;
- the ig_hush guard and the two comment/plan lines above.

Verdict: T6b holds against its Consequences and its own rulings at
73f8050. The one structural risk the close turned up was the music's
two frame clocks handing off at every drawing call and every
collection. U6c's rule (each sample leaves both clocks agreeing, each
region syncs first, and a lint walks every path) settles it. U6d
settles the same question for play()'s own copy.

## The verifier's final pass

Mailbox #101, on 6de7c8c (U7b), with the timing rows carried over from 73f8050 (U7b touches no timing path):

How it was run:
- clean exports: 73f8050 (full workspace and torture, bench, instruments) and 6de7c8c (U7b: lib, oracle including torture, pythia, bench, trailers, every check U7b could touch);
- the instrument is veru6f.rs (copies in ver-fi, ver-u7b), driven by run_frame; per-instruction stepping, with uncharged reads, only for gaps and costs;
- everything nice'd and run under ulimit.
U7b changes only ig_hush, ig_untrack and two doc lines. So the timing rows from 73f8050 carry over, and its bench is identical row for row.

| Acceptance line / ruling | Measured | Verdict |
|---|---|---|
| Every U1-U6 pin, normal and under torture | 73f8050 `cargo test --workspace`: 19 suites, 812 passed, 0 failed. 6de7c8c: lib 525/0, oracle 35/0 (1,009 s, its torture corpus included), pythia 85/0 | holds |
| The oracle and T6a's tests keep their output | the same runs; 606 programs ran both normal and torture | holds |
| Torture pieces under 70% each | gc_many_functions_b 36,809 / 60,000 = **61.3%**, _a 60.3%, try_hard_classes_a 48.4%, _b 48.3% | holds |
| Torture headroom (#64) | errors_gen_19 **104,040 / 110,000 = 94.6%** (U6a 91.5%, dc3da9c 94.3%); next highest is recursion.py at 59.2% | under budget; for the close's headroom list |
| Bench vs T6a's close (2e4faf5), +3% each | 0.0 to +1.5%: while +0.6, **for +1.5**, call +0.6, call_kw +0.8, gl_read +0.7, gl_builtin +0.6, dict_get +0.6, sorted +0.4, iters +0.6, sorted_key +0.3, raise_keyerror +0.5; append, lower_split, split, raise_hasattr, fmt, fstr, import_math 0. Identical against U1 (0fe1626) | holds; `for` is under #100's "+2% before the import" |
| Boot +1 frame | 59 -> **60** | holds |
| Loop after `import iigs` vs `import math` (+2.5%) | net of each import, 90,000 `i += 1`: 2,903 vs **2,969 (+2.3%)** | holds |
| ... with a voice sounding | **3,001 (+3.4%)**; dc3da9c 2,989 (+3.0%) | holds under #100's +3.5% |
| plot <= 1.1 x poke | (592 - 76) / 10,000 vs (489 - 4) / 10,000: **1.06x** | holds |
| Full-screen fill <= 8 frames | (219 - 76) / 20 = **7.15 frames** | holds |
| A collection while playing, <= +15% (#81); 0% idle | 12,000 `(i, -i)`: math 270.2, idle 270.1, **playing 295.2 (+9.3%)**. 12,000 `(i,)`: idle 260.0, **playing 284.9 (+9.6%)**. The plan records +8.9 / +9.2 (the implementer's run of the same programs); mine are 0.4 points higher | holds |
| #77: no cost once the music ends | after a note that has ended: **270.1** = idle | holds |
| #81: worst gap between collector samples <= ~0.5 frame | while music plays: (i,) **0.361**, (i, -i) 0.361, str(i) 0.300 frame (dc3da9c: 1.195) | holds |
| Tempo through collections, any heap | a looping 30-frame track over 4 collections each of (i,), (i, -i), str(i), i*70000 and [i]: ig_fc **equals** real frames, every note 30 | holds |
| #69/#73: ig_fc over 1,200 frames under each drawer, +-1% | line at 222, 160 and 320 points, line(0,0,319,120), hline horizontal and diagonal, full fill, clear, rect, hgr(), each at 5 phases: **1,200 every time** (dc3da9c 812-995) | holds |
| #69: 80-note track under fills, within 2 frames | every boundary within 1 frame (dc3da9c: 21 late) | holds |
| #76: hands together across a collection inside play() | one collection forced inside play(right) on a 12,000-tuple heap: right minus left boundary histogram {0: 96, +-5: 4}, equal to the control's {0: 112, +-5: 6} (dc3da9c: 275 apart) | holds (GREEN) |
| #88: a growing list keeps the music | #87's comprehension, both shapes: **every note 30** (dc3da9c 35-46, 135 frames lost); list(range(8000)) loses 1 frame in 199 | holds (GREEN) |
| #67: tone after the bell | print('\a'); tone(55000, 60): **61 frames** of 550 Hz (dc3da9c 13) | holds |
| #61: the bell during itself | ig_bon 13 edges; C4/E4/G4 0.056-0.100 in every bell frame; $E1 $12; before any sound it's Palimpsest's ($E1 $02, ig_wload 0) | holds |
| #60: volume nibble | 15/10/7/3/1 give peak ratios exactly n/15; the nibble is kept by note, tone, play, the bell and wavetable | holds |
| #40/#60: >>> rules (6de7c8c) | a track is silent after the prompt; a program's note plays its 200 out; an uncaught 1//0 silences both; a note typed at >>> lasts 89-90 of 90 frames; a play() typed at >>> sounds 0 | holds |
| #49: reset mid-music (6de7c8c) | at 3 points, including inside gc_sweep: roots, vt_on and vc_on zero; 2,025 torture collections intact; a new track evenly timed | holds |
| **U7b: no GLU write without iigs sound** (independent: io_log, $C03C-$C03F writes) | 1//0; import iigs + mouse() + raise; shr/fill/text then a normal end; RecursionError; Ctrl-C in `while True`: **0 writes each**. After real sound then 1//0: 1,143 writes, and every voice is silent | holds |
| U7: stop()/playing() take v= | playing(v=1) False after stop(v=1); stop(w=1) and playing(voice=0) TypeError; stop(1, 2) the parser's arity message; stop(v=8) ValueError | holds |
| U7: the deviations' measured rates | 'x' * n **3.1** frames per 1,000 chars (stated ~3); [v] * n **1.25** per 1,000 (1.3); play()'s copy 97 frames for 4,000 notes and 25 for 1,000, about **1 per 41** (stated 1 per 40) | holds |
| sonata.py on the emulator | both hands from play(): every note 11+1 and 23+1 frames to schedule across 3 rounds; the hands start 1 apart; the first note of each runs 1-2 frames long (the copy pause the deviations name); 21 distinct framebuffers while the palette cycles; ends at >>> | holds |
| paint.py | its pin, example_paint_draws_where_the_mouse_is_dragged, passes in the suite; not driven independently | holds (pin only) |
| Pythia's reference: <= 8,000 bytes, every public call | **7,195 bytes**; names the same 21 calls as `vars(iigs)` on the emulator, exactly | holds |
| Bank trailers (6de7c8c) | $FC 62,884, $FD 39,764, **$FE 59,363** (+986 against U1, inside "about 1K"), $FF 17,244 below $C100 | holds |

Not findings, for the record:
- Under torture only, a collection inside play() loses ~62 frames for every voice. That's gc_poison (TSF_TORTURE only) running unticked, and no normal program runs it.
- veru6d's -1 everywhere is its own counting convention, constant and not a drift.

Every acceptance line is checked once against the running emulator. On my side: **settled.** Scratch is deleted except for the mailbox's referenced programs (ver-b3, ver-gccost).
