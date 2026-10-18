; =====================================================================
; Raising and unwinding (T3 U2): the one routine that walks frames for
; a handler (ex_unwind), and the opcodes of try/except/finally.
;
; A raise looks in the running frame's exception table (CO_EXTAB:
; trys.s) for the first entry around the instruction in progress: the
; running frame's at vm_ip, a frame left suspended (a caller in a CALL,
; a resumer in FOR_ITER, next(), SEND) at its saved FR_IP less one. Found:
; the frame's stack is cut to the entry's depth, the exception pushed,
; and the dispatch loop goes on at the handler; the native stack is the
; VM's again (vm_s0). Not found: the frame's (frame, line) goes on the
; exception's traceback (EX_TB), the frame is left (a generator's is
; finished: gen_leave) and its caller looked at, until the base frame:
; then it is uncaught, printed (CPython's last line) and the REPL goes
; on. Python frames are never on the native stack, so nothing native
; unwinds.
;
; vm_exc is the exception being handled (CPython's exc_info): a
; handler's PUSH_EXC saves the one before on the value stack and
; POP_EXCEPT puts it back, so every way out of a handler (the compiler's
; cleanup entries included) gives it back. A fresh raise's __context__
; is it. A hard stop (EXF_HARD: KILL, the user's Ctrl-C in an agent's
; code, an EXEC past its time) is caught by no except clause; finallys
; and the compiler's cleanups still run.
; =====================================================================

; ---- raising -----------------------------------------------------------------

; Raise the exception r0, fresh: its __context__ is the one being
; handled (if another), its traceback gets the running frame (where it
; arrives first); then the unwind. The one place a context is set.
; Entry A16 I16, DBR = $FE. Never returns.
ex_raise:
        lda r0
        sta f:ex_cur
        lda r0+2
        sta f:ex_cur+2
        lda vm_fp+2             ; (on the traceback: the running frame,
        beq @ctx0               ; at vm_ip)
        lda vm_ip
        sec
        sbc vm_bc
        sta m0
        jsr ex_tb_add
@ctx0:  lda f:ex_cur
        sta r0
        lda f:ex_cur+2
        sta r0+2
        lda f:st_act            ; (a steer's token replaced, or raised
        beq @nst                ; afresh: its flags back first, pause.s,
        jsl px_replaced_l       ; P6c)
@nst:   lda f:vm_exc+2          ; one is being handled (an object: not
        beq @go           ; None)
        cmp r0+2
        bne @ctx
        lda f:vm_exc
        cmp r0
        beq @go           ; (itself)
@ctx:   lda r0
        sta p2
        lda r0+2
        sta p2+2
        ldy #EX_CONTEXT
        lda f:vm_exc
        sta [p2],y
        iny
        iny
        lda f:vm_exc+2
        sta [p2],y
        bra @go
@go:    jsl px_filter_l         ; (pause.s: a CATCH filter's pause)
        jmp ex_unwind
; ex_raise for $FC (exc.s): DBR = $FE. Never returns.
ex_raise_l:
        phk
        plb
        jmp ex_raise
; Raise the exception r0 again, as it is (RERAISE, a bare raise, a
; finally's end): no new context. The one place a re-raise starts.
; Entry A16 I16. Never returns.
ex_reraise:
        lda r0
        sta f:ex_cur
        lda r0+2
        sta f:ex_cur+2
; Unwind the exception ex_cur from the instruction in progress in the
; running frame.
; Entry A16 I16. Never returns.
ex_unwind:
        phk
        plb
        jsr ex_pausing          ; (an agent's EXEC: a pause, P6)
        lda vm_ip               ; the running frame's instruction
        sec
        sbc vm_bc
@frame: sta m0                  ; m0: the instruction looked up
        lda vm_fp+2
        bne @fr
        jmp ex_uncaught         ; (no frame: compiling at >>>)
@fr:    lda f:st_act            ; raise N, arriving at N: e from here,
        beq @find               ; on its traceback, and from the top (it
        jsl px_arrive_l         ; may pause)
        bcc @find
        jsr ex_tb_add
        bra ex_unwind
@find:  jsr ex_find
        bcc @nf
        brl @catch
@nf:    lda f:st_act            ; return N, retry N: leaving N's last
        beq @nl                 ; handler
        jsl px_land_l
        cmp #0
        beq @nl
        brl @land
@nl:    lda f:pz_mode           ; a steer's run leaving the paused EXEC's
        beq @nt                 ; code: its end (pause.s)
        lda vm_fp
        cmp f:pz_bnd
        bne @nt
        lda vm_fp+2
        cmp f:pz_bnd+2
        bne @nt
        jsr ex_class            ; (p2: ex_cur) a silent exit goes on
        ldy #EX_FLAGS
        lda [p2],y
        and #EXF_SILENT
        bne @nt
        jml px_trap_err
@nt:    ldy #FR_PREV+2
        lda [vm_fp],y
        beq @unc                ; the base frame: uncaught
        jsr ex_atexec           ; (leaving an agent's EXEC's code?)
        lda f:vm_gens+2         ; a generator's frame: it is finished
        beq @plain
        sta p2+2
        lda f:vm_gens
        sta p2
        ldy #GN_FRAME
        lda [p2],y
        cmp vm_fp
        bne @plain
        ldy #GN_FRAME+2
        lda [p2],y
        cmp vm_fp+2
        bne @plain
        lda #0
        jsr gen_leave           ; (gens.s: and its resumer runs again)
        jsl gen_raised_l        ; (exc.s: close()'s end, PEP 479)
        bra @next
@plain: jsr ex_leave
@next:  ldy #FR_KIND            ; a caller in FOR_ITER or SEND over an
        lda [vm_fp],y           ; instance's __next__: a StopIteration
        cmp #FRK_NEXT           ; ends its loop (dunders.s: no return then)
        bcc @nk
        cmp #FRK_SENDN+1
        bcs @nk
        jsl dn_stopnext_l
@nk:    lda #$0000              ; (the call it waited in is over: no kind,
        ldy #FR_KIND            ; before ex_find and px_land, #14.2)
        sta [vm_fp],y
        lda vm_ip               ; a caller: in its call, where the
        sec                     ; exception arrives (on the traceback)
        sbc vm_bc
        dec a
        sta m0
        jsr ex_tb_add
        lda m0
        brl @frame
@unc:   jmp ex_uncaught
@land:  tax                     ; (px_land's A) N's stack emptied, the
        lda vm_s0               ; native stack the VM's
        tcs
        lda t3
        sta vm_sp
        lda vm_fp+2
        sta vm_sp+2
        dex
        bne @lret
        lda vm_bc               ; 1: retry, from N's entry, its locals
        sta vm_ip               ; and cells as they are
        lda vm_bc+2
        sta vm_ip+2
        jmp vm_next
@lret:  phx                     ; return st_val, as N's own return would
        lda f:st_val
        sta r0
        lda f:st_val+2
        sta r0+2
        jsr vm_push_r0
        plx
        dex
        bne @lgen
        jmp op_return           ; 2: a function's
@lgen:  dex
        bne @lpd
        jmp op_genret           ; 3: a generator's
@lpd:   jmp op_pydone           ; 4: the EXEC's code's (a steer's run)
@catch: ldy #6                  ; the entry's depth: the stack cut there
        lda [p2],y
        and #$00FF
        asl a
        asl a
        clc
        adc t3                  ; (ex_find: where the frame's stack starts)
        sta vm_sp
        lda vm_fp+2
        sta vm_sp+2
        lda f:ex_cur            ; the exception on it
        sta r0
        lda f:ex_cur+2
        sta r0+2
        jsr vm_push_r0
        ldy #4                  ; and on at the handler
        lda [p2],y
        clc
        adc vm_bc
        sta vm_ip
        lda vm_bc+2
        sta vm_ip+2
        lda #$0000
        sta f:ex_cur
        sta f:ex_cur+2
        lda vm_s0               ; (the native stack as the VM has it)
        tcs
        jmp vm_next

; Does ex_cur pause (Pythia's P6, trigger (a))? In an agent's EXEC,
; with no pause open (and not a session's end), unless it's a
; MemoryError (a pause keeps the whole heap, and the driver must
; allocate) or one a pause let go: when no except clause stands
; between the raise and the EXEC's code frame (pause.s px_scan), the
; chain is parked and serve() runs on (px_pause). Else nothing.
; Entry A16 I16; exit A16 I16 (or never). A, X, Y, p2 clobbered.
ex_pausing:
        lda f:pz_open
        bne @x
        lda vm_fp+2             ; (no frame: compiling at >>>)
        beq @x
        lda f:pz_mode           ; (a session's end: PZM_QUIET, PZM_END)
        cmp #PZM_QUIET
        bcs @x
        jsr ex_class            ; (p2: ex_cur; under the class: #8.4)
        ldx #C_EXC+4*EX_MEMORY
        jsr ex_curisa
        bcs @x
        ldy #EX_FLAGS
        lda [p2],y
        and #EXF_NOPAUSE
        bne @x
        lda f:py_inexec
        bne @a
        ldx #C_EXC+4*EX_KBINT   ; (b): no session, the debugger on (the
        jsr ex_curisa           ; card's DEBUG), not the user's own Ctrl-C:
        bcs @x                  ; uncaught to the >>> statement's frame
        lda f:py_live           ; (no EXEC: the boundary is the base)
        bne @x
        jsl px_debug_l
        bcc @x
        jsl px_scan_l
        bcc @x
        jml px_pause_b
@a:     jsl px_scan_l           ; (pause.s)
        bcc @x
        jml px_pause
@x:     rts

; FRAME_IN, FRAME_OUT: an EXEC's or EVAL's code in a pause's frame
; (pause.s).
op_frame_in:
        jsl px_frame_in_l
        jmp vm_next1
op_frame_out:
        jsl px_frame_out_l
        jmp vm_next1

; The VM's own entries for pause.s ($FC), which resumes it: DBR = $FE.
; Never return.
vm_next_l:
        phk
        plb
        jmp vm_next
ts_serve_l:
        phk
        plb
        jmp ts_serve

; Leaving the running frame (its caller's bank in A) for its caller:
; when that's the driver, which called <py>(EXEC), ex_leftexec.
; Entry A16 I16; exit A16 I16. A, X, Y, p2 clobbered.
ex_atexec:
        tax
        lda f:py_inexec
        beq @x
        txa
        cmp f:py_drv+2
        bne @x
        ldy #FR_PREV
        lda [vm_fp],y
        cmp f:py_drv
        beq ex_leftexec
@x:     rts
; ex_cur leaves the code of an agent's EXEC or EVAL for the driver,
; whose serve() catches it (pythia.s): the EXEC is over (no capture, no
; 30 s), and a hard TimeoutError (the EXEC's time ran out twice) is an
; ordinary one to serve(). Nothing else is demoted (mailbox #55): a hard
; KeyboardInterrupt (the user's Ctrl-C, a pause let go: py_stop) or a
; silent exit stays hard, passes serve()'s except, and ends the session.
; Entry A16 I16; exit A16 I16. A, Y, p2 clobbered.
ex_leftexec:
        lda #$0000
        sta f:py_inexec
        lda ts_flags
        and #$FFFF-TSF_PYCAP
        sta ts_flags
        lda f:py_stop
        bne @x
        jsr ex_class
        ldx #C_EXC+4*EX_TIMEOUT
        jsr ex_curisa
        bcc @x
        ldy #EX_FLAGS
        lda [p2],y
        and #$FFFF-EXF_HARD
        sta [p2],y
@x:     rts

; Carry set when the exception p2 is an instance of X (exc.s ex_isa): X
; is MemoryError, KeyboardInterrupt or TimeoutError here, which no
; builtin class derives from, so a builtin class is compared on the spot
; (every raise asks the first two: no veneer for them).
; Entry A16 I16; exit A16 I16. A, X, Y (and ex_isa's m1) clobbered.
ex_curisa:
        ldy #EX_CLASS+2
        lda [p2],y
        bne @heap
        txa
        ldy #EX_CLASS
        cmp [p2],y
        beq @y
        clc
        rts
@y:     sec
        rts
@heap:  jsl ex_isa_l
        rts

; p2 = the exception ex_cur (its class: exc.s ex_isa, U15).
; Entry A16 I16; exit A16 I16. A clobbered.
ex_class:
        lda f:ex_cur
        sta p2
        lda f:ex_cur+2
        sta p2+2
        rts

; Carry set and p2 = the entry of vm_co's exception table that the
; first is around instruction m0 (start <= m0 < end); t3 = where the
; frame's stack starts (an offset in it). Carry clear when none is. A
; hard stop (EXF_HARD) passes the except clauses by: the next entry
; around m0 is the one around them (regions nest, the inner first).
; Entry A16 I16; exit A16 I16. A, X, Y, p2, t3 clobbered.
ex_find:
        jsr ex_class            ; (p2: ex_cur)
        ldy #EX_FLAGS
        lda [p2],y
        and #EXF_HARD
        pha                     ; 1,s: a hard stop
        ldy #CO_NLOCALS         ; the stack: after the locals and free
        lda [vm_co],y           ; variables
        and #$00FF
        sta t3
        ldy #CO_NFREE
        lda [vm_co],y
        and #$00FF
        clc
        adc t3
        asl a
        asl a
        adc #FR_LOCALS
        clc
        adc vm_fp
        sta t3
        ldy #CO_EXTAB
        lda [vm_co],y
        clc
        adc vm_co
        sta p2
        lda vm_co+2
        sta p2+2
        lda [p2]                ; its entries
        tax
        inc p2
        inc p2
@l:     dex
        bmi @no
        lda m0
        cmp [p2]                ; start <= m0
        bcc @n
        ldy #2
        cmp [p2],y              ; m0 < end
        bcc @yes
@n:     lda p2
        clc
        adc #10
        sta p2
        bra @l
@yes:   lda 1,s
        beq @hit
        ldy #6                  ; its kind
        lda [p2],y
        and #$FF00
        .assert EXK_EXCEPT = 0, "ex_find's kind test"
        beq @n
@hit:   pla
        sec
        rts
@no:    pla
        clc
        rts

; Leave the running frame (not a generator's) for its caller, as
; op_return does, without a value.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
ex_leave:
        dec vm_depth
        ldy #FR_PREV
        lda [vm_fp],y
        tax
        iny
        iny
        lda [vm_fp],y
        sta vm_fp+2
        stx vm_fp
        jmp gen_into            ; (gens.s: its registers, from FR_IP, FR_SP)

; The running frame, at instruction m0, onto ex_cur's traceback (a
; tuple: (frame, line, the rest), the latest first), as the exception
; arrives in it (CPython's rule: a re-raise adds nothing, so a frame's
; line stays the raise's, not a finally's): it is kept alive while the
; exception is. Not for the MemoryError made at boot (there may be no
; room).
; Entry A16 I16; exit A16 I16. A, X, Y, t0, p0, p1, p2 clobbered.
ex_tb_add:
        lda f:ex_cur
        cmp f:ex_mem
        bne @add
        lda f:ex_cur+2
        cmp f:ex_mem+2
        bne @add
        rts
@add:   lda vm_co
        sta p1
        lda vm_co+2
        sta p1+2
        jsr ex_hidden           ; not a prelude frame, as P6's frames
        bcc @rec
        rts
@rec:   ldx m0                  ; the line
        jsl co_line_l           ; (exc.s)
        sec
        rol a
        pha                     ; (as an int cell)
        lda #3
        jsr tp_new
        pla
        ldy #12
        sta [p0],y
        lda #$0000
        ldy #14
        sta [p0],y
        ldy #8
        lda vm_fp
        sta [p0],y
        ldy #10
        lda vm_fp+2
        sta [p0],y
        jsr ex_class            ; (p2: ex_cur) the rest: its traceback so far
        ldy #EX_TB
        lda [p2],y
        ldy #16
        sta [p0],y
        ldy #EX_TB+2
        lda [p2],y
        ldy #18
        sta [p0],y
        ldy #EX_TB
        lda p0
        sta [p2],y
        iny
        iny
        lda p0+2
        sta [p2],y
@x:     rts

; Carry set when the code p1 is the prelude's (<sort>, <via>: a name
; starting with '<', but <lambda> and <genexpr>): hidden, as CPython's
; native routines are.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
ex_hidden:
        ldy #CO_NAME
        lda [p1],y
        beq @no
        lsr a
        lsr a
        cmp f:nm_lambda
        beq @no
        cmp f:nm_genexpr
        beq @no
        asl a
        tax
        lda f:nm_ent,x
        tax
        lda f:nm_text+1,x       ; (its first character)
        and #$00FF
        cmp #'<'
        bne @no
        sec
        rts
@no:    clc
        rts

; Nothing caught ex_cur: the program's frames go (vm_discard: generators
; finished), its line is printed, and the REPL goes on. (An agent's
; EXEC's error is caught by serve(): ex_leftexec.)
; Never returns.
ex_uncaught:
        phk
        plb
        jsl ig_hush_l           ; (a program over: every voice, U6a #38)
        jsr vm_discard
        jsr ex_class            ; (p2: ex_cur) a silent exit: no line, and
        ldy #EX_FLAGS           ; on as ex_then says
        lda [p2],y              ; (a hard stop, KILL's: the writer is
        and #EXF_HARD           ; abandoned, T7b U8, #26)
        beq @soft
        jsl pw_reset_l          ; (at once, before a re-run can open one)
        jsr ex_class
        ldy #EX_FLAGS
@soft:  lda [p2],y
        and #EXF_SILENT
        beq @loud
        lda f:ex_then
        beq @repl
        jmp ts_rerun
@repl:  jmp ts_repl
@loud:  jsr ig_textmode          ; (the REPL's traceback: never invisible, T6b)
        jsl px_ki_once_l         ; (pause.s: a breakpoint's let go prints
        bcs @repl               ; its own)
        lda f:ex_cur
        sta t0
        lda f:ex_cur+2
        sta t0+2
        jsl ex_print_line_l
        lda #$0000
        sta f:ex_cur
        sta f:ex_cur+2
        lda #10
        jsr ts_putc
        jmp ts_repl

; ---- the opcodes ---------------------------------------------------------------

; u8 n: raise (0: the one being handled, again), raise x (1), raise x
; from y (2). A class is called with no arguments first; each stays on
; the stack, rooted, until it is raised.
op_raise:
        ldy #1
        lda [vm_ip],y
        and #$00FF
        bne @some
        brl @again
@some:  cmp #2
        beq @two
        brl @one
@two:   jsr vm_peek_t0          ; the cause: None, or an exception
        lda t0+2
        bne @cobj
        lda t0
        cmp #C_NONE
        beq @x
@cobj:  jsl ex_inst_l           ; (exc.s: a class made one)
        bcs @cset
        cmp #1
        bne @ncall
        brl @call
@ncall: lda vm_sp               ; no cause: x first, as CPython's do_raise
        sec                     ; (an x whose __init__ is its own is
        sbc #8                  ; called, x no exception is its error,
        sta p2                  ; U18b)
        lda vm_sp+2
        sta p2+2
        lda [p2]
        sta t0
        ldy #2
        lda [p2],y
        sta t0+2
        jsl ex_inst_l
        bcc @type
        ldx #ec_causetype & $FFFF
        jmp ts_raise_fc
@cset:  jsr vm_top_p2           ; (in its cell)
        ldy #2
        lda t0
        sta [p2]
        lda t0+2
        sta [p2],y
@x:     jsr vm_drop             ; x
        jsr vm_peek_t0
        jsr vm_put_back
        jsl ex_inst_l
        bcc @type
        jsr vm_top_p2           ; its __cause__, its context suppressed
        lda [p2]
        ldy #EX_CAUSE
        sta [r0],y
        ldy #2
        lda [p2],y
        ldy #EX_CAUSE+2
        sta [r0],y
        ldy #EX_FLAGS
        lda [r0],y
        ora #EXF_SUPPRESS
        sta [r0],y
        jsr vm_drop
        jsr vm_drop
        jmp ex_raise
@one:   jsr vm_peek_t0
        jsl ex_inst_l
        bcc @type
        jsr vm_drop
        jmp ex_raise
@type:  cmp #1                  ; a class whose __init__ is its own: the
        beq @call               ; prelude calls it and raises (U15b)
        ldx #ec_raisetype & $FFFF
        jmp ts_raise_fc
@again: lda f:vm_exc+2          ; raise: the one being handled
        beq @none
        sta r0+2
        lda f:vm_exc
        sta r0
        lda f:st_act            ; (a steer's token: armed again, pause.s)
        beq @rr
        jsl px_rearm_l
@rr:    jmp ex_reraise
@none:  ldx #ec_noactive & $FFFF
        jmp ts_raise_fc
@call:  ldy #1                  ; (its operands: the class, the cause)
        lda [vm_ip],y
        and #$00FF
        tax
        lda vm_ip               ; (past the op, as every call leaves it:
        clc                     ; what <raise> raises arrives in it)
        adc #2
        sta vm_ip
        lda #$0000
        sta f:fr_knext
        lda #PL_RAISE
        jmp gen_opcall
; (op_raise: the cause stays above x, pushed back.)
; Entry A16 I16; exit A16 I16. A clobbered.
vm_put_back:
        lda vm_sp
        clc
        adc #4
        sta vm_sp
        rts
; p2 = the top cell's address.
; Entry A16 I16; exit A16 I16. A clobbered.
vm_top_p2:
        lda vm_sp
        sec
        sbc #4
        sta p2
        lda vm_sp+2
        sta p2+2
        rts

; [e] -> e raised again, as it is.
op_reraise:
        jsr vm_pop_t0
        lda t0
        sta r0
        lda t0+2
        sta r0+2
        jmp ex_reraise

; [e] -> [prev e]: e is being handled now.
op_push_exc:
        jsr vm_pop_t0
        lda f:vm_exc
        sta r0
        lda f:vm_exc+2
        sta r0+2
        jsr vm_push_r0
        lda t0
        sta r0
        sta f:vm_exc
        lda t0+2
        sta r0+2
        sta f:vm_exc+2
        jmp vm_push_r0_1

; u8 k: the cell k under the top (0 or 1) back to vm_exc, out of the
; stack.
op_pop_except:
        jsr vm_pop_t0
        ldy #1
        lda [vm_ip],y
        and #$00FF
        beq @set
        jsr vm_pop_t1           ; [prev v] -> [v]
        lda t1
        sta f:vm_exc
        lda t1+2
        sta f:vm_exc+2
        lda t0
        sta r0
        lda t0+2
        sta r0+2
        jmp vm_push_r0_2
@set:   lda t0
        sta f:vm_exc
        lda t0+2
        sta f:vm_exc+2
        jmp vm_next2

; u8 k: [prev X W] (k = 1: under the top) out of the stack, prev back
; to vm_exc: a return, break or continue out of a finally's body.
op_pop_finally:
        ldy #1
        lda [vm_ip],y
        and #$00FF
        pha
        beq @nov
        jsr vm_pop_t0           ; (the value, kept)
@nov:
        lda vm_sp
        sec
        sbc #12
        sta vm_sp
        sta p2
        lda vm_sp+2
        sta p2+2
        lda f:st_act            ; (a steer's token swallowed here: pause.s
        beq @nst                ; px_swallow, P6c)
        jsl px_swallow_l
@nst:   lda [p2]
        sta f:vm_exc
        ldy #2
        lda [p2],y
        sta f:vm_exc+2
        pla
        beq @x
        lda t0
        sta r0
        lda t0+2
        sta r0+2
        jmp vm_push_r0_2
@x:     jmp vm_next2

; [e E] -> [bool]: is e of class E, or of one in the tuple E? A
; TypeError when E is neither, as CPython's. (The compiler duplicates e
; first: the handler keeps it.)
op_exc_match:
        jsr vm_pop_t1           ; (E and e: rooted below, nothing is made)
        jsr vm_pop_t0
        jsl ex_match_l          ; (exc.s)
        bcs @bool
        ldx #ec_catchtype & $FFFF
        jmp ts_raise_fc
@bool:  jsr ret_bool_a
        jmp vm_push_r0_1

; u8 FW_*, u16 a stub: into a finally's body, with [prev X W].
op_finally:
        ldy #1
        lda [vm_ip],y
        and #$00FF
        cmp #FW_EXC
        beq @exc
        ldx #C_NONE             ; X: None, or a return's value
        stx t0
        stz t0+2
        cmp #FW_RETURN
        bne @w
        pha
        jsr vm_pop_t0
        pla
@w:     tax                     ; W: False (normal), or the stub
        lda #C_FALSE
        cpx #FW_NORMAL
        beq @wset
        ldy #2                  ; (an int cell)
        lda [vm_ip],y
        stz t1+2
        sec
        rol a
        rol t1+2
        bra @wst
@wset:  stz t1+2
@wst:   sta t1
        bra @push
@exc:   jsr vm_pop_t0           ; [e] -> [prev e True], e handled now
        lda #C_TRUE
        sta t1
        stz t1+2
@push:  lda f:vm_exc            ; prev
        sta r0
        lda f:vm_exc+2
        sta r0+2
        jsr vm_push_r0
        lda t0
        sta r0
        lda t0+2
        sta r0+2
        jsr vm_push_r0
        lda t1
        sta r0
        lda t1+2
        sta r0+2
        jsr vm_push_r0
        ldy #1
        lda [vm_ip],y
        and #$00FF
        cmp #FW_EXC
        bne @n
        lda t0
        sta f:vm_exc
        lda t0+2
        sta f:vm_exc+2
@n:     lda vm_ip
        clc
        adc #4
        sta vm_ip
        jmp vm_next

; [prev X W] -> prev back to vm_exc; then as W says: False, on; True, X
; raised again; a stub's offset (an int), [X] and on there.
op_end_finally:
        jsr vm_pop_t1           ; W
        jsr vm_pop_t0           ; X
        jsr vm_pop_t2           ; prev
        lda t2
        sta f:vm_exc
        lda t2+2
        sta f:vm_exc+2
        lda t1
        lsr a
        bcs @stub               ; (an int: a stub)
        lda t1
        cmp #C_FALSE
        bne @true
        jmp vm_next1
@true:  lda t0
        sta r0
        lda t0+2
        sta r0+2
        lda f:st_act            ; (a steer's token: armed again, pause.s)
        beq @rr
        jsl px_rearm_l
@rr:    jmp ex_reraise
@stub:  lda t0
        sta r0
        lda t0+2
        sta r0+2
        jsr vm_push_r0
        lda t1+2
        lsr a
        lda t1
        ror a
        clc
        adc vm_bc
        sta vm_ip
        jmp vm_next

; Pop a cell into t1 / t2.
; Entry A16 I16; exit A16 I16. A, Y clobbered.
vm_pop_t1:
        jsr vm_drop
        lda [vm_sp]
        sta t1
        ldy #2
        lda [vm_sp],y
        sta t1+2
        rts
vm_pop_t2:
        jsr vm_drop
        lda [vm_sp]
        sta t2
        ldy #2
        lda [vm_sp],y
        sta t2+2
        rts

; r0 = True when carry is set... by A: A = 0 False, else True.
; Entry A16 I16; exit A16 I16. A clobbered.
ret_bool_a:
        cmp #$0001
        jmp ret_bool

