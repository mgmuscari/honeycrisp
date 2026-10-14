# Honeycrisp in the browser (increment 1: the emulator)

**Status:** DRAFT · **Weight:** design · **Test command:** `cargo test --release --workspace && scripts/build-web.sh && node scripts/web-parity.mjs`

## Situation

Honeycrisp is desktop-only. The window (`src/main.rs`, minifb), audio
(`start_audio`, cpal), the launcher (`src/bin/honeycrisp-launcher.rs`, eframe +
rfd) and the Pythia HTTP backend (`src/slot/pythia/http.rs`, TcpStream + rustls
+ a worker thread) all depend on the host OS.

The core is already shaped for a browser:
- `Machine::new(rom, banks)` takes the ROM as bytes.
- `Machine::insert_disk(drive, &bytes, name)` takes disks as bytes.
- `Machine::run_frame()` runs one 60 Hz frame and leaves `sys.fb` (u32 pixels,
  `FB_W`×`FB_H`) and `sys.sound.samples` (f32 at `sound::OUT_RATE` = 44 100).
- The Palimpsest ROM is assembled from `include_str!` at startup (`rom::image()`).

Measured 2026-10-08:
- `cargo check --lib --target wasm32-unknown-unknown`, with the desktop crates
  gated to non-wasm targets, fails only in `pythia/http.rs`.
- Two runtime traps would remain: `Rtc::default` calls `SystemTime::now()`,
  which panics on wasm32-unknown-unknown (`src/rtc.rs:41`), and `Http::new`
  spawns a thread.
- Native speed is 51–56× real time (Palimpsest: 600 frames in 0.18 s; GS/OS:
  1200 frames in 0.36 s; re-measured 2026-10-08), so a wasm build has ample
  headroom.

Who it's for: retrocomputing visitors to Maddy's site who want to try the
machine, and its digital twins, with nothing to install.

Decisions already made (2026-10-06 and 2026-10-08):
- Static files only.
- Plain canvas + WebAudio through wasm-bindgen/web-sys, not egui.
- Built by the wasm-bindgen CLI from a shell script: no npm, no trunk.
- Only the Palimpsest ROM ships; visitors load Apple ROMs and disks from their
  own files, which never leave the browser.
- Pythia comes in increment 2 (fetch, bring your own key): built, see
  docs/design/pythia-web.md.
- The web build gets **its own launcher, with its own feel**, not a port of the
  egui window.

## Proposal

### Layout

```
Cargo.toml          workspace root; desktop deps under cfg(not(wasm32))
src/frontend.rs     NEW: host-neutral policy shared by both frontends
web/                NEW crate honeycrisp-web (cdylib): the wasm-bindgen API
  Cargo.toml        wasm-bindgen, web-sys, js-sys, honeycrisp = { path = ".." }
  src/lib.rs        #[wasm_bindgen] Emulator
  src/keys.rs       KeyboardEvent → ADB (pure; native tests)
  www/              index.html, style.css, main.js, audio.js (worklet)
scripts/build-web.sh   cargo build → wasm-bindgen → dist/web/ (gitignored)
scripts/web-parity.mjs node: the wasm core matches the native core
```

A separate crate keeps web-sys out of the emulator crate and leaves the desktop
crate-type alone. `[workspace] members = [".", "web"]`.

### Units of work (in order; each is one commit, test first)

**U1. The library compiles for wasm32.**
- `Cargo.toml`: move `cpal`, `minifb`, `eframe`, `rfd`, `rustls` and
  `webpki-roots` under `[target.'cfg(not(target_arch = "wasm32"))'.dependencies]`.
- Gate `pub mod http` (`src/slot/pythia.rs:39`) with
  `#[cfg(not(target_arch = "wasm32"))]`. `Http` is built by `main.rs`
  (agent mode), `tests/ai_card.rs` and a live test in `pythia_host`, all
  native-only, so the gate holds. The card, its
  protocol and `Backend` stay: increment 2 adds a fetch backend behind the same
  trait.
- `src/rtc.rs`: add `Rtc::set_unix_time(secs: i64)`. `Default` uses
  `SystemTime` only off wasm; on wasm it starts at 0 and the web crate sets the
  clock from `js_sys::Date::now()`.
- RED: `cargo check -p honeycrisp --lib --target wasm32-unknown-unknown` fails
  today. A native test sets the time and reads it back through the RTC's
  serial protocol (the bytes the ROM would see).

**U2. Host-neutral frontend policy in the library (`src/frontend.rs`).**
Move the parts of `main.rs` that aren't about minifb, so the two frontends
can't drift:
- `SelfTest`, unchanged.
- `to_buffer` (window point → framebuffer pixel, letterboxed), from
  `src/fullscreen.rs` (a module of the binary, not the library).
- `Pacer`: how many emulated frames to run this display tick. With audio, the
  queue policy in `run_window` (fewer than `PREFILL` samples queued → 2 frames,
  more than `PREFILL + 3 * per_frame` → 0, else 1). Without audio, wall time:
  `elapsed_ms * 60 / 1000` frames, capped at 4.
- The desktop loop calls both. Behavior is unchanged.
- RED: `Pacer` tests for each branch, including a 120 Hz display (half the
  ticks run 0 frames) and a background tab returning after 10 s (capped, no
  catch-up storm).

**U3. The wasm API (`web/src/lib.rs`).**
`#[wasm_bindgen] pub struct Emulator { m: Machine, crt: Crt, rgba: Vec<u8>, … }`:
- `new(rom: Option<Vec<u8>>, ram_kb: u32, unix_secs: f64) -> Result<Emulator, JsError>`.
  `None` means Palimpsest. The same ROM length check and `normalize_rom` as
  `build_machine`.
- `insert_disk(drive, bytes, name)`, `disk_image(drive) -> Option<Vec<u8>>`
  (for saving), `reset()`, `self_test()`.
- `key(ascii)`, `set_modifiers(bits)`, `set_keys_down(n)`, `mouse_to(x, y, button)`,
  `mouse_move(dx, dy, button)` (for pointer lock), `set_paddles(x, y)`.
- `run(frames)`. After it, `samples() -> Vec<f32>` drains the audio.
  `render() -> *const u8` runs `crt.render` into RGBA bytes and returns a
  pointer into wasm memory, so JS builds `ImageData` with no copy.
- `set_monitor(name)`, `set_age(name)`, `set_crt_faults(json)`,
  `set_audio_faults(json)`, `set_board(json)` (a twin profile, as `--board` reads it).
- `fb_hash() -> u32` (FNV-1a over `sys.fb`), for the parity test.

`web/src/keys.rs`: `key_event(key: &str, code: &str, ctrl: bool) -> Option<(u8, keypad: bool)>`
maps `KeyboardEvent.key` (already shifted: `"A"`, `"!"`) plus `code` (to tell
`Numpad8` from `Digit8`) to the same bytes the desktop maps. That covers
Return, Esc, Delete, Tab, the arrows, Control-letters and the keypad.
RED: the desktop's mapping cases (`ascii_for`, `shifted_symbol`, `keypad_char`)
restated as `key_event` tests.

**U4. Build and parity.**
- `scripts/build-web.sh` runs
  `cargo build -p honeycrisp-web --release --target wasm32-unknown-unknown`,
  then `wasm-bindgen --target web --out-dir dist/web/pkg`, then copies `web/www/`
  into `dist/web/`. It runs `wasm-opt` if present. The wasm-bindgen CLI is
  pinned to the crate's exact version; the script checks it and prints the
  `cargo install wasm-bindgen-cli --version …` line if it doesn't match.
- One driver, `honeycrisp_web::parity_report()` (`web/src/parity.rs`), runs
  natively (`web/tests/parity.rs`) and as wasm under node
  (`scripts/web-parity.mjs`); the two reports must match byte for byte. It
  runs Palimpsest for two minutes, clock at 0, with every float path busy (a
  non-default monitor and tube, all CRT and audio faults, a thermal joint at
  strength 2.0) and hashes the framebuffer, the monitor's picture, every
  audio sample, and the core's float functions over a sweep. It refuses to
  pass if the boot beep doesn't stand above the hiss.
- `dist/` goes in `.gitignore`.

**U5. The page: a launcher with vibes (`web/www/`).**
The page is the launcher and the machine in one. **The look (Maddy, 2026-10-08):
a GS/OS homage.** The launcher is a 1988-style Finder desktop: a menu bar,
platinum windows, and a disk, ROM, Monitor and Board as icons to double-click
or drop files on, with a Trash for ejecting. All of it is drawn in CSS and
inline SVG. Because the site is public, it is an homage, not a copy:
- no Apple logo, apple glyph, apple menu, Apple fonts or icon bitmaps (the
  type uses the repo's own `src/font.txt` glyphs, drawn to canvases; no web
  font, since the CSP allows only 'self');
- naming the machine descriptively ("the Apple IIgs") in titles, About and
  help is fine;
- the menu bar reads "Honeycrisp", not the apple menu.

The structure:
- **Setup:** the ROM (Palimpsest, or a file of their own), up to two disks
  (pick or drag-and-drop onto the drive), RAM, monitor look, tube age, CRT and
  audio faults, and a board/twin (drop a profile JSON). Saved configs, as in
  the desktop launcher, go in `localStorage`.
- **Power:** one deliberate "power on" control. It is also the user gesture
  that browsers require before an `AudioContext` may start, so the page never
  has to show an "enable sound" prompt.
- **Running:** the canvas, sized to the window at 4:3 with integer scaling
  where it fits. On-screen controls for Reset, Self-test, Joystick, Monitor,
  Tube, Full screen, Capture mouse, Eject/Save disk. F-keys mirror them where
  the browser allows.
- **Loop:** `requestAnimationFrame` → `Pacer` → `emu.run(n)`. Samples are
  posted to an `AudioWorkletNode` (`audio.js`, a ring buffer with the same
  prefill/hold-last-sample behavior as `AudioOut`), which reports its queue
  length back for the next tick. There is no SharedArrayBuffer, so no
  COOP/COEP headers are needed.
- **Input:** `keydown` → `key_event` → `emu.key`. Modifiers come from the event
  (Meta → Command, Alt → Option). The keydown is consumed while the canvas has
  focus. Pointer Lock is the desktop's mouse capture; the absolute mapping
  uses `frontend::to_buffer`.
- **Files stay local:** they are read with `File.arrayBuffer()`. "Remember on
  this browser" stores ROM and disk bytes in IndexedDB; it is on by default,
  with a Forget button. Save disk downloads the modified image (a 2IMG header
  is spliced back in as `write_back` does).
- **Where to get things:** the launcher links out (plain `<a target="_blank"
  rel="noopener">`; links are navigation, not connections, so the CSP allows
  them) to:
  - What is the Apple IIgs? — https://www.whatisthe2gs.apple2.org.za (Maddy's pick)
  - Apple II Documentation Project mirrors — https://mirrors.apple2.org.za
    (ROM 01, Diagnostic 3.0)
  - The Asimov archive — ftp.apple.asimov.net (GS/OS 6.0.4 and software).
    It timed out from here on 2026-10-08, so its URL is checked before
    publishing.
  They live in a "Help → Where to get ROMs and software" window and next to
  the ROM icon's empty state. They are links only: Honeycrisp hosts and
  proxies nothing.
- **Local-only by policy:** a `<meta http-equiv="Content-Security-Policy">`
  with `default-src 'self'; connect-src 'self'`, plus `'wasm-unsafe-eval'` for
  script.

**U6. Docs.** A README section ("In the browser": build, serve with
`python3 -m http.server -d dist/web`, what works). In
`docs/release-checklist.md`: `dist/web` holds no Apple ROM.

## Consequences

- **The desktop is unchanged.** Same CLI, same launcher, same tests. `main.rs`
  loses `SelfTest` and the pacing arithmetic to `frontend.rs` and nothing else.
- **The cores agree.** The wasm build runs the same `Machine`, so for the
  same ROM, clock and inputs it must produce the same frame, bit for bit
  (U4). If it doesn't, something in the core is target-dependent
  (`usize`-width arithmetic, float rounding in `sound`/`crt`) and that is a
  bug, not a tolerance to set.
- **Nothing leaves the visitor's browser in increment 1.** The CSP enforces
  it: no fetch to any other origin. Increment 2 widens `connect-src` to the
  endpoint the visitor names, and only then.
- **No Apple ROM is served.** `dist/web` holds only our files and the wasm.
  The Palimpsest ROM is assembled inside the wasm at startup.
- **No Pythia on the web yet.** Its UI is absent rather than disabled. The
  `Backend` trait is the seam increment 2 plugs a fetch backend into, on the
  main thread (no worker thread), with the key in the browser.
- **Browser limits are accepted, not fought.** Cmd-W, Cmd-T and Cmd-Q can't be
  intercepted, so Open-Apple-W reaches the browser and closes the tab. The page
  says so near the controls. Full screen and pointer lock need a click.
- **One-way doors:** none in this increment. The `Emulator` JS API is internal
  (only our page calls it), and the workspace split is reversible. Publishing
  to Maddy's site is the outward step, and it's hers to take.

## Verification

1. `cargo check -p honeycrisp --lib --target wasm32-unknown-unknown` passes
   (it fails on `main` today).
2. `cargo test --release --workspace` passes (desktop behavior intact, and
   the web crate's tests natively).
3. `scripts/build-web.sh` produces `dist/web/{index.html, pkg/*.wasm, …}` from
   a clean tree. The verifier reports the .wasm size.
4. `node scripts/web-parity.mjs` prints the same parity report from the
   native and the wasm build.
5. In Chrome (`python3 -m http.server -d dist/web`), driven by the verifier:
   - Palimpsest boots to its prompt after power on.
   - Typed text appears.
   - Audio plays once powered on.
   - With `roms/rom01.bin` and `gsos604_System.Disk.po` loaded from local
     files, GS/OS reaches the Finder and the mouse moves its pointer.
   - The network panel shows no request other than the page's own files.
6. Speed: in Chrome, GS/OS sustains 60 emulated fps (the Pacer's frames per
   second over 30 s, measured, not eyeballed).
7. `grep -r` of `dist/web` finds no Apple ROM: no file is 128 or 256 KB except
   the wasm, and the release-checklist check passes.

What would show the proposal wrong:
- Parity fails in a way that isn't a bug: the core depends on the target.
- Chrome can't hold 60 fps for GS/OS. Then the core needs profiling before
  any page work.

## Open

- **The look** is decided: a GS/OS homage (U5). The reviewer checks that it
  stays an homage (no Apple marks, fonts or bitmaps).
- **Where it's hosted** (path on her site, a custom domain). Not needed until
  publishing.
- **Out of scope for increment 1:** Pythia (increment 2), Gamepad API, touch
  and on-screen keyboard for phones, mobile layout beyond "it scales", ADB ROM
  loading (cheap to add if wanted: one more file slot), and offline/PWA.

## As built (2026-10-09)

Where the build differs from the Proposal above, and why:
- **Errors** reach JS as thrown strings (`Result<_, String>`), not `JsError`,
  so every path is testable natively.
- **Fault lists** (`set_crt_faults`, `set_audio_faults`) take the CLI's
  format ("psu=0.4,ghost"); `set_board` takes JSON.
- **`key_event(key, code, mods)`** takes the ADB modifier bits: with Option
  the cap comes from `code`, shifted by Shift (and Caps Lock for letters).
- **`mouse_to(x, y, w, h, button)`** takes canvas coordinates and size, and
  runs `frontend::to_buffer` in Rust.
- **No web-sys or js-sys:** JS drives the canvas and WebAudio; the clock
  arrives as `new`'s `unix_secs`.
- **Shared, not restated:** `frontend::rom_from_bytes` (length check and bank
  order) and `machine::splice_image` (the 2IMG splice) are called by both
  `main.rs` and the web crate.
- **`src/fmath.rs`:** the core's exp/tanh/sin/cos/powf/ln come from `libm`.
  The platform's differed from wasm's in the last bit (audio faults, CRT,
  the board's thermal threshold); a test keeps platform calls out of core
  code.
- **The page** paces by the audio queue only while the AudioContext is
  running, else by the wall clock. The canvas keeps the desktop's 704x464
  aspect. The CSP adds `script-src 'wasm-unsafe-eval'` and `img-src blob:`.
