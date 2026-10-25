# Review: hard disks (the Apple II SCSI Card rev C)

Design: `docs/design/scsi-hard-disk.md`. Research: `docs/research/harddisk.md`
(cards) and `docs/research/harddisk-drive.md` (the ProDrive 40S). Branch
`feature/scsi-hard-disk`, final tip 179e8ab; gate.sh passed at bcfd5ae, plus
the selector pin at 179e8ab. The exchange is in `scsi-hard-disk-mailbox.md`.
A few entry numbers collide (two #1s, two #40s), so cite by author.

## What exists

- **The NCR 5380** (`src/scsi/ncr5380.rs`), from SP-1051, signal-level.
- **A SCSI-1/CCS disk target** (`src/scsi/disk.rs`) that answers INQUIRY as
  a Quantum ProDrive 40S, from its manual.
- **Its mechanics** (U5b), timed from the manual:
  - zoned geometry, the seek curve (6/19/35 ms; the curve is fitted [INF]),
    rotation, head switch and skews;
  - the 64K DisCache, and the spin-up.
- **Its sound** (U7b): seek clicks from the actuator's current steps, the
  spindle at 61 Hz. Mixed after the IIgs audio stage; `--no-drive-sound`
  turns it off.
- **Images** (`src/scsi/apm.rs`):
  - raw Apple Partition Map disks;
  - .hdv/.po/.2mg wrapped, and stripped exactly on save;
  - raw disks labelled as such;
  - New Blank Hard Disk, with the 40SC's 82,020 blocks as the default.
- **The card** (`src/slot/scsi.rs`):
  - Table 2-1, banked 8K RAM and 16K ROM, under the user's 341-0437-A;
  - fitted only when a disk is attached;
  - a drive changes only with the power off.
- **Front ends:**
  - CLI: `--hd`, `--hd-id`, `--scsi-slot`, `--scsi-rom`, and writeback via
    an atomic, symlink-following save;
  - the launcher's Hard disks row;
  - web: attach, remember (IndexedDB v1, keys hd0-hd6), Save, New Blank,
    and a pending-change queue behind Restart Now.
- **Threadsnake** reads every partition (/HD1, /HD2…) through the card's
  own SmartPort entry, saving and restoring the card's bank-0 footprint.

## Changed by the exchange (only what altered what shipped)

- **The Palimpsest path uses SmartPort** (reviewer #2): the ProDOS block
  entry's two units per slot couldn't reach every partition.
- **hdN means the stable SCSI ID** (#4, #15): attach refuses duplicates,
  and detach is refused mid-transfer.
- **GS/OS needs Apple's SCSI.Manager and SCSIHD.Driver** (implementer, U4);
  the generated driver isn't used. Tests install them host-side; U5 shows
  Apple's Installer writing them under GS/OS.
- **The \$C800 window stays with its owner** until \$CFFF or another
  \$Cn00. The card ROM clears its own \$C02D bit mid-routine; Hardware
  Reference ch. 8 agrees.
- **The card is fitted only with a disk attached** (verifier): an empty bus
  costs about 12 s per boot.
- **The right utilities disk was found:** Utilities 2.0 is
  High-Speed-only; Utilities 1.0 partitions for this card.
- **Mechanics and sound added mid-run** (Maddy: "this whole project is
  supposed to feel very physical"). The ProDrive 40S was chosen from Apple's
  40SC.
- **The sound's "pitch fixed with seek length" prediction failed twice and
  was dropped.** Its replacement turned out to be true by construction
  (verifier), so it's kept only as a labelled regression pin. Nothing was
  tuned to pass (the verifier re-ran the failures).
- **Web defects fixed:**
  - a real quota abort was swallowed;
  - the Hard Disks window went stale;
  - reloading lost dirty disks.
- **Desktop saves are atomic and follow symlinks** (reviewer #40.3, then
  verifier #50).
- **The stale-byte question (#40.1) settled by count:** zero \$C0n8
  accesses with DRQ low across about 2.3M transfers (boots, the Installer,
  partitioning). Both GS/OS's driver and the ROM poll DRQ. It's pinned.
- **U8 is read-only** (lead #49): Palimpsest's audited writer handles only
  single-bitmap volumes. Writes get Errno 30, and the image is unchanged.
- **Hot-swap corruption** (reviewer #54.1, reproduced by the verifier): a
  disk swapped at runtime was written at the old partition offsets.
  Applying the swap at reset was measured unsafe (card RAM survives /RST).
  Now a drive changes only with the power off, and the web queues it.
- **Apple's machine-ID bytes** (\$FBB3, \$FBBF, \$FBC0, \$FE1F) had been
  overwritten by relocated code. They're fenced back to main's values and
  pinned.
- **The gate selector** now sends `defs.s` changes to the corpus suites.

## Verified (verifier; final gate at bcfd5ae)

| Check | Result |
|---|---|
| gate.sh main, isolated clone | exit 0: lib 1013, all 26 suites, web 49+1 |
| corpus suites, explicit | tscache 2/2, tsverify 5/5 |
| The card under ROM 01/03 | P8 boots from the HD; GS/OS boots from the HD to the Finder; the Finder from floppy shows HD1-3 (discriminating check plus a no-driver control) |
| Apple's software | SCSI Diagnostic passes (and fails with one ROM byte flipped); HD Tester passes; HD SC Partition 1.0 partitions, then GS/OS initializes and mounts |
| GS/OS writes | the Installer's files read back byte-exact; GS/OS-initialized volumes remount after save and reload |
| Rate | PDMA loop 154 ticks/byte, as derived from the ROM; 43.5 KB/s with mechanics against 46.1 KB/s without |
| Mechanics | every constant checked against the ProDrive manual's pages |
| Threadsnake | /HD1 root, /HD2 import, listdir, Errno 30 on write, the footprint pin (it bites when a restore is removed) |
| Web | e2e 31/31 (muted), node 146/146 |
| Lead's run of the shipped binary (f1ebf71) | GS/OS Finder showing System.Disk, HD1 and HD2; `import hello` from the hard disk; `os.listdir('/HD2')` |

## Known limits and open items

- **Threadsnake can't write hard disks yet:** its writer needs multi-block
  bitmaps. That's a follow-up unit with its own write audit.
- **The drive sound's resonator frequencies, and whether one tone
  dominates,** are Maddy's ear call.
- **The drive counts as already spun up at power-on;** cold spin-up and the
  calibration clicks happen only after STOP/START. Whether to make cold
  start the default is a feel call, for Maddy with the sound in hand.
- **\$FB39–\$FC42 (SETTXT…CLREOP) are left unfenced:** they were filler on
  main too, and bank \$FF has no room. The selector sends only defs.s to the
  corpus suites.
- **The GS/OS transfer rate is reported, not gated.** Other image sizes use
  the 40S mechanism with cylinders scaled [INF].
- **Stock follow-ups found along the way:**
  - ProDOS 8 doesn't boot under Palimpsest's `P` (on main too);
  - whether Honeycrisp boots a full GS/OS 5.0.x set is unknown.
- **Next cards:** the CFFA v2.0; the ST225N stepper drive as a second
  mechanism.
