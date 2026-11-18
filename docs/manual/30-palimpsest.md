# Palimpsest

Honeycrisp's own ROM: what boots, the `*` monitor and its commands, booting disks, and Reset.

---

## Contents {#contents}

Palimpsest is the ROM Honeycrisp runs when you haven't chosen one of Apple's. It starts the machine, gives you Threadsnake's `>>>`, and keeps a small machine-language monitor underneath.

### Starting up
- [What Palimpsest is](#what-it-is)
- [What you see at power on](#power-on)
- [Two builds, two ROM sizes](#builds)

### The monitor
- [Getting to the monitor and back](#to-the-monitor)
- [Typing at the `*` prompt](#prompt)
- [Command list](#commands)
- [Looking at memory](#examine) · [Dumping a range](#dump)
- [Changing memory](#deposit) · [Running code](#call)
- [A first machine-code program](#first-program)
- [Info and clock](#info) · [Tone and demo](#demos)

### Disks and the machine
- [Booting a 5.25" disk](#boot-525)
- [3.5" and hard disks](#other-disks)
- [Apple II entry points](#entry-points) · [Zero page](#zero-page)
- [Memory you can use](#free-memory)
- [BRK and crashes](#brk)
- [Reset and self-test](#reset)

---

## What Palimpsest is {#what-it-is}

Palimpsest is a ROM written from scratch for Honeycrisp. A schematic carries no ROM contents, so the emulator assembles this one itself each time it starts.

It gives you:
- **Threadsnake**, a Python, at the `>>>` prompt. See [Threadsnake](40-threadsnake).
- **A monitor** at the `*` prompt, for looking at and changing memory and running machine code.
- **The Apple II monitor entry points** (COUT, RDKEY, HOME and the rest) at their usual addresses, so simple Apple II programs can print and read keys.
- **A slot 6 disk boot** for 5.25" disks.
- **Demos:** a tone, a boot chime and a super hi-res palette demo.

It does not have Applesoft BASIC, ProDOS 8 or GS/OS. For those, choose Apple's ROM 01 or ROM 03 file; see [The Machine](20-machine).

Next: [What you see at power on](#power-on)

---

## What you see at power on {#power-on}

At power on, and at every Reset, Palimpsest:

1. sets up text mode, white on medium blue;
2. prints its banner, the RAM size, the ADB firmware version and the clock;
3. plays a two-note chime;
4. starts Threadsnake and shows `>>>`.

```text
  APPLE IIGS  (SCHEMATIC EMULATION)
  PALIMPSEST ROM 1.0 -- HOMEBREW

RAM:   1152K
ADB:   FIRMWARE $05
CLOCK: 2026-11-18 19:55:15

monitor() GOES TO THE * MONITOR
>>>
```

It goes to `>>>` whether or not a disk is in a drive. **It doesn't boot disks by itself**: Threadsnake reads the files on them when you `import` or `open()`. To boot a 5.25" disk, see [Booting a 5.25" disk](#boot-525).

With less than 512K of RAM, Threadsnake can't run. You see `THREADSNAKE NEEDS 512K` and the `*` prompt instead.

Next: [Two builds](#builds)

---

## Two builds, two ROM sizes {#builds}

Palimpsest is built two ways:

| Build | Size | Has |
|---|---|---|
| Full | 256 KB, banks $FC-$FF (as ROM 03) | the monitor, disk boot, demos and Threadsnake |
| Small | 128 KB, banks $FE-$FF (as ROM 01) | the monitor, disk boot and demos; no Threadsnake |

Honeycrisp always runs the **full** build when you leave the ROM unchosen. The small build is for a real ROM 01 board, whose socket takes 128 KB. On it, power on and the monitor's `Y` print `THREADSNAKE NEEDS A 256K ROM` and stay at the `*` prompt.

Next: [Getting to the monitor](#to-the-monitor)

---

## Getting to the monitor and back {#to-the-monitor}

From `>>>`, call `monitor()`. The prompt becomes `*`.

At `*`, type `Y` and Return to go back to Threadsnake. Your variables are still there:

```text
>>> x = 5
>>> monitor()
*Y
>>> x
5
```

If a running program calls `monitor()`, `Y` doesn't resume it. The program's frames unwind first, each `finally` block runs, and you land at `>>>`.

An agent's code (see [Pythia](80-pythia)) can't call `monitor()`, since the monitor needs the keyboard.

Next: [Typing at the prompt](#prompt)

---

## Typing at the `*` prompt {#prompt}

Type one command per line and press Return. Nothing happens until Return.

- **Delete** or **Left Arrow** rubs out the last character.
- Letters can be upper or lower case.
- Numbers are hex, with no `$`. An address is up to **six digits**: the bank, then the address in it. `300` is `$00:0300`; `E12000` is `$E1:2000`.
- A line the monitor doesn't understand does nothing. It doesn't print an error.
- `?` or `H` prints a short help.

The command letters (`I`, `K`, `S`, `T`, `P`, `Y`, `?`, `H`) count only as the **first** character of a line.

Next: [Command list](#commands)

---

## Command list {#commands}

| Type | Does |
|---|---|
| `300` | show bytes from `300` to the end of its row of 8 |
| `300.3FF` | dump a range; any key stops it |
| `300:A9 C1 60` | put bytes into memory |
| `:EA EA` | put more bytes where the last ones ended |
| `300G` | call the code at `300` |
| `I` | RAM size, ADB firmware, clock |
| `K` | the clock |
| `T` | play a tone |
| `S` | super hi-res demo; any key exits |
| `P` | boot the 5.25" disk in slot 6 |
| `Y` | back to Threadsnake's `>>>` |
| `?` or `H` | help |

Next: [Looking at memory](#examine)

---

## Looking at memory {#examine}

Type an address and Return. The monitor shows the bytes from there to the end of that 8-byte row, after the bank and address:

```text
*300
00/0300- A9 C1 20 ED FD 60 00 00
*FFFFFC
FF/FFFC- 00 D0 DA D7
```

Several addresses on one line, separated by spaces, show one after another.

Bank `$00` addresses read what the 65C816 sees there, language card and I/O included. Reading an I/O address (`$C000`-`$C0FF`) can change the hardware's state, as on a real machine.

Next: [Dumping a range](#dump)

---

## Dumping a range {#dump}

Type the start, a period and the end:

```text
*300.30F
00/0300- A9 C1 20 ED FD 60 00 00
00/0308- 00 00 00 00 00 00 00 00
```

Rows are 8 bytes. A long dump scrolls; press any key to stop it.

Both ends can be in any bank: `E12000.E1201F` dumps the start of the super hi-res screen.

Next: [Changing memory](#deposit)

---

## Changing memory {#deposit}

Type an address, a colon, then bytes separated by spaces:

```text
*300:A9 C1 20 ED FD
```

The bytes go in from `300` on. A line that starts with a colon carries on where the last one stopped:

```text
*:60
```

That put `60` at `$305`.

There is no undo, and no check: writing into Threadsnake's memory, the stack or the I/O page can crash the machine. See [Memory you can use](#free-memory).

Next: [Running code](#call)

---

## Running code {#call}

Type the address and `G`, **with no space between**:

```text
*300G
```

- In bank `$00`, the monitor calls it with `JSR`. End your code with `RTS` (`$60`).
- In any other bank, it calls with `JSL`. End with `RTL` (`$6B`).

The code runs in 6502 emulation mode. When it returns, the monitor prints a new line and the `*` prompt.

> Note: the built-in help writes this as `ADDR G`, with a space. Don't type the space: `300 G` first shows the row at `300`, then calls the address *after* that row (`$308`).

Next: [A first machine-code program](#first-program)

---

## A first machine-code program {#first-program}

This prints the letter A through COUT, then returns:

```text
*300:A9 C1 20 ED FD 60
*300G
A
*
```

The bytes are:
- `A9 C1`: `LDA #$C1`, the letter A with its high bit set, as COUT wants;
- `20 ED FD`: `JSR $FDED`, COUT;
- `60`: `RTS`, back to the monitor.

See the [entry points](#entry-points) for what else you can call.

Next: [Info and clock](#info)

---

## Info and clock {#info}

`I` prints the same lines as the banner:

```text
*I
RAM:   1152K
ADB:   FIRMWARE $05
CLOCK: 2026-11-18 19:55:16
```

- **RAM** counts the fast RAM it finds, in K.
- **ADB** is the keyboard microcontroller's firmware version.
- **CLOCK** reads the battery clock.

`K` prints only the clock:

```text
*K
2026-11-18 19:55:28
```

The clock runs on UTC, not your local time.

Next: [Tone and demo](#demos)

---

## Tone and demo {#demos}

`T` plays a short tone (about 440 Hz) on the Ensoniq sound chip. The same tone, then a fifth up, is the chime you hear at power on.

`S` shows a super hi-res demo: 16 palettes of colour gradients, in stripes, with the colours cycling every frame. Press any key to go back to the text screen and the `*` prompt.

For sound and graphics from Python, see [the iigs module](50-iigs).

Next: [Booting a 5.25" disk](#boot-525)

---

## Booting a 5.25" disk {#boot-525}

Put the disk in the 5.25" drive (slot 6, drive 1), go to the monitor, and type `P`:

```text
>>> monitor()
*P
```

`C600G` does the same: Palimpsest's slot 6 ROM is a Disk II-style boot. It reads track 0, sector 0 into `$0800` and jumps to `$0801`, as Apple's Disk II card does.

What runs is up to the disk. Software that only uses the monitor's [entry points](#entry-points) can work. Software that needs Applesoft, ProDOS 8 or Apple's ROM usually stops with `BRK AT` and an address.

With no disk in the drive, `P` waits for one. Press Reset to get out.

Next: [3.5" and hard disks](#other-disks)

---

## 3.5" and hard disks {#other-disks}

Palimpsest doesn't boot 3.5" disks or hard disks. Threadsnake reads and writes them instead, as ProDOS volumes:

- a disk in a 3.5" drive or on the SCSI card is a volume, `/NAME`;
- `import` and `open()` find files on it.

See [the iigs module](50-iigs) for files and disks.

To boot GS/OS, or anything else from a 3.5" or hard disk, choose Apple's ROM 01 or ROM 03; see [The Machine](20-machine).

Next: [Apple II entry points](#entry-points)

---

## Apple II entry points {#entry-points}

Palimpsest puts these routines at their usual addresses, so simple Apple II programs work. Call them in emulation mode.

| Address | Name | Does |
|---|---|---|
| `$FDED` | COUT | print the character in A (through CSW) |
| `$FDF0` | COUT1 | print A on the screen |
| `$FD8E` | CROUT | print a Return |
| `$FDDA` | PRBYTE | print A as two hex digits |
| `$FDE3` | PRHEX | print A's low four bits as one digit |
| `$FC58` | HOME | clear the window, cursor to its top |
| `$FC9C` | CLREOL | clear to the end of the line |
| `$FD0C` | RDKEY | wait for a key (through KSW) |
| `$FD1B` | KEYIN | read the keyboard |
| `$FD6A` | GETLN | read a line into `$0200`; X = its length |
| `$FB2F` | INIT | text mode, full window |
| `$FE89` / `$FE93` | SETKBD / SETVID | KSW / CSW back to the keyboard / screen |
| `$FF3A` | BELL | a tone |
| `$FF59`, `$FF69` | | the monitor |

Next: [Zero page](#zero-page)

---

## Zero page {#zero-page}

The routines use the Apple II's zero page locations:

| Address | Name | Holds |
|---|---|---|
| `$20`-`$23` | WNDLFT, WNDWDTH, WNDTOP, WNDBTM | the text window |
| `$24`, `$25` | CH, CV | the cursor's column and row |
| `$28`, `$29` | BASL, BASH | the cursor row's address |
| `$32` | INVFLG | normal or inverse text |
| `$33` | PROMPT | GETLN's prompt character |
| `$36`, `$37` | CSWL, CSWH | where COUT sends characters |
| `$38`, `$39` | KSWL, KSWH | where RDKEY reads keys |

Characters are Apple II style: high bit set (`$C1` is A). COUT handles Return (`$8D`), backspace (`$88`) and bell (`$87`).

The monitor itself uses `$E0`-`$FF` as scratch.

Next: [Memory you can use](#free-memory)

---

## Memory you can use {#free-memory}

Threadsnake lives in the same RAM as your code. These are safe to write:

- **bank `$00`, `$6000`-`$BFFF`**, for your own code and data;
- **the screens**: text page `$0400`-`$07FF`, hi-res `$2000`-`$5FFF`, super hi-res `$E1:2000`-`$E1:9FFF`.

Leave these alone, or Threadsnake crashes:

- zero page, `$0100`-`$03FF` and `$0800`-`$1FFF` (stacks, the input line, Threadsnake's registers);
- banks `$02` and up, below `$E0` (Threadsnake's program, names and heap);
- `$C000`-`$CFFF`, unless you mean to touch the hardware.

`$0300` is used by the examples here because it's short to type. It's fine at the monitor, but Threadsnake may use it: for real programs, use `$6000` on.

Next: [BRK and crashes](#brk)

---

## BRK and crashes {#brk}

When code hits a `BRK` instruction (`$00`), Palimpsest prints where and goes to the monitor:

```text
BRK AT 0308
*
```

The address is the `BRK`'s own. Memory that was never written holds zeros, so code that runs off its end usually stops this way.

An NMI, and a `BRK` or `COP` in native mode, land here too. Ordinary hardware interrupts are acknowledged and ignored.

From the monitor, `Y` goes back to Threadsnake, as it was if its memory survived. If it didn't, Threadsnake starts fresh.

Next: [Reset and self-test](#reset)

---

## Reset and self-test {#reset}

**Reset** (F12) restarts Palimpsest: the banner, the chime, then a fresh `>>>`. Threadsnake starts over, so your variables and imports are gone.

To stop a running Python program and keep your variables, press **Ctrl-C** instead.

Don't reset while a disk is being written: the block being written can be lost.

**Self-test** (F7, or Control-Command-Option-Reset) runs Apple's built-in tests on Apple's ROMs. Palimpsest has no self-test: on it, the chord is an ordinary Reset.

Back to [Contents](#contents)
