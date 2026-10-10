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
BP_ADD     = 5
BP_MUL     = 6
BP_UNARY   = 7

; Compile the zero-terminated source at p1: A = CU_MODULE for a program,
; CU_SINGLE for REPL input. Returns p0 = the code object.
; Entry A16 I16; exit A16 I16. Everything but the VM registers clobbered.
cp_compile:
        sta cu_kind
        lda ts_flags
        ora #TSF_COMPILING
        sta ts_flags
        jsr lx_init
        stz cu_code0
        stz cu_code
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
        lda #$FFFF
        sta cu_brk
        sta cu_cont
        lda #cp_units & $FFFF
        sta cp_us
        jsr lx_next
@stmts: lda tk
        cmp #T_EOF
        beq @end
        jsr cp_stmt
        bra @stmts
@end:   jsr cp_return_none
        jsr cp_finish
        lda ts_flags
        and #$FFFF-TSF_COMPILING
        sta ts_flags
        rts

; ---- statements -------------------------------------------------------

; One statement.
; Entry A16 I16; exit A16 I16.
cp_stmt:
        jsr cp_stack_check
        lda tk
        cmp #T_KW+KW_IF
        bne @k1
        jmp cp_if
@k1:     cmp #T_KW+KW_WHILE
        bne @k2
        jmp cp_while
@k2:     cmp #T_KW+KW_DEF
        bne @kfor
        jmp cp_def
@kfor:  cmp #T_KW+KW_FOR
        bne @k3
        jmp cp_for
@k3:     cmp #T_INDENT
        bne @k4
        ldx #e_indent & $FFFF
        jmp ts_raise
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
        ldx #e_colon & $FFFF
        jmp ts_raise
@colon: jsr lx_next
        lda tk
        cmp #T_NEWLINE
        bne cp_simple_line
        jsr lx_next
        lda tk
        cmp #T_INDENT
        beq @block
        jsr ts_err_begin        ; IndentationError: expected an indented
        ldx #e_block & $FFFF    ; block after 'if' statement on line N
        jsr ts_puts
        ldx cp_sk
        lda cp_sk_names,x
        tax
        jsr ts_puts
        ldx #s_online & $FFFF
        jsr ts_puts
        lda cp_sl
        jsr ts_putdec
        jmp ts_err_end
@block: jsr lx_next
@l:     jsr cp_stmt
        lda tk
        cmp #T_DEDENT
        bne @l
        jmp lx_next

cp_sk_names:
        .word s_sk_if & $FFFF, s_sk_elif & $FFFF, s_sk_else & $FFFF
        .word s_sk_while & $FFFF, s_sk_def & $FFFF, s_sk_for & $FFFF
e_closure: .byte "SyntaxError: closures are not supported yet ('",1,"' is a local of an enclosing function)",0
e_block: .byte "IndentationError: expected an indented block after ",0
s_sk_if: .byte "'if' statement",0
s_sk_elif: .byte "'elif' statement",0
s_sk_else: .byte "'else' statement",0
s_sk_while: .byte "'while' statement",0
s_sk_def: .byte "function definition",0
s_sk_for: .byte "'for' statement",0
s_online: .byte " on line ",0

; One simple statement.
; Entry A16 I16; exit A16 I16.
cp_simple:
        lda tk
        cmp #T_KW+KW_PASS
        bne @nopass
        jmp lx_next
@nopass:
        cmp #T_KW+KW_BREAK
        bne @nobreak
        lda cu_cont
        cmp #$FFFF
        beq @outside
        lda #OP_JUMP            ; chained onto cu_brk
        ldx cu_brk
        jsr cp_emit_op16
        sta cu_brk
        jmp lx_next
@outside:
        ldx #e_break & $FFFF
        jmp ts_raise
@nobreak:
        cmp #T_KW+KW_CONTINUE
        bne @nocont
        lda cu_cont
        cmp #$FFFF
        bne @cont
        ldx #e_continue & $FFFF
        jmp ts_raise
@cont:  jsr cp_jump_back
        jmp lx_next
@nocont:
        cmp #T_KW+KW_GLOBAL
        bne @noglobal
        jmp cp_global
@noglobal:
        cmp #T_KW+KW_RETURN
        beq @return
        jmp cp_exprstmt
@return:
        lda cu_kind
        cmp #CU_FUNC
        beq @ret
        ldx #e_return & $FFFF
        jmp ts_raise
@ret:   jsr lx_next
        jsr cp_at_end
        bcc @value
        jmp cp_return_none
@value: jsr cp_exprlist
        lda #OP_RETURN
        jsr cp_emit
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
@name:  lda cu_nglob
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

; An expression statement, assignment (a = b = expr) or augmented
; assignment (a += expr).
; Entry A16 I16; exit A16 I16.
cp_exprstmt:
        stz cp_ntgt
@again: lda cu_code
        pha                     ; where this expression starts
        lda #$FFFF
        sta cp_bare
        jsr cp_exprlist
        pla
        sta cp_t
        lda tk
        cmp #T_ASSIGN
        beq @assign
        cmp #T_PLUSEQ
        bcc @expr
        cmp #T_PERCENTEQ+1
        bcc @aug
@expr:  lda cp_ntgt
        bne @store
        lda #OP_POP_TOP
        ldx cu_kind
        cpx #CU_SINGLE
        bne @pop
        lda #OP_PRINT_EXPR
@pop:   jsr cp_emit
        lda #-1
        jmp cp_stack
@assign:
        jsr cp_retract          ; the bare name becomes a target
        ldx cp_ntgt
        cpx #CP_MAX_TARGETS*2
        bcs @syntax
        sta cp_tgt,x
        inx
        inx
        stx cp_ntgt
        jsr lx_next
        bra @again
@store: ldx #$0000              ; value on the stack: store each target
@st:    phx
        inx
        inx
        cpx cp_ntgt
        beq @last
        lda #OP_DUP_TOP
        jsr cp_emit
        lda #1
        jsr cp_stack
@last:  plx
        lda cp_tgt,x
        phx
        jsr cp_store_name
        plx
        inx
        inx
        cpx cp_ntgt
        bne @st
        rts
@aug:   lda cp_ntgt
        bne @syntax
        jsr cp_isbare
        bcc @syntax
        lda cp_bare
        pha
        lda tk
        sec
        sbc #T_PLUSEQ
        pha
        jsr lx_next
        jsr cp_exprlist
        pla
        clc                     ; augmented: a list's += extends it in place
        adc #B_INPLACE
        jsr cp_emit_binary
        pla
        jmp cp_store_name
@syntax:
        ldx #e_assign & $FFFF
        jmp ts_raise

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
        ldx #e_assign & $FFFF
        jmp ts_raise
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
        jsr cp_suite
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
        jsr cp_target
        lda tk
        cmp #T_KW+KW_IN
        beq @back
        jmp cp_syntax
@back:  ply                     ; and on from the ':'
        plx
        pla
        jsr lx_seek
        jsr cp_suite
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

; Store the value on top of the stack to the target at tk, and move past
; it.
; Entry A16 I16; exit A16 I16.
cp_target:
        lda tk
        cmp #T_NAME
        beq @name
        ldx #e_assign & $FFFF
        jmp ts_raise
@name:  lda tk_val
        jsr cp_store_name
        jmp lx_next

; def NAME(PARAMS): suite
; Entry A16 I16, tk = def; exit A16 I16.
cp_def:
        lda #CP_SK_DEF
        jsr cp_header
        jsr lx_next
        lda tk
        cmp #T_NAME
        bne @syntax
        lda tk_val
        pha                     ; the function's name
        jsr lx_next
        lda #T_LPAR
        jsr cp_expect
        jsr cp_unit_push
        lda 1,s
        sta cu_name
@param: lda tk
        cmp #T_NAME
        bne @close
        lda tk_val
        jsr cp_find_local
        bcs @dup
        lda tk_val
        jsr cp_add_local
        inc cu_nargs
        jsr lx_next
        lda tk
        cmp #T_COMMA
        bne @close
        jsr lx_next
        bra @param
@close: lda #T_RPAR
        jsr cp_expect
        jsr cp_suite
        jsr cp_return_none
        jsr cp_finish           ; p0 = the code object
        jsr cp_unit_pop
        lda cu_kind             ; in a function, the names the nested one
        cmp #CU_FUNC            ; left global are checked at its end too
        bne @mod
        lda f:cp_freew
        sta cu_fix
@mod:
        lda p0
        sta t0
        lda p0+2
        sta t0+2
        jsr cp_add_const
        tax
        lda #OP_MAKE_FUNCTION
        jsr cp_emit_op16
        lda #1
        jsr cp_stack
        pla
        jmp cp_store_name
@dup:   lda tk_val
        sta err_name
        ldx #e_dupparam & $FFFF
        jmp ts_raise
@syntax:
        jmp cp_syntax

; ---- expressions --------------------------------------------------------

; An expression of operators binding at least as tightly as A.
; Entry A16 I16; exit A16 I16.
cp_expr:
        pha                     ; 1,s: the binding power wanted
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
        ldx #BP_CMP
        cmp #T_EQ
        bcc @done
        cmp #T_GE+1
        bcc @infix
@done:  pla
        rts
@infix: txa
        cmp 1,s
        bcc @done               ; binds too loosely for here
        cmp #BP_CMP
        beq @cmp
        cmp #BP_AND+1
        bcc @logic
        ; + - * // %
        inc a
        pha                     ; the right side binds tighter
        lda tk
        sec
        sbc #T_PLUS
        pha
        jsr lx_next
        lda 3,s
        jsr cp_expr
        pla
        jsr cp_emit_binary
        pla
        bra @loop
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

; A comparison, maybe chained (a < b < c is a < b and b < c, with b
; evaluated once). The left side is on the stack.
; Entry A16 I16, tk = the operator; exit A16 I16.
cp_compare:
        lda #$FFFF
        pha                     ; 3,s: the chain of jumps to the cleanup
        lda tk
        sec
        sbc #T_PLUS
        pha                     ; 1,s: the operator
        jsr lx_next
        lda #BP_CMP+1
        jsr cp_expr
@next:  lda tk                  ; chained?
        cmp #T_EQ
        bcc @last
        cmp #T_GE+1
        bcs @last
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
        lda tk
        sec
        sbc #T_PLUS
        pha                     ; the next operator
        jsr lx_next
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
        lda tk_val
        sta t0
        lda tk_val+2
        sta t0+2
        jsr cp_load_const
        jsr lx_next
        brl cp_postfix
@notstr:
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
        bra cp_postfix
@k3:     cmp #T_LPAR
        bne @k3b
        jsr lx_next
        lda #T_RPAR             ; (a) groups; (), (a,) and (a, b) are tuples
        ldx #OP_BUILD_TUPLE
        jsr cp_items
        bra cp_postfix
@k3b:   cmp #T_LBRACK
        bne @k4
        jsr lx_next
        lda #T_RBRACK           ; [a, b]
        ldx #OP_BUILD_LIST
        jsr cp_items
        bra cp_postfix
@k4:     cmp #T_MINUS
        bne @k5
        jsr lx_next
        lda tk                  ; -literal is a constant
        cmp #T_INT
        bne @neg
        jsr cp_negate_val
        jsr cp_int_const
        jsr lx_next
        bra cp_postfix
@neg:   lda #BP_UNARY
        jsr cp_expr
        lda #OP_NEG
        jmp cp_emit
@k5:     cmp #T_PLUS
        bne @k6
        jsr lx_next
        lda #BP_UNARY
        jsr cp_expr
        lda #OP_POS
        jmp cp_emit
@k6:     cmp #T_KW+KW_NOT
        beq @not
        jmp cp_syntax
@not:   jsr lx_next
        lda #BP_CMP
        jsr cp_expr
        lda #OP_NOT
        jmp cp_emit

; Calls and subscripts after an atom: f(a, b)(c)[i] ...
; Entry A16 I16; exit A16 I16.
cp_postfix:
        lda tk
        cmp #T_LBRACK
        bne @call
        jsr lx_next             ; x[i]
        jsr cp_exprlist
        lda #T_RBRACK
        jsr cp_expect
        lda #OP_SUBSCR
        jsr cp_emit
        lda #-1
        jsr cp_stack
        bra cp_postfix
@call:  cmp #T_LPAR
        bne @x
        jsr lx_next
        lda #0
        pha                     ; 1,s: the argument count
@arg:   lda tk
        cmp #T_RPAR
        beq @close
        lda #0
        jsr cp_expr
        pla
        inc a
        pha
        lda tk
        cmp #T_COMMA
        bne @close
        jsr lx_next
        bra @arg
@close: lda #T_RPAR
        jsr cp_expect
        lda 1,s
        cmp #256
        bcc @argc
        jmp cp_syntax
@argc:  lda #OP_CALL
        jsr cp_emit
        lda 1,s
        jsr cp_emit
        pla                     ; the callee and arguments become the result
        eor #$FFFF
        inc a
        jsr cp_stack
        bra cp_postfix
@x:     rts

; Items up to the closing token A, then BUILD_LIST / BUILD_TUPLE (X).
; For a tuple, one item without a comma is just that item, in brackets.
; Entry A16 I16, tk = the first token after the opening bracket; exit
; A16 I16, past the closing one.
cp_items:
        pha                     ; 5,s: the closing token
        phx                     ; 3,s: the opcode
        lda #0
        pha                     ; 1,s: items so far
@l:     lda tk
        cmp 5,s
        beq @end
        lda #0
        jsr cp_expr
        lda 1,s
        inc a
        sta 1,s
        lda tk
        cmp #T_COMMA
        bne @last
        jsr lx_next
        bra @l
@last:  lda 5,s                 ; no comma: this was the last
        jsr cp_expect
        lda 3,s
        cmp #OP_BUILD_TUPLE
        bne @build
        lda 1,s
        cmp #1
        bne @build
        pla                     ; (a): the item itself
        pla
        pla
        rts
@end:   jsr lx_next
@build: lda 3,s
        plx
        phx
        jsr cp_emit_op16
        pla
        eor #$FFFF              ; the items become one
        inc a
        inc a
        jsr cp_stack
        pla
        pla
        rts

; An expression list: a, b, c (or a trailing comma, a,) is a tuple.
; Entry A16 I16; exit A16 I16.
cp_exprlist:
        lda #0
        jsr cp_expr
        lda tk
        cmp #T_COMMA
        beq @tuple
        rts
@tuple: lda #1
        pha                     ; items so far
@more:  jsr lx_next
        jsr cp_starts
        bcc @end
        lda #0
        jsr cp_expr
        pla
        inc a
        pha
        lda tk
        cmp #T_COMMA
        beq @more
@end:   lda #OP_BUILD_TUPLE
        plx
        phx
        jsr cp_emit_op16
        pla
        eor #$FFFF
        inc a
        inc a
        jmp cp_stack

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
cp_starters_end:

; SyntaxError: invalid syntax.
cp_syntax:
        ldx #e_syntax & $FFFF
        jmp ts_raise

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
        jmp cp_load_const

; ---- names ---------------------------------------------------------------

; Load the name with index A.
; Entry A16 I16; exit A16 I16.
cp_load_name:
        pha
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
        pha
        ldx cu_kind
        cpx #CU_FUNC
        bne @emit
        jsr cp_find_local
        bcs @emit
        lda 1,s
        jsr cp_is_global
        bcs @emit
        jsr cp_add_local
@emit:  lda 1,s
        jsr cp_fixup
        plx
        lda #OP_STORE_GLOBAL
        jsr cp_emit_op16
        lda #-1
        jmp cp_stack

; In a function, list the name reference about to be emitted (name A).
; Entry A16 I16; exit A16 I16. A, X clobbered.
cp_fixup:
        ldx cu_kind
        cpx #CU_FUNC
        bne @x
        ldx cu_fix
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
        bcs @full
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
@full:  jmp cp_toolong

; ---- emitting -------------------------------------------------------------

; Emit the byte in A.
; Entry A16 I16; exit A16 I16. A preserved, X clobbered.
cp_emit:
        ldx cu_code
        cpx #CP_CODE_END
        bcc @fits
        jmp cp_toolong
@fits:
        M8
        sta f:cp_code,x
        M16
        inc cu_code
        rts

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
; ...or at Y.
cp_patch:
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
        bne @add                ; a heap object: always a new constant
@look:  ldx cu_k0
        ldy #$0000
@l:     cpy cu_nk
        beq @add
        lda f:cp_consts & $FF0000,x
        cmp t0
        bne @n
        lda f:(cp_consts & $FF0000)+2,x
        cmp t0+2
        bne @n
        tya
        rts
@n:     inx
        inx
        inx
        inx
        iny
        bra @l
@add:   lda cu_nk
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
        ldx #e_toolong & $FFFF
        jmp ts_raise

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
@deep:  ldx #e_compiler_depth & $FFFF
        jmp ts_raise

; ---- units -----------------------------------------------------------------

; Save this unit and start a function's, right after it.
; Entry A16 I16; exit A16 I16. A, X, Y, p2 clobbered.
cp_unit_push:
        lda cp_us
        cmp #CP_UNITS_END-cu_size
        bcs cp_toolong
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
        rts

; Back to the saved unit.
; Entry A16 I16; exit A16 I16. A, X, Y, p2 clobbered.
cp_unit_pop:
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
        lda cu_kind
        cmp #CU_FUNC
        bne @size
        lda cu_fix0             ; names left global go to the parent
        sta f:cp_freew
        ldx cu_fix0             ; each name reference: local?
@fix:   cpx cu_fix
        beq @size
        phx
        lda f:(cp_fixups & $FF0000)+2,x
        jsr cp_find_local
        bcc @notlocal
        txa
        plx
        phx
        pha                     ; the slot
        lda f:cp_fixups & $FF0000,x
        cmp #$FFFF
        beq @closure            ; a nested function's name: a closure
        tax
        lda f:cp_code,x         ; LOAD_GLOBAL -> LOAD_FAST, STORE_ likewise
        clc
        adc #OP_LOAD_FAST-OP_LOAD_GLOBAL
        sta f:cp_code,x         ; (writes the operand's low byte too...)
        pla
        sta f:cp_code+1,x       ; (...which is the slot)
        bra @nextfix
@closure:
        pla
        plx
        lda f:(cp_fixups & $FF0000)+2,x
        sta err_name
        ldx #e_closure & $FFFF
        jmp ts_raise
@notlocal:
        plx
        phx
        lda f:(cp_fixups & $FF0000)+2,x
        jsr cp_is_global
        bcs @nextfix
        pha                     ; free here: list it as ($FFFF, name)
        lda f:cp_freew
        tax
        pla
        sta f:(cp_fixups & $FF0000)+2,x
        lda #$FFFF
        sta f:cp_fixups & $FF0000,x
        txa
        clc
        adc #4
        sta f:cp_freew
@nextfix:
        plx
        inx
        inx
        inx
        inx
        bra @fix
@size:  lda cu_nk               ; bytecode offset = 16 + 4k + 2l
        asl a
        clc
        adc cu_nloc
        asl a
        adc #CO_CONSTS
        sta cp_t
        lda cu_code
        sec
        sbc cu_code0
        sta cp_n                ; bytecode length
        clc
        adc cp_t
        bcs @big2
        adc #3
        bcs @big2
        and #$FFFC
        cmp #HEAP_BANK_END+1
        bcs @big2
        ldx cu_max              ; stack: the deepest, plus cells to spare
        cpx #253
        bcc @nb
@big2:  jmp cp_toolong
@nb:
        ldx #TY_CODE
        jsr ts_alloc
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
        inc a
        inc a
        sta [p0],y
        M16
        ldy #CO_NAME
        lda #$0000
        ldx cu_kind
        cpx #CU_FUNC
        bne @noname
        lda cu_name
        asl a
        asl a
        ora #$0002
@noname:
        sta [p0],y
        ldy #CO_NAME+2
        lda #$0000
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
        jsr ts_copy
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
        jsr ts_copy
        lda p0                  ; the bytecode
        clc
        adc cp_t
        sta p2
        lda cu_code0
        sta p1
        lda #^cp_code
        sta p1+2
        lda cp_n
        jmp ts_copy
@big:   jmp cp_toolong

; Copy A bytes (rounded up to even) from [p1] to [p2].
; Entry A16 I16; exit A16 I16. A, Y clobbered.
ts_copy:
        inc a
        and #$FFFE
        beq @x
        sta cp_cn
        ldy #$0000
@l:     lda [p1],y
        sta [p2],y
        iny
        iny
        cpy cp_cn
        bne @l
@x:     rts
