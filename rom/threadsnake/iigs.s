; =====================================================================
; The iigs module (T6b): the machine's own calls, flat functions in
; Applesoft's spirit. Bank $FF below $C100, after prodos.s; its routines
; run with DBR = $FF, entered from $FE's THUNKs (modules.s bi_text and the
; rest) through the LONG veneers here. The arguments are checked here,
; and the messages are here too (ef_*: ts_raise_ff_l reads them).
;
; Each native is a builtin named <text> (defs.s IG_N, objects.s ig_names), which no
; program can spell; the module's source binds each under its public
; name, so iigs.text is the builtin itself (no Python frame) and text
; alone is a NameError in __main__.
; =====================================================================

; The direct page the drawing uses (a native may clobber it: builtins.s),
; defined before any use so the assembler sizes them direct:
ig_x       = t1             ; the point, 16 bits signed
ig_y       = t1+2
ig_x1      = t3             ; the other end, or a span's last x
ig_y1      = t3+2
ig_cc      = t2             ; the colour
ig_fw      = t2+2           ; a span's byte, twice (a word)
ig_row     = p2             ; the point's line in $E1 (long)
ig_dx      = p0             ; Bresenham's
ig_dy      = p0+2
ig_sx      = p1
ig_sy      = p1+2
ig_err     = m1
ig_e2      = m1+2
ig_ylo     = m0             ; ig_ccheck's lines
ig_yhi     = m0+2
; mp: the colour as each place in a byte wants it: +0..+3 640's pixels
; 0-3 (c << 6, 4, 2, 0), +4 320's even pixel (c << 4), +5 its odd one,
; +6 a 320 byte of it (c * $11), +7 a 640 byte (c * $55).

        LONG igb_text_l, igb_text
        LONG ig_text_l, ig_text         ; ($FE's ig_textmode: the REPL's "back to text")
        LONG igb_shr_l, igb_shr
        LONG igb_palette_l, igb_palette
        LONG igb_scb_l, igb_scb
        LONG igb_clear_l, igb_clear
        LONG igb_plot_l, igb_plot
        LONG igb_pixel_l, igb_pixel
        LONG igb_line_l, igb_line
        LONG igb_rect_l, igb_rect
        LONG igb_fill_l, igb_fill
        LONG igb_hgr_l, igb_hgr
        LONG igb_hplot_l, igb_hplot
        LONG igb_hline_l, igb_hline
        LONG igb_mouse_l, igb_mouse
        LONG ig_poll_l, ig_poll
        LONG igb_tone_l, igb_tone
        LONG ig_tnoff_l, ig_tnoff       ; (repl.s ts_clear_native's)

; The module's source (prodos.s bm_tab entry 3), compiled as the driver's
; is: its <names> are names.
bm_iigs:
        .byte "text = <text>",10
        .byte "shr = <shr>",10
        .byte "palette = <palette>",10
        .byte "scb = <scb>",10
        .byte "clear = <clear>",10
        .byte "plot = <plot>",10
        .byte "pixel = <pixel>",10
        .byte "line = <line>",10
        .byte "rect = <rect>",10
        .byte "fill = <fill>",10
        .byte "hgr = <hgr>",10
        .byte "hplot = <hplot>",10
        .byte "hline = <hline>",10
        .byte "mouse = <mouse>",10
        .byte "tone = <tone>",10
        .byte 0

; Super hi-res memory, $E1 (long, always: DBR stays $FF).
IG_PIX     = $E12000        ; 200 lines of 160 bytes
IG_SCB     = $E19D00        ; a control byte per line: bit 7 640, bits 0-3 the palette
IG_PAL     = $E19E00        ; 16 palettes of 16 entries, $0RGB
IG_NEWV    = $00C029        ; NEWVIDEO: bit 7 SHR, bit 6 linear

; The default palettes: 320's is QuickDraw II's standard 320 palette; 640's
; repeats black, blue, orange, white in each column group, so a colour
; 0-3 is the same wherever it lands.
ig_p320: .word $0000, $0777, $0841, $072C, $000F, $0080, $0F70, $0D00
        .word $0FA9, $0FF0, $00E0, $04DF, $0DAF, $078F, $0CCC, $0FFF
ig_p640: .word $0000, $000F, $0F70, $0FFF, $0000, $000F, $0F70, $0FFF
        .word $0000, $000F, $0F70, $0FFF, $0000, $000F, $0F70, $0FFF

; ---- the natives' entries: their arguments, then the work ---------------
; Each is a builtin's routine (bi_args, bi_argc, err_name: the native), entered
; from its $FE THUNK through the LONG veneer above, DBR = $FF. It returns r0;
; an error leaves through ts_raise_ff_l (its message is $FF's: an ef_*;
; a long jump, it never comes back).

; The arguments at X's spec into ig_v by position: positional first, then a
; keyword (bi_kwok) named in the spec, else the default. An int is read off
; its cell here (n << 1 | 1); a bool or anything else goes to $FE's bi_int
; (its TypeError). Spec: .word n, required, 1 when it takes keywords (their
; list in ig_kwl, $FE's, set by the native, for kw_only; cleared after each
; use, so a native that sets none takes none), then per parameter IGP_SIZE
; bytes: its name (a name index; 0: positional only), its default, lo, hi (an int in lo .. hi-1;
; hi 0: a truth value, IG_CELL with its cell in ig_c, for the native to
; take; IGK_*: a coordinate), the ValueError's message (an ef_*, here).
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
IGP_NAME   = 0
IGP_DEF    = 2
IGP_LO     = 4
IGP_HI     = 6
IGP_MSG    = 8
IGP_SIZE   = 10
IGK_XYR    = $FFFE          ; IGP_HI: a coordinate, -4096 .. 4095 (line, rect, fill:
                            ; Bresenham's 2 * err reaches 3 * dx, in 16 bits)
IGK_XY     = $FFFE          ; (from here: coordinates)
IGK_ANY    = $FFFF          ; IGP_HI: a coordinate, any int (plot, pixel: off the
                            ; screen is ignored, or pixel's ValueError)
ig_args:
        txa
        sta f:ig_spec
        lda bi_argc             ; how many: at least, at most
        cmp a:2,x
        bcc @arity
        cmp a:0,x
        beq @n
        bcc @n
@arity: lda a:2,x               ; ($FE says it, in CPython's words)
        pha
        lda a:0,x
        tay
        plx
        jsl bi_nargs_l
@n:     lda f:bi_kwc
        beq @go
        lda f:ig_kwl            ; (the list: the native's, in $FE; none
        bne @kl                 ; set, so none taken: #24)
        lda #ig_kwnone & $FFFF
@kl:    tax
        lda #$0000              ; (used once: the next native sets its own)
        sta f:ig_kwl
        jsl kw_only_l
@go:    lda f:ig_spec
        clc
        adc #6
        sta f:ig_pr
        lda #$0000
        sta f:ig_i
@p:     lda f:ig_spec
        tax
        lda f:ig_i
        cmp a:0,x
        bne @one
        rts
@one:   lda f:bi_kwc            ; given by name?
        beq @pos
        lda f:ig_pr
        tax
        lda a:IGP_NAME,x
        beq @pos
        jsl kw_get_l
        bcc @pos
        lda f:ig_i
        cmp bi_argc
        bcs @conv
        lda f:ig_pr             ; and by position too
        tax
        lda a:IGP_NAME,x
        sta err_n
        ldx #ef_igmulti & $FFFF
        jml ts_raise_ff_l
@pos:   lda f:ig_i
        cmp bi_argc
        bcc @take
        lda f:ig_pr             ; neither: its default
        tax
        lda a:IGP_DEF,x
        brl @store
@take:  asl a
        asl a
        tay
        lda [bi_args],y
        sta t0
        iny
        iny
        lda [bi_args],y
        sta t0+2
@conv:  lda f:ig_pr
        tax
        lda a:IGP_HI,x
        bne @int
        brl @truth
@int:   lda t0                  ; m0 = the int: an int's cell, here
        lsr a
        bcs @tag
        jsl bi_int_l            ; (a bool; TypeError for the rest)
        bra @val
@tag:   lda t0+2                ; (n << 1 | 1, shifted back, signed)
        cmp #$8000
        ror a
        sta m0+2
        lda t0
        ror a
        sta m0
@val:   lda f:ig_pr
        tax
        lda a:IGP_HI,x
        cmp #IGK_XY
        bcs @xy
        lda m0+2                ; lo .. hi-1
        bne @range
        lda m0
        cmp a:IGP_LO,x
        bcc @range
        cmp a:IGP_HI,x
        bcs @range
        bra @store
@xy:    lda m0+2                ; a coordinate: as 16 bits signed (past
        beq @xpos               ; them: +-32767, off the screen either way)
        cmp #$FFFF
        bne @xsat
        lda m0
        bmi @xok
        lda #$8000
        bra @xok
@xpos:  lda m0
        bpl @xok
        lda #$7FFF
        bra @xok
@xsat:  lda #$7FFF              ; (the high word's sign decides)
        bit m0+2
        bpl @xok
        lda #$8000
@xok:   pha
        lda a:IGP_HI,x
        cmp #IGK_XYR
        bne @xin
        lda 1,s                 ; -4096 .. 4095 only
        clc
        adc #4096
        cmp #8192
        bcc @xin
        pla
        bra @range
@xin:   pla
        bra @store
@range: lda f:ig_pr
        tax
        lda a:IGP_MSG,x
        tax
        jml ts_raise_ff_l
@truth: lda t0                  ; a truth: the cell, for the native to take
        sta f:ig_c              ; (ts_truth can reach an instance's
        lda t0+2                ; __bool__: NOPL argument truth)
        sta f:ig_c+2
        lda #IG_CELL
@store: pha
        lda f:ig_i
        asl a
        tax
        pla
        sta f:ig_v,x
        lda f:ig_i
        inc a
        sta f:ig_i
        lda f:ig_pr
        clc
        adc #IGP_SIZE
        sta f:ig_pr
        brl @p

; r0 = None.
; Entry A16 I16; exit A16 I16.
ig_none:
        lda #C_NONE
        sta r0
        stz r0+2
        rts

; Carry set (a drawing's): its colour past 3 on a 640 line, ValueError.
; Else r0 = None.
ig_c4:  bcs @c4
        jmp ig_none
@c4:    ldx #ef_igc4 & $FFFF
        jml ts_raise_ff_l

; text(): back to 40-column text.
igb_text:
        lda bi_argc
        beq @ok
        ldx #0
        ldy #0
        jsl bi_nargs_l
@ok:    jsr ig_text
        jmp ig_none

; shr(mode=320, clear=True): super hi-res on.
igb_shr:
        lda #ig_kwshr & $FFFF   ; (its keywords: kw_only reads them in $FE)
        sta f:ig_kwl
        ldx #ig_sshr & $FFFF
        jsr ig_args
        lda f:ig_v+2            ; clear=, given: its truth ($FE's)
        cmp #IG_CELL
        bne @mode
        lda f:ig_c
        sta t0
        lda f:ig_c+2
        sta t0+2
        jsl ts_truth_l          ; (A: 0 or 1)
        sta f:ig_v+2
@mode:  lda f:ig_v
        cmp #320
        beq @ok
        cmp #640
        beq @ok
        ldx #ef_igmode & $FFFF
        jml ts_raise_ff_l
@ok:    jsr ig_shr
        jmp ig_none
ig_sshr: .word 2, 0, 1
        .word MT_FIRST+J_MODE, 320, 320, 641, ef_igmode & $FFFF
        .word MT_FIRST+J_CLEAR, 1, 0, 0, 0

; palette(n, i, rgb): palette n's entry i.
igb_palette:
        ldx #ig_spal & $FFFF
        jsr ig_args
        jsr ig_palette
        jmp ig_none
ig_spal: .word 3, 3, 0
        .word 0, 0, 0, 16, ef_igpal & $FFFF
        .word 0, 0, 0, 16, ef_igent & $FFFF
        .word 0, 0, 0, $1000, ef_igrgb & $FFFF

; scb(y, v): scan line y's control byte.
igb_scb:
        ldx #ig_sscb & $FFFF
        jsr ig_args
        jsr ig_scb
        jmp ig_none
ig_sscb: .word 2, 2, 0
        .word 0, 0, 0, 200, ef_igline & $FFFF
        .word 0, 0, 0, 256, ef_igbyte & $FFFF

; clear(c=0): every pixel to c, which every line's mode must hold (a 640
; line: 0-3), checked before a byte is written (mailbox #3, Root 1).
igb_clear:
        ldx #ig_sclr & $FFFF
        jsr ig_args
        jsr ig_clear
        jmp ig_c4
ig_sclr: .word 1, 0, 0
        .word 0, 0, 0, 16, ef_igc16 & $FFFF

; plot(x, y, c): one pixel; off the screen it does nothing. Three ints
; 0-32767, the colour 0-15, the common way, are read straight off their
; cells; anything else goes through ig_args.
igb_plot:
        lda bi_argc
        cmp #3
        bne @slow
        ldy #2
        lda [bi_args],y
        ldy #6
        ora [bi_args],y
        ldy #10
        ora [bi_args],y
        bne @slow
        ldy #8
        lda [bi_args],y
        lsr a
        bcc @slow
        cmp #16
        bcs @slow
        sta f:ig_v+4
        ldy #4
        lda [bi_args],y
        lsr a
        bcc @slow
        sta f:ig_v+2
        lda [bi_args]
        lsr a
        bcc @slow
        sta f:ig_v
        jsr ig_plot
        jmp ig_c4
@slow:  ldx #ig_splot & $FFFF
        jsr ig_args
        jsr ig_plot
        jmp ig_c4
ig_splot: .word 3, 3, 0
        .word 0, 0, 0, IGK_ANY, 0
        .word 0, 0, 0, IGK_ANY, 0
        .word 0, 0, 0, 16, ef_igc16 & $FFFF

; line(x0, y0, x1, y1, c), rect(...), fill(...): clipped to each line's
; mode; the colour checked against every line they touch first.
igb_line:
        ldx #ig_sbox & $FFFF
        jsr ig_args
        jsr ig_line
        jmp ig_c4
igb_rect:
        ldx #ig_sbox & $FFFF
        jsr ig_args
        jsr ig_rect
        jmp ig_c4
igb_fill:
        ldx #ig_sbox & $FFFF
        jsr ig_args
        jsr ig_fill
        jmp ig_c4
ig_sbox: .word 5, 5, 0
        .word 0, 0, 0, IGK_XYR, ef_igxy & $FFFF
        .word 0, 0, 0, IGK_XYR, ef_igxy & $FFFF
        .word 0, 0, 0, IGK_XYR, ef_igxy & $FFFF
        .word 0, 0, 0, IGK_XYR, ef_igxy & $FFFF
        .word 0, 0, 0, 16, ef_igc16 & $FFFF

; pixel(x, y): the colour there (an int); off the screen, ValueError.
igb_pixel:
        ldx #ig_spix & $FFFF
        jsr ig_args
        jsr ig_pixel
        bcs @off
        asl a                   ; (an int's cell: n << 1 | 1)
        ora #$0001
        sta r0
        stz r0+2
        rts
@off:   ldx #ef_igoff & $FFFF
        jml ts_raise_ff_l
ig_spix: .word 2, 2, 0
        .word 0, 0, 0, IGK_ANY, 0
        .word 0, 0, 0, IGK_ANY, 0

; ---- hi-res (U4): bank 0's page 1, $2000-$3FFF, shadowed to $E0 -------
; 280 x 192, 7 dots a byte (bit 0 the leftmost), bit 7 the byte's colour
; group; Applesoft's HCOLOR: 0 and 4 black, 3 and 7 white, 1 and 5 light
; odd columns only (green, orange), 2 and 6 even ones (violet, blue), 4-7
; with bit 7 set. Stack and heap are never there:
        .assert ts_stack < $2000 && HEAP_BANK > 0, "HGR page 1 ($00:2000-$3FFF) is the native stack's or the heap's"
IG_HGR     = $002000

; hgr(): full-screen hi-res, page 1, cleared to black; SHR off.
igb_hgr:
        lda bi_argc
        beq @ok
        ldx #0
        ldy #0
        jsl bi_nargs_l
@ok:    lda #$0000
        tax
@clr:   sta f:IG_HGR,x
        sta f:IG_HGR+2,x
        sta f:IG_HGR+4,x
        sta f:IG_HGR+6,x
        sta f:IG_HGR+8,x
        sta f:IG_HGR+10,x
        sta f:IG_HGR+12,x
        sta f:IG_HGR+14,x
        txa
        clc
        adc #16
        tax
        lda #$0000
        cpx #$2000
        bne @clr
        M8
        lda f:IG_NEWV
        and #$7F
        sta f:IG_NEWV
        sta f:$00C050           ; TXTCLR, MIXCLR, PAGE1, HIRES
        sta f:$00C052
        sta f:$00C054
        sta f:$00C057
        M16
        jmp ig_none

; hplot(x, y, c): one dot, Applesoft's HCOLOR c (0-7); off the screen is
; ignored.
igb_hplot:
        ldx #ig_shplot & $FFFF
        jsr ig_args
        lda f:ig_v
        sta ig_x
        lda f:ig_v+2
        sta ig_y
        lda f:ig_v+4
        sta ig_cc
        jsr ig_hput
        jmp ig_none
ig_shplot: .word 3, 3, 0
        .word 0, 0, 0, IGK_ANY, 0
        .word 0, 0, 0, IGK_ANY, 0
        .word 0, 0, 0, 8, ef_igc8 & $FFFF

; hline(x0, y0, x1, y1, c): Bresenham's, as line's, in HGR dots.
igb_hline:
        ldx #ig_shline & $FFFF
        jsr ig_args
        lda #$0001
        sta f:ig_hg
        jsr ig_args4
        jsr ig_bres
        lda #$0000
        sta f:ig_hg
        jmp ig_none
ig_shline: .word 5, 5, 0
        .word 0, 0, 0, IGK_XYR, ef_igxy & $FFFF
        .word 0, 0, 0, IGK_XYR, ef_igxy & $FFFF
        .word 0, 0, 0, IGK_XYR, ef_igxy & $FFFF
        .word 0, 0, 0, IGK_XYR, ef_igxy & $FFFF
        .word 0, 0, 0, 8, ef_igc8 & $FFFF

; The dot (ig_x, ig_y) in HCOLOR ig_cc, if it is on the screen.
; Entry A16 I16; exit A16 I16. A, X, ig_row, ig_fw, m0 clobbered.
ig_hput:
        lda ig_x
        cmp #280
        bcs @out
        lda ig_y
        cmp #192
        bcc @in
@out:   rts
@in:    lsr a                   ; the row: its group's (y >> 3) start,
        lsr a
        lsr a
        asl a
        tax
        lda ig_hrow,x
        sta ig_row
        lda ig_y                ; + (y & 7) * $400
        and #$0007
        xba
        asl a
        asl a
        clc
        adc ig_row
        sta ig_row
        ldx ig_x                ; + x / 7
        lda ig_div7,x
        and #$00FF
        sta ig_fw
        clc
        adc ig_row
        sta ig_row
        lda ig_fw               ; the bit: x - 7 * (x / 7)
        asl a
        asl a
        asl a
        sec
        sbc ig_fw
        eor #$FFFF
        sec
        adc ig_x
        tax
        lda ig_bit7,x
        and #$007F
        sta m0+2                ; m0+2: the dot's bit
        eor #$00FF
        and #$007F
        sta m0                  ; m0: the byte's other dots
        lda ig_cc               ; on? (0, 4 never; 3, 7 always; 1, 5 odd x;
        and #$0003              ; 2, 6 even x)
        beq @off
        cmp #$0003
        beq @on
        lsr a
        eor ig_x
        and #$0001
        bne @on
@off:   stz m0+2
@on:    lda ig_cc
        cmp #4
        bcc @lo
        lda m0+2
        ora #$0080
        sta m0+2
@lo:    ldx ig_row
        M8
        lda f:IG_HGR,x
        and m0
        ora m0+2
        sta f:IG_HGR,x
        M16
@x:     rts
ig_bit7: .byte 1, 2, 4, 8, 16, 32, 64
; Each group of 8 rows' start in the page: ((y >> 3) & 7) * $80 + (y >> 6) * $28.
ig_hrow: .word $0000, $0080, $0100, $0180, $0200, $0280, $0300, $0380, $0028, $00A8, $0128, $01A8, $0228, $02A8, $0328, $03A8, $0050, $00D0, $0150, $01D0, $0250, $02D0, $0350, $03D0
; x / 7 for x < 280.
ig_div7:
        .byte 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 2, 2, 2, 2, 2, 2
        .byte 2, 3, 3, 3, 3, 3, 3, 3, 4, 4, 4, 4, 4, 4, 4, 5, 5, 5, 5, 5
        .byte 5, 5, 6, 6, 6, 6, 6, 6, 6, 7, 7, 7, 7, 7, 7, 7, 8, 8, 8, 8
        .byte 8, 8, 8, 9, 9, 9, 9, 9, 9, 9, 10, 10, 10, 10, 10, 10, 10, 11, 11, 11
        .byte 11, 11, 11, 11, 12, 12, 12, 12, 12, 12, 12, 13, 13, 13, 13, 13, 13, 13, 14, 14
        .byte 14, 14, 14, 14, 14, 15, 15, 15, 15, 15, 15, 15, 16, 16, 16, 16, 16, 16, 16, 17
        .byte 17, 17, 17, 17, 17, 17, 18, 18, 18, 18, 18, 18, 18, 19, 19, 19, 19, 19, 19, 19
        .byte 20, 20, 20, 20, 20, 20, 20, 21, 21, 21, 21, 21, 21, 21, 22, 22, 22, 22, 22, 22
        .byte 22, 23, 23, 23, 23, 23, 23, 23, 24, 24, 24, 24, 24, 24, 24, 25, 25, 25, 25, 25
        .byte 25, 25, 26, 26, 26, 26, 26, 26, 26, 27, 27, 27, 27, 27, 27, 27, 28, 28, 28, 28
        .byte 28, 28, 28, 29, 29, 29, 29, 29, 29, 29, 30, 30, 30, 30, 30, 30, 30, 31, 31, 31
        .byte 31, 31, 31, 31, 32, 32, 32, 32, 32, 32, 32, 33, 33, 33, 33, 33, 33, 33, 34, 34
        .byte 34, 34, 34, 34, 34, 35, 35, 35, 35, 35, 35, 35, 36, 36, 36, 36, 36, 36, 36, 37
        .byte 37, 37, 37, 37, 37, 37, 38, 38, 38, 38, 38, 38, 38, 39, 39, 39, 39, 39, 39, 39

; ---- the mouse (U5): an SHR pointer (mailbox #3) --------------------------
; The ADB mouse's reports ($C027 bit 7: one waiting; $C024: its X byte,
; then its Y, each a 7-bit delta, the button down when the Y byte's bit 7
; is 0) move ig_mx, ig_my: y clamped to 0-199, then x to the width of the
; pointer's line (its SCB: 320 or 640), as Machine::guest_target measures.
; Outside SHR the deltas go and the button stays live: mouse() is the last
; SHR position. The slot-4 screen holes ($047C/$057C x, $04FC/$05FC y)
; follow it, where Pythia's mouse_to reads the pointer.

; vm_poll's (ig_tick): at a frame's first poll, drain the mouse.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered (nothing else: the
; poller's direct page is its own).
ig_poll:
        M8
        lda f:$00C019
        M16
        and #$0080
        cmp f:ig_mvbl
        beq @x
        sta f:ig_mvbl
        tax
        beq @x
        jmp ig_drain
@x:     rts

; Every report waiting, into the pointer.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
ig_drain:
        M8
        lda f:$00C027
        M16
        bit #$0080
        bne @rep
        rts
@rep:   bit #$0002              ; its Y byte next?
        bne @y
        M8
        lda f:$00C024           ; X: a delta
        M16
        jsr @sx
        sta f:ig_mdx
        bra ig_drain
@y:     M8
        lda f:$00C024           ; Y: a delta, and the button
        M16
        and #$00FF              ; (B, A's high byte, is stale after M8)
        tay
        lda #$0000
        cpy #$0080
        bcs @up
        inc a
@up:    sta f:ig_mb
        tya
        jsr @sx
        tay                     ; Y: dy
        lda f:IG_NEWV           ; outside SHR: the deltas go
        bit #$0080
        beq @next
        tya
        clc
        adc f:ig_my
        bpl @y0
        lda #$0000
@y0:    cmp #200
        bcc @y1
        lda #199
@y1:    sta f:ig_my
        tax
        lda f:IG_SCB,x
        and #$0080
        asl a                   ; ($100: 640's)
        ldy #319                ; Y: the width - 1
        bit #$0100
        beq @w
        ldy #639
@w:     tya
        sta f:ig_mw
        lda f:ig_mdx
        clc
        adc f:ig_mx
        bpl @x0
        lda #$0000
@x0:    cmp f:ig_mw
        bcc @x1
        beq @x1
        lda f:ig_mw
@x1:    sta f:ig_mx
        jsr ig_holes
@next:  lda #$0000
        sta f:ig_mdx
        brl ig_drain
@sx:    and #$007F              ; a 7-bit delta, signed
        bit #$0040
        beq @sp
        ora #$FF80
@sp:    rts

; The slot-4 screen holes: the pointer, where mouse_to looks.
; Entry A16 I16; exit A16 I16. A clobbered.
ig_holes:
        lda f:ig_mx
        M8
        sta f:$00047C
        xba
        sta f:$00057C
        M16
        lda f:ig_my
        M8
        sta f:$0004FC
        xba
        sta f:$0005FC
        M16
        rts

; mouse(): (x, y, down), the pointer in its line's mode's pixels.
igb_mouse:
        lda bi_argc
        beq @ok
        ldx #0
        ldy #0
        jsl bi_nargs_l
@ok:    jsr ig_drain
        lda #3
        jsl tp_new_l            ; p0: (x, y, down), immediates only
        ldy #8
        lda f:ig_mx
        asl a
        ora #$0001
        sta [p0],y
        ldy #10
        lda #$0000
        sta [p0],y
        ldy #12
        lda f:ig_my
        asl a
        ora #$0001
        sta [p0],y
        ldy #14
        lda #$0000
        sta [p0],y
        ldy #16
        lda #C_FALSE
        tax
        lda f:ig_mb
        beq @b
        ldx #C_TRUE
@b:     txa
        sta [p0],y
        ldy #18
        lda #$0000
        sta [p0],y
        lda p0
        sta r0
        lda p0+2
        sta r0+2
        rts

; ---- tone (U6): one DOC oscillator, the program waiting -----------------
; tone(hz, frames): a triangle wave (loaded into DOC RAM page 1 at every
; call: nothing persists), oscillator 0 of two (the DOC's sample rate
; 894,886 / 4 = 223,721 Hz), its frequency register F = hz * 131072 /
; 223721, as hz * 75 / 128 (0.013% off). It waits `frames` VBLs, through
; vm_poll between them, so Ctrl-C and KILL reach it; its halt is
; ts_clear_native's too (tn_on), so a raise from anywhere leaves silence.
IG_SCTL    = $00C03C        ; the sound GLU: control,
IG_SDATA   = $00C03D        ; data,
IG_SADRL   = $00C03E        ; address
IG_SADRH   = $00C03F

igb_tone:
        ldx #ig_stone & $FFFF
        jsr ig_args
        lda f:ig_v              ; F = hz * 75 / 128, rounded: (hz >> 7) *
        lsr a                   ; 75 + ((hz & 127) * 75 + 64) >> 7, each
        lsr a                   ; part in 16 bits (hz <= 10,000)
        lsr a
        lsr a
        lsr a
        lsr a
        lsr a
        jsr ig_x75
        sta ig_x
        lda f:ig_v
        and #$007F
        jsr ig_x75
        clc
        adc #64
        lsr a
        lsr a
        lsr a
        lsr a
        lsr a
        lsr a
        lsr a
        clc
        adc ig_x
        sta ig_x                ; ig_x: F
        M8
        lda #$6F                ; DOC RAM, auto-increment, volume 15
        sta f:IG_SCTL
        lda #$00
        sta f:IG_SADRL
        lda #$01                ; page 1 (Palimpsest's chime has page 0)
        sta f:IG_SADRH
        M16
        ldx #$0000
@w:     M8                      ; a triangle, never 0 (a 0 halts)
        txa                     ; (8 bits: N is the index's bit 7)
        bmi @dn
        asl a
        ora #$01
        bra @put
@dn:    .a8
        eor #$FF
        asl a
        ora #$01
@put:   sta f:IG_SDATA
        M16
        inx
        cpx #256
        bne @w
        M8
        lda #$0F                ; the registers, no auto-increment
        sta f:IG_SCTL
        M16
        lda #$E1                ; two oscillators
        ldx #$02
        jsr ig_docw
        lda #$80                ; osc 0: table page 1
        ldx #$01
        jsr ig_docw
        lda #$C0                ; 256 bytes, resolution 0
        ldx #$00
        jsr ig_docw
        lda #$40                ; its volume
        ldx #$C0
        jsr ig_docw
        lda ig_x                ; its frequency
        and #$00FF
        tax
        lda #$00
        jsr ig_docw
        lda ig_x
        xba
        and #$00FF
        tax
        lda #$20
        jsr ig_docw
        lda #$0001
        sta f:tn_on
        lda #$A0                ; run, free
        ldx #$00
        jsr ig_docw
        lda f:ig_v+2            ; wait that many VBLs
        sta f:tn_left
        M8
        lda f:$00C019
        M16
        and #$0080
        sta f:tn_vbl
@f:     jsl vm_poll_l           ; (Ctrl-C, KILL: a raise; ts_clear_native
        M8                      ; halts the oscillator)
        lda f:$00C019
        M16
        and #$0080
        cmp f:tn_vbl
        beq @f
        sta f:tn_vbl
        tax
        beq @f
        lda f:tn_left
        dec a
        sta f:tn_left
        bne @f
        jsr ig_tnoff
        jmp ig_none
ig_stone: .word 2, 2, 0
        .word 0, 0, 20, 10001, ef_ighz & $FFFF
        .word 0, 0, 1, 3601, ef_igframes & $FFFF

; A * 75, in 16 bits.
; Entry A16 I16; exit A16 I16. A clobbered (X kept).
ig_x75: sta ig_fw
        asl a                   ; * 2
        pha
        asl a
        asl a                   ; * 8
        pha
        asl a
        asl a
        asl a                   ; * 64
        clc
        adc 1,s
        adc 3,s
        adc ig_fw
        ply
        ply
        rts

; DOC register A <- X (A16 in, both low bytes).
; Entry A16 I16; exit A16 I16. A clobbered.
ig_docw:
        M8
        sta f:IG_SADRL
        txa
        sta f:IG_SDATA
        M16
        rts

; Halt tone's oscillator (osc 0), if it sounds.
; Entry A16 I16; exit A16 I16. A, X clobbered.
ig_tnoff:
        M8
        lda #$0F
        sta f:IG_SCTL
        M16
        lda #$A0
        ldx #$01
        jsr ig_docw
        lda #$0000
        sta f:tn_on
        rts

; Text on, as at boot: text()'s, and the REPL's (modules.s ig_textmode).
; Entry A16 I16; exit A16 I16. A clobbered.
ig_text:
        M8
        lda f:IG_NEWV
        and #$7F
        sta f:IG_NEWV
        sta f:$00C051           ; TXTSET, MIXCLR, PAGE1, LORES: as at boot
        sta f:$00C052           ; (U4: after hgr())
        sta f:$00C054
        sta f:$00C056
        M16
        rts

; shr(mode, clear): ig_v = the mode (320 or 640), then 1 to clear. A
; clear sets every SCB to palette 0 in the mode, palette 0 to the mode's
; defaults and every pixel to 0; otherwise only each SCB's bit 7 changes
; (mailbox #3, Root 2). Then SHR on.
; Entry A16 I16; exit A16 I16. A, X, m1 clobbered.
ig_shr:
        stz m1                  ; m1: bit 7 for the mode
        ldx #ig_p320 & $FFFF
        lda f:ig_v
        cmp #640
        bne @m
        lda #$0080
        sta m1
        ldx #ig_p640 & $FFFF
@m:     lda f:ig_v+2
        beq @keep
        stx m1+2                ; the palette
        M8
        ldx #$0000
        lda m1
@scb:   sta f:IG_SCB,x
        inx
        cpx #200
        bne @scb
        M16
        ldy #$0000
@pal:   lda (m1+2),y            ; (DBR $FF: the table is here)
        tyx
        sta f:IG_PAL,x
        iny
        iny
        cpy #32
        bne @pal
        lda #$0000
        tax
@px:    sta f:IG_PIX,x          ; (16 bytes a pass)
        sta f:IG_PIX+2,x
        sta f:IG_PIX+4,x
        sta f:IG_PIX+6,x
        sta f:IG_PIX+8,x
        sta f:IG_PIX+10,x
        sta f:IG_PIX+12,x
        sta f:IG_PIX+14,x
        txa
        clc
        adc #16
        tax
        lda #$0000
        cpx #32000
        bne @px
        bra @on
@keep:  M8
        ldx #$0000
@k:     lda f:IG_SCB,x
        and #$7F
        ora m1
        sta f:IG_SCB,x
        inx
        cpx #200
        bne @k
        M16
@on:    M8
        lda f:IG_NEWV
        ora #$C0
        sta f:IG_NEWV
        M16
        rts

; palette(n, i, rgb): ig_v = n, i, rgb.
; Entry A16 I16; exit A16 I16. A, X clobbered.
ig_palette:
        lda f:ig_v
        asl a
        asl a
        asl a
        asl a
        clc
        adc f:ig_v+2
        asl a
        tax
        lda f:ig_v+4
        sta f:IG_PAL,x
        rts

; scb(y, v): ig_v = y, v.
; Entry A16 I16; exit A16 I16. A, X clobbered.
ig_scb:
        lda f:ig_v
        tax
        lda f:ig_v+2
        M8
        sta f:IG_SCB,x
        M16
        rts

; clear(c): ig_v = c (0-15). Carry set, nothing written, when c > 3 and
; a line is in 640; else each line filled with c in its own mode.
; Entry A16 I16; exit A16 I16. A, X, Y, m1, mp clobbered.
ig_clear:
        lda f:ig_v
        cmp #4
        bcc @fits
        ldx #$0000              ; any 640 line?
@chk:   lda f:IG_SCB,x
        bit #$0080
        beq @n
        sec
        rts
@n:     inx
        cpx #200
        bne @chk
@fits:  lda f:ig_v              ; m1: 320's byte pair, m1+2 640's
        and #$0003
        tax
        lda ig_x640,x
        and #$00FF
        sta m1+2
        xba
        ora m1+2
        sta m1+2
        lda f:ig_v
        asl a
        asl a
        asl a
        asl a
        ora f:ig_v
        sta m1
        xba
        ora m1
        sta m1
        stz mp                  ; mp: the line
        ldx #$0000              ; X: where it starts
@line:  phx
        ldx mp
        lda f:IG_SCB,x
        plx
        bit #$0080
        beq @w320
        lda m1+2
        bra @w
@w320:  lda m1
@w:     ldy #10                 ; 160 bytes: 10 passes of 16
@b:     sta f:IG_PIX,x
        sta f:IG_PIX+2,x
        sta f:IG_PIX+4,x
        sta f:IG_PIX+6,x
        sta f:IG_PIX+8,x
        sta f:IG_PIX+10,x
        sta f:IG_PIX+12,x
        sta f:IG_PIX+14,x
        pha
        txa
        clc
        adc #16
        tax
        pla
        dey
        bne @b
        inc mp
        cpx #32000
        bne @line
        clc
        rts
ig_x640: .byte $00, $55, $AA, $FF  ; a 640 colour, in each of a byte's four pixels

; ---- drawing (U3): one rule, the mode at (x, y) is line y's SCB bit 7 ----
; A = the colour: ig_cc and mp's forms of it.
; Entry A16 I16; exit A16 I16. A clobbered.
ig_prep:
        sta ig_cc
        M8
        sta mp+5
        sta mp+3
        asl a
        asl a
        sta mp+2
        asl a
        asl a
        sta mp+1
        sta mp+4
        ora mp+5
        sta mp+6
        lda mp+1
        asl a
        asl a
        sta mp
        ora mp+1
        ora mp+2
        ora mp+3
        sta mp+7
        M16
        rts

; Carry set when the colour (ig_cc) is past 3 and a line from ig_ylo to
; ig_yhi (signed, ylo <= yhi; clipped to the screen here) is in 640.
; Entry A16 I16; exit A16 I16. A, X clobbered.
ig_ccheck:
        lda ig_cc
        cmp #4
        bcc @ok
        lda ig_yhi
        bmi @ok                 ; (all above the screen)
        cmp #200
        bcc @hi
        lda #199
        sta ig_yhi
@hi:    lda ig_ylo
        bpl @lo
        lda #$0000
@lo:    tax
@l:     txa
        cmp ig_yhi
        beq @one
        bcs @ok
@one:   lda f:IG_SCB,x
        bit #$0080
        bne @bad
        inx
        bra @l
@ok:    clc
        rts
@bad:   sec
        rts

; Plot (ig_x, ig_y) in ig_cc (ig_prep's forms), if it is on the screen.
; Entry A16 I16; exit A16 I16. A, X, Y, ig_row clobbered.
ig_put:
        lda ig_y
        cmp #200
        bcs @x                  ; (a negative y too)
        tax
        asl a                   ; ig_row: line y, 160 bytes a line
        asl a
        asl a
        asl a
        asl a
        pha
        asl a
        asl a
        clc
        adc 1,s
        adc #IG_PIX & $FFFF
        sta ig_row
        pla
        lda #^IG_PIX
        sta ig_row+2
        lda f:IG_SCB,x
        bit #$0080
        bne @w640
        lda ig_x
        cmp #320
        bcs @x
        lsr a
        tay
        M8
        bcs @odd
        lda [ig_row],y
        and #$0F
        ora mp+4
        sta [ig_row],y
        M16
        rts
@odd:   .a8                     ; (entered with M set: the bcs above)
        lda [ig_row],y
        and #$F0
        ora mp+5
        sta [ig_row],y
        M16
@x:     rts
@w640:  lda ig_x
        cmp #640
        bcs @x
        and #$0003
        tax
        lda ig_x
        lsr a
        lsr a
        tay
        M8
        lda [ig_row],y
        and ig_m640,x
        ora mp,x
        sta [ig_row],y
        M16
        rts
ig_m640: .byte $3F, $CF, $F3, $FC

; plot(x, y, c): ig_v = x, y, c. Carry set: a 640 line, c past 3.
; Entry A16 I16; exit A16 I16. A, X, Y, the drawing's direct page clobbered.
ig_plot:
        lda f:ig_v
        sta ig_x
        lda f:ig_v+2
        sta ig_y
        sta ig_ylo
        sta ig_yhi
        lda f:ig_v+4
        jsr ig_prep
        jsr ig_ccheck           ; (one rule, #25: a 640 line at y refuses
        bcs @x                  ; c past 3, whatever x is)
        jsr ig_put
        clc
@x:     rts

; pixel(x, y): A = the colour at (x, y); carry set, off the screen.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
ig_pixel:
        lda f:ig_v+2
        cmp #200
        bcs @off
        tax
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
        sta 1,s                 ; 1,s: the line's first byte (from IG_PIX)
        lda f:IG_SCB,x
        bit #$0080
        bne @w640
        lda f:ig_v
        cmp #320
        bcs @off1
        lsr a
        php
        clc
        adc 2,s                 ; (past the P just pushed)
        tax
        lda f:IG_PIX,x
        plp
        bcs @lo
        lsr a
        lsr a
        lsr a
        lsr a
@lo:    and #$000F
        bra @r
@w640:  lda f:ig_v
        cmp #640
        bcs @off1
        lsr a
        lsr a
        clc
        adc 1,s
        tax
        lda f:IG_PIX,x
        and #$00FF
        pha
        lda f:ig_v
        and #$0003
        eor #$0003              ; pixel 3 is the low bits: shift 2 * (3 - p)
        asl a
        tax
        pla
@sh:    dex
        bmi @m
        lsr a
        bra @sh
@m:     and #$0003
@r:     plx
        clc
        rts
@off1:  pla
@off:   sec
        rts

; line(x0, y0, x1, y1, c): ig_v = those. Bresenham's, both ends drawn,
; each point clipped to its own line (the Rust reference in rom.rs is
; the same steps). Carry set: refused (ig_ccheck), nothing drawn.
; Entry A16 I16; exit A16 I16. A, X, Y, the drawing's direct page clobbered.
ig_line:
        lda #$0000              ; (SHR's dots)
        sta f:ig_hg
        jsr ig_args4            ; (ig_x, ig_y, ig_x1, ig_y1; the colour; the lines)
        jsr ig_ccheck
        bcc ig_bres
        rts
; From ig_x, ig_y to ig_x1, ig_y1 in ig_cc: SHR's points, or HGR's (ig_hg).
ig_bres:
        ldx #$0001              ; dx = |x1 - x0|, sx
        lda ig_x1
        sec
        sbc ig_x
        bpl @dxp
        eor #$FFFF
        inc a
        ldx #$FFFF
@dxp:   sta ig_dx
        stx ig_sx
        ldx #$0001              ; dy = -|y1 - y0|, sy
        lda ig_y1
        sec
        sbc ig_y
        bmi @dyn
        eor #$FFFF
        inc a
        bra @dys
@dyn:   ldx #$FFFF
@dys:   sta ig_dy
        stx ig_sy
        lda ig_dx
        clc
        adc ig_dy
        sta ig_err
@step:  lda f:ig_hg              ; (HGR's line: its own dots, U4)
        bne @hdot
        jsr ig_put
        bra @at
@hdot:  jsr ig_hput
@at:    lda ig_x
        cmp ig_x1
        bne @more
        lda ig_y
        cmp ig_y1
        beq @done
@more:  lda ig_err
        asl a
        sta ig_e2
        sec                     ; e2 >= dy (signed)
        sbc ig_dy
        bvc @v1
        eor #$8000
@v1:    bmi @noy
        lda ig_err
        clc
        adc ig_dy
        sta ig_err
        lda ig_x
        clc
        adc ig_sx
        sta ig_x
@noy:   lda ig_dx               ; e2 <= dx (signed)
        sec
        sbc ig_e2
        bvc @v2
        eor #$8000
@v2:    bmi @step
        lda ig_err
        clc
        adc ig_dx
        sta ig_err
        lda ig_y
        clc
        adc ig_sy
        sta ig_y
        bra @step
@done:  clc
        rts

; ig_v's corners into ig_x, ig_y, ig_x1, ig_y1, the colour prepared, and
; ig_ylo .. ig_yhi the lines between y0 and y1.
; Entry A16 I16; exit A16 I16. A clobbered.
ig_args4:
        lda f:ig_v
        sta ig_x
        lda f:ig_v+2
        sta ig_y
        lda f:ig_v+4
        sta ig_x1
        lda f:ig_v+6
        sta ig_y1
        lda f:ig_v+8
        jsr ig_prep
        lda ig_y                ; (signed: both within -4096 .. 4095)
        cmp ig_y1
        bmi @lt
        lda ig_y1
        sta ig_ylo
        lda ig_y
        sta ig_yhi
        rts
@lt:    sta ig_ylo
        lda ig_y1
        sta ig_yhi
        rts

; The corners in order: ig_x <= ig_x1, ig_y <= ig_y1.
; Entry A16 I16; exit A16 I16. A, X clobbered.
ig_order:
        lda ig_x
        cmp ig_x1
        bmi @y
        ldx ig_x1
        sta ig_x1
        stx ig_x
@y:     lda ig_y
        cmp ig_y1
        bmi @x
        ldx ig_y1
        sta ig_y1
        stx ig_y
@x:     rts

; fill(x0, y0, x1, y1, c): every point between the corners, inclusive,
; clipped line by line. Carry set: refused, nothing drawn.
; Entry A16 I16; exit A16 I16. A, X, Y, the drawing's direct page clobbered.
ig_fill:
        jsr ig_args4
        jsr ig_ccheck
        bcc @go
        rts
@go:    jsr ig_order
        lda ig_x                ; (the span's own ends: mp is the colour)
        sta ig_dx
        lda ig_x1
        sta ig_sx
        lda ig_y
        bpl @y0
        lda #$0000
@y0:    sta ig_y
@row:   lda ig_y
        cmp #200
        bcs @done
        cmp ig_y1
        beq @one
        bpl @done
@one:   jsr ig_span             ; (ig_dx .. ig_sx in line ig_y)
        inc ig_y
        bra @row
@done:  clc
        rts

; rect(x0, y0, x1, y1, c): the outline, corners inclusive, clipped.
; Carry set: refused, nothing drawn.
; Entry A16 I16; exit A16 I16. A, X, Y, the drawing's direct page clobbered.
ig_rect:
        jsr ig_args4
        jsr ig_ccheck
        bcc @go
        rts
@go:    jsr ig_order
        lda ig_x
        sta ig_dx
        lda ig_x1
        sta ig_sx
        lda ig_y1               ; (the bottom, then the top: ig_y moves)
        sta ig_dy
        lda ig_y
        sta ig_err
        jsr ig_span             ; the top
        lda ig_dy
        sta ig_y
        jsr ig_span             ; the bottom
        lda ig_err              ; the sides, between
        sta ig_y
@side:  inc ig_y
        lda ig_y
        cmp ig_dy
        bpl @done
        lda ig_dx
        sta ig_x
        jsr ig_put
        lda ig_sx
        sta ig_x
        jsr ig_put
        bra @side
@done:  clc
        rts

; The span ig_dx .. ig_sx (ig_dx <= ig_sx) of line ig_y in ig_cc,
; clipped to the line's mode: its ragged ends a pixel at a time, the
; bytes between at once (ig_bytes). Nothing off the screen.
; Entry A16 I16; exit A16 I16. A, X, Y, ig_x, ig_x1, ig_sy, ig_e2, ig_fw,
; ig_row clobbered.
ig_span:
        lda ig_y
        cmp #200
        bcc @in
        rts
@in:    tax
        stz ig_sy               ; ig_sy: 0 the line is 320's, 1 640's
        lda #320
        sta ig_x1
        lda f:IG_SCB,x
        bit #$0080
        beq @w
        inc ig_sy
        asl ig_x1
@w:     lda ig_sx               ; last = min(sx, width - 1)
        cmp ig_x1
        bmi @last
        lda ig_x1
        dec a
@last:  sta ig_x1
        lda ig_dx               ; first = max(dx, 0)
        bpl @first
        lda #$0000
@first: sta ig_x
        cmp ig_x1
        beq @go
        bmi @go
        rts                     ; (none of it on the line)
@go:    lda ig_sy
        bne @l640
        lda ig_x                ; 320: an odd first pixel alone,
        lsr a
        bcc @e
        jsr ig_put
        inc ig_x
        lda ig_x
        cmp ig_x1
        beq @e
        bpl @x
@e:     lda ig_x1               ; and an even last one
        lsr a
        bcs @mid320
        lda ig_x
        pha
        lda ig_x1
        sta ig_x
        jsr ig_put
        pla
        sta ig_x
        dec ig_x1
        lda ig_x
        cmp ig_x1
        beq @mid320
        bpl @x
@mid320:
        lda mp+6
        bra @bytes
@l640:  lda ig_x                ; 640: pixels to a byte's first,
        bit #$0003
        beq @f4
        jsr ig_put
        inc ig_x
        lda ig_x
        cmp ig_x1
        beq @l640
        bmi @l640
        rts
@f4:    lda ig_x1               ; and back from a byte's last
        and #$0003
        cmp #$0003
        beq @mid640
        lda ig_x
        pha
        lda ig_x1
        sta ig_x
        jsr ig_put
        pla
        sta ig_x
        dec ig_x1
        lda ig_x
        cmp ig_x1
        beq @f4
        bmi @f4
@x:     rts
@mid640:
        lda mp+7
@bytes: and #$00FF              ; the byte, twice
        sta ig_fw
        xba
        ora ig_fw
        sta ig_fw
        lda ig_x1               ; Y: (last - first + 1) >> (1 + ig_sy)
        sec
        sbc ig_x
        inc a
        lsr a
        ldx ig_sy
        beq @c
        lsr a
@c:     tay
        lda ig_x                ; X: the line's start + first >> (1 + ig_sy)
        lsr a
        ldx ig_sy
        beq @f
        lsr a
@f:     sta ig_e2
        lda ig_y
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
        adc ig_e2
        tax
        pla
        jmp ig_bytes

; Y bytes of ig_fw from IG_PIX + X: a byte to a word's start, then words
; (eight a pass where it can), then a last byte.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
ig_bytes:
        cpy #$0000
        beq @x
        txa
        lsr a
        bcc @w8
        lda ig_fw
        M8
        sta f:IG_PIX,x
        M16
        inx
        dey
@w8:    cpy #16
        bcc @w2
        lda ig_fw
        sta f:IG_PIX,x
        sta f:IG_PIX+2,x
        sta f:IG_PIX+4,x
        sta f:IG_PIX+6,x
        sta f:IG_PIX+8,x
        sta f:IG_PIX+10,x
        sta f:IG_PIX+12,x
        sta f:IG_PIX+14,x
        txa
        clc
        adc #16
        tax
        tya
        sec
        sbc #16
        tay
        bra @w8
@w2:    cpy #2
        bcc @w1
        lda ig_fw
        sta f:IG_PIX,x
        inx
        inx
        dey
        dey
        bra @w2
@w1:    cpy #$0000
        beq @x
        lda ig_fw
        M8
        sta f:IG_PIX,x
        M16
@x:     rts

; The messages (U3b): read in $FF by ts_raise_ff_l (repl.s).
ef_igxy: .byte "ValueError: coordinate must be in range(-4096, 4096)",0
ef_igoff: .byte "ValueError: pixel is off the screen",0
ef_igmulti: .byte "TypeError: ",1,"() got multiple values for argument '",8,"'",0
ef_igmode: .byte "ValueError: mode must be 320 or 640",0
ef_igpal: .byte "ValueError: palette must be in range(0, 16)",0
ef_igent: .byte "ValueError: entry must be in range(0, 16)",0
ef_igrgb: .byte "ValueError: color must be in range(0, 0x1000)",0
ef_igline: .byte "ValueError: line must be in range(0, 200)",0
ef_igbyte: .byte "ValueError: byte must be in range(0, 256)",0
ef_igc16: .byte "ValueError: color must be in range(0, 16)",0
ef_igc4: .byte "ValueError: color must be in range(0, 4)",0
ef_igc8: .byte "ValueError: color must be in range(0, 8)",0
ef_ighz: .byte "ValueError: hz must be in range(20, 10001)",0
ef_igframes: .byte "ValueError: frames must be in range(1, 3601)",0

        .assert * <= $FFC100, "iigs.s runs into the slots' firmware space ($FF:C100, #3)"
