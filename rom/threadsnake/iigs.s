; =====================================================================
; The iigs module (T6b): the machine's own calls, flat functions in
; Applesoft's spirit. Bank $FF below $C100, after prodos.s; its routines
; run with DBR = $FF, entered from $FE's half (modules.s bi_text and
; the rest, which check the arguments) through the LONG veneers here.
;
; Each native is a builtin named <text> (defs.s IG_N, objects.s ig_names), which no
; program can spell; the module's source binds each under its public
; name, so iigs.text is the builtin itself (no Python frame) and text
; alone is a NameError in __main__.
; =====================================================================

        LONG ig_text_l, ig_text
        LONG ig_shr_l, ig_shr
        LONG ig_palette_l, ig_palette
        LONG ig_scb_l, ig_scb
        LONG ig_clear_l, ig_clear

; The module's source (prodos.s bm_tab entry 3), compiled as the driver's
; is: its <names> are names.
bm_iigs:
        .byte "text = <text>",10
        .byte "shr = <shr>",10
        .byte "palette = <palette>",10
        .byte "scb = <scb>",10
        .byte "clear = <clear>",10
        .byte 0

; Super hi-res memory, $E1 (long, always: DBR stays $FF).
IG_PIX     = $E12000        ; 200 lines of 160 bytes
IG_SCB     = $E19D00        ; a control byte per line: bit 7 640, bits 0-3 the palette
IG_PAL     = $E19E00        ; 16 palettes of 16 entries, $0RGB
IG_NEWV    = $00C029        ; NEWVIDEO: bit 7 SHR, bit 6 linear

; The default palettes: 320's is the control panel's standard 16; 640's
; repeats black, blue, orange, white in each column group, so a colour
; 0-3 is the same wherever it lands.
ig_p320: .word $0000, $0777, $0841, $072C, $000F, $0080, $0F70, $0D00
        .word $0FA9, $0FF0, $00E0, $04DF, $0DAF, $078F, $0CCC, $0FFF
ig_p640: .word $0000, $000F, $0F70, $0FFF, $0000, $000F, $0F70, $0FFF
        .word $0000, $000F, $0F70, $0FFF, $0000, $000F, $0F70, $0FFF

; text(): text on (modules.s ig_textmode's, from $FF).
; Entry A16 I16; exit A16 I16. A clobbered.
ig_text:
        M8
        lda f:IG_NEWV
        and #$3F
        sta f:IG_NEWV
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

        .assert * <= $FFC100, "iigs.s runs into the slots' firmware space ($FF:C100, #3)"
