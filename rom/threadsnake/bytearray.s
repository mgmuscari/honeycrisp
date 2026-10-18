; =====================================================================
; bytearray (graphics U2; docs/design/threadsnake-graphics.md Part 2): a
; place to keep pixels. A TY_BYTES object is +4 its length (2), +8 its
; data: a TY_STR (0: none yet) whose own length is the room, its bytes
; at +6. Only the object's +8 is a cell; the collector marks the data
; through it, and nothing else ever sees that str. Bank $FD (runtime
; code there, listed in rom.rs the_compile_never_polls): $FE's
; dispatch (containers.s, objects.s, hash.s) hands a bytearray here
; through the LONG veneers below, and the builtin through a THUNK
; (modules.s).
;
; Block moves are MVN, run from a 4-byte stub in RAM (ba_stub) that is
; written with the banks each time: MVN's banks are operands, and the
; heap's banks vary. A move goes in chunks of BA_CHUNK bytes, the frame
; clock ticked between them while the voices play (FRAME_GC, #87).
; =====================================================================

        LONG ba_new_l, ba_new
        LONG ba_next_l, ba_next
        LONG ba_subscr_l, ba_subscr
        LONG ba_setitem_l, ba_setitem
        LONG ba_eq_l, ba_eq
        LONG ba_contains_l, ba_contains
        LONG ba_print_l, ba_print
        LONG ba_delitem_l, ba_delitem   ; (U3)
        LONG ba_binary_l, ba_binary
        LONG ba_append_l, ba_append
        LONG ba_extend_l, ba_extend
        LONG ba_pop_l, ba_pop
        LONG ba_clear_l, ba_clear
        LONG ba_copy_l, ba_copy
        LONG bk_peek_l, bk_peek         ; (U4: block peek and poke)
        LONG bk_poke_l, bk_poke

BA_CHUNK   = 2048           ; bytes a move does between ticks (~14,000
                            ; cycles: well under a frame)

; ---- the type's own state ($03:2000-$20FF, graphics' region) ----------
ba_stub    = $032000        ; MVN dst,src; RTL (4 bytes, written per move)
ba_n       = ba_stub + 4    ; ba_move: bytes still to move
ba_obj     = ba_n + 2       ; the bytearray being built or written (4)
ba_len     = ba_obj + 4     ; a length being made
ba_i       = ba_len + 2     ; an index, normalised
ba_v       = ba_i + 2       ; a byte's value
ba_q       = ba_v + 2       ; ba_print: the quote
ba_k       = ba_q + 2       ; a count of bytes still to go
ba_s       = ba_k + 2       ; a bytearray kept across a call (4)
ba_sl      = ba_s + 4       ; a slice kept across a call (4)
ba_src     = ba_sl + 4      ; a source's bytes (4)
ba_t       = ba_src + 4     ; a source's length
ba_zf      = ba_t + 2       ; ba_alloc: 1 zeroes the bytes, 0 leaves them
bk_a       = ba_zf + 2      ; block peek/poke: the address (4),
bk_e       = bk_a + 4       ; the span's end (4),
bk_w       = bk_e + 4       ; 1 a poke (every span refused), 0 a peek (I/O)
BA_END     = bk_w + 2
        .assert BA_END <= $032100, "bytearray's state runs past graphics' region"

; ---- making one ---------------------------------------------------------

; p0 = a new bytearray of A bytes (and room for exactly them), every byte
; 0 (ba_allocn: not filled in, for a caller that writes every one before
; anything reads them); ba_obj = p0 too. MemoryError past STR_MAX.
; Entry A16 I16; exit A16 I16. A, X, Y, p1, p2 clobbered.
ba_alloc:
        pha
        lda #1
        bra ba_al
ba_allocn:
        pha
        lda #0
ba_al:  sta f:ba_zf
        pla
        sta f:ba_len
        lda #12
        ldx #TY_BYTES
        jsl ts_alloc_l
        lda #$0000
        ldy #4
@z:     sta [p0],y              ; length 0, no data yet (+8 a null cell)
        iny
        iny
        cpy #12
        bne @z
        lda p0
        sta f:ba_obj
        lda p0+2
        sta f:ba_obj+2
        lda f:ba_len
        beq @x
        jsr fd_hold             ; the bytearray, while its data is made
        lda f:ba_len
        jsl str_new_l           ; p0 = the data
        lda f:ba_obj
        sta p1
        lda f:ba_obj+2
        sta p1+2
        ldy #8
        lda p0
        sta [p1],y
        ldy #10
        lda p0+2
        sta [p1],y
        ldy #4
        lda f:ba_len
        sta [p1],y
        lda f:ba_zf
        beq @nz
        lda p0                  ; its bytes: the first 0, then the rest
        clc                     ; copied from the one before (ascending)
        adc #6
        sta p1
        lda p0+2
        sta p1+2
        M8
        lda #0
        sta [p1]
        M16
        lda p1
        inc a
        sta p2
        lda p1+2
        sta p2+2
        lda f:ba_len
        dec a
        jsr ba_move
@nz:    jsr fd_drop
        lda f:ba_obj
        sta p0
        lda f:ba_obj+2
        sta p0+2
@x:     rts

; Move A bytes from [p1] to [p2], ascending (so a destination just above
; its source repeats the source's first bytes: a fill), by MVN.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
ba_move:
        cmp #$0000
        beq @x
        sta f:ba_n
        M8
        lda #$54                ; MVN dst, src (the operands as stored)
        sta f:ba_stub
        lda p2+2
        sta f:ba_stub+1
        lda p1+2
        sta f:ba_stub+2
        lda #$6B                ; RTL
        sta f:ba_stub+3
        M16
        ldx p1
        ldy p2
        FRAME_ENTER @te
@c:     lda f:ba_n
        cmp #BA_CHUNK+1
        bcc @last
        lda f:ba_n
        sec
        sbc #BA_CHUNK
        sta f:ba_n
        lda #BA_CHUNK-1
        phb
        jsl ba_stub
        plb
        FRAME_GC @tk
        bra @c
@last:  dec a
        phb
        jsl ba_stub
        plb
@x:     rts

; bytearray(), bytearray(n), bytearray(str[, encoding]), bytearray(b),
; bytearray(iterable of ints): the builtin. A str's bytes are its own
; (Threadsnake's strs are bytes: CPython wants an encoding, a
; deviation); an iterable goes through a list first (a generator: gens.s
; bi_genpl sends it through <via>, so it arrives as one).
; Entry A16 I16 (bi_args, bi_argc), DBR = $FD; exit A16 I16, r0 the new
; bytearray. Everything but the VM registers clobbered.
ba_new:
        ldx #0
        ldy #2
        jsl bi_nargs_l
        lda bi_argc
        bne @arg
        lda #0
        jsr ba_alloc
        brl @r0
@arg:   lda [bi_args]           ; t0 = the first
        sta t0
        ldy #2
        lda [bi_args],y
        sta t0+2
        lda bi_argc
        cmp #2
        bcc @one
        jsr ba_isstr            ; an encoding needs a str (it is not read:
        bcs @one                ; the bytes are the str's)
        ldx #ed_baenc & $FFFF
        jml ts_raise_fd_l
@one:   lda t0
        lsr a
        bcs @int
        lda t0+2
        bne @heap
        lda t0                  ; True, False: a count of 1 or 0
        cmp #C_TRUE
        beq @int
        cmp #C_FALSE
        beq @int
@conv:  lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        ldx #ed_baconv & $FFFF
        jml ts_raise_fd_l
@int:   jsl bi_int_l            ; m0 = n
        lda m0+2
        bpl @nneg
        ldx #ed_baneg & $FFFF
        jml ts_raise_fd_l
@nneg:  beq @fits
        lda #$FFFF              ; (str_new's MemoryError)
        bra @n
@fits:  lda m0
@n:     jsr ba_alloc
        brl @r0
@heap:  jsr ba_bytes            ; a str or a bytearray: its bytes
        bcc @iter
        lda p1                  ; (held across the allocation: it is the
        pha                     ; argument, a root on the stack)
        lda p1+2
        pha
        lda f:ba_len
        pha
        jsr ba_allocn
        pla
        sta f:ba_len
        pla
        sta p1+2
        pla
        sta p1
        jsr ba_bytes0           ; (the source again: an allocation never moves it)
        jsr ba_dst              ; p2 = the new one's bytes
        lda f:ba_len
        jsr ba_move
        brl @r0p
@iter:  jsr ba_fromit            ; anything else: through a list
@r0p:   lda f:ba_obj
        sta p0
        lda f:ba_obj+2
        sta p0+2
@r0:    lda p0
        sta r0
        lda p0+2
        sta r0+2
        rts

; p0 = ba_obj = a new bytearray of the items of the iterable t0, each an
; int 0-255 (or a bool), through a list of them (ls_extend: its
; TypeError for what isn't iterable); nothing left held.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
ba_fromit:
        lda #0                  ; the list
        jsl ls_new_l
        jsr fd_hold
        lda t0
        sta t1
        lda t0+2
        sta t1+2
        lda p0
        sta p1
        lda p0+2
        sta p1+2
        jsl ls_extend_l         ; (its TypeError: not iterable)
        lda f:gc_tmpn           ; p2 = the list (the newest hold)
        tax
        lda f:gc_tmp-4,x
        sta p2
        lda f:gc_tmp-2,x
        sta p2+2
        ldy #4
        lda [p2],y
        jsr ba_allocn           ; p0 = the bytearray, its length the list's
        jsr fd_hold
        stz m1                  ; m1 = the index
@item:  lda m1
        cmp f:ba_len
        beq @done
        lda f:gc_tmpn           ; the list's cells: the hold before
        tax
        lda f:gc_tmp-8,x
        sta p2
        lda f:gc_tmp-6,x
        sta p2+2
        lda [p2]
        and #$00FF
        jsl sq_cells_l          ; p2 = its cells
        lda m1
        asl a
        asl a
        tay
        lda [p2],y
        sta t0
        iny
        iny
        lda [p2],y
        sta t0+2
        lda m1
        pha
        jsr ba_byte             ; A = the byte (its errors CPython's)
        sta f:ba_v
        pla
        sta m1
        lda f:gc_tmpn
        tax
        lda f:gc_tmp-4,x
        sta p2
        lda f:gc_tmp-2,x
        sta p2+2
        jsr ba_bytes2           ; p1 = its bytes
        ldy m1
        lda f:ba_v
        M8
        sta [p1],y
        M16
        inc m1
        bra @item
@done:  jsr fd_drop
        jsr fd_drop
        lda f:ba_obj
        sta p0
        lda f:ba_obj+2
        sta p0+2
        rts

; Carry set when t0 is a str.
; Entry A16 I16; exit A16 I16. A, p2 clobbered.
ba_isstr:
        jsr ba_type
        cmp #TY_STR
        beq @y
        clc
        rts
@y:     sec
        rts

; A = the heap type of t0 (p2 = t0), or $FFFF for an int or immediate.
; Entry A16 I16; exit A16 I16.
ba_type:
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

; A str or bytearray t0: carry set, p1 = its bytes, ba_len = how many;
; carry clear for anything else.
; Entry A16 I16; exit A16 I16. A, Y, p2 clobbered.
ba_bytes:
        jsr ba_type
ba_bytes0:
        jsr ba_type             ; (again, for a caller that lost p2)
        cmp #TY_STR
        bne @nstr
        ldy #4
        lda [p2],y
        sta f:ba_len
        lda p2
        clc
        adc #6
        sta p1
        lda p2+2
        sta p1+2
        sec
        rts
@nstr:  cmp #TY_BYTES
        beq @ba
        clc
        rts
@ba:    ldy #4
        lda [p2],y
        sta f:ba_len
        jsr ba_bytes2
        sec
        rts

; p1 = the bytes of the bytearray p2 (its length at [p2]+4).
; Entry A16 I16; exit A16 I16. A, Y clobbered.
ba_bytes2:
        ldy #8
        lda [p2],y
        clc
        adc #6
        sta p1
        ldy #10
        lda [p2],y
        sta p1+2
        rts

; p2 = the bytes of the bytearray ba_obj.
; Entry A16 I16; exit A16 I16. A, Y clobbered.
ba_dst: lda p1
        pha
        lda p1+2
        pha
        lda f:ba_obj
        sta p2
        lda f:ba_obj+2
        sta p2+2
        jsr ba_bytes2
        lda p1
        sta p2
        lda p1+2
        sta p2+2
        pla
        sta p1+2
        pla
        sta p1
        rts

; A = the byte t0 is: an int 0-255, or a bool; ValueError for another
; int, TypeError ($FE bi_int's: CPython's) for anything else.
; Entry A16 I16; exit A16 I16. A, X, Y, m0, err_a clobbered.
ba_byte:
        jsl bi_int_l            ; m0 = it
        lda m0+2
        bne @bad
        lda m0
        cmp #256
        bcs @bad
        rts
@bad:   ldx #ed_babyte & $FFFF
        jml ts_raise_fd_l

; A = the index t1 into the bytearray p2 (length at +4), a negative one
; from the end: IndexError out of range; TypeError for a non-int (err_b:
; t1). A bool is 0 or 1.
; Entry A16 I16; exit A16 I16. A, X, Y, m0 clobbered (p2 kept).
ba_index:
        lda t1
        lsr a
        bcs @int
        lda t1+2
        bne @type
        lda t1
        ldx #$0000
        cmp #C_FALSE
        beq @b
        inx
        cmp #C_TRUE
        bne @type
@b:     stx m0
        stz m0+2
        bra @norm
@type:  ldx #ed_baityp & $FFFF
        jml ts_raise_fd_l
@int:   lda t1+2                ; m0 = n << 1 | 1, shifted back, signed
        cmp #$8000
        ror a
        sta m0+2
        lda t1
        ror a
        sta m0
@norm:  lda m0+2
        bpl @pos
        ldy #4                  ; negative: from the end
        lda m0
        clc
        adc [p2],y
        sta m0
        lda m0+2
        adc #0
        sta m0+2
@pos:   lda m0+2
        bne @out
        lda m0
        ldy #4
        cmp [p2],y
        bcs @out
        rts
@out:   ldx #ed_baidx & $FFFF
        jml ts_raise_fd_l

; ---- the operations $FE hands over ------------------------------------

; The next byte of the bytearray iterator p2 (= t0), as ts_next: carry
; set, r0 = it (an int); carry clear, A = 0 at the end.
; Entry A16 I16; exit A16 I16. A, X, Y, t1 clobbered (p1, p2 kept: ts_next's
; callers keep p1).
ba_next:
        lda p1+2
        pha
        lda p1
        pha
        jsr ba_nx
        pla                     ; (carry kept)
        sta p1
        pla
        sta p1+2
        txa                     ; (A: 0 at the end)
        rts
ba_nx:  ldy #14                 ; t1 = the index (b: an int below 65536)
        lda [p2],y
        lsr a
        ldy #12
        lda [p2],y
        ror a
        sta t1
        ldy #8                  ; p1 = the bytearray
        lda [p2],y
        sta p1
        ldy #10
        lda [p2],y
        sta p1+2
        ldy #4
        lda [p1],y
        cmp t1
        beq @end
        bcc @end
        ldy #8                  ; its data
        lda [p1],y
        tax
        ldy #10
        lda [p1],y
        sta p1+2
        txa
        clc
        adc #6
        adc t1
        sta p1
        lda [p1]
        and #$00FF
        sec
        rol a
        sta r0
        stz r0+2
        ldy #12                 ; b += 1 (as a cell)
        lda [p2],y
        clc
        adc #2
        sta [p2],y
        ldy #14
        lda [p2],y
        adc #0
        sta [p2],y
        sec
        rts
@end:   ldx #$0000
        clc
        rts

; r0 = t0[t1], t0 a bytearray (p2 = t0), t1 an int (a bool made one, by
; ts_subscr) or a slice (U3).
; Entry A16 I16; exit A16 I16. A, X, Y, p1, m0 clobbered.
ba_subscr:
        jsr ba_isslice
        bcc @int
        brl ba_getslice
@int:   jsr ba_index
        pha
        jsr ba_bytes2
        ply
        lda [p1],y
        and #$00FF
        sec
        rol a
        sta r0
        stz r0+2
        rts

; t0[t1] = t2, t0 a bytearray (p2 = t0): the index's type, then the
; value, then the index's range, CPython's order.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
ba_setitem:
        jsr ba_isslice
        bcc @int
        brl ba_setslice
@int:   lda t0
        sta f:ba_obj
        lda t0+2
        sta f:ba_obj+2
        lda t1                  ; the index's type
        lsr a
        bcs @ok
        lda t1+2
        bne @bad
        lda t1
        cmp #C_TRUE
        beq @ok
        cmp #C_FALSE
        beq @ok
@bad:   ldx #ed_baityp & $FFFF
        jml ts_raise_fd_l
@ok:    lda t2                  ; the value
        sta t0
        lda t2+2
        sta t0+2
        jsr ba_byte
        sta f:ba_v
        lda f:ba_obj
        sta p2
        lda f:ba_obj+2
        sta p2+2
        jsr ba_index
        pha
        jsr ba_bytes2
        ply
        lda f:ba_v
        M8
        sta [p1],y
        M16
        rts

; Carry set when the bytearrays t0 and t1 hold the same bytes.
; Entry A16 I16; exit A16 I16. A, X, Y, p1, p2, m0 clobbered.
ba_eq:
        jsr ba_bytes            ; p1, ba_len: t0's
        lda f:ba_len
        sta m0
        lda p1
        sta m1
        lda p1+2
        sta m1+2
        lda t1
        sta p2
        lda t1+2
        sta p2+2
        ldy #4
        lda [p2],y
        cmp m0
        bne @no
        tax
        beq @yes
        jsr ba_bytes2           ; p1 = t1's
        ldy #$0000
        M8
@c:     lda [p1],y
        cmp [m1],y
        bne @no8
        iny
        dex
        bne @c
        M16
@yes:   sec
        rts
@no8:   M16
@no:    clc
        rts

; Carry set when t0 is in the bytearray t1: an int (or bool) as a byte
; (ValueError past 0-255), a bytearray or str as a run of bytes (a str is
; bytes here: CPython refuses one, a deviation); TypeError for the rest
; (err_a: t0).
; Entry A16 I16; exit A16 I16. A, X, Y, p1, p2, t2, m0, m1 clobbered.
ba_contains:
        lda t1
        sta f:ba_obj
        lda t1+2
        sta f:ba_obj+2
        jsr ba_bytes            ; a run of bytes: p1, ba_len
        bcs @run
        lda t0
        lsr a
        bcs @byte
        lda t0+2
        bne @type
        lda t0
        cmp #C_TRUE
        beq @byte
        cmp #C_FALSE
        beq @byte
@type:  ldx #ed_babuf & $FFFF
        jml ts_raise_fd_l
@byte:  jsr ba_byte             ; one byte: m0 = it, then look
        sta f:ba_v
        lda f:ba_obj
        sta p2
        lda f:ba_obj+2
        sta p2+2
        ldy #4
        lda [p2],y
        beq @no
        tax
        jsr ba_bytes2
        ldy #$0000
@b:     lda [p1],y
        and #$00FF
        cmp f:ba_v
        beq @yes
        iny
        dex
        bne @b
@no:    clc
        rts
@yes:   sec
        rts
@run:   lda p1                  ; t2 = the needle's bytes, m0 its length
        sta t2
        lda p1+2
        sta t2+2
        lda f:ba_len
        sta m0
        lda f:ba_obj
        sta p2
        lda f:ba_obj+2
        sta p2+2
        ldy #4
        lda [p2],y
        sec
        sbc m0
        bcc @no                 ; longer than the bytearray
        sta m1                  ; m1 = the last place it can start
        lda m0
        beq @yes                ; (the empty run is in every one)
        jsr ba_bytes2           ; p1 = the bytearray's bytes
@try:   ldy #$0000
        M8
@c:     lda [p1],y
        cmp [t2],y
        bne @next
        iny
        cpy m0
        bne @c
        M16
        bra @yes
@next:  M16
        lda m1
        beq @no
        dec m1
        inc p1
        bra @try

; ---- slices, del, + and *, the methods (U3) -----------------------------

; Carry set when t1 is a slice.
; Entry A16 I16; exit A16 I16. A clobbered.
ba_isslice:
        lda t1
        and #$0003
        bne @no
        lda t1+2
        beq @no
        lda [t1]
        and #$00FF
        cmp #TY_SLICE
        bne @no
        sec
        rts
@no:    clc
        rts

; The slice t1 over the bytearray t0: $FE's sl_indices (sl_start,
; sl_step, sl_n; its errors CPython's).
; Entry A16 I16; exit A16 I16. A, X, Y, p2, m0, m1, mp clobbered.
ba_slen:
        lda t0
        sta p2
        lda t0+2
        sta p2+2
        ldy #4
        lda [p2],y
        sta f:sl_len
        lda #$0000
        sta f:sl_len+2
        jsl sl_indices_l
        rts

; p1 = the bytes of the bytearray t0, from sl_start.
; Entry A16 I16; exit A16 I16. A, Y, p2 clobbered.
ba_from:
        lda t0
        sta p2
        lda t0+2
        sta p2+2
        jsr ba_bytes2
        lda p1
        clc
        adc f:sl_start
        sta p1
        rts

; r0 = t0[t1], t1 a slice: a new bytearray.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
ba_getslice:
        jsr ba_slen
        lda f:sl_n
        jsr ba_allocn           ; (t0: the operand, a root on the stack)
        jsr ba_from
        jsr ba_dst
        lda f:sl_step+2         ; by 1: one move
        bne @step
        lda f:sl_step
        cmp #1
        bne @step
        lda f:sl_n
        jsr ba_move
        bra @r
@step:  lda f:sl_n              ; else a byte at a time, p1 by the step
        beq @r
        sta f:ba_k
        ldy #$0000
@l:     M8
        lda [p1]
        sta [p2],y
        M16
        iny
        lda p1
        clc
        adc f:sl_step
        sta p1
        lda f:ba_k
        dec a
        sta f:ba_k
        bne @l
@r:     brl ba_r0obj

; t0[t1] = t2, t1 a slice: the value's bytes (a bytearray's or str's as
; they are, unless it is t0 itself under a step; else an iterable of
; ints, made a bytearray first), as many as the slice has: a different
; number is ValueError, under a step as CPython's, and by 1 too (a slice
; never changes a bytearray's size: Maddy's decision 1, a deviation).
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
ba_setslice:
        lda t0
        sta f:ba_s
        sta p0
        lda t0+2
        sta f:ba_s+2
        sta p0+2
        lda t1
        sta f:ba_sl
        lda t1+2
        sta f:ba_sl+2
        jsr fd_hold             ; the target (1)
        lda t2
        sta t0
        lda t2+2
        sta t0+2
        cmp f:ba_s+2            ; itself: a copy first
        bne @own
        lda t2
        cmp f:ba_s
        beq @conv
@own:   jsr ba_bytes
        bcc @conv
        lda t0                  ; (held too, so both paths drop two)
        sta p0
        lda t0+2
        sta p0+2
        jsr fd_hold
        bra @have
@conv:  jsr ba_fromit           ; p0 = its bytes, a new bytearray
        jsr fd_hold
        lda p0
        sta t0
        lda p0+2
        sta t0+2
        jsr ba_bytes
@have:  lda p1                  ; the source: ba_src, ba_t bytes
        sta f:ba_src
        lda p1+2
        sta f:ba_src+2
        lda f:ba_len
        sta f:ba_t
        lda f:ba_s
        sta t0
        lda f:ba_s+2
        sta t0+2
        lda f:ba_sl
        sta t1
        lda f:ba_sl+2
        sta t1+2
        jsr ba_slen
        lda f:sl_n
        cmp f:ba_t
        beq @fits
        lda f:ba_t              ; "attempt to assign bytes of size 3 to
        sta err_n               ; (extended) slice of size 2"
        lda f:sl_n
        sta err_b
        stz err_b+2
        ldx #ed_baxsz & $FFFF
        lda f:sl_step+2
        bne @err
        lda f:sl_step
        cmp #1
        bne @err
        ldx #ed_basz & $FFFF
@err:   jml ts_raise_fd_l
@fits:  jsr ba_from             ; p2 = the target's bytes from the start
        lda p1
        sta p2
        lda p1+2
        sta p2+2
        lda f:ba_src
        sta p1
        lda f:ba_src+2
        sta p1+2
        lda f:sl_step+2
        bne @step
        lda f:sl_step
        cmp #1
        bne @step
        lda f:sl_n
        jsr ba_move
        bra @x
@step:  lda f:sl_n              ; a byte at a time, p2 by the step
        beq @x
        sta f:ba_k
        ldy #$0000
@l:     M8
        lda [p1],y
        sta [p2]
        M16
        iny
        lda p2
        clc
        adc f:sl_step
        sta p2
        lda f:ba_k
        dec a
        sta f:ba_k
        bne @l
@x:     jsr fd_drop
        jmp fd_drop

; del t0[t1], t0 a bytearray: an index's byte goes, the rest moving down;
; a slice only when it is empty (a non-empty one would change the size:
; ValueError, a deviation).
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
ba_delitem:
        jsr ba_isslice
        bcc @idx
        jsr ba_slen
        lda f:sl_n
        beq @x
        ldx #ed_badel & $FFFF
        jml ts_raise_fd_l
@idx:   lda t0
        sta p2
        lda t0+2
        sta p2+2
        jsr ba_index
        jmp ba_remove
@x:     rts

; Byte A of the bytearray p2 goes; those after it move down one.
; Entry A16 I16; exit A16 I16. A, X, Y, p1, p2 clobbered.
ba_remove:
        pha
        jsr ba_bytes2           ; p1 = its bytes
        ldy #4
        lda [p2],y
        dec a
        sta [p2],y              ; the new length
        sec
        sbc 1,s                 ; A = how many move
        tax
        pla
        clc
        adc p1
        sta p2                  ; to the byte's place,
        lda p1+2
        sta p2+2
        lda p2
        inc a
        sta p1                  ; from the one after
        txa
        jmp ba_move

; The bytearray ba_obj gets room for A bytes (its bytes copied to new
; data when it has less: A + A/8 + 16, at most STR_MAX).
; Entry A16 I16; exit A16 I16. A, X, Y, p0, p1, p2 clobbered.
ba_reserve:
        sta f:ba_k
        lda f:ba_obj
        sta p2
        lda f:ba_obj+2
        sta p2+2
        ldy #10                 ; the room: its data's length
        lda [p2],y
        beq @grow
        sta p1+2
        ldy #8
        lda [p2],y
        sta p1
        ldy #4
        lda [p1],y
        cmp f:ba_k
        bcs @x
@grow:  lda f:ba_k
        lsr a
        lsr a
        lsr a
        clc
        adc #16
        adc f:ba_k
        bcs @max
        cmp #STR_MAX+1
        bcc @n
@max:   lda f:ba_k              ; (at most STR_MAX, or what was asked:
        cmp #STR_MAX+1          ; str_new's MemoryError past it)
        bcs @n
        lda #STR_MAX
@n:     jsl str_new_l           ; p0 = the new data
        lda f:ba_obj
        sta p2
        lda f:ba_obj+2
        sta p2+2
        jsr ba_bytes2           ; p1 = the bytes now
        ldy #4
        lda [p2],y
        pha
        lda p0
        clc
        adc #6
        sta p2
        lda p0+2
        sta p2+2
        pla
        jsr ba_move
        lda f:ba_obj
        sta p2
        lda f:ba_obj+2
        sta p2+2
        ldy #8
        lda p0
        sta [p2],y
        ldy #10
        lda p0+2
        sta [p2],y
@x:     rts

; Append A bytes from [p1] to the bytearray ba_obj (p1 may be its own:
; the new data is made before they are read, and the old stays until the
; next allocation).
; Entry A16 I16; exit A16 I16. A, X, Y, p0, p1, p2 clobbered.
ba_addbytes:
        sta f:ba_t
        lda p1
        sta f:ba_src
        lda p1+2
        sta f:ba_src+2
        lda f:ba_obj
        sta p2
        lda f:ba_obj+2
        sta p2+2
        ldy #4
        lda [p2],y
        clc
        adc f:ba_t
        bcc @fit
        lda #$FFFF              ; (str_new's MemoryError)
@fit:   jsr ba_reserve
        lda f:ba_obj
        sta p2
        lda f:ba_obj+2
        sta p2+2
        jsr ba_bytes2
        ldy #4
        lda [p2],y
        pha
        clc
        adc f:ba_t
        sta [p2],y              ; the new length
        pla
        clc
        adc p1
        sta p2                  ; to its end,
        lda p1+2
        sta p2+2
        lda f:ba_src
        sta p1
        lda f:ba_src+2
        sta p1+2
        lda f:ba_t
        jmp ba_move

; r0 = ba_obj.
ba_r0obj:
        lda f:ba_obj
        sta r0
        lda f:ba_obj+2
        sta r0+2
        rts

; t0 <err_op> t1, t0 a bytearray (ts_binary's; bin_inpl for += and *=,
; which change it in place): + a bytearray or str, * an int, < <= > >=
; another bytearray. Carry set: r0 the result; carry clear: not one of
; these, ts_binary's own error (or ==, its own).
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
ba_binary:
        lda err_op
        cmp #B_ADD
        bne @nadd
        brl @add
@nadd:  cmp #B_MUL
        bne @nmul
        brl @mul
@nmul:  cmp #B_LT
        bcc @not
        cmp #B_GE+1
        bcs @not
        jsr ba_t1               ; < <= > >=: another bytearray only
        cmp #TY_BYTES
        beq @cmp
@not:   clc
        rts
@cmp:   lda t0                  ; m1 = t0's bytes, m0 its length
        sta p2
        lda t0+2
        sta p2+2
        jsr ba_bytes2
        lda p1
        sta m1
        lda p1+2
        sta m1+2
        ldy #4
        lda [p2],y
        sta m0
        lda t1                  ; p1 = t1's, m0+2 its length
        sta p2
        lda t1+2
        sta p2+2
        jsr ba_bytes2
        ldy #4
        lda [p2],y
        sta m0+2
        ldx #$0000              ; X: -1, 0, 1 as t0 is below, equal, above
        ldy #$0000
@c:     cpy m0
        beq @len
        cpy m0+2
        beq @len
        lda [m1],y
        and #$00FF
        sta f:ba_v
        lda [p1],y
        and #$00FF
        cmp f:ba_v
        bne @diff
        iny
        bra @c
@diff:  bcc @above              ; t1's byte below t0's
        dex
        bra @op
@above: inx
        bra @op
@len:   lda m0
        cmp m0+2
        beq @op
        bcc @below
        inx
        bra @op
@below: dex
@op:    lda err_op              ; X against the operation
        cmp #B_LT
        bne @nlt
        cpx #$FFFF
        beq @t
        bra @f
@nlt:   cmp #B_LE
        bne @nle
        cpx #1
        bne @t
        bra @f
@nle:   cmp #B_GT
        bne @ge
        cpx #1
        beq @t
        bra @f
@ge:    cpx #$FFFF
        bne @t
@f:     lda #C_FALSE
        bra @b
@t:     lda #C_TRUE
@b:     sta r0
        stz r0+2
        sec
        rts
@add:   lda t0                  ; + : t1's bytes (a bytearray or str)
        pha
        lda t0+2
        pha
        lda t1
        sta t0
        lda t1+2
        sta t0+2
        jsr ba_bytes
        pla
        sta t0+2
        pla
        sta t0
        bcs @addok
        ldx #ed_bacat & $FFFF   ; (err_b: t1)
        jml ts_raise_fd_l
@addok: lda f:bin_inpl
        beq @cat
        lda t0                  ; += : in place
        sta f:ba_obj
        lda t0+2
        sta f:ba_obj+2
        lda f:ba_len
        jsr ba_addbytes
        brl @self
@cat:   lda f:ba_len            ; a new one: t0's, then t1's
        sta f:ba_t
        lda t0
        sta p2
        lda t0+2
        sta p2+2
        ldy #4
        lda [p2],y
        clc
        adc f:ba_t
        bcc @n
        lda #$FFFF
@n:     jsr ba_allocn         ; (no allocation after: its room is there)
        lda f:ba_obj
        sta p0
        lda f:ba_obj+2
        sta p0+2
        ldy #4
        lda #$0000
        sta [p0],y              ; (filled from empty)
        lda t0
        sta p2
        lda t0+2
        sta p2+2
        jsr ba_bytes2
        ldy #4
        lda [p2],y
        jsr ba_addbytes
        lda t0
        pha
        lda t0+2
        pha
        lda t1
        sta t0
        lda t1+2
        sta t0+2
        jsr ba_bytes
        pla
        sta t0+2
        pla
        sta t0
        lda f:ba_len
        jsr ba_addbytes
        sec
        brl ba_r0obj
@mul:   lda t1                  ; * : an int (or bool) only
        lsr a
        bcs @mint
        lda t1+2
        bne @mbad
        lda t1
        cmp #C_TRUE
        beq @mint
        cmp #C_FALSE
        beq @mint
@mbad:  ldx #ed_bamul & $FFFF   ; (err_b: t1)
        jml ts_raise_fd_l
@mint:  lda t0
        pha
        lda t0+2
        pha
        lda t1
        sta t0
        lda t1+2
        sta t0+2
        jsl bi_int_l            ; m0 = n
        pla
        sta t0+2
        pla
        sta t0
        lda m0+2
        bpl @npos
        stz m0                  ; negative: none
        stz m0+2
@npos:  lda t0                  ; m1 = the length; mp = how many in all
        sta p2
        lda t0+2
        sta p2+2
        ldy #4
        lda [p2],y
        sta f:ba_t
        sta m1
        stz m1+2
        jsl umul32_l
        lda mp+2
        ora mp+4
        ora mp+6
        beq @tot
        lda #$FFFF              ; (MemoryError)
        sta mp
@tot:   lda f:bin_inpl
        bne @imul
        lda mp                  ; a new one: the bytes once, then again
        jsr ba_allocn           ; and again (an overlapping move)
        lda f:ba_obj
        sta p2
        lda f:ba_obj+2
        sta p2+2
        jsr ba_rep
        sec
        brl ba_r0obj
@imul:  lda t0                  ; *= : new data for it, the same way
        sta f:ba_obj
        lda t0+2
        sta f:ba_obj+2
        lda mp
        sta f:ba_len
        jsr ba_reserve
        lda f:ba_obj
        sta p2
        lda f:ba_obj+2
        sta p2+2
        jsr ba_rep
@self:  lda t0
        sta r0
        lda t0+2
        sta r0+2
        sec
        rts

; The bytearray p2 (its room ba_len at least) is t0's ba_t bytes repeated
; to ba_len: t0's at its start (when it isn't t0), then one move that
; overlaps itself, each byte copied from ba_t before it.
; Entry A16 I16; exit A16 I16. A, X, Y, p1, p2 clobbered.
ba_rep: ldy #4
        lda f:ba_len
        sta [p2],y
        beq @x
        lda f:ba_t
        beq @x                  ; (nothing to repeat: room only)
        lda p2+2
        pha
        lda p2
        pha
        jsr ba_bytes2           ; p1 = its bytes
        lda p1
        sta f:ba_src
        lda p1+2
        sta f:ba_src+2
        lda t0
        sta p2
        lda t0+2
        sta p2+2
        jsr ba_bytes2           ; p1 = t0's bytes
        pla
        sta p2
        pla
        sta p2+2
        lda f:ba_src+2
        cmp p1+2
        bne @copy
        lda f:ba_src
        cmp p1
        beq @rep                ; (t0 itself: its bytes are there)
@copy:  lda f:ba_src
        sta p2
        lda f:ba_src+2
        sta p2+2
        lda f:ba_t
        jsr ba_move
@rep:   lda f:ba_src            ; the rest, from ba_t bytes back
        sta p1
        clc
        adc f:ba_t
        sta p2
        lda f:ba_src+2
        sta p1+2
        sta p2+2
        lda f:ba_len
        sec
        sbc f:ba_t
        jmp ba_move
@x:     rts

; A = the heap type of t1 ($FFFF: none).
; Entry A16 I16; exit A16 I16. A, p2 clobbered.
ba_t1:  lda t0
        pha
        lda t0+2
        pha
        lda t1
        sta t0
        lda t1+2
        sta t0+2
        jsr ba_type
        tax
        pla
        sta t0+2
        pla
        sta t0
        txa
        rts

; bytearray.append(x): one byte at its end.
; Entry A16 I16 (bi_args: self, x); exit A16 I16, r0 None.
ba_append:
        jsl mt_one_l
        ldy #4
        lda [bi_args],y
        sta t0
        ldy #6
        lda [bi_args],y
        sta t0+2
        jsr ba_byte
        sta f:ba_v
        jsr ba_self             ; ba_obj = self
        lda #1
        sta f:ba_t
        jsr ba_selfend          ; room for one more; p2 = where it goes
        lda f:ba_v
        M8
        sta [p2]
        M16
        brl ba_none

; ba_obj = self (bi_args' first).
; Entry A16 I16; exit A16 I16. A, Y clobbered.
ba_self:
        lda [bi_args]
        sta f:ba_obj
        ldy #2
        lda [bi_args],y
        sta f:ba_obj+2
        rts

; ba_obj gets room for ba_t more bytes, its length grows by them, and p2
; = where they go.
; Entry A16 I16; exit A16 I16. A, X, Y, p0, p1, p2 clobbered.
ba_selfend:
        lda f:ba_obj
        sta p2
        lda f:ba_obj+2
        sta p2+2
        ldy #4
        lda [p2],y
        clc
        adc f:ba_t
        bcc @fit
        lda #$FFFF
@fit:   jsr ba_reserve
        lda f:ba_obj
        sta p2
        lda f:ba_obj+2
        sta p2+2
        jsr ba_bytes2
        ldy #4
        lda [p2],y
        pha
        clc
        adc f:ba_t
        sta [p2],y
        pla
        clc
        adc p1
        sta p2
        lda p1+2
        sta p2+2
        rts

; bytearray.extend(iterable): its bytes at the end (a bytearray's or
; str's as they are; else ints, through ba_fromit); an int or another
; immediate: CPython's TypeError.
; Entry A16 I16 (bi_args: self, it); exit A16 I16, r0 None.
ba_extend:
        jsl mt_one_l
        ldy #4
        lda [bi_args],y
        sta t0
        ldy #6
        lda [bi_args],y
        sta t0+2
        bne @heap
        lda t0
        sta err_a
        stz err_a+2
        ldx #ed_baext & $FFFF
        jml ts_raise_fd_l
@heap:  lda t0
        lsr a
        bcc @obj
        sta err_a               ; (an int: its cell)
        lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        ldx #ed_baext & $FFFF
        jml ts_raise_fd_l
@obj:   jsr ba_bytes
        bcs @have
        jsr ba_fromit           ; ints: a bytearray of them (held)
        jsr fd_hold
        lda p0
        sta t0
        lda p0+2
        sta t0+2
        jsr ba_bytes
        jsr ba_self
        lda f:ba_len
        jsr ba_addbytes
        jsr fd_drop
        brl ba_none
@have:  jsr ba_self
        lda f:ba_len
        jsr ba_addbytes
        brl ba_none

; bytearray.pop(i=-1): byte i (an int), taken out.
; Entry A16 I16 (bi_args: self[, i]); exit A16 I16, r0 the byte.
ba_pop:
        ldx #0
        ldy #1
        jsl mt_range_l
        lda #$FFFF              ; i: -1 unless given
        sta m0
        sta m0+2
        lda bi_argc
        cmp #2
        bcc @have
        ldy #4
        lda [bi_args],y
        sta t0
        ldy #6
        lda [bi_args],y
        sta t0+2
        jsl bi_int_l
@have:  jsr ba_self
        lda f:ba_obj
        sta p2
        lda f:ba_obj+2
        sta p2+2
        ldy #4
        lda [p2],y
        bne @some
        ldx #ed_bapope & $FFFF
        jml ts_raise_fd_l
@some:  lda m0+2                ; negative: from the end
        bpl @pos
        lda m0
        clc
        adc [p2],y
        sta m0
        lda m0+2
        adc #0
        sta m0+2
@pos:   lda m0+2
        bne @out
        lda m0
        cmp [p2],y
        bcc @in
@out:   ldx #ed_bapopi & $FFFF
        jml ts_raise_fd_l
@in:    jsr ba_bytes2
        ldy m0
        lda [p1],y
        and #$00FF
        sec
        rol a
        sta r0
        stz r0+2
        lda m0
        jsr ba_remove
        rts

; bytearray.clear(): none left (the room stays).
; Entry A16 I16 (bi_args: self); exit A16 I16, r0 None.
ba_clear:
        jsl mt_none_l
        jsr ba_self
        lda f:ba_obj
        sta p2
        lda f:ba_obj+2
        sta p2+2
        ldy #4
        lda #$0000
        sta [p2],y
ba_none:
        lda #C_NONE
        sta r0
        stz r0+2
        rts

; bytearray.copy(): a new one, the same bytes.
; Entry A16 I16 (bi_args: self); exit A16 I16, r0 the copy.
ba_copy:
        jsl mt_none_l
        lda [bi_args]
        sta t0
        ldy #2
        lda [bi_args],y
        sta t0+2
        jsr ba_bytes            ; ba_len
        lda f:ba_len
        jsr ba_allocn
        jsr ba_bytes0           ; (t0 again)
        jsr ba_dst
        lda f:ba_len
        jsr ba_move
        brl ba_r0obj

; ---- block peek and poke (U4) -----------------------------------------

; peek(address, n): a new bytearray of the n bytes from address. A span
; on the I/O page is refused (a read there is a soft switch), checked
; whole before a byte is read.
; Entry A16 I16 (bi_args: address, n); exit A16 I16, r0 the bytearray.
bk_peek:
        jsr bk_addr             ; bk_a
        ldy #4                  ; n
        lda [bi_args],y
        sta t0
        ldy #6
        lda [bi_args],y
        sta t0+2
        jsl bi_int_l
        lda m0+2
        bpl @nneg
        ldx #ed_baneg & $FFFF
        jml ts_raise_fd_l
@nneg:  beq @fits
        lda #$FFFF              ; (MemoryError)
        sta m0
@fits:  lda m0
        sta f:ba_t
        lda #0
        jsr bk_check
        lda f:ba_t
        jsr ba_allocn
        lda f:bk_a
        sta p1
        lda f:bk_a+2
        sta p1+2
        lda f:ba_obj
        sta p2
        lda f:ba_obj+2
        sta p2+2
        jsr ba_bytes2           ; p1 = its bytes: the destination
        lda p1
        sta p2
        lda p1+2
        sta p2+2
        lda f:bk_a
        sta p1
        lda f:bk_a+2
        sta p1+2
        lda f:ba_t
        jsr bk_move
        brl ba_r0obj

; poke(address, data), data a bytearray or str: its bytes from address,
; every protected span refused, checked whole before a byte moves. Carry
; clear (nothing done) when data is something else: poke's byte.
; Entry A16 I16 (bi_args: address, data); exit A16 I16, r0 None.
bk_poke:
        ldy #4
        lda [bi_args],y
        sta t0
        ldy #6
        lda [bi_args],y
        sta t0+2
        jsr ba_bytes
        bcs @bytes
        rts
@bytes: lda f:ba_len
        sta f:ba_t
        jsr bk_addr
        lda #1
        jsr bk_check
        ldy #4                  ; the data's bytes again (bi_int took t0)
        lda [bi_args],y
        sta t0
        ldy #6
        lda [bi_args],y
        sta t0+2
        jsr ba_bytes
        lda f:bk_a
        sta p2
        lda f:bk_a+2
        sta p2+2
        lda f:ba_t
        jsr bk_move
        jsr ba_none
        sec
        rts

; bk_a = the address (the first argument): an int, 0 - $FFFFFF.
; Entry A16 I16; exit A16 I16. A, X, Y, t0, m0 clobbered.
bk_addr:
        lda [bi_args]
        sta t0
        ldy #2
        lda [bi_args],y
        sta t0+2
        jsl bi_int_l
        lda m0+2
        cmp #$0100
        bcs bk_past
        sta f:bk_a+2
        lda m0
        sta f:bk_a
        rts
; ValueError: past $FFFFFF ($FC's message, poke's own).
bk_past:
        ldx #ec_address & $FFFF
        jml ts_raise_fc_l

; Refuse the span bk_a .. bk_a + ba_t if it touches a protected one
; (A = 1, a poke: every span in bk_spans; 0, a peek: the I/O page's).
; Entry A16 I16; exit A16 I16. A, X clobbered.
bk_check:
        sta f:bk_w
        lda f:ba_t
        beq @x                  ; (nothing touched)
        clc
        adc f:bk_a
        sta f:bk_e
        lda f:bk_a+2
        adc #0
        sta f:bk_e+2
        cmp #$0100              ; past $FFFFFF (an end of $1000000 is the top)
        bcc @in
        bne bk_past
        lda f:bk_e
        bne bk_past
@in:    ldx #$0000
@s:     lda bk_spans+8,x        ; (0: the end)
        beq @x
        lda bk_spans+10,x       ; a peek: the I/O page's only
        and #$00FF
        ora f:bk_w
        beq @next
        lda f:bk_a              ; overlap: a < end and e > start
        cmp bk_spans+4,x
        lda f:bk_a+2
        sbc bk_spans+6,x
        bcs @next
        lda bk_spans,x
        cmp f:bk_e
        lda bk_spans+2,x
        sbc f:bk_e+2
        bcs @next
        lda bk_spans+8,x
        tax
        jml ts_raise_fd_l
@next:  txa
        clc
        adc #12
        tax
        bra @s
@x:     rts

; The protected spans: start, end (4 each), the message, 1 when a peek is
; refused there too (the I/O page).
bk_spans:
        .dword $000000, $000100
        .word ed_bkzp & $FFFF, 0
        .dword $000100, $000400
        .word ed_bkstk & $FFFF, 0
        .dword $000800, $002000
        .word ed_bkvm & $FFFF, 0
        .dword $00C000, $00D000
        .word ed_bkio & $FFFF, 1
        .dword $01C000, $01D000
        .word ed_bkio & $FFFF, 1
        .dword $020000, $050000
        .word ed_bkb2 & $FFFF, 0
        .dword $050000, $E00000
        .word ed_bkb5 & $FFFF, 0
        .dword $E0C000, $E0D000
        .word ed_bkio & $FFFF, 1
        .dword $E1C000, $E1D000
        .word ed_bkio & $FFFF, 1
        .dword 0, 0
        .word 0, 0

; Move A bytes from [p1] to [p2], either side crossing a bank's end: one
; MVN per piece that stays inside both banks.
; Entry A16 I16; exit A16 I16. A, X, Y, p1, p2 clobbered.
bk_move:
        sta f:ba_k              ; bytes left
@piece: lda f:ba_k
        beq @x
        sta f:bk_e              ; bk_e: this piece, at most what's left,
        lda #$0000              ; and the room to p1's bank's end
        sec                     ; ($0000: all 65536)
        sbc p1
        beq @r2
        cmp f:bk_e
        bcs @r2
        sta f:bk_e
@r2:    lda #$0000              ; and to p2's
        sec
        sbc p2
        beq @go
        cmp f:bk_e
        bcs @go
        sta f:bk_e
@go:    lda f:ba_k
        sec
        sbc f:bk_e
        sta f:ba_k
        lda f:bk_e
        jsr ba_move             ; (its count is ba_n's)
        lda f:bk_e              ; past the piece, banks and all
        clc
        adc p1
        sta p1
        lda p1+2
        adc #0
        sta p1+2
        lda f:bk_e
        clc
        adc p2
        sta p2
        lda p2+2
        adc #0
        sta p2+2
        bra @piece
@x:     rts

; Print repr(t0), t0 a bytearray: bytearray(b'...') as CPython writes
; one: "..." when it holds a ' and no ", a ' escaped either way, \t \n
; \r \\ and \xNN for the rest outside ' ' .. '~'.
; Entry A16 I16; exit A16 I16. A, X, Y, p1, p2, m0 clobbered.
ba_print:
        jsr ba_bytes            ; p1, ba_len
        ldx #s_bahead & $FFFF
        jsr ba_puts
        lda #$0027              ; the quote: ' unless ' and no "
        sta f:ba_q
        ldy #$0000
        ldx #$0000              ; bit 0: a ', bit 1: a "
@scan:  tya
        cmp f:ba_len
        beq @pick
        lda [p1],y
        and #$00FF
        cmp #$0027
        bne @nq
        txa
        ora #1
        tax
@nq:    cmp #'"'
        bne @nd
        txa
        ora #2
        tax
@nd:    iny
        bra @scan
@pick:  cpx #1
        bne @q
        lda #'"'
        sta f:ba_q
@q:     lda f:ba_q
        jsl ts_putc_l
        stz m0                  ; m0 = the index
@c:     lda m0
        cmp f:ba_len
        beq @end
        tay
        lda [p1],y
        and #$00FF
        cmp #$005C              ; \\ and \'
        beq @esc
        cmp #$0027
        beq @esc
        ldx #'t'
        cmp #9
        beq @named
        ldx #'n'
        cmp #10
        beq @named
        ldx #'r'
        cmp #13
        beq @named
        cmp #' '
        bcc @hex
        cmp #$7F
        bcs @hex
        jsl ts_putc_l
        bra @next
@esc:   pha
        lda #$005C
        jsl ts_putc_l
        pla
        jsl ts_putc_l
        bra @next
@named: phx
        lda #$005C
        jsl ts_putc_l
        pla
        jsl ts_putc_l
        bra @next
@hex:   pha
        lda #$005C
        jsl ts_putc_l
        lda #'x'
        jsl ts_putc_l
        lda 1,s
        lsr a
        lsr a
        lsr a
        lsr a
        jsr ba_hexd
        pla
        and #$000F
        jsr ba_hexd
@next:  inc m0
        brl @c
@end:   lda f:ba_q
        jsl ts_putc_l
        lda #')'
        jsl ts_putc_l
        rts

; Print the hex digit A (0-15), lower case.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered (p1, m0 kept).
ba_hexd:
        cmp #10
        bcc @d
        adc #'a'-10-'0'-1       ; (carry set)
@d:     adc #'0'
        jsl ts_putc_l
        rts

; Print the zero-ended text at X ($FD).
; Entry A16 I16; exit A16 I16. A, X clobbered.
ba_puts:
@l:     lda a:0,x
        and #$00FF
        beq @x
        phx
        jsl ts_putc_l
        plx
        inx
        bra @l
@x:     rts

s_bahead: .byte "bytearray(b",0

ed_baidx:  .byte "IndexError: bytearray index out of range",0
ed_baityp: .byte "TypeError: bytearray indices must be integers or slices, not ",3,0
ed_babyte: .byte "ValueError: byte must be in range(0, 256)",0
ed_baneg:  .byte "ValueError: negative count",0
ed_baconv: .byte "TypeError: cannot convert '",2,"' object to bytearray",0
ed_baenc:  .byte "TypeError: encoding without a string argument",0
ed_babuf:  .byte "TypeError: a bytes-like object is required, not '",2,"'",0
ed_basz:   .byte "ValueError: attempt to assign bytes of size ",5," to slice of size ",6,0
ed_baxsz:  .byte "ValueError: attempt to assign bytes of size ",5," to extended slice of size ",6,0
ed_badel:  .byte "ValueError: a bytearray's slice can't be deleted (that would change its size)",0
ed_bacat:  .byte "TypeError: can't concat ",3," to bytearray",0
ed_bamul:  .byte "TypeError: can't multiply sequence by non-int of type '",3,"'",0
ed_baext:  .byte "TypeError: can't extend bytearray with ",2,0
ed_bapope: .byte "IndexError: pop from empty bytearray",0
ed_bapopi: .byte "IndexError: pop index out of range",0
ed_bkzp:   .byte "ValueError: ",1,"() refused: $0000-$00FF is the zero page",0
ed_bkstk:  .byte "ValueError: ",1,"() refused: $0100-$03FF is the stack and the input line",0
ed_bkvm:   .byte "ValueError: ",1,"() refused: $0800-$1FFF is Threadsnake's registers and stack",0
ed_bkio:   .byte "ValueError: ",1,"() refused: $C000-$CFFF is the I/O page",0
ed_bkb2:   .byte "ValueError: ",1,"() refused: banks $02-$04 are Threadsnake's program, compiler and names",0
ed_bkb5:   .byte "ValueError: ",1,"() refused: banks $05-$DF are Threadsnake's names and heap",0
