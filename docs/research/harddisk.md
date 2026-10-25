# Hard-disk storage for the IIgs: research for Honeycrisp

2026-10-24. Research only: no code changed. No emulator source was read. The one emulator
documentation page cited (MAME wiki) is marked **[LAST RESORT]**.

Tags: **[DOC]** stated in a primary or vendor document at the cited URL. **[INF]** my own
inference, labelled as such. **[HC]** observed in Honeycrisp's code at the cited path.

---

## 0. Answer first

**Recommended first target: the CFFA v2.0 (Rich Dreher's CompactFlash/IDE card).** It is
the only IIgs hard-disk path where every layer is published by its designer:

- the board logic itself (AHDL source for the CPLD, printed in the manual)
- the firmware source (full ca65 listing with hex bytes, printed in the manual)
- the register map
- the EEPROM layout
- the partition layout

The device behind it speaks ATA "True IDE" with the CF card hard-wired as master. That is a
public standard. The card has no DMA, no IRQ and no on-card RAM, and it fits Honeycrisp's
existing `SlotCard` trait with no new bus features. GS/OS needs no vendor driver: its
generated driver uses the card's SmartPort entry. So a v2.0 CFFA in slot 7 exercises
ProDOS 8 block-device discovery, SmartPort extended calls, and GS/OS's generated driver,
all from a real ROM image and with no guesswork.

**Second target: Apple II SCSI Card rev C (341-0437-A).** It is Apple's own card, and
Apple's own GS/OS drivers (SCSI.Manager, SCSIHD.Driver) and Apple Partition Map tools
drive it. These are documented by Apple's *SCSI Card Technical Reference* plus the public
NCR 5380 manual, and the ROM has been dumped and disassembled. It costs more: you need a
5380, a SCSI disk target, Apple Partition Map images, and an unanswered question about how
IIgs pseudo-DMA works. The High-Speed SCSI card and the RamFAST need DMA *reads*, and
Honeycrisp's DMA path is write-only today. They also lack public register documentation.

**A different path that needs no card:** a SmartPort-bus hard disk on the disk port, the
way a Floppy Emu or UniDisk works. It is driven by the IIgs ROM's own slot-5 SmartPort
firmware, and the protocol is specified in Apple's *IIgs Firmware Reference*, ch. 7. It is
worth doing later because it uses the machine's own ROM. It would, however, extend the IWM
model to a new handshake, which is riskier than a self-contained card.

---

## 1. The software contract (shared by all cards)

- **ProDOS block-device signature [DOC].** `$Cn01=$20`, `$Cn03=$00`, `$Cn05=$03`. Then:
  - `$CnFF=$00` means a Disk II.
  - `$CnFF=$FF` means a 13-sector card, which ProDOS does not support.
  - Any other `$CnFF` value means a ProDOS block device.
  - `$CnFE` holds the flags (P8 Technical Reference §6.3.1).
  - `$Cn07=$00` means SmartPort.

  Source: [ProDOS 8 TN #21](https://prodos8.com/docs/technote/21/).
- **Two units per slot [DOC].** ProDOS 8 gives each slot two units. For a SmartPort
  interface in slot 5 with more than two devices, it mirrors devices 3–4 into slot 2's
  table entries, unless a real device occupies slot 2
  ([P8 TN #20](https://prodos8.com/docs/technote/20/)). Vendors patched ProDOS to get more:
  the Vulcan ships a patched P8 for 3–4 partitions (Vulcan IIgs manual, §"Two Drive
  Devices per Slot"). A ProDOS system has at most 8 drive devices in total (same manual).
- **SmartPort [DOC].** The standard calls are Status, ReadBlock, WriteBlock, Format,
  Control, Init, Open, Close, Read and Write (`$00`–`$09`); the Apple SCSI Card Technical
  Reference, ch. 3, defines each one for the SCSI card. The extended calls are `$40`–`$49`,
  with 3-byte block numbers and 4-byte buffer pointers. The IIgs firmware also hosts the
  built-in slot-5 SmartPort
  ([IIgs Firmware Reference beta draft](https://www.brutaldeluxe.fr/documentation/cortland/v2_01_AppleIIGSFirmwareReferenceManual.pdf);
  the extended-call list is also summarised
  [here](https://github.com/Bad-Mango-Solutions/back-pocket-basic/blob/main/specs/os/SmartPort%20Specification.md),
  a secondary source).
- **Device types [DOC].** These come back in the Status `$03` DIB: `$02` ProFile-type hard
  disk, `$03` generic SCSI, `$04` ROM disk, `$05` SCSI CD-ROM, `$07` SCSI hard disk
  ([SmartPort TN #4](https://prodos8.com/docs/technote/smartport/04/)).
- **Volume size [DOC].** A ProDOS volume is at most 32 MB (65,535 blocks of 512 bytes).
  Larger disks must be partitioned, or the extra space goes to HFS under GS/OS. Sources:
  the Apple HS SCSI owner's guide ("maximum size of a partition is 32 megabytes, because
  that's the maximum size ProDOS can handle"), and the RamFAST Rev D manual.
- **GS/OS drivers [DOC].** GS/OS falls back to a *generated driver*, which calls the
  card's ROM through SmartPort. Native drivers are faster:
  - Apple: SCSI.Manager + SCSIHD.Driver, installed by the "SCSI.Hard.Disk" installer
    script.
  - Vendors: RamFAST.Driver, VULCAN, MicroDrive's driver, and COMPACTFLASH (CFFA v1.2
    firmware only).

  The *GS/OS Device Driver Reference* (APDA) covers the SCSI driver and generated drivers
  ([GS/OS Internals PDF](https://www.brutaldeluxe.fr/documentation/gsos/Apple_IIgs_GSOS_internals_v1.pdf);
  [CSA2 HD/SCSI FAQ](https://gswv.apple2.org.za/a2zine/faqs/Csa2HDNSCSI.html)). For the
  CFFA3000, "There is no need or use for a GS/OS loaded driver … The standard 'generated
  driver' discovers the CFFA3000's block devices and uses Extended SmartPort calls"
  ([CFFA3000 Reference Manual v1.0](https://mirrors.apple2.org.za/ftp.apple.asimov.net/documentation/hardware/storage/disks/CFFA3000_ReferenceManual_v1.0.pdf)).

---

## 2. The cards

### 2.1 Apple II SCSI Card, revs A/B/C (1986–88)

Primary source: *Apple II SCSI Card Technical Reference* (A2G0029, Apple 1988),
[PDF on asimov](https://www.apple.asimov.net/documentation/hardware/storage/disks/).

**Form [DOC].** A slot card built around an **NCR 5380**. It does not do true DMA; it
transfers in "pseudo-DMA (PDMA) mode". It has 8 KB of static RAM and 16 KB of UV-EPROM.

**Memory map [DOC].**
- The RAM is banked as eight 1 KB banks at **`$C800–$CBFF`**.
- The ROM is banked as sixteen 1 KB banks at **`$CC00–$CFFF`**.
- The lowest 256 bytes of ROM appear at `$Cn00–$CnFF`.
- The bank register is **`$C0nA`** (n = slot + 8): RAM bank in the high bits, ROM bank in
  the low bits.

**Device-select map [DOC], from Table 2-1.**

| Address | Function |
|---|---|
| `$C0n0` | 5380 current data (read) / output data (write) |
| `$C0n1` | initiator command |
| `$C0n2` | mode |
| `$C0n3` | target command |
| `$C0n4` | bus status (read) / select enable (write) |
| `$C0n5` | bus and status |
| `$C0n6` | input data |
| `$C0n7` | reset parity/interrupts |
| `$C0n8` | PDMA/DACK |
| `$C0n9` | SCSI ID switch |
| `$C0nA` | bank select |
| `$C0nB` | reset 5380 |
| `$C0nD` | PDMA mode enable |
| `$C0nE` | DRQ status on D7 |

**Firmware [DOC].**
- Entry points: ProDOS block driver and SmartPort.
- Tables in card RAM: SDATs at `$C831` (17 bytes each) and DIBTABs at `$C931` (27 bytes
  each).
- The rev C ROM version is `$0002`.
- Transfer modes are chosen by reading `$C804`: IIe PDMA, **IIgs PDMA**, PIO, or LongData.
- Appendix B documents the ROM's internal SCSI routines.

**Partitioning [DOC].** Appendix A describes the **Apple Partition Map** format:
- Block 0 holds the Driver Descriptor Map, signature `$4552` ("ER").
- From block 1, the Device Partition Map holds one Partition Descriptor Map per block,
  each with signature `$504D` ("PM") and fields for start, size, name, type, data
  start/size and status.

This is the same on-disk format Macs use. The Apple utility is HD SC Partition. ProDOS
units are assigned from the highest SCSI ID down, one per ProDOS partition.

**ROMs [DOC].** Rev A is 341-0112-A, rev B is 341-0112-B, rev C is 341-0437-A
([Apple II common ROM numbers](https://www.apple.asimov.net/documentation/hardware/misc/Apple%20II%20Common%20ROM%20Numbers.txt)).

**Dump and schematic.**
- The rev C ROM binary and a commented, re-assemblable disassembly are at
  [gorlik/a2scsi-rom](https://github.com/gorlik/a2scsi-rom). That is a disassembly of the
  real card ROM, not emulator code. No license is stated.
- GGLabs sells a re-engineered rev C clone (A2SCSI) and published its schematic
  ([schematic PDF](https://gglabs.us/sites/gglabs.us/files/a2scsi-A00_sch.pdf),
  [product page](https://gglabs.us/node/2326)).

**5380 datasheet [DOC].** Public:
[NCR 5380/53C80 Design Manual (SP-1051, Mar 86)](https://www.bitsavers.org/components/ncr_symbios/scsi/5380/SP-1051_NCR_5380-53C80_SCSI_Interface_Chip_Design_Manual_Mar86.pdf).

**What would be inferred.**
- How "IIgs PDMA" handshakes on the IIgs bus. The manual says only that it is used "when
  the necessary handshaking is supported by hardware". [INF] The GGLabs schematic plus the
  ROM's PDMA loop should settle it.
- The SCSI *target* (the disk) behaviour, which comes from the SCSI-1/CCS standard, not
  from this card.

### 2.2 Apple II High-Speed SCSI Card (1990, A0220LL/A, "Sandwich II")

- **[DOC]** It uses DMA. Peak throughput is **1 MB/s on the IIgs and 511 KB/s on the IIe**
  ([Apple product sheet, 1990](https://www.apple.asimov.net/documentation/hardware/storage/disks/Apple_II_High-Speed_SCSI.pdf)).
- **[DOC]** It has an on-board terminator. DIP switch 1 turns DMA on or off, and switches
  2–4 set the host SCSI ID. The utilities are HD SC Setup, SCSI Verify, HD SC Partition
  and Backup, plus an Installer for the GS/OS SCSI drivers. Source: the Owner's Guide (a
  scanned PDF, which I OCR'd), in the asimov directory above.
- Secondary sources say the controller is an NCR 53C80 with a separate DMA controller
  ([Apple fandom wiki](https://apple.fandom.com/wiki/Apple_II_High-Speed_SCSI_Card), via
  search snippet; the page returned 402).
- **[LAST RESORT]** The ROM part number 341-0803 appears only on the
  [MAME wiki ASICs page](https://wiki.mamedev.org/index.php/Driver:Mac_68K:Tech_Info:ASICs)
  (in search results; not opened).
- **Gap:** I found no Apple technical reference, register map or schematic for this card.
  Its DMA engine, bank layout and ROM size are undocumented in public primary sources.

### 2.3 RamFAST/SCSI (CV Technologies, later Sequential Systems; revs A–D)

- **[DOC]**
  - It has an on-board processor running at 10 MHz.
  - It caches in 256 KB of DRAM, upgradable to 1 MB on rev D with two 1M×4 TC514400 parts.
  - It transfers by DMA, has a "ROM disk" holding RamFAST.Driver and RamFAST.System, and
    claims true 1:1 interleave.
  - The DIP switches cover DMA compatibility and the motherboard RAM type (256K vs 1 MB
    DMA-safe).
  - The ROM cannot format HFS, so a partition larger than 32 MB gets formatted HFS from
    GS/OS.
  - Firmware 3.01f is the last version; 3.01e has a restore bug that destroys partition
    maps.

  Sources: the
  [RamFAST 1.05 manual (CVT)](https://www.apple.asimov.net/documentation/hardware/storage/disks/)
  and the RamFAST Rev D Owner's Manual (same directory); the
  [CSA2 FAQ](https://gswv.apple2.org.za/a2zine/faqs/Csa2HDNSCSI.html).
- Secondary: the CPU is a Hitachi HD64180 (CVT) or a Zilog Z180 (Sequential)
  ([Apple fandom wiki](https://apple.fandom.com/wiki/Apple_II_SCSI_Card), via snippet).
- **Gap (large):** neither the host-side register interface nor the on-card CPU firmware
  is documented. An honest model needs both ROMs (the 65xx-side ROM and the Z180 code), a
  Z180 core, and the board's DRAM/DMA glue. None of those are documented. This is the
  worst candidate under the project's rules.

### 2.4 Vulcan / Vulcan Gold (Applied Engineering; "Applied Ingenuity" later)

- **[DOC]**
  - It is an internal IDE drive with a replacement 70 W power supply, a slot card and a
    native GS/OS driver (`VULCAN`).
  - Its Partition Manager supports ProDOS, DOS 3.3, Pascal and CP/M partitions. ProDOS
    allows 32 MB per partition; extra space shifts to the next partition.
  - It needs a patched ProDOS for 3–4 active partitions, which suggests it is not
    SmartPort-mirrored [INF].
  - The Vulcan CDA sets the boot partition and write protection.

  Source: the *Vulcan IIgs User's Manual v1.3* (scan, OCR'd), asimov directory above. The
  Gold uses ROM 2.0, is IIgs-only and supports up to 16 partitions with 4 active
  ([search snippets of AE archive](https://ae.applearchives.com/all_apple_iis/vulcan/)).
- **Gap:** the register map, the partition-table format, the ROM terms and the schematic
  are all undocumented. Forum posts say the firmware is picky about C/H/S geometry.

### 2.5 CFFA v1.x / v2.0 (Rich Dreher, 2002–2008): **recommended**

Primary source: the
[CFFA Manual v2.11](https://dreher.net/projects/CFforAppleII/downloads/CFFA_Manual_2.11.pdf)
and the [project page](https://dreher.net/print.php?s=projects/CFforAppleII).

**Parts [DOC].**
- Atmel ATF1502AS CPLD (an Altera EPM7032S equivalent).
- AT28C64 8 KB EEPROM, holding two 4 KB firmware images selected by jumper JP3, with a
  200 µs write cycle.
- 74HCT373 latches and 74HCT245 buffers.
- A CF socket hard-wired to **True IDE, master**, plus a 40-pin IDE header (Dev1).
- No DMA, no IRQ and no RAM. The manual says the partition scheme is static *because*
  there is no RAM.

**Logic [DOC].** The manual prints the complete **AHDL source for CPLD v2.1** (Listing 1).
That is the card's logic itself, and better than a schematic for cycle behaviour.

**EEPROM map [DOC].**
- The EEPROM covers `$C000–$CFFF` with a separate 256-byte image per slot at `$Cn00`. It
  is never enabled at `$C000–$C0FF`.
- `$C800–$CFFF` is the expansion ROM.
- **`$CFEF` releases the window as well as `$CFFF`**, because A4 does not reach the CPLD.
- Bytes `$C800–$C81F` hold the configuration: partition counts, boot device and partition,
  timeouts, and 24-bit block offsets per device. They are writable only between the
  `$C0n3` (enable) and `$C0n4` (disable) soft switches, with the WP jumper off.

**Register map [DOC], from Table 9.**

| Address | Function |
|---|---|
| `$C0n0` | ATADataHigh: 16-to-8 latch. Read *after* `$C0n8`; write *before* `$C0n8` |
| `$C0n1` | SetCSMask: blocks CS0 during writes (a CF TrueIDE bug workaround) |
| `$C0n2` | ClearCSMask |
| `$C0n6` | DevCtrl (write) / AltStatus (read) |
| `$C0n8` | ATADataLow |
| `$C0n9` | Error |
| `$C0nA` | SectorCount |
| `$C0nB` | Sector / LBA 0–7 |
| `$C0nC` | LBA 8–15 |
| `$C0nD` | LBA 16–23 |
| `$C0nE` | Head: LBA 24–27 plus mode |
| `$C0nF` | Command (write) / Status (read) |

**Firmware [DOC].** The complete **v2.0 listing (65C02 build), with addresses and code
bytes**, is Appendix 1. Its authors are Chris Schumann, Rich Dreher and Dave Lyons. Each
`$Cn00` page carries the signature `A9 20 A2 00 …`. The 65C02 build sets `$Cn07=$00`
(SmartPort) in every slot; the 6502 build enables SmartPort only in slot 5. It implements
standard and extended SmartPort calls, uses ATA IDENTIFY (`$EC`), and includes a boot-time
configuration menu.

**Partitions [DOC].**
- They are static 32 MB slices: partition *k* starts at block `k × 65536` (+ the
  device's BlockOffset), and ProDOS wastes one block of each.
- There are 1–13 partitions in total across Dev0 and Dev1, user-configured.
- The boot device's partitions are mapped first.

**GS/OS [DOC].** The built-in generated driver works with no install. Dave Lyons's
COMPACTFLASH driver works only with v1.2 firmware ("will not load when it detects version
2.0"). With that driver, GS/OS sees one or two extra HFS partitions beyond the fourth.

**Terms [DOC].** The project page says the AHDL/TDF logic, JPEG schematics and firmware
source are posted for the community. **No explicit licence** is stated. The manual itself
prints the complete logic and firmware.

**Timing [DOC].** v2.0 firmware is "approximately 25% faster" than v1.x, and the Lyons
driver is "comparable" to DMA SCSI cards. I found no period KB/s measurement.

### 2.6 CFFA3000 (Dreher, 2010s)

- **[DOC]**
  - It has an AVR microcontroller, a CPLD, SRAM and a USB host.
  - It reads `.po`, `.hdv`, `.2mg` and `.dsk` *image files* from FAT16/32 on CF or USB.
  - It offers up to 13 SmartPort devices plus 2 virtual Disk II drives; the Disk II appears
    in a second "virtual slot".
  - The old-style static partitions remain available.
  - Firmware ships as `CFFA.bin` (AVR) and `CFFA.xsv` (CPLD).
  - GS/OS uses the generated driver with extended SmartPort calls.

  Source:
  [CFFA3000 Reference Manual v1.0](https://mirrors.apple2.org.za/ftp.apple.asimov.net/documentation/hardware/storage/disks/CFFA3000_ReferenceManual_v1.0.pdf)
  and [v1.3](https://www.applefritter.com/files/2021/06/16/CFFA3000_ReferenceManual_v1.3_1.pdf).
- **Gap:** the AVR firmware and CPLD logic are binaries only, and the protocol between the
  Apple side and the AVR is unpublished. A model could only be behavioural (invented
  internals). Not a fit.

### 2.7 MicroDrive / MicroDrive Turbo (Joachim Lange, 1996–2006; ReactiveMicro)

- **[DOC]**
  - It is an IDE card with **DMA** ("the only IDE controller that supports DMA") and two
    IDE devices.
  - It supports up to 16 partitions (8+8), with a GS/OS driver that has caching support.
  - The Turbo has an EPROM; the IIe and IIgs firmware are separate parts.
  - It boots any of the first 16 partitions with keys 1–9 and A–F.
  - **Timing target:** "boot a minimum GS/OS System (6.0x) in twelve seconds, with
    accelerator in nine seconds."

  Sources: the
  [MicroDrive/Turbo manual](https://www.whatisthe2gs.apple2.org.za/files/MicroDriveIDETurbo/Manual/MicroDrive_Turbo-Manual.pdf)
  and the 2015 Additional Notes (asimov directory above). Asimov also holds
  `MicroDrive IIgs Volume Images.po.hdv.zip`.
- **Gap:** no published schematic, register map or firmware source. It is a closed design.

### 2.8 BOOTI (CT6502 / MacEffects)

- **[DOC, vendor page]** A USB hard-disk emulator card that mounts up to 8 images, with
  SmartPort mode on the enhanced IIe and IIgs. Under GS/OS, HFS or ISO volumes can be up
  to 8 GB. The EEPROM is reflashed from USB.
  ([CT6502](https://ct6502.org/product/apple-ii-booti/)).
- **Gap:** closed firmware, no register documentation.

### 2.9 SmartPort-bus disks on the disk port (UniDisk-era protocol; Floppy Emu; SmartportCFA)

- **[DOC]** These are driven by the IIgs's **built-in** slot-5 SmartPort firmware over the
  19-pin disk port. The bus handshake is in the *IIgs Firmware Reference*, ch. 7, and the
  DIB is in the IIc *Programmer's Guide to the 3.5 ROM*
  ([BMOW write-up](https://www.bigmessowires.com/2015/06/11/apple-ii-hard-disk-emulation/)).
- **[DOC]** Floppy Emu emulates up to 4 SmartPort hard disks: up to 32 MB as ProDOS, up to
  2 GB as HFS. It accepts `.po`; "HDV files also work if renamed to PO"
  ([Floppy Emu](https://www.bigmessowires.com/floppy-emu/)). BMOW notes that GS/OS issues
  many more Status and DIB calls than P8 does.
- [INF] No Apple SmartPort *hard disk* product was found. The protocol is Apple's, and the
  devices are third-party or modern.

### 2.10 SCSI2SD / BlueSCSI / ZuluSCSI on the IIgs

- **[DOC]** BlueSCSI is listed as compatible with the RamFAST rev C/D and the Apple
  Hi-Speed SCSI card on the IIgs
  ([BlueSCSI compatibility](https://bluescsi.com/docs/Compatibility)). BlueGS, an internal
  BlueSCSI, has been tested with the Apple rev C, the High-Speed and the RamFAST
  ([xunker/blue-gs](https://github.com/xunker/blue-gs)). Images are raw whole-disk files
  (`HDx.hda`, `.img`) with an **Apple Partition Map**
  ([BlueSCSI images](https://bluescsi.com/docs/BlueSCSI-Images)).
- These are SCSI *targets*. In Honeycrisp they become the disk-image side of whichever SCSI
  card you emulate.

---

## 3. Can it be built from schematic + datasheet + real ROM?

| Path | Logic / schematic | Controller datasheet | Card register map | Firmware | Verdict |
|---|---|---|---|---|---|
| **CFFA v2.0** | **AHDL source in manual; JPEG schematic on site** | ATA/CF (public std) | **Manual, Table 9** | **Full source listing; binaries on dreher.net** | **Fully from primary sources** |
| Apple SCSI rev C | GGLabs RE clone schematic | **NCR 5380 manual** | **Apple Tech Ref, Table 2-1** | **341-0437-A dumped and disassembled** | Buildable; IIgs PDMA handshake to infer; SCSI target from SCSI-1 spec |
| Apple HS SCSI | none found | 53C80 (public) | none found | 341-0803 part number only on emulator wiki | Needs inference about the DMA engine |
| RamFAST | none | Z180 public; board not | none | two ROMs, no docs | Not feasible honestly |
| Vulcan | none | IDE std | none | ROM 2.0 exists; no docs | Inference-heavy |
| MicroDrive/Turbo | none | IDE std | none | closed | Inference-heavy |
| CFFA3000 / BOOTI | closed | n/a | none | closed binaries | Behavioural only |
| SmartPort bus HD | IIgs schematic (already modelled) | IWM (already modelled) | n/a | **IIgs ROM's own SmartPort**; protocol in Firmware Ref ch. 7 | Buildable from Apple docs; no card needed |

---

## 4. Image formats and how each maps

- **`.hdv` / `.po` (raw ProDOS-order, 512-byte blocks, ≤ 65,535 blocks)**
  - CFFA: one image per partition slot *k*. Alternatively, a whole "CF card" image laid
    out at 65,536-block strides. That layout is documented; the per-image mapping is
    [INF].
  - SmartPort-bus HD: one image per unit.
  - Apple SCSI: the image must be wrapped in an Apple Partition Map, either synthesised by
    the emulator or by requiring pre-partitioned images [INF].
- **`.2mg`:** a 64-byte header followed by block data; the same mappings as `.po`.
  Honeycrisp's `two_img_data` already parses the header
  ([HC] `src/machine.rs:42-57`).
- **Raw SCSI disk images (`.hda`/`.img`, BlueSCSI style):** whole-disk images with a DDM
  "ER" at block 0 and "PM" entries from block 1 (Apple Tech Ref, App. A). These are native
  for the Apple SCSI card and the RamFAST.
- **Vulcan:** a proprietary partition table and C/H/S geometry; nothing portable.
- **CFFA "CF card" image:** a raw ATA disk. The firmware reads IDENTIFY for its size, and
  the last partition is short, as the manual's 64 MB example shows (125,440 blocks).

---

## 5. Test oracles and timing targets

- **CFFA:**
  - The boot-time config menu in firmware.
  - `CFFA.UTIL` (flash and config).
  - ProDOS 8 2.0.3 boot.
  - GS/OS 6.0.1+ boot via the generated driver.
  - Formatting higher partitions (the manual warns of a Copy II+ / Apple System Utilities
    size bug past partition 2, which makes a good regression test).
- **Apple SCSI:**
  - HD SC Setup / HD SC Partition, SCSI Verify and Backup, on the
    [High-Speed SCSI Card Utilities disk (archive.org)](https://archive.org/details/apple-ii-high-speed-scsi-card-utilities).
  - The GS/OS installer's "SCSI.Hard.Disk" script.
  - Installing GS/OS to the hard disk and booting from it.
  - P8 slot scan.
- **RamFAST:** RamFAST.System from the ROM disk. **Vulcan:** the Partition Manager and the
  CDA. **MicroDrive:** its setup utility and `IIE.PART.FORMAT`.
- **Timing targets [DOC]:**
  - HS SCSI: 1 MB/s peak on the IIgs, 511 KB/s on the IIe (Apple sheet).
  - RamFAST: 1 MB/s claimed.
  - MicroDrive/Turbo: GS/OS 6.0x minimal boot in 12 s (9 s accelerated).
  - CFFA v2: about 25% faster than v1.
  - **No period per-card KB/s benchmark was found**. A forum mention of about 35 KB/s for
    HS SCSI is unsourced
    ([VCF thread](https://forum.vcfed.org/index.php?threads/apple-ii-scsi-v-high-speed-scsi.1238612/)).
  - [INF] For the CFFA, the rate follows from the printed firmware loop (each byte costs a
    `$C0n8`/`$C0n0` slow cycle plus a store). Honeycrisp can *derive* the expected rate
    from the listing and the slot-cycle timing, then check it against a stopwatch boot.
    That is in keeping with the "hard mode" approach.

---

## 6. Where a card plugs into Honeycrisp

- **[HC] `src/slot.rs`.** `SlotCard` has `devsel(reg 0–15)`, `iosel(off)` and
  `iostrobe(off 0–$7FF)`, plus irq, reset, and a write-only `dma()`. Pythia is inserted
  with `insert_card(4, …)` and constructed with its slot number (`Pythia::new(4)`), which
  is the same pattern the CFFA needs to pick its `$Cn00` EEPROM page. Card cycles are
  charged as slow (Mega II) cycles.
- **[HC] `src/mem.rs:112-144`.**
  - `$C02D` selects card or internal per slot, and SLOTC3ROM governs slot 3.
  - INTCXROM forces internal ROM.
  - The `$C800` window goes to the last `$Cn00` slot touched and is released only on
  `$CFFF`.
  - **Mismatch for the CFFA:** its CPLD also releases on `$CFEF` (A4 is not decoded). The
    card can stop driving the bus internally, but `System` would keep routing `$C800`
    reads to it. Either the card returns a floating-bus value, or the trait gains a way to
    release the window. The firmware only uses `$CFFF`, so this is an edge case.
- **[HC] `src/system.rs:170-190`.** `service_dma` handles **writes only** (card to memory).
  The HS SCSI and RamFAST (and MicroDrive) also DMA *from* memory for disk writes, so DMA
  reads would be new work. The CFFA and Apple SCSI rev C need no DMA.
- **[HC] `src/iwm.rs`, `src/drive35.rs`.**
  - The 3.5" drive is modelled at the GCR/nibble level, reached through the IWM via
    `$C031` bit 6.
  - **There is no SmartPort-bus device.** The built-in slot-5 SmartPort firmware drives
    the 3.5" drives directly.
  - A SmartPort hard disk on the disk port would mean a new device on the IWM bus that
    speaks the Firmware Reference ch. 7 packet handshake.
- **[HC] Images.**
  - The web picker offers `.hdv` (`web/www/main.js:776`).
  - `Machine::insert_disk` (`src/machine.rs:224-238`) accepts only 819,200-byte images
    (3.5") or 143,360-byte images (5.25"). Anything else falls through to
    `Disk525::from_image`, which errors ("must be 143360 bytes").
  - **So a `.hdv` is currently rejected.** A hard-disk image needs its own attach path to
    a slot card, plus write-back persistence like the floppies have.

**Why the CFFA first, concretely.**
1. It needs zero new bus features: `devsel` covers the ATA task file and the latch,
   `iosel`/`iostrobe` cover the EEPROM, and there is no DMA or IRQ.
2. The real ROM image can be built from the printed listing and checked byte-for-byte
   against Dreher's binary.
3. The CPLD equations give exact read/write latch semantics.
4. The device model is a small ATA subset taken straight from the CF/ATA spec: IDENTIFY,
   READ/WRITE SECTOR(S) in LBA mode, status BSY/DRDY/DRQ/ERR, and soft reset via DevCtrl.
5. `.hdv`/`.po` map onto partitions with no partition-map synthesis.
6. GS/OS's generated driver gets SmartPort coverage for free.

The Apple SCSI rev C is the right second card, because it brings Apple's own drivers and
the Partition Map. It shares the image plumbing and adds a 5380 and a SCSI target.

---

## 7. Biggest unknowns

1. **Apple High-Speed SCSI card:** no public tech reference, register map or schematic.
   Its DMA engine ("Sandwich II") is the core of the card and is undocumented.
2. **Apple SCSI rev C, IIgs pseudo-DMA:** how the card's DRQ/DACK at `$C0n8`/`$C0nE`
   paces the IIgs bus. The answer is in the GGLabs schematic plus ROM bank 2, not yet read.
3. **RamFAST, Vulcan, MicroDrive, CFFA3000, BOOTI:** closed firmware and logic. Any model
   would be behavioural invention, which the project's philosophy rules out.
4. **Firmware terms:**
   - CFFA: posted by the designer, no licence stated.
   - Apple 341-0437-A: Apple copyright; the dump is on GitHub with no licence.
   - Like the IIgs ROM, keep them in gitignored `roms/`.
5. **Period transfer-rate measurements per card:** none found beyond vendor peak figures.
   Timing acceptance will have to be derived from schematic and listing cycle counts, or
   from a real-hardware recording.
6. **A SmartPort-bus HD's real-time handshake** against the existing IWM model is
   unexplored. That model is nibble-level and may need finer bus timing for ACK/REQ [INF].
