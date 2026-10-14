; =====================================================================
; Formatting (T5): str % args (U1), in bank $FC (DBR = $FC) as the
; plan's "new cold code is born in $FC". A formatted str is built whole
; in the capture (cap_buf, TSF_CAPTURE), each piece where it lands:
; %s prints its value there (ts_print_value), an int's digits go there,
; and a piece's padding is put in after, so nothing is built twice. The
; capture is closed inside one routine, as every capture is (T4's rule:
; no frame runs with one open); a raise drops it (ts_err_begin).
;
; Everything here only reads until the str is made, so redoing the op
; from its start (path 2, U5) repeats nothing. Until U5 builds that, an
; instance a piece needs to print or index meets ts_frame_needed with
; no record: the loud SystemError, never wrong output (NOPL format).
; =====================================================================

; ---- the capture --------------------------------------------------------------

; Append the character in A's low byte to the capture: MemoryError past
; the longest str there can be.
; Entry A16 I16; exit A16 I16. X clobbered.
fm_putc: ldx cap_n
        cpx #CAP_END
        bcs fm_full
        M8
        sta f:cap_buf,x
        M16
        inc cap_n
        rts
fm_full: ldx #ec_memory & $FFFF
        jml ts_raise_fc_l

; Put A characters X (the fill, its low byte) into the capture at Y,
; moving what is from Y on up to make room.
; Entry A16 I16; exit A16 I16. A, X, Y, m0, m1 clobbered.
fm_ins: sta m0
        stx m1
        tya
        sta m1+2                ; (where)
        lda cap_n
        clc
        adc m0
        bcs fm_full
        cmp #CAP_END+1
        bcs fm_full
        ldx cap_n               ; from the end down: [x - 1] to [x - 1 + n]
        sta cap_n
        tay
        M8
@mv:    cpx m1+2
        beq @fill
        dex
        dey
        lda f:cap_buf,x
        phx
        tyx
        sta f:cap_buf,x
        plx
        bra @mv
@fill:  ldy m0
        lda m1
@f:     cpy #$0000
        beq @x
        sta f:cap_buf,x
        inx
        dey
        bra @f
@x:     M16
        rts

; Reverse the capture from A to its end.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
fm_rev: tax
        ldy cap_n
        M8
@l:     dey
        sty m0
        cpx m0
        bcs @x
        lda f:cap_buf,x
        pha
        phx
        tyx
        lda f:cap_buf,x
        plx
        sta f:cap_buf,x
        pla
        phx
        tyx
        sta f:cap_buf,x
        plx
        inx
        bra @l
@x:     M16
        rts

; ---- one piece's layout -----------------------------------------------------------

; Put A characters of fm_fill into the capture at Y (fm_ins).
; Entry A16 I16; exit A16 I16. A, X, Y, m0, m1 clobbered.
fm_insf: pha
        lda f:fm_fill
        tax
        pla
        jmp fm_ins

; Pad the piece from fm_mark to fm_wid with fm_fill, as fm_align says:
; < after it, ^ the smaller half before and the rest after, anything
; else before it.
; Entry A16 I16; exit A16 I16. A, X, Y, m0, m1 clobbered.
fm_pad: lda cap_n
        sec
        sbc f:fm_mark
        cmp f:fm_wid
        bcs @x
        eor #$FFFF
        sec
        adc f:fm_wid
        pha                     ; 1,s: how many
        lda f:fm_align
        cmp #'<'
        beq @after
        cmp #'^'
        bne @before
        lda 1,s
        lsr a
        pha                     ; 1,s: the half before
        lda f:fm_mark
        tay
        lda 1,s
        jsr fm_insf
        pla
        eor #$FFFF
        sec
        adc 1,s
        sta 1,s
@after: lda cap_n
        tay
        pla
        jmp fm_insf
@before: lda f:fm_mark
        tay
        pla
        jmp fm_insf
@x:     rts

; %'s padding as a record: - on the right, else on the left; for an int,
; 0 is zeros after the sign and prefix (fill '0', align '=').
; Entry A16 I16; exit A16 I16. A clobbered.
fm_pnum: lda f:fm_fl
        and #FM_ZERO+FM_LEFT
        cmp #FM_ZERO
        bne fm_pstr
        lda #'0'
        sta f:fm_fill
        lda #'='
        bra fm_pal
fm_pstr: lda #' '
        sta f:fm_fill
        lda f:fm_fl
        and #FM_LEFT
        beq @r
        lda #'<'
        bra fm_pal
@r:     lda #'>'
fm_pal: sta f:fm_align
        rts

; The int (or bool) cell t0 as fm_ch (d n b o x X) lays it out: its
; sign, # 's prefix, its digits (grouped; at least fm_prec of them), then
; the padding: for fill '0' and align '=', more digits, grouped as they
; are (fm_digits); for another fill with '=', after the sign and prefix;
; else fm_pad's.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
fm_int: lda cap_n
        sta f:fm_mark
        lda t0                  ; a bool: 1 or 0
        lsr a
        bcs @int
        cmp #C_TRUE/2
        lda #$0003
        bcs @b
        dec a
        dec a
@b:     sta t0
        stz t0+2
@int:   lda t0                  ; m0 = the value (signed)
        sta m0
        lda t0+2
        cmp #$8000
        ror a
        sta m0+2
        ror m0
        lda m0+2                ; its sign
        bpl @pos
        lda #$0000
        sec
        sbc m0
        sta m0
        lda #$0000
        sbc m0+2
        sta m0+2
        lda #'-'
        bra @sign
@pos:   lda f:fm_fl
        bit #FM_PLUS
        beq @nplus
        lda #'+'
        bra @sign
@nplus: bit #FM_SPACE
        beq @nsign
        lda #' '
@sign:  jsr fm_putc
@nsign: lda f:fm_fl             ; #: 0b, 0o, 0x, 0X
        and #FM_ALT
        beq @digits
        lda f:fm_ch
        cmp #'d'
        beq @digits
        cmp #'n'
        beq @digits
        lda #'0'
        jsr fm_putc
        lda f:fm_ch
        jsr fm_putc
@digits:
        lda cap_n
        sta f:fm_dst
        jsr fm_digits
        lda f:fm_align
        cmp #'='
        bne @pad
        lda f:fm_fill           ; (zeros: fm_digits's)
        cmp #'0'
        beq @x
        lda cap_n
        sec
        sbc f:fm_mark
        cmp f:fm_wid
        bcs @x
        eor #$FFFF
        sec
        adc f:fm_wid
        pha
        lda f:fm_dst
        tay
        pla
        jmp fm_insf
@pad:   jmp fm_pad
@x:     rts

; The digits of m0 (unsigned) in fm_ch's base, LSB first into the
; capture, then turned round: base 10 (d, n) is int_dec's (dec_buf, from
; t0), 2, 8 and 16 are shifted out. A separator (fm_grp) goes between
; groups of 3 (10) or 4; then zeros to fm_prec digits (%'s, ungrouped),
; and for fill '0' with align '=', zeros (and separators) until the
; piece is fm_wid long: a separator only ever stands before a digit.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
fm_digits:
        lda cap_n
        pha                     ; 1,s: where they start
        lda f:fm_ch
        ldx #3
        cmp #'d'
        beq @g
        cmp #'n'
        beq @g
        inx
@g:     txa
        sta f:fm_gw
        sta f:fm_gn
        cpx #3
        bne @pow2
        jsl int_dec_l           ; dec_buf: t0's digits, after a '-'
        ldx #$0000
        lda f:dec_buf
        and #$00FF
        cmp #'-'
        bne @nm
        inx
@nm:    stx m1
        ldy dec_n
@dec:   cpy m1
        beq @prec
        dey
        tyx
        lda f:dec_buf,x
        and #$00FF
        phy
        jsr fm_dput
        ply
        bra @dec
@pow2:  ldx #1                  ; b: 1 bit a digit; o: 3; x, X: 4
        ldy #$0001
        lda f:fm_ch
        cmp #'b'
        beq @bits
        ldx #3
        ldy #$0007
        cmp #'o'
        beq @bits
        ldx #4
        ldy #$000F
@bits:  stx m1
        sty m1+2
        ldy #'a'-10             ; (x's letters, or X's)
        cmp #'X'
        bne @lc
        ldy #'A'-10
@lc:    phy
@d:     lda m0                  ; the low digit
        and m1+2
        cmp #10
        bcs @l
        adc #'0'
        bra @p
@l:     clc
        adc 1,s
@p:     jsr fm_dput
        ldx m1
@sh:    lsr m0+2
        ror m0
        dex
        bne @sh
        lda m0
        ora m0+2
        bne @d
        pla
@prec:  lda f:fm_prec           ; zeros, to the precision (%'s)
        cmp #$FFFF
        beq @zero
@z:     lda cap_n
        sec
        sbc 1,s
        cmp f:fm_prec
        bcs @zero
        lda #'0'
        jsr fm_dput
        bra @z
@zero:  lda f:fm_align          ; zeros, to the width
        cmp #'='
        bne @rev
        lda f:fm_fill
        cmp #'0'
        bne @rev
@zw:    lda cap_n
        sec
        sbc f:fm_mark
        cmp f:fm_wid
        bcs @rev
        lda #'0'
        jsr fm_dput
        bra @zw
@rev:   pla
        jmp fm_rev

; Put the digit A (LSB first), after a separator when a group is full.
; Entry A16 I16; exit A16 I16. A, X clobbered.
fm_dput: pha
        lda f:fm_grp
        beq @put
        lda f:fm_gn
        bne @dec
        lda f:fm_grp
        jsr fm_putc
        lda f:fm_gw
@dec:   dec a
        sta f:fm_gn
@put:   pla
        jmp fm_putc

; ---- str % args ----------------------------------------------------------------

; r0 = t0 % t1, t0 a str: printf-style formatting, as CPython's
; PyUnicode_Format. vm.s op_binary calls it before any instance's
; dunder: CPython tries str.__mod__ first.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
fm_mod: lda #$0000              ; (no restart record yet: U5)
        sta f:rs_op
        sta f:fm_i
        lda t0
        sta f:fm_s
        lda t0+2
        sta f:fm_s+2
        lda t1
        sta f:fm_args
        lda t1+2
        sta f:fm_args+2
        lda #$FFFF              ; one value...
        sta f:fm_argn
        dec a
        sta f:fm_argi
        lda #$0000
        sta f:fm_dict+2
        lda t1                  ; (an int or an immediate: one value)
        lsr a
        bcs @open
        lda t1+2
        beq @open
        lda t1
        sta t0
        lda t1+2
        sta t0+2
        jsl ts_type_l           ; (p2 = it)
        cmp #TY_TUPLE
        bne @map
        ldy #4                  ; ...or a tuple's items
        lda [p2],y
        sta f:fm_argn
        lda #$0000
        sta f:fm_argi
        bra @open
@map:   cmp #TY_STR             ; a mapping for %(key): what has
        beq @open               ; __getitem__, but a tuple or a str
        cmp #TY_DICT
        beq @dict
        cmp #TY_LIST
        beq @dict
        cmp #TY_RANGE
        beq @dict
        jsr dn_icls             ; (an instance: its class's, dunders.s)
        bcc @open
        lda #DN_GETITEM-DN_FWD
        jsr dn_findt
        bcc @open
@dict:  lda t1
        sta f:fm_dict
        lda t1+2
        sta f:fm_dict+2
@open:  stz cap_n
        lda ts_flags
        ora #TSF_CAPTURE
        sta ts_flags
@lit:   jsr fm_getc
        bcc @end
        cmp #'%'
        beq @conv
        jsr fm_putc
        bra @lit
@conv:  jsr fm_getc             ; %%
        bcc @inc
        cmp #'%'
        bne @spec
        jsr fm_putc
        bra @lit
@inc:   ldx #ec_fmtinc & $FFFF
        jml ts_raise_fc_l
@end:   lda f:fm_dict+2         ; every argument taken (the one value:
        bne @done               ; $FFFE, untaken, is below $FFFF), unless
        lda f:fm_argi           ; a mapping
        cmp f:fm_argn
        bcs @done
        ldx #ec_fmtnotall & $FFFF
        jml ts_raise_fc_l
@done:  lda ts_flags
        and #$FFFF-TSF_CAPTURE
        sta ts_flags
        jsl ts_str_cap_l
        rts
@spec:  pha
        lda #$0000
        sta f:fm_fl
        sta f:fm_grp
        sta f:fm_wid
        dec a
        sta f:fm_prec
        pla
        cmp #'('                ; %(key)
        bne @flags
        jsr fm_key
        jsr fm_getc
        bcc @inc2
@flags: ldx #8                  ; - + space # 0
@fl:    cmp fm_flch,x
        beq @flag
        dex
        dex
        bpl @fl
        bra @width
@flag:  pha
        lda fm_flbit,x
        and #$00FF
        ora f:fm_fl
        sta f:fm_fl
        pla
        jsr fm_getc
        bcc @inc2
        bra @flags
@inc2:  brl @inc
@width: cmp #'*'
        bne @wdig
        jsr fm_star
        bpl @wpos
        eor #$FFFF              ; (negative: -, and its size)
        inc a
        pha
        lda f:fm_fl
        ora #FM_LEFT
        sta f:fm_fl
        pla
@wpos:  sta f:fm_wid
        jsr fm_getc
        bcc @inc2
        bra @dot
@wdig:  jsr fm_num
        sta f:fm_wid
        txa
        bcc @inc2
@dot:   cmp #'.'
        bne @len
        jsr fm_getc
        bcc @inc2
        cmp #'*'
        bne @pdig
        jsr fm_star
        bpl @ppos
        lda #$0000              ; (negative: none... as CPython, 0)
@ppos:  sta f:fm_prec
        jsr fm_getc
        bcc @inc2
        bra @len
@pdig:  jsr fm_num
        sta f:fm_prec
        txa
        bcc @inc2
@len:   cmp #'h'                ; h, l, L: length modifiers, skipped
        beq @skip
        cmp #'l'
        beq @skip
        cmp #'L'
        bne @type
@skip:  jsr fm_getc
        bcc @inc2
        bra @len
@type:  sta f:fm_ch
        jsr fm_next             ; t0 = the value
        lda f:fm_ch
        ldx #fm_types_n-2
@t:     cmp fm_types,x
        beq @go
        dex
        dex
        bpl @t
        jmp fm_badch
@go:    jsr (fm_tgo,x)
        jmp @lit

; The conversion characters, and their routines.
fm_types: .word 's', 'r', 'a', 'd', 'i', 'u', 'x', 'X', 'o', 'c'
        .word 'e', 'E', 'f', 'F', 'g', 'G'
fm_types_n = * - fm_types
fm_tgo: .word fm_s_s & $FFFF, fm_s_r & $FFFF, fm_s_r & $FFFF, fm_s_d & $FFFF
        .word fm_s_d & $FFFF, fm_s_d & $FFFF, fm_s_x & $FFFF, fm_s_x & $FFFF
        .word fm_s_x & $FFFF, fm_s_c & $FFFF
        .word fm_float & $FFFF, fm_float & $FFFF, fm_float & $FFFF
        .word fm_float & $FFFF, fm_float & $FFFF, fm_float & $FFFF
        .assert * - fm_tgo = fm_types_n, "a conversion without its routine"
fm_flch: .word '-', '+', ' ', '#', '0'
fm_flbit: .byte FM_LEFT, 0, FM_PLUS, 0, FM_SPACE, 0, FM_ALT, 0, FM_ZERO

; %s: str(value); %r and %a: repr(value) (a native repr shows every byte
; past $7F as \xNN already, so %a's escaping has nothing left to do).
; Precision cuts it; then the padding.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
fm_s_s: jsr fm_pstr
        lda cap_n
        sta f:fm_mark
        jsl ts_print_value_l
        bra fm_cut
fm_s_r: jsr fm_pstr
        lda cap_n
        sta f:fm_mark
        jsl ts_print_repr_l
fm_cut: lda f:fm_prec
        cmp #$FFFF
        beq @pad
        clc
        adc f:fm_mark
        bcs @pad
        cmp cap_n
        bcs @pad
        sta cap_n
@pad:   jmp fm_pad

; %d %i %u: an int or a bool; TypeError for anything else.
fm_s_d: jsr fm_isint
        bcc @bad
        lda #'d'
        sta f:fm_ch
        jsr fm_pnum
        jmp fm_int
@bad:   lda #fm_mreal & $FFFF
        jmp fm_raise
; %x %X %o: the same, but its message.
fm_s_x: jsr fm_isint
        bcc @bad
        jsr fm_pnum
        jmp fm_int
@bad:   lda #fm_mint & $FFFF
        jmp fm_raise

; %c: an int in 0..255 (chr()'s, a deviation past it) or a str of one
; character.
fm_s_c: jsr fm_pstr
        lda cap_n
        sta f:fm_mark
        lda t0
        lsr a
        bcs @int
        jsl ts_type_l
        cmp #TY_STR
        bne @bad
        ldy #4
        lda [p2],y
        cmp #1
        bne @bad
        ldy #6
        lda [p2],y
        and #$00FF
        bra @put
@int:   jsr fm_cint
@put:   jsr fm_putc
        jmp fm_pad
@bad:   lda t0
        cmp #C_TRUE             ; (a bool is an int)
        beq @b
        cmp #C_FALSE
        bne @nb
@b:     lsr a                   ; (True $0C: 1, False $08: 0)
        lsr a
        and #$0001
        bra @put
@nb:    ldx #ec_fmtchar & $FFFF
        jml ts_raise_fc_l

; A = the int cell t0 as a character: 0 .. 255, chr()'s range (Strings
; are bytes); OverflowError past it.
; Entry A16 I16; exit A16 I16. X clobbered.
fm_cint: lda t0+2                ; (0 .. 255: the cell's high word 0, its
        bne @range              ; low below $200)
        lda t0
        cmp #$0200
        bcs @range
        lsr a
        rts
@range: ldx #ec_fmtcrange & $FFFF ; (below 0 or past 0x10FFFF: CPython's
        lda t0+2                ; words; between, chr()'s range: Strings
        bmi @neg                ; are bytes)
        cmp #$0022              ; (0x110000 << 1 = $00220000)
        bcc @dev
@neg:   ldx #ec_fmtcover & $FFFF
@dev:   jml ts_raise_fc_l

; %e %f %g (and upper): there are no floats (Formatting has no float
; types, a deviation).
fm_float:
        lda #fm_mfloat & $FFFF
        jmp fm_raise

; ValueError: an unknown conversion character.
fm_badch:
        lda #fm_mbadch & $FFFF
        jmp fm_raise

; Carry set when t0 is an int or a bool.
; Entry A16 I16; exit A16 I16. A clobbered.
fm_isint:
        lda t0
        lsr a
        bcs @y
        lda t0+2
        bne @n
        lda t0
        cmp #C_TRUE
        beq @y
        cmp #C_FALSE
        beq @y
@n:     clc
        rts
@y:     sec
        rts

; Carry set and A = the next character of the format str (fm_s, at
; fm_i), which moves on; carry clear at its end.
; Entry A16 I16; exit A16 I16. A, Y, p2 clobbered.
fm_getc:
        lda f:fm_s
        sta p2
        lda f:fm_s+2
        sta p2+2
        lda f:fm_i
        ldy #4
        cmp [p2],y
        bcs @end
        inc a
        sta f:fm_i
        clc
        adc #6-1
        tay
        lda [p2],y
        and #$00FF
        sec
        rts
@end:   clc
        rts

; A = the decimal number whose first digit is in A (none: 0, A kept),
; X = the character after it; carry clear at the end of the format.
; Entry A16 I16; exit A16 I16. A, X, Y, m0, p2 clobbered.
fm_num: stz m0
@l:     cmp #'0'
        bcc @x
        cmp #'9'+1
        bcs @x
        and #$000F
        pha
        lda m0                  ; m0 * 10 + the digit (65535 at most:
        asl a                   ; a width past the longest str is
        bcs @big                ; MemoryError anyway)
        asl a
        bcs @big
        adc m0
        bcs @big
        asl a
        bcs @big
        adc 1,s
        bcs @big
        sta m0
        pla
        jsr fm_getc
        bcs @l
        tax
        lda m0
        clc
        rts
@big:   pla
        lda #$FFFF
        sta m0
        jsr fm_getc
        bcs @l
        tax
        lda m0
        clc
        rts
@x:     tax
        lda m0
        sec
        rts

; A = the next argument for a *, an int (TypeError "* wants int"
; otherwise), its low word; N as its sign.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
fm_star:
        jsr fm_next
        jsr fm_isint
        bcc @bad
        lda t0
        lsr a
        bcs @int
        lda t0                  ; (a bool)
        cmp #C_TRUE
        lda #$0000
        bcc @x
        inc a
        bra @x
@int:   lda t0+2                ; (past 16 bits: as big as there is)
        cmp #$8000
        ror a
        sta m0
        lda t0
        ror a
        ldx m0
        beq @x
        cpx #$FFFF
        beq @x
        lda #$7FFF
        cpx #$8000
        bcc @x
        lda #$8001
@x:     ora #$0000
        rts
@bad:   ldx #ec_fmtstar & $FFFF
        jml ts_raise_fc_l

; t0 = the next argument: the one value, once, or a tuple's next item;
; TypeError "not enough arguments" past them.
; Entry A16 I16; exit A16 I16. A, Y, p2 clobbered.
fm_next:
        lda f:fm_args
        sta t0
        sta p2
        lda f:fm_args+2
        sta t0+2
        sta p2+2
        lda f:fm_argn
        cmp #$FFFF
        bne @tup
        lda f:fm_argi
        cmp #$FFFE
        bne @none
        inc a
        sta f:fm_argi
        rts
@tup:   lda f:fm_argi
        cmp f:fm_argn
        bcs @none
        inc a
        sta f:fm_argi
        asl a                   ; (+8 for the cells, -4 for the one taken)
        asl a
        clc
        adc #4
        tay
        lda [p2],y
        sta t0
        iny
        iny
        lda [p2],y
        sta t0+2
        rts
@none:  ldx #ec_fmtnargs & $FFFF
        jml ts_raise_fc_l

; %(key): fm_args = the mapping's value for the key up to the matching
; ')' (brackets nest), the one value from then on.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
fm_key: lda f:fm_dict+2
        bne @map
        ldx #ec_fmtmap & $FFFF
        jml ts_raise_fc_l
@map:   lda f:fm_i
        pha                     ; 3,s: where the key starts
        lda #$0001
        pha                     ; 1,s: the depth
@l:     jsr fm_getc
        bcs @c
        brl @inc
@c:     cmp #'('
        bne @nopen
        lda 1,s
        inc a
        sta 1,s
        bra @l
@nopen: cmp #')'
        bne @l
        lda 1,s
        dec a
        sta 1,s
        bne @l
        pla
        lda f:fm_i              ; its length
        dec a
        sec
        sbc 1,s
        jsl str_new_l           ; p0 = the key
        lda f:fm_s
        clc
        adc #6
        adc 1,s
        sta p1
        lda f:fm_s+2
        sta p1+2
        pla
        lda p0
        clc
        adc #6
        sta p2
        lda p0+2
        sta p2+2
        ldy #4
        lda [p0],y
        jsl ts_copy_l
        lda p0                  ; t1 = it, t0 = the mapping
        sta t1
        sta err_b
        lda p0+2
        sta t1+2
        sta err_b+2
        lda f:fm_dict
        sta t0
        sta err_a
        lda f:fm_dict+2
        sta t0+2
        sta err_a+2
        jsl ts_type_l
        cmp #TY_DICT
        bne @ndict
        jsl dict_get_l          ; (KeyError: its repr)
        bra @got
@ndict: cmp #TY_INST            ; an instance: its __getitem__, in bytecode
        beq @frame              ; (U5)
        cmp #TY_EXC
        beq @frame
        ldx #ec_seqidx & $FFFF  ; a list's, a range's: a str is no index
        jml ts_raise_fc_l
@frame: jml ts_frame_needed
@got:   lda r0
        sta f:fm_args
        lda r0+2
        sta f:fm_args+2
        lda #$FFFF
        sta f:fm_argn
        dec a
        sta f:fm_argi
        rts
@inc:   ldx #ec_fmtkey & $FFFF
        jml ts_raise_fc_l

; ---- the spec mini-language (U2) ---------------------------------------------------

; Parse the spec at fm_sp (fm_sn characters) into the record, as
; CPython's parse_internal_render_format_spec: [[fill]align][sign][z][#]
; [0][width][grouping][.precision][type]. A = the type when none is
; given: 'd' an int's (0 alone is then fill '0', align '='), 's' a str's
; (0 alone is fill '0'). The grouping is checked against the type here;
; the rest is the type's (fm_fint, fm_fstr).
; Entry A16 I16; exit A16 I16. A, X, Y, p1, m0 clobbered.
fm_spec:
        sta f:fm_ch
        lda #$0000
        sta f:fm_fl
        sta f:fm_wid
        sta f:fm_align
        sta f:fm_grp
        dec a
        sta f:fm_prec
        lda #' '
        sta f:fm_fill
        lda f:fm_sp
        sta p1
        lda f:fm_sp+2
        sta p1+2
        ldy #1                  ; a fill, then an align
        jsr @ch
        jsr fm_isalign
        bcc @a1
        sta f:fm_align
        ldy #0
        jsr @ch
        sta f:fm_fill
        lda #FM_FILLS
        sta f:fm_fl
        ldy #2
        bra @sign
@a1:    ldy #0                  ; an align alone
        jsr @ch
        jsr fm_isalign
        bcc @sign
        sta f:fm_align
        iny
@sign:  jsr @ch
        ldx #FM_PLUS
        cmp #'+'
        beq @sg
        ldx #FM_SPACE
        cmp #' '
        beq @sg
        ldx #FM_MINUS
        cmp #'-'
        bne @z
@sg:    jsr @flag
@z:     ldx #FM_Z
        cmp #'z'
        bne @alt
        jsr @flag
@alt:   ldx #FM_ALT
        cmp #'#'
        bne @zero
        jsr @flag
@zero:  cmp #'0'
        bne @width
        lda f:fm_fl
        bit #FM_FILLS
        bne @w0                 ; (a fill given: the 0 is the width's)
        lda #'0'
        sta f:fm_fill
        lda f:fm_align
        bne @z1
        lda f:fm_ch
        cmp #'s'
        beq @z1
        lda #'='
        sta f:fm_align
@z1:    iny
@w0:    jsr @ch
@width: jsr @num
        sta f:fm_wid
        jsr @ch
        cmp #','
        bne @us
        sta f:fm_grp
        iny
        jsr @ch
@us:    cmp #'_'
        bne @cm
        lda f:fm_grp
        bne @both
        lda #'_'
        sta f:fm_grp
        iny
        jsr @ch
@cm:    cmp #','
        bne @dot
        lda f:fm_grp
        cmp #'_'
        beq @both
        lda #','
@dot:   cmp #'.'
        bne @type
        iny
        jsr @num
        bcc @noprec
        sta f:fm_prec
@type:  tya                     ; what's left: one character, the type
        eor #$FFFF
        sec
        adc f:fm_sn
        beq @grp
        cmp #1
        bne @bad
        jsr @ch
        sta f:fm_ch
@grp:   lda f:fm_grp            ; a grouping: d and the float types
        beq @x                  ; take both, b o x X only '_'
        lda f:fm_ch
        ldx #fm_gtypes_n-2
@gt:    cmp fm_gtypes,x
        beq @gok
        dex
        dex
        bpl @gt
        bra @gbad
@gok:   cpx #fm_g4*2
        bcc @x
        lda f:fm_grp
        cmp #'_'
        bne @gbad
@x:     rts
@gbad:  lda #fm_mgrp & $FFFF
        jmp fm_raise
@both:  ldx #ec_fmtboth & $FFFF
        jml ts_raise_fc_l
@noprec:
        ldx #ec_fmtnoprec & $FFFF
        jml ts_raise_fc_l
@bad:   lda #fm_minvalid & $FFFF
        jmp fm_raise
@flag:  txa                     ; (a flag X: set, and the next character)
        ora f:fm_fl
        sta f:fm_fl
        iny
; A = the character at Y (carry set), or 0 past the spec (carry clear).
@ch:    tya
        cmp f:fm_sn
        bcs @none
        lda [p1],y
        and #$00FF
        sec
        rts
@none:  lda #$0000
        clc
        rts
; A = the decimal number at Y (Y past it; carry set when there is a
; digit): as big as there is past 65535, an error past 19 digits.
@num:   stz m0
        ldx #$0000
@nl:    jsr @ch
        bcc @nx
        cmp #'0'
        bcc @nx
        cmp #'9'+1
        bcs @nx
        and #$000F
        pha
        lda m0
        asl a
        bcs @big
        asl a
        bcs @big
        adc m0
        bcs @big
        asl a
        bcs @big
        adc 1,s
        bcc @nd
@big:   lda #$FFFF
@nd:    sta m0
        pla
        iny
        inx
        cpx #20
        bcc @nl
        ldx #ec_fmtdigits & $FFFF
        jml ts_raise_fc_l
@nx:    lda m0
        cpx #1
        rts

; The types a grouping goes with: , and _ (those up to fm_g4), then _
; alone.
fm_gtypes: .word 'd', 'e', 'E', 'f', 'F', 'g', 'G', '%'
fm_g4 = (* - fm_gtypes) / 2
        .word 'b', 'o', 'x', 'X'
fm_gtypes_n = * - fm_gtypes

; Carry set when A is an alignment: < > ^ =.
; Entry A16 I16; exit A16 I16.
fm_isalign:
        cmp #'<'
        beq @y
        cmp #'>'
        beq @y
        cmp #'^'
        beq @y
        cmp #'='
        beq @y
        clc
        rts
@y:     sec
        rts

; The int (or bool) t0 by the record, as CPython's format_long_internal:
; the float types are the deviation; an unknown type, a precision, z,
; and a sign or # with c are ValueErrors, in that order. c is chr()'s.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
fm_fint:
        lda f:fm_align          ; (a number's: on the right)
        bne @al
        lda #'>'
        sta f:fm_align
@al:    lda f:fm_ch
        ldx #fm_itypes_n-2
@t:     cmp fm_itypes,x
        beq @known
        dex
        dex
        bpl @t
        lda #fm_munknown & $FFFF
        jmp fm_raise
@known: cpx #fm_ifloat*2
        bcc @int
        jmp fm_float
@int:   lda f:fm_prec
        cmp #$FFFF
        beq @np
        ldx #ec_fmtiprec & $FFFF
        jml ts_raise_fc_l
@np:    lda f:fm_fl
        bit #FM_Z
        beq @nz
        ldx #ec_fmtizero & $FFFF
        jml ts_raise_fc_l
@nz:    lda f:fm_ch
        cmp #'c'
        beq @c
        jmp fm_int
@c:     lda f:fm_fl
        bit #FM_PLUS+FM_SPACE+FM_MINUS
        beq @cs
        ldx #ec_fmtcsign & $FFFF
        jml ts_raise_fc_l
@cs:    bit #FM_ALT
        beq @ca
        ldx #ec_fmtcalt & $FFFF
        jml ts_raise_fc_l
@ca:    lda cap_n
        sta f:fm_mark
        lda t0                  ; (a bool: 1 or 0)
        lsr a
        bcs @ci
        lda t0
        lsr a
        lsr a
        and #$0001
        bra @cp
@ci:    jsr fm_cint
@cp:    jsr fm_putc
        jmp fm_pad
; An int's types: then the float ones (fm_ifloat on).
fm_itypes: .word 'd', 'n', 'b', 'o', 'x', 'X', 'c'
fm_ifloat = (* - fm_itypes) / 2
        .word 'e', 'E', 'f', 'F', 'g', 'G', '%'
fm_itypes_n = * - fm_itypes

; The str t0 by the record, as CPython's format_string_internal: s
; alone, no sign, z, # or '=' (ValueErrors, in that order); the
; precision cuts it, then the padding (on the right unless told).
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
fm_fstr:
        lda f:fm_ch
        cmp #'s'
        beq @s
        lda #fm_munknown & $FFFF
        jmp fm_raise
@s:     lda f:fm_fl
        ldx #ec_fmtsspace & $FFFF
        bit #FM_SPACE
        bne @err
        ldx #ec_fmtssign & $FFFF
        bit #FM_PLUS+FM_MINUS
        bne @err
        ldx #ec_fmtszero & $FFFF
        bit #FM_Z
        bne @err
        ldx #ec_fmtsalt & $FFFF
        bit #FM_ALT
        bne @err
        lda f:fm_align
        bne @al
        lda #'<'
        sta f:fm_align
@al:    cmp #'='
        bne @ok
        ldx #ec_fmtseq & $FFFF
@err:   jml ts_raise_fc_l
@ok:    lda cap_n
        sta f:fm_mark
        lda t0
        sta p2
        lda t0+2
        sta p2+2
        ldy #4                  ; its characters, to the precision
        lda [p2],y
        cmp f:fm_prec
        bcc @n
        lda f:fm_prec
@n:     tax
        ldy #6
@c:     cpx #$0000
        beq @pad
        lda [p2],y
        and #$00FF
        phx
        jsr fm_putc
        plx
        iny
        dex
        bra @c
@pad:   jmp fm_pad

; Format t0 by the spec at fm_sp (fm_sn characters) into the capture,
; as format(t0, spec) does: an int's and a str's own __format__; a bool
; an int's but with an empty spec (str: True); an instance's is its
; class's (U5: until then the SystemError); anything else object's:
; str(t0) for an empty spec, TypeError otherwise.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
fm_value:
        lda cap_n
        sta f:fm_mark
        jsr fm_isint
        bcc @nint
        lda t0
        lsr a
        bcs @int
        lda f:fm_sn             ; (a bool, no spec: True)
        beq @obj
@int:   lda #'d'
        jsr fm_spec
        jmp fm_fint
@nint:  jsl ts_type_l           ; (p2 = it)
        cmp #TY_STR
        bne @nstr
        lda #'s'
        jsr fm_spec
        jmp fm_fstr
@nstr:  cmp #TY_INST
        beq @inst
        cmp #TY_EXC
        bne @nexc
        ldy #EX_CLASS+2         ; (an exception of a class's own)
        lda [p2],y
        bne @inst
@nexc:  lda f:fm_sn             ; object's
        beq @obj
        lda #fm_mobject & $FFFF
        jmp fm_raise
@obj:   jsl ts_print_value_l
        rts
@inst:  jml ts_frame_needed

; format(value, spec=''): a new str (fm_value), built in the capture.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
bi_format:
        lda #$0000              ; (no restart record yet: U5)
        sta f:rs_op
        sta f:fm_sn
        ldx #1
        ldy #2
        jsl bi_nargs_l
        lda bi_argc
        cmp #2
        bcc @one
        lda #1
        jsr fc_arg
        jsr fc_str_t0
        bcs @str
        lda t0
        cmp #C_NONE
        bne @nn
        lda t0+2
        bne @nn
        ldx #ec_fmtarg2n & $FFFF
        jml ts_raise_fc_l
@nn:    lda #fm_marg2 & $FFFF
        jmp fm_raise
@str:   lda p2
        clc
        adc #6
        sta f:fm_sp
        lda p2+2
        sta f:fm_sp+2
        ldy #4
        lda [p2],y
        sta f:fm_sn
@one:   lda #0
        jsr fc_arg
        stz cap_n
        lda ts_flags
        ora #TSF_CAPTURE
        sta ts_flags
        jsr fm_value
        lda ts_flags
        and #$FFFF-TSF_CAPTURE
        sta ts_flags
        jsl ts_str_cap_l
        rts

; ---- errors with the conversion in them ------------------------------------------

; Raise the message A (bank $FC), where byte 1 is the conversion
; character (fm_ch), 2 the type of t0, 3 the character in hex, 4 the
; index of the character (fm_i - 1); a printable one, else '?'.
; Entry A16 I16. Never returns.
fm_raise:
        pha
        jsl ts_err_begin_l
        plx
@l:     lda $FC0000,x
        and #$00FF
        beq @end
        phx
        cmp #8
        bcs @c
        asl a
        tax
        jsr (@subs-2,x)
        bra @n
@c:     jsl ts_putc_l
@n:     plx
        inx
        bra @l
@end:   jml ts_err_end_l
@subs:  .word @ch, @type, @hex, @idx, @spec, @tch, @grp
@ch:    lda f:fm_ch
        cmp #' '
        bcc @q
        cmp #$7F
        bcc @p
@q:     lda #'?'
@p:     jsl ts_putc_l
        rts
@type:  jsl cl_puttype_l        ; (an instance: its class's name)
        bcs @tx
        jsl ts_typename_l
        jsl ts_puts_l
@tx:    rts
@hex:   lda f:fm_ch
        lsr a
        lsr a
        lsr a
        lsr a
        beq @lo
        jsr @dig
@lo:    lda f:fm_ch
@dig:   and #$000F
        cmp #10
        bcc @d
        adc #'a'-'0'-10-1
@d:     adc #'0'
        jsl ts_putc_l
        rts
@idx:   lda f:fm_i
        dec a
        jsl ts_putdec_l
        rts
@spec:  lda f:fm_sp             ; (the spec's text)
        sta p1
        lda f:fm_sp+2
        sta p1+2
        ldy #$0000
@sl:    tya
        cmp f:fm_sn
        bcs @tx
        lda [p1],y
        and #$00FF
        jsl ts_putc_l
        iny
        bra @sl
@grp:   lda f:fm_grp
        jsl ts_putc_l
        rts
@tch:   lda f:fm_ch             ; (the type: as a repr shows it)
        cmp #' '
        bcc @tx16
        cmp #$7F
        bcs @tx16
        jsl ts_putc_l
        rts
@tx16:  lda #'\\'
        jsl ts_putc_l
        lda #'x'
        jsl ts_putc_l
        jmp @hex

fm_mreal: .byte "TypeError: %",1," format: a real number is required, not ",2,0
fm_mint: .byte "TypeError: %",1," format: an integer is required, not ",2,0
fm_mbadch: .byte "ValueError: unsupported format character '",1,"' (0x",3,") at index ",4,0
fm_mfloat: .byte "ValueError: Threadsnake has no floats: format code '",1,"'",0
fm_mgrp: .byte "ValueError: Cannot specify '",7,"' with '",6,"'.",0
fm_minvalid: .byte "ValueError: Invalid format specifier '",5,"' for object of type '",2,"'",0
fm_munknown: .byte "ValueError: Unknown format code '",6,"' for object of type '",2,"'",0
fm_mobject: .byte "TypeError: unsupported format string passed to ",2,".__format__",0
fm_marg2: .byte "TypeError: format() argument 2 must be str, not ",2,0
