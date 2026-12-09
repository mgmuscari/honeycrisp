; =====================================================================
; Generators (T2 unit 5). Calling a generator function (CF_GEN) binds
; its frame as any call does, then gives a generator object instead of
; running it: TY_GEN, laid out as an iterator (kind IT_GEN, so ts_next
; dispatches it), a = the frame (0: finished), b = the next running
; generator, c = its code, d = next()'s default while it is resumed;
; +6 its state (GS_*) and the mode it was resumed in (GM_*, high byte);
; then the exception it handles while suspended (0: none) and, while it
; runs, its resumer's (vm_exc: CPython's exc_info is per generator).
;
; A generator runs in the same dispatch loop: FOR_ITER, next(), send()
; and SEND (yield from) resume it by switching vm_fp to its frame, the
; resumer's frame its FR_PREV for the while. YIELD_VALUE switches back,
; pushing the value where the resumer said (its saved FR_SP) and going
; on where it said (its saved FR_IP); GENRET (a generator's return)
; finishes it and does what the mode says. Never by re-entering the VM.
;
; The running generators are a chain from vm_gens (a root), innermost
; first, so YIELD_VALUE and GENRET find theirs, and vm_discard finishes
; them all (mailbox #7 T2-a): a generator an error went through is done.
; =====================================================================

GN_FRAME   = 8
GN_NEXT    = 12
GN_CODE    = 16
GN_DFLT    = 20
GN_STATE   = 6              ; GS_* | GM_* << 8
GN_OWN     = 24
GN_OUTER   = 28
GN_SIZE    = 32
GS_RUNNING = $01
GS_STARTED = $02
GM_FOR     = 0              ; FOR_ITER: done, the iterator goes and it jumps
GM_NEXT    = 2              ; next(g), g.send(v): done, StopIteration
GM_NEXTD   = 4              ; next(g, default): done, the default
GM_SEND    = 6              ; SEND: done, the value returned, and a jump
GM_CLOSE   = 8              ; close(): done, the value returned; a yield
                            ; is RuntimeError, GeneratorExit out None
GM_THROW   = $80            ; (with one: the resume throws r0, not sends)

; vm_push's end for a generator function: its frame p0 (bound, cells
; made) becomes a new generator's, which is the call's result.
; Entry A16 I16, p0 = the frame, p1 = the code (gc_root), t2 = the
; stack's start in it; exit: to vm_next.
gen_make:
        ldy #FR_PREV            ; detached: no resumer yet
        lda #$0000
        sta [p0],y
        iny
        iny
        sta [p0],y
        ldy #CO_BC              ; it starts at its bytecode's start
        lda [p1],y
        ldy #FR_IP
        sta [p0],y
        lda t2
        ldy #FR_SP
        sta [p0],y
        jsr gc_hold             ; (the frame)
        lda #GN_SIZE
        ldx #TY_GEN
        jsr ts_alloc
        lda #IT_GEN
        ldy #4
        sta [p0],y
        lda #$0000
        ldy #GN_STATE
        sta [p0],y
        ldy #GN_NEXT
@z:     sta [p0],y
        iny
        iny
        cpy #GN_SIZE
        bcc @z
        ldy #GN_CODE
        lda p1
        sta [p0],y
        iny
        iny
        lda p1+2
        sta [p0],y
        lda #0
        jsr hd_t0               ; (iters.s) t0 = the frame
        jsr gc_drop
        ldy #GN_FRAME
        lda t0
        sta [p0],y
        iny
        iny
        lda t0+2
        sta [p0],y
        lda p0
        sta r0
        lda p0+2
        sta r0+2
; The generator r0 is the call's value: a dunder's call (fr_knext, which
; vm_push's @save never reached) hands it to dn_ret with its kind, as a
; return would (#16.1); any other call, as a builtin's value.
gen_made:
        lda f:fr_knext
        bne @kind
        jmp vm_done
@kind:  ldy #FR_KIND            ; (the caller still runs: no frame was
        sta [vm_fp],y           ; switched to)
        lda #$0000
        sta f:fr_knext
        sta f:rs_op
        sta f:bi_kwc
        lda f:bi_base
        sta vm_sp
        lda r0
        sta t0
        lda r0+2
        sta t0+2
        jsl dn_ret_l
        jmp vm_next

; ts_next for a generator: a frame must run (the third outcome).
nx_gen: lda #$0001
        clc
        rts

; FOR_ITER met the generator t0 (on the stack, under nothing): resume
; it; its yield comes back after the FOR_ITER, its end at its target.
; Entry A16 I16, vm_ip at the FOR_ITER; exit: to vm_next.
gen_for:
        lda vm_ip
        clc
        adc #3
        sec
        sbc vm_co
        ldy #FR_IP
        sta [vm_fp],y
        lda vm_sp
        sec
        sbc vm_fp
        ldy #FR_SP
        sta [vm_fp],y
        lda #C_NONE
        sta t1
        stz t1+2
        lda #GM_FOR
        bra gen_resume

; A builtin asked to resume the generator t0 (vm_tail: next(), send()):
; the value comes back in the call's place. r0 = the value sent (None
; for next()), gn_mode how it ends.
; Entry A16 I16, bi_base the callee's slot; exit: to vm_next.
gen_call:
        lda vm_ip               ; (past the call already)
        sec
        sbc vm_co
        ldy #FR_IP
        sta [vm_fp],y
        lda f:bi_base
        sec
        sbc vm_fp
        ldy #FR_SP
        sta [vm_fp],y
        lda r0
        sta t1
        lda r0+2
        sta t1+2
        lda f:gn_mode
; Resume the generator t0 in mode A, sending t1 (None, or send()'s). The
; resumer (vm_fp) has saved where a yield comes back to.
; Entry A16 I16; exit: to vm_next.
gen_resume:
        xba
        sta t3                  ; (the mode, high byte)
        ldy #GN_FRAME+2
        lda [t0],y
        bne @live
        lda t0                  ; finished: done at once, returning None,
        sta p2                  ; in the resumer as it saved itself
        lda t0+2
        sta p2+2
        jsr gen_into
        lda #C_NONE
        sta t0
        stz t0+2
        lda t3
        xba
        jmp gen_end
@live:  ldy #GN_STATE
        lda [t0],y
        bit #GS_RUNNING
        beq @idle
        ldx #ec_genrunning & $FFFF
        jmp ts_raise_fc
@idle:  bit #GS_STARTED
        bne @depth
        lda t1+2                ; just started: only None can be sent
        bne @nonone
        lda t1
        cmp #C_NONE
        beq @depth
@nonone:
        ldx #ec_gensend & $FFFF
        jmp ts_raise_fc
@depth: lda vm_depth
        cmp vm_limit
        bcc @go
        ldx #ec_recursion & $FFFF
        jmp ts_raise_fc
@go:    ldy #GN_STATE
        lda [t0],y
        and #GS_STARTED
        pha                     ; (was it?)
        ora #GS_RUNNING|GS_STARTED
        ora t3
        and #$FFFF-GM_THROW*256
        sta [t0],y
        ldy #GN_NEXT            ; on the chain of running ones
        lda f:vm_gens
        sta [t0],y
        iny
        iny
        lda f:vm_gens+2
        sta [t0],y
        lda t0
        sta f:vm_gens
        lda t0+2
        sta f:vm_gens+2
        ldy #GN_OUTER           ; the resumer's exc_info kept; its own, if
        lda f:vm_exc            ; it handles one, is the VM's
        sta [t0],y
        iny
        iny
        lda f:vm_exc+2
        sta [t0],y
        ldy #GN_OWN+2
        lda [t0],y
        beq @outer
        sta f:vm_exc+2
        dey
        dey
        lda [t0],y
        sta f:vm_exc
@outer: ldy #GN_FRAME           ; p2 = its frame, the resumer its FR_PREV
        lda [t0],y
        sta p2
        iny
        iny
        lda [t0],y
        sta p2+2
        ldy #FR_PREV
        lda vm_fp
        sta [p2],y
        iny
        iny
        lda vm_fp+2
        sta [p2],y
        inc vm_depth
        lda p2
        sta vm_fp
        lda p2+2
        sta vm_fp+2
        jsr gen_into
        pla
        beq @first
        bit t3                  ; (throw(), close(): raised where it is:
        bmi @thr                ; exc.s gen_throw_in)
        .assert GM_THROW = $80, "gen_resume's bmi"
        lda t1                  ; the yield's value: what was sent
        sta r0
        lda t1+2
        sta r0+2
        jsr vm_push_r0
@first: jmp vm_next
@thr:   jml gen_throw_in
; gen_resume for exc.s ($FC): DBR = $FE. Never returns.
gen_resume_l:
        phk
        plb
        jmp gen_resume

; Run the frame vm_fp from where it saved itself (FR_IP, FR_SP).
; Entry A16 I16; exit A16 I16. A, Y clobbered.
gen_into:
        ldy #FR_CODE
        lda [vm_fp],y
        sta vm_co
        iny
        iny
        lda [vm_fp],y
        sta vm_co+2
        jsr vm_regs
        ldy #FR_IP
        lda [vm_fp],y
        clc
        adc vm_co
        sta vm_ip
        lda vm_co+2
        sta vm_ip+2
        ldy #FR_SP
        lda [vm_fp],y
        clc
        adc vm_fp
        sta vm_sp
        lda vm_fp+2
        sta vm_sp+2
        rts

; Leave the running generator (vm_gens, its frame vm_fp) for its
; resumer: off the chain, not running; vm_fp = the resumer, run from
; where it saved itself. A = 0: finished (its frame dropped), else
; suspended. Returns p2 = the generator.
; Entry A16 I16; exit A16 I16. A, Y clobbered.
gen_leave:
        pha
        lda f:vm_gens
        sta p2
        lda f:vm_gens+2
        sta p2+2
        ldy #GN_NEXT
        lda [p2],y
        sta f:vm_gens
        lda #$0000
        sta [p2],y
        iny
        iny
        lda [p2],y
        sta f:vm_gens+2
        lda #$0000
        sta [p2],y
        ldy #GN_STATE
        lda [p2],y
        and #$FFFF-GS_RUNNING
        sta [p2],y
        ldy #GN_OUTER           ; exc_info: the resumer's again; the one
        lda [p2],y              ; it handles is its own (none if that's
        tax                     ; the resumer's)
        cmp f:vm_exc
        bne @own
        ldy #GN_OUTER+2
        lda [p2],y
        cmp f:vm_exc+2
        bne @own
        lda #$0000
        ldy #GN_OWN
        sta [p2],y
        iny
        iny
        sta [p2],y
        bra @exc
@own:   ldy #GN_OWN
        lda f:vm_exc
        sta [p2],y
        iny
        iny
        lda f:vm_exc+2
        sta [p2],y
@exc:   txa
        sta f:vm_exc
        ldy #GN_OUTER+2
        lda [p2],y
        sta f:vm_exc+2
        lda #$0000
        sta [p2],y
        dey
        dey
        sta [p2],y
        pla
        bne @susp
        ldy #GN_OWN             ; finished: nothing of its own
        sta [p2],y
        iny
        iny
        sta [p2],y
        ldy #GN_FRAME           ; finished
        sta [p2],y
        iny
        iny
        sta [p2],y
@susp:  dec vm_depth
        ldy #FR_PREV            ; the resumer
        lda [vm_fp],y
        tax
        iny
        iny
        lda [vm_fp],y
        pha
        lda #$0000              ; (detached again)
        sta [vm_fp],y
        dey
        dey
        sta [vm_fp],y
        pla
        sta vm_fp+2
        stx vm_fp
        jmp gen_into

; [v] -> the generator stops here; v goes to its resumer.
op_yield_value:
        jsr vm_pop_t0
        lda vm_ip
        inc a
        sec
        sbc vm_co
        ldy #FR_IP
        sta [vm_fp],y
        lda vm_sp
        sec
        sbc vm_fp
        ldy #FR_SP
        sta [vm_fp],y
        lda #1
        jsr gen_leave
        ldy #GN_STATE           ; close()'s: it ignored GeneratorExit
        lda [p2],y
        and #$FF00
        cmp #GM_CLOSE*256
        beq @ign
        lda t0
        sta r0
        lda t0+2
        sta r0+2
        jsr vm_push_r0
        jmp vm_next
@ign:   ldx #ec_genignored & $FFFF
        jmp ts_raise_fc

; [v] -> the generator has returned v: it is finished.
op_genret:
        jsr vm_pop_t0
        lda #0
        jsr gen_leave
        ldy #GN_STATE
        lda [p2],y
        xba
; The generator p2 ended, returning t0, in the resumer (as it saved
; itself): what mode A (GM_*, low byte) says.
; Entry A16 I16; exit: to vm_next.
gen_end:
        and #$00FF
        tax
        jmp (@how,x)
@how:   .word @for & $FFFF, @next & $FFFF, @dflt & $FFFF, @send & $FFFF
        .word @close & $FFFF
@close: lda t0                  ; close(): what it returned
        sta r0
        lda t0+2
        sta r0+2
        jsr vm_push_r0
        jmp vm_next
@for:   lda vm_ip               ; FOR_ITER's end: the iterator goes, and
        sec                     ; to its target
        sbc #3
        sta vm_ip
        jsr vm_drop
        jmp op_jump
@send:  lda vm_ip               ; SEND's end: the value in the delegate's
        sec                     ; place, and to its target
        sbc #3
        sta vm_ip
        jsr vm_drop
        lda t0
        sta r0
        lda t0+2
        sta r0+2
        jsr vm_push_r0
        jmp op_jump
@dflt:  ldy #GN_DFLT            ; next(g, default)
        lda [p2],y
        sta r0
        lda #$0000
        sta [p2],y
        iny
        iny
        lda [p2],y
        sta r0+2
        lda #$0000
        sta [p2],y
        jsr vm_push_r0
        jmp vm_next
@next:  lda t0+2                ; StopIteration, with the value when it
        bne @val                ; isn't None
        lda t0
        cmp #C_NONE
        bne @val
        ldx #ec_stop & $FFFF
        jmp ts_raise_fc
@val:   lda t0                  ; (as tx_call's: printed piece by piece;
        sta err_b               ; the value is the exception's args[0])
        sta f:ex_arg
        lda t0+2
        sta err_b+2
        sta f:ex_arg+2
        jsr ts_err_begin
        ldx #s_stopval & $FFFF
        jsr ts_puts
        lda err_b
        sta t0
        lda err_b+2
        sta t0+2
        jsr ts_print_whole
        jmp ts_err_end
s_stopval: .byte "StopIteration: ",0

; [it v] -> [it r] when it yields r (on to the YIELD_VALUE after), or
; [the value it returned] and a jump (u16) when it is done: yield from's
; step. A native iterator steps natively (v must be None: there is no
; send() for one before T4).
op_send:
        jsr vm_pop_t0
        lda t0
        sta t1
        lda t0+2
        sta t1+2
        jsr vm_peek_t0
        jsr ts_type
        cmp #TY_GEN
        beq @gen
        jsr ts_next             ; (no generator inside: it steps natively)
        bcc @done
        jmp vm_push_r0_3
@done:  beq @end                ; (an instance iterator: its __next__, U10)
        lda #FRK_SENDN
        jsl dn_fornext_l
        jmp vm_push
@end:   lda #C_NONE
        sta r0
        stz r0+2
        jsr vm_drop
        jsr vm_push_r0
        jmp op_jump
@gen:   lda vm_ip
        clc
        adc #3
        sec
        sbc vm_co
        ldy #FR_IP
        sta [vm_fp],y
        lda vm_sp
        sec
        sbc vm_fp
        ldy #FR_SP
        sta [vm_fp],y
        lda #GM_SEND
        jmp gen_resume

; The program's frames are going (vm_discard): every running generator
; is finished, so resuming it again is StopIteration.
; Entry A16 I16; exit A16 I16. A, Y, p2 clobbered.
gen_discard:
@l:     lda f:vm_gens+2
        beq @x
        sta p2+2
        lda f:vm_gens
        sta p2
        ldy #GN_NEXT
        lda [p2],y
        sta f:vm_gens
        iny
        iny
        lda [p2],y
        sta f:vm_gens+2
        lda #$0000
        ldy #GN_STATE
        sta [p2],y
        ldy #GN_FRAME
@z:     sta [p2],y
        iny
        iny
        cpy #GN_CODE
        bcc @z
        ldy #GN_OWN             ; (and its exc_info's)
@z2:    sta [p2],y
        iny
        iny
        cpy #GN_SIZE
        bcc @z2
        bra @l
@x:     lda #$0000
        sta f:vm_gens
        rts

; Print the generator p2: <generator object QUALNAME> (no address).
; Entry A16 I16; exit A16 I16. A, X, Y, p2 clobbered (p1 kept).
gen_print:
        ldx #s_genobj & $FFFF
        jsr ts_puts
        lda p1+2
        pha
        lda p1
        pha
        ldy #GN_CODE
        lda [p2],y
        sta p1
        iny
        iny
        lda [p2],y
        sta p1+2
        jsr fn_qual
        pla
        sta p1
        pla
        sta p1+2
        lda #'>'
        jmp ts_putc
s_genobj: .byte "<generator object ",0

; ---- methods ---------------------------------------------------------------

; generator.send(v): resume it with v as the yield's value.
gm_send:
        jsr mt_one
        lda #1
        jsr mt_arg
        lda t0
        sta r0
        lda t0+2
        sta r0+2
        lda #GM_NEXT
gm_go:  sta f:gn_mode
        lda #0
        jsr mt_arg
        lda t0                  ; (vm_done: vm_tail resumes it)
        sta f:tc_fn
        lda t0+2
        sta f:tc_fn+2
        rts


; ---- generators met by native consumers (mailbox #7 T2-b, #30, #71 C) -------
;
; A native routine can't run a generator's frame, so a consumer that is
; given one hands the whole operation to a prelude.s function, which
; iterates with FOR_ITER: a builtin or method call goes there with its
; arguments as they are (gen_redirect: <via> drains the generators to
; lists and calls the original, which CPython's draining consumers come
; to; any, all, zip and enumerate have lazy ones); an opcode calls one
; in its place on its operands (gen_opcall: `in`, unpacking, *x, +=).
; Each decides before it does anything else (classify-at-entry), so
; nothing is taken from an iterator before.

PL_VIA     = 5              ; prelude.s's functions for them (pl_tab)
PL_ANY     = 6
PL_ALL     = 7
PL_IN      = 8
PL_NOTIN   = 9
PL_LIST    = 10
PL_UNPACK  = 11
PL_ENUM    = 12
PL_ZIP     = 13
PL_MAP     = 14             ; (map, filter, iter(f, sentinel): gens.s's tail
PL_FILTER  = 15             ; calls, with their arguments as one tuple)
PL_CALLIT  = 16
PL_MRO     = 17             ; (classes.s: C.mro(), T4 U4)
PL_GETATTR3 = 18            ; (classes.s: getattr(o, n, default), U4b)
PL_HASATTR = 19             ; (hasattr(o, n))
PL_CALLP   = 20             ; (setattr/delattr through a property, U6)
PL_STRC    = 21             ; (U9, dunders.s dn_redirect: str()/repr() of a
PL_PRINT   = 22             ; container holding an instance, print, the
PL_ECHO    = 23             ; REPL's echo)
PL_OBJNE   = 24             ; (U9, #40.2: object.__ne__)
PL_NEXT2   = 25             ; (U10: next(it, default) of an instance)
PL_SEQIT   = 26             ; (U11: the old protocol's iterator; bool(x))
PL_BOOL    = 27
PL_REV     = 28             ; (#45.2: reversed() of __len__ + __getitem__)
PL_BINOP   = 29             ; (U12: ==, != and ordering of containers that
PL_LINDEX  = 30             ; hold instances; list/tuple .index, .count,
PL_LCOUNT  = 31             ; list.remove over them)
PL_LREMOVE = 32
PL_KSORT   = 33             ; (U13: <keysort> in bytecode; sorted(),
PL_SORTEDN = 34             ; list.sort() without key=, min(), max() and
PL_LSORT   = 35             ; sum() over instances)
PL_MIN     = 36
PL_MAX     = 37
PL_SUM     = 38
PL_HASH    = 39             ; (U14: hash() of an instance with __hash__,
PL_HFIND   = 40             ; or a tuple holding one; a key's entry; the
PL_HOP     = 41             ; dict and set operations, by dn_hop)
PL_HMAP    = 42             ; (U14b: a dict's many-key operations, and
PL_HSET    = 43             ; a set's, by dn_hop)
PL_RAISE   = 44             ; (U15b: raise C when C's __init__ is its own)
PL_PMOD    = 45             ; (T5 U5: str % args, str.format, ascii() of
PL_PFORMAT = 46             ; a container, when an instance's code must
PL_ASCII   = 47             ; run: in bytecode)
PL_OPEN    = 48             ; (T6a U5: open()'s)
PL_IMPORT  = 49             ; (T6a U6: import's; its source in $FF)
PL_FF0     = PL_IMPORT      ; (the helpers from here on: their sources in
                            ; $FF, prodos.s gl_srcff)
PL_SAVE    = 50             ; (T7b U9: save()'s; its source in $FF)
PL_INTRO   = 51             ; (dir(), help(), locals(): pause.s; in $FF)
PL_INPUT   = 52             ; (input(prompt): its source in $FF)
PL_LAST    = PL_INPUT       ; the last helper compiled on first use
GP_ONE     = $80            ; bi_genpl: only when given one positional argument

; Per builtin: where a call with a generator among its positional
; arguments goes instead (PL_*; 0: nowhere), | GP_ONE (min(g1, g2)
; compares the generators themselves).
bi_genpl:
        .byte 0, 0, 0, 0, 0, 0, 0, 0, PL_VIA, PL_VIA, 0, PL_VIA     ; .. dict
        .byte PL_VIA, PL_VIA, 0, PL_VIA, 0, PL_ENUM, PL_ZIP         ; .. zip
        .byte PL_VIA|GP_ONE, PL_VIA|GP_ONE, PL_VIA, PL_ANY, PL_ALL  ; .. all
        .byte 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0           ; .. type
        .byte PL_VIA                                                ; <fromkeys>
        .byte 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0                      ; .. filter
        .byte 0                                                     ; breakpoint
        .byte 0, 0, 0                                               ; object, <mkclass>, issubclass
        .byte 0, 0, 0, 0                                            ; getattr .. delattr
        .byte 0, 0                                                  ; super, <objinit>
        .byte 0, 0, 0, 0, 0, 0                                      ; staticmethod .. <pdeleter>
        .byte 0                                                     ; vars
        .byte 0, 0, 0, 0                                            ; <objeq> .. <objstr>
        .byte 0, 0                                                  ; <rset>, callable
        .byte 0, 0                                                  ; <ht>, <objhash>
        .byte 0, 0                                                  ; <excinit>, <excstr>
        .byte 0, 0, 0                                               ; <keystr>, format, ascii
        .byte 0, 0, 0, 0                                            ; <objfmt>, <asc>, <pmm>, <fsplit>
        .byte 0                                                     ; globals
        .byte 0, 0, 0                                               ; open, <fread>, <filecode>
        .byte 0, 0, 0, 0, 0, 0, 0, 0, 0                             ; <imp> .. <initing>
        .byte 0, 0                                                  ; <bisrc>, <findsrc>
        .byte 0                                                     ; <fw>
        .byte 0                                                     ; save
        .byte 0, 0, 0, 0                                            ; dir, help, locals, <sig>
        .byte 0, 0, 0                                               ; hex, bin, oct
        .byte PL_VIA                                                ; bytearray
        .byte 0, 0                                                  ; input, <getline>
        .byte 0, 0, 0, 0, 0                                         ; <text> .. <clear>
        .byte 0, 0, 0, 0, 0                                         ; <plot> .. <fill>
        .byte 0, 0, 0, 0, 0                                         ; <hgr> .. <tone>
        .byte 0, 0, 0, 0                                            ; <note> .. <stop>
        .byte 0, 0                                                  ; <play>, <playing>
        .byte 0, 0                                                  ; <vbl>, <ticks>
        .byte 0, 0                                                  ; <blit>, <copy>
        .byte 0, 0                                                  ; <sprite>, <draw>
        .byte 0                                                     ; <show3200>
        .byte 0                                                     ; <listdir>
        .byte 0, 0, 0                                               ; <text_at>, <font>, <grab>
        .byte 0, 0                                                  ; <events>, <wait>
        .byte 0                                                     ; <clip>
        .byte 0                                                     ; <serial>
        .byte 0                                                     ; <key>
        .assert * - bi_genpl = BI_END, "a builtin without its generator entry"
        .assert BI_ZIP = 18 && BI_FROMKEYS = 39, "bi_genpl's order"

; Carry set when the builtin's positional arguments hold a generator,
; and A = bi_genpl's entry A says where it goes (PL_*).
; Entry A16 I16; exit A16 I16. A, Y, t3 clobbered; X kept.
gen_bicheck:
        bit #GP_ONE
        beq @any
        ldy bi_argc
        cpy #1
        bne gs_no
@any:   and #$001F
        pha
        ldy #0                  ; (from the first)
        bra gs_scan
; ...or the method's, after self (A = PL_VIA).
gen_mtcheck:
        lda #PL_VIA
        pha
        ldy #4
; Is one of the positional arguments from Y (bytes) on a generator?
; The PL_* on the stack comes back in A.
gs_scan:
        tya
        lsr a
        lsr a
        cmp bi_argc
        bcs @none
        lda [bi_args],y
        bit #$0003              ; (an int, or another immediate)
        bne @next
        sta t3
        iny
        iny
        lda [bi_args],y
        dey
        dey
        cmp #$0000
        beq @next
        sta t3+2
        lda [t3]
        and #$00FF
        cmp #TY_GEN
        beq @yes
        cmp #TY_INST            ; (an instance with __iter__ too, U10;
        beq @inst               ; an exception: dn_isiter asks its class)
        cmp #TY_EXC
        bne @next
@inst:
        phx
        phy
        lda t0+2
        pha
        lda t0
        pha
        lda t3
        sta t0
        lda t3+2
        sta t0+2
        jsl dn_isiter_l
        pla
        sta t0
        pla
        sta t0+2
        ply
        plx
        bcs @yes
@next:  iny
        iny
        iny
        iny
        bra gs_scan
@yes:   pla
        sec
        rts
@none:  pla
gs_no:  clc
        rts

; Send the call (callee t0, the arguments as they are) to prelude
; function A instead; <orig>() gives it the callee (gn_orig: a builtin
; or method cell, never a heap object, so not a root). vm_ip is past the
; call, so the function's result is the call's.
; Entry A16 I16; exit: to the function's frame.
gen_redirect:
        jsr gn_load             ; (compiled the first time: mailbox #78)
        asl a
        asl a
        tax
        lda t0
        sta f:gn_orig
        lda t0+2
        sta f:gn_orig+2
        lda f:pl_tab,x
        sta t0
        lda f:pl_tab+2,x
        sta t0+2
        lda f:bi_base
        sta p2
        lda f:bi_base+2
        sta p2+2
        lda t0
        sta [p2]
        ldy #2
        lda t0+2
        sta [p2],y
        jmp vm_call_obj

; Run prelude function A on the top X cells of the stack in an op's
; place: they move up a cell (one of CO_SPARE) for it to go under
; them, and what it returns takes their place. vm_ip says what follows:
; past it, it is done (fr_knext FRK_POP: what came back is dropped,
; U14); at the op with fr_knext a FRK_REDO* (the op's
; length), the caller's FR_IP goes past it all the same, and dn_ret
; brings vm_ip back so the op runs again on what came back (#9, #42). The
; native stack is the dispatcher's again (#30: nothing below it is
; resumed), and the native state an op can have set is cleared.
; Entry A16 I16; exit: to the function's frame.
        .assert CO_SPARE >= 2, "UNPACK_SEQUENCE's gen_opcall needs two spare cells"
gen_opcall:
        tay
        lda f:fr_knext          ; (a re-run, FRK_REDO*: the caller's FR_IP
        sta m1                  ; goes past the op, as every caller's, #42)
        lda vm_s0
        tcs
        jsr ts_clear_native     ; (repl.s: the one list of native state)
        lda m1
        beq @nk
        sta f:fr_knext
        cmp #FRK_REDO3+1        ; (another kind, FRK_POP: vm_ip is past
        bcs @nk                 ; the op already, U14)
        sec
        sbc #FRK_REDO1-1
        clc
        adc vm_ip
        sta vm_ip
@nk:    tya
        phx
        jsr gn_load             ; (compiled the first time: mailbox #78)
        plx
        asl a
        asl a
        phx
        tax
        lda f:pl_tab,x
        sta t0
        lda f:pl_tab+2,x
        sta t0+2
        plx
        stx bi_argc
        txa
        asl a
        asl a
        sta t3
        lda vm_sp               ; p2 = the first of them
        sec
        sbc t3
        sta p2
        lda vm_sp+2
        sta p2+2
        ldy t3
@up:    tya
        beq @in
        dey
        dey
        lda [p2],y
        iny
        iny
        iny
        iny
        sta [p2],y
        dey
        dey
        dey
        dey
        bra @up
@in:    lda t0
        sta [p2]
        ldy #2
        lda t0+2
        sta [p2],y
        lda p2
        sta f:bi_base
        clc
        adc #4
        sta bi_args
        lda p2+2
        sta f:bi_base+2
        sta bi_args+2
        lda vm_sp
        clc
        adc #4
        sta vm_sp
        jmp vm_call_obj

; pl_tab's entry A (a generator helper, PL_VIA on): compiled from its
; source (prelude.s gl_src) the first time it is needed, not at boot
; (mailbox #78). Called at the decision point, before anything is held
; (#81): the def's code object is the compiled module's constant, and
; its function is made here (its defaults from gl_dflt), never by
; running bytecode, so no VM re-entry, from a program or an exec().
; GC invariant: what it keeps on the native stack across the compile
; (which collects) is no root of its own and needs none. bi_args and
; bi_base point into the VM stack, whose cells (the arguments, the
; callee's slot) are marked with the frame; t0 is the callee, a builtin
; or method cell (no heap object), or for gen_opcall a prelude function
; in pl_tab (a root). Its own objects (the module's code, the function)
; it holds (gc_hold) until pl_tab has the function.
; Entry A16 I16; exit A16 I16, A kept; t0, the call's bi_* kept. X, Y,
; p0-p2, t1-t3 clobbered.
gn_load:
        pha
        asl a
        asl a
        tax
        lda f:pl_tab+2,x
        beq @load
        pla
        rts
@load:  lda t0+2                ; what the call needs, kept
        pha
        lda t0
        pha
        lda bi_argc
        pha
        lda bi_args+2
        pha
        lda bi_args
        pha
        lda f:bi_kwc
        pha
        lda f:bi_kwt+2
        pha
        lda f:bi_kwt
        pha
        lda f:bi_base+2
        pha
        lda f:bi_base
        pha                     ; 21,s: A
        lda 21,s
        cmp #PL_FF0             ; (a source in $FF: T6a)
        bcs @ff
        sec
        sbc #PL_VIA
        asl a
        tax
        lda f:gl_src,x
        sta p1
        lda #^gl_src
        sta p1+2
        bra @src
@ff:    sbc #PL_FF0             ; (carry set)
        asl a
        tax
        lda f:gl_srcff,x
        sta p1
        lda #^gl_srcff
        sta p1+2
@src:
        lda ts_flags
        ora #TSF_PRELUDE
        sta ts_flags
        jsr md_use_pre          ; (the prelude's module, whoever needs it
        lda #CU_MODULE          ; first: #2.2)
        jsl cp_compile_l        ; p0 = the module's code
        lda ts_flags
        and #$FFFF-TSF_PRELUDE
        sta ts_flags
        jsr gc_hold
        ldy #CO_NCONSTS         ; t1 = its code object (the def's)
        lda [p0],y
        tax
        ldy #CO_CONSTS
@k:     lda [p0],y
        sta p2
        iny
        iny
        lda [p0],y
        iny
        iny
        sta p2+2
        lda p2+2                ; (a heap object: not in bank 0)
        beq @nk
        lda p2
        bit #$0003
        bne @nk
        lda [p2]
        and #$00FF
        cmp #TY_CODE
        beq @code
@nk:    dex
        bne @k
@code:  lda p2
        sta t1
        lda p2+2
        sta t1+2
        lda #FN_SIZE            ; its function
        ldx #TY_FUNC
        jsr ts_alloc
        lda #$0000
        ldy #FN_ATTRS
@z:     sta [p0],y
        iny
        iny
        cpy #FN_SIZE
        bcc @z
        ldy #FN_CODE
        lda t1
        sta [p0],y
        iny
        iny
        lda t1+2
        sta [p0],y
        jsr gc_hold
        lda 21,s                ; its defaults, if any: one, (0,) or a
        sec                     ; keyword-only (False,)
        sbc #PL_VIA
        tax
        lda f:gl_dflt,x
        and #$00FF
        beq @put
        pha
        lda #1
        jsr tp_new
        pla
        ldy #FN_DEFAULTS
        ldx #$0001              ; (the int 0)
        cmp #GD_KW
        bne @d
        ldy #FN_KWDEFAULTS
        ldx #C_FALSE
@d:     phy
        txa
        ldy #8
        sta [p0],y
        lda #$0000
        ldy #10
        sta [p0],y
        lda p0
        sta t1
        lda p0+2
        sta t1+2
        lda #0
        jsr hd_t0               ; t0 = the function
        ply
        lda t1
        sta [t0],y
        iny
        iny
        lda t1+2
        sta [t0],y
@put:   lda #0
        jsr hd_t0               ; pl_tab's entry: a root from now
        lda 21,s
        asl a
        asl a
        tax
        lda t0
        sta f:pl_tab,x
        lda t0+2
        sta f:pl_tab+2,x
        jsr gc_drop
        jsr gc_drop
        pla
        sta f:bi_base
        pla
        sta f:bi_base+2
        pla
        sta f:bi_kwt
        pla
        sta f:bi_kwt+2
        pla
        sta f:bi_kwc
        pla
        sta bi_args
        pla
        sta bi_args+2
        pla
        sta bi_argc
        pla
        sta t0
        pla
        sta t0+2
        pla
        rts
GD_POS     = 1              ; gl_dflt: a positional default (0,)
GD_KW      = 2              ; a keyword-only one (False,)
; Per helper (PL_VIA on): its defaults (<enumerate>'s start=0, <zip>'s
; strict=False).
gl_dflt:
        .byte 0, 0, 0, 0, 0, 0, 0, GD_POS, GD_KW, 0, 0, 0
        .byte 0, 0, 0, 0        ; <mro>, <getattr3>, <hasattr>, <callp>
        .byte 0, 0, 0           ; <strc>, <print>, <echo>
        .byte 0                 ; <objne>
        .byte 0                 ; <next2>
        .byte 0, 0              ; <seqiter>, <bool>
        .byte 0                 ; <rev>
        .byte 0, 0, 0, 0        ; <binop>, <lindex>, <lcount>, <lremove>
        .byte 0, 0, 0, 0, 0, 0  ; <ksort>, <sortedn>, <lsort>, <min>, <max>, <sum>
        .byte 0, 0, 0           ; <hash>, <hfind>, <hop>
        .byte 0, 0              ; <hmap>, <hset>
        .byte 0                 ; <raise>
        .byte 0, 0, 0           ; <pmod>, <pformat>, <ascii>
        .byte 0                 ; <open>
        .byte 0                 ; <import>
        .byte 0                 ; <save>
        .byte 0                 ; <intro>
        .byte 0                 ; <input>
        .assert * - gl_dflt = PL_LAST + 1 - PL_VIA, "a generator helper without its defaults"
        .assert PL_ENUM - PL_VIA = 7 && PL_ZIP - PL_VIA = 8, "gl_dflt's order"

; Carry set when t0 is a generator.
; Entry A16 I16; exit A16 I16. A, X, Y, p2 clobbered.
gen_t0: jsr ts_type
        cmp #TY_GEN
        beq @y
        jsr ty_inst             ; (an instance with __iter__: the same way,
        bne @n                  ; U10)
        jsl dn_isiter_l
        rts
@n:     clc
        rts
@y:     sec
        rts

; `v in g` / `v not in g` (BINARY, t1 = g): prelude function A (PL_IN,
; PL_NOTIN) on the two, the BINARY done. Returns when t1 is no generator.
; Entry A16 I16; exit A16 I16. A, Y, t3 clobbered.
gen_in: tay
        lda t1+2
        beq @x
        lda t1
        bit #$0003
        bne @x
        sta t3
        lda t1+2
        sta t3+2
        jsr gen_t3
        bcc @x
        lda vm_ip
        clc
        adc #2
        sta vm_ip
        tya
        ldx #2
        jmp gen_opcall          ; (1 spare cell: the function)
@x:     rts

; list += g (BINARY, t1 = g): <list>(g) in its place, and the += again.
; Returns when t1 is no generator.
; Entry A16 I16; exit A16 I16. A, X, Y, t3 clobbered.
gen_iadd:
        lda #PL_LIST
        tay
        lda t1+2
        beq @x
        lda t1
        bit #$0003
        bne @x
        sta t3
        lda t1+2
        sta t3+2
        jsr gen_t3
        bcc @x
        lda #FRK_REDO2          ; (BINARY: 2, #42)
        sta f:fr_knext
        tya
        ldx #1
        jmp gen_opcall          ; (1 spare cell: the function)
@x:     rts

; Carry set when the object t3 is a generator, or an instance with
; __iter__ (U10: the generators' way). t0, Y kept.
; Entry A16 I16; exit A16 I16. A, X, p2 clobbered.
gen_t3: lda [t3]
        and #$00FF
        cmp #TY_GEN
        beq @y
        cmp #TY_INST
        beq @inst
        cmp #TY_EXC             ; (dn_isiter asks its class)
        bne @n
@inst:
        phy
        lda t0+2
        pha
        lda t0
        pha
        lda t3
        sta t0
        lda t3+2
        sta t0+2
        jsl dn_isiter_l
        pla
        sta t0
        pla
        sta t0+2
        ply
        rts
@n:     clc
        rts
@y:     sec
        rts

; <orig>(): the callee gen_redirect sent to <via>.
bi_orig:
        lda f:gn_orig
        sta r0
        lda f:gn_orig+2
        sta r0+2
        rts

; <isgen>(v): is it a generator?
bi_isgen:
        jsr bi_arg0
        jsr gen_t0
        lda #C_FALSE
        bcc @r
        lda #C_TRUE
@r:     sta r0
        stz r0+2
        rts

; <unpackerr>(n, got): <unpack> found too many items (got -1) or too few.
bi_unpackerr:
        lda #0
        jsr mt_arg
        lda t0
        lsr a
        sta err_n
        lda #1
        jsr mt_arg
        ldx #e_unpackmany & $FFFF
        lda t0+2
        bmi @raise
        lda t0
        lsr a
        sta err_b
        stz err_b+2
        ldx #e_unpackfew & $FFFF
@raise: jmp ts_raise

; <ziperr>(i, longer): zip(..., strict=True) over generators (<zip>):
; argument i+1 is shorter (longer: 0) or longer than the ones before.
bi_ziperr:
        lda #0
        jsr mt_arg
        lda t0
        lsr a
        sta err_b
        stz err_b+2
        inc a
        sta err_n
        lda #1
        jsr mt_arg
        lda t0
        lsr a
        bne @long
        ldx #e_zshort & $FFFF
        lda err_b
        cmp #1
        beq @raise
        ldx #e_zshorts & $FFFF
        bra @raise
@long:  ldx #e_zlong & $FFFF
        lda err_b
        cmp #1
        beq @raise
        ldx #e_zlongs & $FFFF
@raise: jmp ts_raise

; ---- map, filter, iter(f, sentinel) (T2 unit 6) ------------------------------
;
; Lazy, as CPython's: generators of prelude.s's (<map>, <filter>,
; <callit>), which the builtin tail-calls with its arguments as one
; tuple, once it has checked them as CPython does when it makes its
; object (an iterable that isn't is TypeError at once).

; map(f, *iterables)
bi_map:
        lda bi_argc
        cmp #2
        bcs @ok
        ldx #ec_mapargs & $FFFF
        jmp ts_raise_fc
@ok:    lda #1
        jsr gn_iterables
        lda #PL_MAP
        jmp gn_tailargs

; filter(f, iterable)
bi_filter:
        lda bi_argc
        cmp #2
        beq @ok
        sta err_n
        ldx #ec_filterargs & $FFFF
        jmp ts_raise_fc
@ok:    lda #1
        jsr gn_iterables
        lda #PL_FILTER
        jmp gn_tailargs

; iter(f, sentinel) (bi_iter: two arguments)
bi_callit:
        jsr bi_arg0
        lda t0+2                ; callable: a builtin, method or type cell,
        bne @heap               ; a function, a bound method
        lda t0
        lsr a
        bcs @no                 ; (an int)
        lda t0
        cmp #C_BUILTIN
        bcs @ok
@no:    ldx #ec_callit & $FFFF
        jmp ts_raise_fc
@heap:  jsr ts_type
        cmp #TY_FUNC
        beq @ok
        cmp #TY_BOUND
        bne @no
@ok:    lda #PL_CALLIT
        jmp gn_tailargs

; TypeError unless each positional argument from A on is iterable.
; Entry A16 I16; exit A16 I16. A, X, Y, p2 clobbered.
gn_iterables:
@l:     cmp bi_argc
        bcs @x
        pha
        jsr mt_arg
        jsr ts_iterable
        bcc @not
        pla
        inc a
        bra @l
@not:   lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        ldx #e_notiter & $FFFF
        jmp ts_raise
@x:     rts

; input(prompt=None): with a prompt, prelude's <input> writes it (print,
; so an instance's __str__ runs) and reads the line; without, just that.
; Entry A16 I16; exit A16 I16, r0 the line, or tail-calling <input>.
bi_input:
        ldx #0
        ldy #1
        jsl bi_nargs_l
        lda bi_argc
        bne @p
        jsl il_getline_l
        rts
@p:     lda #PL_INPUT
        jmp gn_tailargs

; Tail-call prelude function A with the positional arguments as a tuple
; (r0), as the builtin's result (vm_done makes the call).
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
gn_tailargs:
        jsr gn_load             ; (compiled the first time: mailbox #78)
        pha
        lda bi_argc
        jsr tp_new              ; (the arguments are on the stack: roots)
        lda p0                  ; p2 = its cells
        clc
        adc #8
        sta p2
        lda p0+2
        sta p2+2
        lda bi_argc
        asl a
        asl a
        tay
@c:     tya
        beq @done
        dey
        dey
        lda [bi_args],y
        sta [p2],y
        bra @c
@done:  lda p0
        sta r0
        lda p0+2
        sta r0+2
        pla
        jmp bi_tail

