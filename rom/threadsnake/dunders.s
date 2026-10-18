; =====================================================================
; Dunders (T4 U7 on: docs/design/threadsnake-tier1.md "T4 plan"), in
; bank $FC. An opcode meeting an instance finds the method on its class
; and readies its frame (path 1): $FE's handler is only a type test and
; one jsl here (#15.1), then vm_push. The caller waits with a kind
; (FRK_BIN*), and dn_ret's dn_binret takes the method's result: the
; next method on NotImplemented, or the op run natively once (dn_skip),
; which then raises CPython's TypeError at the op (#10), or does what
; the native operands do.
;
; A class's CL_DMASK (classes.s cl_fresh, on the epoch) has a bit per
; dunder family its MRO defines (dn_kbit), so a lookup that can't find
; anything isn't made.
; =====================================================================

; The names a class and the dunders use, cn_first on (objects.s
; cn_intern): CN_* order, then DN_* (NotImplemented's first), each a str
; object in ROM (defs.s NAMESTR), which dicts.s nm_str hands out, so a
; dunder's lookup never allocates (#58.2).
        .align 4
cn_strs:
        NAMESTR 4, "<ns>"
        NAMESTR 10, "__module__"
        NAMESTR 12, "__qualname__"
        NAMESTR 9, "__bases__"
        NAMESTR 7, "__mro__"
        NAMESTR 7, "__doc__"
        NAMESTR 8, "__main__"
        NAMESTR 8, "__init__"
        NAMESTR 9, "__class__"
        NAMESTR 8, "__dict__"
        NAMESTR 8, "__self__"
        NAMESTR 8, "__func__"
        NAMESTR 3, "mro"
        NAMESTR 13, "__classcell__"
        NAMESTR 4, "fget"
        NAMESTR 4, "fset"
        NAMESTR 4, "fdel"
        NAMESTR 6, "getter"
        NAMESTR 6, "setter"
        NAMESTR 7, "deleter"
        NAMESTR 3, "doc"
        NAMESTR 9, "__enter__"
        NAMESTR 8, "__exit__"
        NAMESTR 11, "__globals__"
        NAMESTR 12, "__builtins__"
dn_strs:                        ; (DN_NOTIMPL on)
        NAMESTR 14, "NotImplemented"
        NAMESTR 7, "__add__"
        NAMESTR 7, "__sub__"
        NAMESTR 7, "__mul__"
        NAMESTR 12, "__floordiv__"
        NAMESTR 7, "__mod__"
        NAMESTR 7, "__pow__"
        NAMESTR 10, "__lshift__"
        NAMESTR 10, "__rshift__"
        NAMESTR 7, "__and__"
        NAMESTR 7, "__xor__"
        NAMESTR 6, "__or__"
        NAMESTR 8, "__radd__"
        NAMESTR 8, "__rsub__"
        NAMESTR 8, "__rmul__"
        NAMESTR 13, "__rfloordiv__"
        NAMESTR 8, "__rmod__"
        NAMESTR 8, "__rpow__"
        NAMESTR 11, "__rlshift__"
        NAMESTR 11, "__rrshift__"
        NAMESTR 8, "__rand__"
        NAMESTR 8, "__rxor__"
        NAMESTR 7, "__ror__"
        NAMESTR 8, "__iadd__"
        NAMESTR 8, "__isub__"
        NAMESTR 8, "__imul__"
        NAMESTR 13, "__ifloordiv__"
        NAMESTR 8, "__imod__"
        NAMESTR 8, "__ipow__"
        NAMESTR 11, "__ilshift__"
        NAMESTR 11, "__irshift__"
        NAMESTR 8, "__iand__"
        NAMESTR 8, "__ixor__"
        NAMESTR 7, "__ior__"
        NAMESTR 7, "__neg__"
        NAMESTR 7, "__pos__"
        NAMESTR 10, "__invert__"
        NAMESTR 6, "__eq__"
        NAMESTR 6, "__ne__"
        NAMESTR 6, "__lt__"
        NAMESTR 6, "__le__"
        NAMESTR 6, "__gt__"
        NAMESTR 6, "__ge__"
        NAMESTR 12, "__contains__"
        NAMESTR 7, "__str__"
        NAMESTR 8, "__repr__"
        NAMESTR 8, "__iter__"
        NAMESTR 8, "__next__"
        NAMESTR 7, "__len__"
        NAMESTR 8, "__bool__"
        NAMESTR 11, "__getitem__"
        NAMESTR 11, "__setitem__"
        NAMESTR 11, "__delitem__"
        NAMESTR 8, "__call__"
        NAMESTR 12, "__reversed__"
        NAMESTR 8, "__hash__"
        NAMESTR 10, "__format__"
        .assert * - cn_strs = (CN_N + DN_N) * NS_SIZE, "a class's or a dunder's name without its str"

; A = the CL_DMASK bit of dunder A (DN_FWD + A): a binary family's three
; share one (0-10), the unary ones have theirs (11-13), the comparisons
; share 14, __contains__ has 15, __str__ and __repr__ share 16.
; Entry A16 I16; exit A16 I16.
dn_kbit:
        cmp #DN_LEN-DN_FWD      ; (U11's: their own bits, 19 on)
        bcc @u10
        sec
        sbc #DN_LEN-DN_FWD-19
        rts
@u10:   cmp #DN_NEXT-DN_FWD
        bcs @nx
        cmp #DN_ITER-DN_FWD
        bcs @it
        cmp #DN_STR-DN_FWD
        bcs @s
        cmp #DN_CONTAINS-DN_FWD
        bcs @c
        cmp #DN_CMP-DN_FWD
        bcs @r
        cmp #DN_UNARY-DN_FWD
        bcs @u
@m:     cmp #DF_N
        bcc @x
        sbc #DF_N
        bra @m
@u:     sbc #DN_UNARY-DN_FWD-DF_N
@x:     rts
@r:     lda #14
        rts
@c:     lda #15
        rts
@s:     lda #16
        rts
@it:    lda #17
        rts
@nx:    lda #18
        rts
; A = CL_DMASK's bit A as a word, Y = its word's offset in a class.
; Entry A16 I16; exit A16 I16. X clobbered.
dn_mbit:
        ldy #CL_DMASK
        cmp #16
        bcc @lo
        sbc #16
        ldy #CL_DMASK+2
@lo:    asl a
        tax
        lda f:dn_bits,x
        rts
; CL_DMASK's bits, by dn_kbit.
dn_bits: .word $0001, $0002, $0004, $0008, $0010, $0020, $0040, $0080
        .word $0100, $0200, $0400, $0800, $1000, $2000, $4000, $8000

; Carry set and A = the family (DF_*) of the op A (B_*, augmented or
; not); carry clear when it has none (comparisons, is, in).
; Entry A16 I16; exit A16 I16.
dn_family:
        and #B_INPLACE-1
        cmp #B_MOD+1
        bcc @y
        cmp #B_POW
        bcc @n
        cmp #B_OR+1
        bcs @n
        sbc #B_POW-DF_FAM5-1    ; (carry clear: one more)
@y:     sec
        rts
@n:     clc
        rts
DF_FAM5    = 5                  ; B_POW's family

; Carry set and t0 = the class of the operand X bytes below vm_sp (8:
; a, 4: b) when it's an instance of one (object's: none).
; Entry A16 I16; exit A16 I16. A, Y, p2 clobbered.
dn_cls:
        stx p2
        lda vm_sp
        sec
        sbc p2
        sta p2
        lda vm_sp+2
        sta p2+2
        lda [p2]
        sta t0
        ldy #2
        lda [p2],y
        sta t0+2
; ...for the cell t0.
dn_icls:
        lda t0+2
        beq @no
        lda t0
        and #$0003
        bne @no
        lda [t0]
        and #$00FF
        cmp #TY_INST
        beq @i
        cmp #TY_EXC             ; (an exception of a class's own: U15)
        bne @no
@i:     ldy #IN_CLASS+2
        lda [t0],y
        beq @no
        tax
        ldy #IN_CLASS
        lda [t0],y
        sta t0
        stx t0+2
        sec
        rts
@no:    clc
        rts

; Carry set and r0 = dunder A (DN_FWD + A) as the class of the operand X
; bytes below vm_sp finds it, when that's an instance; carry clear when
; it isn't, or its class has none (CL_DMASK first). t0 = its class.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
dn_find:
        pha
        jsr dn_cls
        pla
        bcs dn_findt
        clc
        rts
; ...dunder A of the class t0 (t0 kept).
dn_findt:
        pha
        lda t0
        sta p1
        lda t0+2
        sta p1+2
        jsr cl_fresh
        lda 1,s
        jsr dn_kbit
        jsr dn_mbit
        and [p1],y
        beq @no
        pla
        clc
        adc f:cn_first
        adc #DN_FWD
        sta err_name
        jmp cl_find
@no:    pla
        clc
        rts

; p1 = the code of the function r0, a Python function; TypeError (a
; deviation) for anything else as a dunder.
; Entry A16 I16; exit A16 I16. A, Y, t2 clobbered.
dn_code:
        lda r0
        sta t2
        lda r0+2
        sta t2+2
        jsr cl_isfunc
        bcc @bad
        ldy #FN_CODE
        lda [t2],y
        sta p1
        ldy #FN_CODE+2
        lda [t2],y
        sta p1+2
        lda #$0000
        sta f:bi_kwc
        rts
@bad:   lda #$0000
        sta f:fr_knext
        ldx #ec_dnfunc & $FFFF
        jml ts_raise_fc_l

; ---- BINARY ---------------------------------------------------------------

; BINARY met an instance (vm.s op_binary: [a b] on the stack, vm_ip at
; the op, A = the op): carry set and the first dunder's frame ready for
; vm_push; carry clear and A kept when there is none (the op runs
; natively).
dn_binop:
        pha
        lda #DP_START
        jsr dn_step
        bcs @x
        lda vm_sp               ; (t0, t1 = a, b again, as op_binary had
        sec                     ; them)
        sbc #8
        sta p2
        lda vm_sp+2
        sta p2+2
        lda [p2]
        sta t0
        ldy #2
        lda [p2],y
        sta t0+2
        iny
        iny
        lda [p2],y
        sta t1
        iny
        iny
        lda [p2],y
        sta t1+2
        clc
@x:     pla
        rts

; dn_ret's for FRK_BINI .. FRK_CONT (X; t0 = the method's result). In
; [a b]'s place goes: __contains__'s answer as a bool (not in: the other
; one); a method's NotImplemented-or-not value (FRK_CMPFN/RN: __eq__'s
; for !=, inverted). On NotImplemented, the next method's frame (carry
; set), or the op once more, natively (dn_skip; carry clear).
dn_binret:
        cpx #FRK_TRB1           ; (U11's: their own)
        bcc @nu
        jmp dn_u11ret
@nu:    cpx #FRK_REDO1          ; (gen_opcall's re-runs: #42)
        bcc @nre
        jmp dn_redoret
@nre:   cpx #FRK_ITER           ; (iteration's: their own)
        bcc @nit
        jmp dn_iterret
@nit:   cpx #FRK_STR            ; (str(), repr(): their own)
        bcc @bin
        jmp dn_strret
@bin:   lda f:dn_rkinds-FRK_BINI,x ; (b's left a copy of a above [a b])
        and #$00FF
        beq @n
        jsr dn_drop
@n:     cpx #FRK_CONT
        bne @nc
        lda vm_ip               ; in: a bool; not in: the other one (vm_ip
        dec a                   ; past the op: its B_* just before)
        sta p2
        lda vm_ip+2
        sta p2+2
        lda [p2]
        and #$00FF
        pha
        jsl ts_truth_l
        sta m0
        pla
        cmp #B_NOTIN
        bne @in
        lda m0
        eor #$0001
        sta m0
@in:    lda m0
        bne @t
@f:     lda #C_FALSE
        bra @b
@t:     lda #C_TRUE
@b:     sta t0
        stz t0+2
        bra @val
@nc:    lda t0+2
        bne @v
        lda t0
        cmp #C_NOTIMPL
        bne @v
        lda vm_ip               ; (the op's start, #10)
        sec
        sbc #OPL_BIN
        sta vm_ip
        lda f:dn_phases-FRK_BINI,x
        and #$00FF
        jsr dn_step
        bcs @x
        lda #$0001
        sta f:dn_skip
        clc
@x:     rts
@v:     cpx #FRK_CMPFN          ; __eq__'s answer for !=: inverted
        beq @inv
        cpx #FRK_CMPRN
        bne @val
@inv:   jsl ts_truth_l
        beq @t
        bra @f
@val:   jsr dn_drop
        jsr dn_drop
        lda t0
        sta [vm_sp]
        ldy #2
        lda t0+2
        sta [vm_sp],y
        lda vm_sp
        clc
        adc #4
        sta vm_sp
        clc
        rts
dn_drop:
        lda vm_sp
        sec
        sbc #4
        sta vm_sp
        rts
; Per kind FRK_BINI ..: 1 when b's method ran (a's copy above [a b]); the
; phase that follows its NotImplemented.
dn_rkinds: .byte 0, 0, 1, 0, 1, 0, 1, 1
dn_phases: .byte DP_AFTERI, DP_AFTERF, DP_AFTERR, DP_AFTERF, DP_AFTERR
        .byte DP_AFTERF, DP_AFTERR, 0
        .assert FRK_BINF = FRK_BINI + 1 && FRK_BINR = FRK_BINI + 2 && FRK_CMPF = FRK_BINI + 3 && FRK_CMPR = FRK_BINI + 4 && FRK_CMPFN = FRK_BINI + 5 && FRK_CMPRN = FRK_BINI + 6 && FRK_CONT = FRK_BINI + 7, "dn_rkinds' and dn_phases' order"

DP_START   = 0                  ; dn_step's phases
DP_AFTERI  = 1                  ; (after the __iadd__, __add__, __radd__
DP_AFTERF  = 2                  ; declined: FRK_BINI + 1 ...)
DP_AFTERR  = 3
        .assert OP_BINARY = 9, "OPL_BIN: BINARY's length (closures.s op_len)"

; The next dunder for [a b] at the op (vm_ip), in phase A, as CPython's
; binary_op1 and slot_nb_* order them: a's __iadd__ for +=; then a's
; __add__ and b's __radd__ (b's only when its class isn't a's), b's first
; when its class is under a's and overrides __radd__. Carry set: its
; frame is ready; carry clear: none left.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
dn_step:
        pha                     ; 5,s: the phase
        ldy #1
        lda [vm_ip],y
        and #$00FF
        cmp #B_EQ               ; (comparisons, in: their own order)
        bcc @arith
        cmp #B_GE+1
        bcs @nc
        pla
        brl dn_cmpstep
@nc:    cmp #B_IN
        bcc @arith
        cmp #B_NOTIN+1
        bcs @arith
        pla
        brl dn_instep
@arith: pha                     ; 3,s: the op
        jsr dn_family
        bcs @fam
        pla
        pla
        clc
        rts
@fam:   pha                     ; 1,s: its family
        lda 5,s
        bne @nst                ; (DP_START: +=, a's __iadd__ first)
        lda 3,s
        cmp #B_INPLACE
        bcc @f0
        lda 1,s
        clc
        adc #DN_INPL-DN_FWD
        ldx #8
        jsr dn_find
        bcc @f0
        lda #FRK_BINI
        bra @push
@nst:   cmp #DP_AFTERF
        bcs @after
@f0:    jsr dn_refl             ; a's __add__, b's __radd__: which first
        bcc @fwd
        jsr dn_sub
        bcs @refl
@fwd:   lda 1,s
        ldx #8
        jsr dn_find
        bcc @tryr
        lda #FRK_BINF
        bra @push
@tryr:  jsr dn_refl
        bcs @refl
@none:  pla
        pla
        pla
        clc
        rts
@after: bne @afr                ; DP_AFTERF: b's next, unless it went first
        jsr dn_refl
        bcc @none
        jsr dn_sub
        bcs @none
        bra @refl
@afr:   jsr dn_refl             ; DP_AFTERR: a's next, if b's went first
        bcc @none
        jsr dn_sub
        bcc @none
        lda 1,s
        ldx #8
        jsr dn_find
        bcc @none
        lda #FRK_BINF
        bra @push
@refl:  lda #FRK_BINR
@push:  jsr dn_push
        pla
        pla
        pla
        sec
        rts

; Carry set and r0 = b's __radd__ (the family at 3,s: dn_step's), when b
; is an instance whose class isn't a's.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
dn_refl:
        ldx #8
        jsr dn_cls
        bcs @a
        stz t1+2                ; (a: no class)
        bra @b
@a:     lda t0
        sta t1
        lda t0+2
        sta t1+2
@b:     lda t1+2
        pha
        lda t1
        pha
        ldx #4
        jsr dn_cls
        pla
        sta t1
        pla
        sta t1+2
        bcc @no
        lda t0
        cmp t1
        bne @diff
        lda t0+2
        cmp t1+2
        beq @no
@diff:  lda 3,s
        clc
        adc #DN_REFL-DN_FWD
        ldx #4
        jmp dn_find
@no:    clc
        rts

; Carry set when b's __radd__ r0 goes first: b's class is under a's, and
; a's class has no __radd__ or another one (CPython's
; method_is_overloaded).
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
dn_sub:
        lda r0+2
        pha
        lda r0
        pha                     ; (b's __radd__)
        ldx #8
        jsr dn_cls              ; t1 = a's class
        bcc @no
        lda t0
        sta t1
        lda t0+2
        sta t1+2
        ldx #4
        jsr dn_cls              ; r0 = b's: under a's?
        lda t0
        sta r0
        lda t0+2
        sta r0+2
        jsr cl_isa
        bcc @no
        lda 7,s                 ; a's __radd__: none, or another
        clc
        adc #DN_REFL-DN_FWD
        ldx #8
        jsr dn_find
        bcc @yes
        lda r0
        cmp 1,s
        bne @yes
        lda r0+2
        cmp 3,s
        bne @yes
@no:    pla
        sta r0
        pla
        sta r0+2
        clc
        rts
@yes:   pla
        sta r0
        pla
        sta r0+2
        sec
        rts

; Ready the frame of the dunder r0 for [a b] with kind A (vm_push's):
; FRK_BINI, FRK_BINF: [a b f], its arguments a, b; FRK_BINR: [a b a f],
; its arguments b, a. The caller keeps [a b] (or [a b a]); vm_ip past the
; op.
; Entry A16 I16; exit A16 I16. A, Y, p2, t2 clobbered.
dn_push:
        sta f:fr_knext
        jsr dn_code
        lda #2
        sta bi_argc
        lda vm_sp+2
        sta bi_args+2
        sta f:bi_base+2
        sta p2+2
        lda f:fr_knext          ; (b's: dn_rkinds)
        tax
        lda f:dn_rkinds-FRK_BINI,x
        and #$00FF
        bne @r
        lda vm_sp
        sec
        sbc #8
        sta bi_args
        bra @f
@r:     lda vm_sp               ; a copy of a above [a b]
        sec
        sbc #8
        sta p2
        lda [p2]
        sta [vm_sp]
        ldy #2
        lda [p2],y
        sta [vm_sp],y
        lda vm_sp
        sec
        sbc #4
        sta bi_args
        lda vm_sp
        clc
        adc #4
        sta vm_sp
@f:     lda vm_sp               ; f above them, the callee
        sta f:bi_base
        sta p2
        lda t2
        sta [p2]
        ldy #2
        lda t2+2
        sta [p2],y
        lda vm_sp
        clc
        adc #4
        sta vm_sp
        lda vm_ip
        clc
        adc #OPL_BIN
        sta vm_ip
        rts

; ---- comparisons, in (U8) ------------------------------------------------------

; dn_step's for B_EQ .. B_GE (A = the phase), as CPython's do_richcompare:
; b's reflected method first when b's class is under a's (a different
; one); a's; then b's (b's class a's own too). __ne__ that a class lacks
; is its __eq__ inverted. All declining, the native op: == is identity,
; the rest CPython's TypeError.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
dn_cmpstep:
        pha                     ; 5,s: the phase
        ldy #1
        lda [vm_ip],y
        and #$00FF
        sec
        sbc #B_EQ
        pha                     ; 3,s: which (B_* - B_EQ)
        jsr dn_cmprev
        lda #$0000
        rol a
        pha                     ; 1,s: 1 when b's goes first
        lda 5,s
        beq @start
        cmp #DP_AFTERR
        beq @aftr
        lda 1,s                 ; DP_AFTERF: b's next, unless it went first
        bne @none
        bra @rlast
@start: lda 1,s
        bne @rfirst
        jsr dn_cmpf             ; a's, then b's
        bcs @push
@rlast: jsr dn_cmpr
        bcs @push
        bra @none
@rfirst:
        jsr dn_cmpr             ; b's, then a's
        bcs @push
        bra @flast
@aftr:  lda 1,s                 ; DP_AFTERR: a's next, if b's went first
        beq @none
@flast: jsr dn_cmpf
        bcs @push
@none:  pla
        pla
        pla
        clc
        rts
@push:  jsr dn_push
        pla
        pla
        pla
        sec
        rts

; Carry set when b's reflected method goes first: a and b instances of
; different classes, b's under a's.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
dn_cmprev:
        ldx #8
        jsr dn_cls
        bcc @no
        lda t0
        sta t1
        lda t0+2
        sta t1+2
        ldx #4
        jsr dn_cls
        bcc @no
        lda t0
        cmp t1
        bne @d
        lda t0+2
        cmp t1+2
        beq @no
@d:     lda t0
        sta r0
        lda t0+2
        sta r0+2
        jmp cl_isa
@no:    clc
        rts

; a's method for the comparison at dn_cmpstep's 3,s: carry set, r0 = it
; and A = its kind; for != without __ne__, its __eq__ (FRK_CMPFN).
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
dn_cmpf:
        lda 5,s
        clc
        adc #DN_CMP-DN_FWD
        ldx #8
        jsr dn_find
        lda #FRK_CMPF
        bcs @x
        lda 5,s
        cmp #B_NE-B_EQ
        bne @no
        lda #DN_CMP-DN_FWD      ; (__eq__)
        ldx #8
        jsr dn_find
        lda #FRK_CMPFN
        bcs @x
@no:    clc
@x:     rts

; b's reflected method for the comparison at dn_cmpstep's 3,s: carry
; set, r0 = it and A = its kind (FRK_CMPR; FRK_CMPRN for != through b's
; __eq__).
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
dn_cmpr:
        lda 5,s
        tax
        lda f:dn_swap,x
        and #$00FF
        clc
        adc #DN_CMP-DN_FWD
        ldx #4
        jsr dn_find
        lda #FRK_CMPR
        bcs @x
        lda 5,s
        cmp #B_NE-B_EQ
        bne @no
        lda #DN_CMP-DN_FWD
        ldx #4
        jsr dn_find
        lda #FRK_CMPRN
        bcs @x
@no:    clc
@x:     rts
; Each comparison's reflection: == ==, != !=, < >, <= >=, > <, >= <=.
dn_swap: .byte 0, 1, 4, 5, 2, 3

; dn_step's for B_IN, B_NOT_IN: b's __contains__(a) (FRK_CONT), or none.
dn_instep:
        ldx #4
        lda #DN_CONTAINS-DN_FWD
        jsr dn_find
        bcc @x
        lda #FRK_CONT
        jsr dn_push
        sec
@x:     rts

; ---- str(), repr(), printing (U9) ---------------------------------------------

; str(x) (A = FRK_STR) or repr(x) (FRK_REPR) of the instance t0 (bi_str,
; bi_repr): carry set and its __str__ (or else __repr__) or __repr__ is
; tail-called (tc_fn, r0 = t0, fr_knext = the kind, which checks it gives
; a str); carry clear when its class has neither (the default, natively).
dn_strof:
        tax
        lda f:pr_nofr           ; (object.__repr__'s: the default, natively)
        beq @go
        clc
        rts
@go:    txa
        pha                     ; 5,s: the kind
        lda t0+2
        pha                     ; 3,s: x
        lda t0
        pha
        jsr dn_icls             ; (t0 = its class)
        bcc @no
        lda 5,s
        cmp #FRK_STR
        bne @repr
        lda #DN_STR-DN_FWD
        jsr dn_findt
        bcs @got
        lda 3,s                 ; (an exception: BaseException's __str__
        sta p2+2                ; stands before any __repr__, U15)
        lda 1,s
        sta p2
        lda [p2]
        and #$00FF
        cmp #TY_EXC
        beq @no
@repr:  lda #DN_REPR-DN_FWD
        jsr dn_findt
        bcc @no
@got:   lda r0                  ; a Python function only (a deviation)
        sta t2
        lda r0+2
        sta t2+2
        jsr cl_isfunc
        bcs @fn
        ldx #ec_dnfunc & $FFFF
        jml ts_raise_fc_l
@fn:    lda r0
        sta f:tc_fn
        lda r0+2
        sta f:tc_fn+2
        pla
        sta r0
        pla
        sta r0+2
        pla
        sta f:fr_knext
        sec
        rts
@no:    pla
        sta t0
        pla
        sta t0+2
        pla
        cmp #FRK_REPR           ; repr() without __repr__: object's, the
        bne @nr                 ; default, never __str__ (bi_repr clears
        lda #$0001              ; it after, U9b)
        sta f:pr_nofr
@nr:    clc
        rts

; dn_ret's for FRK_STR, FRK_REPR (X; t0 = the result): a str takes the
; call's place; anything else is CPython's TypeError, at the call (#10).
dn_strret:
        phx                     ; (the kind)
        jsl ts_type_l
        plx
        cmp #TY_STR
        bne @bad
        lda t0
        sta [vm_sp]
        ldy #2
        lda t0+2
        sta [vm_sp],y
        lda vm_sp
        clc
        adc #4
        sta vm_sp
        clc
        rts
@bad:   lda vm_ip
        sec
        sbc #OPL_CALL
        sta vm_ip
        lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        cpx #FRK_STR
        beq @s
        ldx #ec_reprret & $FFFF
        bra @r
@s:     ldx #ec_strret & $FFFF
@r:     jml ts_raise_fc_l

; The instance t0 is about to be printed natively (classes.s
; cl_print_inst): carry clear to go on, when its class has neither
; __str__ nor __repr__, or nothing may run a frame here (a bounded repr,
; an error's message, an exception's text: printed natively, #5.3, #7.2).
; Else a frame is needed (ts_frame_needed: the op redirected to the
; prelude, or a SystemError). t0 kept.
; Entry A16 I16; exit A16 I16. Everything but the VM registers and t0
; clobbered.
dn_prinst:
        ldy #IN_CLASS+2
        lda [t0],y
        beq @no
        sta p1+2
        ldy #IN_CLASS
        lda [t0],y
        sta p1
        jsr cl_fresh
        lda #16
        jsr dn_mbit
        and [p1],y
        beq @no
        lda f:py_brep
        ora f:pr_nofr
        bne @no
        lda ts_flags
        and #TSF_ERRMSG
        bne @no
        lda f:rp_head           ; inside a container: as repr(), so its
        beq @top                ; __repr__ alone counts (U9b, #44.2)
        lda t0+2
        pha
        lda t0
        pha
        lda p1
        sta t0
        lda p1+2
        sta t0+2
        lda #DN_REPR-DN_FWD
        jsr dn_findt
        pla
        sta t0
        pla
        sta t0+2
        bcc @no
@top:   jml ts_frame_needed
@no:    clc
        rts

; ts_frame_needed's (containers.s), with a restart record: the op that
; recorded it runs again from its start, in bytecode (#5.1): a call of
; str(), repr() or print with the prelude function in the callee's slot,
; the REPL's echo through gen_opcall. Any other is still a SystemError
; (U12's table).
; Entry: A = rs_op. Never returns.
dn_redirect:
        ldx #$0000
@l:     cmp f:dn_rtab,x
        beq @f
        inx
        inx
        inx
        inx
        cpx #DN_RTAB_N*4
        bcc @l
        ldx #e_frame & $FFFF
        jml ts_raise_l
@f:     lda f:dn_rtab+2,x
        pha
        and #$00FF
        sta t2                  ; t2: the prelude function
        pla                     ; (and dn_hop: <hop>'s operation, U14)
        xba
        and #$00FF
        sta f:dn_hop
        lda f:rs_op
        sta t2+2                ; (and what recorded)
        lda f:rs_ip
        sta t1
        lda f:rs_sp
        sta t1+2
        lda f:bi_base
        sta t3
        lda f:bi_base+2
        sta t3+2
        lda vm_s0               ; the native work abandoned
        tcs
        jsl ts_clear_native_l
        lda t1                  ; at the op again, its stack as it was
        clc
        adc vm_co
        sta vm_ip
        lda vm_co+2
        sta vm_ip+2
        lda t1+2
        clc
        adc vm_fp
        sta vm_sp
        lda vm_fp+2
        sta vm_sp+2
        pea $FEFE               ; ($FE's code next)
        plb
        plb
        lda t2+2
        cmp #OP_PRINT_EXPR+1
        bne @nec
        lda #FRK_REDO1          ; the echo: <echo>(x) in its place, then
        sta f:fr_knext          ; PRINT_EXPR again on its None (1 long)
        lda t2
        ldx #1
        jml gen_opcall
@nec:   cmp #OP_BUILD_MAP+1     ; displays (U14b): <hmap> on the items,
        beq @bld                ; in the op's place, past it
        cmp #OP_BUILD_SET+1
        bne @nbl
@bld:   pha
        ldy #1
        lda [vm_ip],y
        and #$7FFF
        plx
        cpx #OP_BUILD_MAP+1
        bne @bn
        asl a                   ; (a map's: two each)
@bn:    tax
        lda vm_ip
        clc
        adc #OPL_BUILD
        sta vm_ip
        lda t2
        jml gen_opcall
@nbl:   cmp #OP_SET_ADD+1       ; a comprehension's add (U14b): <hmap> on
        beq @add                ; the item(s) and the container, pushed
        cmp #OP_MAP_ADD+1       ; (nothing goes back)
        bne @nadd
@add:   pha
        ldy #1                  ; the container: d cells under the item(s)
        lda [vm_ip],y
        and #$00FF
        inc a
        inc a
        plx
        cpx #OP_MAP_ADD+1
        bne @a1
        inc a
@a1:    asl a
        asl a
        eor #$FFFF
        sec
        adc vm_sp
        sta p2
        lda vm_sp+2
        sta p2+2
        lda [p2]
        sta [vm_sp]
        ldy #2
        lda [p2],y
        sta [vm_sp],y
        lda vm_sp
        clc
        adc #4
        sta vm_sp
        lda #FRK_POP
        sta f:fr_knext
        lda vm_ip
        clc
        adc #OPL_ADDC
        sta vm_ip
        txa                     ; X: SET_ADD's (x, s), MAP_ADD's (k, v, d)
        sec
        sbc #OP_SET_ADD-1
        tax
        lda t2
        jml gen_opcall
        .assert OP_MAP_ADD = OP_SET_ADD + 1 && CO_SPARE >= 2, "dn_redirect's comprehension adds: 2 and 3 arguments, a spare cell for the container"
@nadd:  cmp #OP_SUBSCR+1        ; a dict's d[k], d[k] = v, del d[k] (U14):
        beq @sub                ; <hop> in the op's place, past it
        cmp #OP_STORE_SUBSCR+1
        beq @sto
        cmp #OP_DELETE_SUBSCR+1
        bne @nsub
        lda #FRK_POP            ; (nothing goes back)
        sta f:fr_knext
@sub:   ldx #2
        bra @hop
@sto:   lda #FRK_POP
        sta f:fr_knext
        ldx #3
@hop:   inc vm_ip
        lda t2
        jml gen_opcall
        .assert OPL_SUBSCR = 1, "dn_redirect's subscripts: 1 long"
@nsub:  cmp #RS_FMT              ; str % args (T5 U5): <pmod>(f, v) in
        bne @nfmt               ; [f v]'s place, past the op
        lda vm_ip
        clc
        adc #OPL_BIN
        sta vm_ip
        lda t2
        ldx #2
        jml gen_opcall
@nfmt:  cmp #OP_CONVERT+1       ; CONVERT, FORMAT (T5 U5): str(), repr()
        beq @cf                 ; (<strc>) or ascii() (<ascii>) of a
        cmp #OP_FORMAT+1        ; container in the op's place, past it
        bne @ncf                ; (FORMAT's spec is empty here, and
@cf:    pha                     ; <strc> takes it)
        ldy #1
        lda [vm_ip],y
        and #$00FF
        plx
        cpx #OP_FORMAT+1
        beq @cfm
        cmp #'a'
        bne @cf1
        lda #PL_ASCII
        sta t2
@cf1:   lda #0
@cfm:   inc a
        tax
        inc vm_ip
        inc vm_ip
        lda t2
        jml gen_opcall
        .assert OP_FORMAT = OP_CONVERT + 1, "dn_redirect's CONVERT and FORMAT: both 2 long"
@ncf:   cmp #OP_BINARY+1
        beq @bin
        brl @nbin
@bin:
        lda vm_ip               ; BINARY (U12): done in the prelude, its
        clc                     ; result in [a b]'s place, past the op
        adc #OPL_BIN
        sta vm_ip
        ldy #1                  ; (its B_* at the op's start)
        lda vm_ip
        sec
        sbc #OPL_BIN
        sta p2
        lda vm_ip+2
        sta p2+2
        lda [p2],y
        and #$00FF
        cmp #B_IN               ; in, not in: <in>(v, it), <notin>(v, it);
        beq @in                 ; a dict's, a set's: <hop> (U14)
        cmp #B_NOTIN
        bne @k
@in:    pha
        ldx #4                  ; (b: the container)
        jsr dn_hcont
        pla
        bcc @iter
        sbc #B_IN-HOP_IN        ; (carry set)
        sta f:dn_hop
        lda #PL_HOP
        bra @two
@iter:  cmp #B_IN
        bne @nin
        lda #PL_IN
        bra @two
@nin:   lda #PL_NOTIN
@two:   ldx #2
        jml gen_opcall
@k:     pha                     ; a set's or frozenset's: <hset>(a, b, k);
        ldx #8                  ; a dict's | and |=: <hmap>(a, b, k); its
        jsr dn_hcont            ; == and !=: <binop>; a view's, a dict's
        bcs @kh                 ; others: loud (U14b)
        ldx #4
        jsr dn_hcont
        bcc @kok
@kh:    cmp #TY_VIEW
        beq @kno
        cmp #TY_DICT
        beq @kd
        lda #HOP_BIN            ; (either a set or a frozenset)
        sta f:dn_hop
        lda #PL_HSET
        bra @kp
@kd:    lda 1,s
        cmp #B_EQ
        beq @kok
        cmp #B_NE
        beq @kok
        cmp #B_OR
        beq @kdo
        cmp #B_INPLACE+B_OR
        bne @kno
@kdo:   lda #HOP_BIN
        sta f:dn_hop
        lda #PL_HMAP
        bra @kp
@kno:   lda vm_ip               ; (raised at the op, #10)
        sec
        sbc #OPL_BIN
        sta vm_ip
        ldx #e_frame & $FFFF
        jml ts_raise_l
@kok:   lda #PL_BINOP           ; the rest: <binop>(a, b, k)
@kp:    sta t2
        pla
        asl a
        ora #$0001
        sta [vm_sp]
        lda #$0000
        ldy #2
        sta [vm_sp],y
        lda vm_sp
        clc
        adc #4
        sta vm_sp
        lda t2
        ldx #3
        jml gen_opcall
@nbin:  cmp #RS_METH            ; a method's: only as CALL_METHOD calls it
        bcc @call               ; (self in its place, or list.sort(l):
        lda [vm_ip]             ; mc_rerun, below); any other way loud
        and #$00FF
        cmp #OP_CALL_METHOD
        beq @call
        cmp #OP_CALL_METHOD_KW
        beq @call
@mloud: ldx #e_frame & $FFFF
        jml ts_raise_l
@call:  lda [vm_ip]             ; a call: CALL_KW's names back on the stack
        and #$00FF
        cmp #OP_CALL_KW
        beq @kw
        cmp #OP_CALL_METHOD_KW
        bne @nkw
@kw:
        lda vm_sp
        clc
        adc #4
        sta vm_sp
@nkw:   lda t3+2                ; (the callee's slot: gn_load's t3)
        pha
        lda t3
        pha
        lda t2
        jsl gn_load_l
        asl a
        asl a
        tax
        pla
        sta t3
        pla
        sta t3+2
        lda f:pl_tab,x
        sta [t3]
        lda f:pl_tab+2,x
        ldy #2
        sta [t3],y
        lda [vm_ip]             ; a CALL_METHOD whose self was NULL closed
        and #$00FF              ; the stack over it (methods.s mc_self): a
        cmp #OP_CALL_METHOD     ; CALL's now, run as one (#51.2, U14b)
        beq @cm
        cmp #OP_CALL_METHOD_KW
        bne @next
@cm:    lda f:mc_null
        beq @next
        jml mc_rerun
@next:  jml vm_next
; Carry set and A = its type when BINARY's operand X bytes below vm_sp
; (4: b, 8: a) is a dict, a set, a frozenset (U14) or a dict's view.
; Entry A16 I16; exit A16 I16. A, Y, p2 clobbered.
dn_hcont:
        stx p2
        lda vm_sp
        sec
        sbc p2
        sta p2
        lda vm_sp+2
        sta p2+2
        ldy #2
        lda [p2],y
        beq @no
        tax
        lda [p2]
        bit #$0003
        bne @no
        sta p2
        stx p2+2
        lda [p2]
        and #$00FF
        cmp #TY_DICT
        beq @y
        cmp #TY_SET
        beq @y
        cmp #TY_FROZENSET
        beq @y
        cmp #TY_VIEW            ; (a dict's view: U14b)
        beq @y
@no:    clc
        rts
@y:     sec
        rts

; rs_op -> the prelude function that does the op in bytecode (its low
; byte; the high: <hop>'s HOP_*, dn_hop).
dn_rtab:
        .word RS_CALL+BI_ANY, PL_ANY      ; (U11: their truth in bytecode)
        .word RS_CALL+BI_ALL, PL_ALL
        .word RS_CALL+BI_STR, PL_STRC
        .word RS_CALL+BI_REPR, PL_STRC
        .word RS_CALL+BI_PRINT, PL_PRINT
        .word OP_PRINT_EXPR+1, PL_ECHO
        .word OP_BINARY+1, PL_BINOP       ; (U12: ==, in ... over containers
        .word RS_METH+J_INDEX, PL_LINDEX  ; holding instances; list/tuple
        .word RS_METH+J_COUNT, PL_LCOUNT  ; .index, .count, list.remove)
        .word RS_METH+J_REMOVE, PL_LREMOVE
        .word RS_CALL+BI_KEYSORT, PL_KSORT ; (U13: ordering and sum() over
        .word RS_CALL+BI_SORTED, PL_SORTEDN ; instances)
        .word RS_METH+J_SORT, PL_LSORT
        .word RS_CALL+BI_MIN, PL_MIN
        .word RS_CALL+BI_MAX, PL_MAX
        .word RS_CALL+BI_SUM, PL_SUM
        .word RS_CALL+BI_HASH, PL_HASH ; (U14: hash() of an instance, and a
        .word OP_SUBSCR+1, PL_HOP+HOP_SUB*256 ; dict's and set's operations
        .word OP_STORE_SUBSCR+1, PL_HOP+HOP_STO*256 ; meeting one)
        .word OP_DELETE_SUBSCR+1, PL_HOP+HOP_DEL*256
        .word RS_HMETH+J_GET, PL_HOP+HOP_GET*256
        .word RS_HMETH+J_POP, PL_HOP+HOP_POP*256
        .word RS_HMETH+J_SETDEFAULT, PL_HOP+HOP_SETD*256
        .word RS_HMETH+J_ADD, PL_HOP+HOP_ADD*256
        .word RS_HMETH+J_REMOVE, PL_HOP+HOP_REM*256
        .word RS_HMETH+J_DISCARD, PL_HOP+HOP_DISC*256
        .word OP_BUILD_MAP+1, PL_HMAP+HOP_BMAP*256 ; (U14b: displays,
        .word OP_SET_ADD+1, PL_HMAP+HOP_SADD*256   ; comprehensions,
        .word OP_MAP_ADD+1, PL_HMAP+HOP_MADD*256   ; constructors, a
        .word RS_CALL+BI_DICT, PL_HMAP+HOP_DICT*256 ; dict's and a set's
        .word RS_HMETH+J_UPDATE, PL_HMAP+HOP_UPD*256 ; many-key methods)
        .word RS_CALL+BI_FROMKEYS, PL_HMAP+HOP_FROMK*256
        .word OP_BUILD_SET+1, PL_HSET+HOP_BSET*256
        .word RS_CALL+BI_SET, PL_HSET+HOP_SNEW*256
        .word RS_CALL+BI_FROZENSET, PL_HSET+HOP_FSNEW*256
        .word RS_SMETH+J_UPDATE, PL_HSET+HOP_SUPD*256
        .word RS_SMETH+J_UNION, PL_HSET+HOP_UNION*256
        .word RS_SMETH+J_INTERSECTION, PL_HSET+HOP_INTER*256
        .word RS_SMETH+J_DIFFERENCE, PL_HSET+HOP_DIFF*256
        .word RS_SMETH+J_SYMDIFF, PL_HSET+HOP_SYMD*256
        .word RS_SMETH+J_ISSUBSET, PL_HSET+HOP_ISSUB*256
        .word RS_SMETH+J_ISSUPERSET, PL_HSET+HOP_ISSUP*256
        .word RS_SMETH+J_ISDISJOINT, PL_HSET+HOP_DISJ*256
        .word RS_SMETH+J_INTERSECTION_UPDATE, PL_HSET+HOP_INTERU*256
        .word RS_SMETH+J_DIFFERENCE_UPDATE, PL_HSET+HOP_DIFFU*256
        .word RS_SMETH+J_SYMDIFF_UPDATE, PL_HSET+HOP_SYMDU*256
        .word RS_HMETH+J_COPY, PL_HMAP+HOP_DCOPY*256
        .word RS_FMT, PL_PMOD             ; (T5 U5: str % args, str.format,
        .word RS_METH+J_FORMAT, PL_PFORMAT ; format() and ascii(), CONVERT
        .word RS_CALL+BI_FORMAT, PL_STRC  ; and FORMAT: an instance's code to
        .word RS_CALL+BI_ASCII, PL_ASCII  ; run inside them, in bytecode;
        .word OP_CONVERT+1, PL_STRC       ; CONVERT's !a: <ascii>)
        .word OP_FORMAT+1, PL_STRC
DN_RTAB_N  = 53
; <hop>'s operations (prelude.s, its `o == ...` in this order; dn_hop)
HOP_SUB    = 0              ; (d, k): d[k]
HOP_STO    = 1              ; (v, d, k): d[k] = v
HOP_DEL    = 2              ; (d, k): del d[k]
HOP_IN     = 3              ; (k, t): k in t
HOP_NOTIN  = 4              ; (k, t): k not in t
HOP_GET    = 5              ; (d, k, *a): d.get(k, ...)
HOP_POP    = 6              ; (d, k, *a): d.pop(k, ...)
HOP_SETD   = 7              ; (d, k, *a): d.setdefault(k, ...)
HOP_ADD    = 8              ; (s, k): s.add(k)
HOP_REM    = 9              ; (s, k): s.remove(k)
HOP_DISC   = 10             ; (s, k): s.discard(k)
; U14b's (<hmap>, <hset>: the many-key operations)
HOP_BIN    = 11             ; (a, b, k): BINARY's op k, a set's or a dict's
HOP_BMAP   = 12             ; <hmap> (*kv): BUILD_MAP
HOP_SADD   = 13             ; (x, s): SET_ADD
HOP_MADD   = 14             ; (k, v, d): MAP_ADD
HOP_DICT   = 15             ; (*a, **kw): dict()
HOP_UPD    = 16             ; (d, *a, **kw): dict.update()
HOP_FROMK  = 17             ; (it, *v): dict.fromkeys()
HOP_BSET   = 18             ; <hset> (*items): BUILD_SET
HOP_SNEW   = 19             ; (*a): set()
HOP_FSNEW  = 20             ; (*a): frozenset()
HOP_SUPD   = 21             ; (s, *others): set.update()
HOP_UNION  = 22             ; (s, *others): union()
HOP_INTER  = 23             ; (s, *others): intersection()
HOP_DIFF   = 24             ; (s, *others): difference()
HOP_SYMD   = 25             ; (s, o): symmetric_difference()
HOP_ISSUB  = 26             ; (s, o): issubset()
HOP_ISSUP  = 27             ; (s, o): issuperset()
HOP_DISJ   = 28             ; (s, o): isdisjoint()
HOP_INTERU = 29             ; (s, *others): intersection_update()
HOP_DIFFU  = 30             ; (s, *others): difference_update()
HOP_SYMDU  = 31             ; (s, o): symmetric_difference_update()
HOP_DCOPY  = 32             ; <hmap> (d): dict.copy()
        .assert HOP_NOTIN = HOP_IN + 1 && B_NOTIN = B_IN + 1, "dn_redirect's in, not in"
        .assert PL_LAST < 256, "dn_rtab's prelude functions: a byte"

; ---- iteration (U10) --------------------------------------------------------------

; Carry set when the cell t0 is an instance whose class has __iter__: not
; natively iterable, so a native consumer goes the generators' way (gens.s
; gen_t0, gs_scan: the prelude, in bytecode). t0, t1, p1, m0, m1 kept.
; Entry A16 I16; exit A16 I16. A, X, Y, p2 clobbered.
dn_isiter:
        lda t0+2
        beq @no
        lda t0
        and #$0003
        bne @no
        lda [t0]
        and #$00FF
        cmp #TY_INST
        beq @i
        cmp #TY_EXC             ; (an exception of a class's own, U15b)
        bne @no
@i:
        ldy #IN_CLASS+2
        lda [t0],y
        beq @no
        lda t1+2
        pha
        lda t1
        pha
        lda m0
        pha
        lda m1
        pha
        lda p1+2
        pha
        lda p1
        pha
        ldy #IN_CLASS+2
        lda [t0],y
        sta p1+2
        ldy #IN_CLASS
        lda [t0],y
        sta p1
        jsr cl_fresh
        lda #17                 ; (__iter__'s own bit: exact)
        jsr dn_mbit
        and [p1],y
        bne @has
        lda #21                 ; (or __getitem__'s: the old protocol, U11)
        jsr dn_mbit
        and [p1],y
@has:   cmp #$0001              ; (carry: it has one)
        pla
        sta p1
        pla
        sta p1+2
        pla
        sta m1
        pla
        sta m0
        pla
        sta t1
        pla
        sta t1+2
        rts
@no:    clc
        rts

; GET_ITER met the instance x (vm.s op_get_iter: [x] on the stack, vm_ip
; at the op): carry set and its __iter__'s frame ready ([f x], kind
; FRK_ITER); carry clear when its class has none (natively: not
; iterable).
dn_getiter:
        ldx #4
        jsr dn_cls
        bcc @x
        lda t0+2                ; (its class, for __getitem__ after)
        pha
        lda t0
        pha
        lda #DN_ITER-DN_FWD
        jsr dn_findt
        pla
        sta t0
        pla
        sta t0+2
        bcs @it
        lda #DN_GETITEM-DN_FWD  ; none: __getitem__ alone is the old
        jsr dn_findt            ; protocol, prelude.s <seqiter>(x) in its
        bcc @x                  ; place, GET_ITER done (U11)
        inc vm_ip
        lda #$0000
        sta f:fr_knext
        pea $FEFE
        plb
        plb
        lda #PL_SEQIT
        ldx #1
        jml gen_opcall
@it:
        lda #FRK_ITER
        sta f:fr_knext
        jsr dn_code
        jsr dn_up1              ; [x] -> [f x]
        inc vm_ip
        sec
@x:     rts

; [x] -> [f x], f = t2, its call x alone (a unary dunder's, an __iter__'s).
; Entry A16 I16; exit A16 I16. A, Y, p2 clobbered.
dn_up1:
        lda #1
        sta bi_argc
        lda vm_sp+2
        sta bi_args+2
        sta f:bi_base+2
        sta p2+2
        lda vm_sp
        sec
        sbc #4
        sta p2
        sta f:bi_base
        lda [p2]
        sta [vm_sp]
        ldy #2
        lda [p2],y
        sta [vm_sp],y
        lda t2
        sta [p2]
        lda t2+2
        sta [p2],y
        lda vm_sp
        sta bi_args
        clc
        adc #4
        sta vm_sp
        rts

; FOR_ITER (A = FRK_NEXT) or SEND (FRK_SENDN) met the IT_INST iterator on
; the stack's top: its instance's __next__'s frame ready ([it f i]: the
; iterator stays for the loop), vm_ip past the op. TypeError, at the op,
; when its class has no __next__ any more.
dn_fornext:
        sta f:fr_knext
        lda vm_sp               ; t0 = the instance in it
        sec
        sbc #4
        sta p2
        lda vm_sp+2
        sta p2+2
        lda [p2]
        sta t3
        ldy #2
        lda [p2],y
        sta t3+2
        ldy #8
        lda [t3],y
        sta t0
        ldy #10
        lda [t3],y
        sta t0+2
        lda t0+2
        pha
        lda t0
        pha
        jsr dn_icls
        bcc @bad
        lda #DN_NEXT-DN_FWD
        jsr dn_findt
        bcc @bad
        jsr dn_code
        lda #1
        sta bi_argc
        lda vm_sp+2
        sta bi_args+2
        sta f:bi_base+2
        sta p2+2
        lda vm_sp
        sta p2
        sta f:bi_base
        lda t2                  ; [it f i]
        sta [p2]
        ldy #2
        lda t2+2
        sta [p2],y
        pla
        ldy #4
        sta [p2],y
        pla
        ldy #6
        sta [p2],y
        lda p2
        clc
        adc #4
        sta bi_args
        adc #4
        sta vm_sp
        lda vm_ip
        clc
        adc #3
        sta vm_ip
        sec
        rts
@bad:   lda #$0000
        sta f:fr_knext
        pla
        sta err_a
        pla
        sta err_a+2
        ldx #ec_notiter2 & $FFFF
        jml ts_raise_fc_l

; iter(x) (A = FRK_ITERC) of the instance t0 (builtins.s bi_iter): carry
; set and its __iter__ tail-called (checked: an iterator); carry clear
; when its class has none. next(x) of one (A = 0): its __next__ tail-
; called, carry set; TypeError ("not an iterator") without one.
dn_itercall:
        pha                     ; 5,s: the kind
        lda t0+2
        pha                     ; 3,s: x
        lda t0
        pha
        jsr dn_icls
        bcc @none
        lda 5,s
        beq @next
        lda #DN_ITER-DN_FWD
        jsr dn_findt
        bcc @none
        bra @call
@next:  lda #DN_NEXT-DN_FWD
        jsr dn_findt
        bcc @none
@call:  jsr dn_code             ; (a Python function: TypeError else)
        lda r0
        sta f:tc_fn
        lda r0+2
        sta f:tc_fn+2
        pla
        sta r0
        pla
        sta r0+2
        pla
        sta f:fr_knext
        sec
        rts
@none:  pla
        sta t0
        pla
        sta t0+2
        pla
        bne @seq                ; iter(): __getitem__? (U11)
        lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        ldx #ec_notiter2 & $FFFF
        jml ts_raise_fc_l
@nc:    clc
        rts
@seq:   lda t0+2                ; iter() of __getitem__ alone, the old
        pha                     ; protocol: prelude.s <seqiter>(x), tail-
        lda t0                  ; called; natively else (not iterable)
        pha
        jsr dn_icls
        bcc @sq0
        lda #DN_GETITEM-DN_FWD
        jsr dn_findt
@sq0:   pla
        sta t0
        pla
        sta t0+2
        bcc @nc
        lda #PL_SEQIT
        jsl gn_load_l
        lda t0
        sta r0
        lda t0+2
        sta r0+2
        lda #PL_SEQIT
        jsl bi_tail_l
        sec
        rts

; dn_ret's for FRK_REDO1..3 (X; t0 = what the prelude gave): it takes
; the cells' place, and vm_ip goes back to the op's start, 1, 2 or 3
; (the kind), so the op runs again on it (gens.s gen_opcall, #42).
dn_redoret:
        lda t0
        sta [vm_sp]
        ldy #2
        lda t0+2
        sta [vm_sp],y
        lda vm_sp
        clc
        adc #4
        sta vm_sp
        txa
        sec
        sbc #FRK_REDO1-1
        eor #$FFFF
        sec
        adc vm_ip
        sta vm_ip
        clc
        rts
        .assert FRK_REDO1 + OPL_PRINT - 1 = FRK_REDO1 && FRK_REDO1 + OPL_BIN - 1 = FRK_REDO2 && FRK_REDO1 + OPL_STAREXT - 1 = FRK_REDO2 && FRK_REDO1 + OPL_UNPACK - 1 = FRK_REDO3, "a REDO kind is its op's length (closures.s op_len, #45.1)"

; next(x) of the instance t0 (builtins.s bi_next): its __next__
; tail-called, or with a default, prelude.s <next2>((x, default)).
dn_nextcall:
        lda bi_argc
        cmp #2
        bne @one
        lda #PL_NEXT2
        jmp ga_tail
@one:   lda #0
        jmp dn_itercall

; dn_ret's for FRK_ITER .. FRK_SENDN (X; t0 = the result). __next__'s
; value: pushed (FOR_ITER's body, SEND's YIELD_VALUE next). __iter__'s:
; an iterator (native, a generator, or an instance with __next__: GET_ITER
; wraps that one, IT_INST) takes the call's place; else CPython's
; TypeError, at the op.
dn_iterret:
        cpx #FRK_NEXT
        bcc @iter
        jmp @push
@iter:  phx
        jsl ts_type_l
        plx
        cmp #TY_ITER
        beq @push
        cmp #TY_GEN
        beq @push
        cmp #TY_INST
        beq @i
        cmp #TY_EXC             ; (dn_icls asks its class)
        bne @bad
@i:     phx
        lda t0+2
        pha
        lda t0
        pha
        jsr dn_icls             ; (t0: its class) an __next__?
        bcc @nn
        lda #DN_NEXT-DN_FWD
        jsr dn_findt
@nn:    pla
        sta t0
        pla
        sta t0+2
        plx
        bcc @bad
        cpx #FRK_ITER           ; GET_ITER's: wrapped (it held meanwhile:
        bne @push               ; the wrapper allocates)
        lda t0
        sta p0
        lda t0+2
        sta p0+2
        jsr fc_hold
        lda #IT_INST
        jsl it_new_l
        jsr fc_hd_t0_key
        ldy #8
        lda t0
        sta [p0],y
        ldy #10
        lda t0+2
        sta [p0],y
        jsr fc_drop
        lda p0
        sta t0
        lda p0+2
        sta t0+2
@push:  lda t0
        sta [vm_sp]
        ldy #2
        lda t0+2
        sta [vm_sp],y
        lda vm_sp
        clc
        adc #4
        sta vm_sp
        clc
        rts
@bad:   lda #1                  ; (the op's start: GET_ITER 1, a call 2)
        cpx #FRK_ITER
        beq @len
        inc a
@len:   eor #$FFFF
        sec
        adc vm_ip
        sta vm_ip
        lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        ldx #ec_iterret & $FFFF
        jml ts_raise_fc_l

; The unwinder (unwind.s) leaving a frame for a caller waiting in FOR_ITER
; (FRK_NEXT) or SEND (FRK_SENDN): a StopIteration (or one under it) from
; __next__ ends the loop (the iterator dropped, on to FOR_ITER's target)
; or the yield from (its value, args[0] or None, in the iterator's place,
; on to SEND's); never returns then. Anything else: carry clear.
; Entry A16 I16, A = the kind, vm_ip past the op.
dn_stopnext:
        pha
        lda f:ex_cur
        sta p2
        lda f:ex_cur+2
        sta p2+2
        ldx #C_EXC+4*EX_STOP
        jsr ex_isa              ; (exc.s: a class under it too, #8.4)
        bcs @stop
        pla
        clc
        rts
@stop:  ldy #FR_KIND            ; (no kind: the call is over)
        lda #$0000
        sta [vm_fp],y
        plx                     ; (the kind, kept in X: the stack goes)
        lda vm_s0               ; the VM's native stack
        tcs
        jsl ts_clear_native_l
        ldy #FR_SP              ; the caller's stack: [it]
        lda [vm_fp],y
        clc
        adc vm_fp
        sta vm_sp
        lda vm_fp+2
        sta vm_sp+2
        lda vm_ip               ; at the op again
        sec
        sbc #3
        sta vm_ip
        cpx #FRK_SENDN
        beq @send
        lda vm_sp               ; FOR_ITER: the iterator goes
        sec
        sbc #4
        sta vm_sp
        bra @jump
@send:  lda f:ex_cur            ; SEND: the value replaces it
        sta t0
        lda f:ex_cur+2
        sta t0+2
        jsr ex_nargs
        bne @arg
        lda #C_NONE
        sta t0
        stz t0+2
        bra @put
@arg:   jsr ex_arg0
@put:   lda vm_sp
        sec
        sbc #4
        sta p2
        lda vm_sp+2
        sta p2+2
        lda t0
        sta [p2]
        ldy #2
        lda t0+2
        sta [p2],y
@jump:  lda #$0000              ; (no exception in flight: ex_unwind's
        sta f:ex_cur            ; @catch's way)
        sta f:ex_cur+2
        pea $FEFE               ; ($FE's code next)
        plb
        plb
        jml op_jump

; ---- truth, len(), items, calls (U11) -----------------------------------------------

; Native truth (objects.s ts_truth) met the instance t0. Its class has
; neither __bool__ nor __len__: true (A = 1, Z clear). Else a frame: at a
; truth op (NOT, POP_JUMP_IF_FALSE, JUMP_IF_*_OR_POP), the only caller
; then, it runs as that op's (path 1: __bool__, else __len__; the kind
; finishes the op); anywhere else a frame is needed (ts_frame_needed:
; any()/all() redirected, else loud).
; Entry A16 I16; exit A16 I16, Z as ts_truth's (or never). Everything
; but the VM registers and t0 clobbered.
dn_truth:
        lda t0                  ; (x, popped by its op: held while its
        sta p0                  ; dunders are looked up, which may
        lda t0+2                ; allocate a key, U16)
        sta p0+2
        jsr fc_hold
        lda t0+2
        pha
        lda t0
        pha
        jsr dn_icls
        bcc @true
        lda t0+2
        pha
        lda t0
        pha
        lda #DN_BOOL-DN_FWD
        jsr dn_findt
        pla
        sta t0
        pla
        sta t0+2
        lda #FRK_TRB1
        bcs @frame
        lda #DN_LEN-DN_FWD
        jsr dn_findt
        lda #FRK_TRL1
        bcs @frame
@true:  pla
        sta t0
        pla
        sta t0+2
        jsr fc_drop
        lda #$0001
        rts
@frame: sta m0                  ; m0: the kind (NOT's; +2 for a jump)
        .assert FRK_TRB3 = FRK_TRB1 + 2 && FRK_TRL3 = FRK_TRL1 + 2, "a jump's truth kinds: NOT's + 2"
        pla
        sta t0
        pla
        sta t0+2
        jsr fc_drop
        lda vm_fp+2
        beq @far
        lda [vm_ip]
        and #$00FF
        cmp #OP_NOT
        beq @not
        cmp #OP_POP_JUMP_IF_FALSE
        beq @pop
        cmp #OP_JUMP_IF_FALSE_OR_POP
        beq @jmp
        cmp #OP_JUMP_IF_TRUE_OR_POP
        beq @jmp
@far:   jml ts_frame_needed
@not:   lda #1                  ; m1: the op's length
        bra @popd
@pop:   inc m0
        inc m0
        lda #3
@popd:  sta m1                  ; (x was popped: back on the stack)
        lda vm_sp
        clc
        adc #4
        sta vm_sp
        bra @go
@jmp:   inc m0
        inc m0
        lda #3
        sta m1
@go:    jsr dn_code             ; t2, p1: r0's (a Python function)
        lda vm_s0               ; the native stack the VM's
        tcs
        jsl ts_clear_native_l
        lda m0
        sta f:fr_knext
        jsr dn_xup              ; [x] -> [x f x]
        lda m1                  ; vm_ip past the op
        clc
        adc vm_ip
        sta vm_ip
dn_pushgo:
        pea $FEFE               ; ($FE's vm_push next)
        plb
        plb
        jml vm_push

; [x] -> [x f x], f = t2: its call of x alone, the caller keeping [x].
; Entry A16 I16; exit A16 I16. A, Y, p2 clobbered.
dn_xup:
        lda #1
        sta bi_argc
        lda vm_sp+2
        sta bi_args+2
        sta f:bi_base+2
        sta p2+2
        lda vm_sp
        sta f:bi_base
        sec
        sbc #4
        sta p2
        lda [p2]                ; x above f
        ldy #4
        sta [vm_sp],y
        ldy #2
        lda [p2],y
        ldy #6
        sta [vm_sp],y
        lda t2                  ; f
        sta [vm_sp]
        ldy #2
        lda t2+2
        sta [vm_sp],y
        lda vm_sp
        clc
        adc #4
        sta bi_args
        adc #4
        sta vm_sp
        rts

; The native item ops (containers.s ts_subscr, ts_setitem, ts_delitem:
; A = 0, 1, 2) met the instance t0 without a native way: at the op's own
; SUBSCR, STORE_SUBSCR, DELETE_SUBSCR its __getitem__, __setitem__,
; __delitem__ runs (path 1, never returning here); returns when its class
; has none (the native TypeError follows), or elsewhere a frame is needed.
; Entry A16 I16, t0 x, t1 the key (t2 the value).
dn_item:
        pha                     ; 9,s: which (cl_find's m0 goes)
        lda t2+2
        pha
        lda t2
        pha
        lda t0+2
        pha
        lda t0
        pha
        jsr dn_icls
        bcc @none0
        lda 9,s
        clc
        adc #DN_GETITEM-DN_FWD
        jsr dn_findt
        bcs @has
@none0: brl @none
@has:   pla
        sta t0
        pla
        sta t0+2
        pla
        sta t2
        pla
        sta t2+2
        pla
        sta m0
        lda vm_fp+2
        beq @far
        lda m0
        asl a
        tax
        lda [vm_ip]
        and #$00FF
        cmp f:dn_itemops,x
        beq @here
@far:   jml ts_frame_needed
@here:  jsr dn_code             ; t2: the function (the value: on the stack)
        lda vm_s0
        tcs
        jsl ts_clear_native_l
        lda m0
        clc
        adc #FRK_GETI
        sta f:fr_knext
        .assert FRK_SETI = FRK_GETI + 1 && FRK_DELI = FRK_GETI + 2, "the item kinds: dn_itemops' order"
        lda m0                  ; [x i] f: args (x, i); [v x i] v f: args
        cmp #1                  ; (x, i, v)
        bne @two
        lda vm_sp               ; (v copied above i)
        sec
        sbc #12
        sta p2
        lda vm_sp+2
        sta p2+2
        lda [p2]
        sta [vm_sp]
        ldy #2
        lda [p2],y
        sta [vm_sp],y
        lda vm_sp
        clc
        adc #4
        sta vm_sp
        lda #3
        sta bi_argc
        lda #12
        bra @f
@two:   lda #2
        sta bi_argc
        lda #8
@f:     eor #$FFFF              ; bi_args: back that many bytes
        sec
        adc vm_sp
        sta bi_args
        lda vm_sp+2
        sta bi_args+2
        sta f:bi_base+2
        lda vm_sp               ; f above them
        sta f:bi_base
        lda t2
        sta [vm_sp]
        ldy #2
        lda t2+2
        sta [vm_sp],y
        lda vm_sp
        clc
        adc #4
        sta vm_sp
        inc vm_ip
        jmp dn_pushgo
@none:  pla
        sta t0
        pla
        sta t0+2
        pla
        sta t2
        pla
        sta t2+2
        pla
        rts
dn_itemops: .word OP_SUBSCR, OP_STORE_SUBSCR, OP_DELETE_SUBSCR

; len(x) of the instance t0 (builtins.s bi_len): carry set and its
; __len__ tail-called (FRK_LEN checks it); carry clear when its class has
; none (the native TypeError).
dn_lencall:
        lda t0+2
        pha
        lda t0
        pha
        jsr dn_icls
        bcc @no
        lda #DN_LEN-DN_FWD
        jsr dn_findt
        bcc @no
        lda r0
        sta t2
        lda r0+2
        sta t2+2
        jsr cl_isfunc
        bcs @fn
        ldx #ec_dnfunc & $FFFF
        jml ts_raise_fc_l
@fn:    lda r0
        sta f:tc_fn
        lda r0+2
        sta f:tc_fn+2
        pla
        sta r0
        pla
        sta r0+2
        lda #FRK_LEN
        sta f:fr_knext
        sec
        rts
@no:    pla
        sta t0
        pla
        sta t0+2
        clc
        rts

; bool(x) of the instance t0 (builtins.s bi_bool): carry set and prelude
; <bool>(x) tail-called, when its class has __bool__ or __len__ (its `if`
; is a truth op: path 1); carry clear else (True).
dn_boolcall:
        lda t0+2
        pha
        lda t0
        pha
        jsr dn_icls
        bcc @no
        lda t0
        sta p1
        lda t0+2
        sta p1+2
        jsr cl_fresh
        lda #19                 ; (__len__'s bit, __bool__'s next to it)
        jsr dn_mbit
        and [p1],y
        bne @yes
        lda #20
        jsr dn_mbit
        and [p1],y
        beq @no
@yes:   lda #PL_BOOL
        jsl gn_load_l
        pla
        sta r0
        pla
        sta r0+2
        lda #PL_BOOL
        jsl bi_tail_l
        sec
        rts
@no:    pla
        sta t0
        pla
        sta t0+2
        clc
        rts

; Calling the instance t0 (vm.s vm_call_obj): carry set and t0 = its
; class's __call__ bound to it, in the callee's slot (vm_call_obj calls
; that); carry clear when its class has none (not callable).
dn_callinst:
        lda t0+2
        pha
        lda t0
        pha
        jsr dn_icls
        bcc @no
        lda #DN_CALL-DN_FWD
        jsr dn_findt
        bcc @no
        lda r0
        sta t2
        lda r0+2
        sta t2+2
        jsr cl_isfunc
        bcs @fn
        ldx #ec_dnfunc & $FFFF
        jml ts_raise_fc_l
@fn:    pla
        sta t0
        pla
        sta t0+2
        jsr cl_bind             ; r0: bound (the instance is in its slot)
        lda f:bi_base
        sta p2
        lda f:bi_base+2
        sta p2+2
        lda r0
        sta [p2]
        sta t0
        ldy #2
        lda r0+2
        sta [p2],y
        sta t0+2
        sec
        rts
@no:    pla
        sta t0
        pla
        sta t0+2
        clc
        rts

; reversed(x) of the instance t0 (iters_fc.s bi_reversed): carry set and
; its __reversed__ tail-called, or prelude.s <rev>(x) when its class has
; __getitem__ (its __len__ asked there, #45.2); carry clear else
; (TypeError), t0 kept.
dn_reversed:
        lda t0+2
        pha
        lda t0
        pha
        jsr dn_icls
        bcc @no
        lda t0+2
        pha
        lda t0
        pha
        lda #DN_REVERSED-DN_FWD
        jsr dn_findt
        pla
        sta t0
        pla
        sta t0+2
        bcc @seq
        lda r0                  ; __reversed__: tail-called
        sta f:tc_fn
        lda r0+2
        sta f:tc_fn+2
        bra @x
@seq:   lda t0                  ; __getitem__ (its len() then fails as
        sta p1                  ; CPython's does without __len__)
        lda t0+2
        sta p1+2
        jsr cl_fresh
        lda #21
        jsr dn_mbit
        and [p1],y
        beq @no
        lda #PL_REV
        jsl gn_load_l
        pla
        sta r0
        pla
        sta r0+2
        lda #PL_REV
        jsl bi_tail_l
        sec
        rts
@x:     pla
        sta r0
        pla
        sta r0+2
        sec
        rts
@no:    pla
        sta t0
        pla
        sta t0+2
        clc
        rts

; CALL_EX calling the instance t0 (calls.s): carry set and r0 = its
; class's __call__ (a Python function), t0 kept; carry clear when it has
; none. CALL_EX's t1, t2, t3, p1 kept.
dn_callfn:
        lda p1+2
        pha
        lda p1
        pha
        lda t3+2
        pha
        lda t3
        pha
        lda t2+2
        pha
        lda t2
        pha
        lda t1+2
        pha
        lda t1
        pha
        lda t0+2
        pha
        lda t0
        pha
        jsr dn_icls
        bcc @x
        lda #DN_CALL-DN_FWD
        jsr dn_findt
        bcc @x
        lda r0
        sta t2
        lda r0+2
        sta t2+2
        jsr cl_isfunc
        bcs @x
        ldx #ec_dnfunc & $FFFF
        jml ts_raise_fc_l
@x:     pla                     ; (pla keeps the carry)
        sta t0
        pla
        sta t0+2
        pla
        sta t1
        pla
        sta t1+2
        pla
        sta t2
        pla
        sta t2+2
        pla
        sta t3
        pla
        sta t3+2
        pla
        sta p1
        pla
        sta p1+2
        rts

; dn_ret's for U11's kinds (X; t0 = the result).
dn_u11ret:
        cpx #FRK_CVS            ; (T5's: format.s)
        bcc @u11
        jmp fm_kret
@u11:   cpx #FRK_LEN
        bcs @nt
        jmp dn_truthret
@nt:    bne @item
        jsr dn_lenof            ; len(): an int >= 0, in the call's place
        bcs @lok
        pha
        lda vm_ip               ; (raised at the call)
        sec
        sbc #OPL_CALL
        sta vm_ip
        pla
        jmp dn_lenerr
@lok:   lda t0+2                ; (a bool: as an int)
        bne @lp
        lda t0
        cmp #C_TRUE
        bne @lf
        lda #$0003
        sta t0
        bra @lp
@lf:    cmp #C_FALSE
        bne @lp
        lda #$0001
        sta t0
@lp:    jmp dn_pusht0
@item:  cpx #FRK_WEXIT          ; WITH_EXIT's (U16)
        bne @nw
        jmp dn_wexit
@nw:    cpx #FRK_POP            ; gen_opcall's STORE_SUBSCR, DELETE_SUBSCR
        bne @gi                 ; on a dict (U14): nothing goes back
        clc
        rts
@gi:    cpx #FRK_GETI           ; __getitem__'s: in [x i]'s place
        bne @ni
        jsr dn_drop
        jsr dn_drop
        jmp dn_pusht0
@ni:    cpx #FRK_SETI           ; __setitem__'s: [v x i v] go
        bne @del
        jsr dn_drop
        jsr dn_drop
@del:   jsr dn_drop             ; __delitem__'s: [x i] go
        jsr dn_drop
        clc
        rts
dn_pusht0:
        lda t0
        sta [vm_sp]
        ldy #2
        lda t0+2
        sta [vm_sp],y
        lda vm_sp
        clc
        adc #4
        sta vm_sp
        clc
        rts

; Carry set when t0 is an int >= 0 (a bool too); A = 1 when it isn't 0.
; Carry clear else, A = 0 for "not an int", 1 for negative.
; Entry A16 I16; exit A16 I16.
dn_lenof:
        lda t0+2                ; a bool: as an int
        bne @int
        lda t0
        cmp #C_TRUE
        beq @one
        cmp #C_FALSE
        beq @zero
@int:   lda t0
        lsr a
        bcc @nint
        lda t0+2
        bmi @neg
        ora t0
        cmp #$0001              ; (0 is the cell 1)
        beq @zero
@one:   lda #1
        sec
        rts
@zero:  lda #0
        sec
        rts
@nint:  lda #0
        clc
        rts
@neg:   lda #1
        clc
        rts
; The TypeError or ValueError for a bad __len__ result t0 (A: dn_lenof's).
dn_lenerr:
        cmp #0
        bne @neg
        lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        ldx #ec_lenint & $FFFF
        jml ts_raise_fc_l
@neg:   ldx #ec_lenneg & $FFFF
        jml ts_raise_fc_l

; FRK_TRB*/TRL*: the truth from __bool__ (a bool, CPython's TypeError
; else) or __len__ (an int >= 0), then the op it was asked for: NOT gives
; the other bool; POP_JUMP_IF_FALSE drops x and jumps when false;
; JUMP_IF_FALSE_OR_POP / JUMP_IF_TRUE_OR_POP keep x and jump, or drop it
; and go on. A raise is at the op (#10).
dn_truthret:
        txa
        and #$0001              ; (TRB1, TRB3: odd)
        beq @len
        lda t0+2
        bne @badb
        lda t0
        cmp #C_TRUE
        beq @t
        cmp #C_FALSE
        beq @f
@badb:  jsr @start
        lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        ldx #ec_boolret & $FFFF
        jml ts_raise_fc_l
@len:   phx
        jsr dn_lenof
        plx
        bcs @lt
        pha
        jsr @start
        pla
        jmp dn_lenerr
@lt:    cmp #0
        bne @t
@f:     lda #0
        bra @op
@t:     lda #1
@op:    sta m0                  ; m0: the truth
        cpx #FRK_TRB3
        bcs @jump
        lda m0                  ; NOT: [x] -> [not x]
        beq @nf
        lda #C_FALSE
        bra @nr
@nf:    lda #C_TRUE
@nr:    sta t0
        stz t0+2
        jsr dn_drop
        jmp dn_pusht0
@jump:  lda vm_ip               ; p2: the op (OPL_JUMP back)
        sec
        sbc #OPL_JUMP
        sta p2
        lda vm_ip+2
        sta p2+2
        lda [p2]
        and #$00FF
        cmp #OP_POP_JUMP_IF_FALSE
        bne @orp
        jsr dn_drop             ; pop; jump when false
        lda m0
        bne @on
        bra @go
@orp:   cmp #OP_JUMP_IF_TRUE_OR_POP
        bne @iff
        lda m0                  ; true: keep and jump
        bne @go
        bra @dr
@iff:   lda m0                  ; JUMP_IF_FALSE_OR_POP: false: keep, jump
        beq @go
@dr:    jsr dn_drop
@on:    clc
        rts
@go:    ldy #1                  ; the jump's target
        lda [p2],y
        clc
        adc vm_bc
        sta vm_ip
        lda vm_bc+2
        sta vm_ip+2
        clc
        rts
@start: txa                     ; vm_ip at the op's start: OPL_NOT or
        cmp #FRK_TRB3           ; OPL_JUMP back
        lda #OPL_NOT
        bcc @s1
        lda #OPL_JUMP
@s1:    eor #$FFFF
        sec
        adc vm_ip
        sta vm_ip
        rts
        .assert FRK_TRB1 + 1 = FRK_TRL1 && FRK_TRB3 = FRK_TRL1 + 1 && FRK_TRL3 = FRK_TRB3 + 1, "the truth kinds: NOT's two below the jumps' (#47.2)"

; <rset>(): the objects whose repr is being built, across frames: prelude.s
; <strc>'s guard ([...]), CPython's Py_ReprEnter (U9b, #44.4). One list
; for the session, a root (pl_tab), each <strc> taking out what it put in
; (a finally).
bi_rset:
        lda f:pl_tab+PL_RSET*4+2
        bne @have
        lda #0
        jsl ls_new_l
        lda p0
        sta f:pl_tab+PL_RSET*4
        lda p0+2
        sta f:pl_tab+PL_RSET*4+2
@have:  lda f:pl_tab+PL_RSET*4
        sta r0
        lda f:pl_tab+PL_RSET*4+2
        sta r0+2
        rts

; callable(x) (#48): a builtin, a builtin type's method, a type, an
; exception class; a function, a bound method, a class, a staticmethod;
; an instance whose class has __call__ (its own __call__ doesn't count).
bi_callable:
        lda bi_argc
        cmp #1
        beq @a
        sta err_n
        ldx #ec_bione & $FFFF
        jml ts_raise_fc_l
@a:     lda [bi_args]
        sta t0
        ldy #2
        lda [bi_args],y
        sta t0+2
        bne @heap
        lda t0                  ; immediates: builtins, methods, types
        cmp #C_BUILTIN
        bcc @no
        cmp #C_BUILTIN+BI_END*4
        bcc @yes
        cmp #C_METHOD
        bcc @no
        cmp #C_EXC+EX_N*4
        bcc @yes
@no:    lda #C_FALSE
        bra @r
@heap:  lda t0
        and #$0003
        bne @no
        lda [t0]
        and #$00FF
        cmp #TY_FUNC
        beq @yes
        cmp #TY_BOUND
        beq @yes
        cmp #TY_CLASS
        beq @yes
        cmp #TY_DESCR
        bne @ni
        ldy #DS_KIND            ; staticmethod's (an int cell, 0)
        lda [t0],y
        cmp #1
        beq @yes
        bra @no
@ni:    jsr dn_icls
        bcc @no
        lda #DN_CALL-DN_FWD
        jsr dn_findt
        bcc @no
@yes:   lda #C_TRUE
@r:     sta r0
        stz r0+2
        rts
        .assert C_METHOD < C_TYPEX && C_TYPEX < C_EXC, "callable()'s immediates: methods, types, exception classes in one run"

; ---- __hash__ (U14) -------------------------------------------------------------

DM_HASH    = 1 << (DN_HASH - DN_LEN + 19 - 16) ; (CL_DMASK+2: __hash__'s bit)
        .assert DN_HASH - DN_LEN + 19 >= 16 && DN_HASH - DN_LEN + 19 < 31, "__hash__'s CL_DMASK bit: dn_kbit's"

; ts_hash (hash.s) met the instance t0: its class's __hash__. None of its
; own, or object's (the builtin): back, to the identity hash. None:
; TypeError, unhashable (a class with __eq__ but no __hash__ has it:
; classes.s cl_moddoc). A Python function: a frame (path 2: the record's
; op again in the prelude, which calls hash() there). A class whose mask
; has no __hash__ costs a look at it, no more.
; Entry A16 I16; exit A16 I16. A, X, Y, p2 clobbered; t0-t3, p0, p1,
; err_name kept.
dn_hashinst:
        ldy #IN_CLASS+2
        lda [t0],y
        beq @rts                ; (object's own instance)
        sta p2+2
        ldy #IN_CLASS
        lda [t0],y
        sta p2
        ldy #CL_EPOCH
        lda [p2],y
        cmp f:cl_epoch
        bne @look
        ldy #CL_DMASK+2
        lda [p2],y
        and #DM_HASH
        bne @look
@rts:   rts
@look:  ldx #$12                ; t0 .. p0, p1, err_name: kept
@sv:    lda t0,x
        pha
        dex
        dex
        bpl @sv
        lda p1+2
        pha
        lda p1
        pha
        lda err_name
        pha
        jsr dn_icls
        bcc @back
        lda #DN_HASH-DN_FWD
        jsr dn_findt
        bcc @back
        lda r0+2
        bne @fn
        lda r0
        cmp #C_BUILTIN+4*BI_OBJHASH
        beq @back               ; (object.__hash__ by name: the identity)
        cmp #C_NONE
        bne @bad
        lda 7,s                 ; None: unhashable
        sta err_a
        lda 9,s
        sta err_a+2
        ldx #ec_unhashable & $FFFF
        jml ts_raise_fc_l
@fn:    sta t2+2
        lda r0
        sta t2
        jsr cl_isfunc
        bcc @bad
        jml ts_frame_needed
@bad:   ldx #ec_dnfunc & $FFFF
        jml ts_raise_fc_l
@back:  pla
        sta err_name
        pla
        sta p1
        pla
        sta p1+2
        ldx #$0000
@rs:    pla
        sta t0,x
        inx
        inx
        cpx #$14
        bne @rs
        rts

; object.__hash__(x): x's identity hash (ts_hash's for an instance without
; __hash__), through super() and object.X (#36.3).
bi_objhash:
        ldx #1
        ldy #1
        jsl bi_nargs_l
        lda [bi_args]
        ora #$0001
        sta r0
        ldy #2
        lda [bi_args],y
        sta r0+2
        rts

; <ht>(op, ...): the hash-table primitives of the prelude's dict and set
; functions, which run when an instance's __hash__ or __eq__ must (U14):
;   0 (t, h): ht_cands' tuple of the entries a lookup of hash h compares;
;   1 (t, i): entry i's key, or t itself when i is no live entry (a key
;     can't be t: the prelude sees its probe was overtaken, #8.5);
;   2 (t, i): entry i's value; 3 (t, i, v): its value made v;
;   4 (t, h, k, v): k put in with hash h, unlooked-for (the prelude found
;     it absent); 5 (t, i): entry i deleted, by its stored hash;
;   6 (t): its table's address, an int (it changes when the table is
;     remade); 7 (x, hs): ts_thash, x's hash from its items' hashes hs;
;   8 (t, k, h): the prelude's <hfind>, tail-called (one prelude function
;     can't call another); 9 (): dn_hop, the HOP_* the redirect to <hop>
;     named (read first thing there); 10 (t): a tuple of its live entries
;     in the order iteration meets them, each (hash, key) for a set and
;     (hash, key, value) for a dict, flat: their stored hashes, which
;     CPython reuses (U14b); 11 (a, b): the two sets' bodies swapped
;     (set_swap_bodies, as sm_intersection_update's); 12 (v): a dict's
;     view's (kind, dict): VK_* 0 keys, 1 values, 2 items; 13 (s, n):
;     the set s sized for n more first, as set_merge (hash.s hs_room);
;     14 (t): its entries' fill, the deleted ones counted (a dict's clean
;     when that is its len: CPython clones it).
; The prelude's, which no program can spell: no checks.
bi_ht:  lda [bi_args]
        and #$00FE              ; (the int's value, doubled)
        tax
        jmp (ht_ops,x)
ht_ops: .word ht_cand & $FFFF, ht_key & $FFFF, ht_val & $FFFF, ht_setv & $FFFF
        .word ht_put & $FFFF, ht_delent & $FFFF, ht_sig & $FFFF, ht_thash & $FFFF
        .word ht_findp & $FFFF, ht_hop & $FFFF, ht_ents & $FFFF, ht_swap & $FFFF
        .word ht_view & $FFFF, ht_room & $FFFF, ht_fill & $FFFF
ht_cand:
        jsr ht_t3
        lda #2
        jsr fc_arg
        lda t0
        sta t2
        lda t0+2
        sta t2+2
        jsl ht_cands_l
        rts
ht_key: jsr ht_ent
        bcc @dead
        iny
        iny
        iny
        iny
        lda [p2],y
        sta r0
        iny
        iny
        lda [p2],y
        sta r0+2
        rts
@dead:  lda t3                  ; (no live entry: t itself)
        sta r0
        lda t3+2
        sta r0+2
        rts
ht_val: jsr ht_ent
        bcc ht_none
        tya
        clc
        adc #8
        tay
        lda [p2],y
        sta r0
        iny
        iny
        lda [p2],y
        sta r0+2
        rts
ht_setv:
        jsr ht_ent
        bcc ht_none
        tya
        clc
        adc #8
        pha
        lda #3
        jsr fc_arg
        ply
        lda t0
        sta [p2],y
        iny
        iny
        lda t0+2
        sta [p2],y
ht_none:
        lda #C_NONE
        sta r0
        stz r0+2
        rts
ht_put: jsr ht_t3
        lda #2
        jsr fc_arg
        lda t0
        sta t2
        lda t0+2
        sta t2+2
        lda #4
        jsr fc_arg
        lda t0
        sta t1
        lda t0+2
        sta t1+2
        lda #3
        jsr fc_arg
        lda #$0001
        sta f:ht_noeq
        jsl ht_add_h_l
        bra ht_eqback
ht_delent:
        jsr ht_ent
        bcc ht_none
        lda [p2],y              ; t2 = its hash, t0 = its key
        sta t2
        iny
        iny
        lda [p2],y
        sta t2+2
        iny
        iny
        lda [p2],y
        sta t0
        iny
        iny
        lda [p2],y
        sta t0+2
        lda #$0001
        sta f:ht_noeq
        jsl ht_del_h_l
ht_eqback:
        lda #$0000
        sta f:ht_noeq
        bra ht_none
ht_sig: jsr ht_t3
        ldy #8                  ; the table's address, 2a + 1 (0: none)
        lda [t3],y
        asl a
        ora #$0001
        sta r0
        ldy #10
        lda [t3],y
        rol a
        sta r0+2
        rts
ht_thash:
        lda #2
        jsr fc_arg
        lda t0
        sta t1
        lda t0+2
        sta t1+2
        lda #1
        jsr fc_arg
        jsl ts_thash_l
        rts
ht_findp:
        lda #PL_HFIND
        jmp ga_tail
ht_ents:
        jsr ht_t3
        stz mp+2                ; counting
        jsr @scan
        lda mp
        asl a
        ldx mp+4
        cpx #3
        bne @two
        clc
        adc mp
@two:   jsl tp_new_l
        lda p0
        sta r0
        lda p0+2
        sta r0+2
        lda #$0001              ; filling
        sta mp+2
@scan:  stz mp
        lda #2
        sta mp+4                ; cells per entry: a set's 2
        ldy #10
        lda [t3],y
        bne @tab
        rts                     ; (no table: none)
@tab:   sta p1+2
        ldy #8
        lda [t3],y
        sta p1
        ldy #12
        lda [t3],y
        sta p2
        ldy #14
        lda [t3],y
        sta p2+2
        stz mp+6
        lda [t3]
        and #$00FF
        cmp #TY_DICT
        bne @s
        lda #3                  ; a dict: its entries in order, 3 cells
        sta mp+4
@d:     lda mp+6
        ldy #6
        cmp [t3],y
        bcs @x
        jsr @ent
        inc mp+6
        bra @d
@s:     ldy #4                  ; a set: slot by slot
        lda [p1],y
        cmp mp+6
        bcc @x
        lda mp+6
        asl a
        adc #HT_SLOTS
        tay
        lda [p1],y
        cmp #HT_DUMMY           ; (empty, or a dummy)
        bcs @sn
        jsr @ent
@sn:    inc mp+6
        bra @s
@x:     rts
@ent:   asl a                   ; m0: entry A's offset (4 + 12A)
        asl a
        sta m0
        asl a
        adc m0
        adc #4
        sta m0
        tay
        iny
        iny
        iny
        iny
        lda [p2],y              ; deleted?
        iny
        iny
        ora [p2],y
        bne @live
        rts
@live:  lda mp+2
        beq @cnt
        lda mp                  ; m1: where it goes (8 + 4 * cells)
        ldx mp+4
        cpx #3
        bne @c2
        asl a
        adc mp
        bra @c3
@c2:    asl a
@c3:    asl a
        asl a
        adc #8
        sta m1
        ldx mp+4                ; its cells, one by one
@c:     ldy m0
        lda [p2],y
        ldy m1
        sta [r0],y
        ldy m0
        iny
        iny
        lda [p2],y
        ldy m1
        iny
        iny
        sta [r0],y
        lda m0
        clc
        adc #4
        sta m0
        lda m1
        clc
        adc #4
        sta m1
        dex
        bne @c
@cnt:   inc mp
        rts
ht_swap:
        jsr ht_t3               ; t3 = a
        lda #2
        jsr fc_arg              ; t0 = b
        ldy #4
@w:     lda [t3],y
        tax
        lda [t0],y
        sta [t3],y
        txa
        sta [t0],y
        iny
        iny
        cpy #16
        bne @w
        jmp ht_none
ht_view:
        lda #2                  ; (kind, dict)
        jsl tp_new_l
        lda #1
        jsr fc_arg
        ldy #4
        lda [t0],y
        ldy #8
        sta [p0],y
        lda #$0000
        ldy #10
        sta [p0],y
        ldy #8
        lda [t0],y
        ldy #12
        sta [p0],y
        ldy #10
        lda [t0],y
        ldy #14
        sta [p0],y
        lda p0
        sta r0
        lda p0+2
        sta r0+2
        rts
ht_room:
        jsr ht_t3
        lda #2
        jsr fc_arg
        lda t0
        lsr a
        jsl hs_room_l
        jmp ht_none
ht_fill:
        jsr ht_t3
        ldy #6
        lda [t3],y
        asl a
        ora #$0001
        sta r0
        stz r0+2
        rts
ht_hop: lda f:dn_hop
        asl a
        ora #$0001
        sta r0
        stz r0+2
        rts
; t3 = argument 1, the dict or set.
ht_t3:  lda #1
        jsr fc_arg
        lda t0
        sta t3
        lda t0+2
        sta t3+2
        rts
; t3 = argument 1, the dict or set; argument 2, an entry's index: carry
; set and Y = its offset in the entries [p2] when it is a live entry.
ht_ent: jsr ht_t3
        lda #2
        jsr fc_arg
        ldy #10                 ; no table: none
        lda [t3],y
        beq @no
        lda t0
        lsr a
        ldy #6                  ; past the fill: none
        cmp [t3],y
        bcs @no
        asl a                   ; 4 + 12i
        asl a
        sta m0
        asl a
        adc m0
        adc #4
        pha
        ldy #12
        lda [t3],y
        sta p2
        ldy #14
        lda [t3],y
        sta p2+2
        ply
        iny                     ; a deleted entry's key is 0
        iny
        iny
        iny
        lda [p2],y
        iny
        iny
        ora [p2],y
        beq @no
        dey
        dey
        dey
        dey
        dey
        dey
        sec
        rts
@no:    clc
        rts

; ---- object's own dunders (U9, #40.2) ------------------------------------------

; Carry set and A = the builtin that is object's attribute err_name:
; __init__, __eq__, __ne__, __repr__, __str__ (methods.s ty_attr's
; object.X, classes.s cl_superfind's super().X, and the last resort of
; a class's or an instance's lookup). A __getattr__, when it comes (after
; T4), goes after this (#46.3).
; Entry A16 I16; exit A16 I16. X clobbered.
dn_objattr:
        lda err_name
        sec
        sbc f:cn_first
        ldx #DN_OBJ_N*4-4
@l:     cmp f:dn_objtab,x
        beq @f
        dex
        dex
        dex
        dex
        bpl @l
        clc
        rts
@f:     lda f:dn_objtab+2,x
        sec
        rts
dn_objtab:
        .word CN_INIT, C_BUILTIN+4*BI_OBJINIT
        .word DN_CMP, C_BUILTIN+4*BI_OBJEQ
        .word DN_CMP+1, C_BUILTIN+4*BI_OBJNE
        .word DN_REPR, C_BUILTIN+4*BI_OBJREPR
        .word DN_STR, C_BUILTIN+4*BI_OBJSTR
        .word DN_HASH, C_BUILTIN+4*BI_OBJHASH
        .word DN_FORMAT, C_BUILTIN+4*BI_OBJFMT
DN_OBJ_N   = 7

; object.__eq__(a, b): True when they are the same object, else
; NotImplemented.
bi_objeq:
        ldx #2
        ldy #2
        jsl bi_nargs_l
        lda [bi_args]
        ldy #4
        cmp [bi_args],y
        bne @ni
        ldy #2
        lda [bi_args],y
        ldy #6
        cmp [bi_args],y
        bne @ni
        lda #C_TRUE
        bra @r
@ni:    lda #C_NOTIMPL
@r:     sta r0
        stz r0+2
        rts

; object.__ne__(a, b): type(a).__eq__(a, b) inverted, NotImplemented
; passed on (prelude.s <objne>).
bi_objne:
        ldx #2
        ldy #2
        jsl bi_nargs_l
        lda #PL_OBJNE
        jmp ga_tail

; object.__repr__(a): the default, never a's own __repr__ (pr_nofr);
; object.__str__(a): repr(a), its class's __repr__ included (CPython's).
bi_objrepr:
        lda #$0001
        sta f:pr_nofr
        jsl bi_repr_l
        lda #$0000
        sta f:pr_nofr
        rts
bi_objstr:
        jsl bi_repr_l
        rts

; eq_other met an instance (t0 or t1): one whose class has __eq__ needs a
; frame (ts_frame_needed: the op in the restart record again in bytecode,
; U12; a SystemError without one), unless the two are BINARY's own
; operands in its native re-run (#41). t0, t1 kept.
; Entry A16 I16; exit A16 I16. A, X, Y, p1, p2, m0, m1 clobbered.
dn_eqother:
        lda #DN_CMP-DN_FWD
        tax
; The same for dunder A on t0's class, X on t1's (both - DN_FWD).
dn_opother:
        pha                     ; (t0's dunder, t1's: under what @look
        phx                     ; pushes)
        lda f:dn_opq+2          ; the re-run's operands, either way round
        ora f:dn_opq+6          ; (none: both high words 0; one may be an
        beq @look               ; int's, U9b)
        lda t0
        cmp f:dn_opq
        bne @swap
        lda t0+2
        cmp f:dn_opq+2
        bne @swap
        lda t1
        cmp f:dn_opq+4
        bne @swap
        lda t1+2
        cmp f:dn_opq+6
        beq @x
@swap:  lda t1
        cmp f:dn_opq
        bne @look
        lda t1+2
        cmp f:dn_opq+2
        bne @look
        lda t0
        cmp f:dn_opq+4
        bne @look
        lda t0+2
        cmp f:dn_opq+6
        beq @x
@look:  lda t1+2                ; each side's class: its dunder?
        pha
        lda t1
        pha
        lda t0+2
        pha
        lda t0
        pha                     ; 1-7,s: t0, t1; 9,s t1's, 11,s t0's
        lda 11,s
        jsr @has
        lda 5,s
        sta t0
        lda 7,s
        sta t0+2
        lda 9,s
        jsr @has
        pla
        sta t0
        pla
        sta t0+2
        pla
        sta t1
        pla
        sta t1+2
@x:     pla
        pla
        rts
@has:   pha
        jsr dn_icls             ; (t0: an instance's class)
        pla
        bcc @hx
        jsr dn_findt
        bcc @hx
        jml ts_frame_needed
@hx:    rts

; ts_binary's "'<' not supported" (objects.s) met an instance: one whose
; class has the comparison (the left's), or its reflection (the right's:
; __gt__ for <), needs a frame, as dn_opother (U12: [A()] < [A()]'s items
; in <binop>; U13: sorted(), min(), max()). Else back, to the TypeError.
; Entry A16 I16; exit A16 I16. A, X, Y, t0, t1, p1, p2, m0, m1 clobbered.
dn_cmpother:
        lda err_op              ; B_LT .. B_GE: their dunders
        sec
        sbc #B_EQ
        tax
        cpx #B_GT-B_EQ          ; the reflection: < >, <= >=
        bcs @dn
        inx
        inx
        bra @go
@dn:    dex
        dex
@go:    clc
        adc #DN_CMP-DN_FWD
        pha
        txa
        clc
        adc #DN_CMP-DN_FWD
        tax
        pla
        bra dn_errother
        .assert B_LE = B_LT + 1 && B_GT = B_LT + 2 && B_GE = B_LT + 3, "dn_cmpother's reflection: < >, <= >="

; ts_binary's "unsupported operand type(s)" (objects.s bin_err) met an
; instance: one whose class has the operation's dunder (the left's), or
; its reflection (the right's: __radd__ for +), needs a frame, as
; dn_opother (U13: sum(); a BINARY's own operands never get here but in
; its native re-run, which dn_opother passes by). Else back, to the
; TypeError.
; Entry A16 I16; exit A16 I16. A, X, Y, t0, t1, p1, p2, m0, m1 clobbered.
dn_arother:
        lda err_op
        jsr dn_family
        bcs @f
        rts                     ; (no dunders: is, in)
@f:     pha
        clc
        adc #DF_N
        tax
        pla
; dn_opother on the operands as given (err_a, err_b), with err_op, err_a
; and err_b kept for the message.
dn_errother:
        pha                     ; the left's dunder, the right's
        phx
        lda err_a
        sta t0
        pha
        lda err_a+2
        sta t0+2
        pha
        lda err_b
        sta t1
        pha
        lda err_b+2
        sta t1+2
        pha
        lda err_op
        pha                     ; 1,s .. 9,s: them; 11,s: X, 13,s: A
        lda 11,s
        tax
        lda 13,s
        jsr dn_opother
        pla
        sta err_op
        pla
        sta err_b+2
        pla
        sta err_b
        pla
        sta err_a+2
        pla
        sta err_a
        pla
        pla
        rts

; ---- NEG, POS, INVERT ----------------------------------------------------------

; A unary op met an instance (vm.s op_unary: [x] on the stack, vm_ip at
; the op, A = 0, 2, 4: -, +, ~): carry set and its __neg__ ... frame
; ready ([f x], a plain return); carry clear and A kept when its class has
; none (the op raises natively).
dn_unary:
        pha
        lsr a
        clc
        adc #DN_UNARY-DN_FWD
        ldx #4
        jsr dn_find
        bcs @f
        pla
        clc
        rts
@f:     pla
        jsr dn_code
        lda #1
        sta bi_argc
        lda vm_sp+2
        sta bi_args+2
        sta f:bi_base+2
        sta p2+2
        lda vm_sp               ; [x] -> [f x]
        sec
        sbc #4
        sta p2
        sta f:bi_base
        lda [p2]
        sta [vm_sp]
        ldy #2
        lda [p2],y
        sta [vm_sp],y
        lda t2
        sta [p2]
        lda t2+2
        sta [p2],y
        lda vm_sp
        sta bi_args
        clc
        adc #4
        sta vm_sp
        inc vm_ip
        sec
        rts

; ---- with (U16) ---------------------------------------------------------------

; BEFORE_WITH: [m] -> [exit m enter m] and __enter__'s frame ready (the
; plain kind: what it returns lands above [exit m]), vm_ip past the op.
; exit and enter are m's class's __exit__ and __enter__ (Python functions,
; a dunder's deviation), each called with m first. Without them (or m no
; instance): CPython's TypeError, at the op (__enter__ asked first).
; Entry A16 I16; exit A16 I16, carry set (or a raise).
dn_bwith:
        ldx #4
        jsr dn_cls              ; t0 = m's class
        bcs @cls
        brl @nocm
@cls:
        lda f:cn_first
        clc
        adc #CN_ENTER
        sta err_name
        jsr cl_find             ; (t0 kept)
        bcs @ent
        brl @nocm
@ent:   lda r0+2
        pha
        lda r0
        pha                     ; 1,s: __enter__
        jsr dn_code             ; (a Python function)
        lda f:cn_first
        clc
        adc #CN_EXIT
        sta err_name
        jsr cl_find
        bcc @noexit
        jsr dn_code
        lda vm_sp               ; [m] -> [exit m enter m]
        sec
        sbc #4
        sta p2
        lda vm_sp+2
        sta p2+2
        lda [p2]
        ldy #4
        sta [p2],y
        ldy #12
        sta [p2],y
        ldy #2
        lda [p2],y
        ldy #6
        sta [p2],y
        ldy #14
        sta [p2],y
        lda r0
        sta [p2]
        lda r0+2
        ldy #2
        sta [p2],y
        pla
        sta r0
        ldy #8
        sta [p2],y
        pla
        sta r0+2
        ldy #10
        sta [p2],y
        lda p2                  ; enter(m)
        clc
        adc #8
        sta f:bi_base
        adc #4
        sta bi_args
        lda p2+2
        sta f:bi_base+2
        sta bi_args+2
        lda #1
        sta bi_argc
        lda vm_sp
        clc
        adc #12
        sta vm_sp
        jsr dn_code             ; p1: its code
        lda #$0000
        sta f:fr_knext
        inc vm_ip
        sec
        rts
@noexit:
        pla
        pla
        ldx #ec_nocmx & $FFFF
        bra @raise
@nocm:  ldx #ec_nocm & $FFFF
@raise: lda vm_sp               ; (m: err_a)
        sec
        sbc #4
        sta p2
        lda vm_sp+2
        sta p2+2
        lda [p2]
        sta err_a
        ldy #2
        lda [p2],y
        sta err_a+2
        jml ts_raise_fc_l

; WITH_EXIT: [exit m prev X W] -> [exit m prev X W exit m a b c] and
; __exit__'s frame ready (FRK_WEXIT), vm_ip past the op: (a, b, c) is
; (None, None, None), or for an exception (W True) (type(X), X, None) (its
; traceback None: an exception's __traceback__ is, a deviation).
; Entry A16 I16; exit A16 I16, carry set.
dn_wexitcall:
        lda vm_sp
        sec
        sbc #20
        sta p2                  ; p2: [exit m prev X W]
        lda vm_sp+2
        sta p2+2
        ldy #6                  ; exit and m again, at +20
@c:     lda [p2],y
        pha
        tya
        clc
        adc #20
        tay
        pla
        sta [p2],y
        tya
        sec
        sbc #22
        tay
        bpl @c
        ldx #C_NONE             ; a, b: None
        stx t0
        stx t1
        stz t0+2
        stz t1+2
        ldy #16                 ; W True: an exception
        lda [p2],y
        cmp #C_TRUE
        bne @args
        ldy #18
        lda [p2],y
        bne @args
        ldy #12                 ; X
        lda [p2],y
        sta t1
        sta t2
        ldy #14
        lda [p2],y
        sta t1+2
        sta t2+2
        ldy #EX_CLASS           ; its class
        lda [t2],y
        sta t0
        ldy #EX_CLASS+2
        lda [t2],y
        sta t0+2
@args:  ldy #28
        lda t0
        sta [p2],y
        ldy #30
        lda t0+2
        sta [p2],y
        ldy #32
        lda t1
        sta [p2],y
        ldy #34
        lda t1+2
        sta [p2],y
        ldy #36
        lda #C_NONE
        sta [p2],y
        ldy #38
        lda #$0000
        sta [p2],y
        lda p2                  ; exit(m, a, b, c)
        clc
        adc #20
        sta f:bi_base
        adc #4
        sta bi_args
        adc #16
        sta vm_sp
        lda p2+2
        sta f:bi_base+2
        sta bi_args+2
        lda #4
        sta bi_argc
        ldy #20
        lda [p2],y
        sta r0
        ldy #22
        lda [p2],y
        sta r0+2
        jsr dn_code             ; p1: its code
        lda #FRK_WEXIT
        sta f:fr_knext
        inc vm_ip
        sec
        rts

; dn_ret's FRK_WEXIT (t0 = __exit__'s answer; [exit m prev X W], vm_ip
; past WITH_EXIT): an exception (W True) is swallowed when the answer is
; true: [exit m prev None False], and END_FINALLY goes on past the with.
; Its truth is native (an instance's __bool__ there: the (NOPL result
; truth) line), raised at WITH_EXIT (#10).
; Entry A16 I16; exit A16 I16, carry clear.
dn_wexit:
        jsr @w
        ldy #4
        lda [p2],y
        cmp #C_TRUE
        bne @x
        ldy #6
        lda [p2],y
        bne @x
        dec vm_ip
        jsl ts_truth_l
        pha
        inc vm_ip
        pla
        beq @x
        jsr @w
        lda #C_NONE
        sta [p2]
        ldy #4
        lda #C_FALSE
        sta [p2],y
        lda #$0000
        ldy #2
        sta [p2],y
        ldy #6
        sta [p2],y
@x:     clc
        rts
; p2 = X's cell ([X W] on the top).
@w:     lda vm_sp
        sec
        sbc #8
        sta p2
        lda vm_sp+2
        sta p2+2
        rts

ec_nocm: .byte "TypeError: '",2,"' object does not support the context manager protocol",0
ec_nocmx: .byte "TypeError: '",2,"' object does not support the context manager protocol (missed __exit__ method)",0
ec_dnfunc: .byte "TypeError: a dunder must be a Python function in Threadsnake",0
ec_strret: .byte "TypeError: __str__ returned non-string (type ",2,")",0
ec_reprret: .byte "TypeError: __repr__ returned non-string (type ",2,")",0
ec_iterret: .byte "TypeError: iter() returned non-iterator of type '",2,"'",0
ec_boolret: .byte "TypeError: __bool__ should return bool, returned ",2,0
ec_lenint: .byte "TypeError: '",2,"' object cannot be interpreted as an integer",0
ec_lenneg: .byte "ValueError: __len__() should return >= 0",0
