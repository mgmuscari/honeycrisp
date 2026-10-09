; =====================================================================
; The REPL: the `>>>` prompt, and where Threadsnake is entered.
; =====================================================================
        .org $FE0100

; Entered from the monitor's Y command: emulation mode, any registers.
; Never returns.
ts_enter:
        clc
        xce
        MX16
        lda #ts_stack
        tcs
        lda #ts_dp
        tcd
        phk
        plb                     ; DBR = $FE
        stz ts_flags
; The read-eval-print loop. A16 I16; never returns.
ts_repl:
        ldx #s_prompt & $FFFF
        jsr ts_puts
        jsl BR_GETLN
        M8
        ldx #$0000
@cmp:   lda f:inbuf,x
        and #$7F
        cmp s_run,x
        bne @next
        inx
        cpx #s_run_end - s_run
        bne @cmp
        M16
        ldx #s_hello & $FFFF
        jsr ts_puts
@next:  MX16
        bra ts_repl

s_prompt: .byte ">>> ",0
s_run:    .byte "run()",13
s_run_end:
s_hello:  .byte "hello",10,0

; ---- output ------------------------------------------------------------

; Print the zero-terminated string at $FE:X.
; Entry A16 I16; exit A16 I16. A and X clobbered.
ts_puts:
@l:     lda a:0,x
        and #$00FF
        beq @x
        jsr ts_putc
        inx
        bra @l
@x:     rts

; Print the ASCII character in A's low byte: to the screen through COUT
; (newline = Return), and to SCC channel B, unchanged, when TSF_SERIAL is
; set in ts_flags.
; Entry A16 I16; exit A16 I16. All registers preserved.
ts_putc:
        phx                     ; the bridge returns COUT's 8-bit X
        pha
        and #$00FF
        cmp #$000A
        bne @vis
        lda #$000D
@vis:   ora #$0080
        jsl BR_COUT
        lda ts_flags
        and #TSF_SERIAL
        beq @x
        M8
@w:     lda f:scc_bcmd
        and #SCC_TXEMPTY
        beq @w
        lda 1,s                 ; the character, as given (pushed A)
        sta f:scc_bdata
        M16
@x:     pla
        plx
        rts
