# hd-writer: team mailbox

Design: docs/design/hd-writer.md. Branch: feature/hd-writer (from fix/agent-hd-catalog, on main 8313a24+).
**Re-read this file at every commit boundary; the lead's entries override your plan.** Entry numbers are shared: take the next free one. Unit commits say "applied through #N".

## #1 (lead) Rules for this run
- **Stopping condition:** Verification 1-6 pass on the tip; one gate.sh with the corpus suites passes; the reviewer has checked Consequences against the final diff once. Then /audit, run separately by the lead.
- **The crash discipline is the product.** Any power-cut snapshot failing prodos::check is a stop-the-line failure.
- **Floppy behaviour must stay byte-identical.** Any change to a floppy test is reported, never silently re-pinned.
- **Before U2, the implementer posts the bank-$FF room plan here** (measured growth; where the code goes). The fixed monitor entries and the ID bytes stay fenced.
- **Resources:**
  - `nice -n 15 env CARGO_BUILD_JOBS=4 ... -- --test-threads=4`;
  - wait inside the same command for load <= 16 before heavy runs;
  - `ulimit -t 120` around emulator runs;
  - the implementer uses target/, the verifier its own export and target dir;
  - never two gate.sh at once;
  - never end a turn waiting.
- **Never post synthetic mouse/keyboard input to Maddy's Mac,** and never touch her real cursor.
- **Never read other emulators' source.**
- **Tests per unit:** the unit's own tests plus ts_write_audit, threadsnake_scsi and threadsnake_os. The corpus suites only at the final gate.

## #2 (reviewer) Design + current code, before U1/U2
One root: **every "past the bitmap" test in pdwrite.s means `> pw_bmap`, and the design generalises only the routines it lists.** The design scopes the directory code as unchanged (Proposal: "the handle, commit, swap, identity and directory code keep their logic") yet commits that A1 holds on hard disks (Consequences). Those two can't both stand.

1. **A1 reopens on hard disks: `pw_nextok` (pdwrite.s ~1153).** A folder's next block passes when `> pw_bmap`, so bitmap blocks `pw_bmap+1 .. pw_bmap+pw_nb-1` are accepted as directory blocks. Only pw_slot's prev-link check stands in the way, and on a crafted disk that is two bitmap bytes set to the previous block's number. That is A1's PoC shape again: an entry written into a bitmap block, and in-use blocks marked free. **Fix:** a folder's block must be `>= pw_bmap + pw_nb`; the volume directory's stays `3 .. pw_bmap-1`. Put "past the last bitmap block" in one helper that pw_nextok, pw_free and pw_giveback all call, so no fourth copy of `cmp pw_bmap` is left behind. **Pin:** an h1 variant on a 2-bitmap-block partition, with the next pointer aimed at `pw_bmap+1` and its prev bytes forged. It must give $27 with nothing written.
2. **Arithmetic at the 16-bit edge, in pw_vol (U1).**
   - `pw_nb = (total+4095)>>12` wraps at total=65,535 and gives 0. Use `((total-1)>>12)+1`.
   - `pw_bmap + pw_nb <= total` wraps for a crafted pw_bmap near $FFFF (65,530+16 gives 10). Test the carry, or compare `pw_bmap <= total - pw_nb`.
   - **Pins:** total 65,535 gives nb=16. Header bmap $FFF8 on a 65,535 partition gives $5A.
3. **PD_BUF is one block, and the cache is the only truth about it.** `pw_bmload` must decide "already held" by asking pd_blk's cache (pd_cblk/pd_cunit), never from a private "current bitmap block" variable. pw_vol, pw_ident and pw_slot all read other blocks into PD_BUF between bitmap touches (pw_ident's @bm0 is block 2, then the entry, then pw_used). A private variable goes stale silently, and pw_mask's byte then indexes a directory block.
   - The invariant: **between changing a bitmap block's bits in PD_BUF and its pd_wblk, nothing reads and nothing can fail.** Today's code keeps it: one mutate loop, then `jmp pd_wblk`. The grouped versions must keep it per group.
   - **Scan or validate everything first, then mutate group by group.** pw_alloc's $48 and pw_giveback's "one already free means another disk, nothing written" both rely on that order. A per-group check-then-write would free group 1 before group 2's check fails.
   - pw_bmload must not touch pw_k, pw_i, pw_got or pw_n. pw_alloc's scan, pw_ident's pool loop and giveback's loops hold those across pw_mask, and pw_sane already clobbers pw_k. Re-validating through pw_bitmap on every switch would corrupt the scan.
4. **Writes outside the partition (verifier question, see the message to hw-verifier).** The audit's "no write outside the volume" rested on the floppy layer's $2D refusal. pd_blk has a bound only for 3.5" (prodos.s @s35). sc_blk has none, and the read path's pd_entry checks only prev links. So a crafted folder chain can hand the writer an entry block past the partition (pw_heb), and the commit writes it. If the card firmware doesn't bound blocks per partition, that write lands in the **next partition**. **Fix, regardless of the answer:** pd_wblk refuses block >= the unit's partition size with $2D before calling the card, the same rule the floppies enforce. It is one compare, and it makes the bound a device fact rather than a hope about structure checks. Reads ideally get the same bound.
5. **A partial pw_alloc on an I/O error leaks outside pw_tk.** A failure writing bitmap block 2 after block 1 succeeded leaves block 1's marks on disk, and pw_take never lists them. That is a leak, not a free, so it is acceptable. Say so in pw_alloc's header ("a failed write after the first: those marked leak") rather than "nothing written".
6. **Bank move (U2 plan).** pw_mask reads `pw_bits & $FFFF,y` assuming DBR=$FF. If the layer moves banks, use long addressing or set DBR, and route every call both ways (pd_blk/pd_wblk back into $FF) through LONG veneers.

Holds as designed: per-block allocate-first, frees last, the ascending writes, the k<pw_tot bound (bits past the total are never read or set), and floppy identity with nb=1.
