# iigs — an Apple IIgs emulator built from the schematic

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
cargo test                                   # unit + system + sampled CPU vectors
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
- **FPI timing:** fast-RAM refresh and the Mega II sync setup are calibrated
  to the Diagnostic's speed window ($19–$1A loops fast, $0E–$0F slow).
- **3.5" SWITCHED register and STATEREG LCBNK2:** the polarity was settled by
  GS/OS's own behavior (error $2E and a BRK, respectively).

## Known gaps

- No slot cards. Slot ROM space always reads the internal ROM.
- ROM 03 (256 KB) has not been tried.
- The external serial loopback test needs a virtual cable (not provided).
- MouseText glyphs render as a placeholder block; the font is a stand-in,
  because the real character generator is inside the Mega II.
- The clock runs on UTC, not local time.
- The ADB micro is modelled at the command level, not as an M50740 core.
- Timing is per bus cycle but ignores fast-RAM refresh stalls.
