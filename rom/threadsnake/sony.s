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
SN_CLRSW = 5                ; the SWITCHED latch cleared (CA2 high, SEL high;
                            ; T7a U4, #26: the volume table's names)
; The status lines sn_stat reads (SENSE, CA2 CA1 CA0 SEL):
SN_CSTIN = $01              ; low: a disk in place
SN_STEPS = $02              ; low: a step under way
SN_WRTPRT = $03             ; low: write-protected
SN_MOTOR = $04              ; low: the motor running
SN_TK0   = $05              ; low: the head at track 0
SN_SWCH  = $06              ; high: the disk was switched (or just put in)
SN_DRVIN = $0E              ; low: a drive connected
SN_MODE  = $0F              ; the IWM's mode for a 3.5" drive: latch, async
                            ; handshake, no motor-off timer, 2 us cells
SN_TRACKS = 80              ; tracks 0-79, two sides each
SN_RSTEP = 16               ; steps a sn_seek call takes, then a yield (A
                            ; = 1, carry set) for KILL and Ctrl-C: a real
                            ; drive's step is about 12 ms, so 0.2 s
SN_RECAL = 90               ; a recal's steps out, at most (80, and spare)
SN_WSTEP = 4096             ; looks at STEP for a step's end
SN_FIELDS = 36              ; sn_rdsec: address fields looked at (3 turns of
                            ; a 12-sector track)
SN_TRIES = 4                ; and bad data fields (checksums) allowed
SN_PLOUT = 1                ; and its polls: 65,536 (measured: 0.7 s with
                            ; nothing on the disk; 5 turns of track 0)
SN_MPOLL = 1024             ; polls from an address field to its data mark
SN_HWAIT = 512              ; polls without a nibble in an address field
SN_NRAW  = 704              ; a data field's nibbles: its sector, then 703
SN_RWAIT = 8192             ; polls without a nibble in one data field
SN_BLOCKS = 1600            ; an 800K disk's blocks
SN_SPINS = 8                ; a session's spin-up: 8 waits of about 50 ms,
SN_SPINW = 28000            ; each 28,000 turns of a 5-cycle loop at 2.8 MHz
SN_STOPS = 24               ; sn_mode's wait for the enable to drop: 24 x
                            ; 65,536 looks at the status (the IWM's timer
                            ; holds it one second; this is past that)

; State, bank $03 (beside prodos.s's):
sn_trk   = $030240          ; each drive's track ($FF: not known; sn_stop)
sn_drv   = $030242          ; the session's drive (0, 1)
sn_rcl   = $030243          ; a recal's steps left (0: none under way)
sn_n     = $030244          ; sn_seek: steps left in this call
sn_tgt   = $030246          ; and the track wanted
sn_rqa   = $030248          ; sn_rdts: the request under way ($FFFF: none)
sn_rmis  = $03024A          ; and its recals left on a wrong address field
sn_mis   = $03024B          ; sn_rdsec: its $27 was a wrong track or side
sn_on    = $03024C          ; the open session's drive + 1 (0: none), sn_open's
sn_spin  = $03024D          ; and its spin-up waits still to take
        .assert sn_trk >= fl_keep + 2 && sn_spin + 1 <= cp_imn, "sony.s's state in bank $03"
; A sector's read, in the gap between the name lines and the lexer
; (defs.s: gll ends by $032000, lx_tok0 starts at $032A00). Graphics'
; region too (bytearray.s, blit.s, text.s, iigs.s fe_tab): shared, as
; neither side's state there outlasts a call (blit's tables are checked
; before use); iigs.clip's, which does, lives elsewhere (text.s cl_x0):
sn_raw   = $032000          ; the data field's nibbles (SN_NRAW), then values
sn_dat   = $0322C0          ; its 524 bytes: 12 tag bytes, then the block
sn_hdr   = $0324CC          ; an address field's five values
sn_want  = $0324D1          ; the sector wanted
sn_side  = $0324D2          ; and the side (0, 1)
sn_tk    = $0324D3          ; the address field's track
sn_c1    = $0324D5          ; the three checksums
sn_c2    = $0324D6
sn_c3    = $0324D7
sn_hi    = $0324D8          ; a group's high bits, shifted
sn_w1    = $0324D9          ; and its three bytes, before the checksums
sn_w2    = $0324DA
sn_w3    = $0324DB
sn_fld   = $0324DC          ; address fields left (word)
sn_try   = $0324DE          ; bad data fields left (word)
; Writing (T7b U6), in the same gap:
sn_wr    = $0324E0          ; the request's direction: 0 read, 1 write (word)
sn_slip  = $0324E2          ; sn_take5, for a write: the two nibbles after the
                            ; five values (DE AA), taken as they pass
sn_xa    = $0324E4          ; sn_enc: the sector's address field as it must
                            ; read raw (track, sector, side nibbles: 3)
sn_xk    = $0324E7          ; and their values' XOR (the checksum's, less
                            ; the format's)
pd_wsav  = $032500          ; prodos.s pd_wblk: the block to write, kept
sn_ws    = $032700          ; sn_wfld's stream: 4 syncs and D5 AA AD, the
SN_WLEN  = 7 + SN_NRAW + 3  ; sector's 704 nibbles, DE AA and a sync
SN_WWAIT = 64               ; polls of the handshake for a byte's room (a
                            ; nibble is 16 us: under 10 polls)
        .assert gll + GLL_N*GLL_SIZE <= sn_raw && sn_raw + SN_NRAW <= sn_dat && sn_dat + 524 <= sn_hdr && sn_try + 2 <= sn_wr, "sony.s's sector buffers in bank $03"
        .assert sn_xk + 1 <= pd_wsav && pd_wsav + 512 <= sn_ws && sn_ws + SN_WLEN <= lx_tok0, "sony.s's write buffers in bank $03"

        LONG sn_rdts_l, sn_rdts
        LONG sn_wrts_l, sn_wrts
        LONG sn_rdsec_l, sn_rdsec
        LONG sn_seek_l, sn_seek
        LONG sn_spt_l, sn_spt
        LONG sn_begin_l, sn_begin
        LONG sn_end_l, sn_end
        LONG sn_stat_l, sn_stat
        LONG sn_cmd_l, sn_cmd
        LONG sn_stop_l, sn_stop
        LONG sn_close_l, sn_close

sn_cmds: .byte $00, $08, $02, $04, $0C, $09
sn_cmds_end:
        .assert sn_cmds_end - sn_cmds = SN_CLRSW + 1, "one entry a command"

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
        sta f:sn_rcl            ; (a recal cut short begins again, and a
        M16                     ; read: sn_rdts)
        lda #$FFFF
        sta f:sn_rqa
        M8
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
        lda #$0000              ; (no session: sn_on, sn_spin)
        sta f:sn_on
        rts

; The block layer's session with drive A (0, 1): open (sn_begin, the
; motor on) unless it already is; another drive's ended first. While the
; motor spins up, A = 1, carry set (busy: one ~50 ms wait a call, so
; KILL and Ctrl-C get in), SN_SPINS calls. A = 0, carry clear: ready;
; A = $27, carry set: sn_begin's.
; Entry A16 I16; exit A16 I16. X, Y clobbered.
sn_open:
        pha
        lda f:sn_on
        and #$00FF
        beq @new
        dec a
        cmp 1,s
        beq @same
        jsr sn_end              ; (another drive's)
@new:   lda 1,s
        jsr sn_begin
        bcs @err
        lda #SN_MON
        jsr sn_cmd
        lda 1,s
        inc a
        M8
        sta f:sn_on
        lda #SN_SPINS
        sta f:sn_spin
        M16
@same:  pla
        lda f:sn_spin
        and #$00FF
        beq @ready
        dec a                   ; one wait, then busy
        M8
        sta f:sn_spin
        M16
        ldx #SN_SPINW
@w:     dex
        bne @w
        lda #$0001
        sec
        rts
@ready: lda #$0000
        clc
        rts
@err:   ply
        sec
        rts

; The block layer's session ended, if one is open (pd_done, and
; ts_clear_native after KILL, Ctrl-C or an error).
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
sn_close:
        lda f:sn_on
        and #$00FF
        beq @x
        jsr sn_end
@x:     rts

; A = the sn_rdts request for block A (< SN_BLOCKS) of an 800K disk:
; track | side << 7 | sector << 8, cylinder-major as ProDOS lays it out
; (src/drive35.rs first_block): each zone's 16 tracks hold 2 x its
; sectors a cylinder, side 0's then side 1's.
; Entry A16 I16; exit A16 I16. X, Y clobbered; sn_tgt used as scratch.
sn_map:
        ldx #$0000              ; X: the track; Y: the sectors on it
        ldy #12
@zone:  pha                     ; a zone: 32 x Y blocks
        tya
        asl a
        asl a
        asl a
        asl a
        asl a
        sta f:sn_tgt
        pla
        cmp f:sn_tgt
        bcc @cyl
        sbc f:sn_tgt
        pha
        txa
        clc
        adc #16
        tax
        pla
        dey
        bra @zone
@cyl:   pha                     ; a cylinder: 2 x Y blocks
        tya
        asl a
        sta f:sn_tgt
        pla
        cmp f:sn_tgt
        bcc @side
        sbc f:sn_tgt
        inx
        bra @cyl
@side:  phy                     ; (1,s: the sectors on the track)
        cmp 1,s
        bcc @s0
        sbc 1,s                 ; side 1
        ply
        xba                     ; (the sector, < 12: to the high byte)
        ora #$0080
        bra @trk
@s0:    ply
        xba
@trk:   sta f:sn_tgt
        txa
        ora f:sn_tgt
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

; Read a sector, seeking first: A = track | side << 7 | sector << 8.
; Call again while it returns A = 1, carry set (busy: a seek's yield, or
; the one retry below), with the same A; polls for KILL and Ctrl-C go
; between. A = 0, carry clear: the block in PD_BUF. Else carry set and
; sn_rdsec's or sn_seek's error. An address field of another track or
; side (a place gone stale: a program stepping the head, a reset) makes
; the place unknown; the call returns busy once, and the next
; recalibrates, seeks and reads again. A second is $27 (lead #23).
; Entry A16 I16; exit A16 I16. X, Y clobbered.
; sn_wrts (T7b U6) is the same with PD_BUF written to the sector: it is
; encoded (sn_enc) as a request begins, and at the sector's address
; field sn_rdsec writes its data field (sn_wfld). Write-protect is read
; before the first store: $2B, nothing written.
sn_wrts:
        pha
        lda #$0001
        bra sn_rw
sn_rdts:
        pha
        lda #$0000
sn_rw:  cmp f:sn_wr             ; (the other direction: a new request)
        beq @dir
        sta f:sn_wr
        lda #$FFFF
        sta f:sn_rqa
@dir:   pla
        cmp f:sn_rqa
        beq @on
        sta f:sn_rqa            ; (a new request: one retry)
        M8
        lda #$01
        sta f:sn_rmis
        M16
        lda f:sn_wr             ; (a write: its nibbles, once)
        beq @new
        lda f:sn_rqa
        jsr sn_enc
@new:   lda f:sn_rqa
@on:    and #$007F
        jsr sn_seek
        bcc @at
        cmp #$0001
        beq @x                  ; (the seek's yield: busy)
        bra @done
@at:    lda f:sn_rqa            ; sn_rdsec's A: sector | side << 8
        and #$0080
        asl a
        pha
        lda f:sn_rqa
        xba
        and #$00FF
        ora 1,s
        ply
        jsr sn_rdsec
        bcc @done
        pha
        lda f:sn_mis            ; a wrong track or side?
        and #$00FF
        beq @err
        lda f:sn_rmis           ; the first: busy, and the next call
        and #$00FF              ; recalibrates (the place is unknown)
        beq @err
        M8
        lda #$00
        sta f:sn_rmis
        M16
        pla
        lda #$0001
        sec
        rts
@err:   pla
@done:  php                     ; (the request is over: A, carry kept)
        pha
        lda #$FFFF
        sta f:sn_rqa
        pla
        plp
@x:     rts

; Read sector A (low byte) of side A's high byte on the track under the
; session drive's head (sn_seek first, the motor running) into PD_BUF
; ($00:6C00, 512 bytes; its 12 tag bytes stay in sn_dat). A = 0, carry
; clear; A = $28, carry set, with no disk in the drive (CSTIN), at once;
; A = $27, carry set, at once when the motor isn't running, or when it
; can't:
; - no such sector within SN_FIELDS address fields, or SN_PLOUT x 65,536
;   polls (a spinning disk with nothing readable: 43 frames, measured);
; - SN_TRIES data fields that fail their checksum;
; - an address field of another track or side: the head's place is then
;   not known (sn_trk = $FF), so the next sn_seek recalibrates.
; The address search decodes as it goes; the data field's 704 nibbles
; are taken raw (the loop below: 21 cycles a nibble, one of them the
; slow $C0EC read), then translated, decoded and checked.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered; DBR as on entry.
sn_rdsec:
        pha
        lda #SN_CSTIN           ; a disk in (low)? else $28, at once
        jsr sn_stat
        beq @in
        pla
        lda #$0028
        sec
        rts
@in:    lda #SN_MOTOR           ; the motor running (low)? else $27
        jsr sn_stat
        beq @run
        pla
        lda #$0027
        sec
        rts
@run:   lda f:sn_wr             ; a write: protected (low)? $2B, before any
        beq @rgo                ; store
        lda #SN_WRTPRT
        jsr sn_stat
        bne @rgo
        pla
        lda #$002B
        sec
        rts
@rgo:   pla
        M8
        pha
        lda #$00
        sta f:sn_mis            ; (no wrong track seen yet)
        pla
        sta f:sn_want
        xba
        and #$01
        sta f:sn_side
        jsr sn_lines            ; (register = the side: CA0-CA2 low, SEL the
        lda f:$00C0EE           ; head; LSTRB low) Q7L,
        lda f:$00C0EC           ; Q6L: read mode
        M16
        lda #SN_FIELDS
        sta f:sn_fld
        lda #SN_TRIES
        sta f:sn_try
        ldx #$0000
        ldy #SN_PLOUT
        M8
@find:  jsr sn_nib
        bcs @none
@isd5:  cmp #$D5
        bne @find
        jsr sn_nib
        bcs @none
        cmp #$AA
        bne @isd5
        jsr sn_nib
        bcs @none
        cmp #$96
        bne @isd5
        bra @hdr
@none:  brl @io
@hdr:   phx                     ; (the poll budget, kept on the stack)
        phy
        jsr sn_take5            ; the five values, raw, as they come
        bcc @took
        brl @nhdr
@took:  lda f:sn_wr             ; a write: this sector's field, raw? Then
        beq @dec                ; written at once (T7b U6: decoded, the
        jsr sn_quick            ; checks would take until its data mark)
        bcs @dec
        brl @wr
@dec:
        jsr sn_hdrv             ; then translated: track (low 6 bits),
        lda f:sn_hdr            ; sector, side and track bit 6, format,
        eor f:sn_hdr+1          ; checksum
        eor f:sn_hdr+2
        eor f:sn_hdr+3
        cmp f:sn_hdr+4
        bne @nhdr               ; (a damaged address field: the next)
        lda f:sn_hdr+2          ; the track: its bit 6 is the side byte's
        and #$01                ; bit 0
        beq @t6
        lda #$40
@t6:    ora f:sn_hdr
        sta f:sn_tk
        M16
        jsr sn_x
        M8
        lda f:sn_trk,x
        cmp f:sn_tk
        bne @wrong
        lda f:sn_hdr+2          ; the side: bit 5
        lsr a
        lsr a
        lsr a
        lsr a
        lsr a
        and #$01
        cmp f:sn_side
        bne @wrong
        lda f:sn_hdr+1
        cmp f:sn_want
        bne @nhdr
        lda f:sn_wr             ; (a write found here is late: sn_quick
        beq @rmk                ; didn't take it, so it isn't written)
        brl @nhdr
@rmk:   jsr sn_mark             ; D5 AA AD, within SN_MPOLL polls
        bcs @nhdr
        jsr sn_field            ; the 704 nibbles, raw
        bcs @nhdr
        ply
        plx
        jsr sn_decode           ; carry clear: the 524 bytes, checked
        bcc @ok
        M16                     ; (a bad checksum: the sector again, at
        lda f:sn_try            ; its next turn)
        dec a
        sta f:sn_try
        M8
        beq @io
        brl @find
@nhdr:  ply
        plx
@next:  M16                     ; another sector's (or a bad) field: the
        lda f:sn_fld            ; next, SN_FIELDS at most
        dec a
        sta f:sn_fld
        M8
        beq @io
        brl @find
@wr:    ply
        plx
        jsr sn_wfld             ; carry clear: written; A = 0: not this field
        bcs @wf
        M16
        lda #$0000
        clc
        rts
@wf:    cmp #$00
        bne @werr
        brl @next
@werr:  M16                     ; ($27: cut short, or no room came)
        and #$00FF
        sec
        rts
@wrong: ply                     ; another track or side under the head:
        plx                     ; its place not known
        M16
        jsr sn_x
        M8
        lda #$FF
        sta f:sn_trk,x
        lda #$01
        sta f:sn_mis
@io:    M16
        lda #$0027
        sec
        rts
@ok:    M16                     ; the block to PD_BUF
        ldx #(sn_dat + 12) & $FFFF
        ldy #PD_BUF_L & $FFFF
        lda #511
        mvn sn_dat, PD_BUF_L
        phk                     ; (mvn left DBR = $00)
        plb
        lda #$0000
        clc
        rts

;  The sector's data field written (T7b U6), at once after its address
; field (sn_quick has matched it, about two nibbles into the gap: the
; old data mark is six in, and is written over), then the
; stream (sn_ws) in one session. Q6H, a store to Q7H (write mode: the
; first sync), then each byte as the handshake says there is room (bit
; 7), within SN_WWAIT polls; an underrun (bit 6 low: the IWM stopped
; writing) or no room is carry set, A = $27. Then the last byte drained
; (bit 6 low) and read mode again. Async mode, as sn_begin sets it: a
; byte a 16 us cell group; the loop is about half that.
; Entry A8 I16; exit A8 I16. X, Y clobbered.
        .a8
sn_wfld:
        lda f:$00C0ED           ; Q6H
        lda #$FF
        sta f:$00C0EF           ; Q7H: write mode, the first sync
        ldx #$0000
@b:     ldy #SN_WWAIT
@h:     lda f:$00C0EC           ; Q6L: the handshake
        bmi @room
        dey
        bne @h
        bra @fail
@room:  bit #$40                ; (bit 6 low: an underrun)
        beq @fail
        lda f:sn_ws,x
        sta f:$00C0ED           ; Q6H: the byte
        inx
        cpx #SN_WLEN
        bne @b
        ldy #SN_WWAIT           ; the last byte out: bit 6 drops
@dr:    lda f:$00C0EC
        bit #$40
        beq @done
        dey
        bne @dr
@fail:  lda f:$00C0EE           ; Q7L, Q6L: read mode
        lda f:$00C0EC
        lda #$27
        sec
        rts
@done:  lda f:$00C0EE
        lda f:$00C0EC
        lda #$00
        clc
        rts

; Carry clear: the address field sn_take5 just took (sn_hdr, sn_slip)
; is the write's sector, raw: its track, sector and side nibbles as
; sn_enc made them, a valid format nibble, the checksum nibble that
; makes, then DE AA. Carry set: not (the decoding path then sees it).
; Short, so the write begins inside the gap (the old data mark six
; nibbles in is written over).
; Entry A8 I16; exit A8 I16. X clobbered; B = 0.
sn_quick:
        M16
        lda f:sn_hdr            ; track, sector
        cmp f:sn_xa
        bne @n16
        lda f:sn_hdr+1          ; sector, side
        cmp f:sn_xa+1
        bne @n16
        lda f:sn_slip
        cmp #$AADE
        bne @n16
        lda f:sn_hdr+3          ; the format's nibble, valid
        and #$00FF
        tax
        M8
        lda gcr_inv & $FFFF,x   ; (DBR = $FF)
        tax
        lda f:gcr_tab,x
        cmp f:sn_hdr+3
        bne @no
        txa                     ; the checksum: the four values' XOR
        eor f:sn_xk
        tax
        lda f:gcr_tab,x
        cmp f:sn_hdr+4
        bne @no
        clc
        rts
@n16:   M8
@no:    sec
        rts
        .a16

; PD_BUF's block for request A (sn_rdts's: track | side << 7 | sector
; << 8) as sn_wfld's stream (sn_ws), and its address field as sn_quick
; must find it (sn_xa, sn_xk): 4
; syncs and D5 AA AD, the sector's nibble, the 524 bytes (12 zero tags,
; as ProDOS writes them, then the block) as 699 nibbles and the three
; checksums' 4 (src/drive35.rs encode_sector: sn_decode's arithmetic
; turned round), then DE AA and a sync. sn_dat holds the 524 bytes.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered; DBR as on entry.
sn_enc:
        pha
        and #$007F              ; the address field: the track's low 6 bits,
        sta f:sn_tgt            ; (scratch: sn_seek sets it again)
        lsr a                   ; the side byte's track bit (t >> 6)
        lsr a
        lsr a
        lsr a
        lsr a
        lsr a
        pha
        lda 3,s
        and #$0080              ; and its side bit (5)
        lsr a
        lsr a
        ora 1,s
        ply
        M8
        sta f:sn_xa+2           ; (the side byte, for now)
        lda 2,s                 ; the sector
        sta f:sn_xa+1
        lda f:sn_tgt
        and #$3F
        sta f:sn_xa
        eor f:sn_xa+1
        eor f:sn_xa+2
        sta f:sn_xk
        lda #$00                ; (B = 0 for sn_g's tax)
        xba
        lda f:sn_xa             ; the three as nibbles
        jsr sn_g
        sta f:sn_xa
        lda f:sn_xa+1
        jsr sn_g
        sta f:sn_xa+1
        lda f:sn_xa+2
        jsr sn_g
        sta f:sn_xa+2
        M16
        lda 1,s                 ; (the sector, for the stream below)
        xba
        and #$00FF
        sta 1,s
        ldx #PD_BUF_L & $FFFF   ; the block after the tags
        ldy #(sn_dat + 12) & $FFFF
        lda #511
        mvn PD_BUF_L, sn_dat
        phk                     ; (mvn left DBR = $03)
        plb
        pla
        phb
        M8
        pha                     ; (1,s: the sector)
        lda #^sn_dat            ; DBR = $03: the buffers absolute
        pha
        plb
        lda #$00                ; (B = 0: tax below takes A's byte)
        xba
        lda #$00
        ldx #11
@tag:   sta sn_dat & $FFFF,x
        dex
        bpl @tag
        sta sn_c1 & $FFFF
        sta sn_c2 & $FFFF
        sta sn_c3 & $FFFF
        lda #$FF
        sta sn_ws & $FFFF
        sta sn_ws+1 & $FFFF
        sta sn_ws+2 & $FFFF
        sta sn_ws+3 & $FFFF
        sta sn_ws+SN_WLEN-1 & $FFFF
        lda #$D5
        sta sn_ws+4 & $FFFF
        lda #$AA
        sta sn_ws+5 & $FFFF
        sta sn_ws+SN_WLEN-2 & $FFFF
        lda #$AD
        sta sn_ws+6 & $FFFF
        lda #$DE
        sta sn_ws+SN_WLEN-3 & $FFFF
        pla
        jsr sn_g
        sta sn_ws+7 & $FFFF
        ldx #$0000              ; X: the next byte; Y: the next nibble
        ldy #8
@grp:   lda sn_c1 & $FFFF       ; c1 rotates; its old bit 7 carries into c3
        cmp #$80
        rol a
        sta sn_c1 & $FFFF
        lda sn_dat & $FFFF,x
        eor sn_c1 & $FFFF
        sta sn_w1 & $FFFF
        eor sn_c1 & $FFFF
        adc sn_c3 & $FFFF
        sta sn_c3 & $FFFF
        lda sn_dat+1 & $FFFF,x
        eor sn_c3 & $FFFF
        sta sn_w2 & $FFFF
        eor sn_c3 & $FFFF
        adc sn_c2 & $FFFF
        sta sn_c2 & $FFFF
        php                     ; (the c2 add's carry, which c1's takes)
        cpx #522                ; (the last group: two bytes, no c1 add)
        beq @last
        plp
        lda sn_dat+2 & $FFFF,x
        eor sn_c2 & $FFFF
        sta sn_w3 & $FFFF
        eor sn_c2 & $FFFF
        adc sn_c1 & $FFFF
        sta sn_c1 & $FFFF
        jsr sn_out
        lda sn_w3 & $FFFF
        jsr sn_g
        sta sn_ws & $FFFF,y
        iny
        inx
        inx
        inx
        bra @grp
@last:  plp
        lda #$00
        sta sn_w3 & $FFFF
        jsr sn_out              ; (its high bits and two values)
        lda sn_c3 & $FFFF       ; the checksums' group: c3, c2, c1
        sta sn_w1 & $FFFF
        lda sn_c2 & $FFFF
        sta sn_w2 & $FFFF
        lda sn_c1 & $FFFF
        sta sn_w3 & $FFFF
        jsr sn_out
        lda sn_w3 & $FFFF
        jsr sn_g
        sta sn_ws & $FFFF,y
        plb
        M16
        rts

; A group's high bits (sn_w1-3's bits 7-6, as bits 5-4, 3-2, 1-0) and
; sn_w1, sn_w2 as nibbles at sn_ws + Y, Y moved past them.
; Entry A8 I16, DBR = $03, B = 0; exit the same. A clobbered.
        .a8
sn_out:
        lda sn_w1 & $FFFF
        and #$C0
        lsr a
        lsr a
        sta sn_hi & $FFFF
        lda sn_w2 & $FFFF
        and #$C0
        lsr a
        lsr a
        lsr a
        lsr a
        ora sn_hi & $FFFF
        sta sn_hi & $FFFF
        lda sn_w3 & $FFFF
        rol a                   ; (bits 7-6 to 1-0)
        rol a
        rol a
        and #$03
        ora sn_hi & $FFFF
        jsr sn_g
        sta sn_ws & $FFFF,y
        iny
        lda sn_w1 & $FFFF
        jsr sn_g
        sta sn_ws & $FFFF,y
        iny
        lda sn_w2 & $FFFF
        jsr sn_g
        sta sn_ws & $FFFF,y
        iny
        rts

; A = the disk nibble of A's low 6 bits (gcr_tab, read long).
; Entry A8 I16, B = 0; exit A8 I16. X kept.
sn_g:   phx
        and #$3F
        tax
        lda f:gcr_tab,x
        plx
        rts
        .a16

; The next nibble (bit 7 set) in A8, carry clear; carry set when the
; poll budget (X, then Y: every poll counts, so a register that reads
; $FF forever still ends) is spent. The address search's.
; Entry A8 I16; exit A8 I16.
        .a8
sn_nib:
@p:     dex
        bne @r
        dey
        beq @out
@r:     lda f:$00C0EC
        bpl @p
        clc
        rts
@out:   sec
        rts

; The five nibbles after an address mark into sn_hdr, raw (the loop is
; sn_field's); carry set when SN_HWAIT polls find none.
; Entry A8 I16; exit A8 I16. X, Y clobbered.
sn_take5:
        ldx #$0000
        ldy #SN_HWAIT
@w:     lda f:$00C0EC
        bmi @g
        dey
        bne @w
        sec
        rts
@g:     sta f:sn_hdr,x
        inx
        cpx #5
        bne @w
        lda f:sn_wr             ; (a write: DE AA too, before the checks
        beq @x                  ; let them pass: T7b U6)
        ldx #$0000
        ldy #SN_HWAIT
@s:     lda f:$00C0EC
        bmi @sg
        dey
        bne @s
        sec
        rts
@sg:    sta f:sn_slip,x
        inx
        cpx #2
        bne @s
@x:     clc
        rts

; sn_hdr's five nibbles to their values (gcr_inv, Palimpsest's table at
; $FF:C900, read with DBR = $FF).
; Entry A8 I16; exit A8 I16. X, Y clobbered.
sn_hdrv:
        lda #$00                ; (B = 0: tay takes A's byte)
        xba
        ldx #$0000
@t:     lda f:sn_hdr,x
        tay
        lda gcr_inv & $FFFF,y
        sta f:sn_hdr,x
        inx
        cpx #5
        bne @t
        rts

; The data mark, D5 AA AD, within SN_MPOLL polls (it follows its address
; field after a few gap nibbles); carry clear with the sector's nibble
; next.
; Entry A8 I16; exit A8 I16. X clobbered.
sn_mark:
        ldx #SN_MPOLL
@a:     dex
        beq @no
        lda f:$00C0EC
        bpl @a
@d5:    cmp #$D5
        bne @a
@b:     dex
        beq @no
        lda f:$00C0EC
        bpl @b
        cmp #$AA
        bne @d5
@c:     dex
        beq @no
        lda f:$00C0EC
        bpl @c
        cmp #$AD
        bne @d5
        clc
        rts
@no:    sec
        rts

; The data field's SN_NRAW nibbles into sn_raw, as they come: 21 cycles
; a nibble when it is waiting (lda long 5, one cycle of it the slow
; $C0EC read; bmi 3; sta long,x 5; inx 2; cpx 3; bne 3), 12 more for
; each poll that finds none. Carry set when SN_RWAIT polls find none.
; Entry A8 I16; exit A8 I16. X, Y clobbered.
sn_field:
        ldx #$0000
        ldy #SN_RWAIT
@w:     lda f:$00C0EC
        bmi @g
        dey
        bne @w
        sec
        rts
@g:     sta f:sn_raw,x
        inx
        cpx #SN_NRAW
        bne @w
        clc
        rts

; sn_raw's nibbles to sn_dat's 524 bytes (src/drive35.rs decode_sector,
; the same arithmetic): the sector nibble must name the sector wanted,
; every nibble is translated (gcr_inv), then 175 groups of a high-bits
; value and three (the last, two) low parts are merged and unscrambled
; through the three running checksums, which the last four values must
; equal. Carry clear: good; carry set: not.
; Entry A8 I16; exit A8 I16. X, Y clobbered; DBR = $03 inside, $FF out.
sn_decode:
        lda #$00                ; (B = 0: tax/tay below take A's byte)
        xba
        ldx #$0000
@t:     lda f:sn_raw,x          ; translate in place, with DBR = $FF
        tay
        lda gcr_inv & $FFFF,y
        sta f:sn_raw,x
        inx
        cpx #SN_NRAW
        bne @t
; sn_decv (trackread): from here, sn_raw's values already translated
; (track.s tf_field translates as it reads).
sn_decv:
        lda f:sn_raw
        cmp f:sn_want
        beq @go
        sec
        rts
@go:    phb
        lda #^sn_raw            ; DBR = $03: sn_raw and sn_dat absolute
        pha
        plb
        lda #$00
        sta sn_c1 & $FFFF
        sta sn_c2 & $FFFF
        sta sn_c3 & $FFFF
        ldy #$0001              ; Y: the next value; X: the next byte
        ldx #$0000
@grp:   jsr sn_parts
        lda sn_c1 & $FFFF       ; c1 rotates; its old bit 7 carries into c3
        cmp #$80
        rol a
        sta sn_c1 & $FFFF
        lda sn_w1 & $FFFF
        eor sn_c1 & $FFFF
        sta sn_dat & $FFFF,x
        adc sn_c3 & $FFFF
        sta sn_c3 & $FFFF
        lda sn_w2 & $FFFF
        eor sn_c3 & $FFFF
        sta sn_dat+1 & $FFFF,x
        adc sn_c2 & $FFFF
        sta sn_c2 & $FFFF
        php                     ; (the c2 add's carry, which c1's takes)
        cpx #522                ; (the last group: two bytes, no c1 add)
        beq @last
        plp
        lda sn_w3 & $FFFF
        bra @c1
@last:  plp
        iny
        iny
        iny
        jsr sn_parts            ; the checksums' own group
        lda sn_w1 & $FFFF
        cmp sn_c3 & $FFFF
        bne @bad
        lda sn_w2 & $FFFF
        cmp sn_c2 & $FFFF
        bne @bad
        lda sn_w3 & $FFFF
        cmp sn_c1 & $FFFF
        bne @bad
        plb
        clc
        rts
@bad:   plb
        sec
        rts
@c1:    eor sn_c2 & $FFFF
        sta sn_dat+2 & $FFFF,x
        adc sn_c1 & $FFFF
        sta sn_c1 & $FFFF
        inx
        inx
        inx
        iny
        iny
        iny
        iny
        bra @grp

; A group's parts: sn_w1-3 = the values at Y+1..Y+3 with the high bits
; from the value at Y (bits 5-4, 3-2, 1-0) above them. Carry kept.
; Entry A8 I16, DBR = $03; exit the same.
sn_parts:
        php
        lda sn_raw & $FFFF,y
        asl a
        asl a
        sta sn_hi & $FFFF
        and #$C0
        ora sn_raw+1 & $FFFF,y
        sta sn_w1 & $FFFF
        lda sn_hi & $FFFF
        asl a
        asl a
        sta sn_hi & $FFFF
        and #$C0
        ora sn_raw+2 & $FFFF,y
        sta sn_w2 & $FFFF
        lda sn_hi & $FFFF
        asl a
        asl a
        and #$C0
        ora sn_raw+3 & $FFFF,y
        sta sn_w3 & $FFFF
        plp
        rts
        .a16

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
        cmp #SN_CLRSW+1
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
