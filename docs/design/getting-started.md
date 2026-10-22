# Getting Started: a guided walkthrough for the web page

**Status:** DRAFT · **Weight:** design · **Test command:** `node --test web/tests/ && scripts/build-web.sh && node scripts/web-coach-e2e.mjs`

## Situation

Someone asked for a first-time walkthrough. Today the web page teaches
only phones: `web/www/tutorial.js` has seven `STEPS`, shown as modal
Next/Back dialogs by `tutorial()` in `web/www/main.js`. They run on a
phone's first visit (`S.tutorialSeen`) and from Help ▸ Phone Tutorial,
which has the `phone-only` class. A desktop visitor gets nothing. Getting
to something that looks good takes steps nobody would guess:

1. File ▸ Disk Library…, then insert deck and Minesweeper (both live since
   2026-10-22, as `deck-0.2.0.po` and `minesweeper-0.1.0.po`).
2. Power on.
3. Type the import at `>>>` and wait about 28 s. That's `import deck`
   reading about 60 KB at the real machine's disk speed (`docs/deck.md`).

Pythia adds a key, a settings window and a goal on top of that.

Maddy's decisions (2026-10-22):
- **A guided coach:** a non-modal panel beside the machine that watches
  the page and moves on when the visitor has done the step. Not slides.
- **When it shows:** offered once on a desktop's first visit, and always
  available from Help ▸ Getting Started.
- **Part 2 teaches Pythia** by having the agent change the game: make it
  harder, then the visitor plays the result.

The page facts this design rests on (read from the code):
- The page's Disk 1 and Disk 2 are `emu.insert_disk(0|1, …)`. An 800K
  image goes into 3.5" drive 1 or 2 (`web/src/lib.rs`).
- With no 5.25" disk, `/` is the first 3.5" volume, and the other volume
  joins `sys.path` as `/NAME` at the first disk lookup
  (`docs/threadsnake-disks.md`). So with deck in drive 1, `/` is DECK and
  MINESWPR is `/MINESWPR`. Either order would import.
- `MINES.PY` defines `main()` and doesn't call it. The import alone starts
  nothing.
- Library inserts are named `<id>-<version>.po` (`libraryWindow`,
  main.js).
- Pythia state is already readable: `pythiaSetUp()`, `ring.keyFor(PY.endpoint)`,
  `emu.agent_running()`, and `emu.agent_control()`, which is `"yours"` on
  hand-back.
- `pythiaRun()` restarts a machine that has no card. The disks stay in.
- No wasm accessor tells whether super hi-res is on. The core has
  `sys.video.newvideo & 0x80` (`src/system.rs:147`).

## Proposal

### The walkthrough as data: `web/www/coach.js` (new, pure, no DOM)

```js
export const PARTS = [{ title: "Getting Started", steps: [...] }, { title: "Pythia", steps: [...] }];
// A step: { id, title, lines: [...], point?: [selectors], done?: (st) => bool, tick?: (st) => text,
//          stuck?: (st) => text, manual?: "Next label", end?: "End label", action?: "Button label" }
export function snapshot(src) { … }      // the state the steps read, from plain values
export function current(floor, st) { … } // the first step >= floor whose done(st) is false
export function progress(cursor) { … }   // "Part 1 - 3 of 6"
export function ticks(cursor, st) { … }  // "* deck is in drive 1", for this part's finished steps
```

`st`, the snapshot, is plain data built by main.js:
- `{ shelf, d0, d1, running, shr, rom }`: the Disk Library window
  (`"closed"`, `"asking"`, `"failed"`, or the ids it lists, read from the
  window's own DOM, never the network), the two disk names, power, SHR
  on, and whether an Apple ROM file is set;
- `{ pyReady, agentRunning, control, agentEverRan }`.

**The cursor is derived, not stored.** The one stored value is `floor`:
0 at first, and the step after a manual step once the visitor confirms
it (Show Me sets 1, Teach an AI sets 7). Each poll shows
`current(floor, st)`. The done predicates are levels, so Part 1 corrects
itself: Power Off at step 5 shows step 4, and closing the library with
only deck in shows step 1. Manual steps are a ratchet, so the Run
restart (SHR off) can't drag Part 2 back to step 5.

The steps:

| # | Step | Done when |
|---|---|---|
| 0 | **Welcome.** One line, **Show Me** / **Not Now** | manual |
| 1 | File ▸ Disk Library… (points at the File menu) | `shelf` isn't `"closed"`, or both disks in |
| 2 | deck → **Drive 1** (points at `[data-id=deck]` Drive 1) | `d0` or `d1` starts `deck-` |
| 3 | Minesweeper → **Drive 2** | the other drive starts `minesweeper-` |
| 4 | Power on (points at the Power On button). With a ROM file set, says ROM icon ▸ Use Palimpsest | `running && !rom` |
| 5 | Click the screen, type `import MINES`, Return; when `>>>` is back, `MINES.main()`. "The import loads deck from disk at the real machine's speed: about a minute, once." (U0: 50 s; SHR comes on at `main()`) | `running && shr` |
| 6 | Play: click a square; FLAG marks mines; NEW starts over. **Teach an AI to Change It** / **Done** | manual |
| 7 | Pythia ▸ Pythia Settings…: OpenRouter, a key from openrouter.ai/keys, the model as given. "Each step is a paid call to your account." | `pyReady` |
| 8 | **Run Agent with This Goal** (a coach button: `pythiaRun({ goal: GOAL, target: "palimpsest" })`). Run restarts the machine; the disks stay | `agentRunning \|\| agentEverRan` |
| 9 | Watch the Pythia window; KILL stops it | `control === "yours"`, or `agentEverRan && !agentRunning` |
| 10 | Play the harder game. Reply in Say, or End. File ▸ Save Disk 2 keeps the change. **Done** | manual |

Steps 2 and 3 accept either drive order, and have a `stuck(st)` line: a
loaded shelf without the disk says to set Library to
`library.DEFAULT_URL` and press Load; a failed one says the library
didn't answer. Step 8's done sticks after the run ends, or step 9 would
fall back to it. Maddy's order is what the text
teaches, but nobody gets stuck on it.

`GOAL` is in coach.js, and tests pin it: "Minesweeper is MINES.PY on the
MINESWPR disk in drive 2. It uses the deck library on drive 1. Make it
harder: 24 mines instead of 16. Change the file on the disk, then start
it (import it, then main()) so I can play."

All text is printable ASCII, for the pixel font, the same rule
tutorial.js follows.

### The panel: `#win-coach`

- **Markup:** a `.window` in `web/www/index.html` with title, body and
  buttons, following `#win-library`'s markup. It floats (`z-index` above
  the other windows, below the menus and dialogs) at the desktop's
  right, over the icons, and is shown without `ui.openWindow`, so the
  machine stays the front window and keeps the keys.
- **Header:** a progress line, `Part 1 - 3 of 6`.
- **Ticks:** each step done in this part shows a `* ` line ("deck is in
  drive 1").
- **Skip** ends the walkthrough. The close box does the same.
- **No Back:** the cursor is derived, and the ticks already show what's
  done.
- **Pointing:** the current step's `point` selectors get the class
  `coach-point`, an outline pulse in `web/www/style.css`. A menu title is
  pointed at until its menu opens. The class is cleared on every step
  change.
- **Updates:** main.js polls `coach.snapshot(...)` every 250 ms while the
  panel is open. It doesn't hook `tick()`, because the machine may be off.
  `current()` runs on each poll, and the panel's text is updated in
  place (the buttons aren't rebuilt under a focused one).
- **Resuming:** opening the panel shows the first step not done.
  Remembered disks make a reload resume where the visitor was. Only
  `floor` is kept, and only while the page is open.

### Wiring (main.js, index.html)

- **Help ▸ Getting Started…** (`data-act="coach"`), with the class
  `desk-only`, which style.css already hides on phones. Its action is `coach()`.
- **The first-visit offer:** after `ui.openWindow(machine)`, call
  `if (!phone() && !S.coachSeen) coach()`. That opens step 0. Show Me,
  Skip, Not Now, closing the panel and finishing all set `S.coachSeen =
  true` and `save()`.
- **`pythiaRun(opts = {})`:** gains `opts.goal`, the goal field's initial
  value in place of `PY.goal`, and `opts.target`, the radio's initial
  value. `PY.goal` is still saved only when Run is
  pressed, as now.
- **The build:** `scripts/build-web.sh` stamps `./coach.js` in main.js,
  as it stamps every module.
- **The wasm:** `pub fn shr(&self) -> bool` in `web/src/lib.rs`, which is
  `self.m.sys.video.newvideo & 0x80 != 0`.

### A fixture for the end-to-end test

`examples/minesweeper/MINES.py`, extracted from the published image
(LF line ends; the name is `MINES.py` so the built disk's PYNAMES maps
`MINES`, as the published one does). The
e2e builds its disk with `honeycrisp-disk`, as `web-library-e2e.mjs`
builds its two. Tests never reach disks.ontologi.dev.

## Consequences

- **Teaching, not doing.** The coach never inserts a disk, powers on,
  types, or saves settings for the visitor. Its one action is opening Run
  Agent with a goal already in the field. Run is still the visitor's
  click, and that dialog already names the model and says each step is a
  paid call.
- **The privacy rule holds:** nothing is fetched on page load. The
  welcome and the first-visit offer don't touch the library. The fetch
  happens when the visitor opens the Disk Library, as now
  (`docs/design/disk-library.md`).
- **Keyboard focus stays on the machine.** The coach never calls
  `focus()` and never takes keyboard events. Typing `mines.main()` into
  the canvas must work with the panel open. Its buttons are not default
  buttons, and Return in the canvas is the guest's.
- **The key is never stored or read by the coach.** `pyReady` is computed
  from `ring.keyFor()` as a boolean, and the coach never sees the key.
- **Phones are unchanged:** the phone tutorial still runs first, and the
  coach is neither offered nor listed there.
- **Power cycles:** the coach survives Power Off, the Run restart and
  KILL. Its state is only the cursor and the poll.
- **A changed library URL:** if `S.library` points at a library without
  deck or Minesweeper, step 2 says so ("this library has no deck: Load
  the default") instead of waiting forever. The coach reads the library
  window's shelf for that, not the network.
- **No one-way doors.** The new stored state is one boolean
  (`coachSeen`) in the existing settings object. Visitors from before
  this ships will be offered the coach once, which is intended.

## Verification

1. **U0, the premise (verifier, before U3's text is frozen):** in the
   built page, with deck-0.2.0 in Disk 1 and minesweeper-0.1.0 in Disk 2,
   power on and find the exact line that starts the game (`import mines`
   then `mines.main()`, or the case PYNAMES needs). Measure the seconds
   until SHR comes on. The coach's line 5 uses both. **If the game won't
   start in this setup, stop: the walkthrough is wrong, not the code.**
2. **U1, `web/tests/coach.test.mjs` (RED first):**
   - `current` over a scripted run of snapshots visits steps 1 to 6 in
     order;
   - it fast-forwards from a snapshot with both disks in and the machine
     running to step 5;
   - swapped drives pass steps 2 and 3;
   - it never goes below `floor`; Power Off at step 5 shows step 4;
     closing the library with only deck in shows step 1;
   - a ROM file holds step 4, and its `stuck` line names Use Palimpsest;
   - step 9 completes on hand-back and on KILL, and after step 8 the run
     ending doesn't return to step 8;
   - steps 2 and 3's `stuck` lines for a shelf without the disk (naming
     `library.DEFAULT_URL`) and a failed one;
   - every string is printable ASCII, each line is at most 160 characters,
     and `GOAL` names MINES.PY, 24 and main().
3. **U2, `shr()`:** RED as a parity or e2e check that it is false at
   `>>>` and true after `import iigs; iigs.shr()`, or whatever Threadsnake
   call turns SHR on.
4. **U3, the panel:** `web-coach-e2e.mjs` in headless Chrome, always
   `--mute-audio`, with a local library server serving both disks:
   - a fresh profile on a desktop viewport shows the offer;
   - a phone viewport shows the phone tutorial and no coach;
   - after Not Now, a reload shows nothing;
   - Show Me, then the real clicks: the library's Drive buttons and
     Power On. The coach reaches step 5 by itself;
   - typing the U0 line into the canvas with the panel open reaches step 6
     (SHR), within U0's time plus 50%;
   - no request to disks.ontologi.dev at any point, and none before the
     library window opens.
5. **U4, Part 2 with `scripts/mock-openai.mjs`:**
   - after Settings are saved with the mock URL and a key, step 7
     completes;
   - Run Agent with This Goal opens the dialog with GOAL in the field;
   - Run starts the agent: step 8;
   - the scripted model edits MINES (`MINES = 24`) and hands back: step 9
     completes, and step 10 shows;
   - the key never appears in localStorage unless Remember was ticked
     (as in `web-pythia-e2e.mjs`).
6. **Run the shipped thing:** the lead serves `dist/web`, does the
   walkthrough by hand in headed Chrome to the game on screen, and takes a
   screenshot before calling it done.

Gates: `node --test web/tests/`, `scripts/build-web.sh`,
`node scripts/web-coach-e2e.mjs`, and the existing
`node scripts/web-library-e2e.mjs` and `node scripts/web-pythia-e2e.mjs`,
because main.js's library and Pythia code is touched. `cargo test` only
for the `web` crate (`shr()`).

**What would show this is wrong:**
- U0 fails, so the game doesn't start in the taught setup;
- the 50 s import (U0) makes step 5 feel broken even with the warning (to be
  judged in the headed run);
- a real model can't make the edit in a reasonable number of steps. That
  needs one live run against OpenRouter, Maddy's key, a few cents.

## Open

- **A live Pythia run:** one paid run on OpenRouter with the default
  model, to see whether GOAL is achievable as worded. It needs Maddy's
  key, so it's a hand-check, not CI.
- **Out of scope:**
  - the coach on phones;
  - a "do it for me" button;
  - localizing the text;
  - a 5.25" walkthrough;
  - teaching Applesoft or a ROM.
- **The fixture:** this design commits Minesweeper's source to the public
  repo as `examples/minesweeper/`. It's already public in the library.
