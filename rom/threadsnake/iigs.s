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
        LONG ig_frame_l, ig_frame       ; (vm_poll's, bridge.s's, pause.s's: one frame routine)
        LONG ig_gtickw_l, ig_gtickw     ; (ig_gtick_l's, once a frame has passed)
        LONG ig_gsync_l, ig_gsync
        LONG ig_gcross_l, ig_gcross     ; (FRAME_EDGE's, past its inline test: C5)
        LONG fr_latch_l, fr_latch       ; (vm.s vm_vbl's: the one frame latch, U9)
        LONG ig_hush_l, ig_hush         ; (where a program is over: every voice)
        LONG ig_vreset_l, ig_vreset     ; (ts_init's)
        LONG igb_tone_l, igb_tone
        LONG ig_tnoff_l, ig_tnoff       ; (repl.s ts_clear_native's)
        LONG igb_note_l, igb_note
        LONG igb_instr_l, igb_instr
        LONG igb_wavetab_l, igb_wavetab
        LONG igb_stop_l, igb_stop
        LONG igb_play_l, igb_play
        LONG igb_playing_l, igb_playing
        LONG igb_vbl_l, igb_vbl
        LONG igb_ticks_l, igb_ticks
        LONG ig_untrack_l, ig_untrack   ; (repl.s ts_repl's: >>> stops play()'s tracks)
        LONG ig_bell_l, ig_bell         ; (repl.s ts_putc's: $07 once the voices are set up)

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
        .byte "note = <note>",10
        .byte "instrument = <instrument>",10
        .byte "wavetable = <wavetable>",10
        .byte "stop = <stop>",10
        .byte "play = <play>",10
        .byte "playing = <playing>",10
        .byte "vbl = <vbl>",10
        .byte "ticks = <ticks>",10
        .byte "blit = <blit>",10
        .byte "copy = <copy>",10
        .byte "sprite = <sprite>",10
        .byte "draw = <draw>",10
        .byte "show3200 = <show3200>",10
        .byte "text_at = <text_at>",10
        .byte "font = <font>",10
        .byte "grab = <grab>",10
        .byte "events = <events>",10
        .byte "wait = <wait>",10
        .byte "clip = <clip>",10
        .byte "serial = <serial>",10
        .byte "key = <key>",10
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
; hi 0: a raw cell, its low word in ig_v and its high in ig_vh ($FFFF:
; not given, the default in ig_v), for the native to take; IGK_*: a
; coordinate), the ValueError's message (an ef_*, here).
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
IGK_CHZ    = $FFFD          ; IGP_HI: a pitch in hundredths of a Hz, 2,000 - 1,000,000
                            ; (lo 1: or 0, a rest), 32 bits (ig_v, ig_vh)
IGK_VOICE  = $FFFC          ; IGP_HI: a voice 0-7, or None: all ($FFFF in ig_v)
                            ; (stop, playing: #79)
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
@one:   lda f:ig_i              ; (a raw parameter not given: $FFFF)
        asl a
        tax
        lda #$FFFF
        sta f:ig_vh,x
        lda f:bi_kwc            ; given by name?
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
@int:   cmp #IGK_VOICE          ; a voice: None is all of them
        bne @int2
        lda t0
        cmp #C_NONE
        bne @int2
        lda t0+2
        bne @int2
        lda #$FFFF
        brl @store
@int2:  lda t0                  ; m0 = the int: an int's cell, here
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
        cmp #IGK_CHZ
        bne @nchz
        brl @chz
@nchz:  cmp #IGK_XY
        bcs @xy
        cmp #IGK_VOICE
        bne @lohi
        lda m0+2                ; a voice: 0 .. 7
        bne @range
        lda m0
        cmp #IG_VOICES
        bcs @range
        brl @store
@lohi:  lda m0+2                ; lo .. hi-1
        bne @range
        lda m0
        cmp a:IGP_LO,x
        bcc @range
        cmp a:IGP_HI,x
        bcs @range
        brl @store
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
@chz:   lda m0                  ; a pitch, centi-hertz: 2,000 - 1,000,000
        ora m0+2                ; (0 a rest, where lo says so), 32 bits:
        bne @cz                 ; its low word in ig_v, its high in ig_vh
        lda a:IGP_LO,x
        beq @crange
        bra @cok
@cz:    lda m0+2
        bmi @crange
        cmp #$000F              ; <= 1,000,000 ($000F4240)
        bcc @clo
        bne @crange
        lda m0
        cmp #$4241
        bcs @crange
        bra @cok
@clo:   cmp #$0000              ; >= 2,000 ($07D0)
        bne @cok
        lda m0
        cmp #2000
        bcc @crange
@cok:   lda f:ig_i
        asl a
        tax
        lda m0+2
        sta f:ig_vh,x
        lda m0
        brl @store
@crange: brl @range
@truth: lda f:ig_i              ; a raw cell, for the native to take
        asl a                   ; (a truth: ts_truth can reach an
        tax                     ; instance's __bool__, NOPL argument
        lda t0+2                ; truth; a str, a list): its low word in
        sta f:ig_vh,x           ; ig_v, its high in ig_vh
        lda t0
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
        lda f:ig_vh+2           ; clear=, given: its truth ($FE's)
        cmp #$FFFF
        beq @mode
        sta t0+2
        lda f:ig_v+2
        sta t0
        jsl ts_truth_l          ; (A: 0 or 1)
        sta f:ig_v+2
@mode:  lda f:ig_v
        cmp #320
        beq @ok
        cmp #640
        beq @ok
        ldx #ef_igmode & $FFFF
        jml ts_raise_ff_l
@ok:    jsr ig_dsync            ; (after clear='s truth: one with its own
        jsr ig_shr              ; __bool__ raises the NOPL SystemError, #75, #96)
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
        jsr ig_dsync            ; (the counter clock's sync: #69, #75)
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
        tax                     ; (the colour; x and y straight to the
        ldy #4                  ; drawing's own: U1-C1)
        lda [bi_args],y
        lsr a
        bcc @slow
        sta ig_y
        lda [bi_args]
        lsr a
        bcc @slow
        sta ig_x
        txa
        jsr ig_plotc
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
        jsr ig_dsync            ; (the counter clock's sync: #69, #75)
        jsr ig_box
        jsr ig_line
        jmp ig_c4
igb_rect:
        jsr ig_dsync            ; (the counter clock's sync: #69, #75)
        jsr ig_box
        jsr ig_rect
        jmp ig_c4
igb_fill:
        jsr ig_dsync            ; (the counter clock's sync: #69, #75)
        jsr ig_box
        jsr ig_fill
        jmp ig_c4

; line's, rect's and fill's arguments into ig_v. Five ints, the corners
; 0-4095 and the colour 0-15, no keywords, the common way, are read
; straight off their cells, as plot's (threadsnake-graphics U1-C1);
; anything else goes through ig_args (its conversions and errors).
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
ig_box:
        lda bi_argc
        cmp #5
        bne @slow
        lda f:bi_kwc
        bne @slow
        ldy #2                  ; (every high word 0: a small int, or 0)
        lda [bi_args],y
        ldy #6
        ora [bi_args],y
        ldy #10
        ora [bi_args],y
        ldy #14
        ora [bi_args],y
        ldy #18
        ora [bi_args],y
        bne @slow
        ldy #16
        lda [bi_args],y
        lsr a
        bcc @slow
        cmp #16
        bcs @slow
        sta f:ig_v+8
        ldy #12
        lda [bi_args],y
        lsr a
        bcc @slow
        cmp #4096
        bcs @slow
        sta f:ig_v+6
        ldy #8
        lda [bi_args],y
        lsr a
        bcc @slow
        cmp #4096
        bcs @slow
        sta f:ig_v+4
        ldy #4
        lda [bi_args],y
        lsr a
        bcc @slow
        cmp #4096
        bcs @slow
        sta f:ig_v+2
        lda [bi_args]
        lsr a
        bcc @slow
        cmp #4096
        bcs @slow
        sta f:ig_v
        rts
@slow:  lda err_name            ; rect's xor= (modules.s xr_args): taken off,
        cmp #BI_RECT+KW_N       ; then its five as ever
        bne @s
        jsl xr_args_l
        bcs @s
        jmp ig_box
@s:     ldx #ig_sbox & $FFFF
        jmp ig_args
ig_sbox: .word 5, 5, 0
        .word 0, 0, 0, IGK_XYR, ef_igxy & $FFFF
        .word 0, 0, 0, IGK_XYR, ef_igxy & $FFFF
        .word 0, 0, 0, IGK_XYR, ef_igxy & $FFFF
        .word 0, 0, 0, IGK_XYR, ef_igxy & $FFFF
        .word 0, 0, 0, 16, ef_igc16 & $FFFF

; vbl(): back as the beam enters the next vertical blank ($C019 rising,
; line 192), the edge counted on the way (the edge clock, ig_frame, at
; each sample: no counter-clock region here). Already in the blank, the
; next one. (threadsnake-graphics U6)
igb_vbl:
        lda bi_argc
        beq @in
        ldx #0
        ldy #0
        jsl bi_nargs_l
@in:    jsr ig_frame            ; in the blank now: wait for its end
        lda f:$00C019
        bit #$0080
        bne @in
@out:   jsr ig_frame            ; then for the next one's start
        lda f:$00C019
        bit #$0080
        beq @out
        jsr ig_frame
ig_vblx:                        ; (rom.rs: the beam where vbl() returns)
        jmp ig_none

; ticks(): the frames counted (60 a second, ig_fch:ig_fc), an int; a
; pending edge counted first. Only differences mean anything: it counts
; while iigs is imported, from whatever it was. (threadsnake-graphics U6)
igb_ticks:
        lda bi_argc
        beq @in
        ldx #0
        ldy #0
        jsl bi_nargs_l
@in:    jsr ig_frame
        lda f:ig_fch            ; (n << 1 | 1, 30 bits: years of frames)
        and #$3FFF
        sta r0+2
        lda f:ig_fc
        asl a
        rol r0+2
        ora #$0001
        sta r0
        rts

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
        jsr ig_dsync            ; (the counter clock's sync: #69, #75)
        lda bi_argc
        beq @ok
        ldx #0
        ldy #0
        jsl bi_nargs_l
@ok:
        lda #$0000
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
        and #$03FF              ; (a tick every 1,024 bytes, ~4,500
        bne @c0                 ; cycles: U1-C2)
        jsr ig_dtick
@c0:    lda #$0000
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
        jsr ig_dsync            ; (the counter clock's sync: #69, #75)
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

; ---- the frame routine (U6a, mailbox #38, #41, #42) ------------------------
; At each frame (the beam past line 192 since the last sample: ig_sample)
; it counts it (ig_fc), drains the mouse once iigs
; is imported, and ticks the voices once one has sounded: the enabled
; count rewritten (a bell or a poke can't keep the voices off past a
; frame) and every voice past its deadline halted (the watchdog). Its
; callers: vm_poll's exits, every long iigs loop (once a row or span),
; the >>> line input's KSW hooks (bridge.s), a pause's wait (pause.s).
; The contract, which its callers lean on:
; - it never raises (Ctrl-C and KILL stay in vm_poll);
; - it never touches the direct page (its state is bank $03's, long);
; - it keeps A, X, Y and the register widths (P saved);
; - it runs with DBR = $FF (jsr from $FF, or ig_frame_l);
; - it is never called inside a GLU load (tone's wave, wavetable's), whose
;   address registers it would move;
; - it is safe inside a collection (gc.s ticks it): it allocates nothing,
;   reads only a rooted track's payload (never a header or a mark bit; the
;   collector never moves an object), and may clear a voice's root, never
;   set one;
; - a nested call returns at once (ig_busy).
; Entry: any widths, DBR = $FF; exit: as entry.
ig_frame:
        php
        rep #$30
        .a16
        .i16
        pha
        jsr ig_sample
        pla
        plp
        rts

; One sample of the frame clock (graphics C5, reviewer #25, lead #26:
; one clock, where there were an edge clock and a counter clock). A frame
; has passed when a blank began since the last sample, whatever the gap:
; the Mega II latches each one in $C046 bit 3 until $C047 is written
; (fr_latch), so a blank that falls wholly between two samples is still
; counted (a level test of $C019 lost it: ticks() 7-15% low over long
; natives), and no native needs a sample on its way out. Accelerators U9:
; the latch, not the beam counter ($C02E: before U9 the crossing of line
; 192), since every $C02E read starts a ZipGS counter delay and the VM
; samples far more often than its 5 ms, so a Zip never ran Palimpsest
; fast. NOT-FROM-SCHEMATIC: that the Mega II latches the VBL with its
; interrupt off ($C041 = 0) is the emulator's ASIC model. FRAME_EDGE is
; this inline, but for ig_gcross.
; Entry A16 I16, DBR = $FF; exit A16 I16. A clobbered.
ig_sample:
; A VBL latched, or one another sampler (vm_vbl) counted since this clock
; last looked: a frame (one, however many: a frame's work runs once).
; Entry A16 I16, DBR = $FF; exit A16 I16. A clobbered.
ig_gcross:
        jsr fr_latch
        lda f:fr_n
        cmp f:ig_gvl
        beq @x
        lda f:fr_hold           ; a disk read's yield (vm_poll_io, U11): the
        bne @x                  ; frames are counted, the work waits
        lda f:fr_n              ; the frames since this clock's last, all
        sec                     ; in ticks() (U11: during a read they come
        sbc f:ig_gvl            ; several at a time); ig_fwork counts one
        dec a
        beq @one
        clc
        adc f:ig_fc
        sta f:ig_fc
        bcc @one
        lda f:ig_fch
        inc a
        sta f:ig_fch
@one:   lda f:fr_n
        sta f:ig_gvl
        jmp ig_gtickw
@x:     rts

; The one frame latch: if the Mega II latched a VBL ($C046 bit 3), clear it
; ($C047) and count it in fr_n. Every frame clock (ig_gcross, vm.s vm_vbl)
; reads fr_n after this, against its own last. (A disk read's yields
; count here too, U11: only the frame's work waits, ig_gcross.)
; Entry A16 I16; exit A16 I16. A clobbered.
fr_latch:
        sep #$20
        .a8
        lda f:$00C046
        and #$08
        beq @x
        sta f:$00C047           ; (any value clears it)
        rep #$20
        .a16
        lda f:fr_n
        inc a
        sta f:fr_n
        rts
@x:     rep #$20
        .a16
        rts

; A frame has passed: count it, drain the mouse, tick the voices.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
ig_fwork:
        lda f:ig_fc
        inc a
        sta f:ig_fc
        bne @lo                 ; (its high word: ticks()'s, U6)
        lda f:ig_fch
        inc a
        sta f:ig_fch
@lo:    jsl ev_poll_l           ; (iigs.events: a key, while capturing)
        lda f:ig_gcq            ; (a counter region's sample: the mouse waits)
        bne @nm
        lda f:ig_mon
        bit #IGM_MOUSE
        beq @nm
        jsr ig_drain
@nm:    lda f:ig_mon
        bit #IGM_MUSIC
        beq @x
        jsr ig_tickv
@x:     rts

; The counter ticks (gc.s FRAME_GC, ig_dtick), entered long from any
; bank: a sample of the one clock (ig_sample). It keeps every register.
; Entry: any widths; exit: as entry.
ig_gtick_l:
        php
        rep #$30
        .a16
        .i16
        pha
        phb
        phk
        plb
        jsr ig_sample
        plb
        pla
        plp
        rtl
; The collector's (FRAME_GC): the same, the mouse left in its queue.
ig_gtick_q_l:
        php
        rep #$30
        .a16
        .i16
        pha
        phb
        phk
        plb
        jsr ig_sample_q
        plb
        pla
        plp
        rtl
; ig_sample with ig_gcq set (a counter region's: no mouse drain).
; Entry A16 I16, DBR = $FF; exit A16 I16. A clobbered.
ig_sample_q:
        lda #$0001
        sta f:ig_gcq
        jsr ig_sample
        lda #$0000
        sta f:ig_gcq
        rts

; A frame passed (ig_gcross, which has set ig_gvl): ig_fwork, the frame
; routine's work. Busy-guarded. Entry: any widths, DBR =
; $FF; exit: as entry.
ig_gtickw:
        php
        rep #$30
        .a16
        .i16
        pha
        lda f:ig_busy
        beq @in
        pla
        plp
        rts
@in:    inc a
        sta f:ig_busy
        phx
        phy
        jsr ig_fwork
        ply
        plx
        lda #$0000
        sta f:ig_busy
        pla
        plp
        rts

; The start of a long loop's ticks (the collector's FRAME_ENTER, a
; drawing's ig_dsync): a sample, as any (one clock: kept for the lint's
; rule that a counter region begins with one).
; Entry A16 I16, DBR = $FF; exit A16 I16. A clobbered.
ig_gsync:
        jmp ig_sample_q

; A long drawing native's sync (its first instruction, before its
; arguments: they run no Python code) and its loops' tick (#69, #75):
; the vertical-counter clock, as the collector's FRAME_ENTER and FRAME_GC
; (defs.s), while iigs is in use (the mouse too: these ran ig_frame
; before). No exit sample is needed: the clock counts a crossing of line
; 192 since the last sample, so any gap under a frame is safe (C5).
; Samples well under a frame apart: line's and hline's
; 32 points, a row of fill, a side's two dots, a line of clear, 256 bytes
; of shr's or hgr's clear. Each keeps every register. Entry: any widths,
; DBR = $FF.
ig_dsync:
        php
        rep #$30
        pha
        lda f:ig_mon
        beq @x
        jsr ig_gsync
@x:     pla
        plp
        rts
ig_dtick:
        php
        rep #$30
        pha
        lda f:ig_mon
        beq @x
        jsl ig_gtick_l
@x:     pla
        plp
        rts

; A units of drawing work done (U1-C2): ig_tk counts them down from 31,
; and when they run out the clock is sampled (ig_dtick), as ig_bres does
; a point a unit. A unit is at most ~250 cycles of drawing (a point;
; a fill row is 2 + its width / 64, a rect's side row 2), so samples stay
; under ~8,000 cycles apart (#69). Entry A16 I16; exit A16 I16. A
; clobbered.
ig_work:
        eor #$FFFF
        sec
        adc f:ig_tk
        sta f:ig_tk
        bpl @x
        lda #31
        sta f:ig_tk
        jsr ig_dtick
@x:     rts


; The voices' tick: the enabled count, then each sounding voice past its
; deadline halted.
; Entry A16 I16; exit A16 I16. A, X clobbered.
ig_tickv:
        jsr ig_glureg
        lda #$E1
        ldx #IG_OSCS
        jsr ig_docw
        lda f:ig_bon            ; the bell, at its end
        beq @nb
        lda f:ig_bdl
        sec
        sbc f:ig_fc
        beq @be
        bpl @nb
@be:    jsr ig_bhalt
@nb:    ldx #(IG_VOICES-1)*2
@v:     lda f:vt_on,x           ; a track, or a note, at its deadline?
        bne @due
        lda f:vc_on,x
        beq @n
@due:   lda f:vc_dl,x           ; past it: now - deadline >= 0
        sec
        sbc f:ig_fc
        beq @at
        bpl @n
@at:    lda f:vt_on,x
        beq @halt
        jsr ig_vstep            ; a track's next note (or its end)
        bra @n
@halt:  jsr ig_vhalt            ; the watchdog
@n:     dex
        dex
        bpl @v
        lda f:ig_bon            ; nothing live (no bell, track or note):
        bne @x                  ; the collector stops ticking until note(),
        ldx #(IG_VOICES-1)*2    ; play() or the bell set it again (#77)
@l:     lda f:vt_on,x
        ora f:vc_on,x
        bne @x
        dex
        dex
        bpl @l
        lda f:ig_mon
        and #(IGM_MUSIC ^ $FFFF)
        sta f:ig_mon
@x:     rts

; Voice X / 2's track: its next note, from its deadline (so the tempo
; keeps, a slipped frame caught up); at its end, from the start again if
; it loops, else the track is over (its root cleared: never read again).
; Entry A16 I16 (the GLU at the registers); exit A16 I16. A, Y clobbered
; (X kept).
ig_vstep:
        lda f:vt_pos,x
        cmp f:vt_len,x
        bcc @note
        lda f:vt_loop,x
        bne @wrap
        jmp ig_vend
@wrap:  lda #$0000
        sta f:vt_pos,x
@note:  jsr ig_tpoint
        phx
        lda f:vt_pos,x
        inc a
        sta f:vt_pos,x
        lda f:ig_tp             ; (the offset in X, the bank in A)
        tax
        lda f:ig_tp+2
        jsr ig_rd16             ; A = F
        plx
        sta f:vc_f,x
        phx
        lda f:ig_tp
        clc
        adc #2
        tax
        lda f:ig_tp+2
        jsr ig_rd16             ; A = frames | resolution << 12
        plx
        pha
        and #$0FFF
        clc
        adc f:vc_dl,x
        sta f:vc_dl,x
        pla
        xba
        lsr a
        lsr a
        lsr a
        lsr a
        and #$0007
        sta f:vc_res,x
        lda f:vc_f,x            ; a rest: silent till its end
        bne @snd
        jmp ig_vhalt
@snd:   jmp ig_vset

; ig_tp = where voice X / 2's note vt_pos is: 4 bytes at +6 + pos * 4
; of its buffer (in bank $03, not the direct page, #41).
; Entry A16 I16; exit A16 I16. A clobbered (X kept).
ig_tpoint:
        phx
        lda f:vt_pos,x
        asl a
        asl a
        clc
        adc #6
        pha
        txa
        asl a
        tax
        pla
        clc
        adc f:vt_buf,x
        sta f:ig_tp             ; (within its bank: a buffer never crosses one)
        lda f:vt_buf+2,x
        sta f:ig_tp+2
        plx
        rts

; Voice X / 2's track, timed from play()'s entry (vc_dl = ig_t0): the
; notes already over by now (a collection inside play()'s copy, #76)
; skipped without sounding, so the track is where its music says, and
; tracks started one after another stay together. Leaves vt_pos at the
; note to sound now (or past the end of a track that is over).
; Entry A16 I16; exit A16 I16. A, Y clobbered (X kept).
ig_vskip:
@s:     lda f:vt_pos,x
        cmp f:vt_len,x
        bcc @in
        lda f:vt_loop,x
        beq @x                  ; (over: ig_vstep ends it)
        lda #$0000
        sta f:vt_pos,x
@in:    jsr ig_tpoint
        phx
        lda f:ig_tp
        clc
        adc #2
        tax
        lda f:ig_tp+2
        jsr ig_rd16             ; A = frames | resolution << 12
        plx
        and #$0FFF
        clc
        adc f:vc_dl,x           ; its end
        pha
        sec
        sbc f:ig_fc
        beq @skip               ; (ended by now: 0 frames left)
        bpl @keep
@skip:  pla
        sta f:vc_dl,x
        lda f:vt_pos,x
        inc a
        sta f:vt_pos,x
        bra @s
@keep:  pla
@x:     rts

; A = the word at bank A, offset X: a track buffer's, read through DBR
; set to its bank for one load, then put back (no direct page, #41).
; Entry A16 I16; exit A16 I16. A clobbered (X, Y kept).
ig_rd16:
        phb
        M8
        pha
        plb
        M16
        lda a:$0000,x
        plb
        rts

; Voice X / 2's track is over: silent, and its root cleared.
; Entry A16 I16 (the GLU at the registers); exit A16 I16. A clobbered (X kept).
ig_vend:
        lda #$0000
        sta f:vt_on,x
        phx
        txa
        asl a
        tax
        lda #$0000
        sta f:vt_buf,x
        sta f:vt_buf+2,x
        plx
        jmp ig_vhalt

; Every track over (the return to >>>, #40: notes play on to their
; deadlines; the tracks' voices silent).
; Entry A16 I16; exit A16 I16. A, X clobbered.
ig_untrack:
        lda f:ig_wload        ; (a track loaded the waves; none yet:
        beq @x                  ; the GLU is left alone, #96)
        jsr ig_glureg
        ldx #(IG_VOICES-1)*2
@v:     lda f:vt_on,x
        beq @n
        jsr ig_vend
@n:     dex
        dex
        bpl @v
@x:     rts

; The GLU at the DOC's registers, no auto-increment; its volume (the low
; nibble: Palimpsest's, or a program's poke) kept (#60).
; Entry A16 I16; exit A16 I16. A clobbered.
ig_glureg:
        M8
        lda f:IG_SCTL
        and #$0F
        sta f:IG_SCTL
        M16
        rts

; The GLU at DOC RAM, auto-incrementing; its volume kept. (Called in 8 or 16
; bits; it leaves A's width as it found it.)
; Exit: A clobbered.
ig_gluram:
        php
        M8
        lda f:IG_SCTL
        and #$0F
        ora #$60
        sta f:IG_SCTL
        plp
        rts
        .a16                    ; (the code after it: 16-bit A)

; Halt voice X / 2 (its oscillator, 2 + v), and mark it silent.
; Entry A16 I16 (the GLU at the registers); exit A16 I16. A clobbered (X kept).
ig_vhalt:
        txa
        lsr a
        clc
        adc #$A2
        phx
        ldx #$01
        jsr ig_docw
        plx
        lda #$0000
        sta f:vc_on,x
        rts

; The bell (print('\a') and every $07, once the voices are set up, #61):
; tone()'s oscillator 0 on page 0 (its triangle: Palimpsest's chime's or
; tone()'s), at 440.00 Hz (F 49,500 at resolution 6 under the shared
; count), for 12 frames as Palimpsest's own, not waited for: the watchdog
; (ig_tickv) ends it. The enabled count is left alone, so no voice drops.
; Entry A16 I16; exit A16 I16. A, X clobbered.
ig_bell:
        jsr ig_glureg
        lda #$80                ; osc 0: page 0
        ldx #$00
        jsr ig_docw
        lda #$C0                ; 256 bytes, resolution 6
        ldx #$06
        jsr ig_docw
        lda #$40
        ldx #$C0
        jsr ig_docw
        lda #$00                ; F = 49,500 = $C15C
        ldx #$5C
        jsr ig_docw
        lda #$20
        ldx #$C1
        jsr ig_docw
        lda #$A0                ; halt, then run: from the wave's start
        ldx #$01
        jsr ig_docw
        lda #$A0
        ldx #$00
        jsr ig_docw
        lda #$0001
        sta f:ig_bon
        lda f:ig_fc             ; (13 edges: 12 whole frames, however far
        clc                     ; into this one it starts)
        adc #13
        sta f:ig_bdl
        lda f:ig_mon
        ora #IGM_MUSIC
        sta f:ig_mon
        rts

; The bell ended: oscillator 0 halted.
; Entry A16 I16 (the GLU at the registers); exit A16 I16. A, X clobbered.
ig_bhalt:
        lda #$A0
        ldx #$01
        jsr ig_docw
        lda #$0000
        sta f:ig_bon
        rts

; Every voice silent and every track over (where a program is over: an
; uncaught error, Ctrl-C, KILL, monitor(), a reset; #38). Not tone's
; oscillator: that is ts_clear_native's.
; Entry A16 I16, DBR = $FF; exit A16 I16. A, X clobbered.
ig_hush:
        lda f:ig_wload          ; (no iigs sound yet: nothing to silence,
        bne @go                 ; and the GLU is left alone, #96)
        rts
@go:    jsr ig_glureg
        lda f:ig_bon            ; (the bell too)
        beq @nb
        jsr ig_bhalt
@nb:    ldx #(IG_VOICES-1)*2
@v:     jsr ig_vend
        dex
        dex
        bpl @v
        rts

; At ts_init: every voice silent and at its defaults (triangle, volume
; 192), no custom waves, the built-ins to be reloaded, nothing ticked.
; Entry A16 I16; exit A16 I16. A, X clobbered.
ig_vreset:
        jsr ig_hush
        ldx #(IG_VOICES-1)*2
@v:     lda #IG_PTRI
        sta f:vc_pg,x
        lda #192
        sta f:vc_vol,x
        lda #$0000
        sta f:ig_wn,x
        dex
        dex
        bpl @v
        lda #$0000
        sta f:ig_wload
        sta f:ig_mon
        sta f:ig_mx             ; (and the pointer: a reset forgets it, #45)
        sta f:ig_my
        sta f:ig_mb
        sta f:ig_mdx
        sta f:fr_hold           ; (and no disk read holds the frame clock)
        jsl cl_reset_l          ; (and no clip: iigs.clip)
        rts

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
        jml ev_btn_j            ; (iigs.events: the button's edge; back to ig_drain)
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
; tone(pitch, frames): pitch in hundredths of a Hz (#55); a triangle wave (loaded into DOC RAM page 0 at every
; call: nothing persists), oscillator 0 (#42: 0-1 and page 0 are
; Palimpsest's and tone's), under the shared count IG_OSCS (ig_chzf). It waits `frames` VBLs, through
; vm_poll between them, so Ctrl-C and KILL reach it; its halt is
; ts_clear_native's too (tn_on), so a raise from anywhere leaves silence.
IG_SCTL    = $00C03C        ; the sound GLU: control,
IG_SDATA   = $00C03D        ; data,
IG_SADRL   = $00C03E        ; address
IG_SADRH   = $00C03F

igb_tone:
        ldx #ig_stone & $FFFF
        jsr ig_args
        lda f:ig_v              ; (its pitch, centi-hertz, 32 bits)
        sta m0
        lda f:ig_vh
        sta m0+2
        jsr ig_chzf
        sta ig_x                ; ig_x: F, ig_y: the resolution
        sty ig_y
        M8
        jsr ig_gluram           ; DOC RAM, auto-increment
        lda #$00
        sta f:IG_SADRL
        sta f:IG_SADRH          ; page 0, beside Palimpsest's chime (#42)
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
        jsr ig_glureg
        lda #$E1                ; the shared count
        ldx #IG_OSCS
        jsr ig_docw
        lda #$80                ; osc 0: table page 0
        ldx #$00
        jsr ig_docw
        lda #$C0                ; 256 bytes, the pitch's resolution
        ldx ig_y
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
        lda #$0000              ; the newest call owns oscillator 0: the
        sta f:ig_bon            ; bell's deadline no longer ends it (#67)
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
        M8                      ; halts the oscillator; the voices tick)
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
        .word 0, 0, 0, IGK_CHZ, ef_ighz & $FFFF
        .word 0, 0, 1, 3601, ef_igframes & $FFFF

; The shared count (#37, #42): 10 oscillators, 0-9 (tone's 0, Palimpsest's
; 1, the voices' 2-9). The DOC scans 12 slots, so its sample rate is
; 894,886 / 12 = 74,574 Hz, and F = hz * 2^(17 + r) / 74574 = hz * 225 * 2^r / 128
; (with the resolution ig_chzf picks per pitch).
IG_OSCS    = $12            ; the $E1 register: (10 - 1) * 2

; A = F and Y = the resolution for the pitch c in m0 (32 bits, hundredths
; of a Hz, 2,000-1,000,000; mailbox #53, #55). At resolution r the DOC
; plays SR * F / 2^(17 + r), SR = 74,574 Hz, so F = c * 9 * 2^r / 512.
; P = c * 9 (24 bits at most) is shifted right 2 for r = 7, and once more
; for each r less until F fits 16 bits; then rounded by the last bit
; shifted out. In tune to 0.012% of the exact c / 100.
; Entry A16 I16; exit A16 I16. A, Y, m0, m1 clobbered (X kept).
ig_chzf:
        phx
        lda m0                  ; m1: P = c * 8 + c
        sta m1
        lda m0+2
        sta m1+2
        asl m0
        rol m0+2
        asl m0
        rol m0+2
        asl m0
        rol m0+2
        lda m1
        clc
        adc m0
        sta m1
        lda m1+2
        adc m0+2
        sta m1+2
        lsr m1+2                ; / 4: F at r = 7
        ror m1
        lsr m1+2
        ror m1
        ldy #7
@fit:   lda m1+2                ; (lda keeps the carry: the bit shifted out)
        beq @fits
        lsr m1+2
        ror m1
        dey
        bra @fit
@fits:  lda m1
        adc #$0000              ; rounded
        bne @ok
        lda #$FFFF              ; (rounded past 16 bits)
@ok:    plx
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
        jsr ig_glureg
        lda #$A0
        ldx #$01
        jsr ig_docw
        lda #$0000
        sta f:tn_on
        rts

; ---- the voices (U6a): note, instrument, wavetable, stop -----------------
; Voice v is oscillator 2 + v, its wave a 256-byte page of DOC RAM: the
; built-ins on pages 1-4, the custom waves on 5-12 (page 0 is tone's and
; Palimpsest's). A sounding voice has a deadline in frames (vc_dl, in
; ig_fc's count): the frame routine halts it there, wherever the program
; is, so no note sticks on (#37). A change to a sounding voice (another
; hz, wave or volume) applies live, with no halt and so no click (#40).
IG_PSINE   = 1
IG_PSQR    = 2
IG_PSAW    = 3
IG_PTRI    = 4
IG_PCUST   = 5              ; the first custom wave's page

; The built-in waves into DOC RAM, if a reset may have lost them
; (ig_wload; nothing in Palimpsest writes pages 1-4, #41).
; Entry A16 I16; exit A16 I16. A, X clobbered.
ig_waves:
        lda f:ig_wload
        bne @x
        M8
        jsr ig_gluram           ; DOC RAM, auto-increment
        lda #$00
        sta f:IG_SADRL
        lda #IG_PSINE
        sta f:IG_SADRH
        ldx #$0000
@b:     lda ig_wsine,x          ; (the four pages follow each other)
        sta f:IG_SDATA
        inx
        cpx #1024
        bne @b
        M16
        lda #$0001
        sta f:ig_wload
@x:     rts

; Voice X / 2 sounding, or its parameters changed live: its page, volume
; and F written; started from its wave's beginning if it was silent.
; Entry A16 I16; exit A16 I16. A, Y clobbered (X kept).
ig_vset:
        jsr ig_glureg
        lda #$E1
        phx
        ldx #IG_OSCS
        jsr ig_docw
        plx
        txa                     ; Y: its oscillator, 2 + v
        lsr a
        clc
        adc #2
        tay
        tya
        ora #$80                ; its table
        phx
        pha
        lda f:vc_pg,x
        tax
        pla
        jsr ig_docw
        plx
        phx
        tya
        ora #$C0                ; 256 bytes, the pitch's resolution
        pha
        lda f:vc_res,x
        tax
        pla
        jsr ig_docw
        plx
        phx
        tya
        ora #$40                ; its volume
        pha
        lda f:vc_vol,x
        tax
        pla
        jsr ig_docw
        plx
        phx
        tya                     ; its F, low then high
        pha
        lda f:vc_f,x
        and #$00FF
        tax
        pla
        jsr ig_docw
        plx
        phx
        tya
        ora #$20
        pha
        lda f:vc_f,x
        xba
        and #$00FF
        tax
        pla
        jsr ig_docw
        plx
        lda f:vc_on,x           ; silent: start it (a halted oscillator
        bne @x                  ; run again begins its wave over)
        phx
        tya
        ora #$A0
        ldx #$00
        jsr ig_docw
        plx
        lda #$0001
        sta f:vc_on,x
@x:     rts

; note(v, pitch, frames=60): sound voice v at pitch (hundredths of a Hz:
; 44000 is A4) now, until its deadline `frames` on unless another note()
; renews it; 0 silences it now (a rest). The newest call owns the voice.
igb_note:
        lda #ig_kwnote & $FFFF
        sta f:ig_kwl
        ldx #ig_snote & $FFFF
        jsr ig_args
        jsr ig_waves
        jsr ig_frame            ; (the count current, C5b: a blank spent in the
        lda f:ig_mon            ; waves' first load counted now, not after the
        ora #IGM_MUSIC          ; deadline is set; before the voice is dropped)
        sta f:ig_mon
        lda f:ig_v              ; X: v * 2
        asl a
        tax
        jsr ig_vdrop            ; (the newest call owns the voice, #42)
        lda f:ig_v+2
        ora f:ig_vh+2
        bne @on
        jsr ig_glureg           ; a rest: silent now
        jsr ig_vhalt
        jmp ig_none
@on:    lda f:ig_v+2            ; (its pitch, centi-hertz, 32 bits)
        sta m0
        lda f:ig_vh+2
        sta m0+2
        jsr ig_chzf
        sta f:vc_f,x
        tya
        sta f:vc_res,x
        lda f:ig_fc
        clc
        adc f:ig_v+4
        sta f:vc_dl,x
        jsr ig_vset
        jmp ig_none
ig_snote: .word 3, 2, 1
        .word 0, 0, 0, IG_VOICES, ef_igvoice & $FFFF
        .word 0, 0, 1, IGK_CHZ, ef_ighz0 & $FFFF
        .word MT_FIRST+J_FRAMES, 60, 1, 3601, ef_igframes & $FFFF

; instrument(v, wave='triangle', vol=192): voice v's wave and volume, for
; its notes from now on, and live if it is sounding.
igb_instr:
        lda #ig_kwinstr & $FFFF
        sta f:ig_kwl
        ldx #ig_sinstr & $FFFF
        jsr ig_args
        jsr ig_waves
        lda #IG_PTRI            ; the wave: its page
        tay
        lda f:ig_vh+2
        cmp #$FFFF
        beq @set
        sta f:ig_c+2
        lda f:ig_v+2
        sta f:ig_c
        jsr ig_wpage            ; (Y: its page; ValueError, TypeError)
@set:   lda f:ig_v
        asl a
        tax
        tya
        sta f:vc_pg,x
        lda f:ig_v+4
        sta f:vc_vol,x
        lda f:vc_on,x           ; sounding: now
        beq @x
        jsr ig_vset
@x:     jmp ig_none
ig_sinstr: .word 3, 1, 1
        .word 0, 0, 0, IG_VOICES, ef_igvoice & $FFFF
        .word MT_FIRST+J_WAVE, 0, 0, 0, 0
        .word MT_FIRST+J_VOL, 192, 0, 256, ef_igvol & $FFFF

; Y = the page of the wave the str in ig_c names: a built-in's, or a
; custom one's (its name's text against each ig_wn's). TypeError for a
; non-str, ValueError for no such wave.
; Entry A16 I16; exit A16 I16. A, X, Y, t0, p1, p2, m0, m1 clobbered.
ig_wpage:
        jsr ig_cstr             ; (p1: its characters, m0: its length)
        jsr ig_bname            ; a built-in's? (carry, Y)
        bcc @c
        rts
@c:     ldx #$0000              ; a custom one's
@k:     lda f:ig_wn,x
        beq @nk
        dec a
        jsr ig_nmeq
        bcc @nk
        txa
        lsr a
        clc
        adc #IG_PCUST
        tay
        rts
@nk:    inx
        inx
        cpx #IG_WAVES*2
        bne @k
        lda f:ig_c              ; ValueError: no wave named 'x'
        sta err_b
        lda f:ig_c+2
        sta err_b+2
        ldx #ef_ignowave & $FFFF
        jml ts_raise_ff_l

; t0 = ig_c, which must be a str: p1 its characters, m0 its length.
; TypeError ("wave must be a str, not int") otherwise.
; Entry A16 I16; exit A16 I16. A, Y clobbered.
ig_cstr:
        lda f:ig_c
        sta t0
        sta err_a
        lda f:ig_c+2
        sta t0+2
        sta err_a+2
        beq @no                 ; (an immediate: an int, None, a bool)
        lda [t0]
        and #$00FF
        cmp #TY_STR
        bne @no
        ldy #4
        lda [t0],y
        sta m0
        lda t0
        clc
        adc #6
        sta p1
        lda t0+2
        sta p1+2
        rts
@no:    ldx #ef_igwavet & $FFFF
        jml ts_raise_ff_l

; Carry set and Y = the page, when [p1] (m0 bytes) is a built-in wave's
; name ("sine", "square", "saw", "triangle").
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
ig_bname:
        ldx #$0000              ; X: the entry (9 bytes: length, 8 characters)
@e:     lda ig_wnames,x
        and #$00FF
        beq @no
        cmp m0
        bne @n
        phx
        ldy #$0000
        M8
@c:     lda ig_wnames+1,x
        cmp [p1],y
        bne @ne
        inx
        iny
        cpy m0
        bne @c
        M16
        plx
        txa                     ; page: entry / 9 + 1
        ldy #IG_PSINE
@p:     cmp #9
        bcc @y
        sbc #9
        iny
        bra @p
@y:     sec
        rts
@ne:    M16
        plx
@n:     txa
        clc
        adc #9
        tax
        bra @e
@no:    clc
        rts
ig_wnames:
        .byte 4,"sine    ", 6,"square  ", 3,"saw     ", 8,"triangle", 0

; Carry set when name A's text is [p1] (m0 bytes).
; Entry A16 I16; exit A16 I16. A, p2, m1 clobbered (X kept; Y clobbered).
ig_nmeq:
        phx
        asl a
        tax
        lda f:nm_ent,x
        tax
        lda f:nm_text,x
        and #$00FF
        cmp m0
        bne @no
        txa
        inc a
        sta p2
        lda #^nm_text
        sta p2+2
        ldy #$0000
        M8
@c:     lda [p1],y
        cmp [p2],y
        bne @ne
        iny
        cpy m0
        bne @c
        M16
        plx
        sec
        rts
@ne:    M16
@no:    plx
        clc
        rts

; wavetable(name, samples): a custom wave, 256 ints 1-255 (0 halts the
; DOC), under a name of its own; a name used again replaces its samples
; (voices on it hear the change). At most 8. Every sample is checked
; before DOC RAM is touched.
igb_wavetab:
        ldx #ig_swave & $FFFF
        jsr ig_args
        lda f:ig_v+2            ; the samples: a list's or a tuple's cells
        sta f:ig_c              ; (read directly: never __iter__, #37)
        lda f:ig_vh+2
        sta f:ig_c+2
        jsr ig_cells            ; (p0: the cells, A: how many)
        bcs @isl
        ldx #ef_igsamp & $FFFF
        jml ts_raise_ff_l
@isl:   cmp #256
        beq @n
        ldx #ef_ig256 & $FFFF
        jml ts_raise_ff_l
@n:     ldy #$0000              ; each an int 1-255
@s:     lda [p0],y
        lsr a
        bcc @bad
        cmp #1
        bcc @bad
        cmp #256
        bcs @bad
        iny
        iny
        lda [p0],y
        bne @bad
        iny
        iny
        cpy #1024
        bne @s
        lda f:ig_v              ; the name: a str, not a built-in's
        sta f:ig_c
        lda f:ig_vh
        sta f:ig_c+2
        jsr ig_cstr
        jsr ig_bname
        bcc @nb
        lda f:ig_c
        sta err_b
        lda f:ig_c+2
        sta err_b+2
        ldx #ef_igbuilt & $FFFF
        jml ts_raise_ff_l
@bad:   ldx #ef_igwrange & $FFFF
        jml ts_raise_ff_l
@nb:    ldx #$0000              ; its slot: the name's own, else a free one
@k:     lda f:ig_wn,x
        beq @nk
        dec a
        jsr ig_nmeq
        bcs @slot
@nk:    inx
        inx
        cpx #IG_WAVES*2
        bne @k
        ldx #$0000
@f:     lda f:ig_wn,x
        beq @new
        inx
        inx
        cpx #IG_WAVES*2
        bne @f
        ldx #ef_igwaves & $FFFF
        jml ts_raise_ff_l
@new:   phx
        lda m0                  ; (p1, m0: the name; interned, kept)
        jsl ts_intern_l
        plx
        inc a
        sta f:ig_wn,x
@slot:  jsr ig_waves
        txa                     ; its page: 5 + slot
        lsr a
        clc
        adc #IG_PCUST
        M8
        sta f:IG_SADRH
        jsr ig_gluram
        lda #$00
        sta f:IG_SADRL
        M16
        ldy #$0000              ; (a GLU load: no tick in it)
@w:     lda [p0],y
        lsr a
        M8
        sta f:IG_SDATA
        M16
        iny
        iny
        iny
        iny
        cpy #1024
        bne @w
        lda f:ig_mon            ; (the custom wave's voices hear it)
        ora #IGM_MUSIC
        sta f:ig_mon
        jmp ig_none
ig_swave: .word 2, 2, 0
        .word 0, 0, 0, 0, 0
        .word 0, 0, 0, 0, 0

; p0 = the cells of the list or tuple ig_c (A = how many), carry set;
; carry clear for anything else.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
ig_cells:
        lda f:ig_c
        sta p0
        lda f:ig_c+2
        sta p0+2
        beq @no
        lda [p0]
        and #$00FF
        cmp #TY_TUPLE
        beq @tup
        cmp #TY_LIST
        bne @no
        ldy #4                  ; a list: its length, its TY_CELLS (+4 on)
        lda [p0],y
        pha
        ldy #8
        lda [p0],y
        tax
        ldy #10
        lda [p0],y
        sta p0+2
        txa
        clc
        adc #4
        sta p0
        pla
        sec
        rts
@tup:   ldy #4                  ; a tuple: its cells from +8
        lda [p0],y
        pha
        lda p0
        clc
        adc #8
        sta p0
        pla
        sec
        rts
@no:    clc
        rts

; stop(v=None): voice v silent now, or every voice.
igb_stop:
        lda #ig_kwstop & $FFFF  ; (v=, as play's: #79)
        sta f:ig_kwl
        ldx #ig_sstop & $FFFF
        jsr ig_args
        lda f:ig_v
        cmp #$FFFF              ; None: all of them
        beq @all
        asl a
        tax
        jsr ig_glureg
        jsr ig_vend
        jmp ig_none
@all:   jsr ig_hush
        jmp ig_none
ig_sstop: .word 1, 0, 1         ; (stop's and playing's: v=None)
        .word MT_FIRST+J_V, $FFFF, 0, IGK_VOICE, ef_igvoice & $FFFF

; Voice X / 2's track forgotten (no halt: the caller sounds the voice).
; Entry A16 I16; exit A16 I16. A clobbered (X kept).
ig_vdrop:
        lda #$0000
        sta f:vt_on,x
        phx
        txa
        asl a
        tax
        lda #$0000
        sta f:vt_buf,x
        sta f:vt_buf+2,x
        plx
        rts

; play(track, v=0, loop=False): voice v plays the track, a list or tuple
; of (pitch, frames) pairs (pitch in hundredths of a Hz, 0 a rest), in the
; background, from now; it replaces what v was doing. The track is copied
; into one str of 4 bytes a note (#44), held by v's GC root; every note
; is checked before anything is allocated or sounds, and v's state is
; written only after the allocation, its root last (#49).
igb_play:
        lda f:ig_fc             ; the track's time starts here, before the
        sta f:ig_t0             ; copy and any collection in it (#76)
        lda #ig_kwplay & $FFFF
        sta f:ig_kwl
        ldx #ig_splay & $FFFF
        jsr ig_args
        lda f:ig_vh+4           ; loop=, given: its truth ($FE's)
        cmp #$FFFF
        beq @lp
        sta t0+2
        lda f:ig_v+4
        sta t0
        jsl ts_truth_l          ; (A: 0 or 1)
        sta f:ig_v+4
@lp:    lda f:ig_v              ; the track's cells
        sta f:ig_c
        lda f:ig_vh
        sta f:ig_c+2
        jsr ig_cells
        bcs @lt
        ldx #ef_igtrk & $FFFF
        jml ts_raise_ff_l
@lt:    cmp #IG_TRACK+1
        bcc @len
        ldx #ef_igtrlen & $FFFF
        jml ts_raise_ff_l
@len:   sta f:ig_tn             ; ig_tn: how many notes
        lda #$0000              ; pass 0: every note checked
        jsr ig_tpass
        lda f:ig_tn             ; the buffer (a collection may run: v's
        asl a                   ; state is untouched until after it)
        asl a
        jsl str_new_l
        lda p0
        sta f:ig_tb
        lda p0+2
        sta f:ig_tb+2
        lda f:ig_v              ; (the cells again: nothing moved, #44)
        sta f:ig_c
        lda f:ig_vh
        sta f:ig_c+2
        jsr ig_cells
        lda #$0001              ; pass 1: into the buffer
        jsr ig_tpass
        jsr ig_waves
        lda f:ig_mon
        ora #IGM_MUSIC
        sta f:ig_mon
        lda f:ig_v+2            ; X: v * 2; v's state, then its root
        asl a
        tax
        jsr ig_vdrop
        lda f:ig_tn
        sta f:vt_len,x
        lda #$0000
        sta f:vt_pos,x
        lda f:ig_v+4
        sta f:vt_loop,x
        lda f:ig_t0             ; (its first note from play()'s entry)
        sta f:vc_dl,x
        phx
        txa
        asl a
        tax
        lda f:ig_tb
        sta f:vt_buf,x
        lda f:ig_tb+2
        sta f:vt_buf+2,x        ; (the root: last)
        plx
        lda f:ig_tn
        beq @empty
        lda #$0001
        sta f:vt_on,x
        jsr ig_glureg
        jsr ig_vskip            ; (what a collection made over: unsounded)
        jsr ig_vstep            ; its note now
        jmp ig_none
@empty: jsr ig_glureg           ; (an empty track: over at once)
        jsr ig_vend
        jmp ig_none
ig_splay: .word 3, 1, 1
        .word 0, 0, 0, 0, 0
        .word MT_FIRST+J_V, 0, 0, IG_VOICES, ef_igvoice & $FFFF
        .word MT_FIRST+J_LOOP, 0, 0, 0, 0

; One pass over the track's cells (p0, ig_tn of them): A = 0 checks each
; note (a 2-item list or tuple of ints: a pitch 0 or 2,000-1,000,000, then
; frames 1-3,600), A = 1 writes each into the buffer ig_tb (F, then frames
; | resolution << 12; F 0 a rest). TypeError, ValueError.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
ig_tpass:
        sta f:ig_tw
        lda #$0000
        sta f:ig_ti
@n:     lda f:ig_ti
        cmp f:ig_tn
        bne @one
        rts
@bad:   ldx #ef_ignotes & $FFFF
        jml ts_raise_ff_l
@fr:    ldx #ef_igframes & $FFFF
        jml ts_raise_ff_l
@pr:    ldx #ef_ighz0 & $FFFF
        jml ts_raise_ff_l
@one:   asl a                   ; the note's cell
        asl a
        tay
        lda [p0],y
        sta f:ig_c
        iny
        iny
        lda [p0],y
        sta f:ig_c+2
        lda p0                  ; (p0 kept: ig_cells sets it)
        pha
        lda p0+2
        pha
        jsr ig_cells            ; its 2 cells: p0
        bcc @bad
        cmp #2
        bne @bad
        ldy #2                  ; pitch: an int, 0 or 2,000-1,000,000
        lda [p0],y
        sta m0+2
        lda [p0]
        lsr a
        bcc @bad
        lda m0+2                ; (n << 1 | 1 back to n, 32 bits signed)
        cmp #$8000
        ror m0+2
        lda [p0]
        ror a
        sta m0
        ldy #6                  ; frames: an int 1-3,600
        lda [p0],y
        bne @fr
        ldy #4
        lda [p0],y
        lsr a
        bcc @bad
        beq @fr
        cmp #3601
        bcs @fr
        sta f:ig_tf
        lda m0                  ; the pitch's range
        ora m0+2
        beq @rest
        lda m0+2
        bmi @pr
        cmp #$000F
        bcc @plo
        bne @pr
        lda m0
        cmp #$4241
        bcs @pr
        bra @pok
@plo:   cmp #$0000
        bne @pok
        lda m0
        cmp #2000
        bcc @pr
@pok:   jsr ig_chzf             ; A: F, Y: the resolution
        bra @put
@rest:  lda #$0000
        ldy #0
@put:   sta f:ig_tf+2
        pla
        sta p0+2
        pla
        sta p0
        lda f:ig_tw
        beq @next
        tya                     ; frames | resolution << 12
        xba
        asl a
        asl a
        asl a
        asl a
        ora f:ig_tf
        pha
        lda f:ig_tb             ; p2: the buffer; Y: 6 + i * 4
        sta p2
        lda f:ig_tb+2
        sta p2+2
        lda f:ig_ti
        asl a
        asl a
        clc
        adc #6
        tay
        lda f:ig_tf+2
        sta [p2],y
        iny
        iny
        pla
        sta [p2],y
@next:  lda f:ig_ti
        inc a
        sta f:ig_ti
        brl @n

; playing(v=None): whether voice v (or any voice) has a track playing or
; a note sounding.
igb_playing:
        lda #ig_kwstop & $FFFF  ; (v=, as play's: #79)
        sta f:ig_kwl
        ldx #ig_sstop & $FFFF
        jsr ig_args
        lda f:ig_v
        cmp #$FFFF              ; None: any of them
        beq @all
        asl a
        tax
        lda f:vt_on,x
        ora f:vc_on,x
        bra @r
@all:   lda #$0000
        ldx #(IG_VOICES-1)*2
@a:     ora f:vt_on,x
        ora f:vc_on,x
        dex
        dex
        bpl @a
@r:     tax
        lda #C_FALSE
        cpx #$0000
        beq @f
        lda #C_TRUE
@f:     sta r0
        stz r0+2
        rts

; The built-in waves: pages 1-4 of DOC RAM, in that order (ig_waves).
ig_wsine:
        .byte 128, 131, 134, 137, 140, 144, 147, 150, 153, 156, 159, 162, 165, 168, 171, 174
        .byte 177, 179, 182, 185, 188, 191, 193, 196, 199, 201, 204, 206, 209, 211, 213, 216
        .byte 218, 220, 222, 224, 226, 228, 230, 232, 234, 235, 237, 239, 240, 241, 243, 244
        .byte 245, 246, 248, 249, 250, 250, 251, 252, 253, 253, 254, 254, 254, 255, 255, 255
        .byte 255, 255, 255, 255, 254, 254, 254, 253, 253, 252, 251, 250, 250, 249, 248, 246
        .byte 245, 244, 243, 241, 240, 239, 237, 235, 234, 232, 230, 228, 226, 224, 222, 220
        .byte 218, 216, 213, 211, 209, 206, 204, 201, 199, 196, 193, 191, 188, 185, 182, 179
        .byte 177, 174, 171, 168, 165, 162, 159, 156, 153, 150, 147, 144, 140, 137, 134, 131
        .byte 128, 125, 122, 119, 116, 112, 109, 106, 103, 100, 97, 94, 91, 88, 85, 82
        .byte 79, 77, 74, 71, 68, 65, 63, 60, 57, 55, 52, 50, 47, 45, 43, 40
        .byte 38, 36, 34, 32, 30, 28, 26, 24, 22, 21, 19, 17, 16, 15, 13, 12
        .byte 11, 10, 8, 7, 6, 6, 5, 4, 3, 3, 2, 2, 2, 1, 1, 1
        .byte 1, 1, 1, 1, 2, 2, 2, 3, 3, 4, 5, 6, 6, 7, 8, 10
        .byte 11, 12, 13, 15, 16, 17, 19, 21, 22, 24, 26, 28, 30, 32, 34, 36
        .byte 38, 40, 43, 45, 47, 50, 52, 55, 57, 60, 63, 65, 68, 71, 74, 77
        .byte 79, 82, 85, 88, 91, 94, 97, 100, 103, 106, 109, 112, 116, 119, 122, 125
ig_wsqr:
        .byte 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255
        .byte 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255
        .byte 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255
        .byte 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255
        .byte 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255
        .byte 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255
        .byte 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255
        .byte 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255
        .byte 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1
        .byte 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1
        .byte 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1
        .byte 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1
        .byte 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1
        .byte 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1
        .byte 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1
        .byte 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1
ig_wsaw:
        .byte 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16
        .byte 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32
        .byte 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47, 48
        .byte 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62, 63, 64
        .byte 65, 66, 67, 68, 69, 70, 71, 72, 73, 74, 75, 76, 77, 78, 79, 80
        .byte 81, 82, 83, 84, 85, 86, 87, 88, 89, 90, 91, 92, 93, 94, 95, 96
        .byte 97, 98, 99, 100, 101, 102, 103, 104, 105, 106, 107, 108, 109, 110, 111, 112
        .byte 113, 114, 115, 116, 117, 118, 119, 120, 121, 122, 123, 124, 125, 126, 127, 128
        .byte 128, 129, 130, 131, 132, 133, 134, 135, 136, 137, 138, 139, 140, 141, 142, 143
        .byte 144, 145, 146, 147, 148, 149, 150, 151, 152, 153, 154, 155, 156, 157, 158, 159
        .byte 160, 161, 162, 163, 164, 165, 166, 167, 168, 169, 170, 171, 172, 173, 174, 175
        .byte 176, 177, 178, 179, 180, 181, 182, 183, 184, 185, 186, 187, 188, 189, 190, 191
        .byte 192, 193, 194, 195, 196, 197, 198, 199, 200, 201, 202, 203, 204, 205, 206, 207
        .byte 208, 209, 210, 211, 212, 213, 214, 215, 216, 217, 218, 219, 220, 221, 222, 223
        .byte 224, 225, 226, 227, 228, 229, 230, 231, 232, 233, 234, 235, 236, 237, 238, 239
        .byte 240, 241, 242, 243, 244, 245, 246, 247, 248, 249, 250, 251, 252, 253, 254, 255
ig_wtri:
        .byte 1, 3, 5, 7, 9, 11, 13, 15, 17, 19, 21, 23, 25, 27, 29, 31
        .byte 33, 35, 37, 39, 41, 43, 45, 47, 49, 51, 53, 55, 57, 59, 61, 63
        .byte 65, 67, 69, 71, 73, 75, 77, 79, 81, 83, 85, 87, 89, 91, 93, 95
        .byte 97, 99, 101, 103, 105, 107, 109, 111, 113, 115, 117, 119, 121, 123, 125, 127
        .byte 129, 131, 133, 135, 137, 139, 141, 143, 145, 147, 149, 151, 153, 155, 157, 159
        .byte 161, 163, 165, 167, 169, 171, 173, 175, 177, 179, 181, 183, 185, 187, 189, 191
        .byte 193, 195, 197, 199, 201, 203, 205, 207, 209, 211, 213, 215, 217, 219, 221, 223
        .byte 225, 227, 229, 231, 233, 235, 237, 239, 241, 243, 245, 247, 249, 251, 253, 255
        .byte 255, 253, 251, 249, 247, 245, 243, 241, 239, 237, 235, 233, 231, 229, 227, 225
        .byte 223, 221, 219, 217, 215, 213, 211, 209, 207, 205, 203, 201, 199, 197, 195, 193
        .byte 191, 189, 187, 185, 183, 181, 179, 177, 175, 173, 171, 169, 167, 165, 163, 161
        .byte 159, 157, 155, 153, 151, 149, 147, 145, 143, 141, 139, 137, 135, 133, 131, 129
        .byte 127, 125, 123, 121, 119, 117, 115, 113, 111, 109, 107, 105, 103, 101, 99, 97
        .byte 95, 93, 91, 89, 87, 85, 83, 81, 79, 77, 75, 73, 71, 69, 67, 65
        .byte 63, 61, 59, 57, 55, 53, 51, 49, 47, 45, 43, 41, 39, 37, 35, 33
        .byte 31, 29, 27, 25, 23, 21, 19, 17, 15, 13, 11, 9, 7, 5, 3, 1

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
        and #$03FF              ; (a tick every 1,024 bytes, ~4,500
        bne @px0                ; cycles: the voices' time holds, #37)
        jsr ig_dtick
@px0:   lda #$0000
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
@on:
        M8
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
; a line is in 640 (any line: the clip doesn't change what's refused);
; else each line filled with c in its own mode, or with a clip set, the
; clip filled, as fill's.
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
@fits:  lda f:cl_on             ; a clip: fill it (iigs.clip)
        beq @all
        jsl cl_box_l
        jsr ig_args4
        jmp ig_fgo
@all:   lda f:ig_v              ; m1: 320's byte pair, m1+2 640's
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
        lda mp                  ; (a tick each 4 lines, ~5,000 cycles:
        and #$0003              ; U1-C2, #69)
        bne @nt
        jsr ig_dtick
@nt:    cpx #32000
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

; Plot (ig_x, ig_y) in ig_cc (ig_prep's forms), if it is in the clip
; (iigs.clip: text.s cl_in, when one is set) and on the screen (ig_puts:
; ig_bres's own, with none set).
; Entry A16 I16; exit A16 I16. A, X, Y, ig_row clobbered.
ig_put:
        lda f:cl_on
        beq ig_puts
        jsl cl_in_l
        bcc ig_puts
        rts
ig_puts:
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
        lda f:ig_v+4
; ig_x, ig_y given, A = the colour (igb_plot's common way).
ig_plotc:
        ldx ig_y
        stx ig_ylo
        stx ig_yhi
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
        lda f:cl_on             ; (SHR's dots: 2 in a clip, iigs.clip)
        beq @h
        lda #2
@h:     sta f:ig_hg
        jsr ig_args4            ; (ig_x, ig_y, ig_x1, ig_y1; the colour; the lines)
        jsr ig_ccheck
        bcc ig_bres
        rts
; From ig_x, ig_y to ig_x1, ig_y1 in ig_cc: SHR's points, or HGR's (ig_hg:
; 0 SHR's, 1 HGR's, 2 SHR's in a clip).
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
@step:  lda f:ig_tk              ; (a tick every 32 points: HGR's dots are
        dec a                   ; dearer, and the samples stay well under
        sta f:ig_tk             ; a frame apart, #69)
        bpl @dot
        lda #31
        sta f:ig_tk
        jsr ig_dtick
@dot:   lda f:ig_hg              ; (HGR's line: its own dots, U4; 2: SHR's
        bne @odd                ; in a clip; both after the loop)
        jsr ig_puts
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
@odd:   cmp #2
        bne @hg
        jsr ig_put
        bra @at
@hg:    jsr ig_hput
        bra @at
@done:
        clc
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
FE_640     = 18                 ; fe_tab: fill's 320 shape at 0, 640's at 18
fe_tab     = $032400            ; (graphics' region, after blit.s's state)
ig_fill:
        jsr ig_args4
        jsr ig_ccheck
        bcc ig_fgo
        rts
ig_fgo:                         ; (clear's, with a clip: checked already)
        jsr ig_order
        lda ig_x                ; (the span's own ends: mp is the colour)
        sta ig_dx
        lda ig_x1
        sta ig_sx
        lda ig_y                ; (from the clip's top: iigs.clip)
        bmi @y00
        cmp f:cl_y0
        bcs @y0
@y00:   lda f:cl_y0
@y0:    sta ig_y
        lda ig_dx               ; ig_dy: a row's work, 2 + its width on
        bpl @d0                 ; the screen (0 .. 639) / 64 (ig_tk's
        lda #$0000              ; units, ig_bres's points: a full row ~7,
@d0:    sta ig_dy               ; ~1,500 cycles; U1-C2)
        lda ig_sx
        cmp #640
        bmi @s0
        lda #639
@s0:    sec
        sbc ig_dy
        bpl @w0
        lda #$0000
@w0:    lsr a
        lsr a
        lsr a
        lsr a
        lsr a
        lsr a
        clc
        adc #2
        sta ig_dy
        lda #$0000              ; the rows' shapes, per mode (U1-C3, C4):
        sta f:fe_tab+FE_OK      ; made on the first row of that mode, into
        sta f:fe_tab+FE_640+FE_OK ; fe_tab, and onto the direct page when
        lda #$FFFF              ; the mode changes (mp: the one there; fill
        sta mp                  ; reads only mp+6, mp+7 of the colour's)
        lda ig_y                ; ig_row: the first row's start in $E1
        asl a                   ; (y * 160 = y * 128 + y * 32)
        asl a
        asl a
        asl a
        asl a
        sta ig_x
        asl a
        asl a
        clc
        adc ig_x
        adc #IG_PIX & $FFFF
        sta ig_row
        lda #^IG_PIX
        sta ig_row+2
        lda f:ig_tk             ; (ig_x1: the tick's countdown, here)
        sta ig_x1
@row:   lda ig_y
        cmp f:cl_ye
        bcs @fin
        cmp ig_y1
        beq @one
        bmi @one
@fin:   lda ig_x1
        sta f:ig_tk
        brl @done
@one:   tax
        lda f:IG_SCB,x          ; the line's mode: 0 320, $80 640
        and #$0080
        cmp mp
        beq @same
        jsr ig_fmodeset
@same:  lda ig_x                 ; ig_x: $FFFF when the span has no
        bmi @mid                ; ragged end on such a line
        M8
        ldy t0                  ; the first byte, when the span starts
        bmi @nh                 ; inside it: (b & keep) | the colour's
        lda [ig_row],y
        and t0+2
        ora t0+3
        sta [ig_row],y
@nh:    ldy m0                  ; the last, when it ends inside it
        bmi @n8
        lda [ig_row],y
        and m0+2
        ora m0+3
        sta [ig_row],y
@n8:    M16
@mid:   ldx m1+2                ; the whole bytes between: from m1, m1+2 of
        beq @tk                 ; them, a word at a time (any address);
        cpx #16                 ; 16 or more by ig_bytes, 8 words a pass
        bcs @big
        ldy m1
        lda ig_fw
@w:     cpx #2
        bcc @w1
        sta [ig_row],y
        iny
        iny
        dex
        dex
        bne @w
        bra @tk
@w1:    M8                      ; (one byte left)
        sta [ig_row],y
        M16
        bra @tk
@big:   lda ig_row              ; (ig_bytes: X from IG_PIX, Y how many)
        sec
        sbc #IG_PIX & $FFFF
        clc
        adc m1
        tax
        txy
        lda m1+2
        tyx
        tay
        jsr ig_bytes
@tk:    lda ig_x1               ; (a tick by work done, as ig_bres's)
        sec
        sbc ig_dy
        sta ig_x1
        bpl @nt
        lda #31
        sta ig_x1
        jsr ig_dtick
@nt:    inc ig_y
        lda ig_row
        clc
        adc #160
        sta ig_row
        brl @row
@done:  clc
        rts

; fill's rows of mode A ($80: 640's, else 320's) from here on: its shape
; onto the direct page, made first if this is its first row.
; Entry A16 I16; exit A16 I16. A, X, Y, ig_e2, ig_err clobbered; t0, m0,
; m1, ig_fw and ig_x the shape (ig_fill's row loop).
ig_fmodeset:
        sta mp
        ldx #$0000
        cmp #$0000
        beq @m
        ldx #FE_640
@m:     lda f:fe_tab+FE_OK,x
        bne @load
        jsr ig_fshape
@load:  lda f:fe_tab,x
        sta t0
        lda f:fe_tab+2,x
        sta t0+2
        lda f:fe_tab+4,x
        sta m0
        lda f:fe_tab+6,x
        sta m0+2
        lda f:fe_tab+8,x
        sta m1
        lda f:fe_tab+10,x
        sta m1+2
        lda f:fe_tab+12,x
        sta ig_fw
        lda f:fe_tab+16,x
        sta ig_x
        rts

; ig_fill's shape for the mode at fe_tab + X (0: 320's, FE_640: 640's),
; the span ig_dx .. ig_sx clipped to that mode's line: the byte the span
; starts inside (+0; $FFFF: it starts on a byte's first pixel) and its
; keep|colour word (+2: the bits kept, low; the colour's in the rest,
; high), the byte it ends inside the same way (+4, +6), the whole bytes
; between (+8 the first, +10 how many), the colour byte twice (+12),
; made (+14), and $FFFF when it has no end (+16). A span inside one byte
; is its first end alone.
; Entry A16 I16; exit A16 I16, X kept. A, Y, t0, m0, ig_x, ig_e2, ig_err
; clobbered.
FE_OK      = 14
ig_fshape:
        phx
        cpx #$0000              ; ig_e2: pixels a byte - 1; Y: the last
        bne @k640               ; pixel (the clip's); ig_err: the colour's byte
        lda #1
        sta ig_e2
        lda f:cl_xe
        dec a
        tay
        lda mp+6
        bra @k
@k640:  lda #3
        sta ig_e2
        lda f:cl_xe+2
        dec a
        tay
        lda mp+7
@k:     and #$00FF
        sta ig_err
        xba
        ora ig_err
        sta f:fe_tab+12,x
        tya                     ; t0+2 = last = min(sx, the line's last)
        cmp ig_sx
        bmi @l
        lda ig_sx
@l:     sta t0+2
        lda ig_dx               ; t0 = first = max(dx, the clip's left)
        bmi @f0
        cmp f:cl_x0
        bcs @f
@f0:    lda f:cl_x0
@f:     sta t0
        lda #$FFFF              ; nothing yet
        sta f:fe_tab,x
        sta f:fe_tab+4,x
        lda #$0000
        sta f:fe_tab+10,x
        lda t0+2
        cmp t0
        bpl @some
        brl @done               ; (nothing of it on such a line)
@some:  ldy ig_e2               ; m0, m0+2: the first's and last's bytes
        lsr a
        cpy #1
        beq @b1
        lsr a
@b1:    sta m0+2
        lda t0
        lsr a
        cpy #1
        beq @b0
        lsr a
@b0:    sta m0
        cmp m0+2
        bne @two
        lda t0                  ; one byte: the first end, from the
        and ig_e2               ; first's pixel to the last's
        adc ig_e2               ; (carry clear: the cmp was equal... set:
        dec a                   ; see below)
        tay
        lda fe_from-1,y
        pha
        lda t0+2
        and ig_e2
        clc
        adc ig_e2
        tay
        pla
        and fe_to-1,y
        and #$00FF
        ldy m0
        jsr ig_fhead
        bra @done
@two:   lda t0                  ; the first's byte: an end unless the
        and ig_e2               ; span starts on its first pixel
        beq @nh
        clc
        adc ig_e2
        tay
        lda fe_from-1,y
        and #$00FF
        ldy m0
        jsr ig_fhead
        inc m0
@nh:    lda t0+2                ; the last's: an end unless it ends on
        and ig_e2               ; its last pixel
        cmp ig_e2
        beq @nt
        clc
        adc ig_e2
        tay
        lda fe_to-1,y
        and #$00FF
        ldy m0+2
        jsr ig_ftail
        dec m0+2
@nt:    lda m0                  ; the whole bytes between
        sta f:fe_tab+8,x
        lda m0+2
        sec
        sbc m0
        inc a
        bmi @done
        sta f:fe_tab+10,x
@done:  lda f:fe_tab,x           ; ends: none when both are $FFFF
        and f:fe_tab+4,x
        sta f:fe_tab+16,x
        lda #1
        sta f:fe_tab+FE_OK,x
        plx
        rts

; The pixels' bits of a byte of ig_e2 + 1 pixels, by (pixel + ig_e2):
; fe_from - 1 + that, those from the pixel to the byte's last; fe_to - 1
; + that, from its first to the pixel (320's at 0, 640's at 2).
fe_from: .byte $FF, $0F, $FF, $3F, $0F, $03
fe_to:   .byte $F0, $FF, $C0, $F0, $FC, $FF

; An end into fe_tab + X: byte Y, its pixels' bits A, as the byte and its
; keep|colour word (ig_fhead the first end, ig_ftail the last).
; Entry A16 I16; exit A16 I16, X kept. A, ig_x clobbered.
ig_fhead:
        pha
        tya
        sta f:fe_tab,x
        pla
        jsr ig_fkv
        sta f:fe_tab+2,x
        rts
ig_ftail:
        pha
        tya
        sta f:fe_tab+4,x
        pla
        jsr ig_fkv
        sta f:fe_tab+6,x
        rts
; A = the bits A kept (low: those not A) | the colour's in A (high).
ig_fkv: pha
        and ig_err
        xba
        sta ig_x
        pla
        eor #$00FF
        ora ig_x
        rts

; rect(x0, y0, x1, y1, c, xor=False): the outline, corners inclusive,
; clipped. Carry set: refused, nothing drawn. With a clip set or xor,
; modules.s's (xr_rect).
; Entry A16 I16; exit A16 I16. A, X, Y, the drawing's direct page clobbered.
ig_rect:
        jsr ig_args4
        jsr ig_ccheck
        bcc @go
        rts
@go:    lda f:cl_on             ; (a clip set, or xor=: modules.s's rect)
        beq @own
        jsl xr_rect_l
        clc
        rts
@own:   jsr ig_order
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
@side:  lda #2                  ; (a tick by work: a row's two dots)
        jsr ig_work
        inc ig_y
        lda ig_y
        cmp ig_dy
        bpl @done
        lda ig_dx
        sta ig_x
        jsr ig_puts
        lda ig_sx
        sta ig_x
        jsr ig_puts
        bra @side
@done:
        clc
        rts

; The span ig_dx .. ig_sx (ig_dx <= ig_sx) of line ig_y in ig_cc,
; clipped to the line's mode: its ragged ends a pixel at a time, the
; bytes between at once (ig_bytes). Nothing off the screen. (rect's own,
; with no clip set: with one, text.s xr_rect draws rect.)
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
        jsr ig_puts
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
        jsr ig_puts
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
        jsr ig_puts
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
        jsr ig_puts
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
ef_ighz: .byte "ValueError: pitch must be in range(2000, 1000001), hundredths of a Hz",0
ef_igframes: .byte "ValueError: frames must be in range(1, 3601)",0
ef_ighz0: .byte "ValueError: pitch must be 0 or in range(2000, 1000001), hundredths of a Hz",0
ef_igvoice: .byte "ValueError: voice must be in range(0, 8)",0
ef_igvol: .byte "ValueError: vol must be in range(0, 256)",0
ef_ignowave: .byte "ValueError: no wave named ",7,0
ef_igwavet: .byte "TypeError: wave must be a str, not ",2,0
ef_igsamp: .byte "TypeError: samples must be a list or tuple",0
ef_ig256: .byte "ValueError: a wave has 256 samples",0
ef_igwrange: .byte "ValueError: a wave's samples must be in range(1, 256)",0
ef_igbuilt: .byte "ValueError: ",7," is a built-in wave",0
ef_igwaves: .byte "ValueError: at most 8 custom waves",0
ef_igtrk: .byte "TypeError: a track must be a list or tuple",0
ef_igtrlen: .byte "ValueError: a track holds at most 4096 notes",0
ef_ignotes: .byte "TypeError: a track's notes are (pitch, frames) pairs of ints",0

        .assert * <= $FFC100, "iigs.s runs into the slots' firmware space ($FF:C100, #3)"
