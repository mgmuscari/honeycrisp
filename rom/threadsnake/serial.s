; =====================================================================
; The modem port (design honeycrisp-modem, U7): a native on the SCC's
; channel A, the IIgs's modem port, for the socket library (a disk
; library, pure Python: it does the AT dialogue). The line's state (RR0:
; DCD, CTS) and DTR (WR5) are a peek and two pokes of $C039 away, so they
; need no native. Bank $FF from $E000, after track.s, below the bridge.
; =====================================================================
        .a16
        .i16
SR_BUF_N   = 256            ; a read's most: CPython's recv(n) may give fewer
sr_buf     = $031600        ; a read's bytes, before its str (SR_BUF_N)
sr_p       = sr_buf + SR_BUF_N ; the bytes to send (long)
sr_n       = sr_p + 4       ; how many: to write, or read so far
sr_i       = sr_n + 2       ; written so far; then a read's most
sr_t0      = sr_i + 2       ; a read: ig_fc at its entry
sr_last    = sr_t0 + 2      ; a read: ig_fc at its last byte
SR_END     = sr_last + 2
        .assert SR_END <= $031800, "the modem port's state runs into the name lines"
SR_CMD     = $00C039        ; channel A's command register (RR0 at pointer 0)
SR_DATA    = $00C03B        ; and its data

        LONG sr_serial_l, sr_serial

; serial(data, n, ticks): data's bytes (a str's or a bytearray's) out of
; the modem port, each when the transmitter takes it (RR0 bit 2); then
; a str of the bytes the port has for us, at most n (and SR_BUF_N): it
; waits up to ticks frames for the first (0: a look), then takes bytes
; until n, or until two frames pass with none (the line has gone quiet).
; Nothing (or n = 0): ''. vm_poll whenever it waits (Ctrl-C, KILL, the
; frame clock). One native for both directions: one line in iigs's
; source and one help line, where $FF below $C100 and $FD are full.
; Entry A16 I16 (bi_args, bi_argc), DBR = $FF; exit A16 I16, r0 the str.
sr_serial:
        ldx #sr_spec & $FFFF
        jsr ig_args
        lda f:ig_v              ; data: a raw cell
        sta t0
        lda f:ig_vh
        sta t0+2
        jsr sr_bytes
        bcs @go
        ldx #ef_srdata & $FFFF
        jml ts_raise_ff_l
@go:    lda #$0000
        sta f:sr_i
@next:  lda f:sr_i
        cmp f:sr_n
        bcs sr_read
@wait:  M8
        lda f:SR_CMD
        M16
        and #$0004
        bne @put
        jsl vm_poll_l
        bra @wait
@put:   lda f:sr_p              ; (vm_poll may use p1: reloaded)
        sta p1
        lda f:sr_p+2
        sta p1+2
        lda f:sr_i
        tay
        M8
        lda [p1],y
        sta f:SR_DATA
        M16
        lda f:sr_i
        inc a
        sta f:sr_i
        bra @next

; serial's read half: ig_v+2 the most (n), ig_v+4 the frames (ticks).
sr_read:
        lda f:ig_v+2            ; n, at most SR_BUF_N
        cmp #SR_BUF_N+1
        bcc @n
        lda #SR_BUF_N
@n:     sta f:sr_i
        lda #$0000
        sta f:sr_n
        lda f:ig_fc
        sta f:sr_t0
@poll:  lda f:sr_n              ; n taken (or n = 0): done
        cmp f:sr_i
        bcs @done
        M8
        lda f:SR_CMD
        M16
        and #$0001
        beq @none
        M8                      ; a byte: into the buffer
        lda f:SR_DATA
        M16
        and #$00FF
        pha
        lda f:sr_n
        tax
        pla
        M8
        sta f:sr_buf,x
        M16
        inx
        txa
        sta f:sr_n
        lda f:ig_fc
        sta f:sr_last
        bra @poll
@none:  lda f:sr_n
        beq @first
        lda f:ig_fc             ; bytes taken: two quiet frames end it
        sec
        sbc f:sr_last
        cmp #2
        bcs @done
        bra @wait
@first: lda f:ig_fc             ; none yet: ticks frames
        sec
        sbc f:sr_t0
        cmp f:ig_v+4
        bcs @done
@wait:  jsl vm_poll_l
        bra @poll
@done:  lda f:sr_n
        jsl str_new_l           ; p0 = the str
        ldx #$0000
        ldy #6
@cp:    txa
        cmp f:sr_n
        bcs @r
        M8
        lda f:sr_buf,x
        sta [p0],y
        M16
        inx
        iny
        bra @cp
@r:     lda p0
        sta r0
        lda p0+2
        sta r0+2
        rts
; A str or bytearray t0: carry set, sr_p = its bytes (long), sr_n = how
; many; carry clear for anything else.
; Entry A16 I16; exit A16 I16. A, Y, p2 clobbered.
sr_bytes:
        lda t0+2
        beq @no
        sta p2+2
        lda t0
        sta p2
        and #$0003
        bne @no
        lda [p2]
        and #$00FF
        cmp #TY_STR
        beq @str
        cmp #TY_BYTES
        bne @no
        ldy #4                  ; a bytearray: +4 its length, +8 its data
        lda [p2],y              ; (a str whose length is the room)
        sta f:sr_n
        ldy #8
        lda [p2],y
        clc
        adc #6
        sta f:sr_p
        ldy #10
        lda [p2],y
        sta f:sr_p+2
        sec
        rts
@str:   ldy #4
        lda [p2],y
        sta f:sr_n
        lda p2
        clc
        adc #6
        sta f:sr_p
        lda p2+2
        sta f:sr_p+2
        sec
        rts
@no:    clc
        rts

sr_spec: .word 3, 3, 0
        .word 0, 0, 0, 0, 0     ; data: a raw cell (sr_bytes)
        .word 0, 0, 0, $8000, ef_srn & $FFFF
        .word 0, 0, 0, $8000, ef_srt & $FFFF
ef_srdata: .byte "TypeError: serial() takes a str or a bytearray",0
ef_srn:    .byte "ValueError: n must be in range(0, 32768)",0
ef_srt:    .byte "ValueError: ticks must be in range(0, 32768)",0

        .assert * <= $FFF000, "serial.s runs into the bridge"
