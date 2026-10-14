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
fm_mod: lda f:fm_pm              ; restartable (U5: <pmod> in bytecode),
        bne @nrec               ; unless <pmm>'s own passes
        lda #RS_FMT
        ldx #0
        jsl rs_set_l
        bra @rec
@nrec:  lda #$0000
        sta f:rs_op
@rec:   lda #$0000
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
        lda #DN_GETITEM-DN_FWD  ; (an instance: its class's, dunders.s;
        jsr fm_dfind            ; t0 = it, kept)
        bcc @open
        lda t0
        sta t1
        lda t0+2
        sta t1+2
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
        lda f:fm_pm             ; (<pmm>'s collecting: its list)
        cmp #1
        beq @list
        jsl ts_str_cap_l
        rts
@list:  lda f:fm_pl
        sta r0
        lda f:fm_pl+2
        sta r0+2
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
fm_s_s: lda #'s'
        bra fm_sconv
fm_s_r: lda f:fm_ch
fm_sconv:
        pha
        jsr fm_pstr
        lda cap_n
        sta f:fm_mark
        lda 1,s
        jsr fm_pmval            ; (<pmm>'s passes)
        pla
        bcc @nat
        lda f:fm_pm
        cmp #1
        bne fm_cut
        rts
@nat:   cmp #'s'
        bne @r
        jsl ts_print_value_l
        bra fm_cut
@r:     jsl ts_print_repr_l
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
        jsr fm_next1
        sec
        rts
@end:   clc
        rts

; A = the decimal number whose first digit is in A (fm_getc's: none, 0),
; X = the character after it; carry clear at the end of the format.
; Entry A16 I16; exit A16 I16. A, X, Y, m0, p1, p2 clobbered.
fm_num: lda f:fm_i
        dec a
        tay
        jsr fm_sp1
        jsr fm_dec
        pha
        tya
        sta f:fm_i
        jsr fm_getc
        tax
        pla
        rts

; p1 = self's characters (fm_s), fm_lim = its length.
; Entry A16 I16; exit A16 I16. A clobbered.
fm_sp1: lda #$0000
        jsr fm_p1
        phy
        ldy #4
        lda f:fm_s
        sta p2
        lda f:fm_s+2
        sta p2+2
        lda [p2],y
        sta f:fm_lim
        ply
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
        lda f:fm_sn
        sta f:fm_lim
        ldy #1                  ; a fill, then an align
        jsr fm_ch1
        jsr fm_isalign
        bcc @a1
        sta f:fm_align
        ldy #0
        jsr fm_ch1
        sta f:fm_fill
        lda #FM_FILLS
        sta f:fm_fl
        ldy #2
        bra @sign
@a1:    ldy #0                  ; an align alone
        jsr fm_ch1
        jsr fm_isalign
        bcc @sign
        sta f:fm_align
        iny
@sign:  jsr fm_ch1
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
@w0:    jsr fm_ch1
@width: jsr fm_dec
        sta f:fm_wid
        jsr fm_ch1
        cmp #','
        bne @us
        sta f:fm_grp
        iny
        jsr fm_ch1
@us:    cmp #'_'
        bne @cm
        lda f:fm_grp
        bne @both
        lda #'_'
        sta f:fm_grp
        iny
        jsr fm_ch1
@cm:    cmp #','
        bne @dot
        lda f:fm_grp
        cmp #'_'
        beq @both
        lda #','
@dot:   cmp #'.'
        bne @type
        iny
        jsr fm_dec
        bcc @noprec
        sta f:fm_prec
@type:  tya                     ; what's left: one character, the type
        eor #$FFFF
        sec
        adc f:fm_sn
        beq @grp
        cmp #1
        bne @bad
        jsr fm_ch1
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
        jmp fm_ch1

; A = the character at [p1],Y (carry set), or 0 at fm_lim or past it
; (carry clear).
; Entry A16 I16; exit A16 I16.
fm_ch1: tya
        cmp f:fm_lim
        bcs @none
        lda [p1],y
        and #$00FF
        sec
        rts
@none:  lda #$0000
        clc
        rts

; A = the decimal number at [p1],Y (fm_ch1's; Y past it; carry set
; when there is a digit): as big as there is past 65535, CPython's
; "Too many decimal digits" past 19 digits. %'s, a spec's and a
; field's numbers.
; Entry A16 I16; exit A16 I16. A, X, Y, m0 clobbered.
fm_dec: stz m0
        ldx #$0000
@nl:    jsr fm_ch1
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
@int:   lda #fm_tint & $FFFF    ; (the "not allowed" message's end)
        sta err_b
        lda f:fm_prec
        cmp #$FFFF
        beq @np
        lda #fm_tprec & $FFFF
        bra fm_notok
@np:    lda f:fm_fl
        bit #FM_Z
        beq @nz
        lda #fm_tzero & $FFFF
        bra fm_notok
@nz:    lda f:fm_ch
        cmp #'c'
        beq @c
        jmp fm_int
@c:     lda #fm_tintc & $FFFF
        sta err_b
        lda f:fm_fl
        bit #FM_PLUS+FM_SPACE+FM_MINUS
        beq @cs
        lda #fm_tsign & $FFFF
        bra fm_notok
@cs:    bit #FM_ALT
        beq @ca
        lda #fm_talt & $FFFF
        bra fm_notok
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

; ValueError: "X not allowed in (or with) T format specifier": X is the
; piece A, the rest the piece err_b (bank $FC).
; Entry A16 I16. Never returns.
fm_notok:
        sta err_n
        lda #fm_mnot & $FFFF
        jmp fm_raise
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
        jsr fm_scheck
        lda cap_n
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

; A str's spec checked (fm_fstr's), and its default alignment.
; Entry A16 I16; exit A16 I16. A, X clobbered.
fm_scheck:
        lda f:fm_ch
        cmp #'s'
        beq @s
        lda #fm_munknown & $FFFF
        jmp fm_raise
@s:     lda #fm_tstr & $FFFF
        sta err_b
        lda f:fm_fl
        bit #FM_SPACE
        bne @sp
        bit #FM_PLUS+FM_MINUS
        bne @sg
        bit #FM_Z
        bne @z
        bit #FM_ALT
        bne @alt
        lda f:fm_align
        bne @al
        lda #'<'
        sta f:fm_align
@al:    cmp #'='
        bne @ok
        lda #fm_teq & $FFFF
        bra @err
@sp:    lda #fm_tspace & $FFFF
        bra @err
@sg:    lda #fm_tsign & $FFFF
        bra @err
@z:     lda #fm_tzero & $FFFF
        bra @err
@alt:   lda #fm_talt & $FFFF
@err:   jmp fm_notok
@ok:    rts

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
        jsr fm_fmtinst          ; an instance: its __format__ (path 1)
        bcc @nat
        rts
@nat:   lda #RS_CALL+BI_FORMAT  ; (a container holding one: <strc>)
        ldx #2
        jsl rs_set_l
        lda #0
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

; ---- str.format (U3) --------------------------------------------------------------

; str.format(*args, **kwargs): self's fields filled in, as CPython's
; MarkupIterator and render_field: the text up to each { or } ({{ and
; }} are one), each field's name, !conversion and :spec found first,
; then its object looked up, converted, its spec expanded when it holds
; fields, and formatted (fm_value). Built whole in the capture.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
sx_format:
        lda #RS_METH+J_FORMAT   ; restartable (U5: <pformat> in bytecode)
        ldx #2
        jsl rs_set_l
        lda #$0000
        sta f:fm_mode
        sta f:fm_auto
        sta f:fm_i
        lda bi_args             ; self, and the positional arguments
        sta p2                  ; after it
        clc
        adc #4
        sta f:fm_args
        lda bi_args+2
        sta p2+2
        sta f:fm_args+2
        lda [p2]
        sta f:fm_s
        tax
        ldy #2
        lda [p2],y
        sta f:fm_s+2
        sta p2+2
        stx p2
        ldy #4
        lda [p2],y
        sta f:fm_e
        lda bi_argc
        dec a
        sta f:fm_argn
        sta f:fm_kwb            ; (the keywords' values: after them)
        lda f:bi_kwc
        sta f:fm_kwc
        lda f:bi_kwt
        sta f:fm_kwt
        lda f:bi_kwt+2
        sta f:fm_kwt+2
        lda #2
        sta f:fm_depth
        stz cap_n
        lda ts_flags
        ora #TSF_CAPTURE
        sta ts_flags
        jsr fm_render
        lda ts_flags
        and #$FFFF-TSF_CAPTURE
        sta ts_flags
        jsl ts_str_cap_l
        rts

; A = character A of self (fm_s).
; Entry A16 I16; exit A16 I16. Y, p2 clobbered.
fm_chr: clc
        adc #6
        tay
        lda f:fm_s
        sta p2
        lda f:fm_s+2
        sta p2+2
        lda [p2],y
        and #$00FF
        rts
; A = the character at fm_i, which moves on past it.
; Entry A16 I16; exit A16 I16. Y, p2 clobbered.
fm_next1:
        lda f:fm_i
        inc a
        sta f:fm_i
        dec a
        bra fm_chr

; Render self from fm_i to fm_e into the capture (fm_depth > 0: Max
; string recursion otherwise).
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
fm_render:
        lda f:fm_depth
        bne @l
        ldx #ec_fmtdeep & $FFFF
        jml ts_raise_fc_l
@l:     lda f:fm_i
        cmp f:fm_e
        bcs @x
        jsr fm_next1
        cmp #'{'
        beq @open
        cmp #'}'
        beq @close
@put:   jsr fm_putc
        bra @l
@x:     rts
@open:  lda f:fm_i              ; {{, else a field
        cmp f:fm_e
        bcs @single
        jsr fm_chr
        cmp #'{'
        bne @field
        jsr fm_next1
        bra @put
@field: jsr fm_field
        bra @l
@single:
        lda #'{'
@one:   sta f:fm_ch             ; ("Single '{' ...", "Single '}' ...")
        lda #fm_msingle & $FFFF
        jmp fm_raise
@close: lda f:fm_i              ; }}, else an error
        cmp f:fm_e
        bcs @single2
        jsr fm_chr
        cmp #'}'
        bne @single2
        jsr fm_next1
        bra @put
@single2:
        lda #'}'
        bra @one

; One field, its { taken: its name (fm_nlo .. fm_nhi), conversion
; (fm_cv) and spec (fm_slo .. fm_shi; fm_slo's bit 15 when it holds a
; field; 0: none) found first, CPython's errors as it goes; then its
; object, converted, its spec, formatted.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
fm_field:
        lda #$0000
        sta f:fm_cv
        sta f:fm_slo
        lda f:fm_i
        sta f:fm_nlo
        bra @name
@noend0: brl @noend
@brace0: brl @brace
@name:  lda f:fm_i              ; the name: to } : or ! ([...] skipped)
        cmp f:fm_e
        bcs @noend0
        jsr fm_next1
        cmp #'{'
        beq @brace0
        cmp #'['
        bne @nbr
@br:    lda f:fm_i              ; (to the ], which the next round reads)
        cmp f:fm_e
        bcs @noend0
        jsr fm_chr
        cmp #']'
        beq @name
        jsr fm_next1
        bra @br
@nbr:   cmp #'}'
        beq @named
        cmp #':'
        beq @named
        cmp #'!'
        bne @name
@named: tax
        lda f:fm_i
        dec a
        sta f:fm_nhi
        cpx #'}'
        beq @go
        cpx #':'
        beq @spec
        lda f:fm_i              ; !c, then : or }
        cmp f:fm_e
        bcs @noconv
        jsr fm_next1
        sta f:fm_cv
        lda f:fm_i
        cmp f:fm_e
        bcs @unm
        jsr fm_next1
        cmp #'}'
        beq @go
        cmp #':'
        bne @colon
@spec:  lda f:fm_i              ; :spec, to its } (nested ones counted)
        sta f:fm_slo
        ldx #1
@sl:    lda f:fm_i
        cmp f:fm_e
        bcs @unm
        phx
        jsr fm_next1
        plx
        cmp #'{'
        bne @sc
        inx
        lda f:fm_slo
        ora #$8000
        sta f:fm_slo
        bra @sl
@sc:    cmp #'}'
        bne @sl
        dex
        bne @sl
        lda f:fm_i
        dec a
        sta f:fm_shi
@go:    jmp fm_render1
@noend: ldx #ec_fmtnoend & $FFFF
        bra @err
@brace: ldx #ec_fmtbrace & $FFFF
        bra @err
@noconv:
        ldx #ec_fmtconvend & $FFFF
        bra @err
@unm:   ldx #ec_fmtunm & $FFFF
        bra @err
@colon: ldx #ec_fmtcolon & $FFFF
@err:   jml ts_raise_fc_l

; ...and render it: the object, held as a root meanwhile; the
; conversion printed; the spec (expanded, or as written); then the
; conversion's str formatted as a str's, or the object by fm_value.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
fm_render1:
        lda f:fm_pm             ; (<fsplit>'s: the field as a tuple)
        cmp #3
        bne @r
        jmp fm_split1
@r:     jsr fm_object           ; t0, held
        lda cap_n
        pha                     ; 1,s: where its piece starts
        lda f:fm_cv
        beq @spec
        jsr fm_conv
@spec:  lda f:fm_slo
        bne @some
        sta f:fm_sn             ; (none)
        bra @fmt
@some:  bmi @exp
        clc                     ; as written: self's characters
        adc f:fm_s
        adc #6
        sta f:fm_sp
        lda f:fm_s+2
        sta f:fm_sp+2
        lda f:fm_shi
        sec
        sbc f:fm_slo
        sta f:fm_sn
        bra @fmt
@exp:   jsr fm_expand
@fmt:   pla
        sta f:fm_mark
        lda f:fm_cv
        beq @value
        lda #'s'                ; a conversion's str, formatted as a str's
        jsr fm_spec
        jsr fm_scheck
        jsr fm_cut
        jmp fc_drop
@value: jsr fm_held             ; (t0 = it)
        jsr fm_value
        jmp fc_drop

; Hold t0 (what a lookup may have just made) as a root for the field's
; time, in gc_tmp (fc_hold's).
; Entry A16 I16; exit A16 I16. A, X clobbered.
fm_hold: lda t0
        sta p0
        lda t0+2
        sta p0+2
        jmp fc_hold
; t0 = the object held last (fm_hold's slot).
; Entry A16 I16; exit A16 I16. A, X clobbered.
fm_held: lda f:gc_tmpn
        tax
        lda f:gc_tmp-4,x
        sta t0
        lda f:gc_tmp-2,x
        sta t0+2
        rts
; ...and the slot = t0 (a lookup's result in its place).
; Entry A16 I16; exit A16 I16. A, X clobbered.
fm_rehold:
        lda f:gc_tmpn
        tax
        lda t0
        sta f:gc_tmp-4,x
        lda t0+2
        sta f:gc_tmp-2,x
        rts

; The spec (fm_slo .. fm_shi) holds fields: rendered one level deeper
; after the capture's end, then moved to the capture's top (CAP_END less
; its length), where fm_spec reads it: an error's message (ex_buf, the
; capture's start) never reaches it there. fm_sp, fm_sn = it.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
fm_expand:
        lda f:fm_i              ; (the render goes on after)
        pha
        lda f:fm_e
        pha
        lda f:fm_depth
        pha
        dec a
        sta f:fm_depth
        lda f:fm_cv
        pha
        lda f:fm_slo
        and #$7FFF
        sta f:fm_i
        lda f:fm_shi
        sta f:fm_e
        lda cap_n
        pha
        jsr fm_render
        pla                     ; [A, cap_n): the spec, to the top
        sta m0
        lda cap_n
        sec
        sbc m0
        sta m1
        sta f:fm_sn
        lda #CAP_END
        sec
        sbc m1
        cmp cap_n
        bcs @fits
        jmp fm_full
@fits:  sta f:fm_sp
        tay
        ldx m0
        stx cap_n
        M8
@c:     lda m1
        ora m1+1
        beq @d
        lda f:cap_buf,x
        phx
        tyx
        sta f:cap_buf,x
        plx
        inx
        iny
        M16
        dec m1
        M8
        bra @c
@d:     M16
        lda f:fm_sp
        clc
        adc #cap_buf & $FFFF
        sta f:fm_sp
        lda #^cap_buf
        sta f:fm_sp+2
        pla
        sta f:fm_cv
        pla
        sta f:fm_depth
        pla
        sta f:fm_e
        pla
        sta f:fm_i
        rts

; Print t0 converted (fm_cv: !s, !r or !a; a native repr shows every
; byte past $7F as \xNN already, so !a is !r) into the capture;
; ValueError for another character.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
fm_conv: cmp #'s'
        bne @r
        jsl ts_print_value_l
        rts
@r:     cmp #'r'
        beq @rep
        cmp #'a'
        beq @rep
        sta f:fm_ch
        lda #fm_mconv & $FFFF
        jmp fm_raise
@rep:   jsl ts_print_repr_l
        rts

; t0 = the object the field's name (fm_nlo .. fm_nhi) names, held as a
; root (fm_hold): an argument by number ({} counts), a keyword argument
; by name, then each .attribute and [key] in turn.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
fm_object:
        lda f:fm_nlo            ; the first part: to . or [
        tax
@f:     txa
        cmp f:fm_nhi
        bcs @first
        phx
        jsr fm_chr
        plx
        cmp #'.'
        beq @first
        cmp #'['
        beq @first
        inx
        bra @f
@first: txa
        cmp f:fm_nlo
        beq @auto
        lda f:fm_nlo
        jsr fm_dnum             ; digits alone: a number
        bcc @kw
        pha
        lda f:fm_mode
        cmp #1
        bne @man
        lda #fm_tman & $FFFF
        sta err_b
        lda #fm_tauto & $FFFF
        bra @switch
@man:   lda #2
        sta f:fm_mode
        pla
        bra @pos
@auto:  lda f:fm_mode           ; {}: the next number
        cmp #2
        bne @au
        lda #fm_tauto & $FFFF
        sta err_b
        lda #fm_tman & $FFFF
@switch: sta err_n              ; ("cannot switch from A to err_b's")
        lda #fm_mswitch & $FFFF
        jmp fm_raise
@au:    lda #1
        sta f:fm_mode
        lda f:fm_auto
        inc a
        sta f:fm_auto
        dec a
@pos:   cmp f:fm_argn
        bcc @in
        sta err_n
        ldx #ec_fmtindex & $FFFF
        jml ts_raise_fc_l
@in:    asl a
        asl a
        tay
        lda f:fm_args
        sta p2
        lda f:fm_args+2
        sta p2+2
        lda [p2],y
        sta t0
        iny
        iny
        lda [p2],y
        sta t0+2
        bra @got
@kw:    jsr fm_kwarg
@got:   txa                     ; (the rest: from X)
        sta f:fm_nlo
        jsr fm_hold
; ...then each .attribute and [key] from fm_nlo.
fm_rest: lda f:fm_nlo
        cmp f:fm_nhi
        bcs @x
        jsr fm_chr
        cmp #'.'
        beq @attr
        jmp fm_item
@attr:  lda f:fm_nlo            ; .name: to . or [
        inc a
        sta f:fm_nlo
        tax
@a:     txa
        cmp f:fm_nhi
        bcs @aend
        phx
        jsr fm_chr
        plx
        cmp #'.'
        beq @aend
        cmp #'['
        beq @aend
        inx
        bra @a
@aend:  txa
        sec
        sbc f:fm_nlo
        beq fm_empty
        phx
        pha
        jsr fm_isinst
        pla
        jsr fm_substr           ; (p0: the name, a str)
        pla
        sta f:fm_nlo
        jsr fm_attr
        lda r0
        sta t0
        lda r0+2
        sta t0+2
        jsr fm_rehold
        bra fm_rest
@x:     rts
fm_empty:
        ldx #ec_fmtempty & $FFFF
        jml ts_raise_fc_l

; r0 = the attribute the str p0 names of the object held (fm_held), as
; getattr finds it (classes.s ga_find, over a two-cell argument list on
; the native stack: the name is looked up, never interned; a miss is
; CPython's AttributeError), then ga_get.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
fm_attr:
        lda bi_args+2           ; (put back after)
        pha
        lda bi_args
        pha
        jsr fm_held
        lda p0+2                ; [the object, the name]
        pha
        lda p0
        pha
        lda t0+2
        pha
        lda t0
        pha
        tsc
        inc a
        sta bi_args
        stz bi_args+2
        lda #1
        jsr ga_find
        pla
        pla
        pla
        pla
        bcc @own                ; (r0: a key in its own dict)
        jsr fm_held
        jsr ga_get
@own:   pla
        sta bi_args
        pla
        sta bi_args+2
        rts

; [key] at fm_nlo: a number when it is digits, else a str; then what
; follows must be . or [ or the end.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
fm_item:
        lda f:fm_nlo
        inc a
        sta f:fm_nlo
        tax
@k:     phx                     ; (to the ]: there is one)
        txa
        jsr fm_chr
        plx
        cmp #']'
        beq @kend
        inx
        bra @k
@kend:  txa
        sec
        sbc f:fm_nlo
        beq fm_empty
        phx
        lda f:fm_nlo
        jsr fm_dnum
        bcc @str
        asl a                   ; (an int cell)
        ora #$0001
        sta t1
        lda #$0000
        rol a
        sta t1+2
        bra @look
@str:   txa                     ; (X: the ]'s place)
        sec
        sbc f:fm_nlo
        jsr fm_substr
        lda p0
        sta t1
        lda p0+2
        sta t1+2
@look:  lda t1
        sta err_b
        lda t1+2
        sta err_b+2
        jsr fm_isinst
        jsl ts_type_l
        cmp #TY_DICT
        bne @sub
        jsl dict_get_l
        bra @got
@sub:   jsl ts_subscr_l
@got:   lda r0
        sta t0
        lda r0+2
        sta t0+2
        jsr fm_rehold
        pla                     ; after the ]: . [ or the end
        inc a
        sta f:fm_nlo
        cmp f:fm_nhi
        bcs @ok
        jsr fm_chr
        cmp #'.'
        beq @ok
        cmp #'['
        beq @ok
        ldx #ec_fmtfollow & $FFFF
        jml ts_raise_fc_l
@ok:    jmp fm_rest

; t0 an instance (or an exception of a class's own): its attribute or
; item may run its code, so the op is redone in bytecode (U5: until then
; the SystemError).
; Entry A16 I16; exit A16 I16. A, Y, p2 clobbered.
fm_isinst:
        jsl ts_type_l
        cmp #TY_INST
        beq @f
        cmp #TY_EXC
        bne @x
        ldy #EX_CLASS+2
        lda [p2],y
        bne @f
@x:     rts
@f:     jml ts_frame_needed

; A = the number self's characters from A to X spell, carry set, when
; they are all digits (and some); carry clear otherwise. X kept.
; Entry A16 I16; exit A16 I16. A, Y, m0, p1 clobbered.
fm_dnum:
        phx
        tay
        txa
        sta f:fm_lim
        lda #$0000
        jsr fm_p1
        jsr fm_dec
        bcc @no
        sta m0
        tya
        cmp 1,s
        bne @no
        lda m0
        plx
        sec
        rts
@no:    plx
        clc
        rts

; p1 = self's characters from A (a long pointer).
; Entry A16 I16; exit A16 I16. A clobbered.
fm_p1:  clc
        adc f:fm_s
        adc #6
        sta p1
        lda f:fm_s+2
        sta p1+2
        rts

; p0 = a new str of A of self's characters from fm_nlo.
; Entry A16 I16; exit A16 I16. A, X, Y, p1, p2 clobbered.
fm_substr:
        pha
        jsl str_new_l
        lda f:fm_nlo
        jsr fm_p1
        lda p0
        clc
        adc #6
        sta p2
        lda p0+2
        sta p2+2
        pla
        jsl ts_copy_l
        rts

; t0 = the keyword argument self's characters fm_nlo .. X name; X kept.
; KeyError (the name, a str) when there is none.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
fm_kwarg:
        phx                     ; 3,s: the name's end
        lda #$0000
        pha                     ; 1,s: the keyword being looked at
@k:     lda 1,s
        cmp f:fm_kwc
        bcs @none
        asl a                   ; its name (a name cell, in the tuple)
        asl a
        adc #8
        tay
        lda f:fm_kwt
        sta p2
        lda f:fm_kwt+2
        sta p2+2
        lda [p2],y
        lsr a
        lsr a
        asl a
        asl a
        tax
        lda f:nm_entries+2,x    ; its length, then its text (bank 3)
        sta m1
        lda 3,s
        sec
        sbc f:fm_nlo
        cmp m1
        bne @next
        lda f:nm_entries,x
        sta p2
        lda #^nm_text
        sta p2+2
        lda f:fm_nlo
        jsr fm_p1
        ldy #$0000
@c:     cpy m1
        beq @yes
        lda [p1],y
        eor [p2],y
        and #$00FF
        bne @next
        iny
        bra @c
@next:  lda 1,s
        inc a
        sta 1,s
        bra @k
@yes:   pla                     ; its value: after the positional ones
        clc
        adc f:fm_kwb
        asl a
        asl a
        tay
        lda f:fm_args
        sta p2
        lda f:fm_args+2
        sta p2+2
        lda [p2],y
        sta t0
        iny
        iny
        lda [p2],y
        sta t0+2
        plx
        rts
@none:  pla
        pla
        sec
        sbc f:fm_nlo
        jsr fm_substr
        lda p0
        sta err_b
        lda p0+2
        sta err_b+2
        ldx #e_keyerror & $FFFF
        jml ts_raise_l

; ascii(x): repr(x) with every byte past $7F as \xNN, which a native
; repr is already (an instance's __repr__: U5).
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
bi_ascii:
        lda bi_argc
        cmp #1
        beq @one
        sta err_n
        ldx #ec_bione & $FFFF
        jml ts_raise_fc_l
@one:   lda #0
        jsr fc_arg
        jsr fm_inst             ; an instance: its __repr__, tail-called,
        bcc @nat                ; escaped after (FRK_ASCC)
        lda #DN_REPR-DN_FWD
        jsr fm_dfind
        bcc @nat
        lda r0
        sta f:tc_fn
        lda r0+2
        sta f:tc_fn+2
        lda t0
        sta r0
        lda t0+2
        sta r0+2
        lda #FRK_ASCC
        sta f:fr_knext
        rts
@nat:   lda #RS_CALL+BI_ASCII   ; (a container holding one: <ascii>)
        ldx #2
        jsl rs_set_l
        lda #0
        jsr fc_arg
        jsr fm_open
        jsl ts_print_repr_l
        jmp fm_close

; ---- the f-string ops (U4) ---------------------------------------------------------

; t0 = the cell A bytes below vm_sp (4: the top), left there.
; Entry A16 I16; exit A16 I16. A, Y, p2 clobbered.
fm_cell: eor #$FFFF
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
        rts

; Open the capture; close it, r0 = its str.
; Entry A16 I16; exit A16 I16. A clobbered (fm_close: everything).
fm_open: stz cap_n
        lda ts_flags
        ora #TSF_CAPTURE
        sta ts_flags
        rts
fm_close:
        lda ts_flags
        and #$FFFF-TSF_CAPTURE
        sta ts_flags
        jsl ts_str_cap_l
        rts

; CONVERT c: r0 = the top converted (c: 's' str, 'r' repr, 'a' ascii:
; a native repr's own), and off the stack. A str's str is itself.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
fm_opconv:
        lda #4
        jsr fm_cell
        ldy #1
        lda [vm_ip],y
        and #$00FF
        sta f:fm_cv
        cmp #'s'
        bne @conv
        jsr fc_str_t0
        bcc @conv
        lda t0
        sta r0
        lda t0+2
        sta r0+2
        lda #4
        jmp fm_drop
@conv:  jsr fm_inst             ; an instance: its dunder's frame (path 1)
        bcc @nat
        lda f:fm_cv
        cmp #'s'
        bne @r
        lda #FRK_CVS
        jsr fm_strdn
        bcc @nat
        jmp fm_go1
@r:     ldx #FRK_CVR
        cmp #'r'
        beq @rk
        ldx #FRK_CVA
@rk:    phx
        lda #DN_REPR-DN_FWD
        jsr fm_dfind
        pla
        bcc @nat
        jmp fm_go1
@nat:   lda #OP_CONVERT+1       ; (a container holding one: <strc>,
        ldx #0                  ; <ascii>, dn_redirect)
        jsl rs_set_l
        jsr fm_open
        lda f:fm_cv
        jsr fm_conv
        jsr fm_close
        lda #4
        jmp fm_drop

; FORMAT 0: r0 = format(the top); FORMAT 1: format(the cell under the
; top, the top its spec: a str). They go off the stack. A str with no
; spec is itself.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
fm_opfmt:
        lda #$0000
        sta f:fm_sn
        ldy #1
        lda [vm_ip],y
        and #$00FF
        beq @v
        lda #4                  ; the spec
        jsr fm_cell
        lda t0
        clc
        adc #6
        sta f:fm_sp
        lda t0+2
        sta f:fm_sp+2
        ldy #4
        lda [t0],y
        sta f:fm_sn
        lda #8
        bra @get
@v:     lda #4
@get:   jsr fm_cell
        lda f:fm_sn
        bne @fmt
        jsr fc_str_t0
        bcc @fmt
        lda t0
        sta r0
        lda t0+2
        sta r0+2
        brl @drop
@fmt:   jsr fm_inst             ; an instance: its __format__'s frame
        bcc @nat                ; (path 1)
        lda #DN_FORMAT-DN_FWD
        jsr fm_dfind
        bcc @obj
        ldy #1
        lda [vm_ip],y
        and #$00FF
        bne @two
        lda #0                  ; (FORMAT 0: its spec '')
        jsl str_new_l
        lda p0
        sta [vm_sp]
        ldy #2
        lda p0+2
        sta [vm_sp],y
        lda vm_sp
        clc
        adc #4
        sta vm_sp
@two:   lda #FRK_FMT
        jmp fm_go2
@obj:   lda f:fm_sn             ; object's: '' is str(x), its __str__'s
        beq @str                ; frame (the spec gone); else TypeError
        lda #fm_mobject & $FFFF
        jmp fm_raise
@str:   lda #FRK_FMTS
        jsr fm_strdn
        bcc @plain
        pha
        ldy #1
        lda [vm_ip],y
        and #$00FF
        beq @one
        lda vm_sp
        sec
        sbc #4
        sta vm_sp
@one:   pla
        jmp fm_go1
@plain: jsr fm_open             ; (neither: natively)
        jsl ts_print_value_l
        jsr fm_close
        bra @drop
@nat:   lda #OP_FORMAT+1        ; (a container holding one: <strc>)
        ldx #0
        jsl rs_set_l
        jsr fm_open
        jsr fm_value
        jsr fm_close
@drop:  ldy #1                  ; one cell, or two
        lda [vm_ip],y
        and #$00FF
        inc a
        asl a
        asl a
; vm_sp less A: the operands off.
; Entry A16 I16; exit A16 I16. A clobbered.
fm_drop: eor #$FFFF
        sec
        adc vm_sp
        sta vm_sp
        clc
        rts

; BUILD_STRING n: r0 = the n strs on top joined, and off the stack.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
fm_opbstr:
        ldy #1
        lda [vm_ip],y
        asl a
        asl a
        sta m1                  ; (the cells' bytes)
        jsr @first
        stz m0                  ; their length
        ldy #$0000
@len:   cpy m1
        bcs @alloc
        lda [p1],y
        sta p2
        iny
        iny
        lda [p1],y
        sta p2+2
        iny
        iny
        phy
        ldy #4
        lda [p2],y
        ply
        clc
        adc m0
        sta m0
        bcc @len
        lda #$FFFF              ; (past the longest: MemoryError)
        sta m0
@alloc: lda m0
        jsl str_new_l
        jsr @first
        stz m0                  ; where the next goes
        ldy #$0000
@cp:    cpy m1
        bcs @done
        lda [p1],y
        sta t0
        iny
        iny
        lda [p1],y
        sta t0+2
        iny
        iny
        phy
        lda t0                  ; p2: its characters; t1: where they go
        clc
        adc #6
        sta p2
        lda t0+2
        sta p2+2
        lda p0
        clc
        adc #6
        adc m0
        sta t1
        lda p0+2
        sta t1+2
        ldy #4
        lda [t0],y
        tax
        clc
        adc m0
        sta m0
        ldy #$0000
        M8
@b:     cpx #$0000
        beq @bd
        lda [p2],y
        sta [t1],y
        iny
        dex
        bra @b
@bd:    M16
        ply
        bra @cp
@done:  lda p0
        sta r0
        lda p0+2
        sta r0+2
        lda m1
        jmp fm_drop
@first: lda vm_sp               ; p1 = the first cell
        sec
        sbc m1
        sta p1
        lda vm_sp+2
        sta p1+2
        rts

; ---- instances (U5) -----------------------------------------------------------------

; Carry set when t0 is an instance (or an exception of a class's own).
; Entry A16 I16; exit A16 I16. A, Y, p2 clobbered.
fm_inst: jsl ts_type_l
        cmp #TY_INST
        beq @y
        cmp #TY_EXC
        bne @n
        ldy #EX_CLASS+2
        lda [p2],y
        bne @y
@n:     clc
        rts
@y:     sec
        rts

; Carry set and r0 = the dunder A (DN_FWD + A) of the instance t0's
; class; carry clear when t0 is no instance or its class has none. t0
; kept.
; Entry A16 I16; exit A16 I16. Everything but the VM registers and t0
; clobbered.
fm_dfind:
        pha
        lda t0+2
        pha
        lda t0
        pha
        jsr dn_icls
        bcc @no
        lda 5,s
        jsr dn_findt
@no:    pla
        sta t0
        pla
        sta t0+2
        pla
        rts

; What str() of the instance t0 runs: carry set, r0 = its __str__ (A =
; the kind given), else, unless it is an exception (BaseException's str
; stands), its __repr__ (A = FRK_CVR); carry clear: it prints natively.
; Entry A16 I16; exit A16 I16. Everything but the VM registers and t0
; clobbered.
fm_strdn:
        pha
        lda #DN_STR-DN_FWD
        jsr fm_dfind
        bcs @s
        jsl ts_type_l
        cmp #TY_EXC
        beq @no
        lda #DN_REPR-DN_FWD
        jsr fm_dfind
        bcc @no
        pla
        lda #FRK_CVR
        sec
        rts
@s:     pla
        sec
        rts
@no:    pla
        clc
        rts

; Path 1 at CONVERT or FORMAT (2 long): the dunder r0's frame on [x]
; (fm_go1) or [x spec] (fm_go2), kind A; carry set for vm_push.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
fm_go1: sta f:fr_knext
        jsr dn_code
        jsr dn_up1
        bra fm_go
fm_go2: sta f:fr_knext
        jsr dn_code
        lda #2                  ; [x spec] -> [f x spec]
        sta bi_argc
        lda vm_sp+2
        sta bi_args+2
        sta f:bi_base+2
        sta p2+2
        lda vm_sp
        sec
        sbc #8
        sta p2
        sta f:bi_base
        ldy #6
@up:    lda [p2],y
        iny
        iny
        iny
        iny
        sta [p2],y
        dey
        dey
        dey
        dey
        dey
        dey
        bpl @up
        lda t2
        sta [p2]
        ldy #2
        lda t2+2
        sta [p2],y
        lda p2
        clc
        adc #4
        sta bi_args
        lda vm_sp
        clc
        adc #4
        sta vm_sp
fm_go:  inc vm_ip
        inc vm_ip
        sec
        rts

; dn_ret's for the kinds above (X; t0 = the dunder's result): a str in
; the op's (or the call's) place, !a's and ascii()'s escaped; anything
; else is CPython's TypeError, at the op.
; Entry A16 I16; exit A16 I16, carry clear.
fm_kret:
        phx
        jsl ts_type_l
        plx
        cmp #TY_STR
        bne @bad
        cpx #FRK_CVA
        beq @esc
        cpx #FRK_ASCC
        bne @push
@esc:   jsr fm_esc
@push:  jmp dn_pusht0
@bad:   lda vm_ip               ; (the op's start: every kind's op, and the
        dec a                   ; calls, are 2 long)
        dec a
        sta vm_ip
        lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        txa
        ldx #ec_strret & $FFFF
        cmp #FRK_CVS
        beq @r
        cmp #FRK_FMTS
        beq @r
        ldx #ec_fmtret & $FFFF
        cmp #FRK_FMT
        beq @r
        cmp #FRK_FMTC
        beq @r
        ldx #ec_reprret & $FFFF
@r:     jml ts_raise_fc_l
        .assert OPL_CALL = 2, "fm_kret: a call is as long as CONVERT and FORMAT"

; t0 = the str t0 with every byte past $7F as \xNN (ascii()'s), a new
; str when there is one.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
fm_esc: lda t0
        sta p2
        lda t0+2
        sta p2+2
        ldy #4
        lda [p2],y
        sta m1                  ; its length
        stz m0                  ; the bytes to escape
        ldy #6
        ldx m1
@cnt:   beq @cx
        lda [p2],y
        and #$0080
        beq @c1
        inc m0
@c1:    iny
        dex
        bra @cnt
@cx:    lda m0
        bne @some
        rts
@some:  asl a                   ; 3 more each
        adc m0
        adc m1
        pha
        lda t0
        sta p0
        lda t0+2
        sta p0+2
        jsr fc_hold
        pla
        jsl str_new_l           ; p0: the new one
        jsr fm_held             ; t0: the old
        lda t0
        sta p2
        lda t0+2
        sta p2+2
        lda p0
        sta t1
        lda p0+2
        sta t1+2
        ldy #4
        lda [p2],y
        tax
        ldy #6                  ; Y: from; m0: to (an offset)
        lda #6
        sta m0
@cp:    cpx #$0000
        beq @done
        lda [p2],y
        and #$00FF
        cmp #$80
        bcc @plain
        pha
        lda #'\\'
        jsr @put
        lda #'x'
        jsr @put
        lda 1,s
        lsr a
        lsr a
        lsr a
        lsr a
        jsr @hex
        pla
        jsr @hex
        bra @nx
@plain: jsr @put
@nx:    iny
        dex
        bra @cp
@done:  jsr fc_drop
        lda t1
        sta t0
        lda t1+2
        sta t0+2
        rts
@hex:   and #$000F
        cmp #10
        bcc @d
        adc #'a'-'0'-10-1
@d:     adc #'0'
@put:   phy
        ldy m0
        M8
        sta [t1],y
        M16
        ply
        inc m0
        rts

; format(x, spec) of an instance (bi_format's): its class's __format__,
; tail-called with both (FRK_FMTC); without one, object's: '' is str(x),
; anything else a TypeError. Carry clear: x is no instance.
; Entry A16 I16, t0 = x; exit A16 I16. Everything but the VM registers
; clobbered.
fm_fmtinst:
        jsr fm_inst
        bcs @inst
        rts
@inst:  lda #DN_FORMAT-DN_FWD
        jsr fm_dfind
        bcc @obj
        lda r0
        sta f:tc_fn
        lda r0+2
        sta f:tc_fn+2
        lda bi_argc             ; the spec: as given, or ''
        cmp #2
        beq @two
        lda #0
        jsl str_new_l
        bra @put
@two:   lda #1
        jsr fc_arg
        lda t0
        sta p0
        lda t0+2
        sta p0+2
@put:   lda #0
        jsr fc_arg              ; t0: x
        lda f:bi_base           ; [f x spec] in the call's place
        sta p2
        lda f:bi_base+2
        sta p2+2
        ldy #4
        lda t0
        sta [p2],y
        iny
        iny
        lda t0+2
        sta [p2],y
        iny
        iny
        lda p0
        sta [p2],y
        iny
        iny
        lda p0+2
        sta [p2],y
        lda p2
        clc
        adc #12
        sta vm_sp
        stz r0                  ; (r0 0: vm_tail keeps the arguments)
        stz r0+2
        lda #FRK_FMTC
        sta f:fr_knext
        sec
        rts
@obj:   jmp fm_objfmt
; object.__format__(t0, the spec fm_sp/fm_sn): '' is str(t0), as str()
; does it (bi_args[0] is t0); anything else a TypeError. Carry set.
fm_objfmt:
        lda f:fm_sn
        beq @str
        lda #fm_mobject & $FFFF
        jmp fm_raise
@str:   lda #1
        sta bi_argc
        jsl bi_str_l
        sec
        rts

; <objfmt>: object.__format__(self, spec): '' is str(self), anything
; else a TypeError.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
bi_objfmt:
        lda bi_argc
        cmp #2
        beq @two
        dec a
        sta err_n
        ldx #ec_objfmtn & $FFFF
        jml ts_raise_fc_l
@two:   lda #1
        jsr fc_arg
        jsr fc_str_t0
        bcs @str
        lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        ldx #ec_objfmtarg & $FFFF
        jml ts_raise_fc_l
@str:   ldy #4
        lda [p2],y
        sta f:fm_sn
        lda #0
        jsr fc_arg
        jmp fm_objfmt

; <asc>(s): s escaped as ascii() escapes (<ascii>'s).
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
bi_asc: lda #0
        jsr fc_arg
        jsr fm_esc
        lda t0
        sta r0
        lda t0+2
        sta r0+2
        rts

; <pmm>(mode, f, v, strs): <pmod>'s two passes of str % v (fm_mod): mode
; 0, a list of (x, ord(c)) for each %s, %r and %a's value; mode 1, the
; str with strs's items, in order, for those.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
bi_pmm: lda #0
        jsr fc_arg
        lda t0
        lsr a
        inc a
        sta f:fm_pm
        cmp #1
        bne @take
        lda #4
        jsl ls_new_l
        lda p0
        sta f:fm_pl
        lda p0+2
        sta f:fm_pl+2
        jsr fc_hold
        bra @go
@take:  lda #3
        jsr fc_arg
        lda t0
        sta f:fm_pl
        lda t0+2
        sta f:fm_pl+2
        lda #0
        sta f:fm_pk
@go:    lda #2
        jsr fc_arg
        lda t0
        sta t1
        lda t0+2
        sta t1+2
        lda #1
        jsr fc_arg
        jsr fm_mod
        lda f:fm_pm
        cmp #1
        bne @x
        jsr fc_drop
@x:     lda #0
        sta f:fm_pm
        rts

; fm_mod's %s, %r, %a under <pmm> (A = the conversion, t0 the value):
; collecting, (x, ord(c)) onto fm_pl; taking, the next str of fm_pl
; printed (carry set). Carry clear: neither.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
fm_pmval:
        tax
        lda f:fm_pm
        bne @pm
        clc
        rts
@pm:    cmp #1
        bne @take
        phx
        lda #2                  ; (x, ord(c))
        jsl tp_new_l
        ldy #8
        lda t0
        sta [p0],y
        iny
        iny
        lda t0+2
        sta [p0],y
        iny
        iny
        pla
        asl a
        ora #$0001
        sta [p0],y
        iny
        iny
        lda #0
        sta [p0],y
        jsr fc_hold
        lda p0
        sta t1
        lda p0+2
        sta t1+2
        lda f:fm_pl
        sta p1
        lda f:fm_pl+2
        sta p1+2
        jsl ls_append_l
        jsr fc_drop
        sec
        rts
@take:  lda f:fm_pl             ; strs[fm_pk] (a list: its cells at +8)
        sta p2
        lda f:fm_pl+2
        sta p2+2
        ldy #8
        lda [p2],y
        tax
        ldy #10
        lda [p2],y
        sta p2+2
        stx p2
        lda f:fm_pk
        inc a
        sta f:fm_pk
        asl a
        asl a
        tay
        lda [p2],y
        sta t0
        iny
        iny
        lda [p2],y
        sta t0+2
        jsl ts_print_value_l
        sec
        rts

; <fsplit>(s): str.format's fields, as CPython's formatter_parser finds
; them (its errors too), for <pformat>: a list of (text, name, conversion,
; spec): the text before each field, the field's name, its conversion
; (a str of one, or None) and its spec ('' when none: as written, its
; own fields not expanded); then (text, None, None, None) for the text
; after the last, when there is some.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
bi_fsplit:
        lda #0
        jsr fc_arg
        lda t0
        sta f:fm_s
        sta p2
        lda t0+2
        sta f:fm_s+2
        sta p2+2
        ldy #4
        lda [p2],y
        sta f:fm_e
        lda #$0000
        sta f:fm_i
        sta f:fm_mode
        sta f:rs_op
        lda #2
        sta f:fm_depth
        lda #3
        sta f:fm_pm
        lda #4
        jsl ls_new_l
        lda p0
        sta f:fm_pl
        lda p0+2
        sta f:fm_pl+2
        jsr fc_hold
        jsr fm_open
        jsr fm_render
        lda cap_n
        beq @end
        jsr fm_holdcap          ; (the text after the last field)
        jsr fm_holdnone
        jsr fm_holdnone
        jsr fm_holdnone
        jsr fm_tup4
@end:   lda ts_flags
        and #$FFFF-TSF_CAPTURE
        sta ts_flags
        lda #0
        sta f:fm_pm
        jsr fm_held
        jsr fc_drop
        lda t0
        sta r0
        lda t0+2
        sta r0+2
        rts

; <fsplit>'s field (fm_render1's): (the text so far, its name, its
; conversion, its spec) onto fm_pl; the capture emptied.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
fm_split1:
        jsr fm_holdcap
        lda f:fm_nhi            ; its name
        sec
        sbc f:fm_nlo
        jsr fm_substr
        jsr fc_hold
        lda f:fm_cv             ; its conversion
        beq @nc
        lda #1
        jsl str_new_l
        lda f:fm_cv
        ldy #6
        M8
        sta [p0],y
        M16
        jsr fc_hold
        bra @spec
@nc:    jsr fm_holdnone
@spec:  lda f:fm_slo            ; its spec
        and #$7FFF
        beq @ns
        sta f:fm_nlo
        lda f:fm_shi
        sec
        sbc f:fm_nlo
        bra @sp
@ns:    lda #0
@sp:    jsr fm_substr
        jsr fc_hold
; ...the four held, as a tuple, onto fm_pl.
fm_tup4:
        lda #4
        jsl tp_new_l
        lda f:gc_tmpn
        sec
        sbc #16
        sta f:gc_tmpn
        tax
        ldy #8
@c:     lda f:gc_tmp,x
        sta [p0],y
        inx
        inx
        iny
        iny
        cpy #24
        bcc @c
        jsr fc_hold
        lda p0
        sta t1
        lda p0+2
        sta t1+2
        lda f:fm_pl
        sta p1
        lda f:fm_pl+2
        sta p1+2
        jsl ls_append_l
        jmp fc_drop

; Hold the capture's text as a new str, and empty the capture; hold None.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
fm_holdcap:
        jsl ts_str_cap_l
        stz cap_n
        lda r0
        sta p0
        lda r0+2
        sta p0+2
        jmp fc_hold
fm_holdnone:
        lda #C_NONE
        sta p0
        stz p0+2
        jmp fc_hold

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
        cmp #9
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
@subs:  .word @ch, @type, @hex, @idx, @spec, @tch, @grp, @piece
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
@piece: lda err_n               ; (a piece of text in $FC; the next one
        tax                     ; is err_b's)
        lda err_b
        sta err_n
@pl:    lda $FC0000,x
        and #$00FF
        beq @tx
        jsl ts_putc_l
        inx
        bra @pl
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
fm_mconv: .byte "ValueError: Unknown conversion specifier ",1,0
fm_mnot: .byte "ValueError: ",8," not allowed ",8,0
fm_tsign: .byte "Sign",0
fm_tspace: .byte "Space",0
fm_talt: .byte "Alternate form (#)",0
fm_teq: .byte "'=' alignment",0
fm_tzero: .byte "Negative zero coercion (z)",0
fm_tprec: .byte "Precision",0
fm_tint: .byte "in integer format specifier",0
fm_tstr: .byte "in string format specifier",0
fm_tintc: .byte "with integer format specifier 'c'",0
fm_msingle: .byte "ValueError: Single '",1,"' encountered in format string",0
fm_mswitch: .byte "ValueError: cannot switch from ",8," to ",8,0
fm_tman: .byte "manual field specification",0
fm_tauto: .byte "automatic field numbering",0
