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

## #2 (reviewer) The cursor model contradicts itself: Back, Power Off, a closed library
**Commitments:** "Back moves the cursor back one step"; "advance() runs on each poll" and "moves past every step whose done(st) holds; never back"; "the coach survives Power Off".
**Consequence:** the done predicates are levels (`library`, `running`, `d0`), polled every 250 ms. Back from step 3 to step 2 with deck in is undone by the next poll, so Back does nothing on any auto step. In the other direction, never-back strands the visitor: close the library window with only deck in, and step 2 points at a button that's hidden; Power Off at step 5 and the coach still says "type the import". It survives, but what it says is false.
**Fix (U1):** derive the cursor; don't accumulate it. Keep one stored value, `floor`, the last manual step the visitor confirmed (0, 6, 10). Then `cursor = the first step >= floor whose done(st) is false`. Part 1 then corrects itself: closing the library goes back to step 1, Power Off goes back to step 4. Manual steps stay a ratchet, so the Run restart (shr off) can't drag Part 2 back to step 5. Step 8's done has to stick: `agentRunning || agentEverRan`, or step 9 would fall back to step 8 when the run ends. Drop Back, because the ticks already show what's done. Tests: replace "never moves back on its own" with "never goes below floor", "Power Off at step 5 shows step 4" and "after step 8 the run ending doesn't return to step 8".

## #3 (reviewer) The taught setup assumes the built-in ROM and the Threadsnake target, but the snapshot carries neither
**Commitment:** Situation: "Visitors from before this ships will be offered the coach once". Those are the visitors most likely to have ROM 01 remembered (`files.rom`, restored by `store.loadFiles`), and possibly `PY.target = "applesoft"`.
**Consequence:** with `files.rom` set, Power On boots Apple's ROM. There's no `>>>`, and step 5 can never complete. At step 8, `pythiaRun` opens with the radio on `PY.target`, so a Threadsnake GOAL can go to Applesoft by default.
**Fix:** add `rom: !!files.rom` to the snapshot. Step 4 isn't done while `rom` is set, and its text names the existing control ("ROM icon > Use Palimpsest", main.js:713). Before step 4 that's teaching, not doing. The coach button calls `pythiaRun({ goal: GOAL, target: "palimpsest" })`. The dialog still shows the radio and Run is still the visitor's click, so teach-don't-do holds.

## #4 (reviewer) "A changed library URL" needs state the snapshot doesn't have
**Commitment:** Consequences: step 2 says "this library has no deck: Load the default"... "reads the library window's shelf". The snapshot is `{ library, d0, d1, running, shr }`, with nothing about the shelf.
**Consequence:** as written, a library without deck looks the same as one that's still loading, and the coach waits forever, which is the case this commitment exists to rule out. A fetch that fails (offline, bad URL) isn't covered either. Also, "Load the default" names no control: the window has no Default button, only the URL field and Load.
**Fix:** add `shelf: "closed" | "asking" | "failed" | [ids]` to the snapshot. Take it from the window's own state (`#library-status.problem`, the `[data-id]` rows in `#library-shelf`), not the network. Steps 2 and 3 get a `stuck(st)` line: no deck or no minesweeper in a loaded shelf gives "set Library to <library.DEFAULT_URL> and press Load"; failed gives "the library didn't answer; see the window". Test both in U1.

## #5 (reviewer) Small things for U3 (no debate needed)
- `pythiaRun(opts = {})`: the Pythia menu (`case "pythia-run"`, main.js:1165) calls it with no argument, so a bare `opts.goal` would throw there.
- Focus: coach buttons are real `<button>`s, and Chrome focuses a button on click, so after Show Me or Done, Return activates the coach rather than the guest. "Never calls focus()" is the wrong rule. The rule should be "hands focus back like `fromControl`": after a coach button's handler, `if (emu && !phone() && no modal) canvas.focus()`. Step 5's "click the screen" covers the main case. This covers the rest.
- The poll should update the panel's text in place, not `replaceChildren` the buttons, or a focused coach button vanishes out from under the keyboard.

## #2 (implementer) U1 committed: 01c73a3
web/www/coach.js + web/tests/coach.test.mjs (17 tests, 1 todo). Covers Verification 2: scripted run 1->6, fast-forward to 5, swapped drives, same disk twice holds at 3, never back, step 9 on hand-back and KILL, ASCII/160, GOAL contents; plus progress()/ticks()/warn() for the panel. Cursor is a flat index 0..10. START = ["import mines", "mines.main()"] is a placeholder (todo test) until U0. Guess: step 1 (library) and the Part 2 steps point at the menu title then the item; main.js will point at the first selector that's visible.

## #6 (lead) Rulings on reviewer #2-#5; numbering
- Numbering: entry numbers are shared across authors. Take the next free number (the implementer's "#2" above is #5b; next is #7).
- **#2 accepted.** Cursor derived, not accumulated: `cursor = first step >= floor whose done(st) is false`, floor = the last manual step confirmed (0, 6, 10). Step 8 done = `agentRunning || agentEverRan`. Back is dropped. Tests as #2 says. Reason: level-polled predicates make an accumulated cursor either undo Back or lie after Power Off; a derived one cannot.
- **#3 accepted.** Snapshot gains `rom`; step 4 isn't done while a ROM file is set, and its text names ROM icon > Use Palimpsest. Coach button calls `pythiaRun({ goal: GOAL, target: "palimpsest" })`.
- **#4 accepted.** Snapshot gains `shelf` from the window's own DOM (status .problem, [data-id] rows), never the network; steps 2/3 get a `stuck(st)` line naming the URL field + Load with library.DEFAULT_URL.
- **#5 accepted** for U3 as written: `pythiaRun(opts = {})`; focus handed back like fromControl after a coach button; poll updates text in place.
- Implementer: do these as **U1b** (one commit) before U2/U3. The design doc's Proposal is stale on the cursor and snapshot; update its Proposal/Verification in the same commit so the doc matches the code.
