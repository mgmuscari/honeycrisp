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
        .word bi_monitor_c & $FFFF, bi_range & $FFFF, bi_list & $FFFF
        .word bi_tuple & $FFFF, bi_slice & $FFFF, bi_dict & $FFFF
        .word bi_set & $FFFF, bi_frozenset & $FFFF, bi_hash & $FFFF
        .word bxv_sorted & $FFFF, bxv_reversed & $FFFF, bxv_enumerate & $FFFF
        .word bxv_zip & $FFFF, bxv_min & $FFFF, bxv_max & $FFFF, bxv_sum & $FFFF
        .word bxv_any & $FFFF, bxv_all & $FFFF, bi_abs & $FFFF
        .word bi_isinstance & $FFFF, bi_repr & $FFFF, bi_ord & $FFFF
        .word bi_chr & $FFFF, bi_id & $FFFF, bi_toint & $FFFF, bi_tobool & $FFFF
        .word bxv_keysort & $FFFF, bxv_mmempty & $FFFF, bxv_prelude & $FFFF
        .word bxv_detach & $FFFF, bi_iter & $FFFF, bi_next & $FFFF
        .word bi_type & $FFFF, bi_fromkeys & $FFFF
        .word bxv_exec & $FFFF, bxv_eval & $FFFF, bxv_compile & $FFFF
        .word bxv_pythia & $FFFF, bxv_py & $FFFF  ; (bxv_*: pythia.s and iters_fc.s, in $FC: seam.s)
        .word bi_orig & $FFFF, bi_isgen & $FFFF, bi_unpackerr & $FFFF
        .word bi_ziperr & $FFFF, bi_map & $FFFF, bi_filter & $FFFF   ; (gens.s)
        .word bxv_breakpoint & $FFFF    ; (pause.s)
        .word bxv_object & $FFFF, bxv_mkclass & $FFFF ; (classes.s)
        .word bxv_issubclass & $FFFF
        .word bxv_getattr & $FFFF, bxv_hasattr & $FFFF, bxv_setattr & $FFFF
        .word bxv_delattr & $FFFF
        .word bxv_super & $FFFF, bxv_objinit & $FFFF
        .word bxv_staticm & $FFFF, bxv_classm & $FFFF, bxv_property & $FFFF
        .word bxv_pgetter & $FFFF, bxv_psetter & $FFFF, bxv_pdeleter & $FFFF
        .word bxv_vars & $FFFF
        .word bxv_objeq & $FFFF, bxv_objne & $FFFF, bxv_objrepr & $FFFF, bxv_objstr & $FFFF
        .word bxv_rset & $FFFF, bxv_callable & $FFFF
        .word bxv_ht & $FFFF, bxv_objhash & $FFFF
        .word bxv_excinit & $FFFF, bxv_excstr & $FFFF ; (exc.s)
        .word bxv_keystr & $FFFF, bxv_format & $FFFF, bxv_ascii & $FFFF
        .word bxv_objfmt & $FFFF, bxv_asc & $FFFF, bxv_pmm & $FFFF, bxv_fsplit & $FFFF
        .word bi_globals & $FFFF        ; (modules.s)
        .word bi_open & $FFFF, bi_fread & $FFFF, bi_fcode & $FFFF ; (modules.s)
        .word bi_imp & $FFFF, bi_impstar & $FFFF, bi_sysmods & $FFFF, bi_syspath & $FFFF
        .word bi_tryread & $FFFF, bi_newmod & $FFFF, bi_compmod & $FFFF
        .word bi_modready & $FFFF, bi_initing & $FFFF ; (modules.s, U6)
        .word bi_bisrc & $FFFF, bi_findsrc & $FFFF ; (modules.s, U8, U8b)
        .word bi_fw & $FFFF             ; (modules.s, T7b U8)
        .word bi_save & $FFFF           ; (modules.s, T7b U9)
        .word bxv_dir & $FFFF, bxv_help & $FFFF, bxv_locals & $FFFF, bxv_sig & $FFFF ; (pause.s)
        .word bi_hex & $FFFF, bi_bin & $FFFF, bi_oct & $FFFF ; (numfmt.s, $FF: modules.s THUNKs)
        .word bi_bytearray & $FFFF      ; (bytearray.s, $FD: a modules.s THUNK)
        .word bi_input & $FFFF, bi_getline & $FFFF ; (gens.s; input.s, $FF: a modules.s THUNK)
        .word bi_text & $FFFF, bi_shr & $FFFF, bi_palette & $FFFF ; (the iigs module, T6b:
        .word bi_scb & $FFFF, bi_clear & $FFFF                    ; modules.s, iigs.s)
        .word bi_plot & $FFFF, bi_pixel & $FFFF, bi_line & $FFFF, bi_rect & $FFFF, bi_fill & $FFFF
        .word bi_hgr & $FFFF, bi_hplot & $FFFF, bi_hline & $FFFF, bi_mouse & $FFFF, bi_tone & $FFFF
        .word bi_note & $FFFF, bi_instr & $FFFF, bi_wavetab & $FFFF, bi_stop & $FFFF
        .word bi_play & $FFFF, bi_playing & $FFFF
        .word bi_vbl & $FFFF, bi_ticks & $FFFF ; (threadsnake-graphics U6)
        .word bi_blit & $FFFF, bi_copy & $FFFF ; (graphics U5, U6: blit.s)
        .word bi_sprite & $FFFF, bi_draw & $FFFF ; (graphics U8: sprite.s)
        .word bi_show3200 & $FFFF       ; (graphics U9: show3200.s)
        .word bi_listdir & $FFFF        ; (os.listdir: modules.s)
        .word bi_text_at & $FFFF, bi_font & $FFFF, bi_grab & $FFFF ; (text.s)
        .word bi_events & $FFFF, bi_wait & $FFFF ; (events.s)
        .word bi_clip & $FFFF           ; (iigs.clip: text.s)
        .word bi_serial & $FFFF         ; (iigs.serial: serial.s)
        .word bi_iikey & $FFFF          ; (iigs.key: input.s)
        .assert * - bi_table = BI_END * 2, "a builtin without a routine"
; Per builtin: 1 when it takes keyword arguments (methods.s kw_get).
bi_kwok: .byte 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0
        .byte 1, 0, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0
        .byte 0, 0, 0, 0, 0, 0, 0, 0
        .byte 1, 1, 0, 0, 0     ; (exec, eval: pythia.s ex_go refuses them)
        .byte 0, 0, 0, 0, 0, 0
        .byte 0
        .byte 0, 0, 0           ; object, <mkclass>, issubclass
        .byte 0, 0, 0, 0        ; getattr, hasattr, setattr, delattr
        .byte 0, 0              ; super, <objinit>
        .byte 0, 0, 1, 0, 0, 0  ; staticmethod .. <pdeleter> (property: #29.2)
        .byte 0                 ; vars
        .byte 0, 0, 0, 0        ; <objeq> .. <objstr>
        .byte 0, 0              ; <rset>, callable
        .byte 0, 0              ; <ht>, <objhash>
        .byte 0, 0              ; <excinit>, <excstr>
        .byte 0, 0, 0           ; <keystr>, format, ascii
        .byte 0, 0, 0, 0        ; <objfmt>, <asc>, <pmm>, <fsplit>
        .byte 0                 ; globals
        .byte 0, 0, 0           ; open, <fread>, <filecode>
        .byte 0, 0, 0, 0, 0, 0, 0, 0, 0 ; <imp> .. <initing>
        .byte 0, 0              ; <bisrc>, <findsrc>
        .byte 0                 ; <fw>
        .byte 0                 ; save
        .byte 0, 0, 0, 0        ; dir, help, locals, <sig>
        .byte 0, 0, 0           ; hex, bin, oct
        .byte 0                 ; bytearray
        .byte 0, 0              ; input, <getline>
        .byte 0, 1, 0, 0, 0     ; <text>, <shr> (mode=, clear=), <palette>, <scb>, <clear>
        .byte 0, 0, 0, 1, 0     ; <plot> .. <fill> (<rect>: xor=)
        .byte 0, 0, 0, 0, 0     ; <hgr>, <hplot>, <hline>, <mouse>, <tone>
        .byte 1, 1, 0, 1        ; <note> (frames=), <instrument> (wave=, vol=), <wavetable>, <stop> (v=)
        .byte 1, 1              ; <play> (v=, loop=), <playing> (v=)
        .byte 0, 0              ; <vbl>, <ticks>
        .byte 1, 0              ; <blit> (key=), <copy>
        .byte 1, 0              ; <sprite> (key=), <draw>
        .byte 1                 ; <show3200> (frames=)
        .byte 0                 ; <listdir>
        .byte 1, 0, 0           ; <text_at> (fg=, bg=, font=), <font>, <grab>
        .byte 0, 0              ; <events>, <wait>
        .byte 0                 ; <clip>
        .byte 0                 ; <serial>
        .byte 0                 ; <key>
        .assert * - bi_kwok = BI_END, "a builtin without its keyword flag"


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
@go:    lda #RS_CALL+BI_PRINT   ; restartable (U9): all of it, separators
        ldx #2                  ; and end too, is built in the capture
        jsr rs_set              ; first, so a frame needed part-way shows
        stz cap_n               ; nothing; a full capture is written out
        lda ts_flags            ; (ts_putc), and from there it isn't
        ora #TSF_CAPTURE
        sta ts_flags
        lda #$0001
        sta f:pr_flush
        lda #$0000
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
@first: lda cap_n                ; (what is before it, CPython has written
        sta f:pr_mark           ; when it fails: ts_raise_m)
        lda 1,s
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
        lda 1,s
        inc a
        sta 1,s
        bra @arg
@nl:    pla
        ldx #$0004              ; the end
        jsr pr_cell
        bcs @out
        lda #10
        jsr ts_putc
@out:   lda #$0000
        sta f:pr_flush
        jsr pr_wout
        jsr rs_clear
; r0 = None.
ret_none:
        lda #C_NONE
        sta r0
        stz r0+2
        rts

; A raise in print: what CPython had written before the argument that
; failed (pr_mark) is written out, the rest dropped.
; Entry A16 I16; exit A16 I16. A, X clobbered.
pr_part:
        lda f:pr_mark
        sta cap_n
        lda #$0000
        sta f:pr_flush
; Write out the capture, closing it (print's; ts_putc's when it fills).
; Entry A16 I16; exit A16 I16. A, X clobbered.
pr_wout: lda ts_flags
        and #$FFFF-TSF_CAPTURE
        sta ts_flags
        ldx #$0000
@o:     cpx cap_n
        beq @x
        lda f:cap_buf,x
        jsr ts_putc
        inx
        bra @o
@x:     stz cap_n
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
pw_go:  lda ts_flags            ; a capture open already: into it (#8.3)
        bit #TSF_CAPTURE
        bne @into
        phx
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
@into:  jmp (pw_how,x)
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
        ldx #ec_lenargs & $FFFF
        jmp ts_raise_fc
@one:   jsr bi_arg0
        jsr ts_len
        bcc @nolen
        jmp int_tag             ; (m0)
@nolen: jsr ts_type             ; an instance: its __len__ (dunders.s, U11)
        jsr ty_inst
        bne @nl
        jsl dn_lencall_l
        bcc @nl
        rts
@nl:    lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        ldx #ec_nolen & $FFFF
        jmp ts_raise_fc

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
        ldx #ec_strargs & $FFFF
        jmp ts_raise_fc
@one:   jsr bi_arg0
        jsr str_t0
        bcs @same
        jsr ts_type             ; an instance: its __str__ (or __repr__),
        jsr ty_inst             ; tail-called (dunders.s, U9)
        bne @nat
        lda #FRK_STR
        jsl dn_strof_l
        bcc @nat
        rts
@nat:   lda #RS_CALL+BI_STR     ; restartable: it prints into the capture,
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
        cmp #2                  ; peek(address, n): a bytearray (graphics
        bne @nargs              ; U4: bytearray.s)
        jsl bk_peek_l
        rts
@nargs: sta err_n
        ldx #ec_peekargs & $FFFF
        jmp ts_raise_fc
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
        ldx #ec_pokeargs & $FFFF
        jmp ts_raise_fc
@two:   ldy #4                  ; an int: the byte, at once
        lda [bi_args],y
        lsr a
        bcs @byte
        jsl bk_poke_l           ; poke(address, data): its bytes (graphics
        bcc @byte               ; U4: bytearray.s)
        rts
@byte:  jsr bi_arg0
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
@range: ldx #ec_byte & $FFFF
        jmp ts_raise_fc

; p0 = the address in t0: an int from 0 to $FFFFFF.
; Entry A16 I16; exit A16 I16. A, X, Y, m0 clobbered.
bi_address:
        jsr bi_int
        lda m0+2
        cmp #$0100
        bcc @ok
        ldx #ec_address & $FFFF
        jmp ts_raise_fc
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
        ldx #ec_notint & $FFFF
        jmp ts_raise_fc
@int:   jmp int_untag0

; monitor(): to Palimpsest's * monitor (its Y command comes back).
; monitor() as a builtin: not inside an agent's EXEC or EVAL, where no
; key can come (mailbox #93).
bi_monitor_c:
        jsr py_agent_code
        beq @mon
        ldx #ec_monexec & $FFFF
        jmp ts_raise_fc
@mon:   jsl ig_hush_l           ; (no voice under the monitor: U6a)
        lda #1                  ; (its Y unwinds the program: ts_enter)
        sta f:ts_inmon
        bra bi_monitor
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

; Z clear while an agent's code runs: its EXEC or EVAL (py_inexec), or
; what's left of it after the user's Ctrl-C (py_stop, #37's grace), so
; it can't take the machine (run(), monitor()) or reach the driver
; (pythia.s <py>, mailbox #46) on the way out (#38).
; Entry A16 I16; exit A16 I16. A clobbered.
py_agent_code:
        lda f:py_inexec
        ora f:py_stop
        rts

; run(source=None): compile the program buffer and run it as a fresh
; program (new globals), once the frames running now are left by a silent
; exit. A str source is put in the buffer first, so it is the program
; (save() then saves it): refused, with the buffer as it was, unless run()
; could run it.
bi_run:
        lda bi_argc
        cmp #2
        bcc @n
        sta err_n
        ldx #ec_runargs & $FFFF
        jmp ts_raise_fc
@n:     cmp #1
        bcc @go
        jsr bi_arg0             ; a str, without a NUL
        jsr str_t0
        bcs @str
        lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        ldx #ec_runsrc & $FFFF
        jmp ts_raise_fc
@str:   lda t0                  ; (p2 + k: its character k - 1)
        clc
        adc #5
        sta p2
        lda t0+2
        sta p2+2
        ldy #4
        lda [t0],y
        tay
@nul:   cpy #$0000
        beq @go
        lda [p2],y
        dey
        and #$00FF
        bne @nul
        ldx #ec_runnul & $FFFF
        jmp ts_raise_fc
@go:    jsr py_agent_code
        beq @exit
        ldx #ec_runexec & $FFFF
        jmp ts_raise_fc
@exit:  lda ts_flags            ; (compiling during a capture: refused
        and #TSF_CAPTURE        ; now, not after the exit)
        beq @run
        ldx #ec_capcompile & $FFFF
        jmp ts_raise_fc
@run:   lda bi_argc             ; the source into the buffer, ended by a 0
        beq @ex
        lda t0
        clc
        adc #6
        sta p1
        lda t0+2
        sta p1+2
        lda #ts_program & $FFFF
        sta p2
        lda #^ts_program
        sta p2+2
        ldy #4
        lda [t0],y
        pha
        jsr ts_copy
        ply
        M8
        lda #0
        sta [p2],y
        M16
@ex:    lda #EXT_RUN            ; every frame unwinds (their finallys run),
        jmp ts_exit             ; then the program (repl.s ts_rerun)

; ---- abs, isinstance, repr, ord, chr, id, int, bool --------------------------

; abs(x): an int's (a bool's) magnitude; TypeError for anything else.
bi_abs: jsr bi_one
        jsr bi_arg0
        jsr ts_bool2int
        lda t0
        lsr a
        bcc @bad
        jsr int_untag0
        lda m0+2
        bpl @pos
        jsr int_neg
@pos:   jmp int_tag             ; (abs(-2**30): OverflowError, 31 bits)
@bad:   lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        ldx #ec_abs & $FFFF
        jmp ts_raise_fc

; isinstance(obj, classinfo): classinfo a builtin type (or enumerate,
; zip, reversed), or a tuple of them, nested; CPython's TypeError at the
; first thing in it that is not one, if nothing before matched.
bi_isinstance:
        ldx #2
        ldy #2
        jsr bi_nargs
        lda #1
        jsr mt_arg
        lda t0
        sta t1
        lda t0+2
        sta t1+2
        jsr bi_arg0
        jsr is_check
        jmp ret_bool

; Carry set when t0 is an instance of t1 (as isinstance): t1 is a type
; (a builtin type, type, or another type's cell) and t0's type is it,
; or t1 is int and t0 a bool; or t1 is a tuple of those, nested. t0
; kept. Recursive on nested tuples (RecursionError when too deep).
; Entry A16 I16; exit A16 I16. A, X, Y, p2, t1, r0 clobbered.
is_check:
        tsc
        cmp #TS_STACK_LOW
        bcs @room
        ldx #ec_isdepth & $FFFF
        jmp ts_raise_fc
@bad:   ldx #ec_isarg & $FFFF
        jmp ts_raise_fc
@room:  lda t1+2
        beq @imm
        brl @tuple
@imm:   lda t1
        jsr ty_is_type          ; a type?
        bcc @bad
@leaf:  lda t1+2                ; t0's type
        pha
        lda t1
        pha
        jsr ts_typecell
        pla
        sta t1
        pla
        sta t1+2
        lda r0                  ; t1 itself: at once (#22)
        cmp t1
        bne @walk
        lda r0+2
        cmp t1+2
        bne @walk
        sec
        rts
@walk:  jsl cl_isa_l            ; is it t1, or under it? (classes.s: the
        rts                     ; builtin hierarchy as data, a class's MRO)
@tuple: jsr ts_type1
        cmp #TY_TUPLE
        beq @tup
        cmp #TY_CLASS
        beq @leaf
        brl @bad
@tup:
        lda t1+2                ; each item in turn
        pha
        lda t1
        pha                     ; 3,s: the tuple
        lda #$0000
        pha                     ; 1,s: the index
@l:     lda 3,s
        sta p2
        lda 5,s
        sta p2+2
        ldy #4
        lda [p2],y
        cmp 1,s
        beq @none
        lda 1,s
        asl a
        asl a
        adc #8
        tay
        lda [p2],y
        sta t1
        iny
        iny
        lda [p2],y
        sta t1+2
        jsr is_check
        bcs @found
        lda 1,s
        inc a
        sta 1,s
        bra @l
@found: pla
        pla
        pla
        sec
        rts
@none:  pla
        pla
        pla
        clc
        rts

; Carry set when the immediate cell A (high word 0) is a type: a builtin
; that is one (is_types), or C_TYPEX + 4k.
; Entry A16 I16; exit A16 I16. A, X clobbered.
ty_is_type:
        cmp #C_EXC
        bcs @exc
        cmp #C_TYPEX
        bcs @tx
        sec
        sbc #C_BUILTIN
        bcc @no
        cmp #BI_END*4
        bcs @no
        lsr a
        lsr a
        tax
        lda is_types,x
        and #$00FF
        beq @no
        sec
        rts
@tx:    cmp #C_TYPEX+TX_N*4
        bcs @no
        sec
        rts
@exc:   cmp #C_EXC+EX_N*4       ; an exception class
        bcc @yes
@no:    clc
        rts
@yes:   sec
        rts

; r0 = the type of t0, as a cell: a builtin type's (int, bool, str,
; list, ... range, slice, enumerate, zip, reversed, type), or C_TYPEX +
; 4 * TX_* for the rest (NoneType, function, an iterator's, a view's).
; Entry A16 I16; exit A16 I16. A, X, Y, p2 clobbered (t0 kept).
ts_typecell:
        stz r0+2
        lda t0
        lsr a
        bcc @nint
        lda #C_BUILTIN+4*BI_INT
        bra @r
@nint:  lda t0+2
        bne @heap
        lda t0                  ; an immediate
        ldx #C_TYPEX+4*TX_NONE
        cmp #C_NONE
        beq @rx
        ldx #C_BUILTIN+4*BI_BOOL
        cmp #C_FALSE
        beq @rx
        cmp #C_TRUE
        beq @rx
        ldx #C_TYPEX+4*TX_NOTIMPL
        cmp #C_NOTIMPL
        beq @rx
        ldx #C_TYPEX+4*TX_DESC
        cmp #C_TYPEX
        bcs @tytype
        cmp #C_METHOD
        bcs @rx
        jsr ty_is_type          ; a builtin: a type's type is type
        ldx #C_TYPEX+4*TX_BUILTIN
        bcc @rx
@tytype:
        ldx #C_BUILTIN+4*BI_TYPE
@rx:    txa
@r:     sta r0
        rts
@heap:  jsr ts_type
        cmp #TY_INST
        beq @inst
        cmp #TY_DESCR           ; a descriptor: staticmethod + its kind
        bne @nds
        ldy #DS_KIND
        lda [p2],y
        lsr a
        asl a
        asl a
        adc #C_BUILTIN+4*BI_STATICM
        bra @r
@nds:
        cmp #TY_BOUND           ; a Python function's bound method: method
        bne @nb
        ldy #6
        lda [p2],y
        beq @nb0
        lda #C_TYPEX+4*TX_METHOD
        bra @r
@nb0:   lda #TY_BOUND
@nb:
        cmp #TY_EXC             ; an exception: its class, as an
        beq @inst               ; instance's (EX_CLASS = IN_CLASS, U15)
        cmp #TY_ITER
        beq @iter
        cmp #TY_GEN
        beq @iter
        cmp #TY_VIEW
        beq @view
        asl a
        tax
        lda ty_tcells,x
        bra @r
@iter:  ldy #4                  ; an iterator: enumerate, zip and reversed
        lda [p2],y              ; are builtin types; the rest by kind
        asl a
        tax
        lda it_tcell,x
        bra @r
@view:  ldy #4
        lda [p2],y
        lsr a
        clc
        adc #TX_VIEW
        asl a
        asl a
        adc #C_TYPEX
        bra @r
@inst:  ldy #IN_CLASS+2         ; an instance: its class
        lda [p2],y
        sta r0+2
        ldy #IN_CLASS
        lda [p2],y
        bra @r

; Per heap type: its type cell.
ty_tcells:
        .word 0, C_BUILTIN+4*BI_STR, C_TYPEX+4*TX_CODE, C_TYPEX+4*TX_FUNC
        .word 0, C_BUILTIN+4*BI_RANGE, 0, C_BUILTIN+4*BI_LIST, 0
        .word C_BUILTIN+4*BI_TUPLE, C_BUILTIN+4*BI_SLICE, C_BUILTIN+4*BI_DICT
        .word C_BUILTIN+4*BI_SET, C_BUILTIN+4*BI_FROZENSET, 0
        .word C_TYPEX+4*TX_BUILTIN, 0, 0, 0, 0
        .word C_BUILTIN+4*BI_TYPE                   ; a class: type
        .word 0                                     ; (an instance: its class)
        .word C_BUILTIN+4*BI_SUPER
        .word 0                                     ; (a descriptor: its kind's)
        .word C_TYPEX+4*TX_MODULE                   ; a module (T6a U2)
        .word C_BUILTIN+4*BI_BYTEARRAY              ; (graphics U2)
        .word C_TYPEX+4*TX_SPRITE                   ; a sprite (graphics U8)
        .assert * - ty_tcells = TY_N * 2, "a heap type without its type cell"
; Per iterator kind: its type cell (enumerate, zip and reversed are
; builtins).
it_tcell:
        .word C_TYPEX+4*(TX_ITER+IT_RANGE), C_TYPEX+4*(TX_ITER+IT_LIST)
        .word C_TYPEX+4*(TX_ITER+IT_TUPLE), C_TYPEX+4*(TX_ITER+IT_STR)
        .word C_TYPEX+4*(TX_ITER+IT_DICT), C_TYPEX+4*(TX_ITER+IT_SET)
        .word C_TYPEX+4*(TX_ITER+IT_DVALUES), C_TYPEX+4*(TX_ITER+IT_DITEMS)
        .word C_BUILTIN+4*BI_ENUMERATE, C_BUILTIN+4*BI_ZIP
        .word C_BUILTIN+4*BI_REVERSED, C_TYPEX+4*(TX_ITER+IT_REVLIST)
        .word C_TYPEX+4*(TX_ITER+IT_RDICT), C_TYPEX+4*(TX_ITER+IT_RDVALUES)
        .word C_TYPEX+4*(TX_ITER+IT_RDITEMS), C_TYPEX+4*(TX_ITER+IT_GEN)
        .word C_TYPEX+4*(TX_ITER+IT_INST), C_TYPEX+4*(TX_ITER+IT_BYTES)
        .assert * - it_tcell = IT_N * 2, "an iterator kind without its type cell"

; The other types (C_TYPEX + 4k): their names.
TX_NONE    = 0
TX_FUNC    = 1
TX_BUILTIN = 2              ; builtin_function_or_method
TX_DESC    = 3              ; method_descriptor
TX_CODE    = 4
TX_VIEW    = 5              ; + the view's kind: dict_keys, _values, _items
TX_ITER    = 8              ; + the iterator's kind
TX_METHOD  = TX_ITER + IT_N ; a bound method of a Python function (T4)
TX_NOTIMPL = TX_METHOD + 1  ; NotImplementedType (T4 U7)
TX_MODULE  = TX_NOTIMPL + 1 ; module (T6a U2)
TX_SPRITE  = TX_MODULE + 1 ; sprite (graphics U8)
TX_N       = TX_SPRITE + 1
; Name of type cell C_TYPEX + 4A.
; Entry A16 I16; exit A16 I16. X = the name ($FE). A clobbered.
tx_name:
        ldx #ty_method & $FFFF
        cmp #TX_METHOD
        beq @x
        ldx #ty_notimpl & $FFFF
        cmp #TX_NOTIMPL
        beq @x
        ldx #ty_module & $FFFF
        cmp #TX_MODULE
        beq @x
        ldx #ty_sprite & $FFFF
        cmp #TX_SPRITE
        beq @x
        cmp #TX_ITER
        bcs @it
        cmp #TX_VIEW
        bcs @vw
        asl a
        tax
        lda tx_names,x
        tax
@x:     rts
@it:    sec
        sbc #TX_ITER
        asl a
        tax
        lda it_names,x
        tax
        rts
@vw:    sec
        sbc #TX_VIEW
        asl a
        tax
        lda vw_names,x
        tax
        rts
; Print the name of the type cell t0: a builtin type's, or C_TYPEX + 4k's
; (classes.s cl_bibase, U17b).
; Entry A16 I16; exit A16 I16. A, X, Y, p2 clobbered.
ty_putname:
        lda t0
        cmp #C_TYPEX
        bcs @tx
        jmp pr_biname
@tx:    sec
        sbc #C_TYPEX
        lsr a
        lsr a
        jsr tx_name
        jmp ts_puts
tx_names: .word ty_none & $FFFF, ty_function & $FFFF, ty_builtin & $FFFF
        .word ty_desc & $FFFF, ty_code & $FFFF
ty_desc: .byte "method_descriptor",0
ty_method: .byte "method",0
ty_notimpl: .byte "NotImplementedType",0

; type(x): x's type; type(name, bases, dict): a class (classes.s).
bi_type:
        lda bi_argc
        cmp #1
        beq @one
        cmp #3
        bne @n3
        jsl bi_type3_l
        rts
@n3:    ldx #ec_typeargs & $FFFF
        jmp ts_raise_fc
@one:   jsr bi_arg0
        jmp ts_typecell

; iter(x): an iterator over x (itself, for an iterator). iter(f,
; sentinel): a generator calling f until it gives the sentinel (gens.s).
bi_iter:
        ldx #1
        ldy #2
        jsr bi_nargs
        lda bi_argc
        cmp #2
        bne @one
        jmp bi_callit
@one:   jsr bi_arg0
        jsr ts_type             ; an instance: its __iter__, tail-called
        jsr ty_inst             ; (dunders.s, U10)
        bne @nat
        lda #FRK_ITERC
        jsl dn_itercall_l
        bcc @nat0
        rts
@nat0:  jsr bi_arg0
@nat:   jmp ts_iter

; next(iterator[, default]): its next item; at the end the default, or
; StopIteration. An iterator only: "'list' object is not an iterator".
bi_next:
        ldx #1
        ldy #2
        jsr bi_nargs
        jsr bi_arg0
        jsr ts_type
        cmp #TY_ITER
        beq @it
        cmp #TY_GEN
        beq @gen
        jsr ty_inst             ; an instance: its __next__, tail-called;
        bne @nit                ; with a default, prelude.s <next2> (U10)
        jsl dn_nextcall_l
        rts
@nit:   lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        ldx #ec_notiter2 & $FFFF
        jmp ts_raise_fc
@gen:   lda t0                  ; a generator: vm_done resumes it (gens.s)
        sta f:tc_fn
        lda t0+2
        sta f:tc_fn+2
        lda #C_NONE             ; (it is sent None)
        sta r0
        stz r0+2
        lda #GM_NEXT
        ldx bi_argc
        cpx #2
        bne @mode
        lda #1                  ; its default, kept in it meanwhile
        jsr mt_arg
        lda t0
        sta t1
        lda t0+2
        sta t1+2
        lda #0
        jsr mt_arg              ; (t0: the generator again)
        ldy #GN_DFLT
        lda t1
        sta [t0],y
        iny
        iny
        lda t1+2
        sta [t0],y
        lda #GM_NEXTD
@mode:  sta f:gn_mode
        rts
@it:    jsr ts_next
        bcs @x
        tax
        beq @end
        jmp ts_frame_needed
@end:   lda bi_argc
        cmp #2
        beq @dflt
        ldx #ec_stop & $FFFF
        jmp ts_raise_fc
@dflt:  lda #1
        jsr mt_arg
        lda t0
        sta r0
        lda t0+2
        sta r0+2
@x:     rts

; dict.fromkeys(iterable, value=None) (the hidden <fromkeys>, which
; LOAD_ATTR gives for dict.fromkeys): a new dict, each key of the
; iterable set to value, in order. classify-at-entry (it steps the
; iterable).
bi_fromkeys:
        ldx #1
        ldy #2
        jsr bi_nargs
        jsr bi_arg0             ; (an instance's __hash__: <hmap>, U14b;
        lda #BI_FROMKEYS        ; an iterator drained first)
        jsl bi_rs_l
        lda #TY_DICT            ; the dict, held
        jsr ht_new
        jsr p0_hold
        jsr bi_arg0
        jsr it_hold             ; its iterator, held
@l:     lda #0
        jsr hd_next
        bcc @x
        lda r0                  ; the key, held while the dict grows
        sta p0
        lda r0+2
        sta p0+2
        jsr gc_hold
        lda p0                  ; t1 = it
        sta t1
        lda p0+2
        sta t1+2
        lda #C_NONE             ; t2 = the value
        sta t2
        stz t2+2
        lda bi_argc
        cmp #2
        bcc @v
        lda t1+2
        pha
        lda t1
        pha
        lda #1
        jsr mt_arg
        lda t0
        sta t2
        lda t0+2
        sta t2+2
        pla
        sta t1
        pla
        sta t1+2
@v:     lda #2
        jsr hd_t0               ; t0 = the dict
        jsr dict_set
        jsr gc_drop
        bra @l
@x:     jsr gc_drop
        jsr st_newest
        jmp gc_drop


IS_INT     = $80
IS_BOOL    = $81
IS_TYPE    = $82            ; (type: the type of types)
IS_OBJECT  = $83            ; (object: everything is one)
IS_ITER    = $40            ; + the iterator kind
; Per builtin: the type isinstance tests for it (0: not a type).
is_types:
        .byte 0, 0, TY_STR, 0, 0, 0, 0, TY_RANGE, TY_LIST, TY_TUPLE
        .byte TY_SLICE, TY_DICT, TY_SET, TY_FROZENSET, 0
        .byte 0, IS_ITER+IT_REVSEQ, IS_ITER+IT_ENUM, IS_ITER+IT_ZIP
        .byte 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, IS_INT, IS_BOOL
        .byte 0, 0, 0, 0, 0, 0, IS_TYPE, 0
        .byte 0, 0, 0, 0, 0
        .byte 0, 0, 0, 0, 0, 0
        .byte 0
        .byte IS_OBJECT, 0, 0   ; object, <mkclass>, issubclass
        .byte 0, 0, 0, 0        ; getattr, hasattr, setattr, delattr
        .byte TY_SUPER, 0       ; super (a type), <objinit>
        .byte TY_DESCR, TY_DESCR, TY_DESCR, 0, 0, 0 ; (types) .. <pdeleter>
        .byte 0                 ; vars
        .byte 0, 0, 0, 0        ; <objeq> .. <objstr>
        .byte 0, 0              ; <rset>, callable
        .byte 0, 0              ; <ht>, <objhash>
        .byte 0, 0              ; <excinit>, <excstr>
        .byte 0, 0, 0           ; <keystr>, format, ascii
        .byte 0, 0, 0, 0        ; <objfmt>, <asc>, <pmm>, <fsplit>
        .byte 0                 ; globals
        .byte 0, 0, 0           ; open, <fread>, <filecode>
        .byte 0, 0, 0, 0, 0, 0, 0, 0, 0 ; <imp> .. <initing>
        .byte 0, 0              ; <bisrc>, <findsrc>
        .byte 0                 ; <fw>
        .byte 0                 ; save
        .byte 0, 0, 0, 0        ; dir, help, locals, <sig>
        .byte 0, 0, 0           ; hex, bin, oct
        .byte TY_BYTES          ; bytearray
        .byte 0, 0              ; input, <getline>
        .byte 0, 0, 0, 0, 0     ; <text> .. <clear>
        .byte 0, 0, 0, 0, 0     ; <plot> .. <fill>
        .byte 0, 0, 0, 0, 0     ; <hgr> .. <tone>
        .byte 0, 0, 0, 0        ; <note> .. <stop>
        .byte 0, 0              ; <play>, <playing>
        .byte 0, 0              ; <vbl>, <ticks>
        .byte 0, 0              ; <blit>, <copy>
        .byte 0, 0              ; <sprite>, <draw>
        .byte 0                 ; <show3200>
        .byte 0                 ; <listdir>
        .byte 0, 0, 0           ; <text_at>, <font>, <grab>
        .byte 0, 0              ; <events>, <wait>
        .byte 0                 ; <clip>
        .byte 0                 ; <serial>
        .byte 0                 ; <key>
        .assert * - is_types = BI_END, "a builtin without its isinstance type"

; repr(x): a new str of what printing x's repr prints. restartable, as
; str(): it prints into the capture, which abandoning discards.
bi_repr:
        jsr bi_one
        jsr bi_arg0
        jsr ts_type             ; an instance: its __repr__, tail-called
        jsr ty_inst             ; (dunders.s, U9)
        bne @nat
        lda #FRK_REPR
        jsl dn_strof_l
        bcc @nat
        rts
@nat:   lda #RS_CALL+BI_REPR
        ldx #2
        jsr rs_set
        stz cap_n
        lda ts_flags
        ora #TSF_CAPTURE
        sta ts_flags
        jsr ts_print_repr
        lda ts_flags
        and #$FFFF-TSF_CAPTURE
        sta ts_flags
        lda #$0000              ; (dn_strof's for repr() of an instance
        sta f:pr_nofr           ; without __repr__: done, U9b)
        jmp ts_str_cap

; ord(c): the byte of a one-character str.
bi_ord: jsr bi_one
        jsr bi_arg0
        jsr str_t0
        bcc @nstr
        ldy #4
        lda [p2],y
        cmp #1
        bne @len
        ldy #6
        lda [p2],y
        and #$00FF
        sec
        rol a
        sta r0
        stz r0+2
        rts
@len:   sta err_n
        ldx #ec_ordlen & $FFFF
        jmp ts_raise_fc
@nstr:  lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        ldx #ec_ordtype & $FFFF
        jmp ts_raise_fc

; chr(i): the one-byte str i, 0..255 (strs are bytes: a pinned
; deviation); CPython's ValueError outside its own range.
bi_chr: jsr bi_one
        jsr bi_arg0
        jsr bi_int
        lda m0+2
        bne @big
        lda m0
        cmp #256
        bcs @big
        jmp str_char
@big:   lda m0+2
        bmi @cpy
        cmp #$0011
        bcs @cpy
        ldx #ec_chr256 & $FFFF
        jmp ts_raise_fc
@cpy:   ldx #ec_chrrange & $FFFF
        jmp ts_raise_fc

; id(x): an object's address; an int is its own id (a pinned deviation).
bi_id:  jsr bi_one
        jsr bi_arg0
        lda t0
        lsr a
        bcs @int
        lda t0
        sta m0
        lda t0+2
        sta m0+2
        jmp int_tag
@int:   lda t0
        sta r0
        lda t0+2
        sta r0+2
        rts

; bool(x=False): True or False by x's truth.
bi_tobool:
        ldx #0
        ldy #1
        jsr bi_nargs
        lda bi_argc
        beq @f
        jsr bi_arg0
        jsr ts_type             ; an instance with __bool__ or __len__:
        jsr ty_inst             ; prelude.s <bool>(x) (dunders.s, U11)
        bne @t
        jsl dn_boolcall_l
        bcc @tt
        rts
@tt:    jsr bi_arg0
@t:     jsr ts_truth
        beq @f
        sec
        jmp ret_bool
@f:     clc
        jmp ret_bool

; int(x=0) / int(x, base=10): an int (a bool: 0 or 1), or the int a str
; spells (in_parse); in CPython's order of checks and its words.
bi_toint:
        ldx #0
        ldy #2
        jsr bi_nargs
        lda #2
        jsr bi_atmost
        ldx #kw_int & $FFFF
        jsr kw_only
        lda bi_argc
        cmp #2
        bcc @kwb
        lda #1
        jsr mt_arg
        bra @base
@kwb:   lda #MT_FIRST+J_BASE
        jsr kw_get
        bcs @base
        lda bi_argc
        bne @one
        lda #$0001              ; int(): 0
        sta r0
        stz r0+2
        rts
@one:   jsr bi_arg0
        jsr ts_bool2int
        lda t0
        lsr a
        bcc @nint
        lda t0
        sta r0
        lda t0+2
        sta r0+2
        rts
@nint:  jsr str_t0
        bcc @type
        lda #10
        jmp in_parse
@type:  lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        ldx #ec_inttype & $FFFF
        jmp ts_raise_fc
@base:  lda bi_argc
        bne @hasx
        ldx #ec_intmissing & $FFFF
        jmp ts_raise_fc
@hasx:  jsr bi_int              ; the base: an int, 0 or 2..36
        lda m0+2
        bne @badb
        lda m0
        beq @b0
        cmp #1
        beq @badb
        cmp #37
        bcs @badb
@b0:    pha
        jsr bi_arg0
        jsr str_t0
        bcs @parse
        ldx #ec_intbase & $FFFF
        jmp ts_raise_fc
@parse: pla
        jmp in_parse
@badb:  ldx #ec_intbadbase & $FFFF
        jmp ts_raise_fc

kw_int: .word MT_FIRST+J_BASE, 0

IN_DIG     = $01            ; in_parse's flags (t3): a digit seen,
IN_US      = $02            ; the last character an underscore,
IN_DEC0    = $04            ; base 0 read as decimal,
IN_LZ      = $08            ; ... and its first digit a 0
IN_BIG     = $10            ; past 31 bits

; r0 = the int the str t0 spells in base A (0: by its prefix), as
; CPython's int() reads it: whitespace around it, a sign, a 0x / 0o / 0b
; prefix (base 0, or the matching base), underscores between digits.
; ValueError "invalid literal for int() with base N: 'text'"; past 31
; bits, OverflowError.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
in_parse:
        sta m1
        stz m1+2
        sta err_n               ; (the base as given, for the message)
        jsr str_t0
        ldy #4
        lda [p2],y
        sta t2                  ; t2: the length
        lda p2
        clc
        adc #6
        sta p1
        lda p2+2
        adc #0
        sta p1+2
        stz t3                  ; the flags
        stz t2+2                ; 1: negative
        stz m0
        stz m0+2
        ldy #$0000
        jsr in_ws
        cpy t2
        bne @c0
        brl @bad
@c0:    lda [p1],y
        and #$00FF
        cmp #'+'
        beq @sign
        cmp #'-'
        bne @pfx
        inc t2+2
@sign:  iny
@pfx:   tya                     ; a prefix: 0 then x, o or b
        inc a
        cmp t2
        bcs @nopfx
        lda [p1],y
        and #$00FF
        cmp #'0'
        bne @nopfx
        iny
        lda [p1],y
        dey
        and #$00DF              ; (upper case)
        ldx #16
        cmp #'X'
        beq @pk
        ldx #8
        cmp #'O'
        beq @pk
        ldx #2
        cmp #'B'
        bne @nopfx
@pk:    lda m1                  ; base 0 takes any; another its own
        beq @take
        txa
        cmp m1
        bne @nopfx
@take:  stx m1
        iny
        iny
        bra @digits0
@nopfx: lda m1
        bne @digits
        lda #10
        sta m1
        lda #IN_DEC0
        tsb t3
@digits:
        lda #$0000              ; no prefix: an underscore can't lead
        bra @dgo
@digits0:
        lda #$0001              ; after a prefix: it can
@dgo:   pha                     ; 1,s: an underscore allowed now
@l:     cpy t2
        bne @c1
        brl @end
@c1:    lda [p1],y
        and #$00FF
        cmp #'_'
        bne @dig
        lda 1,s
        bne @c2
        brl @bad1
@c2:
        lda #$0000
        sta 1,s
        lda #IN_US
        tsb t3
        iny
        bra @l
@dig:   jsr in_digit            ; A = its value, or $FF
        cmp m1
        bcs @end
        pha
        lda #IN_US
        trb t3
        lda #$0001
        sta 3,s
        lda t3                  ; base 0 decimal: 0 first, then only 0s
        and #IN_DEC0
        beq @acc
        lda t3
        and #IN_DIG
        bne @lz
        lda 1,s
        bne @acc
        lda #IN_LZ
        tsb t3
        bra @acc
@lz:    lda t3
        and #IN_LZ
        beq @acc
        lda 1,s
        beq @acc
        pla
        bra @bad1
@acc:   lda #IN_DIG
        tsb t3
        lda t3
        and #IN_BIG
        bne @skip
        phy
        jsr umul32              ; m0 = m0 * base + the digit
        ply
        lda mp+4
        ora mp+6
        bne @big
        lda mp
        clc
        adc 1,s
        sta m0
        lda mp+2
        adc #0
        sta m0+2
        cmp #$4000              ; past 2^30: too big whatever the sign
        bcc @skip
        bne @big
        lda m0
        beq @skip
@big:   lda #IN_BIG
        tsb t3
@skip:  pla
        iny
        brl @l
@end:   pla
        lda t3                  ; a digit, and not an underscore last
        and #IN_US
        bne @bad
        lda t3
        and #IN_DIG
        beq @bad
        jsr in_ws
        cpy t2
        bne @bad
        lda t3
        and #IN_BIG
        bne @ovf
        lda t2+2
        beq @plus
        jsr int_neg
        jmp int_tag
@plus:  lda m0+2                ; 2^30 itself only negative
        cmp #$4000
        bcs @ovf
        jmp int_tag
@ovf:   ldx #ec_overflow & $FFFF
        jmp ts_raise_fc
@bad1:  pla
@bad:   jmp in_bad

; Y past the whitespace at [p1],y (t2 characters).
; Entry A16 I16; exit A16 I16. A clobbered.
in_ws:  cpy t2
        beq @x
        lda [p1],y
        and #$00FF
        jsl ss_isspace_l        ; (strings.s: bank $FC)
        bcc @x
        iny
        bra in_ws
@x:     rts

; A = the value of the digit or letter A (0-35), or $FF.
; Entry A16 I16; exit A16 I16.
in_digit:
        cmp #'0'
        bcc @no
        cmp #'9'+1
        bcs @alpha
        sbc #'0'-1              ; (carry clear: - '0')
        rts
@alpha: and #$00DF
        cmp #'A'
        bcc @no
        cmp #'Z'+1
        bcs @no
        sbc #'A'-11             ; (carry clear: - 'A' + 10)
        rts
@no:    lda #$00FF
        rts

; ValueError for the str t0, with at most 200 characters of its repr
; (CPython's %.200R). Printed piece by piece: the repr is captured first,
; then cut.
; Never returns.
in_bad: jsr ts_abandon
        stz cap_n
        lda ts_flags
        ora #TSF_CAPTURE
        sta ts_flags
        jsr ts_print_repr
        lda cap_n               ; its first 200 characters, onto the native
        cmp #200                ; stack (last first): the message goes to
        bcc @n                  ; ex_buf, which is cap_buf (defs.s)
        lda #200
@n:     tax
@p:     dex
        bmi @pd
        lda f:cap_buf,x
        and #$00FF
        pha
        bra @p
@pd:    lda cap_n
        cmp #200
        bcc @cnt
        lda #200
@cnt:   pha                     ; (how many)
        jsr ts_err_begin        ; (the capture ends)
        ldx #s_intlit & $FFFF
        jsr ts_puts
        lda err_n
        jsr ts_putdec
        lda #':'
        jsr ts_putc
        lda #' '
        jsr ts_putc
        plx
@l:     txa
        beq @x
        pla
        jsr ts_putc
        dex
        bra @l
@x:     jmp ts_err_end

s_intlit: .byte "ValueError: invalid literal for int() with base ",0
