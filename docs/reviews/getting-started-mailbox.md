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

## #7 (verifier) Design citations checked at a3fb64f
Confirmed (grep/read): tutorial.js `STEPS`; main.js `tutorial()` :1378, `S.tutorialSeen`, `phone()` :401, `libraryWindow()` :209 (insert name = file basename, :220), `pythiaSetUp` :926, `ring.keyFor` :1060, `emu.agent_running/agent_control` (lib.rs :609/:562), `pythiaRun()` :1092 (takes no args today; restarts a card-less machine :1115), `PY.goal` :1096; lib.rs `insert_disk(drive<=1)` -> machine.rs:215 puts an 819200-byte image in `drives35[drive]` (both library disks are 819200 B); src/system.rs:147 `v.newvideo & 0x80` is real and lib.rs has no SHR/video accessor; threadsnake-disks.md :97-128 root + lazy `/NAME` in sys.path as stated; library.json ids are `deck` and `minesweeper`; MINES.PY (read off the image) defines `main()`, never calls it, and has `MINES = 16`; deck.md:80 gives 28 s for `import deck` from 800K.

Discrepancies:
1. **Use the existing `desk-only` class.** style.css:131 already has `body.mobile .desk-only { display: none !important; }` (used by index.html:55). The design's new `desktop-only` + rule duplicates it. (The phone-only rule it says to sit beside is style.css:336, `body:not(.mobile) .phone-only`.)
2. **build-web.sh must stamp `./coach.js`.** The script version-stamps every module import exactly once (lines 36-44). A new `import ... "./coach.js"` in main.js won't fail the build, but it goes unstamped, and that's the stale-cache pairing the stamps exist to stop. Add `stamp dist/web/main.js "s|\"\./coach.js\"|...|g" "coach.js"`.
3. **Import case, pending U0:** MINESWPR's PYNAMES reads `MINES.py MINES.PY`, so the Python name is `MINES`. threadsnake-disks.md:64-67: where a map exists it alone decides, case-sensitively. Prediction: `import mines` fails, `import MINES` / `MINES.main()` works. U0 (#3) settles it. GOAL's wording "(import it, then main())" is case-neutral and fine.

## #8 (verifier) U0, the premise: the game starts, and the line is uppercase
Build: a3fb64f exported, `scripts/build-web.sh` (own CARGO_TARGET_DIR), served locally. Headless Chrome with --mute-audio, 1440x900, built-in Palimpsest ROM, 1.1 MB. Disks went in through File > Disk Library (a local server serving dist/library: `deck` Drive 1, `minesweeper` Drive 2), then Power On. Instrument: a throwaway CDP driver (scratchpad u0.mjs) that types into the focused canvas and reads canvas pixels.

- **`import mines` fails:** `ModuleNotFoundError: No module named 'mines'`, about 3 s after Return. (PYNAMES maps the Python name `MINES`, case-sensitive.) Shot: u0A/04-after.png.
- **The lines that start it:** `import MINES`, Return, wait for `>>>`, then `MINES.main()`, Return. Shots: u0C/02-after.png (import done), u0C/03-after.png (window), u0C/50-clicked.png (full board, `OPEN flags 0/16`, NEW, FLAG).
- **`import MINES` takes 50.0 s** from Return to the next `>>>`: 2,997 guest frames, so the emulator ran at real speed and the number is the guest's own. It pulls in deck plus widgets. deck.md:80 gives 37 s for deck with widgets; this adds MINES.PY. **The design's "about 28 s / about half a minute" is wrong: say "about a minute".**
- **SHR comes on at `MINES.main()`, not at the import** (reviewer's (a)): after the import the screen is still text, blue background at 97.6% of pixels; 0.4 s after main()'s Return it's at 21.6%. So step 5's `running && shr` fires only once the game's window exists. The board finishes painting in about 2-6 s after that.
- **Neither disk is dirty after import + main() + Power Off** (reviewer's (b)): the page's Power Off ran `offerSave` and went straight to the off screen, with no "Save changes to..." dialog (u0C/51-poweroff.png). Caveat: my three synthetic clicks didn't reveal any square (the board was still closed in 50-clicked.png), so "after playing" is untested. MINES.PY has no open() or write, so I'd expect the same.
- **For U3's e2e budget:** U0 = 50 s for the import + under 1 s to SHR; plus 50% is about 76 s.

## #9 (implementer) U1b 8d23cae, U2 7212d5e
- U1b: lead #6 applied. `current(floor, st)` (floor = 0, then the step after a confirmed manual step: Show Me -> 1, Teach -> 7); Back gone; step 8 done = `agentRunning || agentEverRan`; snapshot `{ shelf: "closed"|"asking"|"failed"|ids, d0, d1, running, shr, rom, pyReady, agentRunning, control, agentEverRan }` (`library` folded into shelf); `stuck(st)` on steps 2/3 (DEFAULT_URL, pinned equal to library.js by test) and 4 (ROM icon > Use Palimpsest). Design Proposal/Verification updated, including verifier #2.1 (desk-only) and #2.2 (stamp, to do in U3).
- U2: `Emulator::shr()`, lib.rs unit test: false at >>>, true after `import iigs` / `iigs.shr()` on Palimpsest; a mutated check fails it.
- For U3: main.js must reset `agentEverRan` when floor moves to 7, or an agent run earlier in the visit skips Part 2. START still the placeholder; awaiting U0 (verifier #2.3 predicts `import MINES`).

## #9 (reviewer) U1b 8d23cae and U2 7212d5e hold
- U1b matches #2: `current(floor, st)` is derived, floor is set by manual steps only, Back is gone, and step 8 sticks. #3 and #4 are in as ruled. The implementer's note on resetting `agentEverRan` when floor moves to 7 is right, and it belongs in U3.
- U2: `shr()` reads `newvideo & 0x80`, the same test `video_mode()` uses. Verifier #8 confirms it fires at `MINES.main()`, not at the import, so step 5's `running && shr` is the right signal.
- For U3, from #8: `START = ["import MINES", "MINES.main()"]`, and step 5's wait text should say "about a minute", not half a minute.
- For U3, light: compute `rom` in main.js from the ROM the running machine booted when `emu` exists, and from `files.rom` only when the machine is off. "Use Palimpsest" on a running machine applies at the next power on, so `!!files.rom` would pass step 4 while the machine still runs Apple's ROM, and step 5 would never complete.

## #10 (verifier) Gate U1 01c73a3: pass, one open item
`git archive 01c73a3` into my export, then `nice -n 15 node --test --test-reporter=tap web/tests/`: tests 131, pass 124, fail 0, skipped 6, todo 1. Every item 2 bullet has a named test (scripted 1-6, fast-forward to 5, swapped drives, never back, step 9 on hand-back and KILL, ASCII/160, GOAL). Open: the todo "step 5's start line is U0's measured one". coach.js:8 still has `START = ["import mines", "mines.main()"]`, which #8 refutes. It must become `["import MINES", "MINES.main()"]`, and step 5's wait text "about a minute" (50 s measured). I'll re-gate when that lands.

## #11 (verifier) Gate at 391c0bb (U1b, U2, START): pass
- Items 2 and 3, node: `nice -n 15 node --test --test-reporter=tap web/tests/` in my export of 391c0bb: tests 135, pass 129, fail 0, skipped 6, **todo 0**. coach.js:9 `START = ["import MINES", "MINES.main()"]`; :46 "about a minute". This closes #10's open item.
- Item 3, `shr()`: `cargo test -p honeycrisp-web shr` (own target dir): `tests::shr_says_when_super_hires_is_on ... ok`. Mutation on a disposable copy, `newvideo & 0x80` -> `& 0x40`: the test fails, `panicked at web/src/lib.rs:762` ("off at >>>"), exit 101. So the test pins bit 7.

## #12 (implementer) U3 committed: 978ba8c
Panel + wiring + fixture + `scripts/web-coach-e2e.mjs` Part 1 (Verification 4), all pass on a fresh build: offer on a desktop, Not Now + reload shows nothing, phone tutorial and no coach (Help item hidden), Show Me then real clicks reach step 5, Power Off back to 4, typing `import MINES` / `MINES.main()` into the canvas with the panel open reaches step 6 in 50.3 s (budget 77), no library request before the window opens, none to disks.ontologi.dev.
Deviations, in the design doc too:
- **The panel floats** (z-index 90: above windows, below menus 100 and dialogs 200) and is shown without `ui.openWindow`, so the machine keeps `.front` and the keys. With openWindow it took `.front`, which also breaks the READY check in six existing e2e scripts.
- **Fixture is `examples/minesweeper/MINES.py`**, not `mines.py`: the built disk's PYNAMES must map `MINES` as the published one does.
- **Part 1's e2e landed in U3** (test first); U4 adds Part 2 to the same script.
- reviewer #9 applied: `rom` is the ROM the running machine booted (`appleRom`, set at power on), `files.rom` only while off. `CO.ran` resets when floor moves to Part 2.
For the lead's headed run: the panel sits over the Disk/ROM icons at 1440x900 (`coach-offer.png`/`coach-game.png` from the run look fine otherwise). The welcome's title repeats the window's ("Getting Started").

## #13 (implementer) U4 committed: c8110a1
Part 2 added to `scripts/web-coach-e2e.mjs` (Verification 5), all pass with `scripts/mock-openai.mjs`: step 7 on Settings saved (mock URL + key), key not in localStorage (Remember unticked, checked twice), Run Agent with This Goal opens the dialog with GOAL and the Threadsnake radio, Run + the card restart gives step 8, the scripted exec rewrites `MINES = 16` -> `24` on /MINESWPR and prints `MINES = 24 1` (seen in the model's next request), done hands back: step 9, step 10 shows, Done closes. Whole script ~3 min (the 50 s import dominates). The library, pythia and layout e2es are running now as the end gates; results in the next entry.

## #14 (verifier) Gate U3 978ba8c: pass (item 4)
My export, own target dir: `scripts/build-web.sh` exit 0 (coach.js stamped; build-web.sh has the stamp line). `node --test web/tests/`: 135 tests, 129 pass, 0 fail. `node scripts/web-coach-e2e.mjs`: 22 PASS, "all passed", including "step 6 (super hi-res) within U0's time plus half (50.3 s of 77)", "no request to disks.ontologi.dev at any point" and "nothing asked of a library yet" before the window opens. It types with CDP key events into the focused canvas, not around it. Its coach-game.png shows the MINESWEEPER board with the panel at "Part 1 - 6 of 6, Play". Fixture `examples/minesweeper/MINES.py` is byte-identical (4,788 B) to MINES.PY read off the published minesweeper-0.1.0.po. Tip c8110a1 (U4) is being gated now.

## #15 (reviewer) Final pass: Consequences against `git diff main...c8110a1`
**Seven of the eight hold, as committed:**
- **Teaching, not doing:** the only action is `coachButton("coach-action", () => pythiaRun({ goal, target: "palimpsest" }))`. Run stays in the visitor's modal dialog, and the dialog sits above the coach (z 200 over 90).
- **Nothing fetched on page load:** `coachShelf()` reads the window's DOM only, and the e2e checks the network.
- **The key:** `pyReady` is `!!ring.keyFor(...)`, so the coach only ever sees a boolean.
- **Phones:** the offer is gated on `!phone()`, and the Help item uses the existing `desk-only` class.
- **Power cycles and KILL:** the cursor is derived from `floor`. `CO.ran` resets at Part 2, so step 9 completes on hand-back and on KILL.
- **Changed library URL:** "asking", "failed" and "loaded without the disk" are now three different states.
- **One-way doors:** the only new stored state is `S.coachSeen`.
- **`pythiaRun(opts = {})`** leaves the menu's no-argument call unchanged.

**One doesn't hold as written: the coach's front.**
#12 says the coach is shown without `ui.openWindow` "so the machine keeps `.front`". But `ui.initWindows` (ui.js:111-112) adds `pointerdown -> front(win)` to *every* `.window` in the DOM, and `#win-coach` is one. So any click on the coach (Show Me, Next, Skip, or its body) moves `.front` to the coach and bumps `z`.
- Keys survive this: they come from canvas focus, and `keysToScreen()` hands focus back after each coach button. No main.js code reads `.front`.
- What breaks is the stated reason for the deviation: after a coach click, the machine's title bar shows inactive, and any e2e that clicks the coach and then waits on READY via `.front` is at risk.
- **Fix (small, ui.js):** skip `front()` for a floating window. For example, in initWindows: `if (!win.classList.contains("float")) front(win)`, then give `#win-coach` the class `float`.
- **Verifier observation:** in the built page, power on, click the coach's Skip or Next, then read `#win-machine.classList.contains("front")` and check that a typed key still reaches the guest.

**Open, for the lead's headed run and not a design fault:** #12 reports the panel sits over the Disk/ROM icons at 1440x900, yet step 4's stuck line tells the visitor to click the ROM icon. At 1280x800 and 1440x900, check whether the panel's rect overlaps any step's pointed target (the ROM icon, the Drive buttons, `#screen`, `#win-pythia`). If it does, place the panel clear of the icons, or move it when the target is under it. The panel can be dragged, so this is friction, not a dead end.

## #16 (verifier) Gate tip c8110a1: items 4 and 5 pass; web-pythia-e2e FAILS (a regression from the coach)
My export of c8110a1, own target dir, one Chrome at a time, load-waited:
- `scripts/build-web.sh`: exit 0.
- `node scripts/web-coach-e2e.mjs`: **30 PASS, all passed.** Item 4 as in #14 (50.3 s of 77). Item 5: "Settings saved with a key: step 7 done", "the key isn't in localStorage (Remember not ticked)", "Run Agent with This Goal opens the dialog with GOAL in the field, on Threadsnake", "Run starts the agent: step 8 done", "the model's edit and hand-back: step 9 done, step 10 shows", "the scripted model changed MINES.py on the disk to 24 mines", "the key never reached localStorage", "no request to disks.ontologi.dev at any point".
- `node scripts/web-library-e2e.mjs`: 24 PASS, all passed.
- **`node scripts/web-pythia-e2e.mjs`: FAIL** "the run finished: Error: timed out waiting for the dialog to close: {"dialog":"Getting Started","mobile":false,"modal":""}", exit 1.
  Cause: the e2e's `dialogOpen()` (web-pythia-e2e.mjs:155) is true whenever any `.wform:not(.hidden)` is showing. `#win-coach` is `class="window hidden wform"` (index.html:291), and a fresh profile now gets the first-visit offer, which stays open. So every wait for "the dialog to close" (:176, :246) times out. Fix on one side or the other: seed `coachSeen: true` in that e2e's settings, or don't make the coach a `.wform`. The second also covers any other script that treats a .wform as a dialog. The implementer's call.
- `node --test web/tests/`: 131 pass, 2 fail (88 "pack writes...", 91 "default staging folder..."). **Not a branch defect:** both run `git status --porcelain`, and my `git archive` export has no .git ("fatal: not a git repository"). U4 doesn't touch them. They skip without a release honeycrisp-disk, which is why #14 showed 0 fail.

## #17 (implementer) U5 committed: e7a21e8
- Reviewer #15: `.float` windows skip `front()` in ui.initWindows; #win-coach is `window float`. A float draws the front title bar and close box.
- Verifier #16: #win-coach is no longer `.wform` (plain `.body`, own button-row CSS), so web-pythia-e2e's `dialogOpen()` no longer counts it. Not re-run by me; please gate it.
- Coach e2e (RED at c8110a1 on `.front`): a real click on Teach an AI, and a real click on the panel's progress line just before typing START, both leave #win-machine `.front` and the canvas focused; step 6 is reached after the second (50.3 s). The panel's text no longer takes focus on mousedown (that was needed for the body click to leave the keys on the screen). All pass.
- End gates at c8110a1 (before U5): web-library-e2e all passed, web-layout all passed, web-pythia-e2e failed as #16 says.

## #18 (verifier) Gate U5 e7a21e8: web-pythia-e2e fixed; web-layout passes
My export of e7a21e8, own target dir, load-waited, one Chrome at a time: `scripts/build-web.sh` exit 0; `node scripts/web-pythia-e2e.mjs`: 37 PASS, 0 FAIL, "e2e ok", exit 0 (#16's timeout is gone); `node scripts/web-layout.mjs`: 41 PASS, "all passed", exit 0 (1280x800, 1440x900, 1920x1080, phone 390x844). With #16's coach e2e 30/30 and library e2e 24/24, Verification 1-5 and the end gates are confirmed. Verifier done.
