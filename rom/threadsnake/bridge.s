; =====================================================================
; The bridge: Threadsnake runs in native mode from bank $FE; Palimpsest's
; I/O (COUT, RDKEY, GETLN) runs in emulation mode with its stack in page
; 1 and its zero page at $0000. These stubs live in bank $FF where bank
; 0 sees them through the language card ($00:F000 = $FF:F000), so the
; I/O routines run with PBR = 0 as they expect.
;
; Native callers use the bank-0 aliases: jsl BR_COUT etc.
; =====================================================================
        .assert fw_end <= $FFF000, "Palimpsest's firmware runs into the bridge"

br_s    = $0008F8           ; native S while in emulation mode
br_a    = $0008FA           ; A in and out (16 bits)
br_x    = $0008FC           ; X out (8 bits)
br_vbl  = $0008FD           ; br_attkey: $C019 bit 7 as last seen
br_fn   = $0008FE           ; index into br_tab
        .assert br_vbl = br_x + 1 && br_fn = br_vbl + 1, "a 16-bit word over br_vbl"

BR_COUT  = br_cout & $FFFF
BR_RDKEY = br_rdkey & $FFFF
BR_GETLN = br_getln & $FFFF
BR_RAMSIZE = br_ramsize & $FFFF
BR_GETLNP = br_getlnp & $FFFF

        .org $FFF000

; Entry (all three): native mode, any M/X; A low byte = the argument
; (COUT: the character, high bit set). GETLN reads into inbuf ($0200)
; without printing a prompt.
; Exit: native mode, M/X as on entry; A low byte = the routine's A, A high
; byte kept; X = the routine's X (8 bits, zero-extended when X is 16-bit);
; Y, D, DBR and S preserved.
br_cout:
        php
        rep #$30
        .a16
        .i16
        sta f:br_a
        lda #$0000
        bra br_go
br_rdkey:
        php
        rep #$30
        sta f:br_a
        lda #$0002
        bra br_go
br_getln:
        php
        rep #$30
        sta f:br_a
        lda #$0004
        bra br_go
br_ramsize:                     ; returns A = the number of RAM banks
        php
        rep #$30
        sta f:br_a
        lda #$0006
        bra br_go
br_getlnp:                      ; GETLN at the REPL's prompt (br_atline)
        php
        rep #$30
        sta f:br_a
        lda #$0008
; A16 I16 here; the caller's P is on the stack.
br_go:  sta f:br_fn
        phy
        phb
        phd
        tsc
        sta f:br_s
        lda #$0000
        tcd                     ; Palimpsest's zero page
        lda #$01FF
        tcs                     ; and its page-1 stack
        sep #$30
        .a8
        .i8
        lda #$00
        pha
        plb                     ; DBR = 0
        sec
        xce                     ; emulation mode
        lda f:br_fn
        tax
        lda f:br_a
        jsr (br_tab,x)
        sta f:br_a
        txa
        sta f:br_x
        clc
        xce                     ; native, still 8-bit
        rep #$30
        .a16
        .i16
        lda f:br_s
        tcs
        pld
        plb
        ply
        lda f:br_x
        and #$00FF
        tax
        lda f:br_a
        plp
        rtl
br_tab: .word cout, rdkey, getln1, br_banks, br_atline

; GETLN for the REPL (Threadsnake's ts_repl): while it waits for a key, the
; Pythia card in slot 4 may ask for its driver (ATTACH, mailbox #54).
; Then the request is taken, whatever was typed ahead goes, py_attreq is
; set and a Return ends the line, which ts_repl throws away to serve.
; Slot 4 is selected for a look once as the prompt starts (is there a
; Pythia?), and then, only if there is, once a frame (mailbox #62): a
; card inserted while >>> waits is seen at the next prompt.
; Emulation mode, A8 X8, D = 0, DBR = 0.
        .a8
        .i8
br_atline:
        lda $C02D
        pha
        ora #$10
        sta $C02D
        ldx $C0CF               ; ('P': a Pythia)
        pla
        sta $C02D
        cpx #'P'
        beq @hook
        jmp getlnh              ; none: GETLN, with the history
@hook:  lda rdvbl
        and #$80
        sta br_vbl
        lda #<br_attkey
        sta kswl
        lda #>br_attkey
        sta kswh
        lda #$01                ; (KEYIN's dropped key waits here again:
        sta kq_rewait           ; setkbd clears it, T5 U6e)
        jsr getlnh
        pha
        jsr setkbd              ; (KEYIN again, for every other reader)
        pla
        rts
; KSW meanwhile: KEYIN, once a key is waiting (it checks a queued one
; against the card's KILLED: palimpsest.s kq_killed, mailbox #77); until
; then, the card.
br_attkey:
        sta kya                 ; (the character under the cursor: KEYIN's)
@w:     lda kqhead              ; a key, typed ahead or on the keyboard?
        cmp kqtail
        bne @key
        lda kbd
        bmi @key
        lda rdvbl               ; once a frame: as VBL starts
        and #$80
        cmp br_vbl
        beq @w
        sta br_vbl
        ora #$00
        bpl @w
        lda rh_ag               ; KILLED with the agent's keys in the
        beq @att                ; statement: it goes, as Ctrl-C's (T5 U6d,
        jsr kq_killed           ; mailbox #30: the user's next Return
        bcs @cancel             ; never runs the agent's fragment)
@att:   lda $C02D               ; the card in slot 4, selected for the look
        pha
        ora #$10
        sta $C02D
        lda $C0CA               ; ATTACH
        lsr a
        bcc @no
        stz $C0CA               ; taken
        pla
        sta $C02D
        lda #$01
        sta f:py_attreq
        bit kbdstrb             ; nothing typed survives: the queue empty,
        phx                     ; (X: GETLN's count so far)
        ldx kqtail              ; then a Return in it
        lda #$8D
        sta kqbuf,x
        txa
        inc a
        and #$0F
        stx kqhead
        sta kqtail
        plx
        bra @w
@no:    pla
        sta $C02D
        bra @w
@key:   lda kqhead              ; the agent's key (queued: KEYIN takes it,
        cmp kqtail              ; or, the card KILLED, drops it and waits
        beq @kin                ; here again, where the poll cancels) marks
        lda #$01                ; the statement as holding its keys
        sta rh_ag
@kin:   lda kya
        jmp keyin
@cancel:
        ldy ch                  ; (the character under the cursor back, as
        lda kya                 ; KEYIN leaves it)
        sta (basl),y
        lda #$83                ; Ctrl-C: getlnh cancels the line
        rts

; Palimpsest's ramsize leaves the count of RAM banks in cnt.
br_banks:
        jsr ramsize
        lda cnt
        rts

; ---- the REPL's line history (T4 U1) ---------------------------------------
; GETLN (palimpsest.s getln1) at >>> and ..., which also keeps the last
; RH_N lines entered (defs.s rh_ring): Up ($8B) recalls the one before
; the line shown, Down ($8A) the one after, and past the newest an empty
; line; the recalled line replaces what was typed, on the screen too, and
; is edited as typed. Return keeps the line unless it is blank or the
; newest again. getln1 stays as it is for the monitor.
; Emulation mode, A8 X8, D = 0, DBR = 0. X = the length; bufl, bufh,
; rh_t, rh_r and rh_t2 clobbered.
getlnh: lda rh_magic            ; set up since the last reset? (a disk
        cmp #<RH_MAGIC          ; booted meanwhile may have used $6000)
        bne @init
        lda rh_magic+1
        cmp #>RH_MAGIC
        bne @init
        lda rh_head             ; (and its state in range: a store never
        cmp #RH_N               ; goes past the ring, #12)
        bcs @init
        lda rh_count
        cmp #RH_N+1
        bcc @ok
@init:  lda #<RH_MAGIC
        sta rh_magic
        lda #>RH_MAGIC
        sta rh_magic+1
        stz rh_head
        stz rh_count
@ok:    lda ch
        sta rh_col
        stz rh_cur
        stz rh_cc
        ldx #$00
@key:   jsr rdkey
        cmp #$83                ; Ctrl-C: the line cancelled, not kept
        beq @cc                 ; (ts_repl reads rh_cc: T5 U6b)
        cmp #$FF                ; delete
        beq @bs
        cmp #$88                ; backspace / left arrow
        beq @bs
        cmp #$8D
        beq @cr
        cmp #$8B                ; up arrow
        beq @up
        cmp #$8A                ; down arrow
        beq @down
        cmp #$A0
        bcc @key
        sta inbuf,x
        jsr cout
        inx
        cpx #$FE
        bcc @key
@cr:    lda #$8D
        sta inbuf,x
        jsr cout
        jmp rh_keep
@cc:    inc rh_cc
        ldx #$00
        lda #$8D
        sta inbuf,x
        jmp cout
@bs:    cpx #$00
        beq @key
        dex
        lda #$88
        jsr cout
        lda #$A0
        jsr cout
        lda #$88
        jsr cout
        bra @key
@up:    lda rh_cur              ; (on the oldest: it stays)
        cmp rh_count
        bcs @key
        inc rh_cur
        bra @show
@down:  lda rh_cur              ; (on the new line: nothing)
        beq @key
        dec rh_cur
@show:  jsr rh_show
        bra @key

; Show the line rh_cur back (0: an empty one) in place of the X typed:
; inbuf and the screen; X = its length.
; Emulation mode, A8 X8. A, Y clobbered.
rh_show:
        jsr rh_erase
        lda rh_cur
        beq @x
        jsr rh_ptr
        lda (bufl)              ; its length
        sta rh_t
        ldy #$00
@c:     cpy rh_t
        beq @x
        iny
        lda (bufl),y
        sta inbuf,x
        jsr cout                ; (X and Y kept)
        inx
        bra @c
@x:     rts

; Erase the X characters typed since column rh_col, wrapped onto the
; rows below it as COUT wraps them: the cursor goes back to where the
; line started (to the window's top row when that scrolled away); X = 0.
; Emulation mode, A8 X8. A, Y clobbered.
rh_erase:
        stz rh_t                ; rh_t: the rows it wrapped onto
        lda wndwdth             ; room on its first row
        sec
        sbc rh_col
        sta rh_r
        txa
        sec
        sbc rh_r
        bcc @rows               ; it fits there
@w:     inc rh_t                ; then a row per wndwdth more
        sec
        sbc wndwdth
        bcs @w
@rows:  lda cv
        sta rh_r                ; rh_r: the last row to clear
        sec
        sbc rh_t
        bcc @top
        cmp wndtop
        bcs @at
@top:   stz rh_col              ; (the prompt has scrolled away)
        lda wndtop
@at:    pha                     ; the row it starts on
        sta cv
        lda rh_col
        sta ch
@clr:   jsr bascalc
        jsr clreol
        lda cv
        cmp rh_r
        bcs @end
        inc cv
        stz ch
        bra @clr
@end:   pla
        sta cv
        jsr bascalc
        lda rh_col
        sta ch
        ldx #$00
        rts

; bufl, bufh = the ring's slot A lines back from rh_head (1: the newest;
; 0: the one the next line goes in).
; Emulation mode, A8 X8. A clobbered.
rh_ptr: sta rh_t2
        lda rh_head
        sec
        sbc rh_t2
        bcs @p
        adc #RH_N               ; (carry clear)
@p:     clc
        adc #>rh_ring
        sta bufh
        lda #<rh_ring
        sta bufl
        rts

; Return: keep inbuf's X characters as the newest line, unless they are
; blank or the newest already. X kept.
; Emulation mode, A8 X8. A, Y clobbered.
rh_keep:
        stx rh_r
        ldy #$00
@b:     cpy rh_r                ; blank (spaces or nothing)?
        beq @x
        lda inbuf,y
        iny
        cmp #$A0
        beq @b
        lda rh_count            ; the newest again?
        beq @put
        lda #1
        jsr rh_ptr
        lda (bufl)
        cmp rh_r
        bne @put
        ldy #$00
@s:     cpy rh_r
        beq @x
        lda inbuf,y
        iny
        cmp (bufl),y
        beq @s
@put:   lda #0
        jsr rh_ptr
        lda rh_r
        sta (bufl)
        ldy #$00
@c:     cpy rh_r
        beq @adv
        lda inbuf,y
        iny
        sta (bufl),y
        bra @c
@adv:   ldy rh_head
        iny
        cpy #RH_N
        bcc @h
        ldy #$00
@h:     sty rh_head
        lda rh_count
        cmp #RH_N
        bcs @x
        inc rh_count
@x:     ldx rh_r
        rts

; The banner's last line (palimpsest.s; the 128 KB build has its own).
msg_hint:
        .byte 13,"monitor() GOES TO THE * MONITOR",13,0
        .assert * <= $FFFB2F, "the bridge runs into the Apple II entry points"
