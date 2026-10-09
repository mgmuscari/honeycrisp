; =====================================================================
; Builtins. Called by OP_CALL with bi_argc arguments at [bi_args] (the
; callee cell just below them); each returns its result in r0.
; Entry A16 I16; exit A16 I16; they may clobber anything but the VM
; registers and bi_args.
; =====================================================================

; In the order of bi_names (objects.s): builtin k is C_BUILTIN + 4k.
bi_table:
        .word bi_print & $FFFF, bi_len & $FFFF, bi_str & $FFFF
        .word bi_todo & $FFFF, bi_todo & $FFFF, bi_run & $FFFF
        .word bi_monitor & $FFFF
        .assert * - bi_table = BI_N * 2, "a builtin without a routine"

; Not written yet.
bi_todo:
        ldx #e_todo & $FFFF
        jmp ts_raise

; print(*args): str() of each, separated by spaces, then a newline.
bi_print:
        ldx #$0000
@arg:   cpx bi_argc
        beq @nl
        cpx #$0000
        beq @first
        lda #' '
        jsr ts_putc
@first: phx
        txa
        asl a
        asl a
        tay
        lda [bi_args],y
        sta t0
        iny
        iny
        lda [bi_args],y
        sta t0+2
        jsr ts_print_value
        plx
        inx
        bra @arg
@nl:    lda #10
        jsr ts_putc
; r0 = None.
ret_none:
        lda #C_NONE
        sta r0
        stz r0+2
        rts

; len(s)
bi_len: lda bi_argc
        cmp #1
        beq @one
        sta err_n
        ldx #e_lenargs & $FFFF
        jmp ts_raise
@one:   jsr bi_arg0
        jsr str_t0
        bcc @nolen
        ldy #4
        lda [p2],y
        sec                     ; 16 bits unsigned -> an int cell
        rol a
        sta r0
        lda #$0000
        rol a
        sta r0+2
        rts
@nolen: lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        ldx #e_nolen & $FFFF
        jmp ts_raise

; t0 = the first argument.
; Entry A16 I16; exit A16 I16. A, Y clobbered.
bi_arg0:
        lda [bi_args]
        sta t0
        ldy #2
        lda [bi_args],y
        sta t0+2
        rts

; str(), str(x)
bi_str: lda bi_argc
        bne @arg
        lda #$0000
        jsr str_new
        jmp str_r0
@arg:   cmp #1
        beq @one
        sta err_n
        ldx #e_strargs & $FFFF
        jmp ts_raise
@one:   jsr bi_arg0
        jsr str_t0
        bcc ts_str
        lda t0
        sta r0
        lda t0+2
        sta r0+2
        rts

; r0 = a new str holding what printing t0 prints.
; Entry A16 I16; exit A16 I16.
ts_str: stz cap_n
        lda ts_flags
        ora #TSF_CAPTURE
        sta ts_flags
        jsr ts_print_value
        lda ts_flags
        and #$FFFF-TSF_CAPTURE
        sta ts_flags
; r0 = a new str of the cap_n characters in cap_buf.
; Entry A16 I16; exit A16 I16.
ts_str_cap:
        lda cap_n
        jsr str_new
        lda p0
        clc
        adc #6
        sta p2
        lda p0+2
        sta p2+2
        lda #cap_buf & $FFFF
        sta p1
        lda #^cap_buf
        sta p1+2
        lda cap_n
        jsr ts_copy
        jmp str_r0

; monitor(): to Palimpsest's * monitor (its Y command comes back).
bi_monitor:
        lda #$0000
        tcd
        lda #$01FF
        tcs
        pea $0000
        plb
        plb                     ; DBR = 0
        sec
        xce
        jml monitor & $FFFF     ; at its bank-0 address, as the monitor runs

; run(): compile the program buffer and run it as a fresh program (new
; globals). It runs as a call from the REPL's frame, so this does not
; return to OP_CALL.
bi_run:
        lda bi_argc
        beq @go
        sta err_n
        ldx #e_runargs & $FFFF
        jmp ts_raise
@go:    jsr nm_reset_globals
        jsr gc_collect          ; the old program's objects go (gc_free)
        lda #ts_program & $FFFF
        sta p1
        lda #^ts_program
        sta p1+2
        lda #CU_MODULE
        jsr cp_compile
        pla                     ; OP_CALL's jsr: the module's frame replaces it
        lda p0
        sta p1
        lda p0+2
        sta p1+2
        lda #RECURSION_LIMIT+1  ; the REPL's frame is not the program's
        sta vm_limit
        jmp vm_push
