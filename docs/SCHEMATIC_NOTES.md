# What the schematic says (and what it doesn't)

Source: "Apple IIgs schematic.pdf", 8 sheets, scanned 600 dpi.

## Read directly off the sheets

| Sheet | Part | Facts used by the emulator |
|---|---|---|
| 1 | U?? W65C816 (UC8), UH5 FPI (68-pin) | FPI owns CPU A0-15 + bank latch, drives fast DRAM RA0-RA9, LRAS/LCAS0/LCAS1, ROMSEL/ROMOE-A16/ROMA14, M2SEL (hand-off to Mega II), STRETCH, DMA, INH, VP. |
| 1 | 4x DRAM 64Kx4 (UH14..) | 128 KB fast RAM = banks $00-$01. Memory-expansion connector J29 carries more (banks $02+). |
| 2 | UJ2 Mega II (84-pin) | A0-15 + MD0-7 to CPU side; RA0-7 + 4x DRAM 64Kx4 = 128 KB slow RAM (banks $E0-$E1). Outputs /PDLTRIG, /C060-67, SPKR, /KSEL1, /KSEL2 (ADB GLU), /IRQ, mouse X1/Y1, RGB1/2/4/8 (Apple II color index -> VGC), FLIP6/7, /SYNC, 14M/7M/CREF/Q3/PH0. Two 74HCT245 bus buffers make the slot data/address bus. |
| 3 | UH2 VGC (68-pin) | Reads video data on BD0-7 / RA0-7; gets RGB1-8 from Mega II for classic modes; outputs VID0-11 = 4 bit R,G,B (12-bit color) through three DACs to J18/composite (MC1377). Owns VBL.L, IRQ, and the clock-chip pins CLKCS/DATA/CLK/1SEC. Battery RTC UK? (Apple 343-0042 class) with 32.768 kHz crystal. |
| 4 | UE6 IWM | A0-A3 from BABUS, D0-7, Q3, /DEV, FCLK; PH0-3, WRREQ, WDAT, RD, SENSE, EN1/EN2 -> J8 disk port. 3.5DIK from VGC/Mega II side. |
| 4 | Z8530 SCC + 2x 26LS32/MC1488 | Two RS-422 DIN-8 ports; PCLK 3.58 MHz (CREF), RTxC 3.6864 MHz crystal. |
| 4 | Game port J?, 558 timers | Paddles / buttons via /PDLTRIG. |
| 5 | M50740 ADB micro (UJ?), ADB GLU | ADB GLU on MDBUS with /KSEL1,/KSEL2, R/W, PH0, RESET, VBL.L, IRQ; scans keyboard matrix (J?), talks to the ADB micro on P0-P7. |
| 6 | UI10 128Kx8 ROM | A0-13 = ABUS, A14 = ROMA14.H (FPI), A15 = ABUS15, A16 = ROMOE/A16 (FPI), CS = LROMSEL.L -> 128 KB ROM in banks $FE-$FF. |
| 6 | UJ? "SLOTMAKER" | Builds /DEVSEL, /IOSEL for slots 1-7 and INTEN chain. |
| 7 | J1-J7 slot connectors | Standard Apple II 50-pin slot bus + M2B0 (bank), /INH, DMA. |
| 8 | Sound GLU + ES5503 DOC, 2x DRAM 64Kx4 | 64 KB wave RAM private to the DOC; GLU arbitrates CPU vs DOC. DOC outputs to 318 op-amp filters and the speaker (SPKR from Mega II summed in). |

Board revision: 128K fast RAM + 128K slow RAM + 128K ROM matches the
original (ROM 00/01 era) motherboard.

## Not expressible in a schematic

Custom ASIC internals (FPI, Mega II, VGC, ADB GLU, Sound GLU, IWM) have no
public datasheets. The schematic fixes *which* chip answers *which* bus, but
soft-switch addresses, shadowing rules, video formats and the character
generator (inside the Mega II) come from general IIgs knowledge. In the code
every such rule carries a `NOT-FROM-SCHEMATIC:` comment.

No ROM image exists on a schematic. The emulator ships a homebrew boot ROM
(`rom/`) and will also load a user-supplied 128 KB/256 KB ROM dump.
