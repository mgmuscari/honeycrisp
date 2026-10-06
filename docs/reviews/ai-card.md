# Review: Pythia (ai-card) triad, 2026-10-06

Inquiry: `docs/inquiry/ai-card.md` · Branch: `feature/ai-card` (41 commits) ·
Final: `cargo test --release` → 205 pass, 0 fail, 5 ignored (live-server tests).

**Stopping condition** (named up front): Grounding criteria 1–7 each have a
RED-first test now passing; criterion 8 exists; the four [GK] facts are each
verified or refuted; `real_rom` green. Met. Criteria 9–12 were added mid-run by
Maddy's decisions and also landed. Criterion 13 (real-IIgs bus timing) needs
hardware.

## What exists

- `src/slot.rs`: slot bus. Routes `$C0n0-F`, `$Cn00` and `$C800` (armed by a
  selected `$Cn00` access, released by `$CFFF`) by `$C02D`; slow-cycle charging;
  OR'd card IRQ.
- `src/slot/pythia.rs` (+ `backend.rs`, `http.rs`): the card.
  - registers and mailbox, with a versioned header
  - slot ROM; every byte the ROM reads is pinned
  - Echo and Http backends (OpenAI-compatible, vision)
  - mediated agent actions, an audit log, KILL, two-key DMA, reasoning history,
    DECLARE, and one trust window
- `src/pythia_host.rs`: reference host driver.
  - boots ROM 01 to Applesoft
  - installs a KSW input hook, so agent keys come from a driver queue and never
    from `$C000`
  - pumps proposals
- CLI `--pythia` / `--agent "<goal>"` / `--agent-steps`; a launcher checkbox and
  goal field.
- `tests/ai_card.rs`, plus card-selected boots in `tests/real_rom.rs`.
- Rtc::fix_checksum: the BRAM checksum.

**Live, against qwen3.8 on the model host:**
- vision read of the boot screen (4.2 s)
- the agent typing `INFO⏎` into Palimpsest (2 of 3 runs)
- the agent typing `PRINT 4` into Applesoft

## Facts settled by the Ground

| Claim | Verdict | Decided by |
|---|---|---|
| `$C02D` bit *n* = card in slot *n* | VERIFIED; also a RAM shadow at `$E1:0138` (ROM 01) / `$E1:0139` (ROM 03) | ROM code at `FF:B715` |
| `$C037` = DMA bank | VERIFIED | Apple SCSI.Manager usage; IIgs Hardware Reference |
| Slot pin 35 = M2B0 | REFUTED: slot 3 only; CREF on slot 7; NC elsewhere | sheet 7 |
| GS/OS interrupt install | BindInt `$2031`, VRN `$17`, plus ALLOC_INT; ProDOS 8 MLI `$40/$41` | GS/OS Ref Vol 1, TN #9 |
| BRAM checksum | derived: rol16 sum `$FA..$00` → `$FC`; XOR `$AAAA` → `$FE` | reproduces both ROMs' defaults |
| ID bytes read at boot | `$Cn00/01/05/FB`, ROM 01 also `$0B/$0C` | spy card, full GS/OS boots |
| DMA can reach I/O on real HW | yes (at 1 MHz) | Hardware Reference |

## Findings that changed what shipped

1. **The policy was a deny list over logical addresses** (Interlocutor, root).
   With STATEREG remapping, `$C0xx` aliases, side-effecting reads and code-like
   actions, the vocabulary composed to arbitrary code.
   → An allowlist over what is actually touched, plus a card-enforced
   mandatory deny set.
2. **The agent could grant itself DMA.** It read CHALLENGE through a mediated
   `SOFT_SWITCH`, then wrote CAPS. Ground reproduced it: an agent DMA wrote `$DEAD`.
   → The card refuses any proposal that touches its own window.
3. **A granted DMA was total authority.** It rewrote `$C037` and started the
   disk motor (Ground).
   → DMA is memory-only, never `$C000-$CFFF`, enforced by the card, because
   real hardware allows it.
4. **Deferred execution.** Code planted via `WRITE_MEM`, reached through a
   vector, ran later and self-granted (Ground: CAPS=`$01`).
   → `WRITE_MEM` defaults to `$E0/$E1` display memory. `CAP_MEMORY`,
   `CAP_INPUT` and `CAP_TOOLBOX` are declared code-equivalent. Grants latch
   closed at the first proposal since /RST.
5. **RAM survives /RST,** so planted code could grant in the reopened window.
   → DMA needs a physical off→on switch edge after each /RST.
6. **History surviving KILL** would replay injected screen text after
   resume.
   → KILL quarantines the history until a hardware-key KEEP or CLEAR.
7. **Trust-widening ops had drifted:** four hand-copied conditions, and KEEP
   had none.
   → One `trust_window_open()` gates CAPS, the DMA arm, DECLARE and KEEP.
8. **A physical card couldn't learn the driver's regions.**
   → A `DECLARE` op, accepted only inside the trust window.
9. **Test 11 contradicted the `$C000` confirm rule.**
   → Injected input goes through driver-owned queues only: the Palimpsest
   type-ahead queue, and a KSW hook on the real ROM.
10. **The "idle card changes nothing" test was vacuous:** default BRAM leaves
    slot 4 internal.
    → Card-selected boots, both via the forced shadow and via the derived BRAM
    checksum.
11. **A per-frame video copy** stalled the emulator up to 74 ms under load.
    → Pull-based tap: zero work on idle frames.

**Rulings that went the Proposer's way:**
- RESULT stays allowed while a proposal is outstanding (otherwise deadlock).
- The responsiveness test measures time inside card calls, not whole frames
  (host jitter).

## Honest limits (in the doc)

- Once any code-equivalent capability is granted, software containment is over.
  What still holds: the card's DMA policy, the physical arm, and the trust latch.
  Planted code survives Ctrl-Reset, so that trust lasts until power-off.
- Agent reliability is model-bound: qwen3.8's first step takes 40–170 s, and 1
  run in 3 spent its whole token budget reasoning. Prompt and budget tuning
  belongs to the model-behavior inquiry.

## Open

- **DMA switch:** primitives only. No UI throws it, so DMA can't arm in the
  running app.
- **No product GS/OS driver:** BindInt, PostEvent input and the CDA "Ask" UI
  are not built.
- **The KSW hook spins on its queue,** so the physical keyboard is inert while
  the agent drives; a shipping driver should chain.
- **Hardware stages 0–2:** bus capture, RP2350 board, frame grabber, SoM power.
- **Pointer input on hardware:** there is no ADB path from the card.
