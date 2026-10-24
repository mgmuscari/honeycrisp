# Review: accelerator cards, Part 1 (the seam and the ZipGS)

Design: `docs/design/accelerators.md`. Research: `docs/research/accelerators.md`.
Branch `feature/accelerators`, final tip 81b1f59. The full exchange is in
`accelerators-mailbox.md`. Entry numbers collide in a few places, so cite
entries by author as well as number.

## What exists

- **The seam** (`src/accel.rs`): one `Accelerator` trait behind every CPU
  cycle.
  - With no card fitted, every cycle is the old `charge(slow)`. ROM 03 and
    Diagnostic 3.0 boots are bit-identical to `main`.
  - Hooks for data, writes, vectors and DMA are in place, and Part 2 (the
    TWGS) adds to them rather than reshaping them.
- **The card clock:** exact rational edges, 16 speed steps, and a handoff
  pinned never to resume before a motherboard cycle ends.
- **The ZipGS** (`src/accel/zip.rs`):
  - the register sheet at `$C058–$C05F`;
  - a tags-only cache keyed on the FPI's decoded Target;
  - synchronous writes;
  - CPS follow;
  - the paddle, counter, speaker, slot and external delays;
  - its DIP switches, by name.
- **Wiring:**
  - `--accel zip[:MHZ[:KB[:switches]]]`;
  - a launcher row with a Switches menu;
  - a web preference;
  - a status line naming the card and any changed switches.
- **Palimpsest's frame clock** counts the Mega II VBL latch instead of
  reading `$C02E`, a Zip counter-delay trigger. Disk reads count their frames
  and defer only the frame's work.

## Changed by the review

Only changes that altered what shipped are listed.

- **The cache holds tags only, keyed on the decoded Target** (reviewer #3).
  Pythia and `end_line` write fast RAM directly, and shadow copies and
  LC/aux remaps change memory behind the CPU address. A cache holding data
  would have returned stale values. Now a coherence gap can only mistime a
  cycle.
- **Card cycles run `end_line`, and only RAM writes are posted** (reviewer
  #4). Before this, a loop running entirely from cache would have starved
  VBL.
- **The seam hooks were generalised in U1** (reviewer #5), so the TWGS's
  `$BC` bank and vector overlay fit later without reshaping anything.
- **DMA timing** (verifier #18): a disabled or CPS-following Zip ran 14.6%
  and 28.6% off stock once DMA ran. Fixed in 43216b7, and pinned.
- **Synchronous writes by default** (#22, lead #24): BenchMark v5 matches the
  FAQ's measured Zip within 3.5% (5 of 6 tests). The emulator-adjacent
  "single-entry buffer" ran 8–26% fast.
- **The Zip answers its own registers on the card clock** (14742b4): the
  Zip's own utility then reads 8.20 and 16.40 MHz, against 5.41 and 8.51
  before.
- **Off-the-clock register ordering** (reviewer #30): an unlocked Zip that
  was disabled or CPS-following answered at card speed. Fixed in 702d8bf.
- **Hypothesis (c) refuted** (verifier #31, lead #32): "a delay stops cache
  reads, not the clock" made self-test 05 fail at 16 MHz. Its XMAS "failure"
  was the demo going black, not the border breaking. It was reverted, and a
  follow-on patch built on it was caught and reverted with it (b058d1e).
- **Palimpsest stalled a real Zip** (the lead's shipped-binary run). The
  automated suite never saw this. vm_vbl polled `$C02E` about every 70 µs,
  so the counter delay never lapsed and the loop ran at 1.00×. Maddy chose
  U8, the switches, and U9, the clock off `$C02E`.
- **U9 exposed a clock bug.** During disk reads the old clock undercounted
  10.7×. A deck pin and `docs/deck.md`'s "about 3 seconds" re-import rested
  on it (actually 33.5 s and 39.0 s). Both were re-pinned on real frames.
- **U10's fix made the clock worse** (verifier #40): it held the latch, so
  guest ticks saw 1/40 of real time across a read. U11 counts frames at the
  yields and at each address field, and defers only the work. The clock now
  sees 39%, with import time unchanged.

## Verified (verifier; final gate on 81b1f59)

| Check | Result |
|---|---|
| Identity: no card = `main` | ticks, Mega II cycles and framebuffer, ROM 03 and Diagnostic 3.0; pins fail on a one-tick change |
| Card clock | 1–20 MHz × 16 steps, no drift; handoff never early (400k random stalls) |
| Zip registers | every row of the sheet; all 8 DIP defaults per the manual |
| A transparent Zip = stock | every delay trigger, DMA interleaved; the expiry control diverges as expected |
| ROM 01 self-test oracle | with the counter delay off, fails 05; with it on, gets past 05 to fail 0B or 0C; disabled, passes; at 7, 8, 10 and 16 MHz |
| BenchMark v5 (FAQ Q18) | stock/Zip ratios within ±10% (String, F1, F2, Int) and ±15% (Sieve, Fib); the 1-entry buffer fails the pin |
| The Zip's own utility | no card → "no ZipGS"; 12.30 MHz/16K and 16.40 MHz/64K |
| FTA XMAS demo | the Split Demo on screen in both runs; with the counter delay off, CPS on = stock and CPS off stops the bars at the edge |
| Wiring | desktop `--accel` and status; web e2e 9/9 (muted) |
| Palimpsest | default-switch Zip 3.35×; iigs.ticks agrees with host time to the frame; input, wait and deck-timer counts match b058d1e; deck import 2,526 frames (= b058d1e) |
| Lead's shipped-binary run (81b1f59) | the same loop: 287 ticks stock, 85 at `zip:16:64` (3.38×), 85 with `nocounter` |

## Known limits and open items

- **FAQ Q1 (XMAS needs CPS follow)** reproduces only with the counter delay
  off. At the default switches the demo's `$C02E` polling keeps the Zip
  delayed. On the real card this is unresolved.
- **[INF] parameters** that only the benchmark checks: the Zip's cache
  organisation, write timing, how a speed step is produced, and the
  slot-delay addresses. No real card or logic analyzer is available.
- **The 16 MHz BenchMark is sensitive to the sub-tick handoff rule.**
  Rounding up instead of down moved Fib by −18%. The floor rule is pinned
  correct, but this is where model error would show first.
- **Disk-read clock:** guest ticks see 39% of real time across a read. The
  rest is lost in seek and spin-up waits; counting there cost 1.3% of import
  time. Documented in `docs/threadsnake-deviations.md`. Pythia's 30 s EXEC
  timeout still counts one frame per check during a read, so it fires late,
  never early.
- **Not clicked by hand:** the launcher's Accelerator row and Switches menu.
- **Queued as separate work (Maddy, 2026-10-24):**
  - the ADB model never delivers Control-Command-Esc, so no CDA opens from
    the keyboard;
  - stock BenchMark runs 7–8% fast on Sieve and Fib against the FAQ's real
    ROM 01 machine.
- **Part 2, the TransWarp GS from its schematic,** needs its own design:
  - the real 1.8S ROM (user-supplied);
  - the GAL JEDECs executed as logic;
  - the XC2064 bitstream decoded from the ROM.
