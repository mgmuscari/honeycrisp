; =====================================================================
; The bytecode verifier (T7b U10a; mailbox #49, #51, #53, #68). Bank
; $FF, after pdwrite.s. A cache stands in for the compiler (#52), so
; every invariant the compiler keeps is a rule here: a code object that
; passes is one the VM runs without a check of its own. The host's
; reference (src/tsverify.rs) keeps the same rules; the two give the
; same verdict on every code object (the differential pins).
;
; The abstract state at an instruction: a kind per stack cell (the
; reviewer's lattice, #42.1, #52.3) and per local slot, the join of every
; edge into it, to a fixpoint. States are kept at block heads only (pc 0,
; targets, handlers, finally stubs); a block is walked from its head,
; each instruction reached only by falling from the one before. Every
; check's passing kinds are closed downward and every join is a
; lattice's, so the worklist's order (a stack here) can't change the
; verdict (tsverify.rs K::object).
;
; Its work area is bank 4 (DBR = $04 while it runs): the compiler's,
; done with by then (cp_compile's end, a cache's load). Anything past a
; bound there is a reject ("doesn't fit"): the source is compiled.
; =====================================================================

TV_W     = $040000          ; the work area's bank (mvn's operands)
; (offsets in bank 4, read with DBR = $04)
TV_PCT   = $0000            ; per pc: 0 not an instruction, 1 one, else
                            ; its block head's record; then the constants'
                            ; table, the Ls, the records, the worklist
TV_ITEND = $F000            ; the code objects still to check (items),
                            ; down from here to the area in use (tv_top)
tv_ent   = $F000            ; the entry's Ls: parameters (256 words),
tv_entf  = $F200            ; frees (256 words)
tv_v     = $F400            ; variables:
tv_why   = tv_v             ; the rule a reject broke (0: passed)
tv_at    = tv_v + $02       ; the pc it was checked at
tv_code  = tv_v + $04       ; and the code object (4)
tv_fresh = tv_v + $08       ; nonzero: its global sites must be unfilled
tv_isp   = tv_v + $0A       ; the newest item
tv_s     = tv_v + $0C       ; native S inside the entry (tv_rej's)
tv_nest  = tv_v + $0E       ; this code object's nesting, and how it's
tv_mode  = tv_v + $10       ; entered: 0 a module's, 1 a function's with
                            ; its parameters' kinds, 2 a function's any
tv_size  = tv_v + $12       ; its header's fields
tv_na    = tv_v + $14
tv_nl    = tv_v + $16
tv_stk   = tv_v + $18
tv_nk    = tv_v + $1A
tv_bc    = tv_v + $1C
tv_ko    = tv_v + $1E
tv_fl    = tv_v + $20
tv_nc    = tv_v + $22
tv_nf    = tv_v + $24
tv_nq    = tv_v + $26
tv_po    = tv_v + $28
tv_len   = tv_v + $2A
tv_lines = tv_v + $2C
tv_ext   = tv_v + $2E
tv_gsl   = tv_v + $30
tv_nmat  = tv_v + $32       ; where its names, frees and cells' tables are
tv_frat  = tv_v + $34
tv_ceat  = tv_v + $36
tv_nsl   = tv_v + $38       ; locals + frees
tv_xn    = tv_v + $3A       ; exception table entries
tv_rs    = tv_v + $3C       ; a record's size,
tv_loc   = tv_v + $3E       ; and where its locals start in it
tv_kt    = tv_v + $40       ; the constants' table
tv_cur   = tv_v + $42       ; the state being walked (a record)
tv_wl    = tv_v + $44       ; the worklist: its base,
tv_wn    = tv_v + $46       ; and size in bytes
tv_top   = tv_v + $48       ; the area's next free byte
tv_nst   = tv_v + $4A       ; finally stubs (sites), in bytes of tv_stubs
tv_dep   = tv_v + $4C       ; the walk: the depth,
tv_low   = tv_v + $4E       ; the lowest this instruction popped to,
tv_op    = tv_v + $50       ; its opcode,
tv_nxt   = tv_v + $52       ; the next instruction,
tv_falls = tv_v + $54       ; nonzero: it falls into that one
tv_i     = tv_v + $56       ; scratch
tv_j     = tv_v + $58
tv_k     = tv_v + $5A
tv_n     = tv_v + $5C
tv_t     = tv_v + $5E
tv_u     = tv_v + $60
tv_chg   = tv_v + $62       ; a join changed its head
tv_hd    = tv_v + $64       ; the head joined into
tv_ra    = tv_v + $66       ; tv_raise: the pc raising,
tv_rl    = tv_v + $68       ; the depth it may cut to,
tv_ri    = tv_v + $6A       ; the entry looked at
tv_jt    = tv_v + $6C       ; tv_jedge's target
tv_c1    = tv_v + $6E       ; a cell's second word (tv_pop, tv_peek)
tv_et    = tv_v + $70       ; tv_edge's target
tv_r0    = tv_v + $72       ; tv_jcell's join
tv_r1    = tv_v + $74
tv_ncel  = tv_v + $76       ; a record's cells: CO_STACK + 2
tv_runs  = tv_v + $78       ; calls so far (TSF_VERIFY's pin)
tv_bef   = tv_v + $7A       ; the depth an instruction starts at
tv_lim   = tv_v + $7C       ; the deepest code may go: CO_STACK - CO_SPARE
tv_stubs = $F500            ; per finally site: its pc, its stub
TV_NSTUB = 23               ; (a W's mask: 16 bits, and 7 in its first word)
tv_dps   = $F600            ; DP $20-$5F as they were
TV_VLO   = tv_ent           ; the work area's named part, read absolute with
TV_VHI   = tv_dps + 64      ; DBR = $04 (rom.rs's operand lint allows these)
        .assert tv_v + $7E <= tv_stubs && tv_stubs + TV_NSTUB*4 <= tv_dps && tv_dps + 64 <= CAP_END, "the verifier's variables in bank 4"
        .assert TV_ITEND <= tv_ent, "the verifier's items"

; the kinds (a cell: a word, the kind and its extra, then a word)
K_VAL    = 0
K_LIST   = 1
K_SET    = 2
K_DICT   = 3
K_STR    = 4
K_KWN    = 5                ; a tuple of n name cells (a constant): n
K_TUP    = 6                ; a tuple: $100 + kind when its length n is known
K_ITER   = 7
K_EXC    = 8
K_PREV   = 9
K_RECP   = 10               ; FINALLY's record: its prev, its X,
K_RECX   = 11
K_RECW   = 12               ; its W: $8000 + kind if it may be plain; its
                            ; stubs a mask of sites (tv_stubs): 0-15 its
                            ; second word, 16-22 bits 8-14 of its first
K_METH0  = 13
K_METH   = 14
K_ZERO   = 15
K_KWDEF  = 16               ; BUILD_TUPLE over raw 0s: n
K_FN     = 17               ; MAKE_FUNCTION's, not yet escaped: constant k
; the locals' kinds (a word each)
L_VAL    = 0
L_CELL   = 1
L_ITER   = 2
L_DICT   = 3
; the constants' table: 8 bytes each
KT_KIND  = 0                ; KC_* (a byte)
KT_FL    = 1                ; KF_* (a byte)
KT_N     = 2                ; a tuple's length; a code's nargs (a byte),
KT_NF    = 3                ; and nfree
KT_LS    = 4                ; a code's Ls: its calls' (nargs words), then
                            ; its frees' as made (nfree words)
KT_FRAT  = 6                ; a code's free table (its offset)
KC_VAL   = 0
KC_STR   = 1
KC_KWN   = 2
KC_TUP   = 3
KC_ZERO  = 4
KC_CODE  = 5
KF_INTS  = $01              ; a tuple of small ints
KF_MADE  = $02              ; MAKE_FUNCTION'd
KF_LOAD  = $04              ; LOAD_CONST'd
KF_ESC   = $08              ; escaped: its parameters any
KF_SEEN  = $10              ; its calls' kinds recorded
; a record: flags, depth, the cells, the locals
RC_FL    = 0                ; bit 0 reached, bit 1 on the worklist
RC_DEP   = 2
RC_CELLS = 4
; an item: the code object, nest, mode, np, nf, the Ls
IT_ADDR  = 0
IT_NEST  = 4
IT_MODE  = 6
IT_NP    = 8
IT_NF    = 10
IT_LS    = 12

NAME_DOT0 = $FFFE           ; comprehensions.s: .0, a comprehension's iterator

; (a long entry with DBR = $04, the work area's bank)
tv_module_l:
        phb
        pea $0404
        plb
        plb
        jsr tv_module
        plb
        rtl

; tv_module_l: may the code object at p0 run as a module's code (import's,
; exec's) with no check of the VM's own? A = 1: its global sites must be
; unfilled (a cache's, U10b). Carry clear: yes, A = 0. Carry set: no,
; A = the rule broken (tv_why), at tv_at in tv_code.
; Entry A16 I16; exit A16 I16. Bank 4 clobbered; DP $20-$5F kept.
tv_module:
        inc tv_runs
        sta tv_fresh
        ldx #62
@sv:    lda t0,x
        sta tv_dps,x
        dex
        dex
        bpl @sv
        tsc
        sta tv_s
        jsr tv_main
        stz tv_why
        clc
tv_out: ldx #62                 ; (carry kept)
@rs:    lda tv_dps,x
        sta t0,x
        dex
        dex
        bpl @rs
        lda tv_why
        rts
; A reject: rule A (tv_rj: the byte after its jsr). Unwinds to tv_module.
tv_rj:  plx
        lda f:$FF0001,x
        and #$00FF
tv_rej: sta tv_why
        lda tv_s
        tcs
        sec
        bra tv_out

; The root, then every code object it makes, each as its maker enters it.
tv_main:
        lda #TV_ITEND
        sta tv_isp
        stz tv_top
        lda p0
        sta tv_t
        lda p0+2
        sta tv_u
        stz tv_nest
        stz tv_mode
        stz tv_i                ; (no Ls)
        stz tv_j
        jsr tv_push
@l:     lda tv_isp
        cmp #TV_ITEND
        bne @pop
        rts
@pop:   jsr tv_ipop
        jsr tv_one
        bra @l

; Push an item: the code object tv_t/tv_u, nest tv_nest, mode tv_mode;
; tv_i parameters' Ls from tv_n, tv_j frees' from tv_k (offsets). Items
; grow down, never into the area in use.
tv_push:
        lda tv_i
        clc
        adc tv_j
        asl a
        adc #IT_LS
        sta tv_r0
        lda tv_isp
        sec
        sbc tv_r0
        bcc @fit
        cmp tv_top
        bcs @ok
@fit:   jsr tv_rj
        .byte 2                 ; (the items don't fit)
@ok:    sta tv_isp
        tax
        lda tv_t
        sta a:IT_ADDR,x
        lda tv_u
        sta a:IT_ADDR+2,x
        lda tv_nest
        sta a:IT_NEST,x
        lda tv_mode
        sta a:IT_MODE,x
        lda tv_i
        sta a:IT_NP,x
        lda tv_j
        sta a:IT_NF,x
        txa
        clc
        adc #IT_LS
        tay
        ldx tv_n
        lda tv_i
        jsr tv_cpw
        ldx tv_k
        lda tv_j
        jmp tv_cpw

; Copy A words from X to Y (bank 4); Y left past them.
tv_cpw: cmp #$0000
        beq @x
        sta tv_u
@l:     lda a:0,x
        sta a:0,y
        inx
        inx
        iny
        iny
        dec tv_u
        bne @l
@x:     rts

; Pop the newest item: p0, tv_nest, tv_mode, its Ls into tv_ent, tv_entf.
tv_ipop:
        ldx tv_isp
        lda a:IT_ADDR,x
        sta p0
        lda a:IT_ADDR+2,x
        sta p0+2
        lda a:IT_NEST,x
        sta tv_nest
        lda a:IT_MODE,x
        sta tv_mode
        lda a:IT_NF,x
        sta tv_j
        lda a:IT_NP,x
        sta tv_i
        txa
        clc
        adc #IT_LS
        tax
        ldy #tv_ent
        lda tv_i
        jsr tv_cpw
        ldy #tv_entf
        lda tv_j
        jsr tv_cpw
        stx tv_isp              ; (past it)
        rts

; One code object (p0): its header, its flow, then its children pushed.
tv_one:
        lda p0
        sta tv_code
        lda p0+2
        sta tv_code+2
        stz tv_at
        lda tv_nest
        cmp #LN_UNITS           ; (the compiler's own bound: 52 nested)
        bcc @n
        jsr tv_rj
        .byte 3                 ; (nested past the bound)
@n:     jsr tv_hdr
        lda tv_mode
        bne @f
        lda tv_na               ; a module's: no parameters, frees or yield
        ora tv_ko
        ora tv_nf
        bne @nm
        lda tv_fl
        and #CF_GEN+CF_VARARGS+CF_VARKW
        beq @f
@nm:    jsr tv_rj
        .byte 4
@f:     jsr tv_pre
        jsr tv_flow
        jmp tv_kids

; ---- the header (tsverify.rs Verifier::header) ----------------------

; A byte of the code object, at Y.
tv_b:   lda [p0],y
        and #$00FF
        rts

tv_hdr:
        ldy #0
        jsr tv_b
        cmp #TY_CODE
        bne @r5a
        ldy #2
        lda [p0],y
        sta tv_size
        cmp #CO_CONSTS
        bcs @h1
@r5a:   jsr tv_rj
        .byte 5
@h1:
        ldy #CO_NARGS
        jsr tv_b
        sta tv_na
        iny
        jsr tv_b
        sta tv_nl
        iny
        jsr tv_b
        sta tv_stk
        clc
        adc #2
        sta tv_ncel
        lda tv_stk              ; (CO_SPARE's cells are the VM's own:
        sec                     ; #69.1)
        sbc #CO_SPARE
        bcs @lim
        jsr tv_rj
        .byte 18
@lim:   sta tv_lim
        ldy #CO_NCONSTS
        lda [p0],y
        sta tv_nk
        ldy #CO_BC
        lda [p0],y
        sta tv_bc
        ldy #CO_KWONLY
        jsr tv_b
        sta tv_ko
        iny
        jsr tv_b
        sta tv_fl
        iny
        jsr tv_b
        sta tv_nc
        iny
        jsr tv_b
        sta tv_nf
        clc
        adc tv_nl
        sta tv_nsl
        iny
        jsr tv_b
        sta tv_nq
        iny
        jsr tv_b
        sta tv_po
        ldy #CO_BCLEN
        lda [p0],y
        sta tv_len
        ldy #CO_LINES
        lda [p0],y
        sta tv_lines
        ldy #CO_EXTAB
        lda [p0],y
        sta tv_ext
        ldy #CO_GSL
        lda [p0],y
        sta tv_gsl
        lda tv_fl               ; parameters <= locals
        and #CF_VARARGS
        sta tv_t
        lda tv_fl
        lsr a
        and #1
        clc
        adc tv_t
        adc tv_na
        adc tv_ko
        cmp tv_nl
        beq @p1
        bcs @r6a
@p1:    lda tv_na               ; posonly <= nargs
        cmp tv_po
        bcc @r6a
        lda tv_nl               ; cells <= locals
        cmp tv_nc
        bcc @r6a
        lda tv_fl
        and #CF_DRIVER
        beq @h2
@r6a:   jsr tv_rj
        .byte 6
@h2:
        lda tv_nk               ; the tables, in order, inside it
        cmp #$4000
        bcs @r7
        asl a
        asl a
        adc #CO_CONSTS
        sta tv_nmat
        lda tv_nl
        clc
        adc tv_nq
        asl a
        adc tv_nmat
        bcs @r7
        sta tv_frat
        lda tv_nf
        asl a
        asl a
        adc tv_frat
        bcs @r7
        sta tv_ceat
        lda tv_nc
        asl a
        adc tv_ceat
        bcs @r7
        cmp tv_bc
        beq @t1
        bcs @r7
@t1:    lda tv_bc
        clc
        adc tv_len
        bcs @r7
        cmp tv_size
        beq @t2
        bcs @r7
@t2:    cmp tv_lines            ; bc end <= lines <= extab <= gsl <= size
        beq @t3
        bcs @r7
@t3:    lda tv_lines
        cmp tv_ext
        beq @t4
        bcs @r7
@t4:    lda tv_ext
        cmp tv_gsl
        beq @t5
        bcs @r7
@t5:    lda tv_gsl
        cmp tv_size
        beq @lines
        bcc @lines
@r7:    jsr tv_rj
        .byte 7
@lines: ldy tv_lines            ; the line table: entries, a first line,
        lda [p0],y              ; then (step u8, line s8) each
        sta tv_n
        cmp #$4000
        bcs @r8
        asl a
        adc tv_lines
        bcs @r8
        adc #4
        bcs @r8
        cmp tv_ext
        beq @ln
        bcs @r8
@ln:    stz tv_t                ; the steps add up inside the bytecode
        lda tv_lines
        clc
        adc #4
        tay
@lnl:   lda tv_n
        beq @ext
        jsr tv_b
        clc
        adc tv_t
        sta tv_t
        cmp tv_len
        beq @lnn
        bcs @r8
@lnn:   iny
        iny
        dec tv_n
        bra @lnl
@r8:    jsr tv_rj
        .byte 8
@ext:   ldy tv_ext              ; the exception table: entries, 10 bytes each
        lda [p0],y
        sta tv_xn
        cmp #$1999
        bcs @r9
        asl a                   ; (x 10)
        sta tv_t
        asl a
        asl a
        adc tv_t
        adc tv_ext
        bcs @r9
        adc #2
        bcs @r9
        cmp tv_gsl
        beq @gs
        bcc @gs
@r9:    jsr tv_rj
        .byte 9
@gs:    lda tv_gsl              ; the global sites: every whole GS_SIZE from
        sta tv_t                ; CO_GSL (modules.s's epoch walk)
@gsl:   lda tv_t
        clc
        adc #GS_SIZE
        bcs @name
        cmp tv_size
        beq @gs1
        bcs @name
@gs1:   lda tv_t
        clc
        adc #GS_NAME
        tay
        lda [p0],y
        cmp nm_count
        bcs @r10
        lda tv_fresh
        beq @gs2
        ldy tv_t
        lda [p0],y              ; (GS_EPOCH)
        bne @r10
@gs2:   lda tv_t
        clc
        adc #GS_SIZE
        sta tv_t
        bra @gsl
@r10:   jsr tv_rj
        .byte 10
@name:  ldy #CO_NAME            ; the code's name: 0 or a name
        lda [p0],y
        iny
        iny
        ora [p0],y
        beq @nms
        lda [p0],y
        bne @r11
        dey
        dey
        lda [p0],y
        jsr tv_isname
        bcs @r11
@nms:   stz tv_i                ; its locals' and qualname's names
        lda tv_nl
        clc
        adc tv_nq
        sta tv_n
@nml:   lda tv_i
        cmp tv_n
        bcs @frees
        asl a
        adc tv_nmat
        tay
        lda [p0],y
        cmp #NAME_DOT0          ; (.0: a comprehension's iterator, a
        bne @nm1                ; parameter)
        lda tv_i
        cmp tv_na
        bcc @nm2
        lda #NAME_DOT0
@nm1:   and #$7FFF
        cmp nm_count
        bcs @r11
@nm2:   inc tv_i
        bra @nml
@r11:   jsr tv_rj
        .byte 11
@frees: stz tv_i                ; its frees' names
@frl:   lda tv_i
        cmp tv_nf
        bcs @kt
        asl a
        asl a
        adc tv_frat
        tay
        lda [p0],y
        and #$3FFF
        cmp nm_count
        bcs @r11
        inc tv_i
        bra @frl
@kt:    jmp tv_consts

; A = a cell's low word, its high word 0: carry clear if it's a name cell
; (4n + 2) of a name there is.
tv_isname:
        tax
        and #3
        cmp #2
        bne @no
        txa
        lsr a
        lsr a
        cmp nm_count
        rts
@no:    sec
        rts

; The constants: each one classified into the table (after the pc table),
; and a code constant's Ls given room.
tv_consts:
        lda tv_len
        cmp #$6000
        bcs @fit
        inc a
        asl a
        sta tv_kt
        lda tv_nk
        cmp #$1000
        bcs @fit
        asl a
        asl a
        asl a
        adc tv_kt
        bcs @fit
        sta tv_top
        cmp tv_isp
        bcc @go
@fit:   jsr tv_rj
        .byte 12                ; (doesn't fit)
@go:    stz tv_i
@l:     lda tv_i
        cmp tv_nk
        bcc @one
        rts
@one:   asl a
        asl a
        asl a
        adc tv_kt
        tax
        stz a:0,x
        stz a:2,x
        stz a:4,x
        stz a:6,x
        lda tv_i
        asl a
        asl a
        adc #CO_CONSTS
        tay
        lda [p0],y
        sta p2
        iny
        iny
        lda [p0],y
        sta p2+2
        lda p2                  ; an int
        lsr a
        bcs @next
        lda p2
        and #3
        bne @imm
        lda p2+2
        cmp #HEAP_BANK
        bcc @imm
        lda [p2]                ; an object
        and #$00FF
        cmp #TY_STR
        bne @o1
        lda #KC_STR
        sta a:KT_KIND,x
        bra @next
@o1:    cmp #TY_TUPLE
        bne @o2
        jsr tv_ktup
        bra @next
@o2:    cmp #TY_CODE
        bne @r13
        jsr tv_kcode
        bra @next
@imm:   lda p2+2
        bne @r13
        lda p2
        bne @i1
        lda #KC_ZERO
        sta a:KT_KIND,x
        bra @next
@i1:    jsr tv_immok
        bcs @r13
@next:  inc tv_i
        jmp @l
@r13:   jsr tv_rj
        .byte 13

; A = an immediate below $10000 (not 0): carry clear if a constant may be
; it: None, False, True, NotImplemented, an exception class, or a
; builtin a program can spell or the compiler loads (#53).
tv_immok:
        cmp #C_NONE
        beq @y
        cmp #C_FALSE
        beq @y
        cmp #C_TRUE
        beq @y
        cmp #C_NOTIMPL
        beq @y
        bit #3
        bne @n
        cmp #C_EXC
        bcc @b
        cmp #C_EXC+4*EX_N
        bcc @y
@b:     cmp #C_BUILTIN
        bcc @n
        cmp #C_BUILTIN+4*BI_N
        bcs @n
        sec
        sbc #C_BUILTIN
        lsr a
        lsr a
        cmp #BI_MKCLASS
        beq @y
        cmp #BI_IMP
        beq @y
        cmp #BI_IMPSTAR
        beq @y
        phx                     ; bi_names: its text's first character
        tay
        ldx #$0000
@w:     cpy #$0000
        beq @at
        lda f:bi_names,x
        and #$00FF
        sec                     ; (+1 for the length byte)
        adc #$0000
        sta tv_u
        txa
        clc
        adc tv_u
        tax
        dey
        bra @w
@at:    lda f:bi_names+1,x
        plx
        and #$00FF
        cmp #'<'
        beq @n
@y:     clc
        rts
@n:     sec
        rts

; The tuple at p2, constant tv_i (X its table entry): its length, and
; whether its items are all names (KC_KWN; none: so) or all small ints.
tv_ktup:
        ldy #4
        lda [p2],y
        sta a:KT_N,x
        sta tv_n
        lda #KC_KWN
        sta tv_t                ; (KC_KWN until an item isn't a name)
        lda #KF_INTS
        sta tv_u
        lda p2                  ; (p2 at the items)
        clc
        adc #8
        sta p2
        bcc @l
        inc p2+2
@l:     lda tv_n
        beq @x
        lda [p2]
        lsr a
        bcs @int
        stz tv_u
        bra @nm
@int:   lda #KC_TUP
        sta tv_t
        bra @nx
@nm:    ldy #2
        lda [p2],y
        bne @not
        lda [p2]
        phx
        jsr tv_isname
        plx
        bcc @nx
@not:   lda #KC_TUP
        sta tv_t
@nx:    lda p2
        clc
        adc #4
        sta p2
        bcc @n2
        inc p2+2
@n2:    dec tv_n
        bra @l
@x:     lda tv_t
        M8
        sta a:KT_KIND,x
        lda tv_u
        sta a:KT_FL,x
        M16
        rts

; The code object at p2, constant tv_i (X its entry): its nargs and
; nfree, its free table's place, and room for its Ls.
tv_kcode:
        lda #KC_CODE
        sta a:KT_KIND,x
        ldy #CO_NARGS
        lda [p2],y
        and #$00FF
        sta tv_t
        ldy #CO_NFREE
        lda [p2],y
        and #$00FF
        sta tv_u
        xba
        ora tv_t
        sta a:KT_N,x
        ldy #CO_NCONSTS         ; free_at = CO_CONSTS + 4 nconsts + 2 nlocals
        lda [p2],y              ; + 2 nqual (16 bits: a bad one is the
        asl a                   ; child's own reject)
        asl a
        clc
        adc #CO_CONSTS
        sta tv_n
        ldy #CO_NLOCALS
        lda [p2],y
        and #$00FF
        sta tv_k
        ldy #CO_NQUAL
        lda [p2],y
        and #$00FF
        clc
        adc tv_k
        asl a
        adc tv_n
        sta a:KT_FRAT,x
        lda tv_top
        sta a:KT_LS,x
        lda tv_t
        clc
        adc tv_u
        asl a
        adc tv_top
        bcs @fit
        sta tv_top
        cmp tv_isp
        bcs @fit
        rts
@fit:   jsr tv_rj
        .byte 12

; ---- the pre-pass: instructions, the exception table, heads ----------

tv_pre:
        lda tv_len
        bne @c
        jsr tv_rj
        .byte 14                ; (no bytecode)
@c:     ldx #TV_PCT             ; the pc table, cleared
@z:     stz a:0,x
        inx
        inx
        cpx tv_kt
        bcc @z
        stz tv_t                ; every instruction's start
@s:     lda tv_t
        cmp tv_len
        bcs @se
        clc
        adc tv_bc
        tay
        jsr tv_b
        cmp #OP_COUNT
        bcs @r15
        cmp #OP_PYDONE
        beq @r15
        cmp #OP_FRAME_IN
        beq @r15
        cmp #OP_FRAME_OUT
        beq @r15
        tax
        lda tv_t
        asl a
        tay
        lda #1
        sta a:TV_PCT,y
        lda f:op_len,x
        and #$00FF
        clc
        adc tv_t
        sta tv_t
        bra @s
@r15:   jsr tv_rj
        .byte 15
@se:    bne @r15                ; (one runs past the end)
        lda #2                  ; heads: pc 0,
        sta a:TV_PCT
        stz tv_i                ; each handler
@x:     lda tv_i
        cmp tv_xn
        bcs @tg
        jsr tv_xy
        lda [p0],y              ; s <= e <= len; s, e (< len) instructions
        sta tv_t
        iny
        iny
        cmp [p0],y
        beq @x1
        bcs @r16
@x1:    lda [p0],y
        sta tv_u
        cmp tv_len
        beq @x2
        bcs @r16
        jsr tv_isins
        bcs @r16
@x2:    lda tv_t
        jsr tv_isins
        bcs @r16
        iny
        iny
        lda [p0],y
        jsr tv_isins
        bcs @r16
        cmp tv_u                ; (at or after its range's end: a transfer
        bcc @r16                ; back polls, #79)
        jsr tv_head
        inc tv_i
        bra @x
@r16:   jsr tv_rj
        .byte 16
@tg:    stz tv_t                ; each target that is an instruction, and
        stz tv_nst              ; each finally site with a stub
@g:     lda tv_t
        cmp tv_len
        bcc @g1
        jmp tv_alloc
@g1:    clc
        adc tv_bc
        tay
        jsr tv_b
        sta tv_op
        iny
        cmp #OP_JUMP
        bcc @gn
        cmp #OP_JUMP_IF_TRUE_OR_POP+1
        bcc @gt
        cmp #OP_FOR_ITER
        beq @gt
        cmp #OP_JUMP_BACKWARD
        beq @gt
        cmp #OP_SEND
        beq @gt
        cmp #OP_FINALLY
        bne @gn
        jsr tv_b                ; (fw 2, 3: a stub)
        cmp #FW_RETURN
        bcc @gn
        cmp #FW_JUMP+1
        bcs @gn
        iny
        lda tv_nst
        cmp #TV_NSTUB*4
        bcc @g2
        jsr tv_rj
        .byte 17                ; (too many finally sites)
@g2:    tax
        lda tv_t
        sta tv_stubs,x
        lda [p0],y
        sta tv_stubs+2,x
        inx
        inx
        inx
        inx
        stx tv_nst
@gt:    lda [p0],y
        jsr tv_isins
        bcs @gn
        jsr tv_head
@gn:    ldx tv_op
        lda f:op_len,x
        and #$00FF
        clc
        adc tv_t
        sta tv_t
        bra @g

; Y at exception table entry tv_i's start.
tv_xy:  lda tv_i
        asl a
        sta tv_n
        asl a
        asl a
        adc tv_n
        adc tv_ext
        inc a
        inc a
        tay
        rts

; A = a pc: carry clear if an instruction starts there (A kept).
tv_isins:
        cmp tv_len
        bcs @x
        phx
        pha
        asl a
        tax
        lda a:TV_PCT,x
        cmp #1                  ; (carry set if 0... reversed below)
        pla
        plx
        bcs @y
        sec
        rts
@y:     clc
@x:     rts

; A = an instruction's pc: a block head there.
tv_head:
        asl a
        tax
        lda #2
        sta a:TV_PCT,x
        rts

; Records for the heads, the state walked, and the worklist.
tv_alloc:
        lda tv_ncel             ; a record: 4 + 4 cells + 2 locals
        asl a
        asl a
        adc #RC_CELLS
        sta tv_loc
        lda tv_nsl
        asl a
        adc tv_loc
        sta tv_rs
        lda tv_top
        sta tv_cur
        clc
        adc tv_rs
        sta tv_top
        stz tv_n                ; heads
        ldx #TV_PCT
@l:     cpx tv_kt
        bcs @w
        lda a:0,x
        cmp #2
        bne @n
        lda tv_top
        sta a:0,x
        tay
        lda #$0000
        sta a:RC_FL,y
        tya
        clc
        adc tv_rs
        bcs @fit
        sta tv_top
        cmp tv_isp
        bcs @fit
        inc tv_n
@n:     inx
        inx
        bra @l
@w:     lda tv_top
        sta tv_wl
        lda tv_n
        asl a
        adc tv_top
        bcs @fit
        sta tv_top
        cmp tv_isp
        bcs @fit
        rts
@fit:   jsr tv_rj
        .byte 12

; ---- the flow --------------------------------------------------------

tv_flow:
        lda tv_cur              ; the entry state, walked from pc 0's record
        clc
        adc tv_loc
        tax
        ldy tv_nsl              ; every slot a value,
        beq @e1
@z:     stz a:0,x
        inx
        inx
        dey
        bne @z
@e1:    lda tv_mode             ; the parameters as the calls fix them,
        cmp #1
        bne @cl
        lda tv_cur
        clc
        adc tv_loc
        tay
        ldx #tv_ent
        lda tv_na
        jsr tv_cpw
@cl:    stz tv_i                ; the cell table's slots cells,
@c:     lda tv_i
        cmp tv_nc
        bcs @fr
        asl a
        adc tv_ceat
        tay
        lda [p0],y
        cmp tv_nl
        bcs @c1
        jsr tv_locx
        lda #L_CELL
        sta a:0,x
@c1:    inc tv_i
        bra @c
@fr:    lda tv_nl               ; the frees as the frames that made it
        jsr tv_locx             ; had them
        txy
        ldx #tv_entf
        lda tv_nf
        jsr tv_cpw
        stz tv_wn               ; (an empty worklist)
        stz tv_dep
        lda #0
        jsr tv_edge
@wl:    lda tv_wn               ; then each head on the worklist
        bne @pop
        rts
@pop:   dec a
        dec a
        sta tv_wn
        clc
        adc tv_wl
        tax
        lda a:0,x
        pha
        asl a
        tax
        lda a:TV_PCT,x
        tax                     ; (its record: off the list, into cur)
        lda a:RC_FL,x
        and #$FFFD
        sta a:RC_FL,x
        lda a:RC_DEP,x
        sta tv_dep
        ldy tv_cur
        lda tv_rs
        dec a
        mvn TV_W, TV_W
        pla
        jsr tv_walk
        bra @wl

; X = local slot A's word in cur (A, Y kept).
tv_locx:
        pha
        asl a
        clc
        adc tv_cur
        adc tv_loc
        tax
        pla
        rts

; Walk a block from pc A with the state in cur.
tv_walk:
@ins:   sta tv_at
        clc
        adc tv_bc
        tay
        jsr tv_b
        sta tv_op
        tax
        lda f:op_len,x
        and #$00FF
        clc
        adc tv_at
        sta tv_nxt
        lda tv_dep
        sta tv_low
        sta tv_bef
        lda #1
        sta tv_falls
        lda tv_op
        asl a
        tax
        jsr (tv_ops,x)
        lda tv_bef              ; its highest (before + its peak, or after)
        ldx tv_op               ; no deeper than CO_STACK - CO_SPARE
        cpx #OP_BEFORE_WITH
        bne @p1
        clc
        adc #3
@p1:    cpx #OP_WITH_EXIT
        bne @p2
        clc
        adc #5
@p2:    cmp tv_dep
        bcs @p3
        lda tv_dep
@p3:    cmp tv_lim
        beq @d
        bcc @d
        jsr tv_rj
        .byte 18
@d:     ldx tv_op               ; a raise from it: to each handler around
        lda f:tv_rf,x
        lsr a
        bcc @f
        lda tv_at
        ldx tv_low
        jsr tv_raise
@f:     lda tv_falls
        beq @x
        lda tv_nxt
        cmp tv_len
        bcc @f1
        jsr tv_rj
        .byte 19                ; (falls off the end)
@f1:    asl a
        tax
        lda a:TV_PCT,x
        cmp #2
        bcs @hd
        lda tv_nxt
        jmp @ins
@hd:    lda tv_nxt
        jmp tv_edge
@x:     rts

; Per opcode: bit 0, it may raise where it is; bit 1, it's a jump that
; polls Ctrl-C where it lands (tv_jedge's). MAKE_CELLS raises in its own
; handler (its locals before and after).
tv_rf:  .byte 0, 1, 1, 1, 0, 0, 0, 0, 0, 1       ; LOAD_CONST .. BINARY
        .byte 1, 1, 1, 0, 1, 1, 1, 1, 0, 1       ; NEG .. PRINT_EXPR
        .byte 1, 1, 1, 1, 1, 1, 1, 1, 1, 1       ; MAKE_FUNCTION .. DELETE_FAST
        .byte 1, 0, 1, 1, 1, 1, 1, 1, 1, 1       ; UNPACK_SEQUENCE .. LOAD_ATTR
        .byte 1, 1, 1, 1, 1, 1, 1, 1, 1, 1       ; LOAD_METHOD .. CALL_EX
        .byte 1, 1, 1, 1, 1, 0, 1, 1, 1, 1       ; STAR_EXTEND .. SEND
        .byte 1, 1, 0, 0, 1, 0, 1, 0, 1, 1       ; RAISE .. FRAME_OUT
        .byte 1, 1, 1, 1, 1, 1, 0, 1, 1, 1       ; LOAD_NAME .. BUILD_STRING
        .byte 0                                  ; JUMP_BACKWARD
        .assert * - tv_rf = OP_COUNT, "an opcode without its raise flag"

; ---- the edges -------------------------------------------------------

; The state in cur (tv_dep cells) into the head at pc A: the first one
; there, or joined with it. Changed: back on the worklist.
tv_edge:
        sta tv_et
        asl a
        tax
        lda a:TV_PCT,x
        sta tv_hd
        tax
        lda a:RC_FL,x
        lsr a
        bcs @join
        lda tv_dep              ; the first: a copy
        ldy tv_cur
        sta a:RC_DEP,y
        txy
        ldx tv_cur
        lda tv_rs
        dec a
        mvn TV_W, TV_W
        ldx tv_hd
        lda #3
        sta a:RC_FL,x
        bra tv_wpush
@join:  lda a:RC_DEP,x
        cmp tv_dep
        beq @j
        jsr tv_rj
        .byte 20                ; (a join of two depths)
@j:     stz tv_chg
        stz tv_i
@cl:    lda tv_i
        cmp tv_dep
        bcs @ll
        asl a
        asl a
        adc #RC_CELLS
        pha
        adc tv_hd
        tax
        pla
        clc
        adc tv_cur
        tay
        jsr tv_jcell
        inc tv_i
        bra @cl
@ll:    lda tv_hd               ; the locals: equal, or a value
        clc
        adc tv_loc
        tax
        lda tv_cur
        clc
        adc tv_loc
        tay
        lda tv_nsl
        sta tv_i
        beq @ch
@l2:    lda a:0,x
        cmp a:0,y
        beq @l3
        cmp #L_VAL
        beq @l3
        stz a:0,x
        inc tv_chg
@l3:    inx
        inx
        iny
        iny
        dec tv_i
        bne @l2
@ch:    lda tv_chg
        beq @x
        ldx tv_hd
        lda a:RC_FL,x
        bit #2
        bne @x
        ora #2
        sta a:RC_FL,x
        bra tv_wpush
@x:     rts
; Head tv_et onto the worklist.
tv_wpush:
        lda tv_wn
        clc
        adc tv_wl
        tax
        lda tv_et
        sta a:0,x
        inc tv_wn
        inc tv_wn
        rts

; The join of the cells at X (the head's, written) and Y (cur's).
tv_jcell:
        lda a:0,x
        cmp a:0,y
        bne @d
        lda a:2,x
        cmp a:2,y
        bne @d
        rts
@d:     lda a:0,x               ; a function lost in a join escapes
        and #$00FF
        cmp #K_FN
        bne @e1
        lda a:2,x
        jsr tv_esc
@e1:    lda a:0,y
        and #$00FF
        cmp #K_FN
        bne @e2
        lda a:2,y
        jsr tv_esc
@e2:    lda a:0,x
        and #$00FF
        sta tv_t
        lda a:0,y
        and #$00FF
        sta tv_u
        cmp tv_t
        bne @k1
        cmp #K_RECW             ; two records' Ws: their union
        bne @k1
        lda a:0,x
        ora a:0,y
        sta tv_r0
        lda a:2,x
        ora a:2,y
        sta tv_r1
        bra @put
@k1:    lda tv_t                ; tuples
        jsr tv_istup
        bcs @k2
        lda tv_u
        jsr tv_istup
        bcs @k2
        lda #K_TUP
        bra @put0
@k2:    lda tv_t                ; None or an exception
        jsr tv_isexc
        bcs @k3
        lda tv_u
        jsr tv_isexc
        bcs @k3
        lda #K_PREV
        bra @put0
@k3:    lda tv_t                ; objects
        jsr tv_isobj
        bcs @r21
        lda tv_u
        jsr tv_isobj
        bcs @r21
        lda #K_VAL
@put0:  sta tv_r0
        stz tv_r1
@put:   lda tv_r0
        cmp a:0,x
        bne @w
        lda tv_r1
        cmp a:2,x
        beq @x
@w:     lda tv_r0
        sta a:0,x
        lda tv_r1
        sta a:2,x
        inc tv_chg
@x:     rts
@r21:   jsr tv_rj
        .byte 21                ; (a join that can't be)

; A = a kind: carry clear if a tuple's, None-or-an-exception's, an
; object's (not a protocol cell: K::object).
tv_istup:
        cmp #K_KWN
        beq tv_yes
        cmp #K_TUP
        beq tv_yes
tv_no:  sec
        rts
tv_isexc:
        cmp #K_EXC
        bcc tv_no
        cmp #K_RECP+1
        rts
tv_isobj:
        cmp #K_PREV
        bcc tv_yes
        cmp #K_METH
        beq tv_yes
        cmp #K_FN
        beq tv_yes
        bra tv_no
tv_yes: clc
        rts

; Code constant A escapes (its parameters any). X, Y kept.
tv_esc: phx
        asl a
        asl a
        asl a
        adc tv_kt
        tax
        lda a:KT_KIND,x
        ora #KF_ESC<<8
        sta a:KT_KIND,x
        plx
        rts

; A raise at pc A, the stack cut no lower than X: to each handler whose
; range holds it, with cur's cells under its depth and the exception.
tv_raise:
        sta tv_ra
        stx tv_rl
        stz tv_ri
@l:     lda tv_ri
        cmp tv_xn
        bcc @e
        rts
@e:     sta tv_i
        jsr tv_xy
        lda tv_ra
        cmp [p0],y              ; start <= pc < end
        bcc @n
        iny
        iny
        cmp [p0],y
        bcs @n
        iny
        iny
        lda [p0],y
        sta tv_et
        iny
        iny
        jsr tv_b                ; its depth
        cmp tv_rl
        beq @d
        bcc @d
        jsr tv_rj
        .byte 22                ; (under the handler's depth)
@d:     cmp tv_ncel
        bcc @d1
        jsr tv_rj
        .byte 22
@d1:    tay                     ; cur's cell there: the exception, for
        asl a                   ; the edge
        asl a
        adc #RC_CELLS
        adc tv_cur
        tax
        lda a:0,x
        pha
        lda a:2,x
        pha
        lda #K_EXC
        sta a:0,x
        stz a:2,x
        lda tv_dep
        pha
        iny
        sty tv_dep
        phx
        lda tv_et
        jsr tv_edge
        plx
        pla
        sta tv_dep
        pla
        sta a:2,x
        pla
        sta a:0,x
@n:     inc tv_ri
        bra @l

; A jump's edge to pc A: going back, a Ctrl-C polled where it lands
; (op_jump) is a raise there, in its tries, with this state; then the edge.
tv_jedge:
        jsr tv_tgt
        sta tv_jt
        cmp tv_at               ; (a jump back polls where it lands, U10a-0b;
        beq @r                  ; a forward one never does)
        bcs @e
@r:     ldx tv_dep
        jsr tv_raise
@e:     lda tv_jt
        jmp tv_edge

; A = a target: an instruction (A kept), or a reject.
tv_tgt: jsr tv_isins
        bcs @r
        rts
@r:     jsr tv_rj
        .byte 23

; ---- the stack -------------------------------------------------------

; Pop a cell: A its first word (the kind's), tv_c1 its second.
tv_pop: lda tv_dep
        bne @p
        jsr tv_rj
        .byte 24                ; (the stack underflows)
@p:     dec a
        sta tv_dep
        cmp tv_low
        bcs @c
        sta tv_low
@c:     asl a
        asl a
        adc #RC_CELLS
        adc tv_cur
        tax
        lda a:2,x
        sta tv_c1
        lda a:0,x
        rts

; Pop a value: an object, which escapes if it's a function.
tv_popv:
        jsr tv_pop
tv_objc:                        ; (A, tv_c1: a cell taken as a value)
        pha
        and #$00FF
        cmp #K_FN
        bne @o
        lda tv_c1
        jsr tv_esc
        bra @y
@o:     jsr tv_isobj
        bcs @r
@y:     pla
        rts
@r:     jsr tv_rj
        .byte 25                ; (a protocol cell taken as a value)

; Pop tv_popv A times.
tv_popvn:
        sta tv_n
@l:     lda tv_n
        beq @x
        jsr tv_popv
        dec tv_n
        bra @l
@x:     rts

; Pop a cell whose kind (its low byte) must be A.
tv_need:
        sta tv_t
        jsr tv_pop
        pha
        and #$00FF
        cmp tv_t
        bne tv_r26
        pla
        rts
tv_r26: jsr tv_rj
        .byte 26                ; (a kind where another must be)

; The cell A down from the top: A its first word, tv_c1 its second.
tv_peek:
        sta tv_t
        lda tv_dep
        sec
        sbc tv_t
        beq @r
        bcc @r
        dec a
        asl a
        asl a
        adc #RC_CELLS
        adc tv_cur
        tax
        lda a:2,x
        sta tv_c1
        lda a:0,x
        rts
@r:     jsr tv_rj
        .byte 24

; The cell A down must be of kind Y (its low byte).
tv_needp:
        sty tv_u
        jsr tv_peek
        and #$00FF
        cmp tv_u
        bne tv_r26
        rts

; Push the cell A, Y (its words).
tv_push2:
        pha
        lda tv_dep
        cmp tv_ncel
        bcc @p
        jsr tv_rj
        .byte 18                ; (past CO_STACK)
@p:     asl a
        asl a
        adc #RC_CELLS
        adc tv_cur
        tax
        tya
        sta a:2,x
        pla
        sta a:0,x
        inc tv_dep
        rts
; Push a kind A (its second word 0).
tv_pushk:
        ldy #0
        bra tv_push2
tv_pushv:
        lda #K_VAL
        bra tv_pushk

; The operands: a byte, a word.
tv_a8:  lda tv_at
        sec
        adc tv_bc
        tay
        jmp tv_b
tv_a16: lda tv_at
        sec
        adc tv_bc
        tay
        lda [p0],y
        rts

; A = a name operand: under nm_count, or a reject.
tv_nm:  cmp nm_count
        bcs @r
        rts
@r:     jsr tv_rj
        .byte 27

; A local slot operand (a16): under nlocals; A = it, X = its word in cur.
tv_fast:
        jsr tv_a16
        cmp tv_nl
        bcs @r
        jmp tv_locx
@r:     jsr tv_rj
        .byte 28

; A class body's names: local 0, its namespace, a dict (#52).
tv_ns:  lda tv_nsl
        beq @r
        lda #0
        jsr tv_locx
        lda a:0,x
        cmp #L_DICT
        bne @r
        rts
@r:     jsr tv_rj
        .byte 29

; Constant A's table entry: X. A constant index past them: a reject.
tv_kx:  cmp tv_nk
        bcs @r
        asl a
        asl a
        asl a
        adc tv_kt
        tax
        rts
@r:     jsr tv_rj
        .byte 30

; ---- the opcodes -----------------------------------------------------

tv_ops: .word tv_lconst, tv_glob, tv_glob, tv_lfast, tv_sfast
        .word tv_popv, tv_dup, tv_rot2, tv_rot3, tv_binary
        .word tv_un, tv_un, tv_un, tv_jump, tv_pjif
        .word tv_jifop, tv_jifop, tv_call, tv_ret, tv_popv
        .word tv_mkfn, tv_giter, tv_fiter, tv_blist, tv_btup
        .word tv_bin2, tv_pop3, tv_dglob, tv_pop2, tv_dfast
        .word tv_unpack, tv_dup2, tv_bslice, tv_unpackex, tv_bmap
        .word tv_bset, tv_lapp, tv_sadd, tv_madd, tv_lattr
        .word tv_lmeth, tv_callkw, tv_callm, tv_callm, tv_sattr
        .word tv_dattr, tv_un, tv_l2t, tv_setk, tv_callex
        .word tv_starx, tv_dmerge, tv_deref, tv_deref, tv_deref
        .word tv_mkcell, tv_never, tv_yield, tv_genret, tv_send
        .word tv_raise1, tv_reraise, tv_pushexc, tv_popexc, tv_bin2
        .word tv_fin, tv_endfin, tv_popfin, tv_never, tv_never
        .word tv_name, tv_name, tv_name, tv_lcder, tv_bwith
        .word tv_wexit, tv_nop, tv_conv, tv_format, tv_bstr
        .word tv_jumpb
        .assert * - tv_ops = OP_COUNT*2, "an opcode without its rule"

tv_never:
        jsr tv_rj
        .byte 15
tv_nop: rts

tv_lconst:
        jsr tv_a16
        jsr tv_kx
        lda a:KT_KIND,x
        and #$00FF
        asl a
        tay
        lda a:KT_N,x
        pha
        tyx
        jmp (@k,x)
@k:     .word @val, @str, @kwn, @tup, @zero, @code
@val:   pla
        jmp tv_pushv
@str:   pla
        lda #K_STR
        jmp tv_pushk
@kwn:   ply
        lda #K_KWN
        jmp tv_push2
@tup:   ply
        lda #K_TUP+$100
        jmp tv_push2
@zero:  pla
        lda #K_ZERO
        jmp tv_pushk
@code:  pla                     ; (a value: exec and <mkclass> check it)
        jsr tv_a16
        jsr tv_kx
        lda a:KT_KIND,x
        ora #KF_LOAD<<8
        sta a:KT_KIND,x
        jmp tv_pushv

; LOAD_GLOBAL, STORE_GLOBAL: the operand one of the object's own global
; sites.
tv_glob:
        jsr tv_a16
        sec
        sbc tv_gsl
        bcc @r
        sta tv_t
        clc
        adc tv_gsl
        adc #GS_SIZE
        bcs @r
        cmp tv_size
        beq @m
        bcs @r
@m:     lda tv_t                ; (at - gsl) % 12 = 0: % 4, then the
        bit #3                  ; base-4 digits' sum % 3
        bne @r
        lsr a
        lsr a
        ldx #0
@d:     cmp #0
        beq @s
        pha
        and #3
        stx tv_u
        clc
        adc tv_u
        tax
        pla
        lsr a
        lsr a
        bra @d
@s:     txa
@m3:    cmp #3
        bcc @m0
        sbc #3
        bra @m3
@m0:    cmp #0
        bne @r
        lda tv_op
        cmp #OP_LOAD_GLOBAL
        bne @st
        jmp tv_pushv
@st:    jmp tv_popv
@r:     jsr tv_rj
        .byte 31

tv_dglob:
        jsr tv_a16
        jmp tv_nm

tv_lfast:
        jsr tv_fast
        lda a:0,x
        ldy #K_ITER
        cmp #L_ITER
        beq @p
        ldy #K_DICT
        cmp #L_DICT
        beq @p
        ldy #K_VAL              ; (a cell itself: a class body's
@p:     tya                     ; __classcell__)
        jmp tv_pushk

tv_sfast:
        jsr tv_fast
        phx
        jsr tv_popv
        plx
        stz a:0,x
        rts

tv_dfast:
        jsr tv_fast
        stz a:0,x
        asl a                   ; never .0's
        adc tv_nmat
        tay
        lda [p0],y
        cmp #NAME_DOT0
        bne @x
        jsr tv_rj
        .byte 32
@x:     rts

tv_dup: lda #0
        jsr tv_peek
        jsr tv_objk
        jmp tv_push2
; A, tv_c1 a cell that must be an object (no escape): Y = tv_c1.
tv_objk:
        pha
        and #$00FF
        jsr tv_isobj
        bcs @r
        pla
        ldy tv_c1
        rts
@r:     jsr tv_rj
        .byte 25

tv_dup2:
        lda #1
        jsr tv_peek
        jsr tv_objk
        jsr tv_push2
        lda #1
        jsr tv_peek
        jsr tv_objk
        jmp tv_push2

tv_rot2:
        jsr tv_pop
        jsr tv_objk
        phy
        pha
        jsr tv_pop
        jsr tv_objk
        sta tv_t
        sty tv_u
        pla
        ply
        jsr tv_push2
        lda tv_t
        ldy tv_u
        jmp tv_push2

tv_rot3:
        jsr tv_pop              ; c
        jsr tv_objk
        phy
        pha
        jsr tv_pop              ; b
        jsr tv_objk
        phy
        pha
        jsr tv_pop              ; a
        jsr tv_objk
        sta tv_t
        sty tv_u
        pla                     ; b
        ply
        sta tv_r0
        sty tv_r1
        pla                     ; c
        ply
        jsr tv_push2
        lda tv_t
        ldy tv_u
        jsr tv_push2
        lda tv_r0
        ldy tv_r1
        jmp tv_push2

tv_binary:
        jsr tv_a8
        tax
        and #31
        cmp #B_OR+1
        bcs @r
        txa
        and #$FF-31-B_INPLACE
        beq tv_bin2
@r:     jsr tv_rj
        .byte 33
tv_bin2:
        jsr tv_popv
tv_un:  jsr tv_popv
        jmp tv_pushv

tv_pop3:
        jsr tv_popv
tv_pop2:
        jsr tv_popv
        jmp tv_popv

; JUMP goes forward (it never polls), JUMP_BACKWARD back (#77).
tv_jump:
        stz tv_falls
        jsr tv_a16
        cmp tv_at
        beq @r
        bcc @r
        jmp tv_jedge
@r:     jsr tv_rj
        .byte 48
tv_jumpb:
        stz tv_falls
        jsr tv_a16
        cmp tv_at
        beq @j
        bcs @r
@j:     jmp tv_jedge
@r:     jsr tv_rj
        .byte 48

tv_pjif:
        jsr tv_popv
        jsr tv_a16
        jmp tv_jedge

tv_jifop:
        lda #0
        jsr tv_peek
        jsr tv_objc
        jsr tv_a16
        jsr tv_jedge
        dec tv_dep              ; (popped on: no lower than it was)
        rts

tv_call:
        jsr tv_a8
        sta tv_k
        jsr tv_popvn
        jsr tv_pop
        sta tv_t
        and #$00FF
        cmp #K_FN
        beq @fn
        lda tv_t
        jsr tv_objk
        jmp tv_pushv
@fn:    lda tv_c1               ; a call of a function made here: its
        jsr tv_kx               ; arguments' kinds
        lda a:KT_N,x
        and #$00FF
        cmp tv_k
        beq @n
        lda tv_c1               ; (not its nargs: any)
        jsr tv_esc
        jmp tv_pushv
@n:     lda a:KT_LS,x
        tay
        lda tv_dep              ; the arguments: cells dep+1 .. dep+k
        inc a
        asl a
        asl a
        adc #RC_CELLS
        adc tv_cur
        sta tv_n
        lda a:KT_KIND,x
        and #KF_SEEN<<8
        sta tv_u
        lda a:KT_KIND,x
        ora #KF_SEEN<<8
        sta a:KT_KIND,x
@a:     lda tv_k
        beq @x
        ldx tv_n
        lda a:0,x
        and #$00FF
        ldx #L_ITER
        cmp #K_ITER
        beq @l
        ldx #L_DICT
        cmp #K_DICT
        beq @l
        ldx #L_VAL
@l:     txa
        ldx tv_u
        beq @s
        cmp a:0,y               ; (joined: equal, or a value)
        beq @nx
        lda #L_VAL
@s:     sta a:0,y
@nx:    iny
        iny
        lda tv_n
        clc
        adc #4
        sta tv_n
        dec tv_k
        bra @a
@x:     jmp tv_pushv

tv_ret: lda tv_fl
        and #CF_GEN
        bne tv_r34
        stz tv_falls
        jmp tv_popv
tv_genret:
        lda tv_fl
        and #CF_GEN
        beq tv_r34
        stz tv_falls
        jmp tv_popv
tv_r34: jsr tv_rj
        .byte 34                ; (a generator's opcode in the wrong code)

tv_yield:
        lda tv_fl
        and #CF_GEN
        beq tv_r34
        jsr tv_popv
        jmp tv_pushv

; MAKE_FUNCTION: a code constant; its keyword-only defaults' tuple as
; long as its keyword-only parameters, its defaults' no longer than its
; parameters; its frees' kinds from this frame's slots.
tv_mkfn:
        jsr tv_a16
        sta tv_j
        bra @go
@r0:    jmp @r
@go:
        and #$FFFF-MF_INDEX-MF_DEFAULTS-MF_KWDEFAULTS
        bne @r0
        lda tv_j
        and #MF_INDEX
        sta tv_k
        jsr tv_kx
        lda a:KT_KIND,x
        and #$00FF
        cmp #KC_CODE
        bne @r0
        lda tv_k                ; p2 = the child
        asl a
        asl a
        adc #CO_CONSTS
        tay
        lda [p0],y
        sta p2
        iny
        iny
        lda [p0],y
        sta p2+2
        lda tv_j
        and #MF_KWDEFAULTS
        beq @df
        jsr tv_pop
        sta tv_t
        and #$00FF
        cmp #K_KWDEF
        beq @kd
        lda tv_t
        jsr tv_tlen
        bcs @r0
@kd:    ldy #CO_KWONLY
        lda [p2],y
        and #$00FF
        cmp tv_c1
        bne @r0
@df:    lda tv_j
        and #MF_DEFAULTS
        beq @mk
        jsr tv_pop
        jsr tv_tlen
        bcs @r0
        ldy #CO_NARGS
        lda [p2],y
        and #$00FF
        cmp tv_c1
        bcc @r0
@mk:    lda tv_k                ; its frees, as made here
        jsr tv_kx
        lda a:KT_N+1,x
        and #$00FF
        sta tv_n                ; (nfree)
        lda a:KT_N,x
        and #$00FF
        asl a
        adc a:KT_LS,x
        sta tv_i                ; (its made Ls)
        lda a:KT_FRAT,x
        inc a
        inc a
        sta tv_u                ; (each free's outer slot)
        lda a:KT_KIND,x
        and #KF_MADE<<8
        sta tv_t
        lda a:KT_KIND,x
        ora #KF_MADE<<8
        sta a:KT_KIND,x
@f:     lda tv_n
        beq @x
        ldy tv_u
        lda [p2],y
        cmp #$FFFF
        beq @v
        cmp tv_nsl
        bcs @r
        jsr tv_locx
        lda a:0,x
        cmp #L_CELL
        beq @c
@v:     lda #L_VAL
@c:     ldx tv_i
        ldy tv_t
        beq @s
        cmp a:0,x
        beq @nx
        lda #L_VAL
@s:     sta a:0,x
@nx:    inc tv_i
        inc tv_i
        lda tv_u
        clc
        adc #4
        sta tv_u
        dec tv_n
        bra @f
@x:     lda #K_FN
        ldy tv_k
        jmp tv_push2
@r:     jsr tv_rj
        .byte 35

; A = 1 << A (A < 16).
tv_bit: tax
        lda #1
        cpx #0
        beq @x
@l:     asl a
        dex
        bne @l
@x:     rts

; A, tv_c1 a cell: carry clear if a tuple of known length (tv_c1).
tv_tlen:
        and #$01FF
        cmp #K_TUP+$100
        beq @y
        cmp #K_KWN
        beq @y
        sec
        rts
@y:     clc
        rts

tv_giter:
        jsr tv_popv
        lda #K_ITER
        jmp tv_pushk

tv_fiter:
        lda #0
        ldy #K_ITER
        jsr tv_needp
        jsr tv_a16
        dec tv_dep              ; (done: the iterator popped)
        jsr tv_jedge
        inc tv_dep
        jmp tv_pushv

tv_blist:
        jsr tv_a16
        jsr tv_popvn
        lda #K_LIST
        jmp tv_pushk
tv_btup:
        jsr tv_a16
        sta tv_k
        sta tv_n
        stz tv_j                ; (a raw 0 among them)
@l:     lda tv_n
        beq @x
        jsr tv_pop
        sta tv_t
        and #$00FF
        cmp #K_ZERO
        bne @o
        inc tv_j
        bra @n
@o:     lda tv_t
        jsr tv_objc
@n:     dec tv_n
        bra @l
@x:     ldy tv_k
        lda tv_j
        beq @t
        lda #K_KWDEF
        jmp tv_push2
@t:     lda #K_TUP+$100
        jmp tv_push2

tv_bset:
        jsr tv_a16
        and #$7FFF
        jsr tv_popvn
        lda #K_SET
        jmp tv_pushk

tv_bmap:
        jsr tv_a16
        bit #$8000
        bne @r
        asl a
        jsr tv_popvn
        lda #K_DICT
        jmp tv_pushk
@r:     jsr tv_rj
        .byte 36

tv_unpack:
        jsr tv_a16
        bra tv_unp
tv_unpackex:
        jsr tv_a16
        pha
        and #$00FF
        sta tv_t
        pla
        xba
        and #$00FF
        sec
        adc tv_t
tv_unp: sta tv_n
        jsr tv_popv
@l:     lda tv_n
        beq @x
        jsr tv_pushv
        dec tv_n
        bra @l
@x:     rts

tv_bslice:
        jsr tv_a8
        cmp #2
        beq @ok
        cmp #3
        beq @ok
        jsr tv_rj
        .byte 37
@ok:    jsr tv_popvn
        jmp tv_pushv

tv_lapp:
        ldy #K_LIST
        bra tv_add1
tv_sadd:
        ldy #K_SET
tv_add1:
        phy
        jsr tv_popv
        ply
tv_addd:
        phy
        jsr tv_a8
        ply
        jmp tv_needp
tv_madd:
        jsr tv_popv
        ldy #K_DICT
        bra tv_add1

tv_lattr:
        jsr tv_a16
        jsr tv_nm
        jsr tv_popv
        jmp tv_pushv
tv_lmeth:
        jsr tv_a16
        jsr tv_nm
        jsr tv_popv
        lda #K_METH
        jsr tv_pushk
        lda #K_METH0
        jmp tv_pushk
tv_sattr:
        jsr tv_a16
        jsr tv_nm
        jmp tv_pop2
tv_dattr:
        jsr tv_a16
        jsr tv_nm
        jmp tv_popv

; CALL_KW's names: a constant tuple of k names, k <= n.
tv_kwn: lda #K_KWN
        jsr tv_need
        jsr tv_a8
        cmp tv_c1
        bcs @x
        jsr tv_rj
        .byte 38
@x:     rts

tv_callkw:
        jsr tv_kwn
        jsr tv_a8
        inc a
        jsr tv_popvn
        jmp tv_pushv

tv_callm:
        lda tv_op
        cmp #OP_CALL_METHOD_KW
        bne @n
        jsr tv_kwn
@n:     jsr tv_a8
        jsr tv_popvn
tv_meth:
        lda #K_METH0
        jsr tv_need
        lda #K_METH
        jsr tv_need
        jmp tv_pushv

tv_l2t: lda #K_LIST
        jsr tv_need
        lda #K_TUP
        jmp tv_pushk

tv_setk:
        jsr tv_pop
        and #$00FF
        jsr tv_istup
        bcc @ok
        jmp tv_r26
@ok:    lda #K_SET
        jmp tv_pushk

tv_callex:
        jsr tv_a8
        sta tv_k
        and #$FFFF-CX_DICT-CX_METHOD
        bne tv_r39
        lda tv_k
        and #CX_DICT
        beq @l
        lda #K_DICT
        jsr tv_need
@l:     lda #K_LIST
        jsr tv_need
        lda tv_k
        and #CX_METHOD
        bne tv_meth
        jsr tv_popv
        jmp tv_pushv
tv_r39: jsr tv_rj
        .byte 39

tv_starx:
        jsr tv_popv
        lda #0
        ldy #K_LIST
        jmp tv_needp

tv_dmerge:
        jsr tv_a8
        sta tv_k
        and #$FFFF-CX_DICT-CX_METHOD-CX_PAIR
        bne tv_r39
        jsr tv_popv
        lda tv_k
        and #CX_PAIR
        beq @d
        lda #K_STR
        jsr tv_need
@d:     lda #0
        ldy #K_DICT
        jmp tv_needp

tv_deref:
        jsr tv_a16
        cmp tv_nsl
        bcs tv_r40
        jsr tv_locx
        lda a:0,x
        cmp #L_CELL
        bne tv_r40
        lda tv_op
        cmp #OP_LOAD_DEREF
        bne @s
        jmp tv_pushv
@s:     cmp #OP_STORE_DEREF
        bne @x
        jmp tv_popv
@x:     rts
tv_r40: jsr tv_rj
        .byte 40                ; (not a cell)

tv_lcder:
        jsr tv_ns
        jsr tv_a16
        cmp tv_nl
        bcc tv_r40
        cmp tv_nsl
        bcs tv_r40
        jsr tv_locx
        lda a:0,x
        cmp #L_CELL
        bne tv_r40
        jmp tv_pushv

; MAKE_CELLS k: a constant tuple of small ints, each a local slot, which
; becomes a cell. Its raise: with each slot's join of before and after.
tv_mkcell:
        jsr tv_a16
        cmp #$FFFF
        bne @k
        lda tv_at               ; (no cells: its raise, the locals as they
        ldx tv_dep              ; are)
        jmp tv_raise
@k:     sta tv_k
        jsr tv_kx
        lda a:KT_KIND,x
        and #$00FF
        cmp #KC_KWN
        beq @t
        cmp #KC_TUP
        beq @t
        jmp @r
@t:     lda a:KT_FL,x
        and #KF_INTS
        beq @r
        lda #L_VAL              ; first: a slot not a cell yet, a value
        jsr @each
        lda tv_at
        ldx tv_dep
        jsr tv_raise
        lda #L_CELL             ; then each a cell
@each:  sta tv_j
        lda tv_k
        jsr tv_kx
        lda a:KT_N,x
        sta tv_n
        lda tv_k
        asl a
        asl a
        adc #CO_CONSTS
        tay
        lda [p0],y
        clc
        adc #8
        sta p2
        iny
        iny
        lda [p0],y
        adc #0
        sta p2+2
@l:     lda tv_n
        beq @x
        ldy #2
        lda [p2],y
        bne @r
        lda [p2]
        lsr a
        cmp tv_nl
        bcs @r
        jsr tv_locx
        lda tv_j
        cmp #L_CELL
        beq @s
        lda a:0,x
        cmp #L_CELL
        beq @nx
        lda #L_VAL
@s:     sta a:0,x
@nx:    lda p2
        clc
        adc #4
        sta p2
        bcc @n2
        inc p2+2
@n2:    dec tv_n
        bra @l
@x:     rts
@r:     jsr tv_rj
        .byte 41

tv_send:
        lda tv_fl
        and #CF_GEN
        bne @g
        jmp tv_r34
@g:     jsr tv_popv
        lda #0                  ; (sent to: an iterator, #69.2)
        ldy #K_ITER
        jsr tv_needp
        lda a:0,x               ; (done: the top a value instead)
        pha
        lda a:2,x
        pha
        phx
        stz a:0,x
        stz a:2,x
        jsr tv_a16
        jsr tv_jedge
        plx
        pla
        sta a:2,x
        pla
        sta a:0,x
        jmp tv_pushv

tv_raise1:
        stz tv_falls
        jsr tv_a8
        cmp #3
        bcs @r
        jmp tv_popvn
@r:     jsr tv_rj
        .byte 42

tv_reraise:
        stz tv_falls
        lda #K_EXC
        jmp tv_need

tv_pushexc:
        lda #K_EXC
        jsr tv_need
        lda #K_PREV
        jsr tv_pushk
        lda #K_EXC
        jmp tv_pushk

; A cell vm_exc may take: None or an exception (Prev, a record's prev, Exc).
tv_prevc:
        jsr tv_pop
        and #$00FF
        jsr tv_isexc
        bcs @r
        rts
@r:     jmp tv_r26

tv_popexc:
        jsr tv_a8
        beq tv_prevc
        cmp #1
        bne @r
        jsr tv_pop
        sta tv_r0
        lda tv_c1
        sta tv_r1
        jsr tv_prevc
        lda tv_r0
        ldy tv_r1
        jmp tv_push2
@r:     jsr tv_rj
        .byte 43

; FINALLY fw stub: [prev X W], W naming its stub (fw 2, 3).
tv_fin: jsr tv_a8
        sta tv_k
        cmp #FW_EXC
        bcc @pl
        bne @st
        lda #K_EXC
        jsr tv_need
@pl:    lda #K_RECW+$8000
        ldy #0
        bra @push
@st:    cmp #FW_JUMP+1
        bcs @r
        cmp #FW_RETURN
        bne @j
        jsr tv_popv
@j:     lda tv_at               ; its stub: an instruction
        clc
        adc #2
        adc tv_bc
        tay
        lda [p0],y
        jsr tv_tgt
        ldx #0                  ; its site
@s:     lda tv_stubs,x
        cmp tv_at
        beq @b
        inx
        inx
        inx
        inx
        bra @s
@b:     txa                     ; (site n: bit n of the second word, or
        lsr a                   ; bit n - 8 of the first)
        lsr a
        cmp #16
        bcs @hi
        jsr tv_bit
        tay
        lda #K_RECW
        bra @push
@hi:    sbc #8
        jsr tv_bit
        ora #K_RECW
        ldy #0
@push:  phy
        pha
        lda #K_RECP
        jsr tv_pushk
        lda #K_RECX
        jsr tv_pushk
        pla
        ply
        jmp tv_push2
@r:     jsr tv_rj
        .byte 44

; END_FINALLY: [prev X W] off; on (W may be plain), and to each stub W
; names, with a value pushed.
tv_endfin:
        lda #K_RECW
        jsr tv_need
        sta tv_k
        lda tv_c1
        sta tv_j
        lda #K_RECX
        jsr tv_need
        lda #K_RECP
        jsr tv_need
        lda tv_k
        and #$8000
        bne @f
        stz tv_falls
@f:     ldx #0                  ; sites 0-15,
        jsr @l
        lda tv_k                ; then 16-22
        xba
        and #$007F
        sta tv_j
        ldx #16*4
@l:     lda tv_j
        beq @x
        lsr tv_j
        bcc @n
        phx
        jsr tv_pushv
        plx
        phx
        lda tv_stubs+2,x
        jsr tv_tgt
        cmp tv_at               ; (after it: END_FINALLY's jump doesn't
        beq @r                  ; poll, #79)
        bcc @r
        jsr tv_edge
        plx
        dec tv_dep
@n:     inx
        inx
        inx
        inx
        bra @l
@x:     rts
@r:     jsr tv_rj
        .byte 49

tv_popfin:
        jsr tv_a8
        beq @rec
        cmp #1
        bne @r
        jsr tv_popv
        sta tv_r0
        lda tv_c1
        sta tv_r1
        jsr @rec
        lda tv_r0
        ldy tv_r1
        jmp tv_push2
@rec:   lda #K_RECW
        jsr tv_need
        lda #K_RECX
        jsr tv_need
        lda #K_RECP
        jmp tv_need
@r:     jsr tv_rj
        .byte 45

tv_name:
        jsr tv_ns
        jsr tv_a16
        jsr tv_nm
        lda tv_op
        cmp #OP_LOAD_NAME
        bne @s
        jmp tv_pushv
@s:     cmp #OP_STORE_NAME
        bne @x
        jmp tv_popv
@x:     rts

tv_bwith:
        jsr tv_popv
        jsr tv_pushv
        jsr tv_pushv
        jmp tv_pushv

; WITH_EXIT: [exit m REC] as BEFORE_WITH and FINALLY left them.
tv_wexit:
        lda #0
        ldy #K_RECW
        jsr tv_needp
        lda #1
        ldy #K_RECX
        jsr tv_needp
        lda #2
        ldy #K_RECP
        jsr tv_needp
        lda #3
        jsr tv_peek
        jsr tv_objk
        lda #4
        jsr tv_peek
        jmp tv_objk

tv_conv:
        jsr tv_a8
        cmp #'s'
        beq @ok
        cmp #'r'
        beq @ok
        cmp #'a'
        beq @ok
        jsr tv_rj
        .byte 46
@ok:    jsr tv_popv
        lda #K_STR
        jmp tv_pushk

tv_format:
        jsr tv_a8
        beq @one
        cmp #1
        bne @r
        jsr tv_popv
@one:   jsr tv_popv
        lda #K_STR
        jmp tv_pushk
@r:     jsr tv_rj
        .byte 47

tv_bstr:
        jsr tv_a16
        sta tv_n
@l:     lda tv_n
        beq @x
        lda #K_STR
        jsr tv_need
        dec tv_n
        bra @l
@x:     lda #K_STR
        jmp tv_pushk

; ---- the children ----------------------------------------------------

; Each code constant this code makes, or loads (exec's, <mkclass>'s), as
; an item: made, a function, with its calls' kinds (none escaped) and its
; frees' as made; loaded only, a module's. Neither: dead (an argument list
; compiled twice), skipped.
tv_kids:
        inc tv_nest
        stz tv_ri
@l:     lda tv_ri
        cmp tv_nk
        bcc @c
        rts
@c:     jsr tv_kx
        lda a:KT_KIND,x
        and #$00FF
        cmp #KC_CODE
        bne @n
        lda tv_ri
        asl a
        asl a
        adc #CO_CONSTS
        tay
        lda [p0],y
        sta tv_t
        iny
        iny
        lda [p0],y
        sta tv_u
        stz tv_i
        stz tv_j
        lda a:KT_KIND,x
        bit #KF_MADE<<8
        bne @made
        bit #KF_LOAD<<8
        beq @n
        stz tv_mode             ; (a module's)
        bra @p
@made:  and #(KF_ESC+KF_SEEN)<<8
        ldy #2                  ; (any)
        cmp #KF_SEEN<<8
        bne @m
        lda a:KT_N,x            ; (its calls' kinds)
        and #$00FF
        sta tv_i
        ldy #1
@m:     sty tv_mode
        lda a:KT_LS,x
        sta tv_n
        lda a:KT_N,x
        and #$00FF
        asl a
        adc a:KT_LS,x
        sta tv_k
        lda a:KT_N+1,x
        and #$00FF
        sta tv_j
@p:     jsr tv_push
@n:     inc tv_ri
        jmp @l

tv_end:
        .assert * <= $FFC100, "bank $FF's Threadsnake runs into the slots' firmware space ($FF:C100)"
