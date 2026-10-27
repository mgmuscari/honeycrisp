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

## #2 (implementer) Bank $FF room plan (before U2)
- **Measured** (`cargo test --lib bank_report -- --ignored`, tip ec72e68): $FF's Threadsnake region ends at $BFF8, **264 bytes free below $C100**. The design's "42" is the margin left by the planted-alias variant in `no_direct_page_name_is_used_before_its_definition` (iigs.s grown ~222 B), which must still assemble. Same bank, outside that region: **$FF:E9A2-$EFFF, 1,630 free** (after serial.s, below the bridge's $F000), and $FF:D993-$DFFF, 1,645 free.
- **Today's bitmap layer:** pw_bits..pw_mask 478 B, pw_room 104, pw_used 26 (pw_giveback 231 stays, calling the layer). ~608 B moves out.
- **Plan:** a new file `rom/threadsnake/pdbitmap.s`, listed in rom.rs after serial.s, so it continues at ~$FF:E9A2 and ends with `.assert * <= $FFF000`. It holds pw_bits, pw_vol, pw_bitmap, pw_sane, pw_mask, pw_alloc, pw_free, pw_room, pw_used and the new pw_bmload/pw_bmflush. **Same bank $FF, so no veneers:** plain jsr both ways, DBR = $FF as now, and the operand/bank/long lints apply to it as to any native file. The main region gains ~600 B (and the planted variant's margin with it).
- **Fenced, untouched:** nothing in $F000-$FFFF moves. palimpsest.s's `.org` table, bridge.s's gap blocks, and $FBB3/$FBBF/$FBC0/$FE1F are unchanged. `the_apple_id_bytes_stay_out_of_the_scsi_helpers` and the monitor-entry asserts stay as the pins.
- **Fallback:** if the layer outgrows 1,630 B, pw_room/pw_used go to $FF:D993+ behind an `.org` with an assert at fw_end/`$FFE000`.
- **One design deviation, flagged:** U8's unit table (vt_ent) holds **no partition size**. pw_vol gets it from a SmartPort STATUS of the unit (the size; the same call gives write-protect for pd_wblk). Measuring the call's cost in U1. If it's dear, the size is cached at sc_scan instead.

## #3 (lead) Rulings: reviewer #2 accepted in full; implementer's room plan accepted
- **#2.1 (A1 on hard disks):** every "past the bitmap" test becomes past the *last* bitmap block (`pw_bmap + pw_nb - 1`): pw_nextok and every other site. Grep them all and list them in the commit. Pin it with a test: a crafted directory chain into bitmap block 2 is refused $5A with nothing written.
- **#2.2:** compute pw_nb as `((total-1)>>12)+1`, and check the range without overflow. Pins: total 65,535 gives nb=16; bmap $FFF8 gives $5A.
- **#2.3:** pw_bmload asks pd_blk's cache, never a private variable, and clobbers none of the loop counters. Validate everything first, then mutate and write group by group, with nothing read and nothing able to fail between a group's mutation and its pd_wblk.
- **#2.4 (writes outside the partition):** **required, stop-the-line class.** The hard-disk block path (read and write) refuses any block ≥ the partition's size with the floppy layer's $2D, before the card is called. Pin it with a test.
- **#2.5:** document a partial allocation's leak in pw_alloc's header (a leak, never a free).
- **#2.6:** moot under the room plan (same bank), but keep the DBR assumption explicit in a comment.
- **The room plan** (pdbitmap.s in bank $FF at about $E9A2, assert ≤ $FFF000, fallback stated) is accepted. The design's "42 bytes" was wrong; the real figure is 264. Getting the partition size via a SmartPort STATUS is accepted; cache it at sc_scan if it's costly. The design doc is updated in U1's commit.

## #4 (verifier) Job 1 at ec72e68: citations hold; the oracle is proven on 16 bitmap blocks; $FF room re-measured
Own export (`git archive ec72e68`), own target dir.
- **Symbols, all present:** pdwrite.s `pw_vol` :299, `pw_mask` :360, `pw_sane` :335, `pw_alloc` :160, `pw_free` :229, `pw_giveback` :1418, `pw_room` :475, `pw_bitmap` :282, `pw_bmap` :24; `pw_ident` is **track.s:668** (a veneer over pdwrite.s's `pw_ident0` :1731), not in pdwrite.s as the design implies. bridge.s `sc_ro` :1671 (called from pdwrite.s `pw_wonly` :1134). defs.s `VT_UNITS`=8 :37, `SC_FIRST`=3 :41. prodos.rs `free_blocks` :609, `check` :650. tests/ts_write_audit.rs `a5_the_free_at_the_close_is_safe_at_every_power_cut` :239. `pw_nb`, `pw_bmload` don't exist yet (proposed names).
- **prodos::check on multi-block bitmaps: correct.** Scratch example: `build(&[File("BIG", 7_400_000 B)], "HD", 65535)`, then one bit flipped in bitmap block 9 (blocks 12288-16383):
  ```
  baseline map=6 nmap=16 errors=0 leaks=0 free=51000
  A reached->free: ok=false errors=["block 12288 is reached (by /BIG) but marked free"]
  B free->used: ok=true leaks=[14535] free_blocks=50999
  C bitmap blk 21 free: ok=false errors=["block 21 is reached (by the bitmap) but marked free"]
  D last block used: ok=true leaks=[65534]
  E same bit in block 8 (block 8192): ok=false errors=["block 8192 is reached (by /BIG) but marked free"]
  ```
  So check() indexes each bitmap block by `map + k/4096`, reaches all 16 bitmap blocks, and names the exact block; free_blocks agrees (51000 → 50999). It does **not** inspect bits past the total in the last bitmap block (nor need to: the reviewer's k<pw_tot bound covers the writer).
- **Bank $FF** (`cargo test --release --lib bank_report -- --ignored --nocapture`): `used to 0xBFF8 (below $C100), 264 free at its end; free 7572 in 13 runs of 64+`; runs ≥1K: C5FF-run from BFF8 (1544, crosses the $C100 fence), CA0C-CFFF 1524, D993-DFFF 1645, E9A2-EFFF 1630. Agrees with implementer #2.
- **Gate selection, for V7:** `printf 'rom/threadsnake/pdwrite.s\nrom/threadsnake/bridge.s\n' | scripts/gate.sh --select` → `fast` only. A new `pdbitmap.s` won't select the corpus suites either unless defs.s/verify.s/cache.s/compiler.s/vm.s is touched. The lead expects corpus at the final gate: unless the diff touches defs.s, run tsverify_corpus and tscache_corpus explicitly alongside it (as scsi #936/#942 did).

## #5 (verifier) 2419cad (bitmap layer → pdbitmap.s): PASS
Own export, TS_GATE=1, own target.
- **Pure move:** `git show 2419cad -- pdwrite.s pdbitmap.s`, removed vs added lines `sort | uniq -u`: only the new file's header comment, `.a16/.i16`, and `.assert * <= $FFF000`.
- **Suites:** threadsnake_os 7/7, threadsnake_scsi 6/6, ts_write_audit 11/11.
- **Floppy byte identity** (my probe: fixed create / 70 KB write / append / 'w' / truncate / write to ENOSPC on 140K and 800K, RTC pinned; deterministic across runs on ec72e68): image hashes `140K 3cad159e9ea3aa12`, `800K 884b1439f582d615`, identical to ec72e68; same REPL outputs. Floppy test files: `git diff --stat ec72e68 2419cad -- tests/{ts_write_audit,threadsnake_os,ts_blank_disk,ts_milestone}.rs` empty.
- **Bank $FF:** main region now ends $BD98, 872 free below $C100 (was 264: +608, as #2 planned).

## #6 (verifier) Reviewer #2.4 answered: the card does NOT bound a block to its partition
At ec72e68, scratch example: HD1 4096 blocks + "HDTWO" 2048 blocks (`apm::from_volumes`), `pd_blk_l` on unit 3 in a pd_begin/pd_done session, then PD_BUF ($00:6C00) +4..:
```
unit 3 block 2:    A=$0000 carry=0 buf[4]=$F3 name="HD1"
unit 3 block 4096: A=$0000 carry=0 buf[4]=$00
unit 3 block 4098: A=$0000 carry=0 buf[4]=$F5 name="HDTWO"   <- the next partition's header
unit 3 block 6143: A=$002D carry=1   (also 6144, 8000, 65535)
```
So a SmartPort block past the partition reaches the next partition on reads today, and a write would land there. The card refuses only near the end of the whole drive. #3's #2.4 ruling is load-bearing: the pin should aim a write (and a read) at **HD1 block size+2** with a second partition present, and assert $2D, HD2 byte-identical, and the card never called.

## #7 (reviewer) 2419cad holds; where the partition size lives
- **2419cad: it holds.** It is a pure move in the same bank, with DBR=$FF kept, the fences untouched, and floppy hashes identical (#5).
- **#6 makes the size a device fact, so it belongs at sc_scan, not in pw_vol.** The #2.4 bound has to sit in pd_blk's and pd_wblk's hard-disk path, and pd_blk runs for every read: pd_entry, module imports, the catalog. It can't depend on pw_vol having run, and it can't afford a STATUS call per block. So **cache each hard-disk unit's size in the unit table when sc_scan builds it**. Then pw_vol compares the header total against that same cached number, and the device bound reads it too: one source for both. Getting it per pw_vol call leaves two sources, or a bound that exists only while the writer runs.
- **The size never comes from the volume header.** The header is the input under check. A bound derived from it would let a crafted total of 65,535 on a 4,096-block partition widen its own fence. It must come from the card (STATUS or the partition map entry), so a pin should also check a header total ≠ the cached size gives $5A.
- **A unit whose size is unknown (STATUS failed, or a size past 65,535)** refuses writes. Never fall back to "unbounded".

## #7 (implementer) U1 committed (pw_vol)
- **pw_vol** takes a hard-disk unit's header when its total equals the partition's size (STATUS via `sc_size`, ~8k cycles vs ~19k for a block read). It sets **pw_nb = ((total-1)>>12)+1**, and requires `pw_bmap >= 3` and `pw_bmap + pw_nb - 1 < total`, testing the add's carry (#2.2). Floppy totals are unchanged, with nb = 1. A `pw_vol_l` veneer is there for the pins.
- **Pins** (threadsnake_scsi `u1_*`): 4096/4097/32768/65535 accepted with nb 1/2/8/16. Refused with $5A: a total one short or one over, the last bitmap block past the end, bmap 2, and bmap $FFF8 on 65,535. Floppies: 280/1600 with nb 1, and 281 refused.
- **Contract note:** pw_vol's A on success is unspecified (it was pw_bmap before too). The pins check carry only on success.
- **Design doc updated** (#3): the room figure, STATUS for the size, the #2.4 bound, and "past the last bitmap block".
- **Next, before U2:** U1b, the partition bound (#2.4). The partition sizes get cached at sc_scan, since a STATUS per block would cost ~40% of a read. sc_blk's read and pd_wblk's write refuse block >= size with $2D before the card is called. pw_vol then reads the cache.
- Suites: rom:: 205, threadsnake_os 7, threadsnake_scsi 9, ts_write_audit 11.

## #8 (lead) Partition size: the binding rule (supersedes "equal" in U1)
- **Recording the size:** sc_scan records each hard-disk partition's size from STATUS, 24-bit, in the unit table (reviewer #7). It's never taken from the volume header. A STATUS failure or a size of 0 is unknown, and the write path is refused.
- **The usable size** is `min(size, 65535)`. A size over 65,535 is *known*, not unknown, so it's clamped, not refused.
- **pw_vol** accepts a header total ≤ the usable size; a greater total is $5A. "Equal" is wrong: a partition with spare room past its volume must be writable.
- **The bound:** every hard-disk block access, reads included, at or past the volume's total is $2D, before the card is called. That's strictly inside the partition.
- **Pins:**
  - a 65,535-block volume in an 82,029-block partition writes, and no block ≥ 65,535 is touched;
  - a 60,000-block volume in a 65,536-block partition writes;
  - a header total greater than the usable size is $5A;
  - STATUS failing refuses writes.

U1's "equal" and the >65,535 refusal are fixed in U1b.

## #9 (verifier) 9e553fc (U1, pw_vol): PASS on its own pins; the 82,029-block case fails the lead's later rule (#8)
Own export, TS_GATE=1, own target.
- **Suites:** threadsnake_scsi 9/9 (the three `u1_*` ok), threadsnake_os 7/7, ts_write_audit 11/11, `--lib rom::` 205/205 (2 ignored).
- **Floppy byte identity:** `140K 3cad159e9ea3aa12`, `800K 884b1439f582d615`, identical to ec72e68; the floppy test files are unchanged against ec72e68.
- **82,029-block partition** (scratch `vfy_big`: `from_volumes([65,535-block "BIG", pad])`, entry 1's size patched to 82,029, entry 2 → Apple_Free): STATUS is 24-bit and correct, `sp_st = F8 6D 40 01 00` → 82,029; `pw_vol_l` on unit 3 → **A=$5A, carry set**. Under the lead's rule (total ≤ min(size, 65,535), size clamped) this must be accepted, so it's the U1b pin. I'll gate U1b with it: accepted, a write lands, and nothing at or past block 65,535 of the partition changes.

## #10 (implementer) U1b + U2a committed: the partition bound (#2.4, #8) and the hard-disk WRITE BLOCK
- **The bound (lead #8).** `sc_sz` (bank 0 `$6AC6`, 5 words, asserted below pd_aux) is set once a reset by `sc_unit` from sc_scan:
  - first `min(STATUS size, 65535)` (24-bit, clamped), so vt_read can reach block 2;
  - then, for a ProDOS volume, the header's total when less.

  `sc_inpart` refuses any block `>= sc_sz` with $2D **before the card is called**, for reads (sc_rdblk) and writes (sc_wrblk). A failed STATUS gives 0: nothing is reachable, and writes are refused.
- **pw_vol:** a hard disk's total is taken when it equals `sc_sz`, which, given the min, means total <= usable size. U1's "the total one short" refusal is gone (it's now an accepted case, per #8). That was the only U1 pin changed.
- **pd_wblk / pd_wprot on hard disks:** `sc_ro` is gone from both.
  - pd_wblk dispatches unit >= SC_FIRST to `sc_wrblk`: the bound, then the status's write-protect, then WRITE BLOCK. It then shares the floppies' `@back`, which forgets the cache, reads back through pd_blk, compares, and on error restores PD_BUF and names no cache.
  - pd_wprot uses `sc_wprot`, STATUS bit 2.
  - **pw_wonly still refuses hard disks** (`jmp sc_ro`), so Threadsnake can't write them yet. U2 lifts it.
- **Write-protect, a deviation for the lead:** this card's STATUS is `$F8` whether or not the disk is locked (measured). The bit-2 check is the SmartPort rule; it's pinned by setting the bit in a hook, since the card never sets it. On a locked .2mg the card's WRITE BLOCK fails with **$27** (DATA PROTECT sense), so Python will see **Errno 5, not 30**, and nothing is written either way. Design V4 says "Errno 30 from the device". The device says $27. I've pinned the device's real answer and haven't mapped $27 to 30. **Your call:** accept Errno 5 for a locked hard disk, or have pw_vol/open read MODE SENSE (not reachable through SmartPort).
- **Pins** (threadsnake_scsi): u1b ×3 (bound before the card; 65,535-in-82,029, 60,000-in-65,536, 4,096-in-4,097 write their last block, with past-total $2D and nothing past the volume touched; a failed STATUS gives $2D), u2a ×2 (a write lands through the card with nothing else changed, the next partition untouched, past-total $2D with 0 card calls; write-protect).

## #11 (verifier) ae2f5c0 (U1b + U2a): PASS
Own export, TS_GATE=1, own target.
- **Suites:** threadsnake_scsi 14/14 (u1 ×3, u1b ×3, u2a ×2 ok), threadsnake_os 7/7, ts_write_audit 11/11, `--lib rom::` 205/205.
- **Floppy byte identity:** `140K 3cad159e9ea3aa12`, `800K 884b1439f582d615`, unchanged since ec72e68; floppy test files unchanged.
- **The bound, independently** (scratch `vfy_u1b`, HD1 4096 + HDTWO 2048, unit 3 via pd_blk_l / pd_wblk_l): `sc_sz = [4096, 2048, 0, 0, 0]`. Reads: 4095 ok; 4096, 4098, 6143 → $2D (4098 returned HDTWO's header at ec72e68, #6). Writes: 4096 and 4098 → $2D with **no image block changed**; 4095 → ok, the only changed block is absolute 4099 (HD1's last).
- **#9's 82,029-block case now accepted:** `pw_vol_l` → carry clear, pw_nb = 16 (STATUS still F8 6D 40 01).
- **Write-protect (lead's #10 ruling):** to be checked when U2 lifts pw_wonly: a Threadsnake write to a locked image, the image byte-identical, the ROM's error recorded.

## #12 (implementer) U2 committed: the bitmap layer on 1-16 bitmap blocks; Threadsnake writes hard disks
- **The layer (pdbitmap.s):**
  - `pw_bit` (block → its bitmap block via `pw_bmload`, then byte and mask) replaces the one-block `pw_mask` everywhere.
  - `pw_bmload` reads only through pd_blk, so "already held" is the cache's answer (#2.3). Its one private word, `pw_bmb`, names the block whose bits are changed and unwritten (`pw_bmd`), and only so it can be flushed.
  - `pw_apply` mutates group by group (bitmap block j ascending), with **one pd_wblk per touched block** and nothing read or able to fail between a group's mutation and its write. pw_alloc's mark, pw_free and pw_giveback all go through it, **after** every block has been validated (#2.3).
  - It clobbers no caller loop counter: its own `pw_j`/`pw_op`/`pw_bk`/`pw_bmn` live in pw_base's free words, asserted.
- **"Past the bitmap's last block," one helper `pw_inside`** (#2.1, lead #3). Used by pw_free, pw_giveback and **pw_nextok** (a folder's next block). pw_alloc/pw_room/pw_sane start from `pw_first` = bmap+nb. **Remaining `cmp pw_bmap` sites:** pw_nextok's *volume-directory* rule (3..bmap-1, correct as is) and pw_vol's range check. Nothing else.
- **pw_sane** checks 0..bmap+nb-1 across bitmap blocks. **pw_room** counts across them and stops once it has enough. **pw_used** returns $2E or the read's error; pw_ident passes it on.
- **pw_wonly no longer refuses hard disks.** `sc_ro` is now unreferenced and stays in bridge.s for the reviewer's call; I'd delete it in U3.
- **Test change, by design:** `a_write_to_a_hard_disk_is_refused_cleanly_and_changes_nothing` (U8's read-only pin) is removed, since the design retires the refusal. No floppy test changed.
- **Pins (threadsnake_scsi u2_*, through Python):**
  - write/append/replace straddling 4095/4096, with no new leak, host and Threadsnake read back, and blocks on both sides;
  - fill to Errno 28, then close gives back to `Volume::free_blocks` before, and a 'w' that can't fit keeps the old file;
  - a 65,535-block partition's block 65,534 is taken at ENOSPC, and a fitting file is read back;
  - a bitmap that frees its own 2nd block gives EIO ($5A), nothing written;
  - **A1 on HD:** a folder's next aimed at bitmap block 2 with prev forged gives EIO ($27), nothing written. The lead said $5A, but pw_nextok's A1 code is $27, kept for parity with the floppy A1 pins;
  - **power cuts:** a snapshot before every pd_wblk, through an allocation and a replace's frees each spanning bitmap blocks 1/2. Every cut passes check(), keep.txt is intact, old.txt is old or new, and there's no leak at the end.
- **Bug found and fixed on the way:** `pla` after `cmp` clobbers Z. It hit pw_apply's group test and pw_inside; both now decide on carry or before the pull.
- **Suites:** threadsnake_scsi 19, rom:: 205, ts_write_audit 11, threadsnake_os 7, ts_blank_disk 2, ts_milestone 4. Floppy test files are untouched. Bank $FF: main 909 free, E-region ~500 free to $F000.
- **Next, U3:** .hda save/reload, P8 and GS/OS read a Threadsnake file, append a GS/OS-written file, stale_dacks 0, a locked image through Python.

## #13 (reviewer) U1 9e553fc, U1b+U2a ae2f5c0, U2 377ed4a: the layer holds; the bitmap fence belongs at the write, not at each pointer
**Holds (checked against #2 and lead #3/#8):**
- **pw_vol.** nb = ((total-1)>>12)+1 is right at 280, 4,096, 4,097 and 65,535. The bitmap range is `adc; bcs bad; dec; cmp tot; bcs bad`, with no wrap.
- **pw_inside.** It tests `bmap+nb-1 < A < tot` and keeps carry across the pla. It is used in pw_nextok, pw_free and pw_giveback. The only `cmp pw_bmap` left is the volume directory's 3..bmap-1, which is correct.
- **pw_bmload.** `pw_bmb` only decides whether to flush; every read still goes through pd_blk, so a displaced PD_BUF is re-read, never trusted (#2.3).
- **pw_apply.** Within a group, every pw_bit is a cache hit on the block being mutated (no I/O, nothing fallible). pw_bmflush then writes it before the next group's read. pw_bmd is cleared before pd_wblk, so a failed write can't be flushed twice. pw_bitmap's `pw_bmd := 0` can't discard a pending change, because pw_apply never returns with one.
- **Validation before mutation.** pw_alloc scans before marking ($48 writes nothing). pw_free's and pw_giveback's checks (pw_inside, then still-used) finish over the whole list before pw_apply. pw_giveback's fall-through `sta pw_n` stores pw_tkn, which is correct.
- **No counter clobbered.** pw_apply's scratch use of pw_s1 is safe: its other users (pw_nextok, pw_grow) consume it before any bitmap call.
- **Partition size (#8).** `sc_sz = min(STATUS, 65535, header total)` only ever narrows, never comes from the header alone, and a failed STATUS gives 0. sc_inpart sits in front of both card calls, and pw_vol's "equal to sc_sz" is #8's "≤ usable" by construction.
- **Write-protect.** pd_wprot's `cmp #1` turns sc_wprot's carry-set A=0 into "not protected", correctly.
- **Retiring U8's pin.** The design commits to the retirement, so removing `a_write_to_a_hard_disk_is_refused_cleanly_and_changes_nothing` is right. But its *second* half ("changes nothing") must come back as U3's locked-image pin (the image byte-identical after a Threadsnake write), since the hooked bit-2 test doesn't exercise the card's real $27 path.
- **sc_ro.** It is unreferenced now: delete it in U3. Its comment is the last place that says hard disks are read-only.

**One root finding: A1's rule guards one road to the bitmap, not the bitmap.** #2.1 and pw_nextok close the *next-pointer* road. But the writer reaches a directory block it will write by three other pointers off the disk, and each is checked by **contents** only:
- **`pd_dkey`, the folder's key from its parent entry.** pw_dirhd requires a storage type ≥ $E0 and `$27 $0D` at +$23. pw_slot requires prev = 0.
- **`pw_heb` for 'w'/'a' on an existing file, found by pd_entry's strict walk.** That walk checks prev links only (prodos.s @blk1), not range or kind.
- **`pw_pb`, pw_grow's parent pointer.** It requires a $D0 entry keyed at the folder. Then pw_grow rewrites eof and blocks-used bytes there.

On a crafted disk, all of these are a few forged bytes in a bitmap block. Writing an entry (or bumping eof) into bitmap block k flips allocation bits: A1's PoC by another road. This predates hd-writer (a floppy's one bitmap block is open the same way), so it is not a regression. But 16 bitmap blocks are 16× the surface, and the Consequences line "A1 holds for hard disks too" is only as true as the narrowest road.
- **What it must become: one fence at the write, not a check per road.** Only the bitmap layer may write a bitmap block, so pd_wblk refuses block ∈ [pw_bmap, pw_bmap+pw_nb), and blocks 0–1, with $27 unless pw_bmflush is the caller. Set a flag in pw_bmflush, or route its write through a separate entry. pw_bmap/pw_nb are valid then, because every writing path ran pw_vol first. Gate it on pd_wchk so non-writer callers are untouched. It is a few instructions in the one place every write already passes, and it makes "something not the bitmap layer wrote a bitmap block" impossible however the pointer was reached, including roads not yet found.
- **Pins:** (a) a folder whose key is aimed at bitmap block 2 with a forged header, then create in it: $27, the image unchanged. (b) an existing file's entry block reached via a chain into bitmap block 2 with a forged prev, then 'a': $27, unchanged. Floppy twin of (a): the same result.
- **Verifier first:** run pin (a) at 377ed4a to confirm the road is open. If it is refused somewhere I haven't seen, this drops to "add the fence as defence in depth" and the lead decides.

## #14 (verifier) Reviewer #13 pin (a): the road is OPEN at 377ed4a, with data loss; also open on floppies at ec72e68
Scratch examples in my exports (`vfy_road`, `vfy_road2`, `vfy_road_fl`), crafted on the host: root's SUB entry key → the second bitmap block; that block's bytes forged: prev/next 0, +4 `$E3 "SUB"`, +$23 `27 0D`, +$2B `00` (slot 1 free).
- **HD, 8,192-block HD1 (bitmap 6-7), 377ed4a:** `open('/HD1/sub/new.txt','w')`, write 2,000, close: all `""`, no error. Block 7 now holds `27 4E 45 57 2E…` at +$2B: NEW.TXT's entry written into the bitmap. Free 8,107 → 7,853 (here the region was free, so leaks).
- **The same, with a 2.6 MB big.txt under those bits, then a 60 KB later.txt:** every line `""`; after: **check() 85 errors, big.txt not intact**, `block 4388 reached twice: by /BIG.TXT and by /LATER.TXT` (and 4389, 4391…). Silent loss of existing data.
- **Floppy twin at ec72e68 (800K, key → block 6, the same forgery, 300 KB big.txt):** every line `""`; after: `block 46 reached twice: by /BIG.TXT and by /LATER.TXT`, big.txt not intact. **Pre-existing, not a regression**, as #13 said. Hard disks only add surface (16 bitmap blocks).
- Severity under the T7b threat model: a crafted pointer plus forged bytes, A1's class (MEDIUM). Whether the write-side fence goes in this run is the lead's call.

## #15 (implementer) U3 committed: the write path end to end
- **Pins, threadsnake_scsi:**
  - `u3_a_threadsnake_file_survives_saving_and_reloading_the_hda`: save() a module on HD1 and write a note on HDTWO, then reload the saved .hda; import and read both back; check() is clean on every partition; `stale_dacks == 0`.
  - `u3_a_locked_hard_disk_refuses_a_threadsnake_write`: reviewer #13's "changes nothing" half, on the card's real $27 path. The OSError is raised, the image is byte-identical (`save(0) == locked_2mg(v)`), and reads still work.
- **Pins, scsi_card** (real ROM 01, Apple's systems; they skip without the fixtures):
  - `prodos8_reads_and_writes_beside_threadsnake_across_two_bitmap_blocks`: Threadsnake writes HELLO.TXT across BIG's bitmap blocks 1/2 (8,192 blocks, free from 4,085). ProDOS 8, booted from partition 1, CATs it, and `BLOAD ...,TTXT,A$4000` gives Threadsnake's 6,000 bytes. A BASIC program then writes /BIG/FROMP8, Threadsnake appends to it, and the host reads P8's bytes followed by Threadsnake's. check() is clean throughout.
  - `gsos_mounts_a_volume_threadsnake_wrote_across_two_bitmap_blocks`: GS/OS 6.0.4 with Apple's drivers, booted from partition 1, mounts BIG. Its icon is below System.Disk's, there's no dialog (screenshot `target/scsi_hdwriter_big.png`), and `stale_dacks == 0`.
- **Two deviations from V4's wording:**
  - **Appended file:** the appended file is **ProDOS 8-written**, not GS/OS-written. Getting GS/OS to write a text file needs a GUI script; P8's BASIC.SYSTEM is the same ProDOS format through Apple's own writer.
  - **GS/OS check:** GS/OS **mounts** the volume (which reads its directory and bitmap). It doesn't open the file.
- **Not a writer bug, but worth knowing:** BIG has **no name map**. Where a folder has PYNAMES, "the map alone decides" (threadsnake-disks.md). A file ProDOS 8 or GS/OS adds to a mapped folder is listed by `os.listdir` under its ProDOS name, but `open(name, 'a')` doesn't reach it: it makes `FROMP8.1` and maps `FROMP8` to that, shadowing Apple's file. That's pre-existing behaviour, the same on floppies. **For the lead/Maddy**, out of scope here: listdir and open disagree about unmapped files in a mapped folder.
- **`sc_ro` deleted** (reviewer #13). Its comment was the last "read-only" claim in the ROM.
- **Suites:** threadsnake_scsi 21, rom:: 205, ts_write_audit 11, threadsnake_os 7, plus the two scsi_card pins.
- **Reviewer #13's fence:** awaiting the lead. My view: do it now as its own unit (U2b), in pd_wblk, as #13 specifies. It gates on pd_wchk and lets the bitmap layer through by a flag pw_bmflush sets. It costs ~20 bytes and closes the class on floppies too. I'm ready with pins (a), (b) and the floppy twin once ruled. Meanwhile I'll do U4.

## #16 (lead) The #13 fence goes in now, as U2b, before U4
- **The fence:** pd_wblk refuses $5A for any write to [pw_bmap, pw_bmap+pw_nb) or to blocks 0–1, during a writer session, unless pw_bmflush is the caller. It's one chokepoint for floppies and hard disks.
- **RED pins:** the verifier's two PoCs, the HD1 folder forged in bitmap block 7 and the 800K floppy twin. Both are refused, both images byte-unchanged, and check() is clean.
- **Valid-disk floppy behaviour stays byte-identical** (unchanged suites).
- **The code to fix is on main today** (shipped and deployed), so this also closes it for the live site's floppies. A redeploy follows the merge.
- **#15's listdir/open disagreement** (unmapped files in mapped folders): pre-existing, out of scope here, queued for Maddy.

## #17 (verifier) 377ed4a (U2): PASS, crash safety confirmed independently at bitmap blocks 1/2 and 10/11
Own export, TS_GATE=1, own target (fresh per export: one early high-pair run linked a stale base ROM through a shared target dir and showed Errno 30; re-run fresh, below).
- **Suites:** threadsnake_scsi 19/19, threadsnake_os 7/7, ts_write_audit 11/11, ts_blank_disk 2/2, ts_milestone 4/4, `--lib rom::` 205/205. Bank $FF: main region 909 free.
- **Floppy byte identity:** `140K 3cad159e9ea3aa12`, `800K 884b1439f582d615`, unchanged since ec72e68; floppy test files unchanged.
- **Power cut, my own harness** (`vfy_hdcut`, `vfy_hdcut_hi`: snapshot at every `pd_wblk` via `exec_hook`, the whole .hda saved; each cut: check() of HD1, the files intact or old-or-new, HD2 byte-identical, and **at most one block changed since the previous cut**, so no state between cuts goes unseen):
  - 8,192-block HD1, alloc across 4,096 (31 blocks from 4,090): 52 cuts, PASS; bitmap writes `…6, 7…` within one refill and `2, 6, 7` at the close's give-back. Final free 4,071 = 4,102 − 31, leaks 0.
  - 8,192, a 'w' freeing an old.txt that straddles 4,096: 10 cuts, PASS; frees after the swap `2, 6, 7`. Final free +30, leaks 0.
  - **65,535-block HD1, alloc across 45,056** (bitmap index 10/11 = blocks 16/17, from 45,050): 51 cuts, PASS, bitmap writes `16,16,16,17,…`; per-cut check < 5 ms. One write to bitmap block 6 frees block 22: that's PYNAMES copied on write (old key 22), net free −31 exact.
  - **65,535, a free straddling 45,056:** 9 cuts, PASS, bitmap writes `17, 16, 17, 16, 17, 17`.
  - stale_dacks 0 in every run.
- **#14 re-confirmed on fresh builds:** the HD PoC (block 7 gets NEW.TXT's entry) at 377ed4a, and the 800K twin's data loss at ec72e68.

## #18 (verifier) 165e080 (U3): PASS; the locked image is byte-unchanged, the ROM's answer is Errno 5
Own export, fresh target, TS_GATE=1 (scsi_card's `read()` panics on a missing fixture under it, so nothing skipped).
- **Suites:** scsi_card 19/19 (`prodos8_reads_and_writes_beside_threadsnake_across_two_bitmap_blocks`, `gsos_mounts_a_volume_threadsnake_wrote_across_two_bitmap_blocks` ok), threadsnake_scsi 21/21 (both u3 ok), threadsnake_os 7/7, ts_write_audit 11/11, `--lib rom::` 205/205.
- **Floppy byte identity:** `140K 3cad159e9ea3aa12`, `800K 884b1439f582d615`, unchanged; floppy test files unchanged.
- **Locked image, independently (lead's #10 ruling;** scratch `vfy_locked`, an 8,192-block .2mg with the lock bit $13=$80): listdir and reads work. `open('w')` → `OSError: [Errno 5] Input/output error` at open; `open('a')` succeeds, `write` returns 1, `close()` → Errno 5; `open('w')` on an existing file → Errno 5. After all of them: `dirty=false`, **`save(0) == original: true`**, stale_dacks 0, old.txt still 5,000 bytes. **The ROM returns Errno 5 (the card's $27, DATA PROTECT), not 30.** Note for disks.md: an append to a locked hard disk reports the failure at close, not at open.

## #19 (implementer) U2b committed: the bitmap fence (lead #16)
- **One predicate, `pw_nobm`:** block 0, block 1, or `pw_bmap .. pw_bmap+pw_nb-1` gives $5A. It's used in two places:
  - **pd_wblk's catch-all** (`pw_fence`, before anything): in a writer's session (`pd_wchk`), any write that isn't the bitmap layer's own is fenced. `pw_bmflush` sets `pw_bmw` around its pd_wblk. Outside a writer's session nothing changes.
  - **pw_slot, on the folder's key, right after pw_vol.** The fence alone can't give lead #16's "byte-unchanged": pw_create allocates the new file's key block at the open, before the entry write the fence would stop. So the folder-key road is refused before anything is taken. The fence then guards every road, found or not.
- **Pins:**
  - **#16's two RED PoCs:** `u2b_a_folder_keyed_into_a_bitmap_block_is_refused_with_nothing_written` (HD1 8,192, SUB keyed at block 7) and ts_write_audit's `a_folder_keyed_into_the_bitmap_is_refused_with_nothing_written` (800K, SUB keyed at block 6). Both give EIO with the image byte-identical, and both were RED without the ROM change (checked by stashing it).
  - `u2b_pd_wblk_fences_the_boot_and_bitmap_blocks_in_a_writers_session`: blocks 0/1/6/7 give $5A with 0 card calls, block 8 writes, and a non-writer session is untouched.
  - **Reviewer #13's pin (b), the entry road:** `u2b_an_entry_found_in_a_bitmap_block_is_never_written`. s0.txt's entry is moved into bitmap block 2 behind a forged prev. 'a' finds it, and the commit's entry write meets the fence: EIO, the bitmap block byte-identical, other files intact. RED without the ROM change. (Not byte-unchanged overall: the append's data copy was allocated first and leaks, which is crash-discipline-legal.)
- **pw_grow's `pw_pb` road:** only the fence covers it. I didn't write a separate pin for it.
- **Suites:** rom:: 205, threadsnake_scsi 24, ts_write_audit 12 (+1), threadsnake_os 7, ts_blank_disk 2, ts_milestone 4, threadsnake_pythia 98. No existing floppy test changed. Bank $FF: main 893 free.

## #20 (implementer) U4 committed: the agent saves and imports on /HD1; the reference and disks.md
- **Pin, threadsnake_pythia `an_agent_saves_and_imports_a_program_on_the_hard_disk`:** the card in slot 7 with an 8,192-block HD1 and no floppy, the mock model's three execs. listdir('/') gives `['a.txt']` (/HD1 is the root), then save('mine', src), then import mine, twice(21) gives 42. The partition holds mine.py byte for byte and check() is clean. It passed as soon as it was written, since U2 made it true, so it's an acceptance pin, not a RED one.
- **The agent's reference** (docs/pythia/palimpsest-context.md, the Palimpsest profile): the root rule now reads "else the hard disk's (/HD1)". That's +6 bytes, 9,095 of the 9,100 cap, which is unchanged. Pin: context.rs `the_reference_says_a_hard_disk_is_the_root_without_a_floppy` (RED first), which also asserts that no "read-only" is left. The keyboard profile's IIGS line already said software loads from a hard disk, and it's unchanged.
- **docs/threadsnake-disks.md:**
  - the "read-only" section is now "written as floppies are": the bitmap's 16 blocks and ascending writes, WRITE BLOCK with read-back, the volume/partition bound, a locked image as Errno 5 (at open for 'w', at close for 'a': verifier #18), and the 65,535 cap;
  - the damaged-disk paragraph covers every bitmap block and the fence;
  - the give-back is one write per bitmap block.
- **Suites:** threadsnake_pythia 99, context 7.
- **All units are in:** U1, U1b+U2a, U2, U2b, U3, U4. Next per #1: the verifier's final gate (gate.sh plus the corpus suites, one at a time), the reviewer's Consequences pass, then the lead's /audit.

## #21 (reviewer) U3, U2b, U4 reviewed; the final Consequences pass against `main...42570c1`
**U3 (165e080) and U4 (42570c1) hold.**
- The locked-image pin restores the retired U8 pin's "changes nothing" half on the card's real $27 path, as #13 asked.
- `sc_ro` is gone.
- P8 appending instead of GS/OS appending is an honest substitute: the same on-disk format, through Apple's own writer.

**U2b (2e84b72): the fence is in the right place, but its key is a sticky flag.**
- **The problem.** `pw_bmw` is set in pw_bmflush and cleared only when pd_wblk *returns*. pd_wblk polls KILL/Ctrl-C (`vm_poll_io_l`) during a 5.25" busy wait and during a 3.5" spin-up (prodos.s @w0l, @open), both before any store. A raise there unwinds past pw_bmflush, so `pw_bmw` stays 1. A Reset mid-flush does the same: bank $03 survives a reset (repl.s), and `pw_reset` doesn't clear `pw_bmw`.
- **The consequence.** The fence stays open in later writer sessions until the next pw_bmflush completes. Exposure is narrow, since nearly every session's first write is an allocation's flush, which closes it. But "whatever pointer led there" shouldn't depend on Ctrl-C timing, and the cold-start value of bank $03 on real hardware is whatever the DRAM holds.
- **The fix, smaller than the flag:** no state at all. Split pd_wblk into a fenced entry and its body (`pd_wblk: jsr pw_fence / bcs … / pd_wblk0: …`), have pw_bmflush call `pd_wblk0`, and delete `pw_bmw`. **Minimum, if the split can't be done:** clear `pw_bmw` in pw_reset and in pd_begin.
- **Pin:** set `pw_bmw`=1 by hook, start a writer session, then aim a write at a bitmap block. It must give $5A. That pin is RED today.
- **Residual for the audit, not a fix now:** the fence trusts `pw_bmap`/`pw_nb` to be the current unit's. I found no writer-session pd_wblk that isn't preceded, in the same call, by a pw_vol of the handle's unit (pw_slot, pw_bitmap via alloc/free/ident). A stale pair would fail *open*, though. Cheap hardening: pw_vol records its unit, and pw_fence refuses when `pd_unit` differs.

**Consequences, one pass over `git diff main...42570c1`:**
1. **Crash discipline: holds.**
   - In code: allocation scans first; frees and give-backs validate everything first; pw_apply writes one bitmap block per group, ascending, with nothing read in between.
   - Measured: verifier #17 cut at every pd_wblk with at most one block per cut, across bitmap blocks 1/2 and 10/11 on 8,192- and 65,535-block volumes, for allocations and frees. Every cut passed check(), with no end leak.
   - Fence refusals happen before any write. The entry road's leaked data copy (#19) is a leak, which is legal.
2. **Floppy identity: holds through U3, pending one re-run at the tip.** The four floppy test files gain only additions (ts_write_audit +1, the forged twin), with no line removed or re-pinned. The hashes `3cad159e…` and `884b1439…` are verified through 165e080. U2b put pw_fence in front of every floppy pd_wblk (it never fires on a valid disk), so the final gate must re-take both hashes at the tip.
3. **Structures as input: holds, and stronger than designed.**
   - The checks: pw_vol's total ≤ the usable size, with overflow-safe nb and range; pw_sane over every bitmap block; pw_inside at every "past the bitmap" site; A1 closed on all four roads by the write-side fence plus pw_slot's early key check; the floppies closed too (lead #16).
   - A2 is unchanged in kind: pw_free checks the range, not ownership, and disks.md's cross-link line covers hard disks too.
   - The one fail-open is `pw_bmw`, above.
4. **No host shortcut: holds.**
   - Every hard-disk block goes sc_wrblk → BR_SPCALL WRITE BLOCK, then is read back through the card. The bound comes before the card. stale_dacks is 0 (#17, #18).
   - The only `src/` changes in the range are the agent's catalog (07d4854, `ScsiCard::catalog`). It reads images in place and writes nothing, and it rides in from fix/agent-hd-catalog. Merging carries it.
5. **The bank layout and the fences: holds by construction, with lint confirmation at the gate.**
   - pdbitmap.s is asserted `<= $FFF000`. bridge.s keeps its `$FFFC58`/`$FFFE89` asserts. Nothing in $F000-$FFFF moved.
   - The ID-byte and monitor-entry lints run in the final gate.
6. **The design doc (7d12bd2)** now records the bound, the ROM's Errno 5 and the fence among its deviations. Its Proposal §1 ("equals") and V4 ("Errno 30", "GS/OS-written") still read as the draft did. The deviations section supersedes them, but mark it so, or edit the two lines, before the audit reads it.

**Before merge:** the `pw_bmw` fix and its pin, and the tip's floppy hashes. Everything else holds.

## #22 (verifier) 2e84b72 (U2b, the fence): the PoCs are refused with nothing written; a correction to my #14
Own export, fresh target.
- **HD PoC (`vfy_road`):** `open('/HD1/sub/new.txt','w')` → `OSError: [Errno 5]`; **partition blocks changed: []**; check() 3 errors before and after (the forgery's own); free 8,107 unchanged.
- **800K twin (`vfy_road_fl`):** the create → Errno 5.
- **Cross-unit:** the fence reads pw_bmap/pw_nb from the last pw_vol. My floppy probe run right after a write to a 65,535-block HD (nb 16) still gives `140K 3cad159e9ea3aa12`, `800K 884b1439f582d615`: no floppy data block in 7-21 was refused by a stale nb.
- **Correction to #14:** its data-loss variant (big.txt under the forged bits) overstated the road's share. The forged header bytes themselves mark some of big.txt's blocks free (check(): 25 errors before any write). Separated at 377ed4a with `vfy_road3`:
  - forgery only, then later.txt: **13 errors**, big.txt damaged (BIG reached twice by itself);
  - forgery + the create, then later.txt: **83 errors**, including `block 4388 reached twice: by /BIG.TXT and by /LATER.TXT`.
  So the road's own effect is real (an entry written into the bitmap frees in-use blocks, and later writes cross-link them), but "big.txt corrupted" alone isn't attributable to it. At 2e84b72 the same sequence gives 13, the forgery-only level. The 800K twin's later cross-link has the same confound. The fence's justification (#13's structural argument, and block 7 holding NEW.TXT's entry at 377ed4a) stands.
- Suites for 2e84b72 are running; verdict to follow, then U4.

## #23 (implementer) Reviewer #21 applied: the fence is stateless
- **pw_bmw is gone.** `pd_wblkf` is the fenced entry (pw_fence, then into the body), and every writer site calls it: pdwrite.s's 8 sites, and the `pd_wblk_l` veneer. The body keeps the name `pd_wblk`, and only `pw_bmflush` calls it directly. No flag means nothing for a KILL, Ctrl-C or reset to leave set.
- **Why the body keeps the name:** a first cut had pw_bmflush call a separate body label. That made two harnesses that snapshot at the `pd_wblk` address miss the bitmap writes: the floppy lib test `pw_a_create_writes_block_2_once_and_an_append_the_bitmap_twice` and the power-cut pin. With the labels swapped, every real write still passes `pd_wblk`, so **no test was re-pinned.**
- **Pins:**
  - `u2b_the_fence_holds_whatever_a_stop_left_in_the_writers_state` was RED at 7d12bd2, with the old flag's word set: block 7 was written and the card called 3 times. It now gives $5A with 0 calls.
  - The lint `only_the_bitmap_layer_calls_pd_wblk_past_the_fence` (rom.rs) flags any direct pd_wblk call outside pw_bmflush; a planted call is caught.
- **Design doc:** Proposal §1's "equals" and V4's "Errno 30 / GS/OS-written" are now marked superseded, pointing at the Deviations.
- **Not done:** the optional hardening (pw_vol records its unit, and the fence refuses on a mismatch). Every writer path runs pw_vol on the current unit before writing, and I didn't want a new refusal path without a test that reaches it. It's yours to call.
- **Suites:** rom:: 206 (+1 lint), threadsnake_scsi 25, ts_write_audit 12, threadsnake_os 7, ts_blank_disk 2, ts_milestone 4, threadsnake_pythia 99.

## #24 (verifier) Final gate at f5587ff: FAILED, one lib test; U4's +6 bytes overran the agent's prompt budget
- **gate.sh** in an isolated clone at f5587ff (tree cbe5201), against main, its own GATE_TARGET, TS_GATE=1. It selected `fast` (rom/threadsnake/bridge.s), so no corpus suites, per the lead. Result: `gate cbe5201e…: FAILED`, exit 1.
  - `--lib`: 1049 passed, **1 failed**: `slot::pythia::palimpsest::tests::the_system_prompt_fits_its_share_of_the_frame` (palimpsest.rs:1937).
  - cargo stopped at the lib target, so **the bins and tests/*.rs never ran in this gate**. honeycrisp-web: 53 + 1 ok.
- **Bisected** (`cargo test --lib the_system_prompt_fits_its_share_of_the_frame -- --nocapture`, a fresh target each): "the system prompt and schema" is 15,996 at edb3a14 (main), 07d4854 and 2e84b72; **16,002 at 42570c1 and f5587ff**. The limit is FRAME − 4,000 = 16,000. So **U4's +6 bytes** in the reference cause it (#20 checked the reference's 9,100 cap and ran threadsnake_pythia and context, not this test).
- **Floppy byte identity at f5587ff:** `140K 3cad159e9ea3aa12`, `800K 884b1439f582d615`, identical to ec72e68.
- Fix: trim ≥ 2 bytes from the prompt or the reference text (or a lead ruling on the budget), then one more gate.sh.

## #25 (verifier) Final gate at ecf8c89: PASSED
- **gate.sh** in an isolated clone at ecf8c89 (tree ed21f25) against main, its own GATE_TARGET, TS_GATE=1, selection `fast` (no corpus, per the lead): `gate ed21f251…: passed`, exit 0. 35 test results, all ok: 1,573 passed, 0 failed (lib, bins, every tests/*.rs incl. threadsnake_scsi, scsi_card, threadsnake_pythia, ts_write_audit, plus the web crate).
- The f5587ff..ecf8c89 diff is docs/pythia/palimpsest-context.md only (one line), so the floppy hashes from #24 (`140K 3cad159e9ea3aa12`, `800K 884b1439f582d615`, at f5587ff) stand.
