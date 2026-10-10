; =====================================================================
; Builtins. Called by OP_CALL with bi_argc arguments at [bi_args] (the
; callee cell just below them); each returns its result in r0.
; Entry A16 I16; exit A16 I16; they may clobber anything but the VM
; registers and bi_args.
; =====================================================================

; In the order of bi_names (objects.s): builtin k is C_BUILTIN + 4k.
bi_table:
        .word bi_print & $FFFF, bi_len & $FFFF, bi_str & $FFFF
        .word bi_peek & $FFFF, bi_poke & $FFFF, bi_run & $FFFF
        .word bi_monitor & $FFFF, bi_range & $FFFF, bi_list & $FFFF
        .word bi_tuple & $FFFF, bi_slice & $FFFF, bi_dict & $FFFF
        .word bi_set & $FFFF, bi_frozenset & $FFFF, bi_hash & $FFFF
        .assert * - bi_table = BI_N * 2, "a builtin without a routine"
; Per builtin: 1 when it takes keyword arguments (methods.s kw_get).
bi_kwok: .byte 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0
        .assert * - bi_kwok = BI_N, "a builtin without its keyword flag"


; print(*args, sep=' ', end='\n', flush=False): str() of each, sep
; between them, then end. The keywords are checked first, so a bad one
; prints nothing.
bi_print:
        lda #C_NONE             ; the defaults
        sta f:pr_sep
        sta f:pr_end
        lda #$0000
        sta f:pr_sep+2
        sta f:pr_end+2
        lda f:bi_kwc
        beq @go
        lda #KW_N               ; (print's name, for the message)
        sta err_name
        ldx #kw_print & $FFFF
        jsr kw_only
        lda #MT_FIRST+J_SEP
        ldx #e_prsep & $FFFF
        jsr pr_kw
        bcc @nosep
        lda t0
        sta f:pr_sep
        lda t0+2
        sta f:pr_sep+2
@nosep: lda #MT_FIRST+J_END
        ldx #e_prend & $FFFF
        jsr pr_kw
        bcc @go
        lda t0
        sta f:pr_end
        lda t0+2
        sta f:pr_end+2
@go:    lda #$0000
        pha                     ; 1,s: the next argument
@arg:   lda 1,s
        cmp bi_argc
        beq @nl
        cmp #$0000
        beq @first
        ldx #$0000              ; the separator
        jsr pr_cell
        bcs @first
        lda #' '
        jsr ts_putc
@first: lda 1,s
        asl a
        asl a
        tay
        lda [bi_args],y
        sta t0
        iny
        iny
        lda [bi_args],y
        sta t0+2
        jsr ts_print_whole
        lda 1,s
        inc a
        sta 1,s
        bra @arg
@nl:    pla
        ldx #$0004              ; the end
        jsr pr_cell
        bcs ret_none
        lda #10
        jsr ts_putc
; r0 = None.
ret_none:
        lda #C_NONE
        sta r0
        stz r0+2
        rts

; Print str(t0) (ts_print_whole) or repr(t0) (ts_print_whole_repr). A
; heap object other than a str is built whole in the capture first, then
; printed, so an error part-way (a RecursionError) prints none of it, as
; CPython's does. classify-at-entry: what is printed can't be taken back.
; Entry A16 I16; exit A16 I16. A, X, Y, p2, m0 clobbered.
ts_print_whole:
        ldx #0
        bra pw_go
ts_print_whole_repr:
        ldx #2
pw_go:  phx
        jsr ts_type
        cmp #$FFFF
        beq @direct             ; an int or an immediate
        cmp #TY_STR
        beq @direct
        stz cap_n
        lda ts_flags
        ora #TSF_CAPTURE
        sta ts_flags
        plx
        jsr (pw_how,x)
        lda ts_flags
        and #$FFFF-TSF_CAPTURE
        sta ts_flags
        ldx #$0000
@out:   cpx cap_n
        beq @x
        lda f:cap_buf,x
        jsr ts_putc
        inx
        bra @out
@x:     rts
@direct:
        plx
        jmp (pw_how,x)
pw_how: .word ts_print_value & $FFFF, ts_print_repr & $FFFF

; Print print's separator (X = 0) or end (X = 4), a str: carry set; carry
; clear when it is the default (None), for the caller to print.
; Entry A16 I16; exit A16 I16. A, X, Y, p2 clobbered.
pr_cell:
        lda f:pr_sep,x
        sta t0
        lda f:pr_sep+2,x
        sta t0+2
        bne @str
        lda t0
        cmp #C_NONE
        bne @str
        clc
        rts
@str:   jsr ts_print_value
        sec
        rts

; len(x)
bi_len: lda bi_argc
        cmp #1
        beq @one
        sta err_n
        ldx #e_lenargs & $FFFF
        jmp ts_raise
@one:   jsr bi_arg0
        jsr ts_len
        bcc @nolen
        jmp int_tag             ; (m0)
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
        bcs @same
        lda #RS_CALL+BI_STR     ; restartable: it prints into the capture,
        ldx #2                  ; which abandoning discards
        jsr rs_set
        bra ts_str
@same:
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

; peek(address): the byte at a 24-bit address.
bi_peek:
        lda bi_argc
        cmp #1
        beq @one
        sta err_n
        ldx #e_peekargs & $FFFF
        jmp ts_raise
@one:   jsr bi_arg0
        jsr bi_address
        M8                      ; one byte: the next may be a soft switch
        lda [p0]
        M16
        and #$00FF
        sec
        rol a
        sta r0
        stz r0+2
        rts

; poke(address, byte): store a byte at a 24-bit address.
bi_poke:
        lda bi_argc
        cmp #2
        beq @two
        sta err_n
        ldx #e_pokeargs & $FFFF
        jmp ts_raise
@two:   jsr bi_arg0
        jsr bi_address
        ldy #4                  ; the byte
        lda [bi_args],y
        sta t0
        iny
        iny
        lda [bi_args],y
        sta t0+2
        jsr bi_int
        lda m0+2
        bne @range
        lda m0
        cmp #256
        bcs @range
        M8
        sta [p0]
        M16
        jmp ret_none
@range: ldx #e_byte & $FFFF
        jmp ts_raise

; p0 = the address in t0: an int from 0 to $FFFFFF.
; Entry A16 I16; exit A16 I16. A, X, Y, m0 clobbered.
bi_address:
        jsr bi_int
        lda m0+2
        cmp #$0100
        bcc @ok
        ldx #e_address & $FFFF
        jmp ts_raise
@ok:    sta p0+2
        lda m0
        sta p0
        rts

; m0 = the int in t0 (a bool counts); TypeError for anything else.
; Entry A16 I16; exit A16 I16. A, X clobbered.
bi_int: lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        lda t1                  ; ts_bool2int does t1 too: keep it
        pha
        lda t1+2
        pha
        jsr ts_bool2int
        pla
        sta t1+2
        pla
        sta t1
        lda t0
        lsr a
        bcs @int
        ldx #e_notint & $FFFF
        jmp ts_raise
@int:   jmp int_untag0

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
