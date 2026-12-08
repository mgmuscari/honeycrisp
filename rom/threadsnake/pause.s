; =====================================================================
; Pythia's pauses (docs/design/pythia-palimpsest.md P6), in bank $FC:
; an uncaught error in the agent's EXEC or EVAL stops before it unwinds,
; its chain parked, and serve() runs on above it (trigger (a), P6a).
;
; "Uncaught" is decided without running anything (px_scan): no except
; clause around the instruction in progress in any frame from the raise
; to the EXEC's code frame (the boundary: the frame whose caller is the
; one that called <py>(EXEC), py_drv). Then (px_pause) the VM context is
; parked as a unit (px_old: the chain top, with its IP and SP saved in
; it, vm_gens, the depth, the EXEC's capture state, vm_exc and
; the exception: CX_*), the host hears PAUSED (open) and the EXEC's
; RESULT says PAUSED, and serve() starts afresh (ts_serve) above it,
; through its own entry: nothing of the parked chain is discarded.
;
; The agent then asks FRAMES (the driver builds it with <py>(PY_PAUSE)
; and <py>(PY_FRAME, i): frames numbered from 0, the innermost live, to
; the boundary, prelude frames hidden) and steers. unwind
; (<py>(PY_STEER)): PAUSED (close), the driver's own chain parked in
; px_new, the paused chain restored and the raise carried on as if there
; had been no pause (the exception marked never to pause again); when it
; leaves the EXEC's code frame (the unwinder, ex_unwind) or that code
; ends (PYDONE), the run is over: the chain's generators and sorts go
; (vm_discard), px_new comes back, and <py>(PY_STEER) returns (value,
; ExecResult) for the STEER's RESULT. A fresh raise during the run may
; pause again; then it returns (PAUSED, ExecResult).
;
; A session that ends with a pause open (its serve() returns, Ctrl-C,
; an error in the driver) unwinds it too, quietly (PZM_QUIET), then >>>.
; One pause at a time; an error in the agent's code while one is open is
; that code's result, as before.
; =====================================================================

; ---- deciding ---------------------------------------------------------------------

; Carry set when nothing would catch ex_cur before it leaves the EXEC's
; code frame: pz_bnd = that frame. Carry clear when an except clause
; stands in the way, when the driver's code is on the way (its error is
; its own: mailbox #50), or when the chain has no such frame.
; Entry A16 I16; exit A16 I16. A, X, Y, m0, m1, t3, p0-p2 clobbered.
px_scan:
        jsr px_drv              ; t3: the boundary's caller
        lda vm_fp
        sta p0
        lda vm_fp+2
        sta p0+2
        lda vm_ip               ; the running frame: at vm_ip
        sec
        sbc vm_bc
        sta m0
@l:     ldy #FR_CODE            ; p1: its code
        lda [p0],y
        sta p1
        ldy #FR_CODE+2
        lda [p0],y
        sta p1+2
        ldy #CO_FLAGS
        lda [p1],y
        and #CF_DRIVER
        bne @no
        jsr px_excepted
        bcs @no
        ldy #FR_PREV            ; its caller's: the one that called <py>?
        lda [p0],y
        tax
        ldy #FR_PREV+2
        lda [p0],y
        beq @base
        cmp t3+2
        bne @up
        txa
        cmp t3
        beq @bnd
        lda [p0],y
        bra @up
@base:  lda t3+2                ; the base: the boundary when there's no
        bne @no                 ; EXEC ((b)), else none
@bnd:   lda p0                  ; the boundary
        sta f:pz_bnd
        lda p0+2
        sta f:pz_bnd+2
        sec
        rts
@up:    sta p0+2                ; on to the caller, in its call
        stx p0
        jsr px_key
        sta m0
        bra @l
@no:    clc
        rts

; A = where the suspended frame p0 is in its code (bytecode offset): the
; instruction before its saved FR_IP. (px_key0: at FR_IP, the running
; one's.)
; Entry A16 I16; exit A16 I16. A, Y, p1 clobbered.
px_key: jsr px_key0
        dec a
        rts
px_key0:
        ldy #FR_CODE
        lda [p0],y
        sta p1
        ldy #FR_CODE+2
        lda [p0],y
        sta p1+2
        ldy #CO_BC
        lda [p1],y
        pha
        ldy #FR_IP
        lda [p0],y
        sec
        sbc 1,s
        ply
        rts

; Carry set when code p1, at offset m0, is inside an except clause's
; try body: an EXK_EXCEPT entry around it, or around the entry around
; it (its parents).
; Entry A16 I16; exit A16 I16. A, X, Y, p2 clobbered.
px_excepted:
        ldy #CO_EXTAB
        lda [p1],y
        clc
        adc p1
        sta p2
        lda p1+2
        sta p2+2
        lda [p2]
        tax                     ; entries
        lda p2                  ; (p2: the first)
        clc
        adc #2
        sta p2
@l:     dex
        bmi @no
        lda m0
        cmp [p2]
        bcc @n
        ldy #2
        cmp [p2],y
        bcc @in
@n:     lda p2
        clc
        adc #10
        sta p2
        bra @l
@in:    ldy #6                  ; around it: its kind, then its parents'
        lda [p2],y
        xba
        and #$00FF
        cmp #EXK_EXCEPT
        beq @yes
        ldy #8
        lda [p2],y
        cmp #$FFFF
        beq @no
        sta m1                  ; parent k: at table + 2 + 10k
        asl a
        asl a
        adc m1
        asl a
        pha
        ldy #CO_EXTAB
        lda [p1],y
        clc
        adc #2
        adc 1,s
        ply
        clc
        adc p1
        sta p2
        bra @in
@yes:   sec
        rts
@no:    clc
        rts

; ---- parking --------------------------------------------------------------------

; Park the running context in the record at px_old + X (X = 0: px_old,
; CX_SIZE: px_new): its top frame keeps its IP and SP (FR_IP, FR_SP);
; then the VM has no frame, generators, sorts, EXEC or exception state.
; Entry A16 I16; exit A16 I16. A, Y clobbered.
cx_park:
        lda vm_ip
        sec
        sbc vm_co
        ldy #FR_IP
        sta [vm_fp],y
        lda vm_sp
        sec
        sbc vm_fp
        ldy #FR_SP
        sta [vm_fp],y
        lda vm_fp
        sta f:px_old+CX_FP,x
        lda vm_fp+2
        sta f:px_old+CX_FP+2,x
        lda f:vm_gens
        sta f:px_old+CX_GENS,x
        lda f:vm_gens+2
        sta f:px_old+CX_GENS+2,x
        lda f:vm_exc
        sta f:px_old+CX_VMEXC,x
        lda f:vm_exc+2
        sta f:px_old+CX_VMEXC+2,x
        lda f:py_drv
        sta f:px_old+CX_DRV,x
        lda f:py_drv+2
        sta f:px_old+CX_DRV+2,x
        lda vm_depth
        sta f:px_old+CX_DEPTH,x
        lda vm_limit
        sta f:px_old+CX_LIMIT,x
        lda f:py_inexec
        sta f:px_old+CX_INEXEC,x
        lda ts_flags
        and #TSF_PYCAP
        sta f:px_old+CX_FLAGS,x
        lda f:py_errat
        sta f:px_old+CX_ERRAT,x
        lda f:py_seq
        sta f:px_old+CX_SEQ,x
        lda f:py_kind
        sta f:px_old+CX_KIND,x
        lda #$0000              ; and the VM has none of it
        sta vm_fp
        sta vm_fp+2
        sta f:vm_gens
        sta f:vm_gens+2
        sta f:vm_exc+2
        sta vm_depth
        sta f:py_inexec
        lda #C_NONE
        sta f:vm_exc
        lda ts_flags
        and #$FFFF-TSF_PYCAP
        sta ts_flags
        rts

; Restore the context parked at px_old + X: its frames run again from
; their top's FR_IP and FR_SP; the record is empty after.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
cx_restore:
        lda f:px_old+CX_FP,x
        sta vm_fp
        lda f:px_old+CX_FP+2,x
        sta vm_fp+2
        lda f:px_old+CX_GENS,x
        sta f:vm_gens
        lda f:px_old+CX_GENS+2,x
        sta f:vm_gens+2
        lda f:px_old+CX_VMEXC,x
        sta f:vm_exc
        lda f:px_old+CX_VMEXC+2,x
        sta f:vm_exc+2
        lda f:px_old+CX_DRV,x
        sta f:py_drv
        lda f:px_old+CX_DRV+2,x
        sta f:py_drv+2
        lda f:px_old+CX_DEPTH,x
        sta vm_depth
        lda f:px_old+CX_LIMIT,x
        sta vm_limit
        lda f:px_old+CX_INEXEC,x
        sta f:py_inexec
        cmp #2                  ; (a driven program again: the wait that served
        bne @nd                 ; its pause let py_dr go, and the queue must go
        lda #$0001              ; when it ends: repl.s py_undrive)
        sta f:py_dr
@nd:    lda f:px_old+CX_ERRAT,x
        sta f:py_errat
        lda f:px_old+CX_SEQ,x
        sta f:py_seq
        lda f:px_old+CX_KIND,x
        sta f:py_kind
        lda ts_flags
        and #$FFFF-TSF_PYCAP
        ora f:px_old+CX_FLAGS,x
        sta ts_flags
        ldy #CX_CELLS/2         ; (the record: empty, rooting nothing)
        lda #$0000
@z:     sta f:px_old,x
        inx
        inx
        dey
        bne @z
        jsl gen_into_l          ; (gens.s: vm_co, vm_ip, vm_sp from the frame)
        rts

; ---- pausing --------------------------------------------------------------------

; ex_cur pauses (unwind.s ex_pausing): the chain parked (px_old), the
; host told (PAUSED, open). From the agent's EXEC under serve(): its
; RESULT says PAUSED (the output so far, the error's line), and serve()
; starts again above the chain. From a steer's run (PZM_RET): the steer
; gets (PAUSED, that ExecResult) instead.
; Entry A16 I16 (from $FE, DBR any). Never returns.
px_pause:
        phk
        plb
        ldx #$0000
        jsr cx_park
        lda f:ex_cur
        sta f:px_old+CX_EXC
        lda f:ex_cur+2
        sta f:px_old+CX_EXC+2
        lda #$0000
        sta f:ex_cur
        sta f:ex_cur+2
        lda #1                  ; open: trigger 0 (the agent's code) + 1
; ...and from a breakpoint() (A: its trigger + 1; CX_EXC 0: none).
px_pause_t:
        sta f:pz_open
        jsr px_tok_end          ; (a steer in flight is over: #70)
        jsr px_note
        jsr px_errline          ; (the error's line in cap_buf: cap_n)
        lda f:pz_mode
        cmp #PZM_RET
        beq @ret
        jsr px_result_paused
        jml ts_serve_l          ; (unwind.s)
@ret:   lda #$0000              ; (the steer's run is over: its context
        sta f:pz_mode           ; is parked again, and the driver's back)
        jsr px_cap_line         ; (PAUSED, the ExecResult so far: the run's
        stz t0                  ; output and the error's line, as the
        stz t0+2                ; paused EXEC's RESULT has; mailbox #44)
        jsr px_exres_err
        lda #1
        jmp px_back

; The error's line in cap_buf onto the capture, after its output
; (py_errat: where it starts), as much as there's room for.
; Entry A16 I16; exit A16 I16. A, X, Y, p2 clobbered.
px_cap_line:
        jsr pc_len
        sta f:py_errat
        jsr pc_ptr
        lda p2+2
        beq @x
        ldx #0
@c:     cpx cap_n
        bcs @x
        ldy #4                  ; its length
        lda [p2],y
        cmp #PY_CAP
        bcs @x
        inc a
        sta [p2],y
        adc #5                  ; (carry clear: 6 + the old length)
        tay
        lda f:cap_buf,x
        M8
        sta [p2],y
        M16
        inx
        bra @c
@x:     rts

; The PAUSED note for the pause just opened: trigger, frames, the line
; and function of frame 0, the class and the message.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
px_note:
        jsr mb_begin
        lda f:pz_open
        dec a
        jsr mb_put              ; trigger
        jsr px_count
        jsr px_putw             ; frames
        lda #0
        jsr px_frame            ; p1: frame 0 (there is one: the boundary)
        jsr px_line
        jsr px_putw             ; its line
        lda f:px_old+CX_EXC     ; the class (a breakpoint's: none)
        sta t0
        lda f:px_old+CX_EXC+2
        sta t0+2
        bne @cls
        jsr px_putw             ; (A = 0: two empty fields)
        lda #0
        jsr px_putw
        bra @fn
@cls:   stz cap_n               ; its class's name (a class's own too: U15),
        lda ts_flags            ; captured
        ora #TSF_CAPTURE
        sta ts_flags
        jsr ex_putname
        lda ts_flags
        and #$FFFF-TSF_CAPTURE
        sta ts_flags
        jsr px_putcap
        stz cap_n               ; the message: str(e), captured
        lda ts_flags
        ora #TSF_CAPTURE
        sta ts_flags
        jsr ex_print_str
        lda ts_flags
        and #$FFFF-TSF_CAPTURE
        sta ts_flags
        jsr px_putcap
@fn:        lda #0                  ; frame 0's function
        jsr px_frame
        jsr px_fname
        jsr px_putname
        lda #PY_OP_PAUSED
        jmp mb_end
PY_OP_PAUSED = $0B

; A steer ends a pause outside a session (the STEER's seq in A), in the
; general rule's order (mailbox #49, the one routine for it: #50.4): the
; PAUSED close; the STEER's RESULT, executed, value 0, with no data (the
; program goes on: #15); then the session's end (CANCEL).
; Entry A16 I16; exit A16 I16. A, X clobbered.
px_steer_end:
        pha
        jsr px_close_note
        jsr mb_begin
        pla
        jsr px_putw
        lda #0
        jsr mb_put
        lda #0
        jsr mb_put
        lda #4                  ; RESULT
        jsr mb_end
        jsl py_endsess_l
        rts

; The PAUSED note with no payload: the pause has closed.
; Entry A16 I16; exit A16 I16. A, X clobbered.
px_close_note:
        jsr mb_begin
        lda #PY_OP_PAUSED
        jmp mb_end

; cap_buf = the line ex_cur would print uncaught (px_old's exception).
; Entry A16 I16; exit A16 I16. A, X, Y, p2, m0 clobbered.
px_errline:
        stz cap_n
        lda f:px_old+CX_EXC
        sta t0
        lda f:px_old+CX_EXC+2
        sta t0+2
        beq @x                  ; (a breakpoint's: none)
        lda ts_flags
        ora #TSF_CAPTURE
        sta ts_flags
        jsr ex_print_line
        lda ts_flags
        and #$FFFF-TSF_CAPTURE
        sta ts_flags
@x:     rts

; The paused EXEC's RESULT: its seq, executed, PAUSED, and an ExecResult
; of the output so far (the capture), no repr, and the error's line
; (cap_buf), cut to fit.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
px_result_paused:
        jsr mb_begin
        lda f:px_old+CX_SEQ
        jsr px_putw
        lda #0                  ; executed
        jsr mb_put
        lda #PAUSED_VALUE
        jsr mb_put
        jsr px_outlen           ; the output: as much as fits with the line
        pha
        jsr px_putw
        jsr pc_ptr
        ldx #0
@o:     txa
        cmp 1,s
        beq @od
        txy
        iny
        iny
        iny
        iny
        iny
        iny
        lda [p2],y
        jsr mb_put
        inx
        bra @o
@od:    pla
        lda #0                  ; no repr
        jsr px_putw
        jsr px_putcap           ; the error's line
        lda #4                  ; RESULT
        jmp mb_end
PAUSED_VALUE = 1
STEER_CANCELLED = 2

; A = how much of the capture fits in a RESULT with the line in cap_buf.
; Entry A16 I16; exit A16 I16. Y, p2 clobbered.
px_outlen:
        lda #PY_PAYLOAD-4-6
        sec
        sbc cap_n
        bcs @r
        lda #0
@r:     sta m0
        jsr pc_len
        cmp m0
        bcc @x
        lda m0
@x:     rts

; The word A into the request (low byte first).
; Entry A16 I16; exit A16 I16. A clobbered.
px_putw:
        pha
        jsr mb_put
        pla
        xba
        jmp mb_put

; A field of the zero-terminated name at $FE:A: its length, its bytes.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
px_putcz:
        tax
        ldy #0
@n:     lda f:ex_cname & $FF0000,x
        and #$00FF
        beq @len
        inx
        iny
        bra @n
@len:   phy                     ; its length
        txa
        sec
        sbc 1,s
        pha                     ; its start
        lda 3,s
        jsr px_putw
        plx
        ply
@c:     tya
        beq @x
        lda f:ex_cname & $FF0000,x
        jsr mb_put
        inx
        dey
        bra @c
@x:     rts

; A field of cap_buf's cap_n characters.
; Entry A16 I16; exit A16 I16. A, X clobbered.
px_putcap:
        lda cap_n
        cmp #PY_PAYLOAD-64      ; (a long message: cut)
        bcc @n
        lda #PY_PAYLOAD-64
@n:     pha
        jsr px_putw
        ldx #0
@c:     txa
        cmp 1,s
        beq @x
        lda f:cap_buf,x
        jsr mb_put
        inx
        bra @c
@x:     pla
        rts

; A field of name A ($FFFF: "<module>").
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
px_putname:
        cmp #$FFFF
        bne @nm
        lda #s_module & $FFFF
        jmp px_putcz
@nm:    asl a
        tax
        lda f:nm_ent,x          ; its length, then its text
        tax
        lda f:nm_text,x
        and #$00FF
        pha
        inx
        lda 1,s
        jsr px_putw
        ply
@c:     tya
        beq @x
        lda f:nm_text & $FF0000,x
        jsr mb_put
        inx
        dey
        bra @c
@x:     rts

; ---- the frames ------------------------------------------------------------------

; A = how many frames the pause numbers (0 .. the EXEC's code frame,
; prelude frames hidden).
; Entry A16 I16; exit A16 I16. A, X, Y, m1, p0-p2 clobbered.
px_count:
        lda #$FFFF
        jsr px_frame            ; (past the last: m1 counts down from $FFFF)
        lda #$FFFF
        sec
        sbc m1
        rts

; p1 = the pause's visible frame A (0: the innermost), carry set; carry
; clear when there is none (m1: $FFFF less how many there are, for
; px_count). m1+2 = 1 when it is the chain's top (its line at FR_IP).
; Entry A16 I16; exit A16 I16. A, X, Y, p0, p2 clobbered.
px_frame:
        sta m1
        lda f:px_old+CX_FP
        sta p1
        lda f:px_old+CX_FP+2
        sta p1+2
        lda #1
        sta m1+2
@l:     jsr px_hidden
        bcs @skip
        lda m1
        beq @yes
        dec m1
@skip:  lda p1                  ; the boundary: no more
        cmp f:pz_bnd
        bne @on
        lda p1+2
        cmp f:pz_bnd+2
        beq @no
@on:    ldy #FR_PREV
        lda [p1],y
        tax
        ldy #FR_PREV+2
        lda [p1],y
        beq @no
        sta p1+2
        stx p1
        stz m1+2
        bra @l
@yes:   sec
        rts
@no:    clc
        rts

; Carry set when frame p1's code is hidden: the driver's (CF_DRIVER,
; mailbox #43, #50), or the prelude's (its name starts with '<' and is not
; <lambda> or <genexpr>). A pause never numbers, targets or fires in one.
; A = its name index ($FFFF: none, module code).
; Entry A16 I16; exit A16 I16. A, X, Y, p2 clobbered.
px_hidden:
        jsr px_fname
        pha
        ldy #CO_FLAGS
        lda [p2],y
        and #CF_DRIVER
        beq @nd
        pla
        sec
        rts
@nd:    pla
        cmp #$FFFF
        beq @vis
        cmp f:nm_lambda
        beq @vis
        cmp f:nm_genexpr
        beq @vis
        pha
        asl a
        tax
        lda f:nm_ent,x
        tax
        lda f:nm_text+1,x       ; (its first character)
        and #$00FF
        cmp #'<'
        bne @v1
        pla
        sec
        rts
@v1:    pla
@vis:   clc
        rts

; A = the name index of frame p1's function ($FFFF: module code); p2 =
; its code.
; Entry A16 I16; exit A16 I16. A, Y clobbered.
px_fname:
        ldy #FR_CODE
        lda [p1],y
        sta p2
        ldy #FR_CODE+2
        lda [p1],y
        sta p2+2
        ldy #CO_NAME
        lda [p2],y
        beq @mod
        lsr a
        lsr a
        rts
@mod:   lda #$FFFF
        rts

; A = frame p1's line: its entry on the paused exception's traceback,
; where the exception arrived in it (mailbox #20); else where it stands
; (m1+2: 1 when it is the chain's top, at FR_IP; else at FR_IP - 1).
; Entry A16 I16; exit A16 I16. A, X, Y, m0, m1, t0 clobbered (p1 kept).
px_line:
        lda f:px_old+CX_EXC
        sta t0
        lda f:px_old+CX_EXC+2
        beq @tb                 ; (a breakpoint's: no traceback)
        sta t0+2
        ldy #EX_TB
        lda [t0],y
        tax
        ldy #EX_TB+2
        lda [t0],y
@tb:    beq @here               ; (None: the end)
        sta t0+2
        stx t0
        ldy #8                  ; (frame, line, the rest)
        lda [t0],y
        cmp p1
        bne @tn
        ldy #10
        lda [t0],y
        cmp p1+2
        bne @tn
        ldy #12
        lda [t0],y
        lsr a
        rts
@tn:    ldy #16
        lda [t0],y
        tax
        ldy #18
        lda [t0],y
        bra @tb
@here:  lda p1
        sta p0
        lda p1+2
        sta p0+2
        lda m1+2
        pha
        jsr px_key0             ; (p1: its code)
        ply
        bne @top
        dec a
@top:   tax
        jsr co_line
        tay
        lda p0                  ; (p1 back)
        sta p1
        lda p0+2
        sta p1+2
        tya
        rts

; ---- <py>(PY_PAUSE) and <py>(PY_FRAME, i) ------------------------------------------

; () None, or the open pause: (class, message, trigger, frames, outside
; a session).
py_pause:
        lda f:pz_open
        bne @open
        jmp py_none
@open:  lda f:gc_tmpn
        pha
        stz cap_n               ; (a breakpoint's: '', '')
        lda f:px_old+CX_EXC+2
        beq @none
        lda f:px_old+CX_EXC     ; the class's name (a class's own too: U15)
        sta t0
        lda f:px_old+CX_EXC+2
        sta t0+2
        lda ts_flags
        ora #TSF_CAPTURE
        sta ts_flags
        jsr ex_putname
        lda ts_flags
        and #$FFFF-TSF_CAPTURE
        sta ts_flags
        jsl ts_str_cap_l
        jsr px_hold_r0
        lda f:px_old+CX_EXC     ; the message: str(e)
        sta t0
        lda f:px_old+CX_EXC+2
        sta t0+2
        stz cap_n
        lda ts_flags
        ora #TSF_CAPTURE
        sta ts_flags
        jsr ex_print_str
        lda ts_flags
        and #$FFFF-TSF_CAPTURE
        sta ts_flags
        jsl ts_str_cap_l
        jsr px_hold_r0
        bra @tup
@none:  jsl ts_str_cap_l        ; (cap_n 0: '')
        jsr px_hold_r0
        jsl ts_str_cap_l
        jsr px_hold_r0
@tup:        lda #5
        jsl tp_new_l
        jsr px_put2             ; (class, message: the two holds)
        lda f:pz_open
        dec a
        ldy #16
        jsr px_tint
        jsr px_count
        ldy #20
        jsr px_tint
        lda f:px_old+CX_DRV+2   ; outside a session ((b), (c): no EXEC)?
        beq @out
        lda #C_FALSE
        bra @in
@out:   lda #C_TRUE
@in:    ldy #24
        sta [p0],y
        lda #$0000
        ldy #26
        sta [p0],y
        pla
        sta f:gc_tmpn
        jmp fc_p0_r0

; (i) None, or the pause's frame i: (function, line, flags, [(name,
; value)]) (flags: b0 a generator's frame, b1 the EXEC's code frame),
; the locals bound, cells by their value.
py_frame:
        lda #1
        jsr fc_arg
        lda t0
        lsr a
        bcc @none
        lda t0+2
        bne @none
        lda f:pz_open
        beq @none
        lda t0
        lsr a
        jsr px_frame
        bcs @yes
@none:  jmp py_none
@yes:   lda f:gc_tmpn
        pha                     ; 3,s: the holds at entry
        lda m1+2
        pha                     ; 1,s: the chain's top?
        lda p1                  ; the frame, held
        sta p0
        lda p1+2
        sta p0+2
        jsr fc_hold
        jsr px_fname            ; its function's name
        cmp #$FFFF
        bne @nm
        ldx #s_module & $FFFF
        jsl str_cstr_l
        bra @hn
@nm:    jsl nm_str_l
@hn:    jsr px_hold_r0
        lda #0                  ; its locals: a list
        jsl ls_new_l
        jsr fc_hold
        jsr px_locals
        lda #4                  ; the tuple: (name, line, flags, locals)
        jsl tp_new_l
        lda f:gc_tmpn
        tax
        lda f:gc_tmp-8,x        ; (the name: under the list)
        ldy #8
        sta [p0],y
        lda f:gc_tmp-6,x
        ldy #10
        sta [p0],y
        lda f:gc_tmp-4,x        ; the list
        ldy #20
        sta [p0],y
        lda f:gc_tmp-2,x
        ldy #22
        sta [p0],y
        lda f:gc_tmp-12,x       ; the frame
        sta p1
        lda f:gc_tmp-10,x
        sta p1+2
        lda 1,s
        sta m1+2
        lda p0
        pha
        lda p0+2
        pha
        jsr px_line             ; its line
        ply
        sty p0+2
        ply
        sty p0
        ldy #12
        jsr px_tint
        jsr px_fname            ; flags: a generator's, the boundary
        ldy #CO_FLAGS
        lda [p2],y
        and #CF_GEN
        beq @ng
        lda #1
@ng:    tax
        lda p1
        cmp f:pz_bnd
        bne @nb
        lda p1+2
        cmp f:pz_bnd+2
        bne @nb
        inx
        inx
@nb:    txa
        ldy #16
        jsr px_tint
        pla
        pla
        sta f:gc_tmpn
        jmp fc_p0_r0

; The locals of frame p1 (held three back: frame, name, list) into the
; list (the newest hold): (name, value) for each bound one, its free
; variables' too; a cell by its value; a comprehension's hidden ones not.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
px_locals:
        jsr px_lframe           ; p2: its code
        ldy #CO_NLOCALS
        lda [p2],y
        and #$00FF
        sta m0                  ; locals
        ldy #CO_NFREE
        lda [p2],y
        and #$00FF
        clc
        adc m0
        sta m0+2                ; with the free variables
        lda #$0000
@l:     cmp m0+2
        bcc @one
        rts
@one:   pha                     ; 1,s: slot i
        jsr px_lframe
        lda 1,s                 ; its name
        cmp m0
        bcs @free
        asl a
        pha
        ldy #CO_NCONSTS
        lda [p2],y
        asl a
        asl a
        adc #CO_CONSTS
        adc 1,s
        ply
        tay
        lda [p2],y
        bra @nm
@free:  sec                     ; a free variable: from its table (after
        sbc m0                  ; the constants, the local names and the
        asl a                   ; qualname's)
        asl a
        pha
        ldy #CO_NQUAL
        lda [p2],y
        and #$00FF
        clc
        adc m0
        asl a
        pha
        ldy #CO_NCONSTS
        lda [p2],y
        asl a
        asl a
        adc #CO_CONSTS
        adc 1,s
        ply
        clc
        adc 1,s
        ply
        tay
        lda [p2],y
@nm:    bit #$8000              ; hidden
        bne @next
        sta m1                  ; its value: [frame + FR_LOCALS + 4i]
        lda 1,s
        asl a
        asl a
        adc #FR_LOCALS
        tay
        lda [p1],y
        sta t0
        iny
        iny
        lda [p1],y
        sta t0+2
        ora t0
        beq @next               ; unbound
        jsr px_cellv            ; (a cell: its value)
        lda t0
        ora t0+2
        beq @next
        lda t0+2                ; (name, value)
        pha
        lda t0
        pha
        lda m1
        jsl nm_str_l
        jsr px_hold_r0
        lda #2
        jsl tp_new_l
        jsr px_put1             ; (the name: the newest hold, dropped)
        pla
        ldy #12
        sta [p0],y
        pla
        ldy #14
        sta [p0],y
        lda p0
        sta t1
        lda p0+2
        sta t1+2
        jsr pg_list             ; p1: the list (the newest hold)
        jsl ls_append_l
@next:  pla
        inc a
        brl @l

; p1 = the frame held three back (pg_list's list is the newest, the
; name under it, the frame under that); p2 = its code.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
px_lframe:
        lda f:gc_tmpn
        tax
        lda f:gc_tmp-12,x
        sta p1
        lda f:gc_tmp-10,x
        sta p1+2
        ldy #FR_CODE
        lda [p1],y
        sta p2
        ldy #FR_CODE+2
        lda [p1],y
        sta p2+2
        rts

; t0 = the value in t0 if it is a cell (0: unbound), else t0 as it is.
; Entry A16 I16; exit A16 I16. A, Y clobbered.
px_cellv:
        lda t0+2
        beq @x
        lda t0
        and #$0003
        bne @x
        lda [t0]
        and #$00FF
        cmp #TY_CELL
        bne @x
        ldy #4
        lda [t0],y
        tax
        ldy #6
        lda [t0],y
        sta t0+2
        stx t0
@x:     rts

; Hold r0 (a new object) / put the newest hold into the tuple p0 at +8
; (px_put1) and drop it / the two newest at +8 and +12 (px_put2).
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
px_hold_r0:
        lda r0
        sta p0
        lda r0+2
        sta p0+2
        jmp fc_hold
px_put2:
        lda f:gc_tmpn
        tax
        lda f:gc_tmp-8,x
        ldy #8
        sta [p0],y
        lda f:gc_tmp-6,x
        ldy #10
        sta [p0],y
        lda f:gc_tmp-4,x
        ldy #12
        sta [p0],y
        lda f:gc_tmp-2,x
        ldy #14
        sta [p0],y
        rts
px_put1:
        lda f:gc_tmpn
        tax
        lda f:gc_tmp-4,x
        ldy #8
        sta [p0],y
        lda f:gc_tmp-2,x
        ldy #10
        sta [p0],y
        jmp fc_drop

; The int A (0-65535) into the tuple p0's cell at Y.
; Entry A16 I16; exit A16 I16. A, Y clobbered.
px_tint:
        asl a
        ora #$0001
        sta [p0],y
        iny
        iny
        lda #$0000
        rol a
        sta [p0],y
        rts


; ---- steering ---------------------------------------------------------------------

; (act, seq, frame, value) a steer of the open pause: 0 unwind, 1
; continue, 2 return, 3 raise, 4 retry (P6c: frame N, return's value or
; raise's exception), 255 the session's end. Returns (value, ExecResult)
; when the run is over (see above); the driver answers the STEER with
; them.
py_steer:
        lda #1                  ; the act: 1 continue (the driver offers it
        jsr fc_arg              ; only at a breakpoint), else unwind
        lda t0
        lsr a
        pha
        lda #2                  ; the STEER's seq: the run's results' too
        jsr fc_arg
        lda t0+2
        lsr a
        lda t0
        ror a
        pha
        lda 3,s                 ; return, raise, retry: the token (P6c)
        cmp #STEER_RETURN
        bcc @tk
        cmp #STEER_END
        beq @tk
        jsr px_tok_set
@tk:    lda f:px_old+CX_DRV+2   ; a pause outside a session ((b), (c))?
        bne @in
        lda 1,s
        jsr px_steer_end        ; closed, answered (empty: the program goes
        lda #$0000              ; on), and the session over (#15, #49)
        sta f:pz_open
        sta f:pz_mode
        pla
        pla
        tax
        lda #ts_stack           ; the program's run: its base frame's
        tcs                     ; return lands at >>>
        lda f:ts_repl_ret
        pha
        tsc
        sta vm_s0
        cpx #1
        beq px_cont
        brl px_unwind
@in:        jsr px_close_note       ; PAUSED (closed), before any result
        lda #$0000
        sta f:pz_open
        lda f:bi_base           ; the driver's chain waits for the run's
        sec                     ; end, the steer's slot its place (vm_ip
        sbc vm_fp               ; is past the call)
        sta f:px_new+CX_BASE
        ldx #CX_SIZE
        jsr cx_park
        lda #PZM_RET
        sta f:pz_mode
        pla
        sta f:px_old+CX_SEQ
        pla
        cmp #1
        beq px_cont
        cmp #STEER_END          ; the driver's done(): the session's end
        bne px_unwind           ; lets the pause go (#43), and its run
        jsr px_letgo            ; never pauses again
        lda #PZM_END
        sta f:pz_mode
        bra px_unwind
STEER_END  = 255
STEER_RETURN = 2
STEER_RAISE = 3
STEER_RETRY = 4
; continue: the paused chain restored, None breakpoint()'s result.
px_cont:
        jsr px_resume
        lda #C_NONE
        sta r0
        lda #$0000
        sta r0+2
        jsl vm_push_r0_l
        jml vm_next_l
; Restore the paused chain and carry its raise on, never to pause again
; (pz_mode says how the run ends). The capture starts empty, with 30 s.
; Entry A16 I16. Never returns.
px_unwind:
        lda f:px_old+CX_EXC+2
        beq @bp
        lda f:px_old+CX_EXC
        sta f:ex_cur
        sta t0
        lda f:px_old+CX_EXC+2
        sta f:ex_cur+2
        sta t0+2
        lda f:st_act            ; (a steer's token: armed as it goes, and
        bne @tok                ; its flags given back at its end, P6c)
        ldy #EX_FLAGS
        lda [t0],y
        ora #EXF_NOPAUSE
        sta [t0],y
        bra @run
@tok:   jsr px_tok_arm
@run:   jsr px_resume
        jml ex_unwind           ; (unwind.s: from the top frame's IP)
@bp:    jsr px_resume           ; a breakpoint's: KeyboardInterrupt from
        lda f:py_stop           ; its call, never to pause (#16); hard when
        beq @ord                ; an agent's pause is let go (#43)
        lda #EXF_NOPAUSE+EXF_HARD
        bra @mk
@ord:   lda #EXF_NOPAUSE
@mk:    sta f:ex_mkf
        ldx #ec_interrupt & $FFFF
        jml ts_raise_fc_l

; The paused chain back as the VM's (px_old), on the VM's native stack,
; with an empty capture and 30 s.
; Entry A16 I16; exit A16 I16. A, X, Y, p2 clobbered.
px_resume:
        ldx #$0000
        jsr cx_restore
        jsr pc_ptr
        lda p2+2
        beq @nc
        lda #$0000
        ldy #4
        sta [p2],y
@nc:    lda #$0000
        sta f:py_ticks
        pla                     ; (the return address, over the new S)
        tax
        lda vm_s0
        tcs
        phx
        rts

; breakpoint(): in code an agent's EXEC or EVAL runs (not the prelude's,
; not while paused or at a session's end), a pause (trigger 2) at the
; call: the chain parked with the call's slot its stack top, so
; continue's None is the call's result. Else None.
bi_breakpoint:
        lda f:pz_open
        bne @none
        lda f:pz_mode           ; (a session's end: nothing pauses)
        cmp #PZM_QUIET
        bcs @none
        jsr px_agent            ; (the agent's code, or the debugger's)
        bcc @none
        lda vm_fp
        sta p1
        lda vm_fp+2
        sta p1+2
        jsr px_hidden
        bcs @none
        jsr px_bound
        bcc @none
        lda f:bi_base           ; (the call's slot: its result's place)
        sta vm_sp
        lda vm_s0
        tcs
        ldx #$0000
        jsr cx_park
        lda #$0000
        sta f:px_old+CX_EXC
        sta f:px_old+CX_EXC+2
        lda #3                  ; trigger 2 + 1
        jmp px_paused
@none:  jsl ret_none_l
        rts

; Carry set when a breakpoint() or a filter's raise may pause here: in
; code an agent's EXEC runs, or, with no session, when the debugger is
; on (then the boundary is the >>> statement's frame: px_drv).
; Entry A16 I16; exit A16 I16. A clobbered.
px_agent:
        lda f:py_inexec
        bne @yes
        lda f:py_live
        bne @no
        jsr px_debug
        bcc @no
@yes:   sec
        rts
@no:    clc
        rts

; Pause with trigger A - 1, the chain parked (px_old, CX_EXC set): in an
; agent's EXEC, as its code's pause; outside one, the wait (#41).
; Entry A16 I16. Never returns.
px_paused:
        tax
        lda f:px_old+CX_INEXEC
        bne @in
        txa
        jmp px_pause_out
@in:    txa
        jmp px_pause_t

; ---- outside a session: (b), and (c) with the debugger on ---------------------------

; Carry set when the card in slot 4 has the debugger on (DEBUG b0).
; Entry A16 I16; exit A16 I16. A clobbered.
px_debug:
        M8
        lda f:PY_C02D           ; (slot 4: the card, for the look)
        pha
        ora #$10
        sta f:PY_C02D
        lda f:PY_DEV+$F         ; ID: 'P'
        cmp #'P'
        bne @no
        lda f:PY_DEV+PY_DEBUG
        lsr a
        bra @x
@no:    clc
@x:     pla
        sta f:PY_C02D
        M16
        rts
PY_DEBUG   = $B

; A pause the machine left without the card's /RES (repl.s ts_init):
; the host hears it close, if the card is there (#17).
; Entry A16 I16; exit A16 I16. A, X clobbered.
px_close_out:
        jsr px_card_on
        M8
        lda f:PY_DEV+$F         ; ID: 'P'
        cmp #'P'
        M16
        bne @x
        jsr px_close_note
@x:     jmp px_card_off

; Slot 4 the card's for a mailbox request outside a session, and back.
; Entry A16 I16; exit A16 I16. A clobbered.
px_card_on:
        M8
        lda f:PY_C02D
        sta f:py_c2d
        ora #$10
        sta f:PY_C02D
        M16
        rts
px_card_off:
        M8
        lda f:py_c2d
        sta f:PY_C02D
        M16
        rts

; Uncaught to the >>> statement's frame, the debugger on, no session
; (trigger (b), unwind.s ex_pausing): the chain parked, then the wait.
; Entry A16 I16 (from $FE). Never returns.
px_pause_b:
        phk
        plb
        ldx #$0000
        jsr cx_park
        lda f:ex_cur
        sta f:px_old+CX_EXC
        lda f:ex_cur+2
        sta f:px_old+CX_EXC+2
        lda #$0000
        sta f:ex_cur
        sta f:ex_cur+2
        lda #2                  ; trigger 1 + 1
; ...and a breakpoint() or a filter's raise outside a session (A: its
; trigger + 1, the chain parked): the host told (PAUSED), the line, and
; the wait (#41).
px_pause_out:
        sta f:pz_open
        jsr px_tok_end          ; (a steer in flight is over: #70)
        lda #$0000              ; no EXEC: CX_DRV 0 says so, to py_pause,
        sta f:py_drv            ; py_steer and py_atprompt (the one
        sta f:py_drv+2          ; discriminator: a past session's py_drv
        sta f:px_old+CX_DRV     ; was parked with the chain, #50.5)
        sta f:px_old+CX_DRV+2
        lda #ts_stack
        tcs
        jsr px_card_on
        jsr px_note
        jsr px_card_off
; The pause's line on the screen, then the wait: Ctrl-C lets it go (the
; raise carried on: its line, >>>); the card's attach request (F6) starts
; serve() with the pause open; a session that ends with it still open
; comes back here (repl.s py_atprompt). KILL resets the machine.
; Entry A16 I16 (DBR = $FC). Never returns.
px_rewait:
        phk
        plb
        lda #ts_stack
        tcs
        jsr px_pline
px_wait:
        M8
        lda f:$00C000           ; a key: Ctrl-C lets it go; the rest are
        bpl @q                  ; dropped
        sta f:$00C010
        cmp #$83
        beq @stop
@q:     M16
        lda f:kqhead            ; (the type-ahead queue: its head)
        tay
        and #$00FF
        tax
        tya
        xba
        and #$00FF
        sta t3
        cpx t3
        beq @vbl
        lda f:kqbuf,x
        and #$007F
        pha
        txa
        inc a
        and #$000F
        M8
        sta f:kqhead
        M16
        pla
        cmp #3
        beq @stop16
@vbl:   jsl ig_frame_l          ; (the voices tick while it waits: U6a #38)
        jsl vm_vbl_l            ; once a frame, the card: an attach?
        bcc px_wait
        M8
        lda f:PY_C02D
        pha
        ora #$10
        sta f:PY_C02D
        lda f:PY_DEV+$A         ; ATTACH
        lsr a
        bcc @no
        lda #0                  ; taken
        sta f:PY_DEV+$A
        pla
        sta f:PY_C02D
        M16
        jml ts_serve_l          ; (unwind.s: serve() with the pause open)
@no:    pla
        sta f:PY_C02D
        M16
        bra px_wait
@stop:  M16
@stop16:
        jsr px_card_on          ; let go: closed, then the raise runs on,
        jsr px_close_note       ; quietly to its line, then >>> (the base
        jsr px_card_off         ; frame's return lands there)
        lda #ts_stack
        tcs
        lda f:ts_repl_ret
        pha
        jmp px_endunwind

; "Paused: <class>: <message> in <function>, line <n> (F6: Pythia,
; Ctrl-C: let it go)", or "Paused: breakpoint() in ..." (#41).
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
px_pline:
        lda #s_paused-px_strs
        jsr px_puts
        lda f:px_old+CX_EXC
        sta t0
        lda f:px_old+CX_EXC+2
        sta t0+2
        bne @exc
        lda #s_bp-px_strs
        jsr px_puts
        bra @in
@exc:   jsr ex_print_line       ; (exc.s)
@in:    lda #s_in-px_strs
        jsr px_puts
        lda #0
        jsr px_frame
        jsr px_fname
        cmp #$FFFF
        bne @nm
        lda #s_mod-px_strs
        jsr px_puts
        bra @ln
@nm:    jsl ts_putname_l
@ln:    lda #s_line-px_strs
        jsr px_puts
        lda #0
        jsr px_frame
        jsr px_line
        jsl ts_putdec_l
        lda #s_keys-px_strs
; The string at px_strs + A, to the screen.
; Entry A16 I16; exit A16 I16. A, X clobbered.
px_puts:
        tax
@l:     lda f:px_strs,x
        and #$00FF
        beq @x
        phx
        jsl ts_putc_l
        plx
        inx
        bra @l
@x:     rts
px_strs:
s_paused: .byte "Paused: ",0
s_bp:   .byte "breakpoint()",0
s_in:   .byte " in ",0
s_mod:  .byte "<module>",0
s_line: .byte ", line ",0
s_keys: .byte " (F6: Pythia, Ctrl-C: let it go)",10,0

; ---- CATCH filters (trigger 3) -------------------------------------------------------

; <py>(16, names): the CATCH filter from the class names in the str
; (space-separated; none: cleared). True, or None when one names no
; exception class (the filter as it was).
py_catch:
        lda #1
        jsr fc_arg
        stz t2                  ; t2: the mask (32 bits)
        stz t2+2
        ldy #4
        lda [t0],y
        clc
        adc #6
        sta t1+2                ; (its end)
        lda #6
        sta t1                  ; (where we are)
@skip:  ldy t1
        cpy t1+2
        bcs @done
        lda [t0],y
        and #$00FF
        cmp #' '
        bne @word
        inc t1
        bra @skip
@word:  ldx #$0000              ; the word, into ex_buf
@wc:    ldy t1
        cpy t1+2
        bcs @wend
        lda [t0],y
        and #$00FF
        cmp #' '
        beq @wend
        M8
        sta f:ex_buf,x
        M16
        inc t1
        inx
        cpx #32
        bcc @wc
        bra @bad
@wend:  stx m0
        jsr ex_lookup           ; (exc.s: m1 = the class)
        bcc @bad
        lda m1
        jsr px_cbit             ; its bit
        ora t2,x
        sta t2,x
        bra @skip
@done:  lda t2
        sta f:py_cmask
        lda t2+2
        sta f:py_cmask+2
        lda #C_TRUE
        sta r0
        stz r0+2
        rts
@bad:   jmp py_none

; A = the bit of class A (a C_EXC cell) in its half of a 32-bit mask, X
; = 0 for the low half, 2 for the high.
; Entry A16 I16; exit A16 I16. Y clobbered.
px_cbit:
        sec
        sbc #C_EXC
        lsr a
        lsr a
        ldx #0
        cmp #16
        bcc @lo
        sbc #16
        ldx #2
@lo:    tay
        lda #1
@b:     dey
        bmi @x
        asl a
        bra @b
@x:     rts

; A fresh raise of ex_cur (unwind.s ex_raise): a pause at the raise itself
; (trigger 3) when the CATCH filter names its class or a base, in code an
; agent's EXEC runs (not the prelude's), with no pause open: once per
; exception object (EXF_FIRED), never a hard stop's or a MemoryError.
; Else nothing.
; Entry A16 I16; exit A16 I16 (or never). A, X, Y, t2, p0-p2, m1 clobbered.
px_filter:
        lda f:py_cmask
        ora f:py_cmask+2
        bne @on
@nr:    rts
@on:    lda f:pz_open
        bne @nr
        lda f:pz_mode           ; (a session's end: nothing pauses)
        cmp #PZM_QUIET
        bcs @nr
        jsr px_agent
        bcc @nr
        lda f:ex_cur
        sta p2
        lda f:ex_cur+2
        sta p2+2
        ldy #EX_FLAGS
        lda [p2],y
        and #EXF_HARD+EXF_FIRED
        bne @nr
        ldx #C_EXC+4*EX_MEMORY
        jsr ex_isa
        bcs @nr
        ldy #EX_CLASS+2         ; a class's own: each builtin class in its
        lda [p2],y              ; MRO (U15, #19.1)
        bne @heap
        ldy #EX_CLASS
        lda [p2],y
@cls:   sta t2                  ; it, then each base: in the filter?
        jsr px_cbit
        and f:py_cmask,x
        bne @yes
        lda t2
        sec
        sbc #C_EXC
        lsr a
        lsr a
        tax
        lda f:ex_parent,x
        and #$00FF
        cmp #$00FF
        bne @up
        brl @no
@up:    asl a
        asl a
        adc #C_EXC
        bra @cls
@heap:  sta p0+2
        ldy #EX_CLASS
        lda [p2],y
        sta p0
        ldy #CL_MRO
        lda [p0],y
        tax
        ldy #CL_MRO+2
        lda [p0],y
        sta p0+2
        stx p0
        ldy #4
        lda [p0],y
        asl a
        asl a
        adc #8
        sta t2+2                ; (its end)
        ldy #8
@m:     cpy t2+2
        bcs @no
        iny
        iny
        lda [p0],y              ; (a class's own: not a builtin)
        dey
        dey
        ora #$0000
        bne @mn
        lda [p0],y
        cmp #C_EXC
        bcc @mn
        cmp #C_EXC+EX_N*4
        bcs @mn
        phy
        jsr px_cbit
        ply
        and f:py_cmask,x
        bne @yes
@mn:    iny
        iny
        iny
        iny
        bra @m
@yes:   lda vm_fp
        sta p1
        lda vm_fp+2
        sta p1+2
        jsr px_hidden
        bcs @no
        jsr px_bound
        bcc @no
        lda f:ex_cur            ; (fired: never again for it)
        sta p2
        lda f:ex_cur+2
        sta p2+2
        ldy #EX_FLAGS
        lda [p2],y
        ora #EXF_FIRED
        sta [p2],y
        lda vm_s0
        tcs
        ldx #$0000
        jsr cx_park
        lda f:ex_cur
        sta f:px_old+CX_EXC
        lda f:ex_cur+2
        sta f:px_old+CX_EXC+2
        lda #$0000
        sta f:ex_cur
        sta f:ex_cur+2
        lda #4                  ; trigger 3 + 1
        jmp px_paused
@no:    rts

; Carry set and pz_bnd = the running chain's EXEC code frame (the one
; whose caller called <py>(EXEC): py_drv), or with no EXEC the base;
; carry clear when none is.
; Entry A16 I16; exit A16 I16. A, X, Y, t3, p0 clobbered.
px_bound:
        jsr px_drv              ; t3: the boundary's caller
        lda vm_fp
        sta p0
        lda vm_fp+2
        sta p0+2
@l:     ldy #FR_PREV
        lda [p0],y
        tax
        ldy #FR_PREV+2
        lda [p0],y
        beq @base
        cmp t3+2
        bne @up
        txa
        cmp t3
        beq @bnd
        lda [p0],y
@up:    sta p0+2
        stx p0
        bra @l
@base:  lda t3+2                ; (as px_scan's)
        bne @no
@bnd:   lda p0
        sta f:pz_bnd
        lda p0+2
        sta f:pz_bnd+2
        sec
        rts
@no:    clc
        rts

; t3 = the frame whose callee is a pause's boundary: in an agent's EXEC
; (py_inexec), the driver's that called <py>(EXEC) (py_drv); with none,
; 0: the boundary is the base, the >>> statement's frame. (py_drv
; outside an EXEC is a past session's: never read, mailbox #50.5.)
; Entry A16 I16; exit A16 I16. A clobbered.
px_drv: lda f:py_inexec
        beq @base
        lda f:py_drv
        sta t3
        lda f:py_drv+2
        sta t3+2
        rts
@base:  stz t3
        stz t3+2
        rts

; A session ended with a pause open (py_atprompt, at >>>): it unwinds
; quietly, then >>> (the host was told it closed). The VM runs on the
; native stack as it is now.
; Entry A16 I16. Never returns.
px_endunwind:
        phk
        plb
        jsr px_letgo
        lda #$0000
        sta f:pz_open
        lda #PZM_QUIET
        sta f:pz_mode
        tsc
        sta vm_s0
        brl px_unwind

; A pause of an agent's code (CX_DRV: its EXEC's driver) let go by the
; user's Ctrl-C or by its session's end, anything but a steer (mailbox
; #43): that code stops hard, as after the user's Ctrl-C in an EXEC (#37):
; py_stop, a hard KeyboardInterrupt at every poll after the grace, and a
; breakpoint's KeyboardInterrupt hard (px_unwind). A user's own program's
; pause (no EXEC: CX_DRV 0) keeps an ordinary one (#50.2).
; Entry A16 I16; exit A16 I16. A clobbered.
px_letgo:
        lda f:px_old+CX_DRV+2
        beq @x
        lda #1
        sta f:py_stop
@x:     rts

; Carry set when ex_cur, uncaught, is the user's KeyboardInterrupt that
; ends a session at a breakpoint() pause: its line isn't printed, since
; the pause, let go, raises its own from the call (#44.2: printed once).
; Entry A16 I16 (from $FE: unwind.s ex_uncaught); exit A16 I16. A, X, Y,
; p2, m1 clobbered.
px_ki_once:
        lda f:py_live
        beq @no
        lda f:pz_open
        beq @no
        lda f:px_old+CX_EXC+2   ; (a breakpoint's: no exception)
        bne @no
        lda f:ex_cur
        sta p2
        lda f:ex_cur+2
        sta p2+2
        ldx #C_EXC+4*EX_KBINT
        jmp ex_isa              ; (exc.s; under it too, #8.4)
@no:    clc
        rts

; ---- steering: the token (P6c) ---------------------------------------------------------
;
; return N v, raise N e and retry N carry the paused exception itself
; through T3's one unwinder as a token (Definitions 3, mailbox #56): no
; except clause takes it (EXF_HARD's skip in ex_find), it never pauses,
; and every finally and cleanup on its way runs with it as their
; exception. raise N switches to e on arriving at N (px_arrive); return
; and retry apply when it leaves N's last handler (px_land). A finally
; that returns, breaks or continues swallows it (px_swallow: cancelled).
; The token is armed (st_arm: the token's flags on its own, st_flags)
; from the run's start; a fresh raise while it is the exception being
; handled, or of the object itself, disarms it (px_replaced: its own
; flags, before it can be a context), and only a finally's end or a bare
; raise of it arms it again (px_rearm, #70, #74). So an exception raised
; and handled inside a finally leaves the steer going, and one that
; escapes it ends the steer by itself: the token is dropped with that
; finally's stack, and landing tests an armed token. It is the token
; while st_act holds, st_arm is set and ex_cur is st_exc.

; Act 3,s (return, raise, retry): the target N (argument 3, a frame
; index the driver checked), the value (argument 4: return's v, raise's
; exception, a class made one: TypeError for anything else, with nothing
; changed yet) and the token: st_*.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
px_tok_set:
        lda #3
        jsr fc_arg
        lda t0+2
        lsr a
        lda t0
        ror a
        jsr px_frame            ; p1: frame N
        lda p1
        sta f:st_frame
        lda p1+2
        sta f:st_frame+2
        lda #4
        jsr fc_arg              ; t0: the value
        lda 5,s
        cmp #STEER_RAISE
        bne @v
        jsr ex_inst             ; (exc.s: an exception, a class made one)
        bcs @v
        ldx #ec_raisetype & $FFFF
        cmp #1                  ; (a class whose __init__ is its own: a
        bne @rt                 ; deviation, U18b)
        ldx #ec_ownclass & $FFFF
@rt:    jml ts_raise_fc_l
@v:     lda t0
        sta f:st_val
        lda t0+2
        sta f:st_val+2
        lda f:px_old+CX_EXC     ; the token: the paused exception
        sta f:st_exc
        sta t2
        lda f:px_old+CX_EXC+2
        sta f:st_exc+2
        sta t2+2
        ldy #EX_FLAGS
        lda [t2],y
        sta f:st_flags
        lda #$0000
        sta f:st_cncl
        lda 5,s
        sta f:st_act
        rts

; Carry set when ex_cur is the token, armed (a steer in flight: st_exc
; is set). Both tests are needed (#70.2): an armed token doesn't mean
; the exception in flight is it. A fresh raise disarms the token only
; when the token is the exception being handled (px_replaced), and a
; generator resumed from a finally the token entered runs with its own
; handled exception, so a raise there leaves the token armed and can
; reach N as itself (pinned: p6c_an_exception_from_a_generator_in_a_
; finally_never_lands).
; Entry A16 I16; exit A16 I16. A clobbered.
px_is_token:
        lda f:st_arm
        beq @no
        lda f:ex_cur
        cmp f:st_exc
        bne @no
        lda f:ex_cur+2
        cmp f:st_exc+2
        bne @no
        sec
        rts
@no:    clc
        rts

; The token's own flags back (disarmed, or the flight's end).
; Entry A16 I16; exit A16 I16. A, Y, t2 clobbered.
px_tok_off:
        lda #$0000
        sta f:st_arm
        lda f:st_exc
        sta t2
        lda f:st_exc+2
        sta t2+2
        lda f:st_flags
        ldy #EX_FLAGS
        sta [t2],y
        rts

; The token's flags for its flight (px_unwind, the run's start): its own,
; hard (no except clause) and never pausing. They stay so while it flies,
; through every finally's and cleanup's re-raise of it and a bare raise
; (#70), until the flight ends.
; Entry A16 I16; exit A16 I16. A, Y, t2 clobbered.
px_tok_arm:
        lda #1
        sta f:st_arm
        lda f:st_exc
        sta t2
        lda f:st_exc+2
        sta t2+2
        lda f:st_flags
        ora #EXF_HARD+EXF_NOPAUSE
        ldy #EX_FLAGS
        sta [t2],y
        rts

; A finally's end re-raising X, or a bare raise of the exception being
; handled (unwind.s: r0, about to be raised again): the token is armed
; again if r0 is it (#74).
; Entry A16 I16 (DBR = $FC); exit A16 I16. A, Y, t2 clobbered (r0 kept).
px_rearm:
        lda r0
        cmp f:st_exc
        bne @x
        lda r0+2
        cmp f:st_exc+2
        bne @x
        jmp px_tok_arm
@x:     rts

; Carry set when the token arrives at frame N for raise N (unwind.s,
; before N's handlers are looked at): the flight is over and ex_cur is e,
; its context the original (unless e is the original), to be raised from
; N's instruction in progress.
; Entry A16 I16 (DBR = $FC); exit A16 I16. A, Y, t2 clobbered (m0, t3
; kept).
px_arrive:
        lda f:st_act
        cmp #STEER_RAISE
        bne @no
        jsr px_at_n
        bcc @no
        jsr px_tok_off
        lda #$0000
        sta f:st_act
        lda f:st_val
        sta f:ex_cur
        sta t2
        lda f:st_val+2
        sta f:ex_cur+2
        sta t2+2
        lda t2
        cmp f:st_exc
        bne @ctx
        lda t2+2
        cmp f:st_exc+2
        beq @y
@ctx:   ldy #EX_CONTEXT
        lda f:st_exc
        sta [t2],y
        iny
        iny
        lda f:st_exc+2
        sta [t2],y
@y:     sec
        rts
@no:    clc
        rts

; Carry set when ex_cur is the token and the running frame is N.
; Entry A16 I16; exit A16 I16. A clobbered.
px_at_n:
        jsr px_is_token
        bcc @no
        lda vm_fp
        cmp f:st_frame
        bne @no
        lda vm_fp+2
        cmp f:st_frame+2
        bne @no
        sec
        rts
@no:    clc
        rts

; The token leaves N's last handler for return N or retry N (unwind.s,
; nothing found in N): the flight is over. A = what N does now: 1
; restart at its entry (retry); return st_val as 2 a function's return,
; 3 a generator's (its resumer sees the end), 4 the EXEC's code's end
; (a steer's run: PYDONE; an EVAL's repr of it); 0: not here.
; Entry A16 I16 (DBR = $FC); exit A16 I16. A, X, Y, t0, t2, r0 clobbered
; (m0, t3 kept).
px_land:
        lda f:st_act
        cmp #STEER_RETURN
        beq @act
        cmp #STEER_RETRY
        beq @act
@no:    lda #0
        rts
@act:   jsr px_at_n
        bcc @no
        jsr px_tok_off
        lda #$0000
        sta f:ex_cur
        sta f:ex_cur+2
        lda f:st_act
        tax
        lda #$0000
        sta f:st_act
        cpx #STEER_RETRY
        bne @ret
        lda #1
        rts
@ret:   lda f:pz_mode           ; the EXEC's code itself (a steer's run)?
        beq @gen
        lda vm_fp
        cmp f:pz_bnd
        bne @gen
        lda vm_fp+2
        cmp f:pz_bnd+2
        bne @gen
        lda f:py_kind           ; an EVAL's result: v's repr (STATE's)
        cmp #CU_EVAL
        bne @pd
        lda f:st_val
        sta t0
        lda f:st_val+2
        sta t0+2
        jsl ts_brepr_l
        lda r0
        sta f:st_val
        lda r0+2
        sta f:st_val+2
@pd:    lda #4
        rts
@gen:   lda f:vm_gens+2         ; a generator's frame?
        beq @fn
        sta t2+2
        lda f:vm_gens
        sta t2
        ldy #GN_FRAME
        lda [t2],y
        cmp vm_fp
        bne @fn
        ldy #GN_FRAME+2
        lda [t2],y
        cmp vm_fp+2
        bne @fn
        lda #3
        rts
@fn:    lda #2
        rts

; A fresh raise (unwind.s ex_raise, before the context is set) disarms
; the token when the token is the exception being handled (in a finally
; it entered, or a callee of one: the new one may replace it, #56, #74),
; or when it raises the object itself (an explicit raise is fresh, even of
; it, #70): its own flags back. The flight goes on: if the new exception
; is handled inside the finally, the finally's end arms it again.
; Entry A16 I16 (DBR = $FC); exit A16 I16. A, Y, t2 clobbered (r0 kept).
px_replaced:
        lda r0
        cmp f:st_exc
        bne @h
        lda r0+2
        cmp f:st_exc+2
        beq @y
@h:     lda f:vm_exc
        cmp f:st_exc
        bne @x
        lda f:vm_exc+2
        cmp f:st_exc+2
        bne @x
@y:     jmp px_tok_off
@x:     rts

; A return, break or continue out of a finally the token entered (unwind.s
; op_pop_finally, p2 = its [prev X W], W True and X the token): the steer
; is swallowed, cancelled (RESULT b1), and the code goes on from there.
; Entry A16 I16 (DBR = $FC); exit A16 I16. A, Y, t2 clobbered (p2, t0
; kept).
px_swallow:
        ldy #8
        lda [p2],y
        cmp #C_TRUE
        bne @x
        ldy #10
        lda [p2],y
        bne @x
        ldy #4
        lda [p2],y
        cmp f:st_exc
        bne @x
        ldy #6
        lda [p2],y
        cmp f:st_exc+2
        bne @x
        jsr px_tok_off
        lda #$0000
        sta f:st_act
        lda #1
        sta f:st_cncl
@x:     rts

; The steer's run is over (px_back, or >>>: repl.s ts_vmreset): a flight
; still going ends (the token's flags back), and nothing is held.
; Entry A16 I16; exit A16 I16. A, Y, t2 clobbered.
px_tok_end:
        lda f:st_arm
        beq @c
        jsr px_tok_off
@c:     lda #$0000
        sta f:st_arm
        sta f:st_act
        sta f:st_cncl
        sta f:st_exc
        sta f:st_exc+2
        sta f:st_val
        sta f:st_val+2
        rts

; ---- the run's end ------------------------------------------------------------------

; The steer's run left the EXEC's code frame by a raise (ex_cur): its
; line, printed (and so captured), ends the ExecResult. The user's
; Ctrl-C (or KILL) is no result: the line, then >>> (vm_poll).
; Entry A16 I16 (from $FE). Never returns.
px_trap_err:
        phk
        plb
        lda f:pz_mode
        cmp #PZM_QUIET
        beq @quiet
        lda f:py_inexec
        beq @quiet
        jsr pc_len              ; the error's line starts here
        sta f:py_errat
        lda f:ex_cur
        sta t0
        lda f:ex_cur+2
        sta t0+2
        jsr ex_print_line
        lda #$0000
        sta f:ex_cur
        sta f:ex_cur+2
        sta t0                  ; (no repr: t0 held the exception)
        sta t0+2
        jsr px_exres_err
        lda #10                 ; (its newline: on the screen only)
        jsr px_putc_out
        lda #0
        jmp px_back
@quiet: lda f:ex_cur            ; at >>>: the line, as an uncaught one's
        sta t0
        lda f:ex_cur+2
        sta t0+2
        jsr ex_print_line
        lda #10
        jsl ts_putc_l
        jml ts_repl

; <py>(17, e): the ExecResult of an EXEC or EVAL its error e ended
; (serve()'s except, U4): the output so far, no repr, and e's line, as it
; prints uncaught (on the screen too, its newline the screen's alone).
; The EXEC is over (no capture, no 30 s).
py_exerr:
        lda #1
        jsr fc_arg
        lda #$0000
        sta f:py_inexec
        lda ts_flags            ; (the line: captured too)
        ora #TSF_PYCAP
        sta ts_flags
        jsr pc_len
        sta f:py_errat
        jsr ex_print_line
        lda ts_flags
        and #$FFFF-TSF_PYCAP
        sta ts_flags
        lda #10
        jsl ts_putc_l
        stz t0                  ; (no repr)
        stz t0+2
        jmp px_exres_err

; The steer's run ended the EXEC's code (PYDONE: an EVAL's repr on the
; stack): its ExecResult, the output and the repr.
; Entry A16 I16 (from $FE). Never returns.
px_trap_done:
        phk
        plb
        lda f:pz_mode
        cmp #PZM_QUIET
        bne @r
        jml ts_repl
@r:     lda #0                  ; (no repr)
        sta t0
        sta t0+2
        lda f:py_kind
        cmp #CU_EVAL
        bne @nv
        lda vm_sp
        sec
        sbc #4
        sta p2
        lda vm_sp+2
        sta p2+2
        lda [p2]
        sta t0
        ldy #2
        lda [p2],y
        sta t0+2
@nv:    jsr px_exres_repr
        lda #0
; The run is over with the ExecResult r0 (A: its RESULT's value): the
; paused chain's generators finished and its sorts back (vm_discard),
; and the driver's chain runs on: <py>(PY_STEER) returns (A, r0).
; Entry A16 I16. Never returns.
px_back:
        pha
        lda r0
        sta p0
        lda r0+2
        sta p0+2
        jsr fc_hold
        jsl vm_discard_l
        lda ts_flags
        and #$FFFF-TSF_PYCAP
        sta ts_flags
        lda #$0000
        sta f:py_inexec
        sta f:pz_mode
        sta f:py_stop           ; (the session's end let it go: its driver
        lda f:st_cncl           ; goes on to <py>(4)); a steer a finally
        beq @nc                 ; swallowed: b1 (P6c, #62)
        pla
        ora #STEER_CANCELLED
        pha
@nc:    jsr px_tok_end          ; (no steer in flight now)
        lda #2                  ; (value, ExecResult)
        jsl tp_new_l
        pla
        ldy #8
        jsr px_tint
        lda f:gc_tmpn
        tax
        lda f:gc_tmp-4,x
        ldy #12
        sta [p0],y
        lda f:gc_tmp-2,x
        ldy #14
        sta [p0],y
        ldx #CX_SIZE            ; the driver's chain
        jsr cx_restore
        lda f:px_old+CX_SIZE+CX_BASE
        clc
        adc vm_fp
        sta vm_sp
        lda vm_fp+2
        sta vm_sp+2
        jsr fc_p0_r0
        jsl vm_push_r0_l
        lda #$0000
        sta f:gc_tmpn
        jml vm_next_l

; The character A to the screen, not the capture.
; Entry A16 I16; exit A16 I16. A clobbered.
px_putc_out:
        pha
        lda ts_flags
        and #$FFFF-TSF_PYCAP
        sta ts_flags
        pla
        jsl ts_putc_l
        rts

; r0 = an ExecResult of the capture: the output up to py_errat and the
; error after it (px_exres_err); or all of it as output and the repr t0
; (0: none) (px_exres_repr). Cut to fit a RESULT, as py_result cuts.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
px_exres_err:
        lda f:py_errat
        bra px_exres
px_exres_repr:
        jsr pc_len
px_exres:
        sta m0                  ; where the output ends
        jsr pc_len              ; the error: m0 .. the end
        sec
        sbc m0
        bcs @e
        lda #0
@e:     sta m0+2
        lda #PR_ROOM            ; what fits: the error first, then the
        sec                     ; repr, then the output
        sbc m0+2
        bcs @r1
        lda #0
        sta m0+2
@r1:    sta m1                  ; room left
        lda #0
        ldx t0+2
        beq @nr
        jsr pr_rlen
        cmp m1
        bcc @nr
        lda m1
@nr:    sta m1+2                ; the repr's length
        lda m1
        sec
        sbc m1+2
        cmp m0
        bcc @o
        lda m0
@o:     pha                     ; 1,s: the output's length
        clc
        adc m1+2
        adc m0+2
        adc #6
        jsl str_new_l
        jsr fc_hold
        ldy #6
        lda 1,s                 ; output
        jsr pr_word
        tax
        jsr pc_ptr
        lda #6
        sta m1
@oc:    cpx #0
        beq @rp
        phy
        ldy m1
        lda [p2],y
        ply
        M8
        sta [p0],y
        M16
        iny
        inc m1
        dex
        bra @oc
@rp:    lda m1+2                ; repr
        jsr pr_word
        tax
        lda #6
        sta m1
@rc:    cpx #0
        beq @er
        phy
        ldy m1
        lda [t0],y
        ply
        M8
        sta [p0],y
        M16
        iny
        inc m1
        dex
        bra @rc
@er:    lda m0+2                ; error
        jsr pr_word
        tax
        lda m0
        clc
        adc #6
        sta m1
@ec:    cpx #0
        beq @x
        phy
        ldy m1
        lda [p2],y
        ply
        M8
        sta [p0],y
        M16
        iny
        inc m1
        dex
        bra @ec
@x:     pla
        jsr fc_drop
        jmp fc_p0_r0

; ---- an EXEC or EVAL in a pause's frame ------------------------------------------

; FRAME_IN: the pause's frame py_tfr's locals and free variables' cells
; into this frame's same slots (trys.s cp_frame_begin made its code so);
; where this code made a slot a cell (a function inside it uses it) and
; the frame's value isn't one, the value goes into that cell.
; Entry A16 I16; exit A16 I16. A, Y, t0, t1, t3, p2 clobbered.
px_frame_in:
        jsr px_slots
@l:     cpy t1
        bcs @x
        jsr px_tval             ; t0: the frame's, t3: this one's
        jsr px_t3cell
        bcc @plain
        jsr px_t0cell
        bcs @plain
        phy                     ; into this one's cell
        ldy #4
        lda t0
        sta [t3],y
        ldy #6
        lda t0+2
        sta [t3],y
        ply
        bra @n
@plain: lda t0
        sta [vm_fp],y
        iny
        iny
        lda t0+2
        sta [vm_fp],y
        dey
        dey
@n:     iny
        iny
        iny
        iny
        bra @l
@x:     rts

; FRAME_OUT: this frame's locals back into the pause's frame, but where
; that one holds a cell (shared with this one already); a cell of this
; code's gives its value.
; Entry A16 I16; exit A16 I16. A, Y, t0, t1, t3, p2 clobbered.
px_frame_out:
        jsr px_slots
@l:     cpy t1
        bcs @x
        jsr px_tval
        jsr px_t0cell
        bcs @n                  ; the frame's own cell: shared
        jsr px_t3cell
        bcc @v
        phy                     ; this one's cell: its value
        ldy #4
        lda [t3],y
        tax
        ldy #6
        lda [t3],y
        sta t3+2
        stx t3
        ply
@v:     lda t3
        sta [p2],y
        iny
        iny
        lda t3+2
        sta [p2],y
        dey
        dey
@n:     iny
        iny
        iny
        iny
        bra @l
@x:     rts

; p2 = the pause's frame (py_tfr); Y = the first slot, t1 = past this
; frame's last (its code's locals: the frame's locals and free cells).
; Entry A16 I16; exit A16 I16. A clobbered.
px_slots:
        lda f:py_tfr
        sta p2
        lda f:py_tfr+2
        sta p2+2
        ldy #CO_NLOCALS
        lda [vm_co],y
        and #$00FF
        asl a
        asl a
        adc #FR_LOCALS
        sta t1
        ldy #FR_LOCALS
        rts

; t0 = the pause frame's slot Y, t3 = this frame's.
; Entry A16 I16; exit A16 I16. A clobbered (Y kept).
px_tval:
        lda [p2],y
        sta t0
        lda [vm_fp],y
        sta t3
        iny
        iny
        lda [p2],y
        sta t0+2
        lda [vm_fp],y
        sta t3+2
        dey
        dey
        rts

; Carry set when t0 (px_t0cell) / t3 (px_t3cell) is a cell object.
; Entry A16 I16; exit A16 I16. A clobbered (Y kept).
px_t0cell:
        lda t0+2
        beq @no
        lda t0
        and #$0003
        bne @no
        lda [t0]
        and #$00FF
        cmp #TY_CELL
        beq @yes
@no:    clc
        rts
@yes:   sec
        rts
px_t3cell:
        lda t3+2
        beq @no
        lda t3
        and #$0003
        bne @no
        lda [t3]
        and #$00FF
        cmp #TY_CELL
        beq @yes
@no:    clc
        rts
@yes:   sec
        rts

; ---- dir(), help(), locals() and <sig> (the agent's helpers) ------------------
; Each but <sig> is a tail call of the prelude's <intro>((mode, x))
; (prodos.s gl_intro): mode 0 dir() and 4 locals(), x the caller's
; namespace (in_ns); 1 dir(x); 2 help(x); 3 help().

bi_dir:
        ldx #0
        ldy #1
        jsl bi_nargs_l
        jsr in_load
        lda bi_argc
        bne @x
        lda #0
        bra in_ns
@x:     lda #1
        bra in_arg
bi_help:
        ldx #0
        ldy #1
        jsl bi_nargs_l
        jsr in_load
        lda bi_argc
        bne @x
        lda #C_NONE
        sta t0
        stz t0+2
        lda f:gc_tmpn
        tax
        lda #3
        bra in_go
@x:     lda #2
in_arg: pha
        lda #0
        jsr fc_arg              ; t0: the argument (on the VM's stack)
        lda f:gc_tmpn
        tax
        pla
        bra in_go
bi_locals:
        ldx #0
        ldy #0
        jsl bi_nargs_l
        jsr in_load
        lda #4
; The caller's namespace, then in_go (mode A): at a module's top level
; (its code has no name: a module's, an exec's), its dict, as CPython's
; locals() is globals() there; in a function, a list of (name, value),
; its bound locals and free variables (px_locals, as a pause's frame
; lists them), which <intro> makes a dict.
in_ns:  pha                     ; (the mode)
        lda f:gc_tmpn
        pha                     ; (the holds at entry)
        ldy #CO_NAME
        lda [vm_co],y
        iny
        iny
        ora [vm_co],y
        bne @fn
        ldy #CO_GLOBALS
        lda [vm_co],y
        sta t0
        iny
        iny
        lda [vm_co],y
        sta t0+2
        bra @go
@fn:    lda vm_fp               ; held three: the frame, the frame again (a
        sta p0                  ; pause's frame's name, there), the list
        lda vm_fp+2
        sta p0+2
        jsr fc_hold
        jsr fc_hold
        lda #0
        jsl ls_new_l
        jsr fc_hold
        jsr px_locals
        lda f:gc_tmpn
        tax
        lda f:gc_tmp-4,x
        sta t0
        lda f:gc_tmp-2,x
        sta t0+2
@go:    plx
        pla
; r0 = (mode A, x t0), and <intro> tail-called with it; the holds back to
; X. t0 is rooted (an argument, or held).
in_go:  phx                     ; 7,s: the holds to go back to
        pha                     ; 5,s: the mode
        lda t0+2
        pha
        lda t0
        pha                     ; 1,s: x
        lda #2
        jsl tp_new_l
        lda 5,s
        ldy #8
        jsr px_tint
        pla
        ldy #12
        sta [p0],y
        pla
        ldy #14
        sta [p0],y
        pla
        pla
        sta f:gc_tmpn
        jsr fc_p0_r0
        lda #PL_INTRO
        jsl bi_tail_l
        rts
; <intro> compiled, the first time (it keeps what the call needs).
in_load:
        lda #PL_INTRO
        jsl gn_load_l
        rts

; <sig>(f): None, or for a Python function (positional, keyword-only,
; flags (CF_VARARGS, CF_VARKW), positional-only, defaults (a tuple, or
; None), then its parameters' names), for help(); for a builtin, its
; help line (helptext.s hl_text: a str), or None for a hidden one.
bi_sig:
        ldx #1
        ldy #1
        jsl bi_nargs_l
        jsr sg_code
        bcs @fn
        lda t0+2                ; (sg_code's t0: the argument)
        bne @none
        lda t0
        bit #$0003
        bne @none
        sec
        sbc #C_BUILTIN
        bcc @none
        cmp #BI_END*4
        bcs @none
        lsr a
        lsr a
        jsl hl_doc_l
        rts
@none:  lda #C_NONE
        sta r0
        stz r0+2
        rts
@fn:    ldy #CO_NARGS           ; how many names: the positional and
        lda [p2],y              ; keyword-only, *args, **kwargs
        and #$00FF
        sta m0
        ldy #CO_KWONLY
        lda [p2],y
        and #$00FF
        clc
        adc m0
        sta m0
        ldy #CO_FLAGS
        lda [p2],y
        and #CF_VARARGS
        beq @a
        inc m0
@a:     lda [p2],y
        and #CF_VARKW
        beq @b
        inc m0
@b:     lda m0
        pha                     ; 1,s: n
        clc
        adc #5
        jsl tp_new_l
        jsr sg_code             ; (p2 again)
        ldy #CO_NARGS
        lda [p2],y
        and #$00FF
        ldy #8
        jsr px_tint
        ldy #CO_KWONLY
        lda [p2],y
        and #$00FF
        ldy #12
        jsr px_tint
        ldy #CO_FLAGS
        lda [p2],y
        and #CF_VARARGS+CF_VARKW
        ldy #16
        jsr px_tint
        ldy #CO_POSONLY
        lda [p2],y
        and #$00FF
        ldy #20
        jsr px_tint
        ldy #FN_DEFAULTS+2      ; its defaults (0: none)
        lda [t0],y
        tax
        dey
        dey
        lda [t0],y
        ldy #24
        cpx #$0000
        bne @d
        lda #C_NONE
@d:     sta [p0],y
        iny
        iny
        txa
        sta [p0],y
        iny                     ; the names: None until each is made
        iny
@z:     tya
        lsr a
        lsr a
        sec
        sbc #7
        cmp 1,s
        bcs @held
        lda #C_NONE
        sta [p0],y
        iny
        iny
        lda #$0000
        sta [p0],y
        iny
        iny
        bra @z
@held:  jsr fc_hold
        lda #0
        pha                     ; 1,s: i; 3,s: n
@nm:    lda 1,s
        cmp 3,s
        bcs @done
        jsr sg_code
        ldy #CO_NCONSTS         ; its name: after the constants
        lda [p2],y
        asl a
        asl a
        adc #CO_CONSTS
        sta m1
        lda 1,s
        asl a
        adc m1
        tay
        lda [p2],y
        bit #$8000              ; (hidden: stays None)
        bne @next
        jsl nm_str_l
        lda f:gc_tmpn
        tax
        lda f:gc_tmp-4,x
        sta p0
        lda f:gc_tmp-2,x
        sta p0+2
        lda 1,s
        asl a
        asl a
        adc #28
        tay
        lda r0
        sta [p0],y
        iny
        iny
        lda r0+2
        sta [p0],y
@next:  lda 1,s
        inc a
        sta 1,s
        bra @nm
@done:  pla
        pla
        lda f:gc_tmpn
        tax
        lda f:gc_tmp-4,x
        sta p0
        lda f:gc_tmp-2,x
        sta p0+2
        jsr fc_drop
        jmp fc_p0_r0
; Carry set when the argument (t0) is a Python function: p2 = its code.
; Entry A16 I16; exit A16 I16. A, Y clobbered.
sg_code:
        lda #0
        jsr fc_arg
        lda t0+2
        beq @no
        lda t0
        and #$0003
        bne @no
        lda [t0]
        and #$00FF
        cmp #TY_FUNC
        bne @no
        ldy #FN_CODE
        lda [t0],y
        sta p2
        iny
        iny
        lda [t0],y
        sta p2+2
        sec
        rts
@no:    clc
        rts
