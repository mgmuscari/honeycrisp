; =====================================================================
; Classes (T4, docs/design/threadsnake-tier1.md "T4. Classes"), in bank
; $FC: making one (<mkclass>), a class body's names (LOAD_NAME and the
; rest: its namespace, a dict in its frame's local 0), and a class's
; attributes.
;
; A class (TY_CLASS, defs.s CL_*) holds its name and qualname (strs),
; its bases and its MRO (tuples: the MRO itself first, object last) and
; its namespace, the dict its body filled. An attribute is looked up
; along the MRO, each class's dict in turn; __name__, __qualname__,
; __bases__ and __mro__ are the class's own fields, as type's
; descriptors are in CPython.
;
; Like exc.s, this runs with DBR = $FC and reaches $FE through seam.s's
; long veneers; its messages live in $FE (methods.s).
; =====================================================================

; ---- a class body's names --------------------------------------------------------

; t1 = the running frame's namespace (local 0: a class body's), t0 = the
; name err_name as a new str, held (fc_drop it after).
; Entry A16 I16; exit A16 I16. A, X, Y, p0-p2 clobbered.
cl_nskey:
        lda err_name
        jsl nm_str_l
        jsr fc_hold
        lda p0
        sta t0
        lda p0+2
        sta t0+2
        ldy #FR_LOCALS
        lda [vm_fp],y
        sta t1
        ldy #FR_LOCALS+2
        lda [vm_fp],y
        sta t1+2
        rts

; Carry set and r0 = the value of the key t0 in the dict t1; carry clear
; when it is not there.
; Entry A16 I16; exit A16 I16. Everything but the VM registers, t0 and
; t1 clobbered.
cl_dget:
        jsl ht_contains_l
        bcc @x
        jsr cl_entval
        sec
@x:     rts

; r0 = the value of entry A of the entries p2 (ht_find's).
; Entry A16 I16; exit A16 I16. A, Y clobbered.
cl_entval:
        asl a                   ; 4 + 12A, its value 8 on
        asl a
        sta r0
        asl a
        clc
        adc r0
        adc #12
        tay
        lda [p2],y
        sta r0
        iny
        iny
        lda [p2],y
        sta r0+2
        rts

; LOAD_NAME (u16 name): r0 = the namespace's, else the global's (a
; builtin's); NameError when there is none.
cl_load_name:
        ldy #1
        lda [vm_ip],y
        sta err_name
        jsr cl_nskey
        jsr cl_dget
        php
        jsr fc_drop
        plp
        bcs @x
        ldy #1                  ; (err_name, again)
        lda [vm_ip],y
        sta err_name
        jsl gl_load_l           ; (its module's, a builtin, or NameError:
@x:     rts                     ; modules.s)

; STORE_NAME (u16 name): the top of the stack (left there) into the
; namespace.
cl_store_name:
        ldy #1
        lda [vm_ip],y
        sta err_name
        jsr cl_nskey            ; t0 = the key, t1 = the namespace
        lda vm_sp
        sec
        sbc #4
        sta p2
        lda vm_sp+2
        sta p2+2
        lda [p2]
        sta t2
        ldy #2
        lda [p2],y
        sta t2+2
        lda t0                  ; dict_set's: t0 the dict, t1 the key
        ldx t1
        sta t1
        stx t0
        lda t0+2
        ldx t1+2
        sta t1+2
        stx t0+2
        jsl dict_set_l
        jmp fc_drop

; DELETE_NAME (u16 name): out of the namespace; NameError when it isn't
; there.
cl_delete_name:
        ldy #1
        lda [vm_ip],y
        sta err_name
        jsr cl_nskey
        lda t1
        sta t3
        lda t1+2
        sta t3+2
        jsl ht_del_l
        php
        jsr fc_drop
        plp
        bcs @x
        ldy #1
        lda [vm_ip],y
        sta err_name
        ldx #ec_name & $FFFF
        jml ts_raise_fc_l
@x:     rts

; LOAD_CLASSDEREF (u16 free slot): carry set and r0 = the namespace's
; value for that free variable's name; carry clear when it has none (the
; cell's, then: vm.s).
cl_classderef:
        lda vm_co
        sta p1
        lda vm_co+2
        sta p1+2
        ldy #CO_NCONSTS         ; the free table: after the constants, the
        lda [p1],y              ; local names and the qualname's
        asl a
        asl a
        clc
        adc #CO_CONSTS
        sta m0
        ldy #CO_NLOCALS
        lda [p1],y
        and #$00FF
        sta m1
        ldy #CO_NQUAL
        lda [p1],y
        and #$00FF
        clc
        adc m1
        asl a
        adc m0
        sta m0
        ldy #1                  ; its entry: (slot - locals) * 4
        lda [vm_ip],y
        sec
        sbc m1
        asl a
        asl a
        adc m0
        tay
        lda [p1],y
        and #$3FFF
        sta err_name
        jsr cl_nskey
        jsr cl_dget
        php
        jsr fc_drop
        plp
        rts

; ---- making one ---------------------------------------------------------------

; <mkclass>(name, bases, ns, code): the class named name (a str), with
; the bases (a tuple of classes or object, no two the same; () is
; (object,)), its namespace ns (the dict its body filled), its MRO by C3
; (cl_c3) and its __qualname__ from the body's code (the functions and
; classes around it), or its name when there is no code (type(), three
; arguments: bi_type3).
bi_mkclass:
        lda bi_argc             ; (T7b U10a, #53 52.1b: a cache's code can
        cmp #3                  ; call it with anything, so its arguments
        beq @n3                 ; are checked as a builtin's: type()'s
        cmp #4                  ; three, and a code object)
        beq @n4
        ldx #ec_mkargs & $FFFF
        jml ts_raise_fc_l
@n4:    lda #3
        jsr fc_arg
        lda t0+2
        beq @nc
        lda t0
        and #$0003
        bne @nc
        lda [t0]
        and #$00FF
        cmp #TY_CODE
        beq @n3
@nc:    lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        ldx #ec_mkcode & $FFFF
        jml ts_raise_fc_l
@n3:    lda #0
        ldx #TY_STR
        jsr t3_check
        lda #1
        ldx #TY_TUPLE
        jsr t3_check
        lda #2
        ldx #TY_DICT
        jsr t3_check
        lda bi_argc             ; the namespace copied, as CPython's
        pha                     ; type.__new__ does: the body's dict (its
        lda bi_args             ; locals()) is not the class's, so no
        pha                     ; write reaches the class but through it
        clc                     ; (cl_bumpk: the attribute cache,
        adc #8                  ; ts-attrhash)
        sta bi_args
        lda #1
        sta bi_argc
        jsl dm_copy_l
        pla
        sta bi_args
        pla
        sta bi_argc
        ldy #8                  ; (in the dict's place: rooted)
        lda r0
        sta [bi_args],y
        ldy #10
        lda r0+2
        sta [bi_args],y
        lda #1                  ; the bases: each a class, or object
        jsr fc_arg
        ldy #4
        lda [t0],y
        sta m1                  ; how many
        cmp #C3_MAX+1
        bcc @nok
        ldx #ec_bases & $FFFF
        jml ts_raise_fc_l
@nok:   ldy #8
@b:     tya
        lsr a
        lsr a
        dec a
        dec a
        cmp m1
        bcs @bok
        jsr cl_dupbase          ; (the same as one before it?)
        lda [t0],y
        sta p2
        iny
        iny
        lda [t0],y
        iny
        iny
        cmp #$0000
        bne @heap
        lda p2
        cmp #C_BUILTIN+4*BI_OBJECT
        beq @b
        cmp #C_EXC              ; an exception class (U15)
        bcc @nexc
        cmp #C_EXC+EX_N*4
        bcc @b
@nexc:  jsr cl_bibase           ; (a builtin type: refused, U17)
@bad:   ldx #ec_clsbase & $FFFF
        jml ts_raise_fc_l
@heap:  sta p2+2
        lda p2
        and #$0003
        bne @bad
        lda [p2]
        and #$00FF
        cmp #TY_CLASS
        bne @bad
        bra @b
@bok:   lda #CL_SIZE            ; the class
        ldx #TY_CLASS
        jsl ts_alloc_l
        ldy #CL_NAME
@z:     lda #C_NONE             ; (cells the collector can read)
        sta [p0],y
        iny
        iny
        lda #$0000
        sta [p0],y
        iny
        iny
        cpy #CL_MODULE+4
        bcc @z
        lda #$0000              ; (CL_HASP stale)
        sta [p0],y
        iny
        iny
        sta [p0],y
        jsr fc_hold             ; 0 back: the class
        lda #0                  ; its name, namespace
        ldx #CL_NAME
        jsr cl_put_arg
        lda #2
        ldx #CL_DICT
        jsr cl_put_arg
        lda #1                  ; its bases: as given, () is (object,)
        jsr fc_arg
        ldy #4
        lda [t0],y
        bne @given
        lda #1
        jsl tp_new_l
        lda #C_BUILTIN+4*BI_OBJECT
        ldy #8
        sta [p0],y
        lda #$0000
        ldy #10
        sta [p0],y
        jsr fc_hd_t1_class
        lda p0
        sta t0
        lda p0+2
        sta t0+2
        ldy #CL_BASES
        jsr cl_put_t0
        lda #2                  ; its MRO: itself, object
        jsl tp_new_l
        jsr fc_hd_t1_class
        ldy #8
        lda t1
        sta [p0],y
        ldy #10
        lda t1+2
        sta [p0],y
        lda #C_BUILTIN+4*BI_OBJECT
        ldy #12
        sta [p0],y
        lda #$0000
        ldy #14
        sta [p0],y
        bra @mro
@given: jsr fc_hd_t1_class
        ldy #CL_BASES
        jsr cl_put_t0
        jsr cl_c3               ; its MRO: C3
@mro:   jsr fc_hd_t1_class
        lda p0
        sta t0
        lda p0+2
        sta t0+2
        ldy #CL_MRO
        jsr cl_put_t0
        lda bi_argc             ; its __qualname__: the body's code's, or
        cmp #4                  ; (type()) its name
        bcs @code
        ldy #CL_NAME
        lda [t1],y
        sta r0
        ldy #CL_NAME+2
        lda [t1],y
        sta r0+2
        bra @qual
@code:  lda #3
        jsr fc_arg
        lda t0
        sta p1
        lda t0+2
        sta p1+2
        jsr cl_qualstr
@qual:  jsr fc_hd_t1_class
        lda r0
        sta t0
        lda r0+2
        sta t0+2
        ldy #CL_QUAL
        jsr cl_put_t0
        jsr cl_fillcell         ; (its methods' __class__ cell: U5)
        jsr cl_moddoc           ; (its __module__ kept, its own __doc__)
        jsr fc_hd_t1_class      ; (its properties named: #33.1)
        lda #1
        jsr cl_dictprop
        jsr fc_hd_t1_class
        lda #$0000              ; (a class made: the attribute cache
        sta f:ca_ok             ; empties: nothing it held at its making)
        lda t1                  ; r0 = the class
        sta r0
        lda t1+2
        sta r0+2
        jmp fc_drop

; The class being made (the newest hold): CL_MODULE = its namespace's
; __module__, and __doc__ None there when its body gave none (every class
; has its own, as CPython's: #24); __hash__ None when it gave __eq__ but
; no __hash__ (unhashable, as CPython's type_new makes it: U14, #50.3).
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
cl_moddoc:
        lda f:cn_first
        clc
        adc #CN_MODULE
        jsr cl_nsget            ; (carry: r0 = it)
        bcc @nm
        jsr fc_hd_t1_class
        lda r0
        sta t0
        lda r0+2
        sta t0+2
        ldy #CL_MODULE
        jsr cl_put_t0
@nm:    lda f:cn_first
        clc
        adc #CN_DOC
        jsr cl_nsnone
        lda f:cn_first          ; __eq__ without __hash__
        clc
        adc #DN_CMP
        jsr cl_nsget
        bcc @x
        lda f:cn_first
        clc
        adc #DN_HASH
        jmp cl_nsnone
@x:     rts
; The name A in the namespace of the class being made: None there when
; it isn't.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
cl_nsnone:
        pha
        jsr cl_nsget
        pla
        bcs @x
        jsl nm_str_l
        jsr fc_hold             ; (the key)
        jsr fc_hd_t1_class_1    ; t0 = the namespace, t1 = the key, t2 None
        ldy #CL_DICT
        lda [t1],y
        sta t0
        ldy #CL_DICT+2
        lda [t1],y
        sta t0+2
        jsr fc_hd_t0_t1key
        lda #C_NONE
        sta t2
        stz t2+2
        jsl dict_set_l
        jsr fc_drop
@x:     rts
; t1 = the newest hold (the key).
fc_hd_t0_t1key:
        lda f:gc_tmpn
        tax
        lda f:gc_tmp-4,x
        sta t1
        lda f:gc_tmp-2,x
        sta t1+2
        rts
; Carry set and r0 = name A in the namespace of the class being made
; (the newest hold).
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
cl_nsget:
        sta err_name
        jsl nm_str_l
        jsr fc_hold
        jsr fc_hd_t1_class_1
        ldy #CL_DICT
        lda [t1],y
        tax
        ldy #CL_DICT+2
        lda [t1],y
        sta t1+2
        stx t1
        jsr fc_hd_t0_key
        jsr cl_dget
        php
        jsr fc_drop
        plp
        rts

; Print the class p2's __module__ (a str) and '.' (nothing when it isn't
; one). p2 clobbered; t0 kept.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
cl_putmod:
        lda t0+2
        pha
        lda t0
        pha
        ldy #CL_MODULE
        lda [p2],y
        sta t0
        ldy #CL_MODULE+2
        lda [p2],y
        sta t0+2
        jsr fc_str_t0
        bcc @x
        lda #s_mbuiltins & $FFFF ; (nothing for 'builtins', as CPython's
        jsr cl_str8             ; type repr: T6a U6b)
        bcs @x
        jsl ts_print_value_l
        lda #'.'
        jsl ts_putc_l
@x:     pla
        sta t0
        pla
        sta t0+2
        rts

; Carry set when the str t0 is the 8 characters at A (in $FC). t0 kept.
; Entry A16 I16; exit A16 I16. A, X, Y, p2 clobbered.
cl_str8:
        tax
        lda t0
        sta p2
        lda t0+2
        sta p2+2
        ldy #4
        lda [p2],y
        cmp #8
        bne @no
        ldy #6
@c:     lda [p2],y
        cmp f:$FC0000,x
        bne @no
        inx
        inx
        iny
        iny
        cpy #14
        bne @c
        sec
        rts
@no:    clc
        rts
s_mbuiltins: .byte "builtins"
s_mmain: .byte "__main__"

; The class t1's namespace's __classcell__ (a cell, compiler.s
; cp_class_cell) gets the class, and leaves the namespace, as CPython's
; type.__new__ does.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
cl_fillcell:
        lda f:cn_first
        clc
        adc #CN_CELL
        sta err_name
        jsl nm_str_l
        jsr fc_hold             ; (the key)
        jsr fc_hd_t1_class_1    ; t1 = the class: its namespace
        ldy #CL_DICT
        lda [t1],y
        tax
        ldy #CL_DICT+2
        lda [t1],y
        sta t1+2
        stx t1
        lda p0
        sta t0
        lda p0+2
        sta t0+2
        jsr cl_dget
        bcc @no
        lda r0                  ; the cell: the class into it
        sta p2
        lda r0+2
        sta p2+2
        jsr fc_hd_t1_class_1
        ldy #4
        lda t1
        sta [p2],y
        iny
        iny
        lda t1+2
        sta [p2],y
        ldy #CL_DICT            ; and the key out of the namespace
        lda [t1],y
        sta t3
        ldy #CL_DICT+2
        lda [t1],y
        sta t3+2
        jsr fc_hd_t0_key
        jsl ht_del_l
@no:    jmp fc_drop
; t1 = the class being made, the hold before the newest.
fc_hd_t1_class_1:
        lda f:gc_tmpn
        tax
        lda f:gc_tmp-8,x
        sta t1
        lda f:gc_tmp-6,x
        sta t1+2
        rts
; t0 = the newest hold.
fc_hd_t0_key:
        lda f:gc_tmpn
        tax
        lda f:gc_tmp-4,x
        sta t0
        lda f:gc_tmp-2,x
        sta t0+2
        rts

; The base p2, an immediate: a builtin type is a TypeError. One CPython
; won't subclass either (bool, range, slice, and the C_TYPEX types:
; NoneType, function, the iterators ...) in CPython's words; the rest
; (list, dict, str, int ...) in a deviation's (U17, #6 Q1: their native
; paths would all need a subclass's dunders). Else nothing (bi_mkclass's
; "bases must be classes" next).
; Entry A16 I16; exit A16 I16 (or never). A, X, Y, t0 clobbered.
cl_bibase:
        lda p2
        cmp #C_BUILTIN
        bcc @x
        cmp #C_EXC              ; (the exception classes: bases, U15)
        bcs @x
        jsl ty_is_type_l
        bcc @x
        lda p2
        sta t0
        stz t0+2
        jsl ts_err_begin_l
        lda p2
        cmp #C_TYPEX
        bcs @cpy
        cmp #C_BUILTIN+4*BI_BOOL
        beq @cpy
        cmp #C_BUILTIN+4*BI_RANGE
        beq @cpy
        cmp #C_BUILTIN+4*BI_SLICE
        beq @cpy
        ldx #ec_bibase & $FFFF
        jsl ts_puts_fc
        jsl ty_putname_l
        ldx #ec_bibase1 & $FFFF
        bra @end
@cpy:   ldx #ec_nbase0 & $FFFF  ; (CPython's own refusal)
        jsl ts_puts_fc
        jsl ty_putname_l
        ldx #ec_nbase1 & $FFFF
@end:   jsl ts_puts_fc
        jml ts_err_end_l
@x:     rts

; TypeError: duplicate base class A, when the base at offset Y of the
; bases t0 is one before it. Y, t0 kept.
; Entry A16 I16; exit A16 I16. A, X clobbered.
cl_dupbase:
        phy
        ldx #8
@l:     txa
        cmp 1,s
        bcs @x
        phx
        txy
        lda [t0],y
        tax
        lda 3,s
        tay
        txa
        cmp [t0],y
        bne @n
        lda 1,s
        tay
        iny
        iny
        lda [t0],y
        tax
        lda 3,s
        tay
        iny
        iny
        txa
        cmp [t0],y
        beq @dup
@n:     plx
        inx
        inx
        inx
        inx
        bra @l
@x:     ply
        rts
@dup:   lda 3,s                 ; (A, the base)
        tay
        lda [t0],y
        sta p2
        iny
        iny
        lda [t0],y
        sta p2+2
        jsl ts_err_begin_l
        ldx #ec_dupbase & $FFFF
        jsl ts_puts_fc
        jsr cl_putcls
        jml ts_err_end_l

; Print the name of the class (or object, or an exception class) p2.
; Entry A16 I16; exit A16 I16. A, X, Y, t0, p2 clobbered.
cl_putcls:
        lda p2+2
        bne @heap
        lda p2
        cmp #C_EXC
        bcc @obj
        jmp ex_putcname         ; (exc.s)
@obj:   ldx #ec_object & $FFFF
        jsl ts_puts_fc
        rts
@heap:  ldy #CL_NAME
        lda [p2],y
        sta t0
        ldy #CL_NAME+2
        lda [p2],y
        sta t0+2
        jsl ts_print_value_l
        rts

; ---- the MRO: C3 (U4) ---------------------------------------------------------

; p0 = the MRO of the class being made (the newest hold), whose bases
; (n >= 1: classes or object, no two the same) are in its CL_BASES: C3,
; as CPython's mro(). It merges the bases' MROs (object's: (object,))
; and the bases themselves, each from its head (c3_head): the first head
; in no sequence's tail goes next; none: TypeError, "Cannot create a
; consistent method resolution order (MRO) for bases ...".
; Its holds: the class (c3_h), the sequences T (one tuple of them), the
; MRO R. Everything but the VM registers clobbered.
cl_c3:
        lda f:gc_tmpn
        sec
        sbc #4
        sta f:c3_h
        lda #0
        jsr c3_get              ; t0 = the class, t1 = its bases
        jsr c3_bases
        ldy #4
        lda [t1],y
        sta f:c3_n
        inc a
        jsl tp_new_l            ; T
        jsr fc_hold
        lda #$0000
        sta f:c3_i
@f:     lda f:c3_i              ; T[i]: base i's MRO
        cmp f:c3_n
        bcs @fb
        lda #0
        jsr c3_get
        jsr c3_bases
        lda f:c3_i
        asl a
        asl a
        adc #8
        tay
        lda [t1],y
        sta t2
        iny
        iny
        lda [t1],y
        sta t2+2
        bne @cls
        jsr cl_cellmro          ; a builtin: its chain (object's: (object,))
        lda p0
        sta t2
        lda p0+2
        sta t2+2
        bra @put
@cls:   ldy #CL_MRO
        lda [t2],y
        tax
        ldy #CL_MRO+2
        lda [t2],y
        sta t2+2
        stx t2
@put:   lda f:c3_i
        jsr c3_tput
        lda f:c3_i
        inc a
        sta f:c3_i
        bra @f
@fb:    lda #0                  ; T[n]: the bases
        jsr c3_get
        jsr c3_bases
        lda t1
        sta t2
        lda t1+2
        sta t2+2
        lda f:c3_n
        jsr c3_tput
        lda #1                  ; R: room for all of them, and the class
        sta f:c3_k
        lda #$0000
        sta f:c3_i
@cap:   lda f:c3_i
        cmp f:c3_n
        bcs @alloc
        jsr c3_seq
        ldy #4
        lda [p2],y
        clc
        adc f:c3_k
        sta f:c3_k
        lda f:c3_i
        inc a
        sta f:c3_i
        bra @cap
@alloc: lda f:c3_k
        jsl tp_new_l
        jsr fc_hold
        lda #0                  ; R[0]: the class
        jsr c3_get
        lda t0
        sta t2
        lda t0+2
        sta t2+2
        lda #2
        jsr c3_hold
        ldy #8
        lda t2
        sta [p2],y
        ldy #10
        lda t2+2
        sta [p2],y
        lda #1
        sta f:c3_k
        ldx #$0000              ; every head at its sequence's start
        lda f:c3_n
        asl a
        tay
@hz:    lda #$0000
        sta f:c3_head,x
        inx
        inx
        dey
        dey
        bpl @hz
@round: lda #$0000
        sta f:c3_i
        sta f:c3_j              ; (any sequence left?)
@ci:    lda f:c3_i
        cmp f:c3_n
        beq @try
        bcs @end
@try:   jsr c3_head_cand        ; carry: c3_c = its head
        bcc @next
        lda #1
        sta f:c3_j
        jsr c3_intail
        bcs @next
        lda #2                  ; R[k] = it
        jsr c3_hold
        lda f:c3_k
        asl a
        asl a
        adc #8
        tay
        lda f:c3_c
        sta [p2],y
        iny
        iny
        lda f:c3_c+2
        sta [p2],y
        lda f:c3_k
        inc a
        sta f:c3_k
        jsr c3_advance
        bra @round
@next:  lda f:c3_i
        inc a
        sta f:c3_i
        bra @ci
@end:   lda f:c3_j
        beq @done
        jmp c3_error
@done:  lda #2                  ; R's length: what it holds
        jsr c3_hold
        ldy #4
        lda f:c3_k
        sta [p2],y
        lda p2
        sta p0
        lda p2+2
        sta p0+2
        jsr fc_drop             ; (R and T: the caller stores R at once)
        jmp fc_drop

; p0 = the MRO of the builtin type t2 (a cell): it, then each base
; cl_bparent names (#19.1: ValueError's is ValueError, Exception,
; BaseException, object).
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
cl_cellmro:
        lda t2
        ldy #$0000
@n:     iny
        jsr cl_bparent
        bne @n
        tya
        jsl tp_new_l
        lda t2
        ldy #8
@f:     sta [p0],y
        tax
        lda #$0000
        iny
        iny
        sta [p0],y
        iny
        iny
        txa
        jsr cl_bparent
        bne @f
        rts

; t0 = the class, t1 = its bases.
; Entry A16 I16; exit A16 I16. A, Y clobbered.
c3_bases:
        ldy #CL_BASES
        lda [t0],y
        sta t1
        ldy #CL_BASES+2
        lda [t0],y
        sta t1+2
        rts

; t0 = p2 = cl_c3's hold A (0: the class, 1: T, 2: R).
; Entry A16 I16; exit A16 I16. A, X clobbered.
c3_get:
c3_hold:
        asl a
        asl a
        clc
        adc f:c3_h
        tax
        lda f:gc_tmp,x
        sta t0
        sta p2
        lda f:gc_tmp+2,x
        sta t0+2
        sta p2+2
        rts

; T[A] = t2.
; Entry A16 I16; exit A16 I16. A, X, Y, t0, p2 clobbered.
c3_tput:
        pha
        lda #1
        jsr c3_hold
        pla
        asl a
        asl a
        adc #8
        tay
        lda t2
        sta [p2],y
        iny
        iny
        lda t2+2
        sta [p2],y
        rts

; p2 = T[A] (a sequence).
; Entry A16 I16; exit A16 I16. A, X, Y, t0 clobbered.
c3_seq:
        pha
        lda #1
        jsr c3_hold
        pla
        asl a
        asl a
        adc #8
        tay
        lda [t0],y
        sta p2
        iny
        iny
        lda [t0],y
        sta p2+2
        rts

; Carry set and c3_c = sequence c3_i's head, when it has one left.
; Entry A16 I16; exit A16 I16. A, X, Y, t0, t2, p2 clobbered.
c3_head_cand:
        lda f:c3_i
        jsr c3_headat
        bcc @x
        lda t2
        sta f:c3_c
        lda t2+2
        sta f:c3_c+2
@x:     rts
; Carry set and t2 = sequence A's head, when it has one left.
; Entry A16 I16; exit A16 I16. A, X, Y, t0, p2 clobbered.
c3_headat:
        pha
        jsr c3_seq
        pla
        asl a
        tax
        lda f:c3_head,x
        ldy #4
        cmp [p2],y
        bcs @no
        asl a
        asl a
        adc #8
        tay
        lda [p2],y
        sta t2
        iny
        iny
        lda [p2],y
        sta t2+2
        sec
        rts
@no:    clc
        rts

; Carry set when c3_c is in some sequence's tail (past its head).
; Entry A16 I16; exit A16 I16. A, X, Y, t0, p2, m0 clobbered.
c3_intail:
        lda #$0000
@s:     cmp f:c3_n
        beq @go
        bcs @no
@go:    pha
        jsr c3_seq
        lda 1,s
        asl a
        tax
        lda f:c3_head,x
        inc a                   ; m0: past the head
        sta m0
@m:     lda m0
        ldy #4
        cmp [p2],y
        bcs @nexts
        asl a
        asl a
        adc #8
        tay
        lda [p2],y
        cmp f:c3_c
        bne @nm
        iny
        iny
        lda [p2],y
        cmp f:c3_c+2
        beq @yes
@nm:    inc m0
        bra @m
@nexts: pla
        inc a
        bra @s
@yes:   pla
        sec
        rts
@no:    clc
        rts

; Each sequence whose head is c3_c moves past it.
; Entry A16 I16; exit A16 I16. A, X, Y, t0, p2 clobbered.
c3_advance:
        lda #$0000
@s:     cmp f:c3_n
        beq @go
        bcs @x
@go:    pha
        jsr c3_seq
        lda 1,s
        asl a
        tax
        lda f:c3_head,x
        ldy #4
        cmp [p2],y
        bcs @n
        asl a
        asl a
        adc #8
        tay
        lda [p2],y
        cmp f:c3_c
        bne @n
        iny
        iny
        lda [p2],y
        cmp f:c3_c+2
        bne @n
        lda 1,s
        asl a
        tax
        lda f:c3_head,x
        inc a
        sta f:c3_head,x
@n:     pla
        inc a
        bra @s
@x:     rts

; TypeError: Cannot create a consistent method resolution order (MRO)
; for bases A, B: the heads left, each once, in order. Never returns.
c3_error:
        jsl ts_err_begin_l
        ldx #ec_mro & $FFFF
        jsl ts_puts_fc
        lda #$0000
        sta f:c3_i
        sta f:c3_j              ; (names printed so far)
@h:     lda f:c3_i
        cmp f:c3_n
        beq @go
        bcs @x
@go:    jsr c3_head_cand        ; c3_c: its head
        bcc @next
        lda #$0000              ; a sequence before it with that head?
        pha
@b:     lda 1,s
        cmp f:c3_i
        beq @new
        jsr c3_headat
        bcc @bn
        lda t2
        cmp f:c3_c
        bne @bn
        lda t2+2
        cmp f:c3_c+2
        bne @bn
        pla                     ; (printed already)
        bra @next
@bn:    lda 1,s
        inc a
        sta 1,s
        bra @b
@new:   pla
        lda f:c3_j
        beq @first
        ldx #ec_comma & $FFFF
        jsl ts_puts_fc
@first: lda #1
        sta f:c3_j
        lda f:c3_c
        sta p2
        lda f:c3_c+2
        sta p2+2
        jsr cl_putcls
@next:  lda f:c3_i
        inc a
        sta f:c3_i
        bra @h
@x:     jml ts_err_end_l

; ---- isinstance, issubclass, type() (U4) --------------------------------------

; Carry set when the class r0 is the class t1 or under it: object is
; everything's; a class's MRO says; a builtin type's chain is data
; (cl_bparent). t0, t1 kept.
; Entry A16 I16; exit A16 I16. A, X, Y, p2 clobbered.
cl_isa:
        lda t1+2
        bne @hb
        lda t1
        cmp #C_BUILTIN+4*BI_OBJECT
        beq @yes
@hb:    lda r0+2
        bne @heap
        lda t1+2                ; a builtin type: not under a class
        bne @no
        lda r0
@w:     cmp t1
        beq @yes
        jsr cl_bparent
        bne @w
@no:    clc
        rts
@yes:   sec
        rts
@heap:  sta p2+2                ; a class: its MRO
        lda r0
        sta p2
        ldy #CL_MRO
        lda [p2],y
        tax
        ldy #CL_MRO+2
        lda [p2],y
        sta p2+2
        stx p2
        ldy #4
        lda [p2],y
        asl a
        asl a
        adc #8
        sta m0                  ; (the end)
        ldy #8
@m:     cpy m0
        bcs @no
        lda [p2],y
        cmp t1
        bne @n
        iny
        iny
        lda [p2],y
        cmp t1+2
        beq @yes
        dey
        dey
@n:     iny
        iny
        iny
        iny
        bra @m

; A = the builtin type A's base (the hierarchy as data: an exception
; class's ex_parent, BaseException's object; bool's int; every other
; type's object); object's: 0, Z set.
; Entry A16 I16; exit A16 I16, Z as A. X clobbered.
cl_bparent:
        cmp #C_BUILTIN+4*BI_OBJECT
        beq @none
        cmp #C_EXC
        bcc @nexc
        cmp #C_EXC+EX_N*4
        bcs @obj
        sec
        sbc #C_EXC
        lsr a
        lsr a
        tax
        lda f:ex_parent,x
        and #$00FF
        cmp #$00FF
        beq @obj
        asl a
        asl a
        adc #C_EXC
        rts
@nexc:  cmp #C_BUILTIN+4*BI_BOOL
        bne @obj
        lda #C_BUILTIN+4*BI_INT
        rts
@obj:   lda #C_BUILTIN+4*BI_OBJECT
        rts
@none:  lda #$0000
        rts

; Carry set when t0 is a class: a TY_CLASS, or a type cell.
; Entry A16 I16; exit A16 I16. A, X, p2 clobbered.
cl_isclass:
        lda t0+2
        bne @heap
        lda t0
        jsl ty_is_type_l
        rts
@heap:  sta p2+2
        lda t0
        sta p2
        and #$0003
        bne @no
        lda [p2]
        and #$00FF
        cmp #TY_CLASS
        beq @y
@no:    clc
        rts
@y:     sec
        rts

; issubclass(cls, classinfo): classinfo a class or a tuple of them,
; nested; CPython's TypeErrors.
bi_issubclass:
        ldx #2
        ldy #2
        jsl bi_nargs_l
        lda #0
        jsr fc_arg
        jsr cl_isclass
        bcs @ok
        ldx #ec_sub1 & $FFFF
        jml ts_raise_fc_l
@ok:    lda t0
        sta r0
        lda t0+2
        sta r0+2
        lda #1
        jsr fc_arg
        lda t0
        sta t1
        lda t0+2
        sta t1+2
        jsr cl_subcheck
        jmp fc_ret_bool
; Carry set when the class r0 is t1 (a class, or a tuple of them,
; nested) or under it. Recursive (RecursionError when too deep).
cl_subcheck:
        tsc
        cmp #TS_STACK_LOW
        bcs @room
        ldx #ec_isdepth & $FFFF
        jml ts_raise_fc_l
@room:  lda t1
        sta t0
        lda t1+2
        sta t0+2
        jsr cl_isclass
        bcc @tup
        jmp cl_isa
@tup:   lda t1+2
        beq @bad
        sta p2+2
        lda t1
        sta p2
        and #$0003
        bne @bad
        lda [p2]
        and #$00FF
        cmp #TY_TUPLE
        beq @t
@bad:   ldx #ec_sub2 & $FFFF
        jml ts_raise_fc_l
@t:     lda t1+2
        pha
        lda t1
        pha                     ; 3,s: the tuple
        lda #$0000
        pha                     ; 1,s: the index
@l:     lda 3,s
        sta p2
        lda 5,s
        sta p2+2
        ldy #4
        lda [p2],y
        cmp 1,s
        beq @none
        lda 1,s
        asl a
        asl a
        adc #8
        tay
        lda [p2],y
        sta t1
        iny
        iny
        lda [p2],y
        sta t1+2
        jsr cl_subcheck
        bcs @found
        lda 1,s
        inc a
        sta 1,s
        bra @l
@found: pla
        pla
        pla
        sec
        rts
@none:  pla
        pla
        pla
        clc
        rts

; type(name, bases, dict): a class, as a class statement makes one: the
; dict copied (and '__module__' '__main__' when it has none), its
; __qualname__ its name.
bi_type3:
        lda #0                  ; CPython's checks, in order
        ldx #TY_STR
        jsr t3_check
        lda #1
        ldx #TY_TUPLE
        jsr t3_check
        lda #2
        ldx #TY_DICT
        jsr t3_check
        lda bi_args             ; the dict copied (dict.copy, its one
        pha                     ; argument the dict)
        clc
        adc #8
        sta bi_args
        lda #1
        sta bi_argc
        jsl dm_copy_l
        pla
        sta bi_args
        lda #3
        sta bi_argc
        ldy #8                  ; (in the dict's place: rooted)
        lda r0
        sta [bi_args],y
        ldy #10
        lda r0+2
        sta [bi_args],y
        lda f:cn_first          ; '__module__' there?
        clc
        adc #CN_MODULE
        sta err_name
        lda #2
        jsr fc_arg
        lda t0
        sta t1
        lda t0+2
        sta t1+2
        lda err_name
        jsl nm_str_l
        jsr fc_hold
        lda p0
        sta t0
        lda p0+2
        sta t0+2
        jsr cl_dget
        bcs @has
        jsl md_modname_l        ; t2 = the caller's module's __name__ (T6a
        lda r0                  ; U6b: 'builtins' when it has none)
        sta p0
        sta t2
        lda r0+2
        sta p0+2
        sta t2+2
        jsr fc_hold
        lda #2
        jsr fc_arg              ; t0 = the dict, t1 = the key
        lda f:gc_tmpn
        tax
        lda f:gc_tmp-8,x
        sta t1
        lda f:gc_tmp-6,x
        sta t1+2
        jsl dict_set_l
        jsr fc_drop
@has:   jsr fc_drop
        jmp bi_mkclass
; TypeError: type.__new__() argument A+1 must be X, not Y, unless
; argument A is of heap type X.
t3_check:
        phx
        pha
        jsr fc_arg
        lda t0+2
        beq @bad
        lda t0
        and #$0003
        bne @bad
        lda [t0]
        and #$00FF
        cmp 3,s
        bne @bad
        pla
        plx
        rts
@bad:   lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        pla
        cmp #1
        bcc @a1
        beq @a2
        ldx #ec_t3c & $FFFF
        jml ts_raise_fc_l
@a1:    ldx #ec_t3a & $FFFF
        jml ts_raise_fc_l
@a2:    ldx #ec_t3b & $FFFF
        jml ts_raise_fc_l

; r0 = a new str, the __qualname__ of the code p1 (calls.s fn_qual's,
; printed into the capture: no capture is open when a frame runs, #5.2).
; Entry A16 I16; exit A16 I16. A, X, Y, p0, p2 clobbered.
cl_qualstr:
        stz cap_n
        lda ts_flags
        ora #TSF_CAPTURE
        sta ts_flags
        jsl fn_qual_l
        lda ts_flags
        and #$FFFF-TSF_CAPTURE
        sta ts_flags
        jsl ts_str_cap_l
        rts

; t1 = the newest hold (A back: hd_t0's way), the class being made.
; Entry A16 I16; exit A16 I16. A, X clobbered.
fc_hd_t1_class:
        lda f:gc_tmpn
        tax
        lda f:gc_tmp-4,x
        sta t1
        lda f:gc_tmp-2,x
        sta t1+2
        rts

; The class t1's field Y = t0.
; Entry A16 I16; exit A16 I16. A clobbered.
cl_put_t0:
        lda t0
        sta [t1],y
        iny
        iny
        lda t0+2
        sta [t1],y
        rts

; The class being made (the newest hold)'s field X = argument A.
; Entry A16 I16; exit A16 I16. A, X, Y, t0, t1 clobbered.
cl_put_arg:
        phx
        jsr fc_arg
        jsr fc_hd_t1_class
        ply
        bra cl_put_t0

; ---- a class's attributes ---------------------------------------------------

; Carry set and r0 = the attribute err_name of the class t0, as its MRO
; has it (each class's namespace in turn; object has none yet); carry
; clear when none has it. t0 kept.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
cl_find:
        lda t0+2                ; (the key, made and held for the search)
        pha
        lda t0
        pha
        lda err_name
        jsl nm_str_l
        jsr fc_hold
        pla
        sta t0
        pla
        sta t0+2
        jsr cl_findk
        php
        jsr fc_drop
        plp
        rts
; ...with the key the newest hold already (cl_method: one key for the
; whole lookup; it is err_name's str). t0 kept. A (class, err_name) the
; attribute cache has (ca_*) is answered without the walk; a walk's
; answer goes in it.
cl_findk:
        jsr ca_look
        beq @walk
        lsr a                   ; (1: found, r0 the value; 2: none)
        rts
@walk:  lda t0+2
        pha
        lda t0
        pha                     ; 5,s: the class
        lda #$0000
        pha                     ; 1,s: the MRO's index
@l:     lda 3,s
        sta p2
        lda 5,s
        sta p2+2
        ldy #CL_MRO
        lda [p2],y
        tax
        ldy #CL_MRO+2
        lda [p2],y
        sta p2+2
        stx p2
        ldy #4
        lda 1,s
        cmp [p2],y
        bcs @none
        asl a
        asl a
        adc #8
        tay
        lda [p2],y
        sta t1
        iny
        iny
        lda [p2],y
        beq @next               ; (object)
        sta t1+2
        ldy #CL_DICT            ; its namespace
        lda [t1],y
        tax
        ldy #CL_DICT+2
        lda [t1],y
        sta t1+2
        stx t1
        lda f:gc_tmpn           ; t0 = the key
        tax
        lda f:gc_tmp-4,x
        sta t0
        lda f:gc_tmp-2,x
        sta t0+2
        jsr cl_dget
        bcs @found
@next:  lda 1,s
        inc a
        sta 1,s
        bra @l
@none:  clc
@found: pla
        pla
        sta t0
        pla
        sta t0+2
        jmp ca_put

; The attribute cache's slot for (the class t0, err_name): X, 4 bytes a
; slot; emptied first when a class's namespace was written, a class made
; or a collection run since it was filled.
; Entry A16 I16; exit A16 I16. A, X clobbered.
ca_slot:
        lda f:ca_ok
        beq @new
        lda f:gc_count
        cmp f:ca_gc
        bne @new
        lda f:gc_count+2
        cmp f:ca_gc+2
        bne @new
@s:     lda t0
        lsr a
        lsr a
        eor t0+2
        eor err_name
        and #CA_N-1
        asl a
        asl a
        tax
        rts
@new:   lda f:gc_count
        sta f:ca_gc
        lda f:gc_count+2
        sta f:ca_gc+2
        lda #$0001
        sta f:ca_ok
        ldx #(CA_N-1)*4
        lda #$0000
@z:     sta f:ca_cls+2,x        ; (high word 0: no class's)
        dex
        dex
        dex
        dex
        bpl @z
        bra @s

; A = 1 and r0 = what the walk for (t0, err_name) found, 2 when it found
; none, as the cache has it; 0 (Z set) when the cache hasn't it.
; Entry A16 I16; exit A16 I16. A, X clobbered.
ca_look:
        jsr ca_slot
        lda f:ca_cls+2,x
        cmp t0+2
        bne @no
        lda f:ca_cls,x
        cmp t0
        bne @no
        lda f:ca_nm,x
        and #$7FFF
        cmp err_name
        bne @no
        lda f:ca_nm,x
        bmi @yes
        lda #$0002
        rts
@yes:   lda f:ca_val,x
        sta r0
        lda f:ca_val+2,x
        sta r0+2
        lda #$0001
        rts
@no:    lda #$0000
        rts

; The walk's answer for (t0, err_name) into the cache: carry set and r0
; (found), or carry clear (none); both kept.
; Entry A16 I16; exit A16 I16. A, X clobbered.
ca_put:
        php
        jsr ca_slot
        lda t0
        sta f:ca_cls,x
        lda t0+2
        sta f:ca_cls+2,x
        lda err_name
        plp
        php
        bcc @none
        ora #$8000
        sta f:ca_nm,x
        lda r0
        sta f:ca_val,x
        lda r0+2
        sta f:ca_val+2,x
        plp
        rts
@none:  sta f:ca_nm,x
        plp
        rts

; r0 = the attribute err_name of the class t0 (methods.s mt_data):
; __name__, __qualname__, __bases__ and __mro__ its own; the rest along
; its MRO; __doc__ None when none has one; else AttributeError.
cl_getattr:
        jsr cl_field            ; one of its own?
        bcc @mro
        lda [t0],y
        sta r0
        iny
        iny
        lda [t0],y
        sta r0+2
        rts
@mro:   lda f:cn_first          ; __class__: type, as a builtin type's,
        clc                     ; even when its body binds one (type's
        adc #CN_CLASS           ; is a data descriptor: T6a U10, U11)
        cmp err_name
        bne @nc
        lda #C_BUILTIN+4*BI_TYPE
        sta r0
        stz r0+2
        rts
@nc:    jsr cl_find
        bcc @nf
        jmp cl_classdesc
@nf:
        lda f:cn_first          ; mro(): prelude.s <mro>, bound to it
        clc
        adc #CN_MROF
        cmp err_name
        bne @ndoc
        lda #PL_MRO
        jsl gn_load_l
        lda f:pl_tab+PL_MRO*4
        sta r0
        lda f:pl_tab+PL_MRO*4+2
        sta r0+2
        jmp cl_bind
@ndoc:  lda f:cn_first          ; __doc__: None, as type's
        clc
        adc #CN_DOC
        cmp err_name
        bne @ndict
        jsl ret_none_l
@x:     rts
@ndict: clc                     ; __dict__: a snapshot (#31.2)
        adc #CN_DICT-CN_DOC
        cmp err_name
        bne @nod
        jmp cl_dsnap
@nod:   jsr dn_objattr          ; object's own __eq__ ... (U9b)
        bcc cl_noattr
        sta r0
        stz r0+2
        rts
; AttributeError: type object 'C' has no attribute 'x' (t0, err_name).
cl_noattr:
        ldy #CL_NAME
        lda [t0],y
        sta err_b
        ldy #CL_NAME+2
        lda [t0],y
        sta err_b+2
        ldx #ec_clsattr & $FFFF
        jml ts_raise_fc_l

; Carry set and Y = the field when err_name names one of a class's own
; (__name__, __qualname__, __bases__, __mro__); A = which (0-3).
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
cl_field:
        ldy #CL_NAME
        lda err_name
        cmp f:nm_xname
        beq @y
        sec
        sbc f:cn_first
        sec
        sbc #CN_QUAL
        cmp #3
        bcs @no
        asl a
        asl a
        adc #CL_QUAL
        tay
@y:     sec
        rts
@no:    clc
        rts

; The class t0's attribute err_name = t1 (methods.s op_store_attr; both
; on the stack): __name__ and __qualname__ take a str; __bases__ and
; __mro__ are read-only (until U4); the rest go in its namespace.
cl_setattr:
        lda [t0]
        and #$00FF
        cmp #TY_EXC             ; an exception: into its dict, but its own
        bne @ne                 ; fields (U15)
        jsr ex_nofield
        bra @in
@ne:    cmp #TY_INST
        bne @cls
@in:    jmp cl_isetattr
@cls:   jsr cl_field
        bcs @f
        jmp @ns
@f:     cpy #CL_QUAL+4
        bcs @ro
        lda t1+2                ; a str?
        beq @nstr
        sta p2+2
        lda t1
        sta p2
        and #$0003
        bne @nstr
        lda [p2]
        and #$00FF
        cmp #TY_STR
        bne @nstr
        lda t1
        sta [t0],y
        iny
        iny
        lda t1+2
        sta [t0],y
        rts
@nstr:  jmp cl_namestr
@ro:    cpy #CL_MRO             ; __mro__: not writable; __bases__: a
        bne @bs                 ; non-empty tuple, and then a deviation
        jmp cl_mro_ro
@bs:
        lda t1+2
        beq @nt
        sta p2+2
        lda t1
        sta p2
        and #$0003
        bne @nt
        lda [p2]
        and #$00FF
        cmp #TY_TUPLE
        bne @nt
        ldy #4
        lda [p2],y
        beq @empty
        ldx #ec_setbases & $FFFF
        jml ts_raise_fc_l
@nt:    jsl ts_err_begin_l      ; can only assign tuple to C.__bases__,
        ldx #ec_bases1 & $FFFF  ; not int
        jsl ts_puts_fc
        bra @bmsg
@empty: jsl ts_err_begin_l      ; ... non-empty tuple to C.__bases__, not ()
        ldx #ec_bases0 & $FFFF
        jsl ts_puts_fc
        jsr cl_putname_t0
        ldx #ec_basese & $FFFF
        jsl ts_puts_fc
        jml ts_err_end_l
@bmsg:  jsr cl_putname_t0
        ldx #ec_basesof & $FFFF
        jsl ts_puts_fc
        lda t1
        sta t0
        lda t1+2
        sta t0+2
        jsl ts_typename_l
        jsl ts_puts_l
        jml ts_err_end_l
@ns:    lda f:cn_first          ; __module__: kept for printing too
        clc
        adc #CN_MODULE
        cmp err_name
        bne @nmod
        ldy #CL_MODULE
        lda t1
        sta [t0],y
        iny
        iny
        lda t1+2
        sta [t0],y
@nmod:  lda t1                  ; t2 = the value, t1 = the key, t0 = its
        sta t2                  ; namespace
        lda t1+2
        sta t2+2
        lda t0+2
        pha
        lda t0
        pha
        lda err_name
        jsl nm_str_l
        jsr fc_hold
        pla
        sta t3
        pla
        sta t3+2
        jsr cl_nsset            ; (the epoch: #15.2, #29.1)
        jmp fc_drop

; AttributeError: attribute '__mro__' of 'type' objects is not writable.
cl_mro_ro:
        ldx #ec_mroro & $FFFF
        jml ts_raise_fc_l

; Print the name of the class t0. t0 kept.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
cl_putname_t0:
        lda t0+2
        pha
        lda t0
        pha
        ldy #CL_NAME
        lda [t0],y
        tax
        ldy #CL_NAME+2
        lda [t0],y
        sta t0+2
        stx t0
        jsl ts_print_value_l
        pla
        sta t0
        pla
        sta t0+2
        rts

; TypeError: can only assign string to C.__name__, not 'int' (t0 the
; class, t1 the value, Y = its field). Never returns.
cl_namestr:
        phy
        jsl ts_err_begin_l
        ldx #ec_cnas0 & $FFFF
        jsl ts_puts_fc
        ldy #CL_NAME
        lda [t0],y
        tax
        ldy #CL_NAME+2
        lda [t0],y
        sta t0+2
        stx t0
        jsl ts_print_value_l
        ldx #ec_cnas1 & $FFFF    ; .__name__ / .__qualname__
        pla
        cmp #CL_NAME
        beq @n
        ldx #ec_cnas2 & $FFFF
@n:     jsl ts_puts_fc
        lda t1
        sta t0
        lda t1+2
        sta t0+2
        jsl ts_typename_l
        jsl ts_puts_l
        lda #$27
        jsl ts_putc_l
        jml ts_err_end_l

; del C.x (t0 the class): out of its namespace; AttributeError when it
; isn't there.
cl_delattr:
        lda [t0]
        and #$00FF
        cmp #TY_EXC             ; (as cl_setattr's)
        bne @ne
        jsr ex_nofield
        bra @in
@ne:    cmp #TY_INST
        bne @cls
@in:    jmp cl_idelattr
@cls:   jsr cl_field
        bcc @nf
        cpy #CL_MRO
        bne @imm
        jmp cl_mro_ro
@nf:    lda f:cn_first          ; __module__, __doc__: not either (#16.5)
        clc
        adc #CN_MODULE
        cmp err_name
        beq @imm
        clc
        adc #CN_DOC-CN_MODULE
        cmp err_name
        bne @ns
@imm:   jsl ts_err_begin_l      ; TypeError: cannot delete '__name__'
        ldx #ec_del0 & $FFFF    ; attribute of immutable type 'C'
        jsl ts_puts_fc
        lda err_name
        jsl ts_putname_l
        ldx #ec_del1 & $FFFF
        jsl ts_puts_fc
        jsr cl_putname_t0
        lda #$27
        jsl ts_putc_l
        jml ts_err_end_l
@ns:    lda t0+2
        pha
        lda t0
        pha
        lda err_name
        jsl nm_str_l
        jsr fc_hold
        lda 1,s
        sta t3
        lda 3,s
        sta t3+2
        stz t2                  ; (no new value)
        stz t2+2
        jsr cl_bumpw            ; (a class's namespace written: #15.2, #29.1)
        lda 1,s
        sta p2
        lda 3,s
        sta p2+2
        ldy #CL_DICT
        lda [p2],y
        sta t3
        ldy #CL_DICT+2
        lda [p2],y
        sta t3+2
        lda p0
        sta t0
        lda p0+2
        sta t0+2
        jsl ht_del_l
        pla
        sta t0
        pla
        sta t0+2
        php
        jsr fc_drop
        plp
        bcs @x
        jmp cl_noattr
@x:     rts

; ---- instances (U3) ----------------------------------------------------------

; Call the class t0 (vm.s vm_call_obj; bi_* the call's): a new instance in
; the callee's slot; then, when its MRO has an __init__ (a Python
; function), carry set and p1 = its code, the call made its: the function
; in a slot above the instance, the instance its first argument, and the
; caller's FR_KIND FRK_INIT (dn_ret: the instance is the call's value).
; Carry clear and r0 = the instance when there is none (no arguments,
; then: CPython's "C() takes no arguments").
cl_call:
        jsr cl_callee           ; an exception class's: an exception, its
        jsr cl_isexc            ; args the call's (U15)
        bcc @inst
        lda bi_argc
        ldx #0
        jsr cl_excargs
        bra @made
@inst:  lda #IN_SIZE
        ldx #TY_INST
        jsl ts_alloc_l
        jsr cl_callee
        ldy #IN_CLASS
        lda t0
        sta [p0],y
        iny
        iny
        lda t0+2
        sta [p0],y
        lda #$0000
        ldy #IN_DICT
        sta [p0],y
        iny
        iny
        sta [p0],y
@made:  lda f:bi_base           ; the instance in the callee's slot (the
        sta p2                  ; class: reached through it)
        lda f:bi_base+2
        sta p2+2
        lda p0
        sta [p2]
        sta r0
        lda p0+2
        ldy #2
        sta [p2],y
        sta r0+2
        lda f:cn_first          ; its __init__?
        clc
        adc #CN_INIT
        sta err_name
        lda r0+2
        pha
        lda r0
        pha                     ; 1,s: the instance
        jsr cl_find
        bcs @init
        pla
        sta r0
        pla
        sta r0+2
        lda [r0]                ; none: an exception takes any arguments
        and #$00FF              ; but keywords (BaseException's)
        cmp #TY_EXC
        bne @ne
        lda f:bi_kwc
        beq @x
        jmp cl_nokw
@ne:    lda bi_argc             ; an instance no arguments
        ora f:bi_kwc
        beq @x
        jmp cl_noargs
@x:     clc
        rts
@init:  lda r0                  ; t2 = __init__
        sta t2
        lda r0+2
        sta t2+2
        jsr cl_isfunc
        bcs @fn
        ldx #ec_initfn & $FFFF  ; (a staticmethod's and the rest: U6)
        jml ts_raise_fc_l
@fn:    lda f:bi_base           ; the arguments: on the stack, or (CALL_EX)
        clc                     ; in a tuple
        adc #4
        cmp bi_args
        beq @stack
        jmp cl_call_tuple
@stack: lda vm_sp               ; up two cells (CO_SPARE)
        sec
        sbc bi_args
        tay
@up:    tya
        beq @in
        dey
        dey
        lda [bi_args],y
        iny
        iny
        iny
        iny
        iny
        iny
        iny
        iny
        sta [bi_args],y
        dey
        dey
        dey
        dey
        dey
        dey
        dey
        dey
        bra @up
@in:    lda vm_sp
        clc
        adc #8
        sta vm_sp
        ldy #0                  ; [function, instance] where they were
        lda t2
        sta [bi_args],y
        ldy #2
        lda t2+2
        sta [bi_args],y
        pla
        ldy #4
        sta [bi_args],y
        pla
        ldy #6
        sta [bi_args],y
        lda bi_args             ; the call is the function's now
        sta f:bi_base
        clc
        adc #4
        sta bi_args
; ...its frame next: the caller waits for an __init__ (t2's code to p1).
cl_initgo:
        inc bi_argc
        lda #FRK_INIT           ; (written into the caller once the push
        sta f:fr_knext          ; succeeds: vm.s, #14.1)
        ldy #FN_CODE
        lda [t2],y
        sta p1
        ldy #FN_CODE+2
        lda [t2],y
        sta p1+2
        sec
        rts

; cl_call's for CALL_EX's arguments, in a tuple at bi_args (in the slot
; above the callee's, the keywords' names in the one above it if there
; are any): a new tuple of the instance and them in that slot, the
; function in the one below it, the names moved up a slot.
; Entry: 1,s the instance (cl_call's), t2 the function.
cl_call_tuple:
        lda bi_argc
        clc
        adc f:bi_kwc
        inc a
        jsl tp_new_l            ; (the old tuple stays rooted meanwhile)
        pla                     ; [0]: the instance
        ldy #8
        sta [p0],y
        pla
        ldy #10
        sta [p0],y
        lda bi_argc             ; the rest: the old one's cells
        clc
        adc f:bi_kwc
        asl a
        asl a
        tax                     ; X: bytes to copy
        ldy #0
@c:     txa
        beq @cd
        lda [bi_args],y
        pha
        tya
        clc
        adc #12
        sta m0
        pla
        phy
        ldy m0
        sta [p0],y
        ply
        iny
        iny
        dex
        dex
        bra @c
@cd:    lda f:bi_kwc            ; the names up a slot
        beq @nn
        lda vm_sp
        sec
        sbc #4
        sta p2
        lda vm_sp+2
        sta p2+2
        lda [p2]
        ldy #4
        sta [p2],y
        ldy #2
        lda [p2],y
        ldy #6
        sta [p2],y
@nn:    lda vm_sp
        clc
        adc #4
        sta vm_sp
        lda f:bi_base           ; the function above the instance, the
        clc                     ; tuple above it
        adc #4
        sta f:bi_base
        sta p2
        lda f:bi_base+2
        sta p2+2
        lda t2
        sta [p2]
        lda t2+2
        ldy #2
        sta [p2],y
        lda p0
        ldy #4
        sta [p2],y
        clc
        adc #8
        sta bi_args
        lda p0+2
        ldy #6
        sta [p2],y
        sta bi_args+2
        jmp cl_initgo

; Carry set when t2 is a Python function.
; Entry A16 I16; exit A16 I16. A clobbered.
cl_isfunc:
        lda t2+2
        beq @no
        lda t2
        and #$0003
        bne @no
        lda [t2]
        and #$00FF
        cmp #TY_FUNC
        beq @y
@no:    clc
        rts
@y:     sec
        rts

; TypeError: C() takes no arguments (the instance r0's class); cl_nokw:
; C() takes no keyword arguments (U15). Never returns.
cl_noargs:
        jsr cl_cnot
        ldx #ec_noargs & $FFFF
        jsl ts_puts_fc
        jml ts_err_end_l
cl_nokw:
        jsr cl_cnot
        ldx #ec_nokwc & $FFFF
        jsl ts_puts_fc
        jml ts_err_end_l
cl_cnot:
        jsl ts_err_begin_l
        ldx #ec_typeerr & $FFFF
        jsl ts_puts_fc
        jmp cl_putname

; t0 = p2 = the class in the callee's slot (bi_base).
; Entry A16 I16; exit A16 I16. A, Y clobbered.
cl_callee:
        lda f:bi_base
        sta p2
        lda f:bi_base+2
        sta p2+2
        lda [p2]
        sta t0
        ldy #2
        lda [p2],y
        sta t0+2
        sta p2+2
        lda t0
        sta p2
        rts

; Carry set when the class p2 (a TY_CLASS) is an exception class: a
; builtin one in its MRO (U15).
; Entry A16 I16; exit A16 I16. A, X, Y, p2, m0 clobbered.
cl_isexc:
        ldy #CL_MRO
        lda [p2],y
        tax
        ldy #CL_MRO+2
        lda [p2],y
        sta p2+2
        stx p2
        ldy #4
        lda [p2],y
        asl a
        asl a
        adc #8
        sta m0                  ; (its end)
        ldy #8
@l:     cpy m0
        bcs @no
        iny
        iny
        lda [p2],y              ; (a class's own: not a builtin)
        dey
        dey
        ora #$0000
        bne @n
        lda [p2],y
        cmp #C_EXC
        bcc @n
        cmp #C_EXC+EX_N*4
        bcc @yes
@n:     iny
        iny
        iny
        iny
        bra @l
@yes:   sec
        rts
@no:    clc
        rts

; p0 = a new exception of the class t0 (an exception class of its own),
; its args the A cells at bi_args + X bytes, as BaseException's __new__
; makes them from a call's positional arguments (U15). t0 kept.
; Entry A16 I16; exit A16 I16. A, X, Y, r0, m0 clobbered.
cl_excargs:
        pha
        lda t0+2
        pha
        lda t0
        pha
        lda 5,s
        jsr cl_argtup
        lda p0
        sta t0
        lda p0+2
        sta t0+2
        jsr fc_hold
        lda 1,s                 ; the class (its low word, then its high)
        jsr ex_new
        pla
        sta t0
        pla
        sta t0+2
        ldy #EX_CLASS+2
        sta [p0],y
        pla
        jmp fc_drop

; p0 = a new tuple of the A cells at bi_args + X bytes.
; Entry A16 I16; exit A16 I16. A, X, Y, m0 clobbered.
cl_argtup:
        phx
        pha
        jsl tp_new_l
        pla
        asl a
        asl a
        clc
        adc 1,s
        sta m0                  ; (where they end)
        plx
        ldy #8
@c:     cpx m0
        beq @x
        phy
        txy
        lda [bi_args],y
        ply
        sta [p0],y
        inx
        inx
        iny
        iny
        bra @c
@x:     rts

; t0 = r0 = a new exception of the class t0, raised as a class (exc.s
; ex_inst: called with no arguments), carry set; carry clear and A = 0
; when t0 is no exception class, A = 1 when its __init__ is its own (a
; frame: unwind.s op_raise has the prelude call it, U15b).
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
cl_excraise:
        lda t0
        sta p2
        lda t0+2
        sta p2+2
        jsr cl_isexc
        bcc @x
        lda f:cn_first
        clc
        adc #CN_INIT
        sta err_name
        jsr cl_find
        bcc @mk
        lda #1
        clc
        rts
@mk:    lda #0
        tax
        jsr cl_excargs
        lda p0
        sta t0
        sta r0
        lda p0+2
        sta t0+2
        sta r0+2
        sec
        rts
@x:     lda #0
        rts

; Print the name of r0's class (an instance's; object's: "object").
; Entry A16 I16; exit A16 I16. A, X, Y, t0, p2 clobbered.
cl_putname:
        ldy #IN_CLASS+2
        lda [r0],y
        beq @obj
        sta t0+2
        ldy #IN_CLASS
        lda [r0],y
        sta t0
        ldy #CL_NAME
        lda [t0],y
        tax
        ldy #CL_NAME+2
        lda [t0],y
        sta t0+2
        stx t0
        jsl ts_print_value_l
        rts
@obj:   ldx #ec_object & $FFFF
        jsl ts_puts_fc
        rts

; A dunder's frame returned t0 into a caller waiting with a kind (vm.s
; op_return; the caller's registers back, vm_ip past its op): the one
; place its result is seen to (#5.1). Its kind goes; each kind's raise
; is looked up at the op's start (#10). U3: FRK_INIT, the instance
; already the call's value: the result must be None.
dn_ret:
        ldy #FR_KIND
        lda [vm_fp],y
        tax
        lda #$0000
        sta [vm_fp],y
        cpx #FRK_BINI           ; BINARY's (dunders.s; carry set: the next
        bcc @nbin               ; dunder's frame is ready)
        jmp dn_binret
@nbin:  cpx #FRK_PROPM          ; LOAD_METHOD's property: its value, then
        bne @np                 ; a NULL self
        lda t0
        sta [vm_sp]
        ldy #2
        lda t0+2
        sta [vm_sp],y
        lda #$0000
        ldy #4
        sta [vm_sp],y
        ldy #6
        sta [vm_sp],y
        lda vm_sp
        clc
        adc #8
        sta vm_sp
        clc
        rts
@np:    cpx #FRK_DROPA          ; a setter's or deleter's: it goes
        bne @init
        clc
        rts
@init:  lda t0+2                ; FRK_INIT: None, and nothing to push
        bne @notnone
        lda t0
        cmp #C_NONE
        bne @notnone
        clc
        rts
@notnone:
        lda vm_ip               ; (the call's start: every call op is
        sec                     ; OPL_CALL long, #16.6)
        sbc #OPL_CALL
        sta vm_ip
        lda t0
        sta err_b
        lda t0+2
        sta err_b+2
        ldx #ec_initnone & $FFFF
        jml ts_raise_fc_l

; r0 = the attribute err_name of the instance or bound method t0
; (methods.s mt_data): an instance's __class__ and __dict__, then its
; own, then its class's along the MRO (a function bound to it); a bound
; method's __self__ and __func__, then its function's (__name__ ...).
; AttributeError otherwise.
cl_instattr:
        lda [t0]
        and #$00FF
        cmp #TY_DESCR
        bne @ndesc
        jmp cl_descattr
@ndesc: cmp #TY_SUPER
        bne @nsup
        jsr cl_superfind        ; super's: a function bound to its object
        bcs @bsup
        rts
@bsup:  jmp cl_bind
@nsup:  cmp #TY_BOUND
        bne @inst
        lda f:cn_first
        clc
        adc #CN_SELF
        cmp err_name
        bne @nself
        ldy #8
        bra @get
@nself: ldy #4                  ; __func__, or its function's attribute
        inc a                   ; (CN_FUNC = CN_SELF + 1)
        cmp err_name
        beq @get
        ldy #6
        lda [t0],y
        beq @no
        tax
        ldy #4
        lda [t0],y
        sta t0
        stx t0+2
        jsl mt_data_l
        rts
@get:   lda [t0],y
        sta r0
        iny
        iny
        lda [t0],y
        sta r0+2
        rts
@no:    lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        ldx #ec_noattr & $FFFF
        jml ts_raise_fc_l
@inst:  jsr cl_method
        bcc @x
        jmp cl_bind             ; a function: bound to it
@x:     rts

; Carry set and r0 = the function the instance t0's class has for
; err_name, when its own attributes don't hide it (LOAD_METHOD calls it
; with t0 first, unbound: methods.s); else carry clear and r0 = the
; attribute (cl_instattr's). t0 kept. AttributeError when there is none.
cl_method:
        lda [t0]                ; super's: [f its object] (t0 = it)
        and #$00FF
        cmp #TY_SUPER
        bne @inst
        jmp cl_superfind
@inst:  lda f:cn_first
        clc
        adc #CN_CLASS
        cmp err_name
        bne @ncls
        lda t0+2                ; __class__: one its class binds, else
        pha                     ; its class (object's descriptor: T6a
        lda t0                  ; U11)
        pha
        ldy #IN_CLASS+2
        lda [t0],y
        tax
        ldy #IN_CLASS
        lda [t0],y
        sta t0
        stx t0+2
        jsr cl_find
        pla
        sta t0
        pla
        sta t0+2
        bcc @icls
        clc
        rts
@icls:  ldy #IN_CLASS
        bra @fld
@ncls:  inc a                   ; __dict__ (CN_DICT = CN_CLASS + 1)
        cmp err_name
        bne @nd
        jsr cl_idict
        bcs @dict
        jmp cl_inoattr
@dict:  lda t3
        sta r0
        lda t3+2
        sta r0+2
        clc
        rts
@fld:   lda [t0],y
        sta r0
        iny
        iny
        lda [t0],y
        sta r0+2
        clc
        rts
@nd:    lda t0+2                ; one key for the lookup (held)
        pha
        lda t0
        pha
        lda err_name
        jsl nm_str_l
        jsr fc_hold
        pla
        sta t0
        pla
        sta t0+2
        jsr cl_hasprop          ; no property along its class's MRO: its
        bcs @cfirst             ; own first, as nothing can win over it
        jsr cl_owndk
        bcc @cfirst
        jsr fc_drop
        clc
        rts
@cfirst:
        jsr cl_classattrk       ; its class's first (a property, a data
        lda #$0000              ; descriptor, wins over its own: U6)
        rol a
        pha                     ; 5,s: 1 when its class has it
        lda r0+2
        pha
        lda r0
        pha                     ; 1,s: that
        lda 5,s
        beq @own
        jsr cl_isprop
        bcc @own
        jsr fc_drop
        pla
        pla
        pla
        jmp cl_propget
@own:   jsr cl_owndk            ; then its own
        php
        jsr fc_drop
        plp
        bcc @nown
        pla
        pla
        pla
        clc                     ; (as it is: never bound)
        rts
@nown:  pla                     ; then the class's, as it binds
        sta r0
        pla
        sta r0+2
        pla
        bne @desc
        jsr ex_methattr         ; none: an exception's BaseException's
        bcs @obj                ; (exc.s, U15), object's own __eq__ ...
        jsr dn_objattr          ; (U9b), bound
        bcs @obj
        jmp cl_inoattr
@obj:   sta r0
        stz r0+2
        sec
        rts
@desc:  jmp cl_descbind

; Carry set when the attribute err_name may be a property along the MRO
; of the instance t0's class (#31.1): CL_HASP (cl_fresh) is 0 when there
; is none; $8000 + n when n is the one property name; else a bit per
; property name (cl_bits). A name it rules out takes the instance's own
; dict first. t0 kept.
; Entry A16 I16; exit A16 I16. A, X, Y, t1, p1, p2, m0, m1 clobbered.
cl_hasprop:
        ldy #IN_CLASS+2
        lda [t0],y
        bne @c
        clc                     ; (object's: none)
        rts
@c:     sta p1+2
        ldy #IN_CLASS
        lda [t0],y
        sta p1
        jsr cl_fresh
        ldy #CL_HASP
        lda [p1],y
        beq @no
        bpl @bits
        and #$7FFF              ; (the one name)
        cmp err_name
        bne @no
        sec
        rts
@bits:  pha
        lda err_name
        and #$000F
        asl a
        tax
        pla
        and f:cl_bits,x
        beq @no
        sec
        rts
@no:    clc
        rts
cl_bits: .word $0001, $0002, $0004, $0008, $0010, $0020, $0040, $0080
        .word $0100, $0200, $0400, $0800, $1000, $2000, $4000, $4000

; Bring the class p1's CL_HASP and CL_DMASK up to cl_epoch (#15.2, #31.1;
; worked out along its MRO by cl_dictprop, once per epoch). p1, t0 kept.
; Entry A16 I16; exit A16 I16. A, X, Y, t1, p2, m0, m1 clobbered.
cl_fresh:
        ldy #CL_EPOCH
        lda [p1],y
        cmp f:cl_epoch
        beq @x
        lda f:cl_epoch          ; worked out now
        sta [p1],y
        lda #$0000
        ldy #CL_HASP
        sta [p1],y
        ldy #CL_DMASK
        sta [p1],y
        iny
        iny
        sta [p1],y
        ldy #CL_MRO
        lda [p1],y
        sta p2
        ldy #CL_MRO+2
        lda [p1],y
        sta p2+2
        ldy #4
        lda [p2],y
        asl a
        asl a
        adc #8
        sta m1                  ; (the MRO's end)
        ldy #8
@m:     cpy m1
        bcs @x
        phy
        lda [p2],y
        sta t1
        iny
        iny
        lda [p2],y
        beq @mn                 ; (object)
        sta t1+2
        lda #$0000
        jsr cl_dictprop
@mn:    ply
        iny
        iny
        iny
        iny
        bra @m
@x:     rts

; The namespace of the class t1, key by key. When A is 0 on entry, into
; the class p1: each property's key goes into CL_HASP (cl_hasprop's; a
; key not a name: every bit), each dunder's family into CL_DMASK
; (dunders.s dn_kbit), and a key no name spells sets DM_RAWKEY. When A is 1, each property gets its key as its
; name (DS_NAME; the last key wins: CPython's __set_name__ as a class is
; made, #33.1).
; Entry A16 I16; exit A16 I16. A, X, Y, t1, m0 clobbered; t0, p1, p2, m1
; kept.
cl_dictprop:
        pha                     ; 19,s: A on entry
        lda p2+2
        pha
        lda p2
        pha
        lda p1+2
        pha
        lda p1
        pha
        lda m1
        pha
        lda t0+2
        pha
        lda t0
        pha
        ldy #CL_DICT            ; t1 = its namespace
        lda [t1],y
        tax
        ldy #CL_DICT+2
        lda [t1],y
        sta t1+2
        stx t1
        ldy #6                  ; 3,s: its fill
        lda [t1],y
        pha
        ldy #14                 ; t1 = its entries
        lda [t1],y
        bne @ents
        lda #$0000
        sta 1,s
        bra @go
@ents:  tax
        ldy #12
        lda [t1],y
        sta t1
        stx t1+2
@go:    pea 12                  ; 1,s: entry 0's value (4 + 8)
        bra @e
@nx:    brl @n
@e:     lda 3,s
        bne @more
        brl @done
@more:  dec a
        sta 3,s
        lda 1,s                 ; its key (0: a deleted entry)
        sec
        sbc #4
        tay
        lda [t1],y
        sta t0
        iny
        iny
        lda [t1],y
        sta t0+2
        ora t0
        beq @nx
        lda 1,s                 ; a property?
        tay
        lda [t1],y
        and #$0003
        bne @np
        iny
        iny
        lda [t1],y
        dey
        dey
        cmp #HEAP_BANK
        bcc @np
        sta p2+2
        lda [t1],y
        sta p2
        lda [p2]
        and #$00FF
        cmp #TY_DESCR
        bne @np
        ldy #DS_KIND
        lda [p2],y
        cmp #DS_PROP*2+1
        bne @np
        lda #$0001
        bra @isp
@np:    lda #$0000
@isp:   pha                     ; (1,s: a property; the rest 2 deeper)
        bne @find
        lda 21,s                ; else, for the bits only (every key: is it
        beq @find               ; a name? a dunder's?)
        pla
        bra @nx
@find:  lda p2+2
        pha
        lda p2
        pha
        jsr nm_find
        tax
        pla
        sta p2
        pla
        sta p2+2
        lda 13,s                ; (p1 again: nm_find's)
        sta p1
        lda 15,s
        sta p1+2
        pla                     ; (A: a property; carry: a name)
        bcs @nm
        tax
        lda 19,s
        bne @n2
        ldy #CL_DMASK+2         ; a key no name spells (type()'s dict:
        lda [p1],y              ; ga_rt looks for it, #35)
        ora #DM_RAWKEY
        sta [p1],y
        txa
        beq @n2
        lda #$7FFF              ; (a property under no name: every bit)
        ldy #CL_HASP
        sta [p1],y
@n2:    brl @n
@nm:    tay
        beq @dun
        lda 19,s
        beq @hasp
        txa                     ; its name
        asl a
        ora #$0001
        ldy #DS_NAME
        sta [p2],y
        iny
        iny
        lda #$0000
        sta [p2],y
        bra @n
@hasp:  ldy #CL_HASP            ; none yet: this one
        lda [p1],y
        bne @two
        txa
        ora #$8000
        sta [p1],y
        bra @dun
@two:   bpl @add
        and #$7FFF              ; one: the same, or both as bits
        stx m0
        cmp m0
        beq @dun
        jsr @bitof
        sta [p1],y
@add:   txa
        jsr @bitof
        ora [p1],y
        sta [p1],y
@dun:   lda 19,s                ; a dunder's family (dunders.s)
        bne @n
        txa
        sec
        sbc f:cn_first
        sec
        sbc #DN_FWD
        cmp #DN_N-1
        bcs @n
        jsr dn_kbit
        jsr dn_mbit
        ora [p1],y
        sta [p1],y
@n:     lda 1,s
        clc
        adc #12
        sta 1,s
        brl @e
@done:  pla
        pla
        pla
        sta t0
        pla
        sta t0+2
        pla
        sta m1
        pla
        sta p1
        pla
        sta p1+2
        pla
        sta p2
        pla
        sta p2+2
        pla
        rts
@bitof: and #$000F              ; A = name A's bit
        asl a
        phx
        tax
        lda f:cl_bits,x
        plx
        rts

; Carry set when the str t0 is a dunder's name: __x__. t0 kept.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
cl_isdkey:
        ldy #4
        lda [t0],y
        cmp #5
        bcc @no
        tax
        ldy #6
        lda [t0],y
        cmp #$5F5F
        bne @no
        txa
        clc
        adc #4
        tay
        lda [t0],y
        cmp #$5F5F
        bne @no
        sec
        rts
@no:    clc
        rts

; The epoch is bumped only when a class-namespace write can change a
; cached answer (#29.1): the key is a dunder (U7's mask), or the old or
; the new value is a descriptor (CL_HASP). `C.n += 1` does not bump.

; Bump when the key p0 (a str) is a dunder or t2 a descriptor. p0, t2,
; t3 kept.
; Entry A16 I16; exit A16 I16. A, X, Y, r0, p2 clobbered.
cl_bumpk:
        lda #$0000              ; (any write: the attribute cache empties,
        sta f:ca_ok             ; ts-attrhash)
        ldy #4                  ; __*__?
        lda [p0],y
        cmp #4
        bcc @nd
        tax
        ldy #6
        lda [p0],y
        cmp #$5F5F
        bne @nd
        txa
        clc
        adc #4
        tay
        lda [p0],y
        cmp #$5F5F
        beq @b
@nd:    lda t2                  ; a descriptor in?
        sta r0
        lda t2+2
        sta r0+2
        jsr cl_isd
        bcs @b
        rts
@b:     jmp cl_bump

; del: the class t3's key p0 (a str, held) is about to go; t2 = 0.
; Entry A16 I16; exit A16 I16. Everything but the VM registers, t2, t3
; and p0 clobbered.
cl_bumpw:
        jsr cl_bumpk
        ldy #CL_DICT            ; a descriptor out?
        lda [t3],y
        sta t1
        ldy #CL_DICT+2
        lda [t3],y
        sta t1+2
        lda p0
        sta t0
        lda p0+2
        sta t0+2
        lda t2+2
        pha
        lda t2
        pha
        lda p0+2
        pha
        lda p0
        pha
        jsr cl_dget
        bcc @no
        jsr cl_isd
@no:    pla                     ; (pla keeps the carry)
        sta p0
        pla
        sta p0+2
        pla
        sta t2
        pla
        sta t2+2
        bcs cl_bump
        rts

; A write: the class t3's key p0 (a str, held) = t2, in one lookup (an
; existing key's value replaced in its entry).
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
cl_nsset:
        jsr cl_bumpk
        ldy #CL_DICT
        lda [t3],y
        sta t1
        ldy #CL_DICT+2
        lda [t3],y
        sta t1+2
        lda p0
        sta t0
        lda p0+2
        sta t0+2
        lda t2+2
        pha
        lda t2
        pha
        jsl ht_contains_l       ; (t2 kept: ht_find's)
        tax                     ; (its entry; pla keeps the carry)
        pla
        sta t2
        pla
        sta t2+2
        bcc @new
        txa
        jsr cl_entval           ; r0 = the old value; Y = its high word
        lda t2+2
        sta [p2],y
        dey
        dey
        lda t2
        sta [p2],y
        jsr cl_isd              ; a descriptor out?
        bcs cl_bump
        rts
@new:   lda t1                  ; dict_set: t0 the dict, t1 the key
        sta t0
        lda t1+2
        sta t0+2
        lda p0
        sta t1
        lda p0+2
        sta t1+2
        jsl dict_set_l
        rts

; A class's namespace changed so that a cached answer may have (C.x =
; property(...), del C.x of one, a dunder): every class's CL_HASP is
; stale (#15.2: one epoch). 16 bits: a stale CL_HASP would need 65,535
; such writes between one class's look and its next, out of reach now
; that a plain value's write doesn't count (#29.1).
; Entry A16 I16; exit A16 I16. A clobbered.
cl_bump:
        lda f:cl_epoch
        inc a
        bne @x
        inc a                   ; (never 0)
@x:     sta f:cl_epoch
        rts

; Carry set and r0 = attribute err_name of the instance t0's class (along
; its MRO; object's: none), the key the newest hold. t0 kept.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
cl_classattrk:
        ldy #IN_CLASS+2
        lda [t0],y
        bne @c
        clc
        rts
@c:     lda t0+2
        pha
        lda t0
        pha
        ldy #IN_CLASS
        lda [t0],y
        tax
        ldy #IN_CLASS+2
        lda [t0],y
        sta t0+2
        stx t0
        jsr cl_findk
        pla
        sta t0
        pla
        sta t0+2
        rts

; Carry set and r0 = attribute err_name in the instance t0's own dict, the
; key the newest hold. t0 kept.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
cl_owndk:
        ldy #IN_DICT+2
        lda [t0],y
        bne @d
        clc
        rts
@d:     sta t1+2
        ldy #IN_DICT
        lda [t0],y
        sta t1
        lda t0+2
        pha
        lda t0
        pha
        lda f:gc_tmpn
        tax
        lda f:gc_tmp-4,x
        sta t0
        lda f:gc_tmp-2,x
        sta t0+2
        jsr cl_dget
        pla
        sta t0
        pla
        sta t0+2
        rts

; Carry set and r0 = the attribute err_name of the instance t0's class
; (along its MRO; object's: none). t0 kept.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
cl_classattr:
        ldy #IN_CLASS+2
        lda [t0],y
        bne @c
        clc
        rts
@c:     lda t0+2
        pha
        lda t0
        pha
        ldy #IN_CLASS
        lda [t0],y
        tax
        ldy #IN_CLASS+2
        lda [t0],y
        sta t0+2
        stx t0
        jsr cl_find
        pla
        sta t0
        pla
        sta t0+2
        rts

; Carry set and r0 = the attribute err_name in the instance t0's own
; dict. t0 kept.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
cl_owndict:
        ldy #IN_DICT+2
        lda [t0],y
        bne @d
        clc
        rts
@d:     lda t0+2
        pha
        lda t0
        pha
        lda err_name
        jsl nm_str_l
        jsr fc_hold
        lda 1,s
        sta p2
        lda 3,s
        sta p2+2
        ldy #IN_DICT
        lda [p2],y
        sta t1
        ldy #IN_DICT+2
        lda [p2],y
        sta t1+2
        lda p0
        sta t0
        lda p0+2
        sta t0+2
        jsr cl_dget
        php
        jsr fc_drop
        plp
        pla
        sta t0
        pla
        sta t0+2
        rts

; Carry set when r0 is a descriptor of any kind.
; Entry A16 I16; exit A16 I16. A, p2 clobbered.
cl_isd: lda r0+2
        beq @no
        sta p2+2
        lda r0
        sta p2
        and #$0003
        bne @no
        lda [p2]
        and #$00FF
        cmp #TY_DESCR
        beq @x
@no:    clc
@x:     rts

; Carry set when r0 is a descriptor of kind A (cl_isprop: a property).
; Entry A16 I16; exit A16 I16. A, Y, p2 clobbered.
cl_isprop:
        lda #DS_PROP*2+1
cl_isdesc:
        pha
        lda r0+2
        beq @no
        sta p2+2
        lda r0
        sta p2
        and #$0003
        bne @no
        lda [p2]
        and #$00FF
        cmp #TY_DESCR
        bne @no
        ldy #DS_KIND
        lda [p2],y
        cmp 1,s
        bne @no
        pla
        sec
        rts
@no:    pla
        clc
        rts

; The class attribute r0, met through the object t0 (an instance, or
; super's object): a function binds (carry set: LOAD_METHOD's [f t0]); a
; staticmethod gives its function (carry clear); a classmethod binds its
; function to t0's class (t0 itself when it is a class; carry set, t0 =
; the class); a property's getter runs (cl_propget); anything else is as
; it is (carry clear).
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
cl_descbind:
        lda r0
        sta t2
        lda r0+2
        sta t2+2
        jsr cl_isfunc
        bcc @nf
        rts
@nf:    lda #DS_STATIC*2+1
        jsr cl_isdesc
        bcc @ns
        ldy #DS_FUNC
        lda [p2],y
        sta r0
        ldy #DS_FUNC+2
        lda [p2],y
        sta r0+2
        clc
        rts
@ns:    lda #DS_CLASS*2+1
        jsr cl_isdesc
        bcc @nc
        ldy #DS_FUNC
        lda [p2],y
        sta r0
        ldy #DS_FUNC+2
        lda [p2],y
        sta r0+2
        jsr cl_isclass          ; (p2 clobbered) t0's class
        bcs @cls
        lda r0+2
        pha
        lda r0
        pha
        jsl ts_typecell_l
        lda r0
        sta t0
        lda r0+2
        sta t0+2
        pla
        sta r0
        pla
        sta r0+2
@cls:   sec
        rts
@nc:    jsr cl_isprop
        bcc @x
        jmp cl_propget
@x:     clc
        rts

; A property r0 met through t0: its getter is to run with t0 (tc_fn, r0
; = t0: a builtin's tail call does it, and LOAD_ATTR / LOAD_METHOD push
; its frame: dn_attrcall); carry clear. AttributeError: property 'x' of
; 'C' object has no getter, when it has none.
cl_propget:
        ldy #DS_FUNC
        jsr cl_propfn
        sta f:tc_fn
        txa
        sta f:tc_fn+2
        lda t0
        sta r0
        lda t0+2
        sta r0+2
        clc
        rts
; A, X = the property r0's function at Y (None: AttributeError ... has no
; getter / setter / deleter, by Y).
cl_propfn:
        lda r0
        sta p2
        lda r0+2
        sta p2+2
        iny
        iny
        lda [p2],y
        tax
        dey
        dey
        lda [p2],y
        cpx #$0000
        bne @x
        cmp #C_NONE
        bne @x
        phy
        jsr cl_propname         ; (its name: X)
        phx
        jsl ts_err_begin_l      ; AttributeError: property 'x' of 'C'
        ldx #ec_prop0 & $FFFF   ; object has no setter
        jsl ts_puts_fc
        pla
        bmi @nn
        pha
        lda #$27
        jsl ts_putc_l
        pla
        jsl ts_putname_l
        ldx #ec_prop2 & $FFFF
        jsl ts_puts_fc
@nn:    ldx #ec_prop1 & $FFFF
        jsl ts_puts_fc
        jsl cl_puttype_l
        bcs @t
        jsl ts_typename_l
        jsl ts_puts_l
@t:     pla
        cmp #DS_FSET
        beq @set
        bcs @del
        ldx #ec_propg & $FFFF
        bra @end
@set:   ldx #ec_props & $FFFF
        bra @end
@del:   ldx #ec_propd & $FFFF
@end:   jsl ts_puts_fc
        jml ts_err_end_l
@x:     rts

; X = the name of the property p2, as CPython's messages give it: the
; key it was made under (DS_NAME), else its getter's __name__; $FFFF
; when it has neither.
; Entry A16 I16; exit A16 I16. A, X, Y, p1 clobbered.
cl_propname:
        ldy #DS_NAME
        lda [p2],y
        cmp #C_NONE
        beq @g
        lsr a
        tax
        rts
@g:     ldy #DS_FUNC+2
        lda [p2],y
        beq @no
        sta p1+2
        ldy #DS_FUNC
        lda [p2],y
        sta p1
        lda [p1]
        and #$00FF
        cmp #TY_FUNC
        bne @no
        ldy #FN_CODE+2
        lda [p1],y
        tax
        ldy #FN_CODE
        lda [p1],y
        sta p1
        stx p1+2
        ldy #CO_NAME
        lda [p1],y
        lsr a
        lsr a
        tax
        rts
@no:    ldx #$FFFF
        rts

; AttributeError: 'C' object has no attribute 'x' (t0). Never returns.
cl_inoattr:
        lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        ldx #ec_noattr & $FFFF
        jml ts_raise_fc_l

; r0 = a new bound method: the function r0 bound to the instance t0.
; Entry A16 I16; exit A16 I16. A, X, Y, p0 clobbered.
cl_bind:
        lda r0+2
        pha
        lda r0
        pha
        lda t0+2
        pha
        lda t0
        pha
        lda #12
        ldx #TY_BOUND
        jsl ts_alloc_l          ; (the function: the class's; t0: on the
        ldy #8                  ; stack, LOAD_ATTR's; a collection
        pla                     ; clobbers t0)
        sta t0
        sta [p0],y
        iny
        iny
        pla
        sta t0+2
        sta [p0],y
        ldy #4
        pla
        sta [p0],y
        iny
        iny
        pla
        sta [p0],y
        lda p0
        sta r0
        lda p0+2
        sta r0+2
        rts

; Carry set and t3 = the instance t0's dict (made when it has none);
; carry clear when it can't have one (object's). An exception always can
; (U15).
; Entry A16 I16; exit A16 I16. A, X, Y, p0 clobbered.
cl_idict:
        ldy #IN_CLASS+2
        lda [t0],y
        bne @ok
        lda [t0]
        and #$00FF
        cmp #TY_EXC
        beq @ok
        clc
        rts
@ok:    ldy #IN_DICT+2
        lda [t0],y
        bne @have
        lda t0+2                ; (a collection clobbers t0)
        pha
        lda t0
        pha
        lda #TY_DICT
        jsl ht_new_l
        pla
        sta t0
        pla
        sta t0+2
        ldy #IN_DICT
        lda p0
        sta [t0],y
        iny
        iny
        lda p0+2
        sta [t0],y
@have:  ldy #IN_DICT
        lda [t0],y
        sta t3
        iny
        iny
        lda [t0],y
        sta t3+2
        sec
        rts

; x.name = t1 for the instance t0 (cl_setattr's): into its dict;
; AttributeError for object's, which has none.
cl_isetattr:
        lda t1                  ; t2 = the value (a collection clobbers t1)
        sta t2
        lda t1+2
        sta t2+2
        lda t2+2                ; (and kept over the class's lookup)
        pha
        lda t2
        pha
        jsr cl_hasprop          ; (no property along the MRO: no lookup)
        bcc @np
        jsr cl_classattr        ; a property: its setter (tc_fn: the op
        bcc @np                 ; pushes its frame, setattr() calls it)
        jsr cl_isprop
        bcc @np
        pla
        pla
        ldy #DS_FSET
        jsr cl_propfn
        sta f:tc_fn
        txa
        sta f:tc_fn+2
        rts
@np:    pla
        sta t2
        pla
        sta t2+2
        jsr cl_idict
        bcs @ok
        lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        ldx #ec_nodict & $FFFF
        jml ts_raise_fc_l
@ok:    lda t3+2                ; t1 = the key, t0 = the dict
        pha
        lda t3
        pha
        lda err_name
        jsl nm_str_l
        jsr fc_hold
        lda p0
        sta t1
        lda p0+2
        sta t1+2
        pla
        sta t0
        pla
        sta t0+2
        jsl dict_set_l
        jmp fc_drop

; del x.name for the instance t0 (cl_delattr's).
cl_idelattr:
        jsr cl_hasprop          ; (no property along the MRO: no lookup)
        bcc @np
        jsr cl_classattr        ; a property: its deleter (tc_fn)
        bcc @np
        jsr cl_isprop
        bcc @np
        ldy #DS_FDEL
        jsr cl_propfn
        sta f:tc_fn
        txa
        sta f:tc_fn+2
        rts
@np:    ldy #IN_DICT+2
        lda [t0],y
        beq @no
        lda t0+2
        pha
        lda t0
        pha
        lda err_name
        jsl nm_str_l
        jsr fc_hold
        lda 1,s
        sta p2
        lda 3,s
        sta p2+2
        ldy #IN_DICT
        lda [p2],y
        sta t3
        ldy #IN_DICT+2
        lda [p2],y
        sta t3+2
        lda p0
        sta t0
        lda p0+2
        sta t0+2
        jsl ht_del_l
        pla
        sta t0
        pla
        sta t0+2
        php
        jsr fc_drop
        plp
        bcc @no
        rts
@no:    jmp cl_inoattr

; object(): a new instance of object (none of its own attributes).
bi_object:
        lda bi_argc
        ora f:bi_kwc
        beq @ok
        ldx #ec_objargs & $FFFF
        jml ts_raise_fc_l
@ok:    lda #IN_SIZE
        ldx #TY_INST
        jsl ts_alloc_l
        lda #C_BUILTIN+4*BI_OBJECT
        ldy #IN_CLASS
        sta [p0],y
        lda #$0000
        ldy #IN_CLASS+2
        sta [p0],y
        ldy #IN_DICT
        sta [p0],y
        iny
        iny
        sta [p0],y
        lda p0
        sta r0
        lda p0+2
        sta r0+2
        rts

; ts_raise's \2 / \3 (repl.s): carry set when t0 is an instance, its
; class's name printed; carry clear otherwise (ts_typename's, then).
cl_puttype:
        lda t0+2
        beq @no
        lda t0
        and #$0003
        bne @no
        lda [t0]
        and #$00FF
        cmp #TY_DESCR           ; a descriptor: by its kind (staticmethod,
        bne @ni                 ; classmethod, property)
        ldy #DS_KIND
        lda [t0],y
        lsr a
        clc
        adc #KW_N+BI_STATICM
        jsl ts_putname_l
        sec
        rts
@ni:    cmp #TY_EXC             ; an exception of a class's own: as an
        bne @nx                 ; instance (U15)
        ldy #EX_CLASS+2
        lda [t0],y
        beq @no
        bra @in
@nx:    cmp #TY_INST
        bne @no
@in:    lda t0
        sta r0
        lda t0+2
        sta r0+2
        jsr cl_putname
        sec
        rts
@no:    clc
        rts

; Print the instance t0: <__main__.C object at 0x...> (object's:
; <object object at 0x...>), its address in hex, 6 digits. t0 kept.
cl_print_inst:
        lda [t0]
        and #$00FF
        cmp #TY_SUPER
        bne @inst
        jmp cl_print_super
@inst:  jsr dn_prinst           ; (its __str__/__repr__: a frame, U9)
        lda t0+2
        pha
        lda t0
        pha
        lda #'<'
        jsl ts_putc_l
        ldy #IN_CLASS+2
        lda [t0],y
        beq @obj
        sta p2+2
        ldy #IN_CLASS
        lda [t0],y
        sta p2
        jsr cl_putmod
        ldy #IN_CLASS
        lda [t0],y
        tax
        ldy #IN_CLASS+2
        lda [t0],y
        sta t0+2
        stx t0
        ldy #CL_QUAL
        lda [t0],y
        tax
        ldy #CL_QUAL+2
        lda [t0],y
        sta t0+2
        stx t0
        jsl ts_print_value_l
        bra @at
@obj:   ldx #ec_object & $FFFF
        jsl ts_puts_fc
@at:    ldx #ec_objat & $FFFF
        jsl ts_puts_fc
        lda 3,s                 ; the bank, then the address
        jsr cl_hex2
        lda 1,s
        xba
        jsr cl_hex2
        lda 1,s
        jsr cl_hex2
        lda #'>'
        jsl ts_putc_l
        pla
        sta t0
        pla
        sta t0+2
        rts
; Print the low byte of A as two hex digits.
cl_hex2:
        and #$00FF
        pha
        lsr a
        lsr a
        lsr a
        lsr a
        jsr @dig
        pla
        and #$000F
@dig:   cmp #10
        bcc @d
        adc #'A'-'0'-10-1       ; (carry set)
@d:     adc #'0'
        jsl ts_putc_l
        rts

; Print the bound method t0 (a Python function's): <bound method C.f of
; REPR>. t0 kept.
cl_print_bound:
        lda t0+2
        pha
        lda t0
        pha
        ldx #ec_bound & $FFFF
        jsl ts_puts_fc
        ldy #4                  ; its function's __qualname__
        lda [t0],y
        sta p2
        ldy #6
        lda [t0],y
        sta p2+2
        ldy #FN_CODE
        lda [p2],y
        sta p1
        ldy #FN_CODE+2
        lda [p2],y
        sta p1+2
        jsl fn_qual_l
        ldx #ec_of & $FFFF
        jsl ts_puts_fc
        lda 1,s
        sta t0
        lda 3,s
        sta t0+2
        ldy #8                  ; repr(self)
        lda [t0],y
        tax
        ldy #10
        lda [t0],y
        sta t0+2
        stx t0
        jsl ts_print_repr_l
        lda #'>'
        jsl ts_putc_l
        pla
        sta t0
        pla
        sta t0+2
        rts

; ---- getattr, hasattr, setattr, delattr (U4b, #18) -----------------------------

; err_name = the name the str argument A of a builtin spells (interned:
; a name no program has used yet becomes one); TypeError: attribute
; name must be string, not 'int', when it isn't a str. t0 = it.
; Entry A16 I16; exit A16 I16. A, X, Y, p1, p2 clobbered.
ga_name:
        jsr fc_arg
        jsr fc_str_t0
        bcs @str
        lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        ldx #ec_attrname & $FFFF
        jml ts_raise_fc_l
@str:   lda t0                  ; (its characters: +6)
        clc
        adc #6
        sta p1
        lda t0+2
        sta p1+2
        ldy #4
        lda [t0],y
        bne @ne
        ldx #ec_noname & $FFFF  ; '': a deviation (a name has a character)
        jml ts_raise_fc_l
@ne:    jsl ts_intern_l
        sta err_name
        rts

; getattr's and delattr's name (argument A), only looked up (#28.4):
; carry set and err_name = it. A str no program has spelled is still a
; key the object (argument 0) may hold (#35): one along its class's MRO
; is interned then (as its class's namespace bounds them); one in an
; instance's own dict only gives carry clear, r0 = its value, t3 = that
; dict and t1 = the key, never interned. Else AttributeError, with the
; str's text, as CPython's.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
ga_find:
        jsr fc_arg
        jsr fc_str_t0
        bcs @str
        lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        ldx #ec_attrname & $FFFF
        jml ts_raise_fc_l
@str:   jsr nm_find
        bcc @no
        sta err_name
        sec
        rts
@no:    lda t0                  ; t1 = the name
        sta t1
        lda t0+2
        sta t1+2
        jsr ga_rt               ; (a key all the same?)
        bcs @x0
        bvc @miss
@x0:    rts
@miss:  lda #0
        jsr fc_arg
        jsl ts_err_begin_l
        lda t0+2                ; a class: "type object 'C' has no ..."
        bne @heap
        lda t0                  ; (a type cell: its name, T5 U3b)
        jsl ty_is_type_l
        bcc @obj
        ldx #ec_typeobj & $FFFF
        jsl ts_puts_fc
        jsl ty_pname_l
        lda #$27
        jsl ts_putc_l
        bra @rest
@heap:  lda [t0]
        and #$00FF
        cmp #TY_CLASS
        bne @obj
        ldx #ec_typeobj & $FFFF
        jsl ts_puts_fc
        ldy #CL_NAME
        lda [t0],y
        tax
        ldy #CL_NAME+2
        lda [t0],y
        sta t0+2
        stx t0
        jsl ts_print_value_l
        lda #$27
        jsl ts_putc_l
        bra @rest
@obj:   ldx #ec_attrq & $FFFF   ; "'C' object has no attribute 'x'"
        jsl ts_puts_fc
        jsl cl_puttype_l
        bcs @ob
        jsl ts_typename_l
        jsl ts_puts_l
@ob:    ldx #ec_object0 & $FFFF
        jsl ts_puts_fc
@rest:  ldx #ec_noattr1 & $FFFF
        jsl ts_puts_fc
        lda t1
        sta t0
        lda t1+2
        sta t0+2
        jsl ts_print_value_l
        lda #$27
        jsl ts_putc_l
        jml ts_err_end_l
@x:     rts

; ga_find's for the str t1 no name spells: carry set and err_name = it
; interned, when the MRO of argument 0's class (itself, a class) has it
; as a key; else V set, carry clear, r0 = the value and t3 = the dict,
; when argument 0's own dict has it; else neither, t1 kept.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
ga_rt:
        lda #0
        jsr fc_arg
        jsl ts_type_l           ; ($FFFF: no heap object)
        cmp #TY_CLASS
        beq @cls
        cmp #TY_EXC             ; (an exception: as an instance, U15b)
        beq @inst
        cmp #TY_MODULE          ; (a module: its dict, by the key's bytes:
        beq @mod                ; T6a U8)
        cmp #TY_INST
        bne @none
@inst:  lda t0+2                ; an instance: its class's MRO first
        pha
        lda t0
        pha
        ldy #IN_CLASS+2
        lda [t0],y
        beq @own
        tax
        ldy #IN_CLASS
        lda [t0],y
        sta t0
        stx t0+2
        jsr ga_rawk
        bcs @in2
@own:   pla                     ; then its own dict
        sta t0
        pla
        sta t0+2
        ldy #IN_DICT+2
        lda [t0],y
        beq @none
        sta t3+2
        ldy #IN_DICT
        lda [t0],y
        sta t3
        lda t1+2                ; (the key, kept)
        pha
        lda t1
        pha
        sta t0
        lda 3,s
        sta t0+2
        lda t3+2
        pha
        lda t3
        pha
        sta t1
        lda 3,s
        sta t1+2
        jsr cl_dget             ; (t0 the key, t1 the dict)
        pla
        sta t3
        pla
        sta t3+2
        pla
        sta t1
        pla
        sta t1+2
        bcc @none
        sep #$40                ; (V: its own)
        clc
        rts
@in2:   pla
        pla
        bra @intern
@cls:   jsr ga_rawk
        bcs @intern
        bra @none
@mod:   jsl mo_haskey_l
        bcs @intern
@none:  clv
        clc
        rts
@intern:
        lda t1                  ; (its characters: +6)
        clc
        adc #6
        sta p1
        lda t1+2
        sta p1+2
        ldy #4
        lda [t1],y
        jsl ts_intern_l
        sta err_name
        sec
        rts

; ga_mro, when a key no name spells is along the MRO at all (DM_RAWKEY:
; only type()'s dict puts one there).
ga_rawk:
        ldy #CL_EPOCH           ; (fresh already: the usual case)
        lda [t0],y
        cmp f:cl_epoch
        beq @fresh
        lda t0
        sta p1
        lda t0+2
        sta p1+2
        lda t1+2                ; (the key: cl_fresh's t1)
        pha
        lda t1
        pha
        jsr cl_fresh
        pla
        sta t1
        pla
        sta t1+2
@fresh: ldy #CL_DMASK+2
        lda [t0],y
        and #DM_RAWKEY
        bne ga_mro
        clc
        rts
; Carry set when a namespace along the MRO of the class t0 has the key t1
; (a str). t1 kept.
; Entry A16 I16; exit A16 I16. Everything but the VM registers and t1
; clobbered.
ga_mro:
        ldy #CL_MRO
        lda [t0],y
        sta p2
        ldy #CL_MRO+2
        lda [t0],y
        sta p2+2
        ldy #4
        lda [p2],y
        asl a
        asl a
        adc #8
        pha                     ; 5,s: the MRO's end
        lda p2+2
        pha                     ; 3,s: the MRO
        lda p2
        pha
        ldy #8
@m:     tya
        cmp 5,s
        bcs @no
        phy                     ; (the rest 2 deeper)
        lda 3,s
        sta p2
        lda 5,s
        sta p2+2
        lda [p2],y
        tax
        iny
        iny
        lda [p2],y
        beq @nx                 ; (object)
        sta p2+2
        stx p2
        ldy #CL_DICT
        lda [p2],y
        tax
        ldy #CL_DICT+2
        lda [p2],y
        sta p2+2
        stx p2
        lda t1+2                ; (the key, kept)
        pha
        lda t1
        pha
        sta t0
        lda 3,s
        sta t0+2
        lda p2
        sta t1
        lda p2+2
        sta t1+2
        jsr cl_dget
        pla
        sta t1
        pla
        sta t1+2
        bcs @yes
@nx:    ply
        iny
        iny
        iny
        iny
        bra @m
@yes:   ply
        pla
        pla
        pla
        sec
        rts
@no:    pla
        pla
        pla
        clc
        rts

; A = the hash of the A bytes at [p1] (defs.s LEAF_NM_HASH; objects.s
; nm_hash is its twin, checked byte for byte).
fc_nm_hash: LEAF_NM_HASH

; Carry set and A = the name the str t0 spells, when it is one (the name
; table read as ts_intern reads it: hash h = h * 9 + c, NM_HASH's bits;
; a bucket's chain); carry clear otherwise. t0 kept.
; Entry A16 I16; exit A16 I16. A, X, Y, p1, p2 clobbered.
nm_find:
        ldy #4
        lda [t0],y
        beq @no
        cmp #NM_LEN_MAX+1       ; (longer: no name, U1b)
        bcs @no
        sta m0                  ; its length
        lda t0
        clc
        adc #6
        sta p1
        lda t0+2
        sta p1+2
        lda m0                  ; the hash (ts_intern's own source)
        jsr fc_nm_hash
        sta m1
        lda #^nm_text
        sta p2+2
        lda m1
        asl a
        tax
        lda f:nm_heads,x
@chain: beq @no                 ; index + 1; 0 = none
        dec a
        sta m1
        asl a
        tax
        lda f:nm_ent,x          ; its text: the length, then the characters
        tax
        lda f:nm_text,x
        and #$00FF
        cmp m0
        bne @next
        txa
        inc a
        sta p2
        ldy #$0000
        M8
@cmp:   lda [p1],y
        cmp [p2],y
        bne @ne
        iny
        cpy m0
        bne @cmp
        M16
        lda m1
        sec
        rts
@ne:    M16
@next:  lda m1
        asl a
        tax
        lda f:nm_next,x
        bra @chain
@no:    clc
        rts

; r0 = the attribute err_name of t0, as LOAD_ATTR gives it: a builtin
; type's method bound to it, else its data (methods.s mt_data: an
; instance's, a class's, a function's, ...; AttributeError).
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
ga_get:
        lda err_name
        jsl mt_find_l
        cmp #$0000
        bne @meth
        jsl mt_data_l
        rts
@meth:  dec a                   ; the method cell, bound (op_load_attr's)
        asl a
        asl a
        adc #C_METHOD
        sta r0
        stz r0+2
        jmp cl_bind

; The prelude function A (gn_load: compiled on first use) tail-called
; with the tuple of this builtin's arguments (prelude.s <getattr3>,
; <hasattr>).
ga_tail:
        pha
        jsl gn_load_l
        lda bi_argc
        jsl tp_new_l
        ldy #0                  ; the arguments, copied
@c:     tya
        lsr a
        lsr a
        cmp bi_argc
        bcs @done
        lda [bi_args],y
        pha
        tya
        clc
        adc #8
        tax
        pla
        phy
        txy
        sta [p0],y
        ply
        iny
        iny
        lda [bi_args],y
        pha
        tya
        clc
        adc #8
        tax
        pla
        phy
        txy
        sta [p0],y
        ply
        iny
        iny
        bra @c
@done:  lda p0
        sta r0
        lda p0+2
        sta r0+2
        pla
        jsl bi_tail_l
        rts

; getattr(o, name[, default]).
bi_getattr:
        ldx #2
        ldy #3
        jsl bi_nargs_l
        lda bi_argc
        cmp #3
        bne @two
        lda #1                  ; with a default: AttributeError caught, in
        jsr ga_strarg           ; bytecode (prelude.s), but a plain miss
        jsr ga_miss             ; is the default at once (#38.2, #39)
        bcc @pl
        lda #2
        jsr fc_arg
        lda t0
        sta r0
        lda t0+2
        sta r0+2
        rts
@pl:    lda #PL_GETATTR3
        jmp ga_tail
@two:   lda #1
        jsr ga_find
        bcc @own
        lda #0
        jsr fc_arg
        jmp ga_get
@own:   rts                     ; (a key in its own dict only: r0)              ; (a property: its getter, tail-called:
                                ; tc_fn, vm_done, #28.3)

; hasattr(o, name): getattr's AttributeError caught (prelude.s).
bi_hasattr:
        ldx #2
        ldy #2
        jsl bi_nargs_l
        lda #1
        jsr ga_strarg
        jsr ga_miss             ; (a plain miss: False at once, #38.2)
        bcc @pl
        lda #C_FALSE
        sta r0
        stz r0+2
        rts
@pl:    lda #PL_HASATTR
        jmp ga_tail

; Carry set when argument 0 is an instance plainly without the attribute
; named by argument 1 (a str): its own dict and its class's MRO hold no
; such key, and the name isn't __x__-like (its class's specials, object's
; own). Nothing can run Python then, so hasattr and getattr's default
; answer without raising inside; any other case goes the prelude's way.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
ga_miss:
        lda #1
        jsr fc_arg
        ldy #6                  ; __...: not plain
        lda [t0],y
        cmp #$5F5F
        beq @no
        lda t0
        sta t1
        lda t0+2
        sta t1+2
        lda #0
        jsr fc_arg
        lda t0+2
        beq @no
        lda t0
        and #$0003
        bne @no
        lda [t0]
        and #$00FF
        cmp #TY_INST
        bne @no
        ldy #IN_DICT+2          ; its own dict
        lda [t0],y
        beq @cls
        lda t0+2
        pha
        lda t0
        pha
        ldy #IN_DICT
        lda [t0],y
        tax
        ldy #IN_DICT+2
        lda [t0],y
        pha
        phx
        lda t1                  ; (cl_dget: t0 the key, t1 the dict; the
        sta t0                  ; key kept)
        lda t1+2
        sta t0+2
        pla
        sta t1
        pla
        sta t1+2
        jsr cl_dget
        lda t0
        sta t1
        lda t0+2
        sta t1+2
        pla
        sta t0
        pla
        sta t0+2
        bcs @no
@cls:   ldy #IN_CLASS+2         ; its class's MRO
        lda [t0],y
        beq @yes
        tax
        ldy #IN_CLASS
        lda [t0],y
        sta t0
        stx t0+2
        jsr ga_mro
        bcs @no
@yes:   sec
        rts
@no:    clc
        rts

; TypeError: attribute name must be string, not 'int', unless argument A
; is a str.
ga_strarg:
        jsr fc_arg
        jsr fc_str_t0
        bcs @x
        lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        ldx #ec_attrname & $FFFF
        jml ts_raise_fc_l
@x:     rts

; setattr(o, name, value).
bi_setattr:
        ldx #3
        ldy #3
        jsl bi_nargs_l
        lda #1
        jsr ga_name
        lda #2
        jsr fc_arg
        lda t0
        sta t1
        lda t0+2
        sta t1+2
        lda #0
        jsr fc_arg
        jsl ts_setattr_l
        lda #2                  ; a property's setter: called (<callp>)
        bra ga_done

; delattr(o, name).
bi_delattr:
        ldx #2
        ldy #2
        jsl bi_nargs_l
        lda #1
        jsr ga_find
        bcs @name
        lda t1                  ; (a key in its own dict only: it goes)
        sta t0
        lda t1+2
        sta t0+2
        jsl ht_del_l
        jsl ret_none_l
        rts
@name:  lda #0
        jsr fc_arg
        jsl ts_delattr_l
        lda #0
; None; or, when a property's setter or deleter is to run (tc_fn: cl_*),
; prelude.s <callp>((f, o)) or ((f, o, v)): A = the value's argument (0:
; none), tail-called.
ga_done:
        tax
        lda f:tc_fn+2
        bne @call
        jsl ret_none_l
        rts
@call:  phx
        lda #PL_CALLP
        jsl gn_load_l
        pla
        pha
        cmp #1                  ; 2 or 3 items
        lda #2
        bcc @n
        inc a
@n:     jsl tp_new_l
        lda f:tc_fn             ; [0]: the function
        ldy #8
        sta [p0],y
        lda f:tc_fn+2
        ldy #10
        sta [p0],y
        lda #$0000
        sta f:tc_fn
        sta f:tc_fn+2
        lda p0
        sta t1
        lda p0+2
        sta t1+2
        lda #0                  ; [1]: the object
        jsr fc_arg
        ldy #12
        jsr @put
        pla
        beq @go
        jsr fc_arg              ; [2]: the value
        ldy #16
        jsr @put
@go:    lda t1
        sta r0
        lda t1+2
        sta r0+2
        lda #PL_CALLP
        jsl bi_tail_l
        rts
@put:   lda t0
        sta [t1],y
        iny
        iny
        lda t0+2
        sta [t1],y
        rts

; ---- super() (U5) -------------------------------------------------------------

; super(): the running frame's (the caller's: a builtin runs in none)
; __class__ cell's class and its first argument; super(C, x): C a class,
; x an instance of it or a class under it. A new TY_SUPER (+4 C, +8 x).
bi_super:
        lda bi_argc
        bne @args
        jsr su_zero             ; t1 = the class, t0 = the object
        jsr su_check            ; (as super(C, x)'s: #30.2)
        bra @make
@args:  cmp #2
        beq @two
        ldx #ec_suargs & $FFFF
        jml ts_raise_fc_l
@two:   lda #0
        jsr fc_arg
        jsr cl_isclass
        bcs @c
        lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        ldx #ec_su1 & $FFFF
        jml ts_raise_fc_l
@c:     lda t0
        sta t1
        lda t0+2
        sta t1+2
        lda #1
        jsr fc_arg
        jsr su_check            ; (TypeError when it isn't)
@make:  lda t0+2
        pha
        lda t0
        pha
        lda t1+2
        pha
        lda t1
        pha
        lda #12
        ldx #TY_SUPER
        jsl ts_alloc_l          ; (both rooted: the frame's, or arguments)
        ldy #4
        pla
        sta [p0],y
        iny
        iny
        pla
        sta [p0],y
        iny
        iny
        pla
        sta [p0],y
        iny
        iny
        pla
        sta [p0],y
        lda p0
        sta r0
        lda p0+2
        sta r0+2
        rts

; super()'s two: t1 = the class in the running frame's __class__ cell, t0
; = its first argument. RuntimeErrors as CPython's.
su_zero:
        lda vm_fp+2
        bne @fr
@noarg: ldx #ec_su0 & $FFFF
        jml ts_raise_fc_l
@fr:    lda vm_co
        sta p1
        lda vm_co+2
        sta p1+2
        ldy #CO_NARGS           ; a first positional argument? (*args is
        lda [p1],y              ; none, as CPython 3.13's: #28.1)
        and #$00FF
        beq @noarg
        ldy #CO_NCONSTS         ; its free table: is __class__ in it?
        lda [p1],y
        asl a
        asl a
        clc
        adc #CO_CONSTS
        sta m0
        ldy #CO_NLOCALS
        lda [p1],y
        and #$00FF
        sta m1
        ldy #CO_NQUAL
        lda [p1],y
        and #$00FF
        clc
        adc m1
        asl a
        adc m0
        sta m0                  ; (the table)
        ldy #CO_NFREE
        lda [p1],y
        and #$00FF
        sta m1+2                ; (its entries)
        lda f:cn_first
        clc
        adc #CN_CLASS
        sta t3
        ldx #$0000
@f:     cpx m1+2
        bcs @nocell
        txa
        asl a
        asl a
        adc m0
        tay
        lda [p1],y
        and #$3FFF
        cmp t3
        beq @found
        inx
        bra @f
@nocell:
        ldx #ec_sucell & $FFFF
        jml ts_raise_fc_l
@found: ldy #CO_NLOCALS         ; its cell: frame slot locals + X
        lda [p1],y
        and #$00FF
        stx m1
        clc
        adc m1
        asl a
        asl a
        adc #FR_LOCALS
        tay
        lda [vm_fp],y
        sta p2
        iny
        iny
        lda [vm_fp],y
        sta p2+2
        ldy #4
        lda [p2],y
        sta t1
        iny
        iny
        lda [p2],y
        sta t1+2
        ora t1
        bne @cls
        ldx #ec_suempty & $FFFF
        jml ts_raise_fc_l
@cls:   ldy #FR_LOCALS          ; its first argument (a cell's value, when
        lda [vm_fp],y           ; a function inside it took it)
        sta t0
        ldy #FR_LOCALS+2
        lda [vm_fp],y
        sta t0+2
        jsr su_iscell0
        bcc @x
        ldy #4
        lda [t0],y
        tax
        ldy #6
        lda [t0],y
        sta t0+2
        stx t0
@x:     rts

; Carry set when local 0 of the code p1 is a cell (its cells' slots).
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
su_iscell0:
        ldy #CO_NCELL
        lda [p1],y
        and #$00FF
        beq @no
        tax                     ; (the cells' slots: after the free table,
        ldy #CO_NFREE           ; 4 bytes an entry)
        lda [p1],y
        and #$00FF
        asl a
        asl a
        adc m0
        tay
@l:     lda [p1],y
        beq @yes
        iny
        iny
        dex
        bne @l
@no:    clc
        rts
@yes:   sec
        rts

; super(C, x)'s check: x (t0) an instance of the class t1, or a class
; under it; TypeError: super(type, obj): obj (instance of int) is not an
; instance or subtype of type (A). t0, t1 kept.
su_check:
        jsr cl_isclass          ; a class: under C?
        bcc @inst
        lda t0
        sta r0
        lda t0+2
        sta r0+2
        jsr cl_isa
        bcs @x
@inst:  lda t1+2                ; (ts_typecell keeps t0, not t1)
        pha
        lda t1
        pha
        jsl ts_typecell_l
        pla
        sta t1
        pla
        sta t1+2
        jsr cl_isa
        bcs @x
        jsl ts_err_begin_l
        ldx #ec_su2a & $FFFF
        jsl ts_puts_fc
        jsl ts_typename_l       ; (an instance: its class's)
        jsl cl_puttype_l
        bcs @n
        jsl ts_puts_l
@n:     ldx #ec_su2b & $FFFF
        jsl ts_puts_fc
        lda t1
        sta p2
        lda t1+2
        sta p2+2
        jsr cl_putcls
        ldx #ec_su2c & $FFFF
        jsl ts_puts_fc
        jml ts_err_end_l
@x:     rts

; Carry set and r0 = the attribute err_name of the super object t0 (its C
; and its object x): the first class after C in the MRO of x's type (x
; itself when x is a class) that has it; object's __init__ is <objinit>.
; t0 = x then (a function: cl_bind binds it, LOAD_METHOD pushes [f x]).
; Carry clear and r0 = a value found that isn't a function. AttributeError
; when none has it.
cl_superfind:
        ldy #8                  ; x's MRO
        lda [t0],y
        sta t1
        ldy #10
        lda [t0],y
        sta t1+2
        lda t0+2
        pha
        lda t0
        pha                     ; 3,s: the super object
        lda t1
        sta t0
        lda t1+2
        sta t0+2
        jsr cl_isclass
        bcs @cls
        jsl ts_typecell_l
        lda r0
        sta t0
        lda r0+2
        sta t0+2
@cls:   lda t0+2
        bne @mro                ; (a builtin type: object's alone)
@nn:    jmp @none
@mro:   ldy #CL_MRO
        lda [t0],y
        sta p1
        ldy #CL_MRO+2
        lda [t0],y
        sta p1+2
        lda 1,s                 ; C, in it
        sta p2
        lda 3,s
        sta p2+2
        ldy #4
        lda [p2],y
        sta t3
        ldy #6
        lda [p2],y
        sta t3+2
        ldy #4
        lda [p1],y
        asl a
        asl a
        adc #8
        sta m0                  ; (the MRO's end)
        ldy #8
@c:     cpy m0
        bcs @nn
        lda [p1],y
        cmp t3
        bne @cn
        iny
        iny
        lda [p1],y
        dey
        dey
        cmp t3+2
        beq @after
@cn:    iny
        iny
        iny
        iny
        bra @c
@after: iny                     ; the classes after it
        iny
        iny
        iny
@k:     cpy m0
        bcs @nn
        phy
        lda [p1],y
        sta t0
        iny
        iny
        lda [p1],y
        sta t0+2
        bne @heap
        lda t0                  ; object: its __init__, __eq__, __ne__,
        cmp #C_BUILTIN+4*BI_OBJECT ; __repr__, __str__ (dunders.s)
        beq @obj
        cmp #C_EXC              ; an exception class: BaseException's
        bcc @next               ; __init__, __str__, __repr__ (exc.s, U15)
        cmp #C_EXC+EX_N*4
        bcs @next
        jsr ex_mattr
        bra @cell
@obj:   jsr dn_objattr
@cell:  bcc @next
        ply
        sta r0
        stz r0+2
        bra @func
@heap:  lda p1+2                ; (cl_find's: p1, m0 ours meanwhile)
        pha
        lda p1
        pha
        lda m0
        pha
        jsr cl_find_one         ; in this class's own dict?
        pla
        sta m0
        pla
        sta p1
        pla
        sta p1+2
        bcs @got
@next:  ply
        iny
        iny
        iny
        iny
        bra @k
@got:   ply
        pla                     ; x, as it binds (cl_descbind)
        sta p2
        pla
        sta p2+2
        ldy #10
        lda [p2],y
        sta t0+2
        ldy #8
        lda [p2],y
        sta t0
        jsr cl_isclass          ; x a class: only a classmethod binds, a
        bcc @bind               ; staticmethod gives its function, the rest
        lda #DS_CLASS*2+1       ; are as they are (#30.1)
        jsr cl_isdesc
        bcs @bind
        lda #DS_STATIC*2+1
        jsr cl_isdesc
        bcc @raw
@bind:  jmp cl_descbind
@func:  pla                     ; x, to bind to
        sta p2
        pla
        sta p2+2
        ldy #10
        lda [p2],y
        sta t0+2
        ldy #8
        lda [p2],y
        sta t0
        jsr cl_isclass          ; (a class: nothing to bind to)
        bcc @bf
@raw:   clc
        rts
@bf:    sec
        rts
@none:  pla
        sta err_a
        pla
        sta err_a+2
        lda f:cn_first          ; then the super object's own: __class__
        clc                     ; (#33.2)
        adc #CN_CLASS
        cmp err_name
        bne @na
        lda err_a
        sta t0
        lda err_a+2
        sta t0+2
        jsl ts_typecell_l
        clc
        rts
@na:    ldx #ec_noattr & $FFFF
        jml ts_raise_fc_l

; Carry set and r0 = attribute err_name in the class t0's own namespace
; (not its MRO). t0 kept.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
cl_find_one:
        lda t0+2
        pha
        lda t0
        pha
        lda err_name
        jsl nm_str_l
        jsr fc_hold
        lda 1,s
        sta p2
        lda 3,s
        sta p2+2
        ldy #CL_DICT
        lda [p2],y
        sta t1
        ldy #CL_DICT+2
        lda [p2],y
        sta t1+2
        lda p0
        sta t0
        lda p0+2
        sta t0+2
        jsr cl_dget
        php
        jsr fc_drop
        plp
        pla
        sta t0
        pla
        sta t0+2
        rts

; Print the super object t0: <super: <class 'C'>, <X object>>. t0 kept.
cl_print_super:
        lda t0+2
        pha
        lda t0
        pha
        ldx #ec_suprint & $FFFF ; (C by its __name__ alone, as CPython's)
        jsl ts_puts_fc
        ldy #4
        lda [t0],y
        sta p2
        ldy #6
        lda [t0],y
        sta p2+2
        jsr cl_putcls
        ldx #ec_suclass & $FFFF
        jsl ts_puts_fc
        ldx #ec_comma & $FFFF
        jsl ts_puts_fc
        lda 1,s
        sta p2
        lda 3,s
        sta p2+2
        ldy #8                  ; <X object>: its type's name
        lda [p2],y
        sta t0
        ldy #10
        lda [p2],y
        sta t0+2
        lda #'<'
        jsl ts_putc_l
        jsl cl_puttype_l
        bcs @n
        jsl ts_typename_l
        jsl ts_puts_l
@n:     ldx #ec_suobj & $FFFF
        jsl ts_puts_fc
        pla
        sta t0
        pla
        sta t0+2
        rts

; object.__init__(self): None; any more arguments: CPython's TypeError.
bi_objinit:
        lda bi_argc
        cmp #1
        bne @bad
        lda f:bi_kwc
        bne @bad
        jsl ret_none_l
        rts
@bad:   ldx #ec_objinit & $FFFF
        jml ts_raise_fc_l

; ---- staticmethod, classmethod, property (U6) ---------------------------------

; The class t0's attribute r0, met through the class itself: a
; staticmethod gives its function; a classmethod binds its function to
; t0; a property, and the rest, are as they are.
cl_classdesc:
        lda #DS_STATIC*2+1
        jsr cl_isdesc
        bcc @ns
        ldy #DS_FUNC
        bra cl_dsfield
@ns:    lda #DS_CLASS*2+1
        jsr cl_isdesc
        bcc @x
        ldy #DS_FUNC
        jsr cl_dsfield
        jmp cl_bind
@x:     rts
; r0 = field Y of the descriptor p2.
cl_dsfield:
        lda [p2],y
        tax
        iny
        iny
        lda [p2],y
        sta r0+2
        stx r0
        rts

; r0 = attribute err_name of the descriptor t0: fget, fset, fdel, a
; staticmethod's or classmethod's __func__, __doc__ (a property's: its
; doc, else its getter's); a property's getter(), setter(), deleter()
; bound to it (<pgetter> ...). AttributeError otherwise.
cl_descattr:
        lda t0
        sta p2
        lda t0+2
        sta p2+2
        lda err_name
        sec
        sbc f:cn_first
        cmp #CN_FGET
        bne @n1
        ldy #DS_FUNC
        bra cl_dsfield
@n1:    cmp #CN_FSET
        bne @n2
        ldy #DS_FSET
        bra cl_dsfield
@n2:    cmp #CN_FDEL
        bne @n3
        ldy #DS_FDEL
        bra cl_dsfield
@n3:    cmp #CN_FUNC
        bne @n4
        ldy #DS_FUNC
        bra cl_dsfield
@n4:    cmp #CN_GETTER          ; getter, setter, deleter: bound builtins
        bcc @n5
        cmp #CN_DELETER+1
        bcs @n5
        sec
        sbc #CN_GETTER
        asl a
        asl a
        adc #C_BUILTIN+4*BI_PGETTER
        sta r0
        stz r0+2
        jmp cl_bind
@n5:    cmp #CN_DOC
        bne @no
        ldy #DS_DOC             ; __doc__: its own, else its getter's
        jsr cl_dsfield
        lda r0+2
        bne @x
        lda r0
        cmp #C_NONE
        bne @x
        ldy #DS_FUNC
        jsr cl_dsfield
        lda r0+2
        beq @x                  ; (none: None)
        lda r0
        sta t0
        lda r0+2
        sta t0+2
        jsl mt_data_l           ; (a function's __doc__)
@x:     rts
@no:    lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        ldx #ec_noattr & $FFFF
        jml ts_raise_fc_l

; p0 = a new descriptor of kind A (DS_*), its functions and doc None.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
ds_new: pha
        lda #DS_SIZE
        ldx #TY_DESCR
        jsl ts_alloc_l
        pla
        asl a
        ora #$0001
        ldy #DS_KIND
        sta [p0],y
        lda #$0000
        iny
        iny
        sta [p0],y
@z:     iny
        iny
        lda #C_NONE
        sta [p0],y
        iny
        iny
        lda #$0000
        sta [p0],y
        cpy #DS_SIZE-2
        bcc @z
        rts

; The new descriptor p0's field Y = argument A (when it was given).
; Entry A16 I16; exit A16 I16. A, X clobbered.
ds_arg: cmp bi_argc
        bcs @x
        phy
        jsr fc_arg
        ply
        lda t0
        sta [p0],y
        iny
        iny
        lda t0+2
        sta [p0],y
@x:     rts

; staticmethod(f), classmethod(f).
bi_staticm:
        lda #DS_STATIC
        bra ds_one
bi_classm:
        lda #DS_CLASS
ds_one: pha
        ldx #1
        ldy #1
        jsl bi_nargs_l
        pla
        jsr ds_new
        lda #0
        ldy #DS_FUNC
        jsr ds_arg
        jmp fc_p0_r0

; property(fget=None, fset=None, fdel=None, doc=None), by position or
; by keyword (#29.2).
bi_property:
        lda bi_argc             ; at most 4, by position and keyword
        clc
        adc f:bi_kwc
        cmp #5
        bcc @n
        sta err_n
        ldx #ec_prop4 & $FFFF
        jml ts_raise_fc_l
@n:     lda #DS_PROP
        jsr ds_new
        lda #0
        ldy #DS_FUNC
        jsr ds_arg
        lda #1
        ldy #DS_FSET
        jsr ds_arg
        lda #2
        ldy #DS_FDEL
        jsr ds_arg
        lda #3
        ldy #DS_DOC
        jsr ds_arg
        lda f:bi_kwc
        beq @x
        jsr pp_kw
@x:     jmp fc_p0_r0

; property()'s keywords, each into its field of the new property p0:
; CPython's TypeErrors for any other, or for one given by position too.
; Entry A16 I16; exit A16 I16. A, X, Y, p2, m0 clobbered.
pp_kw:  lda f:bi_kwt
        sta p2
        lda f:bi_kwt+2
        sta p2+2
        ldx #$0000              ; keyword X
@k:     txa
        cmp f:bi_kwc
        bcs @x
        asl a
        asl a
        adc #8
        tay
        lda [p2],y
        lsr a
        lsr a
        sta err_n               ; (its name, for the messages)
        sec
        sbc f:cn_first
        cmp #CN_DOCKW
        beq @doc
        sec                     ; fget, fset, fdel: 0, 1, 2
        sbc #CN_FGET
        cmp #3
        bcc @f
        ldx #ec_kwunexp & $FFFF
        jml ts_raise_fc_l
@doc:   lda #3
@f:     cmp bi_argc
        bcc @both
        asl a
        asl a
        adc #DS_FUNC
        sta m0                  ; (its field)
        txa
        clc
        adc bi_argc
        asl a
        asl a
        tay
        lda [bi_args],y
        pha
        iny
        iny
        lda [bi_args],y
        ldy m0
        iny
        iny
        sta [p0],y
        dey
        dey
        pla
        sta [p0],y
        inx
        bra @k
@x:     rts
@both:  inc a                   ; argument for property() given by name
        sta err_b               ; ('fget') and position (1)
        ldx #ec_propboth & $FFFF
        jml ts_raise_fc_l

; r0 = a new dict, a snapshot of the class t0's namespace: C.__dict__
; and vars(C) (#31.2; CPython's is a live mappingproxy, a pinned
; deviation).
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
cl_dsnap:
        lda t0+2
        pha
        sta p0+2
        lda t0
        pha                     ; 5,s: the class (held)
        sta p0
        jsr fc_hold
        lda #TY_DICT
        jsl ht_new_l
        lda r0
        sta p0
        lda r0+2
        sta p0+2
        jsr fc_hold             ; (the snapshot)
        pea $0000               ; 3,s: the entries done
        pea 12                  ; 1,s: the next's value (4 + 8)
@e:     lda 5,s                 ; t3 = the namespace
        sta p2
        lda 7,s
        sta p2+2
        ldy #CL_DICT
        lda [p2],y
        sta t3
        ldy #CL_DICT+2
        lda [p2],y
        sta t3+2
        ldy #6
        lda [t3],y
        cmp 3,s
        beq @done
        bcc @done
        lda 3,s
        inc a
        sta 3,s
        ldy #14                 ; p2 = its entries
        lda [t3],y
        sta p2+2
        ldy #12
        lda [t3],y
        sta p2
        lda 1,s
        tay
        lda [p2],y
        sta t2
        iny
        iny
        lda [p2],y
        sta t2+2
        tya
        sec
        sbc #6
        tay
        lda [p2],y
        sta t1
        iny
        iny
        lda [p2],y
        sta t1+2
        lda 1,s
        clc
        adc #12
        sta 1,s
        lda t1
        ora t1+2
        beq @e                  ; (a deleted entry)
        jsr fc_hd_t0_key        ; t0 = the snapshot
        jsl dict_set_l
        bra @e
@done:  pla
        pla
        jsr fc_hd_t0_key
        jsr fc_drop
        jsr fc_drop
        lda t0
        sta r0
        lda t0+2
        sta r0+2
        pla
        pla
        rts

; vars(x): an instance's __dict__, a class's snapshot (cl_dsnap); vars()
; alone (the locals) is refused, a deviation.
bi_vars:
        ldx #0
        ldy #1
        jsl bi_nargs_l
        lda bi_argc
        bne @a
        ldx #ec_vars0 & $FFFF
        jml ts_raise_fc_l
@a:     lda #0
        jsr fc_arg
        lda t0+2
        beq @bad
        lda t0
        and #$0003
        bne @bad
        lda [t0]
        and #$00FF
        cmp #TY_CLASS
        bne @nm
        jmp cl_dsnap
@nm:    cmp #TY_MODULE          ; (a module's: its dict itself, T6a U2)
        bne @ni
        ldy #MO_DICT
        lda [t0],y
        sta r0
        iny
        iny
        lda [t0],y
        sta r0+2
        rts
@ni:    cmp #TY_EXC             ; (an exception's dict: U15b)
        beq @inst
        cmp #TY_INST
        bne @bad
@inst:
        jsr cl_idict
        bcc @bad
        lda t3
        sta r0
        lda t3+2
        sta r0+2
        rts
@bad:   ldx #ec_vars & $FFFF
        jml ts_raise_fc_l

; <pgetter>(p, f), <psetter>(p, f), <pdeleter>(p, f): a copy of the
; property p with its getter, setter or deleter f (p.getter(f) ...).
bi_pgetter:
        ldy #DS_FUNC
        bra ds_copy
bi_psetter:
        ldy #DS_FSET
        bra ds_copy
bi_pdeleter:
        ldy #DS_FDEL
ds_copy:
        phy
        ldx #2
        ldy #2
        jsl bi_nargs_l
        lda #DS_PROP
        jsr ds_new
        lda #0                  ; p's fields
        jsr fc_arg
        ldy #DS_FUNC
@c:     lda [t0],y
        sta [p0],y
        iny
        iny
        cpy #DS_SIZE
        bcc @c
        ply                     ; and f in its place
        lda #1
        jsr ds_arg
        jmp fc_p0_r0

; ---- a property's frames (U6) --------------------------------------------------

; LOAD_ATTR / LOAD_METHOD / DELETE_ATTR met a property: [x] on the stack
; becomes [f x], f = tc_fn (its getter or deleter), and its call is made
; ready for vm_push (bi_*, p1 = its code; vm_ip past the op), the caller
; waiting with kind A (0: a plain value; FRK_PROPM; FRK_DROPA).
; Entry A16 I16, DBR $FC; exit A16 I16. A, X, Y, t0, p2 clobbered.
dn_attrcall:
        sta f:fr_knext
        lda vm_sp               ; x: up a cell (CO_SPARE)
        sec
        sbc #4
        sta p2
        sta f:bi_base
        lda vm_sp+2
        sta p2+2
        sta f:bi_base+2
        sta bi_args+2
        lda [p2]
        ldy #4
        sta [p2],y
        ldy #2
        lda [p2],y
        ldy #6
        sta [p2],y
        lda p2
        clc
        adc #4
        sta bi_args
        adc #4
        sta vm_sp
        lda #1
        sta bi_argc
        bra dn_fcall
; STORE_ATTR met a property: [v x] becomes [f x v], f = tc_fn (its
; setter), its call made ready, the caller waiting with FRK_DROPA.
dn_setcall:
        lda #FRK_DROPA
        sta f:fr_knext
        lda vm_sp               ; v: up two cells
        sec
        sbc #8
        sta p2
        sta f:bi_base
        lda vm_sp+2
        sta p2+2
        sta f:bi_base+2
        sta bi_args+2
        lda [p2]
        ldy #8
        sta [p2],y
        ldy #2
        lda [p2],y
        ldy #10
        sta [p2],y
        lda p2
        clc
        adc #4
        sta bi_args
        adc #8
        sta vm_sp
        lda #2
        sta bi_argc
; f (tc_fn, a Python function) into the callee's slot, tc_fn cleared, p1
; = its code, vm_ip past the op.
dn_fcall:
        lda #$0000
        sta f:bi_kwc
        lda f:tc_fn
        sta [p2]
        sta t0
        lda f:tc_fn+2
        ldy #2
        sta [p2],y
        sta t0+2
        lda #$0000
        sta f:tc_fn
        sta f:tc_fn+2
        lda t0
        sta t2
        lda t0+2
        sta t2+2
        jsr cl_isfunc
        bcs @fn
        lda #$0000
        sta f:fr_knext
        ldx #ec_propfn & $FFFF
        jml ts_raise_fc_l
@fn:    ldy #FN_CODE
        lda [t0],y
        sta p1
        ldy #FN_CODE+2
        lda [t0],y
        sta p1+2
        lda vm_ip
        clc
        adc #OPL_ATTR
        sta vm_ip
        rts

; ---- its messages (#13: in $FC, raised through ts_raise_fc_l, printed
; through ts_puts_fc) -------------------------------------------------------
ec_clsattr: .byte "AttributeError: type object ",7," has no attribute '",1,"'",0
ec_mroro: .byte "AttributeError: attribute '__mro__' of 'type' objects is not writable",0
ec_setbases: .byte "TypeError: Threadsnake can't change a class's __bases__",0
ec_bases1: .byte "TypeError: can only assign tuple to ",0
ec_bases0: .byte "TypeError: can only assign non-empty tuple to ",0
ec_basesof: .byte ".__bases__, not ",0
ec_basese: .byte ".__bases__, not ()",0
ec_del0: .byte "TypeError: cannot delete '",0
ec_del1: .byte "' attribute of immutable type '",0
ec_clsbase: .byte "TypeError: bases must be classes",0
ec_bibase: .byte "TypeError: Threadsnake can't subclass the builtin type '",0
ec_bibase1: .byte "'",0
ec_nbase0: .byte "TypeError: type '",0
ec_nbase1: .byte "' is not an acceptable base type",0
ec_bases: .byte "TypeError: a class has at most 63 bases in Threadsnake",0
ec_dupbase: .byte "TypeError: duplicate base class ",0
ec_mro: .byte "TypeError: Cannot create a consistent method resolution order (MRO) for bases ",0
ec_comma: .byte ", ",0
ec_sub1: .byte "TypeError: issubclass() arg 1 must be a class",0
ec_sub2: .byte "TypeError: issubclass() arg 2 must be a class, a tuple of classes, or a union",0
ec_t3a: .byte "TypeError: type.__new__() argument 1 must be str, not ",2,0
ec_t3b: .byte "TypeError: type.__new__() argument 2 must be tuple, not ",2,0
ec_t3c: .byte "TypeError: type.__new__() argument 3 must be dict, not ",2,0
ec_mkargs: .byte "TypeError: <mkclass>() takes 3 or 4 arguments",0
ec_mkcode: .byte "TypeError: <mkclass>() argument 4 must be code, not ",2,0
ec_cnas0: .byte "TypeError: can only assign string to ",0
ec_cnas1: .byte ".__name__, not '",0
ec_cnas2: .byte ".__qualname__, not '",0
ec_typeerr: .byte "TypeError: ",0
ec_noargs: .byte "() takes no arguments",0
ec_nokwc: .byte "() takes no keyword arguments",0
ec_exfield: .byte "AttributeError: Threadsnake can't set or delete an exception's '",1,"'",0
ec_ownclass: .byte "TypeError: Threadsnake takes C() here, not C, when C has an __init__ of its own",0
ec_excself: .byte "TypeError: descriptor '__init__' requires a 'BaseException' object",0
ec_object: .byte "object",0
ec_initnone: .byte "TypeError: __init__() should return None, not '",3,"'",0
ec_initfn: .byte "TypeError: __init__ is not a function (T4 U6)",0
ec_nodict: .byte "AttributeError: '",2,"' object has no attribute '",1,"' and no __dict__ for setting new attributes",0
ec_objargs: .byte "TypeError: object() takes no arguments",0
ec_objat: .byte " object at 0x",0
ec_bound: .byte "<bound method ",0
ec_of:  .byte " of ",0
ec_attrname: .byte "TypeError: attribute name must be string, not '",2,"'",0
ec_su0: .byte "RuntimeError: super(): no arguments",0
ec_sucell: .byte "RuntimeError: super(): __class__ cell not found",0
ec_suempty: .byte "RuntimeError: super(): empty __class__ cell",0
ec_suargs: .byte "TypeError: super() takes no arguments or two in Threadsnake",0
ec_su1: .byte "TypeError: super() argument 1 must be a type, not ",2,0
ec_su2a: .byte "TypeError: super(type, obj): obj (instance of ",0
ec_su2b: .byte ") is not an instance or subtype of type (",0
ec_su2c: .byte ").",0
ec_suprint: .byte "<super: <class '",0
ec_suclass: .byte "'>",0
ec_suobj: .byte " object>>",0
ec_objinit: .byte "TypeError: object.__init__() takes exactly one argument (the instance to initialize)",0
ec_prop0: .byte "AttributeError: property ",0
ec_prop1: .byte "of '",0
ec_prop2: .byte "' ",0
ec_propg: .byte "' object has no getter",0
ec_props: .byte "' object has no setter",0
ec_propd: .byte "' object has no deleter",0
ec_propfn: .byte "TypeError: a property's function must be a Python function in Threadsnake",0
ec_noname: .byte "AttributeError: Threadsnake's attribute names aren't empty",0
ec_typeobj: .byte "AttributeError: type object '",0
ec_attrq: .byte "AttributeError: '",0
ec_object0: .byte "' object",0
ec_noattr1: .byte " has no attribute '",0
ec_prop4: .byte "TypeError: property() takes at most 4 arguments (",5," given)",0
ec_propboth: .byte "TypeError: argument for property() given by name ('",8,"') and position (",6,")",0
ec_vars: .byte "TypeError: vars() argument must have __dict__ attribute",0
ec_vars0: .byte "TypeError: vars() needs an argument in Threadsnake",0
