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

PW_NMAX  = 16               ; blocks one pw_alloc takes at most
PW_FREEMAX = 24             ; and one pw_free (U8c: a close's copies' originals
                            ; and its pool's rest, in one bitmap write)
pw_base  = $033800          ; the write layer's state, bank $03 (to $034000)
pw_n     = pw_base          ; pw_alloc: blocks wanted; pw_free: given
pw_tot   = pw_base + 2      ; pw_vol: the volume's blocks (its header's)
pw_bmap  = pw_base + 4      ; and its bitmap's block
pw_k     = pw_base + 6      ; a block being looked at
pw_got   = pw_base + 8      ; pw_alloc: blocks found so far
pw_i     = pw_base + 10     ; a loop's index
pw_new   = pw_base + $10    ; the blocks (PW_FREEMAX words)
; U7d: pw_openpy's (by Python name), in the stashed range too:
pw_pmode = pw_base + $40    ; 1 'w', 2 'a'
pw_wdir  = pw_base + $42    ; prodos.s pd_find: a volume's root is a folder
pw_plen  = pw_base + $44    ; the path's length,
pw_sl    = pw_base + $46    ; and its last '/' + 1 (the leaf's start)
pw_fold  = pw_base + $48    ; the folder: its key block,
pw_funit = pw_base + $4A    ; and unit
pw_cnl   = pw_base + $4C    ; the ProDOS name chosen: its length,
pw_cname = pw_base + $4E    ; and 15 characters (to $5D)
pw_gsl   = pw_base + $60    ; pw_gen: the stem's length,
pw_gstem = pw_base + $62    ; and 15 characters (to $71)
pw_gel   = pw_base + $72    ; the extension's length (0-4),
pw_gext  = pw_base + $74    ; and characters (to $78)
pw_gk    = pw_base + $7A    ; the number tried
pw_ga    = pw_base + $7C    ; the leaf's last '.' or '_' (its offset; 0: none)
pw_mx    = pw_base + $7E    ; pw_inmap's place in the map
pw_pb    = pw_base + $80    ; pw_grow: the parent entry's block,
pw_po    = pw_base + $82    ; and its offset
pw_s1    = pw_base + $84    ; (scratch)
pw_swu   = pw_base + $86    ; U7e: the writer's 3.5" unit whose switched
pw_swhit = pw_base + $88    ; latch is watched (0: none), and a switch seen
                            ; (by pd_wblk, or a read's vt_scan): sticky
pw_inrun = pw_base + $8A    ; U8 (#26): a run() is going (repl.s ts_rerun),
pw_kill  = pw_base + $8C    ; and it, or a statement, ended in a hard stop
                            ; (unwind.s ex_uncaught: KILL)
pw_obj   = pw_base + $8E    ; U8b (#44): the writer's file object, weakly
                            ; (no root: gc.s gc_wcheck clears it, and sets
pw_drop  = pw_base + $92    ; pw_drop, when a collection finds it unmarked)
pw_sgrow = pw_base + $94    ; U8c: pw_slot may grow the folder (else it
                            ; only says whether it could)
pw_keep  = pw_base + $96    ; pw_commit leaves its copies' originals to the
                            ; close (one bitmap write for all its frees)
pw_mline = pw_base + $98    ; a new file's PYNAMES line is still to go in
                            ; (after its entry, at the first commit)
pw_ctime = pw_base + $9A    ; its creation date and time: the open's (4)
pw_need  = pw_base + $9E    ; U12: the blocks the next 'w' open needs free
                            ; (save(): modules.s fw_need; 0: not counted)
pd_wchk  = pw_base + $A0    ; #104: a writer's session (1): prodos.s pd_entry
                            ; checks the chain's prev links; plain reads
                            ; (0, pd_begin) keep T7a's tolerance
pw_pyl   = $033500          ; and its Python name: the length,
pw_pyn   = $033502          ; and up to 255 characters (in the gap after
                            ; TS_STATE_END, outside pw_crpy's stash)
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
; U7c: copy-on-write, flush, identity. pw_ist .. pw_iend: cleared by
; pw_init.
PW_FMAX  = 4                ; the copies' originals one commit frees
pw_ist   = pw_base + $160
pw_hmode = pw_base + $160   ; 0 created, 1 replace ('w'), 2 append ('a')
pw_okey  = pw_base + $162   ; a replace's old file: its key (0: freed),
pw_ost   = pw_base + $164   ; and storage type
pw_vdat  = pw_base + $166   ; the blocks the disk's entry reaches that the
pw_vix   = pw_base + $168   ; handle holds: the data block, the index,
pw_vmst  = pw_base + $16A   ; the master (0: none)
pw_dd    = pw_base + $16C   ; changed since written: pw_dat, pw_ix,
pw_ixd   = pw_base + $16E   ; pw_mst
pw_mstd  = pw_base + $170
pw_deof  = pw_base + $172   ; the eof the disk's entry has (4)
pw_idok  = pw_base + $176   ; the identity checked in this call
pw_last  = pw_base + $178   ; the last block taken from the pool
pw_fn    = pw_base + $17A   ; the copies' originals to free: how many,
pw_fl    = pw_base + $17C   ; and which (PW_FMAX words)
pw_ixj   = pw_base + $184   ; the master's entry pw_ix is
pw_iend  = pw_base + $186
pw_bn    = pw_base + $186   ; pw_freeold: blocks in pw_new to free
pw_wi    = pw_base + $188   ; its walk: the pointer, the index block's
pw_wj    = pw_base + $18A   ; place in the master, the index block
pw_wk    = pw_base + $18C
pw_hent  = pw_base + $190   ; the entry's 39 bytes as last read or written
pw_tent  = pw_base + $1B8   ; pw_ident: the entry as read now (39)
pw_vid   = pw_base + $1E0   ; the volume's name (16) and creation stamp (4)
; U12 (audit A5): the blocks taken since the last commit (the entry's
; write): nothing on the disk points at them, so a close after ENOSPC
; gives them back. In the gap after pw_pyn, outside the handle's stash.
PW_TKMAX = 48
pw_tkn   = $033680          ; how many ($FFFF: more than PW_TKMAX, unlisted:
pw_tk    = $033682          ; they stay leaked), and which (PW_TKMAX words,
                            ; then room for the pool's rest, PW_NMAX)
pw_dat   = $033A00          ; the data block the file's end is in (512)
pw_ix    = $033C00          ; the index block being filled (512)
pw_mst   = $033E00          ; a tree's master block (512)
        .assert TS_STATE_END <= pw_pyl && pw_pyn + 256 <= pw_tkn && pw_tk + (PW_TKMAX+PW_NMAX)*2 <= pw_base && pw_new + PW_FREEMAX*2 <= pw_pmode && pd_wchk + 2 <= pw_ctyp && pw_new + PW_NMAX*2 <= pw_ctyp && pw_pool + PW_NMAX*2 <= pw_ist && pw_fl + PW_FMAX*2 <= pw_ixj && pw_tent + 39 <= pw_vid && pw_vid + 20 <= pw_dat && pw_mst + 512 <= nm_heads, "pdwrite.s's state in bank $03"

        LONG pw_alloc_l, pw_alloc
        LONG pw_free_l, pw_free
        LONG pw_create_l, pw_create
        LONG pw_write_l, pw_write
        LONG pw_close_l, pw_close
        LONG pw_open_l, pw_open
        LONG pw_flush_l, pw_flush
        LONG pw_openpy_l, pw_openpy
        LONG pw_atprompt_l, pw_atprompt
        LONG pw_reset_l, pw_reset
        LONG pw_dropped_l, pw_dropped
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


; ---- the write handle (U7b, U7c) -------------------------------------------
; One file open for writing at a time (mailbox #18). Its blocks follow
; one rule (#20, #21): a block the entry on the disk reaches is never
; written again. A commit (pw_flush, pw_close) gives each such block it
; must change a new copy (pw_vdat, pw_vix, pw_vmst name them), writes
; the data, the index and the master, then the entry in one write (the
; swap), and frees what was copied after it, the bitmap last. So 'w'
; over a file (pw_open 1, a replace by swap, #10), 'a' (pw_open 2) and a
; new file (pw_create) are one path, and a power cut between any two
; writes leaves the file as it was or as it is now.
; Identity (#10, #20): the first block write of each call, and every
; pool refill, first checks that the disk is the one the handle opened
; (pw_ident): else $2E (disk switched), the handle poisoned, nothing
; written.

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
        jsr pw_wonly            ; (#107: its lookup must be the strict one)
        bcc @w
        rts
@w:     lda f:pw_hst
        beq @free
        lda #$0050
        sec
        rts
@free:  jsr pw_watch
        jsr pw_name
        bcc @k1
        rts
@k1:    jsr pw_dirhd            ; the folder's header: one we can write
        bcc @k2
        rts
@k2:    lda #$0000
        sta f:pd_ferr
        jsr pd_entry            ; the name there already?
        bcc @new
        lda #$0047
        sec
        rts
@new:   lda f:pd_ferr
        beq @room
        sec
        rts
@room:  lda #$0000              ; room for its entry (read only: a full
        sta f:pw_sgrow          ; subfolder can grow at the commit)
        jsr pw_slot
        bcc @k3
        rts
@k3:    jsr pw_stamp            ; (created now: the open's time, U8c)
        lda f:pw_stmp
        sta f:pw_ctime
        lda f:pw_stmp+2
        sta f:pw_ctime+2
        lda #$0000              ; the handle (mode 0: created)
        jsr pw_init
        lda f:pd_pn             ; its ProDOS name, kept for the commit
        sta f:pw_cnl
        ldx #$000E
@cn:    lda f:pd_pnm,x
        sta f:pw_cname,x
        dex
        dex
        bpl @cn
        lda #$0000              ; (no entry yet: the first commit writes it)
        sta f:pw_heb
        sta f:pw_left
        lda #1
        sta f:pw_hstt
        sta f:pw_hused
        sta f:pw_dd             ; (an empty file is still written)
        jsr pw_svid
        bcc @k4
        brl pw_failo
@k4:    jsr pw_room             ; (save(): room for all of it, U12)
        bcc @k4t
        brl pw_failo
@k4t:   jsr pw_take             ; its key block (the bitmap; not the folder)
        bcc @k5
        brl pw_failo
@k5:    sta f:pw_hkey
        sta f:pw_hblk
        lda #$0000
        clc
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

; The created file's entry (U8c, #55: at its first commit, so the file
; appears whole or not at all): a slot in its folder (which grows here
; if it must), the folder's file_count up, then the entry in PD_BUF at
; pw_heo of its block pw_heb, read: pw_commit fills in the rest and writes
; it (one write when the header shares its block, else the header's
; first, #8). Carry set, A = the error.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
pw_mkfile:
        lda f:pw_hdir
        sta f:pd_dkey
        lda f:pw_cnl
        sta f:pd_pn
        ldx #$000E
@cn:    lda f:pw_cname,x
        sta f:pd_pnm,x
        dex
        dex
        bpl @cn
        lda #$0001
        sta f:pw_sgrow
        jsr pw_slot
        php
        pha
        lda #$0000
        sta f:pw_sgrow
        pla
        plp
        bcc @slot
        rts
@slot:  lda f:pd_dkey           ; file_count up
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
        bcc @k6
        rts
@k6:    lda f:pw_heb
        jsr pd_blk
        bcs @ferr
@one:   jsr pw_mkent
        clc
        rts
@ferr:  lda f:pd_ferr
        sec
        rts

; The new file's PYNAMES line (pw_pyn, pw_cname), after its entry (#2.4),
; appended through the 'a' path with the handle stashed in pd_index; then
; the handle's blocks read back from the disk (just committed, so they are
; what it holds). Carry set, A = the error: the file stays, unlisted
; (tolerated).
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
pw_mapline:
        ldx #$01FE              ; the handle stashed
@sv:    lda f:pw_base,x
        sta f:pd_index,x
        dex
        dex
        bpl @sv
        lda #$0000
        sta f:pw_hst
        lda f:pw_hdir
        sta f:pd_dkey
        lda f:pw_hu
        M8
        sta f:pd_unit
        M16
        ldx #$0000              ; PYNAMES
@pn:    lda f:s_pynames,x
        and #$00FF
        beq @pnd
        M8
        sta f:pd_pnm,x
        M16
        inx
        bra @pn
@pnd:   txa
        sta f:pd_pn
        lda #2
        jsr pw_open
        bcs @back
        lda #pw_pyn & $FFFF     ; "python" "PRODOS" CR
        sta f:pw_src
        lda #^pw_pyn
        sta f:pw_src+2
        lda f:pw_pyl
        jsr pw_write
        bcs @wf
        lda #pw_sp & $FFFF
        sta f:pw_src
        lda #^pw_sp
        sta f:pw_src+2
        lda #1
        jsr pw_write
        bcs @wf
        lda #pw_cname & $FFFF   ; (pw_cname: the stashed copy is the same)
        sta f:pw_src
        lda #^pw_cname
        sta f:pw_src+2
        lda f:pw_cnl
        jsr pw_write
        bcs @wf
        lda #pw_cr & $FFFF
        sta f:pw_src
        lda #^pw_cr
        sta f:pw_src+2
        lda #1
        jsr pw_write
        bcs @wf
        jsr pw_close
        bra @back
@wf:    pha
        jsr pw_close
        pla
        sec
@back:  php
        pha
        ldx #$01FE              ; the handle back
@r:     lda f:pd_index,x
        sta f:pw_base,x
        dex
        dex
        bpl @r
        jsr pw_reload
        pla
        plp
        rts

; pw_dat, pw_ix and pw_mst read back from their blocks (pw_hblk, pw_ixb,
; pw_hkey): after a commit they hold what the handle does.
pw_reload:
        lda f:pw_hblk
        jsr pd_blk
        bcs @x
        ldx #$01FE
@d:     lda f:PD_BUF_L,x
        sta f:pw_dat,x
        dex
        dex
        bpl @d
        lda f:pw_hstt
        cmp #2
        bcc @x
        lda f:pw_ixb
        jsr pd_blk
        bcs @x
        ldx #$01FE
@i:     lda f:PD_BUF_L,x
        sta f:pw_ix,x
        dex
        dex
        bpl @i
        lda f:pw_hstt
        cmp #3
        bne @x
        lda f:pw_hkey
        jsr pd_blk
        bcs @x
        ldx #$01FE
@m:     lda f:PD_BUF_L,x
        sta f:pw_mst,x
        dex
        dex
        bpl @m
@x:     rts

; pw_open: the existing file named pd_pn/pd_pnm in folder pd_dkey of unit
; pd_unit, opened for writing: A = 1 ('w': it is replaced by a new file,
; swapped in at the first commit, the old one's blocks then freed), or 2
; ('a': writes go on at its end). Only storage types 1-3 (#2.7). Carry
; set, A = $50 (a file open for writing already), $53 (another mode), $40,
; $4B (pd_dkey isn't a folder, or the file is a folder or an extended
; file), $46 (not there), $4E (its access has no write bit), $27 (an
; entry or tree this layer won't trust: an eof past its storage type, a
; sparse end), or a read's error. Nothing is written but, for 'w', the
; bitmap's taking of the new file's first block.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
pw_open:
        sta f:pw_t
        jsr pw_wonly            ; (#107: its lookup must be the strict one)
        bcc @w
        rts
@w:     lda f:pw_hst
        beq @free
        lda #$0050
        sec
        rts
@free:  lda f:pw_t
        beq @parm
        cmp #3
        bcc @k0
@parm:  lda #$0053
        sec
        rts
@k0:    jsr pw_watch
        jsr pw_name
        bcc @k1
        rts
@k1:    jsr pw_dirhd
        bcc @k2
        rts
@k2:    lda #$0000
        sta f:pd_ferr
        jsr pd_entry
        bcs @found
        lda f:pd_ferr
        bne @e
        lda #$0046
@e:     sec
        rts
@found: txa                     ; (X: its offset; pd_dblk: its block)
        sta f:pw_heo
        lda f:pd_dblk
        sta f:pw_heb
        lda f:pd_est            ; a file of storage type 1-3
        beq @bad
        cmp #4
        bcs @bad
        lda f:PD_BUF_L+$1E,x    ; its write bit
        and #$0002
        bne @wr
        lda #$004E
        sec
        rts
@bad:   lda #$004B
        sec
        rts
@wr:    jsr pw_svent
        jsr pd_wprot            ; a protected disk refused at the open
        bcc @wok                ; (#56: an append writes nothing until its
        rts                     ; commit; the commit checks again)
@wok:   lda f:pd_dblk           ; (pd_wprot reads nothing: the entry's
        jsr pd_blk              ; block is PD_BUF's again, for the fields)
        bcc @wr2
        lda f:pd_ferr
        sec
        rts
@wr2:   lda f:pw_t              ; the handle (pw_init keeps A, the mode)
        jsr pw_init
        lda f:pd_ekey
        sta f:pw_hkey
        lda f:pd_est
        sta f:pw_hstt
        lda f:pw_heo
        tax
        lda f:PD_BUF_L+$13,x
        sta f:pw_hused
        lda f:pd_eeof
        sta f:pw_heof
        sta f:pw_deof
        lda f:pd_eeof+2
        and #$00FF
        sta f:pw_heof+2
        sta f:pw_deof+2
        jsr pw_svid
        bcc @k3
        brl pw_failo
@k3:    lda f:pw_hmode
        cmp #1
        bne @app
        lda f:pw_hkey           ; 'w': the old file kept for its free, a new
        sta f:pw_okey           ; seedling begun (its first block taken)
        lda f:pw_hstt
        sta f:pw_ost
        lda #1
        sta f:pw_hstt
        sta f:pw_hused
        sta f:pw_dd             ; (an empty file is still a change: commit)
        lda #$0000
        sta f:pw_heof
        sta f:pw_heof+2
        sta f:pw_hbi
        jsr pw_room             ; (save(): room for all of it, U12)
        bcc @take
        brl pw_failo
@take:  jsr pw_take
        bcc @key
        brl pw_failo
@key:   sta f:pw_hkey
        sta f:pw_hblk
        jsr pw_zdat
        brl pw_leave
@app:   jsr pw_load
        bcc @ok
        brl pw_failo
@ok:    brl pw_leave

; The handle's state for a new open: mode A (0 create, 1 replace, 2
; append), the unit, the folder, nothing visible, nothing dirty, no
; pool, nothing to free. Open (pw_hst 1). A kept.
; Entry A16 I16; exit A16 I16. X clobbered.
pw_init:
        pha
        lda f:pd_unit
        and #$00FF
        sta f:pw_hu
        lda f:pd_dkey
        sta f:pw_hdir
        lda #$0000
        ldx #pw_iend - pw_ist - 2
@z:     sta f:pw_ist,x
        dex
        dex
        bpl @z
        sta f:pw_heof
        sta f:pw_heof+2
        sta f:pw_hbi
        sta f:pw_pn
        sta f:pw_pi
        sta f:pw_herr
        sta f:pw_tkn
        jsr pw_zdat
        lda #1
        sta f:pw_hst
        pla
        sta f:pw_hmode          ; (after the clear: it is in pw_ist..)
        rts

; 'a': the file's end loaded: pw_dat its last data block (hbi = (eof -
; 1) / 512), and a sapling's index or a tree's master and last index
; (pw_ix, pw_mst), each marked visible. Carry set, A = $27 for an eof
; past its storage type or a sparse end (a 0 pointer there: refused,
; not guessed), or a read's error.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
pw_load:
        jsr pw_hbiof
        bcc @hb
        rts
@hb:
        lda f:pw_hstt
        cmp #2
        beq @sap
        bcs @tree
        lda f:pw_hbi            ; a seedling: its one block
        bne @dam
        lda f:pw_hkey
        sta f:pw_hblk
        brl @dat
@sap:   lda f:pw_hbi
        cmp #256
        bcs @dam
        lda f:pw_hkey
        sta f:pw_ixb
        sta f:pw_vix
        jsr pd_blk
        bcs @io
        ldx #$01FE
@ci:    lda f:PD_BUF_L,x
        sta f:pw_ix,x
        dex
        dex
        bpl @ci
        lda #$0000
        sta f:pw_ixj
        bra @blk
@dam:   lda #$0027
        sec
        rts
@io:    lda f:pd_ferr
        sec
        rts
@tree:  lda f:pw_hkey
        sta f:pw_vmst
        jsr pd_blk
        bcs @io
        ldx #$01FE
@cm:    lda f:PD_BUF_L,x
        sta f:pw_mst,x
        dex
        dex
        bpl @cm
        lda f:pw_hbi            ; its index block: master[hbi >> 8]
        xba
        and #$00FF
        cmp #128
        bcs @dam
        sta f:pw_ixj
        tax
        lda f:pw_mst+256,x
        xba
        and #$FF00
        sta f:pw_t
        lda f:pw_mst,x
        and #$00FF
        ora f:pw_t
        beq @dam
        sta f:pw_ixb
        sta f:pw_vix
        jsr pd_blk
        bcs @io
        ldx #$01FE
@ci3:   lda f:PD_BUF_L,x
        sta f:pw_ix,x
        dex
        dex
        bpl @ci3
@blk:   lda f:pw_hbi            ; the data block: index[hbi & 255]
        and #$00FF
        tax
        lda f:pw_ix+256,x
        xba
        and #$FF00
        sta f:pw_t
        lda f:pw_ix,x
        and #$00FF
        ora f:pw_t
        bne @r640
        brl @dam
@r640:
        sta f:pw_hblk
@dat:   lda f:pw_hblk
        jsr pd_blk
        bcc @r644
        brl @io
@r644:
        ldx #$01FE
@cd:    lda f:PD_BUF_L,x
        sta f:pw_dat,x
        dex
        dex
        bpl @cd
        lda f:pw_heof           ; visible when it holds a byte below eof
        ora f:pw_heof+2
        beq @nv
        lda f:pw_hblk
        sta f:pw_vdat
@nv:    clc
        rts

; pw_hbi := (pw_heof - 1) >> 9, or 0 for an empty file; carry set and
; A = $27 for an eof past what a tree holds (16 MB).
; Entry A16 I16; exit A16 I16.
pw_hbiof:
        lda f:pw_heof
        ora f:pw_heof+2
        bne @n
        sta f:pw_hbi
        clc
        rts
@n:     lda f:pw_heof
        sec
        sbc #1
        sta f:pw_t              ; (eof - 1), low word
        lda f:pw_heof+2
        sbc #0                  ; and high
        cmp #$0100
        bcs @big
        sta f:pw_hbi            ; (the high byte, for now)
        lda f:pw_t              ; ((hi << 16) | lo) >> 9 = hi << 7 | lo >> 9
        xba
        lsr a
        and #$007F
        sta f:pw_t
        lda f:pw_hbi
        asl a
        asl a
        asl a
        asl a
        asl a
        asl a
        asl a
        ora f:pw_t
        sta f:pw_hbi
        clc
        rts
@big:   lda #$0027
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
; most, by check()'s rules (U12, audit A1): each block's prev link the
; block it came from (the key block's 0), each next one inside the
; volume and of the directory's kind (pw_nextok). Carry set, A = $49 when
; there is none, $27 for a chain past PD_DIRMAX or one that breaks a
; rule (nothing written), pw_vol's $5A, or pd_blk's error.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
pw_slot:
        jsr pw_wonly            ; (#107: outside a writer's session, $27)
        bcc @w
        rts
@w:     jsr pw_vol              ; (the total and the bitmap, for the rules)
        bcc @v
        rts
@v:     lda f:pd_dkey
        sta f:pw_heb
        lda #PD_DIRMAX
        sta f:pw_t
        lda #$0000              ; (the block it came from: none)
        sta f:pw_k
        lda #4+39               ; (the key block: from its slot 1)
        sta f:pw_heo
@blk:   lda f:pw_heb
        jsr pd_blk
        bcc @prev
        lda f:pd_ferr
        rts
@prev:  lda f:PD_BUF_L
        cmp f:pw_k
        beq @look
@dam:   lda #$0027
        sec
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
        jsr pw_nextok
        bcs @dam
        lda f:pw_heb
        sta f:pw_k
        lda f:pw_s1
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
@full:  lda f:pw_sgrow          ; (a subfolder grows; the volume's doesn't)
        beq @could
        jmp pw_grow
@could: jmp pw_cangrow
@got:   clc
        rts

; A writer's session (pd_wchk, which its natives set after pd_begin):
; pd_entry's chain rule is on. Else carry set, A = $27: a writer entry
; that forgot the flag fails closed, never walks a chain tolerantly
; (reviewer #107). A hard disk's volume: A = $2B (bridge.s sc_ro).
; Entry A16 I16; exit A16 I16. A clobbered.
pw_wonly:
        lda f:pd_wchk
        beq @no
        jmp sc_ro               ; a hard disk's volume: $2B, Errno 30, before
                                ; anything is read (scsi U8, lead #49)
@no:    lda #$0027
        sec
        rts

; A, the next block in folder pd_dkey's chain, can be one (check()'s
; rules, U12): inside the volume (pw_vol's pw_tot), and of the
; directory's kind: the volume directory's from block 3 to before the
; bitmap, a folder's past the bitmap. Carry clear, pw_s1 = A; carry set,
; A = $27.
; Entry A16 I16; exit A16 I16.
pw_nextok:
        sta f:pw_s1
        cmp f:pw_tot
        bcs @bad
        lda f:pd_dkey
        cmp #2
        beq @vol
        lda f:pw_s1             ; a folder's: past the bitmap
        cmp f:pw_bmap
        beq @bad
        bcc @bad
        bra @ok
@vol:   lda f:pw_s1             ; the volume's: 3 up to the bitmap
        cmp #3
        bcc @bad
        cmp f:pw_bmap
        bcs @bad
@ok:    lda f:pw_s1
        clc
        rts
@bad:   lda #$0027
        sec
        rts

; The new entry at PD_BUF + pw_heo (its block read): a seedling of type
; pw_ctyp named pd_pnm, key pw_hkey, one block, eof 0, created and
; modified (pw_ctime, pw_stmp), version and min_version 0 (#2.7), access $E3, its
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
        lda f:pw_ctime          ; created at the open (U8c), modified now
        sta f:PD_BUF_L+$18,x
        lda f:pw_ctime+2
        sta f:PD_BUF_L+$1A,x
        lda f:pw_stmp
        sta f:PD_BUF_L+$21,x
        lda f:pw_stmp+2
        sta f:PD_BUF_L+$23,x
        lda f:pd_dkey
        sta f:PD_BUF_L+$25,x
        rts

; pw_write: A bytes from [pw_src] onto the open file's end. Each data
; block goes to the disk as it fills (unlinked until a commit: a cut
; leaks it); the file grows seedling to sapling to tree in RAM.
; A = 0, carry clear. Carry set, A = $43 (no file open), the poisoning
; error (a handle poisoned stays so), or $48 (the disk full), $4D (past
; a tree's 128 index blocks), $2E (another disk) or an I/O error, each
; of which poisons it. The handle is marked poisoned while a call runs,
; so a raise out of one (KILL or Ctrl-C, from pd_blk's poll) leaves it
; so: its close commits nothing (#2.8).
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
        lda #$01                ; (pw_dat changed)
        sta f:pw_dd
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

; pw_flush: the open file committed (pw_commit), the handle still open.
; Nothing written when nothing changed since the last commit. Carry and
; A as pw_write's.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
pw_flush:
        jsr pw_enter
        bcc @go
        rts
@go:    jsr pw_commit
        bcc @ok
        brl pw_fail
@ok:    brl pw_leave

; pw_close: the file committed (pw_commit), then the pool's unused
; blocks freed (the bitmap last: nothing points at them), and the handle
; closed. A poisoned handle closes with its error and writes nothing (a
; volume swapped meanwhile must get no write). Carry set, A = $43 with
; no file open.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
pw_close:
        lda f:pw_hst
        bne @open
        lda #$0043
        sec
        rts
@open:  cmp #1
        beq @ok
        lda f:pw_herr           ; ENOSPC: what it took given back (U12)
        cmp #$0048
        bne @shut
        jsr pw_giveback
@shut:  lda #$0000
        sta f:pw_hst
        sta f:pw_swu
        sta f:pw_obj
        sta f:pw_obj+2
        lda f:pw_herr
        sec
        rts
@ok:    jsr pw_enter
        lda #$0001              ; (the commit leaves its originals to us)
        sta f:pw_keep
        jsr pw_commit
        php
        pha
        lda #$0000
        sta f:pw_keep
        pla
        plp
        bcc @free
        brl pw_failc
@free:  lda f:pw_fn             ; the copies' originals, then the pool's
        asl a                   ; rest, in one bitmap write (U8c, #55)
        tax
@c0:    dex
        dex
        bmi @c1
        lda f:pw_fl,x
        sta f:pw_new,x
        bra @c0
@c1:    lda f:pw_fn
        sta f:pw_t
        lda f:pw_pi
        sta f:pw_i
@cp:    lda f:pw_i
        cmp f:pw_pn
        bcs @all
        asl a
        tax
        lda f:pw_pool,x
        pha
        lda f:pw_t
        asl a
        tax
        pla
        sta f:pw_new,x
        lda f:pw_t
        inc a
        sta f:pw_t
        lda f:pw_i
        inc a
        sta f:pw_i
        bra @cp
@all:   lda #$0000
        sta f:pw_fn
        lda f:pw_t
        beq @done
        jsr pw_idchk
        bcs @fc
        lda f:pw_t
        jsr pw_free
        bcc @done
@fc:    brl pw_failc
@done:  lda #$0000
        sta f:pw_hst
        sta f:pw_pn
        sta f:pw_pi
        sta f:pw_swu
        sta f:pw_obj            ; (no file object to watch: U8b)
        sta f:pw_obj+2
        clc
        rts

; A handle poisoned by ENOSPC (a clean error: the disk as the last
; commit left it, plus blocks it took that nothing points at) gives them
; back (U12, audit A5, #102): the list (pw_tk) and the pool's rest, in
; one bitmap write, after pw_ident says the disk is still the one it
; opened and every one of them still reads as used in its bitmap (#107.1).
; A list that overflowed, another disk, a block already free, or any
; error: nothing written (the blocks stay leaked, as before). pw_herr
; kept.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
pw_giveback:
        lda f:pw_tkn
        cmp #$FFFF
        bne @go
        rts
@go:    lda f:pw_pi             ; the pool's rest after the list
        sta f:pw_i
@cp:    lda f:pw_i
        cmp f:pw_pn
        bcs @n
        asl a
        tax
        lda f:pw_pool,x
        pha
        lda f:pw_tkn
        asl a
        tax
        pla
        sta f:pw_tk,x
        lda f:pw_tkn
        inc a
        sta f:pw_tkn
        lda f:pw_i
        inc a
        sta f:pw_i
        bra @cp
@n:     lda #$0000
        sta f:pw_pn
        sta f:pw_pi
        lda f:pw_tkn
        bne @id
        rts
@id:    lda f:pw_hu
        M8
        sta f:pd_unit
        M16
        jsr pw_ident
        bcs @r
        jsr pw_bitmap
        bcc @chk
@r:     rts
@chk:   lda #$0000              ; each one checked before any is touched
        sta f:pw_i
@c:     lda f:pw_i
        asl a
        tax
        lda f:pw_tk,x
        cmp f:pw_tot
        bcs @x
        cmp f:pw_bmap
        beq @x
        bcc @x
        jsr pw_mask             ; and marked used now (#107.1: these are
        M8                      ; this handle's, as pw_ident's own rule;
        and f:PD_BUF_L,x        ; one free already: another disk, free
        M16                     ; none)
        and #$00FF
        bne @x
        lda f:pw_i
        inc a
        sta f:pw_i
        cmp f:pw_tkn
        bne @c
        lda #$0000
        sta f:pw_i
@f:     lda f:pw_i
        asl a
        tax
        lda f:pw_tk,x
        jsr pw_mask
        M8
        ora f:PD_BUF_L,x
        sta f:PD_BUF_L,x
        M16
        lda f:pw_i
        inc a
        sta f:pw_i
        cmp f:pw_tkn
        bne @f
        lda #$0000
        sta f:pw_tkn
        lda f:pw_bmap
        jmp pd_wblk
@x:     rts

;  At >>> (repl.s ts_repl, U8, #26): the writer a hard stop left (KILL,
; as os._exit) is abandoned: nothing written, the file on the disk as it
; was (copy-on-write), its new blocks leaked. Else one a run() left open
; is committed and closed, as CPython's exit closes it (run()'s end, an
; uncaught exception, an uncaught Ctrl-C). One opened at >>> stays open
; across statements. A commit that fails says so (the data not saved).
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
pw_atprompt:
        lda f:pw_kill
        bne @drop
        lda f:pw_drop           ; (a dropped writer's object: committed,
        bne @com                ; as CPython's refcount closes it, U8b)
        lda f:pw_inrun
        beq @x
@com:
        lda f:pw_hst
        beq @x
        jsl pd_begin_l
        lda #$0001              ; (the writer's lookups: strict, #104)
        sta f:pd_wchk
        jsr pw_close
        php
        jsl pd_done_l
        plp
        bcc @x
        lda #$0000
        sta f:pw_inrun
        sec                     ; (repl.s says it wasn't saved)
        rts
@drop:  jsr pw_reset
@x:     lda #$0000
        sta f:pw_inrun
        sta f:pw_drop
        clc
        rts

; A dropped writer (pw_drop: its file object unreachable at a collection,
; gc.s gc_wcheck) committed and closed natively, in a disk session of its
; own (U8b, #44: never inside the collection). Carry set, A = the error:
; then it is closed all the same.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
pw_dropped:
        lda f:pw_drop
        beq @x
        lda #$0000
        sta f:pw_drop
        lda f:pw_hst
        beq @x
        jsl pd_begin_l
        lda #$0001              ; (the writer's lookups: strict, #104)
        sta f:pd_wchk
        jsr pw_close
        php
        pha
        jsl pd_done_l
        pla
        plp
        rts
@x:     clc
        rts

; The writer abandoned (a reset: repl.s ts_init; a hard stop): nothing
; written, the handle gone, nothing watched.
; Entry A16 I16; exit A16 I16.
pw_reset:
        lda #$0000
        sta f:pw_need
        sta f:pw_obj
        sta f:pw_obj+2
        sta f:pw_drop
        sta f:pw_hst
        sta f:pw_swu
        sta f:pw_swhit
        sta f:pw_inrun
        sta f:pw_kill
        rts

; A writer on a 3.5" (pd_unit 1, 2) watches its drive's switched latch
; from here (U7e, #24): the latch cleared now (everything an open needs
; it reads fresh: the one-block cache forgotten too), then pd_wblk
; refuses ($2E) any block of that unit once a switch is seen, by it or
; by a read's vt_scan (pw_swhit, sticky until the handle closes). The
; 5.25" (a Disk II senses no swap) keeps the identity check alone.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
pw_watch:
        M8
        lda #$FF                ; (no block of any disk cached)
        sta f:pd_cunit
        M16
        jsr tc_none             ; (nor its track: track.s)
        lda #$0000
        sta f:pw_swhit
        lda f:pd_unit
        and #$00FF
        sta f:pw_swu
        beq @x
        jsr sn_close            ; (a session of its own, as vt_scan's)
        lda f:pd_on
        and #$00FF
        cmp #PD_ON
        bne @s
        jsl BR_PDOFF
@s:     lda f:pw_swu
        dec a
        jsr sn_begin
        bcs @x
        lda #SN_CLRSW
        jsr sn_cmd
        jsr sn_end
@x:     rts

; The handle open and not poisoned (else carry set, A = $43 or its
; error); then marked poisoned ($27) until pw_leave, pd_unit its, and the
; identity not yet checked in this call.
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
        lda #$0000
        sta f:pw_idok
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
        jsr pw_why
        sta f:pw_herr
        lda #2
        sta f:pw_hst
        lda f:pw_herr
        sec
        rts
; The same for pw_close, which closes it.
pw_failc:
        jsr pw_why
        sta f:pw_herr
        lda #$0000
        sta f:pw_hst
        sta f:pw_swu
        sta f:pw_obj
        sta f:pw_obj+2
        lda f:pw_herr
        sec
        rts
; Error A, said better (U12, audit A3): a Disk II can't sense a swap, so
; on unit 0 an error of the disk itself (an I/O error, a read back that
; doesn't match) is put to pw_ident. Another disk, or one whose header
; can't be read where the open read it, is $2E (the disk changed). The
; refusals that explain themselves keep their code.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
pw_why:
        cmp #$002E
        beq @x
        cmp #$0048
        beq @x
        cmp #$0049
        beq @x
        cmp #$004D
        beq @x
        cmp #$002B
        beq @x
        pha
        lda f:pw_hu
        bne @keep
        jsr pw_ident
        bcc @keep
        pla
        lda #$002E
        rts
@keep:  pla
@x:     rts

; The same for pw_open, which leaves no handle (what it took is leaked).
pw_failo:
        sta f:pw_herr
        lda #$0000
        sta f:pw_hst
        sta f:pw_swu
        lda f:pw_herr
        sec
        rts

; The identity checked once a call (pw_ident), before its first write.
; Carry set, A = the error.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
pw_idchk:
        lda f:pw_idok
        bne @ok
        jsr pw_ident
        bcc @y
        rts
@y:     lda #1
        sta f:pw_idok
@ok:    clc
        rts

; The disk under the handle is the one it opened (#10, #20): the volume
; header's name and creation stamp as pw_svid kept them; the entry's 39
; bytes as last read or written (pw_hent); and the handle's latest
; allocations (the pool's rest, and the last block taken) still marked
; used. Carry clear; carry set, A = $2E (another disk), or a read's
; error.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
pw_ident0:                      ; (pw_ident: track.s, the drive's own reads)
        lda #2
        jsr pd_blk
        bcc @r1104
        brl @io
@r1104:
        ldx #$0000
        M8
@v:     lda f:PD_BUF_L+4,x
        cmp f:pw_vid,x
        bne @sw8
        inx
        cpx #16
        bne @v
        ldx #$0000
@s:     lda f:PD_BUF_L+4+$18,x
        cmp f:pw_vid+16,x
        bne @sw8
        inx
        cpx #4
        bne @s
        M16
        lda f:pw_heb            ; the entry (none yet: a created file's
        beq @bm0                ; before its first commit, U8c)
        jsr pd_blk
        bcs @io
        jsr pw_cpent            ; (into pw_tent)
        ldx #$0000
        M8
@e:     lda f:pw_tent,x
        cmp f:pw_hent,x
        bne @sw8
        inx
        cpx #39
        bne @e
        M16
@bm0:   jsr pw_bitmap           ; the latest allocations: still used
        bcc @bm
        rts
@bm:    lda f:pw_last
        beq @pool
        jsr pw_used
        bcs @sw
@pool:  lda f:pw_pi
        sta f:pw_i
@pl:    lda f:pw_i
        cmp f:pw_pn
        bcs @ok
        asl a
        tax
        lda f:pw_pool,x
        jsr pw_used
        bcs @sw
        lda f:pw_i
        inc a
        sta f:pw_i
        bra @pl
@ok:    clc
        rts
@sw8:   M16
@sw:    lda #$002E
        sec
        rts
@io:    lda f:pd_ferr
        sec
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

; pw_vid := the volume header's name (16 bytes: storage type and length,
; then the name) and creation stamp (4), from block 2.
; Entry A16 I16; exit A16 I16. Carry set, A = a read's error.
pw_svid:
        lda #2
        jsr pd_blk
        bcc @rd
        lda f:pd_ferr
        rts
@rd:    ldx #$0000
        M8
@v:     lda f:PD_BUF_L+4,x
        sta f:pw_vid,x
        inx
        cpx #16
        bne @v
        ldx #$0000
@s:     lda f:PD_BUF_L+4+$18,x
        sta f:pw_vid+16,x
        inx
        cpx #4
        bne @s
        M16
        clc
        rts

; pw_hent := the entry's 39 bytes in PD_BUF (its block read); pw_cpent
; the same into pw_tent.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
pw_svent:
        lda f:pw_heo
        clc
        adc #PD_BUF_L & $FFFF
        tax
        ldy #pw_hent & $FFFF
        lda #38
        mvn PD_BUF_L, pw_hent
        phk
        plb
        rts
pw_cpent:
        lda f:pw_heo
        clc
        adc #PD_BUF_L & $FFFF
        tax
        ldy #pw_tent & $FFFF
        lda #38
        mvn PD_BUF_L, pw_tent
        phk
        plb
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
        lda #$0000
        sta f:pw_ixj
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
        bcc @mst                ; written (copied first if the disk's entry
        rts                     ; reaches it), then the master's first entry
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
        sta f:pw_ixj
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
; most, or one when fewer are free. The refill checks the identity
; first (its bitmap write is a metadata write, #20). Carry set, A = the
; error.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
pw_take:
        lda f:pw_pi
        cmp f:pw_pn
        bcc @have
        jsr pw_idchk
        bcc @id
        rts
@id:    lda f:pw_left           ; (left + 511) / 512 + 2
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
        sta f:pw_last
        pha                     ; (listed: taken since the commit)
        lda f:pw_tkn
        cmp #PW_TKMAX
        bcs @ovf
        asl a
        tax
        lda 1,s
        sta f:pw_tk,x
        lda f:pw_tkn
        inc a
        sta f:pw_tkn
        bra @tk
@ovf:   lda #$FFFF
        sta f:pw_tkn
@tk:    pla
        clc
        rts

; The commit (flush and close): the end's data block, then the index
; (and the master), each copied first if the disk's entry reaches it,
; then the entry in one write: storage type, key, blocks used, eof, the
; modification date and the backup bit ($20, as ProDOS sets it). Each
; block before it is already on the disk, so the entry's write is the
; step that makes them the file's (the swap). Then what the copies
; replaced is freed, and, at a replace's first commit, the old file.
; Nothing changed since the last commit: nothing written. Carry set, A =
; the error.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
pw_commit:
        lda f:pw_dd
        ora f:pw_ixd
        ora f:pw_mstd
        bne @go
        lda f:pw_heof
        cmp f:pw_deof
        bne @go
        lda f:pw_heof+2
        cmp f:pw_deof+2
        bne @go
        clc
        rts
@go:    jsr pw_putdat
        bcs @x
        lda f:pw_hstt
        cmp #2
        bcc @ent
        jsr pw_putix
        bcs @x
        jsr pw_putmst
        bcs @x
@ent:   jsr pw_idchk            ; the entry
        bcs @x
        jsr pw_stamp
        lda f:pw_heb
        bne @have
        jsr pw_mkfile           ; (a created file's first commit: U8c)
        bcc @e
@x:     rts
@have:  jsr pd_blk
        bcc @e
        lda f:pd_ferr
        sec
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
        lda f:PD_BUF_L+$1E,x    ; the backup bit
        ora #$20
        sta f:PD_BUF_L+$1E,x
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
        bcs @x
        jsr pw_svent            ; (the entry as now on the disk)
        lda #$0000              ; (what was taken is the file's now)
        sta f:pw_tkn
        lda f:pw_heof           ; what the disk's entry now reaches
        sta f:pw_deof
        lda f:pw_heof+2
        sta f:pw_deof+2
        lda #$0000
        sta f:pw_vdat
        sta f:pw_vix
        sta f:pw_vmst
        lda f:pw_heof
        ora f:pw_heof+2
        beq @v2
        lda f:pw_hblk
        sta f:pw_vdat
@v2:    lda f:pw_hstt
        cmp #2
        bcc @fr
        lda f:pw_ixb
        sta f:pw_vix
        lda f:pw_hstt
        cmp #3
        bne @fr
        lda f:pw_hkey
        sta f:pw_vmst
@fr:    lda f:pw_mline          ; a new file's PYNAMES line, after its
        beq @fr2                ; entry (#2.4, U8c)
        lda #$0000
        sta f:pw_mline
        jsr pw_mapline
        bcc @fr2
        rts
@fr2:   lda f:pw_keep           ; (a close frees them with its pool's rest)
        bne @old
        lda f:pw_fn             ; the copies' originals freed (the bitmap
        beq @old                ; last)
        ldx #PW_FMAX*2-2
@cf:    lda f:pw_fl,x
        sta f:pw_new,x
        dex
        dex
        bpl @cf
        lda f:pw_fn
        jsr pw_free
        bcc @r1519
        brl @x
@r1519:
        lda #$0000
        sta f:pw_fn
@old:   lda f:pw_okey           ; a replace's old file, at its first commit
        beq @done
        jsr pw_freeold
        bcc @r1525
        brl @x
@r1525:
        lda #$0000
        sta f:pw_okey
@done:  clc
        rts

; A (a block the disk's entry reaches, being copied) freed after the
; commit's swap.
; Entry A16 I16; exit A16 I16. X clobbered.
pw_tofree:
        pha
        lda f:pw_fn
        asl a
        tax
        pla
        sta f:pw_fl,x
        lda f:pw_fn
        inc a
        sta f:pw_fn
        rts

; pw_dat to its block (pw_hblk), when it changed; copied to a new block
; first when the disk's entry reaches it (pw_vdat), its pointer moved (the
; key, or the index's). Carry set, A = the error.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
pw_putdat:
        lda f:pw_dd
        bne @w
        clc
        rts
@w:     jsr pw_idchk
        bcs @x
        lda f:pw_hblk
        cmp f:pw_vdat
        bne @go
        jsr pw_take             ; a copy
        bcs @x
        pha
        lda f:pw_vdat
        jsr pw_tofree
        lda #$0000
        sta f:pw_vdat
        pla
        sta f:pw_hblk
        lda f:pw_hstt
        cmp #1
        bne @ix
        lda f:pw_hblk
        sta f:pw_hkey
        bra @go
@ix:    lda f:pw_hbi
        and #$00FF
        tax
        lda f:pw_hblk
        jsr pw_setp
@go:    ldx #$01FE
@c:     lda f:pw_dat,x
        sta f:PD_BUF_L,x
        dex
        dex
        bpl @c
        lda f:pw_hblk
        jsr pd_wblk
        bcs @x
        lda #$0000
        sta f:pw_dd
@x:     rts

; pw_ix to its block (pw_ixb), the same way: copied first when the
; disk's entry reaches it (pw_vix), its pointer moved (a sapling's key,
; or the master's entry pw_ixj).
pw_putix:
        lda f:pw_ixd
        bne @w
        clc
        rts
@w:     jsr pw_idchk
        bcs @x
        lda f:pw_ixb
        cmp f:pw_vix
        bne @go
        jsr pw_take
        bcs @x
        pha
        lda f:pw_vix
        jsr pw_tofree
        lda #$0000
        sta f:pw_vix
        pla
        sta f:pw_ixb
        lda f:pw_hstt
        cmp #2
        bne @m
        lda f:pw_ixb
        sta f:pw_hkey
        bra @go
@m:     lda f:pw_ixj
        tax
        lda f:pw_ixb
        jsr pw_setm
@go:    ldx #$01FE
@c:     lda f:pw_ix,x
        sta f:PD_BUF_L,x
        dex
        dex
        bpl @c
        lda f:pw_ixb
        jsr pd_wblk
        bcs @x
        lda #$0000
        sta f:pw_ixd
@x:     rts

; A tree's master to its block (pw_hkey), the same way (pw_vmst).
pw_putmst:
        lda f:pw_hstt
        cmp #3
        bne @no
        lda f:pw_mstd
        bne @w
@no:    clc
        rts
@w:     jsr pw_idchk
        bcs @x
        lda f:pw_hkey
        cmp f:pw_vmst
        bne @go
        jsr pw_take
        bcs @x
        pha
        lda f:pw_vmst
        jsr pw_tofree
        lda #$0000
        sta f:pw_vmst
        pla
        sta f:pw_hkey
@go:    ldx #$01FE
@c:     lda f:pw_mst,x
        sta f:PD_BUF_L,x
        dex
        dex
        bpl @c
        lda f:pw_hkey
        jsr pd_wblk
        bcs @x
        lda #$0000
        sta f:pw_mstd
@x:     rts

; A replace's old file (pw_okey, pw_ost) freed, after the swap: its key,
; and a sapling's data blocks or a tree's index blocks and theirs,
; PW_NMAX a bitmap write (a cut between them leaks the rest). A tree's
; master is kept in pd_index (prodos.s's, free outside pd_read) while its
; index blocks are walked through PD_BUF. Carry set, A = the error.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
pw_freeold:
        lda #$0000
        sta f:pw_bn
        lda f:pw_ost
        cmp #2
        beq @sap
        bcs @tree
        bra @key                ; a seedling: its block
@sap:   lda f:pw_okey
        jsr pw_fidx
        bcs @x
        bra @key
@tree:  lda f:pw_okey
        jsr pd_blk
        bcc @rd
        lda f:pd_ferr
        rts
@rd:    ldx #$01FE
@cm:    lda f:PD_BUF_L,x
        sta f:pd_index,x
        dex
        dex
        bpl @cm
        lda #$0000
        sta f:pw_wj
@j:     lda f:pw_wj
        tax
        lda f:pd_index+256,x
        xba
        and #$FF00
        sta f:pw_t
        lda f:pd_index,x
        and #$00FF
        ora f:pw_t
        beq @nj
        sta f:pw_wk
        jsr pw_fidx
        bcs @x
        lda f:pw_wk
        jsr pw_fadd
        bcs @x
@nj:    lda f:pw_wj
        inc a
        sta f:pw_wj
        cmp #128
        bcc @j
@key:   lda f:pw_okey
        jsr pw_fadd
        bcs @x
        lda f:pw_bn             ; the rest
        beq @ok
        jsr pw_free
        bcs @x
@ok:    clc
@x:     rts

; The data blocks index block A points at, each given to pw_fadd; the
; index re-read each time (pw_free's bitmap passes through PD_BUF).
pw_fidx:
        sta f:pw_wk
        lda #$0000
        sta f:pw_wi
@i:     lda f:pw_wk
        jsr pd_blk
        bcc @rd
        lda f:pd_ferr
        rts
@rd:    lda f:pw_wi
        tax
        lda f:PD_BUF_L+256,x
        xba
        and #$FF00
        sta f:pw_t
        lda f:PD_BUF_L,x
        and #$00FF
        ora f:pw_t
        beq @n
        jsr pw_fadd
        bcs @x
@n:     lda f:pw_wi
        inc a
        sta f:pw_wi
        cmp #256
        bcc @i
        clc
@x:     rts

; Block A put in pw_new for freeing; a full batch (PW_NMAX) freed.
pw_fadd:
        pha
        lda f:pw_bn
        asl a
        tax
        pla
        sta f:pw_new,x
        lda f:pw_bn
        inc a
        sta f:pw_bn
        cmp #PW_NMAX
        bcc @ok
        jsr pw_free
        bcs @x
        lda #$0000
        sta f:pw_bn
@ok:    clc
@x:     rts

; Pointer X (0-255) of pw_ix := A; of pw_mst (pw_setm). Each marks its
; block changed. A, X clobbered.
pw_setp:
        M8
        sta f:pw_ix,x
        xba
        sta f:pw_ix+256,x
        lda #$01
        sta f:pw_ixd
        M16
        rts
pw_setm:
        M8
        sta f:pw_mst,x
        xba
        sta f:pw_mst+256,x
        lda #$01
        sta f:pw_mstd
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


; ---- by Python name (U7d) -----------------------------------------------------

; pw_openpy: the Python path at [p1] (A bytes) opened for writing, mode
; pw_pmode (1 'w', 2 'a'); a new file of type pw_ctyp when it isn't
; there. Its folder is found as a read finds it (prodos.s pd_find, a
; volume's root a folder too), but '/X' is strict (pw_strict). The leaf
; is looked up as a read does (its folder's map, or the default
; spelling); there, it is pw_open'd; not, pw_crpy creates it. Carry set,
; A = $50, $40 (no leaf, a name a map can't hold, or a folder without a
; map and no default spelling, #18), $44 (its folder isn't there), $45
; (pw_strict), $27 (a map line naming no file), $49, or pw_open's and
; pw_create's errors.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
pw_openpy:
        sta f:pw_plen
        lda f:pw_hst
        beq @free
        lda #$0050
        sec
        rts
@free:  lda #$0000              ; the leaf: after the last '/'
        sta f:pw_sl
        tay
@sl:    tya
        cmp f:pw_plen
        bcs @sld
        lda [p1],y
        and #$00FF
        iny
        cmp #'/'
        bne @sl
        tya
        sta f:pw_sl
        bra @sl
@sld:   lda f:pw_sl
        cmp f:pw_plen
        bcc @leaf
        lda #$0040              ; (no leaf: "", "x/")
        sec
        rts
@leaf:  jsr vt_need             ; the volumes known, then '/X' ruled on
        bcc @st
        lda #$0028
        sec
        rts
@st:    jsr pw_strict
        bcc @par
        rts
@par:   lda #$0001              ; the folder
        sta f:pw_wdir
        lda f:pw_sl
        beq @p0
        dec a                   ; (without its '/')
@p0:    jsr pd_find
        pha
        lda #$0000
        sta f:pw_wdir
        pla
        bcs @isf
        lda f:pd_ferr
        bne @e
        lda #$0044
@e:     sec
        rts
@isf:   lda f:pd_est
        cmp #$000F
        beq @root
        cmp #$000D
        beq @sub
        lda #$0044              ; (a file, not a folder)
        sec
        rts
@root:  lda #2
        bra @fk
@sub:   lda f:pd_ekey
@fk:    sta f:pw_fold
        sta f:pd_dkey
        lda f:pd_unit
        and #$00FF
        sta f:pw_funit
        lda f:pw_sl             ; the leaf in its folder
        sta f:pd_cp
        lda f:pw_plen
        sta f:pd_ce
        lda #$0000
        sta f:pd_ferr
        jsr pd_spell
        bcs @spelt
        lda f:pd_ferr
        beq @new
        sec
        rts
@spelt: lda #$0000
        sta f:pd_ferr
        jsr pd_entry
        bcs @old
        lda f:pd_ferr
        bne @e2
        lda f:pd_mlen           ; a map line naming no file: refused
        beq @new
        lda #$0027
@e2:    sec
        rts
@old:   lda f:pw_pmode          ; there: opened
        jmp pw_open
@new:   jmp pw_crpy

; A write's '/X' (T7a's carry, #52, #23): a path from '/' whose first
; component isn't its leaf is refused ($45, carry set) when that
; component names an online volume (not the root) and a folder in the
; root too (by its Python name, or by its ProDOS name without regard to
; case: either reading is someone's), or when it names a volume seen since the reset that isn't
; online now (vt_seen; any when vt_seen was too small, vt_sovf). The
; root's own name is fine. Carry clear: not ambiguous.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
pw_strict:
        lda [p1]
        and #$00FF
        cmp #'/'
        beq @L1987
        brl @ok
@L1987:
        lda f:pw_plen           ; (pd_cend's end: the whole path)
        sta f:pd_pe
        lda #1
        sta f:pd_cp
        jsr pd_cend
        lda f:pd_ce
        cmp f:pw_plen           ; (the leaf itself: '/x')
        bcc @L1993
        brl @ok
@L1993:
        cmp #1
        bne @L1995
        brl @ok
@L1995:
        jsr vt_match
        bcc @notv
        lda f:vt_root           ; a volume: and a root folder of the name?
        and #$00FF
        jsr pd_setunit
        lda #2
        sta f:pd_dkey
        lda #$0000
        sta f:pd_ferr
        jsr pd_spell            ; by its Python name (the map's, or the
        bcc @byp                ; default spelling)
        jsr pd_entry
        bcc @byp
        lda f:pd_est
        cmp #$000D
        beq @amb
@byp:   lda f:pd_ferr
        bne @err
        lda f:pd_ce             ; and by its ProDOS name, as ProDOS's own
        sec                     ; tools would read it (without regard to
        sbc f:pd_cp             ; case): either is ambiguous
        cmp #16
        bcs @ok
        sta f:pd_pn
        lda f:pd_cp
        tay
        ldx #$0000
@cp:    txa
        cmp f:pd_pn
        bcs @look
        lda [p1],y
        jsr pd_upper
        M8
        sta f:pd_pnm,x
        M16
        inx
        iny
        bra @cp
@look:  jsr pd_entry
        bcc @nofold
        lda f:pd_est
        cmp #$000D
        beq @amb
@nofold:
        lda f:pd_ferr
        beq @ok
@err:   sec
        rts
@notv:  cmp #1                  ; the root's own name
        beq @ok
        jsr vt_wasvol           ; a volume once, not now?
        bcs @amb
        lda f:vt_sovf
        bne @amb
@ok:    clc
        rts
@amb:   lda #$0045
        sec
        rts

; pw_crpy: the leaf (pd_cp .. pd_ce of [p1]) created in folder pw_fold
; of unit pw_funit, and opened (pw_create). A folder with a name map
; (pd_mlen): the leaf must be a name the map can hold (printable, no
; space); its ProDOS name is the default spelling where that is valid
; and free, else pw_gen's; the map's 8 KB is checked first ($49); then
; the file is created, and its line appended to PYNAMES (#2.4). A folder
; without one: the default spelling, or $40 (#18).
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
pw_crpy:
        lda f:pd_mlen
        bne @map
        jsr pd_default          ; no map: the default spelling, or none
        bcs @c0
        lda #$0040
        sec
        rts
@c0:    jmp pw_create
@map:   lda f:pd_cp             ; a name the map can hold
        tay
@ck:    tya
        cmp f:pd_ce
        bcs @ok
        lda [p1],y
        and #$00FF
        cmp #'!'
        bcc @bad
        cmp #$7F
        bcs @bad
        iny
        bra @ck
@bad:   lda #$0040
        sec
        rts
@ok:    jsr pd_default          ; the default spelling, valid and free?
        bcc @gen
        jsr pw_name
        bcs @gen
        jsr pw_isfree
        bcs @gen
        bra @got
@gen:   jsr pw_gen              ; or the tool's
        bcc @got
        rts
@got:   lda f:pd_pn             ; the name kept (pw_open of PYNAMES
        sta f:pw_cnl            ; overwrites pd_pnm)
        ldx #$000E
@cn:    lda f:pd_pnm,x
        sta f:pw_cname,x
        dex
        dex
        bpl @cn
        lda f:pd_ce             ; the line's room: the map + py + 1 + pn + 1
        sec
        sbc f:pd_cp
        clc
        adc f:pd_pn
        adc #2
        adc f:pd_mlen
        cmp #PD_MAP_MAX+1
        bcc @room
        lda #$0049
        sec
        rts
@room:  lda f:pd_ce             ; the Python name, kept for its line at
        sec                     ; the first commit (U8c)
        sbc f:pd_cp
        sta f:pw_pyl
        lda f:pd_cp
        tay
        ldx #$0000
@py:    txa
        cmp f:pw_pyl
        bcs @pyd
        lda [p1],y
        M8
        sta f:pw_pyn,x
        M16
        inx
        iny
        bra @py
@pyd:   jsr pw_create           ; the file (written at its first commit)
        bcc @line
        rts
@line:  lda #$0001              ; then its line, after its entry
        sta f:pw_mline
        lda #$0000
        clc
        rts
pw_sp:  .byte " "
pw_cr:  .byte 13


; Carry clear when pd_pn/pd_pnm is free in folder pd_dkey: no entry of
; that name (without regard to case), none in its map (pd_map: any
; line's ProDOS name), and not PYNAMES. Carry set: taken, or A = an
; error (pd_ferr nonzero).
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
pw_isfree:
        lda #$0000
        sta f:pd_ferr
        jsr pd_entry
        bcs @no
        lda f:pd_ferr
        bne @no
        jsr pw_inmap
        bcs @no
        lda f:pd_pn             ; PYNAMES?
        cmp #7
        bne @yes
        ldx #$0000
@p:     lda f:pd_pnm,x
        and #$00FF
        sta f:pw_t
        lda f:s_pynames,x
        and #$00FF
        cmp f:pw_t
        bne @yes
        inx
        cpx #7
        bne @p
@no:    sec
        rts
@yes:   clc
        rts

; Carry set when pd_pnm is some line's ProDOS name in pd_map (pd_mlen
; bytes, its version line first), compared without regard to case.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
pw_inmap:
        ldx #PD_HEAD
@line:  txa
        cmp f:pd_mlen
        bcs @no
@sp:    lda f:pd_map,x          ; past the Python name and its space
        and #$00FF
        inx
        cmp #13
        beq @line
        cmp #' '
        bne @sp
        ldy #$0000              ; the ProDOS name against pd_pnm
@c:     txa
        cmp f:pd_mlen
        bcs @end
        lda f:pd_map,x
        and #$00FF
        cmp #13
        beq @end
        sta f:pw_t
        tya
        cmp f:pd_pn
        bcs @skip
        phx
        tyx
        lda f:pd_pnm,x
        plx
        jsr pd_upper
        pha
        lda f:pw_t
        jsr pd_upper
        cmp 1,s
        bne @ne
        pla
        inx
        iny
        bra @c
@ne:    pla
@skip:  lda f:pd_map,x          ; to the line's end
        and #$00FF
        inx
        cmp #13
        beq @line
        txa
        cmp f:pd_mlen
        bcc @skip
        bra @no
@end:   tya                     ; the whole name?
        cmp f:pd_pn
        beq @yes
        txa
        cmp f:pd_mlen
        bcs @no
        inx
        bra @line
@yes:   sec
        rts
@no:    clc
        rts

; pd_pn/pd_pnm := a free ProDOS name for the leaf (pd_cp .. pd_ce of
; [p1]) by honeycrisp-disk's rule (src/prodos.rs spell_dir): its default
; spelling (upper case, '_' as '.'; __init__.py as INIT.PY) split at its
; last '.' into a stem and an extension of 4 or fewer (the dot
; included); the stem's letters, digits and dots from its first letter
; (none: "X"); then for N = 1, 2, ...: the stem cut to 15 less the
; length of ".N" and the extension, its trailing dots dropped, then ".N"
; and the extension, until one is free (pw_isfree). Carry set, A = $49
; when N passes 99.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
pw_gen:
        lda f:pd_ce             ; __init__.py: as INIT.PY
        sec
        sbc f:pd_cp
        cmp #11
        bne @raw
        jsr pd_default
        bcc @raw
        lda f:pd_pn
        cmp #7
        bne @raw
        lda #4                  ; INIT / .PY
        sta f:pw_gsl
        lda #$4E49
        sta f:pw_gstem
        lda #$5449
        sta f:pw_gstem+2
        lda #3
        sta f:pw_gel
        lda #$502E
        sta f:pw_gext
        lda #$0059
        sta f:pw_gext+2
        brl @try
@raw:   lda #$0000              ; the last '.' or '_' (its offset in the
        sta f:pw_ga             ; leaf; 0: none, or the first character)
        lda f:pd_cp
        tay
@la:    tya
        cmp f:pd_ce
        bcs @lad
        lda [p1],y
        and #$00FF
        cmp #'.'
        beq @dot
        cmp #'_'
        bne @lan
@dot:   tya
        sec
        sbc f:pd_cp
        sta f:pw_ga
@lan:   iny
        bra @la
@lad:   lda #$0000
        sta f:pw_gel
        lda f:pw_ga             ; an extension: a dot past the first, and 4
        beq @noext              ; or fewer to the end
        lda f:pd_ce
        sec
        sbc f:pd_cp
        sec
        sbc f:pw_ga
        cmp #5
        bcs @noext
        sta f:pw_gel
        ldx #$0000              ; (its characters, upper case, '_' as '.')
        lda f:pd_cp
        clc
        adc f:pw_ga
        tay
@ex:    lda [p1],y
        jsr pw_dch
        M8
        sta f:pw_gext,x
        M16
        inx
        iny
        txa
        cmp f:pw_gel
        bcc @ex
        lda f:pw_ga             ; the stem: up to the extension
        bra @stem
@noext: lda f:pd_ce
        sec
        sbc f:pd_cp
@stem:  clc
        adc f:pd_cp
        sta f:pw_t              ; (the stem's end in [p1])
        lda #$0000
        sta f:pw_gsl
        lda f:pd_cp
        tay
@sc:    tya
        cmp f:pw_t
        bcs @scd
        lda f:pw_gsl
        cmp #15
        bcs @scd
        lda [p1],y
        jsr pw_dch
        iny
        cmp #'.'                ; letters, digits, dots; from a letter
        beq @sdot
        cmp #'0'
        bcc @sc
        cmp #'9'+1
        bcc @sdig
        cmp #'A'
        bcc @sc
        cmp #'Z'+1
        bcs @sc
        bra @sput
@sdot:
@sdig:  pha
        lda f:pw_gsl
        beq @sdrop              ; (not before the first letter)
        pla
        bra @sput
@sdrop: pla
        bra @sc
@sput:  pha
        lda f:pw_gsl
        tax
        pla
        M8
        sta f:pw_gstem,x
        M16
        inx
        txa
        sta f:pw_gsl
        bra @sc
@scd:   lda f:pw_gsl
        bne @try
        lda #1                  ; (none: X)
        sta f:pw_gsl
        lda #'X'
        sta f:pw_gstem
@try:   lda #1
        sta f:pw_gk
@k:     jsr pw_gcand            ; stem[..room] . k ext
        jsr pw_isfree
        bcs @taken
        clc
        rts
@taken: lda f:pd_ferr
        beq @nk
        sec
        rts
@nk:    lda f:pw_gk
        inc a
        sta f:pw_gk
        cmp #100
        bcc @k
        lda #$0049
        sec
        rts

; A = [p1]'s character A (low byte) as the default spelling has it:
; upper case, '_' as '.'.
pw_dch:
        jsr pd_upper
        cmp #'_'
        bne @x
        lda #'.'
@x:     rts

; pd_pn/pd_pnm := pw_gstem cut to 15 - len(".k" ext), its trailing dots
; dropped, then ".k" and pw_gext (k = pw_gk, 1 to 99).
pw_gcand:
        lda f:pw_gk             ; the tail's length: "." k ext
        cmp #10
        lda #2
        bcc @t1
        inc a
@t1:    clc
        adc f:pw_gel
        sta f:pw_t
        lda #15
        sec
        sbc f:pw_t
        cmp f:pw_gsl            ; the room for the stem
        bcc @cut
        lda f:pw_gsl
@cut:   tax
@trim:  txa                     ; its trailing dots dropped
        beq @copy
        dex
        lda f:pw_gstem,x
        and #$00FF
        cmp #'.'
        beq @trim
        inx
@copy:  txa
        sta f:pd_pn
        dex
        bmi @dot
@cs:    lda f:pw_gstem,x
        M8
        sta f:pd_pnm,x
        M16
        dex
        bpl @cs
@dot:   lda f:pd_pn             ; ".", then k
        tax
        lda #'.'
        jsr pw_pch
        lda f:pw_gk
        cmp #10
        bcc @one
        ldy #$0000              ; (tens)
@tens:  cmp #10
        bcc @td
        sbc #10
        iny
        bra @tens
@td:    pha
        tya
        clc
        adc #'0'
        jsr pw_pch
        pla
@one:   clc
        adc #'0'
        jsr pw_pch
        ldy #$0000              ; and the extension
@e:     tya
        cmp f:pw_gel
        bcs @end
        phx
        tyx
        lda f:pw_gext,x
        plx
        jsr pw_pch
        iny
        bra @e
@end:   txa
        sta f:pd_pn
        rts
; pd_pnm[X] := A (low byte); X + 1.
pw_pch:
        M8
        sta f:pd_pnm,x
        M16
        inx
        rts

; Carry clear when folder pd_dkey, full, could grow a block (a subfolder
; under PD_DIRMAX: pw_grow's own tests, nothing written), else carry set,
; A = $49.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
pw_cangrow:
        lda f:pw_t
        cmp #2
        bcc @full
        lda f:pd_dkey
        jsr pd_blk
        bcs @io
        lda f:PD_BUF_L+4
        and #$00F0
        cmp #$00E0
        bne @full
        clc
        rts
@full:  lda #$0049
        sec
        rts
@io:    lda f:pd_ferr
        sec
        rts

; A subfolder's chain grown a block (pw_slot found it full; pw_heb its
; last block): checked first (the header's parent pointer naming a
; folder entry whose key is this folder; the chain under PD_DIRMAX),
; then, in order (#5.5): the block allocated (the bitmap), written (its
; prev link, no entries), linked from the old last block, then the
; parent entry's eof and blocks used. pw_heb, pw_heo: the new block's
; first entry. Carry set, A = $49 (the volume's directory, which never
; grows, or a chain at PD_DIRMAX), $27 (a parent pointer that doesn't
; check), or an error.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
pw_grow:
        lda f:pw_t              ; (pw_slot's count of blocks left)
        cmp #2
        bcs @L2539
        brl @full
@L2539:
        lda f:pd_dkey
        jsr pd_blk
        bcc @L2542
        brl @io
@L2542:
        lda f:PD_BUF_L+4
        and #$00F0
        cmp #$00E0
        beq @L2546
        brl @full
@L2546:
        lda f:PD_BUF_L+4+$23    ; the parent's block and entry number
        sta f:pw_pb
        lda f:PD_BUF_L+4+$25
        and #$00FF
        bne @L2551
        brl @dam
@L2551:
        cmp #14
        bcc @L2553
        brl @dam
@L2553:
        dec a                   ; its offset: 4 + 39 (n - 1)
        sta f:pw_s1
        asl a
        asl a
        asl a
        sta f:pw_po
        asl a
        asl a
        clc
        adc f:pw_po
        sec
        sbc f:pw_s1
        clc
        adc #4
        sta f:pw_po
        lda f:pw_pb
        jsr pd_blk
        bcc @L2571
        brl @io
@L2571:
        lda f:pw_po
        tax
        lda f:PD_BUF_L,x        ; a folder's entry, keyed at this folder
        and #$00F0
        cmp #$00D0
        beq @L2577
        brl @dam
@L2577:
        lda f:PD_BUF_L+$11,x
        cmp f:pd_dkey
        beq @L2580
        brl @dam
@L2580:
        lda #1                  ; the block (the bitmap)
        jsr pw_alloc
        bcs @x
        jsr pw_zbuf             ; written: prev = the last, next = 0
        lda f:pw_heb
        sta f:PD_BUF_L
        lda f:pw_new
        jsr pd_wblk
        bcs @x
        lda f:pw_heb            ; linked
        jsr pd_blk
        bcs @io
        lda f:pw_new
        sta f:PD_BUF_L+2
        lda f:pw_heb
        jsr pd_wblk
        bcs @x
        lda f:pw_pb             ; the parent's eof and blocks used
        jsr pd_blk
        bcs @io
        lda f:pw_po
        tax
        lda f:PD_BUF_L+$15,x
        clc
        adc #512
        sta f:PD_BUF_L+$15,x
        M8
        lda f:PD_BUF_L+$17,x
        adc #0
        sta f:PD_BUF_L+$17,x
        M16
        lda f:PD_BUF_L+$13,x
        inc a
        sta f:PD_BUF_L+$13,x
        lda f:pw_pb
        jsr pd_wblk
        bcs @x
        lda f:pw_new
        sta f:pw_heb
        lda #4
        sta f:pw_heo
        clc
@x:     rts
@full:  lda #$0049
        sec
        rts
@dam:   lda #$0027
        sec
        rts
@io:    lda f:pd_ferr
        sec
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

