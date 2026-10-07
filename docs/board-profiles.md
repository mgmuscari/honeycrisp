# Board profiles: broken machines and digital twins

A board profile lists a machine's hardware faults: cracked solder joints and
failing parts on the schematic's own nets. Write one down from a real machine
and the emulator will misbehave the way that machine does.

```
honeycrisp --board my-iigs.json  # a profile
honeycrisp --board-random 1234   # a broken board rolled from a seed
```

The launcher does the same per machine (Board: Broken), and imports and
exports profiles. The emulator's log names every fault at startup.

## Format (version 1)

```json
{
  "version": 1,
  "name": "Delphi",
  "notes": "what the real machine does",
  "faults": [
    { "part": "slow_ra",   "line": 3,            "strength": 1.0, "contact": "thermal" },
    { "part": "slow_data", "bank": 1, "bit": 6,  "strength": 0.5, "contact": "flex" },
    { "part": "slow_chip", "bank": 0, "nibble": 1, "strength": 1.0, "contact": "open" },
    { "part": "fast_ra",   "line": 7,            "strength": 2.0 },
    { "part": "slot_data", "bit": 0,             "strength": 1.0 }
  ]
}
```

| part | net | what goes wrong |
|---|---|---|
| `slow_ra` | Mega II RA0-RA7 to the slow DRAMs (sheet 2) | Row and column bit `line` stick at a floating level: every byte of $E0/$E1 answers at 2-4 addresses. The screen repeats itself in blocks. |
| `slow_data` | One data pin of a slow DRAM; `bank` 0 = $E0, 1 = $E1; `bit` 0-7 | That bit reads as whatever the bus last carried, and stores it too. |
| `slow_chip` | RAS/CAS of one slow DRAM; `nibble` 0 = D0-D3, 1 = D4-D7 | The chip ignores writes, answers with the bus, and, unrefreshed, slowly forgets. |
| `fast_ra` | FPI RA0-RA7 to fast RAM (sheet 1) | Aliasing in every fast bank: crashes more than garbage. |
| `slot_data` | One bit of the 74HCT245 slot bus buffer (sheet 2) | Card traffic (I/O, ROM, DMA) loses that bit, including the Pythia card's. |
| `fast_data` | One data pin of the board's fast DRAMs; `bank` 0 = $00, 1 = $01 (sheet 1) | Like `slow_data`, on the CPU's own RAM. Bank $00 holds the stack and zero page: the machine dies at power-on. |
| `rom_addr` | A0-A16 of the ROM, UI10 (sheet 6) | The ROM reads from the wrong place: checksum failure, or no boot. |
| `rom_data` | D0-D7 of the ROM | Every fetch from ROM, vectors included, loses the bit: usually no boot. |
| `vgc_rgb` | One bit (0-3) of the VGC's `"red"`, `"green"` or `"blue"` output to the DACs (sheet 3) | That weight drops out of the colour: tints, missing shades. |
| `battery` | The clock's battery (sheet 3); no other fields | At power-on the clock starts from zero and the battery RAM holds garbage: settings lost every time. |
| `mega2_data` | One bit of the Mega II's slow-RAM data path: AD0-AD7 (UJ2 pins 22-29) to the DRAMs, MD0-MD7 (pins 9-2) to the CPU (sheet 2) | The Mega II is the slow side's multiplexer. CPU access to both slow banks loses the bit; the VGC reads the DRAMs directly, so video is spared. |

`name` and `notes` are optional, for a twin: what to call the machine and
what it does.

`contact` is how the joint lets go: `thermal` (the default) holds cold and
opens as the board warms over a few minutes; `flex` opens in random bursts;
`open` is open all the time; `resistive` is cracked but still touching, so
edges are slow: writes and the video read settle, but a CPU read that
changes the bit sometimes latches the old level. `strength` runs 0-2: 0 is off, 1 typical, 2
twice as ready to open (it doesn't matter for `open`).

A floating line keeps the level the bus last drove onto it, so a broken data
pin echoes the previous access rather than reading a clean 0 or 1.

NOT-FROM-SCHEMATIC: the nets are real; how they fail is an impression.
Which slow-RAM address bits the Mega II puts on the row and which on the
column is inside the ASIC; the emulator takes A0-A7 as row, A8-A15 as column.

## Reading the ROM's self-test

Control-Command-Option-Reset runs ROM 01's self-test. A RAM failure reads
`02 Eb mmmm`: test 02, bank `$Eb`, and a mask with data bit n at `$0100 << n`
(found by running the real ROM over each fault: D0 = `0100`, D4 = `1000`,
D7 = `8000`). `examples/selftest.rs` runs it on any profile:

```
cargo run --release --example selftest -- rom01.bin board.json 45 out.png
```

`twins/delphi.json` (Delphi) is a real machine: self-test `System Bad:
02E01000` with a clean screen, its DRAMs freshly socketed. A resistive D4
through the Mega II reproduces it exactly; a dead $E0 DRAM pin would garble
the screen too, since the VGC reads that pin directly.

## Symptom index (ROM 01 self-test, emulated)

What the real ROM 01 self-test reports for each kind of fault, run in the
emulator (`tests/self_test.rs` holds the key rows). Read it backwards: find
your machine's screen, then try the faults it names as a profile.

| Self-test shows | Faults that produce it |
|---|---|
| `02E01000`, screen clean | Resistive D4 through the Mega II (`mega2_data` 4, `resistive`). |
| `02E01000`, "System Bad" line garbled | D4 open: the $E0 DRAM pin (`slow_data` bank 0 bit 4) or the Mega II (`mega2_data` 4). |
| `02E10F00` | The $E1 D0-D3 DRAM dead (`slow_chip` bank 1 nibble 0). |
| `02E0FF00`, stray characters | A slow RAM address line (`slow_ra`): every bit fails at once. |
| Unreadable screen, repeating garbage | `slow_ra` 0: even the error message aliases. |
| `02014000` | $01 fast DRAM D6 (`fast_data` bank 1 bit 6). |
| `02010000` (bank, no bits) | A flaky bit in $01 (`fast_data`, `resistive`): the ROM catches a bad read, then re-reads it right. |
| `01000000` | A ROM pin (`rom_addr` 16): the checksum test. |
| Hangs at power-on, repeating pattern | A fast RAM address line (`fast_ra`). |
| Hangs at power-on, screen of `@` | A fast $00 data pin (`fast_data` bank 0) or a ROM data pin (`rom_data`). |
| Gets to test 09 (`09000000` without an ADB ROM dump) | Nothing the self-test can see: slot buffer, VGC colour and battery faults show as card trouble, wrong colours, and lost settings instead. |

Test 09 checksums the ADB microcontroller's 3K ROM ($1400-$1FFF), read
through the GLU's read-memory command; its code `09 xxxx 00` carries the
sum it got. Give the emulator a dump of that ROM (`--adb-rom`, or the
launcher's ADB micro ROM picker) and the test can pass; without one an
emulated self-test stops there with `09000000`, and the tests after it
(sound, clock and the rest) never run.
