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
