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
; used in its bitmap, their numbers in pw_new: the first free ones after
; the bitmap's last block, as ProDOS takes them (ascending, bitmap block
; by bitmap block). Each bitmap block touched is written (pd_wblk: read
; back) in ascending order before the return: a cut between two leaks
; the ones marked, never frees anything (hd-writer U2); so does a failed
; write after the first (those marked leak, unlisted: reviewer #2.5).
; Carry clear,
; A = 0. Carry set, A = $53 (a count past 1 to PW_NMAX), $48 (fewer
; free: nothing written), $5A (a header or bitmap that can't be:
; pw_vol, pw_sane; nothing written), or pd_blk's and pd_wblk's errors.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
pw_alloc:
        cmp #PW_NMAX+1
        bcs @parm
        cmp #$0000
        beq @parm
        sta f:pw_n
        jsr pw_bitmap           ; the header, then the bitmap checked
        bcc @go
        rts
@go:    lda #$0000
        sta f:pw_got
        jsr pw_first
@scan:  lda f:pw_k
        cmp f:pw_tot
        bcs @full
        jsr pw_bit              ; X: its byte; A: its bit (set: free)
        bcs @x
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
@full:  lda #$0048              ; (nothing written)
        sec
@x:     rts
@parm:  lda #$0053
        sec
        rts
@mark:  lda #$0000              ; each one used (its bit clear)
        jmp pw_apply

; pw_free: the A blocks in pw_new (1 to PW_FREEMAX) marked free in unit
; pd_unit's bitmap. Each must be past the bitmap's last block and inside
; the volume, all checked before any is touched: $5A, nothing written.
; Then bitmap block by bitmap block, ascending, each touched written
; once (pw_apply). A block free already stays free. Carry and A as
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
        jsr pw_inside
        bcs @x
        lda f:pw_i
        inc a
        sta f:pw_i
        cmp f:pw_n
        bne @c
        lda #$0001              ; then each one's bit set (pw_new's)
        jmp pw_apply
@parm:  lda #$0053
        sec
@x:     rts

; Block A a data block of the volume pw_vol read: inside it, past the
; bitmap's last block. Carry clear; carry set, A = $5A.
; Entry A16 I16; exit A16 I16.
pw_inside:
        cmp f:pw_tot
        bcs @bad
        pha
        lda f:pw_bmap
        clc
        adc f:pw_nb
        dec a                   ; (the bitmap's last block: below A)
        cmp 1,s
        pla                     ; (carry kept)
        bcc @ok
@bad:   lda #$005A
        sec
        rts
@ok:    clc
        rts

; pw_k := the volume's first data block (pw_bmap + pw_nb).
; Entry A16 I16; exit A16 I16.
pw_first:
        lda f:pw_bmap
        clc
        adc f:pw_nb
        sta f:pw_k
        rts

; The pw_n blocks in pw_new (A bit 1 clear) or pw_tk (set), checked
; already, marked used (A bit 0 clear) or free (set), one bitmap block at a time,
; ascending: each one touched is written (pd_wblk) before the next is
; read, so a cut between two writes leaves whole bitmap blocks, old or
; new. Carry clear, A = 0; carry set, A = pd_blk's or pd_wblk's error.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
pw_apply:
        sta f:pw_op
        lda #$0000
        sta f:pw_j
@blk:   lda #$0000
        sta f:pw_i
@l:     lda f:pw_i
        asl a
        tax
        lda f:pw_op
        and #$0002
        beq @new
        lda f:pw_tk,x
        bra @got
@new:   lda f:pw_new,x
@got:   pha
        xba                     ; its bitmap block: this one?
        lsr a
        lsr a
        lsr a
        lsr a
        and #$000F
        eor f:pw_j
        beq @this
        pla
        bra @n
@this:  pla
        jsr pw_bit
        bcs @x
        sta f:pw_s1             ; (its mask)
        lda #$0001
        sta f:pw_bmd
        lda f:pw_op
        and #$0001
        bne @set
        M8
        lda f:pw_s1
        eor #$FF
        and f:PD_BUF_L,x
        bra @put
@set:   M8
        lda f:pw_s1
        ora f:PD_BUF_L,x
@put:   sta f:PD_BUF_L,x
        M16
@n:     lda f:pw_i
        inc a
        sta f:pw_i
        cmp f:pw_n
        bne @l
        jsr pw_bmflush          ; (this bitmap block written, if touched)
        bcs @x
        lda f:pw_j
        inc a
        sta f:pw_j
        cmp f:pw_nb
        beq @end
        brl @blk
@end:   lda #$0000
        clc
@x:     rts

; The volume's bitmap checked (pw_sane), after pw_vol's header: its
; first block in PD_BUF, none changed yet. Carry clear; carry set, A =
; the error.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
pw_bitmap:
        jsr pw_vol
        bcc @rd
        rts
@rd:    lda #$0000
        sta f:pw_bmd
        lda #$FFFF              ; (none held)
        sta f:pw_bmb
        jmp pw_sane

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

; The bitmap can be this volume's: every block to its bitmap's last
; (the boot blocks, the volume directory, the bitmap's own blocks)
; marked used, across the bitmap blocks. Carry clear; carry set, A = $5A
; or a read's error.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
pw_sane:
        jsr pw_first
@l:     lda f:pw_k
        beq @ok
        dec a
        sta f:pw_k
        jsr pw_bit
        bcs @x
        M8
        and f:PD_BUF_L,x
        M16
        and #$00FF
        beq @l
        lda #$005A
        sec
@x:     rts
@ok:    clc
        rts

; Block A's bit: its bitmap block (pw_bmap + A / 4096) in PD_BUF
; (pw_bmload), X = its byte there, A = its mask. Carry set, A = a read's
; or a write's error.
; Entry A16 I16; exit A16 I16. Y clobbered.
pw_bit:
        sta f:pw_bk
        xba
        lsr a
        lsr a
        lsr a
        lsr a
        and #$000F
        clc
        adc f:pw_bmap
        jsr pw_bmload
        bcs @x
        lda f:pw_bk
        jmp pw_mask
@x:     rts

; Block A's bit in its bitmap block: X = its byte ((A & 4095) / 8), A =
; its mask (bit 7 the first block of the byte).
; Entry A16 I16; exit A16 I16. Y clobbered.
pw_mask:
        pha
        and #$0FFF
        lsr a
        lsr a
        lsr a
        tax
        pla
        and #$0007
        tay
        lda pw_bits & $FFFF,y   ; (DBR = $FF)
        and #$00FF
        clc
        rts

; Bitmap block A (a block number) into PD_BUF: the one held, changed and
; unwritten (pw_bmd), written first when it's another (pw_bmflush);
; read through pd_blk, so not again when PD_BUF holds it. Carry clear;
; carry set, A = the error.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
pw_bmload:
        sta f:pw_bmn
        cmp f:pw_bmb
        beq @rd
        jsr pw_bmflush
        bcs @x
        lda f:pw_bmn
        sta f:pw_bmb
@rd:    lda f:pw_bmn
        jsr pd_blk
        bcc @x
        lda f:pd_ferr
@x:     rts

; The bitmap block held (pw_bmb), if changed (pw_bmd), written. Carry
; clear, A = 0; carry set, A = pd_wblk's error.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
pw_bmflush:
        lda f:pw_bmd
        beq @ok
        lda #$0000
        sta f:pw_bmd
        lda f:pw_bmb            ; (the bitmap layer's own: pd_wblk, past
        jmp pd_wblk             ; the fence, pd_wblkf)
@ok:    clc
        rts

; ---- the bitmap fence (hd-writer U2b: reviewer #13, lead #16) ---------
; Only the bitmap layer writes a bitmap block, and nothing in a writer's
; session writes a boot block, however a pointer off the disk led there.

; pd_wblk's: in a writer's session (pd_wchk), block A must pass pw_nobm
; (pd_wblkf's; the bitmap layer calls pd_wblk, past this). Carry clear, A
; kept; carry set, A = $5A.
; Entry A16 I16; exit A16 I16.
pw_fence:
        pha
        lda f:pd_wchk
        beq @ok
        pla
        jmp pw_nobm
@ok:    pla
        clc
        rts

; Block A neither a boot block (0, 1) nor one of the bitmap's (pw_bmap ..
; pw_bmap + pw_nb - 1, pw_vol's): carry clear, A kept. Else carry set,
; A = $5A.
; Entry A16 I16; exit A16 I16.
pw_nobm:
        cmp #2
        bcc @bad
        cmp f:pw_bmap
        bcc @ok
        pha
        lda f:pw_bmap
        clc
        adc f:pw_nb
        dec a                   ; (the bitmap's last block)
        cmp 1,s                 ; (>= A: one of them)
        pla
        bcs @bad
@ok:    clc
        rts
@bad:   lda #$005A
        sec
        rts

; pw_need blocks free on the handle's volume (a 'w' open's first
; allocation, U12, audit A5: save() counts first), pw_need consumed. 0:
; not counted. Counted across the bitmap blocks, up to pw_need. Carry
; clear; carry set, A = $48 (nothing written), or pw_bitmap's error.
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
        jsr pw_first
@l:     lda f:pw_got
        cmp f:pw_n
        bcs @ok
        lda f:pw_k
        cmp f:pw_tot
        bcs @no
        jsr pw_bit
        bcs @x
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
@no:    lda #$0048
        sec
@x:     rts
@ok:    clc
        rts

; Block A marked used in the volume's bitmap? Carry clear; carry set,
; A = $2E when free (or past the volume: another disk, pw_ident's rule),
; or a read's error.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
pw_used:
        cmp f:pw_tot
        bcs @no
        jsr pw_bit
        bcs @x
        M8
        and f:PD_BUF_L,x
        M16
        and #$00FF
        bne @no
        clc
@x:     rts
@no:    lda #$002E
        sec
        rts

; The banner's last line (palimpsest.s; the 128 KB build has its own).
msg_hint:
        .byte 13,"monitor() GOES TO THE * MONITOR",13,0

        .assert * <= $FFF000, "pdbitmap.s runs into the bridge"

