; =====================================================================
; The REPL: the `>>>` prompt, errors, and where Threadsnake is entered.
; =====================================================================
        .org $FE0100

RECURSION_LIMIT = 1000      ; frames, as CPython's sys.getrecursionlimit()

; Entered from the monitor's Y command: emulation mode, any registers.
; Sets up the heap and the names, then runs the REPL. Never returns.
ts_enter:
        clc
        xce
        MX16
        lda #ts_stack
        tcs
        lda #ts_dp
        tcd
        phk
        plb                     ; DBR = $FE
        stz ts_flags
        jsl BR_RAMSIZE
        and #$00FF
        jsr hp_init
        jsr nm_init
; The read-eval-print loop. A16 I16; never returns.
ts_repl:
        lda #ts_stack
        tcs
        stz vm_fp
        stz vm_fp+2
        lda ts_flags
        and #$FFFF-TSF_COMPILING-TSF_CAPTURE
        sta ts_flags
@line:  ldx #s_prompt & $FFFF
        jsr ts_puts
        jsl BR_GETLN            ; X = the length
        stx cp_n
        ldx #$0000              ; to rp_src as ASCII, with a newline
        M8
@cp:    cpx cp_n
        beq @end
        lda f:inbuf,x
        and #$7F
        sta f:rp_src,x
        inx
        bra @cp
@end:   lda #10
        sta f:rp_src,x
        lda #0
        sta f:rp_src+1,x
        M16
        lda #rp_src & $FFFF
        sta p1
        lda #^rp_src
        sta p1+2
        lda #CU_SINGLE
        jsr cp_compile
        lda #RECURSION_LIMIT
        sta vm_limit
        jsr vm_run
        bra @line

s_prompt: .byte ">>> ",0

; ---- errors --------------------------------------------------------------

; Print an exception line and go back to the prompt. X = the message
; (bank $FE): text with \1 = the name err_name, \2 / \3 = the types of
; err_a / err_b, \4 = the operator err_op, \5 = the number err_n.
; Entry A16 I16 (I16 needed: X is the message). Never returns.
ts_raise:
        MX16
        lda #ts_stack
        tcs
        jsr ts_err_begin
@l:     lda a:0,x
        and #$00FF
        beq @end
        cmp #6
        bcs @char
        phx
        asl a
        tax
        jsr (@subs-2,x)
        plx
        bra @next
@char:  jsr ts_putc
@next:  inx
        bra @l
@end:   jmp ts_err_end
@subs:  .word @name & $FFFF, @typea & $FFFF, @typeb & $FFFF, @op & $FFFF
        .word @num & $FFFF
@num:   lda err_n
        jmp ts_putdec
@name:  lda err_name
        jmp ts_putname
@typea: lda err_a
        sta t0
        lda err_a+2
        sta t0+2
        bra @type
@typeb: lda err_b
        sta t0
        lda err_b+2
        sta t0+2
@type:  jsr ts_typename
        jmp ts_puts
@op:    lda err_op
        asl a
        tax
        lda op_names,x
        tax
        jmp ts_puts

; Start an error message that is printed piece by piece: output goes to
; the screen and the serial port again, not to a str being captured.
; Entry A16 I16; exit A16 I16. A clobbered.
ts_err_begin:
        lda ts_flags
        and #$FFFF-TSF_CAPTURE
        sta ts_flags
        rts

; End an error message: newline, back to the prompt.
; Entry A16 I16. Never returns.
ts_err_end:
        lda #10
        jsr ts_putc
        jmp ts_repl

; Print A (0-1023) in decimal.
; Entry A16 I16; exit A16 I16. A, X, Y clobbered.
ts_putdec:
        sec
        rol a
        sta t0
        stz t0+2
        jmp int_print

; Print "s" unless A is 1.
; Entry A16 I16; exit A16 I16. A clobbered.
ts_plural:
        cmp #1
        beq @x
        lda #'s'
        jmp ts_putc
@x:     rts

op_names: .word op_add & $FFFF, op_sub & $FFFF, op_mul & $FFFF
        .word op_fdiv & $FFFF, op_mod & $FFFF, op_eq & $FFFF, op_ne & $FFFF
        .word op_lt & $FFFF, op_le & $FFFF, op_gt & $FFFF, op_ge & $FFFF
op_add: .byte "+",0
op_sub: .byte "-",0
op_mul: .byte "*",0
op_fdiv: .byte "//",0
op_mod: .byte "%",0
op_eq:  .byte "==",0
op_ne:  .byte "!=",0
op_lt:  .byte "<",0
op_le:  .byte "<=",0
op_gt:  .byte ">",0
op_ge:  .byte ">=",0

e_memory: .byte "MemoryError",0
e_toolong: .byte "MemoryError: the program is too big to compile",0
e_overflow: .byte "OverflowError: integer out of range (31 bits)",0
e_syntax: .byte "SyntaxError: invalid syntax",0
e_assign: .byte "SyntaxError: cannot assign to expression",0
e_unterminated: .byte "SyntaxError: unterminated string literal",0
e_parens: .byte "SyntaxError: too many nested parentheses",0
e_break: .byte "SyntaxError: 'break' outside loop",0
e_continue: .byte "SyntaxError: 'continue' not properly in loop",0
e_return: .byte "SyntaxError: 'return' outside function",0
e_dupparam: .byte "SyntaxError: duplicate argument '",1,"' in function definition",0
e_indent: .byte "IndentationError: unexpected indent",0
e_block: .byte "IndentationError: expected an indented block",0
e_dedent: .byte "IndentationError: unindent does not match any outer indentation level",0
e_toodeep: .byte "IndentationError: too many levels of indentation",0
e_compiler_depth: .byte "RecursionError: maximum recursion depth exceeded during compilation",0
e_recursion: .byte "RecursionError: maximum recursion depth exceeded",0
e_name: .byte "NameError: name '",1,"' is not defined",0
e_unbound: .byte "UnboundLocalError: cannot access local variable '",1,"' where it is not associated with a value",0
e_notcallable: .byte "TypeError: '",2,"' object is not callable",0
e_binop: .byte "TypeError: unsupported operand type(s) for ",4,": '",2,"' and '",3,"'",0
e_compare: .byte "TypeError: '",4,"' not supported between instances of '",2,"' and '",3,"'",0
e_neg:  .byte "TypeError: bad operand type for unary -: '",2,"'",0
e_pos:  .byte "TypeError: bad operand type for unary +: '",2,"'",0
e_zdiv: .byte "ZeroDivisionError: integer division or modulo by zero",0
e_zmod: .byte "ZeroDivisionError: integer modulo by zero",0
e_concat: .byte "TypeError: can only concatenate str (not ",34,3,34,") to str",0
e_mulseq: .byte "TypeError: can't multiply sequence by non-int of type '",3,"'",0
e_nolen: .byte "TypeError: object of type '",2,"' has no len()",0
e_lenargs: .byte "TypeError: len() takes exactly one argument (",5," given)",0
e_strargs: .byte "TypeError: str() takes at most 1 argument (",5," given)",0
e_runargs: .byte "TypeError: run() takes 0 positional arguments but ",5," were given",0
e_todo: .byte "NotImplementedError",0

; ---- output ------------------------------------------------------------

; Print the zero-terminated string at $FE:X.
; Entry A16 I16; exit A16 I16. A and X clobbered.
ts_puts:
@l:     lda a:0,x
        and #$00FF
        beq @x
        jsr ts_putc
        inx
        bra @l
@x:     rts

; Print the ASCII character in A's low byte: to the screen through COUT
; (newline = Return), and to SCC channel B, unchanged, when TSF_SERIAL is
; set in ts_flags. With TSF_CAPTURE set, append it to cap_buf instead.
; Entry A16 I16; exit A16 I16. All registers preserved.
ts_putc:
        phx                     ; the bridge returns COUT's 8-bit X
        pha
        lda ts_flags
        and #TSF_CAPTURE
        bne @cap
        lda 1,s
        and #$00FF
        cmp #$000A
        bne @vis
        lda #$000D
@vis:   ora #$0080
        jsl BR_COUT
        lda ts_flags
        and #TSF_SERIAL
        beq @x
        M8
@w:     lda f:scc_bcmd
        and #SCC_TXEMPTY
        beq @w
        lda 1,s                 ; the character, as given (pushed A)
        sta f:scc_bdata
        M16
@x:     pla
        plx
        rts
@cap:   ldx cap_n               ; captured
        cpx #CAP_END
        bcs @full
        lda 1,s
        M8
        sta f:cap_buf,x
        M16
        inc cap_n
        bra @x
@full:  ldx #e_memory & $FFFF
        jmp ts_raise
