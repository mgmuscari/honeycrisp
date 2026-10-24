# Apple IIgs accelerator cards: research for Honeycrisp

Researched 2026-10-23. Research only: no code changes. No emulator source code was read. One emulator-adjacent claim is used (the Doom README's "assumed single-entry write buffer"), and it is marked where it appears.

**How to read the labels**
- **[DOC]**: stated in a primary or period source (manual, programmer's reference, Apple doc, designer post, FAQ by named period users).
- **[ROM]**: read directly from the publicly archived card firmware image, by me, in a hex dump. This is primary evidence about what the firmware does, but it is not documentation.
- **[SCH]**: read from the 2016 TransWarp GS schematic, which Geoff Body/ReActiveMicro reverse-engineered from a real board.
- **[INF]**: my inference. It needs verification.

---

## 0. Cards that exist

| Card | Maker / year | Form | CPU / clock | Cache or RAM | Logic | Firmware |
|---|---|---|---|---|---|---|
| **TransWarp GS** (TWGS) | Applied Engineering, 1988/89 | Slot card (manual says slot 3) + ribbon cable into the CPU socket | W65C816. Stock 7 MHz (28 MHz osc ÷ 4); 8 MHz option; users push it to 12.5–18.75 MHz | 8 KB stock, 32 KB board option | 8 GALs + Xilinx XC2064 FPGA + ~70 TTL | 32 KB 27C256 ROM (v1.5, 1.5w, 1.7, 1.8, 1.8S) + X2444 NOVRAM |
| **TWGS clone** | UltimateApple2 / ReActiveMicro, 2015 | Same as TWGS | 16 MHz preset | 32 KB, 1.8S firmware | Same design | 1.8S |
| **ZipChipGS** (Model 1500) | Zip Technology, ~1990 | Sits in the CPU socket only | 65816, 7 MHz+ | 8 KB as shipped | Custom ASIC (~3000 gates) | None found (no ROM) |
| **ZipChipGS Plus** (1525) | Zip | Socket + a slot card for DMA | " | 16 KB as shipped | ASIC | None |
| **ZipGSX** (1600) | Zip | Slot card (slots 1–4) + CPU cable | 7–16 MHz (osc ÷ 4) | 8/16/32/64 KB (half tag, half data) | ASIC + 2 DIP banks | None |
| **AppleSqueezer GS** v1 / v2 | Niek van Suchtelen, 2022 / 2024 | CPU socket | Real 14 MHz 65816 + Spartan-6 XC6SLX16 FPGA; 3/5/8/10/14 MHz | 14 MB RAM (256 MB DRAM on board) | FPGA | Field-updatable FPGA "core" |
| **AppleSqueezer GS Turbo** | van Suchtelen, Oct 2026 | CPU socket | 65C816 soft core in the FPGA, 48 MHz, "cycle accurate" | Same | FPGA | Core v25 |
| **SixPi816** | J. M. Thompson (hobby) | CPU socket; a Raspberry Pi emulates the CPU | n/a | RAM held on the Pi | Pi + glue | Software |
| **SaturnGoddex accelerator** | AtariAge, announced 2023 | In development | ~14 MHz; clock multiplied from the IIgs clock, 40 CPU cycles per 1 MHz tick | RAM expansion + "new approach to cache" | Discrete, no FPGA | Unknown |
| **ReActiveMicro TWGS-derived accelerator** | 2018–2019 | Project only; GALs reverse-engineered | — | — | — | — |

Sources: [TWGS wiki](https://wiki.reactivemicro.com/TransWarp_GS), [TWGS manual](https://mirrors.apple2.org.za/Apple%20II%20Documentation%20Project/Interface%20Cards/Accelerators/AE%20TransWarp%20GS/Manuals/AE%20TransWarp%20GS%20-%20Manual.pdf), [Csa2 accelerator FAQ](https://gswv.apple2.org.za/a2zine/faqs/Csa2ACCEL.html), [ZipGS Instruction Manual](https://mirrors.apple2.org.za/Apple%20II%20Documentation%20Project/Interface%20Cards/Accelerators/Zip%20GS/Manuals/ZipGS%20Instruction%20Manual.pdf), [ZipGS User's Manual](https://mirrors.apple2.org.za/Apple%20II%20Documentation%20Project/Interface%20Cards/Accelerators/Zip%20GS/Manuals/ZipGS%20User%27s%20Manual.pdf), [AppleSqueezer FAQ](https://www.applesqueezer.com/faq), [AppleSqueezer Turbo post](https://www.applesqueezer.com/post/applesqueezer-gs-turbo), [A2Central on AppleSqueezer v2](https://a2central.com/2024/04/applesqueezer-gs-v2-card-released/), [SixPi816](https://github.com/jmthompson/sixpi816), [AtariAge thread](https://forums.atariage.com/topic/351627-new-iigs-accelerator-in-development/) (it returned 403 to me; the facts in the table come from search-result snippets), [ReActiveMicro 2019 update](https://www.reactivemicro.com/2019/10/20/project-update-iigs-accelerator/), [A2Central on the TWGS clone](https://a2central.com/2015/03/cloned-transwarpgs-in-testing-it-lives/), [ReActiveMicro preorder](https://www.reactivemicro.com/2018/05/04/transwarp-gs-and-apple-ii-3-5-drive-controller-card-preorder-sale/).

**Period cards.** No period source mentions a third IIgs accelerator besides TWGS and ZipGS. In April 1989, A+ called TWGS "the only IIGS accelerator on the market" ([A+ Apr 1989](https://archive.org/details/AApril1989TransWarpGS8BitAcceleratorsArticles)). The Rocket Chip and the 8-bit Zip Chip were IIe/IIc parts.

---

## 1. TransWarp GS

### 1.1 Physical form [DOC][SCH]
- **What it replaces.** The motherboard 65816 comes out. A cable from the card plugs into the CPU socket, and the card sits in slot 3. It "does not override slot 3's 80 column function" ([manual](https://mirrors.apple2.org.za/Apple%20II%20Documentation%20Project/Interface%20Cards/Accelerators/AE%20TransWarp%20GS/Manuals/AE%20TransWarp%20GS%20-%20Manual.pdf), pp. iii, 2–5). The FPI and Mega II stay in place. The card's CPU drives the motherboard's CPU socket, so every motherboard access still goes through the FPI.
- **Clock.** CPU clock = oscillator ÷ 4. The oscillator is a half-size can in an 8-pin socket ([FAQ](https://gswv.apple2.org.za/a2zine/faqs/Csa2ACCEL.html) Q14/15).
- **Parts on the schematic** [SCH] ([schematic PDF](https://downloads.reactivemicro.com/Apple%20II%20Items/Hardware/TransWarp_GS/2016-01-17%20-%20ReActiveMicro%20-%20Transwarp%20GS%20-%20Geoff%20Body%20-%20Schematic%20Release%201.pdf)):
  - W65C816S6PL-S CPU
  - **27C256** ROM (32 KB)
  - **Xilinx XC2064-PLC68** FPGA. It is wired to load its bitstream in master-parallel mode from the ROM: A0–A15, ROM_D0–7, M0/M1/M2, CCLK, DONE. So the **FPGA configuration is inside the ROM image** [INF from the wiring].
  - **Xicor X2444P** 16×16-bit serial NOVRAM, wired to FPGA pins (CE/SK/DI/DO)
  - Two **IDT "1764" and one "1765"** 8K×8 SRAMs on the 8 KB cache board (labels as drawn). TAG2 has a **RESET** pin driven by `CLR_CACHE` [SCH], which looks like the hardware cache flush.
  - Two **74F521** 8-bit identity comparators (`TAG_MATCH`)
  - **16× 74HCT573** latches in a 4×4 block holding AS0–15, BL0–7 (bank) and DS0–7 (data)
  - 8 GALs (16V8/20V8) and ~70 74F/74AC/74LS parts
  - Net names on the FPGA: `C00X…C07X` (a 74F138 decodes $C000–$C07F in 16-byte groups), `C0XX`, `BANK_I/O`, `OP_SLOW`, `TWGS_SPEED`, `UNUSED_GOSLOW`, `GS_IRQ`, `GS_PAUSE`, `SLOT_DMA`, `SLOT_RDY`, `SEL_GS_PH2`, `X4_EARLY/LATE`
- **GAL roles** (as the ReActiveMicro wiki lists them) [DOC]:
  - GAL1: CPU clock control
  - GAL2: write-back to GS memory. Rev B is a DMA fix needed for RamFAST rev C.
  - GAL3: opcode detection, slowdown, RAM/ROM decode
  - GAL4: bank I/O decode, tag bits 0–1
  - GAL5: C0XX decode, bank interleave select
  - GAL6: ROM output, NMI control
  - GAL7: tag bit decode
  - GAL8: slot signals, DMA/RDY

  GAL3 inserts extra cycles on 16-bit instructions to work around early "-ENG" 65816 silicon. The wiki says this is unneeded with S-series parts ([upgrade notes](https://mirrors.apple2.org.za/Apple%20II%20Documentation%20Project/Interface%20Cards/Accelerators/AE%20TransWarp%20GS/Documentation/TransWarp%20GS%20-%20Upgrade%20Notes.txt) §13).
- **GAL equations exist publicly.** They are fuse-map-derived sum-of-products with generic pin names, plus JEDECs for the 1A, 2A/2B, 3B/3C/3E, 4A/4B, 5A, 6A, 7A and 8A/8B revisions ([Source Code dir](https://mirrors.apple2.org.za/Apple%20II%20Documentation%20Project/Interface%20Cards/Accelerators/AE%20TransWarp%20GS/Source%20Code/)).
- **Cache sizes.** 8 KB stock, 32 KB board option (SHH Systeme / AE). The 32 KB board uses three 32K×8 SRAMs. Bow-tie jumpers TC4/TC5 must be cut for 32 KB ([FAQ](https://gswv.apple2.org.za/a2zine/faqs/Csa2ACCEL.html) Q22, [wiki](https://wiki.reactivemicro.com/TransWarp_GS)). **Firmware 1.7/1.8 or later is required for the 32 KB board** [DOC, FAQ Q22].

### 1.2 Cache organisation
- **Direct-mapped, 1-byte lines, tag = bank + high address bits** [SCH+INF].
  - The tag RAM is 8K entries × 16 bits (two 8K×8 chips), indexed by A0–A12.
  - The comparator inputs are TAG-BL0–7 (bank), TAG-A15, TAG-AL13, TAG-AL14 and TAG-AD0–4.
  - TC4/TC5 reroute AL13/AL14 between "tag" and "index" use for the 32 KB board.
  - AD0–4 are 5 more compared bits whose meaning I could not determine. Candidates are valid or flag bits, or language-card/shadow state.
  - AE says the TWGS uses a "16-bit TAG" and caches all 16 MB regardless of cache size ([upgrade notes §3](https://mirrors.apple2.org.za/Apple%20II%20Documentation%20Project/Interface%20Cards/Accelerators/AE%20TransWarp%20GS/Documentation/TransWarp%20GS%20-%20Upgrade%20Notes.txt), quoting AE's upgrade HyperCard stack).
- **What is cached.** "All of the memory is accelerated in the TWGS cache except the I/O space $C000-$CFFF" [DOC, manual p. 13].
- **Data cache can be switched off separately.** DisableDataCache stops data fetches coming from cache while "opcode and operand fetches will still be cached" [DOC, programmer's reference]. So the hardware tells code fetches apart from data fetches, presumably via VPA/VDA.
- **Writes: posted write-back buffer.** AE: "stores the instructions which order changes to the motherboard memory in a buffer … executed in the background … multiple write back buffers." The 1 MHz video writes are why it exists [DOC, upgrade-stack text]. The schematic shows **four entries** of {A0–7, A8–15, bank, data} 74HCT573 latches [SCH], which I read as a **4-deep posted-write FIFO** [INF]. Writes also update the cache [INF: write-through to cache plus posted to the motherboard; the alternative would break shadowing].
- **DMA.** "The IIGS supports DMA cycles at Normal speed only… When a DMA cycle occurs, the TWGS will update that entry in the cache that corresponds to that address" [DOC, manual p. 14]. This is snooping and updating the cache, not invalidating it.
- **RDY.** RDY cycles are supported only at Normal speed; "any RDY cycles at Fast speed have unpredictable results" [DOC, manual p. 14].

### 1.3 Timing interaction [DOC unless marked]
- **Three speeds:** Normal 1.0 MHz, Fast 2.6/2.8 MHz, TransWarp (7 MHz stock) ([A+ Apr 1989](https://archive.org/details/AApril1989TransWarpGS8BitAcceleratorsArticles)).
- **$C036 bit 7 rules:** "When the IIGS is set to Normal, the TWGS is forced to run at that speed… When the IIGS is set to 'Fast' speed, the TWGS uses its internal speed switch" (manual p. 14). The firmware's GetCurISpeed confirms it [ROM, at $BC/FBA4]:
  - reads `$E0C036`; if bit 7 is clear, speed index 0
  - else reads `$BC0000`; bit 2 → index 2 (TransWarp), otherwise index 1
- **Disk.** "TWGS can detect when a program is running most time-sensitive routines, such as accessing the 3.5" and 5.25" disk drives, and shut off the fast mode" (manual p. 10). The FPGA's `C00X…C07X` decode and GAL3's "opcode detection, slowdown" are the likely mechanism [SCH+INF]. **What exactly triggers the slowdown and how long it lasts is not documented anywhere.**
- **IRQ-disable slowdown ("AppleTalk/IRQ").** When on, the TWGS "will slow down to the appropriate speed whenever the interrupts are disabled (the IRQ Disable flag is set)". The "appropriate speed" is the GS's own Normal or Fast setting from $C036. AE puts the cost at ~5% overall (manual pp. 9–10, 14; programmer's reference DisableIRQLogic). How the card sees the I flag is undocumented [INF: it watches SEI/CLI/PLP/RTI opcodes (GAL3 "opcode detection") or samples the CPU's state].
- **Slots.** No per-slot slow switches. The FAQ notes slot delays for 5.25" controllers in slots 4–7 and a RamFAST/DMA GAL issue (Q26).
- **Startup.** The card shows a "TransWarp" zoom, a "GS" rainbow fly-by and a whoosh sound before booting. The CDA "loads directly from ROM on the TransWarp GS board" ([A+](https://archive.org/details/AApril1989TransWarpGS8BitAcceleratorsArticles); [upgrade notes §2](https://mirrors.apple2.org.za/Apple%20II%20Documentation%20Project/Interface%20Cards/Accelerators/AE%20TransWarp%20GS/Documentation/TransWarp%20GS%20-%20Upgrade%20Notes.txt)).
- **Power-up diagnostic.** Error screens report codes such as `0201`. Wiki-listed codes:
  - 0501–0504: speed switching between 1 MHz, Fast and TWGS
  - 0801: language-card bank data
  - 0901–0904: shadow emulation

### 1.4 Software interface

**(a) Firmware jump table at $BC/FF00** [DOC: [TWGS Programmer's Reference, App. B](https://mirrors.apple2.org.za/Apple%20II%20Documentation%20Project/Interface%20Cards/Accelerators/AE%20TransWarp%20GS/Manuals/AE%20TransWarp%20GS%20Programmer%27s%20Reference.pdf), also at [apple-iigs.info](http://www.apple-iigs.info/doc/fichiers/AE%20TransWarp%20GS%20Programmer%20Reference.pdf)]. All calls are JSL in full native mode (e=0, m=0, x=0). Undocumented registers are destroyed.

| Addr | Name | In → Out |
|---|---|---|
| FF00 | TransWarpID | 'TWGS' = $54 57 47 53 (detection: `lda >$BCFF00 / cmp #'TW'`, `lda >$BCFF02 / cmp #'GS'`) |
| FF04 | TransWarpID2 | 'SMJS' (unused) |
| FF08 | GetTWInfo | → A = feature bits (bit 0 hardware cache flush, bit 1 variable speeds), X = version (high byte) / revision (low byte) |
| FF0C | ResetTW | restore the user's control-panel config |
| FF10 | GetMaxSpeed | → A = kHz |
| FF14 | GetNumISpeed | → X = number of speeds |
| FF18 | Freq2Index | A kHz → X index (nearest ≥, else max) |
| FF1C | Index2Freq | X → A kHz. Index 0 = 1 MHz, 1 = "fast (2.6MHz)", illegal → 0 |
| FF20 | GetCurSpeed | → A kHz |
| FF24 | SetCurSpeed | A kHz → A actual |
| FF28 | GetCurISpeed | → X |
| FF2C | SetCurISpeed | X → |
| FF30 | FlushCache | Slow in firmware (<0.5 s) if there is no hardware flush |
| FF34 | DisableIRQLogic | |
| FF38 | EnableIRQLogic | |
| FF3C | GetTWConfig | → A = config register |
| FF40 | SetTWConfig | A → (for save/restore only) |
| FF44 | GetCacheSize | → A in KB |
| FF48 | EnableDataCache | |
| FF4C | DisableDataCache | |

Documented config-register bits: 0 flush (when hardware flush exists), 1 data cache enable, 2 TransWarp enable, 3 interrupt-logic enable, 4–15 unused. Its warning: "The meaning of the Config register bits may change in future versions."

**(b) Hardware registers, from the 1.8S ROM** [ROM; [ROM images](https://mirrors.apple2.org.za/Apple%20II%20Documentation%20Project/Interface%20Cards/Accelerators/AE%20TransWarp%20GS/ROM%20Images/)]
- **ROM mapping.** The ROM image is 32 KB. File offset $7F00 holds 'TWGSSMJS' followed by `5C xx xx BC` JMLs, so the **ROM maps at $BC:8000–$BC:FFFF**. Jump-table targets are in $BC:FBxx and $BC:97xx.
- **Extra table entries.** The 1.8S table has three entries past $FF4C that are not in the doc: $FF50 → $BC9768, $FF54 → $BC97A8, $FF58 → $BCFBCF.
- **`$BC0000` = config register (read/write).**
  - Every firmware access first saves `$E0C036`, clears bit 7 (Normal speed) for the access, then restores it [ROM, routines at $BC879C/$BC87AE/$BC87C0/$BC882A]. Why is unknown [INF: likely so the access runs synchronously on the slow bus].
  - Bit 2 = TransWarp enable (set by $BC87E2, cleared by $BC87C0).
  - Bit 1 = data cache enable (EnableDataCache ORs #$02, Disable ANDs #$FD).
  - **Bit 3 polarity disagrees with the doc.** DisableIRQLogic *sets* bit 3 (ORA #$08) and EnableIRQLogic *clears* it. So in hardware, bit 3 = 1 means the IRQ slowdown is **disabled**. The programmer's reference calls bit 3 "Interrupt Logic Enable". Settle this against the hardware (or a TWGS owner) before relying on it.
  - SetTWConfig and the IRQ routines merge the caller's value with the *current hardware* bit 1 (`AND #$02; ORA 2,S`) [ROM]. So SetTWConfig does not change data-cache enable.
- **`$BC4000` / `$BC4001` = bit-banged serial port to the X2444 NOVRAM.**
  - `$BC4001` bit 7 is chip enable. Data is shifted MSB-first through bit 7 of `$BC4000` (ASL before each STA when sending; read with LDA, ASL, ROL when receiving) [ROM, $BC860B–$BC86C0].
  - Opcodes in the ROM: $84 (WREN), $85 (RCL), $81 (STO), `$83|addr<<3` (WRITE), `$86|addr<<3` (READ). These match the X24C44/X2444 instruction set exactly ([X24C44 datasheet, Table 1](https://media.digikey.com/pdf/data%20sheets/intersil%20pdfs/x24c44.pdf)).
  - **So the Configure-menu settings (AppleTalk/IRQ, startup graphics, startup sound, probably the speed) live in the card's own NOVRAM: 16 words of 16 bits. They are not in IIgs BRAM.** [ROM+SCH+DOC].
- A second serial-style read loop at $BC8B13 reads `$BC4000` 72 times into $0100,X with `EOR #$FF`. Purpose unknown.
- **GetCacheSize measures the cache instead of reading it** [ROM, $BC8912]: it forces Fast + TW, disables the IRQ logic, and writes and reads test patterns ($5A/$A5).
- **Reset and boot.** ROM vectors at $FFFC → $FB20 = `JML $BCFA9A`; NMI (native, $FFEA) → $FB24 = `JML $BCFA2F`; the other vectors → a JML-to-self trap [ROM]. So at reset the card **overlays its ROM onto bank $00's vector page** and takes the reset itself [INF]. It then reads $E0C062 (button 1), probes the $C0C8/$C0D8/$C0E8/$C0F8 slot locations, and later hands control to the GS ROM. GAL6 "ROM output, NMI control" suggests the card uses NMI to get control back (e.g. to install the CDA) [INF]. **The handoff mechanism is undocumented.**
- **I/O the firmware touches** [ROM, absolute-long scan]: $C000–$C01F, $C026/$C027/$C029/$C02D (keyboard micro, VGC interrupts, slot ROM select), $C036, $C03C–$C03E (sound GLU), $C051–$C057 (display switches), $C062, $C082/$C083/$C08B (language card), $C0C8–$C0F9.

**(c) Bundled software** [DOC]
- In-ROM CDA "TransWarp GS" with menus: Speed (System Speed Fast/Normal × TransWarp Speed TransWarp/Normal), Configure (AppleTalk/IRQ, Startup Graphics, Startup Sound), Quick Self-Test, Continuous Self-Test, About, Quit. The version and revision show at the bottom ([manual ch. 2](https://mirrors.apple2.org.za/Apple%20II%20Documentation%20Project/Interface%20Cards/Accelerators/AE%20TransWarp%20GS/Manuals/AE%20TransWarp%20GS%20-%20Manual.pdf)).
- TWGS.REPORTER NDA ([downloads](https://downloads.reactivemicro.com/Apple%20II%20Items/Hardware/TransWarp_GS/Software/)).
- TWGS Rebooter by Scott Duensing (2018).
- "TransWarp GS - Upgrade.po" disk ([Disk Images](https://mirrors.apple2.org.za/Apple%20II%20Documentation%20Project/Interface%20Cards/Accelerators/AE%20TransWarp%20GS/Disk%20Images/)).

---

## 2. ZipGS / ZipChipGS / ZipGSX

### 2.1 Physical form [DOC]
- **Models.** 1500 (socket only), 1525 Plus (socket + slot card), 1600 GSX (slot card in slots 1–4 + cable). The slot card "does not use the slots I/O register area" and leaves the slot's internal port usable ([Instruction Manual](https://mirrors.apple2.org.za/Apple%20II%20Documentation%20Project/Interface%20Cards/Accelerators/Zip%20GS/Manuals/ZipGS%20Instruction%20Manual.pdf) v1.04).
- **DMA.** The 1500 needs the DMA upgrade kit (Model 1501, a slot card) for DMA. $C059 bit 1 "Hardware DMA" is a read-only presence bit.
- **Logic.** A 65816, cache SRAMs, and a **custom ASIC: "over 3000 logic gates… equivalent of 350 ICs"**. The card draws 120 mA ([User's Manual](https://mirrors.apple2.org.za/Apple%20II%20Documentation%20Project/Interface%20Cards/Accelerators/Zip%20GS/Manuals/ZipGS%20User%27s%20Manual.pdf)); Ian Schmidt puts the TWGS at 1.2 A ([c.s.a2 1992](https://groups.google.com/g/comp.sys.apple2/c/FN6mJrpbCI8)). **No firmware ROM is mentioned anywhere**, and $C05B bit 2 "rombank" is marked "not in development version". Everything is in the ASIC.
- **Cache and clock.**
  - Cache sizes 8/16/32/64 KB. The size counts tag + data: 64 KB = 32 KB data + 32 KB tag ([Wikipedia](https://en.wikipedia.org/wiki/Apple_II_accelerators), citing the FAQ).
  - Two chips means 8 or 32 KB; four chips means 16 or 64 KB.
  - Data RAM may be slower than tag RAM ([FAQ](https://gswv.apple2.org.za/a2zine/faqs/Csa2ACCEL.html) Q12/Q19).
  - Unified cache. A **split I/D cache mod** for v1.02 boards (jumpers J6/J7/J8) separates code from data (Q12).
  - Clock = oscillator ÷ 4 (Q14).
- **Writes.** Not documented. The Doom-on-IIgs author refers to "the assumed single-entry write buffer of the ZipGS" ([iigs-doom README](https://github.com/Webifi/iigs-doom)). **This comes from emulator work, not from a primary source.**

### 2.2 Timing and slowdowns [DOC]
- **CPS Follow ($C059 bit 3; SW1-5).** When the IIgs drops to 1 MHz, the Zip disables itself. "Requirement for… Disk ][s and System 6's AppleTalk driver… border text demos (like the FTA XMAS demo) won't work" without it ([FAQ](https://gswv.apple2.org.za/a2zine/faqs/Csa2ACCEL.html) Q1). It also covers 5.25" interfaces in slots 4–7, which is the $C036 motor-on detect path.
- **What a "delay" does.** Whitesel: the Zip "temporarily ignore[s] that any data can be read from the cache instead of the motherboard". In other words, it runs uncached at bus speed.
- **5 ms delays**, each with an enable bit in $C059 and a DIP default:
  - paddle (`$C070/$C020` per the register sheet)
  - counter (`$C02E/$C07E`; exists so Apple self-test 05 passes)
  - "External"
  - speaker ($C05C bit 0, 5 ms)
- **AppleTalk delay.** "Every time an interrupt occurs your Zip will disable acceleration for 5 ms." With VBL that is roughly a third of the time (Whitesel, Q2). [INF: this is the $C059 bit 5 "External delay".]
- **Writing any $C058–$C05F location** (locked or not) **resets any delay in progress**.
- **Per-slot delays.** "Slot 7-1 delay enable (all slots 52-54 ms)"; Whitesel says "50 ms". The trigger (which addresses count as a slot access) is undocumented.
- **Language card.** The bank-switched language-card RAM ($D000–$FFFF) is cacheable unless "C/D cache" is off (SW1-1, $C059 bit 7). "No known software requiring this."
- **Speed.** 16 steps of 6.25% ($C05A read / $C05D write, high nibble: 0 = 100% … F = 6.25%). How the step is produced (clock gating vs. a divider) is undocumented.
- **Settings are volatile.** DIP switches set the power-up defaults. CDA/CDEV changes last only for the session (FAQ Q27). ZipInit (an INIT in SYSTEM.SETUP) overrides the DIPs at boot (Q29).
- **Self-tests.** With the Zip enabled, Apple self-tests 0B and 0C fail ("THIS IS NOT AN ERROR"), and 05 fails unless the counter delay is on (Instruction Manual p. 3–4).

### 2.3 Registers $C058–$C05F
Source: [FAQ Q10](https://gswv.apple2.org.za/a2zine/faqs/Csa2ACCEL.html), "ZipChip GS Special Registers, Ex ZIP Technology, 12 October 1990", posted by David Empson.

Registers must be unlocked first. "Locking them will re-enable the annunciators", so while unlocked the Zip takes over the AN0–AN3 soft-switch range.

| Addr | R | W |
|---|---|---|
| $C058 | no-op | any value: force the power-on/reset bit to COLD, so the next reset restores DIP defaults |
| $C059 | b7 LC-cache disable (1 = disable); b6 paddle delay enable; b5 external delay enable; b4 counter delay enable; b3 CPS follow enable; b2 last reset warm (RO); b1 hardware DMA (RO); b0 1 = GS (RO) | same bits (R/W) |
| $C05A | high nibble = current speed (0 = 100%, step 6.25%); low nibble reads $F | **$5x ×4 = unlock**; $Ax = lock; any other value = disable (follow the system clock) |
| $C05B | b7 1 ms-period clock; b6 cshupd (tag at $C05F updated); b5 LC-cache control; b4 board disabled; b3 delay in effect (1 = slow); b2 rombank; b1–0 cache size (00 = 8K, 01 = 16K, 10 = 32K, 11 = 64K) | any value = enable at the current speed |
| $C05C | b7–1 slot 7..1 delay enable; b0 speaker delay | R/W |
| $C05D | current 65816 bank | high nibble = set speed |
| $C05E | last tag data written; forces the next write to create a trash tag | no-op |
| $C05F | last tag data written; resets cshupd | no-op |

**Canonical sequences** (FAQ Q11, as a ProDOS SYS file):
- Off: `LDA #$50; STA $C05A ×4; STZ $C05A; ASL→$A0; STA $C05A`
- On: the same, with `STZ $C05B` in place of `STZ $C05A`

**Bundled software** [DOC]: ZipGS CDA (v1.3.7 is the one the FAQ references), ZipGS CDEV, ZipGS.Sys16 utility, ZipInit, and a HyperStudio manual stack. Third-party: **ZipFix** and **ZipTalk** (Todd Whitesel). ZipFix installs the GS/OS `SET_SYS_SPEED` hook. Disk images: [Zip GS Disk Images](https://mirrors.apple2.org.za/Apple%20II%20Documentation%20Project/Interface%20Cards/Accelerators/Zip%20GS/Disk%20Images/).

---

## 3. AppleSqueezer GS (modern)

- **Form** [DOC]. Plugs into the CPU socket. v1/v2 use a real 14 MHz 65816 plus an FPGA (Spartan-6 XC6SLX16 per the FAQ). The Turbo (core v25, Oct 2026) puts a "48 MHz cycle accurate 65C816 soft core" in a bigger FPGA, validated with "about 5 million test vectors" ([Turbo post](https://www.applesqueezer.com/post/applesqueezer-gs-turbo); the README on the core-25 disk at [downloads](https://www.applesqueezer.com/downloads)).
- **Not a cache design.** Its own zero-wait RAM supplies 14 MB, with 13 MB visible to GS/OS. **No DMA** while acceleration or the memory expansion is on ([FAQ](https://www.applesqueezer.com/faq)).
- **Speeds.**
  - v1/v2: 3/5/8/10/14 MHz.
  - Turbo: 2.8/7/16/24/48 MHz (the Turbo post says "2.8, 7, 14, 21 and 48 MHz"). "These are the highest speeds each setting allows; programs that use the IIGS's own hardware a lot run somewhat slower."
  - The speed setting takes effect immediately; other settings need Control-Apple-Reset.
- **Registers** [DOC, [AppleSqueezer_API.pdf](https://raw.githubusercontent.com/applesqueezer-gs/documentation/main/AppleSqueezer_API.pdf)]:
  - Detect: `$E2000A == $01`. Core version at `$E2000C`.
  - Speed: write `$E50000`. Values 255/251/247/239/223 match the five control-panel settings, 14 MHz down to 3 MHz (v1/v2 numbering). The setting resets on a hard reboot, and parts of the acceleration stay active at lower settings.
  - Extra DRAM window: address bytes at $E30000/02/04/06, auto-incrementing data port at $E30008.
  - SD card: sector address at $E40000–06, start read $E40008, start write $E4000C, data $E4000A.
  - Turning acceleration fully off requires a flash-settings change (CDA/CDEV), not a register write.
  - No ZipGS or TWGS register compatibility is claimed.
- **Firmware.** Proprietary FPGA bitstreams, distributed free as updates. Not needed: an emulator would model the behavior, not the bitstream.

**Other modern/hobby designs.** SixPi816 (Pi emulates the CPU; RAM on the Pi; I/O and video passed through to the bus) and the SaturnGoddex card: neither documents a software interface. ReActiveMicro's 2015 TWGS clone is behaviorally a TWGS with 1.8S firmware at 16 MHz.

---

## 4. Apple-side contracts every card plugs into [DOC]

- **$C036 CYAREG** ([IIgs Hardware Reference](https://archive.org/details/Apple_IIgs_Hardware_Reference_HiRes)):
  - bit 7 = 1 → 2.8 MHz, 0 → 1.024 MHz
  - bit 4 = shadow all banks
  - bits 0–3 = disk motor-on detect for slots 4–7

  Honeycrisp already models these (`src/system.rs` `cyareg`).
- **GS/OS `SET_SYS_SPEED`** at $01/FC50, duplicated at $E1/0204 ([IIgs TN #102](https://archive.org/details/IIgs_2523102_Various_Vectors)). "Allows hardware accelerators to stay compatible with device drivers that may have speed-dependent software implementations… An accelerator card may intercept this vector."
  - In: A = $0000 normal / $0001 fast / $0002 accelerated / $0003 not speed dependent.
  - Out: A = the previous setting.
  - The device dispatcher calls it with the driver's DIB speed class around each driver call ([GS/OS Internals](https://www.brutaldeluxe.fr/documentation/gsos/Apple_IIgs_GSOS_internals_v1.pdf) p. ~40). ZipFix hooks it for the Zip. Whether TWGS firmware hooks it is not documented [gap].

---

## 5. Test oracles and acceptance targets

**Software that detects, configures or reacts to a card**
- TWGS: in-ROM CDA and self-test (power-up codes 0201 etc.), TWGS.REPORTER NDA, TWGS Rebooter, the Programmer's Reference examples (ID check, Freq2Index/Index2Freq round trip, GetMaxSpeed→SetCurSpeed).
- Zip: Zip CDA 1.3.7, CDEV, ZipGS.Sys16, ZipInit, ZipFix, ZipTalk, and the FAQ's SLOW/FAST SYS files.
- AppleSqueezer: CDA/CDEV v2.0 (identifies the core version and Turbo).
- Apple's own self-tests (Zip fails 05/0B/0C as documented).
- GS/OS 6 AppleTalk (needs CPS follow on the Zip).
- FTA XMAS demo (border text; fails without CPS follow).
- MODZap 0.20 (ran on Zip-accelerated machines but not on TWGS-accelerated ones, Ian Schmidt 1992).
- ProTerm (Zip users slowed it down).
- iigs-doom (needs ≥12 MHz Zip/TWGS with ≥32 KB cache, or an AppleSqueezer; "~4 FPS" on a 12 MHz ZipGS).
- SpeedGS (P8 speed display).
- RamFAST rev C + TWGS without GAL 2B (DMA failure).

**Benchmarks** ([FAQ Q18](https://gswv.apple2.org.za/a2zine/faqs/Csa2ACCEL.html); originally from Nathan Mates). BenchMark v5.0 scores; lower is faster except Dhrystone.

| Config | Sieve | String | Float1 | Float2 | Fib | Integer | Dhrystone |
|---|---|---|---|---|---|---|---|
| Stock ROM 01, 2.8 MHz | 410.00 | 1151.20 | 472.00 | 1535.00 | 2006.00 | 1553.40 | 236 |
| TWGS 1.8s 32k / 15 MHz | 99.00 | 270.00 | 92.33 | 317.00 | 605.00 | 307.00 | 1136 (1351*) |
| TWGS 32k / 13.75 | 108.00 | 292.00 | 87.00 | 394.00 | 634.00 | 330.00 | 1063 |
| TWGS 32k / 12.5 | 117.00 | 303.67 | 111.33 | 381.67 | 645.33 | 346.67 | 1000 (1183*) |
| ZipGS 1.0.2 64k / 16 | 98.00 | 259.00 | 123.00 | 395.00 | 507.00 | 420.00 | — |
| ZipGS 64k / 15 | 99.00 | 262.00 | 128.00 | 415.00 | 523.00 | 431.00 | — |
| ZipGS 64k / 14 | 110.00 | 282.00 | 135.00 | 432.00 | 548.00 | 443.00 | — |

\* Dhrystone 1.1 recompiled under ORCA/C 2.0.1. The source table places these second-row values ambiguously; check them against the original FAQ before using them as targets.

Other figures:
- System 5.0 QuickDraw II test: stock 5648 ticks, TWGS 15 MHz 1332 ticks.
- John Link (1991): a 7 MHz TWGS with 32 KB beats a 10 MHz one with 8 KB on AppleWorks page-break and MD-BASIC compile tests (Q21).
- A+ (Apr 1989) timed four AppleWorks GS/Applesoft tasks at Fast vs. 7 MHz TWGS. The figures are in a chart that did not survive OCR; the PDF at the archive.org link has them.
- AppleSqueezer: v2 "matching or exceeding… a Transwarp GS running at 16MHz"; Turbo "at least 3 times faster than the fastest TWGS, ZipGS" on BENCHMARKv5.2mg. The numbers are only in images.
- "For most tasks, a 12.5MHz TransWarp GS is faster than a 13.75MHz Zip GS" ([TWGS wiki](https://wiki.reactivemicro.com/TransWarp_GS)).

These are noisy, single-machine, period numbers. They work as ±10% sanity targets, not as cycle-exact oracles.

---

## 6. Firmware availability and terms

- **TWGS.** ROM images **1.5w (8k)** and **1.8S (32k)** are public ([ROM Images](https://mirrors.apple2.org.za/Apple%20II%20Documentation%20Project/Interface%20Cards/Accelerators/AE%20TransWarp%20GS/ROM%20Images/)):
  - 1.5w: 32,768 bytes, SHA-1 `b70c65f9…cd5a93`
  - 1.8S: 32,768 bytes, SHA-1 `65fa112b…d5cbba`

  They are © 1989 Applied Engineering, all rights reserved per the manual. AE went out of business around 1994. **I found no license or release.** The archives distribute them as abandonware. GAL JEDECs and derived equations are also public, with the same unclear status.

  **Can TWGS be built from documentation alone?**
  - The **API** can: jump table, ID, semantics.
  - The **behavior** can be built *approximately* from the manual + schematic + GAL equations.
  - The **XC2064 FPGA logic is a bitstream inside the ROM** with no equations. That is where the C0xx-triggered slowdowns probably live. Faithful TWGS behavior means either running the real ROM (the firmware-level 'TWGS' ID, CDA, self-test, NOVRAM) or reverse-engineering that bitstream (a known-hard format, but the XC2064 is small).
  - A clean-room alternative: a **user-supplied ROM**, the same model Honeycrisp already uses for the IIgs ROM. With no ROM, either emulate the jump table natively at $BC:FF00 or don't advertise a TWGS.
- **ZipGS.** No firmware. **It can be implemented entirely from documentation** (the register sheet + the FAQ + the manuals). The utility disks (CDA/CDEV/INIT) are © Zip Technology; they are only needed as test oracles, and the user can supply them.
- **AppleSqueezer.** FPGA cores are proprietary. The API is public, and modeling the behavior needs no firmware.

---

## 7. Gaps: not documented anywhere I found

1. **TWGS slowdown triggers.** Which I/O addresses or opcodes force a slowdown, for how long, and at what speed. This lives in the FPGA bitstream and GAL3. The GAL equations exist, but their pins are unnamed; mapping them needs the schematic, by hand.
2. **TWGS write buffer.** Depth (4 by latch count [INF]), ordering, read-after-write forwarding, and stall rules. Also what happens to reads of $C0xx while posted writes are pending, and to writes to shadowed $E0/$E1 video (posted vs. synchronous).
3. **TWGS IRQ logic.** How "interrupts disabled" is detected, and the bit-3 polarity conflict between doc and ROM.
4. **TWGS boot handoff.** ROM overlay of the bank-$00 vectors at reset, how and when it releases, the NMI's role, the CDA install path, and the meaning of AD0–4 in the tag compare.
5. **TWGS `$BC` bank decode.** Which other $BCxxxx addresses respond (mirrors?), what they read back, and whether writes to $BC0000 work at fast speed.
6. **TWGS speed list.** What GetNumISpeed and Index2Freq return on a stock board (expected: 3 speeds, 1000/2600(2800?)/7000 kHz [INF]), and how GetMaxSpeed finds the oscillator. Run the ROM to find out.
7. **Zip internals.**
   - Cache organisation (direct-mapped by the tag/data split [INF], line size)
   - Write buffering (the emulator-derived "single entry" claim)
   - How a speed percentage is produced
   - Slot-delay trigger addresses
   - What "External delay" means exactly
   - Behavior of $C058–$C05F when locked
   - Unlock-counter reset rules (does an intervening other write reset the count?)
   - What the "1 ms clock" bit is synchronized to
8. **Interaction with the FPI's own stretching.** How an accelerator's bus cycles line up with the FPI's 2.8 MHz/1 MHz and refresh stretches (e.g. the SaturnGoddex note about 40 cycles per 1 MHz tick). Only measurements or a logic-analyzer trace would show this.
9. **AppleSqueezer.** Real per-access costs to the motherboard bus ("programs that use the IIGS's own hardware a lot run somewhat slower") and what stays accelerated at lower speed settings.

Items 1–6 and 9 need either a real card plus a logic analyzer, or execution of the real TWGS ROM under a model with an instrumented bus. Items 1, 2 and 7 matter most for timing fidelity.
