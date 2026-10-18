; =====================================================================
; The compiler: tokens to bytecode in one pass, with no syntax tree.
; Statements by recursive descent, expressions by precedence climbing.
;
; Bytecode goes to cp_code (bank 4) and constants to cp_consts until the
; unit ends; cp_finish then builds the heap code object. A `def` starts
; a nested unit right after its parent's code and constants and saves
; the parent's cu_* registers in cp_units.
;
; Scoping as CPython: in a function, a name stored to anywhere is a
; local. Name references in a function are emitted as LOAD_GLOBAL /
; STORE_GLOBAL and listed in cp_fixups; when the function ends, the ones
; naming a local become LOAD_FAST / STORE_FAST.
;
; Jump chains: a forward jump whose target is not yet known holds, in its
; operand, the operand offset of the previous jump to the same target
; ($FFFF ends the chain); cp_patch walks the chain.
; =====================================================================

; Binding powers of the infix operators.
BP_OR      = 1
BP_AND     = 2
BP_NOT     = 3              ; `not x`: x binds at BP_CMP and tighter
BP_CMP     = 4
BP_BOR     = 5              ; |
BP_BXOR    = 6              ; ^
BP_BAND    = 7              ; &
BP_SHIFT   = 8              ; << >>
BP_ADD     = 9
BP_MUL     = 10
BP_UNARY   = 11             ; - + ~
BP_POW     = 12             ; ** (right to left; its right side may be unary)

; Compile the zero-terminated source at p1: A = CU_MODULE for a program,
; CU_SINGLE for REPL input, in the module whose dict the caller put in
; cp_gd (T6a U2: an argument, never ambient; it is 0 again after).
; Returns p0 = the code object.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
cp_compile:
        tax
        lda f:cp_gd+2           ; (no module given: a defect, loudly)
        bne @mod
        ldx #ec_nomodule & $FFFF
        jml ts_raise_fc_l
@mod:   txa
        pha
        and #CU_PYDONE|CU_PYVAL
        sta f:cp_pyflag
        pla
        and #$FFFF-CU_PYDONE-CU_PYVAL
        sta cu_kind
        lda ts_flags            ; the capture is in bank 4 too (defs.s)
        and #TSF_CAPTURE
        beq @free
        ldx #ec_capcompile & $FFFF
        jml ts_raise_fc_l
@free:  lda #$0000              ; no comprehension names (an error may have
        sta f:cp_cmapn          ; left some), no line index yet
        jsr li_clear
        sta f:cp_cbase
        sta f:cp_cbind
        sta f:cp_kwtop
        jsr cp_kr_clear
        lda ts_flags
        ora #TSF_COMPILING
        sta ts_flags
        jsr lx_init
        stz cu_code0
        stz cu_code
        lda #CP_CODE_END        ; no line marks (cp_line)
        sta f:ln_top
        sta f:ln_base
        lda #$0000              ; no blocks (trys.s)
        sta f:fb_top
        sta f:fb_base
        lda #$FFFF              ; nothing scanned (trys.s cp_bound_now)
        sta f:cp_scan
        sta f:cp_doclv          ; (no module docstring)
        lda #cp_consts & $FFFF
        sta cu_k0
        stz cu_nk
        lda #cp_fixups & $FFFF
        sta cu_fix0
        sta cu_fix
        lda #cp_locals & $FFFF
        sta cu_loc0
        stz cu_nloc
        lda #cp_globs & $FFFF
        sta cu_glob0
        stz cu_nglob
        stz cu_nargs
        stz cu_depth
        stz cu_max
        stz cu_name
        lda #$0000
        sta f:cp_pntop
        sta f:ca_top
        sta f:cp_lvl
        sta f:cp_cflags         ; (the module's flags: none)
        lda #$FFFF
        sta cu_brk
        sta cu_cont
        lda #cp_units & $FFFF
        sta cp_us
        jsr cp_frame_begin      ; (an EXEC in a pause's frame: trys.s)
        jsr lx_next
        lda cu_kind             ; eval: one expression list, returned
        cmp #CU_EVAL
        bne @prog
@nl:    lda tk                  ; (blank lines around it)
        cmp #T_NEWLINE
        bne @ev
        jsr lx_next
        bra @nl
@ev:    jsr cp_line             ; (its line)
        lda f:cp_pyflag         ; a Pythia EVAL: repr(<expr>), inside the
        cmp #CU_PYDONE          ; window (an error in the repr is its
        bne @evx0               ; result too: mailbox #52; a steer's value:
        lda #C_BUILTIN+4*BI_REPR ; itself, CU_PYVAL)
        sta t0
        stz t0+2
        jsr cp_load_const
@evx0:  jsr cp_exprlist
        lda f:cp_pyflag
        cmp #CU_PYDONE
        bne @nl2
        lda #OP_CALL
        ldx #1
        jsr cp_emit_op8
        lda #-1
        jsr cp_stack
@nl2:   lda tk
        cmp #T_NEWLINE
        bne @evx
        jsr lx_next
        bra @nl2
@evx:   lda #T_EOF
        jsr cp_expect
        jsr cp_pydone
        lda #OP_RETURN
        jsr cp_emit
        lda #-1
        jsr cp_stack
        bra @fin
@prog:  cmp #CU_MODULE          ; a program's or a module's first
        bne @stmts              ; statement, a str alone: its __doc__ (T6a
        lda #$0000              ; U11; the REPL's is an echo, as CPython's)
        sta f:cp_doclv
        lda cu_code
        sta f:cp_docat
@stmts: lda tk
        cmp #T_EOF
        beq @end
        jsr cp_stmt
        bra @stmts
@end:   jsr cp_pydone
        jsr cp_return_none
@fin:   jsr cp_frame_end
        jsr cp_finish
        lda ts_flags
        and #$FFFF-TSF_COMPILING
        sta ts_flags
        lda #$0000              ; (the argument is used up)
        sta f:cp_gd
        sta f:cp_gd+2
        lda ts_flags            ; (the tests' switches, never on the ROM's
        and #TSF_PRELUDE+TSF_DRIVER ; own code, the prelude's and the
        bne @x                  ; driver's: never cached)
        lda ts_flags            ; TSF_ROUNDTRIP: saved and loaded back,
        and #TSF_ROUNDTRIP      ; which the program then runs (U10b)
        beq @nrt
        jsr cp_roundtrip
@nrt:   lda ts_flags            ; TSF_VERIFY: the verifier on what it made,
        and #TSF_VERIFY         ; every global site unfilled
        bne @vf
@x:     rts
@vf:    lda #1
        jsl tv_module_l
        bcs @bad
        rts
@bad:   ldx #ed_badbc & $FFFF
        jml ts_raise_fd_l
ed_badbc: .byte "SystemError: bad bytecode",0

; TSF_ROUNDTRIP (a test's, T7b U10b): the code p0 to a cache image
; (cache.s cc_save_l) and back (cc_load_l, which verifies it): p0 = the
; code loaded. A refusal is SystemError: cache round trip refused.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
cp_roundtrip:
        jsr fd_hold             ; (the compiled root, through the save)
        ldy #CO_GLOBALS         ; every loaded code's module: the root's
        lda [p0],y
        sta f:cc_glob_l
        iny
        iny
        lda [p0],y
        sta f:cc_glob_l+2
        lda #$0000              ; (no source in a round trip)
        sta f:cc_slen_l
        sta f:cc_scrc_l
        jsl cc_save_l
        bcs cp_rt_bad
cp_rt_saved:                    ; (a test's breakpoint: r0 the image)
        lda r0
        sta t0
        sta p0
        lda r0+2
        sta t0+2
        sta p0+2
        jsr fd_hold             ; (the image, through the load)
        jsl cc_load_l
        bcs cp_rt_bad
cp_rt_loaded:                   ; (a test's breakpoint: r0 the code loaded)
        jsr fd_drop
        jsr fd_drop
        lda r0                  ; the code loaded
        sta p0
        lda r0+2
        sta p0+2
        rts
cp_rt_bad:
        ldx #ed_rtbad & $FFFF
        jml ts_raise_fd_l
ed_rtbad: .byte "SystemError: cache round trip refused",0

; ---- statements -------------------------------------------------------

; One statement.
; Entry A16 I16; exit A16 I16.
cp_stmt:
        jsr cp_stack_check
        jsr cp_line
        lda tk
        cmp #T_KW+KW_IF
        bne @k1
        jmp cp_if
@k1:     cmp #T_KW+KW_WHILE
        bne @k2
        jmp cp_while
@k2:     cmp #T_KW+KW_DEF
        bne @kat
        jmp cp_def
@kat:   cmp #T_AT
        bne @kfor
        jmp cp_decorated
@kfor:  cmp #T_KW+KW_FOR
        bne @kcls
        jmp cp_for
@kcls:  cmp #T_KW+KW_CLASS
        bne @ktry
        jmp cp_class
        jmp cp_for
@ktry:  cmp #T_KW+KW_TRY
        bne @kwith
        jmp cp_try              ; (trys.s)
@kwith: cmp #T_KW+KW_WITH
        bne @k3
        jmp cp_with             ; (trys.s)
@k3:     cmp #T_INDENT
        bne @k4
        ldx #ec_indent & $FFFF
        jml ts_raise_fc_l
@k4:     cmp #T_NEWLINE
        bne cp_simple_line
        jmp lx_next

; Simple statements separated by ';', to the end of the line.
; Entry A16 I16; exit A16 I16.
cp_simple_line:
@l:     jsr cp_simple
        lda tk
        cmp #T_SEMI
        bne @end
        jsr lx_next
        lda tk
        cmp #T_NEWLINE
        bne @l
@end:   lda #T_NEWLINE
        jmp cp_expect

; The statements that have suites, for "expected an indented block after
; ... on line N" (cp_sk; cp_sl = the line).
CP_SK_IF   = 0
CP_SK_ELIF = 2
CP_SK_ELSE = 4
CP_SK_WHILE = 6
CP_SK_DEF  = 8
CP_SK_FOR  = 10
CP_SK_TRY  = 12
CP_SK_EXCEPT = 14
CP_SK_FINALLY = 16
CP_SK_CLASS = 18
CP_SK_WITH = 20

; Note the statement (A = CP_SK_*) whose suite comes next, on this line.
; Entry A16 I16; exit A16 I16.
cp_header:
        sta cp_sk
        lda lx_line
        sta cp_sl
        rts

; A ':' and then an indented block, or simple statements on the same line.
; Entry A16 I16; exit A16 I16.
cp_suite:
        lda tk
        cmp #T_COLON
        beq @colon
        ldx #ec_colon & $FFFF
        jml ts_raise_fc_l
@colon: jsr lx_next
        lda tk
        cmp #T_NEWLINE
        bne cp_simple_line
        jsr lx_next
        lda tk
        cmp #T_INDENT
        beq @block
        jsl ts_err_begin_l        ; IndentationError: expected an indented
        ldx #s_block & $FFFF    ; block after 'if' statement on line N
        jsl ts_puts_fd
        ldx cp_sk
        lda cp_sk_names,x
        tax
        jsl ts_puts_fd
        ldx #s_online & $FFFF
        jsl ts_puts_fd
        lda cp_sl
        jsl ts_putdec_l
        jml ts_err_end_l
@block: jsr lx_next
@l:     jsr cp_stmt
        lda tk
        cmp #T_DEDENT
        bne @l
        jmp lx_next

cp_sk_names:
        .word s_sk_if & $FFFF, s_sk_elif & $FFFF, s_sk_else & $FFFF
        .word s_sk_while & $FFFF, s_sk_def & $FFFF, s_sk_for & $FFFF
        .word s_sk_try & $FFFF, s_sk_except & $FFFF, s_sk_finally & $FFFF
        .word s_sk_class & $FFFF, s_sk_with & $FFFF
; The compiler's own messages, read from $FD by ts_raise_fd_l (T6a-0).
ed_yieldlist: .byte "SyntaxError: 'yield' inside list comprehension",0
ed_yieldset: .byte "SyntaxError: 'yield' inside set comprehension",0
ed_yielddict: .byte "SyntaxError: 'yield' inside dict comprehension",0
ed_yieldgen: .byte "SyntaxError: 'yield' inside generator expression",0
s_block: .byte "IndentationError: expected an indented block after ",0
s_sk_if: .byte "'if' statement",0
s_sk_elif: .byte "'elif' statement",0
s_sk_else: .byte "'else' statement",0
s_sk_while: .byte "'while' statement",0
s_sk_def: .byte "function definition",0
s_sk_for: .byte "'for' statement",0
s_sk_try: .byte "'try' statement",0
s_sk_except: .byte "'except' statement",0
s_sk_finally: .byte "'finally' statement",0
s_sk_class: .byte "class definition",0
s_sk_with: .byte "'with' statement",0
s_online: .byte " on line ",0

; One simple statement.
; Entry A16 I16; exit A16 I16.
cp_simple:
        jsr cp_line
        lda tk
        cmp #T_KW+KW_IMPORT     ; (T6a U6)
        bne @noimp
        jmp cp_import
@noimp: cmp #T_KW+KW_FROM
        bne @nofrom
        jmp cp_from
@nofrom:
        cmp #T_KW+KW_PASS
        bne @nopass
        jmp lx_next
@nopass:
        cmp #T_KW+KW_BREAK
        bne @nobreak
        lda cu_cont
        cmp #$FFFF
        beq @outside
        lda #EW_BRK             ; (through the blocks it leaves: trys.s)
        jsr cp_exit
        jmp lx_next
@outside:
        ldx #ec_break & $FFFF
        jml ts_raise_fc_l
@nobreak:
        cmp #T_KW+KW_CONTINUE
        bne @nocont
        lda cu_cont
        cmp #$FFFF
        bne @cont
        ldx #ec_continue & $FFFF
        jml ts_raise_fc_l
@cont:  lda #EW_CONT
        jsr cp_exit
        jmp lx_next
@nocont:
        cmp #T_KW+KW_GLOBAL
        bne @noglobal
        jmp cp_global
@noglobal:
        cmp #T_KW+KW_NONLOCAL
        bne @nonl
        jmp cp_nonlocal
@nonl:
        cmp #T_KW+KW_DEL
        bne @nodel
        jmp cp_del
@nodel:
        cmp #T_KW+KW_RAISE
        bne @noraise
        jmp cp_raise            ; (trys.s)
@noraise:
        cmp #T_KW+KW_ASSERT
        bne @noassert
        jmp cp_assert
@noassert:
        cmp #T_KW+KW_RETURN
        beq @return
        jmp cp_exprstmt
@return:
        lda cu_kind
        cmp #CU_FUNC
        beq @ret
        ldx #ec_return & $FFFF
        jml ts_raise_fc_l
@ret:   jsr lx_next
        jsr cp_at_end
        bcc @value
        jsr cp_none_load
        bra @exit
@value: jsr cp_exprlist
@exit:  lda #EW_RET             ; (through the blocks it leaves: trys.s)
        jsr cp_exit
        lda #-1
        jmp cp_stack

; global NAME, NAME...: in a function, stores to them stay global.
; Entry A16 I16, tk = global; exit A16 I16.
cp_global:
        jsr lx_next
        lda tk
        cmp #T_NAME
        beq @name
        jmp cp_syntax
@name:  lda tk_val              ; (nonlocal too: CPython refuses)
        ora #$8000
        jsr cp_is_global
        bcc @ok
        and #$3FFF
        sta err_name
        ldx #ec_nonlocal_global & $FFFF
        jml ts_raise_fc_l
@ok:    lda cu_nglob
        asl a
        clc
        adc cu_glob0
        tax
        cpx #CP_GLOBS_END
        bcc @room
        jmp cp_toolong
@room:  lda tk_val
        sta f:cp_globs & $FF0000,x
        inc cu_nglob
        jsr lx_next
        lda tk
        cmp #T_COMMA
        beq cp_global
        rts

; Carry set when name A was declared global in this unit.
; Entry A16 I16; exit A16 I16. A preserved, X, Y clobbered.
cp_is_global:
        ldx cu_glob0
        ldy #$0000
@l:     cpy cu_nglob
        beq @no
        cmp f:cp_globs & $FF0000,x
        beq @yes
        inx
        inx
        iny
        bra @l
@yes:   sec
        rts
@no:    clc
        rts

; Carry set when the token ends a simple statement.
; Entry A16 I16; exit A16 I16. A clobbered.
cp_at_end:
        lda tk
        cmp #T_NEWLINE
        beq @yes
        cmp #T_SEMI
        beq @yes
        cmp #T_EOF
        beq @yes
        clc
        rts
@yes:   sec
        rts

; An expression statement, assignment (a = b, c = expr) or augmented
; assignment (a += expr, x[i] += expr). The statement is scanned first
; for '=' at the top level; then the value is compiled, and each target
; after it, read again from where it starts (lx_mark / lx_seek), left
; to right, as CPython stores them.
; Entry A16 I16; exit A16 I16.
cp_exprstmt:
        jsr lx_mark             ; 1-5,s: the statement's start
        pha
        phx
        phy
        jsr cp_scan_assign
        cmp #1
        beq @assign
        pha
        lda 3,s                 ; back to the start
        tay
        lda 5,s
        tax
        lda 7,s
        jsr lx_seek
        pla
        beq @expr
        jmp @aug
@expr:  ply
        plx
        pla
        lda cu_code
        pha
        jsr cp_exprlist
        pla
        jsr cp_isdoc            ; (a def's or class's docstring?)
        bcc @nd
        rts
@nd:    lda #OP_POP_TOP
        ldx cu_kind
        cpx #CU_SINGLE
        bne @pop
        lda #OP_PRINT_EXPR
@pop:   jsr cp_emit
        lda #-1
        jmp cp_stack
@assign:
        lda f:cp_nmark          ; the value: after the last '='
        sec
        sbc #6
        jsr cp_seek_mark
        jsr cp_exprlist
        jsr lx_mark             ; 1-5,s: the end, to come back to
        pha                     ; 7-11,s: the start
        phx
        phy
        lda #$0000
        pha                     ; 1,s: the next target's mark (bytes)
@tgt:   lda 1,s                 ; not the last target: keep the value
        clc
        adc #6
        cmp f:cp_nmark
        beq @last
        lda #OP_DUP_TOP
        jsr cp_emit
        lda #1
        jsr cp_stack
@last:  lda 1,s
        bne @mark
        lda 9,s                 ; the first target is at the start
        tay
        lda 11,s
        tax
        lda 13,s
        jsr lx_seek
        bra @store
@mark:  sec
        sbc #6
        jsr cp_seek_mark
@store: lda #T_ASSIGN
        ldx #$0000
        jsr cp_target_list
        lda tk
        cmp #T_ASSIGN
        bne @syntax
        lda 1,s
        clc
        adc #6
        sta 1,s
        cmp f:cp_nmark
        bne @tgt
        pla
        ply                     ; on from the end
        plx
        pla
        jsr lx_seek
        ply
        plx
        pla
        rts
@syntax:
        jmp cp_syntax_assign
@aug:   ply                     ; x op= v: x is a name or a subscript
        plx
        pla
        lda tk
        cmp #T_NAME
        bne @syntax
        jsr cp_target_expr      ; A: 1 a name (loaded), 2 a subscript,
        cmp #2                  ; 3 an attribute
        beq @augsub
        cmp #3
        bne @augname
        lda #OP_DUP_TOP         ; [x] -> [x x] -> [x v] -> [x r] -> [r x]
        jsr cp_emit
        lda #1
        jsr cp_stack
        lda cp_n
        pha
        tax
        lda #OP_LOAD_ATTR
        jsr cp_emit_op16
        jsr cp_aug_value
        lda #OP_ROT_TWO
        jsr cp_emit
        plx
        lda #OP_STORE_ATTR
        jsr cp_emit_op16
        lda #-2
        jmp cp_stack
@augname:
        lda cp_bare
        pha                     ; the name
        jsr cp_aug_value
        pla
        jmp cp_store_name
@augsub:                        ; [x i] -> [x i x i] -> [x i v] -> ... -> [r x i]
        lda #OP_DUP_TOP_TWO
        jsr cp_emit
        lda #2
        jsr cp_stack
        lda #OP_SUBSCR
        jsr cp_emit
        lda #-1
        jsr cp_stack
        jsr cp_aug_value
        lda #OP_ROT_THREE
        jsr cp_emit
        lda #OP_STORE_SUBSCR
        jsr cp_emit
        lda #-3
        jmp cp_stack

; The augmented operator at tk, the value after it, and BINARY with that
; operation, in place (a list's += extends it).
; Entry A16 I16; exit A16 I16.
cp_aug_value:
        jsr cp_is_aug
        bcs @op
        jmp cp_syntax
@op:    pha
        jsr lx_next
        jsr cp_exprlist
        pla
        jmp cp_emit_binary

; Go back to cp_marks + A (lx_seek).
; Entry A16 I16; exit A16 I16. A, X, Y, p1, p2 clobbered.
cp_seek_mark:
        tax
        lda f:cp_marks+4,x
        tay
        lda f:cp_marks+2,x
        pha
        lda f:cp_marks,x
        plx
        jmp lx_seek

; Scan the simple statement starting at tk for '=' outside brackets,
; noting where each target after one starts (cp_marks, cp_nmark). A = 1
; when there is one (an assignment), 2 for an augmented operator first
; (x += ...), 0 for neither. The lexer is left at the statement's end.
; Entry A16 I16; exit A16 I16. A, X, Y, p1, p2 clobbered.
cp_scan_assign:
        lda #$0000
        sta f:cp_nmark
        jsr li_begin            ; (the line index, as it goes)
@l:     jsr li_note
        lda tk
        cmp #T_NEWLINE
        beq @end
        cmp #T_SEMI
        beq @end
        cmp #T_EOF
        beq @end
        lda f:lx_tokp
        bne @next               ; inside brackets
        lda tk
        cmp #T_KW+KW_LAMBDA     ; a lambda's parameters (k=v: not '=')
        bne @nlam
        jsr cp_lamskip
        bra @l
@nlam:  cmp #T_ASSIGN
        beq @eq
        jsr cp_is_aug
        bcc @next
        lda f:cp_nmark          ; augmented, unless after an '='
        bne @next
        jsr li_end
        lda #2
        rts
@next:  jsr lx_next
        bra @l
@eq:    jsr lx_next
        lda f:cp_nmark
        cmp #CP_MARKS_END-cp_marks
        bcc @room
        ldx #ec_targets & $FFFF
        jml ts_raise_fc_l
@room:  jsr lx_mark
        phx
        pha
        lda f:cp_nmark
        tax
        pla
        sta f:cp_marks,x
        pla
        sta f:cp_marks+2,x
        tya
        sta f:cp_marks+4,x
        txa
        clc
        adc #6
        sta f:cp_nmark
        bra @l
@end:   jsr li_end
        lda f:cp_nmark
        beq @x
        lda #1
@x:     rts

; In cp_scan_assign, at a lambda at the top level: on to the ':' after
; its parameters (each token noted in the line index), or the line's end.
; Entry A16 I16; exit A16 I16. A, X, Y, p1, p2 clobbered.
cp_lamskip:
@l:     jsr lx_next
        lda tk
        cmp #T_NEWLINE
        beq @x
        cmp #T_EOF
        beq @x
        cmp #T_COLON
        bne @n
        lda f:lx_tokp
        beq @x
@n:     jsr li_note
        bra @l
@x:     rts

; Store the value on top of the stack to a target list ending at token A
; (at the current bracket depth): one target, or several separated by
; commas, which unpack it (UNPACK_SEQUENCE). X = 1: unpack even one ([a]).
; Entry A16 I16; exit A16 I16, tk = the token after the targets.
cp_target_list:
        phx
        jsr cp_has_comma        ; cp_n = how many
        plx
        bcs @many
        txa
        bne @many
        jmp cp_target
@many:  lda cp_star
        beq @seq
        dec a                   ; a, *b, c: UNPACK_EX before | after << 8
        cmp #256
        bcs @big
        sta cp_t
        lda cp_n
        sec
        sbc cp_t
        dec a
        cmp #256
        bcs @big
        xba
        ora cp_t
        tax
        lda #OP_UNPACK_EX
        bra @emit
@big:   jmp cp_syntax
@seq:   lda #OP_UNPACK_SEQUENCE
        ldx cp_n
@emit:  jsr cp_emit_op16
        lda cp_n                ; [x] -> n items
        dec a
        jsr cp_stack
@l:     jsr cp_at_target_end
        bcs @x
        lda tk
        cmp #T_STAR
        bne @one
        jsr lx_next             ; (the starred one: its list)
@one:   jsr cp_target
        lda tk
        cmp #T_COMMA
        bne @x
        jsr lx_next
        bra @l
@x:     rts

; Carry set when tk ends a target list.
; Entry A16 I16; exit A16 I16. A clobbered.
cp_at_target_end:
        lda tk
        cmp #T_ASSIGN
        beq @yes
        cmp #T_KW+KW_IN
        beq @yes
        cmp #T_RPAR
        beq @yes
        cmp #T_RBRACK
        beq @yes
        cmp #T_RBRACE
        beq @yes
        cmp #T_COLON
        beq @yes
        jmp cp_at_end
@yes:   sec
        rts

; Carry set when a ',' comes before the end of the target list at tk
; (cp_at_target_end, at the same bracket depth); cp_n = how many targets
; it has (the commas, and one more unless it ends with one), cp_star the
; starred one's index + 1 (0: none; SyntaxError for two). Reads ahead,
; then goes back.
; Entry A16 I16; exit A16 I16. A, X, Y, p1, p2 clobbered.
cp_has_comma:
        jsr lx_mark
        pha
        phx
        phy
        lda f:lx_tokp
        pha                     ; 3,s: the depth
        lda #$0001
        pha                     ; 1,s: commas * 2, + 1 just after one
        stz cp_star
@l:     lda f:lx_tokp
        cmp 3,s
        bne @next               ; deeper
        jsr cp_at_target_end
        bcs @end
        lda tk
        cmp #T_COMMA
        beq @comma
        cmp #T_STAR             ; *name starting an item: the starred one
        bne @item
        lda 1,s
        lsr a
        bcc @item
        ldx cp_star
        bne @two
        inc a                   ; (its index + 1)
        sta cp_star
@item:  lda 1,s
        and #$FFFE
        bra @set
@two:   ldx #ec_star2 & $FFFF
        jml ts_raise_fc_l
@comma: lda 1,s
        ora #$0001
        inc a
        inc a
@set:   sta 1,s
@next:  lda tk
        cmp #T_EOF
        beq @end
        jsr lx_next
        bra @l
@end:   pla
        lsr a                   ; the commas; carry: ends with one
        sta cp_t
        lda #$0000
        rol a
        eor #$0001
        clc
        adc cp_t
        sta cp_n
        pla
        ply
        plx
        pla
        jsr lx_seek
        lda cp_t
        cmp #1                  ; carry set when there was a comma
        rts

; Store the value on top of the stack to one target at tk: a name, a
; subscript, or a bracketed target list; move past it.
; Entry A16 I16; exit A16 I16.
cp_target:
        jsr cp_primary          ; ([...]).x, (...)[i]: an expression
        bcs @one
        lda tk
        cmp #T_LPAR
        bne @nlpar
        jsr lx_next             ; (a, b): unpack when there is a comma
        lda #T_RPAR
        ldx #$0000
        bra @list
@nlpar: cmp #T_LBRACK
        bne @one
        jsr lx_next             ; [a, b]: always unpack
        lda #T_RBRACK
        ldx #$0001
@list:  pha
        jsr cp_target_list
        pla
        jmp cp_expect
@one:   jsr cp_target_expr
        cmp #2
        beq @sub
        cmp #3
        beq @attr
        jsr cp_retract          ; a name: its load becomes a store
        jmp cp_store_name
@sub:   lda #OP_STORE_SUBSCR    ; [v x i] -> []
        jsr cp_emit
        lda #-3
        jmp cp_stack
@attr:  ldx cp_n                ; [v x] -> [], x.name = v
        lda #OP_STORE_ATTR
        jsr cp_emit_op16
        lda #-2
        jmp cp_stack

; Compile the target expression at tk (a name, with any calls and
; subscripts after it): A = 1 when it was a bare name (loaded; cp_bare,
; cp_retract), 2 when it ended in a subscript (its SUBSCR taken back:
; [x i] on the stack). Anything else cannot be assigned to.
; Entry A16 I16, tk = a name; exit A16 I16.
cp_target_expr:
        lda #$FFFF
        sta cp_bare
        sta f:cp_subat
        sta f:cp_attrat
        lda cu_code
        sta cp_t
        jsr cp_prefix
        jsr cp_isbare
        bcc @nbare
        lda #1
        rts
@nbare: lda cu_code             ; ended in SUBSCR?
        dec a
        cmp f:cp_subat
        bne @nsub
        sta cu_code
        lda #1                  ; [x[i]] -> [x i]
        jsr cp_stack
        lda #2
        rts
@nsub:  dec a                   ; ended in LOAD_ATTR? [x.name] -> [x]
        dec a
        cmp f:cp_attrat
        bne cp_syntax_assign
        sta cu_code
        tax                     ; (cp_n = the name)
        lda f:cp_code+1,x
        sta cp_n
        lda #3
        rts

; Carry set when tk opens a bracket whose group is followed by '.' or
; '[': a target such as ([1]).x or [a][0] is an expression, not a list
; of targets. Reads ahead, then goes back.
; Entry A16 I16; exit A16 I16. A, X, Y, p1, p2 clobbered.
cp_primary:
        lda tk
        cmp #T_LPAR
        beq @br
        cmp #T_LBRACK
        beq @br
        clc
        rts
@br:    jsr lx_mark
        pha
        phx
        phy
        lda f:lx_tokp           ; its closing bracket: the next back at
        inc a                   ; this depth
        pha
@l:     jsr lx_next
        lda tk
        cmp #T_EOF
        beq @no
        cmp #T_RPAR
        beq @cl
        cmp #T_RBRACK
        beq @cl
        cmp #T_RBRACE
        bne @l
@cl:    lda f:lx_tokp
        cmp 1,s
        bne @l
        jsr lx_next             ; and after it?
        lda tk
        cmp #T_DOT
        beq @yes
        cmp #T_LBRACK
        beq @yes
@no:    stz cp_n
        bra @back
@yes:   lda #1
        sta cp_n
@back:  pla
        ply
        plx
        pla
        jsr lx_seek
        lda cp_n
        cmp #1
        rts

; SyntaxError: cannot assign to expression.
cp_syntax_assign:
        ldx #ec_assign & $FFFF
        jml ts_raise_fc_l

; del TARGET, ...: names, subscripts, bracketed lists of them.
; Entry A16 I16, tk = del; exit A16 I16.
cp_del:
        jsr lx_next
@l:     jsr cp_del_target
        lda tk
        cmp #T_COMMA
        bne @x
        jsr lx_next
        jsr cp_at_end
        bcc @l
@x:     rts

; One del target at tk; move past it.
; Entry A16 I16; exit A16 I16.
cp_del_target:
        jsr cp_primary
        bcs @one1
        lda tk
        ldx #T_RPAR
        cmp #T_LPAR
        beq @list
        ldx #T_RBRACK
        cmp #T_LBRACK
        bne @one
@list:  phx
        jsr lx_next
@items: lda tk
        cmp 1,s
        beq @close
        jsr cp_del_target
        lda tk
        cmp #T_COMMA
        bne @close
        jsr lx_next
        bra @items
@close: pla
        jmp cp_expect
@one:   cmp #T_NAME
        bne @bad
@one1:  jsr cp_target_expr
        cmp #2
        beq @sub
        cmp #3
        beq @attr
        jsr cp_retract
        jmp cp_del_name
@sub:   lda #OP_DELETE_SUBSCR   ; [x i] -> []
        jsr cp_emit
        lda #-2
        jmp cp_stack
@attr:  ldx cp_n                ; [x] -> [], del x.name
        lda #OP_DELETE_ATTR
        jsr cp_emit_op16
        lda #-1
        jmp cp_stack
@bad:   jmp cp_syntax

; Carry set when the expression just compiled, which began at cp_t, was a
; bare name (cp_bare).
; Entry A16 I16; exit A16 I16. A clobbered.
cp_isbare:
        lda cp_bare
        cmp #$FFFF
        beq @no
        lda cp_bare_at
        cmp cp_t
        bne @no
        lda cp_bare_end
        cmp cu_code
        bne @no
        sec
        rts
@no:    clc
        rts

; Take back the load of the bare name just compiled (it is being
; assigned to). A = its name index; SyntaxError if it was not one.
; Entry A16 I16; exit A16 I16. X clobbered.
cp_retract:
        jsr cp_isbare
        bcs @ok
        ldx #ec_assign & $FFFF
        jml ts_raise_fc_l
@ok:    lda cp_bare_at
        sta cu_code
        dec cu_depth
        lda cu_fix              ; and its fixup, if it has one
        cmp cu_fix0
        beq @x
        sec
        sbc #4
        tax
        lda f:cp_fixups & $FF0000,x
        cmp cp_bare_at
        bne @x
        stx cu_fix
@x:     lda cp_bare
        rts

; if / elif / else.
; Entry A16 I16, tk = if; exit A16 I16.
cp_if:
        lda #$FFFF
        pha                     ; 1,s: the chain of jumps to the end
        lda #CP_SK_IF
        jsr cp_header
@cond:  jsr lx_next
        lda #0
        jsr cp_expr
        lda #OP_POP_JUMP_IF_FALSE
        ldx #$FFFF
        jsr cp_emit_op16
        pha                     ; 1,s: this condition's jump
        lda #-1
        jsr cp_stack
        jsr cp_suite
        lda tk
        cmp #T_KW+KW_ELIF
        beq @more
        cmp #T_KW+KW_ELSE
        beq @more
        pla
        jsr cp_patch_here
        pla
        jmp cp_patch_here
@more:  lda 3,s                 ; the body just compiled jumps to the end
        tax
        lda #OP_JUMP
        jsr cp_emit_op16
        sta 3,s
        pla
        jsr cp_patch_here       ; the condition's jump comes here
        lda tk
        cmp #T_KW+KW_ELIF
        bne @else
        lda #CP_SK_ELIF
        jsr cp_header
        jsr cp_line
        bra @cond
@else:  lda #CP_SK_ELSE
        jsr cp_header
        jsr lx_next
        jsr cp_suite
        pla
        jmp cp_patch_here

; while / else, with break and continue.
; Entry A16 I16, tk = while; exit A16 I16.
cp_while:
        lda cu_brk
        pha
        lda cu_cont
        pha
        lda cu_code
        sta cu_cont
        lda #$FFFF
        sta cu_brk
        lda #CP_SK_WHILE
        jsr cp_header
        jsr lx_next
        lda #0
        jsr cp_expr
        lda #OP_POP_JUMP_IF_FALSE
        ldx #$FFFF
        jsr cp_emit_op16
        pha                     ; the exit jump
        lda #-1
        jsr cp_stack
        lda #FBK_WHILE          ; (a block: trys.s)
        jsr cp_fb_push
        jsr cp_suite
        jsr cp_fb_pop
        lda cu_cont
        jsr cp_jump_back
        pla
        jsr cp_patch_here       ; the condition fails: here
        lda cu_brk
        tax
        pla                     ; the enclosing loop again (else runs in it)
        sta cu_cont
        pla
        sta cu_brk
        phx                     ; this loop's breaks
        lda tk
        cmp #T_KW+KW_ELSE
        bne @done
        lda #CP_SK_ELSE
        jsr cp_header
        jsr lx_next
        jsr cp_suite
@done:  pla
        jmp cp_patch_here

; for TARGET in ITERABLE: suite [else: suite], with break and continue.
; The target is stored to at each step, so its code comes after the
; iterable's: it is read again (lx_mark / lx_seek) once that is compiled.
;       <iterable> GET_ITER
;   L:  FOR_ITER E          (done: pops the iterator, goes to E)
;       <store target> <suite> JUMP L
;   E:  <else suite> [JUMP X
;   B:  POP_TOP]            (break comes here: the iterator is still there)
;   X:
; Entry A16 I16, tk = for; exit A16 I16.
cp_for:
        lda #CP_SK_FOR
        jsr cp_header
        jsr lx_next
        jsr lx_mark             ; 13-17,s (below): the target, for later
        pha
        phx
        phy
        lda #T_KW+KW_IN
        jsr lx_skip
        bcs @in
        jmp cp_syntax
@in:    jsr lx_next
        jsr cp_exprlist         ; the iterable
        lda #OP_GET_ITER
        jsr cp_emit
        lda cu_brk
        pha                     ; 11,s
        lda cu_cont
        pha                     ; 9,s
        lda cu_code
        sta cu_cont             ; continue: the next step
        lda #$FFFF
        sta cu_brk
        lda #OP_FOR_ITER
        ldx #$FFFF
        jsr cp_emit_op16
        pha                     ; 7,s: the jump for when it is done
        lda #1                  ; the value
        jsr cp_stack
        jsr lx_mark             ; 1-5,s: after the iterable (the ':')
        pha
        phx
        phy
        lda 13,s                ; store to the target
        tay
        lda 15,s
        tax
        lda 17,s
        jsr lx_seek
        lda #T_KW+KW_IN
        ldx #$0000
        jsr cp_target_list
        lda tk
        cmp #T_KW+KW_IN
        beq @back
        jmp cp_syntax
@back:  ply                     ; and on from the ':'
        plx
        pla
        jsr lx_seek
        lda #FBK_FOR            ; (a block: trys.s)
        jsr cp_fb_push
        jsr cp_suite
        jsr cp_fb_pop
        lda cu_cont
        jsr cp_jump_back
        pla
        jsr cp_patch_here       ; done: here, without the iterator
        lda #-1
        jsr cp_stack
        lda cu_brk
        tax
        pla                     ; the enclosing loop again (else runs in it)
        sta cu_cont
        pla
        sta cu_brk
        phx                     ; this loop's breaks
        lda tk
        cmp #T_KW+KW_ELSE
        bne @noelse
        lda #CP_SK_ELSE
        jsr cp_header
        jsr lx_next
        jsr cp_suite
@noelse:
        pla
        cmp #$FFFF
        beq @x
        pha
        lda #OP_JUMP            ; over the breaks' landing
        ldx #$FFFF
        jsr cp_emit_op16
        tax
        pla
        phx
        jsr cp_patch_here       ; the breaks: drop the iterator
        lda #OP_POP_TOP
        jsr cp_emit
        pla
        jsr cp_patch_here
@x:     pla                     ; the target's place
        pla
        pla
        rts

; def NAME(PARAMS): suite
; The defaults are evaluated here, in the enclosing unit (cp_params),
; before the function's own unit starts: MAKE_FUNCTION takes them.
; Entry A16 I16, tk = def; exit A16 I16.
cp_def:
        jsr cp_def_fn
        jmp cp_store_name

; class NAME [(BASES)]: SUITE, as CPython's __build_class__ (T4 U2): the
; bases first, then the body, a function of its namespace (CU_CLASS,
; local 0) that returns it, then <mkclass>(name, bases, namespace, the
; body's code), whose __qualname__ comes from that code's.
;   LOAD <mkclass>  LOAD_CONST 'NAME'  BASES.. BUILD_TUPLE n
;   MAKE_FUNCTION body  BUILD_MAP 0  CALL 1  LOAD_CONST body  CALL 4
; Entry A16 I16, tk = class; exit A16 I16.
cp_class:
        jsr cp_class_fn
        jmp cp_store_name
; ...the class left on the stack; A = its name.
cp_class_fn:
        lda #CP_SK_CLASS
        jsr cp_header
        jsr lx_next
        lda tk
        cmp #T_NAME
        beq @name
        jmp cp_syntax
@name:  lda tk_val
        pha                     ; 3,s: the class's name
        jsr lx_next
        lda #KW_N+BI_MKCLASS
        jsr cp_load_name
        lda 1,s
        jsl nm_str_l
        lda r0
        sta t0
        lda r0+2
        sta t0+2
        jsr cp_load_const
        lda #0
        pha                     ; 1,s: the bases
        lda tk
        cmp #T_LPAR
        bne @bend
        jsr lx_next
@base:  lda tk
        cmp #T_RPAR
        beq @bclose
        lda #0
        jsr cp_expr
        lda 1,s
        inc a
        sta 1,s
        lda tk
        cmp #T_COMMA
        bne @bclose
        jsr lx_next
        bra @base
@bclose:
        lda #T_RPAR
        jsr cp_expect
@bend:  lda 1,s
        tax
        lda #OP_BUILD_TUPLE
        jsr cp_emit_op16
        lda #1
        sec
        sbc 1,s
        jsr cp_stack
        pla
        lda f:cp_posonly
        pha                     ; (its unit has none)
        jsr cp_unit_push
        lda #CU_CLASS
        sta cu_kind
        lda 3,s
        sta cu_name
        lda f:cn_first          ; local 0: its namespace, the argument
        clc
        adc #CN_NS
        jsr cp_add_local
        lda #1
        sta cu_nargs
        lda #$0000
        sta f:cp_posonly
        lda f:nm_xname          ; __module__ = __name__ (the module's, a
        jsr cp_load_name        ; global, as CPython's class body reads it:
        lda f:cn_first          ; T6a U6b, #26)
        clc
        adc #CN_MODULE
        jsr cp_store_name
        jsr cp_docstart
        jsr cp_suite
        jsr cp_class_cell       ; (its __class__ cell, when a method wants it)
        lda #OP_LOAD_FAST       ; the namespace, returned
        ldx #0
        jsr cp_emit_op16
        lda #1
        jsr cp_stack
        lda #OP_RETURN
        jsr cp_emit
        lda #-1
        jsr cp_stack
        lda f:cp_pntop
        tax
        lda #0
        jsr cp_make_function
        pla
        sta f:cp_posonly
        ldx cu_code             ; the body's code: MAKE_FUNCTION's constant
        dex
        dex
        lda f:cp_code & $FF0000,x
        and #MF_INDEX
        pha
        lda #OP_BUILD_MAP
        ldx #0
        jsr cp_emit_op16
        lda #1
        jsr cp_stack
        lda #OP_CALL
        ldx #1
        jsr cp_emit_op8
        lda #-1
        jsr cp_stack
        plx
        lda #OP_LOAD_CONST
        jsr cp_emit_op16
        lda #1
        jsr cp_stack
        lda #OP_CALL
        ldx #4
        jsr cp_emit_op8
        lda #-4
        jsr cp_stack
        pla
        rts

; @EXPR NEWLINE ... then a def: the decorators' values first, top to
; bottom, then the function, then each applied to it, the last first,
; and the name bound once, as CPython does.
; Entry A16 I16, tk = '@'; exit A16 I16.
cp_decorated:
        lda #0
        pha                     ; 1,s: how many
@one:   jsr lx_next             ; (past '@')
        lda #0
        jsr cp_expr
        lda #T_NEWLINE
        jsr cp_expect
        lda 1,s
        inc a
        sta 1,s
        lda tk
        cmp #T_AT
        beq @one
        cmp #T_KW+KW_DEF
        beq @def
        cmp #T_KW+KW_CLASS      ; (a class too: T4 U6)
        beq @cls
        jmp cp_syntax
@cls:   jsr cp_class_fn
        bra @dec
@def:   jsr cp_def_fn
@dec:
        plx                     ; the count
        pha                     ; 1,s: the name
@call:  phx
        lda #OP_CALL
        ldx #1
        jsr cp_emit_op8
        lda #-1
        jsr cp_stack
        plx
        dex
        bne @call
        pla
        jmp cp_store_name

; def NAME(PARAMS): SUITE, its function left on the stack.
; Entry A16 I16, tk = def; exit A16 I16, A = the name.
cp_def_fn:
        lda #CP_SK_DEF
        jsr cp_header
        jsr lx_next
        lda tk
        cmp #T_NAME
        beq @name
        jmp cp_syntax
@name:  lda tk_val
        pha                     ; 5,s: the function's name
        jsr lx_next
        lda #T_LPAR
        jsr cp_expect
        lda #T_RPAR
        jsr cp_params
        phx                     ; 3,s: its parameters' names
        pha                     ; 1,s: MAKE_FUNCTION's MF_*
        jsr cp_unit_push
        lda 5,s
        sta cu_name
        lda 3,s
        jsr cp_param_locals
        lda f:cp_posonly
        pha                     ; (nested units have their own)
        lda #T_RPAR
        jsr cp_expect
        jsr cp_docstart         ; (its docstring would start here)
        jsr cp_suite
        jsr cp_return_none
        pla
        sta f:cp_posonly
        pla
        plx
        jsr cp_make_function
        pla
        rts

; lambda PARAMS: EXPR, a function of one expression named <lambda>.
; Entry A16 I16, tk = lambda; exit A16 I16.
cp_lambda:
        jsr lx_next
        lda #T_COLON
        jsr cp_params
        phx                     ; 3,s: its parameters' names
        pha                     ; 1,s: MAKE_FUNCTION's MF_*
        jsr cp_unit_push
        lda f:nm_lambda
        sta cu_name
        lda 3,s
        jsr cp_param_locals
        lda f:cp_posonly
        pha                     ; (nested units have their own)
        lda #T_COLON
        jsr cp_expect
        lda #0
        jsr cp_expr
        lda #OP_RETURN
        jsr cp_emit
        lda #-1
        jsr cp_stack
        pla
        sta f:cp_posonly
        pla
        plx
        jmp cp_make_function

; End the function's unit (its parameters' names from X go: cp_pnames)
; and make the function: MAKE_FUNCTION with A = MF_*, taking the
; defaults cp_params left on the enclosing unit's stack.
; Entry A16 I16; exit A16 I16.
cp_make_function:
        pha
        txa
        sta f:cp_pntop
        jsr cp_finish           ; p0 = the code object
        lda f:cp_lvl            ; its docstring (cp_isdoc), a constant of
        asl a                   ; its code, for __doc__ (#16.4): kept on
        tax                     ; the native stack meanwhile (0: none)
        lda f:cp_docix,x
        beq @nd0
        dec a
        asl a
        asl a
        adc #CO_CONSTS
        tay
        lda [p0],y
        tax
        iny
        iny
        lda [p0],y
        bra @d0
@nd0:   tax
@d0:    pha                     ; 5,s: the docstring (0: none)
        phx
        lda 5,s                 ; 1,s: the MF_* again
        pha
        jsr cp_unit_pop
        lda p0
        sta t0
        lda p0+2
        sta t0+2
        jsr cp_add_const
        pha
        jsr cp_freeup           ; its free names, here (closures.s)
        pla
        ora 1,s
        tax
        lda #OP_MAKE_FUNCTION
        jsr cp_emit_op16
        lda #1                  ; the defaults' tuples become the function
        jsr cp_stack
        pla
        bit #MF_DEFAULTS
        beq @nd
        pha
        lda #-1
        jsr cp_stack
        pla
@nd:    bit #MF_KWDEFAULTS
        beq @doc
        lda #-1
        jsr cp_stack
@doc:   pla                     ; f.__doc__ = its docstring:
        sta t0                  ;   DUP_TOP LOAD_CONST doc ROT_TWO
        pla                     ;   STORE_ATTR __doc__
        sta t0+2
        pla                     ; (the first MF_*)
        lda t0+2
        beq @x
        lda #OP_DUP_TOP
        jsr cp_emit
        lda #1
        jsr cp_stack
        jsr cp_load_const
        lda #OP_ROT_TWO
        jsr cp_emit
        lda f:cn_first
        clc
        adc #CN_DOC
        tax
        lda #OP_STORE_ATTR
        jsr cp_emit_op16
        lda #-2
        jsr cp_stack
@x:     rts

; A function in a class that names super gets the class's __class__ cell,
; as CPython's: a reference to __class__ that never runs (JUMP over it),
; so the closure machinery makes it a free name (closures.s).
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
cp_super_cell:
        lda cu_kind
        cmp #CU_FUNC
        bne @x
        ldx #cp_units & $FFFF   ; a class around it?
@l:     cpx cp_us
        bcs @x
        lda f:(cp_units & $FF0000)+cu_kind-cu_first,x
        cmp #CU_CLASS
        beq @in
        txa
        clc
        adc #cu_size
        tax
        bra @l
@in:    lda #OP_JUMP            ; JUMP L; LOAD __class__; POP_TOP; L:
        ldx #$FFFF
        jsr cp_emit_op16
        pha
        lda f:cn_first
        clc
        adc #CN_CLASS
        jsr cp_load_name
        lda #OP_POP_TOP
        jsr cp_emit
        lda #-1
        jsr cp_stack
        pla
        jmp cp_patch_here
@x:     rts

; At a class body's end: when a function in it took __class__ (a free
; name it passed up), the class gets a hidden local __class__, a cell
; (closures.s), and stores the cell itself in its namespace as
; __classcell__, for <mkclass> to fill (classes.s).
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
cp_class_cell:
        lda f:cn_first
        clc
        adc #CN_CLASS
        sta cp_t
        ldx cu_fix0
@l:     cpx cu_fix
        bcs @x
        lda f:cp_fixups & $FF0000,x
        cmp #$C000
        bcc @n
        lda f:(cp_fixups & $FF0000)+2,x
        and #$3FFF
        cmp cp_t
        beq @take
@n:     inx
        inx
        inx
        inx
        bra @l
@take:  lda cp_t
        jsr cp_add_local
        lda cu_nloc
        dec a
        tax
        lda #OP_LOAD_FAST       ; (the cell itself: never a fixup)
        jsr cp_emit_op16
        lda #1
        jsr cp_stack
        lda f:cn_first
        clc
        adc #CN_CELL
        jmp cp_store_name
@x:     rts

; The docstring of the def or class whose body starts now would start
; here (cp_isdoc).
; Entry A16 I16; exit A16 I16. A, X clobbered.
cp_docstart:
        lda f:cp_lvl
        sta f:cp_doclv
        lda cu_code
        sta f:cp_docat
        rts

; An expression statement whose code began at A has just been compiled:
; when it is its def's or class's docstring (the body's first statement,
; one str constant: a LOAD_CONST of a str, all of its code), a class's
; becomes __doc__ (STORE_NAME: carry set, nothing left to pop) and a
; function's is noted for its __doc__ (cp_make_function: carry clear).
; Entry A16 I16; exit A16 I16. A, X, Y, p2 clobbered.
cp_isdoc:
        cmp f:cp_docat
        bne @no
        pha
        lda f:cp_lvl
        cmp f:cp_doclv
        beq @lv
        pla
        bra @no
@lv:    pla
        clc
        adc #3
        cmp cu_code
        bne @no
        tax                     ; LOAD_CONST?
        lda f:(cp_code & $FF0000)-3,x
        and #$00FF
        cmp #OP_LOAD_CONST
        bne @no
        lda f:(cp_code & $FF0000)-2,x
        pha                     ; (its index)
        asl a
        asl a
        clc
        adc cu_k0
        tax
        lda f:(cp_consts & $FF0000)+2,x
        beq @no1                ; (an immediate or an int)
        sta p2+2
        lda f:cp_consts & $FF0000,x
        sta p2
        and #$0003
        bne @no1
        lda [p2]
        and #$00FF
        cmp #TY_STR
        bne @no1
        jsr cp_cleandoc         ; (3.13's: its lines' common indent goes)
        lda cu_kind
        cmp #CU_CLASS
        beq @cls
        cmp #CU_MODULE          ; (a module's: __doc__ = it, as a class's)
        beq @cls
        lda f:cp_lvl            ; a function's: noted
        asl a
        tax
        pla
        inc a
        sta f:cp_docix,x
@no:    clc
        rts
@no1:   pla
        clc
        rts
@cls:   pla                     ; a class's: __doc__ = it
        lda f:cn_first
        clc
        adc #CN_DOC
        jsr cp_store_name
        sec
        rts

; A docstring as CPython 3.13 compiles it: the first line loses its
; leading spaces and tabs, the lines after it the indent they all have (tabs to multiples of 8; lines of
; spaces alone count for none and become empty). p2 = the str, X its
; constant's place (cp_consts), which gets the new one.
; Entry A16 I16; exit A16 I16. A, X, Y, p0, p2 clobbered.
cp_cleandoc:
        phx                     ; 1,s: the constant's place
        lda #$FFFF
        sta f:cd_ind            ; the common indent
        ldy #4
        lda [p2],y
        clc
        adc #6
        sta f:cd_end            ; the end (an offset)
        ldy #6                  ; the first line: as it is
@f:     tya
        cmp f:cd_end
        bcs @none
        lda [p2],y
        iny
        and #$00FF
        cmp #10
        bne @f
@line:  jsr @ind                ; each line after: its indent
        bcs @blank
        cmp f:cd_ind
        bcs @skip
        sta f:cd_ind
@skip:  tya                     ; (to the next line)
        cmp f:cd_end
        bcs @count
        lda [p2],y
        iny
        and #$00FF
        cmp #10
        bne @skip
        bra @line
@blank: tya
        cmp f:cd_end
        bcs @count
        iny                     ; (past its newline)
        bra @line
@none:  ldy #6                  ; no second line: as it is, but for
        lda [p2],y              ; its leading spaces and tabs
        and #$00FF
        cmp #' '
        beq @count
        cmp #9
        beq @count
        plx
        rts
@count: lda f:cd_ind            ; (all blank: none)
        cmp #$FFFF
        bne @m
        lda #0
        sta f:cd_ind
@m:     stz cp_n                ; count, then (p0) build
        jsr @pass
        lda cp_n
        jsl str_new_l
        lda 1,s                 ; (p2 again: the old one, a constant)
        tax
        lda f:cp_consts & $FF0000,x
        sta p2
        lda f:(cp_consts & $FF0000)+2,x
        sta p2+2
        lda #1
        sta cp_n
        jsr @pass
        plx
        lda p0
        sta f:cp_consts & $FF0000,x
        lda p0+2
        sta f:(cp_consts & $FF0000)+2,x
        rts
; One pass (cp_n 0: count, the length into cp_n; else build in p0).
@pass:  lda #6
        sta cp_t                ; where the next goes (p0 + it)
        ldy #6
@lw:    tya                     ; the first line: its leading spaces and
        cmp f:cd_end            ; tabs go (3.13's), the rest as it is
        bcs @p1
        lda [p2],y
        and #$00FF
        cmp #' '
        beq @lw1
        cmp #9
        bne @p1
@lw1:   iny
        bra @lw
@p1:    tya
        cmp f:cd_end
        bcs @pd
        lda [p2],y
        iny
        jsr @put
        and #$00FF
        cmp #10
        bne @p1
@pl:    jsr @ind                ; a line: its indent less the common one
        bcs @pb
        sec
        sbc f:cd_ind
        tax
@sx:    dex
        bmi @rest
        lda #' '
        jsr @put
        bra @sx
@pb:    tya                     ; (a blank one: its newline, if any)
        cmp f:cd_end
        bcs @pd
        iny
        lda #10
        jsr @put
        bra @pl
@rest:  tya                     ; then the rest, to its newline
        cmp f:cd_end
        bcs @pd
        lda [p2],y
        iny
        jsr @put
        and #$00FF
        cmp #10
        bne @rest
        bra @pl
@pd:    lda cp_n
        bne @px
        lda cp_t
        sec
        sbc #6
        sta cp_n
@px:    rts
@put:   pha                     ; (one character)
        lda cp_n
        beq @pc
        phy
        ldy cp_t
        lda 3,s
        M8
        sta [p0],y
        M16
        ply
@pc:    inc cp_t
        pla
        rts
; Carry clear and A = the indent (columns) of the line at Y, Y at its
; first other character; carry set when it is blank (Y at its newline
; or the end).
@ind:   ldx #$0000
@i:     tya
        cmp f:cd_end
        bcs @ib
        lda [p2],y
        and #$00FF
        cmp #' '
        bne @it
        inx
        iny
        bra @i
@it:    cmp #9
        bne @io
        txa
        ora #$0007
        inc a
        tax
        iny
        bra @i
@io:    cmp #10
        beq @ib
        txa
        clc
        rts
@ib:    sec
        rts

; Read a parameter list up to the token A (')' for def, ':' for
; lambda), in the enclosing unit: its names go on cp_pnames (kind << 14 |
; name: 0 positional, 1 keyword-only, 2 *args, 3 **kwargs) for
; cp_param_locals, and its defaults are compiled here, in order: the
; positional ones become a tuple, then the keyword-only ones another (a
; 0 cell for each without one), unless none has one. A = MF_* for what
; is on the stack, X = where the names start; tk = the closing token.
; Entry A16 I16; exit A16 I16.
PS_KWONLY  = $01            ; after * or *args
PS_DEFAULT = $02            ; a positional default seen
PS_VARKW   = $04            ; after **kwargs
PS_BARE    = $08            ; a bare * still waiting for a keyword-only one
PS_DTUPLE  = $10            ; the positional defaults are a tuple now
PS_SLASH   = $20            ; after '/'
cp_params:
        pha                     ; 9,s: the closing token
        lda f:cp_pntop
        pha                     ; 7,s: where the names start
        lda #0
        pha                     ; 5,s: PS_*
        pha                     ; 3,s: positional defaults
        pha                     ; 1,s: keyword-only values | $8000 a default
@item:  lda tk
        cmp 9,s
        bne @nend
        brl @end
@nend:  lda 5,s
        bit #PS_VARKW
        bne @syn
        lda tk
        cmp #T_STAR
        bne @nstar
        lda 5,s                 ; * or *args: the keyword-only ones follow
        bit #PS_KWONLY
        bne @syn
        ora #PS_KWONLY|PS_BARE
        sta 5,s
        jsr cp_pdefaults
        jsr lx_next
        lda tk
        cmp #T_NAME
        beq @sname
        brl @sep
@sname:
        lda tk_val
        ora #$8000
        jsr cp_pname
        lda 5,s
        and #$FFFF-PS_BARE
        sta 5,s
        jsr lx_next
        brl @sep
@syn:   jmp cp_syntax
@nstar: cmp #T_SLASH             ; '/': the ones before are positional-only
        bne @nsl
        lda 5,s
        bit #PS_KWONLY|PS_SLASH
        bne @syn2
        ora #PS_SLASH
        sta 5,s
        lda f:cp_pntop          ; (at least one before it)
        cmp 7,s
        beq @syn2
        lda #$FFFF
        jsr cp_pname
        jsr lx_next
        brl @sep
@syn2:  jmp cp_syntax
@nsl:   cmp #T_DSTAR
        bne @nds
        jsr lx_next             ; **kwargs: the last
        lda tk
        cmp #T_NAME
        bne @syn
        lda 5,s
        ora #PS_VARKW
        sta 5,s
        jsr cp_pdefaults
        lda tk_val
        ora #$C000
        jsr cp_pname
        jsr lx_next
        bra @sep
@nds:   cmp #T_NAME
        bne @syn
        lda 5,s                 ; NAME [= default]
        and #$FFFF-PS_BARE
        sta 5,s
        and #PS_KWONLY
        beq @pos
        lda #$4000
@pos:   ora tk_val
        jsr cp_pname
        jsr lx_next
        lda tk
        cmp #T_ASSIGN
        bne @nodef
        jsr lx_next
        lda #0
        jsr cp_expr
        lda 5,s
        bit #PS_KWONLY
        bne @kwd
        ora #PS_DEFAULT
        sta 5,s
        lda 3,s
        inc a
        sta 3,s
        bra @sep
@kwd:   lda 1,s
        inc a
        ora #$8000
        sta 1,s
        bra @sep
@nodef: lda 5,s
        bit #PS_KWONLY
        bne @null
        bit #PS_DEFAULT         ; parameter without a default follows
        beq @sep                ; parameter with a default
        jmp cp_syntax
@null:  stz t0                  ; keyword-only, no default: a 0 cell
        stz t0+2
        jsr cp_load_const
        lda 1,s
        inc a
        sta 1,s
@sep:   lda tk
        cmp #T_COMMA
        bne @close
        jsr lx_next
        brl @item
@close: cmp 9,s
        beq @cl2
        jmp cp_syntax
@cl2:
@end:   lda 5,s                 ; a bare * with nothing after it
        bit #PS_BARE
        beq @end1
        jmp cp_syntax
@end1:  jsr cp_pdefaults        ; (the positional defaults' tuple, if not yet)
        lda 1,s
        bpl @nokd
        and #$7FFF              ; keyword-only defaults: one tuple of them all
        tax
        lda #OP_BUILD_TUPLE
        jsr cp_emit_op16
        lda 1,s
        and #$7FFF
        eor #$FFFF
        inc a
        inc a                   ; (n cells become one)
        jsr cp_stack
        lda #MF_KWDEFAULTS
        sta cp_t
        bra @kd
@nokd:  sta cp_t                ; none has one: their 0 cells' loads go
        asl a                   ; (3 bytes each, the last code)
        adc cp_t
        eor #$FFFF
        sec
        adc cu_code
        sta cu_code
        jsr cp_kr_clear
        lda cp_t
        eor #$FFFF
        inc a
        jsr cp_stack
        stz cp_t
@kd:    lda 3,s
        beq @mf
        lda cp_t
        ora #MF_DEFAULTS
        sta cp_t
@mf:    pla
        pla
        pla
        pla                     ; where the names start
        tax
        pla
        lda cp_t
        rts

; In cp_params: the positional defaults so far become one tuple, once
; (at a *, a ** or the end).
; Entry A16 I16; exit A16 I16. A, X clobbered.
cp_pdefaults:
        lda 7,s                 ; (cp_params' PS_*, under the return address)
        bit #PS_DTUPLE
        bne @x
        ora #PS_DTUPLE
        sta 7,s
        lda 5,s                 ; and its positional defaults
        beq @x
        tax
        lda #OP_BUILD_TUPLE
        jsr cp_emit_op16
        lda 5,s
        eor #$FFFF
        inc a
        inc a
        jsr cp_stack
@x:     rts

; Put parameter entry A on cp_pnames.
; Entry A16 I16; exit A16 I16. A, X clobbered.
cp_pname:
        pha
        lda f:cp_pntop
        cmp #CP_PN_END-(cp_pnames & $FFFF)
        bcc @room
        jmp cp_toolong
@room:  tax
        pla
        sta f:cp_pnames,x
        inx
        inx
        txa
        sta f:cp_pntop
        rts

; In the function's own unit: its parameters (cp_pnames from A on, which
; cp_params read) become its first locals, as CPython lays them out:
; the positional ones, the keyword-only ones, *args, **kwargs.
; SyntaxError for a name given twice.
; Entry A16 I16; exit A16 I16.
cp_param_locals:
        pha                     ; 5,s: the next entry
        lda #$0000
        sta f:cp_posonly
        lda #$FFFF
        pha                     ; 3,s: *args' name ($FFFF: none)
        pha                     ; 1,s: **kwargs'
@l:     lda 5,s
        cmp f:cp_pntop
        beq @rest
        tax
        inc a
        inc a
        sta 5,s
        lda f:cp_pnames,x
        cmp #$FFFF              ; '/': the positional ones so far
        bne @nsl
        lda cu_nargs
        and #$00FF
        sta f:cp_posonly
        bra @l
@nsl:   cmp #$C000
        bcc @nkw
        and #$3FFF
        sta 1,s
        bra @l
@nkw:   cmp #$8000
        bcc @named
        and #$3FFF
        sta 3,s
        bra @l
@named: pha
        and #$3FFF
        jsr cp_param_add
        pla
        cmp #$4000
        bcs @kwo
        inc cu_nargs
        bra @l
@kwo:   lda cu_nargs
        clc
        adc #$0100
        sta cu_nargs
        bra @l
@rest:  lda 3,s
        cmp #$FFFF
        beq @nva
        jsr cp_param_add
        lda #CF_VARARGS
        jsr cp_cflag_set
@nva:   lda 1,s
        cmp #$FFFF
        beq @nvk
        jsr cp_param_add
        lda #CF_VARKW
        jsr cp_cflag_set
@nvk:   pla
        pla
        pla
        rts

; Add parameter A as the next local, unless it is one already.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
cp_param_add:
        jsr cp_find_local
        bcs @dup
        jmp cp_add_local
@dup:   sta err_name
        ldx #ec_dupparam & $FFFF
        jml ts_raise_fc_l

; ---- expressions --------------------------------------------------------

; An expression of operators binding at least as tightly as A (0: a
; whole expression, which may be a conditional one).
; Entry A16 I16; exit A16 I16.
cp_expr:
        cmp #0
        bne @bp
        jsr cp_find_if          ; x if c else y?
        bcc @bp0
        jmp cp_ternary
@bp0:   lda #0
@bp:    pha                     ; 1,s: the binding power wanted
        jsr cp_stack_check
        jsr cp_prefix
@loop:  lda tk
        ldx #BP_OR
        cmp #T_KW+KW_OR
        beq @infix
        ldx #BP_AND
        cmp #T_KW+KW_AND
        beq @infix
        ldx #BP_ADD
        cmp #T_PLUS
        beq @infix
        cmp #T_MINUS
        beq @infix
        ldx #BP_MUL
        cmp #T_STAR
        beq @infix
        cmp #T_DSLASH
        beq @infix
        cmp #T_PERCENT
        beq @infix
        cmp #T_DSTAR            ; ** | ^ & << >>: by bp_tab
        bcc @cmpq
        cmp #T_PIPE+1
        bcs @cmpq
        sec
        sbc #T_DSTAR
        tax
        lda bp_tab,x
        and #$00FF
        tax
        bra @infix
@cmpq:  ldx #BP_CMP
        jsr cp_is_cmp
        bcs @infix
@done:  pla
        rts
@infix: txa
        cmp 1,s
        bcc @done               ; binds too loosely for here
        cmp #BP_CMP
        beq @cmp
        cmp #BP_AND+1
        bcc @logic
        ; + - * // % ** << >> & ^ |
        cmp #BP_POW
        bne @left
        lda #BP_UNARY           ; ** groups right to left: its right side
        bra @rhs                ; takes a unary and another **
@left:  inc a                   ; the right side binds tighter
@rhs:   pha
        jsr cp_binop            ; the operation
        pha
        jsr lx_next
        lda 3,s
        jsr cp_expr
        pla
        jsr cp_fold_binary
        pla
        brl @loop
@logic: lda #OP_JUMP_IF_FALSE_OR_POP
        cpx #BP_AND
        beq @and
        lda #OP_JUMP_IF_TRUE_OR_POP
@and:   phx
        ldx #$FFFF
        jsr cp_emit_op16
        plx
        pha                     ; the jump to patch
        lda #-1
        jsr cp_stack
        inx
        phx
        jsr lx_next
        pla
        jsr cp_expr
        pla
        jsr cp_patch_here
        brl @loop
@cmp:   jsr cp_compare
        brl @loop

; Binding powers of ** << >> & ^ | (T_DSTAR..T_PIPE).
bp_tab: .byte BP_POW, BP_SHIFT, BP_SHIFT, BP_BAND, BP_BXOR, BP_BOR

; A = the operation (B_*) of the binary operator token tk.
; Entry A16 I16; exit A16 I16.
cp_binop:
        lda tk
        cmp #T_DSTAR
        bcs @new
        sec                     ; + - * // %: in B_* order
        sbc #T_PLUS
        rts
@new:   sec
        sbc #T_BOP0
        rts

; Carry set when tk is an augmented assignment operator (+= ... |=), A =
; its operation (+ B_INPLACE).
; Entry A16 I16; exit A16 I16.
cp_is_aug:
        lda tk
        cmp #T_PLUSEQ
        bcc @no
        cmp #T_PERCENTEQ+1
        bcs @new
        sbc #T_PLUSEQ-1         ; (carry clear: - T_PLUSEQ)
        ora #B_INPLACE
        sec
        rts
@new:   cmp #T_DSTAREQ
        bcc @no
        cmp #T_PIPEEQ+1
        bcs @no
        sbc #T_DSTAREQ-B_POW-1  ; (carry clear)
        ora #B_INPLACE
        sec
        rts
@no:    clc
        rts

; x if c else y, at tk = x: as CPython, the condition first, then one
; side. x comes first in the source, so it is read again (lx_mark /
; lx_seek) once the condition is compiled; then y after the `else`.
; Entry A16 I16; exit A16 I16.
cp_ternary:
        jsr cp_stack_check
        jsr lx_mark             ; 5,s 3,s 1,s: where x starts
        phy
        phx
        pha
        lda #T_KW+KW_IF         ; to the `if` (cp_find_if saw it)
        jsr lx_skip
        jsr lx_next
        lda #BP_OR              ; the condition
        jsr cp_expr
        lda tk
        cmp #T_KW+KW_ELSE
        beq @else
        jmp cp_syntax
@else:  jsr lx_mark             ; 11,s 9,s 7,s: where `else` is
        phy
        phx
        pha
        lda #OP_POP_JUMP_IF_FALSE
        ldx #$FFFF
        jsr cp_emit_op16
        pha                     ; 1,s: the jump to y
        lda #-1
        jsr cp_stack
        lda 13,s                ; x
        tay
        lda 11,s
        tax
        lda 9,s
        jsr lx_seek
        lda #BP_OR
        jsr cp_expr
        lda #OP_JUMP            ; past y
        ldx #$FFFF
        jsr cp_emit_op16
        tax
        pla
        phx                     ; 1,s: the jump past y
        jsr cp_patch_here       ; y: (x's value is not on the stack here)
        lda #-1
        jsr cp_stack
        lda 7,s                 ; back to `else`, then y
        tay
        lda 5,s
        tax
        lda 3,s
        jsr lx_seek
        jsr lx_next
        lda #0
        jsr cp_expr
        pla
        jsr cp_patch_here
        pla
        pla
        pla
        pla
        pla
        pla
        rts

; Carry set when the expression starting at tk has an `if` at its own
; bracket depth before it ends (at , : = ) ] } `for` `else`, an
; augmented assignment, or the end of the line): a conditional
; expression. A lookup in the line index (li_*), built by the '=' scan
; or here, once per line: per depth, its entries in order, and a cursor
; (lookups mostly go left to right), so a line costs about one pass
; however its brackets nest. The lexer is left where it was.
; Entry A16 I16; exit A16 I16. A, X, Y, p1, p2 clobbered.
cp_find_if:
        lda f:li_ovf
        bne @scan
        lda f:lx_tok0           ; within the index?
        cmp f:li_lo
        bcc @build
        cmp f:li_hi
        bcc @look
@build: jsr li_build
        lda f:li_ovf
        beq @look
@scan:  jmp cp_scan_if
@look:  lda f:lx_tokp           ; X: the depth's slot
        cmp f:li_dmax
        beq @in
        bcs @no                 ; nothing that deep: no stop, no `if`
@in:    asl a
        tax
        lda f:li_cur,x          ; Y: from the cursor (if not past tk), or
        tay                     ; the first
        cpy #$FFFF
        beq @head
        tyx
        lda f:li_tab,x
        cmp f:lx_tok0
        beq @w
        bcc @w
@head:  lda f:lx_tokp
        asl a
        tax
        lda f:li_head,x
        tay
@w:     cpy #$FFFF              ; walk to one at or after tk
        beq @no
        tyx
        lda f:li_tab,x
        cmp f:lx_tok0
        bcs @found
        lda f:li_tab+4,x
        tay
        bra @w
@found: lda f:lx_tokp
        asl a
        tax
        tya
        sta f:li_cur,x
        tyx
        lda f:li_tab+3,x        ; an `if` (1) or a stop (0)
        and #$00FF
        lsr a
        rts
@no:    clc
        rts

; The line index: li_begin before a scan, li_note per token, li_end at
; its end (the token there). li_build scans from tk to the end of the
; line itself (and the lexer goes back). li_clear empties every depth.
; Entry A16 I16; exit A16 I16. A, X clobbered.
li_clear:
        lda #LI_DEPTHS-1
        sta f:li_dmax
li_begin:
        lda f:li_dmax           ; the depths used last time: empty
        asl a
        tax
        lda #$FFFF
@c:     sta f:li_head,x
        sta f:li_tail,x
        sta f:li_cur,x
        dex
        dex
        bpl @c
        lda f:lx_tok0
        sta f:li_lo
        sta f:li_hi             ; (empty until li_end)
        lda #$0000
        sta f:li_n
        sta f:li_ovf
        sta f:li_dmax
        rts
li_end: lda f:lx_tok0
        sta f:li_hi
        rts
li_note:
        lda tk                  ; an `if`: kind 1
        ldx #$0100
        cmp #T_KW+KW_IF
        beq @add
        ldx #$0000              ; a stop: kind 0
        cmp #T_COMMA
        beq @add
        cmp #T_COLON
        beq @add
        cmp #T_ASSIGN
        beq @add
        cmp #T_RPAR
        beq @add
        cmp #T_RBRACK
        beq @add
        cmp #T_RBRACE
        beq @add
        cmp #T_KW+KW_FOR
        beq @add
        cmp #T_KW+KW_ELSE
        beq @add
        cmp #T_NEWLINE
        beq @add
        cmp #T_SEMI
        beq @add
        cmp #T_EOF
        beq @add
        jsr cp_is_aug
        bcs @add
        rts
@add:   phy
        txa                     ; kind << 8 | depth
        ora f:lx_tokp
        pha
        lda f:li_n
        cmp #LI_MAX*6
        bcc @room
        pla
        ply
        lda #$0001
        sta f:li_ovf
        rts
@room:  tax                     ; X: the new entry
        lda f:lx_tok0
        sta f:li_tab,x
        pla
        sta f:li_tab+2,x
        lda #$FFFF
        sta f:li_tab+4,x
        lda f:lx_tokp           ; Y: its depth's slot
        cmp f:li_dmax
        bcc @dm
        sta f:li_dmax
@dm:    asl a
        tay
        phx                     ; after its depth's last, or the first
        tyx
        lda f:li_tail,x
        plx
        cmp #$FFFF
        beq @first
        phx
        tax
        lda 1,s
        sta f:li_tab+4,x
        plx
        bra @tail
@first: txa
        phx
        tyx
        sta f:li_head,x
        plx
@tail:  txa
        tyx
        sta f:li_tail,x
        clc
        adc #6
        sta f:li_n
        ply
        rts
li_build:
        jsr lx_mark
        phy
        phx
        pha
        jsr li_begin
@l:     jsr li_note
        lda tk
        cmp #T_NEWLINE
        beq @end
        cmp #T_EOF
        beq @end
        jsr lx_next
        bra @l
@end:   jsr li_end
        lda f:li_hi             ; (past the last token: include it)
        inc a
        sta f:li_hi
        pla
        plx
        ply
        jmp lx_seek

; cp_find_if's way when the index overflowed: scan ahead from tk.
; Entry A16 I16; exit A16 I16. A, X, Y, p1, p2 clobbered.
cp_scan_if:
        jsr lx_mark
        phy
        phx
        pha                     ; 5,s 3,s 1,s: here, to come back to
        lda f:lx_tokp
        pha                     ; 1,s: the depth (the mark from 3,s)
@l:     lda tk
        cmp #T_NEWLINE
        beq @no
        cmp #T_EOF
        beq @no
        lda f:lx_tokp
        cmp 1,s
        bne @next               ; inside brackets of its own
        lda tk
        cmp #T_KW+KW_IF
        beq @yes
        cmp #T_COMMA
        beq @no
        cmp #T_COLON
        beq @no
        cmp #T_ASSIGN
        beq @no
        cmp #T_RPAR
        beq @no
        cmp #T_RBRACK
        beq @no
        cmp #T_RBRACE
        beq @no
        cmp #T_KW+KW_FOR
        beq @no
        cmp #T_KW+KW_ELSE
        beq @no
        jsr cp_is_aug
        bcs @no
@next:  jsr lx_next
        bra @l
@yes:   pla
        sec
        bra @back
@no:    pla
        clc
@back:  pla                     ; (keeping the carry)
        plx
        ply
        php
        jsr lx_seek
        plp
        rts

; A comparison, maybe chained (a < b < c is a < b and b < c, with b
; evaluated once). The left side is on the stack.
; Entry A16 I16, tk = the operator; exit A16 I16.
cp_compare:
        lda #$FFFF
        pha                     ; 3,s: the chain of jumps to the cleanup
        jsr cp_cmp_op
        pha                     ; 1,s: the operator
        lda #BP_CMP+1
        jsr cp_expr
@next:  jsr cp_is_cmp           ; chained?
        bcc @last
        lda #OP_DUP_TOP         ; [a b] -> [a b b] -> [b a b] -> [b r]
        jsr cp_emit
        lda #OP_ROT_THREE
        jsr cp_emit
        lda #1
        jsr cp_stack
        pla
        jsr cp_emit_binary
        lda 1,s                 ; false: keep it and go to the cleanup
        tax
        lda #OP_JUMP_IF_FALSE_OR_POP
        jsr cp_emit_op16
        sta 1,s
        lda #-1
        jsr cp_stack
        jsr cp_cmp_op
        pha                     ; the next operator
        lda #BP_CMP+1
        jsr cp_expr
        bra @next
@last:  pla
        jsr cp_emit_binary
        pla
        cmp #$FFFF
        beq @x
        pha
        lda #OP_JUMP            ; [r]: past the cleanup
        ldx #$FFFF
        jsr cp_emit_op16
        tax
        pla
        phx
        jsr cp_patch_here       ; the cleanup: [b r] -> [r]
        lda #OP_ROT_TWO
        jsr cp_emit
        lda #OP_POP_TOP
        jsr cp_emit
        lda #1                  ; it runs one deeper than here
        jsr cp_stack
        lda #-1
        jsr cp_stack
        pla
        jmp cp_patch_here
@x:     rts

; Carry set when tk starts a comparison operator: == != < <= > >= in
; not (in) is.
; Entry A16 I16; exit A16 I16. A clobbered.
cp_is_cmp:
        lda tk
        cmp #T_EQ
        bcc @no
        cmp #T_GE+1
        bcc @yes
        cmp #T_KW+KW_IN
        beq @yes
        cmp #T_KW+KW_IS
        beq @yes
        cmp #T_KW+KW_NOT
        beq @yes
@no:    clc
        rts
@yes:   sec
        rts

; Read the comparison operator at tk (is not, not in: two tokens): A =
; its operation (B_*), and move past it.
; Entry A16 I16; exit A16 I16.
cp_cmp_op:
        lda tk
        cmp #T_KW+KW_IS
        beq @is
        cmp #T_KW+KW_NOT
        beq @not
        cmp #T_KW+KW_IN
        beq @in
        sec
        sbc #T_PLUS
        pha
        bra @x1
@in:    lda #B_IN
        pha
@x1:    jsr lx_next
        pla
        rts
@is:    jsr lx_next
        lda tk
        cmp #T_KW+KW_NOT
        beq @isnot
        lda #B_IS
        rts
@isnot: lda #B_ISNOT
        pha
        bra @x1
@not:   jsr lx_next
        lda tk
        cmp #T_KW+KW_IN
        beq @notin
        jmp cp_syntax
@notin: lda #B_NOTIN
        pha
        bra @x1

; A prefix expression: an atom or a unary operator, then any calls.
; Entry A16 I16; exit A16 I16.
cp_prefix:
        lda tk
        cmp #T_INT
        bne @notint
        lda tk_val+2            ; at most INT_MAX unless negated
        cmp #$4000
        bcc @int
        jmp lx_ovf
@int:   jsr cp_int_const
        jsr lx_next
        brl cp_postfix
@notint:
        cmp #T_STR
        bne @notstr
        jsr cp_sjoin            ; 'a' '''b''' r'c': one constant
        jsr cp_load_const
        lda tk                  ; 'a' f'{x}': one str (fstrings.s)
        cmp #T_FSTR
        bne @pf
        lda #1
@fs:    jsr cp_fstring
@pf:    brl cp_postfix
@notstr:
        cmp #T_FSTR
        bne @notfs
        lda #0
        bra @fs
@notfs:
        cmp #T_NAME
        bne @notname
        lda tk_val
        sta cp_bare
        lda cu_code
        sta cp_bare_at
        lda tk_val
        jsr cp_load_name
        lda cu_code
        sta cp_bare_end
        jsr lx_next
        brl cp_postfix
@notname:
        cmp #T_KW+KW_NONE
        bne @k1
        lda #C_NONE
        bra @imm
@k1:     cmp #T_KW+KW_TRUE
        bne @k2
        lda #C_TRUE
        bra @imm
@k2:     cmp #T_KW+KW_FALSE
        bne @k3
        lda #C_FALSE
@imm:   sta t0
        stz t0+2
        jsr cp_load_const
        jsr lx_next
        brl cp_postfix
@k3:     cmp #T_LPAR
        bne @k3b
        jsr lx_next
        lda tk                  ; (yield ...)
        cmp #T_KW+KW_YIELD
        bne @par
        jsr cp_yield
        lda #T_RPAR
        jsr cp_expect
        brl cp_postfix
@par:   jsr cp_is_comp          ; (x for ...): a generator expression
        bcc @grp
        jsr cp_genexp
        lda #T_RPAR
        jsr cp_expect
        brl cp_postfix
@grp:   lda #T_RPAR             ; (a) groups; (), (a,) and (a, b) are tuples
        ldx #OP_BUILD_TUPLE
        jsr cp_items
        brl cp_postfix
@k3b:   cmp #T_LBRACK
        bne @k3c
        jsr lx_next
        jsr cp_is_comp          ; [x for ...]
        bcc @list
        lda #CK_LIST
        jsr cp_comp
        lda #T_RBRACK
        jsr cp_expect
        brl cp_postfix
@list:  lda #T_RBRACK           ; [a, b]
        ldx #OP_BUILD_LIST
        jsr cp_items
        brl cp_postfix
@k3c:   cmp #T_LBRACE
        bne @k4
        jsr cp_brace            ; {a: b}, {a, b}
        brl cp_postfix
@k4:     cmp #T_MINUS
        bne @k5
        jsr lx_next
        lda tk                  ; -literal is a constant (not -2 ** x:
        cmp #T_INT              ; that is -(2 ** x))
        bne @neg
        jsr cp_pow_next
        bcs @neg
        jsr cp_negate_val
        jsr cp_int_const
        jsr lx_next
        bra cp_postfix
@neg:   lda #BP_UNARY
        jsr cp_expr
        lda #FO_NEG
        ldx #OP_NEG
        jmp cp_fold_unary
@k5:     cmp #T_PLUS
        bne @k6
        jsr lx_next
        lda #BP_UNARY
        jsr cp_expr
        lda #FO_POS
        ldx #OP_POS
        jmp cp_fold_unary
@k6:     cmp #T_TILDE
        bne @k7
        jsr lx_next
        lda #BP_UNARY
        jsr cp_expr
        lda #FO_INV
        ldx #OP_INVERT
        jmp cp_fold_unary
@k7:     cmp #T_KW+KW_NOT
        beq @not
        cmp #T_KW+KW_LAMBDA
        bne @k8
        jmp cp_lambda
@k8:    jmp cp_syntax
@not:   jsr lx_next
        lda #BP_CMP
        jsr cp_expr
        lda #OP_NOT
        jmp cp_emit

; Carry set when the token after tk is ** (tk and the lexer stay).
; Entry A16 I16; exit A16 I16. A, X, Y, p1, p2 clobbered.
cp_pow_next:
        jsr lx_mark
        phy
        phx
        pha
        jsr lx_next
        lda tk
        cmp #T_DSTAR
        beq @yes
        clc
        bra @back
@yes:   sec
@back:  pla                     ; (keeping the carry)
        plx
        ply
        php
        jsr lx_seek
        plp
        rts

; Calls and subscripts after an atom: f(a, b)(c)[i] ...
; Entry A16 I16; exit A16 I16.
cp_postfix:
        lda tk
        cmp #T_LBRACK
        bne @call
        jsr lx_next             ; x[i]
        jsr cp_subscript
        lda #T_RBRACK
        jsr cp_expect
        lda cu_code             ; (a target takes it back: cp_target_expr)
        sta f:cp_subat
        lda #OP_SUBSCR
        jsr cp_emit
        lda #-1
        jsr cp_stack
        bra cp_postfix
@call:  cmp #T_LPAR
        bne @dot
        jsr lx_next             ; f(args): CALL, or CALL_KW
        lda #0
        jsr cp_args
        ldy #OP_CALL
        jsr cp_call_op
        brl cp_postfix
@dot:   cmp #T_DOT
        bne @x
        jsr lx_next             ; x.name
        lda tk
        cmp #T_NAME
        beq @name
        jmp cp_syntax
@name:  lda tk_val
        pha
        jsr lx_next
        lda tk
        cmp #T_LPAR
        beq @meth
        lda cu_code             ; (a target takes it back: cp_target_expr)
        sta f:cp_attrat
        plx                     ; x.name: LOAD_ATTR
        lda #OP_LOAD_ATTR
        jsr cp_emit_op16
        brl cp_postfix
@meth:  plx                     ; x.name(args): LOAD_METHOD, CALL_METHOD
        lda #OP_LOAD_METHOD
        jsr cp_emit_op16
        lda #1
        jsr cp_stack
        jsr lx_next
        lda #CX_METHOD
        jsr cp_args
        ldy #OP_CALL_METHOD
        jsr cp_call_op
        lda #-1                 ; (and the self below the arguments)
        jsr cp_stack
        brl cp_postfix
@x:     rts

; Emit the call: Y = OP_CALL or OP_CALL_METHOD, X = the values after the
; callee, A = 1 when keyword names are loaded after them (then the _KW
; form), 2 when they are a list and maybe a dict (X = 1 or 2: CALL_EX).
; The callee, the values and the names become the result.
; CALL_EX's invariant (#46.2): its first operand is always a list built
; here, never the program's own tuple; op_call_ex (calls.s) reads a
; tuple there as its own rewrite, run again. A shortcut passing f(*t)'s
; tuple straight through would break that: don't.
; Entry A16 I16; exit A16 I16.
cp_call_op:
        cmp #2
        bne @n
        phx                     ; CALL_EX: X - 1 = the dict
        dex
        txa
        cpy #OP_CALL
        beq @p
        ora #CX_METHOD
@p:     tax
        lda #OP_CALL_EX
        jsr cp_emit_op8
        pla
        eor #$FFFF
        inc a
        jmp cp_stack
@n:     phx
        pha                     ; 1,s: keywords?, 3,s: the values
        cmp #$0000
        beq @plain
        cpy #OP_CALL
        bne @mkw
        lda #OP_CALL_KW
        bra @op
@mkw:   lda #OP_CALL_METHOD_KW
        bra @op
@plain: tya
@op:    jsr cp_emit
        lda 3,s
        jsr cp_emit
        pla
        clc
        adc 1,s
        sta 1,s
        pla
        eor #$FFFF
        inc a
        jmp cp_stack

; The arguments of a call, after its '(' up to and past its ')':
; positional ones, then NAME=value ones. X = how many values, A = 0
; without keywords, or 1 with them: then a tuple of their names is
; loaded after the values (and counted in the stack, not in X). The
; names wait in cp_kwn, from cp_kwtop on (a call inside a value puts
; its own after them). One word of native stack, so that deep
; expressions inside a call nest as deep as before.
; A call with *x or **x, or more than CA_MAX values, starts again in
; cp_args_star (its code taken back: ca_stk records where they began),
; which returns A = 2. A on entry: CX_METHOD for a method's call.
; Entry A16 I16; exit A16 I16.
CA_MAX     = 30             ; (CPython's own limit for a plain call)
CA_SIZE    = 16
cp_args:
        jsr ca_push
        lda #0
        pha                     ; 1,s: the values | the names << 8
@arg:   lda tk
        cmp #T_RPAR
        bne @some
        brl @close
@some:  cmp #T_STAR
        beq @star
        cmp #T_DSTAR
        beq @star
        cmp #T_NAME             ; NAME = value?
        bne @pos
        jsr lx_mark
        pha
        phx
        phy
        lda tk_val
        pha
        jsr lx_next
        lda tk
        cmp #T_ASSIGN
        beq @kw
        pla
        ply
        plx
        pla
        jsr lx_seek
@pos:   lda 1,s                 ; positional: none after a keyword
        and #$FF00
        beq @val
        jmp cp_syntax
@star:  brl @restart
@kw:    pla                     ; a keyword: its name, once
        ply
        ply
        ply
        pha                     ; (1,s the name, 3,s the count word)
        lda 3,s
        xba
        and #$00FF
        eor #$FFFF
        sec
        adc f:cp_kwtop
        asl a
        sta cp_t                ; this call's first name (bytes)
        lda f:cp_kwtop
        asl a
        tax
@dup:   cpx cp_t
        beq @new
        dex
        dex
        lda f:cp_kwn,x
        cmp 1,s
        bne @dup
        jmp cp_syntax
@new:   lda f:cp_kwtop
        cmp #CP_KWN_MAX
        bcc @room
        pla                     ; (no room for its name: as cp_args_star)
        brl @restart
@room:  asl a
        tax
        pla
        sta f:cp_kwn,x
        lda f:cp_kwtop
        inc a
        sta f:cp_kwtop
        lda 1,s
        clc
        adc #$0100
        sta 1,s
        jsr lx_next
@val:   jsr cp_is_comp          ; f(x for ...): a generator expression,
        bcc @plain              ; the call's only argument
        lda 1,s
        beq @gx
        jmp cp_syntax
@gx:    jsr cp_genexp
        lda tk
        cmp #T_RPAR
        beq @cnt
        jmp cp_syntax
@plain: lda #0
        jsr cp_expr
@cnt:   lda 1,s
        inc a
        sta 1,s
        and #$00FF
        cmp #CA_MAX
        bcc @more
        brl @restart
@more:  lda tk
        cmp #T_COMMA
        bne @close
        jsr lx_next
        brl @arg
@close: lda #T_RPAR
        jsr cp_expect
        jsr ca_pop
        lda 1,s
        and #$FF00
        bne @kwt
        pla
        and #$00FF
        tax
        lda #0
        rts
@kwt:   xba                     ; the names: a tuple of name cells
        and #$00FF
        pha                     ; (1,s: how many)
        jsl tp_new_l
        lda f:cp_kwtop          ; (they go: the top comes back down)
        sec
        sbc 1,s
        sta f:cp_kwtop
        asl a
        tax
        ldy #8
@first: lda f:cp_kwn,x
        asl a
        asl a
        ora #$0002
        sta [p0],y
        iny
        iny
        lda #$0000
        sta [p0],y
        iny
        iny
        inx
        inx
        lda 1,s
        dec a
        sta 1,s
        bne @first
        pla
        lda p0
        sta t0
        lda p0+2
        sta t0+2
        jsr cp_load_const
        pla
        and #$00FF
        tax
        lda #1
        rts
@restart:
        pla
        jsr ca_restart          ; A: CX_METHOD or 0
        jmp cp_args_star

; Note where a call's arguments start (ca_stk): the lexer, the code, the
; stack depth, the name references, the keyword names; and A.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
ca_push:
        pha
        lda f:ca_top
        cmp #CA_END-(ca_stk & $FFFF)
        bcc @room
        jmp cp_toolong
@room:  tax
        clc
        adc #CA_SIZE
        sta f:ca_top
        pla
        sta f:ca_stk+14,x
        lda cu_code
        sta f:ca_stk+6,x
        lda cu_depth
        sta f:ca_stk+8,x
        lda cu_fix
        sta f:ca_stk+10,x
        lda f:cp_kwtop
        sta f:ca_stk+12,x
        phx
        jsr lx_mark
        sty cp_t
        ply
        phx
        tyx
        sta f:ca_stk,x
        pla
        sta f:ca_stk+2,x
        lda cp_t
        sta f:ca_stk+4,x
        rts

; The call's arguments are compiled: forget where they started.
; Entry A16 I16; exit A16 I16. A, X kept.
ca_pop:
        pha
        lda f:ca_top
        sec
        sbc #CA_SIZE
        sta f:ca_top
        pla
        rts

; Take back what the call's arguments compiled, and read them again:
; A = the A that ca_push noted.
; Entry A16 I16; exit A16 I16.
ca_restart:
        lda f:ca_top
        sec
        sbc #CA_SIZE
        sta f:ca_top
        tax
        lda f:ca_stk+6,x
        sta cu_code
        lda f:ca_stk+8,x
        sta cu_depth
        lda f:ca_stk+10,x
        sta cu_fix
        lda f:ca_stk+12,x
        sta f:cp_kwtop
        lda f:ca_stk+14,x
        pha
        jsr cp_kr_clear
        lda f:ca_stk+4,x
        tay
        lda f:ca_stk,x
        pha
        lda f:ca_stk+2,x
        tax
        pla
        jsr lx_seek
        pla
        rts

; A call's arguments when one is *x or **x (or there are many), at the
; token after its '(', as CPython's CALL_FUNCTION_EX: the positional
; ones (*x extending) into a list, then the keyword ones (**x merging)
; into a dict: two passes over the arguments, so every positional one
; runs before any keyword one, as in CPython. Returns A = 2, X = 1
; (a list) or 2 (a list and a dict). A on entry: CX_METHOD or 0.
; Entry A16 I16; exit A16 I16.
SA_KW      = $01            ; a NAME=value seen
SA_DSTAR   = $02            ; a **x seen
cp_args_star:
        pha                     ; 11,s: CX_METHOD or 0
        jsr lx_mark
        phy                     ; 9,s 7,s 5,s: the first argument
        phx
        pha
        lda f:lx_tokp
        pha                     ; 3,s: the arguments' bracket depth
        lda #0
        pha                     ; 1,s: SA_*
        tax
        lda #OP_BUILD_LIST
        jsr cp_emit_op16
        lda #1
        jsr cp_stack
@p1:    lda tk                  ; the positional ones
        cmp #T_RPAR
        beq @p1end
        cmp #T_DSTAR
        bne @p1a
        lda 1,s
        ora #SA_DSTAR
        sta 1,s
        bra @skip1
@p1a:   jsr cp_is_kwarg
        bcc @p1b
        lda 1,s
        ora #SA_KW
        sta 1,s
@skip1: jsr ca_skip
        bra @sep1
@p1b:   lda tk
        cmp #T_STAR
        beq @p1s
        lda 1,s                 ; positional: not after a keyword
        bne @syn
        lda #0
        jsr cp_expr
        lda #OP_LIST_APPEND
        ldx #0
        bra @add
@p1s:   lda 1,s                 ; *x: not after a **x
        and #SA_DSTAR
        bne @syn
        jsr lx_next
        lda #0
        jsr cp_expr
        lda 11,s
        tax
        lda #OP_STAR_EXTEND
@add:   jsr cp_emit_op8
        lda #-1
        jsr cp_stack
@sep1:  lda tk
        cmp #T_COMMA
        bne @p1end
        jsr lx_next
        bra @p1
@syn:   jmp cp_syntax
@p1end: lda tk
        cmp #T_RPAR
        bne @syn
        lda 1,s
        bne @kws
        jsr lx_next             ; no keywords: the list alone
        ldx #1
        brl @x
@kws:   lda f:cp_kwtop          ; (3,s: where this call's names start)
        sta 3,s
        lda 9,s                 ; the keyword ones, from the first again
        tay
        lda 7,s
        tax
        lda 5,s
        jsr lx_seek
        ldx #0
        lda #OP_BUILD_MAP
        jsr cp_emit_op16
        lda #1
        jsr cp_stack
@p2:    lda tk
        cmp #T_RPAR
        bne @p2nr
        brl @p2end
@p2nr:  cmp #T_DSTAR
        bne @p2a
        jsr lx_next             ; **x
        lda #0
        jsr cp_expr
        lda 11,s
        tax
        lda #OP_DICT_MERGE
        jsr cp_emit_op8
        lda #-1
        jsr cp_stack
        bra @sep2
@p2a:   jsr cp_is_kwarg
        bcs @p2k
        jsr ca_skip
        bra @sep2
@p2k:   lda f:cp_kwtop          ; NAME=value: a NAME given once (cp_kwn,
        asl a                   ; as cp_args; past CP_KWN_MAX unchecked)
        tax
@kd:    txa
        lsr a
        cmp 3,s
        beq @kn
        dex
        dex
        lda f:cp_kwn,x
        cmp tk_val
        bne @kd
        jmp cp_syntax
@kn:    lda f:cp_kwtop
        cmp #CP_KWN_MAX
        bcs @kfull
        asl a
        tax
        lda tk_val
        sta f:cp_kwn,x
        lda f:cp_kwtop
        inc a
        sta f:cp_kwtop
@kfull: lda tk_val              ; 'NAME' and the value
        jsl nm_str_l
        lda r0
        sta t0
        lda r0+2
        sta t0+2
        jsr cp_load_const
        jsr lx_next
        jsr lx_next
        lda #0
        jsr cp_expr
        lda 11,s
        ora #CX_PAIR
        tax
        lda #OP_DICT_MERGE
        jsr cp_emit_op8
        lda #-2
        jsr cp_stack
@sep2:  lda tk
        cmp #T_COMMA
        bne @p2end
        jsr lx_next
        brl @p2
@p2end: lda 3,s                 ; (this call's names go)
        sta f:cp_kwtop
        lda #T_RPAR
        jsr cp_expect
        ldx #2
@x:     pla
        pla
        pla
        pla
        pla
        pla
        lda #2
        rts

; Carry set when tk is NAME followed by '=' (a keyword argument); the
; lexer stays.
; Entry A16 I16; exit A16 I16. A, X, Y, p1, p2 clobbered.
cp_is_kwarg:
        lda tk
        cmp #T_NAME
        bne @no
        jsr lx_mark
        phy
        phx
        pha
        jsr lx_next
        lda tk
        cmp #T_ASSIGN
        beq @yes
        clc
        bra @back
@yes:   sec
@back:  pla                     ; (keeping the carry)
        plx
        ply
        php
        jsr lx_seek
        plp
        rts
@no:    clc
        rts

; Skip one argument, to the ',' or ')' after it (at its depth).
; Entry A16 I16; exit A16 I16. A, X, Y, p1, p2 clobbered.
ca_skip:
        lda f:lx_tokp
        pha
@l:     lda tk
        cmp #T_EOF
        beq @x
        cmp #T_NEWLINE
        beq @x
        lda f:lx_tokp
        cmp 1,s
        bne @n
        lda tk
        cmp #T_COMMA
        beq @x
        cmp #T_RPAR
        beq @x
        cmp #T_KW+KW_LAMBDA     ; (a lambda's parameters: to its ':')
        bne @n
        lda #T_COLON
        jsr lx_skip
@n:     jsr lx_next
        bra @l
@x:     pla
        rts

; Items up to the closing token A, then BUILD_LIST / BUILD_TUPLE (X)
; of them; (a) alone is the item itself. Past CP_CHUNK items the stack
; would outgrow a frame's one-byte depth: the first CP_CHUNK make a list
; and each one after is LIST_APPEND 0 to it (a tuple's list becomes one
; at the end, LIST_TO_TUPLE), as CPython's big displays do (mailbox #45).
; Entry A16 I16; exit A16 I16.
CP_CHUNK   = 16
cp_items:
        pha                     ; 7,s: the closing token
        phx                     ; 5,s: the opcode
        lda #0
        pha                     ; 3,s: chunked (a list is on the stack)
        pha                     ; 1,s: items so far (not yet in it)
@l:     lda tk
        cmp 7,s
        beq @end
        lda #0
        jsr cp_expr
        lda 3,s
        beq @count
        lda #OP_LIST_APPEND     ; one more into the list
        ldx #0
        jsr cp_emit_op8
        lda #-1
        jsr cp_stack
        bra @sep
@count: lda 1,s
        inc a
        sta 1,s
        cmp #CP_CHUNK           ; the stack is full enough: a list
        bcc @sep
        tax
        lda #OP_BUILD_LIST
        jsr cp_emit_op16
        lda #1-CP_CHUNK
        jsr cp_stack
        lda #1
        sta 3,s
@sep:   lda tk
        cmp #T_COMMA
        bne @last
        jsr lx_next
        bra @l
@last:  lda 7,s                 ; no comma: this was the last
        jsr cp_expect
        lda 3,s
        bne @build
        lda 5,s
        cmp #OP_BUILD_TUPLE
        bne @build
        lda 1,s
        cmp #1
        bne @build
        pla                     ; (a): the item itself
        pla
        pla
        pla
        rts
@end:   jsr lx_next
@build: lda 3,s                 ; chunked: a tuple's list becomes one
        beq @plain
        lda 5,s
        cmp #OP_BUILD_TUPLE
        bne @done
        lda #OP_LIST_TO_TUPLE
        jsr cp_emit
        bra @done
@plain: lda 1,s
        tax
        lda 5,s
        jsr cp_emit_op16
        lda 1,s
        eor #$FFFF              ; the items become one
        inc a
        inc a
        jsr cp_stack
@done:  pla
        pla
        pla
        pla
        rts

; Emit opcode A with the one-byte operand X.
; Entry A16 I16; exit A16 I16. A, X clobbered.
cp_emit_op8:
        phx
        jsr cp_emit
        pla
        jmp cp_emit

; After '{': a dict display, {} or {k: v, ...} (BUILD_MAP), or a set
; display, {a, ...} (BUILD_SET); trailing commas allowed.
; Entry A16 I16, tk = '{'; exit A16 I16, past the '}'.
cp_brace:
        jsr lx_next
        lda tk
        cmp #T_RBRACE
        bne @some
        jsr lx_next             ; {}: an empty dict
        ldx #0
        lda #OP_BUILD_MAP
        jsr cp_emit_op16
        lda #1
        jmp cp_stack
@some:  jsr cp_is_comp          ; {x for ...}, {k: v for ...}
        bcc @disp
        tax
        lda #CK_SET
        cpx #0
        beq @comp
        lda #CK_DICT
@comp:  jsr cp_comp
        lda #T_RBRACE
        jmp cp_expect
@disp:  jsr cp_brace_scan        ; a set of more than CP_CHUNK simple
        cpx #1                  ; constants: one tuple constant (as
        bne @ndisp              ; CPython folds them)
        cmp #CP_CHUNK+1
        bcc @ndisp
        jsr cp_set_fold
        bcs @ndisp              ; (not all constants after all)
        rts
@ndisp: lda cu_code
        pha
        lda #0
        jsr cp_expr
        lda tk
        cmp #T_COLON
        bne @set
        pla
        brl @dict
@set:   pla                     ; a set: 5,s all constants so far, 3,s
        jsr cp_is_const         ; chunked (a set on the stack), 1,s the
        lda #0                  ; items so far (not yet in it)
        rol a
        pha
        lda #0
        pha
        lda #1
        pha
@sl:    lda tk
        cmp #T_COMMA
        bne @send
        jsr lx_next
        lda tk
        cmp #T_RBRACE
        beq @send
        lda 3,s                 ; past CP_CHUNK: the first make a set,
        bne @sadd               ; each after is SET_ADD 0
        lda 1,s
        cmp #CP_CHUNK
        bcc @sitem
        tax
        lda #OP_BUILD_SET
        jsr cp_emit_op16
        lda #1-CP_CHUNK
        jsr cp_stack
        lda #1
        sta 3,s
@sadd:  lda #0
        jsr cp_expr
        lda #OP_SET_ADD
        ldx #0
        jsr cp_emit_op8
        lda #-1
        jsr cp_stack
        bra @sl
@sitem: lda cu_code
        pha
        lda #0
        jsr cp_expr
        pla
        jsr cp_is_const
        bcs @k
        lda #0
        sta 5,s
@k:     lda 1,s
        inc a
        sta 1,s
        bra @sl
@send:  lda #T_RBRACE
        jsr cp_expect
        lda 3,s                 ; chunked: the set is there
        beq @snot
        pla
        pla
        pla
        rts
@snot:  lda 1,s                 ; 3 or more constants: CPython's layout
        tax                     ; (op_build_set)
        cpx #3
        bcc @plain
        lda 5,s
        beq @plain
        txa
        ora #$8000
        tax
@plain: lda #OP_BUILD_SET
        jsr cp_emit_op16
        pla
        plx
        plx
        pha
        brl @tail
@dict:  lda #0                  ; a dict: 3,s chunked, 1,s the pairs so far
        pha                     ; (not yet in it)
        pha
@dl:    lda #T_COLON
        jsr cp_expect
        lda #0
        jsr cp_expr
        lda 3,s
        beq @dcount
        lda #OP_MAP_ADD         ; into the dict
        ldx #0
        jsr cp_emit_op8
        lda #-2
        jsr cp_stack
        bra @dsep
@dcount:
        lda 1,s
        inc a
        sta 1,s
        cmp #CP_CHUNK           ; past CP_CHUNK pairs: a dict of them,
        bcc @dsep               ; MAP_ADD 0 for each after
        tax
        lda #OP_BUILD_MAP
        jsr cp_emit_op16
        lda #1-2*CP_CHUNK
        jsr cp_stack
        lda #1
        sta 3,s
@dsep:  lda tk
        cmp #T_COMMA
        bne @dend
        jsr lx_next
        lda tk
        cmp #T_RBRACE
        beq @dend
        lda #0
        jsr cp_expr
        bra @dl
@dend:  lda #T_RBRACE
        jsr cp_expect
        lda 3,s
        beq @dnot
        pla
        pla
        rts
@dnot:  lda 1,s
        tax
        lda #OP_BUILD_MAP
        jsr cp_emit_op16
        pla                     ; (the items are twice the pairs)
        asl a
        plx
        pha
@tail:  pla                     ; the items become one
        eor #$FFFF
        inc a
        inc a
        jmp cp_stack

; Look ahead over a display's items from tk (just after '{'): A = how
; many, X = 1 when each is one simple constant (a str, None, True, False,
; or ints and int operators, which cp_fold may make one), 2 when the
; first is followed by ':' (a dict), else 0. The lexer goes back.
; Entry A16 I16; exit A16 I16. p1, p2 clobbered.
cp_brace_scan:
        lda f:lx_tokp
        pha                     ; 11,s: the items' depth
        jsr lx_mark
        phy                     ; 9,s 7,s 5,s: here, to come back to
        phx
        pha
        lda #1
        pha                     ; 3,s: all simple so far (2: a dict)
        lda #0
        pha                     ; 1,s: items
@item:  lda tk
        cmp #T_RBRACE
        bne @it0
        brl @end
@it0:   cmp #T_STR
        beq @one
        cmp #T_KW+KW_NONE
        beq @one
        cmp #T_KW+KW_TRUE
        beq @one
        cmp #T_KW+KW_FALSE
        beq @one
@arith: lda f:lx_tokp           ; ints and int operators, to the item's end
        cmp 11,s
        bne @ain
        lda tk
        cmp #T_COMMA
        beq @next
        cmp #T_RBRACE
        beq @next
@ain:   jsr cp_is_arith
        bcc @other
        jsr lx_next
        bra @arith
@one:   jsr lx_next
        lda tk
        cmp #T_COMMA
        beq @next
        cmp #T_RBRACE
        beq @next
@other: lda #0                  ; not one simple constant: to its end
        sta 3,s
@skip:  lda tk
        cmp #T_EOF
        beq @end
        cmp #T_NEWLINE
        beq @end
        lda f:lx_tokp
        cmp 11,s
        bne @deep               ; inside brackets of its own
        lda tk
        cmp #T_COMMA
        beq @next
        cmp #T_RBRACE
        beq @next
        cmp #T_COLON
        bne @deep
        lda 1,s                 ; ':' after the first item: a dict
        bne @deep
        lda #2
        sta 3,s
        bra @end
@deep:  jsr lx_next
        bra @skip
@next:  lda 1,s
        inc a
        sta 1,s
        lda tk
        cmp #T_RBRACE
        beq @end
        jsr lx_next
        brl @item
@end:   lda 9,s                 ; back to the start
        tay
        lda 7,s
        tax
        lda 5,s
        jsr lx_seek
        pla                     ; Y = items, X = the flags
        tay
        pla
        tax
        pla
        pla
        pla
        pla
        tya
        rts

; Carry set when tk is an int, an int operator or a bracket (an item
; cp_brace_scan counts as constant, if it folds).
; Entry A16 I16; exit A16 I16. A clobbered.
cp_is_arith:
        lda tk
        cmp #T_INT
        beq @yes
        cmp #T_LPAR
        beq @yes
        cmp #T_RPAR
        beq @yes
        cmp #T_TILDE
        beq @yes
        cmp #T_PLUS
        bcc @no
        cmp #T_PERCENT+1
        bcc @yes
        cmp #T_DSTAR
        bcc @no
        cmp #T_PIPE+1
        bcc @yes
        clc
        rts
@yes:   sec
        rts
@no:    clc
        rts

; A set display of A > CP_CHUNK simple constants (cp_brace_scan) at tk:
; CPython folds it into one constant, from which BUILD_SET's way lays it
; out. Here: the items compile to LOAD_CONSTs, which are read back into
; a tuple constant and taken away again; SET_CONSTS makes the set from
; the tuple as op_build_set does from constants on the stack. Carry set,
; with nothing emitted and tk back at the first item, when an item did
; not fold into one constant (1 // 0, 1 << 40, ()): then it is an
; ordinary display.
; Entry A16 I16; exit A16 I16.
cp_set_fold:
        jsr lx_mark             ; 13,s 11,s 9,s: the first item
        phy
        phx
        pha
        lda cu_max              ; (the stack never holds them all)
        pha
        lda cu_depth
        pha
        lda cu_code
        pha                     ; 1,s: where the items' code starts
@l:     lda #0
        jsr cp_expr
        lda tk
        cmp #T_COMMA
        bne @close
        jsr lx_next
        lda tk
        cmp #T_RBRACE
        bne @l
@close: lda #T_RBRACE
        jsr cp_expect
        lda 1,s                 ; each one LOAD_CONST?
@v:     cmp cu_code
        bcs @all
        tax
        lda f:cp_code,x
        and #$00FF
        cmp #OP_LOAD_CONST
        bne @undo
        txa
        clc
        adc #3
        bra @v
@undo:  jsr cp_kr_clear         ; no: as if never compiled
        pla
        sta cu_code
        pla
        sta cu_depth
        pla
        sta cu_max
        pla
        plx
        ply
        jsr lx_seek
        sec
        rts
@all:   lda cu_code             ; the items: 3 bytes each
        sec
        sbc 1,s
        ldx #0
@div:   cmp #3
        bcc @n
        sbc #3
        inx
        bra @div
@n:     txa
        jsl tp_new_l            ; p0: the tuple (filled before any more
        lda 1,s                 ; allocation)
        tax
        ldy #8
@c:     cpx cu_code
        beq @made
        phx
        phy
        lda f:cp_code+1,x       ; constant k: at cu_k0 + 4k in bank 4
        asl a
        asl a
        clc
        adc cu_k0
        tax
        lda f:cp_consts & $FF0000,x
        ply
        sta [p0],y
        phy
        lda f:(cp_consts & $FF0000)+2,x
        ply
        iny
        iny
        sta [p0],y
        iny
        iny
        plx
        inx
        inx
        inx
        bra @c
@made:  jsr cp_kr_clear
        pla                     ; the items' code goes
        sta cu_code
        pla
        sta cu_depth
        pla
        sta cu_max
        pla
        pla
        pla
        lda p0
        sta t0
        lda p0+2
        sta t0+2
        jsr cp_load_const
        lda #OP_SET_CONSTS
        jsr cp_emit
        clc
        rts

; Carry set when the code from A to here is one LOAD_CONST.
; Entry A16 I16; exit A16 I16. A, X clobbered.
cp_is_const:
        tax
        clc
        adc #3
        cmp cu_code
        bne @no
        lda f:cp_code,x
        and #$00FF
        cmp #OP_LOAD_CONST
        bne @no
        sec
        rts
@no:    clc
        rts

; An expression list: a, b, c (or a trailing comma, a,) is a tuple; or
; a yield expression (a statement's, an assignment's value, return's).
; Entry A16 I16; exit A16 I16.
cp_exprlist:
        lda tk
        cmp #T_KW+KW_YIELD
        bne @list
        jmp cp_yield
@list:  lda #0
        jsr cp_expr
; ...the first item already compiled.
; Entry A16 I16; exit A16 I16.
cp_exprlist_more:
        lda tk
        cmp #T_COMMA
        beq @tuple
        rts
@tuple: lda #0                  ; 3,s: chunked (a list on the stack)
        pha
        lda #1
        pha                     ; 1,s: items so far (not yet in it)
@more:  jsr lx_next
        jsr cp_starts
        bcc @end
        lda #0
        jsr cp_expr
        lda 3,s                 ; (past CP_CHUNK: into a list, as cp_items)
        beq @count
        lda #OP_LIST_APPEND
        ldx #0
        jsr cp_emit_op8
        lda #-1
        jsr cp_stack
        bra @sep
@count: lda 1,s
        inc a
        sta 1,s
        cmp #CP_CHUNK
        bcc @sep
        tax
        lda #OP_BUILD_LIST
        jsr cp_emit_op16
        lda #1-CP_CHUNK
        jsr cp_stack
        lda #1
        sta 3,s
@sep:   lda tk
        cmp #T_COMMA
        beq @more
@end:   lda 3,s
        beq @plain
        pla
        pla
        lda #OP_LIST_TO_TUPLE
        jmp cp_emit
@plain: lda 1,s
        tax
        lda #OP_BUILD_TUPLE
        jsr cp_emit_op16
        pla
        eor #$FFFF
        inc a
        inc a
        jsr cp_stack
        pla
        rts

; What is inside x[...]: an expression list, or a slice, start:stop or
; start:stop:step, each part optional (None), built by BUILD_SLICE.
; Entry A16 I16; exit A16 I16, at the ']'.
cp_subscript:
        lda tk
        cmp #T_COLON
        beq @nostart
        lda #0
        jsr cp_expr
        lda tk
        cmp #T_COLON
        beq @slice
        jmp cp_exprlist_more
@nostart:
        jsr cp_none
@slice: jsr lx_next             ; past the ':'
        lda tk
        cmp #T_RBRACK
        beq @nostop
        cmp #T_COLON
        beq @nostop
        lda #0
        jsr cp_expr
        bra @step
@nostop:
        jsr cp_none
@step:  ldx #2
        lda tk
        cmp #T_COLON
        bne @build
        jsr lx_next
        ldx #2
        lda tk
        cmp #T_RBRACK
        beq @build              ; start:stop: has no step either
        lda #0
        jsr cp_expr
        ldx #3
@build: phx
        lda #OP_BUILD_SLICE
        jsr cp_emit
        pla
        jsr cp_emit
        eor #$FFFF              ; the parts become one
        inc a
        inc a
        jmp cp_stack

; Load None.
; Entry A16 I16; exit A16 I16.
cp_none:
        lda #C_NONE
        sta t0
        stz t0+2
        jmp cp_load_const

; Carry set when the token can start an expression.
; Entry A16 I16; exit A16 I16. A, X clobbered.
cp_starts:
        lda tk
        ldx #$0000
@l:     cmp cp_starters,x
        beq @yes
        inx
        inx
        cpx #cp_starters_end-cp_starters
        bne @l
        clc
        rts
@yes:   sec
        rts
cp_starters:
        .word T_INT, T_STR, T_NAME, T_LPAR, T_LBRACK, T_LBRACE, T_MINUS
        .word T_PLUS, T_KW+KW_NOT, T_KW+KW_NONE, T_KW+KW_TRUE, T_KW+KW_FALSE
        .word T_TILDE, T_KW+KW_LAMBDA, T_FSTR
cp_starters_end:

; SyntaxError: invalid syntax.
cp_syntax:
        ldx #ec_syntax & $FFFF
        jml ts_raise_fc_l

; tk_val = -tk_val (a literal after unary minus).
; Entry A16 I16; exit A16 I16. A clobbered.
cp_negate_val:
        lda #$0000
        sec
        sbc tk_val
        sta tk_val
        lda #$0000
        sbc tk_val+2
        sta tk_val+2
        rts

; Load the int constant tk_val (in range: the lexer checked).
; Entry A16 I16; exit A16 I16.
cp_int_const:
        lda tk_val
        sec
        rol a
        sta t0
        lda tk_val+2
        rol a
        sta t0+2
; Load the int constant t0, as a member of a run of them (cp_fold).
; Entry A16 I16; exit A16 I16.
cp_load_kint:
        lda cu_code             ; right after the run: one more in it
        cmp f:cp_kr1
        beq @in
        sta f:cp_kr0
@in:    jsr cp_load_const
        lda cu_code
        sta f:cp_kr1
        rts

; ---- constant folding --------------------------------------------------
; Int operators on int literals fold at compile time, as CPython's AST
; optimizer folds them (then {8 + 0, 1 << 6} is a constant set, in
; CPython's order). With no tree, the operands are found in the code:
; cp_kr0..cp_kr1 is a run of LOAD_CONSTs of ints, each loaded as a whole
; operand (cp_load_kint). When the run ends where the code does, the
; operand just compiled is its last constant: every construct whose code
; ends with a subexpression's (and, or, if-else, chained comparisons)
; patches a jump there, which ends the run (cp_patch), and every other
; one emits its own opcode after it. An operation that would raise is
; left for run time (seam.s ts_fold_l), as CPython leaves it.

; Emit BINARY A, or fold it when both operands are in the run.
; Entry A16 I16; exit A16 I16.
cp_fold_binary:
        pha
        lda cu_code
        cmp f:cp_kr1
        bne @emit
        sec
        sbc #6
        bcc @emit
        cmp f:cp_kr0
        bcc @emit
        pha                     ; 1,s: the left operand's code
        clc
        adc #3
        tax
        jsr cp_kcell
        lda t0
        sta t1
        lda t0+2
        sta t1+2
        lda 1,s
        tax
        jsr cp_kcell
        lda 3,s
        jsl ts_fold_l
        plx
        bcs @emit
        stx cu_code             ; the result replaces both
        txa
        sta f:cp_kr1
        lda #-2
        jsr cp_stack
        pla
        jmp cp_load_r0
@emit:  pla
        jmp cp_emit_binary

; Emit opcode X (NEG, POS, INVERT), or fold its operation A (FO_*) when
; its operand is in the run.
; Entry A16 I16; exit A16 I16.
cp_fold_unary:
        phx
        pha
        lda cu_code
        cmp f:cp_kr1
        bne @emit
        sec
        sbc #3
        cmp f:cp_kr0
        bcc @emit
        pha                     ; 1,s: the operand's code
        tax
        jsr cp_kcell
        lda 3,s
        jsl ts_fold_l
        plx
        bcs @emit
        stx cu_code             ; the result replaces it
        txa
        sta f:cp_kr1
        lda #-1
        jsr cp_stack
        pla
        pla
        bra cp_load_r0
@emit:  pla
        pla
        jmp cp_emit

; Load r0, the folded constant.
; Entry A16 I16; exit A16 I16.
cp_load_r0:
        lda r0
        sta t0
        lda r0+2
        sta t0+2
        jmp cp_load_kint

; t0 = the constant the LOAD_CONST at code offset X loads.
; Entry A16 I16; exit A16 I16. A, X clobbered.
cp_kcell:
        lda f:cp_code+1,x
        asl a
        asl a
        clc
        adc cu_k0
        tax
        lda f:cp_consts & $FF0000,x
        sta t0
        lda f:(cp_consts & $FF0000)+2,x
        sta t0+2
        rts

; No run of constants (the code before here is not a lone operand).
; Entry A16 I16; exit A16 I16. A clobbered.
cp_kr_clear:
        lda #$FFFF
        sta f:cp_kr1
        rts

; ---- names ---------------------------------------------------------------

; Load the name with index A.
; Entry A16 I16; exit A16 I16.
cp_load_name:
        cmp #KW_N+BI_SUPER      ; super in a function in a class: it needs
        bne @ns                 ; the class's __class__ cell (U5)
        jsr cp_super_cell
        lda #KW_N+BI_SUPER
@ns:    jsr cp_cmap_find        ; a comprehension's hidden local?
        bcc @named
        lda #OP_LOAD_FAST
        jsr cp_emit_op16
        lda #1
        jmp cp_stack
@named: pha
        jsr cp_fixup
        pla
        tax
        lda #OP_LOAD_GLOBAL
        jsr cp_emit_op16
        lda #1
        jmp cp_stack

; Store to the name with index A (in a function, that makes it local).
; Entry A16 I16; exit A16 I16.
cp_store_name:
        tax                     ; a comprehension's target: a hidden local
        lda f:cp_cbind
        beq @named
        txa
        jsr cp_cmap_bind
        lda #OP_STORE_FAST
        jsr cp_emit_op16
        lda #-1
        jmp cp_stack
@named: txa
        pha
        ldx cu_kind
        cpx #CU_FUNC
        bne @emit
        jsr cp_find_local
        bcs @emit
        lda 1,s
        jsr cp_is_global
        bcs @emit
        ora #$8000              ; (nonlocal: not a local either)
        jsr cp_is_global
        bcs @emit
        and #$3FFF
        jsr cp_add_local
@emit:  lda 1,s
        jsr cp_fixup
        plx
        lda #OP_STORE_GLOBAL
        jsr cp_emit_op16
        lda #-1
        jmp cp_stack

; Delete the name with index A (in a function, that makes it local too).
; Entry A16 I16; exit A16 I16.
cp_del_name:
        pha
        ldx cu_kind
        cpx #CU_FUNC
        bne @emit
        jsr cp_find_local
        bcs @emit
        lda 1,s
        jsr cp_is_global
        bcs @emit
        ora #$8000              ; (nonlocal: not a local either)
        jsr cp_is_global
        bcs @emit
        and #$3FFF
        jsr cp_add_local
@emit:  lda 1,s
        jsr cp_fixup
        plx
        lda #OP_DELETE_GLOBAL
        jmp cp_emit_op16

; In a function, list the name reference about to be emitted (name A).
; Entry A16 I16; exit A16 I16. A, X clobbered.
cp_fixup:
        ldx cu_kind
        cpx #CU_FUNC
        beq @fn
        cpx #CU_CLASS           ; (a class body: closures.s makes them
        beq @fn                 ; its namespace's)
        pha                     ; (or in a pause's frame: trys.s)
        lda f:cp_frame+2
        tax
        pla
        cpx #0
        beq @x
@fn:    ldx cu_fix
        cpx #CP_FIXUPS_END
        bcs @full
        sta f:(cp_fixups & $FF0000)+2,x
        lda cu_code
        sta f:cp_fixups & $FF0000,x
        inx
        inx
        inx
        inx
        stx cu_fix
@x:     rts
@full:  jmp cp_toolong

; Carry set when name A is a local of this unit; then X = its slot.
; Entry A16 I16; exit A16 I16. A preserved, Y clobbered.
cp_find_local:
        ldx cu_loc0
        ldy #$0000
@l:     cpy cu_nloc
        beq @no
        cmp f:cp_locals & $FF0000,x
        beq @yes
        inx
        inx
        iny
        bra @l
@yes:   tyx
        sec
        rts
@no:    clc
        rts

; Add name A as the next local of this unit.
; Entry A16 I16; exit A16 I16. A, X clobbered.
cp_add_local:
        pha
        lda cu_nloc
        cmp #255
        bcs @many
        asl a
        clc
        adc cu_loc0
        tax
        cpx #CP_LOCALS_END
        bcs @full
        pla
        sta f:cp_locals & $FF0000,x
        inc cu_nloc
        rts
@many:  ldx #ec_locals & $FFFF
        jml ts_raise_fc_l
@full:  jmp cp_toolong

; ---- emitting -------------------------------------------------------------

; Emit the byte in A.
; Entry A16 I16; exit A16 I16. A preserved, X clobbered.
cp_emit:
        ldx cu_code             ; (the line marks are above it: cp_line)
        pha
        txa
        cmp f:ln_top
        pla
        bcc @fits
        jmp cp_toolong
@fits:
        M8
        sta f:cp_code,x
        M16
        inc cu_code
        rts

; Mark that the code from here on is line lx_tokl's, for the unit's line
; table (cp_finish): a stack of marks (code offset, line) down from
; CP_CODE_END (ln_top; each unit's from ln_base[cp_lvl]). Nothing new
; when the unit's last mark has that line; a last mark with no code
; after it takes the new line instead.
; Entry A16 I16; exit A16 I16. A, X clobbered.
cp_line:
        lda f:cp_lvl
        asl a
        tax
        lda f:ln_base,x
        cmp f:ln_top
        beq @push               ; none yet in this unit
        lda f:ln_top
        tax
        lda f:cp_code & $FF0000,x
        cmp #$FFFF
        beq @push               ; (an exception entry: trys.s cp_ex_add)
        lda f:(cp_code & $FF0000)+2,x
        cmp f:lx_tokl
        beq @x                  ; the same line
        lda f:cp_code & $FF0000,x
        cmp cu_code
        bne @push
        lda f:lx_tokl           ; no code since: this line instead
        sta f:(cp_code & $FF0000)+2,x
@x:     rts
@push:  lda f:ln_top
        sec
        sbc #4
        cmp cu_code             ; (room above the code?)
        bcc @full
        sta f:ln_top
        tax
        lda cu_code
        sta f:cp_code & $FF0000,x
        lda f:lx_tokl
        sta f:(cp_code & $FF0000)+2,x
        rts
@full:  jmp cp_toolong

; Emit opcode A with the 16-bit operand X. Returns A = where the operand is.
; Entry A16 I16; exit A16 I16. X clobbered.
cp_emit_op16:
        phx
        jsr cp_emit
        lda cu_code
        pha
        lda 3,s
        jsr cp_emit
        xba
        jsr cp_emit
        pla
        plx
        rts

; Emit JUMP back to A (a cp_code offset).
; Entry A16 I16; exit A16 I16. A, X clobbered.
cp_jump_back:
        sec
        sbc cu_code0
        tax
        lda #OP_JUMP
        jmp cp_emit_op16

; Emit BINARY with operation A.
; Entry A16 I16; exit A16 I16.
cp_emit_binary:
        pha
        lda #OP_BINARY
        jsr cp_emit
        pla
        jsr cp_emit
        lda #-1
        jmp cp_stack

; Make the jump chain starting at operand A land here.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
cp_patch_here:
        ldy cu_code
; ...or at Y. (Code ending in a jump target is no lone constant: cp_fold.)
cp_patch:
        pha
        jsr cp_kr_clear
        pla
@l:     cmp #$FFFF
        beq @x
        tax
        lda f:cp_code,x         ; the next link
        pha
        tya
        sec                     ; operands are relative to the unit's code
        sbc cu_code0
        sta f:cp_code,x
        pla
        bra @l
@x:     rts

; Adjust the stack depth by A (signed), remembering the deepest.
; Entry A16 I16; exit A16 I16. A clobbered.
cp_stack:
        clc
        adc cu_depth
        sta cu_depth
        cmp cu_max
        bcc @x
        beq @x
        sta cu_max
@x:     rts

; Constant t0 -> load it.
; Entry A16 I16; exit A16 I16.
cp_load_const:
        jsr cp_add_const
        tax
        lda #OP_LOAD_CONST
        jsr cp_emit_op16
        lda #1
        jmp cp_stack

; Constant t0 -> A = its index in this unit (immediates and ints are shared).
; Entry A16 I16; exit A16 I16. X, Y clobbered.
cp_add_const:
        lda t0
        lsr a
        bcs @look
        lda t0+2
        beq @look
        jmp cp_kadd             ; a heap object: always a new constant
@look:  lda t0                  ; an immediate: its slot in cp_kh, the
        lsr a                   ; cell's bits folded (T6a U9: a search of
        eor t0+2                ; the unit's constants was quadratic)
        and #CP_KH_N-1
        asl a
        tax
        phx                     ; (1,s: its slot)
        lda f:cp_kh,x           ; where it went last: this unit's, and it?
        sec
        sbc cu_k0
        bcc @miss
        bit #$0003
        bne @miss
        lsr a
        lsr a
        cmp cu_nk
        bcs @miss
        tay                     ; (Y: its index)
        lda f:cp_kh,x
        tax
        lda f:cp_consts & $FF0000,x
        cmp t0
        bne @miss
        lda f:(cp_consts & $FF0000)+2,x
        cmp t0+2
        bne @miss
        plx
        tya
        rts
@miss:  jsr cp_kadd             ; (a collision only stores it twice)
        ply
        pha
        txa
        tyx
        sta f:cp_kh,x
        pla
        rts

; A = the index of t0, a new constant; X = its place in cp_consts.
; Entry A16 I16; exit A16 I16.
cp_kadd:
        lda cu_nk
        asl a
        asl a
        clc
        adc cu_k0
        bcs cp_toolong
        cmp #$FFFC
        bcs cp_toolong
        tax
        lda t0
        sta f:cp_consts & $FF0000,x
        lda t0+2
        sta f:(cp_consts & $FF0000)+2,x
        lda cu_nk
        inc cu_nk
        rts

; MemoryError: the program is too big for the compiler's tables.
cp_toolong:
        ldx #ec_toolong & $FFFF
        jml ts_raise_fc_l

; A = the global sites (LOAD_GLOBAL, STORE_GLOBAL) in this unit's code,
; in bank 4 (T6a U3b).
; Entry A16 I16; exit A16 I16. X clobbered.
cp_gsites:
        lda #$0000
        sta f:cp_gsn
        ldx cu_code0
@w:     cpx cu_code
        bcs @x
        lda f:cp_code,x
        and #$00FF
        cmp #OP_LOAD_GLOBAL
        beq @c
        cmp #OP_STORE_GLOBAL
        bne @n
@c:     lda f:cp_gsn
        inc a
        sta f:cp_gsn
        lda f:cp_code,x
        and #$00FF
@n:     phx
        tax
        lda op_len,x
        and #$00FF
        clc
        adc 1,s
        tax
        pla
        bra @w
@x:     lda f:cp_gsn
        rts

; The code object p0's bytecode (at cp_t, cp_n long): each LOAD_GLOBAL's
; and STORE_GLOBAL's operand, its name, becomes the offset of a slot of
; its own (from cp_gsb, GS_SIZE each; GS_*: empty, with the name), which
; modules.s's ops fill. (closures.s cp_patchfree reads a site's name
; there when it makes the site a LOAD_DEREF.)
; Entry A16 I16; exit A16 I16. A, X, Y, p2 clobbered.
cp_gslots:
        lda p0
        sta p2
        lda p0+2
        sta p2+2
        lda f:cp_gsb
        tax                     ; X: the next slot
        lda cp_t
        clc
        adc cp_n
        pha                     ; 1,s: the bytecode's end
        ldy cp_t
@w:     tya
        cmp 1,s
        bcs @x
        lda [p2],y
        and #$00FF
        cmp #OP_LOAD_GLOBAL
        beq @site
        cmp #OP_STORE_GLOBAL
        bne @n
@site:  iny                     ; its name, and the slot's offset for it
        lda [p2],y
        pha
        txa
        sta [p2],y
        phy
        txy                     ; the slot: epoch 0, nowhere, the name, no cell
        lda #$0000
        sta [p2],y
        iny
        iny
        sta [p2],y
        iny
        iny
        sta [p2],y
        iny
        iny
        lda 3,s
        sta [p2],y
        iny
        iny
        lda #$0000
        sta [p2],y
        iny
        iny
        sta [p2],y
        .assert GS_EPOCH = 0 && GS_LOC = 2 && GS_NAME = 6 && GS_CELL = 8 && GS_SIZE = 12, "cp_gslots' slot"
        ply
        pla
        dey
        txa
        clc
        adc #GS_SIZE
        tax
        lda [p2],y
        and #$00FF
@n:     phx
        tax
        lda op_len,x
        and #$00FF
        sta m0
        plx
        tya
        clc
        adc m0
        tay
        bra @w
@x:     pla
        rts

; A = this unit's CF_* flags (cp_cflags: per unit, T6a U1; they were
; cu_name's top bits, which capped a function's name at 1,024 names).
; Entry A16 I16; exit A16 I16. X clobbered.
cp_cflags_get:
        lda f:cp_lvl
        asl a
        tax
        lda f:cp_cflags,x
        rts
; This unit's flags |= A.
; Entry A16 I16; exit A16 I16. A, X clobbered.
cp_cflag_set:
        pha
        lda f:cp_lvl
        asl a
        tax
        pla
        ora f:cp_cflags,x
        sta f:cp_cflags,x
        rts

; Emit PYDONE when the unit is a Pythia EXEC's or EVAL's (CU_PYDONE).
; Entry A16 I16; exit A16 I16. A, X clobbered.
cp_pydone:
        lda f:cp_pyflag
        beq @x
        lda f:cp_frame+2        ; (in a pause's frame: its locals back
        beq @pd                 ; first, trys.s)
        lda #OP_FRAME_OUT
        jsr cp_emit
        jsr cp_bound_now
        lda cu_code
        sta f:cp_fspan+2
@pd:    lda #OP_PYDONE
        jmp cp_emit
@x:     rts

; yield [EXPRLIST], or yield from EXPR: the unit becomes a generator
; function (CF_GEN; cp_finish makes its RETURNs GENRETs). Its value is
; what the generator is sent. yield from is CPython's loop:
;       <EXPR> GET_ITER LOAD_CONST None
;   L:  SEND E  YIELD_VALUE  JUMP L
;   E:                          [the value the delegate returned]
; Entry A16 I16, tk = yield; exit A16 I16.
cp_yield:
        lda cu_kind
        cmp #CU_FUNC
        beq @fn
        ldx #ec_yieldout & $FFFF
        jml ts_raise_fc_l
@fn:    lda f:cp_cmapn          ; in a comprehension of this unit's?
        beq @gen
        tax
        lda f:cp_cmap-2,x       ; (the newest entry: slot | level << 8)
        xba
        and #$007F
        cmp f:cp_lvl
        bne @gen
        lda f:cp_ckind          ; (CPython's words: by its kind)
        ldx #ed_yieldlist & $FFFF
        cmp #CK_LIST
        beq @yr
        ldx #ed_yieldset & $FFFF
        cmp #CK_SET
        beq @yr
        ldx #ed_yielddict & $FFFF
        cmp #CK_DICT
        beq @yr
        ldx #ed_yieldgen & $FFFF
@yr:    jml ts_raise_fd_l
@gen:   lda #CF_GEN
        jsr cp_cflag_set
        jsr lx_next
        lda tk
        cmp #T_KW+KW_FROM
        beq @from
        jsr cp_starts
        bcs @val
        lda #C_NONE             ; bare yield: None
        sta t0
        stz t0+2
        jsr cp_load_const
        bra @emit
@val:   jsr cp_exprlist
@emit:  lda #OP_YIELD_VALUE     ; (-1 +1: what it is sent)
        jmp cp_emit
@from:  jsr lx_next
        lda #0
        jsr cp_expr
        lda #OP_GET_ITER
        jsr cp_emit
        lda #C_NONE
        sta t0
        stz t0+2
        jsr cp_load_const
        lda cu_code
        pha                     ; L
        lda #OP_SEND
        ldx #$FFFF
        jsr cp_emit_op16
        pha                     ; E's patch
        lda #OP_YIELD_VALUE
        jsr cp_emit
        lda 3,s
        jsr cp_jump_back
        pla
        jsr cp_patch_here
        pla
        lda #-1                 ; [it v] -> [r]
        jmp cp_stack

; Emit LOAD_CONST None; RETURN.
; Entry A16 I16; exit A16 I16.
cp_return_none:
        lda #C_NONE
        sta t0
        stz t0+2
        jsr cp_load_const
        lda #OP_RETURN
        jsr cp_emit
        lda #-1
        jmp cp_stack

; Expect token A, and move past it.
; Entry A16 I16; exit A16 I16.
cp_expect:
        cmp tk
        beq @ok
        jmp cp_syntax
@ok:    jmp lx_next

; Stop with an error before the native stack overflows.
; Entry A16 I16; exit A16 I16. A clobbered.
cp_stack_check:
        tsc
        cmp #TS_STACK_LOW
        bcc @deep
        rts
@deep:  ldx #ec_compiler_depth & $FFFF
        jml ts_raise_fc_l

; ---- units -----------------------------------------------------------------

; A = how many functions and classes enclose this unit (their units are
; saved in cp_units): the start of its __qualname__, f.<locals>.C.g.
; Entry A16 I16; exit A16 I16. X, Y clobbered.
cp_quals:
        ldy #$0000
        ldx #cp_units & $FFFF
@l:     cpx cp_us
        bcs @x
        lda f:(cp_units & $FF0000)+cu_kind-cu_first,x
        cmp #CU_FUNC
        beq @q
        cmp #CU_CLASS
        bne @n
@q:     iny
@n:     txa
        clc
        adc #cu_size
        tax
        bra @l
@x:     tya
        rts

; Write the names of the functions and classes that enclose this unit
; at [p2], 2 bytes each, the outermost first; a class's with bit 15.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
cp_put_quals:
        ldx #cp_units & $FFFF
        ldy #$0000
@l:     cpx cp_us
        bcs @x
        lda f:(cp_units & $FF0000)+cu_kind-cu_first,x
        cmp #CU_FUNC
        beq @f
        cmp #CU_CLASS
        bne @n
        lda f:(cp_units & $FF0000)+cu_name-cu_first,x
        ora #$8000              ; (a class's: no ".<locals>" after it)
        bra @put
@f:     lda f:(cp_units & $FF0000)+cu_name-cu_first,x
@put:   sta [p2],y
        iny
        iny
@n:     txa
        clc
        adc #cu_size
        tax
        bra @l
@x:     rts

        .assert (CP_UNITS_END - (cp_units & $FFFF)) / cu_size = 52, "e_nesting's 52"
; Save this unit and start a function's, right after it.
; Entry A16 I16; exit A16 I16. A, X, Y, p2 clobbered.
cp_unit_push:
        lda f:cp_lvl
        inc a
        sta f:cp_lvl
        asl a                   ; (its CF_* flags: none yet)
        tax
        lda #$0000
        sta f:cp_cflags,x
        lda cp_us
        cmp #CP_UNITS_END-cu_size
        bcc @pushok
        ldx #e_nesting & $FFFF  ; (52: the assert below)
        jml ts_raise_l
@full:  jmp cp_toolong
@pushok:
        pha                     ; (cp_us)
        lda f:ln_top            ; the blocks open here wait on the line
        sec                     ; marks' stack while it compiles, and it
        sbc f:fb_top            ; starts with none: the limit is per code
        bcc @full               ; unit, as CPython's (trys.s, #59)
        cmp cu_code
        bcc @full
        sta f:ln_top
        sta p2
        lda #^cp_code
        sta p2+2
        lda f:fb_top
        tay
@sv:    dey
        dey
        bmi @svd
        tyx
        lda f:fb_stk,x
        sta [p2],y
        bra @sv
@svd:   lda f:cp_lvl            ; its line marks start below them
        asl a                   ; (cp_line); fb_base: how many bytes
        tax                     ; they are
        lda f:ln_top
        sta f:ln_base,x
        lda f:fb_top
        sta f:fb_base,x
        lda #$0000
        sta f:fb_top
        lda #$FFFF              ; (nothing scanned in it yet)
        sta f:cp_scan,x
        lda #$0000              ; (no docstring yet)
        sta f:cp_docix,x
        pla
        sta p2
        lda #^cp_units
        sta p2+2
        ldx #$0000
@l:     txy
        lda cu_first,x
        sta [p2],y
        inx
        inx
        cpx #cu_size
        bcc @l
        lda cp_us
        clc
        adc #cu_size
        sta cp_us
        lda cu_code             ; the new unit follows the old one
        sta cu_code0
        lda cu_nk
        asl a
        asl a
        clc
        adc cu_k0
        sta cu_k0
        stz cu_nk
        lda cu_fix
        sta cu_fix0
        lda cu_nloc
        asl a
        clc
        adc cu_loc0
        sta cu_loc0
        stz cu_nloc
        lda cu_nglob
        asl a
        clc
        adc cu_glob0
        sta cu_glob0
        stz cu_nglob
        stz cu_nargs
        stz cu_depth
        stz cu_max
        lda #$FFFF
        sta cu_brk
        sta cu_cont
        lda #CU_FUNC
        sta cu_kind
        jmp cp_line             ; (its first line: the def's, a lambda's)

; The unit's line table (CO_LINES, from its marks: cp_line): with A = 0,
; A = its size in bytes; with A = 1, it is also written at [p2]. An
; offset step over 255 takes steps of 255 first; a line step past a
; signed byte takes steps with no offset after.
; Entry A16 I16; exit A16 I16. A, X, Y, t0-t3, m0, m1 clobbered.
cp_lines:
        sta m0                  ; 0: count, 1: write too
        stz t2                  ; entries so far
        stz t0                  ; the offset so far
        lda f:cp_lvl
        asl a
        tax
        lda f:ln_base,x
        sta t3                  ; the next mark is just below t3
        cmp f:ln_top
        bne @first
        lda f:lx_tokl           ; no marks: one line for all
        bra @fl
@first: sec
        sbc #4
        tax
        lda f:(cp_code & $FF0000)+2,x
@fl:    sta t1                  ; the line so far: the first
        ldx m0
        beq @m
        ldy #2
        sta [p2],y
@m:     ldy t2                  ; (Y: where the next entry goes)
        tya
        asl a
        adc #4
        tay
        lda t3
        cmp f:ln_top
        beq @end
        tax
        lda f:(cp_code & $FF0000)-2,x
        cmp #$FFFF
        bne @mark
        txa                     ; an exception entry (trys.s): not a line
        sec
        sbc #12
        sta t3
        bra @m
@mark:  txa
        sec
        sbc #4
        sta t3
        tax
        lda f:cp_code & $FF0000,x
        sec
        sbc cu_code0
        pha                     ; (its offset)
        sec
        sbc t0
        sta m1                  ; the offset's step
        pla
        sta t0
        lda f:(cp_code & $FF0000)+2,x
        pha
        sec
        sbc t1
        sta m1+2                ; the line's step (signed)
        pla
        sta t1
@off:   lda m1                  ; steps of 255 first, the line kept
        cmp #256
        bcc @ln
        sbc #255
        sta m1
        lda #$00FF
        jsr @ent
        bra @off
@ln:    jsr @clamp              ; the offset's rest, the line's first part
        xba
        ora m1
        jsr @ent
@more:  lda m1+2                ; the line's rest, at no offset
        beq @m
        jsr @clamp
        xba
        jsr @ent
        bra @more
@end:   ldx m0
        beq @size
        lda t2
        sta [p2]
@size:  lda t2
        asl a
        clc
        adc #4
        rts
; An entry A at Y.
@ent:   ldx m0
        beq @cnt
        sta [p2],y
@cnt:   iny
        iny
        inc t2
        rts
; A = the part of the line step m1+2 that fits a signed byte (as a
; byte), taken from it.
@clamp: lda m1+2
        cmp #$8000
        bcs @cneg
        cmp #128
        bcc @cfit
        lda #127
        bra @cfit
@cneg:  cmp #$FF80
        bcs @cfit
        lda #$FF80
@cfit:  pha
        eor #$FFFF
        sec
        adc m1+2
        sta m1+2
        pla
        and #$00FF
        rts

; Back to the saved unit.
; Entry A16 I16; exit A16 I16. A, X, Y, p2 clobbered.
cp_unit_pop:
        jsr cp_kr_clear         ; (the nested unit's code is gone)
        lda f:cp_lvl            ; (and its line marks; the blocks open
        asl a                   ; around it come back from their stack,
        tax                     ; and the line marks above them are the
        lda f:ln_base,x         ; unit's again)
        sta p2
        lda #^cp_code
        sta p2+2
        lda f:fb_base,x
        sta f:fb_top
        tay
        clc
        adc p2
        sta f:ln_top
@rs:    dey
        dey
        bmi @rsd
        tyx
        lda [p2],y
        sta f:fb_stk,x
        bra @rs
@rsd:
        lda f:cp_lvl
        dec a
        sta f:cp_lvl
        lda cp_us
        sec
        sbc #cu_size
        sta cp_us
        sta p2
        lda #^cp_units
        sta p2+2
        ldx #$0000
@l:     txy
        lda [p2],y
        sta cu_first,x
        inx
        inx
        cpx #cu_size
        bcc @l
        rts

; End the unit: make its names local or global, then build its code
; object (layout: defs.s CO_*; then the constants, the local names, the
; bytecode). Returns p0 = the code object.
; Entry A16 I16; exit A16 I16. A, X, Y, p1, p2 clobbered.
cp_finish:
        jsr cp_jumpback         ; (closures.s)
        jsr cp_genret           ; (closures.s)
        lda #$0000              ; (a module has no cells or free names, or
        sta f:cp_nf             ; parameters)
        sta f:cp_nc
        lda cu_kind
        cmp #CU_FUNC
        beq @fn
        cmp #CU_CLASS
        beq @fn
        lda #$0000
        sta f:cp_posonly
        lda f:cp_frame+2        ; (in a pause's frame: its locals, too)
        beq @size
@fn:
        jsr cp_resolve          ; its names: local, cell, free, global
@size:  jsr cp_quals             ; bytecode offset = CO_CONSTS + 4k + 2l
        sta cp_t                ; + 2q + 4f + 2c (q: the functions around
        lda cu_nk               ; it, f its free names, c its cells)
        asl a
        clc
        adc cu_nloc
        adc cp_t
        adc f:cp_nf
        asl a
        adc f:cp_nc
        adc #CO_CONSTS
        sta cp_t
        lda #0                  ; the line and exception tables' size
        jsr cp_lines
        sta f:ln_n
        lda #0
        jsr cp_extab            ; (trys.s)
        clc
        adc f:ln_n
        sta f:ln_n
        lda cu_code
        sec
        sbc cu_code0
        sta cp_n                ; bytecode length
        clc
        adc cp_t
        bcs @big2
        adc f:ln_n              ; then the line table, and the exception
        bcs @big2               ; table
        adc #3
        bcs @big2
        and #$FFFC
        sta f:cp_gsb            ; then a slot per global site (T6a U3b)
        jsr cp_gsites
        sta f:cp_gsn
        asl a                   ; (GS_SIZE: 12)
        asl a
        pha
        asl a
        clc
        adc 1,s
        sta 1,s
        pla
        .assert GS_SIZE = 12, "cp_finish's slot arithmetic"
        clc
        adc f:cp_gsb
        bcs @big2
        cmp #HEAP_BANK_END+1
        bcs @big2
        ldx cu_max              ; stack: the deepest, plus cells to spare
        cpx #256-CO_SPARE-1     ; (in a byte: CO_STACK)
        bcc @nb
        ldx #ec_stackcells & $FFFF
        jml ts_raise_fc_l
@big2:  jmp cp_toolong
@nb:
        ldx #TY_CODE
        jsl ts_alloc_l
        jsr cp_cflags_get       ; (its CF_*: CO_FLAGS below)
        pha
        M8
        ldy #CO_VERSION
        lda #TS_BC_VERSION
        sta [p0],y
        iny
        lda cu_nargs
        sta [p0],y
        iny
        lda cu_nloc
        sta [p0],y
        iny
        lda cu_max
        clc
        adc #CO_SPARE
        sta [p0],y
        ldy #CO_KWONLY
        lda cu_nargs+1
        sta [p0],y
        iny
        lda 1,s                 ; CO_FLAGS
        bit ts_flags            ; (TSF_DRIVER: the driver's code)
        bpl @nd
        ora #CF_DRIVER
@nd:    sta [p0],y
        M16
        pla                     ; (cp_cflags_get's)
        lda f:cp_nf             ; CO_NFREE << 8 | CO_NCELL
        xba
        ora f:cp_nc
        lsr a
        and #$7F7F
        ldy #CO_NCELL
        sta [p0],y
        jsr cp_quals
        ldy #CO_NQUAL
        sta [p0],y
        M8
        lda f:cp_posonly        ; CO_POSONLY
        iny
        sta [p0],y
        M16
        ldy #CO_BCLEN
        lda cp_n
        sta [p0],y
        ldy #CO_NAME
        ldx cu_kind
        lda #$0000              ; (module code: 0, as CO_NAME says)
        cpx #CU_FUNC
        beq @named
        cpx #CU_CLASS
        bne @noname
@named: lda cu_name
        asl a
        asl a
        ora #$0002
@noname:
        sta [p0],y
        ldy #CO_NAME+2
        lda #$0000
        sta [p0],y
        ldy #CO_GSL             ; where its slots are (T6a U3b)
        lda f:cp_gsb
        sta [p0],y
        iny
        iny
        lda #$0000
        sta [p0],y
        ldy #CO_GLOBALS         ; its module's dict: the compile's argument
        lda f:cp_gd             ; (every unit in it, T6a U2)
        sta [p0],y
        iny
        iny
        lda f:cp_gd+2
        sta [p0],y
        ldy #CO_NCONSTS
        lda cu_nk
        sta [p0],y
        ldy #CO_BC
        lda cp_t
        sta [p0],y
        lda p0                  ; the constants
        clc
        adc #CO_CONSTS
        sta p2
        lda p0+2
        sta p2+2
        lda cu_k0
        sta p1
        lda #^cp_consts
        sta p1+2
        lda cu_nk
        asl a
        asl a
        jsl ts_copy_l
        lda cu_nk               ; the local names
        asl a
        asl a
        clc
        adc p2
        sta p2
        lda cu_loc0
        sta p1
        lda #^cp_locals
        sta p1+2
        lda cu_nloc
        asl a
        jsl ts_copy_l
        lda cu_nloc             ; the enclosing functions' names
        asl a
        clc
        adc p2
        sta p2
        jsr cp_put_quals
        jsr cp_quals            ; the free names, each with $FFFF (its cell's
        asl a                   ; slot in the enclosing frames: not known
        clc                     ; yet)
        adc p2
        sta p2
        ldx #$0000
        ldy #$0000
@ft:    txa
        cmp f:cp_nf
        bcs @cells
        lda f:cp_fnames,x
        and #$3FFF
        sta [p2],y
        iny
        iny
        lda #$FFFF
        sta [p2],y
        iny
        iny
        inx
        inx
        bra @ft
@cells: tya                     ; the cells' slots
        clc
        adc p2
        sta p2
        lda #cp_fcells & $FFFF
        sta p1
        lda #^cp_fcells
        sta p1+2
        lda f:cp_nc
        jsl ts_copy_l
        lda p0                  ; the bytecode
        clc
        adc cp_t
        sta p2
        lda cu_code0
        sta p1
        lda #^cp_code
        sta p1+2
        lda cp_n
        jsl ts_copy_l
        jsr cp_gslots           ; (each global site's slot: T6a U3b)
        lda cp_t                ; the line table, after the bytecode
        clc
        adc cp_n
        ldy #CO_LINES
        sta [p0],y
        clc
        adc p0
        sta p2
        lda p0+2
        sta p2+2
        lda #1
        jsr cp_lines
        clc                     ; the exception table, after it
        ldy #CO_LINES
        adc [p0],y
        ldy #CO_EXTAB
        sta [p0],y
        clc
        adc p0
        sta p2
        lda #1
        jmp cp_extab
@big:   jmp cp_toolong


; ---- import (T6a U6) --------------------------------------------------------------

; import a.b.c [as d], ...: <imp>('a.b.c', None, 0), its top module, bound
; to a; with as, <imp>('a.b.c', None, 1), the module named, bound to d
; (modules.s bi_imp, prelude <import>).
; Entry A16 I16, tk = import; exit A16 I16.
cp_import:
        jsr lx_next
@one:   jsr cp_dotted           ; A: its first name
        pha                     ; (1,s: the name it binds)
        lda #C_BUILTIN+4*BI_IMP
        jsr cp_const_imm
        jsr cp_dotted_str
        lda #C_NONE
        jsr cp_const_imm
        lda tk
        cmp #T_KW+KW_AS
        bne @top
        jsr lx_next
        lda tk
        cmp #T_NAME
        beq @as
        jmp cp_syntax
@as:    lda tk_val
        sta 1,s
        jsr lx_next
        lda #1<<1|1             ; (mode 1)
        bra @call
@top:   lda #0<<1|1             ; (mode 0)
@call:  jsr cp_const_imm
        jsr cp_call3
        pla
        jsr cp_store_name
        lda tk
        cmp #T_COMMA
        bne @x
        jsr lx_next
        bra @one
@x:     rts

; from a.b import x [as y], ... (or in brackets): <imp>('a.b', ('x', ...),
; 2), a tuple of their values, unpacked into the names. from a.b import *:
; <impstar>(<imp>('a.b', None, 3)), at module level only (3: the module,
; a package's __all__'s submodules imported first: U7b).
; Entry A16 I16, tk = from; exit A16 I16.
cp_from:
        jsr lx_next
        lda tk
        cmp #T_DOT              ; (a relative import: a deviation)
        bne @abs
        ldx #ed_relimport & $FFFF
        jml ts_raise_fd_l
@abs:   jsr cp_dotted
        lda tk
        cmp #T_KW+KW_IMPORT
        beq @imp
        jmp cp_syntax
@imp:   jsr lx_next
        lda tk
        cmp #T_STAR
        bne @names
        lda cu_kind             ; (module level: a module's, the REPL's)
        cmp #CU_FUNC
        beq @staro
        cmp #CU_CLASS
        bne @star
@staro: ldx #ed_importstar & $FFFF
        jml ts_raise_fd_l
@star:  jsr lx_next
        lda #C_BUILTIN+4*BI_IMPSTAR
        jsr cp_const_imm
        lda #C_BUILTIN+4*BI_IMP
        jsr cp_const_imm
        jsr cp_dotted_str
        lda #C_NONE
        jsr cp_const_imm
        lda #3<<1|1
        jsr cp_const_imm
        jsr cp_call3
        lda #OP_CALL
        ldx #1
        jsr cp_emit_op8
        lda #-1
        jsr cp_stack
        lda #OP_POP_TOP
        jsr cp_emit
        lda #-1
        jmp cp_stack
@names: lda tk                  ; (in brackets?)
        cmp #T_LPAR
        bne @nb
        jsr lx_next
        lda #$0001
        bra @nb1
@nb:    lda #$0000
@nb1:   pha                     ; 1,s: in brackets
        lda #C_BUILTIN+4*BI_IMP
        jsr cp_const_imm
        jsr cp_dotted_str
        lda #$0000
        sta f:cp_imc
@nm:    lda tk                  ; a name: its str, and the name it binds
        cmp #T_NAME
        beq @nm1
        jmp cp_syntax
@nm1:   lda f:cp_imc
        cmp #CP_IM_MAX*2
        bcc @room
        jmp cp_syntax
@room:  tax
        lda tk_val
        sta f:cp_imt,x
        jsr cp_name_const
        jsr lx_next
        lda tk
        cmp #T_KW+KW_AS
        bne @next
        jsr lx_next
        lda tk
        cmp #T_NAME
        beq @asn
        jmp cp_syntax
@asn:   lda f:cp_imc
        tax
        lda tk_val
        sta f:cp_imt,x
        jsr lx_next
@next:  lda f:cp_imc
        inc a
        inc a
        sta f:cp_imc
        lda tk
        cmp #T_COMMA
        bne @end
        jsr lx_next
        lda 1,s                 ; (a comma last: only in brackets)
        beq @nm
        lda tk
        cmp #T_RPAR
        bne @nm
@end:   pla
        beq @tuple
        lda #T_RPAR
        jsr cp_expect
@tuple: lda f:cp_imc            ; their strs as a tuple, mode 2
        lsr a
        pha
        tax
        lda #OP_BUILD_TUPLE
        jsr cp_emit_op16
        lda #1
        sec
        sbc 1,s
        jsr cp_stack
        lda #2<<1|1
        jsr cp_const_imm
        jsr cp_call3
        lda 1,s                 ; the values, into the names
        tax
        lda #OP_UNPACK_SEQUENCE
        jsr cp_emit_op16
        pla
        dec a
        jsr cp_stack
        ldx #$0000
@st:    txa
        cmp f:cp_imc
        bcs @x
        phx
        lda f:cp_imt,x
        jsr cp_store_name
        plx
        inx
        inx
        bra @st
@x:     rts

; a.b.c: its names into cp_imb (cp_imn bytes); A = the first.
; Entry A16 I16; exit A16 I16. A, X clobbered.
cp_dotted:
        lda #$0000
        sta f:cp_imn
@n:     lda tk
        cmp #T_NAME
        beq @nm
@syn:   jmp cp_syntax
@nm:    lda f:cp_imn
        cmp #CP_IM_MAX*2
        bcs @syn
        tax
        lda tk_val
        sta f:cp_imb,x
        inx
        inx
        txa
        sta f:cp_imn
        jsr lx_next
        lda tk
        cmp #T_DOT
        bne @x
        jsr lx_next
        bra @n
@x:     lda f:cp_imb
        rts

; LOAD_CONST the str "a.b.c" of cp_imb's names.
; Entry A16 I16; exit A16 I16.
cp_dotted_str:
        lda #$FFFF              ; (its length: theirs, a dot between)
        pha
        ldx #$0000
@l:     txa
        cmp f:cp_imn
        bcs @len
        phx
        lda f:cp_imb,x
        jsr cp_nmtext
        lda f:nm_text,x
        and #$00FF
        sec
        adc 3,s
        sta 3,s
        plx
        inx
        inx
        bra @l
@len:   pla
        jsl str_new_l           ; p0: the str
        ldy #6
        ldx #$0000
@c:     txa
        cmp f:cp_imn
        bcs @done
        phx
        cpx #$0000
        beq @nd
        lda #'.'
        M8
        sta [p0],y
        M16
        iny
@nd:    lda f:cp_imb,x
        jsr cp_nmtext
        lda f:nm_text,x
        and #$00FF
        sta cp_n
@ch:    lda cp_n
        beq @nx
        inx
        lda f:nm_text,x
        M8
        sta [p0],y
        M16
        iny
        dec cp_n
        bra @ch
@nx:    plx
        inx
        inx
        bra @c
@done:  lda p0
        sta t0
        lda p0+2
        sta t0+2
        jmp cp_load_const

; X = where the name A's text is in nm_text's bank (its length byte).
; Entry A16 I16; exit A16 I16. A clobbered.
cp_nmtext:
        asl a
        tax
        lda f:nm_ent,x
        tax
        rts

; LOAD_CONST the immediate cell A.
; Entry A16 I16; exit A16 I16.
cp_const_imm:
        sta t0
        stz t0+2
        jmp cp_load_const

; LOAD_CONST the str of the name A.
; Entry A16 I16; exit A16 I16.
cp_name_const:
        jsl nm_str_l
        lda r0
        sta t0
        lda r0+2
        sta t0+2
        jmp cp_load_const

; CALL 3, for <imp>'s three arguments.
; Entry A16 I16; exit A16 I16.
cp_call3:
        lda #OP_CALL
        ldx #3
        jsr cp_emit_op8
        lda #-3
        jmp cp_stack

ed_relimport: .byte "SyntaxError: relative imports aren't in Threadsnake",0
ed_importstar: .byte "SyntaxError: import * only allowed at module level",0
