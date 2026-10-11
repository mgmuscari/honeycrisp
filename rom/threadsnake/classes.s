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
        asl a
        asl a
        tax
        lda f:nm_globals,x
        sta r0
        lda f:nm_globals+2,x
        sta r0+2
        ora r0
        bne @x
        ldx #e_name & $FFFF
        jml ts_raise_l
@x:     rts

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
        ldx #e_name & $FFFF
        jml ts_raise_l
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
; the bases (a tuple of classes; () is (object,)), its namespace ns (the
; dict its body filled) and its __qualname__ from the body's code (the
; functions and classes around it). Until U4, at most one base.
bi_mkclass:
        lda #1                  ; the bases: each a class, or object
        jsr fc_arg
        ldy #4
        lda [t0],y
        sta m1                  ; how many
        ldy #8
@b:     tya
        lsr a
        lsr a
        dec a
        dec a
        cmp m1
        bcs @bok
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
@bok:   lda m1
        cmp #2
        bcc @one
        ldx #ec_clsmulti & $FFFF
        jml ts_raise_fc_l
@one:   lda #CL_SIZE            ; the class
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
        cpy #CL_SIZE
        bcc @z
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
        lda p0
        sta t0
        lda p0+2
        sta t0+2
@given: lda #0
        jsr fc_hd_t1_class
        ldy #CL_BASES
        jsr cl_put_t0
        ldy #8                  ; its MRO: itself, then its base's (or
        lda [t0],y              ; object)
        sta t2
        ldy #10
        lda [t0],y
        sta t2+2
        beq @obj
        ldy #CL_MRO             ; a class: its MRO after it
        lda [t2],y
        tax
        ldy #CL_MRO+2
        lda [t2],y
        sta t2+2
        stx t2
        ldy #4
        lda [t2],y
        inc a
        bra @mro
@obj:   lda #2
@mro:   pha
        jsl tp_new_l            ; (t2 is reachable from the bases: held)
        pla
        jsr cl_mro_fill
        lda #0
        jsr fc_hd_t1_class
        lda p0
        sta t0
        lda p0+2
        sta t0+2
        ldy #CL_MRO
        jsr cl_put_t0
        lda #3                  ; its __qualname__, from the body's code
        jsr fc_arg
        lda t0
        sta p1
        lda t0+2
        sta p1+2
        jsr cl_qualstr
        lda #0
        jsr fc_hd_t1_class
        lda r0
        sta t0
        lda r0+2
        sta t0+2
        ldy #CL_QUAL
        jsr cl_put_t0
        lda t1                  ; r0 = the class
        sta r0
        lda t1+2
        sta r0+2
        jmp fc_drop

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

; The new MRO tuple p0 of A items: the class (the newest hold) first,
; then object (A = 2, no class base), or the base's MRO, t2.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
cl_mro_fill:
        pha
        lda f:gc_tmpn           ; the class: [0]
        tax
        lda f:gc_tmp-4,x
        ldy #8
        sta [p0],y
        lda f:gc_tmp-2,x
        ldy #10
        sta [p0],y
        pla
        lda t2+2                ; no class base: object
        bne @copy
        lda #C_BUILTIN+4*BI_OBJECT
        ldy #12
        sta [p0],y
        lda #$0000
        ldy #14
        sta [p0],y
        rts
@copy:  ldy #4                  ; the base's MRO, from [1]
        lda [t2],y
        sta m0
        ldx #$0000              ; X: item i's offset from the first
@c:     txa
        lsr a
        lsr a
        cmp m0
        bcs @x
        txa
        clc
        adc #8
        tay
        lda [t2],y
        pha
        iny
        iny
        lda [t2],y
        iny
        iny
        iny
        iny
        sta [p0],y
        dey
        dey
        pla
        sta [p0],y
        inx
        inx
        inx
        inx
        bra @c
@x:     rts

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
        lda t0+2
        pha
        lda t0
        pha                     ; 5,s: the class
        lda err_name
        jsl nm_str_l
        jsr fc_hold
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
        php
        jsr fc_drop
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
@mro:   jsr cl_find
        bcs @x
        lda f:cn_first          ; __doc__: None, as type's
        clc
        adc #CN_DOC
        cmp err_name
        bne cl_noattr
        jsl ret_none_l
@x:     rts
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
        cmp #TY_INST
        bne @cls
        jmp cl_isetattr
@cls:   jsr cl_field
        bcc @ns
        cpy #CL_QUAL+4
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
@ro:    ldx #ec_clsro & $FFFF
        jml ts_raise_fc_l
@ns:    lda t1                  ; t2 = the value, t1 = the key, t0 = its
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
        lda p0
        sta t1
        lda p0+2
        sta t1+2
        pla
        sta p2
        pla
        sta p2+2
        ldy #CL_DICT
        lda [p2],y
        sta t0
        ldy #CL_DICT+2
        lda [p2],y
        sta t0+2
        jsl dict_set_l
        jmp fc_drop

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
        cmp #TY_INST
        bne @cls
        jmp cl_idelattr
@cls:   jsr cl_field
        bcc @ns
        ldx #ec_clsro & $FFFF
        jml ts_raise_fc_l
@ns:    lda t0+2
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
        lda #IN_SIZE
        ldx #TY_INST
        jsl ts_alloc_l          ; (a collection clobbers t0: the class is
        lda f:bi_base           ; in the callee's slot)
        sta p2
        lda f:bi_base+2
        sta p2+2
        lda [p2]
        sta t0
        ldy #2
        lda [p2],y
        sta t0+2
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
        lda f:bi_base           ; the instance in the callee's slot (the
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
        lda bi_argc             ; none: no arguments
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

; TypeError: C() takes no arguments (the instance r0's class). Never
; returns.
cl_noargs:
        jsl ts_err_begin_l
        ldx #ec_typeerr & $FFFF
        jsl ts_puts_fc
        jsr cl_putname
        ldx #ec_noargs & $FFFF
        jsl ts_puts_fc
        jml ts_err_end_l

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
        lda t0+2                ; FRK_INIT: None, and nothing to push
        bne @notnone
        lda t0
        cmp #C_NONE
        bne @notnone
        rts
@notnone:
        lda vm_ip               ; (the call's start: CALL and its kinds are
        sec                     ; 2 bytes)
        sbc #2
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
        cmp #TY_BOUND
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
        ldx #e_noattr & $FFFF
        jml ts_raise_l
@inst:  jsr cl_method
        bcc @x
        jmp cl_bind             ; a function: bound to it
@x:     rts

; Carry set and r0 = the function the instance t0's class has for
; err_name, when its own attributes don't hide it (LOAD_METHOD calls it
; with t0 first, unbound: methods.s); else carry clear and r0 = the
; attribute (cl_instattr's). t0 kept. AttributeError when there is none.
cl_method:
        lda f:cn_first
        clc
        adc #CN_CLASS
        cmp err_name
        bne @ncls
        ldy #IN_CLASS           ; __class__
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
@nd:    ldy #IN_DICT+2          ; its own?
        lda [t0],y
        beq @class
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
        bcc @class
        clc                     ; (as it is: never bound)
        rts
@class: ldy #IN_CLASS+2         ; its class's (object's: none)
        lda [t0],y
        beq cl_inoattr
        lda t0+2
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
        bcc cl_inoattr
        lda r0                  ; a function: carry set
        sta t2
        lda r0+2
        sta t2+2
        jmp cl_isfunc
; AttributeError: 'C' object has no attribute 'x' (t0). Never returns.
cl_inoattr:
        lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        ldx #e_noattr & $FFFF
        jml ts_raise_l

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
; carry clear when it can't have one (object's).
; Entry A16 I16; exit A16 I16. A, X, Y, p0 clobbered.
cl_idict:
        ldy #IN_CLASS+2
        lda [t0],y
        bne @ok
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
        ldy #IN_DICT+2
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
        cmp #TY_INST
        bne @no
        lda t0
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
        lda t0+2
        pha
        lda t0
        pha
        lda #'<'
        jsl ts_putc_l
        ldy #IN_CLASS+2
        lda [t0],y
        beq @obj
        ldx #ec_main & $FFFF
        jsl ts_puts_fc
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

; ---- its messages (#13: in $FC, raised through ts_raise_fc_l, printed
; through ts_puts_fc) -------------------------------------------------------
ec_clsattr: .byte "AttributeError: type object ",7," has no attribute '",1,"'",0
ec_clsro: .byte "AttributeError: readonly attribute",0
ec_clsbase: .byte "TypeError: bases must be classes",0
ec_clsmulti: .byte "TypeError: more than one base comes with T4 U4",0
ec_cnas0: .byte "TypeError: can only assign string to ",0
ec_cnas1: .byte ".__name__, not '",0
ec_cnas2: .byte ".__qualname__, not '",0
ec_typeerr: .byte "TypeError: ",0
ec_noargs: .byte "() takes no arguments",0
ec_object: .byte "object",0
ec_initnone: .byte "TypeError: __init__() should return None, not '",3,"'",0
ec_initfn: .byte "TypeError: __init__ is not a function (T4 U6)",0
ec_nodict: .byte "AttributeError: '",2,"' object has no attribute '",1,"' and no __dict__ for setting new attributes",0
ec_objargs: .byte "TypeError: object() takes no arguments",0
ec_main: .byte "__main__.",0
ec_objat: .byte " object at 0x",0
ec_bound: .byte "<bound method ",0
ec_of:  .byte " of ",0
