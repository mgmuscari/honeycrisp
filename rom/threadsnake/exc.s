; =====================================================================
; Exceptions (T3, docs/design/threadsnake-tier1.md "T3. Exceptions"), in
; bank $FC: exception objects, made from every error Threadsnake raises
; and by calling a class; str(), repr() and the attributes of one; and
; the class hierarchy's walk.
;
; An exception (TY_EXC) holds its class (C_EXC + 4k, an immediate until
; T4 makes classes real), its args (a tuple), __context__, __cause__, its
; traceback and EXF_* flags. The classes, their names and their bases
; are data in $FE (repl.s ex_cname, ex_parent), where ts_typename hands
; out the names; this code reads them long.
;
; Every error is printed, as before, through ts_err_begin ... ts_err_end
; (ts_raise's messages, and the sites that print piece by piece); while
; it is (TSF_ERRMSG), the text goes to ex_buf, and ts_err_end makes the
; exception from it here (ex_make): the class its first word names, the
; rest its message. What is printed for an uncaught one comes from the
; object (repl.s ex_raise), so the line and the object always agree.
;
; Like strings.s, this runs with DBR = $FC and reaches $FE through
; seam.s's long veneers; its messages live in $FE (repl.s).
; =====================================================================

; ---- making one ----------------------------------------------------------------

; r0 = a new exception from the message in ex_buf (ex_n characters):
; the class the text before its ':' names (or the whole text, for one
; with no message), args = (ex_arg,) when an error gave one, else
; (the message after ": ",), else (). Text that names no class is a
; defect: SystemError, with the whole text as its message.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
ex_make:
        lda f:gc_tmpn
        pha                     ; 1,s: the holds at entry
        lda f:ex_arg+2          ; an args[0] given: held
        ora f:ex_arg
        beq @nag
        lda f:ex_arg
        sta p0
        lda f:ex_arg+2
        sta p0+2
        jsr fc_hold
@nag:   ldx #$0000              ; X: the name's length
@nl:    txa
        cmp f:ex_n
        beq @nend
        lda f:ex_buf,x
        and #$00FF
        cmp #':'
        beq @nend
        inx
        bra @nl
@nend:  stx m0                  ; m0: where the name ends
        jsr ex_lookup           ; A = the class, carry set when found
        bcs @found
        stz m0                  ; (a defect: all of it the message)
        lda #C_EXC+4*EX_SYSTEM
        bra @cls
@found: lda m0                  ; ": " after the name: skip it
        inc a
        inc a
        sta m0
        lda m1
@cls:   pha                     ; 1,s: the class (3,s the holds)
        lda f:ex_arg+2          ; args: (ex_arg,)
        ora f:ex_arg
        bne @one
        lda m0                  ; (the message, after the name)
        cmp f:ex_n
        bcs @none
        lda f:ex_n
        sec
        sbc m0
        jsl str_new_l
        ldx m0                  ; copy it in
        ldy #6
@cp:    txa
        cmp f:ex_n
        beq @copied
        lda f:ex_buf,x
        M8
        sta [p0],y
        M16
        inx
        iny
        bra @cp
@copied:
        jsr fc_hold
@one:   lda #1
        bra @tup
@none:  lda #0
@tup:   pha
        jsl tp_new_l
        pla
        beq @mk
        lda f:gc_tmpn           ; its item: the newest hold
        tax
        lda f:gc_tmp-4,x
        ldy #8
        sta [p0],y
        lda f:gc_tmp-2,x
        ldy #10
        sta [p0],y
@mk:    lda #$0000
        sta f:ex_arg
        sta f:ex_arg+2
        lda p0
        sta t0
        lda p0+2
        sta t0+2
        jsr fc_hold             ; (the args)
        pla
        jsr ex_new
        pla                     ; the holds go
        sta f:gc_tmpn
        rts

; Carry set and m1 = C_EXC + 4k when the m0 characters at ex_buf name
; class k; carry clear when they name none.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
ex_lookup:
        lda #$0000
@k:     cmp #EX_N
        bcs @no
        pha
        asl a
        tax
        lda f:ex_cname,x        ; its name, at $FE:X
        tax
        ldy #$0000
@c:     lda f:ex_cname & $FF0000,x
        and #$00FF
        beq @end
        cpy m0
        beq @next               ; (the text is shorter)
        sta m1
        phx
        tyx
        lda f:ex_buf,x
        plx
        and #$00FF
        cmp m1
        bne @next
        inx
        iny
        bra @c
@end:   cpy m0
        bne @next
        pla
        asl a
        asl a
        adc #C_EXC
        sta m1
        sec
        rts
@next:  pla
        inc a
        bra @k
@no:    clc
        rts

; r0 = p0 = a new exception of class A (a C_EXC cell; a class's own: its
; caller writes EX_CLASS+2 next, U15), its args the tuple t0 (rooted by
; the caller); no attributes, context, cause or traceback yet.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
ex_new: pha
        lda #EX_SIZE
        ldx #TY_EXC
        jsl ts_alloc_l
        pla
        ldy #EX_CLASS
        sta [p0],y
        lda #$0000
        ldy #EX_CLASS+2
        sta [p0],y
        ldy #EX_DICT
        sta [p0],y
        iny
        iny
        sta [p0],y
        ldy #EX_ARGS
        lda t0
        sta [p0],y
        iny
        iny
        lda t0+2
        sta [p0],y
        ldy #EX_CONTEXT         ; None, None, None
@n:     lda #C_NONE
        sta [p0],y
        iny
        iny
        lda #$0000
        sta [p0],y
        iny
        iny
        cpy #EX_FLAGS
        bne @n
        sta [p0],y              ; no flags
        jmp fc_p0_r0

; A class called: ValueError('x', 1) is an exception with those args.
; Keyword arguments: TypeError, as CPython's, but ImportError's (and
; ModuleNotFoundError's) name= and path=, its attributes (T6a U6b, #26).
; t0 = the class.
bi_excall:
        lda t0
        cmp #C_EXC+4*EX_IMPORT
        beq ex_impkw
        cmp #C_EXC+4*EX_MODNF
        beq ex_impkw
        lda f:bi_kwc
        beq ex_mkpos
        lda t0                  ; (its name, for the message)
        sec
        sbc #C_EXC
        lsr a
        lsr a
        clc
        adc f:ex_first
        sta err_name
        ldx #ec_exkw & $FFFF
        jml ts_raise_fc_l
; r0 = an exception of the class t0, its args the positional arguments.
ex_mkpos:
        lda t0
        pha                     ; 1,s: the class
        lda bi_argc
        jsl tp_new_l
        ldx #$0000              ; X: the argument's offset
@c:     txa
        lsr a
        lsr a
        cmp bi_argc
        beq @made
        txy
        lda [bi_args],y
        pha
        iny
        iny
        lda [bi_args],y
        pha
        txa
        clc
        adc #10
        tay
        pla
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
@made:  lda p0
        sta t0
        lda p0+2
        sta t0+2
        jsr fc_hold
        pla
        jsr ex_new
        jmp fc_drop
; ImportError(msg, name=..., path=...): name and path None, then each
; keyword its attribute, set as e.name = v is (its dict); any other,
; CPython's TypeError.
ex_impkw:
        jsr ex_mkpos
        lda r0
        sta p0
        lda r0+2
        sta p0+2
        jsr fc_hold             ; (the exception)
        lda #s_kwname & $FFFF
        jsr @none
        lda #s_kwpath & $FFFF
        jsr @none
        lda #$0000
@k:     cmp f:bi_kwc
        bcs @done
        pha                     ; (1,s: which)
        asl a                   ; err_name = its name
        asl a
        adc #8
        tay
        lda f:bi_kwt
        sta p2
        lda f:bi_kwt+2
        sta p2+2
        lda [p2],y
        lsr a
        lsr a
        sta err_name
        lda #s_kwname & $FFFF   ; name= or path=?
        ldx #4
        jsr @is
        beq @ok
        lda #s_kwpath & $FFFF
        ldx #4
        jsr @is
        beq @ok
        ldx #ec_impkw & $FFFF
        jml ts_raise_fc_l
@ok:    lda 1,s                 ; t1 = its value (after the positional
        clc                     ; ones)
        adc bi_argc
        asl a
        asl a
        tay
        lda [bi_args],y
        sta t1
        iny
        iny
        lda [bi_args],y
        sta t1+2
        lda f:gc_tmpn           ; t0 = the exception
        tax
        lda f:gc_tmp-4,x
        sta t0
        lda f:gc_tmp-2,x
        sta t0+2
        jsr cl_isetattr
        pla
        inc a
        bra @k
@done:  lda f:gc_tmpn           ; r0 = the exception
        tax
        lda f:gc_tmp-4,x
        sta r0
        lda f:gc_tmp-2,x
        sta r0+2
        jmp fc_drop
; Its attribute named by the 4 bytes at A (in $FC) = None.
@none:  sta p1
        lda #^s_kwname
        sta p1+2
        lda #4
        jsl ts_intern_l
        sta err_name
        lda #C_NONE
        sta t1
        stz t1+2
        lda f:gc_tmpn
        tax
        lda f:gc_tmp-4,x
        sta t0
        lda f:gc_tmp-2,x
        sta t0+2
        jmp cl_isetattr
; Zero when err_name is the name of the X bytes at A (in $FC).
@is:    sta p1
        lda #^s_kwname
        sta p1+2
        txa
        jsl ts_intern_l
        sec
        sbc err_name
        rts
s_kwname: .byte "name"
s_kwpath: .byte "path"

; ---- what one shows ----------------------------------------------------------

; Print str(t0), the exception: nothing for no args, str(args[0]) for
; one (KeyError: repr(args[0])), repr(args) for more. An instance among
; them prints natively, never running a frame (pr_nofr: #5.3, #7.2);
; ex_print_repr the same.
; Entry A16 I16; exit A16 I16. A, X, Y, p2, m0 clobbered.
ex_print_str:
        lda f:pr_nofr
        pha
        lda #$0001
        sta f:pr_nofr
        jsr ex_pstr
        pla
        sta f:pr_nofr
        rts
ex_print_repr:
        lda f:pr_nofr
        pha
        lda #$0001
        sta f:pr_nofr
        jsr ex_prepr
        pla
        sta f:pr_nofr
        rts
ex_pstr:
        jsr ex_nargs
        beq @x
        cmp #1
        bne @many
        lda t0
        pha
        lda t0+2
        pha
        ldx #C_EXC+4*EX_KEY
        jsr ex_tisa
        php
        jsr ex_arg0
        plp
        bcs @key
        jsl ts_print_value_l
        bra @back
@key:   jsl ts_print_repr_l
@back:  pla
        sta t0+2
        pla
        sta t0
@x:     rts
@many:  jmp ex_print_args

; ts_print_value's and ts_print_repr's way to the two above (objects.s):
; an exception of a class of its own that has __str__ (ex_prval:
; __repr__) needs a frame, as an instance does (U15); BaseException's
; own are native, so the other never stands in for it.
; Entry A16 I16; exit A16 I16 (or never). Everything but the VM
; registers and t0 clobbered.
ex_pval:
        lda #DN_STR-DN_FWD
        jsr ex_pneed
        jmp ex_print_str
ex_prval:
        lda #DN_REPR-DN_FWD
        jsr ex_pneed
        jmp ex_print_repr
; ts_frame_needed (never returns) when the exception t0's class is its
; own and has dunder A, unless nothing may run a frame here (dn_prinst's
; reasons: a bounded repr, an error's message, an exception's text).
ex_pneed:
        tax
        ldy #EX_CLASS+2
        lda [t0],y
        beq @no
        lda f:py_brep
        ora f:pr_nofr
        bne @no
        lda ts_flags
        and #TSF_ERRMSG
        bne @no
        lda t0+2
        pha
        lda t0
        pha
        ldy #EX_CLASS+2
        lda [t0],y
        pha
        ldy #EX_CLASS
        lda [t0],y
        sta t0
        pla
        sta t0+2
        txa
        jsr dn_findt            ; (dunders.s)
        pla
        sta t0
        pla
        sta t0+2
        bcc @no
        jml ts_frame_needed
@no:    rts

; Print repr(t0), the exception: its class's name, then (repr(args[0]))
; for one argument, repr(args) for none or more.
; Entry A16 I16; exit A16 I16. A, X, Y, p2, m0 clobbered.
ex_prepr:
        jsr ex_putname
        jsr ex_nargs
        cmp #1
        bne ex_print_args
        lda t0
        pha
        lda t0+2
        pha
        lda #'('
        jsl ts_putc_l
        jsr ex_arg0
        jsl ts_print_repr_l
        lda #')'
        jsl ts_putc_l
        pla
        sta t0+2
        pla
        sta t0
        rts
; Print repr(t0's args) (t0 kept).
ex_print_args:
        lda t0
        pha
        lda t0+2
        pha
        ldy #EX_ARGS
        lda [t0],y
        tax
        ldy #EX_ARGS+2
        lda [t0],y
        sta t0+2
        stx t0
        jsl ts_print_repr_l
        pla
        sta t0+2
        pla
        sta t0
        rts

; Print the name of the exception t0's class (ex_putqual: its
; __qualname__, as CPython's uncaught line has it): a C_EXC cell's from
; ex_cname, a class's own from its CL_NAME or CL_QUAL (U15). t0 kept.
; Entry A16 I16; exit A16 I16. A, X, Y, p2 clobbered.
ex_putname:
        ldx #CL_NAME
        bra ex_putn
ex_putqual:
        ldx #CL_QUAL
ex_putn:
        ldy #EX_CLASS+2
        lda [t0],y
        bne @heap
        ldy #EX_CLASS
        lda [t0],y
        bra ex_putcname
@heap:  sta p2+2
        ldy #EX_CLASS
        lda [t0],y
        sta p2
        lda t0+2
        pha
        lda t0
        pha
        txy
        lda [p2],y
        sta t0
        iny
        iny
        lda [p2],y
        sta t0+2
        jsl ts_print_value_l
        pla
        sta t0
        pla
        sta t0+2
        rts
; ...of the class A (a C_EXC cell).
ex_putcname:
        sec
        sbc #C_EXC
        lsr a
        tax
        lda f:ex_cname,x
        tax
        jsl ts_puts_l
        rts

; A = how many args the exception t0 has (Z by A).
; Entry A16 I16; exit A16 I16. A, Y, p2 clobbered.
ex_nargs:
        ldy #EX_ARGS
        lda [t0],y
        sta p2
        ldy #EX_ARGS+2
        lda [t0],y
        sta p2+2
        ldy #4
        lda [p2],y
        rts
; t0 = the exception t0's args[0] (p2: its args, from ex_nargs).
; Entry A16 I16; exit A16 I16. A, Y clobbered.
ex_arg0:
        ldy #8
        lda [p2],y
        sta t0
        ldy #10
        lda [p2],y
        sta t0+2
        rts

; ---- its attributes ------------------------------------------------------------

; r0 = the attribute err_name of the exception t0: args, __context__,
; __cause__, __traceback__, __suppress_context__, and a StopIteration's
; value (args[0], or None), as data descriptors are; then its own and its
; class's, as an instance's (U15). AttributeError otherwise, as CPython's.
ex_getattr:
        ldx #$0000              ; which one? (ex_anames)
@k:     lda f:ex_anames,x
        cmp err_name
        beq @is
        inx
        inx
        cpx #EA_N*2
        bne @k
@no:    jmp cl_instattr         ; its own, its class's (U15; classes.s)
@is:    txa
        lsr a
        cmp #EA_VALUE
        beq @value
        cmp #EA_SUPPRESS
        beq @supp
        cmp #EA_TB              ; (its traceback is the unwinder's, of
        bne @fld                ; frames: not for programs yet)
        jsl ret_none_l
        rts
@fld:   tax
        lda ea_field,x          ; a field
        and #$00FF
        tay
@get:   lda [t0],y
        sta r0
        iny
        iny
        lda [t0],y
        sta r0+2
        rts
@value: ldx #C_EXC+4*EX_STOP    ; StopIteration's alone (and under it)
        jsr ex_tisa
        bcc @no
        jsr ex_nargs
        bne @a0
        jsl ret_none_l
        rts
@a0:    lda p2
        sta t0
        lda p2+2
        sta t0+2
        ldy #8
        bra @get
@supp:  ldy #EX_FLAGS
        lda [t0],y
        and #EXF_SUPPRESS
        cmp #EXF_SUPPRESS       ; (carry: set)
        jmp fc_ret_bool
; x.name = v and del x.name on an exception (classes.s cl_setattr,
; cl_delattr): its own fields (args, __context__, __cause__,
; __traceback__, __suppress_context__) are Threadsnake's to set, a
; deviation; anything else (value too) goes to its dict, as CPython's.
; Entry A16 I16; exit A16 I16 (or never). A, X clobbered.
ex_nofield:
        ldx #$0000
@k:     lda f:ex_anames,x
        cmp err_name
        beq @is
        inx
        inx
        cpx #EA_N*2
        bne @k
@x:     rts
@is:    cpx #EA_VALUE*2
        beq @x
        lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        ldx #ec_exfield & $FFFF
        jml ts_raise_fc_l

; Carry set and A = the builtin that is BaseException's attribute
; err_name, when t0 is an exception (classes.s cl_method's last resort but
; object's; ex_mattr: cl_superfind's, at an exception class in an MRO):
; __init__ (<excinit>), __str__ (<excstr>), __repr__ (object's, which
; prints an exception as BaseException's does).
; Entry A16 I16; exit A16 I16. A, X clobbered.
ex_methattr:
        lda [t0]
        and #$00FF
        cmp #TY_EXC
        beq ex_mattr
        clc
        rts
ex_mattr:
        lda err_name
        sec
        sbc f:cn_first
        ldx #C_BUILTIN+4*BI_EXCINIT
        cmp #CN_INIT
        beq @y
        cmp #DN_STR
        beq @str
        ldx #C_BUILTIN+4*BI_OBJREPR
        cmp #DN_REPR
        beq @y
        clc
        rts
@y:     txa
        sec
        rts
@str:   ldx #C_BUILTIN+4*BI_KEYSTR ; (KeyError's own, under KeyError: T5
        lda t0+2                ; U1; t0 a class cell, or an exception)
        bne @inst
        lda t0
        cmp #C_EXC+4*EX_KEY
        beq @y
        bra @base
@inst:  ldx #C_EXC+4*EX_KEY
        jsr ex_tisa
        ldx #C_BUILTIN+4*BI_KEYSTR
        bcs @y
@base:  ldx #C_BUILTIN+4*BI_EXCSTR
        bra @y

; Carry set and A = the builtin that is attribute err_name of an exception
; class itself (a cell: ValueError.__init__ ...), reached as object.X is
; (methods.s ty_attr, #57): BaseException's __init__, __str__, __repr__,
; then object's __eq__, __ne__, __hash__ (dunders.s dn_objattr).
; Entry A16 I16; exit A16 I16. A, X clobbered.
ex_cellattr:
        jsr ex_mattr
        bcs @x
        jsr dn_objattr
@x:     rts

; BaseException.__init__(self, *args) (<excinit>: super().__init__(...) in
; a class's own __init__, U15): self's args are the rest; None. Keywords:
; CPython's TypeError.
bi_excinit:
        lda bi_argc
        beq @bad
        lda [bi_args]
        sta t0
        ldy #2
        lda [bi_args],y
        sta t0+2
        jsl ts_type_l
        cmp #TY_EXC
        bne @bad
        lda f:bi_kwc
        beq @ok
        lda t0
        sta r0
        lda t0+2
        sta r0+2
        jmp cl_nokw             ; (classes.s)
@ok:    lda bi_argc
        dec a
        ldx #4
        jsr cl_argtup           ; (classes.s)
        lda [bi_args]
        sta p2
        ldy #2
        lda [bi_args],y
        sta p2+2
        ldy #EX_ARGS
        lda p0
        sta [p2],y
        iny
        iny
        lda p0+2
        sta [p2],y
        jsl ret_none_l
        rts
@bad:   ldx #ec_excself & $FFFF
        jml ts_raise_fc_l

; BaseException.__str__(self) (<excstr>: super().__str__() in a class's
; own, U15): str() natively (pr_nofr), never self's own __str__ again.
bi_excstr:
        lda bi_argc             ; one argument: str(args[0]), a KeyError's
        cmp #1                  ; too (only KeyError's own __str__ is a
        bne bi_keystr
        lda [bi_args]           ; repr: <keystr>, T5 U1)
        sta t0
        ldy #2
        lda [bi_args],y
        sta t0+2
        jsl ts_type_l
        cmp #TY_EXC
        bne bi_keystr
        jsr ex_nargs
        cmp #1
        bne bi_keystr
        jsr ex_arg0
        lda #$0001
        sta f:pr_nofr
        jsl ts_str_l
        lda #$0000
        sta f:pr_nofr
        rts
; KeyError.__str__(self) (<keystr>): as str(self), natively, its one
; argument a repr.
bi_keystr:
        lda #$0001
        sta f:pr_nofr
        jsl bi_str_l
        lda #$0000
        sta f:pr_nofr
        rts

; Per EA_*: its field (EA_VALUE and EA_SUPPRESS are worked out).
ea_field: .byte EX_ARGS, 0, EX_CONTEXT, EX_CAUSE, EX_TB, 0
        .assert * - ea_field = EA_N, "an exception attribute without its field"

; ---- the hierarchy ---------------------------------------------------------------

; Carry set when the exception p2 is an instance of X, a C_EXC cell: its
; class is X or under it; a class's own has X in its MRO, which holds all
; its builtin bases (#19.1, #8.4). A builtin class is under an X no
; other derives from (ex_kids) only when it is X: no walk, as every raise
; asks MemoryError's and KeyboardInterrupt's (unwind.s ex_pausing). p2
; kept.
; Entry A16 I16; exit A16 I16. A, X, Y, m1 clobbered.
ex_isa:
        stx m1
        ldy #EX_CLASS+2
        lda [p2],y
        bne @heap
        ldy #EX_CLASS
        lda [p2],y
        cmp m1
        beq @is
        pha
        txa
        sec
        sbc #C_EXC
        lsr a
        lsr a
        tax
        lda ex_kids,x
        and #$00FF
        bne @walk
        pla
        clc
        rts
@walk:  pla
        ldx m1
        jmp ex_subclass
@is:    sec
        rts
@heap:
        lda p2+2
        pha
        lda p2
        pha
        ldy #EX_CLASS
        lda [p2],y
        tax
        ldy #EX_CLASS+2
        lda [p2],y
        sta p2+2
        stx p2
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
        sta m1+2                ; (the end)
        ldy #8
@m:     cpy m1+2
        bcs @no
        lda [p2],y
        iny
        iny
        cmp m1
        bne @n
        lda [p2],y
        beq @yes
@n:     iny
        iny
        bra @m
@no:    clc
        bra @x
@yes:   sec
@x:     pla
        sta p2
        pla
        sta p2+2
        rts
; Per exception class (EX_*): 1 when another derives from it (ex_parent
; names it).
ex_kids: .byte 1, 1, 1, 0, 0, 1, 0, 0, 0, 0     ; BaseException .. TypeError
        .byte 1, 0, 0, 1, 0, 0, 0, 0, 0, 0      ; NameError .. KeyboardInterrupt
        .byte 1, 1, 0, 1, 0, 0, 0               ; SyntaxError .. GeneratorExit
        .byte 0                                 ; FileNotFoundError
        .byte 1, 0                              ; ImportError, ModuleNotFoundError
        .byte 0                                 ; TabError
        .assert * - ex_kids = EX_N, "an exception class without its ex_kids"
; ...the exception t0. p2 kept.
ex_tisa:
        lda p2+2
        pha
        lda p2
        pha
        lda t0
        sta p2
        lda t0+2
        sta p2+2
        jsr ex_isa
        pla
        sta p2
        pla
        sta p2+2
        rts

; Carry set when class A is class X or derives from it (C_EXC cells).
; Entry A16 I16; exit A16 I16. A, Y clobbered.
ex_subclass:
        stx m1
@l:     cmp m1
        beq @yes
        sec
        sbc #C_EXC
        lsr a
        lsr a
        tay
        tyx
        lda f:ex_parent,x
        and #$00FF
        cmp #$00FF
        beq @no
        asl a
        asl a
        adc #C_EXC
        bra @l
@yes:   sec
        rts
@no:    clc
        rts

; ---- printing an uncaught one, and the one made at boot ------------------------

; Print the line CPython ends an uncaught exception's traceback with:
; its class's name (a class's own: its __qualname__), then ": " and
; str(t0) unless that is empty (no args, or one empty str). A class's own
; __str__ doesn't run here: the args are printed as BaseException's are
; (#5.3, a deviation).
; Entry A16 I16; exit A16 I16. A, X, Y, p2, m0, m1 clobbered.
ex_print_line:
        jsr ex_putmod
        jsr ex_putqual
        jsr ex_nargs
        beq @x
        cmp #1
        bne @str
        ldx #C_EXC+4*EX_KEY     ; (KeyError's str is a repr: never empty)
        jsr ex_tisa
        bcs @str
        lda t0                  ; one empty str: nothing
        pha
        lda t0+2
        pha
        jsr ex_arg0
        jsr fc_str_t0
        pla
        sta t0+2
        pla
        sta t0
        bcc @str
        ldy #4
        lda [p2],y
        beq @x
@str:   lda #':'
        jsl ts_putc_l
        lda #' '
        jsl ts_putc_l
        jmp ex_print_str
@x:     rts

; A class's own: its __module__ and '.', unless it is '__main__' or
; 'builtins' (CPython's traceback: lib.Err: u; T6a U6b, #26). t0 kept.
; Entry A16 I16; exit A16 I16. A, X, Y, p2 clobbered.
ex_putmod:
        ldy #EX_CLASS+2
        lda [t0],y
        beq @x
        sta p2+2
        ldy #EX_CLASS
        lda [t0],y
        sta p2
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
        bcc @r
        lda #s_mbuiltins & $FFFF
        jsr cl_str8
        bcs @r
        lda #s_mmain & $FFFF
        jsr cl_str8
        bcs @r
        jsl ts_print_value_l
        lda #'.'
        jsl ts_putc_l
@r:     pla
        sta t0
        pla
        sta t0+2
@x:     rts

; At boot: ex_mem = MemoryError(), raised when there is no room to make
; the exception an error describes (repl.s ts_err_end).
; Entry A16 I16; exit A16 I16. A, X, Y, t0, p0, r0 clobbered.
ex_boot:
        lda #0
        jsl tp_new_l
        lda p0
        sta t0
        lda p0+2
        sta t0+2
        jsr fc_hold
        lda #C_EXC+4*EX_MEMORY
        jsr ex_new
        lda p0
        sta f:ex_mem
        lda p0+2
        sta f:ex_mem+2
        jmp fc_drop

; ---- raising one (unwind.s) ----------------------------------------------------

; t0 = r0 = the exception t0 is (itself), or makes (a class: called with
; no arguments); carry set. Carry clear when it is neither (A = 0), or a
; class whose __init__ is its own must be called by bytecode (A = 1:
; classes.s cl_excraise, U15b).
; Entry A16 I16; exit A16 I16. A, X, Y, p0 clobbered.
ex_inst:
        lda t0+2
        bne @obj
        lda t0
        cmp #C_EXC
        bcc @no
        cmp #C_EXC+EX_N*4
        bcs @no
        pha                     ; a class
        lda #0
        jsl tp_new_l
        lda p0
        sta t0
        lda p0+2
        sta t0+2
        jsr fc_hold
        pla
        jsr ex_new
        jsr fc_drop
        lda r0
        sta t0
        lda r0+2
        sta t0+2
        sec
        rts
@obj:   lda t0
        and #$0003
        bne @no
        lda [t0]
        and #$00FF
        cmp #TY_CLASS
        bne @nc
        jmp cl_excraise         ; (classes.s: a class's own, U15)
@nc:    cmp #TY_EXC
        bne @no
        lda t0
        sta r0
        lda t0+2
        sta r0+2
        sec
        rts
@no:    lda #0
        clc
        rts

; An except clause's test: does the exception t0 match t1, a class or a
; tuple of classes? Carry set and A = 1 (it does) or 0; carry clear when
; t1 (or an item of it) is not an exception class. A class of its own is
; one when it derives from one, and the match is U4's walk (cl_isa: its
; MRO), U15.
; Entry A16 I16; exit A16 I16. A, X, Y, t2, p2, r0, m0, m1 clobbered.
ex_match:
        lda t1+2
        beq @one
        lda t1
        and #$0003
        bne @bad
        lda [t1]
        and #$00FF
        cmp #TY_TUPLE
        beq @tup
@one:   lda t1
        sta t2
        lda t1+2
        sta t2+2
        jsr ex_valid
        bcc @x
        jmp ex_is
@tup:   ldy #4                  ; every item a class (as CPython checks,
        lda [t1],y              ; before matching any)
        asl a
        asl a
        adc #8
        sta m1+2                ; (the end)
        ldy #8
@v:     cpy m1+2
        beq @all
        jsr ex_item
        phy
        jsr ex_valid
        ply
        bcc @x
        iny
        iny
        iny
        iny
        bra @v
@all:   ldy #8                  ; then any it matches
@m:     cpy m1+2
        beq @nom
        jsr ex_item
        phy
        jsr ex_is
        ply
        cmp #1
        beq @x                  ; (carry set)
        iny
        iny
        iny
        iny
        bra @m
@nom:   lda #0
        sec
@x:     rts
@bad:   clc
        rts

; t2 = the cell at Y in the tuple t1.
; Entry A16 I16; exit A16 I16. A clobbered.
ex_item:
        lda [t1],y
        sta t2
        iny
        iny
        lda [t1],y
        sta t2+2
        dey
        dey
        rts

; Carry set when t2 is an exception class: a C_EXC cell, or a class of
; its own under one (classes.s cl_isexc).
; Entry A16 I16; exit A16 I16. A, X, Y, p2, m0 clobbered.
ex_valid:
        lda t2+2
        bne @heap
        lda t2
        cmp #C_EXC
        bcc @no
        cmp #C_EXC+EX_N*4
        bcs @no
        sec
        rts
@heap:  sta p2+2
        lda t2
        sta p2
        and #$0003
        bne @no
        lda [p2]
        and #$00FF
        cmp #TY_CLASS
        bne @no
        jmp cl_isexc
@no:    clc
        rts

; A = 1 when the exception t0's class is t2 or under it, else 0; carry
; set. t0, t1 kept.
; Entry A16 I16; exit A16 I16. A, X, Y, p2, r0, m0, m1 clobbered.
ex_is:
        ldy #EX_CLASS+2         ; two builtin classes: ex_parent's chain
        lda [t0],y
        ora t2+2
        bne @mro
        ldy #EX_CLASS
        lda [t0],y
        ldx t2
        jsr ex_subclass
        bra @x
@mro:   ldy #EX_CLASS           ; else U4's walk
        lda [t0],y
        sta r0
        ldy #EX_CLASS+2
        lda [t0],y
        sta r0+2
        lda t1+2
        pha
        lda t1
        pha
        lda t2
        sta t1
        lda t2+2
        sta t1+2
        jsr cl_isa              ; (classes.s)
        pla
        sta t1
        pla
        sta t1+2
@x:     lda #0
        rol a
        sec
        rts

; A = the line of code object p1 at bytecode offset X: its line table's
; (CO_LINES): from the first line, each entry's steps while its offset
; step stays at or below X.
; Entry A16 I16; exit A16 I16. A, X, Y, m0, m1 clobbered.
co_line:
        stx m0                  ; the offset wanted
        ldy #CO_LINES
        lda [p1],y
        tay
        lda [p1],y              ; its entries
        sta m1
        iny
        iny
        lda [p1],y              ; the first line
        sta m1+2
        ldx #$0000              ; the offset so far
@l:     lda m1
        beq @x
        dec m1
        iny
        iny
        lda [p1],y
        and #$00FF
        stx m0+2
        clc
        adc m0+2
        cmp m0
        beq @take
        bcs @x                  ; past it
@take:  tax
        lda [p1],y              ; the line's step, signed
        xba
        and #$00FF
        cmp #$0080
        bcc @pos
        ora #$FF00
@pos:   clc
        adc m1+2
        sta m1+2
        bra @l
@x:     lda m1+2
        rts

; ---- generators: throw() and close() (T3 U3; here, cold, from gens.s:
; mailbox #40) ------------------------------------------------------------------

; The generator just resumed (vm_fp) is thrown the exception t1. Stopped
; in a yield from over a generator (at its jump back to the SEND), that
; one is thrown it instead, as CPython's gen_throw does, and so on
; inward; else it is raised here.
; Entry A16 I16 (from gens.s gen_resume); exit: to vm_next (or a raise).
gen_throw_in:
        lda [vm_ip]
        and #$00FF
        cmp #OP_JUMP_BACKWARD   ; (U10a-0b: the jump back is one)
        bne @here
        ldy #1
        lda [vm_ip],y
        clc
        adc vm_bc
        sta p2
        lda vm_ip+2
        sta p2+2
        lda [p2]
        and #$00FF
        cmp #OP_SEND
        bne @here
        lda p2
        pha
        lda vm_sp               ; [it]: a generator?
        sec
        sbc #4
        sta p0
        lda vm_sp+2
        sta p0+2
        lda [p0]
        sta t0
        ldy #2
        lda [p0],y
        sta t0+2
        jsl ts_type_l
        ply
        cmp #TY_GEN
        bne @here
        tya                     ; at the SEND, as op_send leaves it
        sta vm_ip
        clc
        adc #3
        sec
        sbc vm_co
        ldy #FR_IP
        sta [vm_fp],y
        lda vm_sp
        sec
        sbc vm_fp
        ldy #FR_SP
        sta [vm_fp],y
        ldy #GN_FRAME+2         ; (it's suspended there, so started)
        lda [t0],y
        beq @here
        lda #GM_SEND|GM_THROW
        jml gen_resume_l
@here:  lda t1
        sta r0
        lda t1+2
        sta r0+2
        jml ex_raise_l

; The unwinder (unwind.s) left the generator p2, finished, for its
; resumer (vm_fp now), by the exception ex_cur. Resumed by close() and
; that's the GeneratorExit: close() returns None. A StopIteration out
; of it is RuntimeError, from it (PEP 479), but out of the prelude's
; (CPython's are native, and let it through). Else nothing.
; Entry A16 I16; exit A16 I16 (or on: vm_next, a raise). A, X, Y, p1,
; p2 clobbered.
gen_raised:
        lda f:st_act            ; a steer's token passes as it is (#56.2:
        beq @g                  ; no RuntimeError, no close() end)
        jsr px_is_token
        bcc @g
        rts
@g:     ldy #GN_CODE
        lda [p2],y
        sta p1
        iny
        iny
        lda [p2],y
        sta p1+2
        ldy #GN_STATE
        lda [p2],y
        and #$FF00
        pha
        lda f:ex_cur
        sta p2
        lda f:ex_cur+2
        sta p2+2
        ply
        cpy #GM_CLOSE*256
        bne @stop
        ldx #C_EXC+4*EX_GENEXIT
        jsr ex_isa
        bcc @x
        lda #$0000              ; close() returns None
        sta f:ex_cur
        sta f:ex_cur+2
        lda vm_s0
        tcs
        lda #C_NONE
        sta r0
        stz r0+2
        jsl vm_push_r0_l
        jml vm_next_l
@stop:  ldx #C_EXC+4*EX_STOP     ; (or under it: #8.4)
        jsr ex_isa
        bcc @x
        jsl ex_hidden_l         ; (unwind.s)
        bcs @x
        lda #EXM_CAUSE
        sta f:ex_mkf
        ldx #ec_genstop & $FFFF
        jml ts_raise_fc_l
@x:     rts

; generator.throw(e): e (a class: called) raised where the generator
; stopped (gen_throw_in); for one not started or finished, here, the
; generator finished. (Only the one-argument form: the others are
; deprecated.)
gm_throw:
        jsl mt_one_l
        lda #1
        jsr fc_arg
        jsr ex_inst             ; (r0 = it)
        bcs @exc
        cmp #1                  ; (a class whose __init__ is its own: a
        bne @nexc               ; deviation, U15b)
        ldx #ec_ownclass & $FFFF
        jml ts_raise_fc_l
@nexc:  lda t0
        sta err_a
        lda t0+2
        sta err_a+2
        ldx #ec_throwtype & $FFFF
        jml ts_raise_fc_l
@exc:   lda #GM_NEXT
        jsr gm_thrown
        bcs @x
        jsl ts_clear_native_l   ; not running: raised here (the native
        lda vm_s0               ; work abandoned, the VM's stack)
        tcs
        jml ex_raise_l
@x:     rts

; generator.close(): GeneratorExit raised where it stopped; None, or what
; it returned (3.13). One not started or finished is finished: None.
gm_close:
        jsl mt_none_l
        lda #C_EXC+4*EX_GENEXIT
        sta t0
        stz t0+2
        jsr ex_inst
        lda #GM_CLOSE
        jsr gm_thrown
        bcs @x
        jsl ret_none_l
@x:     rts

; Resume the generator (argument 0) in mode A to be thrown r0 (vm_tail
; resumes it: gen_call), carry set; carry clear when it isn't suspended
; (not started: finished now; or finished). Running: ValueError.
; Entry A16 I16; exit A16 I16. A, Y, t0 clobbered.
gm_thrown:
        ora #GM_THROW
        sta f:gn_mode
        lda #0
        jsr fc_arg
        ldy #GN_FRAME+2
        lda [t0],y
        beq @no
        ldy #GN_STATE
        lda [t0],y
        bit #GS_RUNNING
        beq @idle
        ldx #ec_genrunning & $FFFF
        jml ts_raise_fc_l
@idle:  bit #GS_STARTED
        beq @fin
        lda t0                  ; (vm_done: vm_tail resumes it)
        sta f:tc_fn
        lda t0+2
        sta f:tc_fn+2
        sec
        rts
@fin:   lda #$0000              ; not started: its frame goes
        ldy #GN_FRAME
        sta [t0],y
        iny
        iny
        sta [t0],y
@no:    clc
        rts

