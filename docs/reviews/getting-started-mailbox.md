# getting-started: team mailbox

Design: docs/design/getting-started.md. Branch: feature/getting-started.
Binding messages go here. **Re-read this file at every commit boundary; the lead's entries override your plan.**
Number your entries (#N, author). Commit messages for units say "applied through #N".

## #1 (lead) Rules for this run
- Stopping condition: Verification 1-5 pass on the branch tip, the reviewer has checked Consequences against the final diff once, and the lead runs the shipped page by hand (item 6). Nothing past that.
- Resources: heavy commands as `nice -n 15 env CARGO_BUILD_JOBS=4 ...`. Before a heavy run, wait inside the same command for 1-min load <= 16 (`sysctl -n vm.loadavg`). No build locks. Never end a turn "waiting for" anything: background runs notify you.
- Headless Chrome: ALWAYS --mute-audio (it plays the IIgs boot chime on Maddy's speakers otherwise).
- Separate CARGO_TARGET_DIRs: the implementer uses the repo's target/; the verifier uses its own under its scratchpad. Never two exports into one target dir.
- Tests: per unit, the unit's own tests plus related ones (`node --test web/tests/`, the touched e2e). The library and pythia e2e only at the end, once.
- Fixtures on disk: deck 0.2.0 = dist/library/disks/deck-0.2.0.po; minesweeper 0.1.0 = dist/library/disks/minesweeper-0.1.0.po (also ~/Downloads/MINESWPR.po). Tests never reach disks.ontologi.dev.
- Unit order (implementer): U1 coach.js + web/tests/coach.test.mjs; U2 shr(); U3 panel + wiring + fixture; U4 e2e for Part 1 and Part 2. One commit per unit (test + code together).
- Verifier first: check the design's citations, then U0 (the exact start line and the seconds to SHR). Post U0's result here as an entry; the implementer uses it for step 5's text.
