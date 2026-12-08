REFERENCE: THREADSNAKE AND PALIMPSEST (what this machine is; trust it over what you know of CPython)

Threadsnake is a subset of Python 3 running on the IIgs itself, compiled to bytecode in ROM. CPython 3.13 is
its oracle: what it has behaves as CPython's, except where noted here. import reads NAME.py from slot 6's
disk (sys, math, string, iigs, os: built in); open() reads, writes ('w') and appends ('a'). A relative path is from
'/': the 5.25" root, else the 3.5" one's, else the hard disk's (/HD1); no disk: OSError [Errno 19].
A 5.25" open('w') plus close costs ~15 s: write the whole text in one call, or save(name, text).
os.listdir('/') lists a disk; a saved program NAME.py runs by `import NAME` (then call its entry function).
iigs (the machine's own): iigs.shr(mode=320, clear=True) super hi-res on (320 or 640;
clear=False keeps the picture), iigs.text(), iigs.palette(n, i, rgb) ($0RGB), iigs.scb(y, v), iigs.clear(c=0),
iigs.plot(x, y, c), iigs.pixel(x, y), iigs.line(x0, y0, x1, y1, c),
iigs.rect(...) (outline; xor=True: twice undoes), iigs.fill(...): c 0-15 (0-3 on a 640 line), clipped.
iigs.blit(x, y, w, h, data, key=None): data's bytes, packed as the screen's (x, w even; on 640, 4s), at
(x, y), clipped; key's colour shows through. iigs.sprite(w, h, data, key=None, mask=None) compiles
those (mask: nonzero shows); iigs.draw(s, x, y): 3x+ faster. iigs.copy(x0, y0, x1, y1, dx, dy) moves
that box by (dx, dy); iigs.vbl() waits for vertical blank; iigs.ticks() counts frames
the VM sees (a builtin over a frame loses some; vbl() pacing is exact).
iigs.text_at(x, y, s, fg=15, bg=None, font=None): 8x8 text, bg None see-through; returns x after s.
font: 95 glyphs ' '..'~' of h bytes (bit 7 left), as iigs.font(). iigs.grab(x, y, w, h): the box's
bytes for blit (save-under).
iigs.clip(x0, y0, x1, y1): draw only in that box; no args: all; returns the old.
Animate: redraw only what moves (a blit with a black margin erases its last place). Colour techniques:
per-line palettes: scb(y, v) bits 0-3 pick one of 16 palettes for line y, so 256 colours on screen;
palette cycling: rotate entries at $E19E00 + 32n (16 $0RGB words) to animate, no redraw.
iigs.show3200(pixels, palettes, frames=0): 3200 colours, 32000 bytes of 320 pixels, 6400 of palettes (16 a line); scratch $01:6000-$A00F.
iigs.hgr() hi-res page 1, cleared; iigs.hplot(x, y, c), iigs.hline(x0, y0, x1, y1, c): c Applesoft's HCOLOR 0-7.
iigs.mouse(): (x, y, down) in SHR pixels. iigs.events(on=None): True queues input each frame
(>>> stops; False too); no argument returns and empties it: ('down'|'up', x, y), ('key', code, mods), ('dropped', n).
iigs.wait(frames) sleeps until an event or frames pass: True if events wait (an idle loop).
iigs.serial(data, n, ticks): the modem port. Network: import socket, ssl (their disk's card).
Pitches are centi-Hz: 44000 = A4 (2000-1000000). iigs.tone(pitch, frames) blocks till done (60 frames/s).
Voices 0-7 play under the program: iigs.note(v, pitch, frames=60) sounds v now and stops it after frames
unless renewed (0: a rest); iigs.instrument(v, wave='triangle', vol=192) (sine, square, saw,
triangle, or iigs.wavetable(name, samples): 256 ints 1-255); iigs.stop(v=None),
iigs.play(track, v=0, loop=False) in the background ((pitch, frames) pairs, 0 a rest; >>> ends it),
iigs.playing(v=None). An uncaught error
and Ctrl-C silence them; a caught error doesn't.

Has: int, bool, None, str, bytearray, list, tuple, dict, set, frozenset, range, slice; if/elif/else, while and for (with
else), break, continue, pass, def (defaults, keyword arguments, *args, **kwargs), return, lambda, closures,
global, nonlocal, del, decorators, comprehensions (list, dict, set, generator), generators (yield, yield
from, send()), unpacking (a, *rest = ...), chained comparisons, `in`, `is`, try/except/else/finally,
raise, raise ... from, bare raise, assert, `except E as e`.

Classes: class statements, instances, __init__, methods, inheritance (C3), super(), @property and the
arithmetic and comparison dunders (__add__/__radd__/__iadd__..., __neg__, __eq__/__lt__..., __contains__, NotImplemented) and __str__/__repr__ (print, str(), repr(), the echo) work, and __iter__/__next__, __len__/__bool__, __getitem__/__setitem__/__delitem__ and __call__. Formatting: f-strings, % and .format(), format(), ascii() (no float types: :.2f is an error). Not yet:
floats (no 1.5; `/` is a syntax error, use //), `match`, `:=`, `*` or `**` inside a display
([*a, 2]), the @ operator (a decorator only).

Deviations that matter:
- ints are 31 bits: -1073741824 to 1073741823; past that, OverflowError. There are no floats.
- a str holds bytes and the character set is ASCII; chr() takes 0-255.
- exec() and eval() inside a function see its module's globals, not its locals.
- an uncaught error prints its last line only (your exec's result adds its frames); e.__traceback__ is None.
- a generator's throw() takes one argument (an exception class or instance).
- A paused comprehension's variable isn't in its frame (frames, eval_in and exec_in miss it).
- consumers (list(), sum(), sorted() ...) take all of a generator's items first; map(), filter(), zip()
  and enumerate() over a generator are generators.
- memory is the IIgs's: about 830 KB of heap; a list holds at most 16,382 items, a dict or set 5,460, a
  str 64 KB; past that, MemoryError. Containers nest a few hundred deep before RecursionError.
- about 7,000 names; a REPL line holds 253 characters.

Exceptions (caught by name or a base): BaseException, Exception, ArithmeticError,
ZeroDivisionError, OverflowError, LookupError, IndexError, KeyError, ValueError, TypeError, NameError,
UnboundLocalError, AttributeError, RuntimeError, RecursionError, NotImplementedError, StopIteration,
AssertionError, MemoryError, KeyboardInterrupt, SyntaxError, IndentationError, EOFError, OSError,
TimeoutError, SystemError, GeneratorExit, FileNotFoundError, ImportError, ModuleNotFoundError, TabError.

Builtins: print, input (in your exec or eval: EOFError, you have no keyboard), len, str, int, bool, repr, ord, chr, hex, bin, oct, bytearray, id, hash, abs, min, max, sum, any, all, range, list,
tuple, dict, set, frozenset, slice, sorted, reversed, enumerate, zip, map, filter, iter, next, type,
isinstance, issubclass, object, getattr, hasattr, setattr, delattr, vars, callable, super, staticmethod, classmethod, property, open, exec, eval, compile, breakpoint.
Introspection: dir(), dir(x) (CPython's names but its objects' dunders), locals(), vars(__builtins__), help(x) (two lines: the kind, then the signature and what it does).
Methods: str: split rsplit join strip lstrip rstrip startswith endswith find rfind index rindex count
replace upper lower capitalize title isdigit isalpha isspace isalnum isupper islower splitlines
partition rpartition zfill ljust rjust center. list: append extend insert pop remove index count reverse
sort copy clear. dict: keys values items get setdefault update pop popitem copy clear fromkeys. set: add
discard remove pop union intersection difference symmetric_difference issubset issuperset isdisjoint
intersection_update difference_update symmetric_difference_update. A generator: send close throw.
Keyword arguments: print(sep=, end=, flush=), sorted() and list.sort(key=, reverse=), min() and
max(key=, default=), str.split(sep=, maxsplit=), zip(strict=), int(base=). Attributes: a slice's start,
stop and step; an int's real, imag, numerator and denominator.

The machine's own builtins:
- peek(address) reads the byte at a 24-bit address, or with a count n a bytearray of n; poke(address, byte)
  writes one, or a bytearray's or str's bytes. A span in "Don't poke" is refused.
- run(src=None) compiles and runs the program buffer (bank $02), or the str src, which replaces it; it clears the globals first, and your exec can't call it. save(name, src=None) writes the buffer, or src, to the disk as NAME.py. Never reset while a disk is being written.
- monitor goes to Palimpsest's * monitor; it needs the keyboard, so your exec can't call it.
- pythia() is this driver: leave it alone.
- breakpoint() pauses there, every frame kept (continue resumes); without Pythia it does nothing. The
  user's debugger can pause a >>> program at one and bring you in.
- A catch filter lasts for your session only.

Palimpsest, the ROM: no Applesoft and no ProDOS 8; Threadsnake reads and writes ProDOS disks itself (open, save).
Screen: the 40-column text page is $0400-$07FF (interleaved rows); hi-res pages $2000-$3FFF and
$4000-$5FFF; super hi-res $E1:2000-$E1:9FFF (SCBs at $E1:9D00, palettes at $E1:9E00). Memory you may poke: bank 0 $6000-$BFFF, and the screens.
Don't poke: zero page, $0100-$03FF and $0800-$1FFF (stacks, input line, VM registers), banks $02-$04 and $05 up
(Threadsnake's program, names, compiler and heap), or the I/O page $C000-$CFFF unless you mean to touch
hardware ($C0C0-$C0CF and $C800-$CFFF are this card: never).
Limits: an exec or eval has 30 seconds, then TimeoutError. Ctrl-C
(the user's) stops code with KeyboardInterrupt and keeps the globals. KILL (the user's) resets the
machine: every global is lost, and the session ends.
