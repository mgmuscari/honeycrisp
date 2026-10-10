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
        jmp getln1              ; none: plain GETLN
@hook:  lda rdvbl
        and #$80
        sta br_vbl
        lda #<br_attkey
        sta kswl
        lda #>br_attkey
        sta kswh
        jsr getln1
        pha
        jsr setkbd              ; (KEYIN again, for every other reader)
        pla
        rts
; KSW meanwhile: a queued key (the agent's), taken, then kept only if
; the card isn't KILLED (mailbox #72: then the queue goes, so no queued
; key is taken after the KILL); a key on the keyboard, KEYIN's; until
; then, the card.
br_attkey:
        sta kya                 ; (the character under the cursor: KEYIN's)
@w:     lda kqhead              ; a key typed ahead?
        cmp kqtail
        beq @kb
        phx                     ; (X: GETLN's count)
        tax
        lda kqbuf,x
        sta kyx
        txa
        inc a
        and #$0F
        sta kqhead
        plx
        jsr br_killed
        bcs @w                  ; (KILLED: it went with the rest)
        ldy ch                  ; KEYIN's end
        lda kya
        sta (basl),y
        lda kyx
        ora #$80
        rts
@kb:    lda kbd                 ; on the keyboard?
        bmi @key
        lda rdvbl               ; once a frame: as VBL starts
        and #$80
        cmp br_vbl
        beq @w
        sta br_vbl
        ora #$00
        bpl @w
        lda $C02D               ; the card in slot 4, selected for the look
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
@key:   lda kya
        jmp keyin

; Carry set when slot 4's Pythia is KILLED (STATUS b0); then the queue
; of typed-ahead keys is emptied (mailbox #72).
; Emulation mode. A clobbered; X, Y kept.
br_killed:
        lda $C02D
        pha
        ora #$10
        sta $C02D
        lda $C0C0
        lsr a
        pla
        sta $C02D               ; (carry kept)
        bcc @x
        lda kqtail
        sta kqhead
@x:     rts

; Palimpsest's ramsize leaves the count of RAM banks in cnt.
br_banks:
        jsr ramsize
        lda cnt
        rts

; The banner's last line (palimpsest.s; the 128 KB build has its own).
msg_hint:
        .byte 13,"monitor() GOES TO THE * MONITOR",13,0
