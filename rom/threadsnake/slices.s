; =====================================================================
; Slices: x[a:b:c] of lists, tuples, strs and ranges, and assigning to
; and deleting slices of a list. A slice object (TY_SLICE) holds the
; three cells as given; sl_indices turns them into CPython's indices for
; a length (PySlice_AdjustIndices), in bank 3's sl_* (32 bits each).
; =====================================================================

; Carry set when t1 is a slice object.
; Entry A16 I16; exit A16 I16. A clobbered.
is_slice:
        lda t1
        and #$0003
        bne @no                 ; an int or a name
        lda t1+2
        beq @no                 ; an immediate
        lda [t1]
        and #$00FF
        cmp #TY_SLICE
        bne @no
        sec
        rts
@no:    clc
        rts

; The cell at +Y of the slice t1: carry set when it is None, else carry
; clear and m0 = it as a 32-bit int (a bool counts); TypeError otherwise.
; Entry A16 I16; exit A16 I16. A, X clobbered (Y kept).
sl_cell:
        lda [t1],y
        sta m0
        iny
        iny
        lda [t1],y
        sta m0+2
        dey
        dey
        lda m0+2
        bne @int
        lda m0
        cmp #C_NONE
        beq @none
        cmp #C_FALSE
        beq @false
        cmp #C_TRUE
        beq @true
@int:   lda m0
        lsr a
        bcc @bad
        lda m0+2                ; untagged: shifted right, with the sign
        cmp #$8000
        ror a
        sta m0+2
        ror m0
        clc
        rts
@none:  sec
        rts
@false: stz m0
        clc
        rts
@true:  lda #$0001
        sta m0
        clc
        rts
@bad:   ldx #e_sliceidx & $FFFF
        jmp ts_raise

; The slice t1 over sl_len items: sl_step (None: 1; ValueError for 0),
; sl_start and sl_stop (None: the ends, by the step's sign; negative:
; from the end; clamped), and sl_n, how many items it takes.
; Entry A16 I16; exit A16 I16. A, X, Y, m0, m1, mp clobbered.
sl_indices:
        ldy #12
        jsr sl_cell
        bcc @st
        lda #$0001
        sta m0
        stz m0+2
@st:    lda m0
        ora m0+2
        bne @nz
        ldx #e_slicestep & $FFFF
        jmp ts_raise
@nz:    lda m0
        sta f:sl_step
        lda m0+2
        sta f:sl_step+2
        ldy #4                  ; start
        jsr sl_cell
        bcs @sdef
        jsr sl_adjust
        bra @sset
@sdef:  stz m0                  ; counting up: 0
        stz m0+2
        lda f:sl_step+2
        bpl @sset
        jsr sl_last             ; down: the last
@sset:  lda m0
        sta f:sl_start
        lda m0+2
        sta f:sl_start+2
        ldy #8                  ; stop
        jsr sl_cell
        bcs @tdef
        jsr sl_adjust
        bra @tset
@tdef:  lda f:sl_len            ; counting up: the length
        sta m0
        lda f:sl_len+2
        sta m0+2
        lda f:sl_step+2
        bpl @tset
        lda #$FFFF              ; down: -1, before the first
        sta m0
        sta m0+2
@tset:  lda m0
        sta f:sl_stop
        lda m0+2
        sta f:sl_stop+2
        lda f:sl_step+2         ; how many: up, (stop - start - 1) // step + 1
        bmi @down
        lda f:sl_stop
        sec
        sbc f:sl_start
        sta m0
        lda f:sl_stop+2
        sbc f:sl_start+2
        sta m0+2
        lda f:sl_step
        sta m1
        lda f:sl_step+2
        sta m1+2
        bra @count
@down:  lda f:sl_start          ; down, (start - stop - 1) // -step + 1
        sec
        sbc f:sl_stop
        sta m0
        lda f:sl_start+2
        sbc f:sl_stop+2
        sta m0+2
        lda #$0000
        sec
        sbc f:sl_step
        sta m1
        lda #$0000
        sbc f:sl_step+2
        sta m1+2
@count: lda m0+2                ; none when the distance is not positive
        bmi @none
        ora m0
        beq @none
        lda m0
        bne @dec
        dec m0+2
@dec:   dec m0
        jsr udiv32
        inc m0
        bne @set
        inc m0+2
        bra @set
@none:  stz m0
        stz m0+2
@set:   lda m0
        sta f:sl_n
        lda m0+2
        sta f:sl_n+2
        rts

; m0 = sl_len - 1.
; Entry A16 I16; exit A16 I16. A clobbered.
sl_last:
        lda f:sl_len
        sec
        sbc #1
        sta m0
        lda f:sl_len+2
        sbc #0
        sta m0+2
        rts

; Clamp the index m0 (signed) to sl_len, as a slice's start or stop: a
; negative one counts from the end; then below the start it is 0 (-1
; counting down), past the end the length (the last, counting down).
; Entry A16 I16; exit A16 I16. A clobbered.
sl_adjust:
        lda m0+2
        bpl @pos
        lda m0                  ; from the end
        clc
        adc f:sl_len
        sta m0
        lda m0+2
        adc f:sl_len+2
        sta m0+2
        bpl @x
        lda f:sl_step+2         ; still before the first
        bmi @m1
        stz m0
        stz m0+2
        rts
@m1:    lda #$FFFF
        sta m0
        sta m0+2
        rts
@pos:   lda m0                  ; past the end?
        cmp f:sl_len
        lda m0+2
        sbc f:sl_len+2
        bcc @x
        lda f:sl_len
        sta m0
        lda f:sl_len+2
        sta m0+2
        lda f:sl_step+2
        bpl @x
        jmp sl_last
@x:     rts

; sl_len = A (a length below 65536).
; Entry A16 I16; exit A16 I16. A clobbered.
sl_len16:
        sta f:sl_len
        lda #$0000
        sta f:sl_len+2
        rts

; r0 = t0[t1] for a list, tuple or str t0 and a slice t1: a new one of
; the same type. restartable: it builds a new object.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
sq_slice:
        jsr ts_type
        pha                     ; the type
        cmp #TY_STR
        bne @cells
        ldy #4
        lda [p2],y
        bra @len
@cells: jsr sq_cells
@len:   jsr sl_len16
        jsr sl_indices
        pla
        cmp #TY_STR
        bne @nstr
        brl @str
@nstr:  cmp #TY_TUPLE
        beq @tuple
        lda f:sl_n              ; a list, its length set
        jsr ls_new
        ldy #4
        lda f:sl_n
        sta [p0],y
        ldy #8
        lda [p0],y
        clc
        adc #4
        sta p1
        iny
        iny
        lda [p0],y
        sta p1+2
        bra @fill
@tuple: lda f:sl_n
        jsr tp_new
        lda p0
        clc
        adc #8
        sta p1
        lda p0+2
        sta p1+2
@fill:  jsr ts_type             ; p2 = the items
        jsr sq_cells
        stz mp                  ; where the next goes (bytes)
        lda f:sl_start
        sta m0                  ; the next item's index
        lda f:sl_n
        sta m1                  ; how many are left
@c:     lda m1
        beq @done
        dec m1
        lda m0
        asl a
        asl a
        tay
        lda [p2],y
        tax
        iny
        iny
        lda [p2],y
        ldy mp
        iny
        iny
        sta [p1],y
        dey
        dey
        txa
        sta [p1],y
        tya
        clc
        adc #4
        sta mp
        lda m0                  ; (16 bits are enough: every index taken
        clc                     ; is below the length)
        adc f:sl_step
        sta m0
        bra @c
@done:  jmp p0_r0
@str:   lda f:sl_n
        jsr str_new
        lda p0
        clc
        adc #6
        sta p1
        lda p0+2
        sta p1+2
        lda t0
        clc
        adc #6
        sta p2
        lda t0+2
        sta p2+2
        stz mp
        lda f:sl_start
        sta m0
        lda f:sl_n
        sta m1
@sc:    lda m1
        beq @done
        dec m1
        and #$00FF
        bne @nopoll
        jsr vm_poll             ; (a long str: Ctrl-C every 256)
@nopoll:
        ldy m0
        M8
        lda [p2],y
        ldy mp
        sta [p1],y
        M16
        inc mp
        lda m0
        clc
        adc f:sl_step
        sta m0
        bra @sc

; r0 = the range err_a sliced by t1: a range, as CPython makes it
; (start + i * step for the slice's start and stop, step * its step).
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
rg_slice:
        jsr ts_type
        jsr rg_len
        lda m0
        sta f:sl_len
        lda m0+2
        sta f:sl_len+2
        jsr sl_indices
        lda f:sl_start
        sta m0
        lda f:sl_start+2
        sta m0+2
        jsr rg_at
        lda r0
        sta f:sl_start
        lda r0+2
        sta f:sl_start+2
        lda f:sl_stop
        sta m0
        lda f:sl_stop+2
        sta m0+2
        jsr rg_at
        lda r0
        sta f:sl_stop
        lda r0+2
        sta f:sl_stop+2
        lda f:sl_step           ; the step: the range's times the slice's
        sta m0
        lda f:sl_step+2
        sta m0+2
        jsr int_tag
        jsr rg_t1_step
        lda r0
        sta t0
        lda r0+2
        sta t0+2
        jsr int_mul
        lda r0
        sta f:sl_step
        lda r0+2
        sta f:sl_step+2
        lda #16
        ldx #TY_RANGE
        jsr ts_alloc
        ldy #4
        lda f:sl_start
        sta [p0],y
        iny
        iny
        lda f:sl_start+2
        sta [p0],y
        iny
        iny
        lda f:sl_stop
        sta [p0],y
        iny
        iny
        lda f:sl_stop+2
        sta [p0],y
        iny
        iny
        lda f:sl_step
        sta [p0],y
        iny
        iny
        lda f:sl_step+2
        sta [p0],y
        jmp p0_r0

; r0 = the range err_a's start + m0 * its step (an int cell).
; Entry A16 I16; exit A16 I16. A, X, Y, t0, t1, m0, m1, mp clobbered.
rg_at:  jsr int_tag
        lda r0
        sta t0
        lda r0+2
        sta t0+2
        jsr rg_t1_step
        jsr int_mul
        lda r0
        sta t0
        lda r0+2
        sta t0+2
        lda err_a
        sta p2
        lda err_a+2
        sta p2+2
        ldy #4
        lda [p2],y
        sta t1
        iny
        iny
        lda [p2],y
        sta t1+2
        jmp int_add

; t1 = the step of the range err_a.
; Entry A16 I16; exit A16 I16. A, Y, p2 clobbered.
rg_t1_step:
        lda err_a
        sta p2
        lda err_a+2
        sta p2+2
        ldy #12
        lda [p2],y
        sta t1
        iny
        iny
        lda [p2],y
        sta t1+2
        rts

; t0, t1, t2 = x, the slice, the value of STORE_SUBSCR, from the VM stack
; ([v x i], still there).
; Entry A16 I16; exit A16 I16. A, Y, p2 clobbered.
ss_reload:
        jsr vm_peek2
        lda vm_sp
        sec
        sbc #12
        sta p2
        lda [p2]
        sta t2
        ldy #2
        lda [p2],y
        sta t2+2
        rts

; t0[t1] = t2 for a list t0 and a slice t1: with step 1 the slice's items
; are replaced by t2's (any iterable; the list grows or shrinks), else
; each item of the slice by the one of t2 in its place (as many as it has).
; classify-at-entry: the value's items are taken first (into a new list,
; unless it is another list or tuple); then nothing can fail but a
; MemoryError, before the list changes.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
ls_setslice:
        lda t2                  ; the items: another list or tuple as it is
        sta t0
        lda t2+2
        sta t0+2
        jsr ts_type
        cmp #TY_LIST
        beq @seq
        cmp #TY_TUPLE
        bne @iter
@seq:   jsr ss_reload
        lda t2                  ; (the list itself: a copy)
        cmp t0
        bne @have
        lda t2+2
        cmp t0+2
        bne @have
        bra @copy
@iter:  lda #e_sliceiter & $FFFF ; anything else: must be iterable
        sta f:it_msg
        jsr ts_iter_m
@copy:  lda #0                  ; a new list of its items
        jsr ls_new
        jsr gc_hold
        lda p0
        sta p1
        lda p0+2
        sta p1+2
        jsr ss_reload
        lda t2
        sta t1
        lda t2+2
        sta t1+2
        jsr ls_extend
        lda p1
        sta t2
        lda p1+2
        sta t2+2
        bra @src
@have:  lda t2                  ; (held too, for one drop at the end)
        sta p0
        lda t2+2
        sta p0+2
        jsr gc_hold
@src:   lda f:gc_tmpn           ; t2 = the items (the newest hold)
        sec
        sbc #4
        tax
        lda f:gc_tmp,x
        sta t2
        lda f:gc_tmp+2,x
        sta t2+2
        jsr vm_peek2            ; t0, t1 = the list, the slice
        jsr ts_type
        jsr sq_cells
        jsr sl_len16
        jsr sl_indices
        lda t2                  ; t3 = how many items there are
        sta t0
        lda t2+2
        sta t0+2
        jsr ts_type
        jsr sq_cells
        sta t3
        jsr vm_peek2
        lda f:sl_step+2         ; step 1?
        bne @ext
        lda f:sl_step
        cmp #1
        beq @simple
@ext:   lda f:sl_n              ; extended: exactly as many
        cmp t3
        beq @each
        sta err_b
        lda t3
        sta err_n
        ldx #e_slicesize & $FFFF
        jmp ts_raise
@each:  lda f:sl_start
        sta m0                  ; the index in the list
        stz m1                  ; the item's offset in t2
@e:     lda t3
        beq @done
        dec t3
        jsr ss_cells            ; p1 = the list's cells, p2 = t2's
        ldy m1
        lda [p2],y
        tax
        iny
        iny
        lda [p2],y
        pha
        lda m0
        asl a
        asl a
        tay
        txa
        sta [p1],y
        iny
        iny
        pla
        sta [p1],y
        lda m1
        clc
        adc #4
        sta m1
        lda m0
        clc
        adc f:sl_step
        sta m0
        bra @e
@done:  jmp gc_drop
@simple:
        jsr ls_resize           ; room for t3 items at sl_start, sl_n gone
        jsr ss_cells
        lda f:sl_start          ; p1 = where they go
        asl a
        asl a
        clc
        adc p1
        sta p1
        lda t3
        asl a
        asl a
        sta t3                  ; bytes
        ldy #$0000
@cp:    cpy t3
        beq @done
        lda [p2],y
        sta [p1],y
        iny
        iny
        bra @cp

; p1 = the cells of the list t0, p2 = those of the list or tuple t2.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
ss_cells:
        jsr ts_type
        jsr sq_cells
        lda p2
        sta p1
        lda p2+2
        sta p1+2
        lda t2                  ; (ts_type's p2, for t2)
        sta p2
        lda t2+2
        sta p2+2
        lda [p2]
        and #$00FF
        jmp sq_cells

; Make the list t0 hold t3 items where it holds sl_n now, from sl_start:
; the items after them move, and it grows (MemoryError past LS_MAX, the
; list unchanged) or shrinks. The t3 new places are left to be filled.
; Entry A16 I16; exit A16 I16. A, X, Y, p0, p1, p2, m0, m1 clobbered.
ls_resize:
        ldy #4                  ; m0 = the new length
        lda [t0],y
        sec
        sbc f:sl_n
        clc
        adc t3
        sta m0
        jsr t0_p1               ; room enough?
        jsr ls_room
        cmp m0
        bcs @fits
        lda m0
        jsr ls_grow
@fits:  jsr ts_type             ; p2 = the cells
        jsr sq_cells
        sta m1                  ; the old length
        lda f:sl_start          ; the tail: from start + n to start + t3
        clc
        adc f:sl_n
        asl a
        asl a
        sta mp                  ; its first cell now (bytes)
        lda m1
        asl a
        asl a
        sta m1                  ; the end now (bytes)
        lda t3                  ; m1+2: how far it moves (bytes, signed)
        sec
        sbc f:sl_n
        beq @len
        php
        asl a
        asl a
        sta m1+2
        plp
        bmi @fwd
        ldy m1                  ; growing: from the end, moving up
@up:    cpy mp
        beq @len
        bcc @len
        dey
        dey
        lda [p2],y
        pha
        tya
        clc
        adc m1+2
        tay
        pla
        sta [p2],y
        tya
        sec
        sbc m1+2
        tay
        bra @up
@fwd:   ldy mp                  ; shrinking: from the front, moving down
@down:  cpy m1
        bcs @len
        lda [p2],y
        pha
        tya
        clc
        adc m1+2
        tay
        pla
        sta [p2],y
        tya
        sec
        sbc m1+2
        tay
        iny
        iny
        bra @down
@len:   ldy #4
        lda m0
        sta [t0],y
        rts

; del t0[t1] for a list t0 and a slice t1: the items it takes go, the
; rest close up. restartable: nothing can fail once it starts.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
ls_delslice:
        jsr ts_type
        jsr sq_cells
        jsr sl_len16
        jsr sl_indices
        lda f:sl_n
        bne @some
        rts
@some:  lda f:sl_step+2         ; counting down: the same items, counting up
        bpl @up
        lda f:sl_n
        dec a
        sta m0
        stz m0+2
        lda #$0000
        sec
        sbc f:sl_step
        sta m1
        sta f:sl_step
        lda #$0000
        sbc f:sl_step+2
        sta m1+2
        sta f:sl_step+2
        jsr umul32              ; start -= (n - 1) * step, in 16 bits
        lda f:sl_start
        sec
        sbc mp
        sta f:sl_start
@up:    jsr ts_type
        jsr sq_cells            ; p2 = the cells, A = the length
        asl a
        asl a
        sta m1                  ; the end (bytes)
        lda f:sl_start
        sta m0                  ; the next index to go
        asl a
        asl a
        tay                     ; Y: the item looked at (bytes)
        tax                     ; X: where the next kept one goes
        lda f:sl_n
        sta mp                  ; how many still to go
@l:     cpy m1
        bcs @end
        tya
        lsr a
        lsr a
        cmp m0
        bne @keep
        lda mp
        beq @keep
        dec mp                  ; this one goes
        lda m0
        clc
        adc f:sl_step
        sta m0
        iny
        iny
        iny
        iny
        bra @l
@keep:  lda [p2],y
        pha
        iny
        iny
        lda [p2],y
        phy
        txy
        iny
        iny
        sta [p2],y
        dey
        dey
        lda 3,s
        sta [p2],y
        ply
        pla
        iny
        iny
        inx
        inx
        inx
        inx
        bra @l
@end:   ldy #4                  ; the length: n fewer
        lda [t0],y
        sec
        sbc f:sl_n
        sta [t0],y
        rts

; Print the slice t0: slice(start, stop, step), each as its repr.
; Entry A16 I16; exit A16 I16. A, X, Y, p2, m0 clobbered (t0 kept).
sl_print:
        lda t0+2
        pha
        lda t0
        pha
        ldx #s_slice & $FFFF
        jsr ts_puts
        ldy #4
        jsr @cell
        ldx #s_comma & $FFFF
        jsr ts_puts
        ldy #8
        jsr @cell
        ldx #s_comma & $FFFF
        jsr ts_puts
        ldy #12
        jsr @cell
        pla
        sta t0
        pla
        sta t0+2
        lda #')'
        jmp ts_putc
@cell:  lda 3,s                 ; print the repr of the cell at Y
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
        jmp ts_print_repr

; slice(stop), slice(start, stop[, step]): a slice object.
bi_slice:
        lda bi_argc
        bne @some
        ldx #e_slice0 & $FFFF
        jmp ts_raise
@some:  cmp #4
        bcc @ok
        sta err_n
        ldx #e_slice4 & $FFFF
        jmp ts_raise
@ok:    lda #16
        ldx #TY_SLICE
        jsr ts_alloc            ; (the arguments are roots on the stack)
        ldy #4                  ; all None
@none:  lda #C_NONE
        sta [p0],y
        iny
        iny
        lda #$0000
        sta [p0],y
        iny
        iny
        cpy #16
        bne @none
        ldy #$0000              ; the arguments: to +8 for one, else +4 on
        ldx #8
        lda bi_argc
        cmp #1
        beq @c
        ldx #4
        asl a
        asl a
        sta t3                  ; their bytes
@c:     lda [bi_args],y
        pha
        iny
        iny
        lda [bi_args],y
        phy
        txy
        iny
        iny
        sta [p0],y
        dey
        dey
        lda 3,s
        sta [p0],y
        ply
        pla
        iny
        iny
        inx
        inx
        inx
        inx
        lda bi_argc
        cmp #1
        beq @x
        cpy t3
        bne @c
@x:     jmp p0_r0

s_slice: .byte "slice(",0
e_slice0: .byte "TypeError: slice expected at least 1 argument, got 0",0
e_slice4: .byte "TypeError: slice expected at most 3 arguments, got ",5,0
e_sliceidx: .byte "TypeError: slice indices must be integers or None or have an __index__ method",0
e_slicestep: .byte "ValueError: slice step cannot be zero",0
e_sliceiter: .byte "TypeError: must assign iterable to extended slice",0
e_slicesize: .byte "ValueError: attempt to assign sequence of size ",5," to extended slice of size ",6,0
