; =====================================================================
; Pythia's driver (docs/design/pythia-palimpsest.md P3), in bank $FC:
; exec(), eval(), compile() and pythia(), and <py>(op, ...), the natives
; the driver is written with. The driver itself is Threadsnake source
; (py_driver, below), compiled the first time pythia() is called, never
; at boot; pythia() returns its namespace (a function with attributes:
; pythia().serve(), .ask(prompt), .agent(goal), .state()).
;
; The card (slot 4: registers $C0C0-$C0CF, the 2K mailbox page at $C800)
; is driven as slot/pythia.rs describes: requests in page 0 rung on the
; doorbell, the card's frames in page 1, one at a time. A session
; (py_live) selects the card in $C02D and has vm_poll watch its KILLED
; bit, so KILL stops any running code as Ctrl-C does. While an EXEC's or
; EVAL's code runs (py_inexec, from <py>(EXEC) to its PYDONE), what it
; prints is also kept (the capture, pl_tab's PL_PYBUF). An error that
; leaves its code ends the EXEC there (unwind.s ex_leftexec), and
; serve()'s except makes it the result (<py>(PY_EXERR)).
;
; Like strings.s it runs with DBR = $FC, reaches $FE through seam.s's
; long veneers, and keeps its messages in $FE (calls.s).
; =====================================================================

PY_CAP     = 2000           ; an EXEC's output kept for its result (bytes)
PY_C02D    = $00C02D
PY_PAYLOAD = 2039           ; slot/pythia.rs MAX_PAYLOAD
PL_PYTHIA  = 3              ; prelude.s's <pythia> and <reserve> (pl_tab),
PL_RESERVE = 4
PL_PYNS    = PL_LAST + 1    ; then the driver's namespace (0: not loaded)
PL_PYBUF   = PL_LAST + 2    ; and the capture (a str, PY_CAP long; 0: none)
PL_RSET    = PL_LAST + 3    ; dunders.s <rset>(): the objects being repr'd
        .assert PL_RSET + 1 = PL_N, "pl_tab's size"

; ---- exec, eval, compile, pythia ------------------------------------------

; exec(source[, globals[, locals]]) / eval(...): compile str source
; (statements / one expression) or take a code object, and run it; its
; frame replaces the call (a tail call), so its result arrives as the
; builtin's: None, or the expression's value. A str compiles into the
; module whose dict is globals (positional or keyword; T6a U2), else the
; caller's module. Deviations (pinned): a function's locals aren't seen;
; a locals other than None or the globals is refused; a code object runs
; in the module it was compiled in, so exec(code, d) for another d is
; refused; d gets no __builtins__.
bi_exec:
        lda #CU_MODULE
        ldx #e_execarg1 & $FFFF
        bra ex_go
bi_eval:
        lda #CU_EVAL
        ldx #e_evalarg1 & $FFFF
ex_go:  phx
        pha
        lda bi_argc
        bne @some
        lda 1,s                 ; none: exec's and eval's own words
        ldx #e_execnone & $FFFF
        cmp #CU_MODULE
        beq @e0
        ldx #e_evalnone & $FFFF
@e0:    jml ts_raise_l
@some:  ldx #1
        ldy #3
        jsl bi_nargs_l
        ldx #kw_globals & $FFFF ; (globals= only: locals= is the deviation's)
        jsl kw_only_l
        jsr ex_here             ; cp_gd: the caller's module, unless
        lda bi_argc             ; globals is given
        cmp #2
        bcc @kw
        lda #1
        jsr fc_arg
        bra @glob
@kw:    lda #KW_N+BI_GLOBALS
        jsl kw_get_l
        bcc @loc
@glob:  lda t0+2                ; None: the caller's; a dict: its
        bne @gobj
        lda t0
        cmp #C_NONE
        beq @loc
        bra @gbad
@gobj:  lda t0
        and #$0003
        bne @gbad
        lda [t0]
        and #$00FF
        cmp #TY_DICT
        bne @gbad
        lda t0
        sta f:cp_gd
        lda t0+2
        sta f:cp_gd+2
        jsl md_flag_l           ; (a module's namespace from now on: its
                                ; changes reach the global sites, U2, U3c)
@loc:   lda bi_argc             ; locals: None or the globals only
        cmp #3
        bcs @l3
        brl @src
@l3:    lda #2
        jsr fc_arg
        lda t0+2
        bne @lobj
        lda t0
        cmp #C_NONE
        beq @src
        bra @lbad               ; (an int, True: not a mapping)
@lobj:  lda t0
        and #$0003
        bne @lbad
        lda t0
        cmp f:cp_gd
        bne @ldev
        lda t0+2
        cmp f:cp_gd+2
        beq @src
@ldev:  ldx #ec_execglobals & $FFFF
        jml ts_raise_fc_l
@lbad:  lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        lda 1,s
        ldx #ec_execloc & $FFFF
        cmp #CU_MODULE
        beq @le
        ldx #ec_evalloc & $FFFF
@le:    jml ts_raise_fc_l
@gbad:  lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        lda 1,s
        ldx #ec_execglob & $FFFF
        cmp #CU_MODULE
        beq @ge
        ldx #ec_evalglob & $FFFF ; (eval: a sequence, which CPython counts
        lda t0+2                ; as a mapping, has its other words: str,
        beq @ge                 ; list, tuple, range)
        lda t0
        and #$0003
        bne @ge
        lda [t0]
        and #$00FF
        cmp #TY_STR
        beq @gm
        cmp #TY_LIST
        beq @gm
        cmp #TY_TUPLE
        beq @gm
        cmp #TY_RANGE
        bne @ge
@gm:    ldx #ec_evalglobm & $FFFF
@ge:    jml ts_raise_fc_l
@src:   lda #0
        jsr fc_arg
        pla
        plx
        jsr ex_code
        lda f:cp_gd+2           ; (a code object: compiled before, in its
        beq ex_tail             ; module; cp_gd unused, and must be the
        ldy #CO_GLOBALS+2       ; same, #5.1c)
        lda [p0],y
        cmp f:cp_gd+2
        bne @cdev
        ldy #CO_GLOBALS
        lda [p0],y
        cmp f:cp_gd
        beq @cok
@cdev:  ldx #ec_execcode & $FFFF
        jml ts_raise_fc_l
@cok:   lda #$0000
        sta f:cp_gd
        sta f:cp_gd+2
        jmp ex_tail
; cp_gd = the running code's module's dict (exec's, eval's, compile()'s
; default; T6a U2).
; Entry A16 I16; exit A16 I16. A, Y clobbered.
ex_here:
        ldy #CO_GLOBALS
        lda [vm_co],y
        sta f:cp_gd
        iny
        iny
        lda [vm_co],y
        sta f:cp_gd+2
        rts

; Tail-call the code object p0 (vm_tail runs it with no arguments).
; Entry A16 I16; exit A16 I16. A clobbered.
ex_tail:
        lda p0
        sta f:tc_fn
        lda p0+2
        sta f:tc_fn+2
        rts

; p0 = the code for source t0: a code object as it is; a str compiled as
; kind A (CU_*, maybe | CU_PYDONE); TypeError X otherwise.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
ex_code:
        pha
        phx
        lda t0+2
        beq @bad
        lda t0
        and #$0003
        bne @bad
        lda [t0]
        and #$00FF
        cmp #TY_CODE
        bne @nc
        ldy #CO_NARGS           ; (T7b U10a, #53 52.2: only a module's kind
        lda [t0],y              ; of code, as the verifier enters one: no
        and #$00FF              ; parameters, frees or yield; a function's
        ldy #CO_KWONLY          ; or a class body's needs its own frame)
        ora [t0],y
        and #$00FF
        bne @kind
        ldy #CO_NFREE
        lda [t0],y
        and #$00FF
        bne @kind
        ldy #CO_FLAGS
        lda [t0],y
        and #CF_GEN+CF_VARARGS+CF_VARKW
        bne @kind
        lda t0
        sta p0
        lda t0+2
        sta p0+2
        pla
        pla
        rts
@kind:  ldx #ec_execkind & $FFFF
        jml ts_raise_fc_l
@nc:    jsr fc_str_t0
        bcs @str
@bad:   plx
        lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        jml ts_raise_l
@str:   pla                     ; (the message)
        stz m1                  ; m1: leading blanks to skip (eval strips
        lda 1,s                 ; spaces and tabs, as CPython's does)
        and #$FFFF-CU_PYDONE-CU_PYVAL
        cmp #CU_EVAL
        bne @cp
        ldy #4
        lda [t0],y
        sta m1+2
        ldy #6
@sk:    lda m1
        cmp m1+2
        bcs @cp
        lda [t0],y
        and #$00FF
        cmp #' '
        beq @blank
        cmp #9
        bne @cp
@blank: inc m1
        iny
        bra @sk
@cp:    ldy #4                  ; a copy with a 0 after it, which the
        lda [t0],y              ; lexer wants, held while it compiles
        sec
        sbc m1
        inc a
        jsl str_new_l
        jsr fc_hold
        ldy #4
        lda [t0],y
        sec
        sbc m1
        tax                     ; X: the length (from the first non-blank)
        lda m1
        clc
        adc #6
        tay                     ; Y: the source's offset, Y - m1 the copy's
        M8
@c:     cpx #0
        beq @z
        lda [t0],y
        phy
        pha
        M16
        tya
        sec
        sbc m1
        tay
        M8
        pla
        sta [p0],y
        ply
        iny
        dex
        bra @c
@z:     M16
        tya
        sec
        sbc m1
        tay
        M8
        lda #0
        sta [p0],y
        M16
        lda p0
        clc
        adc #6
        sta p1
        lda p0+2
        sta p1+2
        pla                     ; the kind
        jsl cp_compile_l        ; p0 = the code
        jmp fc_drop

; compile(source, filename, mode): a code object; mode 'exec', 'eval' or
; 'single'. (It prints without CPython's address and line: a deviation.)
bi_compile:
        lda bi_argc
        cmp #3
        beq @three
        ldx #e_compfile & $FFFF
        cmp #2
        bne @e
        ldx #e_compmode & $FFFF
@e:     jml ts_raise_l
@three: lda #2                  ; the mode
        jsr fc_arg
        jsr fc_str_t0
        bcc @badmode
        lda #s_mexec & $FFFF
        jsr cm_is
        ldx #CU_MODULE
        bcs @ok
        lda #s_meval & $FFFF
        jsr cm_is
        ldx #CU_EVAL
        bcs @ok
        lda #s_msingle & $FFFF
        jsr cm_is
        ldx #CU_SINGLE
        bcs @ok
@badmode:
        ldx #ec_compmodev & $FFFF
        jml ts_raise_fc_l
@ok:    phx
        jsr ex_here             ; (it compiles into the caller's module)
        lda #0
        jsr fc_arg
        pla
        ldx #e_comparg1 & $FFFF
        jsr ex_code
        lda #$0000              ; (a code object given: unused)
        sta f:cp_gd
        sta f:cp_gd+2
        jmp fc_p0_r0
        .align 4                ; (a cell: its low bits 00)
s_pyname: NAMESTR 8, "<pythia>"     ; (the driver's module's name, T6a U2)
s_mexec: .byte 4,"exec"
s_meval: .byte 4,"eval"
s_msingle: .byte 6,"single"

; Carry set when the str p2 is the counted string at $FC:A.
; Entry A16 I16; exit A16 I16. A, X, Y, m0 clobbered.
cm_is:  tax
        lda a:0,x
        and #$00FF
        ldy #4
        cmp [p2],y
        bne @no
        sta m0                  ; (characters left)
        ldy #6
@l:     lda m0
        beq @yes
        lda a:1,x
        eor [p2],y
        and #$00FF
        bne @no
        inx
        iny
        dec m0
        bra @l
@yes:   sec
        rts
@no:    clc
        rts

; pythia(): the driver's namespace, compiled and run the first time
; (prelude.s's <pythia>: a tail call, since running it is Python).
bi_pythia:
        lda bi_argc
        beq @go
        sta err_n
        ldx #ec_pythiaargs & $FFFF
        jml ts_raise_fc_l
@go:    lda #C_NONE
        sta r0
        stz r0+2
        lda f:pl_tab+PL_PYTHIA*4
        sta f:tc_fn
        lda f:pl_tab+PL_PYTHIA*4+2
        sta f:tc_fn+2
        rts

; ---- <py>(op, ...): the driver's natives ----------------------------------

PY_NS      = 0              ; () the namespace, or None
PY_LOAD    = 1              ; () compile and run the driver (a tail call)
PY_SET     = 2              ; (ns) keep the namespace
PY_ATTACH  = 3              ; () a session: the card selected, KILL watched
PY_DETACH  = 4              ; () the session ends
PY_EXEC    = 5              ; (source, seq) run it, capturing (a tail call)
PY_EVAL    = 6              ; (source, seq) the same, for its value
PY_RESULT  = 7              ; (repr or None) the ExecResult for the capture
PY_WAIT    = 8              ; () the card's next frame: (seq, op, flags, payload)
PY_SEND    = 9              ; (op, payload) a request
PY_GLOBALS = 10             ; () [(name, value)] of the session's globals
PY_LASTOUT = 11             ; () what the last EXEC printed
PY_REPR    = 12             ; (value) its repr, cut at 60 characters (STATE's)
PY_PAUSE   = 13             ; () None, or the open pause (pause.s)
PY_FRAME   = 14             ; (i) its frame i
PY_STEER   = 15             ; (act, seq, frame, value) steer it: (value, ExecResult)
PY_CATCH   = 16             ; (names) the CATCH filter: True, or None
PY_EXERR   = 17             ; (e) the ExecResult of an EXEC e ended
PY_EVALV   = 18             ; (source, seq, frame) as PY_EVAL, but its value
                            ; (a steer's <expr>, P6c), not its repr
PY_OPS     = 19

; Gate 1 (mailbox #46): while an agent's code runs (builtins.s
; py_agent_code), every <py> call is refused, so its code can't reach the
; driver (ask(), agent(), serve(), state() or any later one) by any path.
bi_py:  jsl py_agent_code_l     ; (A survives the veneer; Z doesn't)
        cmp #0
        beq @ok
        ldx #ec_pydrv & $FFFF
        jml ts_raise_fc_l
@ok:    lda bi_argc
        beq @bad
        lda #0
        jsr fc_arg
        lda t0+2
        bne @bad
        lda t0
        lsr a
        bcc @bad
        cmp #PY_OPS
        bcs @bad
        asl a
        tax
        jmp (py_ops,x)
@bad:   ldx #ec_pyop & $FFFF
        jml ts_raise_fc_l
py_ops: .word py_ns & $FFFF, py_load & $FFFF, py_set & $FFFF
        .word py_attach & $FFFF, py_detach & $FFFF, py_ex & $FFFF
        .word py_ev & $FFFF, py_result & $FFFF, py_wait & $FFFF
        .word py_send & $FFFF, py_globals & $FFFF, py_lastout & $FFFF
        .word py_repr & $FFFF, py_pause & $FFFF, py_frame & $FFFF
        .word py_steer & $FFFF, py_catch & $FFFF, py_exerr & $FFFF
        .word py_evv & $FFFF
        .assert * - py_ops = PY_OPS * 2, "a <py> op without its routine"

py_ns:  lda f:pl_tab+PL_PYNS*4+2
        beq py_none
        sta r0+2
        lda f:pl_tab+PL_PYNS*4
        sta r0
        rts
py_none:
        lda #C_NONE
        sta r0
        stz r0+2
        rts

py_load:
        lda #s_pyname & $FFFF   ; (a module of its own, out of sys.modules:
        sta t1                  ; md_py, #5.1d)
        lda #^s_pyname
        sta t1+2
        jsl md_new_l
        lda t3
        sta f:md_py
        sta f:cp_gd
        lda t3+2
        sta f:md_py+2
        sta f:cp_gd+2
        lda ts_flags            ; (its <names> are names; its code is the
        ora #TSF_PRELUDE|TSF_DRIVER ; driver's, CF_DRIVER: pause.s)
        sta ts_flags
        lda #py_driver & $FFFF
        sta p1
        lda #^py_driver
        sta p1+2
        lda #CU_MODULE
        jsl cp_compile_l
        lda ts_flags
        and #$FFFF-TSF_PRELUDE-TSF_DRIVER
        sta ts_flags
        jmp ex_tail

py_set: lda #1
        jsr fc_arg
        lda t0
        sta f:pl_tab+PL_PYNS*4
        lda t0+2
        sta f:pl_tab+PL_PYNS*4+2
        jmp py_none

py_attach:
        lda f:py_live
        beq @off
        jmp py_none
@off:
        M8
        lda f:PY_C02D           ; slot 4: the card, not the internal port
        sta f:py_c2d
        ora #$10
        sta f:PY_C02D
        lda f:PY_DEV+$F         ; ID: 'P'
        cmp #'P'
        M16
        beq @card
        lda f:py_c2d
        and #$00FF
        M8
        sta f:PY_C02D
        M16
        ldx #ec_nocard & $FFFF
        jml ts_raise_fc_l
@card:  lda f:pl_tab+PL_PYBUF*4+2 ; the capture, once
        bne @buf
        lda #PY_CAP
        jsl str_new_l
        lda #$0000
        ldy #4
        sta [p0],y
        lda p0
        sta f:pl_tab+PL_PYBUF*4
        lda p0+2
        sta f:pl_tab+PL_PYBUF*4+2
@buf:   M8
        lda #$08                ; (the link-up event: seen)
        sta f:PY_DEV+4
        M16
        lda #$0001
        sta f:py_live
        jmp py_none

py_detach:
        lda f:py_live
        bne @on
        jmp py_none
@on:
        lda #1                  ; (a pause outside a session waits again:
        sta f:pz_back           ; repl.s py_atprompt)
        lda #$0000
        sta f:py_live
        sta f:py_cmask          ; (a CATCH filter ends with its session:
        sta f:py_cmask+2        ; mailbox #51)
        M8
        lda f:py_c2d
        sta f:PY_C02D
        M16
        jmp py_none

; (source, seq): run it, its output captured, an error in it its result.
; Its code is compiled before py_inexec is set: a compile error is the
; driver's to catch (Gate 1). That rests on "the compile never polls"
; (mailbox #60, pinned by rom.rs the_compile_never_polls): nothing in
; $FD or the constant folder reaches vm_poll, so a Ctrl-C pressed during
; the compile is taken at the code's first poll, in a session hard anyway
; (vm_poll, #65).
py_ex:  lda #CU_MODULE|CU_PYDONE
        bra pe_go
py_ev:  lda #CU_EVAL|CU_PYDONE
        bra pe_go
py_evv: lda #CU_EVAL|CU_PYDONE|CU_PYVAL
pe_go:  pha
        jsl py_undrive_l        ; (what's left of a driven one, a pause unwound
                                ; just now: this one is driven only if it says)
        lda bi_argc             ; <py>(5, source, seq, frame, 13): DRIVE's
        cmp #5
        bcc @nd
        lda #4
        jsr fc_arg
        lda t0
        cmp #13*2+1
        bne @nd
        lda #$0001
        sta f:py_dr
@nd:    lda 1,s
        and #$FFFF-CU_PYDONE-CU_PYVAL ; (its kind, and the frame that called: a
        sta f:py_kind           ; pause's boundary is the code's frame,
        lda vm_fp               ; this one's callee: pause.s)
        sta f:py_drv
        lda vm_fp+2
        sta f:py_drv+2
        lda #2                  ; the proposal's seq (an int cell)
        jsr fc_arg
        lda t0+2
        lsr a
        lda t0
        ror a
        sta f:py_seq
        lda f:pl_tab+PL_PYBUF*4 ; the capture: empty
        sta p2
        lda f:pl_tab+PL_PYBUF*4+2
        sta p2+2
        lda #$0000
        ldy #4
        sta [p2],y
        lda #$0000              ; (30 s from its code's start: vm_poll)
        sta f:py_ticks
        lda bi_argc             ; a pause's frame (P6: pause.s), or
        cmp #4                  ; the session's globals
        bcc @glob
        lda #3
        jsr fc_arg
        lda t0+2                ; (an int up to 65535)
        lsr a
        lda t0
        ror a
        cmp #$FFFF
        beq @glob
        jsr px_frame
        bcc @glob               ; (the driver asks only for one there is)
        lda p1
        sta f:py_tfr
        lda p1+2
        sta f:py_tfr+2
        ldy #FR_CODE
        lda [p1],y
        sta f:cp_frame
        ldy #FR_CODE+2
        lda [p1],y
        sta f:cp_frame+2
@glob:  jsr py_gmod             ; (the frame's module, or __main__'s:
        lda #1                  ; #5.1b)
        jsr fc_arg
        pla
        ldx #e_execarg1 & $FFFF
        jsr ex_code
        lda #$0000              ; (compiled: no frame for the next)
        sta f:cp_frame
        sta f:cp_frame+2
        lda f:py_dr             ; its code runs from here to PYDONE: 1, or
        inc a                   ; 2 driven, when input() reads (input.s) (a
        sta f:py_inexec         ; compile error is the driver's to catch,
        lda ts_flags            ; with <py> open to it: Gate 1, #46)
        ora #TSF_PYCAP
        sta ts_flags
        jmp ex_tail

; (repr or None): the result's data, an ExecResult: the capture (cut to
; fit), the repr (cut to fit, ending "...", mailbox #56), no error.
py_result:
        lda #1
        jsr fc_arg
        lda t0+2                ; (None: no repr)
        bne @r
        stz t0
@r:     jsr pr_sizes            ; A: the result's size; X the output's
        phx
        jsl str_new_l           ; p0: the result
        jsr fc_hold
        plx
        ldy #6
        jsr pr_out              ; output: len16 + bytes (X of them)
        lda t0+2
        beq @nor
        jsr pr_rlen             ; repr: len16 + bytes
        jsr pr_word
        tax
        lda #6
        sta m0
@rc:    cpx #0
        beq @err
        phy
        ldy m0
        lda [t0],y
        ply
        M8
        sta [p0],y
        M16
        iny
        inc m0
        dex
        bra @rc
@nor:   lda #0                  ; no repr: its length 0, then the error's
        jsr pr_word             ; (str_new_l doesn't clear: unwritten, it
        bra @whole              ; was whatever the heap had there)
@err:   phy
        ldy #4                  ; cut?
        lda [t0],y
        ply
        cmp #PR_ROOM+1
        bcc @whole
        lda #'.'|('.'<<8)
        dey
        dey
        sta [p0],y
        dey
        sta [p0],y
        iny
        iny
        iny
@whole: lda #0                  ; no error
        jsr pr_word
        jsr fc_drop
        jmp fc_p0_r0

; A = the size of the ExecResult for the capture and the repr t0 (t0 = 0:
; none); X = how much of the output fits in a RESULT with it.
; Entry A16 I16; exit A16 I16. Y, p2 clobbered.
PR_ROOM = PY_PAYLOAD-4-6        ; (the frame's: three len16 fields)
pr_sizes:
        lda #0
        ldx t0+2
        beq @n
        jsr pr_rlen
@n:     sta m1                  ; the repr's length
        lda #PR_ROOM            ; room for the output
        sec
        sbc m1
        bcs @room
        lda #0
@room:  sta m1+2
        jsr pc_len              ; the output's
        cmp m1+2
        bcc @fits
        lda m1+2
@fits:  tax
        clc
        adc m1
        adc #6
        rts

; A = the repr t0's length, cut to the frame's room.
; Entry A16 I16; exit A16 I16. Y kept.
pr_rlen:
        phy
        ldy #4
        lda [t0],y
        ply
        cmp #PR_ROOM+1
        bcc @x
        lda #PR_ROOM
@x:     rts

; Put the word A at [p0],y (Y += 2). A kept.
; Entry A16 I16; exit A16 I16.
pr_word:
        sta [p0],y
        iny
        iny
        rts

; The first X bytes of the capture at [p0],y, after their length.
; Entry A16 I16; exit A16 I16. A, X clobbered; Y moves past them.
pr_out: txa
        jsr pr_word
        jsr pc_ptr              ; p2: the capture
        lda #6
        sta m0
@c:     cpx #0
        beq @x
        phy
        ldy m0
        lda [p2],y
        ply
        M8
        sta [p0],y
        M16
        iny
        inc m0
        dex
        bra @c
@x:     rts

; p2 = the capture.
; Entry A16 I16; exit A16 I16. A clobbered.
pc_ptr: lda f:pl_tab+PL_PYBUF*4
        sta p2
        lda f:pl_tab+PL_PYBUF*4+2
        sta p2+2
        rts

; A = the capture's length (0: none).
; Entry A16 I16; exit A16 I16. Y, p2 clobbered.
pc_len: jsr pc_ptr
        lda p2+2
        beq @x
        ldy #4
        lda [p2],y
@x:     rts

; (value): its repr, native and cut at 60 characters (calls.s
; ts_brepr), so STATE runs no code and can't recurse past its budget.
py_repr:
        lda #1
        jsr fc_arg
        jsl ts_brepr_l
        rts

py_lastout:
        jsr pc_len
        jsl str_new_l
        jsr pc_ptr
        ldy #4
        lda [p0],y
        tax
        ldy #6
        M8
@c:     cpx #0
        beq @x
        lda [p2],y
        sta [p0],y
        iny
        dex
        bra @c
@x:     M16
        jmp fc_p0_r0

; ---- the mailbox ---------------------------------------------------------

; () the card's next frame, waited for: (seq, op, flags, payload). Ctrl-C
; and KILL stop the wait (vm_poll); the link-up event is acknowledged.
py_wait:
        jsl py_undrive_l        ; (a driven EXEC's over)
@w:     jsl vm_poll_l
        M8
        lda f:PY_DEV+4          ; CAUSE
        M16
        and #$00FF
        bit #$0008              ; the link-up event: seen
        beq @nl
        pha
        lda #$0008
        M8
        sta f:PY_DEV+4
        M16
        pla
@nl:    and #$0007              ; a frame in page 1?
        beq @w
        pha                     ; 3,s: its CAUSE bits, to acknowledge
        jsr mb_page1
        ldy #4                  ; its payload, a str
        jsr mb_word
        cmp #PY_PAYLOAD+1
        bcc @len
        lda #PY_PAYLOAD
@len:   pha                     ; 1,s: its length
        jsl str_new_l
        jsr fc_hold
        lda 1,s
        tax
        ldy #6
        lda #8
        sta m0
@c:     cpx #0
        beq @got
        phx
        ldx m0
        M8                      ; (a byte: a word's read of a full page's
        lda f:PY_MBOX,x         ; last byte would touch $CFFF, releasing
        plx                     ; the window before the header is read)
        sta [p0],y
        M16
        iny
        inc m0
        dex
        bra @c
@got:   lda #4                  ; the tuple, filled before more allocation
        jsl tp_new_l
        ldy #0                  ; seq
        jsr mb_word
        ldy #8
        jsr pw_int
        ldy #2                  ; op
        jsr mb_word
        and #$00FF
        ldy #12
        jsr pw_int
        ldy #2                  ; flags (the low nibble)
        jsr mb_word
        xba
        and #$000F
        ldy #16
        jsr pw_int
        M8                      ; (all read: the $C800 window back to the
        lda f:$00CFFF           ; ROM, whose tables live there; #93)
        M16
        jsr pg_list             ; the payload (the newest hold)
        ldy #20
        lda p1
        sta [p0],y
        iny
        iny
        lda p1+2
        sta [p0],y
        pla
        pla                     ; acknowledge: the card posts the next
        M8
        sta f:PY_DEV+4
        M16
        jsr fc_drop
        jmp fc_p0_r0

; The int cell for A (0-65535) at [p0],y.
; Entry A16 I16; exit A16 I16. A, Y clobbered.
pw_int: asl a
        ora #$0001
        sta [p0],y
        iny
        iny
        lda #$0000
        rol a
        sta [p0],y
        rts

; Page 1 in the window (the card's frames), slot 4 owning $C800.
; Entry A16 I16; exit A16 I16. A clobbered.
mb_page1:
        M8
        lda f:PY_IOSEL
        lda #1
        sta f:PY_DEV+3
        M16
        rts

; A = the mailbox's word at Y.
; Entry A16 I16; exit A16 I16. X kept.
mb_word:
        phx
        tyx
        lda f:PY_MBOX,x
        plx
        rts


; (op, payload): a request in page 0, rung on the doorbell.
py_send:
        lda #1
        jsr fc_arg
        lda t0
        lsr a
        and #$00FF
        pha                     ; 3,s: the op
        lda #2
        jsr fc_arg              ; t0: the payload (a str)
        ldy #4
        lda [t0],y
        cmp #PY_PAYLOAD+1
        bcc @n
        lda #PY_PAYLOAD
@n:     pha                     ; 1,s: its length
        jsr mb_begin
        ldx #0
@c:     txa
        cmp 1,s
        bcs @end
        txy
        iny
        iny
        iny
        iny
        iny
        iny
        lda [t0],y
        and #$00FF
        jsr mb_put
        inx
        bra @c
@end:   pla
        pla
        jsr mb_end
        jmp py_none

; Start a request in page 0: no payload yet, its CRC's start.
; Entry A16 I16; exit A16 I16. A clobbered.
mb_begin:
        M8
        lda f:PY_IOSEL
        lda #0
        sta f:PY_DEV+3
        M16
        lda #$FFFF
        sta f:py_crc
        lda #$0000
        sta f:py_len
        rts

; The payload's next byte A, into the mailbox and the CRC
; (CRC-16/CCITT-FALSE, as slot/pythia.rs crc16).
; Entry A16 I16; exit A16 I16. A clobbered; X, Y kept.
mb_put: phx
        pha
        lda f:py_len
        cmp #PY_PAYLOAD
        bcs @full
        tax
        inc a
        sta f:py_len
        lda 1,s
        M8
        sta f:PY_MBOX+8,x
        M16
        xba                     ; crc ^= byte << 8
        and #$FF00
        eor f:py_crc
        ldx #8
@b:     asl a
        bcc @nx
        eor #$1021
@nx:    dex
        bne @b
        sta f:py_crc
@full:  pla
        plx
        rts

; End the request: its header (seq, op 3,s, flags, length, CRC), then the
; doorbell. A = the op.
; Entry A16 I16; exit A16 I16. A, X clobbered.
mb_end: pha
        lda f:py_mseq
        inc a
        sta f:py_mseq
        sta f:PY_MBOX
        lda 1,s
        and #$00FF
        ora #$1000              ; flags: header version 1, no LAST
        sta f:PY_MBOX+2
        lda f:py_len
        sta f:PY_MBOX+4
        lda f:py_crc
        sta f:PY_MBOX+6
        pla
        M8
        sta f:PY_DEV+2          ; DOORBELL
        lda f:$00CFFF           ; the $C800 window back to the ROM (#93)
        M16
        rts

; ---- the session's globals --------------------------------------------------

; () [(name, value)] of the globals a program bound, in its module's
; dict's order: the paused frame's module when a pause is open, else
; __main__'s (#5.1b); not __dunder__ names (__name__ ...).
py_globals:
        lda #0
        jsl ls_new_l
        jsr fc_hold             ; (the list)
        jsr py_gmod             ; (the dict: cp_gd, then held; cp_gd back
        lda f:cp_gd             ; to 0, as it is between compiles)
        sta p0
        lda f:cp_gd+2
        sta p0+2
        lda #$0000
        sta f:cp_gd
        sta f:cp_gd+2
        jsr fc_hold
        lda #$0000              ; 1,s: the next entry
        pha
@n:     jsr pg_dict             ; t3 = the dict
        lda 1,s
        ldy #6                  ; (its entries so far)
        cmp [t3],y
        bcc @one
        pla
        jsr fc_drop
        jsr pg_list
        lda p1
        sta r0
        lda p1+2
        sta r0+2
        jmp fc_drop
@one:   jsr pg_ent              ; [p2]+Y: its key
        lda [p2],y
        sta t0
        iny
        iny
        lda [p2],y
        sta t0+2
        beq @next               ; (deleted: 0; an immediate key)
        lda t0
        and #$0003
        bne @next
        lda [t0]
        and #$00FF
        cmp #TY_STR
        bne @next
        ldy #4                  ; __name__ and the like: not listed
        lda [t0],y
        cmp #2
        bcc @list
        ldy #6
        lda [t0],y
        cmp #$5F5F
        beq @next
@list:
        lda #2                  ; (name str, value)
        jsl tp_new_l
        lda 1,s                 ; (the entry again: after the allocation)
        jsr pg_ent
        ldx #8
@c:     lda [p2],y
        phy
        txy
        sta [p0],y
        ply
        iny
        iny
        inx
        inx
        cpx #16
        bne @c
        jsr fc_hold             ; (the tuple, while the list grows)
        lda p0
        sta t1
        lda p0+2
        sta t1+2
        lda f:gc_tmpn           ; p1 = the list, under the dict
        tax
        lda f:gc_tmp-12,x
        sta p1
        lda f:gc_tmp-10,x
        sta p1+2
        jsl ls_append_l
        jsr fc_drop
@next:  pla
        inc a
        pha
        brl @n

; p2 = the entries of py_globals' dict, Y = entry A's key's offset (4 +
; 12A + 4).
; Entry A16 I16; exit A16 I16. A, X, Y, t3, m0 clobbered.
pg_ent: asl a
        asl a
        sta m0
        asl a
        adc m0
        adc #8
        pha
        jsr pg_dict
        ldy #12
        lda [t3],y
        sta p2
        ldy #14
        lda [t3],y
        sta p2+2
        ply
        rts

; t3 = py_globals' dict (the hold above the list).
; Entry A16 I16; exit A16 I16. A, X clobbered.
pg_dict:
        lda f:gc_tmpn
        tax
        lda f:gc_tmp-4,x
        sta t3
        lda f:gc_tmp-2,x
        sta t3+2
        rts

; cp_gd = the dict of the module an agent's code runs in: the frame
; given's (cp_frame, its code), else, with a pause open, the paused
; chain's top frame's, else __main__'s (#5.1b).
; Entry A16 I16; exit A16 I16. A, Y, p2 clobbered.
py_gmod:
        lda f:cp_frame+2
        beq @pz
        sta p2+2
        lda f:cp_frame
        sta p2
        bra @code
@pz:    lda f:pz_open
        beq @main
        lda f:px_old+CX_FP
        sta p2
        lda f:px_old+CX_FP+2
        sta p2+2
        beq @main
        ldy #FR_CODE
        lda [p2],y
        tax
        ldy #FR_CODE+2
        lda [p2],y
        sta p2+2
        stx p2
@code:  ldy #CO_GLOBALS
        lda [p2],y
        sta f:cp_gd
        iny
        iny
        lda [p2],y
        sta f:cp_gd+2
        rts
@main:  lda f:md_main
        sta f:cp_gd
        lda f:md_main+2
        sta f:cp_gd+2
        rts

; p1 = the list being built (the newest hold).
; Entry A16 I16; exit A16 I16. A, X clobbered.
pg_list:
        lda f:gc_tmpn
        tax
        lda f:gc_tmp-4,x
        sta p1
        lda f:gc_tmp-2,x
        sta p1+2
        rts

; ---- an error in an EXEC's code: its result -------------------------------

; ---- the driver -----------------------------------------------------------
; Compiled the first time pythia() is called, with <names> lexing as
; names (TSF_PRELUDE): <drv> builds the namespace from its own nested
; functions (closures: nothing it needs is a global, which run() would
; clear), and hands it to <py>(PY_SET). serve() answers proposals: EXEC
; and EVAL run the code (<py>(PY_EXEC) and the rest) and reply with the
; ExecResult, STATE with state()'s text; other kinds are denied. The
; card's ops: PROMPT 1, GENERATE 2, RESULT 4, AGENT 6; TOKENS $81,
; PROPOSE $82, ERROR $83.
py_driver:
        .byte "def <drv>():",10
        .byte "\tdef send(op, data):",10
        .byte "\t\t<py>(9, op, data)",10
        .byte "\tdef prompt(t):",10                   ; (a frame holds 2039 bytes: a
        .byte "\t\tsend(1, t[:2039])",10              ; longer prompt goes in several,
        .byte "\t\tfor i in range(2039, len(t), 2039):",10 ; which the card joins)
        .byte "\t\t\tsend(1, t[i:i + 2039])",10
        .byte "\tdef cerr(p):",10                      ; (the card's ERROR, named: its
        .byte "\t\tc = ord(p[0])",10                  ; words are error::describe's)
        .byte "\t\tif c == 5:",10
        .byte "\t\t\treturn 'pythia: ' + p[1:]",10
        .byte "\t\tw = ('bad CRC', 'op mismatch', 'unknown op', 'request too long', 'backend failed', 'no such proposal', 'agent busy', 'bad header version', 'latched', 'cancelled', 'malformed request')",10
        .byte "\t\treturn 'pythia: card error ' + str(c) + (' (' + w[c - 1] + ')' if c > 0 and c <= len(w) else '')",10
        .byte "\tdef reply(seq, verdict, data, value=0):",10
        .byte "\t\tsend(4, chr(seq & 255) + chr(seq >> 8) + chr(verdict) + chr(value) + data)",10
        .byte "\tdef handle(f):",10
        .byte "\t\tseq, op, flags, p = f",10
        .byte "\t\tif op == 130:",10
        .byte "\t\t\tk = ord(p[0])",10
        .byte "\t\t\tif k == 7 or k == 8 or k == 13:",10
        .byte "\t\t\t\tfr = ord(p[1]) + 256 * ord(p[2])",10
        .byte "\t\t\t\tif fr != 65535 and not <py>(13):",10
        .byte "\t\t\t\t\treply(seq, 1, '', 4)",10
        .byte "\t\t\t\telif fr != 65535 and <py>(14, fr) is None:",10
        .byte "\t\t\t\t\treply(seq, 1, '', 5)",10
        .byte "\t\t\t\telse:",10
        .byte "\t\t\t\t\tif k != 8 and fr == 65535 and <py>(13) and not <py>(13)[4]:",10
        .byte "\t\t\t\t\t\t<py>(15, 0, seq)",10
        .byte "\t\t\t\t\ttry:",10                     ; no finally here, nor anything owed
        .byte "\t\t\t\t\t\tif k != 8:",10             ; after <py>(EXEC/EVAL): a steer's run
        .byte "\t\t\t\t\t\t\t<py>(5, p[5:], seq, fr, k)",10                ; drops this serve()
        .byte "\t\t\t\t\t\t\tr = <py>(7, None)",10                      ; (mailbox #28)
        .byte "\t\t\t\t\t\telse:",10
        .byte "\t\t\t\t\t\t\tr = <py>(7, <py>(6, p[5:], seq, fr))",10
        .byte "\t\t\t\t\texcept BaseException as e:",10
        .byte "\t\t\t\t\t\tr = <py>(17, e)",10
        .byte "\t\t\t\t\treply(seq, 0, r)",10
        .byte "\t\t\telif k == 9:",10
        .byte "\t\t\t\treply(seq, 0, state())",10
        .byte "\t\t\telif k == 10:",10
        .byte "\t\t\t\tif <py>(13):",10
        .byte "\t\t\t\t\treply(seq, 0, frames())",10
        .byte "\t\t\t\telse:",10
        .byte "\t\t\t\t\treply(seq, 1, '', 4)",10
        .byte "\t\t\telif k == 11:",10
        .byte "\t\t\t\ta = ord(p[1])",10
        .byte "\t\t\t\tfr = ord(p[2]) + 256 * ord(p[3])",10
        .byte "\t\t\t\tz = <py>(13)",10
        .byte "\t\t\t\tn = <py>(14, fr) if z and a > 1 else 0",10
        .byte "\t\t\t\tif not z:",10
        .byte "\t\t\t\t\treply(seq, 1, '', 4)",10
        .byte "\t\t\t\telif a > 4 or (a == 1) != (z[2] == 2):",10
        .byte "\t\t\t\t\treply(seq, 1, '', 6)",10
        .byte "\t\t\t\telif n is None:",10
        .byte "\t\t\t\t\treply(seq, 1, '', 5)",10
        .byte "\t\t\t\telif a == 4 and n[2]:",10
        .byte "\t\t\t\t\treply(seq, 1, '', 6)",10
        .byte "\t\t\t\telse:",10                   ; (return, raise: <expr> in frame N
        .byte "\t\t\t\t\ttry:",10                  ; first; if it raises, nothing is
        .byte "\t\t\t\t\t\tx = <py>(18, p[6:], seq, fr) if a == 2 or a == 3 else None",10
        .byte "\t\t\t\t\t\tv, d = <py>(15, a, seq, fr, x)",10               ; done: b0|b2, #62)
        .byte "\t\t\t\t\texcept BaseException as e:",10
        .byte "\t\t\t\t\t\tv, d = 5, <py>(17, e)",10
        .byte "\t\t\t\t\treply(seq, 0, d, v)",10
        .byte "\t\t\telif k == 12:",10
        .byte "\t\t\t\tif <py>(16, p[3:]):",10
        .byte "\t\t\t\t\treply(seq, 0, '')",10
        .byte "\t\t\t\telse:",10
        .byte "\t\t\t\t\treply(seq, 1, '', 7)",10
        .byte "\t\t\telse:",10
        .byte "\t\t\t\treply(seq, 1, '')",10
        .byte "\t\telif op == 129:",10
        .byte "\t\t\tprint(p, end='')",10
        .byte "\t\telif op == 131:",10
        .byte "\t\t\tprint(cerr(p))",10
        .byte "\tdef mode():",10
        .byte "\t\tif peek(0xC029) & 128:",10
        .byte "\t\t\treturn 'super hi-res'",10
        .byte "\t\tif peek(0xC01A) & 128:",10
        .byte "\t\t\treturn 'text'",10
        .byte "\t\tm = 'hires' if peek(0xC01D) & 128 else 'lores'",10
        .byte "\t\tif peek(0xC01B) & 128:",10
        .byte "\t\t\tm += ', mixed'",10
        .byte "\t\treturn m",10
        .byte "\tdef f16(s):",10
        .byte "\t\treturn chr(len(s) & 255) + chr(len(s) >> 8) + s",10
        .byte "\tdef state():",10
        .byte "\t\trest = f16(<py>(11)[:500]) + f16(mode())",10
        .byte "\t\tfor row in range(24):",10
        .byte "\t\t\ta = 0xE00400 + 128 * (row % 8) + 40 * (row // 8)",10
        .byte "\t\t\tline = ''",10
        .byte "\t\t\tfor c in range(40):",10
        .byte "\t\t\t\tb = peek(a + c) & 127",10
        .byte "\t\t\t\tif b < 32:",10
        .byte "\t\t\t\t\tb += 64",10
        .byte "\t\t\t\tline += chr(b)",10
        .byte "\t\t\trest += f16(line.rstrip())",10
        .byte "\t\troom = 2031 - len(rest)",10
        .byte "\t\tg = ''",10
        .byte "\t\tn = 0",10
        .byte "\t\ttotal = 0",10
        .byte "\t\tfor name, v in <py>(10):",10
        .byte "\t\t\ttotal += 1",10
        .byte "\t\t\te = f16(name) + f16(repr(type(v))[8:-2]) + f16(<py>(12, v))",10
        .byte "\t\t\tif len(e) <= room:",10
        .byte "\t\t\t\tg += e",10
        .byte "\t\t\t\troom -= len(e)",10
        .byte "\t\t\t\tn += 1",10
        .byte "\t\treturn chr(total & 255) + chr(total >> 8) + chr(n & 255) + chr(n >> 8) + g + rest",10
        .byte "\tdef frames():",10
        .byte "\t\tcls, msg, trig, total, out = <py>(13)",10
        .byte "\t\thead = f16(cls) + f16(msg) + chr(trig) + chr(total & 255) + chr(total >> 8)",10
        .byte "\t\troom = 2031 - len(head)",10
        .byte "\t\tbody = ''",10
        .byte "\t\tn = 0",10
        .byte "\t\twhile n < total:",10
        .byte "\t\t\tfn, line, fl, locs = <py>(14, n)",10
        .byte "\t\t\te = f16(fn) + chr(line & 255) + chr(line >> 8) + chr(fl) + chr(len(locs) & 255) + chr(len(locs) >> 8)",10
        .byte "\t\t\tif len(e) + 2 > room:",10
        .byte "\t\t\t\tbreak",10
        .byte "\t\t\troom -= len(e) + 2",10
        .byte "\t\t\tlb = ''",10
        .byte "\t\t\tg = 0",10
        .byte "\t\t\tfor name, v in locs:",10
        .byte "\t\t\t\tle = f16(name) + f16(repr(type(v))[8:-2]) + f16(<py>(12, v))",10
        .byte "\t\t\t\tif len(le) > room:",10
        .byte "\t\t\t\t\tbreak",10
        .byte "\t\t\t\tlb += le",10
        .byte "\t\t\t\troom -= len(le)",10
        .byte "\t\t\t\tg += 1",10
        .byte "\t\t\tbody += e + chr(g & 255) + chr(g >> 8) + lb",10
        .byte "\t\t\tn += 1",10
        .byte "\t\treturn head + chr(n & 255) + chr(n >> 8) + body",10
        .byte "\tdef done():",10
        .byte "\t\tif <py>(13) and not <py>(13)[4]:",10
        .byte "\t\t\t<py>(15, 255, 0)",10
        .byte "\t\t<py>(4)",10
        .byte "\tdef front():",10
        .byte "\t\tif peek(0xC029) & 128 or not peek(0xC01A) & 128:",10
        .byte "\t\t\tpoke(0xC029, peek(0xC029) & 127)",10
        .byte "\t\t\tpoke(0xC051, 0)",10
        .byte "\tdef serve():",10
        .byte "\t\t<py>(3)",10
        .byte "\t\tpoke(0xC0CA, 0)",10
        .byte "\t\twhile True:",10
        .byte "\t\t\tf = <py>(8)",10
        .byte "\t\t\tif f[1] == 129 and f[2] & 1:",10
        .byte "\t\t\t\tfront()",10
        .byte "\t\t\thandle(f)",10
        .byte "\t\t\tif f[1] == 131 or f[1] == 129 and f[2] & 1:",10
        .byte "\t\t\t\tif f[1] == 129:",10
        .byte "\t\t\t\t\tprint()",10
        .byte "\t\t\t\tdone()",10
        .byte "\t\t\t\treturn",10
        .byte "\tdef ask(q):",10
        .byte "\t\t<py>(3)",10
        .byte "\t\tprompt(q)",10
        .byte "\t\tsend(2, '')",10
        .byte "\t\ttext = ''",10
        .byte "\t\twhile True:",10
        .byte "\t\t\tseq, op, flags, p = <py>(8)",10
        .byte "\t\t\tif op == 129:",10
        .byte "\t\t\t\ttext += p",10
        .byte "\t\t\t\tif flags & 1:",10
        .byte "\t\t\t\t\tbreak",10
        .byte "\t\t\telif op == 131:",10
        .byte "\t\t\t\tbreak",10
        .byte "\t\t<py>(4)",10
        .byte "\t\treturn text",10
        .byte "\tdef agent(goal):",10
        .byte "\t\t<py>(3)",10
        .byte "\t\tprompt(goal)",10
        .byte "\t\tsend(6, '')",10
        .byte "\t\twhile True:",10
        .byte "\t\t\tf = <py>(8)",10
        .byte "\t\t\tif f[1] == 129 and f[2] & 1:",10
        .byte "\t\t\t\tfront()",10
        .byte "\t\t\t\tprint(f[3])",10
        .byte "\t\t\t\tbreak",10
        .byte "\t\t\tif f[1] == 131:",10
        .byte "\t\t\t\tprint(cerr(f[3]))",10
        .byte "\t\t\t\tbreak",10
        .byte "\t\t\thandle(f)",10
        .byte "\t\tdone()",10
        .byte "\tdef ns():",10
        .byte "\t\treturn serve()",10
        .byte "\tns.serve = serve",10
        .byte "\tns.ask = ask",10
        .byte "\tns.agent = agent",10
        .byte "\tns.state = state",10
        .byte "\t<py>(2, ns)",10
        .byte "<drv>()",10
        .byte 0
