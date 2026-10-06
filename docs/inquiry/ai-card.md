# Pythia: an inference + agent slot card for the IIgs

**Status:** ACCEPTED (emulator side; triad 2026-10-06, see docs/reviews/ai-card.md) · **Weight:** hard (bus authority, DMA, physical PCB) · **Test command:** `cargo test --release` (new: `cargo test --release --test ai_card`)

Provenance tags as in `src/timing.rs`: **[SCH]** read off the 8-sheet schematic,
**[DS]** datasheet, **[GK]** general IIgs knowledge, to be verified against the
running ROM in the emulator before anything is built on it.

## Situation

- The emulator (`src/`) boots real ROM 01/03, GS/OS 6.0.4, games and Music
  Studio. It has **no slot bus**: `Memory::decode` (`src/mem.rs:100`) sends every
  `$C100-$CFFF` read to the internal ROM via `sys_rom()`. `$C02D` SLOTROMSEL is
  stored (`src/system.rs:332`) but never consulted. `$C090-$C0FF` decodes only the
  IWM at `$C0E0` (`src/system.rs:308`). `System::irq_line()` (`src/system.rs:208`)
  ORs only internal sources. The CPU `Bus` trait (`src/cpu/mod.rs`) has no RDY or
  DMA concept.
- Maddy wants a physical slot card that does AI inference, is fully
  interrupt-driven, can act on the machine (soft switches, memory), and grows an
  **agent mode**. Decided: the inference backend is staged and swappable (tethered
  host first, on-card SoM later), and agent authority is **"both, gated"**:
  mediated by default, DMA bus-mastering only behind an explicit capability.
- Building hardware first would mean debugging bus timing, firmware, driver and
  protocol all at once on a 1987 machine. The emulator lets the protocol, slot
  firmware and IIgs driver exist and be tested before a PCB does.

### Ground facts from the schematic

| Fact | Source |
|---|---|
| Slot connector pins: /IOSEL 1, A0-A15 2-17, R/W 18, /IOSTROBE ("IOSB") 20, RDY 21, /DMA 22, INT OUT 23, DMA OUT 24, +5C 25, GND 26, DMA IN 27, INT IN 28, /NMI 29, /IRQ 30, /RST 31, /INH 32, -12V 33, -5V 34, 7M 36, Q3 37, PHI1 38, M2SL 39, PHI0 40, /DEVSEL 41, D7-D0 42-49, +12V 50 | [SCH] sheet 7, J1 |
| Pin 35 is **not** a general M2B0: M2B0 reaches slot 3 only (through R197, 75 Ω); pin 35 is CREF on slot 7 and NC on slots 1, 2, 4, 5, 6. Slot 7 also carries SYNC on pin 19 | [SCH] sheet 7 (Ground, triad) |
| /IRQ and /INH are open-collector lines with 4.7K pull-ups (R112, R113) | [SCH] sheet 7 |
| One 74HCT245 (UF2) buffers the shared slot data bus for all seven slots | [SCH] sheet 7 (Ground, triad) |
| SLOTMAKER (UE11) decodes the Mega II's S0-S5 into /DEV1-7, /IOSEL1-7, /IOSTRB, and **/INTDEV1,2,5,6,7**: per-slot internal-vs-card selects | [SCH] sheet 6 |
| Slot timing comes from the Mega II side (PH0/Q3/7M via SLOTMAKER's BPH0/BQ3/B7M): **slot accesses run at 1 MHz** | [SCH] sheets 2, 6 |
| `$C02D` bit *n* = 1 selects the card in slot *n*. ROM 01 builds it at `FF:B715` from the slot settings (`$E1:02E1-7`, BRAM `$21-$27`); bits 0 and 3 are never set (slot 3 uses SLOTC3ROM). The ROM reloads it from a RAM shadow: `$E1:0138` on ROM 01, `$E1:0139` on ROM 03 | VERIFIED in the running ROM (Ground, triad) |
| `$C037` is the slot DMA bank register: ROM and a GS/OS boot never touch it; Apple's SCSI.Manager sets it, increments it at bank crossings, and drops to 1 MHz around DMA | VERIFIED by usage (Ground, triad) |

## Hypothesis  <!-- Firstness -->

**One protocol, three bodies.** A mailbox-and-doorbell register interface,
specified once, implemented first as an emulated card, then as a physical card
whose bus side is an RP2350 + level shifters and whose brain is a host (later an
on-card SoM). The IIgs never knows which brain is behind the mailbox.

```
 IIgs CPU/driver ──slot bus── [bus interface] ── mailbox RAM ── [link MCU] ── backend
                                 emulator: src/slot/pythia.rs   Echo | Http(local) | SoM
```

### 1. Emulator slot bus (prerequisite; useful beyond this card)

New `src/slot.rs`:

```rust
pub trait SlotCard {
    fn devsel(&mut self, reg: u8, write: Option<u8>, now: u64) -> u8;   // $C0n0-$C0nF
    fn iosel(&mut self, off: u8, write: Option<u8>, now: u64) -> u8;    // $Cn00-$CnFF
    fn iostrobe(&mut self, off: u16, write: Option<u8>, now: u64) -> u8; // $C800-$CFFF
    fn irq(&self) -> bool { false }
    fn tick(&mut self, now: u64) {}
    fn dma(&mut self) -> Option<DmaRequest> { None }   // stage 3
    fn reset(&mut self) {}
}
```

- `System` gets `slots: [Option<Box<dyn SlotCard>>; 8]`.
- In `io_read`/`io_write`, `$C090-$C0FF` routes to card *n* when `$C02D` bit *n* is
  set (slot 6's IWM keeps `$C0E0` only while bit 6 is clear).
- `Memory::decode` gains a `Target::Slot(n, off)` for `$Cn00` and
  `$C800-$CFFF`. Rules: a card's `$C800` space becomes active after its `$Cn00`
  access, and `$CFFF` deselects it.
- Slot accesses are charged as slow (Mega II) cycles, like `Target::Io`.
- `irq_line()` ORs `slot.irq()` for each card.
- Cards run off the same tick plumbing as `sync_scc` (`src/system.rs`).

### 2. The card: registers, firmware, mailbox

**Default slot 4** (configurable). Its internal device is the mouse port, which
GS/OS doesn't need; ProDOS 8 mouse software would.

| `$C0n0+` | R | W |
|---|---|---|
| 0 STATUS | b7 event pending (any CAUSE bit, whether or not IRQs are enabled, so a polled driver works) · b6 response ready · b5 busy · b4 agent proposal waiting · b3 error · b2 link up · b1 DMA live (switch on and granted) · b0 killed | — |
| 1 CONTROL | current value | b7 IRQ enable (**0 at power-on, /RST and soft reset**; /IRQ = b7 and any CAUSE bit) · b6 soft reset (also revokes CAPS; enable with a separate write) · b0 ack: clear all CAUSE |
| 2 DOORBELL | last opcode | opcode: starts the command described by the request header in mailbox page 0 |
| 3 PAGE | page | select 2K mailbox page into `$C800-$CFFE` |
| 4 CAUSE | b0 response · b1 proposal · b2 error · b3 link | write-1-to-clear; clearing b0-b2 frees page 1 for the next card frame |
| 6 SEQ | low byte of the last card frame's seq | — |
| 7 CHALLENGE | per-boot nonce (OS randomness) | — |
| 8 CAPS | granted: b0 DMA · b1 INPUT (KEY_INJECT, MOUSE_TO) · b2 TOOLBOX | grant: CHALLENGE^`$FF`, then the bits; any other first byte revokes all. Refused (revoke only) while a proposal is outstanding |
| 9 KILL | — | `$A5` kills: drop queue and DMA, revoke CAPS, deassert IRQ, refuse work; only /RST clears it (not soft reset) |
| E VERSION | version | — |
| F ID | `'P'` (stateless: a stray read can't desync it) | — |
| 5, A-D | reserved: read 0, writes ignored; drivers write 0 | reserved |

*As built (emulator, 2026-10-06).* The card's own `$C0n0-$C0nF` is in the
card-enforced mandatory deny set, so the mediated path can never read
CHALLENGE or write CAPS. Page 1 holds one card frame at a time (not a ring).
ERROR frames carry `[code, message…]`. Op `AGENT` (`$06`) starts the agent
loop with the pending PROMPT as the goal. Reasoning-history ops: `HISTORY_READ`
(`$07`) copies the store into a `HISTORY` (`$85`) frame, `CLEAR` (`$08`) empties
it, `KEEP` (`$09`) lifts a KILL quarantine (the driver rings it only after a
hardware-`$C000` confirm). `DECLARE` (`$0A`) registers protected regions and
writable data buffers (records `[kind(0 protect, 1 writable), lo u16, hi u16]`),
accepted only before the grant latch closes and refused + audited after
(the constructors `with_protected`/`with_writable` are test shortcuts to the
same state). The flags byte is `header-version (1) << 4 | flags`;
a request with any other version nibble gets a `BAD_VERSION` error. A driver
must touch `$CFFF` after using the mailbox: firmware running from internal
`$C800` ROM otherwise
reads mailbox bytes.

- **Slot ROM `$Cn00`:** identification bytes that do *not* match the ProDOS
  block-device signature, so the ROM's boot scan skips the card. Also a small
  entry point table: identify, init, and a polled-I/O fallback.
- **Mailbox:** 16K of card RAM seen as eight 2K pages at `$C800`. Page 0 is
  the request ring and page 1 the response ring; the rest is bulk (prompt text,
  screen captures). One header format serves both directions:
  `{seq u16, op u8, flags u8, len u16, crc16}`.
- **`DECLARE`** (triad): the driver tells the card its protected regions and
  writable data buffers, accepted only before the grant latch closes. Without
  it, a physical card would protect no driver memory.
- **Ops:** `PROMPT` (append text), `GENERATE`, `CANCEL`, `TOKENS` (response
  chunk), `PROPOSE` (agent action, card → IIgs), `RESULT` (IIgs → card),
  `AUDIT_READ`.

### 3. Interrupts and the IIgs driver

- The card pulls /IRQ (pin 30, open-collector, wire-OR) for: response chunk
  ready, agent proposal, error, link change.
- The **driver** is written in 65816 and assembled by our own `src/asm.rs`. It
  installs a handler through the system interrupt chain. Under GS/OS: `BindInt`
  (`$2031`) with VRN `$17` (IRQ.OTHER), plus an ALLOC_INT handler as Apple
  TN GS/OS #9 requires. Under ProDOS 8: MLI `$40`/`$41`. Handlers start with
  `CLD`. (Verified against GS/OS Reference Vol. 1 and the TN by Ground.)
- The handler's job:
  1. read STATUS; if not ours, return carry set (pass along)
  2. read CAUSE and copy the response chunk to a ring in IIgs RAM
  3. write ack, return carry clear
- Target: under 200 cycles in the handler; heavy work happens later, in a
  run-queue or heartbeat task.
- **First front end:** a Classic Desk Accessory or NDA "Ask" window. It's
  usable from any GS/OS app without a full app.

### 4. Agent mode and gating

**Perception: vision over the display output** (decided by Maddy, 2026-10-06).
The agent sees what the user sees: the card captures the *video output*, not
video memory over the bus. On hardware that is an RGB frame grabber fed from the
IIgs video port (J18, sheet 3: analog red, green, blue and sync) through a
pass-through cable to the monitor; in the emulator, `SlotCard::video_frame()`
receives each finished framebuffer (`System::fb`). Capture is passive: no bus
cycles, no side effects, correct in every video mode including the border.
The agent loop: frame + goal + recent actions → vision model → one action from
the vocabulary below (a JSON tool call) → mediated execution → next frame.

**Scratch space: reasoning history** (Maddy, 2026-10-06). The agent keeps a
working memory on the card, separate from the audit log:
- One record per step: goal, frame reference (hash + thumbnail), the model's
  reasoning text, proposed action, verdict, result.
- **Card-side only.** The bus can read it (`HISTORY_READ`, paged through the
  mailbox) but nothing on the bus can write it; only the card's agent loop
  appends. It is model-written and so untrusted, like screen content: it feeds
  the model's next prompt, never the capability or policy path.
- **Bounded:** a ring with compaction. Older steps fold into a running digest;
  the prompt carries the digest plus the last N steps.
- **Lifetime:** survives /RST and keeps feeding the prompt. **KILL quarantines
  it** (triad): still readable for forensics, but left out of every prompt
  until the user KEEPs or CLEARs it through a hardware-keyboard confirm. Without
  this, KILL → reset → resume would replay whatever injected screen text caused
  the misbehaviour; KILL has to stop the cause, not just the instance. Cleared by
  `CLEAR` or a power cycle.
- `HISTORY_READ` copies into a mailbox page (never maps the store); `CLEAR`
  and `HISTORY_READ` are refused while a proposal is outstanding.
- **Hardware:** QSPI PSRAM on the RP2350, 8 MB APS6404-class [candidate, DS to
  check].
- The **audit log** stays the trusted record of what happened; the history is
  the model's own notes.

**Action vocabulary (closed set):**
- `READ_MEM`, `WRITE_MEM`
- `SOFT_SWITCH` (address, read or write, value)
- `KEY_INJECT`
- `MOUSE_TO` (x, y, button), in display pixels
- `TOOLBOX_CALL` (tool set, call, params)

There is no "run arbitrary code."

**Mediated (default):** the card proposes an action and raises an IRQ; the
driver executes it only if policy allows, and returns the result. Policy
(revised in triad, 2026-10-06):

- **An allowlist over what is actually touched.** Every action is checked
  against its decoded physical target: after STATEREG / RAMRD / RAMWRT / ALTZP /
  language-card remapping, with `$C0xx` aliases in banks 00/01/E0/E1 folded, and
  every byte of a multi-byte access. Never against the logical address the model
  supplied.
- **Memory writes are confined by default** (triad: deferred execution).
  Any write to ordinary RAM can plant 65816 code that runs later, when no
  proposal is outstanding, and from the CPU side the card can't tell it apart
  from the driver. So `WRITE_MEM` defaults to `$E0`/`$E1` display memory plus
  data regions the driver declares at grant time.
- **Code-equivalent capabilities:** `CAP_MEMORY` (writes to all RAM outside the
  deny set), `CAP_INPUT` (typing into the monitor or BASIC is code) and
  `CAP_TOOLBOX`. Their grant prompts say so plainly. **Honest limit:** once any
  code-equivalent capability is granted, software containment is over; what
  still holds is the card's DMA policy, the physical DMA switch, and the
  grants-close-at-first-proposal latch (no new capability can be acquired). Planted code
  under `CAP_MEMORY` survives Ctrl-Reset and can re-grant non-DMA capabilities
  in the next session's window, so code-equivalent trust lasts until power-off.
- **`SOFT_SWITCH` is an enumerated allowlist of display switches**, not a
  range: never ADB `$C026`, disk `$C031`, RTC/border `$C033`/`$C034`,
  interrupt enables, or memory-map switches.
- **Reads of the I/O page are actions.** `READ_MEM` that decodes to I/O has side
  effects and is denied unless allowed.
- **A mandatory deny set** that no allowlist can lift, enforced by the *card*
  on every proposal and every DMA transaction:
  - the card's own `$C0n0-$C0nF`, `$Cn00` and `$C800-$CFFF` space
  - `$C02D` and `$C037`
  - the memory-map switches: `$C000-$C00F` writes, `$C068`, `$C080-$C08F`,
    `$C035`, `$C036`
  - the ROM's RAM shadow of `$C02D` (`$E1:0138` ROM 01, `$E1:0139` ROM 03)
  - the driver's own memory and its injected-key queue (with its pointers)
  - (Found by the interlocutor: a mediated `SOFT_SWITCH` could read the CAPS
    challenge and write the response, so the agent could grant itself DMA.)
- **Grants close when the agent starts** (triad: Ground reproduced a planted
  routine at `$0300`, reached via a RAM vector, that read the challenge and
  granted DMA). The card accepts capability grants only before the first
  `PROPOSE` since /RST, then latches them closed; only /RST reopens them (a
  CONTROL soft reset does not). You grant at session start, before the agent
  exists, so code the agent plants later can never grant anything, whatever
  else it has been given.
- **DMA needs a physical arm per boot** (triad: RAM survives /RST, so code planted
  in an earlier session could grant in the reopened window). The DMA switch must
  be turned off→on *after* the latest /RST, before the first proposal; merely
  being on is not enough. IIgs code cannot flip a switch, so no planted code ever
  obtains DMA. Mediated capabilities need no physical arm: code able to grant
  them is already code. In the emulator the switch is a host-only input, never
  reachable from the bus.
- **No grants while the agent is active.** The card refuses CAPS arm/grant,
  `RESULT` and `AUDIT_READ` doorbells while a proposal is outstanding or agent
  mode is running. The challenge value never reaches the backend.
- **Injected input can't confirm anything.** Confirm and grant prompts read the
  hardware keyboard (`$C000`/`$C010`) directly. `KEY_INJECT` and `MOUSE_TO` go
  through the driver's event path, so they can't satisfy them.
  `KEY_INJECT` and `TOOLBOX_CALL` are off by default, each behind a capability.
- Each allowed action can be set to "ask me", "allow silently" or "deny".
  Every proposal and its verdict goes into the card's audit log, which the
  agent can't write to; the host gets a copy too.

**DMA (gated) needs two independent keys:**
1. **Hardware:** a physical switch on the card that gates the open-collector
   drivers for /DMA and RDY. With it off, the card *cannot* take the bus,
   whatever its firmware does.
2. **Session grant:** the IIgs driver writes a per-boot challenge response
   to CAPS after a user prompt. The card can't grant itself.

With both keys present, the card requests DMA cycles. DMA is the non-mediated
path, but it is not unfiltered: the card's firmware applies the same
physical-target policy and mandatory deny set to every DMA transaction, and
**DMA may never target `$C000-$CFFF` in any bank**: no I/O, no soft switches, no
slot ROM, no `$C037`. DMA is memory-only. (Ground showed that without this, a
granted DMA moved its own bank to `$E1` and started the disk motor: a DMA grant
became total authority.) In the emulator this is
`SlotCard::dma()`; `System` steals cycles between CPU instructions and charges
them as slow cycles. Every DMA transaction is audit-logged too.

**Kill:**
- the KILL register
- a key chord the driver watches (e.g. Control-Option-Esc while the card is
  active)
- the host-side kill
- the physical DMA switch

Any one of them stops the agent.

### 5. Backends (Rust trait, shared by emulator and host bridge)

`trait Backend { fn submit(&mut self, req: Request); fn poll(&mut self) -> Option<Event>; }`

- **`Echo`:** deterministic, for tests.
- **`Http`:** an OpenAI-compatible endpoint. Test target (Maddy): LM Studio on
  the model host, `http://localhost:1234/v1/chat/completions`, model
  `qwen3.8-flash-next@q3_k_xl` (vision-language, 262K context; alternate
  `qwen/qwen3.8-27b`). Measured 2026-10-06: given an emulator frame, it read
  the Palimpsest banner back almost exactly in 6.2 s. It is a reasoning model:
  the answer arrives in `content`, the thinking in `reasoning_content`, so
  `max_tokens` needs headroom. Frames are sent as base64 PNG `image_url` parts.
  A thread keeps network latency off the emulation thread.
- The physical card's link MCU speaks the same framed protocol over USB-CDC to
  a small bridge daemon (stage 2), which is the same `Http` code.

### 6. Physical card (staged)

| Stage | Bus side | Brain | Link | Power |
|---|---|---|---|---|
| 0 | logic-analyzer capture of real slot timing on Maddy's IIgs | — | — | — |
| 1 | RP2350: PIO state machines on PH0/Q3, 74LVC245-class level shifters, open-collector drivers for /IRQ, /DMA, RDY | host | USB-C (CDC) to a companion host bridged to the model host | slot +5V, about 150-250 mA [estimate] |
| 2 | same | on-card SoM (Pi CM5 / Jetson-class) | USB/SPI between RP2350 and SoM | **external supply required:** a SoM draws 0.5-2 A at 5V, beyond any sane slot budget [estimate; IIgs PSU rating to verify from label] |

Precedent for RP2040/2350 + PIO on the Apple II bus exists in hobby cards (to
verify which ones before choosing pins). Slot accesses are 1 MHz (fact table),
so the PIO has a whole PH0 phase (about 490 ns) to answer, roomy for 150 MHz PIO.

## Consequences  <!-- Thirdness -->

**Invariants:**
- **Screen content is untrusted input.** The model reads whatever is on the
  display, including text an attacker or a document put there (prompt
  injection). So capabilities, the allowlist and the DMA keys are enforced
  outside the model, and nothing the model outputs can widen them.
- **IRQ enable is 0 after power-on and /RST.** A card asserting /IRQ before a
  driver exists hangs boot, because the ROM IRQ handler can't clear it. This
  is the first test.
- The card **never drives the data bus outside its own /DEVSEL, /IOSEL and
  /IOSTROBE cycles**, and releases `$C800` on `$CFFF`. Other cards' firmware
  depends on that convention.
- **No DMA without both keys, ever.** The physical switch is in series with the
  drivers, not a firmware flag.
- The allowlist and audit log live where the agent can't rewrite them: the
  driver's memory is on the deny list, and the card's audit ring is
  append-only from the agent's side.
- An idle installed card changes nothing: all existing `real_rom` tests
  (Diagnostic clean on ROM 01/03, GS/OS to Finder) still pass with it in slot 4.
- The emulation thread never blocks on the network: backends are polled.

**One-way doors:**
1. **The register map and mailbox protocol.** Once the driver and firmware
   ship, changing them strands software. Mitigations: an ID/version register,
   a header with op and flags, and reserved bits.
2. **The PCB bus-interface choice** (RP2350 + level shifters vs CPLD/FPGA).
3. **The slot ROM ID bytes**, which decide how the ROM and GS/OS see the card.
4. **The DMA authority model**, physical switch in particular. Retrofitting a
   hardware gate is a respin.

**What breaks elsewhere:** `Memory::decode` and `System::io_read/io_write` gain a
slot path, and every `$C1xx-$CFxx` read now consults `$C02D` and INTCXROM. Mis-
decoding breaks booting. Guard with the existing ROM and GS/OS tests.

## Grounding  <!-- Secondness -->

Each line is a RED test first, in `tests/ai_card.rs` unless noted.

1. **Slot decode** (`src/slot.rs` unit tests): with `$C02D` bit 4 set, `$C400`
   reads card ROM; with it clear, internal ROM. `$C800` goes active after a
   `$C4xx` access and deselects on `$CFFF`.
2. **No regression:** `cargo test --release --test real_rom` stays green with an
   idle Pythia card in slot 4.
3. **Reset-safe IRQ:** after reset, card events never assert IRQ until CONTROL
   b7 is set; ROM 01 boots GS/OS to the Finder with the card present and busy.
4. **Mailbox round trip (Echo backend):** a 65816 test program, assembled with
   `iigs::asm`, sends PROMPT and GENERATE, takes response chunks in its IRQ
   handler, and writes the echoed tokens to the text screen. The test reads
   `$0400`.
5. **Mediated agent:** an allowed `SOFT_SWITCH $C051` is executed by the driver
   (text mode on). A denied `SOFT_SWITCH $C0E9` (disk motor) is refused, shows in
   the audit log, and **never appears** in `io_log`.
6. **DMA gating:** with the switch off, a DMA request never touches memory. With
   the switch on but no grant: denied and logged. With both: a write to
   `$E1:2000` lands, CPU progress pauses by exactly the stolen cycles, and the
   timing tests in `machine::speed_tests` still pass when DMA is idle.
7. **Kill:** KILL `$A5` deasserts IRQ within one instruction, drops queued
   proposals, and refuses new ones until reset.
8. **Http backend** (ignored by default, needs a server): streams tokens from an
   OpenAI-compatible endpoint into the mailbox without stalling `run_frame`.
   Assert frame time stays under 1 ms with a 2 s network latency injected.
9. **Vision tap:** `video_frame()` delivers the same pixels as `System::fb`, at
   one call per emulated frame, and causes zero bus accesses (`io_log` unchanged).
10. **Vision round trip** (ignored by default, needs the model host): the Http backend
    sends the Palimpsest boot frame to `qwen3.8-flash-next@q3_k_xl` and the
    reply contains `PALIMPSEST`.
11. **Agent loop end to end** (ignored, needs the model host): with KEY_INJECT granted,
    the goal "show system information" on the Palimpsest monitor leads the agent
    to type `I` + Return; the screen then shows `RAM:`.
12. **Reasoning history:** each agent step appends one record; bus writes to
    the history are impossible (no register or mailbox path reaches it); it
    stays within its byte budget by compaction; it survives KILL and /RST and
    is emptied by `CLEAR`; `HISTORY_READ` returns it through the mailbox.
13. **Stage 0 hardware check, before any PCB:** capture /DEVSEL, PH0, Q3 and the
   data bus on the real IIgs and confirm the slot access window is ≥ 400 ns.

**Gates:** `cargo test --release`; `cargo build --release` with no warnings.

**Falsifiers:**
- Stage 0 finds a slot window too tight for PIO through level shifters. Then
  the bus side moves to a CPLD/FPGA.
- GS/OS can't host the driver's interrupt handler at the needed latency. Then
  a Classic Desk Accessory polling at VBL becomes the fallback; it's slower,
  but the protocol is unchanged.

## Open

- The four [GK] items were settled in triad (see the fact table and §3).
- **Slot choice:** slot 4 by default; revisit if Maddy uses mouse-port 8-bit
  software.
- **Front end:** CDA "Ask" first; a full GS/OS desktop app later.
- **Model behavior** (prompting, tool schemas for agent mode) beyond the
  smoke tests above gets its own inquiry once the bus exists.
- **Pointer input on hardware:** the emulator can steer the pointer through ADB
  (`Machine::mouse_to`), but a physical card has no ADB access. Options: the
  driver posts mouse events through the Event Manager, or an ADB tap on the card.
- **Frame grabber hardware** (ADC speed, sync recovery for 15.7 kHz RGB) is a
  stage 1b item; its own bench check joins stage 0.
- **Out of scope:** the PCB layout itself, enclosure and bracket mechanics,
  networking from the card directly (no TCP stack on the card in stage 1).
- **Name:** Pythia (decided) — module `src/slot/pythia.rs`, slot ROM ID string `PYTHIA`.
