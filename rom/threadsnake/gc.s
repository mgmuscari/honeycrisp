; =====================================================================
; The heap: allocation, and a mark-sweep collector.
;
; Banks HEAP_BANK .. hp_end-1, each used from $0000 up to HEAP_BANK_END,
; objects packed with no gaps, so walking a bank by header sizes visits
; every object. New objects come from the free list (first fit, cut from
; the end of a block) or else from the bump pointer hp_ptr; when both
; fail, collect and try once more, then MemoryError.
;
; Marking never recurses and never raises: a marked object with contents
; (gc_scans: a function, a code object, a container) goes on a worklist in RAM; if that fills,
; the collector notes it and, once the list is drained, rescans the heap
; for marked objects and marks their contents again. A collection that
; starts always finishes.
;
; Roots: the globals, the prelude's functions (pl_tab), gc_root (a code object about to get its first
; frame), gc_tmp (objects a builtin is building), the frames from vm_fp (each up to its stack top: vm_sp for the
; running one, FR_SP for the others) and, while compiling, the constants
; in cp_consts and a str token in tk_val. Code that holds an object across
; an allocation keeps it in one of those (the VM keeps operands on its
; stack until their result replaces them).
; =====================================================================

; Set up an empty heap from bank HEAP_BANK to the top of RAM (A = the
; number of RAM banks, from Palimpsest's ramsize).
; Entry A16 I16; exit A16 I16. A clobbered.
hp_init:
        sta hp_end
        stz hp_ptr
        lda #HEAP_BANK
        sta hp_ptr+2
        stz gc_head
        stz gc_head+2
        stz gc_root
        stz gc_root+2
        lda #$0000
        sta f:gc_count
        sta f:gc_count+2
        sta f:ca_ok             ; (the classes' attribute cache: empty)
        dec a                   ; (the strs' hash memo: no count's, so its
        sta f:hm_epoch          ; first lookup empties it: hash.s)
        sta f:hm_epoch+2
; Forget the objects being built (gc_tmp): at the start, and after an
; error abandons them.
; Entry A16 I16; exit A16 I16. A clobbered.
gc_tmp_clear:
        lda #$0000
        sta f:gc_tmpn
        rts

; Keep p0 alive (a root) until gc_drop: for an object a builtin is still
; building, or holding across an allocation. Holds nest, at most GC_TMP_N.
; Entry A16 I16; exit A16 I16. A, X clobbered.
gc_hold: LEAF_GC_HOLD

; Let go of the newest hold.
; Entry A16 I16; exit A16 I16. A clobbered.
gc_drop: LEAF_GC_DROP

; Allocate an object of A bytes (a multiple of 4, header included, at
; most HEAP_BANK_END) and type X. Returns p0 = its address, with type,
; mark 0 and size in the header; the rest is not cleared.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered; nothing else changes
; (a collection saves and restores the scratch it uses).
ts_alloc:
        sta hp_sz
        stx hp_ty
        lda ts_flags            ; testing the roots: collect every time
        and #TSF_TORTURE
        beq @fit
        jsr gc_collect
@fit:   jsr gc_fit
        bcs @init
        jsr hp_bump
        bcs @init
        jsr gc_collect
        jsr gc_fit
        bcs @init
        jsr hp_bump
        bcs @init
        ldx #ec_memory & $FFFF
        jmp ts_raise_fc
@init:  lda hp_ty               ; type, and mark 0
        sta [p0]
        ldy #2
        lda hp_sz
        sta [p0],y
        rts

; p0 = hp_sz bytes from the bump pointer: carry set, or clear when the
; heap's top is reached. Leaving a bank, its unused end becomes a free
; block.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
hp_bump:
        lda hp_ptr
        clc
        adc hp_sz
        bcs @bank
        cmp #HEAP_BANK_END+1
        bcs @bank
@fit:   ldx hp_ptr              ; A = the new end
        stx p0
        sta hp_ptr
        lda hp_ptr+2
        sta p0+2
        sec
        rts
@bank:  lda hp_ptr+2            ; on to the next bank
        inc a
        cmp hp_end
        bcs @full
        lda hp_ptr              ; the rest of this one is free
        sta p0
        lda hp_ptr+2
        sta p0+2
        lda #HEAP_BANK_END
        sec
        sbc hp_ptr
        beq @next
        jsr gc_free_block
@next:  inc hp_ptr+2
        stz hp_ptr
        lda hp_sz
        bra @fit
@full:  clc
        rts

; Make [p0] a free block of A bytes, on the free list when it has
; GC_FREE_MIN bytes: a smaller one (no request under 12 bytes but the
; rarest fits it) would only lengthen every first fit's walk (#37); it
; waits, a free block in the heap, for its neighbours to free with it.
; Entry A16 I16; exit A16 I16. A, Y clobbered.
GC_FREE_MIN = 12
gc_free_block:
        ldy #2
        sta [p0],y
        cmp #GC_FREE_MIN
        lda #TY_FREE
        sta [p0]
        bcc @x
        ldy #4
        lda gc_head
        sta [p0],y
        iny
        iny
        lda gc_head+2
        sta [p0],y
        lda p0
        sta gc_head
        lda p0+2
        sta gc_head+2
@x:     rts

; First fit from the free list: p0 = hp_sz bytes, carry set; carry
; clear when no block is big enough. A block that would keep less than
; GC_FREE_MIN bytes is taken whole (hp_sz grows to its size).
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
gc_fit:
        lda gc_head+2
        bne @look
        clc
        rts
@look:  lda p1                  ; p1, p2 belong to the caller
        pha
        lda p1+2
        pha
        lda p2
        pha
        lda p2+2
        pha
        stz p1+2                ; p1 = the previous block (none yet)
        lda gc_head
        sta p2
        lda gc_head+2
        sta p2+2
@l:     ldy #2
        lda [p2],y
        cmp hp_sz
        bcs @big
        lda p2                  ; next
        sta p1
        lda p2+2
        sta p1+2
        ldy #4
        lda [p2],y
        tax
        iny
        iny
        lda [p2],y
        beq @none
        sta p2+2
        stx p2
        bra @l
@big:   sec
        sbc hp_sz
        cmp #GC_FREE_MIN
        bcc @whole
        sta [p2],y              ; cut the object from the block's end
        clc
        adc p2
        sta p0
        lda p2+2
        sta p0+2
        bra @found
@whole: lda [p2],y              ; the whole block: unlink it
        sta hp_sz
        ldy #4
        lda [p2],y
        tax
        iny
        iny
        lda [p2],y
        ldy p1+2
        bne @mid
        sta gc_head+2
        stx gc_head
        bra @took
@mid:   ldy #6
        sta [p1],y
        dey
        dey
        txa
        sta [p1],y
@took:  lda p2
        sta p0
        lda p2+2
        sta p0+2
@found: pla
        sta p2+2
        pla
        sta p2
        pla
        sta p1+2
        pla
        sta p1
        sec
        rts
@none:  pla
        sta p2+2
        pla
        sta p2
        pla
        sta p1+2
        pla
        sta p1
        clc
        rts

; ---- collecting ------------------------------------------------------------

; Mark everything reachable, then sweep the rest into free blocks.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered; $20-$57 (t0..m_sign,
; the scratch it uses) are saved and restored.
gc_collect:
        FRAME_ENTER @nt         ; (the collector's ticks: U6b, #75)
        ldx #$0036
@save:  lda t0,x
        sta f:gc_save,x
        dex
        dex
        bpl @save
        lda f:gc_count
        inc a
        sta f:gc_count
        bne @c
        lda f:gc_count+2
        inc a
        sta f:gc_count+2
@c:     jsr gc_roots
        jsr gc_wcheck           ; (the writer's object: dropped? T7b U8b)
        jsr gc_sweep
        lda hp_ptr              ; the sweep may lower it; the rest goes back
        pha
        ldx #$0036
@rest:  lda f:gc_save,x
        sta t0,x
        dex
        dex
        bpl @rest
        pla
        sta hp_ptr
        rts

; The open writer's file object (pdwrite.s pw_obj, held weakly: no root)
; left unmarked by the marking just done is unreachable: pw_drop, and the
; slot cleared before the sweep frees it (T7b U8b, #44). The commit is
; the caller's, after the collection (pw_dropped, pw_atprompt).
; Entry A16 I16; exit A16 I16. A, p2 clobbered (in gc_collect's saved range).
gc_wcheck:
        lda f:pw_obj+2
        beq @x
        sta p2+2
        lda f:pw_obj
        sta p2
        lda [p2]
        cmp #$0100              ; (marked: its high byte)
        bcs @x
        lda #$0001
        sta f:pw_drop
        lda #$0000
        sta f:pw_obj
        sta f:pw_obj+2
@x:     rts

; Mark from every root.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
gc_roots:
        lda #$0000
        sta f:gc_wn
        sta f:gc_ovf
        ldx #MD_END-md_mods     ; the modules' (sys.modules, __main__'s,
@glob:  dex                     ; the prelude's and the driver's dicts, the
        dex                     ; one a compile binds: T6a U2)
        dex
        dex
        bmi @root
        lda f:md_mods,x
        sta t0
        lda f:md_mods+2,x
        sta t0+2
        phx
        jsr gc_mark
        plx
        bra @glob
@root:  ldx #IG_VOICES*4         ; play()'s tracks (iigs: U6b, #44)
@trk:   dex
        dex
        dex
        dex
        bmi @root0
        lda f:vt_buf,x
        sta t0
        lda f:vt_buf+2,x
        sta t0+2
        phx
        jsr gc_mark             ; (0: an immediate, nothing)
        plx
        bra @trk
@root0: ldx #VT_UNITS*4          ; the '/NAME' strs the ROM put in sys.path
@own:   dex                     ; (prodos.s vt_own: compared by identity,
        dex                     ; so kept alive while named; T7a U5c, #56)
        dex
        dex
        bmi @root0p
        lda f:vt_own,x
        sta t0
        lda f:vt_own+2,x
        sta t0+2
        phx
        jsr gc_mark             ; (0: none, nothing)
        plx
        bra @own
@root0p: ldx #PL_N*4            ; the prelude's functions
@pl:    dex
        dex
        dex
        dex
        bmi @root1
        lda f:pl_tab,x
        sta t0
        lda f:pl_tab+2,x
        sta t0+2
        phx
        jsr gc_mark
        plx
        bra @pl
@root1: lda f:vm_gens           ; the running generators (gens.s)
        sta t0
        lda f:vm_gens+2
        sta t0+2
        jsr gc_mark
        lda f:nm_cache          ; the names' strs (dicts.s nm_str)
        sta t0
        lda f:nm_cache+2
        sta t0+2
        jsr gc_mark
        ldx #EXR_N*4            ; exc.s's (defs.s ex_roots)
@exr:   dex
        dex
        dex
        dex
        bmi @exd
        lda f:ex_roots,x
        sta t0
        lda f:ex_roots+2,x
        sta t0+2
        phx
        jsr gc_mark
        plx
        bra @exr
@exd:   ldx #$0000              ; the parked contexts (pause.s): their
@px:    phx                     ; cells, and their frames down the chain
        ldy #CX_CELLS
@pxc:   dey
        dey
        dey
        dey
        bmi @pxf
        phy
        tya
        clc
        adc 3,s
        tax
        lda f:px_old,x
        sta t0
        lda f:px_old+2,x
        sta t0+2
        jsr gc_mark
        ply
        bra @pxc
@pxf:   lda 1,s
        tax
        lda f:px_old+CX_FP,x
        sta t0
        lda f:px_old+CX_FP+2,x
@pxl:   beq @pxn
        sta t0+2
        sta p1+2
        lda t0
        sta p1
        jsr gc_mark             ; (a frame: its code, its cells to FR_SP)
        ldy #FR_PREV
        lda [p1],y
        sta t0
        ldy #FR_PREV+2
        lda [p1],y
        bra @pxl
@pxn:   pla
        clc
        adc #CX_SIZE
        cmp #CX_SIZE*2
        bcs @pxd
        tax
        bra @px
@pxd:
        lda gc_root
        sta t0
        lda gc_root+2
        sta t0+2
        jsr gc_mark
        lda f:gc_tmpn           ; objects being built
        tax
@tmp:   dex
        dex
        dex
        dex
        bmi @comp
        lda f:gc_tmp,x
        sta t0
        lda f:gc_tmp+2,x
        sta t0+2
        phx
        jsr gc_mark
        plx
        bra @tmp
@comp:
        lda ts_flags            ; the compiler's
        and #TSF_COMPILING
        beq @frames
        lda tk
        cmp #T_STR
        bne @consts
        lda tk_val
        sta t0
        lda tk_val+2
        sta t0+2
        jsr gc_mark
@consts:
        lda cu_nk
        asl a
        asl a
        clc
        adc cu_k0
        tax                     ; the end of this unit's constants
@k:     dex
        dex
        dex
        dex
        cpx #cp_consts & $FFFF
        bcc @frames
        lda f:cp_consts & $FF0000,x
        sta t0
        lda f:(cp_consts & $FF0000)+2,x
        sta t0+2
        phx
        jsr gc_mark
        plx
        bra @k
@frames:
        lda vm_fp+2             ; the frames, from the running one
        beq @x
        sta p1+2
        lda vm_fp
        sta p1
        lda vm_sp               ; its stack top
        sec
        sbc vm_fp
        sta t2
@frame: lda [p1]                ; mark the frame itself
        ora #$0100
        sta [p1]
        ldy #FR_CODE
        lda [p1],y
        sta t0
        iny
        iny
        lda [p1],y
        sta t0+2
        jsr gc_mark
        ldy #FR_LOCALS          ; its locals and stack
@cell:  cpy t2
        bcs @prev
        lda [p1],y
        sta t0
        iny
        iny
        lda [p1],y
        sta t0+2
        iny
        iny
        phy
        jsr gc_mark
        ply
        bra @cell
@prev:  ldy #FR_PREV+2
        lda [p1],y
        beq @x
        tax
        dey
        dey
        lda [p1],y
        sta p1
        stx p1+2
        ldy #FR_SP
        lda [p1],y
        sta t2
        bra @frame
@x:     jsr gc_drain            ; what the roots reach
        jmp gc_rescan

; Mark the cell t0; if it has contents, put it on the worklist.
; Entry A16 I16; exit A16 I16. A, X, p0 clobbered.
gc_mark:
        lda t0
        and #$0003
        bne @x                  ; an int or a name
        lda t0+2
        cmp #HEAP_BANK
        bcc @x                  ; an immediate
        sta p0+2
        lda t0
        sta p0
        lda [p0]
        cmp #$0100
        bcs @x                  ; marked already
        ora #$0100
        sta [p0]
        and #$00FF
        tax
        lda gc_scans,x
        and #$00FF
        beq @x                  ; nothing inside it to mark
        lda f:gc_wn
        cmp #GC_WORK_END-(gc_work & $FFFF)
        bcs @full
        tax
        lda p0
        sta f:gc_work,x
        lda p0+2
        sta f:gc_work+2,x
        txa
        clc
        adc #4
        sta f:gc_wn
@x:     rts
@full:  lda #$0001              ; found again by gc_rescan
        sta f:gc_ovf
        rts

; Mark the contents of everything on the worklist, until it is empty.
; Entry A16 I16; exit A16 I16. A, X, Y, t0, t1, p0, p1 clobbered.
gc_drain:
        lda f:ig_mon            ; voices playing: the ticking loop (#47)
        and #IGM_MUSIC
        bne gc_drain_t
@next:  lda f:gc_wn
        beq @x
        sec
        sbc #4
        sta f:gc_wn
        tax
        lda f:gc_work,x
        sta p1
        lda f:gc_work+2,x
        sta p1+2
        jsr gc_contents
        bra @next
@x:     rts
; gc_drain, ticking every GC_TOBJ objects, the caller's own counted
; first (gc_rescan's: a KB of 1-tuples is over a frame of work, so its
; bytes alone can't space the samples, #80, #81).
gc_drain_t:
        bra @count
@next:  lda f:gc_wn
        beq @x
        sec
        sbc #4
        sta f:gc_wn
        tax
        lda f:gc_work,x
        sta p1
        lda f:gc_work+2,x
        sta p1+2
        jsr gc_contents
@count: lda f:gc_gtk
        dec a
        sta f:gc_gtk
        bpl @next
        lda #GC_TOBJ-1
        sta f:gc_gtk
        FRAME_GC @dt
        bra @next
@x:     rts

; t3 = the next tick line past p2, or gc_rend if that's nearer.
; Entry A16 I16; exit A16 I16. A clobbered.
gc_tline:
        lda f:ig_mon            ; (no voice playing: no tick lines)
        and #IGM_MUSIC
        beq @end
        lda p2
        clc
        adc f:gc_tstep
        bcs @end                ; (past the bank: its end)
        cmp f:gc_rend
        bcc @t
@end:   lda f:gc_rend
@t:     sta t3
        rts

; Per heap type: 1 when gc_contents has something to mark inside it.
gc_scans: .byte 0, 0, 1, 1, 1, 0, 1, 1, 0, 1, 1, 1, 1, 1, 0, 1, 1, 1, 1, 1
        .byte 1     ; TY_CLASS
        .byte 1     ; TY_INST
        .byte 1     ; TY_SUPER
        .byte 1     ; TY_DESCR
        .byte 1     ; TY_MODULE
        .byte 1     ; TY_BYTES: its data
        .byte 0     ; TY_SPRITE: raw (its data's copy, its code)
        .assert * - gc_scans = TY_N, "a heap type the collector does not know"

; Mark the contents of the object at p1 (a type gc_scans says has some).
; Entry A16 I16; exit A16 I16. A, X, Y, t0, t1, p0 clobbered.
gc_contents:
        lda [p1]
        and #$00FF
        cmp #TY_FUNC
        bne @code
        ldy #FN_CODE            ; a function: its code object, its
        lda #FN_SIZE            ; attributes, defaults and closure
        jmp gc_cells
@code:  cmp #TY_FRAME
        bne @ncode
        ldy #FR_CODE            ; a frame off the running chain (being
        lda #FR_CODE+4          ; built, or T2's suspended generator): its
        jsr gc_cells            ; code, and its cells up to FR_SP
        ldy #FR_SP
        lda [p1],y
        ldy #FR_LOCALS
        jmp gc_cells
@ncode: cmp #TY_CELL
        bne @nbytes
        ldy #4                  ; a cell: its value
        lda #8
        jmp gc_cells
@nbytes: cmp #TY_BYTES
        bne @ncell
        ldy #8                  ; a bytearray: its data (the str)
        lda #12
        jmp gc_cells
@ncell: cmp #TY_CODE
        bne @iter
        ldy #CO_NCONSTS         ; a code object: its module's dict, then
        lda [p1],y              ; its constants (a function outlives its
        asl a                   ; module: #5.1a)
        asl a
        adc #CO_CONSTS
        ldy #CO_GLOBALS
        .assert CO_GLOBALS + 4 = CO_CONSTS, "a code object's marked cells run from CO_GLOBALS"
        brl gc_cells
@iter:  cmp #TY_ITER
        beq @it
        cmp #TY_GEN             ; (a generator: its frame, the next running
        bne @list               ; one, its code, a default, its exc_info's)
        ldy #8
        lda #GN_SIZE
        brl gc_cells
@it:
        ldy #8                  ; an iterator: a, b, c, d
        lda #24
        brl gc_cells
@list:  cmp #TY_LIST
        bne @tuple
        ldy #8                  ; a list: its cells object, and the cells in
        lda [p1],y              ; use (not the spare ones past the length)
        sta t0
        iny
        iny
        lda [p1],y
        bne @lcells
        brl @x
@lcells:
        sta t0+2
        ldy #4
        lda [p1],y
        pha
        jsr gc_mark
        lda t0
        sta p1
        lda t0+2
        sta p1+2
        pla                     ; cells +4 .. +4+4n of the cells object
        asl a
        asl a
        adc #4
        ldy #4
        bra gc_cells
@tuple: cmp #TY_TUPLE
        bne @slice
        ldy #4                  ; a tuple: its cells, +8 .. +8+4n
        lda [p1],y
        asl a
        asl a
        adc #8
        ldy #8
        bra gc_cells
@slice: cmp #TY_SLICE
        bne @bound
        ldy #4                  ; a slice: start, stop, step
        lda #16
        bra gc_cells
@bound: cmp #TY_BOUND
        beq @two
        cmp #TY_VIEW
        bne @exc
@two:   ldy #4                  ; a bound method: its method and self; a
                                ; view: its kind and dict
        lda #12
        bra gc_cells
@exc:   cmp #TY_EXC
        bne @cls
        ldy #EX_CLASS           ; an exception: its class, args, context,
        lda #EX_FLAGS           ; cause and traceback
        bra gc_cells
@cls:   cmp #TY_SUPER
        beq @inst
        cmp #TY_INST
        bne @cls2
@inst:
        ldy #IN_CLASS           ; an instance: its class and dict
        lda #IN_SIZE
        bra gc_cells
@cls2:  cmp #TY_DESCR
        bne @cls3
        ldy #DS_KIND            ; a descriptor: its functions and doc
        lda #DS_SIZE
        bra gc_cells
@cls3:  cmp #TY_CLASS
        bne @mod
        ldy #CL_NAME            ; a class: its name, qualname, bases, MRO
        lda #CL_MODULE+4        ; dict and __module__
        bra gc_cells
@mod:   cmp #TY_MODULE
        bne @ht
        ldy #MO_DICT            ; a module: its dict (T6a U2)
        lda #MO_SIZE
        bra gc_cells
@ht:    jmp gc_ht
@x:     rts
; Mark the cells of [p1] from offset Y up to offset A.
; Entry A16 I16; exit A16 I16. A, X, Y, t0, t1, p0 clobbered.
gc_cells:
        sta t1
        lda f:ig_mon            ; voices playing: the ticking loop (#47),
        and #IGM_MUSIC          ; for more than 64 cells (fewer never tick
        beq @k0                 ; inside: gc_drain_t's object count spaces
        tya                     ; them, and the ticking loop's setup was a
        clc                     ; sixth of a collection's time on a heap
        adc #256                ; of small tuples, #81)
        bcs gc_cells_t
        cmp t1
        bcc gc_cells_t
@k0:    cpy t1
        bcs @x0
        lda [p1],y
        sta t0
        iny
        iny
        lda [p1],y
        sta t0+2
        iny
        iny
        phy
        jsr gc_mark
        ply
        bra @k0
@x0:    rts
; gc_cells, ticking: t1 the next tick line short of the end (gc_cend), so
; a big list's cells keep the voices' time too, at no cost a cell.
gc_cells_t:
        lda t1
        sta f:gc_cend
        jsr @lim
@k:     cpy t1
        bcs @x
        lda [p1],y
        sta t0
        iny
        iny
        lda [p1],y
        sta t0+2
        iny
        iny
        phy
        jsr gc_mark
        ply
        bra @k
@x:     tya
        cmp f:gc_cend
        bcs @done
        FRAME_GC @ct
        jsr @lim
        bra @k
@done:  rts
@lim:   tya                     ; t1 = min(the end, Y + 64 cells)
        clc
        adc #256
        bcs @e
        cmp f:gc_cend
        bcc @s
@e:     lda f:gc_cend
@s:     sta t1
        rts

; gc_contents for a dict or set at p1: its table, its entries, and the
; cells of the entries in use (hash, key, value: 12 bytes each).
; Entry A16 I16; exit A16 I16. A, X, Y, t0, t1, p0 clobbered.
gc_ht:  ldy #8
        lda [p1],y
        sta t0
        iny
        iny
        lda [p1],y
        beq @x
        sta t0+2
        jsr gc_mark
        ldy #6
        lda [p1],y
        asl a
        asl a
        pha
        asl a
        clc
        adc 1,s
        adc #4
        sta 1,s
        ldy #12
        lda [p1],y
        sta t0
        iny
        iny
        lda [p1],y
        sta t0+2
        jsr gc_mark
        lda t0
        sta p1
        lda t0+2
        sta p1+2
        pla
        ldy #4
        jmp gc_cells
@x:     rts

; The worklist overflowed: walk the heap and mark the contents of every
; marked object with contents again, until nothing overflows.
; Entry A16 I16; exit A16 I16. A, X, Y, t0-t3, p0-p2 clobbered.
gc_rescan:
@again: lda f:gc_ovf
        bne @go
        rts
@go:    lda #IG_GCRESCAN        ; (its ticks' spacing)
        sta f:gc_tstep
        lda #$0000
        sta f:gc_ovf
        lda #HEAP_BANK
        sta p2+2
@bank:  stz p2
        lda #HEAP_BANK_END
        ldx p2+2
        cpx hp_ptr+2
        bne @full
        lda hp_ptr
@full:  sta f:gc_rend           ; (and its tick lines, as gc_sweep's)
        jsr gc_tline
@obj:   lda p2
        cmp t3
        bcs @lim
        lda [p2]
        cmp #$0100
        bcc @step               ; not marked
        and #$00FF
        tax
        lda gc_scans,x
        and #$00FF
        beq @step               ; nothing inside
        lda p2
        sta p1
        lda p2+2
        sta p1+2
        jsr gc_contents
        jsr gc_drain            ; (while music plays, gc_drain_t counts this
@step:  ldy #2                  ; object toward its tick, #81)
        lda [p2],y
        clc
        adc p2
        sta p2
        brl @obj
@lim:   cmp f:gc_rend
        bcs @end
        FRAME_GC @rt
        jsr gc_tline
        brl @obj
@end:   lda p2+2
        cmp hp_ptr+2
        bcc @nx
        brl @again
@nx:
        inc p2+2
        brl @bank

; Sweep: unmarked objects become free blocks (neighbours merged), marks
; are cleared, the free list is rebuilt, and a free run ending at the
; bump pointer gives its space back to it. gc_free = the free bytes.
; Entry A16 I16; exit A16 I16. A, X, Y, t1, t2, t3, p0, p2, m0 clobbered.
gc_sweep:
        lda #IG_GCSWEEP         ; (its ticks' spacing)
        sta f:gc_tstep
        stz gc_head
        stz gc_head+2
        stz m0                  ; free bytes (32)
        stz m0+2
        lda #HEAP_BANK
        sta p2+2
@bank:  stz p2                  ; p2 = the object, in bank p2+2
        lda #HEAP_BANK_END      ; gc_rend = where this bank ends; t3 the
        ldx p2+2                ; next tick line short of it (#47: the
        cpx hp_ptr+2            ; voices keep time through a collection,
        bne @full               ; at no cost an object)
        lda hp_ptr
@full:  sta f:gc_rend
        jsr gc_tline
        lda #$FFFF
        sta t1                  ; t1 = the start of a free run ($FFFF: none)
@obj:   lda p2
        cmp t3
        bcs @lim
        ldy #2
        lda [p2],y
        sta t2                  ; its size
        lda [p2]
        cmp #$0100
        bcc @free
        and #$00FF              ; marked: keep it, unmarked for next time
        sta [p2]
        jsr gc_close
        bra @step
@free:  jsr gc_poison
        lda t1
        cmp #$FFFF
        bne @step
        lda p2
        sta t1
@step:  lda p2
        clc
        adc t2
        sta p2
        bra @obj
@lim:   cmp f:gc_rend           ; a tick line, or the bank's end?
        bcs @end
        FRAME_GC @st
        jsr gc_tline
        bra @obj
@end:   lda p2+2                ; the bump bank: a free run at its end goes
        cmp hp_ptr+2            ; back to the bump pointer
        bne @closeb
        lda t1
        cmp #$FFFF
        beq @next
        sta hp_ptr
        bra @next
@closeb:
        jsr gc_close
@next:  lda p2+2
        cmp hp_ptr+2
        bcs @done
        inc p2+2
        brl @bank
@done:  lda #HEAP_BANK_END      ; free = the blocks + the bump space
        sec
        sbc hp_ptr
        clc
        adc m0
        sta m0
        bcc @b
        inc m0+2
@b:     lda hp_end              ; + whole banks above the bump bank
        sec
        sbc hp_ptr+2
        dec a
        clc
        adc m0+2                ; ~64 KB each (counted as $10000)
        sta m0+2
        lda m0
        sta f:gc_free
        lda m0+2
        sta f:gc_free+2
        rts

; Testing (TSF_TORTURE): the unmarked object p2 (t2 bytes) is poisoned,
; so a missing root shows; once, when it is freed, never again as part
; of a free block at each collection (#20: that cost grew with a free
; run's size, to 19% of a torture run). An older free block merged into
; a run gets just its header words again (#23).
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
gc_poison:
        lda ts_flags
        and #TSF_TORTURE
        beq @x
        ldx t2
        lda [p2]
        and #$00FF
        cmp #TY_FREE
        bne @p0
        lda t1                  ; an older free block inside a run: just its
        cmp #$FFFF              ; header words, so a pointer to it reads
        beq @x                  ; $DEAD again (#23; a run's first keeps
        cpx #8                  ; its: gc_close makes it the block)
        bcc @p0
        ldx #8
@p0:    lda #$DEAD
        ldy #$0000
@p:     sta [p2],y
        iny
        iny
        dex
        dex
        bne @p
@x:     rts

; End a free run (t1, to p2): make it one free block.
; Entry A16 I16; exit A16 I16. A, Y clobbered; t1 = none again.
gc_close:
        lda t1
        cmp #$FFFF
        beq @x
        lda p0                  ; p0 is the caller's: keep it
        pha
        lda p0+2
        pha
        lda t1
        sta p0
        lda p2+2
        sta p0+2
        lda p2
        sec
        sbc t1
        pha
        clc
        adc m0
        sta m0
        bcc @c
        inc m0+2
@c:     pla                     ; (torture poisoned its objects: gc_sweep)
        jsr gc_free_block
        pla
        sta p0+2
        pla
        sta p0
        lda #$FFFF
        sta t1
@x:     rts
