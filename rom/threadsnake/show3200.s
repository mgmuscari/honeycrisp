; =====================================================================
; iigs.show3200 (graphics U9, mailbox #22, #23): a 3200-colour picture,
; Brooks's layout: 32,000 bytes of pixels (200 lines of 160, as SHR 320
; packs them) and 6,400 of palettes (200 of 16 colours, $0RGB, one per
; line). Line L's SCB names palette 15 - L mod 16 (descending, so the
; last push of one palette leaves the stack on the next one's top: one
; tcs in 16 palettes). While the beam draws, the palette line L used gets
; line L+16's colours once the beam is past line L+1 (L is drawn, and the
; VGC has read its palette whenever in L it reads it) and before line
; L+16 starts. Every palette is behind a beam check of its own line, not
; only behind the write rate: a group of S3_GRP palettes k0.. waits for
; line k0 + S3_GRP + 1, so its last waits for its line + 2, and a faster
; writer (an accelerator, a Mega II off the model) can't overtake the
; beam (reviewer #33). That's
; 32 bytes of slow RAM a line, and a line holds 65 Mega II cycles: only
; the PEA slam keeps up (16 PEAs are 64 of them, measured, #23). So the
; colours become PEAs' operands, generated once a call into bank $01
; (S3_G0, S3_G1), and run with the stack on the palette: bank 0's writes
; go to bank $01 by RAMWRT, and SHR shadowing copies them to $E1. Data is
; only ever an operand there, never an opcode. Bank $FD, runtime (rom.rs
; the_compile_never_polls).
;
; The generated code turns RAMWRT and SHR shadowing on at its head and
; back off at its tail; nothing in it calls or raises, so a raise
; (vm_poll's, between the two) always finds the machine as it was, and
; the interrupt mask as the caller had it (s3_poll).
; It's written with SHR shadowing off ($C035 put back exactly after), so
; making it never paints the screen (reviewer #25.1).
;
; Frames are counted by the beam (reviewer #25.2): the vertical counter
; clock (iigs.s ig_gsync, ig_gtick) sampled at line 0, between G0 and
; G1 (the beam waits there anyway), and in the blank, so each frame's
; crossing of line 192 is counted once, in the blank, whatever the
; gaps. vm_poll (Ctrl-C, KILL,
; an exec's 30 s) follows each sample at the same place, where the two
; clocks agree, so its edge test never counts.
; =====================================================================

        LONG s3_show_l, s3_show

; ---- bank $01: the generated code, then its state ----------------------
; ($6000-$9DFF: nothing of Threadsnake's; bank $01's text and hi-res
; pages are below $6000, and $9E00-$9FFF get the palettes' shadow copies.)
S3_G0      = $016000        ; the blank's: lines 0-15's palettes, then to line 0
S3_G1      = $016400        ; the picture's: lines 16-199's
; (its state past the SHR shadow's reach, $01:2000-$9FFF: the code's
; head writes s3_save and s3_shad with the caller's shadowing still on)
s3_p       = $01A000        ; P as the caller had it (its I bit: s3_poll)
s3_inf     = $01A002        ; 1: until a key (frames 0)
s3_n       = $01A004        ; frames still to show
s3_shad    = $01A006        ; $C035 as it was (the code's head keeps it)
s3_save    = $01A008        ; the stack pointer while the pushes run

S3_GRP     = 4              ; palettes between beam checks (#33)
S3_HEAD    = 27             ; the templates' sizes (asserted below)
S3_TAIL    = 22
S3_TWAIT   = 8
S3_WAIT    = 17
S3_PUSH    = 48             ; 16 PEAs
S3_TOP     = 4              ; lda #$9FFF; tcs (palette 15's top)
S3_G0_END  = S3_G0 + S3_HEAD + S3_TOP + 16*S3_PUSH + 2*S3_TWAIT + S3_TAIL - 1
S3_G1_END  = S3_G1 + S3_HEAD + 184/S3_GRP*S3_WAIT + 12*S3_TOP + 184*S3_PUSH + S3_TAIL - 1
        .assert S3_G0_END < S3_G1 && S3_G1_END < $019E00, "show3200's code runs into the palettes"
        .assert 184 % S3_GRP = 0 && 16 % S3_GRP = 0, "show3200's beam checks"

; show3200(pixels, palettes, frames=0).
; Entry A16 I16 (bi_args, bi_argc), DBR = $FD; exit A16 I16, r0 None.
s3_show:
        lda bi_argc
        cmp #2
        bcc @arity
        cmp #4
        bcc @nargs
@arity: ldx #2
        ldy #3
        jsl bi_nargs_l
@nargs: stz m1                  ; m1: frames, 0 unless given
        lda f:bi_kwc
        beq @pos
        ldx #ig_kwnote & $FFFF  ; (note's list: frames= alone)
        jsl kw_only_l
        lda #MT_FIRST+J_FRAMES
        jsl kw_get_l
        bcc @pos
        lda bi_argc
        cmp #3
        bcc @conv
        lda #MT_FIRST+J_FRAMES
        sta err_n
        ldx #ed_s3multi & $FFFF
        jml ts_raise_fd_l
@pos:   lda bi_argc
        cmp #3
        bcc @data
        ldy #8
        lda [bi_args],y
        sta t0
        ldy #10
        lda [bi_args],y
        sta t0+2
@conv:  lda t0                  ; an int's cell: n << 1 | 1
        lsr a
        bcs @tag
        jsl bi_int_l            ; (a bool; TypeError for the rest)
        bra @val
@tag:   lda t0+2
        cmp #$8000
        ror a
        sta m0+2
        lda t0
        ror a
        sta m0
@val:   lda m0+2
        bne @frng
        lda m0
        bmi @frng
        sta m1
@data:  lda m1
        pha                     ; (the generator takes m1)
        ldy #0                  ; the pixels: p2
        jsr s3_arg
        ldx #0
        jsr s3_data
        cmp #32000
        beq @pxok
        sta err_n
        ldx #ed_s3pxn & $FFFF
        jml ts_raise_fd_l
@frng:  ldx #ed_s3frm & $FFFF
        jml ts_raise_fd_l
@pxok:  lda p0
        sta p2
        lda p0+2
        sta p2+2
        ldy #4                  ; the palettes: p1
        jsr s3_arg
        ldx #2
        jsr s3_data
        cmp #6400
        beq @plok
        sta err_n
        ldx #ed_s3pln & $FFFF
        jml ts_raise_fd_l
@plok:  lda p0
        sta p1
        lda p0+2
        sta p1+2
        php                     ; the caller's interrupt mask, kept (s3_poll
        M8                      ; lets interrupts in where it polls, and
        pla                     ; @done puts it back); masked from here
        sta f:s3_p
        lda #$00
        sta f:s3_p+1
        M16
        sei
        lda f:ig_mon            ; the counter clock's sync (as ig_dsync):
        beq @nm                 ; making the code takes frames
        jsl ig_gsync_l
@nm:    M8                      ; nothing raises from here but vm_poll;
        lda f:$00C035           ; bank $01 written with SHR shadowing off
        pha
        ora #$08
        sta f:$00C035
        M16
        jsr s3_gen
        lda 2,s                 ; frames (under $C035's byte): how many,
        sta f:s3_n              ; or 0, until a key
        cmp #1
        lda #$0000
        rol a
        eor #$0001
        sta f:s3_inf
        M8
        pla
        sta f:$00C035           ; (exactly as it was)
        M16
        pla
        jsr s3_pix
        M8
        ldx #$0000              ; line L's SCB: palette 15 - L mod 16, 320
@scb:   txa
        and #$0F
        eor #$0F
        sta f:$E19D00,x
        inx
        cpx #200
        bne @scb
        lda f:$00C029           ; SHR on
        ora #$C0
        sta f:$00C029
        M16
@act:   jsr s3_line             ; into the picture first, so the first
        bcc @act                ; frame's preload has the whole blank
        cmp #200
        bcs @act
@frame: jsr s3_line             ; the blank: line 199 is drawn
        bcc @frame
        cmp #200
        bcc @frame
        jsr s3_vbl
        bcs @done
        jsl S3_G0
        jsr s3_tick             ; (line 0: the clock's other sample)
        jsl S3_G1
        bra @frame
@done:  lda f:s3_p              ; the interrupt mask as it was
        and #$0004
        bne @msk
        cli
@msk:
        lda #C_NONE
        sta r0
        stz r0+2
        rts

; The blank's work, once a frame: the frame counted (the counter
; clock's sample in the blank), vm_poll, a key, the frames left. Carry
; set: it's over. (rom.rs: the beam here has drawn the whole frame.)
; Entry A16 I16; exit A16 I16. A, X, Y, t3, m0 clobbered.
s3_vbl: jsr s3_tick
        jsr s3_key
        bcs @key
        lda f:s3_inf
        bne @go
        lda f:s3_n
        beq @end
        dec a
        sta f:s3_n
@go:    clc
        rts
@key:   jsr s3_poll         ; (a Ctrl-C left there raises; a KILL)
@end:   sec
        rts

; The counter clock sampled (a frame counted if line 192 has passed
; since the last sample: ig_gtick_l), then vm_poll at the same place.
; Entry A16 I16; exit A16 I16. A, X, Y, t3 clobbered.
s3_tick:
        lda f:ig_mon
        beq @p
        jsl ig_gtick_l
@p:
; vm_poll with the interrupt mask as the caller had it: a raise from it
; leaves it so (show3200 masks them only while it draws).
; Entry A16 I16; exit A16 I16, I set. A, X, Y, t3 clobbered.
s3_poll:
        lda f:s3_p
        and #$0004
        bne @m
        cli
@m:     jsl vm_poll_l
        sei
        rts

; t0 = the argument at Y (its offset in bi_args: 4 a cell).
; Entry A16 I16; exit A16 I16. A, Y clobbered.
s3_arg: lda [bi_args],y
        sta t0
        iny
        iny
        lda [bi_args],y
        sta t0+2
        rts

; p0 = the bytes of t0 (a str or bytearray), A = how many; X = 0 for
; the pixels' TypeError, 2 for the palettes'.
; Entry A16 I16; exit A16 I16. A, Y clobbered.
s3_data:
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
        lda p0+2
        adc #0
        sta p0+2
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
        adc #0
        sta p0+2
        pla
        rts
@bad:   lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        cpx #0
        bne @pl
        ldx #ed_s3pxt & $FFFF
        jml ts_raise_fd_l
@pl:    ldx #ed_s3plt & $FFFF
        jml ts_raise_fd_l

; A = the beam's line, mod 256; carry set for lines 0-255 (the vertical
; count's ninth bit: $C02E is its high 8 bits, read first, so a line
; changing between the two reads can only read behind, never ahead).
; Entry A16 I16; exit A16 I16.
s3_line:
        lda f:$00C02E
        xba
        asl a
        xba
        and #$00FF
        rts

; Carry set when a key ends it: one in the keyboard or the type-ahead
; queue, taken; a Ctrl-C is left where it is for vm_poll.
; Entry A16 I16; exit A16 I16. A, m0 clobbered.
s3_key: M8
        lda f:kbd
        bpl @q
        and #$7F
        cmp #3
        beq @yes8
        sta f:kbdstrb
@yes8:  M16
        sec
        rts
@q:     M16
        lda f:kqhead            ; low byte the head, high byte the tail
        pha
        and #$00FF
        sta m0
        pla
        xba
        and #$00FF
        cmp m0
        beq @no
        ldx m0
        lda f:kqbuf,x
        and #$007F
        cmp #3
        beq @yes
        lda m0                  ; take it
        inc a
        and #$000F
        M8
        sta f:kqhead
        M16
@yes:   sec
        rts
@no:    clc
        rts

; The pixels (p2) to $E1:2000, the clock and vm_poll every 1,024 bytes
; (~1.3 ms: Ctrl-C works while it loads).
; Entry A16 I16, DBR = $FD; exit A16 I16, DBR = $FD. A, X, Y clobbered.
s3_pix:
        phb
        pea $E1E1
        plb
        plb
        ldy #$0000
@c:     lda [p2],y
        sta a:$2000,y
        iny
        iny
        tya
        and #$03FF
        bne @n
        phy
        lda p2
        pha
        lda p2+2
        pha
        jsr s3_tick
        pla
        sta p2+2
        pla
        sta p2
        ply
@n:     cpy #32000
        bne @c
        plb
        rts

; ---- the generator --------------------------------------------------------
; The code in bank $01 from the palettes (p1):
;   G0: head; lines 0-15's palettes (in the blank); wait for the blank's
;       last lines (256-261), then for line 0; tail.
;   G1: head; for k = 0..183: at each group of S3_GRP (k0 = k), wait
;       for line >= k0 + S3_GRP + 1; the palette line k used := line
;       k+16's; tail.
; Entry A16 I16, DBR = $FD; exit A16 I16. A, X, Y, m0, m1 clobbered.
s3_gen:
        ldx #S3_G0 & $FFFF
        jsr s3_head
        stz m1
@pre:   lda m1
        jsr s3_blk
        inc m1
        lda m1
        cmp #16
        bne @pre
        ldy #s3_tw & $FFFF      ; the blank's last lines,
        lda #S3_TWAIT
        jsr s3_tpl
        ldy #s3_aw & $FFFF      ; then line 0
        lda #S3_TWAIT
        jsr s3_tpl
        jsr s3_tail
        ldx #S3_G1 & $FFFF
        jsr s3_head
        stz m1
@k:     lda m1
        and #S3_GRP-1
        bne @nw
        ldy #s3_wt & $FFFF      ; wait for line k0 + S3_GRP + 1 (patched in)
        lda #S3_WAIT
        jsr s3_tpl
        lda m1
        clc
        adc #S3_GRP+1
        M8
        sta f:$010000-4,x
        M16
@nw:    lda m1
        clc
        adc #16
        jsr s3_blk
        inc m1
        lda m1
        cmp #184
        bne @k
s3_tail:
        ldy #s3_tl & $FFFF
        lda #S3_TAIL
        bra s3_tpl
s3_head:
        ldy #s3_hd & $FFFF
        lda #S3_HEAD
; Emit A bytes of the template at $FD:Y at $01:X.
s3_tpl: sta m0
@l:     M8
        lda a:0,y
        sta f:$010000,x
        M16
        inx
        iny
        dec m0
        bne @l
        rts

; Emit the pushes of line A's colours into its palette (15 - A mod 16),
; entries 15 down to 0; first, at palette 15, the stack on its top. The
; counter clock is sampled (never vm_poll: shadowing is off in here, and
; a raise would leave it so).
; Entry A16 I16; exit A16 I16. A, Y, m0 clobbered.
s3_blk:
        pha
        lda f:ig_mon
        beq @nt
        jsl ig_gtick_l
@nt:    lda 1,s
        and #$000F
        bne @push
        M8
        lda #$A9                ; lda #$9FFF
        sta f:$010000,x
        M16
        inx
        lda #$9FFF
        sta f:$010000,x
        inx
        inx
        M8
        lda #$1B                ; tcs
        sta f:$010000,x
        M16
        inx
@push:  pla                     ; entry 15's offset
        asl a
        asl a
        asl a
        asl a
        asl a
        clc
        adc #30
        tay
        lda #16
        sta m0
@p:     M8
        lda #$F4                ; pea
        sta f:$010000,x
        M16
        inx
        lda [p1],y
        sta f:$010000,x
        inx
        inx
        dey
        dey
        dec m0
        bne @p
        rts

; The templates. head: S and $C035 kept (before shadowing, so neither
; write reaches $E1), then SHR shadowing and RAMWRT on.
s3_hd:  .byte $3B                       ; tsc
        .byte $8F,s3_save & $FF,(s3_save >> 8) & $FF,s3_save >> 16
        .byte $E2,$20                   ; sep #$20
        .byte $AF,$35,$C0,$00           ; lda $00C035
        .byte $8F,s3_shad & $FF,(s3_shad >> 8) & $FF,s3_shad >> 16
        .byte $29,$F7                   ; and #$F7: shadow SHR
        .byte $8F,$35,$C0,$00           ; sta $00C035
        .byte $8F,$05,$C0,$00           ; sta $00C005: RAMWRT
        .byte $C2,$20                   ; rep #$20
; tail: S, RAMWRT, $C035 back; rtl.
s3_tl:  .byte $AF,s3_save & $FF,(s3_save >> 8) & $FF,s3_save >> 16
        .byte $1B                       ; tcs
        .byte $E2,$20
        .byte $8F,$04,$C0,$00           ; sta $00C004: RAMWRT off
        .byte $AF,s3_shad & $FF,(s3_shad >> 8) & $FF,s3_shad >> 16
        .byte $8F,$35,$C0,$00
        .byte $C2,$20
        .byte $6B                       ; rtl
; wait for the blank's last lines (256-261: the count's ninth bit 0).
s3_tw:  .byte $AF,$2E,$C0,$00           ; lda $00C02E
        .byte $EB,$0A                   ; xba; asl a
        .byte $B0,$F8                   ; bcs (back)
; wait for the picture's lines (the ninth bit 1 again: line 0).
s3_aw:  .byte $AF,$2E,$C0,$00
        .byte $EB,$0A
        .byte $90,$F8                   ; bcc (back)
; wait for line >= t (byte 13), in the picture's half (ninth bit 1).
s3_wt:  .byte $AF,$2E,$C0,$00
        .byte $EB,$0A,$EB               ; xba; asl a; xba
        .byte $29,$FF,$00               ; and #$00FF
        .byte $90,$F4                   ; bcc (back)
        .byte $C9,$00,$00               ; cmp #t
        .byte $90,$EF                   ; bcc (back)
s3_tend:
        .assert s3_tl - s3_hd = S3_HEAD && s3_tw - s3_tl = S3_TAIL, "show3200's head and tail"
        .assert s3_aw - s3_tw = S3_TWAIT && s3_wt - s3_aw = S3_TWAIT && s3_tend - s3_wt = S3_WAIT, "show3200's waits"

ed_s3pxn:   .byte "ValueError: show3200's pixels have ",5," bytes; they need 32000",0
ed_s3pln:   .byte "ValueError: show3200's palettes have ",5," bytes; they need 6400",0
ed_s3pxt:   .byte "TypeError: show3200's pixels must be a bytearray or str, not ",2,0
ed_s3plt:   .byte "TypeError: show3200's palettes must be a bytearray or str, not ",2,0
ed_s3frm:   .byte "ValueError: show3200's frames must be in range(0, 32768)",0
ed_s3multi: .byte "TypeError: ",1,"() got multiple values for argument '",8,"'",0
