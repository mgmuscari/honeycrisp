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
        LONG sc_copy_l, sc_copy         ; (U6; vbl and ticks are iigs.s's)

; ---- state ---------------------------------------------------------------
; The key tables last from call to call (made once per key and mode), so
; they are in bank $00's free run past the track buffer, not in graphics'
; region ($03:2000-$29FF), whose bytes the 3.5" driver's sector buffers
; share (sony.s sn_raw ..): a read there could leave the tag matching
; tables it overwrote (src/ram_map.rs lints the map). One bank: bl_masked
; and sprite.s read them with DBR = their bank.
bl_keep    = $009200        ; per byte: 1 bits where its pixel is the key's
bl_vk      = $009300        ; per byte: it, the key's pixels 0
bl_kt      = $009400        ; the tables' key and mode: key | shift << 8 | $A500
bl_km      = bl_kt + 2      ; and that, ^ $5AA5 (both: the tables are made)
        .assert TC_END <= bl_keep && bl_km + 2 <= $C000 && ^bl_keep = ^bl_vk, "blit's key tables in bank $00's free run, after the track buffer"
; per call ($03:2300-$23FF, graphics' region after bytearray's)
bl_key     = $032300        ; this call's key ($FFFF: none)
bl_sh      = bl_key + 2     ; 1: 2 pixels a byte, 2: 4
bl_bw      = bl_sh + 2      ; the bitmap's bytes a row
bl_cols    = bl_bw + 2      ; bytes drawn a row
bl_rows    = bl_cols + 2    ; rows drawn
bl_src     = bl_rows + 2    ; the first drawn row's first byte (4)
bl_dst     = bl_src + 4     ; and where it goes (4)
bl_tk      = bl_dst + 4     ; bytes drawn since the last tick
bl_tlim    = bl_tk + 2      ; bl_nx ticks at this many (BL_TICK, or bl_rowtick's)
BL_END     = bl_tlim + 2
        .assert BA_END <= bl_key && BL_END <= fe_tab && fe_tab + 2 * FE_640 <= $032A00, "blit's state, after bytearray's, and fill's ends after it, in graphics' region"
BL_TICK    = 640            ; bytes moved by MVN between the frame clock's
                            ; ticks (~9 cycles a byte to the slow side: with
                            ; a row's 160 more, under a blank, ~9,900);
                            ; bl_rowtick's for rows a byte at a time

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
        lda #$0000              ; (no mask: sprite.s's draw sets one)
        sta f:sp_mk
; ...p1 the data's bytes, m1 how many, ig_v = x, y, w, h, ig_v+10 and
; ig_vh+10 the key's cell ($FFFF high: none), sp_mk a mask's offset from
; the data (0: none): the rest of blit (sprite.s draw's fallback joins
; here, graphics U8).
bl_core:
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
        jsl cl_blit_l           ; (modules.s) carry set: nothing to draw
        bcc @draw
        jmp ig_none
@draw:  lda f:sp_mk             ; a sprite's mask (sprite.s, graphics U8):
        beq @nmk                ; key 0's tables, in this line's mode
        lda #$0000
        sta f:bl_key
        jsr bl_tables
        jsr sp_mloop
        jmp ig_none
@nmk:   lda f:bl_key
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
        lda #BL_TICK            ; (MVN's; bl_rowtick's for bytes)
        sta f:bl_tlim
        bra bl_sv               ; (the first row's edges)

; On to the next row: p1 by bw, p2 by 160, a tick when BL_TICK bytes have
; been drawn since the last; Z set when no rows are left. The clip's
; edges: this row's put back, the next's kept.
; Entry A16 I16, DBR = $FF; exit A16 I16. A, X clobbered.
bl_nx:  jsr bl_fx
        lda p1
        clc
        adc t1
        sta p1
        lda p2
        clc
        adc #160
        sta p2
        jsr bl_sv
        lda t2
        clc
        adc m1
        cmp f:bl_tlim
        bcc @t
        jsr ig_dtick
        lda #$0000
@t:     sta t2
        dec m0
        rts

; The bytes of the row at p2 the clip's edge cuts (cl_bm: cl_blit's,
; copy's), kept before it is drawn (bl_sv) and their pixels outside the
; clip put back after (bl_fx); nothing when the clip cuts no byte.
; Entry A16 I16; exit A16 I16. A, X clobbered.
bl_sv:  lda f:cl_bm
        beq bl_x
        ldx p2
        jsl cl_save_l
bl_x:   rts
bl_fx:  lda f:cl_bm
        beq bl_x
        jsl cl_fix_l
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
        jsr bl_rowtick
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

; The byte-at-a-time rows' clock (bl_masked's, sprite.s sp_mloop's): a
; tick at a row's end once another row would take the bytes since the
; last past 160 (~51 cycles a byte: ~8,200, under a blank), so a 160-byte
; row ticks every row and an 8-byte one every 20.
; Entry A16 I16, after bl_dp (m1); exit A16 I16. A clobbered.
bl_rowtick:
        lda #161
        sec
        sbc m1
        sta f:bl_tlim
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
        txa                     ; (a tick each 32 bytes, ~6,000 cycles:
        bit #$001F              ; the tables cost ~50,000, graphics U8)
        bne @nt
        jsr ig_dtick
@nt:    cpx #256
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
; from off the screen, or land off it or outside the clip (iigs.clip, in
; line y0's mode: where copy writes, never where it reads), isn't moved.
; Rows go in the order that never reads a row already written; a row
; moving right over itself goes by MVP (descending), the rest by MVN.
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
        lda m1                  ; t3: the mode's place in the clip's, + 2
        asl a
        sta t3
        tax
        lda f:cl_b0-2,x         ; c0 = max(bx0, 0, the clip's first - bdx)
        sec
        sbc t2
        sta mp
        lda t0
        ldx #$0000
        jsr sc_max0
        ldx #mp
        jsr sc_max
        sta t0
        ldx t3                  ; c1 = min(bx1, 160, its past-last - bdx)
        lda f:cl_b1-2,x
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
        lda f:cl_y0             ; r0 = max(y0, 0, the clip's top - dy)
        sec
        sbc t2+2
        sta mp
        lda f:ig_v+2
        ldx #$0000
        jsr sc_max0
        ldx #mp
        jsr sc_max
        sta t1
        lda f:cl_ye             ; r1 = min(y1 + 1, 200, its bottom + 1 - dy)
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
        jsl cl_cset_l           ; (the clip's edges where it writes)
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
        clc                     ; (dy * 160 + bdx < 0 wraps with a carry)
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
@row:   jsr bl_sv               ; (the clip's edges: blit's rule)
        ldx p1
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
        jsr bl_fx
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
