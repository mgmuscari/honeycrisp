; =====================================================================
; Track reads, the 5.25" half (trackread): emulation mode under the
; bridge (rdtrk, through pd_sector), as bridge.s is, so its operands are
; bank 0's with DBR = 0 (the operand lint treats it as bridge.s, and
; src/rom.rs track_emu_runs_with_dbr_0 pins DBR = 0 at its entries).
; Assembled right after track.s, in bank $FF below the bridge, seen from
; bank 0 through the language card. track.s has the buffer's layout.
; =====================================================================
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
        .a16
        .i16

        .assert * <= $FFF000, "track.s and track_emu.s run into the bridge"
