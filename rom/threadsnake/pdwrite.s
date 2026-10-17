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
; The write handle (U7b; one at a time, mailbox #18):
pw_ctyp  = pw_base + $100   ; pw_create: the new file's type
pw_src   = pw_base + $102   ; pw_write: where its bytes are (long)
pw_hst   = pw_base + $106   ; 0 closed, 1 open, 2 poisoned (pw_herr)
pw_herr  = pw_base + $108   ; the error that poisoned it
pw_hu    = pw_base + $10A   ; its unit
pw_hdir  = pw_base + $10C   ; its folder's key block
pw_heb   = pw_base + $10E   ; its entry's block,
pw_heo   = pw_base + $110   ; and offset in the block (4 + 39 x slot)
pw_hkey  = pw_base + $112   ; its key block (the seedling, index or master)
pw_hstt  = pw_base + $114   ; its storage type (1, 2, 3)
pw_heof  = pw_base + $116   ; its eof so far (4 bytes; 3 on disk)
pw_hused = pw_base + $11A   ; its blocks used
pw_hbi   = pw_base + $11C   ; the data block pw_dat holds: its place in the
pw_hblk  = pw_base + $11E   ; file, and its block
pw_ixb   = pw_base + $120   ; the index block pw_ix is
pw_pn    = pw_base + $122   ; the pool: blocks allocated, not yet used,
pw_pi    = pw_base + $124   ; and the next to take
pw_left  = pw_base + $126   ; pw_write: bytes still to put
pw_t     = pw_base + $128   ; scratch
pw_stmp  = pw_base + $12A   ; pw_stamp: ProDOS's date and time (4)
pw_q     = pw_base + $130   ; pw_div: the dividend, then the quotient (4)
pw_r     = pw_base + $134   ; the remainder (4)
pw_dv    = pw_base + $138   ; the divisor (4)
pw_y     = pw_base + $13C   ; pw_stamp: the year
pw_pool  = pw_base + $140   ; the pool's blocks (PW_NMAX words)
pw_dat   = $033A00          ; the data block the file's end is in (512)
pw_ix    = $033C00          ; the index block being filled (512)
pw_mst   = $033E00          ; a tree's master block (512)
        .assert TS_STATE_END <= pw_base && pw_new + PW_NMAX*2 <= pw_ctyp && pw_pool + PW_NMAX*2 <= pw_dat && pw_mst + 512 <= nm_heads, "pdwrite.s's state in bank $03"

        LONG pw_alloc_l, pw_alloc
        LONG pw_free_l, pw_free
        LONG pw_create_l, pw_create
        LONG pw_write_l, pw_write
        LONG pw_close_l, pw_close
        LONG pw_stamp_l, pw_stamp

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


; ---- the write handle (U7b) -------------------------------------------------

; pw_create: a new, empty file, ProDOS name pd_pn/pd_pnm (upper-cased
; here), type pw_ctyp, in the folder whose key block is pd_dkey on unit
; pd_unit; the write handle open on it. The writes, in order (#3, #8):
; the bitmap (its key block allocated), the key block (zeros), then the
; folder's file_count raised and the entry: one write when the entry is
; in the key block, else the header's block first. A = 0, carry clear.
; Carry set, A = $50 (a file open for writing already: #18), $40 (not a
; ProDOS name), $4B (pd_dkey isn't a folder's key block), $47 (the name
; there already, without regard to case), $49 (no free entry: the
; folder doesn't grow until U7d), or pw_alloc's and pd_wblk's errors.
; Nothing is written for any refusal before pw_alloc.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
pw_create:
        lda f:pw_hst
        beq @free
        lda #$0050
        sec
        rts
@free:  jsr pw_name
        bcc @k1
        rts
@k1:
        jsr pw_dirhd            ; the folder's header: one we can write
        bcc @k2
        rts
@k2:
        lda #$0000
        sta f:pd_ferr
        jsr pd_entry            ; the name there already?
        bcc @new
        lda #$0047
        sec
        rts
@new:   lda f:pd_ferr
        beq @slot
        sec
        rts
@slot:  jsr pw_slot             ; a free entry: pw_heb, pw_heo
        bcc @k3
        rts
@k3:
        jsr pw_stamp
        lda #1                  ; the key block: allocated (the bitmap)
        jsr pw_alloc
        bcc @k4
        rts
@k4:
        lda f:pw_new
        sta f:pw_hkey
        jsr pw_zbuf             ; then written (zeros)
        lda f:pw_hkey
        jsr pd_wblk
        bcc @k5
        rts
@k5:
        lda f:pd_dkey           ; file_count up, then the entry
        jsr pd_blk
        bcs @ferr
        lda f:PD_BUF_L+4+$21
        inc a
        sta f:PD_BUF_L+4+$21
        lda f:pw_heb
        cmp f:pd_dkey
        beq @one
        lda f:pd_dkey           ; (the header's block first)
        jsr pd_wblk
        bcs @x
        lda f:pw_heb
        jsr pd_blk
        bcs @ferr
@one:   jsr pw_mkent
        lda f:pw_heb
        jsr pd_wblk
        bcs @x
        lda f:pd_unit           ; the handle
        and #$00FF
        sta f:pw_hu
        lda f:pd_dkey
        sta f:pw_hdir
        lda f:pw_hkey
        sta f:pw_hblk
        lda #1
        sta f:pw_hstt
        sta f:pw_hused
        sta f:pw_hst
        lda #$0000
        sta f:pw_heof
        sta f:pw_heof+2
        sta f:pw_hbi
        sta f:pw_pn
        sta f:pw_pi
        sta f:pw_herr
        jsr pw_zdat
        lda #$0000
        clc
@x:     rts
@ferr:  lda f:pd_ferr
        sec
        rts

; pd_pn/pd_pnm upper-cased in place, and a ProDOS name: 1 to 15
; characters, a letter, then letters, digits and '.'. Carry set, A = $40
; when it isn't.
; Entry A16 I16; exit A16 I16. A, X clobbered.
pw_name:
        lda f:pd_pn
        beq @bad
        cmp #16
        bcs @bad
        ldx #$0000
@c:     lda f:pd_pnm,x
        jsr pd_upper
        M8
        sta f:pd_pnm,x
        M16
        cpx #$0000
        bne @rest
        cmp #'A'                ; the first: a letter
        bcc @bad
        cmp #'Z'+1
        bcs @bad
        bra @ok
@rest:  cmp #'.'
        beq @ok
        cmp #'0'
        bcc @bad
        cmp #'9'+1
        bcc @ok
        cmp #'A'
        bcc @bad
        cmp #'Z'+1
        bcs @bad
@ok:    inx
        txa
        cmp f:pd_pn
        bcc @c
        clc
        rts
@bad:   lda #$0040
        sec
        rts

; pd_dkey's block read, and its header one this layer writes: storage type
; $F (the volume's) or $E (a folder's), entries of 39 bytes, 13 a block.
; Carry set, A = $4B when not, or pd_blk's error.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
pw_dirhd:
        lda f:pd_dkey
        beq @bad
        jsr pd_blk
        bcc @rd
        lda f:pd_ferr
        rts
@rd:    lda f:PD_BUF_L+4
        and #$00F0
        cmp #$00E0
        bcc @bad
        lda f:PD_BUF_L+4+$1F    ; entry length, entries a block
        cmp #$0D27
        bne @bad
        clc
        rts
@bad:   lda #$004B
        sec
        rts

; The first free entry of folder pd_dkey (storage type 0; not the key
; block's header): pw_heb, pw_heo. Its chain walked PD_DIRMAX blocks at
; most. Carry set, A = $49 when there is none, $27 for a chain past
; PD_DIRMAX, or pd_blk's error.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
pw_slot:
        lda f:pd_dkey
        sta f:pw_heb
        lda #PD_DIRMAX
        sta f:pw_t
        lda #4+39               ; (the key block: from its slot 1)
        sta f:pw_heo
@blk:   lda f:pw_heb
        jsr pd_blk
        bcc @look
        lda f:pd_ferr
        rts
@look:  lda f:pw_heo
        tax
        lda f:PD_BUF_L,x
        and #$00F0
        beq @got
        txa
        clc
        adc #39
        sta f:pw_heo
        cmp #4+13*39
        bcc @look
        lda f:PD_BUF_L+2        ; the next block
        beq @full
        sta f:pw_heb
        lda #4
        sta f:pw_heo
        lda f:pw_t
        dec a
        sta f:pw_t
        bne @blk
        lda #$0027
        sec
        rts
@full:  lda #$0049
        sec
        rts
@got:   clc
        rts

; The new entry at PD_BUF + pw_heo (its block read): a seedling of type
; pw_ctyp named pd_pnm, key pw_hkey, one block, eof 0, created and
; modified pw_stmp, version and min_version 0 (#2.7), access $E3, its
; header pointer pd_dkey.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
pw_mkent:
        lda f:pw_heo
        tax
        ldy #39
        M8
        lda #$00
@z:     sta f:PD_BUF_L,x
        inx
        dey
        bne @z
        M16
        lda f:pw_heo
        tax
        lda f:pd_pn
        ora #$0010
        M8
        sta f:PD_BUF_L,x
        M16
        txa                     ; the name: pd_pn bytes, by mvn
        clc
        adc #(PD_BUF_L & $FFFF) + 1
        tay
        ldx #pd_pnm & $FFFF
        lda f:pd_pn
        dec a
        mvn pd_pnm, PD_BUF_L
        phk                     ; (mvn left DBR = $00)
        plb
        lda f:pw_heo
        tax
        lda f:pw_ctyp
        M8
        sta f:PD_BUF_L+$10,x
        lda #$E3
        sta f:PD_BUF_L+$1E,x
        M16
        lda f:pw_hkey
        sta f:PD_BUF_L+$11,x
        lda #1
        sta f:PD_BUF_L+$13,x
        lda f:pw_stmp
        sta f:PD_BUF_L+$18,x
        sta f:PD_BUF_L+$21,x
        lda f:pw_stmp+2
        sta f:PD_BUF_L+$1A,x
        sta f:PD_BUF_L+$23,x
        lda f:pd_dkey
        sta f:PD_BUF_L+$25,x
        rts

; pw_write: A bytes from [pw_src] onto the open file's end. Each data
; block goes to the disk as it fills (unlinked until pw_close's commit:
; a cut leaks it); the file grows seedling to sapling to tree in RAM.
; A = 0, carry clear. Carry set, A = $43 (no file open), the poisoning
; error (a handle poisoned stays so), or $48 (the disk full), $4D (past
; a tree's 128 index blocks) or an I/O error, each of which poisons it.
; The handle is marked poisoned while a call runs, so a raise out of one
; (KILL or Ctrl-C, from pd_blk's poll) leaves it so: its close commits
; nothing (#2.8).
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
pw_write:
        sta f:pw_left
        jsr pw_enter
        bcc @go
        rts
@go:    lda f:pw_src
        sta p2
        lda f:pw_src+2
        sta p2+2
@more:  lda f:pw_left
        bne @put
        brl pw_leave
@put:   lda f:pw_heof           ; at a block's end (and past the first)? the
        and #$01FF              ; next block first
        bne @room
        lda f:pw_heof
        ora f:pw_heof+2
        beq @room
        jsr pw_next
        bcc @room
        brl pw_fail
@room:  lda f:pw_heof           ; n = min(left, 512 - eof % 512)
        and #$01FF
        sta f:pw_t
        lda #512
        sec
        sbc f:pw_t
        cmp f:pw_left
        bcc @n
        lda f:pw_left
@n:     pha                     ; (1,s: n)
        lda f:pw_t
        tax
        ldy #$0000
        M8
@cp:    lda [p2],y
        sta f:pw_dat,x
        inx
        iny
        M16
        tya
        cmp 1,s
        M8
        bcc @cp
        M16
        pla
        pha
        clc                     ; the source on, n
        adc p2
        sta p2
        bcc @s
        inc p2+2
@s:     lda f:pw_heof           ; eof += n
        clc
        adc 1,s
        sta f:pw_heof
        bcc @e
        lda f:pw_heof+2
        inc a
        sta f:pw_heof+2
@e:     lda f:pw_left           ; left -= n
        sec
        sbc 1,s
        sta f:pw_left
        pla
        brl @more

; pw_close: the file committed (pw_commit), then the pool's unused
; blocks freed (the bitmap last: nothing points at them), and the handle
; closed. A poisoned handle closes with its error and writes nothing (a
; volume swapped meanwhile, U7c, must get no write). Carry set, A = $43
; with no file open.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
pw_close:
        lda f:pw_hst
        bne @open
        lda #$0043
        sec
        rts
@open:  cmp #1
        beq @ok
        lda #$0000
        sta f:pw_hst
        lda f:pw_herr
        sec
        rts
@ok:    jsr pw_enter
        jsr pw_commit
        bcc @free
        brl pw_failc
@free:  lda f:pw_pn             ; the pool's rest given back
        sec
        sbc f:pw_pi
        beq @done
        sta f:pw_t              ; pw_new[i] = pw_pool[pi + i]
        lda #$0000
        sta f:pw_i
@cp:    lda f:pw_i
        clc
        adc f:pw_pi
        asl a
        tax
        lda f:pw_pool,x
        pha
        lda f:pw_i
        asl a
        tax
        pla
        sta f:pw_new,x
        lda f:pw_i
        inc a
        sta f:pw_i
        cmp f:pw_t
        bcc @cp
        lda f:pw_t
        jsr pw_free
        bcc @done
        brl pw_failc
@done:  lda #$0000
        sta f:pw_hst
        sta f:pw_pn
        sta f:pw_pi
        clc
        rts

; The handle open and not poisoned (else carry set, A = $43 or its
; error); then marked poisoned ($27) until pw_leave, and pd_unit its.
; Entry A16 I16; exit A16 I16.
pw_enter:
        lda f:pw_hst
        bne @open
        lda #$0043
        sec
        rts
@open:  cmp #1
        beq @ok
        lda f:pw_herr
        sec
        rts
@ok:    lda #2
        sta f:pw_hst
        lda #$0027
        sta f:pw_herr
        lda f:pw_hu
        M8
        sta f:pd_unit
        M16
        clc
        rts

; The call's clean end: the handle open again, A = 0, carry clear.
pw_leave:
        lda #1
        sta f:pw_hst
        lda #$0000
        sta f:pw_herr
        clc
        rts

; The call's failure: A the error, the handle left poisoned with it.
pw_fail:
        sta f:pw_herr
        sec
        rts
; The same for pw_close, which closes it.
pw_failc:
        sta f:pw_herr
        lda #$0000
        sta f:pw_hst
        lda f:pw_herr
        sec
        rts

; The current data block (pw_dat) is full and more is coming: it is
; written, and the next is taken from the pool and linked in RAM, the
; file growing a storage type where it must (a sapling's index, then a
; tree's master and its index blocks, each written as it fills). Carry
; set, A = the error.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
pw_next:
        jsr pw_putdat           ; the full block to its place
        bcc @take
        rts
@take:  jsr pw_take
        bcc @got
        rts
@got:   sta f:pw_hblk
        lda f:pw_hbi
        inc a
        sta f:pw_hbi
        lda f:pw_hused
        inc a
        sta f:pw_hused
        jsr pw_zdat
        lda f:pw_hstt
        cmp #1
        bne @sap
        jsr pw_take             ; a seedling grows an index: its first
        bcc @ix                 ; block the old key, its second this one
        rts
@ix:    sta f:pw_ixb
        jsr pw_zix
        lda f:pw_hkey
        ldx #0
        jsr pw_setp
        lda f:pw_ixb
        sta f:pw_hkey
        lda #2
        sta f:pw_hstt
        lda f:pw_hused
        inc a
        sta f:pw_hused
@sap:   lda f:pw_hstt
        cmp #2
        bne @tree
        lda f:pw_hbi
        cmp #256
        bcs @grow
        tax                     ; ix[hbi] = the block
        lda f:pw_hblk
        jsr pw_setp
        clc
        rts
@grow:  jsr pw_putix            ; a sapling grows a master: the full index
        bcc @mst                ; written (nothing points at it yet), then
        rts                     ; the master's first entry
@mst:   jsr pw_take
        bcc @m2
        rts
@m2:    sta f:pw_hkey
        ldx #$01FE
        lda #$0000
@zm:    sta f:pw_mst,x
        dex
        dex
        bpl @zm
        lda f:pw_ixb
        ldx #0
        jsr pw_setm
        lda #3
        sta f:pw_hstt
        lda f:pw_hused
        inc a
        sta f:pw_hused
        bra @newix
@tree:  lda f:pw_hbi            ; a tree: a new index block each 256
        and #$00FF
        beq @full
        tax
        lda f:pw_hblk
        jsr pw_setp
        clc
        rts
@full:  jsr pw_putix
        bcc @newix
        rts
@newix: lda f:pw_hbi            ; index block hbi / 256, past the master's
        xba                     ; 128?
        and #$00FF
        cmp #128
        bcc @nx
        lda #$004D
        sec
        rts
@nx:    jsr pw_take
        bcc @nx2
        rts
@nx2:   sta f:pw_ixb
        jsr pw_zix
        lda f:pw_hbi
        xba
        and #$00FF
        tax
        lda f:pw_ixb
        jsr pw_setm
        lda f:pw_hused
        inc a
        sta f:pw_hused
        lda f:pw_hblk           ; and the block its first entry
        ldx #0
        jsr pw_setp
        clc
        rts

; A block from the pool (A), refilled by pw_alloc when empty: enough for
; what pw_write has left and two more (an index, a master), PW_NMAX at
; most, or one when fewer are free. Carry set, A = the error.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
pw_take:
        lda f:pw_pi
        cmp f:pw_pn
        bcc @have
        lda f:pw_left           ; (left + 511) / 512 + 2
        clc
        adc #511
        bcc @sz
        lda #$FFFF              ; (past 64K: PW_NMAX anyway)
@sz:    xba
        lsr a
        and #$007F
        clc
        adc #2
        cmp #PW_NMAX+1
        bcc @n
        lda #PW_NMAX
@n:     sta f:pw_t
        jsr pw_alloc
        bcc @fill
        cmp #$0048              ; (near the end: one at a time)
        bne @err
        lda f:pw_t
        cmp #2
        bcc @err0
        lda #1
        sta f:pw_t
        jsr pw_alloc
        bcc @fill
@err:   sec
        rts
@err0:  lda #$0048
        sec
        rts
@fill:  ldx #$0000
@cp:    lda f:pw_new,x
        sta f:pw_pool,x
        inx
        inx
        cpx #PW_NMAX*2
        bcc @cp
        lda f:pw_t
        sta f:pw_pn
        lda #$0000
        sta f:pw_pi
@have:  lda f:pw_pi
        asl a
        tax
        lda f:pw_pi
        inc a
        sta f:pw_pi
        lda f:pw_pool,x
        clc
        rts

; The commit (flush and close): the end's data block, then the index
; (and the master), then the entry in one write: storage type, key,
; blocks used, eof and the modification date. Each block before it is
; already on the disk, so the entry's write is the step that makes them
; the file's. Carry set, A = the error.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
pw_commit:
        jsr pw_putdat
        bcc @k6
        rts
@k6:
        lda f:pw_hstt
        cmp #2
        bcc @ent
        jsr pw_putix
        bcc @k7
        rts
@k7:
        lda f:pw_hstt
        cmp #3
        bne @ent
        ldx #$01FE              ; the master
@m:     lda f:pw_mst,x
        sta f:PD_BUF_L,x
        dex
        dex
        bpl @m
        lda f:pw_hkey
        jsr pd_wblk
        bcs @x
@ent:   jsr pw_stamp            ; the entry
        lda f:pw_heb
        jsr pd_blk
        bcc @e
        lda f:pd_ferr
        rts
@e:     lda f:pw_heo
        tax
        lda f:PD_BUF_L,x        ; its storage type, its name's length kept
        and #$000F
        sta f:pw_t
        lda f:pw_hstt
        asl a
        asl a
        asl a
        asl a
        ora f:pw_t
        M8
        sta f:PD_BUF_L,x
        lda f:pw_heof+2
        sta f:PD_BUF_L+$17,x
        M16
        lda f:pw_hkey
        sta f:PD_BUF_L+$11,x
        lda f:pw_hused
        sta f:PD_BUF_L+$13,x
        lda f:pw_heof
        sta f:PD_BUF_L+$15,x
        lda f:pw_stmp
        sta f:PD_BUF_L+$21,x
        lda f:pw_stmp+2
        sta f:PD_BUF_L+$23,x
        lda f:pw_heb
        jsr pd_wblk
@x:     rts

; pw_dat to its block (pw_hblk); pw_ix to its (pw_ixb). Carry set, A =
; the error.
pw_putdat:
        ldx #$01FE
@c:     lda f:pw_dat,x
        sta f:PD_BUF_L,x
        dex
        dex
        bpl @c
        lda f:pw_hblk
        jmp pd_wblk
pw_putix:
        ldx #$01FE
@c:     lda f:pw_ix,x
        sta f:PD_BUF_L,x
        dex
        dex
        bpl @c
        lda f:pw_ixb
        jmp pd_wblk

; Pointer X (0-255) of pw_ix := A; of pw_mst (pw_setm). A, X clobbered.
pw_setp:
        M8
        sta f:pw_ix,x
        xba
        sta f:pw_ix+256,x
        M16
        rts
pw_setm:
        M8
        sta f:pw_mst,x
        xba
        sta f:pw_mst+256,x
        M16
        rts

; Zeros: PD_BUF (pw_zbuf), pw_dat (pw_zdat), pw_ix (pw_zix). A, X clobbered.
pw_zbuf:
        ldx #$01FE
        lda #$0000
@z:     sta f:PD_BUF_L,x
        dex
        dex
        bpl @z
        rts
pw_zdat:
        ldx #$01FE
        lda #$0000
@z:     sta f:pw_dat,x
        dex
        dex
        bpl @z
        rts
pw_zix:
        ldx #$01FE
        lda #$0000
@z:     sta f:pw_ix,x
        dex
        dex
        bpl @z
        rts

; pw_stmp := ProDOS's date and time from the clock (the bridge's
; br_clock: seconds since 1904, as the IIgs keeps them): the date word
; (year % 100 << 9 | month << 5 | day), then the time word (hour << 8 |
; minute). A year outside 1940-2039, the years ProDOS's two digits name
; (Technical Note #28), is zeros: no date.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
pw_stamp:
        jsl BR_CLOCK
        lda f:pd_clk            ; days = seconds / 86,400
        sta f:pw_q
        lda f:pd_clk+2
        sta f:pw_q+2
        lda #86400 & $FFFF
        sta f:pw_dv
        lda #86400 >> 16
        sta f:pw_dv+2
        jsr pw_div
        lda #1904               ; the year: whole years off
        sta f:pw_y
@yr:    ldx #365
        lda f:pw_y
        and #$0003
        bne @ny
        ldx #366
@ny:    txa
        sta f:pw_t
        lda f:pw_q
        cmp f:pw_t
        bcc @mon
        sbc f:pw_t
        sta f:pw_q
        lda f:pw_y
        inc a
        sta f:pw_y
        bra @yr
@mon:   ldy #$0000              ; the month: Y = 0..11
@ml:    lda pw_mdays & $FFFF,y
        and #$00FF
        cpy #1
        bne @nf
        tax                     ; (February, in a leap year 29)
        lda f:pw_y
        and #$0003
        bne @nl
        inx
@nl:    txa
@nf:    sta f:pw_t
        lda f:pw_q
        cmp f:pw_t
        bcc @day
        sbc f:pw_t
        sta f:pw_q
        iny
        bra @ml
@day:   lda f:pw_y              ; 1940-2039, or no date
        cmp #1940
        bcs @yok
        brl @none
@yok:
        cmp #2040
        bcs @none
        sec                     ; year % 100
@c:     sbc #100
        bcs @c
        adc #100
        xba                     ; << 9
        asl a
        sta f:pw_t
        tya                     ; | month << 5
        inc a
        asl a
        asl a
        asl a
        asl a
        asl a
        ora f:pw_t
        sta f:pw_t
        lda f:pw_q              ; | day
        inc a
        ora f:pw_t
        sta f:pw_stmp
        lda f:pw_r              ; the time: the day's seconds / 3,600, and
        sta f:pw_q              ; what's left / 60
        lda f:pw_r+2
        sta f:pw_q+2
        lda #3600
        sta f:pw_dv
        lda #$0000
        sta f:pw_dv+2
        jsr pw_div
        lda f:pw_q
        xba
        sta f:pw_t              ; (the hour, high)
        lda f:pw_r
        sta f:pw_q
        lda #$0000
        sta f:pw_q+2
        lda #60
        sta f:pw_dv
        jsr pw_div
        lda f:pw_q
        ora f:pw_t
        sta f:pw_stmp+2
        rts
@none:  lda #$0000
        sta f:pw_stmp
        sta f:pw_stmp+2
        rts
pw_mdays: .byte 31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31

; pw_q / pw_dv (32 bits each): pw_q the quotient, pw_r the remainder.
; Entry A16 I16; exit A16 I16. A, X clobbered.
pw_div:
        lda #$0000
        sta f:pw_r
        sta f:pw_r+2
        ldx #32
@l:     lda f:pw_q              ; (r:q) << 1
        asl a
        sta f:pw_q
        lda f:pw_q+2
        rol a
        sta f:pw_q+2
        lda f:pw_r
        rol a
        sta f:pw_r
        lda f:pw_r+2
        rol a
        sta f:pw_r+2
        lda f:pw_r              ; r >= dv: r -= dv, q |= 1
        sec
        sbc f:pw_dv
        tay
        lda f:pw_r+2
        sbc f:pw_dv+2
        bcc @n
        sta f:pw_r+2
        tya
        sta f:pw_r
        lda f:pw_q
        ora #1
        sta f:pw_q
@n:     dex
        bne @l
        rts

        .assert * <= $FFC100, "pdwrite.s runs into the slots' firmware space ($FF:C100)"
