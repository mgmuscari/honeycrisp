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
; listobject.c does: the key sees it empty, and <keysort> puts them back;
; an error on the way puts them back too (iters.s ds_restore).
; <minmax>: (iterable, key, max?, default as (d,) or ()), as CPython's
; min_max: the first best item by key, val < best (max: >).
; <pythia>: pythia()'s: the Pythia driver's namespace, compiled and run
; the first time (pythia.s). <reserve>: serve(), loading the driver if
; need be: after an error in an EXEC's code (repl.s ts_resume), and when
; the card asks for the driver at >>> (bridge.s br_attkey).
; =====================================================================

ts_prelude:
        .byte "def <sorted>(a):",10
        .byte "    lst, key, rev = a",10
        .byte "    <keysort>(lst, lst, [key(x) for x in lst], rev)",10
        .byte "    return lst",10
        .byte "def <sort>(a):",10
        .byte "    lst, key, rev = a",10
        .byte "    items = <detach>(lst)",10
        .byte "    <keysort>(lst, items, [key(x) for x in items], rev)",10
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
        .byte "def <via>(*a, **k):",10
        .byte "    f = <orig>()",10
        .byte "    return f(*[[x for x in v] if <isgen>(v) else v for v in a], **k)",10
        .byte "def <any>(it):",10
        .byte "    for x in it:",10
        .byte "        if x:",10
        .byte "            return True",10
        .byte "    return False",10
        .byte "def <all>(it):",10
        .byte "    for x in it:",10
        .byte "        if not x:",10
        .byte "            return False",10
        .byte "    return True",10
        .byte "def <in>(v, it):",10
        .byte "    for x in it:",10
        .byte "        if x is v or x == v:",10
        .byte "            return True",10
        .byte "    return False",10
        .byte "def <notin>(v, it):",10
        .byte "    for x in it:",10
        .byte "        if x is v or x == v:",10
        .byte "            return False",10
        .byte "    return True",10
        .byte "def <list>(it):",10
        .byte "    return [x for x in it]",10
        .byte "def <unpack>(it, n):",10
        .byte "    out = []",10
        .byte "    for x in it:",10
        .byte "        if len(out) == n:",10
        .byte "            <unpackerr>(n, -1)",10
        .byte "        out.append(x)",10
        .byte "    if len(out) < n:",10
        .byte "        <unpackerr>(n, len(out))",10
        .byte "    return out",10
        .byte "def <enumerate>(it, start=0):",10
        .byte "    for x in it:",10
        .byte "        yield start, x",10
        .byte "        start += 1",10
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
        .byte "def <filter>(a):",10
        .byte "    f, it = a",10
        .byte "    for x in it:",10
        .byte "        if f is None:",10
        .byte "            if x:",10
        .byte "                yield x",10
        .byte "        elif f(x):",10
        .byte "            yield x",10
        .byte "def <callit>(a):",10
        .byte "    f, s = a",10
        .byte "    while True:",10
        .byte "        v = f()",10
        .byte "        if v == s:",10
        .byte "            return",10
        .byte "        yield v",10
        .byte "<prelude>(<sorted>, <sort>, <minmax>, <pythia>, <reserve>, <via>, <any>,",10
        .byte "    <all>, <in>, <notin>, <list>, <unpack>, <enumerate>, <zip>, <map>,",10
        .byte "    <filter>, <callit>)",10
        .byte 0
