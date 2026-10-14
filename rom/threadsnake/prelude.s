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
        .byte "    lst, key, rev = a",10
        .byte "    <keysort>(lst, lst, [key(x) for x in lst], rev)",10
        .byte "    return lst",10
        .byte "def <sort>(a):",10
        .byte "    lst, key, rev = a",10
        .byte "    items = <detach>(lst)",10    ; nothing may raise between this and try:
        .byte "    done = False",10              ; (no call, poll or allocation), or a raise
                                                ; leaves the list empty (#39)
        .byte "    try:",10
        .byte "        <keysort>(items, items, [key(x) for x in items], rev)",10
        .byte "        done = True",10
        .byte "    finally:",10
        .byte "        <detach>(lst, items, done)",10
        .byte "def <minmax>(a):",10
        .byte "    it, key, big, dflt = a",10
        .byte "    first = True",10
        .byte "    for x in it:",10
        .byte "        k = key(x)",10
        .byte "        if first:",10
        .byte "            first = False",10
        .byte "            best = x",10
        .byte "            bk = k",10
        .byte "        elif big:",10
        .byte "            if k > bk:",10
        .byte "                best = x",10
        .byte "                bk = k",10
        .byte "        elif k < bk:",10
        .byte "            best = x",10
        .byte "            bk = k",10
        .byte "    if first:",10
        .byte "        if dflt:",10
        .byte "            return dflt[0]",10
        .byte "        <mmempty>(big)",10
        .byte "    return best",10
        .byte "def <pythia>(a):",10
        .byte "    if <py>(0) is None:",10
        .byte "        <py>(1)",10
        .byte "    return <py>(0)",10
        .byte "def <reserve>():",10
        .byte "    if <py>(0) is None:",10
        .byte "        <py>(1)",10
        .byte "    <py>(0).serve()",10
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
        .assert * - gl_src = (PL_LAST + 1 - PL_VIA) * 2, "a generator helper without its source"
gl_raise:                       ; (U15b, unwind.s op_raise: a class with
        .byte "def <raise>(c, *f):",10   ; an __init__ of its own, raised as
        .byte "    if isinstance(c, type):",10 ; a class or as a cause, is
        .byte "        c = c()",10      ; called here: C's code runs in a
        .byte "    if not f or not isinstance(c, BaseException):",10 ; call, as
        .byte "        raise c",10      ; CPython's raise calls it; the cause's
                                        ; only once c is one, U18b)
        .byte "    f = f[0]",10
        .byte "    if isinstance(f, type):",10
        .byte "        f = f()",10
        .byte "    raise c from f",10
        .byte 0
gl_via:
        .byte "def <via>(*a, **k):",10
        .byte "    f = <orig>()",10
        .byte "    return f(*[[x for x in v] if <isgen>(v) else v for v in a], **k)",10
        .byte 0
gl_any:
        .byte "def <any>(it):",10
        .byte "    for x in it:",10
        .byte "        if x:",10
        .byte "            return True",10
        .byte "    return False",10
        .byte 0
gl_all:
        .byte "def <all>(it):",10
        .byte "    for x in it:",10
        .byte "        if not x:",10
        .byte "            return False",10
        .byte "    return True",10
        .byte 0
gl_in:
        .byte "def <in>(v, it):",10
        .byte "    for x in it:",10
        .byte "        if x is v or x == v:",10
        .byte "            return True",10
        .byte "    return False",10
        .byte 0
gl_notin:
        .byte "def <notin>(v, it):",10
        .byte "    for x in it:",10
        .byte "        if x is v or x == v:",10
        .byte "            return False",10
        .byte "    return True",10
        .byte 0
gl_list:
        .byte "def <list>(it):",10
        .byte "    return [x for x in it]",10
        .byte 0
gl_unpack:
        .byte "def <unpack>(it, n):",10
        .byte "    out = []",10
        .byte "    for x in it:",10
        .byte "        if len(out) == n:",10
        .byte "            <unpackerr>(n, -1)",10
        .byte "        out.append(x)",10
        .byte "    if len(out) < n:",10
        .byte "        <unpackerr>(n, len(out))",10
        .byte "    return out",10
        .byte 0
gl_enumerate:
        .byte "def <enumerate>(it, start=0):",10
        .byte "    for x in it:",10
        .byte "        yield start, x",10
        .byte "        start += 1",10
        .byte 0
gl_zip:
        .byte "def <zip>(*its, strict=False):",10
        .byte "    its = [iter(x) for x in its]",10
        .byte "    n = len(its)",10
        .byte "    while n:",10
        .byte "        row = []",10
        .byte "        for i in range(n):",10
        .byte "            for x in its[i]:",10
        .byte "                row.append(x)",10
        .byte "                break",10
        .byte "            else:",10
        .byte "                if strict:",10
        .byte "                    if i:",10
        .byte "                        <ziperr>(i, 0)",10
        .byte "                    for j in range(1, n):",10
        .byte "                        for x in its[j]:",10
        .byte "                            <ziperr>(j, 1)",10
        .byte "                return",10
        .byte "        yield tuple(row)",10
        .byte 0
gl_map:
        .byte "def <map>(a):",10
        .byte "    f = a[0]",10
        .byte "    its = [iter(x) for x in a[1:]]",10
        .byte "    while True:",10
        .byte "        args = []",10
        .byte "        for it in its:",10
        .byte "            for x in it:",10
        .byte "                args.append(x)",10
        .byte "                break",10
        .byte "            else:",10
        .byte "                return",10
        .byte "        yield f(*args)",10
        .byte 0
gl_filter:
        .byte "def <filter>(a):",10
        .byte "    f, it = a",10
        .byte "    for x in it:",10
        .byte "        if f is None:",10
        .byte "            if x:",10
        .byte "                yield x",10
        .byte "        elif f(x):",10
        .byte "            yield x",10
        .byte 0
gl_mro:                         ; (classes.s: C.mro(), bound to C)
        .byte "def <mro>(v):",10
        .byte "    return [x for x in v.__mro__]",10
        .byte 0
gl_getattr3:                    ; (classes.s: getattr(o, n, default))
        .byte "def <getattr3>(a):",10
        .byte "    v, n, s = a",10
        .byte "    try:",10
        .byte "        return getattr(v, n)",10
        .byte "    except AttributeError:",10
        .byte "        return s",10
        .byte 0
gl_hasattr:                     ; (hasattr(o, n))
        .byte "def <hasattr>(a):",10
        .byte "    v, n = a",10
        .byte "    try:",10
        .byte "        getattr(v, n)",10
        .byte "    except AttributeError:",10
        .byte "        return False",10
        .byte "    return True",10
        .byte 0
gl_callp:                       ; (classes.s: a property's setter or
        .byte "def <callp>(a):",10   ; deleter, for setattr/delattr)
        .byte "    a[0](*a[1:])",10
        .byte 0
gl_strc:                        ; (U9: str()/repr() of a container that
        .byte "def <strc>(x):",10    ; holds an instance: in bytecode, its
        .byte "    def r(v, o):",10  ; reprs by repr(), as CPython builds it)
        .byte "        t = type(v)",10
        .byte "        if t is list or t is tuple or t is dict or t is set or t is frozenset:",10
        .byte "            for w in o:",10
        .byte "                if w is v:",10
        .byte "                    return '[...]' if t is list else '{...}' if t is dict else '(...)'",10
        .byte "            o.append(v)",10
        .byte "            try:",10
        .byte "                if t is dict:",10
        .byte "                    s = '{' + ', '.join([r(k, o) + ': ' + r(e, o) for k, e in v.items()]) + '}'",10
        .byte "                else:",10
        .byte "                    s = ', '.join([r(e, o) for e in v])",10
        .byte "                    if t is list:",10
        .byte "                        s = '[' + s + ']'",10
        .byte "                    elif t is tuple:",10
        .byte "                        s = '(' + s + (',)' if len(v) == 1 else ')')",10
        .byte "                    elif not v:",10
        .byte "                        s = t.__name__ + '()'",10
        .byte "                    elif t is set:",10
        .byte "                        s = '{' + s + '}'",10
        .byte "                    else:",10
        .byte "                        s = 'frozenset({' + s + '})'",10
        .byte "            finally:",10
        .byte "                o.pop()",10
        .byte "            return s",10
        .byte "        n = t.__name__",10
        .byte "        if n == 'dict_keys' or n == 'dict_values' or n == 'dict_items':",10
        .byte "            return n + '(' + r(list(v), o) + ')'",10
        .byte "        return repr(v)",10
        .byte "    return r(x, <rset>())",10
        .byte 0
gl_print:                       ; (U9: print, its arguments str()'d and
        .byte "def <print>(*a, **k):",10 ; written one by one, as CPython's;
        .byte "    s = k.get('sep')",10  ; sep and end checked natively already)
        .byte "    e = k.get('end')",10
        .byte "    if s is None:",10
        .byte "        s = ' '",10
        .byte "    if e is None:",10
        .byte "        e = chr(10)",10
        .byte "    n = 0",10
        .byte "    for x in a:",10
        .byte "        if n:",10
        .byte "            print(s, end='')",10
        .byte "        print(str(x), end='')",10
        .byte "        n = 1",10
        .byte "    print(e, end='')",10
        .byte 0
gl_echo:                        ; (U9: the REPL's echo; PRINT_EXPR runs
        .byte "def <echo>(x):",10    ; again on the None it gives)
        .byte "    if x is not None:",10
        .byte "        print(repr(x))",10
        .byte 0
gl_objne:                       ; (U9: object.__ne__: the class's __eq__,
        .byte "def <objne>(a):",10   ; inverted, NotImplemented passed on)
        .byte "    x, y = a",10
        .byte "    r = type(x).__eq__(x, y)",10
        .byte "    if r is NotImplemented:",10
        .byte "        return r",10
        .byte "    return not r",10
        .byte 0
gl_next2:                       ; (U10: next(it, d) of an instance)
        .byte "def <next2>(a):",10
        .byte "    it, d = a",10
        .byte "    try:",10
        .byte "        return next(it)",10
        .byte "    except StopIteration:",10
        .byte "        return d",10
        .byte 0
gl_seqit:                       ; (U11: __getitem__ alone, iterated)
        .byte "def <seqiter>(o):",10
        .byte "    i = 0",10
        .byte "    while True:",10
        .byte "        try:",10
        .byte "            v = o[i]",10
        .byte "        except IndexError:",10
        .byte "            return",10
        .byte "        yield v",10
        .byte "        i += 1",10
        .byte 0
gl_bool:                        ; (U11: bool(x), its `if` a truth op)
        .byte "def <bool>(x):",10
        .byte "    return True if x else False",10
        .byte 0
gl_rev:                         ; (#45.2: reversed() of __len__ and
        .byte "def <rev>(o):",10     ; __getitem__: its len() at once)
        .byte "    n = len(o)",10
        .byte "    return (o[i] for i in range(n - 1, -1, -1))",10
        .byte 0
; <binop>(a, b, k): BINARY's op k again, in bytecode (dunders.s
; dn_redirect, U12): ==, != and ordering of two lists, tuples or dicts
; holding instances, CPython's way (an item's own == first); U13: the
; record's arithmetic too (a + b ...), so every op it names has its
; bytecode.
gl_binop:
        .byte "def <binop>(a, b, k):",10
        .byte "    if k < 5 or k > 10:",10
        .byte "        if k == 0:",10
        .byte "            return a + b",10
        .byte "        if k == 1:",10
        .byte "            return a - b",10
        .byte "        if k == 2:",10
        .byte "            return a * b",10
        .byte "        if k == 3:",10
        .byte "            return a // b",10
        .byte "        if k == 4:",10
        .byte "            return a % b",10
        .byte "        if k == 15:",10
        .byte "            return a ** b",10
        .byte "        if k == 16:",10
        .byte "            return a << b",10
        .byte "        if k == 17:",10
        .byte "            return a >> b",10
        .byte "        if k == 18:",10
        .byte "            return a & b",10
        .byte "        if k == 19:",10
        .byte "            return a ^ b",10
        .byte "        return a | b",10
        .byte "    if type(a) is dict:",10
        .byte "        r = len(a) == len(b)",10
        .byte "        if r:",10
        .byte "            e = <ht>(10, a)",10
        .byte "            i = 0",10
        .byte "            while i < len(e):",10
        .byte "                j = <ht>(8, b, e[i + 1], e[i])",10
        .byte "                if j < 0:",10
        .byte "                    r = False",10
        .byte "                    break",10
        .byte "                x = e[i + 2]",10
        .byte "                y = <ht>(2, b, j)",10
        .byte "                if not (x is y or x == y):",10
        .byte "                    r = False",10
        .byte "                    break",10
        .byte "                i += 3",10
        .byte "        return r if k == 5 else not r",10
        .byte "    n = len(a)",10
        .byte "    m = len(b)",10
        .byte "    if (k == 5 or k == 6) and n != m:",10
        .byte "        return k == 6",10
        .byte "    i = 0",10
        .byte "    while i < n and i < m:",10
        .byte "        x = a[i]",10
        .byte "        y = b[i]",10
        .byte "        if not (x is y or x == y):",10
        .byte "            break",10
        .byte "        i += 1",10
        .byte "    if i >= n or i >= m:",10
        .byte "        x = n",10
        .byte "        y = m",10
        .byte "    elif k == 5:",10
        .byte "        return False",10
        .byte "    elif k == 6:",10
        .byte "        return True",10
        .byte "    if k == 5:",10
        .byte "        return x == y",10
        .byte "    if k == 6:",10
        .byte "        return x != y",10
        .byte "    if k == 7:",10
        .byte "        return x < y",10
        .byte "    if k == 8:",10
        .byte "        return x <= y",10
        .byte "    if k == 9:",10
        .byte "        return x > y",10
        .byte "    return x >= y",10
        .byte 0
gl_lindex:                      ; (U12: list/tuple .index over instances)
        .byte "def <lindex>(s, v, *a):",10
        .byte "    n = len(s)",10
        .byte "    i = a[0] if a else 0",10
        .byte "    e = a[1] if len(a) > 1 else n",10
        .byte "    if i < 0:",10
        .byte "        i = max(i + n, 0)",10
        .byte "    if e < 0:",10
        .byte "        e = max(e + n, 0)",10
        .byte "    while i < e and i < len(s):",10
        .byte "        x = s[i]",10
        .byte "        if x is v or x == v:",10
        .byte "            return i",10
        .byte "        i += 1",10
        .byte "    if type(s) is tuple:",10
        .byte "        raise ValueError('tuple.index(x): x not in tuple')",10
        .byte "    raise ValueError(repr(v) + ' is not in list')",10
        .byte 0
gl_lcount:                      ; (U12: list/tuple .count over instances)
        .byte "def <lcount>(s, v):",10
        .byte "    c = 0",10
        .byte "    for x in s:",10
        .byte "        if x is v or x == v:",10
        .byte "            c += 1",10
        .byte "    return c",10
        .byte 0
gl_lremove:                     ; (U12: list.remove over instances)
        .byte "def <lremove>(s, v):",10
        .byte "    i = 0",10
        .byte "    while i < len(s):",10
        .byte "        x = s[i]",10
        .byte "        if x is v or x == v:",10
        .byte "            del s[i]",10
        .byte "            return",10
        .byte "        i += 1",10
        .byte "    raise ValueError('list.remove(x): x not in list')",10
        .byte 0
gl_ksort:                       ; (U13: <keysort>(lst, items, keys, rev) in
                                ; bytecode, methods.s ms_sort's way, compare
                                ; for compare: CPython's below 64 items)
        .byte "def <ksort>(lst, items, keys, rev):",10
        .byte "    n = len(keys)",10
        .byte "    a = [i for i in range(n)]",10
        .byte "    rev = bool(rev)",10
        .byte "    if rev:",10
        .byte "        a.reverse()",10
        .byte "    if n < 64:",10
        .byte "        i = 1",10
        .byte "        while i < n and not keys[a[i]] < keys[a[i - 1]]:",10
        .byte "            i += 1",10
        .byte "        if i < n:",10
        .byte "            up = False",10
        .byte "            if i >= 2:",10
        .byte "                if keys[a[0]] < keys[a[i - 1]]:",10
        .byte "                    up = True",10
        .byte "                else:",10
        .byte "                    lo = 0",10
        .byte "                    hi = i - 1",10
        .byte "                    while lo < hi:",10
        .byte "                        a[lo], a[hi] = a[hi], a[lo]",10
        .byte "                        lo += 1",10
        .byte "                        hi -= 1",10
        .byte "            if not up:",10
        .byte "                i += 1",10
        .byte "                q = 0",10
        .byte "                while i <= n:",10
        .byte "                    if i == n:",10
        .byte "                        e = True",10
        .byte "                    elif keys[a[i]] < keys[a[i - 1]]:",10
        .byte "                        e = False",10
        .byte "                    elif keys[a[i - 1]] < keys[a[i]]:",10
        .byte "                        e = True",10
        .byte "                    else:",10
        .byte "                        q += 1",10
        .byte "                        i += 1",10
        .byte "                        continue",10
        .byte "                    if q:",10
        .byte "                        lo = i - q - 1",10
        .byte "                        hi = i - 1",10
        .byte "                        while lo < hi:",10
        .byte "                            a[lo], a[hi] = a[hi], a[lo]",10
        .byte "                            lo += 1",10
        .byte "                            hi -= 1",10
        .byte "                        q = 0",10
        .byte "                    if e:",10
        .byte "                        break",10
        .byte "                    i += 1",10
        .byte "                lo = 0",10
        .byte "                hi = i - 1",10
        .byte "                while lo < hi:",10
        .byte "                    a[lo], a[hi] = a[hi], a[lo]",10
        .byte "                    lo += 1",10
        .byte "                    hi -= 1",10
        .byte "                while i < n and not keys[a[i]] < keys[a[i - 1]]:",10
        .byte "                    i += 1",10
        .byte "            while i < n:",10
        .byte "                lo = 0",10
        .byte "                hi = i",10
        .byte "                p = keys[a[i]]",10
        .byte "                while lo < hi:",10
        .byte "                    m = (lo + hi) // 2",10
        .byte "                    if p < keys[a[m]]:",10
        .byte "                        hi = m",10
        .byte "                    else:",10
        .byte "                        lo = m + 1",10
        .byte "                a.insert(lo, a.pop(i))",10
        .byte "                i += 1",10
        .byte "    else:",10
        .byte "        w = 1",10
        .byte "        b = [0] * n",10
        .byte "        while w < n:",10
        .byte "            lo = 0",10
        .byte "            while lo < n:",10
        .byte "                mid = min(lo + w, n)",10
        .byte "                hi = min(mid + w, n)",10
        .byte "                i = lo",10
        .byte "                j = mid",10
        .byte "                k = lo",10
        .byte "                while i < mid and j < hi:",10
        .byte "                    if keys[a[j]] < keys[a[i]]:",10
        .byte "                        b[k] = a[j]",10
        .byte "                        j += 1",10
        .byte "                    else:",10
        .byte "                        b[k] = a[i]",10
        .byte "                        i += 1",10
        .byte "                    k += 1",10
        .byte "                while i < mid:",10
        .byte "                    b[k] = a[i]",10
        .byte "                    i += 1",10
        .byte "                    k += 1",10
        .byte "                while j < hi:",10
        .byte "                    b[k] = a[j]",10
        .byte "                    j += 1",10
        .byte "                    k += 1",10
        .byte "                lo = hi",10
        .byte "            a, b = b, a",10
        .byte "            w *= 2",10
        .byte "    if rev:",10
        .byte "        a.reverse()",10
        .byte "    old = [x for x in items]",10
        .byte "    k = 0",10
        .byte "    while k < n:",10
        .byte "        items[k] = old[a[k]]",10
        .byte "        k += 1",10
        .byte 0
gl_sortedn:                     ; (U13: sorted(x) without key=)
        .byte "def <sortedn>(it, **k):",10
        .byte "    lst = [x for x in it]",10
        .byte "    <keysort>(lst, lst, lst, k.get('reverse', False))",10
        .byte "    return lst",10
        .byte 0
gl_lsort:                       ; (U13: list.sort() without key=: <sort>'s
                                ; detach)
        .byte "def <lsort>(lst, **k):",10
        .byte "    items = <detach>(lst)",10
        .byte "    done = False",10
        .byte "    try:",10
        .byte "        <keysort>(items, items, items, k.get('reverse', False))",10
        .byte "        done = True",10
        .byte "    finally:",10
        .byte "        <detach>(lst, items, done)",10
        .byte 0
gl_min:                         ; (U13: min(), max() without key=: val <
                                ; best, val > best, as CPython's min_max)
        .byte "def <min>(*a, **k):",10
        .byte "    first = True",10
        .byte "    for x in (a[0] if len(a) == 1 else a):",10
        .byte "        if first:",10
        .byte "            first = False",10
        .byte "            best = x",10
        .byte "        elif x < best:",10
        .byte "            best = x",10
        .byte "    if first:",10
        .byte "        return k['default']",10
        .byte "    return best",10
        .byte 0
gl_max:
        .byte "def <max>(*a, **k):",10
        .byte "    first = True",10
        .byte "    for x in (a[0] if len(a) == 1 else a):",10
        .byte "        if first:",10
        .byte "            first = False",10
        .byte "            best = x",10
        .byte "        elif x > best:",10
        .byte "            best = x",10
        .byte "    if first:",10
        .byte "        return k['default']",10
        .byte "    return best",10
        .byte 0
gl_sum:                         ; (U13: sum(), result + item)
        .byte "def <sum>(it, *s, **k):",10
        .byte "    r = s[0] if s else k.get('start', 0)",10
        .byte "    for x in it:",10
        .byte "        r = r + x",10
        .byte "    return r",10
        .byte 0
; <hash>(x): hash() of an instance whose class has __hash__, or of a
; tuple or slice holding one (U14): __hash__'s int (CPython's TypeError
; else; -1 is -2), a tuple's from its items' by ts_thash (<ht> 7).
gl_hash:
        .byte "def <hash>(x):",10
        .byte "    t = type(x)",10
        .byte "    if t is tuple:",10
        .byte "        return <ht>(7, x, tuple([hash(y) for y in x]))",10
        .byte "    if t is slice:",10
        .byte "        return <ht>(7, x, (hash(x.start), hash(x.stop), hash(x.step)))",10
        .byte "    h = t.__hash__(x)",10
        .byte "    if not isinstance(h, int):",10
        .byte "        raise TypeError('__hash__ method should return an integer')",10
        .byte "    h = int(h)",10
        .byte "    return -2 if h == -1 else h",10
        .byte 0
; <hfind>((8, t, k, h)): the entry of the key k, its hash h, in the dict
; or set t, or -1: lookdict's way. The entries whose stored hash is h,
; in probe order (<ht> 0); each the same object, or ==, the stored key
; first (startkey == key). An __eq__ that changed the table or the entry
; starts it again (#8.5). Called as <ht>(8, t, k, h) (a tail call).
gl_hfind:
        .byte "def <hfind>(a):",10
        .byte "    o, t, k, h = a",10
        .byte "    while True:",10
        .byte "        g = <ht>(6, t)",10
        .byte "        r = -1",10
        .byte "        for i in <ht>(0, t, h):",10
        .byte "            kk = <ht>(1, t, i)",10
        .byte "            if kk is k:",10
        .byte "                return i",10
        .byte "            e = False",10
        .byte "            if kk == k:",10
        .byte "                e = True",10
        .byte "            if <ht>(6, t) != g or <ht>(1, t, i) is not kk:",10
        .byte "                r = -2",10
        .byte "                break",10
        .byte "            if e:",10
        .byte "                return i",10
        .byte "        if r == -1:",10
        .byte "            return -1",10
        .byte 0
; <hop>(*a): a dict's or set's operation on one key, the one dn_hop
; names (dunders.s HOP_*: <ht>(9), read first, never later: the next
; redirect overwrites it, #53; <hmap> and <hset> the same), when the key's (or a stored
; key's) __hash__ or __eq__ must run: hash(k) once, <hfind>, then the
; entry read, written, added or deleted natively (<ht> 2-5). dict.pop
; of an empty dict hashes nothing, as CPython 3.13's.
gl_hop:
        .byte "def <hop>(*a):",10
        .byte "    o = <ht>(9)",10
        .byte "    if o == 3 or o == 4:",10
        .byte "        k, t = a",10
        .byte "        y = type(t)",10
        .byte "        if y is dict or y is set or y is frozenset:",10
        .byte "            r = <ht>(8, t, k, hash(k)) >= 0",10
        .byte "        else:",10
        .byte "            w, t = <ht>(12, t)",10
        .byte "            r = False",10
        .byte "            if w == 0:",10
        .byte "                r = <ht>(8, t, k, hash(k)) >= 0",10
        .byte "            elif w == 2:",10
        .byte "                if type(k) is tuple and len(k) == 2:",10
        .byte "                    i = <ht>(8, t, k[0], hash(k[0]))",10
        .byte "                    if i >= 0:",10
        .byte "                        v = <ht>(2, t, i)",10
        .byte "                        r = v is k[1] or v == k[1]",10
        .byte "            else:",10
        .byte "                for v in t.values():",10
        .byte "                    if v is k or v == k:",10
        .byte "                        r = True",10
        .byte "                        break",10
        .byte "        return r == (o == 3)",10
        .byte "    if o == 1:",10
        .byte "        v, t, k = a",10
        .byte "    else:",10
        .byte "        t = a[0]",10
        .byte "        k = a[1]",10
        .byte "    if o == 6 and not t:",10
        .byte "        if len(a) > 2:",10
        .byte "            return a[2]",10
        .byte "        raise KeyError(k)",10
        .byte "    h = hash(k)",10
        .byte "    i = <ht>(8, t, k, h)",10
        .byte "    if o == 0:",10
        .byte "        if i < 0:",10
        .byte "            raise KeyError(k)",10
        .byte "        return <ht>(2, t, i)",10
        .byte "    if o == 1:",10
        .byte "        if i < 0:",10
        .byte "            <ht>(4, t, h, k, v)",10
        .byte "        else:",10
        .byte "            <ht>(3, t, i, v)",10
        .byte "        return",10
        .byte "    if o == 5:",10
        .byte "        if i >= 0:",10
        .byte "            return <ht>(2, t, i)",10
        .byte "        return a[2] if len(a) > 2 else None",10
        .byte "    if o == 7:",10
        .byte "        if i >= 0:",10
        .byte "            return <ht>(2, t, i)",10
        .byte "        v = a[2] if len(a) > 2 else None",10
        .byte "        <ht>(4, t, h, k, v)",10
        .byte "        return v",10
        .byte "    if o == 8:",10
        .byte "        if i < 0:",10
        .byte "            <ht>(4, t, h, k, None)",10
        .byte "        return",10
        .byte "    if i < 0:",10
        .byte "        if o == 6 and len(a) > 2:",10
        .byte "            return a[2]",10
        .byte "        if o == 10:",10
        .byte "            return",10
        .byte "        raise KeyError(k)",10
        .byte "    v = <ht>(2, t, i)",10
        .byte "    <ht>(5, t, i)",10
        .byte "    if o == 6:",10
        .byte "        return v",10
        .byte 0
; <hmap>(*a, **kw): a dict's many-key operations (dn_hop: dunders.s
; HOP_*), when an instance's __hash__ or __eq__ must run (U14b): each
; key through d[k] = v (its own redirect, <hop>), or with the stored
; hash CPython reuses (<ht> 10) put in after <hfind> (<ht> 8, 3, 4); a
; dict copied into an empty one from a clean one compares nothing (a
; clone in CPython).
gl_hmap:
        .byte "def <hmap>(*a, **kw):",10
        .byte "    o = <ht>(9)",10
        .byte "    def upd(d, a, kw):",10
        .byte "        if a:",10
        .byte "            m = a[0]",10
        .byte "            if type(m) is dict:",10
        .byte "                e = <ht>(10, m)",10
        .byte "                c = len(d) == 0 and <ht>(14, m) == len(m)",10
        .byte "                i = 0",10
        .byte "                while i < len(e):",10
        .byte "                    h = e[i]",10
        .byte "                    k = e[i + 1]",10
        .byte "                    v = e[i + 2]",10
        .byte "                    j = -1 if c else <ht>(8, d, k, h)",10
        .byte "                    if j < 0:",10
        .byte "                        <ht>(4, d, h, k, v)",10
        .byte "                    else:",10
        .byte "                        <ht>(3, d, j, v)",10
        .byte "                    i += 3",10
        .byte "            elif hasattr(m, 'keys'):",10
        .byte "                for k in m.keys():",10
        .byte "                    d[k] = m[k]",10
        .byte "            else:",10
        .byte "                n = 0",10
        .byte "                for p in m:",10
        .byte "                    try:",10
        .byte "                        q = [x for x in p]",10
        .byte "                    except TypeError:",10
        .byte "                        raise TypeError('cannot convert dictionary update sequence element #' + str(n) + ' to a sequence')",10
        .byte "                    if len(q) != 2:",10
        .byte "                        raise ValueError('dictionary update sequence element #' + str(n) + ' has length ' + str(len(q)) + '; 2 is required')",10
        .byte "                    d[q[0]] = q[1]",10
        .byte "                    n += 1",10
        .byte "        for k in kw:",10
        .byte "            d[k] = kw[k]",10
        .byte "    if o == 12:",10
        .byte "        d = {}",10
        .byte "        i = 0",10
        .byte "        while i < len(a):",10
        .byte "            d[a[i]] = a[i + 1]",10
        .byte "            i += 2",10
        .byte "        return d",10
        .byte "    if o == 13:",10
        .byte "        a[1].add(a[0])",10
        .byte "        return",10
        .byte "    if o == 14:",10
        .byte "        a[2][a[0]] = a[1]",10
        .byte "        return",10
        .byte "    if o == 17:",10
        .byte "        d = {}",10
        .byte "        v = a[1] if len(a) > 1 else None",10
        .byte "        m = a[0]",10
        .byte "        if type(m) is dict or type(m) is set or type(m) is frozenset:",10
        .byte "            e = <ht>(10, m)",10
        .byte "            s = 3 if type(m) is dict else 2",10
        .byte "            i = 0",10
        .byte "            while i < len(e):",10
        .byte "                j = <ht>(8, d, e[i + 1], e[i])",10
        .byte "                if j < 0:",10
        .byte "                    <ht>(4, d, e[i], e[i + 1], v)",10
        .byte "                else:",10
        .byte "                    <ht>(3, d, j, v)",10
        .byte "                i += s",10
        .byte "        else:",10
        .byte "            for k in m:",10
        .byte "                d[k] = v",10
        .byte "        return d",10
        .byte "    if o == 11:",10
        .byte "        x, y, k = a",10
        .byte "        if k == 52:",10
        .byte "            upd(x, (y,), {})",10
        .byte "            return x",10
        .byte "        d = {}",10
        .byte "        upd(d, (x,), {})",10
        .byte "        upd(d, (y,), {})",10
        .byte "        return d",10
        .byte "    if o == 15 or o == 32:",10
        .byte "        d = {}",10
        .byte "        upd(d, a, kw)",10
        .byte "        return d",10
        .byte "    upd(a[0], a[1:], kw)",10
        .byte 0
; <hset>(*a): a set's many-key operations and operators (dn_hop),
; setobject.c's algorithms: a set's stored hashes reused, an iterable's
; items hashed, the smaller set walked, a set merged into an empty one
; the native copy (set(x): nothing compared, its layout CPython's)
; swapped in (<ht> 11), a set or dict merged in sized first as set_merge
; does (<ht> 13), &= a swap of bodies (U14b).
gl_hset:
        .byte "def <hset>(*a):",10
        .byte "    o = <ht>(9)",10
        .byte "    def isset(x):",10
        .byte "        return type(x) is set or type(x) is frozenset",10
        .byte "    def new(t):",10
        .byte "        return set() if type(t) is set else frozenset()",10
        .byte "    def has(t, k, h):",10
        .byte "        return <ht>(8, t, k, h) >= 0",10
        .byte "    def add(t, k, h):",10
        .byte "        if <ht>(8, t, k, h) < 0:",10
        .byte "            <ht>(4, t, h, k, None)",10
        .byte "    def cp(t):",10
        .byte "        r = new(t)",10
        .byte "        <ht>(11, r, set(t))",10
        .byte "        return r",10
        .byte "    def upd(r, x):",10
        .byte "        if isset(x):",10
        .byte "            if len(r) == 0:",10
        .byte "                <ht>(11, r, set(x))",10
        .byte "                return",10
        .byte "            <ht>(13, r, len(x))",10
        .byte "            e = <ht>(10, x)",10
        .byte "            i = 0",10
        .byte "            while i < len(e):",10
        .byte "                add(r, e[i + 1], e[i])",10
        .byte "                i += 2",10
        .byte "        elif type(x) is dict:",10
        .byte "            <ht>(13, r, len(x))",10
        .byte "            e = <ht>(10, x)",10
        .byte "            i = 0",10
        .byte "            while i < len(e):",10
        .byte "                add(r, e[i + 1], e[i])",10
        .byte "                i += 3",10
        .byte "        else:",10
        .byte "            for k in x:",10
        .byte "                add(r, k, hash(k))",10
        .byte "    def inter(so, x):",10
        .byte "        r = new(so)",10
        .byte "        if isset(x):",10
        .byte "            if len(x) > len(so):",10
        .byte "                so, x = x, so",10
        .byte "            e = <ht>(10, x)",10
        .byte "            i = 0",10
        .byte "            while i < len(e):",10
        .byte "                if has(so, e[i + 1], e[i]):",10
        .byte "                    add(r, e[i + 1], e[i])",10
        .byte "                i += 2",10
        .byte "        else:",10
        .byte "            for k in x:",10
        .byte "                h = hash(k)",10
        .byte "                if has(so, k, h):",10
        .byte "                    add(r, k, h)",10
        .byte "                    if len(r) >= len(so):",10
        .byte "                        break",10
        .byte "        return r",10
        .byte "    def diffu(so, x):",10
        .byte "        if so is x:",10
        .byte "            so.clear()",10
        .byte "        elif isset(x):",10
        .byte "            e = <ht>(10, x)",10
        .byte "            i = 0",10
        .byte "            while i < len(e):",10
        .byte "                j = <ht>(8, so, e[i + 1], e[i])",10
        .byte "                if j >= 0:",10
        .byte "                    <ht>(5, so, j)",10
        .byte "                i += 2",10
        .byte "        else:",10
        .byte "            for k in x:",10
        .byte "                j = <ht>(8, so, k, hash(k))",10
        .byte "                if j >= 0:",10
        .byte "                    <ht>(5, so, j)",10
        .byte "    def diff(so, x):",10
        .byte "        if isset(x) or type(x) is dict:",10
        .byte "            if (len(so) >> 2) <= len(x):",10
        .byte "                r = new(so)",10
        .byte "                e = <ht>(10, so)",10
        .byte "                i = 0",10
        .byte "                while i < len(e):",10
        .byte "                    if not has(x, e[i + 1], e[i]):",10
        .byte "                        add(r, e[i + 1], e[i])",10
        .byte "                    i += 2",10
        .byte "                return r",10
        .byte "        r = cp(so)",10
        .byte "        diffu(r, x)",10
        .byte "        return r",10
        .byte "    def symu(so, x):",10
        .byte "        if so is x:",10
        .byte "            so.clear()",10
        .byte "            return",10
        .byte "        if not (isset(x) or type(x) is dict):",10
        .byte "            y = new(so)",10
        .byte "            upd(y, x)",10
        .byte "            x = y",10
        .byte "        e = <ht>(10, x)",10
        .byte "        s = 3 if type(x) is dict else 2",10
        .byte "        i = 0",10
        .byte "        while i < len(e):",10
        .byte "            j = <ht>(8, so, e[i + 1], e[i])",10
        .byte "            if j >= 0:",10
        .byte "                <ht>(5, so, j)",10
        .byte "            else:",10
        .byte "                add(so, e[i + 1], e[i])",10
        .byte "            i += s",10
        .byte "    def symd(so, x):",10
        .byte "        y = new(so)",10
        .byte "        upd(y, x)",10
        .byte "        symu(y, so)",10
        .byte "        return y",10
        .byte "    def sub(so, x):",10
        .byte "        if not isset(x):",10
        .byte "            return len(inter(so, x)) == len(so)",10
        .byte "        if len(so) > len(x):",10
        .byte "            return False",10
        .byte "        e = <ht>(10, so)",10
        .byte "        i = 0",10
        .byte "        while i < len(e):",10
        .byte "            if not has(x, e[i + 1], e[i]):",10
        .byte "                return False",10
        .byte "            i += 2",10
        .byte "        return True",10
        .byte "    def sup(so, x):",10
        .byte "        if isset(x):",10
        .byte "            return sub(x, so)",10
        .byte "        for k in x:",10
        .byte "            if not has(so, k, hash(k)):",10
        .byte "                return False",10
        .byte "        return True",10
        .byte "    def disj(so, x):",10
        .byte "        if so is x:",10
        .byte "            return len(so) == 0",10
        .byte "        if isset(x):",10
        .byte "            if len(x) > len(so):",10
        .byte "                so, x = x, so",10
        .byte "            e = <ht>(10, x)",10
        .byte "            i = 0",10
        .byte "            while i < len(e):",10
        .byte "                if has(so, e[i + 1], e[i]):",10
        .byte "                    return False",10
        .byte "                i += 2",10
        .byte "            return True",10
        .byte "        for k in x:",10
        .byte "            if has(so, k, hash(k)):",10
        .byte "                return False",10
        .byte "        return True",10
        .byte "    def union(so, xs):",10
        .byte "        r = cp(so)",10
        .byte "        for x in xs:",10
        .byte "            upd(r, x)",10
        .byte "        return r",10
        .byte "    def inters(so, xs):",10
        .byte "        if not xs:",10
        .byte "            return cp(so)",10
        .byte "        r = so",10
        .byte "        for x in xs:",10
        .byte "            r = inter(r, x)",10
        .byte "        return r",10
        .byte "    def diffs(so, xs):",10
        .byte "        if not xs:",10
        .byte "            return cp(so)",10
        .byte "        r = diff(so, xs[0])",10
        .byte "        for x in xs[1:]:",10
        .byte "            diffu(r, x)",10
        .byte "        return r",10
        .byte "    if o == 18:",10
        .byte "        s = set()",10
        .byte "        for x in a:",10
        .byte "            s.add(x)",10
        .byte "        return s",10
        .byte "    if o == 19 or o == 20:",10
        .byte "        s = set() if o == 19 else frozenset()",10
        .byte "        if a:",10
        .byte "            if o == 20 and type(a[0]) is frozenset:",10
        .byte "                return a[0]",10
        .byte "            upd(s, a[0])",10
        .byte "        return s",10
        .byte "    if o == 11:",10
        .byte "        x, y, k = a",10
        .byte "        if k >= 32 and type(x) is set:",10
        .byte "            k -= 32",10
        .byte "            if k == 20:",10
        .byte "                upd(x, y)",10
        .byte "            elif k == 18:",10
        .byte "                <ht>(11, x, inter(x, y))",10
        .byte "            elif k == 1:",10
        .byte "                diffu(x, y)",10
        .byte "            else:",10
        .byte "                symu(x, y)",10
        .byte "            return x",10
        .byte "        if k >= 32:",10
        .byte "            k -= 32",10
        .byte "        if k == 20:",10
        .byte "            return union(x, (y,))",10
        .byte "        if k == 18:",10
        .byte "            return inter(x, y)",10
        .byte "        if k == 1:",10
        .byte "            return diff(x, y)",10
        .byte "        if k == 19:",10
        .byte "            return symd(x, y)",10
        .byte "        if k == 5 or k == 6:",10
        .byte "            r = len(x) == len(y) and sub(x, y)",10
        .byte "            return r if k == 5 else not r",10
        .byte "        if k == 8:",10
        .byte "            return sub(x, y)",10
        .byte "        if k == 7:",10
        .byte "            return len(x) < len(y) and sub(x, y)",10
        .byte "        if k == 10:",10
        .byte "            return sup(x, y)",10
        .byte "        return len(x) > len(y) and sup(x, y)",10
        .byte "    s = a[0]",10
        .byte "    xs = a[1:]",10
        .byte "    if o == 21:",10
        .byte "        for x in xs:",10
        .byte "            upd(s, x)",10
        .byte "        return",10
        .byte "    if o == 22:",10
        .byte "        return union(s, xs)",10
        .byte "    if o == 23:",10
        .byte "        return inters(s, xs)",10
        .byte "    if o == 24:",10
        .byte "        return diffs(s, xs)",10
        .byte "    if o == 25:",10
        .byte "        return symd(s, xs[0])",10
        .byte "    if o == 26:",10
        .byte "        return sub(s, xs[0])",10
        .byte "    if o == 27:",10
        .byte "        return sup(s, xs[0])",10
        .byte "    if o == 28:",10
        .byte "        return disj(s, xs[0])",10
        .byte "    if o == 29:",10
        .byte "        <ht>(11, s, inters(s, xs))",10
        .byte "        return",10
        .byte "    if o == 30:",10
        .byte "        for x in xs:",10
        .byte "            diffu(s, x)",10
        .byte "        return",10
        .byte "    symu(s, xs[0])",10
        .byte 0
gl_callit:
        .byte "def <callit>(a):",10
        .byte "    f, s = a",10
        .byte "    while True:",10
        .byte "        v = f()",10
        .byte "        if v == s:",10
        .byte "            return",10
        .byte "        yield v",10
        .byte 0
