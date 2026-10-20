; =====================================================================
; iigs.events (ts-deck #L4): input captured once a frame, so a program
; whose loop takes several frames loses no click and no key (the
; verifier's V-b, V-c: a click held under an iteration, or the second of
; two keys typed inside one, was lost to mouse() and $C000's one latch).
;
; events(True) clears the queue and starts capture; events(False) stops
; it; events() (or None) returns what was queued, a list of tuples, and
; empties it: ('down', x, y) and ('up', x, y) at the button's edges, the
; pointer as mouse() gives it (its line's SHR mode's pixels); ('key',
; code, mods), code 0-127, mods $C025's shift (1), control (2), Option
; ($40) and Open-Apple ($80) bits; after them ('dropped', n) once, when
; the ring (EV_N) was full and the n newest went.
;
; Where it samples: the frame routine's work (iigs.s ig_fwork), at every
; frame vm_poll, a long native's ticks or a collection's see; a key
; (ev_poll_l: $C000's strobe, taken and cleared at $C010), and each
; mouse report's button against the last edge queued (ev_btn_j, from
; ig_drain, mouse()'s too: no edge goes unqueued). A Ctrl-C is left in
; the latch for vm_poll (KeyboardInterrupt, as ever). >>> ends the
; capture (repl.s ts_repl, before the line is read: KEYIN, the only
; reader of the keyboard's line, never shares it; and so after a
; reset's ts_init, before any program). With capture off nothing is
; read: $C000 is the program's. ($FF holds only the two hooks: its room
; is rom.rs no_direct_page_name_is_used_before_its_definition's.)
;
; The keys typed ahead in KEYIN's queue ($03B0: the Pythia agent's) are
; taken too, so an agent can type into a program's fields; the queue is
; only a source (its 16 bytes have no room for a mouse edge or the
; modifiers). show3200(frames=0) waits for a key it finds itself: while
; capturing, the keyboard's and the queue's are events()' first, so stop
; the capture (or give frames) around it. The state is bank $03's (defs.s ev_on .. ev_b, before gll).
; Bank $FD, runtime (rom.rs the_compile_never_polls); $FE keeps the THUNK.
; =====================================================================

        LONG ev_events_l, ev_events
        LONG ev_wait_l, ev_wait

; A frame's keys (ig_fwork's): while capturing, a key on the strobe (the
; strobe cleared), then every key in KEYIN's type-ahead queue (the
; Pythia agent's typing: mods 0), up to a Ctrl-C, which is left (in the
; latch, or at the queue's head) for vm_poll; and none of the queue's
; once a session's card says KILLED (vm_poll drops them: #72, #77). Its
; callers' contract (ig_frame's): it never raises, allocates nothing,
; touches no direct page, and reads and writes only through long
; addresses, so any DBR.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
ev_poll_l:
        lda f:ev_on
        beq @x
        M8
        lda f:kbd               ; (one byte: $C001 is a soft switch's neighbour)
        bpl @q8
        and #$7F
        cmp #3                  ; Ctrl-C: vm_poll's
        beq @q8
        xba
        lda f:$00C025           ; (one byte: $C026 is the ADB micro's data)
        sta f:kbdstrb
        M16
        tay                     ; Y: the code << 8 | the modifiers
        and #$00C3
        tax
        tya
        xba
        and #$007F
        txy                     ; X: the code, Y: the modifiers
        tax
        lda #EV_KEY
        jsr ev_push
        bra @q
@q8:    M16
@q:     lda f:py_live           ; KILLED: the queue is vm_poll's to drop
        beq @qk
        M8
        lda f:PY_STATUS         ; (one byte, as vm_poll's)
        M16
        lsr a
        bcs @x
@qk:    M8
        lda f:kqhead
        cmp f:kqtail
        beq @x8                 ; empty
        M16
        and #$00FF
        tax
        lda f:kqbuf,x
        and #$007F
        cmp #3
        beq @x
        pha
        txa                     ; taken
        inc a
        and #$000F
        M8
        sta f:kqhead
        M16
        plx
        ldy #$0000
        lda #EV_KEY
        jsr ev_push
        bra @qk
@x8:    M16
@x:     rtl

; The mouse's report just read (iigs.s ig_drain's, by jml, to save $FF
; a few bytes): while capturing, the button against the last edge
; queued, and an edge queued at the pointer; then back to ig_drain (jml:
; its own rts returns to its caller), for the next report.
; Entry A16 I16; exit A16 I16, at ig_drain. A, X, Y clobbered.
ev_btn_j:
        lda f:ev_on
        beq @x
        lda f:ig_mb
        cmp f:ev_mb
        beq @x
        sta f:ev_mb
        eor #$0001              ; 1 (down): EV_DOWN, 0: EV_UP
        inc a
        pha
        lda f:ig_mx
        tax
        lda f:ig_my
        tay
        pla
        jsr ev_push
@x:     jml ig_drain

; Queue the event A (its kind), X, Y; the ring full, it's dropped and
; counted (to $7FFF).
; Entry A16 I16; exit A16 I16. A, X clobbered.
ev_push:
        pha
        lda f:ev_n
        cmp #EV_N
        bcc @room
        pla
        lda f:ev_drop
        cmp #$7FFF
        bcs @x
        inc a
        sta f:ev_drop
@x:     rts
@room:  inc a
        sta f:ev_n
        phx
        lda f:ev_t
        tax
        inc a
        inc a
        and #EV_N*2-1
        sta f:ev_t
        pla
        sta f:ev_a,x
        tya
        sta f:ev_b,x
        pla
        sta f:ev_k,x
        rts

; ts_repl's (>>>): capture off.
; Entry A16 I16; exit A16 I16. A clobbered.
ev_off_l:
        lda #$0000
        sta f:ev_on
        rtl

; events(on=None).
; Entry A16 I16 (bi_args, bi_argc); exit A16 I16, r0 the result.
ev_events:
        ldx #0
        ldy #1
        jsl bi_nargs_l
        lda bi_argc
        beq @read
        ldy #0
        lda [bi_args],y
        sta t0
        ldy #2
        lda [bi_args],y
        sta t0+2
        bne @set
        lda t0
        cmp #C_NONE
        beq @read
@set:   jsl ts_truth_l          ; (A: 0 or 1)
        tax
        beq @on
        lda #$0000              ; on: from empty
        sta f:ev_n
        sta f:ev_drop
        lda f:ig_mb
        sta f:ev_mb
@on:    txa
        sta f:ev_on
        lda #C_NONE
        sta r0
        stz r0+2
        rts
; The list: room for what's queued and a drop; each event taken off the
; ring (ev_n less one) before its tuple is made, so one queued meanwhile
; (a collection's frames) waits for the next call.
@read:  lda f:ev_n
        pha                     ; (the events to take)
        inc a
        jsl ls_new_l
        jsr fd_hold
        lda p0
        sta p1
        lda p0+2
        sta p1+2
@next:  lda 1,s
        beq @drops
        dec a
        sta 1,s
        lda f:ev_n              ; the oldest: slot (t - 2n) mod 64
        asl a
        eor #$FFFF
        sec
        adc f:ev_t
        and #EV_N*2-1
        tax
        lda f:ev_n
        dec a
        sta f:ev_n
        lda f:ev_b,x
        pha
        lda f:ev_a,x
        pha
        lda f:ev_k,x
        asl a
        tax
        lda f:ev_names-2,x
        pha
        lda #3
        jsl tp_new_l
        pla
        ldy #8
        jsr @str
        pla
        jsr @int
        pla
        jsr @int
        jsr @app
        bra @next
@drops: pla
        lda f:ev_drop
        beq @end
        pha
        lda #$0000              ; (reported once; one dropped meanwhile
        sta f:ev_drop           ; counts again)
        lda #2
        jsl tp_new_l
        lda #ev_sdrop & $FFFF
        ldy #8
        jsr @str
        pla
        jsr @int
        jsr @app
@end:   jsr fd_drop
        lda p1
        sta r0
        lda p1+2
        sta r0+2
        rts
; Item Y of the tuple p0: the str at A (this bank's), or the int A; Y on.
@str:   sta [p0],y
        iny
        iny
        lda #^ev_sdrop
        bra @hi
@int:   asl a
        ora #$0001
        sta [p0],y
        iny
        iny
        lda #$0000
@hi:    sta [p0],y
        iny
        iny
        rts
; The tuple p0 onto the list p1.
@app:   lda p0
        sta t1
        lda p0+2
        sta t1+2
        jsl ls_append_l
        rts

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
@rng:   ldx #ed_wfrm & $FFFF
        jml ts_raise_fd_l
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
ed_wfrm: .byte "ValueError: frames must be in range(0, 32768)",0

ev_names: .word ev_sdown & $FFFF, ev_sup & $FFFF, ev_skey & $FFFF ; (by kind - 1)
        .align 4                ; (an object: a cell's low bit is an int's tag)
ev_sdown: NAMESTR 4, "down"
ev_sup:   NAMESTR 2, "up"
ev_skey:  NAMESTR 3, "key"
ev_sdrop: NAMESTR 7, "dropped"

        .assert * <= $FE0000, "bank $FD runs into $FE (its signature at $FE:0000)"
