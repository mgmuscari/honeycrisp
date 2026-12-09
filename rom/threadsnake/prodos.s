; =====================================================================
; ProDOS, read-only, for import and open() (T6a U5). Bank $FF's own
; ROM below Palimpsest ($FF:0000-$C0FF, mailbox #3, #6.4), code reached
; only through the LONG veneers here (DBR = $FF while it runs: bank 0's
; I/O is never read with it, only through the bridge's rdblk).
;
; A path is Python's: components split by '/', from the disk's root (a
; leading '/' is the root itself; a volume's name is never part of a
; path, so a folder may share it: U8c, lead #33a). Each
; component is found through its directory's name map, PYNAMES
; (docs/threadsnake-disks.md): where a directory has one, it alone
; decides, comparing the Python name byte for byte; a directory without
; one is read by the default spelling (upper case, '_' as '.',
; __init__.py as INIT.PY), compared without regard to case.
; Blocks come from the bridge's rdblk (bridge.s) into PD_BUF ($00:6C00),
; the motor left on until pd_done (pd_off) turns it off. Before each,
; vm_poll: KILL and Ctrl-C stop a read between blocks (U5b, #21).
; A disk's own pointers are input (U5b, reviewer #19): a directory's
; chain is walked for PD_DIRMAX blocks at most, a key block of 0 and a
; seedling's eof past its block are errors, and the header's entry
; length, entries per block and file count are never read (13 entries of
; 39 bytes a block, as ProDOS 8's).
; =====================================================================
        .org $FF0000

pd_dkey  = $030200          ; the directory being read: its key block
pd_dblk  = $030202          ; and the block of it in PD_BUF
pd_est   = $030204          ; the entry found: its storage type,
pd_ekey  = $030206          ; key block,
pd_eeof  = $030208          ; eof (3 bytes, then 0),
pd_etyp  = $03020C          ; file type
pd_cp    = $03020E          ; the path: where the component being found
pd_ce    = $030210          ; starts and ends in it (offsets from p1)
pd_pe    = $030212          ; and where the path ends
pd_pn    = $030214          ; the ProDOS name sought: its length,
pd_pnm   = $030216          ; and 15 characters
pd_left  = $030226          ; pd_read: bytes still to put
pd_put   = $030228          ; and where the next go (offset from p0)
pd_ix    = $03022A          ; and which block of the file
pd_mlen  = $03022C          ; the name map's length in pd_map
pd_ferr  = $03022E          ; a ProDOS error met (0: none), or PD_EMAP
pd_nblk  = $030230          ; pd_entry: directory blocks it may still read
fl_keep  = $030234          ; modules.s <findsrc>: the motor kept on for the
                            ; second try
pd_mkey  = $030232          ; the folder whose name map pd_map holds, in this
                            ; session (pd_begin .. pd_done; 0: none): a
                            ; second lookup there reads it no more (U8b)
pd_unit  = $030236          ; the lookup's volume: its unit (0: slot 6 drive 1;
                            ; 1, 2: the 3.5" drives; T7a U4)
pd_cblk  = $030238          ; the block PD_BUF holds, read in this session,
pd_cunit = $03023A          ; and its unit ($FF: none)
pd_munit = $03023B          ; the unit whose folder pd_mkey names
pd_rnm   = $03023C          ; pd_find: the first component is the root's own
                            ; name (1), not another volume's (#27.1)
pd_scan  = $03023E          ; the 3.5" drives' status read this session (1)
pd_cerr  = $03024E          ; and the cached block's error (0: read): a block
                            ; that failed fails again at once, this session
; The volume table (T7a U4, #5, #8), kept for a reset (vt_reset):
vt_root  = $030250          ; the root's unit ($FF: not decided)
vt_sync  = $030251          ; bit u: unit u's '/NAME' is in sys.path
vt_ent   = $030260          ; unit u's entry, 16 bytes at vt_ent + 16u: its
                            ; name's length (0: no volume; $FF: not read),
                            ; then the name as its disk has it (upper case)
                            ; (VT_UNITS, SC_FIRST, SC_UNITS: defs.s: units
                            ; 3-7 are the SCSI card's, scsi U8)
        .assert VT_UNITS <= 8, "vt_sync holds a bit a unit"
vt_own   = vt_ent + 16*VT_UNITS ; unit u's '/NAME' str the ROM put in sys.path,
                            ; at vt_own + 4u (0: none): taken out again by
                            ; identity, so a program's own entry is never
                            ; touched (U5b, #54). A GC root (gc.s gc_roots,
                            ; U5c): an address it names can't be reused.
vt_seen  = $006A70          ; T7b U7d: each volume name read since the
                            ; (in bank 0 since scsi U8: bank $03 holds the
                            ; eight units' entries up to cp_imn; bridge.s
                            ; asserts its room there)
VT_SEEN  = 5                ; reset (a length, 15 characters; 0: free), so
                            ; a write's '/X' can tell an ejected volume
                            ; from a folder (pw_strict); VT_SEEN at most,
vt_sovf  = vt_seen + 16*VT_SEEN ; then this set: some went unrecorded
vt_t1    = vt_sovf + 2      ; vt_saw's scratch
vt_t2    = vt_sovf + 4
sc_sz    = vt_t2 + 2        ; hd-writer (reviewer #2.4): each hard-disk unit's
                            ; partition size in blocks (SC_UNITS words; 0:
                            ; none), from the card's STATUS once a reset
                            ; (sc_unit): its blocks' bound
        .assert (sc_sz & $FFFF) + 2*SC_UNITS <= (pd_aux & $FFFF), "the partition sizes in bank 0"
VT_BAD   = $FE              ; an entry's length: a disk that can't be read
                            ; (online, so a root, but no name to match)
pd_index = $030400          ; a sapling's index block (512)
pd_map   = $036000          ; a directory's name map, read whole
PD_MAP_MAX = $2000          ; (src/prodos.rs MAP_MAX)
PD_DIRMAX = 64              ; (src/prodos.rs MAX_DIR_BLOCKS)
PD_EMAP  = $0100            ; pd_ferr: a name map past PD_MAP_MAX (no
                            ; ProDOS error: theirs are a byte)
PD_HEAD  = 20               ; the map's version line, its CR included
PD_BUF_L = $006C00          ; (bridge.s PD_BUF, long)
        .assert fl_keep + 2 <= pd_unit && pd_scan + 2 <= sn_trk && sn_spin < pd_cerr && pd_cerr + 2 <= vt_root && vt_own + 4*VT_UNITS <= cp_imn && cp_imn < pd_index && pd_index + 512 <= md_mods, "prodos.s's state in bank $03"
        .assert pd_map >= nm_heads + (NM_HASH+1)*2 && pd_map + PD_MAP_MAX <= rp_src, "the name map's room in bank $03"

        LONG pd_find_l, pd_find
        LONG pd_read_l, pd_read
        LONG pd_done_l, pd_done
        LONG pd_begin_l, pd_begin
        LONG pd_blk_l, pd_blk
        LONG pd_wblk_l, pd_wblkf
        LONG pd_wprot_l, pd_wprot
        LONG vt_need_l, vt_need
        LONG vt_reset_l, vt_reset
        LONG vt_sync1_l, vt_sync1
        LONG vt_stale_l, vt_stale
        LONG pd_loadmap_l, pd_loadmap   ; (modules.s bi_listdir)

; Carry set: the file or directory the Python path at [p1] (A bytes)
; names, its entry in pd_est, pd_ekey, pd_eeof, pd_etyp. Carry clear: A =
; 0 when it isn't there, else ProDOS's error ($27 I/O, $28 no disk, $2D
; a block past the disk) or PD_EMAP (pd_cp: where the component whose
; folder's map it is starts).
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered
; (p1 kept).
pd_find:
        sta f:pd_pe
        lda #$0000
        sta f:pd_ferr
        sta f:pd_cp
        sta f:pd_rnm
        lda #2                  ; the volume's directory
        sta f:pd_dkey
        jsr vt_need             ; the root (T7a U4: the volume table)
        bcc @root
        lda #$0028              ; (no volume online: no disk)
        sta f:pd_ferr
        brl @nf2
@root:  jsr pd_setunit
        lda f:pd_pe             ; "/...": from the root, as "..." is,
        bne @some               ; unless its first component names
        brl @nfr                ; another online volume (#5)
@some:  lda [p1]
        and #$00FF
        cmp #'/'
        bne @comp
        lda #1
        sta f:pd_cp
        jsr pd_cend
        lda f:pd_ce
        cmp f:pd_cp
        bne @vol
        brl @nfr
@vol:   jsr vt_match            ; carry set: that volume, A its unit
        bcc @notv
        jsr pd_setunit
        lda f:pd_ce             ; ('/VOL' alone is, as '/', no file)
        cmp f:pd_pe
        bcc @vrest
        brl @nfr
@vrest: inc a
        sta f:pd_cp
        bra @comp
@notv:  sta f:pd_rnm            ; (1: the root's own name, #27.1)
@comp:  jsr pd_cend             ; the next component: pd_cp .. pd_ce
        lda f:pd_ce
        cmp f:pd_cp
        beq @nf                 ; (empty: "a//b", or a trailing '/')
        jsr pd_spell            ; its ProDOS name (pd_pn)
        bcc @nf2
        jsr pd_entry            ; and its entry
        bcc @nf2
        lda f:pd_ce             ; the last?
        cmp f:pd_pe
        bcs @yes
        lda f:pd_est            ; no: it must be a directory
        cmp #$000D
        bne @nf
        lda f:pd_ekey
        sta f:pd_dkey
        lda #$0000
        sta f:pd_rnm
        lda f:pd_ce
        inc a
        sta f:pd_cp
        brl @comp
@yes:   sec
        rts
@nf2:   lda f:pd_ferr            ; (an error, or not there)
        bne @ret
        lda f:pd_rnm            ; not there, and the root's own name: the
        beq @ret                ; root itself (#27.1)
        lda #$0000
        sta f:pd_rnm
        lda f:pd_ce
        cmp f:pd_pe
        bcs @nfr                ; ('/ROOT' alone: as '/')
        inc a
        sta f:pd_cp
        brl @comp
@ret0:  lda #$0000
@ret:   clc
        rts
@nfr:   lda f:pw_wdir           ; a volume's root itself: no file, but a
        beq @nf                 ; write's folder (pdwrite.s pw_openpy, T7b
        lda #$000F              ; U7d): carry set, storage type $F, key 2
        sta f:pd_est
        lda #2
        sta f:pd_ekey
        sec
        rts
@nf:    lda #$0000
        clc
        rts

; pd_ce = where the component from pd_cp ends (a '/' or the path's end).
; Entry A16 I16; exit A16 I16. A, Y clobbered.
pd_cend:
        lda f:pd_cp
        tay
@l:     tya
        cmp f:pd_pe
        bcs @x
        lda [p1],y
        and #$00FF
        cmp #'/'
        beq @x
        iny
        bra @l
@x:     tya
        sta f:pd_ce
        rts

; A = the character A (low byte) upper-cased.
; Entry A16 I16; exit A16 I16.
pd_upper:
        and #$00FF
        cmp #'a'
        bcc @x
        cmp #'z'+1
        bcs @x
        sbc #$1F                ; (carry clear: - $20)
@x:     rts

; The ProDOS name of component pd_cp .. pd_ce of directory pd_dkey, in
; pd_pn / pd_pnm: its name map's line for it, or, with no map, the
; default spelling. Carry clear when it has none (a map without it, a
; name no spelling fits, or an error: pd_ferr).
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
pd_spell:
        jsr pd_loadmap          ; (pd_mlen: 0 when none)
        bcs @sp0
        rts
@sp0:
        lda f:pd_mlen
        bne @map
        brl pd_default
@map:   ldx #PD_HEAD            ; each line: "python prodos" CR
@line:  txa
        cmp f:pd_mlen
        bcc @ln0
        brl @no
@ln0:
        lda f:pd_cp             ; the Python name first, byte for byte
        tay
@py:    lda f:pd_map,x
        and #$00FF
        cmp #' '
        beq @sp
        cmp #13
        beq @skip
        sta f:pd_pnm            ; (scratch)
        tya
        cmp f:pd_ce
        bcs @skip
        lda [p1],y
        and #$00FF
        cmp f:pd_pnm
        bne @skip
        inx
        iny
        bra @py
@sp:    tya                     ; the whole component?
        cmp f:pd_ce
        bne @skip
        inx                     ; then the ProDOS name after the space
        lda #$0000
        sta f:pd_pn
@pn:    txa
        cmp f:pd_mlen
        bcs @got
        lda f:pd_map,x
        and #$00FF
        cmp #13
        beq @got
        phx
        pha
        lda f:pd_pn
        cmp #15
        bcs @long
        tax
        pla
        M8
        sta f:pd_pnm,x
        M16
        plx
        lda f:pd_pn
        inc a
        sta f:pd_pn
        inx
        bra @pn
@long:  pla
        plx
        bra @no
@got:   lda f:pd_pn
        beq @no
        sec
        rts
@skip:  txa                     ; to the next line
        cmp f:pd_mlen
        bcs @no
        lda f:pd_map,x
        and #$00FF
        inx
        cmp #13
        bne @skip
        brl @line
@no:    clc
@x:     rts

; The default spelling of pd_cp .. pd_ce: upper case, '_' as '.',
; __init__.py as INIT.PY. Carry clear when it isn't a ProDOS name (over
; 15, or not a letter first).
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
pd_default:
        lda f:pd_ce
        sec
        sbc f:pd_cp
        cmp #11
        bne @plain
        ldx #$0000              ; __init__.py?
        lda f:pd_cp
        tay
@i:     lda [p1],y
        and #$00FF
        cmp f:pd_init,x
        bne @plain
        inx
        iny
        cpx #11
        bne @i
        ldx #$0000
@ic:    lda f:pd_initp,x
        sta f:pd_pnm,x
        inx
        inx
        cpx #8
        bne @ic
        lda #7
        sta f:pd_pn
        sec
        rts
@plain: cmp #16
        bcs @no
        sta f:pd_pn
        ldx #$0000
        lda f:pd_cp
        tay
@c:     txa
        cmp f:pd_pn
        bcs @first
        lda [p1],y
        jsr pd_upper
        cmp #'_'
        bne @k
        lda #'.'
@k:     M8
        sta f:pd_pnm,x
        M16
        inx
        iny
        bra @c
@first: lda f:pd_pnm            ; a letter first, then letters, digits, '.'
        and #$00FF
        cmp #'A'
        bcc @no
        cmp #'Z'+1
        bcs @no
        sec
        rts
@no:    clc
        rts
pd_init:  .byte "__init__.py"
pd_initp: .byte "INIT.PY",0

; pd_mlen = directory pd_dkey's name map, read whole into pd_map (0:
; none, or one whose first line isn't THREADSNAKE NAMES 1 and a CR: its
; version, docs/threadsnake-disks.md). Carry clear on an error (pd_ferr),
; PD_EMAP for a map too big for pd_map.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
pd_loadmap:
        lda f:pd_mkey           ; (this session's: read already?)
        beq @load
        cmp f:pd_dkey
        bne @load
        sec
        rts
@load:  lda #$0000
        sta f:pd_mkey
        sta f:pd_mlen
        ldx #$0000              ; (its entry, by its ProDOS name)
@n:     lda f:s_pynames,x
        and #$00FF
        beq @nd
        M8
        sta f:pd_pnm,x
        M16
        inx
        bra @n
@nd:    txa
        sta f:pd_pn
        jsr pd_entry
        bcs @have
        lda f:pd_ferr            ; none: fine, unless an error
        beq @ok
        clc
        rts
@have:  lda f:pd_eeof+2         ; (it must fit)
        bne @big
        lda f:pd_eeof
        cmp #PD_MAP_MAX+1
        bcs @big
        sta f:pd_mlen
        lda #pd_map & $FFFF     ; read it into pd_map
        sta p0
        lda #^pd_map
        sta p0+2
        lda p1+2                ; (p1: the path, kept)
        pha
        lda p1
        pha
        jsr pd_read
        pla
        sta p1
        pla
        sta p1+2
        bcc @err
        lda f:pd_mlen           ; (pd_read: the CRs are the map's own)
        cmp #PD_HEAD            ; its version line, exactly
        bcc @none
        ldx #PD_HEAD-2
@v:     lda f:pd_map,x
        cmp f:s_mhead,x
        bne @none
        dex
        dex
        bpl @v
@ok:    lda f:pd_dkey           ; (kept for the session)
        sta f:pd_mkey
        sec
        rts
@none:  lda #$0000              ; (another version, or none: no map)
        sta f:pd_mlen
        bra @ok
@big:   lda #PD_EMAP            ; (a map too big: an error of its own)
        sta f:pd_ferr
        lda #$0000
        sta f:pd_mlen
        clc
        rts
@err:   lda #$0000
        sta f:pd_mlen
        clc
        rts
s_pynames: .byte "PYNAMES",0
s_mhead: .byte "THREADSNAKE NAMES 1",13
        .assert * - s_mhead = PD_HEAD, "the map's version line"

; Carry set: the entry named pd_pn / pd_pnm (case aside) in directory
; pd_dkey, in pd_est, pd_ekey, pd_eeof, pd_etyp. Carry clear when there
; is none, or on an error (pd_ferr).
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
pd_entry:
        lda #PD_DIRMAX
        sta f:pd_nblk
        lda f:pd_dkey
        sta f:pd_dblk
        lda #$0000              ; (3,s: the block the chain came from; the
        pha                     ; key block's prev link is 0)
        lda #$0001              ; (slot 0 of the key block: its header)
        pha
        lda f:pd_dblk           ; (a key block of 0: a damaged disk)
        bne @blk
@bad0:  brl @bad
@blk:   lda f:pd_dblk
        bne @blk0
        brl @none
@blk0:  lda f:pd_nblk           ; (a chain that loops: bounded)
        beq @bad0
        dec a
        sta f:pd_nblk
        lda f:pd_dblk
        jsr pd_block
        bcc @blk1
        brl @err
@blk1:  lda f:pd_wchk           ; a writer's lookup (#104: reads stay
        beq @slot               ; tolerant, to get files off damaged media):
        lda f:PD_BUF_L          ; its prev link the block we came from, as
        cmp 3,s                 ; check() has it (U12, audit A1): else a
        beq @slot               ; damaged chain, never followed
        brl @bad
@slot:  lda 1,s
        cmp #13
        bcs @next
        asl a                   ; 4 + 39 * slot
        asl a
        asl a
        sta f:pd_left           ; (scratch: 8 * slot)
        asl a
        asl a
        clc
        adc f:pd_left           ; 40 * slot
        sec
        sbc 1,s                 ; 39 * slot
        clc
        adc #4
        tax
        lda f:PD_BUF_L,x        ; its storage type and name's length
        and #$00FF
        cmp #$10
        bcc @skip               ; (deleted)
        and #$000F
        cmp f:pd_pn
        bne @skip
        phx
        txa                     ; p2: its name, in PD_BUF
        clc
        adc #(PD_BUF_L & $FFFF)+1
        sta p2
        lda #^PD_BUF_L
        sta p2+2
        ldx #$0000
@cmp:   txa
        cmp f:pd_pn
        bcs @found
        txy
        lda [p2],y
        jsr pd_upper
        sta f:pd_left           ; (scratch)
        lda f:pd_pnm,x
        jsr pd_upper
        cmp f:pd_left
        bne @ne
        inx
        bra @cmp
@ne:    plx
@skip:  lda 1,s
        inc a
        sta 1,s
        bra @slot
@next:  lda f:pd_dblk           ; (the block we came from)
        sta 3,s
        lda f:PD_BUF_L+2        ; the next block
        sta f:pd_dblk
        lda #$0000
        sta 1,s
        brl @blk
@found: plx
        pla
        pla
        lda f:PD_BUF_L,x
        and #$00FF
        lsr a
        lsr a
        lsr a
        lsr a
        sta f:pd_est
        lda f:PD_BUF_L+$10,x
        and #$00FF
        sta f:pd_etyp
        lda f:PD_BUF_L+$11,x
        sta f:pd_ekey
        lda f:PD_BUF_L+$15,x
        sta f:pd_eeof
        lda f:PD_BUF_L+$17,x
        and #$00FF
        sta f:pd_eeof+2
        sec
        rts
@none:  pla
        pla
        clc
        rts
@bad:   lda #$27
        sta f:pd_ferr
@err:   pla
        pla
        clc
        rts

; Block A of the lookup's volume (pd_unit) into PD_BUF; carry set on an
; error (pd_err = ProDOS's). KILL and Ctrl-C first (vm_poll: a raise,
; through ts_clear_native's motor off).
; Entry A16 I16; exit A16 I16. A, X, Y, t3 clobbered.
pd_block:
        pha
        jsl vm_poll_io_l
        pla
; pd_blk: block A of unit pd_unit (T7a U4, #4): unit 0 through the
; bridge's rdblk, units 1 and 2 through sony.s. One drive session at a
; time (#12): each kind ends the other's first, so neither reads with
; the other's IWM mode or enable, and rdblk's next read is a cold one.
pd_blk:
        pha                     ; (1,s: the block)
        cmp f:pd_cblk           ; (this session's last block, still in
        bne @fresh              ; PD_BUF: not read again, T7a U4)
        lda f:pd_cunit
        eor f:pd_unit
        and #$00FF
        bne @fresh
        pla
        lda f:pd_cerr
        beq @hit
        sta f:pd_ferr
        sec
        rts
@hit:   clc
        rts
@fresh: M8
        lda #$FF                ; (PD_BUF's no longer that block)
        sta f:pd_cunit
        M16
        jsr sc_blk              ; a hard disk's (bridge.s, scsi U8): done
        bcc @kind               ; there, its result in A and carry
        plx
        cmp #$0001
        rts
@kind:  lda f:pd_unit
        and #$00FF
        beq @rd0
        brl @s35
@rd0:   jsr sn_close            ; (a 3.5" session: ended)
        lda f:tc_dir            ; (pd_wblk's read-back: the drive's own)
        and #$00FF
        bne @rd
        lda 1,s                 ; from the track buffer, its track read
        jsr tc_blk0             ; whole first (track.s, trackread)
        bcc @tc
        cmp #$0000
        beq @rd                 ; (not from it: the block alone)
        plx
        brl @err
@tc:    plx
        brl @ok0
@rd:    lda 1,s
        jsl BR_RDBLK
        and #$00FF
        cmp #PD_BUSY            ; a recal under way: KILL and Ctrl-C, then
        bne @got                ; on with it (U11d)
        jsl vm_poll_io_l
        bra @rd
@got:   plx
        cmp #$0000
        beq @ok0
@err:   sta f:pd_ferr           ; (the block X and its error: cached)
        sta f:pd_cerr
        txa
        sta f:pd_cblk
        lda f:pd_unit
        M8
        sta f:pd_cunit
        M16
        lda f:pd_ferr
        sec
        rts
@ok0:   lda #$0000              ; (PD_BUF holds block X of the unit)
        sta f:pd_cerr
        txa
        sta f:pd_cblk
        lda f:pd_unit
        M8
        sta f:pd_cunit
        M16
@ok:    lda #$0000
        clc
        rts
@s35:   lda 1,s                 ; a 3.5" drive: 1,600 blocks
        cmp #SN_BLOCKS
        bcc @in
        plx
        lda #$002D
        brl @err
@in:    jsr tc_unit35           ; (another drive's track: forgotten)
        lda f:pd_on             ; (a 5.25" session: ended)
        and #$00FF
        cmp #PD_ON
        bne @open
        jsl BR_PDOFF
@open:  lda f:pd_unit           ; the drive's session, its motor up to
        and #$00FF              ; speed (busy while it spins up)
        dec a
        jsr sn_open
        bcc @map
        cmp #$0001
        bne @eo
        jsl vm_poll_io_l
        bra @open
@eo:    plx
        brl @err
@map:   lda 1,s
        jsr sn_map
        pha                     ; (1,s: the request; 3,s: the block)
        lda f:tc_dir            ; (a read-back, an identity: the drive's)
        and #$00FF
        bne @r35
        lda 1,s                 ; from the track buffer, its track-side
        jsr tc_blk35            ; read first (track.s, trackread)
        bcc @ok35
        cmp #$0000
        bne @e35                ; (not from it: the block alone)
@r35:   lda 1,s
        jsr sn_rdts
        bcc @ok35
        cmp #$0001              ; (busy: a seek's yield, or the retry)
        bne @e35
        jsl vm_poll_io_l
        bra @r35
@ok35:  ply
        plx
        brl @ok0
@e35:   ply
        plx
        brl @err

; pd_wblk (T7b U6): PD_BUF to block A of unit pd_unit, then read back
; from the drive and compared. The block is kept (pd_wsav) and the
; session's one-block cache forgets PD_BUF first; write-protect is read
; before any seek or store; unit 0 through the bridge's wrblk, units 1
; and 2 through sony.s's sn_wrts, one drive session at a time as
; pd_blk's. Then pd_blk reads the block (the cache forgotten: from the
; drive), and it must equal the block kept. KILL and Ctrl-C (vm_poll)
; get in while the drive spins up, seeks or recalibrates, never once a
; block's first store is made (pd_wpt; the 3.5" writes a block in one
; store session), so a stop never leaves half a block written. A 3.5"
; write wants 2.8 MHz: at 1 MHz ($C036) it is $27, nothing written.
; A = 0, carry clear: written; PD_BUF holds it and the cache names it
; (T7a's carry: a block written, then read, is what was written).
; Carry set, A = ProDOS's error, the cache naming nothing and PD_BUF the
; block meant: $2B write-protected (nothing written), $2D a block past
; the disk, $28 no disk, $27 I/O (its sector not found, the write cut
; short, or the read-back not what was written).
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
; pd_wblkf, the entry every writer calls (hd-writer U2b, reviewer #21):
; in a writer's session, a boot or bitmap block is $5A, nothing written
; (pw_fence). Only the bitmap layer (pw_bmflush) calls pd_wblk itself,
; past the fence, so no flag exists for a stop to leave set; a lint pins
; that (rom.rs only_the_bitmap_layer_calls_pd_wblk_past_the_fence).
pd_wblkf:
        jsr pw_fence
        bcc pd_wblk
        sta f:pd_ferr
        rts
pd_wblk:
        pha                     ; (1,s: the block)
        jsr tc_forget           ; (the track buffer's copy: gone first)
        M8
        lda #$FF                ; (PD_BUF is no longer a block read)
        sta f:pd_cunit
        M16
        ldx #$01FE
@sv:    lda f:PD_BUF_L,x
        sta f:pd_wsav,x
        dex
        dex
        bpl @sv
        lda f:pd_unit
        and #$00FF
        beq @w0
        cmp #SC_FIRST
        bcc @L35
        lda 1,s                 ; a hard disk: the card's WRITE BLOCK
        jsr sc_wrblk            ; (hd-writer), then read back as the
        cmp #$0000              ; floppies are
        bne @Lhe
        brl @back
@Lhe:   brl @err
@L35:   brl @w35
@w0:    jsr sn_close            ; (a 3.5" session: ended)
@w0l:   lda 1,s
        jsl BR_WRBLK
        and #$00FF
        cmp #PD_BUSY
        bne @w0d
        lda f:pd_wpt            ; (a store made: no poll until the block's
        and #$00FF              ; end)
        bne @w0l
        jsl vm_poll_io_l
        bra @w0l
@w0d:   cmp #$0000
        bne @L725
        brl @back
@L725:
        brl @err
@w35:   lda 1,s                 ; a 3.5" drive: 1,600 blocks
        cmp #SN_BLOCKS
        bcc @fast
        lda #$002D
        brl @err
@fast:  lda f:$00C036           ; at 2.8 MHz ($C036 bit 7), or refused: a
        and #$0080              ; slow write begins too late after its
        bne @in                 ; address field and can't keep the
        lda #$0027              ; handshake (sony.s sn_wfld)
        brl @err
@in:    lda f:pd_on             ; (a 5.25" session: ended)
        and #$00FF
        cmp #PD_ON
        bne @open
        jsl BR_PDOFF
@open:  lda f:pd_unit
        and #$00FF
        dec a
        jsr sn_open
        bcc @wp
        cmp #$0001
        bne @e35
        jsl vm_poll_io_l
        bra @open
@wp:    lda #SN_CSTIN           ; no disk: $28
        jsr sn_stat
        beq @disk
        lda #$0028
        bra @e35
@disk:  lda f:pd_unit           ; the writer's drive: its disk switched?
        and #$00FF              ; (pdwrite.s pw_watch, T7b U7e: $2E)
        cmp f:pw_swu
        bne @wpt
        lda f:pw_swhit
        bne @sw
        lda #SN_SWCH
        jsr sn_stat
        beq @wpt
        lda #$0001
        sta f:pw_swhit
@sw:    lda #$002E
        bra @e35
@wpt:   lda #SN_WRTPRT          ; protected (low): $2B, before the seek
        jsr sn_stat
        bne @map
        lda #$002B
        bra @e35
@map:   lda 1,s
        jsr sn_map
        pha                     ; (1,s: the request; 3,s: the block)
@r35:   lda 1,s
        jsr sn_wrts
        bcc @ok35
        cmp #$0001              ; (busy: a seek's yield, or the retry)
        bne @f35
        jsl vm_poll_io_l
        bra @r35
@f35:   ply
@e35:   brl @err
@ok35:  ply
@back:  M8                      ; read back, from the drive (the cache
        lda #$01                ; forgot PD_BUF above; the track buffer is
        sta f:tc_dir            ; passed by: tc_dir)
        M16
        lda 1,s
        jsr pd_blk
        php
        M8
        lda #$00
        sta f:tc_dir
        M16
        plp
        bcc @cmp
        lda f:pd_ferr
        bra @err
@cmp:   ldx #$01FE
@c:     lda f:PD_BUF_L,x
        cmp f:pd_wsav,x
        bne @diff
        dex
        dex
        bpl @c
        pla
        lda #$0000
        clc
        rts
@diff:  lda #$0027
@err:   sta f:pd_ferr           ; (A: the error)
        M8
        lda #$FF                ; (the cache names nothing)
        sta f:pd_cunit
        M16
        ldx #$01FE              ; PD_BUF: the block meant
@rs:    lda f:pd_wsav,x
        sta f:PD_BUF_L,x
        dex
        dex
        bpl @rs
        pla
        lda f:pd_ferr
        sec
        rts

; pd_wprot (T7b U8c, #56): unit pd_unit's disk write-protected? Its
; status only: A = 0, carry clear; carry set, A = $2B (protected), $28 (no
; disk) or a read's error. Nothing is written, nothing seeks.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
pd_wprot:
        jsr sc_wprot            ; a hard disk's: the card's STATUS
        bcc @fl                 ; (hd-writer)
        cmp #$0001
        rts
@fl:    lda f:pd_unit
        and #$00FF
        bne @s35
        jsr sn_close            ; (a 3.5" session: ended)
@l:     lda #$0000
        jsl BR_WPCHK
        and #$00FF
        cmp #PD_BUSY
        bne @d
        jsl vm_poll_io_l
        bra @l
@d:     cmp #$0000
        beq @ok
        sec
        rts
@ok:    clc
        rts
@s35:   lda f:pd_on             ; (a 5.25" session: ended)
        and #$00FF
        cmp #PD_ON
        bne @open
        jsl BR_PDOFF
@open:  lda f:pd_unit
        and #$00FF
        dec a
        jsr sn_open
        bcc @st
        cmp #$0001
        bne @e
        jsl vm_poll_io_l
        bra @open
@st:    lda #SN_CSTIN
        jsr sn_stat
        beq @in
        lda #$0028
@e:     sec
        rts
@in:    lda #SN_WRTPRT
        jsr sn_stat
        bne @ok
        lda #$002B
        sec
        rts

; Put the file found (pd_est, pd_ekey, pd_eeof: a seedling or a sapling)
; at [p0]: carry set and pd_left = its length, with CR LF and a lone CR
; made LF (CPython's universal newlines) unless it is the name map (whose
; lines end in CR: p0 = pd_map). Carry clear on an error (pd_ferr) or a
; tree file.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered
; (p0 kept).
pd_read:
        lda f:pd_eeof
        sta f:pd_left
        lda #$0000
        sta f:pd_put
        sta f:pd_ix
        lda f:pd_ekey           ; (a key block of 0: a damaged disk)
        beq @bad
        lda f:pd_est
        cmp #1
        beq @seed
        cmp #2
        beq @sap
@bad:   lda #$27                ; (a tree file: past what a str holds)
        sta f:pd_ferr
        clc
        rts
@seed:  lda f:pd_eeof+2         ; (an eof past its one block: damaged)
        bne @bad
        lda f:pd_eeof
        cmp #513
        bcs @bad
        lda f:pd_ekey
        jsr pd_block
        bcc @seedc
        brl @err
@seedc: jsr pd_copy
        bra @done
@sap:   lda f:pd_ekey           ; its index block, kept
        jsr pd_block
        bcc @sapc
        brl @err
@sapc:
        ldx #$01FE
@ix:    lda f:PD_BUF_L,x
        sta f:pd_index,x
        dex
        dex
        bpl @ix
@sb:    lda f:pd_left
        beq @done
        lda f:pd_ix
        tax
        lda f:pd_index+256,x    ; (the block's number: low, high halves)
        xba
        and #$FF00
        sta f:pd_dblk
        lda f:pd_index,x
        and #$00FF
        ora f:pd_dblk
        bne @rd
        M8                      ; (PD_BUF no longer a block's)
        lda #$FF
        sta f:pd_cunit
        M16
        lda #$0000
        ldx #$01FE              ; (a hole: zeros)
@z:     sta f:PD_BUF_L,x
        dex
        dex
        bpl @z
        bra @cp
@rd:    jsr pd_block
        bcc @cp
        brl @err
@cp:    jsr pd_copy
        lda f:pd_ix
        inc a
        sta f:pd_ix
        cmp #256
        bcc @sb
@done:  lda f:pd_eeof           ; its length; then the newlines
        sta f:pd_left
        lda p0
        cmp #pd_map & $FFFF
        bne @nl
        lda p0+2
        cmp #^pd_map
        beq @x
@nl:    jsl BR_PDOFF            ; (the read is over: the 5.25" motor off
                                ; first, so the pass runs fast, not at the
                                ; motor-detect's 1 MHz; trackread)
        jsr pd_newlines
@x:     sec
        rts
@err:   clc
        rts

; The motor off (bridge.s pd_off: the read is over, or an error left it),
; and the session's map forgotten. pd_begin starts a session: nothing kept
; from before it (a disk may have been swapped: a Disk II can't tell).
; Entry A16 I16; exit A16 I16. A clobbered.
pd_done:
        jsl BR_PDOFF
        jsr sn_close            ; (and a 3.5" session's: T7a U4)
pd_begin:
        lda #$0000
        sta f:pd_wchk           ; (a read's session: tolerant, #104)
        sta f:pd_mkey
        sta f:pd_scan           ; (the 3.5" drives' status: read again)
        lda #$FFFF              ; (nothing in PD_BUF from this session)
        sta f:pd_cunit
        jmp tc_none             ; (nor in the track buffer: track.s)

; ---- volumes (T7a U4, #5, #8, #27) ----------------------------------------------
; (pd_setunit and vt_unsync: bridge.s, beside the SCSI helpers, for
; bank $FF's room: scsi U8)

; A reset's table: nothing decided, nothing read, nothing in sys.path
; (ts_init).
; Entry A16 I16; exit A16 I16. A, X clobbered.
vt_reset:
        lda #$00FF              ; (vt_root $FF, vt_sync 0)
        sta f:vt_root
        ldx #16*(VT_UNITS-1)
@e:     lda #$00FF
        sta f:vt_ent,x
        txa
        sec
        sbc #16
        tax
        bpl @e
        lda #$00FF
        sta f:pd_munit
        ldx #4*VT_UNITS-2       ; (no '/NAME' of ours: sys.path is new too)
@o:     lda #$0000
        sta f:vt_own,x
        dex
        dex
        bpl @o
        ldx #16*VT_SEEN         ; (no name seen yet; vt_sovf clear)
@s:     sta f:vt_seen,x
        dex
        dex
        bpl @s
        rts

; Carry clear, A = the root's unit: the table read, as far as this
; lookup needs. The 3.5" drives' status is read once a session (CSTIN,
; SWITCHED; the motor off), and a drive's name read (its block 2, the
; motor on) only when its disk is new to the table. The root is decided
; once a reset: slot 6 drive 1 when it holds a ProDOS volume, else the
; first online 3.5" one. While no volume is online nothing is decided,
; so the next lookup probes again (T6a's cost, as before). Carry set:
; no volume online.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
vt_need:
        lda f:pd_scan
        bne @scanned
        lda #$0001
        sta f:pd_scan
        lda #$0001
        jsr vt_scan
        lda #$0002
        jsr vt_scan
        jsr sc_scan             ; (the card's, once a reset: bridge.s)
@scanned:
        lda f:vt_root
        and #$00FF
        cmp #$00FF
        bne @have
        lda #$0000              ; slot 6 drive 1's volume (its block 2)
        jsr vt_read
        ldx #$0000              ; the first online unit
@f:     lda f:vt_ent,x
        and #$00FF
        beq @nx
        cmp #$00FF
        bne @got
@nx:    txa
        clc
        adc #16
        tax
        cmp #16*VT_UNITS
        bcc @f
        sec                     ; (none: nothing decided)
        rts
@got:   txa
        lsr a
        lsr a
        lsr a
        lsr a
        M8
        sta f:vt_root
        M16
@have:  lda f:vt_root
        and #$00FF
        clc
        rts

; 3.5" unit A: its status, the motor off (a session of its own: any
; block session ended first). No disk: no volume. A disk switched (or
; never read): its name read again, then SWITCHED cleared (SN_CLRSW).
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
vt_scan:
        pha                     ; (1,s: the unit)
        jsr sn_close
        lda f:pd_on
        and #$00FF
        cmp #PD_ON
        bne @st
        jsl BR_PDOFF
@st:    lda 1,s
        dec a
        jsr sn_begin
        bcs @gone               ; (the enable never dropped: as no disk)
        lda #SN_CSTIN
        jsr sn_stat
        bne @out                ; (high: no disk)
        lda #SN_SWCH
        jsr sn_stat
        pha
        jsr sn_end
        pla
        beq @kept
        lda 1,s                 ; (switched: a writer's drive keeps it,
        cmp f:pw_swu            ; pdwrite.s pw_watch)
        bne @new
        lda #$0001
        sta f:pw_swhit
        bra @new                ; (switched: read its name again)
@kept:
        lda 1,s
        jsr vt_off
        lda f:vt_ent,x
        and #$00FF
        cmp #$00FF
        bne @x                  ; (known: kept)
@new:   lda 1,s
        jsr vt_read
        lda f:sn_on             ; (in the read's session: SWITCHED cleared)
        and #$00FF
        cmp 1,s
        bne @x
        lda #SN_CLRSW
        jsr sn_cmd
        bra @x
@out:   jsr sn_end
@gone:  lda 1,s
        jsr vt_off
        lda #$0000
        M8
        sta f:vt_ent,x
        M16
        lda 1,s                 ; (the unit's, not A's 0: U5b)
        jsr vt_unsync
@x:     pla
        rts

; Unit A's volume name, from its block 2 (a volume directory's header:
; storage type $F, the name's length, the name), into its entry; 0 when
; it can't be read or isn't ProDOS. Its '/NAME' to go into sys.path
; again.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
vt_read:
        pha
        jsr pd_setunit
        lda #2
        jsr pd_blk
        bcc @rd
        cmp #$0028              ; (no disk: no volume; any other error: a
        beq @none               ; disk is there, unreadable, VT_BAD)
        lda 1,s
        jsr vt_off
        lda #VT_BAD
        M8
        sta f:vt_ent,x
        M16
        bra @x
@rd:
        lda f:PD_BUF_L+4
        and #$00F0
        cmp #$00F0
        bne @none
        lda f:PD_BUF_L+4
        and #$000F
        beq @none
        pha                     ; (1,s: the length)
        lda 3,s
        jsr vt_off
        lda 1,s
        M8
        sta f:vt_ent,x
        M16
        ldy #$0000
        phb                     ; (DBR = $00: PD_BUF absolute)
        lda #$0000
        pha
        plb
        plb
@c:     lda (PD_BUF_L + 5) & $FFFF,y
        M8
        sta f:vt_ent+1,x
        M16
        inx
        iny
        tya
        cmp 2,s                 ; (the length, under the saved DBR)
        bcc @c
        plb
        pla
        lda 1,s                 ; (the name remembered: vt_saw)
        jsr vt_saw
        bra @x
@none:  lda 1,s
        jsr vt_off
        lda #$0000
        M8
        sta f:vt_ent,x
        M16
@x:     pla
        jsr vt_unsync
        rts

;  Unit A's name (its entry, just read) put in vt_seen, unless there
; already (compared without regard to case); vt_sovf set when it's full.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
vt_saw:
        jsr vt_off
        txa
        sta f:vt_t1             ; (its entry's offset)
        lda #$0000
        sta f:vt_t2             ; (the slot's)
@slot:  lda f:vt_t2
        cmp #16*VT_SEEN
        bcs @full
        tax
        lda f:vt_seen,x
        and #$00FF
        beq @put
        jsr vt_sameseen
        bcs @x
        lda f:vt_t2
        clc
        adc #16
        sta f:vt_t2
        bra @slot
@put:   ldy #$0000              ; its 16 bytes
@c:     tya
        clc
        adc f:vt_t1
        tax
        lda f:vt_ent,x
        pha
        tya
        clc
        adc f:vt_t2
        tax
        pla
        sta f:vt_seen,x
        iny
        iny
        cpy #16
        bcc @c
@x:     rts
@full:  lda #$0001
        sta f:vt_sovf
        rts

; Carry set when vt_seen's slot at vt_t2 names the entry at vt_t1: the
; lengths equal and the names, without regard to case.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
vt_sameseen:
        lda f:vt_t2
        tax
        lda f:vt_seen,x
        and #$00FF
        pha                     ; (1,s: the length)
        lda f:vt_t1
        tax
        lda f:vt_ent,x
        and #$00FF
        cmp 1,s
        bne @no
        ldy #$0001              ; the characters, 1 .. length
@c:     tya
        dec a
        cmp 1,s
        bcs @yes
        tya
        clc
        adc f:vt_t1
        tax
        lda f:vt_ent,x
        jsr pd_upper
        pha
        tya
        clc
        adc f:vt_t2
        tax
        lda f:vt_seen,x
        jsr pd_upper
        cmp 1,s
        bne @no2
        pla
        iny
        bra @c
@no2:   pla
@no:    pla
        clc
        rts
@yes:   pla
        sec
        rts

; Carry set when the component pd_cp .. pd_ce of [p1] is a name in
; vt_seen (without regard to case). For pw_strict.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
vt_wasvol:
        lda #$0000
        sta f:vt_t2
@slot:  lda f:vt_t2
        cmp #16*VT_SEEN
        bcs @no
        tax
        lda f:vt_seen,x
        and #$00FF
        beq @nx
        sta f:vt_t1             ; (the length against the component's)
        lda f:pd_ce
        sec
        sbc f:pd_cp
        cmp f:vt_t1
        bne @nx
        lda f:pd_cp
        tay
@c:     tya
        cmp f:pd_ce
        bcs @yes
        lda [p1],y
        jsr pd_upper
        pha
        tya
        sec
        sbc f:pd_cp
        clc
        adc f:vt_t2
        tax
        lda f:vt_seen+1,x
        jsr pd_upper
        cmp 1,s
        bne @ne
        pla
        iny
        bra @c
@ne:    pla
@nx:    lda f:vt_t2
        clc
        adc #16
        sta f:vt_t2
        bra @slot
@yes:   sec
        rts
@no:    clc
        rts

; X = unit A's entry's offset (16A).
vt_off: asl a
        asl a
        asl a
        asl a
        tax
        rts

; The first component (pd_cp .. pd_ce of [p1]) against the online
; volumes but the root, in unit order: carry set, A = the first unit
; whose name it is (compared without regard to case). Carry clear: A =
; 1 when it is the root's own name, else 0.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
vt_match:
        lda f:vt_root
        and #$00FF
        pha                     ; (3,s: the root, under the unit)
        lda #$0000
@u:     pha                     ; (1,s: the unit)
        cmp 3,s
        beq @nx
        jsr vt_cmp
        bcc @nx
        pla
        ply
        sec
        rts
@nx:    pla
        inc a
        cmp #VT_UNITS
        bcc @u
        pla                     ; the root's own name?
        jsr vt_cmp
        lda #$0000
        rol a
        clc
        rts

; Carry set when unit A's entry names the component pd_cp .. pd_ce.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
vt_cmp:
        jsr vt_off
        lda f:vt_ent,x
        and #$00FF
        beq @no
        cmp #16
        bcs @no                 ; ($FF: not read)
        sta f:pd_left           ; (its length against the component's)
        lda f:pd_ce
        sec
        sbc f:pd_cp
        cmp f:pd_left
        bne @no
        lda f:pd_cp
        tay
@c:     tya
        cmp f:pd_ce
        bcs @yes
        lda [p1],y
        jsr pd_upper
        sta f:pd_left           ; (scratch)
        lda f:vt_ent+1,x
        and #$00FF
        cmp f:pd_left
        bne @no
        inx
        iny
        bra @c
@yes:   sec
        rts
@no:    clc
        rts

; For sys.path (modules.s md_volsync): A = a 3.5" unit whose '/NAME'
; isn't there yet and should be: online, not the root, and not under the
; root's name or an earlier unit's. Each unit is looked at once until its
; name changes (vt_unsync). $FFFF: none left (or no root yet).
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
vt_sync1:
        lda f:vt_root
        and #$00FF
        cmp #VT_UNITS
        bcs @none
        lda #$0001
@u:     pha                     ; (1,s: the unit)
        jsr vt_bit
        and f:vt_sync
        and #$00FF
        bne @nx                 ; (looked at)
        lda 1,s
        jsr vt_bit
        M8
        ora f:vt_sync
        sta f:vt_sync
        M16
        lda f:vt_root
        and #$00FF
        cmp 1,s
        beq @nx                 ; (the root itself)
        tax                     ; (under the root's name?)
        lda 1,s
        jsr vt_same
        bcs @nx
        lda #$0000              ; (an earlier unit's?)
@e:     cmp 1,s
        bcs @take
        pha
        tax
        lda 3,s
        jsr vt_same
        pla
        bcs @nx
        inc a
        bra @e
@take:  lda 1,s                 ; (online?)
        jsr vt_off
        lda f:vt_ent,x
        and #$00FF
        beq @nx
        cmp #16
        bcs @nx
        pla
        rts
@nx:    pla
        inc a
        cmp #VT_UNITS
        bcc @u
@none:  lda #$FFFF
        rts

; Carry set when unit A's '/NAME' in sys.path (vt_own) is no longer its
; volume's: the ROM put one there, and its name has changed or gone since
; (vt_unsync cleared its bit).
; Entry A16 I16; exit A16 I16. A, X clobbered.
vt_stale:
        pha
        asl a
        asl a
        tax
        lda f:vt_own,x
        ora f:vt_own+2,x
        beq @no
        lda 1,s
        jsr vt_bit
        and f:vt_sync
        and #$00FF
        bne @no
        pla
        sec
        rts
@no:    pla
        clc
        rts

; A = 1 << unit A.
vt_bit: tax
        lda #$0001
@s:     dex
        bmi @x
        asl a
        bra @s
@x:     rts

; Carry set when units A and X are both online under one name.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
vt_same:
        phx
        jsr vt_off
        txy                     ; (Y: A's entry)
        pla
        jsr vt_off              ; (X: X's entry)
        phb                     ; (DBR = $03: both entries absolute)
        lda #^vt_ent * $0101
        pha
        plb
        plb
        M8
        lda vt_ent & $FFFF,x
        beq @no
        cmp #16
        bcs @no
        cmp vt_ent & $FFFF,y
        bne @no
        pha                     ; (1,s: characters left)
@c:     lda (vt_ent + 1) & $FFFF,x
        cmp (vt_ent + 1) & $FFFF,y
        bne @no1
        inx
        iny
        lda 1,s
        dec a
        sta 1,s
        bne @c
        pla
        M16
        plb
        sec
        rts
@no1:   pla
@no:    M16
        plb
        clc
        rts

; ---- open()'s file object (T6a U5) --------------------------------------------
; The source of its class, compiled the first time open() is called, into
; the prelude's module (prelude.s <open>, modules.s <filecode>): a file's
; text, read whole, and a place in it. Its repr is CPython's.
fl_src: .byte "class TextIOWrapper:",10
        .byte "\t__module__ = '_io'",10      ; (CPython's: T6a U6b)
        .byte "\tdef __init__(self, text, name, mode):",10
        .byte "\t\tself._t = text",10
        .byte "\t\tself._p = 0",10
        .byte "\t\tself.name = name",10
        .byte "\t\tself.mode = mode",10
        .byte "\t\tself.closed = False",10
        .byte "\t\tself._w = text is None",10    ; (T7b U8: a writer's text is
        .byte "\t\tif self._w:",10
        .byte "\t\t\t<fw>(5, self)",10
        .byte "\tdef _live(self):",10             ; on the disk, through <fw>)
        .byte "\t\tif self.closed:",10
        .byte "\t\t\traise ValueError('I/O operation on closed file.')",10
        .byte "\tdef _r(self):",10
        .byte "\t\tself._live()",10
        .byte "\t\tif self._w:",10
        .byte "\t\t\traise OSError('not readable')",10
        .byte "\tdef read(self, n=-1):",10
        .byte "\t\tself._r()",10
        .byte "\t\tt = self._t",10
        .byte "\t\tp = self._p",10
        .byte "\t\tif n is None or n < 0:",10
        .byte "\t\t\tself._p = len(t)",10
        .byte "\t\telse:",10
        .byte "\t\t\tself._p = min(p + n, len(t))",10
        .byte "\t\treturn t[p:self._p]",10
        .byte "\tdef readline(self):",10
        .byte "\t\tself._r()",10
        .byte "\t\tt = self._t",10
        .byte "\t\tp = self._p",10
        .byte "\t\ti = t.find('\\n', p)",10
        .byte "\t\tself._p = len(t) if i < 0 else i + 1",10
        .byte "\t\treturn t[p:self._p]",10
        .byte "\tdef readlines(self):",10
        .byte "\t\treturn list(self)",10
        .byte "\tdef __iter__(self):",10
        .byte "\t\tself._r()",10
        .byte "\t\treturn self",10
        .byte "\tdef __next__(self):",10
        .byte "\t\tline = self.readline()",10
        .byte "\t\tif not line:",10
        .byte "\t\t\traise StopIteration",10
        .byte "\t\treturn line",10
        .byte "\tdef write(self, s):",10
        .byte "\t\tself._live()",10
        .byte "\t\tif not self._w:",10
        .byte "\t\t\traise OSError('not writable')",10
        .byte "\t\tif not isinstance(s, str):",10
        .byte "\t\t\traise TypeError('write() argument must be str, not ' + type(s).__name__)",10
        .byte "\t\t<fw>(1, s)",10
        .byte "\t\treturn len(s)",10
        .byte "\tdef flush(self):",10
        .byte "\t\tself._live()",10
        .byte "\t\tif self._w:",10
        .byte "\t\t\t<fw>(2)",10
        .byte "\tdef close(self):",10
        .byte "\t\tif not self.closed:",10
        .byte "\t\t\tself.closed = True",10
        .byte "\t\t\tif self._w:",10
        .byte "\t\t\t\t<fw>(3)",10
        .byte "\tdef __enter__(self):",10
        .byte "\t\tself._live()",10
        .byte "\t\treturn self",10
        .byte "\tdef __exit__(self, *a):",10    ; (an exception on its way: close's
        .byte "\t\tif a[0] is None:",10       ; own error doesn't replace it, #2.8)
        .byte "\t\t\tself.close()",10
        .byte "\t\telse:",10
        .byte "\t\t\ttry:",10
        .byte "\t\t\t\tself.close()",10
        .byte "\t\t\texcept OSError:",10
        .byte "\t\t\t\tpass",10
        .byte "\tdef __repr__(self):",10
        .byte "\t\treturn '<_io.TextIOWrapper name=%r mode=%r encoding=%r>' % (self.name, self.mode, 'UTF-8')",10
        .byte 0

; ---- the prelude's helpers whose sources are here (gens.s gn_load, PL_FF0
; on) ---------------------------------------------------------------------------
gl_srcff:
        .word gl_import & $FFFF
        .word gl_save & $FFFF
        .word gl_intro & $FFFF
        .word gl_input & $FFFF
        .assert * - gl_srcff = (PL_LAST + 1 - PL_FF0) * 2, "a helper in $FF without its source"

; <save>((name, source)): source (None: the program buffer, run()'s) to
; the module NAME.py (T7b U9, #37): a module name or a path, '.py' added when it isn't
; there, its last part an identifier; through open('w'), so PYNAMES,
; the replace by swap and strict '/X' are its, with the blocks it needs
; counted first (<fw>(6): ENOSPC before anything is written, U12). None;
; ValueError for nothing to save, nothing written.
gl_save:
        .byte "def <save>(a):",10
        .byte "\tname, src = a",10
        .byte "\tif not isinstance(name, str):",10
        .byte "\t\traise TypeError('save() argument must be str, not ' + type(name).__name__)",10
        .byte "\tif src is not None and not isinstance(src, str):",10
        .byte "\t\traise TypeError('save() argument 2 must be str, not ' + type(src).__name__)",10
        .byte "\tpath = name if name.endswith('.py') else name + '.py'",10
        .byte "\tleaf = path.rsplit('/', 1)[-1][:-3]",10
        .byte "\tif not leaf or not (leaf[0] == '_' or leaf[0].isalpha()) or not all(c == '_' or c.isalnum() for c in leaf):",10
        .byte "\t\traise ValueError('save() takes a module name: ' + repr(name))",10
        .byte "\tif src is None:",10
        .byte "\t\tsrc = <fw>(4)",10
        .byte "\tif not src:",10
        .byte "\t\traise ValueError('nothing to save')",10
        .byte "\t<fw>(6, len(src))",10
        .byte "\tf = open(path, 'w')",10
        .byte "\ttry:",10
        .byte "\t\tf.write(src)",10
        .byte "\tfinally:",10
        .byte "\t\tf.close()",10
        .byte 0

; <intro>((mode, x)): dir(), help() and locals() (pause.s bi_dir: the
; modes). dir(x): vars(x)'s names, its class's and their bases' (__mro__),
; and a builtin value's methods and attributes, found by hasattr from
; mt_names' (rom.rs checks this list is theirs); never a <name>. help(x):
; CPython's first line, then the call's shape (<sig>) and the docstring's
; first line (a deviation: no pydoc); a builtin's, its help line (<sig>:
; helptext.s), an iigs function's first line naming iigs, the module
; sys.modules has it in.
; <input>((prompt,)): print writes the prompt, so an instance's __str__
; runs; input.s's <getline> reads the line.
gl_input:
        .byte "def <input>(a):",10
        .byte "\tprint(a[0], end='')",10
        .byte "\treturn <getline>()",10
        .byte 0
gl_intro:
        .byte "def <intro>(a):",10
        .byte "\tm, x = a",10
        .byte "\tif m == 0 or m == 4:",10
        .byte "\t\tif type(x) is list:",10
        .byte "\t\t\tx = dict(x)",10
        .byte "\t\t\tif '<ns>' in x:",10
        .byte "\t\t\t\tx = x['<ns>']",10
        .byte "\t\treturn x if m == 4 else sorted([k for k in x if k[:1] != '<'])",10
        .byte "\tif m == 1:",10
        .byte "\t\tn = []",10
        .byte "\t\ttry:",10
        .byte "\t\t\tn = list(vars(x))",10
        .byte "\t\texcept TypeError:",10
        .byte "\t\t\tpass",10
        .byte "\t\tif type(x).__name__ != 'module':",10
        .byte "\t\t\tc = x if isinstance(x, type) else type(x)",10
        .byte "\t\t\tif hasattr(c, '__mro__'):",10
        .byte "\t\t\t\tfor k in c.__mro__:",10
        .byte "\t\t\t\t\ttry:",10
        .byte "\t\t\t\t\t\tn.extend(vars(k))",10
        .byte "\t\t\t\t\texcept TypeError:",10
        .byte "\t\t\t\t\t\tpass",10
        .byte "\t\t\telse:",10
        .byte "\t\t\t\to = x",10
        .byte "\t\t\t\tif isinstance(x, type):",10
        .byte "\t\t\t\t\to = {str: '', list: [], dict: {}, set: set(), frozenset: frozenset(), tuple: (), int: 0, bool: False, range: range(0), slice: slice(0)}.get(x, x)",10
        .byte "\t\t\t\tn.extend([k for k in 'add append capitalize center clear close copy count denominator difference difference_update discard endswith extend find format fromkeys get imag index insert intersection intersection_update isalnum isalpha isdigit isdisjoint islower isspace issubset issuperset isupper items join keys ljust lower lstrip numerator partition pop popitem real remove replace reverse rfind rindex rjust rpartition rsplit rstrip send setdefault sort split splitlines start startswith step stop strip symmetric_difference symmetric_difference_update throw title union update upper values zfill'.split() if hasattr(o, k) or k == 'fromkeys' and type(o) is dict])",10
        .byte "\t\treturn sorted(set([k for k in n if k[:1] != '<']))",10
        .byte "\tif m == 3:",10
        .byte "\t\tprint('Type help(object) for help about object, dir(object) for its names.')",10
        .byte "\t\treturn",10
        .byte "\tdef sg(f, s):",10
        .byte "\t\tg = <sig>(f)",10
        .byte "\t\tif g is None:",10
        .byte "\t\t\treturn '(...)'",10
        .byte "\t\tp, k, fl, po, df = g[:5]",10
        .byte "\t\tnm = g[5:]",10
        .byte "\t\to = []",10
        .byte "\t\td = p - (len(df) if df else 0)",10
        .byte "\t\tfor i in range(p):",10
        .byte "\t\t\to.append(nm[i] + ('=' + repr(df[i - d]) if i >= d else ''))",10
        .byte "\t\t\tif i == po - 1:",10
        .byte "\t\t\t\to.append('/')",10
        .byte "\t\tif fl & 1:",10
        .byte "\t\t\to.append('*' + nm[p + k])",10
        .byte "\t\telif k:",10
        .byte "\t\t\to.append('*')",10
        .byte "\t\to.extend(nm[p:p + k])",10
        .byte "\t\tif fl & 2:",10
        .byte "\t\t\to.append('**' + nm[-1])",10
        .byte "\t\treturn '(' + ', '.join(o[s:]) + ')'",10
        .byte "\tdef cs(c):",10
        .byte "\t\tg = <sig>(c)",10
        .byte "\t\tif g:",10
        .byte "\t\t\treturn g",10
        .byte "\t\ti = getattr(c, '__init__', None)",10
        .byte "\t\tif type(i).__name__ == 'function':",10
        .byte "\t\t\treturn c.__name__ + sg(i, 1)",10
        .byte "\t\treturn c.__name__ + ('()' if hasattr(c, '__mro__') else '(...)')",10
        .byte "\tt = type(x).__name__",10
        .byte "\tn = getattr(x, '__name__', None)",10
        .byte "\ts = None",10
        .byte "\tif t == 'module':",10
        .byte "\t\th = ('module ' if getattr(x, '__file__', None) else 'built-in module ') + n",10
        .byte "\telif isinstance(x, type):",10
        .byte "\t\th = 'class %s in module %s' % (n, getattr(x, '__module__', None) or 'builtins')",10
        .byte "\t\ts = cs(x)",10
        .byte "\telif t == 'function':",10
        .byte "\t\th = 'function %s in module %s' % (n, x.__globals__.get('__name__'))",10
        .byte "\t\ts = n + sg(x, 0)",10
        .byte "\telif t == 'method':",10
        .byte "\t\tf = x.__func__",10
        .byte "\t\tn = f.__name__",10
        .byte "\t\th = 'method %s in module %s' % (n, f.__globals__.get('__name__'))",10
        .byte "\t\ts = n + sg(f, 1)",10
        .byte "\telif t == 'builtin_function_or_method':",10
        .byte "\t\tu = ([k for k in ('iigs', 'os') if n and getattr(<sysmods>().get(k), n, None) is x] + ['builtins'])[0]",10
        .byte "\t\th = 'built-in function %s in module %s' % (n, u) if n else 'built-in method'",10
        .byte "\t\ts = <sig>(x) or (n or '') + '(...)'",10
        .byte "\telse:",10
        .byte "\t\tc = type(x)",10
        .byte "\t\tu = getattr(c, '__module__', None)",10
        .byte "\t\th = ('%s in module %s object' % (c.__name__, u)) if u else c.__name__ + ' object'",10
        .byte "\t\ts = cs(c)",10
        .byte "\tprint('Help on ' + h + ':')",10
        .byte "\td = getattr(x, '__doc__', None)",10
        .byte "\td = d.strip().split('\\n')[0] if type(d) is str and d.strip() else ''",10
        .byte "\tif s and d:",10
        .byte "\t\tprint(s + ' -- ' + d)",10
        .byte "\telif s or d:",10
        .byte "\t\tprint(s or d)",10
        .byte 0

; <import>((name, fromlist, mode)): import's slow way (modules.s bi_imp),
; as CPython's importlib: each part of a dotted name from sys.modules or
; the disk (sys.path's directories, NAME.py), its module in sys.modules
; before its code runs and out again if the code raises; then the top
; module (mode 0), the one named (1) or fromlist's values (2).
gl_import:
        .byte "def <import>(a):",10
        .byte "\tname, fromlist, mode = a",10
        .byte "\tmods = <sysmods>()",10
        .byte "\tparts = name.split('.')",10
        .byte "\tparent = None",10
        .byte "\ttop = None",10
        .byte "\tfor i in range(len(parts)):",10
        .byte "\t\tfull = '.'.join(parts[:i + 1])",10
        .byte "\t\tm = mods.get(full)",10
        .byte "\t\tif m is None and full in mods:",10
        .byte "\t\t\traise ModuleNotFoundError('import of %s halted; None in sys.modules' % full, name=full)",10
        .byte "\t\tif m is None:",10
        .byte "\t\t\tsrc = None",10
        .byte "\t\t\tf = None",10
        .byte "\t\t\tpkg = None",10
        .byte "\t\t\tb = None if parent else <bisrc>(full)",10
        .byte "\t\t\tif b is not None and b != 2:",10
        .byte "\t\t\t\tsrc = b",10
        .byte "\t\t\telse:",10
        .byte "\t\t\t\tif parent is None:",10
        .byte "\t\t\t\t\tdirs = getattr(mods.get('sys'), 'path', None)",10
        .byte "\t\t\t\t\tif dirs is None:",10
        .byte "\t\t\t\t\t\tdirs = <syspath>()",10
        .byte "\t\t\t\telif hasattr(parent, '__path__'):",10
        .byte "\t\t\t\t\tdirs = parent.__path__",10
        .byte "\t\t\t\telse:",10
        .byte "\t\t\t\t\traise ModuleNotFoundError('No module named %r; %r is not a package' % (full, parent.__name__), name=full)",10
        .byte "\t\t\t\tfor d in dirs:",10
        .byte "\t\t\t\t\tp = d.rstrip('/') + '/' + parts[i]",10
        .byte "\t\t\t\t\tq = parts[i] if d == '/' else p",10    ; (T7a U4, #5: '/' is the root's, never a volume's)
        .byte "\t\t\t\t\tr = <findsrc>(q + '/__init__.py', q + '.py')",10
        .byte "\t\t\t\t\tif r is not None:",10
        .byte "\t\t\t\t\t\tsrc = r[0]",10
        .byte "\t\t\t\t\t\tif r[1]:",10
        .byte "\t\t\t\t\t\t\tf = p + '.py'",10
        .byte "\t\t\t\t\t\telse:",10
        .byte "\t\t\t\t\t\t\tf = p + '/__init__.py'",10
        .byte "\t\t\t\t\t\t\tpkg = p",10
        .byte "\t\t\t\t\t\tbreak",10
        .byte "\t\t\t\tif src is None and b is not None:",10
        .byte "\t\t\t\t\tsrc = b",10
        .byte "\t\t\t\t\tf = None",10
        .byte "\t\t\t\t\tpkg = None",10
        .byte "\t\t\tif src is None:",10
        .byte "\t\t\t\traise ModuleNotFoundError('No module named %r' % full, name=full)",10
        .byte "\t\t\tm = <newmod>(full, f, pkg)",10
        .byte "\t\t\ttry:",10
        .byte "\t\t\t\texec(<compmod>(src, m), vars(m))",10
        .byte "\t\t\texcept BaseException:",10
        .byte "\t\t\t\tif mods.get(full) is m:",10
        .byte "\t\t\t\t\tdel mods[full]",10
        .byte "\t\t\t\traise",10
        .byte "\t\t\t<modready>(m)",10
        .byte "\t\t\tif parent is not None:",10
        .byte "\t\t\t\tsetattr(parent, parts[i], m)",10
        .byte "\t\tif top is None:",10
        .byte "\t\t\ttop = m",10
        .byte "\t\tparent = m",10
        .byte "\tif mode == 0:",10
        .byte "\t\treturn top",10
        .byte "\tif mode == 1:",10
        .byte "\t\treturn parent",10
        .byte "\tif mode == 3:",10
        .byte "\t\tif not hasattr(parent, '__path__') or not hasattr(parent, '__all__'):",10
        .byte "\t\t\treturn parent",10
        .byte "\t\tfromlist = parent.__all__",10
        .byte "\tout = []",10
        .byte "\tfor n in fromlist:",10
        .byte "\t\tif mode == 3 and type(n) is not str:",10
        .byte "\t\t\traise TypeError('Item in %s.__all__ must be str, not %s' % (name, type(n).__name__))",10
        .byte "\t\tif not hasattr(parent, n) and hasattr(parent, '__path__'):",10
        .byte "\t\t\ttry:",10
        .byte "\t\t\t\t<imp>(name + '.' + n, None, 1)",10
        .byte "\t\t\texcept ModuleNotFoundError as e:",10
        .byte "\t\t\t\tif e.name != name + '.' + n:",10
        .byte "\t\t\t\t\traise",10
        .byte "\t\tif mode == 3:",10
        .byte "\t\t\tcontinue",10
        .byte "\t\ttry:",10
        .byte "\t\t\tout.append(getattr(parent, n))",10
        .byte "\t\texcept AttributeError:",10
        .byte "\t\t\tf = getattr(parent, '__file__', None)",10
        .byte "\t\t\tif <initing>(parent) and f is not None:",10
        .byte "\t\t\t\tp = getattr(mods.get('sys'), 'path', None)",10
        .byte "\t\t\t\tif p is None:",10
        .byte "\t\t\t\t\tp = <syspath>()",10
        .byte "\t\t\t\tif p and f.rsplit('/', 1)[0].rstrip('/') == p[0].rstrip('/'):",10
        .byte "\t\t\t\t\traise ImportError('cannot import name %r from %r (consider renaming %r if it has the same name as a library you intended to import)' % (n, name, f), name=name, path=f) from None",10
        .byte "\t\t\t\traise ImportError('cannot import name %r from partially initialized module %r (most likely due to a circular import) (%s)' % (n, name, f), name=name, path=f) from None",10
        .byte "\t\t\traise ImportError('cannot import name %r from %r (%s)' % (n, name, f or 'unknown location'), name=name, path=f) from None",10
        .byte "\tif mode == 3:",10
        .byte "\t\treturn parent",10
        .byte "\treturn tuple(out)",10
        .byte 0


; ---- the built-in modules (T6a U8) --------------------------------------------
; sys, math, string, iigs (T6b; its source is iigs.s's) and os (its listdir
; modules.s bi_listdir's): Python source compiled on the first import of each
; into its own module (modules.s <bisrc>, <compmod>), as the driver's code
; is (TSF_PRELUDE: <names> are names; TSF_DRIVER: hidden from pauses, as
; CPython's C modules have no frames). Their names in bm_names' order.
bm_names: .byte 3,"sys", 4,"math", 6,"string", 4,"iigs", 2,"os", 0
bm_tab: .word bm_sys & $FFFF, bm_math & $FFFF, bm_string & $FFFF, bm_iigs & $FFFF, bm_os & $FFFF
bm_os:
        .byte "sep = '/'",10
        .byte "listdir = <listdir>",10
        .byte 0
bm_sys:
        .byte "modules = <sysmods>()",10
        .byte "path = <syspath>()",10
        .byte "version = '3.13 (Threadsnake)'",10
        .byte 0
bm_math:
        .byte "def <ix>(n):",10
        .byte "\tif type(n) is int:",10
        .byte "\t\treturn n",10
        .byte "\tif type(n) is bool:",10
        .byte "\t\treturn int(n)",10
        .byte "\tif hasattr(type(n), '__index__'):",10
        .byte "\t\treturn n.__index__()",10
        .byte "\traise TypeError(\"'%s' object cannot be interpreted as an integer\" % type(n).__name__)",10
        .byte "def <g>(a, b):",10
        .byte "\ta = abs(a)",10
        .byte "\tb = abs(b)",10
        .byte "\twhile b:",10
        .byte "\t\ta, b = b, a % b",10
        .byte "\treturn a",10
        .byte "def gcd(*integers):",10
        .byte "\tr = 0",10
        .byte "\tfor n in integers:",10
        .byte "\t\tr = <g>(r, <ix>(n))",10
        .byte "\treturn r",10
        .byte "def lcm(*integers):",10
        .byte "\tr = 1",10
        .byte "\tfor n in integers:",10
        .byte "\t\tn = <ix>(n)",10
        .byte "\t\tif r == 0 or n == 0:",10
        .byte "\t\t\tr = 0",10
        .byte "\t\telse:",10
        .byte "\t\t\tr = abs(r // <g>(r, n) * n)",10
        .byte "\treturn r",10
        .byte "def isqrt(*a):",10
        .byte "\tif len(a) != 1:",10
        .byte "\t\traise TypeError('math.isqrt() takes exactly one argument (%d given)' % len(a))",10
        .byte "\tn = <ix>(a[0])",10
        .byte "\tif n < 0:",10
        .byte "\t\traise ValueError('isqrt() argument must be nonnegative')",10
        .byte "\tif n == 0:",10
        .byte "\t\treturn 0",10
        .byte "\tx = min(n, 32768)",10
        .byte "\twhile True:",10
        .byte "\t\ty = (x + n // x) // 2",10
        .byte "\t\tif y >= x:",10
        .byte "\t\t\treturn x",10
        .byte "\t\tx = y",10
        .byte "def factorial(*a):",10
        .byte "\tif len(a) != 1:",10
        .byte "\t\traise TypeError('math.factorial() takes exactly one argument (%d given)' % len(a))",10
        .byte "\tn = <ix>(a[0])",10
        .byte "\tif n < 0:",10
        .byte "\t\traise ValueError('factorial() not defined for negative values')",10
        .byte "\tr = 1",10
        .byte "\tfor i in range(2, n + 1):",10
        .byte "\t\tr *= i",10
        .byte "\treturn r",10
        .byte "def <nk>(n, k):",10
        .byte "\tn = <ix>(n)",10
        .byte "\tk = <ix>(k)",10
        .byte "\tif n < 0:",10
        .byte "\t\traise ValueError('n must be a non-negative integer')",10
        .byte "\tif k < 0:",10
        .byte "\t\traise ValueError('k must be a non-negative integer')",10
        .byte "\treturn n, k",10
        .byte "def comb(*a):",10
        .byte "\tif len(a) != 2:",10
        .byte "\t\traise TypeError('comb expected 2 arguments, got %d' % len(a))",10
        .byte "\tn, k = <nk>(a[0], a[1])",10
        .byte "\tif k > n:",10
        .byte "\t\treturn 0",10
        .byte "\tk = min(k, n - k)",10
        .byte "\tc = 1",10
        .byte "\tfor i in range(k):",10
        .byte "\t\tg = <g>(c, i + 1)",10
        .byte "\t\tc = c // g * ((n - i) // ((i + 1) // g))",10
        .byte "\treturn c",10
        .byte "def perm(*a):",10
        .byte "\tif not a:",10
        .byte "\t\traise TypeError('perm expected at least 1 argument, got 0')",10
        .byte "\tif len(a) > 2:",10
        .byte "\t\traise TypeError('perm expected at most 2 arguments, got %d' % len(a))",10
        .byte "\tif len(a) == 1 or a[1] is None:",10
        .byte "\t\treturn factorial(a[0])",10
        .byte "\tn, k = <nk>(a[0], a[1])",10
        .byte "\tif k > n:",10
        .byte "\t\treturn 0",10
        .byte "\tr = 1",10
        .byte "\tfor i in range(n - k + 1, n + 1):",10
        .byte "\t\tr *= i",10
        .byte "\treturn r",10
        .byte "def prod(iterable, *, start=1):",10
        .byte "\tr = start",10
        .byte "\tfor x in iterable:",10
        .byte "\t\tr *= x",10
        .byte "\treturn r",10
        .byte 0
bm_string:
        .byte "whitespace = ' \\t\\n\\r\\x0b\\x0c'",10
        .byte "ascii_lowercase = 'abcdefghijklmnopqrstuvwxyz'",10
        .byte "ascii_uppercase = 'ABCDEFGHIJKLMNOPQRSTUVWXYZ'",10
        .byte "ascii_letters = ascii_lowercase + ascii_uppercase",10
        .byte "digits = '0123456789'",10
        .byte "hexdigits = digits + 'abcdef' + 'ABCDEF'",10
        .byte "octdigits = '01234567'",10
        .byte "punctuation = '!\"#$%&' + \"'\" + '()*+,-./:;<=>?@[\\\\]^_`{|}~'",10
        .byte "printable = digits + ascii_letters + punctuation + whitespace",10
        .byte "def capwords(s, sep=None):",10
        .byte "\treturn (sep or ' ').join([w.capitalize() for w in s.split(sep)])",10
        .byte 0

        .assert * <= $FFC100, "prodos.s runs into the slots' firmware space ($FF:C100, #3)"
