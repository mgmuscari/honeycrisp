# hd-writer: review

**Design:** `docs/design/hd-writer.md` · **Mailbox:** `docs/reviews/hd-writer-mailbox.md` (#1–#25) · **Gated:** ecf8c89, gate.sh "fast", 1,573 passed, 0 failed

## What shipped

Threadsnake, and so Pythia's agent, writes ProDOS hard-disk partitions on the Apple SCSI card. They can be up to 65,535 blocks, with 1–16 bitmap blocks.

- **Bitmap layer** (`rom/threadsnake/pdbitmap.s`, `$FF:E9A2` up): multi-block alloc, free, give-back and free count. Each touched bitmap block is written once, in ascending order.
- **Write path:** hard-disk blocks go through the card's SmartPort WRITE BLOCK, with read-back verify. Every hard-disk block at or past the volume total gets `$2D` before the card is called.
- **Bitmap fence:** in a writer session, only `pw_bmflush` can write blocks 0–1 or the bitmap blocks. A lint enforces that it is the only caller of the unfenced `pd_wblk`.
- **The agent:** the agent catalogs hard disks, saves to `/HD1` and imports from it. Its reference names the hard disk as `/` when no floppy is in.

## What the exchange changed

- **Partition size (lead #8):** the usable size is min(STATUS size, 65,535, the header total), cached at the scan. The draft's "header equals partition" would have refused real partitions over 65,535 blocks.
- **The card doesn't bound blocks to their partition (verifier #6):** a block past one partition read the next partition's header. The `$2D` bound was added for reads and writes.
- **Write-protect:** the card ROM answers `$27` (Errno 5), not `$2B`, and STATUS never reports it. This is documented as the ROM's behaviour, not changed.
- **Bitmap fence (reviewer #13, lead #16):** a corrupt directory pointing at a bitmap block let a write overwrite the bitmap and cross-link files. This was also true on floppies on main. It's now fenced. The verifier's tests are refused with nothing written.
- **Fence state (reviewer #21):** the first fence used a flag that a stop could leave set. The flag was replaced by a separate entry point, so the fence keeps no state.
- **Prompt budget (verifier #24):** U4's reference line overran the agent's 16,000-byte prompt budget by 2 bytes. It was trimmed in ecf8c89.

## Verified

- Floppy writes are byte-identical to main, including right after a 65,535-block hard-disk write (140K `3cad159e9ea3aa12`, 800K `884b1439f582d615`).
- Power-cut harness: every snapshot passes `prodos::check` when allocations and frees cross bitmap blocks 1/2 and 10/11.
- A locked image is unchanged byte for byte.

## Not done

- **/audit is dropped.** Maddy, 2026-10-26: a single-user machine with no login has no attack surface. Malformed disks are an integrity concern, and the fence and the crash discipline cover that.
- **Unit-binding of the fence is declined** for the same reason. No reachable test was found for it.
