; =====================================================================
; Containers and iteration.
;
; Every for loop steps an iterator object (TY_ITER): a kind (IT_*) and
; three cells, a, b and c, whose meaning the kind gives. GET_ITER makes
; one (ts_iter), FOR_ITER asks it for the next value (ts_next). Both are
; native and never run Python code.
;
; Choke points: element equality (ts_eq), ordering (ts_cmp), hashing
; (ts_hash), element repr (ts_print_repr) and the next item (ts_next)
; each go through one routine, and each has an exit for "this needs a
; Python frame" (an instance's __eq__, a generator's next step) that no
; T1 type takes. ts_next returns that as its third outcome; the others
; leave through ts_frame_needed. So that the native code asking can be
; abandoned there and run again once the frame has returned, every
; native loop over elements is commented one of:
;   restartable       -- changes nothing visible before it finishes
;   classify-at-entry -- decides at its start whether it can finish
;                        natively, before it changes anything
; =====================================================================

; A Python frame is needed to go on: the native work is abandoned and
; the operation in the restart record runs again from the instruction's
; start (rs_ip; op_call has moved vm_ip 2 past it before a builtin runs)
; in bytecode, a prelude function (dunders.s dn_redirect, #5.1: U9's
; str(), repr(), print and the REPL's echo; the rest U12's): running the
; same native code again would only come back here. With no record (a
; classify-at-entry operation) it is a SystemError.
; Never returns.
ts_frame_needed:
        lda f:rs_op
        beq @none
        jml dn_redirect         ; (dunders.s: the op again, in bytecode; or
@none:  ldx #e_frame0 & $FFFF   ; e_frame there)
        jmp ts_raise            ; (it abandons the native work)

; Note a restartable operation in the restart record, before its first
; choke-point call: A = which (opcode + 1, or RS_CALL + builtin index),
; X = how far vm_ip has moved past the opcode (2 for a call). The one
; that recorded clears it when it is done (rs_clear).
; Entry A16 I16; exit A16 I16. A clobbered.
rs_set: sta f:rs_op
        phx
        lda vm_ip
        sec
        sbc vm_co
        sec
        sbc 1,s
        sta f:rs_ip
        plx
        lda vm_sp
        sec
        sbc vm_fp
        sta f:rs_sp
        rts
; Entry A16 I16; exit A16 I16. A clobbered.
rs_clear:
        lda #$0000
        sta f:rs_op
        rts

; Iterator kinds: ts_next's table and the type names, in this order.
IT_RANGE   = 0              ; a = the next value, b = stop, c = step
IT_LIST    = 1              ; a = the list, b = the next index (an int)
IT_TUPLE   = 2              ; a = the tuple, b = the next index
IT_STR     = 3              ; a = the str, b = the next index
IT_DICT    = 4              ; a = the dict, b = the next entry, c = its size then
IT_SET     = 5              ; a = the set, b = the next slot, c = its size then
IT_DVALUES = 6              ; as IT_DICT, giving the values
IT_DITEMS  = 7              ; as IT_DICT, giving (key, value) tuples
IT_ENUM    = 8              ; iters.s: a = the inner one, b = the count, d = not native
IT_ZIP     = 9              ; a = a tuple of the inner ones, b = strict, d = not native
IT_REVSEQ  = 10             ; a = the tuple or str, b = the next index + 1
IT_REVLIST = 11             ; a = the list, b = the next index + 1
IT_RDICT   = 12             ; a = the dict, b = the next entry + 1, c = its size then
IT_RDVALUES = 13            ; as IT_RDICT, giving the values
IT_RDITEMS = 14             ; as IT_RDICT, giving (key, value) tuples
IT_GEN     = 15             ; a generator (TY_GEN, gens.s): a = its frame
                            ; (0: finished), b = the next running one, c =
                            ; its code, d = next()'s default while resumed
IT_INST    = 16             ; GET_ITER's for an instance iterator (U10): a = it;
                            ; its step is __next__'s frame (dunders.s)
IT_BYTES   = 17             ; a = the bytearray, b = the next index (bytearray.s)
IT_N       = 18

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
; Z set when A, ts_type's answer (p2 = t0), is TY_INST, or TY_EXC with a
; class of its own (U15): an instance, to str() and repr(); A = TY_INST
; then.
; Entry A16 I16; exit A16 I16. A, Y clobbered.
ty_inst:
        cmp #TY_EXC
        bne @t
        ldy #EX_CLASS+2
        lda [p2],y
        beq @e
        lda #TY_INST
@t:     cmp #TY_INST
        rts
@e:     lda #TY_EXC
        cmp #TY_INST
        rts

; r0 = p0.
; Entry A16 I16; exit A16 I16. A clobbered.
p0_r0:  LEAF_P0_R0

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
        bne @nrange
        jmp rg_len
@nrange:
        cmp #TY_LIST
        beq @seq
        cmp #TY_TUPLE
        beq @seq
        cmp #TY_BYTES           ; (a bytearray: +4 too)
        beq @seq
        cmp #TY_VIEW
        bne @nview
        ldy #8                  ; a dict's view: the dict's
        lda [p2],y
        tax
        ldy #10
        lda [p2],y
        sta p2+2
        stx p2
        bra @seq
@nview: cmp #TY_DICT
        bcc @no
        cmp #TY_FROZENSET+1
        bcs @no
@seq:   ldy #4                  ; a list, tuple, dict or set: +4
        lda [p2],y
        sta m0
        stz m0+2
        sec
        rts
@no:    clc
        rts

; A = the heap type of t1 (TY_*), with p2 = t1; or $FFFF (as ts_type).
; Entry A16 I16; exit A16 I16.
ts_type1:
        lda t1+2
        beq @no
        sta p2+2
        lda t1
        sta p2
        and #$0003
        bne @no
        lda [p2]
        and #$00FF
        rts
@no:    lda #$FFFF
        rts

; ---- iterators ----------------------------------------------------------

; r0 = an iterator over t0; TypeError when t0 is not iterable (ts_iter_m:
; the message in it_msg, \2 naming t0's type).
; Entry A16 I16; exit A16 I16. A, X, Y, p0, p2 clobbered (t0 kept).
ts_iter:
        lda #e_notiter & $FFFF
        sta f:it_msg
ts_iter_m:
        jsr ts_type
        cmp #TY_ITER
        beq @self0
        cmp #TY_GEN
        bne @ngen
@self0: brl @self
@ngen:  cmp #TY_RANGE
        bne @nrg
        brl @range
@nrg:   ldx #IT_LIST
        cmp #TY_LIST
        beq @seq
        ldx #IT_TUPLE
        cmp #TY_TUPLE
        beq @seq
        ldx #IT_STR
        cmp #TY_STR
        beq @seq
        ldx #IT_BYTES
        cmp #TY_BYTES
        beq @seq
        ldx #IT_DICT
        cmp #TY_DICT
        beq @ht
        ldx #IT_SET
        cmp #TY_SET
        beq @ht
        cmp #TY_FROZENSET
        beq @ht
        cmp #TY_VIEW
        bne @nview
        jmp vw_iter
@nview:
        jsr ty_inst             ; an instance with __iter__, met natively:
        bne @nit                ; a frame needed (U10)
        jsl dn_isiter_l
        bcc @nit
        jmp ts_frame_needed
@nit:   lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        lda f:it_msg
        tax
        jmp ts_raise
@ht:    txa                     ; a = the dict or set, b = 0, c and d =
        jsr it_new              ; its size
        ldy #4
        lda [t0],y
        sec
        rol a
        ldy #16
        sta [p0],y
        ldy #20
        sta [p0],y
        bra @seq1
@seq:   txa                     ; a = the sequence, b = 0
        jsr it_new
@seq1:  ldy #8
        lda t0
        sta [p0],y
        iny
        iny
        lda t0+2
        sta [p0],y
        iny
        iny
        lda #$0001
        sta [p0],y
        jmp p0_r0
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
        lda #24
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
        cpy #24
        bne @c
        rts

; The next value from the iterator t0, one of three outcomes:
;   carry set           r0 = the value
;   carry clear, A = 0  there are no more (Z set)
;   carry clear, A <> 0 a Python frame must run to get it (no T1
;                       iterator; T2's generators)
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
it_next: .word nx_range & $FFFF, nx_seq & $FFFF, nx_seq & $FFFF
        .word nx_str & $FFFF, nx_dict & $FFFF, nx_set & $FFFF
        .word nx_dict & $FFFF, nx_dict & $FFFF, nx_enum & $FFFF
        .word nx_zip & $FFFF, nx_revseq & $FFFF, nx_revlist & $FFFF
        .word nx_rdict & $FFFF, nx_rdict & $FFFF, nx_rdict & $FFFF
        .word nx_gen & $FFFF, nx_gen & $FFFF ; (IT_INST: a frame too)
        .word nx_bytes & $FFFF
        .assert * - it_next = IT_N * 2, "an iterator kind without a next"

; a bytearray: its bytes, as ints (bytearray.s).
nx_bytes:
        jsl ba_next_l
        ora #$0000              ; (Z from A: the veneer's plb took it; carry kept)
        rts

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
@done:  
; No more items: carry clear, A = 0.
nx_done:
        lda #$0000
        clc
        rts

; A = the index (b, an int below 65536) of the iterator at p2.
; Entry A16 I16; exit A16 I16. Y clobbered.
it_index:
        ldy #14
        lda [p2],y
        lsr a
        ldy #12
        lda [p2],y
        ror a
        rts

; The iterator t0's index (b) goes up by one.
; Entry A16 I16; exit A16 I16. A, Y, p2 clobbered.
it_bump:
        lda t0
        sta p2
        lda t0+2
        sta p2+2
        ldy #12
        lda [p2],y
        clc
        adc #2
        sta [p2],y
        ldy #14
        lda [p2],y
        adc #0
        sta [p2],y
        rts

; p2 = the iterator's sequence (a).
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
it_seq: ldy #8
        lda [p2],y
        tax
        ldy #10
        lda [p2],y
        sta p2+2
        stx p2
        rts

; a list or tuple: its items, while the index is below its length (which
; a list may change as it goes).
nx_seq: jsr it_index
        sta t1
        jsr it_seq
        lda [p2]
        and #$00FF
        jsr sq_cells            ; p2 = its cells, A = its length
        cmp t1
        beq @done
        bcc @done
        lda t1
        asl a
        asl a
        tay
        lda [p2],y
        sta r0
        iny
        iny
        lda [p2],y
        sta r0+2
        jsr it_bump
        sec
        rts
@done:  jmp nx_done

; a str: its characters, each a new str.
nx_str: jsr it_index
        sta t1
        jsr it_seq
        ldy #4
        lda [p2],y
        cmp t1
        beq @done
        bcc @done
        lda t1
        clc
        adc #6
        tay
        lda [p2],y
        jsr str_char
        jsr it_bump
        sec
        rts
@done:  jmp nx_done

it_names: .word ty_rangeit & $FFFF, ty_listit & $FFFF, ty_tupleit & $FFFF
        .word ty_strit & $FFFF, ty_dictit & $FFFF, ty_setit & $FFFF
        .word ty_dvalit & $FFFF, ty_ditemit & $FFFF, ty_enum & $FFFF
        .word ty_zip & $FFFF, ty_reversed & $FFFF, ty_listrevit & $FFFF
        .word ty_rdictit & $FFFF, ty_rdvalit & $FFFF, ty_rditemit & $FFFF
        .word ty_generator & $FFFF, ty_iterator & $FFFF
        .word ty_bytesit & $FFFF
        .assert * - it_names = IT_N * 2, "an iterator kind without a name"
ty_generator: .byte "generator",0
ty_iterator: .byte "iterator",0
ty_enum: .byte "enumerate",0
ty_zip: .byte "zip",0
ty_reversed: .byte "reversed",0
ty_listrevit: .byte "list_reverseiterator",0
ty_rdictit: .byte "dict_reversekeyiterator",0
ty_rdvalit: .byte "dict_reversevalueiterator",0
ty_rditemit: .byte "dict_reverseitemiterator",0
ty_dvalit: .byte "dict_valueiterator",0
ty_ditemit: .byte "dict_itemiterator",0
ty_rangeit: .byte "range_iterator",0
ty_listit: .byte "list_iterator",0
ty_tupleit: .byte "tuple_iterator",0
ty_strit: .byte "str_ascii_iterator",0
ty_dictit: .byte "dict_keyiterator",0
ty_setit: .byte "set_iterator",0
ty_bytesit: .byte "bytearray_iterator",0

; r0 = a new str of the one character in A's low byte.
; Entry A16 I16; exit A16 I16. A, X, Y, p0 clobbered.
str_char:
        and #$00FF
        pha
        lda #1
        jsr str_new
        pla
        ldy #6
        sta [p0],y              ; (and a byte past the end, in the padding)
        jmp p0_r0

; ---- range ----------------------------------------------------------------

; range(stop), range(start, stop[, step]): ints (or bools).
bi_range:
        lda bi_argc
        bne @some
        ldx #ec_range0 & $FFFF
        jmp ts_raise_fc
@some:  cmp #4
        bcc @ok
        sta err_n
        ldx #ec_range4 & $FFFF
        jmp ts_raise_fc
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
        ldx #ec_rangestep & $FFFF
        jmp ts_raise_fc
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

; ---- lists and tuples -------------------------------------------------------

LS_MAX     = (HEAP_BANK_END-4)/4    ; cells in a list's cells object
TP_MAX     = (HEAP_BANK_END-8)/4    ; cells in a tuple

; For the list or tuple at p2 (A = its type): p2 = its first cell, A = its
; length.
; Entry A16 I16; exit A16 I16. X, Y clobbered.
sq_cells:
        cmp #TY_TUPLE
        beq @tuple
        ldy #4
        lda [p2],y
        pha
        ldy #8                  ; a list's cells are in its cells object
        lda [p2],y
        tax
        ldy #10
        lda [p2],y
        sta p2+2
        txa
        clc
        adc #4
        sta p2
        pla
        rts
@tuple: ldy #4
        lda [p2],y
        pha
        lda p2
        clc
        adc #8
        sta p2
        pla
        rts

; p0 = a new tuple of A items. Its cells are not cleared: fill them in
; before anything else allocates. MemoryError past TP_MAX.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
tp_new: cmp #TP_MAX+1
        bcc @ok
        ldx #ec_memory & $FFFF
        jmp ts_raise_fc
@ok:    pha
        asl a
        asl a
        adc #8
        ldx #TY_TUPLE
        jsr ts_alloc
        pla
        ldy #4
        sta [p0],y
        lda #$0000
        ldy #6
        sta [p0],y
        rts

; p0 = a new, empty list with room for A items.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
ls_new: pha                     ; the room
        lda #12
        ldx #TY_LIST
        jsr ts_alloc
        lda #$0000
        ldy #4
@z:     sta [p0],y
        iny
        iny
        cpy #12
        bne @z
        pla
        beq @x
        pha
        lda p1                  ; (p1 is the caller's)
        pha
        lda p1+2
        pha
        lda p0
        sta p1
        lda p0+2
        sta p1+2
        jsr gc_hold             ; the list, while its cells are allocated
        lda 5,s
        jsr ls_grow
        jsr gc_drop
        lda p1
        sta p0
        lda p1+2
        sta p0+2
        pla
        sta p1+2
        pla
        sta p1
        pla
@x:     rts

; Give the list p1 (a root) a new cells object with room for A items (at
; least its length), its items copied over. MemoryError past LS_MAX.
; Entry A16 I16; exit A16 I16. A, X, Y, p0, p2 clobbered.
ls_grow:
        cmp #LS_MAX+1
        bcc @ok
        ldx #ec_memory & $FFFF
        jmp ts_raise_fc
@ok:    asl a
        asl a
        adc #4
        ldx #TY_CELLS
        jsr ts_alloc
        ldy #8                  ; p2 = the old cells (or none)
        lda [p1],y
        sta p2
        iny
        iny
        lda [p1],y
        sta p2+2
        beq @set
        ldy #4                  ; copy the items: +4 .. +4+4n
        lda [p1],y
        asl a
        asl a
        adc #4
        tax
        ldy #4
        lda f:ig_mon            ; voices playing: the ticking copy (#87,
        and #IGM_MUSIC          ; #88: 12,000 cells are 16.7 frames)
        bne @t
@c:     txa
        sta cp_cn
        cpy cp_cn
        beq @set
        lda [p2],y
        sta [p0],y
        iny
        iny
        bra @c
@t:     stx cp_cn
        FRAME_ENTER @te         ; (the counter clock, as the collector's;
@tc:    cpy cp_cn               ; a tick every 64 cells, ~0.1 frame)
        beq @set
        lda [p2],y
        sta [p0],y
        iny
        iny
        tya
        and #$00FF
        bne @tc
        FRAME_GC @tk
        bra @tc
@set:   ldy #8
        lda p0
        sta [p1],y
        iny
        iny
        lda p0+2
        sta [p1],y
        rts

; A = how many items the list p1 has room for.
; Entry A16 I16; exit A16 I16. Y, p2 clobbered.
ls_room:
        ldy #8
        lda [p1],y
        sta p2
        iny
        iny
        lda [p1],y
        sta p2+2
        beq @x                  ; no cells object: 0
        ldy #2
        lda [p2],y
        sec
        sbc #4
        lsr a
        lsr a
@x:     rts

; Append t1 to the list p1 (a root).
; Entry A16 I16; exit A16 I16. A, X, Y, p0, p2 clobbered.
ls_append:
        jsr ls_room
        ldy #4
        cmp [p1],y
        bne @fits
        lda [p1],y              ; full: grow by an eighth, and 6
        lsr a
        lsr a
        lsr a
        clc
        adc [p1],y
        adc #6
        cmp #LS_MAX+1
        bcc @grow
        lda [p1],y              ; (at most LS_MAX, unless it is that already)
        cmp #LS_MAX
        lda #LS_MAX
        bcc @grow
        inc a
@grow:  pha
        lda t1                  ; the item stays alive meanwhile
        sta p0
        lda t1+2
        sta p0+2
        jsr gc_hold
        pla
        jsr ls_grow
        jsr gc_drop
@fits:  ldy #8                  ; p2 = the cells
        lda [p1],y
        sta p2
        iny
        iny
        lda [p1],y
        sta p2+2
        ldy #4
        lda [p1],y
        pha
        inc a
        sta [p1],y
        pla
        asl a
        asl a
        tay
        iny
        iny
        iny
        iny
        lda t1
        sta [p2],y
        iny
        iny
        lda t1+2
        sta [p2],y
        rts

; Append every item of t1 (any iterable) to the list p1 (a root). A list
; or tuple gives the items it has now, so a.extend(a) doubles it.
; classify-at-entry: an iterator's kind steps natively always or never,
; so its first step settles it, before anything is appended.
; Entry A16 I16; exit A16 I16. A, X, Y, t0, t1, t2, p0, p2 clobbered.
ls_extend:
        jsr ts_type1
        cmp #TY_LIST
        beq @seq
        cmp #TY_TUPLE
        beq @seq
        lda t1                  ; any iterable: step an iterator
        sta t0
        lda t1+2
        sta t0+2
        jsr ts_iter
        lda r0
        sta t0
        sta p0
        lda r0+2
        sta t0+2
        sta p0+2
        jsr gc_hold
@it:    jsr vm_poll             ; (a long native loop: Ctrl-C)
        lda p1
        pha
        lda p1+2
        pha
        jsr ts_next
        ply                     ; (keeping the outcome's flags)
        sty p1+2
        ply
        sty p1
        bcc @nov
        lda r0
        sta t1
        lda r0+2
        sta t1+2
        jsr ls_append
        bra @it
@nov:   tax
        bne @frame
        jmp gc_drop
@frame: jmp ts_frame_needed
@seq:   jsr sq_cells            ; the items it has now: t2
        sta t2
        jsr ls_room
        ldy #4
        sec
        sbc [p1],y              ; room enough already?
        cmp t2
        bcs @copy
        lda [p1],y
        clc
        adc t2
        bcs @big
        jsr ls_grow
@copy:  stz t2+2                ; t2+2 = the items done
@c:     jsr vm_poll
        lda t2+2
        cmp t2
        beq @x
        jsr ts_type1            ; (the source's cells may have moved, if it is p1)
        jsr sq_cells
        lda t2+2
        asl a
        asl a
        tay
        lda [p2],y
        sta t0
        iny
        iny
        lda [p2],y
        sta t0+2
        lda t1
        pha
        lda t1+2
        pha
        lda t0
        sta t1
        lda t0+2
        sta t1+2
        jsr ls_append
        pla
        sta t1+2
        pla
        sta t1
        inc t2+2
        bra @c
@x:     rts
@big:   lda #$FFFF
        jmp ls_grow

; r0 = t0 * t1 for a list or tuple t0 and an int t1: a new one of the same
; type, its items repeated. restartable: it copies cells into a new object.
; Entry A16 I16; exit A16 I16.
seq_repeat:
        jsr int_untag1          ; m1 = the count
        lda m1+2
        bpl @n
        stz m1
        stz m1+2
@n:     jsr ts_type
        pha
        jsr sq_cells
        sta m0
        stz m0+2
        jsr umul32              ; mp = the items in all
        lda mp+2
        ora mp+4
        ora mp+6
        beq @fits
        lda #$FFFF
        sta mp
@fits:  lda mp
        sta t2                  ; t2 = how many, t2+2 = the length
        lda m0
        sta t2+2
        pla
        cmp #TY_TUPLE
        beq @tuple
        lda t2
        jsr ls_new
        ldy #4
        lda t2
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
@tuple: lda t2
        jsr tp_new
        lda p0
        clc
        adc #8
        sta p1
        lda p0+2
        sta p1+2
@fill:  lda t2                  ; copy the items once, to [p1]...
        beq @x
        jsr ts_type
        jsr sq_cells
        lda t2+2
        asl a
        asl a
        sta t3+2                ; bytes in one copy
        ldy #$0000
@c1:    cpy t3+2
        beq @rest
        lda [p2],y
        sta [p1],y
        iny
        iny
        bra @c1
@rest:  lda t2                  ; ...then each cell from the one a copy back
        asl a
        asl a
        sec
        sbc t3+2
        sta t3                  ; bytes still to fill
        lda p1
        clc
        adc t3+2
        sta p2
        lda p1+2
        sta p2+2
        ldy #$0000
@c2:    cpy t3
        beq @x
        lda [p1],y
        sta [p2],y
        iny
        iny
        bra @c2
@x:     jmp p0_r0

; ts_binary for a list or tuple t0 (operation err_op; bin_inpl set for
; += and *=, which change a list in place).
; Entry A16 I16; exit A16 I16.
seq_binary:
        lda err_op
        cmp #B_ADD
        beq @add
        cmp #B_MUL
        beq @mul
        cmp #B_EQ
        bcc @err                ; - // %
        cmp #B_NE+1
        bcs @order
        cmp #B_EQ               ; == !=
        beq @eq
        jsr ts_eq
        jmp ret_notbool
@eq:    jsr ts_eq
        jmp ret_bool
@order: jsr ts_type1            ; < <= > >=: the same type only
        pha
        jsr ts_type
        cmp 1,s
        beq @lex
        pla
        ldx #ec_compare & $FFFF
        jmp ts_raise_fc
@lex:   pla
        jmp seq_lex
@err:   jmp bin_err
@add:   jsr ts_type
        cmp #TY_LIST
        bne @cat
        lda f:bin_inpl
        beq @cat
        jsr gen_iadd            ; (a generator: gens.s)
        jsr t0_p1               ; list += iterable: extend it, in place
        jsr ls_extend
        jmp p1_r0
@cat:   jsr ts_type1            ; list + list, tuple + tuple
        pha
        jsr ts_type
        cmp 1,s
        beq @same
        pla
        ldx #ec_seqcat & $FFFF
        jmp ts_raise_fc
@same:  pla
        jmp seq_concat
@mul:   lda t1
        lsr a
        bcs @int
        jmp bin_mulseq
@int:   jsr ts_type
        cmp #TY_LIST
        bne @rep
        lda f:bin_inpl
        beq @rep
        jmp ls_imul
@rep:   jmp seq_repeat

; p1 = t0 / r0 = p1.
; Entry A16 I16; exit A16 I16. A clobbered.
t0_p1:  lda t0
        sta p1
        lda t0+2
        sta p1+2
        rts
p1_r0:  lda p1
        sta r0
        lda p1+2
        sta r0+2
        rts

; r0 = t0 + t1, two lists or two tuples (A = their type): a new one.
; restartable: it copies cells into a new object.
; Entry A16 I16; exit A16 I16.
seq_concat:
        pha
        jsr sq_cells
        sta t2                  ; t2 = the length of t0
        jsr ts_type1
        jsr sq_cells
        clc
        adc t2
        bcc @n
        lda #$FFFF              ; (too many: MemoryError)
@n:     sta t2+2                ; t2+2 = both
        pla
        cmp #TY_TUPLE
        beq @tuple
        lda t2+2
        jsr ls_new
        ldy #4
        lda t2+2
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
@tuple: lda t2+2
        jsr tp_new
        lda p0
        clc
        adc #8
        sta p1
        lda p0+2
        sta p1+2
@fill:  jsr ts_type             ; t0's items to [p1], then t1's after them
        jsr sq_cells
        asl a
        asl a
        sta t3
        jsr sq_copy
        lda p1
        clc
        adc t3
        sta p1
        jsr ts_type1
        jsr sq_cells
        asl a
        asl a
        sta t3
        jsr sq_copy
        jmp p0_r0

; Copy t3 bytes of cells from [p2] to [p1].
; Entry A16 I16; exit A16 I16. A, Y clobbered.
sq_copy:
        ldy #$0000
@c:     cpy t3
        beq @x
        lda [p2],y
        sta [p1],y
        iny
        iny
        bra @c
@x:     rts

; t0 *= t1 for a list t0 and an int t1: in place. classify-at-entry: it
; copies cells and asks nothing of them, so it always finishes.
; Entry A16 I16; exit A16 I16.
ls_imul:
        jsr t0_p1
        jsr int_untag1
        lda m1+2
        bmi @empty
        bne @big
        lda m1
        beq @empty
        cmp #1
        beq @x
        ldy #4                  ; room for length * count
        lda [p1],y
        sta m0
        stz m0+2
        jsr umul32
        lda mp+2
        bne @big
        lda mp
        jsr ls_grow
        ldy #8                  ; p2 = the cells
        lda [p1],y
        clc
        adc #4
        sta p2
        iny
        iny
        lda [p1],y
        sta p2+2
        ldy #4
        lda [p1],y
        asl a
        asl a
        sta t3+2
        lda mp
        ldy #4
        sta [p1],y
        asl a
        asl a
        sec
        sbc t3+2
        sta t3                  ; bytes still to fill, each from a copy back
        lda p2
        clc
        adc t3+2
        sta p1
        lda p2+2
        sta p1+2
        jsr sq_copy
@x:     lda t0
        sta r0
        lda t0+2
        sta r0+2
        rts
@empty: ldy #4
        lda #$0000
        sta [p1],y
        bra @x
@big:   lda #$FFFF
        jmp ls_grow

; Element ordering: carry set when t0 <op A> t1 holds, A = B_LT..B_GE
; (ts_lt: <), by Python's rules; TypeError when the two do not order.
; (T4: an instance's __lt__ and the rest leave through ts_frame_needed.)
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
ts_lt:  lda #B_LT
ts_cmp: jsr ts_binary
        lda r0                  ; C_FALSE or C_TRUE, the larger
        cmp #C_TRUE
        rts

; r0 = t0 <op err_op> t1 for two lists or two tuples, < <= > >=: the first
; items that differ decide (by that comparison), else the lengths.
; restartable: it only reads.
; Entry A16 I16; exit A16 I16.
seq_lex:
        tsc
        cmp #TS_STACK_LOW
        bcs @room
        ldx #ec_cmpdepth & $FFFF
        jmp ts_raise_fc
@room:  lda #$0000
        pha                     ; 1,s: the index
@l:     jsr ts_type
        jsr sq_cells
        cmp 1,s
        beq @lens
        jsr ts_type1
        jsr sq_cells
        cmp 1,s
        beq @lens
        lda t1+2                ; the pair at the index
        pha
        lda t1
        pha
        lda t0+2
        pha
        lda t0
        pha                     ; 1-7,s: t0, t1; 9,s: the index
        lda 9,s
        jsr sq_item1            ; t1 = t1[i]
        lda 1,s
        sta t0
        lda 3,s
        sta t0+2
        lda 9,s
        jsr sq_item0            ; t0 = t0[i]
        lda t0+2
        pha
        lda t0
        pha
        lda t1+2
        pha
        lda t1
        pha                     ; 1-7,s: the items; 9-15,s: t0, t1
        jsr ts_eq
        bcc @differ
        pla
        pla
        pla
        pla
        pla
        sta t0
        pla
        sta t0+2
        pla
        sta t1
        pla
        sta t1+2
        lda 1,s
        inc a
        sta 1,s
        bra @l
@differ:
        pla                     ; compare those two items instead
        sta t1
        pla
        sta t1+2
        pla
        sta t0
        pla
        sta t0+2
        pla
        pla
        pla
        pla
        pla
        lda err_op
        jsr ts_cmp
        jmp ret_bool
@lens:  pla                     ; one is a prefix of the other: the lengths
        jsr ts_type
        jsr sq_cells
        sec
        rol a
        sta t2
        jsr ts_type1
        jsr sq_cells
        sec
        rol a
        sta t1
        stz t1+2
        lda t2
        sta t0
        stz t0+2
        lda err_op
        jsr ts_cmp
        jmp ret_bool

; t0 = item A of the list or tuple t0 / t1 = item A of t1 (in range).
; Entry A16 I16; exit A16 I16. A, X, Y, p2 clobbered.
sq_item0:
        pha
        jsr ts_type
        jsr sq_cells
        pla
        asl a
        asl a
        tay
        lda [p2],y
        tax
        iny
        iny
        lda [p2],y
        sta t0+2
        stx t0
        rts
sq_item1:
        pha
        jsr ts_type1
        jsr sq_cells
        pla
        asl a
        asl a
        tay
        lda [p2],y
        tax
        iny
        iny
        lda [p2],y
        sta t1+2
        stx t1
        rts

; A = the type A as ts_eq compares it: TY_FROZENSET as TY_SET.
; Entry A16 I16; exit A16 I16.
eq_kind:
        cmp #TY_FROZENSET
        bne @x
        lda #TY_SET
@x:     rts

; ts_eq's last case: anything else equals only itself (t0 and t1 differ
; here). An instance whose class has __eq__ needs a frame (dunders.s:
; loud until U12 redirects it, #40.1), unless it's BINARY's own operand
; in its native re-run (#41).
; Entry A16 I16, ts_eq's type on the stack; exit A16 I16, carry clear.
eq_other:
        pla                     ; (ts_eq's kind: t1's, asked again)
        jsr ts_type1
        jsr ty_inst
        beq @i
        jsr ts_type
        jsr ty_inst
        bne @n
@i:     jsl dn_eqother_l
@n:     clc
        rts

; Carry set when t0 == t1, as Python's ==: ints and bools by value, strs
; by their characters; lists, tuples and ranges item by item (recursively,
; on the native stack: RecursionError when too deep); anything else only
; when it is the same object.
; Entry A16 I16; exit A16 I16. A, X, Y, p1, p2, m0, m1, mp clobbered;
; t0 and t1 kept (a bool becoming 0 or 1).
ts_eq:
        jsr ts_bool2int
        lda t0
        cmp t1
        bne @diff
        lda t0+2
        cmp t1+2
        bne @diff
@yes:   sec
        rts
@diff:  jsr ts_type1
        jsr eq_kind             ; (a set equals a frozenset)
        pha
        jsr ts_type
        jsr eq_kind
        cmp #TY_VIEW            ; a dict's view: set-like (dicts.s)
        beq @view
        lda 1,s
        cmp #TY_VIEW
        beq @view
        jsr ts_type
        jsr eq_kind
        cmp 1,s
        bne @no
        cmp #$FFFF
        beq @no                 ; ints (or immediates) that differ
        cmp #TY_STR
        beq @str
        cmp #TY_RANGE
        beq @range
        cmp #TY_LIST
        beq @seq
        cmp #TY_TUPLE
        beq @seq
        cmp #TY_DICT
        beq @ht
        cmp #TY_BYTES
        beq @ba
        cmp #TY_SET
        bne @no
@ht:    pla
        jmp ht_eq2
@ba:    pla
        jsl ba_eq_l             ; (bytearray.s: carry)
        rts
@view:  pla
        jmp vw_eq
@no:    jmp eq_other
@str:   pla
        jsr str_cmp
        cmp #2
        beq @yes
        clc
        rts
@range: pla
        jmp rg_eq
@seq:   pla
; Carry set when the lists (or tuples) t0 and t1 are equal (A = the type).
; restartable: it only reads.
seq_eq: pha
        tsc
        cmp #TS_STACK_LOW
        bcs @room
        ldx #ec_cmpdepth & $FFFF
        jmp ts_raise_fc
@room:  pla
        jsr sq_cells
        pha                     ; the length
        jsr ts_type1
        jsr sq_cells
        cmp 1,s
        beq @same
        pla
        clc
        rts
@same:  lda t1+2
        pha
        lda t1
        pha
        lda t0+2
        pha
        lda t0
        pha
        lda #$0000
        pha                     ; 1,s: the index; 3-9,s: t0, t1; 11,s: the length
@l:     lda 1,s
        cmp 11,s
        beq @eq
        lda 3,s
        sta t0
        lda 5,s
        sta t0+2
        lda 7,s
        sta t1
        lda 9,s
        sta t1+2
        lda 1,s
        jsr sq_item1
        lda 1,s
        jsr sq_item0
        jsr ts_eq
        bcc @ne
        lda 1,s
        inc a
        sta 1,s
        bra @l
@eq:    sec
        bra @end
@ne:    clc
@end:   pla
        pla
        sta t0
        pla
        sta t0+2
        pla
        sta t1
        pla
        sta t1+2
        pla
        rts

; Carry set when the ranges t0 and t1 hold the same numbers.
; Entry A16 I16; exit A16 I16. A, X, Y, p2, m0, m1, mp clobbered.
rg_eq:  jsr ts_type
        jsr rg_len
        lda m0
        pha
        lda m0+2
        pha
        jsr ts_type1
        jsr rg_len
        pla
        cmp m0+2
        bne @no2
        pla
        cmp m0
        bne @no
        ora m0+2
        beq @yes                ; both empty
        ldy #4                  ; the same start
        jsr @cell
        bne @no
        lda m0
        dec a
        ora m0+2
        beq @yes                ; one number each
        ldy #12                 ; and the same step
        jsr @cell
        bne @no
@yes:   sec
        rts
@no2:   pla
@no:    clc
        rts
@cell:  lda [p2],y              ; Z set when t0's cell at Y is t1's (p2 = t1)
        pha
        iny
        iny
        lda [p2],y
        pha
        lda t0
        sta p2
        lda t0+2
        sta p2+2
        pla
        cmp [p2],y
        bne @c1
        dey
        dey
        pla
        cmp [p2],y
        php
        lda t1
        sta p2
        lda t1+2
        sta p2+2
        plp
        rts
@c1:    pla
        lda t1
        sta p2
        lda t1+2
        sta p2+2
        lda #$0001              ; (Z clear)
        rts

; ---- subscripts --------------------------------------------------------------

; r0 = t0[t1].
; Entry A16 I16; exit A16 I16.
ts_subscr:
        lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        lda t1
        sta err_b
        lda t1+2
        sta err_b+2
        jsr ts_type             ; a dict: the key as it is (True stays True)
        cmp #TY_DICT
        bne @ndict
        jmp dict_get
@ndict: jsr ts_bool2int
        jsr ts_type
        cmp #TY_BYTES
        bne @nba
        jsl ba_subscr_l         ; (bytearray.s)
        rts
@nba:   cmp #TY_LIST
        beq @seq
        cmp #TY_TUPLE
        beq @seq
        cmp #TY_STR
        beq @str
        cmp #TY_RANGE
        bne @not
        jsr is_slice
        bcc @rgi
        jmp rg_slice
@rgi:   jmp rg_index
@not:   jsr ty_inst             ; an instance: its __getitem__ (U11)
        bne @nsub
        lda #0
        jsl dn_item_l
@nsub:  ldx #ec_notsub & $FFFF
        jmp ts_raise_fc
@sl:    jmp sq_slice
@seq:   jsr sq_cells
        tax
        lda t1
        lsr a
        bcs @sint
        jsr is_slice
        bcs @sl
        ldx #ec_seqidx & $FFFF
        jmp ts_raise_fc
@sint:  txa
        jsr ix_norm
        bcs @sok
        ldx #ec_seqrange & $FFFF
        jmp ts_raise_fc
@sok:   asl a
        asl a
        tay
        lda [p2],y
        sta r0
        iny
        iny
        lda [p2],y
        sta r0+2
        rts
@str:   lda t1
        lsr a
        bcs @tint
        jsr is_slice
        bcs @sl
        ldx #ec_stridx & $FFFF
        jmp ts_raise_fc
@tint:  ldy #4
        lda [p2],y
        jsr ix_norm
        bcs @tok
        ldx #ec_strrange & $FFFF
        jmp ts_raise_fc
@tok:   clc
        adc #6
        tay
        lda [p2],y
        jmp str_char

; A = the index t1 (an int cell) into A items, a negative one counting
; from the end; carry clear when it is out of range.
; Entry A16 I16; exit A16 I16. m0, m1 clobbered.
ix_norm:
        sta m1
        stz m1+2
        lda t1+2                ; m0 = the index
        cmp #$8000
        ror a
        sta m0+2
        lda t1
        ror a
        sta m0
        lda m0+2
        bpl @pos
        lda m0                  ; negative: from the end
        clc
        adc m1
        sta m0
        lda m0+2
        adc #0
        sta m0+2
@pos:   lda m0+2
        bne @out                ; still negative, or 65536 or more
        lda m0
        cmp m1
        bcs @out
        sec
        rts
@out:   clc
        rts

; r0 = the range t0 [t1].
; Entry A16 I16; exit A16 I16.
rg_index:
        lda t1
        lsr a
        bcs @int
        ldx #ec_seqidx & $FFFF
        jmp ts_raise_fc
@int:   jsr rg_len              ; m0 = the length
        lda m0
        sta m1
        lda m0+2
        sta m1+2
        lda t1+2                ; m0 = the index
        cmp #$8000
        ror a
        sta m0+2
        lda t1
        ror a
        sta m0
        lda m0+2
        bpl @pos
        lda m0
        clc
        adc m1
        sta m0
        lda m0+2
        adc m1+2
        sta m0+2
        bmi @out
@pos:   lda m0                  ; below the length?
        cmp m1
        lda m0+2
        sbc m1+2
        bcs @out
        jsr int_tag             ; start + index * step
        lda r0
        sta t0
        lda r0+2
        sta t0+2
        lda err_a
        sta p2
        lda err_a+2
        sta p2+2
        ldy #12
        lda [p2],y
        sta t1
        ldy #14
        lda [p2],y
        sta t1+2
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
        ldy #6
        lda [p2],y
        sta t1+2
        jmp int_add
@out:   ldx #ec_rangeidx & $FFFF
        jmp ts_raise_fc

; ---- printing ----------------------------------------------------------------

; Print the list or tuple t0 as its repr: [a, b], (a,), (a, b), the items
; as repr(). One that is already being printed (it contains itself) is
; [...]: each level keeps a record on the native stack (the link to the
; outer one, the object), rp_head the innermost.
; classify-at-entry: printing is visible as it goes, so T4 must look
; through the items (deeply) for a Python __repr__ before printing any;
; in T1 no item has one, and the native path always finishes.
; Entry A16 I16; exit A16 I16. A, X, Y, p2, m0 clobbered (t0 kept).
seq_print:
        tsc
        cmp #TS_STACK_LOW
        bcs @room
        ldx #ec_reprdepth & $FFFF
        jmp ts_raise_fc
@room:  lda f:rp_head
@find:  beq @new
        tax
        lda f:$000002,x
        cmp t0
        bne @nf
        lda f:$000004,x
        cmp t0+2
        beq @again
@nf:    lda f:$000000,x
        bra @find
@again: jsr sq_open
        ldx #s_dots & $FFFF
        jsr ts_puts
        jmp sq_close
@new:   lda t0+2
        pha
        lda t0
        pha
        lda f:rp_head
        pha
        tsc
        inc a
        sta f:rp_head           ; this record: 1,s link, 3,s the object
        jsr sq_open
        lda #$0000
        pha                     ; 1,s: the index; 3,s the record
@item:  lda 5,s
        sta t0
        lda 7,s
        sta t0+2
        jsr ts_type
        jsr sq_cells
        cmp 1,s
        beq @end
        bcc @end
        lda 1,s
        beq @first
        ldx #s_comma & $FFFF
        jsr ts_puts
@first: lda 1,s
        jsr sq_item0
        jsr ts_print_repr
        lda 1,s
        inc a
        sta 1,s
        bra @item
@end:   pla
        tax                     ; the items printed
        pla
        sta f:rp_head
        pla
        sta t0
        pla
        sta t0+2
        cpx #1                  ; (1,)
        bne sq_close
        jsr ts_type
        cmp #TY_TUPLE
        bne sq_close
        lda #','
        jsr ts_putc
; Print the closing bracket of the list or tuple t0.
; Entry A16 I16; exit A16 I16. A, X clobbered.
sq_close:
        jsr ts_type
        ldx #']'
        cmp #TY_LIST
        beq @c
        ldx #')'
@c:     txa
        jmp ts_putc
; Print the opening bracket of the list or tuple t0.
; Entry A16 I16; exit A16 I16. A, X clobbered.
sq_open:
        jsr ts_type
        ldx #'['
        cmp #TY_LIST
        beq @c
        ldx #'('
@c:     txa
        jmp ts_putc

; ---- list(), tuple() ----------------------------------------------------------

; list(), list(iterable): a new list. classify-at-entry (ls_extend).
bi_list:
        lda bi_argc
        cmp #2
        bcc @ok
        sta err_n
        ldx #ec_listargs & $FFFF
        jmp ts_raise_fc
@ok:    lda #0
        jsr ls_new
        lda bi_argc
        beq @x
        jsr gc_hold
        jsr bi_arg0
        lda t0
        sta t1
        lda t0+2
        sta t1+2
        lda p0
        sta p1
        lda p0+2
        sta p1+2
        jsr ls_extend
        jsr gc_drop
        jmp p1_r0
@x:     jmp p0_r0

; tuple(), tuple(iterable): a tuple (the same one, given a tuple).
; classify-at-entry (ls_extend, through bi_list).
bi_tuple:
        lda bi_argc
        cmp #2
        bcc @ok
        sta err_n
        ldx #ec_tupleargs & $FFFF
        jmp ts_raise_fc
@ok:    lda bi_argc
        bne @arg
        lda #0
        jsr tp_new
        jmp p0_r0
@arg:   jsr bi_arg0
        jsr ts_type
        cmp #TY_TUPLE
        bne @build
        lda t0
        sta r0
        lda t0+2
        sta r0+2
        rts
@build: jsr bi_list             ; a list of them first, then a tuple of that
        lda r0
        sta t0
        sta p0
        lda r0+2
        sta t0+2
        sta p0+2
        jsr gc_hold
        jsr ts_type
        jsr sq_cells
        pha
        jsr tp_new
        pla
        asl a
        asl a
        sta t3
        jsr ts_type
        jsr sq_cells
        lda p0
        clc
        adc #8
        sta p1
        lda p0+2
        sta p1+2
        jsr sq_copy
        jsr gc_drop
        jmp p0_r0

s_dots: .byte "...",0
e_frame: .byte "SystemError: a Python frame is needed here",0
e_frame0: .byte "SystemError: a Python frame is needed outside a restartable operation",0

; ---- is, in --------------------------------------------------------------------

; r0 = t0 is t1 / t0 is not t1: the same cell (a bool is not an int).
bin_is: jsr is_same
        jmp ret_bool
bin_isnot:
        jsr is_same
        jmp ret_notbool
; Carry set when t0 and t1 are the same cell.
; Entry A16 I16; exit A16 I16. A clobbered.
is_same:
        lda t0
        cmp t1
        bne @no
        lda t0+2
        cmp t1+2
        bne @no
        sec
        rts
@no:    clc
        rts

; r0 = t0 in t1 / t0 not in t1.
bin_in: lda #PL_IN               ; (a generator: prelude.s's, gens.s)
        jsr gen_in
        jsr ts_contains
        jmp ret_bool
bin_notin:
        lda #PL_NOTIN
        jsr gen_in
        jsr ts_contains
        jmp ret_notbool

; Carry set when t0 is in t1, as Python's `in`: an item of a list or
; tuple equal to it (ts_eq), a substring of a str, a number of a range,
; or the next items of an iterator, until one is equal.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
ts_contains:
        lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        lda t1
        sta err_b
        lda t1+2
        sta err_b+2
        jsr ts_type1
        cmp #TY_LIST
        beq @seq
        cmp #TY_TUPLE
        beq @seq
        cmp #TY_STR
        bne @nstr
        jmp str_contains
@nstr:  cmp #TY_BYTES
        bne @nba
        jsl ba_contains_l       ; (bytearray.s: carry)
        rts
@nba:   cmp #TY_RANGE
        bne @nrange
        jmp rg_contains
@nrange:
        cmp #TY_ITER
        bne @nit
        jmp it_contains
@nit:   cmp #TY_VIEW
        bne @nv
        jmp vw_contains
@nv:    cmp #TY_DICT            ; a dict or set: a lookup
        bcc @not
        cmp #TY_FROZENSET+1
        bcs @not
        jmp ht_contains
@not:   ldx #ec_innotiter & $FFFF
        jmp ts_raise_fc
@seq:   lda #$0000              ; restartable: it only reads
        pha                     ; 9,s: the index
        lda t1+2
        pha
        lda t1
        pha                     ; 5,s: the list or tuple
        lda t0+2
        pha
        lda t0
        pha                     ; 1,s: what is looked for
@l:     jsr vm_poll
        lda 5,s
        sta t1
        lda 7,s
        sta t1+2
        jsr ts_type1
        jsr sq_cells
        cmp 9,s
        beq @no
        bcc @no
        lda 9,s
        asl a
        asl a
        tay
        lda [p2],y
        sta t1
        iny
        iny
        lda [p2],y
        sta t1+2
        lda 1,s
        sta t0
        lda 3,s
        sta t0+2
        jsr ts_eq
        bcs @end
        lda 9,s
        inc a
        sta 9,s
        bra @l
@no:    clc
@end:   pla                     ; (carry kept)
        pla
        pla
        pla
        pla
        rts

; Carry set when the str t0 is a substring of the str t1 (t0 must be a
; str: TypeError naming err_a otherwise).
; Entry A16 I16; exit A16 I16. A, X, Y, p1, p2, t2, m0, m1, m_sign clobbered.
str_contains:
        jsr str_t0
        bcs @ok
        ldx #ec_instr & $FFFF
        jmp ts_raise_fc
@ok:    jsr str_lens            ; m0 = the needle's length, m1 the str's
        lda m1
        sec
        sbc m0
        bcc @no                 ; longer than the str
        sta m1                  ; the last place it can start
        lda t0
        clc
        adc #6
        sta p1
        lda t0+2
        sta p1+2
        lda t1
        clc
        adc #6
        sta t2
        lda t1+2
        sta t2+2
        stz m_sign              ; where it is tried
@try:   ldy #$0000
        M8
@c:     cpy m0
        beq @yes
        lda [p1],y
        cmp [t2],y
        bne @next
        iny
        bra @c
@next:  M16
        lda m_sign
        cmp m1
        beq @no
        inc m_sign
        inc t2
        lda m_sign
        and #$00FF
        bne @try
        jsr vm_poll             ; (every 256 places: Ctrl-C)
        bra @try
@yes:   M16
        sec
        rts
@no:    clc
        rts

; Carry set when t0 is one of the numbers of the range t1 (an int or a
; bool; nothing else can equal one).
; Entry A16 I16; exit A16 I16. A, X, Y, p2, m0, m1, mp clobbered.
rg_contains:
        jsr ts_bool2int
        lda t0
        lsr a
        bcs @int
        clc
        rts
@int:   jsr ts_type1            ; p2 = the range
        jsr rg_len
        lda m0+2                ; its length
        pha
        lda m0
        pha
        jsr int_untag0          ; m0 = the value - start
        ldy #4
        lda [p2],y
        sta m1
        iny
        iny
        lda [p2],y
        cmp #$8000
        ror a
        sta m1+2
        ror m1
        lda m0
        sec
        sbc m1
        sta m0
        lda m0+2
        sbc m1+2
        sta m0+2
        ldy #12                 ; m1 = the step
        lda [p2],y
        sta m1
        iny
        iny
        lda [p2],y
        cmp #$8000
        ror a
        sta m1+2
        ror m1
        lda m1+2
        bpl @up
        jsr int_neg             ; counting down: both the other way
        lda #$0000
        sec
        sbc m1
        sta m1
        lda #$0000
        sbc m1+2
        sta m1+2
@up:    lda m0+2
        bmi @no                 ; before the start
        jsr udiv32              ; m0 = the steps, mp = what is left over
        lda mp
        ora mp+2
        bne @no
        lda m0                  ; within the length?
        cmp 1,s
        lda m0+2
        sbc 3,s
        bcs @no
        pla
        pla
        sec
        rts
@no:    pla
        pla
        clc
        rts

; Carry set when the iterator t1 gives an item equal to t0 (it is used up
; to there). classify-at-entry: stepping an iterator can't be taken back,
; so this is not restartable; its kind decides at the first step.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
it_contains:
        jsr rs_clear
        lda t1+2
        pha
        lda t1
        pha                     ; 5,s: the iterator
        lda t0+2
        pha
        lda t0
        pha                     ; 1,s: what is looked for
@l:     jsr vm_poll
        lda 5,s
        sta t0
        lda 7,s
        sta t0+2
        jsr ts_next
        bcs @item
        bne @frame
        bra @end                ; (carry clear: not found)
@item:  lda r0
        sta t1
        lda r0+2
        sta t1+2
        lda 1,s
        sta t0
        lda 3,s
        sta t0+2
        jsr ts_eq
        bcc @l
@end:   pla
        pla
        pla
        pla
        rts
@frame: jmp ts_frame_needed

; ---- item assignment, deletion, unpacking ------------------------------------

; t0[t1] = t2.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
ts_setitem:
        jsr err_ab
        jsr ts_type
        cmp #TY_LIST
        beq @list
        cmp #TY_BYTES
        bne @nba
        jsl ba_setitem_l        ; (bytearray.s)
        rts
@nba:
        cmp #TY_DICT
        bne @nd
        jmp dict_set
@nd:    jsr ty_inst             ; an instance: its __setitem__ (U11)
        bne @nset
        lda #1
        jsl dn_item_l
@nset:  ldx #ec_setitem & $FFFF
        jmp ts_raise_fc
@list:  jsr is_slice
        bcc @item
        jmp ls_setslice
@item:  jsr ls_index            ; p2 = the cells, A = the index
        asl a
        asl a
        tay
        lda t2
        sta [p2],y
        iny
        iny
        lda t2+2
        sta [p2],y
        rts

; ts_delitem's instance t0: its __delitem__ (dunders.s, U11); without
; one, CPython's words for an object ("doesn't").
di_inst: jsr ts_type
        jsr ty_inst
        bne @x
        lda #2
        jsl dn_item_l
        ldx #e_delseq & $FFFF
        jmp ts_raise
@x:     rts

; del t0[t1].
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
ts_delitem:
        jsr err_ab
        jsr ts_type
        cmp #TY_BYTES
        bne @nba
        jsl ba_delitem_l        ; (bytearray.s)
        rts
@nba:   cmp #TY_DICT
        bne @nd
        jmp dict_del
@nd:    jsr is_slice
        bcc @index
        jsr ts_type
        cmp #TY_LIST
        bne @noslice
        jmp ls_delslice
@noslice:
        jsr di_inst             ; (an instance: its __delitem__, U11)
        ldx #e_delitem & $FFFF  ; (by slice: "does not", for every type)
        jmp ts_raise
@index: jsr ts_type
        cmp #TY_LIST
        beq @list
        ldx #e_delseq & $FFFF   ; a sequence without deletion
        cmp #TY_TUPLE
        beq @err
        cmp #TY_STR
        beq @err
        cmp #TY_RANGE
        beq @err
        ldx #e_delitem & $FFFF
@err:   phx
        jsr di_inst
        plx
        jmp ts_raise
@list:  jsr ls_index            ; the cells after it move down one
        asl a
        asl a
        tay
        lda t0                  ; p1 = the list's length
        clc
        adc #4
        sta p1
        lda t0+2
        sta p1+2
        lda [p1]                ; the length, less one: the new length
        dec a
        sta [p1]
        asl a
        asl a
        sta t3                  ; where the cells end now
@mv:    cpy t3
        bcs @x
        iny
        iny
        iny
        iny
        lda [p2],y
        dey
        dey
        dey
        dey
        sta [p2],y
        iny
        iny
        iny
        iny
        iny
        iny
        lda [p2],y
        dey
        dey
        dey
        dey
        sta [p2],y
        iny
        iny
        bra @mv
@x:     rts

; err_a, err_b = t0, t1 (for the messages).
; Entry A16 I16; exit A16 I16. A clobbered.
err_ab: lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        lda t1
        sta err_b
        lda t1+2
        sta err_b+2
        rts

; For the list t0 and the index t1 (an int or a bool): p2 = its cells, A
; = the index, made positive; TypeError or IndexError ("assignment")
; when it is not one or out of range.
; Entry A16 I16; exit A16 I16. A, X, Y, m0, m1 clobbered.
ls_index:
        jsr ts_bool2int
        lda t1
        lsr a
        bcs @int
        ldx #ec_seqidx & $FFFF
        jmp ts_raise_fc
@int:   jsr ts_type
        jsr sq_cells
        jsr ix_norm
        bcs @x
        ldx #ec_setrange & $FFFF
        jmp ts_raise_fc
@x:     rts

; Replace the top of the VM stack, t0, with its A items, the first on
; top (UNPACK_SEQUENCE): exactly A, or ValueError.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
ts_unpack:
        sta t3                  ; how many
        jsr ts_type
        cmp #TY_LIST
        beq @isseq
        cmp #TY_TUPLE
        bne @gen
@isseq: brl @seq
@gen:   lda #e_unpacktype & $FFFF
        sta f:it_msg
        jsr ts_iter_m           ; anything else: step an iterator
        lda vm_sp               ; it replaces x: [it]
        sec
        sbc #4
        sta vm_sp
        jsr vm_push_r0
        stz t2                  ; t2: the items so far
@next:  lda t2                  ; t0 = the iterator, below them
        inc a
        asl a
        asl a
        eor #$FFFF
        sec
        adc vm_sp
        sta p2
        lda vm_sp+2
        sta p2+2
        lda [p2]
        sta t0
        ldy #2
        lda [p2],y
        sta t0+2
        jsr ts_next
        bcs @item
        bne @frame
        lda t2                  ; done: as many as wanted?
        cmp t3
        beq @turn
        sta err_b
        bra @few
@frame: jmp ts_frame_needed
@item:  lda t2
        cmp t3
        beq @many
        jsr vm_push_r0
        inc t2
        bra @next
@turn:  lda t3                  ; [it v0 .. vn-1] -> [vn-1 .. v0]
        asl a
        asl a
        sta m0
        lda vm_sp
        sec
        sbc m0
        sta p1
        lda vm_sp+2
        sta p1+2
        lda t3
        jsr cl_reverse
        lda t3
        asl a
        asl a
        sta m0
        lda p1                  ; down one cell, over the iterator
        sec
        sbc #4
        sta p2
        lda p1+2
        sta p2+2
        ldy #$0000
@down:  cpy m0
        beq @dx
        lda [p1],y
        sta [p2],y
        iny
        iny
        bra @down
@dx:    lda vm_sp
        sec
        sbc #4
        sta vm_sp
        rts
@seq:   jsr sq_cells            ; p2 = the items, A = how many
        cmp t3
        beq @fits
        bcc @short
@many:  lda t3
        sta err_n
        ldx #e_unpackmany & $FFFF
        jmp ts_raise
@short: sta err_b
@few:   lda t3
        sta err_n
        ldx #e_unpackfew & $FFFF
        jmp ts_raise
@fits:  lda vm_sp               ; p1 = where x is: the items go there,
        sec                     ; the last first
        sbc #4
        sta p1
        lda vm_sp+2
        sta p1+2
        lda t3
        asl a
        asl a
        sta m0                  ; m0: the next item (from the end), bytes
        clc
        adc p1
        sta vm_sp
        ldx #$0000              ; X: where it goes
@c:     lda m0
        beq @x
        sec
        sbc #4
        sta m0
        tay
        lda [p2],y
        pha
        iny
        iny
        lda [p2],y
        txy
        iny
        iny
        sta [p1],y
        pla
        dey
        dey
        sta [p1],y
        inx
        inx
        inx
        inx
        bra @c
@x:     rts

; Replace the top of the VM stack, t0, with its items for a, *b, c = t0
; (A = before | after << 8, the targets each side of the starred one):
; the last `after` items (the last on the bottom), a list of the middle
; ones, then the first `before` (the first on top). Any iterable; its
; items are taken first (classify-at-entry).
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
ts_unpack_ex:
        pha                     ; 1,s: before | after << 8
        jsr ts_type
        cmp #TY_LIST
        beq @seq
        cmp #TY_TUPLE
        beq @seq
        lda #e_unpacktype & $FFFF
        sta f:it_msg
        jsr ts_iter_m           ; (TypeError unless iterable)
        lda #0                  ; its items, in a new list
        jsr ls_new
        jsr gc_hold
        lda p0
        sta p1
        lda p0+2
        sta p1+2
        jsr vm_peek_t0
        lda t0
        sta t1
        lda t0+2
        sta t1+2
        jsr ls_extend
        lda p1
        sta t0
        lda p1+2
        sta t0+2
        bra @have
@seq:   lda t0                  ; (held too, for one drop at the end)
        sta p0
        lda t0+2
        sta p0+2
        jsr gc_hold
@have:  jsr ts_type             ; t3 = how many there are
        jsr sq_cells
        sta t3
        lda 1,s                 ; t2 = before, t2+2 = after
        and #$00FF
        sta t2
        lda 1,s
        xba
        and #$00FF
        sta t2+2
        clc
        adc t2
        cmp t3
        beq @fits
        bcc @fits
        sta err_n
        lda t3
        sta err_b
        ldx #ec_unpackleast & $FFFF
        jmp ts_raise_fc
@fits:  lda t3                  ; the starred list: what is left between
        sec
        sbc t2
        sbc t2+2
        pha
        jsr ls_new
        pla
        ldy #4
        sta [p0],y
        asl a
        asl a
        sta m0                  ; its bytes
        jsr ts_type             ; p2 = the items
        jsr sq_cells
        ldy #8                  ; p1 = the list's cells
        lda [p0],y
        clc
        adc #4
        sta p1
        iny
        iny
        lda [p0],y
        sta p1+2
        lda t2                  ; from item `before` on
        asl a
        asl a
        tax
        ldy #$0000
@mid:   cpy m0
        beq @stack
        phy
        txy
        lda [p2],y
        ply
        sta [p1],y
        iny
        iny
        inx
        inx
        bra @mid
@stack: lda vm_sp               ; p1 = where x is: they go from there up
        sec
        sbc #4
        sta p1
        lda vm_sp+2
        sta p1+2
        ldx #$0000
        lda t3                  ; the last ones, the last first
        sta m0
@aft:   lda t3
        sec
        sbc t2+2
        cmp m0
        beq @list
        dec m0
        lda m0
        jsr @put
        bra @aft
@list:  lda p0                  ; the starred list
        pha
        lda p0+2
        txy
        iny
        iny
        sta [p1],y
        dey
        dey
        pla
        sta [p1],y
        inx
        inx
        inx
        inx
        lda t2                  ; the first ones, the first last
        sta m0
@bef:   lda m0
        beq @end
        dec m0
        lda m0
        jsr @put
        bra @bef
@end:   txa
        clc
        adc p1
        sta vm_sp
        pla
        jmp gc_drop
@put:   asl a                   ; item A to the stack at X, X moves on
        asl a
        tay
        lda [p2],y
        pha
        iny
        iny
        lda [p2],y
        txy
        iny
        iny
        sta [p1],y
        dey
        dey
        pla
        sta [p1],y
        inx
        inx
        inx
        inx
        rts

; Reverse the A cells at [p1], in place.
; Entry A16 I16; exit A16 I16. A, X, Y, m0, m1 clobbered.
cl_reverse:
        stz m0                  ; m0: the low cell, m1: the high (bytes)
        asl a
        asl a
        beq @x
        sec
        sbc #4
        sta m1
@l:     lda m0
        cmp m1
        bcs @x
        ldy m0
        lda [p1],y
        pha
        iny
        iny
        lda [p1],y
        pha
        ldy m1
        lda [p1],y
        tax
        iny
        iny
        lda [p1],y
        ldy m0
        iny
        iny
        sta [p1],y
        dey
        dey
        txa
        sta [p1],y
        ldy m1
        iny
        iny
        pla
        sta [p1],y
        dey
        dey
        pla
        sta [p1],y
        lda m0
        clc
        adc #4
        sta m0
        lda m1
        sec
        sbc #4
        sta m1
        bra @l
@x:     rts

e_delseq: .byte "TypeError: '",2,"' object doesn't support item deletion",0
e_delitem: .byte "TypeError: '",2,"' object does not support item deletion",0
e_unpacktype: .byte "TypeError: cannot unpack non-iterable ",2," object",0
e_unpackfew: .byte "ValueError: not enough values to unpack (expected ",5,", got ",6,")",0
e_unpackmany: .byte "ValueError: too many values to unpack (expected ",5,")",0
