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
; <sort> keys a snapshot (<snapshot>: a tuple of the list), so a key that
; changes the list ends in "list modified during sort", as CPython's. The
; list still shows its items during the key calls (CPython empties it):
; a pinned deviation until T3's try/finally lets <sort> detach them.
; <minmax>: (iterable, key, max?, default as (d,) or ()), as CPython's
; min_max: the first best item by key, val < best (max: >).
; =====================================================================

ts_prelude:
        .byte "def <sorted>(a):",10
        .byte "    lst, key, rev = a",10
        .byte "    <keysort>(lst, lst, [key(x) for x in lst], rev)",10
        .byte "    return lst",10
        .byte "def <sort>(a):",10
        .byte "    lst, key, rev = a",10
        .byte "    items = <snapshot>(lst)",10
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
        .byte "<prelude>(<sorted>, <sort>, <minmax>)",10
        .byte 0
