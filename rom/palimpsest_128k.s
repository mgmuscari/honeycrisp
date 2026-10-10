; =====================================================================
; The 128 KB build (rom::image_128k): Palimpsest without Threadsnake,
; banks $FE-$FF, for ROM 01 boards, which take 128 KB (mailbox #35).
; Boot and the monitor's Y come here instead of Threadsnake: say why,
; and stay at the monitor. Emulation mode, as Palimpsest calls them.
; =====================================================================
        .org $FFEF00
ts_cold:
ts_enter:
        ldx #<msg_nots
        ldy #>msg_nots
        jsr puts
        jml monitor & $FFFF     ; at its bank-0 address, as the monitor runs
msg_nots:
        .byte "THREADSNAKE NEEDS A 256K ROM",13,0
msg_hint:                       ; (the banner's last line)
        .byte 13,0
