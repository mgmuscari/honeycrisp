; =====================================================================
; ProDOS, writing: the volume bitmap (hd-writer). Bank $FF, after
; serial.s, below the bridge: moved out of pdwrite.s for bank $FF's room
; (mailbox #2). Same bank as pdwrite.s, so reached by plain jsr, with
; DBR = $FF as there; its rules are pdwrite.s's header's.
; =====================================================================
        .a16
        .i16

        LONG pw_vol_l, pw_vol

pw_bits: .byte $80, $40, $20, $10, $08, $04, $02, $01

; pw_alloc: A blocks (1 to PW_NMAX) of unit pd_unit's volume, marked
; used in its bitmap and the bitmap written (pd_wblk: read back), their
; numbers in pw_new: the first free ones after the bitmap, as ProDOS
; takes them. Carry clear, A = 0. Carry set, A = $53 (a count past
; 1 to PW_NMAX), $48 (fewer free: nothing written), $5A (a header or
; bitmap that can't be: pw_vol, pw_sane; nothing written), or pd_blk's
; and pd_wblk's errors.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
pw_alloc:
        cmp #PW_NMAX+1
        bcs @parm
        cmp #$0000
        beq @parm
        sta f:pw_n
        jsr pw_bitmap           ; the header, then the bitmap, in PD_BUF
        bcc @go
        rts
@go:    lda #$0000
        sta f:pw_got
        lda f:pw_bmap
        inc a
        sta f:pw_k
@scan:  lda f:pw_k
        cmp f:pw_tot
        bcs @full
        jsr pw_mask             ; X: its byte; A: its bit (set: free)
        M8
        and f:PD_BUF_L,x
        M16
        and #$00FF
        beq @next
        lda f:pw_got            ; free: one
        asl a
        tax
        lda f:pw_k
        sta f:pw_new,x
        lda f:pw_got
        inc a
        sta f:pw_got
        cmp f:pw_n
        beq @mark
@next:  lda f:pw_k
        inc a
        sta f:pw_k
        bra @scan
@full:  lda #$0048              ; (PD_BUF as read: nothing written)
        sec
        rts
@parm:  lda #$0053
        sec
        rts
@mark:  lda #$0000              ; each one used (its bit clear)
        sta f:pw_i
@m:     lda f:pw_i
        asl a
        tax
        lda f:pw_new,x
        jsr pw_mask
        M8
        eor #$FF
        and f:PD_BUF_L,x
        sta f:PD_BUF_L,x
        M16
        lda f:pw_i
        inc a
        sta f:pw_i
        cmp f:pw_n
        bne @m
        lda f:pw_bmap           ; and the bitmap written
        jmp pd_wblk

; pw_free: the A blocks in pw_new (1 to PW_NMAX) marked free in unit
; pd_unit's bitmap, and the bitmap written. Each must be past the bitmap
; and inside the volume, all checked before any is touched: $5A,
; nothing written. A block free already stays free. Carry and A as
; pw_alloc's.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
pw_free:
        cmp #PW_FREEMAX+1
        bcs @parm
        cmp #$0000
        beq @parm
        sta f:pw_n
        jsr pw_bitmap
        bcc @chk
        rts
@chk:   lda #$0000
        sta f:pw_i
@c:     lda f:pw_i
        asl a
        tax
        lda f:pw_new,x
        cmp f:pw_tot            ; inside the volume,
        bcs @bad
        cmp f:pw_bmap           ; and past the bitmap
        beq @bad
        bcc @bad
        lda f:pw_i
        inc a
        sta f:pw_i
        cmp f:pw_n
        bne @c
        lda #$0000              ; then each one's bit set
        sta f:pw_i
@f:     lda f:pw_i
        asl a
        tax
        lda f:pw_new,x
        jsr pw_mask
        M8
        ora f:PD_BUF_L,x
        sta f:PD_BUF_L,x
        M16
        lda f:pw_i
        inc a
        sta f:pw_i
        cmp f:pw_n
        bne @f
        lda f:pw_bmap
        jmp pd_wblk
@bad:   lda #$005A              ; (PD_BUF as read: nothing written)
        sec
        rts
@parm:  lda #$0053
        sec
        rts

; The volume's bitmap in PD_BUF, after pw_vol's header, checked by
; pw_sane. Carry clear; carry set, A = the error.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
pw_bitmap:
        jsr pw_vol
        bcc @rd
        rts
@rd:    lda f:pw_bmap
        jsr pd_blk
        bcc @ok
        lda f:pd_ferr
        rts
@ok:    jmp pw_sane

; The volume header (block 2 of unit pd_unit) into pw_tot, pw_bmap and
; pw_nb. Carry set, A = $5A when it can't be the volume's: its storage
; type not $F; a total other than the drive's (280 blocks on unit 0,
; 1,600 on 1 and 2) or, on a hard disk (SC_FIRST up), other than its
; bound (sc_sz: equal when the total is at most the partition's usable
; size, lead #8); or its bitmap's blocks,
; pw_nb = ceil(total / 4096) from pw_bmap, starting before block 3 or
; running past the total (hd-writer U1); or pd_blk's error.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
pw_vol:
        lda #2
        jsr pd_blk
        bcc @rd
        lda f:pd_ferr
        rts
@rd:    lda f:PD_BUF_L+4        ; storage type $F: a volume directory header
        and #$00F0
        cmp #$00F0
        bne @bad
        lda f:PD_BUF_L+4+$23    ; the bitmap's first block,
        sta f:pw_bmap
        lda f:PD_BUF_L+4+$25    ; and the total: the drive's
        sta f:pw_tot
        lda f:pd_unit
        and #$00FF
        cmp #SC_FIRST
        bcc @fl
        sbc #SC_FIRST           ; (a hard disk: its partition's, sc_sz)
        asl a
        tax
        lda f:sc_sz,x
        bra @cmp
@fl:    tax
        lda #280
        cpx #$0000
        beq @cmp
        lda #SN_BLOCKS
@cmp:   cmp f:pw_tot
        bne @bad
        dec a                   ; pw_nb: (total - 1) / 4096 + 1
        xba
        and #$00FF
        lsr a
        lsr a
        lsr a
        lsr a
        inc a
        sta f:pw_nb
        lda f:pw_bmap           ; from block 3, all inside the volume
        cmp #3
        bcc @bad
        clc
        adc f:pw_nb
        bcs @bad
        dec a                   ; (its last block)
        cmp f:pw_tot
        bcs @bad
        clc
        rts
@bad:   lda #$005A
        sec
        rts

; ---- the hard disks' partitions (hd-writer, reviewer #2.4) -----------
; The card doesn't bound a block to its partition (verifier #6): a block
; past one is the next one's. So each unit's size is read once a reset
; (sc_scan: sc_unit, sc_none) and every block is checked against it
; before the card is called (sc_inpart).

; Unit A (a hard disk the card has): its bound into sc_sz (lead #8):
; the partition's usable size, min(size, 65,535) (sc_size); its name
; read (vt_read, inside that); then, for a ProDOS volume, its header's
; total when less, so every block at or past the volume's total is $2D
; and pw_vol takes a total equal to the bound (one at most the usable
; size). A failed STATUS: 0, nothing reached.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
sc_unit:
        pha                     ; (1,s: the unit)
        jsr pd_setunit
        jsr sc_size
        bcc @k
        lda #$0000
@k:     pha                     ; (1,s: its size; 3,s: the unit)
        lda 3,s
        jsr sc_szat
        pla
        sta f:sc_sz,x
        lda 1,s
        jsr vt_read
        lda #2                  ; (block 2 as vt_read read it: no read)
        jsr pd_blk
        bcs @x
        lda f:PD_BUF_L+4
        and #$00F0
        cmp #$00F0
        bne @x
        lda 1,s
        jsr sc_szat
        lda f:PD_BUF_L+4+$25    ; the volume's total, if less
        cmp f:sc_sz,x
        bcs @x
        sta f:sc_sz,x
@x:     pla
        rts

; Unit A (one the card hasn't): size 0; then vt_off's X.
; Entry A16 I16; exit A16 I16. A, X clobbered.
sc_none:
        pha
        jsr sc_szat
        lda #$0000
        sta f:sc_sz,x
        pla
        jmp vt_off

; X = hard-disk unit A's offset in sc_sz.
; Entry A16 I16; exit A16 I16.
sc_szat:
        sec
        sbc #SC_FIRST
        asl a
        tax
        rts

; Block A inside hard-disk unit pd_unit's partition: carry clear, A
; kept; carry set, A = $2D (past it).
; Entry A16 I16; exit A16 I16. X clobbered.
sc_inpart:
        pha
        lda f:pd_unit
        and #$00FF
        jsr sc_szat
        pla
        cmp f:sc_sz,x
        bcs @out
        rts
@out:   lda #$002D
        rts

; Hard-disk unit pd_unit's size in blocks (sc_stat). Carry clear, A =
; the blocks ($FFFF for more: ProDOS reaches no further); carry set: the
; call failed.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
sc_size:
        jsr sc_stat
        bne @no
        lda f:sp_st+3
        and #$00FF
        bne @big
        lda f:sp_st+1
        clc
        rts
@big:   lda #$FFFF
        clc
        rts
@no:    sec
        rts

; Hard-disk unit pd_unit's STATUS (code 0: its list in sp_st, the general
; status byte first, then its blocks, 3 bytes). A = 0 (Z set), or the
; card's error.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
sc_stat:
        M8
        lda #$00
        sta f:sp_cmd
        sta f:sp_pl+4           ; (code 0: the device's status)
        lda #$03
        sta f:sp_pl
        lda f:pd_unit
        sec
        sbc #SC_FIRST-1         ; (unit 3 is the card's unit 1)
        sta f:sp_pl+1
        lda #<sp_st
        sta f:sp_pl+2
        lda #>sp_st
        sta f:sp_pl+3
        M16
        jsl BR_SPCALL
@res:   and #$00FF
        rts

; pd_wprot's: carry clear when pd_unit isn't a hard disk; else carry set,
; A = 0, $2B (its status says write-protected: bit 2) or the card's
; error. Nothing is written.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
sc_wprot:
        lda f:pd_unit
        and #$00FF
        cmp #SC_FIRST
        bcc @x
        jsr sc_stat
        bne @r
@st:    lda f:sp_st
        and #$0004
        beq @r
        lda #$002B
@r:     sec
@x:     rts

; pd_wblk's, for a hard disk: PD_BUF to block A of unit pd_unit, by the
; card's WRITE BLOCK. Past the partition: $2D, the card not called
; (sc_inpart, #2.4); write-protected (its status, sc_wprot): $2B, before
; any write. A = 0, or the error (pd_wblk reads the block back after).
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
sc_wrblk:
        jsr sc_inpart
        bcs @x
        pha
        jsr sc_wprot
        cmp #$0000
        beq @w
        plx
@x:     rts
@w:     M8
        lda #$02                ; WRITE BLOCK
        sta f:sp_cmd
        lda #$03
        sta f:sp_pl
        lda f:pd_unit
        sec
        sbc #SC_FIRST-1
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
        rts

; The bitmap in PD_BUF can be this volume's: every block to the bitmap's
; own (the boot blocks, the volume directory, the bitmap) marked used.
; Carry clear; carry set, A = $5A.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
pw_sane:
        lda #$0000
        sta f:pw_k
@l:     lda f:pw_k
        jsr pw_mask
        M8
        and f:PD_BUF_L,x
        M16
        and #$00FF
        bne @bad
        lda f:pw_k
        cmp f:pw_bmap
        beq @ok
        inc a
        sta f:pw_k
        bra @l
@ok:    clc
        rts
@bad:   lda #$005A
        sec
        rts

; Block A's bit in a one-block bitmap: X = its byte (A / 8), A = its
; mask (bit 7 the first block of the byte).
; Entry A16 I16; exit A16 I16. Y clobbered.
pw_mask:
        pha
        lsr a
        lsr a
        lsr a
        tax
        pla
        and #$0007
        tay
        lda pw_bits & $FFFF,y   ; (DBR = $FF)
        and #$00FF
        rts

; pw_need blocks free on the handle's volume (a 'w' open's first
; allocation, U12, audit A5: save() counts first), pw_need consumed. 0:
; not counted. Carry clear; carry set, A = $48 (nothing written), or
; pw_bitmap's error.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
pw_room:
        lda f:pw_need
        bne @count
        clc
        rts
@count: sta f:pw_n              ; (pw_bitmap keeps pw_n)
        lda #$0000
        sta f:pw_need
        jsr pw_bitmap
        bcc @go
        rts
@go:    lda #$0000
        sta f:pw_got
        lda f:pw_bmap
        inc a
        sta f:pw_k
@l:     lda f:pw_k
        cmp f:pw_tot
        bcs @end
        jsr pw_mask
        M8
        and f:PD_BUF_L,x
        M16
        and #$00FF
        beq @n
        lda f:pw_got
        inc a
        sta f:pw_got
@n:     lda f:pw_k
        inc a
        sta f:pw_k
        bra @l
@end:   lda f:pw_got
        cmp f:pw_n
        bcs @ok
        lda #$0048
        sec
        rts
@ok:    clc
        rts

; Block A marked used in the bitmap in PD_BUF? Carry clear; carry set
; when free (or past the volume).
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
pw_used:
        cmp f:pw_tot
        bcs @no
        jsr pw_mask
        M8
        and f:PD_BUF_L,x
        M16
        and #$00FF
        bne @no
        clc
        rts
@no:    sec
        rts

        .assert * <= $FFF000, "pdbitmap.s runs into the bridge"
