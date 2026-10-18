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
BA_END     = ba_q + 2
        .assert BA_END <= $032100, "bytearray's state runs past graphics' region"

; ---- making one ---------------------------------------------------------

; p0 = a new bytearray of A bytes (and room for exactly them), every byte
; 0; ba_obj = p0 too. MemoryError past STR_MAX.
; Entry A16 I16; exit A16 I16. A, X, Y, p1, p2 clobbered.
ba_alloc:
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
        jsr fd_drop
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
        jsr ba_alloc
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
@iter:  lda #0                  ; anything else: a list of it first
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
        jsr ba_alloc            ; p0 = the bytearray, its length the list's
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
@r0p:   lda f:ba_obj
        sta p0
        lda f:ba_obj+2
        sta p0+2
@r0:    lda p0
        sta r0
        lda p0+2
        sta r0+2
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
        jsr ba_index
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
        lda t0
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
