# Review: Getting Started (the coach)

Design: `docs/design/getting-started.md`. Branch `feature/getting-started`, tip fdafefd.
The full exchange is in `getting-started-mailbox.md`.

## What changed because of the review

- **The cursor is derived, not accumulated** (reviewer #2, lead #6). The step
  predicates are levels polled every 250 ms. An accumulated cursor would undo
  Back on every poll, and would keep showing "type the import" after Power
  Off. Now one `floor` (the last manual step confirmed) plus `current(floor,
  st)` decides the step. Back was dropped. Step 8 counts as done once the
  agent has ever run.
- **The ROM and the Threadsnake target** (reviewer #3, #9). A remembered
  Apple ROM boots to no `>>>`, so step 4 waits for the ROM the running
  machine actually booted. The coach's Run button passes `target:
  "palimpsest"`.
- **A library without the disks, or one that doesn't answer** (reviewer #4).
  The snapshot reads the library window's own DOM (closed, asking, failed,
  ids) and shows a stuck line. It never reads the network.
- **The start line** (verifier U0, #8). `import mines` fails with
  ModuleNotFoundError, because MINESWPR's PYNAMES says `MINES` and the map
  is case-sensitive. The line is `import MINES`, then `MINES.main()`. The
  import takes 50 s on the real disk, not the 28 s in deck.md, so step 5
  says "about a minute". SHR comes on at `main()`, so step 5's predicate
  holds.
- **Citations** (verifier #7). The existing `desk-only` class is used
  instead of a new one. `build-web.sh` stamps `coach.js`.
- **The panel floats** (implementer #12, reviewer #15, U5). It's shown
  without `ui.openWindow`, so the machine keeps `.front` and the keys. `ui.js`
  skips `front()` for `.float` windows, and mousedown on the panel's body
  doesn't take focus. The panel isn't `.wform`: as one, a fresh profile's
  first-visit offer made `web-pythia-e2e` wait forever "for the dialog to
  close" (verifier #16).

## Verified

| Check | Result |
|---|---|
| `node --test web/tests/` | pass (coach.js unit tests included) |
| `cargo test` for `shr()` | pass; a mutation to the wrong bit fails it |
| `web-coach-e2e.mjs`, Parts 1 and 2 | 30/30; game at 50.3 s against a 77 s budget; the mock model sets MINES = 24 on the disk; the key is never in localStorage; disks.ontologi.dev is never asked |
| `web-library-e2e.mjs` | 24/24 |
| `web-pythia-e2e.mjs` | 37/37 at e7a21e8 (it failed at c8110a1) |
| `web-layout.mjs` | 41/41 at 1280x800, 1440x900, 1920x1080 and phone |
| Lead's run of the built page against the **real** library (localhost:8765, muted Chrome) | Part 1 end to end: offer, Show Me, the library's Drive buttons, Power On, typed lines; the coach advanced itself at every step; Minesweeper drawn within 5 s of SHR, 70 s after typing |

## Not verified / known

- **Part 2 against a real model.** Only the mock was run. One paid
  OpenRouter run with Maddy's key is needed to see whether GOAL works as
  worded.
- **Whether real play writes the disk.** No synthetic click opened a
  square. If play does write the disk, Power Off would ask to save partway
  through.
- **The panel covers the icons.** At 1280x800 and 1440x900 it covers the
  ROM, Disk and Monitor icons. The desktop has no free space there, and the
  panel can be dragged. It matters only for step 4's line about an Apple
  ROM, which names the ROM icon.
- **The welcome step's title** repeats the window's title.
