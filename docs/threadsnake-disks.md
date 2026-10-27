# Threadsnake disks

Threadsnake's `import` and `open()` read ProDOS disks (Tier 1 T6a). A
disk is an ordinary ProDOS volume: any ProDOS tool can list it, copy it
and write it to a floppy. One thing is added: a name map in each
directory, because Python's file names don't fit ProDOS's. This file is
the map's format. Disks people make depend on it, so it changes only by
going up a version.

## Making a disk

    honeycrisp-disk FOLDER OUT.po [--800k] [--name VOLUME]

This makes a 140K (5.25") image from a folder, or an 800K (3.5") one,
with every subdirectory. The volume and every file are dated with the host's
clock, in UTC (ProDOS has no time zone): the volume's creation date is
part of how the ROM tells two disks of one name apart before it writes. `.py` files and the usual text files (`.txt`,
`.csv`, `.json`, `.md`, `.cfg`, `.ini`, `.dat`) are TXT (`$04`); the
rest are BIN (`$06`). Files and directories whose names start with `.`,
and `__pycache__`, are left out.

The disk's root holds at most 50 files and folders. ProDOS's volume
directory is four blocks, 51 entries, and the name map takes one. A
folder holds at most 830, and its name map at most 8 KB (8,192 bytes:
about 300 files with long names). The ROM walks 64 blocks of a
directory and reads a map that size, no more; the tool refuses a folder
past either, and a map past 8 KB on a disk made another way is an
`OSError` naming its folder, never a file that isn't there.

## ProDOS names

A ProDOS name is a letter, then letters, digits and `.`, at most 15 of
them, in upper case. A Python name gets its **default spelling**:
- it is upper-cased;
- `_` becomes `.` (a Python identifier has no `.`, so this is one to
  one): `my_lib.py` is `MY.LIB.PY`;
- a package's `__init__.py` is `INIT.PY`.

When the default isn't a valid ProDOS name, or another file in the same
directory already has it, the tool chooses one. It keeps the default's
letters, digits and dots, from the first letter on, cut to fit, then a
`.N` and the extension. So `_bisect.py` becomes `BISECT.1.PY`. A name
with a space, a control character or anything beyond ASCII can't go on
a disk, and the tool says which file.

## The name map: PYNAMES

Every directory the tool makes holds a TXT file named `PYNAMES` (the
tool never gives that name to anything else). It reads:

    THREADSNAKE NAMES 1
    my_lib.py MY.LIB.PY
    _bisect.py BISECT.1.PY
    pkg PKG

- **The first line** is `THREADSNAKE NAMES` and the format's version,
  `1`, exactly, then a CR. A reader that meets any other first line (a
  version it doesn't know, or none) treats the directory as having no
  map, and reads it by the default spelling.
- **Then one line per entry** of the directory, files and directories
  alike: the Python name, one space, the ProDOS name.
- **Lines end in CR** (`$0D`), as ProDOS text does. The map's own entry
  isn't listed.

**Where a directory has a map, the map alone decides.** A Python name
it doesn't list isn't in that directory, even when a file there has the
name's default spelling. So one Python name never has two spellings.
Python names compare case-sensitively, as CPython's import does
(PEP 235).

**A directory without a map** (made by hand, in any ProDOS tool) is read
by the default spelling, compared without regard to case. So a disk of
simple names works with no map at all.

`import` and `open()` find a file the same way, one path component at a
time. `open('data/my_list.txt')` reads `DATA/MY.LIST.TXT`.

**Paths start at the disk's root.** A path is relative to the root of
the disk in slot 6, drive 1, with or without a leading `/`: `'/data.txt'`
and `'data.txt'` are the same file. A volume's name is never part of a
Threadsnake path, so `'/LIBS/data.txt'` is a folder `LIBS` on the disk,
not the volume `LIBS`. A folder may share the volume's name, which the
tool gives after the folder it was made from.
(T7a amends this for disks in the 3.5" drives; see "Volumes" below. No
path that worked here changes.)

## Volumes (T7a: the 3.5" drives)

This amends "Paths start at the disk's root" without changing any path
that worked before.

**The drives.** Three can hold a volume, in this order: slot 6 drive 1
(5.25"), then the 3.5" drives 1 and 2 (slot 5). Slot 6 drive 2 isn't
read: a Disk II can't say when its disk was swapped, so a name kept for
it would go stale.

**The root.** `/` is slot 6 drive 1 when it holds a ProDOS disk, and
otherwise the first 3.5" drive that does. It is decided at a reset's
first disk lookup and kept until the next reset. With no 5.25" disk,
the Disk II's give-up (about 3 seconds) is paid at that first lookup
only. While no volume is online at all, nothing is kept, so a disk put
in after a failed `open()` is read without a reset.

**Paths:**
- A relative path (`'data.txt'`) is the root's.
- `'/x'` is the root's `x`, as before.
- `'/VOL/...'` is volume `VOL` when a volume of that name is online and
  isn't the root. Names compare without regard to case, as ProDOS's do.
  Otherwise `VOL` is a folder in the root, as before.
- The root's own name: `'/LIBS/x.py'`, with the root named `LIBS`, is
  the root's folder `LIBS` if it has one (as before), and otherwise the
  root itself.
- Two online volumes with one name: the first in drive order is
  reachable by that name; the other isn't. ProDOS and GS/OS refuse
  duplicates too.
- The ROM never invents a volume or folder name; names come from the
  disks.

**`sys.path`** starts as `['/']`. The volumes are read lazily, so that
`import sys` never spins a drive: at a reset's first disk lookup (an
`import` from disk or an `open()`), `'/NAME'` is added for each other
online volume, in drive order, once each. Until then `sys.path` is
`['/']`. After that, the entries the ROM added follow the drives at
each lookup. A volume taken out, or swapped, loses its entry. A disk
put back in gets one entry, not another. A `'/NAME'` that is there
already is never added again. An entry a program put in `sys.path` is
never touched. `import` searches `'/'`
against the root directly, so a volume can't come before the root.

**Names are kept** for the reset. A 3.5" drive's name is checked each
time a file is opened, from its status lines (a disk in, a disk
switched) with its motor off. It is read again (its motor on) only when
its disk was taken out or changed.

## Writing (T7b)

`open(path, 'w')` and `open(path, 'a')` write text to a disk, and every
byte written is ordinary ProDOS that ProDOS 8 and GS/OS read.
- **Files:** a new file is TXT (`$04`), its lines ending in CR, ProDOS's
  text. Read back, a CR is LF again. 'w' over a file keeps its type and
  aux type, and sets its backup bit, as ProDOS does. Created and modified
  dates come from the clock: years 1940-2039, ProDOS's two digits
  (Technical Note #28).
- **Names:** a folder with a name map gets the new file's line after the
  file is made. Its ProDOS name is the default spelling where that is
  free, else the tool's rule (above), avoiding every name in the folder
  and in the map. A folder without a map (made by hand) gets no map:
  only a name whose default spelling is ProDOS's can be made there.
- **Folders** grow a block when full (subfolders only). The volume's
  directory never grows: its 51 entries are the most.
- **Crash order.** Power lost between any two block writes leaves a disk
  that ProDOS reads without error:
  - a block is marked used before anything points at it;
  - a block's contents go down before the pointer to it;
  - a block is unlinked before it is freed;
  - no block the disk's entry reaches is ever rewritten: a change is
    written to new blocks, and the entry's one write swaps them in. So a
    file reads as it was or as it is now, never a mix.

  A cut can leave blocks marked used that nothing reaches, which a disk
  check can free. A block torn by the cut itself (the volume bitmap, a
  directory block) is outside this, as on ProDOS. A reset while the drive is writing can destroy the block being written, including a directory block, which can make every file in that directory unreachable. This is true of ProDOS on real hardware too. Don't reset while a disk is being written.
- **Before writing,** the ROM checks the disk is the one the file was
  opened on: its volume name and creation date, the file's entry, and
  the blocks it took. A 3.5" drive's disk-switched line is checked
  before every block. Another disk is refused, and nothing is written to
  it.
- **A full disk** is `OSError: [Errno 28] No space left on device`, and
  stays as it was: the blocks a write took before it ran out are given
  back at its close (one write per bitmap block, after the identity check and
  only when every one of them is still marked used; on another disk
  nothing is written). `save()` counts first: a program that
  can't fit, with two blocks to spare for a folder's and PYNAMES's
  growth, is refused before anything is written (T7b U12, audit A5).
- **A cross-linked file:** 'w' over a file that shares a block with
  another file or folder frees that block, and the other owner loses it,
  as ProDOS 8 does. The disk was damaged already (a disk check reports
  it); repair it before writing to it (audit A2).

## Hard disks (the Apple II SCSI Card)

With the Apple II SCSI Card fitted and a hard disk on it, each of its
ProDOS partitions is a volume after the floppy drives (five at most).
They join `sys.path` as `/NAME` by the rules above, and with no floppy
the first one is the root. Blocks are read through the card's own
firmware (its SmartPort entry), so a disk that ProDOS 8 or GS/OS reads,
Threadsnake reads.

**Hard disks are written as floppies are** (hd-writer): `open(path,
'w')` and `'a'`, and `save()`, with the same crash order and the same
refusals. A partition's bitmap is up to sixteen blocks (65,535 blocks of
volume); an allocation or a free that spans two of them writes each
bitmap block it touches once, in ascending order, so a cut between the
two leaks blocks and never frees one. Every block goes through the
card's own WRITE BLOCK and is read back. A block at or past the volume's
total (or the partition's size, whichever is less) is refused before the
card is called: the card itself doesn't keep a block inside its
partition. A locked image (a .2mg with its lock bit) refuses every
write, and nothing is written. This card's status never says a disk is
locked, so the refusal comes from its WRITE BLOCK, as an I/O error
(`OSError: [Errno 5]`), at the first write: an `open(path, 'w')` fails
at once, an `'a'` at its close. A volume bigger than 65,535 blocks isn't ProDOS's,
so a partition past that holds at most a 65,535-block volume.

## A damaged disk

A disk's own pointers aren't trusted. A directory whose chain of blocks
runs past 64 (a loop), a key block of 0 or past the volume, or a small
file's length past its one block, reads as a damaged disk. A write is
stricter (T7b U12): a directory chain whose links break (a block whose
prev link isn't the block before it, a next block outside the volume,
in any of the bitmap's blocks, or a directory block of the other kind)
refuses the write, and nothing is written. (A floppy's bitmap is one
block; a hard disk's up to sixteen, and these checks and the give-back
below cover all of them: hd-writer.) And however a pointer on the disk
leads there, a write never lands on a boot block or a bitmap block other
than as the bitmap's own update: it's refused the same way. Reading stays tolerant of broken links,
so files can still be got off a damaged disk. Each refusal is `OSError:
[Errno 5] Input/output error`, as an unreadable sector does. The drive's
motor is off after every read, however it ends. Ctrl-C (and Pythia's
KILL) stops a long read between blocks: a block takes about 17 frames,
and one that can't be read gives up in about 3 seconds (as patient as
Apple's RWTS, for worn floppies). The first read after power-on first
finds track 0 (a recalibration, about 3 seconds); Ctrl-C and KILL get
in there too, within about a fifth of a second.

## Why PYNAMES

It is a valid ProDOS name with no extension, so no `.py` module's
spelling is ever it. If a data file or a package directory would be
spelled `PYNAMES` by default, the tool gives that file another name and
the map records it.

The reader is `src/prodos.rs`, which is also the tests' oracle for the
ROM's.
