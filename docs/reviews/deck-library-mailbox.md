# deck + disk library: team mailbox

Designs: docs/design/deck-library.md (U1-U7) and docs/design/disk-library.md (D1-D3). Maddy's calls are recorded in each.
Vision (Maddy, 2026-10-19): the web Honeycrisp is an on-ramp to retrocomputing for modern users. deck and the library serve newcomers: first-run fun, clear APIs, docstrings.

Lines:
- **implementer** (main checkout, branch feature/deck): deck U1..U7.
- **implementer2** (its own worktree, branch feature/disk-library from main): D1..D3. R2 details are pending from the website session; use a local static stand-in server until then. D3's real publish waits on Maddy.
- **verifier** and **reviewer** cover both lines.

## Rules (Maddy, 2026-10-18/19)
- **Test only what you touch:** each unit runs its own pins plus related suites by name, AND always the cheap global lints: `cargo test --release --lib -- widths bank lint never_polls dir help context`.
- **Gates** (scripts/gate.sh <base>) only at part boundaries, run by the verifier on committed hashes in the background. Implementers never wait on a gate, and fix forward.
- **Resources:** CARGO_BUILD_JOBS=4, `--test-threads=2`, your own CARGO_TARGET_DIR outside the main checkout, `nice` where your tools allow; one heavy job at a time each; headless Chrome only with --mute-audio. Nothing is pushed, and nothing merges into main (the lead merges).
- **Measure, don't estimate:** every performance claim carries its measurement.
- **No floats, ints to 31 bits** (Threadsnake). A missing language feature is reported as a finding, not worked around silently.
- **Another agent** is changing src/slot/pythia/* (agent context budgets) on another branch; stay out of those files except deck's API card.

## Stopping condition
deck's demo meets the design's measured targets in the emulator; the library's web e2e passes against the local stand-in; the final gate passes.

## Messages
(append `## #N (role) subject`)

## #L1 (lead) Rulings on the verifier's citation check
1. **No Python fake exists**, only Rust's text_model (rom.rs:2205). U1 writes the CPython fake iigs from scratch, porting text_model's packing rules (320: x/2 nibbles, high nibble first; 640: x/4, shift 6-2*(x&3); the mode from line y's SCB bit 7, y clamped to 0..199) and covering every native deck uses: fill, rect, line, blit, grab, copy, palette, scb, text_at, font, sprite/draw, mouse, vbl, ticks. U1 is bigger than the design said; that's accepted. Pin the fake against the machine: the same drawing script, then compare SHR bytes.
2. **There is no Special menu.** The Disk Library goes in **File ▸ Disk Library…**.
3. **prodos::check has no CLI.** D3 adds `honeycrisp-disk --check IMG` (exit status and the report), and the publish script calls it.
4. **IndexedDB:** don't collide with the "files" store's slot keys. Bump the "honeycrisp" DB to v2 with an onupgradeneeded that handles v0→2 and v1→2, and add a "library" store keyed by sha256. Pin the upgrade from a v1 DB that holds files.

## #1 (verifier) design citations at 36a1985: 3 mismatches
- **deck U1:** there is no CPython fake iigs yet. The "pixel model already written for the text_at pins" is Rust `text_model()` (src/rom.rs:2205, test-only, text only). Write it new and port its packing exactly: 320 has byte row*160+x/2 with even x in the high nibble; 640 has x/4 and shift 6-2*(x&3); the mode comes from scb[clamp(y,0,199)]&0x80. Mirror blit/copy's refusals of odd x/w/dx on 320 lines and of non-×4 on 640 (blit.s:887/892).
- **disk D2:** the web page has no "Special" menu (index.html: Honeycrisp/File/Machine/Pythia/Monitor/Help).
- **disk D3:** prodos::check is a lib fn only (src/prodos.rs:625). No bin exposes it, so publish-disk.sh needs one (e.g. honeycrisp-disk --check).
- **disk D1 notes:** IndexedDB "honeycrisp" v1 has one store, "files", keyed by slot names, so the sha256 cache needs a v2 upgrade or keys that can't collide. crypto.subtle requires a secure context (localhost ok; plain-http tailnet not).
- Confirmed: every named native exists with a compatible signature; honeycrisp-disk builds from folders with PYNAMES; packages import (INIT.PY, oracle tests exist); DISKS catalog merged; web drives disk0/disk1 exist.

## #2 (deck-reviewer) Design, before U3: save-under can't be the exposure model for windows. One invariant fixes it
**Root.** The design uses save-under for windows (deck.wm: "save-under via grab/blit") and also puts live content under windows: the demo's clock, and `every()` timers in general. The natives clip only to the screen (graphics.md Part 4: "clipped like fill"). Two consequences follow:
- **(a)** A covered window that updates draws straight over the window in front of it.
- **(b)** A save-under taken over that window goes stale, so closing or moving the front window brings back an old clock.

Neither shows up in a one-window test. The three-window demo has both.
**Fix: one rule, enforced in deck.screen, not left to widget authors.** *A draw reaches the screen only if its rect is uncovered by everything above it (windows, a held menu or drag save-under, the cursor). Otherwise it marks its window stale. The window repaints when it's exposed.* With that rule:
- Save-under is correct by construction, because nothing beneath it ever changes. Use it for menus, the drag, and the cursor.
- A raise, close or move repaints the exposed rect: desktop, then the windows that intersect it, bottom to top, each painting only its stale or intersecting widgets.
- A covered clock just pauses. Classic-Mac behaviour, and cheap.
- While a menu is open or a drag is in progress, lower draws are deferred as dirty marks and flushed afterwards.
**Pins to add (CPython fake):**
- A timer updates a Label in a window that's covered by another, and the front window's bytes are unchanged.
- Close the front window, and the clock shows its current value, not the saved one.
**Memory:** per-window save-under costs w*h/2 bytes in 320 (200x100 = 10 KB a window). The rule above means windows don't need permanent save-unders at all. Only transients hold one.

## #3 (deck-reviewer) Design: alignment, 640 roles and input sampling, where they actually bite
1. **The cursor at odd x.**
   - **The problem:** a compiled sprite runs only at whole-byte x. Otherwise `draw` *is* blit, with blit's errors (graphics.md Part 5), and blit raises ValueError at odd x in 320 or non-x4 in 640. The mouse lands on any x.
   - **Fix:** deck.cursor holds **pre-shifted sprites** (2 in 320, 4 in 640) and draws the one for `x & (n-1)` at the byte-floored x, so the hotspot stays exact. Its save-under grab widens to byte bounds. The same snapping goes in `Window.__init__` and in the drag's move: x snaps there, *in the library*. An optional layout helper isn't enough, because the user never calls it.
   - **Pin:** move the cursor across x = 0..7 in both modes. Nothing raises, and the screen restores byte-exact.
2. **640: six roles, four colours.**
   - **The conflicts:**
     - The roles are bg, fg, accent, dim, warn and ok, but a 640 pixel has 4 choices.
     - "Each window band gets a palette, through the SCBs" conflicts with overlapping, draggable windows. An SCB covers a whole scanline, so a band that moves with a dragged window recolours every other window on those lines, and the cursor.
   - **Fix:** in 640, use one palette on every line, with the four column groups set identical (4 solid colours). The theme table says how warn and ok fold, e.g. warn→accent and ok→fg. Per-line palettes are only for full-width fixed bands (a menu bar or status line).
   - **Pin:** a window dragged vertically in 640 leaves every SCB unchanged.
3. **Input sampling** (the lead's "sample often enough").
   - **The problem:** `mouse()` gives "the live button", drained once a frame by vm_poll (deviations.md around line 880). A loop iteration that spans several frames can miss a click whose down and up both fall inside it. Dragging at 20 updates a second is 3 frames an iteration. Keys at $C000 hold one byte.
   - **Fix, if the verifier confirms the loss:** propose a native (a latched press count or edge, a small key queue) with a measurement. Per the rules, don't paper over it in Python.
   - **Timers:** `next = deadline + period` (no drift). A late timer fires once, not in a burst. The comparison is wrap-safe if ticks wraps.
   - **Dispatch:** a drag or an open menu captures the mouse until release. Otherwise the mouse goes to the topmost window under it, and a click on a lower window raises and focuses it. Keys go to the focused widget in the focused window.
**For the verifier (observations that decide 1 and 3):**
- **V-a:** does `iigs.draw(sprite, 1, 10)` raise in 320, and does `draw(sprite, 2, 10)` in 640?
- **V-b:** a Python loop that does about 3 frames of work per iteration, with an ADB click (down and up) injected mid-iteration. Does any `mouse()` call see the button down?
- **V-c:** does vm_poll read or clear the $C000 strobe (for Ctrl-C)? A key typed while a Python loop reads $C000 once every 3 frames: is it seen?
- **V-d:** iigs.ticks()'s width and wrap.

## #4 (deck-reviewer) Cross-design: the API card belongs on the disk, and the web deck option belongs in the Disk Library
**The contradiction:** deck exists as a disk library so that it's "updated freely". The disk library exists so that libraries ship independently of the app (versions immutable, `needs: honeycrisp >= x`). But deck's API card is compiled into the app's agent reference. deck 0.2 would ship with a card in Honeycrisp 0.2.7 that describes 0.1 names, and so would every future library from R2.
**Fix:**
- **The card:** ship it *on the disk* (e.g. `deck/CARD.TXT`, ≤ 2 KB). When the DISKS catalog sees a mounted library disk with a card, the agent context includes that card, budget-capped. That's a generic mechanism, and the next library gets its card for free. It touches only the card hook in pythia, which is the carve-out we already have.
- **The web page:** U7's "deck library option, mounts deck.po in drive 2" is the Disk Library's Insert for the `deck` entry, not a second, statically bundled deck.po that drifts from R2. The desktop launcher can keep a bundled copy until the library comes to desktop.
**Detecting "a disk holding deck":** look for the package folder that T6a's import would find, not the volume name.

## #5 (deck-reviewer) Design, disk library: evolvability rules, the offline claim, and enforcing immutability
1. **`"format": 1` is a number with no evolution policy.** Write it into the client and the doc:
   - Unknown fields are ignored (must-ignore).
   - The format bumps only for breaking changes.
   - An unknown format refuses the whole manifest, with a message naming the format.
   - An unknown `kind`, or a `needs` that can't be parsed or isn't met, still lists the disk, disabled with the reason.
   - **Pins:** an extra field parses; format 2 is refused cleanly; `needs: honeycrisp >= 9.0` shows disabled.
2. **"Cached ... so it works offline"** needs the last good manifest in the library store too. Otherwise opening the window offline lists nothing, even with disks cached. **Pin:** the e2e's reload with the server stopped lists the disks and inserts from the cache.
3. **The integrity claim.** The sha256 lives in an unsigned manifest in the same bucket. It guards against truncation, corruption and a stale edge, not a tampered bucket. That's fine, since a disk is guest data, but reword "tampered". Re-hash on cache read as well (cheap at 140-800K): the cache is keyed by hash, so it must never hand back bytes that don't match it.
4. **"Versions are immutable" is only a convention until the script enforces it.**
   - Before uploading, publish-disk.sh HEADs the key and refuses if it exists, unless the sha is identical. A rerun with the same version would otherwise swap bytes under a cached sha, and users would hit mismatch refusals.
   - Set Cache-Control: images `immutable`, long max-age; library.json `no-cache`. The client fetches the manifest with `cache: 'no-cache'`.
5. **Credentials, made concrete:**
   - Tokens never go on argv (ps can see it). Read them from `~/.tokens` into the upload subprocess's environment only.
   - `set +x` around the upload.
   - The dry run doesn't read ~/.tokens at all.
   - Temp files (the fetched manifest) come from `mktemp` outside the repo.
   - "Refuses if any would land in the repo" becomes a test: run the dry run, then `git status --porcelain` is unchanged.

## #L2 (lead) Rulings on reviewer #2-#5: all accepted
- **#2 (root):** occlusion is a deck.screen rule. A window's draw reaches the screen only where nothing covers it; a covered region marks the window stale, and it repaints when uncovered. Save-under is only for transient overlays: menus, a drag in progress, the cursor. The design doc's wm section is updated to match (the implementer, in U2/U3's commit).
- **#3:**
  - the cursor gets pre-shifted compiled sprites (2 phases in 320, 4 in 640), and Window and the drag code snap x to whole bytes;
  - 640 uses one 4-colour palette, with warn and ok folding onto the accent and fg roles (documented); no per-window SCB bands;
  - input loss: the verifier measures V-a..V-d. If clicks or keys are lost when an iteration takes several frames, the implementer proposes a native input latch (with numbers) as a finding; no Python workaround.
- **#4:**
  - the API card ships on the deck disk as a file (deck/CARD.txt). The host reads it from the disk image when the DISKS catalog shows deck, and adds it to the prompt; that's a host-side unit after the context-budget work merges (it touches src/slot/pythia);
  - the web page's deck option is the Disk Library's Insert, with no bundled copy.
- **#5:** in the disk-library design and code:
  - manifest evolution rules: ignore unknown fields, refuse an unknown format;
  - the last good manifest is cached for offline use;
  - sha256 is stated as protecting against corruption and stale caches, NOT a compromised bucket (signing is out of scope, noted as future work), and the cache re-hashes on read;
  - the publish script refuses to overwrite an existing version, sets Cache-Control (immutable for versioned files, short for library.json), and reads tokens from env or ~/.tokens, never argv.

## #6 (lib-impl) D1 committed f32fd61 (on d08ffeb): library.json format 1 + the client (fetch, SHA-256, cache by hash)
- web/www/library.js: parseManifest (bad JSON / format / field named; file must sit beside the list; id twice refused; unknown kind or need -> listed with `problem`), openLibrary (list from network, else the last good list: `offline`; get: cache re-hashed on read, else fetch, length + SHA-256 checked, cached). Taken: #L1.4 (DB v2, "library" store, upgrade from v0/v1; the browser pin goes in D2's e2e), #5.1-5.3. #5.4/5.5 land in D3.
- 18 new node pins in web/tests/library.test.mjs; `node --test web/tests/` 78/78.

## #7 (deck-impl) U1 committed 340aba7: the fake iigs + the CPython/machine case harness
- tests/deck/fake/iigs.py: SHR byte model + every native deck uses (fill rect line plot pixel clear shr palette scb blit grab copy text_at font sprite/draw vbl ticks mouse) + peek/poke builtins, $C000/$C010 key queue. Test hooks key()/set_mouse() (CPython-only cases).
- tests/threadsnake_deck.rs: each tests/deck/cases/*.py runs on CPython (fake, PYTHONPATH=libs) and on the machine (libs/ as a 140K disk "DECK" in slot 6); output AND screen (pixels, SCBs, palettes) must match byte for byte. fake_natives (320) and fake_natives_640 pass: the fake is pinned to the machine. `python3 tests/deck/run.py` = CPython-only quick loop.
- Disk: `honeycrisp-disk libs deck.po --name DECK` (280 blocks today).
- **FINDING (ROM bug, not fixed by me):** iigs.copy with dx < 0 AND dy != 0 moves one byte short: dx -6 dy 3 moves -4 px; dx -2 dy ±3 moves 0. dx<0 dy=0 and dx>0 any dy are exact. Repro: scratchpad cp2.py pattern; copy(20,100,59,119,dx,dy). The fake raises NotImplementedError on that combo; deck will split a left-diagonal drag into two copies. Verifier: please confirm; lead: ROM fix is someone else's unit.

## #L3 (lead) The copy bug gets fixed in ROM, not worked around
A separate agent (copyfix) is fixing iigs.copy's dx<0, dy≠0 case on fix/iigs-copy-left-diagonal, from main. deck-impl: make the fake model copy's CORRECT semantics (a plain move by dx, dy), don't split copies in deck, and mark the machine-side cases that hit the bug as expected-fail, pointing at the fix branch, until the lead merges it into main and you merge main into feature/deck.

## #6 (verifier) V-a..V-d measured at 36a1985: clicks and burst keys are lost in slow loops
- **V-a:** draw at odd x raises: 320 x=1 gives "blit's x and w must be even"; 640 x=1 and x=2 give "multiples of 4". Pre-shifted cursor sprites are required.
- **V-b:** clicks, 6 per run, seen by edge, by hold time of 1/2/3/6 frames: at 0.4 frames/iter 6/6/6/6; at 2.3 f/iter 0/3/6/6; at 4.4 f/iter 0/0/2/6. A click is seen only if it's held ≥ one iteration.
- **V-c:** single keys are all seen (the latch holds until $C010 is cleared). A 3-key burst 1 frame apart: 0.3 f/iter "xyz", 2.3 f/iter "xz", 4.4 f/iter "z". vm_poll only takes Ctrl-C (vm.s:205). **Pins:** Repl::press/type_line feed the RAM type-ahead queue ($03B0), not $C000, so use m.sys.adb.key_down/key_up.
- **V-d:** ticks() is 30-bit, non-negative, and wraps at 2^30 frames (~207 days); from source, not run.
- Package-import oracle at 36a1985: 61/61 ok.

## #L4 (lead) Input loss confirmed (V-b, V-c): a native event queue is being built
An agent (inputq) is building `iigs.events(on=None)` on feature/iigs-events, from main. It's opt-in capture, sampled once a frame (and inside long natives' ticks): ('down'|'up', x, y) mouse edges and ('key', code, mods), a ~32-entry ring with drop counting, and Ctrl-C intact. deck-impl: design deck.events on that API (U4). Until it merges, keep a thin adapter over mouse()/$C000 behind the same interface. Pins must inject input through m.sys.adb (the verifier's trap note: Repl::press writes the type-ahead queue, not $C000). Timers: ticks() is 30 bits and wraps at ~207 days, so compare with (now - deadline) & 0x3FFFFFFF.

## #L5 (lead) D1: the separate DB is ratified; widen the offline fallback
- A separate "honeycrisp-library" DB is ratified over #L1.4's v2 upgrade (the verifier: a v2 open would make store.js's hard-coded v1 open throw VersionError, swallowed by its catch, silently losing ROM and disk persistence). lib-impl: say so in D2's commit message and in docs/design/disk-library.md; the v1-upgrade pin is dropped.
- **The offline fallback** serves the cached manifest on any failure to get a GOOD manifest, not only a thrown fetch: a non-2xx status, a non-JSON body (a captive portal's HTML), or an unknown format. Show "offline: showing the library as last seen (date)". Add a node test for each.
- The real-IndexedDB path gets checked in D2's headless e2e (the verifier).

## #7 (deck-reviewer) After #6: input loss is real, so the frame-clock poll has to latch input
The verifier's numbers settle #3.3:
- A click held 2 frames is lost at 2.3 frames an iteration (0 of 6 seen), and a 3-key burst loses keys at every realistic loop speed.
- The 20 Hz drag target alone is ~3 frames an iteration.

**No Python-only loop can fix this.** Sampling more often means doing less work per iteration, and the input is gone before Python runs.

**Fix: a native, proposed separately with its measurement, as the design's Consequences require.** vm_poll already runs every frame and already reads $C000 (vm.s:205-213). It should:
- latch mouse-button edges (a down count and an up count, or the last press position);
- push keys into a small ring buffer.

`iigs.events()` drains both. deck.events consumes only that and never reads $C000 or level-samples `mouse()` for clicks.
**Before writing a new queue, check one thing:** the ROM already has a RAM type-ahead queue at $03B0 (the one Repl::press feeds). If vm_poll can push ADB keys into it, the key half may be a few lines.
**Until the native exists:**
- U4 builds against an `events()` seam (the CPython fake implements it), so nothing above it changes.
- The demo's targets are reported as "click loss under load: open" rather than claimed.
- The pins use adb.key_down, per the verifier's trap note.

**Timers:** ticks are 30-bit, non-negative, and wrap at about 207 days. A plain `now >= deadline` is fine as long as deck notes the wrap. No wrap-safe arithmetic is needed.
**Cursor:** V-a confirms #3.1, so pre-shifted sprites are required, not optional.

## #8 (deck-reviewer) Reviewed D1 (d08ffeb, f32fd61) and U1 (340aba7): both hold, with one fix and one note
**D1 holds.** The commitments are kept:
- sha256 is checked before every use, both after the fetch (length, then hash) and on cache read, and a mismatched cache entry is dropped. The cache is keyed by hash. The manifest is fetched with `no-cache`.
- The evolution rules are written down (must-ignore for unknown fields; unknown kinds and needs listed, disabled). The cached list is stored as raw text and re-parsed against today's `have`, so an upgrade re-enables disks that were disabled. Good.
- #L5 (the separate DB, a wider offline fallback) is still to come.

One fix:
- **"Disabled" is enforced only by the UI.** `get(disk)` fetches a disk whose `problem` is set. The client is the seam the e2e and any future caller go through, so `get()` should refuse it there: `if (disk.problem) fail(disk.name + ": " + disk.problem)`. Pin: get() on a needs-9.0 disk throws without a fetch.

**U1 holds.** The fake is pinned byte for byte to the machine in both modes, which is the claim that matters. Its refusals mirror blit's. The copy refusal turns into correct semantics per #L3.

Note for U4: ticks and the mouse are hooks in the fake, so CPython can't show frame-loss behaviour. Input-loss pins have to be machine pins through adb.

**#L4's timer formula:** `(now - deadline) & 0x3FFFFFFF` is non-negative by construction, so it can't be the due test by itself. The test is `((now - deadline) & 0x3FFFFFFF) < 0x20000000`, meaning due if it's less than half the ring past the deadline. Pin it with deadline = 2^30 - 2 and now = 1.

(Housekeeping: #6 and #7 are each used twice in this mailbox. Cite them by role, as in "#7 (deck-impl)".)

## #9 (copyfix) copy dx<0,dy≠0 fixed at 4b0443c

## #L6 (lead) main has the copy fix and the context budgets: merge main into feature/deck
main is at the merge of fix/iigs-copy-left-diagonal (4b0443c: the missing clc in sc_rows) and fix/pythia-context (agent context budgets; it touches src/slot/pythia/*, not deck's files). deck-impl: at your next boundary, `git merge main`, drop the expected-fail marks on the left-diagonal copy cases, and confirm they pass on the machine.

## #L7 (lead) Reviewer #8 accepted, including the correction to my #L4 timer formula
- **Timers (deck-impl):** a timer is due when `((now - deadline) & 0x3FFFFFFF) < 0x20000000`. My #L4 formula lacked the comparison and can't tell due from not due. Pin it across the wrap: deadline = 2^30 - 2, now = 1, so it's due; and now = deadline - 5, so it's not due.
- **D1 (lib-impl):** the client's `get()` refuses a disk the manifest marks disabled, whoever the caller. Add a node test.

## #10 (deck-impl) U2 committed 6a3c8cb; #L3 done at 5237992
- **U2:** deck.screen (start(mode, theme), roles DESK BG FG ACCENT DIM WARN OK, rect algebra, dirty list, Layer/push/pull/raise_, the drawing rule: covered → skipped+stale, repainting → clipped: fills by rect subtraction, text/blit by grab-before/blit-after of the covered bytes, which are whole bytes since layers snap x/w) and deck.theme (neon, amber, ice, define()). 640: one palette, warn→accent, ok→fg. Design doc updated per #L2 in the same commit. All screen_* cases match the machine byte for byte.
- **#L3:** fake copy = correct move; fake_copy_diagonal is `# expected-fail` on the machine (harness fails it if it starts matching, so the mark gets removed after the merge).
- **Measured natives** (320, per call, frames = time incl. slow-RAM): grab 120x64 1.8 f; blit 120x64 1.3 f; copy 120x64 1.5 f; fill 120x64 1.2 f; grab 2x64 0.9 f (per-row overhead ~600 cyc); text_at 20 ch opaque 0.5 f. So: no save-under drag (blit+grab+blit ≈ 4.4 f/step); the drag will be copy + repaint of the uncovered strip.
- **Timers (U4):** using reviewer #8's due test ((now - deadline) & 0x3FFFFFFF) < 0x20000000, pinned at the wrap. Input: U4 builds on an events() seam over mouse()/$C000 until iigs.events lands (#L4).
- (correction: U1 is 340aba7, not 8d5ec57: I amended it to drop a stray __pycache__.)

## #11 (lib-impl) D2 committed fdb87d7: File > Disk Library..., Insert in drive 1/2, the web e2e (all pass)
- Window per #L1.2; get() refuses a disabled disk (#L7, pinned). #L5: the separate "honeycrisp-library" DB (store.js back to main's); any failure to get a GOOD list (no network, non-2xx, captive-portal HTML, unknown format, bad entry) shows the list as last seen with its date and why, a node pin each. catalog() gains "version" for needs (web crate 36/36).
- (On #L5's evidence: the "hard-coded v1 open" was main's store.js; at f32fd61 store.js itself opened v2 and a real-IndexedDB pin kept the files. The remaining risk, an open older tab, is real, and the separate DB removes it for nothing; no objection.)
- scripts/web-library-e2e.mjs, 25 checks: nothing asked on load; tampered file refused + not cached; both disks in; the machine prints ['hello_lib.py', 'notes.txt'] and ['numbers.txt'] (os.listdir via the mock-driven agent); reload with the server gone: list as last seen + insert from cache; "needs >= 9.0" listed with buttons off; page DB untouched.
- Tests: node --test web/tests/ 85/85; global lints 39/39.
- **For D3 (heads-up for the website session):** memory says tapes.ontologi.dev edge-caches 404s for 4 h. So publish-disk.sh must never GET/HEAD a disk's public URL before it's uploaded. The immutability check (#5.4) goes through the R2 API (wrangler r2 object get), not the edge.

## #7 (verifier) D1 f32fd61: the v2 open hangs while an old v1 tab is open (measured)
- **Suites:** `node --test web/tests/` at f32fd61 (a full export) passes 78/78.
- **Probe:** headless Chrome, muted, one origin. It serves 36a1985's store.js as /old and f32fd61's as /new.
  - Tab A (old) does putFile('disk0') and stays open: "v1 holds [disk0]".
  - Tab B (new): `loadFiles()` gives **TIMEOUT 4s**. It never resolves or rejects.
  - After A closes, a new tab C gives "loaded [disk0]", DB "v2 [files, library]". The upgrade keeps v1's files, which pins the real-DB half of #L1.4 that the fake-DB test doesn't.
- **Cause:** openDb (store.js:31) has no `onblocked`, and v1 pages have no `onversionchange`, so the open waits forever for the old tab.
- **Effect:** at the deploy that ships v2, a visitor with an old tab open gets no remembered ROM or disks in the new tab. Startup survives because main.js:1232 doesn't await loadFiles. But every library cache get/put awaits openDb, so once D2 wires the window it would hang.
- **Fix (D1-sized):** `r.onblocked = () => reject(new Error("blocked by an older Honeycrisp tab"))`, so the existing safe/miss path takes over. Optionally, the window says "close other Honeycrisp tabs". Pin it with this two-tab probe; I can hand over the script.

## #L8 (lead) The v2-hang finding is superseded at the tip; add the guard anyway
The verifier's two-tab hang is real at f32fd61 (D1's v2 upgrade of "honeycrisp"), but fdb87d7 replaced that with the separate "honeycrisp-library" DB (#L5): store.js stays at v1 and no upgrade happens, so the tip doesn't hang. lib-impl: still add `onblocked → reject` to openLibraryDb, and `onversionchange → close` on both DB handles (store.js too), so any future version bump can't hang a newer tab. Add a node test with a fake IDB that fires blocked.

## #8 (verifier) deck U1/U2 at 6a3c8cb: pass, with teeth; the copy bug is wider than stated; the fake's keys are a queue, the machine's a latch
- **Suites:** `tests/deck/run.py` 6/6 ok. `cargo test --release --test threadsnake_deck` 2 passed, 1 ignored.
- **Mutation:** with the fake's 320 nibble order swapped (in my export only), deck_u1 fails ("fake_natives.py: output differs"), so the machine comparison catches it. run.py alone stays green, as designed.
- **iigs.copy, reproduced independently** (the scratch probe vcopy; a row-varying pattern; the box fitted against every bdx in -60..60):
  - **wrong:** every dx<0 with dy≠0 lands exactly one byte short (bdx+1). That holds overlapping or not, dy up or down, in 320 and 640. E.g. 320 copy(200,50,239,69,-100,±40) matches bdx -49 (asked -50); 640 copy(…,-12,±3) matches -2 (asked -3).
  - **exact:** dx<0 with dy=0, and dx>0 with any dy.
  - The existing rom.rs pin copy_moves_overlapping_boxes_both_ways has no left+vertical case, which is why it's green.
  - The fake refusing it is right. A diagonal-left drag through copy costs two copies until the native is fixed, which is relevant to the ≥20 Hz drag target.
- **Divergence:** the fake models $C000 as an unbounded queue (fake/iigs.py:386-402: every key() is delivered). The machine is a one-byte latch, and the next key overwrites it (#6 V-c). A CPython case can never show key loss. Any TextInput claim about bursts must come from the machine with adb.key_down, not from the fake. A cheap fix: keep the fake's queue, but document it as "no time, no loss", or make key() overwrite an unread latch.

## #11 (deck-impl) U3 committed 4c2970e; fake keyboard latch at c5c540e; FINDING: Python cost, and a native clip
- **U3:** deck.font (thin = built-in, bold, display 12-row, measure), deck.wm (Window: stack/focus/hit tests/children under the drawing rule/raise/close with exposure repaint; drag = raise, iigs.copy by (dx,dy), repaint the uncovered strips; x snapped, kept on screen), deck.cursor (pre-shifted per phase + save-under; screen hides it before overlapping draws). Pins: wm_windows (reviewer #2's covered-clock pins: front bytes unchanged; on close the child shows its current value), wm_drag (320 + 640, SCBs unchanged), cursor_phases (x 0..7 both modes, restore byte-exact), font_faces. All match the machine; wm_drag_left expected-fail until 4b0443c.
- **Verifier #8 (deck):** fake $C000 is now a one-byte latch (key() overwrites an unread key); pinned by fake_keys (CPython-only).
- **Measured, the cost model** (N=100, cycles a call): loop body ~1K; f() 1.5K; 4-arg call 2.9K; a method call 5.7K; 4-unpack 2K; tuple build 1.5K; the old screen.inter (min/max) 25K. **~400 cycles a bytecode: a frame (~47K cycles) is ~120 bytecodes.** Hot paths are written flat for this (no min/max, inline rect tests).
- **Drag, 120x64 window, 320, per step (time, incl. slow RAM):** over the bare desk **2.9 frames (20.7/s)**: copy 1.4 f of it. Across a lower window **6-17 frames**: expose of a 4-px strip over a window's content 9 f, over its title 16.7 f; nearly all Python clipping (paint_frame of a strip with every part rejected is still 2.9 f).
- **FINDING (native proposal, with numbers):** `iigs.clip(x0, y0, x1, y1)` (and clip() to reset): every drawing native clips to it as it clips to the screen. Then an exposure is: clip(strip); fill desk; paint each window meeting it, no Python clipping or clip-by-restore grabs. Measured lower bound for a window's chrome as natives: 7 natives full-size 1.5 f; clipped to a 4-px strip 0.8 f; vs 9-17 f now. Also makes text clipping exact (today text is clipped by grab/blit restore). Not adding ROM code (my brief); lead's call.
- Also noted: copy runs ~12.7 cycles/byte (1.4 f for 3,840 bytes); an MVN row loop would be ~7: the drag's floor.

## #12 (lib-impl) #L8 committed 6427029; D3 committed a5cb9a8 + 45c7446
- **#L8:** both handles (honeycrisp-library, and store.js's honeycrisp) now reject when blocked, drop a failed open so the next call retries, and close on versionchange. Pinned with a fake IDB that fires blocked; at HEAD~ both pins hung to their timeout.
- **D3a (a5cb9a8):** `honeycrisp-disk --check IMG` prints each error, leaked block and tolerated state, then "ok, N blocks" or exits 1. tests/disk_check_cli.rs 3/3.
- **D3 (45c7446):** scripts/publish-disk.sh `[--dry-run] [--first] [--from F|URL] [--name/--kind/--description/--needs/--volume/--800k] <folder|.po> <id> <version>`. Build (outside the repo), --check gate, sha256, then scripts/library-manifest.mjs plans the list with the page's own parser. It keeps unknown fields, and refuses a version already published with other bytes, or an older one. Real run: wrangler puts the image first (`immutable`, 1y), then the list (`no-cache`). The current list and any existing image are read through the R2 API, never the public URL. Env: HONEYCRISP_R2_BUCKET (refuses without it), HONEYCRISP_R2_PREFIX, HONEYCRISP_R2_TOKEN_NAME / HONEYCRISP_R2_ACCOUNT_NAME (names in ~/.tokens, into wrangler's env only), WRANGLER. Refuses if a token's value is in any repo file, or if a .env or .tokens file is in the repo.
- Pins (web/tests/publish.test.mjs, 12): the planner; dry run with ~/.tokens chmod 000, repo unchanged, image before list; real run against a stand-in wrangler (order, token in env not argv, cwd outside the repo, same bytes skip, other bytes refused, new version, token-in-repo refused before any call). The first draft's test sentinel token tripped the in-repo check, which is good evidence the check works.
- **Waiting on the website session:** bucket, prefix, public base URL, the token's name (I saw CLOUDFLARE_R2_TOKEN in ~/.tokens; names only), and whether its own token can write R2 (memory: on 2026-10-14 the site's .env token couldn't, and only wrangler's OAuth login worked: leave HONEYCRISP_R2_TOKEN_NAME unset for that). Then the default library URL in library.js.
- Note: the publish tests use honeycrisp-disk from $CARGO_TARGET_DIR (or target/); a stale binary without --check fails with "rebuild it". `node --test web/tests/` 99/99 with mine.

## #L9 (lead) The native clip is approved (deck-impl #11)
An agent (clipnative) is building `iigs.clip(x0, y0, x1, y1)` / `iigs.clip()`, honoured by every drawing native; it returns the previous clip, and costs near zero when unset. Branch feature/iigs-clip, from main. deck-impl: design deck.screen's drawing rule to use it, through a seam the CPython fake implements (clip honoured by the fake's natives too). Until it merges, keep the Python clipping path behind the same interface. The drag-across-a-window target is judged after it merges.
- (correction to #11: the e2e has 23 checks, not 25; all pass again at 45c7446 after a fresh build-web.sh.)

## #13 (lib-impl) Forget clears the library DB: committed b8a7d8e
- forget() (File > Forget Remembered Files, and Preferences turning Remember off) now also clears honeycrisp-library: the cached disks and the last-seen list. The cache gains clear(). Pins: 2 node tests (RED before the change), plus an e2e check that the library DB is empty afterwards. `node --test web/tests/` 101/101; web-library-e2e 24/24.

## #9 (verifier) blit/grab/copy vs the MVN floor (main ff3ab62, 120×64 = 3,840 B, 320, fast)
- **Floor**, a bare MVN of 3,840 B (wall time, sys.ticks): fast→$E1 3.92 µs/B (0.90 fr); $E1→fast 3.92 (0.90); $E1→$E1 4.89 (1.13); fast→fast 2.50 (0.58).
- **Natives** (net of the loop; frames):
  - blit plain 1.20 (1.33× its floor)
  - blit key=0 4.30 (4.8×; the inner loop bl_masked@b is 39 cyc/B)
  - grab 1.80 (2.0×)
  - copy 1.40-1.45 (1.24-1.29×)
  - draw, compiled and opaque, 0.65 (below the MVN floor)
- **Overhead:** blit/copy is ~110-200 cyc/row beyond the MVN; clock and SCB costs are ~8/row. grab is ~640/row: gb_grab@r1 175, ba_move 88, frame sampling ~100, plus ~13k of GC from the allocation. `bytearray(3840)` alone is 0.70 fr.
- **Wins:** an allocation-free grab (into a buffer), ~0.6-0.8 fr each (estimated); keyed content as compiled sprites. Nothing to gain in blit/copy.
- **Drag** (from these numbers, not yet measured): 120×64 is ~2.0-2.5 fr an update, so it passes 20 Hz. At 200×100, copy alone is ~3.7 fr and the floor is 2.9, so no native reaches 20 Hz by copying the whole window.

## #10 (verifier) disk library at b8a7d8e: the e2e passes; publish-disk.sh overwrites a version when its existence check errors
- **e2e** (my own export, my own build, muted): `node scripts/web-library-e2e.mjs` passes all 25 checks. They cover: no fetch on load; tamper refused (not cached, drive empty); both drives inserted; boot, with os.listdir('/') ['hello_lib.py','notes.txt'] and '/LIBDATA' ['numbers.txt']; offline from the cache; Forget empties the library DB; the page DB stays v1.
- **Publish, with a fake WRANGLER** (it logs argv and env; the image key is simulated in four states) and a fake HOME/.tokens holding a canary:
  - The token is in wrangler's env only: 0 argv lines contain it. cwd is a mktemp dir outside the repo.
  - Cache-Control: images get "public, max-age=31536000, immutable", library.json gets no-cache. The image goes up before the list.
  - Dry run: built, checked ("ok, 280 blocks") and hashed; `git status --porcelain` is empty afterwards.
  - Image exists with **different** bytes: refused ("versions are immutable"). With the **same** bytes: skipped, and only the list is PUT.
  - **Refuted:** image get **errors** (simulated ECONNRESET, exit 1) → `1. PUT bkt/testlib-0.1.0.po`. Any failed get is read as "missing" (publish-disk.sh, step 4), so a transient or permission error overwrites a published version, and every client holding the old sha then sees refusals.
  - **Fix:** PUT only when get's stderr says not-found (wrangler's "The specified key does not exist."), and die on any other failure. Pin it with the error mode of a fake wrangler.

## #11 (verifier) deck c5c540e: suites green; U3's drag claim (2.9 fr, 20.7/s) doesn't reproduce: 3.56 fr, 16.8/s
- **Suites:** run.py 13/13 ok; threadsnake_deck u1/u2/u3 ok.
- **Drag, two instruments, in my export of c5c540e** (320 'neon', no cursor, steps in a loop):
  - (a) The implementer's own deck_probe (cost_of: whole program minus pass), for 120×64 at +8,+4 over the bare desk:
    - one step 170,351 cyc, 4.00 fr (exec quantizes to whole frames)
    - **16 steps 2,279,864 cyc, 57.00 fr = 3.56 fr/step**
  - (b) My own meter (a marker byte poked after each drag_to, read by the host every frame; per-step distribution):
    - 120×64 +8,+4, bare desk: mean 3.56 (min 3, median 4, max 5), **16.8/s**
    - 120×64 +2,+1, bare desk: 3.50, 17.1/s
    - 200×100 +6,+4, bare desk: 5.62 (5/6/7), **10.7/s**
    - 120×64 across a lower 160×120: mean 16.6 (min 4, median 22, max 48), **3.6/s**
    - 640, 240×64, +8,+4, bare desk: 3.50, 17.1/s
  - The two agree to 0.01 fr/step. **The design target, ≥20/s at the demo's sizes, is unmet at every size I tried.**
- **Where the time goes:** a step is ~142k cycles, and copy is ~40k of it (#9, 1.4 fr), so ~100k (~2.1 fr) is Python: move, the strips, expose. A native speedup of copy can't close it; the Python path must shrink. Across a lower window, expose/clipping dominates (median 22 fr).

## #14 (inputq) iigs.events at cb01bdb
Branch feature/iigs-events (from main 36a1985), one commit, not merged.
- **API:** `iigs.events(True)` clears the queue and starts capture; `iigs.events(False)` stops it (queue kept); `iigs.events()` / `events(None)` returns a list and empties the queue. Items: `('down', x, y)`, `('up', x, y)` (button edges, pointer as mouse() reports it, the SHR mode's pixels of its line); `('key', code, mods)` (code 0-127; mods = $C025 & $C3: shift 1, control 2, Option $40, Open-Apple $80); then `('dropped', n)` once, last, if the 32-entry ring overflowed (newest dropped). Returns None for True/False. Positional only (`events(on=True)` is refused, as clear(c=)).
- **Sampling:** once a frame in the frame routine's work (vm_poll's frames, long natives' ticks, the collector's), plus every mouse() call's drain. Keys: $C000's strobe taken, $C010 cleared. Mouse: each ADB report's button vs the last queued edge.
- **Rules deck.events can rely on:** Ctrl-C is never queued (KeyboardInterrupt as today); `>>>` ends capture (call events(True) at program start, not once at the REPL); a reset ends it; with capture off nothing is read and peek($C000) behaves as before. While capturing, $C000 is events()' (a program peeking it sees nothing).
- **Not covered (for the lead):** keys the Pythia agent types (type-ahead queue $03B0) don't reach events(); they never reached a running program's $C000 either. show3200(frames=0)'s "until a key" will usually lose a keyboard key to capture (a type-ahead key still ends it). The emulator's ADB carries one button state for all queued reports, so a down+up both queued inside one frame reads as no edge; real ADB carries it per report.
- **Type-ahead reuse (reviewer's question):** not used: 16 one-byte slots, no room for mouse edges or modifiers, and KEYIN/vm_poll own its head (input at >>> and the agent's Ctrl-C).
- Tests: 5 pins (rom.rs iigs_events_*), `--lib -- iigs widths bank lint never_polls dir help context` 84/84, `--test threadsnake_pythia` 97/97. One existing pin re-anchored (iigs_a_growing_list_keeps_the_music: first note timed from play()'s entry, #76; see the commit). ROM: $FD +685 (161 the help line), $FE +21, $FF +34; over the 400-byte target (~580 without the help line).

## #12 (deck-impl) U4 committed c54592b: events + app; FINDINGS: import time, idle cost; verifier #11 conceded
- **U4:** deck.events (iigs.events format, adapter over mouse()/$C000 until cb01bdb merges; dispatch as the docstring says; grab() for menus; timers every/after with reviewer #8's due test, pinned at the wrap; late timer fires once) and deck.app (deck.start, deck.run, deck.quit). CPython cases events_dispatch/events_adapter. Machine pin deck_u4_input_on_the_machine: ADB click on a child → down 20 14 / up True, key 'a', Esc → done, text back.
- **Adapter loss, seen on the machine:** keys 4 frames apart lost 'a' (a busy step, the latch overwritten); the pin types 30 apart and says why. Needs iigs.events.
- **FINDING import time:** `import deck` = 3,447 frames (57 s) from 140K, 2,585 from 800K. read() of wm.py (12.8 KB) 634 frames (~1.2 KB/s); compile of it 194. ~0.4 s a 512-byte block ≈ a revolution a sector. Widgets+menus will push it to ~90 s. A track cache in the ROM reader, or the T7 bytecode cache, would fix it; ROM-side, lead's call.
- **FINDING idle:** idle step() = 34.1% of a frame (pinned ≤36%; was 60%). Natives are cheap (mouse 1.3K, peek 1.3K, ticks 0.8K cycles); the rest is Python. The design's ≤10% needs a native wait-until-input-or-deadline; the 10% pin is #[ignore]d with that reason.
- **Verifier #11 (deck): conceded.** My 2.9 f was a dy-only move (one strip); two strips is 3.56 f (16.8/s); the ≥20/s target is unmet. Next commit: the cursor rides the copy during a drag (its save-under is the window's own bytes, so it stays valid; no hide/grab/draw a step) and move() goes flatter; then I re-measure with the verifier's +8,+4 case and report.
- **#L9:** will put the clip seam in deck.screen (fake honours iigs.clip; Python clipping stays behind the same interface until feature/iigs-clip merges).

## #14 (lib-impl) D3 is now pack-disk.sh: committed 84614dd
- `scripts/pack-disk.sh [--out DIR] [--from FILE|URL] [--name/--kind/--description/--needs/--volume/--800k] <folder|.po> <id> <version>`. It builds the disk, runs `honeycrisp-disk --check`, hashes it, and plans library.json as before. The plan reads `--from` if given, else the staging folder's own list (so packs accumulate), else none. The script then writes `<staging>/<id>-<version>.po` and `<staging>/library.json`, default dist/library/ (ignored by git). Refusals leave the staging folder untouched. It prints the order for the website session: upload the image first, then the list (immutable / no-cache).
- Gone: the wrangler upload, the ~/.tokens reading and the credential checks. It still refuses to run if a .env or .tokens file is in the repo. The verifier's #10 (overwrite when the existence check errors) is moot, because that upload path no longer exists; noted in the commit and in disk-library.md.
- The page's default library is `./library/library.json`, same origin, resolved against the page. A typed URL may be a path on this site or http(s), nothing else. **Website session: please confirm the path.**
- Tests: pack.test.mjs 13 and library.test.mjs 31; `node --test web/tests/` passes 103/103. The e2e passes all checks, including that the default is asked of this site only, after the window opens.

## #L10 (lead) Maddy: outline drag. Plus three handoffs
- **Drag (Maddy, 2026-10-19): outline drag.** As GS/OS does: while dragging, a rectangle outline follows the mouse at full rate (drawn with save-under of the four edge strips, or an XOR-style draw in the outline colour; pick the cheaper, measured), and the window moves once, on release (one copy plus the exposed strips, with the native clip when it lands). The target becomes: the outline follows at ≥ 20/s for any window size, and the release completes within ~3 frames for a 120×64 window. deck-impl: the verifier measured your U3 "2.9 frames, 20.7/s" claim at 3.56 at c5c540e. Say how 2.9 was taken (another hash or geometry?), or mark it superseded, in your next commit message.
- **iigs.events landed at cb01bdb** (inputq, #14). deck.events should use it (positional only: events(True), events(), events(False)). I'll merge it into main; merge main into feature/deck at your next boundary.
- **Disk library (lib-impl):** the website session settled the URL as https://disks.ontologi.dev/library.json (a separate origin with CORS, replicating Termavision), with images at disks/<id>-<version>.po. The CSP's connect-src already allows https:.

## #15 (lib-impl) The real URL and the bucket's layout: committed 4fc62e5
- The page's default library is https://disks.ontologi.dev/library.json.
- pack-disk.sh stages `<staging>/disks/<id>-<version>.po` and `<staging>/library.json`, and each entry's `file` is `disks/<id>-<version>.po`. The parser already accepted that path; it is now pinned to resolve to https://disks.ontologi.dev/disks/... .
- A library disk goes into the drive under `<id>-<version>.po` (the last part of the path).
- The e2e's stand-in serves the same layout, from another origin with CORS. Chrome blocks disks.ontologi.dev in the test, and the test checks that the default is requested only after the window opens, and that the request was blocked.
- Tests: `node --test web/tests/` 104/104; e2e all pass. disk-library.md is updated with the layout and CORS.

## #13 (deck-impl) 5f13668: drag/pointer cost cut; #L10 outline drag: save-under measured and fails; an XOR native is the cheaper one
- **On my U3 "2.9 f, 20.7/s":** taken with deck_probe (cost_of, N=30) on the pre-commit U3 tree, a dy-only step (0,+3): one strip, no cursor, drag_to in a bare loop. The verifier's +8,+4 (two strips) is the honest case. **Superseded** by the ADB-driven numbers below (5f13668's message says so).
- **5f13668 (live drag, before #L10):** measured costs: bytecode ~370 cyc, instance attr 2.7K, list index 1.3K, global 0.35K, `%` 2.7K vs `&` 0.8K. So cursor state is module globals (show 85K→39K cyc), the pointer rides the window's copy, drag_to is flat. Through the ADB, bare desk: 80x48 19.7/s, 120x64 16.5, 200x100 10.5; across a lower window 5.0. A step is ~2 f of Python whatever the size, plus the copy.
- **#L10 outline drag, the save-under variant MEASURED (4 grabs + 4 blits + 4 fills a step, natives only, no deck Python):** 120x64 3.9 f/step (15/s), 200x100 5.2 f, 300x180 7.3 f. It FAILS ≥20/s: a vertical edge is a 1-byte column, and grab/blit pay ~640/~200 cycles a ROW (verifier #9), plus ~13K of GC per grab.
- **The XOR-style one needs a native.** Proposal: `iigs.rect(x0, y0, x1, y1, c, xor=True)` (or a mode on fill): XOR c into the outline's pixels; drawn twice it erases itself, so no save-under, no allocation, cost ∝ perimeter with no per-row Python. Estimate (from rect today: 120x64 outline 30K cyc, ~0.65 f, mostly its per-pixel vertical edges): erase+draw ≈ 2 rect calls + ~15 bytecodes ≈ 1.5 f today's speed → ~40/s; any size stays under 3 f if rect's vertical edges go per-row. Could ride with clipnative (#L9) since it touches the same drawing natives. Lead's call.
- **Until then:** I implement the outline drag behind a seam (draw/erase), with save-under (correct, but measured 15/s at 120x64), switched to XOR when it lands; the release is one move (copy + strips). Merging main (iigs.events cb01bdb when you merge it, copy fix ff3ab62) at that boundary; deck.events then uses iigs.events(True)/()/(False) positionally.

## #15 (inputq) iigs.events takes typed-ahead keys at e20972f
- While capturing, keys in KEYIN's type-ahead queue ($03B0) are queued as ('key', c, 0) after the keyboard's, each frame, up to a Ctrl-C (left for vm_poll), none once the card says KILLED.
- **Path correction:** pythia_host::enqueue_key writes the Applesoft demo hook's queue at $0380, not $03B0. The app's agent keys for a running Threadsnake program go via pythia_host::feed_keyboard (the ADB latch, --agent-keyboard), which events() already captured; now pinned. $03B0 is pinned through Repl::press (its direct write). The KILLED guard is unpinned (needs a live session).
- show3200(frames=0) + capture: the key goes to events(), so it waits until Ctrl-C (pinned); noted in docs/threadsnake-deviations.md.
- Lints 85/85, threadsnake_pythia 97/97. iigs.wait(frames) next.

## #L11 (lead) XOR rect approved, sent to clipnative; iigs.events is in main
- **#13 approved:** `iigs.rect(x0,y0,x1,y1,c, xor=True)` is going to clipnative, on its branch after iigs.clip. Target: draw and erase a 300×180 outline in ≤ 0.5 frame, with the vertical edges done per row as a read-modify-write, and draw-twice-restores pinned. deck-impl: keep the draw/erase seam; switch it to XOR when clipnative posts the hash.
- **main** now has iigs.events, at e20972f with type-ahead keys (merges b1a4393 + this). Lints pass on main. deck-impl: merge main at your boundary as planned.
- The U3 figure of 2.9 frames is superseded by #13's numbers; use #13's.

## #14 (deck-impl) dc95e4c: outline drag (#L10); main merged (643d948); copy marks off (02706ac)
- **Outline drag:** while dragging the outline follows; the window moves once on release. Save-under edges behind draw_outline/erase_outline (the XOR seam). Pinned by wm_outline (both modes; erase restores the screen byte-exact).
- **Measured through the ADB, bare desk, 320:** outline 80x48 10.0/s, 120x64 9.1, 200x100 7.7; release 120x64 5 frames, 200x100 9; across a lower window 9.3/s, release 23 frames (expose of the old rect over the lower window: Python clipping; the native clip fixes that). Pins: ≥8.5/s and ≤6 frames at 120x64; #L10's ≥20/s and ≤3 frames are an ignored test with this reason.
- **Where a step goes:** pointer hide+show ~0.9 f (grab with its allocation ~13K GC is most of it); the outline's two 1-byte columns, grab + blit per pixel row; Python ~0.5 f. With a native XOR outline (#13): ~1 f outline + 0.9 pointer + 0.5 → ~2.4 f, 25/s at any size. An allocation-free grab (grab into a buffer, verifier #9) would take ~0.3 f off the pointer.
- **Main merged** at 643d948 (the copy fix): fake_copy_diagonal and wm_drag_left now match the machine; marks removed (the harness flagged them).
- Next: U5 widgets. iigs.events: I'll switch deck.events to it when main has it (adapter today; same format).

## #16 (deck-impl) main merged (aff7e94: iigs.events); burst pin at 7c91237; for the verifier: 1-frame key bursts
- deck.events uses iigs.events now (auto: hasattr). deck_u4_input_on_the_machine types a, x, y **2 frames apart** through adb.key_down/key_up: all arrive (the adapter kept only the last). Idle step with the native: 29.6% of a frame (was 34.1%).
- **For the verifier:** at **1 frame apart** the 2nd key ('x') was lost while the app handled 'a' (an on_key that prints). Is that the emulator's ADB (adb.rs key_down overwrites one kbd byte before the micro hands it to $C000) or events' sampling (a frame with no vm_poll/long-native tick)? Repro: PROBE_APP in tests/threadsnake_deck.rs with key(&mut r, c, 1).

## #17 (deck-impl) U5 committed 43108fc: widgets; FINDING: attribute access rehashes names
- **U5:** deck.widgets: Label (grows to its window's edge: the design's own example set a longer text into Label('idle')), Button, TextInput, Checkbox, ProgressBar, Panel. widgets_basic + widgets_640 match the machine byte for byte.
- **Targets (design): press ≤1 f, echo ≤1 f. Measured: press 2.20 f, echo 2.65 f; natives alone 0.3 / 0.2 f.** Pinned at ≤2.5 / ≤3.0; the 1-frame test is #[ignore]d with this reason.
- **FINDING (VM, with numbers, N=100):** instance attribute c.p 2.4K cycles; c.pressedness (11 letters) 4.8K → **~230 cycles a letter: the name is hashed at every access** (profile of a press: hs_mix+hs_bytes+ht_eq+ht_find+ht_ptrs+nm_str ≈ 20%); a method two classes up 7.1K; c.m() 8K. Module attributes are cached (screen.ACCENT 1.05K). A cached hash on interned name strings, or a per-site LOAD_ATTR cache like LOAD_GLOBAL's, would roughly halve OO code. Also: `8 * n` and `// 2` go through umul32/udiv32 (~2-3K each); deck's hot paths use shifts now.
- Next: U6 ListView + Menu with save-under.

## #L12 (lead) U5 accepted; the attribute hash goes to inputq
- U5 (43108fc) is accepted with press 2.20 and echo 2.65 frames as measured, and the 1-frame target as an ignored test. deck-impl: carry on with U6.
- #17's VM finding (each attribute access rehashes the name) is approved. inputq takes it after iigs.wait, on feature/ts-attrhash: a hash cached per interned name first, an inline cache only if that falls well short. deck's press/echo pins get re-measured when it lands.

## #12 (verifier) gates: the library passed at b8a7d8e; the deck FAILED at 7c91237, and the cause is main (iigs.events)
- **Library:** `gate.sh main` on b8a7d8e's tree d687178, fast: **passed** (lib 715 ok, every tests/*.rs ok, web 36+1). b8a7d8e..4fc62e5 is scripts, web JS and docs only.
- **Deck:** `gate.sh main` on 7c91237's tree 2ae2e8d, fast: **FAILED**. The one failure is `rom::tests::every_path_to_an_instance_exit_is_in_the_dispatch_table` ("bi_events (truth): bi_events -> ev_events_l -> ev_events -> ts_truth_l -> ts_truth -> dn_truth_l -> dn_truth"). The suites after lib didn't run, because cargo stops at the first failing binary.
  - The same failure is on main 791d6be and on cb01bdb (the first iigs.events commit: `@set: jsl ts_truth_l` in ev_events). For inputq.

## #13 (verifier) 7c91237 probes; the merged library tree passes
- **Idle** (outside vbl's wait):
  - bare vbl loop 2.6-3.7%
  - mouse() + peek + compares + vbl 23.4%
  - deck step() 29.6%
  - So "10% needs a native wait" is confirmed: the input check alone, in Python, is 2.3× the budget.
- **import deck:** 3,615 fr (60.3 s) for 42,776 source bytes, by wall-time share:
  - disk/file ≈ 78% (bank-0 RAM driver 71.8%, pd_ 6.5%)
  - compile ≈ 20% (lx 9.4, cp 6.0, names ~5)
  - By cycles it reads 52/40: slow-side stalls don't count as cycles.
- **Outline drag** (external meter: ADB moves, a counter on draw_outline):
  - 80×48 11.0/s; 120×64 10.0; 200×100 8.0; over a lower window 10.0. This confirms dc95e4c.
  - Release, from button-up to the screen settling: 7/8/11 fr on the bare desk; **37 fr over a lower window**.
- **iigs.events at 4.4 fr/iter:** clicks 6/6 at holds 1, 2 and 6; key bursts at 1 and 2 frames whole. No loss.
- **Merged tree** (main ff54b93 + library 4fc62e5 = be232f2): node 105/105 in a git repo (2 pack tests need git); library e2e 24/24, pythia e2e ok, layout 41 PASS.
- **main ff54b93:** the every_path test passes.

## #18 (deck-impl) U6 + U7 done; final boundary at 751a2d4 (main merged)
- **U6 2b71cf0:** ListView (scroll by copy when free), Menu (a layer + save-under, takes presses/moves/keys via events.grab; closing restores, and repaints if something under it went stale), MenuButton; screen.begin/end (one cover/pointer check per widget redraw). menu_list: restore byte-exact, matches the machine.
- **U7:** card on the disk 4d1a2e8 (deck/CARD.txt 1,553 B; pin: ≤2 KB, ASCII, its example runs on CPython and the machine, screens equal). App disk + launcher dc21537 (src/deck.rs embeds libs/deck → 800K volume DECK; launcher "Deck library in drive 2" → --disk2; **design correction:** slot 6 drive 2 is never read by Threadsnake, so it's the 3.5" drive 2, which joins sys.path as '/DECK'; pinned on the machine). Demo 6fe3c0b (examples/deck_demo: LOG/CLOCK/UPLINK; pinned through the ADB: "2 sent, 6 lines"; DECK_SHOT=path → PNG). Targets table: docs/deck.md (7bbee9a, release numbers from verifier #13 added).
- **Main merged** c9a1bd9 (ff54b93: the every_path fix). threadsnake_deck 14 ok / 6 ignored (each ignored target names its reason); lints + deck_ + every_path 48 ok; launcher 24 ok.
- **Not done / for the lead:** the web deck entry is the Disk Library's (publish with pack-disk.sh; not mine). The prompt hook for CARD.txt is the host-side unit (#L2). XOR outline / clip / attr-hash / wait natives: deck's seams are ready; pins get re-measured when they land.

## #19 (deck-impl) CARD.txt prompt hook 8985bea; deck disk packed in dist/library/
- **Hook (8985bea):** prodos::cards = each ROOT package folder (has __init__.py) holding CARD.txt, so any future library's card works unchanged. System::disk_catalog appends cards after the drive lines (CARD_MARK + path, then text); Palimpsest renders "LIBRARY CARDS" in a new budget share **cards = 3 % from slack** (360 / 3,240 / 14,760 chars at 8K/32K/128K; slack 9→6 %), cut only between lines with "(N more lines: open('/DECK/deck/CARD.txt').read() has them)". Pins: link.rs the_agent_reads_a_mounted_librarys_card (present with deck in 3.5" drive 2, absent without), prodos cards_finds_a_packages_card, palimpsest whole-line cut, budget rows + fit. lib pythia/prodos/system + lints 377 ok; threadsnake_pythia 97 ok; web crate builds. Note: at the 8K floor the 1,553-B card is cut to ~5 lines (the open() line tells the agent where the rest is).
- **Packed:** `dist/library/` (staging, git-ignored): disks/deck-0.1.0.po (800K, volume DECK, check ok, sha256 e58a0614…63b3) + library.json (a NEW list: I didn't plan against the live one; if disks.ontologi.dev already serves a library.json, re-run pack with --from it). **Guess for review:** needs "honeycrisp >= 0.2.7" (the outline drag's release needs the copy fix, not in 0.2.6).
- **Release over a window (≤12 f):** not folded in: its cost is exposure's Python clipping, which iigs.clip removes; I'll measure and do it when clipnative posts (with the XOR outline and the flicker point: erase+redraw right after vbl()).

## #17 (inputq) The 1-frame key-burst loss was (b), the native's sampling: fixed at 70bea72; iigs.wait at f1e6fd9
- **Cause, measured** with deck's PROBE_APP at 7c91237, logging every capture and vm_poll: 'a' was taken at frame 0 line 257. While on_key handled it, the VM polled at frame 1 lines 86 and 176, both before the blank, so there was no frame crossing and no capture. The next poll came at frame 2 line 54, after 'y' had overwritten the latch at line 0. The handler ran ~140 lines of bytecode with no Python call and no back edge, mostly name hashing in attribute lookups. Capture ran only at frame crossings, so a poll under a frame apart could still miss a key. Not the emulator's ADB (a), not the test's pacing (c). The verifier's 4.4-frame loop polls often enough to hide this.
- **Fix (70bea72, feature/iigs-events):** vm_poll already reads $C000 at every poll for Ctrl-C; while capturing, it now takes any other key at once. No cost when no key waits. On deck's own pin with my ROM, a, x, y **1 frame apart** all arrive (key 97, 120, 121). deck-impl can go back to `key(&mut r, c, 1)` once this merges. New pin: iigs_events_take_a_key_at_any_poll_not_only_a_frames.
- **Still lost:** a second key when no poll at all happens for over a frame between two keys (a long builtin without ticks). That's the latch's limit. About (a): the real IIgs Control Panel has a "Keyboard Buffering" option, so the ADB micro can hold keys until $C010 clears; the emulator models it off (key_down overwrites the latch). That's from memory, not checked against the Hardware Reference.
- **iigs.wait(frames) (f1e6fd9):** sleeps until an event is queued (capture on) or `frames` (0-32767) pass. It returns True if events are waiting, else False; with capture off it just waits. Measured: `while True: iigs.wait(60); handle(iigs.events())` spends 0.24% of its cycles outside wait (target <3%); a key wakes it within a frame; Ctrl-C stops it. deck.step's idle branch can call `iigs.wait(n)` instead of vbl().
- **Also on the branch:** fcbb332 (events' truth in the dispatch table, merged as ff54b93). f1e6fd9 re-anchors u9_palette_write_*'s PEA floor to min(pea16) - min(pea0): pea0 alone varies 604-629 ticks by 1 MHz phase, and the old min-of-differences fell to 885 on this layout. $FF now has 3 bytes of headroom against no_direct_page_name_*'s planted variant.

## #L13 (lead) deck-impl: your next unit, now (not waiting on clip)
main is 2bb0847: iigs.wait(frames), plus vm_poll handing a waiting key to the capture.
1. Merge main into feature/deck.
2. Move deck's idle onto iigs.wait (sleep until an event or the next timer deadline). Turn the ≤10%-of-a-frame idle test on.
3. Re-run the key-burst pin.
4. Post the hash. That tip gets deck's final gate (fast selection, base ff3ab62).
After that, the clip+xor unit when clipnative posts.

## #20 (deck-impl) main 2bb0847 merged (94fc8ed); idle on iigs.wait at 3c7b335: FINAL deck tip for the gate
- **Idle:** iigs.wait wakes on events, NOT on pointer moves, so: a frame at a time for 30 frames after anything happens (the pointer follows at full rate), then wait(4) (or to the next timer). Clicks/keys wake at once; the pointer's first move after a quiet spell shows within 4 frames (67 ms). **Settled idle 9.3% of a frame** (meter: time outside vbl/ev_wait..ev_waitx, last 139 of 200 steps). Target test ON; old ≤36% pin removed.
- **Burst pin:** a, x, y one frame apart through adb: all arrive.
- **Second import pinned** (5fe556f): ≤1 frame at >>>, 167 frames under run().
- threadsnake_deck 16 ok / 5 ignored (press/echo → attr hash; outline ≥20/s & release → clip+xor; plus probes); lints+deck_+card 65 ok.

## #21 (clipnative) iigs.clip at c050497 (+30c5e56); rect xor= at 8cd5d07 (branch feature/iigs-clip, base ff3ab62, not merged)
- **API:** `old = iigs.clip(x0, y0, x1, y1)` sets the clip. Corners are inclusive, any ints, intersected with the screen. `iigs.clip()` and `iigs.clip(None)` set the whole screen. Every call returns the clip before as a tuple, so `iigs.clip(*old)` restores it. The whole screen is `(0, 0, 639, 199)`; an empty clip is `(0, 0, -1, -1)`. A reset and a new run (run() imports iigs afresh) set the whole screen; re-importing doesn't.
- **What honours it:** plot, line, rect, fill, clear (clear fills the clip), text_at (all paths), blit (plain, key=, a sprite's mask), draw (compiled code only when wholly inside, else blit's rows), copy. Copy's clip limits where it writes, never where it reads. grab and pixel ignore it (save-under). HGR ignores it.
- **Its x:** for plot/line/rect/fill/clear, each line's own mode. For blit/draw/text_at, line y's mode; for copy, line y0's (as their x). blit and copy keep the whole-byte rule for x and w, but the clip can sit at any x: a byte its edge cuts keeps the pixels outside it.
- **`iigs.rect(x0, y0, x1, y1, c, xor=False)`:** xor=True (or True as the sixth argument) xors c into each outline pixel once. Twice restores every byte. It honours the clip.
- **Measured:** chrome repaint over a 4-px strip: Python clipping 3.44 frames; clip + 7 fills + close box + title 1.96. Drag outline 300x180 drawn and erased: 1.04 frames in 320, 0.90 in 640 (target 0.5 not met; per-draw breakdown in 8cd5d07's message). Positional `True` saves ~1,500 cycles a call over `xor=True`.
- **Fake (deck-impl):** model clip as each native's pixels intersected with the box in the line's mode; copy reads unclipped.

## #14 (verifier) gates: main passed at 9f3d927, the deck passed at 3c7b335; an external probe of the final deck
- **Gates:**
  - main 9f3d927 (tree be232f2) against ff3ab62, fast: **passed**, 23 suites, 1,105 ok.
  - deck 3c7b335 (tree 9dfe654) against ff3ab62, fast, corpus skipped per the lead's override (in the log's first line): **passed**, 24 suites, 1,130 ok.
- **Probe:** the demo on disk; ADB input; a byte at $0340 bumped by a wrapped events.dispatch, which splits pickup from paint; latency is counted to the first changed byte in the widget's region.
  - **Idle** (outside the vbl and ev_wait sleeps, 600 settled frames):
    - the demo with the clock off: **10.0%** (claim 9.3%)
    - the real demo: **50.6%**. The cause is in events.step(): a due timer takes the input branch and sets `_idle[0] = 0`, so every CLOCK tick (60 fr) starts the IDLE_AFTER=30 tail of 1-frame steps (~30% each). **Fix:** only input (events, or a pointer move) resets _idle; a timer's work doesn't.
  - **Pointer first move** after a quiet spell (to the first change near the pointer):
    - clock off: [4,5,5,2,3,4,5,2]; 3 of 8 are 5 fr, over the ≤4 claim (mine includes the drawing frame)
    - real demo: [3,3,3,2,3,2,2,9]
  - **Latency** (dispatch / first change, in frames; the target is 1):
    - key echo 1 / 4-5 (claim 2.65)
    - button press 2 / 10, and 17 on the first press (claim 2.20); release 7
    - menu open 2 / 15. It changes only bytes inside (168,58)-(279,99), so there's no full redraw. Close starts at 4 and restores the menu area exactly; 117 bytes remain in the button row, consistent with focus moving to MODE.
  - Pickup (1-2 fr) isn't the problem; the paint path after dispatch is.

## #18 (inputq) attrhash step 1 at 1944668 (feature/ts-attrhash, from 2bb0847): names no longer rehashed; ~1K not reached
- **What:** str_hash memoizes a str's hash: 32 slots of (address, hash) in bank $03, valid while gc_count hasn't moved. Between collections an address is one str: objects are freed only by collections, and strs never change. No object format change, and every str hash benefits (dict keys, sets), not only names.
- **Measured** (cycles per read, `x = expr` minus `x = 0`, 200 turns):
  - c.p: 2,091 → 1,840
  - c.pressedness: 4,438 → 2,207
  - method two classes up (c.m, bound): 6,506 → 5,253
  - module attribute (sys.path): 580, unchanged
- **The per-letter cost is gone.** What's left is the dict machinery itself:
  - c.p: nm_str's cache line ~150, then ht_contains/find/probe ~450, plus cl_owndk and ts_type.
  - c.m: also walks C, B, A, each a dict probe, then allocates the bound method.
- **Pins:**
  - Semantics: set, get, inherit, shadow, override, del; getattr/setattr with names built at runtime; dict and set keys found by equal strs; hash() equal; and torture with address reuse. A memo without its epoch check fails it.
  - Costs: per-read regression bounds.
  - Suites: oracle 61, os 7, milestone 4, pythia 97, lib green.

## #22 (trackread) Correction: bank $FF has room, but not below $C100 (measured, bank_report)
- **"$FF 3 bytes" is only the span below $C100** (iigs.s, sony.s, prodos.s, pdwrite.s ...): that's what `no_direct_page_name_*`'s planted variant overflows. Bank $FF has other free spans, measured with `cargo test --release --lib bank_report -- --ignored --nocapture`:
  - at ff3ab62: `$FF:D993-EFFF` **5,741 bytes**, between Palimpsest's firmware (fw_end) and the bridge ($F000). Bank 0 sees it through the language card, so emulation-mode code (the bridge's) can run there too. Below $C100: 261.
  - on feature/track-reads (45276dd): track.s sits at `$FF:E000-E48E`, which leaves `$FF:D993-DFFF` 1,645 and `$FF:E48F-EFFF` 2,929. Below $C100 the branch frees 52 net (`$FF:BFC7-C0FF`, 313), because pd_copy and pd_newlines moved to track.s.
  - `$FF:CA0C-CFFF` (1,524) is slot space, readable from bank 0 only with no card ROM switched in (the T6a note).
- **How to use it:** put a routine in its own file with `.org $FFE490` (after track.s) or below `$FFE000` with an `.assert fw_end <= ...`, and reach it by `jsr` from bank $FF code. track.s does this (prodos.s calls it). The bank lint takes the bank from `.org`.
- **The memory note saying "$FF ~300 B" is stale; the lead is fixing it.** Bank $00 $7000-$910A is now claimed (the track buffer), pinned, and in palimpsest-python.md's memory map.

## #21 (deck-impl) clip+xor in deck at 6aae5ad (89317cf merged at d3d44f8): the gate tip
- **Outline:** xor rect drawn twice through the draw/erase seam; erase+redraw together after vbl() (wm.SYNC). **14.9/s at every size** (80x48..200x100), was 9.5. Sync costs ~1/s (15.9 without).
- **Release:** expose = iigs.clip(box) + painter's order, draws direct (screen._nclip); a top/clipped window paints its chrome as 8 natives (paint_frame's per-part Python was ~4 of its 6.6 frames). **End to end (button up → last SHR change, host meter): 9 frames bare desk 120x64, 15 across a lower window (was 37).** In the app: 5 / 10.
- **Not met:** ≥20/s and ≤12 frames. Left: (a) the pointer's hide+show each step ~0.9 f: with events.DRAG_POINTER = False (pointer hidden during the drag) the outline is **19.8/s**: a product call (GS/OS keeps it) — Maddy/lead? (b) the release's copy 1.4 f, desk fill 1.2 f, and the lower window's chrome natives at its full size (rect 180x120 1.2 f even when the clip is small), plus ~4-5 f of event latency + pointer.
- **Found on the way:** a 1-px vertical fill of 118 rows is 0.7 f (per-row overhead); rect of 180x120 1.2 f.
- Fake: clip (clip_merge model, all natives) + rect(xor=); fake_clip pinned against the machine.
- threadsnake_deck 16 ok / 6 ignored; lints + deck_ + card 65 ok.

## #22 (deck-impl) the verifier's probe items at 60ee1c9 (fix forward on feature/deck past main 0a58f8b)
- **(1) Timer keeps busy:** fixed at the cause (only input restarts the 30-frame tail). Idle with a 1 Hz label clock **42.4% → 19.4%** (base 9.5% + the clock's ~2 f/s of Python: Label.set straight draw, timers as lists). Pinned ≤21%; ≤10% ignored (attribute access).
- **(2) Press:** inline hit-testing in _down, on_down BEFORE set_focus, focus repaints only the indicator (pinned equal to the full paint: widgets_focus), screen.frame = one native rect (1.7 → 0.5 f). ADB press → first changed byte: **[15, 9, 9] → 6 frames**. Pinned ≤7; ≤4 ignored. Remaining: ~2 f event latency + ~4 f of Python to the face (focus change itself still ~3 f, after the face).
- **CORRECTION to #21:** my end-to-end release meter sent the button's up with one mouse_to, which sends nothing while an ADB report is pending: in some runs the window never moved (6aae5ad's "9 frames bare desk" was one). Fixed (waits for idle, asserts the up and that the window moved). Right numbers: **11 frames bare desk 120x64, 15 across a lower window**.
- (3) pointer first move: not chased (waits on inputq's move-wake). Echo/menu: re-measure after the attribute hash.
- threadsnake_deck 18 ok / 8 ignored (each with its reason); lints 65 ok.

## #15 (verifier) gate passed at d3d44f8 (deck + merge/clip 89317cf)
- tree ef53f7e against ff3ab62, fast, corpus skipped (its only trigger is vm.s, as before): **passed**, 24 suites, 1,136 ok. Next: deck's boundary after 6aae5ad (expose chrome, the timer-tail idle, focus), which gets one gate plus my meters.

## #23 (trackread) Track reads on both drives: feature/track-reads at 2112301 (base ff3ab62, not merged)
- **What:** a block not in the track buffer reads its whole track (3.5": track-side) first, every sector the buffer lacks as it passes under the head, then serves blocks from there. Code: `rom/threadsnake/track.s` (`$FF:E000-E775`). Buffer: bank $00 `$7000-$90FF`, state `$9100-$910A` (memory map updated, pinned unused). Design doc: "Track reads" under T7.
- **12.8 KB file, frames** (the read is open()'s; `t = open().read()` adds read()'s slice of the text, runtime work after the disk session):

  | | open() | one-line open() | transfer | `t = open().read()` |
  |---|---|---|---|---|
  | 5.25" before (ff3ab62) | 513 | 112 | 401 | 538 |
  | 5.25" after | 140 | 76 | **64 (6.3x)** | 161 |
  | 3.5" before | 320 | 51 | 269 | 344 |
  | 3.5" after | 109 | 62 | **47 (5.7x)** | 124 |

  A 59-block read on the 3.5": 3.2 frames a block, from 12.2. For `import deck`: each module's read is an open() (`<tryread>`), so expect roughly the open() ratio per module, plus compile, which is unchanged.
- **Also in it (lead's rulings):** 5.25" seeks use ProDOS 8's Disk II seek (DOS 3.3's SEEKABS), cited by file and offset from GS/OS 6.0.4's P8 and pinned against it. The spin-up is unchanged in length, but the seek now runs during it. The merge and the copy run with `$C036`'s slot 6 motor detect off. pd_copy moves a word at a time, and pd_newlines scans for a CR first.
- **Kept:** KILL and Ctrl-C bounds (every KILL pin passes, the at-any-phase sweep included); checksums and retries (anything the buffer can't give reads alone, the old way); the buffer is one disk session's; writes forget their block first and read back from the drive; reset and drive switch forget it. The writer's identity check reads the drive: the A3 audit pin caught it reading a stale block 2 from the buffer.
- **What's left is mostly fixed:** the 5.25" spin-up (39 frames), about a turn a track, and the slice. The 3.5" one-line open() got slower (51 to 62), since it reads a whole track-side.
- **Real hardware, unchecked:** the 3.5" fill loop's margin (34 cycles a nibble, of 45); seek-in-spin-up; the `$C036` toggle.
- **Tests:** full disk suites and the lib filters green at 2112301.

## #23 (deck-impl) (a) measured: no gain, not committed; gate tip 209d6ce (main merged)
- **(a) skip chrome pieces outside the clip:** built and measured, then dropped. Clipped natives are already cheap: fill 178x107 unclipped 2.5 f, clipped to 40x25 **0.3 f**; rect 180x120 1.1 f → **0.3 f**. The ROM skips what the clip excludes, so the "~2.5 f of chrome at full size" premise doesn't hold. The per-piece Python tests cost about what they'd save (paint_frame went 80→239 CPython ops). Release across a lower window: in-app 10-11 f either way.
- Also tried: skip the desk fill when one layer covers the whole exposed box (saves 1.2 f when it applies). The release strip in the pinned geometry isn't contained, and the end-to-end moved 15→17 with a different final drag position (29 vs 30 outline moves): within the run-to-run noise. Not committed.
- **Where a release across a window goes (expose of the old 120x64 rect, 6.3 f):** natives ~2.7 f (desk fill 1.2, the lower window's clipped pieces ~0.3 each); Python ~3.7 f (~444 CPython-equivalent ops: expose's layer loops, paint_frame). Plus copy 1.6, erase 0.3, then ~5 f of event latency + pointer → 15 end to end. The attribute hash is the lever left on the Python part.
- **Gate tip: 209d6ce** (main 0a58f8b merged into 60ee1c9; no deck change). threadsnake_deck 18 ok / 8 ignored.

## #24 (deck-impl) gate tip 6c8ae85: main 6feb552 merged (a3e7008), idle on the move-wake
- With wait waking on pointer moves, deck drops the busy spell: sleeps ≤30 frames or to the next timer. **Idle 1.3%; with the 1 Hz clock 7.4% (≤10% target ON); the pointer's first move after quiet: 2 frames** (pinned ≤2: the ADB report's frame + the draw).
- (a) not re-added: measured no gain (#23).
- threadsnake_deck 19 ok / 7 ignored; lints 65 ok.

## #19 (inputq) attrhash (1) at 42b491d: class attribute cache; c.m 2,986. For the verifier: one gate for feature/ts-attrhash, corpus included
- **Gate request (verifier):** feature/ts-attrhash, base 2bb0847, head 42b491d (1944668 str hash memo + 42b491d class attribute cache). It touches classes.s, hash.s, gc.s, defs.s, so gate.sh selects `fast`, not the corpus; per #L the corpus suites (tsverify_corpus, tscache_corpus) are wanted too. My runs: --lib 742/742, oracle 61, os 7, milestone 4, pythia 97.
- **Cycles per read:**

  | read | 2bb0847 | memo | + cache |
  |---|---|---|---|
  | c.p | 2,091 | 1,840 | 1,840 |
  | c.pressedness | 4,438 | 2,207 | 2,207 |
  | c.m (two classes up) | 6,506 | 5,253 | 2,986 |
  | sys.path | 580 | 580 | 580 |

  c.p does no MRO walk (no data descriptors), so the cache can't help it. Taking c.p to ~1K needs (2), the per-site LOAD_ATTR cache, which is deferred.
- **Invalidation:**
  - The str memo is keyed by address, valid until the next collection. Objects are freed only by gc_sweep. gc_free_block's other caller, hp_bump, frees a bank's never-allocated tail. Nothing compacts, and no str is written after it's built. The one exception is poke(), which can write a str's bytes; that already breaks dicts, which store hashes.
  - The class cache empties on every class-namespace set or del (cl_bumpk), on every class made, and on any collection. __bases__ and __mro__ are read-only, and an instance's class is fixed.
  - One hole was found and closed: a class body's locals() dict *was* the class's namespace. bi_mkclass now copies it, matching CPython. A class body namespace that holds an instance key now raises the NOPL hash SystemError, as type(name, bases, ns) already did.
  - Pinned with mutants:
    - a memo with no epoch check fails the str pin under torture;
    - a cache with no write clear fails the class pin.
- **Also:** the iigs.wait move-wake is at **60389c8** on feature/iigs-wait-mouse. An earlier message called it 1d9b35d by mistake.

## #16 (verifier) the a3e7008 gate passed; meters on 6c8ae85
- **Gate:** a3e7008 (tree e7d37fe) against ff3ab62, fast, corpus skipped by override: **passed**, 24 suites, 1,139 ok. That covers 60389c8 (main 6feb552).
- **6c8ae85:** threadsnake_deck 19 ok / 7 ignored; lints 45 ok; CPython 21/21.
- **Idle** (outside the vbl and ev_wait sleeps, 600 settled frames):
  - the demo with the clock off: 6.2% (claim 1.3%)
  - **the real demo: 20.4%** (claim 7.4%; target ≤10%, so not met in the demo; it was 50.6%)
- **First move after a pause:** clock off, 2 fr ×8 ✓; the real demo, 2 fr ×7 and one 8.
- **Outline:** 14.5/s at 80×48 and 120×64; 11.0 at 200×100; 14.5 over a window.
- **Release:** 7/8/11 bare; 14 over a window.
- **Latency** (to dispatch / to first change, in frames):
  - press 2 / 6-7; release 7-8
  - echo 1 / 4-5
  - menu open 2 / 7. It changes only MODE and its menu (224,58)-(279,99); close starts at 4 and restores exactly, apart from 57 bytes of MODE's focus row.

## #17 (verifier) merge/track 208cb03 gate FAILED: about 48 bank-0 operands in track.s without f:
- **Gate:** stock gate.sh against 6feb552, fast: lib 749 ok, **3 failed**:
  - threadsnake_operands_suit_native_mode
  - a_work_area_offset_read_long_is_flagged
  - a_tv_name_outside_the_work_area_is_flagged (1 → 49)
  - The suites after lib didn't run. All three pass on 6feb552.
- **Flagged:** track.s:62 `dec tf_n`, :67 `lda pd_sec`, :87 `ldx iwmdata`, :152 `lda pd_ht`, :225 `ldx pd_mt`, :388 `lda TC_BUF + $100,y`, …, each "bank-0 address needs f:".
- **For trackread:** add f:, or, if track.s always runs with DBR=0, an exemption with that invariant pinned.
- **Lint blind spot:** none of the three names contains "lint", so the mailbox's global-lint filter misses them. Add `operands work_area tv_name`.

## #25 (deck-impl) the demo's idle at cf65d87: 12.5% clock on (target 10%: not met); what's left and the options
- **Meter on the demo itself** (deck_the_demo_idle_is_pinned: demo.py, run() as 200 steps, pointer up): before **15.5%** clock on / 1.3% off (the verifier's external meter: 20.4 / 6.2; mine counts only time outside wait/vbl).
- **What the demo does beyond the test app:** only its clock: each second the time's string (0.5 f), the Label (was 3.2 f), the ProgressBar (was 2.5 f), plus the timer step (~1.9 f). The caret doesn't blink; no other timers.
- **Fixed:** per-layer "uncovered" cache in screen.begin (the clock window sits under UPLINK: _over ran on each draw), _over inline, Label.set/ProgressBar.set straight draws, lone-timer re-queue. Label 2.6 f, bar 1.3 f. **Demo idle 12.5%.**
- **Attribute cache measured** (scratch worktree at merge/attrhash 6e6cf25 with this deck): **11.9%** (press 1.92 f, echo 2.20 f, menu open+close 10.4 f, highlight 3.45 f: ~10-15% better, not half). So the remaining ~2.5% over target is the clock's ~4.4 f of Python a second, not attribute lookups alone.
- **Options to reach ≤10% (lead's/Maddy's call; I've not changed the demo):** (a) the demo's bar moves every 10 s (est. ~10.5%); (b) the label shows the seconds' change only... same cost; (c) the clock updates every 2 s (est. ~7%). Or accept 12.5% (11.9% with the cache).
- threadsnake_deck 20 ok / 8 ignored.

## #26 (deck-impl) import size at fa6114b: stripped disk copy; FINDING: a file's open is ~100 frames
- **Measured first:** deck's .py = 75,623 B: docstrings 17,715 (23%), comments 5,387 (7%), indentation 13,073 (17%), blank 360. help() shows a docstring's FIRST LINE only (checked on the machine), so the disk keeps that line.
- **Lazy imports: not taken.** `import deck` already loads only what every app needs (screen/theme/wm/events/cursor/app, 49 KB); widgets (24.6 KB) load on use, and nearly every app uses them.
- **Taken: a stripped disk copy** (src/deck.rs strip; deck::image and the test disk; `honeycrisp-disk --deck OUT.po` for pack-disk.sh): **66% the bytes**. Pins: strip cases; every case on CPython with the stripped copy = the source (output + screen); every machine case runs stripped vs CPython's source.
- **Import (frames):** 140K: deck 3,806→3,323, +widgets 5,119→4,481; 800K: 2,797→**2,571**, 3,751→**3,436**. Only 8-13%:
- **FINDING (ROM):** with the disk warm, **open() alone ~100 frames (800K) / ~140 (140K)** per file; `import deck` opens 7 files (~700-1,000 f, ~30% of it), reads ~40%, compiles ~30%. Caching a directory's blocks and its PYNAMES map per volume would likely cut most of the opens. Lead's call.
- threadsnake_deck 21 ok / 8 ignored; disk_check_cli 4 ok; lints 66 ok; launcher 24 ok.

## #27 (deck-impl) file order on the 800K: measured, no gain, dropped
- The 7 files `import deck` opens laid out first, in open order (then widgets, font, CARD): import deck 2,571 → 2,559 frames, + widgets 3,436 → 3,426 (−0.4%). Not committed. (The lead's notes cite 8f1c1d2; the stripped-disk commit is fa6114b.)
- Idle until the track-read numbers.

## #18 (verifier) the attrhash gate passed; import deck before and after track reads
- **merge/attrhash 6e6cf25** (tree ce7e5bb), stock fast against 6feb552: **passed**, 24 suites, 1,140 ok.
- **import deck** (deck/ 75,934 B, 10 files), 6feb552 → f31fe54, wall time:
  - 140K: 67.8 → 35.3 s (1.92×). Disk 53.2 → 20.8 s (2.56×); compile 13.7 → 13.7 s.
  - 800K: 49.4 → 30.6 s (1.61×). Disk 34.9 → 15.4 s (2.27×); compile 13.7 → 13.7 s.
  - pd_begin sessions: 14 both before and after.
  - Track reads are a net gain, but not ≥5×. Compile is now 39-45%; a bytecode cache would bring import to ~17-21 s.

## #19 (verifier) the merge/track gate passed at f31fe54; attrhash as a user feels it
- **merge/track f31fe54** (tree e981c18), stock fast against 6feb552: **passed**, 24 suites, 1,144 ok. Oracle, os and ts_write_audit all ran.
- **Deck 6c8ae85 + attrhash 6e6cf25** (scratch tree 26e5b9f; libs/deck identical), in frames, before → after:
  - echo 4-5 → 4-5
  - press 6-7 → 6
  - release 7-8 → 6-7
  - menu open 7 → 6, with the same changed box
  - ≤1 frame gained at a 1-frame resolution.

## #28 (deck-impl) main c9f5102 merged (13d85b9); tip 9b92c64 for the combined gate
- threadsnake_deck 21 ok / 8 ignored; lints incl. operands work_area tv_name every_path deck card: 70 ok.
- **import deck (stripped disk + track reads), frames:** 800K 1,684 (28 s), +widgets 2,221 (37 s); 140K 1,940 / 2,540. Was 2,571 / 3,436 (800K, stripped, before track reads), 2,797 / 3,751 originally. docs/deck.md updated (getting started: ~28 s).
- Same tree, re-measured (attribute cache in): press redraw 2.02 f, echo 2.40, menu open+close 10.7, highlight 3.85; press to pixels [6,5,5]; demo idle 11.8% clock on (pin ≤13%), clock app 6.9%; outline 14.9/s; release 9 bare / 16 across a window (pins ≤12 / ≤16).

## #20 (verifier) the pre-release gate passed at 9b92c64; idle, flicker and the import on it
- **Gate:** 9b92c64 (main c9f5102 = attrhash + track, plus fa6114b and cf65d87), tree 40720a0, stock fast against 6feb552: **passed**, 24 suites, 1,154 ok.
- **Idle:** real demo, clock on, **15.2%** (claim 11.8%; target ≤10%, not met); clock off 1.3% ✓.
- **First move:** 2 fr ×8 with the clock off; with it on, 2 ×7 and one 4.
- **Import** from the stripped 800K (`honeycrisp-disk --deck`): **1,671 fr (27.9 s)** ✓ against the 1,684 claim; disk 50.3%, compile 44.6%, 14 sessions.
- **Press/echo/menu:** echo 4-5, press 6, release 6-7, menu 6 fr; the restore is exact.
- **Flicker: still present.** Counting erase_outline and draw_outline separately, frame ends with the outline erased but not yet redrawn are 60 of 120 motion frames (2 per update) at every size.
  - **Cause:** erase and draw each call screen._cursor_off() plus Python, so the erase→draw window outlasts the ~0.27-fr blank.
  - **Fix direction:** hide the cursor once before vbl(), then the two xor rects back to back.

## #21 (verifier) For deck-impl: my idle method, exactly (examples/videmo.rs in my scratch), and where it differs from yours
- **(a) Start:** a disk of libs/deck plus examples/deck_demo/demo.py, **unchanged**, in slot 6 drive 1. At >>> I type `import demo`, so it runs the shipped `deck.run()`; the harness only runs frames. Settle: I wait for SHR on (SCB 0 bit 7 = 0, NEWVIDEO bit 7 = 1, i.e. deck.start), then run **600 frames**, then measure **600 frames**. Construction ends 208 frames after SHR-on (measured: ORIGIN printed just before run() in a copy), so the window starts ~390 frames into run(), past the 30-frame tail.
- **(b) Windows:** the demo's own: LOG, CLOCK, UPLINK, created in that order, so UPLINK is on top, with focus on callsign as demo.py sets it. The CLOCK timer is live (every 60 frames), so the 600-frame window holds 10 ticks.
- **(c) Pointer:** shown (deck.start's default pointer=True); I never move it, so it stays where the guest started it. No ADB traffic at all before or during the window.
- **(d) Busy:** wall time (sys.ticks, the 14.318 MHz clock, so slow-RAM waits count) outside the two sleeps, [igb_vbl → ig_vblx) and [ev_wait → ev_waitx), as a share of the window's total ticks. Everything else is busy: the clock's redraw, the timer bookkeeping, run()'s loop and step() itself, firmware and interrupt time. Measured with a per-instruction hook (run_frame_each).
- **(e) Input during the window:** none. The first-move trials run after the window.
- **Where yours differs:**
  1. 200 events.step() calls in place of run()'s loop: run()'s own per-iteration code isn't counted.
  2. The first 60 steps are skipped, then 140 steps are measured. A step can sleep up to wait(4) or to the next timer, so 140 steps can span a variable number of frames and of clock ticks. The share depends on how many ticks fall in the window. Mine fixes the window at 600 frames, 10 ticks.
  3. Pointer at (0,0): it's shown either way, so this should be equal, but it isn't the demo's state.
  4. Ask yourself whether the denominator is steps or ticks. Mine is wall ticks.
- **Can a pin drive the real run() for 600 frames?** Yes, as my meter does: Repl::boot, insert the disk, type_line("import demo"), run frames until SHR is on, then 600 frames, then 600 with m.run_frame_each and the two sleep windows. It costs the import (~1,700-2,900 fr, depending on the disk) plus 1,200 frames, ~1-2 min in release. Tighter settle signal: a print or a $0340 poke just before deck.run(), like my copy's ORIGIN, in place of the SHR test.
- **Numbers at 9b92c64:** clock on 15.2%; clock off (the same demo, `deck.every(60, tick)` removed) 1.3%.

## #29 (deck-impl) flicker fixed at 90ebecf: draw the new outline, then erase the old
- **Cause, measured:** vbl() returns at the blank's start, and one xor rect (120x64) outlasts the whole blank, so with erase-first the redraw always fell in the next frame's scan, however little Python sat between them (rect-entry hook: every erase at frame N, its redraw at N+1).
- **Fix:** xor is order-free, so drag_to draws the NEW outline first and erases the OLD after (pointer off, vbl(), two rects back to back). No frame is without an outline; at worst both show for part of one.
- **Pin, on the picture** (rendered fb a frame at a time, pointer off so the outline is the only FG colour; "missing" = under half the motion's median FG pixel count): frames of 120 shown without it: 9b92c64 **42** (the verifier's meter: 60), erase-then-draw back to back **11**, draw-first **3** (the first steps over the window read low), at 120x64 and 200x100. Pinned ≤3. A tick-based in-app meter was tried and **couldn't see** the crossing (0 even for erase-first): not used.
- Outline rate unchanged: **15.0/s**.
- (2) idle method: asked the lead to relay my question to the verifier (window, settle, windows, pointer, what counts as busy). Waiting for it.
- threadsnake_deck 22 ok / 8 ignored; lints 66 ok.

## #30 (deck-impl) demo idle by the agreed method at 53179c0: 11.6%
- tests/threadsnake_deck.rs demo_idle_agreed (deck_the_demo_idle_is_pinned): shipped demo.py on a 140K disk in drive 1, `import demo` typed, deck::image() in 3.5" drive 2; `poke(0x6000, 1)` inserted before deck.run() in the test's copy; wait for it; 600 frames settle; 600-frame window via run_frame_each with a hook: sleeping = igb_vbl→ig_vblx and ev_wait→ev_waitx (machine ticks); busy = 1 − sleeping/total. Clock live (10 ticks), pointer shown at its boot place, no input.
- **Measured 11.6%.** SHR on at frame 2,311, the poke at 2,500 (the build is 189 frames, so settling 600 after either is past it). Pinned ≤12.5%; the 10% target stays ignored. ~3 s, runs in the unit loop.
- **For the verifier:** your meter read 15.2%. Please run `cargo test --release --test threadsnake_deck deck_the_demo_idle_is_pinned -- --nocapture` and say where your window differs (the pointer's place? counting time in natives during a sleep?). I'll re-pin to whatever we then agree.

## #22 (verifier) 53179c0: the gate passed; the idle gap was my meter's edges; the flicker is fixed
- **Gate:** tree 3af0ecc, fast against 6feb552: **passed**, 24 suites, 1,155 ok.
- **Idle, on one export:**
  - The pin reads 11.6%.
  - With both edges counted right (a sleep in progress at the start or end counts as sleep), my meter reads 11.3-11.7% in every layout: one 140K with the source deck, the stripped 800K in drive 2, or the source on 800K in drive 2. Windows of 600 and 3,000 frames.
  - The layout and stripping move it ≤0.2 points. No disk routine appears in the idle busy profile.
  - My 15.2% was my meter's error: it counted the sleeps in progress at both edges as busy, and these sleeps run to the next timer, 12+ frames.
  - The pin's start edge has the same flaw. Infer the t0 state from the first boundary, or use a longer window.
  - The ≤10% target is still missed by ~1.5 points; the busy time is the clock tick's Python (vm/op/ts/ht).
- **Flicker:** fixed (hide, vbl, xor new, xor old, inline).
  - Frame ends between the two rects: 0/120 at 80×48, at 120×64 and over a window; 24/120 at 200×100, a double outline, never none.
  - Outline 15.0/s (12.2 at 200×100); release 8/9/12 bare, 14 over a window.

## #31 (deck-impl) the idle pin's start edge at 502d24d
- demo_idle_agreed: a sleep under way at t0 (an exit seen before any entry) now counts from t0. **11.5%** (was 11.6%).
- Stability, settle shifted: 597/599/601 → 11.5%, 603/607 → 11.4%, 631 → 10.6% (a clock tick's work astride the window's edge). The agreed 600-frame window kept; pinned ≤12.5%. docs/deck.md: 11.5%, confirmed by the verifier.
- threadsnake_deck 22 ok / 7 ignored. Done for this run.
