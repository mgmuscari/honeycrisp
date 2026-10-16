; =====================================================================
; The 3.5" drive's control layer (T7a U1): Apple's 3.5" (Sony) drives
; on the IWM, reached with $C031 bit 6 set (src/drive35.rs). Bank $FF
; below $C100, after iigs.s; native, entered through the LONG veneers
; here (DBR = $FF while it runs), so every I/O access is long ($00:C0xx).
;
; The rules it keeps (T7a-0, mailbox #3, #6, #7):
; - $C031 is written whole, never read: $40 (3.5" select, SEL low), $C0
;   (SEL high) or $00 (slot 6's again) and nothing else.
; - Every command the ROM can send is in one table, sn_cmds; sn_cmd
;   strobes only its entries (an index past it is refused). No entry
;   ejects. The lines are set with LSTRB low, then LSTRB rises once.
; - The IWM's mode is written only through sn_mode, U11b's guard: the
;   enable off and the status saying so (bounded), then the mode, then
;   the status read back to confirm it. With the enable on, the same
;   store would write a nibble onto the track under the head.
; - A session (sn_begin .. sn_end) ends with the drive's motor off by
;   its command, the enable off, the mode back to $00, the phase lines
;   low and $C031 = $00, so slot 6's phase accesses after it reach the
;   Disk II's stepper and no 3.5" drive.
; Interrupts are masked, here as everywhere in Threadsnake.
; =====================================================================

; The reader's commands (sn_cmd's index), each sn_cmds entry's
; CA2 CA1 CA0 SEL (the drive's register number, CA2 its data):
SN_IN    = 0                ; DIRTN, CA2 low: steps go in, toward 79
SN_OUT   = 1                ; DIRTN, CA2 high: out, toward 0
SN_STEP  = 2                ; STEP, CA2 low: one track
SN_MON   = 3                ; MOTORON, CA2 low: the motor on
SN_MOFF  = 4                ; MOTORON, CA2 high: off
; The status lines sn_stat reads (SENSE, CA2 CA1 CA0 SEL):
SN_CSTIN = $01              ; low: a disk in place
SN_STEPS = $02              ; low: a step under way
SN_WRTPRT = $03             ; low: write-protected
SN_MOTOR = $04              ; low: the motor running
SN_TK0   = $05              ; low: the head at track 0
SN_DRVIN = $0E              ; low: a drive connected
SN_MODE  = $0F              ; the IWM's mode for a 3.5" drive: latch, async
                            ; handshake, no motor-off timer, 2 us cells
SN_TRACKS = 80              ; tracks 0-79, two sides each
SN_RSTEP = 16               ; steps a sn_seek call takes, then a yield (A
                            ; = 1, carry set) for KILL and Ctrl-C: a real
                            ; drive's step is about 12 ms, so 0.2 s
SN_RECAL = 90               ; a recal's steps out, at most (80, and spare)
SN_WSTEP = 4096             ; looks at STEP for a step's end
SN_STOPS = 24               ; sn_mode's wait for the enable to drop: 24 x
                            ; 65,536 looks at the status (the IWM's timer
                            ; holds it one second; this is past that)

; State, bank $03 (beside prodos.s's):
sn_trk   = $030240          ; each drive's track ($FF: not known; sn_stop)
sn_drv   = $030242          ; the session's drive (0, 1)
sn_rcl   = $030243          ; a recal's steps left (0: none under way)
sn_n     = $030244          ; sn_seek: steps left in this call
sn_tgt   = $030246          ; and the track wanted
        .assert sn_trk >= fl_keep + 2 && sn_tgt + 2 <= cp_imn, "sony.s's state in bank $03"

        LONG sn_seek_l, sn_seek
        LONG sn_spt_l, sn_spt
        LONG sn_begin_l, sn_begin
        LONG sn_end_l, sn_end
        LONG sn_stat_l, sn_stat
        LONG sn_cmd_l, sn_cmd
        LONG sn_stop_l, sn_stop

sn_cmds: .byte $00, $08, $02, $04, $0C
sn_cmds_end:
        .assert sn_cmds_end - sn_cmds = SN_MOFF + 1, "one entry a command"

; A session with 3.5" drive A (0, 1): the mode (through the guard, with
; $C031 = $00), then $C031's select, the drive and the IWM's enable (a
; real drive answers only while enabled: every strobe and status read
; here is made with it on, lead #14). Carry clear, A = 0; carry set, A = $27 (the enable
; never dropped: nothing written, the lines back to slot 6).
; Entry A16 I16; exit A16 I16. X, Y clobbered.
sn_begin:
        pha
        M8
        lda #$00                ; (the guard reads the IWM's own status:
        sta f:$00C031           ; with the 3.5" select off, that is no
        lda #SN_MODE            ; read of a drive's SENSE, lead #14)
        jsr sn_mode
        bcs @err
        lda #$40                ; $C031 whole: the 3.5" drives, SEL low
        sta f:$00C031
        lda f:$00C0E6           ; LSTRB low before any line moves
        lda 1,s
        and #$01
        sta f:sn_drv
        lda #$00
        sta f:sn_rcl            ; (a recal cut short begins again)
        lda 1,s
        and #$01
        bne @d2
        lda f:$00C0EA           ; drive 1
        bra @en
@d2:    lda f:$00C0EB           ; drive 2
@en:    lda f:$00C0E9           ; the enable on
        M16
        pla
        lda #$0000
        clc
        rts
@err:   jsr sn_off
        M16
        pla
        lda #$0027
        sec
        rts

; The session's end: the drive's motor off (its command), the enable
; off (at once: SN_MODE has no timer), the lines and $C031 back to slot
; 6, then the mode back to $00 (as /RESET leaves it).
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
sn_end:
        lda #SN_MOFF
        jsr sn_cmd
        M8
        lda f:$00C0E8
        jsr sn_off              ; (slot 6's lines first: the guard's status
        lda #$00                ; reads are the IWM's, lead #14)
        jsr sn_mode
        M16
        rts

; Both drives' motors off (ts_init: a reset mid-read can't leave one
; spinning, lead #7): a session with each, ended at once.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
sn_stop:
        lda #$FFFF              ; (where the heads are: not known after a
        sta f:sn_trk            ; reset, which may cut a seek short)
        lda #$0000
        jsr sn_begin
        bcs @d2
        jsr sn_end
@d2:    lda #$0001
        jsr sn_begin
        bcs @x
        jsr sn_end
@x:     rts

; Seek the session's drive to track A (0-79). A = 0, carry clear: there.
; A = 1, carry set: SN_RSTEP steps taken, more to go (call again, after
; KILL and Ctrl-C). A = $27, carry set: a track past 79 (nothing
; strobed), a step that never ended, or no track 0 within SN_RECAL steps
; (the place then not known). Where the head is not known, it steps out
; until TK0 first (a recal), then in.
; Entry A16 I16; exit A16 I16. X, Y clobbered.
sn_seek:
        cmp #SN_TRACKS
        bcc @ok
        lda #$0027
        sec
        rts
@ok:    sta f:sn_tgt
        lda #SN_RSTEP
        sta f:sn_n
        jsr sn_x
        lda f:sn_trk,x
        and #$00FF
        cmp #$00FF
        beq @recal
        brl @known
@recal: lda f:sn_rcl            ; (a recal under way goes on)
        and #$00FF
        bne @rl
        lda #SN_OUT
        jsr sn_cmd
        M8
        lda #SN_RECAL
        sta f:sn_rcl
        M16
@rl:    lda #SN_TK0
        jsr sn_stat
        beq @at0
        lda f:sn_rcl
        and #$00FF
        bne @rstep
        brl @fail               ; (never at track 0)
@rstep: lda #SN_STEP
        jsr sn_cmd
        jsr sn_wstep
        bcc @rdec
        brl @fail
@rdec:  M8
        lda f:sn_rcl
        dec a
        sta f:sn_rcl
        M16
        jsr sn_less             ; (this call's steps: done, or yield)
        bcc @rl
        rts
@at0:   jsr sn_x
        M8
        lda #$00
        sta f:sn_rcl
        sta f:sn_trk,x
        M16
@known: jsr sn_x
        lda f:sn_trk,x
        and #$00FF
        cmp f:sn_tgt
        beq @there
        bcc @inw
        lda #SN_OUT             ; (out, toward 0)
        bra @dir
@inw:   lda #SN_IN
@dir:   jsr sn_cmd
@step:  jsr sn_x
        lda f:sn_trk,x
        and #$00FF
        cmp f:sn_tgt
        beq @there
        lda #SN_STEP
        jsr sn_cmd
        jsr sn_wstep
        bcs @fail
        jsr sn_x                ; (the place moves a step each strobe)
        lda f:sn_trk,x
        and #$00FF
        cmp f:sn_tgt
        M8
        bcc @up
        dec a
        bra @put
@up:    inc a
@put:   sta f:sn_trk,x
        M16
        jsr sn_less
        bcc @step
        rts
@there: lda #$0000
        clc
        rts
@fail:  jsr sn_x
        M8
        lda #$FF
        sta f:sn_trk,x
        lda #$00
        sta f:sn_rcl
        M16
        lda #$0027
        sec
        rts

; X = the session's drive.
sn_x:   lda f:sn_drv
        and #$0001
        tax
        rts

; One of this call's steps used: carry clear for another; carry set and
; A = 1 when the call's SN_RSTEP are spent (the yield).
sn_less:
        lda f:sn_n
        dec a
        sta f:sn_n
        bne @more
        lda #$0001
        sec
        rts
@more:  clc
        rts

; Wait for a step's end: STEP high (low while the head moves). Carry set
; when it never comes within SN_WSTEP looks.
sn_wstep:
        ldy #SN_WSTEP
@l:     lda #SN_STEPS
        phy
        jsr sn_stat
        ply
        bne @x                  ; (high: done; carry clear from sn_stat)
        dey
        bne @l
        sec
        rts
@x:     clc
        rts

; A = the sectors on track A: 12 in tracks 0-15, then one fewer each 16
; tracks, 8 in 64-79 (the five speed zones).
; Entry A16 I16; exit A16 I16.
sn_spt:
        lsr a
        lsr a
        lsr a
        lsr a
        eor #$FFFF
        sec
        adc #12
        rts

; A = the SENSE line of status register A (CA2 CA1 CA0 SEL): 0 low, 1
; high. Nothing strobed (LSTRB stays low).
; Entry A16 I16; exit A16 I16. X, Y kept.
sn_stat:
        M8
        jsr sn_lines
        lda f:$00C0EE           ; Q7L (never Q7H here)
        lda f:$00C0ED           ; Q6H: the status register
        lda f:$00C0EE
        asl a                   ; (bit 7: SENSE)
        lda f:$00C0EC           ; Q6L: read mode again
        M16
        lda #$0000
        rol a
        rts

; Command A (an index into sn_cmds): its lines with LSTRB low, then
; LSTRB up and down. Carry set, nothing strobed, for an index past it.
; Entry A16 I16; exit A16 I16. A, X clobbered.
sn_cmd:
        cmp #SN_MOFF+1
        bcs @x
        tax
        M8
        lda sn_cmds & $FFFF,x
        jsr sn_lines
        lda f:$00C0E7           ; LSTRB up: the drive takes it
        lda f:$00C0E6           ; and down
        M16
        clc
@x:     rts

; The lines for register A8 (CA2 CA1 CA0 SEL): LSTRB low first, then
; $C031 (whole: SEL is its bit 7), then CA0-CA2.
; Entry A8 I16; exit A8 I16, A kept.
        .a8
sn_lines:
        pha
        lda f:$00C0E6
        lda 1,s
        and #$01
        beq @s0
        lda #$C0
        bra @s
@s0:    lda #$40
@s:     sta f:$00C031
        lda 1,s
        and #$02
        beq @a0
        lda f:$00C0E1
        bra @b
@a0:    lda f:$00C0E0
@b:     lda 1,s
        and #$04
        beq @b0
        lda f:$00C0E3
        bra @c
@b0:    lda f:$00C0E2
@c:     lda 1,s
        and #$08
        beq @c0
        lda f:$00C0E5
        bra @x
@c0:    lda f:$00C0E4
@x:     pla
        rts

; The IWM's mode := A8, through U11b's guard: the status first (Q7L,
; Q6H); a running enable is turned off and waited out (SN_STOPS); then
; Q6H with a store to Q7H (the mode, the enable off), and the status
; read back must show it with the enable off. Carry clear: written and
; confirmed; carry set: not written (the enable never dropped) or not
; confirmed. Leaves Q6L, Q7L.
; Entry A8 I16; exit A8 I16. X, Y clobbered.
sn_mode:
        pha
        lda f:$00C0EE           ; Q7L
        lda f:$00C0ED           ; Q6H: the status
        lda f:$00C0EE
        and #$20
        beq @w
        lda f:$00C0E8           ; the enable off, and wait until it is
        ldy #SN_STOPS
@y:     ldx #$0000
@x:     lda f:$00C0EE
        and #$20
        beq @w
        dex
        bne @x
        dey
        bne @y
        lda f:$00C0EC
        pla
        sec                     ; (it never dropped: nothing written)
        rts
@w:     lda 1,s
        sta f:$00C0EF           ; Q6H, Q7H, the enable off: the mode
        lda f:$00C0EE           ; Q7L: the status again
        and #$3F
        cmp 1,s
        bne @no
        lda f:$00C0EC           ; Q6L
        pla
        clc
        rts
@no:    lda f:$00C0EC
        pla
        sec
        rts

; The lines low and $C031 back to slot 6 (LSTRB first, so nothing is
; strobed on the way down).
; Entry A8 I16; exit A8 I16. A clobbered.
sn_off:
        lda f:$00C0E6
        lda f:$00C0E0
        lda f:$00C0E2
        lda f:$00C0E4
        lda #$00
        sta f:$00C031
        rts
        .a16

        .assert * <= $FFC100, "sony.s runs into the slots' firmware space ($FF:C100)"
