# Board profiles: broken machines and digital twins

A board profile lists a machine's hardware faults: cracked solder joints and
failing parts on the schematic's own nets. Write one down from a real machine
and the emulator will misbehave the way that machine does.

```
iigs --board my-iigs.json        # a profile
iigs --board-random 1234         # a broken board rolled from a seed
```

The launcher does the same per machine (Board: Broken), and imports and
exports profiles. The emulator's log names every fault at startup.

## Format (version 1)

```json
{
  "version": 1,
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
| `mega2_data` | One bit of the Mega II's slow-RAM data path: AD0-AD7 (UJ2 pins 22-29) to the DRAMs, MD0-MD7 (pins 9-2) to the CPU (sheet 2) | The Mega II is the slow side's multiplexer. CPU access to both slow banks loses the bit; the VGC reads the DRAMs directly, so video is spared. |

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

`twins/system-bad-02E01000.json` is a real machine: self-test `System Bad:
02E01000` with a clean screen, its DRAMs freshly socketed. A resistive D4
through the Mega II reproduces it exactly; a dead $E0 DRAM pin would garble
the screen too, since the VGC reads that pin directly.
