; =====================================================================
; Closures: which names are cells, which are free, and where each free
; variable's cell comes from (CPython's symtable, done in one pass).
;
; A function's unit ends before the unit around it, so when it ends it
; can't know whether a name it doesn't bind is a global or a local of a
; function around it (that one may bind it later on). So each function
; (cp_resolve, when it has a function or an open comprehension around
; it) lists every such name as a free variable, leaves its code loading
; it as a global, and passes the name up: an entry in the enclosing
; unit's cp_fixups whose offset is $C000 + its code object's constant
; index there (cp_make_function fills that in). When a unit learns that
; a name is its own local, it makes it a cell and rewrites the code
; object below it, and every one below that which got the name from it,
; to reach it through the cell (cp_patchfree: LOAD_GLOBAL -> LOAD_DEREF,
; in place). A comprehension's variable (a hidden local, cp_cmap) is
; resolved as soon as the function using it is made, since the name is
; gone once the comprehension ends; its cells are made where the
; comprehension starts (MAKE_CELLS), afresh on each run, as CPython's.
; A name that reaches the module is a global, and the code loads it as
; one.
; =====================================================================

; Bytes per instruction, by opcode: to walk bytecode (cp_patchfree, the
; comprehension's cells).
op_len: .byte 3, 3, 3, 3, 3, 1, 1, 1, 1, OPL_BIN ; LOAD_CONST .. BINARY
        .byte 1, 1, OPL_NOT, 3, OPL_JUMP, OPL_JUMP, OPL_JUMP, OPL_CALL, 1, OPL_PRINT ; NEG .. PRINT_EXPR
        .byte 3, 1, 3, 3, 3, OPL_SUBSCR, OPL_SUBSCR, 3, OPL_SUBSCR, 3 ; MAKE_FUNCTION .. DELETE_FAST
        .byte OPL_UNPACK, 1, 2, OPL_UNPACK, OPL_BUILD, OPL_BUILD, 2, OPL_ADDC, OPL_ADDC, 3 ; UNPACK_SEQUENCE .. LOAD_ATTR
        .byte OPL_ATTR, OPL_CALL, OPL_CALL, OPL_CALL, OPL_ATTR, OPL_ATTR, 1, 1, 1, OPL_CALL ; LOAD_METHOD .. CALL_EX
        .byte OPL_STAREXT, 2, 3, 3, 3, 3, 1, 1, 1, 3 ; STAR_EXTEND .. SEND
        .byte 2, 1, 1, 2, 1, 4, 1, 2, 1, 1   ; RAISE .. FRAME_OUT
        .byte 3, 3, 3, 3                     ; LOAD_NAME .. LOAD_CLASSDEREF
        .byte OPL_WITH, OPL_WITH, 1          ; BEFORE_WITH, WITH_EXIT, NOP
        .byte 2, 2, 3                        ; CONVERT, FORMAT, BUILD_STRING (T5)
        .byte 3                              ; JUMP_BACKWARD (U10a-0b)
        .assert * - op_len = OP_COUNT, "an opcode without its length"
        .assert OP_CALL = 17 && OP_CALL_KW = 41 && OP_CALL_METHOD = 42 && OP_CALL_METHOD_KW = 43 && OP_CALL_EX = 49, "op_len's calls (OPL_CALL: FRK_INIT's)"
        .assert OP_LOAD_METHOD = 40 && OP_STORE_ATTR = 44 && OP_DELETE_ATTR = 45, "op_len's attribute ops (OPL_ATTR: FRK_PROPM's, FRK_DROPA's)"
        .assert OP_BINARY = 9 && OP_PRINT_EXPR = 19 && OP_UNPACK_SEQUENCE = 30 && OP_UNPACK_EX = 33 && OP_STAR_EXTEND = 50, "op_len's REDO ops (OPL_BIN, OPL_PRINT, OPL_UNPACK, OPL_STAREXT: FRK_BIN*'s, FRK_REDO*'s, #45.1)"
        .assert OP_SUBSCR = 25 && OP_STORE_SUBSCR = 26 && OP_DELETE_SUBSCR = 28, "op_len's subscripts (OPL_SUBSCR: dn_redirect's <hop>, U14)"
        .assert OP_BUILD_MAP = 34 && OP_BUILD_SET = 35 && OP_SET_ADD = 37 && OP_MAP_ADD = 38, "op_len's displays, comprehension adds (OPL_BUILD, OPL_ADDC: dn_redirect's <hmap>, U14b)"
        .assert OP_NOT = 12 && OP_POP_JUMP_IF_FALSE = 14 && OP_JUMP_IF_FALSE_OR_POP = 15 && OP_JUMP_IF_TRUE_OR_POP = 16, "op_len's truth ops (OPL_NOT, OPL_JUMP: FRK_TR*1's, FRK_TR*3's, #47.2)"
        .assert OP_BEFORE_WITH = 74 && OP_WITH_EXIT = 75, "op_len's with ops (OPL_WITH: FRK_WEXIT's, U16)"

; A JUMP that goes back (to itself or before) becomes JUMP_BACKWARD
; (cp_finish, U10a-0b #77), every jump being patched by then: a loop's
; back edge polls Ctrl-C, a forward JUMP never does.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
cp_jumpback:
        ldy cu_code0
@w:     cpy cu_code
        bcs @x
        tyx
        lda f:cp_code & $FF0000,x
        and #$00FF
        cmp #OP_JUMP
        bne @len
        tya                     ; its offset in the unit
        sec
        sbc cu_code0
        cmp f:(cp_code & $FF0000)+1,x ; (carry: the target is at or before it)
        lda #OP_JUMP
        bcc @len
        M8
        lda #OP_JUMP_BACKWARD
        sta f:cp_code & $FF0000,x
        M16
        lda #OP_JUMP
@len:   tax
        lda op_len,x
        and #$00FF
        sta cp_t
        tya
        clc
        adc cp_t
        tay
        bra @w
@x:     rts

; A generator function's RETURNs become GENRETs (cp_finish): its code
; is known to be one only once a yield has been read.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
cp_genret:
        jsr cp_cflags_get
        and #CF_GEN
        beq @x
        ldy cu_code0
@w:     cpy cu_code
        bcs @x
        tyx
        lda f:cp_code & $FF0000,x
        and #$00FF
        cmp #OP_RETURN
        bne @len
        M8
        lda #OP_GENRET
        sta f:cp_code & $FF0000,x
        M16
        lda #OP_RETURN
@len:   tax
        lda op_len,x
        and #$00FF
        sta cp_t
        tya
        clc
        adc cp_t
        tay
        bra @w
@x:     rts

; The unit's names, at its end (cp_finish, a function's unit): which
; locals are cells (cp_fcells), which names are free (cp_fnames), its
; name references made LOAD_FAST / LOAD_DEREF, the code objects of the
; functions inside it told where their free variables come from. Its
; free names then go up, as entries at cu_fix0 on (cp_freew: their end).
; Entry A16 I16; exit A16 I16.
cp_resolve:
        lda #$0000
        sta f:cp_nf
        sta f:cp_nc
        jsr cp_frame_cells      ; (an EXEC in a pause's frame: its cells)
        jsr cp_hasenc
        lda #$0000
        rol a
        pha                     ; (1,s below: 1 when a function or open
        ldx cu_fix0             ; comprehension is around it)
@a:     cpx cu_fix              ; the free names of the functions inside
                                ; it, first: they decide the cells
        bcc @a1
        brl @b0
@a1:    lda f:cp_fixups & $FF0000,x
        cmp #$C000
        bcs @a2
        brl @anext
@a2:    phx                     ; 1,s: the entry, 3,s: the flag
        lda cu_kind             ; (a class body's names are never theirs,
        cmp #CU_CLASS           ; but for its __class__ cell: U5)
        bne @aloc
        lda f:(cp_fixups & $FF0000)+2,x
        and #$3FFF
        sec
        sbc f:cn_first
        cmp #CN_CLASS
        bne @anl
        lda 1,s
        tax
@aloc:
        lda f:(cp_fixups & $FF0000)+2,x
        and #$3FFF
        jsr cp_find_local
        bcc @anl
        txa                     ; a local here: a cell, and theirs
        jsr cp_addcell
        pha
        lda 3,s
        tax
        pla
        jsr cp_child_src
        lda f:(cp_fixups & $FF0000)+2,x
        and #$3FFF
        jsr cp_patchfree
        bra @anext2
@anl:   lda 1,s
        tax
        lda f:(cp_fixups & $FF0000)+2,x
        and #$3FFF
        jsr cp_is_global
        bcc @afree
        lda 1,s                 ; global here: so it is for them; but
        tax                     ; nonlocal there needs a binding
        lda f:(cp_fixups & $FF0000)+2,x
        bpl @anext2
        and #$3FFF
        brl cp_nobinding
@afree: lda 1,s                 ; free here too: theirs comes from our
        tax                     ; free slot (after the locals), when
        lda 3,s                 ; something around could bind it; else
        bne @af1                ; a global (mailbox #22; __class__: a
        lda f:(cp_fixups & $FF0000)+2,x ; class around, U5)
        jsr cp_isclasscell
        lda 1,s
        tax
        bcs @af1
        lda f:(cp_fixups & $FF0000)+2,x
        bpl @anext2
        and #$3FFF
        brl cp_nobinding
@af1:   lda f:(cp_fixups & $FF0000)+2,x
        jsr cp_addfree
        clc
        adc cu_nloc
        pha
        lda 3,s
        tax
        pla
        jsr cp_child_src
@anext2:
        plx
@anext: inx
        inx
        inx
        inx
        brl @a
@b0:    ldx cu_fix0             ; then its own references
@b:     cpx cu_fix
        bcc @b1
        brl @done
@b1:    lda f:cp_fixups & $FF0000,x
        cmp #$C000
        bcc @b2
        brl @bnext
@b2:    phx                     ; 1,s: the entry, 3,s: the flag
        lda cu_kind
        cmp #CU_CLASS
        bne @bfn
        jsr cp_class_ref
        bra @bnext2
@bfn:   lda f:(cp_fixups & $FF0000)+2,x
        jsr cp_find_local
        bcc @bnl
        txa                     ; a local: LOAD_FAST, or LOAD_DEREF for a
        pha                     ; cell
        jsr cp_iscell
        lda 3,s
        tax
        lda f:cp_fixups & $FF0000,x
        tax
        bcs @deref
        lda f:cp_code,x         ; LOAD_GLOBAL -> LOAD_FAST, STORE_ likewise
        clc
        adc #OP_LOAD_FAST-OP_LOAD_GLOBAL
        bra @put
@deref: lda f:cp_code,x         ; -> LOAD_DEREF, STORE_DEREF, DELETE_DEREF
        and #$00FF
        jsr cp_derefop
@put:   sta f:cp_code,x         ; (writes the operand's low byte too...)
        pla
        sta f:cp_code+1,x       ; (...which is the slot)
        bra @bnext2
@bnl:   jsr cp_is_global        ; global here: it stays a global
        bcs @bnext2
        ora #$8000              ; nonlocal here: free, and must be bound
        jsr cp_is_global
        bcs @bfree
        and #$3FFF              ; anything else: free, when something
        pha                     ; around could bind it (__class__: a
        lda 5,s                 ; class around, U5)
        bne @bf1
        lda 1,s
        jsr cp_isclasscell
        bcc @bglob
@bf1:   pla
        jsr cp_addfree
        bra @bnext2
@bglob: pla
        bra @bnext2
@bfree: pha
        lda 5,s
        bne @bf
        pla                     ; (a nonlocal with nothing around it)
        and #$3FFF
        brl cp_nobinding
@bf:    pla
        jsr cp_addfree
@bnext2:
        plx
@bnext: inx
        inx
        inx
        inx
        brl @b
@done:  ldx cu_glob0             ; each nonlocal declared here is free,
        ldy #$0000              ; used or not: it must be bound around it
@nl:    cpy cu_nglob
        beq @nlx
        lda f:cp_globs & $FF0000,x
        bpl @nln
        pha
        lda 3,s
        bne @nlf
        pla
        and #$3FFF
        brl cp_nobinding
@nlf:   pla
        phx
        phy
        jsr cp_addfree
        ply
        plx
@nln:   inx
        inx
        iny
        bra @nl
@nlx:   pla
        ldx cu_fix0             ; the free names go up: entries at cu_fix0
        ldy #$0000              ; ($BFFF: cp_make_function puts the code
@up:    tya                     ; object's constant index there)
        cmp f:cp_nf
        bcs @x
        phx
        tyx
        lda f:cp_fnames,x
        plx
        sta f:(cp_fixups & $FF0000)+2,x
        lda #$BFFF
        sta f:cp_fixups & $FF0000,x
        inx
        inx
        inx
        inx
        iny
        iny
        bra @up
@x:     txa
        sta f:cp_freew
        rts

; A class body's own reference at entry X (cp_resolve): to a name
; declared global, it stays a global's; else it is its namespace's
; (LOAD_NAME, STORE_NAME, DELETE_NAME); and a load, with a function
; around, is a free name too: if that function binds it, cp_patchfree
; makes it LOAD_CLASSDEREF (the namespace's, else the cell's), as
; CPython's LOAD_FROM_DICT_OR_DEREF. 5,s: cp_resolve's flag.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
cp_class_ref:
        lda f:(cp_fixups & $FF0000)+2,x
        jsr cp_is_global
        bcs @x
        ora #$8000              ; declared nonlocal (#16.3): the cell's, a
        jsr cp_is_global        ; global op cp_patchfree makes LOAD_DEREF
        bcs @x                  ; and the rest (cp_resolve: it's free)
        lda 3,s                 ; (the entry)
        tax
        lda f:cp_fixups & $FF0000,x
        tax
        lda f:cp_code,x
        and #$00FF
        ldy #OP_LOAD_NAME
        cmp #OP_LOAD_GLOBAL
        beq @put
        ldy #OP_STORE_NAME
        cmp #OP_STORE_GLOBAL
        beq @put
        ldy #OP_DELETE_NAME
@put:   tya
        M8
        sta f:cp_code,x
        M16
        cmp #OP_LOAD_NAME
        bne @x
        lda 5,s                 ; a load, a function around: free, unless
        beq @x                  ; the body binds the name (it is then
        lda f:cp_code+1,x       ; never the function's: #16.2)
        pha
        jsr cp_stored
        pla
        bcs @x
        jsr cp_addfree
@x:     rts

; Carry set when name A (bit 15 ignored) is __class__ and a class's unit
; is around this one: its cell is the class's (compiler.s
; cp_class_cell), whatever else is around.
; Entry A16 I16; exit A16 I16. A, X clobbered.
cp_isclasscell:
        and #$3FFF
        sec
        sbc f:cn_first
        cmp #CN_CLASS
        bne @no
        ldx #cp_units & $FFFF
@l:     cpx cp_us
        bcs @no
        lda f:(cp_units & $FF0000)+cu_kind-cu_first,x
        cmp #CU_CLASS
        beq @yes
        txa
        clc
        adc #cu_size
        tax
        bra @l
@yes:   sec
        rts
@no:    clc
        rts

; SyntaxError: no binding for nonlocal 'A' found. Never returns.
cp_nobinding:
        sta err_name
        ldx #ec_nonlocal_none & $FFFF
        jml ts_raise_fc_l

; A = the opcode reaching through a cell for name reference A
; (LOAD_GLOBAL, STORE_GLOBAL, DELETE_GLOBAL).
; Entry A16 I16; exit A16 I16.
cp_derefop:
        cmp #OP_LOAD_GLOBAL
        bne @c
        lda #OP_LOAD_DEREF
        rts
@c:     cmp #OP_LOAD_NAME
        bne @s
        lda #OP_LOAD_CLASSDEREF
        rts
@s:     cmp #OP_STORE_GLOBAL
        bne @d
        lda #OP_STORE_DEREF
        rts
@d:     lda #OP_DELETE_DEREF
        rts

; Carry set when a function's unit or an open comprehension is around
; this unit: then its free names may be someone's local.
; Entry A16 I16; exit A16 I16. A, X clobbered.
cp_hasenc:
        lda f:cp_cmapn
        bne @yes
        ldx #cp_units & $FFFF
@l:     cpx cp_us
        bcs @no
        lda f:(cp_units & $FF0000)+cu_kind-cu_first,x
        cmp #CU_FUNC
        beq @yes
        txa
        clc
        adc #cu_size
        tax
        bra @l
@yes:   sec
        rts
@no:    clc
        rts

; A = the index of free name A (bit 15: declared nonlocal) in cp_fnames,
; added if new.
; Entry A16 I16; exit A16 I16. X clobbered.
cp_addfree:
        pha
        ldx #$0000
@l:     txa
        cmp f:cp_nf
        bcs @new
        lda f:cp_fnames,x
        eor 1,s
        and #$3FFF
        beq @old
        inx
        inx
        bra @l
@old:   lda f:cp_fnames,x       ; (a nonlocal stays one)
        ora 1,s
        sta f:cp_fnames,x
        bra @ix
@new:   cpx #$00FE
        bcc @room
        ldx #ec_freevars & $FFFF
        jml ts_raise_fc_l
@room:  lda 1,s
        sta f:cp_fnames,x
        txa
        inc a
        inc a
        sta f:cp_nf
@ix:    pla
        txa
        lsr a
        rts

; Slot A is a cell (cp_fcells), once. A kept.
; Entry A16 I16; exit A16 I16. X clobbered.
cp_addcell:
        jsr cp_iscell
        bcs @x
        pha
        lda f:cp_nc
        cmp #$00FE
        bcc @room
        ldx #ec_cellvars & $FFFF
        jml ts_raise_fc_l
@room:  tax
        pla
        sta f:cp_fcells,x
        pha
        txa
        inc a
        inc a
        sta f:cp_nc
        pla
@x:     rts

; Carry set when slot A is a cell (cp_fcells). A kept.
; Entry A16 I16; exit A16 I16. X clobbered.
cp_iscell:
        pha
        ldx #$0000
@l:     txa
        cmp f:cp_nc
        bcs @no
        lda f:cp_fcells,x
        cmp 1,s
        beq @yes
        inx
        inx
        bra @l
@yes:   pla
        sec
        rts
@no:    pla
        clc
        rts

; The function whose free name the entry at X (cp_fixups) passed up gets
; its cell for it from slot A of this unit's frames: t2 = its code object
; (this unit's constant, at the entry's offset - $C000), its free table's
; entry for the name gets A. X kept.
; Entry A16 I16; exit A16 I16. A, Y clobbered.
cp_child_src:
        phx
        pha                     ; 1,s: the slot, 3,s: the entry
        lda f:cp_fixups & $FF0000,x
        sec
        sbc #$C000
        asl a
        asl a
        clc
        adc cu_k0
        tax
        lda f:cp_consts & $FF0000,x
        sta t2
        lda f:(cp_consts & $FF0000)+2,x
        sta t2+2
        lda 3,s
        tax
        lda f:(cp_fixups & $FF0000)+2,x
        and #$3FFF
        jsr cp_cofind
        bcc @x
        iny                     ; (its slot: after the name)
        iny
        lda 1,s
        sta [t2],y
@x:     pla
        plx
        rts

; Y = the offset of the code object t2's free table.
; Entry A16 I16; exit A16 I16. A clobbered.
cp_coftab:
        ldy #CO_NCONSTS         ; constants, local names, qualname
        lda [t2],y
        asl a
        asl a
        pha
        ldy #CO_NLOCALS
        lda [t2],y
        and #$00FF
        pha
        ldy #CO_NQUAL
        lda [t2],y
        and #$00FF
        clc
        adc 1,s
        asl a
        adc 3,s
        adc #CO_CONSTS
        tay
        pla
        pla
        rts

; Carry set when the code object t2 has free name A: Y = its entry's
; offset, X = its index. A kept.
; Entry A16 I16; exit A16 I16.
cp_cofind:
        pha
        jsr cp_coftab
        ldy #CO_NFREE
        lda [t2],y
        and #$00FF
        pha                     ; 1,s: how many, 3,s: the name
        jsr cp_coftab
        ldx #$0000
@l:     txa
        cmp 1,s
        bcs @no
        lda [t2],y
        eor 3,s
        and #$3FFF
        beq @yes
        iny
        iny
        iny
        iny
        inx
        bra @l
@yes:   pla
        pla
        sec
        rts
@no:    pla
        pla
        clc
        rts

; Free name A of the code object t2 turned out to be an enclosing
; function's local: its LOAD_GLOBAL, STORE_GLOBAL and DELETE_GLOBAL of
; it become LOAD_DEREF and the rest, of its free slot (after its
; locals), in place; and so in each code object inside it that gets the
; name's cell from that slot.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered (t2 kept).
cp_patchfree:
        jsr cp_cofind
        bcs @f
        rts
@f:     pha                     ; 9,s: the name
        lda t2+2
        pha                     ; 7,s
        lda t2
        pha                     ; 5,s: the code object
        ldy #CO_NLOCALS
        lda [t2],y
        and #$00FF
        stx cp_t
        clc
        adc cp_t
        pha                     ; 3,s: the slot
        ldy #CO_BC              ; 1,s: the bytecode's end
        lda [t2],y
        ldy #CO_BCLEN
        clc
        adc [t2],y
        pha
        ldy #CO_BC
        lda [t2],y
        tay
@w:     tya                     ; every instruction
        cmp 1,s
        bcs @kids
        lda [t2],y
        and #$00FF
        cmp #OP_COUNT
        bcs @kids
        cmp #OP_LOAD_GLOBAL
        beq @name
        cmp #OP_LOAD_NAME       ; (a class body's: LOAD_CLASSDEREF)
        beq @name
        cmp #OP_STORE_GLOBAL
        beq @name
        cmp #OP_DELETE_GLOBAL
        bne @next
@name:  pha
        iny
        lda [t2],y              ; its name: the operand, or a global site's
        dey                     ; slot's (T6a U3b: its operand is the slot)
        pha
        lda 3,s
        cmp #OP_LOAD_GLOBAL
        beq @slot
        cmp #OP_STORE_GLOBAL
        bne @op
@slot:  lda 1,s
        clc
        adc #GS_NAME
        phy
        tay
        lda [t2],y
        ply
        sta 1,s
@op:    pla
        cmp 11,s
        bne @nn
        pla                     ; this name: through the cell
        jsr cp_derefop
        M8
        sta [t2],y
        M16
        iny
        lda 3,s
        sta [t2],y
        dey
        lda [t2],y
        and #$00FF
        pha
@nn:    pla
@next:  tax
        lda op_len,x
        and #$00FF
        sta cp_t
        tya
        clc
        adc cp_t
        tay
        bra @w
@kids:  ldy #CO_NCONSTS         ; the code objects among its constants
        lda [t2],y
        asl a
        asl a
        adc #CO_CONSTS
        sta 1,s                 ; (1,s: their end)
        ldy #CO_CONSTS
@k:     tya
        cmp 1,s
        bcs @x
        lda [t2],y
        bit #$0003
        bne @knext
        pha
        iny
        iny
        lda [t2],y
        dey
        dey
        cmp #HEAP_BANK
        bcc @kpop
        tax                     ; a code object, whose name's cell is ours?
        pla
        phy
        sta t2
        stx t2+2
        lda [t2]
        and #$00FF
        cmp #TY_CODE
        bne @kback
        lda 11,s
        jsr cp_cofind
        bcc @kback
        iny
        iny
        lda [t2],y
        cmp 5,s
        bne @kback
        lda 11,s
        jsr cp_patchfree
@kback: lda 7,s                 ; (t2: ours again)
        sta t2
        lda 9,s
        sta t2+2
        ply
        bra @knext
@kpop:  pla
@knext: iny
        iny
        iny
        iny
        bra @k
@x:     pla
        pla
        pla
        pla
        pla
        rts

; Carry set when name A is a hidden local of a comprehension open in
; this unit (cp_cmap): A = its slot, marked as used by a function inside
; it (bit 15), so it becomes a cell (cp_comp_cells).
; Entry A16 I16; exit A16 I16. X, Y clobbered.
cp_cmap_capture:
        pha
        lda f:cp_cmapn
        tax
@l:     txa
        beq @no
        dex
        dex
        dex
        dex
        lda f:cp_cmap,x
        cmp 1,s
        bne @l
        lda f:cp_cmap+2,x
        xba
        and #$003F
        cmp f:cp_lvl
        bne @l
        lda f:cp_cmap+2,x
        ora #$8000
        sta f:cp_cmap+2,x
        and #$00FF
        plx
        sec
        rts
@no:    pla
        clc
        rts

; The comprehension ending (its names: cp_cmap from cp_cbase): those a
; function inside it used get cells where it starts (the MAKE_CELLS
; whose operand is at X: a tuple of their slots), and its code from
; there loads and stores them through the cells.
; Entry A16 I16; exit A16 I16.
cp_comp_cells:
        phx                     ; 3,s: the operand's offset
        lda #$0000
        pha                     ; 1,s: how many
        lda f:cp_cbase
        tax
@n:     txa
        cmp f:cp_cmapn
        bcs @c
        lda f:cp_cmap+2,x
        bpl @nn
        lda 1,s
        inc a
        sta 1,s
@nn:    inx
        inx
        inx
        inx
        bra @n
@c:     lda 1,s
        bne @some
        pla
        plx
        rts
@some:  jsl tp_new_l            ; p0: the slots, as ints
        ldy #8
        lda f:cp_cbase
        tax
@f:     txa
        cmp f:cp_cmapn
        bcs @k
        lda f:cp_cmap+2,x
        bpl @fn
        and #$00FF
        sec
        rol a
        sta [p0],y
        iny
        iny
        lda #$0000
        sta [p0],y
        iny
        iny
@fn:    inx
        inx
        inx
        inx
        bra @f
@k:     lda p0
        sta t0
        lda p0+2
        sta t0+2
        jsr cp_add_const
        pha
        lda 5,s
        tax
        pla
        sta f:cp_code,x
        inx                     ; its code from after the MAKE_CELLS
        inx
@w:     cpx cu_code
        bcs @x
        lda f:cp_code,x
        and #$00FF
        cmp #OP_LOAD_FAST
        beq @fast
        cmp #OP_STORE_FAST
        beq @fast
        cmp #OP_DELETE_FAST
        bne @adv
@fast:  pha
        lda f:cp_code+1,x
        jsr cp_comp_iscell
        pla
        bcc @adv
        pha                     ; -> its _DEREF
        sec
        sbc #OP_LOAD_FAST-OP_LOAD_GLOBAL
        jsr cp_derefop
        M8
        sta f:cp_code,x
        M16
        pla
@adv:   phx
        tax
        lda op_len,x
        and #$00FF
        clc
        adc 1,s
        plx
        tax
        bra @w
@x:     pla
        plx
        rts

; Carry set when slot A is one of the ending comprehension's names that
; a function used.
; Entry A16 I16; exit A16 I16. A, Y clobbered.
cp_comp_iscell:
        phx
        pha
        lda f:cp_cbase
        tax
@l:     txa
        cmp f:cp_cmapn
        bcs @no
        lda f:cp_cmap+2,x
        bpl @n
        and #$00FF
        cmp 1,s
        beq @yes
@n:     inx
        inx
        inx
        inx
        bra @l
@yes:   pla
        plx
        sec
        rts
@no:    pla
        plx
        clc
        rts

; nonlocal NAME, NAME...: in a function, the name is an enclosing
; function's local (cp_resolve checks there is one). It is listed with
; the `global` names, bit 15 set.
; Entry A16 I16, tk = nonlocal; exit A16 I16.
cp_nonlocal:
        lda cu_kind
        cmp #CU_FUNC
        beq @l
        cmp #CU_CLASS           ; (a class body's too, as CPython's: #16.3)
        beq @l
        jsr lx_next             ; at the module: assigned before (as
        lda tk                  ; CPython checks that first), or not
        cmp #T_NAME             ; allowed
        bne @mod
        lda tk_val
        jsr cp_stored
        bcc @mod
        lda tk_val
        sta err_name
        ldx #ec_nonlocal_before & $FFFF
        jml ts_raise_fc_l
@mod:   ldx #ec_nonlocal_mod & $FFFF
        jml ts_raise_fc_l
@l:     jsr lx_next
        lda tk
        cmp #T_NAME
        beq @name
        jmp cp_syntax
@name:  lda tk_val
        jsr cp_is_global        ; (global too: CPython refuses)
        bcc @ng
        sta err_name
        ldx #ec_nonlocal_global & $FFFF
        jml ts_raise_fc_l
@ng:    jsr cp_find_local       ; (bound already: CPython refuses: a
        bcc @new                ; parameter, or assigned before)
        lda tk_val
        sta err_name
        stx cp_t
        jsr cp_nparams
        cmp cp_t
        beq @asg
        bcc @asg
        ldx #ec_nonlocal_param & $FFFF
        jml ts_raise_fc_l
@asg:   ldx #ec_nonlocal_before & $FFFF
        jml ts_raise_fc_l
@new:   lda cu_nglob
        asl a
        clc
        adc cu_glob0
        tax
        cpx #CP_GLOBS_END
        bcc @room
        jmp cp_toolong
@room:  lda tk_val
        ora #$8000
        sta f:cp_globs & $FF0000,x
        inc cu_nglob
        jsr lx_next
        lda tk
        cmp #T_COMMA
        beq @l
        rts

; The function just made (constant A of this unit) passed up its free
; names (cp_fixups from cu_fix to cp_freew): each entry gets $C000 + A.
; One that is a comprehension's variable here is resolved now (its name
; goes with the comprehension); in a function the rest stay, for its
; end (cp_resolve); at the module they are globals.
; Entry A16 I16; exit A16 I16.
cp_freeup:
        ora #$C000
        pha                     ; 5,s: the entries' offset
        lda f:cp_freew
        pha                     ; 3,s: their end
        ldx cu_fix
        phx                     ; 1,s: where the next one kept goes
@e:     txa
        cmp 3,s
        bcs @end
        lda 5,s
        sta f:cp_fixups & $FF0000,x
        lda f:(cp_fixups & $FF0000)+2,x
        and #$3FFF
        phx
        jsr cp_cmap_capture
        plx
        bcc @keep
        jsr cp_child_src        ; a comprehension's variable: its cell
        lda f:(cp_fixups & $FF0000)+2,x
        and #$3FFF
        phx
        jsr cp_patchfree
        plx
        bra @next
@keep:  lda f:cp_fixups & $FF0000,x
        sta t0
        lda f:(cp_fixups & $FF0000)+2,x
        sta t0+2
        phx
        lda 3,s
        tax
        lda t0
        sta f:cp_fixups & $FF0000,x
        lda t0+2
        sta f:(cp_fixups & $FF0000)+2,x
        txa
        clc
        adc #4
        sta 3,s
        plx
@next:  inx
        inx
        inx
        inx
        bra @e
@end:   lda cu_kind
        cmp #CU_FUNC
        beq @fn
        cmp #CU_CLASS           ; (a class body passes them on: cp_resolve)
        bne @mod
@fn:    lda 1,s
        sta cu_fix
        bra @x
@mod:   ldx cu_fix              ; at the module: globals (no nonlocal)
@m:     txa
        cmp 1,s
        bcs @x
        lda f:(cp_fixups & $FF0000)+2,x
        bpl @mn
        and #$3FFF
        jmp cp_nobinding
@mn:    inx
        inx
        inx
        inx
        bra @m
@x:     pla
        pla
        pla
        rts

; A = this function's parameters (its first locals: positional, keyword-
; only, *args, **kwargs).
; Entry A16 I16; exit A16 I16.
cp_nparams:
        lda cu_nargs
        and #$00FF
        sta cp_n
        lda cu_nargs+1
        and #$00FF
        clc
        adc cp_n
        sta cp_n
        jsr cp_cflags_get
        bit #CF_VARARGS
        beq @nv
        inc cp_n
@nv:    bit #CF_VARKW
        beq @nk
        inc cp_n
@nk:    lda cp_n
        rts

; Carry set when this unit's code so far stores or deletes the global
; name A (STORE_GLOBAL, DELETE_GLOBAL; a class body's STORE_NAME and
; DELETE_NAME too).
; Entry A16 I16; exit A16 I16. A, X clobbered.
cp_stored:
        pha
        ldx cu_code0
@w:     cpx cu_code
        bcs @no
        lda f:cp_code,x
        and #$00FF
        cmp #OP_STORE_GLOBAL
        beq @op
        cmp #OP_STORE_NAME      ; (a class body's, already made its own)
        beq @op
        cmp #OP_DELETE_NAME
        beq @op
        cmp #OP_DELETE_GLOBAL
        bne @next
@op:    lda f:cp_code+1,x
        cmp 1,s
        beq @yes
        lda f:cp_code,x
        and #$00FF
@next:  phx
        tax
        lda op_len,x
        and #$00FF
        clc
        adc 1,s
        plx
        tax
        bra @w
@yes:   pla
        sec
        rts
@no:    pla
        clc
        rts
