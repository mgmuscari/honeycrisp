; =====================================================================
; The VM: a stack machine over heap frames. Python calls push a frame
; object and carry on in the same dispatch loop; the hardware stack never
; grows with Python's.
;
; Frame object: header, FR_CODE (4), FR_PREV (4, 0 = the base frame),
; FR_IP and FR_SP (2 each, offsets saved while a callee runs), then
; nlocals local cells (0 = unbound), then the value stack.
;
; While a frame runs, its state is in the direct page: vm_ip, vm_sp,
; vm_fp, vm_co, vm_bc, vm_k. Opcode handlers run A16 I16 and end with
; `jmp vm_next`; they may clobber any register.
; =====================================================================

; Run the code object p0 in a new base frame, until it returns.
; Entry A16 I16; exit A16 I16. Everything clobbered.
vm_run:
        tsc
        sta vm_s0
        stz vm_fp
        stz vm_fp+2
        stz vm_depth
        stz bi_argc
        lda #$0000
        sta f:bi_kwc
        lda p0
        sta p1
        lda p0+2
        sta p1+2
        jmp vm_push

; Push a frame for the code object p1, taking bi_argc arguments from
; [bi_args] (on the caller's stack, with the callee just below them).
; The caller's stack loses the callee and the arguments.
; fr_knext (a dunder's call's kind, #14.1): each way out delivers or
; clears it (#23): @save writes it into the caller once the push has
; succeeded; a generator function's frame leaves through gen_make's
; gen_made, which hands the generator to dn_ret by it; a raise (the
; recursion limit, vm_bind's TypeErrors, MemoryError) drops it in
; ts_abandon's ts_clear_native.
; Entry A16 I16; exit: to vm_next.
vm_push:
        lda vm_depth
        cmp vm_limit
        bcc @ok
        ldx #ec_recursion & $FFFF
        jmp ts_raise_fc
@ok:    jsr vm_poll
        lda p1                  ; a root while its frame is allocated
        sta gc_root
        lda p1+2
        sta gc_root+2
        ldy #CO_NLOCALS         ; frame size: 16 + 4 * (locals + free
        lda [p1],y              ; variables + stack)
        and #$00FF
        sta t3
        ldy #CO_NFREE
        lda [p1],y
        and #$00FF
        clc
        adc t3
        sta t3
        ldy #CO_STACK
        lda [p1],y
        and #$00FF
        clc
        adc t3
        asl a
        asl a
        adc #FR_LOCALS
        ldx #TY_FRAME
        jsr ts_alloc            ; p0 = the frame
        ldy #FR_CODE
        lda p1
        sta [p0],y
        iny
        iny
        lda p1+2
        sta [p0],y
        ldy #FR_PREV
        lda vm_fp
        sta [p0],y
        iny
        iny
        lda vm_fp+2
        sta [p0],y
        lda t3                  ; t2: the end of the locals (and free
        asl a                   ; variables), where the stack starts
        asl a
        adc #FR_LOCALS
        sta t2
        ldy #FR_SP              ; (for the collector, while it is built:
        sta [p0],y              ; gc.s marks a frame's cells up to FR_SP)
        lda #$0000              ; no kind (defs.s), all unbound
        ldy #FR_KIND
        sta [p0],y
        ldy #FR_LOCALS
@clr:   cpy t2
        beq @bind
        sta [p0],y
        iny
        iny
        bra @clr
@bind:  lda f:bi_kwc            ; only positional arguments, one for each
        bne @slow               ; positional parameter, and no more kinds
        ldy #CO_NARGS           ; of parameter: they go straight in
        lda [p1],y
        and #$00FF
        cmp bi_argc
        bne @slow
        ldy #CO_KWONLY          ; (and CO_FLAGS' CF_VARARGS, CF_VARKW,
        lda [p1],y              ; CF_GEN)
        and #$07FF
        bne @slow
        ldx #$0000
        ldy #FR_LOCALS
@arg:   cpx bi_argc
        beq @cells
        phy
        txa
        asl a
        asl a
        tay
        lda [bi_args],y
        sta t3
        iny
        iny
        lda [bi_args],y
        sta t3+2
        ply
        lda t3
        sta [p0],y
        iny
        iny
        lda t3+2
        sta [p0],y
        iny
        iny
        inx
        bra @arg
        bra @cells
@slow:  jsr vm_bind             ; (calls.s)
        ldy #CO_FLAGS           ; a generator function: the frame is a
        lda [p1],y              ; new generator's (gens.s)
        and #CF_GEN
        beq @cells
        ldy #CO_NCELL
        lda [p1],y
        beq @gen
        jsr vm_cells
@gen:   jmp gen_make
@cells: ldy #CO_NCELL           ; (and CO_NFREE)
        lda [p1],y
        beq @save
        jsr vm_cells
@save:  lda vm_fp+2             ; the caller (if any) resumes after the call
        beq @switch
        lda f:fr_knext          ; (a dunder's: the kind it waits with, now
        beq @nok                ; that the push has succeeded, #14.1)
        ldy #FR_KIND
        sta [vm_fp],y
        lda #$0000
        sta f:fr_knext
@nok:
        ldy #FR_IP
        lda vm_ip
        sec
        sbc vm_co
        sta [vm_fp],y
        lda f:bi_base           ; its stack: without the callee and arguments
        sec
        sbc vm_fp
        ldy #FR_SP
        sta [vm_fp],y
@switch:
        inc vm_depth
        lda p0
        sta vm_fp
        lda p0+2
        sta vm_fp+2
        lda p1
        sta vm_co
        lda p1+2
        sta vm_co+2
        jsr vm_regs
        lda vm_bc
        sta vm_ip
        lda vm_bc+2
        sta vm_ip+2
        lda t2                  ; the stack starts after the locals
        clc
        adc vm_fp
        sta vm_sp
        lda vm_fp+2
        sta vm_sp+2
        jmp vm_next

; Ctrl-C stops the program (KeyboardInterrupt): from the keyboard, or
; from the head of the type-ahead queue (how the Pythia agent stops a
; runaway program). Polled at every backward jump (where it lands) and
; Python call (vm_push), so every loop and
; every recursion passes here, and in every native loop that can run
; long (a builtin over a big iterable). Any other key is left for KEYIN.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
vm_poll:
        M8
        lda f:kbd               ; one byte: $C001 is a soft switch's neighbour
        bpl @queue
        and #$7F
        cmp #3
        bne @evk
        lda f:kbdstrb
        M16
        bra @break
@evk:   M16                     ; another key, while iigs.events captures:
        lda f:ev_on             ; taken now, at any poll, not only at a
        beq @queue              ; frame's (a second key a frame later
        jsl ev_poll_l           ; would overwrite the latch: deck #16)
@queue: M16
        lda f:kqhead            ; low byte the head, high byte the tail
        tay
        and #$00FF
        tax
        tya
        xba
        and #$00FF
        stx t3
        cmp t3
        beq @x                  ; empty
        lda f:kqbuf,x
        and #$007F
        cmp #3
        bne @x
        txa                     ; take it
        inc a
        and #$000F
        M8
        sta f:kqhead
        M16
@break: lda f:py_inexec         ; the user's Ctrl-C in an agent's code is a
        beq @drv                ; hard stop (EXF_HARD, U3), and again at
        lda #1                  ; every poll from a quarter second on,
        sta f:py_stop           ; until >>> (#37); never that EXEC's
        lda #$0000              ; error: no result for it (mailbox #52)
        sta f:py_inexec
        bra @hard
@drv:   lda f:py_live           ; in a session, anywhere else (the driver
        beq @int                ; serving an EXEC, before its code or after
@hard:  lda #EXF_HARD+EXF_NOPAUSE ; it: #65) hard too, so serve()'s except
        sta f:ex_mkf            ; never takes it for the EXEC's error
@int:   ldx #ec_interrupt & $FFFF
        jmp ts_raise_fc
; Nothing typed after a KILL has any effect beyond stopping the
; program. vm_poll only ever takes a Ctrl-C; if it ever takes another
; key, it must take it, then check KILLED, as KEYIN does (#77).
@x:     lda f:py_live           ; a Pythia session (pythia.s): the card's
        beq @nol                ; KILL stops the program as Ctrl-C does,
        M8                      ; even one that masks the keyboard, and
        lda f:PY_STATUS         ; the agent's queued keys go (#72; the
        lsr a                   ; only one taken here is a Ctrl-C, which
        bcc @live               ; stops it anyway; KEYIN checks the rest)
        lda f:kqtail
        sta f:kqhead
        M16
        lda #$0000              ; (a hard stop at every frame until the
        sta f:py_inexec         ; reset)
        bra @hard
@live:  M16
        lda f:py_stop           ; the user's Ctrl-C stopped its code: its
        beq @nst                ; finallys have a quarter second
        brl @stop
@nst:   lda f:py_inexec         ; an EXEC's or EVAL's code: 30 s at most
        beq @rx                 ; (PY_LIMIT frames, counted as VBL starts,
        jsr vm_vbl              ; mailbox #61). Its gate moves with T3's
        bcc @rx                 ; hook.
        lda f:py_ticks
        inc a
        sta f:py_ticks
        cmp #PY_LIMIT           ; 30 s: a TimeoutError, which its code may
        beq @late               ; catch; a second later, a hard stop at
        bcc @rx                 ; every frame (EXF_HARD)
        cmp #PY_LIMIT+PY_GRACE
        bcc @rx
        dec a                   ; (py_ticks stays there)
        sta f:py_ticks
        lda #EXF_HARD+EXF_NOPAUSE
        sta f:ex_mkf
        bra @late
@rx:    FRAME_EDGE @f1, @s1         ; (the mouse and the voices, once iigs is in
        rts                     ; use; before, a load and a branch: #45)
@nol:   lda f:py_stop           ; no session: an agent's code a pause let
        bne @stop               ; go (pause.s px_letgo, #43) stops the same
        FRAME_EDGE @f2, @s2
        rts
@late:  ldx #ec_timeout & $FFFF  ; (its result: ts_err_end's hook)
        jmp ts_raise_fc
@stop:  cmp #PY_STOPG
        bcc @soft
        brl @hard
@soft:  jsr vm_vbl
        bcc @rx
        lda f:py_stop
        inc a
        sta f:py_stop
        rts

; Carry set when a frame (a VBL) has started since the last call.
; Entry A16 I16; exit A16 I16. A, X clobbered.
vm_vbl:
        lda f:$00C02E           ; (graphics C5b: the crossing test, as the
        and #$00FF              ; frame clock's: a blank between two calls
        tax                     ; counts; X = the line now)
        lda f:py_vbl            ; the last: its line, $8000 if in the blank
        pha
        txa                     ; py_vbl = now, as that
        cpx #FV_LINE
        bcc @b
        ora #$8000
@b:     sta f:py_vbl
        pla
        bmi @in
        and #$00FF              ; the last before the blank: a frame if the
        pha                     ; counter wrapped, or now is in the blank
        txa
        cmp 1,s
        pla
        bcc @yes
        cpx #FV_LINE
        bcs @yes
@no:    clc
        rts
@in:    and #$00FF              ; the last in a blank: a frame only if it
        pha                     ; wrapped and now is in the next one
        txa
        cmp 1,s
        pla
        bcs @no
        cpx #FV_LINE
        bcc @no
@yes:   sec
        rts

; vm_k and vm_bc for the code object vm_co.
; Entry A16 I16; exit A16 I16. A, Y clobbered.
vm_regs:
        lda vm_co+2
        sta vm_k+2
        sta vm_bc+2
        lda vm_co
        clc
        adc #CO_CONSTS
        sta vm_k
        ldy #CO_BC
        lda [vm_co],y
        clc
        adc vm_co
        sta vm_bc
        rts

; ---- the dispatch loop ---------------------------------------------------
vm_next:
        lda [vm_ip]
        and #$00FF
        asl a
        tax
        jmp (vm_ops,x)

vm_ops: .word op_load_const & $FFFF, op_load_global & $FFFF
        .word op_store_global & $FFFF, op_load_fast & $FFFF
        .word op_store_fast & $FFFF, op_pop_top & $FFFF
        .word op_dup_top & $FFFF, op_rot_two & $FFFF
        .word op_rot_three & $FFFF, op_binary & $FFFF
        .word op_neg & $FFFF, op_pos & $FFFF, op_not & $FFFF
        .word op_jump_forward & $FFFF, op_pop_jump_if_false & $FFFF
        .word op_jump_if_false_or_pop & $FFFF
        .word op_jump_if_true_or_pop & $FFFF, op_call & $FFFF
        .word op_return & $FFFF, op_print_expr & $FFFF
        .word op_make_function & $FFFF, op_get_iter & $FFFF
        .word op_for_iter & $FFFF, op_build_list & $FFFF
        .word op_build_tuple & $FFFF, op_subscr & $FFFF
        .word op_store_subscr & $FFFF, op_delete_global & $FFFF
        .word op_delete_subscr & $FFFF, op_delete_fast & $FFFF
        .word op_unpack_sequence & $FFFF, op_dup_top_two & $FFFF
        .word op_build_slice & $FFFF, op_unpack_ex & $FFFF
        .word op_build_map & $FFFF, op_build_set & $FFFF
        .word op_list_append & $FFFF, op_set_add & $FFFF
        .word op_map_add & $FFFF, op_load_attr & $FFFF
        .word op_load_method & $FFFF, op_call_kw & $FFFF
        .word op_call_method & $FFFF, op_call_method_kw & $FFFF
        .word op_store_attr & $FFFF, op_delete_attr & $FFFF
        .word op_invert & $FFFF, op_list_to_tuple & $FFFF
        .word op_set_consts & $FFFF, op_call_ex & $FFFF
        .word op_star_extend & $FFFF, op_dict_merge & $FFFF
        .word op_load_deref & $FFFF, op_store_deref & $FFFF
        .word op_delete_deref & $FFFF, op_make_cells & $FFFF
        .word op_pydone & $FFFF, op_yield_value & $FFFF
        .word op_genret & $FFFF, op_send & $FFFF
        .word op_raise & $FFFF, op_reraise & $FFFF      ; (unwind.s)
        .word op_push_exc & $FFFF, op_pop_except & $FFFF
        .word op_exc_match & $FFFF, op_finally & $FFFF
        .word op_end_finally & $FFFF, op_pop_finally & $FFFF
        .word op_frame_in & $FFFF, op_frame_out & $FFFF
        .word op_load_name & $FFFF, op_store_name & $FFFF   ; (classes.s)
        .word op_delete_name & $FFFF, op_load_classderef & $FFFF
        .word op_before_with & $FFFF, op_with_exit & $FFFF
        .word vm_next1 & $FFFF  ; (NOP)
        .word op_convert & $FFFF, op_format & $FFFF, op_build_string & $FFFF ; (T5: format.s)
        .word op_jump_backward & $FFFF ; (U10a-0b)
        .assert * - vm_ops = OP_COUNT * 2, "an opcode without a handler"

; A class body's names (T4 U2): the work is classes.s's.
op_load_name:
        jsl cl_load_name_l
        jmp vm_push_r0_3
op_store_name:
        jsl cl_store_name_l     ; (the value stays on the stack meanwhile)
        jmp vm_pop_next3
op_delete_name:
        jsl cl_delete_name_l
        jmp vm_next3
op_load_classderef:
        jsl cl_classderef_l     ; the namespace's?
        bcc @cell
        jmp vm_push_r0_3
@cell:  jmp op_load_deref       ; else the cell's

; with (U16): the work is dunders.s's; each readies a frame (__enter__'s,
; __exit__'s) or raises.
op_before_with:
        jsl dn_bwith_l
        jmp vm_push
op_with_exit:
        jsl dn_wexitcall_l
        jmp vm_push

; CONVERT, FORMAT, BUILD_STRING (T5 U4): format.s's, which leaves the
; result in r0 and the operands off the stack (roots until then).
op_convert:                     ; (carry set: an instance's dunder's frame)
        jsl fm_opconv_l
        bcs @f
        jmp vm_push_r0_2
@f:     jmp vm_push
op_format:
        jsl fm_opfmt_l
        bcs @f
        jmp vm_push_r0_2
@f:     jmp vm_push
op_build_string:
        jsl fm_opbstr_l
        jmp vm_push_r0_3

; Advance vm_ip by 1, 2 or 3 and dispatch.
vm_next1:
        inc vm_ip
        jmp vm_next
vm_next2:
        inc vm_ip
        inc vm_ip
        jmp vm_next
vm_next3:
        lda vm_ip
        clc
        adc #3
        sta vm_ip
        jmp vm_next

; Push r0 and dispatch with vm_ip advanced by 1 / 2 / 3.
vm_push_r0_1:
        jsr vm_push_r0
        bra vm_next1
vm_push_r0_2:
        jsr vm_push_r0
        bra vm_next2
vm_push_r0_3:
        jsr vm_push_r0
        bra vm_next3

; Push the cell r0.
; Entry A16 I16; exit A16 I16. A, Y clobbered.
vm_push_r0:
        lda r0
        sta [vm_sp]
        ldy #2
        lda r0+2
        sta [vm_sp],y
        lda vm_sp
        clc
        adc #4
        sta vm_sp
        rts

; Pop a cell into t0.
; Entry A16 I16; exit A16 I16. A, Y clobbered.
vm_pop_t0:
        lda vm_sp
        sec
        sbc #4
        sta vm_sp
        lda [vm_sp]
        sta t0
        ldy #2
        lda [vm_sp],y
        sta t0+2
        rts

; ---- opcodes ---------------------------------------------------------------

op_load_const:
        ldy #1
        lda [vm_ip],y
        asl a
        asl a
        tay
        lda [vm_k],y
        sta r0
        iny
        iny
        lda [vm_k],y
        sta r0+2
        bra vm_push_r0_3

op_load_fast:
        ldy #1
        lda [vm_ip],y
        asl a
        asl a
        adc #FR_LOCALS
        tay
        lda [vm_fp],y
        sta r0
        iny
        iny
        lda [vm_fp],y
        sta r0+2
        ora r0
        beq @unb
        jmp vm_push_r0_3
@unb:
        ldy #1                  ; unbound: the local's name is in the code
        lda [vm_ip],y
        asl a
        sta t2
        ldy #CO_NCONSTS
        lda [vm_co],y
        asl a
        asl a
        adc t2
        adc #CO_CONSTS
        tay
        lda [vm_co],y
        and #$7FFF              ; (a comprehension's hidden local: bit 15)
        sta err_name
        ldx #ec_unbound & $FFFF
        jmp ts_raise_fc

op_store_fast:
        jsr vm_pop_t0
        ldy #1
        lda [vm_ip],y
        asl a
        asl a
        adc #FR_LOCALS
        tay
        lda t0
        sta [vm_fp],y
        iny
        iny
        lda t0+2
        sta [vm_fp],y
        jmp vm_next3

op_pop_top:
        lda vm_sp
        sec
        sbc #4
        sta vm_sp
        jmp vm_next1

op_dup_top:
        lda vm_sp
        sec
        sbc #4
        sta p2
        lda vm_sp+2
        sta p2+2
        lda [p2]
        sta r0
        ldy #2
        lda [p2],y
        sta r0+2
        jmp vm_push_r0_1

; [a b] -> [b a]
op_rot_two:
        lda vm_sp
        sec
        sbc #8
        sta p2
        lda vm_sp+2
        sta p2+2
        ldy #0
        jsr vm_swap4
        jmp vm_next1

; [a b c] -> [c a b]
op_rot_three:
        lda vm_sp
        sec
        sbc #12
        sta p2
        lda vm_sp+2
        sta p2+2
        ldy #4                  ; [a b c] -> [a c b]
        jsr vm_swap4
        ldy #0                  ; -> [c a b]
        jsr vm_swap4
        jmp vm_next1

; Swap the cells at [p2]+Y and [p2]+Y+4.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
vm_swap4:
        jsr @word
@word:  lda [p2],y
        tax
        iny
        iny
        iny
        iny
        lda [p2],y
        pha
        txa
        sta [p2],y
        dey
        dey
        dey
        dey
        pla
        sta [p2],y
        iny
        iny
        rts

op_binary:
        lda vm_sp               ; t0 = a, t1 = b (they stay on the stack
        sec                     ; until the result replaces them)
        sbc #8
        sta p2
        lda vm_sp+2
        sta p2+2
        lda [p2]
        sta t0
        ldy #2
        lda [p2],y
        sta t0+2
        iny
        iny
        lda [p2],y
        sta t1
        iny
        iny
        lda [p2],y
        sta t1+2
        ldy #1
        lda [vm_ip],y
        and #$00FF
        pha
        lda t0                  ; two ints: straight to the operation
        and t1
        lsr a
        bcc @slow
        pla
        and #B_INPLACE-1
        asl a
        tax
        jsr (int_ops,x)
        lda vm_sp               ; (@done's, here: the hot path)
        sec
        sbc #8
        sta vm_sp
        jmp vm_push_r0_2
@slow:  lda 1,s                 ; str % anything: str's own, before an
        and #B_INPLACE-1        ; instance's dunder (CPython tries
        cmp #B_MOD              ; str.__mod__ first: T5, format.s)
        bne @gate
        jsr str_t0
        bcc @gate
        pla
        jsl fm_mod_l
        brl @done
@gate:  lda t0+2                 ; an instance either side: its dunder's
        beq @t1                 ; frame (T4 U7: dunders.s; carry clear:
        lda t0                  ; none to run)
        and #$0003
        bne @t1
        lda [t0]
        and #$00FF
        cmp #TY_INST
        beq @inst
        cmp #TY_EXC             ; (an exception: dn_binop asks its class,
        beq @inst               ; U15b)
@t1:    lda t1+2
        beq @nat
        lda t1
        and #$0003
        bne @nat
        lda [t1]
        and #$00FF
        cmp #TY_INST
        beq @inst
        cmp #TY_EXC
        bne @nat
@inst:  lda f:dn_skip           ; (unless its dunders declined: natively,
        beq @dn                 ; once, with no restart record, its two
        lda #$0000              ; operands opaque to eq_other: #41)
        sta f:dn_skip
        lda t0
        sta f:dn_opq
        lda t0+2
        sta f:dn_opq+2
        lda t1
        sta f:dn_opq+4
        lda t1+2
        sta f:dn_opq+6
        pla
        jsr ts_binary
        lda #$0000
        sta f:dn_opq+2
        sta f:dn_opq+6
        bra @done
@dn:    pla
        jsl dn_binop_l
        bcc @n2
        jmp vm_push
@n2:    pha
@nat:   lda 1,s                 ; restartable: it makes a new object, or
        cmp #B_INPLACE          ; compares. Augmented ops are not (a list's
        bcc @rec                ; += changes it): classify-at-entry; but a
        lda t0+2                ; set's and a dict's |= &= -= are (their
        beq @aug                ; keys go in or out as often as asked, &=
        lda t0                  ; swaps at the end) and ^= scans first
        bit #$0003              ; (sets.s st_xorscan): U14b
        bne @aug
        lda [t0]
        and #$00FF
        cmp #TY_DICT
        beq @rec
        cmp #TY_SET
        bne @aug
@rec:   lda #OP_BINARY+1
        ldx #$0000
        jsr rs_set
@aug:   pla
        jsr ts_binary
        jsr rs_clear
@done:  lda vm_sp
        sec
        sbc #8
        sta vm_sp
        jmp vm_push_r0_2

op_neg: lda #0
        bra op_unary
op_pos: lda #2
        bra op_unary
op_invert:
        lda #4
op_unary:
        pha
        jsr vm_pop_t0
        lda t0+2                ; an instance: its dunder's frame (T4 U7:
        beq @nat                ; dunders.s; carry clear: none to run)
        lda t0
        and #$0003
        bne @nat
        lda [t0]
        and #$00FF
        cmp #TY_INST
        beq @inst
        cmp #TY_EXC             ; (dn_unary asks its class)
        bne @nat
@inst:  lda vm_sp               ; (x back on the stack: a root again)
        clc
        adc #4
        sta vm_sp
        pla
        jsl dn_unary_l
        bcc @n2
        jmp vm_push
@n2:    pha
        jsr vm_pop_t0
@nat:   plx
        jsr (@ops,x)
        jmp vm_push_r0_1
@ops:   .word ts_neg & $FFFF, ts_pos & $FFFF, ts_invert & $FFFF


; [list] -> [tuple of its items] (a display too big to build at once).
op_list_to_tuple:
        jsr vm_peek_t0          ; (rooted on the stack meanwhile)
        jsr ts_type
        jsr sq_cells
        pha
        jsr tp_new
        jsr vm_peek_t0
        jsr ts_type
        jsr sq_cells
        pla
        asl a
        asl a
        sta t3
        lda p0
        clc
        adc #8
        sta p1
        lda p0+2
        sta p1+2
        jsr sq_copy
        jsr p0_r0
        jsr vm_drop
        jmp vm_push_r0_1

op_not:
        jsr vm_pop_t0
        jsr ts_truth
        beq @f
        lda #C_FALSE
        bra @r
@f:     lda #C_TRUE
@r:     sta r0
        stz r0+2
        jmp vm_push_r0_1

; A jump polls Ctrl-C only when it goes back (a loop's back edge, or onto
; itself), where it lands: the landing pc's tries hold the jump (T7b
; U10a-0b, #68 reviewer, #77). A forward one never polls (CPython 3.12's
; rule, JUMP_BACKWARD's), so a Ctrl-C there is taken at the next back edge
; or Python call, never past the end of a region a finally must cover.
; JUMP is forward (the verifier holds a cache to it), JUMP_BACKWARD back;
; the conditional jumps, FOR_ITER's and SEND's go either way (a
; comprehension's filter jumps back to its FOR_ITER), so they compare.
op_jump_backward:
        ldy #1
        lda [vm_ip],y
        clc
        adc vm_bc
        sta vm_ip
        jsr vm_poll
        jmp vm_next
op_jump_forward:
        ldy #1
        lda [vm_ip],y
        clc
        adc vm_bc
        sta vm_ip
        jmp vm_next
op_jump:
        ldy #1
        lda [vm_ip],y
        clc
        adc vm_bc
        cmp vm_ip               ; (a code object is in one bank)
        sta vm_ip
        beq @p
        bcs @n
@p:     jsr vm_poll
@n:     jmp vm_next

op_pop_jump_if_false:
        jsr vm_pop_t0
        jsr ts_truth
        beq op_jump
        jmp vm_next3

op_jump_if_false_or_pop:
        jsr vm_peek_t0
        jsr ts_truth
        beq op_jump
        bra vm_pop_next3

op_jump_if_true_or_pop:
        jsr vm_peek_t0
        jsr ts_truth
        bne op_jump
vm_pop_next3:
        lda vm_sp
        sec
        sbc #4
        sta vm_sp
        jmp vm_next3

; t0 = the top cell, left on the stack.
; Entry A16 I16; exit A16 I16. A, Y clobbered.
vm_peek_t0:
        lda vm_sp
        sec
        sbc #4
        sta p2
        lda vm_sp+2
        sta p2+2
        lda [p2]
        sta t0
        ldy #2
        lda [p2],y
        sta t0+2
        rts

op_call:
        lda #$0000              ; no keyword arguments
        sta f:bi_kwc
        ldy #1
        lda [vm_ip],y
        and #$00FF
; Call the callee below A positional arguments, and bi_kwc keyword
; values after them (their names in bi_kwt), on the VM stack; vm_ip is
; at the call opcode, with a u8 operand.
vm_call:
        sta bi_argc             ; argc, and where the arguments start
        clc
        adc f:bi_kwc
        asl a
        asl a
        sta t2
        lda vm_sp
        sec
        sbc t2
        sta bi_args
        lda vm_sp+2
        sta bi_args+2
        sta f:bi_base+2
        sta p2+2
        lda bi_args             ; the callee, just below them
        sec
        sbc #4
        sta f:bi_base
        sta p2
        lda [p2]
        sta t0
        ldy #2
        lda [p2],y
        sta t0+2
; ...the arguments set up (bi_args, bi_argc, bi_kwc, bi_kwt), the callee
; t0 in its slot (bi_base), vm_ip at the call's opcode, with a u8 operand.
vm_call_t0:
        inc vm_ip               ; the caller resumes after the call
        inc vm_ip
vm_call_cell:                   ; (methods.s: a bound builtin, its vm_ip past)
        lda t0+2
        bne @obj
        lda t0
        cmp #C_TYPEX
        bcs @tx
        cmp #C_METHOD
        bcc @bi
        jmp mt_call_unbound     ; a method cell, called (methods.s)
@tx:    jmp tx_call
@bi:    sec
        sbc #C_BUILTIN
        bcc @nc
        cmp #BI_END*4
        bcc @isbi
@nc:    jmp vm_notcall
@isbi:  lsr a
        tax
        lda f:bi_kwc            ; keywords: only for some builtins
        beq @call
        txa
        lsr a
        tay
        lda bi_kwok,y
        and #$00FF
        bne @call
        tya
        clc
        adc #KW_N
        sta err_name
        ldx #ec_nokw & $FFFF
        jmp ts_raise_fc
@call:  txa                     ; err_name: the builtin, for its messages
        lsr a
        tay
        clc
        adc #KW_N
        sta err_name
        lda bi_genpl,y          ; one that takes iterables: a generator
        and #$00FF              ; among them? (gens.s)
        beq @run
        jsr gen_bicheck
        bcc @run
        jmp gen_redirect
@run:   jsr (bi_table,x)        ; r0 = the result
        jmp vm_done
@obj:
vm_call_obj:                    ; (gens.s: a redirected call's function)
        lda t0                  ; a function object
        sta p2
        lda t0+2
        sta p2+2
        lda [p2]
        and #$00FF
        cmp #TY_BOUND
        bne @nb
        jmp mt_call_bound       ; a bound method (methods.s)
@nb:    cmp #TY_FUNC
        bne @ncls
        ldy #FN_CODE            ; a Python function: its frame (vm_push
        lda [p2],y              ; binds the arguments)
        sta p1
        iny
        iny
        lda [p2],y
        sta p1+2
        jmp vm_push
@ncls:  cmp #TY_CLASS           ; a class: an instance (classes.s), and
        bne @heapnc             ; its __init__'s frame when it has one
        jsl cl_call_l
        bcc @made
        jmp vm_push
@made:  jmp vm_done
@heapnc:
        jsr ty_inst             ; an instance: its __call__, bound (U11)
        bne @nc2
        jsl dn_callinst_l
        bcc @nc2
        jmp vm_call_obj
@nc2:   jmp vm_notcall          ; ('list' object is not callable)
@notcall:
; Calling another type (C_TYPEX): NoneType() is None; the rest are
; "cannot create 'list_iterator' instances".
tx_call:
        cmp #C_EXC              ; an exception class: an exception (exc.s)
        bcc @nexc
        jsl bi_excall_l
        jmp vm_done
@nexc:  cmp #C_TYPEX+4*TX_NONE
        bne @no
        lda #C_NONE
        sta r0
        stz r0+2
        jmp vm_done
@no:    jsr ts_err_begin
        ldx #s_create0 & $FFFF
        jsr ts_puts
        lda t0
        sec
        sbc #C_TYPEX
        lsr a
        lsr a
        jsr tx_name
        jsr ts_puts
        ldx #s_create1 & $FFFF
        jsr ts_puts
        jmp ts_err_end
s_create0: .byte "TypeError: cannot create '",0
s_create1: .byte "' instances",0

; TypeError: 't0' object is not callable.
vm_notcall:
        ldx #e_notcallable & $FFFF
        lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        jmp ts_raise

; A builtin or method has returned r0: drop the callee and arguments,
; push r0; or, when it asked for a tail call (bi_tail), call that.
vm_done:
        lda f:tc_fn+2           ; (a function: never in bank 0)
        beq @ret
        jmp vm_tail
@ret:   lda #$0000              ; (a restartable builtin's record is done)
        sta f:rs_op
        sta f:bi_kwc
        lda f:bi_base
        sta vm_sp
        jsr vm_push_r0
        jmp vm_next

; The program's frames are being discarded (the prompt, an uncaught
; error, a pause's end): whatever native state lives on beyond them is
; put right. The one place for it, so no path can forget (mailbox #42):
; today, the running generators are finished. (A sort's list goes back
; in <sort>'s finally: every exit unwinds, U3.)
; Entry A16 I16; exit A16 I16. A, X, Y, t0, t1, p2 clobbered.
vm_discard:
        lda #$0000              ; (the recursive-repr guard, dunders.s
        sta f:pl_tab+PL_RSET*4  ; <rset>: remade empty when next asked,
        sta f:pl_tab+PL_RSET*4+2 ; #46.1)
        jmp gen_discard         ; (gens.s: they are all finished)

; A builtin's tail call (mailbox #23): the function tc_fn, called with the
; one argument r0, in the builtin's place (or a code object, called with
; none: exec(), eval(), pythia.s). Its frame replaces the call:
; the callee's slot holds the function, the first argument's r0, the
; rest are dropped; the result arrives as the builtin's would have.
; Never returns.
vm_tail:
        lda #$0000
        sta f:rs_op
        sta f:bi_kwc
        lda f:bi_base           ; the callee's slot: the function
        sta p2
        lda f:bi_base+2
        sta p2+2
        lda f:tc_fn
        sta t0
        sta [p2]
        lda f:tc_fn+2
        sta t0+2
        ldy #2
        sta [p2],y
        lda #$0000
        sta f:tc_fn
        sta f:tc_fn+2
        lda [t0]                ; a code object (exec, eval, pythia.s):
        and #$00FF              ; run it, with no arguments
        cmp #TY_GEN
        bne @ngen
        jmp gen_call            ; (a generator: next(), send(), gens.s)
@ngen:  cmp #TY_CODE
        bne @fn
        stz bi_argc
        lda p2
        clc
        adc #4
        sta vm_sp
        lda t0
        sta p1
        lda t0+2
        sta p1+2
        jmp vm_push
@fn:    lda p2                  ; its argument, after it
        clc
        adc #4
        sta bi_args
        lda p2+2
        sta bi_args+2
        lda r0                  ; (r0 0: the arguments as the builtin left
        ora r0+2                ; them, up to vm_sp: format()'s, T5 U5)
        bne @one
        lda vm_sp
        sec
        sbc bi_args
        lsr a
        lsr a
        sta bi_argc
        bra @code
@one:   lda r0
        sta [bi_args]
        lda r0+2
        sta [bi_args],y
        lda #1
        sta bi_argc
        lda bi_args
        clc
        adc #4
        sta vm_sp
@code:  ldy #4                  ; p1 = its code
        lda [t0],y
        sta p1
        iny
        iny
        lda [t0],y
        sta p1+2
        jmp vm_push

; Ask for a tail call of prelude function A (prelude.s, PL_*) with the
; argument r0, then return as a builtin does (vm_done makes the call).
; The builtin holds nothing (gc_tmp) by now: r0 is rooted once vm_tail
; puts it on the stack, and nothing allocates before.
; Entry A16 I16; exit A16 I16. A, X clobbered.
bi_tail:
        asl a
        asl a
        tax
        lda f:pl_tab,x
        sta f:tc_fn
        lda f:pl_tab+2,x
        sta f:tc_fn+2
        rts

op_return:
        jsr vm_pop_t0
        dec vm_depth
        ldy #FR_PREV
        lda [vm_fp],y
        tax
        iny
        iny
        lda [vm_fp],y
        bne @resume
        lda vm_s0               ; the base frame: leave the VM
        tcs
        rts
@resume:
        sta vm_fp+2
        stx vm_fp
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
        ldy #FR_KIND            ; a dunder's caller: its kind delivers it
        lda [vm_fp],y
        bne @kind
        lda t0
        sta r0
        lda t0+2
        sta r0+2
        jsr vm_push_r0
        jmp vm_next
@kind:  jsl dn_ret_l            ; (classes.s: t0 the value; carry set: a
        bcs @push               ; dunder's frame next, dunders.s)
        jmp vm_next
@push:  jmp vm_push

op_print_expr:                  ; the REPL's echo: repr, unless None
        lda #OP_PRINT_EXPR+1    ; (restartable: built whole first; an
        ldx #$0000              ; instance's __repr__ redirects it, U9)
        jsr rs_set
        jsr vm_pop_t0
        lda t0+2
        bne @show
        lda t0
        cmp #C_NONE
        beq @x
@show:  jsr ts_print_whole_repr
        lda #10
        jsr ts_putc
@x:     jsr rs_clear
        jmp vm_next1

; u16: the code object's constant (MF_INDEX), and MF_DEFAULTS /
; MF_KWDEFAULTS when its defaults' tuples are on the stack (in that
; order; they stay there, roots, until the function holds them).
op_make_function:
        lda #FN_SIZE            ; a function: header, code object, its
        ldx #TY_FUNC            ; attributes (none yet), its defaults
        jsr ts_alloc
        lda #$0000
        ldy #FN_ATTRS
@z:     sta [p0],y
        iny
        iny
        cpy #FN_SIZE
        bcc @z
        ldy #1
        lda [vm_ip],y
        pha                     ; (MF_*)
        and #MF_INDEX
        asl a
        asl a
        tay
        lda [vm_k],y
        sta t0
        iny
        iny
        lda [vm_k],y
        ldy #FN_CODE+2
        sta [p0],y
        dey
        dey
        lda t0
        sta [p0],y
        pla
        bit #MF_KWDEFAULTS
        beq @nk
        pha
        ldy #FN_KWDEFAULTS
        jsr mf_pop
        pla
@nk:    bit #MF_DEFAULTS
        beq @nd
        ldy #FN_DEFAULTS
        jsr mf_pop
@nd:    jsr mf_closure          ; (calls.s)
        lda p0
        sta r0
        lda p0+2
        sta r0+2
        jmp vm_push_r0_3
; The top of the stack into the function p0's field Y, popped.
; Entry A16 I16; exit A16 I16. A, Y clobbered.
mf_pop: phy
        jsr vm_pop_t0
        ply
        lda t0
        sta [p0],y
        iny
        iny
        lda t0+2
        sta [p0],y
        rts

; [x] -> [iter(x)]
op_get_iter:
        jsr vm_peek_t0          ; (x stays a root until its iterator replaces it)
        jsr ts_type             ; an instance: its __iter__'s frame (U10:
        jsr ty_inst             ; dunders.s; carry clear: none to run)
        bne @n
        jsl dn_getiter_l
        bcc @n0
        jmp vm_push
@n0:    jsr vm_peek_t0
@n:     jsr ts_iter
        jsr vm_drop
        jmp vm_push_r0_1

; [it] -> [it next(it)], or [] and a jump when it is done.
op_for_iter:
        jsr vm_peek_t0
        jsr ts_next
        bcc @nov
        jmp vm_push_r0_3
@nov:   bne @frame
        jsr vm_drop             ; done
        jmp op_jump
@frame: ldy #4                  ; a generator: its frame runs (gens.s); an
        lda [t0],y              ; instance iterator: its __next__'s (U10)
        cmp #IT_INST
        bne @gen
        lda #FRK_NEXT
        jsl dn_fornext_l
        jmp vm_push
@gen:   jmp gen_for

; [a b ... n] -> [[a, b, ... n]]; the items stay roots until then.
op_build_list:
        jsr vm_items            ; A = the count
        jsr ls_new              ; p0 = a list with room for them all
        jsr vm_items
        sta t2
        ldy #8                  ; p2 = its cells
        lda [p0],y
        clc
        adc #4
        sta p2
        iny
        iny
        lda [p0],y
        sta p2+2
        ldy #4
        lda t2
        sta [p0],y
        bra vm_build

; [a b ... n] -> [(a, b, ... n)]
op_build_tuple:
        jsr vm_items
        sta t2
        jsr tp_new
        lda p0
        clc
        adc #8
        sta p2
        lda p0+2
        sta p2+2
; Move t2 cells from the top of the stack to [p2], and push p0 instead.
vm_build:
        lda t2
        asl a
        asl a
        sta t3                  ; bytes
        lda vm_sp
        sec
        sbc t3
        sta vm_sp               ; (the cells are still there to copy)
        sta p1
        lda vm_sp+2
        sta p1+2
        ldy #$0000
@c:     cpy t3
        beq @x
        lda [p1],y
        sta [p2],y
        iny
        iny
        bra @c
@x:     jsr p0_r0
        jmp vm_push_r0_3

; A = the u16 operand.
; Entry A16 I16; exit A16 I16. Y clobbered.
vm_items:
        ldy #1
        lda [vm_ip],y
        rts

; [x i] -> [x[i]]
op_subscr:
        jsr vm_peek2
        jsr vm_hrec             ; (a dict: restartable, U14)
        jsr ts_subscr
        jsr rs_clear
        jsr vm_drop
        jsr vm_drop
        jmp vm_push_r0_1

; [v x i] -> [], x[i] = v
op_store_subscr:
        lda vm_sp               ; t2 = v (they stay roots until done)
        sec
        sbc #12
        sta p2
        lda vm_sp+2
        sta p2+2
        lda [p2]
        sta t2
        ldy #2
        lda [p2],y
        sta t2+2
        jsr vm_peek2
        jsr vm_hrec
        jsr ts_setitem
        jsr rs_clear
        lda vm_sp
        sec
        sbc #12
        sta vm_sp
        jmp vm_next1

; [x i] -> [], del x[i]
op_delete_subscr:
        jsr vm_peek2
        jsr vm_hrec
        jsr ts_delitem
        jsr rs_clear
        lda vm_sp
        sec
        sbc #8
        sta vm_sp
        jmp vm_next1

; A subscript op on a dict (t0) notes its restart record: an instance's
; __hash__ or __eq__ met in it runs the op as the prelude's <hop> (U14,
; dunders.s dn_redirect). Anything else records nothing (it may change
; the container before it could need a frame: a list's slice).
; Entry A16 I16; exit A16 I16. A, X, Y clobbered; t0, t1 kept.
vm_hrec:
        lda t0+2
        beq @x
        lda t0
        bit #$0003
        bne @x
        lda [t0]
        and #$00FF
        cmp #TY_DICT
        bne @x
        lda [vm_ip]             ; (the opcode + 1)
        and #$00FF
        inc a
        ldx #$0000
        jmp rs_set
        .assert OP_STORE_SUBSCR = OP_SUBSCR + 1 && OP_DELETE_SUBSCR = OP_SUBSCR + 3, "vm_hrec's records: OP_SUBSCR+1, OP_STORE_SUBSCR+1, OP_DELETE_SUBSCR+1"
@x:     rts

; del NAME, a local: UnboundLocalError unless bound.
op_delete_fast:
        ldy #1
        lda [vm_ip],y
        asl a
        asl a
        adc #FR_LOCALS
        tay
        lda [vm_fp],y
        iny
        iny
        ora [vm_fp],y
        bne @del
        jmp op_load_fast        ; (it raises, naming the local)
@del:   lda #$0000
        sta [vm_fp],y
        dey
        dey
        sta [vm_fp],y
        jmp vm_next3

; [x] -> [x[n-1] ... x[0]], exactly n items (u16 n).
op_unpack_sequence:
        jsr vm_peek_t0          ; (x stays a root meanwhile)
        jsr gen_t0              ; a generator: <unpack>(it, n), then this
        bcc @ng                 ; again on the list (gens.s)
        ldy #1
        lda [vm_ip],y
        asl a
        ora #$0001
        sta r0
        stz r0+2
        jsr vm_push_r0
        lda #FRK_REDO3          ; (UNPACK_SEQUENCE: 3, #42)
        sta f:fr_knext
        lda #PL_UNPACK
        ldx #2
        jmp gen_opcall          ; (2 spare cells: n, the function)
@ng:    jsr vm_peek_t0
        ldy #1
        lda [vm_ip],y
        jsr ts_unpack
        jmp vm_next3

; [a b] -> [slice(a, b, None)], [a b c] -> [slice(a, b, c)] (u8 2 or 3).
; The parts stay roots until the slice replaces them.
op_build_slice:
        lda #16
        ldx #TY_SLICE
        jsr ts_alloc
        lda #C_NONE             ; no step: None
        ldy #12
        sta [p0],y
        lda #$0000
        ldy #14
        sta [p0],y
        ldy #1
        lda [vm_ip],y
        and #$00FF
        asl a
        asl a
        sta t3                  ; the parts, in bytes
        lda vm_sp
        sec
        sbc t3
        sta vm_sp
        sta p1
        lda vm_sp+2
        sta p1+2
        ldy #$0000
@c:     cpy t3
        beq @x
        lda [p1],y
        iny
        iny
        iny
        iny
        sta [p0],y
        dey
        dey
        lda [p1],y
        iny
        iny
        iny
        iny
        sta [p0],y
        dey
        dey
        bra @c
@x:     jsr p0_r0
        jmp vm_push_r0_2

; [x] -> [x[-1] .. x[-after], list of the rest, x[before-1] .. x[0]]
; (u16 before | after << 8): a, *b, c = x.
op_unpack_ex:
        jsr vm_peek_t0          ; (x stays a root meanwhile)
        jsr gen_t0              ; a generator: <list>(it), then this again
        bcc @ng
        lda #FRK_REDO3          ; (UNPACK_EX: 3, #42)
        sta f:fr_knext
        lda #PL_LIST
        ldx #1
        jmp gen_opcall          ; (1 spare cell: the function)
@ng:    jsr vm_peek_t0
        ldy #1
        lda [vm_ip],y
        jsr ts_unpack_ex
        jmp vm_next3

; [a b] -> [a b a b]
op_dup_top_two:
        jsr vm_peek2
        lda t0
        sta r0
        lda t0+2
        sta r0+2
        jsr vm_push_r0
        lda t1
        sta r0
        lda t1+2
        sta r0+2
        jmp vm_push_r0_1

; t0, t1 = the two cells on top of the stack (left there).
; Entry A16 I16; exit A16 I16. A, Y, p2 clobbered.
vm_peek2:
        lda vm_sp
        sec
        sbc #8
        sta p2
        lda vm_sp+2
        sta p2+2
        lda [p2]
        sta t0
        ldy #2
        lda [p2],y
        sta t0+2
        iny
        iny
        lda [p2],y
        sta t1
        iny
        iny
        lda [p2],y
        sta t1+2
        rts

; Drop the top cell.
; Entry A16 I16; exit A16 I16. A clobbered.
vm_drop:
        lda vm_sp
        sec
        sbc #4
        sta vm_sp
        rts

; The pieces of calls.s's TypeErrors.
s_typeerror: .byte "TypeError: ",0
s_parens: .byte "() ",0
s_takes: .byte "takes ",0
s_posarg: .byte " positional argument",0
s_but:  .byte " but ",0
s_were: .byte " were given",0
s_was:  .byte " was given",0
s_missing: .byte "missing ",0
s_required: .byte " required positional argument",0
s_and:  .byte "and ",0

; The code a Pythia EXEC or EVAL ran is done (pythia.s): no more capture,
; and its errors are no longer its result.
op_pydone:
        lda f:pz_mode           ; a steer's run: the paused EXEC's code is
        beq @n                  ; done (pause.s)
        lda vm_fp
        cmp f:pz_bnd
        bne @n
        lda vm_fp+2
        cmp f:pz_bnd+2
        bne @n
        jml px_trap_done
@n:     lda ts_flags
        and #$FFFF-TSF_PYCAP
        sta ts_flags
        lda #$0000
        sta f:py_inexec
        jmp vm_next1

; ---- comprehensions' appends (compiled by comprehensions.s) -----------------

; [list (d cells) v] -> [list (d cells)]: append v (u8 d).
op_list_append:
        jsr cm_target
        jsr t0_p1
        jsr ls_append
        bra cm_done
; [set (d cells) v] -> [set (d cells)]: add v.
op_set_add:
        lda #OP_SET_ADD+1       ; (an instance's __hash__: <hmap>, U14b)
        ldx #$0000
        jsr rs_set
        jsr cm_target
        lda t0
        sta t3
        lda t0+2
        sta t3+2
        lda t1
        sta t0
        lda t1+2
        sta t0+2
        jsr ht_add
        bra cm_done
; [dict (d cells) k v] -> [dict (d cells)]: d[k] = v.
op_map_add:
        lda #OP_MAP_ADD+1       ; (an instance's __hash__: <hmap>, U14b)
        ldx #$0000
        jsr rs_set
        lda vm_sp               ; t0 = k, t1 = v
        sec
        sbc #8
        sta p2
        lda vm_sp+2
        sta p2+2
        lda [p2]
        sta t0
        ldy #2
        lda [p2],y
        sta t0+2
        iny
        iny
        lda [p2],y
        sta t1
        iny
        iny
        lda [p2],y
        sta t1+2
        ldy #1                  ; t3 = the dict, d cells under them
        lda [vm_ip],y
        and #$00FF
        inc a
        inc a
        jsr cm_cell
        sta t3
        stx t3+2
        jsr ht_add
        jsr vm_drop
cm_done:
        jsr rs_clear
        jsr vm_drop             ; (the value: a root until here)
        jmp vm_next2

; t0 = the container d cells under the top, t1 = the top (left there).
; Entry A16 I16; exit A16 I16. A, X, Y, p2 clobbered.
cm_target:
        jsr vm_peek_t0
        lda t0
        sta t1
        lda t0+2
        sta t1+2
        ldy #1
        lda [vm_ip],y
        and #$00FF
        inc a
        jsr cm_cell
        sta t0
        stx t0+2
        rts

; A, X = the cell A + 1 cells below the top of the VM stack (low, high).
; Entry A16 I16; exit A16 I16. Y, p2 clobbered.
cm_cell:
        inc a
        asl a
        asl a
        eor #$FFFF
        sec
        adc vm_sp
        sta p2
        lda vm_sp+2
        sta p2+2
        ldy #2
        lda [p2],y
        tax
        lda [p2]
        rts
