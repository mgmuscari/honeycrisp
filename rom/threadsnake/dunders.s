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

; The names, interned after cn_names (objects.s cn_intern): DN_* order.
dn_names:
        .byte 14,"NotImplemented"
        .byte 7,"__add__", 7,"__sub__", 7,"__mul__", 12,"__floordiv__"
        .byte 7,"__mod__", 7,"__pow__", 10,"__lshift__", 10,"__rshift__"
        .byte 7,"__and__", 7,"__xor__", 6,"__or__"
        .byte 8,"__radd__", 8,"__rsub__", 8,"__rmul__", 13,"__rfloordiv__"
        .byte 8,"__rmod__", 8,"__rpow__", 11,"__rlshift__", 11,"__rrshift__"
        .byte 8,"__rand__", 8,"__rxor__", 7,"__ror__"
        .byte 8,"__iadd__", 8,"__isub__", 8,"__imul__", 13,"__ifloordiv__"
        .byte 8,"__imod__", 8,"__ipow__", 11,"__ilshift__", 11,"__irshift__"
        .byte 8,"__iand__", 8,"__ixor__", 7,"__ior__"
        .byte 7,"__neg__", 7,"__pos__", 10,"__invert__"
        .byte 0

; A = the CL_DMASK bit of dunder A (DN_FWD + A): a binary family's three
; share one (0-10), the unary ones have theirs (11-13).
; Entry A16 I16; exit A16 I16.
dn_kbit:
        cmp #DN_UNARY-DN_FWD
        bcs @u
@m:     cmp #DF_N
        bcc @x
        sbc #DF_N
        bra @m
@u:     sbc #DN_UNARY-DN_FWD-DF_N
@x:     rts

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
        bne @no
        ldy #IN_CLASS+2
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
        bcc @no
        lda t0
        sta p1
        lda t0+2
        sta p1+2
        jsr cl_fresh
        lda 1,s
        jsr dn_kbit
        asl a
        tax
        ldy #CL_DMASK
        lda [p1],y
        and f:cl_bits,x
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

; dn_ret's for FRK_BIN* (X; t0 = the method's result). Not
; NotImplemented: it replaces [a b]. Else the next method's frame (carry
; set), or the op once more, natively (dn_skip; carry clear).
dn_binret:
        cpx #FRK_BINR           ; (b's left a copy of a above [a b])
        bne @n
        jsr dn_drop
@n:     lda t0+2
        bne @val
        lda t0
        cmp #C_NOTIMPL
        bne @val
        lda vm_ip               ; (the op's start, #10)
        sec
        sbc #OPL_BIN
        sta vm_ip
        txa                     ; FRK_BINI/F/R: DP_AFTERI/F/R
        sec
        sbc #FRK_BINI-DP_AFTERI
        jsr dn_step
        bcs @x
        lda #$0001
        sta f:dn_skip
        clc
@x:     rts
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

DP_START   = 0                  ; dn_step's phases
DP_AFTERI  = 1                  ; (after the __iadd__, __add__, __radd__
DP_AFTERF  = 2                  ; declined: FRK_BINI + 1 ...)
DP_AFTERR  = 3
        .assert FRK_BINF - FRK_BINI = DP_AFTERF - DP_AFTERI && FRK_BINR - FRK_BINI = DP_AFTERR - DP_AFTERI, "dn_binret's phases"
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
        pha                     ; 3,s: the op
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
        lda f:fr_knext
        cmp #FRK_BINR
        beq @r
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

ec_dnfunc: .byte "TypeError: a dunder must be a Python function in Threadsnake",0
