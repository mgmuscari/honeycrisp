# The Machine

What Honeycrisp emulates and how to use it: ROMs, GS/OS, board faults, monitors and sound, accelerators, the modem and the SCSI card.

---

## The Machine {#contents}

Honeycrisp is an Apple IIgs: the 1987-89 machine, with its 65C816, its Ensoniq sound chip and super hi-res graphics, built from the motherboard's schematic.

- [What's emulated](#emulated), [under the hood](#under-the-hood), [known gaps](#known-gaps)
- ROMs: [the choices](#roms), [getting Apple's](#getting-roms), [Palimpsest's two builds](#palimpsest-builds), [memory](#memory)
- [GS/OS](#gsos), [the self-test](#self-test), [the ADB ROM](#adb-rom)
- Board faults: [what they are](#board-faults), [the parts](#board-parts), [contacts](#contacts), [twins](#twins), [reading the self-test](#symptoms)
- [Monitors and tubes](#monitors), [CRT faults](#crt-faults), [sound](#sound), [audio faults](#audio-faults)
- Accelerators: [the ZipGS](#accelerators), [its switches](#accel-switches)
- The modem: [turning it on](#modem), [the web relay](#relay), [keeping places out](#refuse), [AT commands](#at-commands), [results and TLS](#at-results)
- Hard disks: [the SCSI card](#scsi), [images](#hd-images), [GS/OS on a hard disk](#gsos-hd)
- [The Pythia card](#pythia-card)

---

## What's Emulated {#emulated}

- **CPU:** the W65C816S, cycle by cycle, at the IIgs's 2.8 MHz fast speed and 1 MHz slow.
- **Memory:** the FPI's fast RAM and ROM, the Mega II's slow banks $E0 and $E1, shadowing, the language card and aux memory.
- **Video:** text, lo-res, hi-res and double modes, and the VGC's super hi-res (320 and 640, fill mode), with the border.
- **Sound:** the Ensoniq DOC with its 32 oscillators and 64K of wave RAM, and the speaker.
- **Disks:** the IWM with 5.25" and 3.5" drives, two of each.
- **Input:** the ADB keyboard and mouse, joystick paddles and buttons.
- **The rest:** the battery clock and its RAM, the Z8530 serial chip, VBL and other interrupts.
- **Cards:** an [accelerator](#accelerators), the [SCSI card](#scsi), the [Pythia card](#pythia-card), and the [modem](#modem) on the modem port.

---

## ROM Choices {#roms}

The machine needs a ROM. You have three:

| ROM | Size | Where from |
|---|---|---|
| **Palimpsest** | 256K | built in, nothing to get |
| Apple ROM 01 | 128K | your own dump |
| Apple ROM 03 | 256K | your own dump |

**Palimpsest** is Honeycrisp's own firmware, written from scratch. It starts at Threadsnake's `>>>` prompt and has a monitor and disk boot. It has no Applesoft BASIC and doesn't run GS/OS. See [Palimpsest](30-palimpsest).

**Apple's ROMs** run Apple's software: Applesoft, ProDOS, GS/OS and the self-test. With ROM 01, GS/OS 6.0.4 boots to the Finder and the IIgs Diagnostic 3.0 passes.

To choose: [ROMs on the web](10-desktop#roms), the launcher's ROM row, or `--rom FILE`.

---

## Getting Apple's ROM {#getting-roms}

Honeycrisp can't include Apple's ROMs or system software. Help > Where to Get ROMs and Software links to:

- [What is the Apple IIgs?](https://www.whatisthe2gs.apple2.org.za)
- [the Apple II Documentation Project mirrors](https://mirrors.apple2.org.za): ROM 01, Diagnostic 3.0
- [the Asimov archive mirror](https://mirrors.apple2.org.za/ftp.apple.asimov.net/): GS/OS 6.0.4 and software

ROM 01 is `Apple IIGS ROM 01 - 342-0077-B.bin`. A ROM read off the chip, with bank $FF first, loads too: either order works.

ROM 03 comes as two 128K halves. Join them, then choose the result:

```sh
cat r3_FC-FD.bin r3_FF-FE.bin > rom03.bin
```

---

## Palimpsest's Two Builds {#palimpsest-builds}

Palimpsest comes in two sizes:

- **256K** (the one built in): the monitor, disk boot and demos, and Threadsnake. It fills banks $FC to $FF, as ROM 03 does, so on real hardware it would need a ROM 03-style board.
- **128K**: the monitor, disk boot and demos, without Threadsnake, for a ROM 01 board. It says Threadsnake needs a 256K ROM.

Honeycrisp always runs the 256K build. The 128K build exists in the source (`rom::image_128k`); no menu or flag offers it.

---

## Memory {#memory}

The IIgs has 128K of fast RAM on the board, plus a memory card.

| Web Preferences | Launcher | Total |
|---|---|---|
| | 128K (no card) | 128K |
| 256K | | 256K |
| 1.1 MB (the default) | 1.125 MB | a 1 MB card |
| 4.1 MB | 4.125 MB | a 4 MB card |
| 8.1 MB | 8.125 MB | an 8 MB card |

On the command line, `--ram KB` counts the board's 128K: `--ram 1152` is the 1 MB card. A change takes effect at the next power on.

---

## GS/OS {#gsos}

GS/OS needs Apple's ROM 01 or ROM 03 and GS/OS's own disks (see [getting Apple's software](#getting-roms)).

1. Choose the ROM.
2. Put the 800K System.Disk image (`.po` or `.2mg`) in drive 1, and any other disk in drive 2.
3. Power on.

On the command line:

```sh
honeycrisp --rom rom01.bin --disk gsos604_System.Disk.po
```

GS/OS writes to its startup disk. On the web, [save a copy](10-desktop#saving) to keep its changes; in the launcher, choose how in [disk changes](10-desktop#launcher-changes).

To boot GS/OS from a hard disk, see [GS/OS on a hard disk](#gsos-hd).

---

## The Self-Test {#self-test}

Apple's ROMs carry a self-test: **Control-Open-Apple-Option-Reset**. In Honeycrisp, press **F7** (or Machine > Self-Test, or `--self-test` at launch) and it does the chord for you.

A healthy machine ends with "System Good". A fault shows "System Bad" and a code: the test number, then what failed. A [broken board](#board-faults) makes the self-test fail as the real one would; see [reading the self-test](#symptoms).

Test 09 needs the [ADB ROM](#adb-rom). Without it, the self-test stops at test 09 with `09000000`, even on a healthy board.

---

## The ADB ROM {#adb-rom}

The keyboard and mouse go through the ADB microcontroller, a chip with its own small ROM. Honeycrisp works without it. The ROM's self-test (test 09) reads that ROM back and checks its sum, so to pass, give Honeycrisp a dump:

- the file is `341s0345.bin` (3K, CRC32 48cd5779), from MAME's `apple2gs` set;
- a 4K dump works too;
- desktop: the launcher's **ADB micro ROM** row, or `--adb-rom FILE`.

With it, a healthy machine passes the whole self-test: "System Good". The web page has no way to load it yet.

---

## Board Faults {#board-faults}

You can break the board: cracked solder joints and failing parts, on the schematic's own nets. The machine then misbehaves the way a real one with that fault does: garbled screens, self-test codes, crashes, lost settings.

**On the web:** Machine > Board Faults..., or double-click the Board icon.

- **Stock** or **Broken**. Broken rolls a random board.
- **Roll Random**, **Import Twin...**, **Export Twin...**, and an optional name.
- **Show the faults:** off, you diagnose it yourself (the dialog says only how many and the seed).
- With it on, each fault has a part, its pin, a [contact](#contacts), a strength (0-2) and **Remove**; **Add Fault** adds one.

The board changes at the next power on.

**On the desktop:** the launcher's Board row, or `--board FILE` and `--board-random SEED`. The log names every fault at startup.

---

## The Parts {#board-parts}

| Part | What goes wrong |
|---|---|
| Slow RA | a slow-RAM address line: the screen repeats in blocks |
| Slow data pin | a bit of $E0 or $E1 echoes the bus |
| Slow DRAM RAS/CAS | a slow DRAM ignores writes and forgets |
| Fast RA | fast RAM aliases: crashes |
| Fast data pin | a bit of $00 or $01; $00 dies at power-on |
| Slot buffer bit | card traffic loses a bit |
| Mega II data bit | slow RAM loses a bit; video is spared |
| ROM address pin | checksum failure, or no boot |
| ROM data pin | usually no boot |
| VGC colour bit | a red, green or blue weight drops out |
| Clock battery | settings lost at every power on |

A broken line floats: it keeps the level the bus last drove, so a bad bit echoes the previous access.

---

## Contacts and Strength {#contacts}

How a joint lets go:

- **Thermal** (the default): holds when cold, opens as the board warms over a few minutes.
- **Flex:** opens in random bursts.
- **Open:** open all the time.
- **Resistive:** cracked but touching. Writes settle, but a read that changes the bit sometimes catches the old level.

**Strength** runs 0 to 2: 0 is off, 1 typical, 2 twice as ready to open. It doesn't matter for Open.

The nets are real; how they fail is an impression.

---

## Board Twins {#twins}

A **twin** is a board profile written down from a real machine, so the emulator misbehaves the way that machine does. It is a JSON file:

```text
{ "version": 1, "name": "Delphi",
  "notes": "what the real machine does",
  "faults": [ { "part": "mega2_data", "bit": 4,
                "strength": 1.0, "contact": "resistive" } ] }
```

Part names: `slow_ra`, `slow_data`, `slow_chip`, `fast_ra`, `fast_data`, `slot_data`, `mega2_data`, `rom_addr`, `rom_data`, `vgc_rgb`, `battery`.

Load one with File > Import Board Twin..., a drop on the Board icon, the launcher's Import twin..., or `--board FILE`. **Export Twin...** saves the board you made.

Delphi (`docs/twins/delphi.json` in the source) is a real IIgs: self-test `System Bad: 02E01000` with a clean screen.

---

## Reading the Self-Test {#symptoms}

Find your machine's screen, then try the faults it names. All with ROM 01.

| Self-test shows | Try |
|---|---|
| `02E01000`, screen clean | Mega II data bit 4, resistive |
| `02E01000`, message garbled | slow data pin bank $E0 D4, or Mega II bit 4, open |
| `02E10F00` | slow DRAM bank $E1, nibble 0 |
| `02E0FF00`, stray characters | slow RA |
| `02014000` | fast data pin bank $01 D6 |
| `01000000` | ROM address pin 16 |
| hangs, repeating pattern | fast RA |
| hangs, screen of `@` | fast data bank $00, or a ROM data pin |

`02 Eb mmmm` is test 02 (RAM), bank $Eb, and a mask with data bit n at $0100 shifted left n. Slot, colour and battery faults pass the self-test and show as card trouble, wrong colours and lost settings.

---

## Monitors and Tubes {#monitors}

The picture can look like the monitor you had. The machine's pixels are the same underneath; an agent always sees them clean.

| Monitor | |
|---|---|
| Clean pixels | no effect (the default) |
| RGB color | shadow mask |
| Trinitron | aperture grille |
| Composite color TV | slot mask |
| Green, Amber | monochrome |
| Paper-white | monochrome |

The **tube** ages: **New** (steady, converged), **Used** (slight fringing and wobble), **Worn** (misconverged, hum bar), **Failing** (fringes, jitter, rolling bar).

F10 steps the monitor and F9 the tube. See [monitor looks](10-desktop#looks).

---

## CRT Faults {#crt-faults}

Faults in the monitor itself, worked out from its circuit. Turn each on, with a strength 0 to 2, in Preferences > Picture Faults, the launcher's Faults row, or `--crt-faults`.

| Fault | Name |
|---|---|
| Failing power supply (hum, bloom) | `psu` |
| Dried video-amp caps (smear) | `smear` |
| Long cable (ghosting) | `ghost` |
| Loose connector pin (red drops out) | `pin` |
| RF interference (bars, snow) | `rf` |
| Bad tracking (torn band) | `tracking` |

They change only the picture you see.

---

## Sound {#sound}

The IIgs's sound is the Ensoniq DOC (ES5503): 32 oscillators playing from 64K of wave RAM, behind the Sound GLU. The old Apple II speaker clicks too. Honeycrisp plays both at 44.1 kHz.

- **On the web**, sound starts with Power On. If the browser won't play it, the machine runs on the clock with no sound, and the info bar says so.
- **Hard disks** make their own sound, seeks and spindle, mixed after the IIgs's: see [drive sound](10-desktop#prefs-2).
- **Faults:** [audio faults](#audio-faults) wear out the audio stage.

---

## Audio Faults {#audio-faults}

A worn audio stage, from the IIgs's own output filters. Preferences > Sound Faults, the launcher's Sound row, or `--audio-faults`.

| Fault | Name |
|---|---|
| Dried coupling cap (thin, no bass) | `bass` |
| Dried decoupling (video buzz, line whine) | `buzz` |
| Dried filter cap (muffled) | `muffle` |
| Noisy amp (hiss) | `hiss` |
| Oxidized jack (crackle) | `crackle` |
| Sagging rails (clipping) | `distort` |
| Line-rate sample and hold (aliasing) | `alias` |

Strength runs 0 to 2 (`alias`: 0 to 1).

---

## Accelerators {#accelerators}

An accelerator card runs the 65C816 faster than the IIgs's 2.8 MHz, from a cache. Honeycrisp has the ZipGS family:

| Model | Cache | DMA |
|---|---|---|
| ZipChip GS (1500) | 8K | with the 1501 DMA kit |
| ZipChip GS Plus (1525) | 16K | yes |
| ZipGSX (1600) | 8, 16, 32 or 64K | yes |

Clocks: 7, 8 (the default), 10, 12, 14 or 16 MHz.

- **Web:** Preferences > Accelerator: None or a model, then its clock, cache, DMA kit and [switches](#accel-switches).
- **Launcher:** the Accelerator row.
- **Command line:** `--accel MODEL[:MHZ[:CACHE_KB[:SWITCHES]]]`, MODEL `zipgs`, `zipplus` or `zipgsx` (or `zip`). Here MHz may be 1 to 20. Example: `--accel zipgsx:16:64:nocounter`.

The card goes in at the next power on. The info bar names it.

---

## Accelerator Switches {#accel-switches}

The card's DIP switches, as shipped unless you change them. Each slows the card to 1 MHz for a while, so timing-sensitive things work.

| Switch | Shipped | Flag to change |
|---|---|---|
| Language-card cache | on | `nolc` |
| Paddle delay | on | `nopaddle` |
| AppleTalk delay | off | `ext` |
| Counter delay | on | `nocounter` |
| CPS follow | on | `nocps` |
| Speaker delay | on | `nospeaker` |
| Slot 2, 6 delays | on | `noslot2`, `noslot6` |
| Slot 1, 3, 4, 5, 7 delays | off | `slot1` ... |

CPS follow runs at the motherboard's speed whenever the IIgs is slow (Control Panel Normal, a 5.25" drive on). On the command line, add `dma` to fit the 1500's DMA kit.

---

## The Modem {#modem}

A Hayes modem on the IIgs's modem port. The "phone number" is a host and port, and it dials over TCP; it also does TLS for the guest, so programs can reach HTTPS. It only dials out.

It is **off** until you turn it on:

- **Web:** Machine > Modem..., tick "Modem on the modem port", Save. It's for this visit only; the page never saves it.
- **Launcher:** the Network row. **Command line:** `--modem`.

Once on, programs on the machine, an agent's included, can reach this computer, your LAN and your tailnet as well as the internet. Every call is logged with the address it reached: the Modem Log (web), the emulator's output (desktop).

From Threadsnake, the library disk's `socket`, `ssl` and `http` use it: see [Networking](70-network).

---

## The Web Relay {#relay}

A web page can't open TCP, so on the web plain and `tls://` calls go through **honeycrisp-relay**, run on your own computer. `https://` (fetch mode) and `wss://` calls don't need it.

1. Start it: the launcher's **Web relay** panel, **Start relay**; or run `honeycrisp-relay`. It listens on `ws://127.0.0.1:6502`, the page's default.
2. Copy its token: **Copy token**, or `honeycrisp-relay --print-token`.
3. In Machine > Modem..., paste the token. Change **Relay** only for another relay.
4. Click **Test Relay**. The browser may ask to let the page reach this computer: allow it. The page says if the browser blocks it, no relay is running, or the token is wrong.

The page keeps the token for this visit only. A relay anywhere but this computer needs `--cert`, `--key` and an `--allow host:port,...` list.

---

## Keeping Places Out {#refuse}

**Refuse** lists addresses the modem must never dial: `ip[/prefix][:port]`, comma-separated. For example `100.64.0.0/10` keeps it off a Tailscale tailnet.

- The list matches the resolved address, not a name. To keep it off this computer, list both `127.0.0.1` and `::1`.
- Empty means anything reachable.
- Web: the Refuse field in Machine > Modem... (this visit only). Launcher: Refuse, under Network. Command line: `--modem-deny`.

**Pinning a certificate:** for a server with a self-signed certificate, Machine > Modem... > Pin a certificate takes a host and the PEM; `tls://` calls to that host then trust exactly it, until power off. Command line: `--modem-pin HOST=cert.pem`.

The Modem window also lists this visit's calls.

---

## AT Commands {#at-commands}

| Command | Does |
|---|---|
| `ATDT host[:port]` | dial over TCP (port 23 by default) |
| `ATDT tls://host[:port]` | dial with TLS (port 443); `,0` skips the certificate check, logged |
| `ATDT https://host[:port]` | one HTTP request a call, no relay needed |
| `ATDT wss://...` | (web) a WebSocket service |
| `AT+TLS=host[,0]` | upgrade the call that's up to TLS |
| `ATH`, `ATO`, `+++` | hang up, back online, escape |
| `ATZ`, `AT&F` | defaults |
| `ATE`, `ATV`, `ATQ` | echo, verbose or numeric, quiet |
| `ATI` | identity, and why the last call failed |
| `ATSn=v`, `ATSn?` | S0 to S12; S7 is the carrier wait |
| `AT&C`, `AT&D0`-`3` | DCD follows carrier; what dropping DTR does |
| `ATNET1` | the telnet filter, for BBSes |

`ATD"host:port"` and `ATDP` work too. Next: [results and TLS](#at-results).

---

## Results and TLS {#at-results}

The modem answers **OK**, **CONNECT n** (the serial rate), **NO CARRIER**, **ERROR**, **BUSY** (refused) or **NO ANSWER** (S7 ran out). `ATA` is ERROR: it only dials out. A machine reset hangs it up.

**TLS:** Honeycrisp does the handshake and checks the certificate against the usual roots (or a [pinned one](#refuse)). The plaintext exists only between the guest and Honeycrisp; the network and the relay carry ciphertext. A plain `ATDT host:port` call is plaintext all the way.

**Fetch mode** (`https://`): the guest writes one HTTP/1.1 request and reads back the status, headers and body, then NO CARRIER. On the web the browser makes the request, so the site must allow web pages (CORS). Bodies are capped at 64 KB up and 1 MB down.

---

## The SCSI Card {#scsi}

Honeycrisp has Apple's own **Apple II SCSI Card** (rev C), in slot 7 by default, where the boot scan finds it first. It holds up to seven hard disks, SCSI IDs 0 to 6; the card is ID 7.

- **The card's ROM** is Apple's 341-0437-A (16K). You supply it: File > Choose SCSI ROM... (web), the launcher's Card ROM, or `--scsi-rom` (default `roms/341-0437-A.bin`).
- **The card goes in only with a hard disk.** No disk, no card.
- **A disk changes only with the power off.**
- **Who can use it:** ProDOS 8 and Palimpsest need nothing; Apple's ROM boots from it. Palimpsest's Threadsnake sees each ProDOS partition as a volume.

How to attach disks: [web](10-desktop#hard-disks), launcher (Hard disks row), [command line](10-desktop#cli-disks). Next: [images](#hd-images).

---

## Hard-Disk Images {#hd-images}

| Image | What it is |
|---|---|
| `.hda`, `.img` | a whole partitioned disk (Apple Partition Map), used as is |
| `.hdv`, `.po`, `.2mg` | one ProDOS volume, up to 32 MB, wrapped in a partition map |

A wrapped volume is saved back as it came: an `.hdv` attached is an `.hdv` saved. A file with no partition map and no ProDOS volume goes on as a raw disk.

**New blank hard disks:** 20 MB, 40 MB (as the Apple Hard Disk 40SC), 80 MB (as the 80SC) or 160 MB, split into ProDOS volumes of at most 32 MB each.

Palimpsest reads ProDOS partitions only; GS/OS can use HFS ones too.

---

## GS/OS on a Hard Disk {#gsos-hd}

GS/OS needs **Apple's SCSI drivers** for this card, as a real IIgs does. Without them it stops with "SCSI device requires a driver". Honeycrisp doesn't include them.

1. Get Apple's SCSI Card Utilities disk (it has SCSIHD.Driver and an Installer script).
2. Boot GS/OS from floppy, with Apple's ROM.
3. Put **SCSI.Manager** (from SystemTools1) and **SCSIHD.Driver** in `SYSTEM/DRIVERS` on the startup disk, or use the Installer's SCSI HD Driver script.
4. GS/OS can then initialize, mount and boot from the hard disk.

ProDOS 8 needs none of this: ROM 01's slot scan boots it from the hard disk.

---

## The Pythia Card {#pythia-card}

Pythia is an AI card in slot 4: a model you choose operates the machine toward a goal you give it, on Palimpsest's Threadsnake or on Applesoft. KILL (F5) stops it at once.

The card goes in at power on once Pythia is set up. See [Pythia](80-pythia).

---

## Under the Hood {#under-the-hood}

Honeycrisp is written from the IIgs's 8-sheet motherboard schematic and the datasheets of its stock parts: the W65C816S, the Z8530 and the ES5503. No other emulator's source was read.

- Inside Apple's custom chips (the FPI, Mega II, VGC and GLUs), the schematic can't speak. Behaviour there comes from general IIgs knowledge and is marked in the code.
- Timing runs on the 14 MHz master clock: fast cycles, 1 MHz cycles synchronised to the Mega II, DRAM refresh from the RAM's datasheet.
- The CPU passes all 5.12 million SingleStepTests vectors.
- One core runs the desktop app and, built to WebAssembly, the web page.
- Palimpsest, the built-in ROM, is assembled at startup by Honeycrisp's own 65C816 assembler.

---

## Known Gaps {#known-gaps}

- **MouseText** characters show as a placeholder block; the text font is a stand-in, since the real one is inside the Mega II.
- **The clock** runs on UTC, not your local time.
- **The ADB microcontroller** is modelled by its commands, not as a running chip; its ROM is only read back for the self-test.
- **The web page** can't load the ADB ROM, and has no gamepad support.
- **Accelerators:** the ZipGS family only.
- **Cards:** the Apple II SCSI Card only; Palimpsest reads ProDOS partitions only.
- **Serial:** the self-test's external loopback test needs a cable Honeycrisp doesn't provide.
- **ROM 03** runs, but the board stays ROM 01's apart from what ROM 03 needs to shadow text page 2.
