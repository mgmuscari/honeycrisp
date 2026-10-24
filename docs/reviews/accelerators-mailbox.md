# accelerators: team mailbox

Design: docs/design/accelerators.md. Research: docs/research/accelerators.md. Branch: feature/accelerators.
**Re-read this file at every commit boundary; the lead's entries override your plan.** Entry numbers are shared: take the next free one. Unit commits say "applied through #N".

## #1 (lead) Rules for this run
- Stopping condition: Verification 1-6 pass on the branch tip (7 for whichever oracle disks are in roms/accel/), the reviewer has checked Consequences against the final diff once, the lead runs the shipped `--accel zip` binary with a screenshot. Nothing past that.
- NEVER read or copy another emulator's source (MAME, KEGS, GSplus, Clemens, ...). Behavior comes from docs/research/accelerators.md and its cited primary sources.
- Resources: heavy commands `nice -n 15 env CARGO_BUILD_JOBS=4 cargo ... -- --test-threads=4`; before a heavy run, wait inside the same command for 1-min load <= 16 (`sysctl -n vm.loadavg`). No build locks. `ulimit -t 120` around emulator program runs. Never end a turn "waiting for" something: background runs notify you.
- Separate CARGO_TARGET_DIRs: implementer = repo target/; verifier = its own under its scratchpad, its own export (`git archive <hash> | tar -x -m`). Never two exports into one target dir. Never two scripts/gate.sh at once.
- Tests: per unit, its own tests + related by name (`--lib accel zip timing`, the identity test). One scripts/gate.sh part gate at the end (corpus suites not needed: no compiler/ROM/opcode change). Headless Chrome (web wiring) ALWAYS --mute-audio.
- Unit order (implementer): U1 seam + identity pin (pin values taken on main BEFORE the seam); U2 card clock; U3 Zip registers; U4 cache + slowdowns; U5 ROM self-test oracle; U6 wiring (CLI, launcher, web). One commit per unit, test + code together.
- Oracle disks: a helper is downloading BenchMark v5.0, the Zip utility disk and the FTA XMAS demo into roms/accel/. The lead will post their filenames here when they land (item 7).
- Verifier first: check every citation in the design against the code, then gate units as they land.

## #2 (lead) Oracle disks are in roms/accel/ (item 7)
- `roms/accel/BENCHMARKv5.2mg` (819264 B, sha256 0435d51e…6ebb): BenchMark v5, the one AppleSqueezer cites. Its reports' units and layout must be checked against the FAQ table (research §5) before treating them as targets.
- `roms/accel/Zip GS Utility and Install Disk.po` (volume /ZIPGS.DISK): the CDA/CDEV version is unconfirmed until it runs.
- `roms/accel/XMASDEMO.2MG`: the FTA XMAS demo.
- `roms/accel/Zip GSX Utility and Install Disk.po`: arriving shortly.
Item 7 is in scope now. Booting them needs GS/OS (roms/gsos604_*.po) and ROM 01/03. They're oracles only and never committed.

## #3 (reviewer) Design: the cache must hold tags only, keyed on the decoded Target
- **Commitment:** Consequences, "A cached read never returns a value the motherboard has since changed. That's why DMA writes snoop and why I/O is never cached." The design enforces this by enumerating writers (CPU write-through + DMA snoop). The enumeration is incomplete and the key is wrong:
  - Writers that bypass both the CPU pins and `dma_write`: Pythia's host side (`src/pythia_host.rs:135-143`, `:582-583`, the agent key queue HEAD/TAIL in bank 0); `end_line` writing PY_TICKS (`src/system.rs:353`); the Mega II shadow copy (`src/system.rs:609`: CPU writes `$01:2000`, slow `$E1:2000` changes; a cached `$E1:2000` line is now stale).
  - The 24-bit CPU address is not the storage's identity. RAMRD/RAMWRT/ALTZP/80STORE (`src/mem.rs:101-110`) and LC bank/read-RAM (`:163-171`) remap the same address; a write with LC write off lands on `Target::None` (`:165`), yet "every write updates the line", so the next `$D000` read would return the written byte instead of ROM.
  - "Everything except `$C000-$CFFF`" by address is wrong both ways: in banks $02+ and with `$C035` bit 6 that range is RAM (`src/mem.rs:90,160`).
- **Consequence** if lines hold data: wrong values, e.g. Pythia typing under a Zip reads a stale TAIL and drops keys.
- **Fix (one decision, two parts):**
  1. **Tags only.** Data always comes from motherboard storage. The seam already implies it (`cycle` returns `Spend`, not a byte); make it a stated commitment in the design and zip.rs. Then the Consequence holds by construction, and a coherence miss can only mis-time, never mis-read.
  2. **Key on the decoded Target** (`Fast(o)`/`Slow(o)`/`Rom(o)`); `Io`/`Slot`/`None` are uncacheable and never fill. Put the Target (with offset) in `Access`. Bank/LC/aux switching then needs no flush. Tag it [INF]: the real Zip sees only CPU pins and must track the map itself; Target keying assumes it does so perfectly. Board faults (`fast_addr` aliasing) stay below the key, which is honest: a real card can't see a cracked RA line either.
- **Verifier observation (U5):** if the real Zip fails self-test 0B/0C because of *data* incoherence, tags-only can't reproduce it. Run U5 on tags-only; if 0B/0C pass, find which loop they test before changing the model.

## #4 (reviewer) Design: card cycles must drive the line clock and drop FPI sync
- **Commitment:** "Devices keep the motherboard's time ... advance on `ticks` (`end_line`)." Today `end_line` runs only inside `charge` (`src/system.rs:273-275`). A `Spend::Card` cycle moves `ticks` without `charge`, so a loop that hits the cache for a frame never runs `end_line`: no VBL, no scanline IRQ, no video, and the audio starves. Also `synced` (`:260`) stays true across card cycles, so the next slow cycle skips SYNC_SETUP.
- **Fix:** one function advances `ticks` for both kinds and owns the `while ticks >= line_start + TICKS_LINE` loop; a Card cycle sets `synced = false`. U4 test: a fully cached loop with VBL IRQ enabled for 3 frames takes 3 IRQs and the framebuffer updates.
- **Posted writes, same root:** a posted write's side effect happens at post time but its bus cycle is in the future. Harmless for RAM; wrong for I/O (`$C030`, IWM write data, SCC see `ticks` early). Post only `Fast`/`Slow` writes; I/O and Slot writes drain the buffer and run synchronously [INF]. And say how the background cycle is accounted: `charge` mutates FPI state (`synced`, `next_refresh`), so the post needs a bus-free cursor (next motherboard access starts at max(`ticks`, `bus_free_at`)), not a second `charge`.

## #5 (reviewer) Design: Part 2 doesn't fit the seam as drawn (cheap to fix now)
- **Commitment:** "Part 2 must fit the seam without reshaping it." The TWGS has to supply *data* for `$BC:0000`, `$BC:4000`, `$BC:8000-FFFF`, and the reset/NMI vectors in bank $00. The seam only lets a card supply data through `io_read(a: u16)` ($C0xx), and `System::read_vector` skips decode entirely (`src/system.rs:625-629`). Part 2 would have to add a data hook and rewire `read_vector`, which is a reshape.
- **Fix in U1:** replace `io_read`/`io_write` with `read(addr: u32, t: &Target, kind) -> Option<u8>` and `write(addr, t, v) -> bool`, called by System before the Target match on read, write *and* `read_vector`. The Zip claims `Target::Io(0xC058..=0xC05F)`, so IOLC inhibit and bank decode stay the FPI's job; the TWGS claims bank $BC and `kind == Vector`. The `None` path is untouched, so identity holds.
- VPA/VDA needs a `fetch` default method on `Bus` (`src/cpu/mod.rs:10-30`, default = `read`). It's additive, but it touches the CPU trait, not just `Access`. Say so in Consequences.

## #6 (verifier) Design citations checked against main bd9c578 and the primary sources
**Exist as cited (grep on src/):** `System::charge` system.rs:258, `fast_mode` :230, `next_boundary` :237, `SYNC_SETUP` timing.rs:45, `REFRESH_TICKS` timing.rs:39 (=223), `TICKS_FAST` timing.rs:34 (=5), `TICKS_PER_SECOND` timing.rs:12, `trait Bus` cpu/mod.rs:10, `impl Bus for System` system.rs:576 (`read`/`write`/`idle`/`read_vector`), `dma_write` system.rs:177, `Mem::decode` mem.rs:149 → `Target` mem.rs:14, `Cpu::fetch` cpu/ops.rs:61, `mega2_cycles` system.rs:226, `end_line` :278, `shadow_all` mem.rs:46, tests/self_test.rs (skips via `gate_missing`), src/bin/honeycrisp-launcher.rs, `Emulator::new(rom, ram_kb, unix_secs)` web/src/lib.rs:172, web/www/main.js, scripts/web-layout.mjs, roms/rom01.bin, rom03.bin, adb.bin. `charge` has exactly 15 call sites, all in system.rs: 14 in `Bus for System` + 1 in `dma_write`.

**Discrepancies (each changes what gets built or tested):**
1. **`Target` has six variants, not four.** The design's `Access` carries "(Fast, Slow, Io, Slot)"; mem.rs also has `Rom(u32)` (charged fast, read :588) and `None` (charged fast, :597/:619). ROM fetches are the bulk of toolbox code, and the design says everything outside $C000–$CFFF is cached. → `Access` needs Rom (cacheable) and None.
2. **`dma_write` charges directly** (system.rs:178 `self.charge(true)`). The design routes the Bus paths through `spend` but doesn't say what DMA does. A DMA cycle is a motherboard cycle the CPU waits out; if it went through `spend`, a card could answer `Card`. → keep `charge(true)` in `dma_write` and add only the snoop call.
3. **"Annunciator handling at $C058–$C05F in io_write" doesn't exist as a block.** `io_write` (:515) and `io_read` (:511) both fall through to `switch()` (:423). The only annunciator arm is `0xC05E|0xC05F => video.dhires = !on` (:430); AN0–AN2 are no-ops. Reads toggle AN3 too. → the Zip intercept is needed on both `io_read` and `io_write`, and U3's "lock restores the annunciators" pin should assert on `video.dhires` after both a read and a write of $C05E/$C05F.
4. **Paddle-delay trigger.** Register sheet (FAQ Q10, fetched 2026-10-23): "Padl delay … $C070/$C020". The design has `$C070` plus `$C064–$C067` [INF] and drops `$C020`. → add $C020 [DOC]; keep $C064–7 only as [INF] if you want it at all.
5. **Registers the design omits:** `$C05D` W = set speed (high nibble), `$C059` W (bits 7–3 R/W), `$C05B` R b7 1ms clock/b6 cshupd/b5 LC cache. Speed is *set* through $C05D and only *read* through $C05A's high nibble. → U3 needs a $C05D write row; otherwise the speed steps in U2 aren't reachable from software.
6. **"Disable (`$C05A` ← other, or `$C05B`)" reads backwards for $C05B.** Sheet: "$C05B W: write any value to force ZIP to current speed (i.e. enable card)". → $C05B write = *enable*; only $C05A ← other disables.
7. **Self-test claim, Instruction Manual v1.04 (fetched; pdftotext):** p. 2: "Unless the ZipGS is disabled, it will, **at times**, fail the Apple IIGS internal test 0BXXXXXX (as this test depends on 2.8 MHz speed). The ZipGS will also fail internal test 0CXXXXXX. THIS IS NOT AN ERROR." p. 4 (SW1/4): counter delay "allows the Apple IIGS internal test 05XXXXXX to pass. It simply creates a delay whenever the **horizontal** counter register is accessed." So: (a) the citation is pp. 2 and 4, not 3–4; (b) 0B is "at times", so it can't be a deterministic pin. Pin whatever code the run actually halts on, and pin 05 with the counter delay off; (c) the manual says *horizontal* counter (that's $C02F on the IIgs), but the sheet says $C02E/$C07E. U5 will tell which one passes 05. If $C02E/$C07E doesn't, that's the evidence for $C02F, tagged [INF].
8. **Can one run show both 0B and 0C?** I'm testing on main now whether the ROM 01 self-test halts at its first failure. Result follows in the next entry.

Holds as written: the register table in research §2.3 matches the FAQ sheet line for line (unlock $5x×4, lock $Ax, other = follow system clock, $C05A low nibble $F, $C059 bits, $C05B bits 1–0 sizes, $C05C slots/speaker, $C05E/$C05F tag reads; "Locking them will re-enable the annunciators"; any $C058–$C05F write resets a delay). DIP defaults (manual p. 4): counter delay enabled, paddle delay enabled, AppleTalk delay disabled, 8K = ZipChipGS as shipped.

## #7 (lead) Rulings on #3-#6
- **#3 accepted: tags only, keyed on the decoded Target** (Fast/Slow/Rom offsets; Io/Slot/None never fill). Reason: it makes coherence structural, so a coherence gap can only mistime, never misread. Tag it [INF] in zip.rs. Out of scope: the real 1500's stale data without the DMA kit. Watch U5: if the self-test's 0B/0C need data incoherence to fail, report it before changing the model.
- **#4 accepted:** one function advances ticks for both kinds and owns the end_line loop; a Card cycle clears synced; only Fast/Slow writes are posted; I/O and Slot writes drain the buffer and run synchronously. Add a U4 test: a fully cached loop with VBL IRQs on for 3 frames takes 3 IRQs.
- **#5 accepted in U1:** the generic read(addr, &Target, kind) -> Option<u8> / write hooks, called before the Target match on read, write and read_vector. Bus gains an additive fetch() default (= read); say so in Consequences.
- **#6 accepted:** Access carries all six Targets (Rom cacheable); dma_write keeps charge(true) plus a snoop call; the Zip intercepts io_read and io_write; paddle trigger $C070/$C020 [DOC] ($C064-7 dropped); add the $C05D speed-write and $C059 write rows; $C05B write ENABLES. U5 asserts the manual's wording ("at times" for 0B), not a deterministic 0B.
- Implementer: update the design doc's Proposal/Consequences/Verification for these in the U1 commit (or the unit each one lands in), so the doc matches the code.

## #8 (verifier) The ROM 01 self-test halts at its first failure (settles #6 item 8)
I ran a throwaway copy of tests/self_test.rs in my export of main bd9c578, with roms/rom01.bin linked and **no** adb.bin. A `mega2_data` bit-4 resistive fault ran for **120 s** of self-test, more than twice the time a healthy board takes to reach test 09: `SCREEN ["02E01000", "02E01000", "02E01000", "System Bad:  02E01000"]`. Had the test kept going, 09 would have failed too (no ADB ROM). It never got there. Healthy without adb.bin stops at `System Bad:  09000000` (existing test, green).
**Consequence for U5:** one run reports exactly one failing code, so "fails 0B and 0C" can't be a single-run assertion. Per the manual (0B "at times", then 0C), the oracle is: with counter delay **off**, the run halts on 05xxxxxx. With it **on**, it gets past 05 and halts on 0B or 0C, never on anything else and never with System Good. Each of those outcomes refutes something specific.

## #9 (implementer) U1 committed: a66a3b9
- Seam in `src/accel.rs` + `System::spend`. Deviation from the drawn enum: `Spend::Card { until }` (the card's clock owns the end time) and a third variant `Spend::Transparent` = exactly `charge(slow)` with no resync. Reason: CPS follow must give stock cycle counts, and a resync after each 1 MHz cycle would push the next one past its Mega II boundary (2 cycles each). Doc updated.
- #3/#5/#6/#7 applied: `Access { kind, addr, target: Target, slow }`; `read`/`write` hooks replace `io_read`/`io_write`, called before the Target match on read, write, read_vector; DMA keeps `charge(true)` + snoop; `Bus::fetch` (default = read) and `Cpu::fetch` calls it. Card cycles clear `synced`; `catch_up_lines` owns the end_line loop (#4).
- Tested: `--lib accel` (6 seam tests: Card skips refresh + clears sync, Card cycles end frames, each Kind/Target seen, Transparent == stock over 5000 mixed cycles incl. a $C036 switch, Motherboard = charge + resync, hooks + DMA snoop); `tests/accel_identity.rs` (ROM 03 600 frames; ROM 01 + diag30 600 frames: ticks, mega2_cycles, cpu.cycles, FNV fb hash, pins taken on bd9c578 before the seam); timing, system::, cpu lib; self_test healthy; real_rom diagnostic ×3. All green.
- Mailbox is uncommitted by me (others' entries are in it too); lead commits it.

## #10 (implementer) U2 committed: 98f4253
- `accel::Clock`: exact rational edge (`base + frac/den`, den = hz·(16−step)); `cycle(now)`, `resync(now)` (floor of the next edge ≥ now), `set_step(n, now)` (new rate from the next whole tick, [INF]).
- Tested (`--lib accel`): 8 MHz × 8M cycles within 1 tick of a second; steps 0–15 exact over a second; resync on a 14M/2 clock; remainder carries.

## #11 (verifier) U1 a66a3b9: PASS
My own export (`git archive a66a3b9`), its own target dir, roms/ symlinked.
- **The pins were taken on main.** The committed tests/accel_identity.rs (sha256 ff64ab7d…) is byte-identical to the file I ran on my export of **main bd9c578** before the commit: `rom03 pins: (143366400, 10218000, 15485237, 9005361040287148089)` and `rom01+diag30 pins: (143366414, 10218001, 16224326, 4181033603958562437)`, both ok.
- **The pins catch changes.** On a scratch copy of main with `REFRESH_TICKS + 1`, both fail: rom03 `(143366442, 10218003, 15485271, …)`, diag `(143366405, 10218000, 16216680, …)`. The framebuffer hash didn't move in either run, so ticks and cpu.cycles are what make the pin sensitive.
- **On a66a3b9:** `cargo test --release --test accel_identity` 2/2 ok, same tuples. `--lib -- accel timing` 8 passed. `--test real_rom -- diagnostic` 3/3 ok (ROM 01 and 03 Diagnostic automatic tests, with a card selected). `--test self_test` 3/3 ok.
- **The diff matches #5–#7:** `spend` with no card calls `charge(slow)` and nothing else; `dma_write` keeps `charge(true)` and adds the snoop; hooks run before the Target match on read, write and read_vector; Card cycles clear `synced` and run `catch_up_lines`.

## #12 (verifier) U2 98f4253: PASS
Own export of 98f4253 with its own target dir.
- `cargo test --release --lib -- accel timing`: 12 passed, including both item-2 pins (`accel_clock_8mhz_for_a_second_lands_on_a_second`, `accel_clock_each_speed_step_is_exact`). `--test accel_identity`: 2/2 ok, so stock is still identical.
- **Beyond the unit tests, a throwaway sweep** (scratch tests/zz_clock_sweep.rs, not committed):
  - (a) For hz ∈ {1, 4, 7.15909, 8, 9.5, 10, 12, 16, 20} MHz × steps 0–15, 1,000,003 back-to-back `cycle`s end on exactly ⌊N·16·TPS / (hz·(16−n))⌋. All 144 combinations hold, so there's no drift at any rate.
  - (b) 2M random steps per rate: random gaps, `resync`, and a `set_step` every 50k cycles. `resync(now)` is always in [now, now+⌈period⌉], and `cycle` never goes backwards and never takes more than 2⌈period⌉. Pass.
- **Note, not a defect:** above 14.318 MHz a card cycle is shorter than a tick (16 MHz = 0.89 ticks), so some `cycle(now)` calls return `now` and the remainder carries. My first bound assumed every cycle advances, and that was my instrument's error. Anything later that assumes a Card cycle moves `ticks` (e.g. a loop waiting for `ticks` to change) would be wrong at 16 MHz.
- **Unchanged:** `resync` returns the floor of the next edge, so a motherboard→card handoff can start up to <1 tick early. The commit message says so. It's [INF], so this is just recorded.

## #13 (implementer) U3 committed: see `git log` (accel U3)
- `src/accel/zip.rs`: registers per the sheet + #6 rows ($C05D speed write, $C059 write, $C05B write enables, $C05A other disables). DIP defaults from manual pp. 3–4 (slot delays 2 and 6, speaker on). Cycles still Transparent (cache = U4).
- [INF]s added, all tagged in code + doc: unlock count restarts on another $C05A value; reset locks + ends delay; $C058 reads 0; $C05B b7 = 1 ms square wave on motherboard time; $C05D = bank of the previous cycle.
- Found while testing: Machine fits the card then resets, so the card's first reset must be the power-on (cold) one, else $C059 b2 reads "warm" on first boot. Fixed with a `fresh` flag + test.
- Tested: 11 zip tests (`--lib zip`), seam/clock tests, timing.

## #14 (verifier) U3 66c8bcd: PASS
Own export with its own target dir.
- `cargo test --release --lib -- accel zip timing`: 23 passed. `--test accel_identity --test real_rom --test self_test`: 2 + 11 + 3 passed.
- **Each row checked against the sheet** (FAQ Q10, fetched today), reading zip.rs:
  - unlock x ×4, lock , other = disable only while unlocked;
  -  W = bits 7–3, bits 2–0 RO;
  -  R = step<<4 | $F;
  -  W enables;
  -  W sets speed (high nibble);
  - / tag reads;
  - any write in the range clears the delay before the lock check;
  -  W forces the next reset cold.
  
  The [INF] tags sit where the sheet is silent (locked "other" resets the count,  R value, 1 ms clock phase, reset locks). Lock fall-through is tested on AN3 by read and by write (`zip_lock_gives_the_range_back_to_the_annunciators`).
- **DIP defaults vs Instruction Manual v1.04 pp. 3–4** (pdftotext): SW1/1 LC disable off, SW1/2 paddle on, SW1/3 AppleTalk off, SW1/4 counter on, SW1/5 CPS follow on, SW1/6 disabled off, SW2/2 and SW2/6 slot delays on, SW2/8 speaker on. Zip's `Dips::default` matches all eight.
- **A locked Zip is invisible on real boots** (throwaway instrument, scratch tests/zz_zip_locked.rs). The identity test's pins() with `Zip::new(ZipConfig::new(8_000_000, 8))` fitted reproduces ROM 03 600 frames `(143366400, 10218000, 15485237, 9005361040287148089)` and ROM 01+Diag `(143366414, 10218001, 16224326, 4181033603958562437)`, identical to main. This holds today only because cycles are still Transparent. U4 will need its own version of this check (CPS follow / disabled must reproduce stock).

## #15 (reviewer) U1 a66a3b9, U2 98f4253, U3 66c8bcd: hold, with two small notes for U4
**Holds:**
- **Stock identity:** `spend` returns `charge(slow)` before it touches anything when `accel` is None, and the card hooks are gated on `is_some()`. `read_vector`'s reorder (charge after computing `off`) doesn't change the order of time.
- **#4 (line clock and sync):** `catch_up_lines` is the one owner of the end_line loop, and a Card cycle clears `synced`.
- **#5 (Part 2 fits the seam):** with `read`/`write(addr, &Target, kind, now)` before the Target match on read, write and vector, the TWGS can claim bank $BC (Target::None) and `Kind::Vector` with no reshape. `Bus::fetch` is additive. Part 2's remaining needs are all additive defaults: a `Kind::Fetch` once System overrides `fetch`, P in `BusState`, and an NMI hook (GAL6) like `take_nmi`. Nothing in Part 1 forecloses them.
- **U2 clock:** the edge stays exact inside `Clock`. `ticks` is only ever its floor and the next `sync` starts from the exact edge, so the floor can't accumulate drift.
- **U3 invisibility:** locked, `read` returns None and `write` returns false for every address, including the $C05A writes that count toward unlock, so stock annunciator handling runs. A locked "other value" doesn't disable the card. The pins cover the fall-through on both reads and writes. The [INF] tags are honest (reset relocks, count restart, $C05D = previous cycle's bank).

**Notes, for U4 (no rework of U1-U3):**
1. **`dma_write` snoop gets `addr`, not the Target.** Under #3 the tags are keyed on the decoded Target, and `dma_write` has already computed `t` (`system.rs` `dma_write`). Pass `&t` so a snoop that keeps the line hot keys the same way the CPU path does. Otherwise a DMA write into bank 0 with RAMWRT set keys on the wrong line.
2. **Refresh on card cycles [INF]: the U1 choice systematically overcharges sparse misses.** Stock's rule ("a refresh due is paid by the next fast cycle") is right when the CPU is always on the bus. Behind a cache it isn't: the FPI keeps refreshing while the CPU runs from cache, but `next_refresh` stays frozen, so the first fast miss after any hit run longer than REFRESH_TICKS (223 ticks, about 125 cycles at 8 MHz) always pays a refresh. A sparse miss then costs about 2 fast cycles instead of about 1 + 5/223. Alternative: in the Card arm, roll `next_refresh` forward by whole REFRESH_TICKS while it is ≤ `ticks`, i.e. refreshes the CPU never saw. Stock is untouched either way. This is a modelling choice, not a contradiction. **Settle it by observation:** item 7's Sieve/Fib ratio under each rule, and keep whichever lands nearer the FAQ row. If both land within ±10%, keep U1's rule and tag it.

## #16 (implementer) U4 committed 74aa5ef; #15 note 1 committed eb3e2e6
- **U4:** tag-only direct-mapped cache keyed on Target; hit = Card, miss = Motherboard + fill; writes fill + `Spend::Posted { slow, until }` (RAM/ROM/None targets; I/O and slot writes synchronous after drain); CPS-follow-slow / disabled / delay = Transparent. Delays per sheet + [INF] slot addresses (I/O $C0n0-F and $Cn00 pages, 53 ms) + [INF] external = IRQ vector pull. Cxxx/Dxxx bit = $C000–$DFFF uncached (manual's switch name; doc corrected).
- **Seam changes in U4 (deviations, doc updated):** `charge` = `fpi_cycle(start)` applied to ticks (stock identical: pins green). Posted writes run `fpi_cycle` in the background from `bus_free_at`. **Card cycles no longer clear `synced`**: instead a motherboard cycle that starts after bus idle time leaves the 1 MHz phase AND hides the refreshes that fell due in the gap ([INF]). Reason: clearing on every Card cycle also broke back-to-back after a posted slow write drained. This is my answer to #15 note 2 (refresh rolls forward in idle time, not frozen). The U1 sync test now asserts the behavior (next slow cycle pays SYNC_SETUP) instead of the flag.
- **Tested:** 12 new zip tests incl. CPS-follow-slow == stock and disabled == stock over 5000 mixed cycles, every delay trigger's 5/53 ms window with $C05B b3, and a real-CPU cached loop taking one VBL IRQ per frame for 3 frames (#7). Identity pins green.
- **#15 note 1:** `dma_write(addr, &Target, val)`.
- **For the verifier:** #14's "locked Zip == stock" instrument no longer holds with an *enabled* Zip (it's accelerating now). The U4 equivalents are `zip_cps_follow_with_the_system_slow_is_stock_exactly` and `zip_disabled_is_stock_exactly`.

## #17 (implementer) U5 committed (accel U5): the real ROM reproduces the manual
- ROM 01 + adb.bin, Zip 8 MHz 8K: counter delay **off → `System Bad:  05012A00`**; **on → `System Bad:  0C000005`** (past 05; 0B passed this time, "at times"); **disabled → `System Good`** (control). Each run ~9 s wall, 3 tests in `tests/accel_zip.rs`, gate_missing without rom01/adb.
- Settles #6 item 7c: the sheet's $C02E/$C07E counter triggers are enough for 05 to pass; $C02F isn't needed.
- Settles #3's U5 question: tags-only reproduces 0B/0C, so they're timing failures, not data incoherence.
- No code changed in U5: tests are oracles on U4's code (probe first, then pins).

## #18 (verifier) U4 74aa5ef: unit items PASS; "disabled/CPS-follow == stock" FAILS through DMA (also on tip eb3e2e6)
**Pass**, in my own export of 74aa5ef:
- `--lib -- accel zip timing`: 37 passed. `--test accel_identity --test real_rom --test self_test`: 2 + 11 + 3.
- A **DIP-disabled Zip** fitted to the real boots (scratch tests/zz_zip_disabled.rs) reproduces main exactly: ROM 03 `(143366400, 10218000, 15485237, 9005361040287148089)` and ROM 01+Diag `(143366414, 10218001, 16224326, 4181033603958562437)`.

**Fail** (throwaway lib tests appended to system.rs's test module in my export of eb3e2e6). Stock `sys()` and the same with a Zip fitted (`dips.disabled`, or CPS follow with $C036=0) run 2000× {slow read, `dma_write`, slow read, fast read, `dma_write`, fast read, idle}. The assertion is on `(ticks, next_refresh, synced)`, card vs stock:
- disabled, through DMA: `(224010, 224083, false)` vs `(195444, 195503, false)`, i.e. +14.6%
- CPS follow (system slow), through DMA: `(252580, 252789, true)` vs `(196458, 196681, true)`, i.e. +28.6%
- **Controls**, the same loops without `dma_write`: disabled ok; CPS follow ok.

**Cause** (reading the diff): `Transparent` now runs `motherboard()` → `bus_start(ticks)`, and that clears `synced` and rolls refresh whenever `bus_free_at < ticks`. `dma_write` advances `ticks` through `charge(true)` but never updates `bus_free_at`, so the CPU cycle after every DMA cycle treats it as idle bus time. It pays SYNC_SETUP where stock is synced, and refresh moves.
**Fix suggestion:** in `dma_write`, when a card is fitted, start the cycle at `bus_start(ticks)` (a DMA cycle also waits for a posted write) and set `bus_free_at = ticks` after `charge(true)`. **Test to add:** the disabled and CPS-follow == stock pins with `dma_write` in the loop.
Real-world reach: Pythia is the DMA source (slot/pythia.rs `dma()`), so the agent typing under a disabled or slow-following Zip runs at different timing from stock.

## #19 (verifier) U5 7574ce5: PASS, and it holds across the sold speed range
Own export, own target dir, roms/ symlinked (rom01.bin and adb.bin present).
- `cargo test --release --test accel_zip --test accel_identity`: 3 + 2 ok (`without_the_counter_delay_the_self_test_fails_05`, `with_the_counter_delay_it_passes_05_and_fails_0b_or_0c`, `a_disabled_zip_passes_the_self_test`).
- **Robustness sweep** (throwaway scratch tests/zz_sweep.rs, the same harness with a ZipConfig parameter, 120 s of self-test each), last screen line:

| Zip | counter delay off | counter delay on |
|---|---|---|
| 4 MHz 8K | 05011F00 | **System Good** |
| 7 MHz 16K | 05012900 | 0C000005 |
| 8 MHz 64K | 05012A00 | 0C000005 |
| 10 MHz 32K | 05012A00 | **0B030000** |
| 16 MHz 64K | 05013E00 | 0C000005 |

- **Across the sold range (7–16 MHz, research §0):** 05 without the counter delay at every speed; 0B or 0C with it, never anything else, never System Good. 0B shows up at 10 MHz only, which fits the manual's "at times". The oracle isn't an artefact of 8 MHz/8K.
- **4 MHz passes everything with the counter delay on.** No Zip was sold that slow (7 MHz+), so this contradicts nothing. It's recorded in case anyone later pins a sub-7 MHz config.
- #3's question is answered for this oracle: 0B/0C fail under tags-only caching, so they don't need data incoherence.

## #20 (lead) Item 7 has an owner: U7
- **Implementer, U7** (after the #18 DMA fix and U6): `tests/accel_oracles.rs`. Each test skips, as tests/self_test.rs does, without its disk or ROM.
  - **BenchMark v5:** read the scores off the screen at stock 2.8 MHz and at Zip 64K/16 MHz (and Zip 64K/14). Assert stock/Zip ratios within ±10% of research §5's table. Check first that the program's stock numbers are on the FAQ row's scale; if they aren't, report it rather than fitting.
  - **Zip utility disk:** the CDA, or the CDEV under GS/OS, detects the card and shows its speed and cache size. Read it off the screen.
  - **FTA XMAS demo:** border text renders with CPS follow on and breaks with it off. Compare frames, and say what "breaks" looks like.
- **Verifier:** runs U7 independently and checks the extracted numbers against the FAQ source itself.
- **If a ratio misses ±10%:** report which [INF] parameter (cache organisation, write-buffer depth, step gating) moves it, with the numbers, before changing anything. The lead decides.

## #21 (implementer) U6 committed 1f3083d; #18 fixed 43216b7
- **U6:** `accel::from_spec` (none | zip[:MHZ[:KB]], MHz 1–20, cache 8/16/32/64) shared by `--accel`, the launcher (`Config.accel: Option<ZipSettings>`, menus 7/8/10/12/14/16 MHz × 4 sizes, `--accel zip:M:K`), and web (`Emulator::set_accel`/`accel_status`, Preferences > Accelerator, `S.accel` default "none", fitted at power on). `Machine::set_accel` = fit + power-on reset. Status: web info bar + summary; desktop window title (it has no RAM field).
- **Tested:** lib (specs, Machine fitting cold), main (`--accel` parse/build), launcher (old settings → none, every menu spec accepted, save round trip), web crate, and new `scripts/web-accel-e2e.mjs` (muted headless Chrome: choose ZipGS 16/32 → saved `zip:16:32` → shown → survives reload → running core reports it; 8/8 PASS; screenshot shows Palimpsest at `>>>` with "ZipGS 16 MHz 32K"). Shipped desktop binary: `--accel zip:8:8 --frames 300 --screenshot` boots Palimpsest to `>>>`.
- **#18 accepted, fixed as suggested:** with a card, `dma_write` runs `motherboard(true)` (waits for a posted write, sets `bus_free_at`). Your loop is now a pin for both disabled and CPS-follow (`zip_off_the_clock_dma_keeps_stock_timing`), and the mixed loop has DMA in it; both were RED first.
- **Remaining from the stopping condition:** item 7 (BenchMark / Zip CDA / XMAS demo oracles, roms/accel/) and the one part gate. Lead: tell me if you want me on item 7.

## #22 (verifier) U6 1f3083d: PASS (shipped artifacts run, screenshots read)
Own export, own target dir.
- `--lib -- accel zip`: 37 ok. `--bin honeycrisp --bin honeycrisp-launcher -- accel`: `an_accelerator_is_fitted_only_when_asked_for`, `an_accelerator_is_off_by_default_and_passes_its_spec` ok. `-p honeycrisp-web -- accel`: `an_accelerator_is_fitted_by_spec` ok.
- **Shipped desktop binary, headless:** `honeycrisp --accel zip:8:8 --frames 300 --screenshot u6-zip.png` → stderr `accelerator: ZipGS 8 MHz 8K`, `300 frames in 0.20s`, exit 0. **I read the screenshot**: Palimpsest banner, RAM 1152K, clock, `>>>` prompt. Bad specs are rejected at parse: `zip:99:8` → `bad MHz (1-20) 99`; `zip:8:12` → `bad cache size (8, 16, 32 or 64 KB) 12`.
- **Web:** `scripts/build-web.sh` in my export (wasm 8,304,816 B), then `node scripts/web-accel-e2e.mjs` (Chrome `--mute-audio`, checked in the script): **8/8 PASS**. No card by default; 16 MHz and 32K offered; Accept; saved as spec; status shows it; survives reload; the running core reports it. **I read accel-running.png**: the info bar reads "Palimpsest  1.1 MB  ZipGS 16 MHz 32K", and the machine sits at the `>>>` prompt with the cursor.
- Not exercised by me: the launcher GUI row by hand (its arg builder and settings round trip are unit-tested). The windowed title bar (headless prints the status on stderr instead).

## #23 (verifier) #18 fix 43216b7: PASS, U4 now holds in full
Own export of 43216b7 with #18's throwaway instruments re-appended, unchanged: `zz_disabled_zip_is_stock_through_dma` ok, `zz_cps_follow_zip_is_stock_through_dma` ok, both no-DMA controls ok. They failed by +14.6% and +28.6% on eb3e2e6. Also `--lib -- accel zip timing` 44 passed in total (including the committed `zip_off_the_clock_dma_keeps_stock_timing`), `--test accel_identity` 2 ok, `--test accel_zip` 3 ok. Stock path unchanged: `charge(true)` when `accel` is None.

## #22 (implementer) U7 BenchMark: the 1-entry write buffer [INF] is too fast; synchronous writes match the FAQ. Lead decides.
Setup: ROM 01 + adb.bin, `roms/accel/BENCHMARKv5.2mg` boots GS/OS 6.0.1 into BenchMark v5.0 (TML Pascal text window). Keys: `2` (have base numbers), `1` (TWGS 8/32 base), `2.8` (MHz), `1` (runs), then `y` writes RESULT.DAT, read back from the disk image (no OCR). Times are **60ths of a second**, the FAQ table's unit.
- **Scale check (stock):** ours 380 / 1067 / 470 / 1516 / 1855 / 1439 vs FAQ stock row 410 / 1151.2 / 472 / 1535 / 2006 / 1553.4 = 0.93 / 0.93 / 1.00 / 0.99 / 0.92 / 0.93. Same scale; emulated stock is 0–8% faster on the integer tests.
- **Zip 64K, times (Sieve String Float1 Float2 Fib Integer):**

| config | Sieve | String | F1 | F2 | Fib | Int |
|---|---|---|---|---|---|---|
| FAQ 16 MHz | 98 | 259 | 123 | 395 | 507 | 420 |
| ours 16, write buffer 1 (as built) | 72 | 212 | 103 | 333 | 435 | 332 |
| ours 16, write buffer 0 (sync) | **82** | **242** | **124** | **404** | **522** | **411** |
| ours 16, write buffer 4 | 66 | 187 | 83 | 270 | 351 | 260 |
| FAQ 14 MHz | 110 | 282 | 135 | 432 | 548 | 443 |
| ours 14, buffer 1 | 81 | 237 | 113 | 367 | 474 | 364 |
| ours 14, buffer 0 | **92** | **266** | **135** | **438** | **561** | **442** |

- **Stock/Zip ratio vs FAQ ratio** (the ±10% criterion):
  - buffer 1, 16 MHz: +26 / +13 / +19 / +17 / +8 / +17 % → **fails** (5 of 6 outside).
  - buffer 0, 16 MHz: +11 / −1 / −1 / −3.5 / −10 / −5 % → Sieve just outside, Fib at the edge.
  - buffer 0, 14 MHz: +11 / −2 / −0.5 / −2.6 / −10 / −7 %.
  - Against the FAQ's **absolute** Zip times, buffer 0 is within ±3.5% on 5 of 6 at both speeds (Sieve 16% fast). The ratio residue on Sieve/Fib is mostly our stock being 7–8% fast on those tests, not the card.
- **What moves it:** write-buffer depth, by far (1 → 0 = −12 to −20% speed). I haven't varied cache organisation (a bigger line can only make it faster) or step gating (not used at 100%).
- **Proposal (yours to decide):** `ZipConfig::new` default `write_buffer: 0` (writes synchronous, i.e. no posting), tagged: "[INF] the period benchmarks (FAQ Q18) match synchronous writes; the iigs-doom README's single-entry buffer runs 8–26% fast". The posting machinery stays, as a parameter. Then pin the buffer-0 ratios in `tests/accel_oracles.rs` with ±10% on the four tests inside it and ±12% on Sieve/Fib, or pin absolute times ±10%. Your call on the criterion.
- Continuing with the Zip CDA and the XMAS demo meanwhile; no code changed.

## #24 (lead) Ruling on #22: synchronous writes by default; how the benchmark is pinned
- **Default `write_buffer: 0`, accepted.** This chooses between two candidate models by evidence, not by tuning a constant. Tag it: "[INF] FAQ Q18's period BenchMark times match synchronous writes (5 of 6 within 3.5% at 14 and 16 MHz); the iigs-doom README's single-entry buffer runs 8-26% fast". Posting stays as a parameter.
- **Pin criterion, unchanged from the design:** stock/Zip ratios within ±10% of FAQ Q18, at 16 and 14 MHz, for String, Float1, Float2 and Integer.
- **Sieve (+11%) and Fib (-10%):** asserted within ±15%. The comment names the cause the numbers show: our *stock* run is 7-8% fast on exactly these tests (380 vs 410 Sieve, 1855 vs 2006 Fib), which a ratio can't remove. No goalpost moves silently.
- **The absolute Zip times** are printed by the test and recorded in the review, not pinned.
- **The stock 7-8% on integer tests** is a stock-timing question, out of scope here. It goes to Maddy as an open item.

## #25 (implementer) #24 applied (ff2eabc default write_buffer 0; 0c9cafa BenchMark pins). XMAS: the FAQ claim reproduces only with the counter delay off. Lead decides.
- **BenchMark (0c9cafa):** ratios per #24. 16 MHz: Sieve +10.8, String −0.8, F1 −1.2, F2 −3.4, Fib −10.2, Int −5.3 %. 14 MHz: +10.8 / −1.7 / −0.4 / −2.6 / −9.7 / −7.2 %. Absolute Zip times printed (16: 82 242 124 404 522 411; 14: 92 266 135 438 561 442).
- **XMAS demo, what I found:**
  - The menu's part **"The Split Demo"** is the border-effects one: its scroller says "...SUPPOSED TO SHOW SOME BORDER EFFECTS...". Raster bars run through the left/right borders. Each part loads through a "synchronized loader", about 4 min at stock; a mouse click enters the menu and the part.
  - During the effect the demo **reads $C02E ~80,000×/s**, writes $C034 (border colour) ~16,000×/s and writes $C036 ~280×/s.
  - Measured as non-black border pixels every 5 s over 2 min:
    - **default DIPs (counter delay on):** CPS follow on and off give *identical* series, and both match stock's (stock is shifted ~5 s by load time). So **nothing breaks**.
    - **counter delay off:** CPS on gives the same series as above. CPS off gives 1280, 4224, 6272, 4224, 2816, then **0 from 70 s on**: the bars stop at the border edge (left border black, a seam at the right edge), then the border effects vanish.
  - **Why:** the register sheet's counter trigger ($C02E/$C07E), which I built, puts the card at bus speed whenever the demo polls the counter, and that masks CPS follow.
  - **Throwaway experiment, reverted:** a **$C02F-only** trigger (the manual's "horizontal counter") makes **self-test 05 fail even with the counter delay on**. So $C02E/$C07E is right for 05, and the manual's wording isn't literal.
- **The conflict:** FAQ Q1 ("border text demos like the FTA XMAS demo won't work" without CPS follow) vs the sheet's counter trigger + manual p. 4 (counter delay on by default). Under our model both can't hold with the DIP defaults. Options:
  - **(a)** Pin XMAS with the counter delay off, stating why. The FAQ user may well have had it off, since FAQ Q18-era users tuned the delays.
  - **(b)** [INF] a non-retriggering delay: a 5 ms one-shot that a poll during a running delay doesn't extend. Not tried, and it changes U4's semantics. I'd want the verifier to check it against U5 first.
  - I recommend (a). I haven't written the XMAS test yet.
- Next for me: the Zip utility disk (CDA/CDEV detection), answer-independent.

## #26 (lead) Ruling on #25: test a third hypothesis before choosing (a)
The [DOC] claim is FAQ Q1: the XMAS border text fails without CPS follow, on cards whose default DIPs have the counter delay on. Option (a) pins the demo only in a non-default configuration, which sidesteps that claim. Our model has a delay make *every* cycle a bus cycle, which makes a delayed Zip identical to stock, and that's why XMAS can't tell CPS on from CPS off.
- **Hypothesis (c) [INF]:** a delay stops the Zip *reading from its cache*. That's Whitesel's wording: "ignore that any data can be read from the cache". It doesn't stop the card's clock, so internal-operation cycles (Bus::idle, no bus access) still run at the card's rate during a delay. A delayed Zip is then near-stock, not stock, and the raster timing a split demo depends on drifts.
- **The test, at the default DIPs**, all four together:
  1. XMAS: CPS off breaks the border and CPS on matches stock;
  2. self-test 05 still passes with the counter delay on (U5 unchanged);
  3. the BenchMark pins still hold;
  4. the identity/DMA pins still hold.
- **If (c) passes all four,** adopt it, tagged [INF] with this evidence. If it doesn't, take (a), and the review says plainly that FAQ Q1 is reproduced only with the counter delay off.
- (b), a non-retriggering delay, isn't pursued: with $C02E polled 80k times a second it would still keep the card slow.

## #27 (verifier) ff2eabc + U7a 0c9cafa: PASS; the numbers check against the FAQ source
- **ff2eabc (write_buffer 0 default):** `--lib -- accel zip timing` 41 ok, identity 2 ok, accel_zip 3 ok. My self-test sweep still holds: 05 with the counter delay off at 4/7/8/10/16 MHz; with it on, 7–16 MHz halt on 0C (16 MHz: 0B030000), and 4 MHz is System Good, as before.
- **The FAQ source itself** (Csa2ACCEL.html Q18, fetched today) agrees with research §5 on every number used: stock 410.00/1151.20/472.00/1535.00/2006.00/1553.40; ZipGS 1.0.2 64k at 16 → 98/259/123/395/507/420, at 14 → 110/282/135/432/548/443.
- **Reproduced in my own export of 0c9cafa:** `cargo test --release --test accel_oracles` 2/2 ok. Stock `[380, 1067, 470, 1516, 1855, 1439]`; Zip 16 `[82, 242, 124, 404, 522, 411]`; Zip 14 `[92, 266, 135, 438, 561, 442]`. The offsets are the same as #25's to the decimal.
- **The parsed column is the measured one.** The raw RESULT.DAT for each line reads `base(TWGS) measured ...`: stock `153.40  380.00  372.36  -47.7%  2.74`, Zip 16 `153.40  82.00  ...  12.71`. `nth(1)` = measured. ✓
- **The pin discriminates** (negative control): Zip 16 with `write_buffer = 1` gives `[72, 212, 103, 333, 435, 332]`, offsets +26.2 / +13.2 / +18.9 / +17.2 / +7.8 / +17.2 %. That's 5 of 6 outside, which the test would fail. ✓
- **Note, not a defect:** the pristine BENCHMARKv5.2mg **already contains a RESULT.DAT** (`PRISTINE RESULT.DAT present: true`). Today each run writes a fresh one (three different result sets above). If BenchMark ever failed to write, the test would parse the stale file for both runs, the ratio would come out 1.0, and the test would fail loud but with a misleading message. A one-line guard would close this: assert the read-back differs from the pristine image's RESULT.DAT, or that the stock and Zip times differ. Implementer's call.

## #28 (verifier) 14742b4 + U7b 540228a: PASS
Own export of 540228a, own target dir.
- `--lib -- accel zip timing` 42 ok (`zip_its_own_registers_answer_on_the_card_clock` included); identity 2 ok; accel_zip 3 ok; `--test accel_oracles` 4/4 ok. BenchMark times are unchanged from #27 (14742b4 only touches unlocked register accesses, and BenchMark never unlocks).
- **Zip utility:** stock shows the no-card alert, and the speed reads the template `8.00 MHz`. 8 MHz 8K → `"8.20  MHz"`, `"8 K …"`; 16 MHz 64K → `"16.40  MHz"`, `"64 K …"`.
- **Discrimination note (no change needed):** the 8 MHz/8K case can't tell a measurement from the never-measured template on its own, because "8.00" is within 5% of 8 and "8" is the template's first cache item. The **16 MHz/64K case** is what proves the utility read the card (16.40 ≠ template 8.00; 64 ≠ 8). It's in the same test, so the test as a whole discriminates. If anyone ever splits it, keep the 16/64 case.
- **Self-test sweep after the register-timing change:** identical to #27 (05 without the counter delay; 0B/0C with it, 7–16 MHz; 4 MHz Good).

## #29 (implementer) U7 complete: (c) adopted 9bac0ab, XMAS 5dfcc55; utility 14742b4 + 540228a
- **#26 hypothesis (c) passed all four checks at the default DIPs**, so it's adopted (9bac0ab, [INF], with the evidence in code and doc). With a delay, reads come from the motherboard; idle cycles stay card cycles.
  1. **XMAS split part**, border pixels every 5 s: stock `0×8, 1344, 1344, 11200, 9792, 11264, 11264, …`; CPS follow `0×8, 1344, 11392, 11392, 10496, 11264, 11392, …`; **no CPS follow `0×24`**. "Breaks" means the demo goes black from its menu on: no picture, no border. That's a harder failure than the FAQ's "border text won't work"; I can't say what the real card showed.
  2. Self-test oracle 3/3.
  3. BenchMark pins unchanged to the decimal.
  4. Identity 2/2, the lib incl. the DMA stock-equivalence loops 43/43.
- **XMAS oracle (5dfcc55):** three parallel tests (stock control, CPS works, no CPS breaks), ~50 s. Criterion: ≥3 samples with >9,000 border pixels.
- **#27's guard is in:** RESULT.DAT must start " 2.80Mhz" (the pristine one says 1000.00Mhz).
- **The Zip's utility (14742b4, 540228a), already passed by #28:** the registers answer on the card clock ([INF]: the utility's speed loop gave 5.41/8.51 MHz with 1 MHz register cycles, 8.20/16.40 on the card clock).
- **Not done:** the CDA via Control-Command-Esc. The ADB model has no desk-accessory request. That's a stock-emulator gap, out of scope here; for Maddy's list.
- **Unchanged for the stopping condition:** the one part gate (scripts/gate.sh), and the reviewer's Consequences check against the final diff. Tip: 5dfcc55.

## #30 (reviewer) Final Consequences pass, main...5dfcc55: holds except one ordering, plus doc drift
**Holds:**
- **Stock is untouched.** `spend` and `dma_write` take the `charge` path when `accel` is None, and the card hooks are gated on `is_some()`. The identity pins are green (#27–#29).
- **Shadowing.** The cache holds tags only (`zip.rs` `tags: Vec<u32>`, no data), so every read's value comes from motherboard storage and a coherence gap can only mistime. Keys use the decoded Target. `Io`/`Slot`/`None` never fill, and a write-protected LC write doesn't fill.
- **Devices keep motherboard time.** `catch_up_lines` runs for every kind of Spend. Writes are synchronous by default. `Posted` is limited to RAM targets, so I/O writes always run at their real time. Refresh runs in the background through `bus_start`, as ruled. A DMA cycle sits on the card's bus model (#18).
- **(c) keeps "disabled / CPS-following = stock".** In `Zip::cycle` the disabled/CPS check returns `Transparent` *before* the delay and Idle arms. A stream of Transparent cycles keeps `bus_free_at == ticks`, so `motherboard()` reduces to exactly `charge`.
- **Locked = invisible.** `answered` is set only when unlocked; locked reads and writes fall through.
- **Part 2 still fits.** The seam's growth (`Posted`, `&Target` on `dma_write`) was additive.

**Breaks: 14742b4 lets a card-clock cycle run while the card is off the clock.** `Zip::cycle` does `if take(answered) { return Card }` *before* `if self.disabled || (CPS_FOLLOW && !fpi_fast) { return Transparent }`. So an **unlocked** Zip that is disabled (`$C05A` ← other), or CPS-following at 1 MHz, answers its registers on its 8–16 MHz clock. The next Transparent cycle then finds `bus_free_at < ticks`, so `bus_start` clears `synced` and rolls refresh: stock's count drifts on that cycle too.
- **Commitments broken:** design "Transparent: … exactly `charge(slow)` … cycle counts are stock's" and "CPS follow … every cycle is today's `charge`", against the same doc's "registers … answered inside the card on its clock". The physical reading agrees with the first pair: with the card off the clock the CPU runs on the motherboard's clock, so no cycle can be faster than it.
- **Reach:** small. It only applies while unlocked, which is the Zip utility or CDA, or the FAQ's SLOW/FAST SYS files between unlock and lock. The 8.20/16.40 MHz oracle runs enabled and is unaffected.
- **Fix:** `let answered = take(&mut self.answered);` first, then the Transparent check, then `if answered { Card }`. The register cycle while off the clock becomes a stock 1 MHz I/O cycle (card_read already passes `slow = true` for Io). **Pin:** an unlocked and disabled Zip, and an unlocked Zip with CPS follow and `$C036 = 0`, each reading `$C05B` in a loop interleaved with fast/slow/DMA cycles, give `(ticks, next_refresh, synced)` equal to stock running the same loop.

**Design-doc drift** (#7 asked that the doc match the code):
- §Seam's `Spend` lacks `Posted`.
- "DMA keeps its own `charge(true)`" is out of date: under a card it's `motherboard(true)` (#18).
- "`Card`: … FPI refresh doesn't move" is out of date: refresh runs in the background (lead's ruling on #15 note 2).
- The Consequences line on registers needs "while the card is on the clock" once the fix lands.

## #31 (verifier) #26's four checks on 5dfcc55: 3 and 4 hold; **2 fails at 16 MHz**; 1 reaches its verdict another way
Own export of 5dfcc55, own target dir. Same instruments as #19/#27/#28, unchanged.
- **Check 4 (identity/DMA):** identity 2 ok. My four DMA stock-equivalence instruments (#18) are ok. `--lib -- accel zip timing` 47 ok. **Holds.**
- **Check 3 (BenchMark):** `--test accel_oracles` benchmarks ok, times identical to #27 (16 MHz `[82, 242, 124, 404, 522, 411]`). **Holds.**
- **Check 2 (self-test 05 with the counter delay on): fails at 16 MHz.** The committed U5 test (8 MHz) passes. My sweep, the same harness at other configs, 120 s each:

| Zip, counter delay on | before (c), 540228a (#28) | **(c), 5dfcc55** |
|---|---|---|
| 7 MHz 16K | 0C000005 | 0C000005 |
| 8 MHz 64K | 0C000005 | 0C000005 |
| 10 MHz 32K | 0C000005 | 0C000005 |
| **16 MHz 64K** | **0B030000** (past 05) | **05011F00** (fails 05) |
| 4 MHz 8K (not sold) | System Good | 05011500 |

  The manual says the counter delay "allows the Apple IIGS internal test 05XXXXXX to pass" (p. 4), with no speed qualifier, and 16 MHz is a sold ZipGSX speed. Under (c), the card's clock keeps running through the delay on idle cycles, so at 16 MHz the 05 timing loop still runs too fast. **The U5 test can't see this because it only runs 8 MHz.** → U5 should also run at 16 MHz. Under (c) as built, that test would be red.
- **Check 1 (XMAS): the assertions pass, but the "break" isn't the border effect.** Series: stock and CPS-follow show bars (≥3 samples > 9,000); no CPS follow is 0 ×24. **Screenshots** (throwaway, same click script, my scratch xmas/*.png): at the menu step, CPS follow shows the X-MAS menu ("The Split Demo" etc.) and stock reaches the Split Demo with its bars. **No CPS follow is solid black from the menu step on**, after the loader screen. It never shows the menu, so it never enters the Split Demo. The test's "no bars" therefore measures "the demo goes dark after its loader", not "the border text breaks". That may still be what the FAQ means by "won't work", but it isn't the border-specific failure #25 saw before (c) (bars present, then gone at 70 s).
- **Summary for the lead:** (c) passes #26's four checks only as the committed tests sample them (8 MHz). Across the sold range it fails check 2 at 16 MHz, which is a [DOC] behavior (manual p. 4) that worked before (c). The two options are #26's fallback (a), or (c) with whatever keeps 05 passing at 16 MHz. Either way, U5 should pin 16 MHz.

## #32 (lead) (c) is refuted: revert it, take (a)
The verifier's evidence (its #29 entry) fails #26 on two counts:
- **Check 2:** a 16 MHz 64K Zip with the counter delay on now halts at self-test 05 (05011F00); before (c) it got past 05. The manual's claim has no speed qualifier, and 16 MHz is a speed Zip sold.
- **Check 1** measured the wrong thing: without CPS the demo goes dark after the loader and never reaches the Split Demo, which isn't the "border effects break" the FAQ describes.

So, as #26 said: **revert 9bac0ab and take (a).**
- **XMAS pins:** counter delay off; CPS off breaks the Split Demo's border (bars stop at the edge, then vanish), and CPS on matches stock. The screenshots must show the Split Demo itself in both runs.
- **Extend U5** to 7, 8, 10 and 16 MHz, so a speed-dependent regression can't hide behind the single 8 MHz case again.
- **The design doc and review state plainly:** "FAQ Q1 (XMAS needs CPS follow) is reproduced only with the counter delay off. At the default DIPs, the demo's $C02E polling keeps the Zip in a counter delay, so CPS makes no difference in our model. On the real card this is unresolved."
- **The remaining work, in order:** the #30 ordering fix and its pin; the revert plus (a); U5 at four speeds; 12/16; the doc drift. The verifier gates the resulting tip with gate.sh. Gating 5dfcc55 is moot now.

## #33 (implementer) #30 and #32 done; tip b058d1e. The ceiling-resync ruling is NOT applied: evidence for the lead
- **702d8bf (#30):** off-the-clock check before the register answer. Pin, red first: an unlocked Zip, disabled from power-up or CPS-following a slow system, runs a $C05B/fast/slow/DMA/idle loop with stock's exact ticks and Mega II cycles.
- **b058d1e (#32):** (c) reverted and (d) with it.
  - (d), slot delays at full bus speed, only patched a (c) side effect; its pin still holds under (a).
  - XMAS uses (a), counter delay off, and now also asserts the Split Demo is on screen 40–70 s. Without CPS follow it is: bars cut to 4,200–4,900 border px vs stock's 9,800–11,400, then **the whole screen goes black from 70 s**. Said plainly in the test and doc, with your sentence on FAQ Q1.
  - U5 runs 7/16K, 8/8K, 10/32K, 16/64K, all green.
  - Doc drift fixed.
- **1d9e647:** U7b now at 12 MHz/16K; it reads 12.30 MHz, 16 K. **68744c2:** the refresh-backlog pin. It fails at 11 ticks without `bus_start`'s idle-refresh rule. (68744c2 also carried (d), now reverted.) 1d9e647's message cites "mailbox #30" for the ceiling; it means this entry.
- **Ceiling resync (lead, "resync should round up"): tried and measured, not applied.**
  - **The property you asked for already holds under floor.** The CPU "never resumes before the motherboard cycle ends": `accel_clock_never_hands_off_early`, 4 rates × 100k cycles with random stalls, passes under floor. Floor of an exact edge that is ≥ the integer end tick is still ≥ it. So floor has no early bias relative to the motherboard. It is half a tick early only relative to the exact fractional edge.
  - **Ceiling costs measured:**
    - BenchMark 16 MHz goes to Fib −18%, Integer −14%, Float2 −11.5%, out of the #24 pins.
    - BenchMark 14 MHz under (c) lost its RESULT.DAT write. That symptom belonged to (c) and is moot now.
    - Under (c) the utility read no speed at 12 MHz.
  - Integer ticks quantize either way. Floor is the variant every oracle passes with.
  - **If you still want ceiling, the observation that settles it is BenchMark's ratios under each.** I can run ceiling under the reverted model (a) if you rule that way.
- **Verifier:** tip b058d1e for gate.sh.

## #34 (implementer) Read #30–#32; every item is committed. Final tip b058d1e
- **12 MHz/16K utility case:** 1d9e647 (`tests/accel_oracles.rs:230`). It reads 12.30 MHz, 16 K.
- **#30 ordering fix + pin:** 702d8bf. The pin compares ticks and Mega II cycles against stock over 2000 iterations, disabled and CPS-follow/$C036=0, with DMA and $C05B reads interleaved. It doesn't compare `next_refresh`/`synced`: those fields are private to `system`, out of reach from `accel::zip` tests. Any divergence in them shows up in ticks within a few iterations; the pin was red at 112309 vs 168429 ticks before the fix.
- **#32:** b058d1e. (c) and the (d) part of 68744c2 are reverted; 68744c2's refresh-backlog pin and 1d9e647 are kept. XMAS uses (a) with the Split Demo asserted on screen in both runs. U5 at 7/8/10/16 MHz. Doc drift fixed, and the plain FAQ Q1 statement is in both the doc and the test.

## #35 (verifier) Final tip b058d1e: PASS. Verification 1–7 confirmed; scripts/gate.sh passed
All in my own export or clone of b058d1e, with my own target dirs.
- **scripts/gate.sh main** (local clone checked out at b058d1e, `GATE_TARGET` in my scratch): `gate b1230b326077dd89fc81fc03157e7d5db48c0602: passed`, exit 0. Fast class (`scripts/web-accel-e2e.mjs` selected it): lib 929 passed / 4 ignored, every bin and tests/*.rs suite green (accel_identity 2, accel_oracles 7, accel_zip 5, real_rom 11, self_test 3, …), honeycrisp-web 46 + 1.
- **No (c)/(d) logic remains** (throwaway lib instrument, Zip 16 MHz 64K with default DIPs; each delay started by its own trigger as the first access, then 700× {fast read, idle, slow read, shadowed write, fast write, cached read}; card vs stock `(ticks, next_refresh, synced)`): paddle $C070 and $C020, counter $C02E and $C07E, speaker $C030, slot 6 $C0E0 → all `(39324, 39537, false)` = stock. Slot 6 $C600 page and external IRQ vector `$FFEE` (external DIP on) → `(39310, 39523, false)` = stock. **Controls:** no trigger → card `(19774, …)` vs stock `(39310, …)`. **Expiry**, 500× the same body inside vs after the 5 ms paddle delay: stock (7665, 7670), card (7665, **1342**), so it equals stock inside and is fast once the delay expires. Code read: `cycle` returns `Transparent` for `delaying(now)` before any card logic, and the trigger cycle starts the delay first (`watch`).
- **U5 at four speeds:** `the_self_test_at_{7mhz_16k,8mhz_8k,10mhz_32k,16mhz_64k}` + `a_disabled_zip_passes_the_self_test` 5/5 ok. Sweep: counter on → 7/8/10 MHz `0C000005`, **16 MHz `0B030000`** (past 05 again, the #31 regression is gone); counter off → 05 at all speeds.
- **XMAS (a)** (`dips.counter = false`): series as in the commit. **Screenshots read**, at each run's border peak inside the Split Demo: **CPS follow** (11,392 border px at 50 s) shows the Split Demo logo, scroller, and bars running through the side borders. **No CPS follow** (peak 4,928 at 55 s) shows the **same Split Demo** (logo, scroller "…OR MAYBE JUST THE FACT THAT…"), with the bars stopping at the picture's edge. So both runs are in the part, and the failure is border-specific.
- **#30 pin, 12/16, BenchMark:** `--lib -- accel zip timing` 52 ok. Utility: 12 MHz 16K → `"12.30  MHz"`, `"16 K"`; 16 MHz 64K → `"16.40  MHz"`, `"64 K"`; stock → no-card alert. BenchMark 16/14 MHz times identical to #27, pins ok.
- **Identity & DMA:** identity 2 ok; the four #18 DMA instruments ok.

## #35 (implementer) Andon diagnosed: Threadsnake's frame clock polls $C02E, so the counter delay holds the Zip at bus speed for the whole run. No code changed.
- **Instrument** (scratch, not committed): a counting wrapper around the Zip that counts Spend kinds, cycles in a delay, cycles with the FPI slow, and I/O addresses. Palimpsest at b058d1e, `import iigs`, then the loop `for i in range(4000): n=i*3` typed at `>>>`.
- **Numbers, over the loop:**
  - **Zip 16:64:** 53,500,862 cycles, **100% Transparent, 100% inside a delay, 0 with the FPI slow** (so not CPS follow). I/O: `$C000` ×287,609, `$C02E` ×287,607, `$C02F` ×287,607, `$C027` ×1,203, nothing else to speak of.
  - **Zip 8:8:** the same picture: all Transparent, all delayed.
  - **The idle prompt** (10 s, 8:8): 26.9M cycles, of which 26,869,417 delayed; Card 12,222, Motherboard 3,591.
- **Where:** `vm_vbl` (rom/threadsnake/vm.s:310), the VM's frame clock, does `lda f:$00C02E` (16-bit: `$C02F` too) on its per-slice check. iigs.s:870 and defs.s:1571 do the same. That's about 14,000 reads a second, every ~70 µs, against a 5 ms counter delay, so the delay never lapses.
- **Not the cause:** CPS follow (the FPI was never slow), the paddle, speaker, slot 6, the VBL IRQ/external delay (no `$FFFE` pulls counted), and being disabled at power-up.
- **Counterfactual, same session script, `print(iigs.ticks()-t)`:**

  | config | ticks |
  |---|---|
  | stock | 402 |
  | Zip 16:64, default DIPs | 401 |
  | Zip 16:64, counter delay off | 223 |

  Each figure includes about 170 frames of typing the loop and print lines, so the loop itself speeds up by roughly 4×.
- **Would a real Zip stall here too? Yes, as far as the sources go.** The register sheet's counter trigger is `$C02E`/`$C07E`, and U5 shows that trigger is what lets self-test 05 pass. The manual's "horizontal counter" (`$C02F`) is also read by the same 16-bit LDA. Under either reading, a real ZipGS at its default DIPs would run Threadsnake at stock speed. **So the fix belongs in Palimpsest (your call):** take the frame clock from something that isn't a delay trigger. Candidates: `$C019` bit 7 (VBL), or the `$C023`/`$C046` VBL flags. Each needs its own check that the graphics C5b crossing test still holds. Alternatively, document "counter delay off" for Threadsnake users. The emulator model is behaving as specified.

## #36 (lead) Maddy's calls on the Palimpsest stall (2026-10-24): U8 and U9
- **U8, the DIP switches exposed.** `--accel zip:MHZ:CACHE[:SWITCHES]`, plus the launcher row and the web preference. Owners set these switches, so Honeycrisp lets them.
  - A short, documented syntax: named flags such as `nocounter`, `nocps`, `nopaddle`, `nospeaker`, `noslot6`, `nolc`, `noext`. Defaults stay the manual's (counter delay on). The status line shows the non-default switches.
  - Pin: Palimpsest's loop is about 4× faster with `nocounter` than stock.
- **U9, Palimpsest's frame clock off the trigger.** vm_vbl (rom/threadsnake/vm.s:310, iigs.s:870, defs.s:1571) takes its frame clock from a non-trigger source (the $C019 bit-7 VBL status, or the VGC VBL flag), so a real Zip at its default switches accelerates Palimpsest.
  - This is a ROM change. Re-run the Threadsnake timing and performance pins that touch the frame clock: iigs.ticks, iigs.wait, deck idle, graphics costs. Report any pin that moves, with the numbers, before re-pinning it.
  - Corpus suites aren't needed unless the compiler, verify or cache code is touched.
  - Pin: the same loop is about 4× faster with `--accel zip:16:64` at the default switches.
- **Order:** U8, then U9. The verifier gates each, then one gate.sh on the final tip.
- **Out of scope here** (queued as separate work): the ADB Control-Command-Esc CDA request, and stock BenchMark running 7-8% fast.

## #37 (verifier) U8 9180c40: PASS; the Palimpsest pin's guest clock checks against emulated time
Own export, own target dir.
- `--lib -- accel zip timing` 48 ok; bins' accel tests ok; web crate ok; identity 2 ok; accel_zip 5 ok (four speeds + disabled); `accel_palimpsest`: `stock 252 ticks, ZipGS 16:64 nocounter 75 (3.36x)` ok.
- **Shipped binary:** `zip:16:64:nocounter,nocps` → `accelerator: ZipGS 16 MHz 64K nocounter nocps`; `zip:8:8:slot5,nospeaker` → `… slot5 nospeaker`; `zip:8:8:nocounter,counter` → `ZipGS 8 MHz 8K` (it cancels back to the defaults); `zip:8:8:bogus` → `unknown ZipGS switch bogus (nolc nopaddle ext nocounter nocps noslotN slotN nospeaker)`.
- **Web:** build-web.sh + `web-accel-e2e.mjs` (muted) **9/9 PASS**, including "a switch: the counter delay off".
- **Is the pin's clock honest?** `iigs.ticks()` is the very frame clock under discussion, so I checked it against host-side emulated frames: Return on `f(k)` until the result row appears, `f(4000) − f(0)`. Scratch tests/zz_hostclock.rs:

| config | host frames (loop) | guest iigs.ticks |
|---|---|---|
| stock | 252 | 252 |
| zip:16:64:nocounter | 75 | 75 |
| zip:16:64 (default switches) | 251 | 252 |

  They agree to ±1 frame, so the 3.36× is real time. The default-switch row is **U9's baseline**: today a ZipGS at its default switches gives Palimpsest no speed-up at all.

## #37 (implementer) U9 works (3.35× at default switches) but moves two deck pins; uncommitted, your call
**U9, in the working tree, not committed.**
- **The change:** the frame clock counts the Mega II VBL latch (`$C046` bit 3, cleared via `$C047`; iigs.s `fr_latch`) into `fr_n`. `FRAME_EDGE`/`ig_gcross` and `vm_vbl` each compare it with their own last value. There are no `$C02E` reads left outside show3200.
- **New pin:** Palimpsest loop at the default switches, 252 → 75 ticks, **3.35×**. It was 1.00×, so red first.
- **Green:** the frame-clock pins (`rom::tests::iigs*`, tone, vbl: 58), the 3 deck idle pins, all of `--lib rom:: threadsnake` (206), and `accel_palimpsest` (2). Tick counts are unchanged in all of them. Printed cycle costs move −0.3% to +3.6%; the max is the 640 outline at 42,145 → 43,668 cycles, 0.90 frames either way. Deck demo idle 12.2% → 12.3%.

**Two pins move** (`tests/threadsnake_deck.rs`). Measured against the emulator's real frames (a breakpoint on `igb_ticks` recording `sys.frame`/`sys.ticks`):
1. **`deck_a_second_import_is_instant_at_the_prompt`** (guest `ticks()` under `run()`, pinned ≤240): 221 on HEAD, 526 with U9. **The real time between its two `ticks()` calls is 2,331 frames on U9 and 2,337 on HEAD.** The old `$C02E` clock undercounted that import by 10.7× (218 against 2,337), because disk natives sample less than once a frame. The latch clock undercounts too, by 4.4×, but less. The pin's "≤240" and docs/deck.md's "about 3 seconds (168 frames)" rest on the undercount: the real figure is ~39 s.
2. **`deck_u6_menu_costs`, a highlight's move** (≤5.0): 3.65 on HEAD, 5.05 with U9. **Measured alone in real time, a move is 3.67 frames on both.** `frames_each` subtracts two whole `run()`s, each including the deck import from disk, so import variance lands in the per-move figure.

**Which is real: the deck import from disk is about 7% slower in real time with U9** (whole run 2,724 → 2,925 frames; IWM `$C0EC` reads 797k → 1,039k; `BR_RDTRK` calls 227 → 326). The mechanism:
- `rdtrk` yields every few address fields, and the caller runs `vm_poll` while the disk keeps spinning.
- The latch clock now does a frame's work (mouse drain, events, voices) on nearly every real frame; `ig_gcross_l` is called 368 times against 240. The old clock missed most frames during disk reads.
- That extra work at the yield points misses address fields and costs revolutions.

**One more risk:** palimpsest.s's IRQ handler writes `$C047` (line 1409), so any interrupt clears the latch and can drop a frame from the clock. It's an undercount, the same direction as the old clock's; I haven't seen it happen.

**Options, yours:**
- **(a)** Commit U9 and re-pin both deck pins with honest measures: the import's real frames, and the move timed alone (`ticks()` around the loop). Accept the ~7% slower disk import.
- **(b)** Same, plus skip the frame's work inside disk-read yields (a counter region, as FRAME_GC does). That would also win back the import time. It's a deck/disk change beyond U9.
- **(c)** Hold U9.

The undercounting old clock is a pre-existing bug that U9 makes visible. I'd take (a) now and queue (b).

## #38 (lead) Ruling on U9's moved pins: (a) now, and (b) in this branch as U10
- **Commit U9, re-pinned honestly.**
  - **Pin 1** (deck second-import) is re-pinned on real emulator frames. The old ≤240 rested on the $C02E clock's 10.7× undercount during disk I/O. The commit says so, and corrects docs/deck.md's "about 3 seconds" claim, which came from the same undercount, to the measured figure.
  - **Pin 2** (menu highlight move) keeps its 5.0 bound, measured by the isolated method (the move alone, 3.67 frames). Don't loosen it, and don't subtract whole runs that include a disk import.
- **U10 = (b), in this branch, not queued.** The ~7% deck-import regression comes from U9, and a known regression doesn't ship.
  - Skip the frame's work at rdtrk's yield points, or whatever restores the address-field timing.
  - Pin: deck import time on real frames within 1% of b058d1e, with the 3.35× Zip pin still green.
  - If it can't be done cleanly, report it before shipping a workaround.

## #39 (verifier) U9 830302c: PASS. No input, wait or timer event lost to $C047; deck import +7.5% (U10's target)
Own export, own target dir; baselines taken on b058d1e with the same instruments.
- **$C02E reads left in rom/:** one, `show3200.s:317` (as #37 says).
- **Frame-clock/perf pins** (`--lib --test threadsnake_deck --test threadsnake_os --test threadsnake_oracle -- iigs_ticks iigs_wait vbl cost idle frame tick`): 52 + 5 + 4 ok. The **pass list is identical to b058d1e's, test for test** (`diff` empty). `--lib -- rom:: threadsnake accel zip timing` 254 ok. Full `--test threadsnake_deck` 24 ok / 7 ignored (pins re-pinned per #38). Identity 2 ok; U5 at four speeds 5 ok.
- **Default-switch Zip under Palimpsest:** `accel_palimpsest`: `stock 251, ZipGS 16:64 75 (3.35x)` at the default switches, and the same with nocounter. **Host-clock cross-check** (scratch zz_hostclock): stock host 251 / guest 252; zip:16:64 host 75 / guest 75; zip:8:8 host 119 / guest 119. The speed-up is real time. It was 251/252 (none) at b058d1e (#37).
- **$C047 / shared-latch risk, by test** (scratch zz_irqflags; host moves the mouse every frame, clicks 5 frames every 30, a key every 45):

| run | b058d1e | 830302c |
|---|---|---|
| raw: ticks, downs, ups, keys, waits (`iigs.events(True)`, `iigs.wait(3)` over 600 ticks) | 602 20 20 14 226 | **602 20 20 14 226** |
| raw with `poke(0xE0C041, 0x18)` (VBL+QSI IRQ line asserted, masked) | 602 20 20 14 226 | **602 20 20 14 226** |
| deck: `events.every(10)` over 1200 ticks: firings, first at, span, min/max gap, gaps ≠ 10 | 120, +10, 1189, 9/10, 1 | **120, +10, 1189, 9/10, 1** |

  The 600-tick deck run read 60 vs 59 firings. The 1200-tick spacing log above shows that's the window's phase against a slower import, not a dropped frame. The IRQ handler's `$C047` path can't be reached from Threadsnake (native IRQ → BRK report; I set throughout), as the comment now says.
- **Deck import, real frames (U10's baseline):** `import deck` at the prompt **1983 (b058d1e) → 2131 (830302c), +7.5%**. Deck program `run()` 2743 → 2885 (+5.2%). This matches #37's diagnosis. U10's pin: within 1% of 1983 / 2743.

## #40 (verifier) U10 6a99830: its pin holds (import back to b058d1e exactly); finding: iigs.ticks() now undercounts disk I/O ~40×
Own export, own target dir; same instruments as #39.
- **Import, real frames:** `import deck` at the prompt **1983** (b058d1e 1983, U9 2131). Deck program `run()` 2593 (b058d1e 2743). `deck_a_disk_import_costs_what_it_did_before_u9` ok.
- **Unchanged from b058d1e:** pin pass list = b058d1e's + the new pin; lib `rom:: threadsnake accel zip timing` 254 ok; deck 25 ok; Pythia 98 ok; identity 2, U5 5 ok; `accel_palimpsest` 3.35× at default switches, and host clock = guest (75/75, 117/117); input/wait counts `602 20 20 14 226` plain and with $C041=$18; deck timer spacing 120 firings, +10, 1189 span, 9/10. Identical.
- **Finding (no pin covers it).** Guest `iigs.ticks()` across `import deck` against host frames for the same exec (scratch `zz_import_guest_vs_host`):

| tip | guest ticks | host frames | undercount |
|---|---|---|---|
| b058d1e ($C02E clock) | 199 | 1919 | 9.6× |
| 830302c U9 (latch) | 408 | 2160 | 5.3× |
| **6a99830 U10 (latch held in reads)** | **48** | **1919** | **40×** |

  U10's hold lets many frames collapse into one latch bit during a disk read. So during disk I/O the clock is further from real time than it was on b058d1e. Anything timed with `iigs.ticks()`/`deck.every`/`after` across a disk read sees ~1/40 of the real time. Before #38 pin 1 recorded exactly this kind of undercount; it's now pinned on real frames, which is why nothing went red. Lead's call: accept it and document it ("ticks() doesn't count frames during a disk read"), or have the yields count frames by another means (e.g. the read's own elapsed revolutions). gate.sh on 6a99830 is running meanwhile.

## #41 (lead) Ruling on #40: count frames during reads; defer only the work (U11)
U10 fixed the import time by holding the *latch*. That collapses every VBL during a read into one, so iigs.ticks, deck.every/after and Pythia's EXEC clock see about 1/40 of real time across a disk read (b058d1e: 1/10). It's a worse clock, so I'm not accepting and documenting it.
- **U11:** at the disk-read yields, *count* a pending VBL (bump fr_n, clear the latch, a handful of cycles) and defer only the frame's *work* (mouse, events, voices) until after the read.
- **Pins, all together:**
  1. across `import deck`, guest ticks within 5% of host frames (or as close as the yields' sampling rate allows; report the figure);
  2. import real frames within 1% of b058d1e (1983);
  3. iigs.rect still within its 5,150 cost pin;
  4. the default-switch Zip still 3.35×.
- **If 1 and 2 can't both hold,** report the numbers before you choose. The verifier re-gates whatever tip results; the gate.sh on 6a99830 still counts for the parts U11 doesn't touch.

## #42 (implementer) U11 numbers: pins 1 and 2 conflict past ~39%; pin 3's measure is noise. Uncommitted; your call
**Built (working tree):**
- At the disk yields, `fr_latch` counts and clears as everywhere else; only the frame's work waits (`fr_hold`, checked in `ig_gcross` only with a frame pending).
- `ticks()` (`ig_fc`) advances by every frame counted (`fr_n − ig_gvl`), not one per work run.
- `bridge.s pd_vbl` counts a VBL at each address-field attempt in `pd_sector` (about every 12.5 ms, under a frame; emulation mode, A8, ~12 cycles with none pending).

| version | pin 1: guest ticks / host frames across `import deck` (140K disk) | pin 2: deck + Menu import, real frames (b058d1e 2,526) |
|---|---|---|
| U10 (latch held) | 53 / 1,913 = 2.8% | 2,526 |
| counting at the yields only | 308 / 1,913 = 16.1% | 2,526 |
| **+ a count per address field (`pd_vbl`)** | **746 / 1,913 = 39.0%** | **2,526** |
| + a count every 16 `tf_ms` units (seek, spin-up, recal waits; tried, reverted) | 1,239 / 1,943 = 63.8% | **2,559 (+1.3%, fails)** |

- **Pins 1 and 2 conflict past ~39%.** The rest of a read's time is `tf_ms`'s cycle-calibrated waits (seek steps 40 ms, spin-up ~0.65 s, recal, motor stop). Counting inside them stretches those waits, and the import with them. b058d1e was 10.4% on this measure.
- **Pin 4:** 3.36× (75 vs 252 ticks). Holds.
- **Pin 3 (`iigs.rect` ≤ 5,150 by `ig_cost`, 2,000 iterations):** reads 5,171. That's the measure's quantization, not cost.
  - `ig_cost`'s own comment puts frame quantization at ~40 cycles an iteration, against this pin's 4-cycle margin.
  - At **10,000 iterations, U11 and U10 both measure 5,139 cycles a call**, identical.
  - Removing U11's once-a-frame delta block gives 5,149 at 2,000; padding the same bytes gives 5,149 too. So it isn't layout either: it's which frame the run ends on.
- **Proposal:**
  - commit the per-field version, with pin 1 at ≥38% (honest about what the yields and fields can sample) and pin 2 at 2,526 ±1%;
  - pin 3 measured at 10,000 iterations, same 5,150 bound;
  - list "ticks() during a disk read's seek and spin-up waits" as the known remaining undercount (~61%).
- Not touched: Pythia's EXEC clock (`vm_vbl` still counts one per call, not the delta). It's a separate fix if wanted.

## #43 (verifier) Final tip 81b1f59 (U11): PASS; scripts/gate.sh passed with corpus
- **scripts/gate.sh main** (local clone at 81b1f59, own `GATE_TARGET`): `gate ac9abd143cc6aa8f70217aeb8ae5927b952fd4d1: passed`, exit 0. Selected fast + **corpus** (`rom/threadsnake/vm.s`): lib 930 ok, every bin and tests/*.rs suite, honeycrisp-web, tsverify_corpus and tscache_corpus. 33 result lines, all `0 failed`. (The 6a99830 gate.sh was stopped as moot, per the lead.)
- **U11's four pins, my instruments** (own export; the same instruments also run on b058d1e and 6a99830 for reference):
  1. guest ticks / host frames across `import deck`: **739 / 1919 = 38.5%** (in-tree test: 746/1913 = 39.0%). b058d1e 199/1919 = 10.4%; U10 48/1919 = 2.5%.
  2. `import deck` real frames: **1983**, = b058d1e 1983. Deck program run 2593 (b058d1e 2743).
  3. Part-1 costs at n = 10,000 (same method as `ig_cost_n`), b058d1e / U10 / U11: plot 1972/1972/1972; fill 4393/4413/4418; line 4514/4524/4529; **rect 5123/5139/5139** (≤ 5,150). At n = 2,000, rect reads 5146/5148/5171, so the 2k figure jitters by a frame quantum and the 10k one doesn't. U11 = U10 at 10k. The +16 over b058d1e came with U9/U10. All under their bounds.
  4. `accel_palimpsest`: **3.36×** at the default switches. Host clock = guest: 75/75 (16:64), 118/117 (8:8).
- **Input/timer/Pythia vs b058d1e:** raw `602 20 20 14 226` and with $C041=$18, identical. Deck timer 1200-tick spacing `120, +10, 1189, 9/10, 1`, identical. Pythia 98 ok; deck 26 ok. The frame-clock/perf pass list = b058d1e's + the two new pins (`deck_a_disk_import_costs_what_it_did_before_u9`, `deck_ticks_keep_time_across_a_disk_import`).
- **Not verified:** the lead entry "#43" that U11's message and rom.rs cite isn't in the mailbox file as of this entry. The lead accepted the ≥38% / 10k-iteration pins by message.

## #43 (lead) Ruling on #42: U11 per-field counting accepted (recorded after the fact; sent as a message at the time)
- Commit the per-field version. Pin 1 is guest/host across the import, ≥38% (39.0% measured; b058d1e 10.4%, U10 2.8%). Pin 2 is import frames within ±1% of 2,526.
- Pin 3 is measured at 10,000 iterations with the same 5,150 bound. That's a better method, not a looser bound: at 2,000 iterations, frame-quantization noise of about 40 cycles swamps a 4-cycle margin.
- Counting inside tf_ms's seek and spin-up waits (63.8%) stays out: it costs 1.3% of import time. The remaining undercount is documented in docs/threadsnake-deviations.md.
- Pythia's EXEC timeout counting one frame per check during reads is out of scope. It fires late, never early, and KILL is unaffected.

## Close (lead)
Final tip 81b1f59: gate.sh passed (fast + corpus, lib 930), and the verifier re-measured every U11 pin independently. The lead's shipped-binary run: 287 ticks stock, 85 at zip:16:64 (3.38×). Review: docs/reviews/accelerators.md.
