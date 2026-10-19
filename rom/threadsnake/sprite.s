; =====================================================================
; Compiled sprites (graphics U8; docs/design/threadsnake-graphics.md
; Part 5): iigs.sprite(w, h, data, key=None) turns a bitmap, packed as
; blit's, into 65816 code that stores its bytes, and iigs.draw(s, x, y)
; runs that code where the sprite is wholly in the clip (iigs.clip: the
; screen unless one is set), at whole bytes,
; on a line of the mode it was compiled for; anywhere else it is blit's
; draw of the same bytes. The code is only these templates, at 16-bit M
; and X throughout (reviewer #18.1; rom.rs decodes it as it runs):
;   REP #$30                            the prologue
;   LDA #v / STA $E1xxxx,X              a pair of opaque bytes
;   LDA $E1xxxx,X / AND #keep / ORA #v / STA $E1xxxx,X   partly keyed
;   JSL sp_tick_l                       the frame clock, every ~6,000 cycles
;   RTL
; keep and v are blit's own (bl_keep, bl_vk), so the bytes are blit's.
; With mask= instead of key=, a pixel shows where its mask pixel isn't 0:
; keep is bl_keep's for key 0, of the mask's byte, and v the data's
; bits outside it; draw's fallback is blit's with sp_mloop's rows.
; Bank $FF, beside blit.s; $FE keeps the THUNKs (modules.s).
; =====================================================================

        LONG sp_sprite_l, sp_sprite
        LONG sp_draw_l, sp_draw
        LONG sp_tick_l, sp_tick

; ---- state ($03:2440-$24CB: after fill's ends, fe_tab $2400-$2423 on the
; main line, and before sony.s's sn_hdr at $24CC) ----------------------
sp_cx      = $032440        ; the code draw runs: its first byte (4; rom.rs)
sp_cn      = sp_cx + 4      ; and its length
sp_emit    = sp_cn + 2      ; sp_gen: 0 counting, else writing
sp_n       = sp_emit + 2    ; sp_gen: where the next byte goes (or the count)
sp_est     = sp_n + 2       ; the stores' cycles since the last tick (estimated)
sp_r       = sp_est + 2     ; the row
sp_at      = sp_r + 2       ; its first byte's address on the screen
sp_m       = sp_at + 2      ; a pair's keep mask
sp_v       = sp_m + 2       ; and its bytes
sp_dn      = sp_v + 2       ; the data's bytes (bw * h)
sp_src     = sp_dn + 2      ; the data's first byte (4)
sp_h       = sp_src + 4     ; the rows
sp_mk      = sp_h + 2       ; a mask's offset from its data (0: none;
                            ; blit.s bl_core's fallback reads it)
sp_msrc    = sp_mk + 2      ; the mask's first byte (4)
sp_tot     = sp_msrc + 4    ; the stores' cycles in all (estimated)
SP_END     = sp_tot + 2
        .assert fe_tab + 2 * FE_640 <= sp_cx && SP_END <= sn_hdr, "the sprites' state, after fill's ends (iigs.s fe_tab) and before sony.s's (sn_hdr)"
SP_TICK    = 6000           ; the stores' cycles between the code's ticks
SP_LONG    = 2500           ; past this, the code syncs first and ticks last
                            ; (a shorter draw can't hide a blank, ~4,500)

; ---- a sprite (TY_SPRITE; the collector never looks inside) -----------
SP_W       = 4              ; its width, in pixels
SP_H       = 6              ; its height
SP_KEY     = 8              ; its key ($FFFF: none)
SP_SH      = 10             ; the mode it was compiled for: 1 (320), 2 (640)
SP_BW      = 12             ; its bytes a row
SP_CODE    = 14             ; its code's offset in it
SP_CLEN    = 16             ; and length
SP_N       = 18             ; its data's bytes
SP_MK      = 20             ; 1: a mask follows the data, as many bytes
SP_TK      = 22             ; 1: its code ticks the clock (SP_LONG)
SP_DATA    = 24             ; the data, as given when it was made

; sprite(w, h, data, key=None, mask=None).
; Entry A16 I16 (bi_args, bi_argc), DBR = $FF; exit A16 I16, r0 the sprite.
sp_sprite:
        jsr ig_dsync            ; (the counter clock's sync: #69, #75)
        lda #ig_kwsprite & $FFFF ; (key=, mask=: $FE's list)
        sta f:ig_kwl
        ldx #sp_spec & $FFFF
        jsr ig_args
        lda f:IG_SCB            ; the mode: line 0's, now
        ldx #1
        bit #$0080
        beq @sh
        inx
@sh:    txa
        sta f:bl_sh
        jsr sp_data             ; p1, m1: the data's bytes
        lda f:bl_sh             ; w whole bytes
        asl a
        dec a
        and f:ig_v
        beq @al
        ldx #ef_spw2 & $FFFF
        lda f:bl_sh
        cmp #1
        beq @ae
        ldx #ef_spw4 & $FFFF
@ae:    jml ts_raise_ff_l
@al:    lda f:bl_sh             ; bw = w >> shift
        tax
        lda f:ig_v
@bw:    lsr a
        dex
        bne @bw
        sta f:bl_bw
        lda m1                  ; need = bw * h <= the data's length
        pha
        lda f:ig_v+2
        tax
        lda f:bl_bw
        jsr bl_mul
        pla
        sta m1
        lda mp+2
        bne @short
        lda mp
        sta f:sp_dn
        cmp m1
        beq @key
        bcc @key
@short: lda m1
        sta err_n
        lda mp
        sta err_b
        lda mp+2
        sta err_b+2
        ldx #ef_splen & $FFFF
        jml ts_raise_ff_l
@key:   lda f:ig_v+6            ; the key: blit's rules (bl_getkey reads
        sta f:ig_v+10           ; it at blit's sixth place)
        lda f:ig_vh+6
        sta f:ig_vh+10
        jsr bl_getkey
        lda #$0000
        sta f:sp_mk
        lda f:ig_vh+8           ; a mask, not None?
        cmp #$FFFF
        beq @nm
        tax
        bne @mk
        lda f:ig_v+8
        cmp #C_NONE
        beq @nm
@mk:    lda f:bl_key            ; (key and mask: one or the other)
        cmp #$FFFF
        beq @mk1
        ldx #ef_spboth & $FFFF
        jml ts_raise_ff_l
@mk1:   lda p1                  ; (the data's, kept over the mask's)
        pha
        lda p1+2
        pha
        lda m1
        pha
        lda f:ig_v+8            ; its bytes: as many as the data's
        sta f:ig_v+4
        lda f:ig_vh+8
        sta f:ig_vh+4
        ldx #ef_spmask & $FFFF
        jsr sp_data2
        lda m1
        cmp f:sp_dn
        bcs @mok
        sta err_n
        lda f:sp_dn
        sta err_b
        stz err_b+2
        ldx #ef_spmlen & $FFFF
        jml ts_raise_ff_l
@mok:   lda p1
        sta f:sp_msrc
        lda p1+2
        sta f:sp_msrc+2
        lda f:sp_dn
        sta f:sp_mk
        pla
        sta m1
        pla
        sta p1+2
        pla
        sta p1
        lda #$0000              ; keep: bl_keep's for key 0, of the mask
        sta f:bl_key
@nm:    lda f:bl_key
        cmp #$FFFF
        beq @cnt
        jsr bl_tables
@cnt:   lda p1                  ; (the data, for both passes)
        sta f:sp_src
        lda p1+2
        sta f:sp_src+2
        lda #$0000              ; the code's length, counted
        sta f:sp_emit
        sta f:sp_n
        jsr sp_gen
        bcs @big
        lda f:sp_n
        sta f:sp_cn
        clc                     ; the sprite: SP_DATA + n (twice with a
        adc f:sp_dn             ; mask) + the code, to a cell's
        bcs @big                ; multiple, in a bank
        adc f:sp_mk
        bcs @big
        adc #SP_DATA+3
        bcs @big
        and #$FFFC
        cmp #HEAP_BANK_END+1
        bcc @fits
@big:   ldx #ef_spbig & $FFFF
        jml ts_raise_ff_l
@fits:  ldx #TY_SPRITE
        jsl ts_alloc_l          ; p0 (nothing else is made: no hold)
        lda f:ig_v
        ldy #SP_W
        sta [p0],y
        lda f:ig_v+2
        ldy #SP_H
        sta [p0],y
        lda f:sp_mk             ; (a mask: no key)
        beq @k
        lda #$FFFF
        ldy #SP_KEY
        sta [p0],y
        lda #$0001
        bra @k2
@k:     lda f:bl_key
        ldy #SP_KEY
        sta [p0],y
        lda #$0000
@k2:    ldy #SP_MK
        sta [p0],y
        lda f:bl_sh
        ldy #SP_SH
        sta [p0],y
        lda f:bl_bw
        ldy #SP_BW
        sta [p0],y
        lda f:sp_dn
        ldy #SP_N
        sta [p0],y
        clc
        adc f:sp_mk
        adc #SP_DATA
        ldy #SP_CODE
        sta [p0],y
        lda f:sp_cn
        ldy #SP_CLEN
        sta [p0],y
        lda f:sp_tot            ; (sp_gen's count said: long, or not)
        cmp #SP_LONG
        lda #$0000
        bcc @tk
        inc a
@tk:    ldy #SP_TK
        sta [p0],y
        lda f:sp_src            ; (the data again: a collection moves
        sta p1                  ; nothing, but p1 is scratch)
        lda f:sp_src+2
        sta p1+2
        lda p0                  ; its bytes, kept
        clc
        adc #SP_DATA
        jsr sp_snap
        lda f:sp_mk             ; and its mask's, after them
        beq @nms
        lda f:sp_msrc
        sta p1
        lda f:sp_msrc+2
        sta p1+2
        lda p0
        clc
        adc #SP_DATA
        adc f:sp_dn
        jsr sp_snap
@nms:
        ldy #SP_CODE            ; the code, written
        lda [p0],y
        sta f:sp_n
        lda #$0001
        sta f:sp_emit
        jsr sp_gen
        ldy #SP_CODE            ; (its length as counted, or a bug)
        lda [p0],y
        clc
        adc f:sp_cn
        cmp f:sp_n
        beq @ok
        ldx #ef_spmis & $FFFF
        jml ts_raise_ff_l
@ok:    lda p0
        sta r0
        lda p0+2
        sta r0+2
sp_made:                        ; (rom.rs: the compile's end)
        rts
sp_spec: .word 5, 3, 1
        .word 0, 0, 0, 32768, ef_spwh & $FFFF
        .word 0, 0, 0, 32768, ef_spwh & $FFFF
        .word 0, 0, 0, 0, 0
        .word MT_FIRST+J_KEY, 0, 0, 0, 0
        .word MT_FIRST+J_MASK, 0, 0, 0, 0

; p1 = the bytes of the data (ig_v+4, ig_vh+4: a str or bytearray), m1 =
; how many; TypeError in sprite's words for anything else.
; Entry A16 I16; exit A16 I16. A, Y, t0, p2 clobbered.
sp_data:
        ldx #ef_spdata & $FFFF
; (X: the TypeError's message)
sp_data2:
        lda f:ig_v+4
        sta t0
        sta p2
        lda f:ig_vh+4
        sta t0+2
        sta p2+2
        beq @bad
        lda p2
        and #$0003
        bne @bad
        lda [p2]
        and #$00FF
        cmp #TY_STR
        beq @ok
        cmp #TY_BYTES
        beq @ok
@bad:   lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        jml ts_raise_ff_l
@ok:    jmp bl_data

; sp_dn bytes from p1 into the sprite p0 at A (its bank's offset), by
; MVN through ba_stub, 256 at a time, the clock ticked between.
; Entry A16 I16; exit A16 I16. A, X, Y, t2, t3 clobbered.
sp_snap:
        sta t3+2                ; t3+2: to
        M8
        lda #$54                ; MVN its bank, the data's; RTL
        sta f:ba_stub
        lda p0+2
        sta f:ba_stub+1
        lda p1+2
        sta f:ba_stub+2
        lda #$6B
        sta f:ba_stub+3
        M16
        lda f:sp_dn
        sta t2                  ; t2: bytes left
        lda p1
        sta t3                  ; t3: from
@part:  lda t2
        beq @x
        cmp #256
        bcc @n
        lda #256
@n:     pha
        ldx t3
        ldy t3+2
        dec a
        phb
        jsl ba_stub
        plb
        pla
        pha
        clc
        adc t3
        sta t3
        lda 1,s
        clc
        adc t3+2
        sta t3+2
        lda t2
        sec
        sbc 1,s
        sta t2
        pla
        lda #8                  ; (256 bytes: ~1,800 cycles)
        jsr ig_work
        bra @part
@x:     rts

; The sprite's code, from the data at sp_src (bl_bw bytes a row, ig_v+2
; rows; bl_key, and its tables): counted (sp_emit 0: sp_n += each byte)
; or written into p0 at sp_n. Carry set: more than a bank's worth.
; Entry A16 I16; exit A16 I16. A, X, Y, p2, t2 clobbered.
sp_gen:
        lda f:sp_src
        sta p2
        lda f:sp_src+2
        sta p2+2
        lda f:sp_msrc           ; (t3: the mask's row, when there is one)
        sta t3
        lda f:sp_msrc+2
        sta t3+2
        lda f:ig_v+2
        sta f:sp_h
        lda #$0000
        sta f:sp_r
        sta f:sp_est
        sta f:sp_tot
        lda #$30C2              ; REP #$30
        jsr sp_word
        lda #$2000              ; (IG_PIX's offset in $E1)
        .assert (IG_PIX & $FFFF) = $2000, "sp_gen's line addresses"
        sta f:sp_at
@row:   lda f:sp_r
        cmp f:sp_h
        bcc @in
        lda f:sp_tot            ; a long one ticks on its way out too (a
        cmp #SP_LONG            ; blank it spanned is counted, as blit's)
        bcc @rtl
        jsr sp_jsl
@rtl:   lda #$006B              ; RTL
        jsr sp_byte
        clc
        rts
@in:    ldy #$0000              ; Y: the byte in the row
@pair:  tya
        cmp f:bl_bw
        bcs @eor
        phy
        jsr sp_kv               ; the first byte's keep and value
        sta f:sp_m
        stx t2
        iny
        ldx #$0000              ; (past the row: kept as it is)
        tya
        cmp f:bl_bw
        lda #$00FF
        bcs @hi
        jsr sp_kv
@hi:    xba                     ; the second's, high
        ora f:sp_m
        sta f:sp_m
        txa
        xba
        ora t2
        sta f:sp_v
        ply
        jsr sp_pair
        lda #8                  ; (this compile's own clock: a pair costs
        jsr ig_work             ; up to ~1,400 cycles to make)
        iny
        iny
        bra @pair
@eor:   lda f:sp_est            ; the row done: a tick when they've cost
        cmp #SP_TICK            ; ~6,000 cycles since the last
        bcc @nt
        jsr sp_jsl
        lda #$0000
        sta f:sp_est
@nt:    lda f:sp_n              ; (a row's code is under 1,200 bytes)
        cmp #$F000
        bcc @room
        sec
        rts
@room:  lda p2
        clc
        adc f:bl_bw
        sta p2
        lda t3
        clc
        adc f:bl_bw
        sta t3
        lda f:sp_at
        clc
        adc #160
        sta f:sp_at
        lda f:sp_r
        inc a
        sta f:sp_r
        brl @row

; A = the keep mask, X = the value, of the data's byte Y in this row (p2):
; blit's tables when keyed, else 0 and the byte; with a mask (its row
; t3), key 0's keep of the mask's byte, and the byte outside it.
; Entry A16 I16; exit A16 I16. A, X clobbered.
sp_kv:  lda f:sp_mk
        beq @nm
        lda [t3],y
        and #$00FF
        tax
        lda f:bl_keep,x
        and #$00FF
        pha
        eor #$00FF
        and [p2],y
        and #$00FF
        tax
        pla
        rts
@nm:    lda [p2],y
        and #$00FF
        tax
        lda f:bl_key
        cmp #$FFFF
        bne @key
        lda #$0000
        rts
@key:   lda f:bl_vk,x
        and #$00FF
        pha
        lda f:bl_keep,x
        and #$00FF
        plx
        rts

; The pair at byte Y of this row: sp_m kept, sp_v put. Wholly kept:
; nothing; nothing kept: LDA #v, STA; else LDA, AND #keep, ORA #v, STA.
; Entry A16 I16; exit A16 I16. A, X clobbered; Y kept.
sp_pair:
        lda f:sp_m
        cmp #$FFFF
        beq @x
        cmp #$0000
        bne @mix
        lda #$00A9              ; LDA #v
        jsr sp_byte
        lda f:sp_v
        jsr sp_word
        lda #12
        bra @st
@mix:   lda #$00BF              ; LDA $E1xxxx,X
        jsr sp_long
        lda #$0029              ; AND #keep
        jsr sp_byte
        lda f:sp_m
        jsr sp_word
        lda #$0009              ; ORA #v
        jsr sp_byte
        lda f:sp_v
        jsr sp_word
        lda #26
@st:    pha
        clc
        adc f:sp_tot
        bcc @tot
        lda #$FFFF              ; (held at the top)
@tot:   sta f:sp_tot
        pla
        clc
        adc f:sp_est
        sta f:sp_est
        lda #$009F              ; STA $E1xxxx,X
        bra sp_long
@x:     rts
sp_long:
        jsr sp_byte             ; opcode A, then this pair's address
        tya
        clc
        adc f:sp_at
        jsr sp_word
        lda #^IG_PIX
        jmp sp_byte

; JSL sp_tick_l, into the code.
; Entry A16 I16; exit A16 I16. A clobbered.
sp_jsl: lda #$0022
        jsr sp_byte
        lda #sp_tick_l & $FFFF
        jsr sp_word
        lda #^sp_tick_l
        jmp sp_byte

; One byte (A's low), or a word, of the code: written at p0 + sp_n when
; sp_emit is set; sp_n moves on either way.
; Entry A16 I16; exit A16 I16. A clobbered; X, Y kept.
sp_byte:
        phx
        ldx #1
        bra sp_put
sp_word:
        phx
        ldx #2
sp_put: pha
        lda f:sp_emit
        beq @n
        phy
        lda f:sp_n
        tay
        lda 3,s
        cpx #2
        beq @w
        M8
        sta [p0],y
        M16
        bra @d
@w:     sta [p0],y
@d:     ply
@n:     pla
        txa
        clc
        adc f:sp_n
        sta f:sp_n
        plx
        rts

; draw(s, x, y): the sprite s at (x, y).
; Entry A16 I16 (bi_args, bi_argc), DBR = $FF; exit A16 I16, r0 None.
sp_draw:
        lda bi_argc             ; the common way: a sprite, then x and y
        cmp #3                  ; ints 0-32767, read straight off their
        bne @slow               ; cells (as plot's)
        lda f:bi_kwc
        bne @slow
        ldy #6
        lda [bi_args],y
        ldy #10
        ora [bi_args],y
        bne @slow
        ldy #4
        lda [bi_args],y
        lsr a
        bcc @slow
        sta f:ig_v
        ldy #8
        lda [bi_args],y
        lsr a
        bcc @slow
        sta f:ig_v+2
        lda [bi_args]
        sta t0
        ldy #2
        lda [bi_args],y
        sta t0+2
        bra @s
@slow:  ldx #sp_dspec & $FFFF
        jsr ig_args
        lda f:ig_v              ; (the sprite, raw: its cell)
        sta t0
        lda f:ig_vh
        sta t0+2
        lda f:ig_v+2            ; (x, y to ig_v's first places, as blit's)
        sta f:ig_v
        lda f:ig_v+4
        sta f:ig_v+2
@s:     lda t0+2                ; a sprite?
        beq @nots
        sta p2+2
        lda t0
        sta p2
        and #$0003
        bne @nots
        lda [p2]
        and #$00FF
        cmp #TY_SPRITE
        beq @isit
@nots:  lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        ldx #ef_spobj & $FFFF
        jml ts_raise_ff_l
@isit:  lda f:cl_on             ; a clip set: wholly in it, whole bytes, on
        beq @scr                ; a line of its mode: its code (bx), else
        jsl cl_spfit_l          ; blit's (modules.s cl_spfit)
        bcs @blit
        pha
        brl @run
@scr:   lda f:ig_v              ; wholly on the screen, whole bytes, on a
        ora f:ig_v+2            ; line of its mode: its code; else blit's
        bmi @blit
        ldy #SP_H               ; y + h <= 200
        lda [p2],y
        clc
        adc f:ig_v+2
        cmp #201
        bcs @blit
        ldy #SP_SH
        lda [p2],y
        tax
        asl a
        dec a
        and f:ig_v
        bne @blit
        lda f:ig_v              ; bx + bw <= 160
@bx:    lsr a
        dex
        bne @bx
        pha
        ldy #SP_BW
        clc
        adc [p2],y
        cmp #161
        bcs @blit1
        lda f:ig_v+2            ; line y's mode, the sprite's?
        tax
        lda f:IG_SCB,x
        ldy #SP_SH
        and #$0080
        beq @m320
        lda #2
        bra @mm
@m320:  lda #1
@mm:    cmp [p2],y
        beq @run
@blit1: pla
@blit:  ldy #SP_W               ; blit(x, y, w, h, the data, key)
        lda [p2],y
        sta f:ig_v+4
        ldy #SP_H
        lda [p2],y
        sta f:ig_v+6
        ldy #SP_N
        lda [p2],y
        sta m1
        lda p2
        clc
        adc #SP_DATA
        sta p1
        lda p2+2
        sta p1+2
        ldy #SP_MK              ; a mask: its offset from the data
        lda [p2],y
        beq @nmk
        ldy #SP_N
        lda [p2],y
@nmk:   sta f:sp_mk
        ldy #SP_KEY
        lda [p2],y
        cmp #$FFFF
        beq @nk
        asl a
        ora #$0001
        sta f:ig_v+10
        lda #$0000
@nk:    sta f:ig_vh+10
        jsr ig_dsync            ; (blit's ticks: the sync first, #69, #75)
        jmp bl_core
@run:
        lda f:ig_v+2            ; X = y * 160 + bx
        asl a
        asl a
        asl a
        asl a
        asl a
        sta t2
        asl a
        asl a
        clc
        adc t2
        adc 1,s
        sta 1,s
        ldy #SP_CODE            ; the code: in the sprite, its bank
        lda [p2],y
        clc
        adc p2
        sta f:sp_cx
        lda p2+2
        sta f:sp_cx+2
        ldy #SP_CLEN
        lda [p2],y
        sta f:sp_cn
        ldy #SP_TK              ; a long one's code ticks: the sync first
        lda [p2],y              ; (#69, #75; a short one needs neither)
        beq @short
        jsr ig_dsync
@short: plx
sp_run:                         ; (rom.rs: the compiled path)
        phk                     ; RTL comes back to sp_back
        pea (sp_back-1) & $FFFF
        M8
        lda f:sp_cx+2
        pha
        M16
        lda f:sp_cx
        dec a
        pha
        rtl
sp_back:
        jmp ig_none
sp_dspec: .word 3, 3, 0
        .word 0, 0, 0, 0, 0
        .word 0, 0, 0, IGK_ANY, 0
        .word 0, 0, 0, IGK_ANY, 0

; blit's rows (bl_dp, bl_nx: clipped by modules.s cl_blit, in line y's mode) for a
; sprite with a mask sp_mk bytes after its data: the screen's bits kept
; where the mask's pixel is 0 (bl_keep for key 0: bl_core makes them), the
; data's elsewhere.
; Entry A16 I16; exit A16 I16. A, X, Y, p0, mp clobbered.
sp_mloop:
        jsr bl_dp
        jsr bl_rowtick          ; (blit's clock for byte-at-a-time rows)
@row:   lda p1                  ; p0: the mask's row
        clc
        adc f:sp_mk
        sta p0
        lda p1+2
        sta p0+2
        phb
        pea (^bl_keep) * $0101
        plb
        plb
        lda #$0000              ; (B = 0: tax takes the byte alone)
        tay
        M8
@b:     lda [p0],y
        tax
        lda a:bl_keep & $FFFF,x
        sta mp
        eor #$FF
        and [p1],y
        sta mp+1
        lda [p2],y
        and mp
        ora mp+1
        sta [p2],y
        iny
        tya                     ; (and inside a row every 32 bytes: ~70
        and #$1F                ; cycles a byte here, so a 160-byte row
        bne @n                  ; is more than a blank)
        jsr ig_dtick
@n:     cpy m1
        bne @b
        M16
        plb
        jsr bl_nx
        bne @row
        rts

; The code's tick (JSL sp_tick_l, its LONG veneer): the counter clock, as
; a drawing loop's. Every register kept. Entry A16 I16; exit as entry.
sp_tick:
        jmp ig_dtick

ef_spw2:   .byte "ValueError: sprite's w must be even on a 320 line",0
ef_spw4:   .byte "ValueError: sprite's w must be a multiple of 4 on a 640 line",0
ef_splen:  .byte "ValueError: sprite's data has ",5," bytes; it needs ",6,0
ef_spdata: .byte "TypeError: sprite's data must be a bytearray or str, not ",2,0
ef_spwh:   .byte "ValueError: sprite's w and h must be in range(0, 32768)",0
ef_spbig:  .byte "ValueError: sprite is too big to compile",0
ef_spmis:  .byte "SystemError: sprite's code miscounted",0
ef_spboth: .byte "ValueError: sprite takes key or mask, not both",0
ef_spmask: .byte "TypeError: sprite's mask must be a bytearray or str, not ",2,0
ef_spmlen: .byte "ValueError: sprite's mask has ",5," bytes; it needs ",6,0
ef_spobj:  .byte "TypeError: draw's sprite must be a sprite, not ",2,0
