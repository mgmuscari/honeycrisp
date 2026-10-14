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
with every subdirectory. `.py` files and the usual text files (`.txt`,
`.csv`, `.json`, `.md`, `.cfg`, `.ini`, `.dat`) are TXT (`$04`); the
rest are BIN (`$06`). Files and directories whose names start with `.`,
and `__pycache__`, are left out.

The disk's root holds at most 50 files and folders. ProDOS's volume
directory is four blocks, 51 entries, and the name map takes one. A
folder holds any number.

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
  `1`. A reader that meets a version it doesn't know treats the
  directory as having no map.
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

## Why PYNAMES

It is a valid ProDOS name with no extension, so no `.py` module's
spelling is ever it. If a data file or a package directory would be
spelled `PYNAMES` by default, the tool gives that file another name and
the map records it.

The reader is `src/prodos.rs`, which is also the tests' oracle for the
ROM's.
