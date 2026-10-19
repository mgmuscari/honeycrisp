; =====================================================================
; Track reads (trackread; mailbox #12: `import deck` read 1.2 KB/s, one
; disk revolution a sector). A block not in the track buffer reads its
; whole track first, every sector as it passes under the head, into bank
; $00 $7000-$90FF; the block, and the track's others after it, come from
; there. Bank $FF from $E000, between Palimpsest's firmware (fw_end) and
; the bridge ($F000): bank 0 sees it through the language card, so the
; 5.25" half runs in emulation mode under the bridge (rdtrk, through
; pd_sector), and the native half is reached from prodos.s by jsr.
;
; The buffer is one track(-side) of one drive, and only for one disk
; session (pd_begin forgets it: a Disk II can't tell a swapped disk), so
; nothing a program does between sessions can reach it. Within a session
; a write (pd_wblk) forgets the block it writes before writing
; (tc_forget) and reads it back from the drive (tc_dir), as the writer's
; identity check does (pw_ident); pdwrite's pw_watch, a reset (ts_init)
; and a drive switch forget all of it. Whatever the buffer can't give (a
; sector whose checksum failed, a fill whose budget ran out, a wrong
; track), the block reads alone the old way, with all its retries; its
; errors are the old way's. The design doc's "Track reads" (T7).
; =====================================================================
        .assert fw_end <= $FFE000, "Palimpsest's firmware runs into track.s"
        .org $FFE000

TC_BUF   = $7000            ; the track: 5.25" sector s's 256 six-bit values
                            ; at TC_BUF + $200s and its 86 two-bit groups at
                            ; TC_BUF + $200s + $100 (as read: merged when
                            ; served); 3.5" sector s's 704 nibbles at
                            ; TC_BUF + 704s, as their values (translated
                            ; as read; decoded and checked when served)
tc_unit  = $9100            ; the unit whose track it is ($FF: none), and
tc_trk   = $9101            ; which (5.25": 0-34; 3.5": track | side << 7)
tc_ok    = $9102            ; bit s: sector s is in (16 bits)
tf_n     = $9104            ; rdtrk: the fill's address fields left
tf_since = $9105            ; and since its last return (busy)
tc_dir   = $9106            ; nonzero: pd_blk reads from the drive alone
                            ; (pd_wblk's read-back)
tc_spd   = $9107            ; tc_fast: $C036 as it was
tf_cnt   = $9108            ; tf_seek: steps taken (TRKCNT); tf_spin's count
tf_pri   = $9109            ; and the head's place before this step (PRIOR)
tf_to    = $910A            ; and this piece's end
TC_END   = $910B
        .assert TC_BUF + 16 * $200 <= tc_unit && TC_BUF + 12 * 704 <= tc_unit && TC_END <= $C000, "the track buffer in bank $00 (palimpsest-python.md's map)"
        .assert PD_BUF + 512 <= TC_BUF, "the track buffer after the disk's state"
TF_FIELDS = 40              ; a fill's address fields (two and a half turns)
TF_YIELD = 8                ; fields between busy returns, at most (a
                            ; sector each: about 0.1 s between polls)
TF_SOFT  = 3                ; and at a field whose sector is already in
                            ; (its data passes meanwhile: nothing lost)

; ---- 5.25", emulation mode (the bridge's rdtrk, pd_sector) ----------
; An address field of the track wanted has just been read (pd_sec its
; sector). Take its data field into the buffer when the sector isn't in
; yet. Carry clear: done (every sector in, or the fill's fields spent);
; carry set, A = PD_BUSY: back to the caller for KILL and Ctrl-C (the
; fill goes on at the next call: pd_res); carry set, A = 0: the next
; address field.
; Emulation mode, A8 X8, D = 0, DBR = 0. A, X, Y clobbered.
        .a8
        .i8
tf_take:
        dec tf_n
        bne @on
        brl @done               ; (its fields spent: done, whatever is in)
@on:
        inc tf_since
        lda pd_sec
        cmp #16
        bcs @have               ; (no such sector: as one in)
        tax
        jsr tf_bit
        and tc_ok,y
        beq @take
@have:  lda tf_since            ; a sector already in: back now if it has
        cmp #TF_SOFT            ; been a while (its data passes meanwhile)
        bcs @busy
        bra @cont
@take:  jsr find_data           ; (palimpsest.s: within a few nibbles)
        bcs @cont
        lda pd_sec              ; its two-bit groups to page $71 + 2s,
        asl a                   ; then its values to $70 + 2s, as they
        adc #>TC_BUF + 1        ; come (rdblk's loops, the merge left to
        sta bufh                ; tc_merge)
        stz bufl
        ldy #$00
        tya
@aux:   ldx iwmdata
        bpl @aux
        eor gcr_inv,x
        sta (bufl),y
        iny
        cpy #86
        bne @aux
        ldy #$00
        dec bufh
@main:  ldx iwmdata
        bpl @main
        eor gcr_inv,x
        sta (bufl),y
        iny
        bne @main
@ck:    ldx iwmdata
        bpl @ck
        eor gcr_inv,x
        bne @done               ; (a bad checksum: it stays out, and the
                                ; fill ends: a block that needs it reads
                                ; alone, with all of rdblk's retries)
        ldx pd_sec
        jsr tf_bit
        ora tc_ok,y
        sta tc_ok,y
        lda tc_ok
        and tc_ok+1
        cmp #$FF
        beq @done
        lda tf_since
        cmp #TF_YIELD
        bcs @busy
@cont:  lda #$00
        sec
        rts
@busy:  stz tf_since
        lda #PD_BUSY
        sec
        rts
@done:  clc
        rts

; Step the head from pd_ht toward pd_tgt with ProDOS 8's Disk II seek
; (DOS 3.3 RWTS's SEEKABS, as ProDOS 8 keeps it), half track by half
; track: the new position's phase on, ONTBL(y) x 100 us, the old
; position's phase off, OFFTBL(y) x 100 us, where y is the steps taken so
; far or the steps still to take after this one, whichever is fewer, at
; most 8 (the head speeds up, then slows down); at the end 25.6 ms
; (MSWAIT(0)), then the phase off. Cited from the P8 file of GS/OS
; 6.0.4's System.Disk (roms/gsos604_System.Disk.po, SYSTEM/P8, loaded at
; its offset + $9D00): the loop at offset $343B ($D33B), CMP #$09 its
; cap, ONTBL at $3673 ($D373), OFFTBL at $367C ($D37C), MSWAIT at $3685
; ($D385, MONTIME at $D36F); pinned against that file
; (rom.rs prodos_8s_seek_tables_are_tf_seeks). DOS 3.3's own tables are
; 12 long, capped at 12, the last 4 the same $1C: the same steps. No
; step is shorter than P8's, since tf_ms's unit is longer than MSWAIT's
; (106 cycles at 1 MHz to its 101).
; At most TF_SSTEP half tracks a call, each such piece a whole SEEKABS of
; its own (it slows to a stop): the caller polls between (pd_sector).
; Every unit waited counts against the spin-up still owed (pd_mt), as
; MSWAIT's do against DOS's motor time (MONTIME): the head moves while
; the motor comes up to speed.
; Emulation mode, A8 X8, D = 0, DBR = 0. A, X, Y clobbered; X = $60 out.
TF_SSTEP = 16               ; (a piece's worst: 144 ms)
tf_seek:
        lda pd_ht               ; this piece's end: pd_tgt, or TF_SSTEP
        cmp pd_tgt              ; half tracks toward it
        bne @go
        brl @x
@go:
        bcs @dn
        adc #TF_SSTEP           ; (in: carry clear)
        bcs @all
        cmp pd_tgt
        bcc @to
        bra @all
@dn:    sbc #TF_SSTEP           ; (out: carry set)
        bcc @all
        cmp pd_tgt
        bcs @to
@all:   lda pd_tgt
@to:    sta tf_to
        stz tf_cnt              ; (TRKCNT)
@l:     lda pd_ht               ; (CURTRK; PRIOR)
        sta tf_pri
        sec
        sbc tf_to
        beq @end
        bcs @out
        eor #$FF                ; in: the half tracks after this one
        inc pd_ht
        bcc @min
@out:   adc #$FE                ; out: the same
        dec pd_ht
@min:   cmp tf_cnt
        bcc @max
        lda tf_cnt
@max:   cmp #9                  ; (P8's cap)
        bcs @step
        tay
@step:  lda pd_ht               ; the new phase on
        and #$03
        asl a
        ora #$60
        tax
        lda $C081,x
        lda tf_ontbl,y
        jsr tf_ms
        lda tf_pri              ; the old one off
        and #$03
        asl a
        ora #$60
        tax
        lda $C080,x
        lda tf_offtbl,y
        jsr tf_ms
        inc tf_cnt
        bne @l
@end:   lda #$00                ; (the settle: 256 units)
        jsr tf_ms
        lda pd_ht               ; and the phase off
        and #$03
        asl a
        ora #$60
        tax
        lda $C080,x
@x:     ldx #$60
        rts
tf_ontbl:  .byte $01, $30, $28, $24, $20, $1E, $1D, $1C, $1C
tf_offtbl: .byte $70, $2C, $26, $22, $1F, $1E, $1D, $1C, $1C

; A x 100 us (0: 256) by DOS 3.3's MSWAIT loop (106 cycles a unit here),
; each unit taken off pd_mt, the spin-up still owed (not below 0).
; Emulation mode, A8 X8. A, X clobbered; Y kept.
tf_ms:
@u:     ldx #$11
@d:     dex
        bne @d
        ldx pd_mt
        bne @lo
        ldx pd_mt+1
        beq @z                  ; (nothing owed)
        dec pd_mt+1
@lo:    dec pd_mt
@z:     sec
        sbc #$01
        bne @u
        rts

; A piece of the spin-up still owed (pd_mt): up to 3 x 256 units, about
; 80 ms, as each of the old spin-up's 8 waits. The last may wait past
; what is owed (never short of it).
; Emulation mode, A8 X8. A, X clobbered; Y kept; X = $60 out.
tf_spin:
        lda #$03
        sta tf_cnt
@p:     lda pd_mt
        ora pd_mt+1
        beq @x
        lda #$00
        jsr tf_ms
        dec tf_cnt
        bne @p
@x:     ldx #$60
        rts

; A = sector X's bit in its byte of tc_ok, Y = the byte (0, 1).
tf_bit: txa
        lsr a
        lsr a
        lsr a
        tay
        txa
        and #$07
        tax
        lda f:tf_bits,x
        rts
tf_bits: .byte $01, $02, $04, $08, $10, $20, $40, $80

; ---- native (prodos.s pd_blk, pd_wblk, pd_begin) --------------------
        .a16
        .i16
; Block A (< 280) of slot 6 drive 1 into PD_BUF from the track buffer,
; its track read first unless it holds the block's two sectors (rdtrk:
; busy while it fills, then KILL and Ctrl-C, vm_poll). Carry clear:
; PD_BUF holds the block. Carry set: A = 0: not from the buffer (a
; sector failed: the caller reads the block alone, rdblk's way, with its
; retries); else rdtrk's error, which is rdblk's ($28 no disk, $27 the
; track not found).
; Entry A16 I16, DBR = $FF; exit A16 I16. X, Y, t2, t3 clobbered.
tc_blk0:
        pha                     ; (3,s: the block)
        cmp #280
        bcs @no1
        lsr a                   ; its track
        lsr a
        lsr a
        xba                     ; (unit 0 | track << 8: tc_unit, tc_trk)
        cmp f:tc_unit
        beq @same
        sta f:tc_unit           ; (another track: none of it in)
        lda #$0000
        sta f:tc_ok
@same:  lda 1,s
        jsr tc_secs0            ; its two sectors
        pha                     ; (1,s: their bits)
        and f:tc_ok
        cmp 1,s
        beq @have
@fill:  lda 3,s
        jsl BR_RDTRK
        and #$00FF
        cmp #PD_BUSY
        bne @filled
        jsl vm_poll_l
        bra @fill
@filled:
        cmp #$0000
        bne @err
        lda f:tc_ok
        and 1,s
        cmp 1,s
        bne @no2
@have:  jsr tc_fast             ; (the merge waits on nothing: 2.8 MHz)
        lda 3,s
        and #$0007
        jsr tc_phys             ; (A: its first sector, then + 2)
        pha
        ldy #$0000
        jsr tc_merge
        pla
        inc a
        inc a
        ldy #$0100
        jsr tc_merge
        jsr tc_slow
        pla
        pla
        clc
        rts
@err:   ply                     ; (A: the error)
        ply
        sec
        rts
@no2:   pla
@no1:   pla
        lda #$0000
        sec
        rts

; A = the tc_ok bits of block A's two sectors (its physical sectors k'
; and k' + 2, k' = tc_phys(A & 7)).
tc_secs0:
        and #$0007
        jsr tc_phys
        tax
        lda #$0005              ; (bits k' and k' + 2: %101 << k')
@s:     dex
        bmi @x
        asl a
        bra @s
@x:     rts

; A = the physical sector of the first half of a track's block A (0-7):
; ProDOS's skew, as rdblk's: 4A for A < 4, else 4(A - 4) + 1.
tc_phys:
        asl a
        asl a
        cmp #$0010
        bcc @x
        sbc #$000F
@x:     rts

; Sector A of the buffered 5.25" track into PD_BUF + Y (0 or 256): its
; 256 values, each shifted up two, with the two bits from its group put
; back in reversed (rdblk's merge: value y takes group y mod 86's bits
; 2(y div 86) and 2(y div 86) + 1). The buffer is only read, so a sector
; serves again.
; Entry A16 I16; exit A16 I16, DBR as on entry. A, X, Y, t2, t3 clobbered.
tc_merge:
        phb
        xba                     ; t2: the sector's offset, $200s
        asl a
        and #$FE00
        sta t2
        tya                     ; t3 := PD_BUF + Y - $200s: the store's
        clc                     ; (t3),y for the read's y = $200s + i
        adc #PD_BUF_L & $FFFF
        sec
        sbc t2
        sta t3
        pea $0000               ; (DBR = $00: the buffer and PD_BUF)
        plb
        plb
        ldy t2
        tya                     ; t2: each pass's end ($200s + 86, 172,
        clc                     ; 256)
        adc #86
        sta t2
        lda #$0000              ; (B = 0: tax takes the group's byte)
        M8
@p0:    lda TC_BUF + $100,y     ; group y mod 86, its bits 0 and 1
        tax
        lda TC_BUF,y
        asl a
        asl a
        ora f:tc_rev0,x
        sta (t3),y
        iny
        cpy t2
        bne @p0
        M16
        tya
        adc #86 - 1             ; (carry set: cpy's equal)
        sta t2
        lda #$0000
        M8
@p1:    lda TC_BUF + $100 - 86,y ; its bits 2 and 3
        tax
        lda TC_BUF,y
        asl a
        asl a
        ora f:tc_rev1,x
        sta (t3),y
        iny
        cpy t2
        bne @p1
        M16
        tya
        adc #84 - 1
        sta t2
        lda #$0000
        M8
@p2:    lda TC_BUF + $100 - 172,y ; its bits 4 and 5
        tax
        lda TC_BUF,y
        asl a
        asl a
        ora f:tc_rev2,x
        sta (t3),y
        iny
        cpy t2
        bne @p2
        M16
        plb
        rts

; A group's two bits for a value, reversed (bit 2p to bit 1, bit 2p + 1
; to bit 0), for each six-bit group g: tc_revp[g].
tc_rev0:
        .byte $00, $02, $01, $03, $00, $02, $01, $03, $00, $02, $01, $03, $00, $02, $01, $03
        .byte $00, $02, $01, $03, $00, $02, $01, $03, $00, $02, $01, $03, $00, $02, $01, $03
        .byte $00, $02, $01, $03, $00, $02, $01, $03, $00, $02, $01, $03, $00, $02, $01, $03
        .byte $00, $02, $01, $03, $00, $02, $01, $03, $00, $02, $01, $03, $00, $02, $01, $03
tc_rev1:
        .byte $00, $00, $00, $00, $02, $02, $02, $02, $01, $01, $01, $01, $03, $03, $03, $03
        .byte $00, $00, $00, $00, $02, $02, $02, $02, $01, $01, $01, $01, $03, $03, $03, $03
        .byte $00, $00, $00, $00, $02, $02, $02, $02, $01, $01, $01, $01, $03, $03, $03, $03
        .byte $00, $00, $00, $00, $02, $02, $02, $02, $01, $01, $01, $01, $03, $03, $03, $03
tc_rev2:
        .byte $00, $00, $00, $00, $00, $00, $00, $00, $00, $00, $00, $00, $00, $00, $00, $00
        .byte $02, $02, $02, $02, $02, $02, $02, $02, $02, $02, $02, $02, $02, $02, $02, $02
        .byte $01, $01, $01, $01, $01, $01, $01, $01, $01, $01, $01, $01, $01, $01, $01, $01
        .byte $03, $03, $03, $03, $03, $03, $03, $03, $03, $03, $03, $03, $03, $03, $03, $03

; The buffer forgotten, and pd_blk's reads through it again (pd_begin,
; pw_watch, ts_init: a raise in pd_wblk's read-back leaves tc_dir set).
; Entry A16; exit A16. A clobbered.
tc_none:
        lda #$FFFF
        sta f:tc_unit
        lda #$0000
        sta f:tf_since          ; (and tc_dir)
        rts
        LONG tc_none_l, tc_none

; Block A of unit pd_unit forgotten, if the buffer holds its track (a
; write's, before it writes: pd_wblk).
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
tc_forget:
        pha
        lda f:pd_unit
        and #$00FF
        bne @s35
        lda 1,s
        lsr a
        lsr a
        lsr a
        xba
        cmp f:tc_unit
        bne @x
        pla
        jsr tc_secs0
        bra @clr
@s35:   lda 1,s                 ; a 3.5" block: its sector of its track-side
        cmp #SN_BLOCKS          ; (sn_map's request)
        bcs @x
        jsr sn_map
        sta 1,s
        lda f:pd_unit
        and #$00FF
        sta t3
        lda 1,s
        xba
        and #$FF00
        ora t3
        cmp f:tc_unit
        bne @x
        pla
        xba
        jsr tf_bit35
        bra @clr
@x:     pla
        rts
@clr:   eor #$FFFF
        and f:tc_ok
        sta f:tc_ok
        rts

; ---- 3.5", native (prodos.s pd_blk's 3.5" path) ----------------------
TF35_FIELDS = 30            ; a fill's address fields (two and a half turns
                            ; of a 12-sector track)
TC_BUF_L = $007000          ; (TC_BUF, long: mvn's bank)

; Block of request A (sn_map's: track | side << 7 | sector << 8) of the
; session's 3.5" drive (pd_unit 1, 2; sn_open done) into PD_BUF from the
; track buffer, its track-side read first unless the buffer holds the
; sector (tf35: busy while it seeks or fills, then KILL and Ctrl-C,
; vm_poll). Carry clear: PD_BUF holds the block. Carry set: A = 0: not
; from the buffer (its data field failed its checksum, another track or
; side under the head, the fill's fields spent: the caller reads it
; alone, sn_rdts's way, with its retries and recal); else sn_rdsec's
; error ($28 no disk, $27 the motor not running or nothing readable).
; Entry A16 I16, DBR = $FF; exit A16 I16, DBR = $FF. X, Y, t2, t3
; clobbered.
tc_blk35:
        pha                     ; (1,s: the request)
        lda f:pd_unit           ; (unit | track-side << 8: tc_unit, tc_trk)
        and #$00FF
        sta t3
        lda 1,s
        xba
        and #$FF00
        ora t3
        cmp f:tc_unit
        beq @same
        sta f:tc_unit
        lda #$0000
        sta f:tc_ok
@same:  lda 1,s
        xba
        jsr tf_bit35
        and f:tc_ok
        bne @have
        M8
        lda #TF35_FIELDS
        sta f:tf_n
        lda #$00
        sta f:tf_since
        M16
@fill:  lda 1,s
        jsr tf35
        bcc @filled
        cmp #$0001
        bne @err
        jsl vm_poll_l
        bra @fill
@filled:
        lda 1,s
        xba
        jsr tf_bit35
        and f:tc_ok
        beq @no
@have:  lda 1,s                 ; the sector's nibbles to sn_raw, decoded
        xba                     ; and checked there (sony.s sn_decode)
        and #$000F
        M8
        sta f:sn_want
        M16
        jsr tc_mul704
        clc
        adc #TC_BUF & $FFFF
        tax
        ldy #sn_raw & $FFFF
        lda #SN_NRAW - 1
        mvn TC_BUF_L, sn_raw
        phk                     ; (mvn left DBR = $03)
        plb
        M8
        jsr sn_decv             ; (translated as read: tf_field)
        M16
        bcs @bad
        ldx #(sn_dat + 12) & $FFFF ; the block to PD_BUF
        ldy #PD_BUF_L & $FFFF
        lda #511
        mvn sn_dat, PD_BUF_L
        phk
        plb
        pla
        clc
        rts
@bad:   lda 1,s                 ; (a bad checksum: out of the buffer)
        xba
        jsr tf_bit35
        eor #$FFFF
        and f:tc_ok
        sta f:tc_ok
@no:    pla
        lda #$0000
        sec
        rts
@err:   ply
        sec
        rts

; A = the tc_ok bit of sector A & 15.
; Entry A16 I16; exit A16 I16. X clobbered.
tf_bit35:
        and #$000F
        tax
        lda #$0001
@s:     dex
        bmi @x
        asl a
        bra @s
@x:     rts

; A = (A & 15) x 704: a 3.5" sector's place in the buffer.
; Entry A16; exit A16. t3 clobbered.
tc_mul704:
        and #$000F
        asl a                   ; 704 = 11 x 64
        asl a
        asl a
        asl a
        asl a
        asl a
        sta t3                  ; (x 64)
        asl a
        asl a                   ; (x 256)
        clc
        adc t3                  ; (x 320)
        asl a                   ; (x 640)
        clc
        adc t3                  ; (x 704)
        rts

; The fill: seek to request A's track (sn_seek: busy at its yields), then
; on its side each address field's sector the buffer lacks has its 704
; data nibbles taken into the buffer as they pass (sn_field's loop), until
; every sector of the track is in, or tf_n fields have passed, or a field
; shows another track or side (the head's place then not known: sn_trk =
; $FF; the block reads alone, and sn_rdts recals). A = 1, carry set: busy
; (a seek's yield, or TF_YIELD fields: KILL and Ctrl-C between); carry
; clear: done (tc_blk35 looks at tc_ok); carry set, A = $28 (no disk) or
; $27 (the motor not running, or nothing readable), as sn_rdsec's.
; Entry A16 I16, DBR = $FF; exit A16 I16. A, X, Y, t2, t3 clobbered.
tf35:
        pha                     ; (1,s: the request)
        and #$007F
        jsr sn_seek
        bcc @at
        ply
        rts                     ; (busy, or the seek's error)
@at:    lda #SN_CSTIN           ; a disk in (low)? else $28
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
@run:   lda 1,s                 ; t2: the sectors on the track
        and #$007F
        jsr sn_spt
        sta t2
        lda 1,s                 ; the side (0, 1)
        and #$0080
        asl a
        xba
        M8
        sta f:sn_side
        jsr sn_lines            ; (register = the side: SEL the head)
        lda f:$00C0EE           ; Q7L,
        lda f:$00C0EC           ; Q6L: read mode
        M16
        ldx #$0000
        ldy #SN_PLOUT
        M8
        bra @find
@none:  M16                     ; nothing readable: sn_rdsec's $27
        pla
        lda #$0027
        sec
        rts
        .a8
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
        phx                     ; (the poll budget: 1,s Y, 3,s X; 5,s the
        phy                     ; request)
        jsr sn_take5
        bcc @took
        brl @nhdr
@took:  jsr sn_hdrv
        lda f:sn_hdr
        eor f:sn_hdr+1
        eor f:sn_hdr+2
        eor f:sn_hdr+3
        cmp f:sn_hdr+4
        beq @ck5
        brl @nhdr               ; (a damaged field: the next)
@ck5:
        lda f:sn_hdr+2          ; the track, its bit 6 the side byte's bit 0
        and #$01
        beq @t6
        lda #$40
@t6:    ora f:sn_hdr
        sta f:sn_tk
        lda 5,s                 ; (the request's track)
        and #$7F
        cmp f:sn_tk
        beq @trk
        brl @wrong
@trk:   lda f:sn_hdr+2          ; the side: bit 5
        and #$20
        beq @s0
        lda #$01
@s0:    cmp f:sn_side
        beq @side
        brl @wrong
@side:  M16                     ; (to the data mark first: an address
        lda f:sn_hdr+1          ; field's gap is about 7 nibbles, 300
        and #$00FF              ; cycles, so only lookups before sn_mark)
        cmp t2
        bcs @had                ; (no such sector: as one in)
        asl a
        tax
        lda f:tc_bits16,x
        and f:tc_ok
        bne @had
        lda f:tc_offs,x         ; take it: its nibbles to TC_BUF + 704s
        pha
        clc
        adc #SN_NRAW
        sta t3                  ; (t3: where it ends)
        M8
        jsr sn_mark             ; D5 AA AD, within SN_MPOLL polls
        M16
        plx                     ; (X: where it starts)
        bcs @miss
        M8
        jsr tf_field
        M16
        bcs @miss
        lda f:sn_hdr+1          ; in
        and #$00FF
        asl a
        tax
        lda f:tc_bits16,x
        ora f:tc_ok
        sta f:tc_ok
        lda #$FFFF              ; every sector of the track in? done
        ldx t2
@all:   asl a
        dex
        bne @all
        ora f:tc_ok
        cmp #$FFFF
        beq @end
        jsr tf_count            ; (one of the fill's fields)
        bcs @end
        cmp #TF_YIELD
        bcs @busy
        bra @nhdr
@miss:  jsr tf_count
        bcs @end
        bra @nhdr
@had:   jsr tf_count            ; a sector in already: back now if it has
        bcs @end                ; been a while (its data passes meanwhile)
        cmp #TF_SOFT
        bcs @busy
@nhdr:  M8
        ply
        plx
        brl @find
@wrong: M16                     ; another track or side: its place not
        jsr sn_x                ; known (sn_rdts recals); done
        M8
        lda #$FF
        sta f:sn_trk,x
@end:   M16
        ply
        plx
        pla
        clc
        rts
@busy:  M8
        lda #$00
        sta f:tf_since
        M16
        ply
        plx
        pla
        lda #$0001
        sec
        rts

; One of tf35's fields counted: tf_n down, tf_since up. Carry set: the
; fill's fields spent; else carry clear, A = tf_since.
; Entry A16; exit A16.
tf_count:
        M8
        lda f:tf_n
        dec a
        sta f:tf_n
        beq @x
        lda f:tf_since
        inc a
        sta f:tf_since
        M16
        and #$00FF
        clc
        rts
@x:     M16
        sec
        rts

; Each sector's bit in tc_ok, and a 3.5" sector's place in the buffer
; (704 s): tables, so tf35 reaches a data mark in time.
tc_bits16:
        .word $0001, $0002, $0004, $0008, $0010, $0020, $0040, $0080
        .word $0100, $0200, $0400, $0800, $1000, $2000, $4000, $8000
tc_offs:
        .word 0, 704, 1408, 2112, 2816, 3520, 4224, 4928, 5632, 6336, 7040, 7744

; The data field's SN_NRAW nibbles into the buffer, from X to t3, each
; translated to its value as it comes (gcr_inv, Palimpsest's table, with
; DBR = $FF): sony.s sn_field's loop with sn_decode's translation in it,
; so serving a sector skips that pass (sn_decv). 34 cycles a nibble when
; it is waiting, of the 45 a nibble takes at 2.8 MHz. Carry set when
; SN_NWAIT polls find no nibble.
; Entry A8 I16, DBR = $FF; exit A8 I16. A (B = 0), X, Y clobbered.
SN_NWAIT = 2048             ; (a nibble is under 10 polls)
        .a8
tf_field:
        lda #$00                ; (B = 0: tay takes the nibble)
        xba
@n:     ldy #SN_NWAIT
@w:     lda f:$00C0EC
        bmi @g
        dey
        bne @w
        sec
        rts
@g:     tay
        lda gcr_inv & $FFFF,y
        sta f:TC_BUF_L,x
        inx
        cpx t3
        bne @n
        clc
        rts
        .a16

; A 3.5" read of unit pd_unit: a track the buffer holds of another unit
; forgotten (a drive switch).
; Entry A16 I16; exit A16 I16. A clobbered.
tc_unit35:
        lda f:tc_unit
        eor f:pd_unit
        and #$00FF
        beq @x
        jsr tc_none
@x:     rts

; pdwrite.s's identity check (pw_ident0) with every read from the drive,
; never the buffer: a disk swapped within a session (a Disk II senses no
; swap: audit A3, a swap mid-write) must read as the other disk it is.
; Entry A16 I16; exit A16 I16, as pw_ident0 (A and carry kept).
pw_ident:
        M8
        lda #$01
        sta f:tc_dir
        M16
        jsr pw_ident0
        php
        pha
        M8
        lda #$00
        sta f:tc_dir
        M16
        pla
        plp
        rts

; The CPU at 2.8 MHz while the 5.25" motor runs, for work that waits on
; nothing (tc_merge, pd_copy): $C036's slot 6 motor detect (bit 2) off,
; the register kept in tc_spd; tc_slow puts it back. Nothing between the
; two polls or raises, and a reset writes $C036 afresh (palimpsest.s),
; so the 1 MHz the disk's own timing needs is back before any of it.
; Entry A16; exit A16. A clobbered.
tc_fast:
        M8
        lda f:$00C036
        sta f:tc_spd
        and #$FB
        sta f:$00C036
        M16
        rts
tc_slow:
        M8
        lda f:tc_spd
        sta f:$00C036
        M16
        rts

; ---- prodos.s pd_read's copy and newlines (moved here: bank $FF below
; $C100 is full) ---------------------------------------------------------
; PD_BUF's first min(pd_left, 512) bytes to [p0] + pd_put; both moved on.
; A word at a time; an odd last byte alone (nothing past it is written).
; Entry A16 I16; exit A16 I16. A, X, Y, t3 clobbered.
pd_copy:
        jsr tc_fast             ; (2.8 MHz under the 5.25" motor: tc_fast)
        lda f:pd_left
        cmp #512
        bcc @n
        lda #512
@n:     pha                     ; 1,s: how many
        lsr a
        sta t3                  ; (the words)
        lda f:pd_put
        tay
        ldx #$0000
        lda t3
        beq @odd
@w:     lda f:PD_BUF_L,x
        sta [p0],y
        inx
        inx
        iny
        iny
        dec t3
        bne @w
@odd:   lda 1,s
        lsr a
        bcc @end
        lda f:PD_BUF_L,x
        M8
        sta [p0],y
        M16
        iny
@end:   tya
        sta f:pd_put
        lda f:pd_left
        sec
        sbc 1,s
        sta f:pd_left
        pla
        jmp tc_slow

; [p0], pd_left bytes: CR LF and a lone CR become LF; pd_left = the new
; length. A scan for the first CR first (none: nothing moves, the usual
; case); from there, the conversion.
; Entry A16 I16; exit A16 I16. A, X, Y, t3 clobbered.
pd_newlines:
        lda f:pd_left
        sta t3
        ldy #$0000
        M8
@s:     cpy t3
        bcs @none
        lda [p0],y
        iny
        cmp #13
        bne @s
        M16
        dey                     ; (the CR: X reads, Y writes, from it)
        tyx
        bra @l
@none:  M16
        rts
@l:     txa
        cmp f:pd_left
        bcs @end
        phy
        txy
        lda [p0],y
        ply
        and #$00FF
        inx
        cmp #13
        bne @put
        txa                     ; CR: and an LF after it goes
        cmp f:pd_left
        bcs @lf
        phy
        txy
        lda [p0],y
        ply
        and #$00FF
        cmp #10
        bne @lf
        inx
@lf:    lda #10
@put:   M8
        sta [p0],y
        M16
        iny
        bra @l
@end:   tya
        sta f:pd_left
        rts

        .assert * <= $FFF000, "track.s runs into the bridge"
