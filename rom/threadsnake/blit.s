; =====================================================================
; iigs.blit (graphics U5; docs/design/threadsnake-graphics.md Part 4):
; a w x h bitmap of SHR pixels from a bytearray or str, packed as line
; y's mode packs them (2 a byte on a 320 line, the left one high; 4 on a
; 640 one), whole bytes only: x and w even on a 320 line, multiples of 4
; on a 640 one (Maddy's decision 2). Clipped at every edge, nothing past
; line 199. With key a colour, pixels of that colour are transparent (a
; sprite), through two 256-byte tables made for the key and mode and
; kept until they change. Bank $FF, beside iigs.s; $FE keeps the THUNK
; and the keyword list (modules.s).
; =====================================================================

        LONG bl_blit_l, bl_blit
        LONG sc_copy_l, sc_copy         ; (U6)
        LONG sc_vbl_l, sc_vbl
        LONG sc_ticks_l, sc_ticks

; ---- state ($03:2100-$23FF, graphics' region after bytearray's) -----
bl_keep    = $032100        ; per byte: 1 bits where its pixel is the key's
bl_vk      = $032200        ; per byte: it, the key's pixels 0
bl_kt      = $032300        ; the tables' key and mode: key | shift << 8 | $A500
bl_km      = bl_kt + 2      ; and that, ^ $5AA5 (both: the tables are made)
bl_key     = bl_km + 2      ; this call's key ($FFFF: none)
bl_sh      = bl_key + 2     ; 1: 2 pixels a byte, 2: 4
bl_bw      = bl_sh + 2      ; the bitmap's bytes a row
bl_cols    = bl_bw + 2      ; bytes drawn a row
bl_rows    = bl_cols + 2    ; rows drawn
bl_src     = bl_rows + 2    ; the first drawn row's first byte (4)
bl_dst     = bl_src + 4     ; and where it goes (4)
bl_tk      = bl_dst + 4     ; bytes drawn since the last tick
sc_hi      = bl_tk + 2      ; ticks(): the count's high word,
sc_last    = sc_hi + 2      ; ig_fc as last seen,
sc_chk     = sc_last + 2    ; and sc_hi ^ $5AA5 (else neither is set yet)
BL_END     = sc_chk + 2
        .assert BA_END <= bl_keep && BL_END <= $032400, "blit's state, after bytearray's, in graphics' region"
BL_TICK    = 2048           ; bytes between the frame clock's ticks

; blit(x, y, w, h, data, key=None).
; Entry A16 I16 (bi_args, bi_argc), DBR = $FF; exit A16 I16, r0 None.
bl_blit:
        jsr ig_dsync            ; (the counter clock's sync: #69, #75)
        lda bi_argc             ; the common way: x, y, w, h ints 0-32767,
        cmp #5                  ; data and key positional, read straight
        bcc @slow               ; off their cells (as plot's)
        cmp #7
        bcs @slow
        lda f:bi_kwc
        bne @slow
        ldy #2
        lda [bi_args],y
        ldy #6
        ora [bi_args],y
        ldy #10
        ora [bi_args],y
        ldy #14
        ora [bi_args],y
        bne @slow
        ldx #$0000              ; X: the cell's offset, by 4; ig_v by 2
        txy
@int:   lda [bi_args],y
        lsr a
        bcc @slow
        sta f:ig_v,x
        iny
        iny
        iny
        iny
        inx
        inx
        cpx #8
        bne @int
        ldy #16                 ; data, raw
        lda [bi_args],y
        sta f:ig_v+8
        ldy #18
        lda [bi_args],y
        sta f:ig_vh+8
        lda #$FFFF              ; key: not given, unless sixth
        sta f:ig_vh+10
        lda bi_argc
        cmp #6
        bne @go
        ldy #20
        lda [bi_args],y
        sta f:ig_v+10
        ldy #22
        lda [bi_args],y
        sta f:ig_vh+10
        bra @go
@slow:  lda #ig_kwblit & $FFFF
        sta f:ig_kwl
        ldx #bl_spec & $FFFF
        jsr ig_args
@go:    lda f:ig_v+8            ; t0 = data: its bytes p1, length m1
        sta t0
        lda f:ig_vh+8
        sta t0+2
        jsr bl_data
        lda f:ig_v+2            ; the mode: line y's (clamped to the screen)
        bpl @y0
        lda #$0000
@y0:    cmp #200
        bcc @y1
        lda #199
@y1:    tax
        lda f:IG_SCB,x
        ldx #1
        bit #$0080
        beq @sh
        inx
@sh:    txa
        sta f:bl_sh
        asl a                   ; x and w whole bytes: A = 1 or 3
        dec a
        pha
        and f:ig_v
        bne @align
        pla
        and f:ig_v+4
        beq @aligned
        pha
@align: pla
        ldx #ef_blx2 & $FFFF
        lda f:bl_sh
        cmp #1
        beq @ae
        ldx #ef_blx4 & $FFFF
@ae:    jml ts_raise_ff_l
@aligned:
        lda f:bl_sh             ; the bytes a row
        tax
        lda f:ig_v+4
@bw:    lsr a
        dex
        bne @bw
        sta f:bl_bw
        lda m1                  ; (m1: the data's length, kept)
        pha
        lda f:ig_v+6            ; need = bw * h <= the data's length
        tax
        lda f:bl_bw
        jsr bl_mul
        pla
        sta m1
        lda mp+2
        bne @short
        lda mp
        cmp m1
        beq @key
        bcc @key
@short: lda m1                  ; "blit's data has 32 bytes; it needs 36"
        sta err_n
        lda mp
        sta err_b
        lda mp+2
        sta err_b+2
        ldx #ef_bllen & $FFFF
        jml ts_raise_ff_l
@key:   jsr bl_getkey
        jsr bl_clip             ; carry set: nothing to draw
        bcc @draw
        jmp ig_none
@draw:  lda f:bl_key
        cmp #$FFFF
        beq @plain
        jsr bl_tables
        jsr bl_masked
        jmp ig_none
@plain: jsr bl_copy
        jmp ig_none

; p1 = the bytes of t0 (a str or bytearray), m1 = how many; TypeError
; for anything else ("blit's data must be a bytearray or str, not list").
; Entry A16 I16; exit A16 I16. A, Y, p2 clobbered.
bl_data:
        lda t0+2
        beq @bad
        sta p2+2
        lda t0
        sta p2
        and #$0003
        bne @bad
        lda [p2]
        and #$00FF
        cmp #TY_STR
        bne @nstr
        ldy #4
        lda [p2],y
        sta m1
        lda p2
        clc
        adc #6
        sta p1
        lda p2+2
        sta p1+2
        rts
@nstr:  cmp #TY_BYTES
        bne @bad
        ldy #4
        lda [p2],y
        sta m1
        ldy #8
        lda [p2],y
        clc
        adc #6
        sta p1
        ldy #10
        lda [p2],y
        sta p1+2
        rts
@bad:   lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        ldx #ef_bldata & $FFFF
        jml ts_raise_ff_l

; bl_key = key (ig_v+10, ig_vh+10: $FFFF not given), $FFFF for none or
; None; a colour 0-15 (0-3 when 4 pixels a byte), CPython's TypeError for
; a non-int.
; Entry A16 I16; exit A16 I16. A, X, t0, m0 clobbered (p1, m1 kept).
bl_getkey:
        lda f:ig_vh+10
        cmp #$FFFF
        beq @none
        sta t0+2
        lda f:ig_v+10
        sta t0
        cmp #C_NONE
        bne @int
        lda t0+2
        beq @none
@int:   lda m1
        pha
        jsl bi_int_l            ; m0 = it
        pla
        sta m1
        ldx #ef_igc16 & $FFFF
        lda #16
        pha
        lda f:bl_sh
        cmp #1
        beq @lim
        pla
        lda #4
        pha
        ldx #ef_igc4 & $FFFF
@lim:   lda m0+2
        bne @bad
        lda m0
        cmp 1,s
        bcs @bad
        pla
        lda m0
        sta f:bl_key
        rts
@bad:   pla
        jml ts_raise_ff_l
@none:  lda #$FFFF
        sta f:bl_key
        rts

; Clip the bitmap at (x, y) to the screen: bl_cols, bl_rows, bl_src
; (from p1, the data) and bl_dst; carry set when nothing shows.
; Entry A16 I16; exit A16 I16. A, X, m0, m1, mp clobbered.
bl_clip:
        bra @go
@nn:    sec                     ; (nothing: in reach of the branches below)
        rts
@go:    lda f:bl_sh             ; bx = x >> shift (signed)
        tax
        lda f:ig_v
@sx:    cmp #$8000
        ror a
        dex
        bne @sx
        sta m0                  ; m0 = bx
        clc                     ; c1 = min(bx + bw, 160)
        adc f:bl_bw
        bvs @r160               ; (past 32767: past the edge)
        bmi @nn                 ; (still left of 0)
        cmp #160
        bcc @c1
@r160:  lda #160
@c1:    sta m0+2                ; m0+2 = c1
        lda m0                  ; c0 = max(bx, 0)
        bpl @c0
        lda #$0000
@c0:    cmp m0+2
        bcs @nn                 ; (c0 >= c1, or bx past the right)
        sta mp                  ; mp = c0
        lda m0+2
        sec
        sbc mp
        sta f:bl_cols
        lda mp                  ; the source's column: c0 - bx
        sec
        sbc m0
        clc
        adc p1
        sta f:bl_src
        lda p1+2
        sta f:bl_src+2
        lda f:ig_v+2            ; rows: r0 = max(y, 0), r1 = min(y + h, 200)
        bmi @neg
        cmp #200
        bcs @none
        sta mp+2                ; mp+2 = r0
        clc
        adc f:ig_v+6
        bra @r1
@neg:   clc
        adc f:ig_v+6
        bmi @none               ; (y + h <= 0)
        beq @none
        stz mp+2
@r1:    bvs @r200
        cmp #200
        bcc @rr
@r200:  lda #200
@rr:    sec
        sbc mp+2
        sta f:bl_rows
        lda mp+2                ; source rows skipped: r0 - y, times bw
        sec
        sbc f:ig_v+2
        beq @dst
        tax                     ; (r0 - y) * bw
        lda mp
        pha
        lda mp+2
        pha
        lda f:bl_bw
        jsr bl_mul
        lda mp
        tax
        pla
        sta mp+2
        pla
        sta mp
        txa
        clc
        adc f:bl_src
        sta f:bl_src
@dst:   lda mp+2                ; dst = $E1:2000 + r0 * 160 + c0
        asl a                   ; (r0 * 160 = r0 * 128 + r0 * 32)
        asl a
        asl a
        asl a
        asl a
        sta m0
        asl a
        asl a
        clc
        adc m0
        adc mp
        clc
        adc #IG_PIX & $FFFF
        sta f:bl_dst
        lda #^IG_PIX
        sta f:bl_dst+2
        clc
        rts
@none:  sec
        rts

; mp = A * X (16 x 16 bits, unsigned): X's bits shifted out (h's, so
; few).
; Entry A16 I16; exit A16 I16. A, X, m0 clobbered.
bl_mul: sta m0
        stz m0+2
        stz mp
        stz mp+2
        txa
@l:     beq @x
        lsr a
        tax
        bcc @n
        lda mp
        clc
        adc m0
        sta mp
        lda mp+2
        adc m0+2
        sta mp+2
@n:     asl m0
        rol m0+2
        txa
        bra @l
@x:     rts

; The rows' state on the direct page: p1 the first row's bitmap bytes, p2
; its screen bytes, m0 the rows, m1 the bytes a row, t1 the bitmap's
; bytes a row, t2 the bytes since the last tick.
; Entry A16 I16; exit A16 I16. A clobbered.
bl_dp:  lda f:bl_src
        sta p1
        lda f:bl_src+2
        sta p1+2
        lda f:bl_dst
        sta p2
        lda #^IG_PIX
        sta p2+2
        lda f:bl_rows
        sta m0
        lda f:bl_cols
        sta m1
        lda f:bl_bw
        sta t1
        stz t2
        rts

; On to the next row: p1 by bw, p2 by 160, a tick when BL_TICK bytes have
; been drawn since the last; Z set when no rows are left.
; Entry A16 I16, DBR = $FF; exit A16 I16. A clobbered.
bl_nx:  lda p1
        clc
        adc t1
        sta p1
        lda p2
        clc
        adc #160
        sta p2
        lda t2
        clc
        adc m1
        cmp #BL_TICK
        bcc @t
        jsr ig_dtick
        lda #$0000
@t:     sta t2
        dec m0
        rts

; Each row by MVN: m1 bytes from p1 to p2.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
bl_copy:
        M8
        lda #$54                ; MVN $E1, the data's bank; RTL
        sta f:ba_stub
        lda #^IG_PIX
        sta f:ba_stub+1
        lda f:bl_src+2
        sta f:ba_stub+2
        lda #$6B
        sta f:ba_stub+3
        M16
        jsr bl_dp
@row:   ldx p1
        ldy p2
        lda m1
        dec a
        phb
        jsl ba_stub
        plb
        jsr bl_nx
        bne @row
        rts

; Each row a byte at a time: the screen's byte kept where the bitmap's
; pixel is the key, the bitmap's elsewhere (bl_keep, bl_vk, read with
; DBR = their bank inside a row).
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
bl_masked:
        jsr bl_dp
@row:   phb
        pea (^bl_keep) * $0101
        plb
        plb
        lda #$0000              ; (B = 0: tax takes the byte alone)
        tay
        M8
@b:     lda [p1],y
        tax
        lda [p2],y
        and a:bl_keep & $FFFF,x
        ora a:bl_vk & $FFFF,x
        sta [p2],y
        iny
        cpy m1
        bne @b
        M16
        plb
        jsr bl_nx
        bne @row
        rts

; bl_keep and bl_vk for bl_key and bl_sh, unless they're made already.
; Entry A16 I16; exit A16 I16. A, X, Y, m0 clobbered.
bl_tables:
        lda f:bl_sh             ; the tag: key | shift << 8 | $A500
        xba
        ora f:bl_key
        ora #$A500
        cmp f:bl_kt
        bne @make
        eor #$5AA5
        cmp f:bl_km
        bne @make
        rts
@make:  pha
        lda #$0000              ; (made: or a raise half way leaves no tag)
        sta f:bl_kt
        lda f:bl_sh             ; m0 = the key in every pixel of a byte
        cmp #1
        bne @k4a
        lda f:bl_key
        asl a                   ; *$11
        asl a
        asl a
        asl a
        ora f:bl_key
        bra @kk
@k4a:   lda f:bl_key
        sta m0                  ; *$55
        asl a
        asl a
        ora m0
        sta m0
        asl a
        asl a
        asl a
        asl a
        ora m0
@kk:    sta m0
        ldx #$0000
@v:     txa                     ; per byte v: t = v ^ kk; a pixel whose
        eor m0                  ; bits are all 0 there is the key's
        sta m0+2
        ldy #$0000              ; Y: keep
        lda f:bl_sh
        cmp #1
        bne @f4
        lda m0+2
        and #$00F0
        bne @lo
        tya
        ora #$00F0
        tay
@lo:    lda m0+2
        and #$000F
        bne @put
        tya
        ora #$000F
        tay
        bra @put
@f4:    lda #$00C0              ; four fields: $C0, $30, $0C, $03
@fld:   pha
        and m0+2
        bne @nf
        tya
        ora 1,s
        tay
@nf:    pla
        lsr a
        lsr a
        bne @fld
@put:   tya
        M8
        sta f:bl_keep,x
        eor #$FF
        sta m0+2
        txa
        and m0+2
        sta f:bl_vk,x
        M16
        inx
        cpx #256
        bne @v
        pla
        sta f:bl_kt
        eor #$5AA5
        sta f:bl_km
        rts

; ---- copy, vbl, ticks (U6) ----------------------------------------------

; A = the larger of A and the word at X (both small and signed).
; Entry A16 I16; exit A16 I16.
sc_max: pha
        sec
        sbc 0,x
        bmi @x
        pla
        rts
@x:     pla
        lda 0,x
        rts
; A = the smaller.
sc_min: pha
        sec
        sbc 0,x
        bpl @x
        pla
        rts
@x:     pla
        lda 0,x
        rts

; copy(x0, y0, x1, y1, dx, dy): the box with those corners (inclusive)
; moved by (dx, dy), as if read whole before any of it is written:
; scrolling. Whole bytes, as blit's: x0, x1 + 1 and dx even on a 320
; line (line y0's mode), multiples of 4 on a 640 one. What would come
; from off the screen, or land off it, isn't moved. Rows go in the order
; that never reads a row already written; a row moving right over itself
; goes by MVP (descending), the rest by MVN.
; Entry A16 I16 (bi_args, bi_argc), DBR = $FF; exit A16 I16, r0 None.
sc_copy:
        jsr ig_dsync            ; (the counter clock's sync: #69, #75)
        ldx #sc_spec & $FFFF
        jsr ig_args
        lda f:ig_v              ; the corners in order (small signed ints)
        sec
        sbc f:ig_v+4
        bmi @xo
        lda f:ig_v
        pha
        lda f:ig_v+4
        sta f:ig_v
        pla
        sta f:ig_v+4
@xo:    lda f:ig_v+2
        sec
        sbc f:ig_v+6
        bmi @yo
        lda f:ig_v+2
        pha
        lda f:ig_v+6
        sta f:ig_v+2
        pla
        sta f:ig_v+6
@yo:    lda f:ig_v+2            ; the mode: line y0's, clamped
        bpl @l0
        lda #$0000
@l0:    cmp #200
        bcc @l1
        lda #199
@l1:    tax
        lda f:IG_SCB,x
        ldx #1
        bit #$0080
        beq @sh
        inx
@sh:    stx m1                  ; m1: the shift (1 or 2)
        txa
        asl a
        dec a                   ; the mask: 1 or 3
        sta m1+2
        lda f:ig_v+4
        inc a
        ora f:ig_v
        ora f:ig_v+8
        and m1+2
        beq @al
        ldx #ef_scx2 & $FFFF
        lda m1
        cmp #1
        beq @ae
        ldx #ef_scx4 & $FFFF
@ae:    jml ts_raise_ff_l
@al:    lda f:ig_v              ; bytes: bx0, bx1 (past), bdx; signed shifts
        jsr sc_sh
        sta t0                  ; t0 = bx0
        lda f:ig_v+4
        inc a
        jsr sc_sh
        sta t0+2                ; t0+2 = bx1
        lda f:ig_v+8
        jsr sc_sh
        sta t2                  ; t2 = bdx
        lda f:ig_v+10
        sta t2+2                ; t2+2 = dy
        lda #$0000              ; c0 = max(bx0, 0, -bdx)
        sec
        sbc t2
        sta mp
        lda t0
        ldx #$0000
        jsr sc_max0
        ldx #mp
        jsr sc_max
        sta t0
        lda #160                ; c1 = min(bx1, 160, 160 - bdx)
        sec
        sbc t2
        sta mp
        lda t0+2
        ldx #mp
        jsr sc_min
        cmp #160
        bmi @c1
        lda #160
@c1:    sta t0+2
        sec
        sbc t0
        bmi @none
        beq @none
        sta m0                  ; m0: bytes a row
        lda #$0000              ; r0 = max(y0, 0, -dy)
        sec
        sbc t2+2
        sta mp
        lda f:ig_v+2
        ldx #$0000
        jsr sc_max0
        ldx #mp
        jsr sc_max
        sta t1
        lda #200                ; r1 = min(y1 + 1, 200, 200 - dy)
        sec
        sbc t2+2
        sta mp
        lda f:ig_v+6
        inc a
        ldx #mp
        jsr sc_min
        cmp #200
        bmi @r1
        lda #200
@r1:    sta t1+2
        sec
        sbc t1
        bmi @none
        bne @some
@none:  jmp ig_none
@some:  sta m0+2                ; m0+2: rows
        jmp sc_rows

; A >> m1, arithmetic (m1: 1 or 2).
; Entry A16 I16; exit A16 I16. X clobbered.
sc_sh:  ldx m1
@s:     cmp #$8000
        ror a
        dex
        bne @s
        rts
; A = max(A, 0).
sc_max0:
        ora #$0000
        bpl @x
        lda #$0000
@x:     rts

; copy's rows: m0 bytes a row, m0+2 rows from t1 (or up from t1+2 - 1 when
; dy > 0), columns from t0, by (t2 bytes, t2+2 rows).
; Entry A16 I16; exit A16 I16, r0 None.
sc_rows:
        ldy #160                ; the row to start at, and the step
        lda t1
        ldx t2+2
        beq @first
        bmi @first
        lda t1+2                ; down: the last row first, going up
        dec a
        ldy #-160 & $FFFF
@first: sty t3                  ; t3: the step
        jsr sc_160
        clc
        adc t0
        adc #IG_PIX & $FFFF
        sta p1                  ; p1: the source row's first byte
        lda t2+2                ; p2 = p1 + dy * 160 + bdx
        jsr sc_160
        clc
        adc t2
        adc p1
        sta p2
        M8                      ; MVN, or MVP for a row moving right over
        lda #$54                ; itself; $E1 to $E1; RTL
        ldx t2+2
        bne @op
        ldx t2
        beq @op
        bmi @op
        lda #$44
@op:    sta f:ba_stub
        lda #^IG_PIX
        sta f:ba_stub+1
        sta f:ba_stub+2
        lda #$6B
        sta f:ba_stub+3
        cmp f:ba_stub           ; (keep the opcode in mind: Z below)
        M16
        lda f:ba_stub
        and #$00FF
        sta t1                  ; t1: the opcode
        stz t2                  ; t2: bytes since the last tick
@row:   ldx p1
        ldy p2
        lda t1
        cmp #$0044
        bne @mvn
        txa                     ; MVP: from the rows' ends
        clc
        adc m0
        dec a
        tax
        tya
        clc
        adc m0
        dec a
        tay
@mvn:   lda m0
        dec a
        phb
        jsl ba_stub
        plb
        lda p1
        clc
        adc t3
        sta p1
        lda p2
        clc
        adc t3
        sta p2
        lda t2
        clc
        adc m0
        cmp #BL_TICK
        bcc @t
        jsr ig_dtick
        lda #$0000
@t:     sta t2
        dec m0+2
        bne @row
        jmp ig_none

; A = A * 160 (small and signed).
; Entry A16 I16; exit A16 I16. mp clobbered.
sc_160: asl a
        asl a
        asl a
        asl a
        asl a
        sta mp
        asl a
        asl a
        clc
        adc mp
        rts

; vbl(): wait until the next vertical blank starts ($C019 bit 7 rising:
; out of a blank first, if in one), through vm_poll (Ctrl-C, KILL, and
; the frame routine, which counts the frame).
; Entry A16 I16 (bi_args, bi_argc), DBR = $FF; exit A16 I16, r0 None.
sc_vbl: ldx #0
        ldy #0
        jsl bi_nargs_l
@out:   jsl vm_poll_l
        lda f:$00C019
        and #$0080
        bne @out
@in:    jsl vm_poll_l
        lda f:$00C019
        and #$0080
        beq @in
        jsl vm_poll_l           ; (the edge counted now: ticks() sees it)
        jmp ig_none

; ticks(): the frames (60ths of a second) the frame routine has counted
; (ig_fc, from import iigs on), carried past 16 bits: an int.
; Entry A16 I16 (bi_args, bi_argc), DBR = $FF; exit A16 I16, r0 the int.
sc_ticks:
        ldx #0
        ldy #0
        jsl bi_nargs_l
        lda f:ig_mon            ; (an edge already passed counted first, so
        beq @now                ; the count is now's)
        jsr ig_frame
@now:   lda f:sc_hi             ; a high word not set yet: 0
        eor #$5AA5
        cmp f:sc_chk
        beq @set
        lda #$0000
        sta f:sc_hi
        lda f:ig_fc
        sta f:sc_last
        lda #$5AA5
        sta f:sc_chk
@set:   lda f:ig_fc             ; below the last seen: it wrapped
        cmp f:sc_last
        sta f:sc_last
        bcs @r
        lda f:sc_hi
        inc a
        and #$3FFF              ; (31 bits: 2^30 frames, 207 days)
        sta f:sc_hi
        eor #$5AA5
        sta f:sc_chk
@r:     lda f:sc_last           ; r0 = hi:lo << 1 | 1
        asl a
        ora #$0001
        sta r0
        lda f:sc_hi
        rol a
        sta r0+2
        rts

sc_spec: .word 6, 6, 0
        .word 0, 0, 0, IGK_XYR, ef_igxy & $FFFF
        .word 0, 0, 0, IGK_XYR, ef_igxy & $FFFF
        .word 0, 0, 0, IGK_XYR, ef_igxy & $FFFF
        .word 0, 0, 0, IGK_XYR, ef_igxy & $FFFF
        .word 0, 0, 0, IGK_XYR, ef_igxy & $FFFF
        .word 0, 0, 0, IGK_XYR, ef_igxy & $FFFF

bl_spec: .word 6, 5, 1
        .word 0, 0, 0, IGK_ANY, 0
        .word 0, 0, 0, IGK_ANY, 0
        .word 0, 0, 0, 32768, ef_blwh & $FFFF
        .word 0, 0, 0, 32768, ef_blwh & $FFFF
        .word 0, 0, 0, 0, 0
        .word MT_FIRST+J_KEY, 0, 0, 0, 0

ef_blx2:   .byte "ValueError: blit's x and w must be even on a 320 line",0
ef_blx4:   .byte "ValueError: blit's x and w must be multiples of 4 on a 640 line",0
ef_bllen:  .byte "ValueError: blit's data has ",5," bytes; it needs ",6,0
ef_bldata: .byte "TypeError: blit's data must be a bytearray or str, not ",2,0
ef_blwh:   .byte "ValueError: blit's w and h must be in range(0, 32768)",0
ef_scx2:   .byte "ValueError: copy's x0, x1 + 1 and dx must be even on a 320 line",0
ef_scx4:   .byte "ValueError: copy's x0, x1 + 1 and dx must be multiples of 4 on a 640 line",0
