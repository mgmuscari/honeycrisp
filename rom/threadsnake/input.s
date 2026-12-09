; =====================================================================
; Natives that wait on the keyboard: input()'s line, iigs.wait and iigs.key.
; Bank $FF, in the free run above Palimpsest's firmware ($FD, the bridge and
; $FF's other runs have no room), leaving the firmware room to grow; $FE keeps
; each one's dispatch entry, a THUNK (modules.s).
; =====================================================================

        .org $FFDC00

        LONG il_getline_l, il_getline
        LONG ev_wait_l, ev_wait
        LONG il_frame_l, il_frame
        LONG il_key_l, il_key

; iigs.key(wait=False, /): the next key's code, or None; wait: until there is
; one. See docs/design/agent-live-keys.md 7. An exec's code (py_inexec 1) sees
; the latch only: the queue is a driven program's, or the keyboard's own at no
; agent's code. vm_poll first, each time round: Ctrl-C, KILL, the clock and the
; voices; a key from the queue is taken, then KILLED checked (#77), by a poll.
; Entry A16 I16 (bi_args, bi_argc); exit A16 I16, r0 the result.
il_key:
        ldx #0
        ldy #1
        jsl bi_nargs_l
        lda #$0000
        ldx bi_argc
        beq @w0
        ldy #0
        lda [bi_args],y
        sta t0
        ldy #2
        lda [bi_args],y
        sta t0+2
        jsl bi_int_l            ; (a bool or an int; TypeError for the rest)
        lda m0
        ora m0+2
@w0:    pha                     ; 1,s: wait
        beq @go
        lda f:py_stop           ; nobody can send those keys: as input()
        bne @eof
        lda f:py_inexec
        cmp #1
        beq @eof
        lda f:ev_on             ; the capture has the keys: it'd never return
        beq @go
        ldx #ef_keycap & $FFFF
        jml ts_raise_ff_l
@eof:   ldx #ef_eof & $FFFF
        jml ts_raise_ff_l
@go:    jsl vm_poll_l
        lda f:ev_on
        bne @none
        M8
        lda f:kbd               ; the latch (one byte: $C001 is a soft switch's
        bpl @q                  ; neighbour)
        and #$7F
        cmp #3                  ; a Ctrl-C: vm_poll's
        beq @q
        sta f:kbdstrb
        bra @got
@q:     M16
        lda f:py_inexec
        cmp #1
        beq @none
        M8
        lda f:kqhead
        cmp f:kqtail
        beq @none8
        M16
        and #$00FF
        tax
        lda f:kqbuf,x
        and #$007F
        cmp #3                  ; (vm_poll's, at the head)
        beq @none
        pha
        txa
        inc a
        and #$000F
        M8
        sta f:kqhead
        M16
        jsl vm_poll_l           ; (KILLED: it goes)
        pla
        bra @have
@none8: M16
@none:  lda 1,s
        bne @go
        pla
        lda #C_NONE
        sta r0
        stz r0+2
        rts
@got:   M16
        and #$007F
@have:  sec
        rol a
        sta r0
        stz r0+2
        pla
        rts
ef_keycap: .byte "RuntimeError: iigs.events has the keys: key(True) would never return",0

; The bridge's frame routine (br_tick, while KSW waits for a key): ig_frame,
; and while input() waits in a session (rh_noh = 2) what vm_poll would watch
; if it ran: the card's KILLED and, in an agent's code, its clock. Either
; gives the line up (rh_noh = 3): KSW hands GETLN a Ctrl-C, and il_getline
; polls, which raises what a loop would get. It stops one frame short of
; PY_LIMIT, so vm_poll is the one that reaches it. As ig_frame's contract:
; keeps every register, no direct page, any DBR.
; Entry native, A16 I16; exit A16 I16.
il_frame:
        jsl ig_frame_l
        pha
        phx
        lda f:rh_noh
        and #$00FF
        cmp #2
        bne @x
        jsl fr_latch_l
        lda f:fr_n
        cmp f:py_vbl
        beq @x
        sta f:py_vbl
        M8
        lda f:PY_STATUS
        M16
        lsr a
        bcs @out
        lda f:py_inexec
        beq @x
        lda f:py_ticks
        inc a
        cmp #PY_LIMIT-1
        bcs @out
        sta f:py_ticks
        bra @x
@out:   lda #3
        sta f:rh_noh
@x:     plx
        pla
        rts

; <getline>(): input()'s read. An agent's exec has no stdin (serve() can't
; answer it: mailbox #61, #65), though a program it drives has
; (docs/design/agent-live-keys.md). Otherwise a line through the bridge, with
; rh_noh set: the prompt's plain path, so the card is never looked at and
; nothing attaches into a program waiting here (#65), and the line stays
; out of >>>'s history. The capture is off meanwhile, as at >>>: the line's
; keys are the line's. Ctrl-C raises as vm_poll's does, hard in a session.
; A line past the buffer is drained through its Return and refused, as at
; >>>.
; Entry A16 I16, DBR = $FF; exit A16 I16, r0 the str. Everything but the VM
; registers clobbered.
il_getline:
        lda f:py_stop           ; (stopped, a finally's grace: never a wait)
        bne @eof
        lda f:py_inexec
        beq @read
        cmp #2                  ; (driven: the agent has its keys)
        beq @read
@eof:
        ldx #ef_eof & $FFFF
        jml ts_raise_ff_l
@read:  lda f:ev_on
        pha
        lda #$0000
        sta f:ev_on
        lda f:py_live           ; (2 in a session: il_frame watches)
        beq @one
        lda #$0001
@one:   inc a
        sta f:rh_noh
        jsl BR_GETLNP           ; X = the length
        lda f:rh_noh
        and #$00FF
        tay                     ; Y: 3 if il_frame gave the line up
        lda #$0000
        sta f:rh_noh
        pla
        sta f:ev_on
        cpy #3
        bne @user
@stop:  jsl vm_poll_l           ; KILLED or the clock: what a loop gets, at its
        bra @stop               ; next poll
@user:  lda f:rh_cc
        and #$00FF
        beq @nc
        lda f:py_live           ; Ctrl-C, as vm_poll's: in an agent's code a
        beq @int                ; hard stop with a grace, and no result
        lda f:py_inexec
        beq @hard
        lda #1
        sta f:py_stop
        lda #$0000
        sta f:py_inexec
@hard:  lda #EXF_HARD+EXF_NOPAUSE
        sta f:ex_mkf
@int:   ldx #ec_interrupt & $FFFF
        jml ts_raise_fc_l
@nc:    cpx #RP_LINE_MAX+1
        bcc @fits
@drop:  jsl BR_RDKEYT
        and #$007F
        cmp #13
        bne @drop
        ldx #ef_inlong & $FFFF
        jml ts_raise_ff_l
@fits:  phx
        txa
        jsl str_new_l           ; p0
        pla
        sta m0
        ldx #$0000
        ldy #6
        M8
@c:     cpx m0
        beq @end
        lda f:inbuf,x
        and #$7F
        sta [p0],y
        inx
        iny
        bra @c
@end:   lda #$00                ; (in the padding)
        sta [p0],y
        M16
        lda p0
        sta r0
        lda p0+2
        sta r0+2
        rts
ef_eof: .byte "EOFError: EOF when reading a line",0
ef_inlong: .byte "ValueError: input line too long (more than 253 characters)",0

; wait(frames): sleep until an event is queued (capturing) or frames
; frames pass, frames 0-32767; True if events wait, else False. While
; capturing a pointer move ends it too (False: a move is no event). A long
; native: vm_poll at every turn (Ctrl-C, KILL, an exec's time, and the
; frame clock's sample, so the voices and the capture go on), a few
; hundred cycles apart. The frames are ig_fc's, from the entry.
; Entry A16 I16 (bi_args, bi_argc); exit A16 I16, r0 the result.
ev_wait:
        ldx #1
        ldy #1
        jsl bi_nargs_l
        ldy #0
        lda [bi_args],y
        sta t0
        ldy #2
        lda [bi_args],y
        sta t0+2
        lda t0                  ; an int's cell: n << 1 | 1
        lsr a
        bcs @tag
        jsl bi_int_l            ; (a bool; TypeError for the rest)
        bra @val
@tag:   lda t0+2
        cmp #$8000
        ror a
        sta m0+2
        lda t0
        ror a
        sta m0
@val:   lda m0+2
        bne @rng
        lda m0
        bmi @rng
        pha                     ; 7,s: the frames
        lda f:ig_fc
        pha                     ; 5,s: the count at the entry
        lda f:ig_my
        pha                     ; 3,s, 1,s: the pointer at the entry
        lda f:ig_mx
        pha
@w:     lda f:ev_on
        beq @t
        lda f:ev_n
        ora f:ev_drop
        bne @yes
        lda f:ig_mx             ; capturing, a move ends it too (deck: the
        cmp 1,s                 ; cursor's first move after a quiet spell
        bne @no                 ; lagged up to 4 frames); not an event:
        lda f:ig_my             ; False
        cmp 3,s
        bne @no
@t:     lda f:ig_fc
        sec
        sbc 5,s
        cmp 7,s
        bcs @no
        jsl vm_poll_l
        bra @w
@rng:   ldx #ef_wfrm & $FFFF
        jml ts_raise_ff_l
@yes:   ldx #C_TRUE
        bra @r
@no:    ldx #C_FALSE
@r:     pla
        pla
        pla
        pla
        stx r0
        stz r0+2
ev_waitx:                       ; (rom.rs: where wait returns)
        rts
ef_wfrm: .byte "ValueError: frames must be in range(0, 32768)",0

        .assert * <= $FFE000, "input.s runs into track.s"
