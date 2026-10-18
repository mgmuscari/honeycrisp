; =====================================================================
; try/except/else/finally, raise and assert (T3 U2), and the blocks a
; return, break or continue leaves on its way out.
;
; No runtime block stack: each code object has an exception table
; (CO_EXTAB, CPython 3.11's): entries (start, end, handler, depth, kind,
; parent), and a raise unwinds to the first entry around the instruction
; in progress (unwind.s). Kinds: EXK_EXCEPT (a try's body: its except
; clauses), EXK_FINALLY (a try's body, handlers and else: its finally)
; and EXK_CLEANUP (what the compiler adds: the handlers' and a finally's
; own regions, which give the exception state back, and an `as` name's
; delete). parent is the entry around it (cp_finish).
;
;   try: B except E as n: H1 except: H2 else: L finally: F
;
;       B                       [EXCEPT -> X, depth d]  [FINALLY -> FX]
;       JUMP else
;   X:  PUSH_EXC                [prev e]                [CLEANUP -> C]
;       DUP_TOP <E> EXC_MATCH POP_JUMP_IF_FALSE n1
;       STORE n  H1             [CLEANUP -> CN, depth d+1]
;       n = None; del n  POP_EXCEPT 0  JUMP end   (U10a-0: the clear first)
;   CN: n = None; del n  JUMP C
;   n1: POP_TOP  H2  POP_EXCEPT 0  JUMP end
;       (no bare except: RERAISE)
;   C:  POP_EXCEPT 1  RERAISE
;   else: L
;   end: FINALLY normal         [prev None False]
;   FF: F                       [CLEANUP -> CF, depth d+1]
;       END_FINALLY  JUMP out
;   CF: POP_EXCEPT 1  RERAISE
;   FX: FINALLY exc  JUMP FF    [prev e True]
;       (stubs) out:
;
; A return, break or continue inside goes to the finally the same way:
; FINALLY return/jump with a stub, JUMP FF; END_FINALLY then jumps to
; the stub, which goes on from the try's place (cp_exit again: the next
; finally out, the loop, the function's RETURN). A try with no finally
; that a return, break or continue left gets a bare END_FINALLY and its
; stubs, so they all leave the same way. On their way out they give
; back the exception state of the handlers and finallys they leave
; (POP_EXCEPT, POP_FINALLY) and drop a for loop's iterator.
;
; The blocks between here and the function's start are fb_stk's records,
; FB_SIZE bytes each: the unit's own, from 0 (an enclosing unit's wait on
; the line marks' stack while a nested one compiles: compiler.s
; cp_unit_push, mailbox #59).
; =====================================================================

FBK_FOR    = 1              ; a for loop's body: its iterator on the stack
FBK_WHILE  = 2
FBK_TRY    = 3              ; a try's body, handlers and else
FBK_FINALLY = 4             ; a finally's body: [prev X W] under it
FBK_HANDLER = 5             ; an except clause's body: [prev] under it
FB_KIND    = 0
FB_DEPTH   = 2              ; the stack's depth where it starts
FB_JF      = 4              ; FBK_TRY: the jumps to its finally (a chain),
FB_RET     = 6              ; and the stubs' (FINALLY's operands): a
FB_BRK     = 8              ; return's, a break's, a continue's
FB_CONT    = 10
FB_NAME    = 12             ; FBK_HANDLER: its `as` name ($FFFF: none)
        .assert FB_NAME + 2 = FB_SIZE, "a block record's size"
EXK_EXCEPT = 0              ; exception table kinds
EXK_FINALLY = 1
EXK_CLEANUP = 2
EW_RET     = 0              ; cp_exit: a return (its value on the stack),
EW_BRK     = 2              ; a break,
EW_CONT    = 4              ; a continue

; ---- blocks -----------------------------------------------------------------

; Push a block of kind A: X = its record's offset in fb_stk.
; SyntaxError past FB_MAX, as CPython's.
; Entry A16 I16; exit A16 I16. A clobbered.
cp_fb_push:
        pha
        lda f:fb_top
        cmp #FB_MAX*FB_SIZE
        bcc @room
        ldx #ec_nested & $FFFF
        jml ts_raise_fc_l
@room:  tax
        clc
        adc #FB_SIZE
        sta f:fb_top
        pla
        sta f:fb_stk+FB_KIND,x
        lda cu_depth
        sta f:fb_stk+FB_DEPTH,x
        lda #$FFFF
        sta f:fb_stk+FB_JF,x
        sta f:fb_stk+FB_RET,x
        sta f:fb_stk+FB_BRK,x
        sta f:fb_stk+FB_CONT,x
        sta f:fb_stk+FB_NAME,x
        rts

; Pop the newest block: X = its record's offset (still there until the
; next push).
; Entry A16 I16; exit A16 I16. A clobbered.
cp_fb_pop:
        lda f:fb_top
        sec
        sbc #FB_SIZE
        sta f:fb_top
        tax
        rts

; Leave the blocks between here and the function's start (A = EW_RET:
; a return, its value on the stack; then RETURN), or the innermost
; loop's (EW_BRK, EW_CONT: then its break or continue): each handler's
; exception state goes back, each finally's too, a for's iterator goes
; when a return leaves it; a try's finally stops the walk (its stub
; goes on). The stack's depth is put back: nothing after is reached.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
cp_exit:
        pha                     ; 5,s: EW_*
        lda f:fb_top            ; first the `as` names of the handlers it
        pha                     ; leaves, each while its exception state is
@c:     lda 1,s                 ; still under it (#63): then nothing after
        beq @cx                 ; a POP_EXCEPT or POP_FINALLY raises where
        sec                     ; it is (a jump polls where it lands), so
        sbc #FB_SIZE            ; no cleanup's range takes a cell popped
        sta 1,s                 ; (1,s: the walk's next, as @l's; 3,s EW)
        tax
        lda f:fb_stk+FB_KIND,x
        cmp #FBK_TRY            ; (where @l stops: a try, the function, the
        beq @cx                 ; loop a break or continue goes to)
        cmp #FBK_FINALLY
        beq @c
        cmp #FBK_HANDLER
        bne @cl
        lda f:fb_stk+FB_NAME,x
        jsr cp_as_clear
        bra @c
@cl:    lda 3,s                 ; a loop: a return goes past it
        beq @c
@cx:    pla
        lda cu_depth
        pha                     ; 3,s: the depth now
        lda f:fb_top
        pha                     ; 1,s: past the next block in
@l:     lda 1,s                 ; (the unit's own blocks start at 0)
        bne @blk
        lda #OP_RETURN          ; the function: return (a loop is found
        jsr cp_emit             ; first for a break or continue)
        brl @done
@blk:   lda 1,s
        sec
        sbc #FB_SIZE
        sta 1,s
        tax
        lda f:fb_stk+FB_KIND,x
        cmp #FBK_TRY
        beq @try
        cmp #FBK_HANDLER
        beq @hand
        cmp #FBK_FINALLY
        beq @fin
        lda 5,s                 ; a loop
        beq @lret
        cmp #EW_BRK
        beq @brk
        lda cu_cont             ; continue
        jsr cp_jump_back
        brl @done
@brk:   lda #OP_JUMP            ; break: chained onto cu_brk
        ldx cu_brk
        jsr cp_emit_op16
        sta cu_brk
        brl @done
@lret:  lda f:fb_stk+FB_KIND,x  ; a return leaves it: a for's iterator,
        cmp #FBK_FOR            ; under the value, goes
        bne @l
        lda #OP_ROT_TWO
        jsr cp_emit
        lda #OP_POP_TOP
        jsr cp_emit
        lda #-1
        jsr cp_stack
        bra @l
@hand:  jsr @k                  ; an except clause: its exception state
        lda #OP_POP_EXCEPT      ; back (its `as` name gone already: @c)
        jsr cp_emit_op8
        lda #-1
        jsr cp_stack
        brl @l
@fin:   jsr @k                  ; a finally's body: its state back
        lda #OP_POP_FINALLY
        jsr cp_emit_op8
        lda #-3
        jsr cp_stack
        brl @l
@try:   lda #OP_FINALLY         ; a try: into its finally, with a stub
        jsr cp_emit
        lda 5,s
        tay
        lda 1,s
        clc
        adc ew_chain,y          ; (FB_RET, FB_BRK, FB_CONT)
        tax
        lda f:fb_stk,x
        phx
        tax
        lda #FW_RETURN          ; (a return's value: X)
        cpy #EW_RET
        beq @fw
        lda #FW_JUMP
@fw:    jsr cp_emit_op16
        plx
        sta f:fb_stk,x          ; (the stub's chain)
        lda 5,s
        cmp #EW_RET
        lda #2                  ; [v] -> [prev v W], or [] -> [prev None W]
        bcc @n2
        lda #3
@n2:    jsr cp_stack
        lda 1,s                 ; then JUMP to the finally
        tax
        lda f:fb_stk+FB_JF,x
        tax
        lda #OP_JUMP
        jsr cp_emit_op16
        tay
        lda 1,s
        tax
        tya
        sta f:fb_stk+FB_JF,x
@done:  pla
        pla
        sta cu_depth
        pla
        rts
; X = 1 for a return (the value is over what goes), else 0.
@k:     ldx #0
        lda 7,s                 ; (5,s, under this return address)
        bne @k0
        inx
@k0:    rts
ew_chain: .word FB_RET, FB_BRK, FB_CONT

; `as` name A ($FFFF: none) = None, then deleted (CPython's: the name
; doesn't keep the exception, and its traceback's frames, alive).
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
cp_as_clear:
        cmp #$FFFF
        beq @x
        pha
        jsr cp_none_load
        lda 1,s
        jsr cp_store_name
        pla
        jmp cp_del_name
@x:     rts

; Load None.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
cp_none_load:
        lda #C_NONE
        sta t0
        stz t0+2
        jmp cp_load_const

; An exception table entry (cp_finish): t0 = its start, t0+2 its end
; (code addresses), t1 the handler's, t1+2 the depth | kind << 8. On the
; stack of line marks (cp_line), as a record cp_lines skips: 12 bytes,
; $FFFF at either end (no line mark has it at either).
; Entry A16 I16; exit A16 I16. A, X clobbered.
cp_ex_add:
        lda f:ln_top
        sec
        sbc #12
        cmp cu_code             ; (room above the code?)
        bcs @room
        jmp cp_toolong
@room:  sta f:ln_top
        tax
        lda #$FFFF
        sta f:cp_code & $FF0000,x
        sta f:(cp_code & $FF0000)+10,x
        lda t0
        sta f:(cp_code & $FF0000)+2,x
        lda t0+2
        sta f:(cp_code & $FF0000)+4,x
        lda t1
        sta f:(cp_code & $FF0000)+6,x
        lda t1+2
        sta f:(cp_code & $FF0000)+8,x
        rts

; SystemError (a compiler defect) when the last instruction emitted is
; call-like, at a region's bound (each is checked as it is reached): a
; call's vm_ip, a suspended frame's FR_IP - 1, the line table and
; throw() all take the instruction in progress to be where the call is,
; so no region may start or end just after one (mailbox #19 condition 2,
; #20). The unit's bytecode is scanned from where the last check got to
; (cp_scan, per unit), so compiling stays linear (#29); from its start
; again only when code was taken back past that point.
; Entry A16 I16; exit A16 I16. All registers kept.
cp_bound_now:
        pha
        phx
        phy
        lda f:cp_lvl
        asl a
        tax
        lda f:cp_scan,x
        tay                     ; Y: the last instruction scanned
        cmp cu_code0
        bcc @re
        cmp cu_code
        bcc @w
@re:    ldy cu_code0            ; (none yet, or taken back: afresh)
        cpy cu_code
        beq @x                  ; (no instruction yet)
@w:     phx
        tyx
        lda f:cp_code,x         ; Y + its length: the next
        and #$00FF
        tax
        lda op_len,x
        and #$00FF
        sta cp_t
        tya
        clc
        adc cp_t
        plx
        cmp cu_code
        bcs @last
        tay
        bra @w
@last:  tya
        sta f:cp_scan,x
        tyx
        lda f:cp_code,x
        and #$00FF
        tax
        lda cp_calllike,x
        and #$00FF
        bne @bad
@x:     ply
        plx
        pla
        rts
@bad:   ldx #ec_bound_m & $FFFF
        jml ts_raise_fc_l
; Per opcode: 1 when it is call-like (a call, FOR_ITER, SEND, a yield,
; and the ops that hand their work to a prelude function: gens.s
; gen_opcall).
cp_calllike:
        .byte 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0
        .byte 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 1
        .byte 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 0, 0, 0, 0, 0, 1, 1
        .byte 0, 0, 0, 0, 0, 0, 1, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0
        .byte 0, 0
        .byte 0, 0, 0, 0        ; LOAD_NAME .. LOAD_CLASSDEREF
        .byte 1, 1, 0           ; BEFORE_WITH, WITH_EXIT, NOP
        .byte 0, 0, 0           ; CONVERT, FORMAT, BUILD_STRING (T5 U4)
        .byte 0                 ; JUMP_BACKWARD (U10a-0b)
        .assert * - cp_calllike = OP_COUNT, "an opcode without its call-like flag"
        .assert OP_CALL = 17 && OP_SEND = 59 && OP_STAR_EXTEND = 50, "cp_calllike's order"

; ---- try ----------------------------------------------------------------------

FB_START   = FB_NAME        ; FBK_TRY: where its body starts
FB_EXITS   = FB_JF          ; FBK_HANDLER: the clauses' exits (a chain),
FB_CN      = FB_RET         ; the `as` cleanups' jumps to C (a chain),
FB_BARE    = FB_BRK         ; nonzero once a bare except is read,
FB_X       = FB_CONT        ; and where the handlers start

; A finally's or the handlers' cleanup: [prev e] -> prev back, e raised.
; Entry A16 I16; exit A16 I16. A, X clobbered.
cp_cleanup:
        lda #OP_POP_EXCEPT
        ldx #1
        jsr cp_emit_op8
        lda #OP_RERAISE
        jmp cp_emit

; X = the newest block's record.
; Entry A16 I16; exit A16 I16. A clobbered.
cp_fb_cur:
        lda f:fb_top
        sec
        sbc #FB_SIZE
        tax
        rts

; try: suite, then except clauses (else) (finally), or finally.
; Entry A16 I16, tk = try; exit A16 I16.
cp_try:
        lda #CP_SK_TRY
        jsr cp_header
        jsr lx_next
        jsr cp_bound_now        ; (its body starts: a region's bound)
        lda #FBK_TRY            ; (its depth: d)
        jsr cp_fb_push
        lda cu_code
        sta f:fb_stk+FB_START,x
        jsr cp_suite
        lda tk
        cmp #T_KW+KW_EXCEPT
        beq @exc
        cmp #T_KW+KW_FINALLY
        beq @fin
        ldx #ec_tryblock & $FFFF
        jml ts_raise_fc_l
@exc:   jsr cp_excepts
@fin:
; The finally, if there is one (tk = finally), else a bare END_FINALLY
; for whatever left the try; then the try's stubs. The try's record is
; the newest.
cp_finally:
        jsr cp_fb_cur
        lda tk
        cmp #T_KW+KW_FINALLY
        beq @real
        lda f:fb_stk+FB_JF,x    ; nothing left it: no more
        cmp #$FFFF
        bne @bare
        jmp cp_fb_pop
@bare:  lda #OP_JUMP            ; over the rest
        ldx #$FFFF
        jsr cp_emit_op16
        pha                     ; 1,s: the jumps over
        jsr cp_fb_cur           ; FF: just END_FINALLY
        lda f:fb_stk+FB_JF,x
        jsr cp_patch_here
        lda #3
        jsr cp_dplus
        lda #OP_END_FINALLY
        jsr cp_emit
        brl @stubs
@real:  lda #CP_SK_FINALLY
        jsr cp_header
        jsr cp_bound_now
        lda cu_code
        pha                     ; the region the finally covers ends here
        lda #OP_FINALLY         ; the normal way in: [prev None False]
        jsr cp_emit
        lda #FW_NORMAL
        ldx #$0000
        jsr cp_emit_op16
        lda #3
        jsr cp_dplus
        jsr cp_fb_cur           ; FF: the finally's body (the jumps to it
        lda f:fb_stk+FB_JF,x    ; land here)
        jsr cp_patch_here
        jsr cp_bound_now
        lda cu_code
        pha                     ; 1,s: FF, 3,s: the region's end
        jsr cp_fb_cur           ; in its body, the try's record stands for
        lda #FBK_FINALLY        ; the finally: a return there gives the
        sta f:fb_stk+FB_KIND,x  ; state back (its chains are kept)
        jsr lx_next
        jsr cp_suite
        jsr cp_bound_now
        lda 1,s                 ; its cleanup's region: FF .. here
        sta t0
        lda cu_code
        sta t0+2
        lda #OP_END_FINALLY
        jsr cp_emit
        lda #0
        jsr cp_dplus
        lda #OP_JUMP            ; on, over the rest
        ldx #$FFFF
        jsr cp_emit_op16
        pha                     ; 1,s: the jumps over, 3,s FF, 5,s the end
        lda cu_code             ; CF: [prev e'] -> prev back, e' raised
        sta t1
        jsr cp_fb_cur
        lda f:fb_stk+FB_DEPTH,x
        inc a
        ora #EXK_CLEANUP<<8
        sta t1+2
        jsr cp_ex_add
        lda #2
        jsr cp_dplus
        jsr cp_cleanup
        jsr cp_fb_cur           ; FX: the region's handler
        lda f:fb_stk+FB_START,x
        sta t0
        lda 5,s
        sta t0+2
        lda cu_code
        sta t1
        lda f:fb_stk+FB_DEPTH,x
        ora #EXK_FINALLY<<8
        sta t1+2
        jsr cp_ex_add
        lda #1                  ; [e] -> [prev e True]
        jsr cp_dplus
        lda #OP_FINALLY
        jsr cp_emit
        lda #FW_EXC
        ldx #$0000
        jsr cp_emit_op16
        lda #2
        jsr cp_stack
        lda 3,s                 ; and to FF
        jsr cp_jump_back
        pla                     ; (1,s: the jumps over)
        sta 3,s
        pla
@stubs: jsr cp_fb_pop           ; the stubs (the record's chains)
        lda f:fb_stk+FB_RET,x   ; a return's: [v]
        cmp #$FFFF
        beq @nret
        jsr cp_patch_here
        lda #1
        jsr cp_dpop
        lda #EW_RET
        jsr cp_exit
@nret:  lda #FB_BRK             ; a break's, a continue's: [None]
        ldy #EW_BRK
        jsr @jstub
        lda #FB_CONT
        ldy #EW_CONT
        jsr @jstub
        pla                     ; what jumps over them lands here
        jsr cp_patch_here
        lda #0
        jmp cp_dpop
; The stub on chain A (FB_BRK, FB_CONT) of the record just popped,
; going on as Y (EW_*) says.
@jstub: clc
        adc f:fb_top
        tax
        lda f:fb_stk,x
        cmp #$FFFF
        beq @jx
        phy
        jsr cp_patch_here
        lda #1
        jsr cp_dpop
        lda #OP_POP_TOP
        jsr cp_emit
        lda #-1
        jsr cp_stack
        pla
        jmp cp_exit
@jx:    rts

; cu_depth = the newest block's depth (cp_dplus), or the depth of the
; one just popped (cp_dpop), plus A; the deepest noted.
; Entry A16 I16; exit A16 I16. A, X clobbered.
cp_dplus:
        pha
        jsr cp_fb_cur
        bra cp_dset
cp_dpop:
        pha
        lda f:fb_top
        tax
cp_dset:
        lda f:fb_stk+FB_DEPTH,x
        sta cu_depth
        pla
        jmp cp_stack

; The except clauses (tk = except), then the else. The try's record is
; the newest.
; Entry A16 I16; exit A16 I16.
cp_excepts:
        jsr cp_fb_cur           ; the body's entry: its start .. here
        jsr cp_bound_now
        lda f:fb_stk+FB_START,x
        sta t0
        lda cu_code
        sta t0+2
        lda f:fb_stk+FB_DEPTH,x
        pha                     ; d
        lda #OP_JUMP            ; past the handlers, to the else
        ldx #$FFFF
        jsr cp_emit_op16
        pha                     ; 1,s: that jump, 3,s: d
        jsr cp_bound_now
        lda cu_code             ; X: [e]
        sta t1
        lda 3,s
        sta cu_depth
        ora #EXK_EXCEPT<<8
        sta t1+2
        jsr cp_ex_add
        lda #1
        jsr cp_stack
        lda #OP_PUSH_EXC        ; [prev e]
        jsr cp_emit
        lda #1
        jsr cp_stack
        lda #FBK_HANDLER
        jsr cp_fb_push
        lda t1
        sta f:fb_stk+FB_X,x
        lda #$0000
        sta f:fb_stk+FB_BARE,x
@cl:    jsr cp_fb_cur
        lda f:fb_stk+FB_BARE,x
        beq @ok
        ldx #ec_baremust & $FFFF
        jml ts_raise_fc_l
@ok:    lda #CP_SK_EXCEPT
        jsr cp_header
        jsr lx_next
        lda tk
        cmp #T_COLON
        bne @test
        jsr cp_fb_cur           ; except: (any)
        lda #1
        sta f:fb_stk+FB_BARE,x
        lda #OP_POP_TOP         ; [prev]
        jsr cp_emit
        lda #-1
        jsr cp_stack
        lda #$FFFF
        pha                     ; (no test's jump)
        bra @body
@test:  lda #OP_DUP_TOP         ; [prev e e]
        jsr cp_emit
        lda #1
        jsr cp_stack
        lda #0                  ; [prev e e E]
        jsr cp_expr
        lda #OP_EXC_MATCH       ; [prev e bool]
        jsr cp_emit
        lda #-1
        jsr cp_stack
        lda #OP_POP_JUMP_IF_FALSE ; [prev e]
        ldx #$FFFF
        jsr cp_emit_op16
        pha                     ; the test's jump
        lda #-1
        jsr cp_stack
        lda tk
        cmp #T_KW+KW_AS
        bne @noas
        jsr lx_next
        lda tk
        cmp #T_NAME
        beq @name
        jmp cp_syntax
@name:  lda tk_val              ; [prev]
        pha
        jsr cp_store_name
        jsr cp_fb_cur
        pla
        sta f:fb_stk+FB_NAME,x
        jsr lx_next
        bra @body
@noas:  lda #OP_POP_TOP         ; [prev]
        jsr cp_emit
        lda #-1
        jsr cp_stack
@body:  jsr cp_bound_now
        lda cu_code
        pha                     ; its start
        jsr cp_suite
        jsr cp_bound_now
        lda cu_code
        pha                     ; 1,s its end, 3,s its start, 5,s the test's
        jsr cp_fb_cur           ; jump, 7,s the jump to the else, 9,s d
        lda f:fb_stk+FB_NAME,x  ; the name gone, while the state is still
        jsr cp_as_clear         ; under it (#63: nothing after a POP_EXCEPT
        lda #OP_POP_EXCEPT      ; raises where it is)
        ldx #0                  ; [] : the state back
        jsr cp_emit_op8
        lda #-1
        jsr cp_stack
        jsr cp_fb_cur           ; out (the clauses' exits)
        lda f:fb_stk+FB_EXITS,x
        tax
        lda #OP_JUMP
        jsr cp_emit_op16
        tay
        jsr cp_fb_cur
        tya
        sta f:fb_stk+FB_EXITS,x
        lda f:fb_stk+FB_NAME,x
        cmp #$FFFF
        beq @nocn
        lda 3,s                 ; CN: the name's cleanup, for its body
        sta t0
        lda 1,s
        sta t0+2
        lda cu_code
        sta t1
        lda 9,s
        inc a
        ora #EXK_CLEANUP<<8
        sta t1+2
        jsr cp_ex_add
        lda 9,s                 ; [prev e']: the name gone, then C
        clc
        adc #2
        sta cu_depth
        jsr cp_fb_cur
        lda f:fb_stk+FB_NAME,x
        jsr cp_as_clear
        jsr cp_fb_cur
        lda f:fb_stk+FB_CN,x
        tax
        lda #OP_JUMP
        jsr cp_emit_op16
        tay
        jsr cp_fb_cur
        tya
        sta f:fb_stk+FB_CN,x
        lda #$FFFF
        sta f:fb_stk+FB_NAME,x
@nocn:  pla
        pla
        lda 5,s                 ; the next clause's test: [prev e]
        clc
        adc #2
        sta cu_depth
        pla                     ; (the test's jump)
        jsr cp_patch_here
        lda tk
        cmp #T_KW+KW_EXCEPT
        bne @last
        brl @cl
@last:  jsr cp_fb_cur           ; nothing matched: on it goes (C gives
        lda f:fb_stk+FB_BARE,x  ; the state back)
        bne @nore
        lda #OP_RERAISE
        jsr cp_emit
@nore:  jsr cp_fb_pop
        jsr cp_bound_now
        lda f:fb_stk+FB_X,x     ; C: the handlers' cleanup, X .. here
        sta t0
        lda cu_code
        sta t0+2
        sta t1
        lda 3,s
        inc a
        ora #EXK_CLEANUP<<8
        sta t1+2
        jsr cp_ex_add
        lda f:fb_top            ; (the record just popped)
        tax
        lda f:fb_stk+FB_CN,x
        jsr cp_patch_here
        lda 3,s
        clc
        adc #2
        sta cu_depth
        jsr cp_cleanup
        lda f:fb_top
        tax
        lda f:fb_stk+FB_EXITS,x
        tay
        lda 3,s
        sta cu_depth
        pla                     ; the else
        phy                     ; 1,s: the exits, 3,s d
        jsr cp_patch_here
        lda tk
        cmp #T_KW+KW_ELSE
        bne @noelse
        lda #CP_SK_ELSE
        jsr cp_header
        jsr lx_next
        jsr cp_suite
@noelse:
        pla                     ; the exits: after the else
        jsr cp_patch_here
        pla
        rts

; ---- with (U16) --------------------------------------------------------------

; with ITEM, ...: suite. Each item is a try whose finally calls its
; __exit__ (the next item inside it), on the machinery above:
;
;       <E> BEFORE_WITH NOP     [exit m v] (__enter__'s frame between)
;       <store T> or POP_TOP    [FINALLY -> FX, depth d: exit m]
;       <suite, or the next item>
;       FINALLY normal          [exit m prev None False]
;   FF: WITH_EXIT NOP           [CLEANUP -> CF, depth d+1] exit(m, ...); an
;       END_FINALLY             exception it answers true is gone
;       JUMP out
;   CF: POP_EXCEPT 1  RERAISE
;   FX: FINALLY exc  JUMP FF    [exit m prev e True]
;       (stubs: [exit m v] or [exit m None], the two dropped, then on)
;  out: POP_TOP POP_TOP
;
; The exit's code has the with's line (CPython's traceback has it there).
; Each with op is followed by a NOP (#58.1): the ops are call-like, and
; what the push of their dunder's frame raises (RecursionError, an
; argument's TypeError, the poll's) is looked up past the op, at the NOP:
; outside the region for __enter__'s, inside the exit's cleanup (which
; gives the exception state back) for __exit__'s.
; Entry A16 I16, tk = with; exit A16 I16.
cp_with:
        lda #CP_SK_WITH
        jsr cp_header
        lda f:lx_tokl
        pha
        jsr lx_next
        pla
; One item (A = the with's line), the rest of them and the suite inside.
cp_with_item:
        pha                     ; 1,s: the line
        lda #0
        jsr cp_expr
        lda #OP_BEFORE_WITH
        jsr cp_emit
        lda #OP_NOP
        jsr cp_emit
        lda #3                  ; [m] -> [exit m enter m] for its call,
        jsr cp_stack
        lda #-1                 ; then [exit m v]
        jsr cp_stack
        jsr cp_bound_now        ; (the region starts)
        lda #FBK_TRY
        jsr cp_fb_push          ; (its depth d: [exit m], without v)
        lda f:fb_stk+FB_DEPTH,x
        dec a
        sta f:fb_stk+FB_DEPTH,x
        lda cu_code
        sta f:fb_stk+FB_START,x
        lda tk
        cmp #T_KW+KW_AS
        bne @noas
        jsr lx_next
        jsr cp_target
        bra @body
@noas:  lda #OP_POP_TOP
        jsr cp_emit
        lda #-1
        jsr cp_stack
@body:  lda tk
        cmp #T_COMMA
        bne @suite
        jsr lx_next
        lda 1,s
        jsr cp_with_item
        bra @fin
@suite: jsr cp_suite
@fin:   lda f:lx_tokl           ; the exit's code: the with's line
        pha
        lda 3,s
        sta f:lx_tokl
        jsr cp_line
        jsr cp_bound_now
        lda cu_code
        pha                     ; 1,s: the region's end
        lda #OP_FINALLY         ; the normal way in: [exit m prev None False]
        jsr cp_emit
        lda #FW_NORMAL
        ldx #$0000
        jsr cp_emit_op16
        lda #3
        jsr cp_dplus
        jsr cp_fb_cur           ; FF (the jumps to it land here)
        lda f:fb_stk+FB_JF,x
        jsr cp_patch_here
        jsr cp_bound_now
        lda cu_code
        pha                     ; 1,s: FF, 3,s: the end
        lda #OP_WITH_EXIT
        jsr cp_emit
        lda #OP_NOP
        jsr cp_emit
        lda #5                  ; ([exit m a b c] above, for its call)
        jsr cp_stack
        lda #-5
        jsr cp_stack
        jsr cp_bound_now
        lda 1,s                 ; its cleanup's region: FF .. here
        sta t0
        lda cu_code
        sta t0+2
        lda #OP_END_FINALLY
        jsr cp_emit
        lda #0
        jsr cp_dplus
        lda #OP_JUMP            ; on, over the rest
        ldx #$FFFF
        jsr cp_emit_op16
        pha                     ; 1,s: the jump over, 3,s FF, 5,s the end
        lda cu_code             ; CF: [exit m prev e'] -> prev back, e' raised
        sta t1
        jsr cp_fb_cur
        lda f:fb_stk+FB_DEPTH,x
        inc a
        ora #EXK_CLEANUP<<8
        sta t1+2
        jsr cp_ex_add
        lda #2
        jsr cp_dplus
        jsr cp_cleanup
        jsr cp_fb_cur           ; FX: the region's handler
        lda f:fb_stk+FB_START,x
        sta t0
        lda 5,s
        sta t0+2
        lda cu_code
        sta t1
        lda f:fb_stk+FB_DEPTH,x
        ora #EXK_FINALLY<<8
        sta t1+2
        jsr cp_ex_add
        lda #1                  ; [exit m e] -> [exit m prev e True]
        jsr cp_dplus
        lda #OP_FINALLY
        jsr cp_emit
        lda #FW_EXC
        ldx #$0000
        jsr cp_emit_op16
        lda #2
        jsr cp_stack
        lda 3,s                 ; and to FF
        jsr cp_jump_back
        pla                     ; (1,s: the jump over, 3,s lx_tokl, 5,s
        sta 3,s                 ; the line)
        pla
        jsr cp_fb_pop           ; the stubs (the record's chains)
        lda f:fb_stk+FB_RET,x   ; a return's: [exit m v] -> [v]
        cmp #$FFFF
        beq @nret
        jsr cp_patch_here
        lda #1
        jsr cp_dpop
        lda #OP_ROT_THREE
        jsr cp_emit
        jsr cp_pop2
        lda #EW_RET
        jsr cp_exit
@nret:  lda #FB_BRK             ; a break's, a continue's: [exit m None]
        ldy #EW_BRK
        jsr @jstub
        lda #FB_CONT
        ldy #EW_CONT
        jsr @jstub
        pla                     ; what jumps over them lands here: [exit m]
        jsr cp_patch_here
        lda #0
        jsr cp_dpop
        jsr cp_pop2
        pla                     ; lx_tokl back
        sta f:lx_tokl
        pla
        rts
; The stub on chain A (FB_BRK, FB_CONT) of the record just popped,
; going on as Y (EW_*) says.
@jstub: clc
        adc f:fb_top
        tax
        lda f:fb_stk,x
        cmp #$FFFF
        beq @jx
        phy
        jsr cp_patch_here
        lda #1
        jsr cp_dpop
        lda #OP_POP_TOP
        jsr cp_emit
        lda #-1
        jsr cp_stack
        jsr cp_pop2
        pla
        jmp cp_exit
@jx:    rts

; POP_TOP twice (a with's exit and m).
; Entry A16 I16; exit A16 I16. A, X clobbered.
cp_pop2:
        lda #OP_POP_TOP
        jsr cp_emit
        lda #OP_POP_TOP
        jsr cp_emit
        lda #-2
        jmp cp_stack

; ---- raise, assert ----------------------------------------------------------

; raise [X [from Y]]: RAISE 0, 1 or 2.
; Entry A16 I16, tk = raise; exit A16 I16.
cp_raise:
        jsr lx_next
        jsr cp_at_end
        ldx #0
        bcs @emit
        lda #0
        jsr cp_expr
        ldx #1
        lda tk
        cmp #T_KW+KW_FROM
        bne @emit
        jsr lx_next
        lda #0
        jsr cp_expr
        ldx #2
@emit:  phx
        lda #OP_RAISE
        jsr cp_emit_op8
        pla
        eor #$FFFF
        inc a
        jmp cp_stack

; assert C[, M]: unless C, raise AssertionError (M).
; Entry A16 I16, tk = assert; exit A16 I16.
cp_assert:
        jsr lx_next
        lda #0
        jsr cp_expr
        lda #OP_NOT
        jsr cp_emit
        lda #OP_POP_JUMP_IF_FALSE
        ldx #$FFFF
        jsr cp_emit_op16
        pha
        lda #-1
        jsr cp_stack
        lda #C_EXC+4*EX_ASSERT
        sta t0
        stz t0+2
        jsr cp_load_const
        lda tk
        cmp #T_COMMA
        bne @raise
        jsr lx_next
        lda #0
        jsr cp_expr
        lda #OP_CALL
        ldx #1
        jsr cp_emit_op8
        lda #-1
        jsr cp_stack
@raise: lda #OP_RAISE
        ldx #1
        jsr cp_emit_op8
        lda #-1
        jsr cp_stack
        pla
        jmp cp_patch_here

; ---- the exception table ------------------------------------------------------

; The unit's exception table (CO_EXTAB, from its entries: cp_ex_add, in
; the order made: an inner try's before an outer's): with A = 0, A = its
; size in bytes; with A = 1, it is also written at [p2] (its entries,
; then per entry its start, end and handler, as bytecode offsets, its
; depth | kind << 8 and its parent: the smallest entry around it, $FFFF
; for none).
; Entry A16 I16; exit A16 I16. A, X, Y, t0-t3, m0, m1 clobbered.
cp_extab:
        sta m0                  ; 0: count, 1: write too
        stz t2                  ; entries so far
        ldy #2                  ; (where the next one goes)
        lda f:cp_lvl
        asl a
        tax
        lda f:ln_base,x
        sta t3
@l:     lda t3
        cmp f:ln_top
        beq @end
        tax
        lda f:(cp_code & $FF0000)-2,x
        cmp #$FFFF
        beq @ent
        txa                     ; a line mark
        sec
        sbc #4
        sta t3
        bra @l
@ent:   txa
        sec
        sbc #12
        sta t3
        tax
        inc t2
        lda m0
        beq @l
        lda f:(cp_code & $FF0000)+2,x
        jsr @off
        lda f:(cp_code & $FF0000)+4,x
        jsr @off
        lda f:(cp_code & $FF0000)+6,x
        jsr @off
        lda f:(cp_code & $FF0000)+8,x
        jsr @put
        lda #$FFFF
        jsr @put
        bra @l
@off:   sec                     ; (an offset in the unit's code)
        sbc cu_code0
@put:   sta [p2],y
        iny
        iny
        rts
@end:   lda t2                  ; size: 2 + 10 per entry
        asl a
        asl a
        adc t2
        asl a
        inc a
        inc a
        sta t3
        lda m0
        beq @x
        lda t2
        sta [p2]
        jsr cp_parents
@x:     lda t3
        rts

; Each entry's parent in the table at [p2] (t2 entries): the smallest
; entry after it that is around it. The entries come in the order the
; compiler finished them, inner tries' before outer ones', so the
; entries still without a parent form a stack (linked through their
; parent fields), and each entry is the parent of those on top of it
; that it is around: one pass, linear (#29). A parent comes later than
; its child, so no entry is its own ancestor (#20).
; Entry A16 I16; exit A16 I16. A, X, Y, t0, t1, m1 clobbered.
cp_parents:
        lda #$FFFF
        sta m1                  ; the stack's top ($FFFF: empty)
        stz t1                  ; entry j
@j:     lda t1
        cmp t2
        bcs @rest
        jsr @off
        sta t0                  ; (j's offset)
@pop:   lda m1
        cmp #$FFFF
        beq @push
        jsr @off                ; i = the top: is j around it?
        tax
        txy                     ; start_j <= start_i
        lda [p2],y
        ldy t0
        cmp [p2],y
        bcc @push
        txy                     ; end_i <= end_j
        iny
        iny
        lda [p2],y
        ldy t0
        iny
        iny
        cmp [p2],y
        beq @in
        bcs @push
@in:    txa                     ; yes: off the stack, j its parent
        clc
        adc #8
        tay
        lda [p2],y
        pha
        lda t1
        sta [p2],y
        pla
        sta m1
        bra @pop
@push:  lda t0                  ; j onto the stack
        clc
        adc #8
        tay
        lda m1
        sta [p2],y
        lda t1
        sta m1
        inc t1
        bra @j
@rest:  lda m1                  ; those left: no parent
@r:     cmp #$FFFF
        beq @x
        jsr @off
        clc
        adc #8
        tay
        lda [p2],y
        pha
        lda #$FFFF
        sta [p2],y
        pla
        bra @r
@x:     rts
; A = the offset of entry A: 2 + 10A.
@off:   sta m1+2
        asl a
        asl a
        adc m1+2
        asl a
        inc a
        inc a
        rts

; ---- an EXEC or EVAL in a pause's frame (P6, pythia.s) ----------------------------

; cp_frame = that frame's code: the unit's locals are its locals and its
; free variables, in its frame's order, and its cells are cells here
; (cp_frame_cells); any other name is a global. FRAME_IN copies the
; frame's values in first; FRAME_OUT, before PYDONE (cp_pydone) and in a
; cleanup entry for a raise (cp_frame_end), copies them back.
; Entry A16 I16; exit A16 I16. A, X, Y, p2, cp_n, cp_t clobbered.
cp_frame_begin:
        lda f:cp_frame+2
        beq @x
        jsr cp_fcode
        ldy #CO_NLOCALS
        lda [p2],y
        and #$00FF
        sta cp_n                ; its locals
        ldy #CO_NCONSTS
        lda [p2],y
        asl a
        asl a
        adc #CO_CONSTS
        tay                     ; their names
        ldx cu_loc0
@l:     lda cp_n
        beq @q
        dec cp_n
        lda [p2],y
        jsr @add
        iny
        iny
        bra @l
@q:     sty cp_t                ; past the qualname's names: the free
        ldy #CO_NQUAL           ; variables' table (name, slot)
        lda [p2],y
        and #$00FF
        asl a
        clc
        adc cp_t
        sta cp_t
        ldy #CO_NFREE
        lda [p2],y
        and #$00FF
        sta cp_n
        ldy cp_t
@f:     lda cp_n
        beq @in
        dec cp_n
        lda [p2],y
        jsr @add
        iny
        iny
        iny
        iny
        bra @f
@in:    lda #OP_FRAME_IN
        jsr cp_emit
        jsr cp_bound_now
        lda cu_code
        sta f:cp_fspan
@x:     rts
@add:   sta f:cp_locals & $FF0000,x
        inx
        inx
        inc cu_nloc
        rts

; p2 = cp_frame.
; Entry A16 I16; exit A16 I16. A clobbered.
cp_fcode:
        lda f:cp_frame
        sta p2
        lda f:cp_frame+2
        sta p2+2
        rts

; In a pause's frame (cp_resolve, after it starts afresh): the cells of
; that frame's code are cells here, and its free variables (after its
; locals) too.
; Entry A16 I16; exit A16 I16. A, X, Y, p2, cp_n, cp_t clobbered.
cp_frame_cells:
        lda f:cp_frame+2
        bne @go
        rts
@go:    jsr cp_fcode
        ldy #CO_NCONSTS         ; its cells' slots: after the constants,
        lda [p2],y              ; the local names, the qualname's and the
        asl a                   ; free variables' table
        asl a
        sta cp_t
        ldy #CO_NLOCALS
        lda [p2],y
        and #$00FF
        sta cp_n
        ldy #CO_NQUAL
        lda [p2],y
        and #$00FF
        clc
        adc cp_n
        asl a
        adc cp_t
        sta cp_t
        ldy #CO_NFREE
        lda [p2],y
        and #$00FF
        asl a
        asl a
        adc cp_t
        adc #CO_CONSTS
        tay
        lda [p2]                ; (Z: no use; keep the flags honest)
        phy
        ldy #CO_NCELL
        lda [p2],y
        and #$00FF
        ply
        sta cp_t                ; how many
@c:     lda cp_t
        beq @fr
        dec cp_t
        lda [p2],y
        phy
        jsr cp_addcell
        jsr cp_fcode
        ply
        iny
        iny
        bra @c
@fr:    ldy #CO_NFREE           ; its free variables: slots nlocals on
        lda [p2],y
        and #$00FF
        sta cp_t
@fv:    lda cp_t
        beq @x
        dec cp_t
        lda cp_n
        clc
        adc cp_t
        jsr cp_addcell
        jsr cp_fcode
        bra @fv
@x:     rts

; In a pause's frame: the cleanup entry that copies the locals back on a
; raise (its handler FRAME_OUT, RERAISE, here at the end).
; Entry A16 I16; exit A16 I16. A, X clobbered.
cp_frame_end:
        lda f:cp_frame+2
        beq @x
        lda f:cp_fspan
        sta t0
        lda f:cp_fspan+2
        sta t0+2
        lda cu_code
        sta t1
        lda #EXK_CLEANUP<<8     ; (depth 0)
        sta t1+2
        jsr cp_ex_add
        lda #OP_FRAME_OUT
        jsr cp_emit
        lda #OP_RERAISE
        jsr cp_emit
        lda #1                  ; ([e])
        jmp cp_stack
@x:     rts
