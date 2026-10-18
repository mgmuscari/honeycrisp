# Audit: Threadsnake T7b's disk write path

Run on 2026-10-17 against `feature/threadsnake-t7` at HEAD 0164094
(U6–U9, U8b, U8c; U10a/U10b present but not wired).

The roles:
- a security auditor, which hunted and wrote the PoCs;
- a verifier, which executed the PoCs from its own clean export and
  build;
- a skeptical client, which rated severity against the real deployment.

The PoCs are in `docs/audits/pocs/threadsnake-t7b-audit.rs`, run as
`examples/audit.rs` with the `h1`–`h6` arguments. The rulings are in
`docs/reviews/threadsnake-t7b-mailbox.md` (#101).

**Threat model** (the client's, as amended by the lead): one user, her
own disks, no network.
- The inputs are a crafted disk or a shared program, **and naturally
  damaged media**: decades-old floppies.
- **HIGH** means silent loss of data that existed before the operation,
  reached through normal use.
- Bit rot shows up as sector checksum failures (I/O errors), not as
  silently different pointers. So a structurally wrong pointer comes
  from crafting or from a buggy writer.

## Decision

**Fix before merge:** A1 and A5, plus A3's message, A2's and A4's doc
lines, and the panic, all in **U12**. Nothing found is HIGH. Write-protect
holds. No write outside the volume was found.

| ID | Finding | Severity | Verifier | Action |
|---|---|---|---|---|
| A1 | The writer follows a directory's next pointer unchecked | MEDIUM | CONFIRMED (twice) | fix (U12) |
| A2 | 'w' over a cross-linked file frees the other owner's block | LOW | CONFIRMED | doc line; zero-cost guard only if it covers the PoC |
| A3 | The 5.25" swap window: at most the block in flight | INFO | CONFIRMED | correct the deviation; fix the error text |
| A4 | A reset between a 5.25" block's two sectors: a mixed directory entry | ≤MEDIUM, UNVERIFIED | CAN'T EXECUTE | deviation line; tracked |
| A5 | A failed write on a full disk leaks its blocks; the disk stays full | LOW | auditor's run (h5); not re-run by the verifier | fix (U12) |
| A6 | Write-protect bypass | NONE | auditor's run (h6) | none |
| INFO | `prodos::Volume` panics on an out-of-range pointer | INFO | CONFIRMED; test callers only | return an error (U12) |

## Findings

### A1: the writer follows a directory chain unchecked (MEDIUM, CONFIRMED)
- **The bug:** `pw_slot` (pdwrite.s) follows a directory block's next
  pointer without the checks `prodos::check` applies.
- **PoC `h1`:** one bad word, block 2's next pointer aimed at the bitmap
  (block 6).
- **Output (verifier):**
  - after one open('w')+close, bitmap block 6 holds a directory entry:
    `07 4E 45 57 2E 54 5A 54 … E3`, "NEW.TZT", with one bit later set by
    an allocation;
  - 25 in-use blocks are now marked free;
  - a second write (`'Q'*20000`) overwrote them, damaging **8 of 11 files**
    (f3–f10; f7 gives OSError 5);
  - check() reports 32 errors;
  - **no error at the REPL at any point.**
- **Why MEDIUM, not HIGH:** the input is a structurally wrong pointer, which
  rot doesn't produce. Why not LOW: one word cost eight files, silently,
  and it contradicts the writer's own "refused, nothing written" header.
- **Remediation (S):** every directory-chain walk in the writer applies
  check()'s rules (next < total; not a volume-directory or bitmap block;
  the block's prev equals the block we came from), else $27 with
  nothing written. Pins: h1, and a one-bit flip (3→7).

### A2: freeing a cross-linked block (LOW, CONFIRMED)
- **PoC `h2`:** a.txt's block list includes folder SUB's key block. A 'w'
  over a.txt freed it, and a later write reused it as b.txt's index
  block. `open('sub/keep.txt')` then gives OSError 5.
- **LOW:** the disk was already damaged (check() flags it beforehand), and
  ProDOS 8's DESTROY behaves the same (asserted, not run).
- **Remediation:** a disks.md line. A zero-cost guard (a header-signature
  check on blocks the free already reads) only if it covers the PoC.

### A3: the 5.25" swap window (INFO, CONFIRMED)
- **The mechanism:** fw_write hands the writer 512 bytes per call, and the
  identity check runs per call. So a Disk II swapped mid-write loses at
  most the block in flight, not the 16 blocks #24 assumed.
- **PoC `h3`:**
  - swap after 1 session: victim block 9 changed;
  - after 3 or 8: no change;
  - check() clean every time.
- **The user sees `OSError [Errno 5]`,** not "disk switched".
- **Caveat:** the comparison is at image level, which can't show a torn
  sector.

### A4: a half-new block 2 on the 5.25" (UNVERIFIED, capped at MEDIUM)
- **The hypothesis:** a reset between a 5.25" block's two sectors leaves
  both sectors valid, so the block is readable but mixed. Entry slot 6
  straddles byte 256. After a 'w' that moves a key block across 256, the
  entry's key could point at another file's block, and a later 'w' then
  frees it (A2's path).
- **Not executed.** The splice harness wasn't completed.
- **Remediation:** a deviation line now, and Open: verify with a splice
  harness and ProDOS 8 CAT/VERIFY.

### A5: a full disk leaks (LOW)
- **PoC `h5`:** a 140K disk with 10 blocks free. A create, an 'a' and a
  'w' of 8,000 bytes each raise `OSError [Errno 28]`.
  - **No data lost:** old.txt and the filler file are intact, check()
    reports no errors, and a 'w' whose copy doesn't fit keeps the old
    file.
  - **But free space goes 10 → 0** (`after a 2nd try: free 0 errors 0
    leaks 10`). Neither ProDOS 8 nor GS/OS reclaims leaked blocks, so the
    disk is full in practice.
- **Remediation (S), refined by the client:**
  1. save() pre-checks free space and refuses before allocating anything;
  2. close frees the unlinked blocks after a clean error, behind the
     identity check, with the swap and power-cut pins re-run against
     this new free path.

  Ship (1) alone if (2) can't be made safe cheaply.

### A6: write-protect (NONE)
- **PoC `h6`, both drives:**
  - protected after open, then write and close: [Errno 30], 0 nibbles,
    the image unchanged;
  - protected at open: save() and open('a') give [Errno 30] at open, 0
    nibbles.
- **Why no bypass exists:** three software checks (pd_wprot at open, then
  wrblk and the 3.5" sense before each store), and the drive itself drops
  stores to a protected disk.

### INFO: `prodos::Volume` panics
`src/prodos.rs:399` panics on an out-of-range pointer. Only prodos.rs and
rom.rs's tests call it, so no host tool can crash today. U12 changes it to
return an error.

## Read and found sound
- pd_wblk's and the bridge's range refusal ($2D past the disk), so there
  is no write outside the volume;
- pw_free's range check;
- pw_vol pinning the total to the drive's size;
- pw_grow's parent check;
- PD_DIRMAX bounding directory loops.

## Not examined
- **Torn sectors are invisible to the tests:** an unreadable sector reads
  as zeros on the 5.25" and as its old contents on the 3.5", so no reset
  test can see the tear itself. That's an emulator fidelity task (Open).
- A reset sweep at every write position for create, 'w' and PYNAMES. It
  was skipped by the lead's call: the power-cut runs (#28, #29, U8c) cover
  every state between blocks, and the mid-sector tear is documented (#48).
  The append sweep is #47.
- KILL mid-write beyond #59.
- The internals of sony.s's write timing, and the timing fidelity of the
  emulator's drive models. The 3.5" image comparison can't see a torn
  sector.
- ProDOS 8 parity for A1 and A2 (asserted, not run).
- A4's ProDOS 8 and GS/OS reaction to a mixed block 2.
- A5 was not re-run by the audit's verifier.
- The verifier and cache format (U10a/U10b), which are unwired: unreachable
  in T7b, and to be audited if Tier 2 wires them.
