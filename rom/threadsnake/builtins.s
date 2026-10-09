; =====================================================================
; Builtins. Called by OP_CALL with bi_argc arguments at [bi_args] (the
; callee cell just below them); each returns its result in r0.
; Entry A16 I16; exit A16 I16; they may clobber anything but the VM
; registers and bi_args.
; =====================================================================

; In the order of bi_names (objects.s): builtin k is C_BUILTIN + 4k.
bi_table:
        .word bi_print & $FFFF, bi_todo & $FFFF, bi_todo & $FFFF
        .word bi_todo & $FFFF, bi_todo & $FFFF, bi_run & $FFFF
        .word bi_todo & $FFFF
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

; run(): compile the program buffer and run it as a fresh program (new
; globals). It runs as a call from the REPL's frame, so this does not
; return to OP_CALL.
bi_run:
        lda bi_argc
        bne bi_todo
        jsr nm_reset_globals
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
