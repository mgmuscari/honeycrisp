; =====================================================================
; ProDOS, writing (T7b U7). Bank $FF below Palimpsest, after sony.s;
; native, through the LONG veneers here (DBR = $FF while it runs), as
; prodos.s. Every block goes through prodos.s pd_wblk (write-protect
; first, then read back from the drive) and comes through pd_blk.
;
; The order every operation keeps (mailbox #1, #3, #8, #10), so that
; power lost between any two block writes leaves a disk ProDOS reads
; without error, which may leak blocks and never points at a free one:
; - allocate first: a block is marked used before anything points at it;
; - initialize before linking: a block's contents go down before the
;   pointer to it;
; - unlink before freeing: the bitmap goes last for frees only.
; A disk's own structures are input: a header or bitmap that can't be
; is refused ($5A), and nothing is written.
; =====================================================================

PW_NMAX  = 16               ; blocks one pw_alloc or pw_free takes at most
pw_base  = $033800          ; the write layer's state, bank $03 (to $034000)
pw_n     = pw_base          ; pw_alloc: blocks wanted; pw_free: given
pw_tot   = pw_base + 2      ; pw_vol: the volume's blocks (its header's)
pw_bmap  = pw_base + 4      ; and its bitmap's block
pw_k     = pw_base + 6      ; a block being looked at
pw_got   = pw_base + 8      ; pw_alloc: blocks found so far
pw_i     = pw_base + 10     ; a loop's index
pw_new   = pw_base + $10    ; the blocks (PW_NMAX words)
        .assert TS_STATE_END <= pw_base && pw_new + PW_NMAX*2 <= pw_base + $100 && pw_base + $800 <= nm_heads, "pdwrite.s's state in bank $03"

        LONG pw_alloc_l, pw_alloc
        LONG pw_free_l, pw_free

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
        cmp #PW_NMAX+1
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

; The volume header (block 2 of unit pd_unit) into pw_tot and pw_bmap.
; Carry set, A = $5A when it can't be the volume's: its storage type not
; $F, a total other than the drive's (280 blocks on unit 0, 1,600 on 1
; and 2: one bitmap block either way), or a bitmap block before 3 or
; past the total; or pd_blk's error.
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
        lda f:PD_BUF_L+4+$25    ; the total: the drive's
        sta f:pw_tot
        ldx #280
        lda f:pd_unit
        and #$00FF
        beq @u0
        ldx #SN_BLOCKS
@u0:    txa
        cmp f:pw_tot
        bne @bad
        lda f:PD_BUF_L+4+$23    ; the bitmap: from block 3, inside it
        sta f:pw_bmap
        cmp #3
        bcc @bad
        cmp f:pw_tot
        bcs @bad
        clc
        rts
@bad:   lda #$005A
        sec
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

        .assert * <= $FFC100, "pdwrite.s runs into the slots' firmware space ($FF:C100)"
