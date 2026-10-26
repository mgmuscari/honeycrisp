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
BR_RDBLK = br_rdblk & $FFFF
BR_PDOFF = br_pdoff & $FFFF
BR_RDKEYT = br_rdkeyt & $FFFF
BR_WRBLK = br_wrblk & $FFFF
BR_CLOCK = br_clock & $FFFF
BR_WPCHK = br_wpchk & $FFFF
BR_RDTRK = br_rdtrk & $FFFF
BR_SPCALL = br_spcall & $FFFF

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
        brl br_go
br_rdkey:
        php
        rep #$30
        sta f:br_a
        lda #$0002
        brl br_go
br_getln:
        php
        rep #$30
        sta f:br_a
        lda #$0004
        brl br_go
br_ramsize:                     ; returns A = the number of RAM banks
        php
        rep #$30
        sta f:br_a
        lda #$0006
        brl br_go
br_getlnp:                      ; GETLN at the REPL's prompt (br_atline)
        php
        rep #$30
        sta f:br_a
        lda #$0008
        brl br_go
br_rdblk:                       ; ProDOS block A into PD_BUF: A = 0, or the
        php                     ; ProDOS error (rdblk, T6a U5)
        rep #$30
        sta f:br_a
        lda #$000A
        bra br_go
br_pdoff:                       ; the drive's motor off (pd_off)
        php
        rep #$30
        sta f:br_a
        lda #$000C
        bra br_go
br_rdkeyt:                      ; RDKEY with the voices ticking (br_tickkey,
        php                     ; T6b U6a: repl.s's overlong line's drain)
        rep #$30
        sta f:br_a
        lda #$000E
        bra br_go
br_wrblk:                       ; PD_BUF to ProDOS block A: A = 0, or the
        php                     ; ProDOS error (wrblk, T7b U6)
        rep #$30
        sta f:br_a
        lda #$0010
        bra br_go
br_clock:                       ; the clock's seconds since 1904 into
        php                     ; pd_clk (4 bytes: br_clk, T7b U7b)
        rep #$30
        sta f:br_a
        lda #$0012
        bra br_go
br_wpchk:                       ; slot 6 drive 1 write-protected? A = 0, or
        php                     ; $2B, or rdblk's (wpchk: nothing written,
        rep #$30                ; T7b U8c, #56)
        sta f:br_a
        lda #$0014
        bra br_go
br_spcall:                      ; the SCSI card's SmartPort call sp_cmd with
        php                     ; sp_pl (scsi U8): A = 0, or its error;
        rep #$30                ; sp_cmd $FF finds the card (sp_slot)
        sta f:br_a
        lda #$0018
        bra br_go
br_rdtrk:                       ; block A's track into the track buffer:
        php                     ; A = 0, PD_BUSY, or rdblk's errors (rdtrk,
        rep #$30                ; trackread)
        sta f:br_a
        lda #$0016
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
br_tab: .word cout, rdkey, getln1, br_banks, br_atline, rdblk, pd_off, br_rdkt, wrblk, br_clk, wpchk, rdtrk, spcall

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
        jsr br_ticker           ; none: GETLN, with the history, the voices
        jsr getlnh              ; ticking while it waits (T6b U6a, #40)
        pha
        jsr setkbd
        pla
        rts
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
        jsr br_tick             ; (the voices: T6b U6a)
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

; KSW for the prompt without a card, and for the overlong line's drain:
; KEYIN once a key waits; until then the voices tick (T6b U6a, mailbox #40:
; a note() typed at >>> plays to its deadline, and none sticks).
br_ticker:
        lda #<br_tickkey
        sta kswl
        lda #>br_tickkey
        sta kswh
        lda #$01                ; (KEYIN's dropped key waits here again)
        sta kq_rewait
        rts
br_tickkey:
        sta kya
@w:     lda kqhead
        cmp kqtail
        bne @key
        lda kbd
        bmi @key
        jsr br_tick
        bra @w
@key:   lda kya
        jmp keyin
; The frame routine (iigs.s ig_frame), from emulation mode: native for it,
; then back. It keeps every register, and touches no direct page.
br_tick:
        clc
        xce
        rep #$30
        .a16
        .i16
        jsl ig_frame_l
        sep #$30
        .a8
        .i8
        sec
        xce
        rts
; RDKEY with br_tickkey in KSW.
br_rdkt:
        jsr br_ticker
        jsr rdkey
        pha
        jsr setkbd
        pla
        rts

; Palimpsest's rtc_seconds leaves the clock's seconds in num (T7b U7b:
; ProDOS dates, pdwrite.s pw_stamp).
br_clk: jsr rtc_seconds
        ldx #$03
@c:     lda num,x
        sta pd_clk,x
        dex
        bpl @c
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

; ---- ProDOS blocks from the 5.25" drive (T6a U5) ---------------------------
; rdblk: the ProDOS block br_a from slot 6 drive 1 into PD_BUF (bank 0):
; the motor on (if it was off: a spin-up wait), a seek, the block's two
; sectors (ProDOS's skew: block k of a track is physical sectors 4k and
; 4k+2, or 4(k-4)+1 and 4(k-4)+3 from k = 4). A = 0, or ProDOS's error:
; $27 (I/O: the block unread after PD_TRIES checksums, PD_FIELDS address
; fields, or PD_RECALS wrong tracks: one budget for both its sectors),
; $28 (no disk: no address field within the search's budget) or $2D (a
; block past the disk). The motor stays on for the next block;
; pd_off, the one way it goes off, is the caller's to call when it is
; done, and repl.s ts_clear_native's when an error leaves a read (#5.2:
; the motor-detect slowdown would hold the CPU at 1 MHz). The IWM's
; motor-off timer is off meanwhile, so off is at once.
; Palimpsest's readsec is untouched (the slot 6 boot's, a loop that never
; returns): this shares its data-field search (find_data), its inverse
; GCR table (gcr_inv) and its recal, and has its own bounded address
; search. Interrupts are masked throughout, here as everywhere in
; Threadsnake (palimpsest.s reset; its native IRQ vector is the BRK
; path): KILL and Ctrl-C are polled (vm_poll), and prodos.s polls before
; each block and at each PD_BUSY: a read is back after each sector, each
; seek and every PD_FYIELD address fields, so a stop waits a seek or a
; quarter revolution, well inside the card's 0.25 s reset (a block is a
; seek and up to a revolution per sector: polled only between sectors,
; some KILLs met the reset first). The budget
; is RWTS's patience (#23: worn real disks), and Ctrl-C between blocks
; makes it cheap. Its worst case: two recals and seeks, and PD_FIELDS
; address fields (15 revolutions, 3 s). Measured: open() on a disk whose
; first block is all bad checksums takes 246 frames, a good disk's open()
; of two blocks 73, so the failing block about 3 s; a head on the wrong
; track (one recal and its seeks) adds about 70 frames (U11b). The
; 1 s "two recals" this said before U11b was never measured. Each wait
; for a byte (the nibble loops, find_data's) trusts a spinning drive to
; keep latching them, as RWTS does.
; Emulation mode, A8 X8, D = 0, DBR = 0.
PD_BUF   = $6C00            ; the block (512 bytes)
pd_aux   = $6B00            ; the 86 two-bit groups of a sector
pd_ht    = $6A10            ; the head's half track ($FF: not known)
pd_tgt   = $6A11            ; the half track wanted
pd_want  = $6A12            ; the physical sector wanted
pd_try   = $6A13            ; checksums left for it
pd_blo   = $6A14            ; the block (low, high)
pd_bhi   = $6A15
pd_trk   = $6A16            ; the address field's track and sector
pd_sec   = $6A17
pd_half  = $6A18            ; which half of the block (0, 1)
pd_err   = $6A19
pd_on    = $6A1A            ; PD_ON: the motor is on (rdblk); else off
PD_ON    = $A5
pd_fld   = $6A1B            ; address fields left for the block
pd_rc    = $6A1C            ; the block's recals so far
pd_rcs   = $6A1E            ; a recal's half-track steps still to take (0:
pd_rph   = $6A1F            ; none under way), and its phase (U11d)
pd_res   = $6A20            ; nonzero: rdblk's next call goes on with the
                            ; block it returned PD_BUSY from
pd_wr    = $6A22            ; the block under way: 0 read (rdblk), 1 written
                            ; (wrblk); a continuation (pd_res) is for the
pd_lbl   = $6A23            ; same direction and the same block (pd_lbl,
pd_lbh   = $6A24            ; pd_lbh: the last call's), T7b U6
pd_vol   = $6A25            ; pd_addr: the address field's volume
pd_wck   = $6A26            ; wrblk: the half's checksum nibble,
pd_wt    = $6A27            ; and the nibbling's running value
pd_wpt   = $6A28            ; nonzero: this block has had a store (prodos.s
                            ; pd_wblk polls KILL and Ctrl-C only before one)
pd_clk   = $6A2C            ; br_clk: the clock's seconds (4 bytes)
pd_tf    = $6A30            ; nonzero: the read under way is rdtrk's, a
                            ; track's fill into the track buffer (track.s)
pd_mt    = $6A31            ; the spin-up still owed, in 100 us units (16
                            ; bits): set as the motor goes on, paid by every
                            ; wait after (track.s tf_ms), the seek's steps
                            ; included, the rest waited before the first
                            ; address search (trackread: was 8 x wait($40)
                            ; before the seek, U11d)
pd_ack   = $6A29            ; pd_addr, for a write: the address field's
pd_ep    = $6A2A            ; checksum, and the two nibbles after it (DE AA)
pd_wn    = $6EAA            ; wrblk: the half's 86 two-bit groups, as nibbles
                            ; (ending at a page's end: pd_wdat's loop)
pd_wm    = $6F00            ; and its 256 six-bit values, as nibbles
PD_MT    = 6222             ; (8 x wait($40), the spin-up U11d waited:
                            ; 659,456 cycles at 1 MHz, in tf_ms's units of
                            ; 106)
PD_BUSY  = $01              ; rdblk: more to do (a recal's steps, or the
                            ; block's second sector); prodos.s polls (KILL,
                            ; Ctrl-C) and calls again (no ProDOS error is $01)
PD_RSTEP = 4                ; steps between polls: 4 x 40 ms
pd_hok   = $6A1D            ; PD_ON: pd_ht has been proven since boot (an
                            ; address field read, or a recal): repl.s
                            ; ts_init clears it (U11c)
PD_TRIES = 16               ; (bad checksums, the block's: RWTS's patience)
PD_FIELDS = 240             ; (15 revolutions' worth: the block's)
PD_FYIELD = 4               ; a read's address fields between polls (a
                            ; quarter revolution, 3 frames)
        .assert (PD_FYIELD & (PD_FYIELD - 1)) = 0 && PD_FIELDS % PD_FYIELD = 0, "PD_FYIELD: a power of two"
PD_RECALS = 2               ; (wrong tracks found again, the block's)
PD_STOPS = 5                ; a running motor's stop: 5 waits of 0.33 s
                            ; (its timer's second, and half again)
PD_POLLS = 140              ; the address search's budget: 140 * 256 polls
                            ; of the data register (two revolutions and more)
        .assert rh_ag + 2 <= pd_ht && pd_ep + 2 <= pd_clk && pd_clk + 4 <= pd_tf && pd_tf < pd_mt && pd_mt + 2 <= pd_aux && pd_aux + 86 <= PD_BUF, "the disk's state in bank 0"
        .assert PD_BUF + 512 <= pd_wn && pd_wn + 86 = pd_wm && (pd_wm & $FF) = 0 && pd_wm + 256 <= $7000, "wrblk's nibbles in bank 0"
; ---------------------------------------------------------------------
; The Apple II SCSI Card's hard disks (scsi U8; design scsi-hard-disk.md,
; mailbox #2, #7): Threadsnake calls the card's own SmartPort entry,
; $Cn00 + ($CnFF) + 3, as ProDOS 8 and GS/OS's generated driver do, so
; Palimpsest holds no SCSI code. The card is found by its ID bytes
; ($Cn01/03/05/07 = $20/$00/$03/$00, SmartPort; $CnFB bit 1: SCSI).
; Around every call: interrupts off, the card's slot selected in $C02D
; for the call alone, and the card's footprint in bank 0 (zero page
; $19-$1C, $46-$47, $F6-$FD and $07F8: verifier #10) saved and put back
; (the lead's rule, U8): Palimpsest's own values there survive. Then
; $CFFF, so the card's $C800 window is given back.
sp_slot  = $6A40            ; the card's slot; 0: not looked for; $FF: none
sp_cmd   = $6A41            ; the call: $00 STATUS, $01 READ BLOCK,
                            ; $02 WRITE BLOCK; $FF: find the card
sp_pl    = $6A42            ; its parameter list (count, unit, a buffer's
                            ; address, then a block (3) or status code (1))
sp_tr    = $6A49            ; JSR entry / .byte cmd / .word sp_pl / RTS
sp_st    = $6A50            ; STATUS's list (8 bytes)
sp_zp    = $6A58            ; the footprint while the card runs (15 bytes)
sp_res   = $6A67            ; the call's result
        .assert pd_mt + 2 <= sp_slot && sp_pl + 7 <= sp_tr && sp_tr + 7 <= sp_st && sp_st + 8 <= sp_zp && sp_zp + 15 <= sp_res && sp_res < (vt_seen & $FFFF) && (vt_t2 & $FFFF) + 2 <= pd_aux, "the SCSI call's state, and prodos.s's vt_seen, in bank 0"
sc_bits: .byte $00, $02, $04, $08, $10, $20, $40, $80
; Emulation mode, A8 X8, D = 0, DBR = 0. A = 0, or the card's error.
spcall: php
        sei
sc_enter:                       ; (tests: the footprint as Palimpsest left it)
        ldx #$00
@sv1:   lda $19,x
        sta sp_zp,x
        inx
        cpx #$04
        bne @sv1
        lda $46
        sta sp_zp+4
        lda $47
        sta sp_zp+5
        ldx #$00
@sv2:   lda $F6,x
        sta sp_zp+6,x
        inx
        cpx #$08
        bne @sv2
        lda $07F8
        sta sp_zp+14
        lda $C02D
        pha
        lda sp_cmd
        cmp #$FF
        bne @call
        ldx #$07                ; find the card: slot 7 down to 1
@slot:  pla
        pha
        ora sc_bits,x
        sta $C02D
        txa
        ora #$C0
        sta $F7
        stz $F6
        ldy #$01
        lda ($F6),y
        cmp #$20
        bne @no
        ldy #$03
        lda ($F6),y
        bne @no
        ldy #$05
        lda ($F6),y
        cmp #$03
        bne @no
        ldy #$07
        lda ($F6),y
        bne @no
        ldy #$FB
        lda ($F6),y
        and #$02
        bne @found
@no:    dex
        bne @slot
        ldx #$FF                ; (none)
@found: stx sp_slot
        lda #$00
        bra @done
@call:  ldx sp_slot
        pla
        pha
        ora sc_bits,x
        sta $C02D
        txa                     ; the entry: $Cn00 + ($CnFF) + 3
        ora #$C0
        sta $F7
        sta sp_tr+2
        stz $F6
        ldy #$FF
        lda ($F6),y
        clc
        adc #$03
        sta sp_tr+1
        lda #$20                ; JSR
        sta sp_tr
        lda sp_cmd
        sta sp_tr+3
        lda #<sp_pl
        sta sp_tr+4
        lda #>sp_pl
        sta sp_tr+5
        lda #$60                ; RTS
        sta sp_tr+6
        jsr sp_tr
        bcs @done               ; (carry: A the error)
        lda #$00
@done:  sta sp_res
        lda $CFFF               ; (the card's $C800 window given back)
        pla
        sta $C02D
        ldx #$00
@rs1:   lda sp_zp,x
        sta $19,x
        inx
        cpx #$04
        bne @rs1
        lda sp_zp+4
        sta $46
        lda sp_zp+5
        sta $47
        ldx #$00
@rs2:   lda sp_zp+6,x
        sta $F6,x
        inx
        cpx #$08
        bne @rs2
        lda sp_zp+14
        sta $07F8
sc_leave:                       ; (tests: the footprint as it goes back)
        lda sp_res
        plp
        rts

rdblk:  php
        sei
        lda #$00                ; (a read)
        bra pd_rd
; rdtrk (trackread): rdblk's way to block br_a's track (the motor, the
; seek, the recal, the address search, their busy returns), where each
; address field of the track whose sector the track buffer lacks has its
; data field taken there (track.s tf_take), until all 16 are in or
; TF_FIELDS fields have passed. Busy at least every TF_YIELD fields.
; A = 0 (the caller looks at tc_ok), or rdblk's errors.
rdtrk:  php
        sei
        lda #$01
pd_rd:  cmp pd_tf               ; (a fill and a block read: never one
        beq @k                  ; another's continuation)
        sta pd_tf
        stz pd_res
@k:     lda #$00
        bra pd_go
; wrblk (T7b U6): PD_BUF to block br_a of slot 6 drive 1, rdblk's way
; (the same motor, seek, recal and address search, and the same budgets
; and busy returns), each sector's data field written instead of read:
; its 256 bytes nibbled first, then, at its own address field, the
; checksum and DE AA checked and the EB read, and the field written in
; one session (pd_wdat). Write-protect is read in the status before the
; seek, and again before the first store: $2B, nothing written. The
; block's second sector follows its first in the same call (no busy
; between: KILL and Ctrl-C never land inside a block's writes, unless a
; recal is needed between them, which pd_wpt tells prodos.s). A = 0, or
; rdblk's errors, or $2B. The caller reads the block back (prodos.s
; pd_wblk).
wrblk:  php
        sei
        stz pd_tf
        lda #$01
        bra pd_go
; wpchk (T7b U8c, #56): rdblk's way to the drive (the motor, the spin-up
; and its busy returns), then only the write-protect status: A = 0, or
; $2B. No seek, no store.
wpchk:  php
        sei
        stz pd_tf
        lda #$02
pd_go:  cmp pd_wr               ; a continuation is for the same direction
        beq @dir                ; and block only
        sta pd_wr
        stz pd_res
@dir:   lda br_a
        cmp pd_lbl
        bne @blk
        lda br_a+1
        cmp pd_lbh
        beq @same
@blk:   stz pd_res
        lda br_a
        sta pd_lbl
        lda br_a+1
        sta pd_lbh
@same:  lda pd_res              ; (a fresh block: no store yet)
        bne @cont
        stz pd_wpt
@cont:  stz $C031               ; (slot 6's phases are the Disk II's, not a
                                ; 3.5" drive's commands: T7a U1, #3, #5)
        lda pd_ht               ; (a head between tracks, or past track
        cmp #69                 ; 34, is no place to seek from: not known,
        bcs @unk                ; U11c, #46)
        lsr a
        bcc @known
@unk:   lda #$FF
        sta pd_ht
@known: lda br_a
        sta pd_blo
        lda br_a+1
        sta pd_bhi
        ldx #$60
        lda pd_on
        cmp #PD_ON
        beq @on
        lda $C08D,x             ; the status first (Q6H, Q7L): with the
        lda $C08E,x             ; motor running, the mode write below is
        and #$20                ; a data write onto the track under the
        beq @mode               ; head (U11b, #38, #39)
        lda $C088,x             ; so off first (a program's poke, the
        lda #PD_STOPS           ; timer's second), and wait until the
        sta pd_try              ; status says so
@stop:  lda #$FF                ; (wait: X, Y gone)
        jsr wait
        ldx #$60
        lda $C08E,x
        and #$20
        beq @mode
        dec pd_try
        bne @stop
        lda #$27                ; (it never stops: EIO, nothing written)
        brl @out
@mode:  lda $C08D,x             ; IWM mode: the motor-off timer off (Q6H,
        lda #$04                ; Q7H, a write with the motor off)
        sta $C08F,x
        lda $C08E,x             ; (Q7L: the status, the mode confirmed)
        and #$3F
        cmp #$04
        beq @mok
        lda $C08C,x
        lda #$27
        brl @out
@mok:   lda $C08C,x             ; (Q6L)
        lda $C08A,x             ; drive 1
        lda $C089,x             ; motor on
        lda #PD_ON
        sta pd_on
        lda #<PD_MT             ; spin up: PD_MT units owed (U11d's wait,
        sta pd_mt               ; paid by the seek's steps too)
        lda #>PD_MT
        sta pd_mt+1
@on:    lda $C08E,x             ; read mode
        lda pd_wr               ; (a read seeks first: pd_sector waits
        beq @spun               ; what is still owed after)
        lda pd_mt               ; (a write, wpchk: the spin-up first, a
        ora pd_mt+1             ; piece a call, then back for KILL and
        beq @spun               ; Ctrl-C)
        jsr tf_spin
        lda #PD_BUSY
        brl @out
@spun:
        lda pd_bhi              ; a block past a 5.25" disk (280)
        cmp #>280
        bcc @in
        bne @past
        lda pd_blo
        cmp #<280
        bcc @in
@past:  lda #$2D
        brl @out
@in:    lda pd_wr               ; a write: the disk protected? (before the
        bne @wp                 ; seek: nothing moves for a refusal)
        brl @trk
@wp:
        ldx #$60
        lda $C08D,x             ; Q6H, Q7L: the status, bit 7 the sense
        lda $C08E,x
        pha
        lda $C08C,x             ; (Q6L: read mode again)
        pla
        bmi @prot
        lda pd_wr               ; (wpchk: that was all)
        cmp #$02
        bne @trk
        lda #$00
        brl @out
@prot:  lda #$2B
        brl @out
@trk:   lda pd_blo              ; the track: block / 8, as a half track
        lsr pd_bhi
        ror a
        lsr a
        lsr a
        asl a
        sta pd_tgt
        lda #<PD_BUF
        sta bufl
        lda pd_res              ; back for more of the block (U11d): its
        beq @fresh              ; half and its budgets as they were
        stz pd_res
        lda pd_half
        clc
        adc #>PD_BUF
        sta bufh
        bra @half
@fresh: stz pd_half
        stz pd_rc
        lda #TF_FIELDS          ; (a fill's budget: track.s)
        sta tf_n
        stz tf_since
        lda #PD_TRIES
        sta pd_try
        lda #PD_FIELDS
        sta pd_fld
        lda #>PD_BUF
        sta bufh
@half:  lda pd_blo              ; the physical sector: k = block & 7
        and #$07
        asl a                   ; 4k (k < 4) / 4(k - 4) + 1
        asl a
        cmp #$10
        bcc @lo
        sbc #$0F
@lo:    ldx pd_half             ; the second half: + 2
        beq @w
        clc
        adc #$02
@w:     sta pd_want
        lda pd_wr               ; (a write: the half nibbled first)
        beq @find
        jsr pd_pren
@find:  jsr pd_sector
        bcc @sok
        cmp #PD_BUSY            ; (a recal's steps so far: back for more)
        bne @out
        sta pd_res
        bra @out
@sok:   lda pd_tf               ; (a fill: done)
        bne @whole
        inc bufh
        inc pd_half
        lda pd_half
        cmp #2
        bcs @whole
        lda pd_wr               ; (a write: its second sector at once)
        bne @half
        lda #PD_BUSY            ; one sector in: back for the other, so
        sta pd_res              ; KILL and Ctrl-C get in between (a
        bra @out                ; block is longer than the card's 0.25 s)
@whole: lda #$00
@out:   plp
        rts

; The motor off, at once, and the IWM's mode back (the one way off).
pd_off: lda pd_on
        cmp #PD_ON
        bne @x
        ldx #$60
        lda $C088,x
        lda $C08D,x
        lda #$00
        sta $C08F,x
        lda $C08E,x
        lda $C08C,x
        stz pd_on
        stz pd_rcs              ; (a recal cut short: begun again, and a
        stz pd_res              ; block left half read: read again)
        stz pd_mt
        stz pd_mt+1
@x:     rts

; Sector pd_want of track pd_tgt into (bufl): carry clear; carry set, A =
; the error, when it can't.
; A VBL the Mega II latched, counted in the frame clock's fr_n (iigs.s
; fr_latch's way, from emulation mode): a read's address fields come
; about every 12.5 ms, under a frame, so none is missed (accelerators
; U11). Emulation mode, A8. A clobbered.
pd_vbl: lda f:$00C046
        and #$08
        beq @x
        sta f:$00C047
        lda f:fr_n
        inc a
        sta f:fr_n
        bne @x
        lda f:fr_n+1
        inc a
        sta f:fr_n+1
@x:     rts
pd_sector:
@seek:  lda pd_ht               ; where the head is, if known
        cmp #$FF
        bne @known
        jsr pd_recal            ; (to track 0, a few steps a call)
        bcc @rdone
        lda #PD_BUSY
        rts
@rdone: stz pd_ht              ; (at track 0: back once more, for KILL and
        lda #PD_ON              ; Ctrl-C, before the seek and the sector)
        sta pd_hok
        lda #PD_BUSY
        sec
        rts
@known: lda pd_ht               ; (where it was: a read that moved the head
        pha                     ; goes back for KILL and Ctrl-C after the
        jsr tf_seek             ; seek, before the search; a seek longer
        pla                     ; than a piece, any direction, after each
        cmp pd_ht               ; piece: track.s)
        beq @still
        lda pd_ht
        cmp pd_tgt
        bne @busy
        lda pd_wr
        bne @try
@busy:  lda #PD_BUSY
        sec
        rts
@still: lda pd_mt               ; (there: the spin-up still owed, a piece
        ora pd_mt+1             ; a call, before the search)
        beq @try
        jsr tf_spin
        bra @busy
@try:   jsr pd_vbl          ; (a field's search: the frame clock counts, U11)
        jsr pd_addr
        bcc @addr
        lda pd_hok              ; no address field: no disk, or a head
        cmp #PD_ON              ; left between tracks by a pd_ht not proven
        beq @none               ; since boot (on a real drive): one recal
        lda pd_rc               ; first, from the block's budget (U11c,
        cmp #PD_RECALS          ; #42, #43). Once proven, no disk is $28 at
        bcs @none               ; once, as before.
        inc pd_rc
        lda #$FF
        sta pd_ht
        bra @seek
@none:  lda #$28                ; (no disk)
        sec
        rts
@addr:  lda #PD_ON              ; (the head's place proven)
        sta pd_hok
        lda pd_trk              ; on the wrong track: find it again,
        asl a                   ; PD_RECALS times
        cmp pd_tgt
        beq @trk
        lda pd_rc
        cmp #PD_RECALS
        bcc @again
        jmp @io
@again: inc pd_rc
        lda #$FF
        sta pd_ht
        brl @seek
@trk:   lda pd_tf               ; a fill: any sector the buffer lacks
        beq @one                ; (track.s)
        jsr tf_take
        bcc @tfx                ; (done)
        cmp #PD_BUSY
        beq @tfx
        jmp @try
@tfx:   rts
@one:   lda pd_sec
        cmp pd_want
        beq @hit
@nxt:   dec pd_fld              ; (a sector that never comes: bounded)
        beq @io
        lda pd_wr               ; a read: back every PD_FYIELD fields for
        bne @try                ; KILL and Ctrl-C (a revolution's search
        lda pd_fld              ; is 12 frames, the card's reset 15), the
        and #PD_FYIELD-1        ; budgets kept (pd_res)
        bne @try
        lda #PD_BUSY
        sec
        rts
@hit:   lda pd_wr               ; a write (wrblk): this field's data field
        beq @rd                 ; written (T7b U6)
        jsr pd_wdat
        bcc @wok
        cmp #$2B                ; (write-protected: nothing written)
        bne @nxt                ; (not this field: its checksum or DE AA)
        rts
@wok:   rts
@rd:    jsr find_data           ; (palimpsest.s: within a few nibbles)
        bcs @bad
        ldy #$00                ; 86 two-bit groups, then 256 six-bit
        tya                     ; values, then the checksum (readsec's)
@aux:   ldx iwmdata
        bpl @aux
        eor gcr_inv,x
        sta pd_aux,y
        iny
        cpy #86
        bne @aux
        ldy #$00
@main:  ldx iwmdata
        bpl @main
        eor gcr_inv,x
        sta (bufl),y
        iny
        bne @main
@ck:    ldx iwmdata
        bpl @ck
        eor gcr_inv,x
        bne @bad
        ldx #$00                ; the two-bit groups merged back in
@merge: lda (bufl),y
        lsr pd_aux,x
        rol a
        lsr pd_aux,x
        rol a
        sta (bufl),y
        inx
        cpx #86
        bne @next
        ldx #$00
@next:  iny
        bne @merge
        clc
        rts
@bad:   dec pd_try
        beq @io
        jmp @try
@io:    lda #$27
        sec
        rts

; To track 0: Palimpsest's recal (80 half-track steps, 40 ms each), but
; PD_RSTEP steps at a time, so KILL and Ctrl-C get in (U11d, lead #47:
; a whole recal is 3 s). Carry clear when done; carry set when steps are
; left (pd_rcs), for the next call. pd_off ends one cut short.
pd_recal:
        lda pd_rcs
        bne @go
        lda #80
        sta pd_rcs
        lda #$03
        sta pd_rph
@go:    lda #PD_RSTEP           ; (the steps this call, on the stack)
        pha
@step:  lda pd_rph
        asl a
        ora #$60
        tax
        lda $C081,x             ; phase on
        lda #195                ; (wait($20)'s 41,216 cycles, as 2 x 195
        jsr tf_ms               ; units of 106: the spin-up's debt paid
        lda #195                ; too, track.s)
        jsr tf_ms
        lda pd_rph
        asl a
        ora #$60
        tax
        lda $C080,x             ; phase off
        lda pd_rph
        dec a
        and #$03
        sta pd_rph
        dec pd_rcs
        beq @done
        pla
        dec a
        pha
        bne @step
        pla
        ldx #$60
        sec
        rts
@done:  pla
        ldx #$60
        clc
        rts

; The next address field: carry clear, its track and sector in pd_trk,
; pd_sec; carry set when none comes within PD_POLLS * 256 looks at the
; data register (no disk). Each nibble is 32 cycles at 1 MHz: the loops
; stay short.
pd_addr:
        ldx #$00
        ldy #PD_POLLS
@d5:    dex
        bne @r
        dey
        beq @none
@r:     lda iwmdata
        bpl @d5
@isd5:  cmp #$D5
        bne @d5
@aa:    lda iwmdata
        bpl @aa
        cmp #$AA
        bne @isd5
@t96:   lda iwmdata
        bpl @t96
        cmp #$96
        bne @isd5
        jsr pd_44               ; the volume, the track, the sector
        sta pd_vol
        jsr pd_44
        sta pd_trk
        jsr pd_44
        sta pd_sec
        lda pd_wr               ; a write: the checksum and DE AA now, as
        beq @x                  ; they pass (pd_wdat checks them)
        jsr pd_44
        sta pd_ack
@e1:    lda iwmdata
        bpl @e1
        sta pd_ep
@e2:    lda iwmdata
        bpl @e2
        sta pd_ep+1
@x:     clc
        rts
@none:  sec
        rts
; A = the next 4-and-4 byte.
pd_44:
@a:     lda iwmdata
        bpl @a
        sec
        rol a
        sta tmp
@b:     lda iwmdata
        bpl @b
        and tmp
        rts

;  ---- writing (T7b U6) ---------------------------------------------------
; The half at (bufl) nibbled for its data field (encode_62, src/iwm.rs):
; pd_wn = the 86 two-bit groups, pd_wm = the 256 six-bit values, each as
; its disk nibble XOR the one before (gcr_tab, read long from bank $FF:
; slot space is never read through bank 0 here), pd_wck the last.
; pd_aux is scratch.
pd_pren:
        ldx #85
@z:     stz pd_aux,x
        dex
        bpl @z
        ldy #$FF                ; down from the last byte, so each group's
        ldx #83                 ; first byte ends in its low two bits
@p:     lda (bufl),y            ; (255 = 2 x 86 + 83)
        lsr a                   ; (its bits 0, 1 swapped into the group)
        rol pd_aux,x
        lsr a
        rol pd_aux,x
        sta pd_wm,y
        dex
        bpl @k
        ldx #85
@k:     dey
        cpy #$FF
        bne @p
        stz pd_wt               ; the running value: 0
        ldy #$00
@g1:    lda pd_aux,y
        pha
        eor pd_wt
        tax
        lda f:gcr_tab,x
        sta pd_wn,y
        pla
        sta pd_wt
        iny
        cpy #86
        bne @g1
        ldy #$00
@g2:    lda pd_wm,y
        pha
        eor pd_wt
        tax
        lda f:gcr_tab,x
        sta pd_wm,y
        pla
        sta pd_wt
        iny
        bne @g2
        ldx pd_wt
        lda f:gcr_tab,x
        sta pd_wck
        rts

; At the address field of the sector wanted (pd_addr has read it, with
; its checksum and the DE AA after): those checked (carry set, A = 0:
; not this field, nothing written), a nibble of the gap after it read
; (the checks took about two nibbles' time: the gap's 6 FFs, from
; honeycrisp-disk or ProDOS's format, give room), then the data field written in
; one session, sync mode as rdblk leaves the IWM (no handshake): 6 syncs
; of 40 cycles (10-bit self-sync FFs), then D5 AA AD, the 343 nibbles,
; DE AA EB and a last FF at 32, the Disk II's 4 us cells at the motor's
; 1 MHz. The cycles are counted on each line, from one store to the
; next (the pin checks them in the IWM's write log). Write-protect is
; read in the status just before the first store: carry set, A = $2B,
; nothing written. Carry clear: written; read mode again.
; Emulation mode, A8 X8, D = 0, DBR = 0. X = $60 out; Y clobbered.
; Page-aligned: a taken branch that crosses a page costs a cycle in
; emulation mode, so each timed loop is asserted to sit in one page (the
; first build of U7b moved it, and the cadence pin caught store 96).
        .align 256
pd_wdat:
        lda pd_ack              ; the checksum
        eor pd_vol
        eor pd_trk
        eor pd_sec
        bne @no
        lda pd_ep
        cmp #$DE
        bne @no
        lda pd_ep+1
        cmp #$AA
        bne @no
@gap:   lda iwmdata             ; (the first sync goes in the gap after it)
        bpl @gap
        ldx #$60
        lda $C08D,x             ; Q6H, Q7L: the status
        lda $C08E,x
        bpl @go
        lda $C08C,x             ; (write-protected: Q6L, nothing written)
        lda #$2B
        sec
        rts
@no:    lda #$00
        sec
        rts
@go:    lda #$FF
        sta $C08F,x             ; Q7H: write mode, the first sync  [store]
        ora $C08C,x             ; 4  (Q6L; A stays $FF)
        ldy #5                  ; 2
        bra pd_wsy              ; 3
pd_wsy: jsr pd_d12              ; 12
        jsr pd_d12              ; 12
        nop                     ; 2
        sta $C08D,x             ; 5  a sync                       [40]
        ora $C08C,x             ; 4
        dey                     ; 2
        bne pd_wsy              ; 3 (2 out)
pd_wsye:
        jsr pd_d12              ; 12
        bit $00                 ; 3
        nop                     ; 2
        nop                     ; 2
        nop                     ; 2
        nop                     ; 2
        nop                     ; 2
        lda #$D5                ; 2
        sta $C08D,x             ; 5  D5                           [40]
        ora $C08C,x             ; 4
        jsr pd_d12              ; 12
        bit $00                 ; 3
        nop                     ; 2
        nop                     ; 2
        nop                     ; 2
        lda #$AA                ; 2
        sta $C08D,x             ; 5  AA                           [32]
        ora $C08C,x             ; 4
        jsr pd_d12              ; 12
        bit $00                 ; 3
        nop                     ; 2
        nop                     ; 2
        nop                     ; 2
        lda #$AD                ; 2
        sta $C08D,x             ; 5  AD                           [32]
        ora $C08C,x             ; 4
        jsr pd_d12              ; 12
        bit $00                 ; 3
        nop                     ; 2
        ldy #256-86             ; 2  (Y up to 0: no compare)
pd_wa:  lda pd_wn-(256-86),y    ; 4  (one page: no crossing)
        sta $C08D,x             ; 5  a two-bit group's            [32]
        ora $C08C,x             ; 4
        jsr pd_d12              ; 12
        nop                     ; 2
        iny                     ; 2
        bne pd_wa               ; 3 (2 out)
pd_wae:
        lda f:pd_wm             ; 5  (long: one cycle more)
        sta $C08D,x             ; 5  the first six-bit value's    [32]
        ora $C08C,x             ; 4
        iny                     ; 2
        jsr pd_d12              ; 12
        bit $00                 ; 3
        nop                     ; 2
pd_wml: lda pd_wm,y             ; 4
        sta $C08D,x             ; 5  a six-bit value's            [32]
        ora $C08C,x             ; 4
        jsr pd_d12              ; 12
        nop                     ; 2
        iny                     ; 2
        bne pd_wml              ; 3 (2 out)
pd_wme:
        lda f:pd_wck            ; 5 (long: one cycle more)
        sta $C08D,x             ; 5  the checksum                 [32]
        ora $C08C,x             ; 4
        jsr pd_d12              ; 12
        bit $00                 ; 3
        nop                     ; 2
        nop                     ; 2
        nop                     ; 2
        lda #$DE                ; 2
        sta $C08D,x             ; 5  DE                           [32]
        ora $C08C,x             ; 4
        jsr pd_d12              ; 12
        bit $00                 ; 3
        nop                     ; 2
        nop                     ; 2
        nop                     ; 2
        lda #$AA                ; 2
        sta $C08D,x             ; 5  AA                           [32]
        ora $C08C,x             ; 4
        jsr pd_d12              ; 12
        bit $00                 ; 3
        nop                     ; 2
        nop                     ; 2
        nop                     ; 2
        lda #$EB                ; 2
        sta $C08D,x             ; 5  EB                           [32]
        ora $C08C,x             ; 4
        jsr pd_d12              ; 12
        bit $00                 ; 3
        nop                     ; 2
        nop                     ; 2
        nop                     ; 2
        lda #$FF                ; 2
        sta $C08D,x             ; 5  FF: the EB shifted out whole  [32]
        ora $C08C,x
        lda $C08E,x             ; Q7L, Q6L: read mode
        lda $C08C,x
        lda #$01
        sta pd_wpt              ; (a store made: no poll until the block's end)
        clc
        rts
; 12 cycles: its jsr and rts.
pd_d12: rts
        .assert (pd_wsy & $FFFF00) = (pd_wsye & $FFFF00) && (pd_wa & $FFFF00) = (pd_wae & $FFFF00) && (pd_wml & $FFFF00) = (pd_wme & $FFFF00), "pd_wdat's timed loops each in one page"

; The banner's last line (palimpsest.s; the 128 KB build has its own).
msg_hint:
        .byte 13,"monitor() GOES TO THE * MONITOR",13,0
        .assert * <= $FFFB2F, "the bridge runs into the Apple II entry points"


; ---------------------------------------------------------------------
; The SCSI card's units, prodos.s's side (scsi U8). Native code, in the
; gap between the monitor's INIT and HOME entries (palimpsest.s): bank
; $FF's Threadsnake runs to $FF:C100, and the bridge to INIT's $FB2F.
; Reached by prodos.s's and pdwrite.s's jsr, in the same bank.
        .org $FFFB32
        .a16
        .i16
; ---------------------------------------------------------------------
; The SCSI card's hard disks (scsi U8): its SmartPort units 1-5 are units
; 3-7. Everything goes through bridge.s spcall, the card's own entry.

; Carry clear, A = how many SmartPort units the card has (its STATUS of
; unit 0), at most SC_UNITS ([INF]: a disk with more partitions shows the
; first SC_UNITS); carry set: no card (it's looked for once a reset:
; sp_slot).
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
sc_count:
        lda f:sp_slot
        and #$00FF
        bne @have
        M8
        lda #$FF
        sta f:sp_cmd
        M16
        jsl BR_SPCALL
        lda f:sp_slot
        and #$00FF
@have:  cmp #$00FF
        beq @no
        M8
        lda #$00                ; STATUS unit 0, code 0: the count
        sta f:sp_cmd
        lda #$03
        sta f:sp_pl
        lda #$00
        sta f:sp_pl+1
        sta f:sp_pl+4
        lda #<sp_st
        sta f:sp_pl+2
        lda #>sp_st
        sta f:sp_pl+3
        M16
        jsl BR_SPCALL
        and #$00FF
        bne @no
        lda f:sp_st
        and #$00FF
        cmp #SC_UNITS
        bcc @ok
        lda #SC_UNITS
@ok:    clc
        rts
@no:    sec
        rts

        .assert * <= $FFFBB3, "the SCSI helpers run into the ID bytes at $FBB3"

; (Past the ID bytes $FBB3, $FBBF and $FBC0, which Apple software reads to
; tell what machine it's on: they stay as main has them, reviewer #54.)
        .org $FFFBC1
; The card's partitions read into the table, once a reset (a hard disk
; isn't swapped): each unit the card has gets its name read (vt_read,
; through sc_rdblk), the rest are no volume. No card: none.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
sc_scan:
        lda f:vt_ent+16*SC_FIRST
        and #$00FF
        cmp #$00FF
        bne @x                  ; (read this reset)
        jsr sc_count
        bcc @n
        lda #$0000
@n:     pha                     ; (3,s: the card's units)
        lda #SC_FIRST
@u:     pha                     ; (1,s: the unit)
        sec
        sbc #SC_FIRST
        cmp 3,s
        bcs @none
        lda 1,s
        jsr sc_unit             ; (its size, then its name)
        bra @nx
@none:  lda 1,s
        jsr sc_none             ; (no size: vt_off)
        lda #$0000
        M8
        sta f:vt_ent,x
        M16
@nx:    pla
        inc a
        cmp #VT_UNITS
        bcc @u
        pla
@x:     rts

; Block A of hard-disk unit pd_unit into PD_BUF (the card's READ BLOCK):
; A = 0, or the card's error (ProDOS's numbers: $27, $28, $2D). A block
; past the partition: $2D, the card not called (sc_inpart, #2.4).
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
sc_rdblk:
        jsr sc_inpart
        bcs @x
        pha
        M8
        lda #$01
        sta f:sp_cmd
        lda #$03
        sta f:sp_pl
        lda f:pd_unit
        sec
        sbc #SC_FIRST-1         ; (unit 3 is the card's unit 1)
        sta f:sp_pl+1
        lda #<PD_BUF
        sta f:sp_pl+2
        lda #>PD_BUF
        sta f:sp_pl+3
        lda 1,s
        sta f:sp_pl+4
        lda 2,s
        sta f:sp_pl+5
        lda #$00
        sta f:sp_pl+6
        M16
        pla
        jsl BR_SPCALL
        and #$00FF
@x:     rts

        .assert * <= $FFFC58, "the SCSI helpers run into the monitor's HOME"

; (In the gap between the monitor's COUT1 and SETKBD entries.)
        .org $FFFDF3

; prodos.s's, moved here for bank $FF's room (scsi U8):

; The lookup's unit := A (pd_unit); a name map kept from another unit's
; folder is forgotten (pd_mkey is a folder's key block, which every
; volume has).
; Entry A16 I16; exit A16 I16.
pd_setunit:
        sta f:pd_unit
        eor f:pd_munit
        and #$00FF
        beq @x
        lda f:pd_unit
        M8
        sta f:pd_munit
        M16
        lda #$0000
        sta f:pd_mkey
@x:     rts

        .assert * <= $FFFE1F, "the SCSI helpers run into IDROUTINE at $FE1F"

; (Past $FE1F, the IIgs's IDROUTINE: as main has it, reviewer #54.)
        .org $FFFE20

; pd_blk's: carry clear when pd_unit isn't a hard disk (pd_blk goes on);
; else block 3,s (pd_blk's 1,s) read by the card, cached as pd_blk caches
; (pd_cblk, pd_cunit, pd_cerr; pd_ferr on an error), carry set, A = 0 or
; the error. Here so bank $FF's Threadsnake keeps its room.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
sc_blk:
        lda f:pd_unit
        and #$00FF
        cmp #SC_FIRST
        bcs @hd
        clc
        rts
@hd:    lda 3,s
        jsr sc_rdblk
        pha                     ; (1,s: the result; 5,s: the block)
        lda 5,s
        sta f:pd_cblk
        lda f:pd_unit
        M8
        sta f:pd_cunit
        M16
        lda 1,s
        sta f:pd_cerr
        beq @ok
        sta f:pd_ferr
@ok:    pla
        sec
        rts

; Carry set, A = $2B (pd_ferr too) when pd_unit is a hard disk: read-only
; to Threadsnake in v1 (lead #49: the writer knows one-block bitmaps, a
; partition has up to sixteen). Else carry clear, A kept.
; Entry A16 I16; exit A16 I16.
sc_ro:
        pha
        lda f:pd_unit
        and #$00FF
        cmp #SC_FIRST
        bcs @ro
        pla
        clc
        rts
@ro:    pla
        lda #$002B
        sta f:pd_ferr
        sec
        rts

; Unit A's '/NAME' not in sys.path (its name changed, or went).
vt_unsync:
        tax
        lda #$0001
@s:     dex
        bmi @m
        asl a
        bra @s
@m:     eor #$FFFF
        M8
        and f:vt_sync
        sta f:vt_sync
        M16
        rts

        .assert * <= $FFFE89, "the SCSI helpers run into the monitor's SETKBD"

