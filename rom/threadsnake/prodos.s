; =====================================================================
; ProDOS, read-only, for import and open() (T6a U5). Bank $FF's own
; ROM below Palimpsest ($FF:0000-$C0FF, mailbox #3, #6.4), code reached
; only through the LONG veneers here (DBR = $FF while it runs: bank 0's
; I/O is never read with it, only through the bridge's rdblk).
;
; A path is Python's: components split by '/', from the volume's root
; (a leading '/', and the volume's own name after it, are allowed). Each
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
pd_index = $030400          ; a sapling's index block (512)
pd_map   = $036000          ; a directory's name map, read whole
PD_MAP_MAX = $2000          ; (src/prodos.rs MAP_MAX)
PD_DIRMAX = 64              ; (src/prodos.rs MAX_DIR_BLOCKS)
PD_EMAP  = $0100            ; pd_ferr: a name map past PD_MAP_MAX (no
                            ; ProDOS error: theirs are a byte)
PD_HEAD  = 20               ; the map's version line, its CR included
PD_BUF_L = $006C00          ; (bridge.s PD_BUF, long)
        .assert fl_keep + 2 <= pd_index && pd_index + 512 <= md_mods, "prodos.s's state in bank $03"
        .assert pd_map >= nm_heads + (NM_HASH+1)*2 && pd_map + PD_MAP_MAX <= rp_src, "the name map's room in bank $03"

        LONG pd_find_l, pd_find
        LONG pd_read_l, pd_read
        LONG pd_done_l, pd_done
        LONG pd_begin_l, pd_begin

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
        lda #2                  ; the volume's directory
        sta f:pd_dkey
        lda f:pd_pe             ; "/VOL/...": the volume's name, passed
        beq @nf
        lda [p1]
        and #$00FF
        cmp #'/'
        bne @comp
        lda #1
        sta f:pd_cp
        jsr pd_cend
        jsr pd_isvol
        bcc @comp
        lda f:pd_ce             ; (past it and its '/')
        inc a
        sta f:pd_cp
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
        lda f:pd_ce
        inc a
        sta f:pd_cp
        bra @comp
@yes:   sec
        rts
@nf2:   lda f:pd_ferr            ; (an error, or not there)
        clc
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

; Carry set when the component pd_cp .. pd_ce is the volume's own name
; (case aside), and a '/' or the end follows. Reads block 2.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
pd_isvol:
        lda #2
        jsr pd_block
        bcs @no
        lda f:PD_BUF_L+4        ; its length (low 4 bits)
        and #$000F
        sta f:pd_pn
        lda f:pd_ce
        sec
        sbc f:pd_cp
        cmp f:pd_pn
        bne @no
        ldx #$0000
        lda f:pd_cp
        tay
@c:     txa
        cmp f:pd_pn
        bcs @yes
        lda [p1],y
        jsr pd_upper
        sta f:pd_pnm            ; (scratch)
        lda f:PD_BUF_L+5,x
        and #$00FF
        cmp f:pd_pnm
        bne @no
        inx
        iny
        bra @c
@yes:   sec
        rts
@no:    clc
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
@blk1:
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
@next:  lda f:PD_BUF_L+2        ; the next block
        sta f:pd_dblk
        lda #$0000
        sta 1,s
        brl @blk
@found: plx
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
        clc
        rts
@bad:   lda #$27
        sta f:pd_ferr
@err:   pla
        clc
        rts

; Block A into PD_BUF; carry set on an error (pd_err = ProDOS's). KILL
; and Ctrl-C first (vm_poll: a raise, through ts_clear_native's motor
; off).
; Entry A16 I16; exit A16 I16. A, X, Y, t3 clobbered.
pd_block:
        pha
        jsl vm_poll_l
        pla
        jsl BR_RDBLK
        and #$00FF
        beq @ok
        sta f:pd_ferr
        sec
        rts
@ok:    clc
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
        bcs @err
        jsr pd_copy
        bra @done
@sap:   lda f:pd_ekey           ; its index block, kept
        jsr pd_block
        bcs @err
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
        ldx #$01FE              ; (a hole: zeros)
@z:     sta f:PD_BUF_L,x
        dex
        dex
        bpl @z
        bra @cp
@rd:    jsr pd_block
        bcs @err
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
@nl:    jsr pd_newlines
@x:     sec
        rts
@err:   clc
        rts

; PD_BUF's first min(pd_left, 512) bytes to [p0] + pd_put; both moved on.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
pd_copy:
        lda f:pd_left
        cmp #512
        bcc @n
        lda #512
@n:     pha                     ; 1,s: how many
        lda f:pd_put
        tay
        ldx #$0000
@c:     txa
        cmp 1,s
        bcs @end
        lda f:PD_BUF_L,x
        M8
        sta [p0],y
        M16
        inx
        iny
        bra @c
@end:   tya
        sta f:pd_put
        lda f:pd_left
        sec
        sbc 1,s
        sta f:pd_left
        pla
        rts

; [p0], pd_left bytes: CR LF and a lone CR become LF; pd_left = the new
; length.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
pd_newlines:
        ldx #$0000              ; X reads, Y writes
        ldy #$0000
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

; The motor off (bridge.s pd_off: the read is over, or an error left it),
; and the session's map forgotten. pd_begin starts a session: nothing kept
; from before it (a disk may have been swapped: a Disk II can't tell).
; Entry A16 I16; exit A16 I16. A clobbered.
pd_done:
        jsl BR_PDOFF
pd_begin:
        lda #$0000
        sta f:pd_mkey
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
        .byte "\tdef _live(self):",10
        .byte "\t\tif self.closed:",10
        .byte "\t\t\traise ValueError('I/O operation on closed file.')",10
        .byte "\tdef read(self, n=-1):",10
        .byte "\t\tself._live()",10
        .byte "\t\tt = self._t",10
        .byte "\t\tp = self._p",10
        .byte "\t\tif n is None or n < 0:",10
        .byte "\t\t\tself._p = len(t)",10
        .byte "\t\telse:",10
        .byte "\t\t\tself._p = min(p + n, len(t))",10
        .byte "\t\treturn t[p:self._p]",10
        .byte "\tdef readline(self):",10
        .byte "\t\tself._live()",10
        .byte "\t\tt = self._t",10
        .byte "\t\tp = self._p",10
        .byte "\t\ti = t.find('\\n', p)",10
        .byte "\t\tself._p = len(t) if i < 0 else i + 1",10
        .byte "\t\treturn t[p:self._p]",10
        .byte "\tdef readlines(self):",10
        .byte "\t\treturn list(self)",10
        .byte "\tdef __iter__(self):",10
        .byte "\t\tself._live()",10
        .byte "\t\treturn self",10
        .byte "\tdef __next__(self):",10
        .byte "\t\tline = self.readline()",10
        .byte "\t\tif not line:",10
        .byte "\t\t\traise StopIteration",10
        .byte "\t\treturn line",10
        .byte "\tdef close(self):",10
        .byte "\t\tself.closed = True",10
        .byte "\tdef __enter__(self):",10
        .byte "\t\tself._live()",10
        .byte "\t\treturn self",10
        .byte "\tdef __exit__(self, *a):",10
        .byte "\t\tself.close()",10
        .byte "\tdef __repr__(self):",10
        .byte "\t\treturn '<_io.TextIOWrapper name=%r mode=%r encoding=%r>' % (self.name, self.mode, 'UTF-8')",10
        .byte 0

; ---- the prelude's helpers whose sources are here (gens.s gn_load, PL_FF0
; on) ---------------------------------------------------------------------------
gl_srcff:
        .word gl_import & $FFFF
        .assert * - gl_srcff = (PL_LAST + 1 - PL_FF0) * 2, "a helper in $FF without its source"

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
        .byte "\t\t\tif b is not None and b < 2:",10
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
        .byte "\t\t\t\t\tr = <findsrc>(p + '/__init__.py', p + '.py')",10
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
; sys, math and string: Python source compiled on the first import of each
; into its own module (modules.s <bisrc>, <compmod>), as the driver's code
; is (TSF_PRELUDE: <names> are names; TSF_DRIVER: hidden from pauses, as
; CPython's C modules have no frames). Their names in bm_names' order.
bm_names: .byte 3,"sys", 4,"math", 6,"string", 0
bm_tab: .word bm_sys & $FFFF, bm_math & $FFFF, bm_string & $FFFF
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
