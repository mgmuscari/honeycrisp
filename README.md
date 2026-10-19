# Honeycrisp — an Apple IIgs emulator built from the schematic

An Apple IIgs emulator written from the 8-sheet motherboard schematic plus
public datasheets for the stock parts (WDC W65C816S, Zilog Z8530, Ensoniq
ES5503). No other emulator's source was consulted. Where the schematic
cannot speak, namely the internals of Apple's custom ASICs, behaviour comes
from general IIgs knowledge, and every such spot is tagged
`NOT-FROM-SCHEMATIC:` in the code. See `docs/SCHEMATIC_NOTES.md` for what
was read off which sheet.

With Apple's real ROM 01 it boots **GS/OS 6.0.4 to the Finder**, and the
**Apple IIgs Diagnostic 3.0** runs its full test sequence with **zero
failures**. Without a ROM, it boots **Palimpsest**, a homebrew firmware in
`rom/palimpsest.s` that the built-in 65C816 assembler builds at startup,
since a schematic carries no ROM contents.

![GS/OS 6.0.4 Finder](docs/gsos-finder.png)

![Palimpsest monitor](docs/monitor.png) ![Super hi-res demo](docs/shr-demo.png)

## Launcher

`scripts/make-app.sh` builds **Honeycrisp.app** into `~/Applications`: a
launcher with saved machine configurations, native file pickers for the ROM
and both drives, memory size, joystick mode, and how to treat disk changes
(discard, keep in a private copy, or write to the original). Settings live
in `~/Library/Application Support/Honeycrisp/`. You can also run it straight from
cargo with `cargo run --release --bin honeycrisp-launcher`.

## In the browser

**Honeycrisp, the schematic-accurate Apple IIgs you can run and break in your browser.**

The same core builds to WebAssembly, with a page of its own: a 1988-style
desktop where the ROM, both drives, the monitor and the board are icons to
double-click or drop files on, and the machine runs in a window.

```sh
cargo install wasm-bindgen-cli --version 0.2.129 --locked   # once; must match the crate
scripts/build-web.sh                         # -> dist/web/
python3 -m http.server -d dist/web           # then open http://localhost:8000
node scripts/web-parity.mjs                  # the wasm core matches the native one
```

What works: the built-in Palimpsest ROM out of the box; your own ROM 01/03,
800 KB and 140 KB disks (bare or 2IMG) and board profiles from local files;
sound (it starts with Power On); the monitor looks, tube ages and CRT and
audio faults; joystick mode; full screen; mouse capture (Pointer Lock); and
saving a changed disk as a download. Files are read in the browser and never
uploaded. By default they are remembered in this browser (IndexedDB);
Preferences can forget them. The browser keeps Command-W, -T and -Q.

The Pythia card works too, with your own endpoint, key and model
(OpenRouter; or a local llama.cpp, Ollama or LM Studio that allows the
page, from a page served locally: a deployed page reaching a local model
is unverified). The agent runs on Palimpsest or on Applesoft, KILL stops it, and its
runs download as JSONL. The page connects nowhere except the endpoint you
name, and, with the modem on, the relay you run (`docs/modem.md`); see
`docs/pythia/web.md`. Browser test: `node scripts/web-pythia-e2e.mjs`
(a mock server, a fake key). Not yet: gamepads, touch input.

## The modem

A Hayes modem on the modem port dials host:port over TCP, and does TLS for
the guest, so Threadsnake's `socket` and `ssl` can fetch HTTPS. It's off
by default (launcher: Network; web: Machine › Modem…), and on the web it
goes through `honeycrisp-relay`, run beside the browser. See `docs/modem.md`.

## Run

```sh
cargo run --release -- --rom roms/rom01.bin --disk roms/gsos604_System.Disk.po
cargo run --release -- --rom roms/rom01.bin --disk roms/diag30.po
cargo run --release                         # window, homebrew ROM
cargo run --release -- --disk game.dsk      # 5.25": type P at the * prompt
cargo run --release -- --frames 300 --type 'S\n' --screenshot shr.png   # headless
```

Disks: 800 KB images (`.po`, ProDOS block order) go in the 3.5" drives;
140 KB images (`.dsk`/`.do` DOS order, `.po` ProDOS order) go in the 5.25"
drives. Image files are never modified unless you pass `--writeback`.

Keys: F12 = Reset, Cmd = Open-Apple, Option = Option. Arrows, Return,
Escape, and Delete map to their Apple II codes. Headless `--type` takes
`\n` (Return), `\w` (wait 10 s), and `\xHH` (any byte, with Control held
for control codes).

### Getting the Apple software

These files can't be redistributed in this repo. The tests in
`tests/real_rom.rs` look for them in `roms/` (gitignored):

| File | Source |
|---|---|
| `roms/rom01.bin` | `Apple IIGS ROM 01 - 342-0077-B.bin` from the Apple II Documentation Project ROM Images mirror |
| `roms/adb.bin` | The ADB microcontroller's 3K ROM, `341s0345.bin` (CRC32 48cd5779) from MAME's `apple2gs` set (the ROM 00/01 file). With it, ROM 01's self-test passes: "System Good". |
| `roms/diag30.po` | `Apple IIGS Diagnostic 3.0.po` from the same mirror's Disk Images |
| `roms/gsos604_*.po` | Apple IIGS System 6.0.4 PO disk images (asimov mirror) |

### Palimpsest monitor (`*` prompt)

| Command | Effect |
|---|---|
| `300` / `E12000` | show bytes (up to 6 hex digits = bank + address) |
| `300.3FF` | dump a range (any key stops) |
| `300:A9 C1 60` | deposit bytes |
| `300G` | call: JSR for bank 0, JSL/RTL for other banks |
| `I` | RAM size, ADB firmware, clock |
| `K` | read the battery clock (UTC) |
| `T` | DOC tone |
| `S` | super hi-res palette-cycling demo |
| `P` | boot the slot 6 5.25" disk |

It also provides the Apple II monitor entry points that simple programs
call (COUT `$FDED`, HOME `$FC58`, RDKEY `$FD0C`, GETLN `$FD6A`, PRBYTE
`$FDDA`, CROUT `$FD8E`, …). There is no Applesoft BASIC.

## Architecture

| Module | Hardware (schematic sheet) |
|---|---|
| `cpu/` | W65C816S (1). Cycle-exact bus sequence; passes all 5.12 M SingleStepTests vectors. |
| `mem.rs` | FPI fast RAM/ROM decode (1, 6) and the Mega II side: aux switches, language card, I/O window, shadowing. |
| `system.rs` | The bus: 14M-tick timing (5 ticks fast, 14 ticks Mega II-synchronised), soft switches, VBL, ¼-second, scanline, and 1-second interrupts. |
| `video.rs` | Mega II text/lo-res/hi-res/double modes plus VGC super hi-res (320/640/fill), border (2, 3). |
| `adb.rs` | ADB GLU keyboard, modifier, and mouse registers, and the ADB micro command protocol (5). |
| `rtc.rs` | Clock chip with 256-byte BRAM via $C033/$C034 (3). |
| `sound.rs` | Sound GLU plus ES5503 DOC: 32 oscillators, wave RAM, IRQ (8). |
| `iwm.rs` | IWM: Q6/Q7 registers, write handshake/underrun, 5.25" drive with 6-and-2 GCR (4). |
| `drive35.rs` | 3.5" Sony drive: register file on SENSE, LSTRB commands, 5 speed zones, Apple 3.5" GCR with tag bytes (4). |
| `scc.rs` | Z8530 from its datasheet: BRG, external/status latching, interrupts, RR2/RR3, loopback (4). |
| `asm.rs` | 65C816 assembler used for the ROM and tests. |

## Tests

```sh
cargo test --workspace                       # unit + system + sampled CPU vectors + the web crate
cargo test --release -- --ignored            # all 5.12 M CPU vectors (needs testdata/)
```

The CPU vectors live in `testdata/65816/` (2.7 GB, not in git). Get them from
https://github.com/SingleStepTests/65816 (`v1/*.json`).

Debug aids in `examples/`: `trace` (instructions + I/O), `iohist` (I/O
histogram per window, `TRACEIO`, `DUMP`), `crash` (ring buffer up to a PC or
`BRKSTOP`), `hot` (hot loop PCs, `TEXT`, `DUMP`, `TRACE`), and `mouse`.

## What the real software taught us

Apple's ROM and Diagnostic served as the Ground. Each failure traced back to
a specific mistake, and several of the fixes came straight from the schematic:

- **ROM bank order:** the ROM's A16 is the FPI's ROMOE/A16 output, and dumps
  read off the chip have bank $FF first. Loading accepts either order.
- **Vector pulls:** the 65C816's /VP pin goes to the FPI (sheet 1). GS/OS
  maps language-card RAM over $FFxx and then takes interrupts, so vector
  fetches must always read ROM.
- **Clock chip:** its 1SEC pin drives the VGC (sheet 3). The clock counts
  emulated seconds from that pulse, not host time (Clock RAM test).
- **SCC clocks:** PCLK = CREF (3.58 MHz) and RTxC = 3.6864 MHz crystal
  (sheet 4), checked by the Serial Crystal test.
- **FPI timing, derived rather than fitted:** a first version calibrated the
  refresh rate to ROM 01's speed test, and it promptly failed ROM 03's. The
  refresh now comes from the DRAM 64K×4 on sheet 1: its datasheet requires
  256 refreshes per 4 ms. Both ROMs' speed loops (8 or 9 fast cycles plus one
  Mega II read) must snap to 5 PH0 cycles, which only bounds the remaining
  FPI internal, the M2SEL setup, to 3–11 ticks.
- **3.5" SWITCHED register and STATEREG LCBNK2:** the polarity was settled by
  GS/OS's own behavior (error $2E and a BRK, respectively).

## Timing provenance

`src/timing.rs` holds every timing constant, each tagged **[SCH]** (read
off the schematic), **[DS]** (part datasheet), or **[ASIC]** (inside an Apple
custom chip, so not derivable; bounded where the software allows):

| Quantity | Value | Source |
|---|---|---|
| Master clock | 28.636360 MHz → 14M | [SCH] OS1 into the VGC |
| 7M, CREF, PH0 | 14M/2, /4, /14 | [SCH] Mega II pins 78, 79, 81 |
| IWM bit cell | 28 FCLK = 3.91 µs | [SCH] FCLK = 7M, [ASIC] 28-clock cell |
| DOC slot | 8 CLK at 7M | [SCH] 7M through the Sound GLU, [DS] ES5503 |
| SCC clocks | PCLK = CREF, RTxC = 3.6864 MHz | [SCH] sheet 4 |
| RTC second | 32.768 kHz crystal → 1SEC | [SCH] Y1, sheet 3 |
| Paddle timeout | (pot + 100 Ω) × 0.022 µF | [SCH] R79–82, C24–27; [DS] NE558 t = RC |
| DRAM refresh | 1 per 15.625 µs | [DS] 64K×4 DRAM: 256 cycles / 4 ms |
| Fast cycle | 14M/5 | [ASIC] |
| M2SEL setup | 5 ticks (bounded 3–11) | [ASIC], bounded by Diagnostic |
| Line stretch | 65th cycle = 16 ticks | [SCH] STRETCH.L exists; [ASIC] length |
| ADB reply | 300 µs (bounded few µs – 30 ms) | [SCH] M50740 on CREF, INT = VBL; [ASIC] firmware |

## Known gaps

- No slot cards. Slot ROM space always reads the internal ROM.
- ROM 03 runs (Diagnostic clean, GS/OS to the Finder). The schematic's
  board has one 128K×8 ROM socket, so a real ROM 03 never sat on it; with
  any 256 KB ROM the emulator models ROM 03's FPI as far as text page 2
  shadowing (`$C035` bit 5, NOT-FROM-SCHEMATIC), and is otherwise the ROM 01
  board. Build it with `cat r3_FC-FD.bin r3_FF-FE.bin`.
- Palimpsest comes in two builds: the default 256 KB one with Threadsnake
  (ROM 03-style boards only, on real hardware), and a 128 KB one
  (`rom::image_128k`) with the monitor, disk boot and demos but no
  Threadsnake, for ROM 01 boards.
- The external serial loopback test needs a virtual cable (not provided).
- MouseText glyphs render as a placeholder block; the font is a stand-in,
  because the real character generator is inside the Mega II.
- The clock runs on UTC, not local time.
- The ADB micro is modelled at the command level, not as an M50740 core.
- Timing is per bus cycle but ignores fast-RAM refresh stalls.
