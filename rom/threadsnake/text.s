; =====================================================================
; iigs.text_at, iigs.font and iigs.grab (Maddy, 2026-10-19: what an
; agent's window manager needs on super hi-res, so it needn't build its
; letters from fill and plot, or keep what a menu covers by hand).
;
; text_at(x, y, s, fg=15, bg=None, font=None) draws s's characters in an
; 8-pixel-wide font, h rows a glyph: font is 95 glyphs, ' ' to '~', h
; bytes each, a byte a row, bit 7 the leftmost pixel (h = len // 95, a
; whole number); None is the built-in 8x8 (tx_font8: src/font.txt's 5x7
; glyphs, the emulator's own text font, in columns 1-5 and rows 0-6).
; The font is read at the call. Packed as line y's mode (clamped to the
; screen, as blit's); fg 0-15, 0-3 on a 640 line (not given or None: 15,
; or 3 there); bg None leaves the cell's other pixels, else paints them.
; Clipped at every edge. A newline goes down h lines, back to x; any other
; character outside ' '..'~' draws as ' '. s may be a bytearray. It
; returns x after the last character: x as given, plus 8 a character
; since the last newline.
;
; Three paths. Cells wholly on the screen, on a line wholly on it, go in
; runs (tx_run) while the font is at most 32 rows: per row, the font byte
; indexes a table of its pixels' screen bytes as a mask, M (tx_t3,
; tx_t6): opaque, bg ^ ((fg ^ bg) & M); transparent, scr ^ ((scr ^ fg)
; & M). A whole-byte x (even on 320, a multiple of 4 on 640) with 8 rows
; has the 8 rows unrolled (TX_O3 and the rest); any other x or height a
; row loop a cell (tx_rows: off a whole byte, the row b >> s is the
; first bytes' mask and its low s bits the last byte's, that byte and the
; first shared with what's beside the cell). Anything else (a cell over an
; edge, a taller font) goes a byte at a time (tx_slow): the mask shifted
; into the cell's bytes (mp), each byte clipped by its column, an opaque
; cell's own mask (tx_cm) keeping what's beside it in a shared byte.
;
; grab(x, y, w, h): a new bytearray of the box's SHR bytes, packed as
; blit takes them (x and w whole bytes on line y's mode, as blit's
; rule), 0 for what's off the screen; so blit(x, y, w, h, grab(x, y, w,
; h)) changes nothing (save-under). font(): the built-in font as a new
; bytearray (760 bytes), to copy and change.
;
; The frame clock: a sync at entry (FRAME_ENTER), then a sample
; (ig_gtick_l) after about TX_TICK units of work: a character 1, a fast
; row 1, a byte-wise one 12; an unrolled run every TX_FT cells, a row
; loop's every TX_FR rows; a line skipped every 128 characters; for grab
; a byte 1 (GB_TICK).
; Bank $FD, runtime (rom.rs the_compile_never_polls); $FE keeps the
; THUNKs and text_at's keyword list (modules.s ig_kwtext).
; =====================================================================

        LONG tx_text_l, tx_text
        LONG tx_font_l, tx_font
        LONG gb_grab_l, gb_grab
        LONG cl_clip_l, cl_clip         ; (iigs.clip, deck #11: the clip's code
        LONG cl_reset_l, cl_reset       ; and its state are here; iigs.s,
        LONG cl_bset_l, cl_bset         ; blit.s and sprite.s read the state)
        LONG cl_cset_l, cl_cset
        LONG cl_save_l, cl_save
        LONG cl_fix_l, cl_fix
        LONG cl_box_l, cl_box
        LONG cl_spfit_l, cl_spfit
        LONG cl_in_l, cl_in
        LONG xr_rect_l, xr_rect
        LONG cl_blit_l, cl_blit

; ---- state ($03:2340-$23FF: after blit.s's, before fill's fe_tab) ------
tx_av      = $032340        ; text_at's fg, bg and font cells (3 x 4)
tx_xl      = tx_av + 12     ; x as given, 32 bits (the result's)
tx_x0      = tx_xl + 4      ; x, 16 bits saturated: each line's start
tx_y0      = tx_x0 + 2      ; y, 16 bits saturated
tx_h       = tx_y0 + 2      ; a glyph's rows
tx_m6      = tx_h + 2       ; 0: 320, 1: 640 (line y's mode)
tx_wd      = tx_m6 + 2      ; the clip's right + 1 in the line's mode
tx_op      = tx_wd + 2      ; nonzero: opaque (bg given)
tx_fast    = tx_op + 2      ; nonzero: runs of whole cells (h <= 32)
tx_sh      = tx_fast + 2    ; the bits the pen is into its first byte
tx_nb      = tx_sh + 2      ; the bytes a cell's row covers
tx_n       = tx_nb + 2      ; s's length
tx_k       = tx_n + 2       ; work since the last sample
tx_vis     = tx_k + 2       ; the line: nonzero if any row is on the screen,
tx_full    = tx_vis + 2     ; and if all are
tx_r0      = tx_full + 2    ; its first row on the screen,
tx_r1      = tx_r0 + 2      ; and the row past its last
tx_rb      = tx_r1 + 2      ; the line's first byte ($E1:2000 + y * 160; full)
tx_rb0     = tx_rb + 2      ; row r0's first byte (tx_slow)
tx_r       = tx_rb0 + 2     ; tx_slow: the row
tx_bx      = tx_r + 2       ; the pen's byte column (signed)
tx_cm      = tx_bx + 2      ; an opaque cell's mask, shifted (6 bytes)
gb_x       = tx_cm + 6      ; grab: the box's first byte column (signed),
gb_y       = gb_x + 2       ; its first line (signed),
gb_bw      = gb_y + 2       ; its bytes a row,
gb_h       = gb_bw + 2      ; its rows,
gb_lo      = gb_h + 2       ; a row's bytes on the screen: from,
gb_hi      = gb_lo + 2      ; and to
tx_un      = gb_hi + 2      ; nonzero: whole bytes and 8 rows (the unrolled runs)
tx_sc      = tx_un + 2      ; the pixels the pen is into its first byte
tx_hs      = tx_sc + 2      ; 160 * h: a cell's rows, in bytes
TX_END     = tx_hs + 2
        .assert BL_END <= tx_av && TX_END <= cl_x0, "text_at's state, after blit's and before the clip's"
; the clip (iigs.clip): as given, intersected with the screen, then per
; mode (a pair of words: 320's, 640's) as the natives use it
cl_x0      = TX_END         ; its left, in pixels (either mode)
cl_y0      = cl_x0 + 2      ; its top
cl_ye      = cl_y0 + 2      ; its bottom + 1 (0: empty)
cl_on      = cl_ye + 2      ; nonzero: not the whole screen
cl_xe      = cl_on + 2      ; per mode: its right + 1 (0: empty)
cl_b0      = cl_xe + 4      ; its first byte column,
cl_b1      = cl_b0 + 4      ; and past its last
cl_w0      = cl_b1 + 4      ; its first whole byte,
cl_w1      = cl_w0 + 4      ; and past its last
cl_el      = cl_w1 + 4      ; the bits of byte cl_b0 inside it (0: all)
cl_er      = cl_el + 4      ; and of byte cl_b1 - 1
cl_ml      = cl_er + 4      ; a drawing's (cl_eset): its first column's
cl_mr      = cl_ml + 2      ; bits inside the clip, and its last's (0: all)
cl_eo      = cl_mr + 2      ; its last column, from its first
cl_bm      = cl_eo + 2      ; nonzero: either edge cuts a byte
cl_at      = cl_bm + 2      ; cl_save: the row's first column ($E1),
cl_sl      = cl_at + 2      ; and its edge bytes as they were
cl_sr      = cl_sl + 2
CL_END     = cl_sr + 2
; rect in a clip (xr_rect)
xr_k       = CL_END         ; the bytes between a row's ends: bits kept
xr_c3      = xr_k + 2       ; the colour's byte, 320's
xr_c6      = xr_c3 + 2      ; and 640's
XR_END     = xr_c6 + 2
        .assert XR_END <= fe_tab, "the clip's state and rect's, before fill's ends"
CL_E1      = $E10000        ; (super hi-res's bank: IG_PIX's)
TX_TICK    = 100            ; units of work between samples (a unit is
                            ; ~60 cycles to the slow side: a sample every
                            ; ~6,000, well under a blank's 9,900)
GB_TICK    = 640            ; grab's bytes between samples (blit's BL_TICK)

; The direct page (a native may clobber it: builtins.s).
tx_px      = t0             ; the pen's x (signed)
tx_py      = t0+2           ; the line's top y (signed)
tx_i       = t1             ; the next character's index in s
tx_col     = t1+2           ; characters since the last newline
tx_dq      = t2             ; fg ^ bg, a fill word (c * $1111, c * $5555)
tx_bq      = t2+2           ; bg's fill word
tx_fq      = t3             ; fg's
tx_fp      = p0             ; the font's first byte (long)
tx_gp      = p1             ; the glyph's (long)
tx_sp      = p2             ; s's first character (long)
tx_row     = m0             ; tx_slow: a row's first byte, $E1 (long)
tx_jhi     = m1             ; tx_slow: the cell's bytes on the screen, to
tx_jlo     = m1+2           ; and from
; mp, 6 bytes: tx_slow's row mask, shifted into the cell's bytes
tx_fx      = m0             ; tx_run: the cell's first byte, from $E1:2000
tx_fn      = m1             ; s's length
tx_fc      = m1+2           ; the cells left wholly on the screen
tx_ft      = mp             ; the cells (rows, in tx_rows' runs) till the next sample
tx_xe      = m0+2           ; tx_rows: the cell's last row's first byte + 160
tx_hq      = t3+2           ; h (tx_draw on)
tx_f4      = mp+6           ; fg's high nibble ($00F0), a 320 odd cell's last byte
; mp+2, mp+4: a row's scratch

; text_at(x, y, s, fg=15, bg=None, font=None).
; Entry A16 I16 (bi_args, bi_argc), DBR = $FD; exit A16 I16, r0 an int.
tx_text:
        FRAME_ENTER @e0
        lda bi_argc
        cmp #3
        bcc @arity
        cmp #7
        bcc @nargs
@arity: ldx #3
        ldy #6
        jsl bi_nargs_l
@nargs: ldx #0                  ; fg, bg, font: None unless given
@dflt:  lda #C_NONE
        sta f:tx_av,x
        lda #$0000
        sta f:tx_av+2,x
        inx
        inx
        inx
        inx
        cpx #12
        bne @dflt
        ldx #0                  ; positional: arguments 3.. into tx_av
        ldy #12
@pos:   tya
        lsr a
        lsr a
        cmp bi_argc
        bcs @kw
        lda [bi_args],y
        sta f:tx_av,x
        iny
        iny
        lda [bi_args],y
        sta f:tx_av+2,x
        iny
        iny
        inx
        inx
        inx
        inx
        bra @pos
@kw:    lda f:bi_kwc
        beq @args
        ldx #ig_kwtext & $FFFF  ; (fg=, bg=, font=: $FE's list)
        jsl kw_only_l
        lda #0                  ; tx_k: each keyword's place, 0-2
        sta f:tx_k
@kwl:   lda f:tx_k
        clc
        adc #MT_FIRST+J_FG      ; (J_FG, J_BG, J_FONT: in this order)
        jsl kw_get_l
        bcc @kwn
        lda f:tx_k              ; given by position too?
        clc
        adc #3
        cmp bi_argc
        bcs @kws
        lda f:tx_k
        clc
        adc #MT_FIRST+J_FG
        sta err_n
        ldx #ed_txmulti & $FFFF
        jml ts_raise_fd_l
@kws:   lda f:tx_k
        asl a
        asl a
        tax
        lda t0
        sta f:tx_av,x
        lda t0+2
        sta f:tx_av+2,x
@kwn:   lda f:tx_k
        inc a
        sta f:tx_k
        cmp #3
        bne @kwl
@args:  ldy #0                  ; x: as given (the result's), and saturated
        jsr tx_arg
        jsr tx_int
        lda m0
        sta f:tx_xl
        lda m0+2
        sta f:tx_xl+2
        jsr tx_sat
        sta f:tx_x0
        ldy #4                  ; y
        jsr tx_arg
        jsr tx_int
        jsr tx_sat
        sta f:tx_y0
        jsr tx_mode             ; line y's mode
        ldy #8                  ; s: its characters
        jsr tx_arg
        ldx #ed_txs & $FFFF
        jsr tx_data
        sta f:tx_n
        lda p0
        sta tx_sp
        lda p0+2
        sta tx_sp+2
        lda f:tx_av             ; fg (None: the mode's last colour)
        sta t0
        lda f:tx_av+2
        sta t0+2
        bne @fg
        lda t0
        cmp #C_NONE
        bne @fg
        lda f:tx_m6             ; (15, or 3 on a 640 line)
        beq @f15
        lda #3
        bra @fs
@f15:   lda #15
@fs:    sta m0
        stz m0+2
        bra @fgc
@fg:    jsr tx_int
@fgc:   jsr tx_color
        sta tx_fq
        lda f:tx_av+6           ; bg (None: transparent)
        sta t0+2
        lda f:tx_av+4
        sta t0
        ldx t0+2
        bne @bg
        cmp #C_NONE
        bne @bg
        lda #0
        sta f:tx_op
        sta tx_bq
        bra @font
@bg:    jsr tx_int
        jsr tx_color
        sta tx_bq
        lda #1
        sta f:tx_op
@font:  lda tx_fq               ; (dq = fg ^ bg; opaque only)
        eor tx_bq
        sta tx_dq
        lda f:tx_av+10          ; font (None: the built-in 8x8)
        sta t0+2
        lda f:tx_av+8
        sta t0
        ldx t0+2
        bne @cust
        cmp #C_NONE
        bne @cust
        lda #tx_font8 & $FFFF
        sta tx_fp
        lda #^tx_font8
        sta tx_fp+2
        lda #8
        sta f:tx_h
        bra @go
@cust:  ldx #ed_txft & $FFFF
        jsr tx_data             ; A: its length, p0 (tx_fp) its bytes
        sta m1                  ; h = length / 95, exactly
        sta err_n
        lda #$0000
        ldx #16
@div:   asl m1
        rol a
        cmp #95
        bcc @dn
        sbc #95
        inc m1
@dn:    dex
        bne @div
        ora #$0000
        bne @flen
        lda m1
        bne @hok
@flen:  ldx #ed_txfl & $FFFF
        jml ts_raise_fd_l
@hok:   sta f:tx_h
@go:    jmp tx_draw

; t0 = argument Y / 4's cell.
; Entry A16 I16; exit A16 I16. A, Y clobbered.
tx_arg: lda [bi_args],y
        sta t0
        iny
        iny
        lda [bi_args],y
        sta t0+2
        rts

; m0 = the int in t0 (an int's cell, n << 1 | 1; a bool counts; bi_int's
; TypeError for anything else).
; Entry A16 I16; exit A16 I16. A, X clobbered.
tx_int: lda t0
        lsr a
        bcs @tag
        jsl bi_int_l
        rts
@tag:   lda t0+2
        cmp #$8000
        ror a
        sta m0+2
        lda t0
        ror a
        sta m0
        rts

; A = m0 as 16 bits signed, saturated past them (ig_args' rule for a
; coordinate any int may be: off the screen either way).
; Entry A16 I16; exit A16 I16.
tx_sat: lda m0+2
        beq @pos
        cmp #$FFFF
        bne @far
        lda m0
        bmi @x
        lda #$8000
        rts
@pos:   lda m0
        bpl @x
        lda #$7FFF
@x:     rts
@far:   lda #$7FFF
        bit m0+2
        bpl @y
        lda #$8000
@y:     rts

; tx_m6, tx_wd: line A's mode (A signed, clamped to the screen), and the
; clip's right + 1 in it.
; Entry A16 I16; exit A16 I16. A, X clobbered.
tx_mode:
        bpl @y0
        lda #$0000
@y0:    cmp #200
        bcc @y1
        lda #199
@y1:    tax
        lda f:IG_SCB,x
        and #$0080
        beq @m3
        lda #1
        sta f:tx_m6
        lda f:cl_xe+2           ; (the clip's right + 1: iigs.clip)
        sta f:tx_wd
        rts
@m3:    sta f:tx_m6
        lda f:cl_xe
        sta f:tx_wd
        rts

; A = the fill word of the colour m0 (c * $1111 on a 320 line, c * $5555
; on a 640 one); ValueError past 15, or past 3 on a 640 line.
; Entry A16 I16; exit A16 I16. A, X clobbered.
tx_color:
        lda m0+2
        bne @r16
        lda m0
        cmp #16
        bcs @r16
        asl a
        tax
        lda f:tx_m6
        bne @c6
        lda f:tx_f320,x
        rts
@c6:    cpx #8
        bcs @r4
        lda f:tx_f640,x
        rts
@r16:   ldx #ed_txc16 & $FFFF
        jml ts_raise_fd_l
@r4:    ldx #ed_txc4 & $FFFF
        jml ts_raise_fd_l
tx_f320: .word $0000, $1111, $2222, $3333, $4444, $5555, $6666, $7777
        .word $8888, $9999, $AAAA, $BBBB, $CCCC, $DDDD, $EEEE, $FFFF
tx_f640: .word $0000, $5555, $AAAA, $FFFF

; p0 = the bytes of t0 (a str or bytearray), A = how many; else the
; TypeError at X (its type's name: err_a).
; Entry A16 I16; exit A16 I16. A, Y clobbered.
tx_data:
        lda t0+2
        beq @bad
        sta p0+2
        lda t0
        sta p0
        and #$0003
        bne @bad
        lda [p0]
        and #$00FF
        cmp #TY_STR
        bne @nstr
        ldy #4
        lda [p0],y
        pha
        lda p0
        clc
        adc #6
        sta p0
        pla
        rts
@nstr:  cmp #TY_BYTES
        bne @bad
        ldy #4                  ; its length; its data: a str at +8
        lda [p0],y
        pha
        ldy #10
        lda [p0],y
        pha
        ldy #8
        lda [p0],y
        clc
        adc #6
        sta p0
        pla
        sta p0+2
        pla
        rts
@bad:   lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        jml ts_raise_fd_l

; ---- the drawing -------------------------------------------------------

; Every argument checked: draw s from (tx_px, tx_py), then r0 = the pen.
; Entry A16 I16, DBR = $FD; exit A16 I16.
tx_draw:
        lda f:tx_x0             ; (the direct page's t0 and t1: the
        sta tx_px               ; arguments' till now)
        lda f:tx_y0
        sta tx_py
        stz tx_i
        stz tx_col
        lda #0
        sta f:tx_k
        lda f:tx_m6             ; the pen's bits into its first byte, and
        bne @s6                 ; the bytes a cell's row covers
        lda tx_px
        and #$0001
        asl a
        asl a
        ldx #4
        bra @sh
@s6:    lda tx_px
        and #$0003
        asl a
        ldx #2
@sh:    sta f:tx_sh
        beq @nb
        inx
@nb:    txa
        sta f:tx_nb
        lda f:tx_m6             ; the pixels into it: its bits / 4 on
        tax                     ; 320, / 2 on 640
        lda f:tx_sh
        lsr a
        cpx #0
        bne @sc
        lsr a
@sc:    sta f:tx_sc
        lda f:tx_h              ; h, 160 * h
        sta tx_hq
        asl a
        asl a
        asl a
        asl a
        asl a
        pha
        asl a
        asl a
        clc
        adc 1,s
        sta f:tx_hs
        pla
        lda tx_fq
        and #$00F0
        sta tx_f4
        lda #0                  ; runs: up to 32 rows (unrolled: whole
        sta f:tx_un             ; bytes and 8)
        sta f:tx_fast
        lda tx_hq
        cmp #33
        bcs @fst
        lda #1
        sta f:tx_fast
        lda f:tx_sh
        bne @fst
        lda tx_hq
        cmp #8
        bne @fst
        lda #1
        sta f:tx_un
@fst:
        lda f:tx_m6             ; an opaque cell's mask: its bytes' bits,
        tax                     ; shifted as the pen is
        lda #$FFFF
        sta mp
        cpx #0
        beq @cm4
        lda #$0000
@cm4:   sta mp+2
        stz mp+4
        jsr tx_shift
        lda mp
        sta f:tx_cm
        lda mp+2
        sta f:tx_cm+2
        lda mp+4
        sta f:tx_cm+4
        jsr tx_line
@next:  lda tx_i
        cmp f:tx_n
        bcc @ch
        jmp tx_fin
@ch:    ldy tx_i
        lda [tx_sp],y
        and #$00FF
        cmp #10
        bne @nn
        iny
        sty tx_i
        jsr tx_nl
        bra @next
@nn:    tax                     ; (X: the character)
        lda f:tx_vis            ; a line off the screen, or the pen past
        beq @ff                 ; its right edge: on to the next newline
        lda tx_px
        bmi @in
        cmp f:tx_wd
        bcs @ff
@in:    lda f:tx_fast           ; whole cells on a whole line: a run of
        beq @one                ; them, fast, from here (tx_run)
        lda f:tx_full
        beq @one
        lda tx_px
        bmi @one
        cmp f:cl_x0             ; (left of the clip: byte-wise)
        bcc @one
        lda f:tx_wd             ; (the cells wholly on: (width - x) / 8)
        sec
        sbc tx_px
        lsr a
        lsr a
        lsr a
        beq @one
        jsr tx_run
        beq @one                ; (none: this character isn't ' '..'~')
        brl @next
@one:   ldy tx_i                ; one character, byte-wise
        lda [tx_sp],y
        and #$00FF
        inc tx_i
        inc tx_col
        sec                     ; its glyph: ' '..'~', else ' '
        sbc #32
        cmp #95
        bcc @g
        lda #0
@g:     ldx tx_px               ; wholly off the left: just the pen
        bpl @on
        cpx #$FFF9
        bcc @adv
@on:    jsr tx_glyph
        jsr tx_slow
@adv:   lda #1
        clc
        adc f:tx_k
        sta f:tx_k
        cmp #TX_TICK
        bcc @pen
        jsr tx_tick
@pen:   lda tx_px
        clc
        adc #8
        sta tx_px
        brl @next
; the rest of the line can't show: count its characters to the newline
@ff:    ldy tx_i
        ldx #128                ; (a sample every 128: ~5,000 cycles)
@ffl:   tya
        cmp f:tx_n
        bcs @ffe
        lda [tx_sp],y
        and #$00FF
        cmp #10
        beq @ffe
        iny
        inc tx_col
        dex
        bne @ffl
        sty tx_i
        jsr tx_tick
        bra @ff
@ffe:   sty tx_i
        brl @next

; A sample of the frame clock, and the work count restarted.
; Entry A16 I16; exit A16 I16. A clobbered.
tx_tick:
        lda #0
        sta f:tx_k
        lda f:ig_mon
        beq @x
        jsl ig_gtick_l
@x:     rts

; A newline: the pen back to x, down h lines (a line past the screen's
; bottom stays there: nothing below it shows either).
; Entry A16 I16; exit A16 I16. A, X clobbered.
tx_nl:  lda f:tx_x0
        sta tx_px
        stz tx_col
        lda tx_py
        bmi @add
        cmp #200
        bcs tx_line
@add:   clc
        adc f:tx_h
        sta tx_py
; The line at tx_py: tx_vis, tx_full, its rows in the clip (tx_r0 ..
; tx_r1 - 1; iigs.clip's rows, the screen's at most) and their first
; bytes (tx_rb, tx_rb0).
; Entry A16 I16; exit A16 I16. A, X clobbered.
tx_line:
        lda #0
        sta f:tx_vis
        sta f:tx_full
        sta f:tx_r0
        lda tx_py               ; below the clip's bottom (signed): none
        bmi @top
        cmp f:cl_ye
        bcc @top
        rts
@top:   clc                     ; y + h - 1 above its top: none (y + h
        adc f:tx_h              ; can't pass 32767: y < 200 here)
        dec a
        cmp f:cl_y0
        bmi @x
        lda #1
        sta f:tx_vis
        lda f:cl_y0             ; r0 = max(0, top - y) (y > top - h:
        sec                     ; no overflow)
        sbc tx_py
        bmi @r0
        sta f:tx_r0
@r0:    lda f:cl_ye             ; r1 = min(h, bottom + 1 - y)
        sec
        sbc tx_py
        cmp f:tx_h
        bcc @r1
        lda f:tx_h
@r1:    sta f:tx_r1
        lda f:tx_r0             ; full: r0 = 0, r1 = h
        bne @rb
        lda f:tx_r1
        cmp f:tx_h
        bne @rb
        lda #1
        sta f:tx_full
@rb:    lda tx_py               ; tx_rb0 = $2000 + (y + r0) * 160
        clc
        adc f:tx_r0
        asl a
        asl a
        asl a
        asl a
        asl a
        tax
        asl a
        asl a
        stx m1
        clc
        adc m1
        clc
        adc #$2000
        sta f:tx_rb0
        sta f:tx_rb             ; (full: r0 is 0)
@x:     rts

; tx_gp = glyph A's first byte: the font's + A * h.
; Entry A16 I16; exit A16 I16. A, X clobbered.
tx_glyph:
        sta m1                  ; (A < 95)
        lda f:tx_h
        cmp #8
        bne @mul
        lda m1
        asl a
        asl a
        asl a
        bra @add
@mul:   sta m1+2                ; A * h, shift and add (under 65,536:
        lda #0                  ; h <= 65,535 / 95)
@m:     lsr m1
        bcc @m0
        clc
        adc m1+2
@m0:    asl m1+2
        ldx m1
        bne @m
@add:   clc
        adc tx_fp
        sta tx_gp
        lda tx_fp+2
        adc #0
        sta tx_gp+2
        rts

; The result: r0 = x as given + 8 * the characters since the last newline.
; Entry A16 I16; exit A16 I16.
tx_fin: lda tx_col
        stz m0+2
        asl a
        rol m0+2
        asl a
        rol m0+2
        asl a
        rol m0+2
        clc
        adc f:tx_xl
        sta m0
        lda m0+2
        adc f:tx_xl+2
        sta m0+2
        jsl int_tag_l
tx_end: rts

; mp's 5 bytes (a cell's row, in screen order) shifted right by tx_sh
; bits, into the bytes after them.
; Entry A16 I16; exit A16 I16. A, X clobbered.
tx_shift:
        lda f:tx_sh
        beq @x
        tax
        M8
@b:     lsr mp
        ror mp+1
        ror mp+2
        ror mp+3
        ror mp+4
        dex
        bne @b
        M16
@x:     rts

; ---- the fast path: whole cells on a whole line, whole bytes, 8 rows ---

; One row k: 320's 4 bytes, 640's 2, opaque (bg ^ ((fg ^ bg) & M)) or
; transparent (scr ^ ((scr ^ fg) & M), each byte read once; a row with
; no pixels skipped, to its label s). X: the cell's first byte, from
; $E1:2000; tx_gp: its glyph. mp+2: the screen's word.
.macro TX_O3 k
        ldy #k
        lda [tx_gp],y
        and #$00FF
        asl a
        asl a
        tay
        lda tx_t3,y
        and tx_dq
        eor tx_bq
        sta f:$E12000+160*k,x
        lda tx_t3+2,y
        and tx_dq
        eor tx_bq
        sta f:$E12002+160*k,x
.endmacro
.macro TX_T3 k, s
        ldy #k
        lda [tx_gp],y
        and #$00FF
        beq s
        asl a
        asl a
        tay
        lda f:$E12000+160*k,x
        sta mp+2
        eor tx_fq
        and tx_t3,y
        eor mp+2
        sta f:$E12000+160*k,x
        lda f:$E12002+160*k,x
        sta mp+2
        eor tx_fq
        and tx_t3+2,y
        eor mp+2
        sta f:$E12002+160*k,x
s:
.endmacro
.macro TX_O6 k
        ldy #k
        lda [tx_gp],y
        and #$00FF
        asl a
        tay
        lda tx_t6,y
        and tx_dq
        eor tx_bq
        sta f:$E12000+160*k,x
.endmacro
.macro TX_T6 k, s
        ldy #k
        lda [tx_gp],y
        and #$00FF
        beq s
        asl a
        tay
        lda f:$E12000+160*k,x
        sta mp+2
        eor tx_fq
        and tx_t6,y
        eor mp+2
        sta f:$E12000+160*k,x
s:
.endmacro
; A run's head: the character at tx_i, while there is one, it is ' '..'~'
; and a cell of the run is left; its glyph into tx_gp, X its first byte.
; `out`: the run's end.
.macro TX_HEAD out
        ldy tx_i
        cpy tx_fn
        bcs out
        lda [tx_sp],y
        and #$00FF
        sec
        sbc #32
        cmp #95
        bcs out
        dec tx_fc
        bmi out
        asl a                   ; (carry clear: under $8000)
        asl a
        asl a
        adc tx_fp
        sta tx_gp
        ldx tx_fx
.endmacro
; ...and its tail: the next cell (`step` bytes on), a sample every TX_FT
; cells; `top`: the head.
.macro TX_TAIL step, top
        txa
        clc
        adc #step
        sta tx_fx
        inc tx_i
        dec tx_ft
        bne @more
        jsr tx_ftick
@more:  jmp top
.endmacro
TX_FT      = 8              ; (~600 cycles a cell, 640's transparent:
                            ; under 5,000 between samples)

; A run of whole cells from the pen, A of them at most (those wholly on
; the screen), on a whole line: each character ' '..'~' drawn fast (the
; 8-row font at a whole byte); the pen, tx_i and tx_col after them.
; Exit: A = how many (Z: none), the run ended by s's end, a character
; outside ' '..'~' (a newline too), or the screen's edge.
; Entry A16 I16, DBR = $FD; exit A16 I16. X, Y clobbered.
tx_run:
        sta tx_fc
        lda tx_i                ; (where it starts)
        pha
        lda f:tx_n
        sta tx_fn
        lda f:tx_k              ; (half a run's work done: a sample first)
        cmp #TX_TICK/2
        bcc @nt
        jsr tx_tick
@nt:    lda #TX_FT
        sta tx_ft
        lda tx_fp+2             ; (the font's bank: the glyphs')
        sta tx_gp+2
        lda f:tx_m6             ; the first cell's byte: the line's + x's
        tax
        lda tx_px
        lsr a
        cpx #0
        beq @m3
        lsr a
@m3:    clc
        adc f:tx_rb
        sec
        sbc #$2000
        sta tx_fx
        lda f:tx_un             ; any x, any height: tx_rows' runs
        bne @un
        lda #TX_FR
        sta tx_ft
        txa                     ; X: (mode * 4 + s) * 4 + opaque * 2
        asl a
        asl a
        ora f:tx_sc
        asl a
        ora f:tx_op
        asl a
        tax
        jsr tx_rowsj
        lda #TX_FR              ; the work since the last sample: 2 a row
        sec
        sbc tx_ft
        asl a
        sta f:tx_k
        bra @cnt
@un:    txa                     ; the mode's and kind's loop
        bne @n6
        lda f:tx_op
        bne @o3
        jsr tx_t3l
        bra @end
@o3:    jsr tx_o3l
        bra @end
@n6:    lda f:tx_op
        bne @o6
        jsr tx_t6l
        bra @end
@o6:    jsr tx_o6l
@end:   lda #TX_FT              ; the work since the last sample: 9 a cell
        sec
        sbc tx_ft
        sta m1                  ; (x 9)
        asl a
        asl a
        asl a
        clc
        adc m1
        sta f:tx_k
@cnt:   pla                     ; how many: the pen 8 each, tx_col too
        eor #$FFFF
        sec
        adc tx_i
        pha
        clc
        adc tx_col
        sta tx_col
        lda 1,s
        asl a
        asl a
        asl a
        clc
        adc tx_px
        sta tx_px
        pla
        rts

; tx_run's sample: the clock, and TX_FT cells to the next.
; Entry A16 I16; exit A16 I16. A clobbered.
tx_ftick:
        jsr tx_tick
        lda #TX_FT
        sta tx_ft
        rts

; The four runs, each its own loop (TX_HEAD, the 8 rows, TX_TAIL).
; Entry A16 I16, DBR = $FD; exit A16 I16. A, X, Y clobbered.
tx_t3x: rts
tx_t3l: TX_HEAD tx_t3x
        TX_T3 0, @s0
        TX_T3 1, @s1
        TX_T3 2, @s2
        TX_T3 3, @s3
        TX_T3 4, @s4
        TX_T3 5, @s5
        TX_T3 6, @s6
        TX_T3 7, @s7
        TX_TAIL 4, tx_t3l
tx_o3x: rts
tx_o3l: TX_HEAD tx_o3x
        TX_O3 0
        TX_O3 1
        TX_O3 2
        TX_O3 3
        TX_O3 4
        TX_O3 5
        TX_O3 6
        TX_O3 7
        TX_TAIL 4, tx_o3l
tx_t6x: rts
tx_t6l: TX_HEAD tx_t6x
        TX_T6 0, @s0
        TX_T6 1, @s1
        TX_T6 2, @s2
        TX_T6 3, @s3
        TX_T6 4, @s4
        TX_T6 5, @s5
        TX_T6 6, @s6
        TX_T6 7, @s7
        TX_TAIL 2, tx_t6l
tx_o6x: rts
tx_o6l: TX_HEAD tx_o6x
        TX_O6 0
        TX_O6 1
        TX_O6 2
        TX_O6 3
        TX_O6 4
        TX_O6 5
        TX_O6 6
        TX_O6 7
        TX_TAIL 2, tx_o6l


; ---- runs at any x, any height (h <= 32): a row loop a cell -----------

TX_FR      = 24             ; rows between samples (~130 cycles a row:
                            ; with a cell's 32 more, under 7,500)

; tx_rows' entry X (tx_run's): its routine.
tx_rowsj:
        jmp (tx_rt,x)
tx_rt:  .word tx_t3a, tx_o3a, tx_t3b, tx_o3b, tx_t3a, tx_o3a, tx_t3a, tx_o3a
        .word tx_t6a, tx_o6a, tx_t61, tx_o61, tx_t62, tx_o62, tx_t63, tx_o63

; A = glyph A's offset in the font: A * h (h <= 32).
; Entry A16 I16; exit A16 I16. X clobbered.
tx_gmul:
        ldx tx_hq
        cpx #8
        bne @mul
        asl a
        asl a
        asl a
        rts
@mul:   sta mp+2                ; A, shifted up; h, down
        stx mp+4
        lda #0
@m:     lsr mp+4
        bcc @z
        clc
        adc mp+2
@z:     asl mp+2
        ldx mp+4
        bne @m
        rts

; A run's head (tx_rows): the character at tx_i, while there is one, it
; is ' '..'~' and a cell of the run is left; its glyph into tx_gp, X its
; first byte, tx_xe past its last row. `out`: the run's end.
.macro TX_HEADH out
        ldy tx_i
        cpy tx_fn
        bcs out
        lda [tx_sp],y
        and #$00FF
        sec
        sbc #32
        cmp #95
        bcs out
        dec tx_fc
        bmi out
        jsr tx_gmul
        clc
        adc tx_fp
        sta tx_gp
        lda tx_fx
        tax
        clc
        adc f:tx_hs
        sta tx_xe
.endmacro
; ...a row's end: the next, to the cell's last (`top`: the row loop)...
.macro TX_REND top
        txa
        clc
        adc #160
        tax
        cpx tx_xe
        bcc top
.endmacro
; ...and the cell's: the next (`step` bytes on), a sample after TX_FR rows.
.macro TX_TAILH step, top
        lda tx_fx
        clc
        adc #step
        sta tx_fx
        inc tx_i
        lda tx_ft
        sec
        sbc tx_hq
        sta tx_ft
        bpl @more
        jsr tx_rtick
@more:  jmp top
.endmacro

; tx_rows' sample: the clock, and TX_FR rows to the next.
; Entry A16 I16; exit A16 I16. A clobbered.
tx_rtick:
        jsr tx_tick
        lda #TX_FR
        sta tx_ft
        rts

; The runs, a routine each: 320 at a whole byte (t3a, o3a) and at an odd x
; (t3b, o3b: the cell over 5 bytes, its first and last shared); 640 at a
; whole byte (t6a, o6a) and s pixels in (t61-t63, o61-o63: over 3 bytes).
; t: transparent, scr ^ ((scr ^ fg) & M), an empty row skipped; o:
; opaque, bg ^ ((fg ^ bg) & M), a shared byte scr ^ ((scr ^ V) & K) with
; the cell's own bits K. Entry A16 I16, DBR = $FD (tx_run); exit A16 I16.
; A, X, Y clobbered.
tx_t3ax: rts
tx_t3a: TX_HEADH tx_t3ax
@r:     lda [tx_gp]
        inc tx_gp
        and #$00FF
        beq @nx
        asl a
        asl a
        tay
        lda f:$E12000,x
        sta mp+2
        eor tx_fq
        and tx_t3,y
        eor mp+2
        sta f:$E12000,x
        lda f:$E12002,x
        sta mp+2
        eor tx_fq
        and tx_t3+2,y
        eor mp+2
        sta f:$E12002,x
@nx:    TX_REND @r
        TX_TAILH 4, tx_t3a

tx_o3ax: rts
tx_o3a: TX_HEADH tx_o3ax
@r:     lda [tx_gp]
        inc tx_gp
        and #$00FF
        asl a
        asl a
        tay
        lda tx_t3,y
        and tx_dq
        eor tx_bq
        sta f:$E12000,x
        lda tx_t3+2,y
        and tx_dq
        eor tx_bq
        sta f:$E12002,x
        TX_REND @r
        TX_TAILH 4, tx_o3a

; (an odd x: the glyph's row b >> 1 is the first 4 bytes' mask, its bit
; 0 the last byte's high pixel)
tx_t3bx: rts
tx_t3b: TX_HEADH tx_t3bx
@r:     lda [tx_gp]
        inc tx_gp
        and #$00FF
        beq @nx
        asl a                   ; mp+4: 2b (bit 1: the last pixel)
        sta mp+4
        and #$01FC              ; (b >> 1) * 4
        tay
        lda f:$E12000,x
        sta mp+2
        eor tx_fq
        and tx_t3,y
        eor mp+2
        sta f:$E12000,x
        lda f:$E12002,x
        sta mp+2
        eor tx_fq
        and tx_t3+2,y
        eor mp+2
        sta f:$E12002,x
        lda mp+4
        and #$0002
        beq @nx
        lda f:$E12004,x
        and #$FF0F
        ora tx_f4
        sta f:$E12004,x
@nx:    TX_REND @r
        TX_TAILH 4, tx_t3b

tx_o3bx: rts
tx_o3b: TX_HEADH tx_o3bx
@r:     lda [tx_gp]
        inc tx_gp
        and #$00FF
        asl a
        sta mp+4
        and #$01FC
        tay
        lda tx_t3,y             ; byte 0 shared (its low pixel the cell's)
        and tx_dq
        eor tx_bq
        eor f:$E12000,x
        and #$FF0F
        eor f:$E12000,x
        sta f:$E12000,x
        lda tx_t3+2,y
        and tx_dq
        eor tx_bq
        sta f:$E12002,x
        lda mp+4                ; byte 4 shared (its high pixel the cell's)
        and #$0002
        beq @bg
        lda tx_fq
        bra @p7
@bg:    lda tx_bq
@p7:    eor f:$E12004,x
        and #$00F0
        eor f:$E12004,x
        sta f:$E12004,x
        TX_REND @r
        TX_TAILH 4, tx_o3b

tx_t6ax: rts
tx_t6a: TX_HEADH tx_t6ax
@r:     lda [tx_gp]
        inc tx_gp
        and #$00FF
        beq @nx
        asl a
        tay
        lda f:$E12000,x
        sta mp+2
        eor tx_fq
        and tx_t6,y
        eor mp+2
        sta f:$E12000,x
@nx:    TX_REND @r
        TX_TAILH 2, tx_t6a

tx_o6ax: rts
tx_o6a: TX_HEADH tx_o6ax
@r:     lda [tx_gp]
        inc tx_gp
        and #$00FF
        asl a
        tay
        lda tx_t6,y
        and tx_dq
        eor tx_bq
        sta f:$E12000,x
        TX_REND @r
        TX_TAILH 2, tx_o6a

; 640, s (1-3) pixels into the first byte: b >> s is the first 2 bytes'
; mask (t6), b's low s bits the third's first pixels (tx_e6). `op` 1:
; opaque. `ex`: the exit's label, before the routine's.
.macro TX_R6 name, ex, s, op
ex:     rts
name:   TX_HEADH ex
@r:     lda [tx_gp]
        inc tx_gp
        and #$00FF
  .if op = 0
        beq @nx
  .endif
        sta mp+4
  .if s >= 2
        lsr a
  .endif
  .if s >= 3
        lsr a
  .endif
        and #$00FE              ; ((b >> s) * 2)
        tay
  .if op = 0
        lda f:$E12000,x
        sta mp+2
        eor tx_fq
        and tx_t6,y
        eor mp+2
        sta f:$E12000,x
  .else
        lda tx_t6,y
        and tx_dq
        eor tx_bq
        eor f:$E12000,x
        and #$FF00 | ($FF >> (2 * s))
        eor f:$E12000,x
        sta f:$E12000,x
  .endif
        lda mp+4                ; the low s bits: tx_e6's index, by 2
        and #(1 << s) - 1
  .if op = 0
        beq @nx
  .endif
        asl a
  .if s <= 2
        asl a
  .endif
  .if s <= 1
        asl a
  .endif
        tay
  .if op = 0
        lda f:$E12002,x
        sta mp+2
        eor tx_fq
        and tx_e6,y
        eor mp+2
        sta f:$E12002,x
  .else
        lda tx_e6,y
        and tx_dq
        eor tx_bq
        eor f:$E12002,x
        and #($FF << (8 - 2 * s)) & $FF
        eor f:$E12002,x
        sta f:$E12002,x
  .endif
@nx:    TX_REND @r
        TX_TAILH 2, name
.endmacro
        TX_R6 tx_t61, tx_t61x, 1, 0
        TX_R6 tx_o61, tx_o61x, 1, 1
        TX_R6 tx_t62, tx_t62x, 2, 0
        TX_R6 tx_o62, tx_o62x, 2, 1
        TX_R6 tx_t63, tx_t63x, 3, 0
        TX_R6 tx_o63, tx_o63x, 3, 1
; 3 pixels (bit 2 the leftmost) as a 640 byte's first 3: tx_e6[v]
tx_e6:  .word $0000, $000C, $0030, $003C, $00C0, $00CC, $00F0, $00FC

; ---- the byte-wise path: any x, any height, clipped ---------------------

; The cell at the pen, its rows tx_r0 .. tx_r1 - 1 (those on the screen),
; a byte at a time: each row's mask shifted into the cell's bytes, the
; bytes outside the clip's columns left out, and of a byte its edge cuts
; only the pixels inside it changed (cl_save, cl_fix).
; Entry A16 I16, DBR = $FD; exit A16 I16. A, X, Y clobbered.
tx_slow:
        lda f:tx_m6             ; the pen's byte column, signed (floor)
        tax
        lda tx_px
        cmp #$8000
        ror a
        cpx #0
        beq @m3
        cmp #$8000
        ror a
@m3:    sta f:tx_bx
        txa                     ; X: the mode's place in the clip's
        asl a
        tax
        lda f:cl_b0,x           ; tx_jlo = max(0, the clip's first - bx)
        sec
        sbc f:tx_bx
        bpl @lo
        lda #0
@lo:    sta tx_jlo
        lda f:cl_b1,x           ; tx_jhi = min(nb, its past-last - bx)
        sec                     ; (the pen is left of its right: > 0)
        sbc f:tx_bx
        cmp f:tx_nb
        bcc @hi
        lda f:tx_nb
@hi:    sta tx_jhi
        lda #0                  ; the cell's edges in the clip's (cl_eset):
        sta f:cl_bm             ; none unless it has columns
        txa
        inc a
        inc a
        tay
        lda tx_jhi
        sec
        sbc tx_jlo
        beq @ne
        bmi @ne
        tax
        lda f:tx_bx
        clc
        adc tx_jlo
        jsr cl_eset
@ne:
        lda f:tx_rb0
        sta tx_row
        lda #$00E1              ; (its bank: tx_xe shares the word)
        sta tx_row+2
        lda f:tx_r0
        sta f:tx_r
@row:   lda f:tx_r
        cmp f:tx_r1
        bcc @do
        rts
@do:    tay
        lda f:tx_m6
        tax
        lda [tx_gp],y           ; the row's mask, in the cell's bytes
        and #$00FF
        cpx #0
        bne @k6
        asl a
        asl a
        tax
        lda f:tx_t3,x
        sta mp
        lda f:tx_t3+2,x
        sta mp+2
        bra @k
@k6:    asl a
        tax
        lda f:tx_t6,x
        sta mp
        stz mp+2
@k:     stz mp+4
        jsr tx_shift
        lda f:cl_bm             ; a byte the clip's edge cuts: kept (cl_save)
        beq @ns
        lda tx_row
        clc
        adc f:tx_bx
        adc tx_jlo
        tax
        jsr cl_save
@ns:    lda f:tx_bx             ; Y: the first byte's column, X its place
        clc                     ; in the cell
        adc tx_jlo
        tay
        ldx tx_jlo
        cpx tx_jhi
        bcs @nx
        lda f:tx_op
        M8
        bne @ob
@tb:    lda [tx_row],y          ; transparent: scr ^ ((scr ^ fg) & M)
        eor tx_fq
        and mp,x
        eor [tx_row],y
        sta [tx_row],y
        iny
        inx
        cpx tx_jhi
        bne @tb
        bra @nx8
@ob:    lda mp,x                ; opaque: the cell's bits of
        and tx_dq               ; bg ^ ((fg ^ bg) & M)
        eor tx_bq
        eor [tx_row],y
        and f:tx_cm,x
        eor [tx_row],y
        sta [tx_row],y
        iny
        inx
        cpx tx_jhi
        bne @ob
@nx8:   M16
        lda f:cl_bm             ; (what of the edge bytes is outside, back)
        beq @nx
        jsr cl_fix
@nx:    lda tx_row              ; the next row
        clc
        adc #160
        sta tx_row
        lda f:tx_r
        inc a
        sta f:tx_r
        lda f:tx_k              ; (12 units a row: ~600 cycles, shifted 4)
        clc
        adc #12
        sta f:tx_k
        cmp #TX_TICK
        bcs @tk
        brl @row
@tk:    jsr tx_tick
        brl @row

; ---- font() -------------------------------------------------------------

; font(): the built-in font, a new bytearray of its 760 bytes.
; Entry A16 I16 (bi_args, bi_argc), DBR = $FD; exit A16 I16, r0 it.
tx_font:
        ldx #0
        ldy #0
        jsl bi_nargs_l
        lda #95*8
        jsr ba_allocn
        ldy #8                  ; its data's bytes
        lda [p0],y
        clc
        adc #6
        sta p2
        ldy #10
        lda [p0],y
        sta p2+2
        lda #tx_font8 & $FFFF
        sta p1
        lda #^tx_font8
        sta p1+2
        lda #95*8
        jsr ba_move
        lda p0
        sta r0
        lda p0+2
        sta r0+2
        rts

; ---- grab() -------------------------------------------------------------

; grab(x, y, w, h): a new bytearray of the box's SHR bytes, a row after
; another, packed as blit takes them; 0 off the screen.
; Entry A16 I16 (bi_args, bi_argc), DBR = $FD; exit A16 I16, r0 it.
gb_grab:
        FRAME_ENTER @e0
        ldx #4
        ldy #4
        jsl bi_nargs_l
        ldy #0                  ; x
        jsr tx_arg
        jsr tx_int
        jsr tx_sat
        sta f:gb_x
        ldy #4                  ; y, and its line's mode
        jsr tx_arg
        jsr tx_int
        jsr tx_sat
        sta f:gb_y
        jsr tx_mode
        ldy #8                  ; w and h: 0-32767
        jsr tx_arg
        jsr tx_int
        jsr gb_size
        sta f:gb_bw
        ldy #12
        jsr tx_arg
        jsr tx_int
        jsr gb_size
        sta f:gb_h
        lda f:tx_m6             ; x and w whole bytes (A: 1 on 320, 3 on
        asl a                   ; 640), then counted in bytes
        inc a
        pha
        and f:gb_x
        bne @align
        pla
        pha
        and f:gb_bw
        bne @align
        pla
        lda f:tx_m6
        tax
        lda f:gb_x
        cmp #$8000
        ror a
        cpx #0
        beq @x3
        cmp #$8000
        ror a
@x3:    sta f:gb_x
        lda f:gb_bw
        lsr a
        cpx #0
        beq @w3
        lsr a
@w3:    sta f:gb_bw
        bra @size
@align: pla
        ldx #ed_gbx2 & $FFFF
        lda f:tx_m6
        beq @ae
        ldx #ed_gbx4 & $FFFF
@ae:    jml ts_raise_fd_l
@size:  stz m0                  ; m0 = bw * h, 32 bits: mp the
        stz m0+2                ; multiplicand, shifted up; m1 h
        lda f:gb_bw
        sta mp
        stz mp+2
        lda f:gb_h
        sta m1
@mul:   lsr m1
        bcc @m0
        lda m0
        clc
        adc mp
        sta m0
        lda m0+2
        adc mp+2
        sta m0+2
@m0:    asl mp
        rol mp+2
        lda m1
        bne @mul
        lda m0                  ; (past 65,535 bytes: $FFFF, past STR_MAX,
        ldx m0+2                ; str_new's MemoryError)
        beq @n
        lda #$FFFF
@n:     pha                     ; (n, kept on the stack)
        jsr ba_allocn           ; p0: it (none of its bytes set yet)
        lda p0
        sta r0
        lda p0+2
        sta r0+2
        pla
        bne @data
        jmp gb_end
@data:  ldy #8                  ; p2: its bytes
        lda [p0],y
        clc
        adc #6
        sta p2
        ldy #10
        lda [p0],y
        sta p2+2
        lda f:gb_x              ; a row's bytes on the screen: lo = min(bw,
        bmi @nlo                ; max(0, -x)), hi = max(lo, min(bw, 160 - x))
        lda #0
        bra @lo
@nlo:   eor #$FFFF
        inc a
        cmp f:gb_bw
        bcc @lo
        lda f:gb_bw
@lo:    sta f:gb_lo
        lda #160
        sec
        sbc f:gb_x
        bvs @h0                 ; (x past 160 + 32767: none)
        bmi @h0
        cmp f:gb_bw
        bcc @hi
        lda f:gb_bw
        bra @hi
@h0:    lda #0
@hi:    cmp f:gb_lo
        bcs @hok
        lda f:gb_lo
@hok:   sta f:gb_hi
        lda #0
        sta f:tx_k
@row:   lda f:gb_h
        bne @r1
        jmp gb_end
@r1:    dec a
        sta f:gb_h
        lda f:gb_y              ; this row on the screen?
        cmp #200
        bcs @zero               ; (negative too: unsigned)
        ldy #0                  ; its left: 0s
        lda f:gb_lo
        jsr gb_zeros
        lda f:gb_hi             ; its middle: the screen's
        sec
        sbc f:gb_lo
        beq @right
        pha
        lda f:gb_y              ; p1: line y's byte x + lo (>= 0)
        asl a
        asl a
        asl a
        asl a
        asl a
        sta p1
        asl a
        asl a
        clc
        adc p1
        sta p1
        lda f:gb_x
        clc
        adc f:gb_lo
        clc
        adc p1
        clc
        adc #$2000
        sta p1
        lda #$00E1
        sta p1+2
        lda p2                  ; (p2 at the middle, then back)
        pha
        clc
        adc f:gb_lo
        sta p2
        lda 3,s
        jsr ba_move
        pla
        sta p2
        pla
        jsr gb_work
@right: lda f:gb_hi             ; its right: 0s
        tay
        lda f:gb_bw
        jsr gb_zeros
        bra @nrow
@zero:  ldy #0
        lda f:gb_bw
        jsr gb_zeros
@nrow:  lda p2                  ; the next row
        clc
        adc f:gb_bw
        sta p2
        lda f:gb_y
        inc a
        sta f:gb_y
        jmp @row
gb_end: rts

; A = w or h from m0, 0-32767; ValueError past them.
; Entry A16 I16; exit A16 I16.
gb_size:
        lda m0+2
        bne @r
        lda m0
        bmi @r
        rts
@r:     ldx #ed_gbwh & $FFFF
        jml ts_raise_fd_l

; 0s at [p2] from byte Y up to byte A (none when A <= Y), counted as work
; (a byte stored here ~13 cycles, one MVN moves ~7: 2 units).
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
gb_zeros:
        sta m1
        cpy m1
        bcs @x
        tya
        eor #$FFFF
        sec
        adc m1
        pha
        M8
        lda #0
@z:     sta [p2],y
        iny
        cpy m1
        bne @z
        M16
        pla                     ; (a 0 costs twice a moved byte: 2 units)
        asl a
        jmp gb_work
@x:     rts

; A more bytes grabbed: a sample after GB_TICK of them.
; Entry A16 I16; exit A16 I16. A clobbered.
gb_work:
        clc
        adc f:tx_k
        sta f:tx_k
        cmp #GB_TICK
        bcc @x
        jmp tx_tick
@x:     rts

; ---- clip() -------------------------------------------------------------

; iigs.clip (deck MAILBOX #11, #L9): a rectangle every drawing native
; honours as it honours the screen's edge. clip(x0, y0, x1, y1) sets it
; (inclusive corners, any ints, saturated as a coordinate is, intersected
; with the screen); clip() and clip(None) set the whole screen. Each
; returns the clip before it, (x0, y0, x1, y1): the whole screen is (0,
; 0, 639, 199) (a 320 line's own 320 within it), an empty clip (0, 0, -1,
; -1). Its x is in the pixels of the mode a drawing packs in: each line's
; for plot, line, rect, fill and clear (clear fills the clip); line y's
; for blit, draw and text_at, line y0's for copy, as their x is. copy and
; blit keep their whole-byte rule; the clip may be at any x, and a byte
; its edge cuts keeps the pixels outside it (cl_save, cl_fix). copy's clip
; is where it writes, never where it reads; grab and pixel read the screen
; whatever the clip. Only super hi-res: HGR's natives never look at it.
; A reset (ts_init: ig_vreset) and iigs's import (modules.s: a new run's
; sys.modules imports it afresh) set the whole screen.

; clip(x0, y0, x1, y1), clip(), clip(None).
; Entry A16 I16 (bi_args, bi_argc), DBR = $FD; exit A16 I16, r0 the clip
; before (a tuple).
cl_clip:
        lda bi_argc
        beq @all
        cmp #4
        beq @four
        cmp #1
        bne @n
        lda [bi_args]           ; clip(None)
        cmp #C_NONE
        bne @n
        ldy #2
        lda [bi_args],y
        beq @all
@n:     ldx #4
        ldy #4
        jsl bi_nargs_l
@four:  ldy #0                  ; the corners into ig_v, every one checked
@a:     phy                     ; before the clip changes
        jsr tx_arg
        jsr tx_int
        jsr tx_sat
        ply
        pha
        tya
        lsr a
        tax
        pla
        sta f:ig_v,x
        iny
        iny
        iny
        iny
        cpy #16
        bne @a
        bra @set
@all:   jsr cl_whole
@set:   lda #4                  ; the clip before: a tuple of 4 ints
        jsl tp_new_l
        ldy #8
        lda f:cl_x0
        jsr cl_int
        lda f:cl_y0
        jsr cl_int
        lda f:cl_xe+2
        dec a
        jsr cl_int
        lda f:cl_ye
        dec a
        jsr cl_int
        lda p0
        sta r0
        lda p0+2
        sta r0+2
        jmp cl_put

; The int A (signed) into the tuple p0 at Y, Y on past it.
; Entry A16 I16; exit A16 I16. A clobbered.
cl_int: pha
        asl a                   ; (n << 1 | 1: the high word the sign's)
        ora #$0001
        sta [p0],y
        iny
        iny
        pla
        and #$8000
        beq @p
        lda #$FFFF
@p:     sta [p0],y
        iny
        iny
        rts

; ig_v = the whole screen's corners.
; Entry A16 I16; exit A16 I16. A clobbered.
cl_whole:
        lda #$0000
        sta f:ig_v
        sta f:ig_v+2
        lda #639
        sta f:ig_v+4
        lda #199
        sta f:ig_v+6
        rts

; The clip: the whole screen (ig_v clobbered).
; Entry A16 I16; exit A16 I16. A clobbered.
cl_reset:
        jsr cl_whole
; The clip from ig_v's corners (x0, y0, x1, y1, signed), intersected with
; the screen, and the state the natives read (see cl_x0).
; Entry A16 I16; exit A16 I16. A clobbered (X, Y and the direct page kept:
; iigs's import calls it).
cl_put:
        phx
        phy
        lda f:ig_v              ; x0, y0: 0 at least
        bpl @x0
        lda #$0000
@x0:    sta f:cl_x0
        lda f:ig_v+2
        bpl @y0
        lda #$0000
@y0:    sta f:cl_y0
        lda f:ig_v+4            ; x1 + 1: 640 at most
        bmi @x1
        cmp #640
        bcc @x1
        lda #639
@x1:    inc a
        sta f:cl_xe+2
        lda f:ig_v+6            ; y1 + 1: 200 at most
        bmi @y1
        cmp #200
        bcc @y1
        lda #199
@y1:    inc a
        sta f:cl_ye
        lda f:cl_xe+2           ; empty when x1 < x0 or y1 < y0
        dec a
        bmi @e
        cmp f:cl_x0
        bcc @e
        lda f:cl_ye
        dec a
        bmi @e
        cmp f:cl_y0
        bcs @ne
@e:     lda #$0000
        sta f:cl_x0
        sta f:cl_y0
        sta f:cl_xe+2
        sta f:cl_ye
@ne:    lda f:cl_xe+2           ; 320's right + 1: 320 at most
        cmp #320
        bcc @r3
        lda #320
@r3:    sta f:cl_xe
        lda f:cl_x0             ; cl_on: anything but the whole screen
        ora f:cl_y0
        bne @on
        lda f:cl_xe+2
        eor #640
        bne @on
        lda f:cl_ye
        eor #200
@on:    sta f:cl_on
        ldx #2                  ; each mode's (X: 0 320's, 2 640's), with
@m:     txa                     ; cl_sl a byte's pixels - 1 (1, 3) and
        inc a                   ; cl_sr X * 2 (the masks' rows)
        sta f:cl_sl
        txa
        asl a
        sta f:cl_sr
        lda f:cl_x0             ; the first byte, and the first whole one
        jsr cl_sh
        sta f:cl_b0,x
        lda f:cl_x0
        clc
        adc f:cl_sl
        jsr cl_sh
        sta f:cl_w0,x
        lda f:cl_xe,x           ; past the last, and past the last whole one
        clc
        adc f:cl_sl
        jsr cl_sh
        sta f:cl_b1,x
        lda f:cl_xe,x
        jsr cl_sh
        sta f:cl_w1,x
        lda f:cl_x0             ; the first byte's bits inside, if not all
        and f:cl_sl
        clc
        adc f:cl_sr
        tay
        lda cl_elt,y
        and #$00FF
        sta f:cl_el,x
        lda f:cl_xe,x           ; and the last's
        and f:cl_sl
        clc
        adc f:cl_sr
        tay
        lda cl_ert,y
        and #$00FF
        sta f:cl_er,x
        dex
        dex
        bpl @m
        ply
        plx
        rts

; A >> 1 (X 0: 320's bytes), >> 2 (X 2: 640's).
; Entry A16 I16; exit A16 I16.
cl_sh:  lsr a
        cpx #0
        beq @x
        lsr a
@x:     rts

; A byte's bits from pixel p to its last (cl_elt) and before pixel p
; (cl_ert), by p + 4 * the mode (0 320, 1 640); 0 for p = 0: the whole
; byte, no edge.
cl_elt: .byte 0, $0F, 0, 0, 0, $3F, $0F, $03
cl_ert: .byte 0, $F0, 0, 0, 0, $C0, $F0, $FC

; A drawing's edges: its columns from A, X of them (X > 0), in the mode
; whose shift * 2 is Y (2 320's, 4 640's), against the clip's: cl_ml the
; bits of its first column inside the clip when the clip's left edge cuts
; that byte, else 0; cl_mr the same of its last (cl_eo on) and the clip's
; right edge. One column cut by both: cl_ml their bits, cl_mr 0. cl_bm:
; nonzero when either is. (The columns are within the clip's: blit,
; copy and text_at clip them first.)
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
cl_eset:
        sta f:cl_sl             ; (the first column, a while)
        txa
        dec a
        sta f:cl_eo
        tyx
        lda #$0000
        sta f:cl_ml
        sta f:cl_mr
        lda f:cl_sl
        cmp f:cl_b0-2,x
        bne @r
        lda f:cl_el-2,x
        sta f:cl_ml
@r:     lda f:cl_sl             ; past the last: first + eo + 1
        sec
        adc f:cl_eo
        cmp f:cl_b1-2,x
        bne @one
        lda f:cl_er-2,x
        sta f:cl_mr
@one:   lda f:cl_eo             ; one column cut on both sides: one mask
        bne @bm
        lda f:cl_mr
        beq @bm
        lda f:cl_ml
        bne @both
        lda #$00FF
@both:  and f:cl_mr
        sta f:cl_ml
        lda #$0000
        sta f:cl_mr
@bm:    lda f:cl_ml
        ora f:cl_mr
        sta f:cl_bm
        rts

; blit's (blit.s bl_core; here for bank $FF's room): the bitmap at (x, y)
; clipped to the clip (iigs.clip: the screen unless one is set; its byte
; columns in bl_sh's mode, the edges it cuts kept by blit.s bl_sv and
; bl_fx, cl_bset): bl_cols, bl_rows, bl_src (from p1, the data) and
; bl_dst; carry set when nothing shows.
; Entry A16 I16; exit A16 I16. A, X, Y, m0, m1, mp clobbered.
cl_blit:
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
        lda f:bl_sh             ; X: the mode's place in the clip's, + 2
        asl a
        tax
        lda m0
        clc                     ; c1 = min(bx + bw, the clip's past-last)
        adc f:bl_bw
        bvs @r160               ; (past 32767: past the edge)
        bmi @nn                 ; (still left of 0)
        cmp f:cl_b1-2,x
        bcc @c1
@r160:  lda f:cl_b1-2,x
@c1:    sta m0+2                ; m0+2 = c1
        lda m0                  ; c0 = max(bx, the clip's first)
        bmi @b0
        cmp f:cl_b0-2,x
        bcs @c0
@b0:    lda f:cl_b0-2,x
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
        lda f:ig_v+2            ; rows: r0 = max(y, top), r1 = min(y + h,
        bmi @y0                 ; bottom + 1), the clip's
        cmp f:cl_y0
        bcs @r0
@y0:    lda f:cl_y0
@r0:    sta mp+2                ; mp+2 = r0
        lda f:ig_v+2
        clc
        adc f:ig_v+6
        bvs @r200
        bmi @none               ; (y + h <= 0)
        cmp f:cl_ye
        bcc @rr
@r200:  lda f:cl_ye
@rr:    sec
        sbc mp+2
        beq @none
        bmi @none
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
        jsr cl_mul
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
        adc #(CL_E1 + $2000) & $FFFF
        sta f:bl_dst
        lda #^CL_E1
        sta f:bl_dst+2
        lda mp                  ; the clip's edges in these columns
        jsr cl_bset
        clc
        rts
@none:  sec
        rts

; mp = A * X (16 x 16 bits, unsigned; blit.s bl_mul's, for cl_blit).
; Entry A16 I16; exit A16 I16. A, X, m0 clobbered.
cl_mul: sta m0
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

; blit's edges (cl_blit): its columns from A, bl_cols of them, in
; bl_sh's mode.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
cl_bset:
        pha
        lda f:bl_sh
        asl a
        tay
        lda f:bl_cols
        tax
        pla
        jmp cl_eset

; copy's (blit.s sc_copy): where it writes, columns t0 + t2 on, m0 of
; them, in m1's mode (the shift).
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
cl_cset:
        lda m1
        asl a
        tay
        ldx m0
        lda t0
        clc
        adc t2
        jmp cl_eset

; A row's edge bytes kept, before the row is drawn: X the row's first
; column (its offset in $E1), cl_ml's byte there and cl_mr's at cl_eo on.
; Entry A16 I16; exit A16 I16. A, X clobbered.
cl_save:
        txa
        sta f:cl_at
        lda f:cl_ml
        beq @r
        lda f:CL_E1,x
        sta f:cl_sl
@r:     lda f:cl_mr
        beq @x
        txa
        clc
        adc f:cl_eo
        tax
        lda f:CL_E1,x
        sta f:cl_sr
@x:     rts

; ...and after it: each edge byte's pixels outside the clip as they were
; (the byte's bits outside cl_ml from cl_sl; cl_mr's, cl_sr's).
; Entry A16 I16; exit A16 I16. A, X clobbered.
cl_fix:
        lda f:cl_at
        tax
        lda f:cl_ml
        beq @r
        M8
        lda f:CL_E1,x
        eor f:cl_sl
        and f:cl_ml
        eor f:cl_sl
        sta f:CL_E1,x
        M16
@r:     lda f:cl_mr
        beq @x
        txa
        clc
        adc f:cl_eo
        tax
        M8
        lda f:CL_E1,x
        eor f:cl_sr
        and f:cl_mr
        eor f:cl_sr
        sta f:CL_E1,x
        M16
@x:     rts

; Carry clear when (t1, t1+2) (iigs.s ig_x, ig_y: defined after this
; file) is in the clip, in line y's mode: iigs.s ig_put's test, with a
; clip set (the screen's follows it).
; Entry A16 I16; exit A16 I16. A, X clobbered.
cl_in:  lda t1+2
        cmp f:cl_ye
        bcs @no
        cmp f:cl_y0
        bcc @no
        tax
        lda f:CL_E1+$9D00,x     ; (its SCB: the mode's place, X)
        ldx #0
        bit #$0080
        beq @m
        ldx #2
@m:     lda t1
        cmp f:cl_xe,x
        bcs @no
        cmp f:cl_x0
        bcc @no
        clc
        rts
@no:    sec
        rts

; draw's test (sprite.s sp_draw): carry clear and A = bx when the sprite
; p2 at (ig_v, ig_v+2) is wholly in the clip, at whole bytes, on a line of
; the mode it was compiled for (its code runs); else carry set (blit's
; rows, which clip).
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
cl_spfit:
        lda f:ig_v              ; x, y >= 0, y >= the clip's top
        ora f:ig_v+2
        bmi @no
        lda f:ig_v+2
        cmp f:cl_y0
        bcc @no
        ldy #SP_H               ; y + h - 1 < its bottom + 1
        lda [p2],y
        clc
        adc f:ig_v+2
        dec a
        cmp f:cl_ye
        bcs @no
        ldy #SP_SH              ; x a whole byte
        lda [p2],y
        tax
        asl a
        dec a
        and f:ig_v
        bne @no
        txa                     ; X: the mode's place in the clip's, + 2
        asl a
        tax
        lda f:ig_v              ; bx from its first whole byte, bx + bw - 1
        lsr a                   ; before its past-last whole byte
        cpx #2
        beq @b
        lsr a
@b:     sta f:cl_sl
        cmp f:cl_w0-2,x
        bcc @no
        ldy #SP_BW
        clc
        adc [p2],y
        dec a
        cmp f:cl_w1-2,x
        bcs @no
        lda f:ig_v+2            ; line y's mode, the sprite's?
        tax
        lda f:CL_E1+$9D00,x     ; (its SCB)
        and #$0080
        beq @m3
        lda #2
        bra @m
@m3:    lda #1
@m:     ldy #SP_SH
        cmp [p2],y
        bne @no
        lda f:cl_sl
        clc
        rts
@no:    sec
        rts

; clear(c) with a clip set (iigs.s ig_clear): ig_v = the clip's corners,
; then c, as fill's arguments.
; Entry A16 I16; exit A16 I16. A clobbered.
cl_box:
        lda f:ig_v
        sta f:ig_v+8
        lda f:cl_x0
        sta f:ig_v
        lda f:cl_y0
        sta f:ig_v+2
        lda f:cl_xe+2
        dec a
        sta f:ig_v+4
        lda f:cl_ye
        dec a
        sta f:ig_v+6
        rts

; ---- rect in a clip (iigs.rect) ------------------------------------------

; rect(x0, y0, x1, y1, c) with a clip set (iigs.s ig_rect, past its colour
; check): the outline in the clip, each of its pixels once: the top and
; bottom rows (one row when they're the same), then the sides between
; (one column when x0 = x1). Its pixels are ig_rect's. A byte's pixel is
; (b & k) ^ v: k the bits kept (the pixel's cleared), v the colour's.
; ig_x, ig_y, ig_x1, ig_y1 (t1, t1+2, t3, t3+2: iigs.s names them after
; this file) the corners, mp the colour's forms (ig_prep).
; Entry A16 I16, DBR = $FD; exit A16 I16. A, X, Y, the direct page's
; scratch clobbered.
xr_rect:
        lda #$0000              ; the bytes between a row's ends: keep none
        sta f:xr_k
        lda mp+6                ; the colour's bytes (320's, 640's)
        and #$00FF
        sta f:xr_c3
        lda mp+7
        and #$00FF
        sta f:xr_c6
        lda t1                  ; the corners in order (signed)
        cmp t3
        bmi @xo
        ldx t3
        sta t3
        stx t1
@xo:    lda t1+2
        cmp t3+2
        bmi @yo
        ldx t3+2
        sta t3+2
        stx t1+2
@yo:    lda t1+2                ; the top
        jsr xr_span
        jsr tx_tick
        lda t3+2                ; the bottom, unless the same row
        cmp t1+2
        beq @s
        jsr xr_span
        jsr tx_tick
@s:     jmp xr_sides

; Row A of the outline, x0 .. x1 (t1, t3), in the clip: its end bytes
; under their pixels' bits, the bytes between whole.
; Entry A16 I16; exit A16 I16. A, X, Y, m0, m1, p0-p2, mp clobbered.
xr_none: rts
xr_span:
        cmp f:cl_ye             ; a row of the clip's?
        bcs xr_none
        cmp f:cl_y0
        bcc xr_none
        sta m0                  ; m0: the row
        tax                     ; X: its mode's place (0 320, 2 640)
        lda f:CL_E1+$9D00,x
        ldx #0
        bit #$0080
        beq @m
        ldx #2
@m:     lda t1                  ; m1 = first = max(x0, the clip's left)
        bmi @f0
        cmp f:cl_x0
        bcs @f
@f0:    lda f:cl_x0
@f:     sta m1
        lda f:cl_xe,x           ; m1+2 = last = min(x1, its right)
        dec a
        cmp t3
        bmi @l
        lda t3
@l:     sta m1+2
        cmp m1                  ; (none: last < first)
        bmi xr_none
        lda m1                  ; p0, p0+2: the first's and last's bytes
        jsr cl_sh
        sta p0
        lda m1+2
        jsr cl_sh
        sta p0+2
        txa                     ; p1: a byte's pixels - 1; p1+2: the masks' row
        inc a
        sta p1
        txa
        asl a
        sta p1+2
        lda m1                  ; mp: the first byte's bits from its pixel on
        and p1
        clc
        adc p1+2
        tay
        lda xr_from,y
        and #$00FF
        sta mp
        lda m1+2                ; mp+2: the last's, to its pixel
        and p1
        clc
        adc p1+2
        tay
        lda xr_to,y
        and #$00FF
        sta mp+2
        lda f:xr_c3             ; mp+4: the colour's byte
        cpx #0
        beq @c
        lda f:xr_c6
@c:     sta mp+4
        lda m0                  ; p2: the row ($E1:2000 + y * 160)
        asl a
        asl a
        asl a
        asl a
        asl a
        sta p1
        asl a
        asl a
        clc
        adc p1
        adc #$2000
        sta p2
        lda #^CL_E1
        sta p2+2
        lda p0                  ; one byte: both ends' bits
        cmp p0+2
        bne @two
        lda mp
        and mp+2
        ldy p0
        jmp xr_byte
@two:   lda mp
        ldy p0
        jsr xr_byte
        lda mp+2
        ldy p0+2
        jsr xr_byte
        lda f:xr_k              ; the bytes between: a word at a time
        sta mp+6
        lda mp+4
        xba
        ora mp+4
        sta mp+4
        lda p0+2                ; p1: the last but one
        dec a
        sta p1
        ldy p0
        iny
@w:     cpy p1
        bcs @one
        lda [p2],y
        and mp+6
        eor mp+4
        sta [p2],y
        iny
        iny
        bra @w
@one:   cpy p0+2                ; one byte left?
        bcs @x
        M8
        lda [p2],y
        and mp+6
        eor mp+4
        sta [p2],y
        M16
@x:     rts

; A byte's pixels' bits from pixel p on (xr_from) and up to pixel p
; (xr_to), by p + 4 * the mode (0 320, 1 640).
xr_from: .byte $FF, $0F, 0, 0, $FF, $3F, $0F, $03
xr_to:   .byte $F0, $FF, 0, 0, $C0, $F0, $FC, $FF

; Byte Y of the row p2: its bits A get the colour (mp+4's), or with xor
; (xr_k $FFFF) are xored with it: (b & (~A | xr_k)) ^ (c & A).
; Entry A16 I16; exit A16 I16. A, mp+6 clobbered.
xr_byte:
        pha
        and mp+4
        sta mp+6
        pla
        eor #$00FF
        ora f:xr_k
        M8
        and [p2],y
        eor mp+6
        sta [p2],y
        M16
xr_sx:  rts

; The sides: rows y0 + 1 .. y1 - 1 in the clip, x0 and x1 (when it isn't
; x0) where the clip has them, in each row's mode; a pixel at a time as
; (b & k) ^ v, a row in ~60 cycles (DBR $E1 inside: (dp),y), the clock
; sampled every 64 rows.
; Entry A16 I16; exit A16 I16. A, X, Y, t0, m0, m1, p0, p1, mp clobbered.
XR_ROWS    = 64
xr_sides:
        lda t3+2                ; m0+2: past the last = min(y1, bottom + 1)
        bmi xr_sx
        cmp f:cl_ye
        bcc @e
        lda f:cl_ye
@e:     sta m0+2
        lda t1+2                ; m0: the first = max(y0 + 1, top)
        inc a
        bmi @t
        cmp f:cl_y0
        bcs @a
@t:     lda f:cl_y0
@a:     sta m0
        cmp m0+2
        bcs xr_sx
        ldx #0                  ; each mode's sides: p0, p0+2 320's left
        ldy #0                  ; and right; p1, p1+2 640's
        lda t1
        jsr xr_side
        ldy #1
        lda t3
        jsr xr_side
        ldx #2
        ldy #2
        lda t1
        jsr xr_side
        ldy #3
        lda t3
        jsr xr_side
        lda t3                  ; one column: its right side nothing
        cmp t1
        bne @go
        M8
        lda #$FF                ; (k: all kept, v: none)
        sta mp+1
        sta mp+3
        stz m1+1
        stz m1+3
        M16
@go:    lda m0                  ; Y: the first row's offset; X: the row
        tax
        asl a
        asl a
        asl a
        asl a
        asl a
        sta t0
        asl a
        asl a
        clc
        adc t0
        tay
        phb
        pea (^CL_E1) * $0101
        plb
        plb
@chunk: txa                     ; t0: this run's end (the clock between)
        clc
        adc #XR_ROWS
        cmp m0+2
        bcc @ce
        lda m0+2
@ce:    sta t0
        M8
@row:   lda a:$9D00,x           ; the row's SCB: its mode
        bmi @r6
        lda (p0),y              ; 320's left
        and mp
        eor m1
        sta (p0),y
        lda (p0+2),y            ; and right
        and mp+1
        eor m1+1
        sta (p0+2),y
        bra @nx
@r6:    lda (p1),y              ; 640's
        and mp+2
        eor m1+2
        sta (p1),y
        lda (p1+2),y
        and mp+3
        eor m1+3
        sta (p1+2),y
@nx:    rep #$21                ; (clc: Y + 160 never carries)
        .a16
        tya
        adc #160
        tay
        sep #$20
        .a8
        inx
        cpx t0
        bcc @row
        M16
        jsr tx_tick
        cpx m0+2
        bcc @chunk
        plb
        rts

; One side's place in one mode: x A, the mode's place X (0 320, 2 640),
; slot Y (0-3: 320's left, right, 640's left, right): its byte ($E1:2000
; + its column, at p0 + 2Y), v (m1 + Y) the colour's bits of its pixel, k
; (mp + Y) the rest; outside the clip (in that mode), $E1:2000 with v 0
; and k $FF (each row's byte rewritten as it is).
; Entry A16 I16; exit A16 I16. A, Y, t0, p2 clobbered (X kept).
xr_side:
        sta t0
        sty t0+2
        lda t0                  ; in the clip: left <= x < right + 1
        bmi @out
        cmp f:cl_x0
        bcc @out
        cmp f:cl_xe,x
        bcs @out
        txa                     ; its pixel's bits: xr_pm by (x & pixels - 1)
        inc a                   ; + 4 * the mode
        and t0
        sta p2                  ; (p2: scratch)
        txa
        asl a
        clc
        adc p2
        tay
        lda xr_pm,y
        and #$00FF
        pha
        lda f:xr_c3             ; v: the colour's of those bits
        cpx #0
        beq @c
        lda f:xr_c6
@c:     and 1,s
        phx                     ; (the mode)
        ldx t0+2
        M8
        sta m1,x
        lda 3,s                 ; k: the rest
        eor #$FF
        sta mp,x
        M16
        plx
        pla
        lda t0                  ; its byte
        jsr cl_sh
        clc
        adc #$2000
        bra @p
@out:   phx
        ldx t0+2
        M8
        stz m1,x
        lda #$FF
        sta mp,x
        M16
        plx
        lda #$2000
@p:     phx                     ; at p0 + 2 * the slot
        pha
        lda t0+2
        asl a
        tax
        pla
        sta p0,x
        plx
        rts

; A pixel's bits in its byte, by its place + 4 * the mode (0 320, 1 640).
xr_pm:   .byte $F0, $0F, 0, 0, $C0, $30, $0C, $03

; ---- messages ------------------------------------------------------------
ed_txs:     .byte "TypeError: text_at's s must be a str or bytearray, not ",2,0
ed_txft:    .byte "TypeError: text_at's font must be a bytearray or str, not ",2,0
ed_txfl:    .byte "ValueError: text_at's font has ",5," bytes; it needs a multiple of 95",0
ed_txmulti: .byte "TypeError: ",1,"() got multiple values for argument '",8,"'",0
ed_txc16:   .byte "ValueError: color must be in range(0, 16)",0
ed_txc4:    .byte "ValueError: color must be in range(0, 4)",0
ed_gbx2:    .byte "ValueError: grab's x and w must be even on a 320 line",0
ed_gbx4:    .byte "ValueError: grab's x and w must be multiples of 4 on a 640 line",0
ed_gbwh:    .byte "ValueError: grab's w and h must be in range(0, 32768)",0

; ---- the built-in font: src/font.txt's 5x7 glyphs (the emulator's own,
; authored for it), ' ' to '~', in columns 1-5 and rows 0-6 of 8x8 cells
; (rom.rs font8 derives it from font.txt and checks every byte) ---------
tx_font8:
        .byte $00, $00, $00, $00, $00, $00, $00, $00   ; $20 
        .byte $10, $10, $10, $10, $10, $00, $10, $00   ; $21 
        .byte $28, $28, $28, $00, $00, $00, $00, $00   ; $22 
        .byte $28, $28, $7C, $28, $7C, $28, $28, $00   ; $23 
        .byte $10, $3C, $50, $38, $14, $78, $10, $00   ; $24 
        .byte $60, $64, $08, $10, $20, $4C, $0C, $00   ; $25 
        .byte $20, $50, $50, $20, $54, $48, $34, $00   ; $26 
        .byte $10, $10, $10, $00, $00, $00, $00, $00   ; $27 
        .byte $10, $20, $40, $40, $40, $20, $10, $00   ; $28 
        .byte $10, $08, $04, $04, $04, $08, $10, $00   ; $29 
        .byte $10, $54, $38, $10, $38, $54, $10, $00   ; $2A 
        .byte $00, $10, $10, $7C, $10, $10, $00, $00   ; $2B 
        .byte $00, $00, $00, $00, $10, $10, $20, $00   ; $2C 
        .byte $00, $00, $00, $7C, $00, $00, $00, $00   ; $2D 
        .byte $00, $00, $00, $00, $00, $00, $10, $00   ; $2E 
        .byte $00, $04, $08, $10, $20, $40, $00, $00   ; $2F 
        .byte $38, $44, $4C, $54, $64, $44, $38, $00   ; $30 0
        .byte $10, $30, $10, $10, $10, $10, $38, $00   ; $31 1
        .byte $38, $44, $04, $18, $20, $40, $7C, $00   ; $32 2
        .byte $7C, $04, $08, $18, $04, $44, $38, $00   ; $33 3
        .byte $08, $18, $28, $48, $7C, $08, $08, $00   ; $34 4
        .byte $7C, $40, $78, $04, $04, $44, $38, $00   ; $35 5
        .byte $1C, $20, $40, $78, $44, $44, $38, $00   ; $36 6
        .byte $7C, $04, $08, $10, $20, $20, $20, $00   ; $37 7
        .byte $38, $44, $44, $38, $44, $44, $38, $00   ; $38 8
        .byte $38, $44, $44, $3C, $04, $08, $70, $00   ; $39 9
        .byte $00, $00, $10, $00, $10, $00, $00, $00   ; $3A 
        .byte $00, $00, $10, $00, $10, $10, $20, $00   ; $3B 
        .byte $08, $10, $20, $40, $20, $10, $08, $00   ; $3C 
        .byte $00, $00, $7C, $00, $7C, $00, $00, $00   ; $3D 
        .byte $20, $10, $08, $04, $08, $10, $20, $00   ; $3E 
        .byte $38, $44, $08, $10, $10, $00, $10, $00   ; $3F 
        .byte $38, $44, $54, $5C, $58, $40, $3C, $00   ; $40 
        .byte $10, $28, $44, $44, $7C, $44, $44, $00   ; $41 A
        .byte $78, $44, $44, $78, $44, $44, $78, $00   ; $42 B
        .byte $38, $44, $40, $40, $40, $44, $38, $00   ; $43 C
        .byte $78, $44, $44, $44, $44, $44, $78, $00   ; $44 D
        .byte $7C, $40, $40, $78, $40, $40, $7C, $00   ; $45 E
        .byte $7C, $40, $40, $78, $40, $40, $40, $00   ; $46 F
        .byte $3C, $40, $40, $5C, $44, $44, $3C, $00   ; $47 G
        .byte $44, $44, $44, $7C, $44, $44, $44, $00   ; $48 H
        .byte $38, $10, $10, $10, $10, $10, $38, $00   ; $49 I
        .byte $04, $04, $04, $04, $04, $44, $38, $00   ; $4A J
        .byte $44, $48, $50, $60, $50, $48, $44, $00   ; $4B K
        .byte $40, $40, $40, $40, $40, $40, $7C, $00   ; $4C L
        .byte $44, $6C, $54, $54, $44, $44, $44, $00   ; $4D M
        .byte $44, $44, $64, $54, $4C, $44, $44, $00   ; $4E N
        .byte $38, $44, $44, $44, $44, $44, $38, $00   ; $4F O
        .byte $78, $44, $44, $78, $40, $40, $40, $00   ; $50 P
        .byte $38, $44, $44, $44, $54, $48, $34, $00   ; $51 Q
        .byte $78, $44, $44, $78, $50, $48, $44, $00   ; $52 R
        .byte $38, $44, $40, $38, $04, $44, $38, $00   ; $53 S
        .byte $7C, $10, $10, $10, $10, $10, $10, $00   ; $54 T
        .byte $44, $44, $44, $44, $44, $44, $38, $00   ; $55 U
        .byte $44, $44, $44, $44, $44, $28, $10, $00   ; $56 V
        .byte $44, $44, $44, $54, $54, $6C, $44, $00   ; $57 W
        .byte $44, $44, $28, $10, $28, $44, $44, $00   ; $58 X
        .byte $44, $44, $28, $10, $10, $10, $10, $00   ; $59 Y
        .byte $7C, $04, $08, $10, $20, $40, $7C, $00   ; $5A Z
        .byte $7C, $60, $60, $60, $60, $60, $7C, $00   ; $5B 
        .byte $00, $40, $20, $10, $08, $04, $00, $00   ; $5C 
        .byte $7C, $0C, $0C, $0C, $0C, $0C, $7C, $00   ; $5D 
        .byte $00, $00, $10, $28, $44, $00, $00, $00   ; $5E 
        .byte $00, $00, $00, $00, $00, $00, $7C, $00   ; $5F 
        .byte $20, $10, $08, $00, $00, $00, $00, $00   ; $60 
        .byte $00, $00, $38, $04, $3C, $44, $3C, $00   ; $61 a
        .byte $40, $40, $78, $44, $44, $44, $78, $00   ; $62 b
        .byte $00, $00, $3C, $40, $40, $40, $3C, $00   ; $63 c
        .byte $04, $04, $3C, $44, $44, $44, $3C, $00   ; $64 d
        .byte $00, $00, $38, $44, $7C, $40, $3C, $00   ; $65 e
        .byte $18, $24, $20, $70, $20, $20, $20, $00   ; $66 f
        .byte $00, $38, $44, $44, $3C, $04, $38, $00   ; $67 g
        .byte $40, $40, $78, $44, $44, $44, $44, $00   ; $68 h
        .byte $10, $00, $30, $10, $10, $10, $38, $00   ; $69 i
        .byte $08, $00, $18, $08, $08, $48, $30, $00   ; $6A j
        .byte $40, $40, $44, $48, $70, $48, $44, $00   ; $6B k
        .byte $30, $10, $10, $10, $10, $10, $38, $00   ; $6C l
        .byte $00, $00, $68, $54, $54, $54, $54, $00   ; $6D m
        .byte $00, $00, $78, $44, $44, $44, $44, $00   ; $6E n
        .byte $00, $00, $38, $44, $44, $44, $38, $00   ; $6F o
        .byte $00, $78, $44, $44, $78, $40, $40, $00   ; $70 p
        .byte $00, $3C, $44, $44, $3C, $04, $04, $00   ; $71 q
        .byte $00, $00, $5C, $60, $40, $40, $40, $00   ; $72 r
        .byte $00, $00, $3C, $40, $38, $04, $78, $00   ; $73 s
        .byte $20, $20, $70, $20, $20, $24, $18, $00   ; $74 t
        .byte $00, $00, $44, $44, $44, $4C, $34, $00   ; $75 u
        .byte $00, $00, $44, $44, $44, $28, $10, $00   ; $76 v
        .byte $00, $00, $44, $44, $54, $54, $28, $00   ; $77 w
        .byte $00, $00, $44, $28, $10, $28, $44, $00   ; $78 x
        .byte $00, $44, $44, $44, $3C, $04, $38, $00   ; $79 y
        .byte $00, $00, $7C, $08, $10, $20, $7C, $00   ; $7A z
        .byte $0C, $10, $10, $60, $10, $10, $0C, $00   ; $7B 
        .byte $10, $10, $10, $10, $10, $10, $10, $00   ; $7C 
        .byte $60, $10, $10, $0C, $10, $10, $60, $00   ; $7D 
        .byte $34, $48, $00, $00, $00, $00, $00, $00   ; $7E 
tx_t3:                          ; (320: 4 bytes a font byte)
        .byte $00, $00, $00, $00
        .byte $00, $00, $00, $0F
        .byte $00, $00, $00, $F0
        .byte $00, $00, $00, $FF
        .byte $00, $00, $0F, $00
        .byte $00, $00, $0F, $0F
        .byte $00, $00, $0F, $F0
        .byte $00, $00, $0F, $FF
        .byte $00, $00, $F0, $00
        .byte $00, $00, $F0, $0F
        .byte $00, $00, $F0, $F0
        .byte $00, $00, $F0, $FF
        .byte $00, $00, $FF, $00
        .byte $00, $00, $FF, $0F
        .byte $00, $00, $FF, $F0
        .byte $00, $00, $FF, $FF
        .byte $00, $0F, $00, $00
        .byte $00, $0F, $00, $0F
        .byte $00, $0F, $00, $F0
        .byte $00, $0F, $00, $FF
        .byte $00, $0F, $0F, $00
        .byte $00, $0F, $0F, $0F
        .byte $00, $0F, $0F, $F0
        .byte $00, $0F, $0F, $FF
        .byte $00, $0F, $F0, $00
        .byte $00, $0F, $F0, $0F
        .byte $00, $0F, $F0, $F0
        .byte $00, $0F, $F0, $FF
        .byte $00, $0F, $FF, $00
        .byte $00, $0F, $FF, $0F
        .byte $00, $0F, $FF, $F0
        .byte $00, $0F, $FF, $FF
        .byte $00, $F0, $00, $00
        .byte $00, $F0, $00, $0F
        .byte $00, $F0, $00, $F0
        .byte $00, $F0, $00, $FF
        .byte $00, $F0, $0F, $00
        .byte $00, $F0, $0F, $0F
        .byte $00, $F0, $0F, $F0
        .byte $00, $F0, $0F, $FF
        .byte $00, $F0, $F0, $00
        .byte $00, $F0, $F0, $0F
        .byte $00, $F0, $F0, $F0
        .byte $00, $F0, $F0, $FF
        .byte $00, $F0, $FF, $00
        .byte $00, $F0, $FF, $0F
        .byte $00, $F0, $FF, $F0
        .byte $00, $F0, $FF, $FF
        .byte $00, $FF, $00, $00
        .byte $00, $FF, $00, $0F
        .byte $00, $FF, $00, $F0
        .byte $00, $FF, $00, $FF
        .byte $00, $FF, $0F, $00
        .byte $00, $FF, $0F, $0F
        .byte $00, $FF, $0F, $F0
        .byte $00, $FF, $0F, $FF
        .byte $00, $FF, $F0, $00
        .byte $00, $FF, $F0, $0F
        .byte $00, $FF, $F0, $F0
        .byte $00, $FF, $F0, $FF
        .byte $00, $FF, $FF, $00
        .byte $00, $FF, $FF, $0F
        .byte $00, $FF, $FF, $F0
        .byte $00, $FF, $FF, $FF
        .byte $0F, $00, $00, $00
        .byte $0F, $00, $00, $0F
        .byte $0F, $00, $00, $F0
        .byte $0F, $00, $00, $FF
        .byte $0F, $00, $0F, $00
        .byte $0F, $00, $0F, $0F
        .byte $0F, $00, $0F, $F0
        .byte $0F, $00, $0F, $FF
        .byte $0F, $00, $F0, $00
        .byte $0F, $00, $F0, $0F
        .byte $0F, $00, $F0, $F0
        .byte $0F, $00, $F0, $FF
        .byte $0F, $00, $FF, $00
        .byte $0F, $00, $FF, $0F
        .byte $0F, $00, $FF, $F0
        .byte $0F, $00, $FF, $FF
        .byte $0F, $0F, $00, $00
        .byte $0F, $0F, $00, $0F
        .byte $0F, $0F, $00, $F0
        .byte $0F, $0F, $00, $FF
        .byte $0F, $0F, $0F, $00
        .byte $0F, $0F, $0F, $0F
        .byte $0F, $0F, $0F, $F0
        .byte $0F, $0F, $0F, $FF
        .byte $0F, $0F, $F0, $00
        .byte $0F, $0F, $F0, $0F
        .byte $0F, $0F, $F0, $F0
        .byte $0F, $0F, $F0, $FF
        .byte $0F, $0F, $FF, $00
        .byte $0F, $0F, $FF, $0F
        .byte $0F, $0F, $FF, $F0
        .byte $0F, $0F, $FF, $FF
        .byte $0F, $F0, $00, $00
        .byte $0F, $F0, $00, $0F
        .byte $0F, $F0, $00, $F0
        .byte $0F, $F0, $00, $FF
        .byte $0F, $F0, $0F, $00
        .byte $0F, $F0, $0F, $0F
        .byte $0F, $F0, $0F, $F0
        .byte $0F, $F0, $0F, $FF
        .byte $0F, $F0, $F0, $00
        .byte $0F, $F0, $F0, $0F
        .byte $0F, $F0, $F0, $F0
        .byte $0F, $F0, $F0, $FF
        .byte $0F, $F0, $FF, $00
        .byte $0F, $F0, $FF, $0F
        .byte $0F, $F0, $FF, $F0
        .byte $0F, $F0, $FF, $FF
        .byte $0F, $FF, $00, $00
        .byte $0F, $FF, $00, $0F
        .byte $0F, $FF, $00, $F0
        .byte $0F, $FF, $00, $FF
        .byte $0F, $FF, $0F, $00
        .byte $0F, $FF, $0F, $0F
        .byte $0F, $FF, $0F, $F0
        .byte $0F, $FF, $0F, $FF
        .byte $0F, $FF, $F0, $00
        .byte $0F, $FF, $F0, $0F
        .byte $0F, $FF, $F0, $F0
        .byte $0F, $FF, $F0, $FF
        .byte $0F, $FF, $FF, $00
        .byte $0F, $FF, $FF, $0F
        .byte $0F, $FF, $FF, $F0
        .byte $0F, $FF, $FF, $FF
        .byte $F0, $00, $00, $00
        .byte $F0, $00, $00, $0F
        .byte $F0, $00, $00, $F0
        .byte $F0, $00, $00, $FF
        .byte $F0, $00, $0F, $00
        .byte $F0, $00, $0F, $0F
        .byte $F0, $00, $0F, $F0
        .byte $F0, $00, $0F, $FF
        .byte $F0, $00, $F0, $00
        .byte $F0, $00, $F0, $0F
        .byte $F0, $00, $F0, $F0
        .byte $F0, $00, $F0, $FF
        .byte $F0, $00, $FF, $00
        .byte $F0, $00, $FF, $0F
        .byte $F0, $00, $FF, $F0
        .byte $F0, $00, $FF, $FF
        .byte $F0, $0F, $00, $00
        .byte $F0, $0F, $00, $0F
        .byte $F0, $0F, $00, $F0
        .byte $F0, $0F, $00, $FF
        .byte $F0, $0F, $0F, $00
        .byte $F0, $0F, $0F, $0F
        .byte $F0, $0F, $0F, $F0
        .byte $F0, $0F, $0F, $FF
        .byte $F0, $0F, $F0, $00
        .byte $F0, $0F, $F0, $0F
        .byte $F0, $0F, $F0, $F0
        .byte $F0, $0F, $F0, $FF
        .byte $F0, $0F, $FF, $00
        .byte $F0, $0F, $FF, $0F
        .byte $F0, $0F, $FF, $F0
        .byte $F0, $0F, $FF, $FF
        .byte $F0, $F0, $00, $00
        .byte $F0, $F0, $00, $0F
        .byte $F0, $F0, $00, $F0
        .byte $F0, $F0, $00, $FF
        .byte $F0, $F0, $0F, $00
        .byte $F0, $F0, $0F, $0F
        .byte $F0, $F0, $0F, $F0
        .byte $F0, $F0, $0F, $FF
        .byte $F0, $F0, $F0, $00
        .byte $F0, $F0, $F0, $0F
        .byte $F0, $F0, $F0, $F0
        .byte $F0, $F0, $F0, $FF
        .byte $F0, $F0, $FF, $00
        .byte $F0, $F0, $FF, $0F
        .byte $F0, $F0, $FF, $F0
        .byte $F0, $F0, $FF, $FF
        .byte $F0, $FF, $00, $00
        .byte $F0, $FF, $00, $0F
        .byte $F0, $FF, $00, $F0
        .byte $F0, $FF, $00, $FF
        .byte $F0, $FF, $0F, $00
        .byte $F0, $FF, $0F, $0F
        .byte $F0, $FF, $0F, $F0
        .byte $F0, $FF, $0F, $FF
        .byte $F0, $FF, $F0, $00
        .byte $F0, $FF, $F0, $0F
        .byte $F0, $FF, $F0, $F0
        .byte $F0, $FF, $F0, $FF
        .byte $F0, $FF, $FF, $00
        .byte $F0, $FF, $FF, $0F
        .byte $F0, $FF, $FF, $F0
        .byte $F0, $FF, $FF, $FF
        .byte $FF, $00, $00, $00
        .byte $FF, $00, $00, $0F
        .byte $FF, $00, $00, $F0
        .byte $FF, $00, $00, $FF
        .byte $FF, $00, $0F, $00
        .byte $FF, $00, $0F, $0F
        .byte $FF, $00, $0F, $F0
        .byte $FF, $00, $0F, $FF
        .byte $FF, $00, $F0, $00
        .byte $FF, $00, $F0, $0F
        .byte $FF, $00, $F0, $F0
        .byte $FF, $00, $F0, $FF
        .byte $FF, $00, $FF, $00
        .byte $FF, $00, $FF, $0F
        .byte $FF, $00, $FF, $F0
        .byte $FF, $00, $FF, $FF
        .byte $FF, $0F, $00, $00
        .byte $FF, $0F, $00, $0F
        .byte $FF, $0F, $00, $F0
        .byte $FF, $0F, $00, $FF
        .byte $FF, $0F, $0F, $00
        .byte $FF, $0F, $0F, $0F
        .byte $FF, $0F, $0F, $F0
        .byte $FF, $0F, $0F, $FF
        .byte $FF, $0F, $F0, $00
        .byte $FF, $0F, $F0, $0F
        .byte $FF, $0F, $F0, $F0
        .byte $FF, $0F, $F0, $FF
        .byte $FF, $0F, $FF, $00
        .byte $FF, $0F, $FF, $0F
        .byte $FF, $0F, $FF, $F0
        .byte $FF, $0F, $FF, $FF
        .byte $FF, $F0, $00, $00
        .byte $FF, $F0, $00, $0F
        .byte $FF, $F0, $00, $F0
        .byte $FF, $F0, $00, $FF
        .byte $FF, $F0, $0F, $00
        .byte $FF, $F0, $0F, $0F
        .byte $FF, $F0, $0F, $F0
        .byte $FF, $F0, $0F, $FF
        .byte $FF, $F0, $F0, $00
        .byte $FF, $F0, $F0, $0F
        .byte $FF, $F0, $F0, $F0
        .byte $FF, $F0, $F0, $FF
        .byte $FF, $F0, $FF, $00
        .byte $FF, $F0, $FF, $0F
        .byte $FF, $F0, $FF, $F0
        .byte $FF, $F0, $FF, $FF
        .byte $FF, $FF, $00, $00
        .byte $FF, $FF, $00, $0F
        .byte $FF, $FF, $00, $F0
        .byte $FF, $FF, $00, $FF
        .byte $FF, $FF, $0F, $00
        .byte $FF, $FF, $0F, $0F
        .byte $FF, $FF, $0F, $F0
        .byte $FF, $FF, $0F, $FF
        .byte $FF, $FF, $F0, $00
        .byte $FF, $FF, $F0, $0F
        .byte $FF, $FF, $F0, $F0
        .byte $FF, $FF, $F0, $FF
        .byte $FF, $FF, $FF, $00
        .byte $FF, $FF, $FF, $0F
        .byte $FF, $FF, $FF, $F0
        .byte $FF, $FF, $FF, $FF
tx_t6:                          ; (640: 2 bytes a font byte)
        .byte $00, $00, $00, $03, $00, $0C, $00, $0F
        .byte $00, $30, $00, $33, $00, $3C, $00, $3F
        .byte $00, $C0, $00, $C3, $00, $CC, $00, $CF
        .byte $00, $F0, $00, $F3, $00, $FC, $00, $FF
        .byte $03, $00, $03, $03, $03, $0C, $03, $0F
        .byte $03, $30, $03, $33, $03, $3C, $03, $3F
        .byte $03, $C0, $03, $C3, $03, $CC, $03, $CF
        .byte $03, $F0, $03, $F3, $03, $FC, $03, $FF
        .byte $0C, $00, $0C, $03, $0C, $0C, $0C, $0F
        .byte $0C, $30, $0C, $33, $0C, $3C, $0C, $3F
        .byte $0C, $C0, $0C, $C3, $0C, $CC, $0C, $CF
        .byte $0C, $F0, $0C, $F3, $0C, $FC, $0C, $FF
        .byte $0F, $00, $0F, $03, $0F, $0C, $0F, $0F
        .byte $0F, $30, $0F, $33, $0F, $3C, $0F, $3F
        .byte $0F, $C0, $0F, $C3, $0F, $CC, $0F, $CF
        .byte $0F, $F0, $0F, $F3, $0F, $FC, $0F, $FF
        .byte $30, $00, $30, $03, $30, $0C, $30, $0F
        .byte $30, $30, $30, $33, $30, $3C, $30, $3F
        .byte $30, $C0, $30, $C3, $30, $CC, $30, $CF
        .byte $30, $F0, $30, $F3, $30, $FC, $30, $FF
        .byte $33, $00, $33, $03, $33, $0C, $33, $0F
        .byte $33, $30, $33, $33, $33, $3C, $33, $3F
        .byte $33, $C0, $33, $C3, $33, $CC, $33, $CF
        .byte $33, $F0, $33, $F3, $33, $FC, $33, $FF
        .byte $3C, $00, $3C, $03, $3C, $0C, $3C, $0F
        .byte $3C, $30, $3C, $33, $3C, $3C, $3C, $3F
        .byte $3C, $C0, $3C, $C3, $3C, $CC, $3C, $CF
        .byte $3C, $F0, $3C, $F3, $3C, $FC, $3C, $FF
        .byte $3F, $00, $3F, $03, $3F, $0C, $3F, $0F
        .byte $3F, $30, $3F, $33, $3F, $3C, $3F, $3F
        .byte $3F, $C0, $3F, $C3, $3F, $CC, $3F, $CF
        .byte $3F, $F0, $3F, $F3, $3F, $FC, $3F, $FF
        .byte $C0, $00, $C0, $03, $C0, $0C, $C0, $0F
        .byte $C0, $30, $C0, $33, $C0, $3C, $C0, $3F
        .byte $C0, $C0, $C0, $C3, $C0, $CC, $C0, $CF
        .byte $C0, $F0, $C0, $F3, $C0, $FC, $C0, $FF
        .byte $C3, $00, $C3, $03, $C3, $0C, $C3, $0F
        .byte $C3, $30, $C3, $33, $C3, $3C, $C3, $3F
        .byte $C3, $C0, $C3, $C3, $C3, $CC, $C3, $CF
        .byte $C3, $F0, $C3, $F3, $C3, $FC, $C3, $FF
        .byte $CC, $00, $CC, $03, $CC, $0C, $CC, $0F
        .byte $CC, $30, $CC, $33, $CC, $3C, $CC, $3F
        .byte $CC, $C0, $CC, $C3, $CC, $CC, $CC, $CF
        .byte $CC, $F0, $CC, $F3, $CC, $FC, $CC, $FF
        .byte $CF, $00, $CF, $03, $CF, $0C, $CF, $0F
        .byte $CF, $30, $CF, $33, $CF, $3C, $CF, $3F
        .byte $CF, $C0, $CF, $C3, $CF, $CC, $CF, $CF
        .byte $CF, $F0, $CF, $F3, $CF, $FC, $CF, $FF
        .byte $F0, $00, $F0, $03, $F0, $0C, $F0, $0F
        .byte $F0, $30, $F0, $33, $F0, $3C, $F0, $3F
        .byte $F0, $C0, $F0, $C3, $F0, $CC, $F0, $CF
        .byte $F0, $F0, $F0, $F3, $F0, $FC, $F0, $FF
        .byte $F3, $00, $F3, $03, $F3, $0C, $F3, $0F
        .byte $F3, $30, $F3, $33, $F3, $3C, $F3, $3F
        .byte $F3, $C0, $F3, $C3, $F3, $CC, $F3, $CF
        .byte $F3, $F0, $F3, $F3, $F3, $FC, $F3, $FF
        .byte $FC, $00, $FC, $03, $FC, $0C, $FC, $0F
        .byte $FC, $30, $FC, $33, $FC, $3C, $FC, $3F
        .byte $FC, $C0, $FC, $C3, $FC, $CC, $FC, $CF
        .byte $FC, $F0, $FC, $F3, $FC, $FC, $FC, $FF
        .byte $FF, $00, $FF, $03, $FF, $0C, $FF, $0F
        .byte $FF, $30, $FF, $33, $FF, $3C, $FF, $3F
        .byte $FF, $C0, $FF, $C3, $FF, $CC, $FF, $CF
        .byte $FF, $F0, $FF, $F3, $FF, $FC, $FF, $FF
        .assert tx_t3 - tx_font8 = 95 * 8, "the built-in font: 95 glyphs of 8 rows"
