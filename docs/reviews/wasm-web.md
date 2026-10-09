# Review: Honeycrisp in the browser (increment 1)

Design: `docs/design/wasm-web.md` · Branch: `feature/wasm-web` · 2026-10-08/09

## Outcome

All seven Verification items pass, on a clean export of `55cf33b` (docs-only
changes after it). Audibility is the one thing headless Chrome couldn't
judge; it's for a person with a real browser.

| Item | Evidence | Verdict |
|---|---|---|
| 1 wasm32 lib check | exit 101 before U1, exit 0 from U1 on, no warnings | pass |
| 2 tests | `cargo test --release --workspace`: 386 passed, 0 failed, 5 ignored | pass |
| 3 build | `scripts/build-web.sh` → `dist/web`; wasm 561,435 B (no wasm-opt) | pass |
| 4 parity | one `parity_report()` run natively and in node: fb, CRT, audio and fmath hashes equal | pass |
| 4 wider | ROM 01 + GS/OS, 1200 frames, every monitor/age/CRT/audio fault, Thermal boards for 3600 frames: identical; libm exp sweep 0 of 9,437,184 differ (was 946,605) | "bit for bit" holds |
| 5 Chrome | Palimpsest boots and types; GS/OS Finder by 105 s from local files; pointer exact; 0 ms clicks reach the guest; files survive reload; only own files requested, CSP refuses cross-origin fetch and wss | pass |
| 6 speed | 59.90 fps over 30 s of GS/OS; suspended AudioContext keeps ~59.8 fps | pass |
| 7 no ROM | no 128/256 KB file; no 64-byte window of any `roms/*.bin` in dist | pass |

## What changed because of the review

- **Fonts.** The design offered fonts.googleapis.com, contradicting its own
  CSP and "nothing leaves the browser". The page draws `src/font.txt` glyphs.
- **Pacer.** The design's no-audio branch would have changed the desktop and
  run 0 frames forever at 120 Hz. Now: the desktop keeps 1 frame per tick;
  the wall clock carries the fraction; the page paces by audio only while the
  AudioContext is running (`0220622`, before: 0 fps when suspended).
- **Shared policy.** The ROM check and the 2IMG splice were copied into the
  web crate; now `frontend::rom_from_bytes` and `machine::splice_image` serve
  both frontends.
- **Parity.** The first parity test hashed only the framebuffer through a
  hand-built native driver. Measured native-vs-wasm differences: the buzz and
  distort audio faults (≤7.6e-9 per sample) and `board.rs:227`'s thermal
  `exp` (last bit on 10% of scanlines, feeding a hard threshold). Fix: every
  core transcendental through `src/fmath.rs` over `libm`, a test guarding
  both call spellings, and one `parity_report()` covering every fault, a
  Thermal board past warm-up, a non-silence check and an fmath sweep.
- **Keys.** Shift-Option dropped Shift on the web (`714c972`).
- **Clicks.** A press and release inside one display tick were lost; edges
  now queue until the guest reads the last mouse report (`55cf33b`).
- **Docs.** Test command became `--workspace`; native speed corrected to
  51–56×; where `Http` is built; homage rule narrowed so the tagline may name
  the Apple IIgs (no Apple logo, glyph, menu, fonts or bitmaps).

## After the review

- The Board window got a full fault editor (`2dd6548`, `8fa9e70`), checked
  by hand in Chrome; `board::KINDS` is tested against `validate`.

## Untested

Audibility; drag-and-drop; the Save disk download; pointer lock and full
screen (need a real gesture); the "(no sound)" label.

## Noticed, not pursued

1. A single click opens a GS/OS Finder icon instead of selecting it. Native
   too: the core's ADB mouse, predating this branch.
2. `tests/ai_card.rs` `c8_http_backend_streams_without_stalling_frames` is
   flaky under load (1 ms wall-clock bound); predates this branch.
3. Queued click edges wait while the guest isn't polling the mouse.
4. `scripts/build-web.sh` ignores `CARGO_TARGET_DIR`.
