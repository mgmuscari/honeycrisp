; =====================================================================
; The REPL: the `>>>` prompt, errors, and where Threadsnake is entered.
; =====================================================================
        .org $FE0100

RECURSION_LIMIT = 1000
RP_LINE_MAX = 253           ; GETLN ends a line by itself at 254 characters      ; frames, as CPython's sys.getrecursionlimit()

; Palimpsest boots here (emulation mode, any registers): a fresh heap
; and fresh names, then the REPL. Never returns.
ts_cold:
        clc
        xce
        MX16
        jsr ts_native
        stz ts_flags
        bra ts_init

; The monitor's Y command comes here (emulation mode, any registers):
; back to the REPL as it was, or a cold start if Threadsnake was never set
; up (or its direct page was overwritten). Never returns.
ts_enter:
        clc
        xce
        MX16
        jsr ts_native
        lda ts_magic
        cmp #TS_MAGIC
        bne ts_init
        lda f:ts_inmon          ; back from monitor() in a program: its
        beq @repl               ; frames unwind first, every finally run
        lda #$0000
        sta f:ts_inmon
        lda vm_fp+2
        beq @repl
        lda #EXT_REPL
        jmp ts_exit
@repl:  jmp ts_repl
ts_init:
        lda ts_magic            ; set up before, without the card's /RES
        cmp #TS_MAGIC           ; (which clears its note): a pause open
        bne @ram0               ; then is gone, and the host hears it
        lda f:pz_open           ; close (#17)
        beq @ram0
        jsl px_close_out_l
@ram0:  jsl BR_RAMSIZE
        and #$00FF
        cmp #HEAP_BANK+1        ; banks 2-6 for tables and names, a heap bank
        bcs @ram
        ldx #s_small & $FFFF    ; too little RAM: the monitor, as before
        jsr ts_puts
        jmp bi_monitor
@ram:   pha                     ; (bank $03 survives a reset: the voices,
        jsl ig_vreset_l         ; their tracks' roots and the mouse, zeroed
        jsl vt_reset_l          ; (and the volume table: vt_own's roots, too:
                                ; T7a U5c)
        jsl pw_reset_l          ; (a writer a reset cut off: abandoned, never
                                ; written: T7b U8, #26)
        pla                     ; before the heap is new, #49; nothing reads
        jsr hp_init             ; the mouse until iigs is used again; A: the
        jsr ig_textmode         ; RAM's banks) (a reset: text, T6b)
; The disk's state, forgotten: a reset mid-read turned the motor off
; (U11b, #38), and no recal, half-read block or spin-up is under way
; (U11d). The head's place is unproven (U11c, #46). On a warm start
; pd_ht stays, since a reset doesn't move the head; a stale one meets the
; wrong track or no address field, and recals. On a cold start it is
; unknown.
        M8
        lda #$00
        sta f:pd_on
        sta f:pd_hok
        sta f:pd_rcs
        sta f:pd_res
        sta f:pd_mt             ; (the spin-up owed: trackread)
        sta f:pd_mt+1
        M16
        jsl sn_stop_l           ; (the 3.5" drives' motors off, by their
                                ; command: a reset mid-read, T7a U1, #7)
        jsl tc_none_l           ; (and the track buffer forgotten:
                                ; track.s, trackread)
        lda ts_magic
        cmp #TS_MAGIC
        beq @warm
        M8
        lda #$FF
        sta f:pd_ht
        M16
@warm:
        lda #$0001              ; (classes.s: every class's CL_HASP stale)
        sta f:cl_epoch
        lda #RH_MAGIC           ; an empty line history (bridge.s getlnh)
        sta f:rh_magic
        lda #$0000
        sta f:rh_head           ; (and rh_count)
        lda #$0000              ; (no Pythia session)
        sta f:nm_cache+2        ; (no names' strs yet: a new heap)
        sta f:py_live
        sta f:py_inexec
        sta f:py_attreq
        sta f:ts_inmon
        sta f:py_cmask          ; (no CATCH filter)
        sta f:py_cmask+2
        sta f:vm_gens           ; (no generator runs)
        sta f:vm_gens+2
        sta f:ex_making         ; (no exception being made)
        sta f:ex_arg
        sta f:ex_arg+2
        sta f:ex_mem            ; (exc.s's roots: none yet)
        sta f:ex_mem+2
        sta f:ex_cur
        sta f:ex_cur+2
        sta f:vm_exc+2
        sta f:st_act            ; (no steer in flight, nothing held)
        sta f:st_cncl
        sta f:st_arm
        sta f:st_exc
        sta f:st_exc+2
        sta f:st_val
        sta f:st_val+2
        sta f:pz_open           ; (no pause, nothing parked: pause.s)
        sta f:pz_mode
        sta f:pz_back
        ldx #0
        jsr cx_clear
        ldx #CX_SIZE
        jsr cx_clear
        lda #C_NONE
        sta f:vm_exc
        jsr nm_init
        jsl ex_boot_l           ; (the MemoryError for when there's no room)
        jsr md_boot             ; (sys.modules, __main__, the prelude's dict)
        jsr ts_prelude_run
        lda #TS_MAGIC
        sta ts_magic
; The read-eval-print loop. A16 I16; never returns.
ts_repl:
        lda #ts_stack
        tcs
        phk                     ; DBR = $FE, whoever came here
        plb
        jsl ig_untrack_l        ; (>>> ends play()'s tracks; notes play on
                                ; to their deadlines: #40)
        jsl ev_off_l            ; (and iigs.events' capture: before KEYIN
                                ; reads the line; after ts_init, a reset's)
        jsr ts_vmreset
        lda f:pw_hst            ; (a writer open: a collection, so one
        beq @nw                 ; whose object the line dropped is
        jsr gc_collect          ; committed below: T7b U8b, #44)
@nw:    jsl pw_atprompt_l       ; (run()'s writer committed, a KILLed one
        bcc @saved              ; abandoned: pdwrite.s, T7b U8)
        ldx #s_unsaved & $FFFF
        jsr ts_puts
@saved: jsr py_atprompt         ; (a Pythia session KILLed: its ack)
        stz rp_len              ; a new statement
        stz rp_block
        lda #$0000              ; (nothing open: U5d; none of the agent's
        sta f:rp_dep            ; keys in it yet: U6d)
        sta f:rp_tq
        sta f:rp_skip
        sta f:rh_ag
        sta f:rh_noh
        ldx #s_prompt & $FFFF
@read:  jsr ts_puts
        jsl BR_GETLNP           ; X = the length (the bridge: the card may
        lda f:py_attreq         ; ask for its driver meanwhile, mailbox #54)
        beq @line
        lda #$0000              ; it did: the line goes, serve()
        sta f:py_attreq
        jmp ts_serve
@line:  lda f:rh_cc             ; Ctrl-C at the prompt: the statement goes
        and #$00FF              ; (bridge.s getlnh; T5 U6b, #26)
        beq @nc
        lda #$0000
        sta f:rh_cc
        jsl ig_hush_l           ; (and any voice: U6a)
        ldx #s_kbint & $FFFF
        jsr ts_puts
        jmp ts_repl
@nc:
        cpx #RP_LINE_MAX+1
        bcc @short
@drop:  jsl BR_RDKEYT           ; GETLN stopped at its buffer's end: the
        and #$007F              ; rest of the line is still to come; take
        cmp #13                 ; it all, through its Return, so no tail
        bne @drop               ; runs as a line of its own
        ldx #ec_longline & $FFFF
        jmp ts_raise_fc
@short: stx cp_n
        lda rp_block            ; in a block, an empty line ends it (but
        beq @add                ; inside brackets or a triple: U5d)
        txa
        bne @add
        jsr rp_open
        beq @run
@add:   lda rp_len              ; append the line, as ASCII, and a newline
        clc
        adc cp_n
        cmp #RP_SRC_END-(rp_src & $FFFF)-2
        bcc @fits
        ldx #ec_toolong & $FFFF
        jmp ts_raise_fc
@fits:  ldx #$0000
        ldy rp_len
        stz rp_q                ; the last character that counts, quotes
        M8
@cp:    cpx cp_n
        beq @end
        lda f:inbuf,x
        and #$7F
        phx
        tyx
        sta f:rp_src,x
        plx
        jsr rp_scan
        inx
        iny
        bra @cp
@end:   lda #10
        tyx
        sta f:rp_src,x
        lda #0
        sta f:rp_src+1,x
        M16
        iny
        sty rp_len
        lda rp_block            ; does a block start here? (a ':' last,
        bne @more               ; or a decorator first; not while brackets
        jsr rp_open             ; or a triple are open: they go on, U5d)
        bne @more
        lda rp_q
        and #$00FF
        cmp #':'
        beq @blk
        lda f:rp_src
        and #$00FF
        cmp #'@'
        bne @run
@blk:   inc rp_block
@more:  ldx #s_more & $FFFF
        brl @read
@run:   jsr md_use_main         ; (the REPL's module: __main__)
        lda #rp_src & $FFFF
        sta p1
        lda #^rp_src
        sta p1+2
        lda #CU_SINGLE
        jsl cp_compile_l
        lda #RECURSION_LIMIT
        sta vm_limit
        jsr vm_run
        brl ts_repl

; Leave the program by a silent exit (EXF_SILENT: hard, never printed),
; so every finally on the way runs; then A (EXT_*: ex_uncaught).
; Entry A16 I16. Never returns.
ts_exit:
        sta f:ex_then
        lda #EXF_HARD+EXF_NOPAUSE+EXF_SILENT
        sta f:ex_mkf
        ldx #ec_interrupt & $FFFF
        jmp ts_raise_fc

; run()'s end, its silent exit done: the program, compiled fresh with
; new globals, runs as the base frame. Never returns.
ts_rerun:
        lda #ts_stack
        tcs
        phk
        plb
        jsr ts_vmreset
        jsr md_newmain          ; (a new __main__, a new sys.modules)
        jsr gc_collect          ; the old program's objects go (gc_free)
        jsr md_use_main
        lda #ts_program & $FFFF
        sta p1
        lda #^ts_program
        sta p1+2
        lda #CU_MODULE
        jsl cp_compile_l
        lda #$0001              ; (a run: its writer committed at its end,
        sta f:pw_inrun          ; pdwrite.s pw_atprompt, T7b U8)
        lda #RECURSION_LIMIT
        sta vm_limit
        jsr vm_run
        brl ts_repl

; No program runs: no frames, no holds, no builder, no compile or
; capture going on (the prompt, and pythia.s's serve() again).
; Entry A16 I16; exit A16 I16. A, X, Y, t0, t1, p2 clobbered.
ts_vmreset:
        stz vm_fp
        stz vm_fp+2
        jsr gc_tmp_clear        ; what an error abandoned
        jsr vm_discard          ; (the program's frames are gone)
        lda #$FFFF              ; (no builder runs: hash.s)
        sta f:ht_hbase
        lda ts_flags
        and #$FFFF-TSF_COMPILING-TSF_CAPTURE-TSF_PRELUDE-TSF_PYCAP-TSF_ERRMSG-TSF_DRIVER
        sta ts_flags
        lda #$0000              ; (no Pythia EXEC runs)
        sta f:py_inexec
        sta f:ex_making         ; (no exception being made, no args given,
        sta f:ex_mkf            ; none being raised or handled)
        sta f:py_stop
        sta f:ex_then
        sta f:ex_arg
        sta f:ex_arg+2
        sta f:ex_cur
        sta f:ex_cur+2
        sta f:vm_exc+2
        sta f:pz_mode           ; (no steer runs)
        lda #C_NONE
        sta f:vm_exc
        jsl px_tok_end_l        ; (no steer in flight: pause.s, P6c)
        ldx #CX_SIZE            ; no driver waits for a steer's run (a
        jsr cx_clear            ; Ctrl-C ended it), and nothing is parked
        lda f:pz_open           ; but an open pause (pause.s)
        bne @x
        ldx #0
        jsr cx_clear
@x:     rts

; Empty the parked context at px_old + X (pause.s): none of its cells
; roots anything.
; Entry A16 I16; exit A16 I16. A, Y clobbered.
cx_clear:
        ldy #CX_CELLS/2
        lda #$0000
@c:     sta f:px_old,x
        inx
        inx
        dey
        bne @c
        rts

; serve(): prelude.s's <reserve>() as the base frame (it loads the driver
; the first time). Never returns.
ts_serve:
        lda #ts_stack
        tcs
        jsr ts_vmreset
        lda f:pl_tab+PL_RESERVE*4
        sta t0
        lda f:pl_tab+PL_RESERVE*4+2
        sta t0+2
        ldy #FN_CODE
        lda [t0],y
        sta p0
        iny
        iny
        lda [t0],y
        sta p0+2
        lda #RECURSION_LIMIT
        sta vm_limit
        jsr vm_run
        jmp ts_repl

; A driven EXEC is over, by any path: what it left unread in the type-ahead
; queue goes, so no agent key lands in the next program or at >>>. The guest
; owns the head, so this races nothing. (At the first >>>, py_dr is cleared
; whatever RAM held.)
; Entry A16 I16; exit A16 I16. A clobbered.
py_undrive:
        lda f:py_dr
        beq @x
        lda f:pz_open           ; (paused isn't over: its keys wait for the
        bne @keep               ; resume, which sets py_dr again: cx_restore)
        M8
        lda f:kqtail
        sta f:kqhead
        M16
@keep:  lda #$0000
        sta f:py_dr
@x:     rts

; At >>>: a Pythia session ends (Ctrl-C, an error in serve()'s own code,
; a KILL). The card hears it (CANCEL, so the host reports the end rather
; than waiting out a timeout: mailbox #52), and $C02D is put back as the
; session found it (slot 4 is the mouse's firmware on a IIgs: #38).
; Entry A16 I16; exit A16 I16. A, X clobbered.
py_atprompt:
        jsr py_undrive
        lda f:py_live
        beq @x
        lda f:pz_open           ; a pause open: the host hears it close
        beq @np                 ; (pause.s), and it unwinds below
        jsl px_close_note_l
@np:    jsr ig_textmode          ; (the session ended: its picture goes, T6b,
        jsl ig_hush_l            ; and its voices: U6a, #38)
        jsr py_endsess
        lda f:pz_open           ; (Ctrl-C, the driver's error: any pause
        beq @r                  ; is let go)
        jml px_endunwind
@x:     lda f:pz_open           ; a pause the session left open: one in
        beq @r                  ; an EXEC is closed and unwinds now,
        lda f:px_old+CX_DRV+2   ; quietly, then >>>; one outside a session
        bne @go                 ; waits again when the session ended as it
        lda f:pz_back           ; should (pz_back: py_detach), else (Ctrl-C
        beq @go                 ; while the driver loads) it's let go (#41,
        lda #$0000              ; #17)
        sta f:pz_back
        jml px_rewait
@r:     lda #$0000              ; (pz_back counts once)
        sta f:pz_back
        rts
@go:    jsl px_close_out_l
        lda #$0000
        sta f:pz_back
        jml px_endunwind

; The return address that lands at >>> (rts, in $FE): the base frame's,
; for a parked program run on outside a session (pause.s).
ts_repl_ret: .word (ts_repl & $FFFF)-1

; The session ends: the card hears CANCEL (so the host reports the end),
; $C02D is put back as the session found it, and its CATCH filter goes.
; Entry A16 I16; exit A16 I16. A, X clobbered.
py_endsess:
        M8
        lda f:PY_IOSEL          ; (the window: slot 4's)
        lda #0                  ; page 0: the request
        sta f:PY_DEV+3
        M16
        ldx #6
@h:     lda f:py_cancel,x
        sta f:PY_MBOX,x
        dex
        dex
        bpl @h
        M8
        lda #3                  ; CANCEL
        sta f:PY_DEV+2
        lda f:$00CFFF           ; (the $C800 window back to the ROM: #93)
        lda #0                  ; and an attach asked for meanwhile is
        sta f:PY_DEV+$A         ; taken: the user's Ctrl-C wins (#62)
        lda f:py_c2d
        sta f:$00C02D
        M16
        lda #$0000
        sta f:py_live
        sta f:py_cmask          ; (a CATCH filter ends with its session:
        sta f:py_cmask+2        ; mailbox #51)
        rts
; CANCEL's frame: seq, op 3, flags (header version 1), no payload, the
; empty payload's CRC ($FFFF).
py_cancel: .word $FFFF, $1003, 0, $FFFF

; The character A into the Pythia EXEC's capture (pythia.s), if there is
; room: PY_CAP characters are kept.
; Entry A16 I16; exit A16 I16. All registers and p2 kept.
py_putc:
        phy
        pha
        lda p2+2
        pha
        lda p2
        pha
        lda f:pl_tab+PL_PYBUF*4
        sta p2
        lda f:pl_tab+PL_PYBUF*4+2
        beq @x
        sta p2+2
        ldy #4
        lda [p2],y              ; its length
        cmp #PY_CAP
        bcs @x
        inc a
        sta [p2],y
        clc
        adc #5                  ; (the new character's offset)
        tay
        lda 5,s
        M8
        sta [p2],y
        M16
@x:     pla
        sta p2
        pla
        sta p2+2
        pla
        ply
        rts

; Compile and run prelude.s (its <name>s lex as names), which hands its
; functions to <prelude> (pl_tab), in the prelude's own module (md_pre:
; T6a U2), so a program's globals never meet its names.
; Entry A16 I16; exit A16 I16. Everything clobbered.
ts_prelude_run:
        ldx #PL_N*4-2           ; (pl_tab: nothing yet, nor pythia.s's)
        lda #$0000
@z:     sta f:pl_tab,x
        dex
        dex
        bpl @z
        lda ts_flags
        ora #TSF_PRELUDE
        sta ts_flags
        jsr md_use_pre
        lda #ts_prelude & $FFFF
        sta p1
        lda #^ts_prelude
        sta p1+2
        lda #CU_MODULE
        jsl cp_compile_l
        lda ts_flags
        and #$FFFF-TSF_PRELUDE
        sta ts_flags
        lda #RECURSION_LIMIT
        sta vm_limit
        jsr vm_run
        rts

; Z clear when the statement read so far has brackets or a triple-quoted
; string open (its next line goes on with it).
; Entry A16 I16; exit A16 I16. A clobbered.
rp_open:
        lda f:rp_dep
        ora f:rp_tq
        and #$00FF
        rts

; Note the character A of a REPL line (inbuf's X) in rp_q: its low byte
; is the last character outside a string or comment that is not a
; space, its high byte the open quote (or '#' in a comment); and, across
; lines (U5d), the brackets open and an open triple-quoted string.
; Entry A8 I16; exit A8 I16. A clobbered.
        .a8
rp_scan:
        xba
        lda f:rp_skip           ; (a triple's opening quotes, an escaped
        beq @nsk                ; character in one)
        dec a
        sta f:rp_skip
        rts
@nsk:   lda f:rp_tq             ; in a triple: until three of its quotes
        beq @nt
        xba
        cmp #'\\'
        bne @tq
        lda f:rp_tr
        bne @t0
        lda #1
        sta f:rp_skip
        bra @t0
@tq:    cmp f:rp_tq
        bne @t0
        lda f:rp_qn
        inc a
        sta f:rp_qn
        cmp #3
        bne @x
        lda #0
        sta f:rp_tq
@t0:    lda #0
        sta f:rp_qn
        rts
@nt:    lda rp_q+1
        beq @code
        cmp #'#'
        beq @x                  ; the rest of the line is a comment
        xba                     ; in a string: until its quote (a
        cmp #'\\'              ; backslash passes the next character,
        bne @sq                 ; in a raw one too: #25)
        lda #1
        sta f:rp_skip
        rts
@sq:    cmp rp_q+1
        bne @x
        lda #0
        sta rp_q+1
        rts
@code:  xba
        cmp #'#'
        bne @nc
        brl @open
@nc:    cmp #$27
        beq @quote
        cmp #'"'
        beq @quote
        cmp #' '
        beq @x
        sta rp_q
        cmp #'('                ; brackets (X, Y: the caller's)
        beq @in
        cmp #'['
        beq @in
        cmp #'{'
        beq @in
        cmp #')'
        beq @out
        cmp #']'
        beq @out
        cmp #'}'
        bne @x
@out:   lda f:rp_dep            ; (no fewer than none)
        beq @x
        dec a
        bra @dep
@in:    lda f:rp_dep
        inc a
@dep:   sta f:rp_dep
@x:     rts
@quote: sta f:rp_qn             ; three: a triple, open across lines
        lda f:inbuf+1,x         ; (inbuf: GETLN's, its high bits set)
        and #$7F
        cmp f:rp_qn
        bne @q1
        lda f:inbuf+2,x
        and #$7F
        cmp f:rp_qn
        beq @tri
@q1:    lda f:rp_qn
        bra @open
@tri:   lda f:rp_qn
        sta f:rp_tq
        sta rp_q
        lda #2
        sta f:rp_skip
        lda #0
        sta f:rp_qn
        lda f:inbuf-1,x         ; (raw: after an r)
        and #$7F
        ora #$20
        cmp #'r'
        beq @raw
        lda #0
@raw:   sta f:rp_tr
        rts
@open:  sta rp_q+1
        sta rp_q                ; (a string is not a ':')
        rts
        .a16

; Native mode as Threadsnake runs: S, D, DBR. A16 I16 in and out.
ts_native:
        pla                     ; the return address survives the new S
        tax
        lda #ts_stack
        tcs
        phx
        lda #ts_dp
        tcd
        phk
        plb                     ; DBR = $FE
        lda #$0000              ; (not folding: seam.s ts_fold_l)
        sta f:fo_s
        rts

s_prompt: .byte ">>> ",0
s_unsaved: .byte "OSError: the file open for writing could not be saved",10,0
s_kbint: .byte "KeyboardInterrupt",10,0
s_small: .byte "THREADSNAKE NEEDS 512K",10,0
s_more: .byte "... ",0

; ---- errors --------------------------------------------------------------

; Print an exception line and go back to the prompt. X = the message
; (bank $FE): text with \1 = the name err_name, \2 / \3 = the types of
; err_a / err_b, \4 = the operator err_op, \5 = the number err_n, \6 =
; the number in err_b (a message with \6 has no \3), \7 = repr(err_b),
; \8 = the name with index err_n. (A message in $FC, #13: through
; ts_raise_fc_l, seam.s, which says so in ts_mbank; one in $FD, an
; ed_*, through ts_raise_fd_l, T6a-0; one in $FF, an ef_*, through
; ts_raise_ff_l, T6b U3b.)
; Entry A16 I16 (I16 needed: X is the message). Never returns.
ts_raise:
        MX16
        lda #$00FE
        sta f:ts_mbank
        bra ts_raise_m
; ts_raise for a message in $FC (messages_fc.s, U6b): $FE's raises of the
; ec_* messages.
ts_raise_fc:
        MX16
        lda #$00FC
        sta f:ts_mbank
ts_raise_m:
        lda #$0000              ; (a disk read's yield raised: its hold on
        sta f:fr_hold           ; the frame clock goes too, U10)
        lda f:fo_s              ; folding a constant: not an error yet, but
        beq @raise              ; run time's (seam.s ts_fold_l)
        tcs
        lda #$0000
        sta f:fo_s
        plb
        sec
        rtl
@raise: phk                     ; DBR = $FE: the message is read here, from
        plb                     ; whichever bank raised (seam.s)
        lda f:bin_inpl          ; (the message may name "+=": keep that)
        beq @plain
        lda #$8000
        tsb err_op
@plain: lda f:pr_flush          ; (print's: what it had written, U9)
        beq @np
        phx
        jsr pr_part
        plx
@np:    txy
        jsr ts_abandon
        tyx
        jsr ts_err_begin
        lda f:ts_mbank          ; (only $FE's: a $FC message may share
        cmp #$00FE              ; its address)
        bne @l
        cpx #e_keyerror & $FFFF ; (a KeyError's args[0] is its key, not the
        bne @l                  ; text: exc.s)
        lda err_b
        sta f:ex_arg
        lda err_b+2
        sta f:ex_arg+2
@l:     lda f:ts_mbank          ; (one reader per bank, chosen once: a
        cmp #$00FE              ; caught raise's whole cost is here, #37)
        beq @lfe
        cmp #$00FD
        beq @lfd
        cmp #$00FF
        beq @lff
        bra @lfc
@lfe:   lda a:0,x
        and #$00FF
        beq @end
        cmp #9
        bcs @cfe
        jsr @sub
        bra @nfe
@cfe:   jsr ts_putc
@nfe:   inx
        bra @lfe
@lfc:   lda f:$FC0000,x
        and #$00FF
        beq @end
        cmp #9
        bcs @cfc
        jsr @sub
        bra @nfc
@cfc:   jsr ts_putc
@nfc:   inx
        bra @lfc
@lfd:   lda f:$FD0000,x
        and #$00FF
        beq @end
        cmp #9
        bcs @cfd
        jsr @sub
        bra @nfd
@cfd:   jsr ts_putc
@nfd:   inx
        bra @lfd
@lff:   lda f:$FF0000,x
        and #$00FF
        beq @end
        cmp #9
        bcs @cff
        jsr @sub
        bra @nff
@cff:   jsr ts_putc
@nff:   inx
        bra @lff
@end:   jmp ts_err_end
@sub:   phx
        asl a
        tax
        jsr (@subs-2,x)
        plx
        rts
@subs:  .word @name & $FFFF, @typea & $FFFF, @typeb & $FFFF, @op & $FFFF
        .word @num & $FFFF, @num2 & $FFFF, @repr & $FFFF, @name2 & $FFFF
@name2: lda err_n
        jmp ts_putname
@repr:  lda err_b
        sta t0
        lda err_b+2
        sta t0+2
        jmp ts_print_repr
@num:   lda err_n
        jmp ts_putdec
@num2:  lda err_b
        jmp ts_putdec
@name:  lda err_name
        jmp ts_putname
@typea: lda err_a
        sta t0
        lda err_a+2
        sta t0+2
        bra @type
@typeb: lda err_b
        sta t0
        lda err_b+2
        sta t0+2
@type:  jsl cl_puttype_l        ; (an instance: its class's name)
        bcc @tn
        rts
@tn:    jsr ts_typename
        jmp ts_puts
@op:    lda err_op
        cmp #B_POW              ; (** alone: "** or pow()", as CPython)
        bne @op1
        ldx #s_powop & $FFFF
        jmp ts_puts
@op1:   asl a                   ; (bit 15: augmented, +=)
        tax
        lda op_names,x
        tax
        jsr ts_puts
        lda err_op
        bpl @opx
        lda #'='
        jmp ts_putc
@opx:   rts

; Abandon the native work in progress, for an error (ts_raise) or a
; Python frame (ts_frame_needed): the native stack, the objects held
; (gc_tmp), the containers being printed (rp_head), a capture, the
; augmented-op flag, the restart record. This is the one list of what
; native work leaves behind; state a later unit adds goes here too.
; Entry A16 I16; exit A16 I16, S = ts_stack less the return address.
; A, X clobbered (Y kept).
ts_abandon:
        pla                     ; the return address survives the new S:
        tax                     ; the VM's, while a frame runs (a handler
        lda vm_fp+2             ; may go on in it: unwind.s), else the top
        beq @top
        lda vm_s0
        bra @s
@top:   lda #ts_stack
@s:     tcs
        phx
; ...and the native state alone, the native stack left as it is (gens.s
; gen_opcall: an op handing its work to a prelude function).
; Entry A16 I16; exit A16 I16. A clobbered (X, Y kept).
ts_clear_native:
        lda #$0000
        sta f:gc_tmpn
        sta f:rp_head
        sta f:py_brep
        sta f:bin_inpl
        sta f:rs_op
        sta f:bi_kwc
        sta f:tc_fn             ; (no tail call, no keyed sort, no compile
        sta f:tc_fn+2           ; in a pause's frame)
        sta f:cp_frame
        sta f:cp_frame+2
        sta f:srt_kp
        sta f:srt_kp+2
        sta f:fr_knext          ; (a dunder's kind not yet written: #14.1)
        sta f:dn_skip           ; (BINARY's dunders declined: #36.1)
        sta f:pr_flush          ; (print's capture: U9)
        sta f:fm_pm             ; (<pmm>'s, <fsplit>'s pass: T5 U5)
        sta f:pr_nofr           ; (object.__repr__'s natively: U9)
        sta f:dn_opq+2          ; (BINARY's re-run: #41)
        sta f:dn_opq+6
        sta f:ht_noeq           ; (<ht>'s put and delete: U14)
        sta f:gl_nob            ; (a module's new key: U3c)
        sta f:cp_gd             ; (a compile's module: T6a U2)
        sta f:cp_gd+2
        sta f:pw_wdir           ; (pd_find's root-as-folder: os.listdir's)
        lda f:cl_on             ; (rect's xor=: never past its call)
        and #$FFFF-CL_XOR
        sta f:cl_on
        lda f:pd_on             ; (the disk's motor, if a read was left:
        and #$00FF              ; bridge.s pd_off, T6a U5 #5.2)
        cmp #PD_ON
        bne @motor
        jsl BR_PDOFF
@motor: jsl sn_close_l          ; (a 3.5" session's, the same: T7a U4)
        lda f:tn_on             ; (a tone sounding: its oscillator halted,
        beq @tone               ; so Ctrl-C, KILL or an error, caught or not,
        jsl ig_tnoff_l          ; leaves silence: T6b U6, mailbox #3)
@tone:  lda #$0000
        stz cap_n
        lda #$FFFF              ; no builder (hash.s)
        sta f:ht_hbase
        lda ts_flags
        and #$FFFF-TSF_CAPTURE-TSF_ERRMSG
        sta ts_flags
        rts

; Start an error message that is printed piece by piece: it goes to
; ex_buf (TSF_ERRMSG), not to a str being captured, and ts_err_end makes
; the exception from it.
; Entry A16 I16; exit A16 I16. A clobbered.
ts_err_begin:
        lda ts_flags            ; (and the compiler's constants, under
        and #$FFFF-TSF_CAPTURE-TSF_COMPILING  ; ex_buf, are no longer roots)
        ora #TSF_ERRMSG
        sta ts_flags
        lda #$0000
        sta f:ex_n
        rts

; End an error message: the exception it describes is made (exc.s
; ex_make, the native work abandoned first) and raised (unwind.s). A
; raise while one is being made (no room for it) raises the MemoryError
; made at boot instead.
; Entry A16 I16. Never returns.
ts_err_end:
        lda ts_flags
        and #$FFFF-TSF_ERRMSG
        sta ts_flags
        lda f:ex_making
        bne @mem
        inc a
        sta f:ex_making
        jsr ts_abandon
        jsl ex_make_l
        lda #$0000
        sta f:ex_making
        lda f:ex_mkf            ; its flags (vm_poll's hard stops), and
        beq @raise              ; its cause (EXM_CAUSE: gens.s)
        tax
        lda #$0000
        sta f:ex_mkf
        lda r0
        sta p2
        lda r0+2
        sta p2+2
        txa
        bpl @flags
        .assert EXM_CAUSE = $8000, "ts_err_end's bpl"
        ldy #EX_CAUSE
        lda f:ex_cur
        sta [p2],y
        iny
        iny
        lda f:ex_cur+2
        sta [p2],y
        txa
        and #$FFFF-EXM_CAUSE
        ora #EXF_SUPPRESS
@flags: ldy #EX_FLAGS
        sta [p2],y
@raise: jmp ex_raise            ; (unwind.s)
@mem:   lda #$0000
        sta f:ex_making
        sta f:ex_mkf
        sta f:ex_arg
        sta f:ex_arg+2
        jsr ts_abandon
        lda f:ex_mem
        sta r0
        lda f:ex_mem+2
        sta r0+2
        jmp ex_raise            ; (unwind.s)
; Print A (0-65535) in decimal.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
ts_putdec:
        sec
        rol a
        sta t0
        lda #$0000
        rol a
        sta t0+2
        jmp int_print

; Print "s" unless A is 1.
; Entry A16 I16; exit A16 I16. A clobbered.
ts_plural:
        cmp #1
        beq @x
        lda #'s'
        jmp ts_putc
@x:     rts

op_names: .word op_add & $FFFF, op_sub & $FFFF, op_mul & $FFFF
        .word op_fdiv & $FFFF, op_mod & $FFFF, op_eq & $FFFF, op_ne & $FFFF
        .word op_lt & $FFFF, op_le & $FFFF, op_gt & $FFFF, op_ge & $FFFF
        .word op_is & $FFFF, op_isnot & $FFFF, op_in & $FFFF, op_notin & $FFFF
        .word op_pow & $FFFF, op_lshift & $FFFF, op_rshift & $FFFF
        .word op_and & $FFFF, op_xor & $FFFF, op_or & $FFFF
        .assert * - op_names = (B_OR+1) * 2, "an operation without a name"
op_pow: .byte "**",0
s_powop: .byte "** or pow()",0
op_lshift: .byte "<<",0
op_rshift: .byte ">>",0
op_and: .byte "&",0
op_xor: .byte "^",0
op_or:  .byte "|",0
op_is:  .byte "is",0
op_isnot: .byte "is not",0
op_in:  .byte "in",0
op_notin: .byte "not in",0
op_add: .byte "+",0
op_sub: .byte "-",0
op_mul: .byte "*",0
op_fdiv: .byte "//",0
op_mod: .byte "%",0
op_eq:  .byte "==",0
op_ne:  .byte "!=",0
op_lt:  .byte "<",0
op_le:  .byte "<=",0
op_gt:  .byte ">",0
op_ge:  .byte ">=",0

; ---- the exception classes (exc.s): their names, here where
; ts_typename hands them out, and their bases ($FF: none) ----
ex_cname:
        .word exn_base & $FFFF, exn_exc & $FFFF, exn_arith & $FFFF
        .word exn_zdiv & $FFFF, exn_ovf & $FFFF, exn_lookup & $FFFF
        .word exn_index & $FFFF, exn_key & $FFFF, exn_value & $FFFF
        .word exn_type & $FFFF, exn_name & $FFFF, exn_unbound & $FFFF
        .word exn_attr & $FFFF, exn_runtime & $FFFF, exn_recursion & $FFFF
        .word exn_notimpl & $FFFF, exn_stop & $FFFF, exn_assert & $FFFF
        .word exn_memory & $FFFF, exn_kbint & $FFFF, exn_syntax & $FFFF
        .word exn_indent & $FFFF, exn_eof & $FFFF, exn_os & $FFFF
        .word exn_timeout & $FFFF, exn_system & $FFFF, exn_genexit & $FFFF
        .word exn_fnf & $FFFF, exn_import & $FFFF, exn_modnf & $FFFF
        .word exn_tab & $FFFF
        .assert * - ex_cname = EX_N * 2, "an exception class without a name"
ex_parent:
        .byte $FF, EX_BASE, EX_EXCEPTION, EX_ARITH, EX_ARITH, EX_EXCEPTION
        .byte EX_LOOKUP, EX_LOOKUP, EX_EXCEPTION, EX_EXCEPTION, EX_EXCEPTION
        .byte EX_NAME, EX_EXCEPTION, EX_EXCEPTION, EX_RUNTIME, EX_RUNTIME
        .byte EX_EXCEPTION, EX_EXCEPTION, EX_EXCEPTION, EX_BASE, EX_EXCEPTION
        .byte EX_SYNTAX, EX_EXCEPTION, EX_EXCEPTION, EX_OS, EX_EXCEPTION
        .byte EX_BASE, EX_OS, EX_EXCEPTION, EX_IMPORT, EX_INDENT
        .assert * - ex_parent = EX_N, "an exception class without its base"
        .assert EX_GENEXIT = 26 && EX_SYSTEM = 25 && EX_TIMEOUT = 24, "ex_parent's order"
exn_base: .byte "BaseException",0
exn_exc: .byte "Exception",0
exn_arith: .byte "ArithmeticError",0
exn_zdiv: .byte "ZeroDivisionError",0
exn_ovf: .byte "OverflowError",0
exn_lookup: .byte "LookupError",0
exn_index: .byte "IndexError",0
exn_key: .byte "KeyError",0
exn_value: .byte "ValueError",0
exn_type: .byte "TypeError",0
exn_name: .byte "NameError",0
exn_unbound: .byte "UnboundLocalError",0
exn_attr: .byte "AttributeError",0
exn_runtime: .byte "RuntimeError",0
exn_recursion: .byte "RecursionError",0
exn_notimpl: .byte "NotImplementedError",0
exn_stop: .byte "StopIteration",0
exn_assert: .byte "AssertionError",0
exn_memory: .byte "MemoryError",0
exn_kbint: .byte "KeyboardInterrupt",0
exn_syntax: .byte "SyntaxError",0
exn_indent: .byte "IndentationError",0
exn_eof: .byte "EOFError",0
exn_os: .byte "OSError",0
exn_timeout: .byte "TimeoutError",0
exn_system: .byte "SystemError",0
exn_genexit: .byte "GeneratorExit",0
exn_fnf: .byte "FileNotFoundError",0
exn_import: .byte "ImportError",0
exn_modnf: .byte "ModuleNotFoundError",0
exn_tab: .byte "TabError",0
; ...and the attribute names they have (EA_*)
ea_names: .byte 4,"args", 5,"value", 11,"__context__", 9,"__cause__"
        .byte 13,"__traceback__", 20,"__suppress_context__"
s_module: .byte "<module>",0     ; (module code's name: pause.s)

e_nesting: .byte "SyntaxError: functions nest more than 52 deep (Threadsnake's limit)",0
e_notcallable: .byte "TypeError: '",2,"' object is not callable",0
e_zdiv: .byte "ZeroDivisionError: integer division or modulo by zero",0
e_zmod: .byte "ZeroDivisionError: integer modulo by zero",0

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
; set in ts_flags. With TSF_CAPTURE set, append it to cap_buf instead.
; Entry A16 I16; exit A16 I16. All registers preserved.
ts_putc:
        phx                     ; the bridge returns COUT's 8-bit X
        pha
        lda ts_flags
        bit #TSF_CAPTURE|TSF_ERRMSG
        bne @cap
        bit #TSF_PYCAP          ; (a Pythia EXEC's: a copy too)
        beq @out
        lda 1,s
        jsr py_putc
@out:   lda 1,s
        and #$00FF
        cmp #$0007              ; the bell, once iigs's voices are set up:
        bne @nb                 ; Threadsnake's own (iigs.s ig_bell, #61),
        lda f:ig_wload          ; so the chord plays on through it
        beq @nb
        jsl ig_bell_l
        bra @sent
@nb:    lda 1,s
        and #$00FF
        cmp #$000A
        bne @vis
        lda #$000D
@vis:   ora #$0080
        jsl BR_COUT
@sent:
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
@cap:   bit #TSF_CAPTURE
        beq @err
        ldx cap_n               ; captured
        cpx #CAP_END
        bcs @full
        lda 1,s
        M8
        sta f:cap_buf,x
        M16
        inc cap_n
        bra @x
@full:  lda f:py_brep            ; (a bounded repr's stop: calls.s)
        beq @pf
        jmp br_cut
@pf:    lda f:pr_flush          ; print's: written out so far, and from
        beq @mem                ; here not restartable (U9)
        jsr pr_wout
        lda #$0000
        sta f:rs_op
        sta f:pr_mark           ; (all before it written)
        lda ts_flags
        ora #TSF_CAPTURE
        sta ts_flags
        ldx cap_n
        lda 1,s
        M8
        sta f:cap_buf,x
        M16
        inc cap_n
        bra @x
@mem:   ldx #ec_memory & $FFFF
        jmp ts_raise_fc
@err:   lda f:ex_n              ; an error's message (exc.s): to ex_buf, as
        cmp #EX_BUF_END-(ex_buf & $FFFF)  ; much as fits
        bcs @x
        tax
        inc a
        sta f:ex_n
        lda 1,s
        M8
        sta f:ex_buf,x
        M16
        bra @x
