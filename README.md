# iigs — an Apple IIgs emulator built from the schematic

An Apple IIgs emulator written from the 8-sheet motherboard schematic plus
public datasheets for the stock parts (WDC W65C816S, Zilog Z8530, Ensoniq
ES5503). No other emulator's source was consulted. Where the schematic
cannot speak, namely the internals of Apple's custom ASICs, behaviour comes
from general IIgs knowledge, and every such spot is tagged
`NOT-FROM-SCHEMATIC:` in the code. See `docs/SCHEMATIC_NOTES.md` for what
was read off which sheet.

A schematic has no ROM contents, so the machine boots **Palimpsest**, a
homebrew firmware in `rom/palimpsest.s` that is assembled at startup by the
built-in 65C816 assembler. A real 128 KB or 256 KB ROM dump can be passed
with `--rom`.

![Palimpsest monitor](docs/monitor.png) ![Super hi-res demo](docs/shr-demo.png)

## Run

```sh
cargo run --release                         # window, homebrew ROM
cargo run --release -- --disk game.dsk      # then type P at the * prompt
cargo run --release -- --rom ROM01.bin      # your own ROM dump
cargo run --release -- --frames 300 --type 'S\n' --screenshot shr.png   # headless
```

Keys: F12 = Reset, Cmd = Open-Apple, Option = Option. Arrows, Return,
Escape, and Delete map to their Apple II codes.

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
| `iwm.rs` | IWM and a 5.25" drive with 6-and-2 GCR nibblization of .dsk/.po images (4). |
| `scc.rs` | Z8530 register model; transmitted bytes are captured (4). |
| `asm.rs` | 65C816 assembler used for the ROM and tests. |

## Tests

```sh
cargo test                                   # unit + system + sampled CPU vectors
cargo test --release -- --ignored            # all 5.12 M CPU vectors (needs testdata/)
```

The CPU vectors live in `testdata/65816/` (2.7 GB, not in git). Get them from
https://github.com/SingleStepTests/65816 (`v1/*.json`).

## Known gaps

- 3.5" drives (Sony protocol through the IWM) are not modelled; only 5.25".
- No slot cards. Slot ROM space always reads the internal ROM.
- MouseText glyphs render as a placeholder block; the font is a stand-in,
  because the real character generator is inside the Mega II.
- The clock runs on UTC, not local time.
- The ADB micro is modelled at the command level, not as an M50740 core.
- Timing is per bus cycle but ignores fast-RAM refresh stalls.
