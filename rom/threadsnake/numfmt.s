; =====================================================================
; hex(x), oct(x), bin(x) (graphics U0: a NameError in Maddy's boids run,
; 2026-10-18). Bank $FF; $FE keeps each one's dispatch entry, a THUNK
; (modules.s), as the iigs natives do.
; =====================================================================

        LONG nf_hex_l, nf_hex
        LONG nf_oct_l, nf_oct
        LONG nf_bin_l, nf_bin

; x an int, or a bool as its 0 or 1 (anything else: $FE's bi_int, its
; TypeError, CPython's words), as CPython writes it: '-' for a negative,
; then 0x, 0o or 0b, then the digits, lowercase, no leading zeros. Built
; in the capture's buffer, then made a str ($FE's ts_str_cap).
; Entry A16 I16 (bi_args, bi_argc, err_name: the builtin), DBR = $FF;
; exit A16 I16, r0 the str. Everything but the VM registers clobbered.
nf_hex: ldx #4                  ; bits a digit
        lda #'x'
        bra nf_base
nf_oct: ldx #3
        lda #'o'
        bra nf_base
nf_bin: ldx #1
        lda #'b'
nf_base:
        sta t2                  ; t2 = the prefix's letter
        stx t2+2                ; t2+2 = bits a digit
        jsl bi_one_l            ; ("hex() takes exactly one argument (2 given)")
        lda [bi_args]           ; t0 = x
        sta t0
        ldy #2
        lda [bi_args],y
        sta t0+2
        lda t0
        lsr a
        bcs @tag
        jsl bi_int_l            ; (a bool: m0 = 0 or 1; TypeError for the rest)
        bra @val
@tag:   lda t0+2                ; m0 = n << 1 | 1, shifted back, signed
        cmp #$8000
        ror a
        sta m0+2
        lda t0
        ror a
        sta m0
@val:   stz cap_n
        lda m0+2                ; m0 = |x|, and its '-'
        bpl @pos
        lda #$0000
        sec
        sbc m0
        sta m0
        lda #$0000
        sbc m0+2
        sta m0+2
        lda #'-'
        jsr nf_put
@pos:   lda #'0'
        jsr nf_put
        lda t2
        jsr nf_put
        ; The digits, most significant first: 32 bits shifted out one at a
        ; time into m1; the first digit takes 32 mod bits of them (octal's
        ; 2), each after it bits. t1 = 1 once a digit isn't a leading 0.
        stz t1
        stz m1
        lda #32                 ; m1+2 = bits left in this digit
@mod:   cmp t2+2
        bcc @first
        sbc t2+2
        bra @mod
@first: tay                     ; (0: a whole digit)
        bne @fk
        lda t2+2
@fk:    sta m1+2
        ldx #32
@bit:   asl m0
        rol m0+2
        rol m1
        dec m1+2
        bne @next
        lda m1                  ; a digit
        ora t1
        beq @lead
        lda m1
        cmp #10
        bcc @dec
        adc #'a'-10-'0'-1       ; (carry set)
@dec:   adc #'0'
        jsr nf_put
        lda #1
        sta t1
@lead:  stz m1
        lda t2+2
        sta m1+2
@next:  dex
        bne @bit
        lda t1                  ; zero: '0'
        bne @str
        lda #'0'
        jsr nf_put
@str:   jsl ts_str_cap_l
        rts

; A's low byte onto the capture's buffer (at most 35 here: no check).
; Entry A16 I16; exit A16 I16. A clobbered.
nf_put: phx
        ldx cap_n
        M8
        sta f:cap_buf,x
        M16
        inc cap_n
        plx
        rts
