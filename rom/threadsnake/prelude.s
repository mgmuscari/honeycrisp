; =====================================================================
; The prelude: Threadsnake source in ROM, compiled and run once at boot
; (repl.s ts_init) with TSF_PRELUDE set, so <name> lexes as a name no
; program can spell. It defines the functions builtins tail-call when
; the work must run as bytecode (mailbox #23: a key= function is Python
; code, and no native routine calls the VM), and hands them to
; <prelude>, which keeps them in pl_tab (in this order: iters.s PL_*).
;
; <sorted> / <sort>: (list, key, reverse). The keys are computed once
; each, in order, before any comparison; <keysort> then sorts natively.
; <sort> takes the items out of the list first (<detach>), as
; listobject.c does: the key sees it empty; its finally puts them back,
; on every way out (T3 U3: every exit runs finallys).
; <minmax>: (iterable, key, max?, default as (d,) or ()), as CPython's
; min_max: the first best item by key, val < best (max: >).
; The generator helpers (<via> ... <callit>, gens.s) are below it, each
; its own source, compiled when first needed (gens.s gn_load).
; <pythia>: pythia()'s: the Pythia driver's namespace, compiled and run
; the first time (pythia.s). <reserve>: serve(), loading the driver if
; need be: when the card asks for the driver at >>> (bridge.s
; br_attkey), and afresh above a pause's parked chain (pause.s).
; =====================================================================

ts_prelude:
        .byte "def <sorted>(a):",10
        .byte "\tlst, key, rev = a",10
        .byte "\t<keysort>(lst, lst, [key(x) for x in lst], rev)",10
        .byte "\treturn lst",10
        .byte "def <sort>(a):",10
        .byte "\tlst, key, rev = a",10
        .byte "\titems = <detach>(lst)",10      ; nothing may raise between this and try:
        .byte "\tdone = False",10                ; (no call, poll or allocation), or a raise
                                                ; leaves the list empty (#39)
        .byte "\ttry:",10
        .byte "\t\t<keysort>(items, items, [key(x) for x in items], rev)",10
        .byte "\t\tdone = True",10
        .byte "\tfinally:",10
        .byte "\t\t<detach>(lst, items, done)",10
        .byte "def <minmax>(a):",10
        .byte "\tit, key, big, dflt = a",10
        .byte "\tfirst = True",10
        .byte "\tfor x in it:",10
        .byte "\t\tk = key(x)",10
        .byte "\t\tif first:",10
        .byte "\t\t\tfirst = False",10
        .byte "\t\t\tbest = x",10
        .byte "\t\t\tbk = k",10
        .byte "\t\telif big:",10
        .byte "\t\t\tif k > bk:",10
        .byte "\t\t\t\tbest = x",10
        .byte "\t\t\t\tbk = k",10
        .byte "\t\telif k < bk:",10
        .byte "\t\t\tbest = x",10
        .byte "\t\t\tbk = k",10
        .byte "\tif first:",10
        .byte "\t\tif dflt:",10
        .byte "\t\t\treturn dflt[0]",10
        .byte "\t\t<mmempty>(big)",10
        .byte "\treturn best",10
        .byte "def <pythia>(a):",10
        .byte "\tif <py>(0) is None:",10
        .byte "\t\t<py>(1)",10
        .byte "\treturn <py>(0)",10
        .byte "def <reserve>():",10
        .byte "\tif <py>(0) is None:",10
        .byte "\t\t<py>(1)",10
        .byte "\t<py>(0).serve()",10
        .byte "<prelude>(<sorted>, <sort>, <minmax>, <pythia>, <reserve>)",10
        .byte 0

; The generator helpers (gens.s, PL_VIA on), one source each, compiled
; the first time one is needed (gens.s gn_load, mailbox #78): not at boot.
gl_src:
        .word gl_via & $FFFF
        .word gl_any & $FFFF
        .word gl_all & $FFFF
        .word gl_in & $FFFF
        .word gl_notin & $FFFF
        .word gl_list & $FFFF
        .word gl_unpack & $FFFF
        .word gl_enumerate & $FFFF
        .word gl_zip & $FFFF
        .word gl_map & $FFFF
        .word gl_filter & $FFFF
        .word gl_callit & $FFFF
        .word gl_mro & $FFFF
        .word gl_getattr3 & $FFFF, gl_hasattr & $FFFF, gl_callp & $FFFF
        .word gl_strc & $FFFF, gl_print & $FFFF, gl_echo & $FFFF
        .word gl_objne & $FFFF, gl_next2 & $FFFF
        .word gl_seqit & $FFFF, gl_bool & $FFFF, gl_rev & $FFFF
        .word gl_binop & $FFFF, gl_lindex & $FFFF, gl_lcount & $FFFF, gl_lremove & $FFFF
        .word gl_ksort & $FFFF, gl_sortedn & $FFFF, gl_lsort & $FFFF
        .word gl_min & $FFFF, gl_max & $FFFF, gl_sum & $FFFF
        .word gl_hash & $FFFF, gl_hfind & $FFFF, gl_hop & $FFFF
        .word gl_hmap & $FFFF, gl_hset & $FFFF
        .word gl_raise & $FFFF
        .word gl_pmod & $FFFF, gl_pformat & $FFFF, gl_ascii & $FFFF
        .word gl_open & $FFFF
        .assert * - gl_src = (PL_FF0 - PL_VIA) * 2, "a generator helper without its source"
gl_pmod:                        ; (T5 U5: str % args when a value's str(),
        .byte "def <pmod>(f, v):",10 ; repr() or ascii() must run code: the
        .byte "\tl = []",10      ; native % collects them, then takes them;
        .byte "\ttry:",10        ; an error the first pass meets is raised
        .byte "\t\t<pmm>(0, f, v, l)",10 ; again by the second, after the
        .byte "\texcept Exception:",10 ; values before it ran their code,
        .byte "\t\tpass",10     ; where CPython raises it, U5c)
        .byte "\treturn <pmm>(1, f, v, [str(x) if c == 115 else repr(x) if c == 114 else ascii(x) for x, c in l])",10
        .byte 0
gl_pformat:                     ; (T5 U5: str.format when a field's value,
        .byte "def <pformat>(s, *a, **k):",10 ; attribute or item runs code)
        .byte "\tm = [0, 0]",10
        .byte "\tdef r(s, d):",10
        .byte "\t\tif not d:",10
        .byte "\t\t\traise ValueError('Max string recursion exceeded')",10
        .byte "\t\to = []",10
        .byte "\t\tfor t, n, c, p in <fsplit>(s):",10
        .byte "\t\t\to.append(t)",10
        .byte "\t\t\tif n is None:",10
        .byte "\t\t\t\tcontinue",10
        .byte "\t\t\ti = 0",10
        .byte "\t\t\twhile i < len(n) and n[i] != '.' and n[i] != '[':",10
        .byte "\t\t\t\ti += 1",10
        .byte "\t\t\tf = n[:i]",10
        .byte "\t\t\tif f == '':",10
        .byte "\t\t\t\tif m[1] == 2:",10
        .byte "\t\t\t\t\traise ValueError('cannot switch from manual field specification to automatic field numbering')",10
        .byte "\t\t\t\tm[1] = 1",10
        .byte "\t\t\t\tf = m[0]",10
        .byte "\t\t\t\tm[0] += 1",10
        .byte "\t\t\telif f.isdigit():",10
        .byte "\t\t\t\tif m[1] == 1:",10
        .byte "\t\t\t\t\traise ValueError('cannot switch from automatic field numbering to manual field specification')",10
        .byte "\t\t\t\tm[1] = 2",10
        .byte "\t\t\t\tf = int(f)",10
        .byte "\t\t\tif type(f) is str:",10
        .byte "\t\t\t\tx = k[f]",10
        .byte "\t\t\telif f < len(a):",10
        .byte "\t\t\t\tx = a[f]",10
        .byte "\t\t\telse:",10
        .byte "\t\t\t\traise IndexError('Replacement index %d out of range for positional args tuple' % f)",10
        .byte "\t\t\twhile i < len(n):",10
        .byte "\t\t\t\tif n[i] == '.':",10
        .byte "\t\t\t\t\tj = i + 1",10
        .byte "\t\t\t\t\twhile j < len(n) and n[j] != '.' and n[j] != '[':",10
        .byte "\t\t\t\t\t\tj += 1",10
        .byte "\t\t\t\t\ty = n[i + 1:j]",10
        .byte "\t\t\t\t\tif not y:",10
        .byte "\t\t\t\t\t\traise ValueError('Empty attribute in format string')",10
        .byte "\t\t\t\t\tx = getattr(x, y)",10
        .byte "\t\t\t\t\ti = j",10
        .byte "\t\t\t\telse:",10
        .byte "\t\t\t\t\tj = n.index(']', i)",10
        .byte "\t\t\t\t\ty = n[i + 1:j]",10
        .byte "\t\t\t\t\tif not y:",10
        .byte "\t\t\t\t\t\traise ValueError('Empty attribute in format string')",10
        .byte "\t\t\t\t\tx = x[int(y) if y.isdigit() else y]",10
        .byte "\t\t\t\t\ti = j + 1",10
        .byte "\t\t\t\t\tif i < len(n) and n[i] != '.' and n[i] != '[':",10
        .byte "\t\t\t\t\t\traise ValueError(\"Only '.' or '[' may follow ']' in format field specifier\")",10
        .byte "\t\t\tif c == 's':",10
        .byte "\t\t\t\tx = str(x)",10
        .byte "\t\t\telif c == 'r':",10
        .byte "\t\t\t\tx = repr(x)",10
        .byte "\t\t\telif c == 'a':",10
        .byte "\t\t\t\tx = ascii(x)",10
        .byte "\t\t\telif c:",10
        .byte "\t\t\t\traise ValueError('Unknown conversion specifier ' + c)",10
        .byte "\t\t\tif '{' in p:",10
        .byte "\t\t\t\tp = r(p, d - 1)",10
        .byte "\t\t\to.append(format(x, p))",10
        .byte "\t\treturn ''.join(o)",10
        .byte "\treturn r(s, 2)",10
        .byte 0
gl_open:                        ; (T6a U5: open(path, mode). Its file
        .byte "def <open>(a):",10       ; object's class is compiled the first
        .byte "\tpath, mode = a",10      ; time, into the prelude's module, from
        .byte "\tw = mode in ('w', 'wt', 'a', 'at')",10 ; prodos.s's source;
        .byte "\tif not w and mode != 'r' and mode != 'rt':",10 ; the file's
        .byte "\t\traise ValueError(\"Threadsnake's open() reads, writes and appends text: mode \" + repr(mode))",10
        .byte "\tif 'TextIOWrapper' not in globals():",10 ; text is read whole,
        .byte "\t\texec(<filecode>())",10  ; <fread>; a writer's goes through
        .byte "\tif w:",10                ; <fw>, T7b U8)
        .byte "\t\t<fw>(0, path, 2 if mode[0] == 'a' else 1)",10
        .byte "\t\treturn TextIOWrapper(None, path, mode)",10
        .byte "\treturn TextIOWrapper(<fread>(path), path, mode)",10
        .byte 0
gl_ascii:                       ; (T5 U5: ascii() of a container holding
        .byte "def <ascii>(x):",10 ; an instance)
        .byte "\treturn <asc>(repr(x))",10
        .byte 0
gl_raise:                       ; (U15b, unwind.s op_raise: a class with
        .byte "def <raise>(c, *f):",10   ; an __init__ of its own, raised as
        .byte "\tif isinstance(c, type):",10   ; a class or as a cause, is
        .byte "\t\tc = c()",10          ; called here: C's code runs in a
        .byte "\tif not f or not isinstance(c, BaseException):",10   ; call, as
        .byte "\t\traise c",10          ; CPython's raise calls it; the cause's
                                        ; only once c is one, U18b)
        .byte "\tf = f[0]",10
        .byte "\tif isinstance(f, type):",10
        .byte "\t\tf = f()",10
        .byte "\traise c from f",10
        .byte 0
gl_via:
        .byte "def <via>(*a, **k):",10
        .byte "\tf = <orig>()",10
        .byte "\treturn f(*[[x for x in v] if <isgen>(v) else v for v in a], **k)",10
        .byte 0
gl_any:
        .byte "def <any>(it):",10
        .byte "\tfor x in it:",10
        .byte "\t\tif x:",10
        .byte "\t\t\treturn True",10
        .byte "\treturn False",10
        .byte 0
gl_all:
        .byte "def <all>(it):",10
        .byte "\tfor x in it:",10
        .byte "\t\tif not x:",10
        .byte "\t\t\treturn False",10
        .byte "\treturn True",10
        .byte 0
gl_in:
        .byte "def <in>(v, it):",10
        .byte "\tfor x in it:",10
        .byte "\t\tif x is v or x == v:",10
        .byte "\t\t\treturn True",10
        .byte "\treturn False",10
        .byte 0
gl_notin:
        .byte "def <notin>(v, it):",10
        .byte "\tfor x in it:",10
        .byte "\t\tif x is v or x == v:",10
        .byte "\t\t\treturn False",10
        .byte "\treturn True",10
        .byte 0
gl_list:
        .byte "def <list>(it):",10
        .byte "\treturn [x for x in it]",10
        .byte 0
gl_unpack:
        .byte "def <unpack>(it, n):",10
        .byte "\tout = []",10
        .byte "\tfor x in it:",10
        .byte "\t\tif len(out) == n:",10
        .byte "\t\t\t<unpackerr>(n, -1)",10
        .byte "\t\tout.append(x)",10
        .byte "\tif len(out) < n:",10
        .byte "\t\t<unpackerr>(n, len(out))",10
        .byte "\treturn out",10
        .byte 0
gl_enumerate:
        .byte "def <enumerate>(it, start=0):",10
        .byte "\tfor x in it:",10
        .byte "\t\tyield start, x",10
        .byte "\t\tstart += 1",10
        .byte 0
gl_zip:
        .byte "def <zip>(*its, strict=False):",10
        .byte "\tits = [iter(x) for x in its]",10
        .byte "\tn = len(its)",10
        .byte "\twhile n:",10
        .byte "\t\trow = []",10
        .byte "\t\tfor i in range(n):",10
        .byte "\t\t\tfor x in its[i]:",10
        .byte "\t\t\t\trow.append(x)",10
        .byte "\t\t\t\tbreak",10
        .byte "\t\t\telse:",10
        .byte "\t\t\t\tif strict:",10
        .byte "\t\t\t\t\tif i:",10
        .byte "\t\t\t\t\t\t<ziperr>(i, 0)",10
        .byte "\t\t\t\t\tfor j in range(1, n):",10
        .byte "\t\t\t\t\t\tfor x in its[j]:",10
        .byte "\t\t\t\t\t\t\t<ziperr>(j, 1)",10
        .byte "\t\t\t\treturn",10
        .byte "\t\tyield tuple(row)",10
        .byte 0
gl_map:
        .byte "def <map>(a):",10
        .byte "\tf = a[0]",10
        .byte "\tits = [iter(x) for x in a[1:]]",10
        .byte "\twhile True:",10
        .byte "\t\targs = []",10
        .byte "\t\tfor it in its:",10
        .byte "\t\t\tfor x in it:",10
        .byte "\t\t\t\targs.append(x)",10
        .byte "\t\t\t\tbreak",10
        .byte "\t\t\telse:",10
        .byte "\t\t\t\treturn",10
        .byte "\t\tyield f(*args)",10
        .byte 0
gl_filter:
        .byte "def <filter>(a):",10
        .byte "\tf, it = a",10
        .byte "\tfor x in it:",10
        .byte "\t\tif f is None:",10
        .byte "\t\t\tif x:",10
        .byte "\t\t\t\tyield x",10
        .byte "\t\telif f(x):",10
        .byte "\t\t\tyield x",10
        .byte 0
gl_mro:                         ; (classes.s: C.mro(), bound to C)
        .byte "def <mro>(v):",10
        .byte "\treturn [x for x in v.__mro__]",10
        .byte 0
gl_getattr3:                    ; (classes.s: getattr(o, n, default))
        .byte "def <getattr3>(a):",10
        .byte "\tv, n, s = a",10
        .byte "\ttry:",10
        .byte "\t\treturn getattr(v, n)",10
        .byte "\texcept AttributeError:",10
        .byte "\t\treturn s",10
        .byte 0
gl_hasattr:                     ; (hasattr(o, n))
        .byte "def <hasattr>(a):",10
        .byte "\tv, n = a",10
        .byte "\ttry:",10
        .byte "\t\tgetattr(v, n)",10
        .byte "\texcept AttributeError:",10
        .byte "\t\treturn False",10
        .byte "\treturn True",10
        .byte 0
gl_callp:                       ; (classes.s: a property's setter or
        .byte "def <callp>(a):",10   ; deleter, for setattr/delattr)
        .byte "\ta[0](*a[1:])",10
        .byte 0
gl_strc:                        ; (U9: str()/repr() of a container that
        .byte "def <strc>(x, *s):",10 ; holds an instance: in bytecode, its
        .byte "\tdef r(v, o):",10    ; reprs by repr(), as CPython builds it)
        .byte "\t\tt = type(v)",10
        .byte "\t\tif t is list or t is tuple or t is dict or t is set or t is frozenset:",10
        .byte "\t\t\tfor w in o:",10
        .byte "\t\t\t\tif w is v:",10
        .byte "\t\t\t\t\treturn '[...]' if t is list else '{...}' if t is dict else '(...)'",10
        .byte "\t\t\to.append(v)",10
        .byte "\t\t\ttry:",10
        .byte "\t\t\t\tif t is dict:",10
        .byte "\t\t\t\t\ts = '{' + ', '.join([r(k, o) + ': ' + r(e, o) for k, e in v.items()]) + '}'",10
        .byte "\t\t\t\telse:",10
        .byte "\t\t\t\t\ts = ', '.join([r(e, o) for e in v])",10
        .byte "\t\t\t\t\tif t is list:",10
        .byte "\t\t\t\t\t\ts = '[' + s + ']'",10
        .byte "\t\t\t\t\telif t is tuple:",10
        .byte "\t\t\t\t\t\ts = '(' + s + (',)' if len(v) == 1 else ')')",10
        .byte "\t\t\t\t\telif not v:",10
        .byte "\t\t\t\t\t\ts = t.__name__ + '()'",10
        .byte "\t\t\t\t\telif t is set:",10
        .byte "\t\t\t\t\t\ts = '{' + s + '}'",10
        .byte "\t\t\t\t\telse:",10
        .byte "\t\t\t\t\t\ts = 'frozenset({' + s + '})'",10
        .byte "\t\t\tfinally:",10
        .byte "\t\t\t\to.pop()",10
        .byte "\t\t\treturn s",10
        .byte "\t\tn = t.__name__",10
        .byte "\t\tif n == 'dict_keys' or n == 'dict_values' or n == 'dict_items':",10
        .byte "\t\t\treturn n + '(' + r(list(v), o) + ')'",10
        .byte "\t\treturn repr(v)",10
        .byte "\treturn r(x, <rset>())",10
        .byte 0
gl_print:                       ; (U9: print, its arguments str()'d and
        .byte "def <print>(*a, **k):",10 ; written one by one, as CPython's;
        .byte "\ts = k.get('sep')",10    ; sep and end checked natively already)
        .byte "\te = k.get('end')",10
        .byte "\tif s is None:",10
        .byte "\t\ts = ' '",10
        .byte "\tif e is None:",10
        .byte "\t\te = chr(10)",10
        .byte "\tn = 0",10
        .byte "\tfor x in a:",10
        .byte "\t\tif n:",10
        .byte "\t\t\tprint(s, end='')",10
        .byte "\t\tprint(str(x), end='')",10
        .byte "\t\tn = 1",10
        .byte "\tprint(e, end='')",10
        .byte 0
gl_echo:                        ; (U9: the REPL's echo; PRINT_EXPR runs
        .byte "def <echo>(x):",10    ; again on the None it gives)
        .byte "\tif x is not None:",10
        .byte "\t\tprint(repr(x))",10
        .byte 0
gl_objne:                       ; (U9: object.__ne__: the class's __eq__,
        .byte "def <objne>(a):",10   ; inverted, NotImplemented passed on)
        .byte "\tx, y = a",10
        .byte "\tr = type(x).__eq__(x, y)",10
        .byte "\tif r is NotImplemented:",10
        .byte "\t\treturn r",10
        .byte "\treturn not r",10
        .byte 0
gl_next2:                       ; (U10: next(it, d) of an instance)
        .byte "def <next2>(a):",10
        .byte "\tit, d = a",10
        .byte "\ttry:",10
        .byte "\t\treturn next(it)",10
        .byte "\texcept StopIteration:",10
        .byte "\t\treturn d",10
        .byte 0
gl_seqit:                       ; (U11: __getitem__ alone, iterated)
        .byte "def <seqiter>(o):",10
        .byte "\ti = 0",10
        .byte "\twhile True:",10
        .byte "\t\ttry:",10
        .byte "\t\t\tv = o[i]",10
        .byte "\t\texcept IndexError:",10
        .byte "\t\t\treturn",10
        .byte "\t\tyield v",10
        .byte "\t\ti += 1",10
        .byte 0
gl_bool:                        ; (U11: bool(x), its `if` a truth op)
        .byte "def <bool>(x):",10
        .byte "\treturn True if x else False",10
        .byte 0
gl_rev:                         ; (#45.2: reversed() of __len__ and
        .byte "def <rev>(o):",10     ; __getitem__: its len() at once)
        .byte "\tn = len(o)",10
        .byte "\treturn (o[i] for i in range(n - 1, -1, -1))",10
        .byte 0
; <binop>(a, b, k): BINARY's op k again, in bytecode (dunders.s
; dn_redirect, U12): ==, != and ordering of two lists, tuples or dicts
; holding instances, CPython's way (an item's own == first); U13: the
; record's arithmetic too (a + b ...), so every op it names has its
; bytecode.
gl_binop:
        .byte "def <binop>(a, b, k):",10
        .byte "\tif k < 5 or k > 10:",10
        .byte "\t\tif k == 0:",10
        .byte "\t\t\treturn a + b",10
        .byte "\t\tif k == 1:",10
        .byte "\t\t\treturn a - b",10
        .byte "\t\tif k == 2:",10
        .byte "\t\t\treturn a * b",10
        .byte "\t\tif k == 3:",10
        .byte "\t\t\treturn a // b",10
        .byte "\t\tif k == 4:",10
        .byte "\t\t\treturn a % b",10
        .byte "\t\tif k == 15:",10
        .byte "\t\t\treturn a ** b",10
        .byte "\t\tif k == 16:",10
        .byte "\t\t\treturn a << b",10
        .byte "\t\tif k == 17:",10
        .byte "\t\t\treturn a >> b",10
        .byte "\t\tif k == 18:",10
        .byte "\t\t\treturn a & b",10
        .byte "\t\tif k == 19:",10
        .byte "\t\t\treturn a ^ b",10
        .byte "\t\treturn a | b",10
        .byte "\tif type(a) is dict:",10
        .byte "\t\tr = len(a) == len(b)",10
        .byte "\t\tif r:",10
        .byte "\t\t\te = <ht>(10, a)",10
        .byte "\t\t\ti = 0",10
        .byte "\t\t\twhile i < len(e):",10
        .byte "\t\t\t\tj = <ht>(8, b, e[i + 1], e[i])",10
        .byte "\t\t\t\tif j < 0:",10
        .byte "\t\t\t\t\tr = False",10
        .byte "\t\t\t\t\tbreak",10
        .byte "\t\t\t\tx = e[i + 2]",10
        .byte "\t\t\t\ty = <ht>(2, b, j)",10
        .byte "\t\t\t\tif not (x is y or x == y):",10
        .byte "\t\t\t\t\tr = False",10
        .byte "\t\t\t\t\tbreak",10
        .byte "\t\t\t\ti += 3",10
        .byte "\t\treturn r if k == 5 else not r",10
        .byte "\tn = len(a)",10
        .byte "\tm = len(b)",10
        .byte "\tif (k == 5 or k == 6) and n != m:",10
        .byte "\t\treturn k == 6",10
        .byte "\ti = 0",10
        .byte "\twhile i < n and i < m:",10
        .byte "\t\tx = a[i]",10
        .byte "\t\ty = b[i]",10
        .byte "\t\tif not (x is y or x == y):",10
        .byte "\t\t\tbreak",10
        .byte "\t\ti += 1",10
        .byte "\tif i >= n or i >= m:",10
        .byte "\t\tx = n",10
        .byte "\t\ty = m",10
        .byte "\telif k == 5:",10
        .byte "\t\treturn False",10
        .byte "\telif k == 6:",10
        .byte "\t\treturn True",10
        .byte "\tif k == 5:",10
        .byte "\t\treturn x == y",10
        .byte "\tif k == 6:",10
        .byte "\t\treturn x != y",10
        .byte "\tif k == 7:",10
        .byte "\t\treturn x < y",10
        .byte "\tif k == 8:",10
        .byte "\t\treturn x <= y",10
        .byte "\tif k == 9:",10
        .byte "\t\treturn x > y",10
        .byte "\treturn x >= y",10
        .byte 0
gl_lindex:                      ; (U12: list/tuple .index over instances)
        .byte "def <lindex>(s, v, *a):",10
        .byte "\tn = len(s)",10
        .byte "\ti = a[0] if a else 0",10
        .byte "\te = a[1] if len(a) > 1 else n",10
        .byte "\tif i < 0:",10
        .byte "\t\ti = max(i + n, 0)",10
        .byte "\tif e < 0:",10
        .byte "\t\te = max(e + n, 0)",10
        .byte "\twhile i < e and i < len(s):",10
        .byte "\t\tx = s[i]",10
        .byte "\t\tif x is v or x == v:",10
        .byte "\t\t\treturn i",10
        .byte "\t\ti += 1",10
        .byte "\tif type(s) is tuple:",10
        .byte "\t\traise ValueError('tuple.index(x): x not in tuple')",10
        .byte "\traise ValueError(repr(v) + ' is not in list')",10
        .byte 0
gl_lcount:                      ; (U12: list/tuple .count over instances)
        .byte "def <lcount>(s, v):",10
        .byte "\tc = 0",10
        .byte "\tfor x in s:",10
        .byte "\t\tif x is v or x == v:",10
        .byte "\t\t\tc += 1",10
        .byte "\treturn c",10
        .byte 0
gl_lremove:                     ; (U12: list.remove over instances)
        .byte "def <lremove>(s, v):",10
        .byte "\ti = 0",10
        .byte "\twhile i < len(s):",10
        .byte "\t\tx = s[i]",10
        .byte "\t\tif x is v or x == v:",10
        .byte "\t\t\tdel s[i]",10
        .byte "\t\t\treturn",10
        .byte "\t\ti += 1",10
        .byte "\traise ValueError('list.remove(x): x not in list')",10
        .byte 0
gl_ksort:                       ; (U13: <keysort>(lst, items, keys, rev) in
                                ; bytecode, methods.s ms_sort's way, compare
                                ; for compare: CPython's below 64 items)
        .byte "def <ksort>(lst, items, keys, rev):",10
        .byte "\tn = len(keys)",10
        .byte "\ta = [i for i in range(n)]",10
        .byte "\trev = bool(rev)",10
        .byte "\tif rev:",10
        .byte "\t\ta.reverse()",10
        .byte "\tif n < 64:",10
        .byte "\t\ti = 1",10
        .byte "\t\twhile i < n and not keys[a[i]] < keys[a[i - 1]]:",10
        .byte "\t\t\ti += 1",10
        .byte "\t\tif i < n:",10
        .byte "\t\t\tup = False",10
        .byte "\t\t\tif i >= 2:",10
        .byte "\t\t\t\tif keys[a[0]] < keys[a[i - 1]]:",10
        .byte "\t\t\t\t\tup = True",10
        .byte "\t\t\t\telse:",10
        .byte "\t\t\t\t\tlo = 0",10
        .byte "\t\t\t\t\thi = i - 1",10
        .byte "\t\t\t\t\twhile lo < hi:",10
        .byte "\t\t\t\t\t\ta[lo], a[hi] = a[hi], a[lo]",10
        .byte "\t\t\t\t\t\tlo += 1",10
        .byte "\t\t\t\t\t\thi -= 1",10
        .byte "\t\t\tif not up:",10
        .byte "\t\t\t\ti += 1",10
        .byte "\t\t\t\tq = 0",10
        .byte "\t\t\t\twhile i <= n:",10
        .byte "\t\t\t\t\tif i == n:",10
        .byte "\t\t\t\t\t\te = True",10
        .byte "\t\t\t\t\telif keys[a[i]] < keys[a[i - 1]]:",10
        .byte "\t\t\t\t\t\te = False",10
        .byte "\t\t\t\t\telif keys[a[i - 1]] < keys[a[i]]:",10
        .byte "\t\t\t\t\t\te = True",10
        .byte "\t\t\t\t\telse:",10
        .byte "\t\t\t\t\t\tq += 1",10
        .byte "\t\t\t\t\t\ti += 1",10
        .byte "\t\t\t\t\t\tcontinue",10
        .byte "\t\t\t\t\tif q:",10
        .byte "\t\t\t\t\t\tlo = i - q - 1",10
        .byte "\t\t\t\t\t\thi = i - 1",10
        .byte "\t\t\t\t\t\twhile lo < hi:",10
        .byte "\t\t\t\t\t\t\ta[lo], a[hi] = a[hi], a[lo]",10
        .byte "\t\t\t\t\t\t\tlo += 1",10
        .byte "\t\t\t\t\t\t\thi -= 1",10
        .byte "\t\t\t\t\t\tq = 0",10
        .byte "\t\t\t\t\tif e:",10
        .byte "\t\t\t\t\t\tbreak",10
        .byte "\t\t\t\t\ti += 1",10
        .byte "\t\t\t\tlo = 0",10
        .byte "\t\t\t\thi = i - 1",10
        .byte "\t\t\t\twhile lo < hi:",10
        .byte "\t\t\t\t\ta[lo], a[hi] = a[hi], a[lo]",10
        .byte "\t\t\t\t\tlo += 1",10
        .byte "\t\t\t\t\thi -= 1",10
        .byte "\t\t\t\twhile i < n and not keys[a[i]] < keys[a[i - 1]]:",10
        .byte "\t\t\t\t\ti += 1",10
        .byte "\t\t\twhile i < n:",10
        .byte "\t\t\t\tlo = 0",10
        .byte "\t\t\t\thi = i",10
        .byte "\t\t\t\tp = keys[a[i]]",10
        .byte "\t\t\t\twhile lo < hi:",10
        .byte "\t\t\t\t\tm = (lo + hi) // 2",10
        .byte "\t\t\t\t\tif p < keys[a[m]]:",10
        .byte "\t\t\t\t\t\thi = m",10
        .byte "\t\t\t\t\telse:",10
        .byte "\t\t\t\t\t\tlo = m + 1",10
        .byte "\t\t\t\ta.insert(lo, a.pop(i))",10
        .byte "\t\t\t\ti += 1",10
        .byte "\telse:",10
        .byte "\t\tw = 1",10
        .byte "\t\tb = [0] * n",10
        .byte "\t\twhile w < n:",10
        .byte "\t\t\tlo = 0",10
        .byte "\t\t\twhile lo < n:",10
        .byte "\t\t\t\tmid = min(lo + w, n)",10
        .byte "\t\t\t\thi = min(mid + w, n)",10
        .byte "\t\t\t\ti = lo",10
        .byte "\t\t\t\tj = mid",10
        .byte "\t\t\t\tk = lo",10
        .byte "\t\t\t\twhile i < mid and j < hi:",10
        .byte "\t\t\t\t\tif keys[a[j]] < keys[a[i]]:",10
        .byte "\t\t\t\t\t\tb[k] = a[j]",10
        .byte "\t\t\t\t\t\tj += 1",10
        .byte "\t\t\t\t\telse:",10
        .byte "\t\t\t\t\t\tb[k] = a[i]",10
        .byte "\t\t\t\t\t\ti += 1",10
        .byte "\t\t\t\t\tk += 1",10
        .byte "\t\t\t\twhile i < mid:",10
        .byte "\t\t\t\t\tb[k] = a[i]",10
        .byte "\t\t\t\t\ti += 1",10
        .byte "\t\t\t\t\tk += 1",10
        .byte "\t\t\t\twhile j < hi:",10
        .byte "\t\t\t\t\tb[k] = a[j]",10
        .byte "\t\t\t\t\tj += 1",10
        .byte "\t\t\t\t\tk += 1",10
        .byte "\t\t\t\tlo = hi",10
        .byte "\t\t\ta, b = b, a",10
        .byte "\t\t\tw *= 2",10
        .byte "\tif rev:",10
        .byte "\t\ta.reverse()",10
        .byte "\told = [x for x in items]",10
        .byte "\tk = 0",10
        .byte "\twhile k < n:",10
        .byte "\t\titems[k] = old[a[k]]",10
        .byte "\t\tk += 1",10
        .byte 0
gl_sortedn:                     ; (U13: sorted(x) without key=)
        .byte "def <sortedn>(it, **k):",10
        .byte "\tlst = [x for x in it]",10
        .byte "\t<keysort>(lst, lst, lst, k.get('reverse', False))",10
        .byte "\treturn lst",10
        .byte 0
gl_lsort:                       ; (U13: list.sort() without key=: <sort>'s
                                ; detach)
        .byte "def <lsort>(lst, **k):",10
        .byte "\titems = <detach>(lst)",10
        .byte "\tdone = False",10
        .byte "\ttry:",10
        .byte "\t\t<keysort>(items, items, items, k.get('reverse', False))",10
        .byte "\t\tdone = True",10
        .byte "\tfinally:",10
        .byte "\t\t<detach>(lst, items, done)",10
        .byte 0
gl_min:                         ; (U13: min(), max() without key=: val <
                                ; best, val > best, as CPython's min_max)
        .byte "def <min>(*a, **k):",10
        .byte "\tfirst = True",10
        .byte "\tfor x in (a[0] if len(a) == 1 else a):",10
        .byte "\t\tif first:",10
        .byte "\t\t\tfirst = False",10
        .byte "\t\t\tbest = x",10
        .byte "\t\telif x < best:",10
        .byte "\t\t\tbest = x",10
        .byte "\tif first:",10
        .byte "\t\treturn k['default']",10
        .byte "\treturn best",10
        .byte 0
gl_max:
        .byte "def <max>(*a, **k):",10
        .byte "\tfirst = True",10
        .byte "\tfor x in (a[0] if len(a) == 1 else a):",10
        .byte "\t\tif first:",10
        .byte "\t\t\tfirst = False",10
        .byte "\t\t\tbest = x",10
        .byte "\t\telif x > best:",10
        .byte "\t\t\tbest = x",10
        .byte "\tif first:",10
        .byte "\t\treturn k['default']",10
        .byte "\treturn best",10
        .byte 0
gl_sum:                         ; (U13: sum(), result + item)
        .byte "def <sum>(it, *s, **k):",10
        .byte "\tr = s[0] if s else k.get('start', 0)",10
        .byte "\tfor x in it:",10
        .byte "\t\tr = r + x",10
        .byte "\treturn r",10
        .byte 0
; <hash>(x): hash() of an instance whose class has __hash__, or of a
; tuple or slice holding one (U14): __hash__'s int (CPython's TypeError
; else; -1 is -2), a tuple's from its items' by ts_thash (<ht> 7).
gl_hash:
        .byte "def <hash>(x):",10
        .byte "\tt = type(x)",10
        .byte "\tif t is tuple:",10
        .byte "\t\treturn <ht>(7, x, tuple([hash(y) for y in x]))",10
        .byte "\tif t is slice:",10
        .byte "\t\treturn <ht>(7, x, (hash(x.start), hash(x.stop), hash(x.step)))",10
        .byte "\th = t.__hash__(x)",10
        .byte "\tif not isinstance(h, int):",10
        .byte "\t\traise TypeError('__hash__ method should return an integer')",10
        .byte "\th = int(h)",10
        .byte "\treturn -2 if h == -1 else h",10
        .byte 0
; <hfind>((8, t, k, h)): the entry of the key k, its hash h, in the dict
; or set t, or -1: lookdict's way. The entries whose stored hash is h,
; in probe order (<ht> 0); each the same object, or ==, the stored key
; first (startkey == key). An __eq__ that changed the table or the entry
; starts it again (#8.5). Called as <ht>(8, t, k, h) (a tail call).
gl_hfind:
        .byte "def <hfind>(a):",10
        .byte "\to, t, k, h = a",10
        .byte "\twhile True:",10
        .byte "\t\tg = <ht>(6, t)",10
        .byte "\t\tr = -1",10
        .byte "\t\tfor i in <ht>(0, t, h):",10
        .byte "\t\t\tkk = <ht>(1, t, i)",10
        .byte "\t\t\tif kk is k:",10
        .byte "\t\t\t\treturn i",10
        .byte "\t\t\te = False",10
        .byte "\t\t\tif kk == k:",10
        .byte "\t\t\t\te = True",10
        .byte "\t\t\tif <ht>(6, t) != g or <ht>(1, t, i) is not kk:",10
        .byte "\t\t\t\tr = -2",10
        .byte "\t\t\t\tbreak",10
        .byte "\t\t\tif e:",10
        .byte "\t\t\t\treturn i",10
        .byte "\t\tif r == -1:",10
        .byte "\t\t\treturn -1",10
        .byte 0
; <hop>(*a): a dict's or set's operation on one key, the one dn_hop
; names (dunders.s HOP_*: <ht>(9), read first, never later: the next
; redirect overwrites it, #53; <hmap> and <hset> the same), when the key's (or a stored
; key's) __hash__ or __eq__ must run: hash(k) once, <hfind>, then the
; entry read, written, added or deleted natively (<ht> 2-5). dict.pop
; of an empty dict hashes nothing, as CPython 3.13's.
gl_hop:
        .byte "def <hop>(*a):",10
        .byte "\to = <ht>(9)",10
        .byte "\tif o == 3 or o == 4:",10
        .byte "\t\tk, t = a",10
        .byte "\t\ty = type(t)",10
        .byte "\t\tif y is dict or y is set or y is frozenset:",10
        .byte "\t\t\tr = <ht>(8, t, k, hash(k)) >= 0",10
        .byte "\t\telse:",10
        .byte "\t\t\tw, t = <ht>(12, t)",10
        .byte "\t\t\tr = False",10
        .byte "\t\t\tif w == 0:",10
        .byte "\t\t\t\tr = <ht>(8, t, k, hash(k)) >= 0",10
        .byte "\t\t\telif w == 2:",10
        .byte "\t\t\t\tif type(k) is tuple and len(k) == 2:",10
        .byte "\t\t\t\t\ti = <ht>(8, t, k[0], hash(k[0]))",10
        .byte "\t\t\t\t\tif i >= 0:",10
        .byte "\t\t\t\t\t\tv = <ht>(2, t, i)",10
        .byte "\t\t\t\t\t\tr = v is k[1] or v == k[1]",10
        .byte "\t\t\telse:",10
        .byte "\t\t\t\tfor v in t.values():",10
        .byte "\t\t\t\t\tif v is k or v == k:",10
        .byte "\t\t\t\t\t\tr = True",10
        .byte "\t\t\t\t\t\tbreak",10
        .byte "\t\treturn r == (o == 3)",10
        .byte "\tif o == 1:",10
        .byte "\t\tv, t, k = a",10
        .byte "\telse:",10
        .byte "\t\tt = a[0]",10
        .byte "\t\tk = a[1]",10
        .byte "\tif o == 6 and not t:",10
        .byte "\t\tif len(a) > 2:",10
        .byte "\t\t\treturn a[2]",10
        .byte "\t\traise KeyError(k)",10
        .byte "\th = hash(k)",10
        .byte "\ti = <ht>(8, t, k, h)",10
        .byte "\tif o == 0:",10
        .byte "\t\tif i < 0:",10
        .byte "\t\t\traise KeyError(k)",10
        .byte "\t\treturn <ht>(2, t, i)",10
        .byte "\tif o == 1:",10
        .byte "\t\tif i < 0:",10
        .byte "\t\t\t<ht>(4, t, h, k, v)",10
        .byte "\t\telse:",10
        .byte "\t\t\t<ht>(3, t, i, v)",10
        .byte "\t\treturn",10
        .byte "\tif o == 5:",10
        .byte "\t\tif i >= 0:",10
        .byte "\t\t\treturn <ht>(2, t, i)",10
        .byte "\t\treturn a[2] if len(a) > 2 else None",10
        .byte "\tif o == 7:",10
        .byte "\t\tif i >= 0:",10
        .byte "\t\t\treturn <ht>(2, t, i)",10
        .byte "\t\tv = a[2] if len(a) > 2 else None",10
        .byte "\t\t<ht>(4, t, h, k, v)",10
        .byte "\t\treturn v",10
        .byte "\tif o == 8:",10
        .byte "\t\tif i < 0:",10
        .byte "\t\t\t<ht>(4, t, h, k, None)",10
        .byte "\t\treturn",10
        .byte "\tif i < 0:",10
        .byte "\t\tif o == 6 and len(a) > 2:",10
        .byte "\t\t\treturn a[2]",10
        .byte "\t\tif o == 10:",10
        .byte "\t\t\treturn",10
        .byte "\t\traise KeyError(k)",10
        .byte "\tv = <ht>(2, t, i)",10
        .byte "\t<ht>(5, t, i)",10
        .byte "\tif o == 6:",10
        .byte "\t\treturn v",10
        .byte 0
; <hmap>(*a, **kw): a dict's many-key operations (dn_hop: dunders.s
; HOP_*), when an instance's __hash__ or __eq__ must run (U14b): each
; key through d[k] = v (its own redirect, <hop>), or with the stored
; hash CPython reuses (<ht> 10) put in after <hfind> (<ht> 8, 3, 4); a
; dict copied into an empty one from a clean one compares nothing (a
; clone in CPython).
gl_hmap:
        .byte "def <hmap>(*a, **kw):",10
        .byte "\to = <ht>(9)",10
        .byte "\tdef upd(d, a, kw):",10
        .byte "\t\tif a:",10
        .byte "\t\t\tm = a[0]",10
        .byte "\t\t\tif type(m) is dict:",10
        .byte "\t\t\t\te = <ht>(10, m)",10
        .byte "\t\t\t\tc = len(d) == 0 and <ht>(14, m) == len(m)",10
        .byte "\t\t\t\ti = 0",10
        .byte "\t\t\t\twhile i < len(e):",10
        .byte "\t\t\t\t\th = e[i]",10
        .byte "\t\t\t\t\tk = e[i + 1]",10
        .byte "\t\t\t\t\tv = e[i + 2]",10
        .byte "\t\t\t\t\tj = -1 if c else <ht>(8, d, k, h)",10
        .byte "\t\t\t\t\tif j < 0:",10
        .byte "\t\t\t\t\t\t<ht>(4, d, h, k, v)",10
        .byte "\t\t\t\t\telse:",10
        .byte "\t\t\t\t\t\t<ht>(3, d, j, v)",10
        .byte "\t\t\t\t\ti += 3",10
        .byte "\t\t\telif hasattr(m, 'keys'):",10
        .byte "\t\t\t\tfor k in m.keys():",10
        .byte "\t\t\t\t\td[k] = m[k]",10
        .byte "\t\t\telse:",10
        .byte "\t\t\t\tn = 0",10
        .byte "\t\t\t\tfor p in m:",10
        .byte "\t\t\t\t\ttry:",10
        .byte "\t\t\t\t\t\tq = [x for x in p]",10
        .byte "\t\t\t\t\texcept TypeError:",10
        .byte "\t\t\t\t\t\traise TypeError('cannot convert dictionary update sequence element #' + str(n) + ' to a sequence')",10
        .byte "\t\t\t\t\tif len(q) != 2:",10
        .byte "\t\t\t\t\t\traise ValueError('dictionary update sequence element #' + str(n) + ' has length ' + str(len(q)) + '; 2 is required')",10
        .byte "\t\t\t\t\td[q[0]] = q[1]",10
        .byte "\t\t\t\t\tn += 1",10
        .byte "\t\tfor k in kw:",10
        .byte "\t\t\td[k] = kw[k]",10
        .byte "\tif o == 12:",10
        .byte "\t\td = {}",10
        .byte "\t\ti = 0",10
        .byte "\t\twhile i < len(a):",10
        .byte "\t\t\td[a[i]] = a[i + 1]",10
        .byte "\t\t\ti += 2",10
        .byte "\t\treturn d",10
        .byte "\tif o == 13:",10
        .byte "\t\ta[1].add(a[0])",10
        .byte "\t\treturn",10
        .byte "\tif o == 14:",10
        .byte "\t\ta[2][a[0]] = a[1]",10
        .byte "\t\treturn",10
        .byte "\tif o == 17:",10
        .byte "\t\td = {}",10
        .byte "\t\tv = a[1] if len(a) > 1 else None",10
        .byte "\t\tm = a[0]",10
        .byte "\t\tif type(m) is dict or type(m) is set or type(m) is frozenset:",10
        .byte "\t\t\te = <ht>(10, m)",10
        .byte "\t\t\ts = 3 if type(m) is dict else 2",10
        .byte "\t\t\ti = 0",10
        .byte "\t\t\twhile i < len(e):",10
        .byte "\t\t\t\tj = <ht>(8, d, e[i + 1], e[i])",10
        .byte "\t\t\t\tif j < 0:",10
        .byte "\t\t\t\t\t<ht>(4, d, e[i], e[i + 1], v)",10
        .byte "\t\t\t\telse:",10
        .byte "\t\t\t\t\t<ht>(3, d, j, v)",10
        .byte "\t\t\t\ti += s",10
        .byte "\t\telse:",10
        .byte "\t\t\tfor k in m:",10
        .byte "\t\t\t\td[k] = v",10
        .byte "\t\treturn d",10
        .byte "\tif o == 11:",10
        .byte "\t\tx, y, k = a",10
        .byte "\t\tif k == 52:",10
        .byte "\t\t\tupd(x, (y,), {})",10
        .byte "\t\t\treturn x",10
        .byte "\t\td = {}",10
        .byte "\t\tupd(d, (x,), {})",10
        .byte "\t\tupd(d, (y,), {})",10
        .byte "\t\treturn d",10
        .byte "\tif o == 15 or o == 32:",10
        .byte "\t\td = {}",10
        .byte "\t\tupd(d, a, kw)",10
        .byte "\t\treturn d",10
        .byte "\tupd(a[0], a[1:], kw)",10
        .byte 0
; <hset>(*a): a set's many-key operations and operators (dn_hop),
; setobject.c's algorithms: a set's stored hashes reused, an iterable's
; items hashed, the smaller set walked, a set merged into an empty one
; the native copy (set(x): nothing compared, its layout CPython's)
; swapped in (<ht> 11), a set or dict merged in sized first as set_merge
; does (<ht> 13), &= a swap of bodies (U14b).
gl_hset:
        .byte "def <hset>(*a):",10
        .byte "\to = <ht>(9)",10
        .byte "\tdef isset(x):",10
        .byte "\t\treturn type(x) is set or type(x) is frozenset",10
        .byte "\tdef new(t):",10
        .byte "\t\treturn set() if type(t) is set else frozenset()",10
        .byte "\tdef has(t, k, h):",10
        .byte "\t\treturn <ht>(8, t, k, h) >= 0",10
        .byte "\tdef add(t, k, h):",10
        .byte "\t\tif <ht>(8, t, k, h) < 0:",10
        .byte "\t\t\t<ht>(4, t, h, k, None)",10
        .byte "\tdef cp(t):",10
        .byte "\t\tr = new(t)",10
        .byte "\t\t<ht>(11, r, set(t))",10
        .byte "\t\treturn r",10
        .byte "\tdef upd(r, x):",10
        .byte "\t\tif isset(x):",10
        .byte "\t\t\tif len(r) == 0:",10
        .byte "\t\t\t\t<ht>(11, r, set(x))",10
        .byte "\t\t\t\treturn",10
        .byte "\t\t\t<ht>(13, r, len(x))",10
        .byte "\t\t\te = <ht>(10, x)",10
        .byte "\t\t\ti = 0",10
        .byte "\t\t\twhile i < len(e):",10
        .byte "\t\t\t\tadd(r, e[i + 1], e[i])",10
        .byte "\t\t\t\ti += 2",10
        .byte "\t\telif type(x) is dict:",10
        .byte "\t\t\t<ht>(13, r, len(x))",10
        .byte "\t\t\te = <ht>(10, x)",10
        .byte "\t\t\ti = 0",10
        .byte "\t\t\twhile i < len(e):",10
        .byte "\t\t\t\tadd(r, e[i + 1], e[i])",10
        .byte "\t\t\t\ti += 3",10
        .byte "\t\telse:",10
        .byte "\t\t\tfor k in x:",10
        .byte "\t\t\t\tadd(r, k, hash(k))",10
        .byte "\tdef inter(so, x):",10
        .byte "\t\tr = new(so)",10
        .byte "\t\tif isset(x):",10
        .byte "\t\t\tif len(x) > len(so):",10
        .byte "\t\t\t\tso, x = x, so",10
        .byte "\t\t\te = <ht>(10, x)",10
        .byte "\t\t\ti = 0",10
        .byte "\t\t\twhile i < len(e):",10
        .byte "\t\t\t\tif has(so, e[i + 1], e[i]):",10
        .byte "\t\t\t\t\tadd(r, e[i + 1], e[i])",10
        .byte "\t\t\t\ti += 2",10
        .byte "\t\telse:",10
        .byte "\t\t\tfor k in x:",10
        .byte "\t\t\t\th = hash(k)",10
        .byte "\t\t\t\tif has(so, k, h):",10
        .byte "\t\t\t\t\tadd(r, k, h)",10
        .byte "\t\t\t\t\tif len(r) >= len(so):",10
        .byte "\t\t\t\t\t\tbreak",10
        .byte "\t\treturn r",10
        .byte "\tdef diffu(so, x):",10
        .byte "\t\tif so is x:",10
        .byte "\t\t\tso.clear()",10
        .byte "\t\telif isset(x):",10
        .byte "\t\t\te = <ht>(10, x)",10
        .byte "\t\t\ti = 0",10
        .byte "\t\t\twhile i < len(e):",10
        .byte "\t\t\t\tj = <ht>(8, so, e[i + 1], e[i])",10
        .byte "\t\t\t\tif j >= 0:",10
        .byte "\t\t\t\t\t<ht>(5, so, j)",10
        .byte "\t\t\t\ti += 2",10
        .byte "\t\telse:",10
        .byte "\t\t\tfor k in x:",10
        .byte "\t\t\t\tj = <ht>(8, so, k, hash(k))",10
        .byte "\t\t\t\tif j >= 0:",10
        .byte "\t\t\t\t\t<ht>(5, so, j)",10
        .byte "\tdef diff(so, x):",10
        .byte "\t\tif isset(x) or type(x) is dict:",10
        .byte "\t\t\tif (len(so) >> 2) <= len(x):",10
        .byte "\t\t\t\tr = new(so)",10
        .byte "\t\t\t\te = <ht>(10, so)",10
        .byte "\t\t\t\ti = 0",10
        .byte "\t\t\t\twhile i < len(e):",10
        .byte "\t\t\t\t\tif not has(x, e[i + 1], e[i]):",10
        .byte "\t\t\t\t\t\tadd(r, e[i + 1], e[i])",10
        .byte "\t\t\t\t\ti += 2",10
        .byte "\t\t\t\treturn r",10
        .byte "\t\tr = cp(so)",10
        .byte "\t\tdiffu(r, x)",10
        .byte "\t\treturn r",10
        .byte "\tdef symu(so, x):",10
        .byte "\t\tif so is x:",10
        .byte "\t\t\tso.clear()",10
        .byte "\t\t\treturn",10
        .byte "\t\tif not (isset(x) or type(x) is dict):",10
        .byte "\t\t\ty = new(so)",10
        .byte "\t\t\tupd(y, x)",10
        .byte "\t\t\tx = y",10
        .byte "\t\te = <ht>(10, x)",10
        .byte "\t\ts = 3 if type(x) is dict else 2",10
        .byte "\t\ti = 0",10
        .byte "\t\twhile i < len(e):",10
        .byte "\t\t\tj = <ht>(8, so, e[i + 1], e[i])",10
        .byte "\t\t\tif j >= 0:",10
        .byte "\t\t\t\t<ht>(5, so, j)",10
        .byte "\t\t\telse:",10
        .byte "\t\t\t\tadd(so, e[i + 1], e[i])",10
        .byte "\t\t\ti += s",10
        .byte "\tdef symd(so, x):",10
        .byte "\t\ty = new(so)",10
        .byte "\t\tupd(y, x)",10
        .byte "\t\tsymu(y, so)",10
        .byte "\t\treturn y",10
        .byte "\tdef sub(so, x):",10
        .byte "\t\tif not isset(x):",10
        .byte "\t\t\treturn len(inter(so, x)) == len(so)",10
        .byte "\t\tif len(so) > len(x):",10
        .byte "\t\t\treturn False",10
        .byte "\t\te = <ht>(10, so)",10
        .byte "\t\ti = 0",10
        .byte "\t\twhile i < len(e):",10
        .byte "\t\t\tif not has(x, e[i + 1], e[i]):",10
        .byte "\t\t\t\treturn False",10
        .byte "\t\t\ti += 2",10
        .byte "\t\treturn True",10
        .byte "\tdef sup(so, x):",10
        .byte "\t\tif isset(x):",10
        .byte "\t\t\treturn sub(x, so)",10
        .byte "\t\tfor k in x:",10
        .byte "\t\t\tif not has(so, k, hash(k)):",10
        .byte "\t\t\t\treturn False",10
        .byte "\t\treturn True",10
        .byte "\tdef disj(so, x):",10
        .byte "\t\tif so is x:",10
        .byte "\t\t\treturn len(so) == 0",10
        .byte "\t\tif isset(x):",10
        .byte "\t\t\tif len(x) > len(so):",10
        .byte "\t\t\t\tso, x = x, so",10
        .byte "\t\t\te = <ht>(10, x)",10
        .byte "\t\t\ti = 0",10
        .byte "\t\t\twhile i < len(e):",10
        .byte "\t\t\t\tif has(so, e[i + 1], e[i]):",10
        .byte "\t\t\t\t\treturn False",10
        .byte "\t\t\t\ti += 2",10
        .byte "\t\t\treturn True",10
        .byte "\t\tfor k in x:",10
        .byte "\t\t\tif has(so, k, hash(k)):",10
        .byte "\t\t\t\treturn False",10
        .byte "\t\treturn True",10
        .byte "\tdef union(so, xs):",10
        .byte "\t\tr = cp(so)",10
        .byte "\t\tfor x in xs:",10
        .byte "\t\t\tupd(r, x)",10
        .byte "\t\treturn r",10
        .byte "\tdef inters(so, xs):",10
        .byte "\t\tif not xs:",10
        .byte "\t\t\treturn cp(so)",10
        .byte "\t\tr = so",10
        .byte "\t\tfor x in xs:",10
        .byte "\t\t\tr = inter(r, x)",10
        .byte "\t\treturn r",10
        .byte "\tdef diffs(so, xs):",10
        .byte "\t\tif not xs:",10
        .byte "\t\t\treturn cp(so)",10
        .byte "\t\tr = diff(so, xs[0])",10
        .byte "\t\tfor x in xs[1:]:",10
        .byte "\t\t\tdiffu(r, x)",10
        .byte "\t\treturn r",10
        .byte "\tif o == 18:",10
        .byte "\t\ts = set()",10
        .byte "\t\tfor x in a:",10
        .byte "\t\t\ts.add(x)",10
        .byte "\t\treturn s",10
        .byte "\tif o == 19 or o == 20:",10
        .byte "\t\ts = set() if o == 19 else frozenset()",10
        .byte "\t\tif a:",10
        .byte "\t\t\tif o == 20 and type(a[0]) is frozenset:",10
        .byte "\t\t\t\treturn a[0]",10
        .byte "\t\t\tupd(s, a[0])",10
        .byte "\t\treturn s",10
        .byte "\tif o == 11:",10
        .byte "\t\tx, y, k = a",10
        .byte "\t\tif k >= 32 and type(x) is set:",10
        .byte "\t\t\tk -= 32",10
        .byte "\t\t\tif k == 20:",10
        .byte "\t\t\t\tupd(x, y)",10
        .byte "\t\t\telif k == 18:",10
        .byte "\t\t\t\t<ht>(11, x, inter(x, y))",10
        .byte "\t\t\telif k == 1:",10
        .byte "\t\t\t\tdiffu(x, y)",10
        .byte "\t\t\telse:",10
        .byte "\t\t\t\tsymu(x, y)",10
        .byte "\t\t\treturn x",10
        .byte "\t\tif k >= 32:",10
        .byte "\t\t\tk -= 32",10
        .byte "\t\tif k == 20:",10
        .byte "\t\t\treturn union(x, (y,))",10
        .byte "\t\tif k == 18:",10
        .byte "\t\t\treturn inter(x, y)",10
        .byte "\t\tif k == 1:",10
        .byte "\t\t\treturn diff(x, y)",10
        .byte "\t\tif k == 19:",10
        .byte "\t\t\treturn symd(x, y)",10
        .byte "\t\tif k == 5 or k == 6:",10
        .byte "\t\t\tr = len(x) == len(y) and sub(x, y)",10
        .byte "\t\t\treturn r if k == 5 else not r",10
        .byte "\t\tif k == 8:",10
        .byte "\t\t\treturn sub(x, y)",10
        .byte "\t\tif k == 7:",10
        .byte "\t\t\treturn len(x) < len(y) and sub(x, y)",10
        .byte "\t\tif k == 10:",10
        .byte "\t\t\treturn sup(x, y)",10
        .byte "\t\treturn len(x) > len(y) and sup(x, y)",10
        .byte "\ts = a[0]",10
        .byte "\txs = a[1:]",10
        .byte "\tif o == 21:",10
        .byte "\t\tfor x in xs:",10
        .byte "\t\t\tupd(s, x)",10
        .byte "\t\treturn",10
        .byte "\tif o == 22:",10
        .byte "\t\treturn union(s, xs)",10
        .byte "\tif o == 23:",10
        .byte "\t\treturn inters(s, xs)",10
        .byte "\tif o == 24:",10
        .byte "\t\treturn diffs(s, xs)",10
        .byte "\tif o == 25:",10
        .byte "\t\treturn symd(s, xs[0])",10
        .byte "\tif o == 26:",10
        .byte "\t\treturn sub(s, xs[0])",10
        .byte "\tif o == 27:",10
        .byte "\t\treturn sup(s, xs[0])",10
        .byte "\tif o == 28:",10
        .byte "\t\treturn disj(s, xs[0])",10
        .byte "\tif o == 29:",10
        .byte "\t\t<ht>(11, s, inters(s, xs))",10
        .byte "\t\treturn",10
        .byte "\tif o == 30:",10
        .byte "\t\tfor x in xs:",10
        .byte "\t\t\tdiffu(s, x)",10
        .byte "\t\treturn",10
        .byte "\tsymu(s, xs[0])",10
        .byte 0
gl_callit:
        .byte "def <callit>(a):",10
        .byte "\tf, s = a",10
        .byte "\twhile True:",10
        .byte "\t\tv = f()",10
        .byte "\t\tif v == s:",10
        .byte "\t\t\treturn",10
        .byte "\t\tyield v",10
        .byte 0
