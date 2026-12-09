; =====================================================================
; help()'s lines for the builtins (bank $FD; read only by pause.s bi_sig,
; through hl_doc_l): one per builtin k, in bi_names' order (objects.s),
; length-prefixed, 0 for a hidden one (<name>). A line is what help(x)
; prints under its first: the signature, in CPython's inspect style (or
; its docstring's, for a builtin with two forms), then ' -- ' and what it
; does, as docs/pythia/palimpsest-context.md says it. rom.rs checks there
; is one per builtin, each a program can reach has one, and they agree
; with that reference.
; =====================================================================

; r0 = builtin A's help line (a str), or None (it has none).
; Entry A16 I16, DBR = $FD (the LONG); exit A16 I16. A, X, Y, m0, m1 clobbered.
        LONG hl_doc_l, hl_doc
hl_doc:
        sta m0                  ; m0: entries still to pass
        ldx #$0000
@skip:  lda m0
        beq @at
        lda hl_text,x
        and #$00FF
        sta m1
        txa
        sec
        adc m1
        tax
        dec m0
        bra @skip
@at:    lda hl_text,x
        and #$00FF
        bne @mk
        lda #C_NONE
        sta r0
        stz r0+2
        rts
@mk:    phx
        jsl str_new_l           ; p0 = a str of A characters
        plx
        ldy #4
        lda [p0],y
        sta m1                  ; m1: characters still to copy
        ldy #6
@c:     M8
        lda hl_text+1,x
        sta [p0],y
        M16
        inx
        iny
        dec m1
        bne @c
        lda p0
        sta r0
        lda p0+2
        sta r0+2
        rts

hl_text:
        .byte 100,"print(*args, sep=' ', end='\\n', flush=False) -- print the values' str()s, sep between them, then end"
        .byte 49,"len(obj, /) -- the number of items in a container"
        .byte 54,"str(object='') -- object as a str (its __str__), or ''"
        .byte 100,"peek(address), peek(address, n) -- the byte at a 24-bit address, or a bytearray of the n bytes there"
        .byte 120,"poke(address, byte), poke(address, data) -- write a byte (0-255), or a bytearray's or str's bytes, from a 24-bit address"
        .byte 134,"run(src=None) -- clear the globals, then compile and run the program buffer, or the str src (which replaces it); an exec can't call it"
        .byte 84,"monitor() -- Palimpsest's * monitor; it needs the keyboard, so an exec can't call it"
        .byte 90,"range(stop), range(start, stop[, step]) -- the ints from start (0) up to stop, by step (1)"
        .byte 54,"list(iterable=(), /) -- a new list of iterable's items"
        .byte 52,"tuple(iterable=(), /) -- a tuple of iterable's items"
        .byte 79,"slice(stop), slice(start, stop[, step]) -- a slice, as a[start:stop:step] takes"
        .byte 99,"dict(iterable=(), /, **kwargs) -- a new dict from a mapping or (key, value) pairs, and the keywords"
        .byte 52,"set(iterable=(), /) -- a new set of iterable's items"
        .byte 65,"frozenset(iterable=(), /) -- an immutable set of iterable's items"
        .byte 40,"hash(obj, /) -- obj's hash value, an int"
        .byte 91,"sorted(iterable, /, *, key=None, reverse=False) -- a new list of iterable's items, in order"
        .byte 70,"reversed(sequence, /) -- an iterator over sequence's items, last first"
        .byte 66,"enumerate(iterable, start=0) -- an iterator of (index, item) pairs"
        .byte 82,"zip(*iterables, strict=False) -- an iterator of tuples, an item from each iterable"
        .byte 101,"min(iterable, *[, default=obj, key=func]), min(arg1, arg2, *args, *[, key=func]) -- the smallest item"
        .byte 100,"max(iterable, *[, default=obj, key=func]), max(arg1, arg2, *args, *[, key=func]) -- the largest item"
        .byte 50,"sum(iterable, /, start=0) -- start plus every item"
        .byte 44,"any(iterable, /) -- True if any item is true"
        .byte 66,"all(iterable, /) -- True if every item is true (or there are none)"
        .byte 31,"abs(x, /) -- x's absolute value"
        .byte 102,"isinstance(obj, class_or_tuple, /) -- whether obj is an instance of the class (or of one in the tuple)"
        .byte 53,"repr(obj, /) -- obj's printable representation, a str"
        .byte 56,"ord(c, /) -- the code (0-255) of the one-character str c"
        .byte 52,"chr(i, /) -- the one-character str of code i (0-255)"
        .byte 36,"id(obj, /) -- obj's identity, an int"
        .byte 72,"int(x=0), int(x, base=10) -- x as an int (31 bits); a str x read in base"
        .byte 54,"bool(object=False, /) -- True or False: object's truth"
        .byte 0                 ; <keysort>
        .byte 0                 ; <mmempty>
        .byte 0                 ; <prelude>
        .byte 0                 ; <detach>
        .byte 116,"iter(iterable), iter(callable, sentinel) -- an iterator over iterable, or calling callable until it returns sentinel"
        .byte 89,"next(iterator[, default]) -- iterator's next item; at its end default, else StopIteration"
        .byte 70,"type(object), type(name, bases, dict) -- object's type, or a new class"
        .byte 0                 ; <fromkeys>
        .byte 110,"exec(source, /, globals=None, locals=None) -- run source (a str or code object), in its module's globals; None"
        .byte 103,"eval(source, /, globals=None, locals=None) -- the value of the expression source (a str or code object)"
        .byte 91,"compile(source, filename, mode) -- source as a code object; mode 'exec', 'eval' or 'single'"
        .byte 63,"pythia() -- the Pythia driver serving the agent: leave it alone"
        .byte 0                 ; <py>
        .byte 0                 ; <orig>
        .byte 0                 ; <isgen>
        .byte 0                 ; <unpackerr>
        .byte 0                 ; <ziperr>
        .byte 104,"map(function, iterable, /, *iterables) -- an iterator of function(item) for each item (of each iterable)"
        .byte 112,"filter(function, iterable, /) -- an iterator of the items for which function(item) is true (None: the true ones)"
        .byte 80,"breakpoint() -- pause here for Pythia, every frame kept; without Pythia, nothing"
        .byte 52,"object() -- a featureless object; every class's base"
        .byte 0                 ; <mkclass>
        .byte 99,"issubclass(cls, class_or_tuple, /) -- whether cls derives from the class (or from one in the tuple)"
        .byte 98,"getattr(object, name[, default]) -- object's attribute name; missing, default, else AttributeError"
        .byte 59,"hasattr(obj, name, /) -- whether obj has the attribute name"
        .byte 65,"setattr(obj, name, value, /) -- set obj's attribute name to value"
        .byte 52,"delattr(obj, name, /) -- delete obj's attribute name"
        .byte 98,"super(), super(type, obj) -- a proxy for the next class's methods in the MRO (no arguments or two)"
        .byte 0                 ; <objinit>
        .byte 70,"staticmethod(function, /) -- a method that takes no self (a decorator)"
        .byte 89,"classmethod(function, /) -- a method that takes the class, not the instance (a decorator)"
        .byte 117,"property(fget=None, fset=None, fdel=None, doc=None) -- an attribute read, set and deleted through fget, fset and fdel"
        .byte 0                 ; <pgetter>
        .byte 0                 ; <psetter>
        .byte 0                 ; <pdeleter>
        .byte 58,"vars(object) -- object's __dict__ (the argument is needed)"
        .byte 0                 ; <objeq>
        .byte 0                 ; <objne>
        .byte 0                 ; <objrepr>
        .byte 0                 ; <objstr>
        .byte 0                 ; <rset>
        .byte 45,"callable(obj, /) -- whether obj can be called"
        .byte 0                 ; <ht>
        .byte 0                 ; <objhash>
        .byte 0                 ; <excinit>
        .byte 0                 ; <excstr>
        .byte 0                 ; <keystr>
        .byte 66,"format(value, format_spec='', /) -- value formatted by format_spec"
        .byte 60,"ascii(obj, /) -- repr(obj) with non-ASCII characters escaped"
        .byte 0                 ; <objfmt>
        .byte 0                 ; <asc>
        .byte 0                 ; <pmm>
        .byte 0                 ; <fsplit>
        .byte 44,"globals() -- this module's namespace, a dict"
        .byte 78,"open(file, mode='r') -- a file on the disk: 'r' reads, 'w' writes, 'a' appends"
        .byte 0                 ; <fread>
        .byte 0                 ; <filecode>
        .byte 0                 ; <imp>
        .byte 0                 ; <impstar>
        .byte 0                 ; <sysmods>
        .byte 0                 ; <syspath>
        .byte 0                 ; <tryread>
        .byte 0                 ; <newmod>
        .byte 0                 ; <compmod>
        .byte 0                 ; <modready>
        .byte 0                 ; <initing>
        .byte 0                 ; <bisrc>
        .byte 0                 ; <findsrc>
        .byte 0                 ; <fw>
        .byte 88,"save(name, src=None) -- write the program buffer, or the str src, to the disk as NAME.py"
        .byte 72,"dir(), dir(object) -- the names in scope, or object's attributes, sorted"
        .byte 75,"help(), help(object) -- this: object's kind, its signature and what it does"
        .byte 56,"locals() -- the current scope's names and values, a dict"
        .byte 0                 ; <sig>
        .byte 54,"hex(x, /) -- x (an int) in hexadecimal: '0xff', '-0x1'"
        .byte 42,"bin(x, /) -- x (an int) in binary: '0b101'"
        .byte 40,"oct(x, /) -- x (an int) in octal: '0o17'"
        .byte 102,"bytearray(source=0, encoding=None, /) -- a mutable run of bytes: n zeros, a str's bytes, or ints 0-255"
        .byte 53,"input(prompt='', /) -- a line typed, after the prompt"
        .byte 0                 ; <getline>
        .byte 32,"text() -- back to 40-column text"
        .byte 88,"shr(mode=320, clear=True) -- super hi-res on (320 or 640; clear=False keeps the picture)"
        .byte 64,"palette(n, i, rgb) -- set palette n's colour i to $0RGB (0-$FFF)"
        .byte 48,"scb(y, v) -- set scan line y's control byte to v"
        .byte 41,"clear(c=0) -- set every pixel to colour c"
        .byte 87,"plot(x, y, c) -- set the pixel at (x, y) to colour c (0-15; 0-3 on a 640 line), clipped"
        .byte 35,"pixel(x, y) -- the colour at (x, y)"
        .byte 80,"line(x0, y0, x1, y1, c) -- a line from (x0, y0) to (x1, y1) in colour c, clipped"
        .byte 137,"rect(x0, y0, x1, y1, c, xor=False) -- the outline of the box with those corners, in colour c, clipped; xor: c xored in, so twice restores"
        .byte 83,"fill(x0, y0, x1, y1, c) -- the box with those corners filled with colour c, clipped"
        .byte 34,"hgr() -- hi-res page 1 on, cleared"
        .byte 70,"hplot(x, y, c) -- a hi-res dot at (x, y) in Applesoft's HCOLOR c (0-7)"
        .byte 71,"hline(x0, y0, x1, y1, c) -- a hi-res line in Applesoft's HCOLOR c (0-7)"
        .byte 74,"mouse() -- (x, y, down): the pointer, in the SHR mode's pixels of its line"
        .byte 103,"tone(pitch, frames) -- play pitch (centi-Hz; 44000 = A4) for frames (60 a second); returns when it ends"
        .byte 73,"note(v, pitch, frames=60) -- sound voice v at pitch (centi-Hz) for frames"
        .byte 120,"instrument(v, wave='triangle', vol=192) -- voice v's wave (sine, square, saw, triangle or a wavetable's name) and volume"
        .byte 68,"wavetable(name, samples) -- a custom wave named name: 256 ints 1-255"
        .byte 47,"stop(v=None) -- silence voice v, or every voice"
        .byte 106,"play(track, v=0, loop=False) -- play track, (pitch, frames) pairs (0 a rest), on voice v in the background"
        .byte 69,"playing(v=None) -- whether voice v (or any voice) has a track playing"
        .byte 63,"vbl() -- wait for the next vertical blank (the beam off screen)"
        .byte 91,"ticks() -- the frames counted (60 a second) since iigs was imported: time by the difference"
        .byte 139,"blit(x, y, w, h, data, key=None) -- draw data's w x h pixels (packed as the screen packs them) at (x, y), key's colour transparent, clipped"
        .byte 108,"copy(x0, y0, x1, y1, dx, dy) -- move the box with those corners by (dx, dy), whole bytes, clipped: scrolling"
        .byte 112,"sprite(w, h, data, key=None, mask=None) -- compile blit's bitmap into code for draw(); mask: shows where nonzero"
        .byte 91,"draw(s, x, y) -- draw the sprite s at (x, y): its code where wholly on screen, else as blit"
        .byte 190,"show3200(pixels, palettes, frames=0) -- show a 3200-colour picture: 32000 bytes of 320 pixels, 6400 of palettes (16 $0RGB a line), for frames (0: until a key); uses $01:6000-$A00F as scratch"
        .byte 89,"listdir(path='/', /) -- the names in folder path, a list: each one open() and import take"
        .byte 185,"text_at(x, y, s, fg=15, bg=None, font=None) -- draw s at (x, y), 8 pixels a character, clipped; bg None: see-through; font: 95 glyphs of h bytes, ' '..'~', bit 7 left; returns x after s"
        .byte 101,"font() -- text_at's built-in 8x8 font, a new bytearray: 95 glyphs (' '..'~') of 8 bytes, a byte a row"
        .byte 121,"grab(x, y, w, h) -- the box's screen bytes, a new bytearray packed as blit takes them (0 off screen): blit puts them back"
        .byte 160,"events(on=None) -- True: queue input each frame (>>> stops it); False: stop; none: the queue, a list of ('down'|'up', x, y), ('key', code, mods), ('dropped', n)"
        .byte 129,"wait(frames) -- sleep until an event is queued or the pointer moves (events(True)), or frames pass (0-32767): True if events wait"
        .byte 180,"clip(x0, y0, x1, y1) -- drawing from now on changes only pixels in that box (corners inclusive); clip() or clip(None): the whole screen; returns the clip before as (x0, y0, x1, y1)"
        .byte 115,"serial(data, n, ticks) -- send data out of the modem port; return up to n bytes (256 at most), waiting ticks frames"
        .byte 78,"key(wait=False, /) -- the next key's code (0-127), or None; wait: wait for one"
hl_end:
