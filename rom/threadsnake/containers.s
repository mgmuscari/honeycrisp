; =====================================================================
; Containers and iteration.
;
; Every for loop steps an iterator object (TY_ITER): a kind (IT_*) and
; three cells, a, b and c, whose meaning the kind gives. GET_ITER makes
; one (ts_iter), FOR_ITER asks it for the next value (ts_next). Both are
; native and never run Python code.
; =====================================================================

; Iterator kinds: ts_next's table and the type names, in this order.
IT_RANGE   = 0              ; a = the next value, b = stop, c = step
IT_N       = 1

; A = the heap type (TY_*) of t0, with p2 = t0; or $FFFF when t0 is not
; a heap object (an int, a name or an immediate).
; Entry A16 I16; exit A16 I16.
ts_type:
        lda t0+2
        beq @no
        sta p2+2
        lda t0
        sta p2
        and #$0003
        bne @no
        lda [p2]
        and #$00FF
        rts
@no:    lda #$FFFF
        rts

; r0 = p0.
; Entry A16 I16; exit A16 I16. A clobbered.
p0_r0:  lda p0
        sta r0
        lda p0+2
        sta r0+2
        rts

; m0 = len(t0) (32 bits), carry set; carry clear when t0 has no len().
; Entry A16 I16; exit A16 I16. A, X, Y, p2, m1, mp clobbered (t0 kept).
ts_len:
        jsr ts_type
        cmp #TY_STR
        bne @nstr
        ldy #4
        lda [p2],y
        sta m0
        stz m0+2
        sec
        rts
@nstr:  cmp #TY_RANGE
        bne @no
        jmp rg_len
@no:    clc
        rts

; ---- iterators ----------------------------------------------------------

; r0 = an iterator over t0; TypeError when t0 is not iterable.
; Entry A16 I16; exit A16 I16. A, X, Y, p0, p2 clobbered (t0 kept).
ts_iter:
        jsr ts_type
        cmp #TY_ITER
        beq @self
        cmp #TY_RANGE
        beq @range
        lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        ldx #e_notiter & $FFFF
        jmp ts_raise
@self:  lda t0
        sta r0
        lda t0+2
        sta r0+2
        rts
@range: lda #IT_RANGE           ; a, b, c = start, stop, step
        jsr it_new
        jsr ts_type
        ldy #4
@cp:    lda [p2],y              ; the range's +4..+15 to the iterator's +8..+19
        pha
        tya
        clc
        adc #4
        tay
        pla
        sta [p0],y
        tya
        sec
        sbc #2
        tay
        cpy #16
        bne @cp
        jmp p0_r0

; p0 = a new iterator of kind A, its cells cleared.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
it_new: pha
        lda #20
        ldx #TY_ITER
        jsr ts_alloc
        pla
        ldy #4
        sta [p0],y
        lda #$0000
        ldy #6
@c:     sta [p0],y
        iny
        iny
        cpy #20
        bne @c
        rts

; The next value from the iterator t0: carry set and r0 = it, or carry
; clear when there are no more.
; Entry A16 I16; exit A16 I16. A, X, Y, t1, p2 clobbered (t0 kept).
ts_next:
        lda t0
        sta p2
        lda t0+2
        sta p2+2
        ldy #4
        lda [p2],y
        asl a
        tax
        jmp (it_next,x)
it_next: .word nx_range & $FFFF
        .assert * - it_next = IT_N * 2, "an iterator kind without a next"

; range: a is the value, until it reaches stop (from either side).
nx_range:
        ldy #8                  ; r0 = a
        lda [p2],y
        sta r0
        iny
        iny
        lda [p2],y
        sta r0+2
        ldy #18                 ; counting up or down?
        lda [p2],y
        bmi @down
        ldy #12                 ; up: done when a >= stop
        lda r0
        cmp [p2],y
        iny
        iny
        lda r0+2
        sbc [p2],y
        bvc @v1
        eor #$8000
@v1:    bpl @done
        bra @step
@down:  ldy #12                 ; down: done when stop >= a
        lda [p2],y
        cmp r0
        iny
        iny
        lda [p2],y
        sbc r0+2
        bvc @v2
        eor #$8000
@v2:    bpl @done
@step:  ldy #16                 ; a += step (as cells: a + step - 1)
        lda [p2],y
        and #$FFFE
        clc
        ldy #8
        adc [p2],y
        sta t1
        ldy #18
        lda [p2],y
        ldy #10
        adc [p2],y
        bvs @last               ; past 31 bits: this value is the last
        sta [p2],y
        lda t1
        ldy #8
        sta [p2],y
        sec
        rts
@last:  ldy #12                 ; a = stop: done next time
        lda [p2],y
        ldy #8
        sta [p2],y
        ldy #14
        lda [p2],y
        ldy #10
        sta [p2],y
        sec
        rts
@done:  clc
        rts

it_names: .word ty_rangeit & $FFFF
ty_rangeit: .byte "range_iterator",0

; ---- range ----------------------------------------------------------------

; range(stop), range(start, stop[, step]): ints (or bools).
bi_range:
        lda bi_argc
        bne @some
        ldx #e_range0 & $FFFF
        jmp ts_raise
@some:  cmp #4
        bcc @ok
        sta err_n
        ldx #e_range4 & $FFFF
        jmp ts_raise
@ok:    lda #16
        ldx #TY_RANGE
        jsr ts_alloc            ; (the arguments are roots on the stack)
        lda #$0001              ; start 0, step 1
        ldy #4
        sta [p0],y
        lda #$0003
        ldy #12
        sta [p0],y
        lda #$0000
        ldy #6
        sta [p0],y
        ldy #14
        sta [p0],y
        lda bi_argc
        cmp #1
        bne @two
        ldy #0                  ; range(stop)
        ldx #8
        jsr rg_arg
        bra @check
@two:   ldy #0
        ldx #4
        jsr rg_arg
        ldy #4
        ldx #8
        jsr rg_arg
        lda bi_argc
        cmp #3
        bne @check
        ldy #8
        ldx #12
        jsr rg_arg
@check: ldy #14                 ; step 0?
        lda [p0],y
        bne @fine
        ldy #12
        lda [p0],y
        cmp #$0001
        bne @fine
        ldx #e_rangestep & $FFFF
        jmp ts_raise
@fine:  jmp p0_r0

; The argument at [bi_args]+Y, an int, to the range p0 at +X.
; Entry A16 I16; exit A16 I16. A, X, Y, m0 clobbered.
rg_arg: phx
        lda [bi_args],y
        sta t0
        iny
        iny
        lda [bi_args],y
        sta t0+2
        jsr bi_int              ; TypeError unless an int; a bool becomes one
        ply
        lda t0
        sta [p0],y
        iny
        iny
        lda t0+2
        sta [p0],y
        rts

; m0 = the length of the range at p2; carry set.
; Entry A16 I16; exit A16 I16. A, X, Y, m1, mp clobbered.
rg_len:
        ldy #14                 ; counting up or down?
        lda [p2],y
        bmi @neg
        ldy #12                 ; up: m1 = step, m0 = stop - start (cells)
        lda [p2],y
        sta m1
        ldy #14
        lda [p2],y
        sta m1+2
        ldy #8
        lda [p2],y
        ldy #4
        sec
        sbc [p2],y
        sta m0
        ldy #10
        lda [p2],y
        ldy #6
        sbc [p2],y
        sta m0+2
        bra @div
@neg:   ldy #12                 ; down: m1 = -step, m0 = start - stop
        lda #$0002
        sec
        sbc [p2],y
        sta m1
        ldy #14
        lda #$0000
        sbc [p2],y
        sta m1+2
        ldy #4
        lda [p2],y
        ldy #8
        sec
        sbc [p2],y
        sta m0
        ldy #6
        lda [p2],y
        ldy #10
        sbc [p2],y
        sta m0+2
@div:   bvc @nv                 ; m0 is twice the distance, signed, 33 bits
        bmi @pos                ; overflowed: the sign is the other way
        bra @zero
@nv:    bmi @zero
        ora m0
        beq @zero
@pos:   lsr m0+2                ; the distance, less one, over the step
        ror m0
        lda m0
        sec
        sbc #1
        sta m0
        lda m0+2
        sbc #0
        sta m0+2
        lsr m1+2
        ror m1
        jsr udiv32
        inc m0
        bne @x
        inc m0+2
@x:     sec
        rts
@zero:  stz m0
        stz m0+2
        sec
        rts

; Print the range at t0: range(start, stop) or range(start, stop, step).
; Entry A16 I16; exit A16 I16. A, X, Y, p2 clobbered (t0 kept).
rg_print:
        lda t0+2
        pha
        lda t0
        pha
        ldx #s_range & $FFFF
        jsr ts_puts
        ldy #4
        jsr @cell
        ldx #s_comma & $FFFF
        jsr ts_puts
        ldy #8
        jsr @cell
        lda 1,s
        sta p2
        lda 3,s
        sta p2+2
        ldy #14                 ; a step of 1 is not shown
        lda [p2],y
        bne @step
        ldy #12
        lda [p2],y
        cmp #$0003
        beq @end
@step:  ldx #s_comma & $FFFF
        jsr ts_puts
        ldy #12
        jsr @cell
@end:   pla
        sta t0
        pla
        sta t0+2
        lda #')'
        jmp ts_putc
@cell:  lda 3,s                 ; print the cell at Y in the range
        sta p2
        lda 5,s
        sta p2+2
        lda [p2],y
        tax
        iny
        iny
        lda [p2],y
        sta t0+2
        stx t0
        jmp int_print

s_range: .byte "range(",0
s_comma: .byte ", ",0
e_notiter: .byte "TypeError: '",2,"' object is not iterable",0
e_range0: .byte "TypeError: range expected at least 1 argument, got 0",0
e_range4: .byte "TypeError: range expected at most 3 arguments, got ",5,0
e_rangestep: .byte "ValueError: range() arg 3 must not be zero",0
